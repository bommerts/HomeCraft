// Plan entities: 'camera' (every saved camera: Full Cameras and overviews
// show a camera symbol, sections and elevations a section marker) and
// 'walkpath' (walkthrough paths). Selection, handles, copy/paste, the plan
// drawers and the property panels.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerDrawer, registerEntityType, registerLayer, registerProps, type Field, type Handle, type PropSection } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import { formatLength, isMetric } from '../../core/units';
import {
  camerasOf,
  findCamera,
  findPath,
  isSectionView,
  newCameraId,
  newPathId,
  pathsOf,
  sectionClip,
  viewLabel,
  viewOf,
  type WalkPath,
} from './data';
import { bearingToHeading, formatDuration, headingPitch, headingToBearing, lineFrame, nextLetterLabel, nextNumberedName, samplePath, targetFrom, uniqueName } from './math';
import { runtime } from './runtime';
import { drawCamera, drawSectionMarker, drawWalkPath, symbolScale } from './symbols';

registerLayer({ id: 'cameras', name: 'Cameras', group: 'Annotation', order: 92 });
registerLayer({ id: 'section-markers', name: 'Section & Elevation Markers', group: 'Annotation', order: 93 });
registerLayer({ id: 'walk-paths', name: 'Walkthrough Paths', group: 'Annotation', order: 94 });

const PERSPECTIVE_ON_LEVEL = new Set(['camera', 'floor-overview']);

/** The floor a camera's plan symbol shows on (undefined = every floor). */
export function cameraLevel(c: SavedCamera): string | undefined {
  const v = viewOf(c);
  return PERSPECTIVE_ON_LEVEL.has(v) || v === 'wall-elevation' ? c.levelId : undefined;
}

function rot(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
}

function editCamera(app: App, id: string, fn: (c: SavedCamera, d: PlanData) => void): void {
  app.store.commit((d) => {
    const c = findCamera(d, id);
    if (c) fn(c, d);
  });
}

/** Re-fit a section camera's stored view after its line moved (fit views follow the model). */
export function refitStored(c: SavedCamera): void {
  const views = runtime()?.views;
  if (!c.section) return;
  c.clip = sectionClip(c.section);
  c.fit = true;
  if (!views) return;
  const f = views.sectionFrame(c.section, viewOf(c), views.aspect());
  c.position = { x: f.position.x, y: f.position.y, z: f.position.z };
  c.target = { x: f.target.x, y: f.target.y, z: f.target.z };
  c.fov = f.height;
}

// ---------------------------------------------------------------------------
// Camera entity

