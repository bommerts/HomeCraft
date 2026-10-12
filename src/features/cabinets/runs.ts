// Countertop runs: base cabinets (and vanities, islands, undercounter
// appliances) on a level whose sides touch, whose counters are at the same
// height and thickness and use the same material share one continuous
// countertop. The countertop outline is the union of the cabinets' footprints
// (touching edges cancel), pushed out by the overhang on exposed edges only:
// fronts always overhang; ends and backs only where they are not against a
// wall, a full-height cabinet or an appliance (within 3", the counter runs to
// the wall instead). Sinks cut holes; backsplashes run along wall-side edges.
// Pure geometry (no DOM, no three.js), so it is unit-tested.

import { add, cross, dist, dot, lineIntersect, norm, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { computeWallOutlines } from '../../core/geometry';
import type { Opening, PlacedObject, PlanData, Wall } from '../../core/model';
import { wallKindOf } from '../../core/registry';
import { outlinePolygon } from '../walls/pieces';
import type { AutoFiller } from './fillers';
import type { HalfPlane, RunCell } from './split3d';
import { counterHoles, planCounterFootprint, planFootprint, type EdgeRole, type TaggedPoly } from './shapes';
import { hasCountertop, kindOf, materialOf, opt, propsOf, STD, type Backsplash } from './spec';

/** Distance within which an edge counts as against a wall / obstacle (Chief: 3"). */
export const AGAINST = 3;
const COLLINEAR = 0.35;
const JOIN = 0.5;

export interface SplashSegment {
  a: Vec2;
  b: Vec2;
  /** Unit normal pointing from the splash toward the wall (out of the counter). */
  n: Vec2;
  /** Height above the counter top. */
  height: number;
  thickness: number;
}

export interface CounterRun {
  levelId: string;
  /** Representative cabinet (owns the run's painter surface keys). */
  rep: string;
  members: string[];
  /** Counter material id. */
  material: string;
  splashMaterial: string;
  /** Bottom of the counter above the level floor, and its thickness. */
  bottom: number;
  thickness: number;
  /** Outer outlines (normally one) with their holes (sinks, inner courtyards). */
  shapes: { outer: Vec2[]; holes: Vec2[][] }[];
  splashes: SplashSegment[];
  /** Counter area in square inches (holes removed). */
  area: number;
  /** Backsplash face area in square inches. */
  splashArea: number;
  /**
   * Each cabinet's (or undercounter appliance's) share of the counter, in
   * member order: the 3D counter and backsplash are split along these so each
   * piece belongs to the cabinet below it. Fillers share their owner's id.
   */
  cells: RunCell[];
}

export interface RunEnv {
  plan: PlanData;
  levelId: string;
  walls: { wall: Wall; poly: Vec2[] }[];
  /** Non-cabinet objects that get a countertop when they sit beside a run (dishwashers...). */
  isUndercounter?(o: PlacedObject): boolean;
  /** Non-cabinet objects that clip counter overhangs (ranges, refrigerators...). */
  isAppliance?(o: PlacedObject): boolean;
  /** Automatic fillers on the level: base fillers carry their owner's countertop. */
  fillers?: AutoFiller[];
  /** Custom countertops on the level: cabinets under them get no automatic countertop. */
  customTops?: Vec2[][];
}

/**
 * Countertop cut-outs (plan coordinates) of objects other features insert
 * into a cabinet, e.g. library sinks and cooktops (features/fixtures/hosting.ts).
 */
export const insertedCutouts: ((plan: PlanData, cabinet: PlacedObject) => Vec2[][])[] = [];

function cutoutsOf(plan: PlanData, cabinet: PlacedObject): Vec2[][] {
  const out: Vec2[][] = [];
  for (const fn of insertedCutouts) {
    try {
      out.push(...fn(plan, cabinet));
    } catch (err) {
      console.error('Countertop cut-out failed', err);
    }
  }
  return out;
}

/** Build the environment for a level from plan data (wall outlines included). */
export function runEnv(
  plan: PlanData,
  levelId: string,
  isUndercounter?: (o: PlacedObject) => boolean,
  isAppliance?: (o: PlacedObject) => boolean,
  extra: Pick<RunEnv, 'fillers' | 'customTops'> = {},
): RunEnv {
  const walls = plan.walls.filter((w) => w.levelId === levelId);
  const outlines = computeWallOutlines(walls);
  const out: RunEnv['walls'] = [];
  for (const w of walls) {
    const o = outlines.get(w.id);
    if (!o || wallKindOf(w).snapsObjects === false) continue;
    out.push({ wall: w, poly: outlinePolygon(w, o) });
  }
  return { plan, levelId, walls: out, isUndercounter, isAppliance, ...extra };
}

/** Is a cabinet under a custom countertop (its centre inside one)? */
export function underCustomTop(o: PlacedObject, tops: Vec2[][] | undefined): boolean {
  if (!tops?.length) return false;
  const pts = planFootprint(o).pts;
  const c = pts.reduce((acc, p) => add(acc, scale(p, 1 / pts.length)), { x: 0, y: 0 });
  return tops.some((t) => t.length >= 3 && pointInPolygon(c, t));
}

// ---------------------------------------------------------------------------
// Members and grouping

interface Member {
  o: PlacedObject;
  poly: TaggedPoly;
  /** Undercounter appliances and fillers: covered by the run's counter but not cabinets of it. */
  appliance: boolean;
  /** Filler of this cabinet (shares its counter settings). */
  fillerOf?: Member;
  bottom: number;
  thickness: number;
  material: string;
}

function membersOf(env: RunEnv): Member[] {
  const plan = env.plan;
  const out: Member[] = [];
  for (const o of plan.objects) {
    if (o.levelId !== env.levelId) continue;
    if (hasCountertop(plan, o) && !underCustomTop(o, env.customTops)) {
      out.push({
        o,
        poly: planCounterFootprint(o),
        appliance: false,
        bottom: o.elevation + o.height,
        thickness: Math.max(0.25, opt(plan, o, 'counterThickness')),
        material: materialOf(plan, o, 'countertop'),
      });
    } else if (!kindOf(o) && env.isUndercounter?.(o)) {
      const w = o.width / 2;
      const d = o.depth / 2;
      const c = Math.cos(o.rotation);
      const s = Math.sin(o.rotation);
      const P = (x: number, y: number): Vec2 => ({ x: o.x + x * c - y * s, y: o.y + x * s + y * c });
      let pts = [P(-w, -d), P(w, -d), P(w, d), P(-w, d)];
      let roles: EdgeRole[] = ['back', 'side', 'front', 'side'];
      if (polygonArea(pts) < 0) {
        pts = [...pts].reverse();
        roles = ['side', 'front', 'side', 'back'];
      }
      out.push({ o, poly: { pts, roles }, appliance: true, bottom: o.elevation + o.height, thickness: 0, material: '' });
    }
  }
  // Base fillers continue their owner's counter.
  for (const f of env.fillers ?? []) {
    if (!f.counter) continue;
    const owner = out.find((m) => m.o.id === f.owner && !m.appliance);
    if (!owner) continue;
    out.push({ o: owner.o, poly: f.poly, appliance: true, fillerOf: owner, bottom: owner.bottom, thickness: owner.thickness, material: owner.material });
  }
  return out;
}

interface Edge {
  a: Vec2;
  b: Vec2;
  u: Vec2;
  L: number;
  role: EdgeRole;
  owner: number;
}

function edgesOf(polys: TaggedPoly[], owners: number[]): Edge[] {
  const out: Edge[] = [];
  polys.forEach((p, k) => {
    const n = p.pts.length;
    for (let i = 0; i < n; i++) {
      const a = p.pts[i];
      const b = p.pts[(i + 1) % n];
      const L = dist(a, b);
      if (L < 1e-6) continue;
      out.push({ a, b, u: scale(sub(b, a), 1 / L), L, role: p.roles[i] ?? 'side', owner: owners[k] });
    }
  });
  return out;
}

/** Interval of edge f along edge e when they are opposite and collinear, else null. */
function sharedInterval(e: Edge, f: Edge): [number, number] | null {
  if (dot(e.u, f.u) > -0.995) return null;
  const n = { x: -e.u.y, y: e.u.x };
  if (Math.abs(dot(sub(f.a, e.a), n)) > COLLINEAR || Math.abs(dot(sub(f.b, e.a), n)) > COLLINEAR) return null;
  const t0 = dot(sub(f.a, e.a), e.u);
  const t1 = dot(sub(f.b, e.a), e.u);
  const lo = Math.max(0, Math.min(t0, t1));
  const hi = Math.min(e.L, Math.max(t0, t1));
  return hi - lo > 1e-6 ? [lo, hi] : null;
}

/**
 * The inner half-planes of a counter-clockwise polygon along the edges it
 * shares with any of `others` (at least 1/2" of edge): its share of a run.
 */
export function sharedEdgePlanes(p: TaggedPoly, others: TaggedPoly[]): HalfPlane[] {
  const out: HalfPlane[] = [];
  const theirs = edgesOf(others, others.map((_, i) => i + 1));
  for (const e of edgesOf([p], [0])) {
    if (!theirs.some((f) => {
      const iv = sharedInterval(e, f);
      return !!iv && iv[1] - iv[0] >= 0.5;
    })) continue;
    const n = { x: -e.u.y, y: e.u.x };
    const c = dot(e.a, n);
    if (!out.some((h) => dot(h.n, n) > 0.9999 && Math.abs(h.c - c) < 1e-6)) out.push({ n, c });
  }
  return out;
}

/** Do two counter-clockwise polygons share a stretch of edge at least `min` long? */
export function polysTouch(p: TaggedPoly, q: TaggedPoly, min = 1): boolean {
  const ep = edgesOf([p], [0]);
  const eq = edgesOf([q], [1]);
  for (const e of ep) {
    for (const f of eq) {
      const iv = sharedInterval(e, f);
      if (iv && iv[1] - iv[0] >= min) return true;
    }
  }
  return false;
}

function compatible(a: Member, b: Member): boolean {
  if (a.fillerOf || b.fillerOf) {
    const f = a.fillerOf ? a : b;
    const m = a.fillerOf ? b : a;
    if (m.fillerOf || m.appliance) return false;
    return Math.abs(m.bottom - f.bottom) < 0.1 && Math.abs(m.thickness - f.thickness) < 0.01 && m.material === f.material;
  }
  if (a.appliance && b.appliance) return false;
  if (a.appliance || b.appliance) {
    const m = a.appliance ? b : a;
    const ap = a.appliance ? a : b;
    // The appliance must fit under the counter.
    return ap.bottom <= m.bottom + 0.5;
  }
  return Math.abs(a.bottom - b.bottom) < 0.1 && Math.abs(a.thickness - b.thickness) < 0.01 && a.material === b.material;
}

/** Group members into runs (union-find over touching, compatible pairs). Returns lists of member indices. */
function group(members: Member[]): number[][] {
  const parent = members.map((_, i) => i);
  const find = (i: number): number => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  for (let i = 0; i < members.length; i++) {
    for (let j = i + 1; j < members.length; j++) {
      if (!compatible(members[i], members[j])) continue;
      if (find(i) === find(j)) continue;
      if (polysTouch(members[i].poly, members[j].poly)) parent[find(i)] = find(j);
    }
  }
  const groups = new Map<number, number[]>();
  members.forEach((_, i) => {
    const r = find(i);
    const g = groups.get(r) ?? [];
    g.push(i);
    groups.set(r, g);
  });
  // A run needs at least one real cabinet; appliances alone get no counter.
  return [...groups.values()].filter((g) => g.some((i) => !members[i].appliance));
}

/** Ids of the cabinets in each countertop run on a level (no wall data needed). */
export function runGroups(
  plan: PlanData,
  levelId: string,
  isUndercounter?: (o: PlacedObject) => boolean,
  extra: Pick<RunEnv, 'fillers' | 'customTops'> = {},
): string[][] {
  const members = membersOf({ plan, levelId, walls: [], isUndercounter, ...extra });
  return group(members).map((g) => g.filter((i) => !members[i].appliance).map((i) => members[i].o.id));
}

// ---------------------------------------------------------------------------
// Union outline

interface Piece {
  a: Vec2;
  b: Vec2;
  role: EdgeRole;
  owner: number;
  off: number;
  splash: boolean;
  /** Wall the edge is against (for window clipping of backsplashes). */
  wallId?: string;
  /** Not against a wall, a taller cabinet or an appliance (its corners can be clipped or rounded). */
  exposed?: boolean;
  /** Owner of the end of a piece merged from several collinear ones. */
  endOwner?: number;
}

/** Boundary pieces of the union of polygons that only touch along edges. */
export function unionPieces(polys: TaggedPoly[]): { a: Vec2; b: Vec2; role: EdgeRole; owner: number }[] {
  const edges = edgesOf(
    polys,
    polys.map((_, i) => i),
  );
  const out: { a: Vec2; b: Vec2; role: EdgeRole; owner: number }[] = [];
  for (const e of edges) {
    const cov: [number, number][] = [];
    for (const f of edges) {
      if (f.owner === e.owner) continue;
      const iv = sharedInterval(e, f);
      if (iv) cov.push(iv);
    }
    cov.sort((x, y) => x[0] - y[0]);
    let t = 0;
    const keep: [number, number][] = [];
    for (const [lo, hi] of cov) {
      if (lo > t) keep.push([t, lo]);
      t = Math.max(t, hi);
    }
    if (t < e.L) keep.push([t, e.L]);
    for (const [s0, s1] of keep) {
      if (s1 - s0 < 0.05) continue;
      out.push({ a: add(e.a, scale(e.u, s0)), b: add(e.a, scale(e.u, s1)), role: e.role, owner: e.owner });
    }
  }
  return out;
}

/** Chain boundary pieces into closed loops; null when they don't close (overlapping input). */
export function chainLoops<T extends { a: Vec2; b: Vec2 }>(pieces: T[]): T[][] | null {
  const used = new Array<boolean>(pieces.length).fill(false);
  const loops: T[][] = [];
  for (let s = 0; s < pieces.length; s++) {
    if (used[s]) continue;
    used[s] = true;
    const loop: T[] = [pieces[s]];
    let cur = pieces[s];
    let closed = false;
    for (let guard = 0; guard <= pieces.length; guard++) {
      let best = -1;
      let bestD = JOIN;
      for (let j = 0; j < pieces.length; j++) {
        if (used[j]) continue;
        const d = dist(pieces[j].a, cur.b);
        if (d < bestD) {
          best = j;
          bestD = d;
        }
      }
      const closeD = dist(cur.b, loop[0].a);
      if (loop.length >= 2 && closeD < JOIN && (best < 0 || closeD <= bestD)) {
        closed = true;
        break;
      }
      if (best < 0) break;
      used[best] = true;
      loop.push(pieces[best]);
      cur = pieces[best];
    }
    if (!closed) return null;
    loops.push(loop);
  }
  return loops;
}

/** Merge consecutive collinear pieces that behave the same. */
function simplify(loop: Piece[]): Piece[] {
  const out: Piece[] = [];
  for (const p of loop) {
    const last = out[out.length - 1];
    if (last && same(last, p)) {
      last.b = p.b;
      last.endOwner = p.endOwner ?? p.owner;
      continue;
    }
    out.push({ ...p });
  }
  if (out.length > 2 && same(out[out.length - 1], out[0])) {
    const last = out.pop()!;
    out[0].a = last.a;
  }
  return out;

  function same(p: Piece, q: Piece): boolean {
    const u = norm(sub(p.b, p.a));
    const w = norm(sub(q.b, q.a));
    return (
      Math.abs(cross(u, w)) < 1e-4 &&
      dot(u, w) > 0 &&
      Math.abs(p.off - q.off) < 1e-6 &&
      p.splash === q.splash &&
      p.role === q.role &&
      p.wallId === q.wallId &&
      p.exposed === q.exposed
    );
  }
}

/** A Corner Treatment for the corner at the end of a loop piece. */
export type CornerTreatment = { kind: 'clipped' | 'rounded'; width: number } | null;

/** The points replacing a convex corner x between directions u (in) and w (out): a clip or an arc, `t` back along each edge. */
function treatCorner(x: Vec2, u: Vec2, w: Vec2, t: number, kind: 'clipped' | 'rounded'): Vec2[] {
  const a = sub(x, scale(u, t));
  const b = add(x, scale(w, t));
  if (kind === 'clipped') return [a, b];
  const turn = Math.atan2(cross(u, w), dot(u, w));
  const r = t / Math.tan(turn / 2);
  const c = add(a, scale({ x: -u.y, y: u.x }, r));
  const a0 = Math.atan2(a.y - c.y, a.x - c.x);
  const n = Math.max(3, Math.ceil((turn / (Math.PI / 2)) * 8));
  const out: Vec2[] = [];
  for (let k = 0; k <= n; k++) {
    const ang = a0 + (turn * k) / n;
    out.push({ x: c.x + r * Math.cos(ang), y: c.y + r * Math.sin(ang) });
  }
  return out;
}

/**
 * Outward offset of a loop (interior on the left of every piece) by each
 * piece's own distance. `corner(i)` can clip or round the convex corner at the
 * end of piece i (the segments stay as offset, without the treatment).
 */
export function offsetLoop(loop: { a: Vec2; b: Vec2; off: number }[], corner?: (i: number) => CornerTreatment): { pts: Vec2[]; segs: { s: Vec2; e: Vec2 }[] } {
  const n = loop.length;
  const u = loop.map((p) => norm(sub(p.b, p.a)));
  const out = u.map((d) => ({ x: d.y, y: -d.x }));
  const starts: Vec2[] = new Array(n);
  const ends: Vec2[] = new Array(n);
  const joined: boolean[] = new Array(n).fill(false);
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    const pi = add(loop[i].a, scale(out[i], loop[i].off));
    const pj = add(loop[j].a, scale(out[j], loop[j].off));
    const endI = add(loop[i].b, scale(out[i], loop[i].off));
    const startJ = pj;
    let x: Vec2 | null = null;
    if (Math.abs(cross(u[i], u[j])) > 1e-4) x = lineIntersect(pi, u[i], pj, u[j]);
    const limit = 4 * Math.max(Math.abs(loop[i].off), Math.abs(loop[j].off), 0.5) + 1;
    if (x && dist(x, loop[i].b) <= limit) {
      ends[i] = x;
      starts[j] = x;
      joined[i] = true;
    } else {
      ends[i] = endI;
      starts[j] = startJ;
    }
  }
  const pts: Vec2[] = [];
  const push = (p: Vec2): void => {
    const last = pts[pts.length - 1];
    if (!last || dist(last, p) > 1e-4) pts.push(p);
  };
  // Corner treatments (convex, joined corners only), kept short of half of either edge.
  const treated: (Vec2[] | null)[] = loop.map((_, i) => {
    const j = (i + 1) % n;
    const c = corner && joined[i] && cross(u[i], u[j]) > 1e-4 ? corner(i) : null;
    if (!c || c.width <= 0.01) return null;
    const t = Math.min(c.width, dist(starts[i], ends[i]) * 0.45, dist(starts[j], ends[j]) * 0.45);
    return t > 0.01 ? treatCorner(ends[i], u[i], u[j], t, c.kind) : null;
  });
  for (let i = 0; i < n; i++) {
    if (!treated[(i + n - 1) % n]) push(starts[i]);
    const t = treated[i];
    if (t) t.forEach(push);
    else push(ends[i]);
  }
  if (pts.length > 1 && dist(pts[0], pts[pts.length - 1]) <= 1e-4) pts.pop();
  return { pts, segs: starts.map((s, i) => ({ s, e: ends[i] })) };
}

