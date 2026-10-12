import { describe, expect, it } from 'vitest';
import * as THREE from 'three';
import { TDSLoader } from 'three/examples/jsm/loaders/TDSLoader.js';
import { bakedMeshes, buildExportNodes, cleanGeometry, nodeMeshes, sourceBounds, weld, type SourceMesh } from './scene-export';
import { writeCollada, writeObj } from './mesh-writers';
import { write3ds } from './three-ds';
import { writeDxf3d } from './dxf3d';
import { parseDxf } from './dxf-parser';

const white = new THREE.MeshStandardMaterial({ color: '#ffffff', name: 'paint-white' });
const oak = new THREE.MeshStandardMaterial({ color: '#c8a070', name: 'floor-oak' });

function src(geo: THREE.BufferGeometry, mat: THREE.Material | THREE.Material[], at: [number, number, number], meta: Record<string, unknown> = {}, rotY = 0): SourceMesh {
  const mesh = new THREE.Mesh(geo, mat);
  mesh.position.set(...at);
  mesh.rotation.y = rotY;
  mesh.updateMatrixWorld(true);
  Object.assign(mesh.userData, meta);
  return { mesh, meta: mesh.userData, matrix: mesh.matrixWorld.clone() };
}

/** A built mesh like the 3D view makes them: non-indexed, its own geometry copy. */
const chair = (): THREE.BufferGeometry => new THREE.BoxGeometry(18, 32, 18).toNonIndexed();

