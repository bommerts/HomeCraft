// Edit > Reset to Defaults (Chief Architect [M p.118]): put objects in the
// plan back on their defaults, for the current floor or all floors:
//
//   Floor and/or Ceiling Heights   rooms lose their own ceiling height and
//                                  follow their floor (Floor Defaults); walls
//                                  that had been raised or lowered with them
//                                  return to the floor's height
//   Roof Directives in Walls       every wall's ROOF panel back to the default
//   Wall Top/Bottom Heights        walls back to their floor's height (or the
//                                  ceiling height of a room that sets one)
//   Overridden Dimension Text      dimensions show their measured value again
//                                  (always the entire plan)
//
// Pure: works on plan data, with the rooms passed in.

import type { PlanData, Room, Wall } from '../../core/model';
import { wallKindOf } from '../../core/registry';

export interface ResetOptions {
  heights: boolean;
  roofDirectives: boolean;
  wallHeights: boolean;
  dimensionText: boolean;
}

export interface ResetCounts {
  rooms: number;
  roofWalls: number;
  walls: number;
  dimensions: number;
}

/** The parts of a room the reset needs (computed before the edit). */
export type RoomInfo = Pick<Room, 'levelId' | 'wallIds'> & { tagId?: string };

interface CeilingLike {
  type?: string;
  height?: number;
  adjustWalls?: boolean;
}

type TagWithCeiling = PlanData['roomTags'][number] & { ceiling?: CeilingLike };
type WallWithRoof = Wall & { roof?: unknown; foundationAuto?: boolean };
interface DimensionLike {
  textOverride?: string;
}

const EPS = 1e-6;

/** A standard layered wall whose height follows its floor (not a railing, foundation, divider or other special wall). */
export function isStandardWall(w: Wall & { foundationAuto?: boolean }): boolean {
  const k = wallKindOf(w);
  return !k.draw2d && !k.build3d && k.hostsOpenings !== false && k.defaults?.height === undefined && !w.foundationAuto;
}

/** Room ceiling height override of a tag (only when it moves the walls). */
function wallCeiling(tag: TagWithCeiling | undefined): number | null {
  const c = tag?.ceiling;
  if (!c || typeof c.height !== 'number' || c.adjustWalls === false || c.type === 'none') return null;
  return c.height;
}

/**
 * Reset objects on the given floors to their defaults. Edits `d` in place
 * (call inside a store commit) and returns how many things changed.
 */
export function resetToDefaults(d: PlanData, rooms: RoomInfo[], levelIds: string[], o: ResetOptions): ResetCounts {
  const counts: ResetCounts = { rooms: 0, roofWalls: 0, walls: 0, dimensions: 0 };
  const inScope = new Set(levelIds);
  const levelHeight = new Map(d.levels.map((l) => [l.id, l.height]));
  const tags = new Map(d.roomTags.map((t) => [t.id, t as TagWithCeiling]));
  const scopeRooms = rooms.filter((r) => inScope.has(r.levelId));
  const walls = new Map(d.walls.map((w) => [w.id, w as WallWithRoof]));

  // Walls to put back on their default height, with the height they had to match.
  const resetWalls = new Map<string, number | null>();

  if (o.heights) {
    for (const r of scopeRooms) {
      const tag = r.tagId ? tags.get(r.tagId) : undefined;
      const c = tag?.ceiling;
      if (!c || typeof c.height !== 'number') continue;
      const old = c.height;
      const movedWalls = c.adjustWalls !== false;
      delete c.height;
      const rest = Object.entries(c).filter(([k, v]) => k !== 'type' && v !== undefined);
      if (!rest.length && (c.type === undefined || c.type === 'flat')) delete tag!.ceiling;
      counts.rooms++;
      // Walls raised or lowered to the room's ceiling go back with it.
      if (movedWalls) for (const id of r.wallIds) if (!resetWalls.has(id)) resetWalls.set(id, old);
    }
  }
  if (o.wallHeights) for (const w of d.walls) if (inScope.has(w.levelId)) resetWalls.set(w.id, null);

  if (resetWalls.size) {
    // A wall's default height: its floor's, or the highest ceiling a room it bounds still sets.
    const ceilingOf = new Map<string, number>();
    for (const r of rooms) {
      const h = wallCeiling(r.tagId ? tags.get(r.tagId) : undefined);
      if (h === null) continue;
      for (const id of r.wallIds) ceilingOf.set(id, Math.max(ceilingOf.get(id) ?? -Infinity, h));
    }
    for (const [id, matched] of resetWalls) {
      const w = walls.get(id);
      if (!w || !isStandardWall(w)) continue;
      // Only walls that followed the room (or every wall, for Wall Top Heights).
      if (matched !== null && Math.abs(w.height - matched) > 1e-3) continue;
      const base = levelHeight.get(w.levelId) ?? w.height;
      const target = Math.max(base, ceilingOf.get(id) ?? -Infinity);
      if (Math.abs(w.height - target) > EPS) {
        w.height = target;
        counts.walls++;
      }
    }
  }

  if (o.roofDirectives) {
    for (const w of walls.values()) {
      if (!inScope.has(w.levelId) || w.roof === undefined) continue;
      delete w.roof;
      counts.roofWalls++;
    }
  }

  if (o.dimensionText) {
    const dims = (d as PlanData & { dimensions?: DimensionLike[] }).dimensions;
    for (const dim of Array.isArray(dims) ? dims : []) {
      if (dim && typeof dim.textOverride === 'string') {
        delete dim.textOverride;
        counts.dimensions++;
      }
    }
  }
  return counts;
}

/** "2 rooms, 14 walls and 3 dimensions" (or null when nothing changed). */
export function describeReset(c: ResetCounts): string | null {
  const parts: string[] = [];
  const n = (k: number, one: string, many = `${one}s`): string => `${k} ${k === 1 ? one : many}`;
  if (c.rooms) parts.push(`${n(c.rooms, 'room')} (heights)`);
  if (c.walls) parts.push(`${n(c.walls, 'wall')} (heights)`);
  if (c.roofWalls) parts.push(`${n(c.roofWalls, 'wall')} (roof directives)`);
  if (c.dimensions) parts.push(n(c.dimensions, 'dimension'));
  if (!parts.length) return null;
  return parts.length === 1 ? parts[0] : `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`;
}
