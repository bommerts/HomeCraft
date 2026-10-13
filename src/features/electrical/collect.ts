// Turns the live plan (store + registries) into the plain inputs of the
// auto-placement planner: walls with their "is this wall space" flag, doors
// and windows, cabinets and appliances, rooms with their use, and the
// exterior walls with their outward side.

import { norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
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

/**
 * Ceiling height of a room: its lowest bounding wall (as the rooms feature
 * does), where it runs along the room (a raked top slopes from `height` at
 * a to `heightB` at b).
 */
export function ceilingOf(store: PlanStore, room: Room): number {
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

/**
 * Index of a polygon's leftmost vertex: least x, then least y (to 0.01"). It
 * depends only on where the room is, not on the order of its walls (which
 * differs when a wall others tee into is whole rather than split there).
 */
function leftmostVertex(poly: Vec2[]): number {
  const r = (v: number): number => Math.round(v * 100);
  let k = 0;
  for (let i = 1; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[k];
    if (r(p.x) < r(q.x) || (r(p.x) === r(q.x) && r(p.y) < r(q.y))) k = i;
  }
  return k;
}

/**
 * A room for the planner, starting at its leftmost corner: wall space that runs
 * all the way around a room (no doorway breaks it) is spaced from there.
 */
export function autoRoom(store: PlanStore, room: Room): AutoRoom {
  const typeId = room.tag?.type;
  const label = [room.tag?.name, typeId ? roomTypes.get(typeId)?.label : undefined].filter(Boolean).join(' ');
  const k = leftmostVertex(room.inner);
  const rot = <T>(list: T[]): T[] => [...list.slice(k), ...list.slice(0, k)];
  return {
    id: room.id,
    inner: rot(room.inner),
    wallIds: rot(room.wallIds),
    spans: room.edges && rot(room.edges.map((e): [number, number] => [e.s0, e.s1])),
    use: roomUse(roomKind(room), typeId, label),
    area: room.area,
    ceiling: ceilingOf(store, room),
  };
}

/**
 * Exterior walls of a level with their outward normal and their openings:
 * one per exterior stretch (a wall a garage tees into is exterior along part
 * of its length only; PlanStore.exteriorStretches).
 */
export function exteriorWallsOf(store: PlanStore, levelId: string, walls: Map<string, AutoWall>, openings: AutoOpening[]): ExteriorWall[] {
  const out: ExteriorWall[] = [];
  for (const [id, list] of store.exteriorStretches(levelId)) {
    const aw = walls.get(id);
    const w = store.wall(id);
    if (!aw || aw.ignore || !w) continue;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    const n = perp(norm(sub(w.b, w.a)));
    for (const st of list) {
      const whole = st.s0 < 0.01 && st.s1 > L - 0.01;
      const mine = openings.filter((o) => o.wallId === id && (whole || (o.offset >= st.s0 - 0.5 && o.offset <= st.s1 + 0.5)));
      out.push({
        wall: whole ? aw : { ...aw, a: st.a, b: st.b },
        outward: st.outside === 'left' ? n : scale(n, -1),
        openings: whole ? mine : mine.map((o) => ({ ...o, offset: o.offset - st.s0 })),
      });
    }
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
