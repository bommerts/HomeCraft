// Plan drawing for dimensions and annotations. Everything is emitted into
// the display list (so it prints and exports) in plan inches, with thin
// professional line weights: dimension and extension lines 0.6–0.75 px,
// architectural ticks 1.5 px, text sized in plan inches. Dimension labels
// are filled with the background colour by default (Chief), so lines never
// show through them.

import type { App } from '../../core/app';
import type { DrawingBuilder, EntityRef } from '../../core/drawing';
import { add, dist, dot, labelPoint, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, PlanSettings } from '../../core/model';
import { catalog, entityTypes, registerDrawer } from '../../core/registry';
import { anchorWorld, annoLayer, dimFormat2Of, dimFormatOf, dimLayer, dimStyleOf, formatStep, noteNumbers, noteTypesOf, resolvedPoints, resolvedTextStyle } from './data';
import { angularLayout, dimLabel, formatDimNumber, linearLayout, measureAxis, roundMarks, textWidth, tickDir, type DimDrawStyle, type DimLayout, type LinearOptions } from './dimgeom';
import { openingPoint, type AnchorWorld } from './anchors';
import { expandMacros } from './macros';
import {
  ANNO_COLOR,
  ENTITY_OF,
  type Annotation,
  type ArrowNote,
  type ArrowStyle,
  type CalloutNote,
  type DimAnchor,
  type Dimension,
  type DimStyle,
  type LabelNote,
  type MarkerNote,
  type NorthArrow,
  type NoteNote,
  type NoteSchedule,
  type RevisionCloud,
  type TextLeader,
  type TextNote,
} from './types';

export const PICK_DIM = 5;
export const PICK_DIM_EXT = 0.5;
export const PICK_TEXT = 6;
export const PICK_ANNO = 5;

/** Ids of annotations currently open in the inline text editor (drawn by the editor instead). */
export const editingIds = new Set<string>();

const r3 = (v: number): number => Math.round(v * 1000) / 1000;

// ---------------------------------------------------------------------------
// Arrowheads

/** An end mark at `tip`, pointing along `dir` (unit), `size` = length in plan inches. */
export function drawMark(d: DrawingBuilder, tip: Vec2, dir: Vec2, style: ArrowStyle, size: number, color: string, tick?: Vec2): void {
  const u = norm(dir);
  const n = perp(u);
  switch (style) {
    case 'arrow': {
      const back = sub(tip, scale(u, size));
      d.polygon([tip, add(back, scale(n, size * 0.28)), sub(back, scale(n, size * 0.28))], { fill: color });
      break;
    }
    case 'open': {
      const back = sub(tip, scale(u, size));
      d.poly([add(back, scale(n, size * 0.32)), tip, sub(back, scale(n, size * 0.32))], { stroke: { color, width: 1 } });
      break;
    }
    case 'dot':
      d.circle(tip, size * 0.22, { fill: color });
      break;
    case 'tick': {
      const t = tick ?? norm(add(u, n));
      const h = size * 0.5;
      d.line(sub(tip, scale(t, h)), add(tip, scale(t, h)), { color, width: 1.5 });
      break;
    }
    case 'none':
      break;
  }
}

// ---------------------------------------------------------------------------
// Dimensions

export interface DimEmitStyle extends DimDrawStyle {
  color: string;
  weight: number;
  arrowSize: number;
  textColor: string;
  bold: boolean;
  italic: boolean;
  fill: boolean;
  centerOffset: number;
  centerSameAngle: boolean;
}

export function dimDrawStyle(app: App, dim: Partial<Pick<Dimension, 'arrow' | 'textSize' | 'arrowSize' | 'color' | 'weight'>>): DimEmitStyle {
  return dimStyleFrom(dimStyleOf(app.store.data.settings), dim);
}

export function dimStyleFrom(s: DimStyle, dim: Partial<Pick<Dimension, 'arrow' | 'textSize' | 'arrowSize' | 'color' | 'weight'>>): DimEmitStyle {
  const textSize = dim.textSize ?? s.textSize;
  const arrow = dim.arrow ?? s.arrow;
  const size = dim.arrowSize ?? (s.arrowSize > 0 ? s.arrowSize : arrow === 'tick' ? textSize : textSize * 0.75);
  const color = dim.color ?? s.color;
  return {
    textSize,
    arrow,
    extGap: s.extGap,
    extOver: s.extOver,
    color,
    weight: dim.weight ?? s.weight,
    arrowSize: size,
    textColor: s.textColor || color,
    bold: s.textBold,
    italic: s.textItalic,
    fill: s.textFill,
    centerOffset: s.centerOffset,
    centerSameAngle: s.centerSameAngle,
  };
}

/** Do two anchors locate the two faces of one wall (a wall-width segment)? */
export function wallWidthPair(a: DimAnchor | null, b: DimAnchor | null): boolean {
  if (!a || !b || (a.k !== 'wpt' && a.k !== 'wend') || (b.k !== 'wpt' && b.k !== 'wend')) return false;
  return a.w === b.w && a.side !== 0 && a.side === -b.side;
}

/** The label function of a dimension: its primary format, rounded value marks and text override. */
export function dimLabelFn(s: DimStyle, dim: Dimension): (v: number, raw: number) => string {
  const f = dimFormatOf(s, dim);
  return (v, raw) => dimLabel(v, dim.textOverride, (x) => roundMarks(formatDimNumber(x, f), v, raw, s.roundPlus, s.roundTilde));
}

