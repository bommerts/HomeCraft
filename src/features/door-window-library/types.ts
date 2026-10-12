// Data added to openings by the door & window library (module augmentation;
// every field is optional and falls back to the style's default), plus the
// option lists shown in the properties panel.

import type { Opening } from '../../core/model';
import { sanitizeRough } from '../openings/rough';

export type ArchType = 'none' | 'round' | 'elliptical' | 'gothic' | 'tudor' | 'segment';
export type LiteStyle = 'none' | 'colonial' | 'prairie' | 'craftsman' | 'diamond';
export type CasingStyle = 'none' | 'flat' | 'colonial' | 'craftsman' | 'brickmould';
/**
 * Window/door sill trim. 'stool-apron' = interior stool and apron,
 * 'exterior' = projecting exterior sill (doors: threshold), 'both' = both.
 * (The opening's own `sill` field is the sill height, so this is `sillTrim`.)
 */
export type SillTrim = 'none' | 'stool-apron' | 'exterior' | 'both';
export type GlassKind = 'clear' | 'frosted' | 'tinted';
export type HardwareFinish = 'nickel' | 'chrome' | 'black' | 'bronze' | 'brass' | 'stainless' | 'galvanized';
/** Chief's Door Swing for double doors: both leaves, or only the left / right one (seen from the side they swing away from). */
export type PairSwing = 'both' | 'left' | 'right';
/** Chief's Opaque Glass: by the view (transparent here), or always opaque / transparent. */
export type OpaqueGlass = 'auto' | 'opaque' | 'transparent';

export const PAIR_SWING_OPTIONS: { value: PairSwing; label: string }[] = [
  { value: 'both', label: 'Both Doors Swing' },
  { value: 'left', label: 'Left Swing Only' },
  { value: 'right', label: 'Right Swing Only' },
];

export const OPAQUE_GLASS_OPTIONS: { value: OpaqueGlass; label: string }[] = [
  { value: 'auto', label: 'Automatic' },
  { value: 'opaque', label: 'Opaque' },
  { value: 'transparent', label: 'Transparent' },
];

/** Component window types of a bay, box or bow window. */
export type BayUnit = 'fixed' | 'double-hung' | 'single-hung' | 'casement' | 'awning';
/** Chief's Bay, Box and Bow label options [M p.614]. */
export type BayLabel = 'single' | 'components' | 'none';

export const BAY_UNIT_OPTIONS: { value: BayUnit; label: string }[] = [
  { value: 'double-hung', label: 'Double Hung' },
  { value: 'single-hung', label: 'Single Hung' },
  { value: 'casement', label: 'Casement' },
  { value: 'awning', label: 'Awning' },
  { value: 'fixed', label: 'Fixed Glass' },
];

export const BAY_LABEL_OPTIONS: { value: BayLabel; label: string }[] = [
  { value: 'single', label: 'Show Single Label for Entire Unit' },
  { value: 'components', label: 'Show Component Labels' },
  { value: 'none', label: 'Suppress All Labels' },
];

export interface CasingSpec {
  /** Interior casing profile (also the exterior one unless extStyle is set). */
  style: CasingStyle;
  /** Face width of the interior casing, inches (3.5 typical). */
  width: number;
  /** Casing on the interior face(s). */
  interior: boolean;
  /** Casing on the exterior face (exterior walls only). */
  exterior: boolean;
  extStyle?: CasingStyle;
  extWidth?: number;
}

export interface ArchSpec {
  type: ArchType;
  /** Height of the arch above its spring line, inches. Ignored for 'round' (always half the width). */
  rise: number;
}

/** Chief's Door Panels option [M p.588]. */
export type DoorPanels = 'auto' | 'single' | 'double';
/** Chief's Plan Display option: dashed wall-surface lines above the opening [M p.588]. */
export type TopEdge = 'auto' | 'show' | 'hide';
export type ShutterStyle = 'none' | 'louvered' | 'panel' | 'board';
export type TreatmentKind = 'none' | 'curtains' | 'curtains-valance' | 'blinds' | 'shade' | 'valance';

