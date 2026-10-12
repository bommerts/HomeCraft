import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, PlanStore, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, schedules } from '../../core/registry';
import '../walls/index';
import '../cabinets/index';
import '../fixtures/index';
import './index';
import { runGeometry } from './build3d';
import { planFixtureRuns, planRegisterRuns, routeWalls, type ConnectOptions } from './connect';
import { fixtureUnits, gasUnit, objectPorts } from './fixtures';
import { diagLegs, diagPoint, makeRun, moveRunEnd, runBaseHeight, sanitizeDefaults, type MepRun } from './model';
import { chooseTrunk, fixtureProfile, gasProfile, hugLeg, KITCHEN_SINK, LAVATORY, trunkAt, type RouteWall } from './routing';
import { connectionsText, ductRows, plumbingScheduleObjects } from './schedules';
import { kindDefaults, setKindDefaults } from './tools';

const ALL: ConnectOptions = { supply: true, drains: true, vents: true, gas: true, stack: 'auto', route: 'joists', replace: true };

function put(id: string, catalogId: string, x: number, y: number, rotation = 0, props?: Record<string, unknown>): PlacedObject {
  const it = catalog.get(catalogId);
  if (!it) throw new Error(`no catalog item ${catalogId}`);
  return { id, levelId: 'L1', catalogId, x, y, rotation, width: it.width, depth: it.depth, height: it.height, elevation: it.elevation ?? 0, ...(props ? { props } : {}) };
}

function fakeApp(store: PlanStore): App {
  return { store, levelId: 'L1', level: () => store.data.levels.find((l) => l.id === 'L1')!, editor: { zoom: 1 }, prefs: { get: () => 1 } } as unknown as App;
}

/** A 40' x 30' box split by an interior wall at x = 300, with a kitchen and a bath along the north wall. */
function house(extra: (d: PlanData) => void = () => {}): PlanStore {
  const store = new PlanStore();
  store.load(emptyPlan());
  store.commit((d) => {
    const w = (ax: number, ay: number, bx: number, by: number, t = 6) => addWall(d, 'L1', { x: ax, y: ay }, { x: bx, y: by }, t, 96);
    w(0, 0, 480, 0);
    w(480, 0, 480, 360);
    w(480, 360, 0, 360);
    w(0, 360, 0, 0);
    w(300, 0, 300, 360, 4);
    d.objects.push(
      put('wh', 'mep-water-heater-50', 30, 330),
      put('sink', 'cab-sink-base', 150, 15),
      put('range', 'fx-range-gas-30', 80, 17),
      put('erange', 'fx-range-electric-30', 220, 17),
      put('wc', 'fx-toilet-elongated', 340, 18),
      put('van', 'cab-vanity-double', 420, 13.5),
    );
    extra(d);
  });
  return store;
}

describe('fixture units', () => {
  it('finds the sinks in sink bases, islands and vanities (a double vanity is two lavatories)', () => {
    const store = house();
    const sink = fixtureUnits(store.data.objects.find((o) => o.id === 'sink')!);
    expect(sink).toHaveLength(1);
    expect(sink[0].prof).toBe(KITCHEN_SINK);
    // Connections are at the back of the cabinet, either side of the faucet.
    expect(sink[0].ports.hot!.x).toBeLessThan(150);
    expect(sink[0].ports.cold!.x).toBeGreaterThan(150);
    expect(sink[0].ports.hot!.y).toBeLessThan(15);
    const van = fixtureUnits(store.data.objects.find((o) => o.id === 'van')!);
    expect(van.map((u) => u.prof)).toEqual([LAVATORY, LAVATORY]);
    expect(van[0].key).not.toBe(van[1].key);
    // One drain under each bowl.
    expect(Math.abs(van[0].ports.drain!.x - van[1].ports.drain!.x)).toBeGreaterThan(20);
  });

  it('skips cabinets without a sink and sink bases set to no sink', () => {
    const none = put('n', 'cab-sink-base', 0, 0, 0, { sink: 'none' });
    expect(fixtureUnits(none)).toEqual([]);
    expect(fixtureUnits(put('b', 'cab-base', 0, 0))).toEqual([]);
    expect(fixtureUnits(put('f', 'cab-fridge', 0, 0))).toEqual([]);
  });

  it('gives gas-fired equipment and appliances a gas connection', () => {
    expect(gasUnit(put('g', 'fx-range-gas-30', 0, 0))).not.toBeNull();
    expect(gasUnit(put('e', 'fx-range-electric-30', 0, 0))).toBeNull();
    expect(gasUnit(put('wh', 'mep-water-heater-50', 0, 0))).not.toBeNull();
    expect(gasUnit(put('wh80', 'mep-water-heater-80', 0, 0))).toBeNull();
    expect(gasUnit(put('wh80g', 'mep-water-heater-80', 0, 0, 0, { fuel: 'gas' }))).not.toBeNull();
    expect(gasUnit(put('f', 'mep-gas-furnace', 0, 0))).not.toBeNull();
  });
});

