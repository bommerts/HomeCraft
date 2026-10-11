// Quality net for the furniture library: every item's 3D model fills its
// box, follows a resize, faces +Z, uses only declared material slots, and
// its plan symbol stays inside the footprint.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import '../../core/materials';
import { primBounds } from '../../core/drawing';
import { emptyPlan, PlanStore, type PlacedObject } from '../../core/model';
import { catalog, materialDefs } from '../../core/registry';
import { furnitureItems, underlayIds } from './define';
import { rugsFirst } from './index';
import { kelvinToHex } from './items/decor';
import { tableLayout } from './items/dining';
import { clearModelCache, Model, roundedBoxGeometry } from './mesh';
import { buildModel, drawSymbol, sampleObject, testKit, vertices } from './test-helpers';

const TOP_LEVEL = ['Furniture', 'Decor', 'Appliances', 'Plumbing', 'Cabinets', 'Lighting', 'Electrical', 'Mechanical', 'Fireplaces', 'Structure', 'Plants', 'Outdoor', 'Shapes'];

function expectNear(actual: number, want: number, tol: number, what: string): void {
  if (Math.abs(actual - want) > tol) throw new Error(`${what}: ${actual.toFixed(2)} is not within ${tol.toFixed(2)} of ${want.toFixed(2)}`);
}

function expectBox(box: THREE.Box3, o: PlacedObject, label: string): void {
  const size = box.getSize(new THREE.Vector3());
  expectNear(size.x, o.width, o.width * 0.1, `${label} width`);
  expectNear(size.y, o.height, o.height * 0.1, `${label} height`);
  expectNear(size.z, o.depth, o.depth * 0.1, `${label} depth`);
  expect(box.min.y, `${label} goes below the floor`).toBeGreaterThanOrEqual(-0.01);
  const c = box.getCenter(new THREE.Vector3());
  expectNear(c.x, 0, o.width * 0.06, `${label} centre x`);
  expectNear(c.z, 0, o.depth * 0.06, `${label} centre z`);
}

describe('furniture library', () => {
  it('registers 70+ items with unique ids in the standard categories', () => {
    expect(furnitureItems.length).toBeGreaterThanOrEqual(70);
    const ids = new Set(furnitureItems.map((i) => i.id));
    expect(ids.size).toBe(furnitureItems.length);
    for (const it of furnitureItems) {
      expect(TOP_LEVEL, it.id).toContain(it.category.split('/')[0]);
      expect(catalog.get(it.id)).toBe(it);
    }
  });

  it('registers a material for every default slot', () => {
    for (const it of furnitureItems) for (const [slot, id] of Object.entries(it.slots ?? {})) expect(materialDefs.get(id), `${it.id}:${slot} -> ${id}`).toBeTruthy();
  });

  it('rebuilds only objects whose item, size or options changed (model cache)', () => {
    clearModelCache();
    const o = { ...sampleObject(furnitureItems[0]), catalogId: 'test-cache-item' };
    let calls = 0;
    const make = (m: Model): void => {
      calls += 1;
      m.box('fabric', m.W, m.H, m.D, 0, 0, 0);
    };
    const first = Model.cached(o, testKit(o), make) as THREE.Group;
    const other = { ...o, id: 'obj-2', x: 500, rotation: 1 };
    const second = Model.cached(other, testKit(other), make) as THREE.Group;
    expect(calls).toBe(1);
    expect((second.children[0] as THREE.Mesh).userData.surface).toBe('obj-2:fabric');
    expect((second.children[0] as THREE.Mesh).geometry).not.toBe((first.children[0] as THREE.Mesh).geometry);
    Model.cached({ ...o, width: o.width + 1 }, testKit(o), make);
    Model.cached({ ...o, props: { seats: 2 } }, testKit(o), make);
    expect(calls).toBe(3);
    clearModelCache();
  });

  it('keeps every model within a sensible triangle budget', () => {
    let total = 0;
    for (const it of furnitureItems) total += buildModel(it, sampleObject(it)).triangles;
    expect(total / furnitureItems.length).toBeLessThan(5000);
  });
});

