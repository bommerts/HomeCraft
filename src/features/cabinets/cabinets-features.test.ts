// Cabinets, Chief Architect behaviours: Base / Wall / Full Height / General
// Cabinet Defaults, automatic fillers and blind corners, custom fronts (face
// items), custom countertops, appliance bumping, plan door display, the
// Cabinet tools (corner cabinets, narrow spaces, fillers, shelves) and edit
// tools. No DOM.

import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { addLevel, addWall, emptyPlan, PlanStore, type PlacedObject, type PlanData } from '../../core/model';
import '../walls/index';
import './index';
import { DrawingBuilder, frame } from '../../core/drawing';
import { editTools } from '../../core/edit-tools';
import { polygonArea } from '../../core/geometry';
import type { App } from '../../core/app';
import { commands, defaultsSections, entityTypes, features, registerCatalogItem, tools, type ToolPointer } from '../../core/registry';
import { startPlacing } from '../../core/catalog';
import { blindFor, fillersFor, runsOn, type CustomCountertop } from './context';
import { countertopHoles, countertopLevels, waterfalls } from './countertops';
import { autoFillers, blindOf, fillerSolids } from './fillers';
import { autoRows, cabinetFaces, rowHeights, rowsToItems } from './fronts';
import { autoLabel } from './labels';
import { buildParts } from './model3d';
import { setFiller } from './props';
import { computeRuns, runEnv } from './runs';
import { DOORS_LAYER, drawCabinetSymbol } from './symbols';
import { counterGeometry } from './edges';
import { splitByCells, surfaceArea } from './split3d';
import { generalValue, kindById, opt, placedSize, suppressesRoomMoldings, type CabinetDefaults, type CabinetProps } from './spec';
import { roomRuns, runsLength } from '../moldings/runs';

let seq = 0;
function cab(catalogId: string, x: number, y: number, extra: Partial<PlacedObject> = {}, props: CabinetProps = {}): PlacedObject {
  const k = kindById(catalogId)!;
  seq += 1;
  return {
    id: `k${seq}`,
    levelId: 'L1',
    catalogId,
    x,
    y,
    rotation: 0,
    width: k.width,
    depth: k.depth,
    height: k.height,
    elevation: k.elevation ?? 0,
    props: { ...(k.defaultProps ?? {}), ...props },
    ...extra,
  };
}

/** A plan with a 6" wall whose inside face is at y = 3, from x = -100 to 300. */
function kitchenPlan(): PlanData {
  const d = emptyPlan();
  addWall(d, 'L1', { x: -100, y: 0 }, { x: 300, y: 0 }, 6, 96);
  return d;
}

/** Kitchen plan plus a side wall whose inside face is at x = 3. */
function cornerPlan(): PlanData {
  const d = kitchenPlan();
  addWall(d, 'L1', { x: 0, y: 0 }, { x: 0, y: 200 }, 6, 96);
  return d;
}

function liveApp(d: PlanData): { app: App; store: PlanStore; toasts: string[]; selection: unknown[] } {
  const store = new PlanStore();
  store.load(d);
  let tool = 'select';
  const toasts: string[] = [];
  const selection: unknown[] = [];
  const app = {
    store,
    levelId: 'L1',
    level: () => store.data.levels[0],
    editor: { zoom: 1, setTool: (id: string) => (tool = id), setSelection: (s: unknown[]) => selection.splice(0, selection.length, ...s) },
    prefs: { get: (k: string) => (k === 'grid' ? 1 : undefined) },
    ui: { toast: (m: string) => toasts.push(m), refreshPanels() {}, showPanel() {} },
    select() {},
    setTool: (id: string) => (tool = id),
    get tool() {
      return tool;
    },
  } as unknown as App;
  features.get('cabinets')!.init!(app);
  return { app, store, toasts, selection };
}

const ptr = (x: number, y: number, shift = false): ToolPointer =>
  ({ p: { x, y }, screen: { x: 0, y: 0 }, button: 0, shift, ctrl: false, alt: false, snap: () => ({ point: { x, y }, kind: 'grid' }) }) as ToolPointer;

function withDefaults(d: PlanData, c: CabinetDefaults): PlanData {
  d.settings.cabinets = c;
  return d;
}

