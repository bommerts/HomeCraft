// Pure foundation generation (no DOM, no app): which of Floor 1's walls need
// a foundation under them, where the foundation walls go (aligned with the
// outer faces of the walls above), the slab footprint, the pier grid, and
// syncFoundation() which keeps the foundation level, its walls, its room
// tags and the plan's grade in step with Floor 1.

import {
  add,
  cross,
  detectFaces,
  dist,
  dot,
  labelPoint,
  lineIntersect,
  norm,
  perp,
  pointInPolygon,
  polygonArea,
  samePoint,
  scale,
  sub,
  teePoints,
  type RoomEdge,
  type Vec2,
} from '../../core/geometry';
import {
  addWallPieces,
  newId,
  nonRoomWallKinds,
  notifyWallEndSlide,
  restackLevels,
  wallDir,
  wallLength,
  type Level,
  type Opening,
  type PlanData,
  type Wall,
} from '../../core/model';
import { roomTypes } from '../../core/registry';
import {
  firstFloor,
  gradeFor,
  levelHeightFor,
  usesLevel,
  withDefaults,
  type FoundationSettings,
} from './model';

/** What is under a room of Floor 1: house (stem walls / basement / piers), garage (slab), nothing (decks, porches, courts). */
export type RoomSide = 'house' | 'garage' | 'none';

export interface SidedRoom {
  /** Polygon through the wall centerlines (positive area). */
  center: Vec2[];
  /** Polygon of the inside wall faces. */
  inner: Vec2[];
  wallIds: string[];
  /** The part of the wall each edge center[i] -> center[i + 1] runs along, and the face toward the room. */
  edges: RoomEdge[];
  side: RoomSide;
  tagId?: string;
}

/** The rooms on a level (detected from its walls, like PlanStore.rooms) with what goes under them. */
export function classifyRooms(d: PlanData, levelId: string): SidedRoom[] {
  const walls = d.walls.filter((w) => w.levelId === levelId && !nonRoomWallKinds.has(w.kind ?? 'wall'));
  if (walls.length < 3) return [];
  const faces = detectFaces(walls);
  const tags = d.roomTags.filter((t) => t.levelId === levelId);
  const used = new Set<string>();
  return faces.rooms.map((r) => {
    const tag = tags.find((t) => !used.has(t.id) && pointInPolygon(t.at, r.center));
    if (tag) used.add(tag.id);
    const kind = roomTypes.get(tag?.type ?? '')?.kind ?? 'interior';
    // Decks (exterior rooms) and porches carry their own platforms and supports (the decks feature).
    const side: RoomSide = kind === 'exterior' || kind === 'porch' ? 'none' : kind === 'garage' ? 'garage' : 'house';
    return { center: r.center, inner: r.inner, wallIds: r.wallIds, edges: r.edges, side, tagId: tag?.id };
  });
}

/** A stretch of a wall between its ends and the T-junctions along it, with what is under the room on each side. */
export interface SidedStretch {
  /** Along the wall from its end a (s0 < s1), and the centerline points there. */
  s0: number;
  s1: number;
  a: Vec2;
  b: Vec2;
  /** Under the room on the wall's left (perp of a -> b) and right; 'none' where no room is. */
  left: RoomSide;
  right: RoomSide;
}

/**
 * Per wall id, the stretches of a level's walls that bound `rooms` (cut
 * where other walls end on their middle, as the room edges run), in order
 * from end a. Chief keeps a wall whole at a T, so one wall can be exterior
 * along part of its length and a garage separator along the rest; a wall
 * split at the T is a stretch of its own, so both forms give the same.
 */
export function wallSides(d: PlanData, levelId: string, rooms: SidedRoom[]): Map<string, SidedStretch[]> {
  const walls = new Map(d.walls.filter((w) => w.levelId === levelId).map((w) => [w.id, w]));
  const out = new Map<string, SidedStretch[]>();
  for (const r of rooms) {
    for (const e of r.edges) {
      const w = walls.get(e.wallId);
      if (!w) continue;
      let list = out.get(w.id);
      if (!list) out.set(w.id, (list = []));
      let st = list.find((x) => Math.abs(x.s0 - e.s0) < 1e-6);
      if (!st) {
        const L = wallLength(w);
        const at = (s: number): Vec2 => (s < 1e-6 ? w.a : s > L - 1e-6 ? w.b : add(w.a, scale(wallDir(w), s)));
        st = { s0: e.s0, s1: e.s1, a: at(e.s0), b: at(e.s1), left: 'none', right: 'none' };
        list.push(st);
      }
      st[e.side] = r.side;
    }
  }
  for (const list of out.values()) list.sort((p, q) => p.s0 - q.s0);
  return out;
}

