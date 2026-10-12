// Cabinets: models, labels, countertop runs, snapping and plan normalisation (no DOM).

import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlacedObject, type PlanData } from '../../core/model';
import '../walls/index';
import './index';
import { autoLabel } from './labels';
import { cabinetFaces } from './fronts';
import { buildParts } from './model3d';
import { computeRuns, runEnv, runGroups } from './runs';
import { planFootprint } from './shapes';
import { snapCabinet } from './snap';
import { KINDS, kindById, type CabinetProps } from './spec';
import { estimateLines, scheduleRows } from './report';
import { polygonArea } from '../../core/geometry';
import type { App } from '../../core/app';
import { entityTypes, features, propsProviders, tools, type Field, type PropSection, type ToolPointer } from '../../core/registry';
import { startPlacing } from '../../core/catalog';
import { addLevel } from '../../core/model';

let seq = 0;
function cab(catalogId: string, x: number, y: number, extra: Partial<PlacedObject> = {}, props: CabinetProps = {}): PlacedObject {
  const k = kindById(catalogId)!;
  seq += 1;
  return {
    id: `c${seq}`,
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

function bounds(pts: { x: number; y: number }[]): { minX: number; maxX: number; minY: number; maxY: number } {
  return {
    minX: Math.min(...pts.map((p) => p.x)),
    maxX: Math.max(...pts.map((p) => p.x)),
    minY: Math.min(...pts.map((p) => p.y)),
    maxY: Math.max(...pts.map((p) => p.y)),
  };
}

/** A plan with a 6" wall whose inside face is at y = 3, from x = -100 to 300. */
function kitchenPlan(): PlanData {
  const d = emptyPlan();
  addWall(d, 'L1', { x: -100, y: 0 }, { x: 300, y: 0 }, 6, 96);
  return d;
}

describe('cabinet models', () => {
  for (const k of KINDS) {
    const widths = [...new Set([Math.min(...k.widths), k.width, Math.max(...k.widths)])];
    for (const w of widths) {
      it(`${k.id} at ${w}" stays inside its box`, () => {
        const o = cab(k.id, 0, 0, { width: w, depth: k.type === 'corner' || k.type === 'wall-corner' ? Math.max(k.depth, w) : k.depth });
        const p = buildParts({ plan: undefined, o });
        const b = p.bounds();
        expect(b.isEmpty()).toBe(false);
        const hw = o.width / 2;
        const hd = o.depth / 2;
        // Across the width: from side to side (crown/rails are off by default).
        expect(b.min.x).toBeGreaterThanOrEqual(-hw - 0.01);
        expect(b.max.x).toBeLessThanOrEqual(hw + 0.01);
        expect(b.min.x).toBeLessThan(-hw + 1);
        expect(b.max.x).toBeGreaterThan(hw - 1);
        // Depth: back at -d/2; doors flush with the front, pulls stand off up to ~1.5".
        expect(b.min.z).toBeGreaterThanOrEqual(-hd - 0.01);
        // Islands keep their seating overhang (behind the box) open, apart from corbels.
        expect(b.min.z).toBeLessThan(-hd + (k.type === 'island' ? 12 : 1));
        const microwave = k.type === 'wall-microwave';
        expect(b.max.z).toBeLessThanOrEqual(hd + (microwave ? 5 : 2));
        // Height: floor (or the microwave below a wall cabinet) to the box top; sinks and faucets above a counter.
        expect(b.min.y).toBeGreaterThanOrEqual(microwave ? -16.5 : -0.01);
        expect(b.max.y).toBeGreaterThanOrEqual(o.height - 0.01);
        const hasFaucet = !!(k.type === 'sink' || k.family === 'vanity');
        expect(b.max.y).toBeLessThanOrEqual(o.height + (hasFaucet ? 20 : 0.01));
        expect(p.triangles).toBeLessThan(9000);
      });
    }
  }

  it('adds crown molding only on exposed ends', () => {
    const o = cab('cab-wall', 0, 0, {}, { crown: true });
    const both = buildParts({ plan: undefined, o, exposure: { left: true, right: true } }).bounds();
    const none = buildParts({ plan: undefined, o, exposure: { left: false, right: false } }).bounds();
    expect(both.max.y).toBeGreaterThan(o.height + 3);
    expect(both.min.x).toBeLessThan(-o.width / 2 - 1);
    expect(none.min.x).toBeGreaterThanOrEqual(-o.width / 2 - 0.01);
  });

  it('puts one door on openings up to the 24" Auto Door Threshold and two above it', () => {
    const doors = (o: PlacedObject): number =>
      cabinetFaces(undefined, o)
        .flatMap((f) => f.items)
        .filter((i) => i.kind === 'door').length;
    expect(doors(cab('cab-base', 0, 0, { width: 15 }))).toBe(1);
    expect(doors(cab('cab-base', 0, 0, { width: 24 }))).toBe(1);
    expect(doors(cab('cab-base', 0, 0, { width: 27 }))).toBe(2);
    expect(doors(cab('cab-wall', 0, 0, { width: 36 }))).toBe(2);
    const drawers = cabinetFaces(undefined, cab('cab-drawer-base', 0, 0))[0].items.filter((i) => i.kind === 'drawer');
    expect(drawers).toHaveLength(3);
    // Drawer fronts fill the face from the toe kick to the top.
    expect(Math.min(...drawers.map((i) => i.y0))).toBeCloseTo(4);
    expect(Math.max(...drawers.map((i) => i.y1))).toBeCloseTo(34.5);
  });
});

describe('auto labels', () => {
  const L = (id: string, extra: Partial<PlacedObject> = {}, props: CabinetProps = {}): string => autoLabel(cab(id, 0, 0, extra, props));
  it('labels base cabinets', () => {
    expect(L('cab-base')).toBe('B24R');
    expect(L('cab-base', { width: 30 })).toBe('B30');
    expect(L('cab-base', { width: 15 })).toBe('B15R');
    expect(L('cab-base', { width: 15 }, { hinge: 'left' })).toBe('B15L');
    expect(L('cab-base', { depth: 21, width: 30 })).toBe('B3021');
    expect(L('cab-base', { height: 30, width: 30 })).toBe('B302430');
    expect(L('cab-sink-base')).toBe('SB36');
    expect(L('cab-sink-base', { width: 24 })).toBe('SB24R');
    expect(L('cab-drawer-base')).toBe('3DB18');
    expect(L('cab-drawer-base', {}, { drawers: 4 })).toBe('4DB18');
    expect(L('cab-corner-base')).toBe('LSB36');
    expect(L('cab-corner-base', { width: 42, depth: 24 }, { cornerType: 'blind' })).toBe('BCB42');
    expect(L('cab-end-base')).toBe('EB12R');
    expect(L('cab-end-base', { mirrored: true })).toBe('EB12L');
  });
  it('labels wall, full height, bath and island cabinets', () => {
    expect(L('cab-wall')).toBe('W3030');
    expect(L('cab-wall', { height: 42 })).toBe('W3042');
    expect(L('cab-wall', { width: 36, height: 15, depth: 24 })).toBe('W361524');
    expect(L('cab-wall-glass')).toBe('W3036');
    expect(L('cab-wall-corner')).toBe('DCW2430');
    expect(L('cab-wall-open')).toBe('OSW3030');
    expect(L('cab-wall-microwave')).toBe('W3018');
    expect(L('cab-pantry')).toBe('U2484');
    expect(L('cab-pantry', { height: 96 })).toBe('U2496');
    expect(L('cab-oven')).toBe('OTC3384');
    expect(L('cab-fridge')).toBe('RTC3984');
    expect(L('cab-linen')).toBe('U182184');
    expect(L('cab-vanity')).toBe('V36');
    expect(L('cab-vanity-double')).toBe('V72');
    expect(L('cab-island')).toBe('ISL7236');
  });
});

describe('countertop runs', () => {
  function setup(): { d: PlanData; ids: string[]; island: PlacedObject } {
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    const b = cab('cab-sink-base', 42, 15);
    const c = cab('cab-drawer-base', 69, 15);
    const island = cab('cab-island', 40, 120);
    d.objects.push(a, b, c, island);
    return { d, ids: [a.id, b.id, c.id], island };
  }

  it('merges three touching base cabinets into one run, and the island into its own', () => {
    const { d, ids, island } = setup();
    const runs = computeRuns(runEnv(d, 'L1'));
    expect(runs).toHaveLength(2);
    const run = runs.find((r) => r.members.length === 3)!;
    expect(new Set(run.members)).toEqual(new Set(ids));
    expect(run.shapes).toHaveLength(1);
    const s = run.shapes[0];
    const bb = bounds(s.outer);
    // 1" overhang on both exposed ends and the front, none at the wall.
    expect(bb.minX).toBeCloseTo(-1);
    expect(bb.maxX).toBeCloseTo(79);
    expect(bb.minY).toBeCloseTo(3);
    expect(bb.maxY).toBeCloseTo(28);
    // A single rectangle: the joints between cabinets cancelled out.
    expect(s.outer).toHaveLength(4);
    expect(Math.abs(polygonArea(s.outer))).toBeCloseTo(80 * 25);
    // The double sink cuts two holes.
    expect(s.holes).toHaveLength(2);
    expect(run.area).toBeLessThan(80 * 25);
    // A 4" backsplash along the wall.
    expect(run.splashes.length).toBeGreaterThan(0);
    const sp = run.splashes[0];
    expect(sp.height).toBe(4);
    expect(Math.abs(sp.a.x - sp.b.x)).toBeCloseTo(80);
    const isl = runs.find((r) => r.members.includes(island.id))!;
    const ib = bounds(isl.shapes[0].outer);
    expect(ib.maxX - ib.minX).toBeCloseTo(74);
    expect(ib.maxY - ib.minY).toBeCloseTo(38);
    expect(isl.splashes).toHaveLength(0);
  });

  it('splits runs at a material change or a height change', () => {
    const { d, ids } = setup();
    (d.objects.find((o) => o.id === ids[2])!.props as CabinetProps).mat = { countertop: 'counter-butcher-block' };
    expect(computeRuns(runEnv(d, 'L1'))).toHaveLength(3);
    const { d: d2, ids: ids2 } = setup();
    d2.objects.find((o) => o.id === ids2[0])!.height = 30;
    expect(computeRuns(runEnv(d2, 'L1'))).toHaveLength(3);
  });

  it('stops the end overhang at a side wall and runs the counter to it', () => {
    const d = kitchenPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 0, y: 200 }, 6, 96); // inside face at x = 3
    const a = cab('cab-base', 3 + 12 + 1, 15); // 1" gap to the side wall
    d.objects.push(a);
    const [run] = computeRuns(runEnv(d, 'L1'));
    const bb = bounds(run.shapes[0].outer);
    expect(bb.minX).toBeCloseTo(3);
    expect(bb.maxX).toBeCloseTo(29);
    // Backsplash on the back and on the side against the wall.
    expect(run.splashes.length).toBe(2);
  });

  it('wraps an L-shaped lazy susan corner run', () => {
    const d = kitchenPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 0, y: 200 }, 6, 96);
    const corner = cab('cab-corner-base', 3 + 18, 3 + 18);
    const right = cab('cab-base', 3 + 36 + 12, 15);
    // Along the side wall, facing +x: rotated so its back is on the wall at x = 3.
    const down = cab('cab-base', 15, 3 + 36 + 12, { rotation: -Math.PI / 2 });
    d.objects.push(corner, right, down);
    const runs = computeRuns(runEnv(d, 'L1'));
    expect(runs).toHaveLength(1);
    expect(runs[0].members).toHaveLength(3);
    // An L outline: 6 corners.
    expect(runs[0].shapes[0].outer).toHaveLength(6);
    expect(runGroups(d, 'L1')).toHaveLength(1);
  });

  it('gives an undercounter appliance a countertop between cabinets', () => {
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    const dw: PlacedObject = { id: 'dw', levelId: 'L1', catalogId: 'x-dishwasher', x: 36, y: 15, rotation: 0, width: 24, depth: 24, height: 34, elevation: 0 };
    const b = cab('cab-base', 60, 15);
    d.objects.push(a, dw, b);
    const runs = computeRuns(runEnv(d, 'L1', (o) => o.id === 'dw'));
    expect(runs).toHaveLength(1);
    expect(runs[0].members).toEqual([a.id, b.id]);
    const bb = bounds(runs[0].shapes[0].outer);
    expect(bb.maxX - bb.minX).toBeCloseTo(74);
  });
});

