// Plan tools (toolbar group "Cameras"): Camera (Chief's Full Camera),
// Section/Elevation, Wall Elevation and Walkthrough Path.

import type { App } from '../../core/app';
import { closestOnSegment, dist, pointInPolygon, type Vec2 } from '../../core/geometry';
import type { PlanData, Room } from '../../core/model';
import { registerTool, registerToolGroup, type Field, type PropSection } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import { isMetric } from '../../core/units';
import { roomCeilingHeight, roomName } from '../rooms/index';
import { cameraDefaults, camerasOf, newCameraId, pathsOf, sectionClip, viewOf, type CameraDefaults, type SectionData } from './data';
import { newPath, refitStored } from './entities';
import { catmullRom, chooseLookSide, cleanPath, lineFrame, nextLetterLabel, nextNumberedName, targetFrom, uniqueName } from './math';
import { runtime } from './runtime';
import { drawCamera, drawSectionMarker, drawWalkPath, PATH } from './symbols';

registerToolGroup({ id: 'cameras', label: 'Cameras', order: 95 });

const MIN_DRAG = 12;

const ICONS = {
  camera:
    '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4.5" width="9" height="7" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M10.5 7.2 14.5 5v6l-4-2.2z" fill="currentColor"/><path d="M3.5 4.5V3h3v1.5" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  section:
    '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M5 11.5h6" stroke="currentColor" stroke-width="1.2" stroke-dasharray="2.2 1.1 0.8 1.1"/><path d="M0.9 10.2 2.9 4.2l2 6zM11.1 10.2l2-6 2 6z" fill="currentColor"/><circle cx="2.9" cy="11.5" r="2.1" fill="var(--panel, #fff)" stroke="currentColor" stroke-width="1.2"/><circle cx="13.1" cy="11.5" r="2.1" fill="var(--panel, #fff)" stroke="currentColor" stroke-width="1.2"/></svg>',
  backClipped:
    '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M1.5 4.5h13" stroke="currentColor" stroke-width="1.3" stroke-dasharray="2.6 1.2 0.8 1.2"/><path d="M1.5 13.5h13" stroke="currentColor" stroke-width="1" stroke-dasharray="1.6 1.4"/><path d="M8 5.5v6.2" stroke="currentColor" stroke-width="1.2"/><path d="m5.6 9.6 2.4 3 2.4-3z" fill="currentColor"/><circle cx="8" cy="4.5" r="1.8" fill="var(--panel, #fff)" stroke="currentColor" stroke-width="1.1"/></svg>',
  wall: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="1.5" width="13" height="9" fill="none" stroke="currentColor" stroke-width="1.3"/><rect x="4" y="3.8" width="3.2" height="4.4" fill="none" stroke="currentColor" stroke-width="1"/><path d="M9.5 10.5V5.5h3v5" fill="none" stroke="currentColor" stroke-width="1"/><path d="M8 15.5v-3.2M6.4 13.6 8 12l1.6 1.6" fill="none" stroke="currentColor" stroke-width="1.2"/></svg>',
  path: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M2 13.5c3.5 0 2.5-5 6-5s2.5-5 6-5" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="2" cy="13.5" r="1.6" fill="currentColor"/><path d="m11.4 1.6 3 1.8-2.2 2.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/></svg>',
};

function setDefaults(app: App, fn: (c: Partial<CameraDefaults>) => void): void {
  app.store.commit((d) => {
    const c = { ...(d.settings.cameraDefaults ?? {}) };
    fn(c);
    d.settings.cameraDefaults = c;
  });
}

type BoolKey = { [K in keyof CameraDefaults]: CameraDefaults[K] extends boolean ? K : never }[keyof CameraDefaults];

function check(app: App, label: string, key: BoolKey): Field {
  return { kind: 'checkbox', label, value: cameraDefaults(app.store.data)[key], set: (v) => setDefaults(app, (x) => (x[key] = v)) };
}

