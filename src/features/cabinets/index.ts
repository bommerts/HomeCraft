// Cabinets: base, wall and full-height cabinets, islands, vanities, fillers,
// shelves and partitions, their countertops and backsplashes, custom
// countertops (Chief Architect's Build > Cabinet tools).
//
// Every cabinet is a library object (catalog items under "Cabinets/...") with
// options in `o.props` (see spec.ts). This module registers the catalog items,
// the Cabinet tools (Base / Wall / Full Height / Island / Vanity / fillers /
// Shelf / Partition) with side-snapping placement, corner cabinets when
// clicked into a corner and smaller cabinets in narrow spaces, cabinet (and
// appliance) snapping while placing and dragging, the countertop runs (one
// continuous counter per group of touching cabinets and fillers) and
// automatic fillers in 2D and 3D, auto labels, the cabinet schedule and
// materials-list lines. The Specification panels are in props.ts, the
// defaults in defaults.ts, custom countertops in countertops.ts.

import './cabinets.css';
import './defaults';
import './props';
import './countertops';
import * as THREE from 'three';
import type { App } from '../../core/app';
import { drawObjectSymbol, placement, placementHooks } from '../../core/catalog';
import { DrawingBuilder, frame } from '../../core/drawing';
import { registerEditTool } from '../../core/edit-tools';
import { add, dist, dot, labelPoint, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { getMaterial } from '../../core/materials';
import { clone, newId, type PlacedObject, type PlanData } from '../../core/model';
import {
  catalog,
  entityTypes,
  materialDefs,
  registerBuilder3D,
  registerCatalogItem,
  registerCommand,
  registerDrawer,
  registerEntityType,
  registerEstimator,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerMigration,
  registerNormalizer,
  registerSchedule,
  registerSnapPoints,
  registerTool,
  registerToolGroup,
  type CatalogItem,
  type DragSession,
  type EstimateLine,
  type Handle,
  type MaterialDef,
  type Tool,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import {
  blindFor,
  customTopsFor,
  exposureOf,
  fillersFor,
  findObj,
  isAppliance,
  isBlindCorner,
  isUndercounter,
  planOrUndefined,
  runsFor,
  setApp,
  snapEnvFor,
  type CustomBacksplash,
  type CustomCountertop,
} from './context';
import { countertopLevels, countertopMaterial, countertopHoles } from './countertops';
import { counterGeometry } from './edges';
import { autoLabel, displayLabel } from './labels';
import { cabinetModel } from './model3d';
import { frontContext, materialName, setMat, setWidth, changeKind } from './props';
import { estimateLines, scheduleRows } from './report';
import { runGroups } from './runs';
import { cornerLeg, localFootprint, planFootprint, sinkLayout } from './shapes';
import { cabinetCorners, freeSpan, overlapsAnything, sideContacts, snapCabinet } from './snap';
import {
  BUILTIN_FAMILY,
  cornerTypeOf,
  defaultsFamilyOf,
  doorStyleOf,
  generalValue,
  isCabinet,
  kindById,
  kindOf,
  KINDS,
  materialOf,
  opt,
  placedSize,
  propsOf,
  seatingOf,
  STD,
  type CabinetDefaults,
  type CabinetProps,
  type FamilyDefaults,
  type KindSpec,
  type Slot,
} from './spec';
import { DOORS_LAYER, drawCabinetSymbol, INK } from './symbols';

// ---------------------------------------------------------------------------
// Layers, tool group

registerLayer({ id: 'cabinets', name: 'Cabinets', group: 'Interior', order: 52, has3d: true });
registerLayer({ id: DOORS_LAYER, name: 'Cabinets, Doors & Drawers', group: 'Interior', order: 52.5 });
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
// Placement (shared by the Cabinet tools and library placement)

/** Finish a newly placed cabinet: fit under the ceiling, orient corner/end cabinets, snap to neighbours. */
function finishPlacement(plan: PlanData, o: PlacedObject, tol: number): void {
  const k = kindOf(o);
  if (!k) return;
  const level = plan.levels.find((l) => l.id === o.levelId);
  if (level && o.elevation + o.height > level.height) o.height = Math.max(1, Math.round((level.height - o.elevation) * 100) / 100);
  const env = snapEnvFor(plan, o.levelId);
  if (k.type === 'corner' || k.type === 'end' || k.type === 'shelf-end' || k.type === 'wall-corner') {
    const c = sideContacts(o, env, tol + 4);
    // Corner cabinets go into the corner (wall on the attached side); end cabinets end a run (cabinet on the attached side).
    const want = k.type === 'corner' || k.type === 'wall-corner' ? 'wall' : 'object';
    if (c.right === want && c.left !== want) o.mirrored = true;
    else if (c.left === want) delete o.mirrored;
  }
  const p = snapCabinet(o, env, { tol, push: true });
  o.x = p.x;
  o.y = p.y;
}

/** Appliances bump against cabinets (and out of them) like cabinets do. */
/** Refrigerator surrounds are where refrigerators go: appliances do not bump out of them. */
function surroundIds(plan: PlanData, levelId: string): Set<string> {
  return new Set(plan.objects.filter((x) => x.levelId === levelId && kindOf(x)?.type === 'fridge').map((x) => x.id));
}

function bumpAppliance(plan: PlanData, o: PlacedObject, tol: number): void {
  const env = snapEnvFor(plan, o.levelId, surroundIds(plan, o.levelId));
  const p = snapCabinet(o, env, { tol, push: true });
  o.x = p.x;
  o.y = p.y;
}

// ---------------------------------------------------------------------------
// Catalog items

const SLOTS: Record<Slot, string> = { ...BUILTIN_FAMILY.base.mat };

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
    slots: { ...SLOTS, sink: k.family === 'vanity' ? 'porcelain-white' : SLOTS.sink, box: k.family === 'shelf' || k.family === 'partition' ? 'cabinet-white' : SLOTS.box },
    defaultProps: { _place: true, ...(k.defaultProps ?? {}) },
    keywords: [...k.keywords, 'cabinet', 'cabinets'],
    symbol(d, o, local) {
      const plan = planOrUndefined();
      drawCabinetSymbol(d, plan, o, local, plan && o.levelId ? frontContext(plan, o) : {});
    },
    model(o) {
      const plan = planOrUndefined();
      const live = plan && o.levelId;
      return cabinetModel(
        { plan, o, exposure: live ? exposureOf(plan, o) : undefined, blind: live ? blindFor(plan, o) : undefined },
        (slot) => getMaterial(plan ? materialOf(plan, o, slot as Slot) : materialOf({}, o, slot as Slot)),
      );
    },
  };
}

