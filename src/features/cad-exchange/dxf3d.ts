// AutoCAD 3D DXF export (File > Export > 3D Model, like Chief's 3D DWG/DXF):
// every triangle of the model as a 3DFACE, on one layer per floor and
// layer ("Floor 1 - Walls"), coloured with its material (ACI, white stays
// white). Meshes come in drawing units with Z up.

import * as THREE from 'three';
import { DxfWriter, dxfLayerName, type DxfVersion } from './dxf-writer';
import { MaterialNamer } from './mesh-writers';
import { rgbToHex } from './color';
import type { CadUnit } from './units';

export interface Dxf3dOptions {
  units: CadUnit;
  version?: DxfVersion;
  trueColor?: boolean;
}

export function writeDxf3d(meshes: THREE.Mesh[], opts: Dxf3dOptions): string {
  const w = new DxfWriter({ units: opts.units, version: opts.version, trueColor: opts.trueColor });
  const namer = new MaterialNamer();
  const a = new THREE.Vector3();
  const b = new THREE.Vector3();
  const c = new THREE.Vector3();
  for (const mesh of meshes) {
    const geo = mesh.geometry as THREE.BufferGeometry;
    const pos = geo.getAttribute('position');
    if (!pos) continue;
    const index = geo.getIndex();
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    const total = index ? index.count : pos.count;
    const groups = geo.groups.length && Array.isArray(mesh.material) ? geo.groups : [{ start: 0, count: total, materialIndex: 0 }];
    const layer = dxfLayerName(String(mesh.userData.group || mesh.name || 'Model'));
    for (const g of groups) {
      const mat = mats[g.materialIndex ?? 0] ?? mats[0];
      if (!mat) continue;
      const col = namer.info(mat).color;
      const color = rgbToHex(col[0] * 255, col[1] * 255, col[2] * 255);
      const end = Math.min(total, g.start + g.count);
      for (let i = g.start; i + 2 < end; i += 3) {
        const ia = index ? index.getX(i) : i;
        const ib = index ? index.getX(i + 1) : i + 1;
        const ic = index ? index.getX(i + 2) : i + 2;
        a.fromBufferAttribute(pos, ia);
        b.fromBufferAttribute(pos, ib);
        c.fromBufferAttribute(pos, ic);
        // Skip degenerate triangles.
        if (b.clone().sub(a).cross(c.clone().sub(a)).lengthSq() < 1e-16) continue;
        w.face3d(layer, [a.toArray(), b.toArray(), c.toArray()] as [number, number, number][], color);
      }
    }
  }
  return w.toString();
}
