// Layout data: sheets (pages) with their items, the plan's title block and
// layout defaults. Stored in the plan as `plan.layout` (undoable); rendered
// 3D views and logos live in `plan.layoutImages` (kept out of undo history).
// Pure: no DOM.

import type { Vec3Like } from '../../core/shared';
import { DEFAULT_PAPER, DEFAULT_SCALE, isPaperId, isScaleId, type Orientation, type PaperId } from './paper';

export type { Orientation, PaperId };

/** Where the title strip sits inside the border. 'auto' = right on large sheets, bottom on small ones. */
export type StripPos = 'auto' | 'right' | 'bottom' | 'none';

export interface TitleBlock {
  project: string;
  address: string;
  client: string;
  designer: string;
  company: string;
  phone: string;
  /** Empty = today's date. */
  date: string;
  revision: string;
  notes: string;
}

export interface LayoutDefaults {
  paper: PaperId;
  orientation: Orientation;
  strip: StripPos;
  /** Border inset from the paper edge, inches. */
  margin: number;
  /** Draw the sheet border (default true; quick plan prints turn it off with the title block). */
  border?: boolean;
}

interface ItemBase {
  id: string;
  /** Frame on the sheet in paper inches (lines: from (x, y) to (x + w, y + h)). */
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface PlanViewItem extends ItemBase {
  kind: 'plan';
  levelId: string;
  /** Scale id from paper.ts SCALES ('1/4', '1:50'...). */
  scale: string;
  /** Plan point shown at the frame's centre. */
  cx: number;
  cy: number;
  /** Layer set to draw with; absent = the plan's active layer set. */
  layerSetId?: string;
  title: string;
  showTitle: boolean;
  border?: boolean;
  /** Print lines and text black, fills grey. */
  mono?: boolean;
}

/** A 3D camera position captured for a layout view. World inches. */
export interface CameraPose {
  kind: 'perspective' | 'orthographic';
  position: Vec3Like;
  target: Vec3Like;
  /** Vertical FOV in degrees, or the view height in inches (orthographic). */
  fov: number;
}

export interface View3DItem extends ItemBase {
  kind: 'view3d';
  /** A saved camera (plan.cameras) id, or null/absent for the captured `pose`. */
  cameraId?: string | null;
  pose?: CameraPose;
  /** Key into plan.layoutImages of the last render. */
  imageId?: string;
  title: string;
  showTitle: boolean;
  border?: boolean;
}

export interface ScheduleItem extends ItemBase {
  kind: 'schedule';
  scheduleId: string;
  sumSimilar: boolean;
  /** Body text size in points. */
  fontSize: number;
  showTitle: boolean;
}

export interface TextItem extends ItemBase {
  kind: 'text';
  /** May contain macros like %page% / %project%. */
  text: string;
  /** Points. */
  fontSize: number;
  bold?: boolean;
  align?: 'left' | 'center' | 'right';
  border?: boolean;
  color?: string;
}

export interface ImageItem extends ItemBase {
  kind: 'image';
  imageId?: string;
  border?: boolean;
}

export interface LineItem extends ItemBase {
  kind: 'line';
  /** Line weight in mm. */
  weight: number;
  color: string;
  dash?: boolean;
}

export interface RectItem extends ItemBase {
  kind: 'rect';
  weight: number;
  color: string;
  /** Fill colour, or absent for none. */
  fill?: string;
}

export type SheetItem = PlanViewItem | View3DItem | ScheduleItem | TextItem | ImageItem | LineItem | RectItem;
export type ItemKind = SheetItem['kind'];

export interface Sheet {
  id: string;
  /** "A-1", "A-2"... */
  number: string;
  name: string;
  paper: PaperId;
  orientation: Orientation;
  items: SheetItem[];
}

export interface LayoutData {
  sheets: Sheet[];
  titleBlock: TitleBlock;
  defaults: LayoutDefaults;
}

declare module '../../core/model' {
  interface PlanData {
    /** Layout sheets, title block and defaults (features/layout). */
    layout?: LayoutData;
    /** Rendered 3D views and logos for layout sheets: id -> data URL. Not in undo history. */
    layoutImages?: Record<string, string>;
  }
}

export const ITEM_LABELS: Record<ItemKind, string> = {
  plan: 'Plan View',
  view3d: '3D View',
  schedule: 'Schedule',
  text: 'Text',
  image: 'Image',
  line: 'Line',
  rect: 'Rectangle',
};

export const LINE_WEIGHTS = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1.0, 1.4];

