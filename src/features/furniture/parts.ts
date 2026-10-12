// Shared assemblies: upholstered seating, chairs, tables, case goods
// (drawers/doors), shelves with books. Each has a 3D builder working in a
// Model and, where it matters, a matching plan-symbol drawer, both driven by
// the same dimensions so plan and 3D agree.

import { clamp, rng, type Model } from './mesh';
import { FILL, LINE, SOFT_FILL, type Pen } from './pen';

const OUT = { fill: FILL, stroke: LINE.outline };
const NOFILL_DETAIL = { stroke: LINE.detail };
const NOFILL_FINE = { stroke: LINE.fine };

// ---------------------------------------------------------------------------
// Legs

/** Four tapered legs at the corners of a w x d rectangle centred on (x, z), inset by `inset`. */
export function legs4(m: Model, slot: string, w: number, d: number, h: number, inset: number, top = 1.6, bot = 1.0, y = 0, x = 0, z = 0, splay = 0): void {
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      m.taper(slot, top, top, bot, bot, h, x + sx * (w / 2 - inset), y, z + sz * (d / 2 - inset), { rz: sx * splay, rx: -sz * splay });
    }
  }
}

// ---------------------------------------------------------------------------
// Upholstered seating (sofas, loveseats, armchairs, recliners, daybeds)

export interface SofaOpts {
  seats: number;
  arms?: 'track' | 'rolled' | 'slope' | 'none';
  back?: 'cushion' | 'tight' | 'none';
  legs?: 'taper' | 'block' | 'metal' | 'skirt';
  pillows?: number;
  armW?: number;
  backT?: number;
  seatTop?: number;
  armTop?: number;
  /** Back cushions split into stacked rolls (recliners). */
  backRolls?: number;
  /** 'wood' = an exposed slatted wood frame (outdoor). */
  frame?: 'upholstered' | 'wood';
}

export interface SofaDims {
  legH: number;
  seatTop: number;
  armTop: number;
  aw: number;
  bt: number;
  cT: number;
  bc: number;
}

export function sofaDims(W: number, D: number, H: number, so: SofaOpts): SofaDims {
  const legH = so.legs === 'skirt' ? 0 : clamp(H * 0.12, 2.5, 7);
  const seatTop = so.seatTop ?? clamp(H * 0.53, Math.min(14, H * 0.6), 21);
  const armTop = Math.min(H, so.armTop ?? clamp(H * 0.74, seatTop + 3, H));
  const aw = so.arms === 'none' ? 0 : Math.min(W * 0.3, so.armW ?? clamp(so.seats <= 1 ? W * 0.17 : W * 0.085, 4.5, 10));
  const bt = so.back === 'none' ? 0 : Math.min(D * 0.35, so.backT ?? clamp(D * 0.2, 4.5, 9));
  const cT = clamp(H * 0.15, 3.5, 6);
  const bc = so.back === 'cushion' ? clamp(D * 0.17, 4, 7) : so.back === 'tight' ? 3 : 0;
  return { legH, seatTop, armTop, aw, bt, cT, bc };
}

