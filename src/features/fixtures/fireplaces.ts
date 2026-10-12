// Fireplaces: masonry (wall-backed, firebox + hearth + mantel, chimney
// through the floors and roof), zero-clearance with a stone surround, a
// wall-mounted linear gas fireplace, a corner fireplace and a freestanding
// wood stove with its stovepipe. Fireboxes glow (emissive flames and
// embers) and carry a warm point light that comes on with interior lights.

import { registerTextureGenerator, type Field, type LightSpec } from '../../core/registry';
import type { PlacedObject } from '../../core/model';
import { bool, defineFixture, num, str, FIREPLACES_LAYER, type FixtureDef } from './defs';
import { roundedRect, type P2, type Parts, type V3 } from './geom';
import { DETAIL, FINE, HIDDEN, OUTLINE, PAPER, INK } from './symbols';

const clamp = (v: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, v));
const BRICK_HATCH = { spacing: 4, angle: 45, color: '#b9aa98' };
const STONE_HATCH = { spacing: 3, angle: -45, color: '#c9c1b4' };

/** Where a fixture's flue goes: a masonry stack footprint, or a round pipe. */
export type Flue =
  | { kind: 'masonry'; footprint: P2[]; baseY: number; /** An exterior chimney: rises from the ground beside the house. */ fromGround?: boolean }
  | { kind: 'pipe'; x: number; z: number; r: number; baseY: number; mode: 'ceiling' | 'roof' };

/** Flue of a placed fixture in local coordinates (x across, z front), or null. */
export const flues = new Map<string, (o: PlacedObject) => Flue | null>();

// ---------------------------------------------------------------------------
// Fire

/** Deterministic 0..1 noise for varying flames. */
const hash = (i: number): number => {
  const x = Math.sin(i * 12.9898 + 4.1414) * 43758.5453;
  return x - Math.floor(x);
};

/**
 * A clump of flame: two crossed glowing cards textured with soft tongues of
 * fire (drawn additively, see Parts.card) and a brighter core card in front,
 * so it reads from the front and at an angle.
 */
function flame(m: Parts, x: number, y: number, z: number, h: number, w: number, turn = 0): void {
  m.card(x, y, z, w, h, Math.PI / 5 + turn, 'flame');
  m.card(x, y, z, w, h, -Math.PI / 5 + turn, 'flame');
  m.card(x, y + 0.2, z + 0.4, w * 0.6, h * 0.6, turn * 0.5, 'flameCore');
}

/** Soft tongues of fire (alpha) for the flame cards; params.core draws the bright yellow centre. */
registerTextureGenerator({
  id: 'fx-flame',
  generate(params) {
    const core = !!params.core;
    const W = 128;
    const H = 256;
    const c = document.createElement('canvas');
    c.width = W;
    c.height = H;
    const g = c.getContext('2d')!;
    g.globalCompositeOperation = 'lighter';
    g.filter = 'blur(3px)';
    // [centre x, height, half width] as fractions of the tile.
    const tongues: [number, number, number][] = core
      ? [
          [0.5, 0.62, 0.3],
          [0.38, 0.4, 0.18],
          [0.62, 0.45, 0.18],
        ]
      : [
          [0.5, 0.9, 0.26],
          [0.3, 0.66, 0.2],
          [0.7, 0.72, 0.2],
          [0.4, 0.5, 0.16],
          [0.6, 0.44, 0.16],
          [0.16, 0.36, 0.12],
          [0.84, 0.4, 0.12],
        ];
    for (const [cx, hgt, wid] of tongues) {
      const x = cx * W;
      const base = H * 0.96;
      const top = H * (0.97 - hgt);
      const hw = wid * W;
      const tall = base - top;
      g.beginPath();
      g.moveTo(x - hw * 0.15, base);
      g.bezierCurveTo(x - hw * 1.15, base - tall * 0.12, x - hw * 0.55, base - tall * 0.62, x + hw * 0.12, top);
      g.bezierCurveTo(x + hw * 0.5, base - tall * 0.5, x + hw * 1.15, base - tall * 0.16, x + hw * 0.15, base);
      g.closePath();
      const gr = g.createLinearGradient(0, base, 0, top);
      if (core) {
        gr.addColorStop(0, 'rgba(255, 252, 230, 0.9)');
        gr.addColorStop(0.45, 'rgba(255, 226, 130, 0.65)');
        gr.addColorStop(1, 'rgba(255, 150, 40, 0)');
      } else {
        gr.addColorStop(0, 'rgba(255, 196, 90, 0.75)');
        gr.addColorStop(0.3, 'rgba(255, 138, 36, 0.6)');
        gr.addColorStop(0.7, 'rgba(226, 74, 18, 0.32)');
        gr.addColorStop(1, 'rgba(150, 30, 8, 0)');
      }
      g.fillStyle = gr;
      g.fill();
    }
    return c;
  },
});

