// Doors and windows at T-junctions. Chief Architect keeps a wall whole where
// another wall's end meets its middle (a T); plans drawn before that have the
// wall split there (core addWallPieces). A door or window keeps to one
// stretch of its wall, between the wall's ends and its T's, just as it keeps
// to its piece of a split wall: the stretch is the piece, with the same end
// margins, so placing, dragging, resizing and pasting give the same result
// whichever way the wall is stored.

import { closestOnSegment, dot, POINT_EPS, sub, teePoints } from '../../core/geometry';
import { wallDir, wallLength, type Wall } from '../../core/model';

/** A stretch of a wall, as distances from its end a (s0 < s1). */
export interface WallSpan {
  s0: number;
  s1: number;
}

/**
 * Where other walls end on the middle of wall w (its T-junctions, as
 * core/geometry teePoints finds them), as distances from end a, in order.
 * `walls`: the plan's walls (any level).
 */
export function wallTees(walls: readonly Wall[], w: Wall): number[] {
  const near = [w];
  for (const x of walls) {
    if (x.id === w.id || x.levelId !== w.levelId) continue;
    if (closestOnSegment(x.a, w.a, w.b).d < POINT_EPS || closestOnSegment(x.b, w.a, w.b).d < POINT_EPS) near.push(x);
  }
  if (near.length < 2) return [];
  const u = wallDir(w);
  return (teePoints(near).get(w.id) ?? []).map((p) => dot(sub(p, w.a), u));
}

/**
 * Every wall's T-junctions at once (as wallTees gives them one wall at a
 * time), for the walls of one level: wall id -> distances from end a, in
 * order. Walls without T's are left out.
 */
export function levelTees(walls: readonly Wall[]): Map<string, number[]> {
  const out = new Map<string, number[]>();
  const byId = new Map(walls.map((w) => [w.id, w]));
  for (const [id, pts] of teePoints(walls as Wall[])) {
    const w = byId.get(id)!;
    const u = wallDir(w);
    out.set(id, pts.map((p) => dot(sub(p, w.a), u)));
  }
  return out;
}

/** The stretch of w between its ends and its T's (`tees`, in order) that holds s; at a T, the one before it (as splitWall keeps it). */
export function teeSpan(w: Wall, tees: readonly number[], s: number): WallSpan {
  let s0 = 0;
  let s1 = wallLength(w);
  for (const t of tees) {
    if (t < s) s0 = t;
    else {
      s1 = t;
      break;
    }
  }
  return { s0, s1 };
}

/** The stretch of wall w a door or window centred at s keeps to (`walls`: the plan's walls). */
export function openingSpan(walls: readonly Wall[], w: Wall, s: number): WallSpan {
  return teeSpan(w, wallTees(walls, w), s);
}

/** Every stretch of w between its ends and its T's (`tees`, in order). */
export function wallSpans(w: Wall, tees: readonly number[]): WallSpan[] {
  const cuts = [0, ...tees, wallLength(w)];
  const out: WallSpan[] = [];
  for (let i = 0; i + 1 < cuts.length; i++) out.push({ s0: cuts[i], s1: cuts[i + 1] });
  return out;
}

/**
 * The wall's top where a stretch starts: a raked wall (`heightB`, its top at
 * end b) split there would have that height (splitWall), so an opening's
 * height is limited by it as on such a piece.
 */
export function spanTop(w: Wall, span: WallSpan): number {
  const hb = (w as Wall & { heightB?: number }).heightB;
  if (span.s0 <= 0 || typeof hb !== 'number' || !Number.isFinite(hb)) return w.height;
  const L = wallLength(w);
  return L > 0 ? Math.round((w.height + ((hb - w.height) * span.s0) / L) * 1000) / 1000 : w.height;
}

/** Whole inches along the wall from the stretch's start, as from the end a of a piece split there. */
export function roundAlong(span: WallSpan, s: number): number {
  return span.s0 + Math.round(s - span.s0);
}