/** Layout options of a dimension (segments, extensions, formats, wall widths). */
export function dimLayoutOptions(s: DimStyle, dim: Dimension): LinearOptions {
  const f2 = dimFormat2Of(s, dim);
  const exts = dim.exts;
  return {
    textPos: dim.textPos ?? s.textPos,
    label2: f2 ? (v) => formatDimNumber(v, f2) : undefined,
    seg: exts ? (i) => exts[i]?.seg : undefined,
    ext: exts ? (i) => exts[i] ?? undefined : undefined,
    blank: dim.wallWidths === false ? (i, j) => wallWidthPair(dim.anchors?.[i] ?? null, dim.anchors?.[j] ?? null) : undefined,
    extToward: s.extMode === 'toward' ? s.extToward : undefined,
    rounding: s.rounding,
    running: !!dim.running,
    leaders: s.leader !== 'none',
  };
}

/** Layout of a dimension with given (resolved) points. */
export function layoutDim(dim: Dimension, pts: Vec2[], style: DimDrawStyle, step: number, s?: DimStyle): DimLayout {
  if (dim.kind === 'angular') {
    const c = pts[pts.length - 1];
    const dec = s ? dimFormatOf(s, dim).angleDecimals : 1;
    const k = Math.pow(10, dec);
    return angularLayout(c, pts[0], pts[pts.length - 2], dim.offset, style, (deg) => dimLabel(deg, dim.textOverride, (v) => `${(Math.round(v * k) / k).toFixed(dec).replace(/\.0+$/, '')}°`));
  }
  const axis = measureAxis(dim.kind, pts[0], pts[pts.length - 1], dim.dir);
  if (!s) return linearLayout(pts, axis, dim.offset, style, (v) => dimLabel(v, dim.textOverride), step);
  return linearLayout(pts, axis, dim.offset, style, dimLabelFn(s, dim), step, dimLayoutOptions(s, dim));
}

/** The current layout of a stored dimension (anchors resolved). */
export function currentLayout(app: App, dim: Dimension): DimLayout {
  const s = dimStyleOf(app.store.data.settings);
  const pts = resolvedPoints(dim, anchorWorld(app, dim.levelId));
  return layoutDim(dim, pts, dimStyleFrom(s, dim), formatStep(app, dimFormatOf(s, dim)), s);
}

/** Chief's centerline symbol (℄) centred at p. */
export function drawCenterlineMark(d: DrawingBuilder, p: Vec2, size: number, color: string, angle = 0): void {
  const r = size * 0.42;
  const u = { x: Math.cos(angle), y: Math.sin(angle) };
  const up = { x: Math.sin(angle), y: -Math.cos(angle) };
  const P = (x: number, y: number): Vec2 => add(p, add(scale(u, x), scale(up, y)));
  // The C: an arc open to the right; the L: an upright with a foot.
  const pts: Vec2[] = [];
  for (let i = 0; i <= 14; i++) {
    const a = Math.PI * 0.28 + (i / 14) * Math.PI * 1.44;
    pts.push(P(Math.cos(a) * r, Math.sin(a) * r));
  }
  d.poly(pts, { stroke: { color, width: 0.9 } });
  d.line(P(-r * 0.05, r * 1.05), P(-r * 0.05, -r * 1.05), { color, width: 0.9 });
  d.line(P(-r * 0.05, -r * 1.05), P(r * 0.75, -r * 1.05), { color, width: 0.9 });
}

/** Emit a dimension layout. Extension lines get a low pick so walls under them stay clickable. */
export function emitDimension(d: DrawingBuilder, L: DimLayout, style: DimDrawStyle & Partial<DimEmitStyle> & { color: string }, opts: { ref?: EntityRef | null; layer?: string; color?: string } = {}): void {
  const color = opts.color ?? style.color;
  const textColor = opts.color ?? style.textColor ?? color;
  const size = style.textSize;
  const layer = opts.layer;
  const weight = style.weight ?? 0.75;
  d.with({ layer, ref: opts.ref ?? null, pick: PICK_DIM_EXT }, () => {
    L.exts.forEach(([a, b], k) => {
      if (L.extCenter[k]) {
        d.line(a, b, { color, width: weight * 0.8, dash: [10, 3, 2, 3] });
        const dir = norm(sub(b, a));
        const at = add(b, scale(dir, (style.centerOffset ?? 2) + size * 0.45));
        drawCenterlineMark(d, at, size, color, style.centerSameAngle ? L.angle : 0);
      } else d.line(a, b, { color, width: weight * 0.8 });
    });
  });
  d.with({ layer, ref: opts.ref ?? null, pick: PICK_DIM }, () => {
    for (const [a, b] of L.lines) d.line(a, b, { color, width: weight });
    for (const arc of L.arcs) d.arc(arc.c, arc.r, arc.a0, arc.a1, { stroke: { color, width: weight }, ccw: arc.ccw });
    const markSize = style.arrowSize ?? (style.arrow === 'tick' ? size : size * 0.75);
    if (style.arrow === 'tick' || style.arrow === 'dot') {
      if (L.arcs.length) {
        const arc = L.arcs[0];
        for (const m of L.marks) {
          const radial = norm(sub(m.at, arc.c));
          drawMark(d, m.at, m.dir, style.arrow, markSize, color, norm(add(radial, perp(radial))));
        }
      } else {
        const t = tickDir(L.angle);
        L.feet.forEach((f, k) => {
          if (L.origin && k === 0) return;
          drawMark(d, f, L.u, style.arrow, markSize, color, t);
        });
      }
    } else {
      for (const m of L.marks) {
        if (L.origin && dist(m.at, L.origin) < 1e-6) continue;
        drawMark(d, m.at, m.dir, style.arrow, markSize, color);
      }
    }
    if (L.origin) d.circle(L.origin, Math.max(1, markSize * 0.4), { stroke: { color, width: weight } });
    for (const t of L.texts) {
      if (t.leader) d.line(t.leader[0], t.leader[1], { color, width: 0.6 });
      d.text(t.at, t.text, {
        size,
        color: textColor,
        angle: t.angle,
        baseline: t.baseline,
        align: 'center',
        bold: style.bold || undefined,
        italic: style.italic || undefined,
        bg: style.fill ? '#ffffff' : undefined,
      });
    }
  });
}

