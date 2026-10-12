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

/**
 * Even layout positions from `lo` to `hi`: the first and last members flush
 * with the ends, the rest on `spacing` centres measured from `ref` (default
 * `lo`; a Framing Reference Marker or a platform-wide origin otherwise).
 */
export function layoutPositions(lo: number, hi: number, spacing: number, width: number, ref = lo): number[] {
  const out: number[] = [];
  if (hi - lo < width) return hi - lo > 0.5 ? [(lo + hi) / 2] : out;
  const first = lo + width / 2;
  const last = hi - width / 2;
  out.push(first);
  // First layout position past the flush first member.
  let s = ref + Math.ceil((first + width * 0.99 - ref) / spacing - 1e-9) * spacing;
  if (ref === lo) s = Math.max(s, lo + spacing);
  for (; s < last - width * 0.99; s += spacing) {
    if (s - out[out.length - 1] >= width * 0.99) out.push(s);
  }
  if (last - out[out.length - 1] >= width * 0.99) out.push(last);
  return out;
}

// ---------------------------------------------------------------------------
// Splitting polygons along supports (bearing walls, beams, bearing lines)

/** What an edge of a platform piece lies on: an exterior wall, an interior (non-bearing) wall, or a support it was cut along. */
export type EdgeKind = 'ext' | 'int' | 'cut';

/** A positive-area polygon whose edge i (poly[i] -> poly[i+1]) is tagged tags[i]. */
export interface TaggedPoly {
  poly: Vec2[];
  tags: EdgeKind[];
}

/** Signed distance of p from the line through a along unit u (left positive). */
const side = (p: Vec2, a: Vec2, u: Vec2): number => cross(u, sub(p, a));

/**
 * The chords of `poly` along the line through a-b that lie inside the
 * polygon and within the segment a-b (stretched by `tol` at both ends), as
 * pairs of boundary points.
 */
export function chordsAlong(poly: Vec2[], a: Vec2, b: Vec2, tol: number, clear = 0): [Vec2, Vec2][] {
  const L = Math.hypot(b.x - a.x, b.y - a.y);
  if (L < 1e-6) return [];
  const u = scale(sub(b, a), 1 / L);
  const n = poly.length;
  const eps = 1e-7;
  const d = poly.map((p) => {
    const s = side(p, a, u);
    return Math.abs(s) < eps ? 0 : s;
  });
  const ts: number[] = [];
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    if ((d[i] > 0 && d[j] < 0) || (d[i] < 0 && d[j] > 0)) {
      const k = d[i] / (d[i] - d[j]);
      const x = add(poly[i], scale(sub(poly[j], poly[i]), k));
      ts.push(dot(sub(x, a), u));
    } else if (d[i] === 0) ts.push(dot(sub(poly[i], a), u));
  }
  ts.sort((x, y) => x - y);
  const uniq = ts.filter((t, i) => i === 0 || t - ts[i - 1] > 1e-6);
  const out: [Vec2, Vec2][] = [];
  for (let i = 0; i + 1 < uniq.length; i++) {
    const t0 = uniq[i];
    const t1 = uniq[i + 1];
    if (t1 - t0 < 0.5) continue;
    if (t0 < -tol || t1 > L + tol) continue;
    const mid = add(a, scale(u, (t0 + t1) / 2));
    if (!strictlyInside(mid, poly)) continue;
    // A support running just inside an edge (the wall under a platform's rim) doesn't divide it.
    if (clear > 0 && boundaryDist(mid, poly) < clear) continue;
    out.push([add(a, scale(u, t0)), add(a, scale(u, t1))]);
  }
  return out;
}

/** Inside the polygon and not on its boundary. */
function strictlyInside(p: Vec2, poly: Vec2[]): boolean {
  for (let i = 0; i < poly.length; i++) {
    const q = poly[i];
    const r = poly[(i + 1) % poly.length];
    if (segDist(p, q, r) < 0.05) return false;
  }
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const pi = poly[i];
    const pj = poly[j];
    if (pi.y > p.y !== pj.y > p.y && p.x < ((pj.x - pi.x) * (p.y - pi.y)) / (pj.y - pi.y) + pi.x) inside = !inside;
  }
  return inside;
}

/** Distance from a point to a polygon's boundary. */
export function boundaryDist(p: Vec2, poly: Vec2[]): number {
  let best = Infinity;
  for (let i = 0; i < poly.length; i++) best = Math.min(best, segDist(p, poly[i], poly[(i + 1) % poly.length]));
  return best;
}

export function segDist(p: Vec2, a: Vec2, b: Vec2): number {
  const ab = sub(b, a);
  const L2 = dot(ab, ab);
  const t = L2 < 1e-12 ? 0 : Math.max(0, Math.min(1, dot(sub(p, a), ab) / L2));
  return Math.hypot(p.x - (a.x + ab.x * t), p.y - (a.y + ab.y * t));
}

