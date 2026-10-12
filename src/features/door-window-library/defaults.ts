// Door and Window Defaults, Chief Architect style [M p.571, p.603]: one
// defaults record per door type (Interior and Exterior Door, Doorway,
// Interior and Exterior Sliding Door, Pocket, Bifold, Garage, Fixed, Barn and
// Shower Door) and per window type (Window, Pass-Through, Wall Niche, Bay,
// Box and Bow Window). Each Build tool places its own type from its record;
// hinged and sliding doors pick the interior or exterior record from the
// rooms on either side of the wall. Size and style are copied when a door or
// window is placed; the options (casing, lites, hardware, swing angle,
// open/closed display...) are dynamic: an opening that has not set an option
// itself follows its type's defaults, so changing the defaults updates the
// doors and windows that use them.

import type { Opening, OpeningKind, PlanData, PlanSettings } from '../../core/model';
import type { Family, StyleSpec } from './styles';
import type { BayLabel, BayUnit, CasingSpec, DoorPanels, OpaqueGlass, PairSwing, GlassKind, HardwareFinish, LintelSpec, LiteStyle, ShutterSpec, SillTrim, TopEdge, TreatmentSpec } from './types';

export type DefaultsKey =
  | 'door-interior'
  | 'door-exterior'
  | 'doorway'
  | 'sliding-interior'
  | 'sliding-exterior'
  | 'pocket'
  | 'bifold'
  | 'garage'
  | 'fixed'
  | 'barn'
  | 'shower'
  | 'window'
  | 'pass-through'
  | 'niche'
  | 'bay'
  | 'box'
  | 'bow';

/** Options that follow the type's defaults until an opening sets its own. */
export interface DynamicOptions {
  casing?: CasingSpec;
  sillTrim?: SillTrim;
  lites?: LiteStyle;
  glass?: GlassKind;
  hardware?: HardwareFinish;
  openAngle?: number;
  openPct?: number;
  showOpen2d?: boolean;
  showOpen3d?: boolean;
  thickness?: number;
  undercut?: number;
  doorPanels?: DoorPanels;
  swingBoth?: boolean;
  pairSwing?: PairSwing;
  swingFromCenter?: boolean;
  opaqueGlass?: OpaqueGlass;
  topEdge?: TopEdge;
  lintel?: LintelSpec;
  shutters?: ShutterSpec;
  treatment?: TreatmentSpec;
  frameWidth?: number;
  sashWidth?: number;
  liteCols?: number;
  liteRows?: number;
  muntinWidth?: number;
  topSashOnly?: boolean;
  bottomSash?: number;
  tempered?: boolean;
  egress?: boolean;
  fireDoor?: boolean;
  uFactor?: number;
  shgc?: number;
  bayDepth?: number;
  bowSections?: number;
  bayAngle?: number;
  bayCenter?: BayUnit;
  baySides?: BayUnit;
  bayLabel?: BayLabel;
  nicheDepth?: number;
  garageWindows?: boolean;
}

export const DYNAMIC_KEYS: (keyof DynamicOptions)[] = [
  'casing',
  'sillTrim',
  'lites',
  'glass',
  'hardware',
  'openAngle',
  'openPct',
  'showOpen2d',
  'showOpen3d',
  'thickness',
  'undercut',
  'doorPanels',
  'swingBoth',
  'pairSwing',
  'swingFromCenter',
  'opaqueGlass',
  'topEdge',
  'lintel',
  'shutters',
  'treatment',
  'frameWidth',
  'sashWidth',
  'liteCols',
  'liteRows',
  'muntinWidth',
  'topSashOnly',
  'bottomSash',
  'tempered',
  'egress',
  'fireDoor',
  'uFactor',
  'shgc',
  'bayDepth',
  'bowSections',
  'bayAngle',
  'bayCenter',
  'baySides',
  'bayLabel',
  'nicheDepth',
  'garageWindows',
];

