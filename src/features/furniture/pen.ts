// 2D plan-symbol helpers. A Pen draws in an object's local frame (x across
// the width, y from the back at -depth/2 to the front at +depth/2) through
// the `local` mapping the core hands to CatalogItem.symbol, so rotation and
// mirroring are handled for us. Curves are emitted as polylines so they
// mirror correctly.

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';

export type P2 = readonly [number, number];

/** Line work: outlines are the heaviest, details lighter, hidden lines dashed. */
export const INK = '#2b2a27';
export const DETAIL_INK = '#5f5b53';
export const FAINT_INK = '#8d887e';
export const FILL = '#ffffff';
export const SOFT_FILL = '#f7f5f1';
export const PLANT_INK = '#4d6b3c';
export const PLANT_FILL = '#eef3e6';

export const LINE = {
  outline: { color: INK, width: 1 } as Stroke,
  heavy: { color: INK, width: 1.4 } as Stroke,
  detail: { color: DETAIL_INK, width: 0.7 } as Stroke,
  fine: { color: FAINT_INK, width: 0.5 } as Stroke,
  hidden: { color: DETAIL_INK, width: 0.6, dash: [5, 3] } as Stroke,
  center: { color: DETAIL_INK, width: 0.6, dash: [10, 3, 2, 3] } as Stroke,
  plant: { color: PLANT_INK, width: 0.8 } as Stroke,
};

export interface PenStyle {
  fill?: string;
  stroke?: Stroke;
}

const OUT: PenStyle = { fill: FILL, stroke: LINE.outline };

interface Xf {
  x: number;
  y: number;
  c: number;
  s: number;
}

export class Pen {
  private tf: Xf[] = [];

  constructor(
    readonly d: DrawingBuilder,
    private readonly local: (p: Vec2) => Vec2,
  ) {}

  /** A local point mapped to plan coordinates (through any `at` frames). */
  p(x: number, y: number): Vec2 {
    let px = x;
    let py = y;
    for (let i = this.tf.length - 1; i >= 0; i--) {
      const t = this.tf[i];
      const nx = t.x + px * t.c - py * t.s;
      const ny = t.y + px * t.s + py * t.c;
      px = nx;
      py = ny;
    }
    return this.local({ x: px, y: py });
  }

  /** Draw inside a frame moved to (x, y) and turned by rot (radians, clockwise on screen). */
  at(x: number, y: number, rot: number, fn: () => void): void {
    this.tf.push({ x, y, c: Math.cos(rot), s: Math.sin(rot) });
    try {
      fn();
    } finally {
      this.tf.pop();
    }
  }

  poly(pts: P2[], style: PenStyle = OUT, closed = true): void {
    if (pts.length < 2) return;
    const q = pts.map(([x, y]) => this.p(x, y));
    if (closed) this.d.polygon(q, { fill: style.fill, stroke: style.stroke });
    else this.d.poly(q, { stroke: style.stroke ?? LINE.detail });
  }

  line(x0: number, y0: number, x1: number, y1: number, stroke: Stroke = LINE.detail): void {
    this.d.line(this.p(x0, y0), this.p(x1, y1), stroke);
  }

  /** Polyline through points. */
  path(pts: P2[], stroke: Stroke = LINE.detail): void {
    this.poly(pts, { stroke }, false);
  }

  rect(x0: number, y0: number, x1: number, y1: number, style: PenStyle = OUT): void {
    this.poly(
      [
        [x0, y0],
        [x1, y0],
        [x1, y1],
        [x0, y1],
      ],
      style,
    );
  }

  /** Rounded rectangle (corner radius r, clamped to fit). */
  rrect(x0: number, y0: number, x1: number, y1: number, r: number, style: PenStyle = OUT): void {
    this.poly(rrectPts(x0, y0, x1, y1, r), style);
  }

  /** Rectangle with independently rounded corners [backLeft, backRight, frontRight, frontLeft]. */
  rrect4(x0: number, y0: number, x1: number, y1: number, radii: [number, number, number, number], style: PenStyle = OUT): void {
    this.poly(rrectPts(x0, y0, x1, y1, radii), style);
  }

  circle(x: number, y: number, r: number, style: PenStyle = OUT): void {
    if (r <= 0) return;
    this.d.circle(this.p(x, y), r, { fill: style.fill, stroke: style.stroke });
  }

  ellipse(x: number, y: number, rx: number, ry: number, style: PenStyle = OUT, n = 36): void {
    const pts: P2[] = [];
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2;
      pts.push([x + Math.cos(a) * rx, y + Math.sin(a) * ry]);
    }
    this.poly(pts, style);
  }

  /** Arc from angle a0 to a1 (radians in local x/y). */
  arc(x: number, y: number, r: number, a0: number, a1: number, stroke: Stroke = LINE.detail, n = 16): void {
    this.path(arcPts(x, y, r, a0, a1, n), stroke);
  }
}

/** Points along an arc (local x/y, angles in radians). */
export function arcPts(x: number, y: number, r: number, a0: number, a1: number, n = 12): P2[] {
  const pts: P2[] = [];
  for (let i = 0; i <= n; i++) {
    const a = a0 + ((a1 - a0) * i) / n;
    pts.push([x + Math.cos(a) * r, y + Math.sin(a) * r]);
  }
  return pts;
}

/** Outline of a rounded rectangle; radii in order back-left, back-right, front-right, front-left. */
export function rrectPts(x0: number, y0: number, x1: number, y1: number, r: number | [number, number, number, number]): P2[] {
  const lx = Math.min(x0, x1);
  const hx = Math.max(x0, x1);
  const ly = Math.min(y0, y1);
  const hy = Math.max(y0, y1);
  const lim = Math.min(hx - lx, hy - ly) / 2;
  const rs = (typeof r === 'number' ? [r, r, r, r] : r).map((v) => Math.max(0, Math.min(v, lim)));
  const pts: P2[] = [];
  const corner = (cx: number, cy: number, rad: number, a0: number, px: number, py: number): void => {
    if (rad < 0.05) {
      pts.push([px, py]);
      return;
    }
    for (let i = 0; i <= 4; i++) {
      const a = a0 + (i / 4) * (Math.PI / 2);
      pts.push([cx + Math.cos(a) * rad, cy + Math.sin(a) * rad]);
    }
  };
  corner(lx + rs[0], ly + rs[0], rs[0], Math.PI, lx, ly);
  corner(hx - rs[1], ly + rs[1], rs[1], -Math.PI / 2, hx, ly);
  corner(hx - rs[2], hy - rs[2], rs[2], 0, hx, hy);
  corner(lx + rs[3], hy - rs[3], rs[3], Math.PI / 2, lx, hy);
  return pts;
}
