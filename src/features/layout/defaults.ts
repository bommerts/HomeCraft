// Tools > Layout > Create Default Pages: a construction set from the plan.
// One floor plan page per floor (the printing Floor Plan layer set: no roof
// planes or pitch labels), the four exterior elevations as Plot Lines at one
// scale, a foundation plan, a roof plan and electrical plans when the plan
// has them (each with its own layer set), 3D views, and the schedules
// (door, window, room finish and every other schedule with rows; not the
// framing cut list) flowed onto as many pages as they need. Linked views
// are not rendered here: they render when a page shows them or prints.

import type { App } from '../../core/app';
import { catalog, schedules } from '../../core/registry';
import * as A from './actions';
import { framedPose } from './capture';
import { sheetFrame } from './compose';
import { addPrintLayerSets, FLOOR_PLAN_SET, FOUNDATION_PLAN_SET, ROOF_PLAN_SET } from './layersets';
import { autoNumberSheets, layoutId, newSheet, sheetNameFor, titleCase, type LayoutData, type Sheet, type View3DItem } from './model';
import { editLayout, getLayout, setCurrentSheet } from './state';

/** Schedules left off the default pages (the framing cut list belongs to the framing plan; the wall schedule is on request). */
const NOT_ON_DEFAULT_PAGES = new Set(['framing', 'wall-schedule']);
/** Schedules that lead the schedule pages, in this order. */
const FIRST = ['door-schedule', 'window-schedule', 'room-finish-schedule'];

/** Make sure the plan has the printing layer sets (Floor Plan, Foundation Plan, Roof Plan). Kept out of undo. */
export function ensurePrintLayerSets(app: App): void {
  const sets = app.store.data.layerSets;
  if (!(['floor-plan', 'foundation-plan', 'roof-plan'] as const).every((id) => sets.some((s) => s.id === id))) {
    app.store.mutateWithoutHistory((d) => {
      addPrintLayerSets(d.layerSets);
    });
  }
}

/** Is a level a foundation level (only foundation walls)? */
function isFoundationLevel(app: App, levelId: string): boolean {
  const walls = app.store.wallsOn(levelId);
  return walls.length > 0 && walls.every((w) => w.kind === 'foundation');
}

/** Levels with electrical or lighting library objects. */
function electricalLevels(app: App, levelIds: string[]): string[] {
  return levelIds.filter((lid) =>
    app.store.objectsOn(lid).some((o) => {
      const top = catalog.get(o.catalogId)?.category.split('/')[0].trim().toLowerCase();
      return top === 'electrical' || top === 'lighting';
    }),
  );
}

/** The schedules for the default pages, in order, each with "sum similar rows". */
export function defaultScheduleList(rowsOf: (id: string) => number): { id: string; sum: boolean }[] {
  const all = schedules.sorted().filter((s) => !NOT_ON_DEFAULT_PAGES.has(s.id));
  const hasFinish = all.some((s) => s.id === 'room-finish-schedule');
  const keep = all.filter((s) => {
    if (s.id === 'room-schedule') return !hasFinish;
    if (s.id === 'room-finish-schedule') return true;
    return rowsOf(s.id) > 0;
  });
  const rank = (id: string): number => {
    const i = FIRST.indexOf(id === 'room-schedule' ? 'room-finish-schedule' : id);
    return i < 0 ? FIRST.length : i;
  };
  return keep
    .map((s, i) => ({ s, i }))
    .sort((a, b) => rank(a.s.id) - rank(b.s.id) || a.i - b.i)
    .map(({ s }) => ({ id: s.id, sum: !/^room-/.test(s.id) }));
}

