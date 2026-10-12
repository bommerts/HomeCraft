// Plants and trees library (Terrain > Plant, [M p.1358–1366]): deciduous
// and evergreen trees, palms, shrubs, perennials, grasses and groundcovers
// (Library > Plants) as 3D plants or plant images (a camera-facing picture),
// landscape plan symbols, growth over time (0–20 years) and seasons, plant
// information, the Plant Chooser, Grow Plants and Hardiness Zones dialogs,
// plant labels, a plant schedule and landscaping estimates.

import * as THREE from 'three';
import './plants.css';
import type { App } from '../../core/app';
import { getApp } from '../../core/app';
import { itemThumbnail, startPlacing } from '../../core/catalog';
import type { PlacedObject, PlanData } from '../../core/model';
import {
  catalog,
  registerCatalogItem,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerEstimator,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerNormalizer,
  registerProps,
  registerSchedule,
  type EstimateLine,
  type Field,
  type MaterialDef,
  type PropSection,
} from '../../core/registry';
import { formatLength, isMetric } from '../../core/units';
import { siteHeightAt } from '../site/field';
import { siteLevelId } from '../site/model';
import { clampAge, DEFAULT_AGE, MAX_AGE, plantSize } from './growth';
import { generatePlant, hashString, type PlantGeometry, type PlantOptions } from './model3d';
import { plantImageMesh, plantPicture } from './plant-image';
import {
  BLOOM_TIMES,
  bloomTimes,
  catalogIdOf,
  fallMaterial,
  FLOWER_COLORS,
  flowerColors,
  HARDINESS_ZONES,
  LEAF_COLORS,
  leafColor,
  SPECIES,
  speciesOfCatalog,
  SUN_LABEL,
  TRAITS,
  traitsOf,
  TYPE_LABEL,
  WATER_LABEL,
  type PlantType,
  type Species,
} from './species';
import { drawPlantSymbol, SYMBOL_KINDS } from './symbols';

export type Season = 'growing' | 'spring' | 'summer' | 'fall' | 'winter';
export type PlantRender = '3d' | 'image';

declare module '../../core/model' {
  interface PlanData {
    /** Age in years shown for plants (Terrain > Plant > Grow All Plants); new plants start at it. */
    plantGrowthYears?: number;
    /** Season the plants are shown in (default: the growing season, with every plant's flowers). */
    plantSeason?: Season;
    /** The site's USDA hardiness zone (Show Hardiness Zones); the Plant Chooser starts from it. */
    plantZone?: number;
    /** How new plants are placed: 3D plants or plant images (Default Settings > Terrain > Plants). */
    plantRender?: PlantRender;
  }
}

registerLayer({ id: 'plants', name: 'Plants', group: 'Site', order: 4, has3d: true });
registerLayer({ id: 'plant-labels', name: 'Plants, Labels', group: 'Site', order: 5 });

// ---------------------------------------------------------------------------
// Materials (fallbacks; the Materials feature supplies textured versions of the canonical ids)

const plantMaterials: MaterialDef[] = [
  { id: 'foliage-green', name: 'Foliage, Green', category: 'Nature', color: '#4d7a33', roughness: 0.9 },
  { id: 'foliage-dark', name: 'Foliage, Dark Green', category: 'Nature', color: '#2f5630', roughness: 0.9 },
  { id: 'foliage-autumn', name: 'Foliage, Autumn', category: 'Nature', color: '#b4562a', roughness: 0.9 },
  { id: 'foliage-flowering', name: 'Foliage, Flowering', category: 'Nature', color: '#d792b2', roughness: 0.9 },
  { id: 'bark-brown', name: 'Bark, Brown', category: 'Nature', color: '#5a4434', roughness: 0.95 },
  { id: 'bark-gray', name: 'Bark, Gray', category: 'Nature', color: '#77736b', roughness: 0.95 },
  // Plant-specific colours (not in the canonical list).
  { id: 'foliage-light', name: 'Foliage, Light Green', category: 'Nature', color: '#76a043', roughness: 0.9 },
  { id: 'foliage-blue', name: 'Foliage, Blue-Green', category: 'Nature', color: '#5f8580', roughness: 0.85 },
  { id: 'foliage-red', name: 'Foliage, Red', category: 'Nature', color: '#8f2a25', roughness: 0.9 },
  { id: 'foliage-yellow', name: 'Foliage, Fall Yellow', category: 'Nature', color: '#d6a52c', roughness: 0.9 },
  { id: 'foliage-orange', name: 'Foliage, Fall Orange', category: 'Nature', color: '#d2702a', roughness: 0.9 },
  { id: 'foliage-scarlet', name: 'Foliage, Fall Scarlet', category: 'Nature', color: '#b0281f', roughness: 0.9 },
  { id: 'foliage-bronze', name: 'Foliage, Fall Bronze', category: 'Nature', color: '#8a5a2e', roughness: 0.9 },
  { id: 'foliage-dormant', name: 'Foliage, Dormant', category: 'Nature', color: '#b9a37a', roughness: 0.95 },
  { id: 'bark-white', name: 'Bark, Birch White', category: 'Nature', color: '#e3ded4', roughness: 0.9 },
  { id: 'flower-white', name: 'Flowers, White', category: 'Nature/Flowers', color: '#f3f0e8', roughness: 0.85 },
  { id: 'flower-pink', name: 'Flowers, Pink', category: 'Nature/Flowers', color: '#e595b6', roughness: 0.85 },
  { id: 'flower-red', name: 'Flowers, Red', category: 'Nature/Flowers', color: '#c3233a', roughness: 0.85 },
  { id: 'flower-purple', name: 'Flowers, Purple', category: 'Nature/Flowers', color: '#8a62b8', roughness: 0.85 },
  { id: 'flower-blue', name: 'Flowers, Blue', category: 'Nature/Flowers', color: '#6a8ed6', roughness: 0.85 },
  { id: 'flower-yellow', name: 'Flowers, Yellow', category: 'Nature/Flowers', color: '#f0bd2a', roughness: 0.85 },
  { id: 'flower-orange', name: 'Flowers, Orange', category: 'Nature/Flowers', color: '#ea8a2a', roughness: 0.85 },
  { id: 'grass-plume', name: 'Grass Plumes', category: 'Nature/Flowers', color: '#d4bd8a', roughness: 0.95 },
];
for (const m of plantMaterials) registerMaterial(m);

// ---------------------------------------------------------------------------
// Helpers

function defaultAge(d: PlanData): number {
  return d.plantGrowthYears === undefined ? DEFAULT_AGE : clampAge(d.plantGrowthYears);
}

