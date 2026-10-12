// Cabinets: base, wall and full-height cabinets, islands, vanities, their
// countertops and backsplashes (Chief Architect's cabinet tools).
//
// Every cabinet is a library object (catalog items under "Cabinets/...") with
// options in `o.props` (see spec.ts). This module registers the catalog items,
// the Cabinets tools (Base / Wall / Full Height / Island / Vanity) with
// side-snapping placement, cabinet snapping while dragging, the properties
// sections, the countertop runs (one continuous counter per group of touching
// cabinets) in 2D and 3D, auto labels, the cabinet schedule, materials-list
// lines and the cabinet defaults.

import './cabinets.css';
import type { App } from '../../core/app';
import { drawObjectSymbol, placement } from '../../core/catalog';
import { DrawingBuilder, frame } from '../../core/drawing';
import { add, labelPoint, scale, sub, type Vec2 } from '../../core/geometry';
import { getMaterial } from '../../core/materials';
import { clone, newId, type PlacedObject, type PlanData } from '../../core/model';
import {
  catalog,
  entityTypes,
  materialDefs,
  registerBuilder3D,
  registerCatalogItem,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerEntityType,
  registerEstimator,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerSchedule,
  registerSnapPoints,
  registerTool,
  registerToolGroup,
  type CatalogItem,
  type DragSession,
  type Field,
  type MaterialDef,
  type PropSection,
  type Tool,
} from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { autoLabel, displayLabel } from './labels';
import { cabinetModel, type Exposure } from './model3d';
import { estimateLines, scheduleRows } from './report';
import { computeRuns, runEnv, runGroups, runOf, type CounterRun } from './runs';
import { cornerLeg, localFootprint, planFootprint, sinkLayout } from './shapes';
import { cabinetCorners, sideContacts, snapCabinet, type SnapEnv } from './snap';
import {
  BACKSPLASH,
  BUILTIN_DEFAULTS,
  cornerTypeOf,
  DOOR_STYLES,
  doorCount,
  doorStyleOf,
  drawersOf,
  hasCounterFamily,
  hasCountertop,
  HARDWARE,
  HARDWARE_FINISHES,
  isCabinet,
  kindById,
  kindOf,
  KINDS,
  labelOfOption,
  materialOf,
  opt,
  propsOf,
  seatingOf,
  slotDefault,
  type Backsplash,
  type CabinetDefaults,
  type CabinetProps,
  type DoorStyle,
  type Family,
  type Hardware,
  type KindSpec,
  type Slot,
} from './spec';
import { drawCabinetSymbol, INK } from './symbols';

// ---------------------------------------------------------------------------
// Layers, tool group

registerLayer({ id: 'cabinets', name: 'Cabinets', group: 'Interior', order: 52, has3d: true });
registerLayer({ id: 'cabinet-labels', name: 'Cabinet Labels', group: 'Interior', order: 53 });
registerToolGroup({ id: 'cabinets', label: 'Cabinets', order: 50 });

// ---------------------------------------------------------------------------
// Fallback materials (the Materials feature replaces these with textured versions)

const FALLBACKS: MaterialDef[] = [
  { id: 'cabinet-white', name: 'Cabinet White', category: 'Cabinets', color: '#f1eee7', roughness: 0.5 },
  { id: 'cabinet-gray', name: 'Cabinet Gray', category: 'Cabinets', color: '#8e9295', roughness: 0.5 },
  { id: 'cabinet-navy', name: 'Cabinet Navy', category: 'Cabinets', color: '#2e3d56', roughness: 0.5 },
  { id: 'cabinet-green', name: 'Cabinet Sage Green', category: 'Cabinets', color: '#6d7f67', roughness: 0.5 },
  { id: 'cabinet-maple', name: 'Maple Cabinet', category: 'Cabinets', color: '#d7ad78', roughness: 0.55 },
  { id: 'cabinet-cherry', name: 'Cherry Cabinet', category: 'Cabinets', color: '#8b4a33', roughness: 0.5 },
  { id: 'cabinet-walnut', name: 'Walnut Cabinet', category: 'Cabinets', color: '#5e4331', roughness: 0.55 },
  { id: 'cabinet-espresso', name: 'Espresso Cabinet', category: 'Cabinets', color: '#3a2b23', roughness: 0.5 },
  { id: 'counter-quartz-white', name: 'White Quartz', category: 'Countertops', color: '#eeece7', roughness: 0.28 },
  { id: 'counter-quartz-gray', name: 'Gray Quartz', category: 'Countertops', color: '#a9a8a4', roughness: 0.28 },
  { id: 'counter-granite-black', name: 'Black Granite', category: 'Countertops', color: '#2b2b2d', roughness: 0.22, metalness: 0.05 },
  { id: 'counter-granite-brown', name: 'Brown Granite', category: 'Countertops', color: '#6e5646', roughness: 0.25 },
  { id: 'counter-marble', name: 'White Marble', category: 'Countertops', color: '#ebe8e2', roughness: 0.2 },
  { id: 'counter-butcher-block', name: 'Butcher Block', category: 'Countertops', color: '#b98955', roughness: 0.6 },
  { id: 'counter-laminate', name: 'Laminate', category: 'Countertops', color: '#d8d2c6', roughness: 0.45 },
  { id: 'counter-concrete', name: 'Concrete Countertop', category: 'Countertops', color: '#a7a39c', roughness: 0.7 },
  { id: 'counter-soapstone', name: 'Soapstone', category: 'Countertops', color: '#4d5251', roughness: 0.5 },
  { id: 'tile-subway-white', name: 'White Subway Tile', category: 'Tile', color: '#f3f2ee', roughness: 0.25 },
  { id: 'tile-white-12', name: 'White Tile 12"', category: 'Tile', color: '#efede8', roughness: 0.3 },
  { id: 'tile-gray-24', name: 'Gray Tile 24"', category: 'Tile', color: '#9c9a95', roughness: 0.4 },
  { id: 'tile-marble', name: 'Marble Tile', category: 'Tile', color: '#e7e4de', roughness: 0.25 },
  { id: 'tile-hex-white', name: 'White Hex Tile', category: 'Tile', color: '#f1f0ec', roughness: 0.3 },
  { id: 'metal-stainless', name: 'Stainless Steel', category: 'Metal', color: '#c8c9ca', roughness: 0.3, metalness: 0.85 },
  { id: 'metal-chrome', name: 'Polished Chrome', category: 'Metal', color: '#e4e6e8', roughness: 0.08, metalness: 1 },
  { id: 'metal-black', name: 'Matte Black Metal', category: 'Metal', color: '#232323', roughness: 0.45, metalness: 0.6 },
  { id: 'metal-brass', name: 'Brass', category: 'Metal', color: '#b8904b', roughness: 0.3, metalness: 1 },
  { id: 'metal-bronze', name: 'Oil-Rubbed Bronze', category: 'Metal', color: '#4f3e2f', roughness: 0.45, metalness: 0.8 },
  { id: 'porcelain-white', name: 'White Porcelain', category: 'Plastic & Ceramic', color: '#f6f6f3', roughness: 0.15 },
  { id: 'plastic-black', name: 'Black (Glass Ceramic)', category: 'Plastic & Ceramic', color: '#141516', roughness: 0.12, metalness: 0.2 },
];
for (const m of FALLBACKS) if (!materialDefs.get(m.id)) registerMaterial(m);

