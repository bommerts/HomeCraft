// Keeping doors and windows where they are while the walls holding them are
// stretched. Chief Architect leaves an opening in place when a wall that
// tees into (or corners with) its wall is moved: only the wall end moves.
// Opening offsets are measured from wall end `a`, so whenever an end of a
// wall moves because ANOTHER wall moved, its openings' offsets are
// re-measured from their absolute positions.
//
// Also keeping corners when a wall moves or turns: Chief edits walls joined
// end to end as an open polyline, and "adjacent segments may extend or
// contract in their original directions to maintain their connections"
// (Editing_Open_Polyline_Based_Objects; Make Parallel/Perpendicular: "adjacent
// edges extend or contract to maintain contact"). Pure: no DOM.

import { add, closestOnSegment, cross, dist, dot, lineIntersect, norm, perp, POINT_EPS, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import type { Opening, PlanData, Wall } from '../../core/model';

/** Absolute plan position of each opening's center, by opening id. */
export type OpeningAnchors = Map<string, Vec2>;

const round3 = (x: number): number => Math.round(x * 1000) / 1000;

/** Remember where the openings of `wallIds` are (call before moving their ends). */
export function anchorOpenings(d: PlanData, wallIds: Iterable<string>): OpeningAnchors {
  const ids = new Set(wallIds);
  const out: OpeningAnchors = new Map();
  if (!ids.size) return out;
  const walls = new Map(d.walls.filter((w) => ids.has(w.id)).map((w) => [w.id, w]));
  for (const o of d.openings) {
    const w = walls.get(o.wallId);
    if (!w) continue;
    out.set(o.id, add(w.a, scale(norm(sub(w.b, w.a)), o.offset)));
  }
  return out;
}

/**
 * Put the anchored openings back at their remembered positions, measured
 * along their (moved) walls. An opening that would fall off its wall is left
 * for normalization to clamp.
 */
export function restoreOpenings(d: PlanData, anchors: OpeningAnchors): void {
  if (!anchors.size) return;
  const walls = new Map<string, Wall>(d.walls.map((w) => [w.id, w]));
  for (const o of d.openings) {
    const p = anchors.get(o.id);
    if (!p) continue;
    const w = walls.get(o.wallId);
    if (!w) continue;
    const u = norm(sub(w.b, w.a));
    if (u.x === 0 && u.y === 0) continue;
    o.offset = round3(dot(sub(p, w.a), u));
  }
}

/**
 * Move every wall end on a level that sits at `from` to `to`, inside a
 * commit (attached walls stretch), keeping the doors and windows of those
 * walls where they are (Chief).
 */
export function moveWallEnd(d: PlanData, levelId: string, from: Vec2, to: Vec2): void {
  const attached = wallsWithEndAt(d, levelId, from, new Set());
  const anchors = anchorOpenings(d, attached.map((w) => w.id));
  for (const w of attached) {
    if (samePoint(w.a, from)) w.a = { ...to };
    if (samePoint(w.b, from)) w.b = { ...to };
  }
  restoreOpenings(d, anchors);
}

/** Wall ids to leave out (a Set, or the keys of a Map). */
type Ids = { has(id: string): boolean };

/** Walls on a level (other than `except`) with an end at p. */
export function wallsWithEndAt(d: PlanData, levelId: string, p: Vec2, except: Ids): Wall[] {
  return d.walls.filter((w) => w.levelId === levelId && !except.has(w.id) && (samePoint(w.a, p) || samePoint(w.b, p)));
}

// ---------------------------------------------------------------------------
// Corners that follow a moved or turned wall

/** One end of a wall. */
export interface WallEnd {
  id: string;
  end: 'a' | 'b';
}

/** A wall end and where it goes. */
export interface EndMove extends WallEnd {
  to: Vec2;
}

// ---------------------------------------------------------------------------
// Finding what is at a point without going through the whole plan (turning
// a whole floor works every corner out: a scan per corner made that
// quadratic in the walls)

/** Side (inches) of the cells walls and points are filed under. */
const CELL = 48;

const cellOf = (x: number): number => Math.floor(x / CELL);
const cellKey = (levelId: string, i: number, j: number): string => `${levelId}\n${i}\n${j}`;

/** The cells a square of half-side r (under CELL) about p overlaps: at most four. */
function cellsAbout(levelId: string, p: Vec2, r: number): string[] {
  const out: string[] = [];
  for (const i of new Set([cellOf(p.x - r), cellOf(p.x + r)])) for (const j of new Set([cellOf(p.y - r), cellOf(p.y + r)])) out.push(cellKey(levelId, i, j));
  return out;
}

/** Things at points of a plan's floors (filed by point, so those at a point are found at once). */
class PointIndex<T extends { levelId: string; p: Vec2 }> {
  private cells = new Map<string, T[]>();

  add(x: T): void {
    for (const k of cellsAbout(x.levelId, x.p, POINT_EPS)) {
      const list = this.cells.get(k);
      if (list) list.push(x);
      else this.cells.set(k, [x]);
    }
  }

  remove(x: T): void {
    for (const k of cellsAbout(x.levelId, x.p, POINT_EPS)) {
      const list = this.cells.get(k);
      const i = list ? list.indexOf(x) : -1;
      if (i >= 0) list!.splice(i, 1);
    }
  }

  /** Those at p (within POINT_EPS) on the level, in the order they were added. */
  at(levelId: string, p: Vec2): T[] {
    return (this.cells.get(cellKey(levelId, cellOf(p.x), cellOf(p.y))) ?? []).filter((x) => x.levelId === levelId && samePoint(x.p, p));
  }
}

/**
 * The walls of a plan filed by the cells they run through, so the walls at
 * a corner (ending there or teeing into it) are found without going through
 * every wall. A wall whose ends move afterwards is filed again (`update`).
 */
class WallGrid {
  private cells = new Map<string, Wall[]>();
  private filed = new Map<Wall, string[]>();
  /** Each wall's place in the plan's wall list: walls near a point come in that order, as a scan of the plan finds them. */
  private order = new Map<Wall, number>();

  constructor(walls: readonly Wall[]) {
    walls.forEach((w, i) => {
      this.order.set(w, i);
      this.file(w);
    });
  }

  /** Walls that may pass within POINT_EPS of p on the level (each still to be checked), in plan order. */
  near(levelId: string, p: Vec2): Wall[] {
    const list = this.cells.get(cellKey(levelId, cellOf(p.x), cellOf(p.y)));
    return list ? [...list].sort((x, y) => this.order.get(x)! - this.order.get(y)!) : [];
  }

  /** File a wall again after its ends moved. */
  update(w: Wall): void {
    if (!this.order.has(w)) return;
    for (const k of this.filed.get(w) ?? []) {
      const list = this.cells.get(k)!;
      list.splice(list.indexOf(w), 1);
    }
    this.file(w);
  }

  // Points along the wall at most CELL / 2 apart, each with the cells within
  // CELL / 2 of it: any point within POINT_EPS of the wall lies in one of them.
  private file(w: Wall): void {
    const keys = new Set<string>();
    const steps = Math.max(1, Math.ceil(dist(w.a, w.b) / (CELL / 2)));
    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      for (const k of cellsAbout(w.levelId, { x: w.a.x + (w.b.x - w.a.x) * t, y: w.a.y + (w.b.y - w.a.y) * t }, CELL / 2)) keys.add(k);
    }
    for (const k of keys) {
      const list = this.cells.get(k);
      if (list) list.push(w);
      else this.cells.set(k, [w]);
    }
    this.filed.set(w, [...keys]);
  }
}

