// Stairwells: the opening cut in the floor above a stair wherever the
// headroom over the nosing line would be less than the plan's headroom
// (80"), and the guard railings around that opening on the upper floor,
// except along the stair's arrival edge and where walls already enclose it.
// Openings of stairs that share a rotation (or differ by 90°) are merged so
// connected flights and landings get one opening. Pure: works on PlanData.

import { add, cross, dist, dot, norm, polygonArea, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, PlanData } from '../../core/model';
import { spiralWellHalf, toPlan, type StairLayout } from './layout';
import { stairInfo, stairsOn } from './heights';
import { stairDefaults } from './model';

export interface Rect {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface GuardRun {
  a: Vec2;
  b: Vec2;
  /** Unit normal pointing away from the opening (onto the floor). */
  out: Vec2;
  /** Stair whose railing settings the guard uses. */
  stairId: string;
}

export interface Stairwell {
  /** Openings (plan polygons) cut from the upper floor and the ceiling below, inset a hair so they never touch walls. */
  holes: Vec2[][];
  /** The openings' true outlines. */
  outlines: Vec2[][];
  guards: GuardRun[];
}

const EMPTY: Stairwell = { holes: [], outlines: [], guards: [] };
const EPS = 1e-6;

// ---------------------------------------------------------------------------
// Open parts of one stair (local coordinates)

export interface OpenParts {
  /** Axis-aligned rectangles in the stair's local frame. */
  rects: Rect[];
  /** Other polygons (curved stairs), local. */
  polys: Vec2[][];
}

function rectOf(pts: Vec2[]): Rect {
  return {
    x0: Math.min(...pts.map((p) => p.x)),
    y0: Math.min(...pts.map((p) => p.y)),
    x1: Math.max(...pts.map((p) => p.x)),
    y1: Math.max(...pts.map((p) => p.y)),
  };
}

const area = (r: Rect): number => Math.max(0, r.x1 - r.x0) * Math.max(0, r.y1 - r.y0);

/**
 * The parts of a stair (local frame) above which the floor must be open:
 * where the nosing line (or a landing) is higher than `threshold` (relative
 * to the stair's base), i.e. where headroom to the floor above runs short.
 */
export function openParts(L: StairLayout, threshold: number): OpenParts {
  const rects: Rect[] = [];
  const polys: Vec2[][] = [];
  if (L.arc) {
    const { r1 } = L.arc;
    if (L.type === 'spiral') {
      const S = spiralWellHalf(r1);
      if (L.rise > threshold) rects.push({ x0: -S, y0: -S, x1: S, y1: S });
      return { rects, polys };
    }
    const { r0, a0, da, sign, m } = L.arc;
    let first = -1;
    for (let i = 0; i < m; i++) {
      if ((i + 1) * L.rH > threshold) {
        first = i;
        break;
      }
    }
    if (first < 0) return { rects, polys };
    const at = (phi: number, r: number): Vec2 => ({ x: r * Math.cos(a0 + sign * phi), y: r * Math.sin(a0 + sign * phi) });
    const p0 = first * da;
    const p1 = m * da;
    const steps = Math.max(2, Math.ceil((p1 - p0) / ((5 * Math.PI) / 180)));
    const poly: Vec2[] = [];
    for (let k = 0; k <= steps; k++) poly.push(at(p0 + ((p1 - p0) * k) / steps, r1));
    for (let k = steps; k >= 0; k--) poly.push(at(p0 + ((p1 - p0) * k) / steps, r0));
    polys.push(poly);
    return { rects, polys };
  }
  const flightRanges: { piece: number; r: Rect }[] = [];
  L.pieces.forEach((p, i) => {
    if (p.kind === 'poly') {
      const top = (p.j + 1) * L.rH;
      if (top > threshold) rects.push(rectOf(p.poly));
      return;
    }
    if (p.len <= EPS) return;
    let u0: number;
    if (p.ramp) u0 = L.rise > 0 ? (threshold * p.len) / L.rise : 0;
    else u0 = p.t * (threshold / L.rH - p.j0 - 1);
    if (u0 >= p.len) return;
    u0 = Math.max(0, u0);
    const r = rectOf([add(p.a, scale(p.dir, u0)), add(add(p.a, scale(p.dir, p.len)), scale(p.across, p.width))]);
    rects.push(r);
    flightRanges.push({ piece: i, r });
  });
  // U stairs: open the gap between the flights where both are open.
  if (L.type === 'u' && flightRanges.length === 2) {
    const [a, b] = flightRanges.map((f) => f.r);
    const y0 = Math.max(a.y0, b.y0);
    const y1 = Math.min(a.y1, b.y1);
    const gx0 = a.x1 <= b.x0 + EPS ? a.x1 : b.x1;
    const gx1 = a.x1 <= b.x0 + EPS ? b.x0 : a.x0;
    if (y1 - y0 > EPS && gx1 - gx0 > EPS) rects.push({ x0: gx0, y0, x1: gx1, y1 });
  }
  return { rects: rects.filter((r) => area(r) > 1), polys };
}

// ---------------------------------------------------------------------------
// Rectangle union

/** Outlines of the union of axis-aligned rectangles (outer loops, positive area in x/y). */
export function unionRects(rects: Rect[]): Vec2[][] {
  const rs = rects.filter((r) => r.x1 - r.x0 > EPS && r.y1 - r.y0 > EPS);
  if (!rs.length) return [];
  const uniq = (vals: number[]): number[] => {
    const s = [...vals].sort((a, b) => a - b);
    const out: number[] = [];
    for (const x of s) if (!out.length || x - out[out.length - 1] > 1e-4) out.push(x);
    return out;
  };
  const xs = uniq(rs.flatMap((r) => [r.x0, r.x1]));
  const ys = uniq(rs.flatMap((r) => [r.y0, r.y1]));
  const nx = xs.length - 1;
  const ny = ys.length - 1;
  const covered = (i: number, j: number): boolean => {
    if (i < 0 || j < 0 || i >= nx || j >= ny) return false;
    const cx = (xs[i] + xs[i + 1]) / 2;
    const cy = (ys[j] + ys[j + 1]) / 2;
    return rs.some((r) => cx > r.x0 && cx < r.x1 && cy > r.y0 && cy < r.y1);
  };
  const cov: boolean[][] = [];
  for (let i = 0; i < nx; i++) {
    cov.push([]);
    for (let j = 0; j < ny; j++) cov[i].push(covered(i, j));
  }
  const at = (i: number, j: number): boolean => i >= 0 && j >= 0 && i < nx && j < ny && cov[i][j];
  type Edge = { a: [number, number]; b: [number, number]; used: boolean };
  const edges: Edge[] = [];
  for (let i = 0; i < nx; i++) {
    for (let j = 0; j < ny; j++) {
      if (!cov[i][j]) continue;
      if (!at(i, j - 1)) edges.push({ a: [i, j], b: [i + 1, j], used: false });
      if (!at(i + 1, j)) edges.push({ a: [i + 1, j], b: [i + 1, j + 1], used: false });
      if (!at(i, j + 1)) edges.push({ a: [i + 1, j + 1], b: [i, j + 1], used: false });
      if (!at(i - 1, j)) edges.push({ a: [i, j + 1], b: [i, j], used: false });
    }
  }
  const key = (p: [number, number]): string => `${p[0]},${p[1]}`;
  const from = new Map<string, Edge[]>();
  for (const e of edges) {
    const k = key(e.a);
    const list = from.get(k);
    if (list) list.push(e);
    else from.set(k, [e]);
  }
  const loops: Vec2[][] = [];
  for (const start of edges) {
    if (start.used) continue;
    const pts: [number, number][] = [];
    let e: Edge | undefined = start;
    let guard = 0;
    while (e && !e.used && guard++ < edges.length + 4) {
      e.used = true;
      pts.push(e.a);
      const cur: Edge = e;
      const next: Edge[] = (from.get(key(cur.b)) ?? []).filter((x) => !x.used);
      if (next.length <= 1) e = next[0];
      else {
        // At a pinch, take the sharpest left turn so loops stay simple.
        const dx = cur.b[0] - cur.a[0];
        const dy = cur.b[1] - cur.a[1];
        e = next.sort((p, q) => {
          const tp = dx * (p.b[1] - p.a[1]) - dy * (p.b[0] - p.a[0]);
          const tq = dx * (q.b[1] - q.a[1]) - dy * (q.b[0] - q.a[0]);
          return tq - tp;
        })[0];
      }
    }
    const poly = simplify(pts.map(([i, j]) => ({ x: xs[i], y: ys[j] })));
    if (poly.length >= 3 && polygonArea(poly) > 1) loops.push(poly);
  }
  return loops;
}

/** Drop repeated and collinear vertices. */
export function simplify(poly: Vec2[]): Vec2[] {
  let pts = poly.filter((p, i) => dist(p, poly[(i + poly.length - 1) % poly.length]) > 1e-6);
  let changed = true;
  while (changed && pts.length > 3) {
    changed = false;
    for (let i = 0; i < pts.length; i++) {
      const a = pts[(i + pts.length - 1) % pts.length];
      const b = pts[i];
      const c = pts[(i + 1) % pts.length];
      if (Math.abs(cross(sub(b, a), sub(c, b))) < 1e-6 * Math.max(1, dist(a, b) * dist(b, c))) {
        pts = pts.filter((_, k) => k !== i);
        changed = true;
        break;
      }
    }
  }
  return pts;
}

/** Offset a simple polygon's edges by d (negative = inward). */
export function offsetPolygon(poly: Vec2[], d: number): Vec2[] {
  const ccw = polygonArea(poly) > 0;
  const n = poly.length;
  const out: Vec2[] = [];
  const shifted = (i: number): { p: Vec2; dir: Vec2 } => {
    const p = poly[i];
    const q = poly[(i + 1) % n];
    const dir = norm(sub(q, p));
    // Outward normal: right of the edge for a CCW polygon.
    const outN = ccw ? { x: dir.y, y: -dir.x } : { x: -dir.y, y: dir.x };
    return { p: add(p, scale(outN, d)), dir };
  };
  for (let i = 0; i < n; i++) {
    const e0 = shifted((i + n - 1) % n);
    const e1 = shifted(i);
    const den = cross(e0.dir, e1.dir);
    if (Math.abs(den) < 1e-9) {
      out.push(e1.p);
      continue;
    }
    const t = cross(sub(e1.p, e0.p), e1.dir) / den;
    out.push(add(e0.p, scale(e0.dir, t)));
  }
  return out;
}

/** Parts of segment a-b (as [s0, s1] distances from a) left after removing `cuts`. */
export function subtractIntervals(len: number, cuts: [number, number][]): [number, number][] {
  let parts: [number, number][] = [[0, len]];
  for (const [c0, c1] of cuts) {
    const lo = Math.min(c0, c1);
    const hi = Math.max(c0, c1);
    parts = parts.flatMap(([s, e]): [number, number][] => {
      if (hi <= s || lo >= e) return [[s, e]];
      const out: [number, number][] = [];
      if (lo > s) out.push([s, lo]);
      if (hi < e) out.push([hi, e]);
      return out;
    });
  }
  return parts;
}

/** The interval of segment (a, u, len) covered by a collinear segment p-q within tol of its line. */
function collinearCover(a: Vec2, u: Vec2, p: Vec2, q: Vec2, tol: number, pad: number): [number, number] | null {
  const n = { x: -u.y, y: u.x };
  if (Math.abs(dot(sub(p, a), n)) > tol || Math.abs(dot(sub(q, a), n)) > tol) return null;
  const s0 = dot(sub(p, a), u);
  const s1 = dot(sub(q, a), u);
  return [Math.min(s0, s1) - pad, Math.max(s0, s1) + pad];
}

// ---------------------------------------------------------------------------
// Stairwell of a level

/**
 * The stairwell openings in `upper`'s floor (from stairs on the level below)
 * and the guard railings around them.
 */
export function stairwellFor(d: PlanData, upper: Level, rooms?: Vec2[][]): Stairwell {
  const i = d.levels.findIndex((l) => l.id === upper.id);
  if (i <= 0) return EMPTY;
  const lower = d.levels[i - 1];
  const def = stairDefaults(d);
  const groups = new Map<number, { angle: number; rects: Rect[]; ids: string[] }>();
  const curved: { poly: Vec2[]; id: string }[] = [];
  const arrivals: { a: Vec2; b: Vec2; id: string }[] = [];
  for (const s of stairsOn(d, lower.id)) {
    if (s.autoStairwell === false) continue;
    const info = stairInfo(d, s);
    const underside = upper.elevation - upper.floorThickness - info.h.base;
    const parts = openParts(info.L, underside - def.headroom);
    if (!parts.rects.length && !parts.polys.length) continue;
    const q = (((s.rotation % (Math.PI / 2)) + Math.PI / 2) % (Math.PI / 2));
    const angle = q > Math.PI / 2 - 1e-4 ? 0 : q;
    const k = Math.round(angle * 1e4);
    let g = groups.get(k);
    if (!g) groups.set(k, (g = { angle, rects: [], ids: [] }));
    const c = Math.cos(-angle);
    const sn = Math.sin(-angle);
    const toGroup = (p: Vec2): Vec2 => ({ x: p.x * c - p.y * sn, y: p.x * sn + p.y * c });
    for (const r of parts.rects) {
      const pts = [
        { x: r.x0, y: r.y0 },
        { x: r.x1, y: r.y1 },
      ].map((p) => toGroup(toPlan(info.f, p)));
      g.rects.push(rectOf(pts));
      g.ids.push(s.id);
    }
    for (const poly of parts.polys) curved.push({ poly: poly.map((p) => toPlan(info.f, p)), id: s.id });
    if (info.h.reachesAbove) for (const [a, b] of info.L.exits ?? [info.L.top]) arrivals.push({ a: toPlan(info.f, a), b: toPlan(info.f, b), id: s.id });
  }
  const outlines: { poly: Vec2[]; id: string }[] = [];
  for (const g of groups.values()) {
    const c = Math.cos(g.angle);
    const sn = Math.sin(g.angle);
    const back = (p: Vec2): Vec2 => ({ x: p.x * c - p.y * sn, y: p.x * sn + p.y * c });
    for (const loop of unionRects(g.rects)) {
      const poly = loop.map(back);
      // The stair whose rectangle holds the loop supplies the railing style.
      const id = g.ids[0];
      outlines.push({ poly, id });
    }
  }
  outlines.push(...curved);
  if (!outlines.length) return EMPTY;
  const walls = d.walls.filter((w) => w.levelId === upper.id);
  const guards: GuardRun[] = [];
  for (const o of outlines) {
    const poly = polygonArea(o.poly) > 0 ? o.poly : [...o.poly].reverse();
    // No floor above (no room there): nothing to guard.
    if (rooms && !rooms.some((r) => poly.some((p) => pointInPolygon(p, r)) || pointInPolygon(interiorPoint(poly), r))) continue;
    for (let e = 0; e < poly.length; e++) {
      const a = poly[e];
      const b = poly[(e + 1) % poly.length];
      const len = dist(a, b);
      if (len < 1) continue;
      const u = scale(sub(b, a), 1 / len);
      const out = { x: u.y, y: -u.x };
      const cuts: [number, number][] = [];
      for (const ar of arrivals) {
        const c = collinearCover(a, u, ar.a, ar.b, 1, 0.5);
        if (c) cuts.push(c);
      }
      for (const w of walls) {
        // Thin invisible dividers don't protect an opening; walls and railings do.
        if (w.thickness < 2.5) continue;
        const wu = norm(sub(w.b, w.a));
        if (Math.abs(cross(wu, u)) > 0.02) continue;
        const c = collinearCover(a, u, w.a, w.b, w.thickness / 2 + 2, w.thickness / 2);
        if (c) cuts.push(c);
      }
      for (const [s0, s1] of subtractIntervals(len, cuts)) {
        if (s1 - s0 < 2) continue;
        guards.push({ a: add(a, scale(u, s0)), b: add(a, scale(u, s1)), out, stairId: o.id });
      }
    }
  }
  return {
    holes: outlines.map((o) => offsetPolygon(polygonArea(o.poly) > 0 ? o.poly : [...o.poly].reverse(), -0.25)),
    outlines: outlines.map((o) => o.poly),
    guards,
  };
}

/** A point inside a polygon (centroid of a triangle at a convex vertex, falling back to the vertex average). */
function interiorPoint(poly: Vec2[]): Vec2 {
  const c = { x: poly.reduce((s, p) => s + p.x, 0) / poly.length, y: poly.reduce((s, p) => s + p.y, 0) / poly.length };
  if (pointInPolygon(c, poly)) return c;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[(i + poly.length - 1) % poly.length];
    const b = poly[i];
    const q = poly[(i + 1) % poly.length];
    const t = { x: (a.x + b.x + q.x) / 3, y: (a.y + b.y + q.y) / 3 };
    if (pointInPolygon(t, poly)) return t;
  }
  return c;
}