registerEntityType({
  id: 'camera',
  title(app, id) {
    const c = findCamera(app.store.data, id);
    return c ? c.name : 'Camera';
  },
  exists: (app, id) => !!findCamera(app.store.data, id),
  levelOf(app, id) {
    const c = findCamera(app.store.data, id);
    return c ? cameraLevel(c) : undefined;
  },
  remove(d, id) {
    if (Array.isArray(d.cameras)) d.cameras = d.cameras.filter((c) => c.id !== id);
  },
  translate(d, id, delta) {
    const c = findCamera(d, id);
    if (!c) return;
    c.position = { ...c.position, x: c.position.x + delta.x, z: c.position.z + delta.y };
    c.target = { ...c.target, x: c.target.x + delta.x, z: c.target.z + delta.y };
    if (c.section) {
      c.section.a = { x: c.section.a.x + delta.x, y: c.section.a.y + delta.y };
      c.section.b = { x: c.section.b.x + delta.x, y: c.section.b.y + delta.y };
    }
  },
  rotate(d, id, angle, about) {
    const c = findCamera(d, id);
    if (!c) return;
    const p = rot({ x: c.position.x, y: c.position.z }, about, angle);
    const t = rot({ x: c.target.x, y: c.target.z }, about, angle);
    c.position = { ...c.position, x: p.x, z: p.y };
    c.target = { ...c.target, x: t.x, z: t.y };
    if (c.section) {
      c.section.a = rot(c.section.a, about, angle);
      c.section.b = rot(c.section.b, about, angle);
    }
  },
  copy: (app, id) => findCamera(app.store.data, id),
  paste(d, data, levelId, delta) {
    const src = data as SavedCamera;
    if (!src || typeof src !== 'object' || !src.position || !src.target) return null;
    const c: SavedCamera = JSON.parse(JSON.stringify(src)) as SavedCamera;
    c.id = newCameraId();
    const used = camerasOf(d).map((x) => x.name);
    // "Camera 3" pastes as the next free "Camera N"; other names get "(2)".
    const numbered = /^(.*\S) \d+$/.exec(src.name);
    c.name = numbered ? nextNumberedName(numbered[1], used) : uniqueName(src.name, used);
    delete c.auto;
    if (src.levelId) {
      const from = d.levels.find((l) => l.id === src.levelId)?.elevation ?? 0;
      const to = d.levels.find((l) => l.id === levelId)?.elevation ?? from;
      c.levelId = levelId;
      c.position = { ...c.position, y: c.position.y + to - from };
      c.target = { ...c.target, y: c.target.y + to - from };
      if (c.section?.clipY) c.section.clipY = [c.section.clipY[0] + to - from, c.section.clipY[1] + to - from];
    }
    c.position = { ...c.position, x: c.position.x + delta.x, z: c.position.z + delta.y };
    c.target = { ...c.target, x: c.target.x + delta.x, z: c.target.z + delta.y };
    if (c.section) {
      c.section.a = { x: c.section.a.x + delta.x, y: c.section.a.y + delta.y };
      c.section.b = { x: c.section.b.x + delta.x, y: c.section.b.y + delta.y };
      if (viewOf(c) === 'section') {
        c.label = nextLetterLabel(camerasOf(d).filter((x) => viewOf(x) === 'section').map((x) => x.label ?? ''));
        if (src.label && src.name === `Section ${src.label}`) c.name = uniqueName(`Section ${c.label}`, used);
      }
    }
    d.cameras ??= [];
    d.cameras.push(c);
    return c.id;
  },
  handles(app, id) {
    const c = findCamera(app.store.data, id);
    if (!c) return [];
    const s = symbolScale(app.editor.zoom);
    const hs: Handle[] = [];
    const grid = (): number => Number(app.prefs.get('grid')) || 1;
    if (isSectionView(c)) {
      const sec = c.section!;
      const view = viewOf(c);
      if (view === 'section') {
        for (const end of ['a', 'b'] as const) {
          hs.push({
            p: { ...sec[end] },
            kind: 'corner',
            cursor: 'crosshair',
            drag: () => ({
              move(_p, e) {
                const cc = findCamera(app.store.data, id);
                if (!cc?.section) return;
                const other = end === 'a' ? cc.section.b : cc.section.a;
                const q = e.snap({ from: other, free: e.shift, joints: false, walls: false }).point;
                if (Math.hypot(q.x - other.x, q.y - other.y) < 12) return;
                cc.section[end] = { x: q.x, y: q.y };
              },
              end() {
                const cc = findCamera(app.store.data, id);
                if (cc) refitStored(cc);
              },
            }),
          });
        }
      }
      const mid = { x: (sec.a.x + sec.b.x) / 2, y: (sec.a.y + sec.b.y) / 2 };
      hs.push({
        p: mid,
        kind: 'move',
        cursor: 'move',
        drag: (_app, start) => {
          let applied = { x: 0, y: 0 };
          return {
            move(p) {
              const g = grid();
              const total = { x: Math.round((p.x - start.x) / g) * g, y: Math.round((p.y - start.y) / g) * g };
              const step = { x: total.x - applied.x, y: total.y - applied.y };
              if (!step.x && !step.y) return;
              const cc = findCamera(app.store.data, id);
              if (!cc?.section) return;
              cc.section.a = { x: cc.section.a.x + step.x, y: cc.section.a.y + step.y };
              cc.section.b = { x: cc.section.b.x + step.x, y: cc.section.b.y + step.y };
              cc.position = { ...cc.position, x: cc.position.x + step.x, z: cc.position.z + step.y };
              cc.target = { ...cc.target, x: cc.target.x + step.x, z: cc.target.z + step.y };
              applied = total;
            },
            end() {
              const cc = findCamera(app.store.data, id);
              if (cc && cc.fit !== false) refitStored(cc);
            },
          };
        },
      });
      return hs;
    }
    if (c.kind !== 'perspective') return hs;
    const eye = { x: c.position.x, y: c.position.z };
    const hp = headingPitch(c.position, c.target);
    const f = { x: Math.cos(hp.heading), y: Math.sin(hp.heading) };
    // Aim: rotate about the eye keeping the focal distance.
    hs.push({
      p: { x: eye.x + f.x * 30 * s, y: eye.y + f.y * 30 * s },
      kind: 'rotate',
      cursor: 'grab',
      drag: () => ({
        move(p, e) {
          const cc = findCamera(app.store.data, id);
          if (!cc) return;
          const h0 = headingPitch(cc.position, cc.target);
          let a = Math.atan2(p.y - cc.position.z, p.x - cc.position.x);
          if (!e.shift) a = Math.round(a / (Math.PI / 12)) * (Math.PI / 12);
          cc.target = targetFrom(cc.position, a, h0.pitch, h0.distance);
        },
      }),
    });
    // Focal point: aim at a point, changing the line of sight.
    hs.push({
      p: { x: c.target.x, y: c.target.z },
      kind: 'corner',
      cursor: 'crosshair',
      drag: () => ({
        move(_p, e) {
          const cc = findCamera(app.store.data, id);
          if (!cc) return;
          const eye2 = { x: cc.position.x, y: cc.position.z };
          const q = e.snap({ from: eye2, free: e.shift }).point;
          if (Math.hypot(q.x - eye2.x, q.y - eye2.y) < 12) return;
          const h0 = headingPitch(cc.position, cc.target);
          cc.target = targetFrom(cc.position, Math.atan2(q.y - eye2.y, q.x - eye2.x), h0.pitch, Math.hypot(q.x - eye2.x, q.y - eye2.y));
        },
      }),
    });
    return hs;
  },
  open(_app, id) {
    runtime()?.views.open(id);
  },
  overlay(app, id, d) {
    const c = findCamera(app.store.data, id);
    if (!c || c.kind !== 'perspective' || viewOf(c) !== 'camera') return;
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const level = c.levelId ? app.store.level(c.levelId) : undefined;
    const h = c.eyeHeight ?? c.position.y - (level?.elevation ?? 0);
    // Next to the focal point, clear of the camera body and its label.
    d.text({ x: c.target.x, y: c.target.z + 14 * px }, `Eye ${formatLength(h)} · FOV ${Math.round(c.fov)}°`, {
      px: 11,
      color: '#2f7de1',
      bg: 'rgba(255,255,255,0.92)',
      bold: true,
      baseline: 'top',
    });
  },
});

