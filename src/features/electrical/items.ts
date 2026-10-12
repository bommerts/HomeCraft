// The electrical and lighting library: outlets, jacks, switches, ceiling,
// wall and exterior light fixtures and devices (detectors, thermostat,
// panel, meter, fans...). Each is a catalog item on the 'electrical' layer
// with a CAD plan symbol, a 3D model (one merged mesh per material slot) and,
// for fixtures, LightSpecs that the 'interior-lights' builder turns into
// real lights. ElecMeta adds what schedules, estimates and wiring need.

import * as THREE from 'three';
import type { PlacedObject } from '../../core/model';
import { registerCatalogItem, registerMaterial, type CatalogItem, type LightSpec, type MaterialDef } from '../../core/registry';
import type { DrawingBuilder } from '../../core/drawing';
import { ID } from './ids';
import { Parts, type V3 } from './parts';
import { sym, type Local } from './symbols';
import { switchLabel } from './circuits';

export type DeviceKind = 'outlet' | 'switch' | 'light' | 'fan' | 'jack' | 'device';

export interface ElecMeta {
  id: string;
  kind: DeviceKind;
  /** Legend / schedule symbol, e.g. "GFI", "S3", "R6". */
  code: string;
  /** Description for schedules and estimates. */
  description: string;
  mount: 'wall' | 'ceiling' | 'floor';
  /** Wall devices: default height of the centre above the floor. */
  center?: number;
  /** Switches: nominal way (1 single-pole, 3, 4) and dimmer/timer. */
  ways?: 1 | 3 | 4;
  mod?: 'D' | 'T';
  /** Electrical box: 1-gang wall box, ceiling box, fan-rated box, floor box, or none (housing included). */
  box: 'wall' | 'ceiling' | 'fan' | 'floor' | 'none';
  /** Needs a cover plate (outlets, switches, jacks). */
  plate: boolean;
  /** Can be controlled by a switch. */
  load: boolean;
  /** Dedicated 240 V circuit. */
  circuit?: 'range' | 'dryer';
  /** Default unit cost (USD) for estimates. */
  cost: number;
  /** Fixtures: rated output and colour temperature. */
  lumens?: number;
  kelvin?: number;
}

const META = new Map<string, ElecMeta>();

/** Electrical data for a catalog id (undefined for non-electrical items). */
export function elecMeta(catalogId: string): ElecMeta | undefined {
  return META.get(catalogId);
}

export function allElecMeta(): ElecMeta[] {
  return [...META.values()];
}

/** Resolves the automatic way (1/3/4) of a placed switch; set by the wiring module. */
let wayResolver: (o: PlacedObject) => number | null = () => null;
export function setWayResolver(fn: (o: PlacedObject) => number | null): void {
  wayResolver = fn;
}

/** The label a switch shows: its automatic type when wired, else its nominal one. */
export function switchText(o: PlacedObject): string {
  const m = META.get(o.catalogId);
  const nominal = m?.ways ?? 1;
  let ways: number = nominal;
  if (o.props?.autoType !== false) {
    const auto = wayResolver(o);
    if (auto && auto > 1) ways = auto;
  }
  return switchLabel(ways, m?.mod);
}

// ---------------------------------------------------------------------------
// Fallback materials for the non-core ids used here (the Materials feature
// replaces them with textured versions).

const fallbacks: MaterialDef[] = [
  { id: 'plastic-white', name: 'White Plastic', category: 'Plastic', color: '#f4f2ee', roughness: 0.45 },
  { id: 'plastic-black', name: 'Black Plastic', category: 'Plastic', color: '#1d1d1f', roughness: 0.5 },
  { id: 'metal-black', name: 'Matte Black Metal', category: 'Metal', color: '#2a2a2b', roughness: 0.45, metalness: 0.6 },
  { id: 'metal-chrome', name: 'Polished Chrome', category: 'Metal', color: '#d9dde0', roughness: 0.12, metalness: 1 },
  { id: 'metal-bronze', name: 'Oil-Rubbed Bronze', category: 'Metal', color: '#4a3729', roughness: 0.45, metalness: 0.8 },
  { id: 'metal-brass', name: 'Brushed Brass', category: 'Metal', color: '#b8954e', roughness: 0.32, metalness: 1 },
  { id: 'metal-galvanized', name: 'Galvanized Steel', category: 'Metal', color: '#a6aaa9', roughness: 0.55, metalness: 0.75 },
  { id: 'glass-frosted', name: 'Frosted Glass', category: 'Glass', color: '#eef0ee', roughness: 0.55, opacity: 0.85 },
  { id: 'light-bulb', name: 'Light Bulb (lit)', category: 'Light', color: '#fff8ea', roughness: 0.2, emissive: '#ffe6b8', emissiveIntensity: 2.2 },
  { id: 'light-diffuser', name: 'Light Diffuser (lit)', category: 'Light', color: '#ffffff', roughness: 0.6, emissive: '#fff0d8', emissiveIntensity: 1.1 },
  { id: 'wood-walnut', name: 'Walnut', category: 'Wood', color: '#6b4a32', roughness: 0.6 },
  { id: 'paint-gray', name: 'Gray Paint', category: 'Paint', color: '#8d8f8e', roughness: 0.7, metalness: 0.15 },
  { id: 'paint-red', name: 'Red Paint', category: 'Paint', color: '#b3322b', roughness: 0.6 },
  { id: 'paint-green', name: 'Green Paint', category: 'Paint', color: '#3f8f4e', roughness: 0.6 },
];
for (const m of fallbacks) registerMaterial(m);

/** Material slots shared by fixtures: glowing parts and their unlit versions. */
const GLOW = { lens: 'light-diffuser', lensOff: 'glass-frosted', bulb: 'light-bulb', bulbOff: 'glass-frosted' };

// ---------------------------------------------------------------------------
// Item helper

interface Def extends Omit<ElecMeta, 'id' | 'mount'> {
  id: string;
  name: string;
  category: string;
  mount: 'wall' | 'ceiling' | 'floor';
  width: number;
  depth: number;
  height: number;
  slots: Record<string, string>;
  keywords: string[];
  symbol: (d: DrawingBuilder, o: PlacedObject, L: Local) => void;
  /** Model in the item's nominal size (scaled to the object's size). */
  model: (p: Parts, o: PlacedObject) => void;
  /** Light sources in the item's nominal size. */
  lights?: (o: PlacedObject) => LightSpec[];
  /** Layer (default 'electrical'). */
  layer?: string;
  /** Extra default properties of new objects. */
  props?: Record<string, unknown>;
}