function backdropDefault(app: App, mode: 'sectionBackdrop' | 'wallBackdrop', color: 'sectionBackdropColor' | 'wallBackdropColor'): Field[] {
  const c = cameraDefaults(app.store.data);
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Background',
      value: c[mode],
      options: [
        { value: 'plan', label: 'Use Plan/Detail Background' },
        { value: 'custom', label: 'Use Custom Color' },
      ],
      set: (v) => setDefaults(app, (x) => (x[mode] = v === 'custom' ? 'custom' : 'plan')),
    },
  ];
  if (c[mode] === 'custom') fields.push({ kind: 'color', label: 'Color', value: c[color], set: (v) => setDefaults(app, (x) => (x[color] = v)) });
  return fields;
}

/** 3D View Defaults: options for every 3D view [M p.1149]. */
export function viewDefaultFields(app: App): Field[] {
  return [check(app, 'Camera Bumps Off Walls', 'bumpWalls'), check(app, 'Always Display Active Cameras', 'alwaysShowActive')];
}

/** Full Camera Defaults (also the Camera tool's settings while nothing is selected). */
export function cameraDefaultFields(app: App): Field[] {
  const c = cameraDefaults(app.store.data);
  return [
    { kind: 'number', label: 'Field of View', value: c.fov, min: 10, max: 120, step: 1, unit: '°', set: (v) => setDefaults(app, (x) => (x.fov = v)) },
    { kind: 'length', label: 'Height Above Floor', value: c.eyeHeight, min: 6, max: 1200, set: (v) => setDefaults(app, (x) => (x.eyeHeight = v)) },
    { kind: 'angle', label: 'Tilt Angle', value: c.pitch, set: (v) => setDefaults(app, (x) => (x.pitch = Math.max(-80, Math.min(80, v)))) },
    check(app, 'Show Shadows', 'cameraShadows'),
  ];
}

/** Perspective / Orthographic Floor Overview Defaults. */
export function floorOverviewDefaultFields(app: App, ortho: boolean): Field[] {
  const c = cameraDefaults(app.store.data);
  if (ortho) return [check(app, 'Poché', 'orthoFloorPoche'), check(app, 'Show Lower Floors', 'orthoFloorLower'), check(app, 'Show Shadows', 'orthoShadows')];
  return [
    check(app, 'Poché', 'floorPoche'),
    { kind: 'number', label: 'Field of View', value: c.floorFov, min: 10, max: 120, step: 1, unit: '°', set: (v) => setDefaults(app, (x) => (x.floorFov = v)) },
    check(app, 'Show Lower Floors', 'floorLower'),
  ];
}

/** Orthographic Full Overview Defaults (isometric overviews too). */
export function orthoOverviewDefaultFields(app: App): Field[] {
  return [check(app, 'Show Shadows', 'orthoShadows')];
}

/** Cross Section/Elevation Defaults (auto elevations too). */
export function sectionDefaultFields(app: App): Field[] {
  return [check(app, 'Poché', 'sectionPoche'), check(app, 'Clip Sides', 'sectionClipSides'), ...backdropDefault(app, 'sectionBackdrop', 'sectionBackdropColor')];
}

/** Back Clipped Cross Section Defaults (its back clip is set by the drag). */
export function backClippedDefaultFields(app: App): Field[] {
  return [check(app, 'Poché', 'backClippedPoche'), check(app, 'Clip Sides', 'sectionClipSides'), ...backdropDefault(app, 'sectionBackdrop', 'sectionBackdropColor')];
}

/** Wall Elevation Defaults. */
export function wallElevationDefaultFields(app: App): Field[] {
  return [check(app, 'Poché', 'wallPoche'), ...backdropDefault(app, 'wallBackdrop', 'wallBackdropColor')];
}

