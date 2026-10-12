// Fixture models, symbols and chimneys, built in node with a minimal ModelKit.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { DrawingBuilder, frame } from '../../core/drawing';
import type { App } from '../../core/app';
import { addLevel, addWall, emptyPlan, PlanStore, samplePlan, type PlacedObject } from '../../core/model';
import { catalog, estimators, materialDefs, schedules, type ModelKit } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import '../../core/materials';
import './index';
import { replaceFixture } from './index';
import { supportAt } from './hosting';
import { chimneyTop, highestRoofNear } from './chimney';
import { buildModel, defOf, fixtureDefs, type FixtureDef } from './defs';
import { kitchenBowls } from './sinks';
import { allStacks, passesFloor, showsOn, stackOf } from './stacks';
import { burnerLayout } from './kitchen';
import { Parts, roundedRect } from './geom';

function kit(): ModelKit {
  const mats = new Map<string, THREE.Material>();
  const mat = (slot: string): THREE.Material => {
    let m = mats.get(slot);
    if (!m) mats.set(slot, (m = new THREE.MeshStandardMaterial({ name: slot })));
    return m;
  };
  const part = (g: THREE.BufferGeometry, slot: string): THREE.Mesh => new THREE.Mesh(g, mat(slot));
  return {
    THREE,
    mat,
    box: (w, h, d, x, y, z, slot) => {
      const m = part(new THREE.BoxGeometry(w, h, d), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    cylinder: (rt, rb, h, x, y, z, slot) => {
      const m = part(new THREE.CylinderGeometry(rt, rb, h), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    sphere: (r, x, y, z, slot) => {
      const m = part(new THREE.SphereGeometry(r), slot);
      m.position.set(x, y, z);
      return m;
    },
    extrude: (_o, _d, _z, slot) => part(new THREE.BufferGeometry(), slot),
    lathe: (_p, slot) => part(new THREE.BufferGeometry(), slot),
    group: (...c) => {
      const g = new THREE.Group();
      for (const x of c) g.add(x);
      return g;
    },
  };
}

function sample(def: FixtureDef, extra: Partial<PlacedObject> = {}): PlacedObject {
  return {
    id: `t-${def.id}`,
    levelId: 'L1',
    catalogId: def.id,
    x: 0,
    y: 0,
    rotation: 0,
    width: def.width,
    depth: def.depth,
    height: def.height,
    elevation: def.elevation ?? 0,
    props: def.defaultProps ? JSON.parse(JSON.stringify(def.defaultProps)) : undefined,
    ...extra,
  };
}

/** Slots allowed to stand above an item's declared height (wall-mounted tub trim). */
const ABOVE = new Set(['fittings']);

function boxOf(obj: THREE.Object3D, filter: (slot: string) => boolean = () => true): THREE.Box3 {
  obj.updateMatrixWorld(true);
  const box = new THREE.Box3();
  obj.traverse((c) => {
    const mesh = c as THREE.Mesh;
    if (!mesh.isMesh || !filter(String(mesh.userData.slot))) return;
    mesh.geometry.computeBoundingBox();
    box.union(mesh.geometry.boundingBox!.clone().applyMatrix4(mesh.matrixWorld));
  });
  return box;
}

function stats(obj: THREE.Object3D): { meshes: number; tris: number; finite: boolean } {
  let meshes = 0;
  let tris = 0;
  let finite = true;
  obj.traverse((c) => {
    const mesh = c as THREE.Mesh;
    if (!mesh.isMesh) return;
    meshes += 1;
    const pos = mesh.geometry.getAttribute('position');
    tris += pos.count / 3;
    const arr = pos.array as Float32Array;
    for (let i = 0; i < arr.length; i++) if (!Number.isFinite(arr[i])) finite = false;
    const nrm = mesh.geometry.getAttribute('normal');
    if (!nrm) finite = false;
  });
  return { meshes, tris, finite };
}

const defs = [...fixtureDefs.values()];

describe('fixture catalog', () => {
  it('registers every fixture as a catalog item in an allowed library category', () => {
    expect(defs.length).toBeGreaterThanOrEqual(50);
    const top = new Set(['Appliances', 'Plumbing', 'Fireplaces']);
    for (const d of defs) {
      expect(catalog.get(d.id)).toBeTruthy();
      expect(top.has(d.category.split('/')[0])).toBe(true);
    }
  });

  it('uses only registered materials for every slot', () => {
    for (const d of defs) for (const [slot, id] of Object.entries(d.slots ?? {})) expect(materialDefs.get(id), `${d.id}:${slot} -> ${id}`).toBeTruthy();
  });
});

describe.each(defs.map((d) => [d.id, d] as const))('%s', (_id, def) => {
  const o = sample(def);
  const model = buildModel(def, o, kit());

  it('builds a model the size of the item, front toward +Z', () => {
    const s = stats(model);
    expect(s.finite).toBe(true);
    expect(s.meshes).toBeGreaterThan(0);
    expect(s.meshes).toBeLessThanOrEqual(24);
    expect(s.tris).toBeLessThan(40000);
    const b = boxOf(model, (slot) => !ABOVE.has(slot));
    const tolW = Math.max(0.8, def.width * 0.035);
    const tolD = Math.max(0.8, def.depth * 0.035);
    const tolH = Math.max(0.8, def.height * 0.035);
    expect(b.min.x).toBeGreaterThan(-def.width / 2 - tolW);
    expect(b.max.x).toBeLessThan(def.width / 2 + tolW);
    expect(b.max.x - b.min.x).toBeGreaterThan(def.width - 2 * tolW);
    expect(b.min.z).toBeGreaterThan(-def.depth / 2 - tolD);
    expect(b.max.z).toBeLessThan(def.depth / 2 + tolD);
    expect(b.max.z - b.min.z).toBeGreaterThan(def.depth - 2 * tolD);
    const recess = def.fx.recess ?? 0;
    expect(b.min.y).toBeGreaterThan(-recess - tolH);
    expect(b.min.y).toBeLessThan(-recess + tolH);
    expect(b.max.y).toBeLessThan(def.height + tolH);
    expect(b.max.y).toBeGreaterThan(def.height - tolH);
    if (def.fx.frontSlot) {
      const f = boxOf(model, (slot) => slot === def.fx.frontSlot);
      expect(f.isEmpty(), `front slot ${def.fx.frontSlot}`).toBe(false);
      expect(f.max.z).toBeGreaterThan(def.depth / 2 - Math.max(2.5, def.depth * 0.12) - (def.fx.frontInset ?? 0));
      expect((f.min.z + f.max.z) / 2).toBeGreaterThan(-0.5);
    }
  });

  it('tags every mesh with its paintable surface key', () => {
    model.traverse((c) => {
      const mesh = c as THREE.Mesh;
      if (mesh.isMesh) expect(String(mesh.userData.surface)).toMatch(new RegExp(`^${o.id}:[a-zA-Z]+$`));
    });
  });

  it('draws a plan symbol inside its footprint', () => {
    const d = new DrawingBuilder('fixtures');
    catalog.get(def.id)!.symbol(d, o, frame({ x: 0, y: 0 }, 0));
    expect(d.prims.length).toBeGreaterThan(0);
    expect(d.prims.some((p) => p.k === 'poly' && p.closed)).toBe(true);
    const eps = 0.6;
    const front = def.depth / 2 + eps + (def.fx.swing ?? 0);
    for (const p of d.prims) {
      const pts = p.k === 'poly' ? p.pts : p.k === 'text' ? [p.at] : p.k === 'arc' ? [p.c] : [p.at];
      for (const q of pts) {
        expect(Number.isFinite(q.x) && Number.isFinite(q.y)).toBe(true);
        expect(Math.abs(q.x)).toBeLessThanOrEqual(def.width / 2 + eps);
        expect(q.y).toBeGreaterThanOrEqual(-def.depth / 2 - eps);
        expect(q.y).toBeLessThanOrEqual(front);
      }
    }
  });

  it('resizes and mirrors without breaking', () => {
    const big = sample(def, { width: def.width * 1.25, depth: def.depth * 0.9, height: def.height * 1.1, mirrored: true });
    const m = buildModel(def, big, kit());
    expect(stats(m).finite).toBe(true);
    const b = boxOf(m, (slot) => !ABOVE.has(slot));
    expect(b.max.x - b.min.x).toBeGreaterThan(def.width * 1.25 * 0.9);
    // Squeezed hard, it still builds (no exceptions, no NaNs).
    for (const [w, d, h] of [
      [0.5, 0.5, 0.5],
      [2, 0.6, 1.5],
      [0.6, 2, 0.7],
    ]) {
      const small = sample(def, { width: def.width * w, depth: def.depth * d, height: def.height * h });
      expect(stats(buildModel(def, small, kit())).finite).toBe(true);
      const sym = new DrawingBuilder('fixtures');
      catalog.get(def.id)!.symbol(sym, small, frame({ x: 0, y: 0 }, 0));
      expect(sym.prims.length).toBeGreaterThan(0);
    }
  });
});

describe('item details', () => {
  it('lays out 5 gas burners on 30" and 6 on 36" ranges, inside the top', () => {
    const b30 = burnerLayout('gas', -14, 14, -12, 10);
    const b36 = burnerLayout('gas', -17, 17, -12, 10);
    expect(b30).toHaveLength(5);
    expect(b36).toHaveLength(6);
    for (const b of [...b30, ...b36]) expect(Math.abs(b.x) + b.r).toBeLessThan(17);
  });

  it('puts a kitchen sink faucet deck behind the bowls', () => {
    const [one] = kitchenBowls(33, 22, 1);
    expect(one.cz - one.d / 2).toBeCloseTo(-22 / 2 + 4.5);
    const two = kitchenBowls(33, 22, 2);
    expect(two).toHaveLength(2);
    expect(two[0].cx).toBeLessThan(0);
    expect(two[1].cx - two[1].w / 2).toBeGreaterThan(two[0].cx + two[0].w / 2);
  });

  it('turns the walls of extruded holes toward the hole (they stay visible from inside)', () => {
    const m = new Parts({ mat: () => new THREE.MeshStandardMaterial() }, (s) => s);
    m.prismY(roundedRect(20, 20, 1, 4), 0, 5, 'a', { holes: [roundedRect(10, 10, 1, 4)] });
    const geo = (m.build().children[0] as THREE.Mesh).geometry;
    const pos = geo.getAttribute('position');
    const a = new THREE.Vector3();
    const b = new THREE.Vector3();
    const c = new THREE.Vector3();
    let inner = 0;
    for (let i = 0; i < pos.count; i += 3) {
      a.fromBufferAttribute(pos, i);
      b.fromBufferAttribute(pos, i + 1);
      c.fromBufferAttribute(pos, i + 2);
      const n = b.clone().sub(a).cross(c.clone().sub(a));
      if (Math.abs(n.y) > 1e-6 * n.length()) continue;
      const mid = a.clone().add(b).add(c).multiplyScalar(1 / 3);
      if (Math.hypot(mid.x, mid.z) > 7.5) continue;
      inner += 1;
      // Facing the hole's center.
      expect(n.x * -mid.x + n.z * -mid.z).toBeGreaterThan(0);
    }
    expect(inner).toBeGreaterThan(8);
  });

  it('reuses cached geometry but gives every instance its own copy', () => {
    const def = fixtureDefs.get('fx-toilet-elongated')!;
    const a = buildModel(def, sample(def, { id: 'a' }), kit());
    const b = buildModel(def, sample(def, { id: 'b' }), kit());
    const ma = a.children[0] as THREE.Mesh;
    const mb = b.children[0] as THREE.Mesh;
    expect(ma.geometry).not.toBe(mb.geometry);
    expect(ma.geometry.getAttribute('position').array).not.toBe(mb.geometry.getAttribute('position').array);
    expect(Array.from(ma.geometry.getAttribute('position').array)).toEqual(Array.from(mb.geometry.getAttribute('position').array));
    expect(ma.userData.surface).toMatch(/^a:/);
    expect(mb.userData.surface).toMatch(/^b:/);
    // A different option is a different model.
    const c = buildModel(def, sample(def, { id: 'c', props: { lid: 'open' } }), kit());
    expect(boxOf(c).max.y).toBeGreaterThan(boxOf(a).max.y);
  });

  it('masks the countertop over counter sinks so their basins show through', () => {
    const def = fixtureDefs.get('fx-sink-kitchen-double-33')!;
    const m = buildModel(def, sample(def), kit());
    const masks: THREE.Mesh[] = [];
    const basins: THREE.Mesh[] = [];
    m.traverse((c) => {
      const mesh = c as THREE.Mesh;
      if (!mesh.isMesh) return;
      if (mesh.userData.countertopMask) masks.push(mesh);
      else if (mesh.renderOrder === -2) basins.push(mesh);
    });
    expect(masks).toHaveLength(1);
    expect(masks[0].renderOrder).toBe(-1);
    expect(masks[0].customDepthMaterial).toBeTruthy();
    expect(basins.length).toBeGreaterThan(0);
    // The basin hangs below the counter.
    expect(boxOf(m).min.y).toBeLessThan(-8);
  });
});

// ---------------------------------------------------------------------------
// Chimneys

const plane = (baseHeight: number, pitch: number, outline: { x: number; y: number }[]): RoofPlane => ({
  id: 'r1',
  levelId: 'L1',
  outline,
  baseA: { x: 0, y: 0 },
  baseB: { x: 100, y: 0 },
  up: { x: 0, y: 1 },
  baseHeight,
  pitch,
  thickness: 8,
});

describe('chimney height', () => {
  const footprint = [
    { x: 50, y: 40 },
    { x: 80, y: 40 },
    { x: 80, y: 60 },
    { x: 50, y: 60 },
  ];

  it('stands 36" above the highest wall without a roof', () => {
    const r = chimneyTop({ footprint, planes: [], wallTop: 96, base: 96 });
    expect(r.roof).toBeNull();
    expect(r.top).toBe(132);
  });

  it('stands 24" above the roof it passes through', () => {
    // A 6/12 plane rising away from y = 0 that ends just past the chimney.
    const p = plane(108, 6, [
      { x: -20, y: -20 },
      { x: 300, y: -20 },
      { x: 300, y: 62 },
      { x: -20, y: 62 },
    ]);
    // Directly over the footprint the roof is highest at its back edge (y = 60)...
    expect(highestRoofNear(footprint, [p], 0)).toBeCloseTo(108 + 0.5 * 60, 5);
    const r = chimneyTop({ footprint, planes: [p], wallTop: 96, base: 96, radius: 0 });
    expect(r.top).toBeCloseTo(108 + 0.5 * 60 + 24, 5);
    // ...and with the 10' rule, at the plane's upper edge 2" further on.
    expect(chimneyTop({ footprint, planes: [p], wallTop: 96, base: 96 }).top).toBeCloseTo(108 + 0.5 * 62 + 24, 5);
  });

  it('clears a ridge within 10 feet by 24"', () => {
    // The plane rises to a ridge at y = 150: within 10' of the chimney (y <= 60 + 120).
    const p = plane(108, 6, [
      { x: -20, y: -20 },
      { x: 300, y: -20 },
      { x: 300, y: 150 },
      { x: -20, y: 150 },
    ]);
    const r = chimneyTop({ footprint, planes: [p], wallTop: 96, base: 96 });
    expect(r.roof).toBeCloseTo(108 + 0.5 * 150, 5);
    expect(r.top).toBeCloseTo(108 + 75 + 24, 5);
    // A roof far away does not count.
    const far = plane(300, 6, [
      { x: 1000, y: 1000 },
      { x: 1100, y: 1000 },
      { x: 1100, y: 1100 },
    ]);
    expect(chimneyTop({ footprint, planes: [far], wallTop: 96, base: 96 }).roof).toBeNull();
  });

  it('builds a stack from a masonry fireplace up through the floor above and the roof', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 240, y: 0 }, 6, 96);
    addWall(d, 'L1', { x: 240, y: 0 }, { x: 240, y: 240 }, 6, 96);
    addWall(d, 'L1', { x: 240, y: 240 }, { x: 0, y: 240 }, 6, 96);
    addWall(d, 'L1', { x: 0, y: 240 }, { x: 0, y: 0 }, 6, 96);
    const up = addLevel(d, 'above');
    addWall(d, up.id, { x: 0, y: 0 }, { x: 240, y: 0 }, 6, 96);
    const def = fixtureDefs.get('fx-fireplace-masonry')!;
    const fp: PlacedObject = { ...sample(def), id: 'fp1', x: 120, y: 3 + def.depth / 2 };
    d.objects.push(fp);
    // A gable-side plane over the second floor: eave at y = -18, rising toward +y.
    const top = 96 + 12 + 96;
    d.roofPlanes = [
      {
        id: 'roof',
        levelId: up.id,
        outline: [
          { x: -18, y: -18 },
          { x: 258, y: -18 },
          { x: 258, y: 120 },
          { x: -18, y: 120 },
        ],
        baseA: { x: 0, y: -3 },
        baseB: { x: 240, y: -3 },
        up: { x: 0, y: 1 },
        baseHeight: top,
        pitch: 8,
        thickness: 8,
      },
    ];
    const store = new PlanStore();
    store.load(d);
    const o = store.object('fp1')!;
    // The breast was raised to the ceiling by the normalizer.
    expect(o.height).toBe(96);
    const s = stackOf(store, o)!;
    expect(s).toBeTruthy();
    expect(s.base).toBe(96);
    // The highest roof within 10' of the stack (y from 3 to 23, so up to y = 120) is the ridge.
    expect(s.roof).toBeCloseTo(top + (8 / 12) * (120 + 3), 3);
    expect(s.top).toBeCloseTo(s.roof! + 24, 3);
    const level2 = store.data.levels[1].id;
    expect(passesFloor(store, s, level2)).toBe(true);
    expect(passesFloor(store, s, 'L1')).toBe(false);
    expect(showsOn(store, s, level2)).toBe(true);
    expect(allStacks(store)).toHaveLength(1);
    // Turning the chimney off removes the stack.
    store.commit((dd) => {
      const x = dd.objects.find((q) => q.id === 'fp1')!;
      x.props = { ...x.props, chimney: 'none' };
    });
    expect(stackOf(store, store.object('fp1')!)).toBeNull();
  });

  it('runs a stovepipe to the ceiling, or through the roof', () => {
    const d = emptyPlan();
    const def = fixtureDefs.get('fx-wood-stove')!;
    d.objects.push({ ...sample(def), id: 'st', x: 100, y: 100 });
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 300, y: 0 }, 6, 96);
    const store = new PlanStore();
    store.load(d);
    const s = stackOf(store, store.object('st')!)!;
    expect(s.kind).toBe('pipe');
    expect(s.toCeilingOnly).toBe(true);
    expect(s.top).toBe(96);
    expect(s.base).toBe(def.height);
    store.commit((dd) => (dd.objects[0].props = { ...dd.objects[0].props, pipe: 'roof' }));
    const s2 = stackOf(store, store.object('st')!)!;
    expect(s2.toCeilingOnly).toBe(false);
    expect(s2.top).toBe(96 + 36);
  });
});

