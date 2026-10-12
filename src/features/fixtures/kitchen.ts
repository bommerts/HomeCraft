// Kitchen appliances: refrigerators, ranges, cooktops, wall ovens, the
// over-the-range microwave, dishwasher, range hoods, wine and beverage
// coolers. Sizes are common US defaults (Chief Architect's library uses the
// same nominal sizes); every model scales with the object's width, depth and
// height.

import type { PlacedObject } from '../../core/model';
import type { LightSpec } from '../../core/registry';
import { hHandle, knob, vHandle } from './common';
import { bool, defineFixture, type FixtureDef } from './defs';
import { implicitRing, roundedRect, superF, type Parts } from './geom';
import { DETAIL, FINE, HIDDEN, OUTLINE, fitText, type Pen } from './symbols';

const STAINLESS = {
  body: 'metal-stainless',
  door: 'metal-stainless',
  handle: 'metal-stainless',
  trim: 'plastic-black',
  glass: 'glass-tinted',
  display: 'fx-display',
};

// ---------------------------------------------------------------------------
// Refrigerators

type FridgeStyle = 'french' | 'side' | 'top';

function fridgeDims(o: PlacedObject): { hp: number; dt: number; zf: number; zb: number } {
  const hp = Math.min(2.4, o.depth * 0.08);
  const dt = Math.min(2.2, o.depth * 0.07);
  const zf = o.depth / 2 - hp;
  return { hp, dt, zf, zb: zf - dt };
}

function door(m: Parts, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number, slot = 'door', r = 0.5): void {
  if (x1 - x0 < 0.2 || y1 - y0 < 0.2) return;
  m.prismZ(roundedRect(x1 - x0, y1 - y0, r, 4, (x0 + x1) / 2, (y0 + y1) / 2), z0, z1, slot, { bevel: Math.min(0.25, (z1 - z0) / 3) });
}

function fridgeModel(m: Parts, o: PlacedObject, style: FridgeStyle): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const { hp, zf, zb } = fridgeDims(o);
  const back = -D / 2;
  const kick = Math.min(4.2, H * 0.06);
  const k = H / 70;
  // Cabinet and toe grille.
  m.span(-W / 2, W / 2, kick, H, back, zb, 'body');
  m.span(-W / 2 + 0.5, W / 2 - 0.5, 0, kick, back + 1, zb - 1.2, 'trim');
  for (let i = 0; i < 3; i++) m.span(-W / 2 + 1.5, W / 2 - 1.5, 0.7 + i * 1.1, 1.2 + i * 1.1, zb - 1.3, zb - 1.0, 'trim');
  const g = 0.18;
  const proj = hp - 0.45;
  const dispenser = bool(o, 'dispenser', style !== 'top');
  if (style === 'french') {
    const yf = Math.max(kick + 8, H * 0.37);
    door(m, -W / 2, W / 2, kick + 0.2, yf - g, zb, zf);
    door(m, -W / 2, -g, yf + g, H - 0.1, zb, zf);
    door(m, g, W / 2, yf + g, H - 0.1, zb, zf);
    hHandle(m, -W / 2 + 4, W / 2 - 4, yf - 3 * k, zf, 'handle', proj);
    vHandle(m, -2.6, yf + 7 * k, H - 8 * k, zf, 'handle', proj);
    vHandle(m, 2.6, yf + 7 * k, H - 8 * k, zf, 'handle', proj);
    if (dispenser) dispenserPanel(m, -W / 4 - 0.8, yf + (H - yf) * 0.3, Math.min(7.5, W * 0.2), 12 * k, zf);
  } else if (style === 'side') {
    const xs = -W / 2 + W * 0.42;
    door(m, -W / 2, xs - g, kick + 0.2, H - 0.1, zb, zf);
    door(m, xs + g, W / 2, kick + 0.2, H - 0.1, zb, zf);
    vHandle(m, xs - 2.4, 16 * k, H - 12 * k, zf, 'handle', proj);
    vHandle(m, xs + 2.4, 16 * k, H - 12 * k, zf, 'handle', proj);
    if (dispenser) dispenserPanel(m, (-W / 2 + xs) / 2, H * 0.55, Math.min(6.5, W * 0.17), 13 * k, zf);
  } else {
    const ys = H * 0.7;
    door(m, -W / 2, W / 2, ys + g, H - 0.1, zb, zf);
    door(m, -W / 2, W / 2, kick + 0.2, ys - g, zb, zf);
    vHandle(m, -W / 2 + 2.4, ys + 1.8, ys + 9 * k, zf, 'handle', proj);
    vHandle(m, -W / 2 + 2.4, ys - 14 * k, ys - 1.8, zf, 'handle', proj);
    if (dispenser) dispenserPanel(m, W / 4, H * 0.5, Math.min(6.5, W * 0.2), 11 * k, zf);
  }
}

function dispenserPanel(m: Parts, cx: number, cy: number, w: number, h: number, zFace: number): void {
  m.prismZ(roundedRect(w, h, 0.8, 4, cx, cy), zFace, zFace + 0.12, 'trim');
  m.span(cx - w * 0.3, cx + w * 0.3, cy + h / 2 - 2.2, cy + h / 2 - 1.2, zFace + 0.12, zFace + 0.22, 'display');
  m.span(cx - w * 0.32, cx + w * 0.32, cy - h / 2 + 0.6, cy - h / 2 + 1.2, zFace + 0.12, zFace + 0.5, 'trim');
}

