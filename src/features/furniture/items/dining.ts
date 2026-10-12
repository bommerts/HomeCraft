// Furniture/Dining: tables with optional chairs, chairs, stools, buffet,
// china cabinet, bench.

import type { App } from '../../../core/app';
import type { PlacedObject } from '../../../core/model';
import type { Field } from '../../../core/registry';
import { formatLength } from '../../../core/units';
import { defineItem, editObject, propOf, type Sym } from '../define';
import { clamp, type Model } from '../mesh';
import { case3d, caseSymbol, chair3d, chairSymbol, legs4, rectTable3d, roundTable3d, type CaseOpts, type ChairStyle } from '../parts';
import { FILL, LINE } from '../pen';

const CAT = 'Furniture/Dining';
const OUT = { fill: FILL, stroke: LINE.outline };

/** Room a pushed-in chair takes beyond the table edge. */
export const CHAIR_ALLOWANCE = 14;
/** Table height / overall height with chairs (30" table, 38" chair backs). */
const TABLE_RATIO = 30 / 38;

interface TableKind {
  round: boolean;
  /** Chairs on each long side (front and back). */
  perSide: number;
  /** A chair at each end. */
  ends: boolean;
  style: ChairStyle;
}

const TABLES: Record<string, TableKind> = {
  'furn-dining-table-4': { round: false, perSide: 2, ends: false, style: 'wood' },
  'furn-dining-table-6': { round: false, perSide: 2, ends: true, style: 'upholstered' },
  'furn-dining-table-8': { round: false, perSide: 3, ends: true, style: 'upholstered' },
  'furn-dining-table-round': { round: true, perSide: 1, ends: true, style: 'wood' },
};

export interface ChairPlace {
  x: number;
  z: number;
  /** 3D rotation about Y (the plan symbol turns by -ry). */
  ry: number;
}

export interface TableLayout {
  table: { w: number; d: number; h: number; round: boolean };
  chair: { w: number; d: number; h: number; seatH: number; style: ChairStyle };
  chairs: ChairPlace[];
}

/** Table size and chair positions inside a W x D x H footprint (chairs included when `withChairs`). */
export function tableLayout(id: string, W: number, D: number, H: number, withChairs: boolean): TableLayout {
  const k = TABLES[id] ?? TABLES['furn-dining-table-4'];
  const a = withChairs ? CHAIR_ALLOWANCE : 0;
  const tw = Math.max(12, W - (k.ends ? 2 * a : 0));
  const td = Math.max(12, D - (k.perSide > 0 ? 2 * a : 0));
  const th = withChairs ? H * TABLE_RATIO : H;
  const ch = withChairs ? H : th / TABLE_RATIO;
  const chair = { w: 18, d: 21, h: ch, seatH: ch * (18 / 38), style: k.style };
  const chairs: ChairPlace[] = [];
  if (withChairs) {
    if (k.round) {
      const rx = tw / 2 + a - chair.d / 2;
      const rz = td / 2 + a - chair.d / 2;
      chairs.push({ x: 0, z: -rz, ry: 0 }, { x: 0, z: rz, ry: Math.PI }, { x: -rx, z: 0, ry: Math.PI / 2 }, { x: rx, z: 0, ry: -Math.PI / 2 });
    } else {
      const zc = td / 2 + a - chair.d / 2;
      for (let i = 0; i < k.perSide; i++) {
        const x = -tw / 2 + (tw * (i + 0.5)) / k.perSide;
        chairs.push({ x, z: -zc, ry: 0 }, { x, z: zc, ry: Math.PI });
      }
      if (k.ends) {
        const xc = tw / 2 + a - chair.d / 2;
        chairs.push({ x: -xc, z: 0, ry: Math.PI / 2 }, { x: xc, z: 0, ry: -Math.PI / 2 });
      }
    }
  }
  return { table: { w: tw, d: td, h: th, round: k.round }, chair, chairs };
}

/** Toggle a table's chairs: the footprint grows/shrinks by the chair allowance and the height by the chair backs. */
function setChairs(app: App, o: PlacedObject, on: boolean): void {
  const k = TABLES[o.catalogId];
  if (!k) return;
  editObject(app, o.id, (x) => {
    const was = x.props?.chairs !== false;
    if (was === on) return;
    const s = on ? 1 : -1;
    const a = 2 * CHAIR_ALLOWANCE * s;
    if (k.ends) x.width = Math.max(12, x.width + a);
    if (k.perSide > 0) x.depth = Math.max(12, x.depth + a);
    x.height = on ? x.height / TABLE_RATIO : x.height * TABLE_RATIO;
    x.props = { ...(x.props ?? {}), chairs: on };
  });
}

