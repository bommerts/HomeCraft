// Furniture/Living Room: sofas, chairs, tables, media, bookcase, piano, rugs.

import * as THREE from 'three';
import type { App } from '../../../core/app';
import type { PlacedObject } from '../../../core/model';
import type { Field } from '../../../core/registry';
import { defineItem, propOf, setProp, type Sym } from '../define';
import { clamp, type Model } from '../mesh';
import { books, case3d, caseSymbol, pillow, rectTable3d, roundTable3d, sofa3d, sofaDims, sofaSymbol, type CaseOpts, type SofaOpts } from '../parts';
import { FILL, LINE, SOFT_FILL } from '../pen';

const CAT = 'Furniture/Living Room';
const OUT = { fill: FILL, stroke: LINE.outline };

function seatsField(app: App, o: PlacedObject, def: number, max = 4): Field {
  return {
    kind: 'select',
    label: 'Seat cushions',
    value: String(propOf(o, 'seats', def)),
    options: Array.from({ length: max }, (_, i) => ({ value: String(i + 1), label: String(i + 1) })),
    set: (v) => setProp(app, o.id, 'seats', Number(v)),
  };
}

// ---------------------------------------------------------------------------
// Sofas and chairs

const SOFA: Omit<SofaOpts, 'seats'> = { arms: 'track', back: 'cushion', legs: 'taper', pillows: 2 };

defineItem({
  id: 'furn-sofa',
  name: 'Sofa',
  category: CAT,
  width: 84,
  depth: 36,
  height: 34,
  slots: { fabric: 'fabric-gray', legs: 'wood-walnut', pillows: 'fabric-mustard' },
  defaultProps: { seats: 3 },
  keywords: ['couch', 'settee', 'three seat', 'seating', 'living'],
  front: 'back',
  build: (m) => sofa3d(m, { ...SOFA, seats: m.prop('seats', 3) }),
  draw: (s) => sofaSymbol(s, s.W, s.D, s.H, { ...SOFA, seats: s.prop('seats', 3) }),
  props: (app, o) => [seatsField(app, o, 3)],
});

const LOVESEAT: Omit<SofaOpts, 'seats'> = { arms: 'rolled', back: 'cushion', legs: 'taper', pillows: 2 };
defineItem({
  id: 'furn-loveseat',
  name: 'Loveseat',
  category: CAT,
  width: 64,
  depth: 36,
  height: 34,
  slots: { fabric: 'fabric-linen', legs: 'wood-walnut', pillows: 'fabric-navy' },
  defaultProps: { seats: 2 },
  keywords: ['couch', 'settee', 'two seat', 'seating'],
  front: 'back',
  build: (m) => sofa3d(m, { ...LOVESEAT, seats: m.prop('seats', 2) }),
  draw: (s) => sofaSymbol(s, s.W, s.D, s.H, { ...LOVESEAT, seats: s.prop('seats', 2) }),
  props: (app, o) => [seatsField(app, o, 2, 3)],
});

const ARMCHAIR: SofaOpts = { seats: 1, arms: 'track', back: 'cushion', legs: 'taper', pillows: 0 };
defineItem({
  id: 'furn-armchair',
  name: 'Armchair',
  category: CAT,
  width: 36,
  depth: 36,
  height: 34,
  slots: { fabric: 'fabric-blue', legs: 'wood-walnut', pillows: 'fabric-white' },
  keywords: ['club chair', 'lounge chair', 'accent chair', 'seating'],
  front: 'back',
  build: (m) => sofa3d(m, ARMCHAIR),
  draw: (s) => sofaSymbol(s, s.W, s.D, s.H, ARMCHAIR),
});

const RECLINER: SofaOpts = { seats: 1, arms: 'slope', armW: 7.5, back: 'cushion', backRolls: 3, legs: 'skirt', seatTop: 19.5, armTop: 26 };
defineItem({
  id: 'furn-recliner',
  name: 'Recliner',
  category: CAT,
  width: 38,
  depth: 40,
  height: 40,
  slots: { fabric: 'leather-brown', legs: 'wood-walnut', pillows: 'leather-brown' },
  keywords: ['lazy boy', 'lounger', 'reclining chair', 'seating', 'leather'],
  front: 'back',
  build: (m) => sofa3d(m, RECLINER),
  draw: (s) => {
    sofaSymbol(s, s.W, s.D, s.H, RECLINER);
    // Footrest seam across the front.
    s.line(-s.W / 2 + 7.5, s.D / 2 - 3, s.W / 2 - 7.5, s.D / 2 - 3, LINE.fine);
  },
});

