// 3D model export (File > Export > 3D Model): the built house, filtered by
// the Include options (scene-export.ts), written compactly (indexed meshes,
// repeated objects shared, the rest merged per floor, layer and material) as
// glTF (.glb/.gltf, metres), OBJ + MTL (with textures in the .zip), binary
// STL (millimetres at a model scale, Z up for slicers), COLLADA (.dae for
// SketchUp, inches; with textures in a .zip), USDZ (AR Quick Look, metres),
// 3D DXF (3DFACE entities, the drawing units of your choice) or 3DS.

import * as THREE from 'three';
import { GLTFExporter } from 'three/examples/jsm/exporters/GLTFExporter.js';
import { STLExporter } from 'three/examples/jsm/exporters/STLExporter.js';
import { USDZExporter } from 'three/examples/jsm/exporters/USDZExporter.js';
import { zipSync, strToU8 } from 'three/examples/jsm/libs/fflate.module.js';
import type { App } from '../../core/app';
import { layers as layerRegistry } from '../../core/registry';
import { writeCollada, writeObj } from './mesh-writers';
import { bakedMeshes, buildExportNodes, disposeScene, gatherMeshes, nodeMeshes, sourceBounds, type ExportScene, type SceneFilter, type SourceMesh } from './scene-export';
import { write3ds } from './three-ds';
import { prepareGltfTextures, textureFiles } from './textures';
import { writeDxf3d } from './dxf3d';
import type { CadUnit } from './units';

export { meshCategory } from './scene-export';

export type Format3D = 'glb' | 'gltf' | 'obj' | 'stl' | 'dae' | 'usdz' | 'dxf' | '3ds';

