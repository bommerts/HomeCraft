// Library items under Mechanical/Plumbing and Mechanical/HVAC: water
// heaters, softener, pressure tank, sump, drains, hose bib, cleanout, washer
// box, main shut-off, gas meter; furnace, air handler, condenser, heat pump, mini-split,
// boiler, baseboard heater, radiator, supply registers, return grilles,
// ERV/HRV and dehumidifier. Each has a CAD-style plan symbol and a 3D model.

import type * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { catalog, registerCatalogItem, type CatalogItem, type Field, type ModelKit } from '../../core/registry';

export const PLUMBING_CATEGORY = 'Mechanical/Plumbing';
export const HVAC_CATEGORY = 'Mechanical/HVAC';

/** What an item is, for schedules and the estimator. */
export type MepRole = 'water-heater' | 'plumbing-equipment' | 'plumbing-fixture' | 'hvac-equipment' | 'supply-register' | 'return-grille' | 'terminal';

export interface MepItemInfo {
  role: MepRole;
  /** Plan tag / schedule abbreviation. */
  abbr: string;
  /** Default unit cost for the estimator. */
  cost: number;
}

/** Feature-owned catalog items by id. */
export const MEP_ITEMS = new Map<string, MepItemInfo>();

const OUT = '#3b3a36';
const DET = '#6f6c63';
const FILL = '#ffffff';

type Local = (p: Vec2) => Vec2;

const clamp = (n: number, lo: number, hi: number): number => Math.max(lo, Math.min(hi, n));
const P = (x: number, y: number): Vec2 => ({ x, y });

/** Objects above the plan's cut height draw dashed, as in construction drawings. */
function above(o: PlacedObject): boolean {
  return o.elevation >= 60;
}

function rect(local: Local, x0: number, y0: number, x1: number, y1: number): Vec2[] {
  return [local(P(x0, y0)), local(P(x1, y0)), local(P(x1, y1)), local(P(x0, y1))];
}

function ellipse(local: Local, cx: number, cy: number, rx: number, ry: number, n = 36): Vec2[] {
  const pts: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2;
    pts.push(local(P(cx + Math.cos(a) * rx, cy + Math.sin(a) * ry)));
  }
  return pts;
}

/** The footprint outline (dashed when overhead). */
function outline(d: DrawingBuilder, o: PlacedObject, local: Local, round = false): void {
  const w = o.width / 2;
  const h = o.depth / 2;
  const stroke = { color: OUT, width: 1, dash: above(o) ? [5, 3] : undefined };
  d.polygon(round ? ellipse(local, 0, 0, w, h, 48) : rect(local, -w, -h, w, h), { fill: FILL, stroke });
}

/** Text upright along the object's rotation. */
function tag(d: DrawingBuilder, o: PlacedObject, local: Local, text: string, at: Vec2 = P(0, 0), scale = 1): void {
  const size = clamp(Math.min(o.width, o.depth) * 0.28 * scale, 2.2, 5.5);
  let ang = o.rotation;
  while (ang > Math.PI / 2 + 1e-6) ang -= Math.PI;
  while (ang <= -Math.PI / 2 + 1e-6) ang += Math.PI;
  // Long thin items read along their length.
  if (o.depth > o.width * 1.6) ang += ang > 0 ? -Math.PI / 2 : Math.PI / 2;
  d.text(local(at), text, { size, color: OUT, bold: true, angle: ang });
}

function line(d: DrawingBuilder, local: Local, a: Vec2, b: Vec2, width = 0.6, color = DET, dash?: number[]): void {
  d.line(local(a), local(b), { color, width, dash });
}

// ---------------------------------------------------------------------------
// 3D helpers

/** A horizontal cylinder along local Z (toward the front), centered at (x, y, z). */
function zCyl(kit: ModelKit, r: number, len: number, x: number, y: number, z: number, slot: string, seg = 16): THREE.Mesh {
  const m = kit.cylinder(r, r, len, 0, 0, 0, slot, seg);
  m.rotation.x = Math.PI / 2;
  m.position.set(x, y, z);
  return m;
}

/** A horizontal cylinder along local X, centered at (x, y, z). */
function xCyl(kit: ModelKit, r: number, len: number, x: number, y: number, z: number, slot: string, seg = 16): THREE.Mesh {
  const m = kit.cylinder(r, r, len, 0, 0, 0, slot, seg);
  m.rotation.z = Math.PI / 2;
  m.position.set(x, y, z);
  return m;
}

// ---------------------------------------------------------------------------
// Item props

function num(o: PlacedObject, key: string, fallback: number): number {
  const v = Number(o.props?.[key] ?? catalog.get(o.catalogId)?.defaultProps?.[key]);
  return Number.isFinite(v) ? v : fallback;
}

function str(o: PlacedObject, key: string, fallback: string): string {
  const v = o.props?.[key] ?? catalog.get(o.catalogId)?.defaultProps?.[key];
  return typeof v === 'string' ? v : fallback;
}

function setProp(app: App, id: string, key: string, value: unknown): void {
  app.store.commit((d) => {
    const x = d.objects.find((q) => q.id === id);
    if (x) x.props = { ...(x.props ?? {}), [key]: value };
  });
}

function numberField(app: App, o: PlacedObject, key: string, label: string, fallback: number, unit?: string, min = 0, step = 1): Field {
  return { kind: 'number', label, value: num(o, key, fallback), min, step, unit, set: (v) => setProp(app, o.id, key, v) };
}

function selectField(app: App, o: PlacedObject, key: string, label: string, fallback: string, options: [string, string][]): Field {
  return { kind: 'select', label, value: str(o, key, fallback), options: options.map(([value, l]) => ({ value, label: l })), set: (v) => setProp(app, o.id, key, v) };
}

/** Capacity / rating text of an item for schedules: "50 gal gas", "80,000 BTU/h, 96% AFUE"... */
export function capacityText(o: PlacedObject): string {
  const p: Record<string, unknown> = { ...(catalog.get(o.catalogId)?.defaultProps ?? {}), ...(o.props ?? {}) };
  const n = (k: string): number | null => (Number.isFinite(Number(p[k])) && p[k] !== undefined ? Number(p[k]) : null);
  const parts: string[] = [];
  if (n('gallons') !== null) parts.push(`${n('gallons')} gal`);
  if (typeof p.fuel === 'string') parts.push(p.fuel === 'gas' ? 'Gas' : p.fuel === 'electric' ? 'Electric' : String(p.fuel));
  if (n('btu') !== null) parts.push(`${n('btu')!.toLocaleString('en-US')} BTU/h`);
  if (n('afue') !== null) parts.push(`${n('afue')}% AFUE`);
  if (n('tons') !== null) parts.push(`${n('tons')} ton`);
  if (n('seer') !== null) parts.push(`${n('seer')} SEER2`);
  if (n('watts') !== null) parts.push(`${n('watts')} W`);
  if (n('cfm') !== null) parts.push(`${n('cfm')} CFM`);
  if (typeof p.face === 'string') parts.push(String(p.face));
  if (n('pints') !== null) parts.push(`${n('pints')} pints/day`);
  return parts.join(', ');
}

