// A weighted straight skeleton for roof generation.
//
// Every edge of a polygon (outer loops counter-clockwise, holes clockwise, so
// the region is always on the left) is a line that moves inward as "time"
// passes; time is the height of the roof surface. An edge whose roof plane
// has pitch p moves 12/p inches per inch of rise; a gable edge does not move
// at all (its "plane" is the vertical gable). An edge may change speed at a
// given height (gambrel / mansard upper pitch, Dutch gable, half hip), which
// starts a new face for it. The faces swept by the edges are the roof planes:
// they meet in ridges, hips and valleys.
//
// The algorithm is a simple event simulation that favours robustness over
// speed (roofs have a few dozen edges): find the earliest event (an edge
// shrinking to nothing, a reflex vertex reaching another edge, a scheduled
// speed change), advance to it, apply it, then repair every coincidence at
// that moment (simultaneous events are common in rectilinear plans).

import { dist, dot, type Vec2 } from '../../core/geometry';

export interface SkEdge {
  /** Unit inward normal (the region lies on the side it points to). */
  n: Vec2;
  /** The edge's line at time t is dot(q, n) = c + s * t. */
  c: number;
  /** Inward speed per unit of time (12 / pitch); 0 for a vertical (gable) edge. */
  s: number;
  /** Later speed changes, ascending: from time t on, the edge moves at speed s. */
  changes?: { t: number; s: number }[];
}

export interface SkLoopVertex {
  /** Index into the edge list of the edge that starts at this vertex. */
  edge: number;
  /** The vertex where the previous edge ends and this one starts (at time t0). */
  p: Vec2;
}

export interface SkFace {
  /** Input edge index. */
  edge: number;
  /** 0 = the edge's first line; k = after its k-th speed change. */
  stage: number;
  n: Vec2;
  c: number;
  s: number;
  /** Time (height) at which this stage started. */
  tStart: number;
  /** Closed polygons (counter-clockwise) swept by this edge stage. */
  loops: Vec2[][];
}

export interface SkResult {
  faces: SkFace[];
  /** False when the simulation hit its iteration limit or a face did not close. */
  ok: boolean;
}

const EPS = 1e-4;
const TEPS = 1e-7;

interface Rec {
  id: number;
  edge: number;
  stage: number;
  n: Vec2;
  /** Direction of travel along the edge (region on the left). */
  d: Vec2;
  c: number;
  s: number;
  tStart: number;
  changes: { t: number; s: number }[];
  segs: [Vec2, Vec2][];
}

interface Vtx {
  /** Incoming edge (ends here) and outgoing edge (starts here). */
  a: Rec;
  b: Rec;
  start: Vec2;
  q0: Vec2;
  v: Vec2;
}

type Lav = Vtx[];

type Ev =
  | { kind: 'change'; t: number; rec: Rec }
  | { kind: 'edge'; t: number; lav: Lav; i: number }
  | { kind: 'split'; t: number; lav: Lav; v: Vtx; other: Lav; j: number };

const pos = (v: Vtx, t: number): Vec2 => ({ x: v.q0.x + v.v.x * t, y: v.q0.y + v.v.y * t });
const mid = (p: Vec2, q: Vec2): Vec2 => ({ x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 });
const crossD = (a: Vec2, b: Vec2): number => a.x * b.y - a.y * b.x;

function segDist(p: Vec2, a: Vec2, b: Vec2): number {
  const abx = b.x - a.x;
  const aby = b.y - a.y;
  const l2 = abx * abx + aby * aby;
  const t = l2 < 1e-18 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / l2));
  return Math.hypot(p.x - (a.x + abx * t), p.y - (a.y + aby * t));
}