export const FORMATS_3D: { id: Format3D; label: string; ext: string; filter: string }[] = [
  { id: 'glb', label: 'glTF Binary (.glb)', ext: 'glb', filter: 'glTF Binary' },
  { id: 'gltf', label: 'glTF (.gltf, embedded textures)', ext: 'gltf', filter: 'glTF' },
  { id: 'dae', label: 'COLLADA (SketchUp) (.dae)', ext: 'dae', filter: 'COLLADA' },
  { id: 'obj', label: 'Wavefront OBJ + MTL', ext: 'obj', filter: 'Wavefront OBJ' },
  { id: '3ds', label: '3D Studio (.3ds)', ext: '3ds', filter: '3D Studio' },
  { id: 'dxf', label: 'AutoCAD 3D DXF (.dxf)', ext: 'dxf', filter: 'AutoCAD DXF' },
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

export interface Export3DOptions extends SceneFilter {
  format: Format3D;
  /** STL model scale 1:N (1 = full size), written in millimetres. */
  stlScale: number;
  /** OBJ (and 3D DXF, 3DS) units. */
  objUnits: ObjUnit;
  /** OBJ and COLLADA: a .zip with the model, its material library and textures (else the model file(s) alone, colours only). */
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

export interface ExportResult {
  /** Files to save: name suffix (extension) and data. */
  files: { ext: string; data: string | ArrayBuffer | Uint8Array; filter: { name: string; extensions: string[] } }[];
  triangles: number;
}

const EMPTY = 'Nothing to export: the 3D model is empty with these options.';

/** Size (plan inches: x across, y up, z deep) of what the options export; null when nothing. */
export function exportSize(app: App, opts: SceneFilter): THREE.Vector3 | null {
  const box = sourceBounds(gatherMeshes(app, opts));
  return box.isEmpty() ? null : box.getSize(new THREE.Vector3());
}

function names(app: App): { levelName: (id: string) => string | undefined; layerName: (id: string) => string | undefined } {
  return {
    levelName: (id) => app.store.level(id)?.name,
    layerName: (id) => layerRegistry.get(id)?.name,
  };
}

function sceneFor(app: App, list: SourceMesh[], post: THREE.Matrix4, extra: { instance?: boolean; singleMaterial?: boolean } = {}): ExportScene {
  if (!list.length) throw new Error(EMPTY);
  const scene = buildExportNodes(list, { post, ...names(app), ...extra });
  if (!scene.nodes.length) throw new Error(EMPTY);
  return scene;
}

function materialsOf(meshes: THREE.Mesh[]): Set<THREE.Material> {
  const s = new Set<THREE.Material>();
  for (const m of meshes) for (const x of Array.isArray(m.material) ? m.material : [m.material]) if (x) s.add(x);
  return s;
}

const fileSafe = (s: string): string => s.replace(/[\\/:*?"<>|\s]+/g, '_');

/** Run an export; `baseName` names files referenced from inside (OBJ's mtllib, archive entries). */
export async function export3D(app: App, opts: Export3DOptions, baseName: string): Promise<ExportResult> {
  const fmt = opts.format;
  const list = gatherMeshes(app, opts);
  const metres = new THREE.Matrix4().makeScale(0.0254, 0.0254, 0.0254);

  if (fmt === 'glb' || fmt === 'gltf') {
    const scene = sceneFor(app, list, metres);
    try {
      const meshes = nodeMeshes(scene);
      const root = new THREE.Scene();
      root.name = baseName;
      const group = new THREE.Group();
      group.name = 'House';
      group.add(...meshes);
      root.add(group);
      const restore = prepareGltfTextures(materialsOf(meshes));
      let data: ArrayBuffer | object;
      try {
        data = (await new GLTFExporter().parseAsync(root, { binary: fmt === 'glb', onlyVisible: false, maxTextureSize: 1024 })) as ArrayBuffer | object;
      } finally {
        restore();
      }
      return {
        files: [
          fmt === 'glb'
            ? { ext: 'glb', data: data as ArrayBuffer, filter: { name: 'glTF Binary', extensions: ['glb'] } }
            : { ext: 'gltf', data: JSON.stringify(data), filter: { name: 'glTF', extensions: ['gltf'] } },
        ],
        triangles: scene.triangles,
      };
    } finally {
      disposeScene(scene);
    }
  }

  if (fmt === 'usdz') {
    const usable = list.filter((s) => (Array.isArray(s.mesh.material) ? s.mesh.material : [s.mesh.material]).every((m) => (m as THREE.MeshStandardMaterial)?.isMeshStandardMaterial));
    const scene = sceneFor(app, usable, metres, { singleMaterial: true });
    // USDZ has no double-sided materials: export single-sided copies (sharing textures).
    const fronts = new Map<THREE.Material, THREE.Material>();
    try {
      const meshes = nodeMeshes(scene);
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
      group.updateMatrixWorld(true);
      const data = await new USDZExporter().parseAsync(group, { quickLookCompatible: true, maxTextureSize: 1024, onlyVisible: false });
      return { files: [{ ext: 'usdz', data: data as unknown as Uint8Array, filter: { name: 'USDZ', extensions: ['usdz'] } }], triangles: scene.triangles };
    } finally {
      for (const f of fronts.values()) f.dispose();
      disposeScene(scene);
    }
  }

  if (fmt === 'stl') {
    // Millimetres at 1:N, Z up (x, y, z) -> (x, -z, y).
    const s = 25.4 / Math.max(opts.stlScale, 1e-6);
    const m = new THREE.Matrix4().makeRotationX(Math.PI / 2).premultiply(new THREE.Matrix4().makeScale(s, s, s));
    const scene = sceneFor(app, list, m, { instance: false });
    try {
      const meshes = bakedMeshes(scene);
      // Sit the model on the print bed at the origin.
      const b = new THREE.Box3();
      for (const mesh of meshes) {
        mesh.geometry.computeBoundingBox();
        if (mesh.geometry.boundingBox) b.union(mesh.geometry.boundingBox);
      }
      const group = new THREE.Group();
      group.add(...meshes);
      group.position.set(-(b.min.x + b.max.x) / 2, -(b.min.y + b.max.y) / 2, -b.min.z);
      group.updateMatrixWorld(true);
      const view = new STLExporter().parse(group, { binary: true }) as unknown as DataView;
      return { files: [{ ext: 'stl', data: view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength) as ArrayBuffer, filter: { name: 'STL', extensions: ['stl'] } }], triangles: scene.triangles };
    } finally {
      disposeScene(scene);
    }
  }

  if (fmt === 'dae') {
    const scene = sceneFor(app, list, new THREE.Matrix4());
    try {
      const meshes = nodeMeshes(scene);
      const tex = opts.objZip ? await textureFiles(materialsOf(meshes)) : null;
      const text = writeCollada(meshes, { unit: { name: 'inch', meter: 0.0254 }, upAxis: 'Y_UP', textures: tex?.byMaterial });
      if (tex && Object.keys(tex.files).length) {
        const zip = zipSync({ [`${fileSafe(baseName)}.dae`]: strToU8(text), ...tex.files }, { level: 6 });
        return { files: [{ ext: 'zip', data: zip, filter: { name: 'ZIP archive (COLLADA + textures)', extensions: ['zip'] } }], triangles: scene.triangles };
      }
      return { files: [{ ext: 'dae', data: text, filter: { name: 'COLLADA', extensions: ['dae'] } }], triangles: scene.triangles };
    } finally {
      disposeScene(scene);
    }
  }

  const per = OBJ_UNITS.find((u) => u.id === opts.objUnits)?.perInch ?? 0.0254;
  const scale = new THREE.Matrix4().makeScale(per, per, per);

  if (fmt === 'dxf' || fmt === '3ds') {
    // AutoCAD and 3D Studio are Z up: (x, y, z) -> (x, -z, y), plan y down becomes -Y.
    const zUp = new THREE.Matrix4().makeRotationX(Math.PI / 2).premultiply(scale);
    const scene = sceneFor(app, list, zUp, { instance: false });
    try {
      const meshes = bakedMeshes(scene);
      if (fmt === 'dxf') {
        const text = writeDxf3d(meshes, { units: opts.objUnits as CadUnit });
        return { files: [{ ext: 'dxf', data: text, filter: { name: 'AutoCAD DXF', extensions: ['dxf'] } }], triangles: scene.triangles };
      }
      const bytes = write3ds(meshes, { name: baseName });
      return { files: [{ ext: '3ds', data: bytes, filter: { name: '3D Studio', extensions: ['3ds'] } }], triangles: scene.triangles };
    } finally {
      disposeScene(scene);
    }
  }

  // OBJ
  const scene = sceneFor(app, list, scale, { instance: false });
  try {
    const meshes = bakedMeshes(scene);
    const base = fileSafe(baseName);
    const mtlName = `${base}.mtl`;
    const tex = opts.objZip ? await textureFiles(materialsOf(meshes)) : null;
    const { obj, mtl } = writeObj(meshes, mtlName, tex?.byMaterial);
    if (opts.objZip) {
      const zip = zipSync({ [`${base}.obj`]: strToU8(obj), [mtlName]: strToU8(mtl), ...(tex?.files ?? {}) }, { level: 6 });
      return { files: [{ ext: 'zip', data: zip, filter: { name: 'ZIP archive (OBJ + MTL + textures)', extensions: ['zip'] } }], triangles: scene.triangles };
    }
    return {
      files: [
        { ext: 'obj', data: obj, filter: { name: 'Wavefront OBJ', extensions: ['obj'] } },
        { ext: 'mtl', data: mtl, filter: { name: 'Material library', extensions: ['mtl'] } },
      ],
      triangles: scene.triangles,
    };
  } finally {
    disposeScene(scene);
  }
}