// ---------------------------------------------------------------------------
// Registration helper

function item(info: MepItemInfo, def: CatalogItem): void {
  MEP_ITEMS.set(def.id, info);
  registerCatalogItem(def);
}

// ---------------------------------------------------------------------------
// Plumbing

function waterHeaterModel(o: PlacedObject, kit: ModelKit): THREE.Object3D {
  const r = Math.min(o.width, o.depth) / 2;
  const H = o.height;
  const gas = str(o, 'fuel', 'gas') === 'gas';
  const body = gas ? H * 0.86 : H * 0.95;
  const g = kit.group(
    kit.cylinder(r * 0.96, r * 0.96, 1.5, 0, 0, 0, 'trim', 32),
    kit.cylinder(r, r, body - 3, 0, 1.5, 0, 'jacket', 32),
    kit.cylinder(r * 0.9, r, 1.5, 0, body - 1.5, 0, 'trim', 32),
    // Cold in, hot out.
    kit.cylinder(0.45, 0.45, 4, -r * 0.62, body, -r * 0.2, 'pipe', 10),
    kit.cylinder(0.45, 0.45, 4, r * 0.62, body, -r * 0.2, 'pipe', 10),
    kit.cylinder(0.6, 0.6, 0.6, -r * 0.62, body + 1.2, -r * 0.2, 'cold', 10),
    kit.cylinder(0.6, 0.6, 0.6, r * 0.62, body + 1.2, -r * 0.2, 'hot', 10),
    // Temperature & pressure relief valve and its discharge pipe.
    kit.box(2, 2, 2, r + 0.6, body - 8, 0, 'brass'),
    kit.cylinder(0.4, 0.4, body - 12, r + 1.4, 4, 0, 'pipe', 8),
    // Drain valve.
    zCyl(kit, 0.5, 2, 0, 6, r + 0.6, 'brass', 10),
  );
  if (gas) {
    g.add(
      kit.box(4.5, 4, 3, 0, 9, r - 0.5, 'control'),
      kit.cylinder(1.6, r * 0.32, H * 0.05, 0, body, 0, 'flue', 20),
      kit.cylinder(1.6, 1.6, H - body - H * 0.05, 0, body + H * 0.05, 0, 'flue', 20),
    );
  } else {
    g.add(kit.box(5, 5, 0.4, 0, H * 0.18, r - 0.1, 'trim'), kit.box(5, 5, 0.4, 0, H * 0.62, r - 0.1, 'trim'));
  }
  return g;
}

function waterHeaterSymbol(d: DrawingBuilder, o: PlacedObject, local: Local): void {
  outline(d, o, local, true);
  const r = Math.min(o.width, o.depth) / 2;
  d.polygon(ellipse(local, 0, 0, r * 0.82, r * 0.82, 40), { stroke: { color: DET, width: 0.5 } });
  if (str(o, 'fuel', 'gas') === 'gas') d.polygon(ellipse(local, 0, -r * 0.45, r * 0.16, r * 0.16, 16), { stroke: { color: DET, width: 0.6 } });
  tag(d, o, local, 'WH', P(0, r * 0.12), 0.7);
  const gal = num(o, 'gallons', 50);
  d.text(local(P(0, r * 0.55)), `${gal} GAL`, { size: clamp(r * 0.2, 1.5, 3), color: DET });
}

const waterHeaterProps = (app: App, o: PlacedObject): Field[] => [
  numberField(app, o, 'gallons', 'Capacity', 50, 'gal', 1),
  selectField(app, o, 'fuel', 'Fuel', 'gas', [
    ['gas', 'Natural gas'],
    ['electric', 'Electric'],
  ]),
];

for (const [gal, w, h, fuel] of [
  [40, 20, 58, 'gas'],
  [50, 22, 60, 'gas'],
  [80, 24, 63, 'electric'],
] as const) {
  item(
    { role: 'water-heater', abbr: 'WH', cost: gal === 80 ? 1450 : gal === 50 ? 1150 : 950 },
    {
      id: `mep-water-heater-${gal}`,
      name: `Water Heater, ${gal} gal`,
      category: PLUMBING_CATEGORY,
      width: w,
      depth: w,
      height: h,
      slots: { jacket: 'paint-white', trim: 'paint-charcoal', pipe: 'metal-copper', brass: 'metal-brass', control: 'plastic-black', flue: 'metal-galvanized', hot: 'paint-red', cold: 'paint-blue' },
      defaultProps: { gallons: gal, fuel },
      keywords: ['water heater', 'tank', 'hot water', 'wh', 'boiler'],
      symbol: waterHeaterSymbol,
      model: waterHeaterModel,
      props: waterHeaterProps,
    },
  );
}

item(
  { role: 'water-heater', abbr: 'TWH', cost: 1800 },
  {
    id: 'mep-tankless-water-heater',
    name: 'Tankless Water Heater',
    category: PLUMBING_CATEGORY,
    width: 18,
    depth: 10,
    height: 28,
    elevation: 48,
    mount: 'wall',
    slots: { body: 'paint-white', panel: 'plastic-black', pipe: 'metal-copper', flue: 'plastic-white' },
    defaultProps: { fuel: 'gas', btu: 199000 },
    keywords: ['tankless', 'on demand', 'water heater', 'twh'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const h = o.depth / 2;
      line(d, local, P(-w, h - 1.5), P(w, h - 1.5));
      tag(d, o, local, 'TWH');
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      return kit.group(
        kit.box(W, H * 0.86, D, 0, H * 0.1, 0, 'body'),
        kit.box(W * 0.35, H * 0.12, 0.3, 0, H * 0.62, D / 2, 'panel'),
        kit.cylinder(1.5, 1.5, H * 0.04, -W * 0.25, H * 0.96, -D * 0.1, 'flue', 14),
        kit.cylinder(1.5, 1.5, H * 0.04, W * 0.25, H * 0.96, -D * 0.1, 'flue', 14),
        kit.cylinder(0.45, 0.45, H * 0.1, -W * 0.3, 0, 0, 'pipe', 10),
        kit.cylinder(0.45, 0.45, H * 0.1, 0, 0, 0, 'pipe', 10),
        kit.cylinder(0.45, 0.45, H * 0.1, W * 0.3, 0, 0, 'pipe', 10),
      );
    },
    props: (app, o) => [
      selectField(app, o, 'fuel', 'Fuel', 'gas', [
        ['gas', 'Natural gas'],
        ['electric', 'Electric'],
      ]),
      numberField(app, o, 'btu', 'Input', 199000, 'BTU/h', 0, 1000),
    ],
  },
);