describe.each(furnitureItems.map((it) => [it.id, it] as const))('%s', (_id, item) => {
  it('model fills its box, front +Z, nothing below the floor', () => {
    const o = sampleObject(item);
    const b = buildModel(item, o);
    expect(b.meshes.length).toBeGreaterThan(0);
    expectBox(b.box, o, item.id);
    expect(b.triangles, 'triangle budget').toBeLessThan(40000);
    const front = item.def.front;
    if (front === 'back') {
      const top = vertices(b).filter((v) => v.y > b.box.max.y - o.height * 0.2);
      const mean = top.reduce((s, v) => s + v.z, 0) / top.length;
      expect(mean, 'the tall part should be at the back (-Z)').toBeLessThan(-o.depth * 0.05);
    }
    if (front === 'wall') expectNear(b.box.min.z, -o.depth / 2, Math.max(0.05, o.depth * 0.03), 'back against the wall');
    for (const slot of ['pulls', 'screen']) {
      const vs = vertices(b, slot);
      if (!vs.length) continue;
      const mean = vs.reduce((s, v) => s + v.z, 0) / vs.length;
      expect(mean, `${slot} on the front`).toBeGreaterThan(0);
    }
  });

  it('model follows a resized box and uses only declared slots', () => {
    const o = sampleObject(item, { width: item.width * 1.3, depth: item.depth * 0.85, height: item.height * 1.15, id: 'obj-resized' });
    const b = buildModel(item, o);
    expectBox(b.box, o, `${item.id} resized`);
    for (const slot of b.slots) expect(Object.keys(item.slots ?? {}), `${item.id} uses undeclared slot`).toContain(slot);
    for (const m of b.meshes) expect(String(m.userData.surface)).toBe(`obj-resized:${m.name}`);
  });

  it('symbol stays inside the footprint', () => {
    const o = sampleObject(item);
    const prims = drawSymbol(item, o);
    expect(prims.length).toBeGreaterThan(0);
    const bb = primBounds(prims)!;
    const eps = 0.02 + Math.max(o.width, o.depth) * 0.002;
    expect(bb.minX).toBeGreaterThanOrEqual(-o.width / 2 - eps);
    expect(bb.maxX).toBeLessThanOrEqual(o.width / 2 + eps);
    expect(bb.minY).toBeGreaterThanOrEqual(-o.depth / 2 - eps);
    expect(bb.maxY).toBeLessThanOrEqual(o.depth / 2 + eps);
    for (const p of prims) if (p.k === 'poly') for (const q of p.pts) expect(Number.isFinite(q.x) && Number.isFinite(q.y)).toBe(true);
  });
});