/** Draw the dimensions of a level (shared by the drawer and tests). */
export function drawDimensions(d: DrawingBuilder, data: PlanData, levelId: string, world: AnchorWorld, stepFor: (s: DimStyle, dim: Dimension) => number): void {
  const dims = data.dimensions?.filter((x) => x.levelId === levelId);
  if (!dims?.length) return;
  const s = dimStyleOf(data.settings);
  for (const dim of dims) {
    const pts = resolvedPoints(dim, world);
    if (pts.length < 2) continue;
    const style = dimStyleFrom(s, dim);
    const L = layoutDim(dim, pts, style, stepFor(s, dim), s);
    emitDimension(d, L, style, { ref: { type: 'dimension', id: dim.id }, layer: dimLayer(dim, s) });
  }
}

registerDrawer({
  id: 'dimensions',
  order: 82,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    if (!app.store.data.dimensions?.some((x) => x.levelId === level.id)) return;
    drawDimensions(d, app.store.data, level.id, anchorWorld(app, level.id), (s, dim) => formatStep(app, dimFormatOf(s, dim)));
  },
});

// ---------------------------------------------------------------------------
// Text

/** Unit vector of north for a plan's north angle (degrees clockwise from plan up). */
export function northVector(northAngleDeg: number): Vec2 {
  const t = (northAngleDeg * Math.PI) / 180;
  return { x: Math.sin(t), y: -Math.cos(t) };
}

/** Box of multi-line text centred at c: half sizes. */
export function textHalfSize(text: string, size: number): { hw: number; hh: number } {
  const lines = text.split('\n');
  return { hw: textWidth(text, size) / 2, hh: (size * 1.2 * lines.length) / 2 };
}

/** Average character width of the plan font as a fraction of the character height. */
const CHAR_W = 0.6;

/** Wrap text into lines no wider than `width` plan inches (Rich Text). */
export function wrapText(text: string, size: number, width: number | undefined): string[] {
  const paras = text.split('\n');
  if (!width || width <= 0) return paras;
  const max = Math.max(1, Math.floor(width / (size * CHAR_W)));
  const out: string[] = [];
  for (const p of paras) {
    if (p.length <= max) {
      out.push(p);
      continue;
    }
    let line = '';
    for (const word of p.split(/(\s+)/)) {
      if (!word) continue;
      if ((line + word).length <= max) line += word;
      else if (!line.trim()) {
        // A word longer than the box: break it.
        let w = word;
        while (w.length > max) {
          out.push(w.slice(0, max));
          w = w.slice(max);
        }
        line = w;
      } else {
        out.push(line.replace(/\s+$/, ''));
        line = /^\s+$/.test(word) ? '' : word;
      }
    }
    out.push(line.replace(/\s+$/, ''));
  }
  return out;
}

export interface TextBox {
  lines: string[];
  size: number;
  /** Box in the text's own frame (x right, y down from `at`), before rotation. */
  x0: number;
  y0: number;
  x1: number;
  y1: number;
  /** Map a point of the text's frame to the plan. */
  toPlan(p: Vec2): Vec2;
}

/** Lines and box of a text object. */
export function textBoxOf(s: PlanSettings, t: TextNote): TextBox {
  const st = resolvedTextStyle(s, t);
  const size = st.size;
  const lines = wrapText(expandMacros(t.text, t.levelId) || ' ', size, t.rich ? t.width : undefined);
  const w = t.rich && t.width ? t.width : Math.max(...lines.map((l) => l.length), 1) * size * CHAR_W * (st.bold ? 1.05 : 1);
  const align = t.align ?? 'left';
  const x0 = align === 'left' ? 0 : align === 'right' ? -w : -w / 2;
  const h = lines.length * size * 1.2;
  const c = Math.cos(t.angle ?? 0);
  const sn = Math.sin(t.angle ?? 0);
  return {
    lines,
    size,
    x0,
    y0: 0,
    x1: x0 + w,
    y1: h,
    toPlan: (p) => ({ x: t.at.x + p.x * c - p.y * sn, y: t.at.y + p.x * sn + p.y * c }),
  };
}

/** Where a leader leaves its text: the middle of the first line on the side nearer `toward`. */
export function leaderAttach(s: PlanSettings, t: TextNote, toward: Vec2): Vec2 {
  const b = textBoxOf(s, t);
  const ym = Math.min(b.y1, b.size * 0.6);
  const pad = b.size * 0.3;
  const left = b.toPlan({ x: b.x0 - pad, y: ym });
  const right = b.toPlan({ x: b.x1 + pad, y: ym });
  return dist(left, toward) <= dist(right, toward) ? left : right;
}