/** Join undirected segments into closed loops (counter-clockwise). Returns null if some do not close. */
export function chainLoops(segs: [Vec2, Vec2][], tol = 1e-3): { loops: Vec2[][]; ok: boolean } {
  // Cluster endpoints.
  const pts: Vec2[] = [];
  const idOf = (p: Vec2): number => {
    for (let i = 0; i < pts.length; i++) if (Math.abs(pts[i].x - p.x) <= tol && Math.abs(pts[i].y - p.y) <= tol) return i;
    pts.push(p);
    return pts.length - 1;
  };
  let list = segs.map(([p, q]) => [idOf(p), idOf(q)] as [number, number]).filter(([i, j]) => i !== j);
  // Identical segments cancel (a fold of the boundary).
  const count = new Map<string, number>();
  for (const [i, j] of list) {
    const k = i < j ? `${i},${j}` : `${j},${i}`;
    count.set(k, (count.get(k) ?? 0) + 1);
  }
  list = list.filter(([i, j]) => (count.get(i < j ? `${i},${j}` : `${j},${i}`) ?? 0) % 2 === 1);
  const seenPair = new Set<string>();
  list = list.filter(([i, j]) => {
    const k = i < j ? `${i},${j}` : `${j},${i}`;
    if (seenPair.has(k)) return false;
    seenPair.add(k);
    return true;
  });
  const adj = new Map<number, number[]>();
  list.forEach(([i, j], k) => {
    adj.set(i, [...(adj.get(i) ?? []), k]);
    adj.set(j, [...(adj.get(j) ?? []), k]);
  });
  const used = new Array(list.length).fill(false);
  const loops: Vec2[][] = [];
  let ok = true;
  for (let s0 = 0; s0 < list.length; s0++) {
    if (used[s0]) continue;
    used[s0] = true;
    const [first, second] = list[s0];
    const loop = [pts[first]];
    let cur = second;
    let prev = first;
    let guard = 0;
    while (cur !== first && guard++ < 10000) {
      const options = (adj.get(cur) ?? []).filter((k) => !used[k]);
      if (!options.length) {
        ok = false;
        break;
      }
      let pick = options[0];
      if (options.length > 1) {
        // Prefer continuing the way that turns least (pinch points are rare).
        const din = { x: pts[cur].x - pts[prev].x, y: pts[cur].y - pts[prev].y };
        let best = -Infinity;
        for (const k of options) {
          const o = list[k][0] === cur ? list[k][1] : list[k][0];
          const dout = { x: pts[o].x - pts[cur].x, y: pts[o].y - pts[cur].y };
          const c = dot(din, dout) / (Math.hypot(din.x, din.y) * Math.hypot(dout.x, dout.y) || 1);
          if (c > best) {
            best = c;
            pick = k;
          }
        }
      }
      used[pick] = true;
      loop.push(pts[cur]);
      const next = list[pick][0] === cur ? list[pick][1] : list[pick][0];
      prev = cur;
      cur = next;
    }
    if (cur !== first) {
      ok = false;
      continue;
    }
    let a = 0;
    for (let i = 0; i < loop.length; i++) {
      const p = loop[i];
      const q = loop[(i + 1) % loop.length];
      a += p.x * q.y - q.x * p.y;
    }
    if (Math.abs(a / 2) < 1e-6) continue;
    loops.push(a < 0 ? loop.reverse() : loop);
  }
  return { loops, ok };
}

/**
 * Run the skeleton from time t0. `loops` list each polygon's vertices with
 * the edge that starts there (the region on the left of every edge).
 */
