// Ceiling Planes (Chief: Build > Roof > Ceiling Plane [M p.857]): sloped
// planes drawn like roof planes, with their baseline along the inside face
// of a bearing wall, for vaulted ceilings with a pitch of their own. A room
// whose Flat Ceiling Over This Room is off follows the lowest of the roof's
// underside and the ceiling planes over it (resolve.ts); drawing a plane over
// a room with a flat ceiling turns that flat ceiling off.
//
// The 'ceilingPlane' entity: select by its edges, move, rotate, copy/paste,
// handles for the baseline ends and the upper edge, Specification dialog
// (pitch, baseline height, depth). Build > Roof > Delete Ceiling Planes.

import type { App } from '../../core/app';
import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, closestOnSegment, dist, dot, labelPoint, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, ensureRoomTag, newId, type PlanData } from '../../core/model';
import {
  registerCommand,
  registerDrawer,
  registerEntityType,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerTool,
  roomKind,
  type Field,
  type PropSection,
  type ToolPointer,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import type { PlanePiece } from './geom';
import { pitchText } from './spec';

/** A ceiling plane: a rectangle from its baseline a-b up the slope by `depth`. */
export interface CeilingPlane {
  id: string;
  levelId: string;
  /** Baseline ends (along the inside face of the bearing wall). */
  a: Vec2;
  b: Vec2;
  /** Unit plan vector perpendicular to the baseline, pointing up the slope. */
  up: Vec2;
  /** Horizontal extent up the slope from the baseline. */
  depth: number;
  /** Height of the ceiling at the baseline above the level's floor (the top of the wall plates). */
  height: number;
  /** Rise in inches per 12 inches of run. */
  pitch: number;
}

declare module '../../core/model' {
  interface PlanData {
    ceilingPlanes?: CeilingPlane[];
  }
}

export const CEILING_PLANE_TOOL = 'roof.ceilingPlane';
const LAYER = 'ceiling-planes';
const INK = '#6c675b';
const PREVIEW = '#2f7de1';
const EDGE: Stroke = { color: INK, width: 1, dash: [10, 4] };
const BASE: Stroke = { color: INK, width: 1.6 };

registerLayer({ id: LAYER, name: 'Ceiling Planes', group: 'Architectural', order: 18 });

const planesOf = (d: PlanData): CeilingPlane[] => d.ceilingPlanes ?? [];
export const findCeilingPlane = (d: PlanData, id: string): CeilingPlane | undefined => planesOf(d).find((p) => p.id === id);

/** The plane's plan outline: baseline a-b and the parallel upper edge. */
export function ceilingPlaneOutline(p: Pick<CeilingPlane, 'a' | 'b' | 'up' | 'depth'>): Vec2[] {
  const top = scale(p.up, p.depth);
  return [p.a, p.b, add(p.b, top), add(p.a, top)];
}

/** Ceiling height (above the level's floor) of the plane at a plan point. */
export function ceilingPlaneHeightAt(p: CeilingPlane, q: Vec2): number {
  return p.height + (p.pitch / 12) * dot(sub(q, p.a), p.up);
}

/** Highest point of a plane (its upper edge). */
export const ceilingPlaneRidge = (p: CeilingPlane): number => p.height + (p.pitch / 12) * p.depth;

/**
 * The plane as a height piece for a room's ceiling, its outline grown by
 * `grow` on every side so the walls it butts to are covered (they rise to
 * meet it, like gable walls under a roof).
 */
export function ceilingPlanePiece(p: CeilingPlane, grow = 12): PlanePiece {
  const k = p.pitch / 12;
  const u = norm(sub(p.b, p.a));
  const lo = sub(sub(p.a, scale(u, grow)), scale(p.up, grow));
  const L = dist(p.a, p.b) + 2 * grow;
  const D = p.depth + 2 * grow;
  const outline = [lo, add(lo, scale(u, L)), add(add(lo, scale(u, L)), scale(p.up, D)), add(lo, scale(p.up, D))];
  return { outline, c: p.height - k * dot(p.a, p.up), g: scale(p.up, k) };
}

/** Ceiling planes over a room's level that overlap the room. */
export function ceilingPlanesOver(d: PlanData, levelId: string, poly: Vec2[]): CeilingPlane[] {
  return planesOf(d).filter((p) => {
    if (p.levelId !== levelId) return false;
    const o = ceilingPlaneOutline(p);
    return poly.some((q) => pointInPolygon(q, o)) || o.some((q) => pointInPolygon(q, poly)) || pointInPolygon(labelPoint(poly), o);
  });
}

// ---------------------------------------------------------------------------
// Data upkeep

const finite = (x: unknown): x is number => typeof x === 'number' && Number.isFinite(x);
const isPt = (p: unknown): p is Vec2 => !!p && finite((p as Vec2).x) && finite((p as Vec2).y);

/** A valid plane from loaded data, or null. */
export function sanitizeCeilingPlane(raw: unknown, levelIds: Set<string>): CeilingPlane | null {
  const r = raw as Partial<CeilingPlane> | null;
  if (!r || typeof r.id !== 'string' || !isPt(r.a) || !isPt(r.b) || !isPt(r.up) || typeof r.levelId !== 'string' || !levelIds.has(r.levelId)) return null;
  if (dist(r.a, r.b) < 1) return null;
  const up = norm(r.up);
  return {
    id: r.id,
    levelId: r.levelId,
    a: { x: r.a.x, y: r.a.y },
    b: { x: r.b.x, y: r.b.y },
    up: Math.hypot(up.x, up.y) > 0.5 ? up : perp(norm(sub(r.b, r.a))),
    depth: Math.max(1, finite(r.depth) ? r.depth : 120),
    height: finite(r.height) ? Math.max(12, Math.min(1200, r.height)) : 96,
    pitch: finite(r.pitch) ? Math.max(0, Math.min(24, r.pitch)) : 4,
  };
}

registerMigration((d) => {
  if (d.ceilingPlanes === undefined) return;
  const ids = new Set(d.levels.map((l) => l.id));
  d.ceilingPlanes = Array.isArray(d.ceilingPlanes) ? d.ceilingPlanes.map((p) => sanitizeCeilingPlane(p, ids)).filter((p): p is CeilingPlane => !!p) : [];
});

registerNormalizer((d) => {
  if (!Array.isArray(d.ceilingPlanes)) return;
  const ids = new Set(d.levels.map((l) => l.id));
  d.ceilingPlanes = d.ceilingPlanes.filter((p) => ids.has(p.levelId) && dist(p.a, p.b) >= 1 && p.depth >= 1);
  if (!d.ceilingPlanes.length) delete d.ceilingPlanes;
});

// ---------------------------------------------------------------------------
// Entity

const rot = (p: Vec2, about: Vec2, c: number, s: number): Vec2 => {
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
};

registerEntityType({
  id: 'ceilingPlane',
  title: () => 'Ceiling Plane',
  exists: (app, id) => !!findCeilingPlane(app.store.data, id),
  levelOf: (app, id) => findCeilingPlane(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.ceilingPlanes) d.ceilingPlanes = d.ceilingPlanes.filter((p) => p.id !== id);
  },
  translate(d, id, delta) {
    const p = findCeilingPlane(d, id);
    if (!p) return;
    p.a = add(p.a, delta);
    p.b = add(p.b, delta);
  },
  rotate(d, id, angle, about) {
    const p = findCeilingPlane(d, id);
    if (!p) return;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    p.a = rot(p.a, about, c, s);
    p.b = rot(p.b, about, c, s);
    p.up = { x: p.up.x * c - p.up.y * s, y: p.up.x * s + p.up.y * c };
  },
  copy: (app, id) => {
    const p = findCeilingPlane(app.store.data, id);
    return p ? { plane: clone(p) } : null;
  },
  paste(d, data, levelId, delta) {
    const src = (data as { plane?: CeilingPlane })?.plane;
    if (!src?.a) return null;
    const p: CeilingPlane = { ...clone(src), id: newId('cp'), levelId, a: add(src.a, delta), b: add(src.b, delta) };
    (d.ceilingPlanes ??= []).push(p);
    return p.id;
  },
  handles(app, id) {
    const p = findCeilingPlane(app.store.data, id);
    if (!p) return [];
    const top = add(scale(add(p.a, p.b), 0.5), scale(p.up, p.depth));
    const end = (which: 'a' | 'b') => ({
      p: { ...p[which] },
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => ({
        move(_pt: Vec2, e: ToolPointer) {
          const x = findCeilingPlane(a.store.data, id);
          if (!x) return;
          const other = x[which === 'a' ? 'b' : 'a'];
          const q = snapCeilingPoint(a, e, other);
          if (dist(q, other) < 6) return;
          x[which] = q;
          // Keep the slope on the same side of the baseline.
          const n = perp(norm(sub(x.b, x.a)));
          x.up = dot(n, x.up) >= 0 ? n : scale(n, -1);
        },
      }),
    });
    return [
      end('a'),
      end('b'),
      {
        p: top,
        kind: 'edge' as const,
        cursor: 'ns-resize',
        drag: (a: App) => ({
          move(_pt: Vec2, e: ToolPointer) {
            const x = findCeilingPlane(a.store.data, id);
            if (!x) return;
            const q = snapCeilingPoint(a, e, null);
            x.depth = Math.max(6, Math.round(dot(sub(q, x.a), x.up) * 1000) / 1000);
          },
        }),
      },
    ];
  },
  overlay(app, id, d) {
    const p = findCeilingPlane(app.store.data, id);
    if (!p) return;
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    d.line(p.a, p.b, { color: PREVIEW, width: 2 });
    const m = scale(add(p.a, p.b), 0.5);
    d.line(m, add(m, scale(p.up, 14 * px)), { color: PREVIEW, width: 2 });
  },
});