function define(def: Def): void {
  const meta: ElecMeta = {
    id: def.id,
    kind: def.kind,
    code: def.code,
    description: def.description,
    mount: def.mount,
    center: def.center,
    ways: def.ways,
    mod: def.mod,
    box: def.box,
    plate: def.plate,
    load: def.load,
    circuit: def.circuit,
    cost: def.cost,
    lumens: def.lumens,
    kelvin: def.kelvin,
  };
  META.set(def.id, meta);
  const defaultProps: Record<string, unknown> = {};
  if (def.lights) Object.assign(defaultProps, { on: true, lumens: def.lumens ?? 800, kelvin: def.kelvin ?? 2700 });
  if (def.kind === 'switch') defaultProps.autoType = true;
  if (def.props) Object.assign(defaultProps, def.props);
  const item: CatalogItem = {
    id: def.id,
    name: def.name,
    category: def.category,
    width: def.width,
    depth: def.depth,
    height: def.height,
    elevation: def.mount === 'wall' ? Math.max(0, (def.center ?? 14) - def.height / 2) : 0,
    mount: def.mount,
    layer: def.layer ?? 'electrical',
    slots: def.slots,
    keywords: def.keywords,
    defaultProps: Object.keys(defaultProps).length ? defaultProps : undefined,
    symbol: def.symbol,
    model(o, kit) {
      const p = new Parts(o, kit);
      def.model(p, o);
      const g = p.build();
      g.scale.set(o.width / def.width || 1, o.height / def.height || 1, o.depth / def.depth || 1);
      return g;
    },
  };
  if (def.lights) {
    const lights = def.lights;
    item.lights = (o) => {
      const sx = o.width / def.width || 1;
      const sy = o.height / def.height || 1;
      const sz = o.depth / def.depth || 1;
      const s = (v: [number, number, number]): [number, number, number] => [v[0] * sx, v[1] * sy, v[2] * sz];
      return lights(o).map((l) => ({ ...l, position: s(l.position), target: l.target ? s(l.target) : undefined }));
    };
  }
  registerCatalogItem(item);
}

const PI = Math.PI;

// ---------------------------------------------------------------------------
// Wall plates (2-3/4" x 4-1/2" standard; back on the wall face at z = -depth/2)

function plate(p: Parts, D: number, H = 4.5, W = 2.75): number {
  const z0 = -D / 2;
  p.box('plate', W, H, 0.2, 0, H / 2, z0 + 0.1);
  return z0 + 0.2;
}

function duplexFace(p: Parts, z: number, yc: number): void {
  p.box('plate', 1.38, 1.15, 0.16, 0, yc, z + 0.08);
  p.box('slots', 0.07, 0.3, 0.03, -0.27, yc + 0.12, z + 0.17);
  p.box('slots', 0.07, 0.38, 0.03, 0.27, yc + 0.12, z + 0.17);
  p.box('slots', 0.17, 0.17, 0.03, 0, yc - 0.3, z + 0.17);
}

function decoraFrame(p: Parts, z: number, yc: number): void {
  p.box('plate', 1.34, 2.64, 0.12, 0, yc, z + 0.06);
}

const OUTLET_SLOTS = { plate: 'plastic-white', slots: 'plastic-black' };

// ---------------------------------------------------------------------------
// Outlets

const outletKw = ['outlet', 'receptacle', 'plug', 'electrical'];

define({
  id: ID.outletDuplex,
  name: 'Duplex Outlet 110V',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: 'DUP',
  description: 'Duplex receptacle, 15 A 125 V',
  mount: 'wall',
  center: 14,
  width: 2.75,
  depth: 0.5,
  height: 4.5,
  box: 'wall',
  plate: true,
  load: true,
  cost: 3,
  slots: OUTLET_SLOTS,
  keywords: [...outletKw, '110v', '120v', 'duplex'],
  symbol: sym.duplex,
  model(p) {
    const z = plate(p, 0.5);
    duplexFace(p, z, 2.25 + 0.78);
    duplexFace(p, z, 2.25 - 0.78);
  },
});

define({
  id: ID.outletGfci,
  name: 'GFCI Outlet',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: 'GFI',
  description: 'GFCI receptacle, 20 A 125 V',
  mount: 'wall',
  center: 14,
  width: 2.75,
  depth: 0.6,
  height: 4.5,
  box: 'wall',
  plate: true,
  load: true,
  cost: 22,
  slots: OUTLET_SLOTS,
  keywords: [...outletKw, 'gfci', 'gfi', 'ground fault', 'kitchen', 'bath'],
  symbol: sym.gfci,
  model(p) {
    const z = plate(p, 0.6);
    decoraFrame(p, z, 2.25);
    for (const dy of [0.82, -0.82]) {
      p.box('slots', 0.07, 0.3, 0.03, -0.27, 2.25 + dy + 0.1, z + 0.13);
      p.box('slots', 0.07, 0.38, 0.03, 0.27, 2.25 + dy + 0.1, z + 0.13);
      p.box('slots', 0.16, 0.16, 0.03, 0, 2.25 + dy - 0.25, z + 0.13);
    }
    p.box('slots', 0.56, 0.24, 0.1, 0, 2.25 + 0.17, z + 0.15);
    p.box('plate', 0.56, 0.24, 0.12, 0, 2.25 - 0.17, z + 0.16);
  },
});

function bigReceptacle(p: Parts, D: number): void {
  const z = plate(p, D, 4.6, 4.6);
  p.disc('plate', 1.2, 0.22, 0, 2.3, z + 0.11, 28);
  p.box('slots', 0.12, 0.55, 0.04, -0.5, 2.5, z + 0.23, [0, 0, 0.45]);
  p.box('slots', 0.12, 0.55, 0.04, 0.5, 2.5, z + 0.23, [0, 0, -0.45]);
  p.box('slots', 0.12, 0.45, 0.04, 0, 1.75, z + 0.23);
}

define({
  id: ID.outletRange,
  name: '240V Range Outlet',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: '240R',
  description: 'Range receptacle, 50 A 125/250 V (NEMA 14-50)',
  mount: 'wall',
  center: 6,
  width: 4.6,
  depth: 0.7,
  height: 4.6,
  box: 'wall',
  plate: true,
  load: false,
  circuit: 'range',
  cost: 18,
  slots: OUTLET_SLOTS,
  keywords: [...outletKw, '240v', '220v', 'range', 'stove', 'oven'],
  symbol: sym.range,
  model: (p) => bigReceptacle(p, 0.7),
});

define({
  id: ID.outletDryer,
  name: '240V Dryer Outlet',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: '240D',
  description: 'Dryer receptacle, 30 A 125/250 V (NEMA 14-30)',
  mount: 'wall',
  center: 30,
  width: 4.6,
  depth: 0.7,
  height: 4.6,
  box: 'wall',
  plate: true,
  load: false,
  circuit: 'dryer',
  cost: 15,
  slots: OUTLET_SLOTS,
  keywords: [...outletKw, '240v', '220v', 'dryer', 'laundry'],
  symbol: sym.dryer,
  model: (p) => bigReceptacle(p, 0.7),
});

define({
  id: ID.outletUsb,
  name: 'USB Outlet',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: 'USB',
  description: 'Receptacle with USB-A/USB-C charger, 20 A',
  mount: 'wall',
  center: 14,
  width: 2.75,
  depth: 0.6,
  height: 4.5,
  box: 'wall',
  plate: true,
  load: true,
  cost: 25,
  slots: OUTLET_SLOTS,
  keywords: [...outletKw, 'usb', 'charger'],
  symbol: sym.usb,
  model(p) {
    const z = plate(p, 0.6);
    decoraFrame(p, z, 2.25);
    p.box('slots', 0.07, 0.3, 0.03, -0.27, 2.25 + 0.88, z + 0.13);
    p.box('slots', 0.07, 0.38, 0.03, 0.27, 2.25 + 0.88, z + 0.13);
    p.box('slots', 0.16, 0.16, 0.03, 0, 2.25 + 0.42, z + 0.13);
    p.box('slots', 0.46, 0.17, 0.05, 0, 2.25 - 0.45, z + 0.13);
    p.box('slots', 0.34, 0.14, 0.05, 0, 2.25 - 0.85, z + 0.13);
  },
});