const WING: SofaOpts = { seats: 1, arms: 'rolled', armW: 5, back: 'tight', legs: 'taper', seatTop: 18, armTop: 25, backT: 5.5 };
defineItem({
  id: 'furn-wingback-chair',
  name: 'Wingback Chair',
  category: CAT,
  width: 32,
  depth: 34,
  height: 42,
  slots: { fabric: 'velvet-blue', legs: 'wood-walnut', pillows: 'velvet-blue' },
  keywords: ['accent chair', 'reading chair', 'wing chair', 'seating'],
  front: 'back',
  build: (m) => {
    sofa3d(m, WING);
    const k = sofaDims(m.W, m.D, m.H, WING);
    for (const sx of [-1, 1]) {
      const wd = clamp(m.D * 0.38, 8, 14);
      m.rbox('fabric', 3.5, m.H - k.armTop + 1, wd, sx * (m.W / 2 - 3.8), k.armTop - 4, -m.D / 2 + k.bt + wd / 2 - 1, 1.6, { ry: sx * 0.22 });
    }
  },
  draw: (s) => {
    sofaSymbol(s, s.W, s.D, s.H, WING);
    const k = sofaDims(s.W, s.D, s.H, WING);
    const wd = clamp(s.D * 0.38, 8, 14);
    for (const sx of [-1, 1]) {
      const x = sx * (s.W / 2 - 3.8);
      const z = -s.D / 2 + k.bt + wd / 2 - 1;
      s.at(x, z, -sx * 0.22, () => s.rrect(-1.75, -wd / 2, 1.75, wd / 2, 1.2, OUT));
    }
  },
});

// Chaise lounge: a long seat with a raked back at the rear.
function chaiseBack(D: number, H: number): { a: number; t: number; bh: number; y0: number; z0: number; seatTop: number; reach: number } {
  const seatTop = clamp(H * 0.53, 14, 19);
  const a = 0.6;
  const t = 7;
  const y0 = seatTop - 3;
  const bh = Math.max(4, (H - 0.6 - (t / 2) * Math.sin(a) - y0) / Math.cos(a));
  const z0 = -D / 2 + bh * Math.sin(a) + (t / 2) * Math.cos(a) + 0.3;
  return { a, t, bh, y0, z0, seatTop, reach: z0 + (t / 2) * Math.cos(a) + D / 2 };
}

defineItem({
  id: 'furn-chaise',
  name: 'Chaise Lounge',
  category: CAT,
  width: 30,
  depth: 66,
  height: 32,
  slots: { fabric: 'velvet-green', legs: 'wood-walnut', pillows: 'velvet-green' },
  keywords: ['chaise longue', 'fainting couch', 'lounge', 'seating'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const k = chaiseBack(D, H);
    const legH = 4;
    for (const z of [-D / 2 + 2.5, 0, D / 2 - 2.5]) for (const sx of [-1, 1]) m.taper('legs', 1.7, 1.7, 1.1, 1.1, legH + 0.3, sx * (W / 2 - 2.5), 0, z);
    const cT = 4.5;
    m.rbox('fabric', W, k.seatTop - cT - legH + 0.4, D, 0, legH, 0, 1.5);
    const seatZ0 = -D / 2 + k.reach - 1;
    m.rbox('fabric', W - 0.6, cT + 0.4, D / 2 - 0.3 - seatZ0, 0, k.seatTop - cT, (seatZ0 + D / 2 - 0.3) / 2, 2, { puff: 0.8 });
    m.rbox('fabric', W, 6, k.reach, 0, k.seatTop - cT - 0.5, -D / 2 + k.reach / 2, 1.5);
    const cy = k.y0 + (k.bh / 2) * Math.cos(k.a);
    const cz = k.z0 - (k.bh / 2) * Math.sin(k.a);
    m.rbox('fabric', W, k.bh, k.t, 0, cy - k.bh / 2, cz, 2.5, { rx: -k.a, puff: 0.6 });
    // Bolster resting on the back
    const along = 0.7 * k.bh;
    const by = k.y0 + along * Math.cos(k.a) + (k.t / 2 + 3) * Math.sin(k.a);
    const bz = k.z0 - along * Math.sin(k.a) + (k.t / 2 + 3) * Math.cos(k.a);
    m.rod('pillows', [-W / 2 + 1.5, by, bz], [W / 2 - 1.5, by, bz], 3, 16);
  },
  draw: (s) => {
    const k = chaiseBack(s.D, s.H);
    const yb = -s.D / 2 + k.reach;
    s.rrect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, 1.5, OUT);
    s.rrect(-s.W / 2, -s.D / 2, s.W / 2, yb, 1.5, { fill: SOFT_FILL, stroke: LINE.detail });
    s.line(-s.W / 2 + 1.5, yb - 3.5, s.W / 2 - 1.5, yb - 3.5, LINE.fine);
    s.rrect(-s.W / 2 + 0.4, yb, s.W / 2 - 0.4, s.D / 2 - 0.6, 2, { stroke: LINE.detail });
  },
});

