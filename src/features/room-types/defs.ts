// The room type table (Chief Architect's Room Types): each type's label,
// behaviour (RoomKind), and the defaults it applies to a room when picked —
// floor and ceiling finishes (plan.materials) and its molding class. Pure
// data and plan edits; no DOM, so it can be unit-tested.

import type { PlanData, RoomTag } from '../../core/model';
import type { RoomKind } from '../../core/registry';

declare module '../../core/model' {
  interface RoomTag {
    /** Per-room label toggles; absent keys follow the plan's Room Labels defaults. */
    labelOptions?: { name?: boolean; dims?: boolean; area?: boolean };
    /** Include this room in the Living Area total (absent = by room kind: interior rooms only). */
    livingArea?: boolean;
    /**
     * The room type whose defaults were last applied, with the finishes it
     * set. A finish the user painted afterwards (different from the one
     * recorded here) is kept when the type changes.
     */
    typeApplied?: { type: string; floor?: string; ceiling?: string };
  }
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
  kind?: RoomKind;
  /** Default floor finish (material id), set as plan.materials[`${tagId}:floor`]. */
  floor?: string;
  /** Default ceiling finish (material id), set as plan.materials[`${tagId}:ceiling`]. */
  ceiling?: string;
  trim: TrimClass;
  /** Gets a chair rail when the plan default puts chair rails in dining rooms. */
  chairRail?: boolean;
}

/** Ids the core rooms feature registers (kept with their labels). */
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

export const ROOM_TYPE_DEFS: RoomTypeDef[] = [
  { id: 'unspecified', label: 'Unspecified', order: 0, trim: 'standard' },
  // Living spaces
  { id: 'living', label: 'Living Room', order: 10, floor: 'floor-oak', trim: 'formal' },
  { id: 'family', label: 'Family Room', order: 11, floor: 'floor-oak', trim: 'standard' },
  { id: 'great-room', label: 'Great Room', order: 12, floor: 'floor-oak', trim: 'formal' },
  { id: 'den', label: 'Den', order: 13, floor: 'floor-oak', trim: 'standard' },
  { id: 'media', label: 'Media Room', order: 14, floor: 'carpet-gray', trim: 'standard' },
  { id: 'bonus', label: 'Bonus Room', order: 15, floor: 'carpet-beige', trim: 'standard' },
  { id: 'office', label: 'Office', order: 16, floor: 'floor-oak', trim: 'standard' },
  { id: 'study', label: 'Study', order: 17, floor: 'floor-oak', trim: 'formal' },
  { id: 'gym', label: 'Gym', order: 18, floor: 'vinyl-plank-gray', trim: 'standard' },
  // Kitchen and dining
  { id: 'kitchen', label: 'Kitchen', order: 20, floor: 'tile-beige-18', trim: 'standard' },
  { id: 'nook', label: 'Nook', order: 21, floor: 'tile-beige-18', trim: 'standard' },
  { id: 'dining', label: 'Dining Room', order: 22, floor: 'floor-oak', trim: 'formal', chairRail: true },
  { id: 'pantry', label: 'Pantry', order: 23, floor: 'tile-beige-18', trim: 'utility' },
  // Bedrooms and baths
  { id: 'bedroom', label: 'Bedroom', order: 30, floor: 'carpet-beige', trim: 'standard' },
  { id: 'primary-bedroom', label: 'Primary Bedroom', order: 31, floor: 'carpet-beige', trim: 'formal' },
  { id: 'bath', label: 'Bathroom', order: 40, floor: 'tile-white-12', trim: 'standard' },
  { id: 'primary-bath', label: 'Primary Bath', order: 41, floor: 'tile-marble', trim: 'standard' },
  { id: 'half-bath', label: 'Half Bath', order: 42, floor: 'tile-hex-white', trim: 'standard' },
  { id: 'closet', label: 'Closet', order: 50, floor: 'carpet-beige', trim: 'utility' },
  { id: 'walk-in-closet', label: 'Walk-in Closet', order: 51, floor: 'carpet-beige', trim: 'utility' },
  // Circulation
  { id: 'hall', label: 'Hallway', order: 55, floor: 'floor-oak', trim: 'standard' },
  { id: 'entry', label: 'Entry', order: 56, floor: 'tile-slate', trim: 'standard' },
  { id: 'foyer', label: 'Foyer', order: 57, floor: 'tile-marble', trim: 'formal' },
  { id: 'mud-room', label: 'Mud Room', order: 58, floor: 'tile-slate', trim: 'utility' },
  // Service
  { id: 'laundry', label: 'Laundry', order: 60, floor: 'tile-gray-24', trim: 'utility' },
  { id: 'utility', label: 'Utility', order: 61, floor: 'vinyl-plank-gray', trim: 'utility' },
  { id: 'storage', label: 'Storage', order: 62, floor: 'concrete', ceiling: 'floor-structure', trim: 'none' },
  { id: 'mechanical', label: 'Mechanical', order: 63, floor: 'concrete', ceiling: 'floor-structure', trim: 'none' },
  { id: 'unfinished', label: 'Unfinished', order: 64, floor: 'concrete', ceiling: 'floor-structure', trim: 'none' },
  { id: 'basement', label: 'Basement', order: 65, floor: 'carpet-gray', trim: 'standard' },
  // Hybrid and exterior functions
  { id: 'garage', label: 'Garage', order: 70, kind: 'garage', floor: 'concrete', ceiling: 'paint-white', trim: 'none' },
  { id: 'porch', label: 'Porch', order: 71, kind: 'porch', floor: 'concrete-broom', ceiling: 'wood-cedar', trim: 'none' },
  { id: 'deck', label: 'Deck', order: 72, kind: 'exterior', floor: 'decking-cedar', trim: 'none' },
  { id: 'balcony', label: 'Balcony', order: 73, kind: 'exterior', floor: 'decking-composite-gray', trim: 'none' },
  { id: 'patio', label: 'Patio', order: 74, kind: 'exterior', floor: 'pavers-gray', trim: 'none' },
  { id: 'attic', label: 'Attic', order: 80, kind: 'attic', floor: 'plywood', trim: 'none' },
  { id: 'open-below', label: 'Open Below', order: 81, kind: 'open-below', trim: 'crown-only' },
];

