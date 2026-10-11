// Bathroom fixtures: toilets (elongated, round, wall-hung), bidet, bathtubs
// (alcove, whirlpool, corner, freestanding, clawfoot, drop-in with deck) and
// showers (stalls with pan, surround walls and a glass door; curbless
// walk-in with a fixed glass panel).

import type { PlacedObject } from '../../core/model';
import { drain, lavFaucet, romanFiller, showerHead, tubSpout, valveTrim } from './common';
import type { Field } from '../../core/registry';
import { bool, defineFixture, str, type PropEditor } from './defs';
import { implicitRing, loftGeometry, capGeometry, roundedRect, superF, superRing, DEG, type P2, type Parts, type Ring } from './geom';
import { DETAIL, FINE, HIDDEN, OUTLINE, type Pen, type Pt } from './symbols';

const PORCELAIN = { porcelain: 'porcelain-white', seat: 'plastic-white', chrome: 'metal-chrome' };
const N = 56;

const xz = (r: Ring): Pt[] => r.map(([x, , z]) => [x, z]);

/** Height of the underside of a wall-hung toilet bowl above the floor. */
const WALL_BOWL_Y = 9;

// ---------------------------------------------------------------------------
// Toilets and bidet

type Bowl = 'elongated' | 'round';

interface BowlSpec {
  /** Nominal size the model is built at (then stretched to the object). */
  W: number;
  D: number;
  H: number;
  rimY: number;
  rimA: number;
  rimB: number;
  /** Bowl center (z) at the rim. */
  zc: number;
}

function bowlSpec(kind: Bowl | 'wall' | 'bidet'): BowlSpec {
  switch (kind) {
    case 'round':
      return { W: 19, D: 28, H: 30, rimY: 15, rimA: 7.1, rimB: 8.6, zc: 14 - 0.35 - 8.6 };
    case 'wall':
      // Built from the floor up; the object's elevation is the underside of the bowl (WALL_BOWL_Y).
      return { W: 15, D: 22, H: 45 - WALL_BOWL_Y, rimY: 16, rimA: 7.1, rimB: 9.6, zc: 11 - 0.35 - 9.6 };
    case 'bidet':
      return { W: 15, D: 22, H: 21.5, rimY: 15, rimA: 6.9, rimB: 8.4, zc: 11 - 0.3 - 8.4 };
    default:
      return { W: 20, D: 30, H: 30, rimY: 15, rimA: 7.2, rimB: 9.6, zc: 15 - 0.35 - 9.6 };
  }
}

/** Rings sampled about a common point inside every bowl ring. */
function bowlRing(s: BowlSpec, a: number, b: number, p: number, cz: number, y: number): Ring {
  return implicitRing(superF(a, b, p, 0, cz), 0, s.zc - 1.5, y, N);
}

/** Pedestal + bowl shell of a floor-standing toilet or bidet, up to the rim; returns the rim's inner ring. */
function floorBowl(m: Parts, s: BowlSpec, footBack: number): Ring {
  const { rimY, rimA, rimB, zc } = s;
  const k = rimY / 15;
  const rings = [
    bowlRing(s, 4.9, rimB * 1.02, 2.4, zc - footBack, 0),
    bowlRing(s, 4.7, rimB * 1.0, 2.4, zc - footBack, 1.0),
    bowlRing(s, 4.5, rimB * 0.93, 2.4, zc - footBack * 0.78, 6 * k),
    bowlRing(s, 5.9, rimB * 0.93, 2.3, zc - footBack * 0.38, 10.5 * k),
    bowlRing(s, rimA - 0.2, rimB * 0.99, 2.2, zc - 0.25, 13.6 * k),
    bowlRing(s, rimA, rimB, 2.2, zc, rimY - 0.3),
    bowlRing(s, rimA + 0.03, rimB + 0.03, 2.2, zc, rimY),
  ];
  m.loft(rings, 'porcelain', 'out');
  m.cap(rings[0], 'porcelain', 'down');
  const inner = bowlRing(s, rimA - 1.75, rimB - 2.3, 2.2, zc + 0.4, rimY);
  m.loft([rings[6], inner], 'porcelain', 'up');
  return inner;
}

/** Bowl interior below the rim (visible when the lid is up, and on a bidet). */
function bowlInterior(m: Parts, s: BowlSpec, inner: Ring, water: number): void {
  const { rimA, rimB, zc, rimY } = s;
  const rings = [inner, bowlRing(s, rimA - 2.2, rimB - 2.9, 2.2, zc + 0.5, rimY - 1.4), bowlRing(s, rimA - 3.5, rimB - 4.6, 2.1, zc + 0.9, water)];
  m.loft(rings, 'porcelain', 'in');
  m.cap(rings[2], 'porcelain', 'up');
}

/** Seat ring and (closed or raised) lid on a rim at s.rimY. */
function seatAndLid(m: Parts, s: BowlSpec, lidOpen: boolean): void {
  const { rimA, rimB, zc, rimY: y } = s;
  const R = (a: number, b: number, cz: number, yy: number, p = 2.2): Ring => bowlRing(s, a, b, p, cz, yy);
  const o0 = R(rimA + 0.15, rimB + 0.15, zc, y + 0.02);
  const o1 = R(rimA + 0.1, rimB + 0.1, zc, y + 0.75);
  const t = R(rimA - 0.15, rimB - 0.15, zc, y + 0.95);
  const i0 = R(rimA - 2.35, rimB - 2.9, zc + 0.5, y + 0.95, 2.1);
  const i1 = R(rimA - 2.5, rimB - 3.05, zc + 0.5, y + 0.5, 2.1);
  const i2 = R(rimA - 2.4, rimB - 2.95, zc + 0.5, y + 0.02, 2.1);
  m.loft([o0, o1, t], 'seat', 'out');
  m.loft([t, i0], 'seat', 'up');
  m.loft([i0, i1, i2], 'seat', 'in');
  m.loft([i2, o0], 'seat', 'down');
  const hz = zc - rimB + 0.4;
  for (const x of [-3.2, 3.2]) m.cbox(x, y + 0.7, hz - 0.3, 1.2, 0.9, 1.6, 'chrome');
  // The lid: a shallow dome, closed over the seat or raised against the tank.
  const l0 = R(rimA + 0.08, rimB + 0.08, 0, 0);
  const l1 = R(rimA + 0.02, rimB + 0.02, 0, 0.45);
  const l2 = R(rimA - 0.4, rimB - 0.45, 0, 0.72);
  const lid = [loftGeometry([l0, l1, l2], 'out'), capGeometry(l2, 'up'), capGeometry(l0, 'down')];
  for (const g of lid) {
    // Built about z = 0; move the hinge edge to the back of the seat.
    g.translate(0, 0, rimB + 0.08);
    if (lidOpen) g.rotateX(-100 * DEG);
    g.translate(0, y + 0.97, hz - 0.4);
    m.add(g, 'seat');
  }
}

