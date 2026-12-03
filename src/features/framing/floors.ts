// Floor and ceiling framing, the Chief Architect way: every floor level has
// one floor platform (its rooms with a floor, framed on the level below) and
// one ceiling platform (its rooms with nothing above them and no roof
// trusses). A platform is divided into bays by its supports — the exterior
// walls, interior walls specified as Bearing Walls, Floor/Ceiling Beams and
// Bearing Lines of the level it is framed on — and by changes in ceiling
// height. Joists in a bay run the way a Joist Direction line drawn in it
// says, else the way that gives the shortest span; they cross non-bearing
// walls, and lap 8" (or butt) where they meet a support. Floors also get rim
// joists, blocking at mid-span, trimmers and headers around floor holes
// (stairwells) and a subfloor outline.

import { add, dot, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, PlanStore, Room } from '../../core/model';
import { roomKind, wallKindOf } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { autoJoistSize, LUMBER, lumber } from './lumber';
import { at3, UP, type DirectionNote, type Member, type MemberGroup, type MemberRole, type Platform } from './members';
import { linesOf, type FramingLine } from './objects';
import {
  ccw,
  clipLine,
  insidePoint,
  offsetEdges,
  outwardNormal,
  segDist,
  sharedLength,
  splitAlong,
  subtractIntervals,
  layoutPositions,
  type EdgeKind,
  type Interval,
  type TaggedPoly,
} from './poly';
import { platformSettings, type FramingSettings, type PlatformSettings } from './settings';
import { isFramedWall, isStructuralUnframed, pieceStarts, wallStrip, wallTopAt } from './walls';

export const SUBFLOOR = 0.75;
/** Joists lap 8" centred over a support (Chief). */
export const LAP = 8;

/** Joist size for a level's floor structure. */
export function floorJoistSize(s: FramingSettings, level: Level): string {
  const size = platformSettings(s, level, 'floor').size;
  return size !== 'auto' && LUMBER[size] ? size : autoJoistSize(level.floorThickness, SUBFLOOR);
}

/** Does this level's floor get a framed platform? */
export function hasFloorFraming(store: PlanStore, level: Level, s: FramingSettings): boolean {
  if (store.levelBelow(level.id)) return true;
  // A foundation or basement at the bottom of the plan stands on a slab, whatever Build floor framing says.
  if (level.kind !== 'floor') return false;
  if (s.frameFirstFloor === 'yes') return true;
  if (s.frameFirstFloor === 'no') return false;
  // Lowest level: framed over a crawlspace when finished grade is below the floor structure.
  return gradeOf(store.data.settings) < level.elevation - level.floorThickness + 0.5;
}

/** Distance from a wall's centreline to the outer face of its stud layer, toward `out`. */
function framingOuter(store: PlanStore, wallId: string, out: Vec2, exterior: Set<string>, s: FramingSettings): number | null {
  const w = store.wall(wallId);
  if (!w) return null;
  if (!isFramedWall(store.data, w)) return w.thickness / 2;
  const st = wallStrip(store.data, w, exterior.has(w.id), s);
  return dot(st.n, out) * st.c + st.depth / 2;
}

/**
 * Does room edge i (center[i] -> center[i + 1]) run along an exterior stretch
 * of its wall? A wall a wing or garage tees into is exterior along part of
 * its length only (store.exteriorStretches).
 */
function exteriorEdge(store: PlanStore, room: Room, i: number): boolean {
  const e = room.edges[i];
  if (!e) return false;
  const mid = (e.s0 + e.s1) / 2;
  return (store.exteriorStretches(room.levelId).get(e.wallId) ?? []).some((x) => x.s0 - 0.01 <= mid && mid <= x.s1 + 0.01);
}

/**
 * A room's centreline polygon (positive area) with, per edge, whether it runs
 * along an exterior stretch and the offset of that wall's framing outer face
 * (`exterior`: the walls exterior anywhere, framed as exterior walls).
 */
function roomEdges(store: PlanStore, room: Room, exterior: Set<string>, s: FramingSettings): { poly: Vec2[]; outs: Vec2[]; ext: boolean[]; fo: number[] } {
  const center = room.center;
  const poly = ccw(center);
  const reversed = poly !== center;
  // Edge i runs poly[i] -> poly[i+1] and lies on wall room.wallIds[i]. After
  // reversing the vertex order it was edge (n - 2 - i) of the original.
  const n = poly.length;
  const edgeIndex = (i: number): number => (reversed ? (n - 2 - i + 2 * n) % n : i);
  const edgeWall = (i: number): string | undefined => room.wallIds[edgeIndex(i)];
  const outs = poly.map((_, i) => outwardNormal(poly, i));
  const ext = poly.map((_, i) => !!edgeWall(i) && exteriorEdge(store, room, edgeIndex(i)));
  const fo = poly.map((_, i) => {
    const id = edgeWall(i);
    if (!id || !ext[i]) return 0;
    return framingOuter(store, id, outs[i], exterior, s) ?? 0;
  });
  return { poly, outs, ext, fo };
}