// ---------------------------------------------------------------------------
// Walkthrough path entity

function editPath(app: App, id: string, fn: (p: WalkPath) => void): void {
  app.store.commit((d) => {
    const p = findPath(d, id);
    if (p) fn(p);
  });
}

registerEntityType({
  id: 'walkpath',
  title(app, id) {
    return findPath(app.store.data, id)?.name ?? 'Walkthrough Path';
  },
  exists: (app, id) => !!findPath(app.store.data, id),
  levelOf: (app, id) => findPath(app.store.data, id)?.levelId,
  remove(d, id) {
    if (Array.isArray(d.walkPaths)) d.walkPaths = d.walkPaths.filter((p) => p.id !== id);
  },
  translate(d, id, delta) {
    const p = findPath(d, id);
    if (p) p.points = p.points.map((q) => ({ x: q.x + delta.x, y: q.y + delta.y }));
  },
  rotate(d, id, angle, about) {
    const p = findPath(d, id);
    if (p) p.points = p.points.map((q) => rot(q, about, angle));
  },
  copy: (app, id) => findPath(app.store.data, id),
  paste(d, data, levelId, delta) {
    const src = data as WalkPath;
    if (!src || !Array.isArray(src.points)) return null;
    const p: WalkPath = JSON.parse(JSON.stringify(src)) as WalkPath;
    p.id = newPathId();
    p.levelId = levelId;
    p.name = uniqueName(src.name, pathsOf(d).map((x) => x.name));
    p.points = p.points.map((q) => ({ x: q.x + delta.x, y: q.y + delta.y }));
    d.walkPaths ??= [];
    d.walkPaths.push(p);
    return p.id;
  },
  handles(app, id) {
    const path = findPath(app.store.data, id);
    if (!path) return [];
    const hs: Handle[] = [];
    path.points.forEach((pt, i) => {
      hs.push({
        p: { ...pt },
        kind: 'corner',
        cursor: 'crosshair',
        drag: () => ({
          move(_p, e) {
            const pp = findPath(app.store.data, id);
            if (!pp || !pp.points[i]) return;
            const prev = pp.points[i - 1] ?? pp.points[i + 1];
            pp.points[i] = { ...e.snap({ from: prev ?? null, free: e.shift }).point };
          },
        }),
      });
    });
    // Drag a segment's midpoint to add a point there.
    const n = path.points.length;
    const segs = path.closed ? n : n - 1;
    for (let i = 0; i < segs; i++) {
      const a = path.points[i];
      const b = path.points[(i + 1) % n];
      hs.push({
        p: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
        kind: 'edge',
        cursor: 'copy',
        drag: () => {
          let inserted = false;
          return {
            move(_p, e) {
              const pp = findPath(app.store.data, id);
              if (!pp) return;
              const q = { ...e.snap({ free: e.shift }).point };
              if (!inserted) {
                pp.points.splice(i + 1, 0, q);
                inserted = true;
              } else pp.points[i + 1] = q;
            },
          };
        },
      });
    }
    return hs;
  },
  overlay(app, id, d) {
    const path = findPath(app.store.data, id);
    if (!path || path.points.length < 2) return;
    const sampled = samplePath(path.points, { closed: !!path.closed });
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    const p0 = path.points[0];
    d.text({ x: p0.x, y: p0.y + 14 * px }, `${formatLength(sampled.length)} · ${formatDuration(sampled.length / Math.max(path.speed, 1))}`, {
      px: 11,
      color: '#2f7de1',
      bg: 'rgba(255,255,255,0.92)',
      bold: true,
    });
  },
});