function toiletModel(m: Parts, o: PlacedObject, kind: Bowl): void {
  const s = bowlSpec(kind);
  m.setScale(o.width / s.W, o.height / s.H, o.depth / s.D);
  const lidOpen = str(o, 'lid', 'closed', ['closed', 'open'] as const) === 'open';
  const tw = kind === 'elongated' ? 19 : 18.5;
  const td = 8.25;
  const zt0 = -s.D / 2 + 0.75;
  const zt1 = zt0 + td;
  const tc = (zt0 + zt1) / 2;
  m.prismY(roundedRect(tw, td, 1.4, 5, 0, tc), s.rimY + 0.6, s.H - 1.0, 'porcelain', { bevel: 0.5 });
  m.prismY(roundedRect(tw + 0.6, td + 0.8, 1.6, 5, 0, tc + 0.1), s.H - 1.0, s.H, 'porcelain', { bevel: 0.35 });
  // Trip lever.
  m.rod([-tw / 2 + 2.6, s.H - 4.2, zt1 - 0.1], [-tw / 2 + 2.6, s.H - 4.2, zt1 + 0.45], 0.9, 'chrome', 16);
  m.rod([-tw / 2 + 2.6, s.H - 4.2, zt1 + 0.4], [-tw / 2 + 5.8, s.H - 4.5, zt1 + 0.55], 0.28, 'chrome', 8);
  // Rear deck the tank sits on.
  m.prismY(roundedRect(10, s.zc - s.rimB - zt1 + 2.4, 1.6, 4, 0, (zt1 + s.zc - s.rimB) / 2), 8, s.rimY + 0.6, 'porcelain', { bevel: 0.4 });
  const inner = floorBowl(m, s, 2.75);
  if (lidOpen) bowlInterior(m, s, inner, 10.5);
  seatAndLid(m, s, lidOpen);
}

function toiletSymbol(p: Pen, kind: Bowl | 'wall'): void {
  const s = bowlSpec(kind);
  const sx = p.w / s.W;
  const sz = p.d / s.D;
  const S = (pts: Pt[]): Pt[] => pts.map(([x, z]) => [x * sx, z * sz]);
  if (kind !== 'wall') {
    const tw = kind === 'elongated' ? 19 : 18.5;
    const td = 8.25;
    const zt0 = -s.D / 2 + 0.75;
    const zt1 = zt0 + td;
    // The deck joining the bowl to the tank, then the tank over it.
    p.poly(S(roundedRect(10, s.zc - s.rimB - zt1 + 2.4, 1.6, 4, 0, (zt1 + s.zc - s.rimB) / 2)), OUTLINE);
    p.poly(S(roundedRect(tw + 0.6, td + 0.8, 1.6, 5, 0, zt0 + td / 2 + 0.1)), OUTLINE);
    p.line(S([[-tw / 2 + 2.6, zt0 + td]])[0], S([[-tw / 2 + 5.8, zt0 + td + 0.5]])[0], FINE);
  } else {
    p.poly(S(roundedRect(9.8, 0.45, 0.1, 1, 0, -s.D / 2 + 0.22)), DETAIL);
    p.poly(S(roundedRect(12.5, 4.5, 1.5, 4, 0, -s.D / 2 + 2.25)), OUTLINE);
  }
  p.poly(S(xz(bowlRing(s, s.rimA + 0.15, s.rimB + 0.15, 2.2, s.zc, 0))), OUTLINE);
  p.poly(S(xz(bowlRing(s, s.rimA - 2.4, s.rimB - 2.95, 2.1, s.zc + 0.5, 0))), DETAIL);
  p.poly(S(xz(bowlRing(s, s.rimA - 3.5, s.rimB - 4.6, 2.1, s.zc + 0.9, 0))), FINE);
}

function toilet(id: string, name: string, variant: string, kind: Bowl, cost: number): void {
  const s = bowlSpec(kind);
  defineFixture({
    id,
    name,
    category: 'Plumbing/Bath',
    width: s.W,
    depth: s.D,
    height: s.H,
    slots: PORCELAIN,
    defaultProps: { lid: 'closed' },
    keywords: ['toilet', 'water closet', 'wc', 'commode', kind],
    fx: { family: 'toilet', variant, kind: 'Plumbing', frontSlot: 'seat', cost, spec: `${variant}, two-piece, 1.28 gpf` },
    draw: (p) => toiletSymbol(p, kind),
    build: (m, o) => toiletModel(m, o, kind),
    fields: (_app, o, edit) => [
      {
        kind: 'select',
        label: 'Lid',
        value: str(o, 'lid', 'closed', ['closed', 'open'] as const),
        options: [
          { value: 'closed', label: 'Closed' },
          { value: 'open', label: 'Raised' },
        ],
        set: (v) => edit((x) => (x.props = { ...x.props, lid: v })),
      },
    ],
  });
}

toilet('fx-toilet-elongated', 'Toilet, Elongated', 'Elongated', 'elongated', 450);
toilet('fx-toilet-round', 'Toilet, Round', 'Round front', 'round', 320);

