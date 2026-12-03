// The 3D model as an export scene: which built meshes are exported (the
// Include options), and how they are written compactly.
//
// The 3D view builds one mesh per surface or object part, mostly without an
// index and with its own copy of identical geometry (a dozen chairs, 160
// outlets). Written as is, a small house is tens of megabytes. Here:
//
// - every mesh is welded into an indexed mesh (identical vertices shared),
//   without texture coordinates unless one of its materials has a texture,
//   with unit-length normals;
// - meshes whose geometry and materials repeat are written once and placed
//   by several nodes (glTF, COLLADA and USDZ share them; OBJ and STL bake
//   each copy);
// - the remaining meshes are merged per floor, layer and material;
// - materials with identical settings become one.
//
// Lengths stay in plan inches until the format's `post` matrix (metres,
// millimetres, axes) is applied: baked into merged geometry, or part of each
// node's matrix.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { MeshMeta } from '../../core/registry';

/** What the Include options of the 3D export dialog select. */
export interface SceneFilter {
  terrain: boolean;
  furniture: boolean;
  roof: boolean;
  /** Only what the 3D layers currently show. */
  visibleOnly: boolean;
  /** Only the current floor. */
  currentFloorOnly: boolean;
}

const FURNITURE_LAYERS = new Set(['objects', 'furniture', 'cabinets', 'appliances', 'plumbing', 'electrical', 'lighting', 'hvac', 'fixtures', 'decor', 'fireplaces', 'millwork']);

/** Which category a built mesh belongs to. */
export function meshCategory(meta: Partial<MeshMeta>): 'terrain' | 'furniture' | 'roof' | 'building' {
  const layer = meta.layer ?? '';
  if (/^(terrain|site|ground|plants|landscap|hardscape|paving|driveway|lawn|fence)/.test(layer)) return 'terrain';
  if (/^roof/.test(layer)) return 'roof';
  if (meta.ref?.type === 'object' || FURNITURE_LAYERS.has(layer)) return 'furniture';
  return 'building';
}

function shown(o: THREE.Object3D, stopAt: THREE.Object3D): boolean {
  for (let p: THREE.Object3D | null = o; p && p !== stopAt; p = p.parent) if (!p.visible) return false;
  return true;
}

/** A built mesh selected for export, with its world matrix (plan inches). */
export interface SourceMesh {
  mesh: THREE.Mesh;
  meta: Partial<MeshMeta>;
  matrix: THREE.Matrix4;
}

/** The built meshes the options include (the model is built first if needed). */
export function gatherMeshes(app: App, opts: SceneFilter): SourceMesh[] {
  app.view3d.ensureBuilt();
  const root = app.view3d.root;
  root.updateMatrixWorld(true);
  const out: SourceMesh[] = [];
  const ceilingsOn = app.isLayerVisible3d('ceilings');
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    if (mesh.userData.countertopMask) return;
    const mat = mesh.material;
    if (Array.isArray(mat) ? mat.length > 0 && mat.every((m) => m.colorWrite === false) : mat?.colorWrite === false) return;
    const meta = mesh.userData as Partial<MeshMeta>;
    if (opts.visibleOnly) {
      // The orbit view hides ceilings; they are exported while their layer is on.
      const hiddenCeiling = meta.layer === 'ceilings' && ceilingsOn && !mesh.visible && shown(mesh.parent ?? mesh, root);
      if (!hiddenCeiling && !shown(mesh, root)) return;
    }
    const cat = meshCategory(meta);
    if ((cat === 'terrain' && !opts.terrain) || (cat === 'furniture' && !opts.furniture) || (cat === 'roof' && !opts.roof)) return;
    if (opts.currentFloorOnly && meta.levelId && meta.levelId !== app.levelId) return;
    const pos = (mesh.geometry as THREE.BufferGeometry | undefined)?.getAttribute('position');
    if (!pos || pos.count < 3) return;
    const inst = mesh as THREE.InstancedMesh;
    if (inst.isInstancedMesh) {
      const m = new THREE.Matrix4();
      for (let i = 0; i < inst.count; i++) {
        inst.getMatrixAt(i, m);
        out.push({ mesh, meta, matrix: new THREE.Matrix4().multiplyMatrices(mesh.matrixWorld, m) });
      }
      return;
    }
    out.push({ mesh, meta, matrix: mesh.matrixWorld.clone() });
  });
  return out;
}

