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
import { camerasOf, cameraDefaults, findCamera, findPath, isSectionView, newCameraId, newPathId, onAllFloors, pathsOf, sectionClip, viewOf, type WalkPath } from './data';
import { isKeyFrame, pathDuration, pathTracks, type KeyFrame, type KeyName } from './keys';
import { formatDuration, headingPitch, nextLetterLabel, nextNumberedName, samplePath, targetFrom, uniqueName } from './math';
import { runtime } from './runtime';
import { cameraSections, openCameraSpec, storedTarget } from './spec';
import { drawCamera, drawSectionMarker, drawWalkPath, symbolScale } from './symbols';

/** Layer the open view's symbol is drawn on when Always Display Active Cameras keeps it showing (not a listed layer, so always visible). */
const ACTIVE_LAYER = 'cameras-active';

registerLayer({ id: 'cameras', name: 'Cameras', group: 'Annotation', order: 92 });
registerLayer({ id: 'section-markers', name: 'Section & Elevation Markers', group: 'Annotation', order: 93 });
registerLayer({ id: 'walk-paths', name: 'Walkthrough Paths', group: 'Annotation', order: 94 });

/** The floor a camera's plan symbol shows on (undefined = every floor; PLAN DISPLAY › Display on All Floors). */
export function cameraLevel(c: SavedCamera): string | undefined {
  return onAllFloors(c) ? undefined : c.levelId;
}

