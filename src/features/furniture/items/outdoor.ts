// Outdoor: patio dining and bistro sets, lounge chair, adirondack chair,
// outdoor sofa, umbrella, grill, hot tub, fire pit, planters.

import * as THREE from 'three';
import type { App } from '../../../core/app';
import type { PlacedObject } from '../../../core/model';
import type { Field } from '../../../core/registry';
import { defineItem, propOf, setProp } from '../define';
import { clamp, rng, shellProfile, type Model, type P2 } from '../mesh';
import { chair3d, chairSymbol, roundTable3d, sofa3d, sofaSymbol, type ChairStyle, type SofaOpts } from '../parts';
import { FILL, LINE, PLANT_FILL, SOFT_FILL } from '../pen';

const CAT = 'Outdoor/Patio';
const OUT = { fill: FILL, stroke: LINE.outline };

// ---------------------------------------------------------------------------
// Dining sets

interface SetLayout {
  tableR: number;
  tableH: number;
  chair: { w: number; d: number; h: number; seatH: number };
  chairs: { x: number; z: number; ry: number }[];
}

function patioLayout(W: number, D: number, H: number, n: 2 | 4): SetLayout {
  const chair = { w: n === 4 ? 21 : 18, d: n === 4 ? 23 : 20, h: H, seatH: H * 0.48 };
  if (n === 4) {
    const allow = clamp(Math.min(W, D) * 0.25, 12, 24);
    const tableR = Math.min(W, D) / 2 - allow;
    const rx = W / 2 - chair.d / 2;
    const rz = D / 2 - chair.d / 2;
    return {
      tableR,
      tableH: H * 0.8,
      chair,
      chairs: [
        { x: 0, z: -rz, ry: 0 },
        { x: 0, z: rz, ry: Math.PI },
        { x: -rx, z: 0, ry: Math.PI / 2 },
        { x: rx, z: 0, ry: -Math.PI / 2 },
      ],
    };
  }
  const tableR = Math.min(D / 2, W * 0.2);
  const rx = W / 2 - chair.d / 2;
  return { tableR, tableH: H * 0.8, chair: { ...chair, w: Math.min(chair.w, D) }, chairs: [{ x: -rx, z: 0, ry: Math.PI / 2 }, { x: rx, z: 0, ry: -Math.PI / 2 }] };
}

function patioSet(id: string, name: string, w: number, d: number, n: 2 | 4, style: ChairStyle, slots: Record<string, string>, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: CAT,
    width: w,
    depth: d,
    height: 36,
    slots,
    keywords: ['patio', 'outdoor', 'dining set', 'table and chairs', ...keywords],
    build: (m) => {
      const L = patioLayout(m.W, m.D, m.H, n);
      roundTable3d(m, L.tableR, L.tableH, n === 4 ? 'legs4' : 'pedestal');
      if (n === 4) m.cyl('legs', 1, 1, 0.3, 0, L.tableH, 0, 12);
      for (const c of L.chairs) m.at(c.x, 0, c.z, c.ry, () => chair3d(m, L.chair.w, L.chair.d, L.chair.h, L.chair.seatH, style));
    },
    draw: (s) => {
      const L = patioLayout(s.W, s.D, s.H, n);
      for (const c of L.chairs) s.at(c.x, c.z, -c.ry, () => chairSymbol(s, L.chair.w, L.chair.d, style));
      s.circle(0, 0, L.tableR, OUT);
      if (n === 4) {
        for (let i = -3; i <= 3; i++) {
          const x = (i / 4) * L.tableR;
          const h = Math.sqrt(Math.max(0, L.tableR * L.tableR - x * x)) - 0.8;
          s.line(x, -h, x, h, LINE.fine);
        }
        s.circle(0, 0, 1, { fill: FILL, stroke: LINE.detail });
      } else s.circle(0, 0, L.tableR - 1, { stroke: LINE.fine });
    },
  });
}