// ---------------------------------------------------------------------------
// Properties (Ceiling Plane Specification: General)

function editPlane(app: App, id: string, fn: (p: CeilingPlane, d: PlanData) => void): void {
  app.store.commit((d) => {
    const p = findCeilingPlane(d, id);
    if (p) fn(p, d);
  });
}

registerProps({
  id: 'ceilingPlane',
  type: 'ceilingPlane',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const p = findCeilingPlane(app.store.data, ref.id);
    if (!p) return null;
    const elev = app.store.elevation(p.levelId);
    const fields: Field[] = [
      { kind: 'number', label: 'Pitch (in 12)', value: Math.round(p.pitch * 1000) / 1000, min: 0, max: 24, step: 0.5, set: (v) => editPlane(app, p.id, (x) => (x.pitch = v)) },
      { kind: 'info', label: 'Angle', value: `${((Math.atan(p.pitch / 12) * 180) / Math.PI).toFixed(1)}°` },
      { kind: 'length', label: 'Height Inside Wall', value: elev + p.height, min: elev + 12, max: elev + 1200, set: (v) => editPlane(app, p.id, (x) => (x.height = v - elev)) },
      { kind: 'info', label: 'Ridge Height', value: formatLength(elev + ceilingPlaneRidge(p)) },
      { kind: 'length', label: 'Depth up the slope', value: p.depth, min: 6, set: (v) => editPlane(app, p.id, (x) => (x.depth = v)) },
      { kind: 'info', label: 'Baseline length', value: formatLength(dist(p.a, p.b)) },
    ];
    const flat = app.store.rooms(p.levelId).filter((r) => pointInPolygon(labelPoint(r.inner), ceilingPlaneOutline(p)) && !followsPlanes(r.tag?.ceiling?.type));
    if (flat.length) {
      fields.push({ kind: 'info', label: 'Note', value: 'A room under this plane has a flat ceiling: turn off Flat Ceiling Over This Room so its ceiling follows the plane.' });
      fields.push({ kind: 'button', label: 'Turn Off Flat Ceilings Under It', run: () => app.store.commit((d) => switchRoomsUnder(app, d, p)) });
    }
    return [{ title: 'Ceiling Plane', order: 0, fields }];
  },
});

