// Layout operations shared by the Layout workspace, menu commands and the
// Schedules feature: sheets, fitting plan views, the default sheet set, 3D
// view rendering, PDF export, printing and the layout dialogs.

import type { App } from '../../core/app';
import { primBounds } from '../../core/drawing';
import { schedules, type Field } from '../../core/registry';
import { isMetric } from '../../core/units';
import type { SavedCamera } from '../../core/shared';
import { fileSafe } from '../schedules/table';
import { framedPose, poseOfCamera, renderPose, renderSize, toJpegDataUrl } from './capture';
import { composeSchedule, composeSheet, sheetElements, sheetFrame, type ComposedSheet } from './compose';
import { composeContext, scheduleTable } from './context';
import { rectsOverlap, type El, type Rect } from './elements';
import { isJpegDataUrl } from './images';
import {
  layoutId,
  newSheet,
  planTitleFor,
  sheetNameFor,
  type CameraPose,
  type LayoutData,
  type LayoutDefaults,
  type PlanViewItem,
  type ScheduleItem,
  type Sheet,
  type SheetItem,
  type StripPos,
  type TitleBlock,
  type View3DItem,
} from './model';
import { PAPERS, SCALES, fitScale, scaleById, sheetSize, zoomForScale, type Orientation, type PaperId } from './paper';
import { browserDeflate, buildPdf } from './pdf';
import { currentSheet, editLayout, findItem, getLayout, selectItem, setCurrentSheet, setLayoutImage } from './state';
import { svgDocument } from './svg';

export const LABEL_SPACE = 0.7;

// ---------------------------------------------------------------------------
// Plan extents and fitting