/**
 * Per wall id, where (along the wall from its end a, ascending) other walls
 * of `walls` end on its middle: the T-junctions Chief keeps a wall whole
 * through. A wall split at each T has none, so counting per stretch between
 * them (stretchSpans) gives the same for both.
 */
export function teeOffsets(walls: Wall[]): Map<string, number[]> {
  const out = new Map<string, number[]>();
  const byId = new Map(walls.map((w) => [w.id, w]));
  for (const [id, pts] of teePoints(walls)) {
    const w = byId.get(id)!;
    const u = wallDir(w);
    out.set(id, pts.map((p) => dot(sub(p, w.a), u)));
  }
  return out;
}

/** A wall's stretches [s0, s1] between its ends and the T offsets along it (teeOffsets). */
export function stretchSpans(w: Wall, tees: number[] | undefined): [number, number][] {
  const cuts = [0, ...(tees ?? []), wallLength(w)];
  return cuts.slice(1).map((s, i) => [cuts[i], s]);
}

/** A foundation line: the centerline of a foundation wall / beam. */
export interface FoundationSeg {
  a: Vec2;
  b: Vec2;
  /** One side is outside the building (else it separates a garage from the house). */
  exterior: boolean;
  /** One side is a garage. */
  garage: boolean;
}

interface RawSeg {
  /** Original joint points (Floor 1 wall ends) for the graph. */
  pa: Vec2;
  pb: Vec2;
  /** Unit direction pa -> pb and left normal. */
  u: Vec2;
  n: Vec2;
  /** Signed offset of the foundation centerline from the wall centerline, along n. */
  o: number;
  exterior: boolean;
  garage: boolean;
  /** Adjusted (joined) end points. */
  a?: Vec2;
  b?: Vec2;
}

const round3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });
const parallel = (u: Vec2, v: Vec2): boolean => Math.abs(cross(u, v)) < 1e-3;
const lineBase = (s: RawSeg): Vec2 => add(s.pa, scale(s.n, s.o));
/** Distance from point p to the infinite line of s. */
const offLine = (s: RawSeg, p: Vec2): number => Math.abs(dot(sub(p, lineBase(s)), s.n));

/**
 * Foundation centerlines under a level's walls. A wall gets a foundation
 * line when the rooms on its two sides differ (house / garage / outside):
 * against the outside the foundation's outer face lines up with the wall's
 * outer face (so a `thickness` foundation sits `thickness/2` inside it);
 * between a garage and the house it is centred under the wall. Each stretch
 * of a wall between the T's along it gets its own line (a wall whole at a
 * T gives the lines a wall split there gives). Lines are joined at corners
 * and T's, and straight runs are merged.
 */