describe('snapping', () => {
  it('butts a cabinet against its neighbour and pushes it out of an overlap', () => {
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    d.objects.push(a);
    const env = { objects: d.objects, walls: runEnv(d, 'L1').walls.map((w) => w.poly) };
    const near = cab('cab-base', 12 + 24 + 2, 15);
    expect(snapCabinet(near, env, { tol: 3 }).x).toBeCloseTo(36);
    const overlap = cab('cab-base', 12 + 14, 15);
    expect(snapCabinet(overlap, env, { tol: 3, push: true }).x).toBeCloseTo(36);
    const far = cab('cab-base', 12 + 24 + 8, 15);
    expect(snapCabinet(far, env, { tol: 3 }).x).toBeCloseTo(44);
    // Wall cabinets don't snap to base cabinets (different heights).
    const upper = cab('cab-wall', 12 + 15 + 2, 9);
    expect(snapCabinet(upper, env, { tol: 3 }).x).toBeCloseTo(29);
  });

  it('snaps library-placed cabinets when the plan is normalised', () => {
    const store = new PlanStore();
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    d.objects.push(a);
    store.load(d);
    const placed = cab('cab-base', 12 + 24 + 2.5, 15, {}, { _place: true });
    store.commit((x) => x.objects.push(placed));
    const o = store.object(placed.id)!;
    expect(o.x).toBeCloseTo(36);
    expect((o.props as CabinetProps)._place).toBeUndefined();
  });

  it('turns a painted countertop into the whole run’s material', () => {
    const store = new PlanStore();
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    const b = cab('cab-base', 36, 15);
    d.objects.push(a, b);
    store.load(d);
    store.commit((x) => (x.materials[`${a.id}:countertop-run`] = 'counter-marble'));
    for (const id of [a.id, b.id]) expect((store.object(id)!.props as CabinetProps).mat?.countertop).toBe('counter-marble');
    expect(store.data.materials[`${a.id}:countertop-run`]).toBeUndefined();
    store.undo();
    expect((store.object(b.id)!.props as CabinetProps).mat).toBeUndefined();
  });
});

