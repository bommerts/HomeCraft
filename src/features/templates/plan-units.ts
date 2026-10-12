// Units of measurement per plan (Chief Architect [M p.48, p.138, p.489]):
//
// - Every plan is a U.S. Units or a Metric plan (PlanData.units). It is set
//   by the template the plan was created from and never changes afterwards;
//   it picks the defaults (wall types, sizes) the plan starts with.
// - How lengths are shown is a plan setting too (Default Settings >
//   Dimension > Primary Format): units and accuracy (smallest fraction for
//   feet and inches, decimal places for metric). Undoable and saved.
// - Preferences > New Plans only chooses the system (and its template) for
//   new plans.
//
// The display of the open plan is applied to core/units.ts through the
// 'units' / 'fraction' preferences, which mirror the open plan.
// Pure helpers here; the wiring lives in index.ts.

import type { PlanData } from '../../core/model';
import type { UnitSystem } from '../../core/units';

export type PlanUnits = 'imperial' | 'metric';

/** How a plan shows lengths (Dimension Defaults > Primary Format). */
export interface UnitDisplay {
  units: UnitSystem;
  /** Feet and inches: smallest fraction (2, 4, 8, 16, 32). */
  fraction: number;
  /** Metric: decimal places; null = the unit's usual precision (mm 0, cm 1, m 3). */
  decimals: number | null;
}

declare module '../../core/model' {
  interface PlanData {
    /** U.S. Units or Metric: set from the template when the plan is created; fixed afterwards. */
    units?: PlanUnits;
  }
  interface PlanSettings {
    /** How lengths are shown in this plan (Default Settings > Dimension > Primary Format). */
    unitDisplay?: UnitDisplay;
  }
}

const UNIT_SYSTEMS: UnitSystem[] = ['ft-in', 'in', 'mm', 'cm', 'm'];
const FRACTIONS = [2, 4, 8, 16, 32];

export const isMetricUnit = (u: unknown): boolean => u === 'mm' || u === 'cm' || u === 'm';

/** A plan system's usual display: feet and inches to 1/8", or millimetres. */
export function defaultDisplay(units: PlanUnits): UnitDisplay {
  return units === 'metric' ? { units: 'mm', fraction: 8, decimals: null } : { units: 'ft-in', fraction: 8, decimals: null };
}

/** A valid display (bad or missing values take the system's defaults). */
export function normalizeDisplay(raw: unknown, units: PlanUnits): UnitDisplay {
  const def = defaultDisplay(units);
  const r = (raw && typeof raw === 'object' ? raw : {}) as Partial<UnitDisplay>;
  const u = UNIT_SYSTEMS.includes(r.units as UnitSystem) ? (r.units as UnitSystem) : def.units;
  const fraction = FRACTIONS.includes(Number(r.fraction)) ? Number(r.fraction) : def.fraction;
  const dec = r.decimals === null || r.decimals === undefined ? null : Number(r.decimals);
  const decimals = dec === null || !Number.isFinite(dec) ? null : Math.max(0, Math.min(4, Math.round(dec)));
  return { units: u, fraction, decimals };
}

/**
 * The system of a plan saved before plans had one: from its display units if
 * it has them, else `fallback` (the New Plans preference).
 */
export function inferUnits(d: Pick<PlanData, 'units' | 'settings'>, fallback: PlanUnits): PlanUnits {
  if (d.units === 'imperial' || d.units === 'metric') return d.units;
  const shown = d.settings?.unitDisplay?.units;
  if (shown) return isMetricUnit(shown) ? 'metric' : 'imperial';
  return fallback;
}

/**
 * Give a plan its units and display (run on load). A plan without a display
 * keeps `legacy` (the units the program showed before) when it is of the
 * same system.
 */
export function migrateUnits(d: PlanData, fallback: PlanUnits, legacy?: Partial<UnitDisplay>): void {
  d.units = inferUnits(d, fallback);
  const s = d.settings;
  if (!s.unitDisplay && legacy && isMetricUnit(legacy.units) === (d.units === 'metric')) s.unitDisplay = normalizeDisplay(legacy, d.units);
  else s.unitDisplay = normalizeDisplay(s.unitDisplay, d.units);
}

export function planUnitsOf(d: Pick<PlanData, 'units'>): PlanUnits {
  return d.units === 'metric' ? 'metric' : 'imperial';
}

export const PLAN_UNITS_LABEL: Record<PlanUnits, string> = { imperial: 'U.S. Units', metric: 'Metric Units' };

export const UNIT_OPTIONS: { value: UnitSystem; label: string }[] = [
  { value: 'ft-in', label: 'Feet and Fractional Inches (12\' 6 1/2")' },
  { value: 'in', label: 'Fractional Inches (150 1/2")' },
  { value: 'mm', label: 'Millimeters (3823 mm)' },
  { value: 'cm', label: 'Centimeters (382.3 cm)' },
  { value: 'm', label: 'Meters (3.823 m)' },
];

export const FRACTION_OPTIONS = FRACTIONS.map((n) => ({ value: String(n), label: `1/${n}"` }));

/** Usual decimal places of a metric unit. */
export const unitDecimals = (u: UnitSystem): number => (u === 'cm' ? 1 : u === 'm' ? 3 : 0);
