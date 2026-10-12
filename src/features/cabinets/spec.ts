// Cabinet kinds, their standard sizes, per-cabinet options and plan-wide
// cabinet defaults. Pure data and getters: no DOM, no three.js.
//
// A cabinet is a library object (PlacedObject) whose catalogId is one of the
// kinds below. Its options live in `o.props` (see CabinetProps); an option that
// is not set falls back to the kind's default, then to the plan's defaults for
// its family (Default Settings > Cabinets > Base / Wall / Full Height Cabinet
// Defaults), then to the built-in default — so changing a plan default updates
// every cabinet that has not been overridden (Chief Architect's "dynamic
// defaults" [M p.644]).

import type { PlacedObject } from '../../core/model';

export type Family = 'base' | 'wall' | 'tall' | 'vanity' | 'island' | 'shelf' | 'partition';

/** The three Chief defaults dialogs: Base, Wall and Full Height Cabinet Defaults. */
export type DefaultsFamily = 'base' | 'wall' | 'tall';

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
  | 'island'
  | 'filler'
  | 'shelf'
  | 'partition';

export type DoorStyle = 'slab' | 'shaker' | 'raised' | 'glass' | 'open';
export type Hardware = 'bar' | 'knob' | 'cup' | 'none';
export type Backsplash = 'none' | '4in' | 'full';
export type SinkType = 'single' | 'double' | 'undermount' | 'farmhouse' | 'none';
export type VanitySink = 'undermount' | 'integrated' | 'vessel' | 'none';
export type IslandFixture = 'none' | 'sink' | 'cooktop';
export type CornerType = 'lazy-susan' | 'blind';
/** Box Construction [M p.672]. */
export type Construction = 'framed' | 'frameless';
/** Door/Drawer Overlay [M p.672]. */
export type Overlay = 'full' | 'traditional' | 'inset';
/** Countertop edge profile. */
export type CounterEdge = 'square' | 'eased' | 'bevel' | 'bullnose';
/** Countertop Corner Treatment of exposed outside corners [M p.670]. */
export type CounterCorner = 'none' | 'clipped' | 'rounded';

/** Cabinet face item types (Front/Sides/Back panel, [M p.675]). */
export type FaceItemType = 'drawer' | 'false-drawer' | 'door' | 'door-left' | 'door-right' | 'double-door' | 'opening' | 'blank' | 'appliance';

/**
 * One row of a custom cabinet front, from the top down. `h` is the row's
 * opening height (the row without one takes what is left); `n` side-by-side
 * items of the row's type (Chief's Split Vertical / horizontal layout).
 */
export interface FaceRow {
  type: FaceItemType;
  h?: number;
  n?: number;
  /** Auto doors: the hinge side of a single door. */
  hinge?: 'left' | 'right';
  /** The item's own door or drawer style (Chief: per face item); else the cabinet's. */
  style?: DoorStyle;
}

/** Side Type of a cabinet's back, left or right side [M p.674]. */
export type SideType = 'default' | 'finished' | 'auto-paneled' | 'paneled' | 'match-front' | 'none';

/** Material slots of a cabinet (surface keys are `<objectId>:<slot>`). */
export type Slot = 'box' | 'door' | 'countertop' | 'backsplash' | 'hardware' | 'sink' | 'faucet' | 'glass' | 'appliance' | 'cooktop';

