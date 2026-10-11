// 3D geometry of pipes and ducts: pipes are cylinders with spherical elbow
// fittings, round ducts likewise, rectangular ducts are boxes whose ends
// overlap at the corners. Each run is one merged mesh (one draw call) that
// selects the run when clicked. Also the X-ray view that ghosts the building.

import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import type { Build3DContext, MeshMeta } from '../../core/registry';
import { ductShape, isDuct, kindInfo, runBaseHeight, runDepth, runMaterialId, runPath3D, runWidth, type MepRun, type Point3 } from './model';

const UP = new THREE.Vector3(0, 1, 0);
const ONE = new THREE.Vector3(1, 1, 1);

const v3 = (p: Point3): THREE.Vector3 => new THREE.Vector3(p.x, p.y, p.z);

/** An open cylinder of radius r from a to b. */
function tube(a: THREE.Vector3, b: THREE.Vector3, r: number, segments: number): THREE.BufferGeometry | null {
  const dir = new THREE.Vector3().subVectors(b, a);
  const len = dir.length();
  if (len < 0.01) return null;
  const g = new THREE.CylinderGeometry(r, r, len, segments, 1, true);
  const q = new THREE.Quaternion().setFromUnitVectors(UP, dir.normalize());
  g.applyMatrix4(new THREE.Matrix4().compose(new THREE.Vector3().addVectors(a, b).multiplyScalar(0.5), q, ONE));
  return g;
}

function ball(c: THREE.Vector3, r: number, segments: number): THREE.BufferGeometry {
  const g = new THREE.SphereGeometry(r, segments, Math.max(4, Math.round(segments / 2)));
  g.translate(c.x, c.y, c.z);
  return g;
}

/**
 * A rectangular duct piece from a to b (w = width across the run, h = its
 * vertical height), extended by extA/extB at its ends. Vertical pieces
 * (risers) keep the orientation `yaw` of the horizontal run they turn from.
 */
function rectPiece(a: THREE.Vector3, b: THREE.Vector3, w: number, h: number, extA: number, extB: number, yaw: number, vertical: boolean): THREE.BufferGeometry | null {
  const dir = new THREE.Vector3().subVectors(b, a);
  const len = dir.length();
  if (len < 0.01) return null;
  dir.normalize();
  const total = len + extA + extB;
  // Center shifted toward the longer extension.
  const center = new THREE.Vector3().addVectors(a, b).multiplyScalar(0.5).addScaledVector(dir, (extB - extA) / 2);
  let g: THREE.BufferGeometry;
  if (vertical) {
    // After an elbow the duct's height lies along the old run direction.
    g = new THREE.BoxGeometry(h, total, w);
  } else {
    // Local x along the run (horizontal or sloped), local z across it.
    g = new THREE.BoxGeometry(total, h, w);
    g.applyMatrix4(new THREE.Matrix4().makeRotationZ(Math.asin(Math.max(-1, Math.min(1, dir.y)))));
  }
  g.applyMatrix4(new THREE.Matrix4().makeRotationY(yaw));
  g.translate(center.x, center.y, center.z);
  return g;
}