/**
 * The tops of the walls around a room, each where a piece of the room's edge
 * along it starts (a raked wall slopes): the heights the pieces of the wall
 * split at its T's would have.
 */
function roomWallTops(store: PlanStore, room: Room): number[] {
  const out: number[] = [];
  room.wallIds.forEach((id, i) => {
    const w = store.wall(id);
    const e = room.edges[i];
    if (w) for (const s of e ? pieceStarts(store, w, e.s0, e.s1) : [0]) out.push(wallTopAt(w, s));
  });
  return out;
}

/** A room's floor outline: its centreline polygon pushed out to the framing's outer face at exterior walls. */
export function roomOutline(store: PlanStore, room: Room, exterior: Set<string>, s: FramingSettings): Vec2[] {
  return roomRegion(store, room, exterior, s).poly;
}

/** The outline as a tagged polygon: exterior edges at the framing's outer face, interior edges on wall centres. */
function roomRegion(store: PlanStore, room: Room, exterior: Set<string>, s: FramingSettings): TaggedPoly {
  const { poly, ext, fo } = roomEdges(store, room, exterior, s);
  return {
    poly: offsetEdges(
      poly,
      poly.map((_, i) => (ext[i] ? fo[i] : 0)),
    ),
    tags: ext.map((e): EdgeKind => (e ? 'ext' : 'int')),
  };
}

// ---------------------------------------------------------------------------
// Supports

/** Something joists bear on part-way across a platform. */
export interface Support {
  a: Vec2;
  b: Vec2;
  width: number;
}

/**
 * The supports on a level: exterior walls (where they face outside, not
 * beside a wing or garage teeing into them), Bearing Walls, foundation
 * walls, beams and Bearing Lines.
 */
export function supportsOn(store: PlanStore, levelId: string): Support[] {
  const d = store.data;
  const out: Support[] = [];
  const exterior = store.exteriorStretches(levelId);
  for (const w of store.wallsOn(levelId)) {
    const kind = wallKindOf(w);
    if (kind.boundsRooms === false && !w.bearing) continue;
    if (w.bearing || isStructuralUnframed(d, w)) out.push({ a: w.a, b: w.b, width: w.thickness });
    else for (const x of exterior.get(w.id) ?? []) out.push({ a: x.a, b: x.b, width: w.thickness });
  }
  for (const bm of d.beams ?? []) if (bm.levelId === levelId) out.push({ a: bm.a, b: bm.b, width: bm.width });
  for (const l of linesOf(d)) if (l.kind === 'bearing-line' && l.levelId === levelId) out.push({ a: l.a, b: l.b, width: 0 });
  return mergeCollinear(out.filter((x) => Math.hypot(x.b.x - x.a.x, x.b.y - x.a.y) > 1));
}

/** Join supports that continue each other in a straight line (the pieces of a wall split where others meet it, or by Add Break). */
export function mergeCollinear(list: Support[]): Support[] {
  const out = list.map((x) => ({ ...x }));
  for (let i = 0; i < out.length; i++) {
    let grew = true;
    while (grew) {
      grew = false;
      const A = out[i];
      const u = norm(sub(A.b, A.a));
      const a1 = dot(sub(A.b, A.a), u);
      for (let j = i + 1; j < out.length; j++) {
        const B = out[j];
        if (Math.abs(u.x * (B.a.y - A.a.y) - u.y * (B.a.x - A.a.x)) > 0.5) continue;
        if (Math.abs(u.x * (B.b.y - A.a.y) - u.y * (B.b.x - A.a.x)) > 0.5) continue;
        const tA = (B.a.x - A.a.x) * u.x + (B.a.y - A.a.y) * u.y;
        const tB = (B.b.x - A.a.x) * u.x + (B.b.y - A.a.y) * u.y;
        const b0 = tA < tB ? tA : tB;
        const b1 = tA < tB ? tB : tA;
        if (b0 > a1 + 0.5 || b1 < -0.5) continue;
        const lo = b0 < 0 ? b0 : 0;
        const hi = b1 > a1 ? b1 : a1;
        out[i] = { a: add(A.a, scale(u, lo)), b: add(A.a, scale(u, hi)), width: Math.max(A.width, B.width) };
        out.splice(j, 1);
        grew = true;
        break;
      }
    }
  }
  return out;
}