function tableProps(app: App, o: PlacedObject): Field[] {
  const on = propOf(o, 'chairs', true);
  const t = tableLayout(o.catalogId, o.width, o.depth, o.height, on).table;
  return [
    { kind: 'checkbox', label: 'Include chairs', value: on, set: (v) => setChairs(app, o, v) },
    { kind: 'info', label: 'Table', value: t.round && Math.abs(t.w - t.d) < 0.5 ? `${formatLength(t.w)} round × ${formatLength(t.h)}` : `${formatLength(t.w)} × ${formatLength(t.d)} × ${formatLength(t.h)}` },
  ];
}

function diningTable(id: string, name: string, width: number, depth: number, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: CAT,
    width,
    depth,
    height: 38,
    slots: { top: 'wood-oak', legs: 'wood-oak', frame: 'wood-oak', seat: 'fabric-linen' },
    defaultProps: { chairs: true },
    keywords: ['dining table', 'table', 'kitchen table', 'dining set', ...keywords],
    // Things sit on the table top (the object's height is the chair backs').
    surface: (o) => tableLayout(id, o.width, o.depth, o.height, o.props?.chairs !== false).table.h,
    build: (m) => {
      const L = tableLayout(id, m.W, m.D, m.H, m.prop('chairs', true));
      if (L.table.round) {
        const r = Math.min(L.table.w, L.table.d) / 2;
        roundTable3d(m, r, L.table.h, 'pedestal');
      } else rectTable3d(m, { w: L.table.w, d: L.table.d, h: L.table.h, style: L.table.w > 84 ? 'trestle' : 'taper' });
      for (const c of L.chairs) m.at(c.x, 0, c.z, c.ry, () => chair3d(m, L.chair.w, L.chair.d, L.chair.h, L.chair.seatH, L.chair.style));
    },
    draw: (s) => drawTable(s, id),
    props: tableProps,
  });
}

function drawTable(s: Sym, id: string): void {
  const L = tableLayout(id, s.W, s.D, s.H, s.prop('chairs', true));
  for (const c of L.chairs) s.at(c.x, c.z, -c.ry, () => chairSymbol(s, L.chair.w, L.chair.d, L.chair.style));
  if (L.table.round) {
    s.ellipse(0, 0, L.table.w / 2, L.table.d / 2, OUT, 64);
    s.ellipse(0, 0, L.table.w / 2 - 1, L.table.d / 2 - 1, { stroke: LINE.fine }, 64);
  } else {
    s.rrect(-L.table.w / 2, -L.table.d / 2, L.table.w / 2, L.table.d / 2, 0.5, OUT);
    s.rrect(-L.table.w / 2 + 1, -L.table.d / 2 + 1, L.table.w / 2 - 1, L.table.d / 2 - 1, 0.3, { stroke: LINE.fine });
  }
}

diningTable('furn-dining-table-4', 'Dining Table, 4 Seats', 48, 30 + 2 * CHAIR_ALLOWANCE, ['4 seat', 'four', 'rectangular']);
diningTable('furn-dining-table-6', 'Dining Table, 6 Seats', 72 + 2 * CHAIR_ALLOWANCE, 36 + 2 * CHAIR_ALLOWANCE, ['6 seat', 'six', 'rectangular']);
diningTable('furn-dining-table-8', 'Dining Table, 8 Seats', 96 + 2 * CHAIR_ALLOWANCE, 40 + 2 * CHAIR_ALLOWANCE, ['8 seat', 'eight', 'rectangular', 'trestle']);
diningTable('furn-dining-table-round', 'Dining Table, 48" Round', 48 + 2 * CHAIR_ALLOWANCE, 48 + 2 * CHAIR_ALLOWANCE, ['round', 'circular', 'pedestal', '4 seat']);

// ---------------------------------------------------------------------------
// Chairs and stools

function sideChair(id: string, name: string, style: ChairStyle, slots: Record<string, string>, keywords: string[]): void {
  defineItem({
    id,
    name,
    category: CAT,
    width: 18,
    depth: 21,
    height: 38,
    slots,
    keywords: ['chair', 'dining chair', 'side chair', 'seating', ...keywords],
    front: 'back',
    build: (m) => chair3d(m, m.W, m.D, m.H, m.H * (18 / 38), style),
    draw: (s) => chairSymbol(s, s.W, s.D, style),
  });
}
sideChair('furn-dining-chair', 'Dining Chair', 'wood', { frame: 'wood-oak', seat: 'wood-oak' }, ['wood', 'slat back']);
sideChair('furn-dining-chair-upholstered', 'Dining Chair (Upholstered)', 'upholstered', { frame: 'wood-walnut', seat: 'fabric-linen' }, ['parsons', 'fabric']);

const STOOL_HEIGHTS: Record<string, { label: string; h: number }> = {
  counter: { label: 'Counter (24" seat)', h: 35 },
  bar: { label: 'Bar (30" seat)', h: 41 },
};

