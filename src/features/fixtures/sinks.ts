// Sinks: bathroom (pedestal, wall-hung, vessel, drop-in, undermount) and
// kitchen (single, double, farmhouse apron, bar), plus a freestanding
// utility tub.
//
// Counter sinks follow one convention: the object's elevation is 1/2" below
// the countertop surface the rim rests on (35 1/2" for a 36" kitchen
// counter, 34" for a 34 1/2" vanity), and the basin hangs below the
// elevation (FixtureMeta.recess). Dropped on a base cabinet or vanity they
// are inserted into it (hosting.ts) and the countertop is cut to `cutout`;
// a sink standing on its own (or a farmhouse apron sink, whose counter is
// not cut) has a depth mask over the opening so the basin shows through a
// solid countertop.

import type { PlacedObject } from '../../core/model';
import { barFaucet, drain, kitchenFaucet, lavFaucet } from './common';
import { defineFixture } from './defs';
import { implicitRing, roundedRect, scaleRing, superF, type P2, type Parts, type Ring } from './geom';
import { DETAIL, FINE, OUTLINE, rrectPts, type Pen, type Pt } from './symbols';

/** Height of the countertop surface above a counter fixture's elevation. */
export const COUNTER = 0.5;

const toRing = (pts: P2[], y: number): Ring => pts.map(([x, z]) => [x, y, z]);
const n = 56;

/** "D" shape: flat-ish back (z < 0), round front, for pedestal and wall-hung basins. */
function dShape(a: number, b: number, cz = 0): (x: number, z: number) => number {
  return (x, z) => {
    const p = z - cz < 0 ? 7 : 2.6;
    return (Math.abs(x / a) ** p + Math.abs((z - cz) / b) ** p) ** (1 / p);
  };
}

// ---------------------------------------------------------------------------
// Bathroom basins (pedestal and wall-hung share the basin)

/** A vitreous china lavatory basin whose rim top is at y = top. Returns the bowl bottom height. */
function lavBasin(m: Parts, W: number, D: number, top: number): number {
  const cz = 0;
  const outerF = dShape(W / 2, D / 2, cz);
  const bz = 1.3;
  const basinF = superF(W * 0.35, D * 0.33, 2.3, 0, bz);
  const C: [number, number] = [0, 0.5];
  const ring = (F: (x: number, z: number) => number, y: number): Ring => implicitRing(F, C[0], C[1], y, n);
  const outerTop = ring(outerF, top);
  const slabBottom = top - 2.6;
  m.loft([outerTop, ring(dShape(W / 2 - 0.15, D / 2 - 0.15, cz), top - 1.2), ring(dShape(W / 2 - 0.3, D / 2 - 0.3, cz), slabBottom)], 'basin', 'out');
  const rim = ring(basinF, top);
  m.loft([outerTop, rim], 'basin', 'up');
  // Underside: the slab narrows into the bowl.
  const under1 = ring(superF(W * 0.36, D * 0.36, 2.4, 0, bz), top - 5.5);
  const under2 = ring(superF(W * 0.22, D * 0.22, 2.2, 0, bz), top - 7);
  m.loft([ring(dShape(W / 2 - 0.3, D / 2 - 0.3, cz), slabBottom), under1, under2], 'basin', 'down');
  m.cap(under2, 'basin', 'down');
  // Bowl interior.
  const floorY = top - 5.4;
  const inner = [rim, ring(superF(W * 0.34, D * 0.31, 2.3, 0, bz), top - 1), ring(superF(W * 0.29, D * 0.25, 2.2, 0, bz), top - 3.4), ring(superF(W * 0.17, D * 0.14, 2.1, 0, bz), floorY)];
  m.loft(inner, 'basin', 'in');
  m.cap(inner[3], 'basin', 'up');
  drain(m, 0, floorY, bz, 0.8, 'faucet');
  // Overflow slot on the front inner wall.
  m.cbox(0, top - 1.6, bz + D * 0.31 - 0.25, 1.6, 0.35, 0.3, 'faucet');
  return top - 7;
}

function lavSymbol(p: Pen): void {
  const { w, d } = p;
  const pts: Pt[] = [];
  for (const [x, , z] of implicitRing(dShape(w / 2, d / 2), 0, 0.5, 0, 48)) pts.push([x, z]);
  p.poly(pts, OUTLINE);
  p.poly(
    implicitRing(superF(w * 0.35, d * 0.33, 2.3, 0, 1.3), 0, 0.5, 0, 40).map(([x, , z]) => [x, z] as Pt),
    DETAIL,
  );
  p.circle(0, 1.3, 0.8, FINE);
  p.circle(0, -d / 2 + 2.2, 0.8, FINE);
  for (const s of [-4, 4]) p.circle(s, -d / 2 + 2.2, 0.7, FINE);
}

