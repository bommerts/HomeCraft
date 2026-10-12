// Automatic fillers and blind corners (Chief Architect [M p.649-650, 667]).
//
// - Cabinets of the same tier and height placed side by side within 3" of
//   one another get a filler in the gap: a front surface (and toe kick), with
//   the countertop running continuously over base fillers.
// - A cabinet side within 3" of a wall gets a filler to the wall (the
//   countertop already runs to the wall).
// - Cabinets meeting at a corner (one butting into the other's front) within
//   3" get a filler in the angle between them, and the cabinet whose front is
//   partly hidden becomes a blind cabinet: its doors and drawers are laid out
//   on the visible part only.
//
// Pure geometry (no DOM, no three.js); computed from the plan on demand.

import { dot, type Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import type { EdgeRole, TaggedPoly } from './shapes';
import { planFootprint } from './shapes';
import {
  defaultsFamilyOf,
  generalValue,
  hasCountertop,
  kindOf,
  opt,
  propsOf,
  STD,
  toeDepthOf,
  toeHeightOf,
  type DefaultsFamily,
  type PlanLike,
} from './spec';

/** Gaps of at most this much are filled (Chief: 3"). */
export const FILL_GAP = 3;
const EPS = 0.05;

export interface AutoFiller {
  /** The cabinet the filler takes its materials, toe kick and countertop from. */
  owner: string;
  /** The cabinet (or null for a wall) on the other side. */
  other: string | null;
  family: DefaultsFamily;
  /** Counter-clockwise footprint (plan) with edge roles (the front edge is 'front'). */
  poly: TaggedPoly;
  /** The front edge, from the viewer's left to right as seen from the front. */
  front: { a: Vec2; b: Vec2 };
  /** Bottom and top of the box above the level floor. */
  bottom: number;
  top: number;
  toe: number;
  toeDepth: number;
  /** Base fillers carry the countertop (part of the owner's run). */
  counter: boolean;
}

/** Cabinets that take part in automatic fillers and blind corners: rectangular boxes of the base, wall and full height families. */
const RECT_TYPES = new Set(['base', 'drawer', 'sink', 'wall', 'wall-glass', 'wall-open', 'wall-microwave', 'pantry', 'oven', 'fridge', 'linen', 'vanity', 'vanity-double', 'filler']);

interface Box {
  o: PlacedObject;
  fam: DefaultsFamily;
  ux: Vec2;
  uy: Vec2;
  /** Extents along the cabinet's own axes (plan projections). */
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  z0: number;
  z1: number;
}

function axes(rot: number): { ux: Vec2; uy: Vec2 } {
  return { ux: { x: Math.cos(rot), y: Math.sin(rot) }, uy: { x: -Math.sin(rot), y: Math.cos(rot) } };
}

function extent(pts: Vec2[], u: Vec2): [number, number] {
  let lo = Infinity;
  let hi = -Infinity;
  for (const p of pts) {
    const t = dot(p, u);
    lo = Math.min(lo, t);
    hi = Math.max(hi, t);
  }
  return [lo, hi];
}

function boxOf(o: PlacedObject): Box | null {
  const k = kindOf(o);
  const fam = defaultsFamilyOf(k);
  if (!k || !fam || !RECT_TYPES.has(k.type)) return null;
  const { ux, uy } = axes(o.rotation);
  const pts = planFootprint(o).pts;
  const [x0, x1] = extent(pts, ux);
  const [y0, y1] = extent(pts, uy);
  return { o, fam, ux, uy, x0, x1, y0, y1, z0: o.elevation, z1: o.elevation + o.height };
}

const tier = (b: Box): 'wall' | 'floor' => (b.fam === 'wall' ? 'wall' : 'floor');

/** Map a point given in a box's axes (s along ux, t along uy) back to plan. */
function P(b: Box, s: number, t: number): Vec2 {
  return { x: b.ux.x * s + b.uy.x * t, y: b.ux.y * s + b.uy.y * t };
}

/** A rectangle in a box's axes as a counter-clockwise tagged polygon (back at t0, front at t1). */
function rectPoly(b: Box, s0: number, s1: number, t0: number, t1: number): TaggedPoly {
  // In the box's axes (ux, uy) the corners in this order are counter-clockwise (x/y algebra) when ux x uy > 0, which holds for rotations.
  const pts = [P(b, s0, t0), P(b, s1, t0), P(b, s1, t1), P(b, s0, t1)];
  const roles: EdgeRole[] = ['back', 'side', 'front', 'side'];
  return { pts, roles };
}

function overlaps(a0: number, a1: number, b0: number, b1: number, min = 1): boolean {
  return Math.min(a1, b1) - Math.max(a0, b0) > min;
}

function makeFiller(plan: PlanLike | undefined, owner: Box, other: string | null, s0: number, s1: number, t0: number, t1: number): AutoFiller {
  const o = owner.o;
  return {
    owner: o.id,
    other,
    family: owner.fam,
    poly: rectPoly(owner, s0, s1, t0, t1),
    front: { a: P(owner, s0, t1), b: P(owner, s1, t1) },
    bottom: o.elevation,
    top: o.elevation + o.height,
    toe: toeHeightOf(plan, o),
    toeDepth: toeDepthOf(plan, o),
    counter: owner.fam === 'base' && hasCountertop(plan, o),
  };
}

/** Is anything else (another object) in the region? Then it is not an empty gap. */
function occupied(objects: PlacedObject[], skip: Set<string>, region: TaggedPoly, z0: number, z1: number): boolean {
  const { ux, uy } = { ux: unit(region.pts[0], region.pts[1]), uy: unit(region.pts[1], region.pts[2]) };
  const [r0, r1] = extent(region.pts, ux);
  const [q0, q1] = extent(region.pts, uy);
  for (const n of objects) {
    if (skip.has(n.id)) continue;
    if (Math.min(z1, n.elevation + n.height) - Math.max(z0, n.elevation) <= 1) continue;
    const pts = kindOf(n) ? planFootprint(n).pts : rectOf(n);
    const [a0, a1] = extent(pts, ux);
    const [b0, b1] = extent(pts, uy);
    if (overlaps(r0, r1, a0, a1, 0.05) && overlaps(q0, q1, b0, b1, 0.05)) return true;
  }
  return false;
}

function unit(a: Vec2, b: Vec2): Vec2 {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const L = Math.hypot(dx, dy) || 1;
  return { x: dx / L, y: dy / L };
}

function rectOf(o: PlacedObject): Vec2[] {
  const w = o.width / 2;
  const d = o.depth / 2;
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  return [
    [-w, -d],
    [w, -d],
    [w, d],
    [-w, d],
  ].map(([x, y]) => ({ x: o.x + x * c - y * s, y: o.y + x * s + y * c }));
}

/** Automatic fillers on one level (`objects` are the level's objects, `walls` its wall outlines). */
export function autoFillers(plan: PlanLike | undefined, objects: PlacedObject[], walls: Vec2[][]): AutoFiller[] {
  if (!generalValue(plan, 'autoFillers')) return [];
  const boxes = objects.map(boxOf).filter((b): b is Box => !!b && !propsOf(b.o).noAutoFillers);
  const out: AutoFiller[] = [];
  const seen = new Set<string>();
  for (const a of boxes) {
    // ---- Side by side, same facing: fill gaps of up to 3" between neighbours of the same height.
    for (const b of boxes) {
      if (a === b || tier(a) !== tier(b)) continue;
      if (dot(a.ux, b.ux) < 0.9999) continue;
      if (Math.abs(a.z0 - b.z0) > 0.1 || Math.abs(a.z1 - b.z1) > 0.1) continue;
      // b's extents in a's axes.
      const pts = planFootprint(b.o).pts;
      const [bx0] = extent(pts, a.ux);
      const [by0, by1] = extent(pts, a.uy);
      const gap = bx0 - a.x1;
      if (gap <= EPS || gap > FILL_GAP + EPS) continue;
      if (Math.abs(by1 - a.y1) > 0.5) continue;
      const t0 = Math.max(a.y0, by0);
      const t1 = Math.min(a.y1, by1);
      if (t1 - t0 < 1) continue;
      const key = [a.o.id, b.o.id].sort().join('|');
      if (seen.has(key)) continue;
      const f = makeFiller(plan, a, b.o.id, a.x1, bx0, t0, t1);
      if (occupied(objects, new Set([a.o.id, b.o.id]), f.poly, f.bottom, f.top)) continue;
      seen.add(key);
      out.push(f);
    }
    // ---- A side within 3" of a wall: fill to the wall.
    for (const side of [-1, 1] as const) {
      let best: number | null = null;
      for (const w of walls) {
        const [wx0, wx1] = extent(w, a.ux);
        const [wy0, wy1] = extent(w, a.uy);
        if (!overlaps(a.y0, a.y1, wy0, wy1, 1)) continue;
        const gap = side > 0 ? wx0 - a.x1 : a.x0 - wx1;
        if (gap <= EPS || gap > FILL_GAP + EPS) continue;
        // The wall must lie beside the cabinet, not across it.
        if (side > 0 ? wx1 <= a.x1 : wx0 >= a.x0) continue;
        if (best === null || gap < best) best = gap;
      }
      if (best === null) continue;
      const s0 = side > 0 ? a.x1 : a.x0 - best;
      const s1 = side > 0 ? a.x1 + best : a.x0;
      const f = makeFiller(plan, a, null, s0, s1, a.y0, a.y1);
      if (occupied(objects, new Set([a.o.id]), f.poly, f.bottom, f.top)) continue;
      out.push(f);
    }
  }
  // ---- Corners: a cabinet whose side is within 3" of another's front, at right angles.
  for (const b of boxes) {
    for (const a of boxes) {
      if (a === b || tier(a) !== tier(b)) continue;
      const g = cornerGap(a, b);
      if (!g || g.gap <= EPS) continue;
      const f = makeFiller(plan, b, a.o.id, g.s0, g.s1, b.y0, b.y1);
      if (occupied(objects, new Set([a.o.id, b.o.id]), f.poly, f.bottom, f.top)) continue;
      out.push(f);
    }
  }
  return out;
}

/**
 * Cabinet b butting (side first) into the front of cabinet a at right angles:
 * the gap between b's side and a's front, as a range along b's width axis.
 */
function cornerGap(a: Box, b: Box): { gap: number; s0: number; s1: number } | null {
  if (Math.abs(dot(a.ux, b.ux)) > 0.0001) return null;
  // a's front faces along a.uy; b's side must face back toward a's front.
  const along = dot(a.uy, b.ux);
  const ptsA = planFootprint(a.o).pts;
  const [ax0, ax1] = extent(ptsA, b.ux);
  const [ay0, ay1] = extent(ptsA, b.uy);
  // b's depth band must lie across a's width.
  if (!overlaps(ay0, ay1, b.y0, b.y1, 1)) return null;
  if (along > 0.999) {
    // a's front is its extent ax1 along b.ux; b is to its right (b.x0 >= ax1).
    const gap = b.x0 - ax1;
    if (gap < -EPS || gap > FILL_GAP + EPS) return null;
    return { gap, s0: ax1, s1: b.x0 };
  }
  if (along < -0.999) {
    const gap = ax0 - b.x1;
    if (gap < -EPS || gap > FILL_GAP + EPS) return null;
    return { gap, s0: b.x1, s1: ax0 };
  }
  return null;
}

/** A solid of an automatic filler in 3D: a plan polygon (counter-clockwise) extruded between heights above the level floor. */
export interface FillerSolid {
  pts: Vec2[];
  y0: number;
  y1: number;
  /** Material slot; the toe kick is the box finish a shade darker. */
  slot: 'door' | 'box' | 'toe';
}

/**
 * The 3D pieces of an automatic filler: its front surface (flush with the
 * doors, above the toe kick), the toe kick plate set back by the toe depth,
 * a wall filler's bottom, and the crown and light rail of the cabinets
 * beside it [M p.649].
 */
export function fillerSolids(plan: PlanLike | undefined, f: AutoFiller, owner: PlacedObject): FillerSolid[] {
  const { a, b } = f.front;
  const L = Math.hypot(b.x - a.x, b.y - a.y);
  if (L < 0.05) return [];
  const u = { x: (b.x - a.x) / L, y: (b.y - a.y) / L };
  // a→b runs left to right as seen from the front, so "back" (into the cabinet) is u turned clockwise in plan (y down).
  const back = { x: u.y, y: -u.x };
  const at = (p: Vec2, off: number): Vec2 => ({ x: p.x + back.x * off, y: p.y + back.y * off });
  const panel = (off0: number, off1: number): Vec2[] => {
    const pts = [at(a, off0), at(b, off0), at(b, off1), at(a, off1)];
    let area = 0;
    for (let i = 0; i < 4; i++) area += pts[i].x * pts[(i + 1) % 4].y - pts[(i + 1) % 4].x * pts[i].y;
    return area < 0 ? pts.reverse() : pts;
  };
  const out: FillerSolid[] = [];
  const wall = f.family === 'wall';
  out.push({ pts: panel(0, STD.doorT), y0: f.bottom + (wall ? 0 : f.toe), y1: f.top, slot: 'door' });
  // The toe kick plate lines up with the cabinets': the toe depth behind the box front (the doors' thickness behind the face).
  const toeFace = STD.doorT + f.toeDepth;
  if (!wall && f.toe > 0) out.push({ pts: panel(toeFace, toeFace + STD.side), y0: f.bottom, y1: f.bottom + f.toe, slot: 'toe' });
  if (wall) out.push({ pts: panel(STD.doorT, Math.max(STD.doorT + 0.5, owner.depth - STD.back)), y0: f.bottom, y1: f.bottom + STD.side, slot: 'box' });
  if (f.family !== 'base' && opt(plan, owner, 'crown')) {
    const steps: [number, number, number][] = [
      [0, 1.25, 0.6],
      [1.25, 2.5, 1.5],
      [2.5, 3.25, 2.4],
    ];
    for (const [ya, yb, o] of steps) out.push({ pts: panel(-o, 0.01), y0: f.top + ya, y1: f.top + yb, slot: 'door' });
  }
  if (wall && opt(plan, owner, 'lightRail')) out.push({ pts: panel(-0.25, 0.75), y0: f.bottom - 1.25, y1: f.bottom, slot: 'door' });
  // Base molding continues across the filler (on its toe kick when there is one).
  if (!wall && opt(plan, owner, 'baseMolding')) {
    const face = f.toe > 0 ? toeFace : 0;
    const h = f.toe > 0 ? Math.min(3.25, f.toe) : 3.25;
    out.push({ pts: panel(face - 0.5, face), y0: f.bottom, y1: f.bottom + h, slot: 'door' });
  }
  return out;
}

/**
 * How much of a cabinet's front is hidden at its local left and right ends by
 * cabinets butting into it at a corner (and their fillers), in model
 * (unmirrored) terms. Zero when Create Automatic Blind Corner Cabinets is off.
 */
export function blindOf(plan: PlanLike | undefined, o: PlacedObject, objects: PlacedObject[]): { left: number; right: number } {
  const none = { left: 0, right: 0 };
  if (!generalValue(plan, 'autoBlind')) return none;
  const a = boxOf(o);
  if (!a) return none;
  const k = kindOf(o)!;
  if (k.type === 'filler' || k.type === 'fridge' || k.type === 'oven') return none;
  let lo = 0;
  let hi = 0;
  for (const n of objects) {
    if (n.id === o.id) continue;
    const b = boxOf(n);
    if (!b || tier(a) !== tier(b)) continue;
    if (Math.min(a.z1, b.z1) - Math.max(a.z0, b.z0) <= 1) continue;
    const g = cornerGap(a, b);
    if (!g) continue;
    // The part of a's front behind b (and its filler), along a's width.
    const ptsB = planFootprint(b.o).pts;
    const [c0, c1] = extent(ptsB, a.ux);
    const s0 = Math.max(a.x0, c0);
    const s1 = Math.min(a.x1, c1);
    if (s1 - s0 < 1) continue;
    if (s0 - a.x0 < 0.5) lo = Math.max(lo, s1 - a.x0);
    else if (a.x1 - s1 < 0.5) hi = Math.max(hi, a.x1 - s0);
  }
  if (lo < 0.5 && hi < 0.5) return none;
  // Plan "low" is local -x unless the cabinet is mirrored.
  return o.mirrored ? { left: hi, right: lo } : { left: lo, right: hi };
}
