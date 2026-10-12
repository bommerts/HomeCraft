// Shapes used by the estimating feature: the richer takeoff line its own
// estimators produce, the per-code line information saved with the plan
// (plan.costs, Chief's object components), line items added by hand, saved
// Materials Lists and Reports, the Materials List Specification, and the
// plan-level estimating settings.

import type { EntityRef, EstimateLine, EstimateUnit } from '../../core/registry';

/**
 * A materials-list line with the extra facts the Materials List needs. Lines
 * from other features' estimators are plain EstimateLines; the collector
 * fills in `levelId` (and `roomId` for a room list) by running them on
 * filtered copies of the plan.
 */
export interface TakeoffLine extends EstimateLine {
  /** Floor the quantity is on (site work is on the site's floor). */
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
  /** The object's label in plan view (Label column). */
  planLabel?: string;
  /** Area behind the quantity in square inches (e.g. painted area), summed in Notes. */
  area?: number;
  /** Describes how `area` became the quantity, e.g. "@ 350 sf/gal × 2 coats". */
  detail?: string;
  /** Estimator id that produced the line. */
  source?: string;
  /** Sub Category column (the estimator's own category when it is not one of Chief's). */
  subcategory?: string;
  /** The category the estimator reported, before it was mapped onto Chief's. */
  sourceCategory?: string;
  /** A whole-plan quantity (site work, permits): never split between floors. */
  planWide?: boolean;
}

/**
 * A user's information for a code (or, for prices, a code prefix) in
 * plan.costs: what Chief keeps on an object's Components panel. Prices
 * apply to every line with the code; the text fields and Extra only to
 * the exact code.
 */
export interface CostEntry {
  /** Material price per unit, dollars. */
  unitCost?: number;
  /** Markup percent (15 = 15%). */
  markup?: number;
  /** Labor cost per unit, dollars. */
  labor?: number;
  /** Equipment cost per unit, dollars. */
  equipment?: number;
  /** Waste percent added as Extra (10 = 10%). */
  waste?: number;
  /** Extra quantity typed in the list (base units), replacing the waste. */
  extra?: number;
  /** Description of the code (Master List / price list). */
  description?: string;
  /** Description typed in the Materials List, shown instead of the calculated one. */
  descriptionEdit?: string;
  unit?: EstimateUnit;
  notes?: string;
  category?: string;
  subcategory?: string;
  label?: string;
  supplier?: string;
  manufacturer?: string;
  /** The Code column (SKU); the internal code stays the key. */
  sku?: string;
  size?: string;
}

/** Number fields of a CostEntry. */
export const COST_NUMBER_KEYS = ['unitCost', 'markup', 'labor', 'equipment', 'waste', 'extra'] as const;
/** Text fields of a CostEntry. */
export const COST_TEXT_KEYS = ['description', 'descriptionEdit', 'notes', 'category', 'subcategory', 'label', 'supplier', 'manufacturer', 'sku', 'size'] as const;

/** A line item typed into the Materials List (Add Row). Saved with the plan. */
export interface ManualRow {
  id: string;
  category: string;
  subcategory?: string;
  description: string;
  code?: string;
  /** Floor it belongs to (undefined: listed for all floors only). */
  levelId?: string;
  qty: number;
  extra?: number;
  unit: EstimateUnit;
  unitCost?: number;
  markup?: number;
  labor?: number;
  equipment?: number;
  label?: string;
  supplier?: string;
  manufacturer?: string;
  size?: string;
  notes?: string;
}

/** Columns of the Materials List (Chief's names) [M p.1377]. */
export type ColumnId =
  | 'category'
  | 'subcategory'
  | 'floor'
  | 'label'
  | 'supplier'
  | 'manufacturer'
  | 'code'
  | 'size'
  | 'item'
  | 'qty'
  | 'extra'
  | 'unit'
  | 'unitCost'
  | 'markup'
  | 'labor'
  | 'equipment'
  | 'total'
  | 'notes';

/** Settings of one Materials List (Chief's Materials List Specification dialog). */
export interface ListSpec {
  /** Categories suppressed from display (still exported). */
  hiddenCategories: string[];
  /** Column order with visibility. */
  columns: { id: ColumnId; visible: boolean }[];
  /** '' = Show All Suppliers, '\u0000none' = Show Only No Supplier, else a supplier name. */
  supplier: string;
  grid: { horizontal: boolean; vertical: boolean; solid: boolean };
  fontSize: 'small' | 'normal' | 'large';
}

export const NO_SUPPLIER = '\u0000none';

/** One row of a static Report (values as calculated when it was generated, then edited by hand). */
export interface ReportRow {
  id: string;
  category: string;
  subcategory?: string;
  floor: string;
  label?: string;
  supplier?: string;
  manufacturer?: string;
  code: string;
  size?: string;
  item: string;
  qty: number;
  extra: number;
  unit: EstimateUnit;
  unitCost: number;
  markup: number;
  labor: number;
  equipment: number;
  notes?: string;
}

/** A saved Live Materials List or a static Report (Materials List Management). */
export interface SavedList {
  id: string;
  name: string;
  kind: 'live' | 'report';
  /** What the list was calculated for (a live list keeps recalculating it). */
  scope: SavedScope;
  /** "All floors", "Kitchen (Floor 1)"... when it was saved. */
  scopeLabel: string;
  spec?: ListSpec;
  /** ISO date. */
  created: string;
  /** Report rows. */
  rows?: ReportRow[];
}

export type SavedScope =
  | { kind: 'all' }
  | { kind: 'level'; levelId: string }
  | { kind: 'selection'; refs: EntityRef[] }
  | { kind: 'room'; roomId: string };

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
    /** Line information by materials-list code or code prefix (prices, supplier, Extra...). */
    costs?: Record<string, CostEntry>;
    estimateSettings?: EstimateSettings;
    /** Line items added by hand to the Materials List. */
    materialsListRows?: ManualRow[];
    /** Saved Materials Lists and Reports (Materials List Management). */
    materialsLists?: SavedList[];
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