/** A straight sofa / chair filling the model's W x D x H. Slots: fabric, legs, pillows (+ frame for wood frames). */
export function sofa3d(m: Model, so: SofaOpts): void {
  const { W, D, H } = m;
  const k = sofaDims(W, D, H, so);
  const fab = 'fabric';
  const wood = so.frame === 'wood';
  const y0 = k.legH;
  // Legs
  if (k.legH > 0 && !wood) {
    const xs = [-W / 2 + 2.5, W / 2 - 2.5];
    if (W > 70) xs.push(0);
    for (const x of xs)
      for (const z of [-D / 2 + 2.5, D / 2 - 2.5]) {
        if (so.legs === 'metal') m.cyl('legs', 0.45, 0.45, k.legH + 0.5, x, 0, z, 8);
        else if (so.legs === 'block') m.box('legs', 2.2, k.legH + 0.5, 2.2, x, 0, z);
        else m.taper('legs', 1.7, 1.7, 1.1, 1.1, k.legH + 0.5, x, 0, z);
      }
  }
  if (wood) {
    // Exposed frame: corner posts to the arm rails, arm rails, side slats, seat rails.
    const post = 2.2;
    for (const sx of [-1, 1]) {
      const x = sx * (W / 2 - post / 2);
      m.box('frame', post, k.armTop - 1.2, post, x, 0, D / 2 - post / 2);
      m.box('frame', post, H, post, x, 0, -D / 2 + post / 2);
      m.box('frame', post + 1.2, 1.2, D, sx * (W / 2 - (post + 1.2) / 2), k.armTop - 1.2, 0);
      const slats = Math.max(3, Math.round(D / 5));
      for (let i = 1; i < slats; i++) {
        const z = -D / 2 + post + ((D - 2 * post) * i) / slats;
        m.box('frame', 1, k.armTop - 1.2 - 6, 1.6, x, 6, z);
      }
      m.box('frame', 1.4, 2.5, D - post, x, 4.5, 0);
    }
    m.box('frame', W - 2 * post, 3, 1.5, 0, 4, D / 2 - 0.75);
    m.box('frame', W - 2 * post, 3, 1.5, 0, 4, -D / 2 + 0.75);
    m.box('frame', W - 2 * post, H - 6, 1.4, 0, 6, -D / 2 + 0.7);
  }
  const aw = k.aw;
  const inner = W - 2 * aw;
  // Base deck under the cushions
  if (!wood) m.rbox(fab, inner + 1, Math.max(1, k.seatTop - k.cT - y0 + 0.4), D - k.bt + 0.5, 0, y0, k.bt / 2 - 0.25, 1.2);
  else m.box('frame', inner, 1.5, D - k.bt, 0, k.seatTop - k.cT - 1.5, k.bt / 2);
  // Arms
  if (aw > 0 && !wood) {
    for (const sx of [-1, 1]) {
      if (so.arms === 'rolled') {
        const rr = Math.min(aw * 0.55, (k.armTop - y0) / 2);
        m.rbox(fab, aw * 0.85, k.armTop - y0 - rr, D - 0.5, sx * (W / 2 - aw * 0.425 - 0.1), y0, 0.25, 1.2);
        m.rod(fab, [sx * (W / 2 - rr), k.armTop - rr, -D / 2 + k.bt * 0.6], [sx * (W / 2 - rr), k.armTop - rr, D / 2 - 0.4], rr, 14);
        m.cyl(fab, rr * 0.92, rr * 0.92, 0.6, sx * (W / 2 - rr), k.armTop - rr - 0.3, D / 2 - 0.6, 14, { rx: Math.PI / 2 });
      } else {
        const r = so.arms === 'slope' ? Math.min(aw * 0.45, 4) : Math.min(2, aw * 0.35);
        m.rbox(fab, aw, k.armTop - y0, D, sx * (W / 2 - aw / 2), y0, 0, r, { puff: so.arms === 'slope' ? 0.4 : 0 });
      }
    }
  }
  // Back
  if (k.bt > 0 && !wood) m.rbox(fab, W, H - y0, k.bt, 0, y0, -D / 2 + k.bt / 2, Math.min(2.5, k.bt * 0.4));
  // Seat cushions
  const n = Math.max(1, Math.round(so.seats));
  const cw = inner / n;
  const zBack = -D / 2 + k.bt;
  const seatD = D / 2 - 0.3 - zBack;
  for (let i = 0; i < n; i++) {
    const cx = -inner / 2 + cw * (i + 0.5);
    m.rbox(fab, cw - 0.35, k.cT + 0.4, seatD, cx, k.seatTop - k.cT, zBack + seatD / 2, 1.8, { puff: 0.7 });
  }
  // Back cushions
  if (so.back === 'cushion' || so.back === 'tight') {
    const top = H - (so.back === 'tight' ? 1.5 : 1.2);
    const bh = top - (k.seatTop - 0.4);
    const rolls = Math.max(1, so.backRolls ?? 1);
    const tilt = so.back === 'tight' ? 0.08 : 0.16;
    const pieces = so.back === 'tight' ? 1 : n;
    const pw = inner / pieces;
    for (let i = 0; i < pieces; i++) {
      const cx = -inner / 2 + pw * (i + 0.5);
      const rh = bh / rolls;
      for (let j = 0; j < rolls; j++) {
        m.rbox(fab, pw - 0.35, rh + (rolls > 1 ? 0.3 : 0), k.bc, cx, k.seatTop - 0.4 + j * rh, zBack + k.bc / 2 - 0.4 - j * 0.6, rolls > 1 ? 2.4 : 2, {
          puff: so.back === 'tight' ? 0.5 : 1,
          rx: -tilt,
        });
      }
    }
  }
  // Throw pillows against the arms
  const pillows = so.pillows ?? 0;
  if (pillows > 0 && inner > 30) {
    const ps = clamp(H * 0.5, 13, 19);
    const sides = pillows >= 2 ? [-1, 1] : [-1];
    for (const sx of sides) {
      const x = sx * (inner / 2 - ps / 2 - 0.8);
      pillow(m, ps, x, k.seatTop - 0.8, zBack + k.bc + 3, -0.3, -sx * 0.25);
    }
  }
}

