// Decor: lamps (with warm interior lights), potted plants, wall art,
// mirrors, curtains, clock and tabletop accessories.

import * as THREE from 'three';
import type { App } from '../../../core/app';
import type { PlacedObject } from '../../../core/model';
import type { Field, LightSpec } from '../../../core/registry';
import { defineItem, propOf, setProp, type Sym } from '../define';
import { clamp, FOLDS, rng, shellProfile, type Model, type P2 } from '../mesh';
import { FILL, LINE, PLANT_FILL } from '../pen';

const OUT = { fill: FILL, stroke: LINE.outline };

/** Approximate sRGB colour of a black-body light source (Tanner Helland's fit). */
export function kelvinToHex(kelvin: number): string {
  const t = clamp(kelvin, 1000, 40000) / 100;
  const r = t <= 66 ? 255 : 329.698727446 * Math.pow(t - 60, -0.1332047592);
  const g = t <= 66 ? 99.4708025861 * Math.log(t) - 161.1195681661 : 288.1221695283 * Math.pow(t - 60, -0.0755148492);
  const b = t >= 66 ? 255 : t <= 19 ? 0 : 138.5177312231 * Math.log(t - 10) - 305.0447927307;
  const hex = (v: number): string => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0');
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

// ---------------------------------------------------------------------------
// Lamps

const LAMPS = 'Decor/Lamps';

function lampProps(app: App, o: PlacedObject): Field[] {
  return [
    { kind: 'number', label: 'Light output', value: propOf(o, 'lumens', 800), min: 50, max: 5000, step: 50, unit: 'lm', set: (v) => setProp(app, o.id, 'lumens', clamp(v, 50, 5000)) },
    { kind: 'number', label: 'Color temperature', value: propOf(o, 'kelvin', 2700), min: 1800, max: 6500, step: 100, unit: 'K', set: (v) => setProp(app, o.id, 'kelvin', clamp(v, 1800, 6500)) },
  ];
}

function lampLight(o: PlacedObject, y: number): LightSpec[] {
  return [{ type: 'point', position: [0, y, 0], color: kelvinToHex(propOf(o, 'kelvin', 2700)), lumens: propOf(o, 'lumens', 800) }];
}

/** A lamp shade (thin closed shell) from radius rb at y0 to rt at y1, with a bulb inside. */
function shade(m: Model, rb: number, rt: number, y0: number, y1: number): void {
  m.lathe(
    'shade',
    shellProfile(
      [
        [rb, y0],
        [rt, y1],
      ],
      0.15,
    ),
    0,
    0,
    0,
    36,
  );
  // Spider and bulb
  const by = y0 + (y1 - y0) * 0.45;
  m.sphere('bulb', 1.3, 0, by, 0, [1, 1.25, 1], 12);
  for (let i = 0; i < 3; i++) {
    const a = (i / 3) * Math.PI * 2;
    m.rod('metal', [0, y1 - 1.5, 0], [Math.cos(a) * (rt - 0.2), y1 - 0.3, Math.sin(a) * (rt - 0.2)], 0.08, 4);
  }
}

function lampSymbol(s: Sym, topRatio: number, baseR: number): void {
  const { W, D } = s;
  s.ellipse(0, 0, W / 2, D / 2, OUT, 40);
  s.ellipse(0, 0, (W / 2) * topRatio, (D / 2) * topRatio, { stroke: LINE.fine }, 40);
  s.ellipse(0, 0, Math.min(baseR, W / 2 - 1), Math.min(baseR, D / 2 - 1), { stroke: LINE.hidden }, 28);
  s.circle(0, 0, 0.6, { fill: FILL, stroke: LINE.detail });
  s.line(-1.6, 0, 1.6, 0, LINE.fine);
  s.line(0, -1.6, 0, 1.6, LINE.fine);
}

defineItem({
  id: 'furn-floor-lamp',
  name: 'Floor Lamp',
  category: LAMPS,
  width: 18,
  depth: 18,
  height: 64,
  slots: { shade: 'furn-lampshade', base: 'metal-brass', metal: 'metal-brass', bulb: 'light-bulb' },
  defaultProps: { lumens: 800, kelvin: 2700 },
  keywords: ['lamp', 'floor lamp', 'standing lamp', 'light', 'lighting'],
  fit: true,
  build: (m) => {
    const H = 64;
    m.lathe(
      'base',
      [
        [0, 0],
        [5.5, 0],
        [5.5, 0.6],
        [4.8, 1.2],
        [1.1, 1.7],
        [0, 1.7],
      ],
      0,
      0,
      0,
      28,
    );
    m.cyl('metal', 0.42, 0.42, H - 1.7 - 6, 0, 1.7, 0, 10);
    m.cyl('metal', 0.8, 0.8, 2.2, 0, H - 9.5, 0, 10);
    shade(m, 9, 7.6, H - 13, H);
  },
  draw: (s) => lampSymbol(s, 7.6 / 9, 5.5),
  props: lampProps,
  lights: (o) => lampLight(o, o.height * ((64 - 7.2) / 64)),
});

defineItem({
  id: 'furn-table-lamp',
  name: 'Table Lamp',
  category: LAMPS,
  width: 16,
  depth: 16,
  height: 26,
  elevation: 30,
  special: 'sits',
  slots: { shade: 'furn-lampshade', base: 'ceramic-white', metal: 'metal-brass', bulb: 'light-bulb' },
  defaultProps: { lumens: 800, kelvin: 2700 },
  keywords: ['lamp', 'table lamp', 'bedside lamp', 'desk lamp', 'light', 'lighting'],
  fit: true,
  build: (m) => {
    const H = 26;
    m.lathe(
      'base',
      [
        [0, 0],
        [3, 0],
        [3.2, 0.4],
        [2.8, 0.9],
        [4.2, 3.8],
        [4.6, 7],
        [3.8, 10.4],
        [1.6, 12.4],
        [1, 13.4],
        [0, 13.4],
      ],
      0,
      0,
      0,
      32,
    );
    m.cyl('metal', 0.45, 0.45, 3.6, 0, 13.4, 0, 10);
    m.cyl('metal', 0.75, 0.75, 1.8, 0, 16.4, 0, 10);
    shade(m, 8, 7, H - 10.5, H);
  },
  draw: (s) => lampSymbol(s, 7 / 8, 4.6),
  props: lampProps,
  lights: (o) => lampLight(o, o.height * ((26 - 5.6) / 26)),
});

// ---------------------------------------------------------------------------
// Potted plants

const PLANTS = 'Decor/Plants';

function pot(m: Model, r: number, h: number, slot = 'pot'): void {
  m.lathe(
    slot,
    [
      [0, 0],
      [r * 0.78, 0],
      [r * 0.8, 0.3],
      [r, h - 1.1],
      [r + 0.4, h - 0.7],
      [r + 0.4, h],
      [r - 0.4, h],
      [r - 0.5, h - 1.2],
      [0, h - 1.2],
    ],
    0,
    0,
    0,
    28,
  );
  m.cyl('soil', r - 0.5, r - 0.5, 0.2, 0, h - 1.3, 0, 24);
}

function plantSymbol(s: Sym, potR: number, lobes: number, seed: number): void {
  const { W, D } = s;
  const rnd = rng(seed);
  const pts: P2[] = [];
  const n = lobes * 6;
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    const lobe = 0.86 + 0.14 * Math.abs(Math.sin((a * lobes) / 2)) - rnd() * 0.04;
    pts.push([((Math.cos(a) * W) / 2) * lobe, ((Math.sin(a) * D) / 2) * lobe]);
  }
  s.poly(pts, { fill: PLANT_FILL, stroke: LINE.plant });
  for (let i = 0; i < lobes; i++) {
    const a = (i / lobes) * Math.PI * 2 + 0.3;
    s.line(0, 0, (Math.cos(a) * W) / 2.6, (Math.sin(a) * D) / 2.6, LINE.plant);
  }
  s.circle(0, 0, Math.min(potR, W / 2, D / 2), { stroke: LINE.hidden });
}