patioSet('furn-patio-dining-set', 'Patio Dining Set (4)', 84, 84, 4, 'outdoor', { top: 'wood-teak', legs: 'metal-black', frame: 'wood-teak', seat: 'fabric-white' }, ['4 chairs', 'round', 'teak']);
patioSet('furn-bistro-set', 'Bistro Set (2)', 60, 26, 2, 'metal', { top: 'metal-black', legs: 'metal-black', frame: 'metal-black', seat: 'metal-black' }, ['bistro', 'cafe', 'balcony', '2 chairs']);

// ---------------------------------------------------------------------------
// Lounge chair (pool chaise)

defineItem({
  id: 'furn-outdoor-lounge',
  name: 'Lounge Chair (Pool)',
  category: CAT,
  width: 26,
  depth: 78,
  height: 36,
  slots: { frame: 'metal-aluminum', slats: 'wood-teak', cushion: 'fabric-navy', wheels: 'rubber-black' },
  keywords: ['chaise', 'sun lounger', 'pool', 'deck chair', 'sunbed'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const bedY = clamp(H * 0.36, 10, 15);
    const pivotZ = -D / 2 + D * 0.34;
    for (const sx of [-1, 1]) {
      const x = sx * (W / 2 - 0.7);
      m.box('frame', 1.4, 2.4, D - 4, x, bedY - 2.4, 1);
      m.box('frame', 1.2, bedY - 2.4, 1.6, x, 0, D / 2 - 2.5);
      m.box('frame', 1.2, bedY - 2.4, 1.6, x, 0, -D / 2 + 9);
      m.cyl('wheels', 3, 3, 1.4, x, 3 - 0.7, -D / 2 + 3, 16, { rz: Math.PI / 2 });
    }
    m.box('frame', W - 1.4, 1.2, 1.2, 0, bedY - 1.2, D / 2 - 2.5);
    m.box('frame', W - 1.4, 1.2, 1.2, 0, 2.4, -D / 2 + 3);
    // Slatted bed from the pivot to the foot
    const slats = Math.max(4, Math.round((D / 2 - 1 - pivotZ) / 3.2));
    for (let i = 0; i < slats; i++) {
      const z = pivotZ + ((D / 2 - 1.5 - pivotZ) * (i + 0.5)) / slats;
      m.box('slats', W - 2.8, 0.75, 2.4, 0, bedY, z);
    }
    m.rbox('cushion', W - 3, 2.6, D / 2 - 1.5 - pivotZ, 0, bedY + 0.75, (pivotZ + D / 2 - 1.5) / 2, 1.2, { puff: 0.3 });
    // Raised back
    const a = Math.PI / 4;
    const len = Math.min((H - bedY - 2.5) / Math.sin(a), (pivotZ + D / 2 - 2) / Math.cos(a));
    const top: [number, number, number] = [0, bedY + 0.4 + len * Math.sin(a), pivotZ - len * Math.cos(a)];
    m.beam('slats', [0, bedY + 0.4, pivotZ], top, W - 2.8, 0.8, [1, 0, 0]);
    const nx = Math.cos(a);
    const ny = Math.sin(a);
    const off = 1.8;
    m.beam('cushion', [0, bedY + 0.4 + nx * off, pivotZ + ny * off], [0, top[1] + nx * off, top[2] + ny * off], W - 3, 2.6, [1, 0, 0]);
    for (const sx of [-1, 1]) m.beam('frame', [sx * (W / 2 - 0.7), bedY - 1, pivotZ - len * 0.55], [sx * (W / 2 - 0.7), bedY + len * 0.5 * Math.sin(a), pivotZ - len * 0.5 * Math.cos(a)], 1.2, 1.2, [1, 0, 0]);
  },
  draw: (s) => {
    const { W, D } = s;
    const pivotZ = -D / 2 + D * 0.34;
    s.rrect(-W / 2, -D / 2, W / 2, D / 2, 1, OUT);
    s.rrect(-W / 2 + 1.4, -D / 2 + 3, W / 2 - 1.4, pivotZ, 1.2, { fill: SOFT_FILL, stroke: LINE.detail });
    s.rrect(-W / 2 + 1.4, pivotZ + 0.4, W / 2 - 1.4, D / 2 - 1.5, 1.2, { stroke: LINE.detail });
    for (let z = pivotZ + 6; z < D / 2 - 3; z += 6) s.line(-W / 2 + 2.5, z, W / 2 - 2.5, z, LINE.fine);
  },
});

