// Corner Boards and Quoins (Build > Trim [M p.964–968]): trim placed at a
// wall corner — click where the outside wall surfaces meet (or the inside
// ones, for trim inside a room), or Auto Place them at every exterior corner
// of the floor. Boards run from the bottom of the floor platform to the top
// plate unless Set Top / Set Bottom says otherwise; quoins stack blocks
// (Uniform, Staggered or Mirrored). A placed trim follows its corner when the
// walls move and moves only from corner to corner. Corner Trim defaults,
// the specification sections, plan symbols, 3D and Exterior Trim estimates.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, cross, dist, dot, norm, perp, pointInPolygon, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, registerWallMergeHook, registerWallReverseHook, registerWallSplitHook, type PlanData, type PlanStore, type Wall } from '../../core/model';
import {
  registerBuilder3D,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerEntityType,
  registerEstimator,
  registerFeature,
  registerLayer,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerTool,
  wallKindOf,
  type DragSession,
  type Field,
  type PropSection,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { wallHooks } from '../walls/index';
import { cornerSection, quoinCourses, wallCorners, type QuoinStyle, type TrimCorner } from './corner-geom';
import { liveFields } from '../room-types/ui';
import { trimIcon } from './icons';

export type CornerTrimKind = 'board' | 'quoin';

export interface CornerTrim {
  id: string;
  levelId: string;
  kind: CornerTrimKind;
  /** The corner (where the two wall surfaces meet). */
  at: Vec2;
  /** On the building's outside faces (false: inside a room). */
  exterior: boolean;
  /** A wall at the corner, its end there and its side facing the corner, so the trim follows the walls. */
  wallId?: string;
  end?: 'a' | 'b';
  side?: 'left' | 'right';
  width?: number;
  thickness?: number;
  /** Set Top / Set Bottom: heights above the floor (absent = top plate / bottom of the floor platform). */
  top?: number;
  bottom?: number;
  /** Quoins: block height, gap between blocks, style and Swap Start Block. */
  blockHeight?: number;
  gap?: number;
  style?: QuoinStyle;
  swap?: boolean;
}

export interface CornerBoardDefaults {
  width: number;
  thickness: number;
  /** Auto Place also trims the building's inside corners. */
  insideCorners: boolean;
}

export interface QuoinDefaults {
  width: number;
  thickness: number;
  blockHeight: number;
  gap: number;
  style: QuoinStyle;
  swap: boolean;
  insideCorners: boolean;
}

declare module '../../core/model' {
  interface PlanData {
    /** Corner boards and quoins (Build > Trim). */
    cornerTrims?: CornerTrim[];
  }
  interface PlanSettings {
    /** Default Settings > Corner Trim. */
    cornerBoards?: Partial<CornerBoardDefaults>;
    quoins?: Partial<QuoinDefaults>;
  }
}

export const CORNER_BOARD_DEFAULTS: CornerBoardDefaults = { width: 3.5, thickness: 0.75, insideCorners: false };
export const QUOIN_DEFAULTS: QuoinDefaults = { width: 12, thickness: 1, blockHeight: 8, gap: 1, style: 'staggered', swap: false, insideCorners: false };

const QUOIN_STYLES: { value: QuoinStyle; label: string }[] = [
  { value: 'uniform', label: 'Uniform' },
  { value: 'staggered', label: 'Staggered' },
  { value: 'mirrored', label: 'Mirrored' },
];

const num = (v: unknown, fallback: number, min: number, max: number): number => {
  const n = Number(v);
  return Number.isFinite(n) && n >= min && n <= max ? n : fallback;
};

export function boardDefaults(d: Pick<PlanData, 'settings'>): CornerBoardDefaults {
  const s = d.settings.cornerBoards ?? {};
  return {
    width: num(s.width, CORNER_BOARD_DEFAULTS.width, 0.5, 48),
    thickness: num(s.thickness, CORNER_BOARD_DEFAULTS.thickness, 0.125, 12),
    insideCorners: !!s.insideCorners,
  };
}

export function quoinDefaults(d: Pick<PlanData, 'settings'>): QuoinDefaults {
  const s = d.settings.quoins ?? {};
  return {
    width: num(s.width, QUOIN_DEFAULTS.width, 1, 96),
    thickness: num(s.thickness, QUOIN_DEFAULTS.thickness, 0.125, 12),
    blockHeight: num(s.blockHeight, QUOIN_DEFAULTS.blockHeight, 1, 96),
    gap: num(s.gap, QUOIN_DEFAULTS.gap, 0, 48),
    style: QUOIN_STYLES.some((x) => x.value === s.style) ? s.style! : QUOIN_DEFAULTS.style,
    swap: !!s.swap,
    insideCorners: !!s.insideCorners,
  };
}

/** A trim's sizes with the plan defaults filled in. */
export function trimSpec(d: Pick<PlanData, 'settings'>, t: CornerTrim): Required<Pick<CornerTrim, 'width' | 'thickness' | 'blockHeight' | 'gap' | 'style' | 'swap'>> {
  if (t.kind === 'board') {
    const b = boardDefaults(d);
    return { width: num(t.width, b.width, 0.5, 48), thickness: num(t.thickness, b.thickness, 0.125, 12), blockHeight: 0, gap: 0, style: 'uniform', swap: false };
  }
  const q = quoinDefaults(d);
  return {
    width: num(t.width, q.width, 1, 96),
    thickness: num(t.thickness, q.thickness, 0.125, 12),
    blockHeight: num(t.blockHeight, q.blockHeight, 1, 96),
    gap: num(t.gap, q.gap, 0, 48),
    style: QUOIN_STYLES.some((x) => x.value === t.style) ? t.style! : q.style,
    swap: t.swap ?? q.swap,
  };
}

registerLayer({ id: 'corner-trim', name: 'Corner Trim', group: 'Architectural', order: 33, has3d: true });

const trims = (d: PlanData): CornerTrim[] => (Array.isArray(d.cornerTrims) ? d.cornerTrims : []);
const findTrim = (d: PlanData, id: string): CornerTrim | undefined => trims(d).find((t) => t.id === id);
const KIND_LABEL: Record<CornerTrimKind, string> = { board: 'Corner Board', quoin: 'Quoin' };

// ---------------------------------------------------------------------------
// Corners of a floor

export interface LevelCorner extends TrimCorner {
  /** Outside the building (else inside a room). */
  exterior: boolean;
  /** The walls of the first and second face, and which of their sides faces the corner. */
  wall1: Wall;
  side1: 'left' | 'right';
  wall2: Wall;
  side2: 'left' | 'right';
  /** The joint of the two walls (centrelines). */
  node: Vec2;
}

/** Walls that take corner trim: real walls, not railings, dividers or other open kinds. */
function trimmable(w: Wall): boolean {
  const k = wallKindOf(w);
  return k.hostsOpenings !== false && k.exterior !== false && k.boundsRooms !== false;
}

/** Which side of a wall faces along `o` (a unit normal pointing away from it). */
function sideToward(w: Wall, o: Vec2): 'left' | 'right' {
  return dot(perp(norm(sub(w.b, w.a))), o) >= 0 ? 'left' : 'right';
}

/**
 * Every corner on a floor where trim can go: where the surfaces of two walls
 * meet, outside the building or inside a room (Chief: click where the outside
 * surfaces meet, or the inside ones for trim inside the room).
 */
export function levelCorners(store: PlanStore, levelId: string): LevelCorner[] {
  const walls = store.wallsOn(levelId).filter(trimmable);
  const byId = new Map(walls.map((w) => [w.id, w]));
  const rooms = store.rooms(levelId);
  const out: LevelCorner[] = [];
  for (const c of wallCorners(walls)) {
    const w1 = byId.get(c.wall1);
    const w2 = byId.get(c.wall2);
    if (!w1 || !w2) continue;
    // A point just off the corner, in the space the trim faces.
    const probe = add(c.p, scale(norm(add(c.o1, c.o2)), 2));
    const exterior = !rooms.some((r) => pointInPolygon(probe, r.inner));
    out.push({ ...c, exterior, wall1: w1, side1: sideToward(w1, c.o1), wall2: w2, side2: sideToward(w2, c.o2) });
  }
  return out;
}

/** The corner nearest `p` within `tol`. */
export function nearestCorner(corners: LevelCorner[], p: Vec2, tol: number): LevelCorner | null {
  let best: LevelCorner | null = null;
  let bd = tol;
  for (const c of corners) {
    const d = dist(c.p, p);
    if (d <= bd) {
      bd = d;
      best = c;
    }
  }
  return best;
}

/**
 * How far a trim may land from a corner when it is not following a wall:
 * nudged, pasted or moved on its own, it takes the nearest corner.
 */
const LOOSE_TOLERANCE = 24;

/**
 * The corner a trim sits at now: the corner on its wall's side at its
 * wall's end (so it follows the walls), else the corner nearest to where
 * it was.
 */
export function resolveCorner(store: PlanStore, t: CornerTrim, corners: LevelCorner[]): LevelCorner | null {
  const w = t.wallId ? store.wall(t.wallId) : undefined;
  if (w && w.levelId === t.levelId && t.end && t.side) {
    const e = w[t.end];
    for (const c of corners) {
      if (dist(c.node, e) > 1) continue;
      if ((c.wall1.id === w.id && c.side1 === t.side) || (c.wall2.id === w.id && c.side2 === t.side)) return c;
    }
  }
  return nearestCorner(corners, t.at, t.wallId && w ? 6 : LOOSE_TOLERANCE);
}

/**
 * Point a trim at a corner (position, side and the wall it follows: one
 * with an end there, the stem at a T, since the wall running through has
 * none).
 */
function attach(t: CornerTrim, c: LevelCorner): void {
  t.at = { x: Math.round(c.p.x * 1000) / 1000, y: Math.round(c.p.y * 1000) / 1000 };
  t.exterior = c.exterior;
  const endsAt = (w: Wall): boolean => Math.min(dist(w.a, c.node), dist(w.b, c.node)) <= 1;
  const [w, side] = endsAt(c.wall1) || !endsAt(c.wall2) ? [c.wall1, c.side1] : [c.wall2, c.side2];
  t.wallId = w.id;
  t.end = dist(w.a, c.node) <= dist(w.b, c.node) ? 'a' : 'b';
  t.side = side;
}

/** The top of a wall at plan point p along it (a raked top slopes from `height` at a to `heightB` at b). */
function topAt(w: Wall, p: Vec2): number {
  if (typeof w.heightB !== 'number' || !Number.isFinite(w.heightB)) return w.height;
  const L2 = (w.b.x - w.a.x) ** 2 + (w.b.y - w.a.y) ** 2;
  const k = L2 > 0 ? Math.min(1, Math.max(0, dot(sub(p, w.a), sub(w.b, w.a)) / L2)) : 0;
  return w.height + (w.heightB - w.height) * k;
}

/** Whether a trim of this kind already sits at a corner. */
function trimmedAt(d: PlanData, levelId: string, kind: CornerTrimKind, c: LevelCorner, except?: string): boolean {
  return trims(d).some((t) => t.id !== except && t.levelId === levelId && t.kind === kind && dist(t.at, c.p) < 1);
}

/** Vertical extent of a trim (absolute heights), from its walls and Set Top / Set Bottom. */
export function trimExtent(store: PlanStore, t: CornerTrim, c: LevelCorner): { y0: number; y1: number } | null {
  const level = store.level(t.levelId);
  if (!level) return null;
  const elev = level.elevation;
  const platform = store.levelBelow(level.id) ? elev - level.floorThickness : elev;
  const y0 = Number.isFinite(t.bottom) ? elev + t.bottom! : c.exterior ? platform : elev;
  const y1 = Number.isFinite(t.top) ? elev + t.top! : elev + Math.min(topAt(c.wall1, c.node), topAt(c.wall2, c.node));
  return y1 - y0 > 0.25 ? { y0, y1 } : null;
}

// ---------------------------------------------------------------------------
// Data

let liveStore: PlanStore | null = null;

registerMigration((d) => {
  if (!Array.isArray(d.cornerTrims)) {
    delete d.cornerTrims;
    return;
  }
  d.cornerTrims = d.cornerTrims.filter((t) => t && typeof t.id === 'string' && typeof t.levelId === 'string' && t.at && Number.isFinite(t.at.x) && Number.isFinite(t.at.y));
  for (const t of d.cornerTrims) {
    if (t.kind !== 'quoin') t.kind = 'board';
    t.exterior = t.exterior !== false;
  }
});

// Keep each trim on its corner as walls move; a trim whose corner is gone
// (its walls deleted or no longer meeting) is removed, as in Chief.
registerNormalizer((d) => {
  const store = liveStore;
  if (!store || store.data !== d || !Array.isArray(d.cornerTrims) || !d.cornerTrims.length) return;
  const levels = new Set(d.levels.map((x) => x.id));
  const cache = new Map<string, LevelCorner[]>();
  const cornersOf = (levelId: string): LevelCorner[] => {
    let c = cache.get(levelId);
    if (!c) cache.set(levelId, (c = levelCorners(store, levelId)));
    return c;
  };
  d.cornerTrims = d.cornerTrims.filter((t) => {
    if (!levels.has(t.levelId)) return false;
    const c = resolveCorner(store, t, cornersOf(t.levelId));
    if (c) {
      attach(t, c);
      return true;
    }
    return false;
  });
});

// Collinear walls merged (Auto Merge Collinear Walls): a trim at the dropped wall's far end follows the merged wall's
// end; one at the old joint, now on the merged wall's middle, follows a wall teeing in there on its side (whose
// corner it is), and with none (a straight face, no corner) it is left to the normalizer, which removes it.
registerWallMergeHook((d, m) => {
  const J = m.dropped.a;
  const u = norm(sub(m.kept.b, m.kept.a));
  for (const t of d.cornerTrims ?? []) {
    if (t.wallId !== m.droppedId && t.wallId !== m.kept.id) continue;
    const atJoint = t.wallId === m.droppedId ? t.end === 'a' : t.end === 'b';
    if (!atJoint) {
      t.wallId = m.kept.id;
      continue;
    }
    const side = Math.sign(cross(u, sub(t.at, J)));
    const stem = d.walls.find((x) => {
      if (x.levelId !== m.kept.levelId || x.id === m.kept.id) return false;
      const far = samePoint(x.a, J) ? x.b : samePoint(x.b, J) ? x.a : null;
      return !!far && Math.sign(cross(u, sub(far, J))) === side;
    });
    if (!stem) {
      t.wallId = m.kept.id;
      delete t.end;
      continue;
    }
    t.wallId = stem.id;
    t.end = samePoint(stem.a, J) ? 'a' : 'b';
    t.side = cross(norm(sub(stem.b, stem.a)), sub(t.at, J)) > 0 ? 'left' : 'right';
  }
});

// A wall turned around (Auto Merge Collinear Walls, for walls drawn toward each other): a trim on it stays at its
// corner, at the same end and face of the wall named the other way.
registerWallReverseHook((d, w) => {
  for (const t of d.cornerTrims ?? []) {
    if (t.wallId !== w.id) continue;
    if (t.end) t.end = t.end === 'a' ? 'b' : 'a';
    if (t.side) t.side = t.side === 'left' ? 'right' : 'left';
  }
});

// A wall divided (Add Break, Break Wall, a wall drawn across it): a trim at its far end follows the last piece.
registerWallSplitHook((d, oldId, pieces) => {
  const last = pieces[pieces.length - 1].id;
  for (const t of d.cornerTrims ?? []) if (t.wallId === oldId && t.end === 'b') t.wallId = last;
});

// ---------------------------------------------------------------------------
// Plan

const BOARD_FILL = '#f4f2ec';
const QUOIN_FILL = '#d9d3c7';
const TRIM_STROKE = '#3a3f46';
const PREVIEW = '#0a64ff';

function planSection(app: App, t: CornerTrim, c: TrimCorner): Vec2[] | null {
  const s = trimSpec(app.store.data, t);
  return cornerSection(c, s.width, s.width, s.thickness);
}

function drawTrim(d: DrawingBuilder, kind: CornerTrimKind, poly: Vec2[], stroke = TRIM_STROKE, dash?: number[]): void {
  d.polygon(poly, {
    fill: kind === 'board' ? BOARD_FILL : QUOIN_FILL,
    stroke: { color: stroke, width: 1, dash },
    hatch: kind === 'quoin' ? { spacing: 2, angle: 45, color: 'rgba(90, 80, 66, 0.55)' } : undefined,
  });
}

registerDrawer({
  id: 'corner-trim',
  order: 34,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const list = trims(app.store.data).filter((t) => t.levelId === level.id);
    if (!list.length) return;
    const corners = levelCorners(app.store, level.id);
    for (const t of list) {
      d.with({ layer: 'corner-trim', ref: { type: 'corner-trim', id: t.id }, pick: 3 }, () => {
        const c = resolveCorner(app.store, t, corners);
        const poly = c ? planSection(app, t, c) : null;
        if (poly) drawTrim(d, t.kind, poly);
        else {
          // Detached (its corner moved away): a marker to select it and move it to a corner.
          const s = 4;
          d.polygon(
            [
              { x: t.at.x - s, y: t.at.y - s },
              { x: t.at.x + s, y: t.at.y - s },
              { x: t.at.x + s, y: t.at.y + s },
              { x: t.at.x - s, y: t.at.y + s },
            ],
            { fill: 'rgba(216, 57, 43, 0.15)', stroke: { color: '#d8392b', width: 1, dash: [3, 2] } },
          );
        }
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

/** Default material of a quoin: the wall surface it is placed against (Chief). */
function wallFaceMaterial(d: PlanData, w: Wall, side: 'left' | 'right'): string {
  const own = d.materials[`${w.id}:${side}`];
  if (own) return own;
  for (const h of wallHooks.faceMaterial) {
    try {
      const m = h(w, side);
      if (m) return m;
    } catch {
      // a failing hook falls back to paint
    }
  }
  return 'paint-white';
}

/** The surface key of a trim's material. */
export const trimSurface = (t: Pick<CornerTrim, 'id'>): string => `${t.id}:trim`;

registerBuilder3D({
  id: 'corner-trim',
  order: 36,
  build(ctx) {
    const store = ctx.store;
    const all = trims(ctx.plan);
    if (!all.length) return;
    for (const level of ctx.plan.levels) {
      const list = all.filter((t) => t.levelId === level.id);
      if (!list.length) continue;
      const corners = levelCorners(store, level.id);
      for (const t of list) {
        const c = resolveCorner(store, t, corners);
        if (!c) continue;
        const ext = trimExtent(store, t, c);
        if (!ext) continue;
        const s = trimSpec(ctx.plan, t);
        const surface = trimSurface(t);
        const meta = { layer: 'corner-trim', ref: { type: 'corner-trim', id: t.id }, levelId: level.id, surface };
        if (t.kind === 'board') {
          const poly = cornerSection(c, s.width, s.width, s.thickness);
          if (poly) ctx.prism(poly, ext.y0, ext.y1, ctx.mat(surface, 'trim-white'), meta);
          continue;
        }
        const mat = ctx.mat(surface, wallFaceMaterial(ctx.plan, c.wall1, c.side1));
        for (const k of quoinCourses(ext.y1 - ext.y0, s.blockHeight, s.gap, s.width, s.style, s.swap)) {
          const poly = cornerSection(c, k.a, k.b, s.thickness);
          if (poly) ctx.prism(poly, ext.y0 + k.y0, ext.y0 + k.y1, mat, meta);
        }
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Entity: select, delete, copy; moves only from corner to corner

function rotateAbout(p: Vec2, angle: number, about: Vec2): Vec2 {
  const co = Math.cos(angle);
  const si = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: about.x + x * co - y * si, y: about.y + x * si + y * co };
}

/** Drag a trim: it jumps to the corner nearest the pointer. */
function cornerDrag(app: App, id: string): DragSession {
  const t0 = findTrim(app.store.data, id);
  const corners = t0 ? levelCorners(app.store, t0.levelId) : [];
  return {
    move(q) {
      const c = nearestCorner(corners, q, Math.max(36, 30 / Math.max(app.editor.zoom, 1e-6)));
      const t = findTrim(app.store.data, id);
      if (!c || !t || trimmedAt(app.store.data, t.levelId, t.kind, c, t.id)) return;
      attach(t, c);
    },
  };
}

registerEntityType({
  id: 'corner-trim',
  title: (app, id) => KIND_LABEL[findTrim(app.store.data, id)?.kind ?? 'board'],
  exists: (app, id) => !!findTrim(app.store.data, id),
  levelOf: (app, id) => findTrim(app.store.data, id)?.levelId,
  layerOf: () => 'corner-trim',
  remove(d, id) {
    if (d.cornerTrims) d.cornerTrims = d.cornerTrims.filter((t) => t.id !== id);
  },
  // Moved with its walls (or nudged): it finds the corner it lands on.
  translate(d, id, delta) {
    const t = findTrim(d, id);
    if (!t) return;
    t.at = add(t.at, delta);
    delete t.wallId;
    delete t.end;
    delete t.side;
  },
  rotate(d, id, angle, about) {
    const t = findTrim(d, id);
    if (!t) return;
    t.at = rotateAbout(t.at, angle, about);
    delete t.wallId;
    delete t.end;
    delete t.side;
  },
  reflect(d, id, a, b) {
    const t = findTrim(d, id);
    if (!t) return;
    const ab = sub(b, a);
    const L2 = dot(ab, ab) || 1;
    const k = dot(sub(t.at, a), ab) / L2;
    const f = add(a, scale(ab, k));
    t.at = sub(scale(f, 2), t.at);
    delete t.wallId;
    delete t.end;
    delete t.side;
  },
  copy: (app, id) => {
    const t = findTrim(app.store.data, id);
    return t ? clone(t) : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as CornerTrim;
    if (!src || !src.at || (src.kind !== 'board' && src.kind !== 'quoin')) return null;
    const t: CornerTrim = { ...clone(src), id: newId('ct'), levelId, at: add(src.at, delta) };
    delete t.wallId;
    delete t.end;
    delete t.side;
    (d.cornerTrims ??= []).push(t);
    return t.id;
  },
  // A trim moves with its walls when every wall at its corner moves.
  followers(app, moving) {
    const walls = new Set(moving.filter((r) => r.type === 'wall').map((r) => r.id));
    if (!walls.size) return [];
    const out: { type: string; id: string }[] = [];
    const cache = new Map<string, LevelCorner[]>();
    for (const t of trims(app.store.data)) {
      if (moving.some((r) => r.type === 'corner-trim' && r.id === t.id)) continue;
      let corners = cache.get(t.levelId);
      if (!corners) cache.set(t.levelId, (corners = levelCorners(app.store, t.levelId)));
      const c = resolveCorner(app.store, t, corners);
      if (c && walls.has(c.wall1.id) && walls.has(c.wall2.id)) out.push({ type: 'corner-trim', id: t.id });
    }
    return out;
  },
  handles(app, id) {
    const t = findTrim(app.store.data, id);
    if (!t) return [];
    return [{ p: t.at, kind: 'move', cursor: 'move', drag: (a) => cornerDrag(a, id) }];
  },
  drag: (app, id) => cornerDrag(app, id),
  bounds(app, id) {
    const t = findTrim(app.store.data, id);
    if (!t) return null;
    const w = trimSpec(app.store.data, t).width + 2;
    return { minX: t.at.x - w, minY: t.at.y - w, maxX: t.at.x + w, maxY: t.at.y + w };
  },
});

// ---------------------------------------------------------------------------
// Specification (General and Materials panels)

function editTrims(app: App, ids: string[], fn: (t: CornerTrim) => void): void {
  app.store.commit((d) => {
    for (const id of ids) {
      const t = findTrim(d, id);
      if (t) fn(t);
    }
  });
}

/** The selected trims of the same kind as `id` (a group edit), else just it. */
function editIds(app: App, id: string): string[] {
  const t = findTrim(app.store.data, id);
  const ids = app.selection.filter((r) => r.type === 'corner-trim').map((r) => r.id);
  if (!t || !ids.includes(id)) return [id];
  return ids.filter((x) => findTrim(app.store.data, x)?.kind === t.kind);
}

/** Set Top / Set Bottom with their heights (Chief's General panel). */
function setHeightFields(app: App, t: CornerTrim, ids: string[], auto: { top: number; bottom: number } | null): Field[] {
  const fields: Field[] = [];
  for (const which of ['top', 'bottom'] as const) {
    const set = Number.isFinite(t[which]);
    const label = which === 'top' ? 'Top' : 'Bottom';
    const autoValue = auto ? auto[which] : 0;
    fields.push({
      kind: 'checkbox',
      label: `Set ${label}`,
      value: set,
      set: (v) => editTrims(app, ids, (x) => (v ? (x[which] = Math.round(autoValue * 16) / 16) : delete x[which])),
    });
    if (set) fields.push({ kind: 'length', label: `${label} height`, value: t[which]!, min: -240, max: 1200, set: (v) => editTrims(app, ids, (x) => (x[which] = v)) });
    else fields.push({ kind: 'info', label: `${label} height`, value: auto ? `${formatLength(Math.round(autoValue * 16) / 16)} (${which === 'top' ? 'top plate' : 'bottom of the floor platform'})` : 'Automatic' });
  }
  return fields;
}

registerProps({
  id: 'corner-trim',
  type: 'corner-trim',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const t = findTrim(app.store.data, ref.id);
    if (!t) return null;
    const ids = editIds(app, ref.id);
    const s = trimSpec(app.store.data, t);
    const c = resolveCorner(app.store, t, levelCorners(app.store, t.levelId));
    const level = app.store.level(t.levelId);
    const ext = c ? trimExtent(app.store, { ...t, top: undefined, bottom: undefined }, c) : null;
    const elev = level?.elevation ?? 0;
    const auto = ext ? { top: ext.y1 - elev, bottom: ext.y0 - elev } : null;
    const size: Field[] = [
      { kind: 'length', label: 'Width', value: s.width, min: t.kind === 'board' ? 0.5 : 1, max: t.kind === 'board' ? 48 : 96, set: (v) => editTrims(app, ids, (x) => (x.width = v)) },
      { kind: 'length', label: 'Thickness', value: s.thickness, min: 0.125, max: 12, set: (v) => editTrims(app, ids, (x) => (x.thickness = v)) },
    ];
    if (t.kind === 'quoin') {
      size.push(
        { kind: 'length', label: 'Quoin height', value: s.blockHeight, min: 1, max: 96, set: (v) => editTrims(app, ids, (x) => (x.blockHeight = v)) },
        { kind: 'length', label: 'Quoin gap', value: s.gap, min: 0, max: 48, set: (v) => editTrims(app, ids, (x) => (x.gap = v)) },
      );
    }
    const out: PropSection[] = [
      { title: t.kind === 'board' ? 'Corner Board' : 'Size and Position', order: 0, fields: [...size, ...setHeightFields(app, t, ids, auto)] },
    ];
    if (t.kind === 'quoin') {
      out.push({
        title: 'Style',
        order: 1,
        panel: 'General',
        fields: [
          { kind: 'select', label: 'Style', value: s.style, options: QUOIN_STYLES, set: (v) => editTrims(app, ids, (x) => (x.style = v as QuoinStyle)) },
          s.style === 'uniform'
            ? { kind: 'info', label: 'Swap start block', value: 'Staggered and Mirrored only' }
            : { kind: 'checkbox', label: 'Swap start block', value: s.swap, set: (v) => editTrims(app, ids, (x) => (x.swap = v)) },
        ],
      });
    }
    out.push({
      title: 'Corner',
      order: 2,
      panel: 'General',
      fields: [
        {
          kind: 'info',
          label: 'Placed at',
          value: c ? `${c.outside ? 'An outside' : 'An inside'} corner, ${c.exterior ? 'outside the building' : 'inside a room'}` : 'Not at a wall corner: drag it to a corner',
        },
      ],
    });
    const key = trimSurface(t);
    const mats = app.store.data.materials;
    out.push({
      title: 'Materials',
      order: 90,
      panel: 'Materials',
      fields: [
        {
          kind: 'material',
          label: t.kind === 'board' ? 'Corner board' : 'Quoins',
          value: mats[key] ?? null,
          set: (v) =>
            app.store.commit((d) => {
              for (const id of ids) {
                const k = trimSurface({ id });
                if (v) d.materials[k] = v;
                else delete d.materials[k];
              }
            }),
        },
        { kind: 'info', label: 'Default', value: t.kind === 'board' ? 'Exterior trim (white)' : 'The wall surface it is placed against' },
      ],
    });
    return out;
  },
});

// ---------------------------------------------------------------------------
// Tools: Corner Boards, Quoins

interface PlaceState {
  hover: LevelCorner | null;
  corners: LevelCorner[] | null;
  rev: unknown;
}

function placeTool(kind: CornerTrimKind): void {
  const st: PlaceState = { hover: null, corners: null, rev: null };
  const cornersNow = (app: App): LevelCorner[] => {
    // Recompute when the plan or the floor changes.
    const key = `${app.levelId}|${app.store.revision}`;
    if (st.rev !== key || !st.corners) {
      st.rev = key;
      st.corners = levelCorners(app.store, app.levelId);
    }
    return st.corners;
  };
  const tol = (app: App): number => Math.max(18, 24 / Math.max(app.editor.zoom, 1e-6));
  registerTool({
    id: kind === 'board' ? 'moldings.cornerBoards' : 'moldings.quoins',
    label: kind === 'board' ? 'Corner Boards' : 'Quoins',
    menu: 'Build/Trim',
    order: kind === 'board' ? 3 : 4,
    icon: trimIcon(kind === 'board' ? 'moldings.cornerBoards' : 'moldings.quoins'),
    description:
      kind === 'board'
        ? 'Click where the outside wall surfaces meet to add a corner board (inside surfaces: inside the room).'
        : 'Click at a wall corner to add quoins (outside surfaces for the exterior).',
    hint: () =>
      st.hover
        ? `Click to add ${kind === 'board' ? 'a corner board' : 'quoins'} at this ${st.hover.outside ? 'outside' : 'inside'} corner${st.hover.exterior ? '' : ' (inside the room)'}.`
        : `Click at a wall corner: where the outside surfaces meet for the exterior, the inside surfaces for trim inside a room.`,
    activate() {
      st.hover = null;
      st.corners = null;
    },
    deactivate() {
      st.hover = null;
      st.corners = null;
    },
    pointerMove(app, e) {
      const c = nearestCorner(cornersNow(app), e.p, tol(app));
      if (c !== st.hover) {
        st.hover = c;
        app.editor.requestDraw();
      }
    },
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const c = nearestCorner(cornersNow(app), e.p, tol(app));
      if (!c) {
        app.ui.toast('Click at a wall corner: where two wall surfaces meet.');
        return;
      }
      if (trimmedAt(app.store.data, app.levelId, kind, c)) {
        app.ui.toast(`This corner already has ${kind === 'board' ? 'a corner board' : 'quoins'}.`);
        return;
      }
      const t: CornerTrim = { id: newId('ct'), levelId: app.levelId, kind, at: c.p, exterior: c.exterior };
      attach(t, c);
      app.store.commit((d) => {
        (d.cornerTrims ??= []).push(t);
      });
      st.corners = null;
      app.editor.requestDraw();
    },
    keyDown(app, e) {
      if (e.key === 'Escape' && st.hover) {
        st.hover = null;
        app.editor.requestDraw();
      }
      return false;
    },
    overlay(app, d) {
      const c = st.hover;
      if (!c) return;
      const probe: CornerTrim = { id: '', levelId: app.levelId, kind, at: c.p, exterior: c.exterior };
      const poly = planSection(app, probe, c);
      if (poly) drawTrim(d, kind, poly, PREVIEW, [4, 2]);
      d.circle(c.p, Math.max(2, 5 / Math.max(app.editor.zoom, 1e-6)), { stroke: { color: PREVIEW, width: 1.5 } });
    },
  });
}

placeTool('board');
placeTool('quoin');

// ---------------------------------------------------------------------------
// Auto Place Corner Boards / Quoins (the current floor's exterior corners)

/** Corners Auto Place trims: the building's outside corners, plus its inside corners if the defaults say so. */
export function autoPlaceCorners(corners: LevelCorner[], insideCorners: boolean): LevelCorner[] {
  return corners.filter((c) => c.exterior && (c.outside || insideCorners));
}

function autoPlace(app: App, kind: CornerTrimKind): void {
  const levelId = app.levelId;
  const inside = kind === 'board' ? boardDefaults(app.store.data).insideCorners : quoinDefaults(app.store.data).insideCorners;
  const targets = autoPlaceCorners(levelCorners(app.store, levelId), inside).filter((c) => !trimmedAt(app.store.data, levelId, kind, c));
  const what = kind === 'board' ? 'corner board' : 'quoin';
  if (!targets.length) {
    const any = levelCorners(app.store, levelId).some((c) => c.exterior);
    app.ui.toast(any ? `Every exterior corner on this floor already has ${kind === 'board' ? 'corner boards' : 'quoins'}.` : 'This floor has no exterior wall corners.');
    return;
  }
  app.store.commit((d) => {
    for (const c of targets) {
      const t: CornerTrim = { id: newId('ct'), levelId, kind, at: c.p, exterior: true };
      attach(t, c);
      (d.cornerTrims ??= []).push(t);
    }
  });
  app.ui.toast(`${targets.length} ${what}${kind === 'quoin' ? ' stack' : ''}${targets.length === 1 ? '' : 's'} placed.`, 'success');
}

registerCommand({
  id: 'moldings.autoCornerBoards',
  label: 'Auto Place Corner Boards',
  menu: 'Build/Trim',
  order: 5,
  icon: trimIcon('moldings.autoCornerBoards'),
  description: 'Add corner boards to every exterior corner of the current floor.',
  run: (app) => autoPlace(app, 'board'),
});
registerCommand({
  id: 'moldings.autoQuoins',
  label: 'Auto Place Quoins',
  menu: 'Build/Trim',
  order: 6,
  icon: trimIcon('moldings.autoQuoins'),
  description: 'Add quoins to every exterior corner of the current floor.',
  run: (app) => autoPlace(app, 'quoin'),
});

// ---------------------------------------------------------------------------
// Default Settings > Corner Trim

function setSettings(app: App, fn: (d: PlanData) => void, refresh: () => void): void {
  app.store.commit(fn);
  refresh();
}

registerDefaultsSection({
  id: 'corner-boards',
  title: 'Corner Boards',
  order: 47,
  path: ['Corner Trim', 'Corner Boards'],
  keywords: ['corner board', 'corner trim', 'exterior trim'],
  fields: (app) => [
    liveFields(app, (refresh) => {
      const b = boardDefaults(app.store.data);
      const set = (fn: (x: Partial<CornerBoardDefaults>) => void): void => setSettings(app, (d) => fn((d.settings.cornerBoards = { ...boardDefaults(d) })), refresh);
      return [
        { kind: 'length', label: 'Width', value: b.width, min: 0.5, max: 48, set: (v) => set((x) => (x.width = v)) },
        { kind: 'length', label: 'Thickness', value: b.thickness, min: 0.125, max: 12, set: (v) => set((x) => (x.thickness = v)) },
        { kind: 'checkbox', label: 'Include inside corners (Auto Place)', value: b.insideCorners, set: (v) => set((x) => (x.insideCorners = v)) },
        { kind: 'info', label: 'Height', value: 'From the bottom of the floor platform to the top plate (Set Top / Set Bottom on each board)' },
      ];
    }),
  ],
});

registerDefaultsSection({
  id: 'quoins',
  title: 'Quoins',
  order: 48,
  path: ['Corner Trim', 'Quoins'],
  keywords: ['quoin', 'corner trim', 'stone corner'],
  fields: (app) => [
    liveFields(app, (refresh) => {
      const q = quoinDefaults(app.store.data);
      const set = (fn: (x: Partial<QuoinDefaults>) => void): void => setSettings(app, (d) => fn((d.settings.quoins = { ...quoinDefaults(d) })), refresh);
      return [
        { kind: 'length', label: 'Width', value: q.width, min: 1, max: 96, set: (v) => set((x) => (x.width = v)) },
        { kind: 'length', label: 'Thickness', value: q.thickness, min: 0.125, max: 12, set: (v) => set((x) => (x.thickness = v)) },
        { kind: 'length', label: 'Quoin height', value: q.blockHeight, min: 1, max: 96, set: (v) => set((x) => (x.blockHeight = v)) },
        { kind: 'length', label: 'Quoin gap', value: q.gap, min: 0, max: 48, set: (v) => set((x) => (x.gap = v)) },
        { kind: 'select', label: 'Style', value: q.style, options: QUOIN_STYLES, set: (v) => set((x) => (x.style = v as QuoinStyle)) },
        { kind: 'checkbox', label: 'Swap start block', value: q.swap, set: (v) => set((x) => (x.swap = v)) },
        { kind: 'checkbox', label: 'Include inside corners (Auto Place)', value: q.insideCorners, set: (v) => set((x) => (x.insideCorners = v)) },
      ];
    }),
  ],
});

// ---------------------------------------------------------------------------
// Estimating: Exterior Trim

registerEstimator({
  id: 'corner-trim',
  estimate(app) {
    const store = app.store;
    const d = store.data;
    let boardLf = 0;
    let blocks = 0;
    const cache = new Map<string, LevelCorner[]>();
    for (const t of trims(d)) {
      let corners = cache.get(t.levelId);
      if (!corners) cache.set(t.levelId, (corners = levelCorners(store, t.levelId)));
      const c = resolveCorner(store, t, corners);
      const ext = c ? trimExtent(store, t, c) : null;
      if (!c || !ext) continue;
      const s = trimSpec(d, t);
      if (t.kind === 'board') boardLf += ((ext.y1 - ext.y0) * 2) / 12;
      else blocks += quoinCourses(ext.y1 - ext.y0, s.blockHeight, s.gap, s.width, s.style, s.swap).length;
    }
    const lines = [];
    if (boardLf > 0)
      lines.push({ category: 'Exterior Trim', item: 'Corner boards', code: 'trim-corner-board', qty: Math.ceil(boardLf * 1.1), unit: 'lf' as const, unitCost: 2.4, notes: `${Math.round(boardLf)} lf (two legs per corner) + 10% waste` });
    if (blocks > 0) lines.push({ category: 'Exterior Trim', item: 'Quoin blocks', code: 'trim-quoin', qty: blocks, unit: 'ea' as const, unitCost: 18 });
    return lines;
  },
});

// ---------------------------------------------------------------------------
// Startup

registerFeature({
  id: 'corner-trim',
  init(app) {
    liveStore = app.store;
  },
});