defineItem({
  id: 'furn-plant-ficus',
  name: 'Ficus Tree (Potted)',
  category: PLANTS,
  width: 30,
  depth: 30,
  height: 72,
  slots: { pot: 'ceramic-white', soil: 'dirt', trunk: 'bark-brown', foliage: 'foliage-green', foliage2: 'foliage-dark' },
  keywords: ['plant', 'tree', 'ficus', 'indoor plant', 'houseplant', 'potted'],
  fit: true,
  build: (m) => {
    const rnd = rng(42);
    pot(m, 8, 13);
    for (let i = 0; i < 3; i++) {
      const a = (i / 3) * Math.PI * 2;
      const mid: [number, number, number] = [Math.cos(a + 1.2) * 1.4, 28, Math.sin(a + 1.2) * 1.4];
      m.rod('trunk', [Math.cos(a) * 1.2, 11.5, Math.sin(a) * 1.2], mid, 0.55, 6, 0.6);
      m.rod('trunk', mid, [Math.cos(a + 2.4) * 0.8, 44, Math.sin(a + 2.4) * 0.8], 0.45, 6);
    }
    const cy = 54;
    for (let i = 0; i < 9; i++) {
      const a = rnd() * Math.PI * 2;
      m.rod('trunk', [0, 42 + rnd() * 6, 0], [Math.cos(a) * 8, 48 + rnd() * 10, Math.sin(a) * 8], 0.25, 5);
    }
    // Many small faceted leaf clusters in an ellipsoidal shell read as foliage.
    let placed = 0;
    for (let tries = 0; placed < 120 && tries < 1200; tries++) {
      const x = (rnd() * 2 - 1) * 12;
      const y = (rnd() * 2 - 1) * 15.5;
      const z = (rnd() * 2 - 1) * 12;
      const d = (x / 12) ** 2 + (y / 15.5) ** 2 + (z / 12) ** 2;
      if (d > 1 || d < 0.45) continue;
      m.blob(placed % 4 === 0 ? 'foliage2' : 'foliage', 1.8 + rnd() * 1.6, x, cy + y, z, [1.2, 0.55, 1], 0, { ry: rnd() * 6, rx: (rnd() - 0.5) * 1.2, rz: (rnd() - 0.5) * 1.2 });
      placed += 1;
    }
  },
  draw: (s) => plantSymbol(s, 8, 7, 3),
});

