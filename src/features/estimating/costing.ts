// Turns takeoff lines into priced Materials List rows: merging similar lines,
// waste (Extra), prices from the price list, Chief Architect's total formula,
// category grouping and order, sorting, search, and the display units
// (imperial, or metric when the user's units are metric). Pure, no DOM.

import type { EntityRef, EstimateUnit } from '../../core/registry';
import { lookupOverride, resolvePrice, type PriceSource } from './prices';
import type { CostEntry, EstimateSettings, TakeoffLine } from './types';

/**
 * Chief Architect's line total:
 * (Count + Extra) × Price × (1 + Markup%) + (Count + Extra) × Labor.
 */
export function lineTotal(qty: number, extra: number, unitCost: number, markupPct: number, labor: number): number {
  const n = qty + extra;
  return n * unitCost * (1 + markupPct / 100) + n * labor;
}

export interface Row {
  /** Stable key (category, code, item, unit and — unless summed — floor/room/label). */
  id: string;
  category: string;
  levelIds: (string | undefined)[];
  floor: string;
  item: string;
  code: string;
  unit: EstimateUnit;
  qty: number;
  extra: number;
  unitCost: number;
  /** Percent. */
  markup: number;
  labor: number;
  /** (qty + extra) × unitCost */
  material: number;
  markupAmount: number;
  laborAmount: number;
  total: number;
  notes: string;
  /** Notes typed by the user for this code (Price List / Notes cell). */
  userNotes?: string;
  refs: EntityRef[];
  source: PriceSource;
  /** The plan price entry that applies (exact code or prefix). */
  overrideKey?: string;
  /** Number of takeoff lines merged into the row. */
  count: number;
}

export interface RowOptions {
  /** Merge identical items across rooms and floors. */
  sumSimilar: boolean;
  costs?: Record<string, CostEntry>;
  settings: Required<EstimateSettings>;
  levelName(id: string | undefined): string;
  /** Sort position of a floor (bottom first). */
  levelOrder(id: string | undefined): number;
  formatArea(squareInches: number): string;
}

const finite = (n: unknown): n is number => typeof n === 'number' && Number.isFinite(n);

/** Round piece counts up (with a little tolerance for float noise). */
export function ceilCount(x: number): number {
  return x > 0 ? Math.ceil(x - 1e-6) : 0;
}

function list(labels: string[], max = 3): string {
  if (labels.length <= max) return labels.join(', ');
  return `${labels.slice(0, max).join(', ')} +${labels.length - max} more`;
}

function groupKey(l: TakeoffLine, sum: boolean): string {
  const base = [l.category, l.code, l.item, l.unit];
  if (!sum) base.push(l.levelId ?? '', l.roomId ?? '', l.label ?? '');
  return base.join('\u0001');
}

/** Merge takeoff lines into priced rows (unsorted). */
export function buildRows(lines: TakeoffLine[], opts: RowOptions): Row[] {
  const groups = new Map<string, TakeoffLine[]>();
  for (const l of lines) {
    if (!finite(l.qty)) continue;
    const k = groupKey(l, opts.sumSimilar);
    const g = groups.get(k);
    if (g) g.push(l);
    else groups.set(k, [l]);
  }
  const rows: Row[] = [];
  for (const [id, g] of groups) {
    const first = g[0];
    const price = resolvePrice(
      { code: first.code, unit: first.unit, item: first.item, unitCost: g.find((l) => finite(l.unitCost))?.unitCost, labor: g.find((l) => finite(l.labor))?.labor },
      opts.costs,
      opts.settings.markup,
    );
    const override = lookupOverride(opts.costs, first.code)?.entry;
    const userWaste = finite(override?.waste) ? override!.waste! : undefined;
    let qty = 0;
    let extra = 0;
    for (const l of g) {
      qty += l.qty;
      if (userWaste !== undefined) extra += (l.qty * userWaste) / 100;
      else if (finite(l.extra)) extra += l.extra;
      else if (finite(price.waste)) extra += (l.qty * price.waste) / 100;
    }
    if (first.unit === 'ea') {
      qty = ceilCount(qty);
      extra = ceilCount(extra);
    }
    if (!(qty > 1e-9) && !(extra > 1e-9)) continue;
    const levelIds = [...new Set(g.map((l) => l.levelId))].sort((a, b) => opts.levelOrder(a) - opts.levelOrder(b));
    const floor = levelIds.length <= 2 ? levelIds.map((x) => opts.levelName(x)).join(', ') : `${levelIds.length} floors`;
    const material = (qty + extra) * price.unitCost;
    const markupAmount = (material * price.markup) / 100;
    const laborAmount = (qty + extra) * price.labor;
    const refs: EntityRef[] = [];
    const seen = new Set<string>();
    for (const l of g)
      for (const r of l.refs ?? []) {
        const k = `${r.type}:${r.id}`;
        if (!seen.has(k)) {
          seen.add(k);
          refs.push(r);
        }
      }
    rows.push({
      id,
      category: first.category,
      levelIds,
      floor,
      item: first.item,
      code: first.code,
      unit: first.unit,
      qty,
      extra,
      unitCost: price.unitCost,
      markup: price.markup,
      labor: price.labor,
      material,
      markupAmount,
      laborAmount,
      total: lineTotal(qty, extra, price.unitCost, price.markup, price.labor),
      notes: autoNotes(g, opts),
      userNotes: override?.notes || undefined,
      refs,
      source: price.source,
      overrideKey: price.overrideKey,
      count: g.length,
    });
  }
  return rows;
}