export interface Extent {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

/** The drawn extent of a level (print display list, without text), with fallbacks. */
export function planExtent(app: App, levelId: string): Extent {
  let b: Extent | null = null;
  try {
    const prims = app.editor.buildDisplayList(levelId, { print: true, zoom: zoomForScale(1 / 48) });
    b = primBounds(prims.filter((p) => p.k !== 'text'));
  } catch (err) {
    console.error(err);
  }
  if (!b) {
    const walls = app.store.wallsOn(levelId).length ? app.store.wallsOn(levelId) : app.store.data.walls;
    if (walls.length) b = primBounds(walls.map((w) => ({ k: 'poly' as const, pts: [w.a, w.b], layer: 'x' })));
  }
  return b ?? { minX: 0, minY: 0, maxX: 480, maxY: 360 };
}

/** A plan view of a level fitted into an area of a sheet (leaving room for its title below). */
export function fitPlanItem(app: App, levelId: string, area: Rect, scaleId: string | 'auto' = 'auto', layerSetId?: string): PlanViewItem {
  const ext = planExtent(app, levelId);
  const ew = Math.max(ext.maxX - ext.minX, 12);
  const eh = Math.max(ext.maxY - ext.minY, 12);
  const availW = area.w;
  const availH = Math.max(1, area.h - LABEL_SPACE);
  const margin = 0.3;
  const metric = isMetric();
  const sc = scaleId === 'auto' ? fitScale(ew, eh, availW - 2 * margin, availH - 2 * margin, { metric, max: metric ? '1:50' : '1/4' }) : scaleById(scaleId);
  const w = Math.min(availW, ew * sc.ratio + 2 * margin);
  const h = Math.min(availH, eh * sc.ratio + 2 * margin);
  const level = app.store.level(levelId);
  return {
    id: layoutId('it'),
    kind: 'plan',
    levelId,
    scale: sc.id,
    cx: (ext.minX + ext.maxX) / 2,
    cy: (ext.minY + ext.maxY) / 2,
    ...(layerSetId ? { layerSetId } : {}),
    x: area.x + (area.w - w) / 2,
    y: area.y + (availH - h) / 2,
    w,
    h,
    title: planTitleFor(level?.name ?? 'Floor'),
    showTitle: true,
  };
}

/** Refit an existing plan view: largest scale that fits its frame, centred on its floor. */
export function refitPlanView(app: App, id: string): void {
  editLayout(app, (layout) => {
    const f = findItem(layout, id);
    if (!f || f.item.kind !== 'plan') return;
    const it = f.item;
    const ext = planExtent(app, it.levelId);
    const metric = scaleById(it.scale).metric;
    const sc = fitScale(Math.max(ext.maxX - ext.minX, 12), Math.max(ext.maxY - ext.minY, 12), it.w - 0.4, it.h - 0.4, { metric });
    it.scale = sc.id;
    it.cx = (ext.minX + ext.maxX) / 2;
    it.cy = (ext.minY + ext.maxY) / 2;
  });
}

export function centerPlanView(app: App, id: string): void {
  editLayout(app, (layout) => {
    const f = findItem(layout, id);
    if (!f || f.item.kind !== 'plan') return;
    const ext = planExtent(app, f.item.levelId);
    f.item.cx = (ext.minX + ext.maxX) / 2;
    f.item.cy = (ext.minY + ext.maxY) / 2;
  });
}

/** The drawable area of a sheet. */
export function drawableOf(app: App, sheet: Pick<Sheet, 'paper' | 'orientation'>): Rect {
  return sheetFrame(sheet.paper, sheet.orientation, getLayout(app).defaults).drawable;
}

// ---------------------------------------------------------------------------
// Sheets

/** The current sheet, creating a blank one if the plan has none. Returns its id. */
export function ensureSheet(app: App, name = 'Sheet'): string {
  const cur = currentSheet(app);
  if (cur) return cur.id;
  let id = '';
  editLayout(app, (layout) => {
    const s = newSheet(layout, name);
    layout.sheets.push(s);
    id = s.id;
  });
  setCurrentSheet(id);
  return id;
}

export function addSheet(app: App, name = 'Sheet', afterId?: string): string {
  let id = '';
  editLayout(app, (layout) => {
    const cur = layout.sheets.find((s) => s.id === afterId);
    const s = newSheet(layout, name);
    if (cur) {
      s.paper = cur.paper;
      s.orientation = cur.orientation;
    }
    const at = cur ? layout.sheets.indexOf(cur) + 1 : layout.sheets.length;
    layout.sheets.splice(at, 0, s);
    id = s.id;
  });
  setCurrentSheet(id);
  return id;
}

/** Deep copy of an item with new ids (images are copied so each can be refreshed alone). */
export function cloneItem(app: App, it: SheetItem, dx = 0, dy = 0): SheetItem {
  const copy = JSON.parse(JSON.stringify(it)) as SheetItem;
  copy.id = layoutId('it');
  copy.x += dx;
  copy.y += dy;
  if ((copy.kind === 'view3d' || copy.kind === 'image') && copy.imageId) {
    const src = app.store.data.layoutImages?.[copy.imageId];
    copy.imageId = layoutId('img');
    if (src) setLayoutImage(app, copy.imageId, src);
  }
  return copy;
}

export function duplicateSheet(app: App, id: string): void {
  const src = getLayout(app).sheets.find((s) => s.id === id);
  if (!src) return;
  const items = src.items.map((it) => cloneItem(app, it));
  let newId = '';
  editLayout(app, (layout) => {
    const s = newSheet(layout, `${src.name} (copy)`);
    s.paper = src.paper;
    s.orientation = src.orientation;
    s.items = items;
    layout.sheets.splice(layout.sheets.findIndex((x) => x.id === id) + 1, 0, s);
    newId = s.id;
  });
  setCurrentSheet(newId);
}

export async function deleteSheet(app: App, id: string): Promise<void> {
  const layout = getLayout(app);
  const s = layout.sheets.find((x) => x.id === id);
  if (!s) return;
  if (s.items.length && !(await app.ui.confirm(`Delete sheet ${s.number} "${s.name}" and everything on it?`, 'Delete Sheet'))) return;
  const i = layout.sheets.indexOf(s);
  editLayout(app, (l) => {
    l.sheets = l.sheets.filter((x) => x.id !== id);
  });
  const left = getLayout(app).sheets;
  setCurrentSheet(left[Math.min(i, left.length - 1)]?.id ?? null);
}

/**
 * Change a sheet's paper and/or orientation, keeping its items on the page:
 * frames larger than the new drawing area shrink (plan views refit their
 * scale), and items are moved back inside the area.
 */
export function setSheetPaper(app: App, sheetId: string, paper?: PaperId, orientation?: Orientation, allSheets = false): void {
  const defaults = getLayout(app).defaults;
  const extents = new Map<string, Extent>();
  const extentOf = (levelId: string): Extent => {
    let e = extents.get(levelId);
    if (!e) extents.set(levelId, (e = planExtent(app, levelId)));
    return e;
  };
  editLayout(app, (l) => {
    for (const s of l.sheets) {
      if (!allSheets && s.id !== sheetId) continue;
      if (paper) s.paper = paper;
      if (orientation) s.orientation = orientation;
      const area = sheetFrame(s.paper, s.orientation, defaults).drawable;
      for (const it of s.items) {
        if (it.kind === 'line') {
          const x0 = Math.min(it.x, it.x + it.w);
          const y0 = Math.min(it.y, it.y + it.h);
          it.x += clampShift(x0, Math.abs(it.w), area.x, area.w);
          it.y += clampShift(y0, Math.abs(it.h), area.y, area.h);
          continue;
        }
        const maxH = it.kind === 'plan' || it.kind === 'view3d' ? area.h - LABEL_SPACE : area.h;
        if (it.w > area.w || it.h > maxH) {
          const k = Math.min(area.w / it.w, maxH / it.h);
          if (it.kind === 'image' || it.kind === 'view3d') {
            it.w *= k;
            it.h *= k;
          } else {
            it.w = Math.min(it.w, area.w);
            if (it.kind !== 'schedule' && it.kind !== 'text') it.h = Math.min(it.h, maxH);
          }
          if (it.kind === 'plan') {
            const e = extentOf(it.levelId);
            const sc = fitScale(Math.max(e.maxX - e.minX, 12), Math.max(e.maxY - e.minY, 12), it.w - 0.4, it.h - 0.4, { metric: scaleById(it.scale).metric });
            it.scale = sc.id;
            it.cx = (e.minX + e.maxX) / 2;
            it.cy = (e.minY + e.maxY) / 2;
          }
        }
        it.x += clampShift(it.x, it.w, area.x, area.w);
        it.y += clampShift(it.y, it.kind === 'plan' || it.kind === 'view3d' ? it.h + LABEL_SPACE : it.h, area.y, area.h);
      }
    }
    if (allSheets) {
      if (paper) l.defaults.paper = paper;
      if (orientation) l.defaults.orientation = orientation;
    }
  });
}

/** How far to move a span [v, v + size] to bring it inside [lo, lo + len] (0 if it already is). */
function clampShift(v: number, size: number, lo: number, len: number): number {
  if (size >= len) return lo - v;
  if (v < lo) return lo - v;
  if (v + size > lo + len) return lo + len - (v + size);
  return 0;
}

/** Number the sheets in order: A-1, A-2... (keeping the first sheet's letter prefix). */
export function renumberSheets(app: App): void {
  editLayout(app, (l) => {
    const m = /^([A-Za-z]+)\s*-?/.exec(l.sheets[0]?.number ?? '');
    const prefix = m ? m[1].toUpperCase() : 'A';
    l.sheets.forEach((s, i) => (s.number = `${prefix}-${i + 1}`));
  });
}

export function moveSheet(app: App, id: string, dir: -1 | 1): void {
  editLayout(app, (l) => {
    const i = l.sheets.findIndex((s) => s.id === id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= l.sheets.length) return;
    [l.sheets[i], l.sheets[j]] = [l.sheets[j], l.sheets[i]];
  });
}

/** Add an item to a sheet (default: the current one) and select it. */
export function addItem(app: App, item: SheetItem, sheetId?: string): void {
  const sid = sheetId ?? ensureSheet(app);
  editLayout(app, (l) => {
    l.sheets.find((s) => s.id === sid)?.items.push(item);
  });
  setCurrentSheet(sid);
  selectItem(item.id);
}

/** A free spot for a w × h item in an area (scans rows), avoiding the given rects. */
export function freeSpot(area: Rect, w: number, h: number, taken: Rect[]): { x: number; y: number } {
  const step = 0.25;
  for (let y = area.y; y + h <= area.y + area.h + 1e-6; y += step) {
    for (let x = area.x; x + w <= area.x + area.w + 1e-6; x += step) {
      const r = { x: x - 0.05, y: y - 0.05, w: w + 0.1, h: h + 0.1 };
      if (!taken.some((t) => rectsOverlap(r, t))) return { x, y };
    }
  }
  return { x: area.x, y: area.y };
}

function takenRects(app: App, sheet: Sheet): Rect[] {
  const c = composeSheet(composeContext(app, { screen: true }), sheet, 1, 1);
  return c.groups.filter((g) => g.id !== '__frame').map((g) => g.extent);
}

// ---------------------------------------------------------------------------
// 3D views

let renderQueue: Promise<void> = Promise.resolve();

/** Pose and section clip used to render a 3D view item. */
function poseFor(app: App, it: View3DItem): { pose: CameraPose; clip?: SavedCamera['clip'] } {
  if (it.cameraId) {
    const cam = (app.store.data.cameras ?? []).find((c) => c.id === it.cameraId);
    if (cam) return { pose: poseOfCamera(cam), clip: cam.clip ?? undefined };
  }
  return { pose: it.pose ?? framedPose(app, it.w / Math.max(it.h, 0.1)) };
}

/** Render (or re-render) 3D view items at print resolution. Renders run one at a time. */
export function refreshViews(app: App, ids: string[], opts: { quiet?: boolean } = {}): Promise<void> {
  const run = async (): Promise<void> => {
    let done = 0;
    for (const id of ids) {
      const f = findItem(getLayout(app), id);
      if (!f || f.item.kind !== 'view3d') continue;
      const it = f.item;
      if (!opts.quiet && done === 0) app.ui.toast(ids.length > 1 ? `Rendering ${ids.length} 3D views…` : 'Rendering 3D view…');
      // Let the toast paint before the (synchronous) render.
      await new Promise((r) => setTimeout(r, 30));
      const { pose, clip } = poseFor(app, it);
      const size = renderSize(Math.abs(it.w), Math.abs(it.h));
      let url: string;
      try {
        url = renderPose(app, pose, size.w, size.h, clip);
      } catch (err) {
        console.error('3D view render failed', err);
        app.ui.toast('The 3D view could not be rendered.', 'error');
        continue;
      }
      const imageId = it.imageId ?? layoutId('img');
      setLayoutImage(app, imageId, url);
      if (!it.imageId || (!it.cameraId && !it.pose)) {
        editLayout(app, (l) => {
          const g = findItem(l, id);
          if (g && g.item.kind === 'view3d') {
            g.item.imageId = imageId;
            if (!g.item.cameraId && !g.item.pose) g.item.pose = pose;
          }
        });
      }
      done += 1;
    }
  };
  renderQueue = renderQueue.then(run, run);
  return renderQueue;
}

/** Capture the live 3D view's camera into a view item and render it. */
export async function useCurrent3DView(app: App, id: string, current: CameraPose): Promise<void> {
  editLayout(app, (l) => {
    const f = findItem(l, id);
    if (f && f.item.kind === 'view3d') {
      f.item.cameraId = null;
      f.item.pose = current;
    }
  });
  await refreshViews(app, [id]);
}

/**
 * Move a new view into free space on its sheet, shrinking it (keeping its
 * proportions) when it doesn't fit; it stays where it is if nothing is free.
 */
export function placeInFreeSpace(it: View3DItem, area: Rect, taken: Rect[]): void {
  if (!taken.length) return;
  const aspect = it.w / it.h;
  for (const f of [1, 0.75, 0.55, 0.4]) {
    const w = it.w * f;
    const h = w / aspect;
    const at = freeSpot(area, w, h + LABEL_SPACE, taken);
    const r = { x: at.x, y: at.y, w, h: h + LABEL_SPACE };
    if (!taken.some((t) => rectsOverlap({ x: r.x - 0.05, y: r.y - 0.05, w: r.w + 0.1, h: r.h + 0.1 }, t))) {
      Object.assign(it, { x: at.x, y: at.y, w, h });
      return;
    }
  }
}

export function new3DItem(area: Rect, pose: CameraPose | null, cameraId: string | null, title: string): View3DItem {
  const w = Math.min(area.w, Math.max(4, area.w * 0.62));
  const h = Math.min(area.h - LABEL_SPACE, w * 0.66);
  return {
    id: layoutId('it'),
    kind: 'view3d',
    x: area.x + (area.w - w) / 2,
    y: area.y + (area.h - LABEL_SPACE - h) / 2,
    w,
    h,
    ...(cameraId ? { cameraId } : {}),
    ...(pose ? { pose } : {}),
    title,
    showTitle: true,
    border: true,
  };
}

// ---------------------------------------------------------------------------
// Schedules

export function scheduleFontFor(sheet: Pick<Sheet, 'paper' | 'orientation'>): number {
  const { w, h } = sheetSize(sheet.paper, sheet.orientation);
  return Math.max(w, h) >= 30 ? 10 : Math.max(w, h) >= 22 ? 9 : 7;
}

/** A schedule item sized to its table. */
export function newScheduleItem(app: App, scheduleId: string, sumSimilar: boolean, fontSize: number, maxW: number): ScheduleItem {
  const table = scheduleTable(app, scheduleId, sumSimilar);
  const probe = composeSchedule(table, { w: 1, fontSize, showTitle: true });
  const w = Math.min(maxW, Math.max(2, probe.naturalWidth));
  const real = composeSchedule(table, { w, fontSize, showTitle: true });
  return { id: layoutId('it'), kind: 'schedule', scheduleId, sumSimilar, fontSize, showTitle: true, x: 0, y: 0, w, h: real.height };
}

/** Put a schedule on the current sheet (creating one if needed) and show it. */
export function placeSchedule(app: App, scheduleId: string, sumSimilar: boolean): void {
  const sid = ensureSheet(app, 'Schedules');
  const sheet = getLayout(app).sheets.find((s) => s.id === sid)!;
  const area = drawableOf(app, sheet);
  const it = newScheduleItem(app, scheduleId, sumSimilar, scheduleFontFor(sheet), area.w);
  const at = freeSpot(area, it.w, it.h, takenRects(app, sheet));
  it.x = at.x;
  it.y = at.y;
  addItem(app, it, sid);
  if (app.layout !== 'layout') app.setLayout('layout');
}

/** Lay schedule tables out in columns inside an area. */
function scheduleColumn(app: App, ids: { id: string; sum: boolean }[], area: Rect, fontSize: number): ScheduleItem[] {
  const out: ScheduleItem[] = [];
  const gap = 0.45;
  let x = area.x;
  let y = area.y;
  let colW = 0;
  for (const { id, sum } of ids) {
    const it = newScheduleItem(app, id, sum, fontSize, area.w);
    if (y > area.y && y + it.h > area.y + area.h) {
      x += colW + gap;
      y = area.y;
      colW = 0;
    }
    it.x = x;
    it.y = y;
    y += it.h + gap;
    colW = Math.max(colW, it.w);
    out.push(it);
  }
  return out;
}

// ---------------------------------------------------------------------------
// Default sheets

/** Floors with walls (bottom to top: floors first, then basements); at least one. */
function drawingLevels(app: App): string[] {
  const levels = app.store.data.levels;
  const used = levels.filter((l) => app.store.wallsOn(l.id).length > 0);
  const list = used.length ? used : [levels.find((l) => l.kind === 'floor') ?? levels[0]];
  return [...list.filter((l) => l.kind === 'floor'), ...list.filter((l) => l.kind !== 'floor')].map((l) => l.id);
}

export async function createDefaultSheets(app: App): Promise<void> {
  const layout = getLayout(app);
  let replace = false;
  if (layout.sheets.length) {
    const r = await app.ui.dialog({
      title: 'Create Default Sheets',
      body: `This plan already has ${layout.sheets.length} sheet${layout.sheets.length === 1 ? '' : 's'}. Add the default sheets after them, or replace the existing sheets?`,
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'replace', label: 'Replace Sheets', danger: true },
        { id: 'add', label: 'Add Sheets', primary: true },
      ],
    });
    if (r !== 'add' && r !== 'replace') return;
    replace = r === 'replace';
  }
  const scratch: LayoutData = { ...layout, sheets: replace ? [] : [...layout.sheets] };
  const made: Sheet[] = [];
  const push = (s: Sheet): void => {
    scratch.sheets.push(s);
    made.push(s);
  };
  // One plan sheet per floor.
  for (const levelId of drawingLevels(app)) {
    const name = sheetNameFor(app.store.level(levelId)?.name ?? 'Floor');
    const s = newSheet(scratch, name);
    const area = sheetFrame(s.paper, s.orientation, layout.defaults).drawable;
    s.items.push(fitPlanItem(app, levelId, area));
    push(s);
  }
  // 3D views: saved cameras (up to four), else front and rear perspectives.
  const views: View3DItem[] = [];
  {
    const s = newSheet(scratch, '3D Views');
    const area = sheetFrame(s.paper, s.orientation, layout.defaults).drawable;
    const cams = (app.store.data.cameras ?? []).slice(0, 4);
    const n = cams.length || 2;
    const cols = n === 1 ? 1 : 2;
    const rows = Math.ceil(n / cols);
    const gap = 0.5;
    const cellW = (area.w - gap * (cols - 1)) / cols;
    const cellH = (area.h - (gap + LABEL_SPACE) * rows + gap) / rows;
    const w = Math.min(cellW, cellH * 1.5);
    const h = Math.min(cellH, w / 1.5);
    const totalW = cols * w + (cols - 1) * gap;
    const totalH = rows * (h + LABEL_SPACE) + (rows - 1) * gap;
    for (let i = 0; i < n; i++) {
      const c = i % cols;
      const r = Math.floor(i / cols);
      const cam = cams[i];
      const side = i === 0 ? 'front' : 'rear';
      const it: View3DItem = {
        id: layoutId('it'),
        kind: 'view3d',
        x: area.x + (area.w - totalW) / 2 + c * (w + gap),
        y: area.y + (area.h - totalH) / 2 + r * (h + LABEL_SPACE + gap),
        w,
        h,
        title: cam ? cam.name.toUpperCase() : side === 'front' ? 'FRONT PERSPECTIVE' : 'REAR PERSPECTIVE',
        showTitle: true,
        border: true,
        ...(cam ? { cameraId: cam.id } : { pose: framedPose(app, w / h, side) }),
      };
      s.items.push(it);
      views.push(it);
    }
    push(s);
  }
  // Schedules: rooms, then every other registered schedule with rows.
  {
    const s = newSheet(scratch, 'Schedules');
    const area = sheetFrame(s.paper, s.orientation, layout.defaults).drawable;
    const list = schedules
      .sorted()
      .filter((sch) => sch.id === 'room-schedule' || (scheduleTable(app, sch.id, false)?.rows.length ?? 0) > 0)
      .map((sch) => ({ id: sch.id, sum: sch.id !== 'room-schedule' }));
    s.items.push(...scheduleColumn(app, list, area, scheduleFontFor(s)));
    push(s);
  }
  editLayout(app, (l) => {
    l.sheets = replace ? made : [...l.sheets, ...made];
  });
  setCurrentSheet(made[0]?.id ?? null);
  if (app.layout !== 'layout') app.setLayout('layout');
  app.ui.toast(`Created ${made.length} sheets`, 'success');
  if (views.length) await refreshViews(app, views.map((v) => v.id));
}