defineItem({
  id: 'furn-ottoman',
  name: 'Ottoman',
  category: CAT,
  width: 30,
  depth: 24,
  height: 18,
  slots: { fabric: 'leather-cognac', legs: 'wood-walnut' },
  keywords: ['footstool', 'pouf', 'footrest', 'cocktail ottoman'],
  build: (m) => {
    const { W, D, H } = m;
    const legH = clamp(H * 0.2, 2.5, 5);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.taper('legs', 1.6, 1.6, 1.1, 1.1, legH + 0.5, sx * (W / 2 - 2.2), 0, sz * (D / 2 - 2.2));
    m.rbox('fabric', W, H - legH - 0.6, D, 0, legH, 0, 2.5, { puff: 0.5 });
    // Tufting buttons
    for (const fx of [-0.25, 0, 0.25]) for (const fz of [-0.2, 0.2]) m.sphere('fabric', 0.45, fx * W, H - 0.35, fz * D, [1, 0.6, 1], 8);
  },
  draw: (s) => {
    s.rrect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, 2.5, OUT);
    s.rrect(-s.W / 2 + 1.5, -s.D / 2 + 1.5, s.W / 2 - 1.5, s.D / 2 - 1.5, 1.5, { stroke: LINE.fine });
    for (const fx of [-0.25, 0, 0.25]) for (const fz of [-0.2, 0.2]) s.circle(fx * s.W, fz * s.D, 0.45, { stroke: LINE.fine });
  },
});

// ---------------------------------------------------------------------------
// Sectional (L): backs along the back and the right side, arms at the two open ends.

function sectionalDims(W: number, D: number, H: number): ReturnType<typeof sofaDims> & { sd: number } {
  const k = sofaDims(W, D, H, { seats: 3, arms: 'track', back: 'cushion', legs: 'taper' });
  return { ...k, aw: clamp(W * 0.06, 4.5, 8), sd: clamp(Math.min(W, D) * 0.42, 26, 40) };
}

