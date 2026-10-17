// The Master List [M p.1387]: prices and line information (supplier,
// manufacturer, code, comment...) shared by every plan, saved with the
// user's preferences on this computer (Chief keeps it in one file,
// mmaster.mat). Plans use it automatically below their own values; Update
// From Master List copies its values into the plan, and Update to Master
// List saves a plan's line items into it. Also the shape checks used when
// a plan or the preferences are read.

import type { App } from '../../core/app';
import { ESTIMATE_CATEGORIES } from './categories';
import { COST_NUMBER_KEYS, COST_TEXT_KEYS, ESTIMATE_UNITS, NO_SUPPLIER, type ColumnId, type CostEntry, type ListSpec, type ManualRow, type ReportRow, type SavedList } from './types';

export const MASTER_PREF = 'estimatingMasterList';

const finiteNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);
const isObj = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);
const text = (v: unknown): string | undefined => (typeof v === 'string' ? v : undefined);

// ---------------------------------------------------------------------------
// Shape checks (pure)

/** A clean CostEntry, or null when nothing meaningful is left. */
export function sanitizeEntry(raw: unknown): CostEntry | null {
  if (!isObj(raw)) return null;
  const out: CostEntry = {};
  for (const k of COST_NUMBER_KEYS) if (finiteNum(raw[k])) out[k] = raw[k] as number;
  for (const k of COST_TEXT_KEYS) {
    const v = text(raw[k]);
    if (v !== undefined && v !== '') out[k] = v;
  }
  if (typeof raw.unit === 'string' && (ESTIMATE_UNITS as string[]).includes(raw.unit)) out.unit = raw.unit as CostEntry['unit'];
  return hasUserValue(out) || out.description ? out : null;
}

/** Does an entry hold anything the user set (beyond a description and unit)? */
export function hasUserValue(e: CostEntry): boolean {
  return COST_NUMBER_KEYS.some((k) => e[k] !== undefined) || COST_TEXT_KEYS.some((k) => k !== 'description' && e[k] !== undefined);
}

/** Clean entries by code. */
export function sanitizeCosts(raw: unknown): Record<string, CostEntry> {
  const out: Record<string, CostEntry> = {};
  if (!isObj(raw)) return out;
  for (const [code, e] of Object.entries(raw)) {
    if (!code) continue;
    const c = sanitizeEntry(e);
    if (c && hasUserValue(c)) out[code] = c;
  }
  return out;
}

export function sanitizeManualRow(raw: unknown): ManualRow | null {
  if (!isObj(raw) || typeof raw.id !== 'string' || !raw.id) return null;
  const unit = typeof raw.unit === 'string' && (ESTIMATE_UNITS as string[]).includes(raw.unit) ? (raw.unit as ManualRow['unit']) : 'ea';
  const row: ManualRow = {
    id: raw.id,
    category: text(raw.category) || 'General',
    description: text(raw.description) ?? '',
    qty: finiteNum(raw.qty) ? raw.qty : 0,
    unit,
  };
  for (const k of ['subcategory', 'code', 'levelId', 'label', 'supplier', 'manufacturer', 'size', 'notes'] as const) {
    const v = text(raw[k]);
    if (v) row[k] = v;
  }
  for (const k of ['extra', 'unitCost', 'markup', 'labor', 'equipment'] as const) if (finiteNum(raw[k])) row[k] = raw[k] as number;
  return row;
}

const COLUMN_IDS: ColumnId[] = ['category', 'subcategory', 'floor', 'label', 'supplier', 'manufacturer', 'code', 'size', 'item', 'qty', 'extra', 'unit', 'unitCost', 'markup', 'labor', 'equipment', 'total', 'notes'];

/** The default specification: Chief's usual columns, every category shown. */
export function defaultSpec(): ListSpec {
  const hidden = new Set<ColumnId>(['subcategory', 'label', 'supplier', 'manufacturer', 'size', 'equipment']);
  return {
    hiddenCategories: [],
    columns: COLUMN_IDS.map((id) => ({ id, visible: !hidden.has(id) })),
    supplier: '',
    grid: { horizontal: true, vertical: false, solid: true },
    fontSize: 'normal',
  };
}

/** A complete, valid ListSpec from saved data (unknown columns dropped, missing ones appended hidden). */
export function sanitizeSpec(raw: unknown): ListSpec {
  const d = defaultSpec();
  if (!isObj(raw)) return d;
  const cats = new Set<string>(ESTIMATE_CATEGORIES);
  const hiddenCategories = Array.isArray(raw.hiddenCategories) ? [...new Set(raw.hiddenCategories.filter((c): c is string => typeof c === 'string' && cats.has(c)))] : [];
  const columns: ListSpec['columns'] = [];
  if (Array.isArray(raw.columns)) {
    for (const c of raw.columns) {
      if (!isObj(c) || !COLUMN_IDS.includes(c.id as ColumnId) || columns.some((x) => x.id === c.id)) continue;
      columns.push({ id: c.id as ColumnId, visible: c.visible !== false });
    }
  }
  for (const c of d.columns) if (!columns.some((x) => x.id === c.id)) columns.push({ id: c.id, visible: false });
  const grid = isObj(raw.grid) ? raw.grid : {};
  return {
    hiddenCategories,
    columns: columns.length ? columns : d.columns,
    supplier: typeof raw.supplier === 'string' ? raw.supplier : '',
    grid: {
      horizontal: typeof grid.horizontal === 'boolean' ? grid.horizontal : d.grid.horizontal,
      vertical: typeof grid.vertical === 'boolean' ? grid.vertical : d.grid.vertical,
      solid: typeof grid.solid === 'boolean' ? grid.solid : d.grid.solid,
    },
    fontSize: raw.fontSize === 'small' || raw.fontSize === 'large' ? raw.fontSize : 'normal',
  };
}