// ---------------------------------------------------------------------------
// Plan drawers

registerDrawer({
  id: 'cameras',
  order: 90,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const views = runtime()?.views;
    for (const c of camerasOf(app.store.data)) {
      const lv = cameraLevel(c);
      if (lv !== undefined && lv !== level.id) continue;
      const ref = { type: 'camera', id: c.id };
      const active = !!views?.isActive(c.id);
      if (isSectionView(c)) {
        d.with({ layer: 'section-markers' }, () =>
          drawSectionMarker(d, c.section!, { zoom: opts.zoom, kind: viewOf(c), label: c.label ?? '', ref, active, name: c.name }),
        );
      } else if (c.kind === 'perspective' && viewOf(c) === 'camera') {
        // Camera symbols are an on-screen reference (Chief doesn't print them).
        // Overviews look at the whole model from far away; they live in the
        // Cameras panel rather than stretching the plan out to their position.
        if (opts.print) continue;
        d.with({ layer: 'cameras' }, () => drawCamera(d, c, { zoom: opts.zoom, ref, active, label: true }));
      }
    }
  },
});

registerDrawer({
  id: 'walk-paths',
  order: 89,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const player = runtime()?.player;
    for (const p of pathsOf(app.store.data)) {
      if (p.levelId !== level.id) continue;
      d.with({ layer: 'walk-paths' }, () => drawWalkPath(d, p, { zoom: opts.zoom, ref: { type: 'walkpath', id: p.id }, active: player?.playingPathId === p.id }));
    }
  },
});

// ---------------------------------------------------------------------------
// Properties

function viewButtons(app: App, c: SavedCamera): Field[] {
  const rt = runtime();
  return [
    { kind: 'button', label: rt?.views.isActive(c.id) ? 'Viewing in 3D' : 'Open View in 3D', primary: true, run: () => rt?.views.open(c.id) },
    {
      kind: 'button',
      label: 'Update from Current 3D View',
      run: () => {
        rt?.views.updateFromView(c.id);
        app.ui.toast(`"${c.name}" updated from the 3D view.`, 'success');
      },
    },
    { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() },
  ];
}

function nameField(app: App, c: SavedCamera): Field {
  return {
    kind: 'text',
    label: 'Name',
    value: c.name,
    set: (v) => {
      const name = v.trim();
      if (!name) return;
      editCamera(app, c.id, (cc, d) => {
        cc.name = uniqueName(
          name,
          camerasOf(d)
            .filter((x) => x.id !== cc.id)
            .map((x) => x.name),
        );
      });
    },
  };
}