export function foundationSegments(d: PlanData, levelId: string, thickness: number, opts: { exteriorOnly?: boolean; rooms?: SidedRoom[] } = {}): FoundationSeg[] {
  const rooms = opts.rooms ?? classifyRooms(d, levelId);
  if (!rooms.length) return [];
  const walls = new Map(d.walls.filter((w) => w.levelId === levelId).map((w) => [w.id, w]));
  const segs: RawSeg[] = [];
  for (const [id, stretches] of wallSides(d, levelId, rooms)) {
    const w = walls.get(id)!;
    const u = wallDir(w);
    const n = perp(u);
    for (const s of stretches) {
      if (s.left === s.right) {
        // An interior bearing wall marked for a footing: a line centred under it.
        if (s.left === 'house' && w.bearingFooting && !opts.exteriorOnly) segs.push({ pa: s.a, pb: s.b, u, n, o: 0, exterior: false, garage: false });
        continue;
      }
      const exterior = s.left === 'none' || s.right === 'none';
      if (opts.exteriorOnly && !exterior) continue;
      let o = 0;
      if (exterior) {
        const inward = s.left !== 'none' ? 1 : -1;
        o = inward * (thickness / 2 - w.thickness / 2);
      }
      segs.push({ pa: s.a, pb: s.b, u, n, o, exterior, garage: s.left === 'garage' || s.right === 'garage' });
    }
  }
  if (!segs.length) return [];

  // Straight runs (collinear walls joined end to end, e.g. a house wall that
  // continues as a garage separator, or walls of different thickness) share
  // one foundation line, so the foundation has no jogs: the longest exterior
  // member decides where the line goes.
  const parent = segs.map((_, i) => i);
  const root = (i: number): number => (parent[i] === i ? i : (parent[i] = root(parent[i])));
  const centerOff = (s: RawSeg, p: Vec2): number => Math.abs(dot(sub(p, s.pa), s.n));
  for (let i = 0; i < segs.length; i++) {
    for (let j = i + 1; j < segs.length; j++) {
      const s = segs[i];
      const t = segs[j];
      if (!parallel(s.u, t.u) || centerOff(s, t.pa) > 0.5 || centerOff(s, t.pb) > 0.5) continue;
      const touch = [s.pa, s.pb].some((p) => samePoint(p, t.pa) || samePoint(p, t.pb));
      if (touch) parent[root(i)] = root(j);
    }
  }
  const groups = new Map<number, RawSeg[]>();
  segs.forEach((s, i) => groups.set(root(i), [...(groups.get(root(i)) ?? []), s]));
  for (const g of groups.values()) {
    if (g.length < 2) continue;
    const len = (s: RawSeg): number => dist(s.pa, s.pb) + (s.exterior ? 1e6 : 0);
    const ref = g.reduce((m, s) => (len(s) > len(m) ? s : m));
    const base = lineBase(ref);
    for (const s of g) s.o = dot(sub(base, s.pa), s.n);
  }

  // Join the ends: segments meeting at a joint.
  const at = (p: Vec2, except: RawSeg): RawSeg[] => segs.filter((s) => s !== except && (samePoint(s.pa, p) || samePoint(s.pb, p)));
  const endAt = (s: RawSeg, P: Vec2): Vec2 => {
    const base = add(P, scale(s.n, s.o));
    const others = at(P, s);
    const crossing = others.filter((o) => !parallel(o.u, s.u));
    if (!crossing.length) return base;
    const mostPerpendicular = (list: RawSeg[]): RawSeg => list.reduce((m, o) => (Math.abs(cross(s.u, o.u)) > Math.abs(cross(s.u, m.u)) ? o : m));
    let partner: RawSeg;
    if (crossing.length < others.length) {
      // Part of a straight run with a wall meeting it (a T): end where that wall's line
      // crosses ours, so both halves of the run and the stem share one joint.
      partner = mostPerpendicular(crossing);
    } else if (crossing.length > 1) {
      // The stem of a T: meet the through line (two collinear segments), else the most perpendicular one.
      const through = crossing.find((o) => crossing.some((q) => q !== o && parallel(o.u, q.u)));
      partner = through ?? mostPerpendicular(crossing);
    } else partner = crossing[0];
    const p = lineIntersect(base, s.u, add(P, scale(partner.n, partner.o)), partner.u);
    const limit = 4 * Math.max(thickness, Math.abs(s.o), Math.abs(partner.o)) + 2;
    return p && dist(p, P) <= limit ? p : base;
  };
  for (const s of segs) {
    s.a = endAt(s, s.pa);
    s.b = endAt(s, s.pb);
  }

  // Merge straight runs through joints where nothing else meets.
  let merged = true;
  while (merged) {
    merged = false;
    outer: for (const s of segs) {
      for (const end of ['pa', 'pb'] as const) {
        const P = s[end];
        const others = at(P, s);
        if (others.length !== 1) continue;
        const o = others[0];
        if (!parallel(o.u, s.u) || offLine(s, o.a!) > 0.01 || offLine(s, o.b!) > 0.01 || o.exterior !== s.exterior) continue;
        // Far ends of both.
        const sFar = end === 'pa' ? { p: s.pb, q: s.b! } : { p: s.pa, q: s.a! };
        const oFar = samePoint(o.pa, P) ? { p: o.pb, q: o.b! } : { p: o.pa, q: o.a! };
        const pa = oFar.p;
        const pb = sFar.p;
        const u = norm(sub(pb, pa));
        const n = perp(u);
        const next: RawSeg = {
          pa,
          pb,
          u,
          n,
          o: dot(sub(sFar.q, pa), n),
          exterior: s.exterior,
          garage: s.garage || o.garage,
          a: oFar.q,
          b: sFar.q,
        };
        segs.splice(segs.indexOf(o), 1);
        segs.splice(segs.indexOf(s), 1, next);
        merged = true;
        break outer;
      }
    }
  }
  return segs
    .map((s) => ({ a: round3(s.a!), b: round3(s.b!), exterior: s.exterior, garage: s.garage }))
    .filter((s) => dist(s.a, s.b) >= 1);
}

/** Chain segments into closed loops (counter-clockwise, positive area). Open chains are dropped. */
export function chainLoops(segs: { a: Vec2; b: Vec2 }[]): Vec2[][] {
  const left = [...segs];
  const loops: Vec2[][] = [];
  while (left.length) {
    const first = left.shift()!;
    const loop = [first.a, first.b];
    let closed = false;
    for (let guard = 0; guard < 10000; guard++) {
      const tail = loop[loop.length - 1];
      if (loop.length > 2 && dist(tail, loop[0]) < 0.05) {
        loop.pop();
        closed = true;
        break;
      }
      const i = left.findIndex((s) => dist(s.a, tail) < 0.05 || dist(s.b, tail) < 0.05);
      if (i < 0) break;
      const s = left.splice(i, 1)[0];
      loop.push(dist(s.a, tail) < 0.05 ? s.b : s.a);
    }
    if (!closed || loop.length < 3) continue;
    // Drop collinear middle points.
    const clean = loop.filter((p, i) => {
      const prev = loop[(i - 1 + loop.length) % loop.length];
      const next = loop[(i + 1) % loop.length];
      return Math.abs(cross(sub(p, prev), sub(next, p))) > 1e-6 * Math.max(1, dist(prev, p) * dist(p, next));
    });
    if (clean.length < 3) continue;
    const area = polygonArea(clean);
    if (Math.abs(area) < 1) continue;
    loops.push(area < 0 ? clean.reverse() : clean);
  }
  return loops;
}