function fridgeSymbol(p: Pen, o: PlacedObject, style: FridgeStyle): void {
  const { w, d } = p;
  const { zf, zb, hp } = fridgeDims(o);
  p.rect(-w / 2, -d / 2, w / 2, zf, OUTLINE);
  p.line([-w / 2, zb], [w / 2, zb], DETAIL);
  if (style === 'french') p.line([0, zb], [0, zf], DETAIL);
  if (style === 'side') p.line([-w / 2 + w * 0.42, zb], [-w / 2 + w * 0.42, zf], DETAIL);
  const hx = style === 'top' ? [-w / 2 + 2.4] : style === 'side' ? [-w / 2 + w * 0.42 - 2.4, -w / 2 + w * 0.42 + 2.4] : [-2.6, 2.6];
  for (const x of hx) p.rect(x - 0.45, zf, x + 0.45, zf + hp - 0.1, FINE);
  p.text(0, (-d / 2 + zb) / 2, 'REF', fitText(w, zb + d / 2, 3));
}

const FRIDGE_SLOTS = { body: STAINLESS.body, door: STAINLESS.door, handle: STAINLESS.handle, trim: STAINLESS.trim, display: STAINLESS.display };

function fridge(id: string, name: string, variant: string, style: FridgeStyle, w: number, d: number, h: number, cost: number, keywords: string[], spec: string): FixtureDef {
  return defineFixture({
    id,
    name,
    category: 'Appliances/Kitchen',
    width: w,
    depth: d,
    height: h,
    slots: FRIDGE_SLOTS,
    defaultProps: { dispenser: style !== 'top' },
    keywords: ['refrigerator', 'fridge', 'ref', ...keywords],
    fx: { family: 'refrigerator', variant, kind: 'Appliance', abbrev: 'REF', frontSlot: 'handle', cost, spec },
    draw: (p, o) => fridgeSymbol(p, o, style),
    build: (m, o) => fridgeModel(m, o, style),
    fields: (_app, o, edit) => [
      { kind: 'checkbox', label: 'Ice & water dispenser', value: bool(o, 'dispenser', style !== 'top'), set: (v) => edit((x) => (x.props = { ...x.props, dispenser: v })) },
    ],
  });
}

fridge('fx-fridge-french-36', 'Refrigerator, French Door 36"', 'French door 36"', 'french', 36, 33, 70, 2800, ['french door', 'bottom freezer'], 'French door, bottom freezer, 26 cu ft');
fridge('fx-fridge-counter-depth-36', 'Refrigerator, Counter-Depth 36"', 'Counter-depth French door 36"', 'french', 36, 28.5, 70, 3200, ['counter depth', 'french door'], 'Counter-depth French door, 22 cu ft');
fridge('fx-fridge-side-36', 'Refrigerator, Side-by-Side 36"', 'Side-by-side 36"', 'side', 36, 33, 70, 2000, ['side by side'], 'Side-by-side, 25 cu ft, through-door ice');
fridge('fx-fridge-top-30', 'Refrigerator, Top Freezer 30"', 'Top freezer 30"', 'top', 30, 31, 66, 1100, ['top freezer'], 'Top freezer, 18 cu ft');

// ---------------------------------------------------------------------------
// Ranges and cooktops

type Fuel = 'gas' | 'electric';

interface Burner {
  x: number;
  z: number;
  r: number;
}

/** Burner/element layout over a cooking surface spanning x0..x1, z0..z1. */
export function burnerLayout(fuel: Fuel, x0: number, x1: number, z0: number, z1: number): Burner[] {
  const W = x1 - x0;
  const D = z1 - z0;
  const cx = (x0 + x1) / 2;
  const cz = (z0 + z1) / 2;
  const big = W >= 34;
  if (fuel === 'gas') {
    if (big) {
      const out: Burner[] = [];
      for (const fx of [-1, 0, 1]) for (const fz of [-1, 1]) out.push({ x: cx + (fx * W) / 3.2, z: cz + (fz * D) / 4.2, r: fx === 0 ? 2.3 : 2.0 });
      return out;
    }
    return [
      { x: cx - W / 3.5, z: cz - D / 4.2, r: 1.9 },
      { x: cx + W / 3.5, z: cz - D / 4.2, r: 1.9 },
      { x: cx - W / 3.5, z: cz + D / 4.2, r: 2.2 },
      { x: cx + W / 3.5, z: cz + D / 4.2, r: 1.9 },
      { x: cx, z: cz, r: 2.0 },
    ];
  }
  const s = Math.min(1, W / 30);
  const out: Burner[] = [
    { x: cx - W / 4, z: cz - D / 4.4, r: 3.4 * s },
    { x: cx + W / 4, z: cz - D / 4.4, r: 3.0 * s },
    { x: cx - W / 4, z: cz + D / 4.4, r: 4.6 * s },
    { x: cx + W / 4, z: cz + D / 4.4, r: 3.6 * s },
  ];
  if (big) out.push({ x: cx, z: cz, r: 4.2 });
  return out;
}

/** The grates sections over a gas cooking surface. */
function grateSections(x0: number, x1: number): [number, number][] {
  const W = x1 - x0;
  const n = W >= 34 ? 3 : 2;
  const out: [number, number][] = [];
  for (let i = 0; i < n; i++) out.push([x0 + (W * i) / n + 0.15, x0 + (W * (i + 1)) / n - 0.15]);
  return out;
}

