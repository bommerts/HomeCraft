// Glue between the app and the pure estimating modules: priced rows for a
// scope or a Report, scope names, line edits (undoable, saved in
// plan.costs), line items added by hand, saved Materials Lists and Reports,
// the Master List actions, the export document, and the per-user view
// preferences.

import type { App } from '../../core/app';
import { newId } from '../../core/model';
import type { EntityRef } from '../../core/registry';
import { entityTypes } from '../../core/registry';
import { formatArea, isMetric } from '../../core/units';
import { roomName } from '../rooms/index';
import { collectCached, type CollectError, type Scope } from './collect';
import { COLUMNS } from './columns';
import {
  buildRows,
  displayUnit,
  groupRows,
  manualRowToRow,
  priced,
  reportRowToRow,
  rowToReportRow,
  searchRows,
  sortRows,
  summarize,
  type Group,
  type Row,
  type SortSpec,
  type Summary,
} from './costing';
import type { ExportColumn, ExportDoc } from './export';
import { defaultSpec, hasUserValue, masterList, sanitizeSpec, supplierMatches, updateMaster } from './master';
import { settingsOf, type ColumnId, type CostEntry, type ListSpec, type ManualRow, type ReportRow, type SavedList } from './types';

export interface ListPrefs {
  sumSimilar: boolean;
  group: boolean;
  sort: SortSpec | null;
  /** Side panel: whole plan or the current floor. */
  panelScope: 'all' | 'level';
  /** Materials List Defaults: the specification new lists start with. */
  spec?: ListSpec;
}

const DEFAULT_PREFS: ListPrefs = { sumSimilar: true, group: true, sort: null, panelScope: 'all' };

export function listPrefs(app: App): ListPrefs {
  const p = app.prefs.get('estimating') as Partial<ListPrefs> | undefined;
  return { ...DEFAULT_PREFS, ...(p && typeof p === 'object' ? p : {}) };
}

export function setListPrefs(app: App, patch: Partial<ListPrefs>): void {
  app.prefs.set('estimating', { ...listPrefs(app), ...patch });
}

/** The specification new lists use (Materials List Defaults). */
export function defaultListSpec(app: App): ListSpec {
  const p = listPrefs(app).spec;
  return p ? sanitizeSpec(p) : defaultSpec();
}

// ---------------------------------------------------------------------------
// Floors

export function levelHelpers(app: App): { levelName: (id: string | undefined) => string; levelOrder: (id: string | undefined) => number } {
  const levels = app.store.data.levels;
  return {
    levelName: (id) => (id ? levels.find((l) => l.id === id)?.name ?? '—' : '—'),
    levelOrder: (id) => {
      const i = id ? levels.findIndex((l) => l.id === id) : -1;
      return i < 0 ? 999 : i;
    },
  };
}

// ---------------------------------------------------------------------------
// Rows

export interface Computed {
  rows: Row[];
  errors: CollectError[];
}

/** Line items typed by hand that belong to a scope (all floors, or their floor). */
export function manualRowsIn(app: App, scope: Scope): ManualRow[] {
  const rows = app.store.data.materialsListRows ?? [];
  if (scope.kind === 'all') return rows;
  if (scope.kind === 'level') return rows.filter((r) => r.levelId === scope.levelId);
  return [];
}

/** Priced rows for a scope (unsorted, unfiltered), with the line items typed by hand. */
export function computeRows(app: App, scope: Scope, sumSimilar: boolean, byFloor = true): Computed {
  const { lines, errors } = collectCached(app, scope, { byFloor });
  const settings = settingsOf(app.store.data.estimateSettings);
  const helpers = levelHelpers(app);
  const rows = buildRows(lines, {
    sumSimilar,
    costs: app.store.data.costs,
    master: masterList(app),
    settings,
    ...helpers,
    formatArea,
  });
  for (const m of manualRowsIn(app, scope)) rows.push(manualRowToRow(m, { levelName: helpers.levelName, settings }));
  return { rows, errors };
}

/** What a Materials List view shows: a live list for a scope, or a saved Report. */
export interface ListSource {
  scope: Scope;
  spec: ListSpec;
  /** A static Report (its rows replace the calculated ones). */
  report?: SavedList;
}

export interface ListView {
  /** Rows shown (search, hidden categories and supplier applied), sorted. */
  rows: Row[];
  groups: Group[];
  summary: Summary;
  /** Summary of every row in scope (before the search filter and hidden categories). */
  all: Summary;
  /** Every row in scope with the search applied, sorted (exports include suppressed categories). */
  exportRows: Row[];
  /** Number of rows in suppressed categories. */
  hidden: number;
  /** Rows by id with every column's value (before hidden columns count as 0). */
  raw: Map<string, Row>;
  errors: CollectError[];
}

