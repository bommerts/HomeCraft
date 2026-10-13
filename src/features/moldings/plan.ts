// Moldings of the rooms in a plan: what each room gets, at which height,
// and where it runs. Shared by the 3D builder, the room panel, the molding
// report and the estimator. No DOM.

import type { Vec2 } from '../../core/geometry';
import type { PlanData, PlanStore, Room } from '../../core/model';
import { roomKind } from '../../core/registry';
import { planType } from '../room-types/types';
import { roomFloorOffset } from '../rooms/structure';
import { profileById, sizedOutline, type MoldingProfile } from './profiles';
import { roomRuns, runsLength, type MoldingRun } from './runs';
import { builtinTypeInfo, effectiveMoldings, moldingDefaults, type MoldingItem, type MoldingType, type TypeMoldingInfo } from './settings';

/**
 * Finished ceiling height of a room above its level's floor: the ceilings
 * feature's per-room height if set, else its lowest wall (where it runs
 * along the room: a raked top slopes from `height` at a to `heightB` at b).
 */
export function roomCeiling(store: PlanStore, room: Room): number {
  const c = (room.tag as { ceiling?: { height?: unknown } } | undefined)?.ceiling?.height;
  if (typeof c === 'number' && Number.isFinite(c) && c > 12) return c;
  const hs: number[] = [];
  room.wallIds.forEach((id, i) => {
    const w = store.wall(id);
    if (!w) return;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    const rise = typeof w.heightB === 'number' && Number.isFinite(w.heightB) && L > 0 ? (w.heightB - w.height) / L : 0;
    const e = room.edges?.[i];
    hs.push(Math.min(w.height + rise * (e?.s0 ?? 0), w.height + rise * (e?.s1 ?? L)));
  });
  return hs.length ? Math.min(...hs) : store.level(room.levelId)?.height ?? 96;
}

/** A room type's molding info as the plan defines it (Room Types dialog). */
export function typeInfo(d: PlanData, typeId: string | undefined, kind: Parameters<typeof builtinTypeInfo>[1]): TypeMoldingInfo {
  const t = planType(d, typeId);
  if (!t) return builtinTypeInfo(typeId, kind);
  return { trim: t.trim, chairRail: t.chairRail, moldings: t.moldings };
}

/** The moldings a room has (its own list, its type's, or the floor defaults). */
export function roomMoldingList(store: PlanStore, room: Room): MoldingItem[] {
  return effectiveMoldings(room.tag, typeInfo(store.data, room.tag?.type, roomKind(room)), moldingDefaults(store.data.settings));
}

/**
 * The outline an item sweeps, in (x out from the wall, y up) inches around
 * its reference: base and chair rail profiles stand on y = 0, crown hangs
 * from y = 0, whatever the profile's own family; the horizontal offset
 * moves it off the wall.
 */
export function itemOutline(item: MoldingItem): Vec2[] {
  const p = profileById(item.profile);
  if (!p) return [];
  const pts = sizedOutline(p, item.height, item.width);
  let y0 = Infinity;
  let y1 = -Infinity;
  for (const q of pts) {
    y0 = Math.min(y0, q.y);
    y1 = Math.max(y1, q.y);
  }
  const dy = item.type === 'crown' ? -y1 : -y0;
  const dx = item.hOffset ?? 0;
  if (Math.abs(dy) < 1e-12 && Math.abs(dx) < 1e-12) return pts;
  return pts.map((q) => ({ x: q.x + dx, y: q.y + dy }));
}

/** Vertical extent [y0, y1] of an item's outline around its reference. */
export function itemExtent(item: MoldingItem): { y0: number; y1: number } {
  const pts = itemOutline(item);
  if (!pts.length) return { y0: 0, y1: 0 };
  return { y0: Math.min(...pts.map((q) => q.y)), y1: Math.max(...pts.map((q) => q.y)) };
}