/** Exact bounds (plan inches, world axes) of the gathered meshes. */
export function sourceBounds(list: SourceMesh[]): THREE.Box3 {
  const box = new THREE.Box3();
  const v = new THREE.Vector3();
  for (const s of list) {
    const pos = s.mesh.geometry.getAttribute('position');
    const e = s.matrix.elements;
    for (let i = 0; i < pos.count; i++) {
      v.set(pos.getX(i), pos.getY(i), pos.getZ(i));
      const x = v.x;
      const y = v.y;
      const z = v.z;
      const w = 1 / (e[3] * x + e[7] * y + e[11] * z + e[15] || 1);
      box.expandByPoint(
        v.set((e[0] * x + e[4] * y + e[8] * z + e[12]) * w, (e[1] * x + e[5] * y + e[9] * z + e[13]) * w, (e[2] * x + e[6] * y + e[10] * z + e[14]) * w),
      );
    }
  }
  return box;
}

// ---------------------------------------------------------------------------
// Materials

const TEXTURE_SLOTS = ['map', 'normalMap', 'roughnessMap', 'metalnessMap', 'aoMap', 'emissiveMap', 'alphaMap', 'bumpMap', 'specularMap', 'lightMap', 'displacementMap'] as const;

type AnyMaterial = THREE.Material & Partial<Record<(typeof TEXTURE_SLOTS)[number], THREE.Texture | null>>;

/** Textures a material uses, by slot. */
export function texturesOf(m: THREE.Material): { slot: string; texture: THREE.Texture }[] {
  const out: { slot: string; texture: THREE.Texture }[] = [];
  for (const slot of TEXTURE_SLOTS) {
    const t = (m as AnyMaterial)[slot];
    if (t && (t as THREE.Texture).isTexture) out.push({ slot, texture: t });
  }
  return out;
}

export function isTextured(m: THREE.Material): boolean {
  return texturesOf(m).length > 0;
}

/** A string that is equal for materials that render the same. */
function materialSignature(m: THREE.Material): string {
  const r = m as THREE.MeshStandardMaterial & THREE.MeshPhysicalMaterial & { shininess?: number; specular?: THREE.Color };
  const col = (c: THREE.Color | undefined): string => (c && c.isColor ? c.getHexString() : '');
  const tex = texturesOf(m)
    .map((t) => `${t.slot}=${t.texture.uuid}`)
    .join(',');
  return [
    m.type,
    m.name,
    col(r.color),
    col(r.emissive),
    r.emissiveIntensity ?? '',
    r.roughness ?? '',
    r.metalness ?? '',
    r.shininess ?? '',
    col(r.specular),
    r.transmission ?? '',
    m.transparent ? 1 : 0,
    m.opacity,
    m.alphaTest,
    m.side,
    m.vertexColors ? 1 : 0,
    r.flatShading ? 1 : 0,
    r.wireframe ? 1 : 0,
    tex,
  ].join('|');
}

/** Maps materials with identical settings onto one of them. */
export class MaterialPool {
  private bySig = new Map<string, THREE.Material>();
  private byMat = new Map<THREE.Material, THREE.Material>();
  get(m: THREE.Material): THREE.Material {
    let c = this.byMat.get(m);
    if (c) return c;
    const sig = materialSignature(m);
    c = this.bySig.get(sig);
    if (!c) this.bySig.set(sig, (c = m));
    this.byMat.set(m, c);
    return c;
  }
}

// ---------------------------------------------------------------------------
// Geometry

/** A Float32 copy of an attribute (works for interleaved and normalized ones too). */
function float32(a: THREE.BufferAttribute | THREE.InterleavedBufferAttribute, itemSize = a.itemSize): THREE.BufferAttribute {
  const out = new Float32Array(a.count * itemSize);
  const n = Math.min(itemSize, a.itemSize);
  for (let i = 0; i < a.count; i++) {
    out[i * itemSize] = a.getX(i);
    if (n > 1) out[i * itemSize + 1] = a.getY(i);
    if (n > 2) out[i * itemSize + 2] = a.getZ(i);
    if (n > 3) out[i * itemSize + 3] = a.getW(i);
  }
  return new THREE.BufferAttribute(out, itemSize);
}