// ---------------------------------------------------------------------------
// Output

/** Compose sheets for output. Page numbers follow the plan's sheet order unless the sheets are not in the layout. */
export function composeForOutput(app: App, sheets: Sheet[], defaults?: Partial<LayoutDefaults>): ComposedSheet[] {
  const ctx = composeContext(app);
  if (defaults) ctx.defaults = { ...ctx.defaults, ...defaults };
  const all = getLayout(app).sheets;
  return sheets.map((s, i) => {
    const at = all.findIndex((x) => x.id === s.id);
    return at >= 0 ? composeSheet(ctx, s, at + 1, all.length) : composeSheet(ctx, s, i + 1, sheets.length);
  });
}

/** Re-encode non-JPEG images (PNG underlays...) as JPEG so the PDF can embed them. */
async function jpegImages(els: El[], cache: Map<string, string>): Promise<void> {
  for (const el of els) {
    if (el.t === 'group') await jpegImages(el.children, cache);
    else if (el.t === 'image' && !isJpegDataUrl(el.src)) {
      let url = cache.get(el.src);
      if (url === undefined) {
        try {
          url = (await toJpegDataUrl(el.src, 3000)).url;
        } catch {
          url = el.src;
        }
        cache.set(el.src, url);
      }
      el.src = url;
    }
  }
}