// ---------------------------------------------------------------------------
// Obstacles (walls, full-height cabinets, appliances)

interface Hit {
  d: number;
  kind: 'wall' | 'tall' | 'object';
  wallId?: string;
}

function rayHit(p: Vec2, n: Vec2, a: Vec2, b: Vec2): number | null {
  const e = sub(b, a);
  const den = cross(n, e);
  if (Math.abs(den) < 1e-9) return null;
  const ap = sub(a, p);
  const t = cross(ap, e) / den;
  const s = cross(ap, n) / den;
  if (t < -0.01 || s < -1e-6 || s > 1 + 1e-6) return null;
  return Math.max(0, t);
}

function polyHit(p: Vec2, n: Vec2, poly: Vec2[]): number | null {
  let best: number | null = null;
  for (let i = 0; i < poly.length; i++) {
    const t = rayHit(p, n, poly[i], poly[(i + 1) % poly.length]);
    if (t !== null && (best === null || t < best)) best = t;
  }
  return best;
}

interface Obstacles {
  walls: { id: string; poly: Vec2[] }[];
  objects: { poly: Vec2[]; tall: boolean }[];
}

function obstacles(env: RunEnv, members: Set<string>, bottom: number, top: number): Obstacles {
  const objects: Obstacles['objects'] = [];
  for (const o of env.plan.objects) {
    if (o.levelId !== env.levelId || members.has(o.id)) continue;
    const k = kindOf(o);
    // Only cabinets and appliances clip a counter (not chairs pushed under an overhang).
    if (!k && !env.isAppliance?.(o)) continue;
    const lo = o.elevation;
    let hi = o.elevation + o.height;
    if (k && hasCountertop(env.plan, o)) hi += opt(env.plan, o, 'counterThickness');
    if (hi <= bottom + 0.5 || lo >= top - 0.25) continue;
    const poly = k ? planFootprint(o).pts : rectPoly(o);
    objects.push({ poly, tall: k?.family === 'tall' });
  }
  return { walls: env.walls.map((w) => ({ id: w.wall.id, poly: w.poly })), objects };
}