/** Logs on a grate with embers and (when lit) flames, centered at `at` (on the firebox floor). */
export function fire(m: Parts, at: V3, w: number, d: number, lit: boolean, h = 24): void {
  const [x, y, z] = at;
  const lw = Math.min(w * 0.72, 30);
  // Grate (andirons).
  for (const s of [-1, 1]) {
    const gx = x + s * lw * 0.32;
    m.rod([gx, y + 1.3, z - d * 0.3], [gx, y + 1.3, z + d * 0.28], 0.35, 'grate', 8);
    m.rod([gx, y, z - d * 0.25], [gx, y + 1.3, z - d * 0.25], 0.3, 'grate', 6);
    m.rod([gx, y, z + d * 0.22], [gx, y + 1.3, z + d * 0.22], 0.3, 'grate', 6);
    m.rod([gx, y + 1.3, z + d * 0.28], [gx, y + 4.2, z + d * 0.3], 0.35, 'grate', 8);
  }
  // Embers under the grate.
  m.span(x - lw * 0.42, x + lw * 0.42, y + 0.05, y + 0.45, z - d * 0.26, z + d * 0.2, lit ? 'embers' : 'grate');
  // Logs: two side by side and one across them.
  const r = Math.min(1.9, d * 0.12);
  m.rod([x - lw / 2, y + 1.3 + r, z - r * 1.1], [x + lw / 2, y + 1.3 + r, z - r * 1.2], r, 'logs', 10);
  m.rod([x - lw / 2 + 1, y + 1.3 + r, z + r * 1.1], [x + lw / 2 - 1.5, y + 1.3 + r, z + r], r * 0.92, 'logs', 10);
  m.rod([x - lw * 0.38, y + 1.3 + r * 2.6, z + r * 0.2], [x + lw * 0.34, y + 1.3 + r * 2.7, z - r * 0.5], r * 0.85, 'logs', 10);
  if (!lit) return;
  // Glowing undersides.
  m.span(x - lw * 0.4, x + lw * 0.4, y + 1.35, y + 1.6, z - r * 1.6, z + r * 1.6, 'embers');
  // Clumps of flame rising between the logs (tallest in the middle), and low licks along the front log.
  const fy = y + 1.3 + r * 1.2;
  const tall = Math.min(16, h * 0.48, d * 1.2);
  const n = Math.max(2, Math.round(lw / 9));
  const cw = ((lw * 0.84) / n) * 1.7;
  for (let i = 0; i < n; i++) {
    const t = (i + 0.5) / n;
    const fx = x - lw * 0.42 + lw * 0.84 * t + (hash(i) - 0.5) * 1.2;
    const middle = 1 - Math.abs(t - 0.5) * 1.2;
    flame(m, fx, fy, z + (hash(i + 11) - 0.5) * r, tall * (0.62 + 0.38 * middle) * (0.85 + 0.3 * hash(i + 7)), cw, (hash(i + 5) - 0.5) * 0.3);
  }
  m.card(x, y + 1.3 + r * 2.2, z + r * 1.3, lw * 0.82, tall * 0.32, 0, 'flame');
}

/** A row of flames over a bed of glass media (linear gas fireplaces). */
function gasBurner(m: Parts, at: V3, len: number, depth: number, lit: boolean): void {
  const [x, y, z] = at;
  m.span(x - len / 2, x + len / 2, y, y + 0.6, z - depth / 2, z + depth / 2, 'grate');
  const rows = 2;
  const per = Math.max(6, Math.round(len / 2.4));
  for (let r = 0; r < rows; r++)
    for (let i = 0; i < per; i++) {
      const px = x - len / 2 + 1 + ((len - 2) * (i + (r ? 0.5 : 0))) / per;
      m.sphere(0.65, px, y + 0.85, z + (r - 0.5) * depth * 0.45, 'media', 8);
    }
  if (!lit) return;
  // A row of low, even flames along the burner.
  const n = Math.max(3, Math.round(len / 9));
  const cw = ((len - 3) / n) * 1.6;
  for (let i = 0; i < n; i++) {
    const fx = x - len / 2 + 1.5 + ((len - 3) * (i + 0.5)) / n + (hash(i) - 0.5);
    flame(m, fx, y + 0.8, z + (hash(i + 9) - 0.5) * depth * 0.3, 6 + 3 * hash(i + 4), cw, (hash(i + 6) - 0.5) * 0.2);
  }
}

// ---------------------------------------------------------------------------
// Fireplace body with a firebox notch

interface Firebox {
  w: number;
  h: number;
  d: number;
  /** Height of the firebox floor. */
  y: number;
}

interface Face {
  c: P2;
  u: P2;
  /** Outward normal. */
  n: P2;
  len: number;
}

function faceOf(base: P2[], edge: number): Face {
  const a = base[edge];
  const b = base[(edge + 1) % base.length];
  const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
  const u: P2 = [(b[0] - a[0]) / len, (b[1] - a[1]) / len];
  const c: P2 = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
  let cx = 0;
  let cz = 0;
  for (const p of base) {
    cx += p[0] / base.length;
    cz += p[1] / base.length;
  }
  let n: P2 = [-u[1], u[0]];
  if (n[0] * (c[0] - cx) + n[1] * (c[1] - cz) < 0) n = [u[1], -u[0]];
  return { c, u, n, len };
}

const pt = (f: Face, along: number, out: number): P2 => [f.c[0] + f.u[0] * along + f.n[0] * out, f.c[1] + f.u[1] * along + f.n[1] * out];

function cavity(f: Face, fb: Firebox, t = 0): P2[] {
  return [pt(f, -(fb.w / 2 + t), 0), pt(f, -(fb.w * 0.33 + t), -(fb.d + t)), pt(f, fb.w * 0.33 + t, -(fb.d + t)), pt(f, fb.w / 2 + t, 0)];
}

/** The body outline with the firebox notch spliced into face edge `edge`. */
export function notched(base: P2[], edge: number, fb: Firebox, t = 0): P2[] {
  const f = faceOf(base, edge);
  return [...base.slice(0, edge + 1), ...cavity(f, fb, t), ...base.slice(edge + 1)];
}

/**
 * A solid fireplace body (footprint `base`, 0..H) with a firebox cut into
 * the face edge `edge`, lined with firebrick. Returns the face frame.
 */
