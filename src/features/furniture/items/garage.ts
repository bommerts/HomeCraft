// Furniture/Garage: a sedan and an SUV (simplified but recognisable),
// workbench, heavy-duty storage rack with totes.

import type { Sym } from '../define';
import { defineItem } from '../define';
import { clamp, type Model, type P2 } from '../mesh';
import { FILL, LINE } from '../pen';

const CAT = 'Furniture/Garage';
const OUT = { fill: FILL, stroke: LINE.outline };

// ---------------------------------------------------------------------------
// Cars: authored at a nominal size (length along Z, front at +Z) and fitted
// to the object's box.

interface CarSpec {
  L: number;
  W: number;
  H: number;
  lower: P2[];
  cabin: P2[];
  roof: P2[];
  wheelZ: number;
  wheelR: number;
  /** Plan-symbol landmarks along the length (z). */
  windshieldBase: number;
  roofFront: number;
  roofRear: number;
  rearBase: number;
  mirrorZ: number;
  build(m: Model, c: CarSpec): void;
}

/** Points over a wheel arch (centre cz, radius r, springing at y0), front to back. */
function arch(cz: number, r: number, y0: number, n = 10): P2[] {
  const pts: P2[] = [];
  for (let i = 0; i <= n; i++) {
    const a = (i / n) * Math.PI;
    pts.push([cz + Math.cos(a) * r, y0 + Math.sin(a) * r]);
  }
  return pts;
}

function underside(frontZ: number, rearZ: number, wheelZ: number, archR: number, bottom: number, archY: number): P2[] {
  return [
    [frontZ, bottom],
    [wheelZ + archR, bottom],
    ...arch(wheelZ, archR, archY),
    [wheelZ - archR, bottom],
    [-wheelZ + archR, bottom],
    ...arch(-wheelZ, archR, archY),
    [-wheelZ - archR, bottom],
    [rearZ, bottom],
  ];
}

function wheel(m: Model, x: number, z: number, r: number, outward: number): void {
  const w = r * 0.66;
  m.cyl('tires', r, r, w, x, r - w / 2, z, 28, { rz: Math.PI / 2 });
  m.cyl('tires', r * 0.92, r * 0.92, w + 0.3, x, r - (w + 0.3) / 2, z, 28, { rz: Math.PI / 2 });
  m.cyl('rims', r * 0.66, r * 0.66, w + 0.4, x, r - (w + 0.4) / 2, z, 24, { rz: Math.PI / 2 });
  m.cyl('trim', r * 0.16, r * 0.16, w + 0.9, x, r - (w + 0.9) / 2, z, 12, { rz: Math.PI / 2 });
  const xo = x + outward * (w / 2 + 0.3);
  for (let i = 0; i < 5; i++) {
    const a = (i / 5) * Math.PI * 2;
    m.beam('rims', [xo, r, z], [xo, r + Math.sin(a) * r * 0.64, z + Math.cos(a) * r * 0.64], r * 0.13, 0.5, [0, Math.cos(a), -Math.sin(a)]);
  }
}

function carBody(m: Model, c: CarSpec, beltY: number): void {
  const W = c.W;
  m.extrudeX('paint', c.lower, -W / 2, W / 2, 2.6);
  const gw = W - 9;
  m.extrudeX('glass', c.cabin, -gw / 2, gw / 2, 1.2);
  m.extrudeX('paint', c.roof, -(W - 8) / 2, (W - 8) / 2);
  // Under-body shadow box so the car doesn't look hollow from low angles
  m.box('trim', W - 14, Math.max(1, c.lower[0][1] - 4), c.L * 0.62, 0, 4, 0);
  // Round the plan corners at the nose and tail, and lean the greenhouse in (tumblehome).
  const half = c.L / 2;
  m.warp((v) => {
    const t = Math.min(1, Math.abs(v.z) / half);
    let k = 1 - 0.13 * t ** 6;
    if (v.y > beltY) k *= 1 - 0.07 * Math.min(1, (v.y - beltY) / (c.H - beltY));
    v.x *= k;
  });
  for (const sx of [-1, 1]) {
    const x = sx * (gw / 2 - 0.3);
    m.box('paint', 1.6, c.roof[0][1] - beltY + 1, 3.2, x, beltY - 0.5, (c.roofFront + c.roofRear) / 2 - 3);
    wheel(m, sx * (W / 2 - c.wheelR * 0.42), c.wheelZ, c.wheelR, sx);
    wheel(m, sx * (W / 2 - c.wheelR * 0.42), -c.wheelZ, c.wheelR, sx);
    m.rbox('paint', 3.6, 3, 6.5, sx * (W / 2 - 2.4), beltY, c.mirrorZ, 1.1);
    m.rbox('trim', 0.8, 0.8, 4.5, sx * (W / 2 - 0.2), beltY - 4.5, c.mirrorZ - 26, 0.3);
    m.rbox('trim', 0.8, 0.8, 4.5, sx * (W / 2 - 0.2), beltY - 4.5, c.mirrorZ - 60, 0.3);
  }
}

