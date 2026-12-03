// Plot Lines: vector line drawings of the 3D model for layout views [M p.1403]
// (exterior elevations, cross sections and 3D views sent as lines). The built
// model's meshes are projected for the view, feature edges (creases,
// boundaries and silhouettes) are extracted, and hlr.ts keeps the visible
// stretches. A section camera's cut plane removes the near side and adds the
// heavy cut outline; in horizontal views, edges below finished grade come out
// separately so they print dashed. Result coordinates are the view plane:
// world inches for orthographic views, tangent units for perspective ones.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { MeshMeta } from '../../core/registry';
import { gradeOf, type SavedCamera } from '../../core/shared';
import { clipTriangle, hiddenLineSets, mergeSegments, segBounds, triangleCut } from './hlr';
import type { CameraPose, ElevationSide } from './model';

export interface PlotLines {
  /** Visible edges above grade (x1, y1, x2, y2...). */
  segs: Float32Array;
  /** Visible edges below grade (dashed). */
  below: Float32Array;
  /** Section cut outline (heavy). */
  cut: Float32Array;
  /** Finished grade line, if the view is horizontal: [y, x0, x1]. */
  grade: [number, number, number] | null;
  /** Extent of everything drawn [x0, y0, x1, y1]. */
  bounds: [number, number, number, number] | null;
  perspective: boolean;
}

/** A view direction for Plot Lines. Orthographic: right/up/forward axes; perspective adds the eye and FOV. */
export interface PlotCamera {
  right: THREE.Vector3;
  up: THREE.Vector3;
  forward: THREE.Vector3;
  /** Perspective eye position (absent = orthographic). */
  eye?: THREE.Vector3;
  /** Perspective: vertical FOV degrees and aspect. */
  fov?: number;
  aspect?: number;
  clip?: SavedCamera['clip'];
}

const SIDE_DIRS: Record<ElevationSide, [number, number, number]> = {
  front: [0, 0, -1],
  back: [0, 0, 1],
  left: [1, 0, 0],
  right: [-1, 0, 0],
};

function axes(forward: THREE.Vector3): { right: THREE.Vector3; up: THREE.Vector3; forward: THREE.Vector3 } {
  const f = forward.clone().normalize();
  const worldUp = Math.abs(f.y) > 0.999 ? new THREE.Vector3(0, 0, -1) : new THREE.Vector3(0, 1, 0);
  const right = new THREE.Vector3().crossVectors(f, worldUp).normalize();
  const up = new THREE.Vector3().crossVectors(right, f).normalize();
  return { right, up, forward: f };
}

/** The camera of an exterior elevation: looking at the model from one side. */
export function sideCamera(side: ElevationSide): PlotCamera {
  const [x, y, z] = SIDE_DIRS[side];
  return axes(new THREE.Vector3(x, y, z));
}

/** The camera of a pose (and optional section cut). */
export function poseCamera(pose: CameraPose, clip?: SavedCamera['clip'], aspect = 1.5): PlotCamera {
  const pos = new THREE.Vector3(pose.position.x, pose.position.y, pose.position.z);
  const tgt = new THREE.Vector3(pose.target.x, pose.target.y, pose.target.z);
  const ax = axes(tgt.clone().sub(pos));
  if (pose.kind === 'orthographic') return { ...ax, clip: clip ?? null };
  return { ...ax, eye: pos, fov: pose.fov || 55, aspect, clip: clip ?? null };
}

/** View-plane coordinates of a world point for an orthographic camera. */
export function viewPoint(cam: PlotCamera, p: { x: number; y: number; z: number }): { x: number; y: number } {
  return { x: cam.right.x * p.x + cam.right.y * p.y + cam.right.z * p.z, y: cam.up.x * p.x + cam.up.y * p.y + cam.up.z * p.z };
}

/** Is a mesh shown in layout views? Layer visibility (3D), ignoring the plan's current floor. */
function meshShown(app: App, o: THREE.Object3D, root: THREE.Object3D, layerOn: (id: string) => boolean): boolean {
  for (let p: THREE.Object3D | null = o; p && p !== root; p = p.parent) {
    const meta = p.userData as Partial<MeshMeta> & { isLight?: boolean };
    if (meta.isLight) return false;
    if (meta.layer) {
      if (!layerOn(meta.layer)) return false;
    } else if (!p.visible) return false;
  }
  void app;
  return true;
}

