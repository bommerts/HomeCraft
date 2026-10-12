// Plan-symbol drawing helpers. Symbols are drawn in the object's local frame
// (x across the width, y from the back at -d/2 to the front at +d/2) and
// mapped to the plan by the catalog's `local` function, so rotation and
// mirroring come for free. Curves are emitted as polylines (they survive any
// rotation/mirror and export cleanly). Line weights follow drafting
// practice: a firm outline, lighter detail lines, fine/hidden lines.

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';

export const INK = '#2b2925';
export const INK2 = '#4d4943';
export const INK3 = '#8a857b';
export const PAPER = '#ffffff';

export interface Style {
  stroke?: Stroke | null;
  fill?: string;
  hatch?: { spacing: number; angle: number; color: string; cross?: boolean };
}

/** Firm object outline with a white fill (makes the whole footprint clickable). */
export const OUTLINE: Style = { stroke: { color: INK, width: 1.1 }, fill: PAPER };
/** Inner edges and details. */
export const DETAIL: Style = { stroke: { color: INK2, width: 0.7 } };
/** Fine lines (seat lines, grates, textures). */
export const FINE: Style = { stroke: { color: INK3, width: 0.5 } };
/** Hidden / overhead lines. */
export const HIDDEN: Style = { stroke: { color: INK2, width: 0.7, dash: [4, 3] } };
/** Overhead outline (things above the cut plane, e.g. hoods and microwaves). */
export const OVERHEAD: Style = { stroke: { color: INK, width: 0.9, dash: [6, 3] } };
/** Small solid dots (drains, knobs). */
export const DOT: Style = { stroke: { color: INK2, width: 0.6 }, fill: INK2 };

export type Pt = [number, number];

export interface Pen {
  /** Width and depth of the object. */
  w: number;
  d: number;
  o: PlacedObject;
  /** Local -> plan. */
  L(p: Pt): Vec2;
  poly(pts: Pt[], st: Style, closed?: boolean): void;
  line(a: Pt, b: Pt, st?: Style): void;
  /** Rectangle from (x0, y0) to (x1, y1). */
  rect(x0: number, y0: number, x1: number, y1: number, st: Style): void;
  /** Rounded rectangle centered at (cx, cy). */
  rrect(cx: number, cy: number, w: number, h: number, r: number, st: Style): void;
  ellipse(cx: number, cy: number, rx: number, ry: number, st: Style, n?: number): void;
  circle(cx: number, cy: number, r: number, st: Style, n?: number): void;
  /** Elliptical arc from angle a0 to a1 (radians, local x toward local y). */
  arc(cx: number, cy: number, rx: number, ry: number, a0: number, a1: number, st: Style, n?: number): void;
  /** Upright centered text (plan inches). Skipped when the object has its own label. */
  text(cx: number, cy: number, s: string, size?: number): void;
  /**
   * Draw things that are above the plan's cut height (hoods, microwaves):
   * inside their outline they are picked after objects on the floor below
   * them (a range under a hood), but see overheadOutline/grab.
   */
  overhead(fn: () => void): void;
  /** A dashed overhead outline: clicking its edge picks the object even over another one. */
  overheadOutline(pts: Pt[]): void;
  /** Emit with a high pick priority (a spot that always selects this object). */
  grab(fn: () => void): void;
}

export function rrectPts(cx: number, cy: number, w: number, h: number, r: number, n = 5): Pt[] {
  const rr = Math.max(0, Math.min(r, w / 2, h / 2));
  if (rr < 1e-3)
    return [
      [cx - w / 2, cy - h / 2],
      [cx + w / 2, cy - h / 2],
      [cx + w / 2, cy + h / 2],
      [cx - w / 2, cy + h / 2],
    ];
  const out: Pt[] = [];
  const cs: [number, number, number][] = [
    [cx + w / 2 - rr, cy - h / 2 + rr, -90],
    [cx + w / 2 - rr, cy + h / 2 - rr, 0],
    [cx - w / 2 + rr, cy + h / 2 - rr, 90],
    [cx - w / 2 + rr, cy - h / 2 + rr, 180],
  ];
  for (const [x, y, a0] of cs) {
    for (let i = 0; i <= n; i++) {
      const a = ((a0 + (90 * i) / n) * Math.PI) / 180;
      out.push([x + rr * Math.cos(a), y + rr * Math.sin(a)]);
    }
  }
  return out;
}

export function ellipsePts(cx: number, cy: number, rx: number, ry: number, a0 = 0, a1 = Math.PI * 2, n = 40): Pt[] {
  const out: Pt[] = [];
  const full = Math.abs(a1 - a0) >= Math.PI * 2 - 1e-9;
  const steps = Math.max(4, Math.round((n * Math.abs(a1 - a0)) / (Math.PI * 2)));
  for (let i = 0; i < (full ? steps : steps + 1); i++) {
    const a = a0 + ((a1 - a0) * i) / steps;
    out.push([cx + rx * Math.cos(a), cy + ry * Math.sin(a)]);
  }
  return out;
}

export function makePen(d: DrawingBuilder, o: PlacedObject, local: (p: Vec2) => Vec2): Pen {
  const L = (p: Pt): Vec2 => local({ x: p[0], y: p[1] });
  const emit = (pts: Pt[], st: Style, closed: boolean): void => {
    if (pts.length < 2) return;
    const style: Parameters<DrawingBuilder['poly']>[1] = { closed };
    if (st.fill && closed) style.fill = st.fill;
    if (st.stroke) style.stroke = st.stroke;
    if (st.hatch && closed) style.hatch = st.hatch;
    d.poly(pts.map(L), style);
  };
  return {
    w: o.width,
    d: o.depth,
    o,
    L,
    poly: (pts, st, closed = true) => emit(pts, st, closed),
    line: (a, b, st = DETAIL) => emit([a, b], { stroke: st.stroke }, false),
    rect: (x0, y0, x1, y1, st) =>
      emit(
        [
          [x0, y0],
          [x1, y0],
          [x1, y1],
          [x0, y1],
        ],
        st,
        true,
      ),
    rrect: (cx, cy, w, h, r, st) => emit(rrectPts(cx, cy, w, h, r), st, true),
    ellipse: (cx, cy, rx, ry, st, n = 40) => emit(ellipsePts(cx, cy, rx, ry, 0, Math.PI * 2, n), st, true),
    circle: (cx, cy, r, st, n) => emit(ellipsePts(cx, cy, r, r, 0, Math.PI * 2, n ?? Math.max(12, Math.min(40, Math.round(r * 4)))), st, true),
    arc: (cx, cy, rx, ry, a0, a1, st, n = 24) => emit(ellipsePts(cx, cy, rx, ry, a0, a1, n), { stroke: st.stroke }, false),
    text: (cx, cy, s, size = 5) => {
      if (o.label) return;
      d.text(L([cx, cy]), s, { size, color: INK2 });
    },
    overhead: (fn) => d.with({ pick: 1.5 }, fn),
    overheadOutline: (pts) => {
      // An invisible closed area (hit-testing only) and the dashed edge.
      d.with({ pick: 1.5 }, () => emit(pts, {}, true));
      d.with({ pick: 2.5 }, () => emit([...pts, pts[0]], OVERHEAD, false));
    },
    grab: (fn) => d.with({ pick: 2.5 }, fn),
  };
}

/** Text size that fits a label of `chars` characters in a box. */
export function fitText(w: number, h: number, chars: number, max = 5): number {
  return Math.max(2.5, Math.min(max, 5, (w * 0.7) / Math.max(chars * 0.62, 1), h * 0.4));
}
