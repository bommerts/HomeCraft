// Walls and ceilings: walls under a vaulted or cathedral ceiling rise to
// meet it (a wall top-profile hook), and changing a room's ceiling height
// raises or lowers the walls around it (Chief Architect: walls generate to
// the ceiling height of the rooms they bound).

import type { App } from '../../core/app';
import { dist, dot, sub } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type Room, type Wall } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { roomKind, wallKindOf } from '../../core/registry';
import { wallTopAt } from '../rooms/faces';
import { isRaked } from '../walls/data';
import { wallHooks, type WallProfilePoint } from '../walls/index';
import { fieldProfile, mergeProfiles, simplifyProfile, type ProfilePoint } from './geom';
import { raisesWalls, resolveCeiling, type ResolvedCeiling } from './resolve';

/** A room with a sloped ceiling along a wall: the spans of the wall it runs along (from end a, joined where they touch). */
interface WallRoom {
  r: ResolvedCeiling;
  spans: [number, number][];
}

type WallIndex = Map<string, WallRoom[]>;

/** Rooms with sloped ceilings, once per room, by the ids of the walls around them (built once per 3D build). */
function wallIndex(ctx: Build3DContext): WallIndex {
  const key = 'ceilings:wall-index';
  let idx = ctx.shared.get(key) as WallIndex | undefined;
  if (idx) return idx;
  idx = new Map();
  for (const level of ctx.plan.levels) {
    for (const room of ctx.store.rooms(level.id)) {
      const r = resolveCeiling(ctx.app, room);
      if (!raisesWalls(r)) continue;
      const mine = new Map<string, WallRoom>();
      for (const e of room.edges) {
        let entry = mine.get(e.wallId);
        if (!entry) {
          mine.set(e.wallId, (entry = { r, spans: [] }));
          idx.set(e.wallId, [...(idx.get(e.wallId) ?? []), entry]);
        }
        entry.spans.push([e.s0, e.s1]);
      }
      for (const entry of mine.values()) {
        const joined: [number, number][] = [];
        for (const sp of entry.spans.sort((p, q) => p[0] - q[0])) {
          const last = joined[joined.length - 1];
          if (last && sp[0] <= last[1] + 1e-3) last[1] = Math.max(last[1], sp[1]);
          else joined.push([sp[0], sp[1]]);
        }
        entry.spans = joined;
      }
    }
  }
  ctx.shared.set(key, idx);
  return idx;
}

let evaluatingOthers = false;

/**
 * The wall's top raised to the sloped ceilings of the rooms it bounds
 * (absolute heights), or null when it bounds none. Chief keeps a wall whole
 * where another wall tees into it, so each room raises it only along its own
 * span (out to the wall's mitred end where the span reaches it), stepping
 * just past the T where the room ends. Other features' profiles (e.g. gable
 * walls under a roof) are merged in, keeping the higher top.
 */
export function ceilingWallProfile(ctx: Build3DContext, wallId: string): WallProfilePoint[] | null {
  if (evaluatingOthers) return null;
  const w = ctx.store.wall(wallId);
  if (!w) return null;
  const rooms = wallIndex(ctx).get(w.id);
  if (!rooms?.length) return null;
  const elev = ctx.elevation(w.levelId);
  const u = sub(w.b, w.a);
  const L = Math.hypot(u.x, u.y);
  if (L < 1e-6) return null;
  const ud = { x: u.x / L, y: u.y / L };
  // The wall's full extent including its mitred corners.
  const o = ctx.store.outline(w.id);
  const ends = o ? [o.aLeft, o.aRight, o.bLeft, o.bRight].map((p) => dot(sub(p, w.a), ud)) : [0, L];
  const s0 = Math.min(0, ...ends);
  const s1 = Math.max(L, ...ends);
  let profile: ProfilePoint[] = [
    { s: s0, y: w.height },
    { s: s1, y: w.height },
  ];
  for (const { r, spans } of rooms) {
    if (!r.field) continue;
    for (const [a, b] of spans) {
      const lo = a <= 1e-3 ? s0 : a;
      const hi = b >= L - 1e-3 ? s1 : b;
      // Flat beyond the room's span.
      const before = lo > s0 ? [{ s: s0, y: w.height }, { s: lo - 0.01, y: w.height }] : [];
      const after = hi < s1 ? [{ s: hi + 0.01, y: w.height }, { s: s1, y: w.height }] : [];
      profile = mergeProfiles(profile, [...before, ...fieldProfile(w.a, w.b, w.thickness, lo, hi, r.field), ...after]);
    }
  }
  if (profile.every((p) => p.y <= w.height + 1e-3)) return null;
  let abs = profile.map((p) => ({ s: p.s, y: p.y + elev }));
  evaluatingOthers = true;
  try {
    for (const hook of wallHooks.topProfile) {
      if (hook === topProfileHook) continue;
      let other: WallProfilePoint[] | null = null;
      try {
        other = hook(ctx, w);
      } catch (err) {
        console.error('Wall hook failed', err);
      }
      if (other && other.length) {
        abs = mergeProfiles(abs, [...other].sort((a, b) => a.s - b.s));
        break;
      }
    }
  } finally {
    evaluatingOthers = false;
  }
  return simplifyProfile(abs);
}