/**
 * Chief's Total uses 0 for a hidden Extra, % Markup, Labor or Equipment
 * column (Count and Price always count) [M p.1380].
 */
export function applyHiddenColumns(rows: Row[], spec: ListSpec): Row[] {
  const hidden = new Set(spec.columns.filter((c) => !c.visible).map((c) => c.id));
  const zero = (['extra', 'markup', 'labor', 'equipment'] as const).filter((k) => hidden.has(k));
  if (!zero.length) return rows;
  return rows.map((r) => {
    const patch: Partial<Row> = {};
    for (const k of zero) patch[k] = 0;
    return priced({ ...r, ...patch });
  });
}

export function listView(app: App, src: ListSource, prefs: ListPrefs, query: string): ListView {
  const computed = src.report ? { rows: (src.report.rows ?? []).map(reportRowToRow), errors: [] } : computeRows(app, src.scope, prefs.sumSimilar);
  const rows = applyHiddenColumns(computed.rows, src.spec);
  const errors = computed.errors;
  const { levelOrder } = levelHelpers(app);
  const tax = settingsOf(app.store.data.estimateSettings).taxRate;
  const hiddenCats = new Set(src.spec.hiddenCategories);
  const supplierOk = rows.filter((r) => supplierMatches(src.spec, r.supplier));
  const searched = sortRows(searchRows(supplierOk, query), prefs.sort, levelOrder);
  const shown = searched.filter((r) => !hiddenCats.has(r.category));
  return {
    rows: shown,
    groups: prefs.group ? groupRows(shown, prefs.sort) : [],
    summary: summarize(shown, tax),
    all: summarize(supplierOk, tax),
    exportRows: searched,
    hidden: searched.length - shown.length,
    raw: new Map(computed.rows.map((r) => [r.id, r])),
    errors,
  };
}

// ---------------------------------------------------------------------------
// Scopes

function entityTitle(app: App, r: EntityRef): string {
  try {
    return entityTypes.get(r.type)?.title(app, r.id) ?? r.type;
  } catch {
    return r.type;
  }
}

export function scopeLabel(app: App, scope: Scope): string {
  switch (scope.kind) {
    case 'all':
      return 'All floors';
    case 'level':
      return app.store.level(scope.levelId)?.name ?? 'Floor';
    case 'room': {
      const room = app.store.room(scope.roomId);
      if (!room) return 'Room (no longer in the plan)';
      const level = app.store.level(room.levelId);
      return `${roomName(room)}${app.store.data.levels.length > 1 && level ? ` (${level.name})` : ''}`;
    }
    case 'selection': {
      const live = scope.refs.filter((r) => {
        try {
          return entityTypes.get(r.type)?.exists(app, r.id) ?? false;
        } catch {
          return false;
        }
      });
      if (live.length === 1) return `Selection: ${entityTitle(app, live[0])}`;
      return `Selection (${live.length} items)`;
    }
  }
}

/** The room in the current selection, if any. */
export function selectedRoomId(app: App): string | undefined {
  return app.selection.find((r) => r.type === 'room' && app.store.room(r.id))?.id;
}

// ---------------------------------------------------------------------------
// Line information (plan.costs)

/** Set (or with `undefined` values, clear) fields of a code's entry; one undo step. */
export function setCost(app: App, code: string, patch: Partial<CostEntry>): void {
  setCosts(app, { [code]: patch });
}

/** Several codes at once; one undo step. */
export function setCosts(app: App, patches: Record<string, Partial<CostEntry>>): void {
  app.store.commit((d) => {
    const costs = { ...(d.costs ?? {}) };
    for (const [code, patch] of Object.entries(patches)) {
      if (!code) continue;
      const e: CostEntry = { ...(costs[code] ?? {}) };
      for (const [k, v] of Object.entries(patch) as [keyof CostEntry, unknown][]) {
        if (v === undefined || v === '' || (typeof v === 'number' && !Number.isFinite(v))) delete e[k];
        else (e as Record<string, unknown>)[k] = v;
      }
      if (hasUserValue(e)) costs[code] = e;
      else delete costs[code];
    }
    d.costs = costs;
  });
}

export function clearCost(app: App, code: string): void {
  app.store.commit((d) => {
    if (!d.costs?.[code]) return;
    const costs = { ...d.costs };
    delete costs[code];
    d.costs = costs;
  });
}

// ---------------------------------------------------------------------------
// Line items typed by hand

