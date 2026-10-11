// Laundry appliances: front-load and top-load washers, dryers, a stacked
// washer/dryer pair and a laundry sink cabinet.

import type { PlacedObject } from '../../core/model';
import { drain, kitchenFaucet, knob, vHandle } from './common';
import { defineFixture } from './defs';
import { implicitRing, roundedRect, scaleRing, superF, type Parts } from './geom';
import { DETAIL, FINE, OUTLINE, fitText, type Pen } from './symbols';

const LAUNDRY_SLOTS = {
  body: 'plastic-white',
  panel: 'plastic-black',
  ring: 'metal-chrome',
  glass: 'glass-tinted',
  drum: 'metal-stainless',
  knobs: 'metal-chrome',
  display: 'fx-display',
  trim: 'plastic-black',
  lid: 'plastic-white',
};

/** Depth the round door stands out from the cabinet front. */
const DOOR_PROJ = 2.6;

function feet(m: Parts, W: number, D: number, zf: number, h: number): void {
  for (const x of [-W / 2 + 2, W / 2 - 2]) for (const z of [-D / 2 + 2, zf - 2]) m.cyl(0.8, h, x, 0, z, 'trim', 12);
}

/** A front-load washer or dryer occupying y0..y0+h. */
function frontLoader(m: Parts, o: PlacedObject, y0: number, h: number, kind: 'washer' | 'dryer'): void {
  const W = o.width;
  const D = o.depth;
  const zf = D / 2 - DOOR_PROJ;
  const foot = y0 === 0 ? 0.8 : 0;
  if (foot) feet(m, W, D, zf, foot);
  const depth = zf + D / 2;
  m.prismY(roundedRect(W, depth, 1.2, 4, 0, (zf - D / 2) / 2), y0 + foot, y0 + h, 'body', { bevel: 0.4 });
  // Control panel along the top front.
  const panel = Math.min(5.2, h * 0.14);
  const py = y0 + h - panel / 2 - 0.4;
  m.prismZ(roundedRect(W - 1.2, panel - 0.4, 0.4, 3, 0, py), zf, zf + 0.25, 'panel');
  const dialX = kind === 'washer' ? W / 2 - 6 : -W / 2 + 6;
  knob(m, dialX, py, zf + 0.25, 'knobs', Math.min(1.8, panel * 0.34), 1.0);
  m.span(-2.6, 2.6, py - 0.8, py + 0.8, zf + 0.25, zf + 0.35, 'display');
  for (let i = 0; i < 3; i++) m.cyl(0.35, 0.15, 4.5 + i * 1.5 - (kind === 'dryer' ? 9 : 0), py, zf + 0.25, 'knobs', 10, 0.35, { r: [Math.PI / 2, 0, 0] });
  if (kind === 'washer') {
    // Detergent drawer at the top left.
    m.prismZ(roundedRect(8, panel - 1.2, 0.3, 3, -W / 2 + 5.5, py), zf + 0.25, zf + 0.6, 'body');
    m.span(-W / 2 + 3, -W / 2 + 8, py - (panel - 1.2) / 2 + 0.3, py - (panel - 1.2) / 2 + 0.8, zf + 0.6, zf + 0.68, 'trim');
  } else {
    // Vent grille lines on the dryer panel.
    for (let i = 0; i < 4; i++) m.span(W / 2 - 9, W / 2 - 3, py - 1.4 + i * 0.9, py - 1.1 + i * 0.9, zf + 0.25, zf + 0.33, 'trim');
  }
  // Round door: bezel, chrome ring, domed glass, drum behind.
  const R = Math.min(W * 0.29, (h - panel) * 0.3, 8);
  const cy = y0 + foot + (h - panel - foot) * 0.5;
  m.rod([0, cy, zf - 0.01], [0, cy, zf + 0.8], R + 1.6, 'body', 40);
  m.torus(R, 1.15, [0, cy, zf + 0.8 + 0.9], 'ring', { axis: 'z', seg: 40, tube: 10 });
  m.sphere(R - 0.3, 0, cy, zf + 1.2, 'glass', 28, [1, 1, 0.22]);
  m.rod([0, cy, zf + 0.81], [0, cy, zf + 0.9], R - 0.4, 'drum', 32);
  m.cbox(R + 1.5, cy, zf + 1.6, 1.1, Math.min(5, R * 0.6), 1.2, 'ring');
}