/** A lintel: a head molding that butts the side casing instead of mitering [M p.592]. */
export interface LintelSpec {
  interior: boolean;
  exterior: boolean;
  /** Face height of the lintel board. */
  width: number;
  /** How far it runs past the casing on each side. */
  extend: number;
}

export interface ShutterSpec {
  style: ShutterStyle;
  /** Width of each shutter; 0 = half the opening. */
  width: number;
}

/** Window treatments [M p.629]: curtains, blinds, shades and valances on the interior side. */
export interface TreatmentSpec {
  kind: TreatmentKind;
  color: string;
}

/** One door or window of a mulled unit, `x` inches from the unit's left (wall end a) edge. */
export type MullComponent = Omit<Opening, 'id' | 'wallId' | 'offset' | 'mulled' | 'mullL' | 'mullR'> & { x: number };

/** Chief's mulled unit: doors and windows joined into one unit with shared mullions [M p.609]. */
export interface MullSpec {
  components: MullComponent[];
}

declare module '../../core/model' {
  interface Opening {
    /** A mulled unit (Make Mulled Unit): the opening spans its components. */
    mulled?: MullSpec;
    /** Internal, on a mulled unit's components while drawn or built: a mullion on the -x / +x side. */
    mullL?: boolean;
    mullR?: boolean;
    /** Doors: interior or exterior door (which Door Defaults it follows); absent = by the rooms. */
    location?: 'interior' | 'exterior';
    /** Show the door or window open in plan (doors default on) and in 3D views (doors on, windows off). */
    showOpen2d?: boolean;
    showOpen3d?: boolean;
    /** Door panel (leaf) thickness. */
    thickness?: number;
    /** Gap between the bottom of the door panel and the floor. */
    undercut?: number;
    /** Single / double door regardless of width, or by width (Chief: >= 4' hinged and pocket, > 3' bifold). */
    doorPanels?: DoorPanels;
    /** Hinged doors: swing both directions (double-acting). */
    swingBoth?: boolean;
    /** Double doors: which leaves swing, and hinges at the centre instead of the jambs. */
    pairSwing?: PairSwing;
    swingFromCenter?: boolean;
    /** Glass drawn as an opaque solid colour (Chief's Opaque Glass). */
    opaqueGlass?: OpaqueGlass;
    topEdge?: TopEdge;
    /** Safety (schedules): tempered glass, fire door, egress window. */
    tempered?: boolean;
    fireDoor?: boolean;
    egress?: boolean;
    lintel?: LintelSpec;
    shutters?: ShutterSpec;
    treatment?: TreatmentSpec;
    /** Energy values (schedules). */
    uFactor?: number;
    shgc?: number;
    /** Windows: frame face width and sash stile/rail width. */
    frameWidth?: number;
    sashWidth?: number;
    /** Lites: columns and rows of a grid, muntin width, grid in the top sash only. */
    liteCols?: number;
    liteRows?: number;
    muntinWidth?: number;
    topSashOnly?: boolean;
    /** Hung windows: bottom sash height as a percent of the sash area. */
    bottomSash?: number;
    /** Arched top. The opening's height is to the top of the arch. */
    arch?: ArchSpec;
    /** Muntin (grille) pattern on glass. */
    lites?: LiteStyle;
    casing?: CasingSpec;
    sillTrim?: SillTrim;
    /** Chief's Swing Angle, degrees: doors in plan and (shown open) in 3D; casement, awning and hopper sashes. */
    openAngle?: number;
    /** Sliding, pocket, barn and bypass doors; hung and sliding windows: percent open. */
    openPct?: number;
    glass?: GlassKind;
    hardware?: HardwareFinish;
    /** Swap which side counts as the exterior (casing, sills, bay projection). */
    reverseSides?: boolean;
    /** Bay, box, bow and garden windows: how far the unit projects from the wall. */
    bayDepth?: number;
    /** Bow windows: number of units (2-12). */
    bowSections?: number;
    /** Bay and box windows: angle of the side sections to the wall (Chief: bay 45°, box 90°). */
    bayAngle?: number;
    /** Bay, box and bow windows: component window types of the middle and end sections. */
    bayCenter?: BayUnit;
    baySides?: BayUnit;
    /** Bay, box and bow windows: one label for the unit, a label per component, or none. */
    bayLabel?: BayLabel;
    /** Garage doors: glazed top section. */
    garageWindows?: boolean;
    /** Wall niches: recess depth. */
    nicheDepth?: number;
    /** Plan label text; empty/absent = the automatic size code (e.g. 3068). */
    labelText?: string;
  }
}