/** Ceiling types that follow the roof and ceiling planes (Flat Ceiling Over This Room off). */
const followsPlanes = (type: string | undefined): boolean => type === 'cathedral';

/** Inside a commit: turn off the flat ceiling of the rooms under a plane. Returns how many changed. */
export function switchRoomsUnder(app: App, d: PlanData, p: CeilingPlane): number {
  const o = ceilingPlaneOutline(p);
  let n = 0;
  for (const room of app.store.rooms(p.levelId)) {
    const kind = roomKind(room);
    if (kind === 'exterior' || kind === 'attic') continue;
    if (!pointInPolygon(labelPoint(room.inner), o)) continue;
    const type = room.tag?.ceiling?.type;
    if (followsPlanes(type) || type === 'none') continue;
    const tag = ensureRoomTag(d, room);
    tag.ceiling = { ...(tag.ceiling ?? {}), type: 'cathedral' };
    delete tag.ceiling.followRoof;
    n++;
  }
  return n;
}

// ---------------------------------------------------------------------------
// Plan

/** Text angle that reads left-to-right (or bottom-to-top) along direction u. */
function readable(u: Vec2): number {
  let a = Math.atan2(u.y, u.x);
  if (a > Math.PI / 2 + 1e-6) a -= Math.PI;
  if (a <= -Math.PI / 2 + 1e-6) a += Math.PI;
  return a;
}