/** A stored defaults record: the placed style and size plus dynamic options. */
export interface TypeDefaults extends DynamicOptions {
  style?: string;
  width?: number;
  height?: number;
  /** Windows: sill height (Chief shows Floor to Top and Height; top = sill + height). */
  sill?: number;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Door and Window Defaults by type (absent values use the built-in ones). */
    openingDefaults?: Partial<Record<DefaultsKey, TypeDefaults>>;
  }
}

export interface TypeInfo {
  key: DefaultsKey;
  /** Name in the Default Settings tree and the dialog title ("Exterior Door" → "Exterior Door Defaults"). */
  label: string;
  kind: OpeningKind;
  /** Default Settings tree category. */
  group: 'Doors' | 'Windows';
  /** Built-in style and size. */
  style: string;
  width: number;
  height: number;
  sill: number;
  /** Families offered in the defaults' Style list (Chief: the Door Type can't change in a defaults dialog). */
  families: Family[];
}

const DOOR = (key: DefaultsKey, label: string, style: string, families: Family[], width: number, height = 80): TypeInfo => ({ key, label, kind: 'door', group: 'Doors', style, width, height, sill: 0, families });
const WIN = (key: DefaultsKey, label: string, style: string, families: Family[], width: number, height: number, sill: number): TypeInfo => ({ key, label, kind: 'window', group: 'Windows', style, width, height, sill, families });

/** Chief's built-in types; interior doors default to 2868, exterior to 3068, windows to a 6'8" top. */
export const TYPES: TypeInfo[] = [
  DOOR('door-interior', 'Interior Door', 'hinged', ['hinged', 'double'], 32),
  DOOR('door-exterior', 'Exterior Door', 'door-half-lite', ['hinged', 'double', 'entry'], 36),
  { key: 'doorway', label: 'Doorway', kind: 'opening', group: 'Doors', style: 'cased-opening', width: 36, height: 80, sill: 0, families: ['cased', 'wrapped'] },
  DOOR('sliding-interior', 'Interior Sliding Door', 'door-bypass', ['bypass', 'sliding'], 60),
  DOOR('sliding-exterior', 'Exterior Sliding Door', 'door-sliding-2', ['sliding', 'bypass'], 72),
  DOOR('pocket', 'Pocket Door', 'door-pocket', ['pocket'], 32),
  DOOR('bifold', 'Bifold Door', 'door-bifold-2', ['bifold'], 30),
  DOOR('garage', 'Garage Door', 'door-garage-16', ['garage'], 192, 84),
  DOOR('fixed', 'Fixed Door', 'door-fixed', ['fixed-door'], 14),
  DOOR('barn', 'Barn Door', 'door-barn', ['barn'], 36, 84),
  DOOR('shower', 'Shower Door', 'door-shower', ['shower'], 30, 76),
  WIN('window', 'Window', 'double-hung', ['double-hung', 'single-hung', 'win-fixed', 'casement', 'awning', 'hopper', 'win-sliding', 'shaped'], 36, 48, 32),
  WIN('pass-through', 'Pass-Through', 'opening-pass-through', ['pass-through'], 48, 40, 36),
  WIN('niche', 'Wall Niche', 'window-niche', ['niche'], 24, 36, 40),
  WIN('bay', 'Bay Window', 'window-bay', ['bay'], 72, 54, 20),
  WIN('box', 'Box Window', 'window-box', ['box'], 50, 48, 24),
  WIN('bow', 'Bow Window', 'window-bow', ['bow'], 96, 54, 20),
];

export const typeInfo = new Map(TYPES.map((t) => [t.key, t]));

/** The defaults type a family follows (hinged and sliding doors by interior / exterior). */
export function keyForFamily(family: Family, exterior: boolean): DefaultsKey {
  switch (family) {
    case 'hinged':
    case 'double':
    case 'entry':
      return exterior ? 'door-exterior' : 'door-interior';
    case 'sliding':
    case 'bypass':
      return exterior ? 'sliding-exterior' : 'sliding-interior';
    case 'pocket':
      return 'pocket';
    case 'bifold':
      return 'bifold';
    case 'garage':
      return 'garage';
    case 'fixed-door':
      return 'fixed';
    case 'barn':
      return 'barn';
    case 'shower':
      return 'shower';
    case 'cased':
    case 'wrapped':
      return 'doorway';
    case 'pass-through':
      return 'pass-through';
    case 'niche':
      return 'niche';
    case 'bay':
      return 'bay';
    case 'box':
      return 'box';
    case 'bow':
      return 'bow';
    default:
      return 'window';
  }
}