/**
 * The outline of the building on a level (outer faces of the walls around
 * the rooms that get a foundation), moved `inset` inward: inset 0 is the
 * slab edge, inset = footing width the inner edge of a thickened edge.
 */
export function footprintLoops(d: PlanData, levelId: string, inset: number, rooms?: SidedRoom[]): Vec2[][] {
  return chainLoops(foundationSegments(d, levelId, inset * 2, { exteriorOnly: true, rooms }));
}

// ---------------------------------------------------------------------------
// Piers and beams

export interface PierLayout {
  /** Beam centerlines: the perimeter beams and the girders across the building. */
  beams: { a: Vec2; b: Vec2 }[];
  /** Pier / post positions. */
  piers: Vec2[];
}

/** Intervals of the line {p : dot(p, v) = t} inside a polygon, as positions along u. */
export function scanIntervals(poly: Vec2[], u: Vec2, v: Vec2, t: number): [number, number][] {
  const xs: number[] = [];
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % n];
    const tp = dot(p, v);
    const tq = dot(q, v);
    if (tp > t === tq > t) continue;
    const k = (t - tp) / (tq - tp);
    xs.push(dot(p, u) + (dot(q, u) - dot(p, u)) * k);
  }
  xs.sort((a, b) => a - b);
  const out: [number, number][] = [];
  for (let i = 0; i + 1 < xs.length; i += 2) if (xs[i + 1] - xs[i] > 1e-6) out.push([xs[i], xs[i + 1]]);
  return out;
}

/** Positions along a segment: both ends (inset) and evenly in between at most `spacing` apart. */
export function spacedPoints(a: Vec2, b: Vec2, spacing: number, inset = 0): Vec2[] {
  const L = dist(a, b);
  if (L < 1e-6) return [{ ...a }];
  const u = scale(sub(b, a), 1 / L);
  const s0 = Math.min(inset, L / 2);
  const s1 = Math.max(L - inset, L / 2);
  const span = s1 - s0;
  const count = Math.max(1, Math.ceil(span / Math.max(spacing, 1) - 1e-9));
  const out: Vec2[] = [];
  for (let k = 0; k <= count; k++) out.push(add(a, scale(u, s0 + (span * k) / count)));
  if (span < 1e-6) out.length = 1;
  return out;
}

/**
 * Piers under the building: beams along the foundation lines (outer faces
 * aligned with the walls above), girders across the footprint at most
 * `spacing` apart, and piers along every beam at most `spacing` apart.
 */
export function pierLayout(lines: FoundationSeg[], footprint: Vec2[][], spacing: number, beamWidth: number): PierLayout {
  const beams: { a: Vec2; b: Vec2 }[] = lines.map((s) => ({ a: s.a, b: s.b }));
  if (!lines.length) return { beams, piers: [] };
  // Girders run along the longest perimeter line.
  const longest = lines.reduce((m, s) => (dist(s.a, s.b) > dist(m.a, m.b) ? s : m));
  const u = norm(sub(longest.b, longest.a));
  const v = perp(u);
  for (const loop of footprint) {
    const ts = loop.map((p) => dot(p, v));
    const lo = Math.min(...ts) + beamWidth / 2;
    const hi = Math.max(...ts) - beamWidth / 2;
    const span = hi - lo;
    const m = Math.ceil(span / Math.max(spacing, 24) - 1e-9);
    for (let k = 1; k < m; k++) {
      const t = lo + (span * k) / m;
      for (const [s0, s1] of scanIntervals(loop, u, v, t)) {
        const a = add(scale(u, s0 + beamWidth / 2), scale(v, t));
        const b = add(scale(u, s1 - beamWidth / 2), scale(v, t));
        if (dist(a, b) > 12) beams.push({ a: round3(a), b: round3(b) });
      }
    }
  }
  const piers: Vec2[] = [];
  const addPier = (p: Vec2): void => {
    if (!piers.some((q) => dist(p, q) < 12)) piers.push(round3(p));
  };
  for (const b of beams) for (const p of spacedPoints(b.a, b.b, spacing)) addPier(p);
  return { beams, piers };
}

// ---------------------------------------------------------------------------
// Keeping the plan in step with the foundation settings

/**
 * Walls on `levelId` that together exactly cover segment a-b (collinear, end
 * to end), or null; with `joint`, only walls meeting where it allows.
 */