/** Points of a leader or arrow path (a smooth Catmull-Rom curve when curved). */
export function smoothPath(p: Vec2[], curved: boolean | undefined): Vec2[] {
  if (!curved || p.length < 3) return p;
  const out: Vec2[] = [];
  for (let i = 0; i + 1 < p.length; i++) {
    const p0 = p[Math.max(0, i - 1)];
    const p1 = p[i];
    const p2 = p[i + 1];
    const p3 = p[Math.min(p.length - 1, i + 2)];
    for (let k = 0; k < 12; k++) {
      const t = k / 12;
      const t2 = t * t;
      const t3 = t2 * t;
      const f = (a0: number, a1: number, a2: number, a3: number): number =>
        0.5 * (2 * a1 + (-a0 + a2) * t + (2 * a0 - 5 * a1 + 4 * a2 - a3) * t2 + (-a0 + 3 * a1 - 3 * a2 + a3) * t3);
      out.push({ x: f(p0.x, p1.x, p2.x, p3.x), y: f(p0.y, p1.y, p2.y, p3.y) });
    }
  }
  out.push(p[p.length - 1]);
  return out;
}

/** The full path of a text leader, from the text to the tip. */
export function leaderPath(s: PlanSettings, t: TextNote, l: TextLeader): Vec2[] {
  if (!l.pts.length) return [];
  return smoothPath([leaderAttach(s, t, l.pts[0]), ...l.pts], l.curved);
}

export function drawTextNote(d: DrawingBuilder, t: TextNote, s: PlanSettings, color?: string): void {
  const st = resolvedTextStyle(s, t);
  const col = color ?? st.color ?? t.color ?? ANNO_COLOR;
  const b = textBoxOf(s, t);
  const size = b.size;
  if (st.fill || t.border) {
    const pad = size * 0.3;
    const box = [
      { x: b.x0 - pad, y: b.y0 - pad * 0.6 },
      { x: b.x1 + pad, y: b.y0 - pad * 0.6 },
      { x: b.x1 + pad, y: b.y1 + pad * 0.3 },
      { x: b.x0 - pad, y: b.y1 + pad * 0.3 },
    ].map(b.toPlan);
    d.polygon(box, { fill: st.fill || undefined, stroke: t.border ? { color: col, width: 0.9 } : undefined });
  }
  const align = t.align ?? 'left';
  const anchorX = align === 'left' ? b.x0 : align === 'right' ? b.x1 : (b.x0 + b.x1) / 2;
  d.text(b.toPlan({ x: anchorX, y: 0 }), b.lines.join('\n') || ' ', {
    size,
    color: col,
    bold: st.bold,
    italic: st.italic,
    align,
    baseline: 'top',
    angle: t.angle || undefined,
  });
  if (st.underline) {
    b.lines.forEach((line, i) => {
      if (!line.trim()) return;
      const w = line.length * size * CHAR_W * (st.bold ? 1.05 : 1);
      const lx0 = align === 'left' ? b.x0 : align === 'right' ? b.x1 - w : (b.x0 + b.x1) / 2 - w / 2;
      const y = (i + 1) * size * 1.2 - size * 0.12;
      d.line(b.toPlan({ x: lx0, y }), b.toPlan({ x: lx0 + w, y }), { color: col, width: 0.8 });
    });
  }
  for (const l of t.leaders ?? []) {
    const path = leaderPath(s, t, l);
    if (path.length < 2) continue;
    d.poly(path, { stroke: { color: col, width: 0.9 } });
    const n = path.length;
    drawMark(d, path[n - 1], sub(path[n - 1], path[n - 2]), l.head, size * 1.25, col);
  }
}

// ---------------------------------------------------------------------------
// Callouts

/** Outline of a callout's shape around its text centred at `at`. */
export function calloutOutline(c: CalloutNote): Vec2[] {
  const upper = expandMacros(c.text, c.levelId);
  const lower = expandMacros(c.lower ?? '', c.levelId);
  const split = !!lower.trim();
  const text = split ? `${upper || ' '}\n${lower}` : upper || ' ';
  const { hw, hh } = textHalfSize(text, c.size);
  const pad = c.size * 0.5;
  const w = hw + pad;
  const h = hh + pad * 0.6;
  const at = c.at;
  switch (c.shape) {
    case 'circle': {
      const r = Math.max(w, h) * 1.02;
      return Array.from({ length: 40 }, (_, i) => {
        const a = (i / 40) * Math.PI * 2;
        return { x: at.x + Math.cos(a) * r, y: at.y + Math.sin(a) * r };
      });
    }
    case 'hexagon': {
      const hx = w + h * 0.6;
      return [
        { x: at.x - hx, y: at.y },
        { x: at.x - w, y: at.y - h },
        { x: at.x + w, y: at.y - h },
        { x: at.x + hx, y: at.y },
        { x: at.x + w, y: at.y + h },
        { x: at.x - w, y: at.y + h },
      ];
    }
    case 'bubble': {
      const r = Math.min(h, w) * 0.9;
      const pts: Vec2[] = [];
      const corner = (cx: number, cy: number, a0: number): void => {
        for (let i = 0; i <= 6; i++) {
          const a = a0 + (i / 6) * (Math.PI / 2);
          pts.push({ x: cx + Math.cos(a) * r, y: cy + Math.sin(a) * r });
        }
      };
      corner(at.x + w - r, at.y + h - r, 0);
      corner(at.x - w + r, at.y + h - r, Math.PI / 2);
      corner(at.x - w + r, at.y - h + r, Math.PI);
      corner(at.x + w - r, at.y - h + r, Math.PI * 1.5);
      return pts;
    }
    default:
      return [
        { x: at.x - w, y: at.y - h },
        { x: at.x + w, y: at.y - h },
        { x: at.x + w, y: at.y + h },
        { x: at.x - w, y: at.y + h },
      ];
  }
}