// ---------------------------------------------------------------------------
// Adirondack chair

defineItem({
  id: 'furn-adirondack-chair',
  name: 'Adirondack Chair',
  category: CAT,
  width: 30,
  depth: 35,
  height: 38,
  slots: { wood: 'wood-cedar' },
  keywords: ['muskoka', 'lawn chair', 'deck chair', 'outdoor chair'],
  front: 'back',
  build: (m) => {
    const { W, D, H } = m;
    const armY = H * 0.58;
    const sx0 = W / 2 - 4.5;
    for (const sx of [-1, 1]) {
      const x = sx * sx0;
      // Front leg, seat runner, back leg
      m.box('wood', 1.2, armY, 3.4, x, 0, D / 2 - 6);
      m.beam('wood', [x, H * 0.4, D / 2 - 3], [x, 2.5, -D / 2 + 10], 1.2, 4.5, [1, 0, 0]);
      m.box('wood', 1.2, H * 0.3, 3.2, x * 0.92, 0, -D / 2 + 11);
      // Wide flat arm
      m.rbox('wood', 5.5, 0.9, D - 9, sx * (W / 2 - 2.75), armY, 4.3 - 0.5, 0.4);
      m.beam('wood', [x, armY - 5, D / 2 - 7.5], [x, armY - 0.1, D / 2 - 4.5], 1.2, 2.6, [1, 0, 0]);
    }
    // Seat slats along the sloping runners
    const slats = 7;
    for (let i = 0; i < slats; i++) {
      const t = (i + 0.5) / slats;
      const z = D / 2 - 3 + (-D / 2 + 10 - (D / 2 - 3)) * t;
      const y = H * 0.4 + (2.5 - H * 0.4) * t + 2.4;
      m.box('wood', 2 * sx0 + 1.2, 0.8, 2.6, 0, y, z);
    }
    // Fan back: slats lean back and spread toward the top
    const backN = 6;
    const yb = H * 0.18;
    for (let i = 0; i < backN; i++) {
      const f = (i + 0.5) / backN - 0.5;
      const topY = H - Math.abs(f) * H * 0.22;
      const bx = f * (2 * sx0 - 3);
      const tx = f * (W - 8);
      m.beam('wood', [bx, yb, -D / 2 + 9.5], [tx, topY, -D / 2 + 1], 3.2, 0.8, [1, 0, 0]);
    }
    m.box('wood', W - 9, 2.5, 1, 0, armY - 1.5, -D / 2 + 5.4);
    m.box('wood', 2 * sx0, 2.5, 1, 0, yb + 3, -D / 2 + 8.8);
  },
  draw: (s) => {
    const { W, D } = s;
    const sx0 = W / 2 - 4.5;
    s.poly(
      [
        [-W / 2 + 4, -D / 2],
        [W / 2 - 4, -D / 2],
        [sx0 + 0.6, -D / 2 + 9],
        [sx0 + 0.6, D / 2 - 1],
        [-sx0 - 0.6, D / 2 - 1],
        [-sx0 - 0.6, -D / 2 + 9],
      ],
      OUT,
    );
    for (const sx of [-1, 1]) s.rrect(sx < 0 ? -W / 2 : W / 2 - 5.5, -D / 2 + 9, sx < 0 ? -W / 2 + 5.5 : W / 2, D / 2 - 0.5, 0.6, OUT);
    for (let i = 1; i < 6; i++) {
      const f = i / 6 - 0.5;
      s.line(f * (2 * sx0 - 3), -D / 2 + 9.5, f * (W - 8), -D / 2 + 1, LINE.fine);
    }
    for (let i = 1; i < 7; i++) {
      const z = -D / 2 + 10 + ((D - 13) * i) / 7;
      s.line(-sx0, z, sx0, z, LINE.fine);
    }
  },
});

// ---------------------------------------------------------------------------
// Outdoor sofa

