// Triangulating a plan region (an outer polygon minus holes) on a regular
// grid, for draped surfaces: the terrain (perimeter minus the buildings) and
// paving. Cells away from the boundary become two triangles sharing the grid
// nodes; cells crossed by a boundary edge are split exactly along the edge
// lines into convex pieces, and only the pieces inside the region are kept.
// Pure (no three.js): returns flat arrays in world coordinates (X = plan x,
// Y = height, Z = plan y) with triangles facing up.

import { pointInPolygon, type Vec2 } from '../../core/geometry';
import type { GridSpec } from './terrain-math';

export interface RegionMesh {
  positions: number[];
  indices: number[];
}

const cross2 = (ax: number, ay: number, bx: number, by: number): number => ax * by - ay * bx;

function segmentHitsRect(a: Vec2, b: Vec2, x0: number, y0: number, x1: number, y1: number): boolean {
  // Liang–Barsky clip of the segment against the rectangle.
  let t0 = 0;
  let t1 = 1;
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const clip = (p: number, q: number): boolean => {
    if (Math.abs(p) < 1e-12) return q >= 0;
    const r = q / p;
    if (p < 0) {
      if (r > t1) return false;
      if (r > t0) t0 = r;
    } else {
      if (r < t0) return false;
      if (r < t1) t1 = r;
    }
    return true;
  };
  return clip(-dx, a.x - x0) && clip(dx, x1 - a.x) && clip(-dy, a.y - y0) && clip(dy, y1 - a.y) && t0 <= t1;
}

/** Split a convex polygon by the line through `a` with normal `n`. */
function splitConvex(poly: Vec2[], a: Vec2, n: Vec2): Vec2[][] {
  const side = poly.map((p) => (p.x - a.x) * n.x + (p.y - a.y) * n.y);
  const tol = 1e-7;
  if (side.every((s) => s >= -tol) || side.every((s) => s <= tol)) return [poly];
  const pos: Vec2[] = [];
  const neg: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const sp = side[i];
    const sq = side[(i + 1) % poly.length];
    if (sp >= -tol) pos.push(p);
    if (sp <= tol) neg.push(p);
    if ((sp > tol && sq < -tol) || (sp < -tol && sq > tol)) {
      const t = sp / (sp - sq);
      const x = { x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t };
      pos.push(x);
      neg.push(x);
    }
  }
  return [pos, neg].filter((pc) => pc.length >= 3 && Math.abs(area(pc)) > 1e-6);
}

function area(poly: Vec2[]): number {
  let s = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    s += p.x * q.y - q.x * p.y;
  }
  return s / 2;
}

function centroid(poly: Vec2[]): Vec2 {
  let x = 0;
  let y = 0;
  for (const p of poly) {
    x += p.x;
    y += p.y;
  }
  return { x: x / poly.length, y: y / poly.length };
}

/**
 * Mesh the region inside `outer` and outside every hole over grid `spec`.
 * `height(x, y)` gives each vertex height; `nodeHeight(i, j)` (optional)
 * gives exact grid-node heights. With `clip`, only the part inside that
 * polygon is kept (paving cut at the terrain perimeter).
 */