/** A ceiling plane's plan symbol: dashed edges, the baseline, a slope arrow and the pitch. */
export function drawCeilingPlane(d: DrawingBuilder, p: CeilingPlane, color = INK): void {
  const o = ceilingPlaneOutline(p);
  const edge = { ...EDGE, color };
  d.line(o[0], o[1], { ...BASE, color });
  d.line(o[1], o[2], edge);
  d.line(o[2], o[3], edge);
  d.line(o[3], o[0], edge);
  const L = dist(p.a, p.b);
  if (L < 12 || p.depth < 12) return;
  const u = norm(sub(p.b, p.a));
  const s = Math.min(L * 0.5, 48);
  const from = add(add(p.a, scale(u, s)), scale(p.up, p.depth * 0.18));
  const to = add(from, scale(p.up, p.depth * 0.6));
  const head = Math.min(9, p.depth * 0.08);
  const base = sub(to, scale(p.up, head));
  const n = perp(p.up);
  d.line(from, base, { color, width: 0.7 });
  d.polygon([to, add(base, scale(n, head * 0.35)), sub(base, scale(n, head * 0.35))], { fill: color });
  const mid = scale(add(from, to), 0.5);
  d.text(add(mid, scale(n, 7)), `CLG ${pitchText(p.pitch)}`, { size: 5, color, italic: true, angle: readable(p.up) });
}

registerDrawer({
  id: 'ceiling-planes',
  order: 13,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const p of planesOf(app.store.data)) {
      if (p.levelId !== level.id) continue;
      // Pick 1 like walls (drawn later, so a click on a wall face still selects the wall); the slope arrow and label select the plane.
      d.with({ layer: LAYER, ref: { type: 'ceilingPlane', id: p.id }, pick: 1 }, () => drawCeilingPlane(d, p));
    }
  },
});

// ---------------------------------------------------------------------------
// Ceiling Plane tool: click (or drag) the baseline along the inside of a wall, then click up the slope.

/** Snap to the inside faces of the rooms (where ceiling plane baselines go), else the editor's snapping. */
export function snapCeilingPoint(app: App, e: ToolPointer, from: Vec2 | null): Vec2 {
  const tol = 10 / Math.max(app.editor.zoom, 0.01);
  const rooms = app.store.rooms(app.levelId);
  let best: Vec2 | null = null;
  let bestD = tol;
  for (const r of rooms) {
    for (const q of r.inner) {
      const dd = dist(q, e.p);
      if (dd < bestD) {
        best = { x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 };
        bestD = dd;
      }
    }
  }
  if (best) return best;
  for (const r of rooms) {
    const poly = r.inner;
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i];
      const b = poly[(i + 1) % poly.length];
      if (closestOnSegment(e.p, a, b).d > tol * 0.8) continue;
      const u = norm(sub(b, a));
      const t = Math.round(dot(sub(e.p, a), u));
      return add(a, scale(u, Math.max(0, Math.min(dist(a, b), t))));
    }
  }
  return e.snap({ from, free: e.shift }).point;
}

const newPlane = { pitch: null as number | null };
const st = { a: null as Vec2 | null, b: null as Vec2 | null, cursor: null as Vec2 | null, dragging: false };

function resetTool(): void {
  st.a = null;
  st.b = null;
  st.dragging = false;
}

/** The default pitch of new ceiling planes: the roof's default pitch (Build Roof), as in Chief. */
function defaultPitch(app: App): number {
  const v = (app.store.data.settings as { roofPitch?: unknown }).roofPitch;
  return typeof v === 'number' && Number.isFinite(v) ? v : 6;
}

/** The plane a baseline a-b and an up-slope point c describe, or null when it is too small. */
export function draftCeilingPlane(a: Vec2, b: Vec2, c: Vec2): { up: Vec2; depth: number } | null {
  if (dist(a, b) < 6) return null;
  let up = perp(norm(sub(b, a)));
  let depth = dot(sub(c, a), up);
  if (depth < 0) {
    up = scale(up, -1);
    depth = -depth;
  }
  // No negative zeros in saved data.
  const z = (x: number): number => (Math.abs(x) < 1e-12 ? 0 : x);
  return depth >= 6 ? { up: { x: z(up.x), y: z(up.y) }, depth: Math.round(depth * 1000) / 1000 } : null;
}

/** Ceiling height at the baseline: the ceiling of the room just inside it, else the level's height. */
function baselineHeight(app: App, a: Vec2, b: Vec2, up: Vec2): number {
  const probe = add(scale(add(a, b), 0.5), scale(up, 4));
  const room = app.store.roomAt(app.levelId, probe);
  if (room) {
    const h = room.tag?.ceiling?.height;
    if (typeof h === 'number') return h;
    const walls = room.wallIds.map((id) => app.store.wall(id)?.height).filter((x): x is number => typeof x === 'number');
    if (walls.length) return Math.min(...walls);
  }
  return app.store.level(app.levelId)?.height ?? 96;
}