describe('Base, Wall, Full Height and General Cabinet Defaults', () => {
  it('registers the four defaults panels under Cabinets and one Cabinet Defaults command', () => {
    for (const [id, title] of [
      ['cabinets-base', 'Base Cabinet Defaults'],
      ['cabinets-wall', 'Wall Cabinet Defaults'],
      ['cabinets-tall', 'Full Height Cabinet Defaults'],
      ['cabinets-general', 'General Cabinet Defaults'],
    ]) {
      const s = defaultsSections.get(id)!;
      expect(s.title).toBe(title);
      expect(s.path).toEqual(['Cabinets', title]);
    }
    // The old single "Cabinet Defaults" section (a second, Close-only dialog) is gone.
    expect(defaultsSections.get('cabinets')).toBeUndefined();
    expect(commands.get('cabinets.defaults')).toBeTruthy();
  });

  it('gives new cabinets the family size, wall cabinets the floor-to-bottom, and keeps over-range tops in line', () => {
    const plan = withDefaults(emptyPlan(), { base: { width: 30, depth: 21, height: 34 }, wall: { height: 36, bottom: 60 }, tall: { height: 90 } });
    expect(placedSize(plan, kindById('cab-base')!)).toEqual({ width: 30, depth: 21, height: 34, elevation: 0 });
    // Special kinds keep their width; depth and height follow the family.
    expect(placedSize(plan, kindById('cab-sink-base')!)).toEqual({ width: 36, depth: 21, height: 34, elevation: 0 });
    expect(placedSize(plan, kindById('cab-wall')!)).toEqual({ width: 30, depth: 12, height: 36, elevation: 60 });
    const otr = placedSize(plan, kindById('cab-wall-microwave')!);
    expect(otr.elevation + otr.height).toBe(96);
    expect(placedSize(plan, kindById('cab-pantry')!).height).toBe(90);
    // Corner cabinets stay square.
    expect(placedSize(plan, kindById('cab-corner-base')!).depth).toBe(36);
  });

  it('places cabinets with the Base and Wall tools at the default sizes, backs on the wall', () => {
    const d = withDefaults(kitchenPlan(), { base: { width: 30, depth: 21 }, wall: { bottom: 60 } });
    const { app, store } = liveApp(d);
    const t = tools.get('cabinet-base')!;
    t.pointerMove!(app, ptr(80, 20));
    t.pointerDown!(app, ptr(80, 20));
    const b = store.data.objects[0];
    expect(b.width).toBe(30);
    expect(b.depth).toBe(21);
    expect(b.y - b.depth / 2).toBeCloseTo(3);
    tools.get('cabinet-wall')!.pointerDown!(app, ptr(150, 10));
    const w = store.data.objects[1];
    expect(w.elevation).toBe(60);
    expect(w.y - w.depth / 2).toBeCloseTo(3);
  });

  it('moves one set of defaults from older plans into Base, Wall and Full Height', () => {
    const d = kitchenPlan();
    d.settings.cabinets = { doorStyle: 'slab', counterThickness: 2, toeKick: false, crown: true, mat: { countertop: 'counter-marble', door: 'cabinet-navy' } };
    const store = new PlanStore();
    store.load(d);
    const s = store.data.settings.cabinets!;
    expect(s.doorStyle).toBeUndefined();
    expect(s.base?.doorStyle).toBe('slab');
    expect(s.wall?.doorStyle).toBe('slab');
    expect(s.base?.counterThickness).toBe(2);
    expect(s.wall?.counterThickness).toBeUndefined();
    expect(s.tall?.toeKick).toBe(false);
    expect(s.wall?.crown).toBe(true);
    expect(s.base?.mat?.countertop).toBe('counter-marble');
    const b = cab('cab-base', 12, 15);
    expect(opt(store.data, b, 'doorStyle')).toBe('slab');
    expect(opt(store.data, b, 'counterThickness')).toBe(2);
  });

  it('recesses the toe kick at exposed ends unless the cabinet has Flat Sides', () => {
    /** Leftmost point of the cabinet below the toe kick height. */
    const toeLeft = (props: CabinetProps, exposure = { left: true, right: true }): number => {
      const g = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, props), exposure }).build(() => new THREE.MeshBasicMaterial(), () => null);
      let min = Infinity;
      g.traverse((m) => {
        const pos = (m as THREE.Mesh).geometry?.getAttribute('position');
        if (!pos) return;
        for (let i = 0; i < pos.count; i++) if (pos.getY(i) < 3.9) min = Math.min(min, pos.getX(i));
      });
      return min;
    };
    expect(toeLeft({})).toBeCloseTo(-12 + 3);
    expect(toeLeft({ flatSides: true })).toBeCloseTo(-12);
    // Against a neighbour or a wall the toe kick runs to the side.
    expect(toeLeft({}, { left: false, right: true })).toBeCloseTo(-12);
  });

  it('applies toe kick height and depth dynamically', () => {
    const plan = withDefaults(emptyPlan(), { base: { toeHeight: 6, toeDepth: 4 } });
    const o = cab('cab-base', 0, 0);
    const items = cabinetFaces(plan, o)[0].items;
    expect(Math.min(...items.map((i) => i.y0))).toBeCloseTo(6);
    // The plinth sits 4" back from the front of the doors' plane (box front at d/2 - 3/4").
    const b = buildParts({ plan, o }).bounds();
    expect(b.min.y).toBeCloseTo(0);
    // A cabinet's own value wins.
    const own = cab('cab-base', 0, 0, {}, { toeHeight: 3 });
    expect(Math.min(...cabinetFaces(plan, own)[0].items.map((i) => i.y0))).toBeCloseTo(3);
  });

  it('switches single and double doors at the Auto Door Threshold', () => {
    const doors = (plan: PlanData, w: number): number =>
      cabinetFaces(plan, cab('cab-base', 0, 0, { width: w }))[0].items.filter((i) => i.kind === 'door').length;
    const plan = emptyPlan();
    expect(generalValue(plan, 'autoDoorThreshold')).toBe(24);
    expect(doors(plan, 24)).toBe(1);
    expect(doors(plan, 30)).toBe(2);
    plan.settings.cabinets = { autoDoorThreshold: 30 };
    expect(doors(plan, 30)).toBe(1);
    expect(autoLabel(cab('cab-base', 0, 0, { width: 30 }), plan)).toBe('B30R');
  });
});