function fireplaceBody(m: Parts, base: P2[], edge: number, fb: Firebox, H: number, slot = 'masonry'): Face {
  const f = faceOf(base, edge);
  const t = 1.5;
  const hole = cavity(f, fb);
  const liner = [...cavity(f, fb, t), ...[...hole].reverse()];
  const y0 = Math.max(0.5, fb.y);
  m.prismY(base, 0, y0 - 0.5, slot);
  m.prismY(notched(base, edge, fb), y0 - 0.5, y0, slot);
  m.prismY(hole, y0 - 0.5, y0, 'firebox');
  m.prismY(notched(base, edge, fb, t), y0, y0 + fb.h, slot);
  m.prismY(liner, y0, y0 + fb.h, 'firebox');
  m.prismY(hole, y0 + fb.h - 0.6, y0 + fb.h, 'firebox');
  if (H > y0 + fb.h + 0.01) m.prismY(base, y0 + fb.h, H, slot);
  return f;
}

/** Face-frame rotation (local +Z onto the outward normal). */
const faceRot = (f: Face): number => Math.atan2(f.n[0], f.n[1]);

function mantelShelf(m: Parts, f: Face, width: number, y: number, depth = 8, thick = 2.5): void {
  m.within([f.c[0], 0, f.c[1]], faceRot(f), () => {
    m.span(-width / 2, width / 2, y - thick, y, 0, depth, 'mantel');
    for (const s of [-1, 1]) m.span(s * (width / 2 - 4) - 1.2, s * (width / 2 - 4) + 1.2, y - 8, y - 2.5, 0, depth * 0.6, 'mantel');
  });
}

function surround(m: Parts, f: Face, fb: Firebox, band: number): void {
  m.within([f.c[0], 0, f.c[1]], faceRot(f), () => {
    const y0 = fb.y;
    const y1 = fb.y + fb.h;
    m.span(-fb.w / 2 - band, -fb.w / 2, y0, y1 + band, 0, 0.75, 'surround');
    m.span(fb.w / 2, fb.w / 2 + band, y0, y1 + band, 0, 0.75, 'surround');
    m.span(-fb.w / 2, fb.w / 2, y1, y1 + band, 0, 0.75, 'surround');
  });
}

// ---------------------------------------------------------------------------
// Masonry fireplace

export interface MasonryDims {
  W: number;
  D: number;
  H: number;
  hearthD: number;
  bodyD: number;
  zFront: number;
  fb: Firebox;
  hearthH: number;
  hearthW: number;
  mantel: boolean;
  mantelY: number;
  surround: boolean;
}

export function masonryDims(o: PlacedObject): MasonryDims {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const hearthD = clamp(num(o, 'hearthDepth', 18), 0, Math.max(0, D - 14));
  const bodyD = D - hearthD;
  const zFront = -D / 2 + bodyD;
  const hearthH = clamp(num(o, 'hearthHeight', 1), 0, 24);
  const fbW = clamp(num(o, 'fireboxWidth', 36), 12, W - 8);
  const fbH = clamp(num(o, 'fireboxHeight', 29), 10, Math.max(10, H - hearthH - 12));
  const fbD = clamp(bodyD - 6, 8, 20);
  const y = Math.max(1, hearthH);
  return {
    W,
    D,
    H,
    hearthD,
    bodyD,
    zFront,
    fb: { w: fbW, h: fbH, d: fbD, y },
    hearthH,
    hearthW: hearthH > 4 ? W : Math.min(W, fbW + 24),
    mantel: bool(o, 'mantel', true),
    mantelY: clamp(num(o, 'mantelHeight', 54), y + fbH + 6, H),
    surround: bool(o, 'surround', false),
  };
}

const masonryBase = (k: MasonryDims): P2[] => [
  [-k.W / 2, -k.D / 2],
  [k.W / 2, -k.D / 2],
  [k.W / 2, k.zFront],
  [-k.W / 2, k.zFront],
];

const FIRE_SLOTS = {
  masonry: 'brick-red',
  firebox: 'fx-firebrick',
  hearth: 'stone-slate',
  mantel: 'wood-walnut',
  surround: 'stone-marble-white',
  grate: 'metal-iron',
  logs: 'fx-logs',
  embers: 'fx-embers',
  flame: 'fx-flame',
  flameCore: 'fx-flame-core',
  crown: 'concrete',
  flue: 'tile-terracotta',
};

function chimneyFields(o: PlacedObject, edit: (fn: (x: PlacedObject) => void) => void, defW = 30, defD = 20, exterior = false): Field[] {
  return [
    {
      kind: 'select',
      label: 'Chimney',
      value: str(o, 'chimney', 'auto', exterior ? CHIMNEY_POS : (['auto', 'none'] as const)),
      options: [
        { value: 'auto', label: 'Through floors and roof' },
        ...(exterior ? [{ value: 'exterior', label: 'On the exterior face' }] : []),
        { value: 'none', label: 'None' },
      ],
      set: (v) => edit((x) => (x.props = { ...x.props, chimney: v })),
    },
    { kind: 'length', label: 'Chimney width', value: num(o, 'chimneyWidth', defW), min: 12, set: (v) => edit((x) => (x.props = { ...x.props, chimneyWidth: v })) },
    { kind: 'length', label: 'Chimney depth', value: num(o, 'chimneyDepth', defD), min: 12, set: (v) => edit((x) => (x.props = { ...x.props, chimneyDepth: v })) },
  ];
}

function fireField(o: PlacedObject, edit: (fn: (x: PlacedObject) => void) => void): Field {
  return { kind: 'checkbox', label: 'Fire lit', value: bool(o, 'fire', true), set: (v) => edit((x) => (x.props = { ...x.props, fire: v })) };
}