/** An end of a turned wall as it was before the turn. */
type TurnedEnd = WallEnd & { levelId: string; p: Vec2 };

/** What turnedCorner looks up at a corner. */
interface Lookup {
  /** Walls that may be at p on the level (each still to be checked), in plan order. */
  walls(levelId: string, p: Vec2): readonly Wall[];
  /** Ends of turned walls that were at p before they turned, in the order the walls turned. */
  turnedAt(levelId: string, p: Vec2): TurnedEnd[];
}

/** Turned walls closer than this to parallel (the sine of 0.5°) end along one line. */
const PARALLEL = Math.sin(Math.PI / 360);
/**
 * A joined wall within 5° of a moving wall's line (or of its new line) says
 * nothing about where their corner goes: it follows the moving wall like a
 * collinear one. Lines that nearly agree cross far away, so the corner
 * would slide a long way along the joined wall (the move over the sine of
 * the angle between them).
 */
const COLLINEAR = Math.sin(Math.PI / 36);
/**
 * A corner that cannot slide along a joined wall (a wall would vanish or turn
 * around) follows the moving wall instead when the slide is more than this
 * many times the distance the moving wall's new line passes from the corner
 * (walls within about 15° of in line).
 */
const MAX_SLIDE = 4;
/** A wall that extends or contracts to keep a corner keeps at least this length and never turns around. */
const MIN_PIECE = 1;

