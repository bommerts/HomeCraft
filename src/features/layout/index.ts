// Printable plans: the Layout workspace (sheets with a border and title
// block holding scaled plan views, rendered 3D views, schedules, text,
// images, lines and boxes), PDF export with a self-written PDF writer,
// printing, and File > Export > Plan as PDF for a quick single-floor print.
//
// Data: plan.layout (sheets, title block, defaults; undoable) and
// plan.layoutImages (rendered 3D views and logos; kept out of undo history).

import './layout.css';
import type { App } from '../../core/app';
import { registerCommand, registerFeature, registerHeavyKey, registerMigration, registerNormalizer, registerWorkspaceView } from '../../core/registry';
import * as A from './actions';
import { currentPose } from './capture';
import { migrateLayout, normalizeLayout } from './model';
import { currentSheet, getLayout, onLayoutState, selectItem, setCurrentSheet, trackChanges } from './state';
import { layoutKeyDown, mountLayout, refreshLayoutView, unmountLayout } from './view';

registerHeavyKey('layoutImages');
registerMigration((d) => migrateLayout(d));
registerNormalizer((d) => normalizeLayout(d));

registerWorkspaceView({
  id: 'layout',
  label: 'Layout',
  order: 10,
  key: '5',
  mount: (app, el) => mountLayout(app, el),
  unmount: () => unmountLayout(),
  keyDown: (_app, e) => layoutKeyDown(e),
});

/** Show the Layout workspace (for commands run from other views). */
function openLayout(app: App): void {
  if (app.layout !== 'layout') app.setLayout('layout');
}

const hasSheets = (app: App): boolean => getLayout(app).sheets.length > 0;

// View
registerCommand({ id: 'view.layout', label: 'Layout Sheets', menu: 'View', order: 5, key: '5', checked: (app) => app.layout === 'layout', run: (app) => app.setLayout('layout') });

// File
registerCommand({ id: 'layout.exportPlanPdf', label: 'Plan as PDF…', menu: 'File/Export', order: 70, run: (app) => A.quickPlanDialog(app, 'pdf') });
registerCommand({
  id: 'layout.exportSheetsPdf',
  label: 'Layout Sheets as PDF…',
  menu: 'File/Export',
  order: 71,
  enabled: hasSheets,
  run: (app) => exportPdfDialog(app),
});

/** File > Export > Export PDF on a layout: one dialog, All Pages or Current Page. */
async function exportPdfDialog(app: App): Promise<void> {
  const sheets = getLayout(app).sheets;
  const cur = currentSheet(app);
  const r = await app.ui.dialog({
    title: 'Export PDF',
    body: 'Which pages of the layout should go into the PDF?',
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      ...(cur ? [{ id: 'one', label: `Current Page (${cur.number})` }] : []),
      { id: 'all', label: `All Pages (${sheets.length})`, primary: true },
    ],
  });
  if (r === 'all') await A.exportPdf(app, sheets, getLayout(app).titleBlock.project || 'Plans');
  else if (r === 'one' && cur) await A.exportPdf(app, [cur], `${cur.number} ${cur.name}`);
}
registerCommand({
  id: 'layout.exportSheetPdf',
  label: 'Current Sheet as PDF…',
  menu: 'File/Export',
  order: 72,
  enabled: hasSheets,
  run: (app) => {
    const s = currentSheet(app);
    if (s) return A.exportPdf(app, [s], `${s.number} ${s.name}`);
  },
});
registerCommand({
  id: 'layout.print',
  label: 'Print…',
  menu: 'File',
  order: 60,
  separator: true,
  run: (app) => printDialog(app),
});

async function printDialog(app: App): Promise<void> {
  const sheets = getLayout(app).sheets;
  if (!sheets.length) {
    await A.quickPlanDialog(app, 'print');
    return;
  }
  const cur = currentSheet(app);
  const r = await app.ui.dialog({
    title: 'Print',
    body: 'What would you like to print? Sheets print at their paper size; choose the matching paper in the print dialog.',
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'plan', label: 'Floor Plan Only…' },
      ...(cur ? [{ id: 'one', label: `Sheet ${cur.number}` }] : []),
      { id: 'all', label: `All Sheets (${sheets.length})`, primary: true },
    ],
  });
  if (r === 'all') await A.printSheets(app, sheets, getLayout(app).titleBlock.project || 'Plans');
  else if (r === 'one' && cur) await A.printSheets(app, [cur], `${cur.number} ${cur.name}`);
  else if (r === 'plan') await A.quickPlanDialog(app, 'print');
}

// Tools > Layout
const tool = (id: string, label: string, order: number, run: (app: App) => void | Promise<void>, extra: { separator?: boolean; enabled?: (app: App) => boolean } = {}): void =>
  registerCommand({ id: `layout.${id}`, label, menu: 'Tools/Layout', order, run, ...extra });

tool('open', 'Open Layout', 600, (app) => openLayout(app));
tool('newSheet', 'New Sheet', 601, (app) => {
  openLayout(app);
  A.addSheet(app, 'Sheet', currentSheet(app)?.id);
});
tool('duplicateSheet', 'Duplicate Sheet', 602, (app) => {
  const s = currentSheet(app);
  if (s) A.duplicateSheet(app, s.id);
  openLayout(app);
}, { enabled: hasSheets });
tool('deleteSheet', 'Delete Sheet…', 603, async (app) => {
  const s = currentSheet(app);
  openLayout(app);
  if (s) await A.deleteSheet(app, s.id);
}, { enabled: hasSheets });
tool('renumber', 'Renumber Sheets', 604, (app) => A.renumberSheets(app), { enabled: hasSheets });
tool('defaultSheets', 'Create Default Sheets', 605, (app) => A.createDefaultSheets(app), { separator: true });
tool('titleBlock', 'Title Block…', 606, (app) => A.titleBlockDialog(app));
tool('addPlan', 'Add Plan View…', 610, (app) => {
  openLayout(app);
  return A.addPlanViewDialog(app);
}, { separator: true });
tool('add3d', 'Add 3D View…', 611, (app) => {
  const pose = currentPose(app);
  openLayout(app);
  return A.add3DViewDialog(app, () => pose);
});
tool('addSchedule', 'Add Schedule…', 612, (app) => {
  openLayout(app);
  return A.addScheduleDialog(app);
});
tool(
  'refresh3d',
  'Refresh 3D Views',
  613,
  (app) => {
    const ids = getLayout(app)
      .sheets.flatMap((s) => s.items)
      .filter((i) => i.kind === 'view3d')
      .map((i) => i.id);
    if (!ids.length) app.ui.toast('There are no 3D views on the sheets.');
    else return A.refreshViews(app, ids);
  },
  { enabled: hasSheets },
);
tool('prevSheet', 'Previous Sheet', 620, (app) => stepSheet(app, -1), { separator: true, enabled: hasSheets });
tool('nextSheet', 'Next Sheet', 621, (app) => stepSheet(app, 1), { enabled: hasSheets });

function stepSheet(app: App, dir: number): void {
  const sheets = getLayout(app).sheets;
  const i = sheets.findIndex((s) => s.id === currentSheet(app)?.id);
  const next = sheets[Math.max(0, Math.min(sheets.length - 1, i + dir))];
  if (next) setCurrentSheet(next.id);
  openLayout(app);
}

registerFeature({
  id: 'layout',
  init(app) {
    trackChanges(app);
    app.store.onChange(() => refreshLayoutView());
    app.store.onLoad(() => {
      setCurrentSheet(null);
      selectItem(null);
      refreshLayoutView();
    });
    onLayoutState(() => refreshLayoutView());
  },
});