const ceilingField = (o: PlacedObject, edit: (fn: (x: PlacedObject) => void) => void): Field => ({
  kind: 'checkbox',
  label: 'Extend to ceiling',
  value: bool(o, 'toCeiling', true),
  set: (v) => edit((x) => (x.props = { ...x.props, toCeiling: v })),
});

const CHIMNEY_POS = ['auto', 'exterior', 'none'] as const;

const masonry: FixtureDef = defineFixture({
  id: 'fx-fireplace-masonry',
  name: 'Fireplace, Masonry',
  category: 'Fireplaces',
  width: 60,
  depth: 38,
  height: 96,
  layer: FIREPLACES_LAYER,
  slots: FIRE_SLOTS,
  // _wall: a new fireplace dropped against a wall is built into it (index.ts; never saved).
  defaultProps: { hearthDepth: 18, hearthHeight: 1, fireboxWidth: 36, fireboxHeight: 29, mantel: true, mantelHeight: 54, surround: false, chimney: 'auto', chimneyWidth: 30, chimneyDepth: 20, fire: true, toCeiling: true, _wall: true },
  keywords: ['fireplace', 'masonry', 'brick', 'chimney', 'hearth', 'mantel', 'wood burning'],
  fx: { family: 'fireplace', variant: 'Masonry', kind: 'Fireplace', frontSlot: 'hearth', cost: 9000, chimney: 'masonry', toCeiling: true, spec: 'Masonry fireplace with brick chimney' },
  draw: (p, o) => {
    const k = masonryDims(o);
    const base = masonryBase(k);
    const f = faceOf(base, 2);
    if (k.hearthD > 0) p.rect(-k.hearthW / 2, k.zFront, k.hearthW / 2, k.D / 2, { stroke: { color: INK, width: 0.9 }, fill: PAPER, hatch: STONE_HATCH });
    p.poly(notched(base, 2, k.fb), { stroke: { color: INK, width: 1.1 }, fill: PAPER, hatch: BRICK_HATCH });
    p.poly(cavity(f, k.fb), { stroke: DETAIL.stroke, fill: '#ece7df' });
    if (k.mantel) p.rect(-Math.min(k.W, k.fb.w + 26) / 2, k.zFront, Math.min(k.W, k.fb.w + 26) / 2, k.zFront + 8, HIDDEN);
  },
  build: (m, o) => {
    const k = masonryDims(o);
    const f = fireplaceBody(m, masonryBase(k), 2, k.fb, k.H);
    if (k.hearthD > 0) m.span(-k.hearthW / 2, k.hearthW / 2, 0, Math.max(1, k.hearthH), k.zFront, k.D / 2, 'hearth');
    if (k.surround) surround(m, f, k.fb, 6);
    if (k.mantel) mantelShelf(m, f, Math.min(k.W, k.fb.w + 26), k.mantelY);
    m.within([f.c[0], 0, f.c[1]], 0, () => fire(m, [0, k.fb.y, -k.fb.d * 0.48], k.fb.w, k.fb.d, bool(o, 'fire', true), k.fb.h));
  },
  lights: (o): LightSpec[] => {
    if (!bool(o, 'fire', true)) return [];
    const k = masonryDims(o);
    return [{ type: 'point', position: [0, k.fb.y + k.fb.h * 0.35, k.zFront + 4], lumens: 650, color: '#ff9b4d' }];
  },
  fields: (_app, o, edit) => {
    const k = masonryDims(o);
    return [
      ceilingField(o, edit),
      { kind: 'length', label: 'Firebox width', value: k.fb.w, min: 12, set: (v) => edit((x) => (x.props = { ...x.props, fireboxWidth: v })) },
      { kind: 'length', label: 'Firebox height', value: k.fb.h, min: 10, set: (v) => edit((x) => (x.props = { ...x.props, fireboxHeight: v })) },
      {
        kind: 'length',
        label: 'Hearth depth',
        value: k.hearthD,
        min: 0,
        // The body stays against the wall: the footprint grows or shrinks at the front.
        set: (v) =>
          edit((x) => {
            const old = masonryDims(x).hearthD;
            const nv = Math.max(0, v);
            x.depth = Math.max(14, x.depth + nv - old);
            const dz = (nv - old) / 2;
            x.x += -Math.sin(x.rotation) * dz;
            x.y += Math.cos(x.rotation) * dz;
            x.props = { ...x.props, hearthDepth: nv };
          }),
      },
      { kind: 'length', label: 'Hearth height', value: k.hearthH, min: 0, set: (v) => edit((x) => (x.props = { ...x.props, hearthHeight: v })) },
      { kind: 'checkbox', label: 'Mantel', value: k.mantel, set: (v) => edit((x) => (x.props = { ...x.props, mantel: v })) },
      { kind: 'length', label: 'Mantel height', value: k.mantelY, min: 24, set: (v) => edit((x) => (x.props = { ...x.props, mantelHeight: v })) },
      { kind: 'checkbox', label: 'Stone surround', value: k.surround, set: (v) => edit((x) => (x.props = { ...x.props, surround: v })) },
      fireField(o, edit),
      ...chimneyFields(o, edit, 30, 20, true),
    ];
  },
});

flues.set(masonry.id, (o) => {
  const pos = str(o, 'chimney', 'auto', CHIMNEY_POS);
  if (pos === 'none') return null;
  const k = masonryDims(o);
  const cw = clamp(num(o, 'chimneyWidth', 30), 12, k.W);
  if (pos === 'exterior') {
    // Behind the fireplace's back (outside the wall it is built into), from the ground up.
    const cd = clamp(num(o, 'chimneyDepth', 20), 12, 48);
    return {
      kind: 'masonry',
      baseY: 0,
      fromGround: true,
      footprint: [
        [-cw / 2, -k.D / 2 - cd],
        [cw / 2, -k.D / 2 - cd],
        [cw / 2, -k.D / 2],
        [-cw / 2, -k.D / 2],
      ],
    };
  }
  const cd = clamp(num(o, 'chimneyDepth', 20), 12, k.bodyD);
  return {
    kind: 'masonry',
    baseY: o.height,
    footprint: [
      [-cw / 2, -k.D / 2],
      [cw / 2, -k.D / 2],
      [cw / 2, -k.D / 2 + cd],
      [-cw / 2, -k.D / 2 + cd],
    ],
  };
});

