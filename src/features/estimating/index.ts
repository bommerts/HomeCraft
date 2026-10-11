// Materials lists and cost estimating (Chief Architect's Tools › Materials
// List): collects lines from every registered estimator plus this feature's
// own (flooring, paint and primer, ceiling drywall and finishes, and counts of
// furniture, decor, appliances, plumbing fixtures, fireplaces, outdoor and
// structural library objects), prices them from the plan's price list and a
// built-in 2026 price list, and shows them in a live Materials List view,
// an Estimate side panel and CSV / Excel XML / HTML exports.

import './estimating.css';
import type { App } from '../../core/app';
import {
  registerCommand,
  registerDefaultsSection,
  registerEstimator,
  registerFeature,
  registerMigration,
  registerProps,
  registerSidePanel,
  registerWorkspaceView,
} from '../../core/registry';
import type { Scope } from './collect';
import { listPrefs, scopeLabel, selectedRoomId } from './estimate';
import { renderEstimatePanel } from './panel';
import { ceilingLines, flooringLines, objectLines, OWN_ESTIMATORS, paintLines } from './takeoff';
import { ESTIMATE_UNITS, type CostEntry, type EstimateSettings } from './types';
import { MaterialsListView, planName, settingsFields, openSettingsDialog, VIEW_ID } from './view';
import { exportDoc, listView } from './estimate';
import { toDelimited, toExcelXml, toHtml } from './export';

// ---------------------------------------------------------------------------
// Data

const finiteNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** Keep plan.costs / plan.estimateSettings well-formed when a plan is opened. */
registerMigration((d) => {
  const raw = d.costs as unknown;
  const costs: Record<string, CostEntry> = {};
  if (raw && typeof raw === 'object' && !Array.isArray(raw)) {
    for (const [code, e] of Object.entries(raw as Record<string, unknown>)) {
      if (!code || !e || typeof e !== 'object') continue;
      const src = e as Record<string, unknown>;
      const out: CostEntry = {};
      for (const k of ['unitCost', 'markup', 'labor', 'waste'] as const) if (finiteNum(src[k])) out[k] = src[k] as number;
      if (typeof src.description === 'string') out.description = src.description;
      if (typeof src.notes === 'string' && src.notes) out.notes = src.notes;
      if (typeof src.unit === 'string' && (ESTIMATE_UNITS as string[]).includes(src.unit)) out.unit = src.unit as CostEntry['unit'];
      if (out.unitCost !== undefined || out.markup !== undefined || out.labor !== undefined || out.waste !== undefined || out.notes) costs[code] = out;
    }
  }
  if (Object.keys(costs).length) d.costs = costs;
  else delete d.costs;
  const s = d.estimateSettings as unknown;
  if (s !== undefined && (!s || typeof s !== 'object' || Array.isArray(s))) delete d.estimateSettings;
  else if (s) {
    const src = s as Record<string, unknown>;
    const out: EstimateSettings = {};
    for (const k of ['markup', 'taxRate', 'flooringWaste', 'paintCoverage', 'paintCoats'] as const) if (finiteNum(src[k])) out[k] = src[k] as number;
    if (typeof src.primer === 'boolean') out.primer = src.primer;
    d.estimateSettings = out;
  }
});

// ---------------------------------------------------------------------------
// This feature's estimators (other features register their own)

registerEstimator({ id: OWN_ESTIMATORS.flooring, estimate: flooringLines });
registerEstimator({ id: OWN_ESTIMATORS.paint, estimate: paintLines });
registerEstimator({ id: OWN_ESTIMATORS.ceilings, estimate: ceilingLines });
registerEstimator({ id: OWN_ESTIMATORS.objects, estimate: objectLines });

// ---------------------------------------------------------------------------
// Views

let view: MaterialsListView | null = null;
let viewApp: App | null = null;

/** The Materials List view for the app (created on first use). */
export function materialsList(app: App): MaterialsListView {
  if (!view || viewApp !== app) {
    view = new MaterialsListView(app);
    viewApp = app;
  }
  return view;
}

registerWorkspaceView({
  id: VIEW_ID,
  label: 'Materials List',
  order: 60,
  mount: (app, el) => materialsList(app).mount(el),
  unmount: (app) => materialsList(app).unmount(),
  keyDown: (app, e) => materialsList(app).keyDown(e),
});

registerSidePanel({
  id: 'estimate',
  label: 'Estimate',
  order: 40,
  render: (app, el) => renderEstimatePanel(app, el, () => materialsList(app)),
});

registerDefaultsSection({ id: 'estimating', title: 'Estimating', order: 80, fields: (app) => settingsFields(app) });

