// Layout data: pages (sheets) with their items, page 0 (the master page drawn
// on every page), the title block, layout revisions and layout defaults.
// Stored in the plan as `plan.layout` (undoable). Logos and pictures live in
// `plan.layoutImages` (kept out of undo history); 3D views and elevations are
// linked views rendered at print, export or display time and never stored.
// Pure: no DOM.

import type { Vec3Like } from '../../core/shared';
import type { ScheduleSpec } from '../schedules/spec';
import { DEFAULT_PAPER, DEFAULT_SCALE, isPaperId, isScaleId, type Orientation, type PaperId } from './paper';

export type { Orientation, PaperId, ScheduleSpec };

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
  /** Frame on the sheet in paper inches (lines and dimensions: from (x, y) to (x + w, y + h)). */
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
  /**
   * Layer set the view is drawn with. Set when the view is sent to layout and
   * kept when the plan's active layer set changes (absent only in files from
   * older versions, where it follows the active set).
   */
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
  /** Legacy (files before linked views): key of a stored render in plan.layoutImages. */
  imageId?: string;
  /** 'image' = the rendered view (Live View), 'lines' = Plot Lines on white. */
  style?: 'image' | 'lines';
  /** Re-render whenever the model changes (Always Update); otherwise on demand and when printed. */
  always?: boolean;
  title: string;
  showTitle: boolean;
  border?: boolean;
}

export type ElevationSide = 'front' | 'back' | 'left' | 'right';

/**
 * A scaled orthographic view as Plot Lines: an exterior elevation of the
 * whole model (`side`) or a saved orthographic camera (a cross section,
 * elevation or wall elevation, with its section cut).
 */
export interface ElevationItem extends ItemBase {
  kind: 'elevation';
  side?: ElevationSide;
  cameraId?: string;
  scale: string;
  /** View-plane point (world inches across and up) shown at the frame's centre. */
  cx: number;
  cy: number;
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
  spec?: ScheduleSpec;
  /** Wrapping: tables at most this tall (paper inches) continue to the right. */
  wrap?: number;
  /** Rows shown by this item (a schedule continued on another page): [rowFrom, rowTo). */
  rowFrom?: number;
  rowTo?: number;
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
  /** Arrowheads at the start (x, y) and the end. */
  arrowStart?: boolean;
  arrowEnd?: boolean;
}

export interface RectItem extends ItemBase {
  kind: 'rect';
  weight: number;
  color: string;
  /** Fill colour, or absent for none. */
  fill?: string;
}

export interface CircleItem extends ItemBase {
  kind: 'circle';
  weight: number;
  color: string;
  fill?: string;
}

/** A revision cloud around its frame. */
export interface CloudItem extends ItemBase {
  kind: 'cloud';
  weight: number;
  color: string;
}

/** A manual dimension between (x, y) and (x + w, y + h), its line `offset` to the left of that direction. */
export interface DimItem extends ItemBase {
  kind: 'dim';
  offset: number;
  /**
   * What it measures: 'page' = paper distance, 'auto' = at the scale of the
   * view it is drawn over (else the page), or a scale id.
   */
  measure?: 'page' | 'auto' | string;
  /** Text size in points. */
  fontSize: number;
}

/** A callout or marker: a shape with text, e.g. a detail callout "3 / A-4". */
export interface CalloutItem extends ItemBase {
  kind: 'callout';
  shape: 'circle' | 'hexagon' | 'box' | 'split';
  text: string;
  /** Lower text of a split callout (sheet reference). */
  sub?: string;
  fontSize: number;
  weight: number;
}

/** Layout Page Table or Layout Revision Table. */
export interface TableItem extends ItemBase {
  kind: 'table';
  table: 'pages' | 'revisions';
  fontSize: number;
  showTitle: boolean;
}

export type SheetItem =
  | PlanViewItem
  | View3DItem
  | ElevationItem
  | ScheduleItem
  | TextItem
  | ImageItem
  | LineItem
  | RectItem
  | CircleItem
  | CloudItem
  | DimItem
  | CalloutItem
  | TableItem;
export type ItemKind = SheetItem['kind'];

export interface Sheet {
  id: string;
  /** "A-1", "A-2"... */
  number: string;
  /** The number was typed by the user (else it follows the page's position). */
  customNumber?: boolean;
  name: string;
  paper: PaperId;
  orientation: Orientation;
  items: SheetItem[];
  /** Leave page 0 (the master page) off this page. */
  noMaster?: boolean;
  /** Layout Page Information: description and comments shown in the Layout Page Table. */
  description?: string;
  /** Include in Layout Page Tables (default true). */
  inTable?: boolean;
}