export function pathDefaultFields(app: App): Field[] {
  const c = cameraDefaults(app.store.data);
  const metric = isMetric();
  const per = metric ? 39.37007874 : 12;
  return [
    { kind: 'length', label: 'Height Above Floor', value: c.pathEyeHeight, min: 6, max: 600, set: (v) => setDefaults(app, (x) => (x.pathEyeHeight = v)) },
    {
      kind: 'number',
      label: 'Speed',
      value: Math.round((c.pathSpeed / per) * 100) / 100,
      min: 0.1,
      max: 60,
      step: 0.1,
      unit: metric ? 'm/s' : 'ft/s',
      set: (v) => setDefaults(app, (x) => (x.pathSpeed = v * per)),
    },
  ];
}

// ---------------------------------------------------------------------------
// Camera tool (Chief's Full Camera): click where the camera stands, drag
// toward what it looks at, release at the focal point.

const cam: { start: Vec2 | null; cur: Vec2 | null } = { start: null, cur: null };

function previewCamera(app: App, start: Vec2, end: Vec2): SavedCamera {
  const defs = cameraDefaults(app.store.data);
  const level = app.level();
  // Above the room's floor inside a room, above the ground outside (core View3D.cameraFloorAt).
  const floor = app.view3d?.cameraFloorAt?.(start, level.id) ?? level.elevation;
  const position = { x: start.x, y: floor + defs.eyeHeight, z: start.y };
  const heading = Math.atan2(end.y - start.y, end.x - start.x);
  return {
    id: 'preview',
    name: '',
    kind: 'perspective',
    position,
    target: targetFrom(position, heading, (defs.pitch * Math.PI) / 180, Math.max(dist(start, end), 1)),
    fov: defs.fov,
    view: 'camera',
    levelId: level.id,
    eyeHeight: defs.eyeHeight,
  };
}

registerTool({
  id: 'camera',
  label: 'Camera',
  group: 'cameras',
  menu: '3D/Cameras',
  order: 1,
  icon: ICONS.camera,
  cursor: 'crosshair',
  hint: () =>
    cam.start
      ? 'Release at the camera\'s focal point (Shift: any angle). Esc cancels.'
      : 'Camera: click where the camera stands and drag toward what it should look at. The view opens in 3D.',
  activate: () => {
    cam.start = null;
    cam.cur = null;
  },
  deactivate: () => {
    cam.start = null;
    cam.cur = null;
  },
  pointerDown(_app, e) {
    cam.start = e.snap({ joints: false, walls: false }).point;
    cam.cur = cam.start;
  },
  pointerMove(_app, e) {
    if (cam.start) cam.cur = e.snap({ from: cam.start, free: e.shift, joints: false, walls: false }).point;
  },
  pointerUp(app) {
    const start = cam.start;
    const end = cam.cur;
    cam.start = null;
    cam.cur = null;
    if (!start || !end) return;
    if (dist(start, end) < MIN_DRAG) {
      app.ui.setHint('Drag from the camera position toward what it should look at.');
      return;
    }
    const c = previewCamera(app, start, end);
    c.id = newCameraId();
    c.name = nextNumberedName('Camera', camerasOf(app.store.data).map((x) => x.name));
    Object.assign(c, runtime()?.views.initialLook('camera', false) ?? {});
    app.store.commit((d) => {
      d.cameras ??= [];
      d.cameras.push(c);
    });
    app.setTool('select');
    app.select({ type: 'camera', id: c.id });
    runtime()?.views.open(c.id);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && cam.start) {
      cam.start = null;
      cam.cur = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (!cam.start || !cam.cur || dist(cam.start, cam.cur) < 1) return;
    drawCamera(d, previewCamera(app, cam.start, cam.cur), { zoom: app.editor.zoom, active: true });
  },
  idleProps: (app): PropSection[] => [{ title: 'Full Camera Defaults', fields: cameraDefaultFields(app) }],
});

// ---------------------------------------------------------------------------
// Section/Elevation tool: drag a line across the plan. The view looks
// perpendicular to it, toward the building, with everything on the viewer's
// side of the line cut away (outside the building it's an elevation).

const sec: { start: Vec2 | null; cur: Vec2 | null } = { start: null, cur: null };

