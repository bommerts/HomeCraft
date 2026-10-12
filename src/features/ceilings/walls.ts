// Walls and ceilings: walls under a vaulted or cathedral ceiling rise to
// meet it (a wall top-profile hook), and changing a room's ceiling height
// raises or lowers the walls around it (Chief Architect: walls generate to
// the ceiling height of the rooms they bound).

import type { App } from '../../core/app';
import { dot, sub } from '../../core/geometry';
import { ensureRoomTag, type PlanData, type Room } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { roomKind, wallKindOf } from '../../core/registry';
import { wallHooks, type WallProfilePoint } from '../walls/index';
import { fieldProfile, mergeProfiles, simplifyProfile, type ProfilePoint } from './geom';
import { raisesWalls, resolveCeiling, type ResolvedCeiling } from './resolve';

type WallIndex = Map<string, ResolvedCeiling[]>;

/** Rooms with sloped ceilings, by the ids of the walls around them (built once per 3D build). */
function wallIndex(ctx: Build3DContext): WallIndex {
  const key = 'ceilings:wall-index';
  let idx = ctx.shared.get(key) as WallIndex | undefined;
  if (idx) return idx;
  idx = new Map();
  for (const level of ctx.plan.levels) {
    for (const room of ctx.store.rooms(level.id)) {
      const r = resolveCeiling(ctx.app, room);
      if (!raisesWalls(r)) continue;
      for (const id of room.wallIds) {
        const list = idx.get(id) ?? [];
        list.push(r);
        idx.set(id, list);
      }
    }
  }
  ctx.shared.set(key, idx);
  return idx;
}

let evaluatingOthers = false;

/**
 * The wall's top raised to the sloped ceilings of the rooms it bounds
 * (absolute heights), or null when it bounds none. Other features' profiles
 * (e.g. gable walls under a roof) are merged in, keeping the higher top.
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
  for (const r of rooms) if (r.field) profile = mergeProfiles(profile, fieldProfile(w.a, w.b, w.thickness, s0, s1, r.field));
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
 * Inside a commit, after a room's ceiling height changed to `height`: set the
 * walls around the room to that height (a wall shared with a room whose
 * ceiling is higher keeps reaching that ceiling). Neighbouring rooms whose
 * ceiling followed their walls keep their ceiling height (it is pinned).
 */
export function adjustWallsToCeiling(app: App, d: PlanData, room: Room, height: number): void {
  const others = app.store.rooms(room.levelId).filter((r) => r.id !== room.id && r.wallIds.some((id) => room.wallIds.includes(id)));
  const before = new Map(others.map((r) => [r.id, wallTargetOf(app, r)]));
  for (const id of room.wallIds) {
    const w = d.walls.find((x) => x.id === id);
    if (!w) continue;
    // Railings and room dividers keep their own height (a porch's railings stay 36").
    const k = wallKindOf(w);
    if (k.hostsOpenings === false && k.exterior === false) continue;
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
    const walls = r.wallIds.map((id) => d.walls.find((x) => x.id === id)?.height).filter((x): x is number => typeof x === 'number');
    const now = walls.length ? Math.min(...walls) : h;
    if (Math.abs(now - h) < 1e-6) continue;
    const tag = ensureRoomTag(d, r);
    tag.ceiling = { ...(tag.ceiling ?? { type: 'flat' }), height: h };
  }
}