const otherEnd = (end: 'a' | 'b'): 'a' | 'b' => (end === 'a' ? 'b' : 'a');
/** A point rounded to 0.001" (and never -0). */
const roundPoint = (p: Vec2): Vec2 => ({ x: round3(p.x) + 0, y: round3(p.y) + 0 });

/** The walls that meet a corner of a moving wall, and where their own lines put the corner. */
interface Corner {
  /** The point, when the walls met there agree on one (else the corner cannot follow along their lines). */
  point: Vec2 | null;
  /** Ends of the walls met there (other than the moving ones). */
  ends: WallEnd[];
  /** A curved wall is met there: its facets keep their arc, so the corner cannot follow along lines. */
  curved: boolean;
}

/**
 * The corner at `c` of a wall that moves or turns onto `line` (a point and a
 * unit direction; `was` is the wall's direction before). The walls ending
 * at `c` (other than `except`) keep their own lines, so the corner goes
 * where those lines cross the new line; when `c` lies on the middle of a
 * wall (a tee), the corner slides along that wall. Walls (nearly) collinear
 * with the moving wall or parallel to its new line say nothing about the
 * point (they just follow it); with `slack`, neither do walls the corner
 * would slide along more than MAX_SLIDE times the distance the new line
 * passes from it. Returns null when a wall would vanish or turn around, or
 * a tee would slide off the wall it meets. `walls`: the plan's walls, or
 * at least all those at `c`.
 */
function cornerOnLine(walls: readonly Wall[], levelId: string, c: Vec2, line: { p: Vec2; u: Vec2 }, was: Vec2, except: Ids, slack = false): Corner | null {
  const out: Corner = { point: null, ends: [], curved: false };
  const pts: Vec2[] = [];
  const off = Math.abs(cross(line.u, sub(c, line.p)));
  const crossing = (q: Vec2, u: Vec2): Vec2 | null => {
    if (Math.abs(cross(u, was)) < COLLINEAR || Math.abs(cross(u, line.u)) < COLLINEAR) return null;
    const x = lineIntersect(q, u, line.p, line.u);
    return x && slack && dist(x, c) > MAX_SLIDE * off + 0.01 ? null : x;
  };
  for (const o of walls) {
    if (o.levelId !== levelId || except.has(o.id)) continue;
    let joined = false;
    for (const end of ['a', 'b'] as const) {
      if (!samePoint(o[end], c)) continue;
      joined = true;
      out.ends.push({ id: o.id, end });
      if (o.curve) out.curved = true;
      const far = o[otherEnd(end)];
      const u = norm(sub(c, far));
      const q = crossing(far, u);
      if (!q) continue;
      if (dot(sub(q, far), u) < MIN_PIECE) return null;
      pts.push(q);
    }
    if (joined) continue;
    // A tee: the corner lies on the middle of `o`, which stays where it is.
    const L = dist(o.a, o.b);
    const on = closestOnSegment(c, o.a, o.b);
    if (L < 3 * POINT_EPS || on.d >= POINT_EPS || on.t * L <= POINT_EPS || on.t * L >= L - POINT_EPS) continue;
    const u = norm(sub(o.b, o.a));
    const q = crossing(o.a, u);
    if (!q) continue;
    const s = dot(sub(q, o.a), u);
    if (s < 0 || s > L) return null;
    pts.push(q);
  }
  if (!out.curved && pts.length && pts.every((q) => dist(q, pts[0]) < 0.01)) out.point = roundPoint(pts[0]);
  return out;
}