item(
  { role: 'plumbing-equipment', abbr: 'WS', cost: 1400 },
  {
    id: 'mep-water-softener',
    name: 'Water Softener',
    category: PLUMBING_CATEGORY,
    width: 30,
    depth: 18,
    height: 48,
    slots: { tank: 'plastic-black', brine: 'plastic-white', head: 'plastic-black', lid: 'plastic-black' },
    keywords: ['softener', 'conditioner', 'brine', 'ws', 'filter'],
    symbol(d, o, local) {
      const w = o.width / 2;
      const r = Math.min(o.depth / 2, o.width * 0.18);
      d.polygon(ellipse(local, -w + r, 0, r, r, 28), { fill: FILL, stroke: { color: OUT, width: 1 } });
      const bx0 = -w + 2 * r + 1.5;
      d.polygon(rect(local, bx0, -o.depth / 2, w, o.depth / 2), { fill: FILL, stroke: { color: OUT, width: 1 } });
      d.polygon(ellipse(local, (bx0 + w) / 2, 0, (w - bx0) * 0.32, o.depth * 0.32, 24), { stroke: { color: DET, width: 0.5 } });
      tag(d, o, local, 'WS', P((bx0 + w) / 2, 0), 0.8);
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const r = Math.min(D / 2, W * 0.18);
      const bx0 = -W / 2 + 2 * r + 1.5;
      const bw = W / 2 - bx0;
      return kit.group(
        kit.cylinder(r, r, H * 0.8, -W / 2 + r, 0, 0, 'tank', 24),
        kit.box(r * 1.6, H * 0.2, r * 1.4, -W / 2 + r, H * 0.8, 0, 'head'),
        kit.box(bw, H * 0.72, D, bx0 + bw / 2, 0, 0, 'brine'),
        kit.box(bw * 0.96, 1, D * 0.96, bx0 + bw / 2, H * 0.72, 0, 'lid'),
      );
    },
  },
);

item(
  { role: 'plumbing-equipment', abbr: 'PT', cost: 450 },
  {
    id: 'mep-pressure-tank',
    name: 'Well Pressure Tank',
    category: PLUMBING_CATEGORY,
    width: 20,
    depth: 20,
    height: 42,
    slots: { tank: 'paint-blue', base: 'plastic-black', fitting: 'metal-brass' },
    keywords: ['pressure tank', 'well', 'expansion', 'pt'],
    symbol(d, o, local) {
      outline(d, o, local, true);
      tag(d, o, local, 'PT');
    },
    model(o, kit) {
      const r = Math.min(o.width, o.depth) / 2;
      const H = o.height;
      // Bottom to top so the lathe's faces point outward.
      const prof: Vec2[] = [P(0, 3.5), P(r * 0.85, 3.5), P(r, 5), P(r, H - r * 0.6), P(r * 0.85, H - r * 0.25), P(r * 0.5, H - 0.4), P(0, H)];
      return kit.group(kit.cylinder(r * 0.8, r * 0.85, 3.5, 0, 0, 0, 'base', 24), kit.lathe(prof, 'tank', 28), kit.cylinder(0.7, 0.7, 3, 0, H, 0, 'fitting', 10));
    },
  },
);

item(
  { role: 'plumbing-equipment', abbr: 'SUMP', cost: 650 },
  {
    id: 'mep-sump-pit',
    name: 'Sump Pit & Pump',
    category: PLUMBING_CATEGORY,
    width: 24,
    depth: 24,
    height: 36,
    slots: { lid: 'plastic-black', pipe: 'plastic-white', valve: 'plastic-black' },
    keywords: ['sump', 'pump', 'basin', 'pit', 'ejector'],
    symbol(d, o, local) {
      outline(d, o, local, true);
      const r = Math.min(o.width, o.depth) / 2;
      d.polygon(ellipse(local, 0, 0, r * 0.86, r * 0.86, 40), { stroke: { color: DET, width: 0.5 } });
      d.circle(local(P(r * 0.4, 0)), 1.1, { stroke: { color: OUT, width: 0.8 } });
      tag(d, o, local, 'SUMP', P(-r * 0.15, 0), 0.7);
    },
    model(o, kit) {
      const r = Math.min(o.width, o.depth) / 2;
      const H = o.height;
      return kit.group(
        kit.cylinder(r, r, 0.75, 0, 0, 0, 'lid', 32),
        kit.cylinder(0.95, 0.95, H - 0.75, r * 0.4, 0.75, 0, 'pipe', 12),
        kit.cylinder(1.4, 1.4, 4.5, r * 0.4, H * 0.4, 0, 'valve', 14),
      );
    },
  },
);

item(
  { role: 'plumbing-fixture', abbr: 'FD', cost: 85 },
  {
    id: 'mep-floor-drain',
    name: 'Floor Drain',
    category: PLUMBING_CATEGORY,
    width: 6,
    depth: 6,
    height: 0.25,
    slots: { grate: 'metal-chrome', slots: 'plastic-black' },
    keywords: ['floor drain', 'fd', 'grate', 'drain'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      d.polygon(ellipse(local, 0, 0, w * 0.62, w * 0.62, 24), { stroke: { color: DET, width: 0.5 } });
      line(d, local, P(-w * 0.62, 0), P(w * 0.62, 0), 0.5);
      line(d, local, P(0, -w * 0.62), P(0, w * 0.62), 0.5);
      d.text(local(P(w + 3, w + 1)), 'FD', { size: 3, color: OUT, bold: true, align: 'left' });
    },
    model(o, kit) {
      return kit.group(
        kit.box(o.width, o.height, o.depth, 0, 0, 0, 'grate'),
        kit.cylinder(o.width * 0.32, o.width * 0.32, o.height + 0.02, 0, 0.01, 0, 'slots', 20),
        kit.box(o.width * 0.7, o.height + 0.05, 0.35, 0, 0, 0, 'grate'),
        kit.box(0.35, o.height + 0.05, o.depth * 0.7, 0, 0, 0, 'grate'),
      );
    },
  },
);