defineItem({
  id: 'furn-sectional',
  name: 'Sectional Sofa (L)',
  category: CAT,
  width: 112,
  depth: 86,
  height: 34,
  slots: { fabric: 'fabric-beige', legs: 'wood-walnut', pillows: 'fabric-white' },
  keywords: ['couch', 'corner sofa', 'l-shaped', 'sectional', 'seating'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const k = sectionalDims(W, D, H);
    const { aw, bt, bc, sd, cT, seatTop } = k;
    const y0 = k.legH;
    const fab = 'fabric';
    const legs: [number, number][] = [
      [-W / 2 + 2.5, -D / 2 + 2.5],
      [-W / 2 + 2.5, -D / 2 + sd - 2.5],
      [W / 2 - 2.5, -D / 2 + 2.5],
      [W / 2 - 2.5, D / 2 - 2.5],
      [W / 2 - sd + 2.5, D / 2 - 2.5],
      [W / 2 - sd + 2.5, -D / 2 + sd - 2.5],
      [0, -D / 2 + 2.5],
    ];
    for (const [x, z] of legs) m.taper('legs', 1.7, 1.7, 1.1, 1.1, y0 + 0.5, x, 0, z);
    const deckH = seatTop - cT - y0 + 0.4;
    m.rbox(fab, W - aw, deckH, sd, aw / 2, y0, -D / 2 + sd / 2, 1.2);
    m.rbox(fab, sd, deckH, D - sd - aw + 1, W / 2 - sd / 2, y0, (-D / 2 + sd - 1 + D / 2 - aw) / 2, 1.2);
    // Arms and backs
    m.rbox(fab, aw, k.armTop - y0, sd, -W / 2 + aw / 2, y0, -D / 2 + sd / 2, 1.8);
    m.rbox(fab, sd, k.armTop - y0, aw, W / 2 - sd / 2, y0, D / 2 - aw / 2, 1.8);
    m.rbox(fab, W, H - y0, bt, 0, y0, -D / 2 + bt / 2, 2.5);
    m.rbox(fab, bt, H - y0, D - aw + 1, W / 2 - bt / 2, y0, (-D / 2 + D / 2 - aw + 1) / 2, 2.5);
    // Seat cushions: main run, corner, return
    const seat = (x0: number, x1: number, z0: number, z1: number): void => {
      m.rbox(fab, x1 - x0 - 0.35, cT + 0.4, z1 - z0 - 0.35, (x0 + x1) / 2, seatTop - cT, (z0 + z1) / 2, 1.8, { puff: 0.7 });
    };
    const mainX0 = -W / 2 + aw;
    const mainX1 = W / 2 - sd;
    const n1 = Math.max(1, Math.round((mainX1 - mainX0) / 26));
    for (let i = 0; i < n1; i++) seat(mainX0 + ((mainX1 - mainX0) * i) / n1, mainX0 + ((mainX1 - mainX0) * (i + 1)) / n1, -D / 2 + bt, -D / 2 + sd);
    seat(W / 2 - sd, W / 2 - bt, -D / 2 + bt, -D / 2 + sd);
    const retZ0 = -D / 2 + sd;
    const retZ1 = D / 2 - aw;
    const n2 = Math.max(1, Math.round((retZ1 - retZ0) / 26));
    for (let i = 0; i < n2; i++) seat(W / 2 - sd, W / 2 - bt, retZ0 + ((retZ1 - retZ0) * i) / n2, retZ0 + ((retZ1 - retZ0) * (i + 1)) / n2);
    // Back cushions
    const bh = H - 1.2 - (seatTop - 0.4);
    const mainBack = [mainX0, ...Array.from({ length: n1 }, (_, i) => mainX0 + ((mainX1 - mainX0) * (i + 1)) / n1), W / 2 - bt];
    for (let i = 0; i < mainBack.length - 1; i++) {
      const a = mainBack[i];
      const b = mainBack[i + 1];
      m.rbox(fab, b - a - 0.35, bh, bc, (a + b) / 2, seatTop - 0.4, -D / 2 + bt + bc / 2 - 0.4, 2, { puff: 1, rx: -0.16 });
    }
    const sideBack = [-D / 2 + bt + bc, ...Array.from({ length: n2 + 1 }, (_, i) => retZ0 + ((retZ1 - retZ0) * i) / n2)];
    for (let i = 0; i < sideBack.length - 1; i++) {
      const a = sideBack[i];
      const b = sideBack[i + 1];
      if (b - a < 4) continue;
      m.rbox(fab, bc, bh, b - a - 0.35, W / 2 - bt - bc / 2 + 0.4, seatTop - 0.4, (a + b) / 2, 2, { puff: 1, rz: -0.16 });
    }
    // Pillows at the open ends
    const ps = clamp(H * 0.5, 13, 19);
    pillow(m, ps, mainX0 + ps / 2 + 1, seatTop - 0.8, -D / 2 + bt + bc + 3, -0.3, 0.25);
    m.at(W / 2 - bt - bc - 3, 0, retZ1 - ps / 2 - 1, -Math.PI / 2, () => pillow(m, ps, 0, seatTop - 0.8, 0, -0.3, 0.25));
  },
  draw: (s) => {
    const { W, D } = s;
    const k = sectionalDims(W, D, s.H);
    const { aw, bt, bc, sd } = k;
    s.poly(
      [
        [-W / 2, -D / 2],
        [W / 2, -D / 2],
        [W / 2, D / 2],
        [W / 2 - sd, D / 2],
        [W / 2 - sd, -D / 2 + sd],
        [-W / 2, -D / 2 + sd],
      ],
      OUT,
    );
    s.rect(-W / 2, -D / 2, W / 2, -D / 2 + bt, { fill: FILL, stroke: LINE.detail });
    s.rect(W / 2 - bt, -D / 2, W / 2, D / 2, { fill: FILL, stroke: LINE.detail });
    s.rrect4(-W / 2, -D / 2, -W / 2 + aw, -D / 2 + sd, [1.5, 1, 1, 1.5], OUT);
    s.rrect4(W / 2 - sd, D / 2 - aw, W / 2, D / 2, [1, 1, 1.5, 1.5], OUT);
    const mainX0 = -W / 2 + aw;
    const mainX1 = W / 2 - sd;
    const n1 = Math.max(1, Math.round((mainX1 - mainX0) / 26));
    const retZ0 = -D / 2 + sd;
    const retZ1 = D / 2 - aw;
    const n2 = Math.max(1, Math.round((retZ1 - retZ0) / 26));
    s.rect(mainX0, -D / 2 + bt, W / 2 - bt, -D / 2 + bt + bc, { fill: SOFT_FILL, stroke: LINE.detail });
    s.rect(W / 2 - bt - bc, -D / 2 + bt, W / 2 - bt, retZ1, { fill: SOFT_FILL, stroke: LINE.detail });
    const cushion = (x0: number, x1: number, y0: number, y1: number): void => s.rrect(x0 + 0.35, y0 + 0.2, x1 - 0.35, y1 - 0.35, 1.8, { stroke: LINE.detail });
    for (let i = 0; i < n1; i++) cushion(mainX0 + ((mainX1 - mainX0) * i) / n1, mainX0 + ((mainX1 - mainX0) * (i + 1)) / n1, -D / 2 + bt + bc, -D / 2 + sd);
    cushion(W / 2 - sd, W / 2 - bt - bc, -D / 2 + bt + bc, -D / 2 + sd);
    for (let i = 0; i < n2; i++) cushion(W / 2 - sd, W / 2 - bt - bc, retZ0 + ((retZ1 - retZ0) * i) / n2, retZ0 + ((retZ1 - retZ0) * (i + 1)) / n2);
  },
});