const OUTDOOR_SOFA: SofaOpts = { seats: 3, arms: 'track', armW: 3.4, back: 'cushion', legs: 'block', pillows: 2, frame: 'wood', seatTop: 17, armTop: 24 };
defineItem({
  id: 'furn-outdoor-sofa',
  name: 'Outdoor Sofa',
  category: CAT,
  width: 78,
  depth: 32,
  height: 30,
  slots: { frame: 'wood-teak', fabric: 'fabric-white', pillows: 'fabric-navy', legs: 'wood-teak' },
  keywords: ['patio sofa', 'deep seating', 'teak', 'couch', 'outdoor'],
  front: 'back',
  build: (m) => sofa3d(m, OUTDOOR_SOFA),
  draw: (s) => sofaSymbol(s, s.W, s.D, s.H, OUTDOOR_SOFA),
});

// ---------------------------------------------------------------------------
// Patio umbrella

defineItem({
  id: 'furn-patio-umbrella',
  name: 'Patio Umbrella (9\')',
  category: CAT,
  width: 108,
  depth: 108,
  height: 96,
  slots: { canopy: 'fabric-beige', pole: 'metal-aluminum', base: 'metal-black' },
  keywords: ['parasol', 'umbrella', 'shade', 'market umbrella'],
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    const R = Math.min(W, D) / 2;
    m.cyl('base', 8, 9.5, 2.5, 0, 0, 0, 24);
    m.cyl('pole', 0.8, 0.8, H - 3.5, 0, 2.5, 0, 12);
    const eave = H - R * 0.3;
    const outer: P2[] = [
      [R, eave],
      [R * 0.55, H - 7],
      [0.05, H - 1.2],
    ];
    m.lathe('canopy', shellProfile(outer.slice().reverse(), 0.35).map(([r, y]) => [r, y] as P2), 0, 0, 0, 8);
    for (let i = 0; i < 8; i++) {
      const a = (i / 8) * Math.PI * 2;
      m.rod('pole', [0, H - 10, 0], [Math.cos(a) * R * 0.96, eave - 0.3, Math.sin(a) * R * 0.96], 0.25, 5);
      m.rod('pole', [0, H - 22, 0], [Math.cos(a) * R * 0.45, H - 9, Math.sin(a) * R * 0.45], 0.2, 5);
    }
    m.sphere('pole', 1.3, 0, H - 1, 0, [1, 1, 1], 10);
    m.cyl('pole', 1.5, 1.5, 3, 0, H - 24, 0, 12);
  },
  draw: (s) => {
    const R = Math.min(s.W, s.D) / 2;
    const pts: P2[] = [];
    for (let i = 0; i < 8; i++) {
      const a = (i / 8) * Math.PI * 2;
      pts.push([(Math.cos(a) * s.W) / 2, (Math.sin(a) * s.D) / 2]);
    }
    s.poly(pts, { stroke: { ...LINE.outline, dash: [8, 4] } });
    for (const p of pts) s.line(0, 0, p[0], p[1], LINE.fine);
    s.circle(0, 0, Math.min(9.5, R * 0.18), { stroke: LINE.hidden });
    s.circle(0, 0, 1.2, { fill: FILL, stroke: LINE.outline });
  },
});

// ---------------------------------------------------------------------------
// Grill

