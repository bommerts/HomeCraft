// 2D helpers for laying out members across polygons: line clipping
// (scanlines), per-edge polygon offsets and minimum-area orientation.

import { add, cross, dot, lineIntersect, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';

/** A stretch of a scanline inside a polygon, with the indices of the edges it enters/leaves through. */
export interface Interval {
  t0: number;
  t1: number;
  e0: number;
  e1: number;
}

/**
 * Clip the infinite line `origin + dir * t` against a polygon (any winding):
 * the inside stretches, sorted, with the edges they cross.
 */
export function clipLine(origin: Vec2, dir: Vec2, poly: Vec2[]): Interval[] {
  const n = poly.length;
  const hits: { t: number; e: number }[] = [];
  const nrm = perp(dir);
  for (let i = 0; i < n; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % n];
    const dp = dot(sub(p, origin), nrm);
    const dq = dot(sub(q, origin), nrm);
    // Half-open test so a line through a vertex counts it once.
    if ((dp > 0) === (dq > 0)) continue;
    const k = dp / (dp - dq);
    const x = add(p, scale(sub(q, p), k));
    hits.push({ t: dot(sub(x, origin), dir), e: i });
  }
  hits.sort((a, b) => a.t - b.t);
  const out: Interval[] = [];
  for (let i = 0; i + 1 < hits.length; i += 2) {
    if (hits[i + 1].t - hits[i].t > 1e-6) out.push({ t0: hits[i].t, t1: hits[i + 1].t, e0: hits[i].e, e1: hits[i + 1].e });
  }
  return out;
}

/** Remove the parts of intervals covered by `cut` intervals (edge indices of cut ends become -1). */
export function subtractIntervals(base: Interval[], cut: { t0: number; t1: number }[]): Interval[] {
  let out = base;
  for (const c of cut) {
    const next: Interval[] = [];
    for (const iv of out) {
      if (c.t1 <= iv.t0 || c.t0 >= iv.t1) {
        next.push(iv);
        continue;
      }
      if (c.t0 > iv.t0) next.push({ t0: iv.t0, t1: c.t0, e0: iv.e0, e1: -1 });
      if (c.t1 < iv.t1) next.push({ t0: c.t1, t1: iv.t1, e0: -1, e1: iv.e1 });
    }
    out = next;
  }
  return out;
}

/** Merge overlapping stretches. */
export function mergeIntervals(list: { t0: number; t1: number }[]): { t0: number; t1: number }[] {
  const s = [...list].sort((a, b) => a.t0 - b.t0);
  const out: { t0: number; t1: number }[] = [];
  for (const iv of s) {
    const last = out[out.length - 1];
    if (last && iv.t0 <= last.t1 + 1e-6) last.t1 = Math.max(last.t1, iv.t1);
    else out.push({ ...iv });
  }
  return out;
}

/** Keep only the parts of intervals inside `allowed` (edge indices of new cut ends become -1). */
export function intersectIntervals(base: Interval[], allowed: { t0: number; t1: number }[]): Interval[] {
  const out: Interval[] = [];
  for (const iv of base) {
    for (const a of mergeIntervals(allowed)) {
      const t0 = Math.max(iv.t0, a.t0);
      const t1 = Math.min(iv.t1, a.t1);
      if (t1 - t0 > 1e-6) out.push({ t0, t1, e0: t0 === iv.t0 ? iv.e0 : -1, e1: t1 === iv.t1 ? iv.e1 : -1 });
    }
  }
  return out;
}

/** Positive-area (counter-clockwise in x/y algebra) copy of a polygon. */
export function ccw(poly: Vec2[]): Vec2[] {
  return polygonArea(poly) < 0 ? [...poly].reverse() : poly;
}

/**
 * Offset each edge i (poly[i] -> poly[i+1]) of a positive-area polygon
 * OUTWARD by out[i] (negative moves it inward); corners are re-intersected.
 */
export function offsetEdges(poly: Vec2[], out: number[]): Vec2[] {
  const n = poly.length;
  const lines = poly.map((p, i) => {
    const q = poly[(i + 1) % n];
    const d = norm(sub(q, p));
    // Interior is on the left of a positive-area polygon: outward is the right normal.
    const o = scale(perp(d), -1);
    return { p: add(p, scale(o, out[i])), d };
  });
  const res: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const prev = lines[(i - 1 + n) % n];
    const cur = lines[i];
    const x = Math.abs(cross(prev.d, cur.d)) < 1e-6 ? null : lineIntersect(prev.p, prev.d, cur.p, cur.d);
    res.push(x ?? cur.p);
  }
  return res;
}

/** Outward unit normal of edge i of a positive-area polygon. */
export function outwardNormal(poly: Vec2[], i: number): Vec2 {
  const p = poly[i];
  const q = poly[(i + 1) % poly.length];
  return scale(perp(norm(sub(q, p))), -1);
}

/**
 * Orientation of a polygon's minimum-area bounding rectangle among its edge
 * directions: `along` is the rectangle's longer side, with the extents of the
 * polygon along `along` and across it (`perp(along)`).
 */
export function orientedBox(poly: Vec2[]): { along: Vec2; across: Vec2; min: Vec2; max: Vec2; area: number } {
  let best: { along: Vec2; across: Vec2; min: Vec2; max: Vec2; area: number } | null = null;
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const d = norm(sub(poly[(i + 1) % n], poly[i]));
    if (d.x === 0 && d.y === 0) continue;
    const c = perp(d);
    let a0 = Infinity;
    let a1 = -Infinity;
    let b0 = Infinity;
    let b1 = -Infinity;
    for (const p of poly) {
      const a = dot(p, d);
      const b = dot(p, c);
      a0 = Math.min(a0, a);
      a1 = Math.max(a1, a);
      b0 = Math.min(b0, b);
      b1 = Math.max(b1, b);
    }
    const area = (a1 - a0) * (b1 - b0);
    // Prefer axis-aligned results on ties (rectangles report 4 equal options).
    if (!best || area < best.area - 1e-6) {
      const longIsA = a1 - a0 >= b1 - b0;
      best = longIsA
        ? { along: d, across: c, min: { x: a0, y: b0 }, max: { x: a1, y: b1 }, area }
        : { along: c, across: scale(d, -1), min: { x: b0, y: -a1 }, max: { x: b1, y: -a0 }, area };
    }
  }
  if (!best) return { along: { x: 1, y: 0 }, across: { x: 0, y: 1 }, min: { x: 0, y: 0 }, max: { x: 0, y: 0 }, area: 0 };
  // Canonical direction (pointing right, or down when vertical) so layouts are stable.
  if (best.along.x < -1e-9 || (Math.abs(best.along.x) <= 1e-9 && best.along.y < 0)) {
    best = {
      along: scale(best.along, -1),
      across: scale(best.across, -1),
      min: { x: -best.max.x, y: -best.max.y },
      max: { x: -best.min.x, y: -best.min.y },
      area: best.area,
    };
  }
  return best;
}

/** Even layout positions from `lo` to `hi`: the first and last members flush with the ends, the rest on `spacing` centres from `lo`. */
export function layoutPositions(lo: number, hi: number, spacing: number, width: number): number[] {
  const out: number[] = [];
  if (hi - lo < width) return hi - lo > 0.5 ? [(lo + hi) / 2] : out;
  const first = lo + width / 2;
  const last = hi - width / 2;
  out.push(first);
  for (let s = lo + spacing; s < last - width * 0.99; s += spacing) {
    if (s - out[out.length - 1] >= width * 0.99) out.push(s);
  }
  if (last - out[out.length - 1] >= width * 0.99) out.push(last);
  return out;
}