function frontLoaderSymbol(p: Pen, label: string): void {
  const zf = p.d / 2 - DOOR_PROJ;
  p.rect(-p.w / 2, -p.d / 2, p.w / 2, zf, OUTLINE);
  const R = Math.min(p.w * 0.29 + 1.6, 9.5);
  p.rect(-R, zf, R, zf + 0.8, FINE);
  p.rect(-R + 1.5, zf + 0.8, R - 1.5, p.d / 2 - 0.1, DETAIL);
  p.line([-p.w / 2 + 0.6, zf - 0.25], [p.w / 2 - 0.6, zf - 0.25], FINE);
  p.text(0, -1, label, fitText(p.w, p.d, label.length, 7));
}

defineFixture({
  id: 'fx-washer-front-27',
  name: 'Washer, Front-Load 27"',
  category: 'Appliances/Laundry',
  width: 27,
  depth: 31,
  height: 38.5,
  slots: LAUNDRY_SLOTS,
  keywords: ['washer', 'washing machine', 'laundry', 'front load'],
  fx: { family: 'washer', variant: 'Front-load 27"', kind: 'Appliance', abbrev: 'W', frontSlot: 'ring', cost: 950, spec: 'Front-load, 4.5 cu ft' },
  draw: (p) => frontLoaderSymbol(p, 'W'),
  build: (m, o) => frontLoader(m, o, 0, o.height, 'washer'),
});

defineFixture({
  id: 'fx-dryer-front-27',
  name: 'Dryer, Front-Load 27"',
  category: 'Appliances/Laundry',
  width: 27,
  depth: 31,
  height: 38.5,
  slots: LAUNDRY_SLOTS,
  keywords: ['dryer', 'laundry', 'front load', 'vent'],
  fx: { family: 'dryer', variant: 'Front-load 27"', kind: 'Appliance', abbrev: 'D', frontSlot: 'ring', cost: 900, spec: 'Front-load, 7.4 cu ft, electric' },
  draw: (p) => frontLoaderSymbol(p, 'D'),
  build: (m, o) => frontLoader(m, o, 0, o.height, 'dryer'),
});

defineFixture({
  id: 'fx-washer-dryer-stacked-27',
  name: 'Washer/Dryer, Stacked 27"',
  category: 'Appliances/Laundry',
  width: 27,
  depth: 31,
  height: 77,
  slots: LAUNDRY_SLOTS,
  keywords: ['washer', 'dryer', 'stacked', 'laundry', 'stack'],
  fx: { family: 'washer-dryer', variant: 'Stacked pair 27"', kind: 'Appliance', abbrev: 'W/D', frontSlot: 'ring', cost: 1850, spec: 'Front-load washer with dryer stacked above' },
  draw: (p) => frontLoaderSymbol(p, 'W/D'),
  build: (m, o) => {
    frontLoader(m, o, 0, o.height / 2, 'washer');
    frontLoader(m, o, o.height / 2, o.height / 2, 'dryer');
  },
});

// ---------------------------------------------------------------------------
// Top-load washer and its matching console dryer

const DECK = 36;