describe('fixture profiles by name', () => {
  const p = (name: string, category: string, keywords?: string[]) => fixtureProfile({ id: name.toLowerCase(), name, category, keywords });
  it('reads sinks before tubs and tubs before showers', () => {
    expect(p('Bathroom Sink', 'Plumbing/Bath')).toBe(LAVATORY);
    expect(p('Bathtub, Alcove', 'Plumbing/Bath', ['bathtub', 'tub', 'tub shower'])).toMatchObject({ drainHeight: 0, supplyHeight: 28 });
    expect(p('Utility Sink', 'Plumbing/Kitchen', ['utility', 'laundry tub'])).toBe(LAVATORY);
    expect(p('Kitchen Sink, Double Bowl', 'Plumbing/Kitchen')).toBe(KITCHEN_SINK);
    expect(p('Sink Base', 'Cabinets/Base', ['sink'])).toBe(KITCHEN_SINK);
    expect(p('Vanity', 'Cabinets/Bath', ['vanity', 'sink'])).toBe(LAVATORY);
    expect(p('Refrigerator Surround', 'Cabinets/Full Height', ['refrigerator'])).toBeNull();
    expect(p('Dishwasher', 'Appliances/Kitchen')).toMatchObject({ vented: false });
  });

  it('knows which appliances burn gas', () => {
    const g = (name: string, category: string, keywords: string[] = []) => gasProfile({ id: name.toLowerCase(), name, category, keywords });
    expect(g('Range, 30" Gas', 'Appliances/Kitchen')).toMatchObject({ size: 0.5, height: 4 });
    expect(g('Cooktop, 36" Gas', 'Appliances/Kitchen', ['cooktop'])).toMatchObject({ height: 24 });
    expect(g('Range, 30" Electric', 'Appliances/Kitchen')).toBeNull();
    expect(g('Sofa', 'Furniture/Living')).toBeNull();
    expect(gasProfile({ id: 'x', name: 'Water Heater', category: 'Mechanical/Plumbing' }, 'electric')).toBeNull();
  });
});

describe('trunk lines', () => {
  const wall = (ax: number, ay: number, bx: number, by: number, exterior = false, outside?: { x: number; y: number }): RouteWall => ({ a: { x: ax, y: ay }, b: { x: bx, y: by }, half: 3, exterior, outside });

  it('runs beside a wall along the group instead of across open floor', () => {
    const walls = [wall(0, 100, 400, 100)];
    const line = chooseTrunk({ x: 0, y: 90 }, [{ x: 100, y: 80 }, { x: 250, y: 85 }, { x: 380, y: 70 }], walls);
    expect(line.axis).toBe('h');
    expect(line.side).toBe(-1);
    expect(trunkAt(line, 6)).toBe(100 - 3 - 6);
  });

  it('never runs outside an exterior wall', () => {
    // The outside of this wall is toward smaller y; targets are just outside the wall line but the trunk stays in.
    const walls = [wall(0, 0, 400, 0, true, { x: 0, y: -1 })];
    const line = chooseTrunk({ x: 0, y: 6 }, [{ x: 100, y: 5 }, { x: 300, y: 5 }], walls);
    if (line.side) expect(line.side).toBe(1);
  });

  it('follows the median with no walls to follow', () => {
    const line = chooseTrunk({ x: 0, y: 0 }, [{ x: 100, y: 40 }, { x: 200, y: 60 }], []);
    expect(line.side).toBe(0);
  });

  it('moves a long leg across open floor beside a parallel wall', () => {
    const walls = [wall(10, 0, 10, 400)];
    expect(hugLeg({ x: 40, y: 380 }, { x: 40, y: 10 }, walls, 6)).toBe(10 + 3 + 6);
    // Short legs stay put.
    expect(hugLeg({ x: 40, y: 80 }, { x: 40, y: 10 }, walls, 6)).toBeNull();
    // A line another leg already uses steps further out.
    expect(hugLeg({ x: 40, y: 380 }, { x: 40, y: 10 }, walls, 6, [19.5])).toBe(22);
  });
});