// ---------------------------------------------------------------------------
// Tables

defineItem({
  id: 'furn-coffee-table',
  name: 'Coffee Table',
  category: CAT,
  width: 48,
  depth: 24,
  height: 18,
  slots: { top: 'wood-walnut', legs: 'wood-walnut' },
  keywords: ['cocktail table', 'table', 'rectangular'],
  build: (m) => rectTable3d(m, { w: m.W, d: m.D, h: m.H, style: 'taper', shelf: true, inset: 3 }),
  draw: (s) => {
    s.rrect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, 0.5, OUT);
    s.rrect(-s.W / 2 + 1, -s.D / 2 + 1, s.W / 2 - 1, s.D / 2 - 1, 0.3, { stroke: LINE.fine });
  },
});

defineItem({
  id: 'furn-coffee-table-round',
  name: 'Coffee Table (Round)',
  category: CAT,
  width: 36,
  depth: 36,
  height: 18,
  slots: { top: 'wood-white-oak', legs: 'metal-black' },
  keywords: ['cocktail table', 'table', 'circular', 'drum'],
  fit: true,
  build: (m) => {
    const r = Math.min(m.W, m.D) / 2;
    roundTable3d(m, r, m.H, 'legs4');
    m.cyl('top', r * 0.66, r * 0.66, 0.75, 0, m.H * 0.22, 0, 36);
  },
  draw: (s) => {
    s.ellipse(0, 0, s.W / 2, s.D / 2, OUT, 48);
    s.ellipse(0, 0, s.W / 2 - 1, s.D / 2 - 1, { stroke: LINE.fine }, 48);
  },
});

defineItem({
  id: 'furn-end-table',
  name: 'End Table',
  category: CAT,
  width: 22,
  depth: 22,
  height: 24,
  slots: { body: 'wood-walnut', pulls: 'metal-brass' },
  keywords: ['side table', 'lamp table', 'accent table'],
  build: (m) => case3d(m, END_TABLE(m.W, m.D, m.H)),
  draw: (s) => caseSymbol(s, s.W, s.D, END_TABLE(s.W, s.D, s.H)),
});
function END_TABLE(w: number, d: number, h: number): CaseOpts {
  return { w, d, h, rows: [{ h: 1, kind: 'drawer' }, { h: 1.8, kind: 'open' }], base: 'legs', baseH: clamp(h * 0.25, 3, 8), overhang: 0.75, topT: 1.25, pull: 'knob' };
}

defineItem({
  id: 'furn-console-table',
  name: 'Console Table',
  category: CAT,
  width: 54,
  depth: 16,
  height: 30,
  slots: { top: 'wood-oak', legs: 'metal-black' },
  keywords: ['sofa table', 'entry table', 'hall table'],
  build: (m) => rectTable3d(m, { w: m.W, d: m.D, h: m.H, style: 'metal', shelf: true, inset: 1.2, topT: 1.5 }),
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.line(-s.W / 2 + 0.8, s.D / 2 - 0.8, s.W / 2 - 0.8, s.D / 2 - 0.8, LINE.fine);
  },
});