function coveringWalls(walls: Wall[], a: Vec2, b: Vec2, joint?: (p: Vec2) => boolean): Wall[] | null {
  const L = dist(a, b);
  if (L < 1e-6) return null;
  const u = scale(sub(b, a), 1 / L);
  const n = perp(u);
  const tol = 0.05;
  const parts = walls
    .filter((w) => Math.abs(dot(sub(w.a, a), n)) < tol && Math.abs(dot(sub(w.b, a), n)) < tol)
    .map((w) => {
      const t0 = dot(sub(w.a, a), u);
      const t1 = dot(sub(w.b, a), u);
      return { w, lo: Math.min(t0, t1), hi: Math.max(t0, t1) };
    })
    .filter((p) => p.lo > -tol && p.hi < L + tol)
    .sort((p, q) => p.lo - q.lo);
  if (!parts.length) return null;
  let cur = 0;
  for (const p of parts) {
    if (Math.abs(p.lo - cur) > tol) return null;
    if (joint && p !== parts[0] && !joint(add(a, scale(u, p.lo)))) return null;
    cur = p.hi;
  }
  return Math.abs(cur - L) <= tol ? parts.map((p) => p.w) : null;
}

/**
 * Foundation lines joined through the T's along them, as Chief keeps a wall
 * whole where another wall's end meets its middle: two collinear lines
 * meeting end to end where other lines end, all from one side, become one
 * line (never where lines meet from both sides). Each keeps the direction
 * of the first line.
 */
export function wholeRuns(segs: FoundationSeg[]): FoundationSeg[] {
  return straightRuns(segs).map((r) => r.line);
}

/** A straight run of foundation lines (wholeRuns) and the lines of `segs` it joins, in order from its end a. */
interface StraightRun {
  line: FoundationSeg;
  parts: FoundationSeg[];
}

function straightRuns(segs: FoundationSeg[]): StraightRun[] {
  const out: StraightRun[] = segs.map((s) => ({ line: { ...s }, parts: [s] }));
  const ends = (s: FoundationSeg, P: Vec2): boolean => samePoint(s.a, P) || samePoint(s.b, P);
  let merged = true;
  while (merged) {
    merged = false;
    outer: for (const r of out) {
      const s = r.line;
      const u = norm(sub(s.b, s.a));
      const n = perp(u);
      for (const P of [s.a, s.b]) {
        const there = out.filter((o) => o !== r && ends(o.line, P));
        const run = there.filter((o) => parallel(u, norm(sub(o.line.b, o.line.a))) && Math.abs(dot(sub(o.line.a, s.a), n)) < 0.01 && Math.abs(dot(sub(o.line.b, s.a), n)) < 0.01);
        if (run.length !== 1 || run.length === there.length) continue;
        const o = run[0];
        const oFar = samePoint(o.line.a, P) ? o.line.b : o.line.a;
        if (dot(sub(oFar, P), sub(P === s.b ? s.a : s.b, P)) >= 0) continue;
        // The far ends of the stems: all on one side of the line.
        const sides = there.filter((x) => x !== o).map((x) => Math.sign(dot(sub(samePoint(x.line.a, P) ? x.line.b : x.line.a, P), n)));
        if (sides.some((k) => k === 0 || k !== sides[0])) continue;
        const next: FoundationSeg = P === s.b ? { ...s, b: oFar } : { ...s, a: oFar };
        next.exterior = s.exterior || o.line.exterior;
        next.garage = s.garage || o.line.garage;
        out.splice(out.indexOf(o), 1);
        out.splice(out.indexOf(r), 1, { line: next, parts: [...r.parts, ...o.parts] });
        merged = true;
        break outer;
      }
    }
  }
  for (const { line, parts } of out) {
    const u = norm(sub(line.b, line.a));
    const at = (s: FoundationSeg): number => dot(sub(add(s.a, s.b), scale(line.a, 2)), u);
    parts.sort((p, q) => at(p) - at(q));
  }
  return out;
}

/** A foundation wall's own Foundation panel settings (footing and sill plate). */
export const WALL_FOUNDATION_KEYS = ['footing', 'footingWidth', 'footingDepth', 'footingOffset', 'footingAlign', 'sillPlate', 'sillWidth', 'sillHeight', 'sillCount'] as const;

/**
 * Copy the Foundation panel settings of the old wall `w` replaces onto `w`:
 * the nearest parallel old wall beside its middle (collinear when the wall
 * was split, a little way off when Floor 1's wall above was moved), so a
 * generated stem wall keeps its footing and sill when Floor 1 changes.
 */