defineItem({
  id: 'furn-grill',
  name: 'Gas Grill',
  category: CAT,
  width: 58,
  depth: 24,
  height: 46,
  slots: { body: 'metal-black', lid: 'metal-stainless', shelf: 'metal-stainless', trim: 'plastic-black', wheels: 'rubber-black' },
  keywords: ['bbq', 'barbecue', 'grill', 'cooking', 'propane'],
  build: (m) => {
    const { W, D, H } = m;
    const cw = W * 0.5;
    const fireY = H * 0.62;
    // Cart cabinet on legs and wheels
    m.box('body', cw, fireY - 9, D - 4, 0, 7, -1);
    for (const sx of [-1, 1]) m.box('lid', cw / 2 - 0.6, fireY - 11, 0.4, sx * (cw / 4), 8, D / 2 - 3);
    for (const sx of [-1, 1]) m.rod('shelf', [sx * 2.5, fireY - 6, D / 2 - 2], [sx * 2.5, 10, D / 2 - 2], 0.3, 6);
    for (const sx of [-1, 1]) {
      m.box('body', 1.5, 7, 1.5, sx * (cw / 2 - 1), 0, -D / 2 + 4);
      m.cyl('wheels', 3.5, 3.5, 1.6, sx * (cw / 2 - 0.5), 3.5 - 0.8, D / 2 - 6, 16, { rz: Math.PI / 2 });
    }
    // Firebox and control panel
    m.box('body', cw, 9, D - 3, 0, fireY - 2, -0.5);
    m.box('trim', cw, 3.5, 2, 0, fireY - 2, D / 2 - 2.5, { rx: -0.35 });
    for (let i = 0; i < 4; i++) m.cyl('lid', 0.8, 0.8, 1.2, -cw * 0.3 + (i * cw * 0.6) / 3, fireY - 0.8, D / 2 - 1.3, 12, { rx: Math.PI / 2 - 0.35 });
    // Lid: a half drum
    const r = D / 2 - 2.5;
    const rh = Math.max(2, H - (fireY + 7) - 0.4);
    const lid = new THREE.CylinderGeometry(r, r, cw - 0.4, 28, 1, false, 0, Math.PI);
    lid.rotateZ(Math.PI / 2);
    lid.scale(1, rh / r, 1);
    lid.translate(0, fireY + 7, -0.5);
    m.geo('lid', lid);
    m.box('lid', cw - 0.4, 0.3, 2 * r, 0, fireY + 7, -0.5);
    const hy = fireY + 7 + rh * 0.3;
    const hz = -0.5 + r * Math.cos(Math.asin(0.3)) + 1.6;
    m.rod('trim', [-cw * 0.32, hy, hz], [cw * 0.32, hy, hz], 0.45, 8);
    for (const sx of [-1, 1]) m.rod('lid', [sx * cw * 0.3, hy, hz - 2], [sx * cw * 0.3, hy, hz], 0.25, 6);
    // Side shelves
    const sw = (W - cw) / 2;
    for (const sx of [-1, 1]) {
      m.box('shelf', sw, 1, D - 6, sx * (cw / 2 + sw / 2), fireY + 5, -0.5);
      m.box('body', 1, 6, D - 8, sx * (cw / 2 + 0.5), fireY - 1, -0.5);
    }
  },
  draw: (s) => {
    const { W, D } = s;
    const cw = W * 0.5;
    for (const sx of [-1, 1]) s.rect(sx < 0 ? -W / 2 : cw / 2, -D / 2 + 2.5, sx < 0 ? -cw / 2 : W / 2, D / 2 - 3.5, { fill: FILL, stroke: LINE.detail });
    s.rect(-cw / 2, -D / 2 + 1, cw / 2, D / 2 - 1, OUT);
    s.line(-cw / 2, 0, cw / 2, 0, LINE.fine);
    s.rect(-cw * 0.32, D / 2 - 1, cw * 0.32, D / 2, { fill: FILL, stroke: LINE.detail });
  },
});

// ---------------------------------------------------------------------------
// Hot tub

function hotTubProps(app: App, o: PlacedObject): Field[] {
  return [{ kind: 'checkbox', label: 'Cover on', value: propOf(o, 'cover', false), set: (v) => setProp(app, o.id, 'cover', v) }];
}