/** Make normals unit length (zero ones point up). */
export function normalizeNormals(geo: THREE.BufferGeometry): void {
  const n = geo.getAttribute('normal') as THREE.BufferAttribute | undefined;
  if (!n) return;
  const a = n.array as Float32Array;
  for (let i = 0; i < a.length; i += 3) {
    const l = Math.hypot(a[i], a[i + 1], a[i + 2]);
    if (l > 1e-12 && Number.isFinite(l)) {
      if (Math.abs(l - 1) > 1e-6) {
        a[i] /= l;
        a[i + 1] /= l;
        a[i + 2] /= l;
      }
    } else {
      a[i] = 0;
      a[i + 1] = 1;
      a[i + 2] = 0;
    }
  }
  n.needsUpdate = true;
}

const ATTRS = ['position', 'normal', 'uv'] as const;

/**
 * An indexed copy of `geo` in which identical vertices (same position,
 * normal and uv) are shared. Groups keep their index ranges.
 */
export function weld(geo: THREE.BufferGeometry): THREE.BufferGeometry {
  const names = ATTRS.filter((n) => geo.getAttribute(n));
  const arrays = names.map((n) => (geo.getAttribute(n) as THREE.BufferAttribute).array as Float32Array);
  const sizes = names.map((n) => geo.getAttribute(n).itemSize);
  const pos = geo.getAttribute('position');
  const index = geo.getIndex();
  const count = index ? index.count : pos.count;
  const out = arrays.map((_, k) => new Float32Array(pos.count * sizes[k]));
  const remap = new Int32Array(pos.count).fill(-1);
  const buckets = new Map<number, number[]>();
  const bits = new Uint32Array(1);
  const fbits = new Float32Array(bits.buffer);
  let next = 0;
  const same = (v: number, w: number): boolean => {
    for (let k = 0; k < arrays.length; k++) {
      const s = sizes[k];
      const a = arrays[k];
      const b = out[k];
      for (let j = 0; j < s; j++) if (a[v * s + j] !== b[w * s + j]) return false;
    }
    return true;
  };
  const newIndex = new Uint32Array(count);
  for (let i = 0; i < count; i++) {
    const v = index ? index.getX(i) : i;
    let id = remap[v];
    if (id < 0) {
      let h = 2166136261;
      for (let k = 0; k < arrays.length; k++) {
        const s = sizes[k];
        const a = arrays[k];
        for (let j = 0; j < s; j++) {
          // -0 and 0 are the same vertex.
          fbits[0] = a[v * s + j] + 0;
          h = Math.imul(h ^ bits[0], 16777619);
        }
      }
      let list = buckets.get(h);
      if (list) {
        for (const w of list)
          if (same(v, w)) {
            id = w;
            break;
          }
      } else buckets.set(h, (list = []));
      if (id < 0) {
        id = next++;
        list.push(id);
        for (let k = 0; k < arrays.length; k++) {
          const s = sizes[k];
          out[k].set(arrays[k].subarray(v * s, v * s + s), id * s);
        }
      }
      remap[v] = id;
    }
    newIndex[i] = id;
  }
  const res = new THREE.BufferGeometry();
  names.forEach((n, k) => res.setAttribute(n, new THREE.BufferAttribute(out[k].slice(0, next * sizes[k]), sizes[k])));
  res.setIndex(new THREE.BufferAttribute(next > 65535 ? newIndex : Uint16Array.from(newIndex), 1));
  for (const g of geo.groups) res.addGroup(g.start, g.count, g.materialIndex);
  return res;
}

/**
 * A clean, welded copy of a built mesh's geometry in its own coordinates:
 * position, unit normals, and uv only when `uv` is set.
 */