export function carryFoundationSettings(w: Wall, old: Wall[]): void {
  const L = wallLength(w);
  if (L < 1e-6) return;
  const u = wallDir(w);
  const mid = add(w.a, scale(u, L / 2));
  let src: Wall | null = null;
  let best = 60;
  for (const o of old) {
    const ol = wallLength(o);
    if (ol < 1e-6 || Math.abs(cross(u, wallDir(o))) > 1e-3) continue;
    const t = dot(sub(mid, o.a), wallDir(o));
    if (t < -0.5 || t > ol + 0.5) continue;
    const off = Math.abs(dot(sub(mid, o.a), perp(wallDir(o))));
    if (off < best) {
      best = off;
      src = o;
    }
  }
  if (!src) return;
  const from = src as unknown as Record<string, unknown>;
  const to = w as unknown as Record<string, unknown>;
  for (const k of WALL_FOUNDATION_KEYS) if (from[k] !== undefined && to[k] === undefined) to[k] = from[k];
}

/** How far walls w and o run along the same line together (0 when they are not on one line). */
function sharedLength(w: Wall, o: Wall): number {
  const L = wallLength(w);
  if (L < 1e-6 || wallLength(o) < 1e-6) return 0;
  const u = wallDir(w);
  const n = perp(u);
  if (!parallel(u, wallDir(o)) || Math.abs(dot(sub(o.a, w.a), n)) > 0.05 || Math.abs(dot(sub(o.b, w.a), n)) > 0.05) return 0;
  const [t0, t1] = [dot(sub(o.a, w.a), u), dot(sub(o.b, w.a), u)];
  return Math.max(0, Math.min(L, Math.max(t0, t1)) - Math.max(0, Math.min(t0, t1)));
}

/**
 * Make the foundation level's generated walls match `segs`; returns true if
 * walls changed. A line keeps the walls that cover it (however they are cut
 * along it). Walls kept whole through the T's of a straight run (wholeRuns)
 * cover several of its lines, and are kept when they meet only where lines
 * or other walls end, never at a cut left where a T was. Lines no walls
 * cover get new walls, one per stretch of a run (whole through its T's),
 * each taking the id of a replaced wall along it (what features measure
 * from that wall's end a stays where it was). Doors and windows of
 * replaced walls move to the new wall at the same spot, or go with the wall.
 */
function syncWalls(d: PlanData, level: Level, segs: FoundationSeg[], f: FoundationSettings): boolean {
  const T = f.wallThickness;
  const H = level.height;
  const auto = d.walls.filter((w) => w.levelId === level.id && w.foundationAuto);
  const used = new Set<string>();
  const cover = (a: Vec2, b: Vec2, joint?: (p: Vec2) => boolean): boolean => {
    const walls = coveringWalls(
      auto.filter((w) => !used.has(w.id)),
      a,
      b,
      joint,
    );
    for (const w of walls ?? []) used.add(w.id);
    return !!walls;
  };
  const covered = new Set(segs.filter((s) => cover(s.a, s.b)));
  const ends = [...segs, ...d.walls.filter((w) => w.levelId === level.id && !w.foundationAuto)].flatMap((s) => [s.a, s.b]);
  const live = (p: Vec2): boolean => ends.some((q) => dist(p, q) < 0.05);
  const missing: FoundationSeg[] = [];
  for (const { line, parts } of straightRuns(segs)) {
    const u = norm(sub(line.b, line.a));
    const first = (s: FoundationSeg): Vec2 => (dot(sub(s.b, s.a), u) > 0 ? s.a : s.b);
    const last = (s: FoundationSeg): Vec2 => (dot(sub(s.b, s.a), u) > 0 ? s.b : s.a);
    let gap: FoundationSeg[] = [];
    const build = (): void => {
      if (gap.length > 1) missing.push({ ...line, a: first(gap[0]), b: last(gap[gap.length - 1]) });
      else missing.push(...gap);
      gap = [];
    };
    for (let i = 0; i < parts.length; ) {
      let j = i;
      if (!covered.has(parts[i])) {
        // The most lines from here that walls cover whole.
        while (j + 1 < parts.length && !covered.has(parts[j + 1])) j++;
        while (j > i && !cover(first(parts[i]), last(parts[j]), live)) j--;
        if (j === i) {
          gap.push(parts[i++]);
          continue;
        }
      }
      build();
      i = j + 1;
    }
    build();
  }
  for (const w of auto) {
    if (!used.has(w.id)) continue;
    if (w.thickness !== T) w.thickness = T;
    if (w.height !== H) w.height = H;
    if (w.kind !== 'foundation') w.kind = 'foundation';
  }
  const removed = new Set(auto.filter((w) => !used.has(w.id)).map((w) => w.id));
  if (!removed.size && !missing.length) return false;
  // Doors and windows in replaced walls move to the new wall at the same spot (below).
  const orphans: { o: Opening; at: Vec2 }[] = [];
  for (const o of d.openings) {
    const w = removed.has(o.wallId) ? d.walls.find((x) => x.id === o.wallId) : undefined;
    if (w) orphans.push({ o, at: add(w.a, scale(wallDir(w), o.offset)) });
  }
  const gone = d.walls.filter((w) => removed.has(w.id));
  d.walls = d.walls.filter((w) => !removed.has(w.id));
  const before = new Set(d.walls.map((w) => w.id));
  const taken = new Set<Wall>();
  for (const s of missing) {
    for (const w of addWallPieces(d, level.id, s.a, s.b, T, H, { kind: 'foundation', foundationAuto: true }, { merge: false })) {
      // The replaced wall running along it furthest goes on as the new one (its id, so its paint, and its
      // direction): a wall whole through the T's of a run is kept when part of the run changes, as its pieces were.
      let old: Wall | null = null;
      let most = 1;
      for (const g of gone) {
        const t = taken.has(g) ? 0 : sharedLength(g, w);
        if (t > most) [old, most] = [g, t];
      }
      if (!old) continue;
      taken.add(old);
      w.id = old.id;
      if (dot(sub(old.b, old.a), sub(w.b, w.a)) < 0) [w.a, w.b] = [w.b, w.a];
      // Its end a may be somewhere else: what features measure from it (wall material regions, dimension
      // points) stays where it was in plan, as for a T stem sliding with its host.
      const shift = Math.round(dot(sub(old.a, w.a), wallDir(w)) * 1000) / 1000;
      if (shift) notifyWallEndSlide(d, w.id, shift);
      carryFoundationSettings(w, [old]);
    }
  }
  // A replaced wall's Foundation panel settings carry over to the new walls along it.
  for (const w of d.walls) if (w.levelId === level.id && !before.has(w.id)) carryFoundationSettings(w, gone);
  // One no new wall runs past is dropped, also when its wall's id goes on (a run that got shorter).
  const lost = new Set<Opening>();
  for (const { o, at } of orphans) {
    let best: { w: Wall; dd: number } | null = null;
    for (const w of d.walls) {
      if (w.levelId !== level.id) continue;
      const u = wallDir(w);
      const t = dot(sub(at, w.a), u);
      if (t < 0 || t > wallLength(w)) continue;
      const dd = Math.abs(dot(sub(at, w.a), perp(u)));
      if (dd < 12 && (!best || dd < best.dd)) best = { w, dd };
    }
    if (best) {
      o.wallId = best.w.id;
      o.offset = dot(sub(at, best.w.a), wallDir(best.w));
    } else lost.add(o);
  }
  const ids = new Set(d.walls.map((w) => w.id));
  d.openings = d.openings.filter((o) => ids.has(o.wallId) && !lost.has(o));
  return true;
}

