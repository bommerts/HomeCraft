// Glue between the app and the pure estimating modules: priced rows for a
// scope, scope names, price edits (undoable, saved in plan.costs), the export
// document, and the per-user view preferences.

import type { App } from '../../core/app';
import type { EntityRef } from '../../core/registry';
import { entityTypes } from '../../core/registry';
import { formatArea, isMetric } from '../../core/units';
import { roomName } from '../rooms/index';
import { collectCached, type CollectError, type Scope } from './collect';
import { buildRows, displayUnit, groupRows, searchRows, sortRows, summarize, type Group, type Row, type SortSpec, type Summary } from './costing';
import type { ExportDoc } from './export';
import { settingsOf, type CostEntry } from './types';

export interface ListPrefs {
  sumSimilar: boolean;
  group: boolean;
  sort: SortSpec | null;
  /** Side panel: whole plan or the current floor. */
  panelScope: 'all' | 'level';
}

const DEFAULT_PREFS: ListPrefs = { sumSimilar: true, group: true, sort: null, panelScope: 'all' };

export function listPrefs(app: App): ListPrefs {
  const p = app.prefs.get('estimating') as Partial<ListPrefs> | undefined;
  return { ...DEFAULT_PREFS, ...(p && typeof p === 'object' ? p : {}) };
}

export function setListPrefs(app: App, patch: Partial<ListPrefs>): void {
  app.prefs.set('estimating', { ...listPrefs(app), ...patch });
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

/** Priced rows for a scope (unsorted, unfiltered). */
export function computeRows(app: App, scope: Scope, sumSimilar: boolean, byFloor = true): Computed {
  const { lines, errors } = collectCached(app, scope, { byFloor });
  const settings = settingsOf(app.store.data.estimateSettings);
  const rows = buildRows(lines, {
    sumSimilar,
    costs: app.store.data.costs,
    settings,
    ...levelHelpers(app),
    formatArea,
  });
  return { rows, errors };
}

export interface ListView {
  rows: Row[];
  groups: Group[];
  summary: Summary;
  /** Summary of every row in scope (before the search filter). */
  all: Summary;
  errors: CollectError[];
}

export function listView(app: App, scope: Scope, prefs: ListPrefs, query: string): ListView {
  const { rows, errors } = computeRows(app, scope, prefs.sumSimilar);
  const { levelOrder } = levelHelpers(app);
  const tax = settingsOf(app.store.data.estimateSettings).taxRate;
  const shown = sortRows(searchRows(rows, query), prefs.sort, levelOrder);
  return {
    rows: shown,
    groups: prefs.group ? groupRows(shown, prefs.sort) : [],
    summary: summarize(shown, tax),
    all: summarize(rows, tax),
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
// Prices

/** Set (or with `undefined` values, clear) fields of a code's price; one undo step. */
export function setCost(app: App, code: string, patch: Partial<CostEntry>): void {
  app.store.commit((d) => {
    const costs = { ...(d.costs ?? {}) };
    const e: CostEntry = { ...(costs[code] ?? {}) };
    for (const [k, v] of Object.entries(patch) as [keyof CostEntry, unknown][]) {
      if (v === undefined || v === '' || (typeof v === 'number' && !Number.isFinite(v))) delete e[k];
      else (e as Record<string, unknown>)[k] = v;
    }
    const meaningful = ['unitCost', 'labor', 'markup', 'waste', 'notes'].some((k) => (e as Record<string, unknown>)[k] !== undefined);
    if (meaningful) costs[code] = e;
    else delete costs[code];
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
// Export

export const FOOTNOTE =
  'Quantities are calculated from the model and prices are typical 2026 US averages unless set in the Price List. Always compare with a manual take-off before quoting or ordering materials.';

/** The list (as shown: search, sort and units applied) as an export document. */
export function exportDoc(app: App, scope: Scope, view: ListView, planName: string): ExportDoc {
  const metric = isMetric();
  const cell = (r: Row): Record<string, string | number | undefined> => {
    const du = displayUnit(r.unit, metric);
    return {
      category: r.category,
      floor: r.floor,
      item: r.item,
      code: r.code,
      qty: round(r.qty * du.factor),
      extra: round(r.extra * du.factor),
      unit: du.label,
      unitCost: round(r.unitCost / du.factor, 4),
      markup: round(r.markup, 2),
      labor: round(r.labor / du.factor, 4),
      total: round(r.total, 2),
      notes: r.userNotes ?? r.notes,
    };
  };
  const groups = view.groups.length
    ? view.groups.map((g) => ({ title: g.category, rows: g.rows.map(cell), subtotal: round(g.total, 2) }))
    : [{ title: 'All items', rows: view.rows.map(cell), subtotal: round(view.summary.subtotal, 2) }];
  const s = view.summary;
  const totals: ExportDoc['totals'] = [
    { label: 'Materials', value: s.material },
    { label: 'Markup', value: s.markup },
    { label: 'Labor', value: s.labor },
  ];
  if (s.tax > 0) totals.push({ label: `Sales tax (${settingsOf(app.store.data.estimateSettings).taxRate}% of materials)`, value: s.tax });
  totals.push({ label: 'Grand total', value: s.total, strong: true });
  const date = new Date().toLocaleDateString('en-US', { year: 'numeric', month: 'long', day: 'numeric' });
  return {
    title: `Materials List — ${planName}`,
    subtitle: [`${scopeLabel(app, scope)} · ${date} · ${view.rows.length} line items`],
    columns: [
      { key: 'category', label: 'Category', type: 'text', width: 14 },
      { key: 'floor', label: 'Floor', type: 'text', width: 10 },
      { key: 'item', label: 'Item', type: 'text', width: 34 },
      { key: 'code', label: 'Code', type: 'text', width: 22 },
      { key: 'qty', label: 'Qty', type: 'number', width: 9 },
      { key: 'extra', label: 'Extra', type: 'number', width: 8 },
      { key: 'unit', label: 'Unit', type: 'text', width: 5 },
      { key: 'unitCost', label: 'Unit Cost', type: 'money', width: 10 },
      { key: 'markup', label: 'Markup %', type: 'percent', width: 8 },
      { key: 'labor', label: 'Labor/Unit', type: 'money', width: 10 },
      { key: 'total', label: 'Total', type: 'money', width: 12 },
      { key: 'notes', label: 'Notes', type: 'text', width: 36 },
    ],
    groups,
    totals,
    footnote: FOOTNOTE,
    labelColumn: 'item',
    formula: { qty: 'qty', extra: 'extra', unitCost: 'unitCost', markup: 'markup', labor: 'labor', total: 'total' },
  };
}

function round(n: number, digits = 3): number {
  const f = 10 ** digits;
  return Math.round(n * f) / f;
}