// ---------------------------------------------------------------------------
// Corner fireplace (walls behind and to the left; mirror for the other corner)

function cornerBase(W: number, D: number): P2[] {
  const leg = Math.min(W, D) * 0.34;
  return [
    [-W / 2, -D / 2],
    [W / 2, -D / 2],
    [W / 2, -D / 2 + leg],
    [-W / 2 + leg, D / 2],
    [-W / 2, D / 2],
  ];
}

function cornerFirebox(o: PlacedObject): Firebox {
  const f = faceOf(cornerBase(o.width, o.depth), 2);
  return { w: clamp(num(o, 'fireboxWidth', 28), 12, f.len - 6), h: clamp(num(o, 'fireboxHeight', 24), 10, o.height - 30), d: Math.min(16, Math.min(o.width, o.depth) * 0.3), y: 12 };
}

const corner = defineFixture({
  id: 'fx-fireplace-corner',
  name: 'Fireplace, Corner',
  category: 'Fireplaces',
  width: 48,
  depth: 48,
  height: 96,
  layer: FIREPLACES_LAYER,
  slots: { ...FIRE_SLOTS, masonry: 'stone-fieldstone', hearth: 'stone-slate' },
  defaultProps: { fireboxWidth: 28, fireboxHeight: 24, mantel: true, chimney: 'auto', chimneyWidth: 24, chimneyDepth: 24, fire: true, toCeiling: true },
  keywords: ['fireplace', 'corner', 'stone', 'chimney', 'kiva', 'wood burning'],
  fx: { family: 'fireplace', variant: 'Corner', kind: 'Fireplace', frontSlot: 'hearth', cost: 8000, chimney: 'masonry', toCeiling: true, spec: 'Stone corner fireplace with chimney' },
  draw: (p, o) => {
    const base = cornerBase(p.w, p.d);
    const fb = cornerFirebox(o);
    const f = faceOf(base, 2);
    p.poly([base[2], [p.w / 2, p.d / 2], base[3]], { stroke: { color: INK, width: 0.9 }, fill: PAPER, hatch: STONE_HATCH });
    p.poly(notched(base, 2, fb), { stroke: { color: INK, width: 1.1 }, fill: PAPER, hatch: BRICK_HATCH });
    p.poly(cavity(f, fb), { stroke: DETAIL.stroke, fill: '#ece7df' });
  },
  build: (m, o) => {
    const base = cornerBase(o.width, o.depth);
    const fb = cornerFirebox(o);
    const f = fireplaceBody(m, base, 2, fb, o.height);
    m.prismY([base[2], [o.width / 2, o.depth / 2], base[3]], 0, 1, 'hearth');
    // A raised ledge under the opening.
    m.within([f.c[0], 0, f.c[1]], faceRot(f), () => m.span(-fb.w / 2 - 4, fb.w / 2 + 4, fb.y - 1.5, fb.y, 0, 2, 'hearth'));
    // The shelf is inset at its ends so it stays inside the walls of the corner.
    if (bool(o, 'mantel', true)) mantelShelf(m, f, f.len - 13, Math.min(o.height - 1, fb.y + fb.h + 14), 6);
    m.within([f.c[0], 0, f.c[1]], faceRot(f), () => fire(m, [0, fb.y, -fb.d * 0.48], fb.w, fb.d, bool(o, 'fire', true), fb.h));
  },
  lights: (o): LightSpec[] => {
    if (!bool(o, 'fire', true)) return [];
    const f = faceOf(cornerBase(o.width, o.depth), 2);
    const fb = cornerFirebox(o);
    return [{ type: 'point', position: [f.c[0] + f.n[0] * 5, fb.y + fb.h * 0.35, f.c[1] + f.n[1] * 5], lumens: 550, color: '#ff9b4d' }];
  },
  fields: (_app, o, edit) => [
    ceilingField(o, edit),
    { kind: 'length', label: 'Firebox width', value: cornerFirebox(o).w, min: 12, set: (v) => edit((x) => (x.props = { ...x.props, fireboxWidth: v })) },
    { kind: 'length', label: 'Firebox height', value: cornerFirebox(o).h, min: 10, set: (v) => edit((x) => (x.props = { ...x.props, fireboxHeight: v })) },
    { kind: 'checkbox', label: 'Mantel', value: bool(o, 'mantel', true), set: (v) => edit((x) => (x.props = { ...x.props, mantel: v })) },
    { kind: 'info', label: 'Corner', value: o.mirrored ? 'Walls behind and to the right' : 'Walls behind and to the left (Mirrored swaps)' },
    fireField(o, edit),
    ...chimneyFields(o, edit, 24, 24),
  ],
});

flues.set(corner.id, (o) => {
  if (str(o, 'chimney', 'auto', ['auto', 'none'] as const) === 'none') return null;
  const W = o.width;
  const D = o.depth;
  const cw = clamp(num(o, 'chimneyWidth', 24), 12, W * 0.6);
  const cd = clamp(num(o, 'chimneyDepth', 24), 12, D * 0.6);
  return {
    kind: 'masonry',
    baseY: o.height,
    footprint: [
      [-W / 2, -D / 2],
      [-W / 2 + cw, -D / 2],
      [-W / 2 + cw, -D / 2 + cd],
      [-W / 2, -D / 2 + cd],
    ],
  };
});