/** Cooking surface (gas grates and burners, or glass-ceramic with element rings) on top of `y`. */
function cookingSurface(m: Parts, fuel: Fuel, x0: number, x1: number, z0: number, z1: number, y: number, top: number): void {
  const burners = burnerLayout(fuel, x0 + 1, x1 - 1, z0 + 1, z1 - 1);
  if (fuel === 'gas') {
    for (const b of burners) {
      m.cyl(b.r, 0.45, b.x, y, b.z, 'burner', 20);
      m.cyl(b.r * 0.62, 0.3, b.x, y + 0.45, b.z, 'grate', 16);
    }
    // Continuous cast-iron grates, raised on feet to the top of the appliance.
    const t = 0.55;
    const gy = top - 0.5;
    for (const [a, b] of grateSections(x0 + 0.4, x1 - 0.4)) {
      const za = z0 + 0.6;
      const zb = z1 - 0.6;
      m.span(a, b, gy, top, za, za + t, 'grate');
      m.span(a, b, gy, top, zb - t, zb, 'grate');
      m.span(a, a + t, gy, top, za, zb, 'grate');
      m.span(b - t, b, gy, top, za, zb, 'grate');
      const mid = (a + b) / 2;
      m.span(mid - t / 2, mid + t / 2, gy, top, za, zb, 'grate');
      for (const f of [0.33, 0.66]) {
        const z = za + (zb - za) * f;
        m.span(a, b, gy, top, z - t / 2, z + t / 2, 'grate');
      }
      for (const [fx, fz] of [
        [a + 0.6, za + 0.6],
        [b - 0.6, za + 0.6],
        [a + 0.6, zb - 0.6],
        [b - 0.6, zb - 0.6],
      ])
        m.cyl(0.35, gy - y, fx, y, fz, 'grate', 8);
    }
    return;
  }
  // Glass-ceramic: element markings are thin flat rings just above the glass.
  for (const b of burners) {
    const ring = (r: number): void => {
      const outer = implicitRing(superF(r, r, 2, b.x, b.z), b.x, b.z, y + 0.06, 40);
      const inner = implicitRing(superF(r - 0.32, r - 0.32, 2, b.x, b.z), b.x, b.z, y + 0.06, 40);
      m.loft([outer, inner], 'element', 'up');
    };
    ring(b.r);
    if (b.r > 4) ring(b.r * 0.62);
  }
}

function rangeModel(m: Parts, o: PlacedObject, fuel: Fuel): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const kp = 1.6;
  const zf = D / 2 - kp;
  const back = -D / 2;
  const top = fuel === 'gas' ? H - 1.35 : H - 0.3;
  const kick = 3.8;
  m.span(-W / 2, W / 2, kick, top - 0.3, back, zf - 1, 'body');
  m.span(-W / 2 + 0.6, W / 2 - 0.6, 0, kick, back + 1, zf - 3, 'trim');
  // Storage drawer, oven door with window, handle.
  const drawerTop = kick + Math.min(6, H * 0.16);
  door(m, -W / 2, W / 2, kick + 0.15, drawerTop - 0.15, zf - 1, zf, 'door', 0.3);
  hHandle(m, -W / 2 + 4, W / 2 - 4, drawerTop - 1.6, zf, 'handle', 1.1, 0.35);
  const panel = Math.min(4.2, H * 0.12);
  const doorTop = top - 0.3 - panel;
  door(m, -W / 2, W / 2, drawerTop + 0.15, doorTop - 0.15, zf - 1, zf, 'door', 0.3);
  ovenWindow(m, 0, (drawerTop + doorTop) / 2 - 0.8, W * 0.66, (doorTop - drawerTop) * 0.46, zf);
  hHandle(m, -W / 2 + 2.5, W / 2 - 2.5, doorTop - 2, zf, 'handle', kp - 0.2, 0.45);
  // Control panel with knobs (and a display on electric ranges).
  m.span(-W / 2, W / 2, doorTop, top - 0.3, zf - 1.4, zf - 0.6, 'body');
  const n = fuel === 'gas' ? (W >= 34 ? 6 : 5) : 5;
  const ky = doorTop + (top - 0.3 - doorTop) / 2;
  const margin = W * 0.1;
  for (let i = 0; i < n; i++) {
    const x = -W / 2 + margin + ((W - 2 * margin) * i) / (n - 1);
    if (fuel === 'electric' && i === Math.floor(n / 2)) {
      m.span(x - 3, x + 3, ky - 0.9, ky + 0.9, zf - 0.6, zf - 0.5, 'display');
      continue;
    }
    knob(m, x, ky, zf - 0.6, 'knobs', Math.min(0.95, panel * 0.28), 1.2);
  }
  // Cooktop surface: enamel under the grates, or glass-ceramic.
  m.span(-W / 2, W / 2, top - 0.3, top, back, zf - 0.6, 'top');
  cookingSurface(m, fuel, -W / 2, W / 2, back, zf - 0.6, top, H);
}

/** A dark oven-door window (black liner under tinted glass). */
function ovenWindow(m: Parts, cx: number, cy: number, w: number, h: number, zFace: number): void {
  m.prismZ(roundedRect(w + 1.2, h + 1.2, 0.6, 4, cx, cy), zFace, zFace + 0.1, 'trim');
  m.span(cx - w / 2, cx + w / 2, cy - h / 2, cy + h / 2, zFace + 0.1, zFace + 0.2, 'glass');
}

function rangeSymbol(p: Pen, fuel: Fuel): void {
  const { w, d } = p;
  const zf = d / 2 - 1.6;
  p.rect(-w / 2, -d / 2, w / 2, zf, OUTLINE);
  p.line([-w / 2, zf - 0.6], [w / 2, zf - 0.6], FINE);
  surfaceSymbol(p, fuel, -w / 2, w / 2, -d / 2, zf - 0.6);
  const n = fuel === 'gas' ? (w >= 34 ? 6 : 5) : 4;
  const margin = w * 0.1;
  for (let i = 0; i < n; i++) {
    const x = n === 4 ? -w / 2 + margin + ((w - 2 * margin) * (i < 2 ? i : i + 1)) / 4 : -w / 2 + margin + ((w - 2 * margin) * i) / (n - 1);
    p.rect(x - 0.9, zf, x + 0.9, zf + 1.2, FINE);
  }
}

