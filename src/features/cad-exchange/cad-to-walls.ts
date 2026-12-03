// CAD to Walls (after Chief Architect's tool of the same name): turns plan
// linework into wall centre lines.
//
// "pairs" mode finds parallel line pairs at a wall-like spacing (the two
// faces of a wall, drawn double-line) and puts a wall of that thickness on
// the line midway between them, over the stretch where both faces overlap.
// "centerlines" mode treats every line as a wall centre line. Both then
// extend wall ends into corners and T-junctions, close the small gaps that
// junctions leave in double-line drawings (and optionally door/window gaps),
// and join endpoints closer than the join tolerance. Pure; units are inches.

import type { Vec2 } from '../../core/geometry';

export interface Seg {
  a: Vec2;
  b: Vec2;
}

export interface WallLine {
  a: Vec2;
  b: Vec2;
  thickness: number;
}

export interface CadToWallsOptions {
  mode: 'pairs' | 'centerlines';
  /** Thickness of walls made from centre lines. */
  thickness: number;
  /** Face spacing accepted as a wall in pairs mode. */
  minThickness: number;
  maxThickness: number;
  /** Endpoints closer than this are joined (default 1"). */
  joinTolerance: number;
  /** Shortest wall created (default 6"). */
  minLength: number;
  /** Close gaps up to this long between collinear walls of the same thickness (door/window openings); 0 = off. */
  bridgeGaps: number;
}

export const DEFAULT_CAD_TO_WALLS: CadToWallsOptions = {
  mode: 'pairs',
  thickness: 6,
  minThickness: 2,
  maxThickness: 16,
  joinTolerance: 1,
  minLength: 6,
  bridgeGaps: 0,
};

const ANGLE_TOL = (1 * Math.PI) / 180;
const COLLINEAR_OFFSET = 0.1;

interface Line {
  a: Vec2;
  b: Vec2;
  /** Unit direction (angle in [-tol, π - tol)). */
  u: Vec2;
  /** Left normal. */
  n: Vec2;
  theta: number;
  /** Offset of the line along n. */
  c: number;
  /** Projections of a and b along u (s0 < s1). */
  s0: number;
  s1: number;
}

function line(a: Vec2, b: Vec2): Line | null {
  let dx = b.x - a.x;
  let dy = b.y - a.y;
  const L = Math.hypot(dx, dy);
  if (L < 1e-6) return null;
  let theta = Math.atan2(dy, dx);
  if (theta < 0) theta += Math.PI;
  if (theta >= Math.PI - ANGLE_TOL) theta -= Math.PI;
  let p = a;
  let q = b;
  // Orient every line along its normalized angle so projections are comparable.
  if (Math.cos(theta) * dx + Math.sin(theta) * dy < 0) {
    p = b;
    q = a;
    dx = -dx;
    dy = -dy;
  }
  const u = { x: dx / L, y: dy / L };
  const n = { x: -u.y, y: u.x };
  return { a: p, b: q, u, n, theta, c: n.x * p.x + n.y * p.y, s0: u.x * p.x + u.y * p.y, s1: u.x * q.x + u.y * q.y };
}

const at = (l: Line, s: number): Vec2 => {
  const t = s - l.s0;
  return { x: l.a.x + l.u.x * t, y: l.a.y + l.u.y * t };
};

/** Merge collinear segments that overlap or nearly touch (gap <= tol) into single lines. */
export function mergeCollinear(segs: Seg[], tol: number): Seg[] {
  const lines = segs.map((s) => line(s.a, s.b)).filter((l): l is Line => !!l);
  lines.sort((p, q) => p.theta - q.theta);
  const out: Seg[] = [];
  let i = 0;
  while (i < lines.length) {
    // An angle group: consecutive lines within the tolerance.
    let j = i + 1;
    while (j < lines.length && lines[j].theta - lines[j - 1].theta < ANGLE_TOL / 4) j++;
    const group = lines.slice(i, j);
    const ref = group[0];
    // Offsets along a common normal.
    const items = group.map((l) => ({ l, c: ref.n.x * l.a.x + ref.n.y * l.a.y, s0: ref.u.x * l.a.x + ref.u.y * l.a.y, s1: ref.u.x * l.b.x + ref.u.y * l.b.y }));
    items.sort((p, q) => p.c - q.c);
    let k = 0;
    while (k < items.length) {
      let m = k + 1;
      while (m < items.length && items[m].c - items[m - 1].c < COLLINEAR_OFFSET) m++;
      const run = items.slice(k, m).sort((p, q) => p.s0 - q.s0);
      const cAvg = run.reduce((s, r) => s + r.c, 0) / run.length;
      let cur0 = run[0].s0;
      let cur1 = run[0].s1;
      const flush = (): void => {
        out.push({
          a: { x: ref.u.x * cur0 + ref.n.x * cAvg, y: ref.u.y * cur0 + ref.n.y * cAvg },
          b: { x: ref.u.x * cur1 + ref.n.x * cAvg, y: ref.u.y * cur1 + ref.n.y * cAvg },
        });
      };
      for (let r = 1; r < run.length; r++) {
        if (run[r].s0 <= cur1 + tol) cur1 = Math.max(cur1, run[r].s1);
        else {
          flush();
          cur0 = run[r].s0;
          cur1 = run[r].s1;
        }
      }
      flush();
      k = m;
    }
    i = j;
  }
  return out;
}