define({
  id: ID.outletWp,
  name: 'Weatherproof Outlet (GFCI)',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: 'WP',
  description: 'Weather-resistant GFCI receptacle with in-use cover',
  mount: 'wall',
  center: 18,
  width: 4,
  depth: 3,
  height: 6,
  box: 'wall',
  plate: false,
  load: true,
  cost: 35,
  slots: { ...OUTLET_SLOTS, cover: 'plastic-white' },
  keywords: [...outletKw, 'weatherproof', 'wp', 'exterior', 'outdoor', 'gfci'],
  symbol: sym.weatherproof,
  model(p) {
    const z0 = -1.5;
    p.box('cover', 4, 6, 0.35, 0, 3, z0 + 0.175);
    p.box('cover', 3.5, 5.1, 2.25, 0, 2.85, z0 + 0.35 + 1.125);
    p.box('cover', 3.7, 0.5, 2.45, 0, 5.55, z0 + 0.35 + 1.22);
    p.box('slots', 3.2, 0.06, 0.06, 0, 0.6, z0 + 2.6);
  },
});

define({
  id: ID.outletFloor,
  name: 'Floor Outlet',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: 'FLR',
  description: 'Floor box with duplex receptacle and brass cover',
  mount: 'floor',
  width: 4.6,
  depth: 4.6,
  height: 0.25,
  box: 'floor',
  plate: false,
  load: true,
  cost: 60,
  slots: { plate: 'metal-brass', slots: 'plastic-black' },
  keywords: [...outletKw, 'floor', 'island'],
  symbol: sym.floorOutlet,
  model(p) {
    p.box('plate', 4.6, 0.12, 4.6, 0, 0.06, 0);
    for (const x of [-1.05, 1.05]) {
      p.box('slots', 1.7, 0.04, 3.1, x, 0.13, 0);
      p.box('plate', 1.55, 0.08, 2.95, x, 0.18, 0);
    }
  },
});

define({
  id: ID.outletCeiling,
  name: 'Ceiling Outlet',
  category: 'Electrical/Outlets',
  kind: 'outlet',
  code: 'CLG',
  description: 'Ceiling-mounted duplex receptacle in a round box (garage door opener, attic)',
  mount: 'ceiling',
  width: 4.5,
  depth: 4.5,
  height: 1.5,
  box: 'ceiling',
  plate: true,
  load: true,
  cost: 8,
  slots: OUTLET_SLOTS,
  keywords: [...outletKw, 'ceiling', 'garage', 'opener'],
  symbol: sym.ceilingOutlet,
  model(p) {
    // Round cover against the ceiling (object top), receptacle face pointing down.
    const H = 1.5;
    p.cyl('plate', 2.25, 2.25, 0.2, 0, H - 0.6, 0, 32);
    for (const x of [-0.27, 0.27]) {
      p.box('slots', 0.07, 0.03, 0.34, x, H - 0.72, 0.62);
      p.box('slots', 0.07, 0.03, 0.34, x, H - 0.72, -0.62);
    }
    p.box('plate', 1.38, 0.12, 1.15, 0, H - 0.66, 0.62);
    p.box('plate', 1.38, 0.12, 1.15, 0, H - 0.66, -0.62);
  },
});

function jack(p: Parts, D: number): number {
  const z = plate(p, D);
  decoraFrame(p, z, 2.25);
  return z + 0.12;
}

define({
  id: ID.jackData,
  name: 'Data Jack (Cat 6)',
  category: 'Electrical/Outlets',
  kind: 'jack',
  code: 'DATA',
  description: 'Cat 6 data jack with wall plate',
  mount: 'wall',
  center: 14,
  width: 2.75,
  depth: 0.5,
  height: 4.5,
  box: 'wall',
  plate: true,
  load: false,
  cost: 12,
  slots: OUTLET_SLOTS,
  keywords: ['data', 'network', 'ethernet', 'cat6', 'jack', 'low voltage'],
  symbol: sym.jack('D', false),
  model(p) {
    const z = jack(p, 0.5);
    for (const y of [2.25 + 0.55, 2.25 - 0.55]) p.box('slots', 0.62, 0.66, 0.06, 0, y, z + 0.02);
  },
});

define({
  id: ID.jackPhone,
  name: 'Phone Jack',
  category: 'Electrical/Outlets',
  kind: 'jack',
  code: 'TEL',
  description: 'Telephone jack (RJ11) with wall plate',
  mount: 'wall',
  center: 14,
  width: 2.75,
  depth: 0.5,
  height: 4.5,
  box: 'wall',
  plate: true,
  load: false,
  cost: 8,
  slots: OUTLET_SLOTS,
  keywords: ['phone', 'telephone', 'rj11', 'jack', 'low voltage'],
  symbol: sym.jack('', true),
  model(p) {
    const z = jack(p, 0.5);
    p.box('slots', 0.5, 0.5, 0.06, 0, 2.25, z + 0.02);
  },
});

define({
  id: ID.jackTv,
  name: 'TV / Coax Jack',
  category: 'Electrical/Outlets',
  kind: 'jack',
  code: 'TV',
  description: 'Coaxial TV jack (F-connector) with wall plate',
  mount: 'wall',
  center: 14,
  width: 2.75,
  depth: 0.9,
  height: 4.5,
  box: 'wall',
  plate: true,
  load: false,
  cost: 8,
  slots: { ...OUTLET_SLOTS, metal: 'metal-brushed' },
  keywords: ['tv', 'cable', 'coax', 'antenna', 'jack', 'low voltage'],
  symbol: sym.jack('TV', false),
  model(p) {
    const z = jack(p, 0.9);
    p.cyl('metal', 0.33, 0.33, 0.22, 0, 2.25, z + 0.11, 6, [PI / 2, 0, 0]);
    p.cyl('metal', 0.19, 0.19, 0.42, 0, 2.25, z + 0.43, 14, [PI / 2, 0, 0]);
  },
});

// ---------------------------------------------------------------------------
// Switches (decorator rockers)

const switchKw = ['switch', 'light switch', 'rocker', 'electrical'];

function rocker(p: Parts, D: number, kind: 'plain' | 'dimmer' | 'timer'): void {
  const z = plate(p, D);
  decoraFrame(p, z, 2.25);
  const zf = z + 0.12;
  if (kind === 'plain') {
    p.box('plate', 1.2, 2.48, 0.14, 0, 2.25, zf + 0.07, [0.035, 0, 0]);
  } else if (kind === 'dimmer') {
    p.box('plate', 0.84, 2.48, 0.14, -0.2, 2.25, zf + 0.07, [0.035, 0, 0]);
    p.box('slots', 0.1, 2.1, 0.03, 0.42, 2.25, zf + 0.015);
    p.box('plate', 0.24, 0.34, 0.16, 0.42, 2.6, zf + 0.08);
  } else {
    p.box('slots', 1.05, 0.62, 0.04, 0, 2.95, zf + 0.02);
    for (const x of [-0.27, 0.27]) for (const y of [2.05, 1.6]) p.box('plate', 0.44, 0.32, 0.12, x, y, zf + 0.06);
  }
}

function switchDef(id: string, name: string, ways: 1 | 3 | 4, mod: 'D' | 'T' | undefined, cost: number, kw: string[], description: string): void {
  define({
    id,
    name,
    category: 'Electrical/Switches',
    kind: 'switch',
    code: switchLabel(ways, mod),
    description,
    mount: 'wall',
    center: 48,
    width: 2.75,
    depth: 0.55,
    height: 4.5,
    ways,
    mod,
    box: 'wall',
    plate: true,
    load: false,
    cost,
    slots: OUTLET_SLOTS,
    keywords: [...switchKw, ...kw],
    symbol: (d, o, L) => sym.switch(() => switchText(o))(d, o, L),
    model: (p) => rocker(p, 0.55, mod === 'D' ? 'dimmer' : mod === 'T' ? 'timer' : 'plain'),
  });
}

