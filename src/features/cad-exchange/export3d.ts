// 3D model export: collects the built house (app.view3d.root) with world
// transforms baked into the geometry, filters it (visible layers, terrain,
// furniture, roof, floors), converts units/axes per format and writes glTF
// (.glb/.gltf, metres), OBJ + MTL, binary STL (millimetres at a model
// scale, Z up for slicers), COLLADA (.dae for SketchUp, inches with a unit
// tag) or USDZ (AR Quick Look, metres).

import * as THREE from 'three';
import { GLTFExporter } from 'three/examples/jsm/exporters/GLTFExporter.js';
import { STLExporter } from 'three/examples/jsm/exporters/STLExporter.js';
import { USDZExporter } from 'three/examples/jsm/exporters/USDZExporter.js';
import { zipSync, strToU8 } from 'three/examples/jsm/libs/fflate.module.js';
import type { App } from '../../core/app';
import type { MeshMeta } from '../../core/registry';
import { writeCollada, writeObj } from './mesh-writers';

export type Format3D = 'glb' | 'gltf' | 'obj' | 'stl' | 'dae' | 'usdz';

export const FORMATS_3D: { id: Format3D; label: string; ext: string; filter: string }[] = [
  { id: 'glb', label: 'glTF Binary (.glb)', ext: 'glb', filter: 'glTF Binary' },
  { id: 'gltf', label: 'glTF (.gltf, embedded textures)', ext: 'gltf', filter: 'glTF' },
  { id: 'dae', label: 'COLLADA (SketchUp) (.dae)', ext: 'dae', filter: 'COLLADA' },
  { id: 'obj', label: 'Wavefront OBJ + MTL', ext: 'obj', filter: 'Wavefront OBJ' },
  { id: 'stl', label: 'STL for 3D printing (.stl)', ext: 'stl', filter: 'STL' },
  { id: 'usdz', label: 'USDZ for AR Quick Look (.usdz)', ext: 'usdz', filter: 'USDZ' },
];

export type ObjUnit = 'm' | 'cm' | 'mm' | 'in' | 'ft';
export const OBJ_UNITS: { id: ObjUnit; label: string; perInch: number }[] = [
  { id: 'm', label: 'Metres', perInch: 0.0254 },
  { id: 'cm', label: 'Centimetres', perInch: 2.54 },
  { id: 'mm', label: 'Millimetres', perInch: 25.4 },
  { id: 'in', label: 'Inches', perInch: 1 },
  { id: 'ft', label: 'Feet', perInch: 1 / 12 },
];

export interface Export3DOptions {
  format: Format3D;
  terrain: boolean;
  furniture: boolean;
  roof: boolean;
  /** Only what the 3D layers currently show. */
  visibleOnly: boolean;
  /** Only the current floor. */
  currentFloorOnly: boolean;
  /** STL model scale 1:N (1 = full size), written in millimetres. */
  stlScale: number;
  /** OBJ units. */
  objUnits: ObjUnit;
  /** OBJ: a .zip with the .obj and .mtl (else two files). */
  objZip: boolean;
}

export const DEFAULT_EXPORT_3D: Export3DOptions = {
  format: 'glb',
  terrain: true,
  furniture: true,
  roof: true,
  visibleOnly: true,
  currentFloorOnly: false,
  stlScale: 100,
  objUnits: 'm',
  objZip: true,
};

const FURNITURE_LAYERS = new Set(['objects', 'furniture', 'cabinets', 'appliances', 'plumbing', 'electrical', 'lighting', 'hvac', 'fixtures', 'decor', 'fireplaces', 'millwork']);

/** Which category a built mesh belongs to. */
export function meshCategory(meta: Partial<MeshMeta>): 'terrain' | 'furniture' | 'roof' | 'building' {
  const layer = meta.layer ?? '';
  if (/^(terrain|site|ground|plants|landscap|hardscape|paving|driveway|lawn)/.test(layer)) return 'terrain';
  if (/^roof/.test(layer)) return 'roof';
  if (meta.ref?.type === 'object' || FURNITURE_LAYERS.has(layer)) return 'furniture';
  return 'building';
}

function shown(o: THREE.Object3D, stopAt: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p && p !== stopAt; p = p.parent) if (!p.visible) return false;
  return true;
}

function meshName(meta: Partial<MeshMeta>, fallback: string): string {
  const parts = [meta.layer, meta.ref?.type, meta.ref?.id].filter(Boolean);
  return parts.length ? parts.join('-') : fallback;
}

/**
 * The house's meshes with world transforms (and `post`, e.g. units and axis
 * changes) baked into copies of their geometry. With `split`, meshes with
 * several materials become one mesh per material (USDZ needs that).
 */