defineFixture({
  id: 'fx-toilet-wall-hung',
  name: 'Toilet, Wall-Hung',
  category: 'Plumbing/Bath',
  width: 15,
  depth: 22,
  height: 45 - WALL_BOWL_Y,
  elevation: WALL_BOWL_Y,
  mount: 'wall',
  slots: { ...PORCELAIN, flush: 'plastic-white' },
  defaultProps: { lid: 'closed' },
  keywords: ['toilet', 'wall hung', 'wall mount', 'in-wall tank', 'carrier', 'modern', 'wc'],
  fx: { family: 'toilet', variant: 'Wall-hung', kind: 'Plumbing', frontSlot: 'seat', cost: 1200, spec: 'Wall-hung bowl, in-wall carrier and tank, dual flush' },
  draw: (p) => toiletSymbol(p, 'wall'),
  build: (m, o) => {
    const s = bowlSpec('wall');
    m.setScale(o.width / s.W, o.height / s.H, o.depth / s.D);
    m.within([0, -WALL_BOWL_Y, 0], 0, () => wallHungToilet(m, o, s));
  },
  fields: (_app, o, edit) => [
    {
      kind: 'select',
      label: 'Lid',
      value: str(o, 'lid', 'closed', ['closed', 'open'] as const),
      options: [
        { value: 'closed', label: 'Closed' },
        { value: 'open', label: 'Raised' },
      ],
      set: (v) => edit((x) => (x.props = { ...x.props, lid: v })),
    },
  ],
});

function wallHungToilet(m: Parts, o: PlacedObject, s: BowlSpec): void {
  const lidOpen = str(o, 'lid', 'closed', ['closed', 'open'] as const) === 'open';
  const R = (a: number, b: number, p: number, cz: number, y: number): Ring => bowlRing(s, a, b, p, cz, y);
  const rings = [R(5.0, 8.2, 2.6, s.zc + 0.4, 9), R(6.4, 9.1, 2.5, s.zc + 0.1, 10.4), R(7.0, 9.55, 2.3, s.zc, 13), R(s.rimA, s.rimB, 2.2, s.zc, s.rimY - 0.3), R(s.rimA + 0.03, s.rimB + 0.03, 2.2, s.zc, s.rimY)];
  m.loft(rings, 'porcelain', 'out');
  m.cap(rings[0], 'porcelain', 'down');
  const inner = R(s.rimA - 1.75, s.rimB - 2.3, 2.2, s.zc + 0.4, s.rimY);
  m.loft([rings[4], inner], 'porcelain', 'up');
  if (lidOpen) bowlInterior(m, s, inner, s.rimY - 5);
  // Back block against the wall.
  m.prismY(roundedRect(12.5, 4.5, 1.5, 4, 0, -s.D / 2 + 2.25), 9.6, s.rimY + 0.4, 'porcelain', { bevel: 0.4 });
  seatAndLid(m, s, lidOpen);
  // Flush plate on the wall.
  m.prismZ(roundedRect(9.8, 6.5, 0.6, 4, 0, 41.5), -s.D / 2, -s.D / 2 + 0.45, 'flush', { bevel: 0.1 });
  for (const x of [-2.4, 2.4]) m.prismZ(roundedRect(4.3, 5.5, 0.5, 3, x, 41.5), -s.D / 2 + 0.45, -s.D / 2 + 0.62, 'chrome', { bevel: 0.05 });
}

defineFixture({
  id: 'fx-bidet',
  name: 'Bidet',
  category: 'Plumbing/Bath',
  width: 15,
  depth: 22,
  height: 21.5,
  slots: PORCELAIN,
  keywords: ['bidet', 'bathroom', 'washlet'],
  fx: { family: 'bidet', variant: 'Floor-mounted', kind: 'Plumbing', frontSlot: 'porcelain', cost: 650, spec: 'Floor-mounted bidet, single-hole faucet' },
  draw: (p) => {
    const s = bowlSpec('bidet');
    const S = (pts: Pt[]): Pt[] => pts.map(([x, z]) => [(x * p.w) / s.W, (z * p.d) / s.D]);
    p.poly(S(xz(bowlRing(s, s.rimA, s.rimB, 2.2, s.zc, 0))), OUTLINE);
    p.poly(S(roundedRect(9, 4.4, 1.5, 4, 0, -s.D / 2 + 2.6)), DETAIL);
    p.poly(S(xz(bowlRing(s, s.rimA - 1.75, s.rimB - 2.3, 2.2, s.zc + 0.4, 0))), DETAIL);
    p.circle(0, ((s.zc + 1) * p.d) / s.D, 0.8, FINE);
    p.circle(0, ((-s.D / 2 + 2.6) * p.d) / s.D, 0.8, FINE);
  },
  build: (m, o) => {
    const s = bowlSpec('bidet');
    m.setScale(o.width / s.W, o.height / s.H, o.depth / s.D);
    const inner = floorBowl(m, s, 1.2);
    bowlInterior(m, s, inner, 7.5);
    drain(m, 0, 7.5, s.zc + 1, 0.8, 'chrome');
    m.prismY(roundedRect(9, 4.4, 1.5, 4, 0, -s.D / 2 + 2.6), 8, s.rimY + 0.35, 'porcelain', { bevel: 0.4 });
    lavFaucet(m, [0, s.rimY + 0.35, -s.D / 2 + 2.6], 'chrome', 'single');
  },
});

// ---------------------------------------------------------------------------
// Bathtubs

const TUB_SLOTS = { tub: 'porcelain-white', shell: 'porcelain-white', chrome: 'metal-chrome', fittings: 'metal-chrome' };