function surfaceSymbol(p: Pen, fuel: Fuel, x0: number, x1: number, z0: number, z1: number): void {
  const burners = burnerLayout(fuel, x0 + 1, x1 - 1, z0 + 1, z1 - 1);
  if (fuel === 'gas') {
    for (const [a, b] of grateSections(x0 + 0.4, x1 - 0.4)) p.rect(a, z0 + 0.6, b, z1 - 0.6, FINE);
    for (const b of burners) {
      p.circle(b.x, b.z, b.r, DETAIL);
      p.circle(b.x, b.z, b.r * 0.55, FINE);
    }
    return;
  }
  for (const b of burners) {
    p.circle(b.x, b.z, b.r, DETAIL);
    if (b.r > 4) p.circle(b.x, b.z, b.r * 0.62, FINE);
  }
}

const RANGE_SLOTS = {
  body: STAINLESS.body,
  door: STAINLESS.door,
  handle: STAINLESS.handle,
  trim: STAINLESS.trim,
  glass: STAINLESS.glass,
  knobs: 'plastic-black',
  display: STAINLESS.display,
  top: 'metal-black',
  grate: 'metal-iron',
  burner: 'metal-brushed',
  element: 'fx-cooktop-marking',
};

function range(id: string, w: number, fuel: Fuel, cost: number): void {
  const label = `${w}" ${fuel === 'gas' ? 'Gas' : 'Electric'}`;
  defineFixture({
    id,
    name: `Range, ${label}`,
    category: 'Appliances/Kitchen',
    width: w,
    depth: 28,
    height: fuel === 'gas' ? 37 : 36,
    slots: { ...RANGE_SLOTS, top: fuel === 'gas' ? 'metal-black' : 'fx-glass-ceramic' },
    keywords: ['range', 'stove', 'oven', fuel, fuel === 'electric' ? 'glass top' : 'burners'],
    fx: {
      family: 'range',
      variant: label,
      kind: 'Appliance',
      frontSlot: 'handle',
      cost,
      spec: fuel === 'gas' ? `Gas, ${w >= 34 ? 6 : 5} burners, slide-in` : `Electric, smooth top, slide-in`,
    },
    draw: (p) => rangeSymbol(p, fuel),
    build: (m, o) => rangeModel(m, o, fuel),
  });
}

range('fx-range-gas-30', 30, 'gas', 1400);
range('fx-range-electric-30', 30, 'electric', 1100);
range('fx-range-gas-36', 36, 'gas', 3800);
range('fx-range-electric-36', 36, 'electric', 2900);

/** Depth of a drop-in cooktop's burner box below the counter surface. */
const COOKTOP_BOX = 3.5;

function cooktopModel(m: Parts, o: PlacedObject, fuel: Fuel): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  // The cooktop's underside is 0.5" below the counter surface it sits in.
  const y = 0.5;
  // The burner box drops through the countertop cut-out.
  m.span(-W / 2 + 1.25, W / 2 - 1.25, y - COOKTOP_BOX, y, -D / 2 + 1.25, D / 2 - 1.25, 'trim');
  if (fuel === 'gas') {
    m.span(-W / 2, W / 2, y, y + 0.35, -D / 2, D / 2, 'top');
    const kz = D / 2 - 1.8;
    const n = W >= 34 ? 5 : 4;
    for (let i = 0; i < n; i++) {
      const x = -W * 0.35 + (W * 0.7 * i) / (n - 1);
      m.cyl(0.95, 0.8, x, y + 0.35, kz, 'knobs', 16, 0.85);
    }
    cookingSurface(m, fuel, -W / 2, W / 2, -D / 2, D / 2 - 3.6, y + 0.35, H);
    return;
  }
  // Glass top inside a thin stainless frame.
  const g = H - 0.1;
  m.span(-W / 2 + 0.3, W / 2 - 0.3, y, g, -D / 2 + 0.3, D / 2 - 0.3, 'top');
  for (const [x0, x1, z0, z1] of [
    [-W / 2, W / 2, -D / 2, -D / 2 + 0.3],
    [-W / 2, W / 2, D / 2 - 0.3, D / 2],
    [-W / 2, -W / 2 + 0.3, -D / 2 + 0.3, D / 2 - 0.3],
    [W / 2 - 0.3, W / 2, -D / 2 + 0.3, D / 2 - 0.3],
  ])
    m.span(x0, x1, y, H, z0, z1, 'trim');
  cookingSurface(m, fuel, -W / 2, W / 2, -D / 2, D / 2 - 3, g, g);
  m.span(-W * 0.22, W * 0.22, g, g + 0.06, D / 2 - 2.4, D / 2 - 1.2, 'display');
}