function ageOf(o: PlacedObject): number | undefined {
  const a = o.props?.age;
  return typeof a === 'number' ? a : undefined;
}

function seasonOf(): Season {
  try {
    return getApp().store.data.plantSeason ?? 'growing';
  } catch {
    return 'growing';
  }
}

const isTree = (sp: Species): boolean => sp.type === 'deciduous-tree' || sp.type === 'evergreen-tree' || sp.type === 'palm';

/** How the season changes a plant: bare branches, fall or dormant foliage, flowers only in bloom. */
export function seasonLook(sp: Species, season: Season): { bare: boolean; fall: boolean; flowers: boolean } {
  if (season === 'growing') return { bare: false, fall: false, flowers: true };
  const deciduous = !sp.evergreen;
  const woody = sp.type === 'deciduous-tree' || sp.type === 'shrub';
  const blooms = bloomTimes(sp).map((b) => b.toLowerCase());
  const flowers = blooms.includes(season);
  if (season === 'fall') return { bare: false, fall: deciduous, flowers };
  if (season === 'winter') return { bare: deciduous && woody, fall: deciduous && !woody, flowers };
  return { bare: false, fall: false, flowers };
}

/** Canopy size of a placed plant (the species size at the default age before it is placed). */
function plantDims(o: PlacedObject, sp: Species): { w: number; d: number; h: number } {
  if (ageOf(o) === undefined) {
    let age = DEFAULT_AGE;
    try {
      age = defaultAge(getApp().store.data);
    } catch {
      // Not started (thumbnails at load).
    }
    const s = plantSize(sp, age);
    return { w: s.spread, d: s.spread, h: s.height };
  }
  return { w: o.width, d: o.depth, h: o.height };
}

/** Set plants to an age, keeping any manual resizing as a proportion. Call inside a commit. */
function applyAge(o: PlacedObject, sp: Species, age: number): void {
  const old = plantSize(sp, ageOf(o) ?? age);
  const sw = ageOf(o) === undefined ? 1 : o.width / Math.max(old.spread, 1e-6);
  const sd = ageOf(o) === undefined ? 1 : o.depth / Math.max(old.spread, 1e-6);
  const sh = ageOf(o) === undefined ? 1 : o.height / Math.max(old.height, 1e-6);
  const clamp = (k: number): number => (Number.isFinite(k) ? Math.max(0.2, Math.min(5, k)) : 1);
  const s = plantSize(sp, age);
  o.props = { ...(o.props ?? {}), age };
  o.width = Math.max(1, Math.round(s.spread * clamp(sw)));
  o.depth = Math.max(1, Math.round(s.spread * clamp(sd)));
  o.height = Math.max(1, Math.round(s.height * clamp(sh)));
}

export function setPlantAge(app: App, ids: string[], age: number): void {
  const a = clampAge(age);
  app.store.commit((d) => {
    for (const o of d.objects) {
      if (!ids.includes(o.id)) continue;
      const sp = speciesOfCatalog(o.catalogId);
      if (sp) applyAge(o, sp, a);
    }
  });
}

/** How the Plant Chooser / Create Plant Image wants the next plants placed (session). */
let placeAs: PlantRender | null = null;

// New plants start at the plan's growth age with their species size, as 3D plants or plant images.
registerNormalizer((d) => {
  for (const o of d.objects) {
    const sp = speciesOfCatalog(o.catalogId);
    if (!sp) continue;
    if (ageOf(o) === undefined) {
      applyAge(o, sp, defaultAge(d));
      o.elevation = 0;
      const render = placeAs ?? d.plantRender ?? '3d';
      if (render === 'image') o.props = { ...o.props, render: 'image' };
    } else if (o.props!.age !== clampAge(o.props!.age)) o.props = { ...o.props, age: clampAge(o.props!.age) };
  }
});