/** A soft square throw pillow (size s) standing at (x, y, z), leaning back by `lean`, turned by `turn`. */
export function pillow(m: Model, s: number, x: number, y: number, z: number, lean: number, turn: number, slot = 'pillows'): void {
  m.rbox(slot, s, s, 4, x, y, z, 1.9, { puff: 1.5, rx: lean, ry: turn, seg: 3 });
}

/** Plan symbol for a straight sofa / chair (matches sofa3d). */
export function sofaSymbol(p: Pen, W: number, D: number, H: number, so: SofaOpts): void {
  const k = sofaDims(W, D, H, so);
  const r = so.arms === 'rolled' || so.arms === 'slope' ? Math.min(k.aw / 2, 4) : 1.2;
  p.rrect(-W / 2, -D / 2, W / 2, D / 2, 1.5, OUT);
  const inner = W - 2 * k.aw;
  if (k.bt > 0) p.rrect(-W / 2, -D / 2, W / 2, -D / 2 + k.bt, 1.5, { fill: FILL, stroke: LINE.detail });
  if (k.aw > 0)
    for (const sx of [-1, 1]) {
      const x0 = sx < 0 ? -W / 2 : W / 2 - k.aw;
      p.rrect4(x0, -D / 2 + (k.bt > 0 ? 0 : 0), x0 + k.aw, D / 2, sx < 0 ? [1.5, 1, 1, r] : [1, 1.5, r, 1], OUT);
    }
  const zBack = -D / 2 + k.bt;
  const n = Math.max(1, Math.round(so.seats));
  if (k.bc > 0) {
    const pieces = so.back === 'tight' ? 1 : n;
    const pw = inner / pieces;
    for (let i = 0; i < pieces; i++) {
      const x0 = -inner / 2 + pw * i;
      p.rrect(x0 + 0.3, zBack, x0 + pw - 0.3, zBack + k.bc, 1.2, { fill: SOFT_FILL, stroke: LINE.detail });
    }
  }
  const cw = inner / n;
  const y0 = zBack + k.bc;
  for (let i = 0; i < n; i++) {
    const x0 = -inner / 2 + cw * i;
    p.rrect(x0 + 0.35, y0 + 0.2, x0 + cw - 0.35, D / 2 - 0.6, 1.8, NOFILL_DETAIL);
  }
}

// ---------------------------------------------------------------------------
// Chairs

export type ChairStyle = 'wood' | 'upholstered' | 'outdoor' | 'metal';

/**
 * A side chair w x d x h facing +Z with its bottom centre at the current
 * origin. Slots: `frame` and `seat`.
 */