/** Options stored in PlacedObject.props for cabinets. All optional. */
export interface CabinetProps {
  /** Set on newly placed cabinets (from the library); the cabinets normalizer snaps them and clears it. */
  _place?: boolean;
  doorStyle?: DoorStyle;
  /** Drawer front style; unset follows the door style. */
  drawerStyle?: DoorStyle;
  /** Number of doors per opening: 'auto' = by the Auto Door Threshold. */
  doors?: 'auto' | 1 | 2;
  /** Single doors: hinge side as seen from the front. */
  hinge?: 'left' | 'right';
  /** Drawers (stacked from the top). */
  drawers?: number;
  hardware?: Hardware;
  countertop?: boolean;
  counterThickness?: number;
  overhang?: number;
  /** Non-uniform countertop overhangs (Uniform unchecked); missing sides use `overhang`. */
  overhangSides?: { front?: number; back?: number; left?: number; right?: number };
  /** Countertop edge profile (the whole run). */
  counterEdge?: CounterEdge;
  /** Corner Treatment of the countertop's exposed outside corners at this cabinet, and the Corner Width. */
  counterCorner?: CounterCorner;
  counterCornerWidth?: number;
  backsplash?: Backsplash;
  /** Height of a standard backsplash. */
  backsplashHeight?: number;
  toeKick?: boolean;
  toeHeight?: number;
  toeDepth?: number;
  /** Flat Sides [M p.671]: no toe kick recess on the exposed ends (only at the front). */
  flatSides?: boolean;
  crown?: boolean;
  lightRail?: boolean;
  /** Base molding along the bottom of the front and exposed ends (on the toe kick when there is one). */
  baseMolding?: boolean;
  construction?: Construction;
  overlay?: Overlay;
  /** Stile width / separation of framed cabinets. */
  stile?: number;
  /** Full overlay: gap between fronts. */
  reveal?: number;
  /** Traditional overlay: how far fronts overlap the face frame. */
  overlap?: number;
  /** Custom front (top to bottom); unset = the automatic front of the kind. */
  face?: FaceRow[];
  /** Side types of the back, left and right sides. */
  sides?: { left?: SideType; right?: SideType; back?: SideType };
  /** Show doors / drawers open in plan and 3D. */
  openDoors?: boolean;
  openDrawers?: boolean;
  /** Door swing angle when shown open (degrees). */
  swingAngle?: number;
  /** Suppress automatic fillers beside this cabinet. */
  noAutoFillers?: boolean;
  /**
   * Suppress Adjacent Room Moldings [M p.669]: room base, chair rail and crown
   * moldings stop behind the cabinet. Unset: on for base, full height, bath and
   * island cabinets, off for wall cabinets (read by the moldings feature).
   */
  suppressRoomMoldings?: boolean;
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

/** Defaults of one cabinet family (Base / Wall / Full Height Cabinet Defaults [M p.643]). */
export interface FamilyDefaults {
  width?: number;
  depth?: number;
  height?: number;
  /** Floor to bottom (wall cabinets). */
  bottom?: number;
  doorStyle?: DoorStyle;
  drawerStyle?: DoorStyle;
  hardware?: Hardware;
  toeKick?: boolean;
  toeHeight?: number;
  toeDepth?: number;
  counterThickness?: number;
  overhang?: number;
  backsplash?: Backsplash;
  counterEdge?: CounterEdge;
  counterCorner?: CounterCorner;
  counterCornerWidth?: number;
  backsplashHeight?: number;
  crown?: boolean;
  lightRail?: boolean;
  baseMolding?: boolean;
  construction?: Construction;
  overlay?: Overlay;
  stile?: number;
  reveal?: number;
  /** Traditional overlay: how far fronts overlap the face frame. */
  overlap?: number;
  /** Default materials by slot ('box' and 'door' are the cabinet finish). */
  mat?: Partial<Record<Slot, string>>;
}

/** Plan-wide cabinet defaults (Default Settings > Cabinets). */
export interface CabinetDefaults {
  base?: FamilyDefaults;
  wall?: FamilyDefaults;
  tall?: FamilyDefaults;
  // General Cabinet Defaults [M p.644]
  minWidth?: number;
  autoDoorThreshold?: number;
  autoFillers?: boolean;
  autoBlind?: boolean;
  useResizeIncrement?: boolean;
  resizeIncrement?: number;
  showClosedFronts?: boolean;
  // Older plans kept one set of defaults for every family; read as a fallback (migrated on load).
  doorStyle?: DoorStyle;
  hardware?: Hardware;
  backsplash?: Backsplash;
  counterThickness?: number;
  overhang?: number;
  toeKick?: boolean;
  crown?: boolean;
  mat?: Partial<Record<Slot, string>>;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Cabinet defaults (features/cabinets). */
    cabinets?: CabinetDefaults;
  }
}