defineItem({
  id: 'furn-hot-tub',
  name: 'Hot Tub',
  category: 'Outdoor/Pool & Spa',
  width: 84,
  depth: 84,
  height: 36,
  slots: { skirt: 'decking-composite-brown', shell: 'porcelain-white', water: 'water', trim: 'plastic-black', cover: 'paint-charcoal' },
  defaultProps: { cover: false },
  keywords: ['spa', 'jacuzzi', 'hot tub', 'whirlpool'],
  build: (m) => {
    const { W, D, H } = m;
    const covered = m.prop('cover', false);
    const rimH = 3;
    const skirtTop = covered ? H - 4 : H - rimH;
    const t = 4;
    m.rbox('skirt', W, skirtTop, t, 0, 0, -D / 2 + t / 2, 1.5);
    m.rbox('skirt', W, skirtTop, t, 0, 0, D / 2 - t / 2, 1.5);
    m.rbox('skirt', t, skirtTop, D - 2, -W / 2 + t / 2, 0, 0, 1.5);
    m.rbox('skirt', t, skirtTop, D - 2, W / 2 - t / 2, 0, 0, 1.5);
    if (covered) {
      m.rbox('cover', W, 4.2, D, 0, H - 4.2, 0, 3, { puff: 0.4 });
      m.box('trim', W - 1, 0.4, 0.6, 0, H - 0.6, 0);
      return;
    }
    const rim = 8;
    m.rbox('shell', W, rimH, rim, 0, H - rimH, -D / 2 + rim / 2, 1.2);
    m.rbox('shell', W, rimH, rim, 0, H - rimH, D / 2 - rim / 2, 1.2);
    m.rbox('shell', rim, rimH, D - 2 * rim + 2, -W / 2 + rim / 2, H - rimH, 0, 1.2);
    m.rbox('shell', rim, rimH, D - 2 * rim + 2, W / 2 - rim / 2, H - rimH, 0, 1.2);
    // Well: floor, seats, lounger, water
    const iw = W - 2 * rim;
    const id = D - 2 * rim;
    m.box('shell', iw, 1, id, 0, 6, 0);
    m.rbox('shell', iw, 12, 14, 0, 6, -id / 2 + 7, 2);
    m.rbox('shell', 14, 12, id - 14, -iw / 2 + 7, 6, 7, 2);
    m.rbox('shell', 20, 7, id - 14, iw / 2 - 10, 6, 7, 3);
    m.box('shell', iw, H - rimH - 6, 0.5, 0, 6, -id / 2 + 0.25);
    m.box('shell', iw, H - rimH - 6, 0.5, 0, 6, id / 2 - 0.25);
    m.box('shell', 0.5, H - rimH - 6, id, -iw / 2 + 0.25, 6, 0);
    m.box('shell', 0.5, H - rimH - 6, id, iw / 2 - 0.25, 6, 0);
    m.box('water', iw - 0.4, 0.3, id - 0.4, 0, H - 8, 0);
    for (const [x, z] of [
      [-W / 2 + rim / 2 + 1, -D / 2 + rim / 2 + 1],
      [W / 2 - rim / 2 - 1, -D / 2 + rim / 2 + 1],
    ])
      m.rbox('trim', 7, 2.4, 4, x, H - 0.8 - 2.4 + 1.2, z, 1, { ry: Math.atan2(-x, -z) });
  },
  draw: (s) => {
    const { W, D } = s;
    s.rrect(-W / 2, -D / 2, W / 2, D / 2, 8, OUT);
    if (s.prop('cover', false)) {
      s.rrect(-W / 2 + 1, -D / 2 + 1, W / 2 - 1, D / 2 - 1, 7, { stroke: LINE.fine });
      s.line(-W / 2 + 1, 0, W / 2 - 1, 0, LINE.detail);
      return;
    }
    const rim = 8;
    const iw = W / 2 - rim;
    const id = D / 2 - rim;
    s.rrect(-iw, -id, iw, id, 4, { fill: '#e9f2f5', stroke: LINE.detail });
    s.rrect(-iw + 0.5, -id + 0.5, iw - 0.5, -id + 14, 2, { stroke: LINE.fine });
    s.rrect(-iw + 0.5, -id + 14, -iw + 14, id - 0.5, 2, { stroke: LINE.fine });
    s.rrect(iw - 20, -id + 14, iw - 0.5, id - 0.5, 3, { stroke: LINE.fine });
    for (const [x, z] of [
      [-W / 2 + rim / 2 + 1, -D / 2 + rim / 2 + 1],
      [W / 2 - rim / 2 - 1, -D / 2 + rim / 2 + 1],
    ])
      s.circle(x, z, 2.5, { fill: SOFT_FILL, stroke: LINE.detail });
  },
  props: hotTubProps,
});

// ---------------------------------------------------------------------------
// Fire pit

