// Pure planning for Auto Place Outlets / Auto Place Lights, following Chief
// Architect's rules (and the NEC wall-space rule they come from):
//
// - Outlets go along every wall of interior and garage rooms so that no point
//   along a wall is more than 6' from an outlet (about 12' apart). Wall space
//   runs around corners and is broken by doorways, floor-length windows,
//   cabinets and large appliances; outlets keep 12" from door edges and stay
//   out of corners. Railings and invisible (divider) walls are not wall space.
// - Over base cabinets and vanities: an outlet every 4' of counter, Above
//   Base Cabinet over the countertop (GFCI in kitchens, baths and
//   laundries); behind refrigerators, ranges, dryers and washers: the outlet
//   the appliance needs. Wall behind the side of a fridge, a tall cabinet or
//   any cabinet standing against a wall is not wall space either.
// - A light above each sink [M p.695].
// - Garages get GFCI outlets; exterior, porch and open-below rooms none.
// - Outside: one weatherproof GFCI on the front and one on the back wall.
// - Lights: one ceiling fixture per room chosen by room type (a recessed grid
//   in kitchens), a vanity light over bath vanities, and a switch on the
//   latch side of each door.
//
// Everything here works on plain data so it can be tested without a DOM.

import { add, dist, dot, labelPoint, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { ID } from './ids';

export type FixtureKind = 'base' | 'sink' | 'tall' | 'fridge' | 'range' | 'dryer' | 'washer';

export type RoomUse =
  | 'general'
  | 'kitchen'
  | 'bath'
  | 'laundry'
  | 'garage'
  | 'hall'
  | 'closet'
  | 'dining'
  | 'bedroom'
  | 'living'
  | 'utility'
  | 'porch'
  | 'skip';

export interface AutoWall {
  id: string;
  a: Vec2;
  b: Vec2;
  thickness: number;
  /** Railings, dividers and other walls that are not wall space. */
  ignore: boolean;
}

export interface AutoOpening {
  id: string;
  wallId: string;
  kind: 'door' | 'window' | 'opening';
  /** Centre distance from the wall's end a. */
  offset: number;
  width: number;
  sill: number;
  height: number;
  hingeAtB?: boolean;
}

/** Cabinets and appliances that matter for outlet placement. */
export interface AutoFixture {
  kind: FixtureKind;
  x: number;
  y: number;
  rotation: number;
  width: number;
  depth: number;
  /** Height of the top above the floor (countertop for base cabinets). */
  top?: number;
}

export interface AutoRoom {
  id: string;
  /** Inside-face polygon, positive area (interior on the left of each edge). */
  inner: Vec2[];
  /** wallIds[i] is the wall along edge inner[i] -> inner[i+1]. */
  wallIds: string[];
  /**
   * The part [s0, s1] of wall wallIds[i] (from its end a) that edge i runs
   * along: a wall others tee into faces several rooms, and only the
   * openings in this part are this room's.
   */
  spans?: [number, number][];
  use: RoomUse;
  /** Floor area in square inches. */
  area: number;
  /** Ceiling height above the floor. */
  ceiling: number;
}

export interface AutoSettings {
  outletHeight: number;
  /** Counter outlets: centre height above the countertop. */
  aboveCabinet: number;
  garageHeight: number;
  switchHeight: number;
}

/** Countertop height when a cabinet's own is unknown. */
const COUNTER_TOP = 36;

/** A wall-mounted device position. */
export interface AutoSpot {
  catalogId: string;
  /** Point on the wall face where the device's back sits. */
  at: Vec2;
  /** Unit vector from the wall into the room: the device's front. */
  inward: Vec2;
  /** Height of the device's centre above the floor. */
  center: number;
  roomId: string | null;
  wallId: string;
  reason: 'wall' | 'counter' | 'appliance' | 'exterior' | 'switch' | 'vanity';
}

/** A ceiling fixture position. */
export interface CeilingSpot {
  catalogId: string;
  at: Vec2;
  roomId: string;
}

interface Interval {
  s0: number;
  s1: number;
}

/** A counter run along a wall with its countertop height. */
export interface CounterRun extends Interval {
  top: number;
}

/** NEC/Chief: no point along a wall more than 6' from an outlet. */
export const MAX_REACH = 72;
/** Countertops: no point more than 24" from an outlet. */
export const COUNTER_REACH = 24;
/** Keep outlets this far from door edges. */
export const DOOR_CLEARANCE = 12;
/** Keep devices this far out of inside corners. */
export const CORNER_CLEARANCE = 6;
/** Wall spaces shorter than this need no outlet. */
export const MIN_WALL_SPACE = 24;

const APPLIANCE: Record<'fridge' | 'range' | 'dryer' | 'washer', { id: string; center: number }> = {
  fridge: { id: ID.outletDuplex, center: 44 },
  range: { id: ID.outletRange, center: 6 },
  dryer: { id: ID.outletDryer, center: 30 },
  washer: { id: ID.outletGfci, center: 42 },
};

// ---------------------------------------------------------------------------
// Room classification

/** How a room is treated, from its kind (registry roomKind) and its type id/label. */
export function roomUse(kind: string, typeId: string | undefined, label: string | undefined): RoomUse {
  if (kind === 'exterior' || kind === 'open-below' || kind === 'attic') return 'skip';
  if (kind === 'porch') return 'porch';
  if (kind === 'garage') return 'garage';
  const t = `${typeId ?? ''} ${label ?? ''}`.toLowerCase();
  if (/kitchen|kitchenette/.test(t)) return 'kitchen';
  if (/bath|powder|toilet|shower|\bwc\b/.test(t)) return 'bath';
  if (/laundry/.test(t)) return 'laundry';
  if (/closet|pantry|\bwic\b|storage/.test(t)) return 'closet';
  if (/hall|corridor|foyer|entry|vestibule/.test(t)) return 'hall';
  if (/dining|nook|breakfast/.test(t)) return 'dining';
  if (/bed|primary|master|guest|nursery/.test(t)) return 'bedroom';
  if (/living|family|great|den|media|rec|lounge/.test(t)) return 'living';
  if (/utility|mechanical|furnace/.test(t)) return 'utility';
  return 'general';
}

/** GFCI protection is required on general outlets in these rooms. */
const wetRoom = (use: RoomUse): boolean => use === 'bath' || use === 'laundry' || use === 'garage' || use === 'utility';
/** Counter outlets are GFCI in these rooms. */
const gfciCounters = (use: RoomUse): boolean => use === 'kitchen' || use === 'bath' || use === 'laundry' || use === 'garage' || use === 'utility';

// ---------------------------------------------------------------------------
// Room edges and wall space

export interface RoomEdge {
  index: number;
  a: Vec2;
  b: Vec2;
  len: number;
  /** Unit direction a -> b. */
  u: Vec2;
  /** Unit normal into the room. */
  inward: Vec2;
  wallId: string;
  ignore: boolean;
  /** Intervals (along the edge) that are not wall space: doorways, floor windows, cabinets, appliances. */
  blocks: Interval[];
  /** Doorways (and cased openings) along the edge, with their opening. */
  doors: (Interval & { opening: AutoOpening })[];
  windows: (Interval & { sill: number })[];
  /** Base cabinet / vanity runs with their back on this edge. */
  counters: CounterRun[];
  /** Sink cabinet centres along the edge, with the cabinet's depth. */
  sinks: { s: number; depth: number }[];
  /** Appliances backed onto this edge. */
  appliances: { kind: 'fridge' | 'range' | 'dryer' | 'washer'; s: number }[];
}

function mergeIntervals<T extends Interval>(list: T[], join = 0.5): T[] {
  const sorted = [...list].filter((i) => i.s1 - i.s0 > 1e-6).sort((x, y) => x.s0 - y.s0);
  const out: T[] = [];
  for (const i of sorted) {
    const last = out[out.length - 1];
    if (last && i.s0 <= last.s1 + join) {
      last.s1 = Math.max(last.s1, i.s1);
      if ('top' in last && 'top' in i) (last as unknown as CounterRun).top = Math.max((last as unknown as CounterRun).top, (i as unknown as CounterRun).top);
    } else out.push({ ...i });
  }
  return out;
}

/** How far (inches) a cabinet or appliance face may stand off a wall and still hide it. */
const AGAINST = 4;

/** Unit vectors of a fixture's local axes (x across the width, y toward its front). */
function fixtureAxes(f: AutoFixture): { ux: Vec2; uy: Vec2 } {
  const c = Math.cos(f.rotation);
  const s = Math.sin(f.rotation);
  return { ux: { x: c, y: s }, uy: { x: -s, y: c } };
}

/** The room's inside-face edges with everything that interrupts wall space. */
export function roomEdges(room: AutoRoom, walls: Map<string, AutoWall>, openings: AutoOpening[], fixtures: AutoFixture[]): RoomEdge[] {
  const n = room.inner.length;
  const edges: RoomEdge[] = [];
  for (let i = 0; i < n; i++) {
    const a = room.inner[i];
    const b = room.inner[(i + 1) % n];
    const len = dist(a, b);
    const u = len > 1e-9 ? scale(sub(b, a), 1 / len) : { x: 1, y: 0 };
    const inward = perp(u);
    const wall = walls.get(room.wallIds[i]);
    const e: RoomEdge = {
      index: i,
      a,
      b,
      len,
      u,
      inward,
      wallId: room.wallIds[i],
      ignore: !wall || wall.ignore,
      blocks: [],
      doors: [],
      windows: [],
      counters: [],
      sinks: [],
      appliances: [],
    };
    if (wall) {
      const wu = norm(sub(wall.b, wall.a));
      const span = room.spans?.[i];
      for (const o of openings) {
        if (o.wallId !== wall.id) continue;
        if (span && (o.offset < span[0] - 0.5 || o.offset > span[1] + 0.5)) continue;
        const c = add(wall.a, scale(wu, o.offset));
        const s = dot(sub(c, a), u);
        const iv = { s0: s - o.width / 2, s1: s + o.width / 2 };
        if (iv.s1 < -1 || iv.s0 > len + 1) continue;
        if (o.kind === 'window') {
          if (o.sill < 18) e.blocks.push(iv);
          else e.windows.push({ ...iv, sill: o.sill });
        } else {
          e.blocks.push(iv);
          e.doors.push({ ...iv, opening: o });
        }
      }
    }
    for (const f of fixtures) {
      const { ux, uy } = fixtureAxes(f);
      const c = { x: f.x, y: f.y };
      // A side against the wall (the fridge beside a wall, the end of a cabinet run) hides the wall it covers.
      for (const side of [ux, scale(ux, -1)]) {
        if (dot(side, inward) > -0.95) continue;
        const face = add(c, scale(side, f.width / 2));
        const off = dot(sub(face, a), inward);
        if (off < -1 || off > AGAINST) continue;
        const s = dot(sub(face, a), u);
        const iv = { s0: Math.max(0, s - f.depth / 2), s1: Math.min(len, s + f.depth / 2) };
        if (iv.s1 - iv.s0 >= 1) e.blocks.push(iv);
      }
      if (Math.abs(dot(ux, u)) < 0.95 || dot(uy, inward) < 0.9) continue;
      const back = sub(c, scale(uy, f.depth / 2));
      const off = dot(sub(back, a), inward);
      if (Math.abs(off) > AGAINST) continue;
      const s = dot(sub(back, a), u);
      const iv = { s0: Math.max(0, s - f.width / 2), s1: Math.min(len, s + f.width / 2) };
      if (iv.s1 - iv.s0 < 1) continue;
      e.blocks.push(iv);
      if (f.kind === 'base' || f.kind === 'sink') e.counters.push({ ...iv, top: f.top ?? COUNTER_TOP });
      if (f.kind === 'sink') e.sinks.push({ s, depth: f.depth });
      if (f.kind === 'fridge' || f.kind === 'range' || f.kind === 'dryer' || f.kind === 'washer') e.appliances.push({ kind: f.kind, s: Math.max(3, Math.min(len - 3, s)) });
    }
    e.blocks = mergeIntervals(e.blocks);
    e.counters = mergeIntervals(e.counters, 3);
    edges.push(e);
  }
  return edges;
}

/** A piece of wall space on one edge. */
interface Piece {
  edge: number;
  s0: number;
  s1: number;
}

/** A continuous run of wall space (it may turn corners). */
export interface WallSpace {
  pieces: Piece[];
  length: number;
  /** True when the space runs all the way around the room without a break. */
  closed: boolean;
  /** Whether each end of an open space is a doorway (needs DOOR_CLEARANCE). */
  startAtDoor: boolean;
  endAtDoor: boolean;
}

function usable(e: RoomEdge): Interval[] {
  if (e.ignore) return [];
  // A sliver edge (collinear walls of different thickness) keeps the space continuous.
  if (e.len < 1) return [{ s0: 0, s1: e.len }];
  let free: Interval[] = [{ s0: 0, s1: e.len }];
  for (const blk of e.blocks) {
    free = free.flatMap((f): Interval[] => {
      if (blk.s1 <= f.s0 || blk.s0 >= f.s1) return [f];
      const out: Interval[] = [];
      if (blk.s0 > f.s0) out.push({ s0: f.s0, s1: blk.s0 });
      if (blk.s1 < f.s1) out.push({ s0: blk.s1, s1: f.s1 });
      return out;
    });
  }
  return free.filter((f) => f.s1 - f.s0 > 0.5);
}

const nearDoor = (e: RoomEdge, s: number): boolean => e.doors.some((d) => Math.abs(d.s0 - s) < 1 || Math.abs(d.s1 - s) < 1);

/** Split a room's perimeter into continuous wall spaces. */
export function wallSpaces(edges: RoomEdge[]): WallSpace[] {
  const pieces: Piece[] = [];
  for (const e of edges) for (const f of usable(e)) pieces.push({ edge: e.index, s0: f.s0, s1: f.s1 });
  if (!pieces.length) return [];
  const m = pieces.length;
  const n = edges.length;
  // Does piece k continue into piece k+1 (around a corner)?
  const joins = (k: number): boolean => {
    const p = pieces[k];
    const q = pieces[(k + 1) % m];
    const e = edges[p.edge];
    if (p.s1 < e.len - 0.5 || q.s0 > 0.5) return false;
    if (m === 1) return p.s0 < 0.5 && n === 1;
    return q.edge === (p.edge + 1) % n;
  };
  const allJoin = pieces.every((_, k) => joins(k));
  const total = (list: Piece[]): number => list.reduce((s, p) => s + (p.s1 - p.s0), 0);
  if (allJoin) return [{ pieces, length: total(pieces), closed: true, startAtDoor: false, endAtDoor: false }];
  // Start right after a break.
  let start = 0;
  for (let k = 0; k < m; k++) {
    if (!joins((k - 1 + m) % m)) {
      start = k;
      break;
    }
  }
  const out: WallSpace[] = [];
  let cur: Piece[] = [];
  for (let i = 0; i < m; i++) {
    const k = (start + i) % m;
    cur.push(pieces[k]);
    if (!joins(k)) {
      const first = cur[0];
      const last = cur[cur.length - 1];
      out.push({
        pieces: cur,
        length: total(cur),
        closed: false,
        startAtDoor: nearDoor(edges[first.edge], first.s0),
        endAtDoor: nearDoor(edges[last.edge], last.s1),
      });
      cur = [];
    }
  }
  return out;
}

/** Positions (distance along the space) for outlets so no point is more than `reach` from one. */
export function spacePositions(space: WallSpace, reach = MAX_REACH): number[] {
  const L = space.length;
  if (L < MIN_WALL_SPACE) return [];
  const n = Math.max(1, Math.ceil(L / (2 * reach) - 1e-9));
  const out: number[] = [];
  for (let i = 0; i < n; i++) out.push((L * (2 * i + 1)) / (2 * n));
  if (space.closed) return out;
  const lo = space.startAtDoor ? Math.min(DOOR_CLEARANCE, L / 2) : Math.min(CORNER_CLEARANCE, L / 2);
  const hi = L - (space.endAtDoor ? Math.min(DOOR_CLEARANCE, L / 2) : Math.min(CORNER_CLEARANCE, L / 2));
  return out.map((p) => Math.max(lo, Math.min(Math.max(lo, hi), p)));
}

/** Map a distance along a wall space to an edge and a distance along that edge. */
export function locate(space: WallSpace, p: number): { piece: Piece; s: number } {
  let acc = 0;
  for (const piece of space.pieces) {
    const len = piece.s1 - piece.s0;
    if (p <= acc + len + 1e-9) return { piece, s: piece.s0 + Math.max(0, p - acc) };
    acc += len;
  }
  const last = space.pieces[space.pieces.length - 1];
  return { piece: last, s: last.s1 };
}

/** Nudge a position out of an inside corner (staying on its piece). */
function clearCorner(e: RoomEdge, piece: Piece, s: number): number {
  const lo = piece.s0 < 0.5 ? Math.max(piece.s0, CORNER_CLEARANCE) : piece.s0;
  const hi = piece.s1 > e.len - 0.5 ? Math.min(piece.s1, e.len - CORNER_CLEARANCE) : piece.s1;
  if (hi < lo) return (piece.s0 + piece.s1) / 2;
  return Math.max(lo, Math.min(hi, s));
}

/**
 * Move a device sideways out of a window it would sit in (keeping within
 * [lo, hi]); if it cannot move, lower it under the sill.
 */
function clearWindows(e: RoomEdge, s: number, center: number, lo: number, hi: number, half = 2.5): { s: number; center: number } {
  for (const w of e.windows) {
    if (w.sill >= center + half + 1) continue;
    if (s < w.s0 - half - 1 || s > w.s1 + half + 1) continue;
    const left = w.s0 - half - 2;
    const right = w.s1 + half + 2;
    const cands = [left, right].filter((c) => c >= lo && c <= hi).sort((x, y) => Math.abs(x - s) - Math.abs(y - s));
    if (cands.length) return { s: cands[0], center };
    return { s, center: Math.max(half + 6, w.sill - half - 2) };
  }
  return { s, center };
}

const spotAt = (e: RoomEdge, s: number): Vec2 => add(e.a, scale(e.u, s));

// ---------------------------------------------------------------------------
// Outlets

/** Outlet positions for one room. */
export function planRoomOutlets(room: AutoRoom, edges: RoomEdge[], settings: AutoSettings): AutoSpot[] {
  const use = room.use;
  if (use === 'skip' || use === 'porch' || use === 'closet') return [];
  const out: AutoSpot[] = [];
  const add1 = (e: RoomEdge, s: number, catalogId: string, center: number, reason: AutoSpot['reason']): void => {
    out.push({ catalogId, at: spotAt(e, s), inward: e.inward, center, roomId: room.id, wallId: e.wallId, reason });
  };

  // Counters: an outlet every 4' of counter, out of sinks and windows.
  const counterId = gfciCounters(use) ? ID.outletGfci : ID.outletDuplex;
  for (const e of edges) {
    if (e.ignore) continue;
    for (const run of e.counters) {
      const L = run.s1 - run.s0;
      if (L < 12) continue;
      const n = Math.max(1, Math.ceil(L / (2 * COUNTER_REACH) - 1e-9));
      for (let i = 0; i < n; i++) {
        let s = run.s0 + (L * (2 * i + 1)) / (2 * n);
        // Not right behind a sink: move to whichever side of it fits, preferring the side it is on.
        for (const { s: sink } of e.sinks) {
          if (Math.abs(s - sink) >= 12) continue;
          const right = sink + 15;
          const left = sink - 15;
          const canR = right <= run.s1 - 3;
          const canL = left >= run.s0 + 3;
          if (s >= sink) s = canR ? right : canL ? left : s;
          else s = canL ? left : canR ? right : s;
        }
        const r = clearWindows(e, s, run.top + settings.aboveCabinet, run.s0 + 3, run.s1 - 3);
        add1(e, r.s, counterId, r.center, 'counter');
      }
    }
    for (const ap of e.appliances) {
      const spec = APPLIANCE[ap.kind];
      add1(e, ap.s, use === 'laundry' && spec.id === ID.outletDuplex ? ID.outletGfci : spec.id, spec.center, 'appliance');
    }
  }

  // Wall space.
  const spaces = wallSpaces(edges);
  const general = wetRoom(use) ? ID.outletGfci : ID.outletDuplex;
  const height = use === 'garage' ? settings.garageHeight : settings.outletHeight;
  if (use === 'bath') {
    if (!out.some((o) => o.reason === 'counter')) {
      const longest = [...spaces].sort((x, y) => y.length - x.length)[0];
      if (longest && longest.length >= 12) {
        const { piece, s } = locate(longest, longest.length / 2);
        const e = edges[piece.edge];
        const r = clearWindows(e, clearCorner(e, piece, s), COUNTER_TOP + settings.aboveCabinet, piece.s0, piece.s1);
        add1(e, r.s, ID.outletGfci, r.center, 'wall');
      }
    }
    return out;
  }
  if (use === 'hall') {
    const xs = room.inner.map((p) => p.x);
    const ys = room.inner.map((p) => p.y);
    const longDim = Math.max(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys));
    const longest = [...spaces].sort((x, y) => y.length - x.length)[0];
    if (longDim >= 120 && longest && longest.length >= MIN_WALL_SPACE) {
      const { piece, s } = locate(longest, longest.length / 2);
      const e = edges[piece.edge];
      add1(e, clearCorner(e, piece, s), general, height, 'wall');
    }
    return out;
  }
  for (const space of spaces) {
    for (const p of spacePositions(space)) {
      const { piece, s } = locate(space, p);
      const e = edges[piece.edge];
      const s1 = clearCorner(e, piece, s);
      const r = clearWindows(e, s1, height, piece.s0 + 3, piece.s1 - 3);
      add1(e, r.s, general, r.center, 'wall');
    }
  }
  return out;
}