describe('editing', () => {
  it('keeps chimney hoods up to the ceiling', () => {
    const d = emptyPlan();
    const def = fixtureDefs.get('fx-hood-wall-36')!;
    d.objects.push({ ...sample(def), id: 'h' });
    const store = new PlanStore();
    store.load(d);
    store.commit((dd) => (dd.levels[0].height = 109));
    expect(store.object('h')!.height).toBe(109 - 66);
    store.commit((dd) => (dd.objects[0].props = { ...dd.objects[0].props, toCeiling: false }));
    store.commit((dd) => (dd.objects[0].height = 20));
    expect(store.object('h')!.height).toBe(20);
  });

  it('swaps an item for another of its family keeping its back edge', () => {
    const d = emptyPlan();
    const french = fixtureDefs.get('fx-fridge-french-36')!;
    d.objects.push({ ...sample(french), id: 'f', x: 50, y: 3 + french.depth / 2, props: { dispenser: false } });
    const store = new PlanStore();
    store.load(d);
    const next = fixtureDefs.get('fx-fridge-counter-depth-36')!;
    store.commit((dd) => replaceFixture(dd, 'f', next));
    const o = store.object('f')!;
    expect(o.catalogId).toBe(next.id);
    expect(o.depth).toBe(next.depth);
    expect(o.y - o.depth / 2).toBeCloseTo(3, 6);
    expect(o.props?.dispenser).toBe(false);
    expect(defOf(o)?.fx.family).toBe('refrigerator');
    // Undo restores the original.
    store.undo();
    expect(store.object('f')!.catalogId).toBe(french.id);
  });

  it('finds the countertop under a counter fixture (cabinets only, not any box)', () => {
    const d = emptyPlan();
    const sink = fixtureDefs.get('fx-sink-kitchen-single-33')!;
    d.objects.push(
      { id: 'cab', levelId: 'L1', catalogId: 'cab-base', x: 100, y: 50, rotation: Math.PI / 2, width: 36, depth: 24, height: 34.5, elevation: 0, props: { counterThickness: 2.25 } },
      { id: 'box', levelId: 'L1', catalogId: 'shape-box', x: 300, y: 50, rotation: 0, width: 36, depth: 25, height: 36.75, elevation: 0 },
      { ...sample(sink), id: 's', x: 102, y: 48, elevation: 10 },
    );
    const store = new PlanStore();
    store.load(d);
    const s = supportAt(store.data, store.object('s')!, { x: 102, y: 48 });
    expect(s?.host.id).toBe('cab');
    expect(s?.top).toBeCloseTo(36.75);
    expect(supportAt(store.data, store.object('s')!, { x: 300, y: 50 })).toBeNull();
  });

  it('lists fixtures in the schedule and the estimate', () => {
    const d = samplePlan();
    const toilet = fixtureDefs.get('fx-toilet-elongated')!;
    const fp = fixtureDefs.get('fx-fireplace-masonry')!;
    d.objects.push({ ...sample(toilet), id: 'wc', x: 497, y: 18 }, { ...sample(fp), id: 'fp', x: 22, y: 120, rotation: -Math.PI / 2 });
    const store = new PlanStore();
    store.load(d);
    const app = { store } as unknown as App;
    const rows = schedules.get('fixtures')!.rows(app);
    expect(rows.map((r) => r.item)).toEqual(['Toilet, Elongated', 'Fireplace, Masonry']);
    expect(rows[0].room).toBe('Bath');
    const lines = estimators.get('fixtures')!.estimate(app);
    expect(lines.find((l) => l.code === 'fx-toilet-elongated')).toMatchObject({ qty: 1, unit: 'ea', category: 'Plumbing Fixtures' });
    const chimney = lines.find((l) => l.code === 'chimney-masonry')!;
    // No roof: from the ceiling (96") to 36" above the walls (132") = 3 ft.
    expect(chimney.qty).toBeCloseTo(3, 5);
  });

  it('fills missing options on load and survives a save/load round trip', () => {
    const d = emptyPlan();
    const def = fixtureDefs.get('fx-fireplace-masonry')!;
    d.objects.push({ ...sample(def), id: 'm', props: { hearthDepth: 20 } });
    const store = new PlanStore();
    store.load(d);
    expect(store.object('m')!.props?.fireboxWidth).toBe(36);
    expect(store.object('m')!.props?.hearthDepth).toBe(20);
    const again = new PlanStore();
    again.load(JSON.parse(JSON.stringify(store.data)));
    expect(again.object('m')).toEqual(store.object('m'));
  });
});