// ---------------------------------------------------------------------------
// Zero-clearance fireplace with surround, raised hearth and mantel

function zcDims(o: PlacedObject): { W: number; D: number; H: number; zFace: number; fb: Firebox; bench: number } {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const shelf = Math.min(8, D * 0.3);
  const zFace = D / 2 - shelf;
  const bench = clamp(num(o, 'hearthHeight', 14), 0, H - 30);
  const fbW = clamp(num(o, 'fireboxWidth', 36), 16, W - 10);
  const fbH = clamp(num(o, 'fireboxHeight', 24), 12, H - bench - 10);
  return { W, D, H, zFace, fb: { w: fbW, h: fbH, d: Math.min(14, zFace + D / 2 - 4), y: bench + 2 }, bench };
}

defineFixture({
  id: 'fx-fireplace-zero-clearance',
  name: 'Fireplace, Zero-Clearance 42"',
  category: 'Fireplaces',
  width: 56,
  depth: 28,
  height: 58,
  layer: FIREPLACES_LAYER,
  slots: { ...FIRE_SLOTS, chase: 'paint-white', surround: 'stone-ledgestone', hearth: 'stone-slate', unit: 'metal-black', glass: 'fx-fireplace-glass' },
  defaultProps: { hearthHeight: 14, fireboxWidth: 36, fireboxHeight: 24, fire: true },
  keywords: ['fireplace', 'zero clearance', 'prefab', 'insert', 'gas', 'surround', 'mantel', 'hearth'],
  fx: { family: 'fireplace', variant: 'Zero-clearance 42"', kind: 'Fireplace', frontSlot: 'mantel', cost: 5500, spec: 'Factory-built firebox, stone surround, raised hearth, mantel' },
  draw: (p, o) => {
    const k = zcDims(o);
    const base: P2[] = [
      [-p.w / 2, -p.d / 2],
      [p.w / 2, -p.d / 2],
      [p.w / 2, k.zFace],
      [-p.w / 2, k.zFace],
    ];
    const f = faceOf(base, 2);
    if (k.bench > 0) p.rect(-p.w / 2, k.zFace, p.w / 2, p.d / 2, { stroke: { color: INK, width: 0.9 }, fill: PAPER, hatch: STONE_HATCH });
    else p.rect(-p.w / 2, k.zFace, p.w / 2, p.d / 2, HIDDEN);
    p.poly(notched(base, 2, k.fb), OUTLINE);
    p.poly(cavity(f, k.fb), { stroke: DETAIL.stroke, fill: '#ece7df' });
    p.line([-k.fb.w / 2 - 2, k.zFace + 0.6], [k.fb.w / 2 + 2, k.zFace + 0.6], DETAIL);
  },
  build: (m, o) => {
    const k = zcDims(o);
    const base: P2[] = [
      [-k.W / 2, -k.D / 2],
      [k.W / 2, -k.D / 2],
      [k.W / 2, k.zFace],
      [-k.W / 2, k.zFace],
    ];
    const mantelTop = k.H;
    const f = fireplaceBody(m, base, 2, k.fb, k.H, 'chase');
    // Raised hearth bench.
    if (k.bench > 0) m.span(-k.W / 2, k.W / 2, 0, k.bench, k.zFace, k.D / 2, 'hearth');
    // Stone surround across the face, the unit's black frame and glass.
    const sy0 = k.bench;
    const sy1 = mantelTop - 3.5;
    const fx = k.fb.w / 2 + 2;
    const fy0 = k.fb.y - 2;
    const fy1 = k.fb.y + k.fb.h + 2;
    m.span(-k.W / 2, -fx, sy0, sy1, k.zFace, k.zFace + 1, 'surround');
    m.span(fx, k.W / 2, sy0, sy1, k.zFace, k.zFace + 1, 'surround');
    m.span(-fx, fx, fy1, sy1, k.zFace, k.zFace + 1, 'surround');
    if (fy0 > sy0) m.span(-fx, fx, sy0, fy0, k.zFace, k.zFace + 1, 'surround');
    m.prismZ(roundedRect(2 * fx, fy1 - fy0, 0.3, 2, 0, (fy0 + fy1) / 2), k.zFace, k.zFace + 0.6, 'unit', { holes: [roundedRect(k.fb.w, k.fb.h, 0.2, 2, 0, k.fb.y + k.fb.h / 2)] });
    m.span(-k.fb.w / 2, k.fb.w / 2, k.fb.y, k.fb.y + k.fb.h, k.zFace - 0.4, k.zFace - 0.25, 'glass');
    // Louvers under the glass.
    for (let i = 0; i < 3; i++) m.span(-k.fb.w / 2 + 2, k.fb.w / 2 - 2, fy0 + 0.3 + i * 0.5, fy0 + 0.55 + i * 0.5, k.zFace + 0.6, k.zFace + 0.7, 'grate');
    mantelShelf(m, { ...f, c: [0, k.zFace + 1] }, k.W, mantelTop, k.D / 2 - k.zFace - 1, 3.5);
    m.within([0, 0, k.zFace], 0, () => fire(m, [0, k.fb.y, -k.fb.d * 0.5], k.fb.w, k.fb.d, bool(o, 'fire', true), k.fb.h));
  },
  lights: (o): LightSpec[] => {
    if (!bool(o, 'fire', true)) return [];
    const k = zcDims(o);
    return [{ type: 'point', position: [0, k.fb.y + k.fb.h * 0.4, k.D / 2 + 3], lumens: 500, color: '#ff9b4d' }];
  },
  fields: (_app, o, edit) => {
    const k = zcDims(o);
    return [
      { kind: 'length', label: 'Hearth height', value: k.bench, min: 0, set: (v) => edit((x) => (x.props = { ...x.props, hearthHeight: v })) },
      { kind: 'length', label: 'Firebox width', value: k.fb.w, min: 16, set: (v) => edit((x) => (x.props = { ...x.props, fireboxWidth: v })) },
      { kind: 'length', label: 'Firebox height', value: k.fb.h, min: 12, set: (v) => edit((x) => (x.props = { ...x.props, fireboxHeight: v })) },
      fireField(o, edit),
    ];
  },
});