function MEDIA(w: number, d: number, h: number): CaseOpts {
  return { w, d, h, rows: [{ h: 1, cols: 3, kind: 'door', kinds: ['door', 'open', 'door'] }], base: 'legs', baseH: clamp(h * 0.25, 3, 8), topT: 1, pull: 'bar', splay: 0.08 };
}
defineItem({
  id: 'furn-media-console',
  name: 'Media Console',
  category: CAT,
  width: 72,
  depth: 18,
  height: 24,
  slots: { body: 'wood-walnut', pulls: 'metal-brass', electronics: 'plastic-black' },
  keywords: ['tv stand', 'entertainment center', 'credenza', 'tv console'],
  build: (m) =>
    case3d(m, {
      ...MEDIA(m.W, m.D, m.H),
      fill: (_r, b) => {
        // A receiver on the bottom and a shelf above it.
        const w = Math.min(b.x1 - b.x0 - 2, 17);
        m.box('electronics', w, Math.min(4.5, (b.y1 - b.y0) * 0.35), Math.min(12, b.z1 - b.z0 - 1), (b.x0 + b.x1) / 2, b.y0, b.z0 + Math.min(12, b.z1 - b.z0 - 1) / 2 + 0.5);
        m.box('body', b.x1 - b.x0, 0.75, b.z1 - b.z0, (b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2 + 1, (b.z0 + b.z1) / 2);
      },
    }),
  draw: (s) => caseSymbol(s, s.W, s.D, MEDIA(s.W, s.D, s.H)),
});

// ---------------------------------------------------------------------------
// TV (wall-mounted)

defineItem({
  id: 'furn-tv-65',
  name: 'TV 65" (Wall-Mounted)',
  category: CAT,
  width: 57,
  depth: 3,
  height: 33,
  elevation: 36,
  mount: 'wall',
  slots: { body: 'plastic-black', screen: 'furn-tv-screen', mount: 'metal-black' },
  keywords: ['television', 'flat screen', 'tv', 'monitor', 'display', 'electronics'],
  front: 'wall',
  build: (m) => {
    const { W, D, H } = m;
    const t = Math.min(1, D * 0.35);
    m.box('mount', W * 0.32, H * 0.38, D - t - 0.6, 0, H * 0.3, -D / 2 + (D - t - 0.6) / 2);
    m.box('body', W * 0.62, H * 0.62, 0.8, 0, H * 0.19, D / 2 - t - 0.4);
    m.rbox('body', W, H, t, 0, 0, D / 2 - t / 2 - 0.02, 0.25, { seg: 1 });
    m.box('screen', W - 0.8, H - 1.1, 0.04, 0, 0.75, D / 2 - 0.02);
  },
  draw: (s) => {
    const { W, D } = s;
    const t = Math.min(1, D * 0.35);
    s.rect(-W * 0.16, -D / 2, W * 0.16, D / 2 - t - 0.6, { fill: FILL, stroke: LINE.fine });
    s.rect(-W * 0.31, D / 2 - t - 0.8, W * 0.31, D / 2 - t, { fill: FILL, stroke: LINE.detail });
    s.rect(-W / 2, D / 2 - t, W / 2, D / 2, { fill: '#e9e7e2', stroke: LINE.heavy });
  },
});

// ---------------------------------------------------------------------------
// Bookcase

export function bookcase3d(m: Model, shelves: number, withBooks: boolean, seed: number, slot = 'body'): void {
  const { W, D, H } = m;
  const t = 0.75;
  const kick = clamp(H * 0.045, 2, 4);
  m.box(slot, t, H, D, -W / 2 + t / 2, 0, 0);
  m.box(slot, t, H, D, W / 2 - t / 2, 0, 0);
  m.box(slot, W, t, D, 0, H - t, 0);
  m.box(slot, W - 2 * t, kick, t, 0, 0, D / 2 - t / 2 - 0.25);
  m.box(slot, W - 2 * t, t, D - 0.25, 0, kick, 0.125);
  m.box(slot, W - 2 * t, H - t - kick, 0.25, 0, kick, -D / 2 + 0.125);
  const n = Math.max(0, Math.round(shelves));
  const gap = (H - t - (kick + t)) / (n + 1);
  const levels = [kick + t];
  for (let i = 1; i <= n; i++) {
    const y = kick + t + i * gap - t;
    m.box(slot, W - 2 * t, t, D - 0.5, 0, y, 0.25);
    levels.push(y + t);
  }
  if (withBooks && W > 8 && D > 6) {
    levels.forEach((y, i) => {
      if (gap - t < 5) return;
      books(m, -W / 2 + t, W / 2 - t, y, -D / 2 + 0.3, D - 1.6, Math.min(gap - t - 0.8, 12), seed * 31 + i * 7, 0.55 + ((i * 37) % 30) / 100);
    });
  }
}

export function bookcaseSymbol(s: Sym): void {
  const { W, D } = s;
  s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
  s.rect(-W / 2 + 0.75, -D / 2 + 0.25, W / 2 - 0.75, D / 2, { stroke: LINE.fine });
}

function shelvesField(app: App, o: PlacedObject, def: number): Field[] {
  return [
    { kind: 'number', label: 'Shelves', value: propOf(o, 'shelves', def), min: 0, max: 12, step: 1, set: (v) => setProp(app, o.id, 'shelves', Math.round(clamp(v, 0, 12))) },
    { kind: 'checkbox', label: 'Show books', value: propOf(o, 'books', true), set: (v) => setProp(app, o.id, 'books', v) },
  ];
}

defineItem({
  id: 'furn-bookcase',
  name: 'Bookcase',
  category: CAT,
  width: 36,
  depth: 12,
  height: 72,
  slots: { body: 'wood-white-oak', books: 'fabric-navy', books2: 'fabric-red', books3: 'fabric-linen' },
  defaultProps: { shelves: 4, books: true },
  keywords: ['bookshelf', 'shelves', 'library', 'shelving'],
  front: 'wall',
  build: (m) => bookcase3d(m, m.prop('shelves', 4), m.prop('books', true), 3),
  draw: bookcaseSymbol,
  props: (app, o) => shelvesField(app, o, 4),
});
export { shelvesField };

// ---------------------------------------------------------------------------
// Upright piano

defineItem({
  id: 'furn-piano',
  name: 'Upright Piano',
  category: CAT,
  width: 58,
  depth: 24,
  height: 48,
  slots: { body: 'furn-piano-black', keys: 'plastic-white', sharps: 'plastic-black', pedals: 'metal-brass' },
  keywords: ['piano', 'music', 'keyboard', 'instrument'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const front = D / 2;
    const cabFront = -D / 2 + D * 0.62;
    const keyY = clamp(H * 0.57, 24, 30);
    m.rbox('body', W, H, cabFront + D / 2, 0, 0, (-D / 2 + cabFront) / 2, 0.3, { seg: 1 });
    m.box('body', W + 0, 1, cabFront + D / 2 + 1, 0, H - 1, (-D / 2 + cabFront + 1) / 2);
    for (const sx of [-1, 1]) {
      m.box('body', 2, keyY + 2.5 - 0, front - cabFront, sx * (W / 2 - 1), 0, (cabFront + front) / 2);
      m.box('body', 2.4, keyY - 2, 2.4, sx * (W / 2 - 3.5), 0, front - 1.4);
    }
    const kw = W - 4;
    m.box('body', kw, 2.4, front - cabFront - 0.5, 0, keyY - 2.4, (cabFront + front - 0.5) / 2);
    m.box('body', kw, 2.2, 0.9, 0, keyY - 1.8, front - 0.45);
    m.box('keys', kw - 0.2, 0.9, front - cabFront - 2.2, 0, keyY, (cabFront + front - 1.4) / 2 - 0.4);
    // 36 sharps over 52 naturals, starting at A0
    const whiteW = (kw - 0.2) / 52;
    let whites = 0;
    for (let k = 0; k < 88; k++) {
      const note = (k + 9) % 12;
      const black = [1, 3, 6, 8, 10].includes(note);
      if (!black) {
        whites += 1;
        continue;
      }
      const x = -(kw - 0.2) / 2 + whites * whiteW;
      m.box('sharps', whiteW * 0.55, 0.55, (front - cabFront - 2.2) * 0.6, x, keyY + 0.9, cabFront + (front - cabFront - 2.2) * 0.3);
    }
    m.box('body', kw, 5, 0.75, 0, keyY + 1.5, cabFront + 0.2, { rx: -0.12 });
    for (const px of [-3, 0, 3]) m.box('pedals', 1.2, 0.5, 3.5, px, 2.5, cabFront + 1.75);
  },
  draw: (s) => {
    const { W, D } = s;
    const cabFront = -D / 2 + D * 0.62;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, { fill: FILL, stroke: LINE.outline });
    s.line(-W / 2, cabFront, W / 2, cabFront, LINE.detail);
    const kw = W - 4;
    s.rect(-kw / 2, cabFront + 0.5, kw / 2, D / 2 - 1.2, { fill: FILL, stroke: LINE.detail });
    const whiteW = kw / 52;
    let whites = 0;
    for (let k = 0; k < 88; k++) {
      const note = (k + 9) % 12;
      if ([1, 3, 6, 8, 10].includes(note)) continue;
      whites += 1;
      if (note === 0 && whites > 1) s.line(-kw / 2 + (whites - 1) * whiteW, cabFront + 0.5, -kw / 2 + (whites - 1) * whiteW, D / 2 - 1.2, LINE.fine);
    }
    for (const sx of [-1, 1]) s.line(sx * (W / 2 - 2), cabFront, sx * (W / 2 - 2), D / 2, LINE.detail);
  },
});

