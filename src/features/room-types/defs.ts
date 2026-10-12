// The built-in room type table (Chief Architect's Room Types): each type's
// label, Function (Interior; Exterior: Deck, Balcony, Court; Hybrid: Attic,
// Garage, Open Below, Porch, Slab [M p.446]) and the defaults it applies to
// a room when picked: floor and ceiling finishes (plan.materials) and its
// molding class. A plan can edit, rename, copy and delete types in the Room
// Types dialog; those edits live in the plan (see ./types.ts). Pure data, no
// DOM, so it can be unit-tested.

import type { RoomKind } from '../../core/registry';

/**
 * Chief's room Functions: the fixed behaviour behind a room type. Every
 * function maps to a RoomKind (the three exterior functions share 'exterior').
 */
export type RoomFunction = 'interior' | 'deck' | 'balcony' | 'court' | 'attic' | 'garage' | 'open-below' | 'porch' | 'slab';

/** The Function drop-down of the Room Type Defaults dialog, grouped as in Chief. */
export const FUNCTIONS: { value: RoomFunction; label: string; group: 'Interior' | 'Exterior' | 'Hybrid' }[] = [
  { value: 'interior', label: 'Interior', group: 'Interior' },
  { value: 'deck', label: 'Deck', group: 'Exterior' },
  { value: 'balcony', label: 'Balcony', group: 'Exterior' },
  { value: 'court', label: 'Court', group: 'Exterior' },
  { value: 'attic', label: 'Attic', group: 'Hybrid' },
  { value: 'garage', label: 'Garage', group: 'Hybrid' },
  { value: 'open-below', label: 'Open Below', group: 'Hybrid' },
  { value: 'porch', label: 'Porch', group: 'Hybrid' },
  { value: 'slab', label: 'Slab', group: 'Hybrid' },
];

export function isRoomFunction(v: unknown): v is RoomFunction {
  return typeof v === 'string' && FUNCTIONS.some((f) => f.value === v);
}

/** The RoomKind other features read for a Function. */
export function kindOfFunction(fn: RoomFunction): RoomKind {
  return fn === 'deck' || fn === 'balcony' || fn === 'court' ? 'exterior' : fn;
}

/** A Function for a kind registered without one (another feature's type). */
export function functionOfKind(kind: RoomKind | undefined): RoomFunction {
  if (!kind || kind === 'interior') return 'interior';
  if (kind === 'exterior') return 'deck';
  return kind;
}

/** Chief: interior rooms count as Living Area; exterior and hybrid rooms do not [M p.446]. */
export function livingByFunction(fn: RoomFunction): boolean {
  return fn === 'interior';
}

/** Chief: interior rooms and Open Below rooms count as Conditioned Area [M p.446]. */
export function conditionedByFunction(fn: RoomFunction): boolean {
  return fn === 'interior' || fn === 'open-below';
}

/**
 * How a type is trimmed by default: 'formal' rooms get crown (and chair
 * rail where enabled) per the plan's molding defaults, 'standard' rooms get
 * base (crown only when the plan puts crown in every room), 'utility' rooms
 * base only, 'crown-only' (open below) crown only, 'none' nothing.
 */
export type TrimClass = 'formal' | 'standard' | 'utility' | 'crown-only' | 'none';

export interface RoomTypeDef {
  id: string;
  label: string;
  order: number;
  /** Default 'interior'. */
  fn?: RoomFunction;
  /** Derived from fn (kept for callers that read it). */
  kind?: RoomKind;
  /** Default floor finish (material id), set as plan.materials[`${tagId}:floor`]. */
  floor?: string;
  /** Default ceiling finish (material id), set as plan.materials[`${tagId}:ceiling`]. */
  ceiling?: string;
  trim: TrimClass;
  /** Gets a chair rail when the plan default puts chair rails in dining rooms. */
  chairRail?: boolean;
}

/** Ids the core rooms feature has always had (kept with their labels). */
export const CORE_TYPE_IDS = [
  'unspecified',
  'living',
  'family',
  'kitchen',
  'dining',
  'bedroom',
  'bath',
  'hall',
  'closet',
  'laundry',
  'office',
  'utility',
  'garage',
  'porch',
];

const T = (d: Omit<RoomTypeDef, 'kind'>): RoomTypeDef => (d.fn && d.fn !== 'interior' ? { ...d, kind: kindOfFunction(d.fn) } : d);