function modelCenter(app: App): Vec2 {
  const views = runtime()?.views;
  if (views) {
    const b = views.modelBounds();
    return { x: (b.min.x + b.max.x) / 2, y: (b.min.z + b.max.z) / 2 };
  }
  const walls = app.store.data.walls;
  if (!walls.length) return { x: 0, y: 0 };
  let x = 0;
  let y = 0;
  for (const w of walls) {
    x += w.a.x + w.b.x;
    y += w.a.y + w.b.y;
  }
  return { x: x / (walls.length * 2), y: y / (walls.length * 2) };
}

function previewSection(app: App, a: Vec2, b: Vec2): SectionData {
  const defs = cameraDefaults(app.store.data);
  const s: SectionData = { a, b, look: chooseLookSide(a, b, modelCenter(app)) };
  if (defs.sectionClipSides) s.clipSides = true;
  return s;
}

/**
 * Back Clipped Cross Section [M p.1155]: the click is the camera on the cut
 * line, the drag is its line of sight and the release point the back clip.
 * The cut line runs square to the drag, across the whole model.
 */
export function backClippedSection(app: App, p: Vec2, q: Vec2, bounds?: { min: Vec2; max: Vec2 }): SectionData {
  const depth = Math.max(dist(p, q), 1);
  const dir = { x: (q.x - p.x) / depth, y: (q.y - p.y) / depth };
  // The line's right normal (lineFrame) is the look direction.
  const u = { x: dir.y, y: -dir.x };
  let half = 120;
  if (bounds) {
    for (const x of [bounds.min.x, bounds.max.x]) for (const y of [bounds.min.y, bounds.max.y]) half = Math.max(half, Math.abs((x - p.x) * u.x + (y - p.y) * u.y) + 24);
  }
  half = Math.round(half);
  const s: SectionData = { a: { x: p.x - u.x * half, y: p.y - u.y * half }, b: { x: p.x + u.x * half, y: p.y + u.y * half }, look: 1, backClip: Math.round(depth * 100) / 100 };
  if (cameraDefaults(app.store.data).sectionClipSides) s.clipSides = true;
  return s;
}

function planBounds(): { min: Vec2; max: Vec2 } | undefined {
  const b = runtime()?.views.modelBounds();
  return b ? { min: { x: b.min.x, y: b.min.z }, max: { x: b.max.x, y: b.max.z } } : undefined;
}

function addSection(app: App, s: SectionData, backClipped: boolean): void {
  const label = nextLetterLabel(sectionLabels(app.store.data));
  const c: SavedCamera = {
    id: newCameraId(),
    name: uniqueName(`Section ${label}`, camerasOf(app.store.data).map((x) => x.name)),
    kind: 'orthographic',
    position: { x: 0, y: 0, z: 0 },
    target: { x: 0, y: 0, z: 1 },
    fov: 240,
    view: 'section',
    section: s,
    clip: sectionClip(s),
    label,
    fit: true,
    ...(runtime()?.views.initialLook('section', true, backClipped) ?? {}),
  };
  if (backClipped) c.backClipped = true;
  refitStored(c);
  app.store.commit((d) => {
    d.cameras ??= [];
    d.cameras.push(c);
  });
  app.setTool('select');
  app.select({ type: 'camera', id: c.id });
  runtime()?.views.open(c.id);
}

function sectionLabels(d: PlanData): string[] {
  return camerasOf(d)
    .filter((c) => viewOf(c) === 'section')
    .map((c) => c.label ?? '');
}