/** Where the segment from inside point `from` toward `to` leaves polygon `poly`. */
export function exitPoint(poly: Vec2[], from: Vec2, to: Vec2): Vec2 {
  const dir = sub(to, from);
  let best = 1;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const e = sub(b, a);
    const den = dir.x * e.y - dir.y * e.x;
    if (Math.abs(den) < 1e-9) continue;
    const w = sub(a, from);
    const t = (w.x * e.y - w.y * e.x) / den;
    const s = (w.x * dir.y - w.y * dir.x) / den;
    if (t > 0 && t < best && s >= -1e-9 && s <= 1 + 1e-9) best = t;
  }
  return add(from, scale(dir, best));
}

/** The cross-section "hat" of a callout: a solid wedge pointing at angle `hat`. */
export function calloutHat(c: CalloutNote, outline: Vec2[]): Vec2[] {
  const hat = c.hat ?? 0;
  const R = Math.max(...outline.map((p) => dist(p, c.at)));
  const dir = { x: Math.cos(hat), y: Math.sin(hat) };
  const side = (a: number): Vec2 => exitPoint(outline, c.at, add(c.at, { x: Math.cos(hat + a) * R * 3, y: Math.sin(hat + a) * R * 3 }));
  return [side(-0.62), add(c.at, scale(dir, R * 1.75)), side(0.62)];
}

export function drawCallout(d: DrawingBuilder, c: CalloutNote, color?: string): void {
  const col = color ?? c.color ?? ANNO_COLOR;
  const outline = calloutOutline(c);
  if (c.hat !== undefined) d.polygon(calloutHat(c, outline), { fill: col });
  d.polygon(outline, { fill: '#ffffff', stroke: { color: col, width: 1 } });
  const upper = expandMacros(c.text, c.levelId);
  const lower = expandMacros(c.lower ?? '', c.levelId);
  if (lower.trim()) {
    const xs = outline.map((p) => p.x);
    const span = (Math.max(...xs) - Math.min(...xs)) / 2;
    const inset = c.shape === 'circle' ? 0 : c.size * 0.2;
    const w = c.shape === 'hexagon' ? span * 0.98 : span - inset;
    d.line({ x: c.at.x - w, y: c.at.y }, { x: c.at.x + w, y: c.at.y }, { color: col, width: 0.9 });
    d.text({ x: c.at.x, y: c.at.y - c.size * 0.2 }, upper || ' ', { size: c.size, color: col, bold: c.bold, align: 'center', baseline: 'bottom' });
    d.text({ x: c.at.x, y: c.at.y + c.size * 0.2 }, lower, { size: c.size, color: col, bold: c.bold, align: 'center', baseline: 'top' });
  } else d.text(c.at, upper || ' ', { size: c.size, color: col, bold: c.bold, align: 'center', baseline: 'middle' });
  if (dist(c.at, c.tip) > 1) {
    const start = exitPoint(outline, c.at, c.tip);
    if (dist(start, c.tip) > c.size * 0.5) {
      d.line(start, c.tip, { color: col, width: 0.9 });
      drawMark(d, c.tip, sub(c.tip, start), c.arrow ?? 'arrow', c.size * 1.25, col);
    }
  }
}

// ---------------------------------------------------------------------------
// Markers (Point Marker, Test Boring, Level Line, Target)

export function drawMarker(d: DrawingBuilder, m: MarkerNote, textSize: number, color?: string): void {
  const col = color ?? m.color ?? ANNO_COLOR;
  const mText = m.text ? expandMacros(m.text, m.levelId) : m.text;
  const mLower = m.lower ? expandMacros(m.lower, m.levelId) : m.lower;
  const r = m.size / 2;
  const c = m.at;
  const quartered = (fillTopRight: boolean): void => {
    d.circle(c, r, { fill: '#ffffff', stroke: { color: col, width: 1 } });
    const q = (a0: number): Vec2[] => {
      const pts: Vec2[] = [c];
      for (let i = 0; i <= 8; i++) {
        const a = a0 + (i / 8) * (Math.PI / 2);
        pts.push({ x: c.x + Math.cos(a) * r, y: c.y + Math.sin(a) * r });
      }
      return pts;
    };
    d.polygon(q(fillTopRight ? -Math.PI / 2 : 0), { fill: col });
    d.polygon(q(fillTopRight ? Math.PI / 2 : Math.PI), { fill: col });
    d.line({ x: c.x - r, y: c.y }, { x: c.x + r, y: c.y }, { color: col, width: 0.8 });
    d.line({ x: c.x, y: c.y - r }, { x: c.x, y: c.y + r }, { color: col, width: 0.8 });
  };
  let textAt = { x: c.x + r + textSize * 0.4, y: c.y };
  let align: 'left' | 'center' = 'left';
  switch (m.style) {
    case 'point': {
      const k = r * 0.8;
      d.line({ x: c.x - k, y: c.y - k }, { x: c.x + k, y: c.y + k }, { color: col, width: 1.1 });
      d.line({ x: c.x - k, y: c.y + k }, { x: c.x + k, y: c.y - k }, { color: col, width: 1.1 });
      break;
    }
    case 'boring':
      quartered(false);
      break;
    case 'target':
      quartered(true);
      break;
    case 'level': {
      const len = m.length ?? 48;
      quartered(true);
      d.line({ x: c.x + r, y: c.y }, { x: c.x + r + len, y: c.y }, { color: col, width: 1 });
      textAt = { x: c.x + r + len / 2, y: c.y };
      align = 'center';
      if (mText) d.text({ x: textAt.x, y: c.y - textSize * 0.3 }, mText, { size: textSize, color: col, align, baseline: 'bottom' });
      if (mLower) d.text({ x: textAt.x, y: c.y + textSize * 0.3 }, mLower, { size: textSize, color: col, align, baseline: 'top' });
      return;
    }
  }
  const lines = [mText, mLower].filter((x): x is string => !!x?.trim());
  if (lines.length) d.text(textAt, lines.join('\n'), { size: textSize, color: col, align, baseline: 'middle' });
}