function cooktop(id: string, w: number, fuel: Fuel, cost: number): void {
  const label = `${w}" ${fuel === 'gas' ? 'Gas' : 'Electric'}`;
  defineFixture({
    id,
    name: `Cooktop, ${label}`,
    category: 'Appliances/Kitchen',
    width: w,
    depth: 21,
    height: fuel === 'gas' ? 2.5 : 0.85,
    elevation: 35.5,
    slots: { top: fuel === 'gas' ? 'metal-stainless' : 'fx-glass-ceramic', grate: 'metal-iron', burner: 'metal-brushed', knobs: 'plastic-black', element: 'fx-cooktop-marking', trim: 'metal-stainless', display: 'fx-display' },
    keywords: ['cooktop', 'hob', 'stovetop', fuel, 'countertop'],
    fx: { family: 'cooktop', variant: label, kind: 'Appliance', counter: 'in', recess: COOKTOP_BOX - 0.5, cost, spec: fuel === 'gas' ? 'Gas, drop-in' : 'Electric radiant, drop-in' },
    draw: (p) => {
      p.rect(-p.w / 2, -p.d / 2, p.w / 2, p.d / 2, OUTLINE);
      surfaceSymbol(p, fuel, -p.w / 2, p.w / 2, -p.d / 2, p.d / 2 - (fuel === 'gas' ? 3.6 : 3));
      if (fuel === 'gas') {
        const n = p.w >= 34 ? 5 : 4;
        for (let i = 0; i < n; i++) p.circle(-p.w * 0.35 + (p.w * 0.7 * i) / (n - 1), p.d / 2 - 1.8, 0.95, FINE);
      }
    },
    build: (m, o) => cooktopModel(m, o, fuel),
    // The chassis drops through the counter; the cut is 1" inside the top's edge.
    cutout: (o) => [
      [-o.width / 2 + 1, -o.depth / 2 + 1],
      [o.width / 2 - 1, -o.depth / 2 + 1],
      [o.width / 2 - 1, o.depth / 2 - 1],
      [-o.width / 2 + 1, o.depth / 2 - 1],
    ],
  });
}

cooktop('fx-cooktop-gas-30', 30, 'gas', 1000);
cooktop('fx-cooktop-gas-36', 36, 'gas', 1400);
cooktop('fx-cooktop-electric-30', 30, 'electric', 900);
cooktop('fx-cooktop-electric-36', 36, 'electric', 1200);

// ---------------------------------------------------------------------------
// Wall ovens

function wallOvenModel(m: Parts, o: PlacedObject, doors: number): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const zf = D / 2 - 1.6;
  // Chassis (inside the cabinet) and the front trim frame.
  m.span(-W / 2 + 0.75, W / 2 - 0.75, 0.3, H - 0.3, -D / 2, zf - 1.5, 'body');
  m.span(-W / 2, W / 2, 0, H, zf - 1.5, zf - 1.0, 'body');
  const panel = Math.min(4.6, H * 0.16);
  m.span(-W / 2 + 0.3, W / 2 - 0.3, H - panel, H - 0.3, zf - 1.0, zf - 0.2, 'trim');
  m.span(-W * 0.14, W * 0.14, H - panel / 2 - 0.7, H - panel / 2 + 0.7, zf - 0.2, zf - 0.12, 'display');
  const dh = (H - panel - 0.6) / doors;
  for (let i = 0; i < doors; i++) {
    const y0 = 0.3 + i * dh;
    const y1 = y0 + dh - 0.3;
    door(m, -W / 2 + 0.3, W / 2 - 0.3, y0, y1, zf - 1.0, zf, 'door', 0.3);
    ovenWindow(m, 0, (y0 + y1) / 2 - 0.8, W * 0.62, (y1 - y0) * 0.48, zf);
    hHandle(m, -W / 2 + 3, W / 2 - 3, y1 - 2, zf, 'handle', 1.4, 0.45);
  }
}

function wallOven(id: string, name: string, variant: string, doors: number, h: number, elevation: number, cost: number): void {
  defineFixture({
    id,
    name,
    category: 'Appliances/Kitchen',
    width: 30,
    depth: 25,
    height: h,
    elevation,
    slots: { body: STAINLESS.body, door: STAINLESS.door, handle: STAINLESS.handle, trim: STAINLESS.trim, glass: STAINLESS.glass, display: STAINLESS.display },
    keywords: ['oven', 'wall oven', 'built-in', doors > 1 ? 'double' : 'single', 'tall cabinet'],
    fx: { family: 'wall-oven', variant, kind: 'Appliance', frontSlot: 'handle', cost, spec: `${variant}, electric convection` },
    draw: (p) => {
      const zf = p.d / 2 - 1.6;
      p.rect(-p.w / 2, -p.d / 2, p.w / 2, zf, OUTLINE);
      p.rect(-p.w / 2 + 0.75, -p.d / 2, p.w / 2 - 0.75, zf - 1.5, HIDDEN);
      p.line([-p.w / 2, zf - 1], [p.w / 2, zf - 1], DETAIL);
      p.rect(-p.w / 2 + 3, zf, p.w / 2 - 3, zf + 1.4, FINE);
      p.text(0, -2, doors > 1 ? 'DBL OVEN' : 'OVEN', fitText(p.w, p.d, doors > 1 ? 8 : 4, 5));
    },
    build: (m, o) => wallOvenModel(m, o, doors),
  });
}

wallOven('fx-wall-oven-single-30', 'Wall Oven, Single 30"', 'Single 30"', 1, 29, 30, 2200);
wallOven('fx-wall-oven-double-30', 'Wall Oven, Double 30"', 'Double 30"', 2, 51, 16, 3600);

// ---------------------------------------------------------------------------
// Over-the-range microwave

