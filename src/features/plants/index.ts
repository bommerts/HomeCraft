// Plants and trees library: deciduous and evergreen trees, palms, shrubs,
// perennials, grasses and groundcovers (Library > Plants) with procedural 3D
// models, landscape plan symbols, growth over time (age 0–20 years), plant
// information, the Plant Chooser and Plant Growth dialogs (Site > Plants),
// a plant schedule and landscaping estimates.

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
  registerEstimator,
  registerLayer,
  registerMaterial,
  registerNormalizer,
  registerProps,
  registerSchedule,
  type EstimateLine,
  type Field,
  type MaterialDef,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { siteHeightAt } from '../site/field';
import { siteLevelId } from '../site/model';
import { clampAge, DEFAULT_AGE, MAX_AGE, plantSize } from './growth';
import { generatePlant, hashString, type PlantGeometry } from './model3d';
import { catalogIdOf, SPECIES, speciesOfCatalog, SUN_LABEL, TYPE_LABEL, WATER_LABEL, type PlantType, type Species } from './species';
import { drawPlantSymbol } from './symbols';

declare module '../../core/model' {
  interface PlanData {
    /** Age in years shown for plants (Site > Plants > Plant Growth); new plants start at it. */
    plantGrowthYears?: number;
  }
}

registerLayer({ id: 'plants', name: 'Plants', group: 'Site', order: 4, has3d: true });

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

// New plants start at the plan's growth age with their species size.
registerNormalizer((d) => {
  for (const o of d.objects) {
    const sp = speciesOfCatalog(o.catalogId);
    if (!sp) continue;
    if (ageOf(o) === undefined) {
      applyAge(o, sp, defaultAge(d));
      o.elevation = 0;
    } else if (o.props!.age !== clampAge(o.props!.age)) o.props = { ...o.props, age: clampAge(o.props!.age) };
  }
});

function fmtFeet(inches: number): string {
  return formatLength(Math.round(inches)).replace(/ 0"$/, '');
}

function sizeText(h: number, w: number): string {
  return `${fmtFeet(h)} tall × ${fmtFeet(w)} wide`;
}

function sunText(sp: Species): string {
  return sp.sun.map((s) => SUN_LABEL[s]).join(', ');
}

// ---------------------------------------------------------------------------
// 3D models (cached per plant and size; geometry is rebuilt only when either changes)

const modelCache = new Map<string, PlantGeometry>();

function plantGeometry(o: PlacedObject, sp: Species): PlantGeometry {
  const key = `${o.id}|${sp.id}|${Math.round(o.width)}|${Math.round(o.depth)}|${Math.round(o.height)}`;
  let g = modelCache.get(key);
  if (!g) {
    g = generatePlant(sp, o.width, o.depth, o.height, hashString(o.id));
    modelCache.set(key, g);
    if (modelCache.size > 500) modelCache.delete(modelCache.keys().next().value!);
  }
  return g;
}

// ---------------------------------------------------------------------------
// Catalog

function plantFields(app: App, o: PlacedObject, sp: Species): Field[] {
  const age = ageOf(o) ?? defaultAge(app.store.data);
  return [
    { kind: 'number', label: 'Age', value: age, min: 0, max: MAX_AGE, step: 1, unit: 'years', set: (v) => setPlantAge(app, [o.id], v) },
    { kind: 'info', label: 'Size now', value: sizeText(o.height, Math.max(o.width, o.depth)) },
    { kind: 'info', label: 'Mature size', value: `${sizeText(sp.height, sp.spread)} in ${sp.years} yrs` },
    {
      kind: 'checkbox',
      label: 'Sits on the terrain',
      value: o.props?.followTerrain !== false,
      set: (v) =>
        app.store.commit((d) => {
          const x = d.objects.find((q) => q.id === o.id);
          if (x) x.props = { ...(x.props ?? {}), followTerrain: v ? undefined : false };
        }),
    },
  ];
}

for (const sp of SPECIES) {
  const start = plantSize(sp, DEFAULT_AGE);
  // The library footprint is the trunk (or a small plant's spread), so trees placed near the
  // house are not pulled against its walls; the normalizer sizes the canopy when placed.
  const foot = start.spread <= 60 ? Math.round(start.spread) : 24;
  registerCatalogItem({
    id: catalogIdOf(sp),
    name: sp.name,
    category: sp.category,
    width: foot,
    depth: foot,
    height: Math.round(start.height),
    mount: 'floor',
    layer: 'plants',
    slots: { trunk: sp.bark ?? 'bark-brown', foliage: sp.foliage, flowers: sp.flower ?? 'foliage-flowering' },
    keywords: [sp.botanical, TYPE_LABEL[sp.type], sp.evergreen ? 'evergreen' : 'deciduous', 'plant', 'landscape', ...(sp.bloom ? ['flowering', sp.bloom.color] : [])],
    symbol(d, o, local) {
      const { w, d: dd } = plantDims(o, sp);
      drawPlantSymbol(d, sp, w / 2, dd / 2, local, o.id === 'thumb' || o.id === 'preview' ? sp.id : o.id);
    },
    model(o, kit) {
      const g = plantGeometry(o, sp);
      const group = new THREE.Group();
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
        const mesh = new THREE.Mesh(geo, kit.mat(slot));
        mesh.userData.surface = `${o.id}:${slot}`;
        group.add(mesh);
      }
      // Stand on the terrain (or finished grade) when on the site level.
      try {
        const store = getApp().store;
        if (o.props?.followTerrain !== false && o.levelId === siteLevelId(store.data)) group.position.y = siteHeightAt(store, { x: o.x, y: o.y }) - store.elevation(o.levelId);
      } catch {
        // Not started.
      }
      return group;
    },
    props: (app, o) => plantFields(app, o, sp),
  });
}

