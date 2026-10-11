// Data added to openings by the door & window library (module augmentation;
// every field is optional and falls back to the style's default), plus the
// option lists shown in the properties panel.

import type { Opening } from '../../core/model';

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

declare module '../../core/model' {
  interface Opening {
    /** Arched top. The opening's height is to the top of the arch. */
    arch?: ArchSpec;
    /** Muntin (grille) pattern on glass. */
    lites?: LiteStyle;
    casing?: CasingSpec;
    sillTrim?: SillTrim;
    /** Doors: how far the leaf is open in 3D (and drawn in plan), degrees. */
    openAngle?: number;
    /** Sliding, pocket, barn and bypass doors: percent open in 3D. */
    openPct?: number;
    glass?: GlassKind;
    hardware?: HardwareFinish;
    /** Swap which side counts as the exterior (casing, sills, bay projection). */
    reverseSides?: boolean;
    /** Bay, box, bow and garden windows: how far the unit projects from the wall. */
    bayDepth?: number;
    /** Bow windows: number of units (2-12). */
    bowSections?: number;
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
  const clampNum = (k: 'openAngle' | 'openPct' | 'bayDepth' | 'bowSections' | 'nicheDepth', lo: number, hi: number): void => {
    const v = o[k];
    if (v === undefined) return;
    if (!Number.isFinite(v)) delete o[k];
    else o[k] = Math.max(lo, Math.min(hi, v));
  };
  clampNum('openAngle', 0, 180);
  clampNum('openPct', 0, 100);
  clampNum('bayDepth', 4, 48);
  clampNum('bowSections', 2, 12);
  clampNum('nicheDepth', 1, 24);
  if (o.bowSections !== undefined) o.bowSections = Math.round(o.bowSections);
  if (o.labelText !== undefined && typeof o.labelText !== 'string') delete o.labelText;
  if (o.garageWindows !== undefined && typeof o.garageWindows !== 'boolean') delete o.garageWindows;
  if (o.reverseSides !== undefined && typeof o.reverseSides !== 'boolean') delete o.reverseSides;
}
