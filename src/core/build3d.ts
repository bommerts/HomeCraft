// The Build3DContext implementation handed to every registered 3D builder,
// plus geometry helpers (prisms, multi-material prisms, world-space UVs).
// World units are inches: X = plan x, Z = plan y, Y up.

import * as THREE from 'three';
import type { App } from './app';
import type { Vec2 } from './geometry';
import { polygonArea } from './geometry';
import { getMaterial } from './materials';
import type { PlanData, PlanStore } from './model';
import {
  builders3d,
  floorHoleSources,
  type Blocker,
  type Build3DContext,
  type LightMeta,
  type MeshMeta,
  type WalkSurface,
} from './registry';

// ---------------------------------------------------------------------------
// UVs

const va = new THREE.Vector3();
const vb = new THREE.Vector3();
const vc = new THREE.Vector3();
const e1 = new THREE.Vector3();
const e2 = new THREE.Vector3();
const nrm = new THREE.Vector3();

/**
 * Give a mesh world-space box-projected UVs in inches (1 UV unit = 1 inch):
 * each triangle is projected along its dominant normal axis. The mesh's
 * matrixWorld must be current. Indexed geometry is converted to non-indexed.
 */
export function applyWorldUVs(mesh: THREE.Mesh): void {
  let geo = mesh.geometry as THREE.BufferGeometry;
  const posAttr = geo.getAttribute('position');
  if (!posAttr) return;
  if (geo.index) {
    const flat = geo.toNonIndexed();
    geo.dispose();
    geo = flat;
    mesh.geometry = geo;
  }
  const pos = geo.getAttribute('position') as THREE.BufferAttribute;
  if (pos.count % 3 !== 0) return;
  const m = mesh.matrixWorld;
  const uv = new Float32Array(pos.count * 2);
  const verts = [va, vb, vc];
  for (let i = 0; i < pos.count; i += 3) {
    va.fromBufferAttribute(pos, i).applyMatrix4(m);
    vb.fromBufferAttribute(pos, i + 1).applyMatrix4(m);
    vc.fromBufferAttribute(pos, i + 2).applyMatrix4(m);
    e1.subVectors(vb, va);
    e2.subVectors(vc, va);
    nrm.crossVectors(e1, e2);
    // Mirrored transforms flip winding; the axis choice only needs |n|.
    const ax = Math.abs(nrm.x);
    const ay = Math.abs(nrm.y);
    const az = Math.abs(nrm.z);
    for (let k = 0; k < 3; k++) {
      const p = verts[k];
      let u: number;
      let v: number;
      if (ay >= ax && ay >= az) {
        u = p.x;
        v = -p.z;
      } else if (ax >= az) {
        u = nrm.x > 0 ? -p.z : p.z;
        v = p.y;
      } else {
        u = nrm.z > 0 ? p.x : -p.x;
        v = p.y;
      }
      uv[(i + k) * 2] = u;
      uv[(i + k) * 2 + 1] = v;
    }
  }
  geo.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
}

// ---------------------------------------------------------------------------
// Prisms

function cleanPoly(poly: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (const p of poly) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 1e-4) out.push(p);
  }
  if (out.length > 1 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) <= 1e-4) out.pop();
  return out;
}

/** Extrude a plan polygon (with optional holes) between absolute heights y0..y1. */
export function prismGeometry(poly: Vec2[], y0: number, y1: number, holes: Vec2[][] = []): THREE.BufferGeometry | null {
  const outer = cleanPoly(poly);
  if (outer.length < 3 || Math.abs(polygonArea(outer)) < 1e-3 || y1 - y0 < 0.01) return null;
  const shape = new THREE.Shape(outer.map((p) => new THREE.Vector2(p.x, -p.y)));
  for (const h of holes) {
    const hp = cleanPoly(h);
    if (hp.length >= 3 && Math.abs(polygonArea(hp)) > 1e-3) shape.holes.push(new THREE.Path(hp.map((p) => new THREE.Vector2(p.x, -p.y))));
  }
  const geo = new THREE.ExtrudeGeometry(shape, { depth: y1 - y0, bevelEnabled: false });
  geo.rotateX(-Math.PI / 2);
  geo.translate(0, y0, 0);
  return geo;
}

/** Optional material-painter surface keys for prismSides faces. */
export interface PrismSurfaces {
  /** Surface key of side edge i (e.g. `w12:left`), or null for an unpaintable face. */
  sideSurface?: (edgeIndex: number, outwardNormal: Vec2) => string | null;
  topSurface?: string | null;
  bottomSurface?: string | null;
}