registerProps({
  id: 'plant-info',
  type: 'object',
  order: 5,
  sections(app, ref) {
    const o = app.store.object(ref.id);
    const sp = o ? speciesOfCatalog(o.catalogId) : undefined;
    if (!o || !sp) return null;
    const fields: Field[] = [
      { kind: 'info', label: 'Botanical name', value: sp.botanical },
      { kind: 'info', label: 'Type', value: `${TYPE_LABEL[sp.type]}${sp.evergreen ? ', evergreen' : ''}` },
      { kind: 'info', label: 'Hardiness zones', value: `${sp.zones[0]}–${sp.zones[1]}` },
      { kind: 'info', label: 'Sun', value: sunText(sp) },
      { kind: 'info', label: 'Water', value: WATER_LABEL[sp.water] },
      { kind: 'info', label: 'Growth rate', value: sp.growth[0].toUpperCase() + sp.growth.slice(1) },
    ];
    if (sp.bloom) fields.push({ kind: 'info', label: 'Bloom', value: `${sp.bloom.season}, ${sp.bloom.color.toLowerCase()}` });
    if (sp.fall) fields.push({ kind: 'info', label: 'Fall color', value: sp.fall });
    fields.push({ kind: 'custom', render: (el) => el.append(Object.assign(document.createElement('p'), { className: 'plant-desc', textContent: sp.description })) });
    return { title: 'Plant Information', order: 5, fields };
  },
});

// ---------------------------------------------------------------------------
// Plant Growth

async function plantGrowthDialog(app: App): Promise<void> {
  let years = defaultAge(app.store.data);
  const plants = app.store.data.objects.filter((o) => speciesOfCatalog(o.catalogId));
  const r = await app.ui.dialog({
    title: 'Plant Growth',
    width: '460px',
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
      host.append(row, examples);
      show();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: plants.length ? `Grow ${plants.length} plant${plants.length === 1 ? '' : 's'}` : 'Apply', primary: true },
    ],
  });
  if (r !== 'ok') return;
  app.store.commit((d) => {
    d.plantGrowthYears = years;
    for (const o of d.objects) {
      const sp = speciesOfCatalog(o.catalogId);
      if (sp) applyAge(o, sp, years);
    }
  });
  app.ui.toast(`Plants shown ${years} year${years === 1 ? '' : 's'} after planting.`, 'success');
}