export const ARCH_OPTIONS: { value: ArchType; label: string }[] = [
  { value: 'none', label: 'None (square top)' },
  { value: 'round', label: 'Round top (half circle)' },
  { value: 'segment', label: 'Segment (eyebrow)' },
  { value: 'elliptical', label: 'Elliptical' },
  { value: 'gothic', label: 'Gothic (pointed)' },
  { value: 'tudor', label: 'Tudor' },
];

export const LITE_OPTIONS: { value: LiteStyle; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'colonial', label: 'Colonial grid' },
  { value: 'prairie', label: 'Prairie' },
  { value: 'craftsman', label: 'Craftsman' },
  { value: 'diamond', label: 'Diamond' },
];

export const CASING_OPTIONS: { value: CasingStyle; label: string }[] = [
  { value: 'none', label: 'None (drywall return)' },
  { value: 'flat', label: 'Flat' },
  { value: 'colonial', label: 'Colonial' },
  { value: 'craftsman', label: 'Craftsman (head cap)' },
  { value: 'brickmould', label: 'Brickmould' },
];

export const SILL_OPTIONS: { value: SillTrim; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'stool-apron', label: 'Stool and apron (interior)' },
  { value: 'exterior', label: 'Exterior sill' },
  { value: 'both', label: 'Stool, apron and exterior sill' },
];

export const DOOR_SILL_OPTIONS: { value: SillTrim; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'exterior', label: 'Threshold / exterior sill' },
];

export const GLASS_OPTIONS: { value: GlassKind; label: string }[] = [
  { value: 'clear', label: 'Clear' },
  { value: 'frosted', label: 'Frosted (obscure)' },
  { value: 'tinted', label: 'Tinted' },
];

export const HARDWARE_OPTIONS: { value: HardwareFinish; label: string }[] = [
  { value: 'nickel', label: 'Brushed nickel' },
  { value: 'chrome', label: 'Polished chrome' },
  { value: 'stainless', label: 'Stainless steel' },
  { value: 'black', label: 'Matte black' },
  { value: 'bronze', label: 'Oil-rubbed bronze' },
  { value: 'brass', label: 'Satin brass' },
  { value: 'galvanized', label: 'Galvanized' },
];

export const DOOR_PANEL_OPTIONS: { value: DoorPanels; label: string }[] = [
  { value: 'auto', label: 'Calculate From Width' },
  { value: 'single', label: 'Single Door Only' },
  { value: 'double', label: 'Double Door Only' },
];

export const TOP_EDGE_OPTIONS: { value: TopEdge; label: string }[] = [
  { value: 'auto', label: 'Automatic' },
  { value: 'show', label: 'Show Top Edge' },
  { value: 'hide', label: 'Hide Top Edge' },
];

export const SHUTTER_OPTIONS: { value: ShutterStyle; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'louvered', label: 'Louvered' },
  { value: 'panel', label: 'Raised Panel' },
  { value: 'board', label: 'Board and Batten' },
];

export const TREATMENT_OPTIONS: { value: TreatmentKind; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'curtains', label: 'Curtains' },
  { value: 'curtains-valance', label: 'Curtains with Valance' },
  { value: 'blinds', label: 'Blinds' },
  { value: 'shade', label: 'Roman Shade' },
  { value: 'valance', label: 'Valance Only' },
];

