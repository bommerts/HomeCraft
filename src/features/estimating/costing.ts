// Turns takeoff lines into priced Materials List rows: merging similar lines,
// waste (Extra), the user's line information (plan.costs, Chief's object
// components) over the Master List over item defaults over the built-in
// price list, Chief Architect's total formula, category grouping and order,
// sorting, search, line items typed by hand and Report rows, and the
// display units (imperial, or metric when the user's units are metric).
// Pure, no DOM.

import type { EntityRef, EstimateUnit } from '../../core/registry';
import { categoryRank as baseCategoryRank } from './categories';
import { lookupOverride, resolvePrice, type PriceSource } from './prices';
import type { ColumnId, CostEntry, EstimateSettings, ManualRow, ReportRow, TakeoffLine } from './types';

/**
 * Chief Architect's line total [M p.1380]:
 * (Count + Extra) × Price × (1 + Markup%) + (Count + Extra) × Labor + (Count + Extra) × Equipment.
 */
export function lineTotal(qty: number, extra: number, unitCost: number, markupPct: number, labor: number, equipment = 0): number {
  const n = qty + extra;
  return n * unitCost * (1 + markupPct / 100) + n * labor + n * equipment;
}

export type RowKind = 'live' | 'manual' | 'report';

export interface Row {
  /** Stable key (category, code, item, unit and — unless summed — floor/room/label); manual:<id>, report:<id>. */
  id: string;
  kind: RowKind;
  category: string;
  /** The calculated category and description (before the user's edits). */
  calcCategory: string;
  calcItem: string;
  subcategory: string;
  levelIds: (string | undefined)[];
  floor: string;
  label: string;
  supplier: string;
  manufacturer: string;
  /** The line's code: the key its prices and information are saved under. */
  code: string;
  /** The Code column (the user's SKU, else the code). */
  sku: string;
  size: string;
  /** Description. */
  item: string;
  unit: EstimateUnit;
  qty: number;
  extra: number;
  unitCost: number;
  /** Percent. */
  markup: number;
  labor: number;
  equipment: number;
  /** (qty + extra) × unitCost */
  material: number;
  markupAmount: number;
  laborAmount: number;
  equipmentAmount: number;
  total: number;
  notes: string;
  /** Comment typed by the user for this code. */
  userNotes?: string;
  refs: EntityRef[];
  source: PriceSource;
  /** The plan entry that prices the row (exact code or prefix). */
  overrideKey?: string;
  /** The Master List entry that prices the row (exact code or prefix). */
  masterKey?: string;
  /** Number of takeoff lines merged into the row. */
  count: number;
  /** Cells holding a value the user typed (drawn in the "own value" colour). */
  own: Partial<Record<ColumnId, boolean>>;
}