item(
  { role: 'plumbing-fixture', abbr: 'HB', cost: 45 },
  {
    id: 'mep-hose-bib',
    name: 'Hose Bib (Exterior)',
    category: PLUMBING_CATEGORY,
    width: 3,
    depth: 6,
    height: 5,
    elevation: 18,
    mount: 'wall',
    slots: { metal: 'metal-brass', handle: 'paint-red' },
    keywords: ['hose bib', 'sillcock', 'spigot', 'faucet', 'outdoor', 'exterior', 'hb'],
    symbol(d, o, local) {
      const w = o.width / 2;
      const h = o.depth / 2;
      d.polygon(rect(local, -w, -h, w, -h + 1), { fill: OUT, stroke: { color: OUT, width: 0.8 } });
      line(d, local, P(0, -h + 1), P(0, h - 1.5), 1, OUT);
      d.circle(local(P(0, h - 1.5)), 1.4, { fill: FILL, stroke: { color: OUT, width: 0.8 } });
      d.text(local(P(w + 2.5, 0)), 'HB', { size: 3, color: OUT, bold: true, align: 'left' });
    },
    model(o, kit) {
      const D = o.depth;
      const H = o.height;
      return kit.group(
        zCyl(kit, 1.4, 0.4, 0, H * 0.55, -D / 2 + 0.2, 'metal'),
        zCyl(kit, 0.5, D * 0.65, 0, H * 0.55, -D / 2 + D * 0.32, 'metal', 12),
        kit.cylinder(0.5, 0.45, H * 0.4, 0, H * 0.15, D * 0.15, 'metal', 12),
        kit.cylinder(0.25, 0.25, H * 0.25, 0, H * 0.6, D * 0.05, 'metal', 8),
        kit.cylinder(1.2, 1.2, 0.35, 0, H * 0.85, D * 0.05, 'handle', 16),
      );
    },
  },
);

item(
  { role: 'plumbing-equipment', abbr: 'CO', cost: 40 },
  {
    id: 'mep-cleanout',
    name: 'Cleanout',
    category: PLUMBING_CATEGORY,
    width: 6,
    depth: 6,
    height: 0.5,
    slots: { cover: 'metal-brass' },
    keywords: ['cleanout', 'clean out', 'co', 'access'],
    symbol(d, o, local) {
      outline(d, o, local, true);
      const r = Math.min(o.width, o.depth) / 2;
      d.polygon(rect(local, -r * 0.35, -r * 0.35, r * 0.35, r * 0.35), { stroke: { color: DET, width: 0.5 } });
      d.text(local(P(r + 2.5, r)), 'CO', { size: 3, color: OUT, bold: true, align: 'left' });
    },
    model(o, kit) {
      const r = Math.min(o.width, o.depth) / 2;
      return kit.group(kit.cylinder(r, r, o.height, 0, 0, 0, 'cover', 24), kit.box(r * 0.7, 0.4, r * 0.7, 0, o.height, 0, 'cover'));
    },
  },
);

item(
  { role: 'plumbing-fixture', abbr: 'WB', cost: 120 },
  {
    id: 'mep-washer-box',
    name: 'Washer Outlet Box',
    category: PLUMBING_CATEGORY,
    width: 12,
    depth: 1.5,
    height: 10,
    elevation: 36,
    mount: 'wall',
    slots: { box: 'plastic-white', hot: 'paint-red', cold: 'paint-blue', drain: 'plastic-black' },
    keywords: ['washer box', 'laundry', 'washing machine', 'outlet box', 'wb'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      d.circle(local(P(-w * 0.5, 0)), 0.7, { fill: '#d0342c' });
      d.circle(local(P(w * 0.5, 0)), 0.7, { fill: '#1f6fd1' });
      d.text(local(P(0, o.depth / 2 + 3)), 'WB', { size: 3, color: OUT, bold: true });
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      return kit.group(
        kit.box(W, H, D, 0, 0, 0, 'box'),
        zCyl(kit, 0.8, 1.6, -W * 0.3, H * 0.75, D / 2 + 0.6, 'hot', 12),
        zCyl(kit, 0.8, 1.6, W * 0.3, H * 0.75, D / 2 + 0.6, 'cold', 12),
        zCyl(kit, 1.1, 0.3, 0, H * 0.35, D / 2, 'drain', 16),
      );
    },
  },
);

item(
  { role: 'plumbing-equipment', abbr: 'MSO', cost: 95 },
  {
    id: 'mep-main-shutoff',
    name: 'Main Water Shut-Off',
    category: PLUMBING_CATEGORY,
    width: 6,
    depth: 5,
    height: 10,
    elevation: 14,
    mount: 'wall',
    slots: { pipe: 'metal-copper', valve: 'metal-brass', handle: 'paint-red' },
    keywords: ['main shut-off', 'shutoff', 'valve', 'water main', 'meter', 'mso'],
    symbol(d, o, local) {
      // Valve: two triangles point to point, on the supply line.
      const w = o.width / 2;
      const h = o.depth / 2;
      const s = Math.min(w, h) * 0.9;
      line(d, local, P(0, -h), P(0, h), 1, '#1f6fd1');
      d.polygon([local(P(-s, -s)), local(P(s, -s)), local(P(0, 0))], { fill: FILL, stroke: { color: OUT, width: 0.9 } });
      d.polygon([local(P(-s, s)), local(P(s, s)), local(P(0, 0))], { fill: FILL, stroke: { color: OUT, width: 0.9 } });
      d.text(local(P(w + 2.5, 0)), 'MSO', { size: 3, color: OUT, bold: true, align: 'left' });
    },
    model(o, kit) {
      const H = o.height;
      const D = o.depth;
      const z = -D / 2 + 1.5;
      return kit.group(
        kit.cylinder(0.55, 0.55, H, 0, 0, z, 'pipe', 12),
        kit.sphere(1.3, 0, H / 2, z, 'valve'),
        kit.box(1, 0.6, 3.6, 0, H / 2 + 1.4, z + 1.6, 'handle'),
      );
    },
  },
);

item(
  { role: 'plumbing-equipment', abbr: 'GM', cost: 0 },
  {
    id: 'mep-gas-meter',
    name: 'Gas Meter',
    category: PLUMBING_CATEGORY,
    width: 14,
    depth: 9,
    height: 16,
    elevation: 20,
    mount: 'wall',
    slots: { body: 'metal-galvanized', dial: 'plastic-white', pipe: 'metal-black', regulator: 'paint-gray' },
    keywords: ['gas meter', 'gas service', 'natural gas', 'propane', 'meter', 'gm'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const h = o.depth / 2;
      d.circle(local(P(0, h * 0.15)), Math.min(w, h) * 0.45, { stroke: { color: DET, width: 0.6 } });
      line(d, local, P(-w * 0.6, -h), P(-w * 0.6, -h - 2), 1.2, '#c99a06');
      d.text(local(P(w + 2.5, 0)), 'GM', { size: 3, color: OUT, bold: true, align: 'left' });
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      return kit.group(
        kit.box(W * 0.8, H * 0.75, D * 0.7, 0, H * 0.1, D * 0.05, 'body'),
        zCyl(kit, Math.min(W, H) * 0.18, 0.5, 0, H * 0.5, D * 0.4 + 0.25, 'dial', 20),
        kit.cylinder(0.6, 0.6, H * 0.1 + 1, -W * 0.3, 0, -D / 2 + 1.2, 'pipe', 10),
        kit.cylinder(0.6, 0.6, H * 0.15, W * 0.3, H * 0.85, -D / 2 + 1.2, 'pipe', 10),
        zCyl(kit, 1.3, 2.4, -W * 0.3, H * 0.05, -D / 2 + 3, 'regulator', 14),
      );
    },
  },
);