defineItem({
  id: 'furn-plant-fiddle-leaf',
  name: 'Fiddle-Leaf Fig (Potted)',
  category: PLANTS,
  width: 28,
  depth: 28,
  height: 66,
  slots: { pot: 'plastic-black', soil: 'dirt', trunk: 'bark-brown', foliage: 'foliage-dark' },
  keywords: ['plant', 'fiddle leaf', 'fig', 'indoor plant', 'houseplant', 'potted'],
  fit: true,
  build: (m) => {
    const H = 66;
    const rnd = rng(7);
    pot(m, 7.5, 12);
    m.rod('trunk', [0, 11, 0], [0.8, 34, 0.4], 0.6, 6, 0.65);
    m.rod('trunk', [0.8, 34, 0.4], [-0.4, H - 6, 0.2], 0.4, 6);
    const n = 28;
    for (let i = 0; i < n; i++) {
      const t = i / (n - 1);
      const y = 26 + t * (H - 31);
      const a = i * 2.4 + rnd() * 0.5;
      const reach = 4.5 + (1 - Math.abs(t - 0.45)) * 3.5;
      const x = Math.sin(a) * reach;
      const z = Math.cos(a) * reach;
      const size = 0.75 + (1 - t) * 0.35;
      m.rod('trunk', [x * 0.15, y - 1.5, z * 0.15], [x * 0.55, y, z * 0.55], 0.12, 4);
      m.sphere('foliage', 1, x, y + 1.2, z, [3.4 * size, 0.3, 5.4 * size], 8, { ry: a, rx: -0.55 - rnd() * 0.3 });
    }
  },
  draw: (s) => plantSymbol(s, 7.5, 9, 11),
});