export interface RowOptions {
  /** Merge identical items across rooms and floors. */
  sumSimilar: boolean;
  costs?: Record<string, CostEntry>;
  /** The Master List shared by every plan. */
  master?: Record<string, CostEntry>;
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

function floorLabel(levelIds: (string | undefined)[], opts: Pick<RowOptions, 'levelName'>): string {
  return levelIds.length <= 2 ? levelIds.map((x) => opts.levelName(x)).join(', ') : `${levelIds.length} floors`;
}

/** Fill in the money columns from the quantities and prices. */
export function priced<T extends Omit<Row, 'material' | 'markupAmount' | 'laborAmount' | 'equipmentAmount' | 'total'>>(r: T): T & Pick<Row, 'material' | 'markupAmount' | 'laborAmount' | 'equipmentAmount' | 'total'> {
  const n = r.qty + r.extra;
  const material = n * r.unitCost;
  return {
    ...r,
    material,
    markupAmount: (material * r.markup) / 100,
    laborAmount: n * r.labor,
    equipmentAmount: n * r.equipment,
    total: lineTotal(r.qty, r.extra, r.unitCost, r.markup, r.labor, r.equipment),
  };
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
      opts.master,
    );
    const exact = opts.costs?.[first.code];
    const masterExact = opts.master?.[first.code];
    const override = lookupOverride(opts.costs, first.code)?.entry;
    const masterOverride = lookupOverride(opts.master, first.code)?.entry;
    const userWaste = finite(override?.waste) ? override!.waste! : finite(masterOverride?.waste) ? masterOverride!.waste! : undefined;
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
    const planLabels = [...new Set(g.map((l) => l.planLabel).filter((x): x is string => !!x))];
    const textOf = (k: 'supplier' | 'manufacturer' | 'sku' | 'size'): string => exact?.[k] ?? masterExact?.[k] ?? '';
    const own: Row['own'] = {};
    if (price.source === 'plan') own.unitCost = true;
    if (finite(override?.markup)) own.markup = true;
    if (finite(override?.labor)) own.labor = true;
    if (finite(override?.equipment)) own.equipment = true;
    for (const [col, key] of [
      ['category', 'category'],
      ['subcategory', 'subcategory'],
      ['label', 'label'],
      ['supplier', 'supplier'],
      ['manufacturer', 'manufacturer'],
      ['code', 'sku'],
      ['size', 'size'],
      ['item', 'descriptionEdit'],
      ['notes', 'notes'],
    ] as [ColumnId, keyof CostEntry][]) {
      if (exact?.[key] !== undefined) own[col] = true;
    }
    rows.push(
      priced({
        id,
        kind: 'live',
        category: exact?.category ?? first.category,
        calcCategory: first.category,
        calcItem: first.item,
        subcategory: exact?.subcategory ?? first.subcategory ?? '',
        levelIds,
        floor: floorLabel(levelIds, opts),
        label: exact?.label ?? list(planLabels, 2),
        supplier: textOf('supplier'),
        manufacturer: textOf('manufacturer'),
        code: first.code,
        sku: textOf('sku') || first.code,
        size: textOf('size'),
        item: exact?.descriptionEdit ?? first.item,
        unit: first.unit,
        qty,
        extra,
        unitCost: price.unitCost,
        markup: price.markup,
        labor: price.labor,
        equipment: price.equipment,
        notes: autoNotes(g, opts),
        userNotes: exact?.notes ?? masterExact?.notes ?? undefined,
        refs,
        source: price.source,
        overrideKey: price.overrideKey,
        masterKey: price.masterKey,
        count: g.length,
        own,
      }),
    );
  }
  // Extra typed for a code replaces the waste; split between the code's rows by quantity.
  const byCode = new Map<string, Row[]>();
  for (const r of rows) {
    const e = opts.costs?.[r.code];
    if (!finite(e?.extra)) continue;
    const list = byCode.get(r.code);
    if (list) list.push(r);
    else byCode.set(r.code, [r]);
  }
  for (const [code, list] of byCode) {
    const typed = opts.costs![code].extra!;
    const total = list.reduce((s, r) => s + r.qty, 0);
    list.forEach((r, i) => {
      const share = total > 0 ? (typed * r.qty) / total : i === 0 ? typed : 0;
      Object.assign(r, priced({ ...r, extra: r.unit === 'ea' ? Math.max(0, Math.round(share)) : Math.max(0, share), own: { ...r.own, extra: true } }));
    });
  }
  return rows;
}

/** A line item typed by hand as a row. */
export function manualRowToRow(m: ManualRow, opts: Pick<RowOptions, 'levelName' | 'settings'>): Row {
  const levelIds = [m.levelId];
  return priced({
    id: `manual:${m.id}`,
    kind: 'manual',
    category: m.category,
    calcCategory: m.category,
    calcItem: m.description,
    subcategory: m.subcategory ?? '',
    levelIds,
    floor: m.levelId ? opts.levelName(m.levelId) : '',
    label: m.label ?? '',
    supplier: m.supplier ?? '',
    manufacturer: m.manufacturer ?? '',
    code: m.code ?? '',
    sku: m.code ?? '',
    size: m.size ?? '',
    item: m.description,
    unit: m.unit,
    qty: finite(m.qty) ? m.qty : 0,
    extra: finite(m.extra) ? m.extra : 0,
    unitCost: m.unitCost ?? 0,
    markup: m.markup ?? opts.settings.markup,
    labor: m.labor ?? 0,
    equipment: m.equipment ?? 0,
    notes: '',
    userNotes: m.notes,
    refs: [],
    source: finite(m.unitCost) ? 'plan' : 'none',
    count: 1,
    own: { category: true, subcategory: true, label: true, supplier: true, manufacturer: true, code: true, size: true, item: true, qty: true, extra: true, unitCost: true, markup: finite(m.markup), labor: true, equipment: true, notes: true },
  });
}

/** A static Report row as a row. */
export function reportRowToRow(r: ReportRow): Row {
  return priced({
    id: `report:${r.id}`,
    kind: 'report',
    category: r.category,
    calcCategory: r.category,
    calcItem: r.item,
    subcategory: r.subcategory ?? '',
    levelIds: [],
    floor: r.floor,
    label: r.label ?? '',
    supplier: r.supplier ?? '',
    manufacturer: r.manufacturer ?? '',
    code: r.code,
    sku: r.code,
    size: r.size ?? '',
    item: r.item,
    unit: r.unit,
    qty: r.qty,
    extra: r.extra,
    unitCost: r.unitCost,
    markup: r.markup,
    labor: r.labor,
    equipment: r.equipment,
    notes: '',
    userNotes: r.notes,
    refs: [],
    source: 'plan',
    count: 1,
    own: {},
  });
}