// ---------------------------------------------------------------------------
// HVAC equipment

function cabinetSymbol(text: string, plenumSide = true): CatalogItem['symbol'] {
  return (d, o, local) => {
    outline(d, o, local);
    const w = o.width / 2;
    const h = o.depth / 2;
    if (plenumSide) d.polygon(rect(local, -w + 1.5, -h + 1.5, w - 1.5, h - 1.5), { stroke: { color: DET, width: 0.5, dash: [3, 2] } });
    line(d, local, P(-w, h - 2), P(w, h - 2), 0.75, OUT);
    tag(d, o, local, text, P(0, -0.5));
  };
}

item(
  { role: 'hvac-equipment', abbr: 'F', cost: 2800 },
  {
    id: 'mep-gas-furnace',
    name: 'Gas Furnace',
    category: HVAC_CATEGORY,
    width: 21,
    depth: 29,
    height: 52,
    slots: { cabinet: 'paint-greige', trim: 'plastic-black', plenum: 'metal-galvanized', vent: 'plastic-white', gas: 'metal-black' },
    defaultProps: { btu: 80000, afue: 96 },
    keywords: ['furnace', 'forced air', 'heater', 'gas', 'hvac', 'f'],
    symbol: cabinetSymbol('FURN'),
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const cab = H * 0.82;
      return kit.group(
        kit.box(W, cab, D, 0, 0, 0, 'cabinet'),
        kit.box(W * 0.9, 0.25, 0.2, 0, cab * 0.45, D / 2, 'trim'),
        kit.box(W * 0.5, cab * 0.06, 0.2, 0, cab * 0.75, D / 2, 'trim'),
        kit.box(W * 0.98, H - cab, D * 0.96, 0, cab, 0, 'plenum'),
        kit.cylinder(1.2, 1.2, H * 0.55, -W / 2 - 1.4, H * 0.45, -D * 0.2, 'vent', 12),
        kit.cylinder(1.2, 1.2, H * 0.55, -W / 2 - 1.4, H * 0.45, D * 0.1, 'vent', 12),
        xCyl(kit, 0.5, 6, W / 2 + 3, cab * 0.6, D * 0.15, 'gas', 10),
      );
    },
    props: (app, o) => [numberField(app, o, 'btu', 'Input', 80000, 'BTU/h', 0, 1000), numberField(app, o, 'afue', 'Efficiency', 96, '% AFUE', 50, 1)],
  },
);

item(
  { role: 'hvac-equipment', abbr: 'AH', cost: 2400 },
  {
    id: 'mep-air-handler',
    name: 'Air Handler',
    category: HVAC_CATEGORY,
    width: 21,
    depth: 21,
    height: 54,
    slots: { cabinet: 'paint-greige', trim: 'plastic-black', plenum: 'metal-galvanized', pipe: 'metal-copper' },
    defaultProps: { tons: 3, cfm: 1200 },
    keywords: ['air handler', 'fan coil', 'ahu', 'blower', 'hvac', 'ah'],
    symbol: cabinetSymbol('AH'),
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const cab = H * 0.85;
      return kit.group(
        kit.box(W, cab, D, 0, 0, 0, 'cabinet'),
        kit.box(W * 0.9, 0.25, 0.2, 0, cab * 0.55, D / 2, 'trim'),
        kit.box(W * 0.98, H - cab, D * 0.96, 0, cab, 0, 'plenum'),
        xCyl(kit, 0.45, 5, W / 2 + 2.5, cab * 0.4, D * 0.2, 'pipe', 10),
        xCyl(kit, 0.3, 5, W / 2 + 2.5, cab * 0.4 + 2, D * 0.2, 'pipe', 10),
      );
    },
    props: (app, o) => [numberField(app, o, 'tons', 'Cooling', 3, 'tons', 0.5, 0.5), numberField(app, o, 'cfm', 'Airflow', 1200, 'CFM', 0, 50)],
  },
);

function outdoorUnitSymbol(text: string): CatalogItem['symbol'] {
  return (d, o, local) => {
    const w = o.width / 2;
    const h = o.depth / 2;
    // Pad, unit and fan.
    d.polygon(rect(local, -w, -h, w, h), { fill: '#f1f0ec', stroke: { color: DET, width: 0.6 } });
    const s = Math.min(w, h) * 0.82;
    d.polygon(rect(local, -s, -s, s, s), { fill: FILL, stroke: { color: OUT, width: 1 } });
    d.polygon(ellipse(local, 0, 0, s * 0.72, s * 0.72, 36), { stroke: { color: DET, width: 0.6 } });
    for (let i = 0; i < 3; i++) {
      const a = (i / 3) * Math.PI * 2;
      line(d, local, P(0, 0), P(Math.cos(a) * s * 0.6, Math.sin(a) * s * 0.6), 0.5);
    }
    tag(d, o, local, text, P(0, 0), 0.7);
  };
}

function outdoorUnitModel(o: PlacedObject, kit: ModelKit): THREE.Object3D {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const pad = 3;
  const s = Math.min(W, D) * 0.82;
  const bodyH = H - pad - 1.5;
  const post = 1.2;
  const g = kit.group(
    kit.box(W, pad, D, 0, 0, 0, 'pad'),
    kit.box(s * 0.97, bodyH * 0.86, s * 0.97, 0, pad + bodyH * 0.06, 0, 'grille'),
    kit.box(s, bodyH * 0.06, s, 0, pad, 0, 'body'),
    kit.box(s, bodyH * 0.1, s, 0, pad + bodyH * 0.9, 0, 'body'),
    kit.cylinder(s * 0.4, s * 0.4, 1, 0, pad + bodyH, 0, 'grille', 32),
    kit.cylinder(s * 0.08, s * 0.08, 1.5, 0, pad + bodyH + 0.5, 0, 'body', 16),
    xCyl(kit, 0.45, 6, s / 2 + 3, pad + 6, s * 0.3, 'pipe', 10),
    xCyl(kit, 0.3, 6, s / 2 + 3, pad + 8, s * 0.3, 'pipe', 10),
  );
  for (const [x, z] of [
    [-1, -1],
    [1, -1],
    [1, 1],
    [-1, 1],
  ]) {
    g.add(kit.box(post, bodyH * 0.84, post, (x * (s - post)) / 2, pad + bodyH * 0.06, (z * (s - post)) / 2, 'body'));
  }
  // Wire coil guard: thin horizontal bands around the coil.
  const bands = 6;
  for (let i = 1; i <= bands; i++) {
    const y = pad + bodyH * 0.06 + (bodyH * 0.84 * i) / (bands + 1);
    g.add(kit.box(s * 1.005, 0.35, 0.3, 0, y, s / 2, 'body'), kit.box(s * 1.005, 0.35, 0.3, 0, y, -s / 2, 'body'));
    g.add(kit.box(0.3, 0.35, s * 1.005, s / 2, y, 0, 'body'), kit.box(0.3, 0.35, s * 1.005, -s / 2, y, 0, 'body'));
  }
  return g;
}