export function chair3d(m: Model, w: number, d: number, h: number, seatH: number, style: ChairStyle, frame = 'frame', seat = 'seat'): void {
  const ls = style === 'metal' ? 0.9 : 1.5;
  const seatT = style === 'upholstered' ? 2.6 : 1.4;
  const fz = d / 2 - ls / 2 - 0.8;
  const bzBot = -d / 2 + ls / 2 + 1.2;
  const bzTop = -d / 2 + ls / 2;
  const xL = w / 2 - ls / 2 - 0.4;
  const seatBot = seatH - seatT;
  const postZ = (y: number): number => bzBot + (bzTop - bzBot) * (y / h);
  for (const sx of [-1, 1]) {
    const x = sx * xL;
    if (style === 'metal') {
      m.rod(frame, [x, 0, fz], [x, seatBot, fz - 0.4], 0.4, 8);
      m.rod(frame, [x, 0, bzBot], [x, h - 0.5, bzTop], 0.4, 8);
    } else {
      m.taper(frame, ls, ls, ls * 0.75, ls * 0.75, seatBot, x, 0, fz);
      m.beam(frame, [x, 0, bzBot], [x, h, bzTop], ls, ls);
    }
  }
  // Aprons / stretchers
  const ap = style === 'metal' ? 0.6 : 2.4;
  const at = style === 'metal' ? 0.6 : 0.8;
  m.box(frame, 2 * xL, ap, at, 0, seatBot - ap, fz - ls / 2 + at / 2);
  m.box(frame, 2 * xL, ap, at, 0, seatBot - ap, postZ(seatBot) + ls / 2 - at / 2 + 0.1);
  for (const sx of [-1, 1]) m.box(frame, at, ap, fz - postZ(seatBot), sx * (xL - ls / 2 + at / 2), seatBot - ap, (fz + postZ(seatBot)) / 2);
  if (style === 'outdoor' || style === 'wood') {
    const sy = seatBot * 0.35;
    for (const sx of [-1, 1]) m.box(frame, 0.8, 0.8, fz - bzBot, sx * xL, sy, (fz + bzBot) / 2);
  }
  // Seat
  const sd = d - 1.2;
  if (style === 'outdoor') {
    const slats = 5;
    for (let i = 0; i < slats; i++) {
      const z = -d / 2 + 1.6 + ((sd - 1.6) * (i + 0.5)) / slats;
      m.box(frame, w - 0.3, seatT, (sd - 1.6) / slats - 0.5, 0, seatBot, z);
    }
    m.rbox(seat, w - 1.6, 2.2, sd - 3, 0, seatH - 0.2, 0.9, 1, { puff: 0.4 });
  } else if (style === 'upholstered') m.rbox(seat, w - 0.2, seatT, sd, 0, seatBot, 0.6, 1, { puff: 0.45 });
  else m.rbox(style === 'metal' ? frame : seat, w - 0.2, seatT, sd, 0, seatBot, 0.6, 0.4);
  // Back
  const tilt = Math.atan2(bzBot - bzTop, h);
  const railY = h - 4;
  if (style === 'upholstered') {
    const bh = h - seatH - 4;
    const y = seatH + 2;
    m.rbox(seat, 2 * xL - ls, bh, 1.8, 0, y, postZ(y + bh / 2) + 0.3, 0.8, { rx: -tilt, puff: 0.35 });
  } else {
    m.rbox(frame, 2 * xL, 3.2, 1, 0, railY, postZ(railY + 1.6), 0.3, { rx: -tilt });
    if (style === 'metal') {
      m.rbox(frame, 2 * xL, 1.2, 0.8, 0, seatH + 6, postZ(seatH + 6), 0.2, { rx: -tilt });
    } else {
      const slats = style === 'outdoor' ? 4 : 3;
      for (let i = 0; i < slats; i++) {
        const x = -xL + ls / 2 + ((2 * xL - ls) * (i + 0.5)) / slats;
        m.beam(frame, [x, seatH, postZ(seatH)], [x, railY, postZ(railY)], 1.2, 0.6);
      }
    }
  }
}

/** Plan symbol of a side chair w x d facing +y, centred at the current origin. */
export function chairSymbol(p: Pen, w: number, d: number, style: ChairStyle = 'wood'): void {
  p.rrect(-w / 2, -d / 2 + 1.4, w / 2, d / 2, 1.6, OUT);
  if (style === 'upholstered' || style === 'outdoor') p.rrect(-w / 2 + 1.2, -d / 2 + 2.6, w / 2 - 1.2, d / 2 - 1.2, 1.4, NOFILL_FINE);
  p.rrect(-w / 2 + 0.2, -d / 2, w / 2 - 0.2, -d / 2 + 2, 0.8, OUT);
}

// ---------------------------------------------------------------------------
// Tables

export interface TableOpts {
  w: number;
  d: number;
  h: number;
  x?: number;
  z?: number;
  topT?: number;
  style?: 'taper' | 'square' | 'trestle' | 'metal' | 'hairpin';
  apron?: boolean;
  shelf?: boolean;
  top?: string;
  legs?: string;
  inset?: number;
}