/** A plant height or spread for display: whole feet, or metres to 0.1 m. */
export function fmtSize(inches: number): string {
  if (isMetric()) return `${(Math.round(inches * 0.0254 * 10) / 10).toFixed(1)} m`;
  return formatLength(Math.round(inches / 6) * 6, 'ft-in').replace(/ 0"$/, '');
}

function sizeText(h: number, w: number): string {
  return `${fmtSize(h)} tall × ${fmtSize(w)} wide`;
}

function sunText(sp: Species): string {
  return sp.sun.map((s) => SUN_LABEL[s]).join(', ');
}

const prop = <T>(o: PlacedObject, k: string, fallback: T): T => (o.props?.[k] === undefined ? fallback : (o.props[k] as T));

// ---------------------------------------------------------------------------
// 3D (cached per plant, size and season; geometry is rebuilt only when one changes)

const modelCache = new Map<string, PlantGeometry>();

function plantGeometry(o: PlacedObject, sp: Species, opts: PlantOptions): PlantGeometry {
  const key = `${o.id}|${sp.id}|${Math.round(o.width)}|${Math.round(o.depth)}|${Math.round(o.height)}|${opts.bare ? 1 : 0}|${opts.noFlowers ? 1 : 0}`;
  let g = modelCache.get(key);
  if (!g) {
    g = generatePlant(sp, o.width, o.depth, o.height, hashString(o.id), opts);
    modelCache.set(key, g);
    if (modelCache.size > 500) modelCache.delete(modelCache.keys().next().value!);
  }
  return g;
}

/** Stand on the terrain (or finished grade) when on the site level. */
function standOnTerrain(group: THREE.Object3D, o: PlacedObject): void {
  try {
    const store = getApp().store;
    if (o.props?.followTerrain !== false && o.levelId === siteLevelId(store.data)) group.position.y = siteHeightAt(store, { x: o.x, y: o.y }) - store.elevation(o.levelId);
  } catch {
    // Not started.
  }
}

// ---------------------------------------------------------------------------
// Catalog

for (const sp of SPECIES) {
  const start = plantSize(sp, DEFAULT_AGE);
  const deciduous = !sp.evergreen;
  registerCatalogItem({
    id: catalogIdOf(sp),
    name: sp.name,
    category: sp.category,
    // The real canopy size at the default age (library tooltips and previews show it).
    width: Math.round(start.spread),
    depth: Math.round(start.spread),
    height: Math.round(start.height),
    mount: 'floor',
    // Trees stand free; small shrubs still back onto a wall like foundation plantings.
    snapToWalls: !isTree(sp) && start.spread <= 60,
    layer: 'plants',
    slots: { trunk: sp.bark ?? 'bark-brown', foliage: sp.foliage, flowers: sp.flower ?? 'foliage-flowering', ...(deciduous ? { fall: fallMaterial(sp) } : {}) },
    keywords: [sp.botanical, TYPE_LABEL[sp.type], sp.evergreen ? 'evergreen' : 'deciduous', 'plant', 'landscape', ...(sp.bloom ? ['flowering', sp.bloom.color] : []), ...traitsOf(sp)],
    symbol(d, o, local) {
      const { w, d: dd } = plantDims(o, sp);
      const fill = prop<string>(o, 'fill', 'default');
      drawPlantSymbol(d, sp, w / 2, dd / 2, local, o.id === 'thumb' || o.id === 'preview' ? sp.id : o.id, {
        kind: prop<string>(o, 'symbol', 'auto') === 'auto' ? undefined : prop<string>(o, 'symbol', 'auto'),
        fill: fill === 'default' ? undefined : fill === 'none' ? null : fill,
      });
    },
    model(o, kit) {
      const look = seasonLook(sp, seasonOf());
      const opts: PlantOptions = { bare: look.bare, noFlowers: !look.flowers };
      const group = new THREE.Group();
      const foliageSlot = look.fall && deciduous ? 'fall' : 'foliage';
      if (prop<string>(o, 'render', '3d') === 'image') {
        const variant = hashString(o.id) % 3;
        const fallId = deciduous ? fallMaterial(sp) : sp.foliage;
        const pic = plantPicture(sp, o.height / Math.max(1, Math.max(o.width, o.depth)), variant, { trunk: sp.bark ?? 'bark-brown', foliage: look.fall ? fallId : sp.foliage, flowers: sp.flower ?? 'foliage-flowering' }, opts);
        if (pic) {
          // The picture keeps its own UVs (not world-space ones) and is not a paintable surface.
          const mesh = plantImageMesh(pic, Math.max(o.width, o.depth), o.height, prop<boolean>(o, 'facesCamera', true), prop<boolean>(o, 'reverse', false));
          mesh.userData.keepUVs = true;
          group.add(mesh);
          standOnTerrain(group, o);
          return group;
        }
      }
      const g = plantGeometry(o, sp, opts);
      const parts: ['trunk' | 'foliage' | 'flowers', PlantGeometry['trunk']][] = [
        ['trunk', g.trunk],
        ['foliage', g.foliage],
        ['flowers', g.flowers],
      ];
      for (const [slot, arr] of parts) {
        if (!arr) continue;
        const geo = new THREE.BufferGeometry();
        geo.setAttribute('position', new THREE.BufferAttribute(arr.position, 3));
        geo.setAttribute('normal', new THREE.BufferAttribute(arr.normal, 3));
        const s = slot === 'foliage' ? foliageSlot : slot;
        const mesh = new THREE.Mesh(geo, kit.mat(s));
        mesh.userData.surface = `${o.id}:${s}`;
        group.add(mesh);
      }
      standOnTerrain(group, o);
      return group;
    },
    props: (app, o) => plantFields(app, o, sp),
  });
}

function editPlant(app: App, id: string, fn: (o: PlacedObject) => void): void {
  app.store.commit((d) => {
    const x = d.objects.find((q) => q.id === id);
    if (x) fn(x);
  });
}

const setProp = (app: App, id: string, k: string, v: unknown): void =>
  editPlant(app, id, (x) => {
    const p = { ...(x.props ?? {}) };
    if (v === undefined) delete p[k];
    else p[k] = v;
    x.props = p;
  });

function plantFields(app: App, o: PlacedObject, sp: Species): Field[] {
  const age = ageOf(o) ?? defaultAge(app.store.data);
  return [
    { kind: 'number', label: 'Age', value: age, min: 0, max: MAX_AGE, step: 1, unit: 'years', set: (v) => setPlantAge(app, [o.id], v) },
    { kind: 'info', label: 'Size now', value: sizeText(o.height, Math.max(o.width, o.depth)) },
    { kind: 'info', label: 'Mature size', value: `${sizeText(sp.height, sp.spread)} in ${sp.years} yrs` },
    { kind: 'checkbox', label: 'Sits on the terrain', value: o.props?.followTerrain !== false, set: (v) => setProp(app, o.id, 'followTerrain', v ? undefined : false) },
  ];
}

// Plant Specification panels [M p.1362–1366].
registerProps({
  id: 'plant-info',
  type: 'object',
  order: 5,
  sections(app, ref) {
    const o = app.store.object(ref.id);
    const sp = o ? speciesOfCatalog(o.catalogId) : undefined;
    if (!o || !sp) return null;
    const out: PropSection[] = [];
    out.push({
      title: 'Image',
      order: 4,
      panel: 'Image',
      fields: [
        {
          kind: 'select',
          label: 'Object type',
          value: prop<string>(o, 'render', '3d'),
          options: [
            { value: '3d', label: '3D plant' },
            { value: 'image', label: 'Plant image' },
          ],
          set: (v) => setProp(app, o.id, 'render', v === 'image' ? 'image' : undefined),
        },
        { kind: 'checkbox', label: 'Image always faces camera', value: prop<boolean>(o, 'facesCamera', true), set: (v) => setProp(app, o.id, 'facesCamera', v ? undefined : false) },
        { kind: 'checkbox', label: 'Reverse image', value: prop<boolean>(o, 'reverse', false), set: (v) => setProp(app, o.id, 'reverse', v || undefined) },
        { kind: 'select', label: '2D Plant Symbol', value: prop<string>(o, 'symbol', 'auto'), options: SYMBOL_KINDS, set: (v) => setProp(app, o.id, 'symbol', v === 'auto' ? undefined : v) },
      ],
    });
    out.push({ title: 'Plant Information', order: 5, panel: 'Plant Information', fields: infoFields(sp) });
    out.push({
      title: 'Plant Description',
      order: 6,
      panel: 'Plant Description',
      fields: [
        { kind: 'custom', render: (el) => el.append(Object.assign(document.createElement('p'), { className: 'plant-desc', textContent: sp.description })) },
        { kind: 'info', label: 'Lighting comments', value: lightingComment(sp) },
        { kind: 'info', label: 'Hardiness zone comments', value: zoneComment(sp) },
      ],
    });
    const fill = prop<string>(o, 'fill', 'default');
    const fillFields: Field[] = [
      {
        kind: 'select',
        label: 'Fill',
        value: fill === 'default' || fill === 'none' ? fill : 'color',
        options: [
          { value: 'default', label: 'Plant symbol fill' },
          { value: 'none', label: 'None (transparent)' },
          { value: 'color', label: 'Color' },
        ],
        set: (v) => setProp(app, o.id, 'fill', v === 'default' ? undefined : v === 'none' ? 'none' : '#7aa35c'),
      },
    ];
    if (fill !== 'default' && fill !== 'none') fillFields.push({ kind: 'color', label: 'Fill color', value: fill, set: (v) => setProp(app, o.id, 'fill', v) });
    out.push({ title: 'Fill Style', order: 30, panel: 'Fill Style', fields: fillFields });
    out.push({
      title: 'Label',
      order: 31,
      panel: 'Label',
      fields: [
        { kind: 'checkbox', label: 'Show label ("Plants, Labels" layer)', value: prop<boolean>(o, 'label', false), set: (v) => setProp(app, o.id, 'label', v || undefined) },
        { kind: 'text', label: 'Label text', value: prop<string>(o, 'labelText', ''), set: (v) => setProp(app, o.id, 'labelText', v.trim() || undefined) },
      ],
    });
    out.push({
      title: 'Components',
      order: 32,
      panel: 'Components',
      fields: [
        { kind: 'checkbox', label: 'Include in the Materials List', value: prop<boolean>(o, 'inList', true), set: (v) => setProp(app, o.id, 'inList', v ? undefined : false) },
        { kind: 'number', label: 'Price each', value: prop<number>(o, 'price', PLANT_COST[sp.type]), min: 0, max: 100000, step: 1, unit: '$', set: (v) => setProp(app, o.id, 'price', v) },
      ],
    });
    out.push({
      title: 'Object Information',
      order: 33,
      panel: 'Object Information',
      fields: [
        { kind: 'text', label: 'Supplier', value: prop<string>(o, 'supplier', ''), set: (v) => setProp(app, o.id, 'supplier', v.trim() || undefined) },
        { kind: 'text', label: 'Code', value: prop<string>(o, 'code', ''), set: (v) => setProp(app, o.id, 'code', v.trim() || undefined) },
        { kind: 'text', label: 'Comments', value: prop<string>(o, 'comments', ''), multiline: true, set: (v) => setProp(app, o.id, 'comments', v.trim() || undefined) },
      ],
    });
    out.push({
      title: 'Schedule',
      order: 34,
      panel: 'Schedule',
      fields: [{ kind: 'checkbox', label: 'Include in the Plant Schedule', value: prop<boolean>(o, 'schedule', true), set: (v) => setProp(app, o.id, 'schedule', v ? undefined : false) }],
    });
    return out;
  },
});

function lightingComment(sp: Species): string {
  if (sp.sun.length === 1) return sp.sun[0] === 'full' ? 'Needs full sun: 6 or more hours of direct sun a day.' : sp.sun[0] === 'part' ? 'Best in part shade: morning sun, afternoon shade.' : 'Grows in full shade.';
  return `Tolerates ${sp.sun.map((s) => SUN_LABEL[s].toLowerCase()).join(' to ')}.`;
}

function zoneComment(sp: Species): string {
  const lo = HARDINESS_ZONES.find((z) => z.zone === sp.zones[0]);
  return lo ? `Hardy in USDA zones ${sp.zones[0]}–${sp.zones[1]} (winter lows to ${isMetric() ? `${Math.round(((lo.minF - 32) * 5) / 9)} °C` : `${lo.minF} °F`}).` : `USDA zones ${sp.zones[0]}–${sp.zones[1]}.`;
}

function infoFields(sp: Species): Field[] {
  const fields: Field[] = [
    { kind: 'info', label: 'Common name', value: sp.name },
    { kind: 'info', label: 'Scientific name', value: sp.botanical },
    { kind: 'info', label: 'Type', value: `${TYPE_LABEL[sp.type]}${sp.evergreen ? ', evergreen' : ''}` },
    { kind: 'info', label: 'Hardiness zones', value: `${sp.zones[0]}–${sp.zones[1]}` },
    { kind: 'info', label: 'Sun', value: sunText(sp) },
    { kind: 'info', label: 'Water', value: WATER_LABEL[sp.water] },
    { kind: 'info', label: 'Height at maturity', value: fmtSize(sp.height) },
    { kind: 'info', label: 'Spread at maturity', value: fmtSize(sp.spread) },
    { kind: 'info', label: 'Age at maturity', value: `${sp.years} years` },
    { kind: 'info', label: 'Growth rate', value: sp.growth[0].toUpperCase() + sp.growth.slice(1) },
    { kind: 'info', label: 'Leaf color', value: leafColor(sp) },
  ];
  if (sp.bloom) fields.push({ kind: 'info', label: 'Bloom', value: `${sp.bloom.season}, ${sp.bloom.color.toLowerCase()}` });
  if (sp.fall) fields.push({ kind: 'info', label: 'Fall color', value: sp.fall });
  const traits = traitsOf(sp);
  if (traits.length) fields.push({ kind: 'info', label: 'Characteristics', value: traits.map((t) => t[0].toUpperCase() + t.slice(1)).join(', ') });
  return fields;
}

// ---------------------------------------------------------------------------
// Plant labels (the "Plants, Labels" layer)

registerDrawer({
  id: 'plant-labels',
  order: 72,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const pxs = 1 / Math.max(opts.zoom, 0.02);
    for (const o of app.store.data.objects) {
      if (o.levelId !== level.id || o.props?.label !== true) continue;
      const sp = speciesOfCatalog(o.catalogId);
      if (!sp) continue;
      const text = (o.props.labelText as string | undefined) || sp.name;
      d.with({ layer: 'plant-labels', ref: { type: 'object', id: o.id }, pick: 0 }, () => {
        d.text({ x: o.x, y: o.y + Math.max(o.width, o.depth) / 2 + 9 * pxs }, text, { size: Math.max(6, 9 * pxs), color: '#2f5a28', baseline: 'top', bg: 'rgba(247,246,242,0.85)' });
      });
    }
  },
});