describe('properties panel', () => {
  function appWith(d: PlanData): { app: App; store: PlanStore } {
    const store = new PlanStore();
    store.load(d);
    const app = { store, levelId: 'L1', ui: { toast() {}, refreshPanels() {} }, editor: { zoom: 1 } } as unknown as App;
    return { app, store };
  }
  const field = (app: App, id: string, label: string): Field => {
    const secs = [propsProviders.get('cabinets')!.sections(app, { type: 'object', id })].flat().filter(Boolean) as PropSection[];
    const f = secs.flatMap((s) => s.fields).find((x) => 'label' in x && x.label === label);
    if (!f) throw new Error(`no field ${label}`);
    return f;
  };

  it('switches a corner cabinet to blind without moving its corner, as one undo step', () => {
    const d = kitchenPlan();
    const c = cab('cab-corner-base', 3 + 18, 3 + 18);
    d.objects.push(c);
    const { app, store } = appWith(d);
    (field(app, c.id, 'Corner type') as Extract<Field, { kind: 'select' }>).set('blind');
    const o = store.object(c.id)!;
    expect(o.width).toBe(42);
    expect(o.depth).toBe(24);
    expect(o.x - o.width / 2).toBeCloseTo(3);
    expect(o.y - o.depth / 2).toBeCloseTo(3);
    store.undo();
    expect(store.object(c.id)!.width).toBe(36);
  });

  it('keeps options dynamic when set back to their default', () => {
    const d = kitchenPlan();
    const c = cab('cab-base', 12, 15);
    d.objects.push(c);
    const { app, store } = appWith(d);
    const toe = field(app, c.id, 'Toe kick') as Extract<Field, { kind: 'checkbox' }>;
    toe.set(false);
    expect((store.object(c.id)!.props as CabinetProps).toeKick).toBe(false);
    (field(app, c.id, 'Toe kick') as Extract<Field, { kind: 'checkbox' }>).set(true);
    expect((store.object(c.id)!.props as CabinetProps).toeKick).toBeUndefined();
  });

  it('sets the countertop material for the whole run', () => {
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    const b = cab('cab-base', 36, 15);
    d.objects.push(a, b);
    const { app, store } = appWith(d);
    (field(app, a.id, 'Material (whole run)') as Extract<Field, { kind: 'material' }>).set('counter-granite-black');
    for (const id of [a.id, b.id]) expect((store.object(id)!.props as CabinetProps).mat?.countertop).toBe('counter-granite-black');
  });

  it('widens a cabinet away from the neighbour it butts against', () => {
    const d = kitchenPlan();
    const a = cab('cab-base', 12, 15);
    const b = cab('cab-base', 36, 15);
    d.objects.push(a, b);
    const { app, store } = appWith(d);
    (field(app, b.id, 'Standard width') as Extract<Field, { kind: 'select' }>).set('30');
    const o = store.object(b.id)!;
    expect(o.width).toBe(30);
    expect(o.x - 15).toBeCloseTo(24);
  });
});

