// Fixture definitions: a catalog item plus the extra facts this feature
// needs (its family for "Type" swapping, plan abbreviation, schedule and
// estimate data, chimney/ceiling behaviour, and what the tests check).

import type { App } from '../../core/app';
import type { PlacedObject } from '../../core/model';
import { materialDefs, registerCatalogItem, registerMaterial, type CatalogItem, type Field, type MaterialDef, type ModelKit } from '../../core/registry';
import type * as THREE from 'three';
import { instantiate, partsFor, type ModelData, type P2, type Parts } from './geom';
import { makePen, type Pen } from './symbols';

export const FIXTURES_LAYER = 'fixtures';
export const FIREPLACES_LAYER = 'fireplaces';

export type FixtureKind = 'Appliance' | 'Plumbing' | 'Fireplace';

export interface FixtureMeta {
  /** Items of one family can be swapped with the Type selector (e.g. every refrigerator). */
  family: string;
  /** Name of this item within its family, for the Type selector. */
  variant: string;
  kind: FixtureKind;
  /** Plan abbreviation (REF, DW, W, D...). */
  abbrev?: string;
  /** How far the model extends below the object's elevation (sink basins under the countertop). */
  recess?: number;
  /** A counter fixture: set into the countertop (rim 1/2" above the elevation) or standing on it. */
  counter?: 'in' | 'on';
  /** A slot whose parts must be in the front half of the model (checked by the tests). */
  frontSlot?: string;
  /** How far behind the front of the footprint that slot may be (items on a pad or deck). */
  frontInset?: number;
  /** The plan symbol may extend this far in front of the footprint (door swings). */
  swing?: number;
  /** Typical installed cost (estimating), dollars. */
  cost: number;
  /** Builds a chimney (masonry stack) or a stovepipe above the object. */
  chimney?: 'masonry' | 'pipe';
  /** The object's top follows the ceiling of its level (chimney range hoods, masonry fireplaces). */
  toCeiling?: boolean;
  /** Short spec for schedules, e.g. "Gas, 5 burners". */
  spec?: string;
}

export interface FixtureDef extends Omit<CatalogItem, 'symbol' | 'model' | 'props'> {
  fx: FixtureMeta;
  /** Plan symbol in local inches (see Pen). */
  draw(p: Pen, o: PlacedObject): void;
  /** 3D model in local inches into Parts. */
  build(m: Parts, o: PlacedObject): void;
  /** Item-specific property fields. */
  fields?(app: App, o: PlacedObject, edit: PropEditor): Field[];
  /**
   * Counter fixtures: the hole they need in the countertop, in local (x, z)
   * inches. Once the fixture is inserted into a cabinet the countertop is
   * cut (features/cabinets/runs.ts) and the depth mask is no longer built.
   */
  cutout?(o: PlacedObject): P2[];
}

/** Commits a change to one object's props (one undo step). */
export type PropEditor = (fn: (o: PlacedObject) => void) => void;

export const fixtureDefs = new Map<string, FixtureDef>();

/** The fixture definition behind a placed object, if it is one of ours. */
export function defOf(o: { catalogId: string }): FixtureDef | undefined {
  return fixtureDefs.get(o.catalogId);
}

/** Every fixture in a family, in registration order. */
export function familyOf(family: string): FixtureDef[] {
  return [...fixtureDefs.values()].filter((d) => d.fx.family === family);
}

// Item-specific fields are added by index.ts (which owns the property panel wiring).
let fieldsHook: ((def: FixtureDef, app: App, o: PlacedObject) => Field[]) | null = null;
export function setFieldsHook(fn: (def: FixtureDef, app: App, o: PlacedObject) => Field[]): void {
  fieldsHook = fn;
}

// Models depend only on the item, its size and options (never on where it
// is), so the geometry is cached: rebuilding the 3D view after an unrelated
// edit reuses it instead of regenerating every fixture.
const modelCache = new Map<string, ModelData>();
const MODEL_CACHE_SIZE = 240;

