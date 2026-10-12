// World UVs on indexed geometry, the shared library-object models, and the
// overview framing helper.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from './app';
import { applyWorldUVs, buildScene, disposeTree } from './build3d';
import { objectModelStats } from './catalog';
import { emptyPlan, PlanStore, type PlacedObject } from './model';
import { registerCatalogItem } from './registry';
import { fitBoxView } from './view3d';

describe('applyWorldUVs', () => {
  it('keeps a box indexed with its 24 vertices and projects each face', () => {
    const mesh = new THREE.Mesh(new THREE.BoxGeometry(10, 20, 30));
    mesh.position.set(100, 10, 50);
    mesh.updateMatrixWorld(true);
    applyWorldUVs(mesh);
    const geo = mesh.geometry as THREE.BufferGeometry;
    expect(geo.index).not.toBeNull();
    expect(geo.getAttribute('position').count).toBe(24);
    const pos = geo.getAttribute('position');
    const uv = geo.getAttribute('uv');
    const n = geo.getAttribute('normal');
    for (let i = 0; i < pos.count; i++) {
      const p = new THREE.Vector3().fromBufferAttribute(pos, i).applyMatrix4(mesh.matrixWorld);
      if (Math.abs(n.getY(i)) > 0.9) {
        // Top and bottom: u = x, v = -z (inches).
        expect(uv.getX(i)).toBeCloseTo(p.x);
        expect(uv.getY(i)).toBeCloseTo(-p.z);
      } else expect(uv.getY(i)).toBeCloseTo(p.y);
    }
  });

  it('splits only the vertices shared by faces that project differently', () => {
    const geo = new THREE.SphereGeometry(10, 16, 12);
    const before = geo.getAttribute('position').count;
    const mesh = new THREE.Mesh(geo);
    mesh.updateMatrixWorld(true);
    applyWorldUVs(mesh);
    const after = mesh.geometry as THREE.BufferGeometry;
    expect(after.index).not.toBeNull();
    expect(after.getAttribute('position').count).toBeGreaterThan(before);
    // Far fewer than one vertex per triangle corner.
    expect(after.getAttribute('position').count).toBeLessThan(after.index!.count / 2);
    expect(after.getAttribute('uv').count).toBe(after.getAttribute('position').count);
    expect(after.getAttribute('normal').count).toBe(after.getAttribute('position').count);
  });

  it('gives non-indexed geometry one UV per corner', () => {
    const shape = new THREE.Shape([new THREE.Vector2(0, 0), new THREE.Vector2(10, 0), new THREE.Vector2(10, 5)]);
    const mesh = new THREE.Mesh(new THREE.ExtrudeGeometry(shape, { depth: 4, bevelEnabled: false }));
    mesh.updateMatrixWorld(true);
    applyWorldUVs(mesh);
    const geo = mesh.geometry as THREE.BufferGeometry;
    expect(geo.getAttribute('uv').count).toBe(geo.getAttribute('position').count);
  });
});

describe('shared library object models', () => {
  let reads = 0;
  registerCatalogItem({
    id: 'test-table',
    name: 'Test Table',
    category: 'Furniture/Test',
    width: 40,
    depth: 30,
    height: 30,
    slots: { top: 'paint-white', legs: 'default' },
    symbol: () => {},
    model: (_o, kit) => {
      reads += 1;
      return kit.group(kit.box(40, 2, 30, 0, 28, 0, 'top'), kit.box(2, 28, 2, -18, 0, -13, 'legs'), kit.box(2, 28, 2, 18, 0, 13, 'legs'));
    },
  });
  registerCatalogItem({
    id: 'test-placed',
    name: 'Reads its position',
    category: 'Furniture/Test',
    width: 10,
    depth: 10,
    height: 10,
    symbol: () => {},
    model: (o, kit) => kit.box(10, 10 + (o.x > 0 ? 1 : 0), 10, 0, 0, 0, 'body'),
  });

  const obj = (id: string, catalogId: string, x: number): PlacedObject => ({ id, levelId: 'L1', catalogId, x, y: 0, rotation: 0, width: 40, depth: 30, height: 30, elevation: 0 });

  function scene(store: PlanStore): THREE.Group {
    return buildScene({ store } as unknown as App).root;
  }

  it('builds a model once for identical objects and merges its parts per material', () => {
    const store = new PlanStore();
    const d = emptyPlan();
    d.objects = [obj('a', 'test-table', 0), obj('b', 'test-table', 100), obj('c', 'test-table', 200), obj('p', 'test-placed', 5)];
    d.materials = { 'c:top': 'trim-white' };
    store.load(d);
    reads = 0;
    const root = scene(store);
    // a and b share one model; c (painted) gets its own.
    expect(reads).toBe(2);
    const meshesOf = (id: string): THREE.Mesh[] => {
      const out: THREE.Mesh[] = [];
      root.traverse((m) => {
        if ((m as THREE.Mesh).isMesh && m.userData.ref?.id === id) out.push(m as THREE.Mesh);
      });
      return out;
    };
    const [a] = meshesOf('a');
    const [b] = meshesOf('b');
    expect(meshesOf('a')).toHaveLength(1);
    expect(a.geometry).toBe(b.geometry);
    expect(a.geometry.groups).toHaveLength(2);
    // Each copy names its own painter surfaces.
    expect([...a.userData.surfaces].sort()).toEqual(['a:legs', 'a:top']);
    expect([...b.userData.surfaces].sort()).toEqual(['b:legs', 'b:top']);
    // The model that reads its position is built per object.
    expect(objectModelStats().perObject).toContain('test-placed');
    // Shared geometry survives disposing the scene, and the next build reuses it.
    disposeTree(root);
    reads = 0;
    const again = scene(store);
    expect(reads).toBe(0);
    let shared = 0;
    again.traverse((m) => {
      if ((m as THREE.Mesh).isMesh && m.userData.ref?.id === 'a' && (m as THREE.Mesh).geometry === a.geometry) shared += 1;
    });
    expect(shared).toBe(1);
  });
});

describe('fitBoxView', () => {
  it('shows the whole box from the given direction, filling the view', () => {
    const box = new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(600, 250, 400));
    const dir = new THREE.Vector3(-0.62, 0.43, 1).normalize();
    const { position, target } = fitBoxView(box, dir, 55, 1.6, 0.92);
    const cam = new THREE.PerspectiveCamera(55, 1.6, 1, 100000);
    cam.position.copy(position);
    cam.lookAt(target);
    cam.updateMatrixWorld(true);
    let maxX = 0;
    let maxY = 0;
    for (const x of [0, 600]) {
      for (const y of [0, 250]) {
        for (const z of [0, 400]) {
          const p = new THREE.Vector3(x, y, z).project(cam);
          expect(Math.abs(p.x)).toBeLessThanOrEqual(0.93);
          expect(Math.abs(p.y)).toBeLessThanOrEqual(0.93);
          maxX = Math.max(maxX, Math.abs(p.x));
          maxY = Math.max(maxY, Math.abs(p.y));
        }
      }
    }
    // Tight: one direction touches the margin.
    expect(Math.max(maxX, maxY)).toBeGreaterThan(0.85);
    // Looking down about 20°.
    const down = THREE.MathUtils.radToDeg(Math.asin(new THREE.Vector3().subVectors(target, position).normalize().y));
    expect(down).toBeGreaterThan(-25);
    expect(down).toBeLessThan(-15);
  });
});
