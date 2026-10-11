// Cabinet kinds, their standard sizes, per-cabinet options and plan-wide
// cabinet defaults. Pure data and getters: no DOM, no three.js.
//
// A cabinet is a library object (PlacedObject) whose catalogId is one of the
// kinds below. Its options live in `o.props` (see CabinetProps); an option that
// is not set falls back to the kind's default, then to the plan's cabinet
// defaults (Default Settings > Cabinets), then to the built-in default — so
// changing a plan default updates every cabinet that has not been overridden
// (Chief Architect's "dynamic defaults").

import type { PlacedObject } from '../../core/model';

export type Family = 'base' | 'wall' | 'tall' | 'vanity' | 'island';

export type CabinetType =
  | 'base'
  | 'drawer'
  | 'sink'
  | 'corner'
  | 'end'
  | 'shelf-end'
  | 'wall'
  | 'wall-glass'
  | 'wall-corner'
  | 'wall-open'
  | 'wall-microwave'
  | 'pantry'
  | 'oven'
  | 'fridge'
  | 'vanity'
  | 'vanity-double'
  | 'linen'
  | 'island';

export type DoorStyle = 'slab' | 'shaker' | 'raised' | 'glass' | 'open';
export type Hardware = 'bar' | 'knob' | 'cup' | 'none';
export type Backsplash = 'none' | '4in' | 'full';
export type SinkType = 'single' | 'double' | 'undermount' | 'farmhouse' | 'none';
export type VanitySink = 'undermount' | 'integrated' | 'vessel' | 'none';
export type IslandFixture = 'none' | 'sink' | 'cooktop';
export type CornerType = 'lazy-susan' | 'blind';

/** Material slots of a cabinet (surface keys are `<objectId>:<slot>`). */
export type Slot = 'box' | 'door' | 'countertop' | 'backsplash' | 'hardware' | 'sink' | 'faucet' | 'glass' | 'appliance' | 'cooktop';

/** Options stored in PlacedObject.props for cabinets. All optional. */
export interface CabinetProps {
  /** Set on newly placed cabinets (from the library); the cabinets normalizer snaps them and clears it. */
  _place?: boolean;
  doorStyle?: DoorStyle;
  /** Number of doors per opening: 'auto' = 1 below 24" wide, else 2. */
  doors?: 'auto' | 1 | 2;
  /** Single doors: hinge side as seen from the front. */
  hinge?: 'left' | 'right';
  /** Drawers (stacked from the top). */
  drawers?: number;
  hardware?: Hardware;
  countertop?: boolean;
  counterThickness?: number;
  overhang?: number;
  backsplash?: Backsplash;
  toeKick?: boolean;
  crown?: boolean;
  lightRail?: boolean;
  /** Kitchen sink base / island sink. */
  sink?: SinkType;
  /** Vanity sink style. */
  vanitySink?: VanitySink;
  faucet?: boolean;
  cornerType?: CornerType;
  /** Island: sink or cooktop in the top. */
  fixture?: IslandFixture;
  /** Island: seating overhang on the back (part of the island's depth). */
  seating?: number;
  /** Over-range cabinet: include an over-the-range microwave below it. */
  microwave?: boolean;
  /** Refrigerator surround: side panel thickness. */
  panel?: number;
  /** Materials chosen in the properties panel, by slot. Painted overrides (plan.materials) win. */
  mat?: Partial<Record<Slot, string>>;
}

/** Plan-wide cabinet defaults (Default Settings > Cabinets). */
export interface CabinetDefaults {
  doorStyle?: DoorStyle;
  hardware?: Hardware;
  backsplash?: Backsplash;
  counterThickness?: number;
  overhang?: number;
  toeKick?: boolean;
  crown?: boolean;
  /** Default materials by slot ('box' and 'door' are the cabinet finish). */
  mat?: Partial<Record<Slot, string>>;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Cabinet defaults (features/cabinets). */
    cabinets?: CabinetDefaults;
  }
}