export function meshRegion(
  outer: Vec2[],
  holes: Vec2[][],
  spec: GridSpec,
  height: (x: number, y: number) => number,
  nodeHeight?: (i: number, j: number) => number,
  clip?: Vec2[],
): RegionMesh {
  const positions: number[] = [];
  const indices: number[] = [];
  const W = spec.nx + 1;
  const inside = (p: Vec2): boolean => pointInPolygon(p, outer) && !holes.some((h) => pointInPolygon(p, h)) && (!clip || pointInPolygon(p, clip));
  const rings = [outer, ...holes, ...(clip ? [clip] : [])].filter((r) => r.length >= 3);

  // Boundary edges per cell.
  const cellEdges = new Map<number, [Vec2, Vec2][]>();
  for (const ring of rings) {
    for (let k = 0; k < ring.length; k++) {
      const a = ring[k];
      const b = ring[(k + 1) % ring.length];
      if (Math.hypot(b.x - a.x, b.y - a.y) < 1e-6) continue;
      const i0 = Math.max(0, Math.floor((Math.min(a.x, b.x) - spec.x0) / spec.cell) - 1);
      const i1 = Math.min(spec.nx - 1, Math.floor((Math.max(a.x, b.x) - spec.x0) / spec.cell) + 1);
      const j0 = Math.max(0, Math.floor((Math.min(a.y, b.y) - spec.y0) / spec.cell) - 1);
      const j1 = Math.min(spec.ny - 1, Math.floor((Math.max(a.y, b.y) - spec.y0) / spec.cell) + 1);
      for (let j = j0; j <= j1; j++) {
        for (let i = i0; i <= i1; i++) {
          const x0 = spec.x0 + i * spec.cell;
          const y0 = spec.y0 + j * spec.cell;
          if (!segmentHitsRect(a, b, x0, y0, x0 + spec.cell, y0 + spec.cell)) continue;
          const id = j * spec.nx + i;
          const l = cellEdges.get(id);
          if (l) l.push([a, b]);
          else cellEdges.set(id, [[a, b]]);
        }
      }
    }
  }

  const nodeIndex = new Map<number, number>();
  const pointIndex = new Map<string, number>();
  const vert = (x: number, y: number, h: number): number => {
    positions.push(x, h, y);
    return positions.length / 3 - 1;
  };
  const node = (i: number, j: number): number => {
    const k = j * W + i;
    let idx = nodeIndex.get(k);
    if (idx === undefined) {
      const x = spec.x0 + i * spec.cell;
      const y = spec.y0 + j * spec.cell;
      idx = vert(x, y, nodeHeight ? nodeHeight(i, j) : height(x, y));
      nodeIndex.set(k, idx);
    }
    return idx;
  };
  const point = (p: Vec2): number => {
    const fi = (p.x - spec.x0) / spec.cell;
    const fj = (p.y - spec.y0) / spec.cell;
    const ri = Math.round(fi);
    const rj = Math.round(fj);
    if (Math.abs(fi - ri) < 1e-6 && Math.abs(fj - rj) < 1e-6 && ri >= 0 && rj >= 0 && ri <= spec.nx && rj <= spec.ny) return node(ri, rj);
    const key = `${Math.round(p.x * 1000)},${Math.round(p.y * 1000)}`;
    let idx = pointIndex.get(key);
    if (idx === undefined) {
      idx = vert(p.x, p.y, height(p.x, p.y));
      pointIndex.set(key, idx);
    }
    return idx;
  };
  /** Emit a triangle facing up (+Y): clockwise in plan x/y algebra. */
  const tri = (a: number, b: number, c: number): void => {
    const ax = positions[a * 3];
    const ay = positions[a * 3 + 2];
    const cr = cross2(positions[b * 3] - ax, positions[b * 3 + 2] - ay, positions[c * 3] - ax, positions[c * 3 + 2] - ay);
    if (Math.abs(cr) < 1e-10) return;
    if (cr < 0) indices.push(a, b, c);
    else indices.push(a, c, b);
  };

  for (let j = 0; j < spec.ny; j++) {
    for (let i = 0; i < spec.nx; i++) {
      const x0 = spec.x0 + i * spec.cell;
      const y0 = spec.y0 + j * spec.cell;
      const edges = cellEdges.get(j * spec.nx + i);
      if (!edges) {
        if (!inside({ x: x0 + spec.cell / 2, y: y0 + spec.cell / 2 })) continue;
        const a = node(i, j);
        const b = node(i + 1, j);
        const c = node(i + 1, j + 1);
        const d = node(i, j + 1);
        // Split along the diagonal with the smaller height difference.
        const hac = Math.abs(positions[a * 3 + 1] - positions[c * 3 + 1]);
        const hbd = Math.abs(positions[b * 3 + 1] - positions[d * 3 + 1]);
        if (hac <= hbd) {
          tri(a, b, c);
          tri(a, c, d);
        } else {
          tri(a, b, d);
          tri(b, c, d);
        }
        continue;
      }
      let pieces: Vec2[][] = [
        [
          { x: x0, y: y0 },
          { x: x0 + spec.cell, y: y0 },
          { x: x0 + spec.cell, y: y0 + spec.cell },
          { x: x0, y: y0 + spec.cell },
        ],
      ];
      for (const [a, b] of edges) {
        const n = { x: -(b.y - a.y), y: b.x - a.x };
        const L = Math.hypot(n.x, n.y);
        const nn = { x: n.x / L, y: n.y / L };
        pieces = pieces.flatMap((pc) => splitConvex(pc, a, nn));
        if (pieces.length > 64) break;
      }
      for (const pc of pieces) {
        if (!inside(centroid(pc))) continue;
        const ids = pc.map(point);
        for (let k = 1; k + 1 < ids.length; k++) tri(ids[0], ids[k], ids[k + 1]);
      }
    }
  }
  return { positions, indices };
}