/** Remove room tags (and their painted surfaces). */
function dropTags(d: PlanData, which: (t: PlanData['roomTags'][number]) => boolean): void {
  const gone = d.roomTags.filter(which);
  if (!gone.length) return;
  const ids = new Set(gone.map((t) => t.id));
  d.roomTags = d.roomTags.filter((t) => !ids.has(t.id));
  for (const k of Object.keys(d.materials)) if (ids.has(k.slice(0, k.indexOf(':')))) delete d.materials[k];
}

/** Default floor material of a generated foundation room. */
export function foundationRoomFloor(type: FoundationSettings['type'], underGarage: boolean): string {
  return underGarage || type !== 'basement' ? 'gravel' : 'concrete';
}

/** Name the rooms of the foundation level (Crawl Space / Basement / Garage Slab) and give them floors. */
function syncTags(d: PlanData, level: Level, f: FoundationSettings, floor1Rooms: SidedRoom[]): void {
  const rooms = classifyRooms(d, level.id);
  const garages = floor1Rooms.filter((r) => r.side === 'garage');
  // Tags we made earlier that no longer sit in a room are dropped.
  dropTags(d, (t) => t.levelId === level.id && !!t.foundationAuto && !rooms.some((r) => pointInPolygon(t.at, r.center)));
  for (const r of rooms) {
    const p = labelPoint(r.inner);
    const underGarage = garages.some((g) => pointInPolygon(p, g.center));
    let tag = d.roomTags.find((t) => t.levelId === level.id && pointInPolygon(t.at, r.center));
    if (tag && !tag.foundationAuto) continue;
    const created = !tag;
    if (!tag) {
      tag = { id: newId('r'), levelId: level.id, at: { x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 }, foundationAuto: true };
      d.roomTags.push(tag);
    }
    const name = underGarage ? 'Garage Slab' : f.type === 'basement' ? 'Basement' : undefined;
    const type = !underGarage && f.type === 'crawlspace' ? 'crawlspace' : undefined;
    const before = `${tag.name ?? ''}|${tag.type ?? ''}`;
    if (name) tag.name = name;
    else delete tag.name;
    if (type) tag.type = type;
    else delete tag.type;
    if (created || before !== `${tag.name ?? ''}|${tag.type ?? ''}`) d.materials[`${tag.id}:floor`] = foundationRoomFloor(f.type, underGarage);
  }
}