function rot(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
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
  // Open Object / double-click: the camera's Specification dialog (Chief); Open Camera View opens the view.
  open(app, id) {
    openCameraSpec(app, id);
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
    if (p) p.points = p.points.map((q) => ({ ...q, x: q.x + delta.x, y: q.y + delta.y }));
  },
  rotate(d, id, angle, about) {
    const p = findPath(d, id);
    if (p) p.points = p.points.map((q) => ({ ...q, ...rot(q, about, angle) }));
  },
  copy: (app, id) => findPath(app.store.data, id),
  paste(d, data, levelId, delta) {
    const src = data as WalkPath;
    if (!src || !Array.isArray(src.points)) return null;
    const p: WalkPath = JSON.parse(JSON.stringify(src)) as WalkPath;
    p.id = newPathId();
    p.levelId = levelId;
    p.name = uniqueName(src.name, pathsOf(d).map((x) => x.name));
    p.points = p.points.map((q) => ({ ...q, x: q.x + delta.x, y: q.y + delta.y }));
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
            const q = e.snap({ from: prev ?? null, free: e.shift }).point;
            // A key frame stays on its point.
            pp.points[i] = { ...pp.points[i], x: q.x, y: q.y };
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
              const sp = e.snap({ free: e.shift }).point;
              const q = { x: sp.x, y: sp.y };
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
    d.text({ x: p0.x, y: p0.y + 14 * px }, `${formatLength(sampled.length)} · ${formatDuration(pathDuration(path))}`, {
      px: 11,
      color: '#2f7de1',
      bg: 'rgba(255,255,255,0.92)',
      bold: true,
    });
    // Frame numbers, as the Walkthrough Path Specification's Key Frames list names them.
    path.points.forEach((q, i) => {
      if (i === 0 || isKeyFrame(q.key)) return;
      d.text({ x: q.x + 6 * px, y: q.y - 6 * px }, String(i + 1), { px: 10, color: '#6d28d9', bg: 'rgba(255,255,255,0.85)', align: 'left', baseline: 'bottom' });
    });
    // The Selected Key Frame (Chief: the Selected Edge Handle Fill colour).
    const picked = pickedFrame.get(path.id);
    const at = picked !== undefined ? path.points[picked] : undefined;
    if (at) d.circle(at, 7 * px, { stroke: { color: '#ff8c00', width: 2 } });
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
    const alwaysActive = cameraDefaults(app.store.data).alwaysShowActive;
    for (const c of camerasOf(app.store.data)) {
      const lv = cameraLevel(c);
      if (lv !== undefined && lv !== level.id) continue;
      const ref = { type: 'camera', id: c.id };
      const active = !!views?.isActive(c.id);
      // 3D View Defaults › Always Display Active Cameras: the open view's symbol shows whatever its layer.
      const layerOf = (own: string): string => (active && alwaysActive && !opts.print && !app.isLayerVisible(own) ? ACTIVE_LAYER : own);
      if (isSectionView(c)) {
        d.with({ layer: layerOf('section-markers') }, () =>
          drawSectionMarker(d, c.section!, { zoom: opts.zoom, kind: viewOf(c), label: c.label ?? '', ref, active, name: c.noLabel ? undefined : c.name }),
        );
      } else if (c.kind === 'perspective' && viewOf(c) === 'camera') {
        // Camera symbols are an on-screen reference (Chief doesn't print them).
        // Overviews look at the whole model from far away; they live in the
        // Project Browser rather than stretching the plan out to their position.
        if (opts.print) continue;
        d.with({ layer: layerOf('cameras') }, () => drawCamera(d, c, { zoom: opts.zoom, ref, active, label: !c.noLabel }));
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

registerProps({
  id: 'camera',
  type: 'camera',
  order: 0,
  sections(app, ref): PropSection[] | null {
    if (!findCamera(app.store.data, ref.id)) return null;
    return cameraSections(app, storedTarget(app, ref.id));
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

/** The frame picked in each path's Key Frames list (by path id), kept while its dialog refreshes. */
const pickedFrame = new Map<string, number>();

/** Pick a path's frame in the Key Frames list (e.g. the one nearest a click). */
export function pickKeyFrame(pathId: string, index: number): void {
  pickedFrame.set(pathId, index);
}

/** The frame picked on a path (its Selected Key Frame), if any. */
export function pickedKeyFrame(pathId: string): number | undefined {
  return pickedFrame.get(pathId);
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = '', text = ''): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  return e;
}

/** Degrees in (-180, 180]. */
const wrapDeg = (a: number): number => {
  const w = ((((a + 180) % 360) + 360) % 360) - 180;
  return w === -180 ? 180 : w;
};

/**
 * GENERAL panel › Key Frames [M p.1270]: the path's frames on the left (its
 * points; key frames marked), the selected frame's Camera Angle (relative
 * to the path), Tilt Angle, Height, Speed After and Pause on the right.
 * Values show what the camera does there; changing one makes the point a
 * key frame.
 */
export function keyFramesField(app: App, p: WalkPath): Field {
  return {
    kind: 'custom',
    render(box) {
      const sampled = samplePath(p.points, { closed: !!p.closed, step: 3 });
      const tracks = pathTracks(p, sampled);
      const n = p.points.length;
      const metric = isMetric();
      const per = metric ? 39.37007874 : 12;
      const last = (i: number): boolean => !p.closed && i === n - 1;
      const clear = (sel: number): void =>
        editPath(app, p.id, (pp) => {
          if (pp.points[sel]) delete pp.points[sel].key;
        });
      const draw = (focusList = false): void => {
        const sel = Math.max(0, Math.min(pickedFrame.get(p.id) ?? 0, n - 1));
        box.replaceChildren();
        const wrap = el('div', 'cam-keys');
        const list = el('div', 'cam-keys-list');
        list.setAttribute('role', 'listbox');
        list.setAttribute('aria-label', 'Key Frames');
        list.tabIndex = 0;
        const pick = (i: number, focus: boolean): void => {
          pickedFrame.set(p.id, Math.max(0, Math.min(n - 1, i)));
          draw(focus);
          // The plan rings the selected frame.
          app.editor.requestDraw();
        };
        for (let i = 0; i < n; i++) {
          const key = p.points[i].key;
          const row = el('div', `cam-keys-row${i === sel ? ' selected' : ''}${isKeyFrame(key) ? ' key' : ''}`);
          row.setAttribute('role', 'option');
          row.setAttribute('aria-selected', String(i === sel));
          const what = i === 0 ? 'Start' : last(i) ? 'End' : isKeyFrame(key) ? 'Key Frame' : 'Point';
          row.append(
            el('span', 'cam-keys-num', String(i + 1)),
            el('span', 'cam-keys-what', key?.pause ? `${what} (pause)` : what),
            el('span', 'cam-keys-time', `${(tracks.frameTimes[i] ?? 0).toFixed(1)} s`),
          );
          row.addEventListener('click', () => pick(i, true));
          list.append(row);
        }
        list.addEventListener('keydown', (e) => {
          if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Home' || e.key === 'End') {
            e.preventDefault();
            e.stopPropagation();
            pick(e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : sel + (e.key === 'ArrowDown' ? 1 : -1), true);
          }
        });
        const form = el('div', 'cam-keys-form');
        const key: KeyFrame = p.points[sel]?.key ?? {};
        const at = tracks.frameDists[sel] ?? 0;
        const setKey = (name: KeyName, v: number | undefined): void =>
          editPath(app, p.id, (pp) => {
            const pt = pp.points[sel];
            if (!pt) return;
            const next: KeyFrame = { ...(pt.key ?? {}) };
            if (v === undefined) delete next[name];
            else next[name] = v;
            if (isKeyFrame(next)) pt.key = next;
            else delete pt.key;
          });
        const fields: Field[] = [
          { kind: 'info', label: 'Frame', value: `${sel + 1} of ${n}${isKeyFrame(key) ? ' (key frame)' : ''}` },
          { kind: 'info', label: 'Time', value: `${(tracks.frameTimes[sel] ?? 0).toFixed(1)} s` },
        ];
        if (!p.focus) {
          fields.push(
            { kind: 'angle', label: 'Camera Angle', value: Math.round(wrapDeg(tracks.angle(at)) * 10) / 10, set: (v) => setKey('angle', Math.round(wrapDeg(v) * 10) / 10) },
            { kind: 'angle', label: 'Tilt Angle', value: Math.round(tracks.pitch(at) * 10) / 10, set: (v) => setKey('pitch', Math.max(-80, Math.min(80, v))) },
          );
        }
        fields.push({ kind: 'length', label: 'Height', value: Math.round(tracks.eyeHeight(at) * 100) / 100, min: 6, max: 1200, set: (v) => setKey('eyeHeight', v) });
        if (!last(sel)) {
          fields.push({
            kind: 'number',
            label: 'Speed After',
            value: Math.round((tracks.speed(at) / per) * 100) / 100,
            min: 0.1,
            max: 60,
            step: 0.1,
            unit: metric ? 'm/s' : 'ft/s',
            set: (v) => setKey('speed', Math.max(1, v * per)),
          });
        }
        fields.push({ kind: 'checkbox', label: 'Pause Key Frame', value: !!key.pause, set: (v) => setKey('pause', v ? key.pause || 2 : undefined) });
        if (key.pause) fields.push({ kind: 'number', label: 'Pause Duration', value: key.pause, min: 0.1, max: 600, step: 0.5, unit: 's', set: (v) => setKey('pause', Math.max(0.1, v)) });
        if (isKeyFrame(key)) {
          // Start and end frames go back to the path's own settings; others stop being key frames.
          fields.push({ kind: 'button', label: sel === 0 || last(sel) ? 'Use Path Settings' : 'Clear Key Frame', run: () => clear(sel) });
        }
        app.ui.renderFields(form, fields);
        form.append(
          el(
            'div',
            'cam-keys-note',
            p.focus
              ? 'Every frame faces the orbit’s focal point.'
              : 'Camera Angle is measured counterclockwise from the direction of the path. Height, angles and speed change from one key frame to the next.',
          ),
        );
        wrap.append(list, form);
        box.append(wrap);
        if (focusList) list.focus();
      };
      draw();
    },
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
          {
            kind: 'number',
            label: 'Field of View',
            value: Math.round((p.fov ?? cameraDefaults(app.store.data).fov) * 10) / 10,
            min: 10,
            max: 120,
            step: 1,
            unit: '°',
            set: (v) => editPath(app, p.id, (pp) => (pp.fov = Math.max(10, Math.min(120, v)))),
          },
          { kind: 'checkbox', label: 'Closed loop', value: !!p.closed, set: (v) => editPath(app, p.id, (pp) => (pp.closed = v || undefined)) },
          { kind: 'info', label: 'Length', value: formatLength(sampled.length) },
          { kind: 'info', label: 'Duration', value: formatDuration(pathDuration(p)) },
          { kind: 'info', label: 'Points', value: String(p.points.length) },
        ],
      },
      { title: 'Key Frames', panel: 'General', order: 0.5, fields: [keyFramesField(app, p)] },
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
