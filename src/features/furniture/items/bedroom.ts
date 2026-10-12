// Furniture/Bedroom: beds (twin..cal-king, bunk, crib, daybed), nightstand,
// dresser, chest, wardrobe, vanity, bench.

import type { App } from '../../../core/app';
import type { PlacedObject } from '../../../core/model';
import type { Field } from '../../../core/registry';
import { defineItem, propOf, setProp, type Sym } from '../define';
import { clamp, type Model } from '../mesh';
import { case3d, caseSymbol, legs4, type CaseOpts } from '../parts';
import { FILL, LINE, SOFT_FILL } from '../pen';

const CAT = 'Furniture/Bedroom';
const OUT = { fill: FILL, stroke: LINE.outline };

// ---------------------------------------------------------------------------
// Beds

type Headboard = 'upholstered' | 'panel' | 'slat';

interface BedDims {
  hbT: number;
  legH: number;
  railTop: number;
  mattTop: number;
  mT: number;
  /** Duvet head end (z) and front (z). */
  duvetZ0: number;
  duvetZ1: number;
  pillows: { x: number; w: number }[];
  pd: number;
  shams: boolean;
  throwBlanket: boolean;
}

function bedDims(W: number, D: number, H: number): BedDims {
  const hbT = clamp(D * 0.04, 2, 3.5);
  const legH = clamp(H * 0.09, 3, 6);
  const railTop = clamp(H * 0.25, 9, 14);
  const mT = clamp(H * 0.22, 7, 12);
  const mattTop = railTop + mT - 1.5;
  const duvetZ1 = D / 2 - 0.4;
  const duvetZ0 = duvetZ1 - (D - hbT - 2) * 0.7;
  const n = W < 48 ? 1 : 2;
  const pw = Math.min((W - 4) / n - 1.5, 30);
  const pillows = Array.from({ length: n }, (_, i) => ({ x: -((n - 1) / 2) * (pw + 1.5) + i * (pw + 1.5), w: pw }));
  return { hbT, legH, railTop, mattTop, mT, duvetZ0, duvetZ1, pillows, pd: clamp(D * 0.24, 12, 20), shams: W >= 58 && H > mattTop + 26, throwBlanket: W >= 50 };
}