describe('automatic fillers', () => {
  it('fills a gap of up to 3" between cabinets and runs the countertop over it', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 38, 15));
    const f = autoFillers(d, d.objects, runEnv(d, 'L1').walls.map((w) => w.poly));
    expect(f).toHaveLength(1);
    expect(f[0].counter).toBe(true);
    expect(Math.abs(polygonArea(f[0].poly.pts))).toBeCloseTo(2 * 24);
    const runs = computeRuns(runEnv(d, 'L1', undefined, undefined, { fillers: f }));
    expect(runs).toHaveLength(1);
    // One continuous 1" overhang counter from -1 to 51.
    const xs = runs[0].shapes[0].outer.map((p) => p.x);
    expect(Math.min(...xs)).toBeCloseTo(-1);
    expect(Math.max(...xs)).toBeCloseTo(51);
    expect(runsOn(d, 'L1')).toHaveLength(1);
  });

  it('leaves wider gaps alone, and respects Create Automatic Fillers and Suppress Automatic Fillers', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 40, 15));
    expect(fillersFor(d, 'L1')).toHaveLength(0);
    expect(runsOn(d, 'L1')).toHaveLength(2);
    const e = kitchenPlan();
    e.objects.push(cab('cab-base', 12, 15), cab('cab-base', 38, 15));
    e.settings.cabinets = { autoFillers: false };
    expect(fillersFor(e, 'L1')).toHaveLength(0);
    const g = kitchenPlan();
    g.objects.push(cab('cab-base', 12, 15, {}, { noAutoFillers: true }), cab('cab-base', 38, 15));
    expect(fillersFor(g, 'L1')).toHaveLength(0);
  });

  it('fills to a wall within 3" and between wall cabinets', () => {
    const d = cornerPlan();
    d.objects.push(cab('cab-base', 3 + 2 + 12, 15), cab('cab-wall', 70, 9), cab('cab-wall', 101.5, 9));
    const f = fillersFor(d, 'L1');
    expect(f.some((x) => x.other === null && x.family === 'base')).toBe(true);
    expect(f.some((x) => x.family === 'wall' && x.counter === false)).toBe(true);
  });

  it('builds the filler front, toe kick and wall filler bottom inside the gap, not in front of the run', () => {
    for (const rotation of [0, Math.PI / 2, Math.PI, -Math.PI / 2]) {
      const d = kitchenPlan();
      d.objects.push(cab('cab-base', 12, 15, { rotation }), cab('cab-base', 38, 15, { rotation }), cab('cab-wall', 12, 9, { rotation }), cab('cab-wall', 43.5, 9, { rotation }));
      // Rotate the cabinets about their own centres: place them by hand so their fronts still face each axis.
      const c = Math.cos(rotation);
      const s = Math.sin(rotation);
      for (const o of d.objects) {
        const x = o.x;
        const y = o.y;
        o.x = 200 + x * c - y * s;
        o.y = 200 + x * s + y * c;
      }
      const fills = autoFillers(d, d.objects, []);
      expect(fills).toHaveLength(2);
      for (const f of fills) {
        const owner = d.objects.find((o) => o.id === f.owner)!;
        const uy = { x: -Math.sin(owner.rotation), y: Math.cos(owner.rotation) };
        // Distance of a point behind the cabinet's front plane (positive = inside the cabinet).
        const frontAt = owner.x * uy.x + owner.y * uy.y + owner.depth / 2;
        const behind = (p: { x: number; y: number }): number => frontAt - (p.x * uy.x + p.y * uy.y);
        const solids = fillerSolids(d, f, owner);
        const front = solids[0];
        expect(front.slot).toBe('door');
        for (const p of front.pts) expect(behind(p)).toBeGreaterThanOrEqual(-1e-6);
        const deep = f.family === 'wall' ? solids[1] : solids.find((x) => x.slot === 'toe')!;
        expect(deep).toBeTruthy();
        // The toe kick plate (base) sits 3" back; a wall filler's bottom runs back to the cabinet back.
        for (const p of deep.pts) expect(behind(p)).toBeGreaterThan(0.5);
        for (const p of deep.pts) expect(behind(p)).toBeLessThanOrEqual(owner.depth + 1e-6);
      }
    }
  });

  it('closes the exposed end next to a filler (no crown or light rail there)', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-wall', 15, 9, {}, { crown: true }), cab('cab-wall', 46.5, 9, {}, { crown: true }));
    expect(fillersFor(d, 'L1')).toHaveLength(1);
  });
});

describe('blind corner cabinets', () => {
  function blindPlan(): PlanData {
    const d = cornerPlan();
    // A 36" base along the back wall in the corner, and a base along the side wall butting into its front.
    d.objects.push(cab('cab-base', 3 + 18, 15, { width: 36 }), cab('cab-base', 15, 27 + 12, { rotation: -Math.PI / 2 }));
    return d;
  }

  it('hides the covered part of the front behind a blank panel and labels it BC', () => {
    const d = blindPlan();
    const a = d.objects[0];
    const blind = blindOf(d, a, d.objects);
    expect(blind.left).toBeCloseTo(24);
    expect(blind.right).toBe(0);
    const items = cabinetFaces(d, a, { blind })[0].items;
    const panel = items.find((i) => i.kind === 'panel')!;
    expect(panel.x0).toBeCloseTo(0);
    expect(panel.x1).toBeCloseTo(24);
    expect(items.filter((i) => i.kind === 'door').every((i) => i.x0 >= 24 - 1e-6)).toBe(true);
    expect(autoLabel(a, d, { blind, blindCorner: true }).startsWith('BCB36')).toBe(true);
    expect(blindFor(d, a).left).toBeCloseTo(24);
  });

  it('is turned off by Create Automatic Blind Corner Cabinets', () => {
    const d = blindPlan();
    d.settings.cabinets = { autoBlind: false };
    expect(blindOf(d, d.objects[0], d.objects)).toEqual({ left: 0, right: 0 });
  });

  it('fills a gap of up to 3" at the corner and keeps one countertop', () => {
    const d = cornerPlan();
    d.objects.push(cab('cab-base', 3 + 18, 15, { width: 36 }), cab('cab-base', 15, 27 + 2 + 12, { rotation: -Math.PI / 2 }));
    const f = fillersFor(d, 'L1');
    expect(f).toHaveLength(1);
    expect(runsOn(d, 'L1')).toHaveLength(1);
    expect(blindFor(d, d.objects[0]).left).toBeCloseTo(24);
  });
});