/** Make sure every 3D view on these sheets has been rendered. */
async function ensureRendered(app: App, sheets: Sheet[]): Promise<void> {
  const missing = sheets.flatMap((s) => s.items).filter((i): i is View3DItem => i.kind === 'view3d' && !(i.imageId && app.store.data.layoutImages?.[i.imageId]));
  if (missing.length) await refreshViews(app, missing.map((i) => i.id));
}

export async function exportPdf(app: App, sheets: Sheet[], fileName: string, defaults?: Partial<LayoutDefaults>): Promise<void> {
  if (!sheets.length) {
    app.ui.toast('There are no sheets to export.', 'error');
    return;
  }
  const inLayout = sheets.filter((s) => getLayout(app).sheets.some((x) => x.id === s.id));
  await ensureRendered(app, inLayout);
  const fresh = sheets.map((s) => getLayout(app).sheets.find((x) => x.id === s.id) ?? s);
  const composed = composeForOutput(app, fresh, defaults);
  const pages = composed.map((c) => ({ w: c.w, h: c.h, elements: sheetElements(c) }));
  const cache = new Map<string, string>();
  for (const p of pages) await jpegImages(p.elements, cache);
  const tb = getLayout(app).titleBlock;
  const bytes = await buildPdf(pages, { title: tb.project || fileName, author: tb.designer || tb.company || undefined, deflate: browserDeflate() });
  const saved = await app.files.save(`${fileSafe(fileName)}.pdf`, new Blob([bytes as BlobPart], { type: 'application/pdf' }), [{ name: 'PDF document', extensions: ['pdf'] }]);
  if (saved) app.ui.toast(`Saved ${pages.length} page${pages.length === 1 ? '' : 's'} as PDF`, 'success');
}