/** Alcove tub with apron (whirlpool when jets is set). Drain end at -x (mirror for +x). */
function alcoveTub(m: Parts, o: PlacedObject, jets: boolean): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const end = Math.min(3.6, W * 0.06);
  const side = Math.min(3.2, D * 0.1);
  const a0 = W / 2 - end;
  const b0 = D / 2 - side;
  const top2D: P2[] = xz(superRing(a0, b0, 0, 7, 64));
  m.prismY(roundedRect(W, D, 0.75, 4), 0, H, 'tub', { holes: [top2D], bevel: 0.35 });
  const y0 = H - 0.35;
  const floorY = Math.min(2.6, H * 0.15);
  const r0: Ring = top2D.map(([x, z]) => [x, y0, z]);
  const r1 = superRing(a0 - 0.8, b0 - 0.9, H - 4, 6.5, 64, -0.4);
  const r2 = superRing(a0 - 3.4, b0 - 3.3, floorY + 3.5, 5.5, 64, -1.8);
  const r3 = superRing(a0 - 6.5, b0 - 4.6, floorY, 5, 64, -3);
  m.loft([r0, r1, r2, r3], 'tub', 'in');
  m.cap(r3, 'tub', 'up');
  const drainX = -3 - (a0 - 6.5) + 4;
  drain(m, drainX, floorY, 0, 1.5, 'chrome');
  m.rod([-(a0 - 0.9), H - 5.5, 0], [-(a0 - 0.9) + 0.45, H - 5.5, 0], 1.45, 'chrome', 20);
  if (jets) {
    const bAt = (y: number): number => {
      const t = (H - 4 - y) / (H - 4 - (floorY + 3.5));
      return b0 - 0.9 + (-(3.3 - 0.9)) * t;
    };
    const jy = H - 8;
    for (const sz of [-1, 1])
      for (const fx of [-0.45, 0, 0.45]) {
        const zw = sz * bAt(jy);
        m.rod([fx * a0, jy, zw], [fx * a0, jy, zw - sz * 0.35], 1.0, 'chrome', 16);
      }
    // Pump access panel on the apron.
    m.prismZ(roundedRect(14, Math.min(8, H * 0.4), 0.6, 3, W / 2 - 11, H * 0.45), D / 2 - 0.05, D / 2 + 0.12, 'tub', { bevel: 0.04 });
  }
  tubFittings(m, o, -W / 2, H);
}

/** Spout and valve (and an optional shower head) on the end wall at x = wallX. */
function tubFittings(m: Parts, o: PlacedObject, wallX: number, H: number): void {
  if (!bool(o, 'fittings', true)) return;
  tubSpout(m, [wallX, H + 4.5, 0], 'fittings', [1, 0]);
  valveTrim(m, [wallX, H + 14, 0], 'fittings', [1, 0]);
  if (bool(o, 'shower', false)) showerHead(m, [wallX, 76, 0], 'fittings', [1, 0]);
}

function alcoveTubSymbol(p: Pen, o: PlacedObject): void {
  const { w, d } = p;
  const end = Math.min(3.6, w * 0.06);
  const side = Math.min(3.2, d * 0.1);
  const a0 = w / 2 - end;
  const b0 = d / 2 - side;
  p.rrect(0, 0, w, d, 0.75, OUTLINE);
  p.poly(xz(superRing(a0, b0, 0, 7, 64)), DETAIL);
  p.poly(xz(superRing(a0 - 6.5, b0 - 4.6, 0, 5, 48, -3)), { stroke: { ...FINE.stroke!, dash: [3, 2] } });
  p.circle(-3 - (a0 - 6.5) + 4, 0, 1.5, FINE);
  if (bool(o, 'fittings', true)) p.rect(-w / 2, -1.2, -w / 2 + 5.2, 1.2, FINE);
}

function alcove(id: string, name: string, variant: string, w: number, d: number, h: number, jets: boolean, cost: number): void {
  defineFixture({
    id,
    name,
    category: 'Plumbing/Bath',
    width: w,
    depth: d,
    height: h,
    slots: TUB_SLOTS,
    defaultProps: { fittings: true, shower: false },
    keywords: ['bathtub', 'tub', 'bath', ...(jets ? ['whirlpool', 'jetted', 'spa'] : ['alcove', 'apron', 'tub shower'])],
    fx: { family: 'bathtub', variant, kind: 'Plumbing', frontSlot: 'tub', cost, spec: `${variant}, ${jets ? 'whirlpool with 6 jets' : 'enameled steel, apron front'}` },
    draw: (p, o) => alcoveTubSymbol(p, o),
    build: (m, o) => alcoveTub(m, o, jets),
    fields: (_app, o, edit) => tubFields(o, edit, true),
  });
}

function tubFields(o: PlacedObject, edit: PropEditor, wall: boolean): Field[] {
  const out: Field[] = [
    { kind: 'checkbox', label: wall ? 'Spout and valve' : 'Faucet', value: bool(o, 'fittings', true), set: (v) => edit((x) => (x.props = { ...x.props, fittings: v })) },
  ];
  if (wall) out.push({ kind: 'checkbox', label: 'Shower head', value: bool(o, 'shower', false), set: (v) => edit((x) => (x.props = { ...x.props, shower: v })) });
  out.push({ kind: 'info', label: 'Drain end', value: o.mirrored ? 'Right (mirrored)' : 'Left — check Mirrored to swap' });
  return out;
}

alcove('fx-tub-alcove-60x30', 'Bathtub, Alcove 60" x 30"', 'Alcove 60" x 30"', 60, 30, 20, false, 600);
alcove('fx-tub-alcove-60x32', 'Bathtub, Alcove 60" x 32"', 'Alcove 60" x 32"', 60, 32, 20, false, 650);
alcove('fx-tub-whirlpool-66x36', 'Bathtub, Whirlpool 66" x 36"', 'Whirlpool 66" x 36"', 66, 36, 21, true, 2400);

// Corner tub: walls behind (-z) and to the left (-x); a diagonal front.
function cornerOutline(W: number, D: number): P2[] {
  const leg = Math.min(W, D) * 0.4;
  return [
    [-W / 2, -D / 2],
    [W / 2, -D / 2],
    [W / 2, -D / 2 + leg],
    [-W / 2 + leg, D / 2],
    [-W / 2, D / 2],
  ];
}

function cornerBasin(W: number, D: number): { cx: number; cz: number; a: number; b: number; rot: number } {
  return { cx: -W / 2 + W * 0.43, cz: -D / 2 + D * 0.43, a: Math.min(W, D) * 0.38, b: Math.min(W, D) * 0.25, rot: 135 * DEG };
}