const SEDAN: CarSpec = {
  L: 190,
  W: 72,
  H: 57,
  wheelZ: 57,
  wheelR: 13,
  lower: [
    ...underside(93, -93, 57, 15.5, 9, 11),
    [-95, 12],
    [-95.5, 22],
    [-94.5, 29],
    [-90, 33],
    [-78, 35.5],
    [-64, 37.5],
    [46, 37.5],
    [60, 35.5],
    [80, 32.5],
    [91, 28.5],
    [95, 24],
    [95.5, 15],
  ],
  cabin: [
    [-66, 36.5],
    [-36, 53.5],
    [-22, 55.8],
    [14, 55.8],
    [24, 54.5],
    [48, 36.5],
  ],
  roof: [
    [-37.5, 53],
    [-22, 56.8],
    [14, 56.8],
    [25.5, 54.6],
    [24.5, 53.6],
    [14, 55.4],
    [-22, 55.4],
    [-36, 52.3],
  ],
  windshieldBase: 47,
  roofFront: 22,
  roofRear: -35,
  rearBase: -65,
  mirrorZ: 40,
  build(m, c) {
    const W = c.W;
    carBody(m, c, 37.5);
    for (const sx of [-1, 1]) {
      const x = sx * (W / 2 - 4.5 - 0.4);
      m.beam('paint', [x, 37.5, 47.5], [x, 55.6, 23], 1.6, 3, [1, 0, 0]);
      m.beam('paint', [x, 37.5, -64], [x, 53.6, -37], 1.6, 5.5, [1, 0, 0]);
      m.rbox('lights', 13, 3.4, 4, sx * (W / 2 - 10.5), 26.5, 90.5, 1.2, { ry: sx * 0.18 });
      m.rbox('taillights', 13, 3.2, 2.2, sx * (W / 2 - 9.5), 28, -94.1, 0.8);
    }
    m.box('trim', W * 0.42, 6.5, 1.6, 0, 15.5, 94.6);
    m.box('trim', W - 8, 3, 2, 0, 9.5, 94.4);
    m.box('trim', W - 8, 3, 2, 0, 9.5, -94.4);
  },
};

const SUV: CarSpec = {
  L: 196,
  W: 78,
  H: 70,
  wheelZ: 61,
  wheelR: 15,
  lower: [
    ...underside(97, -96, 61, 17.5, 11, 13),
    [-98, 14],
    [-98.5, 40],
    [-97, 45],
    [-94, 46.5],
    [52, 46.5],
    [66, 44.5],
    [86, 41.5],
    [95, 38],
    [98, 32],
    [98.5, 18],
  ],
  cabin: [
    [-95.5, 45.5],
    [-93.5, 66.5],
    [-89, 68.2],
    [30, 68.2],
    [38, 66.5],
    [54, 45.5],
  ],
  roof: [
    [-95, 67.3],
    [-90, 69.4],
    [30, 69.4],
    [38.5, 67.3],
    [38, 66.6],
    [30, 68.6],
    [-90, 68.6],
    [-94.5, 66.6],
  ],
  windshieldBase: 53,
  roofFront: 32,
  roofRear: -92,
  rearBase: -96,
  mirrorZ: 47,
  build(m, c) {
    const W = c.W;
    carBody(m, c, 46.5);
    for (const sx of [-1, 1]) {
      const x = sx * (W / 2 - 4.5 - 0.4);
      m.beam('paint', [x, 46.5, 53], [x, 67.6, 31], 1.6, 3.2, [1, 0, 0]);
      m.beam('paint', [x, 46.5, -95.2], [x, 67.2, -92.2], 1.6, 5, [1, 0, 0]);
      m.box('paint', 1.6, 21, 4.5, x, 46.5, -58);
      m.box('trim', 1.6, 1.4, 112, sx * (W / 2 - 9), 69.4, -30);
      m.rbox('lights', 15, 4, 4, sx * (W / 2 - 11), 36.5, 94.6, 1.2, { ry: sx * 0.12 });
      m.rbox('taillights', 4, 12, 2.2, sx * (W / 2 - 4.5), 36, -97.6, 0.8);
    }
    m.box('trim', W * 0.5, 10, 1.6, 0, 21, 97.4);
    m.box('trim', W - 6, 6, 2.2, 0, 11, 97.2);
    m.box('trim', W - 6, 6, 2.2, 0, 11, -97.2);
  },
};

