// Composes a layout sheet into vector elements (elements.ts) in paper inches:
// the border and title block, the page template (page 0) items, plan
// viewports (the print display list scaled to paper and clipped to the
// frame), linked 3D and elevation views, schedule tables (wrapped into
// columns), layout tables, text, pictures and the CAD objects drawn on the
// page. Both the SVG preview/print path and the PDF writer draw from this.
// Pure: plan data comes in through ComposeContext.

import type { Prim, Stroke } from '../../core/drawing';
import type { ScheduleSpec } from '../schedules/spec';
import type { ScheduleTable } from '../schedules/table';
import { BLACK, colorOr, parseColor, toGray, toInk, type Rgba } from './color';
import { composeCallout, composeCircle, composeCloud, composeDim, composeLine, composeRect } from './compose-cad';
import { pendingPlaceholder, plotLineElements, staleTag, type LinkedView } from './compose-views';
import { arcSegs, arcSweep, hatchSegments, rectsOverlap, type El, type Rect, type Seg, type StrokeStyle, type TextEl } from './elements';
import { CAPTION, lineEl, MM, PT as PT_, rectEl, stroke, textEl } from './els';
import { CAP_HEIGHT, fitSize, textWidth, wrapText } from './fonts';
import { layerOfItem, type ElevationItem, type LayoutDefaults, type PlanViewItem, type Revision, type ScheduleItem, type Sheet, type SheetItem, type TableItem, type TextItem, type TitleBlock, type View3DItem } from './model';
import { PX_IN, scaleById, sheetSize, zoomForScale, type Orientation } from './paper';

export const PT = PT_;
const TAU = Math.PI * 2;

export interface ImageInfo {
  src: string;
  /** Pixel size (for aspect ratio). */
  w: number;
  h: number;
}

/** A page as Layout Page Tables list it. */
export interface PageInfo {
  id: string;
  number: string;
  name: string;
  description?: string;
  inTable?: boolean;
}

/** What the composer needs from the running app (fakes in tests). */
export interface ComposeContext {
  /** The print display list of a level (`zoom` = display px per plan inch). */
  planPrims(levelId: string, layerSetId: string | undefined, zoom: number): Prim[];
  /** Name of a level, or null if it no longer exists. */
  levelName(levelId: string): string | null;
  schedule(id: string, sumSimilar: boolean, spec?: ScheduleSpec): ScheduleTable | null;
  image(id: string | undefined): ImageInfo | undefined;
  /** A linked view's content (3D views, elevations); null when there is none yet. */
  linked?(it: View3DItem | ElevationItem): LinkedView | null;
  /** Every page, in order (Layout Page Tables). */
  pages?: PageInfo[];
  /** Layout revisions (Revision Tables). */
  revisions?: Revision[];
  /** Page template (page 0) items drawn under every page's own. */
  master?: SheetItem[];
  /** Layout layers that are turned off (Layout Page Display Options). */
  hidden?: string[];
  /** A measured length as dimension text (default: inches). */
  formatLength?(inches: number): string;
  titleBlock: TitleBlock;
  defaults: LayoutDefaults;
  /** Today's date as shown in title blocks. */
  today: string;
  /** Composing for the on-screen editor: show placeholders that never print. */
  screen?: boolean;
}

export interface ComposedGroup {
  /** '__frame' for the border/title block, else the item id. */
  id: string;
  item?: SheetItem;
  /** Translation of the group (the item's x, y). */
  dx: number;
  dy: number;
  /** Elements in group-local coordinates. */
  elements: El[];
  /** The item's frame on the sheet (absolute paper inches): what handles resize. */
  bounds: Rect;
  /** Everything the item draws, including its title label (for hit-testing). */
  extent: Rect;
}

export interface SheetFrame {
  w: number;
  h: number;
  border: Rect;
  strip: Rect | null;
  stripSide: 'right' | 'bottom' | null;
  /** Where views go: inside the border, clear of the title strip. */
  drawable: Rect;
}

export interface ComposedSheet extends SheetFrame {
  groups: ComposedGroup[];
}

// ---------------------------------------------------------------------------
// Sheet frame

export function sheetFrame(paper: string, orientation: Orientation, defaults: LayoutDefaults): SheetFrame {
  const { w, h } = sheetSize(paper, orientation);
  const m = Math.max(0.1, Math.min(defaults.margin, Math.min(w, h) / 6));
  const border: Rect = { x: m, y: m, w: w - 2 * m, h: h - 2 * m };
  let side: 'right' | 'bottom' | null =
    defaults.strip === 'none' ? null : defaults.strip === 'right' || defaults.strip === 'bottom' ? defaults.strip : w >= h && w >= 16.5 ? 'right' : 'bottom';
  let strip: Rect | null = null;
  if (side === 'right') {
    const sw = clamp(w * 0.09, 2.25, 3.5);
    strip = { x: border.x + border.w - sw, y: border.y, w: sw, h: border.h };
  } else if (side === 'bottom') {
    const sh = clamp(h * 0.115, 0.95, 1.6);
    strip = { x: border.x, y: border.y + border.h - sh, w: border.w, h: sh };
  } else side = null;
  const pad = Math.max(w, h) >= 20 ? 0.3 : 0.2;
  const inner: Rect = {
    x: border.x + pad,
    y: border.y + pad,
    w: border.w - 2 * pad - (side === 'right' && strip ? strip.w : 0),
    h: border.h - 2 * pad - (side === 'bottom' && strip ? strip.h : 0),
  };
  return { w, h, border, strip, stripSide: side, drawable: inner };
}

const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v));

// ---------------------------------------------------------------------------
// Macros

export type MacroVars = Record<string, string>;

export function macroVars(ctx: Pick<ComposeContext, 'titleBlock' | 'today'>, sheet: Sheet, page: number, pages: number): MacroVars {
  const tb = ctx.titleBlock;
  return {
    page: String(page),
    numpages: String(pages),
    sheet_name: sheet.name,
    sheet_number: sheet.number,
    scale: sheetScaleText(sheet),
    project: tb.project,
    address: tb.address,
    client: tb.client,
    designer: tb.designer,
    company: tb.company,
    phone: tb.phone,
    date: tb.date || ctx.today,
    revision: tb.revision,
    notes: tb.notes,
    today: ctx.today,
  };
}