defineFixture({
  id: 'fx-microwave-otr-30',
  name: 'Microwave, Over-the-Range 30"',
  category: 'Appliances/Kitchen',
  width: 30,
  depth: 16,
  height: 17,
  elevation: 66,
  mount: 'wall',
  slots: { body: STAINLESS.body, door: STAINLESS.door, handle: STAINLESS.handle, trim: STAINLESS.trim, glass: STAINLESS.glass, display: STAINLESS.display, light: 'light-diffuser' },
  keywords: ['microwave', 'otr', 'over the range', 'vent'],
  fx: { family: 'microwave', variant: 'Over-the-range 30"', kind: 'Appliance', abbrev: 'MW', frontSlot: 'handle', cost: 450, spec: 'Over-the-range, vented' },
  draw: (p) => {
    const x0 = -p.w / 2;
    const x1 = p.w / 2;
    const y0 = -p.d / 2;
    const y1 = p.d / 2 - 1.2;
    p.overheadOutline([
      [x0, y0],
      [x1, y0],
      [x1, y1],
      [x0, y1],
    ]);
    // The control panel side always picks the microwave (it hangs over the range).
    p.grab(() => p.rect(x0 + p.w * 0.72, y0 + 2, x1, y1, HIDDEN));
    p.overhead(() => p.text(0, 0, 'MW', fitText(p.w, p.d, 2, 5)));
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const H = o.height;
    const zf = D / 2 - 1.2;
    m.span(-W / 2, W / 2, 0.1, H, -D / 2, zf - 1, 'body');
    // Vent grille along the top.
    m.span(-W / 2 + 0.6, W / 2 - 0.6, H - 1.8, H - 0.3, zf - 1, zf - 0.6, 'trim');
    const dw = W * 0.72;
    door(m, -W / 2 + 0.2, -W / 2 + dw, 0.4, H - 2.1, zf - 1, zf, 'door', 0.4);
    m.prismZ(roundedRect(dw * 0.72, (H - 2.5) * 0.66, 0.6, 4, -W / 2 + dw * 0.45, (H - 1.7) / 2), zf, zf + 0.1, 'trim');
    m.span(-W / 2 + dw * 0.45 - dw * 0.34, -W / 2 + dw * 0.45 + dw * 0.34, (H - 1.7) / 2 - (H - 2.5) * 0.31, (H - 1.7) / 2 + (H - 2.5) * 0.31, zf + 0.1, zf + 0.18, 'glass');
    vHandle(m, -W / 2 + dw - 1.6, 2, H - 4, zf, 'handle', 0.95, 0.38);
    // Control panel.
    m.span(-W / 2 + dw + 0.2, W / 2 - 0.2, 0.4, H - 2.1, zf - 1, zf - 0.1, 'trim');
    const cx = (-W / 2 + dw + W / 2) / 2;
    m.span(cx - 2.6, cx + 2.6, H - 5, H - 3.6, zf - 0.1, zf - 0.01, 'display');
    for (let r = 0; r < 4; r++) for (let c = 0; c < 3; c++) m.span(cx - 2.2 + c * 1.6, cx - 1.2 + c * 1.6, H - 7 - r * 1.6, H - 6.2 - r * 1.6, zf - 0.1, zf - 0.02, 'door');
    // Cooktop lights underneath.
    for (const x of [-W / 4, W / 4]) m.cyl(1.4, 0.1, x, 0, zf - 4, 'light', 16);
  },
  lights: (o): LightSpec[] => [-o.width / 4, o.width / 4].map((x) => ({ type: 'point', position: [x, -1.2, o.depth / 2 - 5.2], lumens: 110, color: '#fff3df' })),
});

// ---------------------------------------------------------------------------
// Dishwasher

defineFixture({
  id: 'fx-dishwasher-24',
  name: 'Dishwasher 24"',
  category: 'Appliances/Kitchen',
  width: 24,
  depth: 24,
  height: 34.5,
  slots: { body: STAINLESS.body, door: STAINLESS.door, handle: STAINLESS.handle, trim: STAINLESS.trim, display: STAINLESS.display },
  keywords: ['dishwasher', 'dw', 'under counter'],
  fx: { family: 'dishwasher', variant: 'Built-in 24"', kind: 'Appliance', abbrev: 'DW', frontSlot: 'handle', cost: 900, spec: 'Built-in, stainless tub' },
  draw: (p) => {
    const zf = p.d / 2 - 1;
    p.rect(-p.w / 2, -p.d / 2, p.w / 2, zf, OUTLINE);
    p.line([-p.w / 2, zf - 0.9], [p.w / 2, zf - 0.9], DETAIL);
    p.rect(-p.w / 2 + 3, zf, p.w / 2 - 3, zf + 0.9, FINE);
    p.text(0, -1, 'DW', fitText(p.w, p.d, 2, 6));
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const H = o.height;
    const zf = D / 2 - 1;
    const kick = 4.2;
    m.span(-W / 2 + 0.1, W / 2 - 0.1, kick, H, -D / 2, zf - 0.9, 'body');
    m.span(-W / 2 + 0.3, W / 2 - 0.3, 0, kick, -D / 2 + 2, zf - 3.4, 'trim');
    const ctl = 3.4;
    door(m, -W / 2 + 0.15, W / 2 - 0.15, kick + 0.2, H - ctl - 0.15, zf - 0.9, zf, 'door', 0.3);
    door(m, -W / 2 + 0.15, W / 2 - 0.15, H - ctl, H - 0.1, zf - 0.9, zf, 'door', 0.3);
    m.span(-3, 3, H - ctl / 2 - 0.5, H - ctl / 2 + 0.5, zf, zf + 0.08, 'display');
    for (const s of [-1, 1]) for (let i = 0; i < 3; i++) m.cyl(0.35, 0.08, s * (5 + i * 1.6), H - ctl / 2, zf, 'trim', 10, 0.35, { r: [Math.PI / 2, 0, 0] });
    hHandle(m, -W / 2 + 3, W / 2 - 3, H - ctl - 2.2, zf, 'handle', 0.9, 0.4);
  },
});

// ---------------------------------------------------------------------------
// Range hoods

type HoodStyle = 'wall' | 'island' | 'under';