function carSymbol(s: Sym, c: CarSpec): void {
  const { W, D } = s;
  const k = D / c.L;
  const kx = W / c.W;
  const Z = (z: number): number => clamp(z * k, -D / 2, D / 2);
  const rf = Math.min(W * 0.2, 14 * kx);
  const rr = Math.min(W * 0.14, 10 * kx);
  s.rrect4(-W / 2, -D / 2, W / 2, D / 2, [rr, rr, rf, rf], OUT);
  // Wheels (under the body: hidden lines)
  const tw = c.wheelR * 0.66 * kx;
  const wx = W / 2 - c.wheelR * 0.42 * kx;
  for (const sx of [-1, 1])
    for (const z of [c.wheelZ, -c.wheelZ]) s.rect(sx * wx - tw / 2, Z(z - c.wheelR), sx * wx + tw / 2, Z(z + c.wheelR), { stroke: LINE.hidden });
  const gw = (W - 9 * kx) / 2;
  const rw = (W - 15 * kx) / 2;
  const glass = { fill: '#e8ebee', stroke: LINE.detail };
  s.poly(
    [
      [-gw, Z(c.windshieldBase)],
      [gw, Z(c.windshieldBase)],
      [rw, Z(c.roofFront)],
      [-rw, Z(c.roofFront)],
    ],
    glass,
  );
  s.poly(
    [
      [-rw, Z(c.roofRear)],
      [rw, Z(c.roofRear)],
      [gw, Z(c.rearBase)],
      [-gw, Z(c.rearBase)],
    ],
    glass,
  );
  s.rrect(-rw, Z(c.roofRear), rw, Z(c.roofFront), 2.5, { fill: FILL, stroke: LINE.outline });
  // Hood and trunk creases, side mirrors
  for (const sx of [-1, 1]) {
    s.line(sx * gw * 0.55, Z(c.windshieldBase) + 3, sx * gw * 0.45, D / 2 - 6 * k, LINE.fine);
    s.rrect(sx > 0 ? W / 2 - 3.6 * kx : -W / 2, Z(c.mirrorZ) - 3.2 * k, sx > 0 ? W / 2 : -W / 2 + 3.6 * kx, Z(c.mirrorZ) + 3.2 * k, 1, OUT);
  }
}

function car(id: string, name: string, c: CarSpec, paint: string, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: CAT,
    width: c.W,
    depth: c.L,
    height: c.H,
    slots: { paint, glass: 'furn-car-glass', trim: 'plastic-black', tires: 'rubber-black', rims: 'metal-aluminum', lights: 'furn-headlight', taillights: 'furn-taillight' },
    keywords: ['car', 'vehicle', 'automobile', 'garage', 'parking', ...keywords],
    fit: true,
    build: (m) => c.build(m, c),
    draw: (s) => carSymbol(s, c),
  });
}

car('furn-car-sedan', 'Car (Sedan)', SEDAN, 'furn-car-paint-red', ['sedan', 'saloon']);
car('furn-car-suv', 'Car (SUV)', SUV, 'furn-car-paint-silver', ['suv', 'crossover', 'truck']);

// ---------------------------------------------------------------------------
// Workbench and storage rack