export const BUILTIN_DEFAULTS: Required<Omit<CabinetDefaults, 'mat'>> & { mat: Record<Slot, string> } = {
  doorStyle: 'shaker',
  hardware: 'bar',
  backsplash: '4in',
  counterThickness: 1.5,
  overhang: 1,
  toeKick: true,
  crown: false,
  mat: {
    box: 'cabinet-white',
    door: 'cabinet-white',
    countertop: 'counter-quartz-white',
    backsplash: 'tile-subway-white',
    hardware: 'metal-brushed',
    sink: 'metal-stainless',
    faucet: 'metal-chrome',
    glass: 'glass-clear',
    appliance: 'metal-stainless',
    cooktop: 'plastic-black',
  },
};

/** Standard construction values (inches). */
export const STD = {
  side: 0.75,
  back: 0.5,
  doorT: 0.75,
  reveal: 0.125,
  toeHeight: 4,
  toeDepth: 3,
  splashThickness: 0.75,
  /** Height of a full-height backsplash where no wall cabinet is above. */
  fullSplash: 18,
  fourInch: 4,
  baseDepth: 24,
  baseHeight: 34.5,
  wallDepth: 12,
  wallElevation: 54,
  tallDepth: 24,
  vanityDepth: 21,
  vanityHeight: 32.5,
};

export interface KindSpec {
  id: string;
  name: string;
  category: string;
  family: Family;
  type: CabinetType;
  /** Type column in schedules. */
  typeLabel: string;
  width: number;
  depth: number;
  height: number;
  elevation?: number;
  /** Standard widths offered in the properties panel. */
  widths: number[];
  /** Standard heights offered in the properties panel (wall and tall cabinets). */
  heights?: number[];
  defaultProps?: CabinetProps;
  keywords: string[];
}

const range = (a: number, b: number, step = 3): number[] => {
  const out: number[] = [];
  for (let x = a; x <= b + 1e-9; x += step) out.push(x);
  return out;
};

const BASE_W = range(9, 48);
const WALL_W = range(9, 48);
const WALL_H = [12, 15, 18, 24, 30, 36, 42];
const TALL_H = [84, 90, 96];