function bed3d(m: Model, style: Headboard): void {
  const { W, D, H } = m;
  const k = bedDims(W, D, H);
  // Frame: legs and a platform rail box
  const xs = [-W / 2 + 2.5, W / 2 - 2.5];
  if (W > 54) xs.push(0);
  for (const x of xs) for (const z of [-D / 2 + k.hbT + 2.5, D / 2 - 2.5]) m.taper('frame', 2, 2, 1.4, 1.4, k.legH + 0.3, x, 0, z);
  m.rbox('frame', W - 0.5, k.railTop - k.legH, D - k.hbT - 0.3, 0, k.legH, k.hbT / 2 + 0.15, 0.8);
  // Headboard
  const hbZ = -D / 2 + k.hbT / 2;
  if (style === 'upholstered') {
    for (const sx of [-1, 1]) m.box('frame', 2, k.legH + 1, k.hbT - 0.6, sx * (W / 2 - 1.5), 0, hbZ);
    m.rbox('headboard', W, H - k.legH, k.hbT, 0, k.legH, hbZ, Math.min(1.5, k.hbT / 2), { puff: 0.5 });
  } else if (style === 'panel') {
    for (const sx of [-1, 1]) m.rbox('headboard', 2.5, H, k.hbT, sx * (W / 2 - 1.25), 0, hbZ, 0.3);
    m.box('headboard', W - 5, H - k.railTop - 6, k.hbT * 0.5, 0, k.railTop, hbZ);
    m.rbox('headboard', W, 2.2, k.hbT, 0, H - 2.2, hbZ, 0.4);
  } else {
    for (const sx of [-1, 1]) m.box('headboard', 2.5, H, k.hbT, sx * (W / 2 - 1.25), 0, hbZ);
    m.box('headboard', W - 5, 3, k.hbT * 0.7, 0, H - 4, hbZ);
    m.box('headboard', W - 5, 2.5, k.hbT * 0.7, 0, k.railTop, hbZ);
    const n = Math.max(3, Math.round((W - 5) / 6));
    for (let i = 0; i < n; i++) m.box('headboard', 2.4, H - 4 - k.railTop - 2.5, k.hbT * 0.5, -W / 2 + 2.5 + ((W - 5) * (i + 0.5)) / n, k.railTop + 2.5, hbZ);
  }
  // Mattress
  const mz0 = -D / 2 + k.hbT + 0.5;
  const mz1 = D / 2 - 1.5;
  m.rbox('mattress', W - 2, k.mT, mz1 - mz0, 0, k.railTop - 1.5, (mz0 + mz1) / 2, 2.5, { puff: 0.3 });
  // Duvet draped over the foot two-thirds, the turned-down sheet at its head end
  const drape = Math.min(9, k.mT + 1);
  m.rbox('bedding', W - 0.8, drape + 2.2, k.duvetZ1 - k.duvetZ0, 0, k.mattTop - drape, (k.duvetZ0 + k.duvetZ1) / 2, 2.2, { puff: 0.9 });
  m.rbox('sheets', W - 0.6, 2.4, Math.min(8, (k.duvetZ1 - k.duvetZ0) * 0.2), 0, k.mattTop + 0.4, k.duvetZ0 + 2.5, 1.1, { puff: 0.2 });
  // Pillows (and euro shams on wide beds)
  const pz = -D / 2 + k.hbT + 1.2 + k.pd / 2;
  if (k.shams)
    for (const p of k.pillows) {
      const sw = Math.min(p.w, 26);
      m.rbox('pillows', sw, Math.min(24, H - k.mattTop - 3), 5.5, p.x, k.mattTop - 1.2, -D / 2 + k.hbT + 3.4, 2.2, { puff: 1.5, rx: -0.2 });
    }
  for (const p of k.pillows) m.rbox('pillows', p.w, 5.5, k.pd, p.x, k.mattTop - 0.5, pz + (k.shams ? 3 : 0), 2.6, { puff: 1.6, rx: -0.3 });
  // Throw across the foot
  if (k.throwBlanket) m.rbox('throw', W - 0.3, Math.min(8, k.mT) + 0.8, 14, 0, k.mattTop + 2.8 - Math.min(8, k.mT), D / 2 - 11, 1.6, { puff: 0.3 });
}

function bedSymbol(s: Sym, style: Headboard): void {
  const { W, D, H } = s;
  const k = bedDims(W, D, H);
  s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
  s.rect(-W / 2, -D / 2, W / 2, -D / 2 + k.hbT, { fill: SOFT_FILL, stroke: LINE.outline });
  if (style !== 'upholstered') for (const sx of [-1, 1]) s.rect(sx < 0 ? -W / 2 : W / 2 - 2.5, -D / 2, sx < 0 ? -W / 2 + 2.5 : W / 2, -D / 2 + k.hbT, { stroke: LINE.detail });
  s.rrect(-W / 2 + 1, -D / 2 + k.hbT + 0.5, W / 2 - 1, D / 2 - 1.5, 2.5, { stroke: LINE.fine });
  const py = -D / 2 + k.hbT + 1.2;
  for (const p of k.pillows) s.rrect(p.x - p.w / 2, py + (k.shams ? 2 : 0), p.x + p.w / 2, py + (k.shams ? 2 : 0) + k.pd * 0.9, 3, OUT);
  // Duvet with the classic turned-down corner
  const x0 = -W / 2 + 0.4;
  const x1 = W / 2 - 0.4;
  const yf = k.duvetZ0;
  const yb = k.duvetZ1;
  const c = clamp(W * 0.28, 6, 15);
  s.poly(
    [
      [x0, yf],
      [x1 - c, yf],
      [x1, yf + c],
      [x1, yb],
      [x0, yb],
    ],
    { fill: FILL, stroke: LINE.detail },
  );
  s.poly(
    [
      [x1 - c, yf],
      [x1, yf + c],
      [x1 - c, yf + c],
    ],
    { fill: SOFT_FILL, stroke: LINE.detail },
  );
  s.line(x0, yf + 3, x1 - c, yf + 3, LINE.fine);
  if (k.throwBlanket) {
    s.line(-W / 2, D / 2 - 18, W / 2, D / 2 - 18, LINE.fine);
    s.line(-W / 2, D / 2 - 4, W / 2, D / 2 - 4, LINE.fine);
  }
}