/** The Framing Reference Marker that lays out framing on a level: its own (first placed), else Floor 1's. */
export function referenceMarker(store: PlanStore, levelId: string): Vec2 | null {
  const markers = linesOf(store.data).filter((l) => l.kind === 'reference-marker');
  const own = markers.find((m) => m.levelId === levelId);
  if (own) return own.a;
  const first = store.data.levels.find((l) => l.kind === 'floor');
  return markers.find((m) => m.levelId === first?.id)?.a ?? null;
}

// ---------------------------------------------------------------------------
// Platforms

interface Region extends TaggedPoly {
  roomId: string;
  /**
   * Where joists go. Floors: the underside of the floor structure (y0) and
   * of the subfloor (y1) — joists hang from the subfloor, deep ones sit on the
   * underside. Ceilings: the ceiling height the joists sit on (y0 = y1).
   */
  y0: number;
  y1: number;
}

/** Bottom of a joist of `depth` in a region. */
const joistBottom = (kind: 'floor' | 'ceiling', r: Pick<Region, 'y0' | 'y1'>, depth: number): number => (kind === 'floor' ? Math.max(r.y1 - depth, r.y0) : r.y0);

interface Piece extends TaggedPoly {
  region: Region;
}

export interface PlatformInput {
  store: PlanStore;
  kind: 'floor' | 'ceiling';
  /** The level whose floor / ceiling this is (owner) and the level whose plan shows it. */
  levelId: string;
  planLevelId: string;
  regions: Region[];
  supports: Support[];
  /** Joist Direction lines on the plan level. */
  directions: FramingLine[];
  ps: PlatformSettings;
  /** Resolved joist size (no 'auto'). */
  size: string;
  /** Layout origin (Framing Reference Marker) when the platform uses one. */
  reference: Vec2 | null;
  holes: Vec2[][];
}

export interface Bay {
  pieces: Piece[];
  dir: Vec2;
  size: string;
  spacing: number;
  jd?: FramingLine;
  /** Longest joist run in the bay (plan inches). */
  span: number;
}

interface Run {
  t0: number;
  t1: number;
  /** What each end meets ('cut' = a support it laps or butts over; null = a hole or partial support). */
  k0: EdgeKind | null;
  k1: EdgeKind | null;
}

const EPS_MERGE = 0.6;

/** The joist runs along a line across a bay's pieces: merged across non-bearing walls. */
function runsAlong(polys: TaggedPoly[], origin: Vec2, dir: Vec2): Run[] {
  const raw: Run[] = [];
  for (const p of polys) {
    for (const iv of clipLine(origin, dir, p.poly)) raw.push({ t0: iv.t0, t1: iv.t1, k0: iv.e0 >= 0 ? p.tags[iv.e0] : null, k1: iv.e1 >= 0 ? p.tags[iv.e1] : null });
  }
  raw.sort((a, b) => a.t0 - b.t0);
  const out: Run[] = [];
  for (const r of raw) {
    const last = out[out.length - 1];
    if (last && r.t0 <= last.t1 + EPS_MERGE) {
      if (r.t1 > last.t1) {
        last.t1 = r.t1;
        last.k1 = r.k1;
      }
    } else out.push({ ...r });
  }
  return out;
}

/** Where supports cross a run part-way (not along its ends): parameters along the line. */
function crossings(origin: Vec2, dir: Vec2, run: Run, supports: Support[]): number[] {
  const out: number[] = [];
  for (const sp of supports) {
    const e = sub(sp.b, sp.a);
    const L = Math.hypot(e.x, e.y);
    const u = scale(e, 1 / L);
    // Supports nearly parallel to the joists don't carry them.
    if (Math.abs(dir.x * u.y - dir.y * u.x) < 0.42) continue;
    const den = dir.x * e.y - dir.y * e.x;
    const w0 = sub(sp.a, origin);
    const t = (w0.x * e.y - w0.y * e.x) / den;
    const k = (w0.x * dir.y - w0.y * dir.x) / den;
    if (k * L < -2 || k * L > L + 2) continue;
    // Walls under the run's ends (a rim over an exterior wall) are where it already ends.
    const clear = sp.width / 2 + 3;
    if (t > run.t0 + clear && t < run.t1 - clear && out.every((x) => Math.abs(x - t) > 1)) out.push(t);
  }
  return out.sort((a, b) => a - b);
}