// ---------------------------------------------------------------------------
// Grow Plants [M p.1358]

const SEASON_LABEL: Record<Season, string> = { growing: 'Growing season (all in leaf and flower)', spring: 'Spring', summer: 'Summer', fall: 'Fall', winter: 'Winter' };

async function growPlantsDialog(app: App): Promise<void> {
  let years = defaultAge(app.store.data);
  let season: Season = app.store.data.plantSeason ?? 'growing';
  const plants = app.store.data.objects.filter((o) => speciesOfCatalog(o.catalogId));
  const r = await app.ui.dialog({
    title: 'Grow Plants',
    width: '480px',
    body(host) {
      host.classList.add('plant-growth');
      host.append(Object.assign(document.createElement('p'), { className: 'muted', textContent: 'Show every plant in the plan this many years after planting. 0 is nursery size at planting; plants reach their mature size over their species’ years to maturity.' }));
      const row = document.createElement('div');
      row.className = 'plant-growth-row';
      const slider = document.createElement('input');
      slider.type = 'range';
      slider.min = '0';
      slider.max = String(MAX_AGE);
      slider.step = '1';
      slider.value = String(years);
      slider.setAttribute('aria-label', 'Years after planting');
      const label = document.createElement('strong');
      const examples = document.createElement('div');
      examples.className = 'plant-growth-examples';
      const show = (): void => {
        label.textContent = `${years} year${years === 1 ? '' : 's'}`;
        const seen = new Set<string>();
        const sample: Species[] = [];
        for (const o of plants) {
          const sp = speciesOfCatalog(o.catalogId)!;
          if (!seen.has(sp.id)) {
            seen.add(sp.id);
            sample.push(sp);
          }
        }
        if (!sample.length) sample.push(SPECIES[0], SPECIES.find((s) => s.type === 'shrub')!);
        examples.replaceChildren(
          ...sample.slice(0, 6).map((sp) => {
            const s = plantSize(sp, years);
            const div = document.createElement('div');
            div.textContent = `${sp.name}: ${sizeText(s.height, s.spread)}`;
            return div;
          }),
        );
      };
      slider.addEventListener('input', () => {
        years = Number(slider.value);
        show();
      });
      slider.addEventListener('keydown', (e) => e.stopPropagation());
      row.append(slider, label);
      const seasonRow = document.createElement('label');
      seasonRow.className = 'plant-growth-season';
      const sel = document.createElement('select');
      sel.className = 'fld-input';
      for (const k of Object.keys(SEASON_LABEL) as Season[]) sel.append(Object.assign(document.createElement('option'), { value: k, textContent: SEASON_LABEL[k] }));
      sel.value = season;
      sel.addEventListener('change', () => (season = sel.value as Season));
      sel.addEventListener('keydown', (e) => e.stopPropagation());
      seasonRow.append(Object.assign(document.createElement('span'), { textContent: 'Season' }), sel);
      host.append(row, examples, seasonRow);
      show();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: plants.length ? `Grow ${plants.length} plant${plants.length === 1 ? '' : 's'}` : 'OK', primary: true },
    ],
  });
  if (r !== 'ok') return;
  app.store.commit((d) => {
    d.plantGrowthYears = years;
    if (season === 'growing') delete d.plantSeason;
    else d.plantSeason = season;
    for (const o of d.objects) {
      const sp = speciesOfCatalog(o.catalogId);
      if (sp) applyAge(o, sp, years);
    }
  });
  app.ui.toast(`Plants shown ${years} year${years === 1 ? '' : 's'} after planting${season === 'growing' ? '' : `, in ${season}`}.`, 'success');
}

