// Stair geometry. A stair is laid out in its own LOCAL frame: x runs to the
// climber's right, y runs forward (up the stair) from the reference point
// (the centre of the first riser line; the arc centre for spiral and curved
// stairs; the centre of a landing). stairFrame() maps local points to plan.
// Heights in a layout are relative to the stair's base (its bottom floor or
// landing); tread j's top is at (j + 1) * riser height.
//
// The layout feeds everything else: plan symbols (pieces, path, break line),
// 3D (treads, sides for stringers and railings), walk-through surfaces and
// stairwell holes. Pure: no DOM, no three.js.

import { add, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import {
  RAMP_MAX_RISE,
  RAMP_SLOPE,
  TREAD_THICKNESS,
  WALKLINE,
  riserCount,
  splitOf,
  type Stair,
  type StairDefaults,
  type StairType,
} from './model';

// ---------------------------------------------------------------------------
// Frames

export interface Frame {
  o: Vec2;
  right: Vec2;
  fwd: Vec2;
}

/** The local frame of a stair: plan = o + x * right + y * fwd. */
export function stairFrame(s: Pick<Stair, 'x' | 'y' | 'rotation'>): Frame {
  const c = Math.cos(s.rotation);
  const n = Math.sin(s.rotation);
  return { o: { x: s.x, y: s.y }, right: { x: c, y: n }, fwd: { x: n, y: -c } };
}

export function toPlan(f: Frame, p: Vec2): Vec2 {
  return { x: f.o.x + f.right.x * p.x + f.fwd.x * p.y, y: f.o.y + f.right.y * p.x + f.fwd.y * p.y };
}

export function dirToPlan(f: Frame, v: Vec2): Vec2 {
  return { x: f.right.x * v.x + f.fwd.x * v.y, y: f.right.y * v.x + f.fwd.y * v.y };
}

export function toLocal(f: Frame, p: Vec2): Vec2 {
  const d = sub(p, f.o);
  return { x: dot(d, f.right), y: dot(d, f.fwd) };
}

// ---------------------------------------------------------------------------
// Layout types

export interface TreadGeom {
  /** Local polygon of the walking surface (nosing not included). */
  poly: Vec2[];
  /** The front (riser) edge, local. */
  front: [Vec2, Vec2];
  /** Top height relative to the base. */
  top: number;
  /** Tread index: top = (j + 1) * riser height. */
  j: number;
  landing: boolean;
  piece: number;
}

/** A straight run of treads (or a ramp): the rectangle a + u*dir + v*across, u in [0, len], v in [0, width]. */
export interface FlightPiece {
  kind: 'flight';
  /** The corner on the climber's left at the bottom of the flight. */
  a: Vec2;
  dir: Vec2;
  /** Unit vector from the left side toward the right side. */
  across: Vec2;
  width: number;
  /** Treads in the flight (0 for a ramp). */
  m: number;
  t: number;
  len: number;
  /** Index of the first tread. */
  j0: number;
  ramp?: boolean;
}

/** A single surface: a landing, a winder tread or one tread of an arc stair. */
export interface PolyPiece {
  kind: 'poly';
  poly: Vec2[];
  front: [Vec2, Vec2];
  j: number;
  landing: boolean;
}

export type Piece = FlightPiece | PolyPiece;

/** A stretch of one side of the stair, with the rail reference (nosing line) heights at its ends. */
export interface SideSeg {
  a: Vec2;
  b: Vec2;
  ha: number;
  hb: number;
  /** flight: straight run of treads; flat: landing edge; ramp: continuous slope; winder: treads of varying shape. */
  kind: 'flight' | 'flat' | 'ramp' | 'winder';
  /** Unit vector into the stair. */
  inward: Vec2;
  piece: number;
  /** Height of the surface the segment starts from (stringers stop there). */
  floor: number;
  /** Flights: tread depth and first tread index. */
  t?: number;
  j0?: number;
  /**
   * Railing section the edge belongs to: "f1" / "f2" (first / second flight),
   * "land-side", "land-back", "land-far" (landing edges), "gap" (the landing
   * edge between U flights), "winders", "arc". Several edges may share one.
   */
  key: string;
  /** The edge was cut short at its start (a railing piece ending at a wall): a post there stands on the tread. */
  cutA?: boolean;
}

/** Labels of railing sections (Railing panel). */
export const SECTION_LABELS: Record<string, string> = {
  f1: 'flight',
  f2: 'upper flight',
  'land-side': 'landing side',
  'land-back': 'landing back',
  'land-far': 'landing far side',
  gap: 'landing between flights',
  winders: 'winders',
  arc: 'curve',
};

/** A newel post: bottom (standing surface) and reference height (rail top = top + rail height). */
export interface Post {
  p: Vec2;
  bottom: number;
  top: number;
}

export interface SidePath {
  segs: SideSeg[];
  posts: Post[];
}

export interface WalkRegion {
  poly: Vec2[];
  /** Height (relative to the base) at a local point inside poly. */
  height(p: Vec2): number;
}

export interface PathPart {
  piece: number;
  pts: Vec2[];
}

export interface BreakLine {
  piece: number;
  /** For flights: the slanted line across the flight; else the piece's front edge. */
  a: Vec2;
  b: Vec2;
  /** Points p with dot(p - a, normal) > 0 are past the break. Null: the whole piece is past it. */
  normal: Vec2 | null;
}

export interface StairLayout {
  type: StairType;
  /** Risers, riser height, total rise, tread depth (effective), width. */
  n: number;
  rH: number;
  rise: number;
  t: number;
  width: number;
  treadThickness: number;
  treads: TreadGeom[];
  pieces: Piece[];
  left: SidePath;
  right: SidePath;
  walk: WalkRegion[];
  path: PathPart[];
  bottom: [Vec2, Vec2];
  top: [Vec2, Vec2];
  /** Where people step off at the top onto the floor above (default: the top edge). */
  exits?: [Vec2, Vec2][];
  brk: BreakLine | null;
  /** Arc stairs: radii, start angle, angle per tread (radians) and direction (-1 clockwise). */
  arc?: { r0: number; r1: number; a0: number; da: number; sign: 1 | -1; m: number };
}

export interface LayoutOptions {
  defaults?: StairDefaults;
  /** Straight stairs and ramps: the run is fixed (e.g. ending on a landing). */
  runLock?: number;
}

const BREAK_HEIGHT = 48;
const TAN30 = Math.tan(Math.PI / 6);

const v = (x: number, y: number): Vec2 => ({ x, y });

/** Effective tread depth when a run must be met exactly. */
export function lockedTread(run: number, treads: number, nominal: number): number {
  if (treads <= 0) return nominal;
  const t = run / treads;
  return t >= 6 && t <= 20 ? t : nominal;
}

// ---------------------------------------------------------------------------
// Builders for the parts of a layout

function flight(a: Vec2, dir: Vec2, across: Vec2, width: number, m: number, t: number, j0: number): FlightPiece {
  return { kind: 'flight', a, dir, across, width, m, t, len: m * t, j0 };
}

function rect(p: Vec2, u: Vec2, uLen: number, w: Vec2, wLen: number): Vec2[] {
  return [p, add(p, scale(u, uLen)), add(add(p, scale(u, uLen)), scale(w, wLen)), add(p, scale(w, wLen))];
}

function flightTreads(f: FlightPiece, rH: number, piece: number): TreadGeom[] {
  const out: TreadGeom[] = [];
  for (let i = 0; i < f.m; i++) {
    const p = add(f.a, scale(f.dir, i * f.t));
    const q = add(p, scale(f.across, f.width));
    out.push({ poly: [p, q, add(q, scale(f.dir, f.t)), add(p, scale(f.dir, f.t))], front: [p, q], top: (f.j0 + i + 1) * rH, j: f.j0 + i, landing: false, piece });
  }
  return out;
}

function flightSides(f: FlightPiece, rH: number, piece: number, rise: number, key = 'f1'): { left: SideSeg; right: SideSeg } {
  const ha = f.ramp ? 0 : (f.j0 + 1) * rH;
  const hb = f.ramp ? rise : (f.j0 + f.m + 1) * rH;
  const floor = f.ramp ? 0 : f.j0 * rH;
  const kind = f.ramp ? 'ramp' : 'flight';
  const end = scale(f.dir, f.len);
  const r0 = add(f.a, scale(f.across, f.width));
  return {
    left: { a: f.a, b: add(f.a, end), ha, hb, kind, inward: f.across, piece, floor, t: f.t, j0: f.j0, key },
    right: { a: r0, b: add(r0, end), ha, hb, kind, inward: scale(f.across, -1), piece, floor, t: f.t, j0: f.j0, key },
  };
}

function flightWalk(f: FlightPiece, rH: number, rise: number): WalkRegion {
  const poly = rect(f.a, f.dir, f.len, f.across, f.width);
  return {
    poly,
    height: (p) => {
      const u = Math.max(0, Math.min(f.len, dot(sub(p, f.a), f.dir)));
      if (f.ramp) return f.len > 0 ? (rise * u) / f.len : 0;
      return rH * (f.j0 + 0.5 + u / f.t);
    },
  };
}

function flightPath(f: FlightPiece, piece: number): PathPart {
  const c = add(f.a, scale(f.across, f.width / 2));
  return { piece, pts: [c, add(c, scale(f.dir, f.len))] };
}

function flat(a: Vec2, b: Vec2, h: number, inward: Vec2, piece: number, key: string): SideSeg {
  return { a, b, ha: h, hb: h, kind: 'flat', inward, piece, floor: h, key };
}


// ---------------------------------------------------------------------------
// Posts

/** Height of the step surface under a point whose nosing-line height is h. */
export const surfaceUnder = (h: number, rH: number, kind: SideSeg['kind']): number => (kind === 'ramp' || rH <= 0 ? h : rH * Math.floor(h / rH + 1e-6));

function angleBetween(a: Vec2, b: Vec2): number {
  const la = Math.hypot(a.x, a.y);
  const lb = Math.hypot(b.x, b.y);
  if (la < 1e-9 || lb < 1e-9) return 0;
  return Math.acos(Math.max(-1, Math.min(1, dot(a, b) / (la * lb))));
}

/** Newel posts along a side: at its ends, at corners and where the rail jumps. */
export function sidePosts(segs: SideSeg[], rH: number, opts: { toFloorAtJumps?: boolean } = {}): Post[] {
  const posts: Post[] = [];
  if (!segs.length) return posts;
  const startBottom = (s: SideSeg): number => Math.max(0, surfaceUnder(s.ha, rH, s.kind) - (s.kind === 'flight' && !s.cutA ? rH : 0));
  posts.push({ p: segs[0].a, bottom: startBottom(segs[0]), top: segs[0].ha });
  for (let i = 1; i < segs.length; i++) {
    const prev = segs[i - 1];
    const next = segs[i];
    const joined = Math.hypot(prev.b.x - next.a.x, prev.b.y - next.a.y) < 0.5;
    if (!joined) {
      posts.push({ p: prev.b, bottom: surfaceUnder(prev.hb, rH, prev.kind), top: prev.hb });
      posts.push({ p: next.a, bottom: startBottom(next), top: next.ha });
      continue;
    }
    const turn = angleBetween(sub(prev.b, prev.a), sub(next.b, next.a));
    const jump = Math.abs(prev.hb - next.ha) > 0.5;
    // Arc stairs bend a little at every tread; only real corners get a post.
    const limit = prev.kind === 'winder' && next.kind === 'winder' ? 60 : 15;
    if (turn > (limit * Math.PI) / 180 || jump) {
      const bottom = jump && opts.toFloorAtJumps ? 0 : Math.min(surfaceUnder(prev.hb, rH, prev.kind), startBottom(next));
      posts.push({ p: next.a, bottom, top: Math.max(prev.hb, next.ha) });
    }
  }
  const last = segs[segs.length - 1];
  posts.push({ p: last.b, bottom: surfaceUnder(last.hb, rH, last.kind), top: last.hb });
  return posts;
}

// ---------------------------------------------------------------------------
// Layouts

function emptyLayout(type: StairType, width: number): StairLayout {
  return {
    type,
    n: 1,
    rH: 0,
    rise: 0,
    t: 0,
    width,
    treadThickness: TREAD_THICKNESS,
    treads: [],
    pieces: [],
    left: { segs: [], posts: [] },
    right: { segs: [], posts: [] },
    walk: [],
    path: [],
    bottom: [v(-width / 2, 0), v(width / 2, 0)],
    top: [v(-width / 2, 0), v(width / 2, 0)],
    brk: null,
  };
}

/** Mirror a right-turning layout into a left-turning one (x -> -x, sides swapped). */
function mirror(L: StairLayout): StairLayout {
  const m = (p: Vec2): Vec2 => v(-p.x, p.y);
  const seg = (s: SideSeg): SideSeg => ({ ...s, a: m(s.a), b: m(s.b), inward: m(s.inward) });
  const side = (s: SidePath): SidePath => ({ segs: s.segs.map(seg), posts: s.posts.map((q) => ({ ...q, p: m(q.p) })) });
  return {
    ...L,
    treads: L.treads.map((t) => ({ ...t, poly: t.poly.map(m), front: [m(t.front[0]), m(t.front[1])] })),
    pieces: L.pieces.map((p) =>
      p.kind === 'flight' ? { ...p, a: m(p.a), dir: m(p.dir), across: m(p.across) } : { ...p, poly: p.poly.map(m), front: [m(p.front[0]), m(p.front[1])] },
    ),
    left: side(L.right),
    right: side(L.left),
    walk: L.walk.map((w) => ({ poly: w.poly.map(m), height: (p: Vec2) => w.height(m(p)) })),
    path: L.path.map((p) => ({ piece: p.piece, pts: p.pts.map(m) })),
    bottom: [m(L.bottom[1]), m(L.bottom[0])],
    top: [m(L.top[1]), m(L.top[0])],
    exits: L.exits?.map(([a, b]): [Vec2, Vec2] => [m(b), m(a)]),
    brk: L.brk ? { ...L.brk, a: m(L.brk.a), b: m(L.brk.b), normal: L.brk.normal ? m(L.brk.normal) : null } : null,
  };
}

function finishSides(L: StairLayout, opts: { toFloorAtJumps?: boolean } = {}): void {
  L.left.posts = sidePosts(L.left.segs, L.rH, opts);
  L.right.posts = sidePosts(L.right.segs, L.rH, opts);
}

/**
 * Find the break line: across the tread whose top first reaches 4' above
 * the base, or `at` (Chief's Distance from Start) along the centre line.
 */
function computeBreak(L: StairLayout, at?: number): void {
  if (L.type === 'ramp' || L.type === 'landing' || L.rH <= 0) return;
  if (at !== undefined) {
    const hit = pathPointAt(L, at);
    if (!hit) return;
    const p = L.pieces[hit.piece];
    if (!p) return;
    if (p.kind === 'poly') L.brk = { piece: hit.piece, a: p.front[0], b: p.front[1], normal: null };
    else L.brk = flightBreak(p, hit.piece, dot(sub(hit.p, p.a), p.dir));
    return;
  }
  const lastJ = L.treads.length ? Math.max(...L.treads.map((t) => t.j)) : -1;
  const jb = Math.max(0, Math.ceil(BREAK_HEIGHT / L.rH - 1e-9) - 1);
  if (jb >= lastJ) return;
  const pieceIndex = L.pieces.findIndex((p) => (p.kind === 'flight' ? jb >= p.j0 && jb < p.j0 + p.m : p.j === jb));
  if (pieceIndex < 0) return;
  const p = L.pieces[pieceIndex];
  if (p.kind === 'poly') {
    L.brk = { piece: pieceIndex, a: p.front[0], b: p.front[1], normal: null };
    return;
  }
  L.brk = flightBreak(p, pieceIndex, (jb - p.j0 + 0.5) * p.t);
}

/** The slanted (30°) break line across a flight, centred `uc` up the flight. */
function flightBreak(p: FlightPiece, pieceIndex: number, uc: number): BreakLine {
  const w = p.width;
  let sl = ((w + 4) / 2) * TAN30;
  if (p.len < 2 * sl + 1) sl = 0;
  uc = Math.max(sl, Math.min(p.len - sl, uc));
  const a = add(add(p.a, scale(p.dir, uc - sl)), scale(p.across, -2));
  const b = add(add(p.a, scale(p.dir, uc + sl)), scale(p.across, w + 2));
  let n = perp(sub(b, a));
  const ln = Math.hypot(n.x, n.y) || 1;
  n = scale(n, 1 / ln);
  if (dot(n, p.dir) < 0) n = scale(n, -1);
  return { piece: pieceIndex, a, b, normal: n };
}

/** The point `at` along the centre line (from the front of the stair) and its piece; null past the top. */
function pathPointAt(L: StairLayout, at: number): { p: Vec2; piece: number } | null {
  let left = Math.max(0, at);
  for (const part of L.path) {
    for (let i = 1; i < part.pts.length; i++) {
      const a = part.pts[i - 1];
      const b = part.pts[i];
      const len = Math.hypot(b.x - a.x, b.y - a.y);
      if (left <= len) return { p: len > 1e-9 ? add(a, scale(sub(b, a), left / len)) : a, piece: part.piece };
      left -= len;
    }
  }
  return null;
}

/** Distance along the centre line from the front of the stair to its break line (Distance from Start), or null. */
export function breakDistance(L: StairLayout): number | null {
  const brk = L.brk;
  if (!brk) return null;
  const m = scale(add(brk.a, brk.b), 0.5);
  let s = 0;
  for (const part of L.path) {
    if (part.piece === brk.piece) {
      const p = L.pieces[brk.piece];
      if (p.kind === 'flight') return s + Math.max(0, dot(sub(m, part.pts[0]), p.dir));
      return s;
    }
    for (let i = 1; i < part.pts.length; i++) s += Math.hypot(part.pts[i].x - part.pts[i - 1].x, part.pts[i].y - part.pts[i - 1].y);
  }
  return null;
}

function straightLayout(s: Stair, rise: number, opts: LayoutOptions): StairLayout {
  const w = s.width;
  const L = emptyLayout('straight', w);
  const n = Math.max(2, riserCount(s, rise, opts.defaults));
  const m = n - 1;
  const t = opts.runLock !== undefined ? lockedTread(opts.runLock, m, s.tread) : s.tread;
  const rH = rise / n;
  const f = flight(v(-w / 2, 0), v(0, 1), v(1, 0), w, m, t, 0);
  Object.assign(L, { n, rH, rise, t });
  L.pieces = [f];
  L.treads = flightTreads(f, rH, 0);
  const sides = flightSides(f, rH, 0, rise);
  L.left.segs = [sides.left];
  L.right.segs = [sides.right];
  L.walk = [flightWalk(f, rH, rise)];
  L.path = [flightPath(f, 0)];
  L.bottom = [v(-w / 2, 0), v(w / 2, 0)];
  L.top = [v(-w / 2, f.len), v(w / 2, f.len)];
  finishSides(L);
  return L;
}

function rampLayout(s: Stair, rise: number, opts: LayoutOptions): StairLayout {
  const w = s.width;
  const L = emptyLayout('ramp', w);
  const len = opts.runLock ?? s.length ?? RAMP_MAX_RISE / RAMP_SLOPE;
  const f: FlightPiece = { ...flight(v(-w / 2, 0), v(0, 1), v(1, 0), w, 0, len, 0), len, ramp: true };
  Object.assign(L, { n: 1, rH: rise, rise, t: len });
  L.pieces = [f];
  const sides = flightSides(f, rise, 0, rise);
  L.left.segs = [sides.left];
  L.right.segs = [sides.right];
  L.walk = [flightWalk(f, rise, rise)];
  L.path = [flightPath(f, 0)];
  L.top = [v(-w / 2, len), v(w / 2, len)];
  finishSides(L);
  return L;
}

function landingLayout(s: Stair, height: number): StairLayout {
  const w = s.width;
  const d = s.length ?? w;
  const L = emptyLayout('landing', w);
  const poly = [v(-w / 2, -d / 2), v(w / 2, -d / 2), v(w / 2, d / 2), v(-w / 2, d / 2)];
  Object.assign(L, { n: 1, rH: height, rise: height, t: d });
  L.pieces = [{ kind: 'poly', poly, front: [poly[0], poly[1]], j: 0, landing: true }];
  L.treads = [{ poly, front: [poly[0], poly[1]], top: height, j: 0, landing: true, piece: 0 }];
  L.walk = [{ poly, height: () => height }];
  L.bottom = [poly[0], poly[1]];
  L.top = [poly[3], poly[2]];
  return L;
}

function lLayout(s: Stair, rise: number, opts: LayoutOptions, winders: boolean): StairLayout {
  const w = s.width;
  const L = emptyLayout(winders ? 'winder' : 'l', w);
  const n = Math.max(winders ? 5 : 3, riserCount(s, rise, opts.defaults));
  const rH = rise / n;
  const t = s.tread;
  const split = splitOf({ type: winders ? 'winder' : 'l', split: s.split }, n);
  const m1 = split - 1;
  const m2 = winders ? n - split - 3 : n - split - 1;
  const Y1 = m1 * t;
  Object.assign(L, { n, rH, rise, t });
  const f1 = flight(v(-w / 2, 0), v(0, 1), v(1, 0), w, m1, t, 0);
  const s1 = flightSides(f1, rH, 0, rise);
  L.pieces.push(f1);
  L.treads.push(...flightTreads(f1, rH, 0));
  L.walk.push(flightWalk(f1, rH, rise));
  L.path.push(flightPath(f1, 0));
  const left: SideSeg[] = m1 > 0 ? [s1.left] : [];
  const right: SideSeg[] = m1 > 0 ? [s1.right] : [];
  let j0f2: number;
  if (!winders) {
    const j = m1;
    const h = (j + 1) * rH;
    const poly = [v(-w / 2, Y1), v(w / 2, Y1), v(w / 2, Y1 + w), v(-w / 2, Y1 + w)];
    const pi = L.pieces.length;
    L.pieces.push({ kind: 'poly', poly, front: [poly[0], poly[1]], j, landing: true });
    L.treads.push({ poly, front: [poly[0], poly[1]], top: h, j, landing: true, piece: pi });
    L.walk.push({ poly, height: () => h });
    L.path.push({ piece: pi, pts: [v(0, Y1), v(0, Y1 + w / 2), v(w / 2, Y1 + w / 2)] });
    left.push(flat(v(-w / 2, Y1), v(-w / 2, Y1 + w), h, v(1, 0), pi, 'land-side'), flat(v(-w / 2, Y1 + w), v(w / 2, Y1 + w), h, v(0, -1), pi, 'land-back'));
    j0f2 = m1 + 1;
  } else {
    const k = w * TAN30;
    const P = v(w / 2, Y1);
    const polys: { poly: Vec2[]; front: [Vec2, Vec2] }[] = [
      { poly: [P, v(-w / 2, Y1), v(-w / 2, Y1 + k)], front: [v(-w / 2, Y1), P] },
      { poly: [P, v(-w / 2, Y1 + k), v(-w / 2, Y1 + w), v(w / 2 - k, Y1 + w)], front: [v(-w / 2, Y1 + k), P] },
      { poly: [P, v(w / 2 - k, Y1 + w), v(w / 2, Y1 + w)], front: [v(w / 2 - k, Y1 + w), P] },
    ];
    const first = L.pieces.length;
    polys.forEach((q, i) => {
      const j = m1 + i;
      const h = (j + 1) * rH;
      L.pieces.push({ kind: 'poly', poly: q.poly, front: q.front, j, landing: false });
      L.treads.push({ poly: q.poly, front: q.front, top: h, j, landing: false, piece: first + i });
      L.walk.push({ poly: q.poly, height: () => h });
      // Walkline: a quarter circle around the inner corner.
      const pts: Vec2[] = [];
      for (let a = 0; a <= 4; a++) {
        const ang = Math.PI - ((i + a / 4) * Math.PI) / 6;
        pts.push(v(P.x + (w / 2) * Math.cos(ang), P.y + (w / 2) * Math.sin(ang)));
      }
      L.path.push({ piece: first + i, pts });
    });
    const H = (x: number): number => (m1 + x) * rH;
    const key = 'winders';
    left.push(
      { a: v(-w / 2, Y1), b: v(-w / 2, Y1 + k), ha: H(1), hb: H(2), kind: 'winder', inward: v(1, 0), piece: first, floor: H(0), key },
      { a: v(-w / 2, Y1 + k), b: v(-w / 2, Y1 + w), ha: H(2), hb: H(2.5), kind: 'winder', inward: v(1, 0), piece: first + 1, floor: H(1), key },
      { a: v(-w / 2, Y1 + w), b: v(w / 2 - k, Y1 + w), ha: H(2.5), hb: H(3), kind: 'winder', inward: v(0, -1), piece: first + 1, floor: H(1), key },
      { a: v(w / 2 - k, Y1 + w), b: v(w / 2, Y1 + w), ha: H(3), hb: H(4), kind: 'winder', inward: v(0, -1), piece: first + 2, floor: H(2), key },
    );
    j0f2 = m1 + 3;
  }
  const f2 = flight(v(w / 2, Y1 + w), v(1, 0), v(0, -1), w, m2, t, j0f2);
  const pi2 = L.pieces.length;
  L.pieces.push(f2);
  L.treads.push(...flightTreads(f2, rH, pi2));
  L.walk.push(flightWalk(f2, rH, rise));
  L.path.push(flightPath(f2, pi2));
  const s2 = flightSides(f2, rH, pi2, rise, 'f2');
  left.push(s2.left);
  right.push(s2.right);
  L.left.segs = left;
  L.right.segs = right;
  L.bottom = [v(-w / 2, 0), v(w / 2, 0)];
  L.top = [add(f2.a, scale(f2.dir, f2.len)), add(add(f2.a, scale(f2.dir, f2.len)), scale(f2.across, w))];
  finishSides(L, { toFloorAtJumps: winders });
  return L;
}

function uLayout(s: Stair, rise: number, opts: LayoutOptions): StairLayout {
  const w = s.width;
  const g = Math.max(0, s.gap ?? 4);
  const L = emptyLayout('u', w);
  const splitLanding = !!s.splitLanding;
  const n = Math.max(splitLanding ? 4 : 3, riserCount(s, rise, opts.defaults));
  const rH = rise / n;
  const t = s.tread;
  const split = splitOf({ type: 'u', split: s.split, splitLanding }, n);
  const m1 = split - 1;
  const m2 = n - split - (splitLanding ? 2 : 1);
  const Y1 = m1 * t;
  const W = w / 2 + g + w;
  Object.assign(L, { n, rH, rise, t });
  const f1 = flight(v(-w / 2, 0), v(0, 1), v(1, 0), w, m1, t, 0);
  const s1 = flightSides(f1, rH, 0, rise);
  L.pieces.push(f1);
  L.treads.push(...flightTreads(f1, rH, 0));
  L.walk.push(flightWalk(f1, rH, rise));
  L.path.push(flightPath(f1, 0));
  const j = m1;
  const h = (j + 1) * rH;
  // One landing across the back, or (Split Landing) two, the second one riser higher.
  const xm = splitLanding ? w / 2 + g / 2 : W;
  const h2 = splitLanding ? h + rH : h;
  const pi = 1;
  const poly = [v(-w / 2, Y1), v(xm, Y1), v(xm, Y1 + w), v(-w / 2, Y1 + w)];
  const front: [Vec2, Vec2] = [v(-w / 2, Y1), v(w / 2, Y1)];
  L.pieces.push({ kind: 'poly', poly, front, j, landing: true });
  L.treads.push({ poly, front, top: h, j, landing: true, piece: pi });
  L.walk.push({ poly, height: () => h });
  let pi2 = 2;
  if (splitLanding) {
    const poly2 = [v(xm, Y1), v(W, Y1), v(W, Y1 + w), v(xm, Y1 + w)];
    const front2: [Vec2, Vec2] = [v(xm, Y1 + w), v(xm, Y1)];
    L.pieces.push({ kind: 'poly', poly: poly2, front: front2, j: j + 1, landing: true });
    L.treads.push({ poly: poly2, front: front2, top: h2, j: j + 1, landing: true, piece: 2 });
    L.walk.push({ poly: poly2, height: () => h2 });
    L.path.push({ piece: pi, pts: [v(0, Y1), v(0, Y1 + w / 2), v(xm, Y1 + w / 2)] });
    L.path.push({ piece: 2, pts: [v(xm, Y1 + w / 2), v(W - w / 2, Y1 + w / 2), v(W - w / 2, Y1)] });
    pi2 = 3;
  } else {
    L.path.push({ piece: pi, pts: [v(0, Y1), v(0, Y1 + w / 2), v(W - w / 2, Y1 + w / 2), v(W - w / 2, Y1)] });
  }
  const f2 = flight(v(W, Y1), v(0, -1), v(-1, 0), w, m2, t, m1 + (splitLanding ? 2 : 1));
  L.pieces.push(f2);
  L.treads.push(...flightTreads(f2, rH, pi2));
  L.walk.push(flightWalk(f2, rH, rise));
  L.path.push(flightPath(f2, pi2));
  const s2 = flightSides(f2, rH, pi2, rise, 'f2');
  const pl2 = splitLanding ? 2 : pi;
  L.left.segs = [
    ...(m1 > 0 ? [s1.left] : []),
    flat(v(-w / 2, Y1), v(-w / 2, Y1 + w), h, v(1, 0), pi, 'land-side'),
    ...(splitLanding
      ? [flat(v(-w / 2, Y1 + w), v(xm, Y1 + w), h, v(0, -1), pi, 'land-back'), flat(v(xm, Y1 + w), v(W, Y1 + w), h2, v(0, -1), pl2, 'land-back')]
      : [flat(v(-w / 2, Y1 + w), v(W, Y1 + w), h, v(0, -1), pi, 'land-back')]),
    flat(v(W, Y1 + w), v(W, Y1), h2, v(-1, 0), pl2, 'land-far'),
    s2.left,
  ];
  const gapSegs: SideSeg[] =
    g <= 0.5
      ? []
      : splitLanding
        ? [flat(v(w / 2, Y1), v(xm, Y1), h, v(0, 1), pi, 'gap'), flat(v(xm, Y1), v(w / 2 + g, Y1), h2, v(0, 1), pl2, 'gap')]
        : [flat(v(w / 2, Y1), v(w / 2 + g, Y1), h, v(0, 1), pi, 'gap')];
  L.right.segs = [...(m1 > 0 ? [s1.right] : []), ...gapSegs, s2.right];
  L.bottom = [v(-w / 2, 0), v(w / 2, 0)];
  L.top = [add(f2.a, scale(f2.dir, f2.len)), add(add(f2.a, scale(f2.dir, f2.len)), scale(f2.across, w))];
  finishSides(L);
  return L;
}

/** Radius of the walkline of an arc stair (Chief: 12" from the inner edge; spirals: the centre of the tread). */
export function walklineRadius(s: Pick<Stair, 'innerRadius' | 'width' | 'walkline' | 'type'>): number {
  if (s.type === 'spiral') return (s.innerRadius ?? 0) + s.width / 2;
  return (s.innerRadius ?? 0) + Math.min(s.width, s.walkline ?? WALKLINE);
}

function arcLayout(s: Stair, rise: number, opts: LayoutOptions): StairLayout {
  const spiral = s.type === 'spiral';
  const w = s.width;
  const r0 = Math.max(0.5, s.innerRadius ?? (spiral ? 2.25 : 48));
  const r1 = r0 + w;
  const L = emptyLayout(s.type, w);
  const n = Math.max(2, riserCount(s, rise, opts.defaults));
  const m = n - 1;
  const rH = rise / n;
  // Treads are measured on the walkline; the direction arrow runs down the centre.
  const rw = walklineRadius({ ...s, innerRadius: r0 });
  const rc = r0 + w / 2;
  const da = spiral ? ((s.treadAngle ?? 30) * Math.PI) / 180 : s.tread / rw;
  const sign: 1 | -1 = s.turn === 'left' ? 1 : -1;
  const a0 = sign === -1 ? Math.PI : 0;
  const at = (phi: number, r: number): Vec2 => v(r * Math.cos(a0 + sign * phi), r * Math.sin(a0 + sign * phi));
  Object.assign(L, { n, rH, rise, t: da * rw });
  L.arc = { r0, r1, a0, da, sign, m };
  const steps = Math.max(2, Math.ceil(da / ((6 * Math.PI) / 180)));
  const outerSegs: SideSeg[] = [];
  const innerSegs: SideSeg[] = [];
  for (let i = 0; i < m; i++) {
    const p0 = i * da;
    const p1 = (i + 1) * da;
    const poly: Vec2[] = [];
    for (let k = 0; k <= steps; k++) poly.push(at(p0 + ((p1 - p0) * k) / steps, r0));
    for (let k = steps; k >= 0; k--) poly.push(at(p0 + ((p1 - p0) * k) / steps, r1));
    const front: [Vec2, Vec2] = [at(p0, r0), at(p0, r1)];
    const h = (i + 1) * rH;
    L.pieces.push({ kind: 'poly', poly, front, j: i, landing: false });
    L.treads.push({ poly, front, top: h, j: i, landing: false, piece: i });
    const mid = (p0 + p1) / 2;
    L.walk.push({
      poly,
      height: (p) => {
        let phi = sign * (Math.atan2(p.y, p.x) - a0);
        phi -= Math.round((phi - mid) / (2 * Math.PI)) * 2 * Math.PI;
        const frac = Math.max(0, Math.min(1, (phi - p0) / da));
        return rH * (i + 0.5 + frac);
      },
    });
    const pts: Vec2[] = [];
    for (let k = 0; k <= steps; k++) pts.push(at(p0 + ((p1 - p0) * k) / steps, rc));
    L.path.push({ piece: i, pts });
    const radial = (phi: number): Vec2 => v(Math.cos(a0 + sign * phi), Math.sin(a0 + sign * phi));
    const ha = (i + 1) * rH;
    const hb = (i + 2) * rH;
    outerSegs.push({ a: at(p0, r1), b: at(p1, r1), ha, hb, kind: 'winder', inward: scale(radial(mid), -1), piece: i, floor: i * rH, key: 'arc' });
    if (!spiral) innerSegs.push({ a: at(p0, r0), b: at(p1, r0), ha, hb, kind: 'winder', inward: radial(mid), piece: i, floor: i * rH, key: 'arc' });
  }
  // Turning right (clockwise going up) the centre is on the climber's right.
  if (sign === -1) {
    L.left.segs = outerSegs;
    L.right.segs = innerSegs;
  } else {
    L.left.segs = innerSegs;
    L.right.segs = outerSegs;
  }
  const end = m * da;
  L.bottom = sign === -1 ? [at(0, r1), at(0, r0)] : [at(0, r0), at(0, r1)];
  L.top = sign === -1 ? [at(end, r1), at(end, r0)] : [at(end, r0), at(end, r1)];
  if (spiral) {
    // A top landing at floor height fills the quarter of the (square)
    // stairwell past the last tread, so one can step off onto the floor.
    const S = spiralWellHalf(r1);
    const ue = v(Math.cos(a0 + sign * end), Math.sin(a0 + sign * end));
    const te = v(-sign * ue.y, sign * ue.x);
    let poly: Vec2[] = [v(-S, -S), v(S, -S), v(S, S), v(-S, S)];
    poly = clipToHalfPlane(clipToHalfPlane(poly, ue), te);
    const front: [Vec2, Vec2] = [at(end, r0), at(end, r1)];
    const pi = L.pieces.length;
    const j = m;
    L.pieces.push({ kind: 'poly', poly, front, j, landing: true });
    L.treads.push({ poly, front, top: rise, j, landing: true, piece: pi });
    L.walk.push({ poly, height: () => rise });
    const onSquare = (p: Vec2): boolean => Math.abs(Math.abs(p.x) - S) < 1e-6 || Math.abs(Math.abs(p.y) - S) < 1e-6;
    L.exits = [];
    for (let i = 0; i < poly.length; i++) {
      const p = poly[i];
      const q = poly[(i + 1) % poly.length];
      const sameSide = (Math.abs(p.x - q.x) < 1e-6 && Math.abs(Math.abs(p.x) - S) < 1e-6) || (Math.abs(p.y - q.y) < 1e-6 && Math.abs(Math.abs(p.y) - S) < 1e-6);
      if (onSquare(p) && onSquare(q) && sameSide) L.exits.push([p, q]);
    }
  }
  finishSides(L);
  return L;
}

/** Half the side of the square stairwell around a spiral stair of outer radius r1. */
export const spiralWellHalf = (r1: number): number => r1 + 1;

/** Clip a polygon to the half-plane dot(p, n) >= 0 (through the origin). */
function clipToHalfPlane(poly: Vec2[], n: Vec2): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const fp = dot(p, n);
    const fq = dot(q, n);
    if (fp >= -1e-9) out.push(p);
    if ((fp >= -1e-9) !== (fq >= -1e-9)) {
      const t = fp / (fp - fq);
      out.push(v(p.x + (q.x - p.x) * t, p.y + (q.y - p.y) * t));
    }
  }
  return out;
}

