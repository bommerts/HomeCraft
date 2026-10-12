// Materials lists and cost estimating (Chief Architect's Tools › Materials
// List): collects lines from every registered estimator plus this feature's
// own (flooring, paint and primer, ceiling drywall and finishes, and counts of
// furniture, decor, appliances, plumbing fixtures, fireplaces, outdoor and
// structural library objects), maps them onto Chief's categories, prices
// them from the plan, the user's Master List and a built-in 2026 price list,
// and shows them in a live Materials List view (saved lists and Reports,
// Materials List Management, the Specification dialog), an Estimate side
// panel and CSV / Excel XML / HTML exports.

import './estimating.css';
import type { App } from '../../core/app';
import {
  commands,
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
import { exportDoc, listPrefs, listView, scopeLabel, selectedRoomId } from './estimate';
import { toDelimited, toExcelXml, toHtml } from './export';
import { openManagement } from './manage';
import { sanitizeCosts, sanitizeManualRow, sanitizeSavedList } from './master';
import { renderEstimatePanel } from './panel';
import { openSpecDialog } from './spec-dialog';
import { ceilingLines, flooringLines, objectLines, OWN_ESTIMATORS, paintLines } from './takeoff';
import type { EstimateSettings, ManualRow, SavedList } from './types';
import { MaterialsListView, planName, settingsFields, VIEW_ID } from './view';

// ---------------------------------------------------------------------------
// Data

const finiteNum = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v);

/** Keep the estimating data well-formed when a plan is opened. */
registerMigration((d) => {
  const costs = sanitizeCosts(d.costs as unknown);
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
  const rows = Array.isArray(d.materialsListRows) ? (d.materialsListRows as unknown[]).map(sanitizeManualRow).filter((r): r is ManualRow => !!r) : [];
  if (rows.length) d.materialsListRows = rows;
  else delete d.materialsListRows;
  const lists = Array.isArray(d.materialsLists) ? (d.materialsLists as unknown[]).map(sanitizeSavedList).filter((l): l is SavedList => !!l) : [];
  if (lists.length) d.materialsLists = lists;
  else delete d.materialsLists;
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

/** The Materials List tab is showing a list. */
const listShowing = (app: App): boolean => app.layout === VIEW_ID && materialsList(app).tab === 'list';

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
  label: 'Master List…',
  menu: MENU,
  order: 20,
  separator: true,
  run: (app) => materialsList(app).open(undefined, 'master'),
});
registerCommand({ id: 'estimating.settings', label: 'Materials List Management…', menu: MENU, order: 21, run: (app) => openManagement(app, materialsList(app)) });
registerCommand({
  id: 'estimating.report',
  label: 'Generate a Report…',
  menu: MENU,
  order: 23,
  enabled: (app) => listShowing(app) && !materialsList(app).source.report,
  run: (app) => void materialsList(app).generateReport(),
});
registerCommand({
  id: 'estimating.fromMaster',
  label: 'Update From Master List',
  menu: MENU,
  order: 30,
  separator: true,
  enabled: (app) => listShowing(app) && !materialsList(app).source.report,
  run: (app) => materialsList(app).fromMaster(),
});
registerCommand({
  id: 'estimating.toMaster',
  label: 'Update to Master List',
  menu: MENU,
  order: 31,
  enabled: listShowing,
  run: (app) => void materialsList(app).toMaster(),
});
registerCommand({ id: 'estimating.export', label: 'Export Materials List…', menu: MENU, order: 40, run: (app) => exportDialog(app) });

/** Export: the list shown, or pick a scope and a format. */
async function exportDialog(app: App): Promise<void> {
  const v = materialsList(app);
  const showing = listShowing(app);
  let format = 'xls';
  let scopeValue = showing ? 'shown' : 'all';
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
              ...(showing ? [{ value: 'shown', label: `The list shown (${v.title})` }] : []),
              { value: 'all', label: 'All floors' },
              ...app.store.data.levels.map((l) => ({ value: `level:${l.id}`, label: l.name })),
            ],
            set: (val) => (scopeValue = val),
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
            set: (val) => (format = val),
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
  const src = scopeValue === 'shown' ? v.source : { scope: (scopeValue === 'all' ? { kind: 'all' } : { kind: 'level', levelId: scopeValue.slice(6) }) as Scope, spec: v.source.spec };
  const label = src.report ? `${src.report.name} (Report)` : scopeLabel(app, src.scope);
  const doc = exportDoc(app, label, listView(app, src, listPrefs(app), scopeValue === 'shown' ? v.query : ''), planName(app), src.spec, src.report ? 'Materials List Report' : 'Materials List');
  const name = scopeValue === 'shown' ? v.title : src.scope.kind === 'level' ? `Materials List - ${scopeLabel(app, src.scope)}` : 'Materials List';
  const base = `${planName(app)} - ${name}`.replace(/[\\/:*?"<>|]+/g, ' ');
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

/**
 * Tools › Active View › Edit Active View / Save Active View act on the
 * Materials List while it is the active view (Chief opens its Materials
 * List Specification dialog and saves the list); in other views they keep
 * doing whatever another feature registered for them.
 */
function activeViewCommand(id: string, label: string, run: (app: App) => void): void {
  const prev = commands.get(id);
  registerCommand({
    ...(prev ?? { menu: 'Tools/Active View' }),
    id,
    label: prev?.label ?? label,
    enabled: (app) => listShowing(app) || (prev ? (prev.enabled ? prev.enabled(app) : true) : false),
    run: (app) => (listShowing(app) ? run(app) : prev?.run(app)),
  });
}

registerFeature({
  id: 'estimating',
  init(app) {
    // Create the view now so it follows plan changes from the start.
    materialsList(app);
    activeViewCommand('view.editActive', 'Edit Active View…', (a) => openSpecDialog(a, materialsList(a)));
    activeViewCommand('view.saveActive', 'Save Active View', (a) => {
      const v = materialsList(a);
      const s = v.saved;
      // A saved list keeps its specification and Report edits as they are made (each an undo step).
      if (s) a.ui.toast(`“${s.name}” is saved with the plan.`, 'success');
      else void v.saveAs();
    });
  },
});