item(
  { role: 'hvac-equipment', abbr: 'AC', cost: 3800 },
  {
    id: 'mep-ac-condenser',
    name: 'AC Condenser on Pad',
    category: HVAC_CATEGORY,
    width: 36,
    depth: 36,
    height: 36,
    slots: { pad: 'concrete', body: 'paint-greige', grille: 'paint-charcoal', pipe: 'metal-copper' },
    defaultProps: { tons: 3, seer: 15 },
    keywords: ['air conditioner', 'condenser', 'ac', 'outdoor unit', 'compressor', 'cooling'],
    symbol: outdoorUnitSymbol('AC'),
    model: outdoorUnitModel,
    props: (app, o) => [numberField(app, o, 'tons', 'Cooling', 3, 'tons', 0.5, 0.5), numberField(app, o, 'seer', 'Efficiency', 15, 'SEER2', 10, 0.5)],
  },
);

item(
  { role: 'hvac-equipment', abbr: 'HP', cost: 5200 },
  {
    id: 'mep-heat-pump',
    name: 'Heat Pump on Pad',
    category: HVAC_CATEGORY,
    width: 36,
    depth: 36,
    height: 40,
    slots: { pad: 'concrete', body: 'paint-gray', grille: 'paint-charcoal', pipe: 'metal-copper' },
    defaultProps: { tons: 3, seer: 16 },
    keywords: ['heat pump', 'outdoor unit', 'hp', 'cooling', 'heating'],
    symbol: outdoorUnitSymbol('HP'),
    model: outdoorUnitModel,
    props: (app, o) => [numberField(app, o, 'tons', 'Capacity', 3, 'tons', 0.5, 0.5), numberField(app, o, 'seer', 'Efficiency', 16, 'SEER2', 10, 0.5)],
  },
);

item(
  { role: 'hvac-equipment', abbr: 'MS', cost: 900 },
  {
    id: 'mep-minisplit-head',
    name: 'Mini-Split Wall Unit',
    category: HVAC_CATEGORY,
    width: 32,
    depth: 9,
    height: 12,
    elevation: 84,
    mount: 'wall',
    slots: { body: 'plastic-white', vent: 'plastic-black' },
    defaultProps: { btu: 12000 },
    keywords: ['mini split', 'ductless', 'wall unit', 'head', 'ms', 'air conditioner'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const h = o.depth / 2;
      line(d, local, P(-w + 2, h - 1.8), P(w - 2, h - 1.8), 0.5, DET, [2, 1.5]);
      // Airflow arrow into the room.
      d.polygon([local(P(-1.6, h + 1)), local(P(1.6, h + 1)), local(P(0, h + 3.4))], { fill: OUT });
      tag(d, o, local, 'MS', P(0, -0.6), 0.9);
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const front = xCyl(kit, D * 0.42, W, 0, H * 0.32, D * 0.06, 'body', 24);
      return kit.group(kit.box(W, H * 0.68, D * 0.85, 0, H * 0.32, -D * 0.075, 'body'), front, kit.box(W * 0.84, 0.7, 2, 0, H * 0.04, D * 0.25, 'vent'));
    },
    props: (app, o) => [numberField(app, o, 'btu', 'Capacity', 12000, 'BTU/h', 0, 1000)],
  },
);

item(
  { role: 'hvac-equipment', abbr: 'MSC', cost: 1600 },
  {
    id: 'mep-minisplit-outdoor',
    name: 'Mini-Split Outdoor Unit',
    category: HVAC_CATEGORY,
    width: 32,
    depth: 13,
    height: 24,
    slots: { body: 'paint-white', grille: 'paint-charcoal', feet: 'plastic-black', pipe: 'metal-copper' },
    defaultProps: { btu: 12000 },
    keywords: ['mini split', 'ductless', 'outdoor unit', 'condenser', 'msc', 'heat pump'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const r = Math.min(o.depth * 0.42, w * 0.55);
      d.polygon(ellipse(local, -w * 0.18, 0, r, r * 0.7, 28), { stroke: { color: DET, width: 0.6 } });
      tag(d, o, local, 'MSC', P(w * 0.55, 0), 0.6);
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const r = Math.min(H * 0.38, W * 0.3);
      return kit.group(
        kit.box(W, H * 0.92, D, 0, H * 0.08, 0, 'body'),
        zCyl(kit, r, 0.4, -W * 0.15, H * 0.54, D / 2 + 0.2, 'grille', 32),
        kit.box(W * 0.06, H * 0.08, D * 0.9, -W * 0.38, 0, 0, 'feet'),
        kit.box(W * 0.06, H * 0.08, D * 0.9, W * 0.38, 0, 0, 'feet'),
        xCyl(kit, 0.35, 4, W / 2 + 2, H * 0.3, D * 0.2, 'pipe', 10),
      );
    },
    props: (app, o) => [numberField(app, o, 'btu', 'Capacity', 12000, 'BTU/h', 0, 1000)],
  },
);

item(
  { role: 'hvac-equipment', abbr: 'B', cost: 4500 },
  {
    id: 'mep-boiler',
    name: 'Boiler',
    category: HVAC_CATEGORY,
    width: 24,
    depth: 30,
    height: 40,
    slots: { cabinet: 'paint-white', panel: 'plastic-black', pipe: 'metal-copper', flue: 'metal-galvanized' },
    defaultProps: { btu: 100000, afue: 95 },
    keywords: ['boiler', 'hydronic', 'radiant', 'hot water heat', 'b'],
    symbol: cabinetSymbol('BLR', false),
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const cab = H * 0.82;
      return kit.group(
        kit.box(W, cab, D, 0, 0, 0, 'cabinet'),
        kit.box(W * 0.45, cab * 0.12, 0.3, 0, cab * 0.72, D / 2, 'panel'),
        kit.cylinder(0.6, 0.6, H - cab, -W * 0.25, cab, -D * 0.2, 'pipe', 10),
        kit.cylinder(0.6, 0.6, H - cab, -W * 0.1, cab, -D * 0.2, 'pipe', 10),
        kit.cylinder(2, 2, H - cab, W * 0.2, cab, -D * 0.1, 'flue', 16),
      );
    },
    props: (app, o) => [numberField(app, o, 'btu', 'Input', 100000, 'BTU/h', 0, 1000), numberField(app, o, 'afue', 'Efficiency', 95, '% AFUE', 50, 1)],
  },
);