// ---------------------------------------------------------------------------
// Plant Chooser

interface ChooserFilter {
  text: string;
  type: PlantType | '';
  zone: number;
  sun: string;
  water: string;
  height: string;
  evergreen: boolean;
  flowering: boolean;
}

const filter: ChooserFilter = { text: '', type: '', zone: 0, sun: '', water: '', height: '', evergreen: false, flowering: false };

const HEIGHTS: Record<string, [number, number]> = {
  under2: [0, 24],
  '2to6': [24, 72],
  '6to15': [72, 180],
  '15to30': [180, 360],
  over30: [360, Infinity],
};

export function matchPlants(f: ChooserFilter): Species[] {
  const q = f.text.trim().toLowerCase();
  return SPECIES.filter((sp) => {
    if (q && !`${sp.name} ${sp.botanical} ${sp.description}`.toLowerCase().includes(q)) return false;
    if (f.type && sp.type !== f.type) return false;
    if (f.zone && (f.zone < sp.zones[0] || f.zone > sp.zones[1])) return false;
    if (f.sun && !sp.sun.includes(f.sun as Species['sun'][number])) return false;
    if (f.water && sp.water !== f.water) return false;
    if (f.height) {
      const [lo, hi] = HEIGHTS[f.height];
      if (sp.height < lo || sp.height >= hi) return false;
    }
    if (f.evergreen && !sp.evergreen) return false;
    if (f.flowering && !sp.bloom) return false;
    return true;
  });
}