describe('custom fronts (face items)', () => {
  it('reads the automatic front as rows: a drawer over an auto door', () => {
    const rows = autoRows(undefined, cab('cab-base', 0, 0));
    expect(rows.map((r) => r.type)).toEqual(['drawer', 'door']);
    expect(rows[0].h).toBeCloseTo(6);
    expect(rows[1].h).toBeUndefined();
  });

  it('lays out custom rows: heights, the flexible row, side-by-side items', () => {
    expect(rowHeights([{ type: 'drawer', h: 6 }, { type: 'door' }], 30)).toEqual([6, 24]);
    expect(rowHeights([{ type: 'drawer', h: 6 }, { type: 'drawer', h: 10 }], 30)).toEqual([6, 24]);
    const o = cab('cab-base', 0, 0, { width: 30 }, { face: [{ type: 'drawer', h: 6, n: 2 }, { type: 'opening' }] });
    const items = cabinetFaces(undefined, o)[0].items;
    expect(items.filter((i) => i.kind === 'drawer')).toHaveLength(2);
    expect(items.filter((i) => i.kind === 'opening')).toHaveLength(1);
    // Auto doors in a custom row follow the threshold; fixed types do not.
    const auto = rowsToItems(o, undefined, [{ type: 'door' }], 0, 30, 4, 34.5);
    expect(auto.filter((i) => i.kind === 'door')).toHaveLength(2);
    const left = rowsToItems(o, undefined, [{ type: 'door-left' }], 0, 30, 4, 34.5);
    expect(left).toHaveLength(1);
    expect(left[0].hinge).toBe('left');
  });

  it('labels a custom front of drawers only as a drawer bank', () => {
    const bank = cab('cab-base', 0, 0, {}, { face: [{ type: 'drawer', h: 6 }, { type: 'drawer', h: 10 }, { type: 'drawer' }] });
    expect(autoLabel(bank)).toBe('3DB24');
    const mixed = cab('cab-drawer-base', 0, 0, { width: 15 }, { face: [{ type: 'drawer', h: 6 }, { type: 'door', hinge: 'left' }] });
    expect(autoLabel(mixed)).toBe('B15L');
  });

  it('builds a custom front in 3D (an opening shows the inside)', () => {
    const o = cab('cab-base', 0, 0, {}, { face: [{ type: 'false-drawer', h: 6 }, { type: 'opening' }] });
    const p = buildParts({ plan: undefined, o });
    expect(p.triangles).toBeGreaterThan(50);
    expect(p.slots()).not.toContain('hardware');
  });

  it('gives a face item its own door or drawer style', () => {
    const rows = (style?: 'slab' | 'raised'): CabinetProps => ({ doorStyle: 'shaker', face: [{ type: 'drawer', h: 8, style }, { type: 'door', style }] });
    const items = cabinetFaces(undefined, cab('cab-base', 0, 0, {}, rows('slab')))[0].items;
    expect(items.every((i) => i.style === 'slab')).toBe(true);
    const shaker = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, rows()) }).triangles;
    const slab = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, rows('slab')) }).triangles;
    const raised = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, rows('raised')) }).triangles;
    expect(slab).toBeLessThan(shaker);
    expect(raised).toBeGreaterThan(shaker);
  });
});

describe('door display in plan', () => {
  function prims(plan: PlanData | undefined, o: PlacedObject): { layer: string }[] {
    const d = new DrawingBuilder('cabinets');
    drawCabinetSymbol(d, plan, o, frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored));
    return d.prims;
  }

  it('does not draw closed doors and drawers by default', () => {
    expect(prims(emptyPlan(), cab('cab-base', 0, 0)).some((p) => p.layer === DOORS_LAYER)).toBe(false);
    expect(prims(emptyPlan(), cab('cab-island', 0, 0)).some((p) => p.layer === DOORS_LAYER)).toBe(false);
  });

  it('draws open doors, and closed fronts when Show Closed Doors/Drawers is on, on their own layer', () => {
    const open = prims(emptyPlan(), cab('cab-base', 0, 0, {}, { openDoors: true }));
    expect(open.some((p) => p.layer === DOORS_LAYER)).toBe(true);
    expect(open.filter((p) => p.layer !== DOORS_LAYER).some((p) => p.layer !== 'cabinets')).toBe(false);
    const plan = withDefaults(emptyPlan(), { showClosedFronts: true });
    expect(prims(plan, cab('cab-base', 0, 0)).some((p) => p.layer === DOORS_LAYER)).toBe(true);
  });

  it('opens doors in 3D past the front', () => {
    const o = cab('cab-base', 0, 0, { width: 15 }, { openDoors: true });
    const b = buildParts({ plan: undefined, o }).bounds();
    expect(b.max.z).toBeGreaterThan(o.depth / 2 + 10);
  });
});

describe('shaker doors', () => {
  it('stand the frame proud of a bevelled, recessed panel', () => {
    const slab = buildParts({ plan: undefined, o: cab('cab-wall', 0, 0, {}, { doorStyle: 'slab' }) });
    const shaker = buildParts({ plan: undefined, o: cab('cab-wall', 0, 0, {}, { doorStyle: 'shaker' }) });
    expect(shaker.slots()).toContain('door-shade');
    expect(shaker.triangles).toBeGreaterThan(slab.triangles + 40);
  });
});

