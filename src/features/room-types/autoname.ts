// Auto-Name Rooms (Chief Architect's Plan Check room typing): infer a room
// type from what is in the room (library objects by name, keywords and
// category) and from its shape and doors. Only Unspecified rooms are named.

import { pointInPolygon } from '../../core/geometry';
import type { PlanStore, Room } from '../../core/model';
import { catalog } from '../../core/registry';
import { roomFrame } from './labels';

export interface RoomItem {
  name: string;
  category: string;
  keywords?: string[];
  /** What to call it in the report (the object's own label, else its name). */
  display?: string;
}

export interface RoomEvidence {
  /** Interior area in square inches. */
  area: number;
  /** Interior extents (inches). */
  width: number;
  depth: number;
  /** Doors and cased openings in the room's walls. */
  doors: number;
  /** Doors in walls to the outside. */
  exteriorDoors: number;
  items: RoomItem[];
}

export interface Inference {
  type: string;
  /** Short reason shown in the report, e.g. "bed", "toilet + shower", "long and narrow, 3 doors". */
  reason: string;
}

const SQFT = 144;

function words(it: RoomItem): string {
  const last = it.category.split('/').pop() ?? '';
  return ` ${[it.name, last, ...(it.keywords ?? [])].join(' ').toLowerCase().replace(/[^a-z0-9]+/g, ' ')} `;
}

/** The first item whose words match one of the patterns. */
function find(items: RoomItem[], patterns: RegExp[], exclude?: RegExp): RoomItem | undefined {
  return items.find((it) => {
    const w = words(it);
    if (exclude?.test(w)) return false;
    return patterns.some((p) => p.test(w));
  });
}

const isCabinet = (it: RoomItem): boolean => /^cabinets\b/i.test(it.category) && !/\b(bath|vanity)\b/i.test(it.category) && !/\bvanity\b/i.test(it.name);

/** Infer a room type from its contents and shape, or null when nothing is conclusive. */
export function inferRoomType(e: RoomEvidence): Inference | null {
  const items = e.items;
  const label = (it: RoomItem | undefined): string => (it ? (it.display ?? it.name).toLowerCase() : '');

  // Vehicles: a garage.
  const car = find(items, [/ (car|cars|truck|suv|vehicle|automobile|sedan|minivan|pickup) /]);
  if (car) return { type: 'garage', reason: label(car) };

  // Plumbing fixtures: bathrooms.
  const toilet = find(items, [/ (toilet|toilets|wc|water closet|bidet) /]);
  const bathing = find(items, [/ (tub|bathtub|bath tub|shower|showers|soaking) /], / (tub chair|shower curtain rod) /);
  if (toilet || bathing) {
    if (toilet && !bathing) return { type: 'half-bath', reason: label(toilet) };
    const tubs = items.filter((it) => / (tub|bathtub) /.test(words(it))).length;
    const showers = items.filter((it) => / shower /.test(words(it))).length;
    const sinks = items.filter((it) => / (sink|vanity|lavatory|basin) /.test(words(it))).length;
    const primary = (tubs > 0 && showers > 0) || sinks >= 2 || (e.area >= 100 * SQFT && !!toilet);
    return { type: primary ? 'primary-bath' : 'bath', reason: [toilet, bathing].filter(Boolean).map(label).join(' + ') };
  }

  // Beds: bedrooms (a king bed, or a large room with a queen, is the primary bedroom).
  const bed = find(items, [/ (bed|beds|bunk|daybed|crib|headboard) /], / (bedside|bed bench|flower bed|bedding|truck bed) /);
  if (bed) {
    const primary = / king /.test(words(bed)) || (e.area >= 200 * SQFT && / queen /.test(words(bed)));
    return { type: primary ? 'primary-bedroom' : 'bedroom', reason: label(bed) };
  }

  // Cooking: a kitchen (appliances, or a run of base cabinets).
  const cook = find(items, [/ (range|stove|cooktop|oven|ovens|refrigerator|fridge|dishwasher|microwave|kitchen) /], / toy /);
  const cabinets = items.filter(isCabinet).length;
  if (cook || cabinets >= 3) return { type: 'kitchen', reason: cook ? label(cook) : `${cabinets} cabinets` };

  const laundry = find(items, [/ (washer|dryer|washing machine|laundry) /], / dishwasher /);
  if (laundry) return { type: 'laundry', reason: label(laundry) };

  // Closet fittings (shelves alone only in a small room).
  const rod = find(items, [/ (closet rod|closet|hanging rod|clothes rod|wardrobe) /]);
  const shelves = find(items, [/ (shelving|shelf|shelves) /], / (bookshelf|bookshelves|bookcase|wall shelf|floating shelf) /);
  if ((rod && e.area <= 150 * SQFT) || (shelves && e.area < 50 * SQFT)) {
    const walkIn = e.area >= 36 * SQFT && Math.min(e.width, e.depth) >= 60;
    return { type: walkIn ? 'walk-in-closet' : 'closet', reason: label(rod ?? shelves) };
  }

  const dining = find(items, [/ (dining|dinette|buffet|sideboard|china cabinet) /]);
  if (dining) return { type: 'dining', reason: label(dining) };

  const living = find(items, [/ (sofa|couch|sectional|loveseat|love seat|recliner|armchair|television|tv|fireplace|piano) /]);
  if (living) return { type: 'living', reason: label(living) };

  const office = find(items, [/ (desk|office|bookcase|bookshelf|filing|file cabinet|workstation) /]);
  if (office) return { type: 'office', reason: label(office) };

  const gym = find(items, [/ (treadmill|elliptical|exercise|weight|weights|rowing|gym|bench press) /]);
  if (gym) return { type: 'gym', reason: label(gym) };

  const mech = find(items, [/ (furnace|water heater|boiler|air handler|hvac|electrical panel|breaker panel) /]);
  if (mech) return { type: 'mechanical', reason: label(mech) };

  // Shape: a long, narrow room with several doors is a hall.
  const short = Math.min(e.width, e.depth);
  const long = Math.max(e.width, e.depth);
  if (short > 0 && short <= 78 && long / short >= 2.2 && e.doors >= 2) {
    return { type: 'hall', reason: `long and narrow, ${e.doors} doors` };
  }
  // A small room with one door (or none) is a closet.
  if (e.area > 0 && e.area < 36 * SQFT && e.doors <= 1 && short >= 18) return { type: 'closet', reason: 'small room' };
  // A small room with the door to the outside is the entry.
  if (e.exteriorDoors > 0 && e.area <= 100 * SQFT && !items.length) return { type: 'entry', reason: 'exterior door, small room' };
  return null;
}