function rectPoly(o: PlacedObject): Vec2[] {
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

function probe(obs: Obstacles, p: Vec2, n: Vec2): Hit | null {
  let best: Hit | null = null;
  const start = sub(p, scale(n, 0.05));
  for (const w of obs.walls) {
    if (pointInPolygon(add(p, scale(n, 0.1)), w.poly)) return { d: 0, kind: 'wall', wallId: w.id };
    const t = polyHit(start, n, w.poly);
    if (t !== null && t <= AGAINST + 0.05 && (!best || t < best.d)) best = { d: t, kind: 'wall', wallId: w.id };
  }
  for (const o of obs.objects) {
    if (pointInPolygon(add(p, scale(n, 0.1)), o.poly)) return { d: 0, kind: o.tall ? 'tall' : 'object' };
    const t = polyHit(start, n, o.poly);
    if (t !== null && t <= AGAINST + 0.05 && (!best || t < best.d)) best = { d: t, kind: o.tall ? 'tall' : 'object' };
  }
  if (best) best.d = Math.max(0, best.d - 0.05);
  return best;
}

// ---------------------------------------------------------------------------
// Backsplash heights

function splashSegments(
  env: RunEnv,
  s: Vec2,
  e: Vec2,
  n: Vec2,
  type: Backsplash,
  counterTop: number,
  wallId: string | undefined,
  standardHeight: number = STD.fourInch,
): SplashSegment[] {
  const L = dist(s, e);
  if (L < 0.5 || type === 'none') return [];
  const u = scale(sub(e, s), 1 / L);
  const base = type === 'full' ? STD.fullSplash : Math.max(0.25, standardHeight);
  const limits: { s0: number; s1: number; h: number; replace: boolean }[] = [];
  // Wall cabinets above this edge set the height of a full backsplash.
  for (const o of env.plan.objects) {
    if (o.levelId !== env.levelId) continue;
    const k = kindOf(o);
    if (!k || k.family !== 'wall') continue;
    const pts = planFootprint(o).pts;
    const along = pts.map((p) => dot(sub(p, s), u));
    const inward = pts.map((p) => -dot(sub(p, s), n));
    if (Math.min(...inward) > 3 || Math.max(...inward) < -1) continue;
    const s0 = Math.max(0, Math.min(...along));
    const s1 = Math.min(L, Math.max(...along));
    if (s1 - s0 < 0.5) continue;
    const h = o.elevation - counterTop;
    if (h > 0.5) limits.push({ s0, s1, h, replace: type === 'full' });
  }
  // Windows in the wall behind clip the backsplash under their sill.
  if (wallId) {
    const w = env.plan.walls.find((x) => x.id === wallId);
    if (w) {
      const wl = dist(w.a, w.b);
      const wu = wl > 0 ? scale(sub(w.b, w.a), 1 / wl) : { x: 1, y: 0 };
      for (const op of env.plan.openings as Opening[]) {
        if (op.wallId !== w.id || op.sill <= 0) continue;
        const p0 = add(w.a, scale(wu, op.offset - op.width / 2));
        const p1 = add(w.a, scale(wu, op.offset + op.width / 2));
        const a0 = dot(sub(p0, s), u);
        const a1 = dot(sub(p1, s), u);
        const s0 = Math.max(0, Math.min(a0, a1));
        const s1 = Math.min(L, Math.max(a0, a1));
        if (s1 - s0 < 0.5) continue;
        limits.push({ s0, s1, h: Math.max(0, op.sill - counterTop - 0.25), replace: false });
      }
    }
  }
  const cuts = new Set<number>([0, L]);
  for (const l of limits) {
    cuts.add(l.s0);
    cuts.add(l.s1);
  }
  const ts = [...cuts].sort((a, b) => a - b);
  const segs: SplashSegment[] = [];
  for (let i = 0; i + 1 < ts.length; i++) {
    const t0 = ts[i];
    const t1 = ts[i + 1];
    if (t1 - t0 < 0.05) continue;
    const mid = (t0 + t1) / 2;
    let h = base;
    const over = limits.filter((l) => l.replace && mid >= l.s0 && mid <= l.s1);
    if (over.length) h = Math.min(...over.map((l) => l.h));
    for (const l of limits) if (!l.replace && mid >= l.s0 && mid <= l.s1) h = Math.min(h, l.h);
    if (h < 0.25) continue;
    const last = segs[segs.length - 1];
    const a = add(s, scale(u, t0));
    const b = add(s, scale(u, t1));
    if (last && Math.abs(last.height - h) < 1e-6 && dist(last.b, a) < 1e-6) last.b = b;
    else segs.push({ a, b, n, height: h, thickness: STD.splashThickness });
  }
  return segs;
}

// ---------------------------------------------------------------------------
// Runs

/** All countertop runs on a level. */
export function computeRuns(env: RunEnv): CounterRun[] {
  const plan = env.plan;
  const members = membersOf(env);
  const runs: CounterRun[] = [];
  for (const g of group(members)) {
    const cabinets = g.filter((i) => !members[i].appliance);
    const rep = members[cabinets[0]];
    const ids = new Set(g.map((i) => members[i].o.id));
    const thickness = rep.thickness;
    const bottom = rep.bottom;
    const obs = obstacles(env, ids, bottom, bottom + thickness);
    const polys = g.map((i) => members[i].poly);
    const raw = unionPieces(polys);
    const loops = chainLoops(raw);
    const holes: Vec2[][] = [];
    for (const i of cabinets) holes.push(...counterHoles(members[i].o));
    // Inserted fixtures only cut where their whole cut-out is on the counter.
    const inserted: Vec2[][] = [];
    for (const i of cabinets) inserted.push(...cutoutsOf(plan, members[i].o));
    const run: CounterRun = {
      levelId: env.levelId,
      rep: rep.o.id,
      members: cabinets.map((i) => members[i].o.id),
      material: rep.material,
      splashMaterial: materialOf(plan, rep.o, 'backsplash'),
      bottom,
      thickness,
      shapes: [],
      splashes: [],
      area: 0,
      splashArea: 0,
      cells: g.map((i, k) => {
        const m = members[i];
        const others = g.filter((_, j) => j !== k).map((j) => members[j].poly);
        return { id: m.fillerOf ? m.fillerOf.o.id : m.o.id, planes: sharedEdgePlanes(m.poly, others) };
      }),
    };
    const ownerMember = (k: number): Member => {
      const m = members[g[k]];
      if (m.fillerOf) return m.fillerOf;
      return m.appliance ? rep : m;
    };
    const decorate = (p: { a: Vec2; b: Vec2; role: EdgeRole; owner: number }): Piece => {
      const m = ownerMember(p.owner);
      const L = dist(p.a, p.b);
      const u = scale(sub(p.b, p.a), 1 / Math.max(L, 1e-9));
      const n = { x: u.y, y: -u.x };
      const nominal = overhangToward(plan, m.o, n, p.role);
      const hit = probe(obs, add(p.a, scale(u, L / 2)), n);
      let off = p.role === 'cut' ? 0 : nominal;
      let splash = false;
      let wallId: string | undefined;
      if (hit && p.role !== 'cut') {
        if (hit.kind === 'wall') {
          off = Math.min(hit.d, AGAINST);
          splash = p.role !== 'front';
          wallId = hit.wallId;
        } else {
          off = 0;
          splash = hit.kind === 'tall' && p.role === 'side';
        }
      }
      if (splash && opt(plan, m.o, 'backsplash') === 'none') splash = false;
      return { ...p, off, splash, wallId, exposed: !hit && p.role !== 'cut' };
    };
    const counterTop = bottom + thickness;
    let outlines: { loop: Piece[]; area: number }[] = [];
    if (loops) {
      outlines = loops.map((l) => {
        // Snap each piece's start onto the previous piece's end so loops close exactly.
        const fixed = l.map((p, i) => ({ ...p, a: i === 0 ? p.a : l[i - 1].b }));
        fixed[0] = { ...fixed[0], a: fixed[fixed.length - 1].b };
        const loop = simplify(fixed.map(decorate));
        return { loop, area: polygonArea(loop.map((p) => p.a)) };
      });
    } else {
      // Overlapping cabinets: fall back to one counter per cabinet.
      outlines = g.map((i, k) => {
        const poly = members[i].poly;
        const pieces = poly.pts.map((a, j) => ({ a, b: poly.pts[(j + 1) % poly.pts.length], role: poly.roles[j], owner: k }));
        const loop = pieces.map(decorate);
        return { loop, area: polygonArea(poly.pts) };
      });
    }
    const outers = outlines.filter((x) => x.area > 0);
    const inners = outlines.filter((x) => x.area < 0);
    for (const outer of outers) {
      // Clipped or rounded outside corners where both edges are exposed, by the cabinet at the corner [M p.670].
      const off = offsetLoop(outer.loop, (i) => {
        const p = outer.loop[i];
        const q = outer.loop[(i + 1) % outer.loop.length];
        if (!p.exposed || !q.exposed) return null;
        const m = ownerMember(p.endOwner ?? p.owner).o;
        const kind = opt(plan, m, 'counterCorner');
        return kind === 'none' ? null : { kind, width: Math.max(0, opt(plan, m, 'counterCornerWidth')) };
      });
      if (off.pts.length < 3) continue;
      const shapeHoles: Vec2[][] = [];
      for (const inner of inners) {
        const pts = offsetLoop(inner.loop).pts;
        if (pts.length >= 3 && pointInPolygon(pts[0], off.pts)) shapeHoles.push(pts);
      }
      for (const h of holes) {
        const c = h.reduce((acc, p) => add(acc, scale(p, 1 / h.length)), { x: 0, y: 0 });
        if (pointInPolygon(c, off.pts)) shapeHoles.push(h);
      }
      for (const h of inserted) if (h.length >= 3 && h.every((p) => pointInPolygon(p, off.pts))) shapeHoles.push(h);
      run.shapes.push({ outer: off.pts, holes: shapeHoles });
      run.area += Math.abs(polygonArea(off.pts)) - shapeHoles.reduce((s, h) => s + Math.abs(polygonArea(h)), 0);
      outer.loop.forEach((p, i) => {
        if (!p.splash) return;
        const u = norm(sub(p.b, p.a));
        const n = { x: u.y, y: -u.x };
        const owner = ownerMember(p.owner);
        const seg = off.segs[i];
        for (const sp of splashSegments(env, seg.s, seg.e, n, opt(plan, owner.o, 'backsplash'), counterTop, p.wallId, opt(plan, owner.o, 'backsplashHeight'))) {
          run.splashes.push(sp);
          run.splashArea += dist(sp.a, sp.b) * sp.height;
        }
      });
    }
    if (run.shapes.length) runs.push(run);
  }
  return runs;
}

/**
 * The countertop overhang of a cabinet toward the outward normal n of an
 * edge: its uniform Overhang, or the per-side value (front, back, left,
 * right in the cabinet's own, unmirrored, terms) when it has them.
 */
export function overhangToward(plan: PlanData, o: PlacedObject, n: Vec2, role: EdgeRole): number {
  const uniform = Math.max(0, opt(plan, o, 'overhang'));
  const sides = propsOf(o).overhangSides;
  if (!sides || role === 'cut') return uniform;
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
  const along = dot(n, ux);
  const across = dot(n, uy);
  let key: 'front' | 'back' | 'left' | 'right';
  if (Math.abs(across) >= Math.abs(along)) key = across > 0 ? 'front' : 'back';
  else key = along > 0 !== !!o.mirrored ? 'right' : 'left';
  const v = sides[key];
  return v === undefined || v === null ? uniform : Math.max(0, v);
}

/** The run a cabinet belongs to, if any. */
export function runOf(runs: CounterRun[], objectId: string): CounterRun | undefined {
  return runs.find((r) => r.members.includes(objectId));
}
