// Layout operations shared by the Layout workspace, menu commands and the
// Schedules feature: pages (including page 0, the page template), fitting
// plan and elevation views, linked view updates, schedules flowed onto
// pages, PDF export and printing.

import type { App } from '../../core/app';
import { primBounds } from '../../core/drawing';
import { isMetric } from '../../core/units';
import { fileSafe } from '../schedules/table';
import { framedPose, toJpegDataUrl } from './capture';
import { composeSchedule, composeSheet, printStyle, sheetElements, sheetFrame, type ColorMode, type ComposedSheet } from './compose';
import { composeContext, scheduleTable } from './context';
import { rectsOverlap, type El, type Rect } from './elements';
import { isJpegDataUrl } from './images';
import { existingSet, FLOOR_PLAN_SET } from './layersets';
import { copyLinked, forceUpdate, updateLinked, type LinkedItem } from './linked';
import {
  autoNumberSheets,
  isTwoPoint,
  layoutId,
  newSheet,
  numberPrefix,
  parsePageRange,
  planTitleFor,
  SIDE_TITLES,
  type CameraPose,
  type ElevationItem,
  type ElevationSide,
  type LayoutData,
  type LayoutDefaults,
  type PlanViewItem,
  type ScheduleItem,
  type Sheet,
  type SheetItem,
  type View3DItem,
} from './model';
import { fitScale, scaleById, sheetSize, zoomForScale } from './paper';

export { parsePageRange };
import { browserDeflate, buildPdf } from './pdf';
import { modelViewBounds, sideCamera } from './plotlines';
import { flowSchedules } from './schedule-flow';
import { currentSheet, editLayout, findItem, getLayout, MASTER_ID, masterSheet, selectItem, setCurrentSheet, setLayoutImage, sheetById } from './state';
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
export function planExtent(app: App, levelId: string, layerSetId?: string): Extent {
  let b: Extent | null = null;
  try {
    const prims = app.editor.buildDisplayList(levelId, { print: true, layerSetId, zoom: zoomForScale(1 / 48) });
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

/** The layer set a new plan view uses: the one asked for if the plan has it, else the plan's active set [M p.1404]. */
export function layerSetFor(app: App, want?: string): string {
  const d = app.store.data;
  return existingSet(d.layerSets, d.activeLayerSet, want);
}

/** A plan view of a level fitted into an area of a sheet (leaving room for its title below). */
export function fitPlanItem(app: App, levelId: string, area: Rect, scaleId: string | 'auto' = 'auto', layerSetId?: string): PlanViewItem {
  const set = layerSetFor(app, layerSetId);
  const ext = planExtent(app, levelId, set);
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
    layerSetId: set,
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
    const ext = planExtent(app, it.levelId, it.layerSetId);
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
    const ext = planExtent(app, f.item.levelId, f.item.layerSetId);
    f.item.cx = (ext.minX + ext.maxX) / 2;
    f.item.cy = (ext.minY + ext.maxY) / 2;
  });
}

/** The drawable area of a sheet. */
export function drawableOf(app: App, sheet: Pick<Sheet, 'paper' | 'orientation'>): Rect {
  return sheetFrame(sheet.paper, sheet.orientation, getLayout(app).defaults).drawable;
}

// ---------------------------------------------------------------------------
// Elevations

/** View-plane bounds of the model for an exterior elevation. */
function elevationBounds(app: App, side: ElevationSide): [number, number, number, number] | null {
  return modelViewBounds(app, sideCamera(side));
}

/**
 * Exterior elevation items for the given sides, sized at one common scale
 * (the largest standard scale, at most 1/4" = 1'-0", at which every side
 * fits its cell of `cells` columns × rows in `area`).
 */