function stool3d(m: Model): void {
  const { W, D, H } = m;
  const seatH = H - 11;
  const r = Math.min(W, D) / 2;
  const seatR = r * 0.82;
  // Seat: a softly dished round seat
  m.lathe(
    'seat',
    [
      [0, 0],
      [seatR * 0.9, 0],
      [seatR, 0.4],
      [seatR, 1.4],
      [seatR * 0.85, 1.6],
      [seatR * 0.4, 1.2],
      [0, 1.15],
    ],
    0,
    seatH - 1.5,
    0,
    32,
  );
  // Splayed legs to the corners
  const fx = W / 2 - 0.6;
  const fz = D / 2 - 0.6;
  const tx = seatR * 0.5;
  const tz = seatR * 0.5;
  for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.rod('frame', [sx * tx, seatH - 1.5, sz * tz], [sx * fx, 0, sz * fz], 0.42, 8);
  // Foot rest: a stretcher between the legs at a third of the seat height
  const fy = seatH * 0.34;
  const t = fy / (seatH - 1.5);
  const at = (sx: number, sz: number): [number, number, number] => [sx * (fx + (tx - fx) * t), fy, sz * (fz + (tz - fz) * t)];
  const corners: [number, number][] = [
    [-1, -1],
    [1, -1],
    [1, 1],
    [-1, 1],
  ];
  corners.forEach(([sx, sz], i) => {
    const [nx, nz] = corners[(i + 1) % 4];
    m.rod('frame', at(sx, sz), at(nx, nz), 0.38, 6);
  });
  // Low back
  const bz = -D / 2 + 1.0;
  for (const sx of [-1, 1]) m.rod('frame', [sx * seatR * 0.55, seatH - 0.5, -seatR * 0.6], [sx * seatR * 0.6, H - 1.5, bz], 0.35, 6);
  m.rbox('seat', seatR * 1.5, 3, 0.8, 0, H - 3, bz, 0.35, { rx: 0.12 });
}

defineItem({
  id: 'furn-bar-stool',
  name: 'Bar Stool',
  category: CAT,
  width: 17,
  depth: 17,
  height: 41,
  slots: { seat: 'wood-walnut', frame: 'metal-black' },
  defaultProps: { seat: 'bar' },
  keywords: ['stool', 'bar', 'counter stool', 'seating', 'kitchen island'],
  front: 'back',
  build: stool3d,
  draw: stoolSymbol,
  props: stoolProps,
});
defineItem({
  id: 'furn-counter-stool',
  name: 'Counter Stool',
  category: CAT,
  width: 17,
  depth: 17,
  height: 35,
  slots: { seat: 'wood-walnut', frame: 'metal-black' },
  defaultProps: { seat: 'counter' },
  keywords: ['stool', 'counter', 'bar stool', 'seating', 'kitchen island'],
  front: 'back',
  build: stool3d,
  draw: stoolSymbol,
  props: stoolProps,
});

function stoolSymbol(s: Sym): void {
  const r = Math.min(s.W, s.D) / 2;
  const fx = s.W / 2 - 0.6;
  const fz = s.D / 2 - 0.6;
  for (const sx of [-1, 1]) for (const sz of [-1, 1]) s.line(sx * r * 0.41, sz * r * 0.41, sx * fx, sz * fz, LINE.fine);
  s.circle(0, 0, r * 0.82, OUT);
  s.arc(0, 0, r * 0.82 - 1, Math.PI * 1.2, Math.PI * 1.8, LINE.fine);
  s.rrect(-r * 0.62, -s.D / 2 + 0.4, r * 0.62, -s.D / 2 + 1.6, 0.4, OUT);
}

function stoolProps(app: App, o: PlacedObject): Field[] {
  const cur = propOf(o, 'seat', o.catalogId === 'furn-counter-stool' ? 'counter' : 'bar');
  return [
    {
      kind: 'select',
      label: 'Seat height',
      value: cur,
      options: Object.entries(STOOL_HEIGHTS).map(([value, v]) => ({ value, label: v.label })),
      set: (v) =>
        editObject(app, o.id, (x) => {
          x.props = { ...(x.props ?? {}), seat: v };
          x.height = STOOL_HEIGHTS[v]?.h ?? x.height;
        }),
    },
  ];
}

// ---------------------------------------------------------------------------
// Storage pieces