/**
 * An exterior wall (a stretch of it between the walls teeing into it, with
 * its id: Chief keeps a wall whole at a T) with its outward normal and the
 * openings in it (offsets from the stretch's start).
 */
export interface ExteriorWall {
  wall: AutoWall;
  /** Unit normal pointing out of the building. */
  outward: Vec2;
  openings: AutoOpening[];
}

/**
 * One weatherproof outlet on the front of the building (the side facing down
 * the plan, where the entry usually is) and one on the back, beside an
 * exterior door when there is one.
 */
export function planExteriorOutlets(walls: ExteriorWall[], settings: AutoSettings): AutoSpot[] {
  const out: AutoSpot[] = [];
  // The best wall by score (to 0.01); a tie goes to the one whose middle is
  // leftmost, then topmost, so the choice does not depend on the walls' order.
  const pick = (want: number): ExteriorWall | null => {
    let best: ExteriorWall | null = null;
    let bestKey: number[] = [];
    for (const w of walls) {
      if (w.wall.ignore) continue;
      const facing = w.outward.y * want;
      if (facing < 0.5) continue;
      const L = dist(w.wall.a, w.wall.b);
      if (L < 36) continue;
      const score = L + (w.openings.some((o) => o.kind === 'door') ? 2000 : 0) + facing * 100;
      const mid = scale(add(w.wall.a, w.wall.b), 0.5);
      const key = [-score, mid.x, mid.y].map((v) => Math.round(v * 100));
      const k = key.findIndex((v, i) => v !== bestKey[i]);
      if (!best || (k >= 0 && key[k] < bestKey[k])) {
        bestKey = key;
        best = w;
      }
    }
    return best;
  };
  for (const want of [1, -1]) {
    const w = pick(want);
    if (!w) continue;
    const L = dist(w.wall.a, w.wall.b);
    const u = norm(sub(w.wall.b, w.wall.a));
    const margin = Math.min(w.wall.thickness / 2 + CORNER_CLEARANCE + 6, L / 2);
    const blocked = (s: number): boolean =>
      s < margin ||
      s > L - margin ||
      w.openings.some((o) => (o.kind !== 'window' || o.sill < 20) && s > o.offset - o.width / 2 - DOOR_CLEARANCE && s < o.offset + o.width / 2 + DOOR_CLEARANCE);
    const cands: number[] = [];
    for (const o of w.openings.filter((x) => x.kind === 'door').sort((x, y) => y.width - x.width)) {
      cands.push(o.offset + o.width / 2 + DOOR_CLEARANCE + 6, o.offset - o.width / 2 - DOOR_CLEARANCE - 6);
    }
    cands.push(L / 2);
    for (let k = 1; k <= 8; k++) cands.push(L / 2 + (k * L) / 18, L / 2 - (k * L) / 18);
    const s = cands.find((c) => !blocked(c));
    if (s === undefined) continue;
    const at = add(add(w.wall.a, scale(u, s)), scale(w.outward, w.wall.thickness / 2));
    out.push({ catalogId: ID.outletWp, at, inward: w.outward, center: settings.outletHeight, roomId: null, wallId: w.wall.id, reason: 'exterior' });
  }
  return out;
}