// ---------------------------------------------------------------------------
// Plant Chooser [M p.1359–1361]

export interface ChooserFilter {
  text: string;
  types: PlantType[];
  sun: string[];
  water: string;
  zoneFrom: number;
  zoneTo: number;
  flowerColors: string[];
  leafColors: string[];
  bloom: string[];
  /** Mature height range, inches (0 / Infinity = open). */
  heightFrom: number;
  heightTo: number;
  traits: string[];
  evergreen: boolean;
}

export function emptyFilter(): ChooserFilter {
  return { text: '', types: [], sun: [], water: '', zoneFrom: 0, zoneTo: 0, flowerColors: [], leafColors: [], bloom: [], heightFrom: 0, heightTo: Infinity, traits: [], evergreen: false };
}

export function matchPlants(f: ChooserFilter): Species[] {
  const q = f.text.trim().toLowerCase();
  return SPECIES.filter((sp) => {
    if (q && !`${sp.name} ${sp.botanical} ${sp.description}`.toLowerCase().includes(q)) return false;
    if (f.types.length && !f.types.includes(sp.type)) return false;
    if (f.sun.length && !f.sun.some((s) => sp.sun.includes(s as Species['sun'][number]))) return false;
    if (f.water && sp.water !== f.water) return false;
    // The plant must be hardy across the chosen zone range.
    if (f.zoneFrom && sp.zones[0] > f.zoneFrom) return false;
    if (f.zoneTo && sp.zones[1] < f.zoneTo) return false;
    if (f.flowerColors.length && !flowerColors(sp).some((c) => f.flowerColors.includes(c))) return false;
    if (f.leafColors.length && !f.leafColors.includes(leafColor(sp))) return false;
    if (f.bloom.length && !bloomTimes(sp).some((b) => f.bloom.includes(b))) return false;
    if (sp.height < f.heightFrom || sp.height > f.heightTo) return false;
    if (f.traits.length) {
      const t = traitsOf(sp);
      if (!f.traits.every((x) => t.includes(x))) return false;
    }
    if (f.evergreen && !sp.evergreen) return false;
    return true;
  });
}

let filter = emptyFilter();
let showScientific = false;

/** Height choices for the chooser, in the plan's units. */
function heightSteps(): { value: number; label: string }[] {
  const ft = [0, 1, 2, 4, 6, 10, 15, 20, 30, 50, 80];
  const m = [0, 0.3, 0.6, 1, 2, 3, 5, 8, 10, 15, 25];
  return isMetric() ? m.map((v) => ({ value: v / 0.0254, label: v ? `${v} m` : 'Any' })) : ft.map((v) => ({ value: v * 12, label: v ? `${v}'` : 'Any' }));
}