export const GLASS_MATERIAL: Record<GlassKind, string> = {
  clear: 'glass-clear',
  frosted: 'glass-frosted',
  tinted: 'glass-tinted',
};

export const HARDWARE_MATERIAL: Record<HardwareFinish, string> = {
  nickel: 'metal-brushed',
  chrome: 'metal-chrome',
  stainless: 'metal-stainless',
  black: 'metal-black',
  bronze: 'metal-bronze',
  brass: 'metal-brass',
  galvanized: 'metal-galvanized',
};

const oneOf = <T extends string>(v: unknown, list: { value: T }[]): v is T => typeof v === 'string' && list.some((x) => x.value === v);

/** Drop invalid option values (keeps saved files from older/newer versions loading cleanly). */
export function sanitizeOpening(o: Opening): void {
  if (o.arch !== undefined) {
    const a = o.arch as Partial<ArchSpec> | null;
    if (!a || !oneOf(a.type, ARCH_OPTIONS)) delete o.arch;
    else if (!Number.isFinite(a.rise) || (a.rise as number) < 0) o.arch = { type: a.type, rise: Math.max(0, Number(a.rise) || 0) };
  }
  if (o.lites !== undefined && !oneOf(o.lites, LITE_OPTIONS)) delete o.lites;
  if (o.sillTrim !== undefined && !oneOf(o.sillTrim, SILL_OPTIONS)) delete o.sillTrim;
  if (o.glass !== undefined && !oneOf(o.glass, GLASS_OPTIONS)) delete o.glass;
  if (o.hardware !== undefined && !oneOf(o.hardware, HARDWARE_OPTIONS)) delete o.hardware;
  if (o.casing !== undefined) {
    const c = o.casing as Partial<CasingSpec> | null;
    if (!c || typeof c !== 'object' || !oneOf(c.style, CASING_OPTIONS)) delete o.casing;
    else {
      const width = Number(c.width);
      o.casing = {
        style: c.style,
        width: Number.isFinite(width) ? Math.max(0.5, Math.min(16, width)) : 3.5,
        interior: c.interior !== false,
        exterior: c.exterior !== false,
      };
      if (oneOf(c.extStyle, CASING_OPTIONS)) o.casing.extStyle = c.extStyle;
      if (Number.isFinite(Number(c.extWidth)) && c.extWidth !== undefined) o.casing.extWidth = Math.max(0.5, Math.min(16, Number(c.extWidth)));
    }
  }
  const clampNum = (k: 'openAngle' | 'openPct' | 'bayDepth' | 'bowSections' | 'bayAngle' | 'nicheDepth', lo: number, hi: number): void => {
    const v = o[k];
    if (v === undefined) return;
    if (!Number.isFinite(v)) delete o[k];
    else o[k] = Math.max(lo, Math.min(hi, v));
  };
  clampNum('openAngle', 0, 180);
  clampNum('openPct', 0, 100);
  clampNum('bayDepth', 4, 48);
  clampNum('bowSections', 2, 12);
  clampNum('bayAngle', 15, 90);
  if (o.bayCenter !== undefined && !oneOf(o.bayCenter, BAY_UNIT_OPTIONS)) delete o.bayCenter;
  if (o.baySides !== undefined && !oneOf(o.baySides, BAY_UNIT_OPTIONS)) delete o.baySides;
  if (o.bayLabel !== undefined && !oneOf(o.bayLabel, BAY_LABEL_OPTIONS)) delete o.bayLabel;
  clampNum('nicheDepth', 1, 24);
  if (o.bowSections !== undefined) o.bowSections = Math.round(o.bowSections);
  if (o.labelText !== undefined && typeof o.labelText !== 'string') delete o.labelText;
  delete o.mullL;
  delete o.mullR;
  if (o.mulled !== undefined) {
    const m = o.mulled as Partial<MullSpec> | null;
    const ok = (c: unknown): c is MullComponent => {
      const x = c as Partial<MullComponent> | null;
      return !!x && typeof x.style === 'string' && (x.kind === 'door' || x.kind === 'window' || x.kind === 'opening') && [x.x, x.width, x.height, x.sill].every((v) => Number.isFinite(v));
    };
    const comps = Array.isArray(m?.components) ? m.components.filter(ok) : [];
    if (comps.length < 2) delete o.mulled;
    else {
      for (const c of comps) sanitizeOpening(c as unknown as Opening);
      o.mulled = { components: comps };
    }
  }
  if (o.pairSwing !== undefined && !oneOf(o.pairSwing, PAIR_SWING_OPTIONS)) delete o.pairSwing;
  if (o.opaqueGlass !== undefined && !oneOf(o.opaqueGlass, OPAQUE_GLASS_OPTIONS)) delete o.opaqueGlass;
  for (const k of ['garageWindows', 'reverseSides', 'showOpen2d', 'showOpen3d', 'swingBoth', 'swingFromCenter', 'tempered', 'fireDoor', 'egress', 'topSashOnly'] as const) {
    if (o[k] !== undefined && typeof o[k] !== 'boolean') delete o[k];
  }
  if (o.location !== undefined && o.location !== 'interior' && o.location !== 'exterior') delete o.location;
  sanitizeRough(o);
  if (o.doorPanels !== undefined && !oneOf(o.doorPanels, DOOR_PANEL_OPTIONS)) delete o.doorPanels;
  if (o.topEdge !== undefined && !oneOf(o.topEdge, TOP_EDGE_OPTIONS)) delete o.topEdge;
  const clampMore = (k: 'thickness' | 'undercut' | 'uFactor' | 'shgc' | 'frameWidth' | 'sashWidth' | 'liteCols' | 'liteRows' | 'muntinWidth' | 'bottomSash', lo: number, hi: number, int = false): void => {
    const v = o[k];
    if (v === undefined) return;
    if (typeof v !== 'number' || !Number.isFinite(v)) delete o[k];
    else o[k] = int ? Math.round(Math.max(lo, Math.min(hi, v))) : Math.max(lo, Math.min(hi, v));
  };
  clampMore('thickness', 0.25, 4);
  clampMore('undercut', 0, 12);
  clampMore('uFactor', 0, 2);
  clampMore('shgc', 0, 1);
  clampMore('frameWidth', 0.5, 6);
  clampMore('sashWidth', 0.5, 6);
  clampMore('liteCols', 1, 12, true);
  clampMore('liteRows', 1, 12, true);
  clampMore('muntinWidth', 0.25, 3);
  clampMore('bottomSash', 20, 80);
  if (o.lintel !== undefined) {
    const l = o.lintel as Partial<LintelSpec> | null;
    if (!l || typeof l !== 'object') delete o.lintel;
    else
      o.lintel = {
        interior: l.interior === true,
        exterior: l.exterior === true,
        width: Number.isFinite(Number(l.width)) ? Math.max(1, Math.min(16, Number(l.width))) : 5.5,
        extend: Number.isFinite(Number(l.extend)) ? Math.max(0, Math.min(6, Number(l.extend))) : 0.75,
      };
  }
  if (o.shutters !== undefined) {
    const sh = o.shutters as Partial<ShutterSpec> | null;
    if (!sh || typeof sh !== 'object' || !oneOf(sh.style, SHUTTER_OPTIONS)) delete o.shutters;
    else o.shutters = { style: sh.style, width: Number.isFinite(Number(sh.width)) ? Math.max(0, Math.min(48, Number(sh.width))) : 0 };
  }
  if (o.treatment !== undefined) {
    const t = o.treatment as Partial<TreatmentSpec> | null;
    if (!t || typeof t !== 'object' || !oneOf(t.kind, TREATMENT_OPTIONS)) delete o.treatment;
    else o.treatment = { kind: t.kind, color: typeof t.color === 'string' && /^#[0-9a-f]{6}$/i.test(t.color) ? t.color : '#e9e2d4' };
  }
}
