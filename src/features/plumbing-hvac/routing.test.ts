import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { emptyPlan, PlanStore } from '../../core/model';
import { registerCatalogItem } from '../../core/registry';
import { runGeometry } from './build3d';
import { planConnections } from './connect';
import './index';
import { findTees, makeRun, planLength, runBaseHeight, type MepRun } from './model';
import { combRoute, fixtureProfile } from './routing';
import { estimateLines } from './schedules';

const isOrtho = (pts: { x: number; y: number }[]): boolean => pts.every((p, i) => i === 0 || Math.abs(p.x - pts[i - 1].x) < 1e-9 || Math.abs(p.y - pts[i - 1].y) < 1e-9);

describe('comb routing', () => {
  const source = { x: 0, y: 0 };
  const targets = [
    { x: 100, y: 40 },
    { x: 160, y: -30 },
    { x: 240, y: 10 },
    { x: -60, y: 20 },
  ];

  it('reaches every target with square legs from a single trunk', () => {
    const r = combRoute(source, targets);
    for (const m of r.mains) expect(isOrtho(m)).toBe(true);
    expect(r.mains[0][0]).toEqual(source);
    expect(r.branches).toHaveLength(targets.length);
    r.branches.forEach((b) => {
      expect(isOrtho(b.pts)).toBe(true);
      expect(b.pts[b.pts.length - 1]).toEqual(targets[b.target]);
      // Each branch starts on the trunk.
      const start = b.pts[0];
      expect(r.axis === 'h' ? start.y : start.x).toBe(r.at);
    });
    // The trunk covers both sides of the source.
    expect(r.mains).toHaveLength(2);
    const xs = r.mains.flat().map((p) => (r.axis === 'h' ? p.x : p.y));
    expect(Math.min(...xs)).toBe(-60);
    expect(Math.max(...xs)).toBe(240);
  });

  it('keeps the trunk off the targets so every fixture gets its own branch', () => {
    const r = combRoute({ x: 0, y: 0 }, [{ x: 100, y: 0 }]);
    expect(r.branches[0].pts.length).toBe(2);
    expect(planLength(r.branches[0].pts)).toBeGreaterThanOrEqual(1);
  });

  it('runs the trunk along the long direction of the group', () => {
    const r = combRoute({ x: 0, y: 0 }, [
      { x: 10, y: 100 },
      { x: -10, y: 200 },
      { x: 12, y: 300 },
    ]);
    expect(r.axis).toBe('v');
  });

  it('branches tee into the mains', () => {
    const r = combRoute(source, targets, { shift: 3 });
    const runs: MepRun[] = [...r.mains.map((m, i) => makeRun(`m${i}`, 'L1', 'cold', m)), ...r.branches.map((b) => makeRun(`b${b.target}`, 'L1', 'cold', b.pts))];
    const tees = findTees(runs);
    // Every branch whose start isn't a trunk end tees in, plus the second main at the entry.
    expect(tees.length).toBeGreaterThanOrEqual(targets.length - 1);
  });
});

describe('fixture profiles', () => {
  const p = (name: string, category: string) => fixtureProfile({ id: name.toLowerCase(), name, category });
  it('knows what common fixtures need', () => {
    expect(p('Toilet', 'Plumbing/Bath')).toMatchObject({ hot: false, cold: true, drain: true, drainSize: 3, drainHeight: 0 });
    expect(p('Pedestal Lavatory', 'Plumbing/Bath')).toMatchObject({ hot: true, cold: true, drain: true });
    expect(p('Refrigerator', 'Appliances/Kitchen')).toMatchObject({ hot: false, cold: true, drain: false });
    expect(p('Dishwasher', 'Appliances/Kitchen')).toMatchObject({ hot: true, cold: false, drain: true });
    expect(p('Range', 'Appliances/Kitchen')).toBeNull();
    expect(p('Sofa', 'Furniture/Living')).toBeNull();
    expect(p('Water Heater, 50 gal', 'Mechanical/Plumbing')).toBeNull();
  });
});