defineFixture({
  id: 'fx-sink-pedestal',
  name: 'Sink, Pedestal',
  category: 'Plumbing/Bath',
  width: 24,
  depth: 19,
  height: 40,
  slots: { basin: 'porcelain-white', faucet: 'metal-chrome' },
  keywords: ['sink', 'lavatory', 'pedestal', 'bathroom', 'basin'],
  fx: { family: 'bath-sink', variant: 'Pedestal', kind: 'Plumbing', frontSlot: 'basin', cost: 450, spec: 'Vitreous china pedestal lavatory, widespread faucet' },
  draw: (p) => lavSymbol(p),
  build: (m, o) => {
    const W = 24;
    const D = 19;
    const top = 34;
    m.setScale(o.width / W, o.height / 40, o.depth / D);
    const bottom = lavBasin(m, W, D, top);
    m.lathe(
      [
        [5.4, 0],
        [5.4, 0.5],
        [4.6, 1.4],
        [3.5, 5],
        [3.0, 14],
        [3.15, 21],
        [3.9, 24.5],
        [4.5, bottom + 0.4],
        [3.8, bottom + 0.6],
      ],
      'basin',
      { seg: 40, at: [0, 0, -0.6], sz: 0.82 },
    );
    lavFaucet(m, [0, top, -D / 2 + 2.2], 'faucet', 'widespread');
  },
});

defineFixture({
  id: 'fx-sink-wall-hung',
  name: 'Sink, Wall-Hung',
  category: 'Plumbing/Bath',
  width: 20,
  depth: 18,
  height: 16,
  elevation: 24,
  mount: 'wall',
  slots: { basin: 'porcelain-white', faucet: 'metal-chrome' },
  keywords: ['sink', 'lavatory', 'wall hung', 'wall mount', 'bathroom', 'ada'],
  fx: { family: 'bath-sink', variant: 'Wall-hung', kind: 'Plumbing', frontSlot: 'basin', cost: 380, spec: 'Wall-hung lavatory, exposed chrome trap' },
  draw: (p) => lavSymbol(p),
  build: (m, o) => {
    const W = 20;
    const D = 18;
    const top = 10;
    m.setScale(o.width / W, o.height / 16, o.depth / D);
    const bottom = lavBasin(m, W, D, top);
    lavFaucet(m, [0, top, -D / 2 + 2.2], 'faucet', 'single');
    // Exposed P-trap into the wall.
    m.tube(
      [
        [0, bottom + 0.5, 1.3],
        [0, bottom - 0.5, 1.3],
        [0, 1.4, 1.2],
        [0, 0.4, 0.2],
        [0, 1.2, -1.2],
        [0, 1.8, -2.4],
        [0, 1.8, -D / 2],
      ],
      0.65,
      'faucet',
      { seg: 40, radial: 10 },
    );
    m.rod([0, 1.8, -D / 2], [0, 1.8, -D / 2 + 0.4], 1.4, 'faucet', 18);
  },
});

defineFixture({
  id: 'fx-sink-vessel',
  name: 'Sink, Vessel',
  category: 'Plumbing/Bath',
  width: 16,
  depth: 20,
  height: 12.5,
  elevation: 34.5,
  slots: { basin: 'porcelain-white', faucet: 'metal-chrome' },
  keywords: ['sink', 'vessel', 'bowl', 'lavatory', 'bathroom', 'countertop'],
  fx: { family: 'bath-sink', variant: 'Vessel', kind: 'Plumbing', counter: 'on', frontSlot: 'basin', cost: 420, spec: 'Round vessel bowl on the counter, tall faucet' },
  draw: (p) => {
    const r = Math.min(p.w, p.d) / 2;
    const cz = p.d / 2 - r;
    p.circle(0, cz, r, OUTLINE, 48);
    p.circle(0, cz, r - 0.5, DETAIL, 48);
    p.circle(0, cz, 0.8, FINE);
    p.rect(-1.2, -p.d / 2 + 0.3, 1.2, -p.d / 2 + 2.7, { ...FINE, fill: '#ffffff' });
    p.line([0, -p.d / 2 + 2.7], [0, -p.d / 2 + 8.2], FINE);
  },
  build: (m, o) => {
    const R = 8;
    const cz = 10 - R;
    m.setScale(o.width / 16, o.height / 12.5, o.depth / 20);
    m.lathe(
      [
        [0, 0],
        [3.0, 0],
        [3.4, 0.25],
        [5.6, 1.3],
        [7.2, 3.0],
        [7.85, 4.8],
        [8.0, 5.6],
        [7.78, 5.78],
        [7.55, 5.4],
        [7.1, 3.3],
        [5.6, 1.85],
        [3.0, 0.78],
        [0, 0.62],
      ],
      'basin',
      { seg: 48, at: [0, 0, cz] },
    );
    drain(m, 0, 0.62, cz, 0.85, 'faucet');
    lavFaucet(m, [0, 0, -10 + 1.5], 'faucet', 'vessel');
  },
});