describe('custom countertops', () => {
  function islandPlan(): PlanData {
    const d = emptyPlan();
    d.objects.push(cab('cab-base', 120, 110), cab('cab-sink-base', 150, 110), cab('cab-base', 120, 134, { rotation: Math.PI }));
    const t: CustomCountertop = {
      id: 'ct1',
      levelId: 'L1',
      pts: [
        { x: 96, y: 96 },
        { x: 180, y: 96 },
        { x: 180, y: 148 },
        { x: 96, y: 148 },
      ],
      waterfall: [3],
    };
    d.countertops = [t, { id: 'h1', levelId: 'L1', hole: true, pts: [{ x: 110, y: 120 }, { x: 125, y: 120 }, { x: 125, y: 130 }, { x: 110, y: 130 }] }];
    return d;
  }

  it('replaces the automatic countertops of the cabinets under it', () => {
    const d = islandPlan();
    expect(runsOn(d, 'L1')).toHaveLength(0);
    const t = d.countertops![0];
    expect(countertopLevels(d, t)).toEqual({ bottom: 34.5, thickness: 1.5 });
    // The counter hole and the sink's two bowls.
    expect(countertopHoles(d, t)).toHaveLength(3);
    const w = waterfalls(t, 1.5);
    expect(w).toHaveLength(1);
    expect(Math.abs(polygonArea(w[0]))).toBeCloseTo(52 * 1.5);
    // Inside the edge x = 96.
    expect(Math.min(...w[0].map((p) => p.x))).toBeCloseTo(96);
    expect(Math.max(...w[0].map((p) => p.x))).toBeCloseTo(97.5);
  });

  it('uses the base defaults with no cabinet below, or its own height and thickness', () => {
    const d = withDefaults(emptyPlan(), { base: { height: 30, counterThickness: 2 } });
    const t: CustomCountertop = { id: 'c', levelId: 'L1', pts: [{ x: 0, y: 0 }, { x: 24, y: 0 }, { x: 24, y: 24 }, { x: 0, y: 24 }] };
    expect(countertopLevels(d, t)).toEqual({ bottom: 30, thickness: 2 });
    expect(countertopLevels(d, { ...t, bottom: 40, thickness: 1 })).toEqual({ bottom: 40, thickness: 1 });
  });

  it('draws countertops with the Custom Countertop tool (click for 2 x 2) and refuses holes outside one', () => {
    const { app, store, toasts } = liveApp(kitchenPlan());
    const t = tools.get('custom-countertop')!;
    t.pointerDown!(app, ptr(50, 60));
    t.pointerUp!(app, ptr(50, 60));
    expect(store.data.countertops).toHaveLength(1);
    expect(Math.abs(polygonArea(store.data.countertops![0].pts))).toBeCloseTo(576);
    const h = tools.get('counter-hole')!;
    h.pointerDown!(app, ptr(200, 100));
    h.pointerUp!(app, ptr(200, 100));
    expect(store.data.countertops).toHaveLength(1);
    expect(toasts.some((m) => /inside a Custom Countertop/.test(m))).toBe(true);
    store.undo();
    expect(store.data.countertops ?? []).toHaveLength(0);
  });

  it('generates a custom countertop from selected base cabinets', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 36, 15));
    const { app, store, selection } = liveApp(d);
    expect(runsOn(store.data, 'L1')).toHaveLength(1);
    const tool = editTools.get('cabinets.generateCountertop')!;
    const refs = [{ type: 'object', id: d.objects[0].id }];
    expect(tool.appliesTo!(app, refs)).toBe(true);
    tool.run!(app, refs);
    expect(store.data.countertops).toHaveLength(1);
    expect(Math.abs(polygonArea(store.data.countertops![0].pts))).toBeCloseTo(50 * 25);
    expect(runsOn(store.data, 'L1')).toHaveLength(0);
    expect(selection).toHaveLength(1);
  });

  it('drops custom countertops on a deleted floor', () => {
    const d = kitchenPlan();
    addLevel(d, 'above');
    const up = d.levels[1].id;
    d.countertops = [{ id: 'x', levelId: up, pts: [{ x: 0, y: 0 }, { x: 24, y: 0 }, { x: 24, y: 24 }] }];
    const store = new PlanStore();
    store.load(d);
    store.commit((x) => (x.levels = x.levels.filter((l) => l.id !== up)));
    expect(store.data.countertops ?? []).toHaveLength(0);
  });
});

describe('appliances bump against cabinets', () => {
  registerCatalogItem({
    id: 'test-dishwasher',
    name: 'Test Dishwasher',
    category: 'Appliances/Kitchen',
    width: 24,
    depth: 24,
    height: 34,
    symbol() {},
    model: () => {
      throw new Error('no model in tests');
    },
  });

  it('pushes a dishwasher placed over a cabinet out to its side', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15), cab('cab-sink-base', 42, 15));
    const { app, store } = liveApp(d);
    startPlacing(app, 'test-dishwasher');
    tools.get('place-object')!.pointerDown!(app, ptr(65, 15));
    const dw = store.data.objects.find((o) => o.catalogId === 'test-dishwasher')!;
    expect(dw.x - dw.width / 2).toBeCloseTo(60);
    // The counter continues over it.
    expect(runsOn(store.data, 'L1')).toHaveLength(1);
  });

  it('lets a refrigerator go into a refrigerator surround', () => {
    registerCatalogItem({
      id: 'test-fridge',
      name: 'Test Refrigerator',
      category: 'Appliances/Kitchen',
      width: 36,
      depth: 24,
      height: 70,
      symbol() {},
      model: () => {
        throw new Error('no model in tests');
      },
    });
    const d = kitchenPlan();
    d.objects.push(cab('cab-fridge', 100, 15));
    const { app, store } = liveApp(d);
    startPlacing(app, 'test-fridge');
    tools.get('place-object')!.pointerDown!(app, ptr(100, 15));
    const f = store.data.objects.find((o) => o.catalogId === 'test-fridge')!;
    expect(f.x).toBeCloseTo(100);
  });

  it('snaps a dragged appliance to the cabinet beside it', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15));
    d.objects.push({ id: 'dw', levelId: 'L1', catalogId: 'test-dishwasher', x: 60, y: 15, rotation: 0, width: 24, depth: 24, height: 34, elevation: 0 });
    const { app, store } = liveApp(d);
    store.beginPreview();
    const s = entityTypes.get('object')!.drag!(app, 'dw', { x: 60, y: 15 })!;
    store.preview(() => s.move({ x: 37, y: 16 }, ptr(37, 16)));
    store.endPreview();
    const o = store.object('dw')!;
    expect(o.x - 12).toBeCloseTo(24);
    expect(o.y).toBeCloseTo(15);
  });
});