/** Bounds of the shown model in the view plane of an orthographic camera (world inches). */
export function modelViewBounds(app: App, cam: PlotCamera): [number, number, number, number] | null {
  const v = app.view3d;
  v.ensureBuilt();
  const b = v.bounds;
  if (b.isEmpty()) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const x of [b.min.x, b.max.x])
    for (const y of [b.min.y, b.max.y])
      for (const z of [b.min.z, b.max.z]) {
        const q = viewPoint(cam, { x, y, z });
        x0 = Math.min(x0, q.x);
        x1 = Math.max(x1, q.x);
        y0 = Math.min(y0, q.y);
        y1 = Math.max(y1, q.y);
      }
  return [x0, y0, x1, y1];
}

interface Projected {
  x: number;
  y: number;
  n: number;
}

/**
 * Compute the Plot Lines of the model for a camera. `window` limits the work
 * to a view-plane rectangle (default: the whole model).
 */
export function computePlotLines(app: App, cam: PlotCamera, opts: { window?: [number, number, number, number]; edgeAngle?: number } = {}): PlotLines {
  const v = app.view3d;
  v.ensureBuilt();
  v.root.updateMatrixWorld(true);
  const persp = !!cam.eye;
  const eye = cam.eye ?? new THREE.Vector3();
  const near = 2;
  const layerCache = new Map<string, boolean>();
  const layerOn = (id: string): boolean => {
    let on = layerCache.get(id);
    if (on === undefined) layerCache.set(id, (on = app.isLayerVisible3d(id)));
    return on;
  };
  const project = (x: number, y: number, z: number): Projected => {
    if (persp) {
      const qx = x - eye.x;
      const qy = y - eye.y;
      const qz = z - eye.z;
      const d = qx * cam.forward.x + qy * cam.forward.y + qz * cam.forward.z;
      return { x: (qx * cam.right.x + qy * cam.right.y + qz * cam.right.z) / d, y: (qx * cam.up.x + qy * cam.up.y + qz * cam.up.z) / d, n: 1 / d };
    }
    return { x: x * cam.right.x + y * cam.right.y + z * cam.right.z, y: x * cam.up.x + y * cam.up.y + z * cam.up.z, n: -(x * cam.forward.x + y * cam.forward.y + z * cam.forward.z) };
  };
  // Half-spaces every triangle and edge is clipped to: the section cut and the perspective near plane.
  const planes: { a: [number, number, number]; d: number }[] = [];
  if (cam.clip) planes.push({ a: [cam.clip.normal.x, cam.clip.normal.y, cam.clip.normal.z], d: cam.clip.constant });
  if (persp) planes.push({ a: [cam.forward.x, cam.forward.y, cam.forward.z], d: -(cam.forward.x * eye.x + cam.forward.y * eye.y + cam.forward.z * eye.z) - near });
  const horizontal = !persp && Math.abs(cam.forward.y) < 0.02 && cam.up.y > 0.98;
  const grade = gradeOf(app.store.data.settings);

  const tris: number[] = [];
  const edgesAbove: number[] = [];
  const edgesBelow: number[] = [];
  const cutWorld: number[] = [];
  const thresholdCos = Math.cos(THREE.MathUtils.degToRad(opts.edgeAngle ?? 28));
  const wp = new THREE.Vector3();
  const pushEdge = (a: number[], b: number[]): void => {
    let p = a;
    let q = b;
    for (const pl of planes) {
      const sa = pl.a[0] * p[0] + pl.a[1] * p[1] + pl.a[2] * p[2] + pl.d;
      const sb = pl.a[0] * q[0] + pl.a[1] * q[1] + pl.a[2] * q[2] + pl.d;
      if (sa < 0 && sb < 0) return;
      if (sa < 0 || sb < 0) {
        const t = sa / (sa - sb);
        const m = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
        if (sa < 0) p = m;
        else q = m;
      }
    }
    // Split at grade in horizontal views: the part below prints dashed.
    if (horizontal && (p[1] < grade - 0.01 || q[1] < grade - 0.01)) {
      if (p[1] < grade && q[1] < grade) {
        addEdge(edgesBelow, p, q);
        return;
      }
      const t = (grade - p[1]) / (q[1] - p[1]);
      const m = [p[0] + (q[0] - p[0]) * t, grade, p[2] + (q[2] - p[2]) * t];
      if (p[1] < grade) {
        addEdge(edgesBelow, p, m);
        addEdge(edgesAbove, m, q);
      } else {
        addEdge(edgesAbove, p, m);
        addEdge(edgesBelow, m, q);
      }
      return;
    }
    addEdge(edgesAbove, p, q);
  };
  const addEdge = (list: number[], p: number[], q: number[]): void => {
    const a = project(p[0], p[1], p[2]);
    const b = project(q[0], q[1], q[2]);
    list.push(a.x, a.y, a.n, b.x, b.y, b.n);
  };
  const pushTri = (p: number[]): void => {
    let polys = [p];
    for (const pl of planes) {
      const next: number[][] = [];
      for (const t of polys) {
        const c = clipTriangle(t, pl.a, pl.d);
        for (let i = 0; i + 8 < c.length; i += 9) next.push(c.slice(i, i + 9));
      }
      polys = next;
      if (!polys.length) return;
    }
    for (const t of polys) {
      const a = project(t[0], t[1], t[2]);
      const b = project(t[3], t[4], t[5]);
      const c = project(t[6], t[7], t[8]);
      tris.push(a.x, a.y, a.n, b.x, b.y, b.n, c.x, c.y, c.n);
    }
  };

  const instMat = new THREE.Matrix4();
  const worldMat = new THREE.Matrix4();
  v.root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh || (o as unknown as { isLine?: boolean }).isLine) return;
    if (!meshShown(app, mesh, v.root, layerOn)) return;
    if (mesh.userData.countertopMask) return;
    const layer = (mesh.userData as MeshMeta).layer;
    const geom = mesh.geometry as THREE.BufferGeometry;
    const pos = geom?.getAttribute('position') as THREE.BufferAttribute | undefined;
    if (!pos) return;
    const mats = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    if (mats.every((m) => !m || (m.transparent && m.opacity < 0.05) || m.visible === false || m.colorWrite === false)) return;
    // Terrain occludes but its triangulation is not drawn.
    const drawEdges = layer !== 'terrain' && layer !== 'ground';
    const index = geom.getIndex();
    const count = index ? index.count : pos.count;
    const triCount = Math.floor(count / 3);
    if (triCount <= 0) return;
    const world = new Float64Array(count * 3);
    const normals = new Float64Array(triCount * 3);
    const processMatrix = (m: THREE.Matrix4): void => {
      // World positions per triangle corner.
      for (let i = 0; i < count; i++) {
        const vi = index ? index.getX(i) : i;
        wp.fromBufferAttribute(pos, vi).applyMatrix4(m);
        world[i * 3] = wp.x;
        world[i * 3 + 1] = wp.y;
        world[i * 3 + 2] = wp.z;
      }
      for (let t = 0; t < triCount; t++) {
        const o9 = t * 9;
        const ax = world[o9 + 3] - world[o9];
        const ay = world[o9 + 4] - world[o9 + 1];
        const az = world[o9 + 5] - world[o9 + 2];
        const bx = world[o9 + 6] - world[o9];
        const by = world[o9 + 7] - world[o9 + 1];
        const bz = world[o9 + 8] - world[o9 + 2];
        let nx = ay * bz - az * by;
        let ny = az * bx - ax * bz;
        let nz = ax * by - ay * bx;
        const len = Math.hypot(nx, ny, nz);
        if (len > 1e-12) {
          nx /= len;
          ny /= len;
          nz /= len;
        }
        normals[t * 3] = nx;
        normals[t * 3 + 1] = ny;
        normals[t * 3 + 2] = nz;
        const tri = [
          world[o9], world[o9 + 1], world[o9 + 2],
          world[o9 + 3], world[o9 + 4], world[o9 + 5],
          world[o9 + 6], world[o9 + 7], world[o9 + 8],
        ];
        pushTri(tri);
        if (cam.clip) {
          const cut = triangleCut(tri, [cam.clip.normal.x, cam.clip.normal.y, cam.clip.normal.z], cam.clip.constant);
          if (cut && drawEdges) cutWorld.push(...cut);
        }
      }
      if (!drawEdges) return;
      // Edges: shared by two faces at an angle, boundary edges, and silhouettes.
      const vid = new Map<string, number>();
      const idOf = (i: number): number => {
        const k = `${Math.round(world[i * 3] * 64)},${Math.round(world[i * 3 + 1] * 64)},${Math.round(world[i * 3 + 2] * 64)}`;
        let id = vid.get(k);
        if (id === undefined) vid.set(k, (id = vid.size));
        return id;
      };
      const ids = new Int32Array(count);
      for (let i = 0; i < count; i++) ids[i] = idOf(i);
      const edges = new Map<number, { a: number; b: number; f1: number; f2: number; n: number }>();
      for (let t = 0; t < triCount; t++) {
        for (let k = 0; k < 3; k++) {
          const ia = t * 3 + k;
          const ib = t * 3 + ((k + 1) % 3);
          const va = ids[ia];
          const vb = ids[ib];
          if (va === vb) continue;
          const key = va < vb ? va * 67108864 + vb : vb * 67108864 + va;
          const e = edges.get(key);
          if (!e) edges.set(key, { a: ia, b: ib, f1: t, f2: -1, n: 1 });
          else {
            if (e.n === 1) e.f2 = t;
            e.n += 1;
          }
        }
      }
      const facing = (t: number, at: number): number => {
        const nx = normals[t * 3];
        const ny = normals[t * 3 + 1];
        const nz = normals[t * 3 + 2];
        if (persp) return nx * (world[at * 3] - eye.x) + ny * (world[at * 3 + 1] - eye.y) + nz * (world[at * 3 + 2] - eye.z);
        return nx * cam.forward.x + ny * cam.forward.y + nz * cam.forward.z;
      };
      for (const e of edges.values()) {
        let draw = e.n !== 2;
        if (!draw) {
          const c = normals[e.f1 * 3] * normals[e.f2 * 3] + normals[e.f1 * 3 + 1] * normals[e.f2 * 3 + 1] + normals[e.f1 * 3 + 2] * normals[e.f2 * 3 + 2];
          if (c < thresholdCos) draw = true;
          else if (facing(e.f1, e.a) < 0 !== facing(e.f2, e.a) < 0) draw = true; // silhouette of a curved surface
        }
        if (!draw) continue;
        pushEdge([world[e.a * 3], world[e.a * 3 + 1], world[e.a * 3 + 2]], [world[e.b * 3], world[e.b * 3 + 1], world[e.b * 3 + 2]]);
      }
    };
    const inst = mesh as THREE.InstancedMesh;
    if (inst.isInstancedMesh) {
      for (let i = 0; i < inst.count; i++) {
        inst.getMatrixAt(i, instMat);
        worldMat.multiplyMatrices(mesh.matrixWorld, instMat);
        processMatrix(worldMat);
      }
    } else {
      processMatrix(mesh.matrixWorld);
    }
  });

  // The window to resolve.
  let win = opts.window;
  if (!win) {
    const all: number[] = [];
    for (let i = 0; i + 2 < edgesAbove.length; i += 3) all.push(edgesAbove[i], edgesAbove[i + 1]);
    for (let i = 0; i + 2 < edgesBelow.length; i += 3) all.push(edgesBelow[i], edgesBelow[i + 1]);
    const b = segBounds(all);
    win = b ?? [-1, -1, 1, 1];
  }
  const pad = Math.max(win[2] - win[0], win[3] - win[1]) * 0.01 + (persp ? 0.001 : 1);
  const window: [number, number, number, number] = [win[0] - pad, win[1] - pad, win[2] + pad, win[3] + pad];
  const { sets } = hiddenLineSets(tris, [edgesAbove, edgesBelow], { window, perspective: persp, tolerance: persp ? 0.75 : undefined });
  const aboveSegs = sets[0];
  const below = sets[1];
  const cut: number[] = [];
  for (let i = 0; i + 5 < cutWorld.length; i += 6) {
    let p = [cutWorld[i], cutWorld[i + 1], cutWorld[i + 2]];
    let q = [cutWorld[i + 3], cutWorld[i + 4], cutWorld[i + 5]];
    let clipped = false;
    if (persp) {
      // Clip perspective cut segments against the near plane so points behind the camera do not invert.
      for (const pl of planes) {
        const sa = pl.a[0] * p[0] + pl.a[1] * p[1] + pl.a[2] * p[2] + pl.d;
        const sb = pl.a[0] * q[0] + pl.a[1] * q[1] + pl.a[2] * q[2] + pl.d;
        if (sa < -1e-6 && sb < -1e-6) {
          clipped = true;
          break;
        }
        if (sa < -1e-6 || sb < -1e-6) {
          const t = sa / (sa - sb);
          const mid = [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t];
          if (sa < -1e-6) p = mid;
          else q = mid;
        }
      }
    }
    if (clipped) continue;
    const a = project(p[0], p[1], p[2]);
    const b = project(q[0], q[1], q[2]);
    cut.push(a.x, a.y, b.x, b.y);
  }
  const cutSegs = mergeSegments(cut);
  const bounds = segBounds([...aboveSegs, ...below, ...cutSegs]);
  let gradeLine: [number, number, number] | null = null;
  if (horizontal && bounds) {
    const g = viewPoint(cam, { x: 0, y: grade, z: 0 }).y;
    if (g > bounds[1] - 1 && g < bounds[3]) gradeLine = [g, bounds[0] - 24, bounds[2] + 24];
  }
  return { segs: aboveSegs, below, cut: cutSegs, grade: gradeLine, bounds, perspective: persp };
}
