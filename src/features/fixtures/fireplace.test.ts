// Masonry fireplaces built into walls, exterior chimneys and glowing flames.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, PlanStore, type PlacedObject } from '../../core/model';
import '../walls/index';
import './index';
import { buildModel, fixtureDefs } from './defs';
import { buildIntoWall, masonryCuts, pullOutOfWall, wallBehind, wallThrough } from './inwall';
import { allStacks, showsOn, stackOf } from './stacks';

const def = fixtureDefs.get('fx-fireplace-masonry')!;

/** A fireplace as the place tool drops it against the inside (+y) face of a 6" wall along y = 0. */
function dropped(extra: Partial<PlacedObject> = {}): PlacedObject {
  return {
    id: 'fp',
    levelId: 'L1',
    catalogId: def.id,
    x: 100,
    y: 3 + def.depth / 2,
    rotation: 0,
    width: def.width,
    depth: def.depth,
    height: def.height,
    elevation: 0,
    props: JSON.parse(JSON.stringify(def.defaultProps)),
    ...extra,
  };
}

function wallPlan(): PlanStore {
  const d = emptyPlan();
  addWall(d, 'L1', { x: 0, y: 0 }, { x: 240, y: 0 }, 6, 96);
  const store = new PlanStore();
  store.load(d);
  return store;
}

describe('masonry fireplace in a wall', () => {
  it('is built into the wall it is dropped against: its back flush with the outside face', () => {
    const store = wallPlan();
    store.commit((d) => d.objects.push(dropped()));
    const o = store.object('fp')!;
    expect(o.y - o.depth / 2).toBeCloseTo(-3, 6);
    expect(o.props?._wall).toBeUndefined();
    const w = store.data.walls[0];
    expect(wallThrough(store.data, o)?.id).toBe(w.id);
    // The wall is cut over the fireplace's width and height.
    const cuts = masonryCuts(store.data, w, [], 0);
    expect(cuts).toHaveLength(1);
    expect(cuts[0].offset).toBeCloseTo(100, 6);
    expect(cuts[0].width).toBeCloseTo(def.width, 6);
    expect(cuts[0].height).toBeCloseTo(o.height, 6);
  });

  it('can be pulled out to stand against the wall and pushed back in', () => {
    const store = wallPlan();
    store.commit((d) => d.objects.push(dropped()));
    store.commit((d) => pullOutOfWall(d, d.objects[0]));
    let o = store.object('fp')!;
    expect(o.y - o.depth / 2).toBeCloseTo(3, 6);
    expect(wallThrough(store.data, o)).toBeNull();
    expect(wallBehind(store.data, o)).toBeTruthy();
    expect(masonryCuts(store.data, store.data.walls[0], [], 0)).toHaveLength(0);
    store.commit((d) => buildIntoWall(d, d.objects[0]));
    o = store.object('fp')!;
    expect(o.y - o.depth / 2).toBeCloseTo(-3, 6);
  });

  it('stays freestanding away from walls, and old plans keep their fireplaces where they are', () => {
    const store = wallPlan();
    store.commit((d) => d.objects.push(dropped({ y: 120 })));
    expect(store.object('fp')!.y).toBe(120);
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 240, y: 0 }, 6, 96);
    d.objects.push(dropped());
    const loaded = new PlanStore();
    loaded.load(d);
    expect(loaded.object('fp')!.y).toBe(3 + def.depth / 2);
    expect(loaded.object('fp')!.props?._wall).toBeUndefined();
  });
});

describe('exterior chimney', () => {
  it('rises from the ground behind the fireplace and shows on its own floor', () => {
    const store = wallPlan();
    store.commit((d) => d.objects.push(dropped({ props: { ...def.defaultProps, chimney: 'exterior' } })));
    const o = store.object('fp')!;
    const s = stackOf(store, o)!;
    expect(s.exterior).toBe(true);
    expect(s.base).toBeCloseTo(0, 6);
    // Outside the wall (y < -3), not through the house.
    for (const p of s.poly) expect(p.y).toBeLessThanOrEqual(-3 + 1e-6);
    expect(s.top).toBeGreaterThan(96);
    expect(showsOn(store, s, 'L1')).toBe(true);
    // Built into the wall: its body is cut; the stack outside the wall needs no cut.
    expect(masonryCuts(store.data, store.data.walls[0], allStacks(store), 0)).toHaveLength(1);
  });

  it('cuts the walls an inside chimney passes through on the floors above', () => {
    const store = wallPlan();
    store.commit((d) => {
      d.objects.push(dropped());
      d.levels.push({ id: 'L2', name: 'Floor 2', elevation: 0, height: 96, floorThickness: 12 } as (typeof d.levels)[number]);
      addWall(d, 'L2', { x: 0, y: 0 }, { x: 240, y: 0 }, 6, 96);
    });
    const upper = store.data.walls.find((w) => w.levelId === 'L2')!;
    const lv = store.level('L2')!;
    const cuts = masonryCuts(store.data, upper, allStacks(store), lv.elevation);
    expect(cuts).toHaveLength(1);
    expect(cuts[0].offset).toBeCloseTo(100, 6);
    expect(cuts[0].width).toBeCloseTo(30, 6);
  });
});

describe('flames', () => {
  it('are glowing textured cards, not solid cones', () => {
    const o = dropped();
    const g = buildModel(def, o, { mat: () => new THREE.MeshStandardMaterial({ map: new THREE.Texture() }) });
    const flames: THREE.Mesh[] = [];
    g.traverse((c) => {
      const m = c as THREE.Mesh;
      if (m.isMesh && /:(flame|flameCore)$/.test(String(m.userData.surface))) flames.push(m);
    });
    expect(flames.length).toBeGreaterThan(0);
    for (const m of flames) {
      expect(m.geometry.getAttribute('uv')).toBeTruthy();
      expect(m.userData.keepUVs).toBe(true);
      const mat = m.material as THREE.MeshStandardMaterial;
      expect(mat.blending).toBe(THREE.AdditiveBlending);
      expect(mat.depthWrite).toBe(false);
      expect(mat.emissiveMap).toBe(mat.map);
      // They cast no shadow.
      expect(m.customDepthMaterial).toBeTruthy();
    }
    // Unlit: no flame cards.
    const off = buildModel(def, { ...o, id: 'fp2', props: { ...o.props, fire: false } }, { mat: () => new THREE.MeshStandardMaterial() });
    let n = 0;
    off.traverse((c) => {
      if ((c as THREE.Mesh).isMesh && /:flame/.test(String(c.userData.surface))) n += 1;
    });
    expect(n).toBe(0);
  });
});