defineItem({
  id: 'furn-plant-snake',
  name: 'Snake Plant (Potted)',
  category: PLANTS,
  width: 14,
  depth: 14,
  height: 30,
  slots: { pot: 'paint-charcoal', soil: 'dirt', foliage: 'foliage-green' },
  keywords: ['plant', 'sansevieria', 'snake plant', 'indoor plant', 'houseplant', 'potted'],
  fit: true,
  build: (m) => {
    const rnd = rng(13);
    pot(m, 5.5, 9);
    for (let i = 0; i < 13; i++) {
      const a = rnd() * Math.PI * 2;
      const r = rnd() * 3;
      const h = 13 + rnd() * 8;
      m.taper('foliage', 0.3, 0.12, 2 + rnd() * 0.8, 0.5, h, Math.cos(a) * r, 8.5, Math.sin(a) * r, { ry: rnd() * Math.PI, rx: (rnd() - 0.5) * 0.3, rz: (rnd() - 0.5) * 0.3 });
    }
  },
  draw: (s) => {
    const { W, D } = s;
    s.circle(0, 0, Math.min(W, D) / 2 - 0.5, { stroke: LINE.outline, fill: FILL });
    const rnd = rng(13);
    for (let i = 0; i < 9; i++) {
      const a = rnd() * Math.PI * 2;
      const r = (Math.min(W, D) / 2) * (0.45 + rnd() * 0.45);
      s.poly(
        [
          [Math.cos(a + 0.12) * r * 0.2, Math.sin(a + 0.12) * r * 0.2],
          [Math.cos(a) * r, Math.sin(a) * r],
          [Math.cos(a - 0.12) * r * 0.2, Math.sin(a - 0.12) * r * 0.2],
        ],
        { fill: PLANT_FILL, stroke: LINE.plant },
      );
    }
  },
});

// ---------------------------------------------------------------------------
// Wall art, mirrors, clock

const WALL = 'Decor/Wall Decor';

/** A box whose faces carry UVs covering one material tile (tile in inches). */
function tiledBox(w: number, h: number, d: number, tileW: number, tileH: number): THREE.BufferGeometry {
  const g = new THREE.BoxGeometry(w, h, d);
  const uv = g.getAttribute('uv') as THREE.BufferAttribute;
  for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * tileW, uv.getY(i) * tileH);
  return g;
}

function wallArt(id: string, name: string, w: number, h: number, art: string, framed: boolean, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: WALL,
    width: w,
    depth: 1.5,
    height: h,
    elevation: 54,
    mount: 'wall',
    slots: framed ? { frame: 'wood-walnut', mat: 'paint-white', art } : { art },
    keywords: ['art', 'picture', 'painting', 'print', 'wall art', 'frame', ...keywords],
    front: 'wall',
    build: (m) => {
      const { W, D, H } = m;
      if (framed) {
        const f = clamp(Math.min(W, H) * 0.045, 0.8, 2);
        m.box('frame', W, f, D, 0, 0, 0);
        m.box('frame', W, f, D, 0, H - f, 0);
        m.box('frame', f, H - 2 * f, D, -W / 2 + f / 2, f, 0);
        m.box('frame', f, H - 2 * f, D, W / 2 - f / 2, f, 0);
        const mat = clamp(Math.min(W, H) * 0.08, 1, 4);
        m.box('mat', W - 2 * f, H - 2 * f, 0.2, 0, f, D / 2 - 0.5);
        const g = tiledBox(W - 2 * f - 2 * mat, H - 2 * f - 2 * mat, 0.2, w, h);
        g.translate(0, H / 2, D / 2 - 0.35);
        m.keepUVs('art').geo('art', g);
        m.box('frame', W - 2 * f, H - 2 * f, 0.3, 0, f, -D / 2 + 0.15);
      } else {
        const g = tiledBox(W, H, D, w, h);
        g.translate(0, H / 2, 0);
        m.keepUVs('art').geo('art', g);
      }
    },
    draw: (s) => {
      const { W, D } = s;
      s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
      if (framed) s.line(-W / 2 + 1, D / 2 - 0.4, W / 2 - 1, D / 2 - 0.4, LINE.fine);
    },
  });
}

wallArt('furn-wall-art', 'Framed Art — Abstract', 36, 24, 'furn-art-abstract', true, ['abstract', 'modern']);
wallArt('furn-wall-art-landscape', 'Framed Art — Landscape', 40, 28, 'furn-art-landscape', true, ['landscape', 'mountains']);
wallArt('furn-wall-art-canvas', 'Canvas Art — Geometric', 24, 30, 'furn-art-geometric', false, ['canvas', 'gallery wrap', 'geometric']);