/** A rectangular table: top, apron and legs. Slots `top` and `legs` (defaults 'top' / 'legs'). */
export function rectTable3d(m: Model, t: TableOpts): void {
  const x = t.x ?? 0;
  const z = t.z ?? 0;
  const top = t.top ?? 'top';
  const legs = t.legs ?? 'legs';
  const topT = t.topT ?? clamp(t.h * 0.05, 0.75, 1.75);
  const inset = t.inset ?? clamp(Math.min(t.w, t.d) * 0.06, 1.5, 4);
  const legH = t.h - topT;
  m.rbox(top, t.w, topT, t.d, x, t.h - topT, z, Math.min(0.5, topT / 2));
  const style = t.style ?? 'taper';
  if (style === 'trestle') {
    for (const sx of [-1, 1]) {
      const lx = x + sx * (t.w / 2 - inset - 4);
      m.box(legs, 3, 2.5, t.d - 6, lx, 0, z);
      m.box(legs, 3, legH - 5, 3.5, lx, 2.5, z);
      m.box(legs, 3, 2.5, t.d - 8, lx, legH - 2.5, z);
    }
    m.box(legs, t.w - 2 * inset - 8, 3, 1.5, x, legH * 0.35, z);
    return;
  }
  if (style === 'metal' || style === 'hairpin') {
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) {
        const lx = x + sx * (t.w / 2 - inset);
        const lz = z + sz * (t.d / 2 - inset);
        if (style === 'hairpin') {
          m.rod(legs, [lx, legH, lz - sz * 2.5], [lx, 0, lz], 0.25, 6);
          m.rod(legs, [lx, legH, lz + sz * 0.5], [lx, 0, lz], 0.25, 6);
        } else m.box(legs, 1.2, legH, 1.2, lx, 0, lz);
      }
    if (style === 'metal') {
      m.box(legs, t.w - 2 * inset, 1.2, 1.2, x, legH - 1.2, z - (t.d / 2 - inset));
      m.box(legs, t.w - 2 * inset, 1.2, 1.2, x, legH - 1.2, z + (t.d / 2 - inset));
      for (const sx of [-1, 1]) m.box(legs, 1.2, 1.2, t.d - 2 * inset, x + sx * (t.w / 2 - inset), legH - 1.2, z);
    }
  } else {
    const lt = style === 'square' ? 2.25 : clamp(Math.min(t.w, t.d) * 0.06, 1.5, 2.6);
    const lb = style === 'square' ? 2.25 : lt * 0.6;
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) m.taper(legs, lt, lt, lb, lb, legH, x + sx * (t.w / 2 - inset), 0, z + sz * (t.d / 2 - inset));
    if (t.apron !== false) {
      const ah = clamp(legH * 0.13, 2, 4);
      m.box(legs, t.w - 2 * inset, ah, 0.9, x, legH - ah, z - (t.d / 2 - inset));
      m.box(legs, t.w - 2 * inset, ah, 0.9, x, legH - ah, z + (t.d / 2 - inset));
      for (const sx of [-1, 1]) m.box(legs, 0.9, ah, t.d - 2 * inset, x + sx * (t.w / 2 - inset), legH - ah, z);
    }
  }
  if (t.shelf) m.box(top, t.w - 2 * inset, 0.75, t.d - 2 * inset, x, legH * 0.22, z);
}

/** A round table top on a pedestal (or three/four legs). Slots `top` and `legs`. */
export function roundTable3d(m: Model, r: number, h: number, base: 'pedestal' | 'tripod' | 'legs4' = 'pedestal', x = 0, z = 0, top = 'top', legs = 'legs'): void {
  const topT = clamp(h * 0.05, 0.75, 1.5);
  m.cyl(top, r, r - 0.15, topT, x, h - topT, z, 48);
  const legH = h - topT;
  if (base === 'pedestal') {
    m.lathe(
      legs,
      [
        [0, 0],
        [r * 0.42, 0],
        [r * 0.42, 0.8],
        [r * 0.2, 2.2],
        [r * 0.11, legH * 0.28],
        [r * 0.085, legH * 0.62],
        [r * 0.12, legH - 2],
        [r * 0.3, legH - 0.6],
        [r * 0.3, legH],
        [0, legH],
      ],
      x,
      0,
      z,
      28,
    );
  } else {
    const n = base === 'tripod' ? 3 : 4;
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 + Math.PI / 4;
      const fx = Math.cos(a) * r * 0.72;
      const fz = Math.sin(a) * r * 0.72;
      m.rod(legs, [x + fx * 0.45, legH, z + fz * 0.45], [x + fx, 0, z + fz], 0.8, 8, 0.55);
    }
    m.cyl(legs, r * 0.5, r * 0.5, 1.2, x, legH - 1.2, z, 24);
  }
}