// ---------------------------------------------------------------------------
// Notes and the Note Schedule

/** Outline of a note's numbered symbol. */
export function noteOutline(n: NoteNote, shape: CalloutNote['shape'], num: number): Vec2[] {
  return calloutOutline({ kind: 'callout', id: n.id, levelId: n.levelId, at: n.at, tip: n.at, text: String(num), size: n.size, shape });
}

export function drawNote(d: DrawingBuilder, n: NoteNote, num: number, shape: CalloutNote['shape'], color?: string): void {
  const col = color ?? n.color ?? ANNO_COLOR;
  const outline = noteOutline(n, shape, num);
  d.polygon(outline, { fill: '#ffffff', stroke: { color: col, width: 1 } });
  d.text(n.at, String(num), { size: n.size, color: col, bold: true, align: 'center', baseline: 'middle' });
  if (dist(n.at, n.tip) > 1) {
    const start = exitPoint(outline, n.at, n.tip);
    if (dist(start, n.tip) > n.size * 0.5) {
      d.line(start, n.tip, { color: col, width: 0.9 });
      drawMark(d, n.tip, sub(n.tip, start), 'arrow', n.size * 1.25, col);
    }
  }
}

/** The rows of a Note Schedule: number and text of each note it lists. */
export function scheduleRows(data: PlanData, sch: NoteSchedule): { num: number; text: string }[] {
  const nums = noteNumbers(data.annotations);
  return (data.annotations ?? [])
    .filter((a): a is NoteNote => a.kind === 'note' && (sch.allFloors || a.levelId === sch.levelId) && (!sch.type || a.type === sch.type))
    .map((a) => ({ num: nums.get(a.id) ?? 0, text: expandMacros(a.text, a.levelId) }))
    .sort((a, b) => a.num - b.num);
}

/** Geometry of a Note Schedule table (also used for its box when selecting). */
export function scheduleLayout(data: PlanData, sch: NoteSchedule): { w: number; h: number; numW: number; rows: { num: number; lines: string[]; y: number; h: number }[]; titleH: number } {
  const size = sch.size;
  const rows = scheduleRows(data, sch);
  const numW = size * 4;
  const longest = Math.max(12, ...rows.map((r) => r.text.length));
  const textW = Math.min(longest, 56) * size * CHAR_W + size * 1.2;
  const titleH = size * 2.4;
  let y = titleH + size * 2;
  const out = rows.map((r) => {
    const lines = wrapText(r.text || ' ', size, textW - size * 1.2);
    const h = Math.max(1, lines.length) * size * 1.2 + size * 0.8;
    const row = { num: r.num, lines, y, h };
    y += h;
    return row;
  });
  return { w: numW + textW, h: y, numW, rows: out, titleH };
}

export function drawNoteSchedule(d: DrawingBuilder, data: PlanData, sch: NoteSchedule, color?: string): void {
  const col = color ?? sch.color ?? ANNO_COLOR;
  const size = sch.size;
  const L = scheduleLayout(data, sch);
  const o = sch.at;
  const P = (x: number, y: number): Vec2 => ({ x: o.x + x, y: o.y + y });
  const stroke = { color: col, width: 1 };
  d.polygon([P(0, 0), P(L.w, 0), P(L.w, L.h), P(0, L.h)], { fill: '#ffffff', stroke: { color: col, width: 1.25 } });
  d.text(P(L.w / 2, L.titleH / 2), (sch.title || 'NOTES').toUpperCase(), { size: size * 1.15, color: col, bold: true, align: 'center', baseline: 'middle' });
  d.line(P(0, L.titleH), P(L.w, L.titleH), stroke);
  const headY = L.titleH + size;
  d.text(P(L.numW / 2, headY), 'NO.', { size: size * 0.85, color: col, bold: true, align: 'center', baseline: 'middle' });
  d.text(P(L.numW + size * 0.6, headY), 'DESCRIPTION', { size: size * 0.85, color: col, bold: true, align: 'left', baseline: 'middle' });
  d.line(P(0, L.titleH + size * 2), P(L.w, L.titleH + size * 2), stroke);
  d.line(P(L.numW, L.titleH), P(L.numW, L.h), stroke);
  L.rows.forEach((r, i) => {
    d.text(P(L.numW / 2, r.y + size * 0.4), String(r.num), { size, color: col, bold: true, align: 'center', baseline: 'top' });
    d.text(P(L.numW + size * 0.6, r.y + size * 0.4), r.lines.join('\n'), { size, color: col, align: 'left', baseline: 'top' });
    if (i < L.rows.length - 1) d.line(P(0, r.y + r.h), P(L.w, r.y + r.h), { color: col, width: 0.6 });
  });
  if (!L.rows.length) d.text(P(L.numW + size * 0.6, L.titleH + size * 2.6), 'No notes yet: place notes with CAD > Text > Note.', { size: size * 0.85, color: col, italic: true, align: 'left', baseline: 'top' });
}

// ---------------------------------------------------------------------------
// Arrows

/** Points of an arrow's path (a smooth Catmull-Rom curve when curved). */
export function arrowPath(a: ArrowNote): Vec2[] {
  return smoothPath(a.pts, a.curved);
}