/** Drop-in (self-rimming) or undermount oval basin in a vanity top. */
function counterLav(m: Parts, o: PlacedObject, under: boolean): void {
  const W = o.width;
  const D = o.depth;
  const c = COUNTER;
  const a = W / 2 - (under ? 1.25 : 0.25);
  const b = (D - 4.5) / 2 - (under ? 0.75 : 0);
  const cz = D / 2 - b - (under ? 1 : 0.25);
  const C: [number, number] = [0, cz];
  const ring = (F: (x: number, z: number) => number, y: number): Ring => implicitRing(F, C[0], C[1], y, n);
  const p = under ? 3.2 : 2.2;
  let opening: Ring;
  let start: Ring;
  let k: number;
  if (under) {
    // The countertop's cut edge is the visible edge; the bowl starts just below it
    // and its mounting flange (hidden under the counter) spreads to the full size.
    opening = ring(superF(a, b, p, 0, cz), c);
    start = ring(superF(a, b, p, 0, cz), c - 1.2);
    m.loft([opening, start], 'basin', 'in', 'basin');
    const flange = ring(superF(W / 2 - 0.1, (D - 4.5) / 2 + 0.25, p, 0, cz), c - 1.5);
    m.loft([ring(superF(a, b, p, 0, cz), c - 1.5), flange], 'basin', 'up', 'basin');
    m.loft([flange, ring(superF(W / 2 - 0.1, (D - 4.5) / 2 + 0.25, p, 0, cz), c - 1.9)], 'basin', 'out', 'basin');
    k = 0.2;
  } else {
    // Rolled rim resting on the counter.
    const outer = ring(superF(a, b, p, 0, cz), c);
    const lip = ring(superF(a - 0.4, b - 0.4, p, 0, cz), c + 0.38);
    opening = ring(superF(a - 1.5, b - 1.5, p, 0, cz), c + 0.3);
    m.loft([outer, lip], 'basin', 'out');
    m.loft([lip, opening], 'basin', 'up');
    start = opening;
    k = 1.5;
  }
  const depth = 5.5;
  const bowl = [
    start,
    ring(superF(a - k - 0.2, b - k - 0.3, p, 0, cz), start[0][1] - 1.6),
    ring(superF((a - k) * 0.78, (b - k) * 0.72, 2.2, 0, cz), c - depth + 1.6),
    ring(superF((a - k) * 0.45, (b - k) * 0.4, 2.1, 0, cz), c - depth),
  ];
  m.loft(bowl, 'basin', 'in', 'basin');
  m.cap(bowl[3], 'basin', 'up', 'basin');
  drain(m, 0, c - depth, cz, 0.8, 'faucet', 'basin');
  m.mask(opening, 'basin');
  lavFaucet(m, [0, c, -D / 2 + 2], 'faucet', under ? 'widespread' : 'single');
}

/** The countertop cut-out of a drop-in (under the rim) or undermount (the visible edge) basin. */
function lavCutout(o: PlacedObject, under: boolean): P2[] {
  const W = o.width;
  const D = o.depth;
  const a = W / 2 - (under ? 1.25 : 0.25);
  const b = (D - 4.5) / 2 - (under ? 0.75 : 0);
  const cz = D / 2 - b - (under ? 1 : 0.25);
  const inset = under ? 0 : 0.75;
  return implicitRing(superF(a - inset, b - inset, under ? 3.2 : 2.2, 0, cz), 0, cz, 0, 40).map(([x, , z]) => [x, z] as P2);
}

