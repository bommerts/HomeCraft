// Keeping doors and windows where they are while the walls holding them are
// stretched. Chief Architect leaves an opening in place when a wall that
// tees into (or corners with) its wall is moved: only the wall end moves.
// Opening offsets are measured from wall end `a`, so whenever an end of a
// wall moves because ANOTHER wall moved, its openings' offsets are
// re-measured from their absolute positions. Pure: no DOM.

import { add, dot, norm, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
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