export function cleanGeometry(src: THREE.BufferGeometry, uv: boolean): THREE.BufferGeometry | null {
  const pos = src.getAttribute('position');
  if (!pos || pos.count < 3) return null;
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', float32(pos, 3));
  const n = src.getAttribute('normal');
  if (n) g.setAttribute('normal', float32(n, 3));
  if (uv) {
    const t = src.getAttribute('uv');
    g.setAttribute('uv', t ? float32(t, 2) : new THREE.BufferAttribute(new Float32Array(pos.count * 2), 2));
  }
  if (src.index) g.setIndex(src.index.clone());
  for (const gr of src.groups) g.addGroup(gr.start, gr.count, gr.materialIndex);
  if (!n) g.computeVertexNormals();
  normalizeNormals(g);
  const w = weld(g);
  g.dispose();
  return w;
}

/** The triangles of one index range as a compact geometry (only the vertices they use). */
export function subGeometry(geo: THREE.BufferGeometry, start: number, count: number): THREE.BufferGeometry {
  const index = geo.getIndex();
  const total = index ? index.count : geo.getAttribute('position').count;
  const end = Math.min(total, start + count);
  const names = ATTRS.filter((n) => geo.getAttribute(n));
  const map = new Map<number, number>();
  const idx: number[] = [];
  for (let i = start; i < end; i++) {
    const v = index ? index.getX(i) : i;
    let id = map.get(v);
    if (id === undefined) map.set(v, (id = map.size));
    idx.push(id);
  }
  const res = new THREE.BufferGeometry();
  for (const nm of names) {
    const a = geo.getAttribute(nm) as THREE.BufferAttribute;
    const s = a.itemSize;
    const src = a.array as Float32Array;
    const arr = new Float32Array(map.size * s);
    for (const [v, id] of map) arr.set(src.subarray(v * s, v * s + s), id * s);
    res.setAttribute(nm, new THREE.BufferAttribute(arr, s));
  }
  res.setIndex(new THREE.BufferAttribute(map.size > 65535 ? Uint32Array.from(idx) : Uint16Array.from(idx), 1));
  return res;
}

/** Reverse the winding of every triangle (for mirrored transforms). */
export function flipWinding(geo: THREE.BufferGeometry): void {
  const index = geo.getIndex();
  if (index) {
    const a = index.array;
    for (let i = 0; i + 2 < a.length; i += 3) {
      const t = a[i + 1];
      a[i + 1] = a[i + 2];
      a[i + 2] = t;
    }
    index.needsUpdate = true;
    return;
  }
  for (const name of ATTRS) {
    const at = geo.getAttribute(name) as THREE.BufferAttribute | undefined;
    if (!at) continue;
    const s = at.itemSize;
    const arr = at.array as Float32Array;
    for (let v = 0; v + 2 < at.count; v += 3) {
      for (let k = 0; k < s; k++) {
        const i1 = (v + 1) * s + k;
        const i2 = (v + 2) * s + k;
        const t = arr[i1];
        arr[i1] = arr[i2];
        arr[i2] = t;
      }
    }
    at.needsUpdate = true;
  }
}

/** A copy of `geo` with `m` applied (normals stay unit length, mirrored transforms keep the winding). */
export function bakeGeometry(geo: THREE.BufferGeometry, m: THREE.Matrix4): THREE.BufferGeometry {
  const g = geo.clone();
  g.applyMatrix4(m);
  if (m.determinant() < 0) flipWinding(g);
  normalizeNormals(g);
  return g;
}

/** Concatenate indexed geometries with the same attributes into one. */
export function concatGeometries(list: THREE.BufferGeometry[]): THREE.BufferGeometry {
  if (list.length === 1) return list[0];
  const names = ATTRS.filter((n) => list.every((g) => g.getAttribute(n)));
  let verts = 0;
  let idx = 0;
  for (const g of list) {
    verts += g.getAttribute('position').count;
    idx += g.getIndex()?.count ?? g.getAttribute('position').count;
  }
  const res = new THREE.BufferGeometry();
  for (const nm of names) {
    const s = list[0].getAttribute(nm).itemSize;
    const arr = new Float32Array(verts * s);
    let o = 0;
    for (const g of list) {
      const a = g.getAttribute(nm) as THREE.BufferAttribute;
      arr.set(a.array as Float32Array, o);
      o += a.count * s;
    }
    res.setAttribute(nm, new THREE.BufferAttribute(arr, s));
  }
  const index = verts > 65535 ? new Uint32Array(idx) : new Uint16Array(idx);
  let o = 0;
  let base = 0;
  for (const g of list) {
    const gi = g.getIndex();
    const n = g.getAttribute('position').count;
    if (gi) for (let i = 0; i < gi.count; i++) index[o++] = gi.getX(i) + base;
    else for (let i = 0; i < n; i++) index[o++] = i + base;
    base += n;
  }
  res.setIndex(new THREE.BufferAttribute(index, 1));
  return res;
}

