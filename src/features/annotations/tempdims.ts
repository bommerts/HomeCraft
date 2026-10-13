// Temporary dimensions (Chief Architect's signature editing aid), pure:
// distances from ONE selected object, door/window or wall to what is
// around it. Each comes with the direction the selection moves to shorten
// it, so typing a new value moves the selection.
//
//  objects   ±x / ±y in the object's own frame to the nearest wall surface
//  openings  along the wall to the nearest jamb of another opening or the
//            corner where the wall's face meets another wall (one ending
//            there or teeing into its middle)
//  walls     to the facing surface of the nearest parallel wall on each side

import { add, dist, dot, lineIntersect, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Opening, PlacedObject, Wall } from '../../core/model';
import type { EntityRef } from '../../core/drawing';
import { objectAxes, openingPoint, teeGaps, wallU, walkRun, type WallIndex } from './anchors';

export interface TempDim {
  /** Ends of the measurement (a on the selection, b on what it measures to). */
  a: Vec2;
  b: Vec2;
  value: number;
  /** The entity a typed value moves. */
  ref: EntityRef;
  /** Unit vector the entity moves along to make the distance shorter. */
  dir: Vec2;
  /** Draw the line offset from a-b along `n` by `offPx` screen pixels. */
  n?: Vec2;
  offPx?: number;
}

const REACH = 600;

/** First hit of a ray (p + t·dir, t > 0) on the edges of the given polygons, skipping polygons containing p. */
export function rayCast(polys: Vec2[][], p: Vec2, dir: Vec2, maxT = REACH): { at: Vec2; t: number } | null {
  let best: { at: Vec2; t: number } | null = null;
  for (const poly of polys) {
    if (poly.length < 3 || pointInPolygon(p, poly)) continue;
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i];
      const b = poly[(i + 1) % poly.length];
      const e = sub(b, a);
      const x = lineIntersect(p, dir, a, e);
      if (!x) continue;
      const t = dot(sub(x, p), dir);
      const L = dot(e, e);
      const s = L > 1e-9 ? dot(sub(x, a), e) / L : -1;
      if (t <= 1e-6 || t > maxT || s < -1e-6 || s > 1 + 1e-6) continue;
      if (!best || t < best.t) best = { at: x, t };
    }
  }
  return best;
}

/** Distances from a library object's four sides to the nearest wall surfaces (wall polygons = plan outlines). */
export function objectTempDims(o: PlacedObject, wallPolys: Vec2[][], reach = REACH): TempDim[] {
  const { ux, uy } = objectAxes(o);
  const c = { x: o.x, y: o.y };
  const out: TempDim[] = [];
  const sides: { dir: Vec2; half: number; along: Vec2; alongHalf: number }[] = [
    { dir: ux, half: o.width / 2, along: uy, alongHalf: o.depth / 2 },
    { dir: scale(ux, -1), half: o.width / 2, along: uy, alongHalf: o.depth / 2 },
    { dir: uy, half: o.depth / 2, along: ux, alongHalf: o.width / 2 },
    { dir: scale(uy, -1), half: o.depth / 2, along: ux, alongHalf: o.width / 2 },
  ];
  for (const s of sides) {
    // A quarter of the way along the side, clear of the object's own size labels.
    const origin = add(add(c, scale(s.dir, s.half)), scale(s.along, -s.alongHalf * 0.5));
    const hit = rayCast(wallPolys, add(origin, scale(s.dir, -0.01)), s.dir, reach);
    if (!hit) continue;
    const value = dist(origin, hit.at);
    if (value < 0.05) continue;
    out.push({ a: origin, b: hit.at, value, ref: { type: 'object', id: o.id }, dir: s.dir });
  }
  return out;
}

/**
 * Distances along the wall from a door/window's sides to the nearest other
 * opening or the end of the wall's face (where another wall meets it), on
 * the wall's right face (where the opening's own width is shown).
 */
