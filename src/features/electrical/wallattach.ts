// Wall-mounted electrical devices hang on their wall, as in Chief Architect:
// they move with it when it is dragged, stretched, rotated or re-typed
// (thicker or thinner), hop to the right piece when it is split, and are
// deleted with it [M p.312: removing an object removes what is attached].
//
// Each wall device remembers its wall and that wall's geometry when it was
// last placed (PlacedObject.elecWall). After every edit the normalizer
// compares the wall with the remembered geometry and re-places the device:
//   - rigid moves (drag, move, rotate): same distance from the wall's start;
//   - one end dragged: same distance from the end that stayed;
//   - both ends changed otherwise: the same spot along the wall;
//   - its spot is no longer on that wall (split): the wall that now holds it;
//   - the wall is gone and nothing holds the spot: the device is deleted.
// A device the user moved (or a new one) attaches to the wall face its back
// sits on; one moved away from every wall keeps its place, unattached.
//
// Pure data logic (no registries) so it can be unit-tested.

import { add, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlacedObject, PlanData, Wall } from '../../core/model';
import type { WallAttachment } from './types';

export interface AttachRules {
  /** Is this object a wall-mounted device that hangs on walls? */
  isWallDevice(o: PlacedObject): boolean;
  /** Can devices hang on this wall (not railings, invisible walls...)? */
  hosts(w: Wall): boolean;
}

/** How far (inches) a device's back may be off a wall face and still count as on it. */
export const FACE_TOLERANCE = 1.5;
const EPS = 0.01;

const round = (v: number): number => Math.round(v * 1000) / 1000;