function headboardField(app: App, o: PlacedObject, def: Headboard): Field {
  return {
    kind: 'select',
    label: 'Headboard',
    value: propOf(o, 'headboard', def),
    options: [
      { value: 'upholstered', label: 'Upholstered' },
      { value: 'panel', label: 'Wood panel' },
      { value: 'slat', label: 'Wood slats' },
    ],
    set: (v) => setProp(app, o.id, 'headboard', v),
  };
}

const BED_SLOTS = { frame: 'wood-walnut', headboard: 'fabric-gray', mattress: 'fabric-white', bedding: 'fabric-linen', sheets: 'fabric-white', pillows: 'fabric-white', throw: 'fabric-charcoal' };

function bed(id: string, name: string, w: number, d: number, h: number, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: CAT,
    width: w,
    depth: d,
    height: h,
    slots: BED_SLOTS,
    defaultProps: { headboard: 'upholstered' },
    keywords: ['bed', 'mattress', 'bedroom', ...keywords],
    front: 'back',
    build: (m) => bed3d(m, m.prop('headboard', 'upholstered') as Headboard),
    draw: (s) => bedSymbol(s, s.prop('headboard', 'upholstered') as Headboard),
    props: (app, o) => [headboardField(app, o, 'upholstered')],
  });
}

bed('furn-bed-twin', 'Twin Bed (39" x 75")', 39, 75, 44, ['twin', 'single']);
bed('furn-bed-full', 'Full Bed (54" x 75")', 54, 75, 48, ['full', 'double']);
bed('furn-bed-queen', 'Queen Bed (60" x 80")', 60, 80, 50, ['queen']);
bed('furn-bed-king', 'King Bed (76" x 80")', 76, 80, 52, ['king', 'eastern king']);
bed('furn-bed-cal-king', 'California King Bed (72" x 84")', 72, 84, 52, ['california king', 'cal king']);

// ---------------------------------------------------------------------------
// Bunk bed (twin over twin), crib, daybed