defineItem({
  id: 'furn-fire-pit',
  name: 'Fire Pit',
  category: CAT,
  width: 42,
  depth: 42,
  height: 14,
  slots: { stone: 'stone-fieldstone', metal: 'metal-black', logs: 'bark-brown', flame: 'furn-flame' },
  defaultProps: { lit: true },
  keywords: ['firepit', 'fire ring', 'campfire', 'fire bowl', 'outdoor fireplace'],
  fit: true,
  build: (m) => {
    const R = 21;
    const ri = 14;
    const h = 10.5;
    m.lathe(
      'stone',
      [
        [ri, 0],
        [R, 0],
        [R, h - 1.6],
        [R + 0.6, h - 1.4],
        [R + 0.6, h],
        [ri - 0.6, h],
        [ri - 0.6, h - 1.4],
        [ri, h - 1.6],
        [ri, 0],
      ],
      0,
      0,
      0,
      36,
    );
    m.cyl('metal', ri, ri, 0.4, 0, 5, 0, 32);
    for (let i = 0; i < 3; i++) {
      const a = (i / 3) * Math.PI * 2;
      const c = Math.cos(a);
      const s = Math.sin(a);
      m.rod('logs', [c * 8, 6.2, s * 8], [-c * 3, 9, -s * 3], 1.5, 8);
    }
    if (m.prop('lit', true)) {
      const flames: [number, number, number, number][] = [
        [0, 0, 3.4, 7.5],
        [2.6, 1.2, 2.2, 5.5],
        [-2.2, 1.8, 2.4, 6],
        [0.6, -2.6, 2, 5],
      ];
      for (const [x, z, r, fh] of flames) m.cyl('flame', 0.05, r, fh, x, 14 - 7.5 + (7.5 - fh) * 0.4, z, 10);
    }
  },
  draw: (s) => {
    const { W, D } = s;
    const kx = W / 42;
    const kz = D / 42;
    s.ellipse(0, 0, W / 2, D / 2, OUT, 48);
    s.ellipse(0, 0, 14.6 * kx, 14.6 * kz, { fill: '#f2ede6', stroke: LINE.detail }, 40);
    for (let i = 0; i < 16; i++) {
      const a = (i / 16) * Math.PI * 2;
      s.line(Math.cos(a) * 14.6 * kx, Math.sin(a) * 14.6 * kz, Math.cos(a) * 21 * kx, Math.sin(a) * 21 * kz, LINE.fine);
    }
    for (let i = 0; i < 3; i++) {
      const a = (i / 3) * Math.PI * 2;
      s.line(Math.cos(a) * 8 * kx, Math.sin(a) * 8 * kz, -Math.cos(a) * 3 * kx, -Math.sin(a) * 3 * kz, LINE.detail);
    }
  },
  props: (app, o) => [{ kind: 'checkbox', label: 'Lit', value: propOf(o, 'lit', true), set: (v) => setProp(app, o.id, 'lit', v) }],
});

// ---------------------------------------------------------------------------
// Planters

function foliageMass(m: Model, slot: string, x0: number, x1: number, z0: number, z1: number, y0: number, y1: number, seed: number, flowers?: string): void {
  const rnd = rng(seed);
  const n = Math.max(6, Math.round(((x1 - x0) * (z1 - z0)) / 30));
  for (let i = 0; i < n; i++) {
    const x = x0 + rnd() * (x1 - x0);
    const z = z0 + rnd() * (z1 - z0);
    const r = 2.5 + rnd() * 2.5;
    const y = y0 + r * 0.6 + rnd() * Math.max(0, y1 - y0 - r * 1.6);
    m.blob(slot, r, x, y, z, [1, 0.85, 1], 1, { ry: rnd() * 3 });
    if (flowers && rnd() < 0.45) m.blob(flowers, 0.9 + rnd() * 0.6, x + (rnd() - 0.5) * r, y + r * 0.7, z + (rnd() - 0.5) * r, [1, 0.7, 1], 0);
  }
}