defineFixture({
  id: 'fx-tub-corner-60',
  name: 'Bathtub, Corner 60"',
  category: 'Plumbing/Bath',
  width: 60,
  depth: 60,
  height: 21,
  slots: TUB_SLOTS,
  defaultProps: { fittings: true },
  keywords: ['bathtub', 'tub', 'corner', 'soaking', 'bath'],
  fx: { family: 'bathtub', variant: 'Corner 60"', kind: 'Plumbing', frontSlot: 'tub', cost: 1600, spec: 'Corner soaking tub, deck-mounted filler' },
  draw: (p, o) => {
    const c = cornerBasin(p.w, p.d);
    p.poly(cornerOutline(p.w, p.d), OUTLINE);
    p.poly(xz(implicitRing(superF(c.a, c.b, 2.6, c.cx, c.cz, c.rot), c.cx, c.cz, 0, 64)), DETAIL);
    p.circle(c.cx, c.cz, 1.5, FINE);
    if (bool(o, 'fittings', true)) {
      const d = c.b + 4.5;
      p.circle(c.cx - d * Math.SQRT1_2, c.cz - d * Math.SQRT1_2, 1.2, FINE);
    }
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const H = o.height;
    const c = cornerBasin(W, D);
    const ring = (a: number, b: number, y: number, p = 2.6): Ring => implicitRing(superF(a, b, p, c.cx, c.cz, c.rot), c.cx, c.cz, y, 64);
    const top = ring(c.a, c.b, H - 0.3);
    m.prismY(cornerOutline(W, D), 0, H, 'tub', { holes: [xz(top)], bevel: 0.3 });
    const floorY = 2.8;
    const rings = [top, ring(c.a - 1, c.b - 1, H - 4), ring(c.a - 4, c.b - 3.5, floorY + 4, 2.5), ring(c.a - 8, c.b - 6.5, floorY, 2.4)];
    m.loft(rings, 'tub', 'in');
    m.cap(rings[3], 'tub', 'up');
    drain(m, c.cx, floorY, c.cz, 1.5, 'chrome');
    if (bool(o, 'fittings', true)) {
      const d = c.b + 4.5;
      romanFiller(m, [c.cx - d * Math.SQRT1_2, H, c.cz - d * Math.SQRT1_2], 'fittings', [Math.SQRT1_2, Math.SQRT1_2]);
    }
  },
  fields: (_app, o, edit) => tubFields(o, edit, false).slice(0, 1),
});

/** Rim height along a slipper tub (ends higher than the middle). */
function slipper(H: number, A: number, rise: number): (x: number) => number {
  return (x) => H - rise + rise * Math.min(1, (x / A) ** 2);
}

function withY(r: Ring, f: (x: number) => number, dy = 0): Ring {
  return r.map(([x, , z]) => [x, f(x) + dy, z]);
}

defineFixture({
  id: 'fx-tub-freestanding-66',
  name: 'Bathtub, Freestanding 66"',
  category: 'Plumbing/Bath',
  width: 66,
  depth: 32,
  height: 23,
  slots: TUB_SLOTS,
  keywords: ['bathtub', 'tub', 'freestanding', 'soaking', 'oval', 'slipper', 'modern'],
  fx: { family: 'bathtub', variant: 'Freestanding oval 66"', kind: 'Plumbing', frontSlot: 'tub', cost: 2200, spec: 'Freestanding double-slipper acrylic tub' },
  draw: (p) => {
    const A = p.w / 2;
    const B = p.d / 2;
    p.poly(xz(superRing(A, B, 0, 2.25, 72)), OUTLINE);
    p.poly(xz(superRing(A - 1.3, B - 1.3, 0, 2.25, 72)), DETAIL);
    p.poly(xz(superRing(A * 0.66, B * 0.56, 0, 2.2, 48)), { stroke: { ...FINE.stroke!, dash: [3, 2] } });
    p.circle(-A * 0.45, 0, 1.5, FINE);
  },
  build: (m, o) => {
    const A = o.width / 2;
    const B = o.depth / 2;
    const H = o.height;
    const rim = slipper(H, A, Math.min(2.2, H * 0.1));
    const R = (a: number, b: number, y: number, p = 2.25): Ring => superRing(a, b, y, p, 72);
    const outer = [R(0.84 * A, 0.78 * B, 0), R(0.84 * A, 0.78 * B, 0.9), R(0.86 * A, 0.81 * B, 1.1), R(0.94 * A, 0.91 * B, H * 0.4), R(0.985 * A, 0.975 * B, H * 0.78), withY(R(A, B, 0), rim)];
    m.loft(outer, 'shell', 'out');
    m.cap(outer[0], 'shell', 'down');
    const rimIn = withY(R(A - 1.3, B - 1.3, 0), rim, -0.05);
    m.loft([outer[5], rimIn], 'tub', 'up');
    const floorY = 3.2;
    const inner = [rimIn, withY(R(A - 2.2, B - 2.3, 0), rim, -3), R(A * 0.86, B * 0.76, H * 0.45), R(A * 0.66, B * 0.56, floorY, 2.2)];
    m.loft(inner, 'tub', 'in');
    m.cap(inner[3], 'tub', 'up');
    drain(m, -A * 0.45, floorY, 0, 1.5, 'chrome');
    m.rod([-(A - 2.6), H - 6, 0], [-(A - 2.6) + 0.4, H - 6, 0], 1.3, 'chrome', 18);
  },
});