registerProps({
  id: 'camera',
  type: 'camera',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const c = findCamera(app.store.data, ref.id);
    if (!c) return null;
    const view = viewOf(c);
    const level = c.levelId ? app.store.level(c.levelId) : undefined;
    const fields: Field[] = [nameField(app, c), { kind: 'info', label: 'Type', value: viewLabel(view) }];
    if (level) fields.push({ kind: 'info', label: 'Floor', value: level.name });
    const sections: PropSection[] = [{ title: 'Camera', order: 0, fields }];

    if (c.kind === 'perspective') {
      const hp = headingPitch(c.position, c.target);
      if (view === 'camera') {
        const eye = c.eyeHeight ?? c.position.y - (level?.elevation ?? 0);
        fields.push({
          kind: 'length',
          label: 'Eye height',
          value: eye,
          min: 6,
          max: 1200,
          set: (v) =>
            editCamera(app, c.id, (cc, d) => {
              const elev = d.levels.find((l) => l.id === cc.levelId)?.elevation ?? 0;
              const rise = cc.target.y - cc.position.y;
              cc.eyeHeight = v;
              cc.position = { ...cc.position, y: elev + v };
              cc.target = { ...cc.target, y: elev + v + rise };
            }),
        });
      }
      fields.push(
        { kind: 'number', label: 'Field of view', value: Math.round(c.fov * 10) / 10, min: 10, max: 120, step: 1, unit: '°', set: (v) => editCamera(app, c.id, (cc) => (cc.fov = v)) },
        {
          kind: 'angle',
          label: 'Tilt',
          value: Math.round(((hp.pitch * 180) / Math.PI) * 10) / 10,
          set: (v) =>
            editCamera(app, c.id, (cc) => {
              const h0 = headingPitch(cc.position, cc.target);
              cc.target = targetFrom(cc.position, h0.heading, (Math.max(-80, Math.min(80, v)) * Math.PI) / 180, h0.distance);
            }),
        },
      );
      if (view === 'camera') {
        fields.push(
          {
            kind: 'angle',
            label: 'Direction',
            value: headingToBearing(hp.heading),
            set: (v) =>
              editCamera(app, c.id, (cc) => {
                const h0 = headingPitch(cc.position, cc.target);
                cc.target = targetFrom(cc.position, bearingToHeading(v), h0.pitch, h0.distance);
              }),
          },
          {
            kind: 'length',
            label: 'Line of sight',
            value: hp.distance,
            min: 12,
            set: (v) =>
              editCamera(app, c.id, (cc) => {
                const h0 = headingPitch(cc.position, cc.target);
                cc.target = targetFrom(cc.position, h0.heading, h0.pitch, v);
              }),
          },
          {
            kind: 'length',
            label: 'X',
            value: c.position.x,
            set: (v) =>
              editCamera(app, c.id, (cc) => {
                const dx = v - cc.position.x;
                cc.position = { ...cc.position, x: v };
                cc.target = { ...cc.target, x: cc.target.x + dx };
              }),
          },
          {
            kind: 'length',
            label: 'Y',
            value: c.position.z,
            set: (v) =>
              editCamera(app, c.id, (cc) => {
                const dz = v - cc.position.z;
                cc.position = { ...cc.position, z: v };
                cc.target = { ...cc.target, z: cc.target.z + dz };
              }),
          },
        );
      }
      if (view === 'floor-overview') {
        fields.push({
          kind: 'checkbox',
          label: 'Show lower floors',
          value: c.showLowerFloors !== false,
          set: (v) =>
            editCamera(app, c.id, (cc) => {
              if (v) delete cc.showLowerFloors;
              else cc.showLowerFloors = false;
            }),
        });
      }
    } else if (isSectionView(c)) {
      const sec = c.section!;
      const { length } = lineFrame(sec.a, sec.b);
      fields.push({
        kind: 'text',
        label: 'Label',
        value: c.label ?? '',
        set: (v) => editCamera(app, c.id, (cc) => (cc.label = v.trim().slice(0, 4) || undefined)),
      });
      if (view === 'section') {
        fields.push(
          { kind: 'info', label: 'Cut line length', value: formatLength(length) },
          {
            kind: 'checkbox',
            label: 'Back clip',
            value: !!sec.backClip && sec.backClip > 0,
            set: (v) =>
              editCamera(app, c.id, (cc) => {
                if (cc.section) cc.section.backClip = v ? 120 : 0;
              }),
          },
        );
        if (sec.backClip && sec.backClip > 0) {
          fields.push({
            kind: 'length',
            label: 'Back clip depth',
            value: sec.backClip,
            min: 1,
            set: (v) =>
              editCamera(app, c.id, (cc) => {
                if (cc.section) cc.section.backClip = v;
              }),
          });
        }
        fields.push({
          kind: 'checkbox',
          label: 'Clip sides at line ends',
          value: !!sec.clipSides,
          set: (v) =>
            editCamera(app, c.id, (cc) => {
              if (!cc.section) return;
              cc.section.clipSides = v || undefined;
              if (cc.fit !== false) refitStored(cc);
            }),
        });
        fields.push({
          kind: 'button',
          label: 'Flip View Direction',
          run: () =>
            editCamera(app, c.id, (cc) => {
              if (!cc.section) return;
              cc.section.look = cc.section.look === 1 ? -1 : 1;
              refitStored(cc);
            }),
        });
      } else fields.push({ kind: 'info', label: 'Width', value: formatLength(length) });
      if (c.fit === false) {
        fields.push({
          kind: 'button',
          label: 'Fit View to Model',
          run: () => {
            editCamera(app, c.id, (cc) => refitStored(cc));
            if (runtime()?.views.isActive(c.id)) runtime()?.views.open(c.id);
          },
        });
      }
    } else {
      fields.push({
        kind: 'length',
        label: 'View height',
        value: c.fov,
        min: 12,
        set: (v) => editCamera(app, c.id, (cc) => (cc.fov = v)),
      });
    }
    sections.push({ title: 'View', order: 1, fields: viewButtons(app, c) });
    return sections;
  },
});