const BASE_MAT: Record<Slot, string> = {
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
};

type ResolvedFamily = Required<Omit<FamilyDefaults, 'mat' | 'drawerStyle'>> & { mat: Record<Slot, string> };

const COMMON: Omit<ResolvedFamily, 'width' | 'depth' | 'height' | 'bottom' | 'toeKick'> = {
  doorStyle: 'shaker',
  hardware: 'bar',
  toeHeight: 4,
  toeDepth: 3,
  counterThickness: 1.5,
  overhang: 1,
  backsplash: '4in',
  counterEdge: 'square',
  counterCorner: 'none',
  counterCornerWidth: 2,
  backsplashHeight: 4,
  crown: false,
  lightRail: false,
  baseMolding: false,
  construction: 'framed',
  overlay: 'full',
  stile: 1.5,
  reveal: 0.125,
  overlap: 0.5,
  mat: BASE_MAT,
};

/** Built-in family defaults (Chief: base 24" deep x 34 1/2", wall 12" deep at 54", full height 84"). */
export const BUILTIN_FAMILY: Record<DefaultsFamily, ResolvedFamily> = {
  base: { ...COMMON, width: 24, depth: 24, height: 34.5, bottom: 0, toeKick: true },
  wall: { ...COMMON, width: 30, depth: 12, height: 30, bottom: 54, toeKick: false },
  tall: { ...COMMON, width: 24, depth: 24, height: 84, bottom: 0, toeKick: true },
};

/** Built-in General Cabinet Defaults. */
export const BUILTIN_GENERAL = {
  minWidth: 9,
  autoDoorThreshold: 24,
  autoFillers: true,
  autoBlind: true,
  useResizeIncrement: false,
  resizeIncrement: 3,
  showClosedFronts: false,
};