defineItem({
  id: 'furn-planter-box',
  name: 'Planter Box',
  category: CAT,
  width: 36,
  depth: 14,
  height: 24,
  slots: { box: 'wood-cedar', soil: 'dirt', foliage: 'foliage-green', flowers: 'foliage-flowering' },
  keywords: ['planter', 'flower box', 'garden', 'raised bed', 'plants'],
  fit: true,
  build: (m) => {
    const W = 36;
    const D = 14;
    const bh = 14;
    const t = 1;
    m.box('box', W, bh - 1, t, 0, 1, -D / 2 + t / 2);
    m.box('box', W, bh - 1, t, 0, 1, D / 2 - t / 2);
    m.box('box', t, bh - 1, D - 2 * t, -W / 2 + t / 2, 1, 0);
    m.box('box', t, bh - 1, D - 2 * t, W / 2 - t / 2, 1, 0);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.box('box', 2, 1, 2, sx * (W / 2 - 1.5), 0, sz * (D / 2 - 1.5));
    m.box('box', W + 0.01, 0.8, 2, 0, bh - 0.8, -D / 2 + 1);
    m.box('box', W + 0.01, 0.8, 2, 0, bh - 0.8, D / 2 - 1);
    m.box('soil', W - 2 * t, 0.5, D - 2 * t, 0, bh - 1.5, 0);
    foliageMass(m, 'foliage', -W / 2 + 4, W / 2 - 4, -D / 2 + 3.5, D / 2 - 3.5, bh - 1.5, 24, 21, 'flowers');
  },
  draw: (s) => {
    const { W, D } = s;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rect(-W / 2 + 1, -D / 2 + 1, W / 2 - 1, D / 2 - 1, { fill: PLANT_FILL, stroke: LINE.detail });
    // Evenly spaced shrubs along the box
    const n = Math.max(2, Math.round((W - 2) / Math.max(4, D - 2)));
    const pitch = (W - 2) / n;
    const r = Math.min(pitch / 2, D / 2 - 1) * 0.85;
    for (let i = 0; i < n; i++) {
      const x = -W / 2 + 1 + pitch * (i + 0.5);
      s.circle(x, 0, r, { fill: PLANT_FILL, stroke: LINE.plant });
      s.circle(x, 0, r * 0.35, { stroke: LINE.plant });
    }
  },
});

defineItem({
  id: 'furn-planter-square',
  name: 'Planter with Topiary',
  category: CAT,
  width: 20,
  depth: 20,
  height: 44,
  slots: { box: 'paint-charcoal', soil: 'dirt', trunk: 'bark-brown', foliage: 'foliage-dark', foliage2: 'foliage-green' },
  keywords: ['planter', 'topiary', 'boxwood', 'pot', 'entry', 'plants'],
  fit: true,
  build: (m) => {
    m.taper('box', 20, 20, 17, 17, 20, 0, 0, 0);
    // Lip around the top, soil just inside it
    for (const s of [-1, 1]) {
      m.box('box', 20.6, 1, 1.6, 0, 19.5, s * 9.5);
      m.box('box', 1.6, 1, 17.4, s * 9.5, 19.5, 0);
    }
    m.box('soil', 17.4, 0.1, 17.4, 0, 20.02, 0);
    m.cyl('trunk', 0.7, 0.9, 12, 0, 20, 0, 8);
    // Clipped boxwood ball: a core sphere covered in small faceted leaf clusters
    const rnd = rng(9);
    m.blob('foliage', 7.6, 0, 35.5, 0, [1, 1, 1], 1);
    for (let i = 0; i < 70; i++) {
      const u = rnd() * 2 - 1;
      const a = rnd() * Math.PI * 2;
      const c = Math.sqrt(1 - u * u);
      const r = 7.4;
      m.blob(i % 3 ? 'foliage' : 'foliage2', 1.6 + rnd() * 1.1, Math.cos(a) * c * r, 35.5 + u * r, Math.sin(a) * c * r, [1, 0.7, 1], 0, { ry: rnd() * 6, rx: rnd() * 2 });
    }
  },
  draw: (s) => {
    const { W, D } = s;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.ellipse(0, 0, W * 0.44, D * 0.44, { fill: PLANT_FILL, stroke: LINE.plant }, 28);
    s.ellipse(0, 0, W * 0.2, D * 0.2, { stroke: LINE.plant }, 16);
  },
});