describe('45° legs', () => {
  it('snaps to square and diagonal directions with grid offsets', () => {
    expect(diagPoint({ x: 0, y: 0 }, { x: 50, y: 47 }, 1)).toEqual({ x: 49, y: 49 });
    expect(diagPoint({ x: 0, y: 0 }, { x: 50, y: 4 }, 1)).toEqual({ x: 50, y: 0 });
    expect(diagPoint({ x: 0, y: 0 }, { x: -30, y: 31 }, 1)).toEqual({ x: -31, y: 31 });
  });

  it('reaches an unaligned point with a straight leg and a 45° leg', () => {
    const legs = diagLegs({ x: 0, y: 0 }, { x: 100, y: 30 });
    expect(legs).toEqual([{ x: 70, y: 0 }, { x: 100, y: 30 }]);
    expect(diagLegs({ x: 0, y: 0 }, { x: 40, y: -40 })).toEqual([{ x: 40, y: -40 }]);
  });
});

describe('connect fixtures in a house', () => {
  it('reaches the kitchen sink base and both vanity bowls with hot, cold and drains', () => {
    const store = house();
    const { runs, notes } = planFixtureRuns(store.data, 'L1', ALL);
    const ends = (kind: MepRun['kind']) => runs.filter((r) => r.kind === kind && r.riseEnd !== undefined).map((r) => r.pts[r.pts.length - 1]);
    const sink = fixtureUnits(store.data.objects.find((o) => o.id === 'sink')!)[0];
    const van = fixtureUnits(store.data.objects.find((o) => o.id === 'van')!);
    const has = (pts: { x: number; y: number }[], p: { x: number; y: number }) => pts.some((q) => Math.hypot(q.x - p.x, q.y - p.y) < 0.01);
    for (const u of [sink, ...van]) {
      expect(has(ends('hot'), u.ports.hot!)).toBe(true);
      expect(has(ends('cold'), u.ports.cold!)).toBe(true);
      expect(runs.some((r) => r.kind === 'drain' && r.riseStart !== undefined && has([r.pts[0]], u.ports.drain!))).toBe(true);
    }
    // Every run is square.
    for (const r of runs) for (let i = 1; i < r.pts.length; i++) expect(Math.min(Math.abs(r.pts[i].x - r.pts[i - 1].x), Math.abs(r.pts[i].y - r.pts[i - 1].y))).toBeLessThan(1e-6);
    // No gas meter: noted, and the gas range and water heater get gas but the electric range doesn't.
    expect(notes.some((n) => /gas meter/i.test(n))).toBe(true);
    const gasEnds = ends('gas');
    expect(has(gasEnds, gasUnit(store.data.objects.find((o) => o.id === 'range')!)!.port)).toBe(true);
    expect(gasEnds).toHaveLength(2);
  });

  it('never lays a cold pipe on top of a hot one (a tub turned along its wall)', () => {
    const store = house((d) => d.objects.push(put('tub', 'fx-tub-alcove-60x30', 462, 70, Math.PI / 2)));
    const { runs } = planFixtureRuns(store.data, 'L1', ALL);
    type Seg = [{ x: number; y: number }, { x: number; y: number }];
    const segs = (kind: MepRun['kind']): Seg[] => runs.filter((r) => r.kind === kind).flatMap((r) => r.pts.slice(1).map((p, i) => [r.pts[i], p] as Seg));
    const overlap = (a: Seg, b: Seg): number => {
      const vert = (s: Seg) => Math.abs(s[0].x - s[1].x) < 1e-6;
      if (vert(a) !== vert(b)) return 0;
      const fixed = (s: Seg) => (vert(s) ? s[0].x : s[0].y);
      if (Math.abs(fixed(a) - fixed(b)) > 0.5) return 0;
      const span = (s: Seg) => (vert(s) ? [Math.min(s[0].y, s[1].y), Math.max(s[0].y, s[1].y)] : [Math.min(s[0].x, s[1].x), Math.max(s[0].x, s[1].x)]);
      const [a0, a1] = span(a);
      const [b0, b1] = span(b);
      return Math.max(0, Math.min(a1, b1) - Math.max(a0, b0));
    };
    for (const h of segs('hot')) for (const c of segs('cold')) expect(overlap(h, c)).toBeLessThan(1);
  });

  it('adds a vent header that ties every fixture into the stack and runs up through the roof', () => {
    const store = house();
    const { runs } = planFixtureRuns(store.data, 'L1', ALL);
    const vents = runs.filter((r) => r.kind === 'vent');
    expect(vents.length).toBeGreaterThan(0);
    expect(vents.every((r) => r.elevation === 'ceiling')).toBe(true);
    // The stack continues above the ceiling.
    expect(vents.some((r) => (r.riseStart ?? 0) > 96)).toBe(true);
    const off = planFixtureRuns(store.data, 'L1', { ...ALL, vents: false }).runs;
    expect(off.some((r) => r.kind === 'vent')).toBe(false);
  });

  it('routes trunks beside walls, inside the house', () => {
    const store = house();
    const walls = routeWalls(store.data, 'L1');
    // The partition splits the north and south walls: six exterior pieces, one interior wall.
    expect(walls.filter((w) => w.exterior)).toHaveLength(6);
    expect(walls.filter((w) => !w.exterior)).toHaveLength(1);
    expect(walls.filter((w) => w.exterior).every((w) => !!w.outside)).toBe(true);
    const { runs } = planFixtureRuns(store.data, 'L1', ALL);
    for (const r of runs) for (const p of r.pts) {
      expect(p.x).toBeGreaterThan(-0.01);
      expect(p.x).toBeLessThan(480.01);
      expect(p.y).toBeGreaterThan(-0.01);
      expect(p.y).toBeLessThan(360.01);
    }
  });

  it('re-routes auto-routed runs when a fixture moves, in the same undo step', async () => {
    const store = house();
    const app = fakeApp(store);
    const { runs } = planFixtureRuns(store.data, 'L1', ALL);
    const { plumbingSignature } = await import('./connect');
    store.commit((d) => {
      d.mepRuns = runs;
      d.mepAuto = { L1: { plumbing: { opts: { ...ALL } as Record<string, unknown>, sig: plumbingSignature(d, 'L1') } } };
    });
    // The plan keeps a short hash, not the whole wall and fixture list.
    expect(store.data.mepAuto!.L1.plumbing!.sig.length).toBeLessThan(16);
    const drainEnds = () => JSON.stringify(app.store.data.mepRuns!.filter((r) => r.kind === 'drain').map((r) => r.pts[0]));
    const before = drainEnds();
    store.commit((d) => {
      d.objects.find((o) => o.id === 'wc')!.x = 360;
    });
    expect(drainEnds()).not.toBe(before);
    const wc = fixtureUnits(store.data.objects.find((o) => o.id === 'wc')!)[0];
    expect(store.data.mepRuns!.some((r) => r.kind === 'drain' && Math.hypot(r.pts[0].x - wc.ports.drain!.x, r.pts[0].y - wc.ports.drain!.y) < 0.01)).toBe(true);
    store.undo();
    expect(drainEnds()).toBe(before);
    // Deleting the auto-routed runs forgets the floor.
    store.commit((d) => {
      d.mepRuns = d.mepRuns!.filter((r) => !r.auto);
    });
    expect(store.data.mepAuto).toBeUndefined();
  });
});