export function elevationItems(app: App, sides: ElevationSide[], area: Rect, cols: number, scaleId: string | 'auto' = 'auto'): ElevationItem[] {
  const rows = Math.ceil(sides.length / cols);
  const gap = 0.5;
  const margin = 0.25;
  const cellW = (area.w - gap * (cols - 1)) / cols;
  const cellH = (area.h - (gap + LABEL_SPACE) * rows + gap) / rows;
  const bounds = sides.map((s) => elevationBounds(app, s));
  const b = bounds.map((x) => x ?? [-240, 0, 240, 240]);
  const maxW = Math.max(...b.map((x) => x[2] - x[0]), 12);
  const maxH = Math.max(...b.map((x) => x[3] - x[1]), 12);
  const metric = isMetric();
  const sc = scaleId === 'auto' ? fitScale(maxW, maxH, cellW - 2 * margin, cellH - 2 * margin, { metric, max: metric ? '1:50' : '1/4' }) : scaleById(scaleId);
  return sides.map((side, i) => {
    const [x0, y0, x1, y1] = b[i];
    const w = Math.min(cellW, (x1 - x0) * sc.ratio + 2 * margin);
    const h = Math.min(cellH, (y1 - y0) * sc.ratio + 2 * margin);
    const c = i % cols;
    const r = Math.floor(i / cols);
    const cellX = area.x + c * (cellW + gap);
    const cellY = area.y + r * (cellH + LABEL_SPACE + gap);
    return {
      id: layoutId('it'),
      kind: 'elevation',
      side,
      scale: sc.id,
      cx: (x0 + x1) / 2,
      cy: (y0 + y1) / 2,
      x: cellX + (cellW - w) / 2,
      // Elevations of one row share a ground line.
      y: cellY + cellH - h,
      w,
      h,
      title: SIDE_TITLES[side],
      showTitle: true,
    } satisfies ElevationItem;
  });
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
    autoNumberSheets(layout.sheets);
    id = s.id;
  });
  setCurrentSheet(id);
  return id;
}

/** Insert a new page after (or before) a page; pages after it renumber [M p.1417]. */
export function addSheet(app: App, name = 'Sheet', nextTo?: string, before = false): string {
  let id = '';
  editLayout(app, (layout) => {
    const cur = layout.sheets.find((s) => s.id === nextTo);
    const s = newSheet(layout, name);
    if (cur) {
      s.paper = cur.paper;
      s.orientation = cur.orientation;
      s.number = `${numberPrefix(cur.number)}-1`;
    }
    const at = cur ? layout.sheets.indexOf(cur) + (before ? 0 : 1) : layout.sheets.length;
    layout.sheets.splice(at, 0, s);
    autoNumberSheets(layout.sheets);
    id = s.id;
  });
  setCurrentSheet(id);
  return id;
}

/** Deep copy of an item with a new id (pictures are copied, linked views keep their render). */
export function cloneItem(app: App, it: SheetItem, dx = 0, dy = 0): SheetItem {
  const copy = JSON.parse(JSON.stringify(it)) as SheetItem;
  copy.id = layoutId('it');
  copy.x += dx;
  copy.y += dy;
  if (copy.kind === 'image' && copy.imageId) {
    const src = app.store.data.layoutImages?.[copy.imageId];
    copy.imageId = layoutId('img');
    if (src) setLayoutImage(app, copy.imageId, src);
  }
  if (copy.kind === 'view3d' || copy.kind === 'elevation') copyLinked(it.id, copy.id);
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
    s.number = `${numberPrefix(src.number)}-1`;
    layout.sheets.splice(layout.sheets.findIndex((x) => x.id === id) + 1, 0, s);
    autoNumberSheets(layout.sheets);
    newId = s.id;
  });
  setCurrentSheet(newId);
}

export async function deleteSheet(app: App, id: string): Promise<void> {
  const layout = getLayout(app);
  const s = layout.sheets.find((x) => x.id === id);
  if (!s) return;
  if (s.items.length && !(await app.ui.confirm(`Delete page ${s.number} "${s.name}" and everything on it?`, 'Delete Page'))) return;
  const i = layout.sheets.indexOf(s);
  editLayout(app, (l) => {
    l.sheets = l.sheets.filter((x) => x.id !== id);
    l.revisions = (l.revisions ?? []).filter((r) => r.sheetId !== id);
    autoNumberSheets(l.sheets);
  });
  const left = getLayout(app).sheets;
  setCurrentSheet(left[Math.min(i, left.length - 1)]?.id ?? null);
}

/**
 * Change a sheet's paper and/or orientation, keeping its items on the page:
 * frames larger than the new drawing area shrink (plan views refit their
 * scale), and items are moved back inside the area.
 */