export function drawArrow(d: DrawingBuilder, a: ArrowNote): void {
  if (a.pts.length < 2) return;
  const color = a.color ?? ANNO_COLOR;
  const path = arrowPath(a);
  const size = a.size ?? 9;
  d.poly(path, { stroke: { color, width: a.weight ?? 1 } });
  const n = path.length;
  drawMark(d, path[n - 1], sub(path[n - 1], path[n - 2]), a.head, size, color);
  if (a.tail && a.tail !== 'none') drawMark(d, path[0], sub(path[0], path[1]), a.tail, size, color);
}

export function drawNorthArrow(d: DrawingBuilder, nArrow: NorthArrow, northAngleDeg: number): void {
  const color = nArrow.color ?? ANNO_COLOR;
  const N = northVector(northAngleDeg);
  const E = { x: -N.y, y: N.x };
  const c = nArrow.at;
  const r = nArrow.size / 2;
  const P = (along: number, across: number): Vec2 => add(c, add(scale(N, along * r), scale(E, across * r)));
  const letter = (p: Vec2, s: string, size: number): void => d.text(p, s, { size, color, bold: true, align: 'center', baseline: 'middle' });
  const fontN = Math.max(4, r * 0.42);
  switch (nArrow.style) {
    case 'compass': {
      d.circle(c, r * 0.72, { stroke: { color, width: 0.75 } });
      const tips: [number, number][] = [
        [1, 0],
        [0, 1],
        [-1, 0],
        [0, -1],
      ];
      tips.forEach(([al, ac], i) => {
        const tip = P(al * 0.95, ac * 0.95);
        const side1 = P(ac * 0.16, -al * 0.16);
        const side2 = P(-ac * 0.16, al * 0.16);
        // Each point split in a dark and a light half.
        d.polygon([c, tip, side1], { fill: i === 0 ? color : '#ffffff', stroke: { color, width: 0.75 } });
        d.polygon([c, tip, side2], { fill: i === 0 ? '#ffffff' : color, stroke: { color, width: 0.75 } });
      });
      letter(P(1.32, 0), 'N', fontN);
      break;
    }
    case 'simple': {
      d.line(P(-0.9, 0), P(0.55, 0), { color, width: 1.25 });
      d.polygon([P(1, 0), P(0.45, 0.28), P(0.55, 0), P(0.45, -0.28)], { fill: color });
      letter(P(-0.9 - 0.45, 0), 'N', fontN);
      break;
    }
    default: {
      d.circle(c, r, { fill: '#ffffff', stroke: { color, width: 1 } });
      const tip = P(0.92, 0);
      const tail = P(-0.62, 0);
      d.polygon([tip, P(-0.75, -0.42), tail], { fill: color, stroke: { color, width: 0.75 } });
      d.polygon([tip, P(-0.75, 0.42), tail], { fill: '#ffffff', stroke: { color, width: 0.75 } });
      letter(P(1.32, 0), 'N', fontN);
    }
  }
}