export function collectMeshes(app: App, opts: Export3DOptions, post: THREE.Matrix4, split = false): THREE.Mesh[] {
  app.view3d.ensureBuilt();
  const root = app.view3d.root;
  root.updateMatrixWorld(true);
  const out: THREE.Mesh[] = [];
  const ceilingsOn = app.isLayerVisible3d('ceilings');
  let n = 0;
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const meta = mesh.userData as Partial<MeshMeta>;
    if (opts.visibleOnly) {
      // The orbit view hides ceilings; they are exported while their layer is on.
      const hiddenCeiling = meta.layer === 'ceilings' && ceilingsOn && !mesh.visible && shown(mesh.parent ?? mesh, root);
      if (!hiddenCeiling && !shown(mesh, root)) return;
    }
    const cat = meshCategory(meta);
    if ((cat === 'terrain' && !opts.terrain) || (cat === 'furniture' && !opts.furniture) || (cat === 'roof' && !opts.roof)) return;
    if (opts.currentFloorOnly && meta.levelId && meta.levelId !== app.levelId) return;
    const src = mesh.geometry as THREE.BufferGeometry;
    if (!src.getAttribute('position')) return;
    let geo = new THREE.BufferGeometry();
    for (const name of ['position', 'normal', 'uv'] as const) {
      const a = src.getAttribute(name);
      if (a) geo.setAttribute(name, (a as THREE.BufferAttribute).clone());
    }
    if (src.index) geo.setIndex(src.index.clone());
    for (const g of src.groups) geo.addGroup(g.start, g.count, g.materialIndex);
    const m = new THREE.Matrix4().multiplyMatrices(post, mesh.matrixWorld);
    geo.applyMatrix4(m);
    if (geo.index) {
      const flat = geo.toNonIndexed();
      geo.dispose();
      geo = flat;
    }
    // Mirrored transforms turn triangles inside out: restore the winding.
    if (m.determinant() < 0) flipWinding(geo);
    if (!geo.getAttribute('normal')) geo.computeVertexNormals();
    const name = meshName(meta, `mesh_${n++}`);
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    if (split && geo.groups.length > 1) {
      const total = geo.getAttribute('position').count;
      for (const g of geo.groups) {
        const mat = mats[g.materialIndex ?? 0] ?? mats[0];
        const start = g.start;
        const count = Math.min(g.count, total - start);
        if (count < 3 || !mat) continue;
        const part = new THREE.BufferGeometry();
        for (const nm of ['position', 'normal', 'uv'] as const) {
          const a = geo.getAttribute(nm) as THREE.BufferAttribute | undefined;
          if (a) part.setAttribute(nm, new THREE.BufferAttribute((a.array as Float32Array).slice(start * a.itemSize, (start + count) * a.itemSize), a.itemSize));
        }
        const pm = new THREE.Mesh(part, mat);
        pm.name = `${name}-${mat.name || 'part'}`;
        out.push(pm);
      }
      geo.dispose();
      return;
    }
    const em = new THREE.Mesh(geo, Array.isArray(mesh.material) ? mats : mats[0]);
    em.name = name;
    out.push(em);
  });
  return out;
}

function flipWinding(geo: THREE.BufferGeometry): void {
  for (const name of ['position', 'normal', 'uv']) {
    const a = geo.getAttribute(name) as THREE.BufferAttribute | undefined;
    if (!a) continue;
    const s = a.itemSize;
    const arr = a.array as Float32Array;
    for (let v = 0; v + 2 < a.count; v += 3) {
      for (let k = 0; k < s; k++) {
        const i1 = (v + 1) * s + k;
        const i2 = (v + 2) * s + k;
        const t = arr[i1];
        arr[i1] = arr[i2];
        arr[i2] = t;
      }
    }
    a.needsUpdate = true;
  }
}

/** Overall size (in output units) of exported meshes. */
export function meshBounds(meshes: THREE.Mesh[]): THREE.Box3 {
  const box = new THREE.Box3();
  for (const m of meshes) {
    m.geometry.computeBoundingBox();
    if (m.geometry.boundingBox) box.union(m.geometry.boundingBox);
  }
  return box;
}

export interface ExportResult {
  /** Files to save: name suffix (extension) and data. */
  files: { ext: string; data: string | ArrayBuffer | Uint8Array; filter: { name: string; extensions: string[] } }[];
  triangles: number;
}

function triangles(meshes: THREE.Mesh[]): number {
  return meshes.reduce((s, m) => s + Math.floor((m.geometry.getAttribute('position')?.count ?? 0) / 3), 0);
}

