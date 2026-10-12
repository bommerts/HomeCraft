// The vector "sheet drawing" both output writers consume (svg.ts for the
// on-screen preview and printing, pdf.ts for PDF export). Coordinates and
// sizes are paper inches, origin top-left, y down. Pure.

import type { Rgba } from './color';

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export type Seg =
  | { k: 'M' | 'L'; x: number; y: number }
  | { k: 'C'; x1: number; y1: number; x2: number; y2: number; x: number; y: number }
  | { k: 'Z' };

export interface StrokeStyle {
  color: Rgba;
  /** Line width in paper inches. */
  width: number;
  /** Dash pattern in paper inches. */
  dash?: number[];
  cap?: 'butt' | 'round' | 'square';
  join?: 'miter' | 'round' | 'bevel';
}

export interface PathEl {
  t: 'path';
  segs: Seg[];
  stroke?: StrokeStyle;
  fill?: Rgba;
  evenOdd?: boolean;
}

export interface TextEl {
  t: 'text';
  /** Anchor on the baseline (left/centre/right per align). */
  x: number;
  y: number;
  text: string;
  /** Font size (em) in paper inches. */
  size: number;
  bold?: boolean;
  italic?: boolean;
  color: Rgba;
  align: 'left' | 'center' | 'right';
  /** Radians, clockwise on the page, about the anchor. */
  angle?: number;
}

export interface ImageEl {
  t: 'image';
  /** Top-left corner and size. */
  x: number;
  y: number;
  w: number;
  h: number;
  /** data: URL. */
  src: string;
  opacity?: number;
  /** Radians, clockwise on the page, about the top-left corner. */
  angle?: number;
}

export interface GroupEl {
  t: 'group';
  /** Translation applied to the group's contents (and its clip). */
  dx?: number;
  dy?: number;
  /** Clip rectangle in the group's own (translated) coordinates. */
  clip?: Rect;
  children: El[];
}

export type El = PathEl | TextEl | ImageEl | GroupEl;

// ---------------------------------------------------------------------------
// Path helpers

export function rectSegs(r: Rect): Seg[] {
  return [
    { k: 'M', x: r.x, y: r.y },
    { k: 'L', x: r.x + r.w, y: r.y },
    { k: 'L', x: r.x + r.w, y: r.y + r.h },
    { k: 'L', x: r.x, y: r.y + r.h },
    { k: 'Z' },
  ];
}

export function lineSegs(x1: number, y1: number, x2: number, y2: number): Seg[] {
  return [
    { k: 'M', x: x1, y: y1 },
    { k: 'L', x: x2, y: y2 },
  ];
}

const TAU = Math.PI * 2;

/**
 * Signed sweep of a canvas-style arc from a0 to a1 (radians). `increasing`
 * = angles grow (clockwise on screen, y down). Matches CanvasRenderingContext2D.arc:
 * a span of 2π or more is a full circle, otherwise the sweep runs the short
 * way round in the given direction.
 */
export function arcSweep(a0: number, a1: number, increasing: boolean): number {
  if (increasing) {
    if (a1 - a0 >= TAU) return TAU;
    if (a0 > a1) return TAU - ((a0 - a1) % TAU);
    return a1 - a0;
  }
  if (a0 - a1 >= TAU) return -TAU;
  if (a0 < a1) return -(TAU - ((a1 - a0) % TAU));
  return a1 - a0;
}

/**
 * Cubic Bézier segments for a circular arc starting at angle a0 with a signed
 * sweep. The first segment is a moveTo unless `connect` (then lineTo).
 */
export function arcSegs(cx: number, cy: number, r: number, a0: number, sweep: number, connect = false): Seg[] {
  const out: Seg[] = [];
  const n = Math.max(1, Math.ceil(Math.abs(sweep) / (Math.PI / 2) - 1e-9));
  const step = sweep / n;
  const k = (4 / 3) * Math.tan(step / 4);
  let a = a0;
  out.push({ k: connect ? 'L' : 'M', x: cx + r * Math.cos(a), y: cy + r * Math.sin(a) });
  for (let i = 0; i < n; i++) {
    const b = a + step;
    const ca = Math.cos(a);
    const sa = Math.sin(a);
    const cb = Math.cos(b);
    const sb = Math.sin(b);
    out.push({
      k: 'C',
      x1: cx + r * (ca - k * sa),
      y1: cy + r * (sa + k * ca),
      x2: cx + r * (cb + k * sb),
      y2: cy + r * (sb - k * cb),
      x: cx + r * cb,
      y: cy + r * sb,
    });
    a = b;
  }
  return out;
}

export interface P2 {
  x: number;
  y: number;
}

/**
 * Hatch lines clipped to a polygon (even-odd), as segments in the polygon's
 * coordinates. `angleDeg` is counter-clockwise on screen from +x (y down);
 * lines sit at whole multiples of `spacing` from the origin so neighbouring
 * areas line up. Returns at most `maxLines` lines' worth of segments.
 */
export function hatchSegments(poly: P2[], spacing: number, angleDeg: number, maxLines = 4000): [P2, P2][] {
  if (poly.length < 3 || !(spacing > 0)) return [];
  const a = (angleDeg * Math.PI) / 180;
  // Direction on screen (y down): counter-clockwise means y decreases.
  const d = { x: Math.cos(a), y: -Math.sin(a) };
  const n = { x: -d.y, y: d.x };
  let lo = Infinity;
  let hi = -Infinity;
  const s = poly.map((p) => {
    const v = p.x * n.x + p.y * n.y;
    lo = Math.min(lo, v);
    hi = Math.max(hi, v);
    return v;
  });
  const first = Math.ceil(lo / spacing);
  const last = Math.floor(hi / spacing);
  if (last - first + 1 > maxLines) return [];
  const out: [P2, P2][] = [];
  for (let i = first; i <= last; i++) {
    const t = i * spacing;
    const us: number[] = [];
    for (let j = 0; j < poly.length; j++) {
      const k = (j + 1) % poly.length;
      const sj = s[j];
      const sk = s[k];
      if (sj > t === sk > t) continue;
      const f = (t - sj) / (sk - sj);
      const x = poly[j].x + (poly[k].x - poly[j].x) * f;
      const y = poly[j].y + (poly[k].y - poly[j].y) * f;
      us.push(x * d.x + y * d.y);
    }
    us.sort((p, q) => p - q);
    for (let m = 0; m + 1 < us.length; m += 2) {
      if (us[m + 1] - us[m] < 1e-9) continue;
      const at = (u: number): P2 => ({ x: n.x * t + d.x * u, y: n.y * t + d.y * u });
      out.push([at(us[m]), at(us[m + 1])]);
    }
  }
  return out;
}

/** Bounds of a set of points, or null. */
export function boundsOf(pts: P2[]): Rect | null {
  if (!pts.length) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const p of pts) {
    x0 = Math.min(x0, p.x);
    y0 = Math.min(y0, p.y);
    x1 = Math.max(x1, p.x);
    y1 = Math.max(y1, p.y);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

export function rectsOverlap(a: Rect, b: Rect): boolean {
  return a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h;
}

/** Normalize a rect with possibly negative size. */
export function normRect(r: Rect): Rect {
  return { x: Math.min(r.x, r.x + r.w), y: Math.min(r.y, r.y + r.h), w: Math.abs(r.w), h: Math.abs(r.h) };
}
