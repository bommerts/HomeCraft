// Camera Specification dialogs [M p.1186–1199]: "Full Camera Specification",
// "Cross Section/Elevation Specification", "Perspective Floor Overview
// Specification"... (the title names the tool that made the view). Opened by
// Open Object / double-click on a camera or section symbol, Tools › Active
// View › Edit Active View in a 3D view, and Edit View in the Project
// Browser. Chief's panels: CAMERA (name, rendering, lighting, options or
// scene clipping), POSITIONING, BACKDROP, PLAN DISPLAY, LAYER and LABEL.
//
// The same sections feed the camera's Object Properties (registerProps in
// entities.ts), so several selected cameras share the generated dialog.
//
// Edits apply at once inside a store transaction: OK keeps them as one undo
// step, Cancel rolls them back. An unsaved view (an overview, an unsaved
// section) is edited as a detached camera: checking Saved (or typing a name)
// saves it with the plan on OK; otherwise OK applies the settings to the
// view only.

import type { App } from '../../core/app';
import type { PlanData } from '../../core/model';
import type { Field, PropSection } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import { PaneledDialog, type PanelDef } from '../../core/ui/paneled';
import { camerasOf, findCamera, isSectionView, onAllFloors, sectionClip, toolLabel, viewOf, type Backdrop } from './data';
import { refitStored } from './entities';
import { cameraAngleOf, directionOfAngle, headingPitch, lineFrame, sectionDirection, targetFrom, uniqueName } from './math';
import { runtime } from './runtime';
import { clipNear, DEFAULT_NEAR } from './views';

/** What a camera dialog edits: a saved camera in the plan, or a detached copy of an unsaved view. */
export interface CameraTarget {
  /** A camera in plan.cameras (edits are store commits). */
  stored: boolean;
  get(): SavedCamera | undefined;
  /** Change the camera (inside a store commit for stored cameras; `d` is null for detached ones). */
  edit(fn: (c: SavedCamera, d: PlanData | null) => void): void;
}

export function storedTarget(app: App, id: string): CameraTarget {
  return {
    stored: true,
    get: () => findCamera(app.store.data, id),
    edit(fn) {
      app.store.commit((d) => {
        const c = findCamera(d, id);
        if (c) fn(c, d);
      });
    },
  };
}

const deg = (r: number): number => (r * 180) / Math.PI;
const rad = (d: number): number => (d * Math.PI) / 180;

function rotateAbout(p: { x: number; y: number }, c: { x: number; y: number }, a: number): { x: number; y: number } {
  const cos = Math.cos(a);
  const sin = Math.sin(a);
  const x = p.x - c.x;
  const y = p.y - c.y;
  return { x: Math.round((c.x + x * cos - y * sin) * 1000) / 1000, y: Math.round((c.y + x * sin + y * cos) * 1000) / 1000 };
}

/** The floor a perspective camera's height is measured from. */
function floorOf(app: App, c: SavedCamera, d: PlanData | null): { id: string; elevation: number } {
  const levels = (d ?? app.store.data).levels;
  const l = levels.find((x) => x.id === c.levelId) ?? levels.find((x) => x.elevation === 0) ?? levels[0];
  return { id: l?.id ?? '', elevation: l?.elevation ?? 0 };
}

/** A fit section follows its new line (its stored framing is refreshed). */
function refit(c: SavedCamera): void {
  if (c.section) {
    c.clip = sectionClip(c.section);
    if (c.fit !== false) refitStored(c);
  }
}

// ---------------------------------------------------------------------------
// Sections (each names its Chief panel)

function generalFields(t: CameraTarget, c: SavedCamera, unsaved?: { saved: boolean }): Field[] {
  const fields: Field[] = [
    {
      kind: 'text',
      label: 'Name',
      value: c.name,
      set: (v) => {
        const name = v.trim();
        if (!name && t.stored) return;
        t.edit((cc, d) => {
          cc.name = d
            ? uniqueName(
                name,
                camerasOf(d)
                  .filter((x) => x.id !== cc.id)
                  .map((x) => x.name),
              )
            : name;
        });
        // Chief: typing a name checks Saved.
        if (unsaved && name) unsaved.saved = true;
      },
    },
  ];
  if (unsaved) {
    fields.push({
      kind: 'checkbox',
      label: 'Saved',
      value: unsaved.saved,
      set: (v) => {
        unsaved.saved = v;
        t.edit(() => {});
      },
    });
  }
  return fields;
}