defineItem({
  id: 'furn-wall-mirror',
  name: 'Wall Mirror',
  category: WALL,
  width: 30,
  depth: 1.5,
  height: 40,
  elevation: 42,
  mount: 'wall',
  slots: { frame: 'metal-brass', mirror: 'mirror' },
  keywords: ['mirror', 'looking glass', 'bathroom', 'vanity', 'wall'],
  front: 'wall',
  build: (m) => {
    const { W, D, H } = m;
    m.rbox('frame', W, H, D - 0.1, 0, 0, -0.05, 0.5, { seg: 1 });
    const f = clamp(Math.min(W, H) * 0.05, 0.8, 2);
    m.box('mirror', W - 2 * f, H - 2 * f, 0.08, 0, f, D / 2 - 0.05);
  },
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.line(-s.W / 2 + 1, s.D / 2 - 0.3, s.W / 2 - 1, s.D / 2 - 0.3, LINE.fine);
  },
});

defineItem({
  id: 'furn-wall-mirror-round',
  name: 'Wall Mirror (Round)',
  category: WALL,
  width: 30,
  depth: 1.5,
  height: 30,
  elevation: 46,
  mount: 'wall',
  slots: { frame: 'metal-black', mirror: 'mirror' },
  keywords: ['mirror', 'round mirror', 'circle', 'bathroom', 'wall'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const R = 15;
    const d = 1.5;
    m.cyl('frame', R, R, d - 0.1, 0, R - (d - 0.1) / 2, -0.05, 48, { rx: Math.PI / 2 });
    m.cyl('mirror', R - 1.4, R - 1.4, 0.1, 0, R - 0.05, d / 2 - 0.05, 48, { rx: Math.PI / 2 });
  },
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.line(-s.W / 2 + 1.4, s.D / 2 - 0.3, s.W / 2 - 1.4, s.D / 2 - 0.3, LINE.fine);
  },
});

// Floor mirror leaning against the wall
function leanAngle(D: number, H: number, t: number): { a: number; len: number } {
  const a = Math.atan2(Math.max(0.1, D - t), H);
  return { a, len: (H - t * Math.sin(a)) / Math.cos(a) };
}

defineItem({
  id: 'furn-floor-mirror',
  name: 'Floor Mirror (Leaning)',
  category: WALL,
  width: 24,
  depth: 10,
  height: 66,
  slots: { frame: 'wood-white-oak', mirror: 'mirror' },
  keywords: ['mirror', 'full length', 'leaning mirror', 'cheval', 'dressing'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const t = 1.4;
    const { a, len } = leanAngle(D, H, t);
    // Pivot about the bottom front edge
    const cy = (len / 2) * Math.cos(a) + (t / 2) * Math.sin(a);
    const cz = D / 2 - (t / 2) * Math.cos(a) - (len / 2) * Math.sin(a);
    m.rbox('frame', W, len, t, 0, cy - len / 2, cz, 0.4, { rx: -a, seg: 1 });
    const off = t / 2 + 0.02;
    m.box('mirror', W - 3, len - 3, 0.08, 0, cy + Math.sin(a) * off - (len - 3) / 2, cz + Math.cos(a) * off, { rx: -a });
  },
  draw: (s) => {
    const { W, D } = s;
    s.poly(
      [
        [-W / 2, -D / 2],
        [W / 2, -D / 2],
        [W / 2, D / 2],
        [-W / 2, D / 2],
      ],
      OUT,
    );
    s.line(-W / 2 + 1.5, -D / 2 + 1, -W / 2 + 1.5, D / 2 - 1, LINE.fine);
    s.line(W / 2 - 1.5, -D / 2 + 1, W / 2 - 1.5, D / 2 - 1, LINE.fine);
    s.line(-W / 2, D / 2 - 1.4, W / 2, D / 2 - 1.4, LINE.detail);
  },
});