/** Replace %name% macros (case-insensitive); unknown macros stay as typed. */
export function expandMacros(text: string, vars: MacroVars): string {
  return text.replace(/%([a-z_]+)%/gi, (m, k: string) => vars[k.toLowerCase()] ?? m);
}

/** The sheet's scale for the title block: one plan scale, "AS NOTED" for several, "" for none. */
export function sheetScaleText(sheet: Sheet): string {
  const scales = new Set(sheet.items.filter((i): i is PlanViewItem | ElevationItem => i.kind === 'plan' || i.kind === 'elevation').map((i) => scaleById(i.scale).label));
  if (scales.size === 1) return [...scales][0];
  return scales.size > 1 ? 'AS NOTED' : '';
}

// ---------------------------------------------------------------------------
// Small element builders

/**
 * Wrapped text in a box starting at baseline y: returns elements and the
 * height used. Lines beyond maxLines are dropped (the last one gets "…").
 */
function textBlock(
  x: number,
  y: number,
  w: number,
  text: string,
  size: number,
  opts: { bold?: boolean; align?: 'left' | 'center' | 'right'; color?: Rgba; maxLines?: number; lineHeight?: number; shrink?: number } = {},
): { els: El[]; height: number } {
  if (!text) return { els: [], height: 0 };
  const max = opts.maxLines ?? Infinity;
  let lines = wrapText(text, w, size, opts.bold);
  // Titles may shrink (down to `shrink` × size) before lines are dropped.
  const min = size * (opts.shrink ?? 1);
  while (lines.length > max && size * 0.92 >= min) {
    size *= 0.92;
    lines = wrapText(text, w, size, opts.bold);
  }
  if (lines.length > max) {
    lines = lines.slice(0, max);
    let last = lines[max - 1];
    while (last.length > 1 && textWidth(`${last}…`, size, opts.bold) > w) last = last.slice(0, -1);
    lines[max - 1] = `${last}…`;
  }
  const lh = size * (opts.lineHeight ?? 1.22);
  const ax = opts.align === 'center' ? x + w / 2 : opts.align === 'right' ? x + w : x;
  const els = lines.map((l, i) => textEl(ax, y + i * lh, l, size, { bold: opts.bold, align: opts.align ?? 'left', color: opts.color }));
  return { els, height: (lines.length - 1) * lh + size };
}

// ---------------------------------------------------------------------------
// Title block

const RULE = 0.25 * MM;

function caption(x: number, y: number, text: string, size: number): TextEl {
  return textEl(x, y, text.toUpperCase(), size, { color: CAPTION, bold: true });
}

