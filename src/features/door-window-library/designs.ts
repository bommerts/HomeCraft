// Door leaf designs as a layout of parts in leaf coordinates (x across the
// leaf from 0 to w, y up from 0 to h). The same layout drives the 3D model
// (full-thickness stiles and rails, recessed and raised panels, glass,
// louvers, planks and braces) and the elevation thumbnails.

import type { Vec2 } from '../../core/geometry';
import type { LeafDesign } from './styles';
import type { PanePos } from './shapes';

export interface Rect {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

export interface LeafLayout {
  /** Full-thickness members (stiles, rails, mullions, planks, a slab). */
  frame: Rect[];
  /** Recessed panels; raised ones get a raised field. */
  panels: { r: Rect; raised: boolean }[];
  /** Glass openings (the glazing uses the opening's lites). */
  glass: { r: Rect; pos: PanePos; fixedLites?: [Vec2, Vec2][] }[];
  /** Louvered areas. */
  louvers: Rect[];
  /** Applied boards on both faces (barn door braces), as segments with a width. */
  braces: { a: Vec2; b: Vec2; w: number }[];
  /** A thin core behind planks (so the plank gaps are not see-through). */
  core?: Rect;
  /** Shelf / dentil rail proud of both faces. */
  shelves: Rect[];
}

const R = (x0: number, y0: number, x1: number, y1: number): Rect => ({ x0, y0, x1, y1 });

function empty(): LeafLayout {
  return { frame: [], panels: [], glass: [], louvers: [], braces: [], shelves: [] };
}

/** Stiles and rails around the leaf, with intermediate rails at the given heights (centre y, height). */
function frameWith(L: LeafLayout, w: number, h: number, stile: number, top: number, bottom: number, rails: { y: number; h: number }[]): { x0: number; x1: number; bands: [number, number][] } {
  L.frame.push(R(0, 0, stile, h), R(w - stile, 0, w, h), R(stile, h - top, w - stile, h), R(stile, 0, w - stile, bottom));
  const ys: [number, number][] = [];
  let cur = bottom;
  for (const r of [...rails].sort((a, b) => a.y - b.y)) {
    const r0 = Math.max(cur + 1, r.y - r.h / 2);
    const r1 = Math.min(h - top - 1, r.y + r.h / 2);
    if (r1 <= r0) continue;
    L.frame.push(R(stile, r0, w - stile, r1));
    ys.push([cur, r0]);
    cur = r1;
  }
  ys.push([cur, h - top]);
  return { x0: stile, x1: w - stile, bands: ys };
}

export function leafLayout(design: LeafDesign, w: number, h: number): LeafLayout {
  const L = empty();
  if (w < 4 || h < 8) {
    L.frame.push(R(0, 0, w, h));
    return L;
  }
  const narrow = w < 22;
  const stile = Math.min(narrow ? 3 : 4.5, w / 5);
  switch (design) {
    case 'slab':
      L.frame.push(R(0, 0, w, h));
      break;
    case 'glass-slab':
    case 'flush-glass':
      L.glass.push({ r: R(0, 0, w, h), pos: 'single' });
      break;
    case 'six-panel': {
      const top = 4.5;
      const bottom = Math.min(9, h * 0.11);
      const lock = Math.min(8, h * 0.1);
      const frieze = 4.5;
      const avail = h - top - bottom - lock - frieze;
      const bot = avail * 0.36;
      const mid = avail * 0.44;
      const yLock = bottom + bot + lock / 2;
      const yFrieze = bottom + bot + lock + mid + frieze / 2;
      const f = frameWith(L, w, h, stile, top, bottom, [
        { y: yLock, h: lock },
        { y: yFrieze, h: frieze },
      ]);
      const cols = narrow ? 1 : 2;
      const mull = narrow ? 0 : Math.min(4.5, (f.x1 - f.x0) / 6);
      const cw = (f.x1 - f.x0 - mull * (cols - 1)) / cols;
      for (const [b0, b1] of f.bands) {
        for (let c = 0; c < cols; c++) {
          const x0 = f.x0 + c * (cw + mull);
          L.panels.push({ r: R(x0, b0, x0 + cw, b1), raised: true });
        }
        if (cols > 1) L.frame.push(R(f.x0 + cw, b0, f.x0 + cw + mull, b1));
      }
      break;
    }
    case 'shaker': {
      const top = 5;
      const bottom = Math.min(9, h * 0.11);
      const mid = Math.min(8, h * 0.1);
      const f = frameWith(L, w, h, stile + 0.5, top, bottom, [{ y: h * 0.42, h: mid }]);
      for (const [b0, b1] of f.bands) L.panels.push({ r: R(f.x0, b0, f.x1, b1), raised: false });
      break;
    }
    case 'full-lite': {
      const f = frameWith(L, w, h, stile, stile, Math.min(9, h * 0.11), []);
      for (const [b0, b1] of f.bands) L.glass.push({ r: R(f.x0, b0, f.x1, b1), pos: 'single' });
      break;
    }
    case 'half-lite': {
      const lockY = Math.min(40, h * 0.48);
      const f = frameWith(L, w, h, stile, stile, Math.min(9, h * 0.11), [{ y: lockY, h: 7 }]);
      const [low, high] = f.bands;
      L.glass.push({ r: R(f.x0, high[0], f.x1, high[1]), pos: 'single' });
      if (narrow) L.panels.push({ r: R(f.x0, low[0], f.x1, low[1]), raised: true });
      else {
        const mull = 4;
        const cw = (f.x1 - f.x0 - mull) / 2;
        L.panels.push({ r: R(f.x0, low[0], f.x0 + cw, low[1]), raised: true }, { r: R(f.x1 - cw, low[0], f.x1, low[1]), raised: true });
        L.frame.push(R(f.x0 + cw, low[0], f.x1 - cw, low[1]));
      }
      break;
    }
    case 'louvered': {
      const f = frameWith(L, w, h, stile, 4.5, Math.min(8, h * 0.1), h > 60 ? [{ y: h * 0.5, h: 4.5 }] : []);
      for (const [b0, b1] of f.bands) L.louvers.push(R(f.x0, b0, f.x1, b1));
      break;
    }
    case 'craftsman': {
      // Entry door: glass across the top, a dentil shelf, two tall panels below.
      const top = 5;
      const bottom = Math.min(9, h * 0.11);
      const glassH = Math.min(22, h * 0.27);
      const shelfY = h - top - glassH;
      const f = frameWith(L, w, h, stile + 0.5, top, bottom, [{ y: shelfY - 2.5, h: 5 }]);
      const [low, high] = f.bands;
      const fixed: [Vec2, Vec2][] = [];
      const gw = f.x1 - f.x0;
      for (let i = 1; i < 3; i++) fixed.push([{ x: f.x0 + (gw * i) / 3, y: high[0] }, { x: f.x0 + (gw * i) / 3, y: high[1] }]);
      L.glass.push({ r: R(f.x0, high[0], f.x1, high[1]), pos: 'single', fixedLites: fixed });
      L.shelves.push(R(stile - 1, shelfY - 1.5, w - stile + 1, shelfY));
      const mull = narrow ? 0 : 4;
      const cols = narrow ? 1 : 2;
      const cw = (f.x1 - f.x0 - mull * (cols - 1)) / cols;
      for (let c = 0; c < cols; c++) {
        const x0 = f.x0 + c * (cw + mull);
        L.panels.push({ r: R(x0, low[0], x0 + cw, low[1]), raised: false });
      }
      if (cols > 1) L.frame.push(R(f.x0 + cw, low[0], f.x0 + cw + mull, low[1]));
      break;
    }
    case 'barn': {
      // Vertical planks behind a frame with a Z brace.
      const planks = Math.max(3, Math.round(w / 6.5));
      const pw = w / planks;
      for (let i = 0; i < planks; i++) L.frame.push(R(i * pw + (i ? 0.12 : 0), 0, (i + 1) * pw - (i < planks - 1 ? 0.12 : 0), h));
      L.core = R(0.5, 0.5, w - 0.5, h - 0.5);
      const b = Math.min(5.5, w / 6);
      L.braces.push(
        { a: { x: 0, y: h - b / 2 }, b: { x: w, y: h - b / 2 }, w: b },
        { a: { x: 0, y: b / 2 }, b: { x: w, y: b / 2 }, w: b },
        { a: { x: b / 2, y: b }, b: { x: b / 2, y: h - b }, w: b },
        { a: { x: w - b / 2, y: b }, b: { x: w - b / 2, y: h - b }, w: b },
        { a: { x: b, y: b }, b: { x: w - b, y: h - b }, w: b * 0.9 },
      );
      break;
    }
  }
  return L;
}