/** Candidate joist directions for a bay: its main edge directions and their perpendiculars. */
function candidateDirs(pieces: Piece[]): Vec2[] {
  const buckets: { a: number; w: number }[] = [];
  for (const p of pieces) {
    for (let i = 0; i < p.poly.length; i++) {
      const q = p.poly[i];
      const r = p.poly[(i + 1) % p.poly.length];
      const len = Math.hypot(r.x - q.x, r.y - q.y);
      if (len < 6) continue;
      let a = Math.atan2(r.y - q.y, r.x - q.x);
      a = ((a % Math.PI) + Math.PI) % Math.PI;
      const hit = buckets.find((b) => Math.abs(b.a - a) < 0.05 || Math.abs(b.a - a) > Math.PI - 0.05);
      if (hit) hit.w += len;
      else buckets.push({ a, w: len });
    }
  }
  buckets.sort((x, y) => y.w - x.w);
  const angles: number[] = [];
  for (const b of buckets.slice(0, 2)) {
    for (const a of [b.a, (b.a + Math.PI / 2) % Math.PI]) {
      if (angles.every((x) => Math.abs(x - a) > 0.05 && Math.abs(x - a) < Math.PI - 0.05)) angles.push(a);
    }
  }
  if (!angles.length) angles.push(0, Math.PI / 2);
  // Canonical: pointing right, or down when vertical.
  return angles.map((a) => {
    const v = { x: Math.cos(a), y: Math.sin(a) };
    return v.x < -1e-9 || (Math.abs(v.x) <= 1e-9 && v.y < 0) ? scale(v, -1) : v;
  });
}

/** The longest and average joist run for a direction (supports break runs). */
function spanScore(pieces: Piece[], dir: Vec2, supports: Support[]): { max: number; mean: number } {
  const s = perp(dir);
  let lo = Infinity;
  let hi = -Infinity;
  for (const p of pieces) for (const q of p.poly) {
    lo = Math.min(lo, dot(q, s));
    hi = Math.max(hi, dot(q, s));
  }
  if (!(hi - lo > 1)) return { max: 0, mean: 0 };
  const step = Math.max(6, (hi - lo) / 48);
  let max = 0;
  let sum = 0;
  let n = 0;
  for (let t = lo + step / 2; t < hi; t += step) {
    const origin = scale(s, t);
    for (const run of runsAlong(pieces, origin, dir)) {
      const cuts = [run.t0, ...crossings(origin, dir, run, supports), run.t1];
      for (let i = 0; i + 1 < cuts.length; i++) {
        const len = cuts[i + 1] - cuts[i];
        max = Math.max(max, len);
        sum += len;
        n += 1;
      }
    }
  }
  return { max, mean: n ? sum / n : 0 };
}

/** Split a platform's regions into bays and choose each bay's joist direction. */
export function platformBays(inp: PlatformInput): Bay[] {
  // Interior edges that lie along a support are bearing (the bays on either side meet there).
  const regions = inp.regions.map((r) => {
    const tags = r.tags.map((t, i): EdgeKind => {
      if (t !== 'int') return t;
      const p = r.poly[i];
      const q = r.poly[(i + 1) % r.poly.length];
      const len = Math.hypot(q.x - p.x, q.y - p.y);
      return inp.supports.some((sp) => sharedLength(p, q, sp.a, sp.b, 1) > 0.5 * len) ? 'cut' : 'int';
    });
    return { ...r, tags };
  });
  let pieces: Piece[] = regions.map((r) => ({ poly: r.poly, tags: r.tags, region: r }));
  for (const sp of inp.supports) {
    pieces = pieces.flatMap((pc) => splitAlong(pc, sp.a, sp.b, 12, sp.width / 2 + 3).map((tp) => ({ ...tp, region: pc.region })));
  }
  // Bays: pieces joined across non-bearing walls at the same height.
  const boxes = pieces.map((pc) => {
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const p of pc.poly) {
      if (p.x < minX) minX = p.x;
      if (p.y < minY) minY = p.y;
      if (p.x > maxX) maxX = p.x;
      if (p.y > maxY) maxY = p.y;
    }
    return { minX, minY, maxX, maxY };
  });
  const parent = pieces.map((_, i) => i);
  const find = (i: number): number => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  for (let i = 0; i < pieces.length; i++) {
    const ba = boxes[i];
    for (let j = i + 1; j < pieces.length; j++) {
      if (find(i) === find(j)) continue;
      const bb = boxes[j];
      if (ba.maxX < bb.minX - 1 || bb.maxX < ba.minX - 1 || ba.maxY < bb.minY - 1 || bb.maxY < ba.minY - 1) continue;
      const A = pieces[i];
      const B = pieces[j];
      if (Math.abs(A.region.y0 - B.region.y0) > 0.5 || Math.abs(A.region.y1 - B.region.y1) > 0.5) continue;
      let joined = false;
      for (let e = 0; e < A.poly.length && !joined; e++) {
        if (A.tags[e] !== 'int') continue;
        const p = A.poly[e];
        const q = A.poly[(e + 1) % A.poly.length];
        for (let f = 0; f < B.poly.length; f++) {
          if (B.tags[f] !== 'int') continue;
          if (sharedLength(p, q, B.poly[f], B.poly[(f + 1) % B.poly.length]) > 1) {
            joined = true;
            break;
          }
        }
      }
      if (joined) parent[find(j)] = find(i);
    }
  }
  const groups = new Map<number, Piece[]>();
  pieces.forEach((p, i) => {
    const k = find(i);
    const list = groups.get(k) ?? [];
    list.push(p);
    groups.set(k, list);
  });
  const bays: Bay[] = [];
  for (const group of groups.values()) {
    const jd = inp.directions.find((l) => {
      const mid = scale(add(l.a, l.b), 0.5);
      return group.some((p) => pointInPolygon(mid, p.poly));
    });
    let dir: Vec2;
    let span: number;
    if (jd && Math.hypot(jd.b.x - jd.a.x, jd.b.y - jd.a.y) > 1) {
      dir = norm(sub(jd.b, jd.a));
      if (dir.x < -1e-9 || (Math.abs(dir.x) <= 1e-9 && dir.y < 0)) dir = scale(dir, -1);
      span = spanScore(group, dir, inp.supports).max;
    } else {
      let best: { dir: Vec2; max: number; mean: number } | null = null;
      for (const d of candidateDirs(group)) {
        const sc = spanScore(group, d, inp.supports);
        const key = Math.round(sc.max / 3);
        if (!best || key < Math.round(best.max / 3) || (key === Math.round(best.max / 3) && sc.mean < best.mean - 0.5)) best = { dir: d, ...sc };
      }
      dir = best!.dir;
      span = best!.max;
    }
    const size = jd?.size && LUMBER[jd.size] ? jd.size : inp.size;
    const spacing = jd?.spacing && jd.spacing >= 4 ? jd.spacing : inp.ps.spacing;
    bays.push({ pieces: group, dir, size, spacing, jd, span });
  }
  return bays;
}