/** The defaults type of an opening: its own interior/exterior choice, else interior. */
export function keyForOpening(o: Pick<Opening, 'location'>, spec: StyleSpec): DefaultsKey {
  return keyForFamily(spec.family, o.location === 'exterior');
}

/** Tools and the type they place (hinged and sliding by the rooms). */
export const TOOL_TYPES: Record<string, (exterior: boolean) => DefaultsKey> = {
  door: (ext) => (ext ? 'door-exterior' : 'door-interior'),
  opening: () => 'doorway',
  'sliding-door': (ext) => (ext ? 'sliding-exterior' : 'sliding-interior'),
  'garage-door': () => 'garage',
  window: () => 'window',
  'bay-window': () => 'bay',
  'bow-window': () => 'bow',
};

/** Build menu presets that place a type (from its defaults) rather than one style. */
export const TYPE_COMMANDS: Record<string, DefaultsKey> = {
  'door-pocket': 'pocket',
  'door-bifold-2': 'bifold',
  'door-fixed': 'fixed',
  'door-barn': 'barn',
  'door-shower': 'shower',
  'window-box': 'box',
  'opening-pass-through': 'pass-through',
  'window-niche': 'niche',
};

/** The live plan's stored defaults (set by the feature's init; tests may leave it empty). */
export const defaultsSource: { get: () => PlanSettings['openingDefaults'] | undefined } = { get: () => undefined };

/** The stored record of a type (only what the user changed). */
export function storedDefaults(key: DefaultsKey, all = defaultsSource.get()): TypeDefaults {
  return all?.[key] ?? {};
}

/** Style and size a type places, from its record or the built-in values. */
export function placedDefaults(key: DefaultsKey, settings?: PlanSettings): { style: string; width: number; height: number; sill: number } {
  const t = typeInfo.get(key)!;
  const s = storedDefaults(key, settings?.openingDefaults ?? defaultsSource.get());
  return { style: s.style ?? t.style, width: s.width ?? t.width, height: s.height ?? t.height, sill: t.kind === 'door' ? 0 : s.sill ?? t.sill };
}

/**
 * The dynamic option `k` for an opening: its own value, else its type's
 * stored default (else undefined: the style's and the library's defaults).
 */
export function dynamicOption<K extends keyof DynamicOptions>(o: Opening, key: DefaultsKey, k: K): DynamicOptions[K] | undefined {
  const own = (o as DynamicOptions)[k];
  if (own !== undefined) return own;
  return storedDefaults(key)[k];
}

/** Old plans: the core's single door and window size become the hinged door and window defaults. */
export function migrateDefaults(d: PlanData): void {
  const s = d.settings;
  if (s.openingDefaults && typeof s.openingDefaults === 'object') {
    for (const [k, v] of Object.entries(s.openingDefaults)) if (!typeInfo.has(k as DefaultsKey) || !v || typeof v !== 'object') delete (s.openingDefaults as Record<string, unknown>)[k];
    return;
  }
  const out: Partial<Record<DefaultsKey, TypeDefaults>> = {};
  const door = s.door;
  if (door && (door.width !== 36 || door.height !== 80)) {
    out['door-interior'] = { width: door.width, height: door.height };
    out['door-exterior'] = { width: door.width, height: door.height };
  }
  const win = s.window;
  if (win && (win.width !== 36 || win.height !== 48 || win.sill !== 32)) out.window = { width: win.width, height: win.height, sill: win.sill };
  if (Object.keys(out).length) s.openingDefaults = out;
}
