// Room areas for labels and the Area Summary: interior and standard area of
// each room, whether it counts as living area, and per-floor totals by
// room function. Works on a PlanStore (no DOM), unit-tested.

import type { PlanStore, Room } from '../../core/model';
import { roomKind, roomTypes, wallKindOf, type RoomKind } from '../../core/registry';
import { wallTopAt } from '../rooms/faces';
import { roomFrame, standardArea, formatRoomDims } from './labels';
import { planType } from './types';

/** Lowest wall height around a room (each wall's top where the room's edge along it starts), else the level height (the core ceiling rule). */
export function roomWallHeight(store: PlanStore, room: Room): number {
  const hs: number[] = [];
  for (const e of room.edges) {
    const w = store.wall(e.wallId);
    if (!w || typeof w.height !== 'number') continue;
    const k = wallKindOf(w);
    if (k.hostsOpenings === false && k.exterior === false) continue;
    hs.push(wallTopAt(w, e.s0));
  }
  return hs.length ? Math.min(...hs) : store.level(room.levelId)?.height ?? 96;
}

/**
 * Is a room's edge on an exterior stretch of its wall? A wall a garage or a
 * wing tees into is exterior along part of its length only.
 */
export function edgeIsExterior(store: PlanStore, room: Room, i: number): boolean {
  const e = room.edges[i];
  if (!e) return false;
  return (store.exteriorStretches(room.levelId).get(e.wallId) ?? []).some((st) => st.s0 < e.s1 - 1e-6 && st.s1 > e.s0 + 1e-6);
}

/** Standard Area of a room: to the centre of interior walls and the outside face of exterior walls (per stretch: PlanStore.exteriorStretches). */
export function roomStandardArea(store: PlanStore, room: Room): number {
  const exterior = room.edges.map((_e, i) => edgeIsExterior(store, room, i));
  const thickness = room.wallIds.map((id) => store.wall(id)?.thickness ?? 0);
  return standardArea(room.center, exterior, thickness);
}

/** Does a room's type count toward Living Area? (Room Type Defaults; by Function: interior rooms.) */
export function typeCountsAsLiving(store: PlanStore, room: Room): boolean {
  return planType(store.data, room.tag?.type)?.living ?? roomKind(room) === 'interior';
}

/** Does a room count toward Living Area? (by its type, with a ceiling of at least 48", unless set per room [M p.454]). */
export function countsAsLiving(store: PlanStore, room: Room): boolean {
  if (typeof room.tag?.livingArea === 'boolean') return room.tag.livingArea;
  return typeCountsAsLiving(store, room) && roomWallHeight(store, room) >= 48;
}

/** Does a room's type count toward the Conditioned Area? (by Function: interior and Open Below rooms.) */
export function typeCountsAsConditioned(store: PlanStore, room: Room): boolean {
  const k = roomKind(room);
  return planType(store.data, room.tag?.type)?.conditioned ?? (k === 'interior' || k === 'open-below');
}

/** Does a room count toward the Conditioned Area? */
export function countsAsConditioned(store: PlanStore, room: Room): boolean {
  if (typeof room.tag?.conditioned === 'boolean') return room.tag.conditioned;
  return typeCountsAsConditioned(store, room);
}

export function typeLabelOf(room: Room): string {
  const t = room.tag?.type;
  if (!t || t === 'unspecified') return 'Unspecified';
  return roomTypes.get(t)?.label ?? t;
}

/** Display name for lists: the room's name, else its type label, else "Room". */
export function listName(room: Room): string {
  const t = room.tag?.type;
  return room.tag?.name || (t && t !== 'unspecified' ? roomTypes.get(t)?.label : undefined) || 'Room';
}

export interface RoomAreaRow {
  levelId: string;
  levelName: string;
  roomId: string;
  name: string;
  type: string;
  kind: RoomKind;
  dims: string;
  interior: number;
  standard: number;
  living: boolean;
  conditioned: boolean;
}

export function areaRows(store: PlanStore): RoomAreaRow[] {
  const rows: RoomAreaRow[] = [];
  for (const level of store.data.levels) {
    for (const room of store.rooms(level.id)) {
      const f = roomFrame(room.inner);
      rows.push({
        levelId: level.id,
        levelName: level.name,
        roomId: room.id,
        name: listName(room),
        type: typeLabelOf(room),
        kind: roomKind(room),
        dims: formatRoomDims(f.width, f.depth),
        interior: room.area,
        standard: roomStandardArea(store, room),
        living: countsAsLiving(store, room),
        conditioned: countsAsConditioned(store, room),
      });
    }
  }
  return rows;
}

export interface FloorSummary {
  levelId: string;
  levelName: string;
  /** Standard area of rooms counted as living area. */
  living: number;
  garage: number;
  /** Porches (covered, not living). */
  porch: number;
  /** Decks, balconies and patios. */
  exterior: number;
  /** Everything else not in the living area (attics, unfinished rooms excluded by hand...). Open-below rooms are not counted. */
  other: number;
  /** Standard area of rooms in the Conditioned Area. */
  conditioned: number;
  /** Interior area of all rooms that have a floor. */
  interior: number;
}

/** Per-floor totals (standard area) by function, in level order. */
export function floorSummaries(store: PlanStore, rows: RoomAreaRow[] = areaRows(store)): FloorSummary[] {
  return store.data.levels.map((level) => {
    const s: FloorSummary = { levelId: level.id, levelName: level.name, living: 0, garage: 0, porch: 0, exterior: 0, other: 0, conditioned: 0, interior: 0 };
    for (const r of rows) {
      if (r.levelId !== level.id) continue;
      if (r.conditioned) s.conditioned += r.standard;
      if (r.kind === 'open-below') continue;
      s.interior += r.interior;
      if (r.living) s.living += r.standard;
      else if (r.kind === 'garage') s.garage += r.standard;
      else if (r.kind === 'porch') s.porch += r.standard;
      else if (r.kind === 'exterior') s.exterior += r.standard;
      else s.other += r.standard;
    }
    return s;
  });
}

/** Sum of a list of floor summaries. */
export function totalSummary(floors: FloorSummary[]): Omit<FloorSummary, 'levelId' | 'levelName'> {
  const t = { living: 0, garage: 0, porch: 0, exterior: 0, other: 0, conditioned: 0, interior: 0 };
  for (const f of floors) {
    t.living += f.living;
    t.garage += f.garage;
    t.porch += f.porch;
    t.exterior += f.exterior;
    t.other += f.other;
    t.interior += f.interior;
    t.conditioned += f.conditioned;
  }
  return t;
}