item(
  { role: 'terminal', abbr: 'BB', cost: 180 },
  {
    id: 'mep-baseboard-heater',
    name: 'Baseboard Heater',
    category: HVAC_CATEGORY,
    width: 48,
    depth: 3.5,
    height: 7,
    elevation: 1,
    mount: 'wall',
    slots: { body: 'paint-white', grille: 'paint-charcoal' },
    defaultProps: { watts: 1000 },
    keywords: ['baseboard', 'electric heat', 'heater', 'bb'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const h = o.depth / 2;
      // Heating element zig-zag.
      const pts: Vec2[] = [];
      const n = Math.max(4, Math.round(o.width / 4));
      for (let i = 0; i <= n; i++) pts.push(local(P(-w + 2 + ((o.width - 4) * i) / n, i % 2 ? h * 0.55 : -h * 0.55)));
      d.poly(pts, { stroke: { color: DET, width: 0.6 } });
      d.text(local(P(0, h + 3)), 'BB', { size: 3, color: OUT, bold: true });
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      return kit.group(
        kit.box(W - 2, H * 0.85, D * 0.9, 0, 0, -D * 0.05, 'body'),
        kit.box(W * 0.92, 0.25, D * 0.5, 0, H * 0.85, 0, 'grille'),
        kit.box(1, H, D, -W / 2 + 0.5, 0, 0, 'body'),
        kit.box(1, H, D, W / 2 - 0.5, 0, 0, 'body'),
      );
    },
    props: (app, o) => [numberField(app, o, 'watts', 'Output', 1000, 'W', 0, 250)],
  },
);

item(
  { role: 'terminal', abbr: 'RAD', cost: 650 },
  {
    id: 'mep-radiator',
    name: 'Radiator',
    category: HVAC_CATEGORY,
    width: 30,
    depth: 7,
    height: 25,
    slots: { body: 'paint-white', valve: 'metal-chrome' },
    defaultProps: { btu: 5000 },
    keywords: ['radiator', 'hydronic', 'cast iron', 'rad'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const h = o.depth / 2;
      const n = Math.max(3, Math.round(o.width / 2.5));
      for (let i = 1; i < n; i++) {
        const x = -w + (o.width * i) / n;
        line(d, local, P(x, -h + 0.6), P(x, h - 0.6), 0.45);
      }
      d.text(local(P(0, h + 3)), 'RAD', { size: 3, color: OUT, bold: true });
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const n = Math.max(3, Math.round(W / 2.5));
      const g = kit.group(kit.box(W, H * 0.08, D * 0.35, 0, H * 0.06, 0, 'body'), kit.box(W, H * 0.08, D * 0.35, 0, H * 0.86, 0, 'body'));
      const colW = (W / n) * 0.62;
      for (let i = 0; i < n; i++) g.add(kit.box(colW, H * 0.88, D * 0.85, -W / 2 + (W * (i + 0.5)) / n, H * 0.06, 0, 'body'));
      g.add(kit.box(W * 0.1, H * 0.06, D * 0.6, -W * 0.4, 0, 0, 'body'), kit.box(W * 0.1, H * 0.06, D * 0.6, W * 0.4, 0, 0, 'body'));
      g.add(xCyl(kit, 0.7, 2.5, -W / 2 - 1.2, H * 0.12, 0, 'valve', 12));
      return g;
    },
    props: (app, o) => [numberField(app, o, 'btu', 'Output', 5000, 'BTU/h', 0, 500)],
  },
);

// ---------------------------------------------------------------------------
// Registers and grilles

function grilleSymbol(kind: 'supply' | 'return'): CatalogItem['symbol'] {
  return (d, o, local) => {
    outline(d, o, local);
    const w = o.width / 2;
    const h = o.depth / 2;
    if (o.depth < 2.5) {
      // Wall grille seen edge-on: an arrow shows the airflow (out of / into the wall).
      line(d, local, P(0, h + 0.3), P(0, h + 4.2), 0.8, OUT);
      const [base, tip] = kind === 'supply' ? [h + 2.6, h + 4.4] : [h + 2.1, h + 0.3];
      d.polygon([local(P(-1.5, base)), local(P(1.5, base)), local(P(0, tip))], { fill: OUT });
      d.text(local(P(0, h + 7)), kind === 'supply' ? 'SR' : 'RA', { size: 3, color: OUT, bold: true });
      return;
    }
    const k = 0.82;
    line(d, local, P(-w * k, -h * k), P(w * k, h * k));
    if (kind === 'supply') line(d, local, P(-w * k, h * k), P(w * k, -h * k));
    else {
      // Return: a single diagonal with parallel louvres.
      for (let i = 1; i < 4; i++) {
        const t = (i / 4) * 2 - 1;
        line(d, local, P(-w * k, h * k * t), P(w * k, h * k * t), 0.4);
      }
    }
    if (o.width >= 16 && o.depth >= 16) d.polygon(rect(local, -w * 0.55, -h * 0.55, w * 0.55, h * 0.55), { stroke: { color: DET, width: 0.45 } });
  };
}

/** A flat grille plate whose face is the XZ plane (floor / ceiling) with louvres. */
function flatGrille(o: PlacedObject, kit: ModelKit, ceiling: boolean, bars: number, cross: boolean): THREE.Object3D {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const face = ceiling ? -0.08 : H - 0.12;
  const g = kit.group(kit.box(W, H, D, 0, 0, 0, 'frame'), kit.box(W * 0.84, 0.2, D * 0.84, 0, face, 0, 'louver'));
  for (let i = 0; i < bars; i++) {
    const t = -0.42 + (0.84 * (i + 0.5)) / bars;
    g.add(kit.box(W * 0.84, 0.25, 0.35, 0, face, D * t, 'frame'));
    if (cross) g.add(kit.box(0.35, 0.25, D * 0.84, W * t, face, 0, 'frame'));
  }
  return g;
}

/** A wall grille: face toward +Z. */
function wallGrille(o: PlacedObject, kit: ModelKit, bars: number): THREE.Object3D {
  const W = o.width;
  const D = o.depth;
  const H = o.height;
  const g = kit.group(kit.box(W, H, D * 0.6, 0, 0, -D * 0.2, 'frame'), kit.box(W * 0.86, H * 0.8, 0.2, 0, H * 0.1, D * 0.15, 'louver'));
  for (let i = 0; i < bars; i++) g.add(kit.box(W * 0.86, 0.3, 0.5, 0, H * 0.1 + (H * 0.8 * (i + 0.5)) / bars - 0.15, D * 0.2, 'frame'));
  return g;
}

const cfmProp = (fallback: number) => (app: App, o: PlacedObject): Field[] => [numberField(app, o, 'cfm', 'Airflow', fallback, 'CFM', 0, 5)];

item(
  { role: 'supply-register', abbr: 'SR', cost: 18 },
  {
    id: 'mep-floor-register',
    name: 'Floor Supply Register',
    category: HVAC_CATEGORY,
    width: 12,
    depth: 4,
    height: 0.5,
    slots: { frame: 'metal-brushed', louver: 'plastic-black' },
    defaultProps: { cfm: 80 },
    keywords: ['register', 'floor register', 'supply', 'vent', 'diffuser', 'hvac'],
    symbol: grilleSymbol('supply'),
    model: (o, kit) => flatGrille(o, kit, false, 3, false),
    props: cfmProp(80),
  },
);