registerTool({
  id: 'section',
  label: 'Section/Elevation',
  group: 'cameras',
  menu: '3D/Views',
  order: 120,
  icon: ICONS.section,
  cursor: 'crosshair',
  hint: () =>
    sec.start
      ? 'Release to finish the cut line. The view looks toward the building (turn it with Camera Angle in its specification). Esc cancels.'
      : 'Section/Elevation: drag a line across the plan to cut a cross section (or beside the house for an elevation).',
  activate: () => {
    sec.start = null;
    sec.cur = null;
  },
  deactivate: () => {
    sec.start = null;
    sec.cur = null;
  },
  pointerDown(_app, e) {
    sec.start = e.snap({ joints: false, walls: false }).point;
    sec.cur = sec.start;
  },
  pointerMove(_app, e) {
    if (sec.start) sec.cur = e.snap({ from: sec.start, free: e.shift, joints: false, walls: false }).point;
  },
  pointerUp(app) {
    const a = sec.start;
    const b = sec.cur;
    sec.start = null;
    sec.cur = null;
    if (!a || !b) return;
    if (dist(a, b) < MIN_DRAG) {
      app.ui.setHint('Drag a line across the plan where the section should cut.');
      return;
    }
    addSection(app, previewSection(app, a, b), false);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && sec.start) {
      sec.start = null;
      sec.cur = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (!sec.start || !sec.cur || dist(sec.start, sec.cur) < 1) return;
    const s = previewSection(app, sec.start, sec.cur);
    drawSectionMarker(d, s, { zoom: app.editor.zoom, kind: 'section', label: nextLetterLabel(sectionLabels(app.store.data)), active: true, preview: true });
  },
  idleProps: (app): PropSection[] => [{ title: 'Cross Section/Elevation Defaults', fields: sectionDefaultFields(app) }],
});

const bcs: { start: Vec2 | null; cur: Vec2 | null } = { start: null, cur: null };

registerTool({
  id: 'section-back-clipped',
  label: 'Back Clipped Cross Section',
  group: 'cameras',
  menu: '3D/Views',
  order: 120.5,
  icon: ICONS.backClipped,
  cursor: 'crosshair',
  hint: () =>
    bcs.start
      ? 'Release where the view should end: only what lies between the cut line and here is shown. Esc cancels.'
      : 'Back Clipped Cross Section: click where the cut goes and drag the line of sight into the model.',
  activate: () => {
    bcs.start = null;
    bcs.cur = null;
  },
  deactivate: () => {
    bcs.start = null;
    bcs.cur = null;
  },
  pointerDown(_app, e) {
    bcs.start = e.snap({ joints: false, walls: false }).point;
    bcs.cur = bcs.start;
  },
  pointerMove(_app, e) {
    if (bcs.start) bcs.cur = e.snap({ from: bcs.start, free: e.shift, joints: false, walls: false }).point;
  },
  pointerUp(app) {
    const p = bcs.start;
    const q = bcs.cur;
    bcs.start = null;
    bcs.cur = null;
    if (!p || !q) return;
    if (dist(p, q) < MIN_DRAG) {
      app.ui.setHint('Drag from the cut line in the direction the view looks; release where it should end.');
      return;
    }
    addSection(app, backClippedSection(app, p, q, planBounds()), true);
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && bcs.start) {
      bcs.start = null;
      bcs.cur = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    if (!bcs.start || !bcs.cur || dist(bcs.start, bcs.cur) < 1) return;
    const s = backClippedSection(app, bcs.start, bcs.cur, planBounds());
    d.line(bcs.start, bcs.cur, { color: '#2f7de1', width: 1, dash: [4, 3] });
    drawSectionMarker(d, s, { zoom: app.editor.zoom, kind: 'section', label: nextLetterLabel(sectionLabels(app.store.data)), active: true, preview: true });
  },
  idleProps: (app): PropSection[] => [{ title: 'Back Clipped Cross Section Defaults', fields: backClippedDefaultFields(app) }],
});

// ---------------------------------------------------------------------------
// Wall Elevation tool: click inside a room near a wall (or drag toward it)
// for an interior elevation of that wall, clipped to the room.

interface WallTarget {
  room: Room;
  e0: Vec2;
  e1: Vec2;
  /** Unit normal from the wall face into the room. */
  n: Vec2;
  depth: number;
  thickness: number;
}

const wel: { start: Vec2 | null; cur: Vec2 | null; hover: Vec2 | null } = { start: null, cur: null, hover: null };