export function openingTempDims(ix: WallIndex, o: Opening, openings: Opening[], side: 1 | -1 = -1): TempDim[] {
  const w = ix.walls.get(o.wallId);
  if (!w) return [];
  const u = wallU(w);
  const n = scale(perp(u), side);
  const sOf = (p: Vec2): number => dot(sub(p, w.a), u);
  const s0 = o.offset - o.width / 2;
  const s1 = o.offset + o.width / 2;
  const toA = walkRun(ix, w, 'a', side);
  const toB = walkRun(ix, w, 'b', side);
  let lo = sOf(toA.point);
  let hi = sOf(toB.point);
  // A wall teeing into this face ends it there too (Chief keeps the wall whole at the T).
  for (const [g0, g1] of teeGaps(ix, w, side)) {
    if (g1 <= s0 + 1e-6) lo = Math.max(lo, g1);
    if (g0 >= s1 - 1e-6) hi = Math.min(hi, g0);
  }
  // Other openings on the same straight run of wall.
  const runWalls = new Map<string, Wall>();
  for (const x of [...toA.walls, ...toB.walls]) runWalls.set(x.id, x);
  for (const q of openings) {
    if (q.id === o.id) continue;
    const qw = runWalls.get(q.wallId);
    if (!qw) continue;
    const e0 = sOf(openingPoint(qw, q, 's0', 0));
    const e1 = sOf(openingPoint(qw, q, 's1', 0));
    const qa = Math.min(e0, e1);
    const qb = Math.max(e0, e1);
    if (qb <= s0 + 1e-6) lo = Math.max(lo, qb);
    if (qa >= s1 - 1e-6) hi = Math.min(hi, qa);
  }
  const at = (s: number): Vec2 => add(add(w.a, scale(u, s)), scale(n, w.thickness / 2));
  const ref = { type: 'opening', id: o.id };
  const out: TempDim[] = [];
  if (s0 - lo > 0.05) out.push({ a: at(s0), b: at(lo), value: s0 - lo, ref, dir: scale(u, -1), n, offPx: 16 });
  if (hi - s1 > 0.05) out.push({ a: at(s1), b: at(hi), value: hi - s1, ref, dir: u, n, offPx: 16 });
  return out;
}

/** Surface-to-surface distances from a wall to the nearest parallel wall on each side. */
export function wallTempDims(ix: WallIndex, w: Wall, reach = REACH): TempDim[] {
  const u = wallU(w);
  const n = perp(u);
  const L = dist(w.a, w.b);
  const h = w.thickness / 2;
  const best: Record<string, { v: Wall; gap: number; s0: number; s1: number } | undefined> = {};
  for (const v of ix.walls.values()) {
    if (v.id === w.id) continue;
    const vu = wallU(v);
    if (Math.abs(vu.x * u.y - vu.y * u.x) > 0.0175) continue; // not parallel (1°)
    const dc = dot(sub(v.a, w.a), n);
    const gap = Math.abs(dc) - h - v.thickness / 2;
    if (gap < 0.5 || gap > reach) continue;
    const ta = dot(sub(v.a, w.a), u);
    const tb = dot(sub(v.b, w.a), u);
    const s0 = Math.max(0, Math.min(ta, tb));
    const s1 = Math.min(L, Math.max(ta, tb));
    if (s1 - s0 < 1) continue;
    const key = dc > 0 ? 'l' : 'r';
    const cur = best[key];
    if (!cur || gap < cur.gap) best[key] = { v, gap, s0, s1 };
  }
  const out: TempDim[] = [];
  for (const key of ['l', 'r'] as const) {
    const b = best[key];
    if (!b) continue;
    const sgn = key === 'l' ? 1 : -1;
    // Off the middle so it clears the wall's own length label.
    const s = b.s0 + (b.s1 - b.s0) * 0.3;
    const a = add(add(w.a, scale(u, s)), scale(n, sgn * h));
    const pb = add(a, scale(n, sgn * b.gap));
    out.push({ a, b: pb, value: b.gap, ref: { type: 'wall', id: w.id }, dir: scale(n, sgn) });
  }
  return out;
}

/** The movement that changes a temporary dimension from its value to `target`. */
export function tempMove(t: TempDim, target: number): Vec2 {
  return scale(t.dir, t.value - target);
}