export function straightSkeleton(edges: SkEdge[], loops: SkLoopVertex[][], t0: number): SkResult {
  const recs: Rec[] = [];
  const newRec = (edge: number, stage: number, n: Vec2, c: number, s: number, tStart: number, changes: { t: number; s: number }[]): Rec => {
    const r: Rec = { id: recs.length, edge, stage, n, d: { x: n.y, y: -n.x }, c, s, tStart, changes, segs: [] };
    recs.push(r);
    return r;
  };
  const base = edges.map((e, i) =>
    newRec(
      i,
      0,
      e.n,
      e.c,
      Math.max(0, e.s),
      t0,
      [...(e.changes ?? [])].filter((ch) => Number.isFinite(ch.t)).sort((p, q) => p.t - q.t),
    ),
  );
  const addSeg = (r: Rec, p: Vec2, q: Vec2): void => {
    if (dist(p, q) > EPS) r.segs.push([p, q]);
  };
  const makeVtx = (a: Rec, b: Rec, p: Vec2, t: number): Vtx => {
    const det = a.n.x * b.n.y - a.n.y * b.n.x;
    let v: Vec2;
    if (Math.abs(det) > 1e-9) {
      v = { x: (a.s * b.n.y - b.s * a.n.y) / det, y: (a.n.x * b.s - b.n.x * a.s) / det };
    } else if (dot(a.n, b.n) > 0) {
      const s = (a.s + b.s) / 2;
      v = { x: a.n.x * s, y: a.n.y * s };
    } else {
      v = { x: 0, y: 0 };
    }
    return { a, b, start: p, q0: { x: p.x - v.x * t, y: p.y - v.y * t }, v };
  };
  const endTrail = (v: Vtx, p: Vec2): void => {
    addSeg(v.a, v.start, p);
    addSeg(v.b, v.start, p);
  };
  const isReflex = (v: Vtx): boolean => crossD(v.a.d, v.b.d) < -1e-9;
  const lavArea = (L: Lav, t: number): number => {
    let a = 0;
    for (let i = 0; i < L.length; i++) {
      const p = pos(L[i], t);
      const q = pos(L[(i + 1) % L.length], t);
      a += p.x * q.y - q.x * p.y;
    }
    return a / 2;
  };

  let lavs: Lav[] = [];
  for (const loop of loops) {
    if (loop.length < 3) continue;
    const lav: Lav = loop.map((lv, k) => {
      const prev = base[loop[(k - 1 + loop.length) % loop.length].edge];
      return makeVtx(prev, base[lv.edge], lv.p, t0);
    });
    lavs.push(lav);
    for (let k = 0; k < lav.length; k++) addSeg(lav[k].b, lav[k].start, lav[(k + 1) % lav.length].start);
  }

  let tNow = t0;
  let ok = true;

  const collapse = (L: Lav): void => {
    const P = L.map((v) => pos(v, tNow));
    for (let i = 0; i < L.length; i++) {
      if (L.length > 1) addSeg(L[i].b, P[i], P[(i + 1) % L.length]);
      endTrail(L[i], P[i]);
    }
  };
  const replaceLav = (old: Lav, ...next: Lav[]): void => {
    const i = lavs.indexOf(old);
    if (i >= 0) lavs.splice(i, 1, ...next.filter((l) => l.length > 0));
  };
  const cyc = (L: Lav, from: number, to: number): Vtx[] => {
    const out: Vtx[] = [];
    const n = L.length;
    let i = ((from % n) + n) % n;
    const end = ((to % n) + n) % n;
    for (let guard = 0; guard <= n; guard++) {
      out.push(L[i]);
      if (i === end) break;
      i = (i + 1) % n;
    }
    return out;
  };
  const doSplit = (L: Lav, v: Vtx, M: Lav, j: number): void => {
    const iv = L.indexOf(v);
    const a = M[j];
    const E = a.b;
    const P = pos(v, tNow);
    endTrail(v, P);
    const v1 = makeVtx(v.a, E, P, tNow);
    const v2 = makeVtx(E, v.b, P, tNow);
    if (L === M) {
      const L1 = [v1, ...cyc(L, j + 1, iv - 1)];
      const L2 = [v2, ...cyc(L, iv + 1, j)];
      replaceLav(L, L1, L2);
    } else {
      const merged = [v1, ...cyc(M, j + 1, j), v2, ...cyc(L, iv + 1, iv - 1)];
      lavs = lavs.filter((x) => x !== M);
      replaceLav(L, merged);
    }
  };

  const findEvent = (): Ev | null => {
    let best: Ev | null = null;
    const prio = { change: 0, edge: 1, split: 2 };
    const consider = (ev: Ev): void => {
      if (!best || ev.t < best.t - TEPS || (Math.abs(ev.t - best.t) <= TEPS && prio[ev.kind] < prio[best.kind])) best = ev;
    };
    const live = new Set<Rec>();
    for (const L of lavs) for (const v of L) live.add(v.b);
    for (const r of live) if (r.changes.length) consider({ kind: 'change', t: Math.max(r.changes[0].t, tNow), rec: r });
    for (const L of lavs) {
      const n = L.length;
      for (let i = 0; i < n; i++) {
        const u = L[i];
        const w = L[(i + 1) % n];
        const d = u.b.d;
        const f1 = (w.v.x - u.v.x) * d.x + (w.v.y - u.v.y) * d.y;
        if (f1 >= -1e-12) continue;
        const f0 = (w.q0.x - u.q0.x) * d.x + (w.q0.y - u.q0.y) * d.y;
        const t = -f0 / f1;
        if (t >= tNow - TEPS) consider({ kind: 'edge', t: Math.max(t, tNow), lav: L, i });
      }
    }
    const areas = new Map(lavs.map((L) => [L, lavArea(L, tNow)]));
    for (const L of lavs) {
      for (const v of L) {
        if (!isReflex(v)) continue;
        const pv = pos(v, tNow);
        for (const M of lavs) {
          if (M !== L && (areas.get(L)! > 0 && areas.get(M)! > 0)) continue;
          const m = M.length;
          for (let j = 0; j < m; j++) {
            const a = M[j];
            const b = M[(j + 1) % m];
            if (a === v || b === v) continue;
            const E = a.b;
            const rel = dot(v.v, E.n) - E.s;
            if (rel > -1e-12) continue;
            const dist0 = dot(pv, E.n) - (E.c + E.s * tNow);
            if (dist0 < -EPS) continue;
            const t = tNow + Math.max(0, dist0) / -rel;
            const P = pos(v, t);
            const sa = dot(pos(a, t), E.d);
            const sb = dot(pos(b, t), E.d);
            const sp = dot(P, E.d);
            if (sb - sa < -EPS) continue;
            if (sp < sa - EPS || sp > sb + EPS) continue;
            consider({ kind: 'split', t, lav: L, v, other: M, j });
          }
        }
      }
    }
    return best;
  };

  const cleanup = (): void => {
    let changed = true;
    let guard = 0;
    while (changed && guard++ < 2000) {
      changed = false;
      // 1. Neighbouring vertices that met.
      for (const L of lavs) {
        if (L.length < 2) continue;
        for (let i = 0; i < L.length; i++) {
          const u = L[i];
          const w = L[(i + 1) % L.length];
          if (u === w) continue;
          const pu = pos(u, tNow);
          const pw = pos(w, tNow);
          if (dist(pu, pw) >= EPS) continue;
          const P = mid(pu, pw);
          endTrail(u, P);
          endTrail(w, P);
          if (L.length === 2) {
            lavs = lavs.filter((x) => x !== L);
          } else {
            const m = makeVtx(u.a, w.b, P, tNow);
            const next = L.filter((x) => x !== u && x !== w);
            next.splice(Math.min(i, next.length), 0, m);
            replaceLav(L, next);
          }
          changed = true;
          break;
        }
        if (changed) break;
      }
      if (changed) continue;
      // 2. Collapsed loops.
      for (const L of lavs) {
        let perim = 0;
        for (let i = 0; i < L.length; i++) perim += dist(pos(L[i], tNow), pos(L[(i + 1) % L.length], tNow));
        if (L.length < 3 || Math.abs(lavArea(L, tNow)) < 1e-5 * Math.max(1, perim)) {
          collapse(L);
          lavs = lavs.filter((x) => x !== L);
          changed = true;
          break;
        }
      }
      if (changed) continue;
      // 3. A reflex vertex touching another part of its own loop.
      search: for (const L of lavs) {
        const n = L.length;
        for (const v of L) {
          if (!isReflex(v)) continue;
          const P = pos(v, tNow);
          for (let j = 0; j < n; j++) {
            const a = L[j];
            const b = L[(j + 1) % n];
            if (a === v || b === v) continue;
            if (segDist(P, pos(a, tNow), pos(b, tNow)) < EPS) {
              doSplit(L, v, L, j);
              changed = true;
              break search;
            }
          }
        }
      }
    }
  };

  const maxIter = 60 * edges.length + 200;
  let iter = 0;
  cleanup();
  while (lavs.length) {
    if (iter++ > maxIter) {
      ok = false;
      break;
    }
    const ev = findEvent();
    if (!ev) break;
    tNow = Math.max(tNow, ev.t);
    if (ev.kind === 'change') {
      const R = ev.rec;
      const ch = R.changes.shift()!;
      if (Math.abs(ch.s - R.s) > 1e-9) {
        const R2 = newRec(R.edge, R.stage + 1, R.n, R.c + (R.s - ch.s) * tNow, ch.s, tNow, R.changes);
        R.changes = [];
        for (const L of lavs) {
          for (let i = 0; i < L.length; i++) {
            const u = L[i];
            if (u.b !== R) continue;
            const P = pos(u, tNow);
            const Q = pos(L[(i + 1) % L.length], tNow);
            addSeg(R, P, Q);
            addSeg(R2, P, Q);
          }
        }
        lavs = lavs.map((L) =>
          L.map((v) => {
            if (v.a !== R && v.b !== R) return v;
            const P = pos(v, tNow);
            endTrail(v, P);
            return makeVtx(v.a === R ? R2 : v.a, v.b === R ? R2 : v.b, P, tNow);
          }),
        );
      }
    } else if (ev.kind === 'edge') {
      const L = ev.lav;
      const u = L[ev.i];
      const w = L[(ev.i + 1) % L.length];
      const P = mid(pos(u, tNow), pos(w, tNow));
      endTrail(u, P);
      endTrail(w, P);
      if (L.length <= 2) lavs = lavs.filter((x) => x !== L);
      else {
        const m = makeVtx(u.a, w.b, P, tNow);
        const next = L.filter((x) => x !== u && x !== w);
        next.splice(Math.min(ev.i, next.length), 0, m);
        replaceLav(L, next);
      }
    } else {
      doSplit(ev.lav, ev.v, ev.other, ev.j);
    }
    cleanup();
  }
  for (const L of lavs) collapse(L);

  const faces: SkFace[] = [];
  for (const r of recs) {
    if (r.s <= 1e-9) continue;
    const { loops: ls, ok: closed } = chainLoops(r.segs);
    if (!closed) ok = false;
    faces.push({ edge: r.edge, stage: r.stage, n: r.n, c: r.c, s: r.s, tStart: r.tStart, loops: ls });
  }
  return { faces, ok };
}