/** Drop spots that already have a device of the same family close by on the same face. */
export function withoutExisting<T extends { at: Vec2; inward: Vec2 }>(spots: T[], existing: { at: Vec2; front: Vec2 }[], radius = 24): T[] {
  return spots.filter((s) => !existing.some((x) => dist(x.at, s.at) < radius && dot(x.front, s.inward) > 0.5));
}

// ---------------------------------------------------------------------------
// Lights and switches

function bbox(poly: Vec2[]): { minX: number; minY: number; maxX: number; maxY: number } {
  return {
    minX: Math.min(...poly.map((p) => p.x)),
    minY: Math.min(...poly.map((p) => p.y)),
    maxX: Math.max(...poly.map((p) => p.x)),
    maxY: Math.max(...poly.map((p) => p.y)),
  };
}

function distToEdges(p: Vec2, poly: Vec2[]): number {
  let best = Infinity;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const ab = sub(b, a);
    const l2 = dot(ab, ab);
    const t = l2 < 1e-9 ? 0 : Math.max(0, Math.min(1, dot(sub(p, a), ab) / l2));
    best = Math.min(best, dist(p, add(a, scale(ab, t))));
  }
  return best;
}

/** Most recessed lights Auto Place Lights puts in one room. */
export const MAX_GRID_LIGHTS = 16;