function renderingFields(t: CameraTarget, c: SavedCamera): Field[] {
  const effective = runtime()?.views.specFor(c).sunShadows ?? true;
  return [{ kind: 'checkbox', label: 'Show Shadows', value: c.shadows ?? effective, set: (v) => t.edit((cc) => (cc.shadows = v)) }];
}

function lightingFields(t: CameraTarget, c: SavedCamera): Field[] {
  return [
    {
      kind: 'checkbox',
      label: 'Use Sunlight',
      value: c.sunlight !== false,
      set: (v) =>
        t.edit((cc) => {
          if (v) delete cc.sunlight;
          else cc.sunlight = false;
        }),
    },
  ];
}

function pocheField(t: CameraTarget, c: SavedCamera): Field {
  return {
    kind: 'checkbox',
    label: 'Poché',
    value: c.poche !== false,
    set: (v) => t.edit((cc) => (cc.poche = v)),
  };
}

function optionsFields(t: CameraTarget, c: SavedCamera): Field[] {
  const view = viewOf(c);
  const fields: Field[] = [];
  if (view === 'floor-overview') fields.push(pocheField(t, c));
  if (c.kind === 'perspective') {
    fields.push({ kind: 'number', label: 'Field of View', value: Math.round(c.fov * 10) / 10, min: 10, max: 120, step: 1, unit: '°', set: (v) => t.edit((cc) => (cc.fov = v)) });
    // Nothing nearer the camera than this is drawn [M p.1189] (e.g. to look through the wall in front of it).
    fields.push({
      kind: 'length',
      label: 'Clip Surfaces Within',
      value: Math.round(clipNear(c.clipWithin) * 100) / 100,
      min: 0.5,
      max: 20000,
      set: (v) =>
        t.edit((cc) => {
          if (Math.abs(v - DEFAULT_NEAR) < 1e-6) delete cc.clipWithin;
          else cc.clipWithin = clipNear(v);
        }),
    });
  }
  // [M p.1189, p.1205]: exterior walls facing an outside camera (with their doors and windows) are left out.
  fields.push({
    kind: 'checkbox',
    label: 'Hide Camera-Facing Exterior Walls',
    value: !!c.hideFacing,
    set: (v) =>
      t.edit((cc) => {
        if (v) cc.hideFacing = true;
        else delete cc.hideFacing;
      }),
  });
  if (view === 'floor-overview') {
    fields.push({
      kind: 'checkbox',
      label: 'Show Lower Floors',
      value: c.showLowerFloors !== false,
      set: (v) =>
        t.edit((cc) => {
          if (v) delete cc.showLowerFloors;
          else cc.showLowerFloors = false;
        }),
    });
  }
  return fields;
}