function collinear(a: Vec2, b: Vec2, c: Vec2): boolean {
  const ux = b.x - a.x;
  const uy = b.y - a.y;
  const vx = c.x - b.x;
  const vy = c.y - b.y;
  const L1 = Math.hypot(ux, uy);
  const L2 = Math.hypot(vx, vy);
  if (L1 < 1e-6 || L2 < 1e-6) return true;
  return Math.abs(ux * vy - uy * vx) / (L1 * L2) < 0.01 && ux * vx + uy * vy > 0;
}

/** The room wall a Wall Elevation at p (looking along `toward`, if given) would show. */
export function wallTarget(app: App, p: Vec2, toward: Vec2 | null): WallTarget | null {
  const room = app.store.rooms(app.levelId).find((r) => pointInPolygon(p, r.inner));
  if (!room) return null;
  const poly = room.inner;
  const n = poly.length;
  if (n < 3) return null;
  let best = -1;
  if (toward && Math.hypot(toward.x, toward.y) > 1e-6) {
    let bestT = Infinity;
    for (let i = 0; i < n; i++) {
      const a = poly[i];
      const b = poly[(i + 1) % n];
      const ex = b.x - a.x;
      const ey = b.y - a.y;
      const den = toward.x * ey - toward.y * ex;
      if (Math.abs(den) < 1e-9) continue;
      const t = ((a.x - p.x) * ey - (a.y - p.y) * ex) / den;
      const s = ((a.x - p.x) * toward.y - (a.y - p.y) * toward.x) / den;
      if (t > 1e-6 && s >= -1e-6 && s <= 1 + 1e-6 && t < bestT) {
        bestT = t;
        best = i;
      }
    }
  }
  if (best < 0) {
    let bestD = Infinity;
    for (let i = 0; i < n; i++) {
      const c = closestOnSegment(p, poly[i], poly[(i + 1) % n]);
      if (c.d < bestD) {
        bestD = c.d;
        best = i;
      }
    }
  }
  // Merge collinear neighbours so a wall broken by a T-junction reads as one face.
  let i0 = best;
  let i1 = (best + 1) % n;
  for (let k = 0; k < n && collinear(poly[(i0 - 1 + n) % n], poly[i0], poly[i1]); k++) i0 = (i0 - 1 + n) % n;
  for (let k = 0; k < n && collinear(poly[i0], poly[i1], poly[(i1 + 1) % n]); k++) i1 = (i1 + 1) % n;
  const e0 = poly[i0];
  const e1 = poly[i1];
  const { u, length } = lineFrame(e0, e1);
  if (length < 6) return null;
  let nn = { x: -u.y, y: u.x };
  let depth = (p.x - e0.x) * nn.x + (p.y - e0.y) * nn.y;
  if (depth < 0) {
    nn = { x: -nn.x, y: -nn.y };
    depth = -depth;
  }
  // Thickness of the wall behind the face.
  const mid = { x: (e0.x + e1.x) / 2, y: (e0.y + e1.y) / 2 };
  let thickness = app.store.data.settings.interiorWallThickness;
  let bestErr = Infinity;
  for (const id of room.wallIds) {
    const w = app.store.wall(id);
    if (!w) continue;
    const c = closestOnSegment(mid, w.a, w.b);
    const err = Math.abs(c.d - w.thickness / 2);
    if (err < bestErr && err < 2) {
      bestErr = err;
      thickness = w.thickness;
    }
  }
  return { room, e0, e1, n: nn, depth: Math.max(depth, 6), thickness };
}

function wallSection(app: App, t: WallTarget): SectionData {
  const { u } = lineFrame(t.e0, t.e1);
  const level = app.level();
  const a = { x: t.e0.x + t.n.x * t.depth - u.x * 0.25, y: t.e0.y + t.n.y * t.depth - u.y * 0.25 };
  const b = { x: t.e1.x + t.n.x * t.depth + u.x * 0.25, y: t.e1.y + t.n.y * t.depth + u.y * 0.25 };
  const mid = { x: (t.e0.x + t.e1.x) / 2, y: (t.e0.y + t.e1.y) / 2 };
  const ceiling = roomCeilingHeight(app, t.room);
  return {
    a,
    b,
    look: chooseLookSide(a, b, mid),
    backClip: t.depth + t.thickness + 2,
    clipSides: true,
    clipY: [level.elevation - 0.5, level.elevation + ceiling + 0.5],
    roomId: t.room.id,
  };
}