defineItem({
  id: 'furn-workbench',
  name: 'Workbench',
  category: CAT,
  width: 72,
  depth: 30,
  height: 36,
  slots: { top: 'counter-butcher-block', frame: 'metal-black', shelf: 'plywood', metal: 'metal-iron' },
  keywords: ['work bench', 'tool bench', 'shop', 'garage', 'vise'],
  build: (m) => {
    const { W, D, H } = m;
    const topT = 1.75;
    const under = H - topT;
    m.rbox('top', W, topT, D, 0, under, 0, 0.2);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.box('frame', 2.4, under, 2.4, sx * (W / 2 - 2.6), 0, sz * (D / 2 - 2.6));
    for (const sz of [-1, 1]) {
      m.box('frame', W - 5.2, 3.2, 1.4, 0, under - 3.2, sz * (D / 2 - 2.6));
      m.box('frame', W - 5.2, 2, 1.4, 0, 5, sz * (D / 2 - 2.6));
    }
    m.box('shelf', W - 5.4, 0.75, D - 4, 0, 7, 0);
    // Drawer under the top at the right
    const dw = Math.min(22, W * 0.3);
    m.box('frame', dw, 3.4, D - 6, W / 2 - 3.8 - dw / 2, under - 3.6, -1);
    m.box('shelf', dw - 0.4, 3, 0.75, W / 2 - 3.8 - dw / 2, under - 3.4, D / 2 - 2.6);
    m.rod('metal', [W / 2 - 3.8 - dw / 2 - 2.5, under - 1.9, D / 2 - 1.4], [W / 2 - 3.8 - dw / 2 + 2.5, under - 1.9, D / 2 - 1.4], 0.25, 6);
    // Bench vise at the front-left corner, jaws flush with the top
    const vx = -W / 2 + 10;
    m.box('metal', 7, 4.5, 1.2, vx, H - 4.5, D / 2 - 0.6);
    m.box('metal', 6, 3, D * 0.3, vx, under - 3, D / 2 - D * 0.15);
    m.rod('metal', [vx - 4.5, H - 3.5, D / 2 - 0.6], [vx + 4.5, H - 3.5, D / 2 - 0.6], 0.3, 8);
  },
  draw: (s) => {
    const { W, D } = s;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rect(-W / 2 + 2.6, -D / 2 + 2, W / 2 - 2.6, D / 2 - 2, { stroke: LINE.hidden });
    s.rect(-W / 2 + 6.5, D / 2 - 1.2, -W / 2 + 13.5, D / 2, { fill: FILL, stroke: LINE.detail });
  },
});

defineItem({
  id: 'furn-garage-rack',
  name: 'Garage Storage Rack',
  category: CAT,
  width: 48,
  depth: 24,
  height: 72,
  slots: { frame: 'metal-black', shelf: 'plywood', bins: 'plastic-black', lids: 'paint-yellow' },
  keywords: ['shelving', 'storage', 'rack', 'totes', 'bins', 'garage', 'utility'],
  build: (m) => {
    const { W, D, H } = m;
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) {
        const x = sx * (W / 2 - 0.75);
        const z = sz * (D / 2 - 0.75);
        m.box('frame', 1.5, H, 0.15, x, 0, sz * (D / 2 - 0.075));
        m.box('frame', 0.15, H, 1.5, sx * (W / 2 - 0.075), 0, z);
      }
    const levels = 4;
    const gap = (H - 2) / (levels - 1);
    for (let i = 0; i < levels; i++) {
      const y = Math.min(H - 1.6, 3 + i * gap);
      for (const sz of [-1, 1]) m.box('frame', W - 0.4, 1.6, 0.15, 0, y, sz * (D / 2 - 0.1));
      m.box('shelf', W - 0.8, 0.6, D - 0.6, 0, y + 0.9, 0);
      if (i === levels - 1) continue;
      const th = Math.min(gap - 4, 13);
      for (const sx of [-1, 1]) {
        const tx = sx * (W / 4);
        const tw = W / 2 - 3;
        m.taper('bins', tw, D - 4, tw - 3, D - 7, th - 1.2, tx, y + 1.5, 0);
        m.rbox('lids', tw + 0.6, 1.2, D - 3.4, tx, y + 1.5 + th - 1.2, 0, 0.3, { seg: 1 });
      }
    }
  },
  draw: (s) => {
    const { W, D } = s;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rect(-W / 2 + 0.4, -D / 2 + 0.4, W / 2 - 0.4, D / 2 - 0.4, { stroke: LINE.fine });
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) {
        const x = sx * (W / 2);
        const z = sz * (D / 2);
        s.path(
          [
            [x - sx * 1.5, z],
            [x, z],
            [x, z - sz * 1.5],
          ],
          LINE.heavy,
        );
      }
  },
});
