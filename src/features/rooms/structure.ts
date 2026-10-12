// Per-room structure (Chief Architect's Room Specification STRUCTURE panel
// [M p.466–470]): the room's floor height relative to its floor level —
// sunken living rooms, step-down garages, raised landings — and its floor
// finish thickness; plus the room's plan fill. Pure data helpers, no DOM.

import type { RoomTag } from '../../core/model';

declare module '../../core/model' {
  interface RoomTag {
    /**
     * Floor height relative to the floor level's (Chief: Relative Floor
     * height); negative = sunken. Absent = Default (level with the floor).
     */
    floorOffset?: number;
    /** Plan fill colour of the room ('' = no fill); absent = its room type's. */
    fill?: string;
  }
}

/** Limits of a room's floor offset (inches). */
export const FLOOR_OFFSET_MIN = -60;
export const FLOOR_OFFSET_MAX = 60;

/** Thickness of the floor finish over the subfloor. */
export const FLOOR_FINISH = 0.75;

/** A room's floor height above (below, if negative) its level's floor. */
export function roomFloorOffset(tag: Pick<RoomTag, 'floorOffset'> | undefined): number {
  const v = Number(tag?.floorOffset);
  if (!Number.isFinite(v) || !v) return 0;
  return Math.max(FLOOR_OFFSET_MIN, Math.min(FLOOR_OFFSET_MAX, v));
}

/** A floor offset to store: rounded to 1/16", 0 becomes absent. */
export function cleanFloorOffset(v: number): number | undefined {
  if (!Number.isFinite(v)) return undefined;
  const r = Math.round(Math.max(FLOOR_OFFSET_MIN, Math.min(FLOOR_OFFSET_MAX, v)) * 16) / 16;
  return Math.abs(r) < 1e-9 ? undefined : r;
}
