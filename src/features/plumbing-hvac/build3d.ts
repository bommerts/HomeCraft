// 3D geometry of pipes and ducts: pipes are cylinders with spherical elbow
// fittings, round ducts likewise, rectangular ducts are boxes whose ends
// overlap at the corners. Each run is one merged mesh (one draw call) that
// selects the run when clicked. Also the X-ray view that ghosts the building
// and draws runs bold and colour-coded.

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

/**
 * The merged geometry of one run (world coordinates), or null. `minRadius`
 * thickens thin pipes and `grow` adds to every radius (X-ray outlines).
 */
export function runGeometry(run: MepRun, baseY: number, floorY: number, opts: { minRadius?: number; grow?: number } = {}): THREE.BufferGeometry | null {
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
    const r = Math.max(runWidth(run) / 2, opts.minRadius ?? 0) + (opts.grow ?? 0);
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

// ---------------------------------------------------------------------------
// X-ray state: runs are drawn bold and colour-coded while it is on.

let xrayOn = false;

/** Turn the X-ray look of runs on or off (takes effect on the next rebuild). */
export function setXrayRuns(on: boolean): void {
  xrayOn = on;
}

/** X-ray: pipes are at least this radius (inches), so 1/2" and 3/4" lines still read in an overview. */
export const XRAY_MIN_RADIUS = 1.6;

const xrayMats = new Map<string, THREE.Material>();

/** A bright plan-colour material for a run kind in X-ray; the outline is a darker back-face shell. */
function xrayMaterial(kind: MepRun['kind'], outline: boolean): THREE.Material {
  const key = `${kind}|${outline ? 1 : 0}`;
  let m = xrayMats.get(key);
  if (!m) {
    const c = new THREE.Color(kindInfo(kind).color);
    m = outline
      ? new THREE.MeshBasicMaterial({ color: c.clone().multiplyScalar(0.45), side: THREE.BackSide })
      : new THREE.MeshStandardMaterial({ color: c, emissive: c, emissiveIntensity: 0.35, roughness: 0.5, metalness: 0 });
    m.name = `mep-xray-${key}`;
    xrayMats.set(key, m);
  }
  return m;
}

const noRaycast = (): void => {};

/** Build every run on every level. */
export function buildRuns(ctx: Build3DContext, runs: MepRun[]): void {
  const store = ctx.store;
  const defaultFloor = ctx.plan.settings.floorThickness;
  for (const run of runs) {
    const level = store.level(run.levelId);
    if (!level) continue;
    const above = store.levelAbove(level.id);
    const baseY = runBaseHeight(run, level, above, defaultFloor);
    const pipe = !isDuct(run);
    const geo = runGeometry(run, baseY, level.elevation, xrayOn && pipe ? { minRadius: XRAY_MIN_RADIUS } : {});
    if (!geo) continue;
    const slot = pipe ? 'pipe' : 'duct';
    const surface = `${run.id}:${slot}`;
    const mesh = new THREE.Mesh(geo, xrayOn ? xrayMaterial(run.kind, false) : ctx.mat(surface, runMaterialId(run)));
    mesh.name = `run:${run.id}`;
    const meta: MeshMeta = { layer: kindInfo(run.kind).layer, ref: { type: 'run', id: run.id }, levelId: run.levelId, surface };
    ctx.add(mesh, meta);
    if (xrayOn && pipe) {
      // A dark shell just outside the pipe outlines it against the ghosted building.
      const shell = runGeometry(run, baseY, level.elevation, { minRadius: XRAY_MIN_RADIUS, grow: 0.6 });
      if (shell) {
        const outline = new THREE.Mesh(shell, xrayMaterial(run.kind, true));
        outline.name = `run-outline:${run.id}`;
        ctx.add(outline, { layer: meta.layer, levelId: run.levelId, shadows: false, keepUVs: true });
        outline.raycast = noRaycast;
      }
    }
  }
}

// ---------------------------------------------------------------------------
// X-ray: ghost the building (light, neutral, with faint edges) so pipes,
// ducts, plumbing fixtures and mechanical equipment show through it.

const GHOST = new THREE.MeshStandardMaterial({ color: '#c4cad2', transparent: true, opacity: 0.13, depthWrite: false, roughness: 1 });
GHOST.name = 'mep-xray-ghost';
/** Plumbing fixtures stay recognisable: a firmer, whiter ghost. */
const FIXTURE_GHOST = new THREE.MeshStandardMaterial({ color: '#f4f5f7', transparent: true, opacity: 0.42, depthWrite: false, roughness: 0.8 });
FIXTURE_GHOST.name = 'mep-xray-fixture';

/** How X-ray shows a library object: solid (mechanical equipment), a firm ghost (plumbing fixtures) or a faint ghost. */
export type XrayObjectLook = 'solid' | 'fixture' | 'ghost';
const EDGE = new THREE.LineBasicMaterial({ color: '#6f7a87', transparent: true, opacity: 0.4, depthWrite: false });
EDGE.name = 'mep-xray-edge';
const GROUND = new THREE.MeshStandardMaterial({ color: '#e3e6e1', roughness: 1, metalness: 0 });
GROUND.name = 'mep-xray-ground';
const KEEP = new Set(['plumbing', 'hvac']);
/** Layers whose ghosts get edge lines (the building's shape). */
const EDGED = new Set(['walls', 'roof', 'floors', 'stairs', 'foundation']);
/** No edge lines for very heavy meshes. */
const MAX_EDGE_TRIANGLES = 60000;
/** Edge geometries of the current X-ray build: the core disposes only meshes, so they are freed here. */
const edgeGeometries: THREE.BufferGeometry[] = [];

/** Free the X-ray edge lines of the previous build (call after each rebuild, before applyXray). */
export function disposeXrayEdges(): void {
  for (const g of edgeGeometries.splice(0)) g.dispose();
}

/**
 * Ghost the building meshes under `root` (call after each rebuild while X-ray
 * is on): everything but runs and solid objects (`lookOf`) becomes a light
 * translucent shell with faint edges, and clicks pass through it. The ground
 * turns plain light grey and drops below `lowest` (the lowest point of the
 * model) so nothing hides under it.
 */
export function applyXray(root: THREE.Object3D, ground?: THREE.Mesh, lookOf: (objectId: string) => XrayObjectLook = () => 'solid', lowest?: number): void {
  if (ground) {
    ground.material = GROUND;
    if (lowest !== undefined && Number.isFinite(lowest)) {
      ground.position.y = Math.min(ground.position.y, lowest - 6);
      ground.updateMatrixWorld(true);
    }
  }
  const ghosts: { mesh: THREE.Mesh; mat: THREE.Material }[] = [];
  const looks = new Map<string, XrayObjectLook>();
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const meta = mesh.userData as MeshMeta;
    const layer = meta.layer;
    if (!layer || KEEP.has(layer)) return;
    if (meta.ref?.type === 'object') {
      const id = meta.ref.id;
      let look = looks.get(id);
      if (!look) looks.set(id, (look = lookOf(id)));
      if (look === 'solid') return;
      ghosts.push({ mesh, mat: look === 'fixture' ? FIXTURE_GHOST : GHOST });
      return;
    }
    ghosts.push({ mesh, mat: GHOST });
  });
  for (const { mesh, mat } of ghosts) {
    mesh.material = mat;
    mesh.castShadow = false;
    mesh.receiveShadow = false;
    // Clicks go through the ghosted building to the pipes behind it.
    mesh.raycast = noRaycast;
    const layer = (mesh.userData as MeshMeta).layer;
    if (!EDGED.has(layer) || !mesh.geometry) continue;
    const tris = (mesh.geometry.index?.count ?? mesh.geometry.getAttribute('position')?.count ?? 0) / 3;
    if (tris > MAX_EDGE_TRIANGLES) continue;
    const edgeGeo = new THREE.EdgesGeometry(mesh.geometry, 30);
    edgeGeometries.push(edgeGeo);
    const edges = new THREE.LineSegments(edgeGeo, EDGE);
    edges.name = 'mep-xray-edges';
    edges.raycast = noRaycast;
    mesh.add(edges);
  }
}