/** HTML for printing sheets (one sheet per page, each page sized to its paper). */
export function printHtml(title: string, composed: ComposedSheet[]): string {
  const sizes = composed.map((c) => `${+c.w.toFixed(3)}in ${+c.h.toFixed(3)}in`);
  const same = sizes.every((s) => s === sizes[0]);
  const pageRules = same ? `@page { size: ${sizes[0]}; margin: 0; }` : `@page { margin: 0; } ${sizes.map((s, i) => `@page p${i} { size: ${s}; margin: 0; }`).join(' ')}`;
  const body = composed
    .map((c, i) => `<div class="pg" style="width:${+c.w.toFixed(3)}in;height:${+c.h.toFixed(3)}in;${same ? '' : `page:p${i};`}">${svgDocument(c.w, c.h, sheetElements(c), { idPrefix: `p${i}c` })}</div>`)
    .join('');
  const esc = title.replace(/[<&>]/g, (ch) => ({ '<': '&lt;', '&': '&amp;', '>': '&gt;' })[ch]!);
  return `<!doctype html><html><head><meta charset="utf-8"><title>${esc}</title><style>${pageRules}
html,body{margin:0;padding:0;background:#fff}
.pg{position:relative;overflow:hidden;break-after:page;page-break-after:always}
.pg:last-child{break-after:auto;page-break-after:auto}
.pg svg{display:block;width:100%;height:100%}
*{-webkit-print-color-adjust:exact;print-color-adjust:exact}
</style></head><body>${body}</body></html>`;
}