/** Insert a boundary point (on edge or vertex) and return its index. */
function insertOnBoundary(tp: TaggedPoly, p: Vec2): number {
  const { poly, tags } = tp;
  for (let i = 0; i < poly.length; i++) if (Math.hypot(poly[i].x - p.x, poly[i].y - p.y) < 1e-4) return i;
  let best = -1;
  let bestD = Infinity;
  for (let i = 0; i < poly.length; i++) {
    const dd = segDist(p, poly[i], poly[(i + 1) % poly.length]);
    if (dd < bestD) {
      bestD = dd;
      best = i;
    }
  }
  if (best < 0 || bestD > 0.01) return -1;
  poly.splice(best + 1, 0, { ...p });
  tags.splice(best + 1, 0, tags[best]);
  return best + 1;
}

/** Split a tagged polygon along a chord p-q (both on its boundary, interior inside); the new edges are tagged 'cut'. */
export function splitByChord(tp: TaggedPoly, p: Vec2, q: Vec2): TaggedPoly[] {
  const work: TaggedPoly = { poly: [...tp.poly], tags: [...tp.tags] };
  const ip0 = insertOnBoundary(work, p);
  if (ip0 < 0) return [tp];
  const iq = insertOnBoundary(work, q);
  if (iq < 0) return [tp];
  const ip = work.poly.findIndex((v) => Math.hypot(v.x - p.x, v.y - p.y) < 1e-4);
  if (ip < 0 || ip === iq) return [tp];
  const n = work.poly.length;
  const walk = (from: number, to: number): TaggedPoly => {
    const poly: Vec2[] = [];
    const tags: EdgeKind[] = [];
    for (let i = from; ; i = (i + 1) % n) {
      poly.push(work.poly[i]);
      if (i === to) {
        tags.push('cut');
        break;
      }
      tags.push(work.tags[i]);
    }
    return { poly, tags };
  };
  const pieces = [walk(ip, iq), walk(iq, ip)].filter((x) => x.poly.length >= 3 && Math.abs(polygonArea(x.poly)) > 1);
  if (pieces.length < 2) return [tp];
  return pieces.map((x) => (polygonArea(x.poly) < 0 ? { poly: [...x.poly].reverse(), tags: reverseTags(x.tags) } : x));
}

function reverseTags(tags: EdgeKind[]): EdgeKind[] {
  // Edge i of the reversed polygon is edge (n - 2 - i) of the original.
  const n = tags.length;
  return tags.map((_, i) => tags[(n - 2 - i + 2 * n) % n]);
}

/** Split a tagged polygon along every chord the segment a-b makes through it. */
export function splitAlong(tp: TaggedPoly, a: Vec2, b: Vec2, tol: number, clear = 0, depth = 0): TaggedPoly[] {
  if (depth > 24) return [tp];
  const chords = chordsAlong(tp.poly, a, b, tol, clear);
  if (!chords.length) return [tp];
  const parts = splitByChord(tp, chords[0][0], chords[0][1]);
  if (parts.length < 2) return [tp];
  return parts.flatMap((part) => splitAlong(part, a, b, tol, clear, depth + 1));
}

/** Do two edges lie on the same line and overlap by more than `minOverlap`? Returns the overlap length. */
export function sharedLength(p: Vec2, q: Vec2, r: Vec2, s: Vec2, offTol = 0.3): number {
  const L = Math.hypot(q.x - p.x, q.y - p.y);
  if (L < 1e-6) return 0;
  const u = scale(sub(q, p), 1 / L);
  if (Math.abs(side(r, p, u)) > offTol || Math.abs(side(s, p, u)) > offTol) return 0;
  const t0 = dot(sub(r, p), u);
  const t1 = dot(sub(s, p), u);
  return Math.min(L, Math.max(t0, t1)) - Math.max(0, Math.min(t0, t1));
}

/** Centroid-ish interior point of a polygon (its label point if inside, else a vertex-adjacent interior point). */
export function insidePoint(poly: Vec2[]): Vec2 {
  let cx = 0;
  let cy = 0;
  for (const p of poly) {
    cx += p.x / poly.length;
    cy += p.y / poly.length;
  }
  const c = { x: cx, y: cy };
  if (strictlyInside(c, poly)) return c;
  // March along a horizontal line through the centroid.
  const iv = clipLine({ x: 0, y: cy }, { x: 1, y: 0 }, poly).sort((x, y) => y.t1 - y.t0 - (x.t1 - x.t0))[0];
  return iv ? { x: (iv.t0 + iv.t1) / 2, y: cy } : poly[0];
}