// A minimal app around a real store for the routing, 3D and estimator code.
function fakeApp(): App {
  const store = new PlanStore();
  store.load(emptyPlan());
  return {
    store,
    levelId: 'L1',
    level: () => store.data.levels[0],
    editor: { zoom: 1 },
    prefs: { get: () => 1 },
  } as unknown as App;
}

registerCatalogItem({
  id: 'test-toilet',
  name: 'Toilet',
  category: 'Plumbing/Bath',
  width: 20,
  depth: 28,
  height: 30,
  symbol: () => {},
  model: (_o, kit) => kit.group(),
});
registerCatalogItem({
  id: 'test-lav',
  name: 'Bathroom Sink',
  category: 'Plumbing/Bath',
  width: 24,
  depth: 20,
  height: 34,
  symbol: () => {},
  model: (_o, kit) => kit.group(),
});

describe('connect fixtures', () => {
  function bath(): App {
    const app = fakeApp();
    app.store.commit((d) => {
      const o = (id: string, catalogId: string, x: number, y: number, rotation = 0, w = 20, dd = 20, h = 30) =>
        d.objects.push({ id, levelId: 'L1', catalogId, x, y, rotation, width: w, depth: dd, height: h, elevation: 0 });
      o('wh', 'mep-water-heater-50', 30, 30, 0, 22, 22, 60);
      o('wc', 'test-toilet', 200, 20, 0, 20, 28, 30);
      o('lav', 'test-lav', 260, 14, 0, 24, 20, 34);
      o('lav2', 'test-lav', 300, 120, Math.PI, 24, 20, 34);
    });
    return app;
  }

  it('routes hot, cold and drains with risers to each fixture', () => {
    const app = bath();
    const { runs, notes } = planConnections(app, app.store.data.levels[0], { supply: true, drains: true, stack: 'auto', route: 'joists', replace: true });
    expect(notes).toEqual([]);
    for (const r of runs) {
      expect(isOrtho(r.pts)).toBe(true);
      expect(r.auto).toBe(true);
    }
    const hot = runs.filter((r) => r.kind === 'hot');
    const cold = runs.filter((r) => r.kind === 'cold');
    const drain = runs.filter((r) => r.kind === 'drain');
    // Two lavatories take hot; three fixtures take cold; three drains.
    expect(hot.filter((r) => r.riseEnd !== undefined)).toHaveLength(2);
    expect(cold.filter((r) => r.riseEnd !== undefined)).toHaveLength(3);
    expect(drain.filter((r) => r.riseStart !== undefined)).toHaveLength(3);
    // The hot main rises out of the heater.
    expect(hot.some((r) => r.riseStart !== undefined && r.riseStart > 40)).toBe(true);
    // Drains fall toward a stack that drops below the floor.
    expect(drain.every((r) => (r.slope ?? 0) > 0)).toBe(true);
    expect(drain.some((r) => (r.riseEnd ?? 0) < 0)).toBe(true);
    // The toilet gets a 3" drain and the main is at least that big.
    expect(Math.max(...drain.map((r) => r.size))).toBe(3);
  });

  it('rises from a water heater on the floor below', () => {
    const app = fakeApp();
    app.store.commit((d) => {
      d.levels.unshift({ id: 'B', name: 'Basement', height: 96, floorThickness: 12, kind: 'basement', elevation: 0 });
      d.objects.push({ id: 'wh', levelId: 'B', catalogId: 'mep-water-heater-40', x: 40, y: 40, rotation: 0, width: 20, depth: 20, height: 58, elevation: 0 });
      d.objects.push({ id: 'lav', levelId: 'L1', catalogId: 'test-lav', x: 200, y: 12, rotation: 0, width: 24, depth: 20, height: 34, elevation: 0 });
    });
    const level = app.store.level('L1')!;
    const { runs, notes } = planConnections(app, level, { supply: true, drains: false, stack: 'auto', route: 'joists', replace: true });
    expect(notes).toEqual([]);
    const hotMain = runs.find((r) => r.kind === 'hot' && r.riseStart !== undefined)!;
    // The heater's top is below this floor: the riser comes up through the floor framing.
    expect(hotMain.riseStart!).toBeLessThan(-12);
    expect(runs.every((r) => r.levelId === 'L1')).toBe(true);
  });

  it('commits as one undoable step that survives a save/load round trip', () => {
    const app = bath();
    const { runs } = planConnections(app, app.store.data.levels[0], { supply: true, drains: true, stack: 'auto', route: 'joists', replace: true });
    app.store.commit((d) => d.mepRuns!.push(...runs));
    expect(app.store.data.mepRuns).toHaveLength(runs.length);
    const saved = JSON.parse(JSON.stringify(app.store.data));
    app.store.undo();
    expect(app.store.data.mepRuns).toHaveLength(0);
    app.store.load(saved);
    expect(app.store.data.mepRuns).toHaveLength(runs.length);
    expect(app.store.data.layerSets.map((s) => s.name)).toEqual(['Working Plan', 'Plumbing Plan', 'HVAC Plan']);
  });

  it('drops runs with their floor and estimates lengths and fittings', () => {
    const app = bath();
    const { runs } = planConnections(app, app.store.data.levels[0], { supply: true, drains: true, stack: 'auto', route: 'joists', replace: true });
    app.store.commit((d) => d.mepRuns!.push(...runs));
    const lines = estimateLines(app, app.store.data.mepRuns!, app.store.data.objects);
    const pipe = lines.filter((l) => l.unit === 'lf');
    expect(pipe.length).toBeGreaterThan(0);
    expect(pipe.every((l) => l.category === 'Plumbing' && l.qty > 0)).toBe(true);
    expect(lines.some((l) => /elbow/.test(l.item))).toBe(true);
    expect(lines.some((l) => /tee/.test(l.item))).toBe(true);
    expect(lines.some((l) => /Water Heater/.test(l.item) && l.qty === 1)).toBe(true);
    app.store.commit((d) => {
      d.levels.push({ id: 'L2', name: 'Floor 2', height: 96, floorThickness: 12, kind: 'floor', elevation: 0 });
      d.mepRuns!.push(makeRun('up', 'L2', 'supply-duct', [{ x: 0, y: 0 }, { x: 100, y: 0 }]));
    });
    expect(app.store.data.mepRuns!.some((r) => r.levelId === 'L2')).toBe(true);
    app.store.commit((d) => {
      d.levels = d.levels.filter((l) => l.id !== 'L2');
    });
    expect(app.store.data.mepRuns!.some((r) => r.levelId === 'L2')).toBe(false);
  });
});

describe('3D geometry', () => {
  it('builds a pipe with its riser and a rectangular duct', () => {
    const level = { elevation: 0, height: 96, floorThickness: 12 };
    const pipe = makeRun('p', 'L1', 'cold', [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 50 }], { riseEnd: 20 });
    const g = runGeometry(pipe, runBaseHeight(pipe, level), 0)!;
    g.computeBoundingBox();
    expect(g.boundingBox!.max.y).toBeGreaterThan(20);
    expect(g.boundingBox!.min.y).toBeLessThan(-6);
    expect(g.getAttribute('position').count).toBeLessThan(5000);
    const duct = makeRun('d', 'L1', 'supply-duct', [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 80 }], { shape: 'rect', ductWidth: 14, ductHeight: 8 });
    const dg = runGeometry(duct, 100, 0)!;
    dg.computeBoundingBox();
    // The corner is filled: the box reaches past the corner by half the width.
    expect(dg.boundingBox!.max.x).toBeCloseTo(107);
    expect(dg.boundingBox!.max.y).toBeCloseTo(104);
  });
});