describe('drawn pipes follow their fixtures', () => {
  it('moves an attached end and keeps the leg next to it square', () => {
    expect(moveRunEnd([{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 50 }], false, { x: 110, y: 50 })).toEqual([{ x: 0, y: 0 }, { x: 110, y: 0 }, { x: 110, y: 50 }]);
    expect(moveRunEnd([{ x: 0, y: 0 }, { x: 100, y: 0 }], false, { x: 100, y: 20 })).toEqual([{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 20 }]);
    expect(moveRunEnd([{ x: 0, y: 0 }, { x: 0, y: 80 }], true, { x: 10, y: 0 })).toEqual([{ x: 10, y: 0 }, { x: 0, y: 0 }, { x: 0, y: 80 }]);
  });

  it('keeps a pipe drawn to a toilet on it when the toilet moves, in one undo step', () => {
    const store = house();
    const portOf = () => objectPorts(store.data.objects.find((o) => o.id === 'wc')!).find((p) => p.key === 'wc|cold')!.p;
    const p0 = portOf();
    store.commit((d) => {
      d.mepRuns = [makeRun('p', 'L1', 'cold', [{ x: 300, y: 120 }, { x: p0.x, y: 120 }, p0], { endAt: 'wc|cold' })];
    });
    store.commit((d) => {
      d.objects.find((o) => o.id === 'wc')!.x += 10;
    });
    const r = store.data.mepRuns![0];
    expect(r.pts[r.pts.length - 1]).toEqual(portOf());
    for (let i = 1; i < r.pts.length; i++) expect(Math.min(Math.abs(r.pts[i].x - r.pts[i - 1].x), Math.abs(r.pts[i].y - r.pts[i - 1].y))).toBeLessThan(1e-6);
    store.undo();
    expect(store.data.mepRuns![0].pts[2]).toEqual(p0);
    // Without its fixture the end lets go.
    store.commit((d) => {
      d.objects = d.objects.filter((o) => o.id !== 'wc');
    });
    expect(store.data.mepRuns![0].endAt).toBeUndefined();
  });
});