// ---------------------------------------------------------------------------
// Case goods: dressers, nightstands, chests, buffets, media consoles, cabinets

export type FrontKind = 'drawer' | 'door' | 'glass' | 'open';

export interface CaseRow {
  /** Relative height weight. */
  h: number;
  cols?: number;
  kind: FrontKind;
  /** Per-column kinds (overrides `kind`), e.g. door / open / door. */
  kinds?: FrontKind[];
}

export interface CaseOpts {
  w: number;
  d: number;
  h: number;
  x?: number;
  y?: number;
  z?: number;
  /** Rows from the top down. */
  rows: CaseRow[];
  base?: 'legs' | 'plinth' | 'none' | 'feet';
  baseH?: number;
  topT?: number;
  overhang?: number;
  pull?: 'bar' | 'knob' | 'none';
  /** Shaker-style raised frames on doors and drawer fronts. */
  shaker?: boolean;
  /** Margin between fronts (and around them): the carcass shows as a frame. */
  reveal?: number;
  slots?: { body?: string; front?: string; top?: string; pulls?: string; legs?: string; glass?: string };
  /** Contents for open / glass rows (dishes, books...). */
  fill?(row: number, box: { x0: number; x1: number; y0: number; y1: number; z0: number; z1: number }, col: number): void;
  splay?: number;
}

export function pullDepth(c: Pick<CaseOpts, 'pull'>): number {
  return c.pull === 'none' ? 0 : c.pull === 'knob' ? 1.1 : 1.25;
}