/** Height of an item's reference above the level's floor in a room with floor `floor` and ceiling `ceiling`. */
export function itemReference(item: MoldingItem, floor: number, ceiling: number): number {
  return item.type === 'crown' ? ceiling - (item.vOffset ?? 0) : floor + (item.vOffset ?? 0);
}

export interface PlacedMolding {
  item: MoldingItem;
  type: MoldingType;
  profile: MoldingProfile;
  /** Index in the room's list (surface keys of a stacked molding). */
  index: number;
  /** Height of the profile's reference above the level's floor. */
  y: number;
  /** Heights the molding occupies above the level's floor. */
  y0: number;
  y1: number;
  outline: Vec2[];
  runs: MoldingRun[];
  /** Length along the wall faces, inches. */
  length: number;
}

/** Every molding of a room with its runs. */
export function roomMoldings(store: PlanStore, room: Room): PlacedMolding[] {
  const list = roomMoldingList(store, room);
  const out: PlacedMolding[] = [];
  const ceiling = roomCeiling(store, room);
  const floor = roomFloorOffset(room.tag);
  list.forEach((item, index) => {
    const profile = profileById(item.profile);
    if (!profile) return;
    const outline = itemOutline(item);
    const ext = itemExtent(item);
    const y = itemReference(item, floor, ceiling);
    const y0 = y + ext.y0;
    const y1 = y + ext.y1;
    // A chair rail above the ceiling (or crown below the floor) is meaningless.
    if (y0 < floor - 0.01 || y1 > ceiling + 0.01) return;
    const runs = roomRuns(store, room, y0, y1);
    if (!runs.length) return;
    out.push({ item, type: item.type, profile, index, y, y0, y1, outline, runs, length: runsLength(runs) });
  });
  return out;
}

export interface MoldingTotal {
  type: MoldingType;
  profile: MoldingProfile;
  /** Height of the profile the total is for. */
  size: number;
  /** Inches along the walls. */
  length: number;
  /** Rooms (and molding polylines) it is in. */
  rooms: number;
}

/** Add placed moldings to totals by type, profile and size. */
export function addToTotals(map: Map<string, MoldingTotal>, placed: { type: MoldingType; profile: MoldingProfile; item: MoldingItem; length: number }[]): void {
  const seen = new Set<string>();
  for (const m of placed) {
    const size = Math.round(m.item.height * 8) / 8;
    const key = `${m.type}|${m.profile.id}|${size}`;
    let t = map.get(key);
    if (!t) map.set(key, (t = { type: m.type, profile: m.profile, size, length: 0, rooms: 0 }));
    t.length += m.length;
    if (!seen.has(key)) t.rooms += 1;
    seen.add(key);
  }
}

const TYPE_ORDER: Record<MoldingType, number> = { base: 0, chair: 1, crown: 2 };

export function sortTotals(map: Map<string, MoldingTotal>): MoldingTotal[] {
  return [...map.values()].sort((a, b) => TYPE_ORDER[a.type] - TYPE_ORDER[b.type] || a.profile.label.localeCompare(b.profile.label) || a.size - b.size);
}

/** Lengths by molding type and profile over the given rooms (default: every room on every floor). */
export function moldingTotals(store: PlanStore, rooms: Room[] = store.allRooms()): MoldingTotal[] {
  const map = new Map<string, MoldingTotal>();
  for (const room of rooms) addToTotals(map, roomMoldings(store, room));
  return sortTotals(map);
}

/** Waste allowance and stock length for estimates. */
export const WASTE = 0.1;
export const STICK_FEET = 16;

/** Linear feet to order (with waste) and the number of 16' sticks. */
export function orderQuantity(lengthInches: number): { lf: number; sticks: number } {
  const lf = Math.ceil((lengthInches / 12) * (1 + WASTE) - 1e-6);
  return { lf, sticks: Math.ceil(lf / STICK_FEET) };
}