describe('connect registers', () => {
  it('runs a rectangular supply trunk with a round branch to every register, and a return', () => {
    const store = house((d) => {
      d.objects.push(put('f', 'mep-gas-furnace', 250, 330, Math.PI), put('r1', 'mep-ceiling-register', 100, 180), put('r2', 'mep-ceiling-register', 400, 200), put('ra', 'mep-return-grille-ceiling', 200, 150));
    });
    const { runs, notes } = planRegisterRuns(store.data, 'L1', { supply: true, returns: true, route: 'auto', replace: true });
    expect(notes).toEqual([]);
    const supply = runs.filter((r) => r.kind === 'supply-duct');
    expect(supply.some((r) => r.shape === 'rect' && (r.riseStart ?? 0) > 40)).toBe(true);
    const branches = supply.filter((r) => r.riseEnd !== undefined);
    expect(branches).toHaveLength(2);
    expect(branches.every((r) => r.shape === 'round' && r.elevation === 'ceiling' && r.riseEnd === 96)).toBe(true);
    expect(runs.some((r) => r.kind === 'return-duct')).toBe(true);
    // Without a furnace or air handler nothing is routed.
    const bare = house((d) => d.objects.push(put('r1', 'mep-ceiling-register', 100, 180)));
    expect(planRegisterRuns(bare.data, 'L1', { supply: true, returns: true, route: 'auto', replace: true }).notes[0]).toMatch(/furnace/);
  });
});

describe('schedules', () => {
  it('lists fixtures with water or gas, sink cabinets included, and leaves electric ranges out', () => {
    const store = house();
    const ids = plumbingScheduleObjects(store.data.objects).map((o) => o.id);
    expect(ids).toEqual(expect.arrayContaining(['wh', 'sink', 'range', 'wc', 'van']));
    expect(ids).not.toContain('erange');
    expect(connectionsText(store.data.objects.find((o) => o.id === 'van')!)).toBe('2 × (HW 1/2", CW 1/2", DR 1-1/2")');
    expect(connectionsText(store.data.objects.find((o) => o.id === 'range')!)).toBe('G 1/2"');
    const rows = schedules.get('plumbing-fixture-schedule')!.rows(fakeApp(store));
    expect(rows.some((r) => /Double Vanity — 2 lavatories/.test(String(r.description)))).toBe(true);
    expect(rows.some((r) => /Electric/.test(String(r.description)))).toBe(false);
  });

  it('summarises ducts in the HVAC Schedule', () => {
    const store = house();
    store.commit((d) => {
      d.mepRuns = [
        makeRun('d1', 'L1', 'supply-duct', [{ x: 0, y: 0 }, { x: 120, y: 0 }], { shape: 'rect', ductWidth: 14, ductHeight: 8 }),
        makeRun('d2', 'L1', 'supply-duct', [{ x: 0, y: 10 }, { x: 60, y: 10 }], { size: 6 }),
        makeRun('d3', 'L1', 'supply-duct', [{ x: 0, y: 20 }, { x: 60, y: 20 }], { size: 6 }),
      ];
    });
    const rows = ductRows(fakeApp(store));
    expect(rows).toHaveLength(2);
    expect(rows.find((r) => r.size === '6" Ø')).toMatchObject({ qty: 2, type: 'Supply duct' });
    const all = schedules.get('hvac-schedule')!.rows(fakeApp(store));
    expect(all.some((r) => String(r.mark).startsWith('D'))).toBe(true);
  });
});