export const ROOM_TYPE_DEFS: RoomTypeDef[] = [
  T({ id: 'unspecified', label: 'Unspecified', order: 0, trim: 'standard' }),
  // Living spaces
  T({ id: 'living', label: 'Living Room', order: 10, floor: 'floor-oak', trim: 'formal' }),
  T({ id: 'family', label: 'Family Room', order: 11, floor: 'floor-oak', trim: 'standard' }),
  T({ id: 'great-room', label: 'Great Room', order: 12, floor: 'floor-oak', trim: 'formal' }),
  T({ id: 'den', label: 'Den', order: 13, floor: 'floor-oak', trim: 'standard' }),
  T({ id: 'media', label: 'Media Room', order: 14, floor: 'carpet-gray', trim: 'standard' }),
  T({ id: 'bonus', label: 'Bonus Room', order: 15, floor: 'carpet-beige', trim: 'standard' }),
  T({ id: 'office', label: 'Office', order: 16, floor: 'floor-oak', trim: 'standard' }),
  T({ id: 'study', label: 'Study', order: 17, floor: 'floor-oak', trim: 'formal' }),
  T({ id: 'gym', label: 'Gym', order: 18, floor: 'vinyl-plank-gray', trim: 'standard' }),
  // Kitchen and dining
  T({ id: 'kitchen', label: 'Kitchen', order: 20, floor: 'tile-beige-18', trim: 'standard' }),
  T({ id: 'nook', label: 'Nook', order: 21, floor: 'tile-beige-18', trim: 'standard' }),
  T({ id: 'dining', label: 'Dining Room', order: 22, floor: 'floor-oak', trim: 'formal', chairRail: true }),
  T({ id: 'pantry', label: 'Pantry', order: 23, floor: 'tile-beige-18', trim: 'utility' }),
  // Bedrooms and baths
  T({ id: 'bedroom', label: 'Bedroom', order: 30, floor: 'carpet-beige', trim: 'standard' }),
  T({ id: 'primary-bedroom', label: 'Primary Bedroom', order: 31, floor: 'carpet-beige', trim: 'formal' }),
  T({ id: 'bath', label: 'Bathroom', order: 40, floor: 'tile-white-12', trim: 'standard' }),
  T({ id: 'primary-bath', label: 'Primary Bath', order: 41, floor: 'tile-marble', trim: 'standard' }),
  T({ id: 'ensuite', label: 'Ensuite', order: 42, floor: 'tile-marble', trim: 'standard' }),
  T({ id: 'half-bath', label: 'Half Bath', order: 43, floor: 'tile-hex-white', trim: 'standard' }),
  T({ id: 'closet', label: 'Closet', order: 50, floor: 'carpet-beige', trim: 'utility' }),
  T({ id: 'walk-in-closet', label: 'Walk-in Closet', order: 51, floor: 'carpet-beige', trim: 'utility' }),
  // Circulation
  T({ id: 'hall', label: 'Hallway', order: 55, floor: 'floor-oak', trim: 'standard' }),
  T({ id: 'entry', label: 'Entry', order: 56, floor: 'tile-slate', trim: 'standard' }),
  T({ id: 'foyer', label: 'Foyer', order: 57, floor: 'tile-marble', trim: 'formal' }),
  T({ id: 'mud-room', label: 'Mud Room', order: 58, floor: 'tile-slate', trim: 'utility' }),
  // Service
  T({ id: 'laundry', label: 'Laundry', order: 60, floor: 'tile-gray-24', trim: 'utility' }),
  T({ id: 'utility', label: 'Utility', order: 61, floor: 'vinyl-plank-gray', trim: 'utility' }),
  T({ id: 'storage', label: 'Storage', order: 62, floor: 'concrete', ceiling: 'floor-structure', trim: 'none' }),
  T({ id: 'mechanical', label: 'Mechanical', order: 63, floor: 'concrete', ceiling: 'floor-structure', trim: 'none' }),
  T({ id: 'unfinished', label: 'Unfinished', order: 64, floor: 'concrete', ceiling: 'floor-structure', trim: 'none' }),
  T({ id: 'basement', label: 'Basement', order: 65, floor: 'carpet-gray', trim: 'standard' }),
  // Hybrid and exterior functions
  T({ id: 'garage', label: 'Garage', order: 70, fn: 'garage', floor: 'concrete', ceiling: 'paint-white', trim: 'none' }),
  T({ id: 'porch', label: 'Porch', order: 71, fn: 'porch', floor: 'concrete-broom', ceiling: 'wood-cedar', trim: 'none' }),
  T({ id: 'slab', label: 'Slab', order: 72, fn: 'slab', floor: 'concrete', ceiling: 'paint-white', trim: 'none' }),
  T({ id: 'deck', label: 'Deck', order: 73, fn: 'deck', floor: 'decking-cedar', trim: 'none' }),
  T({ id: 'balcony', label: 'Balcony', order: 74, fn: 'balcony', floor: 'decking-composite-gray', trim: 'none' }),
  T({ id: 'court', label: 'Court', order: 75, fn: 'court', floor: 'pavers-gray', trim: 'none' }),
  T({ id: 'patio', label: 'Patio', order: 76, fn: 'court', floor: 'pavers-gray', trim: 'none' }),
  T({ id: 'attic', label: 'Attic', order: 80, fn: 'attic', floor: 'plywood', trim: 'none' }),
  T({ id: 'open-below', label: 'Open Below', order: 81, fn: 'open-below', trim: 'crown-only' }),
];

const byId = new Map(ROOM_TYPE_DEFS.map((t) => [t.id, t]));

/** A built-in type's definition (no plan edits; see planType in ./types.ts for those). */
export function typeDef(id: string | undefined): RoomTypeDef | undefined {
  return byId.get(id ?? 'unspecified');
}

/** Trim class by kind, for types without one of their own. */
export function trimClassOfKind(kind: RoomKind): TrimClass {
  if (kind === 'exterior') return 'none';
  if (kind === 'open-below') return 'crown-only';
  return kind === 'interior' ? 'standard' : 'none';
}

/** The molding class of a built-in room type; types other features register fall back by kind. */
export function trimClassOf(typeId: string | undefined, kind: RoomKind): TrimClass {
  if (kind === 'exterior') return 'none';
  if (kind === 'open-below') return 'crown-only';
  const def = typeDef(typeId);
  // A built-in type whose Function a plan changed follows its new kind.
  if (def && (def.kind ?? 'interior') === kind) return def.trim;
  if (def && kind === 'interior') return def.trim === 'none' ? 'standard' : def.trim;
  return trimClassOfKind(kind);
}