defineFixture({
  id: 'fx-tub-clawfoot-60',
  name: 'Bathtub, Clawfoot 60"',
  category: 'Plumbing/Bath',
  width: 60,
  depth: 30,
  height: 25,
  slots: { ...TUB_SLOTS, feet: 'metal-chrome' },
  defaultProps: { fittings: true },
  keywords: ['bathtub', 'tub', 'clawfoot', 'claw foot', 'roll top', 'vintage', 'cast iron', 'freestanding'],
  fx: { family: 'bathtub', variant: 'Clawfoot 60"', kind: 'Plumbing', frontSlot: 'tub', cost: 1900, spec: 'Cast iron roll-top on claw feet, rim-mounted filler' },
  draw: (p, o) => {
    const A = p.w / 2;
    const B = p.d / 2;
    p.poly(xz(superRing(A, B, 0, 2.4, 72)), OUTLINE);
    p.poly(xz(superRing(A - 2, B - 2, 0, 2.4, 72)), DETAIL);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) p.circle(sx * 0.62 * A * 1.05, sz * 0.55 * B * 1.05, 1.3, HIDDEN);
    p.circle(-A * 0.5, 0, 1.4, FINE);
    if (bool(o, 'fittings', true)) for (const s of [-5, 5]) p.circle(-(A - 1.6), s, 0.9, FINE);
  },
  build: (m, o) => {
    const A = o.width / 2;
    const B = o.depth / 2;
    const H = o.height;
    const base = Math.min(6.5, H * 0.26);
    const rim = slipper(H - 1, A, Math.min(2.5, H * 0.1));
    const R = (a: number, b: number, y: number, p = 2.4): Ring => superRing(a, b, y, p, 72);
    const outer = [R(0.8 * A, 0.7 * B, base), R(0.9 * A, 0.84 * B, base + 2), R(0.97 * A, 0.95 * B, base + (H - base) * 0.5), withY(R(A - 1.0, B - 1.0, 0), rim, -0.9)];
    m.loft(outer, 'shell', 'out');
    m.cap(outer[0], 'shell', 'down');
    // Rolled rim.
    m.tube(
      withY(R(A - 1.0, B - 1.0, 0), rim, -0.05).filter((_, i) => i % 2 === 0),
      1.0,
      'shell',
      { closed: true, seg: 120, radial: 10, caps: false },
    );
    const rimIn = withY(R(A - 1.9, B - 1.9, 0), rim, -0.35);
    m.loft([withY(R(A - 1.0, B - 1.0, 0), rim, -0.9), withY(R(A - 1.5, B - 1.5, 0), rim, -0.5), rimIn], 'tub', 'up');
    const floorY = base + 2.2;
    const inner = [rimIn, withY(R(A - 2.8, B - 2.8, 0), rim, -3), R(A * 0.84, B * 0.74, base + (H - base) * 0.4), R(A * 0.64, B * 0.52, floorY, 2.2)];
    m.loft(inner, 'tub', 'in');
    m.cap(inner[3], 'tub', 'up');
    drain(m, -A * 0.5, floorY, 0, 1.4, 'chrome');
    // Claw feet.
    for (const sx of [-1, 1])
      for (const sz of [-1, 1]) {
        const x = sx * 0.62 * A;
        const z = sz * 0.55 * B;
        m.sphere(1.3, x * 1.05, 1.3, z * 1.05, 'feet', 14);
        for (let k = 0; k < 3; k++) {
          const ang = Math.atan2(z, x) + (k - 1) * 0.7;
          m.sphere(0.55, x * 1.05 + Math.cos(ang) * 1.2, 0.55, z * 1.05 + Math.sin(ang) * 1.2, 'feet', 10, [1.3, 1, 1.3]);
        }
        m.tube(
          [
            [x * 1.05, 1.9, z * 1.05],
            [x * 1.09, 3.4, z * 1.09],
            [x * 1.03, base - 0.6, z * 1.03],
            [x * 0.97, base + 1.4, z * 0.97],
          ],
          0.95,
          'feet',
          { seg: 16, radial: 10 },
        );
        m.sphere(1.6, x * 0.96, base + 1.3, z * 0.96, 'feet', 12, [1.2, 0.8, 1.2]);
      }
    if (bool(o, 'fittings', true)) romanFiller(m, [-(A - 1.6), rim(-(A - 1.6)) + 0.1, 0], 'fittings', [1, 0]);
  },
  fields: (_app, o, edit) => tubFields(o, edit, false).slice(0, 1),
});

defineFixture({
  id: 'fx-tub-drop-in-72',
  name: 'Bathtub, Drop-In with Deck 72"',
  category: 'Plumbing/Bath',
  width: 72,
  depth: 42,
  height: 20,
  slots: { ...TUB_SLOTS, deck: 'tile-white-12', deckTop: 'stone-marble-white' },
  defaultProps: { fittings: true },
  keywords: ['bathtub', 'tub', 'drop-in', 'deck', 'platform', 'soaking', 'garden tub', 'roman'],
  fx: { family: 'bathtub', variant: 'Drop-in with deck 72"', kind: 'Plumbing', frontSlot: 'deck', cost: 2600, spec: 'Drop-in oval tub in a tiled deck, Roman filler' },
  draw: (p, o) => {
    const a = p.w / 2 - 8.5;
    const b = p.d / 2 - 7;
    p.rrect(0, 0, p.w, p.d, 0.5, OUTLINE);
    p.poly(xz(superRing(a + 1.2, b + 1.2, 0, 2.5, 72)), DETAIL);
    p.poly(xz(superRing(a, b, 0, 2.5, 72)), FINE);
    p.circle(0, 0, 1.5, FINE);
    if (bool(o, 'fittings', true)) for (const s of [-5, 0, 5]) p.circle(s, -p.d / 2 + 3.2, s ? 0.9 : 1.2, FINE);
  },
  build: (m, o) => {
    const W = o.width;
    const D = o.depth;
    const H = o.height;
    const a = W / 2 - 8.5;
    const b = D / 2 - 7;
    const R = (aa: number, bb: number, y: number, p = 2.5): Ring => superRing(aa, bb, y, p, 72);
    const lip = R(a + 1.2, b + 1.2, H - 0.25);
    m.prismY(roundedRect(W, D, 0.5, 4), 0, H - 1.25, 'deck', { holes: [xz(lip)] });
    m.prismY(roundedRect(W, D, 0.5, 4), H - 1.25, H - 0.25, 'deckTop', { holes: [xz(lip)], bevel: 0.15 });
    const lipTop = R(a + 0.6, b + 0.6, H + 0.1);
    const rimIn = R(a, b, H);
    m.loft([lip, lipTop], 'tub', 'out');
    m.loft([lipTop, rimIn], 'tub', 'up');
    const floorY = 3;
    const inner = [rimIn, R(a - 1, b - 1.2, H - 4), R(a * 0.88, b * 0.78, floorY + 4), R(a * 0.76, b * 0.6, floorY, 2.4)];
    m.loft(inner, 'tub', 'in');
    m.cap(inner[3], 'tub', 'up');
    drain(m, 0, floorY, 0, 1.5, 'chrome');
    if (bool(o, 'fittings', true)) romanFiller(m, [0, H - 0.25, -D / 2 + 3.2], 'fittings', [0, 1]);
  },
  fields: (_app, o, edit) => tubFields(o, edit, false).slice(0, 1),
});