function fnv(h: number, arr: ArrayLike<number> & { buffer?: ArrayBufferLike; byteOffset?: number; byteLength?: number }): number {
  const u = arr instanceof Float32Array || arr instanceof Uint32Array ? new Uint32Array(arr.buffer, arr.byteOffset, arr.length) : null;
  if (u) {
    for (let i = 0; i < u.length; i++) h = Math.imul(h ^ u[i], 16777619);
  } else for (let i = 0; i < arr.length; i++) h = Math.imul(h ^ arr[i], 16777619);
  return h >>> 0;
}

/**
 * Hash of a clean geometry's shape (positions, normals, index, groups).
 * Texture coordinates are left out: the 3D view gives every copy of an
 * object world-space UVs, so rotated copies differ only there; shared, they
 * keep the first copy's mapping (same scale, the pattern turns with the
 * object).
 */
function geometryKey(g: THREE.BufferGeometry): string {
  let h1 = 2166136261;
  let h2 = 0x811c9dc5 ^ 0x5bd1e995;
  const parts: string[] = [];
  for (const nm of ATTRS) {
    const a = g.getAttribute(nm) as THREE.BufferAttribute | undefined;
    if (!a) continue;
    parts.push(`${nm}${a.count}`);
    if (nm === 'uv') continue;
    h1 = fnv(h1, a.array as Float32Array);
    h2 = fnv(h2 ^ a.count, a.array as Float32Array);
  }
  const index = g.getIndex();
  if (index) {
    h1 = fnv(h1, index.array);
    parts.push(`i${index.count}`);
  }
  parts.push(g.groups.map((x) => `${x.start}:${x.count}:${x.materialIndex ?? 0}`).join(','));
  return `${h1.toString(36)}.${h2.toString(36)}.${parts.join('.')}`;
}

/** Same shape (see geometryKey: texture coordinates may differ). */
function sameData(a: THREE.BufferGeometry, b: THREE.BufferGeometry): boolean {
  for (const nm of ATTRS) {
    const x = a.getAttribute(nm) as THREE.BufferAttribute | undefined;
    const y = b.getAttribute(nm) as THREE.BufferAttribute | undefined;
    if (!x !== !y) return false;
    if (!x || !y) continue;
    if (x.array.length !== y.array.length) return false;
    if (nm === 'uv') continue;
    for (let i = 0; i < x.array.length; i++) if (x.array[i] !== y.array[i]) return false;
  }
  const i1 = a.getIndex();
  const i2 = b.getIndex();
  if (!i1 !== !i2) return false;
  if (i1 && i2) {
    if (i1.count !== i2.count) return false;
    for (let i = 0; i < i1.count; i++) if (i1.array[i] !== i2.array[i]) return false;
  }
  return true;
}

// ---------------------------------------------------------------------------
// Export nodes

/** One node of the exported model: geometry (maybe shared with other nodes) placed by `matrix`. */
export interface ExportNode {
  name: string;
  /** Floor and layer ("Floor 1 - Walls"), e.g. for CAD layers. */
  group: string;
  geometry: THREE.BufferGeometry;
  /** One material, or one per geometry group. */
  material: THREE.Material | THREE.Material[];
  /** Placement in output units; identity for merged (baked) geometry. */
  matrix: THREE.Matrix4;
}

export interface BuildNodesOptions {
  /** Output units and axes (applied after the world matrix). */
  post: THREE.Matrix4;
  /** Share the geometry of repeated objects between nodes. Default true. */
  instance?: boolean;
  /** One material per node (USDZ). Default false. */
  singleMaterial?: boolean;
  /** Floor and layer names for node names. */
  levelName?: (id: string) => string | undefined;
  layerName?: (id: string) => string | undefined;
}