// ---------------------------------------------------------------------------
// Helpers

/** The running app (set in init); undefined before start-up, e.g. for early library thumbnails. */
let appRef: App | null = null;

function planOrUndefined(): PlanData | undefined {
  return appRef?.store.data;
}

const findObj = (d: PlanData, id: string): PlacedObject | undefined => d.objects.find((o) => o.id === id);

function catalogHay(o: PlacedObject): { hay: string; category: string } | null {
  const it = catalog.get(o.catalogId);
  if (!it) return null;
  return { hay: `${it.id} ${it.name} ${(it.keywords ?? []).join(' ')}`.toLowerCase(), category: it.category.toLowerCase() };
}

/** Undercounter appliances (dishwashers, beverage fridges...) get a countertop beside a run. */
function isUndercounter(o: PlacedObject): boolean {
  if (isCabinet(o) || o.height > 36) return false;
  const c = catalogHay(o);
  return !!c && /dishwasher|under-?counter|under counter|wine (fridge|cooler)|beverage (center|fridge|cooler)|trash compactor|ice maker/.test(c.hay);
}

/** Appliances clip countertop overhangs (ranges, refrigerators). */
function isAppliance(o: PlacedObject): boolean {
  const c = catalogHay(o);
  return !!c && c.category.startsWith('appliances');
}

/** Wall outline polygons on a level (via the run environment). */
function snapEnvFor(plan: PlanData, levelId: string, ignore?: Set<string>): SnapEnv {
  const env = runEnv(plan, levelId);
  return { objects: plan.objects.filter((o) => o.levelId === levelId), walls: env.walls.map((w) => w.poly), settings: plan.settings, ignore };
}

// Countertop runs, cached per plan revision and level.
let runCache: { rev: number; data: PlanData; levels: Map<string, CounterRun[]> } | null = null;

export function runsFor(app: App, levelId: string): CounterRun[] {
  const rev = app.store.revision;
  const data = app.store.data;
  if (!runCache || runCache.rev !== rev || runCache.data !== data) runCache = { rev, data, levels: new Map() };
  let r = runCache.levels.get(levelId);
  if (!r) {
    try {
      r = computeRuns(runEnv(data, levelId, isUndercounter, isAppliance));
    } catch (err) {
      console.error('Countertop runs failed', err);
      r = [];
    }
    runCache.levels.set(levelId, r);
  }
  return r;
}

// Wall outlines per level for the running app, cached per plan revision (models ask for every cabinet).
let wallCache: { rev: number; data: PlanData; levels: Map<string, Vec2[][]> } | null = null;

function cachedSnapEnv(plan: PlanData, levelId: string): SnapEnv {
  if (!appRef || appRef.store.data !== plan) return snapEnvFor(plan, levelId);
  const rev = appRef.store.revision;
  if (!wallCache || wallCache.rev !== rev || wallCache.data !== plan) wallCache = { rev, data: plan, levels: new Map() };
  let walls = wallCache.levels.get(levelId);
  if (!walls) {
    walls = runEnv(plan, levelId).walls.map((w) => w.poly);
    wallCache.levels.set(levelId, walls);
  }
  return { objects: plan.objects.filter((o) => o.levelId === levelId), walls, settings: plan.settings };
}

/** Which ends of a cabinet are exposed (no cabinet of its tier or wall against them), in model (unmirrored) terms. */
function exposureOf(plan: PlanData, o: PlacedObject): Exposure {
  const c = sideContacts(o, cachedSnapEnv(plan, o.levelId), 0.3);
  const left = !c.left;
  const right = !c.right;
  return o.mirrored ? { left: right, right: left } : { left, right };
}

// ---------------------------------------------------------------------------
// Placement (shared by the Cabinets tools and library placement)

/** Finish a newly placed cabinet: fit under the ceiling, orient corner/end cabinets, snap to neighbours. */
function finishPlacement(plan: PlanData, o: PlacedObject, tol: number): void {
  const k = kindOf(o);
  if (!k) return;
  const level = plan.levels.find((l) => l.id === o.levelId);
  if (level && o.elevation + o.height > level.height) o.height = Math.max(12, Math.round((level.height - o.elevation) * 100) / 100);
  const env = snapEnvFor(plan, o.levelId);
  if (k.type === 'corner' || k.type === 'end' || k.type === 'shelf-end') {
    const c = sideContacts(o, env, tol + 4);
    // Corner cabinets go into the corner (wall on the attached side); end cabinets end a run (cabinet on the attached side).
    const want = k.type === 'corner' ? 'wall' : 'object';
    if (c.right === want && c.left !== want) o.mirrored = true;
    else if (c.left === want) delete o.mirrored;
  }
  const p = snapCabinet(o, env, { tol, push: true });
  o.x = p.x;
  o.y = p.y;
}

// ---------------------------------------------------------------------------
// Catalog items

const SLOTS: Record<Slot, string> = { ...BUILTIN_DEFAULTS.mat };

function makeItem(k: KindSpec): CatalogItem {
  return {
    id: k.id,
    name: k.name,
    category: k.category,
    width: k.width,
    depth: k.depth,
    height: k.height,
    elevation: k.elevation,
    mount: 'floor',
    layer: 'cabinets',
    slots: { ...SLOTS, sink: k.family === 'vanity' ? 'porcelain-white' : SLOTS.sink },
    defaultProps: { _place: true, ...(k.defaultProps ?? {}) },
    keywords: [...k.keywords, 'cabinet', 'cabinets'],
    symbol(d, o, local) {
      drawCabinetSymbol(d, planOrUndefined(), o, local);
    },
    model(o) {
      const plan = planOrUndefined();
      const exposure = plan && o.levelId ? exposureOf(plan, o) : undefined;
      return cabinetModel({ plan, o, exposure }, (slot) => getMaterial(plan ? materialOf(plan, o, slot as Slot) : slotDefault(undefined, o, slot as Slot)));
    },
  };
}

for (const k of KINDS) registerCatalogItem(makeItem(k));

// ---------------------------------------------------------------------------
// 2D: countertops (under the symbols) and labels (over them)