switchDef(ID.switch1, 'Single-Pole Switch', 1, undefined, 3, ['single pole', 'S'], 'Single-pole switch, 15 A');
switchDef(ID.switch3, '3-Way Switch', 3, undefined, 6, ['3-way', 'three way', 'S3'], '3-way switch, 15 A');
switchDef(ID.switch4, '4-Way Switch', 4, undefined, 14, ['4-way', 'four way', 'S4'], '4-way switch, 15 A');
switchDef(ID.switchDimmer, 'Dimmer Switch', 1, 'D', 25, ['dimmer', 'slide', 'SD'], 'LED dimmer switch, 600 W');
switchDef(ID.switchTimer, 'Timer Switch', 1, 'T', 35, ['timer', 'countdown', 'exhaust fan'], 'Digital countdown timer switch');

define({
  id: ID.switchWp,
  name: 'Weatherproof Switch',
  category: 'Electrical/Switches',
  kind: 'switch',
  code: 'S WP',
  description: 'Single-pole switch with weatherproof cover, 15 A',
  mount: 'wall',
  center: 48,
  width: 3.6,
  depth: 1.4,
  height: 5.2,
  ways: 1,
  box: 'wall',
  plate: true,
  load: false,
  cost: 14,
  slots: { ...OUTLET_SLOTS, cover: 'paint-gray' },
  keywords: [...switchKw, 'weatherproof', 'exterior', 'outdoor', 'WP'],
  symbol: (d, o, L) => sym.switch(() => `${switchText(o)}wp`)(d, o, L),
  model(p) {
    const z0 = -1.4 / 2;
    p.box('cover', 3.6, 5.2, 0.3, 0, 2.6, z0 + 0.15);
    p.box('cover', 2.9, 4.4, 0.9, 0, 2.6, z0 + 0.3 + 0.45);
    p.box('plate', 1.0, 2.2, 0.12, 0, 2.6, z0 + 1.26);
  },
});

// ---------------------------------------------------------------------------
// Ceiling fixtures. The ceiling's underside sits 1/2" below the object's top
// (the core ceiling is a 1/2" slab), so visible parts stay below H - 0.5.

const lightKw = ['light', 'lighting', 'fixture', 'lamp'];

function recessedDef(id: string, name: string, size: number, lumens: number, cost: number): void {
  const W = size;
  const H = 1.25;
  define({
    id,
    name,
    category: 'Lighting/Ceiling',
    kind: 'light',
    code: size < 6 ? 'R4' : 'R6',
    description: `${name}, LED wafer, ${lumens} lm`,
    mount: 'ceiling',
    width: W,
    depth: W,
    height: H,
    box: 'none',
    plate: false,
    load: true,
    cost,
    lumens,
    kelvin: 3000,
    slots: { trim: 'plastic-white', ...GLOW },
    keywords: [...lightKw, 'recessed', 'can', 'downlight', 'pot light'],
    symbol: sym.recessed,
    model(p) {
      const R = W / 2;
      const cy = H - 0.5;
      p.lathe('trim', [
        [R * 0.74, cy - 0.17],
        [R * 0.95, cy - 0.1],
        [R, cy - 0.01],
      ], 40);
      p.lathe('trim', [
        [R * 0.73, cy + 0.05],
        [R * 0.74, cy - 0.17],
      ], 40);
      p.cyl(p.lens, R * 0.73, R * 0.73, 0.04, 0, cy - 0.07, 0, 40);
    },
    lights: () => [{ type: 'spot', position: [0, H - 0.75, 0], target: [0, -100, 0], angle: 58, lumens }],
  });
}

recessedDef(ID.recessed4, 'Recessed Light 4"', 5.5, 650, 25);
recessedDef(ID.recessed6, 'Recessed Light 6"', 7.6, 900, 30);

define({
  id: ID.flush,
  name: 'Flush Mount Light',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'FM',
  description: 'Flush-mount ceiling fixture, 13" dome',
  mount: 'ceiling',
  width: 13,
  depth: 13,
  height: 5,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 45,
  lumens: 1600,
  kelvin: 2700,
  slots: { metal: 'metal-brushed', ...GLOW },
  keywords: [...lightKw, 'flush', 'ceiling', 'dome'],
  symbol: sym.ceiling,
  model(p) {
    const H = 5;
    const R = 6.5 * 0.92;
    const rim = H - 1.2;
    p.cyl('metal', R, R + 0.15, 0.75, 0, H - 0.875, 0, 40);
    const prof: [number, number][] = [];
    for (let i = 0; i <= 10; i++) {
      const a = (i / 10) * (PI / 2);
      prof.push([R * Math.sin(a), rim - (rim - 0.3) * Math.cos(a)]);
    }
    p.lathe(p.lens, prof, 36);
    p.torus('metal', R, 0.13, 0, rim, 0);
    p.sphere('metal', 0.32, 0, 0.3, 0, 10, 8);
  },
  lights: () => [{ type: 'point', position: [0, 2, 0], lumens: 1600 }],
});

define({
  id: ID.semiFlush,
  name: 'Semi-Flush Light',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'SF',
  description: 'Semi-flush ceiling fixture, 15" glass bowl',
  mount: 'ceiling',
  width: 15,
  depth: 15,
  height: 9,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 75,
  lumens: 1600,
  kelvin: 2700,
  slots: { metal: 'metal-bronze', ...GLOW },
  keywords: [...lightKw, 'semi flush', 'ceiling', 'bowl'],
  symbol: sym.semiFlush,
  model(p) {
    const cy = 9 - 0.5;
    p.cyl('metal', 2.4, 2.7, 0.75, 0, cy - 0.375, 0, 28);
    p.rod('metal', [0, cy - 0.75, 0], [0, 4.6, 0], 0.28, 10);
    const bowl: [number, number][] = [
      [0, 0.4],
      [2.6, 0.62],
      [5, 1.55],
      [6.6, 3.0],
      [7.3, 4.5],
    ];
    p.lathe(p.lens, bowl, 36);
    p.lathe(p.lens, bowl.map(([r, y]) => [r * 0.97, y + 0.06] as [number, number]).reverse(), 36);
    p.torus('metal', 7.3, 0.16, 0, 4.55, 0);
    for (let i = 0; i < 3; i++) {
      const a = (i * 2 * PI) / 3;
      p.rod('metal', [0, 4.7, 0], [Math.cos(a) * 7.2, 4.6, Math.sin(a) * 7.2], 0.12, 6);
    }
    p.sphere('metal', 0.38, 0, 0.36, 0, 10, 8);
  },
  lights: () => [{ type: 'point', position: [0, 2.6, 0], lumens: 1600 }],
});

define({
  id: ID.pendant,
  name: 'Pendant Light',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'P',
  description: 'Pendant, 12" metal dome shade',
  mount: 'ceiling',
  width: 12,
  depth: 12,
  height: 36,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 120,
  lumens: 800,
  kelvin: 2700,
  slots: { metal: 'metal-black', shade: 'paint-white', cord: 'plastic-black', ...GLOW },
  keywords: [...lightKw, 'pendant', 'hanging', 'island', 'dome'],
  symbol: sym.pendant,
  model(p) {
    const cy = 36 - 0.5;
    p.cyl('metal', 2.3, 2.6, 0.8, 0, cy - 0.4, 0, 28);
    p.rod('cord', [0, cy - 0.8, 0], [0, 9.1, 0], 0.13, 6);
    p.lathe('metal', [
      [6, 0],
      [5.9, 0.4],
      [4.2, 4.5],
      [2.0, 8.0],
      [1.0, 9.2],
    ], 40);
    p.lathe('shade', [
      [0.9, 9.0],
      [1.9, 7.8],
      [4.1, 4.4],
      [5.78, 0.45],
      [5.86, 0.06],
    ], 40);
    p.torus('metal', 5.95, 0.12, 0, 0.06, 0);
    p.cyl('metal', 0.7, 0.7, 1.4, 0, 7.4, 0, 12);
    p.sphere(p.bulb, 1.4, 0, 5.3, 0, 16, 12);
  },
  // The metal shade sends the light down.
  lights: () => [{ type: 'spot', position: [0, 4.6, 0], target: [0, -100, 0], angle: 70, lumens: 800 }],
});

