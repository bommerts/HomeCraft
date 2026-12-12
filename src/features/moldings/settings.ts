// Room molding data (Chief Architect's MOLDINGS panel [M p.970–973]): a
// list of molding profiles per room, each with its Type (Base Molding,
// Chair Rail, Crown Molding), size and offsets, resolved room → room type →
// floor defaults ("Use Floor Default"). Pure, unit-tested.

import type { PlanSettings, RoomTag } from '../../core/model';
import type { RoomKind } from '../../core/registry';
import { trimClassOf, typeDef, type TrimClass } from '../room-types/defs';
import { DEFAULT_PROFILE, profileById, type MoldingKind } from './profiles';

/** Chief's room molding Types. */
export type MoldingType = 'base' | 'chair' | 'crown';

export const MOLDING_TYPES: { value: MoldingType; label: string }[] = [
  { value: 'base', label: 'Base Molding' },
  { value: 'chair', label: 'Chair Rail' },
  { value: 'crown', label: 'Crown Molding' },
];

/** One profile in a molding list (rooms, room types, molding polylines). */
export interface MoldingItem {
  /** Profile id (Moldings library). */
  profile: string;
  type: MoldingType;
  /** Height of the profile in inches. */
  height: number;
  /** Projection from the wall; absent = the profile's own at this height. */
  width?: number;
  /**
   * Vertical Offset: base molding and chair rail — the bottom's height above
   * the floor; crown — the top's distance below the ceiling.
   */
  vOffset?: number;
  /** Horizontal Offset: gap between the wall and the back of the profile. */
  hOffset?: number;
}

/** The per-slot room settings of earlier versions (migrated to a list on load). */
export interface LegacyMoldingSpec {
  profile: string;
  height: number;
}
export interface LegacyRoomMoldings {
  base?: LegacyMoldingSpec | null;
  crown?: LegacyMoldingSpec | null;
  chairRail?: LegacyMoldingSpec | null;
}