/** Speed field: feet (or metres) per second. */
function speedField(app: App, p: WalkPath): Field {
  const metric = isMetric();
  const per = metric ? 39.37007874 : 12;
  return {
    kind: 'number',
    label: 'Speed',
    value: Math.round((p.speed / per) * 100) / 100,
    min: 0.1,
    max: 60,
    step: 0.1,
    unit: metric ? 'm/s' : 'ft/s',
    set: (v) => editPath(app, p.id, (pp) => (pp.speed = v * per)),
  };
}

registerProps({
  id: 'walkpath',
  type: 'walkpath',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const p = findPath(app.store.data, ref.id);
    if (!p) return null;
    const sampled = samplePath(p.points, { closed: !!p.closed });
    const rt = runtime();
    return [
      {
        title: 'Walkthrough Path',
        order: 0,
        fields: [
          {
            kind: 'text',
            label: 'Name',
            value: p.name,
            set: (v) => {
              const name = v.trim();
              if (name) editPath(app, p.id, (pp) => (pp.name = name));
            },
          },
          { kind: 'length', label: 'Eye height', value: p.eyeHeight, min: 6, max: 600, set: (v) => editPath(app, p.id, (pp) => (pp.eyeHeight = v)) },
          speedField(app, p),
          { kind: 'angle', label: 'Tilt', value: p.pitch ?? 0, set: (v) => editPath(app, p.id, (pp) => (pp.pitch = Math.max(-60, Math.min(60, v)) || undefined)) },
          { kind: 'checkbox', label: 'Closed loop', value: !!p.closed, set: (v) => editPath(app, p.id, (pp) => (pp.closed = v || undefined)) },
          { kind: 'info', label: 'Length', value: formatLength(sampled.length) },
          { kind: 'info', label: 'Duration', value: formatDuration(sampled.length / Math.max(p.speed, 1)) },
          { kind: 'info', label: 'Points', value: String(p.points.length) },
        ],
      },
      {
        title: 'Walkthrough',
        order: 1,
        fields: [
          { kind: 'button', label: '▶ Play in 3D', primary: true, run: () => rt?.player.playPath(p.id) },
          { kind: 'button', label: '● Record Video…', run: () => app.runCommand('cameras.playPath') },
          {
            kind: 'button',
            label: 'Reverse Direction',
            run: () => editPath(app, p.id, (pp) => (pp.points = [...pp.points].reverse())),
          },
          ...(p.points.length > 2
            ? [{ kind: 'button' as const, label: 'Remove Last Point', run: () => editPath(app, p.id, (pp) => (pp.points = pp.points.slice(0, -1))) }]
            : []),
          { kind: 'button', label: 'Delete', danger: true, run: () => app.editor.deleteSelection() },
        ],
      },
    ];
  },
});

/** A new walkthrough path id/name for a level. */
export function newPath(d: PlanData, levelId: string, points: Vec2[], eyeHeight: number, speed: number): WalkPath {
  const used = pathsOf(d).map((p) => p.name);
  let n = 1;
  while (used.includes(`Path ${n}`)) n += 1;
  return { id: newId('wp'), levelId, name: `Path ${n}`, points, eyeHeight, speed };
}