// ---------------------------------------------------------------------------
// Linear gas fireplace (wall-mounted)

defineFixture({
  id: 'fx-fireplace-linear-60',
  name: 'Fireplace, Linear Gas 60"',
  category: 'Fireplaces',
  width: 60,
  depth: 10,
  height: 22,
  elevation: 36,
  mount: 'wall',
  layer: FIREPLACES_LAYER,
  slots: { unit: 'metal-black', glass: 'fx-fireplace-glass', liner: 'fx-glass-ceramic', media: 'glass-clear', grate: 'metal-black', flame: 'fx-flame', flameCore: 'fx-flame-core' },
  defaultProps: { fire: true },
  keywords: ['fireplace', 'linear', 'gas', 'modern', 'wall mount', 'contemporary', 'electric'],
  fx: { family: 'fireplace', variant: 'Linear gas 60"', kind: 'Fireplace', frontSlot: 'glass', cost: 4200, spec: 'Direct-vent linear gas fireplace, glass media' },
  draw: (p) => {
    p.rect(-p.w / 2, -p.d / 2, p.w / 2, p.d / 2, OUTLINE);
    p.line([-p.w / 2 + 2, p.d / 2 - 0.9], [p.w / 2 - 2, p.d / 2 - 0.9], DETAIL);
    p.rect(-p.w / 2 + 3, -p.d / 2 + 3, p.w / 2 - 3, p.d / 2 - 2, FINE);
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const H = o.height;
    const fr = Math.min(2, H * 0.1);
    const zf = D / 2;
    // Box open at the front: back, top, bottom, sides; glossy black liner.
    m.span(-W / 2, W / 2, 0, H, -D / 2, -D / 2 + 1, 'unit');
    m.span(-W / 2, W / 2, 0, fr, -D / 2, zf - 0.6, 'unit');
    m.span(-W / 2, W / 2, H - fr, H, -D / 2, zf - 0.6, 'unit');
    m.span(-W / 2, -W / 2 + fr, fr, H - fr, -D / 2, zf - 0.6, 'unit');
    m.span(W / 2 - fr, W / 2, fr, H - fr, -D / 2, zf - 0.6, 'unit');
    m.span(-W / 2 + fr, W / 2 - fr, fr, H - fr, -D / 2 + 1, -D / 2 + 1.3, 'liner');
    m.prismZ(roundedRect(W, H, 0.4, 2, 0, H / 2), zf - 0.6, zf, 'unit', { holes: [roundedRect(W - 2 * fr - 1, H - 2 * fr - 1.5, 0.2, 2, 0, H / 2 + 0.25)] });
    m.span(-W / 2 + fr, W / 2 - fr, fr, H - fr, zf - 0.9, zf - 0.7, 'glass');
    // Vent slot along the top.
    m.span(-W / 2 + 3, W / 2 - 3, H - fr * 0.7, H - fr * 0.3, zf - 0.01, zf + 0.05, 'grate');
    gasBurner(m, [0, fr, (-D / 2 + 1.3 + zf - 0.9) / 2], W - 2 * fr - 4, Math.min(5, D - 3), bool(o, 'fire', true));
  },
  lights: (o): LightSpec[] => (bool(o, 'fire', true) ? [{ type: 'point', position: [0, o.height * 0.45, o.depth / 2 + 4], lumens: 450, color: '#ffa458' }] : []),
  fields: (_app, o, edit) => [fireField(o, edit)],
});

// ---------------------------------------------------------------------------
// Freestanding wood stove on a hearth pad, with stovepipe

export function stoveDims(o: PlacedObject): { W: number; D: number; H: number; pad: number; sw: number; sd: number; z0: number; z1: number; legs: number } {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const pad = bool(o, 'pad', true) ? 0.75 : 0;
  const sw = Math.min(24, W);
  const sd = Math.min(24, D);
  const z0 = -D / 2 + Math.min(4, D - sd);
  return { W, D, H, pad, sw, sd, z0, z1: z0 + sd, legs: 6 };
}

