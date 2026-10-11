// Composes a layout sheet into vector elements (elements.ts) in paper inches:
// the border and title block, plan viewports (the print display list scaled
// to paper and clipped to the frame), 3D view images, schedule tables, text,
// images, lines and rectangles. Both the SVG preview/print path and the PDF
// writer draw from this. Pure: plan data comes in through ComposeContext.

import type { Prim, Stroke } from '../../core/drawing';
import type { ScheduleTable } from '../schedules/table';
import { BLACK, colorOr, parseColor, toGray, toInk, type Rgba } from './color';
import { arcSegs, arcSweep, hatchSegments, normRect, rectSegs, rectsOverlap, type El, type PathEl, type Rect, type Seg, type StrokeStyle, type TextEl } from './elements';
import { CAP_HEIGHT, fitSize, textWidth, wrapText } from './fonts';
import type { LayoutDefaults, PlanViewItem, ScheduleItem, Sheet, SheetItem, TextItem, TitleBlock, View3DItem } from './model';
import { PX_IN, scaleById, sheetSize, zoomForScale, type Orientation } from './paper';

export const PT = 1 / 72;
const MM = 1 / 25.4;
const TAU = Math.PI * 2;

export interface ImageInfo {
  src: string;
  /** Pixel size (for aspect ratio). */
  w: number;
  h: number;
}

/** What the composer needs from the running app (fakes in tests). */
export interface ComposeContext {
  /** The print display list of a level (`zoom` = display px per plan inch). */
  planPrims(levelId: string, layerSetId: string | undefined, zoom: number): Prim[];
  /** Name of a level, or null if it no longer exists. */
  levelName(levelId: string): string | null;
  schedule(id: string, sumSimilar: boolean): ScheduleTable | null;
  image(id: string | undefined): ImageInfo | undefined;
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
  const scales = new Set(sheet.items.filter((i): i is PlanViewItem => i.kind === 'plan').map((i) => scaleById(i.scale).label));
  if (scales.size === 1) return [...scales][0];
  return scales.size > 1 ? 'AS NOTED' : '';
}

// ---------------------------------------------------------------------------
// Small element builders

function stroke(color: Rgba, width: number, dash?: number[]): StrokeStyle {
  return dash?.length ? { color, width, dash } : { color, width };
}

function rectEl(r: Rect, opts: { stroke?: StrokeStyle; fill?: Rgba }): PathEl {
  return { t: 'path', segs: rectSegs(r), ...opts };
}

function lineEl(x1: number, y1: number, x2: number, y2: number, s: StrokeStyle): PathEl {
  return {
    t: 'path',
    segs: [
      { k: 'M', x: x1, y: y1 },
      { k: 'L', x: x2, y: y2 },
    ],
    stroke: s,
  };
}

function textEl(x: number, y: number, text: string, size: number, opts: Partial<Omit<TextEl, 't' | 'x' | 'y' | 'text' | 'size'>> = {}): TextEl {
  return { t: 'text', x, y, text, size, color: opts.color ?? BLACK, align: opts.align ?? 'left', ...(opts.bold ? { bold: true } : {}), ...(opts.italic ? { italic: true } : {}), ...(opts.angle ? { angle: opts.angle } : {}) };
}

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
const CAPTION = { r: 96, g: 94, b: 88, a: 1 };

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
  const img = ctx.image(it.imageId);
  if (img && img.w > 0 && img.h > 0) {
    // Cover the frame, cropping the overflow.
    const k = Math.max(it.w / img.w, it.h / img.h);
    const w = img.w * k;
    const h = img.h * k;
    out.push({ t: 'group', clip: frame, children: [{ t: 'image', x: (it.w - w) / 2, y: (it.h - h) / 2, w, h, src: img.src }] });
  } else if (ctx.screen) {
    out.push(rectEl(frame, { fill: { r: 236, g: 234, b: 228, a: 1 } }));
    out.push(textEl(it.w / 2, it.h / 2, '3D view not rendered yet — click Refresh', Math.min(10 * PT, it.w / 30), { align: 'center', color: CAPTION }));
  }
  if (it.border !== false) out.push(rectEl(frame, { stroke: stroke(BLACK, 0.35 * MM) }));
  const lh = it.showTitle ? viewLabel(out, 0, it.h, it.title, '') : 0;
  return { elements: out, frame, extent: { x: 0, y: 0, w: it.w, h: it.h + lh } };
}