defineItem({
  id: 'furn-wall-clock',
  name: 'Wall Clock',
  category: WALL,
  width: 14,
  depth: 2,
  height: 14,
  elevation: 66,
  mount: 'wall',
  slots: { frame: 'metal-black', face: 'plastic-white', hands: 'metal-black' },
  keywords: ['clock', 'time', 'wall clock'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const R = 7;
    const d = 2;
    // Back plate, a rounded rim in front of it, and the dial inside the rim.
    m.cyl('frame', R - 0.3, R - 0.3, 0.6, 0, R - 0.3, -d / 2 + 0.3, 40, { rx: Math.PI / 2 });
    m.torus('frame', R - 0.55, 0.55, 0, R, 0, 40, 8, Math.PI * 2, { rx: Math.PI / 2 });
    m.cyl('frame', R - 0.6, R - 0.6, 1.2, 0, R - 0.6, -0.2, 40, { rx: Math.PI / 2 });
    m.cyl('face', R - 0.9, R - 0.9, 0.1, 0, R - 0.05, 0.45, 40, { rx: Math.PI / 2 });
    const fz = 0.55;
    for (let i = 0; i < 12; i++) {
      const a = (i / 12) * Math.PI * 2;
      const big = i % 3 === 0;
      m.box('hands', big ? 0.35 : 0.2, big ? 1.1 : 0.7, 0.06, Math.sin(a) * (R - 1.5), R + Math.cos(a) * (R - 1.5) - (big ? 0.55 : 0.35), fz, { rz: -a });
    }
    m.box('hands', 0.4, R * 0.5, 0.06, Math.sin(-1) * R * 0.22, R + Math.cos(-1) * R * 0.22 - R * 0.25, fz + 0.05, { rz: 1 });
    m.box('hands', 0.28, R * 0.78, 0.06, Math.sin(2.1) * R * 0.36, R + Math.cos(2.1) * R * 0.36 - R * 0.39, fz + 0.1, { rz: -2.1 });
    m.cyl('hands', 0.35, 0.35, 0.3, 0, R - 0.15, fz + 0.1, 10, { rx: Math.PI / 2 });
  },
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
  },
});

// ---------------------------------------------------------------------------
// Curtains / drapes (window treatment on a rod)

const CURTAIN_STATES = [
  { value: 'open', label: 'Open (stacked at the sides)' },
  { value: 'closed', label: 'Closed' },
];

function drapeLayout(W: number, D: number, H: number, open: boolean): { a: number; t: number; zc: number; rodY: number; panels: [number, number][]; lambda: number } {
  const a = open ? Math.min(1.8, D * 0.3) : Math.min(1.1, D * 0.22);
  const t = 0.25;
  const zc = D / 2 - a - t / 2 - 0.02;
  const pw = open ? Math.max(6, W * 0.17) : W / 2 - 2;
  return {
    a,
    t,
    zc,
    rodY: H - 1.2,
    lambda: open ? 2.4 : 4.4,
    panels: [
      [-W / 2 + 2.2, -W / 2 + 2.2 + pw],
      [W / 2 - 2.2 - pw, W / 2 - 2.2],
    ],
  };
}

function wave(x0: number, x1: number, zc: number, a: number, lambda: number, off: number): P2[] {
  const n = Math.max(4, Math.ceil(((x1 - x0) / lambda) * 8));
  const pts: P2[] = [];
  for (let i = 0; i <= n; i++) {
    const x = x0 + ((x1 - x0) * i) / n;
    pts.push([x, zc + a * Math.sin(((x - x0) / lambda) * Math.PI * 2) + off]);
  }
  return pts;
}