/** Build a case piece. The footprint (including pulls) is w x d centred on (x, z). */
export function case3d(m: Model, c: CaseOpts): void {
  const S = { body: 'body', front: 'body', top: 'body', pulls: 'pulls', legs: 'body', glass: 'glass', ...c.slots };
  const cx = c.x ?? 0;
  const cz = c.z ?? 0;
  const y = c.y ?? 0;
  const pullP = pullDepth(c);
  const ov = c.overhang ?? 0;
  const z0 = cz - c.d / 2;
  // Pulls reach the footprint's front; an overhanging top may reach it instead.
  const frontFace = cz + c.d / 2 - Math.max(pullP, ov);
  const zf = frontFace + ov;
  const frontT = 0.75;
  const topT = c.topT ?? 1;
  const baseH = c.base === 'none' ? 0 : c.baseH ?? 4;
  const cw = c.w - 2 * ov;
  const carcFront = frontFace - frontT;
  const yb = y + baseH;
  const yt = y + c.h - topT;
  // Top
  if (topT > 0) m.rbox(S.top, c.w, topT, zf - z0, cx, yt, (z0 + zf) / 2, Math.min(0.3, topT / 2));
  // Base
  if (c.base === 'legs') legs4(m, S.legs, cw, carcFront - z0, baseH + 0.2, 2, 1.7, 1.1, y, cx, (z0 + carcFront) / 2, c.splay ?? 0);
  else if (c.base === 'plinth') m.box(S.body, cw - 1.5, baseH + 0.2, carcFront - z0 - 2, cx, y, z0 + (carcFront - z0 - 2) / 2);
  else if (c.base === 'feet')
    for (const sx of [-1, 1]) for (const sz of [z0 + 2, carcFront - 1.5]) m.cyl(S.legs, 1.3, 1.0, baseH + 0.2, cx + sx * (cw / 2 - 1.6), y, sz, 12);
  // Rows
  const rv = c.reveal ?? 0.35;
  const total = c.rows.reduce((s, r) => s + r.h, 0) || 1;
  const avail = yt - yb - rv * (c.rows.length + 1);
  const panel = 0.75;
  let top = yt - rv;
  // Carcass sides, back and bottom are shared by every row.
  m.box(S.body, panel, yt - yb, carcFront - z0, cx - cw / 2 + panel / 2, yb, (z0 + carcFront) / 2);
  m.box(S.body, panel, yt - yb, carcFront - z0, cx + cw / 2 - panel / 2, yb, (z0 + carcFront) / 2);
  m.box(S.body, cw, 0.5, carcFront - z0, cx, yb, (z0 + carcFront) / 2);
  m.box(S.body, cw - 2 * panel, yt - yb, 0.5, cx, yb, z0 + 0.25);
  c.rows.forEach((row, ri) => {
    const rh = (avail * row.h) / total;
    const y1 = top;
    const y0 = top - rh;
    top = y0 - rv;
    // Divider below the row (the carcass frame between fronts)
    m.box(S.body, cw - 2 * panel, rv + 0.01, carcFront - z0, cx, y0 - rv, (z0 + carcFront) / 2);
    m.box(S.body, cw - 2 * panel, rv + 0.01, carcFront - z0, cx, y1, (z0 + carcFront) / 2);
    const cols = Math.max(1, row.cols ?? 1);
    const cellW = (cw - rv * (cols + 1)) / cols;
    for (let i = 0; i < cols; i++) {
      const kind = row.kinds?.[i] ?? row.kind;
      const solid = kind === 'drawer' || kind === 'door';
      const x0 = cx - cw / 2 + rv + i * (cellW + rv);
      const xc = x0 + cellW / 2;
      if (i > 0) m.box(S.body, rv + 0.02, rh, carcFront - z0, x0 - rv / 2, y0, (z0 + carcFront) / 2);
      if (solid) m.box(S.body, cellW, rh, carcFront - z0 - 0.6, xc, y0, (z0 + 0.5 + carcFront) / 2);
      else c.fill?.(ri, { x0, x1: x0 + cellW, y0, y1, z0: z0 + 0.5, z1: carcFront }, i);
      if (kind === 'open') continue;
      const zc = frontFace - frontT / 2;
      if (kind === 'glass') {
        const st = Math.min(2, cellW * 0.15);
        m.box(S.front, cellW, st, frontT, xc, y0, zc);
        m.box(S.front, cellW, st, frontT, xc, y1 - st, zc);
        m.box(S.front, st, rh - 2 * st, frontT, x0 + st / 2, y0 + st, zc);
        m.box(S.front, st, rh - 2 * st, frontT, x0 + cellW - st / 2, y0 + st, zc);
        m.box(S.glass, cellW - 2 * st, rh - 2 * st, 0.2, xc, y0 + st, zc);
      } else {
        m.rbox(S.front, cellW, rh, frontT, xc, y0, zc, 0.15, { seg: 1 });
        if (c.shaker && cellW > 6 && rh > 5) {
          const st = clamp(Math.min(cellW, rh) * 0.16, 1.2, 2.6);
          const zz = frontFace + 0.1;
          m.box(S.front, cellW, st, 0.2, xc, y0, zz);
          m.box(S.front, cellW, st, 0.2, xc, y1 - st, zz);
          m.box(S.front, st, rh - 2 * st, 0.2, x0 + st / 2, y0 + st, zz);
          m.box(S.front, st, rh - 2 * st, 0.2, x0 + cellW - st / 2, y0 + st, zz);
        }
      }
      if (c.pull === 'none' || pullP <= 0) continue;
      const pz = frontFace + (c.shaker ? 0.2 : 0);
      if (kind === 'drawer') {
        const yc = y0 + rh / 2;
        const xs = cellW > 34 ? [xc - cellW / 4, xc + cellW / 4] : [xc];
        for (const px of xs) pull(m, S.pulls, c.pull ?? 'bar', px, yc, pz, pullP - (c.shaker ? 0.2 : 0), clamp(cellW * 0.28, 3, 7), 'h');
      } else {
        // Door pulls sit on the edge nearest the middle of the piece.
        const edge = xc < cx + 0.5 ? 1 : -1;
        const px = edge > 0 ? x0 + cellW - 1.6 : x0 + 1.6;
        const len = clamp(rh * 0.18, 3.5, 9);
        const yc = rh > 40 ? y0 + rh * 0.5 : y1 - 2 - len / 2;
        pull(m, S.pulls, c.pull ?? 'bar', px, yc, pz, pullP - (c.shaker ? 0.2 : 0), len, 'v');
      }
    }
  });
}