/** A row of the Layout Revision Table. */
export interface Revision {
  id: string;
  number: string;
  date: string;
  description: string;
  by: string;
  /** Page (sheet id) the revision was added on, if any. */
  sheetId?: string;
}

export interface LayoutData {
  sheets: Sheet[];
  /** Page 0: items drawn on every page (title block art, borders, logos, notes). */
  master: SheetItem[];
  titleBlock: TitleBlock;
  defaults: LayoutDefaults;
  revisions: Revision[];
  /** Layout Page Display Options: layout layers that are hidden. */
  hidden?: string[];
}

declare module '../../core/model' {
  interface PlanData {
    /** Layout pages, title block and defaults (features/layout). */
    layout?: LayoutData;
    /** Pictures and logos placed on layout pages: id -> data URL. Not in undo history. */
    layoutImages?: Record<string, string>;
  }
}

export const ITEM_LABELS: Record<ItemKind, string> = {
  plan: 'Plan View',
  view3d: '3D View',
  elevation: 'Elevation View',
  schedule: 'Schedule',
  text: 'Text',
  image: 'Picture',
  line: 'Line',
  rect: 'Box',
  circle: 'Circle',
  cloud: 'Revision Cloud',
  dim: 'Dimension',
  callout: 'Callout',
  table: 'Layout Table',
};

/** Layout layers (Layout Page Display Options): which layer each kind of item is on. */
export const LAYOUT_LAYERS: { id: string; name: string }[] = [
  { id: 'views', name: 'Layout Boxes (Views)' },
  { id: 'schedules', name: 'Schedules & Tables' },
  { id: 'text', name: 'Text & Callouts' },
  { id: 'dims', name: 'Dimensions' },
  { id: 'cad', name: 'CAD Lines & Shapes' },
  { id: 'pictures', name: 'Pictures' },
];

export function layerOfItem(kind: ItemKind): string {
  switch (kind) {
    case 'plan':
    case 'view3d':
    case 'elevation':
      return 'views';
    case 'schedule':
    case 'table':
      return 'schedules';
    case 'text':
    case 'callout':
      return 'text';
    case 'dim':
      return 'dims';
    case 'image':
      return 'pictures';
    default:
      return 'cad';
  }
}

/** Items whose frame is two end points rather than a box. */
export function isTwoPoint(kind: ItemKind): kind is 'line' | 'dim' {
  return kind === 'line' || kind === 'dim';
}

export const LINE_WEIGHTS = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1.0, 1.4];

export function emptyTitleBlock(): TitleBlock {
  return { project: '', address: '', client: '', designer: '', company: '', phone: '', date: '', revision: '', notes: '' };
}

export function defaultLayoutDefaults(): LayoutDefaults {
  return { paper: DEFAULT_PAPER, orientation: 'landscape', strip: 'auto', margin: 0.5 };
}

export function emptyLayout(): LayoutData {
  return { sheets: [], master: [], titleBlock: emptyTitleBlock(), defaults: defaultLayoutDefaults(), revisions: [] };
}