/** Lay out a stair for a total rise (landings: their height). */
export function layoutStair(s: Stair, rise: number, opts: LayoutOptions = {}): StairLayout {
  const r = Math.max(1, rise);
  let L: StairLayout;
  switch (s.type) {
    case 'ramp':
      L = rampLayout(s, r, opts);
      break;
    case 'landing':
      L = landingLayout(s, r);
      break;
    case 'l':
    case 'winder':
      L = lLayout(s, r, opts, s.type === 'winder');
      if (s.turn === 'left') L = mirror(L);
      break;
    case 'u':
      L = uLayout(s, r, opts);
      if (s.turn === 'left') L = mirror(L);
      break;
    case 'spiral':
    case 'curved':
      L = arcLayout(s, r, opts);
      break;
    default:
      L = straightLayout(s, r, opts);
  }
  L.treadThickness = s.treadThickness ?? TREAD_THICKNESS;
  computeBreak(L, s.breakAt);
  return L;
}

// ---------------------------------------------------------------------------
// Queries

/** Local outline polygons of the whole stair (one per piece). */
export function footprint(L: StairLayout): Vec2[][] {
  return L.pieces.map((p) => (p.kind === 'flight' ? rect(p.a, p.dir, p.len, p.across, p.width) : p.poly));
}