item(
  { role: 'supply-register', abbr: 'CD', cost: 35 },
  {
    id: 'mep-ceiling-register',
    name: 'Ceiling Supply Diffuser',
    category: HVAC_CATEGORY,
    width: 12,
    depth: 12,
    height: 1,
    mount: 'ceiling',
    slots: { frame: 'paint-white', louver: 'paint-charcoal' },
    defaultProps: { cfm: 120 },
    keywords: ['diffuser', 'ceiling register', 'supply', 'vent', 'hvac'],
    symbol: grilleSymbol('supply'),
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      // Concentric square cones (a 4-way diffuser) below the plate.
      return kit.group(
        kit.box(W, H * 0.5, D, 0, H * 0.5, 0, 'frame'),
        kit.box(W * 0.84, 0.15, D * 0.84, 0, H * 0.4, 0, 'louver'),
        kit.box(W * 0.7, 0.3, D * 0.7, 0, H * 0.2, 0, 'frame'),
        kit.box(W * 0.56, 0.15, D * 0.56, 0, H * 0.12, 0, 'louver'),
        kit.box(W * 0.42, 0.3, D * 0.42, 0, 0, 0, 'frame'),
      );
    },
    props: cfmProp(120),
  },
);

item(
  { role: 'supply-register', abbr: 'SR', cost: 22 },
  {
    id: 'mep-wall-register',
    name: 'Wall Supply Register',
    category: HVAC_CATEGORY,
    width: 12,
    depth: 1,
    height: 6,
    elevation: 80,
    mount: 'wall',
    slots: { frame: 'paint-white', louver: 'paint-charcoal' },
    defaultProps: { cfm: 80 },
    keywords: ['wall register', 'sidewall', 'supply', 'vent', 'hvac'],
    symbol: grilleSymbol('supply'),
    model: (o, kit) => wallGrille(o, kit, 4),
    props: cfmProp(80),
  },
);

item(
  { role: 'return-grille', abbr: 'RA', cost: 40 },
  {
    id: 'mep-return-grille-wall',
    name: 'Return Air Grille (Wall)',
    category: HVAC_CATEGORY,
    width: 20,
    depth: 1,
    height: 14,
    elevation: 10,
    mount: 'wall',
    slots: { frame: 'paint-white', louver: 'paint-charcoal' },
    defaultProps: { cfm: 400 },
    keywords: ['return', 'grille', 'return air', 'filter grille', 'hvac'],
    symbol: grilleSymbol('return'),
    model: (o, kit) => wallGrille(o, kit, 8),
    props: cfmProp(400),
  },
);

item(
  { role: 'return-grille', abbr: 'RA', cost: 55 },
  {
    id: 'mep-return-grille-ceiling',
    name: 'Return Air Grille (Ceiling)',
    category: HVAC_CATEGORY,
    width: 24,
    depth: 24,
    height: 1,
    mount: 'ceiling',
    slots: { frame: 'paint-white', louver: 'paint-charcoal' },
    defaultProps: { cfm: 600 },
    keywords: ['return', 'grille', 'ceiling', 'return air', 'egg crate', 'hvac'],
    symbol: grilleSymbol('return'),
    model: (o, kit) => flatGrille(o, kit, true, 6, true),
    props: cfmProp(600),
  },
);

item(
  { role: 'hvac-equipment', abbr: 'ERV', cost: 1900 },
  {
    id: 'mep-erv',
    name: 'ERV / HRV',
    category: HVAC_CATEGORY,
    width: 30,
    depth: 18,
    height: 16,
    elevation: 60,
    mount: 'wall',
    slots: { body: 'paint-white', collar: 'metal-galvanized', panel: 'plastic-black' },
    defaultProps: { cfm: 150 },
    keywords: ['erv', 'hrv', 'energy recovery', 'heat recovery', 'ventilator', 'fresh air'],
    symbol(d, o, local) {
      outline(d, o, local);
      const w = o.width / 2;
      const h = o.depth / 2;
      for (const x of [-w * 0.62, w * 0.62]) for (const y of [-h * 0.4, h * 0.4]) d.circle(local(P(x, y)), Math.min(3, h * 0.32), { stroke: { color: DET, width: 0.5, dash: above(o) ? [2, 1.5] : undefined } });
      tag(d, o, local, 'ERV', P(0, 0), 0.75);
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const g = kit.group(kit.box(W, H, D, 0, 0, 0, 'body'), kit.box(W * 0.25, H * 0.25, 0.3, 0, H * 0.55, D / 2, 'panel'));
      const r = Math.min(3, D * 0.16);
      for (const x of [-W * 0.31, W * 0.31]) for (const z of [-D * 0.2, D * 0.2]) g.add(kit.cylinder(r, r, 3, x, H, z, 'collar', 16));
      return g;
    },
    props: cfmProp(150),
  },
);

item(
  { role: 'hvac-equipment', abbr: 'DH', cost: 1700 },
  {
    id: 'mep-dehumidifier',
    name: 'Whole-House Dehumidifier',
    category: HVAC_CATEGORY,
    width: 26,
    depth: 14,
    height: 20,
    slots: { body: 'paint-greige', collar: 'metal-galvanized', panel: 'plastic-black' },
    defaultProps: { pints: 70 },
    keywords: ['dehumidifier', 'humidity', 'dh', 'basement'],
    symbol(d, o, local) {
      outline(d, o, local);
      tag(d, o, local, 'DH');
    },
    model(o, kit) {
      const W = o.width;
      const D = o.depth;
      const H = o.height;
      const r = Math.min(4, H * 0.22);
      return kit.group(
        kit.box(W, H, D, 0, 0, 0, 'body'),
        kit.box(W * 0.3, H * 0.15, 0.3, W * 0.2, H * 0.7, D / 2, 'panel'),
        xCyl(kit, r, 3, -W / 2 - 1.5, H * 0.5, 0, 'collar', 16),
        xCyl(kit, r, 3, W / 2 + 1.5, H * 0.5, 0, 'collar', 16),
      );
    },
    props: (app, o) => [numberField(app, o, 'pints', 'Capacity', 70, 'pints/day', 0, 5)],
  },
);

/** Is this catalog category one whose items need water (for Connect Fixtures and the fixture schedule)? */
export function isPlumbingCategory(category: string): boolean {
  const c = category.toLowerCase();
  return c.startsWith('plumbing') || c.startsWith('appliances') || c.startsWith(PLUMBING_CATEGORY.toLowerCase());
}

export function isHvacCategory(category: string): boolean {
  return category.toLowerCase().startsWith(HVAC_CATEGORY.toLowerCase());
}