describe('Cabinet tools', () => {
  it('makes a corner cabinet when clicked into an inside wall corner', () => {
    const { app, store } = liveApp(cornerPlan());
    const t = tools.get('cabinet-base')!;
    t.pointerMove!(app, ptr(8, 10));
    t.pointerDown!(app, ptr(8, 10));
    const c = store.data.objects[0];
    expect(c.catalogId).toBe('cab-corner-base');
    expect(c.x - c.width / 2).toBeCloseTo(3);
    expect(c.y - c.depth / 2).toBeCloseTo(3);
    // Away from the corner it is a standard cabinet.
    t.pointerDown!(app, ptr(120, 10));
    expect(store.data.objects[1].catalogId).toBe('cab-base');
  });

  it('places a narrower cabinet in a narrow space, down to the Minimum Cabinet Width', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 12 + 12 + 20 + 12, 15));
    const { app, store, toasts } = liveApp(d);
    const t = tools.get('cabinet-base')!;
    t.pointerMove!(app, ptr(34, 15));
    t.pointerDown!(app, ptr(34, 15));
    const placed = store.data.objects[2];
    // 20" gap, 3" Resize Increment: an 18" cabinet against one side.
    expect(placed.width).toBe(18);
    const e = kitchenPlan();
    e.objects.push(cab('cab-base', 12, 15), cab('cab-base', 12 + 12 + 8 + 12, 15));
    const l = liveApp(e);
    tools.get('cabinet-base')!.pointerDown!(l.app, ptr(28, 15));
    expect(l.store.data.objects).toHaveLength(2);
    expect(l.toasts.length + toasts.length).toBeGreaterThan(0);
  });

  it('places islands free-standing, with an island hint', () => {
    const { app, store } = liveApp(kitchenPlan());
    const t = tools.get('cabinet-island')!;
    t.activate!(app);
    expect(t.hint!(app)).toMatch(/stands free/);
    expect(t.hint!(app)).not.toMatch(/backs onto the nearest wall/);
    t.pointerDown!(app, ptr(60, 30));
    const o = store.data.objects[0];
    expect(o.catalogId).toBe('cab-island');
    expect(o.x).toBe(60);
    expect(o.y).toBe(30);
  });

  it('places fillers, shelves and partitions', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15));
    const { app, store } = liveApp(d);
    tools.get('cabinet-filler')!.pointerDown!(app, ptr(26, 15));
    const f = store.data.objects[1];
    expect(f.catalogId).toBe('cab-filler-base');
    expect(f.width).toBe(3);
    expect(f.x - 1.5).toBeCloseTo(24);
    expect(autoLabel(f)).toBe('BF3');
    // The filler carries the countertop on.
    expect(runsOn(store.data, 'L1')).toHaveLength(1);
    tools.get('shelf')!.pointerDown!(app, ptr(100, 10));
    const s = store.data.objects[2];
    expect(s.catalogId).toBe('cab-shelf');
    expect(s.elevation).toBe(60);
    expect(autoLabel(s)).toBe('');
    tools.get('partition')!.pointerDown!(app, ptr(150, 15));
    expect(store.data.objects[3].catalogId).toBe('cab-partition');
  });

  it('turns a cabinet into a filler and back (Filler checkbox)', () => {
    const o = cab('cab-wall', 0, 9, { width: 6 });
    setFiller(o, true);
    expect(o.catalogId).toBe('cab-filler-wall');
    expect(o.width).toBe(6);
    expect(o.elevation).toBe(54);
    setFiller(o, false);
    expect(o.catalogId).toBe('cab-wall');
  });
});