function consoleUnit(m: Parts, o: PlacedObject, kind: 'washer' | 'dryer'): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const deck = Math.min(DECK, H - 4);
  const zf = D / 2 - (kind === 'dryer' ? 1.2 : 0);
  feet(m, W, D, zf, 0.8);
  m.prismY(roundedRect(W, zf + D / 2, 1.0, 4, 0, (zf - D / 2) / 2), 0.8, deck, 'body', { bevel: 0.4 });
  // Console with a sloped front, a dial and a display.
  const cd = Math.min(7, D * 0.25);
  const rise = H - deck;
  m.prismX(
    [
      [-D / 2, deck],
      [-D / 2 + cd, deck],
      [-D / 2 + cd - 2, H],
      [-D / 2, H],
    ],
    -W / 2 + 0.2,
    W / 2 - 0.2,
    'panel',
    { bevel: 0.2 },
  );
  const tilt = Math.atan2(2, rise);
  const ny = Math.sin(tilt);
  const nz = Math.cos(tilt);
  const face = (y: number): number => -D / 2 + cd - (2 * (y - deck)) / rise;
  const fy = deck + rise / 2;
  const dialX = kind === 'washer' ? W / 2 - 6 : -W / 2 + 6;
  m.rod([dialX, fy, face(fy) - 0.1], [dialX, fy + ny * 1.1, face(fy) + nz * 1.1], 1.7, 'knobs', 24);
  m.cbox(0, fy, face(fy) + 0.05, 5.5, 1.6, 0.12, 'display', { r: [-tilt, 0, 0] });
  if (kind === 'washer') {
    // Lid over the tub (with a glass window) and the hinge strip behind it.
    const lz0 = -D / 2 + cd + 0.8;
    const lz1 = zf - 1.2;
    m.prismY(roundedRect(W - 2.4, lz1 - lz0, 1.6, 4, 0, (lz0 + lz1) / 2), deck, deck + 0.7, 'lid', { bevel: 0.25 });
    m.prismY(roundedRect(W - 9, (lz1 - lz0) * 0.55, 3, 5, 0, (lz0 + lz1) / 2 + 0.6), deck + 0.7, deck + 0.8, 'glass');
  } else {
    // Front door with a recessed pull.
    const dh = Math.min(20, deck * 0.55);
    const dc = deck * 0.48;
    m.prismZ(roundedRect(W - 5, dh, 1.2, 4, 0, dc), zf, zf + 0.9, 'body', { bevel: 0.3 });
    m.span(-4, 4, dc + dh / 2 - 2.2, dc + dh / 2 - 1.2, zf + 0.9, zf + 1.05, 'trim');
  }
}

function consoleSymbol(p: Pen, kind: 'washer' | 'dryer'): void {
  const cd = Math.min(7, p.d * 0.25);
  const zf = p.d / 2 - (kind === 'dryer' ? 1.2 : 0);
  p.rect(-p.w / 2, -p.d / 2, p.w / 2, zf, OUTLINE);
  p.line([-p.w / 2, -p.d / 2 + cd], [p.w / 2, -p.d / 2 + cd], DETAIL);
  if (kind === 'washer') p.rrect(0, (-p.d / 2 + cd + 0.8 + zf - 1.2) / 2, p.w - 2.4, zf - 1.2 - (-p.d / 2 + cd + 0.8), 1.6, FINE);
  else p.rect(-p.w / 2 + 2.5, zf, p.w / 2 - 2.5, zf + 0.9, FINE);
  p.text(0, (-p.d / 2 + cd + zf) / 2, kind === 'washer' ? 'W' : 'D', fitText(p.w, p.d * 0.6, 1, 7));
}

defineFixture({
  id: 'fx-washer-top-27',
  name: 'Washer, Top-Load 27"',
  category: 'Appliances/Laundry',
  width: 27,
  depth: 28,
  height: 42,
  slots: LAUNDRY_SLOTS,
  keywords: ['washer', 'washing machine', 'laundry', 'top load'],
  fx: { family: 'washer', variant: 'Top-load 27"', kind: 'Appliance', abbrev: 'W', frontSlot: 'body', cost: 750, spec: 'Top-load, 4.8 cu ft' },
  draw: (p) => consoleSymbol(p, 'washer'),
  build: (m, o) => consoleUnit(m, o, 'washer'),
});

