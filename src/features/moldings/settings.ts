// Room molding data: per-room overrides on the room tag, the plan's molding
// defaults, and how they resolve for a room from its type (Chief
// Architect's floor defaults -> room type -> room). Pure, unit-tested.

import type { PlanSettings, RoomTag } from '../../core/model';
import type { RoomKind } from '../../core/registry';
import { trimClassOf, typeDef } from '../room-types/defs';
import { DEFAULT_PROFILE, profileById, type MoldingKind } from './profiles';

/** One molding: a profile id and its height (base/crown: the molding's size; chair rail: bottom above the floor). */
export interface MoldingSpec {
  profile: string;
  height: number;
}

/** A room's moldings. Absent = the room type's default; null = none. */
export interface RoomMoldings {
  base?: MoldingSpec | null;
  crown?: MoldingSpec | null;
  /** height = bottom of the rail above the floor (default 34"). */
  chairRail?: MoldingSpec | null;
}

export interface MoldingDefaults {
  /** Base profile for finished rooms, or 'none'. */
  baseProfile: string;
  baseHeight: number;
  crownProfile: string;
  crownHeight: number;
  /** Which rooms get crown by default. */
  crownIn: 'none' | 'formal' | 'all';
  chairRailProfile: string;
  chairRailHeight: number;
  /** Which rooms get a chair rail by default. */
  chairRailIn: 'none' | 'dining' | 'formal';
  /** Default material of room moldings. */
  material: string;
}

declare module '../../core/model' {
  interface RoomTag {
    /** Room moldings; absent fields follow the room type and plan defaults, null removes one. */
    moldings?: RoomMoldings;
  }
  interface PlanSettings {
    /** Room molding defaults (Default Settings > Moldings). */
    moldings?: MoldingDefaults;
  }
}

export const MOLDING_DEFAULTS: MoldingDefaults = {
  baseProfile: 'base-colonial',
  baseHeight: 5.25,
  crownProfile: 'crown-classic',
  crownHeight: 5.25,
  crownIn: 'formal',
  chairRailProfile: 'chair-rail',
  chairRailHeight: 34,
  chairRailIn: 'dining',
  material: 'trim-white',
};

export function moldingDefaults(settings: Pick<PlanSettings, 'moldings'>): MoldingDefaults {
  return { ...MOLDING_DEFAULTS, ...(settings.moldings ?? {}) };
}

export type MoldingSlot = 'base' | 'crown' | 'chairRail';

export const SLOT_KIND: Record<MoldingSlot, MoldingKind> = { base: 'base', crown: 'crown', chairRail: 'chair' };
export const SLOT_SURFACE: Record<MoldingSlot, string> = { base: 'base-molding', crown: 'crown-molding', chairRail: 'chair-rail' };
export const SLOT_LABEL: Record<MoldingSlot, string> = { base: 'Baseboard', crown: 'Crown', chairRail: 'Chair rail' };

/** A spec whose profile exists and matches the slot's kind, with a sane height. */
function valid(spec: MoldingSpec | null | undefined, slot: MoldingSlot): MoldingSpec | null {
  if (!spec) return null;
  const p = profileById(spec.profile);
  const profile = p && p.kind === SLOT_KIND[slot] ? p : profileById(DEFAULT_PROFILE[SLOT_KIND[slot]])!;
  const h = Number(spec.height);
  const fallback = slot === 'chairRail' ? 34 : profile.size;
  return { profile: profile.id, height: Number.isFinite(h) && h > 0 ? h : fallback };
}

/** The default moldings of a room type under the plan defaults. */
export function typeMoldings(typeId: string | undefined, kind: RoomKind, defaults: MoldingDefaults): Required<RoomMoldings> {
  const cls = trimClassOf(typeId, kind);
  const base: MoldingSpec | null = defaults.baseProfile !== 'none' ? { profile: defaults.baseProfile, height: defaults.baseHeight } : null;
  const crownSpec: MoldingSpec | null = defaults.crownProfile !== 'none' ? { profile: defaults.crownProfile, height: defaults.crownHeight } : null;
  const chairSpec: MoldingSpec | null = defaults.chairRailProfile !== 'none' ? { profile: defaults.chairRailProfile, height: defaults.chairRailHeight } : null;
  const isDining = !!typeDef(typeId)?.chairRail;
  switch (cls) {
    case 'formal':
      return {
        base: valid(base, 'base'),
        crown: defaults.crownIn !== 'none' ? valid(crownSpec, 'crown') : null,
        chairRail: defaults.chairRailIn === 'formal' || (defaults.chairRailIn === 'dining' && isDining) ? valid(chairSpec, 'chairRail') : null,
      };
    case 'standard':
      return { base: valid(base, 'base'), crown: defaults.crownIn === 'all' ? valid(crownSpec, 'crown') : null, chairRail: null };
    case 'utility':
      return { base: valid(base, 'base'), crown: null, chairRail: null };
    case 'crown-only':
      return { base: null, crown: defaults.crownIn !== 'none' ? valid(crownSpec, 'crown') : null, chairRail: null };
    default:
      return { base: null, crown: null, chairRail: null };
  }
}

/**
 * A room's moldings: its own settings over its type's defaults. Exterior
 * rooms never get moldings; open-below rooms only crown.
 */
export function effectiveMoldings(tag: RoomTag | undefined, kind: RoomKind, defaults: MoldingDefaults): Required<RoomMoldings> {
  if (kind === 'exterior') return { base: null, crown: null, chairRail: null };
  const byType = typeMoldings(tag?.type, kind, defaults);
  const own = tag?.moldings ?? {};
  const pick = (slot: MoldingSlot): MoldingSpec | null => (own[slot] === undefined ? byType[slot] : valid(own[slot], slot));
  const out = { base: pick('base'), crown: pick('crown'), chairRail: pick('chairRail') };
  if (kind === 'open-below') {
    out.base = null;
    out.chairRail = null;
  }
  return out;
}