// ---------------------------------------------------------------------------
// Showers

type Surround = 'three' | 'back' | 'none';
const SURROUNDS = ['three', 'back', 'none'] as const;
const WALL_T = 1.5;
const CURB_D = 3.5;

interface ShowerLayout {
  left: boolean;
  right: boolean;
  back: boolean;
  /** Glass span (x) and door. */
  gx0: number;
  gx1: number;
  doorX0: number;
  doorX1: number;
  hingeX: number;
  /** Glass line (z). */
  gz: number;
}

function showerLayout(W: number, D: number, o: PlacedObject, walkIn: boolean): ShowerLayout {
  const sur = str<Surround>(o, 'surround', 'three', SURROUNDS);
  const left = sur === 'three';
  const right = sur === 'three';
  const back = sur !== 'none';
  const gx0 = -W / 2 + (left ? WALL_T : 0);
  const gx1 = W / 2 - (right ? WALL_T : 0);
  const gz = walkIn ? D / 2 - 0.6 : D / 2 - CURB_D / 2;
  const dw = walkIn ? 0 : Math.min(28, Math.max(22, W * 0.5 - 2));
  const doorRight = str(o, 'door', 'right', ['left', 'right'] as const) === 'right';
  const doorX0 = doorRight ? gx1 - dw : gx0;
  const doorX1 = doorRight ? gx1 : gx0 + dw;
  return { left, right, back, gx0, gx1, doorX0, doorX1, hingeX: doorRight ? gx1 : gx0, gz };
}

function showerModel(m: Parts, o: PlacedObject, walkIn: boolean): void {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const L = showerLayout(W, D, o, walkIn);
  const panH = walkIn ? 0.3 : 2;
  const glassTop = Math.min(H - 2, 76);
  if (walkIn) {
    m.span(-W / 2, W / 2, 0, panH, -D / 2, D / 2, 'pan');
    // Linear drain along the back wall.
    m.span(-W / 2 + 6, W / 2 - 6, panH, panH + 0.06, -D / 2 + (L.back ? WALL_T : 0) + 1, -D / 2 + (L.back ? WALL_T : 0) + 3.2, 'chrome');
  } else {
    m.span(-W / 2, W / 2, 0, panH, -D / 2, D / 2 - CURB_D, 'pan');
    m.prismY(roundedRect(W, CURB_D, 0.4, 3, 0, D / 2 - CURB_D / 2), 0, 4.5, 'pan', { bevel: 0.3 });
    drain(m, 0, panH, (-D / 2 + D / 2 - CURB_D) / 2, 2, 'chrome');
  }
  const wallTop = H;
  if (L.back) m.span(-W / 2, W / 2, panH, wallTop, -D / 2, -D / 2 + WALL_T, 'walls');
  if (L.left) m.span(-W / 2, -W / 2 + WALL_T, panH, wallTop, -D / 2 + (L.back ? WALL_T : 0), D / 2, 'walls');
  if (L.right) m.span(W / 2 - WALL_T, W / 2, panH, wallTop, -D / 2 + (L.back ? WALL_T : 0), D / 2, 'walls');
  // Glass: frameless, 3/8" thick, chrome clips and hinges.
  const gt = 0.375;
  const gy0 = walkIn ? panH + 0.1 : 4.6;
  if (walkIn) {
    const gx1 = L.gx0 + Math.min(W * 0.58, W - 22);
    m.span(L.gx0 + 0.15, gx1, gy0, glassTop, L.gz - gt / 2, L.gz + gt / 2, 'glass');
    m.span(L.gx0, gx1, panH, panH + 0.8, L.gz - 0.45, L.gz + 0.45, 'chrome');
    // Support bar from the free edge of the panel back to the wall.
    m.rod([gx1 - 1.5, glassTop - 1, L.gz], [gx1 - 1.5, glassTop - 1, -D / 2 + (L.back ? WALL_T : 0)], 0.4, 'chrome', 10);
  } else {
    // Fixed panel(s) beside the door.
    const fixed: [number, number][] = [];
    if (L.doorX0 - L.gx0 > 1) fixed.push([L.gx0, L.doorX0 - 0.2]);
    if (L.gx1 - L.doorX1 > 1) fixed.push([L.doorX1 + 0.2, L.gx1]);
    for (const [x0, x1] of fixed) {
      m.span(x0 + 0.1, x1, gy0, glassTop, L.gz - gt / 2, L.gz + gt / 2, 'glass');
      m.span(x0, x1, 4.5, 5.1, L.gz - 0.45, L.gz + 0.45, 'chrome');
    }
    // The door (closed), with hinges at the jamb and a pull.
    const dx0 = L.doorX0 + 0.2;
    const dx1 = L.doorX1 - 0.2;
    m.span(dx0, dx1, gy0 + 0.4, glassTop, L.gz - gt / 2, L.gz + gt / 2, 'glass');
    const hingeSide = L.hingeX === L.gx1 ? dx1 - 1.2 : dx0 + 1.2;
    for (const y of [gy0 + 10, glassTop - 10]) m.cbox(hingeSide, y, L.gz, 2.2, 3.2, 1.1, 'chrome');
    const pullX = L.hingeX === L.gx1 ? dx0 + 2.2 : dx1 - 2.2;
    m.rod([pullX, 36, L.gz - 1.6], [pullX, 50, L.gz - 1.6], 0.42, 'chrome', 10);
    m.rod([pullX, 36, L.gz + 1.6], [pullX, 50, L.gz + 1.6], 0.42, 'chrome', 10);
    for (const y of [37.5, 48.5]) m.rod([pullX, y, L.gz - 1.6], [pullX, y, L.gz + 1.6], 0.3, 'chrome', 8);
  }
  // Valve and head on the back wall (or the left wall when there is no back wall).
  const wallZ = -D / 2 + (L.back ? WALL_T : 0);
  showerHead(m, [0, Math.min(H - 3, 78), wallZ], 'chrome', [0, 1], walkIn);
  valveTrim(m, [0, 46, wallZ], 'chrome', [0, 1]);
}