/** Joists, rims, blocking and hole framing of one platform, with a direction note per bay. */
export function framePlatform(inp: PlatformInput): { members: Member[]; notes: DirectionNote[]; bays: Bay[] } {
  const { kind } = inp;
  const bays = platformBays(inp);
  const members: Member[] = [];
  const notes: DirectionNote[] = [];
  const group: MemberGroup = kind;
  const role: MemberRole = kind === 'floor' ? 'floor-joist' : 'ceiling-joist';
  const owner = `${kind}:${inp.levelId}`;
  const lap = inp.ps.bear === 'lap' ? LAP / 2 : 0;
  const rimW = inp.ps.rims ? 1.5 : 0;
  // Lapped bays alternate sides so their joists sit side by side over a support.
  const dirKey = (d: Vec2): number => Math.round(((Math.atan2(d.y, d.x) * 180) / Math.PI + 360) % 180);
  const parity = new Map<Bay, number>();
  const groupsByDir = new Map<number, Bay[]>();
  for (const b of bays) {
    const list = groupsByDir.get(dirKey(b.dir)) ?? [];
    list.push(b);
    groupsByDir.set(dirKey(b.dir), list);
  }
  const refOf = new Map<number, number>();
  for (const [key, list] of groupsByDir) {
    const centre = (b: Bay): number => {
      const ps = b.pieces.flatMap((p) => p.poly);
      return ps.reduce((sum, q) => sum + dot(q, b.dir), 0) / Math.max(1, ps.length);
    };
    list.sort((a, b) => centre(a) - centre(b)).forEach((b, i) => parity.set(b, i % 2));
    const s = perp(list[0].dir);
    refOf.set(key, inp.reference ? dot(inp.reference, s) : Math.min(...list.flatMap((b) => b.pieces.flatMap((p) => p.poly.map((q) => dot(q, s))))));
  }

  for (const bay of bays) {
    const dir = bay.dir;
    const s = perp(dir);
    const lum = lumber(bay.size);
    const depth = lum.depth;
    const parallel = (p: Vec2[], i: number): boolean => Math.abs(dot(outwardNormal(p, i), dir)) < 0.5;
    // Joists stop at the rim's inner face where they run into an exterior wall.
    const joistPolys: TaggedPoly[] = bay.pieces.map((pc) => ({
      poly: offsetEdges(
        pc.poly,
        pc.tags.map((t, i) => (t === 'ext' && !parallel(pc.poly, i) ? -rimW : 0)),
      ),
      tags: pc.tags,
    }));
    const heightOf = (p: Vec2): { y0: number; y1: number } => {
      const pc = bay.pieces.find((x) => pointInPolygon(p, x.poly)) ?? bay.pieces[0];
      const yb = joistBottom(kind, pc.region, depth);
      return { y0: yb, y1: yb + depth };
    };
    const roomOf = (p: Vec2): string => (bay.pieces.find((x) => pointInPolygon(p, x.poly)) ?? bay.pieces[0]).region.roomId;
    const push = (r: MemberRole, a: Vec2, b: Vec2, w = lum.width, sz = bay.size): void => {
      if (Math.hypot(b.x - a.x, b.y - a.y) < 0.75) return;
      const mid = scale(add(a, b), 0.5);
      const h = heightOf(mid);
      const yc = (h.y0 + h.y1) / 2;
      members.push({
        role: r,
        group,
        size: sz,
        a: at3(a, yc),
        b: at3(b, yc),
        width: w,
        depth,
        depthDir: UP,
        levelId: inp.planLevelId,
        planLevelId: inp.planLevelId,
        ref: { type: 'room', id: roomOf(mid) },
        owner,
      });
    };

    let lo = Infinity;
    let hi = -Infinity;
    for (const p of joistPolys) for (const q of p.poly) {
      lo = Math.min(lo, dot(q, s));
      hi = Math.max(hi, dot(q, s));
    }
    // Floor holes (stairwells) in this bay; tail joists stop at the doubled headers 3" outside them.
    const holes = inp.holes.filter((h) => h.some((q) => joistPolys.some((p) => pointInPolygon(q, p.poly))) || joistPolys.some((p) => p.poly.some((q) => pointInPolygon(q, h))));
    const cutHoles = holes.map((h) => offsetEdges(ccw(h), h.map(() => 3)));
    const holeCut = (origin: Vec2): { t0: number; t1: number }[] =>
      cutHoles.flatMap((h) => clipLine(origin, dir, h).map((iv) => ({ t0: iv.t0 - 0.01, t1: iv.t1 + 0.01 })));
    const trimmers: number[] = [];
    for (const h of holes) {
      const hp = ccw(h);
      for (let i = 0; i < hp.length; i++) {
        const p = hp[i];
        const q = hp[(i + 1) % hp.length];
        const len = Math.hypot(q.x - p.x, q.y - p.y);
        if (len < 6 || Math.abs(dot(scale(sub(q, p), 1 / len), dir)) <= 0.7) continue;
        const out = outwardNormal(hp, i);
        for (const k of [0, 1]) trimmers.push(dot(add(p, scale(out, 0.75 + k * 1.5)), s));
      }
    }

    const shift = parity.get(bay) ? lum.width : 0;
    const positions = layoutPositions(lo, hi, bay.spacing, lum.width, refOf.get(dirKey(dir)));
    const placed: { at: number; runs: { t0: number; t1: number }[] }[] = [];
    let maxRun = 0;
    for (const t0 of positions) {
      if (trimmers.some((x) => Math.abs(x - t0) < lum.width + 0.25)) continue;
      const interior = t0 - lo > lum.width * 1.5 && hi - t0 > lum.width * 1.5;
      const runsHere: { t0: number; t1: number }[] = [];
      const base = interior && lap ? t0 + shift : t0;
      const origin = scale(s, base);
      for (const run of runsAlong(joistPolys, origin, dir)) {
        // Partial supports split the run; laps alternate sides.
        const cuts = crossings(origin, dir, run, inp.supports);
        const pieces: Run[] = [];
        let start = run.t0;
        let k0 = run.k0;
        for (const c of cuts) {
          pieces.push({ t0: start, t1: c, k0, k1: 'cut' });
          start = c;
          k0 = 'cut';
        }
        pieces.push({ t0: start, t1: run.t1, k0, k1: run.k1 });
        pieces.forEach((pc, i) => {
          const e0 = pc.k0 === 'cut' ? pc.t0 - lap : pc.t0;
          const e1 = pc.k1 === 'cut' ? pc.t1 + lap : pc.t1;
          const side = interior && lap && i % 2 === 1 ? (shift ? -lum.width : lum.width) : 0;
          const o = scale(s, base + side);
          for (const iv of subtractIntervals([{ t0: e0, t1: e1, e0: -1, e1: -1 }], holeCut(o))) {
            if (iv.t1 - iv.t0 < 6) continue;
            push(role, add(o, scale(dir, iv.t0)), add(o, scale(dir, iv.t1)));
            runsHere.push({ t0: iv.t0, t1: iv.t1 });
            maxRun = Math.max(maxRun, iv.t1 - iv.t0);
          }
        });
      }
      if (runsHere.length) placed.push({ at: base, runs: runsHere });
    }

    // Rim joists along exterior edges the joists run into; they reach the neighbouring edges' lines.
    if (kind === 'floor' && inp.ps.rims) {
      for (const pc of bay.pieces) {
        const n = pc.poly.length;
        for (let i = 0; i < n; i++) {
          if (pc.tags[i] !== 'ext' || parallel(pc.poly, i)) continue;
          const p = pc.poly[i];
          const q = pc.poly[(i + 1) % n];
          const len = Math.hypot(q.x - p.x, q.y - p.y);
          if (len < 2) continue;
          const u = scale(sub(q, p), 1 / len);
          const inward = scale(outwardNormal(pc.poly, i), -0.75);
          const base = add(p, inward);
          const endAt = (j: number): number => {
            const a = pc.poly[j];
            const e = sub(pc.poly[(j + 1) % n], a);
            const den = u.x * e.y - u.y * e.x;
            if (Math.abs(den) < 1e-9) return dot(sub(a, base), u);
            const w0 = sub(a, base);
            return (w0.x * e.y - w0.y * e.x) / den;
          };
          const t0 = endAt((i - 1 + n) % n);
          const t1 = endAt((i + 1) % n);
          if (t1 - t0 > 1) push('rim-joist', add(base, scale(u, t0)), add(base, scale(u, t1)), 1.5);
        }
      }
    }

    // Blocking at mid-span between neighbouring joists (staggered so the blocks can be end-nailed).
    if (inp.ps.blocking) {
      placed.sort((a, b) => a.at - b.at);
      for (let k = 0; k + 1 < placed.length; k++) {
        const A = placed[k];
        const B = placed[k + 1];
        if (B.at - A.at > bay.spacing * 1.6 || B.at - A.at - lum.width < 2) continue;
        for (const r of A.runs) {
          if (r.t1 - r.t0 <= 96) continue;
          const mid = (r.t0 + r.t1) / 2;
          if (!B.runs.some((x) => x.t0 < mid - 1 && x.t1 > mid + 1)) continue;
          const tt = mid + (k % 2 ? 0.75 : -0.75);
          const pa = add(scale(s, A.at + lum.width / 2), scale(dir, tt));
          const pb = add(scale(s, B.at - lum.width / 2), scale(dir, tt));
          push('blocking', pa, pb, 1.5);
        }
      }
    }

    // Floor holes (stairwells): doubled full-length trimmers beside the hole, doubled headers across it.
    for (const t of trimmers) {
      const o2 = scale(s, t);
      for (const run of runsAlong(joistPolys, o2, dir)) push('trimmer-joist', add(o2, scale(dir, run.t0)), add(o2, scale(dir, run.t1)));
    }
    for (const h of holes) {
      const hp = ccw(h);
      for (let i = 0; i < hp.length; i++) {
        const p = hp[i];
        const q = hp[(i + 1) % hp.length];
        const len = Math.hypot(q.x - p.x, q.y - p.y);
        if (len < 6) continue;
        const dd = scale(sub(q, p), 1 / len);
        if (Math.abs(dot(dd, dir)) > 0.7) continue;
        const out = outwardNormal(hp, i);
        for (const k of [0, 1]) {
          const off = scale(out, 0.75 + k * 1.5);
          push('hole-header', add(add(p, off), scale(dd, -0.01)), add(add(q, off), scale(dd, 0.01)));
        }
      }
    }
    bay.span = Math.max(bay.span, maxRun);

    // A direction note per bay, unless a Joist Direction line already labels it.
    if (!bay.jd && placed.length) {
      const largest = bay.pieces.reduce((best, p) => (areaAbs(p.poly) > areaAbs(best.poly) ? p : best));
      const label = kind === 'ceiling' ? `${lum.label} CJ @ ${bay.spacing}" O.C.` : `${lum.label} @ ${bay.spacing}" O.C.`;
      notes.push({ planLevelId: inp.planLevelId, at: insidePoint(largest.poly), dir, length: Math.max(24, Math.min(maxRun * 0.6, 120)), label, kind, owner, region: largest.poly });
    }
  }
  return { members, notes, bays };
}