/** The values of a row frozen for a Report. */
export function rowToReportRow(r: Row, id: string): ReportRow {
  const out: ReportRow = {
    id,
    category: r.category,
    floor: r.floor,
    code: r.sku || r.code,
    item: r.item,
    qty: r.qty,
    extra: r.extra,
    unit: r.unit,
    unitCost: r.unitCost,
    markup: r.markup,
    labor: r.labor,
    equipment: r.equipment,
  };
  if (r.subcategory) out.subcategory = r.subcategory;
  if (r.label) out.label = r.label;
  if (r.supplier) out.supplier = r.supplier;
  if (r.manufacturer) out.manufacturer = r.manufacturer;
  if (r.size) out.size = r.size;
  const notes = r.userNotes ?? r.notes;
  if (notes) out.notes = notes;
  return out;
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

/** Chief's category order; anything else after them, General last. */
export function categoryRank(category: string): number {
  return baseCategoryRank(category);
}

export function compareCategories(a: string, b: string): number {
  return categoryRank(a) - categoryRank(b) || a.localeCompare(b);
}

// ---------------------------------------------------------------------------
// Sorting, search, grouping, totals

export type SortKey = ColumnId;

export interface SortSpec {
  key: SortKey;
  dir: 1 | -1;
}

/** Default order: category, then description, then floor. */
export function defaultOrder(a: Row, b: Row, levelOrder: (id: string | undefined) => number): number {
  return (
    compareCategories(a.category, b.category) ||
    Number(a.kind === 'manual') - Number(b.kind === 'manual') ||
    a.item.localeCompare(b.item) ||
    levelOrder(a.levelIds[0]) - levelOrder(b.levelIds[0]) ||
    a.notes.localeCompare(b.notes)
  );
}

const TEXT_SORT: Partial<Record<SortKey, (r: Row) => string>> = {
  subcategory: (r) => r.subcategory,
  label: (r) => r.label,
  supplier: (r) => r.supplier,
  manufacturer: (r) => r.manufacturer,
  code: (r) => r.sku,
  size: (r) => r.size,
  item: (r) => r.item,
  unit: (r) => r.unit,
  notes: (r) => r.userNotes ?? r.notes,
};

export function sortRows(rows: Row[], sort: SortSpec | null, levelOrder: (id: string | undefined) => number): Row[] {
  const out = [...rows];
  out.sort((a, b) => {
    if (sort) {
      let c = 0;
      const k = sort.key;
      const text = TEXT_SORT[k];
      if (k === 'category') c = compareCategories(a.category, b.category);
      else if (k === 'floor') c = levelOrder(a.levelIds[0]) - levelOrder(b.levelIds[0]) || a.floor.localeCompare(b.floor);
      else if (text) c = text(a).localeCompare(text(b));
      else c = (a[k as 'qty'] as number) - (b[k as 'qty'] as number);
      if (c) return c * sort.dir;
    }
    return defaultOrder(a, b, levelOrder);
  });
  return out;
}

/** Rows containing every word of the query (in any text column). */
export function searchRows(rows: Row[], query: string): Row[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return rows;
  return rows.filter((r) => {
    const hay = `${r.category} ${r.subcategory} ${r.floor} ${r.label} ${r.supplier} ${r.manufacturer} ${r.item} ${r.code} ${r.sku} ${r.size} ${r.unit} ${r.notes} ${r.userNotes ?? ''}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

export interface Group {
  category: string;
  rows: Row[];
  material: number;
  markup: number;
  labor: number;
  equipment: number;
  total: number;
}

/** Group sorted rows by category (groups in category order unless sorting by category descending). */
export function groupRows(rows: Row[], sort: SortSpec | null): Group[] {
  const map = new Map<string, Group>();
  for (const r of rows) {
    let g = map.get(r.category);
    if (!g) map.set(r.category, (g = { category: r.category, rows: [], material: 0, markup: 0, labor: 0, equipment: 0, total: 0 }));
    g.rows.push(r);
    g.material += r.material;
    g.markup += r.markupAmount;
    g.labor += r.laborAmount;
    g.equipment += r.equipmentAmount;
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
  equipment: number;
  /** Material + markup + labor + equipment. */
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
  let equipment = 0;
  let subtotal = 0;
  for (const r of rows) {
    material += r.material;
    markup += r.markupAmount;
    labor += r.laborAmount;
    equipment += r.equipmentAmount;
    subtotal += r.total;
  }
  const tax = (material * taxRate) / 100;
  return { material, markup, labor, equipment, subtotal, tax, total: subtotal + tax, rows: rows.length };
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