async function plantChooser(app: App): Promise<void> {
  let selected: string | null = null;
  const r = await app.ui.dialog({
    title: 'Plant Chooser',
    width: '780px',
    body(host) {
      host.classList.add('plant-chooser');
      const side = document.createElement('div');
      side.className = 'plant-chooser-filters';
      const results = document.createElement('div');
      results.className = 'plant-chooser-results';
      const count = document.createElement('div');
      count.className = 'plant-chooser-count muted';
      const list = document.createElement('div');
      list.className = 'plant-chooser-list';
      results.append(count, list);
      const field = (label: string, input: HTMLElement): void => {
        const wrap = document.createElement('label');
        wrap.className = 'plant-chooser-field';
        wrap.append(Object.assign(document.createElement('span'), { textContent: label }), input);
        side.append(wrap);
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
        s.addEventListener('keydown', (e) => e.stopPropagation());
        return s;
      };
      const search = document.createElement('input');
      search.className = 'fld-input';
      search.placeholder = 'Name…';
      search.value = filter.text;
      search.addEventListener('input', () => {
        filter.text = search.value;
        fill();
      });
      search.addEventListener('keydown', (e) => e.stopPropagation());
      field('Name', search);
      field('Type', select(filter.type, [['', 'Any'], ...(Object.keys(TYPE_LABEL) as PlantType[]).map((k): [string, string] => [k, TYPE_LABEL[k]])], (v) => (filter.type = v as PlantType | '')));
      field('Hardiness zone', select(String(filter.zone), [['0', 'Any'], ...Array.from({ length: 10 }, (_, i): [string, string] => [String(i + 2), `Zone ${i + 2}`])], (v) => (filter.zone = Number(v))));
      field('Sun', select(filter.sun, [['', 'Any'], ['full', 'Full sun'], ['part', 'Part shade'], ['shade', 'Shade']], (v) => (filter.sun = v)));
      field('Water', select(filter.water, [['', 'Any'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High']], (v) => (filter.water = v)));
      field(
        'Mature height',
        select(filter.height, [['', 'Any'], ['under2', "Under 2'"], ['2to6', "2' to 6'"], ['6to15', "6' to 15'"], ['15to30', "15' to 30'"], ['over30', "Over 30'"]], (v) => (filter.height = v)),
      );
      for (const [key, label] of [
        ['evergreen', 'Evergreen only'],
        ['flowering', 'Flowering only'],
      ] as const) {
        const wrap = document.createElement('label');
        wrap.className = 'fld-check';
        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = filter[key];
        cb.addEventListener('change', () => {
          filter[key] = cb.checked;
          fill();
        });
        wrap.append(cb, Object.assign(document.createElement('span'), { textContent: label }));
        side.append(wrap);
      }
      function fill(): void {
        const hits = matchPlants(filter);
        count.textContent = `${hits.length} plant${hits.length === 1 ? '' : 's'} match`;
        list.replaceChildren();
        if (!hits.some((s) => catalogIdOf(s) === selected)) selected = hits[0] ? catalogIdOf(hits[0]) : null;
        for (const sp of hits) {
          const id = catalogIdOf(sp);
          const row = document.createElement('button');
          row.type = 'button';
          row.className = 'plant-row' + (id === selected ? ' active' : '');
          const item = catalog.get(id);
          const img = document.createElement('img');
          img.alt = '';
          img.width = 44;
          img.height = 44;
          if (item) img.src = itemThumbnail(item, 44);
          const text = document.createElement('div');
          text.className = 'plant-row-text';
          const title = document.createElement('div');
          title.innerHTML = '';
          title.append(Object.assign(document.createElement('strong'), { textContent: sp.name }), ' ', Object.assign(document.createElement('em'), { textContent: sp.botanical }));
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
        if (!hits.length) list.append(Object.assign(document.createElement('p'), { className: 'muted', textContent: 'No plants match. Loosen a filter.' }));
      }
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
  startPlacing(app, selected);
}

registerCommand({ id: 'plants.chooser', label: 'Plant Chooser…', menu: 'Site/Plants', order: 50, run: (app) => plantChooser(app) });
registerCommand({ id: 'plants.growth', label: 'Plant Growth…', menu: 'Site/Plants', order: 51, run: (app) => plantGrowthDialog(app) });
registerCommand({
  id: 'plants.library',
  label: 'Plant Library',
  menu: 'Site/Plants',
  order: 52,
  run: (app) => app.ui.showPanel('library'),
});

// ---------------------------------------------------------------------------
// Schedule and estimate

interface PlantGroup {
  sp: Species;
  count: number;
  height: number;
  spread: number;
}

function groups(app: App): PlantGroup[] {
  const map = new Map<string, PlantGroup>();
  for (const o of app.store.data.objects) {
    const sp = speciesOfCatalog(o.catalogId);
    if (!sp) continue;
    const g = map.get(sp.id) ?? { sp, count: 0, height: 0, spread: 0 };
    g.count += 1;
    g.height = Math.max(g.height, o.height);
    g.spread = Math.max(g.spread, o.width, o.depth);
    map.set(sp.id, g);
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
    groups(app).map((g) => ({
      qty: g.count,
      name: g.sp.name,
      botanical: g.sp.botanical,
      type: TYPE_LABEL[g.sp.type],
      size: `${fmtFeet(g.height)} × ${fmtFeet(g.spread)}`,
      mature: `${fmtFeet(g.sp.height)} × ${fmtFeet(g.sp.spread)}`,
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
    return groups(app).map((g) => ({
      category: 'Landscaping',
      item: `${g.sp.name} (${g.sp.botanical})`,
      code: `plant-${g.sp.id}`,
      qty: g.count,
      unit: 'ea',
      unitCost: PLANT_COST[g.sp.type],
      notes: TYPE_LABEL[g.sp.type],
    }));
  },
});