function titleBlockElements(f: SheetFrame, sheet: Sheet, vars: MacroVars, tb: TitleBlock, border = true): El[] {
  const big = Math.max(f.w, f.h) >= 22;
  const out: El[] = border ? [rectEl(f.border, { stroke: stroke(BLACK, (big ? 0.7 : 0.5) * MM) })] : [];
  const s = f.strip;
  if (!s || !f.stripSide) return out;
  out.push(f.stripSide === 'right' ? lineEl(s.x, s.y, s.x, s.y + s.h, stroke(BLACK, 0.5 * MM)) : lineEl(s.x, s.y, s.x + s.w, s.y, stroke(BLACK, 0.5 * MM)));
  const rule = stroke(BLACK, RULE);
  const sheetPage = `${vars.page} OF ${vars.numpages}`;
  if (f.stripSide === 'right') {
    const k = s.w / 3.25;
    const pad = 0.12 * k + 0.02;
    const iw = s.w - 2 * pad;
    const x = s.x + pad;
    const cap = 5.5 * PT * Math.max(k, 0.85);
    // Fixed-height sections from the top and bottom; notes take the middle.
    let y = s.y;
    const section = (h: number, draw: (top: number) => void, ruleBelow = true): void => {
      draw(y);
      y += h;
      if (ruleBelow) out.push(lineEl(s.x, y, s.x + s.w, y, rule));
    };
    // Company / designer
    section(1.05 * k, (top) => {
      out.push(caption(x, top + pad + cap, 'Designed by', cap));
      let yy = top + pad + cap + 13 * PT * k;
      const company = tb.company || tb.designer;
      const c = textBlock(x, yy, iw, company, 11 * PT * k, { bold: true, maxLines: 2, shrink: 0.7 });
      out.push(...c.els);
      yy += c.height + (c.height ? 9 * PT * k : 0);
      const lines = [tb.company && tb.designer ? tb.designer : '', tb.phone].filter(Boolean).join('\n');
      out.push(...textBlock(x, yy, iw, lines, 7.5 * PT * k, { maxLines: 2 }).els);
    });
    // Project
    section(1.6 * k, (top) => {
      out.push(caption(x, top + pad + cap, 'Project', cap));
      let yy = top + pad + cap + 15 * PT * k;
      const p = textBlock(x, yy, iw, tb.project, 13 * PT * k, { bold: true, maxLines: 2, shrink: 0.7 });
      out.push(...p.els);
      yy += p.height + (p.height ? 10 * PT * k : 0);
      const a = textBlock(x, yy, iw, tb.address, 8 * PT * k, { maxLines: 3 });
      out.push(...a.els);
      yy += a.height + (a.height ? 10 * PT * k : 0);
      if (tb.client) out.push(...textBlock(x, yy, iw, `Client: ${tb.client}`, 8 * PT * k, { maxLines: 2 }).els);
    });
    // Bottom-up: sheet number, sheet title, date/revision.
    const numH = 1.25 * k;
    const titleH = 0.9 * k;
    const dateH = 0.55 * k;
    const notesTop = y;
    const notesBottom = s.y + s.h - numH - titleH - dateH;
    if (notesBottom - notesTop > 0.3) {
      out.push(caption(x, notesTop + pad + cap, 'Notes', cap));
      const size = 7 * PT * k;
      const maxLines = Math.max(1, Math.floor((notesBottom - notesTop - pad * 2 - cap - 8 * PT) / (size * 1.25)));
      out.push(...textBlock(x, notesTop + pad + cap + 11 * PT * k, iw, tb.notes, size, { maxLines, lineHeight: 1.25 }).els);
    }
    y = notesBottom;
    out.push(lineEl(s.x, y, s.x + s.w, y, rule));
    // Date | revision
    const half = s.w / 2;
    out.push(lineEl(s.x + half, y, s.x + half, y + dateH, rule));
    out.push(caption(x, y + pad + cap, 'Date', cap));
    out.push(caption(s.x + half + pad, y + pad + cap, 'Revision', cap));
    const vs = 8.5 * PT * k;
    out.push(textEl(x, y + dateH - pad - 2 * PT, vars.date, fitSize(vars.date, half - 2 * pad, vs)));
    out.push(textEl(s.x + half + pad, y + dateH - pad - 2 * PT, tb.revision, fitSize(tb.revision, half - 2 * pad, vs)));
    y += dateH;
    out.push(lineEl(s.x, y, s.x + s.w, y, rule));
    // Sheet title + scale
    out.push(caption(x, y + pad + cap, 'Sheet title', cap));
    const st = textBlock(x, y + pad + cap + 14 * PT * k, iw, sheet.name.toUpperCase(), 11.5 * PT * k, { bold: true, maxLines: 2, shrink: 0.65 });
    out.push(...st.els);
    if (vars.scale) out.push(textEl(x, y + titleH - pad, `SCALE: ${vars.scale}`, fitSize(`SCALE: ${vars.scale}`, iw, 7.5 * PT * k), { color: CAPTION }));
    y += titleH;
    out.push(lineEl(s.x, y, s.x + s.w, y, stroke(BLACK, 0.5 * MM)));
    // Sheet number
    out.push(caption(x, y + pad + cap, 'Sheet', cap));
    const ns = fitSize(sheet.number, iw, 34 * PT * k, true);
    out.push(textEl(s.x + s.w / 2, y + numH * 0.62, sheet.number, ns, { bold: true, align: 'center' }));
    out.push(textEl(s.x + s.w / 2, y + numH - pad - 1 * PT, sheetPage, 8 * PT * k, { align: 'center', color: CAPTION, bold: true }));
    return out;
  }
  // Bottom strip: cells left to right.
  const k = s.h / 1.2;
  const pad = 0.08 * k + 0.02;
  const cap = 5.5 * PT * Math.max(k, 0.85);
  const fr = [0.2, 0.27, 0.18, 0.11, 0.15, 0.09];
  const xs: number[] = [s.x];
  for (const f of fr) xs.push(xs[xs.length - 1] + f * s.w);
  for (let i = 1; i < fr.length; i++) out.push(lineEl(xs[i], s.y, xs[i], s.y + s.h, i === fr.length - 1 ? stroke(BLACK, 0.5 * MM) : rule));
  const cell = (i: number): { x: number; w: number } => ({ x: xs[i] + pad, w: xs[i + 1] - xs[i] - 2 * pad });
  const top = s.y + pad + cap;
  const body = top + 12 * PT * k;
  {
    const c = cell(0);
    out.push(caption(c.x, top, 'Designed by', cap));
    const company = tb.company || tb.designer;
    const b = textBlock(c.x, body, c.w, company, 10 * PT * k, { bold: true, maxLines: 2, shrink: 0.7 });
    out.push(...b.els);
    const rest = [tb.company && tb.designer ? tb.designer : '', tb.phone].filter(Boolean).join('\n');
    out.push(...textBlock(c.x, body + b.height + (b.height ? 8 * PT * k : 0), c.w, rest, 7 * PT * k, { maxLines: 2 }).els);
  }
  {
    const c = cell(1);
    out.push(caption(c.x, top, 'Project', cap));
    const p = textBlock(c.x, body + 1 * PT, c.w, tb.project, 12 * PT * k, { bold: true, maxLines: 1, shrink: 0.65 });
    out.push(...p.els);
    const rest = [tb.address, tb.client ? `Client: ${tb.client}` : ''].filter(Boolean).join('\n');
    out.push(...textBlock(c.x, body + p.height + (p.height ? 9 * PT * k : 0), c.w, rest, 7 * PT * k, { maxLines: 3 }).els);
  }
  {
    const c = cell(2);
    out.push(caption(c.x, top, 'Notes', cap));
    const size = 6.5 * PT * k;
    const maxLines = Math.max(1, Math.floor((s.y + s.h - body) / (size * 1.25)));
    out.push(...textBlock(c.x, body, c.w, tb.notes, size, { maxLines, lineHeight: 1.25 }).els);
  }
  {
    const c = cell(3);
    out.push(lineEl(xs[3], s.y + s.h / 2, xs[4], s.y + s.h / 2, rule));
    out.push(caption(c.x, top, 'Date', cap));
    out.push(textEl(c.x, s.y + s.h / 2 - pad, vars.date, fitSize(vars.date, c.w, 8 * PT * k)));
    out.push(caption(c.x, s.y + s.h / 2 + pad + cap, 'Revision', cap));
    out.push(textEl(c.x, s.y + s.h - pad, tb.revision, fitSize(tb.revision, c.w, 8 * PT * k)));
  }
  {
    const c = cell(4);
    out.push(caption(c.x, top, 'Sheet title', cap));
    out.push(...textBlock(c.x, body + 1 * PT, c.w, sheet.name.toUpperCase(), 10 * PT * k, { bold: true, maxLines: 2, shrink: 0.6 }).els);
    if (vars.scale) out.push(textEl(c.x, s.y + s.h - pad, `SCALE: ${vars.scale}`, fitSize(`SCALE: ${vars.scale}`, c.w, 7 * PT * k), { color: CAPTION }));
  }
  {
    const c = cell(5);
    out.push(caption(c.x, top, 'Sheet', cap));
    const ns = fitSize(sheet.number, c.w, 26 * PT * k, true);
    out.push(textEl(c.x + c.w / 2, s.y + s.h * 0.66, sheet.number, ns, { bold: true, align: 'center' }));
    out.push(textEl(c.x + c.w / 2, s.y + s.h - pad, sheetPage, fitSize(sheetPage, c.w, 7 * PT * k, true), { align: 'center', color: CAPTION, bold: true }));
  }
  return out;
}

// ---------------------------------------------------------------------------
// Plan display list -> paper

export interface PlanMap {
  /** Paper inches per plan inch. */
  s: number;
  /** Plan point -> paper point. */
  map(p: { x: number; y: number }): { x: number; y: number };
}