/** Kept for callers of the old single set of defaults (the base family). */
export const BUILTIN_DEFAULTS = {
  doorStyle: BUILTIN_FAMILY.base.doorStyle,
  hardware: BUILTIN_FAMILY.base.hardware,
  backsplash: BUILTIN_FAMILY.base.backsplash,
  counterThickness: BUILTIN_FAMILY.base.counterThickness,
  overhang: BUILTIN_FAMILY.base.overhang,
  toeKick: true,
  crown: false,
  mat: BASE_MAT,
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
  /** Fillers are 3" wide by default [M p.649]. */
  filler: 3,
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
  /** The kind's size follows the family defaults when placed with a cabinet tool. */
  standard?: boolean;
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
const FILLER_W = [1, 1.5, 2, 3, 4, 6];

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
    standard: true,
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
  {
    id: 'cab-filler-base',
    name: 'Base Cabinet Filler',
    category: 'Cabinets/Base',
    family: 'base',
    type: 'filler',
    typeLabel: 'Base Filler',
    width: STD.filler,
    depth: STD.baseDepth,
    height: STD.baseHeight,
    widths: FILLER_W,
    keywords: ['filler', 'base', 'kitchen', 'BF'],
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
    standard: true,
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
  {
    id: 'cab-filler-wall',
    name: 'Wall Cabinet Filler',
    category: 'Cabinets/Wall',
    family: 'wall',
    type: 'filler',
    typeLabel: 'Wall Filler',
    width: STD.filler,
    depth: STD.wallDepth,
    height: 30,
    elevation: STD.wallElevation,
    widths: FILLER_W,
    heights: WALL_H,
    keywords: ['filler', 'wall', 'upper', 'WF'],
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
    standard: true,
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
  {
    id: 'cab-filler-tall',
    name: 'Full Height Filler',
    category: 'Cabinets/Full Height',
    family: 'tall',
    type: 'filler',
    typeLabel: 'Full Height Filler',
    width: STD.filler,
    depth: STD.tallDepth,
    height: 84,
    widths: FILLER_W,
    heights: TALL_H,
    keywords: ['filler', 'tall', 'full height', 'UF'],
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
  // ---- Shelves and partitions [M p.646-647]
  {
    id: 'cab-shelf',
    name: 'Shelf',
    category: 'Cabinets/Shelves and Partitions',
    family: 'shelf',
    type: 'shelf',
    typeLabel: 'Shelf',
    width: 36,
    depth: 12,
    height: 1,
    elevation: 60,
    widths: range(12, 96, 6),
    keywords: ['shelf', 'shelves', 'floating', 'closet', 'storage'],
  },
  {
    id: 'cab-partition',
    name: 'Partition',
    category: 'Cabinets/Shelves and Partitions',
    family: 'partition',
    type: 'partition',
    typeLabel: 'Partition',
    width: 1.5,
    depth: 24,
    height: 36,
    widths: [0.75, 1, 1.5, 2, 3],
    defaultProps: { toeKick: false },
    keywords: ['partition', 'panel', 'divider', 'end panel', 'waterfall', 'storage'],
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

/** Cabinet boxes proper (not shelves or partitions). */
export function isCabinetBox(k: KindSpec | undefined): boolean {
  return !!k && k.family !== 'shelf' && k.family !== 'partition';
}

export function isFiller(o: Pick<PlacedObject, 'catalogId'>): boolean {
  return kindOf(o)?.type === 'filler';
}

/** The filler kind of a family, and back. */
export function fillerKindOf(family: DefaultsFamily): KindSpec {
  return byId.get(family === 'base' ? 'cab-filler-base' : family === 'wall' ? 'cab-filler-wall' : 'cab-filler-tall')!;
}

/** Which defaults dialog governs a kind. */
export function defaultsFamilyOf(k: KindSpec | undefined): DefaultsFamily | null {
  if (!k) return null;
  if (k.family === 'base' || k.family === 'vanity' || k.family === 'island') return 'base';
  if (k.family === 'wall') return 'wall';
  if (k.family === 'tall') return 'tall';
  return null;
}

/** Base-type cabinets carry a countertop (base, vanity, island, base fillers). */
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

/** The plan's defaults for a family (empty when none were set). */
export function familyDefaults(plan: PlanLike | undefined, fam: DefaultsFamily): FamilyDefaults {
  return defaultsOf(plan)[fam] ?? {};
}

/** A resolved family default: the plan's value, a legacy single default, else the built-in one. */
export function familyValue<K extends keyof ResolvedFamily>(plan: PlanLike | undefined, fam: DefaultsFamily, key: K): ResolvedFamily[K] {
  const own = familyDefaults(plan, fam)[key as keyof FamilyDefaults];
  if (own !== undefined && own !== null && key !== 'mat') return own as ResolvedFamily[K];
  const legacy = (defaultsOf(plan) as Record<string, unknown>)[key];
  if (legacy !== undefined && legacy !== null && key !== 'mat') return legacy as ResolvedFamily[K];
  return BUILTIN_FAMILY[fam][key];
}

/** A General Cabinet Defaults value. */
export function generalValue<K extends keyof typeof BUILTIN_GENERAL>(plan: PlanLike | undefined, key: K): (typeof BUILTIN_GENERAL)[K] {
  const v = defaultsOf(plan)[key];
  return (v === undefined || v === null ? BUILTIN_GENERAL[key] : v) as (typeof BUILTIN_GENERAL)[K];
}

type Resolvable =
  | 'doorStyle'
  | 'drawerStyle'
  | 'hardware'
  | 'backsplash'
  | 'backsplashHeight'
  | 'counterThickness'
  | 'overhang'
  | 'toeKick'
  | 'toeHeight'
  | 'toeDepth'
  | 'crown'
  | 'lightRail'
  | 'baseMolding'
  | 'construction'
  | 'overlay'
  | 'stile'
  | 'reveal'
  | 'overlap'
  | 'counterEdge'
  | 'counterCorner'
  | 'counterCornerWidth';

/** An option with fallbacks: the cabinet's own value, its kind's default, the family default, the built-in default. */
export function opt<K extends Exclude<Resolvable, 'drawerStyle'>>(plan: PlanLike | undefined, o: PlacedObject, key: K): NonNullable<CabinetProps[K]> {
  const own = propsOf(o)[key];
  if (own !== undefined && own !== null) return own as NonNullable<CabinetProps[K]>;
  const kind = kindOf(o)?.defaultProps?.[key];
  if (kind !== undefined) return kind as NonNullable<CabinetProps[K]>;
  const fam = defaultsFamilyOf(kindOf(o)) ?? 'base';
  return familyValue(plan, fam, key) as NonNullable<CabinetProps[K]>;
}

/** Effective door style (kinds that are always open stay open). */
export function doorStyleOf(plan: PlanLike | undefined, o: PlacedObject): DoorStyle {
  const k = kindOf(o);
  if (k?.type === 'shelf-end' || k?.type === 'wall-open') return 'open';
  return opt(plan, o, 'doorStyle');
}

/** Effective drawer front style: its own, the family's, else following the door style (glass doors get shaker drawers). */
export function drawerStyleOf(plan: PlanLike | undefined, o: PlacedObject): DoorStyle {
  const own = propsOf(o).drawerStyle ?? familyDefaults(plan, defaultsFamilyOf(kindOf(o)) ?? 'base').drawerStyle;
  if (own && own !== 'open') return own;
  const d = doorStyleOf(plan, o);
  return d === 'glass' || d === 'open' ? 'shaker' : d;
}

/** Default material of a slot for this cabinet (before painted overrides). */
export function slotDefault(plan: PlanLike | undefined, o: PlacedObject, slot: Slot): string {
  const own = propsOf(o).mat?.[slot];
  if (own) return own;
  const fam = defaultsFamilyOf(kindOf(o)) ?? 'base';
  const famMat = familyDefaults(plan, fam).mat?.[slot];
  if (famMat) return famMat;
  const legacy = defaultsOf(plan).mat?.[slot];
  if (legacy) return legacy;
  if (slot === 'sink' && (kindOf(o)?.family === 'vanity' || (kindOf(o)?.type === 'sink' && propsOf(o).sink === 'farmhouse'))) return 'porcelain-white';
  return BASE_MAT[slot];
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

/** Does this cabinet stop room moldings behind it (Suppress Adjacent Room Moldings)? */
export function suppressesRoomMoldings(o: PlacedObject): boolean {
  const own = propsOf(o).suppressRoomMoldings;
  if (own !== undefined) return own;
  const k = kindOf(o);
  return !!k && k.family !== 'wall' && k.family !== 'shelf' && k.family !== 'partition';
}

/** Does this cabinet have a toe kick? */
export function hasToeKick(plan: PlanLike | undefined, o: PlacedObject): boolean {
  const k = kindOf(o);
  if (!k || k.family === 'wall' || k.family === 'shelf' || k.type === 'fridge') return false;
  if (k.family === 'partition') return propsOf(o).toeKick === true;
  return opt(plan, o, 'toeKick');
}

/** Toe kick height and depth (0 when there is none). */
export function toeHeightOf(plan: PlanLike | undefined, o: PlacedObject): number {
  if (!hasToeKick(plan, o)) return 0;
  return Math.max(0, Math.min(opt(plan, o, 'toeHeight'), o.height / 2));
}

export function toeDepthOf(plan: PlanLike | undefined, o: PlacedObject): number {
  return Math.max(0, Math.min(opt(plan, o, 'toeDepth'), o.depth / 2));
}

/** Number of door leaves across an opening of width w (Auto Door Threshold [M p.645]). */
export function doorCount(o: PlacedObject, openingWidth: number, plan?: PlanLike): 1 | 2 {
  const d = propsOf(o).doors;
  if (d === 1 || d === 2) return d;
  // The opening behind the doors is the face less the box sides.
  return openingWidth - 2 * STD.side <= generalValue(plan, 'autoDoorThreshold') + 1e-6 ? 1 : 2;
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

/** Kinds whose front can be edited item by item (rectangular boxes with one front). */
export function hasEditableFront(k: KindSpec | undefined): boolean {
  if (!k) return false;
  return ['base', 'drawer', 'sink', 'wall', 'wall-glass', 'pantry', 'linen', 'vanity', 'vanity-double', 'island', 'oven'].includes(k.type);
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
  { value: '4in', label: 'Standard height' },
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

export const CONSTRUCTIONS: { value: Construction; label: string }[] = [
  { value: 'framed', label: 'Framed' },
  { value: 'frameless', label: 'Frameless' },
];

export const COUNTER_EDGES: { value: CounterEdge; label: string }[] = [
  { value: 'square', label: 'Square' },
  { value: 'eased', label: 'Eased' },
  { value: 'bevel', label: 'Bevel' },
  { value: 'bullnose', label: 'Full Bullnose' },
];

export const COUNTER_CORNERS: { value: CounterCorner; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'clipped', label: 'Clipped' },
  { value: 'rounded', label: 'Rounded' },
];

export const OVERLAYS: { value: Overlay; label: string }[] = [
  { value: 'full', label: 'Full Overlay' },
  { value: 'traditional', label: 'Traditional Overlay' },
  { value: 'inset', label: 'Inset' },
];

export const FACE_ITEM_TYPES: { value: FaceItemType; label: string }[] = [
  { value: 'drawer', label: 'Drawer' },
  { value: 'false-drawer', label: 'False Drawer' },
  { value: 'door', label: 'Auto Door' },
  { value: 'door-left', label: 'Left Door' },
  { value: 'door-right', label: 'Right Door' },
  { value: 'double-door', label: 'Double Door' },
  { value: 'opening', label: 'Opening' },
  { value: 'blank', label: 'Blank Area' },
  { value: 'appliance', label: 'Appliance' },
];

export const SIDE_TYPES: { value: SideType; label: string }[] = [
  { value: 'default', label: 'Use Default' },
  { value: 'finished', label: 'Finished' },
  { value: 'auto-paneled', label: 'Auto Paneled' },
  { value: 'paneled', label: 'Paneled' },
  { value: 'match-front', label: 'Match Front' },
  { value: 'none', label: 'None' },
];

export function labelOfOption<T extends string>(list: { value: T; label: string }[], v: T): string {
  return list.find((x) => x.value === v)?.label ?? v;
}

/**
 * The size and height a kind gets when placed with a cabinet tool: standard
 * kinds take the family defaults' width; depth, height and floor to bottom
 * follow the family defaults where the kind uses its family's standard ones.
 */
export function placedSize(plan: PlanLike | undefined, k: KindSpec): { width: number; depth: number; height: number; elevation: number } {
  const fam = defaultsFamilyOf(k);
  const out = { width: k.width, depth: k.depth, height: k.height, elevation: k.elevation ?? 0 };
  if (!fam || k.family === 'vanity' || k.type === 'linen') return out;
  const B = BUILTIN_FAMILY[fam];
  const W = familyValue(plan, fam, 'width');
  const D = familyValue(plan, fam, 'depth');
  const H = familyValue(plan, fam, 'height');
  const bottom = familyValue(plan, fam, 'bottom');
  if (k.standard) out.width = W;
  const special = k.type === 'corner' || k.type === 'wall-corner' || k.type === 'island';
  if (!special && Math.abs(k.depth - B.depth) < 0.01) out.depth = D;
  if (k.type === 'wall-microwave') {
    // Keep the top in line with the other wall cabinets.
    out.elevation = Math.max(0, bottom + H - k.height);
    return out;
  }
  if (Math.abs(k.height - B.height) < 0.01 || k.type === 'filler' || k.type === 'wall-glass' || k.type === 'wall-corner' || k.type === 'wall-open') out.height = H;
  if (fam === 'wall') out.elevation = bottom;
  return out;
}