/** Ends of walls on a level (other than `except`) at p; `walls`: the plan's walls, or at least all those at p. */
function endsAtPoint(walls: readonly Wall[], levelId: string, p: Vec2, except: Ids): WallEnd[] {
  const out: WallEnd[] = [];
  for (const w of walls) {
    if (w.levelId !== levelId || except.has(w.id)) continue;
    if (samePoint(w.a, p)) out.push({ id: w.id, end: 'a' });
    if (samePoint(w.b, p)) out.push({ id: w.id, end: 'b' });
  }
  return out;
}

/**
 * The wall ends that move when wall `w` moves by `delta` together with the
 * walls in `moving` (which includes `w`), as Chief moves a segment of
 * connected walls: at each end, the walls joined there that stay extend or
 * contract along their own lines to meet the moved wall, and its end goes
 * to the same point. A corner shared with another moving wall, or one whose
 * joined walls give no single point (none, only (nearly) collinear ones,
 * curved ones or ones pointing different ways), moves by `delta` with every
 * wall end there, as before. When a wall would vanish or turn around, the
 * walls nearly in line there (see MAX_SLIDE) follow the moved wall instead;
 * returns null when one still would.
 */
export function segmentMoves(d: PlanData, w: Wall, delta: Vec2, moving: Set<string>): EndMove[] | null {
  return segmentAlong(d, w, delta, moving, false) ?? segmentAlong(d, w, delta, moving, true);
}

function segmentAlong(d: PlanData, w: Wall, delta: Vec2, moving: Set<string>, slack: boolean): EndMove[] | null {
  const was = norm(sub(w.b, w.a));
  const line = { p: add(w.a, delta), u: was };
  const to = { a: add(w.a, delta), b: add(w.b, delta) };
  const out: EndMove[] = [];
  for (const end of ['a', 'b'] as const) {
    const c = w[end];
    const shared = d.walls.some((o) => o.id !== w.id && o.levelId === w.levelId && moving.has(o.id) && (samePoint(o.a, c) || samePoint(o.b, c)));
    let ends: WallEnd[];
    if (w.curve || shared) ends = endsAtPoint(d.walls, w.levelId, c, moving);
    else {
      const corner = cornerOnLine(d.walls, w.levelId, c, line, was, moving, slack);
      if (!corner) return null;
      if (corner.point) to[end] = corner.point;
      ends = corner.ends;
    }
    for (const e of ends) out.push({ ...e, to: to[end] });
  }
  if (dot(sub(to.b, to.a), was) < MIN_PIECE) return null;
  return [{ id: w.id, end: 'a', to: to.a }, { id: w.id, end: 'b', to: to.b }, ...out];
}

/** The wall ends a plain move of `w` by `delta` moves: its own, and those of every wall joined at its ends that is not in `moving`. */
export function plainMoves(d: PlanData, w: Wall, delta: Vec2, moving: Set<string>): EndMove[] {
  const out: EndMove[] = [];
  for (const end of ['a', 'b'] as const) {
    const to = add(w[end], delta);
    out.push({ id: w.id, end, to });
    for (const e of endsAtPoint(d.walls, w.levelId, w[end], moving)) out.push({ ...e, to });
  }
  return out;
}

/**
 * Move wall ends inside a commit or preview, for a move of `w` by `delta`.
 * The doors and windows of `w` move with its line: across it by the part of
 * `delta` across it, and along it only when an end of `w` moved by the whole
 * `delta` (an end the walls it meets do not hold on their lines). A wall
 * whose ends are both held cannot move along itself, so neither do its
 * openings. Those of the other walls stay where they are.
 */
export function applyEndMoves(d: PlanData, w: Wall, delta: Vec2, moves: EndMove[]): void {
  const free = moves.some((m) => m.id === w.id && dist(m.to, add(w[m.end], delta)) < 1e-9);
  const shift = free ? delta : acrossWall(w, delta);
  const own = anchorOpenings(d, [w.id]);
  for (const [id, p] of own) own.set(id, add(p, shift));
  const kept = anchorOpenings(
    d,
    moves.map((m) => m.id).filter((id) => id !== w.id),
  );
  const walls = new Map(d.walls.map((x) => [x.id, x]));
  for (const m of moves) {
    const x = walls.get(m.id);
    if (x) x[m.end] = { ...m.to };
  }
  restoreOpenings(d, own);
  restoreOpenings(d, kept);
}