/** The hook pushed onto wallHooks.topProfile. */
export const topProfileHook = (ctx: Build3DContext, wall: { id: string }): WallProfilePoint[] | null => ceilingWallProfile(ctx, wall.id);

// ---------------------------------------------------------------------------
// Adjusting wall heights to a ceiling

/** Ceiling height of a room for wall purposes (null: it has no ceiling to reach). */
function wallTargetOf(app: App, room: Room): number | null {
  const kind = roomKind(room);
  if (kind === 'exterior' || kind === 'attic') return null;
  const r = resolveCeiling(app, room, true);
  return r.type === 'none' ? null : r.base;
}

/**
 * Raise a raked wall until its top reaches `target` along the spans (from end
 * a) of the room beside it, never lowering it: its low end comes up, the top
 * turning about the high end, or it goes level at `target` when that is above
 * both ends. A wall split at its T's comes up piece by piece beside the room;
 * a whole wall keeps one slope, so past the room it ends up at or above where
 * its pieces would be (above the ceilings there).
 */
function raiseRaked(w: Wall, target: number, spans: [number, number][]): void {
  const L = dist(w.a, w.b);
  const ha = w.height;
  const hb = w.heightB as number;
  const up = hb > ha;
  // The room's lowest point along the wall: nearest the low end.
  const s = !spans.length ? (up ? 0 : L) : up ? Math.min(...spans.map((x) => x[0])) : Math.max(...spans.map((x) => x[1]));
  if (!(L > 0) || ha + ((hb - ha) * s) / L >= target - 1e-3) return;
  const round = (x: number): number => Math.round(x * 1000) / 1000;
  if (target >= Math.max(ha, hb) - 1e-3) {
    w.height = round(target);
    delete w.heightB;
  } else if (up) {
    const t = s / L;
    w.height = round((target - hb * t) / (1 - t));
  } else {
    const t = (L - s) / L;
    w.heightB = round((target - ha * t) / (1 - t));
  }
}

/**
 * Inside a commit, after a room's ceiling height changed to `height`: set the
 * walls around the room to that height. A wall has one height, and Chief
 * keeps a wall whole where another wall tees into it, so a wall running past
 * several rooms takes the highest ceiling along it (a wall shared with a
 * room whose ceiling is higher keeps reaching that ceiling). A raked wall is
 * never lowered: it comes up to the ceiling along the room (raiseRaked).
 * Neighbouring rooms whose ceiling followed their walls keep their ceiling
 * height (it is pinned).
 */
export function adjustWallsToCeiling(app: App, d: PlanData, room: Room, height: number): void {
  // (A room lists a wall once per edge: twice for a wall it runs along on both sides of a T.)
  const ids = new Set(room.wallIds);
  const others = app.store.rooms(room.levelId).filter((r) => r.id !== room.id && r.wallIds.some((id) => ids.has(id)));
  const before = new Map(others.map((r) => [r.id, wallTargetOf(app, r)]));
  for (const id of ids) {
    const w = d.walls.find((x) => x.id === id);
    if (!w) continue;
    // Railings and room dividers keep their own height (a porch's railings stay 36").
    const k = wallKindOf(w);
    if (k.hostsOpenings === false && k.exterior === false) continue;
    if (isRaked(w)) {
      raiseRaked(w, height, room.edges.filter((e) => e.wallId === id).map((e): [number, number] => [e.s0, e.s1]));
      continue;
    }
    let target = height;
    for (const r of others) {
      const h = before.get(r.id);
      if (h !== null && h !== undefined && r.wallIds.includes(id)) target = Math.max(target, h);
    }
    w.height = Math.round(target * 1000) / 1000;
  }
  // A neighbour whose ceiling followed its (lowest) wall keeps its height.
  for (const r of others) {
    const h = before.get(r.id);
    if (h === null || h === undefined || r.tag?.ceiling?.height !== undefined) continue;
    const walls: number[] = [];
    for (const e of r.edges) {
      const w = d.walls.find((x) => x.id === e.wallId);
      if (!w || typeof w.height !== 'number') continue;
      const k = wallKindOf(w);
      if (k.hostsOpenings === false && k.exterior === false) continue;
      walls.push(wallTopAt(w, e.s0));
    }
    const now = walls.length ? Math.min(...walls) : h;
    if (Math.abs(now - h) < 1e-6) continue;
    const tag = ensureRoomTag(d, r);
    tag.ceiling = { ...(tag.ceiling ?? { type: 'flat' }), height: h };
  }
}