/** CAMERA panel › Scene Clipping of a cross section/elevation [M p.1196]. */
function clippingFields(t: CameraTarget, c: SavedCamera): Field[] {
  const sec = c.section!;
  const view = viewOf(c);
  const { length } = lineFrame(sec.a, sec.b);
  const backOn = !!sec.backClip && sec.backClip > 0;
  const fields: Field[] = [pocheField(t, c)];
  if (view !== 'wall-elevation') {
    fields.push({
      kind: 'checkbox',
      label: 'Back Clip',
      value: backOn,
      set: (v) =>
        t.edit((cc) => {
          if (!cc.section) return;
          // A switched-off back clip keeps its distance (stored negative) for when it is switched on again.
          const depth = Math.abs(cc.section.backClip ?? 0) || 120;
          cc.section.backClip = v ? depth : -depth;
          refit(cc);
        }),
    });
    if (backOn) {
      fields.push({
        kind: 'length',
        label: 'Back Clip After',
        value: sec.backClip!,
        min: 1,
        set: (v) =>
          t.edit((cc) => {
            if (cc.section) cc.section.backClip = Math.max(1, v);
            refit(cc);
          }),
      });
    }
    fields.push({
      kind: 'checkbox',
      label: 'Clip Sides',
      value: !!sec.clipSides,
      set: (v) =>
        t.edit((cc) => {
          if (!cc.section) return;
          cc.section.clipSides = v || undefined;
          refit(cc);
        }),
    });
  }
  fields.push({
    kind: 'length',
    label: 'Clip Width',
    value: length,
    min: 12,
    set: (v) =>
      t.edit((cc) => {
        if (!cc.section || v < 12) return;
        const s = cc.section;
        const f = lineFrame(s.a, s.b);
        const mid = { x: (s.a.x + s.b.x) / 2, y: (s.a.y + s.b.y) / 2 };
        s.a = { x: mid.x - (f.u.x * v) / 2, y: mid.y - (f.u.y * v) / 2 };
        s.b = { x: mid.x + (f.u.x * v) / 2, y: mid.y + (f.u.y * v) / 2 };
        refit(cc);
      }),
  });
  const clipY = sec.clipY;
  fields.push({
    kind: 'checkbox',
    label: 'Clip Elevation',
    value: !!clipY,
    set: (v) =>
      t.edit((cc) => {
        if (!cc.section) return;
        if (!v) delete cc.section.clipY;
        else {
          const b = runtime()?.views.modelBounds();
          cc.section.clipY = b ? [Math.floor(b.min.y - 1), Math.ceil(b.max.y + 1)] : [-12, 360];
        }
        refit(cc);
      }),
  });
  if (clipY) {
    const setY = (i: 0 | 1, v: number): void =>
      t.edit((cc) => {
        const y = cc.section?.clipY;
        if (!y) return;
        const next: [number, number] = [y[0], y[1]];
        next[i] = v;
        if (next[1] - next[0] < 1) return;
        cc.section!.clipY = next;
        refit(cc);
      });
    fields.push(
      { kind: 'length', label: 'Bottom Clip Elevation', value: clipY[0], set: (v) => setY(0, v) },
      { kind: 'length', label: 'Top Clip Elevation', value: clipY[1], set: (v) => setY(1, v) },
    );
  }
  return fields;
}

/** POSITIONING panel of a perspective camera or overview [M p.1189]. */
function positionFields(app: App, t: CameraTarget, c: SavedCamera): Field[] {
  const hp = headingPitch(c.position, c.target);
  const floor = floorOf(app, c, null);
  const height = viewOf(c) === 'camera' && typeof c.eyeHeight === 'number' ? c.eyeHeight : c.position.y - floor.elevation;
  return [
    {
      kind: 'length',
      label: 'Height Above Floor',
      value: Math.round(height * 100) / 100,
      min: viewOf(c) === 'camera' ? 6 : -100000,
      set: (v) =>
        t.edit((cc, d) => {
          const f = floorOf(app, cc, d);
          const rise = cc.target.y - cc.position.y;
          if (viewOf(cc) === 'camera') cc.eyeHeight = v;
          cc.position = { ...cc.position, y: f.elevation + v };
          cc.target = { ...cc.target, y: f.elevation + v + rise };
        }),
    },
    {
      kind: 'angle',
      label: 'Tilt Angle',
      value: Math.round(deg(hp.pitch) * 10) / 10,
      set: (v) =>
        t.edit((cc) => {
          const h0 = headingPitch(cc.position, cc.target);
          cc.target = targetFrom(cc.position, h0.heading, rad(Math.max(-80, Math.min(80, v))), h0.distance);
        }),
    },
    {
      kind: 'angle',
      label: 'Camera Angle',
      value: cameraAngleOf({ x: Math.cos(hp.heading), y: Math.sin(hp.heading) }),
      set: (v) =>
        t.edit((cc) => {
          const h0 = headingPitch(cc.position, cc.target);
          const dir = directionOfAngle(v);
          cc.target = targetFrom(cc.position, Math.atan2(dir.y, dir.x), h0.pitch, h0.distance);
        }),
    },
    {
      kind: 'length',
      label: 'X Position',
      value: c.position.x,
      set: (v) =>
        t.edit((cc) => {
          const dx = v - cc.position.x;
          cc.position = { ...cc.position, x: v };
          cc.target = { ...cc.target, x: cc.target.x + dx };
        }),
    },
    {
      kind: 'length',
      label: 'Y Position',
      value: c.position.z,
      set: (v) =>
        t.edit((cc) => {
          const dz = v - cc.position.z;
          cc.position = { ...cc.position, z: v };
          cc.target = { ...cc.target, z: cc.target.z + dz };
        }),
    },
  ];
}