/**
 * A vertical prism whose side faces can each have their own material:
 * `sideMaterial(edgeIndex, outwardNormal)` is called for every edge
 * poly[i] -> poly[i+1] (outward normal in plan x/y). `top`/`bottom` are the
 * cap materials (null to leave a cap open). `y1` is the top height, or a
 * function giving the top height at each vertex (for sloped tops such as
 * gable walls; the top must be planar over the polygon). Returns a Mesh with
 * one material group per (material, surface key); when `surfaces` is given,
 * `mesh.userData.surfaces[groupIndex]` holds each group's surface key.
 */
export function prismSides(
  poly: Vec2[],
  y0: number,
  y1: number | ((p: Vec2) => number),
  sideMaterial: (edgeIndex: number, outwardNormal: Vec2) => THREE.Material,
  top: THREE.Material | null,
  bottom: THREE.Material | null,
  surfaces?: PrismSurfaces,
): THREE.Mesh | null {
  const pts = cleanPoly(poly);
  const topAt = typeof y1 === 'number' ? (): number => y1 : y1;
  if (pts.length < 3 || Math.max(...pts.map((p) => topAt(p))) - y0 < 0.01) return null;
  const area = polygonArea(pts);
  if (Math.abs(area) < 1e-3) return null;
  const buckets = new Map<string, { mat: THREE.Material; surface: string | null; list: number[] }>();
  const tri = (mat: THREE.Material, surface: string | null, a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, want: THREE.Vector3): void => {
    e1.subVectors(b, a);
    e2.subVectors(c, a);
    nrm.crossVectors(e1, e2);
    if (nrm.lengthSq() < 1e-12) return;
    const key = `${mat.uuid}|${surface ?? ''}`;
    let bucket = buckets.get(key);
    if (!bucket) buckets.set(key, (bucket = { mat, surface, list: [] }));
    const list = bucket.list;
    if (nrm.dot(want) >= 0) list.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    else list.push(a.x, a.y, a.z, c.x, c.y, c.z, b.x, b.y, b.z);
  };
  const n = pts.length;
  for (let i = 0; i < n; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % n];
    const dx = q.x - p.x;
    const dy = q.y - p.y;
    const L = Math.hypot(dx, dy);
    if (L < 1e-6) continue;
    // Positive area (x/y algebra) means interior on the left; outward is the right normal.
    const out = area > 0 ? { x: dy / L, y: -dx / L } : { x: -dy / L, y: dx / L };
    const mat = sideMaterial(i, out);
    const surface = surfaces?.sideSurface?.(i, out) ?? null;
    const want = new THREE.Vector3(out.x, 0, out.y);
    const P0 = new THREE.Vector3(p.x, y0, p.y);
    const P1 = new THREE.Vector3(q.x, y0, q.y);
    const P2 = new THREE.Vector3(q.x, Math.max(y0, topAt(q)), q.y);
    const P3 = new THREE.Vector3(p.x, Math.max(y0, topAt(p)), p.y);
    tri(mat, surface, P0, P1, P2, want);
    tri(mat, surface, P0, P2, P3, want);
  }
  if (top || bottom) {
    const contour = pts.map((p) => new THREE.Vector2(p.x, p.y));
    const faces = THREE.ShapeUtils.triangulateShape(contour, []);
    for (const f of faces) {
      const [a, b, c] = f.map((k) => pts[k]);
      const V = (p: Vec2, y: number): THREE.Vector3 => new THREE.Vector3(p.x, y, p.y);
      if (top) tri(top, surfaces?.topSurface ?? null, V(a, topAt(a)), V(b, topAt(b)), V(c, topAt(c)), new THREE.Vector3(0, 1, 0));
      if (bottom) tri(bottom, surfaces?.bottomSurface ?? null, V(a, y0), V(b, y0), V(c, y0), new THREE.Vector3(0, -1, 0));
    }
  }
  const all: number[] = [];
  const geo = new THREE.BufferGeometry();
  const mats: THREE.Material[] = [];
  const keys: (string | null)[] = [];
  for (const { mat, surface, list } of buckets.values()) {
    geo.addGroup(all.length / 3, list.length / 3, mats.length);
    mats.push(mat);
    keys.push(surface);
    for (const v of list) all.push(v);
  }
  geo.setAttribute('position', new THREE.Float32BufferAttribute(all, 3));
  geo.computeVertexNormals();
  const mesh = new THREE.Mesh(geo, mats);
  if (surfaces) mesh.userData.surfaces = keys;
  return mesh;
}