function areaAbs(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return Math.abs(a / 2);
}

export interface FloorFramingResult {
  members: Member[];
  notes: DirectionNote[];
  platforms: Platform[];
  /** Bays by owner ("floor:L2"), for the Room Specification. */
  bays: Map<string, Bay[]>;
}

/** Floor platforms of every framed level and ceiling joists under unfloored space. */
export function frameFloorsAndCeilings(
  store: PlanStore,
  s: FramingSettings,
  opts: { holes?: (level: Level) => Vec2[][]; trussCovered?: (level: Level, p: Vec2) => boolean } = {},
): FloorFramingResult {
  const out: FloorFramingResult = { members: [], notes: [], platforms: [], bays: new Map() };
  const d = store.data;
  const jdOn = (levelId: string): FramingLine[] => linesOf(d).filter((l) => l.kind === 'joist-direction' && l.levelId === levelId);
  for (const level of d.levels) {
    const below = store.levelBelow(level.id);
    const exterior = new Set(store.exteriorWalls(level.id).map((w) => w.id));
    // ---- floor platform of this level, framed on the level below
    if (hasFloorFraming(store, level, s)) {
      try {
        const ps = platformSettings(s, level, 'floor');
        const size = floorJoistSize(s, level);
        // Joists hang from the subfloor; deep I-joists sit on the floor structure's underside.
        const y0 = level.elevation - level.floorThickness;
        const y1 = level.elevation - SUBFLOOR;
        const planLevelId = below?.id ?? level.id;
        const floored = store.rooms(level.id).filter((room) => {
          const kind = roomKind(room);
          if (kind === 'open-below' || kind === 'exterior') return false;
          // Garages and porches on the lowest level sit on slabs.
          return !!below || (kind !== 'garage' && kind !== 'porch');
        });
        const regions: Region[] = floored.map((room) => ({ ...roomRegion(store, room, exterior, s), roomId: room.id, y0, y1 }));
        for (const r of regions) out.platforms.push({ levelId: level.id, planLevelId, y: level.elevation, outline: r.poly, area: areaAbs(r.poly) });
        if (regions.length) {
          const supports = below ? supportsOn(store, below.id) : supportsOn(store, level.id).filter((x) => x.width === 0);
          const r = framePlatform({
            store,
            kind: 'floor',
            levelId: level.id,
            planLevelId,
            regions,
            supports,
            directions: jdOn(planLevelId),
            ps,
            size,
            reference: ps.useRef ? referenceMarker(store, planLevelId) ?? { x: 0, y: 0 } : null,
            holes: opts.holes?.(level) ?? [],
          });
          out.members.push(...r.members);
          out.notes.push(...r.notes);
          out.bays.set(`floor:${level.id}`, r.bays);
        }
      } catch (err) {
        console.error('Framing a floor platform failed', err);
      }
    }
    // ---- ceiling platform: rooms with nothing above and no roof trusses
    try {
      const above = store.levelAbove(level.id);
      const roomsAbove = above ? store.rooms(above.id).filter((r) => roomKind(r) !== 'open-below') : [];
      const ps = platformSettings(s, level, 'ceiling');
      const regions: Region[] = [];
      for (const room of store.rooms(level.id)) {
        const kind = roomKind(room);
        if (kind === 'exterior' || kind === 'attic' || kind === 'open-below') continue;
        const p = insidePoint(room.inner);
        if (roomsAbove.some((r) => pointInPolygon(p, r.center))) continue;
        if (opts.trussCovered?.(level, p)) continue;
        const heights = roomWallTops(store, room);
        const ceiling = level.elevation + (heights.length ? Math.min(...heights) : level.height);
        regions.push({ ...roomRegion(store, room, exterior, s), roomId: room.id, y0: ceiling, y1: ceiling });
      }
      if (regions.length) {
        const r = framePlatform({
          store,
          kind: 'ceiling',
          levelId: level.id,
          planLevelId: level.id,
          regions,
          supports: supportsOn(store, level.id),
          directions: jdOn(level.id),
          ps,
          size: ps.size,
          reference: ps.useRef ? referenceMarker(store, level.id) ?? { x: 0, y: 0 } : null,
          holes: [],
        });
        out.members.push(...r.members);
        out.notes.push(...r.notes);
        out.bays.set(`ceiling:${level.id}`, r.bays);
      }
    } catch (err) {
      console.error('Framing a ceiling failed', err);
    }
  }
  return out;
}