function sanitizeReportRow(raw: unknown): ReportRow | null {
  if (!isObj(raw) || typeof raw.id !== 'string') return null;
  const num = (v: unknown): number => (finiteNum(v) ? v : 0);
  const row: ReportRow = {
    id: raw.id,
    category: text(raw.category) || 'General',
    floor: text(raw.floor) ?? '',
    code: text(raw.code) ?? '',
    item: text(raw.item) ?? '',
    qty: num(raw.qty),
    extra: num(raw.extra),
    unit: typeof raw.unit === 'string' && (ESTIMATE_UNITS as string[]).includes(raw.unit) ? (raw.unit as ReportRow['unit']) : 'ea',
    unitCost: num(raw.unitCost),
    markup: num(raw.markup),
    labor: num(raw.labor),
    equipment: num(raw.equipment),
  };
  for (const k of ['subcategory', 'label', 'supplier', 'manufacturer', 'size', 'notes'] as const) {
    const v = text(raw[k]);
    if (v) row[k] = v;
  }
  return row;
}

export function sanitizeSavedList(raw: unknown): SavedList | null {
  if (!isObj(raw) || typeof raw.id !== 'string' || !raw.id) return null;
  const kind = raw.kind === 'report' ? 'report' : 'live';
  const s = isObj(raw.scope) ? raw.scope : {};
  let scope: SavedList['scope'] = { kind: 'all' };
  if (s.kind === 'level' && typeof s.levelId === 'string') scope = { kind: 'level', levelId: s.levelId };
  else if (s.kind === 'room' && typeof s.roomId === 'string') scope = { kind: 'room', roomId: s.roomId };
  else if (s.kind === 'selection' && Array.isArray(s.refs))
    scope = { kind: 'selection', refs: s.refs.filter((r): r is { type: string; id: string } => isObj(r) && typeof r.type === 'string' && typeof r.id === 'string').map((r) => ({ type: r.type, id: r.id })) };
  const out: SavedList = {
    id: raw.id,
    name: text(raw.name)?.trim() || 'Materials List',
    kind,
    scope,
    scopeLabel: text(raw.scopeLabel) ?? '',
    created: text(raw.created) ?? new Date(0).toISOString(),
  };
  if (raw.spec !== undefined) out.spec = sanitizeSpec(raw.spec);
  if (kind === 'report') out.rows = Array.isArray(raw.rows) ? raw.rows.map(sanitizeReportRow).filter((r): r is ReportRow => !!r) : [];
  return out;
}

/** Does a row's supplier pass the specification's Restrict to Supplier option? */
export function supplierMatches(spec: Pick<ListSpec, 'supplier'>, supplier: string): boolean {
  if (!spec.supplier) return true;
  if (spec.supplier === NO_SUPPLIER) return !supplier.trim();
  return supplier.trim().toLowerCase() === spec.supplier.trim().toLowerCase();
}

// ---------------------------------------------------------------------------
// The user's Master List

let cached: { raw: unknown; list: Record<string, CostEntry> } | null = null;

/** The Master List (code or code prefix -> entry). */
export function masterList(app: App): Record<string, CostEntry> {
  const raw = app.prefs.get(MASTER_PREF);
  if (cached && cached.raw === raw) return cached.list;
  const list = sanitizeCosts(raw);
  cached = { raw, list };
  return list;
}

/** Change Master List entries: a patch merges (undefined clears a field), null removes the entry. Not part of a plan's undo. */
export function updateMaster(app: App, changes: Record<string, Partial<CostEntry> | null>): void {
  const next: Record<string, CostEntry> = { ...masterList(app) };
  for (const [code, patch] of Object.entries(changes)) {
    if (!code) continue;
    if (patch === null) {
      delete next[code];
      continue;
    }
    const e: CostEntry = { ...(next[code] ?? {}) };
    for (const [k, v] of Object.entries(patch) as [keyof CostEntry, unknown][]) {
      if (v === undefined || v === '' || (typeof v === 'number' && !Number.isFinite(v))) delete e[k];
      else (e as Record<string, unknown>)[k] = v;
    }
    const clean = sanitizeEntry(e);
    if (clean && hasUserValue(clean)) next[code] = clean;
    else delete next[code];
  }
  app.prefs.set(MASTER_PREF, next);
}

/** Replace the whole Master List. */
export function replaceMaster(app: App, entries: Record<string, CostEntry>): void {
  app.prefs.set(MASTER_PREF, sanitizeCosts(entries));
}