export function emptyTitleBlock(): TitleBlock {
  return { project: '', address: '', client: '', designer: '', company: '', phone: '', date: '', revision: '', notes: '' };
}

export function defaultLayoutDefaults(): LayoutDefaults {
  return { paper: DEFAULT_PAPER, orientation: 'landscape', strip: 'auto', margin: 0.5 };
}

export function emptyLayout(): LayoutData {
  return { sheets: [], titleBlock: emptyTitleBlock(), defaults: defaultLayoutDefaults() };
}

let counter = 0;
/** A short unique id. */
export function layoutId(prefix: string): string {
  counter += 1;
  return `${prefix}${Date.now().toString(36)}${counter.toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
}

/** The next free sheet number in the "A-n" sequence. */
export function nextSheetNumber(sheets: Sheet[]): string {
  let max = 0;
  for (const s of sheets) {
    const m = /^([A-Za-z]*)-?(\d+)$/.exec(s.number.trim());
    if (m) max = Math.max(max, Number(m[2]));
  }
  return `A-${max + 1}`;
}

export function newSheet(layout: LayoutData, name = 'Sheet'): Sheet {
  return {
    id: layoutId('sh'),
    number: nextSheetNumber(layout.sheets),
    name,
    paper: layout.defaults.paper,
    orientation: layout.defaults.orientation,
    items: [],
  };
}

/** "Floor 1" -> "FIRST FLOOR PLAN", "Basement" -> "BASEMENT PLAN". */
export function planTitleFor(levelName: string): string {
  const ord = ['FIRST', 'SECOND', 'THIRD', 'FOURTH', 'FIFTH', 'SIXTH', 'SEVENTH', 'EIGHTH', 'NINTH', 'TENTH'];
  const m = /^\s*(?:floor|level)\s*(\d+)\s*$/i.exec(levelName);
  if (m) {
    const n = Number(m[1]);
    return n >= 1 && n <= ord.length ? `${ord[n - 1]} FLOOR PLAN` : `FLOOR ${n} PLAN`;
  }
  const up = levelName.trim().toUpperCase() || 'FLOOR';
  return /PLAN$/.test(up) ? up : `${up} PLAN`;
}

/** "First Floor Plan" style sheet name from a level name. */
export function sheetNameFor(levelName: string): string {
  return planTitleFor(levelName)
    .toLowerCase()
    .replace(/\b[a-z]/g, (c) => c.toUpperCase());
}

// ---------------------------------------------------------------------------
// Migration and normalization (pure helpers, wired up in index.ts)

const num = (v: unknown, d: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : Number.isFinite(Number(v)) && v !== null && v !== '' ? Number(v) : d);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : v === undefined || v === null ? d : String(v));

const KINDS = new Set<ItemKind>(['plan', 'view3d', 'schedule', 'text', 'image', 'line', 'rect']);

/** Make raw item data valid (or null to drop it). */
export function sanitizeItem(raw: unknown, firstLevelId: string): SheetItem | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Record<string, unknown>;
  const kind = r.kind as ItemKind;
  if (!KINDS.has(kind)) return null;
  const base = {
    ...r,
    id: str(r.id) || layoutId('it'),
    x: num(r.x, 1),
    y: num(r.y, 1),
    w: num(r.w, 4),
    h: num(r.h, 3),
  };
  switch (kind) {
    case 'plan':
      return {
        ...base,
        kind,
        levelId: str(r.levelId, firstLevelId) || firstLevelId,
        scale: isScaleId(r.scale) ? String(r.scale) : DEFAULT_SCALE,
        cx: num(r.cx, 0),
        cy: num(r.cy, 0),
        title: str(r.title),
        showTitle: r.showTitle !== false,
      } as PlanViewItem;
    case 'view3d':
      return { ...base, kind, title: str(r.title), showTitle: r.showTitle !== false } as View3DItem;
    case 'schedule':
      return { ...base, kind, scheduleId: str(r.scheduleId, 'room-schedule'), sumSimilar: !!r.sumSimilar, fontSize: num(r.fontSize, 8), showTitle: r.showTitle !== false } as ScheduleItem;
    case 'text':
      return { ...base, kind, text: str(r.text), fontSize: num(r.fontSize, 10) } as TextItem;
    case 'image':
      return { ...base, kind } as ImageItem;
    case 'line':
      return { ...base, kind, weight: num(r.weight, 0.35), color: str(r.color, '#000000') || '#000000' } as LineItem;
    case 'rect':
      return { ...base, kind, weight: num(r.weight, 0.35), color: str(r.color, '#000000') || '#000000' } as RectItem;
  }
  return null;
}

/** Fill defaults and repair a plan's layout data in place (runs on load). */
export function migrateLayout(d: { layout?: unknown; layoutImages?: unknown; levels: { id: string }[] }): void {
  const firstLevel = d.levels[0]?.id ?? 'L1';
  const raw = (d.layout && typeof d.layout === 'object' ? d.layout : {}) as Record<string, unknown>;
  const defaultsRaw = (raw.defaults && typeof raw.defaults === 'object' ? raw.defaults : {}) as Record<string, unknown>;
  const defaults = defaultLayoutDefaults();
  if (isPaperId(defaultsRaw.paper)) defaults.paper = defaultsRaw.paper;
  if (defaultsRaw.orientation === 'portrait') defaults.orientation = 'portrait';
  if (['auto', 'right', 'bottom', 'none'].includes(String(defaultsRaw.strip))) defaults.strip = defaultsRaw.strip as StripPos;
  defaults.margin = Math.max(0.1, Math.min(2, num(defaultsRaw.margin, defaults.margin)));
  const tbRaw = (raw.titleBlock && typeof raw.titleBlock === 'object' ? raw.titleBlock : {}) as Record<string, unknown>;
  const titleBlock = emptyTitleBlock();
  for (const k of Object.keys(titleBlock) as (keyof TitleBlock)[]) titleBlock[k] = str(tbRaw[k]);
  const ids = new Set<string>();
  const sheets: Sheet[] = (Array.isArray(raw.sheets) ? raw.sheets : [])
    .filter((s): s is Record<string, unknown> => !!s && typeof s === 'object')
    .map((s, i) => {
      let id = str(s.id) || layoutId('sh');
      if (ids.has(id)) id = layoutId('sh');
      ids.add(id);
      const items = (Array.isArray(s.items) ? s.items : []).map((it) => sanitizeItem(it, firstLevel)).filter((it): it is SheetItem => !!it);
      return {
        ...s,
        id,
        number: str(s.number) || `A-${i + 1}`,
        name: str(s.name) || 'Sheet',
        paper: isPaperId(s.paper) ? s.paper : defaults.paper,
        orientation: s.orientation === 'portrait' ? 'portrait' : s.orientation === 'landscape' ? 'landscape' : defaults.orientation,
        items,
      } as Sheet;
    });
  d.layout = { ...raw, sheets, titleBlock, defaults } as LayoutData;
  // Rendered images: keep only those still used.
  const imgs = (d.layoutImages && typeof d.layoutImages === 'object' ? d.layoutImages : {}) as Record<string, unknown>;
  const used = new Set<string>();
  for (const s of sheets) for (const it of s.items) if ((it.kind === 'view3d' || it.kind === 'image') && it.imageId) used.add(it.imageId);
  const kept: Record<string, string> = {};
  for (const [k, v] of Object.entries(imgs)) if (used.has(k) && typeof v === 'string') kept[k] = v;
  d.layoutImages = kept;
}

/** Keep layout data consistent after an edit (cheap; runs after every commit). */
export function normalizeLayout(d: { layout?: LayoutData }): void {
  const layout = d.layout;
  if (!layout || !Array.isArray(layout.sheets)) return;
  // A view whose floor was deleted keeps its level id (it shows a placeholder;
  // undoing the deletion brings the floor back).
  for (const s of layout.sheets) {
    if (!Array.isArray(s.items)) s.items = [];
    for (const it of s.items) {
      if (it.kind !== 'line') {
        if (!(it.w >= 0.05)) it.w = 0.05;
        if (!(it.h >= 0.05)) it.h = 0.05;
      }
    }
  }
}