/**
 * Does a wall that is not in `except` meet an end of `w` at an angle (a
 * corner or a tee, more than 5° off its line)? Moving `w` along its own
 * length would then only stretch or skew the walls there.
 */
export function joinedAcross(d: PlanData, w: Wall, except: Set<string>): boolean {
  const was = norm(sub(w.b, w.a));
  for (const o of d.walls) {
    if (o.levelId !== w.levelId || o.id === w.id || except.has(o.id)) continue;
    for (const c of [w.a, w.b]) {
      let u: Vec2 | null = null;
      if (samePoint(o.a, c)) u = sub(o.b, o.a);
      else if (samePoint(o.b, c)) u = sub(o.a, o.b);
      else {
        const on = closestOnSegment(c, o.a, o.b);
        if (on.d < POINT_EPS && on.t > 0 && on.t < 1) u = sub(o.b, o.a);
      }
      if (u && Math.abs(cross(norm(u), was)) >= COLLINEAR) return true;
    }
  }
  return false;
}

/** The part of `delta` across wall `w` (perpendicular to it), to 0.001". */
export function acrossWall(w: Pick<Wall, 'a' | 'b'>, delta: Vec2): Vec2 {
  const n = perp(norm(sub(w.b, w.a)));
  return roundPoint(scale(n, dot(delta, n)));
}

/**
 * Keep the corners of walls that were turned in one edit (`turned`: each
 * wall's ends before it turned) with the walls that stayed (Chief's Make
 * Parallel/Perpendicular: "adjacent edges extend or contract to maintain
 * contact"). At each corner where the turned walls end along one line, the
 * walls that stayed extend or contract along their own lines to meet it and
 * the turned walls' ends go to the same point; a turned wall that tees into
 * a wall that stayed slides along it. Walls that stayed and cannot meet
 * the turned walls along their own lines (they are (nearly) in line with
 * them, or the turned walls end there along different lines) follow the
 * turned walls' end instead. Corners at curved walls, or where the turned
 * walls no longer end at one point, are left where the turn put them. Doors
 * and windows stay where they are (those in the turned walls where the turn
 * put them).
 */
export function followTurnedWalls(d: PlanData, turned: Map<string, { a: Vec2; b: Vec2 }>): void {
  const walls = new Map(d.walls.map((w) => [w.id, w]));
  // Every corner looks only at the walls near it: one index of the plan for the whole call.
  const grid = new WallGrid(d.walls);
  const wasEnds = new PointIndex<TurnedEnd>();
  for (const [id, was] of turned) {
    const w = walls.get(id);
    if (w) for (const end of ['a', 'b'] as const) wasEnds.add({ id, end, levelId: w.levelId, p: was[end] });
  }
  const look: Lookup = { walls: (levelId, p) => grid.near(levelId, p), turnedAt: (levelId, p) => wasEnds.at(levelId, p) };
  const moves: EndMove[] = [];
  const done = new PointIndex<{ levelId: string; p: Vec2 }>();
  for (const [id, was] of turned) {
    const w = walls.get(id);
    if (!w) continue;
    for (const end of ['a', 'b'] as const) {
      const c = was[end];
      if (done.at(w.levelId, c).length) continue;
      done.add({ levelId: w.levelId, p: c });
      moves.push(...turnedCorner(w.levelId, c, turned, walls, look));
    }
  }
  if (!moves.length) return;
  const anchors = anchorOpenings(
    d,
    moves.map((m) => m.id),
  );
  for (const m of moves) {
    const x = walls.get(m.id);
    if (x) x[m.end] = { ...m.to };
  }
  restoreOpenings(d, anchors);
}

/**
 * The wall ends that keep corner `c` (where walls in `turned` ended before
 * they turned) with the walls that stayed, as followTurnedWalls describes.
 * Empty when the corner stays as the turn put it.
 */