/** Subtract intervals from [a, b]; returns the remaining pieces. */
function subtract(a: number, b: number, used: [number, number][]): [number, number][] {
  let pieces: [number, number][] = [[a, b]];
  for (const [u0, u1] of used) {
    const next: [number, number][] = [];
    for (const [p0, p1] of pieces) {
      if (u1 <= p0 || u0 >= p1) next.push([p0, p1]);
      else {
        if (u0 > p0) next.push([p0, u0]);
        if (u1 < p1) next.push([u1, p1]);
      }
    }
    pieces = next;
  }
  return pieces;
}

const round16 = (n: number): number => Math.round(n * 16) / 16;
const rp = (p: Vec2): Vec2 => ({ x: round16(p.x), y: round16(p.y) });
const dist = (a: Vec2, b: Vec2): number => Math.hypot(a.x - b.x, a.y - b.y);

/** Wall centre lines from face-line pairs. */
function pairWalls(segs: Seg[], o: CadToWallsOptions): WallLine[] {
  const lines = segs
    .map((s) => line(s.a, s.b))
    .filter((l): l is Line => !!l && l.s1 - l.s0 >= Math.min(o.minLength, o.minThickness));
  lines.sort((p, q) => p.theta - q.theta || p.c - q.c);
  interface Cand {
    i: number;
    j: number;
    d: number;
    s0: number;
    s1: number;
  }
  const cands: Cand[] = [];
  for (let i = 0; i < lines.length; i++) {
    const A = lines[i];
    for (let j = i + 1; j < lines.length && lines[j].theta - A.theta <= ANGLE_TOL; j++) {
      const B = lines[j];
      if (B.theta === A.theta && B.c - A.c > o.maxThickness + 0.5) continue;
      // Signed distances of B's ends from A's line: both must agree (parallel).
      const da = A.n.x * B.a.x + A.n.y * B.a.y - A.c;
      const db = A.n.x * B.b.x + A.n.y * B.b.y - A.c;
      if (Math.abs(da - db) > 0.5) continue;
      const d = Math.abs((da + db) / 2);
      if (d < o.minThickness - 0.01 || d > o.maxThickness + 0.01) continue;
      const bs0 = A.u.x * B.a.x + A.u.y * B.a.y;
      const bs1 = A.u.x * B.b.x + A.u.y * B.b.y;
      const s0 = Math.max(A.s0, Math.min(bs0, bs1));
      const s1 = Math.min(A.s1, Math.max(bs0, bs1));
      if (s1 - s0 < Math.max(o.minLength, d)) continue;
      cands.push({ i, j, d, s0, s1 });
    }
  }
  // Nearest faces first: a face belongs to the closest parallel face.
  cands.sort((p, q) => p.d - q.d || q.s1 - q.s0 - (p.s1 - p.s0));
  // Each used[k] holds intervals projected onto line k's own direction vector u.
  const used: [number, number][][] = lines.map(() => []);
  const projSpan = (from: Line, to: Line, s0: number, s1: number): [number, number] => {
    const p0 = at(from, s0);
    const p1 = at(from, s1);
    const t0 = to.u.x * p0.x + to.u.y * p0.y;
    const t1 = to.u.x * p1.x + to.u.y * p1.y;
    return t0 <= t1 ? [t0, t1] : [t1, t0];
  };
  const walls: WallLine[] = [];
  for (const c of cands) {
    const A = lines[c.i];
    const B = lines[c.j];
    const usedBInA = used[c.j].map(([u0, u1]) => projSpan(B, A, u0, u1));
    const free = subtract(c.s0, c.s1, [...used[c.i], ...usedBInA]);
    for (const [f0, f1] of free) {
      if (f1 - f0 < Math.max(o.minLength, c.d)) continue;
      const mid = (s: number): Vec2 => {
        const pa = at(A, s);
        // The point on B's line opposite pa.
        const t = A.n.x * (B.a.x - pa.x) + A.n.y * (B.a.y - pa.y);
        return { x: pa.x + A.n.x * (t / 2), y: pa.y + A.n.y * (t / 2) };
      };
      walls.push({ a: mid(f0), b: mid(f1), thickness: round16(c.d) });
      used[c.i].push([f0, f1]);
      used[c.j].push(projSpan(A, B, f0, f1));
    }
  }
  return walls;
}