/** Is a room still Unspecified (no type, or the 'unspecified' type)? */
export function isUnspecified(room: Room): boolean {
  const t = room.tag?.type;
  return !t || t === 'unspecified';
}

/**
 * Gather what is in and around a room. Its doors are those along its own
 * edges (a wall others tee into runs past other rooms with their doors); a
 * door to the outside is one on an exterior stretch.
 */
export function roomEvidence(store: PlanStore, room: Room): RoomEvidence {
  const items: RoomItem[] = [];
  for (const o of store.objectsOn(room.levelId)) {
    if (!pointInPolygon({ x: o.x, y: o.y }, room.inner)) continue;
    const item = catalog.get(o.catalogId);
    const name = item?.name ?? o.catalogId;
    items.push({ name: o.label ? `${o.label} ${name}` : name, display: o.label || name, category: item?.category ?? '', keywords: item?.keywords });
  }
  const ext = store.exteriorStretches(room.levelId);
  const within = (o: { offset: number }, sp: { s0: number; s1: number }): boolean => o.offset >= sp.s0 - 1e-6 && o.offset <= sp.s1 + 1e-6;
  let doors = 0;
  let exteriorDoors = 0;
  for (const o of store.data.openings) {
    if (o.kind === 'window' || !room.edges.some((e) => e.wallId === o.wallId && within(o, e))) continue;
    doors += 1;
    if (o.kind === 'door' && (ext.get(o.wallId) ?? []).some((st) => within(o, st))) exteriorDoors += 1;
  }
  const f = roomFrame(room.inner);
  return { area: room.area, width: f.width, depth: f.depth, doors, exteriorDoors, items };
}

export interface AutoNameSuggestion {
  room: Room;
  type: string;
  reason: string;
}

/** Suggested types for the Unspecified rooms on the given levels (default: all). */
export function autoNameSuggestions(store: PlanStore, levelIds?: string[]): AutoNameSuggestion[] {
  const out: AutoNameSuggestion[] = [];
  for (const level of store.data.levels) {
    if (levelIds && !levelIds.includes(level.id)) continue;
    for (const room of store.rooms(level.id)) {
      if (!isUnspecified(room)) continue;
      const inf = inferRoomType(roomEvidence(store, room));
      if (inf) out.push({ room, ...inf });
    }
  }
  return out;
}