export interface ExportScene {
  nodes: ExportNode[];
  /** Every geometry created (dispose with disposeScene). */
  geometries: Set<THREE.BufferGeometry>;
  triangles: number;
}

function meshName(meta: Partial<MeshMeta>, fallback: string): string {
  const parts = [meta.layer, meta.ref?.type, meta.ref?.id].filter(Boolean);
  return parts.length ? parts.join('-') : fallback;
}

const safe = (s: string): string => s.replace(/[^\w .()&'+-]+/g, '_').trim();

/** Decompose a matrix into TRS when that is exact (no shear). */
function trsExact(m: THREE.Matrix4): boolean {
  const p = new THREE.Vector3();
  const q = new THREE.Quaternion();
  const s = new THREE.Vector3();
  m.decompose(p, q, s);
  const back = new THREE.Matrix4().compose(p, q, s);
  const scale = Math.max(1e-9, Math.abs(s.x), Math.abs(s.y), Math.abs(s.z));
  for (let i = 0; i < 16; i++) {
    const tol = i % 4 === 3 || i >= 12 ? 1e-6 * Math.max(1, Math.abs(m.elements[i])) : 1e-6 * scale;
    if (Math.abs(back.elements[i] - m.elements[i]) > tol) return false;
  }
  return true;
}

/**
 * The export nodes of gathered meshes: repeated meshes as shared geometry
 * placed by several nodes, everything else merged per floor, layer and
 * material (baked into output units).
 */
export function buildExportNodes(list: SourceMesh[], o: BuildNodesOptions): ExportScene {
  const instance = o.instance ?? true;
  const pool = new MaterialPool();
  const geometries = new Set<THREE.BufferGeometry>();

  interface Prepared {
    src: SourceMesh;
    geo: THREE.BufferGeometry;
    mats: THREE.Material[];
    key: string;
  }
  // 1. Clean every mesh and find the ones that repeat.
  const prepared: Prepared[] = [];
  const canon = new Map<string, THREE.BufferGeometry[]>();
  for (const s of list) {
    const raw = Array.isArray(s.mesh.material) ? s.mesh.material : [s.mesh.material];
    const mats = raw.map((m) => (m ? pool.get(m) : m));
    const multi = Array.isArray(s.mesh.material) && s.mesh.geometry.groups.length > 0;
    const usedMats = multi ? mats : [mats[0]];
    if (!usedMats[0]) continue;
    const geo0 = cleanGeometry(s.mesh.geometry, usedMats.some((m) => m && isTextured(m)));
    if (!geo0) continue;
    if (!multi) geo0.clearGroups();
    let key = `${geometryKey(geo0)}#${usedMats.map((m) => m?.uuid ?? '-').join(',')}`;
    // Share one geometry object among identical meshes.
    const same = canon.get(key);
    let geo = geo0;
    const hit = same?.find((g) => sameData(g, geo0));
    if (hit) {
      geo = hit;
      geo0.dispose();
    } else if (same) {
      key += `~${same.length}`;
      same.push(geo0);
    } else canon.set(key, [geo0]);
    prepared.push({ src: s, geo, mats: usedMats as THREE.Material[], key });
  }
  const uses = new Map<THREE.BufferGeometry, number>();
  for (const p of prepared) uses.set(p.geo, (uses.get(p.geo) ?? 0) + 1);

  const nodes: ExportNode[] = [];
  const buckets = new Map<string, { name: string; group: string; material: THREE.Material; parts: THREE.BufferGeometry[] }>();
  const groupName = (meta: Partial<MeshMeta>): string => {
    const lv = (meta.levelId && o.levelName?.(meta.levelId)) || '';
    const ly = (meta.layer && o.layerName?.(meta.layer)) || meta.layer || 'Model';
    return safe([lv, ly].filter(Boolean).join(' - '));
  };
  const subCache = new Map<string, THREE.BufferGeometry>();
  const sub = (p: Prepared, gi: number): THREE.BufferGeometry => {
    const k = `${p.geo.uuid}/${gi}`;
    let g = subCache.get(k);
    if (!g) {
      const gr = p.geo.groups[gi];
      g = subGeometry(p.geo, gr.start, gr.count);
      subCache.set(k, g);
    }
    return g;
  };
  const named = new Map<string, number>();
  const uniqueName = (n: string): string => {
    const c = named.get(n) ?? 0;
    named.set(n, c + 1);
    return c ? `${n} ${c + 1}` : n;
  };

  prepared.forEach((p, i) => {
    const m = new THREE.Matrix4().multiplyMatrices(o.post, p.src.matrix);
    const repeated = instance && (uses.get(p.geo) ?? 0) > 1 && trsExact(m);
    const groups = p.geo.groups.length ? p.geo.groups.map((g, gi) => ({ gi, mat: p.mats[g.materialIndex ?? 0] ?? p.mats[0] })) : [{ gi: -1, mat: p.mats[0] }];
    const base = meshName(p.src.meta, `mesh_${i}`);
    const group = groupName(p.src.meta);
    if (repeated) {
      if (o.singleMaterial && groups.length > 1) {
        for (const { gi, mat } of groups) {
          const g = sub(p, gi);
          geometries.add(g);
          nodes.push({ name: uniqueName(`${base}-${mat.name || 'part'}`), group, geometry: g, material: mat, matrix: m });
        }
      } else {
        geometries.add(p.geo);
        nodes.push({ name: uniqueName(base), group, geometry: p.geo, material: groups.length > 1 ? p.mats : p.mats[0], matrix: m });
      }
      return;
    }
    // Merged per floor, layer and material.
    const level = p.src.meta.levelId ?? '';
    const layer = p.src.meta.layer ?? '';
    for (const { gi, mat } of groups) {
      const part = gi < 0 ? p.geo : sub(p, gi);
      const baked = bakeGeometry(part, m);
      const k = `${level}|${layer}|${mat.uuid}`;
      let b = buckets.get(k);
      if (!b) buckets.set(k, (b = { name: `${group} - ${safe(mat.name || 'material')}`, group, material: mat, parts: [] }));
      b.parts.push(baked);
    }
  });
  for (const b of buckets.values()) {
    const g = concatGeometries(b.parts);
    if (g !== b.parts[0]) for (const x of b.parts) x.dispose();
    geometries.add(g);
    nodes.push({ name: uniqueName(b.name), group: b.group, geometry: g, material: b.material, matrix: new THREE.Matrix4() });
  }
  // Clean geometries and sub-geometries nobody uses.
  for (const list2 of canon.values()) for (const g of list2) if (!geometries.has(g)) g.dispose();
  for (const g of subCache.values()) if (!geometries.has(g)) g.dispose();
  let triangles = 0;
  for (const n of nodes) triangles += Math.floor((n.geometry.getIndex()?.count ?? n.geometry.getAttribute('position').count) / 3);
  return { nodes, geometries, triangles };
}

/** Three.js meshes for the nodes (the transform in position/rotation/scale). */
export function nodeMeshes(scene: ExportScene): THREE.Mesh[] {
  return scene.nodes.map((n) => {
    const mesh = new THREE.Mesh(n.geometry, n.material);
    mesh.name = n.name;
    mesh.userData.group = n.group;
    n.matrix.decompose(mesh.position, mesh.quaternion, mesh.scale);
    mesh.updateMatrix();
    return mesh;
  });
}

/** Meshes with every node's matrix baked into its own geometry copy (OBJ, STL). */
export function bakedMeshes(scene: ExportScene): THREE.Mesh[] {
  return scene.nodes.map((n) => {
    const identity = n.matrix.equals(new THREE.Matrix4());
    const geo = identity ? n.geometry : bakeGeometry(n.geometry, n.matrix);
    if (!identity) scene.geometries.add(geo);
    const mesh = new THREE.Mesh(geo, n.material);
    mesh.name = n.name;
    mesh.userData.group = n.group;
    return mesh;
  });
}

export function disposeScene(scene: ExportScene): void {
  for (const g of scene.geometries) g.dispose();
  scene.geometries.clear();
}
