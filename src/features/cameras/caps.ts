// Section caps: the solid cut faces of walls and floor platforms where a
// cross-section plane slices through them, as rectangles in the plane's own
// coordinates (t = distance along the cut line from its start, y = height).
// Pure geometry, so it is unit-tested; views.ts turns the rectangles into a
// poché mesh lying on the cut plane.

import type { Vec2 } from '../../core/geometry';
import { lineFrame, lineIntervals } from './math';

export interface CapRect {
  t0: number;
  t1: number;
  y0: number;
  y1: number;
}

export interface CapWall {
  /** Plan outline of the wall (after joins). */
  outline: Vec2[];
  a: Vec2;
  b: Vec2;
  thickness: number;
  /** Absolute bottom and top of the wall. */
  y0: number;
  y1: number;
  /** Doors and windows: distances along the wall from `a` and absolute heights of the hole. */
  holes: { s0: number; s1: number; y0: number; y1: number }[];
}

export interface CapSlab {
  poly: Vec2[];
  y0: number;
  y1: number;
}

/** Remove a rectangle from a set of rectangles (each piece split into up to four). */
export function subtractRect(rects: CapRect[], h: CapRect): CapRect[] {
  const out: CapRect[] = [];
  for (const r of rects) {
    if (h.t1 <= r.t0 || h.t0 >= r.t1 || h.y1 <= r.y0 || h.y0 >= r.y1) {
      out.push(r);
      continue;
    }
    if (h.t0 > r.t0) out.push({ t0: r.t0, t1: h.t0, y0: r.y0, y1: r.y1 });
    if (h.t1 < r.t1) out.push({ t0: h.t1, t1: r.t1, y0: r.y0, y1: r.y1 });
    const t0 = Math.max(r.t0, h.t0);
    const t1 = Math.min(r.t1, h.t1);
    if (h.y0 > r.y0) out.push({ t0, t1, y0: r.y0, y1: h.y0 });
    if (h.y1 < r.y1) out.push({ t0, t1, y0: h.y1, y1: r.y1 });
  }
  return out.filter((r) => r.t1 - r.t0 > 1e-3 && r.y1 - r.y0 > 1e-3);
}

/** The cut faces of walls (minus their door and window holes) and slabs on the plane through a-b. */
export function sectionCaps(a: Vec2, b: Vec2, walls: CapWall[], slabs: CapSlab[]): CapRect[] {
  const out: CapRect[] = [];
  for (const w of walls) {
    let rects: CapRect[] = lineIntervals(a, b, w.outline).map(([t0, t1]) => ({ t0, t1, y0: w.y0, y1: w.y1 }));
    if (!rects.length) continue;
    const { u, n } = lineFrame(w.a, w.b);
    const half = w.thickness / 2 + 1;
    for (const h of w.holes) {
      const c0 = { x: w.a.x + u.x * h.s0, y: w.a.y + u.y * h.s0 };
      const c1 = { x: w.a.x + u.x * h.s1, y: w.a.y + u.y * h.s1 };
      const foot = [
        { x: c0.x + n.x * half, y: c0.y + n.y * half },
        { x: c1.x + n.x * half, y: c1.y + n.y * half },
        { x: c1.x - n.x * half, y: c1.y - n.y * half },
        { x: c0.x - n.x * half, y: c0.y - n.y * half },
      ];
      for (const [t0, t1] of lineIntervals(a, b, foot)) rects = subtractRect(rects, { t0, t1, y0: h.y0, y1: h.y1 });
    }
    out.push(...rects);
  }
  for (const s of slabs) {
    for (const [t0, t1] of lineIntervals(a, b, s.poly)) if (s.y1 - s.y0 > 1e-3) out.push({ t0, t1, y0: s.y0, y1: s.y1 });
  }
  return out;
}
