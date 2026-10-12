// Texture images for 3D export: JPEG for opaque colour maps in glTF, one
// image for textures with identical pixels, and image files (with a UV
// transform) for OBJ and COLLADA archives.

import * as THREE from 'three';
import { texturesOf } from './scene-export';

type Img = CanvasImageSource & { width?: number; height?: number; naturalWidth?: number; naturalHeight?: number };

function imageSize(img: Img): { w: number; h: number } {
  const w = (img as HTMLImageElement).naturalWidth || (img.width as number) || 0;
  const h = (img as HTMLImageElement).naturalHeight || (img.height as number) || 0;
  return { w, h };
}

/** An image drawn on a canvas no larger than `max` px (null when it cannot be read). */
function toCanvas(img: Img, max: number): HTMLCanvasElement | null {
  if (typeof document === 'undefined') return null;
  const { w, h } = imageSize(img);
  if (!w || !h) return null;
  const k = Math.min(1, max / Math.max(w, h));
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w * k));
  c.height = Math.max(1, Math.round(h * k));
  const ctx = c.getContext('2d');
  if (!ctx) return null;
  try {
    ctx.drawImage(img, 0, 0, c.width, c.height);
  } catch {
    return null;
  }
  return c;
}

const hashes = new WeakMap<object, string | null>();

/** A hash of an image's pixels (null when they cannot be read). */
export function imageHash(img: unknown): string | null {
  if (!img || typeof img !== 'object') return null;
  if (hashes.has(img)) return hashes.get(img) ?? null;
  let out: string | null = null;
  try {
    const c = toCanvas(img as Img, 2048);
    const data = c?.getContext('2d')?.getImageData(0, 0, c.width, c.height).data;
    if (c && data) {
      const u = new Uint32Array(data.buffer, data.byteOffset, data.byteLength >> 2);
      let h1 = 2166136261;
      let h2 = 0x9747b28c;
      for (let i = 0; i < u.length; i++) {
        h1 = Math.imul(h1 ^ u[i], 16777619);
        h2 = Math.imul(h2 ^ u[i], 0x5bd1e995) ^ (h2 >>> 13);
      }
      out = `${c.width}x${c.height}:${(h1 >>> 0).toString(36)}${(h2 >>> 0).toString(36)}`;
    }
  } catch {
    out = null; // tainted (cross-origin) or unreadable
  }
  hashes.set(img, out);
  return out;
}

/**
 * Prepare the materials' textures for GLTFExporter: opaque maps are written
 * as JPEG (PNG keeps transparency), and textures with identical pixels use
 * one image. Returns a function that restores the textures.
 */
export function prepareGltfTextures(materials: Iterable<THREE.Material>): () => void {
  const restore: (() => void)[] = [];
  const canonical = new Map<string, unknown>();
  const done = new Set<THREE.Texture>();
  for (const m of materials) {
    const alpha = m.transparent || m.alphaTest > 0;
    for (const { slot, texture } of texturesOf(m)) {
      if (done.has(texture)) {
        // Used by a transparent material too: keep PNG.
        if ((alpha || slot === 'alphaMap') && texture.userData.mimeType === 'image/jpeg' && texture.userData.__exportMime) texture.userData.mimeType = 'image/png';
        continue;
      }
      done.add(texture);
      const img = texture.image as unknown;
      if (!img || (img as { data?: unknown }).data) continue; // DataTextures are written as they are
      if (texture.userData.mimeType === undefined) {
        texture.userData.mimeType = alpha || slot === 'alphaMap' ? 'image/png' : 'image/jpeg';
        texture.userData.__exportMime = true;
        restore.push(() => {
          delete texture.userData.mimeType;
          delete texture.userData.__exportMime;
        });
      }
      const h = imageHash(img);
      if (!h) continue;
      const c = canonical.get(h);
      if (c && c !== img) {
        texture.image = c;
        restore.push(() => (texture.image = img));
      } else if (!c) canonical.set(h, img);
    }
  }
  return () => {
    for (let i = restore.length - 1; i >= 0; i--) restore[i]();
  };
}

function canvasBytes(c: HTMLCanvasElement, mime: string): Promise<Uint8Array> {
  return new Promise((resolve, reject) =>
    c.toBlob(
      (b) => {
        if (!b) {
          reject(new Error('A texture could not be encoded.'));
          return;
        }
        b.arrayBuffer().then((buf) => resolve(new Uint8Array(buf)), reject);
      },
      mime,
      0.88,
    ),
  );
}

/** A diffuse texture written as a file, with the transform its UVs need. */
export interface TextureFile {
  /** Path inside the archive, e.g. "textures/floor-oak.jpg". */
  path: string;
  /** uv' = matrix × (u, v, 1), v up (OBJ/COLLADA convention). */
  matrix: THREE.Matrix3;
}

/**
 * Image files for the colour maps of `materials` (JPEG unless the material
 * is transparent), at most `max` px. Files with identical pixels are shared.
 */
export async function textureFiles(materials: Iterable<THREE.Material>, max = 1024): Promise<{ byMaterial: Map<THREE.Material, TextureFile>; files: Record<string, Uint8Array> }> {
  const byMaterial = new Map<THREE.Material, TextureFile>();
  const files: Record<string, Uint8Array> = {};
  const byHash = new Map<string, string>();
  const used = new Set<string>();
  const jobs: Promise<void>[] = [];
  const failed = new Set<string>();
  for (const m of materials) {
    const map = (m as THREE.MeshStandardMaterial).map;
    if (!map?.image || (map.image as { data?: unknown }).data) continue;
    const alpha = m.transparent || m.alphaTest > 0;
    const ext = alpha ? 'png' : 'jpg';
    const key = `${imageHash(map.image) ?? map.uuid}.${ext}`;
    let path = byHash.get(key);
    if (!path) {
      const c = toCanvas(map.image as Img, max);
      if (!c) continue;
      const base = (m.name || map.name || 'texture').replace(/[^\w.-]+/g, '_').replace(/^_+|_+$/g, '') || 'texture';
      let name = base;
      for (let i = 2; used.has(name); i++) name = `${base}_${i}`;
      used.add(name);
      const p = `textures/${name}.${ext}`;
      path = p;
      // Encode all images at once (toBlob is slow to call back one by one).
      jobs.push(
        canvasBytes(c, alpha ? 'image/png' : 'image/jpeg').then(
          (bytes) => void (files[p] = bytes),
          () => void failed.add(p),
        ),
      );
      byHash.set(key, path);
    }
    map.updateMatrix();
    const matrix = map.matrix.clone();
    // Images are written top row first; with flipY off the texture's v runs down.
    if (!map.flipY) matrix.premultiply(new THREE.Matrix3().set(1, 0, 0, 0, -1, 1, 0, 0, 1));
    byMaterial.set(m, { path, matrix });
  }
  await Promise.all(jobs);
  for (const [m, t] of byMaterial) if (failed.has(t.path)) byMaterial.delete(m);
  return { byMaterial, files };
}