registerDrawer({
  id: 'cabinet-countertops',
  order: 49,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const runs = runsFor(app, level.id);
    d.with({ layer: 'cabinets' }, () => {
      for (const r of runs) {
        for (const s of r.shapes) {
          d.polygon(s.outer, { fill: 'rgba(236,232,224,0.55)', stroke: { color: INK, width: 1.15 } });
          for (const h of s.holes) d.polygon(h, { stroke: { color: INK, width: 0.6 } });
        }
        for (const sp of r.splashes) {
          const a = sub(sp.a, scale(sp.n, sp.thickness));
          const b = sub(sp.b, scale(sp.n, sp.thickness));
          d.line(a, b, { color: INK, width: 0.7 });
        }
      }
    });
  },
});

/**
 * Where a cabinet's label goes (local coordinates) and its text size: base
 * cabinets near the front (clear of sinks and the wall cabinet above), wall
 * cabinets toward the wall, islands in the seating overhang.
 */
function labelSpot(o: PlacedObject): { local: Vec2; size: number; bg?: boolean } {
  const k = kindOf(o)!;
  const w2 = o.width / 2;
  const d2 = o.depth / 2;
  const size = Math.max(2.6, Math.min(4.2, Math.min(o.width, o.depth) * 0.2));
  const front = (s: number): { local: Vec2; size: number } => ({ local: { x: 0, y: d2 - s * 0.62 - 0.9 }, size: s });
  switch (k.type) {
    case 'wall-corner':
    case 'end':
    case 'shelf-end': {
      const s = Math.min(size, 3);
      return { local: labelPoint(localFootprint(o).pts), size: s };
    }
    case 'corner': {
      if (cornerTypeOf(o) === 'blind') {
        const blind = Math.min(cornerLeg(o), o.width - 9);
        return { local: { x: -w2 + blind + (o.width - blind) / 2, y: d2 - size * 0.62 - 0.9 }, size };
      }
      const L = cornerLeg(o);
      return { local: { x: -w2 + L / 2, y: d2 - size * 0.62 - 1.5 }, size };
    }
    case 'island': {
      const seat = seatingOf(o);
      return seat >= 7 ? { local: { x: 0, y: -d2 + seat / 2 }, size } : front(size);
    }
    case 'vanity-double':
      return { local: { x: 0, y: 0 }, size: Math.min(size, 3.4) };
    case 'sink':
      return { local: { x: 0, y: d2 - 4.5 }, size: Math.min(size, 3.2), bg: true };
    case 'vanity': {
      const s = sinkLayout(o);
      const bw = s?.bowls[0]?.w ?? 0;
      const free = (o.width - bw) / 2;
      if (s && free >= 7) return { local: { x: bw / 2 + free / 2, y: 0 }, size: Math.min(size, 3) };
      return { local: { x: 0, y: d2 - 2.5 }, size: Math.min(size, 3), bg: !!s };
    }
  }
  if (k.family === 'wall') return { local: { x: 0, y: -d2 + o.depth * 0.42 }, size: Math.min(size, 3) };
  if (k.family === 'tall') return { local: { x: 0, y: 0 }, size };
  return front(size);
}

