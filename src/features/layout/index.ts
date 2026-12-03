// Layouts like Chief Architect's: pages with a border and title block (and a
// page template, page 0, drawn on every page) holding plan views that keep
// the layer set they were sent with, linked 3D views (rendered or Plot
// Lines), scaled elevations and sections (Plot Lines), schedules wrapped
// into columns, layout tables, text and CAD objects with dimensions, arrows,
// callouts and revision clouds; Send to Layout, PDF export with a
// self-written PDF writer, printing with a page range, Print Preview,
// Drawing Sheet Setup and View > Drawing Sheet.
//
// Data: plan.layout (pages, page template, title block, revisions,
// defaults; undoable) and plan.layoutImages (pictures and logos; kept out
// of undo history). Linked views are rendered in memory (linked.ts), never
// stored in the plan.

import './layout.css';
import type { App } from '../../core/app';
import { registerCommand, registerFeature, registerHeavyKey, registerMigration, registerNormalizer, registerOverlay, registerWorkspaceView } from '../../core/registry';
import * as A from './actions';
import { currentPose } from './capture';
import { clearLayoutImageCache } from './context';
import { createDefaultSheets } from './defaults';
import * as D from './dialogs';
import { drawSheetOutline, isDrawingSheetOn, toggleDrawingSheet } from './drawing-sheet';
import { addPrintLayerSets } from './layersets';
import { clearLinked, onLinkedRendered, seedLegacy, type LinkedItem } from './linked';
import { migrateLayout, normalizeLayout } from './model';
import { currentSheet, editingMaster, editLayout, getLayout, MASTER_ID, onLayoutState, selectItem, setCurrentSheet, trackChanges } from './state';
import './tools';
import { layoutHint, layoutKeyDown, layoutTakeTool, mountLayout, refreshLayoutView, unmountLayout } from './view';

registerHeavyKey('layoutImages');

/** 3D renders found in an older file's plan.layoutImages, shown until the views update. */
let legacyRenders = new Map<string, string>();
registerMigration((d) => {
  legacyRenders = migrateLayout(d);
  // The printing layer sets construction pages use (Floor Plan, Foundation Plan, Roof Plan).
  if (Array.isArray(d.layerSets)) addPrintLayerSets(d.layerSets);
});
registerNormalizer((d) => normalizeLayout(d));

registerWorkspaceView({
  id: 'layout',
  label: 'Layout',
  order: 10,
  key: '5',
  mount: (app, el) => mountLayout(app, el),
  unmount: () => unmountLayout(),
  keyDown: (_app, e) => layoutKeyDown(e),
  takeTool: (_app, id) => layoutTakeTool(id),
  hint: () => layoutHint(),
});

/** Show the Layout workspace (for commands run from other views). */
function openLayout(app: App): void {
  if (app.layout !== 'layout') app.setLayout('layout');
}

const hasSheets = (app: App): boolean => getLayout(app).sheets.length > 0;
const inLayout = (app: App): boolean => app.layout === 'layout';
/** The active tab shows a 3D view (camera, overview, elevation, walk-through or ray trace). */
const in3d = (app: App): boolean => ['camera', 'overview', 'elevation', 'walk', 'raytrace'].includes(app.views.active.kind);

// View
registerCommand({ id: 'view.layout', label: 'Layout Sheets', menu: 'View', order: 5, key: '5', checked: (app) => app.layout === 'layout', run: (app) => app.setLayout('layout') });
registerCommand({
  id: 'view.drawingSheet',
  label: 'Drawing Sheet',
  menu: 'View',
  order: 6,
  description: 'Show the printable area of the Drawing Sheet Setup paper, at the drawing scale, on the plan.',
  checked: () => isDrawingSheetOn(),
  run: (app) => toggleDrawingSheet(app),
});
registerOverlay({ id: 'layout.drawingSheet', order: 5, draw: (app, d) => drawSheetOutline(app, d) });