const byId = new Map(ROOM_TYPE_DEFS.map((t) => [t.id, t]));

export function typeDef(id: string | undefined): RoomTypeDef | undefined {
  return byId.get(id ?? 'unspecified');
}

/** The molding class of a room type; types other features register fall back by kind. */
export function trimClassOf(typeId: string | undefined, kind: RoomKind): TrimClass {
  if (kind === 'exterior') return 'none';
  if (kind === 'open-below') return 'crown-only';
  const def = typeDef(typeId);
  if (def) return def.trim;
  return kind === 'interior' ? 'standard' : 'none';
}

/** Hooks run whenever a type's defaults are applied to a tag (e.g. moldings reset to the type's). */
export const typeApplyHooks: ((d: PlanData, tag: RoomTag, typeId: string) => void)[] = [];

/**
 * Apply a room type's defaults to a tag: its floor and ceiling finishes
 * replace the previous type's (or the plain default), but a finish the user
 * painted themselves is kept. Records what was applied in `tag.typeApplied`.
 * `hooks: false` skips typeApplyHooks (used when first recording defaults
 * for a room typed before this feature existed, so nothing else is reset).
 */
export function applyTypeDefaults(d: PlanData, tagId: string, typeId: string, opts: { hooks?: boolean } = {}): void {
  const tag = d.roomTags.find((t) => t.id === tagId);
  if (!tag) return;
  const def = typeDef(typeId);
  const prev = tag.typeApplied;
  const next: NonNullable<RoomTag['typeApplied']> = { type: typeId };
  for (const slot of ['floor', 'ceiling'] as const) {
    const key = `${tagId}:${slot}`;
    const cur = d.materials[key];
    const userPainted = cur !== undefined && cur !== prev?.[slot];
    if (userPainted) continue;
    // Unknown types (registered by other features) leave finishes alone.
    if (!def && typeId !== 'unspecified') {
      if (cur !== undefined) next[slot] = cur;
      continue;
    }
    const want = def?.[slot];
    if (want) {
      d.materials[key] = want;
      next[slot] = want;
    } else delete d.materials[key];
  }
  tag.typeApplied = next;
  if (opts.hooks !== false) for (const h of typeApplyHooks) h(d, tag, typeId);
}

/**
 * Keep every tag's applied defaults in step with its type (types can be set
 * by other features or older files without going through RoomType.apply).
 */
export function syncTypeDefaults(d: PlanData): void {
  for (const tag of d.roomTags) {
    const cur = tag.type ?? 'unspecified';
    const applied = tag.typeApplied?.type;
    if (applied === cur) continue;
    if (applied === undefined && cur === 'unspecified') continue;
    applyTypeDefaults(d, tag.id, cur, { hooks: applied !== undefined });
  }
}