define({
  id: ID.chandelier,
  name: 'Chandelier',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'CH',
  description: '6-light chandelier, 26"',
  mount: 'ceiling',
  width: 26,
  depth: 26,
  height: 30,
  box: 'fan',
  plate: false,
  load: true,
  cost: 350,
  lumens: 2400,
  kelvin: 2700,
  slots: { metal: 'metal-black', sleeve: 'trim-white', ...GLOW },
  keywords: [...lightKw, 'chandelier', 'dining', 'candle'],
  symbol: sym.chandelier,
  model(p) {
    const cy = 30 - 0.5;
    p.cyl('metal', 2.6, 2.9, 1, 0, cy - 0.5, 0, 28);
    p.rod('metal', [0, cy - 1, 0], [0, 18, 0], 0.2, 6);
    p.lathe('metal', [
      [0, 5.4],
      [0.9, 5.7],
      [1.4, 7],
      [1.0, 9.2],
      [1.7, 10.4],
      [1.1, 12.4],
      [0.6, 15.6],
      [0.8, 17.4],
      [0.25, 18.3],
    ], 20);
    p.torus('metal', 1.9, 0.35, 0, 10, 0);
    for (let i = 0; i < 6; i++) {
      const a = (i * PI) / 3;
      const c = Math.cos(a);
      const s = Math.sin(a);
      p.rod('metal', [c * 1.6, 10, s * 1.6], [c * 9.4, 9.3, s * 9.4], 0.22);
      p.rod('metal', [c * 9.4, 9.3, s * 9.4], [c * 11.3, 11.6, s * 11.3], 0.22);
      p.cyl('metal', 1.0, 0.5, 0.8, c * 11.3, 12, s * 11.3, 14);
      p.cyl('sleeve', 0.45, 0.45, 2.6, c * 11.3, 13.7, s * 11.3, 10);
      p.sphere(p.bulb, 0.5, c * 11.3, 15.6, s * 11.3, 10, 8, 1.7);
    }
    p.sphere('metal', 0.75, 0, 5.1, 0, 12, 8);
  },
  lights: () => [{ type: 'point', position: [0, 14, 0], lumens: 2400 }],
});

define({
  id: ID.island,
  name: 'Linear Island Pendant',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'LP',
  description: 'Linear LED island pendant, 48"',
  mount: 'ceiling',
  width: 48,
  depth: 6,
  height: 36,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 300,
  lumens: 3000,
  kelvin: 3000,
  slots: { metal: 'metal-black', cord: 'metal-brushed', ...GLOW },
  keywords: [...lightKw, 'linear', 'island', 'pendant', 'kitchen', 'bar'],
  symbol: sym.island,
  model(p) {
    const cy = 36 - 0.5;
    for (const x of [-18, 18]) {
      p.cyl('metal', 2.0, 2.2, 0.7, x, cy - 0.35, 0, 20);
      p.rod('cord', [x, cy - 0.7, 0], [x, 3.4, 0], 0.07, 6);
    }
    p.box('metal', 48, 3.0, 6, 0, 1.9, 0);
    p.box(p.lens, 47, 0.1, 5, 0, 0.36, 0);
  },
  lights: () => [{ type: 'spot', position: [0, 0, 0], target: [0, -100, 0], angle: 70, lumens: 3000 }],
});

/** Track heads: pivot points and their aim (down, tilted 30 degrees toward the front). */
const TRACK_HEADS: V3[] = [
  [-16, 3.3, 0],
  [0, 3.3, 0],
  [16, 3.3, 0],
];
const TRACK_DIR: V3 = [0, -Math.cos(PI / 6), Math.sin(PI / 6)];

define({
  id: ID.track,
  name: 'Track Light (3 heads)',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'TR',
  description: 'Track lighting, 48" with 3 adjustable heads',
  mount: 'ceiling',
  width: 48,
  depth: 4,
  height: 6,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 150,
  lumens: 1500,
  kelvin: 3000,
  slots: { metal: 'metal-black', ...GLOW },
  keywords: [...lightKw, 'track', 'spot', 'accent', 'gallery'],
  symbol: sym.track,
  model(p) {
    const cy = 6 - 0.5;
    p.box('metal', 48, 0.9, 1.4, 0, cy - 0.45, 0);
    const rot: V3 = [(5 * PI) / 6, 0, 0];
    for (const [x, y, z] of TRACK_HEADS) {
      p.box('metal', 1.1, 0.7, 1.1, x, cy - 1.25, 0);
      p.rod('metal', [x, cy - 1.6, 0], [x, y, z], 0.18, 6);
      const c = [x + TRACK_DIR[0] * 2.1, y + TRACK_DIR[1] * 2.1, z + TRACK_DIR[2] * 2.1];
      p.cyl('metal', 1.35, 1.15, 4.2, c[0], c[1], c[2], 18, rot);
      const f = [x + TRACK_DIR[0] * 4.22, y + TRACK_DIR[1] * 4.22, z + TRACK_DIR[2] * 4.22];
      p.cyl(p.lens, 1.1, 1.1, 0.04, f[0], f[1], f[2], 18, rot);
    }
  },
  lights: () =>
    TRACK_HEADS.map(([x, y, z]) => {
      const at: [number, number, number] = [x + TRACK_DIR[0] * 4.4, y + TRACK_DIR[1] * 4.4, z + TRACK_DIR[2] * 4.4];
      return { type: 'spot' as const, position: at, target: [at[0] + TRACK_DIR[0] * 100, at[1] + TRACK_DIR[1] * 100, at[2] + TRACK_DIR[2] * 100], angle: 22, lumens: 500 };
    }),
});

define({
  id: ID.fanLight,
  name: 'Ceiling Fan with Light',
  category: 'Lighting/Ceiling',
  kind: 'fan',
  code: 'CF',
  description: '52" ceiling fan with LED light kit',
  mount: 'ceiling',
  width: 52,
  depth: 52,
  height: 14,
  box: 'fan',
  plate: false,
  load: true,
  cost: 220,
  lumens: 1200,
  kelvin: 3000,
  slots: { metal: 'metal-bronze', blade: 'wood-walnut', ...GLOW },
  keywords: [...lightKw, 'fan', 'ceiling fan', 'paddle'],
  symbol: sym.fan,
  model(p) {
    const cy = 14 - 0.5;
    p.cyl('metal', 2.8, 3.1, 1.6, 0, cy - 0.8, 0, 28);
    p.rod('metal', [0, cy - 1.6, 0], [0, 7.8, 0], 0.4, 10);
    p.lathe('metal', [
      [3.6, 4.0],
      [4.3, 4.6],
      [4.45, 6.0],
      [3.9, 7.2],
      [1.3, 8.0],
      [0.5, 8.1],
    ], 32);
    p.cyl('metal', 3.6, 3.1, 0.9, 0, 3.55, 0, 28);
    p.lathe(p.lens, [
      [0, 0.5],
      [1.9, 0.75],
      [2.9, 1.6],
      [3.15, 3.1],
    ], 28);
    for (let i = 0; i < 5; i++) {
      const a = 0.3 + (i * 2 * PI) / 5;
      const spin = new THREE.Matrix4().makeRotationY(a);
      const blade = spin.clone().multiply(new THREE.Matrix4().makeTranslation(15.6, 5.3, 0)).multiply(new THREE.Matrix4().makeRotationX(0.2));
      p.geo('blade', new THREE.BoxGeometry(20, 0.25, 5.4), blade);
      p.geo('metal', new THREE.BoxGeometry(6, 0.35, 1.3), spin.clone().multiply(new THREE.Matrix4().makeTranslation(6.2, 5.15, 0)));
    }
  },
  // The light kit shines down and out; the motor and blades above it stay unlit.
  lights: () => [{ type: 'spot', position: [0, 1.4, 0], target: [0, -100, 0], angle: 88, lumens: 1200 }],
});