describe('edit tools and resizing', () => {
  it('opens and closes cabinet doors as one undo step each', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15));
    const { app, store } = liveApp(d);
    const refs = [{ type: 'object', id: d.objects[0].id }];
    const open = editTools.get('cabinets.openDoors')!;
    expect(open.enabled!(app, refs)).toBe(true);
    open.run!(app, refs);
    expect((store.object(refs[0].id)!.props as CabinetProps).openDoors).toBe(true);
    expect(open.enabled!(app, refs)).toBe(false);
    editTools.get('cabinets.closeDoors')!.run!(app, refs);
    expect((store.object(refs[0].id)!.props as CabinetProps).openDoors).toBeUndefined();
    store.undo();
    expect((store.object(refs[0].id)!.props as CabinetProps).openDoors).toBe(true);
  });

  it('sets a standard cabinet as its family default (not special shapes)', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-wall', 20, 9, { width: 33, height: 36, elevation: 57 }, { doorStyle: 'slab', crown: true, mat: { door: 'cabinet-navy' } }), cab('cab-corner-base', 100, 21));
    const { app, store } = liveApp(d);
    const tool = editTools.get('cabinets.setAsDefault')!;
    expect(tool.appliesTo!(app, [{ type: 'object', id: d.objects[1].id }])).toBe(false);
    const refs = [{ type: 'object', id: d.objects[0].id }];
    expect(tool.appliesTo!(app, refs)).toBe(true);
    tool.run!(app, refs);
    const w = store.data.settings.cabinets!.wall!;
    expect([w.width, w.height, w.bottom, w.doorStyle, w.crown, w.mat?.door]).toEqual([33, 36, 57, 'slab', true, 'cabinet-navy']);
    expect(placedSize(store.data, kindById('cab-wall')!)).toMatchObject({ width: 33, height: 36, elevation: 57 });
    store.undo();
    expect(store.data.settings.cabinets?.wall).toBeUndefined();
  });

  it('resizes by the Resize Increment when chosen, keeping the opposite side', () => {
    const d = withDefaults(kitchenPlan(), { useResizeIncrement: true, resizeIncrement: 3 });
    d.objects.push(cab('cab-base', 112, 15));
    const { app, store } = liveApp(d);
    const id = d.objects[0].id;
    const hs = entityTypes.get('object')!.handles!(app, id);
    const right = hs.find((h) => h.kind === 'edge' && Math.abs(h.p.x - 124) < 0.01)!;
    store.beginPreview();
    const s = right.drag(app, right.p);
    store.preview(() => s.move({ x: 129.4, y: 15 }, ptr(129.4, 15)));
    store.endPreview();
    const o = store.object(id)!;
    expect(o.width).toBe(30);
    expect(o.x - o.width / 2).toBeCloseTo(100);
  });
});

describe('per-side countertop overhangs', () => {
  it('uses each side’s own overhang where the counter is exposed', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15, {}, { overhangSides: { front: 2, left: 4, right: 0 } }));
    const [run] = computeRuns(runEnv(d, 'L1'));
    const xs = run.shapes[0].outer.map((p) => p.x);
    const ys = run.shapes[0].outer.map((p) => p.y);
    expect(Math.min(...xs)).toBeCloseTo(-4);
    expect(Math.max(...xs)).toBeCloseTo(24);
    expect(Math.max(...ys)).toBeCloseTo(29);
  });
});

describe('countertop corner treatment', () => {
  it('clips or rounds only the exposed outside corners, by the cabinet at each corner', () => {
    const area = (corner?: 'clipped' | 'rounded', width = 2): number => {
      const d = kitchenPlan();
      d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 36, 15, {}, corner ? { counterCorner: corner, counterCornerWidth: width } : {}));
      const [run] = computeRuns(runEnv(d, 'L1'));
      return Math.abs(polygonArea(run.shapes[0].outer));
    };
    const square = area();
    // Only the right cabinet's exposed front corner (its back corner is against the wall).
    expect(square - area('clipped')).toBeCloseTo(2, 3);
    const lost = square - area('rounded');
    expect(lost).toBeGreaterThan(4 - Math.PI - 0.05);
    expect(lost).toBeLessThan(4 - Math.PI + 0.05);
  });

  it('rounds all four corners of a free-standing island from the Base Cabinet Defaults', () => {
    const d = withDefaults(emptyPlan(), { base: { counterCorner: 'rounded', counterCornerWidth: 3 } });
    d.objects.push(cab('cab-island', 100, 100));
    const [run] = computeRuns(runEnv(d, 'L1'));
    const o = d.objects[0];
    const full = (o.width + 2) * (o.depth + 2);
    expect(full - Math.abs(polygonArea(run.shapes[0].outer))).toBeCloseTo(4 * 9 * (1 - Math.PI / 4), 0);
    expect(run.shapes[0].outer.length).toBeGreaterThan(20);
  });
});

describe('countertop edge profiles', () => {
  it('rounds or chamfers the edges without growing the outline or the thickness', () => {
    const sq = [
      { x: 0, y: 0 },
      { x: 48, y: 0 },
      { x: 48, y: 25 },
      { x: 0, y: 25 },
    ];
    for (const edge of ['square', 'eased', 'bevel', 'bullnose'] as const) {
      const g = counterGeometry(sq, 34.5, 36, [], edge)!;
      g.computeBoundingBox();
      const b = g.boundingBox!;
      expect(b.min.x, edge).toBeCloseTo(0);
      expect(b.max.x, edge).toBeCloseTo(48);
      expect(b.min.z, edge).toBeCloseTo(0);
      expect(b.max.z, edge).toBeCloseTo(25);
      expect(b.min.y, edge).toBeCloseTo(34.5);
      expect(b.max.y, edge).toBeCloseTo(36);
    }
  });
});