/** Convert display-list prims to sheet elements. Prims entirely outside `clip` are skipped. */
export function primsToElements(prims: Prim[], m: PlanMap, clip: Rect, opts: { mono?: boolean } = {}): El[] {
  const out: El[] = [];
  const s = m.s;
  const cull: Rect = { x: clip.x - 0.25, y: clip.y - 0.25, w: clip.w + 0.5, h: clip.h + 0.5 };
  const ink = (c: Rgba): Rgba => (opts.mono ? toInk(c) : c);
  const paint = (c: Rgba): Rgba => (opts.mono ? toGray(c) : c);
  const strokeOf = (st: Stroke): StrokeStyle => {
    const w = st.planWidth !== undefined ? st.planWidth * s : (st.width ?? 1) * PX_IN;
    const dash = st.dash?.length ? st.dash.map((d) => Math.max(d * PX_IN, 0.002)) : undefined;
    return stroke(ink(colorOr(st.color, BLACK)), Math.max(w, 0.003), dash);
  };
  for (const prim of prims) {
    if (prim.k === 'poly') {
      if (prim.pts.length < 2) continue;
      const pts = prim.pts.map((p) => m.map(p));
      const bb = boundsOfPts(pts);
      if (!rectsOverlap(bb, cull)) continue;
      const segs: Seg[] = pts.map((p, i) => ({ k: i ? 'L' : 'M', x: p.x, y: p.y }));
      if (prim.closed) segs.push({ k: 'Z' });
      const fillC = prim.fill ? parseColor(prim.fill) : null;
      const fill = fillC && fillC.a > 0 ? paint(fillC) : undefined;
      const st = prim.stroke ? strokeOf(prim.stroke) : undefined;
      const hatch = prim.hatch && prim.closed && pts.length >= 3 ? prim.hatch : undefined;
      if (hatch) {
        if (fill) out.push({ t: 'path', segs, fill });
        const hc = ink(colorOr(hatch.color, BLACK));
        const sp = hatch.spacing * s;
        if (!(sp >= 0.02)) {
          out.push({ t: 'path', segs, fill: { ...paint(colorOr(hatch.color, BLACK)), a: hc.a * 0.25 } });
        } else {
          const hs: Seg[] = [];
          for (const ang of hatch.cross ? [hatch.angle, hatch.angle + 90] : [hatch.angle]) {
            for (const [a, b] of hatchSegments(pts, sp, ang)) hs.push({ k: 'M', x: a.x, y: a.y }, { k: 'L', x: b.x, y: b.y });
          }
          if (hs.length) out.push({ t: 'path', segs: hs, stroke: stroke(hc, 0.75 * PX_IN) });
        }
        if (st) out.push({ t: 'path', segs, stroke: st });
      } else if (fill || st) {
        out.push({ t: 'path', segs, ...(fill ? { fill } : {}), ...(st ? { stroke: st } : {}) });
      }
    } else if (prim.k === 'arc') {
      const c = m.map(prim.c);
      const r = prim.r * s;
      if (!(r > 0)) continue;
      if (!rectsOverlap({ x: c.x - r, y: c.y - r, w: 2 * r, h: 2 * r }, cull)) continue;
      const sweep = arcSweep(prim.a0, prim.a1, !!prim.ccw);
      if (Math.abs(sweep) < 1e-9) continue;
      const segs = arcSegs(c.x, c.y, r, prim.a0, sweep);
      if (Math.abs(sweep) >= TAU - 1e-9) segs.push({ k: 'Z' });
      const fillC = prim.fill ? parseColor(prim.fill) : null;
      const fill = fillC && fillC.a > 0 ? paint(fillC) : undefined;
      const st = prim.stroke ? strokeOf(prim.stroke) : undefined;
      if (fill || st) out.push({ t: 'path', segs, ...(fill ? { fill } : {}), ...(st ? { stroke: st } : {}) });
    } else if (prim.k === 'text') {
      const size = prim.px !== undefined ? prim.px * PX_IN : prim.size * s;
      if (!(size >= 1.5 * PT) || !prim.text) continue;
      const at = m.map(prim.at);
      if (!rectsOverlap({ x: at.x - 1, y: at.y - 0.5, w: 2, h: 1 }, cull)) continue;
      const lines = prim.text.split('\n');
      const lh = size * 1.2;
      const n = lines.length;
      const ang = prim.angle ?? 0;
      const cos = Math.cos(ang);
      const sin = Math.sin(ang);
      // Canvas-style anchor (top/middle/bottom of the em box) -> alphabetic baseline per line.
      const base = prim.baseline ?? 'middle';
      const startY = base === 'top' ? 0 : base === 'bottom' ? -(n - 1) * lh : (-(n - 1) * lh) / 2;
      const toBase = base === 'top' ? 0.8 * size : base === 'bottom' ? -0.21 * size : (CAP_HEIGHT / 2) * size;
      const loc = (lx: number, ly: number): { x: number; y: number } => ({ x: at.x + lx * cos - ly * sin, y: at.y + lx * sin + ly * cos });
      const align = prim.align ?? 'center';
      if (prim.bg) {
        const bg = parseColor(prim.bg);
        if (bg && bg.a > 0) {
          const w = Math.max(...lines.map((l) => textWidth(l, size, prim.bold))) + size * 0.6;
          const h = lh * n + size * 0.2;
          const left = align === 'left' ? -size * 0.3 : align === 'right' ? -w + size * 0.3 : -w / 2;
          const top = base === 'top' ? -size * 0.1 : base === 'bottom' ? -h + size * 0.1 : -h / 2;
          const corners = [loc(left, top), loc(left + w, top), loc(left + w, top + h), loc(left, top + h)];
          out.push({ t: 'path', segs: [...corners.map((p, i) => ({ k: (i ? 'L' : 'M') as 'L' | 'M', x: p.x, y: p.y })), { k: 'Z' }], fill: paint(bg) });
        }
      }
      const color = ink(colorOr(prim.color, { r: 42, g: 41, b: 37, a: 1 }));
      lines.forEach((line, i) => {
        if (!line) return;
        const p = loc(0, startY + i * lh + toBase);
        out.push(textEl(p.x, p.y, line, size, { bold: prim.bold, italic: prim.italic, align, color, angle: ang }));
      });
    } else if (prim.k === 'image') {
      const at = m.map(prim.at);
      const w = prim.w * s;
      const h = prim.h * s;
      if (!(w > 0 && h > 0)) continue;
      const reach = Math.hypot(w, h);
      if (!rectsOverlap({ x: at.x - reach, y: at.y - reach, w: 2 * reach, h: 2 * reach }, cull)) continue;
      out.push({ t: 'image', x: at.x, y: at.y, w, h, src: prim.src, ...(prim.opacity !== undefined ? { opacity: prim.opacity } : {}), ...(prim.angle ? { angle: prim.angle } : {}) });
    }
  }
  return out;
}