// ---------------------------------------------------------------------------
// Rugs (flat; listed first in the plan so other furniture draws over them)

function rugUVs(g: THREE.BufferGeometry, w: number, d: number): THREE.BufferGeometry {
  const uv = g.getAttribute('uv') as THREE.BufferAttribute;
  for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * w, uv.getY(i) * d);
  return g;
}

const RUG_FILL = '#f5f0e6';

function rectRug(id: string, name: string, w: number, d: number, material: string, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: CAT,
    width: w,
    depth: d,
    height: 0.5,
    slots: { rug: material },
    keywords: ['rug', 'carpet', 'area rug', ...keywords],
    underlay: true,
    build: (m) => {
      const g = rugUVs(new THREE.BoxGeometry(m.W, m.H, m.D), w, d);
      g.translate(0, m.H / 2, 0);
      m.keepUVs('rug').geo('rug', g);
    },
    draw: (s) => {
      const { W, D } = s;
      s.rect(-W / 2, -D / 2, W / 2, D / 2, { fill: RUG_FILL, stroke: LINE.detail });
      const b = clamp(Math.min(W, D) * 0.06, 1.5, 6);
      s.rect(-W / 2 + b, -D / 2 + b, W / 2 - b, D / 2 - b, { stroke: LINE.fine });
      if (Math.min(W, D) > 40) s.rect(-W / 2 + b * 1.8, -D / 2 + b * 1.8, W / 2 - b * 1.8, D / 2 - b * 1.8, { stroke: LINE.fine });
      // Fringe at the short ends
      const alongX = W < D;
      const n = Math.max(4, Math.round((alongX ? W : D) / 3));
      for (let i = 0; i <= n; i++) {
        const t = -0.5 + i / n;
        if (alongX) {
          s.line(t * (W - 1), -D / 2, t * (W - 1), -D / 2 + 1, LINE.fine);
          s.line(t * (W - 1), D / 2, t * (W - 1), D / 2 - 1, LINE.fine);
        } else {
          s.line(-W / 2, t * (D - 1), -W / 2 + 1, t * (D - 1), LINE.fine);
          s.line(W / 2, t * (D - 1), W / 2 - 1, t * (D - 1), LINE.fine);
        }
      }
    },
  });
}