define({
  id: ID.panelLight,
  name: 'LED Panel 2x2',
  category: 'Lighting/Ceiling',
  kind: 'light',
  code: 'LED',
  description: 'LED flat panel 2\' x 2\', 3500 lm',
  mount: 'ceiling',
  width: 24,
  depth: 24,
  height: 1.5,
  box: 'none',
  plate: false,
  load: true,
  cost: 90,
  lumens: 3500,
  kelvin: 4000,
  slots: { trim: 'plastic-white', ...GLOW },
  keywords: [...lightKw, 'panel', 'troffer', 'led', 'office', 'garage', 'flat'],
  symbol: sym.panelLight,
  model(p) {
    const cy = 1.5 - 0.5;
    p.box('trim', 24, 0.6, 1, 0, cy - 0.3, 11.5);
    p.box('trim', 24, 0.6, 1, 0, cy - 0.3, -11.5);
    p.box('trim', 1, 0.6, 22, 11.5, cy - 0.3, 0);
    p.box('trim', 1, 0.6, 22, -11.5, cy - 0.3, 0);
    p.box(p.lens, 22.2, 0.08, 22.2, 0, cy - 0.5, 0);
  },
  lights: () => [{ type: 'spot', position: [0, 0, 0], target: [0, -100, 0], angle: 78, lumens: 3500 }],
});

// ---------------------------------------------------------------------------
// Wall fixtures (back on the wall at z = -depth/2)

define({
  id: ID.sconce,
  name: 'Wall Sconce',
  category: 'Lighting/Wall',
  kind: 'light',
  code: 'SC',
  description: 'Wall sconce with frosted cylinder shade',
  mount: 'wall',
  center: 66,
  width: 6,
  depth: 8,
  height: 12,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 70,
  lumens: 450,
  kelvin: 2700,
  slots: { metal: 'metal-brass', ...GLOW },
  keywords: [...lightKw, 'sconce', 'wall light', 'bracket'],
  symbol: sym.sconce,
  model(p) {
    const z0 = -4;
    const cz = 1;
    p.disc('metal', 2.5, 0.5, 0, 6, z0 + 0.25, 28);
    p.rod('metal', [0, 6, z0 + 0.5], [0, 6, cz - 2.6], 0.3, 10);
    p.cyl(p.lens, 2.7, 2.7, 8, 0, 6.5, cz, 32);
    p.cyl('metal', 2.85, 2.85, 0.35, 0, 10.6, cz, 32);
    p.cyl('metal', 2.85, 2.85, 0.35, 0, 2.4, cz, 32);
  },
  lights: () => [{ type: 'point', position: [0, 6.5, 1], lumens: 450 }],
});

define({
  id: ID.vanity,
  name: 'Vanity Light Bar (3-light)',
  category: 'Lighting/Wall',
  kind: 'light',
  code: 'VB',
  description: '3-light vanity bar, 24"',
  mount: 'wall',
  center: 80,
  width: 24,
  depth: 7,
  height: 8,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 110,
  lumens: 1350,
  kelvin: 3000,
  slots: { metal: 'metal-chrome', ...GLOW },
  keywords: [...lightKw, 'vanity', 'bath', 'bar', 'mirror'],
  symbol: sym.vanity,
  model(p) {
    const z0 = -3.5;
    p.box('metal', 24, 1.4, 0.8, 0, 5.6, z0 + 0.4);
    for (const x of [-8, 0, 8]) {
      p.rod('metal', [x, 5.6, z0 + 0.8], [x, 5.6, 0.7], 0.25, 8);
      p.cyl('metal', 0.9, 1.2, 0.9, x, 5.6, 0.7, 16);
      p.sphere(p.lens, 2.45, x, 2.9, 0.7, 20, 14);
    }
  },
  lights: () => [{ type: 'point', position: [0, 2.6, 1.5], lumens: 1350 }],
});

function lanternHead(p: Parts, cz: number, y0: number, hw: number, h: number): void {
  p.box('metal', hw * 2 + 0.4, 0.5, hw * 2 + 0.4, 0, y0 + 0.25, cz);
  for (const sx of [-1, 1]) for (const sz of [-1, 1]) p.box('metal', 0.32, h, 0.32, sx * hw, y0 + 0.5 + h / 2, cz + sz * hw);
  const gy = y0 + 0.5 + h / 2;
  p.box('glass', hw * 2 - 0.3, h, 0.06, 0, gy, cz + hw - 0.05);
  p.box('glass', hw * 2 - 0.3, h, 0.06, 0, gy, cz - hw + 0.05);
  p.box('glass', 0.06, h, hw * 2 - 0.3, hw - 0.05, gy, cz);
  p.box('glass', 0.06, h, hw * 2 - 0.3, -hw + 0.05, gy, cz);
  const top = y0 + 0.5 + h;
  p.box('metal', hw * 2 + 0.6, 0.4, hw * 2 + 0.6, 0, top + 0.2, cz);
  p.cyl('metal', 0.4, (hw + 0.5) * Math.SQRT2, 2.4, 0, top + 1.6, cz, 4, [0, PI / 4, 0]);
  p.sphere('metal', 0.45, 0, top + 3.1, cz, 10, 8);
  p.cyl('sleeve', 0.4, 0.4, 2, 0, y0 + 1.5, cz, 10);
  p.sphere(p.bulb, 0.62, 0, y0 + 3.4, cz, 12, 10, 1.6);
}

define({
  id: ID.lantern,
  name: 'Exterior Lantern',
  category: 'Lighting/Wall',
  kind: 'light',
  code: 'EXT',
  description: 'Exterior wall lantern, clear glass',
  mount: 'wall',
  center: 66,
  width: 7,
  depth: 8,
  height: 15,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 80,
  lumens: 600,
  kelvin: 2700,
  slots: { metal: 'metal-black', glass: 'glass-clear', sleeve: 'trim-white', ...GLOW },
  keywords: [...lightKw, 'lantern', 'exterior', 'outdoor', 'porch', 'coach'],
  symbol: sym.lantern,
  model(p) {
    const z0 = -4;
    const cz = 1;
    p.box('metal', 4.2, 9.5, 0.6, 0, 7.2, z0 + 0.3);
    p.rod('metal', [0, 10, z0 + 0.6], [0, 10, cz - 2.6], 0.32, 8);
    lanternHead(p, cz, 1, 2.6, 8.4);
  },
  lights: () => [{ type: 'point', position: [0, 4.6, 1], lumens: 600 }],
});