describe('details', () => {
  it('rounded boxes keep their size', () => {
    const g = roundedBoxGeometry(20, 6, 10, 2, 2, 0);
    g.computeBoundingBox();
    const s = g.boundingBox!.getSize(new THREE.Vector3());
    expectNear(s.x, 20, 0.01, 'x');
    expectNear(s.y, 6, 0.01, 'y');
    expectNear(s.z, 10, 0.01, 'z');
  });

  it('keeps rugs first so furniture draws over them', () => {
    const d = emptyPlan();
    const mk = (id: string, catalogId: string): PlacedObject => ({ id, levelId: 'L1', catalogId, x: 0, y: 0, rotation: 0, width: 1, depth: 1, height: 1, elevation: 0 });
    d.objects = [mk('a', 'furn-sofa'), mk('b', 'furn-rug-8x10'), mk('c', 'furn-coffee-table'), mk('d', 'furn-rug-round')];
    rugsFirst(d);
    expect(d.objects.map((o) => o.id)).toEqual(['b', 'd', 'a', 'c']);
    expect(underlayIds.has('furn-rug-runner')).toBe(true);
  });

  it('rug order survives a store commit and reload', () => {
    const store = new PlanStore();
    store.load(emptyPlan());
    const lv = store.data.levels[0].id;
    store.commit((d) => {
      d.objects.push({ id: 's', levelId: lv, catalogId: 'furn-sofa', x: 0, y: 0, rotation: 0, width: 84, depth: 36, height: 34, elevation: 0 });
      d.objects.push({ id: 'r', levelId: lv, catalogId: 'furn-rug-5x8', x: 0, y: 0, rotation: 0, width: 60, depth: 96, height: 0.5, elevation: 0 });
    });
    expect(store.data.objects.map((o) => o.id)).toEqual(['r', 's']);
    store.load(JSON.parse(JSON.stringify(store.data)));
    expect(store.data.objects.map((o) => o.id)).toEqual(['r', 's']);
  });

  it('dining tables grow and shrink with their chairs', () => {
    const on = tableLayout('furn-dining-table-6', 100, 64, 38, true);
    expect(on.table.w).toBeCloseTo(72);
    expect(on.table.d).toBeCloseTo(36);
    expect(on.table.h).toBeCloseTo(30);
    expect(on.chairs.length).toBe(6);
    const off = tableLayout('furn-dining-table-6', 72, 36, 30, false);
    expect(off.table.w).toBeCloseTo(72);
    expect(off.chairs.length).toBe(0);
    expect(tableLayout('furn-dining-table-round', 76, 76, 38, true).chairs.length).toBe(4);
    expect(tableLayout('furn-dining-table-8', 124, 68, 38, true).chairs.length).toBe(8);
  });

  it('lamps give warm light', () => {
    for (const id of ['furn-floor-lamp', 'furn-table-lamp']) {
      const it = catalog.get(id)!;
      const o = sampleObject(it);
      const lights = it.lights!(o);
      expect(lights.length).toBe(1);
      expect(lights[0].lumens).toBeGreaterThanOrEqual(700);
      expect(lights[0].position[1]).toBeLessThanOrEqual(o.height);
      expect(lights[0].position[1]).toBeGreaterThan(o.height * 0.5);
    }
    expect(kelvinToHex(2700)).toMatch(/^#ff[a-f0-9]{4}$/);
    const warm = parseInt(kelvinToHex(2700).slice(5, 7), 16);
    const cool = parseInt(kelvinToHex(6500).slice(5, 7), 16);
    expect(warm).toBeLessThan(cool);
  });

  it('table lamps and vases sit on tables by default', () => {
    for (const id of ['furn-table-lamp', 'furn-vase']) expect(catalog.get(id)!.elevation).toBe(30);
    expect(catalog.get('furn-wall-art')!.elevation).toBe(54);
    expect(catalog.get('furn-wall-art')!.mount).toBe('wall');
    expect(catalog.get('furn-tv-65')!.mount).toBe('wall');
    expect(catalog.get('furn-curtains')!.mount).toBe('wall');
    expect(catalog.get('furn-closet-shelf-rod')!.mount).toBe('wall');
    expect(catalog.get('furn-closet-shelf-rod')!.depth).toBe(12);
  });

  it('bed sizes', () => {
    const size = (id: string): [number, number] => [catalog.get(id)!.width, catalog.get(id)!.depth];
    expect(size('furn-bed-twin')).toEqual([39, 75]);
    expect(size('furn-bed-full')).toEqual([54, 75]);
    expect(size('furn-bed-queen')).toEqual([60, 80]);
    expect(size('furn-bed-king')).toEqual([76, 80]);
    expect(size('furn-bed-cal-king')).toEqual([72, 84]);
  });

  it('table chairs and bar stool height change the model', () => {
    const t = catalog.get('furn-dining-table-4')!;
    const withChairs = buildModel(t, sampleObject(t));
    const off = sampleObject(t, { props: { chairs: false }, width: 48, depth: 30, height: 30 });
    const without = buildModel(t, off);
    expect(withChairs.slots.has('seat')).toBe(true);
    expect(without.slots.has('seat')).toBe(false);
    expectBox(without.box, off, 'table without chairs');
  });
});