export function setSheetPaper(app: App, sheetId: string, paper?: Sheet['paper'], orientation?: Sheet['orientation'], allSheets = false): void {
  const defaults = getLayout(app).defaults;
  const extents = new Map<string, Extent>();
  const extentOf = (levelId: string, set?: string): Extent => {
    const key = `${levelId}|${set ?? ''}`;
    let e = extents.get(key);
    if (!e) extents.set(key, (e = planExtent(app, levelId, set)));
    return e;
  };
  editLayout(app, (l) => {
    for (const s of l.sheets) {
      if (!allSheets && s.id !== sheetId) continue;
      if (paper) s.paper = paper;
      if (orientation) s.orientation = orientation;
      const area = sheetFrame(s.paper, s.orientation, defaults).drawable;
      for (const it of s.items) {
        if (isTwoPoint(it.kind)) {
          const x0 = Math.min(it.x, it.x + it.w);
          const y0 = Math.min(it.y, it.y + it.h);
          it.x += clampShift(x0, Math.abs(it.w), area.x, area.w);
          it.y += clampShift(y0, Math.abs(it.h), area.y, area.h);
          continue;
        }
        const titled = it.kind === 'plan' || it.kind === 'view3d' || it.kind === 'elevation';
        const maxH = titled ? area.h - LABEL_SPACE : area.h;
        if (it.w > area.w || it.h > maxH) {
          const k = Math.min(area.w / it.w, maxH / it.h);
          if (it.kind === 'image' || it.kind === 'view3d') {
            it.w *= k;
            it.h *= k;
          } else {
            it.w = Math.min(it.w, area.w);
            if (it.kind !== 'schedule' && it.kind !== 'text' && it.kind !== 'table') it.h = Math.min(it.h, maxH);
          }
          if (it.kind === 'plan') {
            const e = extentOf(it.levelId, it.layerSetId);
            const sc = fitScale(Math.max(e.maxX - e.minX, 12), Math.max(e.maxY - e.minY, 12), it.w - 0.4, it.h - 0.4, { metric: scaleById(it.scale).metric });
            it.scale = sc.id;
            it.cx = (e.minX + e.maxX) / 2;
            it.cy = (e.minY + e.maxY) / 2;
          }
        }
        it.x += clampShift(it.x, it.w, area.x, area.w);
        it.y += clampShift(it.y, titled ? it.h + LABEL_SPACE : it.h, area.y, area.h);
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

/** Number every page by its position again (A-1, A-2...), dropping typed numbers. */
export function renumberSheets(app: App): void {
  editLayout(app, (l) => {
    const prefix = numberPrefix(l.sheets[0]?.number ?? 'A-1');
    l.sheets.forEach((s) => {
      delete s.customNumber;
      s.number = `${prefix}-1`;
    });
    autoNumberSheets(l.sheets);
  });
}

/** Exchange a page with the previous (-1) or next (+1) one; their numbers follow their new places. */
export function moveSheet(app: App, id: string, dir: -1 | 1): void {
  editLayout(app, (l) => {
    const i = l.sheets.findIndex((s) => s.id === id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= l.sheets.length) return;
    [l.sheets[i], l.sheets[j]] = [l.sheets[j], l.sheets[i]];
    autoNumberSheets(l.sheets);
  });
}

/** Add an item to a sheet (default: the current one; MASTER_ID = the page template) and select it. */
export function addItem(app: App, item: SheetItem, sheetId?: string): void {
  const sid = sheetId ?? ensureSheet(app);
  editLayout(app, (l) => {
    sheetById(l, sid)?.items.push(item);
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

export function takenRects(app: App, sheet: Sheet): Rect[] {
  const c = composeSheet(composeContext(app, { screen: true, request: false }), sheet, 1, 1, { master: sheet.id === MASTER_ID });
  return c.groups.filter((g) => g.id !== '__frame').map((g) => g.extent);
}

// ---------------------------------------------------------------------------
// Linked views (3D views and elevations)

export function linkedItemsOf(items: SheetItem[]): LinkedItem[] {
  return items.filter((i): i is LinkedItem => i.kind === 'view3d' || i.kind === 'elevation');
}

/** Update View: regenerate linked views now (all of them with `force`, else only missing or out-of-date ones). */
export async function updateViews(app: App, ids: string[], force = true): Promise<void> {
  const l = getLayout(app);
  const all = linkedItemsOf([...l.sheets.flatMap((s) => s.items), ...(l.master ?? [])]);
  const items = all.filter((i) => ids.includes(i.id));
  if (!items.length) return;
  app.ui.setHint(items.length > 1 ? `Updating ${items.length} layout views…` : 'Updating layout view…');
  try {
    if (force) await forceUpdate(app, items);
    else await updateLinked(app, items);
  } finally {
    app.ui.setHint('');
  }
}

/** Capture the live 3D view's camera into a view item and update it. */
export async function useCurrent3DView(app: App, id: string, current: CameraPose): Promise<void> {
  editLayout(app, (l) => {
    const f = findItem(l, id);
    if (f && f.item.kind === 'view3d') {
      f.item.cameraId = null;
      f.item.pose = current;
    }
  });
  await updateViews(app, [id]);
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

/** A 3D view item about half the sheet's size ("Fit to Sheet (No Scale)" [M p.1401]). */
export function new3DItem(area: Rect, pose: CameraPose | null, cameraId: string | null, title: string, style: View3DItem['style'] = 'image'): View3DItem {
  const w = Math.min(area.w, Math.max(4, area.w * 0.55));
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
    ...(style === 'lines' ? { style } : {}),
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

/** Rows a schedule has now (with the plan's schedule defaults). */
export function scheduleRowCount(app: App, id: string): number {
  return scheduleTable(app, id, false)?.rows.filter((r) => r.some(Boolean)).length ?? 0;
}

/** A schedule item sized to its table (at most maxW wide). */
export function newScheduleItem(app: App, scheduleId: string, sumSimilar: boolean, fontSize: number, maxW: number): ScheduleItem {
  const table = scheduleTable(app, scheduleId, sumSimilar);
  const probe = composeSchedule(table, { w: 1, fontSize, showTitle: true });
  const w = Math.min(maxW, Math.max(2, probe.naturalWidth));
  const real = composeSchedule(table, { w, fontSize, showTitle: true });
  return { id: layoutId('it'), kind: 'schedule', scheduleId, sumSimilar, fontSize, showTitle: true, x: 0, y: 0, w, h: real.height };
}

/**
 * Schedule items for a list of schedules flowed onto pages: returns the
 * items of each page (page 0 = the first, starting at `start` if given).
 */
export function flowScheduleItems(app: App, list: { id: string; sum: boolean }[], area: Rect, fontSize: number, start?: { x: number; y: number }): ScheduleItem[][] {
  const pieces = flowSchedules(
    list.map((s) => ({ key: s.id, table: scheduleTable(app, s.id, s.sum), fontSize })),
    area,
    start ? { start } : {},
  );
  const pages: ScheduleItem[][] = [];
  for (const p of pieces) {
    const sum = list.find((s) => s.id === p.key)?.sum ?? false;
    (pages[p.page] ??= []).push({
      id: layoutId('it'),
      kind: 'schedule',
      scheduleId: p.key,
      sumSimilar: sum,
      fontSize,
      showTitle: true,
      x: p.x,
      y: p.y,
      w: p.w,
      h: p.height,
      ...(p.wrap ? { wrap: p.wrap } : {}),
      ...(p.rowFrom ? { rowFrom: p.rowFrom } : {}),
      ...(p.rowTo !== undefined ? { rowTo: p.rowTo } : {}),
    });
  }
  return pages.map((p) => p ?? []);
}

/**
 * Put a schedule on the current page (creating one if needed) inside the
 * drawable area: in free space when it fits, else wrapped into columns, and
 * continued on new pages after this one when it is longer than the page.
 */
export function placeSchedule(app: App, scheduleId: string, sumSimilar: boolean): void {
  const sid = ensureSheet(app, 'Schedules');
  const sheet = sheetById(getLayout(app), sid)!;
  const area = drawableOf(app, sheet);
  const font = scheduleFontFor(sheet);
  const it = newScheduleItem(app, scheduleId, sumSimilar, font, area.w);
  const taken = takenRects(app, sheet);
  const free = freeSpot(area, it.w, it.h, taken);
  const fits = it.h <= area.h && !taken.some((t) => rectsOverlap({ x: free.x, y: free.y, w: it.w, h: it.h }, t));
  if (fits) {
    Object.assign(it, free);
    addItem(app, it, sid);
  } else {
    const pages = flowScheduleItems(app, [{ id: scheduleId, sum: sumSimilar }], area, font);
    let target = sid;
    pages.forEach((items, i) => {
      if (i > 0) target = addSheet(app, sheet.name, target);
      editLayout(app, (l) => sheetById(l, target)?.items.push(...items));
    });
    setCurrentSheet(sid);
    selectItem(pages[0]?.[0]?.id ?? null);
    if (pages.length > 1) app.ui.toast(`The schedule continues on ${pages.length - 1} more page${pages.length > 2 ? 's' : ''}.`);
  }
  if (app.layout !== 'layout') app.setLayout('layout');
}

// ---------------------------------------------------------------------------
// Output

export interface OutputOptions {
  defaults?: Partial<LayoutDefaults>;
  color?: ColorMode;
  lineWeights?: boolean;
}

/** Compose sheets for output. Page numbers follow the plan's sheet order unless the sheets are not in the layout. */
export function composeForOutput(app: App, sheets: Sheet[], opts: OutputOptions = {}): ComposedSheet[] {
  const ctx = composeContext(app, { request: false });
  if (opts.defaults) ctx.defaults = { ...ctx.defaults, ...opts.defaults };
  const all = getLayout(app).sheets;
  return sheets.map((s, i) => {
    const at = all.findIndex((x) => x.id === s.id);
    const c = at >= 0 ? composeSheet(ctx, s, at + 1, all.length) : composeSheet(ctx, s, i + 1, sheets.length, { master: s.id === MASTER_ID });
    if (opts.color && opts.color !== 'color') c.groups = c.groups.map((g) => ({ ...g, elements: printStyle(g.elements, opts) }));
    else if (opts.lineWeights === false) c.groups = c.groups.map((g) => ({ ...g, elements: printStyle(g.elements, opts) }));
    return c;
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

/** Bring every linked view on these sheets (and the page template) up to date, as Chief does when printing [M p.1402]. */
export async function updateForOutput(app: App, sheets: Sheet[]): Promise<void> {
  const l = getLayout(app);
  const items = linkedItemsOf([...sheets.flatMap((s) => s.items), ...(sheets.some((s) => !s.noMaster) ? l.master ?? [] : [])]);
  if (!items.length) return;
  app.ui.setHint('Updating layout views for output…');
  try {
    await updateLinked(app, items, {
      progress: (done, total) => app.ui.setHint(`Updating layout views for output… ${done + 1} of ${total}`),
    });
  } finally {
    app.ui.setHint('');
  }
}

/** Pages that print: those with something on them (Chief skips empty pages [M p.1422]). */
export function printablePages(sheets: Sheet[]): Sheet[] {
  return sheets.filter((s) => s.items.length > 0);
}

export async function exportPdf(app: App, sheets: Sheet[], fileName: string, opts: OutputOptions = {}): Promise<void> {
  if (!sheets.length) {
    app.ui.toast('There are no pages to export.', 'error');
    return;
  }
  await updateForOutput(app, sheets);
  const fresh = sheets.map((s) => sheetById(getLayout(app), s.id) ?? s);
  const composed = composeForOutput(app, fresh, opts);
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

export async function printSheets(app: App, sheets: Sheet[], title: string, opts: OutputOptions = {}): Promise<void> {
  if (!sheets.length) {
    app.ui.toast('There are no pages to print.', 'error');
    return;
  }
  await updateForOutput(app, sheets);
  const fresh = sheets.map((s) => sheetById(getLayout(app), s.id) ?? s);
  const html = printHtml(title, composeForOutput(app, fresh, opts));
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

/** The page template as a sheet (for composing page 0 itself). */
export function masterAsSheet(app: App): Sheet {
  return masterSheet(getLayout(app));
}

/** A blank scratch layout (for quick plan prints that are not in the plan's layout). */
export function scratchLayout(app: App): LayoutData {
  return { ...getLayout(app), sheets: [] };
}

/** Floors with walls (bottom to top: floors first, then basements); at least one. */
export function drawingLevels(app: App): string[] {
  const levels = app.store.data.levels;
  const used = levels.filter((l) => app.store.wallsOn(l.id).length > 0);
  const list = used.length ? used : [levels.find((l) => l.kind === 'floor') ?? levels[0]];
  return [...list.filter((l) => l.kind === 'floor'), ...list.filter((l) => l.kind !== 'floor')].map((l) => l.id);
}

/** A default floor plan layer set id (for callers that want "the printing floor plan"). */
export const DEFAULT_PLAN_SET = FLOOR_PLAN_SET;

/** A pose for a whole-house perspective (front or rear) sized to a frame. */
export function wholeHousePose(app: App, aspect: number, side: 'front' | 'rear'): CameraPose {
  return framedPose(app, aspect, side);
}