let counter = 0;
/** A short unique id. */
export function layoutId(prefix: string): string {
  counter += 1;
  return `${prefix}${Date.now().toString(36)}${counter.toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
}

/** The letter prefix of a sheet number ("A-3" -> "A"), default "A". */
export function numberPrefix(n: string): string {
  const m = /^\s*([A-Za-z]+)\s*-?\s*\d/.exec(n);
  return m ? m[1].toUpperCase() : 'A';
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

/** Parse a page range like "1-3, 5" (1-based page positions) into indices; null if it cannot be read. */
export function parsePageRange(text: string, count: number): number[] | null {
  const out: number[] = [];
  const parts = text.split(/[,;]+/).map((s) => s.trim()).filter(Boolean);
  if (!parts.length) return null;
  for (const p of parts) {
    const m = /^(\d+)\s*(?:-|–|to)\s*(\d+)$/i.exec(p);
    if (m) {
      let a = Number(m[1]);
      let b = Number(m[2]);
      if (a > b) [a, b] = [b, a];
      for (let i = a; i <= b; i++) if (i >= 1 && i <= count && !out.includes(i - 1)) out.push(i - 1);
    } else if (/^\d+$/.test(p)) {
      const i = Number(p);
      if (i >= 1 && i <= count && !out.includes(i - 1)) out.push(i - 1);
    } else return null;
  }
  return out.length ? out : null;
}

/**
 * Keep page numbers sequential: every sheet whose number was not typed by
 * the user is numbered by its position ("A-1", "A-2"...), keeping its letter
 * prefix. Chief's pages are numbered by position, so inserting a page moves
 * the following pages up one [M p.1417].
 */
export function autoNumberSheets(sheets: Sheet[]): void {
  sheets.forEach((s, i) => {
    if (!s.customNumber) s.number = `${numberPrefix(s.number)}-${i + 1}`;
  });
}

export function newSheet(layout: Pick<LayoutData, 'sheets' | 'defaults'>, name = 'Sheet'): Sheet {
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
  return titleCase(planTitleFor(levelName));
}

export function titleCase(s: string): string {
  return s.toLowerCase().replace(/\b[a-z]/g, (c) => c.toUpperCase());
}

export const SIDE_TITLES: Record<ElevationSide, string> = { front: 'FRONT ELEVATION', back: 'REAR ELEVATION', left: 'LEFT ELEVATION', right: 'RIGHT ELEVATION' };

// ---------------------------------------------------------------------------
// Migration and normalization (pure helpers, wired up in index.ts)

const num = (v: unknown, d: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : Number.isFinite(Number(v)) && v !== null && v !== '' ? Number(v) : d);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : v === undefined || v === null ? d : String(v));

const KINDS = new Set<ItemKind>(['plan', 'view3d', 'elevation', 'schedule', 'text', 'image', 'line', 'rect', 'circle', 'cloud', 'dim', 'callout', 'table']);
const SIDES = new Set(['front', 'back', 'left', 'right']);

/** Make raw item data valid (or null to drop it). `activeSet` is given to legacy plan views without a layer set. */
export function sanitizeItem(raw: unknown, firstLevelId: string, activeSet?: string): SheetItem | null {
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
  const weight = num(r.weight, 0.35);
  const color = str(r.color, '#000000') || '#000000';
  switch (kind) {
    case 'plan': {
      const it = {
        ...base,
        kind,
        levelId: str(r.levelId, firstLevelId) || firstLevelId,
        scale: isScaleId(r.scale) ? String(r.scale) : DEFAULT_SCALE,
        cx: num(r.cx, 0),
        cy: num(r.cy, 0),
        title: str(r.title),
        showTitle: r.showTitle !== false,
      } as PlanViewItem;
      if (!it.layerSetId && activeSet) it.layerSetId = activeSet;
      return it;
    }
    case 'view3d':
      return { ...base, kind, title: str(r.title), showTitle: r.showTitle !== false } as View3DItem;
    case 'elevation':
      return {
        ...base,
        kind,
        ...(SIDES.has(String(r.side)) ? { side: r.side as ElevationSide } : !r.cameraId ? { side: 'front' as const } : {}),
        scale: isScaleId(r.scale) ? String(r.scale) : DEFAULT_SCALE,
        cx: num(r.cx, 0),
        cy: num(r.cy, 0),
        title: str(r.title),
        showTitle: r.showTitle !== false,
      } as ElevationItem;
    case 'schedule':
      return { ...base, kind, scheduleId: str(r.scheduleId, 'room-schedule'), sumSimilar: !!r.sumSimilar, fontSize: num(r.fontSize, 8), showTitle: r.showTitle !== false } as ScheduleItem;
    case 'text':
      return { ...base, kind, text: str(r.text), fontSize: num(r.fontSize, 10) } as TextItem;
    case 'image':
      return { ...base, kind } as ImageItem;
    case 'line':
      return { ...base, kind, weight, color } as LineItem;
    case 'rect':
      return { ...base, kind, weight, color } as RectItem;
    case 'circle':
      return { ...base, kind, weight, color } as CircleItem;
    case 'cloud':
      return { ...base, kind, weight, color } as CloudItem;
    case 'dim':
      return { ...base, kind, offset: num(r.offset, 0.375), fontSize: num(r.fontSize, 8) } as DimItem;
    case 'callout':
      return { ...base, kind, shape: (['circle', 'hexagon', 'box', 'split'] as const).find((s) => s === r.shape) ?? 'circle', text: str(r.text), fontSize: num(r.fontSize, 10), weight } as CalloutItem;
    case 'table':
      return { ...base, kind, table: r.table === 'revisions' ? 'revisions' : 'pages', fontSize: num(r.fontSize, 8), showTitle: r.showTitle !== false } as TableItem;
  }
  return null;
}

/**
 * Fill defaults and repair a plan's layout data in place (runs on load).
 * Returns the legacy 3D renders (item id -> data URL) that were moved out of
 * the plan: 3D views are linked views now, rendered when needed.
 */
export function migrateLayout(d: { layout?: unknown; layoutImages?: unknown; levels: { id: string }[]; activeLayerSet?: string }): Map<string, string> {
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
  const items = (list: unknown): SheetItem[] => (Array.isArray(list) ? list : []).map((it) => sanitizeItem(it, firstLevel, d.activeLayerSet)).filter((it): it is SheetItem => !!it);
  const ids = new Set<string>();
  const sheets: Sheet[] = (Array.isArray(raw.sheets) ? raw.sheets : [])
    .filter((s): s is Record<string, unknown> => !!s && typeof s === 'object')
    .map((s, i) => {
      let id = str(s.id) || layoutId('sh');
      if (ids.has(id)) id = layoutId('sh');
      ids.add(id);
      const number = str(s.number) || `A-${i + 1}`;
      // Numbers typed by hand in older files (not "A-3" style) are kept as typed.
      const custom = s.customNumber === true || (s.customNumber === undefined && !/^\s*[A-Za-z]+\s*-\s*\d+\s*$/.test(number));
      return {
        ...s,
        id,
        number,
        ...(custom ? { customNumber: true } : { customNumber: undefined }),
        name: str(s.name) || 'Sheet',
        paper: isPaperId(s.paper) ? s.paper : defaults.paper,
        orientation: s.orientation === 'portrait' ? 'portrait' : s.orientation === 'landscape' ? 'landscape' : defaults.orientation,
        items: items(s.items),
      } as Sheet;
    });
  const revisions: Revision[] = (Array.isArray(raw.revisions) ? raw.revisions : [])
    .filter((r): r is Record<string, unknown> => !!r && typeof r === 'object')
    .map((r) => ({ id: str(r.id) || layoutId('rv'), number: str(r.number), date: str(r.date), description: str(r.description), by: str(r.by), ...(r.sheetId ? { sheetId: str(r.sheetId) } : {}) }));
  const hidden = Array.isArray(raw.hidden) ? raw.hidden.filter((h): h is string => typeof h === 'string') : [];
  autoNumberSheets(sheets);
  d.layout = { ...raw, sheets, master: items(raw.master), titleBlock, defaults, revisions, ...(hidden.length ? { hidden } : { hidden: undefined }) } as LayoutData;
  // Pictures: keep only those still used. 3D view renders leave the plan.
  const imgs = (d.layoutImages && typeof d.layoutImages === 'object' ? d.layoutImages : {}) as Record<string, unknown>;
  const used = new Set<string>();
  const legacy = new Map<string, string>();
  const all = [...sheets.flatMap((s) => s.items), ...(d.layout as LayoutData).master];
  for (const it of all) {
    if (it.kind === 'image' && it.imageId) used.add(it.imageId);
    if (it.kind === 'view3d' && it.imageId) {
      const src = imgs[it.imageId];
      if (typeof src === 'string') legacy.set(it.id, src);
      delete it.imageId;
    }
  }
  const kept: Record<string, string> = {};
  for (const [k, v] of Object.entries(imgs)) if (used.has(k) && typeof v === 'string') kept[k] = v;
  d.layoutImages = kept;
  return legacy;
}

/** Keep layout data consistent after an edit (cheap; runs after every commit). */
export function normalizeLayout(d: { layout?: LayoutData }): void {
  const layout = d.layout;
  if (!layout || !Array.isArray(layout.sheets)) return;
  if (!Array.isArray(layout.master)) layout.master = [];
  if (!Array.isArray(layout.revisions)) layout.revisions = [];
  // A view whose floor was deleted keeps its level id (it shows a placeholder;
  // undoing the deletion brings the floor back).
  const fix = (items: SheetItem[]): void => {
    for (const it of items) {
      if (!isTwoPoint(it.kind)) {
        if (!(it.w >= 0.05)) it.w = 0.05;
        if (!(it.h >= 0.05)) it.h = 0.05;
      }
    }
  };
  for (const s of layout.sheets) {
    if (!Array.isArray(s.items)) s.items = [];
    fix(s.items);
  }
  fix(layout.master);
  // Pages are numbered by position unless their number was typed.
  autoNumberSheets(layout.sheets);
}