rectRug('furn-rug-8x10', "Area Rug 8' x 10'", 96, 120, 'furn-rug-bordered', ['8x10', 'rectangular']);
rectRug('furn-rug-5x8', "Area Rug 5' x 8'", 60, 96, 'furn-rug-modern', ['5x8', 'rectangular', 'striped']);
rectRug('furn-rug-runner', 'Rug Runner', 30, 96, 'furn-rug-runner', ['runner', 'hallway']);

defineItem({
  id: 'furn-rug-round',
  name: "Area Rug (Round 6')",
  category: CAT,
  width: 72,
  depth: 72,
  height: 0.5,
  slots: { rug: 'furn-rug-round' },
  keywords: ['rug', 'carpet', 'area rug', 'circular', 'round'],
  underlay: true,
  build: (m) => {
    const g = rugUVs(new THREE.CylinderGeometry(0.5, 0.5, m.H, 64, 1), 72, 72);
    g.scale(m.W, 1, m.D);
    g.translate(0, m.H / 2, 0);
    m.keepUVs('rug').geo('rug', g);
  },
  draw: (s) => {
    s.ellipse(0, 0, s.W / 2, s.D / 2, { fill: RUG_FILL, stroke: LINE.detail }, 64);
    s.ellipse(0, 0, s.W / 2 - 3, s.D / 2 - 3, { stroke: LINE.fine }, 64);
    s.ellipse(0, 0, s.W / 2 - 6, s.D / 2 - 6, { stroke: LINE.fine }, 64);
    s.ellipse(0, 0, s.W * 0.16, s.D * 0.16, { stroke: LINE.fine }, 32);
  },
});