function counterLavSymbol(p: Pen, under: boolean): void {
  const { w, d } = p;
  const a = w / 2 - (under ? 1.25 : 0.25);
  const b = (d - 4.5) / 2 - (under ? 0.75 : 0);
  const cz = d / 2 - b - (under ? 1 : 0.25);
  const sp = (A: number, B: number, pp: number): Pt[] => implicitRing(superF(A, B, pp, 0, cz), 0, cz, 0, 48).map(([x, , z]) => [x, z]);
  if (under) {
    // The counter surrounds it: the opening is the visible edge; the bowl rim is hidden.
    p.poly(sp(a, b, 3.2), { ...OUTLINE });
    p.poly(sp(a - 1.5, b - 1.5, 3), FINE);
  } else {
    p.poly(sp(a, b, 2.2), OUTLINE);
    p.poly(sp(a - 1.5, b - 1.5, 2.2), DETAIL);
  }
  p.circle(0, cz, 0.8, FINE);
  p.circle(0, -d / 2 + 2, 0.7, FINE);
  if (under) for (const s of [-4, 4]) p.circle(s, -d / 2 + 2, 0.6, FINE);
}

defineFixture({
  id: 'fx-sink-drop-in-oval',
  name: 'Sink, Drop-In Oval',
  category: 'Plumbing/Bath',
  width: 20,
  depth: 20,
  height: 6.8,
  elevation: 34,
  slots: { basin: 'porcelain-white', faucet: 'metal-chrome' },
  keywords: ['sink', 'drop-in', 'self rimming', 'oval', 'vanity', 'lavatory', 'countertop'],
  fx: { family: 'bath-sink', variant: 'Drop-in oval', kind: 'Plumbing', recess: 5.5, counter: 'in', frontSlot: 'basin', cost: 280, spec: 'Self-rimming oval lavatory, single-hole faucet' },
  draw: (p) => counterLavSymbol(p, false),
  build: (m, o) => counterLav(m, o, false),
  cutout: (o) => lavCutout(o, false),
});

defineFixture({
  id: 'fx-sink-undermount-bath',
  name: 'Sink, Undermount Bath',
  category: 'Plumbing/Bath',
  width: 19,
  depth: 19,
  height: 6.5,
  elevation: 34,
  slots: { basin: 'porcelain-white', faucet: 'metal-chrome' },
  keywords: ['sink', 'undermount', 'vanity', 'lavatory', 'rectangular', 'countertop'],
  fx: { family: 'bath-sink', variant: 'Undermount', kind: 'Plumbing', recess: 5.5, counter: 'in', frontSlot: 'basin', cost: 320, spec: 'Undermount lavatory, widespread faucet' },
  draw: (p) => counterLavSymbol(p, true),
  build: (m, o) => counterLav(m, o, true),
  cutout: (o) => lavCutout(o, true),
});

// ---------------------------------------------------------------------------
// Kitchen sinks

interface Bowl {
  cx: number;
  cz: number;
  w: number;
  d: number;
}

/** Bowl layout of a kitchen sink: the faucet deck is at the back. */
export function kitchenBowls(W: number, D: number, count: 1 | 2, back = 4.5, front = 1.75, side = 1.5, divider = 2): Bowl[] {
  const d = D - back - front;
  const cz = -D / 2 + back + d / 2;
  if (count === 1) return [{ cx: 0, cz, w: W - 2 * side, d }];
  const w = (W - 2 * side - divider) / 2;
  return [
    { cx: -(w / 2 + divider / 2), cz, w, d },
    { cx: w / 2 + divider / 2, cz, w, d },
  ];
}

/** A stainless drop-in sink: rim on the counter, bowls hanging below. */
function stainlessSink(m: Parts, o: PlacedObject, bowls: Bowl[], depth: number, faucet: 'kitchen' | 'bar'): void {
  const W = o.width;
  const D = o.depth;
  const c = COUNTER;
  const rimTop = c + 0.28;
  const holes = bowls.map((b) => roundedRect(b.w, b.d, 1.6, 6, b.cx, b.cz));
  m.prismY(roundedRect(W, D, 1.4, 6), c, rimTop, 'sink', { holes, bevel: 0.08 });
  for (let i = 0; i < bowls.length; i++) {
    const b = bowls[i];
    const top = toRing(holes[i], rimTop);
    const bottom = scaleRing(top, 0.96, 0.94, rimTop - depth);
    m.loft([top, scaleRing(top, 0.985, 0.98, rimTop - depth * 0.4), bottom], 'sink', 'in', 'basin', 25 * (Math.PI / 180));
    m.cap(bottom, 'sink', 'up', 'basin');
    drain(m, b.cx, rimTop - depth, b.cz + b.d * 0.12, Math.min(1.75, b.w * 0.12), 'faucet', 'basin');
    m.mask(top, 'sink');
  }
  const fz = -D / 2 + (D - bowls[0].d - 1.75) / 2;
  if (faucet === 'kitchen') kitchenFaucet(m, [0, rimTop, fz], 'faucet', { reach: Math.min(9.5, D * 0.42), height: Math.min(15, o.height - c - 0.5) });
  else barFaucet(m, [0, rimTop, fz], 'faucet');
}