function showerSymbol(p: Pen, o: PlacedObject, walkIn: boolean): void {
  const { w, d } = p;
  const L = showerLayout(w, d, o, walkIn);
  p.rect(-w / 2, -d / 2, w / 2, d / 2, OUTLINE);
  // Surround walls.
  const ix0 = -w / 2 + (L.left ? WALL_T : 0);
  const ix1 = w / 2 - (L.right ? WALL_T : 0);
  const iz0 = -d / 2 + (L.back ? WALL_T : 0);
  const iz1 = walkIn ? d / 2 : d / 2 - CURB_D;
  if (L.back) p.line([ix0, iz0], [ix1, iz0], DETAIL);
  if (L.left) p.line([ix0, iz0], [ix0, d / 2], DETAIL);
  if (L.right) p.line([ix1, iz0], [ix1, d / 2], DETAIL);
  if (!walkIn) p.line([ix0, iz1], [ix1, iz1], DETAIL);
  // The classic shower floor X and drain.
  p.line([ix0, iz0], [ix1, iz1], FINE);
  p.line([ix1, iz0], [ix0, iz1], FINE);
  if (walkIn) p.rect(-w / 2 + 6, iz0 + 1, w / 2 - 6, iz0 + 3.2, DETAIL);
  else p.circle(0, (iz0 + iz1) / 2, 2, { ...DETAIL, fill: '#ffffff' });
  // Glass and door swing.
  const g = (x0: number, x1: number): void => {
    p.line([x0, L.gz - 0.25], [x1, L.gz - 0.25], DETAIL);
    p.line([x0, L.gz + 0.25], [x1, L.gz + 0.25], DETAIL);
  };
  if (walkIn) {
    g(L.gx0, L.gx0 + Math.min(w * 0.58, w - 22));
    return;
  }
  if (L.doorX0 - L.gx0 > 1) g(L.gx0, L.doorX0);
  if (L.gx1 - L.doorX1 > 1) g(L.doorX1, L.gx1);
  const dw = L.doorX1 - L.doorX0;
  const hx = L.hingeX;
  const free = hx === L.doorX1 ? L.doorX0 : L.doorX1;
  p.line([hx, L.gz], [hx, L.gz + dw], DETAIL);
  const a0 = Math.atan2(0, free - hx);
  const sweep = hx < free ? Math.PI / 2 : -Math.PI / 2;
  p.arc(hx, L.gz, dw, dw, a0, a0 + sweep, { stroke: { ...FINE.stroke!, dash: [4, 3] } });
}

function showerFields(o: PlacedObject, edit: PropEditor, walkIn: boolean): Field[] {
  const out: Field[] = [
    {
      kind: 'select',
      label: 'Surround walls',
      value: str<Surround>(o, 'surround', 'three', SURROUNDS),
      options: [
        { value: 'three', label: 'Back and both sides' },
        { value: 'back', label: 'Back only' },
        { value: 'none', label: 'None (in an alcove)' },
      ],
      set: (v) => edit((x) => (x.props = { ...x.props, surround: v })),
    },
  ];
  if (!walkIn)
    out.push({
      kind: 'select',
      label: 'Door',
      value: str(o, 'door', 'right', ['left', 'right'] as const),
      options: [
        { value: 'left', label: 'Left, hinged at the wall' },
        { value: 'right', label: 'Right, hinged at the wall' },
      ],
      set: (v) => edit((x) => (x.props = { ...x.props, door: v })),
    });
  return out;
}

function shower(id: string, name: string, variant: string, w: number, d: number, walkIn: boolean, cost: number): void {
  defineFixture({
    id,
    name,
    category: 'Plumbing/Bath',
    width: w,
    depth: d,
    height: walkIn ? 82 : 80,
    slots: { pan: walkIn ? 'tile-slate' : 'plastic-white', walls: 'tile-subway-white', glass: 'glass-clear', chrome: 'metal-chrome' },
    defaultProps: walkIn ? { surround: 'three' } : { surround: 'three', door: 'right' },
    keywords: ['shower', 'stall', walkIn ? 'walk-in' : 'pan', walkIn ? 'curbless' : 'glass door', 'bathroom', 'enclosure'],
    fx: {
      family: 'shower',
      variant,
      kind: 'Plumbing',
      frontSlot: 'glass',
      swing: walkIn ? 0 : 28,
      cost,
      spec: walkIn ? `${variant}, linear drain, fixed glass panel, rain head` : `${variant}, acrylic pan, tile surround, frameless glass door`,
    },
    draw: (p, o) => showerSymbol(p, o, walkIn),
    build: (m, o) => showerModel(m, o, walkIn),
    fields: (_app, o, edit) => showerFields(o, edit, walkIn),
  });
}

shower('fx-shower-36x36', 'Shower, Stall 36" x 36"', 'Stall 36" x 36"', 36, 36, false, 1500);
shower('fx-shower-48x36', 'Shower, Stall 48" x 36"', 'Stall 48" x 36"', 48, 36, false, 1900);
shower('fx-shower-60x36', 'Shower, Stall 60" x 36"', 'Stall 60" x 36"', 60, 36, false, 2300);
shower('fx-shower-walk-in-60x36', 'Shower, Curbless Walk-In 60" x 36"', 'Curbless walk-in 60" x 36"', 60, 36, true, 4200);