/** Lay out a schedule table at the item's width. */
export function composeSchedule(table: ScheduleTable | null, it: Pick<ScheduleItem, 'w' | 'fontSize' | 'showTitle'>): { elements: El[]; height: number; naturalWidth: number } {
  const out: El[] = [];
  const thin = stroke(BLACK, 0.18 * MM);
  const heavy = stroke(BLACK, 0.5 * MM);
  if (!table) {
    out.push(rectEl({ x: 0, y: 0, w: it.w, h: 0.5 }, { stroke: thin }));
    out.push(textEl(it.w / 2, 0.3, 'Schedule not available', 8 * PT, { align: 'center', color: CAPTION }));
    return { elements: out, height: 0.5, naturalWidth: it.w };
  }
  let size = Math.max(4, it.fontSize) * PT;
  const pad = (s: number): number => s * 0.55;
  const natural = (s: number): number[] =>
    table.columns.map((c, i) => {
      let w = textWidth(c.label.toUpperCase(), s * 0.92, true);
      for (const r of table.rows) w = Math.max(w, textWidth(r[i] ?? '', s));
      if (table.totals) w = Math.max(w, textWidth(table.totals[i] ?? '', s, true));
      return w + 2 * pad(s);
    });
  let widths = natural(size);
  let total = widths.reduce((a, b) => a + b, 0);
  const naturalWidth = total;
  if (total > it.w && total > 0) {
    // Too wide: shrink the type to fit (down to 4 pt).
    size = Math.max(4 * PT, (size * it.w) / total);
    widths = natural(size);
    total = widths.reduce((a, b) => a + b, 0);
  }
  const extra = Math.max(0, it.w - total);
  widths = widths.map((w) => w + (total > 0 ? (extra * w) / total : 0));
  const W = widths.reduce((a, b) => a + b, 0);
  const rowH = size * 1.85;
  let y = 0;
  if (it.showTitle) {
    const ts = size * 1.3;
    out.push(textEl(W / 2, y + ts * 1.25, table.title.toUpperCase(), fitSize(table.title.toUpperCase(), W, ts, true), { bold: true, align: 'center' }));
    y += ts * 1.85;
  }
  const top = y;
  const xs: number[] = [0];
  for (const w of widths) xs.push(xs[xs.length - 1] + w);
  const cellText = (i: number, text: string, yy: number, bold: boolean, s: number): void => {
    if (!text) return;
    const col = table.columns[i];
    const x = col.align === 'right' ? xs[i + 1] - pad(s) : col.align === 'center' ? (xs[i] + xs[i + 1]) / 2 : xs[i] + pad(s);
    out.push(textEl(x, yy + rowH / 2 + (CAP_HEIGHT * s) / 2, text, s, { bold, align: col.align }));
  };
  // Header
  out.push(rectEl({ x: 0, y, w: W, h: rowH }, { fill: { r: 232, g: 230, b: 224, a: 1 } }));
  table.columns.forEach((c, i) => {
    const hs = size * 0.92;
    const label = c.label.toUpperCase();
    const col = table.columns[i];
    const x = col.align === 'right' ? xs[i + 1] - pad(size) : col.align === 'center' ? (xs[i] + xs[i + 1]) / 2 : xs[i] + pad(size);
    out.push(textEl(x, y + rowH / 2 + (CAP_HEIGHT * hs) / 2, label, fitSize(label, widths[i] - pad(size), hs, true), { bold: true, align: col.align }));
  });
  y += rowH;
  out.push(lineEl(0, y, W, y, stroke(BLACK, 0.35 * MM)));
  if (!table.rows.length) {
    out.push(textEl(W / 2, y + rowH / 2 + (CAP_HEIGHT * size) / 2, 'No items', size, { align: 'center', color: CAPTION, italic: true }));
    y += rowH;
  }
  table.rows.forEach((r, ri) => {
    if (ri % 2 === 1) out.push(rectEl({ x: 0, y, w: W, h: rowH }, { fill: { r: 247, g: 246, b: 242, a: 1 } }));
    r.forEach((cell, i) => cellText(i, cell, y, false, size));
    y += rowH;
    if (ri < table.rows.length - 1) out.push(lineEl(0, y, W, y, thin));
  });
  if (table.totals) {
    out.push(lineEl(0, y, W, y, stroke(BLACK, 0.35 * MM)));
    table.totals.forEach((cell, i) => cellText(i, cell, y, true, size));
    y += rowH;
  }
  // Grid: verticals and the outer frame.
  for (let i = 1; i < xs.length - 1; i++) out.push(lineEl(xs[i], top, xs[i], y, thin));
  out.push(rectEl({ x: 0, y: top, w: W, h: y - top }, { stroke: heavy }));
  return { elements: out, height: y, naturalWidth };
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

export function composeItem(ctx: ComposeContext, it: SheetItem, vars: MacroVars): ItemResult {
  switch (it.kind) {
    case 'plan':
      return composePlanView(ctx, it);
    case 'view3d':
      return composeView3D(ctx, it);
    case 'schedule': {
      const r = composeSchedule(ctx.schedule(it.scheduleId, it.sumSimilar), it);
      const frame = { x: 0, y: 0, w: it.w, h: r.height };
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
        out.push(textEl(it.w / 2, it.h / 2, 'No image', 9 * PT, { align: 'center', color: CAPTION }));
      }
      if (it.border) out.push(rectEl(frame, { stroke: stroke(BLACK, 0.35 * MM) }));
      return { elements: out, frame, extent: frame };
    }
    case 'line': {
      const c = colorOr(it.color, BLACK);
      const wd = Math.max(0.05, it.weight) * MM;
      const out: El[] = [lineEl(0, 0, it.w, it.h, { color: c, width: wd, cap: 'round', ...(it.dash ? { dash: [Math.max(0.08, wd * 8), Math.max(0.05, wd * 5)] } : {}) })];
      const r = normRect({ x: 0, y: 0, w: it.w, h: it.h });
      return { elements: out, frame: r, extent: r };
    }
    case 'rect': {
      const frame: Rect = { x: 0, y: 0, w: it.w, h: it.h };
      const fill = it.fill ? parseColor(it.fill) ?? undefined : undefined;
      const st = it.weight > 0 ? stroke(colorOr(it.color, BLACK), it.weight * MM) : undefined;
      return { elements: [rectEl(frame, { ...(st ? { stroke: st } : {}), ...(fill ? { fill } : {}) })], frame, extent: frame };
    }
  }
}

