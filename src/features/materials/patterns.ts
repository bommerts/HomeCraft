// Pure pattern geometry shared by several texture generators (and unit
// tested): herringbone / chevron plank layout, hexagonal and running-bond
// layouts, random course layouts for stone and siding.
// Everything is in the nominal 512 px tile coordinates of tex.ts.

import { mod, rng, S } from './tex';

export interface PlankHit {
  /** Plank id, unique within one tile (wraps at the tile edge). */
  id: number;
  /** Position along and across the plank (px), and the plank's length and width. */
  along: number;
  across: number;
  length: number;
  width: number;
  /** True for planks running up-left to down-right (the second herringbone direction). */
  flip: boolean;
}

/**
 * 45° herringbone: planks `ratio` times as long as they are wide; `rows`
 * plank widths (× √2) fit the tile height. rows is rounded up to a multiple
 * of ratio so the pattern repeats across the tile.
 */
export function herringbone(x: number, y: number, rows: number, ratio: number, out: PlankHit): PlankHit {
  ratio = Math.max(1, Math.round(ratio));
  rows = Math.max(ratio, Math.ceil(rows / ratio) * ratio);
  const W = S / (rows * Math.SQRT2);
  const L = ratio * W;
  const a = (x + y) / Math.SQRT2;
  const b = (y - x) / Math.SQRT2;
  const m0 = Math.floor((a - b + W + L) / (2 * L));
  const bands = rows / ratio;
  for (const m of [m0, m0 - 1, m0 + 1, m0 - 2]) {
    const a1 = a - m * L;
    const b1 = b + m * L;
    let k = Math.floor(b1 / W);
    const u = a1 - k * W;
    if (u >= 0 && u < L) {
      out.id = (mod(k, rows) * bands + mod(m, bands)) * 2;
      out.along = u;
      out.across = b1 - k * W;
      out.length = L;
      out.width = W;
      out.flip = false;
      return out;
    }
    k = Math.floor(a1 / W);
    const w = b1 - k * W - W;
    if (w >= 0 && w < L) {
      out.id = (mod(k, rows) * bands + mod(m, bands)) * 2 + 1;
      out.along = w;
      out.across = a1 - k * W;
      out.length = L;
      out.width = W;
      out.flip = true;
      return out;
    }
  }
  out.id = -1;
  out.along = 0;
  out.across = 0;
  out.length = L;
  out.width = W;
  out.flip = false;
  return out;
}

/** Chevron: `cols` V-shapes across the tile, `rows` plank pitches down it (45° planks). */
export function chevron(x: number, y: number, rows: number, cols: number, out: PlankHit): PlankHit {
  const cw = S / (2 * cols);
  const c = Math.floor(x / cw);
  const lx = x - c * cw;
  const tri = cw - Math.abs(mod(x, 2 * cw) - cw);
  const ph = S / rows;
  const v = mod(y - tri, S);
  const r = Math.floor(v / ph);
  out.id = mod(c, 2 * cols) * rows + mod(r, rows);
  out.along = lx * Math.SQRT2;
  out.across = (v - r * ph) / Math.SQRT2;
  out.length = cw * Math.SQRT2;
  out.width = ph / Math.SQRT2;
  out.flip = mod(c, 2) === 1;
  return out;
}

export interface HexHit {
  id: number;
  /** Offset from the hexagon's centre (px). */
  dx: number;
  dy: number;
  /** Apothem (centre to edge) and the hex norm of (dx, dy) (equals the apothem on the edge). */
  apothem: number;
  norm: number;
}

/**
 * Flat-top hexagons: `pairs` pairs of columns across the tile and the
 * nearest whole number of rows down it (the tile's real height should be
 * hexAspect(pairs) times its width).
 */
export function hexagon(x: number, y: number, pairs: number, out: HexHit): HexHit {
  const rows = hexRows(pairs);
  const r = S / (3 * pairs);
  const rowH = Math.sqrt(3) * r;
  // Work in "true" hex units: stretch y so the rows fill the tile exactly.
  const Y = (y / S) * rows * rowH;
  const c0 = Math.round(x / (1.5 * r));
  let best = Infinity;
  for (let c = c0 - 1; c <= c0 + 1; c++) {
    const off = mod(c, 2) === 1 ? rowH / 2 : 0;
    const j0 = Math.round((Y - off) / rowH);
    for (let j = j0 - 1; j <= j0 + 1; j++) {
      const cx = c * 1.5 * r;
      const cy = j * rowH + off;
      const dx = x - cx;
      const dy = Y - cy;
      const d = dx * dx + dy * dy;
      if (d < best) {
        best = d;
        out.id = mod(j, rows) * (2 * pairs) + mod(c, 2 * pairs);
        out.dx = dx;
        out.dy = dy;
      }
    }
  }
  const ax = Math.abs(out.dx);
  const ay = Math.abs(out.dy);
  out.apothem = (Math.sqrt(3) / 2) * r;
  out.norm = Math.max(ay, ax * (Math.sqrt(3) / 2) + ay * 0.5);
  return out;
}