/** Is a plan point over a framed floor or ceiling platform of a level (for drawn joists)? */
export function platformAt(store: PlanStore, s: FramingSettings, levelId: string, p: Vec2): { kind: 'floor' | 'ceiling'; top: number; size: string } | null {
  const level = store.level(levelId);
  if (!level) return null;
  const above = store.levelAbove(levelId);
  if (above && hasFloorFraming(store, above, s)) {
    const room = store.rooms(above.id).find((r) => roomKind(r) !== 'open-below' && roomKind(r) !== 'exterior' && pointInPolygon(p, r.center));
    if (room) {
      const size = floorJoistSize(s, above);
      const lum = lumber(size);
      const y0 = Math.max(above.elevation - SUBFLOOR - lum.depth, above.elevation - above.floorThickness);
      return { kind: 'floor', top: y0 + lum.depth, size };
    }
  }
  const room = store.rooms(levelId).find((r) => pointInPolygon(p, r.center));
  const heights = room ? roomWallTops(store, room) : [];
  const ceiling = level.elevation + (heights.length ? Math.min(...heights) : level.height);
  const size = platformSettings(s, level, 'ceiling').size;
  return { kind: 'ceiling', top: ceiling + lumber(size).depth, size };
}

/** Distance from a point to a support line (helper for tools). */
export function nearSupport(p: Vec2, sp: Support): number {
  return segDist(p, sp.a, sp.b);
}

export type { Interval };