function turnedCorner(levelId: string, c: Vec2, turned: Map<string, { a: Vec2; b: Vec2 }>, walls: Map<string, Wall>, look: Lookup): EndMove[] {
  // The turned walls that ended here, which must all end at one point now.
  const group: WallEnd[] = look.turnedAt(levelId, c).flatMap((e) => (walls.get(e.id)?.levelId === levelId ? [{ id: e.id, end: e.end }] : []));
  if (!group.length) return [];
  const w = walls.get(group[0].id)!;
  const end = group[0].end;
  const q = w[end];
  if (group.some((e) => walls.get(e.id)!.curve || !samePoint(walls.get(e.id)![e.end], q))) return [];
  // The walls that stayed are those not turned.
  const except = turned;
  const near = look.walls(levelId, c);
  // Walls that stayed go to the turned walls' end (none curved, none vanishing).
  const follow = (ends: WallEnd[]): EndMove[] =>
    ends.every((e) => {
      const x = walls.get(e.id)!;
      return !x.curve && dist(q, x[otherEnd(e.end)]) >= MIN_PIECE;
    })
      ? ends.map((e) => ({ ...e, to: { ...q } }))
      : [];
  const u = norm(sub(q, w[otherEnd(end)]));
  const inLine = group.every((e) => {
    const g = walls.get(e.id)!;
    return Math.abs(cross(norm(sub(g[e.end], g[otherEnd(e.end)])), u)) < PARALLEL;
  });
  if (!inLine) return follow(endsAtPoint(near, levelId, c, except));
  const was = turned.get(w.id)!;
  const line = { p: q, u };
  const dir = norm(sub(was[end], was[otherEnd(end)]));
  const corner = cornerOnLine(near, levelId, c, line, dir, except) ?? cornerOnLine(near, levelId, c, line, dir, except, true);
  if (!corner || corner.curved) return [];
  const p = corner.point;
  if (!p) return follow(corner.ends);
  // The turned walls extend or contract along their new line; none may vanish or turn around.
  const ok = group.every((e) => {
    const g = walls.get(e.id)!;
    const far = g[otherEnd(e.end)];
    return dot(sub(p, far), norm(sub(q, far))) >= MIN_PIECE;
  });
  return ok ? [...group, ...corner.ends].map((e) => ({ ...e, to: p })) : [];
}

/** A corner kept by TurnedCorners: where turned walls ended before, and the wall ends moved to keep it. */
interface KeptCorner {
  levelId: string;
  p: Vec2;
  moves: EndMove[];
}

/**
 * Keeps the corners of walls turned one at a time in one edit (a selection
 * turned by the group rotate handle, Make Parallel/Perpendicular, Transform)
 * after every turn, as followTurnedWalls would once the whole edit is done,
 * so a drag's preview already shows what its drop will hold. Each turn works
 * the corners at the turned wall's ends out again from the walls as they
 * were and as turned, so the order the walls turn in does not matter. The
 * plan is indexed once for the edit (its walls by id and by where they run,
 * its doors and windows by wall), so turning every wall of a floor takes
 * time in proportion to its walls.
 */
export class TurnedCorners {
  /** Turned walls: their ends before the edit. */
  private was = new Map<string, { a: Vec2; b: Vec2 }>();
  /** The same ends, by where they were. */
  private wasEnds = new PointIndex<TurnedEnd>();
  /** Turned walls: their ends as turned, before their corners moved them. */
  private turned = new Map<string, { a: Vec2; b: Vec2 }>();
  /** Walls that stayed and were stretched to a corner: their ends before the edit. */
  private stayed = new Map<string, { a: Vec2; b: Vec2 }>();
  /** Offsets before the edit of the openings in those walls. */
  private offsets = new Map<string, number>();
  /** The wall ends moved to keep each corner, by where turned walls ended before. */
  private corners = new PointIndex<KeptCorner>();
  /** The plan as indexed for the edit (again when walls or openings are added or removed). */
  private ix: { walls: readonly Wall[]; count: number; byId: Map<string, Wall>; grid: WallGrid; openings: readonly Opening[]; openingCount: number; byWall: Map<string, Opening[]> } | null = null;