const stove = defineFixture({
  id: 'fx-wood-stove',
  name: 'Wood Stove',
  category: 'Fireplaces',
  width: 40,
  depth: 44,
  height: 33,
  layer: FIREPLACES_LAYER,
  slots: { body: 'metal-iron', trim: 'metal-black', glass: 'fx-fireplace-glass', firebox: 'fx-firebrick', pad: 'stone-slate', pipe: 'metal-black', chimney: 'metal-stainless', grate: 'metal-iron', logs: 'fx-logs', embers: 'fx-embers', flame: 'fx-flame', flameCore: 'fx-flame-core' },
  defaultProps: { pad: true, pipe: 'ceiling', fire: true },
  keywords: ['wood stove', 'stove', 'woodstove', 'freestanding', 'stovepipe', 'cast iron', 'heater'],
  fx: { family: 'stove', variant: 'Wood stove on hearth pad', kind: 'Fireplace', frontSlot: 'glass', frontInset: 18, cost: 3200, chimney: 'pipe', spec: 'Cast-iron wood stove, 6" stovepipe, hearth pad' },
  draw: (p, o) => {
    const k = stoveDims(o);
    if (k.pad) p.rect(-p.w / 2, -p.d / 2, p.w / 2, p.d / 2, { stroke: { color: INK, width: 0.9 }, fill: PAPER, hatch: STONE_HATCH });
    else p.rect(-p.w / 2, -p.d / 2, p.w / 2, p.d / 2, HIDDEN);
    p.rrect(0, (k.z0 + k.z1) / 2, k.sw, k.sd, 1.5, OUTLINE);
    p.rect(-k.sw / 2 + 3, k.z1, k.sw / 2 - 3, k.z1 + 1.2, DETAIL);
    p.circle(0, k.z0 + 6, 3, DETAIL);
    p.circle(0, k.z0 + 6, 2.4, FINE);
  },
  build: (m, o) => {
    const k = stoveDims(o);
    const y0 = k.pad;
    if (k.pad) m.prismY(roundedRect(k.W, k.D, 0.5, 3), 0, k.pad, 'pad', { bevel: 0.15 });
    const zc = (k.z0 + k.z1) / 2;
    const bodyY = y0 + k.legs;
    const top = k.H - 2.6;
    // Legs.
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) m.rod([sx * (k.sw / 2 - 2.6), y0, zc + sz * (k.sd / 2 - 3)], [sx * (k.sw / 2 - 2), bodyY + 0.5, zc + sz * (k.sd / 2 - 2.5)], 0.9, 'body', 10, 0.7);
    // Firebox shell, open at the front behind the door glass.
    const sw = k.sw;
    const sd = k.sd - 2;
    const zf = zc + sd / 2;
    const t = 1;
    m.span(-sw / 2, sw / 2, bodyY, bodyY + t, zc - sd / 2, zf, 'body');
    m.span(-sw / 2, sw / 2, top - t, top, zc - sd / 2, zf, 'body');
    m.span(-sw / 2, -sw / 2 + t, bodyY, top, zc - sd / 2, zf, 'body');
    m.span(sw / 2 - t, sw / 2, bodyY, top, zc - sd / 2, zf, 'body');
    m.span(-sw / 2, sw / 2, bodyY, top, zc - sd / 2, zc - sd / 2 + t, 'body');
    m.span(-sw / 2 + t, sw / 2 - t, bodyY + t, top - t, zc - sd / 2 + t, zc - sd / 2 + 2, 'firebox');
    // Top plate and a cast trim band.
    m.prismY(roundedRect(sw + 1.5, sd + 2.5, 1.2, 4, 0, zc + 0.6), top, top + 1.1, 'body', { bevel: 0.35 });
    m.prismY(roundedRect(sw + 0.6, sd + 1.2, 1.0, 4, 0, zc + 0.3), bodyY - 0.9, bodyY, 'body', { bevel: 0.25 });
    // Door frame with glass, handle, ash lip.
    const dh = (top - bodyY) * 0.72;
    const dy = bodyY + (top - bodyY) * 0.52;
    m.prismZ(roundedRect(sw - 1, top - bodyY - 1, 0.6, 3, 0, (top + bodyY) / 2), zf, zf + 0.8, 'trim', { holes: [roundedRect(sw - 5, dh, 1.2, 4, 0, dy)] });
    m.span(-sw / 2 + 2.5, sw / 2 - 2.5, dy - dh / 2, dy + dh / 2, zf + 0.2, zf + 0.35, 'glass');
    m.rod([sw / 2 - 1.8, dy, zf + 0.8], [sw / 2 - 1.8, dy, zf + 2.2], 0.4, 'trim', 8);
    m.rod([sw / 2 - 1.8, dy, zf + 2.2], [sw / 2 - 4.5, dy - 0.3, zf + 2.4], 0.45, 'trim', 8);
    m.span(-sw / 2 + 2, sw / 2 - 2, bodyY - 0.6, bodyY + 0.3, zf, zf + 3, 'body');
    // Flue collar on top (the pipe is built by the chimney builder).
    m.cyl(3.4, k.H - (top + 1.1), 0, top + 1.1, k.z0 + 6, 'pipe', 24);
    fire(m, [0, bodyY + t, zc + 1], sw - 4, sd - 4, bool(o, 'fire', true), (top - bodyY) * 0.8);
  },
  lights: (o): LightSpec[] => {
    if (!bool(o, 'fire', true)) return [];
    const k = stoveDims(o);
    return [{ type: 'point', position: [0, k.pad + k.legs + (k.H - k.legs) * 0.35, k.z1 + 5], lumens: 420, color: '#ff9b4d' }];
  },
  fields: (_app, o, edit) => [
    { kind: 'checkbox', label: 'Hearth pad', value: bool(o, 'pad', true), set: (v) => edit((x) => (x.props = { ...x.props, pad: v })) },
    {
      kind: 'select',
      label: 'Stovepipe',
      value: str(o, 'pipe', 'ceiling', ['ceiling', 'roof', 'none'] as const),
      options: [
        { value: 'ceiling', label: 'To the ceiling' },
        { value: 'roof', label: 'Through the roof' },
        { value: 'none', label: 'None' },
      ],
      set: (v) => edit((x) => (x.props = { ...x.props, pipe: v })),
    },
    fireField(o, edit),
  ],
});

flues.set(stove.id, (o) => {
  const mode = str(o, 'pipe', 'ceiling', ['ceiling', 'roof', 'none'] as const);
  if (mode === 'none') return null;
  const k = stoveDims(o);
  return { kind: 'pipe', x: 0, z: k.z0 + 6, r: 3, baseY: o.height, mode };
});

export const FIREPLACE_FAMILIES = ['fireplace', 'stove'];