function BUFFET(w: number, d: number, h: number): CaseOpts {
  return { w, d, h, rows: [{ h: 1, cols: 3, kind: 'drawer' }, { h: 2.4, cols: 3, kind: 'door' }], base: 'legs', baseH: clamp(h * 0.18, 3, 8), topT: 1.25, overhang: 0.5, pull: 'bar', shaker: true };
}
defineItem({
  id: 'furn-buffet',
  name: 'Buffet / Sideboard',
  category: CAT,
  width: 66,
  depth: 18,
  height: 34,
  slots: { body: 'wood-walnut', pulls: 'metal-brass' },
  keywords: ['sideboard', 'credenza', 'server', 'dining storage'],
  front: 'wall',
  build: (m) => case3d(m, BUFFET(m.W, m.D, m.H)),
  draw: (s) => caseSymbol(s, s.W, s.D, BUFFET(s.W, s.D, s.H)),
});

function chinaParts(W: number, D: number, H: number): { lower: CaseOpts; upper: CaseOpts } {
  const lowerH = clamp(H * 0.44, 24, 38);
  const ud = Math.max(6, D * 0.72);
  return {
    lower: { w: W, d: D, h: lowerH, rows: [{ h: 1, cols: 2, kind: 'drawer' }, { h: 2.2, cols: 2, kind: 'door' }], base: 'plinth', baseH: 3.5, topT: 1.25, pull: 'knob', shaker: true },
    upper: { w: W - 2, d: ud, h: H - lowerH, y: lowerH, z: -D / 2 + ud / 2, rows: [{ h: 1, cols: 2, kind: 'glass' }], base: 'none', topT: 1.75, pull: 'knob' },
  };
}
defineItem({
  id: 'furn-china-cabinet',
  name: 'China Cabinet',
  category: CAT,
  width: 48,
  depth: 18,
  height: 78,
  slots: { body: 'wood-cherry', pulls: 'metal-brass', glass: 'glass-clear', dishes: 'porcelain-white' },
  keywords: ['hutch', 'display cabinet', 'curio', 'dining storage'],
  front: 'wall',
  build: (m) => {
    const { lower, upper } = chinaParts(m.W, m.D, m.H);
    case3d(m, lower);
    case3d(m, {
      ...upper,
      fill: (_r, b) => {
        const shelves = 2;
        const gap = (b.y1 - b.y0) / (shelves + 1);
        for (let i = 0; i <= shelves; i++) {
          const y = b.y0 + i * gap;
          if (i > 0) m.box('body', b.x1 - b.x0, 0.6, b.z1 - b.z0, (b.x0 + b.x1) / 2, y - 0.6, (b.z0 + b.z1) / 2);
          // Plates standing on edge along the back, bowls in front.
          const pr = Math.min(gap * 0.38, 5);
          const n = Math.max(1, Math.floor((b.x1 - b.x0 - 1) / (2 * pr + 0.8)));
          for (let k = 0; k < n; k++) {
            const x = b.x0 + 0.5 + pr + k * (2 * pr + 0.8);
            m.cyl('dishes', pr, pr, 0.5, x, y + pr - 0.25, b.z0 + 1.2, 20, { rx: Math.PI / 2 - 0.15 });
          }
          if (i < shelves && b.z1 - b.z0 > 7) m.lathe('dishes', [[0, 0], [1.4, 0], [2.6, 1.6], [2.4, 1.7], [1.2, 0.3], [0, 0.3]], (b.x0 + b.x1) / 2, y, b.z0 + 5.5, 16);
        }
      },
    });
  },
  draw: (s) => {
    const { lower, upper } = chinaParts(s.W, s.D, s.H);
    caseSymbol(s, s.W, s.D, lower);
    s.rect(-upper.w / 2, -s.D / 2, upper.w / 2, -s.D / 2 + upper.d, { stroke: LINE.detail });
  },
});

defineItem({
  id: 'furn-dining-bench',
  name: 'Dining Bench',
  category: CAT,
  width: 60,
  depth: 15,
  height: 18,
  slots: { top: 'wood-oak', legs: 'wood-oak' },
  keywords: ['bench', 'seating', 'dining'],
  build: (m) => {
    const { W, D, H } = m;
    const t = 1.75;
    m.rbox('top', W, t, D, 0, H - t, 0, 0.5);
    legs4(m, 'legs', W, D, H - t, 3.5, 1.9, 1.3, 0, 0, 0, 0.06);
    m.box('legs', W - 7, 2.5, 0.9, 0, H - t - 2.5, -D / 2 + 3.5);
    m.box('legs', W - 7, 2.5, 0.9, 0, H - t - 2.5, D / 2 - 3.5);
    m.box('legs', W - 7, 1.4, 1.4, 0, H * 0.25, 0);
  },
  draw: (s) => {
    s.rrect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, 0.5, OUT);
    s.line(-s.W / 2 + 1, -s.D / 2 + 1, s.W / 2 - 1, -s.D / 2 + 1, LINE.fine);
    s.line(-s.W / 2 + 1, s.D / 2 - 1, s.W / 2 - 1, s.D / 2 - 1, LINE.fine);
  },
});