/** Add a line item (Add Row); returns its id. */
export function addManualRow(app: App, init: Partial<ManualRow> = {}): string {
  const id = newId('ml');
  app.store.commit((d) => {
    const row: ManualRow = { id, category: 'General', description: '', qty: 1, unit: 'ea', ...init };
    d.materialsListRows = [...(d.materialsListRows ?? []), row];
  });
  return id;
}

export function updateManualRow(app: App, id: string, patch: Partial<ManualRow>): void {
  app.store.commit((d) => {
    d.materialsListRows = (d.materialsListRows ?? []).map((r) => {
      if (r.id !== id) return r;
      const next: ManualRow = { ...r };
      for (const [k, v] of Object.entries(patch) as [keyof ManualRow, unknown][]) {
        if (k === 'id') continue;
        if (v === undefined || (typeof v === 'number' && !Number.isFinite(v))) delete (next as unknown as Record<string, unknown>)[k];
        else (next as unknown as Record<string, unknown>)[k] = v;
      }
      return next;
    });
  });
}

export function deleteManualRows(app: App, ids: string[]): void {
  const set = new Set(ids);
  app.store.commit((d) => {
    d.materialsListRows = (d.materialsListRows ?? []).filter((r) => !set.has(r.id));
    if (!d.materialsListRows.length) delete d.materialsListRows;
  });
}

// ---------------------------------------------------------------------------
// Saved Materials Lists and Reports

export function savedLists(app: App): SavedList[] {
  return app.store.data.materialsLists ?? [];
}

export function savedList(app: App, id: string | undefined): SavedList | undefined {
  return id ? savedLists(app).find((l) => l.id === id) : undefined;
}

/** A name not used by another saved list ("Kitchen", "Kitchen 2"...). */
export function uniqueListName(app: App, name: string, except?: string): string {
  const base = name.trim() || 'Materials List';
  const used = new Set(savedLists(app).filter((l) => l.id !== except).map((l) => l.name.toLowerCase()));
  if (!used.has(base.toLowerCase())) return base;
  for (let i = 2; ; i++) if (!used.has(`${base} ${i}`.toLowerCase())) return `${base} ${i}`;
}

/** Save a Live Materials List (scope and specification); returns its id. */
export function saveLiveList(app: App, name: string, scope: Scope, spec: ListSpec): string {
  const id = newId('mlist');
  const list: SavedList = { id, name: uniqueListName(app, name), kind: 'live', scope: JSON.parse(JSON.stringify(scope)) as Scope, scopeLabel: scopeLabel(app, scope), spec, created: new Date().toISOString() };
  app.store.commit((d) => {
    d.materialsLists = [...(d.materialsLists ?? []), list];
  });
  return id;
}

/** Freeze rows as a static Report; returns its id. */
export function saveReport(app: App, name: string, scope: Scope, label: string, spec: ListSpec, rows: Row[]): string {
  const id = newId('mrep');
  const report: SavedList = {
    id,
    name: uniqueListName(app, name),
    kind: 'report',
    scope: JSON.parse(JSON.stringify(scope)) as Scope,
    scopeLabel: label,
    spec,
    created: new Date().toISOString(),
    rows: rows.map((r, i) => rowToReportRow(r, `r${i + 1}`)),
  };
  app.store.commit((d) => {
    d.materialsLists = [...(d.materialsLists ?? []), report];
  });
  return id;
}

export function updateSavedList(app: App, id: string, patch: Partial<Omit<SavedList, 'id'>>): void {
  app.store.commit((d) => {
    d.materialsLists = (d.materialsLists ?? []).map((l) => (l.id === id ? { ...l, ...patch } : l));
  });
}

export function copySavedList(app: App, id: string, name: string): string | undefined {
  const src = savedList(app, id);
  if (!src) return undefined;
  const copy: SavedList = { ...(JSON.parse(JSON.stringify(src)) as SavedList), id: newId(src.kind === 'report' ? 'mrep' : 'mlist'), name: uniqueListName(app, name), created: new Date().toISOString() };
  app.store.commit((d) => {
    d.materialsLists = [...(d.materialsLists ?? []), copy];
  });
  return copy.id;
}

export function deleteSavedList(app: App, id: string): void {
  app.store.commit((d) => {
    d.materialsLists = (d.materialsLists ?? []).filter((l) => l.id !== id);
    if (!d.materialsLists.length) delete d.materialsLists;
  });
}