/** POSITIONING panel of a cross section/elevation: where its camera stands and which way it looks. */
function sectionPositionFields(t: CameraTarget, c: SavedCamera): Field[] {
  const sec = c.section!;
  const mid = { x: (sec.a.x + sec.b.x) / 2, y: (sec.a.y + sec.b.y) / 2 };
  const move = (dx: number, dy: number): void =>
    t.edit((cc) => {
      const s = cc.section;
      if (!s) return;
      s.a = { x: s.a.x + dx, y: s.a.y + dy };
      s.b = { x: s.b.x + dx, y: s.b.y + dy };
      cc.position = { ...cc.position, x: cc.position.x + dx, z: cc.position.z + dy };
      cc.target = { ...cc.target, x: cc.target.x + dx, z: cc.target.z + dy };
      refit(cc);
    });
  return [
    { kind: 'length', label: 'X Position', value: Math.round(mid.x * 1000) / 1000, set: (v) => move(v - mid.x, 0) },
    { kind: 'length', label: 'Y Position', value: Math.round(mid.y * 1000) / 1000, set: (v) => move(0, v - mid.y) },
    {
      kind: 'angle',
      label: 'Camera Angle',
      value: cameraAngleOf(sectionDirection(sec.a, sec.b, sec.look)),
      set: (v) =>
        t.edit((cc) => {
          const s = cc.section;
          if (!s) return;
          const cur = sectionDirection(s.a, s.b, s.look);
          const want = directionOfAngle(v);
          const turn = Math.atan2(want.y, want.x) - Math.atan2(cur.y, cur.x);
          if (Math.abs(Math.atan2(Math.sin(turn), Math.cos(turn))) < 1e-6) return;
          const m = { x: (s.a.x + s.b.x) / 2, y: (s.a.y + s.b.y) / 2 };
          s.a = rotateAbout(s.a, m, turn);
          s.b = rotateAbout(s.b, m, turn);
          if (!cc.fit) {
            // A camera with its own framing turns with its line.
            const p = rotateAbout({ x: cc.position.x, y: cc.position.z }, m, turn);
            const q = rotateAbout({ x: cc.target.x, y: cc.target.z }, m, turn);
            cc.position = { ...cc.position, x: p.x, z: p.y };
            cc.target = { ...cc.target, x: q.x, z: q.y };
          }
          refit(cc);
        }),
    },
  ];
}

/** BACKDROP panel › Background Color [M p.1192–1193]. */
function backdropFields(t: CameraTarget, c: SavedCamera): Field[] {
  const section = isSectionView(c);
  const persp = c.kind === 'perspective';
  const fallback: Backdrop = section ? 'plan' : 'sky';
  const value = c.backdrop === 'sky' && section ? 'plan' : c.backdrop ?? fallback;
  const options: { value: string; label: string }[] = [];
  // Use Generated Sky is not available for orthographic overviews or cross sections/elevations.
  if (persp) options.push({ value: 'sky', label: 'Use Generated Sky' });
  else if (!section) options.push({ value: 'sky', label: 'Use Sky Color' });
  options.push({ value: 'plan', label: 'Use Plan/Detail Background' }, { value: 'custom', label: 'Use Custom Color' });
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Background',
      value,
      options,
      set: (v) =>
        t.edit((cc) => {
          cc.backdrop = v as Backdrop;
          if (v === 'custom' && !cc.backdropColor) cc.backdropColor = '#ffffff';
        }),
    },
  ];
  if (value === 'custom') {
    fields.push({ kind: 'color', label: 'Color', value: c.backdropColor ?? '#ffffff', set: (v) => t.edit((cc) => (cc.backdropColor = v)) });
  }
  return fields;
}

/** Does the camera have a plan symbol (Full Cameras and section/elevation markers)? */
function hasSymbol(c: SavedCamera): boolean {
  return isSectionView(c) || (c.kind === 'perspective' && viewOf(c) === 'camera');
}