/**
 * A grid of recessed lights: about 5' apart under an 8' ceiling (0.65 x the
 * ceiling height), half a space from the walls; large open rooms get a wider
 * spacing rather than more than MAX_GRID_LIGHTS fixtures.
 */
export function recessedGrid(poly: Vec2[], ceiling: number): Vec2[] {
  const b = bbox(poly);
  const W = b.maxX - b.minX;
  const H = b.maxY - b.minY;
  let spacing = Math.max(48, Math.min(84, ceiling * 0.65));
  const counts = (): [number, number] => [Math.max(1, Math.round(W / spacing)), Math.max(1, Math.round(H / spacing))];
  let [nx, ny] = counts();
  while (nx * ny > MAX_GRID_LIGHTS) {
    spacing *= 1.1;
    [nx, ny] = counts();
  }
  const pts: Vec2[] = [];
  for (let i = 0; i < nx; i++) {
    for (let j = 0; j < ny; j++) {
      const p = { x: Math.round(b.minX + (W * (2 * i + 1)) / (2 * nx)), y: Math.round(b.minY + (H * (2 * j + 1)) / (2 * ny)) };
      if (pointInPolygon(p, poly) && distToEdges(p, poly) >= 16) pts.push(p);
    }
  }
  if (!pts.length) pts.push(labelPoint(poly));
  return pts;
}