function sinkSymbol(p: Pen, bowls: Bowl[], faucet: boolean): void {
  p.rrect(0, 0, p.w, p.d, 1.4, OUTLINE);
  for (const b of bowls) {
    p.poly(rrectPts(b.cx, b.cz, b.w, b.d, 1.6), DETAIL);
    p.circle(b.cx, b.cz + b.d * 0.12, Math.min(1.75, b.w * 0.12), FINE);
  }
  if (faucet) {
    const fz = -p.d / 2 + (p.d - bowls[0].d - 1.75) / 2;
    p.circle(0, fz, 1.1, FINE);
    p.line([0, fz], [0, fz + Math.min(9.5, p.d * 0.42)], FINE);
  }
}

function kitchenSink(id: string, name: string, variant: string, w: number, d: number, count: 1 | 2, depth: number, cost: number, keywords: string[], bar = false): void {
  defineFixture({
    id,
    name,
    category: 'Plumbing/Kitchen',
    width: w,
    depth: d,
    height: bar ? 11 : 15.5,
    elevation: 35.5,
    slots: { sink: 'metal-stainless', faucet: 'metal-chrome' },
    keywords: ['sink', 'kitchen', 'stainless', 'drop-in', 'countertop', ...keywords],
    fx: { family: bar ? 'bar-sink' : 'kitchen-sink', variant, kind: 'Plumbing', recess: depth - 0.28, counter: 'in', frontSlot: 'sink', cost, spec: `${variant}, ${depth}" deep, stainless` },
    draw: (p) => sinkSymbol(p, kitchenBowls(p.w, p.d, count, bar ? 3.2 : 4.5, bar ? 1.4 : 1.75, bar ? 1.4 : 1.5), true),
    build: (m, o) => stainlessSink(m, o, kitchenBowls(o.width, o.depth, count, bar ? 3.2 : 4.5, bar ? 1.4 : 1.75, bar ? 1.4 : 1.5), depth, bar ? 'bar' : 'kitchen'),
    // Cut under the rim, 1" in from its edge.
    cutout: (o) => roundedRect(o.width - 2, o.depth - 2, 1, 6),
  });
}

kitchenSink('fx-sink-kitchen-single-33', 'Kitchen Sink, Single Bowl 33"', 'Single bowl 33"', 33, 22, 1, 9, 450, ['single bowl']);
kitchenSink('fx-sink-kitchen-double-33', 'Kitchen Sink, Double Bowl 33"', 'Double bowl 33"', 33, 22, 2, 9, 500, ['double bowl', 'two bowl']);
kitchenSink('fx-sink-bar-15', 'Bar Sink 15"', 'Bar sink 15"', 15, 15, 1, 6, 300, ['bar', 'prep', 'island'], true);