function boundsOfPts(pts: { x: number; y: number }[]): Rect {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const p of pts) {
    if (p.x < x0) x0 = p.x;
    if (p.y < y0) y0 = p.y;
    if (p.x > x1) x1 = p.x;
    if (p.y > y1) y1 = p.y;
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

// ---------------------------------------------------------------------------
// Items

interface ItemResult {
  elements: El[];
  /** Local (relative to the item's x, y) frame and extent. */
  frame: Rect;
  extent: Rect;
}

/** Title (and optional scale line) under a view frame, in local coordinates. Returns height used. */
function viewLabel(out: El[], x: number, y: number, title: string, sub: string): number {
  if (!title && !sub) return 0;
  const ts = 12 * PT;
  const tw = title ? textWidth(title, ts, true) : 0;
  let yy = y + 0.12 + ts * CAP_HEIGHT;
  if (title) out.push(textEl(x, yy, title, ts, { bold: true }));
  const lineW = Math.max(tw, sub ? textWidth(sub, 7.5 * PT) : 0, 1.5);
  yy += 4 * PT;
  out.push(lineEl(x, yy, x + lineW, yy, stroke(BLACK, 0.5 * MM)));
  if (sub) {
    yy += 9.5 * PT;
    out.push(textEl(x, yy, sub, 7.5 * PT, { color: { r: 40, g: 40, b: 40, a: 1 } }));
  }
  return yy - y + 3 * PT;
}

function composePlanView(ctx: ComposeContext, it: PlanViewItem): ItemResult {
  const sc = scaleById(it.scale);
  const s = sc.ratio;
  const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
  const out: El[] = [];
  const name = ctx.levelName(it.levelId);
  if (name !== null) {
    const prims = ctx.planPrims(it.levelId, it.layerSetId, zoomForScale(s));
    const m: PlanMap = { s, map: (p) => ({ x: it.w / 2 + (p.x - it.cx) * s, y: it.h / 2 + (p.y - it.cy) * s }) };
    const children = primsToElements(prims, m, frame, { mono: it.mono });
    out.push({ t: 'group', clip: frame, children });
  } else if (ctx.screen) {
    out.push(rectEl(frame, { fill: { r: 246, g: 244, b: 239, a: 1 }, stroke: stroke(CAPTION, 0.25 * MM, [0.08, 0.06]) }));
    out.push(textEl(it.w / 2, it.h / 2, 'The floor shown here was deleted — pick another floor', Math.min(10 * PT, it.w / 40), { align: 'center', color: CAPTION }));
  }
  if (it.border) out.push(rectEl(frame, { stroke: stroke(BLACK, 0.35 * MM) }));
  const lh = it.showTitle ? viewLabel(out, 0, it.h, it.title, `SCALE: ${sc.label}`) : 0;
  return { elements: out, frame, extent: { x: 0, y: 0, w: Math.max(it.w, lh ? 1.5 : 0), h: it.h + lh } };
}

function composeView3D(ctx: ComposeContext, it: View3DItem): ItemResult {
  const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
  const out: El[] = [];
  const link = ctx.linked?.(it) ?? null;
  const legacy = !link && it.imageId ? ctx.image(it.imageId) : undefined;
  const img = link?.image ?? legacy;
  if (link?.lines && link.view) {
    // Plot Lines on white: the view's half height fills half the frame.
    const v = link.view;
    const k = it.h / 2 / Math.max(v.halfH, 1e-9);
    out.push({ t: 'group', clip: frame, children: plotLineElements(link.lines, (x, y) => ({ x: it.w / 2 + (x - v.cx) * k, y: it.h / 2 - (y - v.cy) * k })) });
  } else if (img && img.w > 0 && img.h > 0) {
    // Cover the frame, cropping the overflow.
    const k = Math.max(it.w / img.w, it.h / img.h);
    const w = img.w * k;
    const h = img.h * k;
    out.push({ t: 'group', clip: frame, children: [{ t: 'image', x: (it.w - w) / 2, y: (it.h - h) / 2, w, h, src: img.src }] });
  } else if (ctx.screen) {
    pendingPlaceholder(out, frame, link?.pending || ctx.linked ? 'Generating 3D view…' : '3D view not generated yet — use Update View');
  }
  if (it.border !== false) out.push(rectEl(frame, { stroke: stroke(BLACK, 0.35 * MM) }));
  if (ctx.screen) staleTag(out, frame, link);
  const lh = it.showTitle ? viewLabel(out, 0, it.h, it.title, '') : 0;
  return { elements: out, frame, extent: { x: 0, y: 0, w: it.w, h: it.h + lh } };
}

function composeElevation(ctx: ComposeContext, it: ElevationItem): ItemResult {
  const sc = scaleById(it.scale);
  const s = sc.ratio;
  const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
  const out: El[] = [];
  const link = ctx.linked?.(it) ?? null;
  if (link?.lines) {
    const map = (x: number, y: number): { x: number; y: number } => ({ x: it.w / 2 + (x - it.cx) * s, y: it.h / 2 - (y - it.cy) * s });
    out.push({ t: 'group', clip: frame, children: plotLineElements(link.lines, map) });
  } else if (ctx.screen) {
    pendingPlaceholder(out, frame, 'Generating elevation…');
  }
  if (it.border) out.push(rectEl(frame, { stroke: stroke(BLACK, 0.35 * MM) }));
  if (ctx.screen) staleTag(out, frame, link);
  const lh = it.showTitle ? viewLabel(out, 0, it.h, it.title, `SCALE: ${sc.label}`) : 0;
  return { elements: out, frame, extent: { x: 0, y: 0, w: Math.max(it.w, lh ? 1.5 : 0), h: it.h + lh } };
}

// ---------------------------------------------------------------------------
// Schedules and layout tables

/** Gap between wrapped tables of one schedule. */
export const WRAP_GAP = 0.25;

interface TableMetrics {
  size: number;
  widths: number[];
  W: number;
  rowH: number;
  titleH: number;
  headH: number;
  pad: number;
}

/** Column widths and row heights of a table laid out at width w (type shrinks to fit, down to 4 pt). */
function tableMetrics(table: ScheduleTable, w: number, fontSize: number, showTitle: boolean): TableMetrics & { naturalWidth: number } {
  let size = Math.max(4, fontSize) * PT;
  const pad = (z: number): number => z * 0.55;
  const natural = (z: number): number[] =>
    table.columns.map((c, i) => {
      let cw = table.headings === false ? 0 : textWidth(c.label.toUpperCase(), z * 0.92, true);
      for (const r of table.rows) cw = Math.max(cw, textWidth(r[i] ?? '', z));
      if (table.totals) cw = Math.max(cw, textWidth(table.totals[i] ?? '', z, true));
      return cw + 2 * pad(z);
    });
  let widths = natural(size);
  let total = widths.reduce((a, b) => a + b, 0);
  const naturalWidth = total;
  if (total > w && total > 0) {
    size = Math.max(4 * PT, (size * w) / total);
    widths = natural(size);
    total = widths.reduce((a, b) => a + b, 0);
  }
  const extra = Math.max(0, w - total);
  widths = widths.map((cw) => cw + (total > 0 ? (extra * cw) / total : 0));
  const W = widths.reduce((a, b) => a + b, 0);
  const rowH = size * 1.85;
  return { size, widths, W, rowH, titleH: showTitle ? size * 1.3 * 1.85 : 0, headH: table.headings === false ? 0 : rowH, pad: pad(size), naturalWidth };
}

/** One table block: optional title, heading row, the given rows, optional totals. */
function tableBlock(table: ScheduleTable, m: TableMetrics, rows: string[][], opts: { title: string | null; titleSpace: boolean; totals: boolean; emptyText?: string }): { elements: El[]; height: number } {
  const out: El[] = [];
  const thin = stroke(BLACK, 0.18 * MM);
  const heavy = stroke(BLACK, 0.5 * MM);
  const { size, widths, W, rowH } = m;
  let y = 0;
  if (opts.title !== null) {
    const ts = size * 1.3;
    const t = opts.title.toUpperCase();
    out.push(textEl(W / 2, y + ts * 1.25, t, fitSize(t, W, ts, true), { bold: true, align: 'center' }));
  }
  if (opts.title !== null || opts.titleSpace) y += m.titleH;
  const top = y;
  const xs: number[] = [0];
  for (const w of widths) xs.push(xs[xs.length - 1] + w);
  const ax = (i: number, s: number): number => {
    const col = table.columns[i];
    return col.align === 'right' ? xs[i + 1] - s * 0.55 : col.align === 'center' ? (xs[i] + xs[i + 1]) / 2 : xs[i] + s * 0.55;
  };
  if (table.headings !== false) {
    out.push(rectEl({ x: 0, y, w: W, h: rowH }, { fill: { r: 232, g: 230, b: 224, a: 1 } }));
    table.columns.forEach((c, i) => {
      const hs = size * 0.92;
      const label = c.label.toUpperCase();
      out.push(textEl(ax(i, size), y + rowH / 2 + (CAP_HEIGHT * hs) / 2, label, fitSize(label, widths[i] - m.pad, hs, true), { bold: true, align: c.align }));
    });
    y += rowH;
    out.push(lineEl(0, y, W, y, stroke(BLACK, 0.35 * MM)));
  }
  if (!rows.length && opts.emptyText) {
    out.push(textEl(W / 2, y + rowH / 2 + (CAP_HEIGHT * size) / 2, opts.emptyText, size, { align: 'center', color: CAPTION, italic: true }));
    y += rowH;
  }
  rows.forEach((r, ri) => {
    if (ri % 2 === 1) out.push(rectEl({ x: 0, y, w: W, h: rowH }, { fill: { r: 247, g: 246, b: 242, a: 1 } }));
    r.forEach((cell, i) => {
      if (cell) out.push(textEl(ax(i, size), y + rowH / 2 + (CAP_HEIGHT * size) / 2, cell, size, { align: table.columns[i].align }));
    });
    y += rowH;
    if (ri < rows.length - 1) out.push(lineEl(0, y, W, y, thin));
  });
  if (opts.totals && table.totals) {
    out.push(lineEl(0, y, W, y, stroke(BLACK, 0.35 * MM)));
    table.totals.forEach((cell, i) => {
      if (cell) out.push(textEl(ax(i, size), y + rowH / 2 + (CAP_HEIGHT * size) / 2, cell, size, { bold: true, align: table.columns[i].align }));
    });
    y += rowH;
  }
  for (let i = 1; i < xs.length - 1; i++) out.push(lineEl(xs[i], top, xs[i], y, thin));
  if (y > top) out.push(rectEl({ x: 0, y: top, w: W, h: y - top }, { stroke: heavy }));
  return { elements: out, height: y };
}

export interface ScheduleLayout {
  elements: El[];
  /** Overall size of all wrapped tables. */
  width: number;
  height: number;
  /** Width of one table at its natural size (no shrinking). */
  naturalWidth: number;
  /** Number of wrapped tables. */
  tables: number;
}

/**
 * Lay out a schedule item: rows [rowFrom, rowTo), wrapped into tables at
 * most `wrap` tall placed left to right [M p.722], each table `w` wide and
 * repeating the heading row. The title shows on the first table only, with
 * room kept above the others so their headings line up; the totals row ends
 * the last table.
 */
export function composeSchedule(
  table: ScheduleTable | null,
  it: Pick<ScheduleItem, 'w' | 'fontSize' | 'showTitle'> & Partial<Pick<ScheduleItem, 'wrap' | 'rowFrom' | 'rowTo'>>,
): ScheduleLayout {
  if (!table) {
    const out: El[] = [rectEl({ x: 0, y: 0, w: it.w, h: 0.5 }, { stroke: stroke(BLACK, 0.18 * MM) })];
    out.push(textEl(it.w / 2, 0.3, 'Schedule not available', 8 * PT, { align: 'center', color: CAPTION }));
    return { elements: out, width: it.w, height: 0.5, naturalWidth: it.w, tables: 1 };
  }
  const m = tableMetrics(table, it.w, it.fontSize, it.showTitle);
  const from = Math.max(0, Math.min(table.rows.length, it.rowFrom ?? 0));
  const to = Math.max(from, Math.min(table.rows.length, it.rowTo ?? table.rows.length));
  const rows = table.rows.slice(from, to);
  const last = to >= table.rows.length;
  const title = it.showTitle ? (from > 0 ? `${table.title} (continued)` : table.title) : null;
  const chunks = wrapRows(rows.length, m, it.wrap, last && !!table.totals);
  const out: El[] = [];
  let x = 0;
  let height = 0;
  chunks.forEach(([a, b], i) => {
    const blk = tableBlock(table, m, rows.slice(a, b), {
      title: i === 0 ? title : null,
      titleSpace: i > 0 && !!title,
      totals: last && i === chunks.length - 1,
      emptyText: rows.length ? undefined : 'No items',
    });
    out.push(i === 0 ? { t: 'group', children: blk.elements } : { t: 'group', dx: x, children: blk.elements });
    height = Math.max(height, blk.height);
    x += m.W + WRAP_GAP;
  });
  return { elements: out, width: x - WRAP_GAP, height, naturalWidth: m.naturalWidth, tables: chunks.length };
}

/** Row and heading heights of a schedule laid out at width w (for flowing tables onto pages). */
export function scheduleMetrics(table: ScheduleTable, w: number, fontSize: number, showTitle = true): { rowH: number; titleH: number; headH: number; tableW: number; naturalWidth: number } {
  const m = tableMetrics(table, w, fontSize, showTitle);
  return { rowH: m.rowH, titleH: m.titleH, headH: m.headH, tableW: m.W, naturalWidth: m.naturalWidth };
}

/** Split n rows into tables no taller than `wrap` (all in one table without it). */
export function wrapRows(n: number, m: Pick<TableMetrics, 'rowH' | 'titleH' | 'headH'>, wrap: number | undefined, totals: boolean): [number, number][] {
  if (!wrap || !(wrap > 0) || n === 0) return [[0, n]];
  const per = Math.max(1, Math.floor((wrap - m.titleH - m.headH + 1e-9) / m.rowH));
  const out: [number, number][] = [];
  for (let a = 0; a < n; a += per) out.push([a, Math.min(n, a + per)]);
  // The totals row must fit under the last table too.
  if (totals) {
    const lastRows = out[out.length - 1][1] - out[out.length - 1][0];
    if (lastRows + 1 > per) {
      const [a, b] = out[out.length - 1];
      if (b - a > 1) {
        out[out.length - 1] = [a, b - 1];
        out.push([b - 1, b]);
      }
    }
  }
  return out;
}

/** The display table of a Layout Page Table or Revision Table. */
export function layoutTable(ctx: Pick<ComposeContext, 'pages' | 'revisions'>, it: TableItem, sheetId: string | null): ScheduleTable {
  if (it.table === 'revisions') {
    const revs = (ctx.revisions ?? []).filter((r) => !r.sheetId || r.sheetId === sheetId);
    return {
      title: 'Revisions',
      columns: [
        { key: 'number', label: 'Rev.', align: 'center' },
        { key: 'date', label: 'Date', align: 'left' },
        { key: 'description', label: 'Description', align: 'left' },
        { key: 'by', label: 'By', align: 'center' },
      ],
      rows: revs.map((r) => [r.number, r.date, r.description, r.by]),
      totals: null,
    };
  }
  const pages = (ctx.pages ?? []).filter((p) => p.inTable !== false);
  return {
    title: 'Sheet Index',
    columns: [
      { key: 'number', label: 'Sheet', align: 'center' },
      { key: 'name', label: 'Title', align: 'left' },
      { key: 'description', label: 'Description', align: 'left' },
    ],
    rows: pages.map((p) => [p.number, p.name, p.description ?? '']),
    totals: null,
  };
}

function composeText(it: TextItem, vars: MacroVars): ItemResult {
  const size = Math.max(2, it.fontSize) * PT;
  const pad = it.border ? Math.max(0.06, size * 0.5) : 0;
  const text = expandMacros(it.text, vars);
  const color = colorOr(it.color, BLACK);
  const lines = wrapText(text || ' ', Math.max(0.1, it.w - 2 * pad), size, it.bold);
  const lh = size * 1.25;
  const h = pad * 2 + (lines.length - 1) * lh + size * (1 + 0.21);
  const align = it.align ?? 'left';
  const ax = align === 'center' ? it.w / 2 : align === 'right' ? it.w - pad : pad;
  const out: El[] = [];
  lines.forEach((l, i) => {
    if (l) out.push(textEl(ax, pad + size * 0.93 + i * lh, l, size, { bold: it.bold, align, color }));
  });
  if (it.border) out.push(rectEl({ x: 0, y: 0, w: it.w, h }, { stroke: stroke(color, 0.35 * MM) }));
  const frame = { x: 0, y: 0, w: it.w, h };
  return { elements: out, frame, extent: frame };
}

/** Defaults for dimension text when the context gives no formatter: inches to 1/16. */
export function inchText(v: number): string {
  const sixteenths = Math.round(Math.abs(v) * 16);
  const whole = Math.floor(sixteenths / 16);
  let frac = sixteenths - whole * 16;
  let den = 16;
  while (frac && frac % 2 === 0) {
    frac /= 2;
    den /= 2;
  }
  const f = frac ? `${frac}/${den}` : '';
  return `${v < 0 ? '-' : ''}${whole || !f ? whole : ''}${whole && f ? ' ' : ''}${f}"`;
}

/** Composition extras the sheet passes to items. */
interface ItemEnv {
  sheetId: string | null;
  /** Paper inches per measured inch for a dimension (resolved from the view under it). */
  dimRatio?: number;
}

export function composeItem(ctx: ComposeContext, it: SheetItem, vars: MacroVars, env: ItemEnv = { sheetId: null }): ItemResult {
  switch (it.kind) {
    case 'plan':
      return composePlanView(ctx, it);
    case 'view3d':
      return composeView3D(ctx, it);
    case 'elevation':
      return composeElevation(ctx, it);
    case 'schedule': {
      const r = composeSchedule(ctx.schedule(it.scheduleId, it.sumSimilar, it.spec), it);
      const frame = { x: 0, y: 0, w: r.width, h: r.height };
      return { elements: r.elements, frame, extent: frame };
    }
    case 'table': {
      const r = composeSchedule(layoutTable(ctx, it, env.sheetId), { w: it.w, fontSize: it.fontSize, showTitle: it.showTitle });
      const frame = { x: 0, y: 0, w: r.width, h: r.height };
      return { elements: r.elements, frame, extent: frame };
    }
    case 'text':
      return composeText(it, vars);
    case 'image': {
      const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
      const out: El[] = [];
      const img = ctx.image(it.imageId);
      if (img && img.w > 0 && img.h > 0) {
        const k = Math.min(it.w / img.w, it.h / img.h);
        out.push({ t: 'image', x: (it.w - img.w * k) / 2, y: (it.h - img.h * k) / 2, w: img.w * k, h: img.h * k, src: img.src });
      } else if (ctx.screen) {
        out.push(rectEl(frame, { fill: { r: 236, g: 234, b: 228, a: 1 } }));
        out.push(textEl(it.w / 2, it.h / 2, 'No picture', 9 * PT, { align: 'center', color: CAPTION }));
      }
      if (it.border) out.push(rectEl(frame, { stroke: stroke(BLACK, 0.35 * MM) }));
      return { elements: out, frame, extent: frame };
    }
    case 'line':
      return composeLine(it);
    case 'rect':
      return composeRect(it);
    case 'circle':
      return composeCircle(it);
    case 'cloud':
      return composeCloud(it);
    case 'dim': {
      const ratio = env.dimRatio ?? 1;
      const fmt = ratio === 1 && (it.measure === 'page' || !it.measure || it.measure === 'auto') ? inchText : ctx.formatLength ?? inchText;
      return composeDim(it, ratio, fmt);
    }
    case 'callout':
      return composeCallout(it);
  }
}

/** The drawing scale a dimension measures at: its own, or that of the view under its middle (else 1:1 paper). */
export function dimRatio(it: Extract<SheetItem, { kind: 'dim' }>, items: SheetItem[]): number {
  if (it.measure && it.measure !== 'auto' && it.measure !== 'page') return scaleById(it.measure).ratio;
  if (it.measure === 'page') return 1;
  const mx = it.x + it.w / 2;
  const my = it.y + it.h / 2;
  // The view under the dimension's middle, else the nearest view within an inch of it (a dimension drawn just outside a view's frame).
  let best: { d: number; ratio: number } | null = null;
  for (let i = items.length - 1; i >= 0; i--) {
    const v = items[i];
    if (v.kind !== 'plan' && v.kind !== 'elevation') continue;
    const dx = Math.max(v.x - mx, 0, mx - (v.x + v.w));
    const dy = Math.max(v.y - my, 0, my - (v.y + v.h));
    const d = Math.hypot(dx, dy);
    if (d === 0) return scaleById(v.scale).ratio;
    if (d <= 1 && (!best || d < best.d)) best = { d, ratio: scaleById(v.scale).ratio };
  }
  return best?.ratio ?? 1;
}

/** Group id prefix of page template (page 0) items drawn on a page. */
export const MASTER_PREFIX = 'm:';

/**
 * Compose a whole sheet. `page` is 1-based. `opts.master` = the sheet is
 * the page template itself (its items are the page's own; nothing is
 * drawn under them).
 */
export function composeSheet(ctx: ComposeContext, sheet: Sheet, page: number, pages: number, opts: { master?: boolean } = {}): ComposedSheet {
  const f = sheetFrame(sheet.paper, sheet.orientation, ctx.defaults);
  const vars = macroVars(ctx, sheet, page, pages);
  const groups: ComposedGroup[] = [{ id: '__frame', dx: 0, dy: 0, elements: titleBlockElements(f, sheet, vars, ctx.titleBlock, ctx.defaults.border !== false), bounds: f.border, extent: f.border }];
  const hidden = new Set(ctx.hidden ?? []);
  const add = (it: SheetItem, prefix: string, all: SheetItem[]): void => {
    if (hidden.has(layerOfItem(it.kind))) return;
    let r: ItemResult;
    try {
      r = composeItem(ctx, it, vars, { sheetId: opts.master ? null : sheet.id, ...(it.kind === 'dim' ? { dimRatio: dimRatio(it, all) } : {}) });
    } catch (err) {
      console.error(`Layout item ${it.kind} failed`, err);
      r = { elements: [], frame: { x: 0, y: 0, w: Math.abs(it.w), h: Math.abs(it.h) }, extent: { x: 0, y: 0, w: Math.abs(it.w), h: Math.abs(it.h) } };
    }
    const abs = (q: Rect): Rect => ({ x: q.x + it.x, y: q.y + it.y, w: q.w, h: q.h });
    groups.push({ id: prefix + it.id, item: prefix ? undefined : it, dx: it.x, dy: it.y, elements: r.elements, bounds: abs(r.frame), extent: abs(r.extent) });
  };
  if (!opts.master && !sheet.noMaster) for (const it of ctx.master ?? []) add(it, MASTER_PREFIX, ctx.master ?? []);
  for (const it of sheet.items) add(it, '', sheet.items);
  return { ...f, groups };
}

/** All of a composed sheet's elements (for the writers). */
export function sheetElements(c: ComposedSheet): El[] {
  return c.groups.map((g) => ({ t: 'group', dx: g.dx, dy: g.dy, children: g.elements }) as El);
}

// ---------------------------------------------------------------------------
// Print styles

export type ColorMode = 'color' | 'gray' | 'bw';

/**
 * Restyle composed elements for output: Print in Color off gives grayscale
 * (fills grey, lines and text black) or black & white (everything black or
 * white); without line weights every line prints as a fine line.
 */
export function printStyle(els: El[], opts: { color?: ColorMode; lineWeights?: boolean }): El[] {
  const mode = opts.color ?? 'color';
  const weights = opts.lineWeights !== false;
  if (mode === 'color' && weights) return els;
  const ink = (c: Rgba): Rgba => (mode === 'color' ? c : toInk(c));
  const paint = (c: Rgba): Rgba => (mode === 'color' ? c : mode === 'gray' ? toGray(c) : lightnessBW(c));
  const fine = 0.13 * MM;
  const walk = (list: El[]): El[] =>
    list.map((el) => {
      switch (el.t) {
        case 'group':
          return { ...el, children: walk(el.children) };
        case 'text':
          return { ...el, color: ink(el.color) };
        case 'path':
          return {
            ...el,
            ...(el.fill ? { fill: paint(el.fill) } : {}),
            ...(el.stroke ? { stroke: { ...el.stroke, color: ink(el.stroke.color), width: weights ? el.stroke.width : Math.min(el.stroke.width, fine) } } : {}),
          };
        default:
          return el;
      }
    });
  return walk(els);
}

function lightnessBW(c: Rgba): Rgba {
  const l = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
  return l > 127 ? { r: 255, g: 255, b: 255, a: c.a } : { r: 0, g: 0, b: 0, a: c.a };
}