// File
registerCommand({
  id: 'file.newLayout',
  label: 'New Layout',
  menu: 'File',
  order: 2,
  description: 'Open the layout: pages that hold scaled views, schedules and notes for printing.',
  run: async (app) => {
    const l = getLayout(app);
    if (l.sheets.length) {
      const r = await app.ui.dialog({
        title: 'New Layout',
        body: `This plan already has a layout with ${l.sheets.length} page${l.sheets.length === 1 ? '' : 's'}. Start a new, empty layout? (Undo brings the pages back.)`,
        buttons: [
          { id: 'open', label: 'Open Current Layout', primary: true },
          { id: 'new', label: 'New Empty Layout', danger: true },
          { id: 'cancel', label: 'Cancel' },
        ],
      });
      if (r === 'open') openLayout(app);
      if (r !== 'new') return;
      editLayout(app, (x) => {
        x.sheets = [];
        x.revisions = [];
      });
    }
    openLayout(app);
    A.addSheet(app, 'Sheet');
  },
});
registerCommand({ id: 'layout.exportPlanPdf', label: 'Plan as PDF…', menu: 'File/Export', order: 70, run: (app) => D.quickPlanDialog(app, 'pdf') });
registerCommand({
  id: 'layout.exportSheetsPdf',
  label: 'Layout Pages as PDF…',
  menu: 'File/Export',
  order: 71,
  enabled: hasSheets,
  run: (app) => D.layoutOutputDialog(app, 'pdf'),
});
registerCommand({
  id: 'layout.exportSheetPdf',
  label: 'Current Page as PDF…',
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
  run: (app) => (inLayout(app) && hasSheets(app) ? D.layoutOutputDialog(app, 'print') : D.quickPlanDialog(app, 'print')),
});
registerCommand({ id: 'file.printPreview', label: 'Print Preview', menu: 'File', order: 61, description: 'See the printed page on screen before printing.', run: (app) => D.printPreviewDialog(app) });
registerCommand({ id: 'file.drawingSheetSetup', label: 'Drawing Sheet Setup…', menu: 'File', order: 62, description: 'Paper size, orientation and drawing scale for printing.', run: (app) => D.drawingSheetSetupDialog(app) });

// Tools > Layout
const tool = (id: string, label: string, order: number, run: (app: App) => void | Promise<void>, extra: { separator?: boolean; enabled?: (app: App) => boolean; description?: string } = {}): void =>
  registerCommand({ id: `layout.${id}`, label, menu: 'Tools/Layout', order, run, ...extra });

tool('open', 'Open Layout', 600, (app) => openLayout(app));
tool('newSheet', 'Insert Page After', 601, (app) => {
  openLayout(app);
  A.addSheet(app, 'Sheet', currentSheet(app)?.id);
});
tool(
  'insertBefore',
  'Insert Page Before',
  601.5,
  (app) => {
    openLayout(app);
    const cur = currentSheet(app);
    A.addSheet(app, 'Sheet', cur && cur.id !== MASTER_ID ? cur.id : getLayout(app).sheets[0]?.id, true);
  },
  { description: 'Insert a blank page before the current page; the pages after it renumber.' },
);
tool('duplicateSheet', 'Duplicate Page', 602, (app) => {
  const s = currentSheet(app);
  if (s && s.id !== MASTER_ID) A.duplicateSheet(app, s.id);
  openLayout(app);
}, { enabled: hasSheets });
tool('deleteSheet', 'Delete Page…', 603, async (app) => {
  const s = currentSheet(app);
  openLayout(app);
  if (s && s.id !== MASTER_ID) await A.deleteSheet(app, s.id);
}, { enabled: hasSheets });
const exchange = (dir: -1 | 1) => (app: App): void => {
  const s = currentSheet(app);
  if (s && s.id !== MASTER_ID) A.moveSheet(app, s.id, dir);
  openLayout(app);
};
const canExchange = (dir: -1 | 1) => (app: App): boolean => {
  const sheets = getLayout(app).sheets;
  const i = sheets.findIndex((s) => s.id === currentSheet(app)?.id);
  return i >= 0 && i + dir >= 0 && i + dir < sheets.length;
};
tool('exchangePrev', 'Exchange With Previous Page', 603.5, exchange(-1), { enabled: canExchange(-1) });
tool('exchangeNext', 'Exchange With Next Page', 603.6, exchange(1), { enabled: canExchange(1) });
tool('changePage', 'Change Layout Page…', 603.8, (app) => D.changePageDialog(app));
tool('renumber', 'Renumber Pages', 604, (app) => A.renumberSheets(app), { enabled: hasSheets });
tool('defaultSheets', 'Create Default Pages', 605, (app) => createDefaultSheets(app), { separator: true });
tool('titleBlock', 'Edit Page Information…', 606, (app) => D.pageInfoDialog(app));
tool('editTitleBlock', 'Title Block…', 606.5, (app) => D.titleBlockDialog(app));
tool('masterPage', 'Edit Page Template (Page 0)', 607, (app) => {
  setCurrentSheet(MASTER_ID);
  openLayout(app);
}, { description: 'Page 0 holds items drawn on every page: a title block, border art, logos, general notes.' });
tool('displayOptions', 'Layout Page Display Options…', 608, (app) => D.displayOptionsDialog(app));
tool('addPlan', 'Add Plan View…', 610, (app) => D.sendPlanDialog(app), { separator: true });
tool('add3d', 'Add 3D View…', 611, (app) => {
  if (in3d(app)) return D.send3dDialog(app);
  const pose = currentPose(app);
  openLayout(app);
  return D.add3DViewDialog(app, () => pose);
});
tool('addElevation', 'Add Elevation View…', 611.5, (app) => {
  openLayout(app);
  return D.addElevationDialog(app);
}, { description: 'Exterior elevations or a saved section, to scale, as vector Plot Lines.' });
tool('addSchedule', 'Add Schedule…', 612, (app) => {
  openLayout(app);
  return D.addScheduleDialog(app);
});