for (const k of KINDS) registerCatalogItem(makeItem(k));

// ---------------------------------------------------------------------------
// 2D: countertops and fillers (under the symbols) and labels (over them)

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
    // Automatic fillers: drawn like their cabinets (selecting one selects the cabinet it belongs to).
    for (const f of fillersFor(app.store.data, level.id)) {
      d.with({ layer: 'cabinets', ref: { type: 'object', id: f.owner }, pick: 2 }, () => {
        d.polygon(f.poly.pts, { stroke: f.family === 'wall' ? { color: INK, width: 0.9, dash: [6, 3] } : { color: INK, width: 1 }, fill: 'rgba(236,232,224,0.25)' });
      });
    }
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
    case 'filler':
      return { local: { x: 0, y: 0 }, size: Math.min(1.8, Math.max(1, o.width * 0.45)) };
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

/** The automatic label of a cabinet in its plan (blind corners, door threshold). */
function planLabel(plan: PlanData, o: PlacedObject): string {
  return autoLabel(o, plan, { ...frontContext(plan, o), blindCorner: isBlindCorner(plan, o) });
}

registerDrawer({
  id: 'cabinet-labels',
  order: 52,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const plan = app.store.data;
    for (const o of app.store.objectsOn(level.id)) {
      const k = kindOf(o);
      if (!k || o.label) continue;
      const text = planLabel(plan, o);
      if (!text) continue;
      const spot = labelSpot(o);
      const at = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored)(spot.local);
      let angle = o.rotation + (k.type === 'filler' ? Math.PI / 2 : 0);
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
// 3D: countertops, backsplashes, automatic fillers, walk-through blockers

registerBuilder3D({
  id: 'countertops',
  order: 52,
  build(ctx) {
    const app = ctx.app;
    const plan = ctx.plan;
    for (const level of plan.levels) {
      const elev = ctx.elevation(level.id);
      for (const r of runsFor(app, level.id)) {
        const ref = { type: 'object', id: r.rep };
        const surface = `${r.rep}:countertop-run`;
        const mat = ctx.mat(surface, r.material);
        const y0 = elev + r.bottom;
        const y1 = y0 + r.thickness;
        const repObj = findObj(plan, r.rep);
        const edge = repObj ? opt(plan, repObj, 'counterEdge') : 'square';
        for (const s of r.shapes) {
          const geo = counterGeometry(s.outer, y0, y1, s.holes, edge);
          if (geo) ctx.add(new THREE.Mesh(geo, mat), { layer: 'cabinets', ref, levelId: level.id, surface });
        }
        const sSurface = `${r.rep}:backsplash-run`;
        const smat = ctx.mat(sSurface, r.splashMaterial);
        for (const sp of r.splashes) {
          const poly = [sp.a, sp.b, sub(sp.b, scale(sp.n, sp.thickness)), sub(sp.a, scale(sp.n, sp.thickness))];
          ctx.prism(poly, y1, y1 + sp.height, smat, { layer: 'cabinets', ref, levelId: level.id, surface: sSurface });
        }
      }
      // Automatic fillers: a front surface (and toe kick), in their cabinet's finish.
      for (const f of fillersFor(plan, level.id)) {
        const owner = findObj(plan, f.owner);
        if (!owner) continue;
        const ref = { type: 'object', id: owner.id };
        const door = ctx.mat(`${owner.id}:door`, materialOf(plan, owner, 'door'));
        const box = ctx.mat(`${owner.id}:box`, materialOf(plan, owner, 'box'));
        const a = f.front.a;
        const b = f.front.b;
        const L = dist(a, b);
        if (L < 0.05) continue;
        const u = scale(sub(b, a), 1 / L);
        const back = { x: -u.y, y: u.x };
        // Front at the face, T deep; toe kick set back by the toe depth.
        const panel = (off0: number, off1: number): Vec2[] => {
          const pts = [add(a, scale(back, off0)), add(b, scale(back, off0)), add(b, scale(back, off1)), add(a, scale(back, off1))];
          return polygonArea(pts) < 0 ? pts.reverse() : pts;
        };
        const meta = { layer: 'cabinets', ref, levelId: level.id, surface: `${owner.id}:door` };
        const y0 = elev + f.bottom + (f.family === 'wall' ? 0 : f.toe);
        ctx.prism(panel(0, STD.doorT), y0, elev + f.top, door, meta);
        if (f.family !== 'wall' && f.toe > 0) {
          ctx.prism(panel(f.toeDepth, f.toeDepth + STD.side), elev + f.bottom, elev + f.bottom + f.toe, box, { ...meta, surface: `${owner.id}:box` });
        }
        if (f.family === 'wall') ctx.prism(panel(STD.doorT, owner.depth - STD.back), elev + f.bottom, elev + f.bottom + STD.side, box, { ...meta, surface: `${owner.id}:box` });
        // Fillers get the same moldings as the cabinets beside them [M p.649]: crown along the top, light rail below.
        if (f.family !== 'base' && opt(plan, owner, 'crown')) {
          const steps: [number, number, number][] = [
            [0, 1.25, 0.6],
            [1.25, 2.5, 1.5],
            [2.5, 3.25, 2.4],
          ];
          for (const [ya, yb, out] of steps) ctx.prism(panel(-out, 0.01), elev + f.top + ya, elev + f.top + yb, door, meta);
        }
        if (f.family === 'wall' && opt(plan, owner, 'lightRail')) ctx.prism(panel(-0.25, 0.75), elev + f.bottom - 1.25, elev + f.bottom, door, meta);
      }
      // Cabinets block walking (islands, runs, tall cabinets).
      for (const o of ctx.store.objectsOn(level.id)) {
        const k = kindOf(o);
        if (!k || k.family === 'wall' || k.family === 'shelf') continue;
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
    const group = runGroups(d, o.levelId, isUndercounter, { fillers: fillersFor(d, o.levelId), customTops: customTopsFor(d, o.levelId) }).find((g) => g.includes(id)) ?? [id];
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
  for (const o of d.objects) {
    const p = o.props as CabinetProps | undefined;
    if (p && '_place' in p) delete p._place;
  }
});

// ---------------------------------------------------------------------------
// Dragging cabinets and appliances: snap sides to neighbours and backs to walls

function cabinetDrag(app: App, id: string, start: Vec2): DragSession | null {
  const o0 = app.store.object(id);
  if (!o0) return null;
  const c0 = { x: o0.x, y: o0.y };
  const ignore = isCabinet(o0) ? new Set([id]) : new Set([id, ...surroundIds(app.store.data, o0.levelId)]);
  const env = snapEnvFor(app.store.data, o0.levelId, ignore);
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

/** Width/depth edge handles of cabinets resize by the Resize Increment (General Cabinet Defaults) when it is chosen. */
function incrementHandles(app: App, id: string, hs: Handle[]): Handle[] {
  const o = app.store.object(id);
  if (!o || !isCabinet(o) || !generalValue(app.store.data, 'useResizeIncrement')) return hs;
  const inc = Math.max(0.0625, generalValue(app.store.data, 'resizeIncrement'));
  const minW = generalValue(app.store.data, 'minWidth');
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
  const c = { x: o.x, y: o.y };
  return hs.map((h) => {
    if (h.kind !== 'edge') return h;
    const rel = sub(h.p, c);
    const axis: 'x' | 'y' = Math.abs(dot(rel, ux)) > Math.abs(dot(rel, uy)) ? 'x' : 'y';
    const u = axis === 'x' ? ux : uy;
    const sign = dot(rel, u) >= 0 ? 1 : -1;
    const size = axis === 'x' ? o.width : o.depth;
    const fixed = add(c, scale(u, (-sign * size) / 2));
    return {
      ...h,
      drag: (a, start) => {
        const s = h.drag(a, start);
        return {
          move(p, e) {
            s.move(p, e);
            const o2 = findObj(app.store.data, id);
            if (!o2) return;
            const along = axis === 'x' ? o2.width : o2.depth;
            const r = Math.max(axis === 'x' ? Math.max(inc, minW) : inc, Math.round(along / inc) * inc);
            const center = add(fixed, scale(u, (sign * r) / 2));
            if (axis === 'x') o2.width = r;
            else o2.depth = r;
            o2.x = Math.round(center.x * 1000) / 1000;
            o2.y = Math.round(center.y * 1000) / 1000;
          },
          end: s.end,
        };
      },
    };
  });
}

// ---------------------------------------------------------------------------
// Tools: Base, Wall, Full Height, Island, Vanity, fillers, Shelf, Partition

/** The Cabinet tools snap their own placements (the library placement hook leaves them alone). */
let toolPlacing = false;

interface PlaceState {
  itemId: string;
  rotation: number;
  width: number | null;
  preview: PlacedObject | null;
  ok: boolean;
}

const ICONS: Record<string, string> = {
  base: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4.5" width="13" height="8" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M1.5 10.5h13M8 4.5v6" stroke="currentColor" stroke-width="0.9"/></svg>',
  wall: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4.5" width="13" height="7" fill="none" stroke="currentColor" stroke-width="1.1" stroke-dasharray="2.2 1.4"/><path d="M1.5 4.5l13 7" stroke="currentColor" stroke-width="0.9"/></svg>',
  tall: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="3.5" y="1.5" width="9" height="13" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M3.5 1.5l9 13M12.5 1.5l-9 13" stroke="currentColor" stroke-width="0.8"/></svg>',
  island: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1" y="3.5" width="14" height="9" rx="0.5" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M2.5 9h11" stroke="currentColor" stroke-width="0.9" stroke-dasharray="1.6 1.2"/></svg>',
  vanity: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="4" width="13" height="8.5" fill="none" stroke="currentColor" stroke-width="1.2"/><ellipse cx="8" cy="8.6" rx="3.4" ry="2.3" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
  filler: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1" y="4.5" width="5" height="8" fill="none" stroke="currentColor" stroke-width="1"/><rect x="10" y="4.5" width="5" height="8" fill="none" stroke="currentColor" stroke-width="1"/><rect x="6.6" y="4.5" width="2.8" height="8" fill="currentColor" fill-opacity=".35" stroke="currentColor" stroke-width="1.1"/></svg>',
  wallFiller: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1" y="4.5" width="5" height="7" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="1.8 1.2"/><rect x="10" y="4.5" width="5" height="7" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="1.8 1.2"/><rect x="6.6" y="4.5" width="2.8" height="7" fill="currentColor" fill-opacity=".35" stroke="currentColor" stroke-width="1.1"/></svg>',
  tallFiller: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="1.5" y="1.5" width="4.5" height="13" fill="none" stroke="currentColor" stroke-width="1"/><rect x="10" y="1.5" width="4.5" height="13" fill="none" stroke="currentColor" stroke-width="1"/><rect x="6.6" y="1.5" width="2.8" height="13" fill="currentColor" fill-opacity=".35" stroke="currentColor" stroke-width="1.1"/></svg>',
  shelf: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M1.5 3v10M14.5 3v10" stroke="currentColor" stroke-width="1"/><path d="M1.5 6.5h13M1.5 10.5h13" stroke="currentColor" stroke-width="1.8"/></svg>',
  partition: '<svg viewBox="0 0 16 16" width="16" height="16"><rect x="6.5" y="1.5" width="3" height="13" fill="currentColor" fill-opacity=".3" stroke="currentColor" stroke-width="1.1"/><path d="M1.5 14.5h13" stroke="currentColor" stroke-width="1"/></svg>',
};

interface ToolSpec {
  id: string;
  label: string;
  items: string[];
  key?: string;
  order: number;
  icon: string;
  /** Status bar hint (after "Click to place a <item>"). */
  how: string;
  /** Stands free: no wall snapping (islands). */
  freestanding?: boolean;
  /** Clicking into an inside wall corner makes this corner cabinet. */
  corner?: string;
  description?: string;
}

/** An inside wall corner near the side of a cabinet backed onto a wall: true when p is close to it. */
function nearCorner(plan: PlanData, o: PlacedObject, p: Vec2): boolean {
  const env = snapEnvFor(plan, o.levelId);
  const c = sideContacts(o, { ...env, objects: [] }, 4);
  if (!c.left && !c.right) return false;
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  const along = dot(sub(p, { x: o.x, y: o.y }), ux);
  // Within half a standard cabinet of the wall on the side that touches one.
  const fromLeft = along + o.width / 2;
  const fromRight = o.width / 2 - along;
  return (c.left === 'wall' && fromLeft <= 12) || (c.right === 'wall' && fromRight <= 12);
}

function cabinetTool(spec: ToolSpec): Tool {
  const st: PlaceState = { itemId: spec.items[0], rotation: 0, width: null, preview: null, ok: true };
  const item = (): CatalogItem | undefined => catalog.get(st.itemId);
  const sized = (app: App, it: CatalogItem, p: Vec2): PlacedObject => {
    const k = kindById(it.id)!;
    let o: PlacedObject;
    if (spec.freestanding) {
      o = { id: 'preview', levelId: app.level().id, catalogId: it.id, x: Math.round(p.x), y: Math.round(p.y), rotation: st.rotation, width: it.width, depth: it.depth, height: it.height, elevation: it.elevation ?? 0, props: clone(it.defaultProps ?? {}) };
    } else o = { ...placement(app, it, p, st.rotation).o };
    const size = placedSize(app.store.data, k);
    {
      // New cabinets take the size of their family defaults (keeping the back against the wall).
      const uy = { x: -Math.sin(o.rotation), y: Math.cos(o.rotation) };
      const back = sub({ x: o.x, y: o.y }, scale(uy, o.depth / 2));
      o.width = size.width;
      o.height = size.height;
      o.elevation = size.elevation;
      if (!spec.freestanding && Math.abs(size.depth - o.depth) > 1e-6) {
        const c = add(back, scale(uy, size.depth / 2));
        o.x = Math.round(c.x * 100) / 100;
        o.y = Math.round(c.y * 100) / 100;
      }
      o.depth = size.depth;
    }
    if (st.width) o.width = st.width;
    delete (o.props as CabinetProps | undefined)?._place;
    return o;
  };
  const compute = (app: App, p: Vec2): { o: PlacedObject; ok: boolean } | null => {
    toolPlacing = true;
    try {
      return computeIn(app, p);
    } finally {
      toolPlacing = false;
    }
  };
  const computeIn = (app: App, p: Vec2): { o: PlacedObject; ok: boolean } | null => {
    let it = item();
    if (!it) return null;
    const tol = Math.max(3, Math.min(10, 12 / Math.max(app.editor.zoom, 0.05)));
    const plan = app.store.data;
    let o = sized(app, it, p);
    finishPlacement(plan, o, tol);
    // Clicking into an inside wall corner with a standard cabinet makes a corner cabinet [M p.664].
    if (spec.corner && kindOf(o)?.standard && !st.width && nearCorner(plan, o, p)) {
      const cornerItem = catalog.get(spec.corner);
      if (cornerItem) {
        const c = sized(app, cornerItem, p);
        finishPlacement(plan, c, tol);
        const env = snapEnvFor(plan, c.levelId);
        const sc = sideContacts(c, env, 0.5);
        if ((sc.left === 'wall' || sc.right === 'wall') && !overlapsAnything(c, env)) {
          o = c;
          it = cornerItem;
        }
      }
    }
    // Too little room: a narrower cabinet, a multiple of the Resize Increment, down to the Minimum Cabinet Width [M p.651].
    const env = snapEnvFor(plan, o.levelId);
    let ok = true;
    if (overlapsAnything(o, env)) {
      const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
      const span = freeSpan(o, env, dot(p, ux));
      const inc = Math.max(0.0625, generalValue(plan, 'resizeIncrement'));
      const minW = generalValue(plan, 'minWidth');
      if (span && Number.isFinite(span[0]) && Number.isFinite(span[1])) {
        const room = span[1] - span[0];
        const k = kindOf(o)!;
        const w = Math.min(o.width, k.type === 'filler' ? room : Math.floor((room + 1e-6) / inc) * inc);
        if (w >= Math.min(minW, k.type === 'filler' ? 0.25 : minW)) {
          const at = dot(p, ux);
          const along = dot({ x: o.x, y: o.y }, ux);
          // A narrower cabinet butts against the side nearer the click; one that fits slides into the space.
          const lo = w < o.width ? (at - span[0] <= span[1] - at ? span[0] : span[1] - w) : Math.max(span[0], Math.min(span[1] - w, along - w / 2));
          const shift = lo + w / 2 - along;
          o.x = Math.round((o.x + ux.x * shift) * 1000) / 1000;
          o.y = Math.round((o.y + ux.y * shift) * 1000) / 1000;
          o.width = w;
          ok = !overlapsAnything(o, env);
        } else ok = false;
      } else ok = false;
    }
    return { o, ok };
  };
  const rotate = (app: App, dir: 1 | -1): void => {
    st.rotation = Math.atan2(Math.sin(st.rotation + (dir * Math.PI) / 2), Math.cos(st.rotation + (dir * Math.PI) / 2));
    if (st.preview) {
      const r = compute(app, { x: st.preview.x, y: st.preview.y });
      st.preview = r?.o ?? null;
      st.ok = r?.ok ?? true;
    }
  };
  return {
    id: spec.id,
    label: spec.label,
    group: 'cabinets',
    menu: 'Interior/Cabinets',
    key: spec.key,
    order: spec.order,
    icon: spec.icon,
    description: spec.description,
    cursor: 'copy',
    hint: () => `Click to place ${/^[aeiou]/i.test(item()?.name ?? 'c') ? 'an' : 'a'} ${item()?.name ?? 'cabinet'}: ${spec.how} R rotates 90°; double-click the Cabinet button for Cabinet Defaults. Esc ends.`,
    activate(app) {
      if (!catalog.get(st.itemId)) st.itemId = spec.items[0];
      st.preview = null;
      app.ui.showPanel('properties');
    },
    deactivate() {
      st.preview = null;
    },
    pointerMove(app, e) {
      const r = compute(app, e.p);
      st.preview = r?.o ?? null;
      st.ok = r?.ok ?? true;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const r = compute(app, e.p);
      if (!r) return;
      if (!r.ok) {
        app.ui.toast(`There is no room for a cabinet here (Minimum Cabinet Width ${formatLength(generalValue(app.store.data, 'minWidth'))}).`, 'error');
        return;
      }
      const placed: PlacedObject = { ...clone(r.o), id: newId('obj') };
      app.store.commit((d) => d.objects.push(placed));
      const n = compute(app, e.p);
      st.preview = n?.o ?? null;
      st.ok = n?.ok ?? true;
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
      const color = st.ok ? '#2f7de1' : '#c2412d';
      d.polygon(pts, { fill: st.ok ? 'rgba(47,125,225,0.10)' : 'rgba(194,65,45,0.14)', stroke: { color, dash: [5, 3] } });
      const text = autoLabel(o, planOrUndefined());
      if (text) d.text(labelPoint(pts), text, { px: 11, bold: true, color, bg: 'rgba(255,255,255,0.85)' });
    },
    idleProps(app) {
      const it = item();
      const k = kindById(st.itemId);
      if (!it || !k) return null;
      const size = placedSize(app.store.data, k);
      const width = st.width ?? size.width;
      const lengthOptions = (values: number[], current: number): { value: string; label: string }[] => {
        const out = values.map((v) => ({ value: String(v), label: formatLength(v) }));
        if (!values.some((v) => Math.abs(v - current) < 0.01)) out.push({ value: String(current), label: `${formatLength(current)} (default)` });
        return out;
      };
      return [
        {
          title: `Place ${spec.label}`,
          fields: [
            {
              kind: 'select',
              label: 'Type',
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
                st.width = Number(v) === size.width ? null : Number(v);
                app.ui.refreshPanels();
              },
            },
            { kind: 'info', label: 'Size', value: `${formatLength(width)} × ${formatLength(size.depth)} × ${formatLength(size.height)}` },
            { kind: 'button', label: 'Rotate 90° (R)', run: () => rotate(app, 1) },
            { kind: 'button', label: 'Done (Esc)', run: () => app.setTool('select') },
          ],
        },
      ];
    },
  };
}

const famItems = (f: 'base' | 'wall' | 'tall' | 'bath'): string[] =>
  f === 'bath' ? ['cab-vanity', 'cab-vanity-double', 'cab-linen'] : KINDS.filter((k) => k.family === f && k.type !== 'filler').map((k) => k.id);

const AGAINST = 'it backs onto the nearest wall and butts against neighbouring cabinets; click into an inside wall corner for a corner cabinet.';

registerTool(cabinetTool({ id: 'cabinet-base', label: 'Base Cabinet', items: famItems('base'), key: 'b', order: 1, icon: ICONS.base, how: AGAINST, corner: 'cab-corner-base' }));
registerTool(cabinetTool({ id: 'cabinet-wall', label: 'Wall Cabinet', items: famItems('wall'), order: 2, icon: ICONS.wall, how: AGAINST, corner: 'cab-wall-corner' }));
registerTool(cabinetTool({ id: 'cabinet-tall', label: 'Full Height Cabinet', items: ['cab-pantry', 'cab-oven', 'cab-fridge', 'cab-linen'], order: 3, icon: ICONS.tall, how: 'it backs onto the nearest wall and butts against neighbouring cabinets.' }));
registerTool(
  cabinetTool({
    id: 'cabinet-island',
    label: 'Island Cabinet',
    items: ['cab-island'],
    order: 4,
    icon: ICONS.island,
    freestanding: true,
    how: 'it stands free in the room (seating on its back) and butts against any cabinet it touches.',
  }),
);
registerTool(cabinetTool({ id: 'cabinet-vanity', label: 'Vanity Cabinet', items: famItems('bath'), order: 5, icon: ICONS.vanity, how: 'it backs onto the nearest wall and butts against neighbouring cabinets.' }));
registerTool(
  cabinetTool({
    id: 'cabinet-filler',
    label: 'Base Cabinet Filler',
    items: ['cab-filler-base'],
    order: 6,
    icon: ICONS.filler,
    how: 'a 3" front surface, toe kick and countertop that closes a gap in a run (it fits the gap when narrower).',
    description: 'Place a base cabinet filler between cabinets or against a wall.',
  }),
);
registerTool(
  cabinetTool({ id: 'wall-filler', label: 'Wall Cabinet Filler', items: ['cab-filler-wall'], order: 7, icon: ICONS.wallFiller, how: 'a 3" front surface between wall cabinets or against a wall.', description: 'Place a wall cabinet filler.' }),
);
registerTool(
  cabinetTool({ id: 'tall-filler', label: 'Full Height Filler', items: ['cab-filler-tall'], order: 8, icon: ICONS.tallFiller, how: 'a 3" front surface and toe kick beside a full height cabinet.', description: 'Place a full height cabinet filler.' }),
);
registerTool(
  cabinetTool({ id: 'shelf', label: 'Shelf', items: ['cab-shelf'], order: 10, icon: ICONS.shelf, how: 'it backs onto the nearest wall, 60" above the floor; resize it and set its height in its specification.', description: 'Place a shelf.' }),
);
registerTool(
  cabinetTool({ id: 'partition', label: 'Partition', items: ['cab-partition'], order: 11, icon: ICONS.partition, how: 'a vertical panel that backs onto the nearest wall and butts against cabinets (countertops stop at it).', description: 'Place a vertical partition.' }),
);

// ---------------------------------------------------------------------------
// Edit tools: Open / Close Cabinet Doors and Drawers [M p.654]

const cabinetRefs = (app: App, refs: { id: string }[]): PlacedObject[] =>
  refs.map((r) => app.store.object(r.id)).filter((o): o is PlacedObject => !!o && isCabinet(o) && !!kindOf(o) && kindOf(o)!.family !== 'shelf' && kindOf(o)!.family !== 'partition' && kindOf(o)!.type !== 'filler');

const toggleOpen = (key: 'openDoors' | 'openDrawers', on: boolean) => (app: App, refs: { id: string }[]) =>
  app.store.commit((d) => {
    for (const r of refs) {
      const o = findObj(d, r.id);
      if (!o || !isCabinet(o)) continue;
      const p = (o.props ??= {}) as CabinetProps;
      if (on) p[key] = true;
      else delete p[key];
    }
  });

registerEditTool({
  id: 'cabinets.openDoors',
  label: 'Open Cabinet Doors',
  order: 250,
  types: ['object'],
  appliesTo: (app, refs) => cabinetRefs(app, refs).length === refs.length,
  enabled: (app, refs) => cabinetRefs(app, refs).some((o) => !propsOf(o).openDoors),
  run: toggleOpen('openDoors', true),
});
registerEditTool({
  id: 'cabinets.closeDoors',
  label: 'Close Cabinet Doors',
  order: 251,
  types: ['object'],
  appliesTo: (app, refs) => cabinetRefs(app, refs).length === refs.length,
  enabled: (app, refs) => cabinetRefs(app, refs).some((o) => !!propsOf(o).openDoors),
  run: toggleOpen('openDoors', false),
});
registerEditTool({
  id: 'cabinets.openDrawers',
  label: 'Open Cabinet Drawers',
  order: 252,
  types: ['object'],
  appliesTo: (app, refs) => cabinetRefs(app, refs).length === refs.length,
  enabled: (app, refs) => cabinetRefs(app, refs).some((o) => !propsOf(o).openDrawers),
  run: toggleOpen('openDrawers', true),
});
registerEditTool({
  id: 'cabinets.closeDrawers',
  label: 'Close Cabinet Drawers',
  order: 253,
  types: ['object'],
  appliesTo: (app, refs) => cabinetRefs(app, refs).length === refs.length,
  enabled: (app, refs) => cabinetRefs(app, refs).some((o) => !!propsOf(o).openDrawers),
  run: toggleOpen('openDrawers', false),
});

/**
 * Set as Default [M p.644]: a standard cabinet's size and construction become
 * its family's defaults (special shapes cannot be the default type).
 */
export function setCabinetAsDefault(d: PlanData, o: PlacedObject): boolean {
  const k = kindOf(o);
  const fam = defaultsFamilyOf(k);
  if (!k?.standard || !fam) return false;
  const c: CabinetDefaults = { ...(d.settings.cabinets ?? {}) };
  const f: FamilyDefaults = { ...(c[fam] ?? {}), width: o.width, depth: o.depth, height: o.height };
  if (fam === 'wall') f.bottom = o.elevation;
  const keys = ['doorStyle', 'hardware', 'construction', 'overlay', 'stile', 'reveal', 'overlap', 'toeKick', 'toeHeight', 'toeDepth', 'crown', 'lightRail', 'counterThickness', 'overhang', 'backsplash', 'backsplashHeight', 'counterEdge'] as const;
  for (const key of keys) (f as Record<string, unknown>)[key] = opt(d, o, key);
  const ds = propsOf(o).drawerStyle;
  if (ds) f.drawerStyle = ds;
  const mat = { ...(f.mat ?? {}) };
  for (const slot of ['door', 'box', 'hardware', 'countertop', 'backsplash'] as Slot[]) {
    const own = propsOf(o).mat?.[slot] ?? d.materials[`${o.id}:${slot}`];
    if (own) mat[slot] = own;
  }
  f.mat = mat;
  c[fam] = f;
  d.settings.cabinets = c;
  return true;
}

registerEditTool({
  id: 'cabinets.setAsDefault',
  label: 'Set as Default',
  order: 254,
  types: ['object'],
  multi: false,
  description: 'Make this cabinet’s size, construction, styles and materials the defaults for its type.',
  appliesTo: (app, refs) => {
    const o = refs.length === 1 ? app.store.object(refs[0].id) : undefined;
    return !!o && isCabinet(o) && !!kindOf(o)?.standard;
  },
  run(app, refs) {
    const id = refs[0]?.id;
    if (!id) return;
    app.store.commit((d) => {
      const o = findObj(d, id);
      if (o) setCabinetAsDefault(d, o);
    });
    const o = app.store.object(id);
    const fam = defaultsFamilyOf(o ? kindOf(o) : undefined);
    app.ui.toast(`${fam === 'wall' ? 'Wall' : fam === 'tall' ? 'Full Height' : 'Base'} Cabinet Defaults now match this cabinet.`, 'success');
  },
});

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
  rows: (app) => scheduleRows(app.store.data, formatLength, materialName, (o) => o.label?.trim() || planLabel(app.store.data, o)).map((r) => ({ ...r })),
});

registerEstimator({
  id: 'cabinets',
  estimate(app) {
    const plan = app.store.data;
    const runs = plan.levels.flatMap((l) => runsFor(app, l.id));
    const lines = estimateLines(plan, runs, materialName, (o) => o.label?.trim() || planLabel(plan, o));
    lines.push(...extraLines(plan));
    return lines;
  },
});

/** Custom countertops and backsplashes by material, and automatic fillers. */
function extraLines(plan: PlanData): EstimateLine[] {
  const out = new Map<string, EstimateLine>();
  const add2 = (key: string, make: () => EstimateLine, qty: number): void => {
    const hit = out.get(key);
    if (hit) hit.qty += qty;
    else out.set(key, { ...make(), qty });
  };
  for (const t of (plan.countertops ?? []) as CustomCountertop[]) {
    if (t.hole || t.pts.length < 3) continue;
    const mat = countertopMaterial(plan, t);
    const area = Math.abs(polygonArea(t.pts)) - countertopHoles(plan, t).reduce((s, h) => s + Math.abs(polygonArea(h)), 0);
    const { bottom } = countertopLevels(plan, t);
    let fall = 0;
    const n = t.pts.length;
    for (const i of t.waterfall ?? []) fall += dist(t.pts[i], t.pts[(i + 1) % n]) * bottom;
    add2(`ct|${mat}`, () => ({ category: 'Countertops', item: `Custom countertop, ${materialName(mat)}`, code: `countertop-custom-${mat}`, qty: 0, unit: 'sf', unitCost: 75 }), (area + fall) / 144);
  }
  for (const s of (plan.backsplashes ?? []) as CustomBacksplash[]) {
    const mat = s.material ?? plan.settings.cabinets?.base?.mat?.backsplash ?? 'tile-subway-white';
    add2(`bs|${mat}`, () => ({ category: 'Countertops', item: `Custom backsplash, ${materialName(mat)}`, code: `backsplash-custom-${mat}`, qty: 0, unit: 'sf', unitCost: 22 }), (dist(s.a, s.b) * (s.top - s.bottom)) / 144);
  }
  for (const l of plan.levels) {
    for (const f of fillersFor(plan, l.id)) {
      add2(`filler|${f.family}`, () => ({ category: 'Cabinets', item: `Cabinet filler (${f.family === 'wall' ? 'wall' : f.family === 'tall' ? 'full height' : 'base'}, automatic)`, code: `cabinet-filler-${f.family}`, qty: 0, unit: 'ea', unitCost: 45 }), 1);
    }
  }
  return [...out.values()].map((l) => ({ ...l, qty: l.unit === 'sf' ? Math.round(l.qty * 10) / 10 : l.qty }));
}

// ---------------------------------------------------------------------------
// Commands

registerCommand({
  id: 'cabinets.schedule',
  label: 'Cabinet Schedule…',
  menu: 'Interior/Cabinets',
  order: 21,
  run: (app) => {
    const rows = scheduleRows(app.store.data, formatLength, materialName, (o) => o.label?.trim() || planLabel(app.store.data, o));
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
// Feature start-up: cabinet (and appliance) snapping while placing and dragging

registerFeature({
  id: 'cabinets',
  init(app) {
    setApp(app);
    const base = entityTypes.get('object');
    if (base) {
      registerEntityType({
        ...base,
        drag(a, id, start) {
          const o = a.store.object(id);
          if (o && (isCabinet(o) || isAppliance(o))) return cabinetDrag(a, id, start);
          return base.drag?.(a, id, start) ?? null;
        },
        handles(a, id) {
          const hs = base.handles?.(a, id) ?? [];
          return incrementHandles(a, id, hs);
        },
      });
    }
  },
});

// Library placement (the core place tool): cabinets snap like the Cabinet tools; appliances bump against cabinets.
placementHooks.push((app, item, o) => {
  if (toolPlacing || o.levelId === undefined) return;
  const tol = Math.max(3, Math.min(10, 12 / Math.max(app.editor?.zoom ?? 1, 0.05)));
  if (kindById(item.id)) finishPlacement(app.store.data, o, tol);
  else if (item.category.toLowerCase().startsWith('appliances')) bumpAppliance(app.store.data, o, tol);
});

// Exposed for tests.
export const __test = { finishPlacement, setWidth, changeKind, exposureOf, isUndercounter, blindFor, defaultsFamilyOf, BUILTIN_FAMILY };
export { displayLabel, doorStyleOf, opt };