/** Set (or clear) the plan's finished grade for the foundation. */
function syncGrade(d: PlanData, f: FoundationSettings, floor1: Level, exists: boolean): void {
  if (!f.gradeAuto) d.settings.grade = f.grade;
  else if (f.built && exists) d.settings.grade = Math.round(gradeFor(f, floor1.floorThickness) * 1000) / 1000;
  else delete d.settings.grade;
}

/**
 * Bring the plan in line with plan.foundation: create or update the
 * foundation level below Floor 1, regenerate its foundation walls (keeping
 * walls that already match, with their openings and painted faces), name its
 * rooms, and set the grade. Runs after every edit while auto rebuild is on
 * (registerNormalizer) and when Build Foundation is applied (`force`).
 * Never removes levels (see applyFoundation).
 */
export function syncFoundation(d: PlanData, opts: { force?: boolean } = {}): void {
  if (!d.foundation) return;
  const f = d.foundation;
  const floor1 = firstFloor(d);
  if (!floor1) return;
  if (!f.built) {
    if (f.gradeAuto) delete d.settings.grade;
    else d.settings.grade = f.grade;
    return;
  }
  let level = f.levelId ? d.levels.find((l) => l.id === f.levelId) : undefined;
  if (f.levelId && !level && usesLevel(f.type) && !opts.force) {
    // The foundation floor was deleted: so was the foundation.
    f.built = false;
    delete f.levelId;
    syncGrade(d, f, floor1, false);
    return;
  }
  const rooms = classifyRooms(d, floor1.id);
  const hasRooms = rooms.some((r) => r.side !== 'none');
  if (!usesLevel(f.type)) {
    // Slab: nothing lives on a foundation level; drop walls we generated there.
    if (level) d.walls = d.walls.filter((w) => !(w.levelId === level!.id && w.foundationAuto));
    syncGrade(d, f, floor1, hasRooms);
    return;
  }
  if (level && !opts.force) {
    // The level's height was edited (Floor Settings / properties): that is the new stem height.
    const want = levelHeightFor(f);
    if (Math.abs(level.height - want) > 1e-6) {
      if (f.type === 'basement') f.basementHeight = level.height;
      else if (f.type === 'piers') f.pierHeight = level.height;
      else f.stemHeight = level.height;
    }
  }
  const segs = f.type === 'piers' ? [] : foundationSegments(d, floor1.id, f.wallThickness, { rooms });
  let created = false;
  if (!level) {
    if (!hasRooms) {
      syncGrade(d, f, floor1, false);
      return;
    }
    level = { id: newId('L'), name: 'Foundation', height: levelHeightFor(f), floorThickness: f.slabThickness, kind: 'basement', elevation: 0 };
    d.levels.splice(d.levels.indexOf(floor1), 0, level);
    f.levelId = level.id;
    created = true;
  }
  const H = levelHeightFor(f);
  if (level.height !== H) level.height = H;
  if (level.kind !== 'basement') level.kind = 'basement';
  restackLevels(d.levels);
  const changed = syncWalls(d, level, segs, f);
  if (changed || created || opts.force) syncTags(d, level, f, rooms);
  syncGrade(d, f, floor1, true);
}

/**
 * Apply new foundation settings inside a commit (Build Foundation dialog,
 * properties, defaults): store them, remove the foundation level when the
 * new type doesn't use one (or the foundation is deleted), adopt an existing
 * level below Floor 1 when building on a plan that has one, and rebuild.
 */
export function applyFoundation(d: PlanData, next: FoundationSettings): void {
  const prev = d.foundation;
  const f = withDefaults(next);
  const floor1 = firstFloor(d);
  const oldLevel = prev?.levelId ? d.levels.find((l) => l.id === prev.levelId) : undefined;
  if (!f.built || !usesLevel(f.type)) {
    if (oldLevel) d.levels = d.levels.filter((l) => l !== oldLevel);
    delete f.levelId;
  } else if (oldLevel) {
    f.levelId = oldLevel.id;
    if (prev?.type !== f.type) {
      // Rooms we named for the old type are named afresh for the new one.
      dropTags(d, (t) => t.levelId === oldLevel.id && !!t.foundationAuto);
    }
  } else if (floor1) {
    const below = d.levels[d.levels.indexOf(floor1) - 1];
    if (below) f.levelId = below.id;
    else delete f.levelId;
  }
  d.foundation = f;
  restackLevels(d.levels);
  syncFoundation(d, { force: true });
}

/** Delete the foundation (inside a commit): its level goes; the settings stay for the next build. */
export function removeFoundation(d: PlanData): void {
  if (!d.foundation) return;
  applyFoundation(d, { ...d.foundation, built: false, auto: false });
}