function linkedOnLayout(app: App, filter: (it: LinkedItem) => boolean): string[] {
  const l = getLayout(app);
  return A.linkedItemsOf([...l.sheets.flatMap((s) => s.items), ...(l.master ?? [])])
    .filter(filter)
    .map((i) => i.id);
}
const updateAll = (filter: (it: LinkedItem) => boolean, none: string) => (app: App): Promise<void> | void => {
  const ids = linkedOnLayout(app, filter);
  if (!ids.length) app.ui.toast(none);
  else return A.updateViews(app, ids);
};
tool('refresh3d', 'Update All Views', 613, updateAll(() => true, 'There are no 3D or elevation views on the layout.'), { enabled: hasSheets });
tool('updateLive', 'Update All Live Views', 613.1, updateAll((it) => it.kind === 'view3d' && it.style !== 'lines', 'There are no live 3D views on the layout.'), { enabled: hasSheets });
tool('updatePlotLines', 'Update All Plot Line Views', 613.2, updateAll((it) => it.kind === 'elevation' || it.style === 'lines', 'There are no Plot Lines views on the layout.'), { enabled: hasSheets });
tool('addRevision', 'Add Layout Revision…', 615, (app) => D.revisionDialog(app), { enabled: hasSheets });
tool('prevSheet', 'Page Up', 620, (app) => stepSheet(app, -1), { separator: true, enabled: hasSheets });
tool('nextSheet', 'Page Down', 621, (app) => stepSheet(app, 1), { enabled: hasSheets });

function stepSheet(app: App, dir: number): void {
  const sheets = getLayout(app).sheets;
  if (editingMaster()) {
    if (dir > 0 && sheets[0]) setCurrentSheet(sheets[0].id);
  } else {
    const i = sheets.findIndex((s) => s.id === currentSheet(app)?.id);
    // Page Up from the first page goes to page 0, the page template.
    if (i === 0 && dir < 0) setCurrentSheet(MASTER_ID);
    else {
      const next = sheets[Math.max(0, Math.min(sheets.length - 1, i + dir))];
      if (next) setCurrentSheet(next.id);
    }
  }
  openLayout(app);
}

registerFeature({
  id: 'layout',
  init(app) {
    trackChanges(app);
    app.store.onChange(() => refreshLayoutView());
    app.store.onLoad(() => {
      clearLinked();
      clearLayoutImageCache();
      seedLegacy(legacyRenders);
      legacyRenders = new Map();
      setCurrentSheet(null);
      selectItem(null);
      refreshLayoutView();
    });
    // The plan open at start-up was migrated before init.
    seedLegacy(legacyRenders);
    legacyRenders = new Map();
    onLayoutState(() => refreshLayoutView());
    onLinkedRendered(() => refreshLayoutView());
  },
});