// Is the countertop under an inserted fixture really cut for it (index.ts asks the cabinets' runs)?
let cutCheck: ((o: PlacedObject) => boolean) | null = null;
export function setCutCheck(fn: ((o: PlacedObject) => boolean) | null): void {
  cutCheck = fn;
}

/** Inserted into a cabinet whose countertop is cut for it: the depth mask is not needed. */
function cutIn(def: FixtureDef, o: PlacedObject): boolean {
  if (!def.cutout || !o.host?.id || !cutCheck) return false;
  try {
    return cutCheck(o);
  } catch (err) {
    console.error('Countertop cut check failed', err);
    return false;
  }
}

function modelKey(def: FixtureDef, o: PlacedObject, cut: boolean): string {
  return `${def.id}|${o.width}|${o.depth}|${o.height}|${cut ? 'cut' : ''}|${JSON.stringify(o.props ?? {})}`;
}

/** Build the 3D model of a fixture with a ModelKit (used by the catalog builder and the tests). */
export function buildModel(def: FixtureDef, o: PlacedObject, kit: Pick<ModelKit, 'mat'>): THREE.Group {
  const cut = cutIn(def, o);
  const key = modelKey(def, o, cut);
  let data = modelCache.get(key);
  if (data) {
    // Refresh its place in the LRU order.
    modelCache.delete(key);
  } else {
    const parts = partsFor(o.id, kit);
    def.build(parts, o);
    data = parts.data();
    if (cut) {
      for (const p of data.parts) if (p.pass === 'mask') p.geometry.dispose();
      data = { ...data, parts: data.parts.filter((p) => p.pass !== 'mask') };
    }
  }
  modelCache.set(key, data);
  if (modelCache.size > MODEL_CACHE_SIZE) {
    const oldest = modelCache.keys().next().value;
    if (oldest !== undefined) {
      for (const p of modelCache.get(oldest)!.parts) p.geometry.dispose();
      modelCache.delete(oldest);
    }
  }
  return instantiate(data, kit, (slot) => `${o.id}:${slot}`);
}

export function defineFixture(def: FixtureDef): FixtureDef {
  fixtureDefs.set(def.id, def);
  const item: CatalogItem = {
    id: def.id,
    name: def.name,
    category: def.category,
    width: def.width,
    depth: def.depth,
    height: def.height,
    elevation: def.elevation,
    mount: def.mount,
    layer: def.layer ?? FIXTURES_LAYER,
    slots: def.slots,
    defaultProps: def.defaultProps,
    keywords: def.keywords,
    lights: def.lights,
    // Counter fixtures are inserted into the cabinet they are dropped on (Chief's Inserts into Countertop).
    special: def.fx.counter ? 'counter' : def.special,
    surface: def.surface,
    symbol: (d, o, local) => {
      // Chief: a click on a fixture inserted into a cabinet selects the cabinet;
      // Select Next Object (Tab) then selects the fixture.
      if (def.fx.counter && o.host?.id) d.with({ pick: 1 }, () => def.draw(makePen(d, o, local), o));
      else def.draw(makePen(d, o, local), o);
    },
    model: (o, kit) => buildModel(def, o, kit),
    props: (app, o) => (fieldsHook ? fieldsHook(def, app, o) : []),
  };
  registerCatalogItem(item);
  return def;
}

// ---------------------------------------------------------------------------
// Prop accessors