defineItem({
  id: 'furn-bunk-bed',
  name: 'Bunk Bed (Twin over Twin)',
  category: CAT,
  width: 80,
  depth: 42,
  height: 66,
  slots: { frame: 'wood-white-oak', mattress: 'fabric-white', bedding: 'fabric-navy', pillows: 'fabric-white' },
  keywords: ['bunk', 'kids', 'children', 'twin', 'bed', 'ladder'],
  build: (m) => {
    const { W, D, H } = m;
    const p = 2.5;
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.box('frame', p, H, p, sx * (W / 2 - p / 2), 0, sz * (D / 2 - p / 2));
    const lowY = clamp(H * 0.12, 6, 10);
    const upY = clamp(H * 0.6, 34, 44);
    const mT = 6.5;
    for (const y of [lowY, upY]) {
      for (const sz of [-1, 1]) m.box('frame', W - 2 * p, 4.5, 1.5, 0, y, sz * (D / 2 - 0.75));
      for (const sx of [-1, 1]) m.box('frame', 1.5, 4.5, D - 2 * p, sx * (W / 2 - 1.25), y, 0);
      m.rbox('mattress', W - 2 * p - 0.5, mT, D - 3.5, 0, y + 2, 0, 2, { puff: 0.2 });
      const top = y + 2 + mT;
      m.rbox('bedding', W * 0.66, 3, D - 3, W / 2 - p - W * 0.33 - 0.3, top - 2, 0, 1.4, { puff: 0.5 });
      m.rbox('pillows', 15, 4.5, D * 0.52, -W / 2 + p + 9, top - 0.5, 0, 2, { puff: 1.3 });
    }
    // End panels
    for (const sx of [-1, 1]) {
      const x = sx * (W / 2 - p / 2);
      for (const y of [lowY + 14, upY + 14, H - 4]) m.box('frame', 1.5, 3.5, D - 2 * p, x, y, 0);
    }
    // Guard rails on the upper bunk (open at the ladder)
    const railY = Math.min(H - 4, upY + 2 + mT + 6);
    m.box('frame', W - 2 * p, 3.5, 1.5, 0, railY, -D / 2 + 0.75);
    const ladderX0 = W / 2 - p - 18;
    m.box('frame', ladderX0 + W / 2 - p, 3.5, 1.5, (-W / 2 + p + ladderX0) / 2, railY, D / 2 - 0.75);
    // Ladder on the front, near the right end
    const lz = D / 2 - 1;
    for (const x of [ladderX0, W / 2 - p - 2]) m.box('frame', 1.5, upY + 6, 1.8, x, 0, lz);
    for (let y = 10; y < upY + 4; y += 11) m.box('frame', W / 2 - p - 2 - ladderX0, 1.2, 1.2, (ladderX0 + W / 2 - p - 2) / 2, y, lz);
  },
  draw: (s) => {
    const { W, D } = s;
    const p = 2.5;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rrect(-W / 2 + p, -D / 2 + 1.5, W / 2 - p, D / 2 - 1.5, 2, { stroke: LINE.fine });
    s.rrect(-W / 2 + p + 1.5, -D * 0.26, -W / 2 + p + 16.5, D * 0.26, 2, OUT);
    s.line(W / 2 - p - W * 0.66, -D / 2 + 1.5, W / 2 - p - W * 0.66, D / 2 - 1.5, LINE.detail);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) s.rect(sx * (W / 2) - (sx > 0 ? p : 0), sz * (D / 2) - (sz > 0 ? p : 0), sx * (W / 2) - (sx > 0 ? p : 0) + p, sz * (D / 2) - (sz > 0 ? p : 0) + p, { fill: FILL, stroke: LINE.outline });
    const lx = W / 2 - p - 18;
    s.rect(lx - 0.75, D / 2 - 1.9, W / 2 - p - 1.25, D / 2 - 0.1, { fill: FILL, stroke: LINE.detail });
  },
});

