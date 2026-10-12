// Rendering 3D views for layout sheets: from a captured camera pose or a
// saved camera (plan.cameras), at print resolution, into a JPEG data URL.
// Uses the app's renderer and scene off-screen and restores them afterwards.
// Renders show every floor whose layers are on, whatever floor the plan is on.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { MeshMeta } from '../../core/registry';
import type { SavedCamera } from '../../core/shared';
import type { CameraPose } from './model';

/** Pixels per paper inch for rendered 3D views, and the size caps (renders live in memory only). */
const DPI = 150;
const MAX_SIDE = 3000;
const MAX_PIXELS = 4_000_000;

/** Pixel size to render a frame of w × h paper inches at. */
export function renderSize(wIn: number, hIn: number): { w: number; h: number } {
  let k = DPI;
  k = Math.min(k, MAX_SIDE / Math.max(wIn, hIn, 0.1));
  k = Math.min(k, Math.sqrt(MAX_PIXELS / Math.max(wIn * hIn, 0.01)));
  return { w: Math.max(16, Math.round(wIn * k)), h: Math.max(16, Math.round(hIn * k)) };
}

/** The 3D view's current camera as a pose. */
export function currentPose(app: App): CameraPose {
  const v = app.view3d;
  const cam = v.camera;
  const pos = cam.position;
  let target: THREE.Vector3;
  if (v.mode === 'walk') {
    const dir = new THREE.Vector3();
    cam.getWorldDirection(dir);
    target = pos.clone().addScaledVector(dir, 120);
  } else target = v.orbit.target.clone();
  const ortho = cam as THREE.OrthographicCamera;
  if (ortho.isOrthographicCamera) {
    return { kind: 'orthographic', position: { x: pos.x, y: pos.y, z: pos.z }, target: { x: target.x, y: target.y, z: target.z }, fov: (ortho.top - ortho.bottom) / (ortho.zoom || 1) };
  }
  return { kind: 'perspective', position: { x: pos.x, y: pos.y, z: pos.z }, target: { x: target.x, y: target.y, z: target.z }, fov: (cam as THREE.PerspectiveCamera).fov || 55 };
}

/**
 * A pleasant exterior perspective of the whole house for a frame aspect.
 * `side` picks the corner: front-left (default) or rear-right.
 */
export function framedPose(app: App, aspect: number, side: 'front' | 'rear' = 'front'): CameraPose {
  const v = app.view3d;
  v.ensureBuilt();
  const fov = 35;
  if (v.bounds.isEmpty()) return { kind: 'perspective', position: { x: -300, y: 500, z: 900 }, target: { x: 0, y: 0, z: 0 }, fov };
  const box = v.bounds;
  const corners: THREE.Vector3[] = [];
  for (const x of [box.min.x, box.max.x]) for (const y of [box.min.y, box.max.y]) for (const z of [box.min.z, box.max.z]) corners.push(new THREE.Vector3(x, y, z));
  const dir = (side === 'front' ? new THREE.Vector3(-0.62, 0.34, 1.0) : new THREE.Vector3(0.62, 0.34, -1.0)).normalize();
  const f = dir.clone().negate();
  const right = new THREE.Vector3().crossVectors(f, new THREE.Vector3(0, 1, 0)).normalize();
  const up = new THREE.Vector3().crossVectors(right, f).normalize();
  const tanV = Math.tan(THREE.MathUtils.degToRad(fov) / 2) * 0.9;
  const tanH = tanV * aspect;
  const target = box.getCenter(new THREE.Vector3());
  const size = box.getSize(new THREE.Vector3());
  /** Projected extents of the corners from a camera at target + dir * d (null if a corner is behind it). */
  const extents = (d: number): { x0: number; x1: number; y0: number; y1: number; z: number } | null => {
    const pos = target.clone().addScaledVector(dir, d);
    let x0 = Infinity;
    let x1 = -Infinity;
    let y0 = Infinity;
    let y1 = -Infinity;
    let zs = 0;
    for (const c of corners) {
      const q = c.clone().sub(pos);
      const z = q.dot(f);
      if (z <= 1) return null;
      const x = q.dot(right) / z;
      const y = q.dot(up) / z;
      x0 = Math.min(x0, x);
      x1 = Math.max(x1, x);
      y0 = Math.min(y0, y);
      y1 = Math.max(y1, y);
      zs += z;
    }
    return { x0, x1, y0, y1, z: zs / corners.length };
  };
  const fits = (d: number): boolean => {
    const e = extents(d);
    return !!e && e.x1 - e.x0 <= 2 * tanH && e.y1 - e.y0 <= 2 * tanV;
  };
  let d = 1;
  for (let pass = 0; pass < 3; pass++) {
    let lo = 1;
    let hi = Math.max(size.length(), 240) * 20;
    for (let i = 0; i < 50; i++) {
      const mid = (lo + hi) / 2;
      if (fits(mid)) hi = mid;
      else lo = mid;
    }
    d = hi;
    // Centre the projected house in the frame, then refit.
    const e = extents(d);
    if (!e) break;
    target.addScaledVector(right, ((e.x0 + e.x1) / 2) * e.z).addScaledVector(up, ((e.y0 + e.y1) / 2) * e.z);
  }
  const p = target.clone().addScaledVector(dir, d);
  return { kind: 'perspective', position: { x: p.x, y: p.y, z: p.z }, target: { x: target.x, y: target.y, z: target.z }, fov };
}