/**
 * Points along a closed ring where it crosses the grid lines (plus its
 * corners), in ring order: the vertices a draped surface's boundary has.
 */
export function ringSamples(ring: Vec2[], spec: GridSpec, maxStep = Infinity): Vec2[] {
  const out: Vec2[] = [];
  for (let k = 0; k < ring.length; k++) {
    const a = ring[k];
    const b = ring[(k + 1) % ring.length];
    const ts: number[] = [0];
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    if (Math.abs(dx) > 1e-9) {
      const g0 = (Math.min(a.x, b.x) - spec.x0) / spec.cell;
      const g1 = (Math.max(a.x, b.x) - spec.x0) / spec.cell;
      for (let g = Math.ceil(g0); g <= Math.floor(g1); g++) {
        const t = (spec.x0 + g * spec.cell - a.x) / dx;
        if (t > 1e-9 && t < 1 - 1e-9) ts.push(t);
      }
    }
    if (Math.abs(dy) > 1e-9) {
      const g0 = (Math.min(a.y, b.y) - spec.y0) / spec.cell;
      const g1 = (Math.max(a.y, b.y) - spec.y0) / spec.cell;
      for (let g = Math.ceil(g0); g <= Math.floor(g1); g++) {
        const t = (spec.y0 + g * spec.cell - a.y) / dy;
        if (t > 1e-9 && t < 1 - 1e-9) ts.push(t);
      }
    }
    const L = Math.hypot(dx, dy);
    if (Number.isFinite(maxStep) && L > maxStep) {
      const n = Math.ceil(L / maxStep);
      for (let s = 1; s < n; s++) ts.push(s / n);
    }
    ts.sort((x, y) => x - y);
    let last = -1;
    for (const t of ts) {
      if (t - last < 1e-7) continue;
      last = t;
      out.push({ x: a.x + dx * t, y: a.y + dy * t });
    }
  }
  return out;
}

/**
 * A vertical band along a closed ring between top(p) and bottom(p), facing
 * away from the region (`regionInside` true for the region side of the ring).
 * Non-indexed triangles (flat shading).
 */
export function ringWall(
  samples: Vec2[],
  top: (p: Vec2) => number,
  bottom: (p: Vec2) => number,
  regionInside: (p: Vec2) => boolean,
  keep?: (mid: Vec2) => boolean,
): number[] {
  const out: number[] = [];
  const n = samples.length;
  for (let k = 0; k < n; k++) {
    const p = samples[k];
    const q = samples[(k + 1) % n];
    const dx = q.x - p.x;
    const dy = q.y - p.y;
    const L = Math.hypot(dx, dy);
    if (L < 1e-6) continue;
    if (keep && !keep({ x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 })) continue;
    // Outward = away from the region: test a point just to one side of the edge's middle.
    let nx = -dy / L;
    let ny = dx / L;
    const mid = { x: (p.x + q.x) / 2 + nx * 0.5, y: (p.y + q.y) / 2 + ny * 0.5 };
    if (regionInside(mid)) {
      nx = -nx;
      ny = -ny;
    }
    const pt = top(p);
    const qt = top(q);
    const pb = Math.min(bottom(p), pt - 0.01);
    const qb = Math.min(bottom(q), qt - 0.01);
    const A = [p.x, pt, p.y];
    const B = [q.x, qt, q.y];
    const C = [q.x, qb, q.y];
    const D = [p.x, pb, p.y];
    // Winding: the face normal (B-A)x(C-A) should point along (nx, 0, ny).
    const e1 = [B[0] - A[0], B[1] - A[1], B[2] - A[2]];
    const e2 = [C[0] - A[0], C[1] - A[1], C[2] - A[2]];
    const cx = e1[1] * e2[2] - e1[2] * e2[1];
    const cz = e1[0] * e2[1] - e1[1] * e2[0];
    const flip = cx * nx + cz * ny < 0;
    if (!flip) out.push(...A, ...B, ...C, ...A, ...C, ...D);
    else out.push(...A, ...C, ...B, ...A, ...D, ...C);
  }
  return out;
}