/** Compose a whole sheet. `page` is 1-based. */
export function composeSheet(ctx: ComposeContext, sheet: Sheet, page: number, pages: number): ComposedSheet {
  const f = sheetFrame(sheet.paper, sheet.orientation, ctx.defaults);
  const vars = macroVars(ctx, sheet, page, pages);
  const groups: ComposedGroup[] = [{ id: '__frame', dx: 0, dy: 0, elements: titleBlockElements(f, sheet, vars, ctx.titleBlock, ctx.defaults.border !== false), bounds: f.border, extent: f.border }];
  for (const it of sheet.items) {
    let r: ItemResult;
    try {
      r = composeItem(ctx, it, vars);
    } catch (err) {
      console.error(`Layout item ${it.kind} failed`, err);
      r = { elements: [], frame: { x: 0, y: 0, w: Math.abs(it.w), h: Math.abs(it.h) }, extent: { x: 0, y: 0, w: Math.abs(it.w), h: Math.abs(it.h) } };
    }
    const abs = (q: Rect): Rect => ({ x: q.x + it.x, y: q.y + it.y, w: q.w, h: q.h });
    groups.push({ id: it.id, item: it, dx: it.x, dy: it.y, elements: r.elements, bounds: abs(r.frame), extent: abs(r.extent) });
  }
  return { ...f, groups };
}

/** All of a composed sheet's elements (for the writers). */
export function sheetElements(c: ComposedSheet): El[] {
  return c.groups.map((g) => ({ t: 'group', dx: g.dx, dy: g.dy, children: g.elements }) as El);
}