export function hexRows(pairs: number): number {
  return Math.max(1, Math.round(Math.sqrt(3) * pairs));
}

/** Real-world height / width of a hexagon tile texture with this many column pairs. */
export function hexAspect(pairs: number): number {
  return (hexRows(pairs) * Math.sqrt(3)) / (3 * pairs);
}

export interface Course {
  y0: number;
  y1: number;
  /** Horizontal shift of the joints (px). */
  offset: number;
  /** Joint positions within [0, 512) after the shift, ascending; a unit runs from cuts[i] to cuts[i+1] (wrapping). */
  cuts: number[];
  /** A random number per unit (same order as cuts). */
  rand: number[];
}

/**
 * Random courses (stone, ledgestone, shakes): `count` courses with heights
 * varying by ±heightVar, each split into units about `aspect` times as wide
 * as the course is tall (widths varying by ±widthVar).
 */
export function randomCourses(seed: number, count: number, heightVar: number, aspect: number, widthVar: number): Course[] {
  const R = rng(seed);
  const hs: number[] = [];
  for (let i = 0; i < count; i++) hs.push(1 + (R() * 2 - 1) * heightVar);
  const total = hs.reduce((s, h) => s + h, 0);
  const out: Course[] = [];
  let y = 0;
  for (let i = 0; i < count; i++) {
    const h = (hs[i] / total) * S;
    const y1 = i === count - 1 ? S : y + h;
    const units = Math.max(1, Math.round(S / Math.max(4, (y1 - y) * aspect)));
    const ws: number[] = [];
    for (let k = 0; k < units; k++) ws.push(1 + (R() * 2 - 1) * widthVar);
    const wt = ws.reduce((s, w) => s + w, 0);
    const cuts: number[] = [];
    const rand: number[] = [];
    let x = 0;
    for (let k = 0; k < units; k++) {
      cuts.push(x);
      rand.push(R());
      x += (ws[k] / wt) * S;
    }
    out.push({ y0: y, y1, offset: R() * S, cuts, rand });
    y = y1;
  }
  return out;
}

export interface UnitHit {
  /** Unit id within the tile. */
  id: number;
  rand: number;
  /** Distances to the unit's left/right/top/bottom edges (px). */
  left: number;
  right: number;
  top: number;
  bottom: number;
  course: number;
}

/** Locate the unit of a course layout containing (x, y). */
export function courseUnit(courses: Course[], x: number, y: number, out: UnitHit): UnitHit {
  let ci = 0;
  while (ci < courses.length - 1 && y >= courses[ci].y1) ci++;
  const c = courses[ci];
  const lx = mod(x - c.offset, S);
  let k = c.cuts.length - 1;
  for (let i = 1; i < c.cuts.length; i++) {
    if (lx < c.cuts[i]) {
      k = i - 1;
      break;
    }
  }
  const x0 = c.cuts[k];
  const x1 = k + 1 < c.cuts.length ? c.cuts[k + 1] : S;
  out.id = ci * 64 + k;
  out.rand = c.rand[k];
  out.left = lx - x0;
  out.right = x1 - lx;
  out.top = y - c.y0;
  out.bottom = c.y1 - y;
  out.course = ci;
  return out;
}

/**
 * A regular grid of units (tiles, bricks): `cols` × `rows` across the tile,
 * odd rows shifted by `offset` of a unit (0.5 = running bond).
 */
export function gridUnit(x: number, y: number, cols: number, rows: number, offset: number, out: UnitHit): UnitHit {
  const cw = S / cols;
  const ch = S / rows;
  const j = Math.floor(y / ch);
  const xo = mod(x - mod(j, 2) * offset * cw, S);
  const i = Math.floor(xo / cw);
  const lx = xo - i * cw;
  const ly = y - j * ch;
  out.id = mod(j, rows) * cols + mod(i, cols);
  out.rand = 0;
  out.left = lx;
  out.right = cw - lx;
  out.top = ly;
  out.bottom = ch - ly;
  out.course = mod(j, rows);
  return out;
}

export function newUnit(): UnitHit {
  return { id: 0, rand: 0, left: 0, right: 0, top: 0, bottom: 0, course: 0 };
}

export function newPlank(): PlankHit {
  return { id: 0, along: 0, across: 0, length: 0, width: 0, flip: false };
}

export function newHex(): HexHit {
  return { id: 0, dx: 0, dy: 0, apothem: 0, norm: 0 };
}
