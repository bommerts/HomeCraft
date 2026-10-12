// Small builders for sheet elements (elements.ts), shared by the composers.
// Paper inches, y down. Pure.

import { BLACK, type Rgba } from './color';
import { rectSegs, type PathEl, type Rect, type Seg, type StrokeStyle, type TextEl } from './elements';

/** One point in paper inches. */
export const PT = 1 / 72;
/** One millimetre in paper inches. */
export const MM = 1 / 25.4;
/** Muted caption ink (title-block captions, placeholders). */
export const CAPTION: Rgba = { r: 96, g: 94, b: 88, a: 1 };
/** Screen-only notices (never printed). */
export const NOTICE: Rgba = { r: 176, g: 96, b: 0, a: 1 };

export function stroke(color: Rgba, width: number, dash?: number[]): StrokeStyle {
  return dash?.length ? { color, width, dash } : { color, width };
}

export function rectEl(r: Rect, opts: { stroke?: StrokeStyle; fill?: Rgba }): PathEl {
  return { t: 'path', segs: rectSegs(r), ...opts };
}

export function lineEl(x1: number, y1: number, x2: number, y2: number, s: StrokeStyle): PathEl {
  return {
    t: 'path',
    segs: [
      { k: 'M', x: x1, y: y1 },
      { k: 'L', x: x2, y: y2 },
    ],
    stroke: s,
  };
}

/** A polyline or polygon through points. */
export function polyEl(pts: { x: number; y: number }[], closed: boolean, opts: { stroke?: StrokeStyle; fill?: Rgba }): PathEl {
  const segs: Seg[] = pts.map((p, i) => ({ k: i ? 'L' : 'M', x: p.x, y: p.y }));
  if (closed) segs.push({ k: 'Z' });
  return { t: 'path', segs, ...opts };
}

export function textEl(x: number, y: number, text: string, size: number, opts: Partial<Omit<TextEl, 't' | 'x' | 'y' | 'text' | 'size'>> = {}): TextEl {
  return {
    t: 'text',
    x,
    y,
    text,
    size,
    color: opts.color ?? BLACK,
    align: opts.align ?? 'left',
    ...(opts.bold ? { bold: true } : {}),
    ...(opts.italic ? { italic: true } : {}),
    ...(opts.angle ? { angle: opts.angle } : {}),
  };
}

/** Path segments of an ellipse inscribed in a rect (four cubic arcs). */
export function ellipseSegs(r: Rect): Seg[] {
  const rx = Math.abs(r.w) / 2;
  const ry = Math.abs(r.h) / 2;
  const cx = Math.min(r.x, r.x + r.w) + rx;
  const cy = Math.min(r.y, r.y + r.h) + ry;
  const k = 0.5522847498;
  return [
    { k: 'M', x: cx + rx, y: cy },
    { k: 'C', x1: cx + rx, y1: cy + ry * k, x2: cx + rx * k, y2: cy + ry, x: cx, y: cy + ry },
    { k: 'C', x1: cx - rx * k, y1: cy + ry, x2: cx - rx, y2: cy + ry * k, x: cx - rx, y: cy },
    { k: 'C', x1: cx - rx, y1: cy - ry * k, x2: cx - rx * k, y2: cy - ry, x: cx, y: cy - ry },
    { k: 'C', x1: cx + rx * k, y1: cy - ry, x2: cx + rx, y2: cy - ry * k, x: cx + rx, y: cy },
    { k: 'Z' },
  ];
}