/** The merged geometry of one run (world coordinates), or null. */
export function runGeometry(run: MepRun, baseY: number, floorY: number): THREE.BufferGeometry | null {
  const path = runPath3D(run, baseY, floorY).map(v3);
  if (path.length < 2) return null;
  const parts: THREE.BufferGeometry[] = [];
  if (isDuct(run) && ductShape(run) === 'rect') {
    const w = runWidth(run);
    const h = runDepth(run);
    const segs = path.slice(0, -1).map((a, i) => {
      const b = path[i + 1];
      const flat = Math.hypot(b.x - a.x, b.z - a.z);
      return { a, b, vertical: flat < 0.01, yaw: flat < 0.01 ? 0 : Math.atan2(-(b.z - a.z), b.x - a.x) };
    });
    // Risers take the yaw of the nearest horizontal leg.
    segs.forEach((s, i) => {
      if (!s.vertical) return;
      const near = segs[i - 1] && !segs[i - 1].vertical ? segs[i - 1] : segs[i + 1] && !segs[i + 1].vertical ? segs[i + 1] : null;
      s.yaw = near?.yaw ?? 0;
    });
    // Interior joints: both pieces run on by half the other's cross-section so the corner is filled.
    const ext = (i: number): number => (segs[i].vertical || segs[i + 1].vertical ? h / 2 : w / 2);
    segs.forEach((s, i) => {
      const g = rectPiece(s.a, s.b, w, h, i > 0 ? ext(i - 1) : 0, i + 1 < segs.length ? ext(i) : 0, s.yaw, s.vertical);
      if (g) parts.push(g);
    });
  } else {
    const duct = isDuct(run);
    const r = runWidth(run) / 2;
    const segs = duct ? 16 : r > 1 ? 12 : 10;
    for (let i = 0; i + 1 < path.length; i++) {
      const g = tube(path[i], path[i + 1], r, segs);
      if (g) parts.push(g);
    }
    // Elbow fittings at every joint; pipe fittings are a little fatter than the pipe.
    const fr = duct ? r : r * 1.18;
    for (let i = 1; i + 1 < path.length; i++) parts.push(ball(path[i], fr, segs));
    if (!duct) {
      // Caps at free ends so open tubes never show their insides.
      parts.push(ball(path[0], r, segs), ball(path[path.length - 1], r, segs));
    }
  }
  if (!parts.length) return null;
  const merged = mergeGeometries(parts, false);
  for (const g of parts) g.dispose();
  return merged;
}

/** Build every run on every level. */
export function buildRuns(ctx: Build3DContext, runs: MepRun[]): void {
  const store = ctx.store;
  const defaultFloor = ctx.plan.settings.floorThickness;
  for (const run of runs) {
    const level = store.level(run.levelId);
    if (!level) continue;
    const above = store.levelAbove(level.id);
    const baseY = runBaseHeight(run, level, above, defaultFloor);
    const geo = runGeometry(run, baseY, level.elevation);
    if (!geo) continue;
    const slot = isDuct(run) ? 'duct' : 'pipe';
    const surface = `${run.id}:${slot}`;
    const mesh = new THREE.Mesh(geo, ctx.mat(surface, runMaterialId(run)));
    mesh.name = `run:${run.id}`;
    const meta: MeshMeta = { layer: kindInfo(run.kind).layer, ref: { type: 'run', id: run.id }, levelId: run.levelId, surface };
    ctx.add(mesh, meta);
  }
}

// ---------------------------------------------------------------------------
// X-ray: ghost everything except pipes, ducts and library objects.

const GHOST = new THREE.MeshStandardMaterial({ color: '#9fb0c2', transparent: true, opacity: 0.1, depthWrite: false, roughness: 1 });
GHOST.name = 'mep-xray-ghost';
const KEEP = new Set(['plumbing', 'hvac', 'objects']);
const noRaycast = (): void => {};

const groundGhosts = new WeakMap<THREE.Material, THREE.Material>();

/**
 * Ghost the building meshes under `root` and make the ground see-through so
 * runs below grade show (call after each rebuild while X-ray is on).
 */
export function applyXray(root: THREE.Object3D, ground?: THREE.Mesh): void {
  if (ground && !Array.isArray(ground.material)) {
    const src = ground.material;
    let ghost = groundGhosts.get(src);
    if (!ghost) {
      ghost = src.clone();
      ghost.transparent = true;
      ghost.opacity = 0.5;
      ghost.depthWrite = false;
      groundGhosts.set(src, ghost);
    }
    ground.material = ghost;
  }
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const layer = (mesh.userData as MeshMeta).layer;
    if (!layer || KEEP.has(layer)) return;
    mesh.material = GHOST;
    mesh.castShadow = false;
    mesh.receiveShadow = false;
    // Clicks go through the ghosted building to the pipes behind it.
    mesh.raycast = noRaycast;
  });
}