export function poseOfCamera(c: SavedCamera): CameraPose {
  return { kind: c.kind, position: { ...c.position }, target: { ...c.target }, fov: c.fov };
}

/** Render a pose (optionally with a saved camera's section clip) to a JPEG data URL. */
export function renderPose(app: App, pose: CameraPose, width: number, height: number, clip?: SavedCamera['clip']): string {
  const v = app.view3d;
  v.ensureBuilt();
  const r = v.renderer;
  const aspect = width / Math.max(height, 1);
  let cam: THREE.PerspectiveCamera | THREE.OrthographicCamera;
  if (pose.kind === 'orthographic') {
    const h = Math.max(pose.fov, 1) / 2;
    cam = new THREE.OrthographicCamera(-h * aspect, h * aspect, h, -h, 1, 200000);
  } else {
    cam = new THREE.PerspectiveCamera(Math.max(5, Math.min(120, pose.fov || 55)), aspect, 2, 60000);
  }
  cam.position.set(pose.position.x, pose.position.y, pose.position.z);
  cam.up.set(0, 1, 0);
  cam.lookAt(pose.target.x, pose.target.y, pose.target.z);
  cam.updateProjectionMatrix();
  cam.updateMatrixWorld(true);

  const prevSize = r.getSize(new THREE.Vector2());
  const prevRatio = r.getPixelRatio();
  const prevClip = r.clippingPlanes;
  const highlight = v.scene.getObjectByName('selection-highlight');
  const hlVisible = highlight?.visible ?? false;
  if (highlight) highlight.visible = false;
  // Layer visibility only: every floor, ceilings when the camera is inside the building.
  const inside = !v.bounds.isEmpty() && v.bounds.containsPoint(cam.position);
  const changed: [THREE.Object3D, boolean][] = [];
  v.root.traverse((o) => {
    const meta = o.userData as Partial<MeshMeta> & { isLight?: boolean };
    if (meta.isLight || !meta.layer) return;
    const vis = app.isLayerVisible3d(meta.layer) && (meta.layer !== 'ceilings' || inside);
    if (o.visible !== vis) {
      changed.push([o, o.visible]);
      o.visible = vis;
    }
  });
  try {
    if (clip) r.clippingPlanes = [new THREE.Plane(new THREE.Vector3(clip.normal.x, clip.normal.y, clip.normal.z), clip.constant)];
    r.setPixelRatio(1);
    r.setSize(width, height, false);
    r.render(v.scene, cam);
    return r.domElement.toDataURL('image/jpeg', 0.9);
  } finally {
    for (const [o, vis] of changed) o.visible = vis;
    r.clippingPlanes = prevClip;
    if (highlight) highlight.visible = hlVisible;
    r.setPixelRatio(prevRatio);
    if (prevSize.x > 0 && prevSize.y > 0) r.setSize(prevSize.x, prevSize.y);
  }
}

/** Re-encode any image data URL as a JPEG on white (for PDF embedding and logos), limited to maxSide pixels. */
export function toJpegDataUrl(src: string, maxSide = 2400, quality = 0.9): Promise<{ url: string; w: number; h: number }> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const k = Math.min(1, maxSide / Math.max(img.naturalWidth, img.naturalHeight, 1));
      const w = Math.max(1, Math.round(img.naturalWidth * k));
      const h = Math.max(1, Math.round(img.naturalHeight * k));
      const c = document.createElement('canvas');
      c.width = w;
      c.height = h;
      const g = c.getContext('2d');
      if (!g) {
        reject(new Error('Canvas is not available'));
        return;
      }
      g.fillStyle = '#ffffff';
      g.fillRect(0, 0, w, h);
      g.drawImage(img, 0, 0, w, h);
      resolve({ url: c.toDataURL('image/jpeg', quality), w, h });
    };
    img.onerror = () => reject(new Error('That image could not be read.'));
    img.src = src;
  });
}