defineItem({
  id: 'furn-crib',
  name: 'Crib',
  category: CAT,
  width: 54,
  depth: 30,
  height: 40,
  slots: { frame: 'cabinet-white', mattress: 'fabric-white', bedding: 'fabric-blue' },
  keywords: ['baby', 'nursery', 'cot', 'infant', 'bed'],
  build: (m) => {
    const { W, D, H } = m;
    const p = 2;
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.box('frame', p, H, p, sx * (W / 2 - p / 2), 0, sz * (D / 2 - p / 2));
    const lowRail = 8;
    for (const sz of [-1, 1]) {
      m.box('frame', W - 2 * p, 2.5, 1.4, 0, lowRail, sz * (D / 2 - 0.9));
      m.box('frame', W - 2 * p, 2, 1.6, 0, H - 4, sz * (D / 2 - 0.9));
    }
    for (const sx of [-1, 1]) {
      m.box('frame', 1.4, 2.5, D - 2 * p, sx * (W / 2 - 0.9), lowRail, 0);
      m.box('frame', 1.6, 4, D - 2 * p, sx * (W / 2 - 0.9), H - 6, 0);
    }
    const slat = (x: number, z: number, y0: number, y1: number): void => {
      m.box('frame', 1, y1 - y0, 1, x, y0, z);
    };
    const nx = Math.max(4, Math.floor((W - 2 * p) / 2.6));
    for (let i = 1; i < nx; i++) for (const sz of [-1, 1]) slat(-W / 2 + p + ((W - 2 * p) * i) / nx, sz * (D / 2 - 0.9), lowRail + 2.5, H - 4);
    const nz = Math.max(3, Math.floor((D - 2 * p) / 2.6));
    for (let i = 1; i < nz; i++) for (const sx of [-1, 1]) slat(sx * (W / 2 - 0.9), -D / 2 + p + ((D - 2 * p) * i) / nz, lowRail + 2.5, H - 6);
    m.box('frame', W - 3, 0.75, D - 3, 0, 14, 0);
    m.rbox('mattress', W - 4, 5.5, D - 4, 0, 14.75, 0, 1.5, { puff: 0.15 });
    m.rbox('bedding', (W - 4) * 0.45, 1.2, D - 5, W * 0.12, 20, 0, 0.5, { puff: 0.3 });
  },
  draw: (s) => {
    const { W, D } = s;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rect(-W / 2 + 1.8, -D / 2 + 1.8, W / 2 - 1.8, D / 2 - 1.8, { fill: FILL, stroke: LINE.detail });
    s.rrect(-W / 2 + 2.5, -D / 2 + 2.5, W / 2 - 2.5, D / 2 - 2.5, 1.5, { stroke: LINE.fine });
    const nx = Math.max(4, Math.floor((W - 4) / 2.6));
    for (let i = 1; i < nx; i++) {
      const x = -W / 2 + 2 + ((W - 4) * i) / nx;
      s.line(x, -D / 2, x, -D / 2 + 1.8, LINE.fine);
      s.line(x, D / 2, x, D / 2 - 1.8, LINE.fine);
    }
  },
});

defineItem({
  id: 'furn-daybed',
  name: 'Daybed',
  category: CAT,
  width: 80,
  depth: 41,
  height: 38,
  slots: { frame: 'wood-white-oak', mattress: 'fabric-white', pillows: 'fabric-gray' },
  keywords: ['day bed', 'guest bed', 'trundle', 'twin', 'sofa bed'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const p = 2.5;
    const armH = H * 0.8;
    m.box('frame', p, H, p, -W / 2 + p / 2, 0, -D / 2 + p / 2);
    m.box('frame', p, H, p, W / 2 - p / 2, 0, -D / 2 + p / 2);
    for (const sx of [-1, 1]) m.box('frame', p, armH, p, sx * (W / 2 - p / 2), 0, D / 2 - p / 2);
    const deck = 13;
    m.box('frame', W - 2 * p, 5, D - p, 0, deck - 5, p / 2);
    // Back: rails and spindles
    m.box('frame', W - 2 * p, 3, 1.5, 0, H - 4, -D / 2 + 1.25);
    m.box('frame', W - 2 * p, 2.5, 1.5, 0, deck + 8, -D / 2 + 1.25);
    const nb = Math.max(6, Math.round((W - 2 * p) / 6));
    for (let i = 0; i < nb; i++) m.box('frame', 1.3, H - 4 - deck - 10.5, 1, -W / 2 + p + ((W - 2 * p) * (i + 0.5)) / nb, deck + 10.5, -D / 2 + 1.25);
    // Arms: rails and spindles
    for (const sx of [-1, 1]) {
      const x = sx * (W / 2 - 1.25);
      m.box('frame', 1.5, 3, D - 2 * p, x, armH - 3, 0);
      const na = Math.max(3, Math.round((D - 2 * p) / 6));
      for (let i = 0; i < na; i++) m.box('frame', 1, armH - 3 - deck, 1.3, x, deck, -D / 2 + p + ((D - 2 * p) * (i + 0.5)) / na);
    }
    m.rbox('mattress', W - 2 * p - 0.5, 7, D - 3, 0, deck, 0.5, 2, { puff: 0.3 });
    const top = deck + 7;
    const n = 3;
    const pw = (W - 2 * p - 4) / n;
    for (let i = 0; i < n; i++) m.rbox('pillows', pw - 1, Math.min(18, H - top - 2), 5, -W / 2 + p + 2 + pw * (i + 0.5), top - 1, -D / 2 + 5.5, 2.2, { puff: 1.5, rx: -0.25 });
    for (const sx of [-1, 1]) m.rod('pillows', [sx * (W / 2 - p - 4), top + 3.6, -D / 2 + 9], [sx * (W / 2 - p - 4), top + 3.6, D / 2 - 3], 3.6, 14);
  },
  draw: (s) => {
    const { W, D } = s;
    const p = 2.5;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rect(-W / 2, -D / 2, W / 2, -D / 2 + 2, { fill: SOFT_FILL, stroke: LINE.detail });
    for (const sx of [-1, 1]) s.rect(sx < 0 ? -W / 2 : W / 2 - p, -D / 2, sx < 0 ? -W / 2 + p : W / 2, D / 2, { fill: SOFT_FILL, stroke: LINE.detail });
    s.rrect(-W / 2 + p + 0.3, -D / 2 + 2, W / 2 - p - 0.3, D / 2 - 1, 2, { stroke: LINE.fine });
    const pw = (W - 2 * p - 4) / 3;
    for (let i = 0; i < 3; i++) {
      const x = -W / 2 + p + 2 + pw * (i + 0.5);
      s.rrect(x - pw / 2 + 0.5, -D / 2 + 2.5, x + pw / 2 - 0.5, -D / 2 + 8.5, 2, OUT);
    }
    for (const sx of [-1, 1]) s.rrect(sx * (W / 2 - p - 4) - 3.6, -D / 2 + 9, sx * (W / 2 - p - 4) + 3.6, D / 2 - 3, 3.5, OUT);
  },
});