function planDisplayFields(app: App, t: CameraTarget, c: SavedCamera): Field[] {
  const fields: Field[] = [
    {
      kind: 'checkbox',
      label: 'Display on All Floors',
      value: onAllFloors(c),
      set: (v) =>
        t.edit((cc) => {
          cc.allFloors = v;
          // A symbol shown on one floor needs that floor.
          if (!v && !cc.levelId) cc.levelId = app.levelId;
        }),
    },
  ];
  if (isSectionView(c)) {
    fields.push({
      kind: 'text',
      label: 'Callout Label',
      value: c.label ?? '',
      set: (v) => t.edit((cc) => (cc.label = v.trim().slice(0, 4) || undefined)),
    });
  }
  return fields;
}

function layerFields(app: App, c: SavedCamera): Field[] {
  return [
    { kind: 'info', label: 'Layer', value: isSectionView(c) ? 'Section & Elevation Markers' : 'Cameras' },
    { kind: 'button', label: 'Active Layer Display Options…', run: () => app.ui.sideWindows.show('layers') },
  ];
}

function labelFields(t: CameraTarget, c: SavedCamera): Field[] {
  return [{ kind: 'checkbox', label: 'Suppress Label', value: !!c.noLabel, set: (v) => t.edit((cc) => (cc.noLabel = v || undefined)) }];
}

/**
 * The settings of a camera as sections, each naming its Chief panel
 * (Camera, Positioning, Backdrop, Plan Display, Layer, Label).
 */
export function cameraSections(app: App, t: CameraTarget, unsaved?: { saved: boolean }): PropSection[] {
  const c = t.get();
  if (!c) return [];
  const section = isSectionView(c);
  const out: PropSection[] = [
    { title: 'General', panel: 'Camera', order: 0, fields: generalFields(t, c, unsaved) },
    { title: 'Rendering', panel: 'Camera', order: 1, fields: renderingFields(t, c) },
    { title: 'Lighting', panel: 'Camera', order: 2, fields: lightingFields(t, c) },
  ];
  if (section) out.push({ title: 'Scene Clipping', panel: 'Camera', order: 3, fields: clippingFields(t, c) });
  else {
    const options = optionsFields(t, c);
    if (options.length) out.push({ title: 'Options', panel: 'Camera', order: 3, fields: options });
  }
  if (section) out.push({ title: 'Position', panel: 'Positioning', order: 10, fields: sectionPositionFields(t, c) });
  else if (c.kind === 'perspective') out.push({ title: 'Position', panel: 'Positioning', order: 10, fields: positionFields(app, t, c) });
  out.push({ title: 'Background Color', panel: 'Backdrop', order: 20, fields: backdropFields(t, c) });
  if (hasSymbol(c)) {
    out.push({ title: 'Plan Display', panel: 'Plan Display', order: 30, fields: planDisplayFields(app, t, c) });
    out.push({ title: 'Layer', panel: 'Layer', order: 40, fields: layerFields(app, c) });
    out.push({ title: 'Label', panel: 'Label', order: 50, fields: labelFields(t, c) });
  }
  return out;
}

const PANEL_ORDER = ['Camera', 'Positioning', 'Backdrop', 'Plan Display', 'Layer', 'Label'];

function panelsOf(sections: PropSection[]): PanelDef[] {
  const by = new Map<string, PropSection[]>();
  for (const s of sections) {
    const p = s.panel ?? 'Camera';
    by.set(p, [...(by.get(p) ?? []), s]);
  }
  const names = [...PANEL_ORDER.filter((n) => by.has(n)), ...[...by.keys()].filter((n) => !PANEL_ORDER.includes(n))];
  return names.map((name) => ({
    name,
    groups: by
      .get(name)!
      .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
      .map((s) => ({ title: s.title, fields: s.fields })),
  }));
}

// ---------------------------------------------------------------------------
// The dialog

let openDialog = false;