export async function printSheets(app: App, sheets: Sheet[], title: string, defaults?: Partial<LayoutDefaults>): Promise<void> {
  if (!sheets.length) {
    app.ui.toast('There are no sheets to print.', 'error');
    return;
  }
  await ensureRendered(app, sheets.filter((s) => getLayout(app).sheets.some((x) => x.id === s.id)));
  const fresh = sheets.map((s) => getLayout(app).sheets.find((x) => x.id === s.id) ?? s);
  const html = printHtml(title, composeForOutput(app, fresh, defaults));
  const frame = document.createElement('iframe');
  frame.setAttribute('aria-hidden', 'true');
  frame.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;opacity:0;pointer-events:none';
  frame.srcdoc = html;
  frame.addEventListener('load', () => {
    const w = frame.contentWindow;
    if (!w) return;
    setTimeout(() => {
      try {
        w.focus();
        w.print();
      } finally {
        setTimeout(() => frame.remove(), 1500);
      }
    }, 50);
  });
  document.body.append(frame);
}

// ---------------------------------------------------------------------------
// Dialogs

const paperOptions = PAPERS.map((p) => ({ value: p.id, label: p.label }));
const orientationOptions = [
  { value: 'landscape', label: 'Landscape' },
  { value: 'portrait', label: 'Portrait' },
];
export const stripOptions: { value: StripPos; label: string }[] = [
  { value: 'auto', label: 'Automatic (right on large sheets)' },
  { value: 'right', label: 'Right side' },
  { value: 'bottom', label: 'Bottom' },
  { value: 'none', label: 'None (border only)' },
];