describe('3D export scene', () => {
  it('welds non-indexed meshes into indexed ones', () => {
    const g = cleanGeometry(new THREE.BoxGeometry(10, 10, 10).toNonIndexed(), false)!;
    expect(g.getIndex()?.count).toBe(36);
    // Flat-shaded box: 4 vertices per face.
    expect(g.getAttribute('position').count).toBe(24);
    expect(g.getAttribute('uv')).toBeUndefined();
    // A smooth sphere shares its vertices.
    const s = weld(new THREE.SphereGeometry(5, 16, 8).toNonIndexed());
    expect(s.getAttribute('position').count).toBeLessThan(new THREE.SphereGeometry(5, 16, 8).getAttribute('position').count + 1);
  });

  it('writes repeated objects once and merges the rest per floor, layer and material', () => {
    const list = [
      src(chair(), oak, [0, 16, 0], { layer: 'furniture', levelId: 'L1', ref: { type: 'object', id: 'o1' } }),
      src(chair(), oak, [100, 16, 0], { layer: 'furniture', levelId: 'L1', ref: { type: 'object', id: 'o2' } }, Math.PI / 2),
      src(chair(), oak, [200, 16, 0], { layer: 'furniture', levelId: 'L1', ref: { type: 'object', id: 'o3' } }),
      src(new THREE.BoxGeometry(240, 96, 6).toNonIndexed(), white, [0, 48, -50], { layer: 'walls', levelId: 'L1' }),
      src(new THREE.BoxGeometry(6, 96, 180).toNonIndexed(), white, [120, 48, 40], { layer: 'walls', levelId: 'L1' }),
    ];
    const post = new THREE.Matrix4().makeScale(0.0254, 0.0254, 0.0254);
    const scene = buildExportNodes(list, { post, levelName: () => 'Floor 1', layerName: (id) => (id === 'walls' ? 'Walls' : 'Furniture') });
    const chairs = scene.nodes.filter((n) => n.name.startsWith('furniture'));
    expect(chairs).toHaveLength(3);
    expect(new Set(chairs.map((n) => n.geometry)).size).toBe(1);
    const walls = scene.nodes.filter((n) => n.name.startsWith('Floor 1 - Walls'));
    expect(walls).toHaveLength(1);
    expect(walls[0].name).toBe('Floor 1 - Walls - paint-white');
    expect(walls[0].group).toBe('Floor 1 - Walls');
    expect(scene.triangles).toBe(5 * 12);
    // The baked and the instanced model cover the same space as the source.
    const bounds = sourceBounds(list);
    const out = new THREE.Box3();
    for (const m of bakedMeshes(scene)) {
      m.geometry.computeBoundingBox();
      out.union(m.geometry.boundingBox!);
    }
    expect(out.min.x).toBeCloseTo(bounds.min.x * 0.0254, 5);
    expect(out.max.z).toBeCloseTo(bounds.max.z * 0.0254, 5);
    const meshes = nodeMeshes(scene);
    const placed = new THREE.Box3();
    for (const m of meshes) placed.expandByObject(m);
    expect(placed.max.x).toBeCloseTo(bounds.max.x * 0.0254, 5);
  });

  it('shares a COLLADA geometry among nodes with matrices', () => {
    const list = [src(chair(), oak, [0, 16, 0], { layer: 'furniture' }), src(chair(), oak, [100, 16, 0], { layer: 'furniture' })];
    const scene = buildExportNodes(list, { post: new THREE.Matrix4() });
    const text = writeCollada(nodeMeshes(scene), { date: '2026-01-01T00:00:00Z' });
    expect(text.match(/<geometry /g)).toHaveLength(1);
    expect(text.match(/<node /g)).toHaveLength(2);
    expect(text).toContain('<matrix sid="transform">1 0 0 100 0 1 0 16 0 0 1 0 0 0 0 1</matrix>');
  });

  it('writes texture coordinates and map_Kd for OBJ when textures are given', () => {
    const tex = new THREE.Texture();
    const mat = new THREE.MeshStandardMaterial({ color: '#ffffff', name: 'floor-oak', map: tex });
    const geo = new THREE.PlaneGeometry(48, 48);
    const list = [src(geo, mat, [0, 0, 0], { layer: 'floors' })];
    const scene = buildExportNodes(list, { post: new THREE.Matrix4(), instance: false });
    const meshes = bakedMeshes(scene);
    const matrix = new THREE.Matrix3().makeScale(1 / 48, 1 / 48);
    const { obj, mtl } = writeObj(meshes, 'house.mtl', new Map([[mat, { path: 'textures/floor-oak.jpg', matrix }]]));
    expect(mtl).toContain('map_Kd textures/floor-oak.jpg');
    const vts = obj.split('\n').filter((l) => l.startsWith('vt '));
    expect(vts.length).toBe(4);
    expect(obj).toMatch(/^f \d+\/\d+\/\d+ /m);
  });

  it('writes a 3DS file that three.js reads back', () => {
    const list = [src(chair(), oak, [0, 16, 0], { layer: 'furniture' }), src(new THREE.SphereGeometry(10, 12, 8), white, [50, 10, 0], { layer: 'furniture' })];
    const scene = buildExportNodes(list, { post: new THREE.Matrix4(), instance: false });
    const bytes = write3ds(bakedMeshes(scene));
    const group = new TDSLoader().parse(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer, '');
    let tris = 0;
    group.traverse((o) => {
      const m = o as THREE.Mesh;
      if (m.isMesh) tris += (m.geometry.getIndex()?.count ?? m.geometry.getAttribute('position').count) / 3;
    });
    expect(tris).toBe(scene.triangles);
  });

  it('writes every triangle as a 3DFACE on floor/layer CAD layers', () => {
    const list = [src(chair(), oak, [0, 16, 0], { layer: 'furniture', levelId: 'L1' })];
    const scene = buildExportNodes(list, { post: new THREE.Matrix4(), instance: false, levelName: () => 'Floor 1', layerName: () => 'Furniture' });
    const text = writeDxf3d(bakedMeshes(scene), { units: 'in' });
    const doc = parseDxf(text);
    expect(doc.stats['3DFACE']).toBe(12);
    expect(doc.layers.map((l) => l.name)).toContain('Floor 1 - Furniture');
  });
});