/** Scalloped outline of a revision cloud: arcs bulging outward along each edge. */
export function cloudArcs(c: RevisionCloud): { c: Vec2; r: number; a0: number; a1: number; ccw: boolean }[] {
  const pts = c.pts;
  if (pts.length < 2) return [];
  const area = polygonArea(pts);
  const out: { c: Vec2; r: number; a0: number; a1: number; ccw: boolean }[] = [];
  const arcLen = Math.max(2, c.arc);
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    const L = dist(p, q);
    if (L < 0.5) continue;
    const e = norm(sub(q, p));
    // Outward normal for this winding.
    const outward = area > 0 ? { x: e.y, y: -e.x } : { x: -e.y, y: e.x };
    const k = Math.max(1, Math.round(L / arcLen));
    const chord = L / k;
    const sag = chord * 0.32;
    const R = (chord * chord) / 4 / (2 * sag) + sag / 2;
    for (let j = 0; j < k; j++) {
      const s0 = add(p, scale(e, chord * j));
      const s1 = add(p, scale(e, chord * (j + 1)));
      const mid = scale(add(s0, s1), 0.5);
      const cc = sub(mid, scale(outward, R - sag));
      const a0 = Math.atan2(s0.y - cc.y, s0.x - cc.x);
      const a1 = Math.atan2(s1.y - cc.y, s1.x - cc.x);
      const via = Math.atan2(outward.y, outward.x);
      // Sweep through the bulge.
      const wrap = (x: number): number => ((x % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
      const up = wrap(a1 - a0);
      const ccw = wrap(via - a0) <= up;
      out.push({ c: cc, r: R, a0, a1: ccw ? a0 + up : a0 - wrap(a0 - a1), ccw });
    }
  }
  return out;
}

export function drawCloud(d: DrawingBuilder, c: RevisionCloud): void {
  const color = c.color ?? ANNO_COLOR;
  for (const a of cloudArcs(c)) d.arc(a.c, a.r, a.a0, a.a1, { stroke: { color, width: c.weight ?? 1.25 }, ccw: a.ccw });
  if (c.tag) {
    // Delta symbol with the revision number at the top-right corner.
    let best = c.pts[0];
    for (const p of c.pts) if (p.x - p.y > best.x - best.y) best = p;
    const s = Math.max(10, c.arc * 0.9);
    const at = add(best, { x: s * 0.6, y: -s * 0.6 });
    d.polygon([{ x: at.x, y: at.y - s * 0.62 }, { x: at.x + s * 0.6, y: at.y + s * 0.42 }, { x: at.x - s * 0.6, y: at.y + s * 0.42 }], { fill: '#ffffff', stroke: { color, width: 1 } });
    d.text({ x: at.x, y: at.y + s * 0.08 }, c.tag, { size: s * 0.42, color, bold: true, align: 'center', baseline: 'middle' });
  }
}

// ---------------------------------------------------------------------------
// Labels

/** Window/door size code like Chief's labels: 36" × 80" -> "3068". */
export function sizeCode(width: number, height: number): string {
  const part = (v: number): string => {
    const ft = Math.floor(Math.round(v) / 12);
    const inch = Math.round(v) - ft * 12;
    return `${ft}${inch}`;
  };
  return `${part(width)}${part(height)}`;
}

/** The text a label shows for its target (its name, or a size code for doors and windows). */
export function labelText(app: App, l: LabelNote): string {
  if (l.text?.trim()) return expandMacros(l.text, l.levelId);
  const { type, id } = l.target;
  if (type === 'opening') {
    const o = app.store.opening(id);
    if (o) return sizeCode(o.width, o.height);
  }
  if (type === 'object') {
    const o = app.store.object(id);
    if (o) return o.label || catalog.get(o.catalogId)?.name || 'Object';
  }
  try {
    return entityTypes.get(type)?.title(app, id) ?? type;
  } catch {
    return type;
  }
}

/** Where a label's leader points: the live position of its target, else the stored tip. */
export function labelTip(app: App, l: LabelNote): Vec2 {
  const { type, id } = l.target;
  if (type === 'wall') {
    const w = app.store.wall(id);
    if (w) return scale(add(w.a, w.b), 0.5);
  } else if (type === 'opening') {
    const o = app.store.opening(id);
    const w = o && app.store.wall(o.wallId);
    if (o && w) return openingPoint(w, o, 'c', 0);
  } else if (type === 'object') {
    const o = app.store.object(id);
    if (o) return { x: o.x, y: o.y };
  } else if (type === 'room') {
    const r = app.store.room(id);
    if (r) return labelPoint(r.inner);
  }
  return l.tip;
}

export function drawLabel(app: App, d: DrawingBuilder, l: LabelNote): void {
  const color = l.color ?? ANNO_COLOR;
  const text = labelText(app, l);
  const tip = labelTip(app, l);
  const { hw, hh } = textHalfSize(text, l.size);
  d.text(l.at, text, { size: l.size, color, align: 'center', baseline: 'middle' });
  if (dist(tip, l.at) < hw + l.size) return;
  // Leader from the side of the text facing the target, with a short shoulder.
  const side = tip.x < l.at.x ? -1 : 1;
  const shoulder = { x: l.at.x + side * (hw + l.size * 0.3), y: l.at.y + Math.min(hh * 0.2, l.size * 0.1) };
  const knee = { x: shoulder.x + side * l.size * 0.9, y: shoulder.y };
  d.poly([shoulder, knee, tip], { stroke: { color, width: 0.75 } });
  drawMark(d, tip, sub(tip, knee), l.arrow ?? 'dot', l.size * 0.8, color);
}

/** A linked callout shows its layout page's number as the lower text. */
export function linkedCallout(data: PlanData, c: CalloutNote): CalloutNote {
  if (!c.linkPage) return c;
  const sheets = (data as unknown as { layout?: { sheets?: { id: string }[] } }).layout?.sheets ?? [];
  const i = sheets.findIndex((s) => s.id === c.linkPage);
  return i >= 0 ? { ...c, lower: String(i + 1) } : c;
}

/** Draw one annotation (shared by the drawer and previews). */
export function drawAnnotation(app: App, d: DrawingBuilder, a: Annotation, color?: string, nums?: Map<string, number>): void {
  const s = app.store.data.settings;
  switch (a.kind) {
    case 'text':
      drawTextNote(d, a, s, color);
      break;
    case 'callout':
      drawCallout(d, linkedCallout(app.store.data, a), color);
      break;
    case 'marker':
      drawMarker(d, a, Math.max(3, a.size * 0.5), color);
      break;
    case 'note': {
      const num = (nums ?? noteNumbers(app.store.data.annotations)).get(a.id) ?? 0;
      const shape = noteTypesOf(s).find((t) => t.id === a.type)?.shape ?? 'hexagon';
      drawNote(d, a, num, shape, color);
      break;
    }
    case 'note-schedule':
      drawNoteSchedule(d, app.store.data, a, color);
      break;
    case 'arrow':
      drawArrow(d, color ? { ...a, color } : a);
      break;
    case 'north':
      drawNorthArrow(d, color ? { ...a, color } : a, s.northAngle ?? 0);
      break;
    case 'cloud':
      drawCloud(d, color ? { ...a, color } : a);
      break;
    case 'label':
      drawLabel(app, d, color ? { ...a, color } : a);
      break;
  }
}

const TEXTY = new Set(['text', 'callout', 'label', 'marker', 'note', 'note-schedule']);

registerDrawer({
  id: 'annotations',
  order: 86,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const list = app.store.data.annotations;
    if (!list?.length) return;
    const nums = noteNumbers(list);
    for (const a of list) {
      // North arrows show on every floor.
      if (a.kind !== 'north' && a.levelId !== level.id) continue;
      if (editingIds.has(a.id)) continue;
      const ref = { type: ENTITY_OF[a.kind], id: a.id };
      d.with({ layer: annoLayer(a), ref, pick: TEXTY.has(a.kind) ? PICK_TEXT : PICK_ANNO }, () => drawAnnotation(app, d, a, undefined, nums));
    }
  },
});

/** Distance from p to the dimension line of a layout, and the position along it. */
export function onDimLine(L: DimLayout, p: Vec2): { d: number; s: number } {
  if (!L.feet.length) return { d: Infinity, s: 0 };
  const lineC = dot(L.feet[0], L.n);
  return { d: Math.abs(dot(p, L.n) - lineC), s: dot(p, L.u) };
}

export { r3 as round3 };