describe('tools and editing', () => {
  function liveApp(d: PlanData): { app: App; store: PlanStore } {
    const store = new PlanStore();
    store.load(d);
    let tool = 'select';
    const app = {
      store,
      levelId: 'L1',
      level: () => store.data.levels[0],
      editor: { zoom: 1, setTool: (id: string) => (tool = id) },
      prefs: { get: (k: string) => (k === 'grid' ? 1 : undefined) },
      ui: { toast() {}, refreshPanels() {}, showPanel() {} },
      select() {},
      setTool: (id: string) => (tool = id),
      get tool() {
        return tool;
      },
    } as unknown as App;
    features.get('cabinets')!.init!(app);
    return { app, store };
  }
  const ptr = (x: number, y: number, shift = false): ToolPointer =>
    ({ p: { x, y }, screen: { x: 0, y: 0 }, button: 0, shift, ctrl: false, alt: false, snap: () => ({ point: { x, y }, kind: 'grid' }) }) as ToolPointer;

  it('places a base cabinet with the Base tool against the wall, butting its neighbour', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15));
    const { app, store } = liveApp(d);
    const t = tools.get('cabinet-base')!;
    t.pointerMove!(app, ptr(40, 20));
    t.pointerDown!(app, ptr(40, 20));
    const placed = store.data.objects[1];
    expect(placed.catalogId).toBe('cab-base');
    expect(placed.y).toBeCloseTo(15);
    expect(placed.x).toBeCloseTo(36);
    expect(computeRuns(runEnv(store.data, 'L1'))).toHaveLength(1);
  });

  it('snaps cabinets placed from the library and while dragging', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15));
    const { app, store } = liveApp(d);
    startPlacing(app, 'cab-wall');
    tools.get('place-object')!.pointerDown!(app, ptr(12 + 15 + 15 + 2, 9));
    tools.get('place-object')!.pointerDown!(app, ptr(100, 9));
    const walls = store.data.objects.filter((o) => o.catalogId === 'cab-wall');
    expect(walls).toHaveLength(2);
    expect(walls[0].elevation).toBe(54);
    expect(walls[0].y).toBeCloseTo(9);
    // Drag the second wall cabinet next to the first: it snaps to touch it.
    const id = walls[1].id;
    store.beginPreview();
    const s = entityTypes.get('object')!.drag!(app, id, { x: 100, y: 9 })!;
    store.preview(() => s.move({ x: 77.5, y: 10.5 }, ptr(77.5, 10.5)));
    store.endPreview();
    const o = store.object(id)!;
    const first = store.object(walls[0].id)!;
    expect(o.x - o.width / 2).toBeCloseTo(first.x + first.width / 2);
    expect(o.y).toBeCloseTo(9);
    store.undo();
    expect(store.object(id)!.x).toBeCloseTo(100);
  });

  it('builds countertops on an upper level at that level’s height', () => {
    const d = kitchenPlan();
    addLevel(d, 'above');
    const up = d.levels[1];
    addWall(d, up.id, { x: -100, y: 0 }, { x: 300, y: 0 }, 6, 96);
    d.objects.push(cab('cab-base', 12, 15, { levelId: up.id }));
    const store = new PlanStore();
    store.load(d);
    expect(computeRuns(runEnv(store.data, up.id))).toHaveLength(1);
    expect(computeRuns(runEnv(store.data, 'L1'))).toHaveLength(0);
  });
});