// A selected room offers its own materials list (Chief: Calculate Materials for Room).
registerProps({
  id: 'estimating-room',
  type: 'room',
  order: 90,
  sections: (app, ref) => ({
    title: 'Materials',
    order: 90,
    fields: [{ kind: 'button', label: 'Calculate Materials for Room…', run: () => materialsList(app).open({ kind: 'room', roomId: ref.id }, 'list') }],
  }),
});

// ---------------------------------------------------------------------------
// Commands (Tools › Materials List)

const MENU = 'Tools/Materials List';

function openList(app: App, scope: Scope): void {
  materialsList(app).open(scope, 'list');
}

registerCommand({ id: 'estimating.all', label: 'Calculate Materials for All Floors…', menu: MENU, order: 10, run: (app) => openList(app, { kind: 'all' }) });
registerCommand({
  id: 'estimating.floor',
  label: 'Calculate Materials for Current Floor…',
  menu: MENU,
  order: 11,
  run: (app) => openList(app, { kind: 'level', levelId: app.levelId }),
});
registerCommand({
  id: 'estimating.selection',
  label: 'Calculate Materials From Selection…',
  menu: MENU,
  order: 12,
  enabled: (app) => app.selection.length > 0,
  run: (app) => {
    if (!app.selection.length) {
      app.ui.toast('Select something in the plan first.');
      return;
    }
    openList(app, { kind: 'selection', refs: [...app.selection] });
  },
});
registerCommand({
  id: 'estimating.room',
  label: 'Calculate Materials for Room…',
  menu: MENU,
  order: 13,
  enabled: (app) => !!selectedRoomId(app),
  run: (app) => {
    const id = selectedRoomId(app);
    if (!id) {
      app.ui.toast('Select a room first (click inside it in the plan).');
      return;
    }
    openList(app, { kind: 'room', roomId: id });
  },
});
registerCommand({
  id: 'estimating.prices',
  label: 'Price List…',
  menu: MENU,
  order: 20,
  separator: true,
  run: (app) => materialsList(app).open(undefined, 'prices'),
});
registerCommand({ id: 'estimating.export', label: 'Export Materials List…', menu: MENU, order: 21, run: (app) => exportDialog(app) });
registerCommand({ id: 'estimating.settings', label: 'Estimate Settings…', menu: MENU, order: 22, run: (app) => openSettingsDialog(app) });

/** Export without opening the list: pick a scope and a format. */
async function exportDialog(app: App): Promise<void> {
  let format = 'xls';
  let scopeValue = 'all';
  const r = await app.ui.dialog({
    title: 'Export Materials List',
    width: '420px',
    sections: [
      {
        title: 'Export',
        fields: [
          {
            kind: 'select',
            label: 'Calculate for',
            value: scopeValue,
            options: [
              { value: 'all', label: 'All floors' },
              ...app.store.data.levels.map((l) => ({ value: `level:${l.id}`, label: l.name })),
            ],
            set: (v) => (scopeValue = v),
          },
          {
            kind: 'select',
            label: 'Format',
            value: format,
            options: [
              { value: 'xls', label: 'Excel spreadsheet (.xls)' },
              { value: 'csv', label: 'CSV (comma-separated)' },
              { value: 'html', label: 'Web page (.html)' },
              { value: 'txt', label: 'Text (tab-delimited)' },
            ],
            set: (v) => (format = v),
          },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Export', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const scope: Scope = scopeValue === 'all' ? { kind: 'all' } : { kind: 'level', levelId: scopeValue.slice(6) };
  const doc = exportDoc(app, scope, listView(app, scope, listPrefs(app), ''), planName(app));
  const base = `${planName(app)} - Materials List${scope.kind === 'level' ? ` - ${scopeLabel(app, scope)}` : ''}`.replace(/[\\/:*?"<>|]+/g, ' ');
  const out: Record<string, [string, string, string]> = {
    xls: [toExcelXml(doc), 'application/vnd.ms-excel', 'Excel spreadsheet'],
    csv: ['﻿' + toDelimited(doc, ','), 'text/csv', 'CSV'],
    html: [toHtml(doc), 'text/html', 'Web page'],
    txt: ['﻿' + toDelimited(doc, '\t'), 'text/plain', 'Text'],
  };
  const [text, mime, filterName] = out[format];
  const data = app.files.isDesktop ? text : new Blob([text], { type: `${mime};charset=utf-8` });
  const saved = await app.files.save(`${base}.${format}`, data, [{ name: filterName, extensions: [format] }]);
  if (saved) app.ui.toast(`Saved ${saved.split(/[\\/]/).pop()}`, 'success');
}

registerFeature({
  id: 'estimating',
  init(app) {
    // Create the view now so it follows plan changes from the start.
    materialsList(app);
  },
});
