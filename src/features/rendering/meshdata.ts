// Shared helpers for reading the built 3D model: world-space triangle soups
// (edge lines, plan sun shadows), visibility and glass tests.

import * as THREE from 'three';

export function isShown(o: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
}

/** Window glass and other see-through materials. */
export function isGlassy(m: THREE.Material): boolean {
  const s = m as THREE.MeshPhysicalMaterial;
  return (m.transparent && m.opacity < 0.95) || (s.transmission ?? 0) > 0.2;
}

/** Hidden from the cameras by the view (Hide Camera-Facing Exterior Walls uses three.js layer 0). */
export function isHiddenByView(o: THREE.Object3D): boolean {
  return !o.layers.isEnabled(0);
}

/** Triangles of a mesh, counting instances. */
export function triangleCount(mesh: THREE.Mesh): number {
  const geo = mesh.geometry;
  const pos = geo.getAttribute('position') as THREE.BufferAttribute | undefined;
  if (!pos) return 0;
  const verts = geo.getIndex()?.count ?? pos.count;
  const inst = mesh as THREE.InstancedMesh;
  return Math.floor(verts / 3) * (inst.isInstancedMesh ? inst.count : 1);
}

/**
 * World-space positions (9 numbers per triangle) of the meshes, with
 * instanced meshes expanded. Matrices must be current (updateMatrixWorld).
 */
export function worldTriangles(meshes: THREE.Mesh[]): Float32Array {
  let total = 0;
  for (const m of meshes) total += triangleCount(m) * 9;
  const out = new Float32Array(total);
  let o = 0;
  const m4 = new THREE.Matrix4();
  for (const mesh of meshes) {
    const geo = mesh.geometry;
    const pos = geo.getAttribute('position') as THREE.BufferAttribute | THREE.InterleavedBufferAttribute | undefined;
    if (!pos) continue;
    const index = geo.getIndex();
    const verts = index ? index.count : pos.count;
    const tri = Math.floor(verts / 3) * 3;
    const inst = mesh as THREE.InstancedMesh;
    const count = inst.isInstancedMesh ? inst.count : 1;
    const plain = !(pos as THREE.InterleavedBufferAttribute).isInterleavedBufferAttribute && (pos as THREE.BufferAttribute).itemSize === 3 && !pos.normalized;
    const arr = plain ? (pos as THREE.BufferAttribute).array : null;
    const idx = index ? index.array : null;
    for (let c = 0; c < count; c++) {
      if (inst.isInstancedMesh) {
        inst.getMatrixAt(c, m4);
        m4.premultiply(mesh.matrixWorld);
      } else m4.copy(mesh.matrixWorld);
      const e = m4.elements;
      for (let j = 0; j < tri; j++) {
        const i = idx ? idx[j] : j;
        let x: number;
        let y: number;
        let z: number;
        if (arr) {
          x = arr[i * 3];
          y = arr[i * 3 + 1];
          z = arr[i * 3 + 2];
        } else {
          x = pos.getX(i);
          y = pos.getY(i);
          z = pos.getZ(i);
        }
        out[o++] = e[0] * x + e[4] * y + e[8] * z + e[12];
        out[o++] = e[1] * x + e[5] * y + e[9] * z + e[13];
        out[o++] = e[2] * x + e[6] * y + e[10] * z + e[14];
      }
    }
  }
  return o === out.length ? out : out.subarray(0, o);
}