  /** Turn wall `w` (`turn` turns it in place), keeping the corners at its ends. */
  turn(d: PlanData, w: Wall, turn: () => void): void {
    const ix = this.index(d);
    const walls = ix.byId;
    const look: Lookup = { walls: (levelId, p) => ix.grid.near(levelId, p), turnedAt: (levelId, p) => this.wasEnds.at(levelId, p) };
    const moved = new Set([w.id]);
    // Its corners go back to how the turns alone left them (a wall that stayed so far, to how it was).
    const at = this.was.get(w.id) ?? this.stayed.get(w.id) ?? { a: { ...w.a }, b: { ...w.b } };
    for (const c of [at.a, at.b]) {
      for (const k of this.corners.at(w.levelId, c)) {
        for (const m of k.moves) {
          const x = walls.get(m.id);
          const back = this.turned.get(m.id) ?? this.stayed.get(m.id);
          if (x && back) x[m.end] = { ...back[m.end] };
          moved.add(m.id);
        }
        this.corners.remove(k);
      }
    }
    if (!this.was.has(w.id)) {
      this.was.set(w.id, { a: { ...at.a }, b: { ...at.b } });
      for (const end of ['a', 'b'] as const) this.wasEnds.add({ id: w.id, end, levelId: w.levelId, p: { ...at[end] } });
      this.keepOffsets(ix.byWall, w.id);
    }
    turn();
    this.turned.set(w.id, { a: { ...w.a }, b: { ...w.b } });
    for (const id of moved) this.refile(ix, id);
    for (const c of [at.a, at.b]) {
      if (this.corners.at(w.levelId, c).length) continue;
      const moves = turnedCorner(w.levelId, c, this.was, walls, look);
      if (!moves.length) continue;
      for (const m of moves) {
        const x = walls.get(m.id)!;
        if (!this.was.has(m.id) && !this.stayed.has(m.id)) {
          this.stayed.set(m.id, { a: { ...x.a }, b: { ...x.b } });
          this.keepOffsets(ix.byWall, m.id);
        }
        moved.add(m.id);
      }
      for (const m of moves) walls.get(m.id)![m.end] = { ...m.to };
      for (const m of moves) this.refile(ix, m.id);
      this.corners.add({ levelId: w.levelId, p: { ...c }, moves });
    }
    // Doors and windows stay where they were (those in turned walls where the turn put them).
    for (const id of moved) {
      const x = walls.get(id);
      const back = this.turned.get(id) ?? this.stayed.get(id);
      if (!x || !back) continue;
      const u = norm(sub(x.b, x.a));
      if (u.x === 0 && u.y === 0) continue;
      for (const o of ix.byWall.get(id) ?? []) {
        const off = this.offsets.get(o.id);
        if (off === undefined || o.wallId !== id) continue;
        o.offset = round3(dot(sub(add(back.a, scale(norm(sub(back.b, back.a)), off)), x.a), u));
      }
    }
  }

  /** A wall the edit moved some other way (a pasted copy turned on its own): the index files it again. */
  moved(w: Wall): void {
    this.ix?.grid.update(w);
  }

  /** The plan's wall `id`, found through the edit's index. */
  wall(d: PlanData, id: string): Wall | undefined {
    return this.index(d).byId.get(id);
  }

  /** The plan indexed for the edit; indexed again once walls or openings have been added or removed (a paste). */
  private index(d: PlanData): NonNullable<TurnedCorners['ix']> {
    let ix = this.ix;
    if (!ix || ix.walls !== d.walls || ix.count !== d.walls.length || ix.openings !== d.openings || ix.openingCount !== d.openings.length) {
      const byWall = new Map<string, Opening[]>();
      for (const o of d.openings) {
        const list = byWall.get(o.wallId);
        if (list) list.push(o);
        else byWall.set(o.wallId, [o]);
      }
      ix = { walls: d.walls, count: d.walls.length, byId: new Map(d.walls.map((x) => [x.id, x])), grid: new WallGrid(d.walls), openings: d.openings, openingCount: d.openings.length, byWall };
      this.ix = ix;
    }
    return ix;
  }

  private refile(ix: NonNullable<TurnedCorners['ix']>, id: string): void {
    const x = ix.byId.get(id);
    if (x) ix.grid.update(x);
  }

  private keepOffsets(byWall: Map<string, Opening[]>, wallId: string): void {
    for (const o of byWall.get(wallId) ?? []) if (o.wallId === wallId && !this.offsets.has(o.id)) this.offsets.set(o.id, o.offset);
  }
}