/** The direction a device faces (its front, away from the wall it hangs on). */
export function frontOf(o: Pick<PlacedObject, 'rotation'>): Vec2 {
  return { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
}

/** The point at the middle of a device's back (on the wall face when mounted). */
export function backOf(o: Pick<PlacedObject, 'x' | 'y' | 'rotation' | 'depth'>): Vec2 {
  return sub({ x: o.x, y: o.y }, scale(frontOf(o), o.depth / 2));
}

interface Line {
  a: Vec2;
  b: Vec2;
  t: number;
  L: number;
  u: Vec2;
  n: Vec2;
}

function line(a: Vec2, b: Vec2, t: number): Line {
  const d = sub(b, a);
  const L = Math.hypot(d.x, d.y);
  const u = L > 1e-9 ? scale(d, 1 / L) : { x: 1, y: 0 };
  return { a, b, t, L, u, n: perp(u) };
}

/** Where the device sits on a wall line: its side (+1 left of a->b, -1 right) and distance from a, if its back is on that face. */
function onFace(o: PlacedObject, ln: Line, tol: number): { side: 1 | -1; s: number; gap: number } | null {
  if (ln.L < 1) return null;
  const p = backOf(o);
  const off = dot(sub(p, ln.a), ln.n);
  const f = frontOf(o);
  const side: 1 | -1 = Math.abs(off) > 1e-6 ? (off > 0 ? 1 : -1) : dot(f, ln.n) >= 0 ? 1 : -1;
  const gap = Math.abs(Math.abs(off) - ln.t / 2);
  if (gap > tol) return null;
  if (dot(f, scale(ln.n, side)) < 0.9) return null;
  const s = dot(sub(p, ln.a), ln.u);
  if (s < -0.5 || s > ln.L + 0.5) return null;
  return { side, s, gap };
}

/** The hosting wall on the device's level whose face its back sits on (nearest face wins). */
export function findWallFace(walls: Wall[], o: PlacedObject, hosts: (w: Wall) => boolean, tol = FACE_TOLERANCE): { wall: Wall; side: 1 | -1; s: number } | null {
  let best: { wall: Wall; side: 1 | -1; s: number; gap: number } | null = null;
  for (const w of walls) {
    if (w.levelId !== o.levelId || !hosts(w)) continue;
    const hit = onFace(o, line(w.a, w.b, w.thickness), tol);
    if (hit && (!best || hit.gap < best.gap)) best = { wall: w, ...hit };
  }
  return best;
}

/** Put a device on a wall face at distance s from the wall's start (kept clear of the ends) and remember the wall. */
export function placeOnWall(o: PlacedObject, w: Wall, side: 1 | -1, s: number): void {
  const ln = line(w.a, w.b, w.thickness);
  const hw = Math.min(o.width / 2 + 0.5, ln.L / 2);
  const sc = Math.max(hw, Math.min(ln.L - hw, s));
  const front = scale(ln.n, side);
  const back = add(add(ln.a, scale(ln.u, sc)), scale(front, ln.t / 2));
  o.x = round(back.x + (front.x * o.depth) / 2);
  o.y = round(back.y + (front.y * o.depth) / 2);
  o.rotation = Math.atan2(-front.x, front.y);
  o.elecWall = attachment(w);
}

export function attachment(w: Wall): WallAttachment {
  return { wall: w.id, a: { x: w.a.x, y: w.a.y }, b: { x: w.b.x, y: w.b.y }, t: w.thickness };
}

const samePt = (p: Vec2, q: Vec2): boolean => Math.abs(p.x - q.x) < EPS && Math.abs(p.y - q.y) < EPS;

/**
 * Where a device at distance `s` along the remembered wall line goes on the
 * wall's new line (see the file comment for the rules).
 */
export function mapAlong(old: Line, now: Line, s: number, back: Vec2): number {
  const aSame = samePt(old.a, now.a);
  const bSame = samePt(old.b, now.b);
  if (!aSame && !bSame && samePt(old.a, now.b) && samePt(old.b, now.a)) return now.L - s;
  if (aSame && !bSame) return s;
  if (bSame && !aSame) return now.L - (old.L - s);
  if (Math.abs(old.L - now.L) < EPS) return s;
  return dot(sub(back, now.a), now.u);
}

/**
 * Keep every wall device on its wall (run after each edit). Returns the ids
 * of devices deleted because their wall was deleted.
 */
export function followWalls(d: PlanData, rules: AttachRules): string[] {
  const byId = new Map(d.walls.map((w) => [w.id, w]));
  const removed = new Set<string>();
  for (const o of d.objects) {
    if (!rules.isWallDevice(o)) {
      if (o.elecWall) delete o.elecWall;
      continue;
    }
    const ref = o.elecWall;
    const was = ref ? line(ref.a, ref.b, ref.t) : null;
    const sat = was ? onFace(o, was, 0.75) : null;
    const found = ref ? byId.get(ref.wall) : undefined;
    // A device copied to another floor still names a wall of the floor it came from: treat it as new.
    if (ref && was && sat && (!found || found.levelId === o.levelId)) {
      const w = found;
      if (w && rules.hosts(w)) {
        if (samePt(w.a, ref.a) && samePt(w.b, ref.b) && Math.abs(w.thickness - ref.t) < EPS) continue;
        const now = line(w.a, w.b, w.thickness);
        const s = mapAlong(was, now, sat.s, backOf(o));
        if (s >= -0.5 && s <= now.L + 0.5) {
          // Keep the side: flip only when the wall's endpoints were swapped (reversed), not on a >90 deg rotation.
          const reversed = samePt(ref.a, w.b) && samePt(ref.b, w.a);
          const side = reversed ? ((-sat.side) as 1 | -1) : sat.side;
          placeOnWall(o, w, side, s);
          continue;
        }
      }
      // The wall was deleted or no longer reaches the device's spot (split, or replaced by a
      // thicker or thinner wall): the wall that holds it now.
      const host = findWallFace(d.walls, o, rules.hosts) ?? (w ? null : findWallFace(d.walls, o, rules.hosts, 12));
      if (host) {
        placeOnWall(o, host.wall, host.side, host.s);
        continue;
      }
      if (!w) {
        removed.add(o.id);
        continue;
      }
      if (!rules.hosts(w)) {
        // Turned into a railing or an invisible wall: the device stays where it is, unattached.
        delete o.elecWall;
        continue;
      }
      // Shortened past the device: it stays at the wall's end.
      const now = line(w.a, w.b, w.thickness);
      placeOnWall(o, w, sat.side, Math.max(0, Math.min(now.L, mapAlong(was, now, sat.s, backOf(o)))));
      continue;
    }
    // New, pasted or moved by the user: hang it on the face its back is on, if any.
    const host = findWallFace(d.walls, o, rules.hosts);
    if (host) placeOnWall(o, host.wall, host.side, host.s);
    else if (o.elecWall) delete o.elecWall;
  }
  if (removed.size) d.objects = d.objects.filter((o) => !removed.has(o.id));
  return [...removed];
}