export const KINDS: KindSpec[] = [
  // ---- Base
  {
    id: 'cab-base',
    name: 'Base Cabinet',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'base',
    typeLabel: 'Base',
    width: 24,
    depth: STD.baseDepth,
    height: STD.baseHeight,
    widths: BASE_W,
    keywords: ['base', 'kitchen', 'cabinet', 'door', 'drawer', 'B'],
  },
  {
    id: 'cab-drawer-base',
    name: 'Drawer Base',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'drawer',
    typeLabel: 'Drawer Base',
    width: 18,
    depth: STD.baseDepth,
    height: STD.baseHeight,
    widths: range(12, 36),
    defaultProps: { drawers: 3 },
    keywords: ['drawer', 'bank', 'base', 'kitchen', 'DB'],
  },
  {
    id: 'cab-sink-base',
    name: 'Sink Base',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'sink',
    typeLabel: 'Sink Base',
    width: 36,
    depth: STD.baseDepth,
    height: STD.baseHeight,
    widths: range(24, 48),
    defaultProps: { sink: 'double' },
    keywords: ['sink', 'base', 'kitchen', 'faucet', 'farmhouse', 'undermount', 'SB'],
  },
  {
    id: 'cab-corner-base',
    name: 'Corner Base (Lazy Susan)',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'corner',
    typeLabel: 'Corner Base',
    width: 36,
    depth: 36,
    height: STD.baseHeight,
    widths: [33, 36],
    defaultProps: { cornerType: 'lazy-susan' },
    keywords: ['corner', 'lazy susan', 'blind', 'base', 'kitchen', 'LSB', 'BCB'],
  },
  {
    id: 'cab-end-base',
    name: 'Angled End Base',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'end',
    typeLabel: 'Angled End Base',
    width: 12,
    depth: STD.baseDepth,
    height: STD.baseHeight,
    widths: [9, 12, 15, 18],
    keywords: ['end', 'angled', 'base', 'kitchen', 'EB'],
  },
  {
    id: 'cab-shelf-end',
    name: 'Open Shelf End Base',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'shelf-end',
    typeLabel: 'Open Shelf End',
    width: 12,
    depth: STD.baseDepth,
    height: STD.baseHeight,
    widths: [9, 12, 15, 18],
    defaultProps: { doorStyle: 'open' },
    keywords: ['open', 'shelf', 'radius', 'end', 'base', 'kitchen'],
  },
  // ---- Wall
  {
    id: 'cab-wall',
    name: 'Wall Cabinet',
    category: 'Cabinets/Wall',
    family: 'wall',
    type: 'wall',
    typeLabel: 'Wall',
    width: 30,
    depth: STD.wallDepth,
    height: 30,
    elevation: STD.wallElevation,
    widths: WALL_W,
    heights: WALL_H,
    keywords: ['wall', 'upper', 'kitchen', 'cabinet', 'W'],
  },
  {
    id: 'cab-wall-glass',
    name: 'Glass Door Wall Cabinet',
    category: 'Cabinets/Wall',
    family: 'wall',
    type: 'wall-glass',
    typeLabel: 'Wall (Glass Doors)',
    width: 30,
    depth: STD.wallDepth,
    height: 36,
    elevation: STD.wallElevation,
    widths: WALL_W,
    heights: WALL_H,
    defaultProps: { doorStyle: 'glass' },
    keywords: ['wall', 'glass', 'display', 'upper', 'kitchen'],
  },
  {
    id: 'cab-wall-corner',
    name: 'Corner Wall Cabinet (Diagonal)',
    category: 'Cabinets/Wall',
    family: 'wall',
    type: 'wall-corner',
    typeLabel: 'Diagonal Corner Wall',
    width: 24,
    depth: 24,
    height: 30,
    elevation: STD.wallElevation,
    widths: [24, 27],
    heights: WALL_H,
    keywords: ['corner', 'diagonal', 'wall', 'upper', 'DCW'],
  },
  {
    id: 'cab-wall-open',
    name: 'Open Shelf Wall Cabinet',
    category: 'Cabinets/Wall',
    family: 'wall',
    type: 'wall-open',
    typeLabel: 'Open Shelf Wall',
    width: 30,
    depth: STD.wallDepth,
    height: 30,
    elevation: STD.wallElevation,
    widths: WALL_W,
    heights: WALL_H,
    defaultProps: { doorStyle: 'open' },
    keywords: ['open', 'shelf', 'shelves', 'wall', 'upper'],
  },
  {
    id: 'cab-wall-microwave',
    name: 'Over-Range / Microwave Wall Cabinet',
    category: 'Cabinets/Wall',
    family: 'wall',
    type: 'wall-microwave',
    typeLabel: 'Over-Range Wall',
    width: 30,
    depth: STD.wallDepth,
    height: 18,
    elevation: 66,
    widths: [30, 36],
    heights: [12, 15, 18, 24],
    defaultProps: { microwave: true },
    keywords: ['microwave', 'over the range', 'range', 'otr', 'wall', 'upper'],
  },
  // ---- Full height
  {
    id: 'cab-pantry',
    name: 'Pantry Cabinet',
    category: 'Cabinets/Full Height',
    family: 'tall',
    type: 'pantry',
    typeLabel: 'Pantry',
    width: 24,
    depth: STD.tallDepth,
    height: 84,
    widths: range(12, 36),
    heights: TALL_H,
    keywords: ['pantry', 'tall', 'utility', 'full height', 'U'],
  },
  {
    id: 'cab-oven',
    name: 'Double Oven Cabinet',
    category: 'Cabinets/Full Height',
    family: 'tall',
    type: 'oven',
    typeLabel: 'Tall Oven',
    width: 33,
    depth: STD.tallDepth,
    height: 84,
    widths: [27, 30, 33, 36],
    heights: TALL_H,
    keywords: ['oven', 'double oven', 'wall oven', 'tall', 'OTC'],
  },
  {
    id: 'cab-fridge',
    name: 'Refrigerator Surround',
    category: 'Cabinets/Full Height',
    family: 'tall',
    type: 'fridge',
    typeLabel: 'Refrigerator Surround',
    width: 39,
    depth: STD.tallDepth,
    height: 84,
    widths: [33, 36, 39, 42],
    heights: TALL_H,
    defaultProps: { panel: 1.5 },
    keywords: ['refrigerator', 'fridge', 'surround', 'panel', 'tall', 'RTC'],
  },
  // ---- Bath
  {
    id: 'cab-vanity',
    name: 'Vanity',
    category: 'Cabinets/Bath',
    family: 'vanity',
    type: 'vanity',
    typeLabel: 'Vanity',
    width: 36,
    depth: STD.vanityDepth,
    height: STD.vanityHeight,
    widths: [24, 30, 36, 42, 48],
    defaultProps: { vanitySink: 'undermount' },
    keywords: ['vanity', 'bath', 'bathroom', 'sink', 'lavatory', 'V'],
  },
  {
    id: 'cab-vanity-double',
    name: 'Double Vanity',
    category: 'Cabinets/Bath',
    family: 'vanity',
    type: 'vanity-double',
    typeLabel: 'Double Vanity',
    width: 72,
    depth: STD.vanityDepth,
    height: STD.vanityHeight,
    widths: [60, 66, 72],
    defaultProps: { vanitySink: 'undermount' },
    keywords: ['vanity', 'double', 'bath', 'bathroom', 'sinks', 'V'],
  },
  {
    id: 'cab-linen',
    name: 'Linen Tower',
    category: 'Cabinets/Bath',
    family: 'tall',
    type: 'linen',
    typeLabel: 'Linen Tower',
    width: 18,
    depth: STD.vanityDepth,
    height: 84,
    widths: [15, 18, 21, 24],
    heights: [72, 84, 90],
    keywords: ['linen', 'tower', 'bath', 'tall', 'storage'],
  },
  // ---- Island
  {
    id: 'cab-island',
    name: 'Kitchen Island',
    category: 'Cabinets/Island',
    family: 'island',
    type: 'island',
    typeLabel: 'Island',
    width: 72,
    depth: 36,
    height: STD.baseHeight,
    widths: range(48, 120, 6),
    defaultProps: { seating: 12, fixture: 'none' },
    keywords: ['island', 'kitchen', 'seating', 'peninsula', 'breakfast bar'],
  },
];