describe('schedule and estimate', () => {
  it('groups identical cabinets and totals counters by material', () => {
    const d = kitchenPlan();
    d.objects.push(cab('cab-base', 12, 15), cab('cab-base', 36, 15), cab('cab-wall', 12, 9), cab('cab-sink-base', 66, 15));
    const rows = scheduleRows(d, (n) => `${n}"`, (id) => id);
    const b24 = rows.find((r) => r.label === 'B24R')!;
    expect(b24.qty).toBe(2);
    expect(b24.size).toBe('24" × 24" × 34.5"');
    expect(rows.map((r) => r.label)).toEqual(['B24R', 'SB36', 'W3030']);
    const lines = estimateLines(d, computeRuns(runEnv(d, 'L1')), (id) => id);
    const counter = lines.find((l) => l.category === 'Countertops' && l.code.startsWith('countertop-'))!;
    expect(counter.unit).toBe('sf');
    expect(counter.qty).toBeGreaterThan(9);
    expect(lines.some((l) => l.category === 'Hardware' && l.qty > 0)).toBe(true);
    expect(lines.filter((l) => l.category === 'Cabinets').reduce((s, l) => s + l.qty, 0)).toBe(4);
  });

  it('keeps plan footprints counter-clockwise when mirrored', () => {
    const o = cab('cab-corner-base', 0, 0, { mirrored: true });
    expect(polygonArea(planFootprint(o).pts)).toBeGreaterThan(0);
  });
});