function hoodModel(m: Parts, o: PlacedObject, style: HoodStyle): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const lip = 2.4;
  if (style === 'under') {
    m.prismX(
      [
        [-D / 2, 0],
        [D / 2, 0],
        [D / 2, lip],
        [D / 2 - 3, H],
        [-D / 2, H],
      ],
      -W / 2,
      W / 2,
      'body',
    );
  } else {
    const canopy = Math.min(H - 1, 11);
    const fw = Math.min(12, W * 0.36);
    const fd = Math.min(style === 'island' ? 12 : 9.5, D * 0.5);
    const fz = style === 'island' ? 0 : -D / 2 + fd / 2;
    m.span(-W / 2, W / 2, 0, lip, -D / 2, D / 2, 'body');
    // Pyramid canopy from the lip up to the flue (crisp edges).
    // Sample both rings from the flue's center (inside both of them).
    const cz = style === 'island' ? 0 : fz + 0.2;
    const bottom = implicitRing(superF(W / 2, D / 2, 16, 0, 0), 0, cz, lip, 64);
    // A collar slightly larger than the flue (flush with the wall behind a wall hood).
    const topRing =
      style === 'island'
        ? implicitRing(superF(fw / 2 + 0.4, fd / 2 + 0.4, 16, 0, fz), 0, cz, canopy, 64)
        : implicitRing(superF(fw / 2 + 0.4, fd / 2 + 0.2, 16, 0, fz + 0.2), 0, cz, canopy, 64);
    m.loft([bottom, topRing], 'body', 'out', 'normal', 35 * (Math.PI / 180));
    m.cap(topRing, 'body', 'up');
    // Flue cover up to the ceiling.
    m.span(-fw / 2, fw / 2, canopy, H, fz - fd / 2, fz + fd / 2, 'body');
    // Seam line where the telescoping flue sections meet.
    if (H - canopy > 14) m.span(-fw / 2 - 0.05, fw / 2 + 0.05, canopy + (H - canopy) * 0.55, canopy + (H - canopy) * 0.55 + 0.15, fz - fd / 2 - 0.05, fz + fd / 2 + 0.05, 'trim');
  }
  // Underside: baffle filters and lights.
  const fy = -0.12;
  const n = W >= 34 ? 3 : 2;
  const fwid = (W - 4) / n;
  for (let i = 0; i < n; i++) {
    const x0 = -W / 2 + 2 + i * fwid + 0.3;
    m.span(x0, x0 + fwid - 0.6, fy, 0, -D / 2 + 3, D / 2 - 5, 'filter');
  }
  for (const x of hoodLightXs(W, style)) m.cyl(1.3, 0.12, x, fy - 0.01, D / 2 - 2.6, 'light', 16);
  // Controls on the front lip.
  for (let i = 0; i < 4; i++) m.span(W / 2 - 9 + i * 1.8, W / 2 - 8 + i * 1.8, 0.7, 1.6, D / 2, D / 2 + 0.08, 'trim');
}

function hoodLightXs(W: number, style: HoodStyle): number[] {
  return style === 'island' ? [-W / 3, -W / 9, W / 9, W / 3] : [-W / 4, W / 4];
}

/** Range hoods are overhead: a dashed outline (and the flue above), so the range under them stays readable. */
function hoodSymbol(p: Pen, style: HoodStyle): void {
  const { w, d } = p;
  p.overheadOutline([
    [-w / 2, -d / 2],
    [w / 2, -d / 2],
    [w / 2, d / 2],
    [-w / 2, d / 2],
  ]);
  if (style !== 'under') {
    // Clicking the flue box picks the hood even over a range.
    const fw = Math.min(12, w * 0.36);
    const fd = Math.min(style === 'island' ? 12 : 9.5, d * 0.5);
    const fz = style === 'island' ? 0 : -d / 2 + fd / 2;
    p.grab(() => p.rect(-fw / 2, fz - fd / 2, fw / 2, fz + fd / 2, HIDDEN));
  }
}

function hood(id: string, name: string, variant: string, style: HoodStyle, w: number, d: number, h: number, elevation: number, cost: number): void {
  defineFixture({
    id,
    name,
    category: 'Appliances/Kitchen',
    width: w,
    depth: d,
    height: h,
    elevation,
    mount: style === 'island' ? 'ceiling' : 'wall',
    slots: { body: STAINLESS.body, trim: STAINLESS.trim, filter: 'metal-brushed', light: 'light-diffuser' },
    keywords: ['range hood', 'hood', 'vent', 'exhaust', style === 'island' ? 'island' : style === 'under' ? 'under cabinet' : 'chimney'],
    fx: { family: 'hood', variant, kind: 'Appliance', cost, toCeiling: style !== 'under', spec: `${variant}, ducted` },
    draw: (p) => hoodSymbol(p, style),
    build: (m, o) => hoodModel(m, o, style),
    lights: (o) => hoodLightXs(o.width, style).map((x) => ({ type: 'point', position: [x, -1.5, o.depth / 2 - 2.6], lumens: 180, color: '#fff1d6' })),
  });
}

hood('fx-hood-wall-30', 'Range Hood, Wall Chimney 30"', 'Wall chimney 30"', 'wall', 30, 20, 30, 66, 700);
hood('fx-hood-wall-36', 'Range Hood, Wall Chimney 36"', 'Wall chimney 36"', 'wall', 36, 20, 30, 66, 900);
hood('fx-hood-under-30', 'Range Hood, Under-Cabinet 30"', 'Under-cabinet 30"', 'under', 30, 20, 6, 60, 350);
hood('fx-hood-island-36', 'Range Hood, Island 36"', 'Island 36"', 'island', 36, 24, 30, 66, 1500);

// ---------------------------------------------------------------------------
// Wine refrigerator and beverage center