export function num(o: PlacedObject, key: string, fallback: number): number {
  const v = o.props?.[key];
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

export function bool(o: PlacedObject, key: string, fallback: boolean): boolean {
  const v = o.props?.[key];
  return typeof v === 'boolean' ? v : fallback;
}

export function str<T extends string>(o: PlacedObject, key: string, fallback: T, allowed?: readonly T[]): T {
  const v = o.props?.[key];
  if (typeof v !== 'string') return fallback;
  return allowed && !allowed.includes(v as T) ? fallback : (v as T);
}


// ---------------------------------------------------------------------------
// Materials: canonical ids get a simple fallback (the Materials feature
// replaces them with textured versions); fx-* ids are this feature's own.

const FALLBACKS: MaterialDef[] = [
  { id: 'porcelain-white', name: 'Porcelain White', category: 'Plastic & Ceramic', color: '#f6f5f1', roughness: 0.18 },
  { id: 'ceramic-white', name: 'Ceramic White', category: 'Plastic & Ceramic', color: '#f3f2ee', roughness: 0.3 },
  { id: 'plastic-white', name: 'White Plastic', category: 'Plastic & Ceramic', color: '#f0f0ec', roughness: 0.45 },
  { id: 'plastic-black', name: 'Black Plastic', category: 'Plastic & Ceramic', color: '#1e1e20', roughness: 0.45 },
  { id: 'rubber-black', name: 'Black Rubber', category: 'Plastic & Ceramic', color: '#1a1a1a', roughness: 0.92 },
  // Metals stay fairly light without an environment map (the Materials feature supplies richer ones).
  { id: 'metal-stainless', name: 'Stainless Steel', category: 'Metal', color: '#d2d5d7', roughness: 0.32, metalness: 0.5 },
  { id: 'metal-chrome', name: 'Polished Chrome', category: 'Metal', color: '#eef1f3', roughness: 0.14, metalness: 0.4 },
  { id: 'metal-black', name: 'Matte Black Metal', category: 'Metal', color: '#2a2b2e', roughness: 0.5, metalness: 0.45 },
  { id: 'metal-iron', name: 'Cast Iron', category: 'Metal', color: '#3b3b3c', roughness: 0.7, metalness: 0.4 },
  { id: 'metal-brass', name: 'Brass', category: 'Metal', color: '#c8a65a', roughness: 0.3, metalness: 0.7 },
  { id: 'glass-tinted', name: 'Tinted Glass', category: 'Glass', color: '#2a3036', roughness: 0.05, metalness: 0.2, opacity: 0.6, doubleSided: true },
  { id: 'glass-frosted', name: 'Frosted Glass', category: 'Glass', color: '#e6edf0', roughness: 0.45, opacity: 0.7, doubleSided: true },
  { id: 'mirror', name: 'Mirror', category: 'Glass', color: '#dfe6ea', roughness: 0.03, metalness: 0.95 },
  { id: 'light-diffuser', name: 'Light Diffuser', category: 'Light', color: '#fffaf0', roughness: 0.6, emissive: '#fff1d6', emissiveIntensity: 0.9 },
  { id: 'light-bulb', name: 'Light Bulb', category: 'Light', color: '#fff6e0', roughness: 0.3, emissive: '#ffe7b0', emissiveIntensity: 1.5 },
  { id: 'brick-red', name: 'Red Brick', category: 'Masonry', color: '#93594a', roughness: 0.92 },
  { id: 'brick-white', name: 'White Brick', category: 'Masonry', color: '#e6e1d8', roughness: 0.9 },
  { id: 'stone-ledgestone', name: 'Ledgestone', category: 'Stone', color: '#a69d8d', roughness: 0.95 },
  { id: 'stone-fieldstone', name: 'Fieldstone', category: 'Stone', color: '#9c958a', roughness: 0.95 },
  { id: 'stone-slate', name: 'Slate', category: 'Stone', color: '#53575b', roughness: 0.8 },
  { id: 'stone-marble-white', name: 'White Marble', category: 'Stone', color: '#eeece7', roughness: 0.22 },
  { id: 'stone-granite-black', name: 'Black Granite', category: 'Stone', color: '#2b2b2c', roughness: 0.3 },
  { id: 'tile-white-12', name: 'White Tile 12"', category: 'Tile', color: '#eeece6', roughness: 0.35 },
  { id: 'tile-subway-white', name: 'White Subway Tile', category: 'Tile', color: '#f3f2ee', roughness: 0.3 },
  { id: 'tile-slate', name: 'Slate Tile', category: 'Tile', color: '#5a5e61', roughness: 0.7 },
  { id: 'wood-oak', name: 'Oak', category: 'Wood', color: '#a97d50', roughness: 0.65 },
  { id: 'wood-walnut', name: 'Walnut', category: 'Wood', color: '#5f4231', roughness: 0.6 },
  { id: 'paint-black', name: 'Black Paint', category: 'Paint', color: '#242424', roughness: 0.8 },
  { id: 'cabinet-white', name: 'White Cabinet', category: 'Cabinets', color: '#f2f0ea', roughness: 0.5 },
  { id: 'counter-quartz-white', name: 'White Quartz', category: 'Countertops', color: '#f1efea', roughness: 0.28 },
  { id: 'metal-galvanized', name: 'Galvanized Steel', category: 'Metal', color: '#a9aeb1', roughness: 0.5, metalness: 0.55 },
  { id: 'tile-terracotta', name: 'Terracotta Tile', category: 'Tile', color: '#b0603e', roughness: 0.85 },
  { id: 'concrete', name: 'Concrete', category: 'Masonry', color: '#b9b5ad', roughness: 0.95 },
];

const OWN: MaterialDef[] = [
  // Flames are glowing cards (Parts.card): the texture is the tongues' shape and colour, drawn additively.
  { id: 'fx-flame', name: 'Fire (Flame)', category: 'Fireplaces', color: '#ffb46a', roughness: 1, emissive: '#ff9a48', emissiveIntensity: 1.5, opacity: 0.99, doubleSided: true, texture: 'fx-flame', tile: [1, 1] },
  { id: 'fx-fireplace-glass', name: 'Fireplace Glass', category: 'Fireplaces', color: '#1d2226', roughness: 0.05, metalness: 0.2, opacity: 0.22, doubleSided: true },
  { id: 'fx-flame-core', name: 'Fire (Core)', category: 'Fireplaces', color: '#ffe6a8', roughness: 1, emissive: '#ffd27a', emissiveIntensity: 1.6, opacity: 0.99, doubleSided: true, texture: 'fx-flame', textureParams: { core: true }, tile: [1, 1] },
  { id: 'fx-embers', name: 'Glowing Embers', category: 'Fireplaces', color: '#3b1b0e', roughness: 1, emissive: '#d9480f', emissiveIntensity: 1.3 },
  { id: 'fx-logs', name: 'Charred Logs', category: 'Fireplaces', color: '#4d3a2c', roughness: 0.95 },
  { id: 'fx-firebrick', name: 'Firebrick', category: 'Fireplaces', color: '#7d4f37', roughness: 0.95 },
  { id: 'fx-glass-ceramic', name: 'Glass-Ceramic Cooktop', category: 'Appliances', color: '#141517', roughness: 0.18, metalness: 0.2 },
  { id: 'fx-cooktop-marking', name: 'Cooktop Markings', category: 'Appliances', color: '#9b9fa4', roughness: 0.6 },
  { id: 'fx-display', name: 'Appliance Display', category: 'Appliances', color: '#0d1b24', roughness: 0.3, emissive: '#5ec8f2', emissiveIntensity: 0.9 },
  { id: 'fx-bottle', name: 'Bottle Glass', category: 'Appliances', color: '#24402b', roughness: 0.15, metalness: 0.1 },
  { id: 'fx-fridge-light', name: 'Refrigerator Light', category: 'Appliances', color: '#f2f7fb', roughness: 0.5, emissive: '#e8f2ff', emissiveIntensity: 1.4 },
];

/** Register fallbacks for canonical ids nobody has defined yet, and this feature's own materials. */
export function registerFixtureMaterials(): void {
  for (const m of FALLBACKS) if (!materialDefs.get(m.id)) registerMaterial(m);
  for (const m of OWN) registerMaterial(m);
}