defineItem({
  id: 'furn-curtains',
  name: 'Curtains / Drapes',
  category: 'Decor/Window Treatments',
  width: 84,
  depth: 6,
  height: 92,
  mount: 'wall',
  slots: { fabric: 'fabric-linen', rod: 'metal-black' },
  defaultProps: { state: 'open', _attach: true },
  keywords: ['curtains', 'drapes', 'drapery', 'window treatment', 'panels', 'rod'],
  front: 'wall',
  build: (m) => {
    const { W, D, H } = m;
    const L = drapeLayout(W, D, H, m.prop('state', 'open') === 'open');
    m.rod('rod', [-W / 2 + 1.6, L.rodY, L.zc], [W / 2 - 1.6, L.rodY, L.zc], 0.55, 10);
    for (const sx of [-1, 1]) {
      m.sphere('rod', 1.15, sx * (W / 2 - 1.2), L.rodY, L.zc, [1, 1, 1], 12);
      m.box('rod', 0.6, 2.4, L.zc + D / 2, sx * (W / 2 - 6), L.rodY - 1.2, (L.zc - D / 2) / 2);
    }
    for (const [x0, x1] of L.panels) {
      const front = wave(x0, x1, L.zc, L.a, L.lambda, L.t / 2);
      const back = wave(x0, x1, L.zc, L.a, L.lambda, -L.t / 2).reverse();
      m.prismXZ('fabric', [...front, ...back], 0.5, L.rodY - 0.3, 0, FOLDS);
      // Rings on the rod
      for (let x = x0 + 0.5; x <= x1; x += L.lambda) m.torus('rod', 0.75, 0.1, x, L.rodY, L.zc, 10, 4, Math.PI * 2, { rz: Math.PI / 2 });
    }
  },
  draw: (s) => {
    const { W, D, H } = s;
    const L = drapeLayout(W, D, H, s.prop('state', 'open') === 'open');
    s.line(-W / 2 + 1.6, L.zc, W / 2 - 1.6, L.zc, LINE.center);
    for (const sx of [-1, 1]) {
      s.circle(sx * (W / 2 - 1.2), L.zc, 1.15, OUT);
      s.line(sx * (W / 2 - 6), -D / 2, sx * (W / 2 - 6), L.zc, LINE.fine);
    }
    for (const [x0, x1] of L.panels) s.path(wave(x0, x1, L.zc, L.a, L.lambda, 0), LINE.outline);
  },
  props: (app, o) => [{ kind: 'select', label: 'Panels', value: propOf(o, 'state', 'open'), options: CURTAIN_STATES, set: (v) => setProp(app, o.id, 'state', v) }],
});

// ---------------------------------------------------------------------------
// Tabletop accessories (sit on tables: elevation 30)

const ACC = 'Decor/Accessories';

defineItem({
  id: 'furn-vase',
  name: 'Vase',
  category: ACC,
  width: 8,
  depth: 8,
  height: 14,
  elevation: 30,
  special: 'sits',
  slots: { ceramic: 'ceramic-white' },
  keywords: ['vase', 'pottery', 'urn', 'decor', 'tabletop'],
  fit: true,
  build: (m) =>
    m.lathe(
      'ceramic',
      [
        [0, 0],
        [2.5, 0],
        [3.6, 3],
        [4, 7],
        [2.7, 11],
        [2, 13],
        [2.4, 14],
        [2.1, 14],
        [1.7, 13],
        [2.4, 11],
        [3.7, 7],
        [3.3, 3],
        [2.2, 0.5],
        [0, 0.5],
      ],
      0,
      0,
      0,
      32,
    ),
  draw: (s) => {
    s.ellipse(0, 0, s.W / 2, s.D / 2, OUT, 32);
    s.ellipse(0, 0, (s.W / 2) * 0.55, (s.D / 2) * 0.55, { stroke: LINE.detail }, 24);
  },
});

defineItem({
  id: 'furn-vase-flowers',
  name: 'Vase with Flowers',
  category: ACC,
  width: 12,
  depth: 12,
  height: 22,
  elevation: 30,
  special: 'sits',
  slots: { ceramic: 'glass-clear', stems: 'foliage-green', flowers: 'foliage-flowering' },
  keywords: ['flowers', 'bouquet', 'vase', 'centerpiece', 'tabletop'],
  fit: true,
  build: (m) => {
    m.lathe('ceramic', shellProfile([[2.2, 0], [2.6, 4], [2.1, 8]], 0.2), 0, 0, 0, 24);
    m.cyl('ceramic', 2.1, 2.1, 0.3, 0, 0, 0, 20);
    const rnd = rng(31);
    for (let i = 0; i < 9; i++) {
      const a = rnd() * Math.PI * 2;
      const r = 2 + rnd() * 3.6;
      const top: [number, number, number] = [Math.cos(a) * r, 15 + rnd() * 5, Math.sin(a) * r];
      m.rod('stems', [Math.cos(a) * 0.6, 1, Math.sin(a) * 0.6], top, 0.12, 4);
      m.blob('flowers', 1.3 + rnd() * 0.5, top[0], top[1] + 0.8, top[2], [1, 0.75, 1], 1);
      if (i % 2 === 0) m.sphere('stems', 1, top[0] * 0.6, top[1] * 0.6, top[2] * 0.6, [1.6, 0.15, 0.7], 6, { ry: a });
    }
  },
  draw: (s) => {
    const { W, D } = s;
    const rnd = rng(31);
    s.ellipse(0, 0, W * 0.2, D * 0.2, OUT, 24);
    for (let i = 0; i < 9; i++) {
      const a = rnd() * Math.PI * 2;
      const r = 2 + rnd() * 3.6;
      rnd();
      s.circle((Math.cos(a) * r * W * 0.8) / 12, (Math.sin(a) * r * D * 0.8) / 12, Math.min(1.4, W / 9, D / 9), { fill: PLANT_FILL, stroke: LINE.plant });
    }
  },
});