function help(app: App, title: string): void {
  void app.ui.dialog({
    title: `Help: ${title}`,
    width: '520px',
    body: [
      'CAMERA: the view’s name, shadows, sunlight and, for cross sections and elevations, how much of the model it includes (Scene Clipping: Back Clip, Clip Sides and Clip Width, Clip Elevation).',
      'POSITIONING: where the camera stands and which way it points. Camera Angle is measured counterclockwise from the plan’s X axis.',
      'BACKDROP: what shows behind the model: the generated sky (perspective views), the plan background colour or a custom colour.',
      'PLAN DISPLAY, LAYER and LABEL: how the camera’s symbol shows in plan view.',
      'Changes show at once. OK keeps them as one undo step; Cancel puts everything back.',
    ].join('\n\n'),
    buttons: [{ id: 'ok', label: 'OK', primary: true }],
  });
}

/** The Specification dialog of a saved camera (Open Object, Edit Active View, Project Browser › Edit View). */
export function openCameraSpec(app: App, id: string): void {
  if (openDialog || !findCamera(app.store.data, id)) return;
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  openDialog = true;
  store.beginTransaction();
  const views = runtime()?.views;
  // Edit Active View on a view whose camera was moved: the dialog starts from where it is now.
  if (views?.liveDiffers(id)) views.storePose(id, views.currentPose());
  const target = storedTarget(app, id);
  const title = `${toolLabel(target.get()!)} Specification`;
  let done = false;
  const finish = (ok: boolean): void => {
    if (done) return;
    // Closing blurs the focused field, which commits what was typed (Cancel rolls it back below).
    dlg.close();
    done = true;
    openDialog = false;
    unsubscribe();
    if (store.previewing) app.editor.cancelPending();
    if (ok) store.commitTransaction();
    else store.rollbackTransaction();
    // The open view shows the camera as it is now saved.
    if (ok && views?.isActive(id) && findCamera(store.data, id)) views.open(id);
    app.editor.requestDraw();
    app.ui.refreshPanels();
  };
  const dlg = new PaneledDialog({
    title,
    key: 'spec:camera',
    className: 'spec-dialog cam-spec',
    width: 640,
    height: 520,
    panels: () => {
      const c = target.get();
      return c ? panelsOf(cameraSections(app, target)) : [{ name: 'Camera', note: 'This camera no longer exists.' }];
    },
    onOk: () => finish(true),
    onCancel: () => finish(false),
    onHelp: () => help(app, title),
  });
  const unsubscribe = store.onChange(() => {
    if (!findCamera(store.data, id)) finish(true);
    else dlg.refresh();
  });
}

/**
 * Tools › Active View › Edit Active View: the showing view's specification.
 * A saved view edits its camera; an unsaved one edits a detached copy.
 */
export function openActiveViewSpec(app: App): void {
  const views = runtime()?.views;
  const a = views?.active;
  if (!views || !a || a.kind === 'playback' || a.kind === 'vr' || openDialog) return;
  if (a.camId) {
    openCameraSpec(app, a.camId);
    return;
  }
  const temp = views.capture('');
  if (a.refit && temp.section) temp.fit = true;
  const state = { saved: false };
  openDialog = true;
  let dlg: PaneledDialog | null = null;
  const target: CameraTarget = {
    stored: false,
    get: () => temp,
    edit(fn) {
      fn(temp, null);
      dlg?.refresh();
    },
  };
  const title = `${toolLabel(temp)} Specification`;
  const finish = (ok: boolean): void => {
    if (!dlg) return;
    dlg.close();
    dlg = null;
    openDialog = false;
    if (!ok) return;
    if (state.saved) {
      const used = camerasOf(app.store.data).map((c) => c.name);
      temp.name = uniqueName(temp.name.trim() || views.defaultName(), used);
      if (temp.section) temp.clip = sectionClip(temp.section);
      app.store.commit((d) => {
        d.cameras ??= [];
        d.cameras.push(temp);
      });
      views.open(temp.id);
      app.ui.toast(`Saved the view "${temp.name}".`, 'success');
    } else views.applyUnsaved(temp);
  };
  dlg = new PaneledDialog({
    title,
    key: 'spec:camera',
    className: 'spec-dialog cam-spec',
    width: 640,
    height: 520,
    panels: () => panelsOf(cameraSections(app, target, state)),
    onOk: () => finish(true),
    onCancel: () => finish(false),
    onHelp: () => help(app, title),
  });
}

/** True while a camera specification dialog is open. */
export function cameraSpecOpen(): boolean {
  return openDialog;
}
