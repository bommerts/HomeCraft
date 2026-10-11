// Shapes used by the estimating feature: the richer takeoff line its own
// estimators produce, the per-code price overrides saved with the plan
// (plan.costs) and the plan-level estimating settings.

import type { EntityRef, EstimateLine, EstimateUnit } from '../../core/registry';

/**
 * A materials-list line with the extra facts the Materials List needs. Lines
 * from other features' estimators are plain EstimateLines; the collector
 * fills in `levelId` (and `roomId` for a room list) by running them on
 * filtered copies of the plan.
 */
export interface TakeoffLine extends EstimateLine {
  /** Floor the quantity is on (undefined = not on one floor, e.g. site work). */
  levelId?: string;
  /** Room the quantity belongs to (flooring, wall faces facing it, objects in it). */
  roomId?: string;
  /** Entities the quantity comes from ("Calculate Materials From Selection"). */
  refs?: EntityRef[];
  /** Extra quantity (waste) in the same unit. */
  extra?: number;
  /** Default labor cost per unit. */
  labor?: number;
  /** Room or object name, listed in Notes. */
  label?: string;
  /** Area behind the quantity in square inches (e.g. painted area), summed in Notes. */
  area?: number;
  /** Describes how `area` became the quantity, e.g. "@ 350 sf/gal × 2 coats". */
  detail?: string;
  /** Estimator id that produced the line. */
  source?: string;
}

/** A user's price for a code (or a code prefix) in plan.costs. */
export interface CostEntry {
  /** Material price per unit, dollars. */
  unitCost?: number;
  /** Markup percent (15 = 15%). */
  markup?: number;
  /** Labor cost per unit, dollars. */
  labor?: number;
  /** Waste percent added as Extra (10 = 10%). */
  waste?: number;
  description?: string;
  unit?: EstimateUnit;
  notes?: string;
}

/** Plan-level estimating settings (Default Settings > Estimating). */
export interface EstimateSettings {
  /** Markup percent for lines without their own. */
  markup?: number;
  /** Sales tax percent on materials. */
  taxRate?: number;
  /** Flooring waste percent. */
  flooringWaste?: number;
  /** Paint coverage, square feet per gallon per coat. */
  paintCoverage?: number;
  /** Coats of finish paint. */
  paintCoats?: number;
  /** Prime new drywall (walls and ceilings) before painting. */
  primer?: boolean;
}

declare module '../../core/model' {
  interface PlanData {
    /** Prices by materials-list code or code prefix (Price List). */
    costs?: Record<string, CostEntry>;
    estimateSettings?: EstimateSettings;
  }
}

export const DEFAULT_SETTINGS: Required<EstimateSettings> = {
  markup: 0,
  taxRate: 0,
  flooringWaste: 10,
  paintCoverage: 350,
  paintCoats: 2,
  primer: true,
};

/** Square feet per gallon for one coat of drywall primer. */
export const PRIMER_COVERAGE = 300;

/** Settings with defaults filled in (invalid numbers fall back to the default). */
export function settingsOf(s: EstimateSettings | undefined): Required<EstimateSettings> {
  const num = (v: unknown, def: number, min: number, max: number): number =>
    typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max ? v : def;
  return {
    markup: num(s?.markup, DEFAULT_SETTINGS.markup, -100, 1000),
    taxRate: num(s?.taxRate, DEFAULT_SETTINGS.taxRate, 0, 100),
    flooringWaste: num(s?.flooringWaste, DEFAULT_SETTINGS.flooringWaste, 0, 100),
    paintCoverage: num(s?.paintCoverage, DEFAULT_SETTINGS.paintCoverage, 50, 2000),
    paintCoats: num(s?.paintCoats, DEFAULT_SETTINGS.paintCoats, 1, 6),
    primer: typeof s?.primer === 'boolean' ? s.primer : DEFAULT_SETTINGS.primer,
  };
}

export const ESTIMATE_UNITS: EstimateUnit[] = ['ea', 'lf', 'sf', 'sy', 'cy', 'bf', 'sq', 'gal', 'lb', 'hr'];