/** Notes for merged lines: the rooms/objects involved and the area behind area-based quantities. */
export function autoNotes(g: TakeoffLine[], opts: Pick<RowOptions, 'formatArea'>): string {
  const labels = [...new Set(g.map((l) => l.label).filter((x): x is string => !!x))];
  const parts: string[] = [];
  if (labels.length) parts.push(list(labels));
  const detail = g[0].detail;
  if (detail && g.every((l) => finite(l.area) && l.detail === detail)) {
    parts.push(`${opts.formatArea(g.reduce((s, l) => s + (l.area ?? 0), 0))} ${detail}`);
  }
  if (!labels.length) {
    const notes = [...new Set(g.map((l) => l.notes).filter((x): x is string => !!x))];
    if (notes.length) parts.push(list(notes, 2));
  }
  return parts.join(' — ');
}

// ---------------------------------------------------------------------------
// Categories

/** Construction order of the usual categories; others sort alphabetically before General/Other. */
const CATEGORY_ORDER = [
  'site work',
  'excavation',
  'foundation',
  'concrete',
  'masonry',
  'framing',
  'subfloor',
  'sheathing',
  'structure',
  'roofing',
  'siding',
  'exterior trim',
  'windows',
  'doors',
  'insulation',
  'drywall',
  'wallboard',
  'ceilings',
  'interior trim',
  'moldings',
  'trim',
  'stairs',
  'cabinets',
  'countertops',
  'flooring',
  'paint',
  'electrical',
  'lighting',
  'plumbing',
  'plumbing fixtures',
  'fixtures',
  'mechanical',
  'hvac',
  'appliances',
  'fireplaces',
  'hardware',
  'decks',
  'railings',
  'landscaping',
  'outdoor',
  'furniture',
  'decor',
];
const LAST = ['general', 'other', 'miscellaneous'];

export function categoryRank(category: string): number {
  const c = category.trim().toLowerCase();
  const i = CATEGORY_ORDER.indexOf(c);
  if (i >= 0) return i;
  const j = LAST.indexOf(c);
  if (j >= 0) return 1000 + j;
  return 500;
}

export function compareCategories(a: string, b: string): number {
  return categoryRank(a) - categoryRank(b) || a.localeCompare(b);
}

// ---------------------------------------------------------------------------
// Sorting, search, grouping, totals

export type SortKey = 'category' | 'floor' | 'item' | 'code' | 'qty' | 'extra' | 'unit' | 'unitCost' | 'markup' | 'labor' | 'total' | 'notes';

export interface SortSpec {
  key: SortKey;
  dir: 1 | -1;
}

/** Default order: category, then item, then floor. */
export function defaultOrder(a: Row, b: Row, levelOrder: (id: string | undefined) => number): number {
  return (
    compareCategories(a.category, b.category) ||
    a.item.localeCompare(b.item) ||
    levelOrder(a.levelIds[0]) - levelOrder(b.levelIds[0]) ||
    a.notes.localeCompare(b.notes)
  );
}