export interface MoldingDefaults {
  /** Base profile for finished rooms, or 'none'. */
  baseProfile: string;
  baseHeight: number;
  /** Explicit projection, when specified separately from the profile size. */
  baseWidth?: number;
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
    /** Earlier versions' per-slot moldings (migrated to moldingList on load). */
    moldings?: LegacyRoomMoldings;
    /** The room's own moldings ("Use Floor Default" unchecked); absent = its type's or the floor's. */
    moldingList?: MoldingItem[];
  }
  interface PlanSettings {
    /** Room molding defaults (Default Settings > Floors and Rooms > Moldings). */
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

/** Surface key slot of each type's material (`<roomId>:<slot>`). */
export const TYPE_SURFACE: Record<MoldingType, string> = { base: 'base-molding', crown: 'crown-molding', chair: 'chair-rail' };
export const TYPE_LABEL: Record<MoldingType, string> = { base: 'Base Molding', crown: 'Crown Molding', chair: 'Chair Rail' };
/** The profile family a type starts with. */
export const TYPE_KIND: Record<MoldingType, MoldingKind> = { base: 'base', crown: 'crown', chair: 'chair' };

export function isMoldingType(v: unknown): v is MoldingType {
  return v === 'base' || v === 'chair' || v === 'crown';
}

/** Default vertical offset of a type (chair rail: the plan's chair rail height). */
export function defaultVOffset(type: MoldingType, defaults: Pick<MoldingDefaults, 'chairRailHeight'> = MOLDING_DEFAULTS): number {
  return type === 'chair' ? defaults.chairRailHeight : 0;
}

/** An item with a profile that exists and sane sizes (null when it can't be used). */
export function validItem(item: Partial<MoldingItem> | null | undefined, defaults: Pick<MoldingDefaults, 'chairRailHeight'> = MOLDING_DEFAULTS): MoldingItem | null {
  if (!item || typeof item !== 'object') return null;
  const type: MoldingType = isMoldingType(item.type) ? item.type : 'base';
  const profile = profileById(item.profile) ?? profileById(DEFAULT_PROFILE[TYPE_KIND[type]])!;
  const h = Number(item.height);
  const out: MoldingItem = { profile: profile.id, type, height: Number.isFinite(h) && h > 0 ? h : profile.size };
  const w = Number(item.width);
  if (item.width !== undefined && Number.isFinite(w) && w > 0) out.width = w;
  const v = Number(item.vOffset);
  out.vOffset = item.vOffset !== undefined && Number.isFinite(v) ? v : defaultVOffset(type, defaults);
  const ho = Number(item.hOffset);
  if (item.hOffset !== undefined && Number.isFinite(ho) && ho !== 0) out.hOffset = ho;
  return out;
}

export function validList(list: unknown, defaults: Pick<MoldingDefaults, 'chairRailHeight'> = MOLDING_DEFAULTS): MoldingItem[] {
  if (!Array.isArray(list)) return [];
  return list.map((x) => validItem(x as Partial<MoldingItem>, defaults)).filter((x): x is MoldingItem => !!x);
}

/** A new item of a type with the plan's default profile and size for it. */
export function newItem(type: MoldingType, defaults: MoldingDefaults, profileId?: string): MoldingItem {
  const fallback = type === 'base' ? defaults.baseProfile : type === 'crown' ? defaults.crownProfile : defaults.chairRailProfile;
  const p = profileById(profileId) ?? profileById(fallback) ?? profileById(DEFAULT_PROFILE[TYPE_KIND[type]])!;
  const size = !profileId && type === 'base' && p.id === defaults.baseProfile ? defaults.baseHeight : !profileId && type === 'crown' && p.id === defaults.crownProfile ? defaults.crownHeight : p.size;
  return { profile: p.id, type, height: size, vOffset: defaultVOffset(type, defaults) };
}

/** What a room type contributes to molding resolution. */
export interface TypeMoldingInfo {
  trim: TrimClass;
  chairRail: boolean;
  /** The type's own list (Room Type Defaults with Use Floor Default unchecked). */
  moldings?: MoldingItem[];
}

/** The floor defaults' moldings for a trim class. */
export function floorMoldings(trim: TrimClass, chairRail: boolean, defaults: MoldingDefaults): MoldingItem[] {
  const out: MoldingItem[] = [];
  const base = (): void => {
    if (defaults.baseProfile !== 'none' && profileById(defaults.baseProfile)) {
      const item: MoldingItem = { profile: defaults.baseProfile, type: 'base', height: defaults.baseHeight, vOffset: 0 };
      if (defaults.baseWidth && defaults.baseWidth > 0 && Number.isFinite(defaults.baseWidth)) item.width = defaults.baseWidth;
      out.push(item);
    }
  };
  const chair = (): void => {
    if (defaults.chairRailProfile !== 'none' && profileById(defaults.chairRailProfile)) {
      out.push({ profile: defaults.chairRailProfile, type: 'chair', height: profileById(defaults.chairRailProfile)!.size, vOffset: defaults.chairRailHeight });
    }
  };
  const crown = (): void => {
    if (defaults.crownProfile !== 'none' && profileById(defaults.crownProfile)) out.push({ profile: defaults.crownProfile, type: 'crown', height: defaults.crownHeight, vOffset: 0 });
  };
  switch (trim) {
    case 'formal':
      base();
      if (defaults.chairRailIn === 'formal' || (defaults.chairRailIn === 'dining' && chairRail)) chair();
      if (defaults.crownIn !== 'none') crown();
      break;
    case 'standard':
      base();
      if (defaults.crownIn === 'all') crown();
      break;
    case 'utility':
      base();
      break;
    case 'crown-only':
      if (defaults.crownIn !== 'none') crown();
      break;
    default:
      break;
  }
  return out;
}

/** A built-in type's molding info by id and kind (for callers without the plan's room types). */
export function builtinTypeInfo(typeId: string | undefined, kind: RoomKind): TypeMoldingInfo {
  return { trim: trimClassOf(typeId, kind), chairRail: !!typeDef(typeId)?.chairRail };
}

/** A room type's default moldings: its own list, else the floor defaults for its trim class. */
export function typeMoldings(info: TypeMoldingInfo, defaults: MoldingDefaults): MoldingItem[] {
  if (info.moldings) return validList(info.moldings, defaults);
  return floorMoldings(info.trim, info.chairRail, defaults);
}

/** A room's moldings: its own list, else its type's (which falls back to the floor defaults). */
export function effectiveMoldings(tag: Pick<RoomTag, 'moldingList'> | undefined, info: TypeMoldingInfo, defaults: MoldingDefaults): MoldingItem[] {
  if (tag?.moldingList) return validList(tag.moldingList, defaults);
  return typeMoldings(info, defaults);
}

/**
 * The list an earlier version's per-slot settings meant: each slot its own
 * setting (null = none), or the type's default for that slot.
 */
export function legacyToList(old: LegacyRoomMoldings, byType: MoldingItem[], defaults: MoldingDefaults): MoldingItem[] {
  const out: MoldingItem[] = [];
  const slots: [keyof LegacyRoomMoldings, MoldingType][] = [
    ['base', 'base'],
    ['chairRail', 'chair'],
    ['crown', 'crown'],
  ];
  for (const [slot, type] of slots) {
    const own = old[slot];
    if (own === undefined) {
      out.push(...byType.filter((m) => m.type === type));
      continue;
    }
    if (own === null) continue;
    const p = profileById(own.profile);
    if (!p) continue;
    // Chair rails stored the rail's height above the floor; base and crown their size.
    if (type === 'chair') out.push({ profile: p.id, type, height: p.size, vOffset: Number(own.height) || defaults.chairRailHeight });
    else out.push({ profile: p.id, type, height: Number(own.height) > 0 ? Number(own.height) : p.size, vOffset: 0 });
  }
  return out;
}

/** Short description of a list: "Colonial 5 1/4", Crown 5 1/4"" or "None". */
export function describeList(list: MoldingItem[]): string {
  if (!list.length) return 'None';
  return list.map((m) => profileById(m.profile)?.label ?? m.profile).join(', ');
}