function coolerModel(m: Parts, o: PlacedObject, kind: 'wine' | 'beverage'): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const zf = D / 2 - 0.9;
  const kick = 4;
  const t = 0.8;
  const zc = zf - 1; // cabinet front
  // Open-fronted cabinet so the contents show through the glass.
  m.span(-W / 2, W / 2, kick, kick + t, -D / 2, zc, 'body');
  m.span(-W / 2, W / 2, H - t, H, -D / 2, zc, 'body');
  m.span(-W / 2, -W / 2 + t, kick, H, -D / 2, zc, 'body');
  m.span(W / 2 - t, W / 2, kick, H, -D / 2, zc, 'body');
  m.span(-W / 2, W / 2, kick, H, -D / 2, -D / 2 + t, 'body');
  m.span(-W / 2 + 0.4, W / 2 - 0.4, 0, kick, -D / 2 + 1, zc - 2.5, 'trim');
  // Interior light strip under the top.
  m.span(-W / 2 + 2, W / 2 - 2, H - t - 0.2, H - t, zc - 6, zc - 4.5, 'light');
  // Door: stainless frame around a tinted glass panel.
  const fw = 2.2;
  m.prismZ(roundedRect(W - 0.2, H - kick - 0.2, 0.5, 4, 0, (H + kick) / 2), zc, zf, 'frame', {
    holes: [roundedRect(W - 0.2 - 2 * fw, H - kick - 0.2 - 2 * fw - 1, 0.3, 3, 0, (H + kick) / 2 + 0.5)],
  });
  m.span(-W / 2 + fw, W / 2 - fw, kick + fw + 0.6, H - fw - 0.2, zc + 0.35, zc + 0.6, 'glass');
  vHandle(m, W / 2 - 1.3, kick + 6, H - 5, zf, 'handle', 0.8, 0.36);
  const inner = { x0: -W / 2 + t + 0.6, x1: W / 2 - t - 0.6, y0: kick + t + 0.8, y1: H - t - 1.5, z0: -D / 2 + t + 0.5, z1: zc - 0.6 };
  if (kind === 'wine') {
    const rows = Math.max(3, Math.floor((inner.y1 - inner.y0) / 4.4));
    const pitch = (inner.y1 - inner.y0) / rows;
    const per = Math.max(2, Math.floor((inner.x1 - inner.x0) / 3.4));
    const bx = (inner.x1 - inner.x0) / per;
    for (let r = 0; r < rows; r++) {
      const y = inner.y0 + r * pitch;
      // Slide-out rack with a wooden front.
      m.span(inner.x0, inner.x1, y, y + 0.4, inner.z0, inner.z1, 'shelf');
      m.span(inner.x0, inner.x1, y, y + 1.4, inner.z1 - 0.7, inner.z1, 'shelf');
      for (let i = 0; i < per; i++) {
        const x = inner.x0 + bx * (i + 0.5);
        const by = y + 0.4 + 1.5;
        const zb = inner.z1 - 1.2;
        m.rod([x, by, inner.z0 + 1], [x, by, zb - 4.5], 1.45, 'bottles', 10);
        m.rod([x, by, zb - 4.5], [x, by, zb - 2.8], 1.45, 'bottles', 10, 0.55);
        m.rod([x, by, zb - 2.8], [x, by, zb], 0.55, 'bottles', 8);
      }
    }
  } else {
    const shelves = 3;
    const pitch = (inner.y1 - inner.y0) / shelves;
    for (let s = 0; s < shelves; s++) {
      const y = inner.y0 + s * pitch;
      m.span(inner.x0, inner.x1, y, y + 0.25, inner.z0, inner.z1, 'shelfGlass');
      const per = Math.max(3, Math.floor((inner.x1 - inner.x0) / 3));
      const cw = (inner.x1 - inner.x0) / per;
      for (const zr of [inner.z1 - 2, inner.z1 - 5]) for (let i = 0; i < per; i++) m.cyl(1.25, Math.min(4.8, pitch - 1.2), inner.x0 + cw * (i + 0.5), y + 0.25, zr, 'cans', 12);
    }
  }
}

function cooler(id: string, name: string, variant: string, kind: 'wine' | 'beverage', w: number, cost: number): void {
  defineFixture({
    id,
    name,
    category: 'Appliances/Kitchen',
    width: w,
    depth: 24,
    height: 34.5,
    slots: {
      body: 'plastic-black',
      trim: 'plastic-black',
      frame: 'metal-stainless',
      glass: 'glass-clear',
      handle: 'metal-stainless',
      light: 'fx-fridge-light',
      shelf: 'wood-oak',
      bottles: 'fx-bottle',
      shelfGlass: 'glass-clear',
      cans: 'metal-brushed',
    },
    keywords: kind === 'wine' ? ['wine', 'cooler', 'under counter', 'fridge'] : ['beverage', 'drinks', 'cooler', 'under counter', 'fridge'],
    fx: { family: 'cooler', variant, kind: 'Appliance', frontSlot: 'handle', cost, spec: `${variant}, under-counter` },
    draw: (p) => {
      const zf = p.d / 2 - 0.9;
      p.rect(-p.w / 2, -p.d / 2, p.w / 2, zf, OUTLINE);
      p.line([-p.w / 2, zf - 1], [p.w / 2, zf - 1], DETAIL);
      p.text(0, -1.5, kind === 'wine' ? 'WINE' : 'BEV', fitText(p.w, p.d, 4, 5));
    },
    build: (m, o) => coolerModel(m, o, kind),
  });
}

cooler('fx-wine-cooler-24', 'Wine Refrigerator 24"', 'Wine 24"', 'wine', 24, 1300);
cooler('fx-wine-cooler-15', 'Wine Refrigerator 15"', 'Wine 15"', 'wine', 15, 800);
cooler('fx-beverage-center-24', 'Beverage Center 24"', 'Beverage 24"', 'beverage', 24, 1100);

export const KITCHEN_FAMILIES = ['refrigerator', 'range', 'cooktop', 'wall-oven', 'microwave', 'dishwasher', 'hood', 'cooler'];