const byId = new Map(KINDS.map((k) => [k.id, k]));

/** The kind of a cabinet object (undefined for other library objects). */
export function kindOf(o: Pick<PlacedObject, 'catalogId'>): KindSpec | undefined {
  return byId.get(o.catalogId);
}

export function kindById(id: string): KindSpec | undefined {
  return byId.get(id);
}

export function isCabinet(o: Pick<PlacedObject, 'catalogId'>): boolean {
  return byId.has(o.catalogId);
}

/** Base-type cabinets carry a countertop (base, vanity, island). */
export function hasCounterFamily(k: KindSpec): boolean {
  return k.family === 'base' || k.family === 'vanity' || k.family === 'island';
}

export function propsOf(o: PlacedObject): CabinetProps {
  return (o.props ?? {}) as CabinetProps;
}

/** The parts of a plan the cabinet getters read. */
export interface PlanLike {
  settings?: { cabinets?: CabinetDefaults };
  materials?: Record<string, string>;
}

export function defaultsOf(plan: PlanLike | undefined): CabinetDefaults {
  return plan?.settings?.cabinets ?? {};
}

type Resolvable = 'doorStyle' | 'hardware' | 'backsplash' | 'counterThickness' | 'overhang' | 'toeKick' | 'crown';

/** An option with fallbacks: the cabinet's own value, its kind's default, the plan default, the built-in default. */
export function opt<K extends Resolvable>(plan: PlanLike | undefined, o: PlacedObject, key: K): NonNullable<CabinetProps[K]> {
  const own = propsOf(o)[key];
  if (own !== undefined && own !== null) return own as NonNullable<CabinetProps[K]>;
  const kind = kindOf(o)?.defaultProps?.[key];
  if (kind !== undefined) return kind as NonNullable<CabinetProps[K]>;
  const plan1 = defaultsOf(plan)[key];
  if (plan1 !== undefined && plan1 !== null) return plan1 as NonNullable<CabinetProps[K]>;
  return BUILTIN_DEFAULTS[key] as NonNullable<CabinetProps[K]>;
}

/** Effective door style (kinds that are always open stay open). */
export function doorStyleOf(plan: PlanLike | undefined, o: PlacedObject): DoorStyle {
  const k = kindOf(o);
  if (k?.type === 'shelf-end' || k?.type === 'wall-open') return 'open';
  return opt(plan, o, 'doorStyle');
}