describe('base molding', () => {
  it('runs along the toe kick, or in front of the doors without one, and from the Base defaults', () => {
    const plain = buildParts({ plan: undefined, o: cab('cab-base', 0, 0) });
    const onToe = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, { baseMolding: true }) });
    expect(onToe.triangles).toBeGreaterThan(plain.triangles);
    // On the toe kick it stays behind the doors and returns along the exposed ends (in the end recess, or proud of Flat Sides).
    expect(onToe.bounds().max.z).toBeCloseTo(plain.bounds().max.z);
    expect(onToe.bounds().min.x).toBeCloseTo(-12);
    const flat = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, { baseMolding: true, flatSides: true }) });
    expect(flat.bounds().min.x).toBeCloseTo(-12.5);
    const noToe = buildParts({ plan: undefined, o: cab('cab-base', 0, 0, {}, { baseMolding: true, toeKick: false, hardware: 'none' }) });
    expect(noToe.bounds().max.z).toBeCloseTo(12.5);
    // Walls never take one; the Base Cabinet Defaults turn it on for new cabinets.
    expect(opt(withDefaults(emptyPlan(), { base: { baseMolding: true } }), cab('cab-base', 0, 0), 'baseMolding')).toBe(true);
    expect(opt(withDefaults(emptyPlan(), { base: { baseMolding: true } }), cab('cab-wall', 0, 0), 'baseMolding')).toBe(false);
  });

  it('continues across automatic fillers', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15, {}, { baseMolding: true }), cab('cab-base', 38, 15, {}, { baseMolding: true }));
    const [f] = fillersFor(d, 'L1');
    const owner = d.objects.find((o) => o.id === f.owner)!;
    expect(fillerSolids(d, f, owner)).toHaveLength(3);
  });
});

describe('Suppress Adjacent Room Moldings', () => {
  it('stops room moldings behind base cabinets by default, and follows the cabinet’s own setting', () => {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 168 },
      { x: 0, y: 168 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    d.objects.push(cab('cab-base', 100, 15), cab('cab-wall', 160, 9, { height: 42 }));
    const len = (y0: number, y1: number): number => {
      const s = new PlanStore();
      s.load(d);
      return runsLength(roomRuns(s, s.rooms('L1')[0], y0, y1));
    };
    expect(suppressesRoomMoldings(d.objects[0])).toBe(true);
    expect(suppressesRoomMoldings(d.objects[1])).toBe(false);
    const base = len(0, 3.5);
    const crown = len(92, 96);
    (d.objects[0].props as CabinetProps).suppressRoomMoldings = false;
    expect(len(0, 3.5) - base).toBeCloseTo(24);
    // A wall cabinet up to the ceiling stops the crown when asked to.
    (d.objects[1].props as CabinetProps).suppressRoomMoldings = true;
    expect(crown - len(92, 96)).toBeCloseTo(30);
  });
});

describe('side panels and peninsula backs', () => {
  it('applies Paneled ends and Match Front backs outside the box', () => {
    const o = cab('cab-base', 0, 0, {}, { sides: { left: 'paneled', back: 'match-front' } });
    const faces = cabinetFaces(undefined, o);
    expect(faces.map((f) => f.side)).toEqual(['front', 'back', 'left']);
    const b = buildParts({ plan: undefined, o }).bounds();
    expect(b.min.x).toBeCloseTo(-12 - 0.75);
    expect(b.min.z).toBeLessThan(-12 - 0.5);
  });
});

describe('countertop pieces per cabinet', () => {
  it('splits a run counter (with a filler and an edge profile) into exact pieces over each cabinet', () => {
    const d = kitchenPlan();
    // B24 at 0..24, 2" filler, B24 at 26..50, SB36 at 50..86.
    d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 38, 15), cab('cab-sink-base', 68, 15));
    const fillers = fillersFor(d, 'L1');
    expect(fillers).toHaveLength(1);
    const [run] = computeRuns(runEnv(d, 'L1', undefined, undefined, { fillers }));
    expect(run.members).toHaveLength(3);
    const s = run.shapes[0];
    const geo = counterGeometry(s.outer, 34.5, 36, s.holes, 'bevel')!;
    const pieces = splitByCells(geo, run.cells, run.rep);
    expect([...pieces.keys()].sort()).toEqual(d.objects.map((o) => o.id).sort());
    // Nothing lost or doubled.
    const total = [...pieces.values()].reduce((a, g) => a + surfaceArea(g), 0);
    expect(total).toBeCloseTo(surfaceArea(geo), 3);
    const xr = (id: string): [number, number] => {
      const g = pieces.get(id)!;
      g.computeBoundingBox();
      return [g.boundingBox!.min.x, g.boundingBox!.max.x];
    };
    const [a, b, c] = d.objects.map((o) => o.id);
    // The first cabinet takes its end overhang and the filler beside it.
    expect(xr(a)[0]).toBeCloseTo(-1);
    expect(xr(a)[1]).toBeCloseTo(26);
    expect(xr(b)[0]).toBeCloseTo(26);
    expect(xr(b)[1]).toBeCloseTo(50);
    expect(xr(c)[0]).toBeCloseTo(50);
    expect(xr(c)[1]).toBeCloseTo(87);
  });

  it('gives the inside corner of an L-shaped run to the corner cabinet', () => {
    const d = cornerPlan();
    d.objects.push(cab('cab-corner-base', 3 + 18, 3 + 18), cab('cab-base', 3 + 36 + 12, 15), cab('cab-base', 15, 3 + 36 + 12, { rotation: -Math.PI / 2 }));
    const [run] = computeRuns(runEnv(d, 'L1'));
    expect(run.members).toHaveLength(3);
    const s = run.shapes[0];
    const geo = counterGeometry(s.outer, 34.5, 36, s.holes, 'square')!;
    const pieces = splitByCells(geo, run.cells, run.rep);
    expect(pieces.size).toBe(3);
    const total = [...pieces.values()].reduce((a, g) => a + surfaceArea(g), 0);
    expect(total).toBeCloseTo(surfaceArea(geo), 3);
    const corner = pieces.get(d.objects[0].id)!;
    corner.computeBoundingBox();
    expect(corner.boundingBox!.max.x).toBeLessThanOrEqual(39 + 1e-6);
    expect(corner.boundingBox!.max.z).toBeLessThanOrEqual(39 + 1e-6);
  });
});