describe('plan views and defaults', () => {
  it('keeps pipes and ducts off the Electrical and Framing Plans, and wiring off the Plumbing and HVAC Plans', () => {
    const store = new PlanStore();
    const raw = emptyPlan() as PlanData;
    raw.layerSets.push({ id: 'electrical-plan', name: 'Electrical Plan', overrides: { electrical: true, hvac: true } });
    raw.layerSets.push({ id: 'framing-plan', name: 'Framing Plan', overrides: { framing: true } });
    raw.mepLayerSets = true;
    raw.layerSets.push({ id: 'plumbing-plan', name: 'Plumbing Plan', overrides: { hvac: false, electrical: false } });
    store.load(raw);
    const set = (id: string) => store.data.layerSets.find((s) => s.id === id)!.overrides;
    expect(set('electrical-plan')).toMatchObject({ plumbing: false, hvac: true });
    expect(set('framing-plan')).toMatchObject({ plumbing: false, hvac: false });
    expect(set('plumbing-plan')).toMatchObject({ 'electrical-wiring': false });
    // Applied once: a later change by the user sticks.
    store.mutateWithoutHistory((d) => (d.layerSets.find((s) => s.id === 'electrical-plan')!.overrides.plumbing = true));
    const again = new PlanStore();
    again.load(JSON.parse(JSON.stringify(store.data)));
    expect(again.data.layerSets.find((s) => s.id === 'electrical-plan')!.overrides.plumbing).toBe(true);
  });

  it('leaves roof planes off the Plumbing and HVAC Plans from the first load, and reloads unchanged', () => {
    const store = new PlanStore();
    store.load(emptyPlan());
    for (const id of ['plumbing-plan', 'hvac-plan']) expect(store.data.layerSets.find((s) => s.id === id)!.overrides).toMatchObject({ roof: false, 'roof-trim': false });
    const saved = JSON.stringify(store.data);
    const again = new PlanStore();
    again.load(JSON.parse(saved));
    expect(JSON.stringify(again.data)).toBe(saved);
    // Sets saved before the roof keys get them once; a choice the user made stays.
    const old = JSON.parse(saved) as PlanData;
    old.mepLayerSetsVersion = 2;
    delete old.layerSets.find((s) => s.id === 'plumbing-plan')!.overrides.roof;
    old.layerSets.find((s) => s.id === 'hvac-plan')!.overrides.roof = true;
    const patched = new PlanStore();
    patched.load(old);
    expect(patched.data.layerSets.find((s) => s.id === 'plumbing-plan')!.overrides.roof).toBe(false);
    expect(patched.data.layerSets.find((s) => s.id === 'hvac-plan')!.overrides.roof).toBe(true);
  });

  it('saves pipe and duct defaults per system with the plan, undoably', () => {
    const store = house();
    const app = fakeApp(store);
    expect(kindDefaults(store.data, 'hot')).toMatchObject({ kind: 'hot', size: 0.75, elevation: 'joists' });
    setKindDefaults(app, 'hot', { size: 1, material: 'copper' });
    expect(kindDefaults(store.data, 'hot')).toMatchObject({ size: 1, material: 'copper' });
    expect(kindDefaults(store.data, 'cold').size).toBe(0.75);
    store.undo();
    expect(kindDefaults(store.data, 'hot').size).toBe(0.75);
    expect(sanitizeDefaults('drain', { size: -1, slope: 0.125, material: 'pex', elevation: 'attic' })).toEqual({ slope: 0.125 });
  });
});

describe('X-ray pipes', () => {
  it('thickens thin pipes to a readable minimum', () => {
    const level = { elevation: 0, height: 96, floorThickness: 12 };
    const pipe = makeRun('p', 'L1', 'cold', [{ x: 0, y: 0 }, { x: 100, y: 0 }], { size: 0.5 });
    const thin = runGeometry(pipe, runBaseHeight(pipe, level), 0)!;
    const bold = runGeometry(pipe, runBaseHeight(pipe, level), 0, { minRadius: 1.6 })!;
    thin.computeBoundingBox();
    bold.computeBoundingBox();
    expect(bold.boundingBox!.max.z - bold.boundingBox!.min.z).toBeGreaterThan(3);
    expect(thin.boundingBox!.max.z - thin.boundingBox!.min.z).toBeLessThan(1);
  });
});