/** Default material of a slot for this cabinet (before painted overrides). */
export function slotDefault(plan: PlanLike | undefined, o: PlacedObject, slot: Slot): string {
  const own = propsOf(o).mat?.[slot];
  if (own) return own;
  const plan1 = defaultsOf(plan).mat?.[slot];
  if (plan1) return plan1;
  if (slot === 'sink' && (kindOf(o)?.family === 'vanity' || (kindOf(o)?.type === 'sink' && propsOf(o).sink === 'farmhouse'))) return 'porcelain-white';
  return BUILTIN_DEFAULTS.mat[slot];
}

/** Effective material id of a slot: a painted override wins, then the panel choice, then defaults. */
export function materialOf(plan: PlanLike, o: PlacedObject, slot: Slot): string {
  return plan.materials?.[`${o.id}:${slot}`] ?? slotDefault(plan, o, slot);
}

/** Does this cabinet carry a countertop? */
export function hasCountertop(_plan: PlanLike | undefined, o: PlacedObject): boolean {
  const k = kindOf(o);
  if (!k || !hasCounterFamily(k)) return false;
  return propsOf(o).countertop !== false;
}

/** Does this cabinet have a toe kick? */
export function hasToeKick(plan: PlanLike | undefined, o: PlacedObject): boolean {
  const k = kindOf(o);
  if (!k || k.family === 'wall' || k.type === 'fridge') return false;
  return opt(plan, o, 'toeKick');
}

/** Number of door leaves across an opening of width w. */
export function doorCount(o: PlacedObject, openingWidth: number): 1 | 2 {
  const d = propsOf(o).doors;
  if (d === 1 || d === 2) return d;
  return openingWidth < 24 ? 1 : 2;
}

export function sinkOf(o: PlacedObject): SinkType {
  const k = kindOf(o);
  if (!k) return 'none';
  if (k.type === 'sink') return propsOf(o).sink ?? 'double';
  if (k.type === 'island') return propsOf(o).fixture === 'sink' ? (propsOf(o).sink && propsOf(o).sink !== 'none' && propsOf(o).sink !== 'farmhouse' ? propsOf(o).sink! : 'undermount') : 'none';
  return 'none';
}

export function vanitySinkOf(o: PlacedObject): VanitySink {
  const k = kindOf(o);
  if (k?.family !== 'vanity') return 'none';
  return propsOf(o).vanitySink ?? 'undermount';
}

export function cornerTypeOf(o: PlacedObject): CornerType {
  return propsOf(o).cornerType ?? 'lazy-susan';
}

/** Island seating overhang (part of the island depth), clamped so a box remains. */
export function seatingOf(o: PlacedObject): number {
  const s = propsOf(o).seating ?? 12;
  return Math.max(0, Math.min(s, o.depth - 12));
}

/** Drawers stacked at the top of the cabinet's front. */
export function drawersOf(o: PlacedObject): number {
  const k = kindOf(o);
  const own = propsOf(o).drawers;
  const def = k?.type === 'drawer' ? 3 : k?.type === 'base' || k?.type === 'island' ? 1 : 0;
  return Math.max(0, Math.min(4, Math.round(own ?? def)));
}

export const DOOR_STYLES: { value: DoorStyle; label: string }[] = [
  { value: 'slab', label: 'Slab (flat)' },
  { value: 'shaker', label: 'Shaker' },
  { value: 'raised', label: 'Raised panel' },
  { value: 'glass', label: 'Glass' },
  { value: 'open', label: 'Open (no doors)' },
];

export const HARDWARE: { value: Hardware; label: string }[] = [
  { value: 'bar', label: 'Bar pull' },
  { value: 'knob', label: 'Knob' },
  { value: 'cup', label: 'Cup pull' },
  { value: 'none', label: 'None' },
];

export const BACKSPLASH: { value: Backsplash; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: '4in', label: '4" (standard)' },
  { value: 'full', label: 'Full height (to wall cabinets)' },
];

export const HARDWARE_FINISHES: { value: string; label: string }[] = [
  { value: 'metal-brushed', label: 'Brushed nickel' },
  { value: 'metal-chrome', label: 'Polished chrome' },
  { value: 'metal-stainless', label: 'Stainless steel' },
  { value: 'metal-black', label: 'Matte black' },
  { value: 'metal-brass', label: 'Brass' },
  { value: 'metal-bronze', label: 'Oil-rubbed bronze' },
];

export function labelOfOption<T extends string>(list: { value: T; label: string }[], v: T): string {
  return list.find((x) => x.value === v)?.label ?? v;
}
