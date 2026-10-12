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
import type { PlanData, Wall } from '../../core/model';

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

/** Walls on a level (other than `except`) with an end at p. */
export function wallsWithEndAt(d: PlanData, levelId: string, p: Vec2, except: Set<string>): Wall[] {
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
 * a tee would slide off the wall it meets.
 */
function cornerOnLine(d: PlanData, levelId: string, c: Vec2, line: { p: Vec2; u: Vec2 }, was: Vec2, except: Set<string>, slack = false): Corner | null {
  const out: Corner = { point: null, ends: [], curved: false };
  const pts: Vec2[] = [];
  const off = Math.abs(cross(line.u, sub(c, line.p)));
  const crossing = (q: Vec2, u: Vec2): Vec2 | null => {
    if (Math.abs(cross(u, was)) < COLLINEAR || Math.abs(cross(u, line.u)) < COLLINEAR) return null;
    const x = lineIntersect(q, u, line.p, line.u);
    return x && slack && dist(x, c) > MAX_SLIDE * off + 0.01 ? null : x;
  };
  for (const o of d.walls) {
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

/** Ends of walls on a level (other than `except`) at p. */
function endsAtPoint(d: PlanData, levelId: string, p: Vec2, except: Set<string>): WallEnd[] {
  const out: WallEnd[] = [];
  for (const w of wallsWithEndAt(d, levelId, p, except)) {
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
    if (w.curve || shared) ends = endsAtPoint(d, w.levelId, c, moving);
    else {
      const corner = cornerOnLine(d, w.levelId, c, line, was, moving, slack);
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
    for (const e of endsAtPoint(d, w.levelId, w[end], moving)) out.push({ ...e, to });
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
  const moves: EndMove[] = [];
  const done: { levelId: string; c: Vec2 }[] = [];
  for (const [id, was] of turned) {
    const w = walls.get(id);
    if (!w) continue;
    for (const end of ['a', 'b'] as const) {
      const c = was[end];
      if (done.some((x) => x.levelId === w.levelId && samePoint(x.c, c))) continue;
      done.push({ levelId: w.levelId, c });
      moves.push(...turnedCorner(d, w.levelId, c, turned, walls));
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
function turnedCorner(d: PlanData, levelId: string, c: Vec2, turned: Map<string, { a: Vec2; b: Vec2 }>, walls: Map<string, Wall>): EndMove[] {
  // The turned walls that ended here, which must all end at one point now.
  const group: WallEnd[] = [];
  for (const [id, was] of turned) {
    const g = walls.get(id);
    if (!g || g.levelId !== levelId) continue;
    for (const e of ['a', 'b'] as const) if (samePoint(was[e], c)) group.push({ id, end: e });
  }
  if (!group.length) return [];
  const w = walls.get(group[0].id)!;
  const end = group[0].end;
  const q = w[end];
  if (group.some((e) => walls.get(e.id)!.curve || !samePoint(walls.get(e.id)![e.end], q))) return [];
  const except = new Set(turned.keys());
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
  if (!inLine) return follow(endsAtPoint(d, levelId, c, except));
  const was = turned.get(w.id)!;
  const line = { p: q, u };
  const dir = norm(sub(was[end], was[otherEnd(end)]));
  const corner = cornerOnLine(d, levelId, c, line, dir, except) ?? cornerOnLine(d, levelId, c, line, dir, except, true);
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

/**
 * Keeps the corners of walls turned one at a time in one edit (a selection
 * turned by the group rotate handle, Make Parallel/Perpendicular, Transform)
 * after every turn, as followTurnedWalls would once the whole edit is done,
 * so a drag's preview already shows what its drop will hold. Each turn works
 * the corners at the turned wall's ends out again from the walls as they
 * were and as turned, so the order the walls turn in does not matter.
 */
export class TurnedCorners {
  /** Turned walls: their ends before the edit. */
  private was = new Map<string, { a: Vec2; b: Vec2 }>();
  /** Turned walls: their ends as turned, before their corners moved them. */
  private turned = new Map<string, { a: Vec2; b: Vec2 }>();
  /** Walls that stayed and were stretched to a corner: their ends before the edit. */
  private stayed = new Map<string, { a: Vec2; b: Vec2 }>();
  /** Offsets before the edit of the openings in those walls. */
  private offsets = new Map<string, number>();
  /** The wall ends moved to keep each corner (where turned walls ended before). */
  private corners: { levelId: string; c: Vec2; moves: EndMove[] }[] = [];

  /** Turn wall `w` (`turn` turns it in place), keeping the corners at its ends. */
  turn(d: PlanData, w: Wall, turn: () => void): void {
    const walls = new Map(d.walls.map((x) => [x.id, x]));
    const moved = new Set([w.id]);
    // Its corners go back to how the turns alone left them (a wall that stayed so far, to how it was).
    const at = this.was.get(w.id) ?? this.stayed.get(w.id) ?? { a: { ...w.a }, b: { ...w.b } };
    this.corners = this.corners.filter((k) => {
      if (k.levelId !== w.levelId || !(samePoint(k.c, at.a) || samePoint(k.c, at.b))) return true;
      for (const m of k.moves) {
        const x = walls.get(m.id);
        const back = this.turned.get(m.id) ?? this.stayed.get(m.id);
        if (x && back) x[m.end] = { ...back[m.end] };
        moved.add(m.id);
      }
      return false;
    });
    if (!this.was.has(w.id)) {
      this.was.set(w.id, { a: { ...at.a }, b: { ...at.b } });
      this.keepOffsets(d, w.id);
    }
    turn();
    this.turned.set(w.id, { a: { ...w.a }, b: { ...w.b } });
    for (const c of [at.a, at.b]) {
      if (this.corners.some((k) => k.levelId === w.levelId && samePoint(k.c, c))) continue;
      const moves = turnedCorner(d, w.levelId, c, this.was, walls);
      if (!moves.length) continue;
      for (const m of moves) {
        const x = walls.get(m.id)!;
        if (!this.was.has(m.id) && !this.stayed.has(m.id)) {
          this.stayed.set(m.id, { a: { ...x.a }, b: { ...x.b } });
          this.keepOffsets(d, m.id);
        }
        moved.add(m.id);
      }
      for (const m of moves) walls.get(m.id)![m.end] = { ...m.to };
      this.corners.push({ levelId: w.levelId, c: { ...c }, moves });
    }
    // Doors and windows stay where they were (those in turned walls where the turn put them).
    for (const o of d.openings) {
      const x = moved.has(o.wallId) ? walls.get(o.wallId) : undefined;
      const back = this.turned.get(o.wallId) ?? this.stayed.get(o.wallId);
      const off = this.offsets.get(o.id);
      if (!x || !back || off === undefined) continue;
      const u = norm(sub(x.b, x.a));
      if (u.x === 0 && u.y === 0) continue;
      o.offset = round3(dot(sub(add(back.a, scale(norm(sub(back.b, back.a)), off)), x.a), u));
    }
  }

  private keepOffsets(d: PlanData, wallId: string): void {
    for (const o of d.openings) if (o.wallId === wallId && !this.offsets.has(o.id)) this.offsets.set(o.id, o.offset);
  }
}
