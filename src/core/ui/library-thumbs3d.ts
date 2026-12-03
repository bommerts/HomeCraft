// Rendered 3D thumbnails for library objects, like Chief's Library Browser
// [M p.991]: each item's own 3D model (CatalogItem.model) in its default
// materials, seen from the front-right and a little above, on a transparent
// background. One small shared WebGL renderer draws them a few at a time
// (a time budget per slice, so scrolling stays smooth) and caches the
// images; the plan symbol is the fallback when WebGL or a model fails.

import * as THREE from 'three';
import type { PlacedObject } from '../model';
import { getMaterial, onMaterialsChanged } from '../materials';
import type { Vec2 } from '../geometry';
import { catalog, type CatalogItem, type ModelKit } from '../registry';

type Done = (url: string | null) => void;

const cache = new Map<string, string | null>();
const waiting = new Map<string, Done[]>();
const queue: { key: string; item: CatalogItem; size: number }[] = [];
let renderer: THREE.WebGLRenderer | null = null;
let unavailable = false;
let scheduled = false;

/** Thumbnails follow material and catalog changes (a re-registered item draws again). */
onMaterialsChanged(() => cache.clear());
catalog.onChange(() => cache.clear());

function getRenderer(): THREE.WebGLRenderer | null {
  if (renderer || unavailable) return renderer;
  try {
    renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
    renderer.setPixelRatio(1);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.1;
    renderer.setClearColor(0x000000, 0);
    renderer.domElement.addEventListener('webglcontextlost', () => {
      renderer = null;
    });
  } catch (err) {
    console.warn('3D library thumbnails are not available', err);
    unavailable = true;
    renderer = null;
  }
  return renderer;
}

function sampleObject(item: CatalogItem): PlacedObject {
  return {
    id: 'thumb',
    levelId: '',
    catalogId: item.id,
    x: 0,
    y: 0,
    rotation: 0,
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: item.elevation ?? 0,
    props: item.defaultProps ? (JSON.parse(JSON.stringify(item.defaultProps)) as Record<string, unknown>) : undefined,
  };
}

/** The same primitives as the plan's ModelKit (core/catalog.ts), with the item's default materials. */
function kitFor(item: CatalogItem): ModelKit {
  const mat = (slot: string): THREE.Material => getMaterial(item.slots?.[slot] ?? 'default');
  const part = (geo: THREE.BufferGeometry, slot: string): THREE.Mesh => new THREE.Mesh(geo, mat(slot));
  return {
    THREE,
    mat,
    box(w, h, d, x, y, z, slot) {
      const m = part(new THREE.BoxGeometry(Math.max(w, 0.01), Math.max(h, 0.01), Math.max(d, 0.01)), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    cylinder(rTop, rBottom, h, x, y, z, slot, segments = 24) {
      const m = part(new THREE.CylinderGeometry(rTop, rBottom, Math.max(h, 0.01), segments), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    sphere(r, x, y, z, slot) {
      const m = part(new THREE.SphereGeometry(r, 20, 14), slot);
      m.position.set(x, y, z);
      return m;
    },
    extrude(outline: Vec2[], depth, z, slot) {
      const shape = new THREE.Shape(outline.map((p) => new THREE.Vector2(p.x, p.y)));
      const geo = new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: false });
      geo.translate(0, 0, z);
      return part(geo, slot);
    },
    lathe(profile: Vec2[], slot, segments = 32) {
      return part(new THREE.LatheGeometry(profile.map((p) => new THREE.Vector2(p.x, p.y)), segments), slot);
    },
    group(...children) {
      const g = new THREE.Group();
      for (const c of children) g.add(c);
      return g;
    },
  };
}

/** Camera direction for library previews: front (+Z) to the right (+X) and above. */
export const THUMB_VIEW = new THREE.Vector3(0.62, 0.48, 1).normalize();

function draw(item: CatalogItem, size: number): string | null {
  const r = getRenderer();
  if (!r) return null;
  const scene = new THREE.Scene();
  scene.add(new THREE.HemisphereLight('#ffffff', '#9a958a', 1.25));
  const sun = new THREE.DirectionalLight('#ffffff', 1.6);
  sun.position.set(0.5, 1, 0.8);
  scene.add(sun);
  let model: THREE.Object3D;
  try {
    model = item.model(sampleObject(item), kitFor(item));
  } catch (err) {
    console.warn(`Library thumbnail: the model of ${item.id} failed`, err);
    return null;
  }
  scene.add(model);
  try {
    model.updateMatrixWorld(true);
    const box = new THREE.Box3().setFromObject(model);
    if (box.isEmpty()) return null;
    const sphere = box.getBoundingSphere(new THREE.Sphere());
    const cam = new THREE.PerspectiveCamera(28, 1, 1, 10000);
    const dist = sphere.radius / Math.sin(((cam.fov / 2) * Math.PI) / 180);
    cam.position.copy(sphere.center).addScaledVector(THUMB_VIEW, dist * 1.04);
    cam.near = Math.max(0.1, dist / 50);
    cam.far = dist * 4 + sphere.radius * 4;
    cam.lookAt(sphere.center);
    cam.updateProjectionMatrix();
    const px = Math.round(size * Math.min(2, Math.max(1, window.devicePixelRatio || 1)));
    r.setSize(px, px, false);
    r.render(scene, cam);
    return r.domElement.toDataURL('image/png');
  } finally {
    model.traverse((o) => {
      const m = o as THREE.Mesh;
      if (m.isMesh && !m.geometry.userData?.shared) m.geometry.dispose();
    });
  }
}

function pump(): void {
  scheduled = false;
  const t0 = performance.now();
  while (queue.length && performance.now() - t0 < 12) {
    const job = queue.shift()!;
    let url: string | null = null;
    try {
      const fresh = catalog.get(job.item.id) ?? job.item;
      url = draw(fresh, job.size);
    } catch (err) {
      console.warn('Library thumbnail failed', job.item.id, err);
    }
    cache.set(job.key, url);
    for (const fn of waiting.get(job.key) ?? []) fn(url);
    waiting.delete(job.key);
  }
  if (queue.length) schedule();
}

function schedule(): void {
  if (scheduled) return;
  scheduled = true;
  // A timer, not an animation frame: thumbnails also fill in while the window is in the background.
  window.setTimeout(pump, 0);
}

/**
 * A 3D thumbnail of a library object: the cached image at once, else null
 * now and `done(url)` once it is drawn (url null when it cannot be drawn).
 */
export function objectThumbnail3d(item: CatalogItem, size: number, done: Done): string | null | undefined {
  const key = `${item.id}:${size}`;
  if (cache.has(key)) return cache.get(key);
  if (unavailable) return null;
  const list = waiting.get(key);
  if (list) list.push(done);
  else {
    waiting.set(key, [done]);
    queue.push({ key, item, size });
    schedule();
  }
  return undefined;
}