/** Intersection of two infinite lines (p + t*u, q + s*v), or null when parallel. */
function cross(p: Vec2, u: Vec2, q: Vec2, v: Vec2): Vec2 | null {
  const den = u.x * v.y - u.y * v.x;
  if (Math.abs(den) < 0.2) return null; // under ~11.5°: treat as parallel
  const t = ((q.x - p.x) * v.y - (q.y - p.y) * v.x) / den;
  return { x: p.x + u.x * t, y: p.y + u.y * t };
}

/**
 * Extend (or trim) wall ends to meet nearby walls: an end stops on another
 * wall's centre line when that line passes within `reach(other)` of it and
 * the meeting point is on (or within `reach(this)` of) the other wall.
 */
function extendEnds(walls: WallLine[], reach: (w: WallLine) => number, tol: number): void {
  const updates: { w: WallLine; end: 'a' | 'b'; p: Vec2 }[] = [];
  for (const A of walls) {
    const L = dist(A.a, A.b);
    if (L < 1e-6) continue;
    const ua = { x: (A.b.x - A.a.x) / L, y: (A.b.y - A.a.y) / L };
    for (const end of ['a', 'b'] as const) {
      const E = A[end];
      const out = end === 'b' ? ua : { x: -ua.x, y: -ua.y };
      let best: Vec2 | null = null;
      let bestT = Infinity;
      for (const B of walls) {
        if (B === A) continue;
        const LB = dist(B.a, B.b);
        if (LB < 1e-6) continue;
        const ub = { x: (B.b.x - B.a.x) / LB, y: (B.b.y - B.a.y) / LB };
        const X = cross(E, out, B.a, ub);
        if (!X) continue;
        const t = (X.x - E.x) * out.x + (X.y - E.y) * out.y;
        const r = reach(B) + tol;
        if (t > r || t < -r) continue;
        // Along B, X must be on it or just past one of its ends.
        const sB = (X.x - B.a.x) * ub.x + (X.y - B.a.y) * ub.y;
        const rA = reach(A) + tol;
        if (sB < -rA || sB > LB + rA) continue;
        // Never shorten a wall to less than half its length.
        if (t < 0 && -t > L / 2) continue;
        if (Math.abs(t) < Math.abs(bestT)) {
          bestT = t;
          best = X;
        }
      }
      if (best && Math.abs(bestT) > 1e-6) updates.push({ w: A, end, p: best });
    }
  }
  for (const u of updates) u.w[u.end] = { ...u.p };
}

/** Snap endpoints closer than tol to a common point. */
function joinEnds(walls: WallLine[], tol: number): void {
  const ends: { w: WallLine; end: 'a' | 'b' }[] = [];
  for (const w of walls) ends.push({ w, end: 'a' }, { w, end: 'b' });
  const parent = ends.map((_, i) => i);
  const find = (i: number): number => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  const order = ends.map((_, i) => i).sort((p, q) => ends[p].w[ends[p].end].x - ends[q].w[ends[q].end].x);
  for (let oi = 0; oi < order.length; oi++) {
    const i = order[oi];
    const pi = ends[i].w[ends[i].end];
    for (let oj = oi + 1; oj < order.length; oj++) {
      const j = order[oj];
      const pj = ends[j].w[ends[j].end];
      if (pj.x - pi.x > tol) break;
      if (ends[i].w !== ends[j].w && dist(pi, pj) <= tol) parent[find(i)] = find(j);
    }
  }
  const groups = new Map<number, number[]>();
  ends.forEach((_, i) => {
    const r = find(i);
    const g = groups.get(r) ?? [];
    g.push(i);
    groups.set(r, g);
  });
  for (const g of groups.values()) {
    if (g.length < 2) continue;
    let x = 0;
    let y = 0;
    for (const i of g) {
      const p = ends[i].w[ends[i].end];
      x += p.x;
      y += p.y;
    }
    const p = { x: x / g.length, y: y / g.length };
    for (const i of g) ends[i].w[ends[i].end] = { ...p };
  }
}

/**
 * Merge collinear walls of (nearly) the same thickness whose ends are at most
 * `gap` apart, and drop thinner walls lying inside a bridged gap.
 */
