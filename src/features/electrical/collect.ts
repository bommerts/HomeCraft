// Turns the live plan (store + registries) into the plain inputs of the
// auto-placement planner: walls with their "is this wall space" flag, doors
// and windows, cabinets and appliances, rooms with their use, and the
// exterior walls with their outward side.

import { add, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlacedObject, PlanStore, Room } from '../../core/model';
import { catalog, roomKind, roomTypes, wallKindOf, type CatalogItem } from '../../core/registry';
import { roomUse, type AutoFixture, type AutoOpening, type AutoRoom, type AutoWall, type ExteriorWall, type FixtureKind } from './autoplace';

/** Walls of a level for auto placement; railings, dividers and other non-object walls are not wall space. */
export function autoWalls(store: PlanStore, levelId: string): Map<string, AutoWall> {
  const out = new Map<string, AutoWall>();
  for (const w of store.wallsOn(levelId)) {
    const k = wallKindOf(w);
    out.set(w.id, { id: w.id, a: w.a, b: w.b, thickness: w.thickness, ignore: k.snapsObjects === false || k.hostsOpenings === false });
  }
  return out;
}

export function autoOpenings(store: PlanStore, levelId: string): AutoOpening[] {
  return store.openingsOn(levelId).map((o) => ({
    id: o.id,
    wallId: o.wallId,
    kind: o.kind,
    offset: o.offset,
    width: o.width,
    sill: o.sill,
    height: o.height,
    hingeAtB: o.hingeAtB,
  }));
}

const text = (item: CatalogItem): string => `${item.id} ${item.name} ${(item.keywords ?? []).join(' ')}`.toLowerCase();

/**
 * What a placed library object means for outlet placement: base cabinets
 * and vanities (counters), sink bases, tall cabinets, and the appliances
 * that need their own outlet. Null for everything else.
 */
export function classifyFixture(o: PlacedObject, item: CatalogItem | undefined = catalog.get(o.catalogId)): FixtureKind | null {
  if (!item) return null;
  const t = text(item);
  const cat = item.category.toLowerCase();
  const floorish = o.elevation <= 8;
  if (/refrigerator|fridge|freezer/.test(t) && floorish) return 'fridge';
  if (/\bhood\b|microwave|dishwasher/.test(t)) return null;
  if (/\b(range|stove|oven)\b/.test(t) && floorish && !cat.startsWith('cabinet')) return 'range';
  if (/dryer/.test(t) && floorish) return 'dryer';
  if (/washer|washing machine/.test(t) && floorish) return 'washer';
  const cabinetLike = cat.startsWith('cabinet') || /vanity|base cabinet|counter/.test(t);
  if (!cabinetLike || !floorish) return null;
  if (o.height > 60) return 'tall';
  if (o.height >= 24 && o.height <= 44) return /sink/.test(t) ? 'sink' : 'base';
  return null;
}

export function autoFixtures(store: PlanStore, levelId: string): AutoFixture[] {
  const out: AutoFixture[] = [];
  for (const o of store.objectsOn(levelId)) {
    const kind = classifyFixture(o);
    if (kind) out.push({ kind, x: o.x, y: o.y, rotation: o.rotation, width: o.width, depth: o.depth, top: o.elevation + o.height });
  }
  return out;
}

/** Ceiling height of a room: its lowest bounding wall (as the rooms feature does). */
export function ceilingOf(store: PlanStore, room: Room): number {
  const hs = room.wallIds.map((id) => store.wall(id)?.height).filter((h): h is number => typeof h === 'number');
  return hs.length ? Math.min(...hs) : store.level(room.levelId)?.height ?? 96;
}

export function autoRoom(store: PlanStore, room: Room): AutoRoom {
  const typeId = room.tag?.type;
  const label = [room.tag?.name, typeId ? roomTypes.get(typeId)?.label : undefined].filter(Boolean).join(' ');
  return {
    id: room.id,
    inner: room.inner,
    wallIds: room.wallIds,
    use: roomUse(roomKind(room), typeId, label),
    area: room.area,
    ceiling: ceilingOf(store, room),
  };
}

/** Exterior walls of a level with their outward normal and their openings. */
export function exteriorWallsOf(store: PlanStore, levelId: string, walls: Map<string, AutoWall>, openings: AutoOpening[]): ExteriorWall[] {
  const out: ExteriorWall[] = [];
  for (const w of store.exteriorWalls(levelId)) {
    const aw = walls.get(w.id);
    if (!aw || aw.ignore) continue;
    const u = norm(sub(w.b, w.a));
    const n = perp(u);
    const mid = scale(add(w.a, w.b), 0.5);
    const probe = add(mid, scale(n, w.thickness / 2 + 3));
    const outward = store.roomAt(levelId, probe) ? scale(n, -1) : n;
    out.push({ wall: aw, outward, openings: openings.filter((o) => o.wallId === w.id) });
  }
  return out;
}

/** Existing devices of some catalog ids on a level, as wall-face positions with their front direction. */
export function existingFaces(store: PlanStore, levelId: string, ids: Set<string>): { at: Vec2; front: Vec2 }[] {
  return store
    .objectsOn(levelId)
    .filter((o) => ids.has(o.catalogId))
    .map((o) => {
      const front = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
      return { at: sub({ x: o.x, y: o.y }, scale(front, o.depth / 2)), front };
    });
}