// Farmhouse (apron front) fireclay sink.
defineFixture({
  id: 'fx-sink-farmhouse-33',
  name: 'Kitchen Sink, Farmhouse Apron 33"',
  category: 'Plumbing/Kitchen',
  width: 33,
  depth: 25.5,
  height: 15.5,
  elevation: 35.5,
  slots: { sink: 'porcelain-white', faucet: 'metal-chrome' },
  keywords: ['sink', 'kitchen', 'farmhouse', 'apron', 'fireclay', 'country'],
  fx: { family: 'kitchen-sink', variant: 'Farmhouse apron 33"', kind: 'Plumbing', recess: 9.25, counter: 'in', frontSlot: 'sink', cost: 900, spec: 'Fireclay apron-front, single bowl' },
  draw: (p) => {
    const back = 3;
    // The whole footprint (faucet zone included) is clickable.
    p.rect(-p.w / 2, -p.d / 2, p.w / 2, p.d / 2, {});
    p.rrect(0, back / 2, p.w, p.d - back, 1, OUTLINE);
    p.rrect(0, back / 2, p.w - 2.2, p.d - back - 2.2, 1.6, DETAIL);
    p.circle(0, back / 2 + 2.5, 1.75, FINE);
    p.circle(0, -p.d / 2 + 1.5, 1.1, FINE);
    p.line([0, -p.d / 2 + 1.5], [0, -p.d / 2 + 10], FINE);
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const c = COUNTER;
    const back = 3;
    const top = c + 0.25;
    const bottom = c - 9.25;
    const outer = roundedRect(W, D - back, 1, 6, 0, back / 2);
    const bowl = roundedRect(W - 2.2, D - back - 2.2, 1.6, 6, 0, back / 2);
    m.prismY(outer, bottom, top, 'sink', { holes: [bowl], bevel: 0.3, pass: 'basin' });
    const floorY = bottom + 1;
    m.cap(toRing(bowl, floorY), 'sink', 'up', 'basin');
    drain(m, 0, floorY, back / 2 + 2.5, 1.75, 'faucet', 'basin');
    m.mask(toRing(bowl, top), 'sink');
    kitchenFaucet(m, [0, c, -D / 2 + 1.5], 'faucet', { reach: 10, height: Math.min(15, o.height - c - 0.5) });
  },
});

// ---------------------------------------------------------------------------
// Freestanding utility tub

defineFixture({
  id: 'fx-sink-utility-24',
  name: 'Utility Sink, Freestanding',
  category: 'Plumbing/Kitchen',
  width: 24,
  depth: 22,
  height: 40,
  slots: { basin: 'plastic-white', legs: 'plastic-white', faucet: 'metal-chrome' },
  keywords: ['utility', 'laundry tub', 'mop sink', 'garage', 'sink', 'freestanding'],
  fx: { family: 'utility-sink', variant: 'Freestanding tub', kind: 'Plumbing', frontSlot: 'basin', cost: 250, spec: 'Molded tub on legs, 2-handle faucet' },
  draw: (p) => {
    p.rrect(0, 0, p.w, p.d, 2, OUTLINE);
    p.rrect(0, 1.2, p.w - 4, p.d - 6.4, 2.6, DETAIL);
    p.circle(0, 2.5, 1, FINE);
    p.circle(0, -p.d / 2 + 1.8, 0.9, FINE);
    for (const s of [-4, 4]) p.circle(s, -p.d / 2 + 1.8, 0.7, FINE);
  },
  build: (m, o) => {
    const W = 24;
    const D = 22;
    m.setScale(o.width / W, o.height / 40, o.depth / D);
    const top = 34;
    const base = 21;
    const C: [number, number] = [0, 1];
    const ring = (a: number, b: number, p: number, cz: number, y: number): Ring => implicitRing(superF(a, b, p, 0, cz), C[0], C[1], y, n);
    const outerTop = ring(W / 2, D / 2, 6, 0, top);
    m.loft([ring(W / 2 - 1.6, D / 2 - 1.4, 5, 0.3, base), ring(W / 2 - 0.4, D / 2 - 0.4, 6, 0, top - 2), ring(W / 2 - 0.1, D / 2 - 0.1, 6, 0, top - 0.5), outerTop], 'basin', 'out');
    m.cap(ring(W / 2 - 1.6, D / 2 - 1.4, 5, 0.3, base), 'basin', 'down');
    const rim = ring(W / 2 - 2, D / 2 - 3.2, 5, 1.2, top);
    m.loft([outerTop, rim], 'basin', 'up');
    const floor = ring(W / 2 - 3.5, D / 2 - 4.6, 4.5, 1.6, base + 1.4);
    m.loft([rim, ring(W / 2 - 2.6, D / 2 - 3.7, 5, 1.3, top - 4), floor], 'basin', 'in');
    m.cap(floor, 'basin', 'up');
    drain(m, 0, base + 1.4, 2.5, 1, 'faucet');
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) {
        m.rod([sx * (W / 2 - 1.5), 0.4, sz * (D / 2 - 1.5)], [sx * (W / 2 - 2.6), base + 0.5, sz * (D / 2 - 2.6)], 0.75, 'legs', 10);
        m.cyl(1.1, 0.4, sx * (W / 2 - 1.5), 0, sz * (D / 2 - 1.5), 'legs', 12);
      }
    lavFaucet(m, [0, top, -D / 2 + 1.8], 'faucet', 'widespread');
  },
});

export const SINK_FAMILIES = ['bath-sink', 'kitchen-sink', 'bar-sink', 'utility-sink'];