// ---------------------------------------------------------------------------
// Context

export interface BuiltLight {
  light: THREE.Light;
  meta: LightMeta;
}

export interface BuildResult {
  root: THREE.Group;
  blockers: Blocker[];
  surfaces: WalkSurface[];
  lights: BuiltLight[];
  /** Builder ids that threw. */
  failed: { id: string; error: unknown }[];
}

export class BuildContext implements Build3DContext {
  readonly plan: PlanData;
  readonly store: PlanStore;
  readonly shared = new Map<string, unknown>();
  readonly blockers: Blocker[] = [];
  readonly surfaces: WalkSurface[] = [];
  readonly lights: BuiltLight[] = [];
  /** Builder currently running (stamped into mesh userData for debugging). */
  builderId = '';

  constructor(
    readonly app: App,
    readonly root: THREE.Group,
  ) {
    this.store = app.store;
    this.plan = app.store.data;
  }

  /**
   * Meshes inside `obj` get `meta` in their userData. Values a mesh already
   * carries (e.g. a ModelKit part's own `surface`, `surfaces` from
   * prismSides, or `keepUVs: true` on one imported mesh) are kept unless
   * `meta` sets that key.
   */
  add(obj: THREE.Object3D, meta: MeshMeta): void {
    obj.updateMatrixWorld(true);
    const shadows = meta.shadows !== false;
    const defined = Object.fromEntries(Object.entries(meta).filter(([, val]) => val !== undefined));
    obj.traverse((o) => {
      if ((o as THREE.Mesh).isMesh) {
        const mesh = o as THREE.Mesh;
        Object.assign(mesh.userData, defined, { builder: this.builderId });
        if (!meta.keepUVs && !mesh.userData.keepUVs) applyWorldUVs(mesh);
        if (!mesh.geometry.getAttribute('normal')) mesh.geometry.computeVertexNormals();
        mesh.castShadow = shadows;
        mesh.receiveShadow = shadows;
      }
    });
    this.root.add(obj);
  }

  mat(surface: string | null, defaultId: string): THREE.Material {
    const override = surface ? this.plan.materials[surface] : undefined;
    return getMaterial(override ?? defaultId);
  }

  prism(poly: Vec2[], y0: number, y1: number, material: THREE.Material, meta: MeshMeta, holes?: Vec2[][]): THREE.Mesh | null {
    const geo = prismGeometry(poly, y0, y1, holes);
    if (!geo) return null;
    const mesh = new THREE.Mesh(geo, material);
    this.add(mesh, meta);
    return mesh;
  }

  addBlocker(b: Blocker): void {
    this.blockers.push(b);
  }

  addWalkSurface(s: WalkSurface): void {
    this.surfaces.push(s);
  }

  addLight(light: THREE.Light, meta: LightMeta): void {
    Object.assign(light.userData, meta, { isLight: true });
    this.lights.push({ light, meta });
    this.root.add(light);
    const target = (light as THREE.SpotLight).target;
    if (target && !target.parent) this.root.add(target);
  }

  elevation(levelId: string): number {
    return this.store.elevation(levelId);
  }

  floorHoles(levelId: string): Vec2[][] {
    const level = this.store.level(levelId);
    if (!level) return [];
    const out: Vec2[][] = [];
    for (const s of floorHoleSources.all()) {
      try {
        out.push(...s.holes(this.app, level));
      } catch (err) {
        console.error(`Floor holes "${s.id}" failed`, err);
      }
    }
    return out;
  }
}

/** Run every registered 3D builder (sorted by order) into a new group. A failing builder is skipped. */
export function buildScene(app: App): BuildResult {
  const root = new THREE.Group();
  root.name = 'house';
  const ctx = new BuildContext(app, root);
  const failed: BuildResult['failed'] = [];
  for (const b of builders3d.sorted()) {
    ctx.builderId = b.id;
    try {
      b.build(ctx);
    } catch (error) {
      console.error(`3D builder "${b.id}" failed`, error);
      failed.push({ id: b.id, error });
    }
  }
  return { root, blockers: ctx.blockers, surfaces: ctx.surfaces, lights: ctx.lights, failed };
}

/** Dispose geometries under a group (materials are shared and cached). */
export function disposeTree(obj: THREE.Object3D): void {
  obj.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (mesh.isMesh) mesh.geometry.dispose();
    const light = o as THREE.DirectionalLight;
    if (light.isLight && light.shadow?.map) light.shadow.map.dispose();
  });
}