/** Local bounding box of a layout. */
export function layoutBounds(L: StairLayout): { minX: number; minY: number; maxX: number; maxY: number } {
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const poly of footprint(L)) {
    for (const p of poly) {
      minX = Math.min(minX, p.x);
      minY = Math.min(minY, p.y);
      maxX = Math.max(maxX, p.x);
      maxY = Math.max(maxY, p.y);
    }
  }
  if (minX === Infinity) return { minX: 0, minY: 0, maxX: 0, maxY: 0 };
  return { minX, minY, maxX, maxY };
}

/** Height of the walking surface (relative to the base) at a local point, or null when off the stair. */
export function walkHeightAt(L: StairLayout, p: Vec2, inside: (p: Vec2, poly: Vec2[]) => boolean): number | null {
  let best: number | null = null;
  for (const r of L.walk) {
    if (!inside(p, r.poly)) continue;
    const h = r.height(p);
    if (best === null || h > best) best = h;
  }
  return best;
}

/** Total walkline run of the stair. */
export function pathLength(L: StairLayout): number {
  let s = 0;
  for (const part of L.path) for (let i = 1; i < part.pts.length; i++) s += Math.hypot(part.pts[i].x - part.pts[i - 1].x, part.pts[i].y - part.pts[i - 1].y);
  return s;
}

/** Number of treads (landings excluded). */
export function treadsOf(L: StairLayout): number {
  return L.treads.filter((t) => !t.landing).length;
}