// ---------------------------------------------------------------------------
// Case pieces

function caseItem(id: string, name: string, w: number, d: number, h: number, slots: Record<string, string>, keywords: string[], opts: (w: number, d: number, h: number) => CaseOpts): void {
  defineItem({
    id,
    name,
    category: CAT,
    width: w,
    depth: d,
    height: h,
    slots,
    keywords,
    front: 'wall',
    build: (m) => case3d(m, opts(m.W, m.D, m.H)),
    draw: (s) => caseSymbol(s, s.W, s.D, opts(s.W, s.D, s.H)),
  });
}

caseItem('furn-nightstand', 'Nightstand', 24, 18, 26, { body: 'wood-walnut', pulls: 'metal-brass' }, ['night stand', 'bedside table', 'night table', 'drawers'], (w, d, h) => ({
  w,
  d,
  h,
  rows: [{ h: 1, kind: 'drawer' }, { h: 1, kind: 'drawer' }],
  base: 'legs',
  baseH: clamp(h * 0.25, 3, 8),
  overhang: 0.5,
  topT: 1,
  pull: 'bar',
  splay: 0.06,
}));

caseItem('furn-dresser', 'Dresser', 60, 20, 34, { body: 'wood-walnut', pulls: 'metal-brass' }, ['bureau', 'chest of drawers', 'double dresser', 'drawers'], (w, d, h) => ({
  w,
  d,
  h,
  rows: [
    { h: 1, cols: 2, kind: 'drawer' },
    { h: 1, cols: 2, kind: 'drawer' },
    { h: 1, cols: 2, kind: 'drawer' },
  ],
  base: 'legs',
  baseH: clamp(h * 0.14, 3, 6),
  overhang: 0.5,
  topT: 1,
  pull: 'bar',
}));