export function scaleOptions(withAuto = false): { value: string; label: string }[] {
  const imperial = SCALES.filter((s) => !s.metric);
  const metric = SCALES.filter((s) => s.metric);
  const list = isMetric() ? [...metric, ...imperial] : [...imperial, ...metric];
  return [...(withAuto ? [{ value: 'auto', label: 'Largest that fits' }] : []), ...list.map((s) => ({ value: s.id, label: s.label }))];
}

export function levelOptions(app: App): { value: string; label: string }[] {
  return [...app.store.data.levels].reverse().map((l) => ({ value: l.id, label: l.name }));
}

export function layerSetOptions(app: App): { value: string; label: string }[] {
  return [{ value: '', label: 'Active layer set' }, ...app.store.data.layerSets.map((s) => ({ value: s.id, label: s.name }))];
}

export async function titleBlockDialog(app: App): Promise<void> {
  const tb = getLayout(app).titleBlock;
  const set = (k: keyof TitleBlock) => (v: string) => editLayout(app, (l) => (l.titleBlock[k] = v.trim()));
  const d = getLayout(app).defaults;
  await app.ui.dialog({
    title: 'Title Block',
    width: '520px',
    body: (el) => {
      const p = document.createElement('p');
      p.className = 'muted';
      p.textContent = 'Shown in the title strip of every sheet. Text boxes can use macros such as %project%, %client%, %date%, %page% and %numpages%.';
      el.append(p);
    },
    sections: [
      {
        title: 'Project',
        fields: [
          { kind: 'text', label: 'Project name', value: tb.project, set: set('project') },
          { kind: 'text', label: 'Address', value: tb.address, multiline: true, set: set('address') },
          { kind: 'text', label: 'Client', value: tb.client, set: set('client') },
        ],
      },
      {
        title: 'Designer',
        fields: [
          { kind: 'text', label: 'Company', value: tb.company, set: set('company') },
          { kind: 'text', label: 'Designer', value: tb.designer, set: set('designer') },
          { kind: 'text', label: 'Phone / email', value: tb.phone, set: set('phone') },
        ],
      },
      {
        title: 'Issue',
        fields: [
          { kind: 'text', label: 'Date', value: tb.date, set: set('date') },
          noteField("Leave the date empty to print today's date."),
          { kind: 'text', label: 'Revision', value: tb.revision, set: set('revision') },
          { kind: 'text', label: 'Notes', value: tb.notes, multiline: true, set: set('notes') },
        ],
      },
      {
        title: 'Sheet Border',
        collapsed: true,
        fields: [
          { kind: 'select', label: 'Title strip', value: d.strip, options: stripOptions, set: (v) => editLayout(app, (l) => (l.defaults.strip = v as StripPos)) },
          paperLengthField('Border margin', d.margin, (v) => editLayout(app, (l) => (l.defaults.margin = Math.max(0.1, Math.min(2, v)))), 0.1),
        ],
      },
    ],
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

/** A full-width muted note row for property panels and dialogs. */
export function noteField(text: string): Field {
  return {
    kind: 'custom',
    render: (el) => {
      el.className += ' lay-note';
      el.textContent = text;
    },
  };
}

/** A paper measurement field: inches for imperial users, millimetres for metric ones. */
export function paperLengthField(label: string, inches: number, set: (inches: number) => void, min = -1000): Field {
  if (isMetric()) {
    return { kind: 'number', label, value: Math.round(inches * 254) / 10, unit: 'mm', min: min * 25.4, set: (v) => set(v / 25.4) };
  }
  return { kind: 'number', label, value: Math.round(inches * 1000) / 1000, unit: 'in', min, set };
}

export async function addPlanViewDialog(app: App): Promise<void> {
  let levelId = app.levelId;
  let scale = 'auto';
  let layerSet = '';
  const r = await app.ui.dialog({
    title: 'Add Plan View',
    sections: [
      {
        title: 'Plan view',
        fields: [
          { kind: 'select', label: 'Floor', value: levelId, options: levelOptions(app), set: (v) => (levelId = v) },
          { kind: 'select', label: 'Scale', value: scale, options: scaleOptions(true), set: (v) => (scale = v) },
          { kind: 'select', label: 'Layer set', value: layerSet, options: layerSetOptions(app), set: (v) => (layerSet = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Add', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const name = sheetNameFor(app.store.level(levelId)?.name ?? 'Floor');
  // One plan per sheet: a sheet that already has a plan view gets a new sheet after it.
  const cur = currentSheet(app);
  const sid = cur && !cur.items.some((i) => i.kind === 'plan') ? cur.id : cur ? addSheet(app, name, cur.id) : ensureSheet(app, name);
  const sheet = getLayout(app).sheets.find((s) => s.id === sid)!;
  addItem(app, fitPlanItem(app, levelId, drawableOf(app, sheet), scale, layerSet || undefined), sid);
}

export async function add3DViewDialog(app: App, current: () => CameraPose): Promise<void> {
  const cams = app.store.data.cameras ?? [];
  let choice = 'current';
  const r = await app.ui.dialog({
    title: 'Add 3D View',
    sections: [
      {
        title: '3D view',
        fields: [
          {
            kind: 'select',
            label: 'View',
            value: choice,
            options: [
              { value: 'current', label: 'Current 3D view' },
              { value: 'front', label: 'Front perspective (whole house)' },
              { value: 'rear', label: 'Rear perspective (whole house)' },
              ...cams.map((c) => ({ value: `cam:${c.id}`, label: `Saved camera: ${c.name}` })),
            ],
            set: (v) => (choice = v),
          },
          noteField('The view is rendered at print resolution. Use Refresh after changing the model.'),
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Add', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const sid = ensureSheet(app, '3D Views');
  const sheet = getLayout(app).sheets.find((s) => s.id === sid)!;
  const area = drawableOf(app, sheet);
  const taken = takenRects(app, sheet);
  let item: View3DItem;
  if (choice.startsWith('cam:')) {
    const cam = cams.find((c) => `cam:${c.id}` === choice);
    item = new3DItem(area, null, cam?.id ?? null, (cam?.name ?? '3D VIEW').toUpperCase());
  } else if (choice === 'front' || choice === 'rear') {
    item = new3DItem(area, null, null, choice === 'front' ? 'FRONT PERSPECTIVE' : 'REAR PERSPECTIVE');
    item.pose = framedPose(app, item.w / item.h, choice);
  } else {
    item = new3DItem(area, current(), null, '3D VIEW');
  }
  placeInFreeSpace(item, area, taken);
  addItem(app, item, sid);
  await refreshViews(app, [item.id]);
}

export async function addScheduleDialog(app: App): Promise<void> {
  const list = schedules.sorted();
  if (!list.length) {
    app.ui.toast('No schedules are available.', 'error');
    return;
  }
  let id = list[0].id;
  let sum = false;
  const r = await app.ui.dialog({
    title: 'Add Schedule',
    sections: [
      {
        title: 'Schedule',
        fields: [
          { kind: 'select', label: 'Schedule', value: id, options: list.map((s) => ({ value: s.id, label: s.title })), set: (v) => (id = v) },
          { kind: 'checkbox', label: 'Sum similar rows (one row per identical item, with a quantity)', value: sum, set: (v) => (sum = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Add', primary: true },
    ],
  });
  if (r === 'ok') placeSchedule(app, id, sum);
}

/** File > Export > Plan as PDF… and the quick print: a floor at a scale on a paper, no sheets needed. */
export async function quickPlanDialog(app: App, mode: 'pdf' | 'print'): Promise<void> {
  const d = getLayout(app).defaults;
  let levelId = app.levelId;
  let paper: PaperId = isMetric() ? 'a3' : 'tabloid';
  let orientation: Orientation = 'landscape';
  let scale = 'auto';
  let titleBlock = true;
  let mono = false;
  const r = await app.ui.dialog({
    title: mode === 'pdf' ? 'Export Plan as PDF' : 'Print Plan',
    width: '460px',
    sections: [
      {
        title: 'Plan',
        fields: [
          { kind: 'select', label: 'Floor', value: levelId, options: [...levelOptions(app), { value: '*', label: 'All floors (one page each)' }], set: (v) => (levelId = v) },
          { kind: 'select', label: 'Scale', value: scale, options: scaleOptions(true), set: (v) => (scale = v) },
          { kind: 'checkbox', label: 'Black & white', value: mono, set: (v) => (mono = v) },
        ],
      },
      {
        title: 'Paper',
        fields: [
          { kind: 'select', label: 'Size', value: paper, options: paperOptions, set: (v) => (paper = v as PaperId) },
          { kind: 'select', label: 'Orientation', value: orientation, options: orientationOptions, set: (v) => (orientation = v as Orientation) },
          { kind: 'checkbox', label: 'Border and title block', value: titleBlock, set: (v) => (titleBlock = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: mode === 'pdf' ? 'Export PDF…' : 'Print…', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const defaults: Partial<LayoutDefaults> = titleBlock ? {} : { strip: 'none', border: false };
  const levelIds = levelId === '*' ? drawingLevels(app) : [levelId];
  const scratch: LayoutData = { ...getLayout(app), sheets: [] };
  const sheets: Sheet[] = levelIds.map((lid) => {
    const s = newSheet(scratch, sheetNameFor(app.store.level(lid)?.name ?? 'Floor'));
    s.paper = paper;
    s.orientation = orientation;
    const f = sheetFrame(paper, orientation, { ...d, ...defaults });
    const item = fitPlanItem(app, lid, f.drawable, scale);
    item.mono = mono;
    s.items.push(item);
    scratch.sheets.push(s);
    return s;
  });
  const name = getLayout(app).titleBlock.project || (levelIds.length === 1 ? sheets[0].name : 'Floor Plans');
  if (mode === 'pdf') await exportPdf(app, sheets, name, defaults);
  else await printSheets(app, sheets, name, defaults);
}