defineFixture({
  id: 'fx-dryer-console-27',
  name: 'Dryer, Console 27"',
  category: 'Appliances/Laundry',
  width: 27,
  depth: 29,
  height: 42,
  slots: LAUNDRY_SLOTS,
  keywords: ['dryer', 'laundry', 'console', 'top load pair'],
  fx: { family: 'dryer', variant: 'Console 27"', kind: 'Appliance', abbrev: 'D', frontSlot: 'trim', cost: 700, spec: 'Console dryer, 7.0 cu ft, electric' },
  draw: (p) => consoleSymbol(p, 'dryer'),
  build: (m, o) => consoleUnit(m, o, 'dryer'),
});

// ---------------------------------------------------------------------------
// Laundry sink cabinet

const SINK_TOP = 36;

defineFixture({
  id: 'fx-laundry-sink-25',
  name: 'Laundry Sink Cabinet 25"',
  category: 'Appliances/Laundry',
  width: 25,
  depth: 22,
  height: 47,
  slots: { cabinet: 'cabinet-white', handle: 'metal-brushed', top: 'metal-stainless', basin: 'metal-stainless', faucet: 'metal-chrome', drain: 'metal-chrome' },
  keywords: ['laundry sink', 'utility', 'tub', 'cabinet', 'sink'],
  fx: { family: 'laundry-sink', variant: 'Cabinet with stainless tub', kind: 'Plumbing', frontSlot: 'handle', cost: 650, spec: '25" cabinet, stainless tub, pull-down faucet' },
  draw: (p) => {
    p.rect(-p.w / 2, -p.d / 2, p.w / 2, p.d / 2, OUTLINE);
    const bz = 1.5;
    p.rrect(0, bz, p.w - 5, p.d - 9, 2.2, DETAIL);
    p.circle(0, bz + 2, 0.9, FINE);
    p.circle(0, -p.d / 2 + 1.8, 0.9, FINE);
    p.line([0, -p.d / 2 + 1.8], [0, -p.d / 2 + 9.5], FINE);
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const top = Math.min(SINK_TOP, o.height - 2);
    const kick = 4;
    const zf = D / 2 - 1.3;
    m.span(-W / 2, W / 2, kick, top - 1.2, -D / 2, zf - 0.75, 'cabinet');
    m.span(-W / 2 + 0.5, W / 2 - 0.5, 0, kick, -D / 2, zf - 3.5, 'cabinet');
    for (const [x0, x1, hx] of [
      [-W / 2 + 0.1, -0.1, -2],
      [0.1, W / 2 - 0.1, 2],
    ])
      {
        m.prismZ(roundedRect(x1 - x0, top - 1.2 - kick - 0.4, 0.2, 2, (x0 + x1) / 2, (top - 1.2 + kick) / 2), zf - 0.75, zf, 'cabinet', { bevel: 0.15 });
        vHandle(m, hx, top - 9, top - 4, zf, 'handle', 0.9, 0.25);
      }
    // Stainless top with an integral tub.
    const bz = 1.5;
    const a = W / 2 - 2.5;
    const b = D / 2 - 4.5;
    const n = 56;
    const outer = (y: number): ReturnType<typeof implicitRing> => implicitRing(superF(W / 2, D / 2, 12), 0, bz, y, n);
    const rim = implicitRing(superF(a, b, 5, 0, bz), 0, bz, top, n);
    m.loft([outer(top - 1.2), outer(top)], 'top', 'out');
    m.loft([outer(top), rim], 'top', 'up');
    const floorY = top - 11;
    const bottom = scaleRing(rim, 0.9, 0.86, floorY);
    m.loft([rim, scaleRing(rim, 0.97, 0.95, top - 6), bottom], 'basin', 'in');
    m.cap(bottom, 'basin', 'up');
    drain(m, 0, floorY, bz + 2, 1.6, 'drain');
    kitchenFaucet(m, [0, top, -D / 2 + 1.8], 'faucet', { reach: 7.5, height: Math.min(11, o.height - top - 0.5), sprayer: false });
  },
});