/** A bar pull (horizontal or vertical) or a knob on a front at z = face, projecting `proj`. */
export function pull(m: Model, slot: string, kind: 'bar' | 'knob', x: number, y: number, face: number, proj: number, len: number, dir: 'h' | 'v'): void {
  if (kind === 'knob') {
    m.cyl(slot, 0.22, 0.3, proj - 0.5, x, y - (proj - 0.5) / 2, face + (proj - 0.5) / 2, 8, { rx: Math.PI / 2 });
    m.sphere(slot, 0.55, x, y, face + proj - 0.55, [1, 1, 0.9], 10);
    return;
  }
  const r = 0.24;
  const zb = face + proj - r;
  const a: [number, number, number] = dir === 'h' ? [x - len / 2, y, zb] : [x, y - len / 2, zb];
  const b: [number, number, number] = dir === 'h' ? [x + len / 2, y, zb] : [x, y + len / 2, zb];
  m.rod(slot, a, b, r, 8);
  for (const e of [a, b]) {
    const inset: [number, number, number] = dir === 'h' ? [e[0] + (e === a ? 0.4 : -0.4), e[1], e[2]] : [e[0], e[1] + (e === a ? 0.4 : -0.4), e[2]];
    m.rod(slot, [inset[0], inset[1], face], inset, 0.18, 6);
  }
}

/** Plan symbol for a case piece: its top, a front reveal line and the pulls. */
export function caseSymbol(p: Pen, W: number, D: number, c: Pick<CaseOpts, 'pull' | 'rows' | 'overhang'>, x = 0, y = 0): void {
  const pullP = pullDepth(c);
  const ov = c.overhang ?? 0;
  const face = y + D / 2 - Math.max(pullP, ov);
  const front = face + ov;
  p.rect(x - W / 2, y - D / 2, x + W / 2, front, OUT);
  if (ov > 0.2) p.rect(x - W / 2 + ov, y - D / 2, x + W / 2 - ov, face, { stroke: LINE.hidden });
  else p.line(x - W / 2 + 0.8, front - 1.2, x + W / 2 - 0.8, front - 1.2, LINE.fine);
  if (pullP <= 0) return;
  const row = c.rows[0];
  const cols = Math.max(1, row?.cols ?? 1);
  const cw = W - 2 * ov;
  const cellW = cw / cols;
  for (let i = 0; i < cols; i++) {
    const xc = x - cw / 2 + cellW * (i + 0.5);
    const kind = row?.kinds?.[i] ?? row?.kind ?? 'drawer';
    if (kind === 'drawer') {
      const xs = cellW > 34 ? [xc - cellW / 4, xc + cellW / 4] : [xc];
      const len = clamp(cellW * 0.28, 3, 7);
      for (const px of xs) p.rect(px - len / 2, face, px + len / 2, face + pullP, { fill: FILL, stroke: LINE.detail });
    } else if (kind === 'door' || kind === 'glass') {
      const edge = xc < x + 0.5 ? 1 : -1;
      const px = edge > 0 ? xc + cellW / 2 - 1.6 : xc - cellW / 2 + 1.6;
      p.rect(px - 0.4, face, px + 0.4, face + pullP, { fill: FILL, stroke: LINE.detail });
    }
  }
}

// ---------------------------------------------------------------------------
// Books and shelves

/** A row of books standing on a shelf between x0 and x1 at height y, backs at zBack. */
export function books(m: Model, x0: number, x1: number, y: number, zBack: number, maxD: number, maxH: number, seed: number, fill = 0.8): void {
  const rnd = rng(seed);
  const slots = ['books', 'books2', 'books3'];
  let x = x0 + 0.4 + rnd() * 2;
  const end = x0 + (x1 - x0) * fill;
  while (x < end) {
    if (rnd() < 0.07 && x + 6 < end) {
      // A short stack lying flat.
      let sy = y;
      const sw = 6 + rnd() * 3;
      for (let k = 0; k < 3; k++) {
        const t = 0.8 + rnd() * 0.6;
        m.box(slots[Math.floor(rnd() * 3)], sw - k * 0.6, t, Math.min(maxD, 6 + rnd() * 2), x + sw / 2, sy, zBack + Math.min(maxD, 7) / 2);
        sy += t;
      }
      x += sw + 1;
      continue;
    }
    const bw = 0.7 + rnd() * 1.3;
    const bh = maxH * (0.68 + rnd() * 0.3);
    const bd = Math.min(maxD, maxD * (0.72 + rnd() * 0.28));
    m.box(slots[Math.floor(rnd() * 3)], bw, bh, bd, x + bw / 2, y, zBack + bd / 2);
    x += bw + 0.04;
  }
}