async function showPlantInformation(app: App, sp: Species): Promise<void> {
  await app.ui.dialog({
    title: `Plant Information: ${sp.name}`,
    width: '520px',
    body(host) {
      host.classList.add('plant-info-dialog');
      const item = catalog.get(catalogIdOf(sp));
      const top = document.createElement('div');
      top.className = 'plant-info-top';
      if (item) {
        const img = Object.assign(document.createElement('img'), { alt: '', width: 96, height: 96, src: itemThumbnail(item, 96) });
        top.append(img);
      }
      const head = document.createElement('div');
      head.append(Object.assign(document.createElement('strong'), { textContent: sp.name }), Object.assign(document.createElement('em'), { textContent: sp.botanical }), Object.assign(document.createElement('p'), { className: 'plant-desc', textContent: sp.description }));
      top.append(head);
      host.append(top);
      const fields = document.createElement('div');
      app.ui.renderFields(fields, [...infoFields(sp), { kind: 'info', label: 'Lighting', value: lightingComment(sp) }, { kind: 'info', label: 'Hardiness', value: zoneComment(sp) }]);
      host.append(fields);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

async function plantChooser(app: App, opts: { image?: boolean } = {}): Promise<void> {
  let selected: string | null = null;
  let objectType: PlantRender = opts.image ? 'image' : app.store.data.plantRender ?? '3d';
  if (!filter.zoneFrom && app.store.data.plantZone) filter.zoneFrom = filter.zoneTo = app.store.data.plantZone;
  const r = await app.ui.dialog({
    title: opts.image ? 'Create Plant Image' : 'Plant Chooser',
    width: '900px',
    body(host) {
      host.classList.add('plant-chooser');
      const side = document.createElement('div');
      side.className = 'plant-chooser-filters';
      const results = document.createElement('div');
      results.className = 'plant-chooser-results';
      const head = document.createElement('div');
      head.className = 'plant-chooser-head';
      const count = document.createElement('span');
      count.className = 'plant-chooser-count muted';
      const nameToggle = document.createElement('select');
      nameToggle.className = 'fld-input';
      nameToggle.append(Object.assign(document.createElement('option'), { value: 'common', textContent: 'Common name' }), Object.assign(document.createElement('option'), { value: 'scientific', textContent: 'Scientific name' }));
      nameToggle.value = showScientific ? 'scientific' : 'common';
      nameToggle.setAttribute('aria-label', 'Names shown');
      nameToggle.addEventListener('change', () => {
        showScientific = nameToggle.value === 'scientific';
        fill();
      });
      head.append(count, nameToggle);
      const list = document.createElement('div');
      list.className = 'plant-chooser-list';
      list.setAttribute('role', 'listbox');
      results.append(head, list);
      const stop = (el: HTMLElement): void => el.addEventListener('keydown', (e) => e.stopPropagation());
      const group = (title: string): HTMLElement => {
        const g = document.createElement('fieldset');
        g.className = 'plant-chooser-group';
        g.append(Object.assign(document.createElement('legend'), { textContent: title }));
        side.append(g);
        return g;
      };
      const field = (parent: HTMLElement, label: string, input: HTMLElement): void => {
        const wrap = document.createElement('label');
        wrap.className = 'plant-chooser-field';
        wrap.append(Object.assign(document.createElement('span'), { textContent: label }), input);
        parent.append(wrap);
      };
      const select = (value: string, options: [string, string][], set: (v: string) => void): HTMLSelectElement => {
        const s = document.createElement('select');
        s.className = 'fld-input';
        for (const [v, l] of options) s.append(Object.assign(document.createElement('option'), { value: v, textContent: l }));
        s.value = value;
        s.addEventListener('change', () => {
          set(s.value);
          fill();
        });
        stop(s);
        return s;
      };
      const checks = (parent: HTMLElement, items: readonly string[], chosen: string[], label: (v: string) => string = (v) => v): void => {
        const box = document.createElement('div');
        box.className = 'plant-chooser-checks';
        for (const v of items) {
          const wrap = document.createElement('label');
          wrap.className = 'fld-check';
          const cb = Object.assign(document.createElement('input'), { type: 'checkbox', checked: chosen.includes(v) });
          cb.addEventListener('change', () => {
            const i = chosen.indexOf(v);
            if (cb.checked && i < 0) chosen.push(v);
            if (!cb.checked && i >= 0) chosen.splice(i, 1);
            fill();
          });
          wrap.append(cb, Object.assign(document.createElement('span'), { textContent: label(v) }));
          box.append(wrap);
        }
        parent.append(box);
      };
      // Name
      const gName = group('Name');
      const search = Object.assign(document.createElement('input'), { className: 'fld-input', placeholder: 'Common or scientific name…', value: filter.text });
      search.addEventListener('input', () => {
        filter.text = search.value;
        fill();
      });
      stop(search);
      gName.append(search);
      // Type
      checks(group('Type'), Object.keys(TYPE_LABEL), filter.types, (v) => TYPE_LABEL[v as PlantType]);
      // Needs
      const gNeeds = group('Needs');
      checks(gNeeds, ['full', 'part', 'shade'], filter.sun, (v) => SUN_LABEL[v as Species['sun'][number]]);
      field(gNeeds, 'Water', select(filter.water, [['', 'Any'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High']], (v) => (filter.water = v)));
      const zones: [string, string][] = [['0', 'Any'], ...HARDINESS_ZONES.map((z): [string, string] => [String(z.zone), `Zone ${z.zone}`])];
      const zr = document.createElement('div');
      zr.className = 'plant-chooser-pair';
      zr.append(select(String(filter.zoneFrom), zones, (v) => (filter.zoneFrom = Number(v))), Object.assign(document.createElement('span'), { textContent: 'to' }), select(String(filter.zoneTo), zones, (v) => (filter.zoneTo = Number(v))));
      field(gNeeds, 'Hardiness zones', zr);
      // Flowers and foliage
      const gFlowers = group('Flowers and Foliage');
      gFlowers.append(Object.assign(document.createElement('div'), { className: 'plant-chooser-sub', textContent: 'Flower color' }));
      checks(gFlowers, FLOWER_COLORS, filter.flowerColors);
      gFlowers.append(Object.assign(document.createElement('div'), { className: 'plant-chooser-sub', textContent: 'Leaf color' }));
      checks(gFlowers, LEAF_COLORS, filter.leafColors);
      gFlowers.append(Object.assign(document.createElement('div'), { className: 'plant-chooser-sub', textContent: 'Bloom time' }));
      checks(gFlowers, BLOOM_TIMES, filter.bloom);
      // Height at maturity
      const gHeight = group('Height at Maturity');
      const steps = heightSteps();
      const hr = document.createElement('div');
      hr.className = 'plant-chooser-pair';
      const opts2 = steps.map((s): [string, string] => [String(s.value), s.label]);
      hr.append(
        select(String(steps.find((s) => s.value === filter.heightFrom)?.value ?? 0), opts2, (v) => (filter.heightFrom = Number(v))),
        Object.assign(document.createElement('span'), { textContent: 'to' }),
        select(Number.isFinite(filter.heightTo) ? String(filter.heightTo) : '0', opts2, (v) => (filter.heightTo = Number(v) || Infinity)),
      );
      gHeight.append(hr);
      // Special characteristics
      const gTraits = group('Special Characteristics');
      checks(gTraits, TRAITS, filter.traits, (v) => v[0].toUpperCase() + v.slice(1));
      const ev = document.createElement('label');
      ev.className = 'fld-check';
      const evc = Object.assign(document.createElement('input'), { type: 'checkbox', checked: filter.evergreen });
      evc.addEventListener('change', () => {
        filter.evergreen = evc.checked;
        fill();
      });
      ev.append(evc, Object.assign(document.createElement('span'), { textContent: 'Evergreen' }));
      gTraits.append(ev);
      // Object type
      const gObj = group('Object Type');
      const objSel = select(
        objectType,
        [
          ['3d', '3D plant'],
          ['image', 'Plant image'],
        ],
        (v) => (objectType = v === 'image' ? 'image' : '3d'),
      );
      objSel.dataset.keep = '1';
      gObj.append(objSel);
      const reset = document.createElement('button');
      reset.type = 'button';
      reset.className = 'btn plant-chooser-reset';
      reset.textContent = 'Clear Criteria';
      reset.addEventListener('click', () => {
        // The controls hold the filter's lists: empty them in place.
        const blank = emptyFilter();
        for (const k of Object.keys(blank) as (keyof ChooserFilter)[]) {
          const v = filter[k];
          if (Array.isArray(v)) v.length = 0;
          else (filter as unknown as Record<string, unknown>)[k] = blank[k];
        }
        side.querySelectorAll<HTMLInputElement>('input[type=checkbox]').forEach((cb) => (cb.checked = false));
        side.querySelectorAll<HTMLSelectElement>('select:not([data-keep])').forEach((s) => (s.selectedIndex = 0));
        search.value = '';
        fill();
      });
      side.append(reset);
      function fill(): void {
        const hits = matchPlants(filter).sort((a, b) => (showScientific ? a.botanical.localeCompare(b.botanical) : a.name.localeCompare(b.name)));
        count.textContent = `${hits.length} of ${SPECIES.length} plants match`;
        list.replaceChildren();
        if (!hits.some((s) => catalogIdOf(s) === selected)) selected = hits[0] ? catalogIdOf(hits[0]) : null;
        for (const sp of hits) {
          const id = catalogIdOf(sp);
          const row = document.createElement('button');
          row.type = 'button';
          row.className = 'plant-row' + (id === selected ? ' active' : '');
          row.setAttribute('role', 'option');
          const item = catalog.get(id);
          const img = document.createElement('img');
          img.alt = '';
          img.width = 44;
          img.height = 44;
          if (item) img.src = itemThumbnail(item, 44);
          const text = document.createElement('div');
          text.className = 'plant-row-text';
          const title = document.createElement('div');
          const [first, second] = showScientific ? [sp.botanical, sp.name] : [sp.name, sp.botanical];
          title.append(Object.assign(document.createElement('strong'), { textContent: first }), ' ', Object.assign(document.createElement('em'), { textContent: second }));
          const meta = document.createElement('div');
          meta.className = 'muted';
          meta.textContent = `${TYPE_LABEL[sp.type]}${sp.evergreen ? ' (evergreen)' : ''} · Zones ${sp.zones[0]}–${sp.zones[1]} · ${sunText(sp)} · ${WATER_LABEL[sp.water]} water`;
          const meta2 = document.createElement('div');
          meta2.className = 'muted';
          meta2.textContent = `Mature ${sizeText(sp.height, sp.spread)}${sp.bloom ? ` · Blooms ${sp.bloom.season.toLowerCase()}, ${sp.bloom.color.toLowerCase()}` : ''}`;
          text.append(title, meta, meta2);
          row.append(img, text);
          row.addEventListener('click', () => {
            selected = id;
            list.querySelectorAll('.plant-row').forEach((b) => b.classList.toggle('active', b === row));
          });
          row.addEventListener('dblclick', () => {
            selected = id;
            (host.closest('.modal')?.querySelector('button.primary') as HTMLButtonElement | null)?.click();
          });
          list.append(row);
        }
        if (!hits.length) list.append(Object.assign(document.createElement('p'), { className: 'muted', textContent: 'No plants match. Loosen a criterion.' }));
      }
      const viewItem = document.createElement('button');
      viewItem.type = 'button';
      viewItem.className = 'btn';
      viewItem.textContent = 'View Item…';
      viewItem.addEventListener('click', () => {
        const sp = selected ? speciesOfCatalog(selected) : undefined;
        if (sp) void showPlantInformation(app, sp);
      });
      results.append(viewItem);
      host.append(side, results);
      fill();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'place', label: 'Place in plan', primary: true },
    ],
  });
  if (r !== 'place' || !selected) return;
  const site = siteLevelId(app.store.data);
  if (app.levelId !== site) app.setLevel(site);
  placeAs = objectType;
  startPlacing(app, selected);
}

// ---------------------------------------------------------------------------
// Show Hardiness Zones [M p.1361]

async function hardinessZones(app: App): Promise<void> {
  let zone = app.store.data.plantZone ?? 0;
  const r = await app.ui.dialog({
    title: 'Hardiness Zones',
    width: '520px',
    body(host) {
      host.classList.add('plant-zones');
      host.append(Object.assign(document.createElement('p'), { className: 'muted', textContent: 'USDA plant hardiness zones by average annual extreme minimum temperature. Choose the zone of this site; the Plant Chooser starts from it. Check your national zone map for the exact zone.' }));
      const table = document.createElement('table');
      table.className = 'plant-zones-table';
      const metric = isMetric();
      table.append(
        Object.assign(document.createElement('thead'), { innerHTML: `<tr><th>Zone</th><th>Winter low</th><th>Plants hardy here</th></tr>` }),
      );
      const tbody = document.createElement('tbody');
      for (const z of HARDINESS_ZONES) {
        const tr = document.createElement('tr');
        if (z.zone === zone) tr.className = 'active';
        const lo = metric ? `${Math.round(((z.minF - 32) * 5) / 9)} to ${Math.round(((z.maxF - 32) * 5) / 9)} °C` : `${z.minF} to ${z.maxF} °F`;
        const n = SPECIES.filter((s) => s.zones[0] <= z.zone && s.zones[1] >= z.zone).length;
        tr.append(Object.assign(document.createElement('td'), { textContent: String(z.zone) }), Object.assign(document.createElement('td'), { textContent: lo }), Object.assign(document.createElement('td'), { textContent: String(n) }));
        tr.addEventListener('click', () => {
          zone = z.zone;
          sel.value = String(zone);
          tbody.querySelectorAll('tr').forEach((x) => x.classList.toggle('active', x === tr));
        });
        tbody.append(tr);
      }
      table.append(tbody);
      host.append(table);
      const wrap = document.createElement('label');
      wrap.className = 'plant-growth-season';
      const sel = document.createElement('select');
      sel.className = 'fld-input';
      sel.append(Object.assign(document.createElement('option'), { value: '0', textContent: 'Not set' }));
      for (const z of HARDINESS_ZONES) sel.append(Object.assign(document.createElement('option'), { value: String(z.zone), textContent: `Zone ${z.zone}` }));
      sel.value = String(zone);
      sel.addEventListener('change', () => (zone = Number(sel.value)));
      sel.addEventListener('keydown', (e) => e.stopPropagation());
      wrap.append(Object.assign(document.createElement('span'), { textContent: 'This site' }), sel);
      host.append(wrap);
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (r !== 'ok') return;
  app.store.commit((d) => {
    if (zone) d.plantZone = zone;
    else delete d.plantZone;
  });
  if (zone) {
    filter.zoneFrom = filter.zoneTo = zone;
  }
}

registerCommand({ id: 'plants.chooser', label: 'Plant Chooser…', menu: 'Site/Plants', order: 50, run: (app) => plantChooser(app) });
registerCommand({ id: 'plants.createImage', label: 'Create Plant Image…', menu: 'Site/Plants', order: 50.5, description: 'Choose a plant and place it as a plant image: a picture that faces the camera.', run: (app) => plantChooser(app, { image: true }) });
registerCommand({ id: 'plants.growth', label: 'Grow All Plants…', menu: 'Site/Plants', order: 51, run: (app) => growPlantsDialog(app) });
registerCommand({ id: 'plants.hardinessZones', label: 'Show Hardiness Zones…', menu: 'Site/Plants', order: 53, run: (app) => hardinessZones(app) });
registerCommand({
  id: 'plants.library',
  label: 'Plant Library',
  menu: 'Site/Plants',
  order: 52,
  run: (app) => app.ui.showPanel('library'),
});

// Placing with the chooser's object type lasts until another tool is chosen.
registerFeature({
  id: 'plants',
  init(app) {
    app.editor.onToolChange?.(() => {
      if (app.tool !== 'place-object') placeAs = null;
    });
    // Default Settings > Terrain > Plants (after Driveways and Sidewalks, before Fencing).
    registerDefaultsSection({
      id: 'plants',
      title: 'Plants',
      order: 83,
      path: ['Terrain', 'Plants'],
      keywords: ['plant', 'tree', 'shrub', 'age', 'season', 'growth', 'image'],
      fields(a): Field[] {
        const d = a.store.data;
        return [
          { kind: 'number', label: 'Age of new plants', value: defaultAge(d), min: 0, max: MAX_AGE, step: 1, unit: 'years', set: (v) => a.store.commit((x) => (x.plantGrowthYears = clampAge(v))) },
          {
            kind: 'select',
            label: 'Season shown',
            value: d.plantSeason ?? 'growing',
            options: (Object.keys(SEASON_LABEL) as Season[]).map((k) => ({ value: k, label: SEASON_LABEL[k] })),
            set: (v) =>
              a.store.commit((x) => {
                if (v === 'growing') delete x.plantSeason;
                else x.plantSeason = v as Season;
              }),
          },
          {
            kind: 'select',
            label: 'Place new plants as',
            value: d.plantRender ?? '3d',
            options: [
              { value: '3d', label: '3D plants' },
              { value: 'image', label: 'Plant images' },
            ],
            set: (v) =>
              a.store.commit((x) => {
                if (v === 'image') x.plantRender = 'image';
                else delete x.plantRender;
              }),
          },
          { kind: 'button', label: 'Show Hardiness Zones…', run: () => void hardinessZones(a) },
        ];
      },
    });
  },
});

// ---------------------------------------------------------------------------
// Schedule and estimate

interface PlantGroup {
  sp: Species;
  count: number;
  height: number;
  spread: number;
  price: number;
}

function groups(app: App, use: (o: PlacedObject) => boolean): PlantGroup[] {
  const map = new Map<string, PlantGroup>();
  for (const o of app.store.data.objects) {
    const sp = speciesOfCatalog(o.catalogId);
    if (!sp || !use(o)) continue;
    const price = prop<number>(o, 'price', PLANT_COST[sp.type]);
    const key = `${sp.id}|${price}`;
    const g = map.get(key) ?? { sp, count: 0, height: 0, spread: 0, price };
    g.count += 1;
    g.height = Math.max(g.height, o.height);
    g.spread = Math.max(g.spread, o.width, o.depth);
    map.set(key, g);
  }
  return [...map.values()].sort((a, b) => SPECIES.indexOf(a.sp) - SPECIES.indexOf(b.sp));
}

registerSchedule({
  id: 'plants',
  title: 'Plant Schedule',
  order: 70,
  columns: [
    { key: 'qty', label: 'Qty', align: 'right' },
    { key: 'name', label: 'Common Name' },
    { key: 'botanical', label: 'Botanical Name' },
    { key: 'type', label: 'Type' },
    { key: 'size', label: 'Size Shown' },
    { key: 'mature', label: 'Mature Size' },
    { key: 'zones', label: 'Zones', align: 'center' },
    { key: 'needs', label: 'Sun / Water' },
  ],
  rows: (app) =>
    groups(app, (o) => o.props?.schedule !== false).map((g) => ({
      qty: g.count,
      name: g.sp.name,
      botanical: g.sp.botanical,
      type: TYPE_LABEL[g.sp.type],
      size: `${fmtSize(g.height)} × ${fmtSize(g.spread)}`,
      mature: `${fmtSize(g.sp.height)} × ${fmtSize(g.sp.spread)}`,
      zones: `${g.sp.zones[0]}–${g.sp.zones[1]}`,
      needs: `${sunText(g.sp)} / ${WATER_LABEL[g.sp.water]}`,
    })),
});

const PLANT_COST: Record<PlantType, number> = {
  'deciduous-tree': 250,
  'evergreen-tree': 220,
  palm: 400,
  shrub: 45,
  perennial: 15,
  grass: 20,
  groundcover: 8,
};

registerEstimator({
  id: 'plants',
  estimate(app): EstimateLine[] {
    return groups(app, (o) => o.props?.inList !== false).map((g) => ({
      category: 'Landscaping',
      item: `${g.sp.name} (${g.sp.botanical})`,
      code: `plant-${g.sp.id}`,
      qty: g.count,
      unit: 'ea',
      unitCost: g.price,
      notes: TYPE_LABEL[g.sp.type],
    }));
  },
});