/** Flood heads: pivot and aim (35 degrees down, splayed 26 degrees each way). */
const FLOOD = [-1, 1].map((s) => {
  const yaw = s * 0.45;
  const pitch = -0.6;
  const dir: V3 = [Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)];
  const pivot: V3 = [s * 1.2, 4.5, -3.5 + 1.6];
  return { dir, pivot };
});

define({
  id: ID.flood,
  name: 'Flood Light (2 heads)',
  category: 'Lighting/Wall',
  kind: 'light',
  code: 'FL',
  description: 'Exterior twin-head LED flood light',
  mount: 'wall',
  center: 108,
  width: 10,
  depth: 7,
  height: 7,
  box: 'ceiling',
  plate: false,
  load: true,
  cost: 60,
  lumens: 2000,
  kelvin: 4000,
  slots: { metal: 'metal-bronze', ...GLOW },
  keywords: [...lightKw, 'flood', 'security', 'exterior', 'outdoor', 'motion'],
  symbol: sym.flood,
  model(p) {
    const z0 = -3.5;
    p.disc('metal', 2.4, 0.6, 0, 4.5, z0 + 0.3, 24);
    p.box('metal', 3.4, 1.0, 1.2, 0, 4.5, z0 + 1.2);
    for (const { dir, pivot } of FLOOD) {
      const d = new THREE.Vector3(...dir);
      const q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 0, 1), d);
      const at = (k: number): THREE.Vector3 => new THREE.Vector3(...pivot).addScaledVector(d, k);
      p.geo('metal', new THREE.BoxGeometry(3.4, 2.8, 2.6), new THREE.Matrix4().compose(at(1.6), q, new THREE.Vector3(1, 1, 1)));
      p.geo(p.lens, new THREE.BoxGeometry(2.9, 2.3, 0.06), new THREE.Matrix4().compose(at(2.93), q, new THREE.Vector3(1, 1, 1)));
    }
  },
  lights: () =>
    FLOOD.map(({ dir, pivot }) => {
      const at: [number, number, number] = [pivot[0] + dir[0] * 3.2, pivot[1] + dir[1] * 3.2, pivot[2] + dir[2] * 3.2];
      return { type: 'spot' as const, position: at, target: [at[0] + dir[0] * 200, at[1] + dir[1] * 200, at[2] + dir[2] * 200], angle: 40, lumens: 1000 };
    }),
});

define({
  id: ID.underCabinet,
  name: 'Under-Cabinet LED Strip',
  category: 'Lighting/Wall',
  kind: 'light',
  code: 'UC',
  description: 'Under-cabinet LED light bar, 24"',
  mount: 'wall',
  center: 53.6,
  width: 24,
  depth: 12,
  height: 0.75,
  box: 'none',
  plate: false,
  load: true,
  cost: 40,
  lumens: 300,
  kelvin: 3000,
  slots: { metal: 'metal-brushed', ...GLOW },
  keywords: [...lightKw, 'under cabinet', 'strip', 'led', 'kitchen', 'counter', 'task'],
  symbol: sym.underCabinet,
  model(p) {
    p.box('metal', 24, 0.55, 1.6, 0, 0.45, 4.5);
    p.box(p.lens, 23, 0.05, 1.0, 0, 0.15, 4.5);
  },
  lights: () => [{ type: 'spot', position: [0, 0, 4.5], target: [0, -40, -2], angle: 75, lumens: 300 }],
});

// ---------------------------------------------------------------------------
// Exterior

define({
  id: ID.pathLight,
  name: 'Path Light',
  category: 'Lighting/Exterior',
  kind: 'light',
  code: 'PATH',
  description: 'Low-voltage LED path light',
  mount: 'floor',
  width: 6,
  depth: 6,
  height: 20,
  box: 'none',
  plate: false,
  load: true,
  cost: 35,
  lumens: 100,
  kelvin: 2700,
  slots: { metal: 'metal-black', ...GLOW },
  keywords: [...lightKw, 'path', 'landscape', 'garden', 'walkway', 'exterior', 'outdoor', 'bollard'],
  symbol: sym.path,
  model(p) {
    p.cyl('metal', 1.2, 1.4, 0.6, 0, 0.3, 0, 14);
    p.cyl('metal', 0.5, 0.5, 15, 0, 7.8, 0, 10);
    p.cyl(p.lens, 1.5, 1.5, 2.4, 0, 16.5, 0, 20);
    p.cyl('metal', 0.5, 3.0, 1.6, 0, 18.5, 0, 24);
    p.cyl('metal', 0.25, 0.5, 0.6, 0, 19.6, 0, 10);
  },
  lights: () => [{ type: 'point', position: [0, 16.3, 0], lumens: 100 }],
});

define({
  id: ID.postLantern,
  name: 'Post Lantern',
  category: 'Lighting/Exterior',
  kind: 'light',
  code: 'POST',
  description: 'Lamp post with lantern head, 7\'',
  mount: 'floor',
  width: 10,
  depth: 10,
  height: 84,
  box: 'none',
  plate: false,
  load: true,
  cost: 250,
  lumens: 800,
  kelvin: 2700,
  slots: { metal: 'metal-black', glass: 'glass-clear', sleeve: 'trim-white', ...GLOW },
  keywords: [...lightKw, 'post', 'lamp post', 'lantern', 'exterior', 'outdoor', 'driveway'],
  symbol: sym.post,
  model(p) {
    p.cyl('metal', 2.6, 3.4, 2.2, 0, 1.1, 0, 20);
    p.cyl('metal', 1.5, 1.5, 70, 0, 37.2, 0, 16);
    p.cyl('metal', 2.4, 1.5, 1.2, 0, 72.6, 0, 16);
    lanternHead(p, 0, 73.2, 3.3, 7);
  },
  lights: () => [{ type: 'point', position: [0, 77, 0], lumens: 800 }],
});

// ---------------------------------------------------------------------------
// Devices

define({
  id: ID.smoke,
  name: 'Smoke Detector',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'SMK',
  description: 'Hard-wired smoke alarm with battery backup',
  mount: 'ceiling',
  width: 5.5,
  depth: 5.5,
  height: 1.6,
  box: 'ceiling',
  plate: false,
  load: false,
  cost: 25,
  slots: { body: 'plastic-white', vent: 'plastic-black', led: 'paint-red' },
  keywords: ['smoke', 'detector', 'alarm', 'fire', 'safety'],
  symbol: sym.detector('SD'),
  model(p) {
    const cy = 1.6 - 0.5;
    p.lathe('body', [
      [0, 0],
      [1.8, 0.08],
      [2.55, 0.42],
      [2.75, cy],
    ], 36);
    p.torus('vent', 2.25, 0.05, 0, 0.27, 0, [PI / 2, 0, 0], 36);
    p.sphere('led', 0.13, 0.9, 0.1, 0.9, 8, 6);
  },
});

define({
  id: ID.co,
  name: 'CO Detector',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'CO',
  description: 'Hard-wired carbon monoxide alarm',
  mount: 'ceiling',
  width: 5,
  depth: 5,
  height: 1.6,
  box: 'ceiling',
  plate: false,
  load: false,
  cost: 35,
  slots: { body: 'plastic-white', vent: 'plastic-black', led: 'paint-green' },
  keywords: ['co', 'carbon monoxide', 'detector', 'alarm', 'safety'],
  symbol: sym.detector('CO'),
  model(p) {
    const cy = 1.6 - 0.5;
    p.box('body', 4.6, cy, 4.6, 0, cy / 2, 0);
    p.box('body', 4.2, 0.2, 4.2, 0, 0.0, 0);
    for (let i = -2; i <= 2; i++) p.box('vent', 2.6, 0.03, 0.14, 0, -0.1, i * 0.45 + 0.4);
    p.box('vent', 1.2, 0.03, 0.55, 0, -0.1, -1.4);
    p.sphere('led', 0.12, 1.4, -0.08, -1.4, 8, 6);
  },
});