/** The ceiling fixture(s) for a room. */
export function planCeilingLights(room: AutoRoom): CeilingSpot[] {
  const center = labelPoint(room.inner);
  const one = (catalogId: string): CeilingSpot[] => [{ catalogId, at: { x: Math.round(center.x), y: Math.round(center.y) }, roomId: room.id }];
  switch (room.use) {
    case 'skip':
      return [];
    case 'kitchen':
      return recessedGrid(room.inner, room.ceiling).map((at) => ({ catalogId: ID.recessed6, at, roomId: room.id }));
    case 'dining':
      return one(ID.chandelier);
    case 'bedroom':
      return one(room.area >= 100 * 144 ? ID.fanLight : ID.flush);
    case 'living':
      return one(room.area >= 150 * 144 ? ID.fanLight : ID.flush);
    case 'garage':
      return one(ID.panelLight);
    default:
      return one(ID.flush);
  }
}

/** An axis-aligned box in plan inches. */
export interface PlanBox {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

/**
 * Move a small fixture of `radius` centred at `at` off the room's label block
 * (name, size and area at the room's centre) so neither hides the other: just
 * past the label along the room's long axis, else across it, staying 12"
 * clear of the walls. Returns `at` unchanged when it doesn't collide or
 * nothing fits.
 */
export function clearOfLabel(at: Vec2, radius: number, label: PlanBox | null, poly: Vec2[], gap = 3): Vec2 {
  if (!label) return at;
  const hit = at.x - radius < label.maxX && at.x + radius > label.minX && at.y - radius < label.maxY && at.y + radius > label.minY;
  if (!hit) return at;
  const b = bbox(poly);
  const wide = b.maxX - b.minX > b.maxY - b.minY;
  const alongX = [
    { x: label.maxX + radius + gap, y: at.y },
    { x: label.minX - radius - gap, y: at.y },
  ];
  const alongY = [
    { x: at.x, y: label.maxY + radius + gap },
    { x: at.x, y: label.minY - radius - gap },
  ];
  for (const c of wide ? [...alongX, ...alongY] : [...alongY, ...alongX]) {
    if (pointInPolygon(c, poly) && distToEdges(c, poly) >= radius + 12) return { x: Math.round(c.x), y: Math.round(c.y) };
  }
  return at;
}

/** Chief's Auto Place Outlets: a light above each sink (centred over the sink's cabinet). */
export function planSinkLights(room: AutoRoom, edges: RoomEdge[], catalogId: string): CeilingSpot[] {
  if (room.use === 'skip') return [];
  const out: CeilingSpot[] = [];
  for (const e of edges) {
    for (const sink of e.sinks) {
      const at = add(spotAt(e, sink.s), scale(e.inward, sink.depth / 2));
      if (!pointInPolygon(at, room.inner)) continue;
      if (out.some((o) => dist(o.at, at) < 12)) continue;
      out.push({ catalogId, at: { x: Math.round(at.x * 10) / 10, y: Math.round(at.y * 10) / 10 }, roomId: room.id });
    }
  }
  return out;
}

/** A vanity light over each bath vanity (centred on the counter, above the mirror). */
export function planVanityLights(room: AutoRoom, edges: RoomEdge[]): AutoSpot[] {
  if (room.use !== 'bath') return [];
  const out: AutoSpot[] = [];
  for (const e of edges) {
    for (const run of e.counters) {
      if (run.s1 - run.s0 < 18) continue;
      const s = (run.s0 + run.s1) / 2;
      out.push({ catalogId: ID.vanity, at: spotAt(e, s), inward: e.inward, center: 80, roomId: room.id, wallId: e.wallId, reason: 'vanity' });
    }
  }
  return out;
}

/** A switch on the latch side of the room's main doors (inside the room; two doors make a 3-way pair). */
export function planSwitches(room: AutoRoom, edges: RoomEdge[], walls: Map<string, AutoWall>, settings: AutoSettings, maxDoors = 2): AutoSpot[] {
  if (room.use === 'skip') return [];
  const doors = edges
    .flatMap((e) => e.doors.map((d) => ({ e, d })))
    .sort((x, y) => (x.d.opening.kind === 'door' ? 0 : 1) - (y.d.opening.kind === 'door' ? 0 : 1) || y.d.opening.width - x.d.opening.width);
  const out: AutoSpot[] = [];
  for (const { e, d } of doors.slice(0, maxDoors)) {
    const wall = walls.get(e.wallId);
    if (!wall) continue;
    const wu = norm(sub(wall.b, wall.a));
    const same = dot(wu, e.u) > 0;
    // Latch end in edge coordinates and the direction away from the door there.
    const hingeAtB = !!d.opening.hingeAtB;
    const latchAtHigh = same ? !hingeAtB : hingeAtB;
    const sides = latchAtHigh
      ? [
          { s: d.s1 + 6, dir: 1 },
          { s: d.s0 - 6, dir: -1 },
        ]
      : [
          { s: d.s0 - 6, dir: -1 },
          { s: d.s1 + 6, dir: 1 },
        ];
    const ok = (s: number): boolean => s >= CORNER_CLEARANCE - 2 && s <= e.len - CORNER_CLEARANCE + 2 && !e.blocks.some((b) => s > b.s0 - 3 && s < b.s1 + 3);
    const pick = sides.find((c) => ok(c.s));
    if (!pick) continue;
    out.push({ catalogId: ID.switch1, at: spotAt(e, pick.s), inward: e.inward, center: settings.switchHeight, roomId: room.id, wallId: e.wallId, reason: 'switch' });
  }
  return out;
}

/**
 * Distance from any point of a room's wall space to the nearest outlet in
 * `spots`, measured along the wall space (used by tests and Plan Check).
 */
export function worstGap(space: WallSpace, edges: RoomEdge[], spots: Vec2[]): number {
  // Positions of the spots along this space.
  const along: number[] = [];
  let acc = 0;
  for (const piece of space.pieces) {
    const e = edges[piece.edge];
    for (const p of spots) {
      const s = dot(sub(p, e.a), e.u);
      const off = Math.abs(dot(sub(p, e.a), e.inward));
      if (off < 1 && s >= piece.s0 - 0.5 && s <= piece.s1 + 0.5) along.push(acc + (s - piece.s0));
    }
    acc += piece.s1 - piece.s0;
  }
  if (!along.length) return Infinity;
  const L = space.length;
  let worst = 0;
  for (let t = 0; t <= L; t += 1) {
    let best = Infinity;
    for (const q of along) {
      const d = space.closed ? Math.min(Math.abs(t - q), L - Math.abs(t - q)) : Math.abs(t - q);
      best = Math.min(best, d);
    }
    worst = Math.max(worst, best);
  }
  return worst;
}