function placePlane(app: App, a: Vec2, b: Vec2, c: Vec2): void {
  const draft = draftCeilingPlane(a, b, c);
  if (!draft) return;
  const plane: CeilingPlane = {
    id: newId('cp'),
    levelId: app.levelId,
    a: { ...a },
    b: { ...b },
    up: draft.up,
    depth: draft.depth,
    height: baselineHeight(app, a, b, draft.up),
    pitch: newPlane.pitch ?? defaultPitch(app),
  };
  let switched = 0;
  app.store.commit((d) => {
    (d.ceilingPlanes ??= []).push(plane);
    switched = switchRoomsUnder(app, d, plane);
  });
  if (switched) app.ui.toast(`Flat Ceiling Over This Room was turned off for ${switched === 1 ? 'the room' : `${switched} rooms`} under the ceiling plane.`);
}

registerTool({
  id: CEILING_PLANE_TOOL,
  label: 'Ceiling Plane',
  group: 'roof',
  menu: 'Build/Roof',
  order: 31,
  description: 'Draw a sloped ceiling plane for a vaulted ceiling: its baseline along the inside of a bearing wall, then its extent up the slope.',
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 14.5v-6l13-5v11" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><path d="M1.5 14.5h13" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
  hint: () =>
    !st.a
      ? 'Ceiling Plane: click the start of the baseline along the inside of a bearing wall (or drag the whole baseline).'
      : !st.b
        ? 'Click the end of the baseline.'
        : 'Click a point up the slope to set how far the ceiling plane extends. Esc cancels.',
  deactivate: () => resetTool(),
  pointerDown(app, e) {
    if (e.button === 2) {
      resetTool();
      return;
    }
    const p = snapCeilingPoint(app, e, st.b ? null : st.a);
    if (!st.a) {
      st.a = p;
      st.dragging = true;
      return;
    }
    if (!st.b) {
      if (dist(st.a, p) >= 6) st.b = p;
      return;
    }
    const [a, b] = [st.a, st.b];
    resetTool();
    placePlane(app, a, b, p);
  },
  pointerMove(app, e) {
    st.cursor = snapCeilingPoint(app, e, st.b ? null : st.a);
  },
  pointerUp(app, e) {
    // Chief: drag the baseline, release, then click up the slope.
    if (!st.dragging) return;
    st.dragging = false;
    if (!st.a || st.b) return;
    const p = snapCeilingPoint(app, e, st.a);
    if (dist(st.a, p) >= 12) st.b = p;
  },
  keyDown(_app, e) {
    if (e.key === 'Escape' && st.a) {
      resetTool();
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const c = st.cursor;
    if (c) d.circle(c, 3 / Math.max(app.editor.zoom, 0.02), { stroke: { color: PREVIEW, width: 1 } });
    if (!st.a || !c) return;
    if (!st.b) {
      d.line(st.a, c, { color: PREVIEW, width: 2 });
      return;
    }
    const draft = draftCeilingPlane(st.a, st.b, c);
    d.line(st.a, st.b, { color: PREVIEW, width: 2 });
    if (!draft) return;
    const preview: CeilingPlane = { id: '', levelId: app.levelId, a: st.a, b: st.b, up: draft.up, depth: draft.depth, height: 0, pitch: newPlane.pitch ?? defaultPitch(app) };
    d.polygon(ceilingPlaneOutline(preview), { fill: 'rgba(47,125,225,0.10)' });
    drawCeilingPlane(d, preview, PREVIEW);
  },
  idleProps(app): PropSection[] {
    return [
      {
        title: 'New ceiling planes',
        fields: [
          { kind: 'number', label: 'Pitch (in 12)', value: newPlane.pitch ?? defaultPitch(app), min: 0, max: 24, step: 0.5, set: (v) => (newPlane.pitch = v) },
          {
            kind: 'button',
            label: 'Use the roof pitch',
            run: () => {
              newPlane.pitch = null;
              app.ui.refreshPanels();
            },
          },
        ],
      },
    ];
  },
});

registerCommand({
  id: 'roof.deleteCeilingPlanes',
  label: 'Delete Ceiling Planes',
  menu: 'Build/Roof',
  order: 90,
  description: 'Delete every ceiling plane in the plan.',
  enabled: (app) => planesOf(app.store.data).length > 0,
  run: (app) => {
    const n = planesOf(app.store.data).length;
    if (!n) return;
    app.store.commit((d) => delete d.ceilingPlanes);
    app.select([]);
    app.ui.toast(`Deleted ${n} ceiling plane${n === 1 ? '' : 's'}.`);
  },
});