export function updateReportRow(app: App, listId: string, rowId: string, patch: Partial<ReportRow>): void {
  app.store.commit((d) => {
    d.materialsLists = (d.materialsLists ?? []).map((l) => {
      if (l.id !== listId || !l.rows) return l;
      return {
        ...l,
        rows: l.rows.map((r) => {
          if (r.id !== rowId) return r;
          const next = { ...r } as unknown as Record<string, unknown>;
          for (const [k, v] of Object.entries(patch)) {
            if (k === 'id') continue;
            if (v === undefined) delete next[k];
            else next[k] = v;
          }
          return next as unknown as ReportRow;
        }),
      };
    });
  });
}

export function addReportRow(app: App, listId: string, init: Partial<ReportRow> = {}): string {
  const list = savedList(app, listId);
  const n = (list?.rows ?? []).reduce((m, r) => Math.max(m, Number(r.id.replace(/\D+/g, '')) || 0), 0) + 1;
  const id = `r${n}`;
  app.store.commit((d) => {
    d.materialsLists = (d.materialsLists ?? []).map((l) =>
      l.id === listId
        ? { ...l, rows: [...(l.rows ?? []), { id, category: 'General', floor: '', code: '', item: '', qty: 1, extra: 0, unit: 'ea', unitCost: 0, markup: 0, labor: 0, equipment: 0, ...init }] }
        : l,
    );
  });
  return id;
}

export function deleteReportRows(app: App, listId: string, rowIds: string[]): void {
  const set = new Set(rowIds);
  app.store.commit((d) => {
    d.materialsLists = (d.materialsLists ?? []).map((l) => (l.id === listId ? { ...l, rows: (l.rows ?? []).filter((r) => !set.has(r.id)) } : l));
  });
}

// ---------------------------------------------------------------------------
// The Master List

/**
 * The Master List key of a row: its code, or for a line item typed without
 * one, its description (Chief matches records by description).
 */
export function masterKeyOf(r: Pick<Row, 'code' | 'item'>): string {
  if (r.code) return r.code;
  const d = r.item.trim().toLowerCase();
  return d ? `desc:${d}` : '';
}

/** The values a row would add to the Master List (Update to Master List). */
export function masterEntryFromRow(r: Row): CostEntry {
  const e: CostEntry = { description: r.item, unit: r.unit, unitCost: r.unitCost, labor: r.labor };
  // A markup that only follows the plan's default markup is not the item's own.
  if (r.kind !== 'live' || r.own.markup) e.markup = r.markup;
  if (r.equipment) e.equipment = r.equipment;
  if (r.supplier) e.supplier = r.supplier;
  if (r.manufacturer) e.manufacturer = r.manufacturer;
  if (r.sku && r.sku !== r.code) e.sku = r.sku;
  if (r.size) e.size = r.size;
  if (r.userNotes) e.notes = r.userNotes;
  return e;
}

/** Save rows' prices and information into the Master List; returns how many items were saved. */
export function addRowsToMaster(app: App, rows: Row[]): number {
  const changes: Record<string, CostEntry> = {};
  for (const r of rows) {
    const key = masterKeyOf(r);
    if (key) changes[key] = masterEntryFromRow(r);
  }
  const n = Object.keys(changes).length;
  if (n) updateMaster(app, changes);
  return n;
}

/**
 * Copy Master List values into the plan for rows (Update From Master List):
 * the plan keeps them even if the Master List changes later. Line items
 * typed by hand are matched by code, else by description. Returns how many
 * rows had a Master List entry.
 */
export function updateRowsFromMaster(app: App, rows: Row[]): number {
  const master = masterList(app);
  const patches: Record<string, Partial<CostEntry>> = {};
  const manual: [string, Partial<ManualRow>][] = [];
  for (const r of rows) {
    if (r.kind === 'report') continue;
    const m = master[masterKeyOf(r)] ?? (r.kind === 'live' && r.masterKey ? master[r.masterKey] : undefined);
    if (!m) continue;
    if (r.kind === 'manual') {
      const p: Partial<ManualRow> = {};
      for (const k of ['unitCost', 'labor', 'markup', 'equipment', 'supplier', 'manufacturer', 'size', 'notes'] as const) if (m[k] !== undefined) (p as Record<string, unknown>)[k] = m[k];
      if (m.sku && !r.code) p.code = m.sku;
      if (Object.keys(p).length) manual.push([r.id.slice('manual:'.length), p]);
      continue;
    }
    const p: Partial<CostEntry> = {};
    for (const k of ['unitCost', 'labor', 'markup', 'equipment', 'waste', 'supplier', 'manufacturer', 'sku', 'size', 'notes'] as const) if (m[k] !== undefined) (p as Record<string, unknown>)[k] = m[k];
    if (Object.keys(p).length) patches[r.code] = p;
  }
  const n = Object.keys(patches).length + manual.length;
  if (!n) return 0;
  // One undo step.
  app.store.beginTransaction();
  try {
    if (Object.keys(patches).length) setCosts(app, patches);
    for (const [id, p] of manual) updateManualRow(app, id, p);
  } finally {
    app.store.commitTransaction();
  }
  return n;
}