export function sortRows(rows: Row[], sort: SortSpec | null, levelOrder: (id: string | undefined) => number): Row[] {
  const out = [...rows];
  out.sort((a, b) => {
    if (sort) {
      let c = 0;
      const k = sort.key;
      if (k === 'category') c = compareCategories(a.category, b.category);
      else if (k === 'floor') c = levelOrder(a.levelIds[0]) - levelOrder(b.levelIds[0]) || a.floor.localeCompare(b.floor);
      else if (k === 'notes') c = (a.userNotes ?? a.notes).localeCompare(b.userNotes ?? b.notes);
      else if (k === 'item' || k === 'code' || k === 'unit') c = a[k].localeCompare(b[k]);
      else c = a[k] - b[k];
      if (c) return c * sort.dir;
    }
    return defaultOrder(a, b, levelOrder);
  });
  return out;
}

/** Rows containing every word of the query (in category, floor, item, code, unit or notes). */
export function searchRows(rows: Row[], query: string): Row[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return rows;
  return rows.filter((r) => {
    const hay = `${r.category} ${r.floor} ${r.item} ${r.code} ${r.unit} ${r.notes} ${r.userNotes ?? ''}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

export interface Group {
  category: string;
  rows: Row[];
  material: number;
  markup: number;
  labor: number;
  total: number;
}

/** Group sorted rows by category (groups in category order unless sorting by category descending). */
export function groupRows(rows: Row[], sort: SortSpec | null): Group[] {
  const map = new Map<string, Group>();
  for (const r of rows) {
    let g = map.get(r.category);
    if (!g) map.set(r.category, (g = { category: r.category, rows: [], material: 0, markup: 0, labor: 0, total: 0 }));
    g.rows.push(r);
    g.material += r.material;
    g.markup += r.markupAmount;
    g.labor += r.laborAmount;
    g.total += r.total;
  }
  const groups = [...map.values()];
  groups.sort((a, b) => compareCategories(a.category, b.category) * (sort?.key === 'category' ? sort.dir : 1));
  return groups;
}

export interface Summary {
  material: number;
  markup: number;
  labor: number;
  /** Material + markup + labor. */
  subtotal: number;
  /** Sales tax on materials. */
  tax: number;
  total: number;
  rows: number;
}

export function summarize(rows: Row[], taxRate: number): Summary {
  let material = 0;
  let markup = 0;
  let labor = 0;
  let subtotal = 0;
  for (const r of rows) {
    material += r.material;
    markup += r.markupAmount;
    labor += r.laborAmount;
    subtotal += r.total;
  }
  const tax = (material * taxRate) / 100;
  return { material, markup, labor, subtotal, tax, total: subtotal + tax, rows: rows.length };
}

// ---------------------------------------------------------------------------
// Display units and formatting

interface UnitInfo {
  label: string;
  /** Display quantity per base (imperial) unit. */
  factor: number;
}

const METRIC: Partial<Record<EstimateUnit, UnitInfo>> = {
  lf: { label: 'm', factor: 0.3048 },
  sf: { label: 'm²', factor: 0.09290304 },
  sy: { label: 'm²', factor: 0.83612736 },
  cy: { label: 'm³', factor: 0.764554858 },
  gal: { label: 'L', factor: 3.785411784 },
  lb: { label: 'kg', factor: 0.45359237 },
};

/** How a unit is shown: its label and the factor from the stored (imperial) quantity. */
export function displayUnit(unit: EstimateUnit, metric: boolean): UnitInfo {
  return (metric && METRIC[unit]) || { label: unit, factor: 1 };
}

/** Quantity as displayed: whole pieces for counts, otherwise up to two decimals. */
export function formatQty(n: number, unit: EstimateUnit): string {
  if (unit === 'ea') return Math.round(n).toLocaleString('en-US');
  const digits = Math.abs(n) >= 100 ? 0 : Math.abs(n) >= 10 ? 1 : 2;
  return n.toLocaleString('en-US', { maximumFractionDigits: digits, minimumFractionDigits: 0 });
}

export function formatMoney(n: number, cents = true): string {
  return (Object.is(n, -0) ? 0 : n).toLocaleString('en-US', {
    style: 'currency',
    currency: 'USD',
    minimumFractionDigits: cents ? 2 : 0,
    maximumFractionDigits: cents ? 2 : 0,
  });
}

/** Parse "$1,234.50", "1234.5", "15%" -> number (null if not a number). */
export function parseNumber(text: string): number | null {
  const t = text.replace(/[$,%\s]/g, '');
  if (t === '') return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}