function bridge(walls: WallLine[], gap: number): WallLine[] {
  const items = walls.map((w) => ({ w, l: line(w.a, w.b) })).filter((x): x is { w: WallLine; l: Line } => !!x.l);
  items.sort((p, q) => p.l.theta - q.l.theta);
  const out: WallLine[] = [];
  const gaps: { l: Line; c: number; s0: number; s1: number; thickness: number }[] = [];
  let i = 0;
  while (i < items.length) {
    // Same direction...
    let j = i + 1;
    while (j < items.length && items[j].l.theta - items[j - 1].l.theta < ANGLE_TOL / 2) j++;
    const ref = items[i].l;
    const group = items.slice(i, j).map((x) => ({
      ...x,
      c: ref.n.x * (x.w.a.x + x.w.b.x) * 0.5 + ref.n.y * (x.w.a.y + x.w.b.y) * 0.5,
      s0: Math.min(ref.u.x * x.w.a.x + ref.u.y * x.w.a.y, ref.u.x * x.w.b.x + ref.u.y * x.w.b.y),
      s1: Math.max(ref.u.x * x.w.a.x + ref.u.y * x.w.a.y, ref.u.x * x.w.b.x + ref.u.y * x.w.b.y),
    }));
    group.sort((p, q) => p.c - q.c);
    // ...same line and thickness...
    let k = 0;
    while (k < group.length) {
      let m = k + 1;
      while (m < group.length && group[m].c - group[m - 1].c < 0.5) m++;
      const run = group.slice(k, m);
      const byThickness = new Map<number, typeof run>();
      for (const r of run) {
        const key = Math.round(r.w.thickness * 4);
        byThickness.set(key, [...(byThickness.get(key) ?? []), r]);
      }
      for (const set of byThickness.values()) {
        // ...merged along the line when the gap between them is small enough.
        set.sort((p, q) => p.s0 - q.s0);
        const c = set.reduce((s, r) => s + r.c, 0) / set.length;
        const thickness = set[0].w.thickness;
        const pt = (s: number): Vec2 => ({ x: ref.u.x * s + ref.n.x * c, y: ref.u.y * s + ref.n.y * c });
        let s0 = set[0].s0;
        let s1 = set[0].s1;
        let pieces = 1;
        const flush = (): void => {
          out.push(pieces > 1 ? { a: pt(s0), b: pt(s1), thickness } : set.find((r) => r.s0 === s0 && r.s1 === s1)?.w ?? { a: pt(s0), b: pt(s1), thickness });
        };
        for (let r = 1; r < set.length; r++) {
          if (set[r].s0 - s1 <= gap) {
            if (set[r].s0 > s1) gaps.push({ l: ref, c, s0: s1, s1: set[r].s0, thickness });
            s1 = Math.max(s1, set[r].s1);
            pieces++;
          } else {
            flush();
            s0 = set[r].s0;
            s1 = set[r].s1;
            pieces = 1;
          }
        }
        flush();
      }
      k = m;
    }
    i = j;
  }
  if (!gaps.length) return out;
  // Thinner walls sitting inside a bridged gap (e.g. window sill lines) go.
  return out.filter((w) => {
    const lw = line(w.a, w.b);
    if (!lw) return false;
    return !gaps.some((g) => {
      if (w.thickness >= g.thickness || Math.abs(lw.theta - g.l.theta) > ANGLE_TOL) return false;
      const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
      if (Math.abs(g.l.n.x * mid.x + g.l.n.y * mid.y - g.c) > g.thickness / 2) return false;
      const w0 = g.l.u.x * w.a.x + g.l.u.y * w.a.y;
      const w1 = g.l.u.x * w.b.x + g.l.u.y * w.b.y;
      return Math.min(w0, w1) >= g.s0 - 1 && Math.max(w0, w1) <= g.s1 + 1;
    });
  });
}

/** Convert linework (plan inches) to wall centre lines with thicknesses. */
export function cadToWalls(input: Seg[], options: Partial<CadToWallsOptions> = {}): WallLine[] {
  const o = { ...DEFAULT_CAD_TO_WALLS, ...options };
  const segs = mergeCollinear(
    input.filter((s) => dist(s.a, s.b) >= 0.25),
    o.joinTolerance,
  );
  let walls: WallLine[];
  let reach: (w: WallLine) => number;
  if (o.mode === 'centerlines') {
    walls = segs.filter((s) => dist(s.a, s.b) >= o.minLength).map((s) => ({ a: { ...s.a }, b: { ...s.b }, thickness: o.thickness }));
    reach = () => 0;
  } else {
    walls = pairWalls(segs, o);
    reach = (w) => w.thickness / 2;
    // Junctions leave gaps in a face line as wide as the meeting wall.
    walls = bridge(walls, o.maxThickness + o.joinTolerance);
  }
  extendEnds(walls, reach, o.joinTolerance);
  joinEnds(walls, o.joinTolerance);
  if (o.bridgeGaps > 0) walls = bridge(walls, o.bridgeGaps);
  return walls
    .map((w) => ({ a: rp(w.a), b: rp(w.b), thickness: w.thickness }))
    .filter((w) => dist(w.a, w.b) >= Math.min(o.minLength, 1));
}