define({
  id: ID.doorbell,
  name: 'Doorbell Button',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'DB',
  description: 'Lighted doorbell push button and chime',
  mount: 'wall',
  center: 48,
  width: 1.3,
  depth: 0.8,
  height: 3,
  box: 'none',
  plate: false,
  load: false,
  cost: 30,
  slots: { body: 'metal-bronze', button: 'metal-brass', ...GLOW },
  keywords: ['doorbell', 'bell', 'chime', 'button', 'entry'],
  symbol: sym.doorbell,
  model(p) {
    const z0 = -0.4;
    p.box('body', 1.3, 3, 0.45, 0, 1.5, z0 + 0.225);
    p.disc('lens', 0.5, 0.05, 0, 1.35, z0 + 0.47, 20);
    p.disc('button', 0.38, 0.3, 0, 1.35, z0 + 0.6, 20);
  },
});

define({
  id: ID.thermostat,
  name: 'Thermostat',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'T',
  description: 'Programmable smart thermostat',
  mount: 'wall',
  center: 60,
  width: 3.6,
  depth: 1.1,
  height: 3.6,
  box: 'wall',
  plate: false,
  load: false,
  cost: 120,
  slots: { body: 'plastic-white', metal: 'metal-brushed', display: 'plastic-black' },
  keywords: ['thermostat', 'hvac', 'heating', 'cooling', 'temperature', 'smart'],
  symbol: sym.thermostat,
  model(p) {
    const z0 = -0.55;
    p.disc('body', 2.0, 0.15, 0, 1.8, z0 + 0.075, 36);
    p.disc('metal', 1.75, 0.8, 0, 1.8, z0 + 0.55, 40);
    p.disc('display', 1.42, 0.06, 0, 1.8, z0 + 0.98, 40);
  },
});

define({
  id: ID.panel,
  name: 'Electrical Panel 200A',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'PNL',
  description: 'Main breaker load center, 200 A, 40 spaces',
  mount: 'wall',
  center: 57,
  width: 14.5,
  depth: 4,
  height: 30,
  box: 'none',
  plate: false,
  load: false,
  cost: 350,
  slots: { body: 'paint-gray', metal: 'metal-brushed', label: 'plastic-white' },
  keywords: ['panel', 'breaker', 'load center', 'service', '200a', 'main'],
  symbol: sym.panel,
  model(p) {
    const z0 = -2;
    p.box('body', 14.5, 30, 3.7, 0, 15, z0 + 1.85);
    p.box('body', 13.6, 28.6, 0.18, 0, 15, z0 + 3.79);
    p.box('metal', 0.5, 1.7, 0.3, 5.7, 15, z0 + 4.0);
    p.box('label', 3.2, 2.2, 0.03, -3.4, 25.5, z0 + 3.9);
  },
});

define({
  id: ID.meter,
  name: 'Electric Meter',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'M',
  description: 'Meter socket with utility meter (exterior)',
  mount: 'wall',
  center: 60,
  width: 9,
  depth: 7,
  height: 13,
  box: 'none',
  plate: false,
  load: false,
  cost: 120,
  slots: { body: 'metal-galvanized', metal: 'metal-galvanized', glass: 'glass-clear', dial: 'plastic-white' },
  keywords: ['meter', 'utility', 'service', 'exterior'],
  symbol: sym.meter,
  model(p) {
    const z0 = -3.5;
    p.box('body', 8.6, 12.6, 3.6, 0, 6.3, z0 + 1.8);
    p.disc('metal', 3.7, 0.6, 0, 7.4, z0 + 3.9, 32);
    p.disc('dial', 3.0, 0.1, 0, 7.4, z0 + 4.3, 32);
    p.cyl('glass', 3.25, 3.25, 2.8, 0, 7.4, z0 + 5.6, 32, [PI / 2, 0, 0]);
  },
});

define({
  id: ID.bathFan,
  name: 'Bath Exhaust Fan',
  category: 'Electrical/Devices',
  kind: 'fan',
  code: 'EF',
  description: 'Bath exhaust fan, 80 CFM',
  mount: 'ceiling',
  width: 11,
  depth: 11,
  height: 1,
  box: 'none',
  plate: false,
  load: true,
  cost: 90,
  slots: { body: 'plastic-white', vent: 'plastic-black' },
  keywords: ['exhaust', 'fan', 'bath', 'vent', 'ventilation'],
  symbol: sym.bathFan,
  model(p) {
    const cy = 1 - 0.5;
    p.box('body', 11, 0.4, 1.2, 0, cy - 0.2, 4.9);
    p.box('body', 11, 0.4, 1.2, 0, cy - 0.2, -4.9);
    p.box('body', 1.2, 0.4, 8.6, 4.9, cy - 0.2, 0);
    p.box('body', 1.2, 0.4, 8.6, -4.9, cy - 0.2, 0);
    p.box('vent', 8.6, 0.05, 8.6, 0, cy - 0.12, 0);
    for (let i = -3; i <= 3; i++) p.box('body', 8.6, 0.3, 0.55, 0, cy - 0.3, i * 1.2);
  },
});

define({
  id: ID.speaker,
  name: 'In-Ceiling Speaker',
  category: 'Electrical/Devices',
  kind: 'device',
  code: 'SPK',
  description: 'In-ceiling speaker, 8"',
  mount: 'ceiling',
  width: 8.5,
  depth: 8.5,
  height: 0.6,
  box: 'none',
  plate: false,
  load: false,
  cost: 80,
  slots: { trim: 'plastic-white', grille: 'paint-white' },
  keywords: ['speaker', 'audio', 'sound', 'music', 'low voltage'],
  symbol: sym.speaker,
  model(p) {
    const cy = 0.6 - 0.5;
    p.lathe('trim', [
      [3.3, cy - 0.12],
      [4.1, cy - 0.05],
      [4.25, cy],
    ], 40);
    p.cyl('grille', 3.35, 3.35, 0.05, 0, cy - 0.09, 0, 40);
  },
});

/** True for catalog ids in the electrical library. */
export function isElectricalItem(catalogId: string): boolean {
  return META.has(catalogId);
}

// ---------------------------------------------------------------------------
// Added Light (3D > Lighting > Add Lights): a light source with no fixture,
// on the Light Sources layer, its position shown in camera views [M p.1206].

define({
  id: ID.addedLight,
  name: 'Added Light',
  category: 'Lighting/Light Sources',
  kind: 'light',
  code: 'AL',
  description: 'Added light source (no fixture)',
  mount: 'floor',
  width: 6,
  depth: 6,
  height: 6,
  box: 'none',
  plate: false,
  load: false,
  cost: 0,
  lumens: 1100,
  kelvin: 3000,
  layer: 'light-sources',
  slots: {},
  keywords: ['added light', 'light source', 'point light', 'lighting'],
  props: {
    lightSources: [{ name: 'Light 1', type: 'point', lumens: 1100, kelvin: 3000, tilt: -90, direction: 0, cutoff: 90, dropoff: 0.65, fromBase: 3, x: 0, y: 0, on: true, shadows: false, showPosition: true }],
  },
  symbol: sym.addedLight,
  model: () => {
    // No fixture: only the light (and its position crosshair) shows in 3D.
  },
  lights: () => [{ type: 'point', position: [0, 3, 0], lumens: 1100 }],
});