export async function createDefaultSheets(app: App): Promise<void> {
  const layout = getLayout(app);
  let replace = false;
  if (layout.sheets.length) {
    const r = await app.ui.dialog({
      title: 'Create Default Pages',
      body: `This layout already has ${layout.sheets.length} page${layout.sheets.length === 1 ? '' : 's'}. Add the default pages after them, or replace the existing pages?`,
      buttons: [
        { id: 'add', label: 'Add Pages', primary: true },
        { id: 'replace', label: 'Replace Pages', danger: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (r !== 'add' && r !== 'replace') return;
    replace = r === 'replace';
  }
  ensurePrintLayerSets(app);
  const sets = new Set(app.store.data.layerSets.map((s) => s.id));
  const scratch: LayoutData = { ...layout, sheets: replace ? [] : [...layout.sheets] };
  const made: Sheet[] = [];
  const page = (name: string): { s: Sheet; area: ReturnType<typeof sheetFrame>['drawable'] } => {
    const s = newSheet(scratch, name);
    scratch.sheets.push(s);
    made.push(s);
    return { s, area: sheetFrame(s.paper, s.orientation, layout.defaults).drawable };
  };
  const levels = A.drawingLevels(app);
  const floors = levels.filter((id) => !isFoundationLevel(app, id));
  const foundations = levels.filter((id) => isFoundationLevel(app, id));
  // Floor plans.
  for (const lid of floors) {
    const { s, area } = page(sheetNameFor(app.store.level(lid)?.name ?? 'Floor'));
    s.items.push(A.fitPlanItem(app, lid, area, 'auto', FLOOR_PLAN_SET));
  }
  // Exterior elevations.
  if (app.store.data.walls.length) {
    const { s, area } = page('Exterior Elevations');
    try {
      s.items.push(...A.elevationItems(app, ['front', 'back', 'left', 'right'], area, 2));
    } catch (err) {
      console.error('Elevations failed', err);
    }
  }
  // Foundation plan(s).
  for (const lid of foundations) {
    const { s, area } = page(foundations.length > 1 ? `${titleCase(app.store.level(lid)?.name ?? 'Foundation')} Plan` : 'Foundation Plan');
    const it = A.fitPlanItem(app, lid, area, 'auto', FOUNDATION_PLAN_SET);
    it.title = 'FOUNDATION PLAN';
    s.items.push(it);
  }
  // Roof plan: the highest floor with roof planes.
  const planes = app.store.data.roofPlanes ?? [];
  if (planes.length) {
    const order = app.store.data.levels.map((l) => l.id);
    const top = planes.map((p) => p.levelId).sort((a, b) => order.indexOf(b) - order.indexOf(a))[0];
    if (top && app.store.level(top)) {
      const { s, area } = page('Roof Plan');
      const it = A.fitPlanItem(app, top, area, 'auto', ROOF_PLAN_SET);
      it.title = 'ROOF PLAN';
      s.items.push(it);
    }
  }
  // Electrical plans.
  if (sets.has('electrical-plan')) {
    for (const lid of electricalLevels(app, floors)) {
      const name = app.store.level(lid)?.name ?? 'Floor';
      const { s, area } = page(`${sheetNameFor(name).replace(/ Plan$/, '')} Electrical Plan`);
      const it = A.fitPlanItem(app, lid, area, 'auto', 'electrical-plan');
      it.title = `${it.title.replace(/ PLAN$/, '')} ELECTRICAL PLAN`;
      s.items.push(it);
    }
  }
  // 3D views: saved perspective cameras (up to four), else front and rear perspectives.
  {
    const { s, area } = page('3D Views');
    const cams = (app.store.data.cameras ?? []).filter((c) => c.kind === 'perspective').slice(0, 4);
    const n = cams.length || 2;
    const cols = n === 1 ? 1 : 2;
    const rows = Math.ceil(n / cols);
    const gap = 0.5;
    const cellW = (area.w - gap * (cols - 1)) / cols;
    const cellH = (area.h - (gap + A.LABEL_SPACE) * rows + gap) / rows;
    const w = Math.min(cellW, cellH * 1.5);
    const h = Math.min(cellH, w / 1.5);
    const totalW = cols * w + (cols - 1) * gap;
    const totalH = rows * (h + A.LABEL_SPACE) + (rows - 1) * gap;
    for (let i = 0; i < n; i++) {
      const c = i % cols;
      const r = Math.floor(i / cols);
      const cam = cams[i];
      const side = i === 0 ? 'front' : 'rear';
      const it: View3DItem = {
        id: layoutId('it'),
        kind: 'view3d',
        x: area.x + (area.w - totalW) / 2 + c * (w + gap),
        y: area.y + (area.h - totalH) / 2 + r * (h + A.LABEL_SPACE + gap),
        w,
        h,
        title: cam ? cam.name.toUpperCase() : side === 'front' ? 'FRONT PERSPECTIVE' : 'REAR PERSPECTIVE',
        showTitle: true,
        border: true,
        ...(cam ? { cameraId: cam.id } : { pose: framedPose(app, w / h, side) }),
      };
      s.items.push(it);
    }
  }
  // Schedules, flowed onto as many pages as they need.
  {
    const probe = newSheet(scratch, 'Schedules');
    const area = sheetFrame(probe.paper, probe.orientation, layout.defaults).drawable;
    const font = A.scheduleFontFor(probe);
    const list = defaultScheduleList((id) => A.scheduleRowCount(app, id));
    const pages = A.flowScheduleItems(app, list, area, font);
    pages.forEach((items, i) => {
      const { s } = page(i === 0 ? 'Schedules' : 'Schedules (continued)');
      s.items.push(...items);
    });
  }
  editLayout(app, (l) => {
    l.sheets = replace ? made : [...l.sheets, ...made];
    autoNumberSheets(l.sheets);
  });
  setCurrentSheet(made[0]?.id ?? null);
  if (app.layout !== 'layout') app.setLayout('layout');
  app.ui.toast(`Created ${made.length} pages`, 'success');
}