/** Run an export; `baseName` names files referenced from inside (OBJ's mtllib). */
export async function export3D(app: App, opts: Export3DOptions, baseName: string): Promise<ExportResult> {
  const fmt = opts.format;
  const metres = new THREE.Matrix4().makeScale(0.0254, 0.0254, 0.0254);
  if (fmt === 'glb' || fmt === 'gltf') {
    const meshes = collectMeshes(app, opts, metres);
    if (!meshes.length) throw new Error('Nothing to export: the 3D model is empty with these options.');
    const scene = new THREE.Scene();
    scene.name = baseName;
    const group = new THREE.Group();
    group.name = 'House';
    group.add(...meshes);
    scene.add(group);
    const data = (await new GLTFExporter().parseAsync(scene, { binary: fmt === 'glb', onlyVisible: false, maxTextureSize: 2048 })) as ArrayBuffer | object;
    dispose(meshes);
    return {
      files: [
        fmt === 'glb'
          ? { ext: 'glb', data: data as ArrayBuffer, filter: { name: 'glTF Binary', extensions: ['glb'] } }
          : { ext: 'gltf', data: JSON.stringify(data), filter: { name: 'glTF', extensions: ['gltf'] } },
      ],
      triangles: triangles(meshes),
    };
  }
  if (fmt === 'usdz') {
    const meshes = collectMeshes(app, opts, metres, true).filter((m) => (m.material as THREE.Material & { isMeshStandardMaterial?: boolean }).isMeshStandardMaterial);
    if (!meshes.length) throw new Error('Nothing to export: the 3D model is empty with these options.');
    // USDZ has no double-sided materials: export single-sided copies (sharing textures).
    const fronts = new Map<THREE.Material, THREE.Material>();
    for (const m of meshes) {
      const mat = m.material as THREE.Material;
      if (mat.side !== THREE.DoubleSide) continue;
      let f = fronts.get(mat);
      if (!f) {
        f = mat.clone();
        f.side = THREE.FrontSide;
        fronts.set(mat, f);
      }
      m.material = f;
    }
    const group = new THREE.Group();
    group.add(...meshes);
    const data = await new USDZExporter().parseAsync(group, { quickLookCompatible: true, maxTextureSize: 1024, onlyVisible: false });
    dispose(meshes);
    for (const f of fronts.values()) f.dispose();
    return { files: [{ ext: 'usdz', data: data as unknown as Uint8Array, filter: { name: 'USDZ', extensions: ['usdz'] } }], triangles: triangles(meshes) };
  }
  if (fmt === 'stl') {
    // Millimetres at 1:N, Z up (x, y, z) -> (x, -z, y).
    const s = 25.4 / Math.max(opts.stlScale, 1e-6);
    const m = new THREE.Matrix4().makeRotationX(Math.PI / 2).premultiply(new THREE.Matrix4().makeScale(s, s, s));
    const meshes = collectMeshes(app, opts, m);
    if (!meshes.length) throw new Error('Nothing to export: the 3D model is empty with these options.');
    // Sit the model on the print bed at the origin.
    const b = meshBounds(meshes);
    const shift = new THREE.Matrix4().makeTranslation(-(b.min.x + b.max.x) / 2, -(b.min.y + b.max.y) / 2, -b.min.z);
    for (const mesh of meshes) mesh.geometry.applyMatrix4(shift);
    const group = new THREE.Group();
    group.add(...meshes);
    group.updateMatrixWorld(true);
    const view = new STLExporter().parse(group, { binary: true }) as unknown as DataView;
    dispose(meshes);
    return { files: [{ ext: 'stl', data: view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength) as ArrayBuffer, filter: { name: 'STL', extensions: ['stl'] } }], triangles: triangles(meshes) };
  }
  if (fmt === 'dae') {
    const meshes = collectMeshes(app, opts, new THREE.Matrix4());
    if (!meshes.length) throw new Error('Nothing to export: the 3D model is empty with these options.');
    const text = writeCollada(meshes, { unit: { name: 'inch', meter: 0.0254 }, upAxis: 'Y_UP' });
    dispose(meshes);
    return { files: [{ ext: 'dae', data: text, filter: { name: 'COLLADA', extensions: ['dae'] } }], triangles: triangles(meshes) };
  }
  // OBJ
  const per = OBJ_UNITS.find((u) => u.id === opts.objUnits)?.perInch ?? 0.0254;
  const meshes = collectMeshes(app, opts, new THREE.Matrix4().makeScale(per, per, per));
  if (!meshes.length) throw new Error('Nothing to export: the 3D model is empty with these options.');
  const mtlName = `${baseName}.mtl`;
  const { obj, mtl } = writeObj(meshes, mtlName.replace(/\s+/g, '_'));
  dispose(meshes);
  if (opts.objZip) {
    const zip = zipSync({ [`${baseName.replace(/\s+/g, '_')}.obj`]: strToU8(obj), [mtlName.replace(/\s+/g, '_')]: strToU8(mtl) }, { level: 6 });
    return { files: [{ ext: 'zip', data: zip, filter: { name: 'ZIP archive (OBJ + MTL)', extensions: ['zip'] } }], triangles: triangles(meshes) };
  }
  return {
    files: [
      { ext: 'obj', data: obj, filter: { name: 'Wavefront OBJ', extensions: ['obj'] } },
      { ext: 'mtl', data: mtl, filter: { name: 'Material library', extensions: ['mtl'] } },
    ],
    triangles: triangles(meshes),
  };
}

function dispose(meshes: THREE.Mesh[]): void {
  for (const m of meshes) m.geometry.dispose();
}