caseItem('furn-chest', 'Chest of Drawers', 36, 20, 50, { body: 'wood-walnut', pulls: 'metal-brass' }, ['tallboy', 'highboy', 'chest', 'drawers'], (w, d, h) => ({
  w,
  d,
  h,
  rows: [{ h: 0.8, cols: 2, kind: 'drawer' }, { h: 1, kind: 'drawer' }, { h: 1, kind: 'drawer' }, { h: 1.1, kind: 'drawer' }, { h: 1.1, kind: 'drawer' }],
  base: 'plinth',
  baseH: 3.5,
  overhang: 0.5,
  topT: 1,
  pull: 'bar',
}));

caseItem('furn-wardrobe', 'Wardrobe', 42, 24, 76, { body: 'wood-white-oak', pulls: 'metal-black' }, ['armoire', 'closet', 'clothes cabinet'], (w, d, h) => ({
  w,
  d,
  h,
  rows: [
    { h: 5, cols: 2, kind: 'door' },
    { h: 1, cols: 1, kind: 'drawer' },
  ],
  base: 'plinth',
  baseH: 3.5,
  topT: 1.75,
  overhang: 0.75,
  pull: 'bar',
  shaker: true,
}));

// Vanity (dressing table) with a mirror on uprights at the back
function vanityCase(W: number, D: number): CaseOpts {
  return { w: W, d: D, h: 30, rows: [{ h: 1, cols: 3, kind: 'drawer' }], base: 'legs', baseH: 23, overhang: 0.5, topT: 1, pull: 'knob', splay: 0.04 };
}
defineItem({
  id: 'furn-vanity',
  name: 'Vanity with Mirror',
  category: CAT,
  width: 42,
  depth: 18,
  height: 60,
  slots: { body: 'cabinet-white', pulls: 'metal-brass', mirror: 'mirror' },
  keywords: ['dressing table', 'makeup', 'mirror', 'vanity desk'],
  // Things sit on the table top, under the mirror.
  surface: 30,
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const tableH = Math.min(30, H * 0.55);
    case3d(m, { ...vanityCase(W, D), h: tableH, baseH: tableH - 7 });
    const mw = W * 0.56;
    const mh = H - tableH - 3;
    const z = -D / 2 + 1;
    for (const sx of [-1, 1]) m.box('body', 1.3, H - tableH, 1.3, sx * (mw / 2 + 0.65), tableH, z);
    m.rbox('body', mw, mh, 1.2, 0, tableH + 2.5, z, 0.3, { seg: 1 });
    m.box('mirror', mw - 2, mh - 2, 0.1, 0, tableH + 3.5, z + 0.62);
  },
  draw: (s) => {
    caseSymbol(s, s.W, s.D, vanityCase(s.W, s.D));
    const mw = s.W * 0.56;
    s.rect(-mw / 2 - 1.3, -s.D / 2 + 0.35, mw / 2 + 1.3, -s.D / 2 + 1.65, { fill: SOFT_FILL, stroke: LINE.detail });
  },
});

defineItem({
  id: 'furn-bed-bench',
  name: 'Bench (Upholstered)',
  category: CAT,
  width: 48,
  depth: 16,
  height: 18,
  slots: { fabric: 'fabric-gray', legs: 'wood-walnut' },
  keywords: ['bench', 'end of bed', 'foot of bed', 'entry bench', 'seating'],
  build: (m) => {
    const { W, D, H } = m;
    const legH = H * 0.55;
    legs4(m, 'legs', W, D, legH + 0.5, 2, 1.6, 1.1, 0, 0, 0, 0.05);
    m.box('legs', W - 2, 2.2, D - 2, 0, legH - 1.7, 0);
    m.rbox('fabric', W, H - legH - 0.5, D, 0, legH, 0, 1.8, { puff: 0.4 });
  },
  draw: (s) => {
    s.rrect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, 1.8, OUT);
    s.rrect(-s.W / 2 + 1.2, -s.D / 2 + 1.2, s.W / 2 - 1.2, s.D / 2 - 1.2, 1.2, { stroke: LINE.fine });
  },
});