defineItem({
  id: 'furn-fruit-bowl',
  name: 'Fruit Bowl',
  category: ACC,
  width: 12,
  depth: 12,
  height: 5,
  elevation: 30,
  special: 'sits',
  slots: { bowl: 'wood-walnut', fruit: 'paint-red', fruit2: 'paint-green' },
  keywords: ['bowl', 'fruit', 'centerpiece', 'kitchen', 'tabletop'],
  fit: true,
  build: (m) => {
    m.lathe('bowl', shellProfile([[0.01, 0], [3, 0], [5.6, 2.2], [6, 3.4]], 0.35), 0, 0, 0, 32);
    const fruit: [number, number, number, string][] = [
      [0, 0, 0, 'fruit'],
      [2.6, 0.8, 0.4, 'fruit2'],
      [-2.4, 0.6, -1.4, 'fruit'],
      [-0.6, 0.8, 2.6, 'fruit2'],
      [0.8, 0.6, -2.6, 'fruit'],
    ];
    for (const [x, y, z, slot] of fruit) m.sphere(slot, 1.6, x, 2 + y, z, [1, 0.92, 1], 12);
  },
  draw: (s) => {
    s.ellipse(0, 0, s.W / 2, s.D / 2, OUT, 32);
    s.ellipse(0, 0, s.W / 2 - 0.6, s.D / 2 - 0.6, { stroke: LINE.fine }, 32);
    for (const [x, z] of [
      [0, 0],
      [2.6, 0.4],
      [-2.4, -1.4],
      [-0.6, 2.6],
      [0.8, -2.6],
    ])
      s.circle((x * s.W) / 12, (z * s.D) / 12, Math.min(1.5, s.W / 8), { stroke: LINE.detail });
  },
});

defineItem({
  id: 'furn-book-stack',
  name: 'Stack of Books',
  category: ACC,
  width: 10,
  depth: 8,
  height: 5,
  elevation: 30,
  special: 'sits',
  slots: { books: 'fabric-navy', books2: 'fabric-red', books3: 'fabric-linen', pages: 'furn-book-pages' },
  keywords: ['books', 'coffee table books', 'tabletop', 'decor'],
  fit: true,
  build: (m) => {
    const books: [number, number, number, number, string][] = [
      [10, 1.4, 8, 0, 'books'],
      [9.2, 1.1, 7.4, 0.12, 'books2'],
      [9.6, 1.3, 7.8, -0.08, 'books3'],
      [8.4, 1.2, 6.8, 0.2, 'books'],
    ];
    let y = 0;
    for (const [w, h, d, ry, slot] of books) {
      m.box(slot, w, h, d, 0, y, 0, { ry });
      m.box('pages', w - 0.3, h - 0.3, d - 0.15, 0.2, y + 0.15, 0, { ry });
      y += h;
    }
  },
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.at(0, 0, -0.2, () => s.rect(-s.W * 0.36, -s.D * 0.36, s.W * 0.36, s.D * 0.36, { stroke: LINE.detail }));
  },
});

defineItem({
  id: 'furn-wall-shelf',
  name: 'Floating Shelf',
  category: ACC,
  width: 36,
  depth: 10,
  height: 1.75,
  elevation: 54,
  mount: 'wall',
  slots: { shelf: 'wood-walnut' },
  keywords: ['shelf', 'floating shelf', 'wall shelf', 'ledge'],
  front: 'wall',
  build: (m) => m.rbox('shelf', m.W, m.H, m.D, 0, 0, 0, 0.15, { seg: 1 }),
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.line(-s.W / 2 + 0.5, s.D / 2 - 0.5, s.W / 2 - 0.5, s.D / 2 - 0.5, LINE.fine);
  },
});