/** Remove what this plan typed for rows' codes (back to the Master List and defaults). */
export function resetRows(app: App, rows: Row[]): number {
  const costs = app.store.data.costs ?? {};
  const codes = new Set<string>();
  for (const r of rows) {
    if (r.kind !== 'live') continue;
    if (costs[r.code]) codes.add(r.code);
    // A code-prefix price (e.g. "flooring/tile-") that prices this row goes too.
    if (r.overrideKey && costs[r.overrideKey]) codes.add(r.overrideKey);
  }
  if (!codes.size) return 0;
  app.store.commit((d) => {
    const next = { ...(d.costs ?? {}) };
    for (const c of codes) delete next[c];
    d.costs = next;
  });
  return codes.size;
}

// ---------------------------------------------------------------------------
// Export

export const FOOTNOTE =
  'Quantities are calculated from the model; prices come from this plan, then your Master List, then typical 2026 US averages. Always compare with a manual take-off before quoting or ordering materials.';

/** The columns exported: Category first, then the list's visible columns in order. */
export function exportColumns(spec: ListSpec): ColumnId[] {
  const ids: ColumnId[] = ['category'];
  for (const c of spec.columns) if (c.visible && c.id !== 'category') ids.push(c.id);
  return ids;
}

/** The list (as shown: search, sort and units applied; suppressed categories included) as an export document. */
export function exportDoc(app: App, label: string, view: Pick<ListView, 'groups' | 'exportRows'>, planName: string, spec: ListSpec, title = 'Materials List'): ExportDoc {
  const metric = isMetric();
  const group = view.groups.length > 0;
  const cols = exportColumns(spec);
  const cell = (r: Row): Record<string, string | number | undefined> => {
    const du = displayUnit(r.unit, metric);
    const out: Record<string, string | number | undefined> = {
      category: r.category,
      subcategory: r.subcategory,
      floor: r.floor,
      label: r.label,
      supplier: r.supplier,
      manufacturer: r.manufacturer,
      code: r.sku,
      size: r.size,
      item: r.item,
      // Keep the precision of formula inputs through metric conversion.
      // Rounding here changes the price when Excel recalculates the list.
      qty: r.qty * du.factor,
      extra: r.extra * du.factor,
      unit: du.label,
      unitCost: r.unitCost / du.factor,
      markup: r.markup,
      labor: r.labor / du.factor,
      equipment: r.equipment / du.factor,
      total: round(r.total, 2),
      notes: r.userNotes ?? r.notes,
    };
    return out;
  };
  const tax = settingsOf(app.store.data.estimateSettings).taxRate;
  const rows = view.exportRows;
  const groups = group
    ? groupRows(rows, null).map((g) => ({ title: g.category, rows: g.rows.map(cell), subtotal: round(g.total, 2) }))
    : [{ title: 'All items', rows: rows.map(cell), subtotal: round(summarize(rows, tax).subtotal, 2) }];
  const s = summarize(rows, tax);
  const totals: ExportDoc['totals'] = [
    { kind: 'material', label: 'Materials', value: s.material },
    { kind: 'markup', label: 'Markup', value: s.markup },
    { kind: 'labor', label: 'Labor', value: s.labor },
  ];
  if (cols.includes('equipment')) totals.push({ kind: 'equipment', label: 'Equipment', value: s.equipment });
  if (tax > 0) totals.push({ kind: 'tax', label: `Sales tax (${tax}% of materials)`, value: s.tax });
  totals.push({ kind: 'grand', label: 'Grand total', value: s.total, strong: true });
  const date = new Date().toLocaleDateString('en-US', { year: 'numeric', month: 'long', day: 'numeric' });
  const columns: ExportColumn[] = cols.map((id) => ({ key: id, label: COLUMNS[id].label, type: COLUMNS[id].type, width: COLUMNS[id].width }));
  return {
    title: `${title} — ${planName}`,
    subtitle: [`${label} · ${date} · ${rows.length} line items`],
    columns,
    groups,
    totals,
    footnote: FOOTNOTE,
    labelColumn: cols.includes('item') ? 'item' : undefined,
    formula: { qty: 'qty', extra: 'extra', unitCost: 'unitCost', markup: 'markup', labor: 'labor', equipment: 'equipment', total: 'total', taxRate: tax },
  };
}

function round(n: number, digits = 3): number {
  const f = 10 ** digits;
  return Math.round(n * f) / f;
}