registerTool({
  id: 'wall-elevation',
  label: 'Wall Elevation',
  group: 'cameras',
  menu: '3D/Views',
  order: 121,
  icon: ICONS.wall,
  cursor: 'crosshair',
  hint: () => 'Wall Elevation: click inside a room near the wall to show (or drag toward it). Shows that wall and everything in front of it.',
  activate: () => {
    wel.start = null;
    wel.cur = null;
    wel.hover = null;
  },
  deactivate: () => {
    wel.start = null;
    wel.cur = null;
    wel.hover = null;
  },
  pointerDown(_app, e) {
    wel.start = e.p;
    wel.cur = e.p;
  },
  pointerMove(_app, e) {
    if (wel.start) wel.cur = e.p;
    else wel.hover = e.p;
  },
  pointerUp(app) {
    const start = wel.start;
    const cur = wel.cur;
    wel.start = null;
    wel.cur = null;
    if (!start) return;
    const toward = cur && dist(start, cur) >= MIN_DRAG ? { x: cur.x - start.x, y: cur.y - start.y } : null;
    const t = wallTarget(app, start, toward);
    if (!t) {
      app.ui.toast('Click inside a room, near the wall you want to see.', 'error');
      return;
    }
    const s = wallSection(app, t);
    const level = app.level();
    const used = camerasOf(app.store.data);
    const label = String(used.filter((c) => viewOf(c) === 'wall-elevation').reduce((m, c) => Math.max(m, Number(c.label) || 0), 0) + 1);
    const base = roomName(t.room);
    const c: SavedCamera = {
      id: newCameraId(),
      name: nextNumberedName(`${base === 'Room' ? 'Wall' : base} Elevation`, used.map((x) => x.name)),
      kind: 'orthographic',
      position: { x: 0, y: 0, z: 0 },
      target: { x: 0, y: 0, z: 1 },
      fov: 120,
      view: 'wall-elevation',
      levelId: level.id,
      section: s,
      clip: sectionClip(s),
      label,
      fit: true,
      ...(runtime()?.views.initialLook('wall-elevation', true) ?? {}),
    };
    refitStored(c);
    app.store.commit((d) => {
      d.cameras ??= [];
      d.cameras.push(c);
    });
    app.setTool('select');
    app.select({ type: 'camera', id: c.id });
    runtime()?.views.open(c.id);
  },
  idleProps: (app): PropSection[] => [{ title: 'Wall Elevation Defaults', fields: wallElevationDefaultFields(app) }],
  keyDown(_app, e) {
    if (e.key === 'Escape' && wel.start) {
      wel.start = null;
      wel.cur = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const at = wel.start ?? wel.hover;
    if (!at) return;
    const toward = wel.start && wel.cur && dist(wel.start, wel.cur) >= MIN_DRAG ? { x: wel.cur.x - wel.start.x, y: wel.cur.y - wel.start.y } : null;
    const t = wallTarget(app, at, toward);
    if (!t) return;
    const s = wallSection(app, t);
    d.line(t.e0, t.e1, { color: '#2f7de1', width: 4 });
    drawSectionMarker(d, s, { zoom: app.editor.zoom, kind: 'wall-elevation', label: '', active: true, preview: true });
  },
});

// ---------------------------------------------------------------------------
// Walkthrough Path tool: click points; double-click, Enter or right-click finishes.

const wp: { points: Vec2[]; hover: Vec2 | null; lastRaw: Vec2 | null } = { points: [], hover: null, lastRaw: null };

function finishPath(app: App): void {
  const pts = cleanPath(wp.points, false, 2);
  wp.points = [];
  wp.hover = null;
  wp.lastRaw = null;
  if (pts.length < 2) {
    app.ui.setHint('A walkthrough path needs at least two points.');
    return;
  }
  const defs = cameraDefaults(app.store.data);
  const levelId = app.levelId;
  let id = '';
  app.store.commit((d) => {
    const p = newPath(d, levelId, pts, defs.pathEyeHeight, defs.pathSpeed);
    id = p.id;
    d.walkPaths ??= [];
    d.walkPaths.push(p);
  });
  app.setTool('select');
  if (id) app.select({ type: 'walkpath', id });
  app.ui.toast('Walkthrough path added. Play it with Walkthrough Along Path on the Edit Toolbar, or 3D › Walkthroughs › Play Walkthrough.', 'success');
}

registerTool({
  id: 'walk-path',
  label: 'Walkthrough Path',
  group: 'cameras',
  menu: '3D/Record',
  order: 240,
  icon: ICONS.path,
  cursor: 'crosshair',
  hint: () =>
    wp.points.length
      ? `Walkthrough Path: ${wp.points.length} point${wp.points.length === 1 ? '' : 's'}. Click to add, double-click / Enter / right-click to finish, Backspace removes the last point, Esc cancels.`
      : 'Walkthrough Path: click along the route the camera should walk.',
  activate: () => {
    wp.points = [];
    wp.hover = null;
    wp.lastRaw = null;
  },
  deactivate: () => {
    wp.points = [];
    wp.hover = null;
    wp.lastRaw = null;
  },
  pointerDown(app, e) {
    if (e.button === 2) {
      finishPath(app);
      return;
    }
    const last = wp.points[wp.points.length - 1];
    // A second press where the last one was (the double-click that finishes) adds nothing. Compare
    // where the mouse was, not the snapped point: snapping from the new point can land somewhere else.
    if (last && wp.lastRaw && dist(wp.lastRaw, e.p) < 8 / Math.max(app.editor.zoom, 0.01)) return;
    const q = e.snap({ from: last ?? null, free: e.shift, joints: false, walls: false }).point;
    if (!last || dist(last, q) > 1) {
      wp.points.push(q);
      wp.lastRaw = { ...e.p };
    }
  },
  pointerMove(_app, e) {
    const last = wp.points[wp.points.length - 1];
    wp.hover = e.snap({ from: last ?? null, free: e.shift, joints: false, walls: false }).point;
  },
  doubleClick(app) {
    if (wp.points.length >= 2) finishPath(app);
  },
  keyDown(app, e) {
    if (e.key === 'Enter' && wp.points.length) {
      finishPath(app);
      return true;
    }
    if (e.key === 'Escape' && wp.points.length) {
      wp.points = [];
      wp.lastRaw = null;
      return true;
    }
    if (e.key === 'Backspace' && wp.points.length) {
      wp.points.pop();
      wp.lastRaw = null;
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const pts = [...wp.points];
    if (wp.hover && (!pts.length || dist(pts[pts.length - 1], wp.hover) > 1)) pts.push(wp.hover);
    if (!pts.length) return;
    if (pts.length >= 2) {
      // The part already placed solid, the rubber band to the cursor dashed.
      const placed = wp.points.length >= 2 ? catmullRom(wp.points, { step: 6 }) : [];
      if (placed.length) d.poly(placed, { stroke: { color: PATH, width: 1.5 } });
      drawWalkPath(d, { points: pts, name: '' }, { zoom: app.editor.zoom, preview: true });
    } else d.circle(pts[0], 3, { fill: PATH });
  },
  idleProps: (app): PropSection[] => [{ title: 'Walkthrough Path Defaults', fields: pathDefaultFields(app) }],
});

/** Number of walkthrough paths on a level (for menus). */
export function pathsOnLevel(app: App, levelId: string): number {
  return pathsOf(app.store.data).filter((p) => p.levelId === levelId).length;
}
