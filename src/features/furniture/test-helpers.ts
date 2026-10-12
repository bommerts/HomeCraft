// Test-only helpers (imported by *.test.ts, never by the app): a ModelKit on
// plain three.js, like core/catalog.ts makes for the 3D view, and helpers to
// build an item's model and symbol for a sample object.

import * as THREE from 'three';
import { DrawingBuilder, frame, type Prim } from '../../core/drawing';
import type { PlacedObject } from '../../core/model';
import type { CatalogItem, ModelKit } from '../../core/registry';

/** A minimal ModelKit: one MeshStandardMaterial per slot, recording the slots asked for. */
export function testKit(o: PlacedObject, used: Set<string> = new Set()): ModelKit {
  const mats = new Map<string, THREE.Material>();
  const mat = (slot: string): THREE.Material => {
    used.add(slot);
    let m = mats.get(slot);
    if (!m) mats.set(slot, (m = new THREE.MeshStandardMaterial({ name: slot })));
    return m;
  };
  const part = (geo: THREE.BufferGeometry, slot: string): THREE.Mesh => {
    const m = new THREE.Mesh(geo, mat(slot));
    m.userData.surface = `${o.id}:${slot}`;
    return m;
  };
  return {
    THREE,
    mat,
    box: (w, h, d, x, y, z, slot) => {
      const m = part(new THREE.BoxGeometry(w, h, d), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    cylinder: (rt, rb, h, x, y, z, slot, seg = 24) => {
      const m = part(new THREE.CylinderGeometry(rt, rb, h, seg), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    sphere: (r, x, y, z, slot) => {
      const m = part(new THREE.SphereGeometry(r, 20, 14), slot);
      m.position.set(x, y, z);
      return m;
    },
    extrude: (outline, depth, z, slot) => {
      const geo = new THREE.ExtrudeGeometry(new THREE.Shape(outline.map((p) => new THREE.Vector2(p.x, p.y))), { depth, bevelEnabled: false });
      geo.translate(0, 0, z);
      return part(geo, slot);
    },
    lathe: (profile, slot, seg = 32) => part(new THREE.LatheGeometry(profile.map((p) => new THREE.Vector2(p.x, p.y)), seg), slot),
    group: (...children) => {
      const g = new THREE.Group();
      for (const c of children) g.add(c);
      return g;
    },
  };
}

/** A placed object for an item at its default size (or overrides). */
export function sampleObject(item: CatalogItem, over: Partial<PlacedObject> = {}): PlacedObject {
  return {
    id: 'obj-test',
    levelId: 'L1',
    catalogId: item.id,
    x: 0,
    y: 0,
    rotation: 0,
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: item.elevation ?? 0,
    props: item.defaultProps ? JSON.parse(JSON.stringify(item.defaultProps)) : undefined,
    ...over,
  };
}

export interface BuiltModel {
  root: THREE.Object3D;
  box: THREE.Box3;
  meshes: THREE.Mesh[];
  slots: Set<string>;
  triangles: number;
}

export function buildModel(item: CatalogItem, o: PlacedObject): BuiltModel {
  const slots = new Set<string>();
  const root = item.model(o, testKit(o, slots));
  root.updateMatrixWorld(true);
  const meshes: THREE.Mesh[] = [];
  root.traverse((c) => {
    if ((c as THREE.Mesh).isMesh) meshes.push(c as THREE.Mesh);
  });
  const box = new THREE.Box3();
  let triangles = 0;
  for (const m of meshes) {
    const g = m.geometry;
    const pos = g.getAttribute('position');
    triangles += (g.index ? g.index.count : pos.count) / 3;
    const v = new THREE.Vector3();
    for (let i = 0; i < pos.count; i++) box.expandByPoint(v.fromBufferAttribute(pos, i).applyMatrix4(m.matrixWorld));
  }
  return { root, box, meshes, slots, triangles };
}

/** All world-space vertex positions of a built model's meshes (optionally only some slots). */
export function vertices(b: BuiltModel, slot?: string): THREE.Vector3[] {
  const out: THREE.Vector3[] = [];
  for (const m of b.meshes) {
    if (slot && !String(m.userData.surface ?? '').endsWith(`:${slot}`)) continue;
    const pos = m.geometry.getAttribute('position');
    for (let i = 0; i < pos.count; i++) out.push(new THREE.Vector3().fromBufferAttribute(pos, i).applyMatrix4(m.matrixWorld));
  }
  return out;
}

export function drawSymbol(item: CatalogItem, o: PlacedObject): Prim[] {
  const d = new DrawingBuilder('test');
  item.symbol(d, o, frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored));
  return d.prims;
}