registerDrawer({
  id: 'cabinet-labels',
  order: 52,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const o of app.store.objectsOn(level.id)) {
      const k = kindOf(o);
      if (!k || o.label) continue;
      const text = autoLabel(o);
      if (!text) continue;
      const spot = labelSpot(o);
      const at = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored)(spot.local);
      let angle = o.rotation;
      while (angle > Math.PI / 2 + 1e-6) angle -= Math.PI;
      while (angle < -Math.PI / 2 + 1e-6) angle += Math.PI;
      d.with({ layer: 'cabinet-labels', ref: { type: 'object', id: o.id }, pick: 2 }, () => {
        d.text(at, text, {
          size: spot.size,
          color: k.family === 'wall' ? '#5b574e' : INK,
          angle,
          italic: k.family === 'wall',
          bg: spot.bg ? 'rgba(255,255,255,0.78)' : undefined,
        });
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D: countertops, backsplashes, walk-through blockers

registerBuilder3D({
  id: 'countertops',
  order: 52,
  build(ctx) {
    const app = ctx.app;
    for (const level of ctx.plan.levels) {
      const elev = ctx.elevation(level.id);
      for (const r of runsFor(app, level.id)) {
        const ref = { type: 'object', id: r.rep };
        const surface = `${r.rep}:countertop-run`;
        const mat = ctx.mat(surface, r.material);
        const y0 = elev + r.bottom;
        const y1 = y0 + r.thickness;
        for (const s of r.shapes) ctx.prism(s.outer, y0, y1, mat, { layer: 'cabinets', ref, levelId: level.id, surface }, s.holes);
        const sSurface = `${r.rep}:backsplash-run`;
        const smat = ctx.mat(sSurface, r.splashMaterial);
        for (const sp of r.splashes) {
          const poly = [sp.a, sp.b, sub(sp.b, scale(sp.n, sp.thickness)), sub(sp.a, scale(sp.n, sp.thickness))];
          ctx.prism(poly, y1, y1 + sp.height, smat, { layer: 'cabinets', ref, levelId: level.id, surface: sSurface });
        }
      }
      // Cabinets block walking (islands, runs, tall cabinets).
      for (const o of ctx.store.objectsOn(level.id)) {
        const k = kindOf(o);
        if (!k || k.family === 'wall') continue;
        const pts = planFootprint(o).pts;
        for (let i = 0; i < pts.length; i++) {
          ctx.addBlocker({ a: pts[i], b: pts[(i + 1) % pts.length], thickness: 1, y0: elev + o.elevation, y1: elev + o.elevation + o.height + 2 });
        }
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Snap points: cabinet corners (for dimensions, walls and other point snaps)

registerSnapPoints({
  id: 'cabinets',
  points: (app, levelId) => cabinetCorners(app.store.data.objects, levelId),
});

// ---------------------------------------------------------------------------
// Normalizer: library-placed cabinets snap; painted countertops/backsplashes apply to the whole run

registerNormalizer((d) => {
  const runKeys = Object.keys(d.materials).filter((k) => k.endsWith(':countertop-run') || k.endsWith(':backsplash-run'));
  for (const key of runKeys) {
    const value = d.materials[key];
    delete d.materials[key];
    const slot: Slot = key.endsWith(':countertop-run') ? 'countertop' : 'backsplash';
    const id = key.slice(0, key.length - (slot === 'countertop' ? ':countertop-run' : ':backsplash-run').length);
    const o = findObj(d, id);
    if (!o) continue;
    const group = runGroups(d, o.levelId, isUndercounter).find((g) => g.includes(id)) ?? [id];
    for (const mid of group) {
      const m = findObj(d, mid);
      if (!m) continue;
      setMat(d, m, slot, value);
    }
  }
  for (const o of d.objects) {
    const p = o.props as CabinetProps | undefined;
    if (!p?._place) continue;
    delete p._place;
    if (!isCabinet(o)) continue;
    try {
      finishPlacement(d, o, 4);
    } catch (err) {
      console.error('Cabinet placement failed', err);
    }
  }
});

registerMigration((d) => {
  const s = d.settings.cabinets;
  if (s !== undefined && (typeof s !== 'object' || s === null)) delete d.settings.cabinets;
  for (const o of d.objects) {
    const p = o.props as CabinetProps | undefined;
    if (p && '_place' in p) delete p._place;
  }
});

/** Set a slot's material on a cabinet (and drop a painted override that would hide it). */
function setMat(d: PlanData, o: PlacedObject, slot: Slot, value: string | null): void {
  const props = (o.props ??= {}) as CabinetProps;
  const mat = { ...(props.mat ?? {}) };
  if (value) mat[slot] = value;
  else delete mat[slot];
  if (Object.keys(mat).length) props.mat = mat;
  else delete props.mat;
  delete d.materials[`${o.id}:${slot}`];
}

// ---------------------------------------------------------------------------
// Dragging cabinets: snap sides to neighbours and backs to walls

function cabinetDrag(app: App, id: string, start: Vec2): DragSession | null {
  const o0 = app.store.object(id);
  if (!o0) return null;
  const c0 = { x: o0.x, y: o0.y };
  const env = snapEnvFor(app.store.data, o0.levelId, new Set([id]));
  env.objects = env.objects.map((o) => clone(o));
  const grid = Number(app.prefs.get('grid')) || 1;
  return {
    move(p, e) {
      const o = findObj(app.store.data, id);
      if (!o) return;
      const raw = sub(p, start);
      const delta = { x: Math.round(raw.x / grid) * grid, y: Math.round(raw.y / grid) * grid };
      const cand: PlacedObject = { ...o, x: c0.x + delta.x, y: c0.y + delta.y };
      let c: Vec2 = { x: cand.x, y: cand.y };
      if (!e.shift) {
        const tol = Math.max(2, Math.min(8, 10 / Math.max(app.editor.zoom, 0.05)));
        c = snapCabinet(cand, env, { tol, alignY: true });
      }
      o.x = c.x;
      o.y = c.y;
    },
  };
}

// ---------------------------------------------------------------------------
// Properties

type Edit = (fn: (o: PlacedObject, d: PlanData) => void) => void;

function editor(app: App, id: string): Edit {
  return (fn) =>
    app.store.commit((d) => {
      const o = findObj(d, id);
      if (o) fn(o, d);
    });
}

function setProp<K extends keyof CabinetProps>(o: PlacedObject, key: K, value: CabinetProps[K] | undefined): void {
  const props = (o.props ??= {}) as CabinetProps;
  if (value === undefined) delete props[key];
  else props[key] = value;
}

/** The value an option would have without the cabinet's own setting (kind, plan or built-in default). */
function inherited<K extends 'toeKick' | 'crown'>(plan: PlanData, o: PlacedObject, key: K): NonNullable<CabinetProps[K]> {
  return opt(plan, { ...o, props: { ...(o.props ?? {}), [key]: undefined } }, key);
}

/** Resize keeping the back corner on the attached (local -x) side in place. */
function resizeAnchored(o: PlacedObject, w: number, d: number): void {
  const f0 = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const corner = f0({ x: -o.width / 2, y: -o.depth / 2 });
  const f1 = frame({ x: 0, y: 0 }, o.rotation, !!o.mirrored);
  const off = f1({ x: -w / 2, y: -d / 2 });
  o.x = Math.round((corner.x - off.x) * 1000) / 1000;
  o.y = Math.round((corner.y - off.y) * 1000) / 1000;
  o.width = w;
  o.depth = d;
}

/** Change width keeping the side that touches a neighbour or wall in place. */
function setWidth(d: PlanData, o: PlacedObject, w: number): void {
  const env = snapEnvFor(d, o.levelId);
  const c = sideContacts(o, env, 0.3);
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  // In plan terms "left" is local -x; with mirroring the model flips but the footprint box does not.
  const anchorRight = !!c.right && !c.left;
  const shift = ((w - o.width) / 2) * (anchorRight ? -1 : 1);
  const p = add({ x: o.x, y: o.y }, scale(ux, shift));
  o.x = Math.round(p.x * 1000) / 1000;
  o.y = Math.round(p.y * 1000) / 1000;
  o.width = w;
}

const FAMILY_GROUPS: Record<string, string[]> = {
  base: KINDS.filter((k) => k.family === 'base').map((k) => k.id),
  wall: KINDS.filter((k) => k.family === 'wall').map((k) => k.id),
  tall: KINDS.filter((k) => k.family === 'tall').map((k) => k.id),
  vanity: KINDS.filter((k) => k.family === 'vanity' || k.type === 'linen').map((k) => k.id),
  island: ['cab-island', ...KINDS.filter((k) => k.family === 'base').map((k) => k.id)],
};

function familyChoices(k: KindSpec): string[] {
  return FAMILY_GROUPS[k.family] ?? [k.id];
}

/** Switch a cabinet to another kind (keeps its width where sensible, style and finish). */
function changeKind(o: PlacedObject, next: KindSpec): void {
  const prev = kindOf(o);
  const props = (o.props ??= {}) as CabinetProps;
  for (const [key, val] of Object.entries(prev?.defaultProps ?? {})) {
    if ((props as Record<string, unknown>)[key] === val) delete (props as Record<string, unknown>)[key];
  }
  for (const [key, val] of Object.entries(next.defaultProps ?? {})) {
    if ((props as Record<string, unknown>)[key] === undefined) (props as Record<string, unknown>)[key] = val;
  }
  o.catalogId = next.id;
  const square = next.type === 'corner' || next.type === 'wall-corner' || prev?.type === 'corner' || prev?.type === 'wall-corner';
  if (square || prev?.family !== next.family || o.width < Math.min(...next.widths) || o.width > Math.max(...next.widths)) o.width = next.width;
  o.depth = next.depth;
  o.height = next.height;
  o.elevation = next.elevation ?? 0;
}

function lengthOptions(values: number[], current: number): { value: string; label: string }[] {
  const out = values.map((v) => ({ value: String(v), label: formatLength(v) }));
  if (!values.some((v) => Math.abs(v - current) < 0.01)) out.push({ value: String(current), label: `${formatLength(current)} (custom)` });
  return out;
}

function defaultLabel<T extends string>(list: { value: T; label: string }[], v: T): string {
  return `Default (${labelOfOption(list, v).replace(/ \(.*\)$/, '')})`;
}

function cabinetSections(app: App, o: PlacedObject): PropSection[] {
  const k = kindOf(o)!;
  const plan = app.store.data;
  const edit = editor(app, o.id);
  const p = propsOf(o);
  const sections: PropSection[] = [];
  const defaults = plan.settings.cabinets ?? {};

  // ---- Cabinet
  const f: Field[] = [];
  f.push({ kind: 'info', label: 'Auto label', value: o.label ? `${autoLabel(o)} (the Label above overrides it)` : autoLabel(o) });
  const choices = familyChoices(k);
  if (choices.length > 1) {
    f.push({
      kind: 'select',
      label: 'Cabinet type',
      value: k.id,
      options: choices.map((id) => ({ value: id, label: kindById(id)!.name })),
      set: (v) => {
        const next = kindById(v);
        if (next && next.id !== k.id) edit((x) => changeKind(x, next));
      },
    });
  }
  f.push({
    kind: 'select',
    label: 'Standard width',
    value: String(o.width),
    options: lengthOptions(k.widths, o.width),
    set: (v) => edit((x, d) => setWidth(d, x, Number(v))),
  });
  if (k.heights) {
    f.push({
      kind: 'select',
      label: 'Standard height',
      value: String(o.height),
      options: lengthOptions(k.heights, o.height),
      set: (v) => edit((x) => (x.height = Number(v))),
    });
  }
  if (k.type === 'corner') {
    f.push({
      kind: 'select',
      label: 'Corner type',
      value: p.cornerType ?? 'lazy-susan',
      options: [
        { value: 'lazy-susan', label: 'Lazy Susan (L-shaped)' },
        { value: 'blind', label: 'Blind corner' },
      ],
      set: (v) =>
        edit((x) => {
          setProp(x, 'cornerType', v as CabinetProps['cornerType']);
          // Keep the corner (back, attached side) where it is.
          if (v === 'blind') resizeAnchored(x, Math.max(x.width, 42), 24);
          else resizeAnchored(x, 36, 36);
        }),
    });
  }
  if (k.type === 'sink') {
    f.push({
      kind: 'select',
      label: 'Sink',
      value: p.sink ?? 'double',
      options: [
        { value: 'single', label: 'Single bowl (drop-in)' },
        { value: 'double', label: 'Double bowl (drop-in)' },
        { value: 'undermount', label: 'Undermount' },
        { value: 'farmhouse', label: 'Farmhouse (apron front)' },
        { value: 'none', label: 'None' },
      ],
      set: (v) => edit((x) => setProp(x, 'sink', v as CabinetProps['sink'])),
    });
  }
  if (k.family === 'vanity') {
    f.push({
      kind: 'select',
      label: k.type === 'vanity-double' ? 'Sinks' : 'Sink',
      value: p.vanitySink ?? 'undermount',
      options: [
        { value: 'undermount', label: 'Undermount oval' },
        { value: 'integrated', label: 'Integrated top' },
        { value: 'vessel', label: 'Vessel bowl' },
        { value: 'none', label: 'None' },
      ],
      set: (v) => edit((x) => setProp(x, 'vanitySink', v as CabinetProps['vanitySink'])),
    });
  }
  if (k.type === 'island') {
    f.push({
      kind: 'select',
      label: 'In the top',
      value: p.fixture ?? 'none',
      options: [
        { value: 'none', label: 'Nothing (prep / seating)' },
        { value: 'sink', label: 'Sink' },
        { value: 'cooktop', label: 'Cooktop' },
      ],
      set: (v) => edit((x) => setProp(x, 'fixture', v as CabinetProps['fixture'])),
    });
    if (p.fixture === 'sink') {
      f.push({
        kind: 'select',
        label: 'Sink',
        value: p.sink && p.sink !== 'farmhouse' && p.sink !== 'none' ? p.sink : 'undermount',
        options: [
          { value: 'undermount', label: 'Undermount' },
          { value: 'single', label: 'Single bowl (drop-in)' },
          { value: 'double', label: 'Double bowl (drop-in)' },
        ],
        set: (v) => edit((x) => setProp(x, 'sink', v as CabinetProps['sink'])),
      });
    }
    f.push({ kind: 'length', label: 'Seating overhang', value: seatingOf(o), min: 0, max: Math.max(0, o.depth - 12), set: (v) => edit((x) => setProp(x, 'seating', Math.max(0, v))) });
  }
  if (sinkLayout(o)) f.push({ kind: 'checkbox', label: 'Faucet', value: p.faucet !== false, set: (v) => edit((x) => setProp(x, 'faucet', v ? undefined : false)) });
  if (k.type === 'wall-microwave') f.push({ kind: 'checkbox', label: 'Over-the-range microwave', value: p.microwave !== false, set: (v) => edit((x) => setProp(x, 'microwave', v)) });
  if (k.type === 'fridge') f.push({ kind: 'length', label: 'Panel thickness', value: p.panel ?? 1.5, min: 0.5, max: 3, set: (v) => edit((x) => setProp(x, 'panel', v)) });
  if (k.family !== 'wall' && k.type !== 'fridge') {
    f.push({ kind: 'checkbox', label: 'Toe kick', value: opt(plan, o, 'toeKick'), set: (v) => edit((x) => setProp(x, 'toeKick', v === inherited(plan, x, 'toeKick') ? undefined : v)) });
  }
  if (k.family === 'wall' || k.family === 'tall') {
    f.push({ kind: 'checkbox', label: 'Crown molding', value: opt(plan, o, 'crown'), set: (v) => edit((x) => setProp(x, 'crown', v === inherited(plan, x, 'crown') ? undefined : v)) });
  }
  if (k.family === 'wall') f.push({ kind: 'checkbox', label: 'Light rail', value: !!p.lightRail, set: (v) => edit((x) => setProp(x, 'lightRail', v || undefined)) });
  sections.push({ title: 'Cabinet', order: 1, fields: f });

  // ---- Doors & drawers
  const fixedOpen = k.type === 'shelf-end' || k.type === 'wall-open';
  const df: Field[] = [];
  if (fixedOpen) df.push({ kind: 'info', label: 'Front', value: 'Open shelves' });
  else {
    df.push({
      kind: 'select',
      label: 'Door style',
      value: p.doorStyle ?? '',
      options: [{ value: '', label: defaultLabel(DOOR_STYLES, kindOf(o)?.defaultProps?.doorStyle ?? defaults.doorStyle ?? BUILTIN_DEFAULTS.doorStyle) }, ...DOOR_STYLES],
      set: (v) => edit((x) => setProp(x, 'doorStyle', (v || undefined) as DoorStyle | undefined)),
    });
    if (k.type !== 'drawer' && k.type !== 'corner') {
      df.push({
        kind: 'select',
        label: 'Doors',
        value: String(p.doors ?? 'auto'),
        options: [
          { value: 'auto', label: 'Auto (2 from 24" wide)' },
          { value: '1', label: 'One door' },
          { value: '2', label: 'Two doors' },
        ],
        set: (v) => edit((x) => setProp(x, 'doors', v === 'auto' ? undefined : (Number(v) as 1 | 2))),
      });
    }
    const openingW = k.type === 'fridge' ? o.width - 3 : o.width;
    if (doorCount(o, openingW) === 1 && k.type !== 'corner' && k.type !== 'end' && k.type !== 'drawer') {
      df.push({
        kind: 'select',
        label: 'Hinge side',
        value: p.hinge ?? 'right',
        options: [
          { value: 'left', label: 'Left' },
          { value: 'right', label: 'Right' },
        ],
        set: (v) => edit((x) => setProp(x, 'hinge', v as 'left' | 'right')),
      });
    }
    if (k.type === 'base' || k.type === 'drawer' || k.type === 'island') {
      df.push({
        kind: 'number',
        label: 'Drawers',
        value: drawersOf(o),
        min: k.type === 'drawer' ? 1 : 0,
        max: 4,
        step: 1,
        set: (v) =>
          edit((x) => {
            const n = Math.max(k.type === 'drawer' ? 1 : 0, Math.min(4, Math.round(v)));
            setProp(x, 'drawers', n === drawersOf({ ...x, props: { ...(x.props ?? {}), drawers: undefined } }) ? undefined : n);
          }),
      });
    }
    df.push({
      kind: 'select',
      label: 'Hardware',
      value: p.hardware ?? '',
      options: [{ value: '', label: defaultLabel(HARDWARE, defaults.hardware ?? BUILTIN_DEFAULTS.hardware) }, ...HARDWARE],
      set: (v) => edit((x) => setProp(x, 'hardware', (v || undefined) as Hardware | undefined)),
    });
    if (opt(plan, o, 'hardware') !== 'none') {
      const cur = p.mat?.hardware ?? '';
      df.push({
        kind: 'select',
        label: 'Hardware finish',
        value: cur,
        options: [
          { value: '', label: `Default (${materialName(defaults.mat?.hardware ?? BUILTIN_DEFAULTS.mat.hardware)})` },
          ...HARDWARE_FINISHES,
          ...(cur && !HARDWARE_FINISHES.some((h) => h.value === cur) ? [{ value: cur, label: materialName(cur) }] : []),
        ],
        set: (v) => edit((x, d) => setMat(d, x, 'hardware', v || null)),
      });
    }
  }
  sections.push({ title: 'Doors & Drawers', order: 2, fields: df });

  // ---- Countertop & backsplash
  if (hasCounterFamily(k)) {
    const cf: Field[] = [];
    const on = hasCountertop(plan, o);
    cf.push({ kind: 'checkbox', label: 'Countertop', value: on, set: (v) => edit((x) => setProp(x, 'countertop', v ? undefined : false)) });
    if (on) {
      const run = runOf(runsFor(app, o.levelId), o.id);
      const runIds = run?.members ?? [o.id];
      const forRun = (fn: (m: PlacedObject, d: PlanData) => void): void =>
        app.store.commit((d) => {
          for (const id of runIds) {
            const m = findObj(d, id);
            if (m) fn(m, d);
          }
        });
      if (run && run.members.length > 1) {
        cf.push({ kind: 'info', label: 'Run', value: `${run.members.length} cabinets, ${formatArea(run.area)}` });
      } else if (run) cf.push({ kind: 'info', label: 'Area', value: formatArea(run.area) });
      cf.push({
        kind: 'material',
        label: runIds.length > 1 ? 'Material (whole run)' : 'Material',
        value: p.mat?.countertop ?? plan.materials[`${o.id}:countertop`] ?? null,
        set: (v) => forRun((m, d) => setMat(d, m, 'countertop', v)),
      });
      cf.push({
        kind: 'length',
        label: 'Thickness',
        value: opt(plan, o, 'counterThickness'),
        min: 0.5,
        max: 6,
        set: (v) => forRun((m) => setProp(m, 'counterThickness', v)),
      });
      cf.push({ kind: 'length', label: 'Overhang', value: opt(plan, o, 'overhang'), min: 0, max: 24, set: (v) => edit((x) => setProp(x, 'overhang', v)) });
      cf.push({
        kind: 'select',
        label: 'Backsplash',
        value: p.backsplash ?? '',
        options: [{ value: '', label: defaultLabel(BACKSPLASH, defaults.backsplash ?? BUILTIN_DEFAULTS.backsplash) }, ...BACKSPLASH],
        set: (v) => forRun((m) => setProp(m, 'backsplash', (v || undefined) as Backsplash | undefined)),
      });
      if (opt(plan, o, 'backsplash') !== 'none') {
        cf.push({
          kind: 'material',
          label: runIds.length > 1 ? 'Backsplash material (run)' : 'Backsplash material',
          value: p.mat?.backsplash ?? plan.materials[`${o.id}:backsplash`] ?? null,
          set: (v) => forRun((m, d) => setMat(d, m, 'backsplash', v)),
        });
      }
    }
    sections.push({ title: 'Countertop & Backsplash', order: 3, fields: cf });
  }

  // ---- Finish
  const ff: Field[] = [
    {
      kind: 'material',
      label: 'Cabinet finish',
      value: p.mat?.door ?? plan.materials[`${o.id}:door`] ?? null,
      set: (v) =>
        edit((x, d) => {
          setMat(d, x, 'door', v);
          setMat(d, x, 'box', v);
        }),
    },
    {
      kind: 'button',
      label: 'Apply style & finish to all cabinets',
      run: () => {
        const src = clone(o);
        app.store.commit((d) => {
          for (const m of d.objects) {
            if (m.id === src.id || !isCabinet(m)) continue;
            const sp = propsOf(src);
            const fixed = kindOf(m)?.type === 'shelf-end' || kindOf(m)?.type === 'wall-open';
            if (!fixed) setProp(m, 'doorStyle', sp.doorStyle);
            setProp(m, 'hardware', sp.hardware);
            for (const slot of ['door', 'box', 'hardware'] as Slot[]) setMat(d, m, slot, sp.mat?.[slot] ?? d.materials[`${src.id}:${slot}`] ?? null);
          }
        });
        app.ui.toast('Style and finish applied to every cabinet.', 'success');
      },
    },
  ];
  sections.push({ title: 'Finish', order: 4, fields: ff });
  return sections;
}

function materialName(id: string): string {
  return materialDefs.get(id)?.name ?? id;
}

registerProps({
  id: 'cabinets',
  type: 'object',
  order: 1,
  sections(app, ref) {
    const o = app.store.object(ref.id);
    if (!o || !isCabinet(o)) return null;
    return cabinetSections(app, o);
  },
});

// ---------------------------------------------------------------------------
// Tools: Base, Wall, Full Height, Island, Vanity

interface PlaceState {
  itemId: string;
  rotation: number;
  width: number | null;
  preview: PlacedObject | null;
}

const ICONS: Record<string, string> = {
  base: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4.5" width="13" height="8" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 10.5h13M8 4.5v6" stroke="currentColor" stroke-width="0.9"/></svg>',
  wall: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4.5" width="13" height="7" fill="none" stroke="currentColor" stroke-width="1.1" stroke-dasharray="2.2 1.4"/><path d="M1.5 4.5l13 7" stroke="currentColor" stroke-width="0.9"/></svg>',
  tall: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="3.5" y="1.5" width="9" height="13" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M3.5 1.5l9 13M12.5 1.5l-9 13" stroke="currentColor" stroke-width="0.8"/></svg>',
  island: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1" y="3.5" width="14" height="9" rx="0.5" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M2.5 9h11" stroke="currentColor" stroke-width="0.9" stroke-dasharray="1.6 1.2"/></svg>',
  vanity: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4" width="13" height="8.5" fill="none" stroke="currentColor" stroke-width="1.2"/><ellipse cx="8" cy="8.6" rx="3.4" ry="2.3" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
};

function cabinetTool(spec: { id: string; label: string; family: string; items: string[]; key?: string; order: number; icon: string }): Tool {
  const st: PlaceState = { itemId: spec.items[0], rotation: 0, width: null, preview: null };
  const item = (): CatalogItem | undefined => catalog.get(st.itemId);
  const compute = (app: App, p: Vec2): PlacedObject | null => {
    const it = item();
    if (!it) return null;
    const r = placement(app, it, p, st.rotation);
    const o: PlacedObject = { ...r.o };
    if (st.width) o.width = st.width;
    delete (o.props as CabinetProps | undefined)?._place;
    const tol = Math.max(3, Math.min(10, 12 / Math.max(app.editor.zoom, 0.05)));
    finishPlacement(app.store.data, o, tol);
    return o;
  };
  const rotate = (app: App, dir: 1 | -1): void => {
    st.rotation = Math.atan2(Math.sin(st.rotation + (dir * Math.PI) / 2), Math.cos(st.rotation + (dir * Math.PI) / 2));
    if (st.preview) st.preview = compute(app, { x: st.preview.x, y: st.preview.y });
  };
  return {
    id: spec.id,
    label: spec.label,
    group: 'cabinets',
    menu: 'Interior/Cabinets',
    key: spec.key,
    order: spec.order,
    icon: spec.icon,
    cursor: 'copy',
    hint: () => `Click to place a ${item()?.name ?? 'cabinet'}: it backs onto the nearest wall and butts against neighbouring cabinets. R rotates; double-click the Cabinet button for Cabinet Defaults. Esc ends.`,
    activate(app) {
      if (!catalog.get(st.itemId)) st.itemId = spec.items[0];
      st.preview = null;
      app.ui.showPanel('properties');
    },
    deactivate() {
      st.preview = null;
    },
    pointerMove(app, e) {
      st.preview = compute(app, e.p);
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const o = compute(app, e.p);
      if (!o) return;
      const placed: PlacedObject = { ...clone(o), id: newId('obj') };
      app.store.commit((d) => d.objects.push(placed));
      st.preview = compute(app, e.p);
    },
    keyDown(app, e) {
      if (e.key === 'Escape') {
        app.setTool('select');
        return true;
      }
      if ((e.key === 'r' || e.key === 'R') && !e.ctrlKey && !e.metaKey) {
        rotate(app, e.shiftKey ? -1 : 1);
        return true;
      }
      return false;
    },
    overlay(_app, d) {
      const o = st.preview;
      if (!o) return;
      const sub2 = new DrawingBuilder('overlay');
      drawObjectSymbol(sub2, o, catalog.get(o.catalogId));
      for (const p of sub2.prims) {
        p.layer = 'overlay';
        d.add(p);
      }
      const pts = planFootprint(o).pts;
      d.polygon(pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: '#2f7de1', dash: [5, 3] } });
      d.text(labelPoint(pts), autoLabel(o), { px: 11, bold: true, color: '#2f7de1', bg: 'rgba(255,255,255,0.85)' });
    },
    idleProps(app) {
      const it = item();
      const k = kindById(st.itemId);
      if (!it || !k) return null;
      const width = st.width ?? k.width;
      return [
        {
          title: `Place ${spec.label} Cabinet`,
          fields: [
            {
              kind: 'select',
              label: 'Cabinet type',
              value: st.itemId,
              options: spec.items.map((id) => ({ value: id, label: catalog.get(id)?.name ?? id })),
              set: (v) => {
                st.itemId = v;
                st.width = null;
                app.ui.refreshPanels();
              },
            },
            {
              kind: 'select',
              label: 'Width',
              value: String(width),
              options: lengthOptions(k.widths, width),
              set: (v) => {
                st.width = Number(v) === k.width ? null : Number(v);
                app.ui.refreshPanels();
              },
            },
            { kind: 'info', label: 'Size', value: `${formatLength(width)} × ${formatLength(k.depth)} × ${formatLength(k.height)}` },
            { kind: 'button', label: 'Rotate 90° (R)', run: () => rotate(app, 1) },
            { kind: 'button', label: 'Done (Esc)', run: () => app.setTool('select') },
          ],
        },
      ];
    },
  };
}

const famItems = (f: Family | 'bath'): string[] =>
  f === 'bath' ? ['cab-vanity', 'cab-vanity-double', 'cab-linen'] : KINDS.filter((k) => k.family === f).map((k) => k.id);

registerTool(cabinetTool({ id: 'cabinet-base', label: 'Base', family: 'base', items: famItems('base'), key: 'b', order: 1, icon: ICONS.base }));
registerTool(cabinetTool({ id: 'cabinet-wall', label: 'Wall', family: 'wall', items: famItems('wall'), order: 2, icon: ICONS.wall }));
registerTool(cabinetTool({ id: 'cabinet-tall', label: 'Full Height', family: 'tall', items: ['cab-pantry', 'cab-oven', 'cab-fridge', 'cab-linen'], order: 3, icon: ICONS.tall }));
registerTool(cabinetTool({ id: 'cabinet-island', label: 'Island', family: 'island', items: ['cab-island'], order: 4, icon: ICONS.island }));
registerTool(cabinetTool({ id: 'cabinet-vanity', label: 'Vanity', family: 'bath', items: famItems('bath'), order: 5, icon: ICONS.vanity }));

// ---------------------------------------------------------------------------
// Schedule, estimator

registerSchedule({
  id: 'cabinet-schedule',
  title: 'Cabinet Schedule',
  order: 40,
  columns: [
    { key: 'label', label: 'Label' },
    { key: 'type', label: 'Type' },
    { key: 'size', label: 'W × D × H' },
    { key: 'door', label: 'Door Style' },
    { key: 'finish', label: 'Finish' },
    { key: 'qty', label: 'Qty', align: 'right' },
  ],
  rows: (app) => scheduleRows(app.store.data, formatLength, materialName).map((r) => ({ ...r })),
});

registerEstimator({
  id: 'cabinets',
  estimate(app) {
    const runs = app.store.data.levels.flatMap((l) => runsFor(app, l.id));
    return estimateLines(app.store.data, runs, materialName);
  },
});

// ---------------------------------------------------------------------------
// Defaults (Default Settings > Cabinets) and commands

function defaultsFields(app: App): Field[] {
  const s = app.store.data.settings.cabinets ?? {};
  const set = (fn: (c: CabinetDefaults) => void): void =>
    app.store.commit((d) => {
      const c: CabinetDefaults = { ...(d.settings.cabinets ?? {}) };
      fn(c);
      d.settings.cabinets = c;
    });
  const setMatDefault = (slot: Slot, v: string | null): void =>
    set((c) => {
      const mat = { ...(c.mat ?? {}) };
      if (v) mat[slot] = v;
      else delete mat[slot];
      c.mat = mat;
    });
  return [
    { kind: 'select', label: 'Door style', value: s.doorStyle ?? BUILTIN_DEFAULTS.doorStyle, options: DOOR_STYLES.filter((x) => x.value !== 'open'), set: (v) => set((c) => (c.doorStyle = v as DoorStyle)) },
    { kind: 'select', label: 'Hardware', value: s.hardware ?? BUILTIN_DEFAULTS.hardware, options: HARDWARE, set: (v) => set((c) => (c.hardware = v as Hardware)) },
    {
      kind: 'select',
      label: 'Hardware finish',
      value: s.mat?.hardware ?? BUILTIN_DEFAULTS.mat.hardware,
      options: HARDWARE_FINISHES,
      set: (v) => setMatDefault('hardware', v),
    },
    {
      kind: 'material',
      label: 'Cabinet finish',
      value: s.mat?.door ?? null,
      set: (v) =>
        set((c) => {
          const mat = { ...(c.mat ?? {}) };
          if (v) {
            mat.door = v;
            mat.box = v;
          } else {
            delete mat.door;
            delete mat.box;
          }
          c.mat = mat;
        }),
    },
    { kind: 'material', label: 'Countertop', value: s.mat?.countertop ?? null, set: (v) => setMatDefault('countertop', v) },
    { kind: 'length', label: 'Countertop thickness', value: s.counterThickness ?? BUILTIN_DEFAULTS.counterThickness, min: 0.5, max: 6, set: (v) => set((c) => (c.counterThickness = v)) },
    { kind: 'length', label: 'Countertop overhang', value: s.overhang ?? BUILTIN_DEFAULTS.overhang, min: 0, max: 6, set: (v) => set((c) => (c.overhang = v)) },
    { kind: 'select', label: 'Backsplash', value: s.backsplash ?? BUILTIN_DEFAULTS.backsplash, options: BACKSPLASH, set: (v) => set((c) => (c.backsplash = v as Backsplash)) },
    { kind: 'material', label: 'Backsplash material', value: s.mat?.backsplash ?? null, set: (v) => setMatDefault('backsplash', v) },
    { kind: 'checkbox', label: 'Toe kick', value: s.toeKick ?? BUILTIN_DEFAULTS.toeKick, set: (v) => set((c) => (c.toeKick = v)) },
    { kind: 'checkbox', label: 'Crown molding on wall & tall cabinets', value: s.crown ?? BUILTIN_DEFAULTS.crown, set: (v) => set((c) => (c.crown = v)) },
  ];
}

registerDefaultsSection({ id: 'cabinets', title: 'Cabinets', order: 60, fields: defaultsFields });

registerCommand({
  id: 'cabinets.defaults',
  label: 'Cabinet Defaults…',
  menu: 'Interior/Cabinets',
  order: 20,
  separator: true,
  run: (app) => {
    void app.ui.dialog({
      title: 'Cabinet Defaults',
      width: '460px',
      body: (el) => {
        const p = document.createElement('p');
        p.className = 'muted';
        p.textContent = 'Cabinets use these unless their own properties override them. Saved with the plan.';
        el.append(p);
        const host = document.createElement('div');
        el.append(host);
        const render = (): void => {
          host.replaceChildren();
          app.ui.renderFields(host, defaultsFields(app));
        };
        render();
        host.addEventListener('change', () => setTimeout(() => host.isConnected && render(), 0));
      },
      buttons: [{ id: 'ok', label: 'Close', primary: true }],
    });
  },
});

registerCommand({
  id: 'cabinets.schedule',
  label: 'Cabinet Schedule…',
  menu: 'Interior/Cabinets',
  order: 21,
  run: (app) => {
    const rows = scheduleRows(app.store.data, formatLength, materialName);
    void app.ui.dialog({
      title: 'Cabinet Schedule',
      width: '720px',
      body: (el) => {
        if (!rows.length) {
          el.append(Object.assign(document.createElement('p'), { className: 'muted', textContent: 'There are no cabinets in this plan yet.' }));
          return;
        }
        const table = document.createElement('table');
        table.className = 'cab-schedule';
        const head = document.createElement('tr');
        for (const h of ['Label', 'Type', 'W × D × H', 'Door Style', 'Finish', 'Qty']) head.append(Object.assign(document.createElement('th'), { textContent: h }));
        table.append(head);
        for (const r of rows) {
          const tr = document.createElement('tr');
          for (const v of [r.label, r.type, r.size, r.door, r.finish, String(r.qty)]) tr.append(Object.assign(document.createElement('td'), { textContent: v }));
          table.append(tr);
        }
        const total = rows.reduce((s, r) => s + r.qty, 0);
        const foot = document.createElement('tr');
        foot.className = 'total';
        foot.append(Object.assign(document.createElement('td'), { textContent: 'Total', colSpan: 5 }), Object.assign(document.createElement('td'), { textContent: String(total) }));
        table.append(foot);
        el.append(table);
      },
      buttons: [{ id: 'ok', label: 'Close', primary: true }],
    });
  },
});

registerCommand({
  id: 'cabinets.library',
  label: 'Cabinet Library',
  menu: 'Interior/Cabinets',
  order: 22,
  run: (app) => app.ui.showPanel('library'),
});

// ---------------------------------------------------------------------------
// Feature start-up: cabinet snapping while dragging (wraps the core 'object' entity type)

registerFeature({
  id: 'cabinets',
  init(app) {
    appRef = app;
    const base = entityTypes.get('object');
    if (base) {
      registerEntityType({
        ...base,
        drag(a, id, start) {
          const o = a.store.object(id);
          if (o && isCabinet(o)) return cabinetDrag(a, id, start);
          return base.drag?.(a, id, start) ?? null;
        },
      });
    }
  },
});

// Exposed for tests.
export const __test = { finishPlacement, setWidth, changeKind, exposureOf, isUndercounter };
export { displayLabel, doorStyleOf };
