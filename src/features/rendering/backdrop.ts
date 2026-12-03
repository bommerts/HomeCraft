// 3D backdrops (Chief Architect: the camera's BACKDROP panel, File > Import >
// Import Backdrop [M p.1192, 1240]): a picture behind the model, flat (fills
// the view) or spherical (a 360° equirectangular panorama that turns with
// the camera). Spherical images, and Radiance .hdr images in particular,
// also light Physically Based views.
//
// Images are stored with the plan (plan.renderBackdrops, as data URLs) and
// chosen per view (RenderSettings.backdrop = 'image', backdropImage = id).

import * as THREE from 'three';
import type { App } from '../../core/app';
import { newId } from '../../core/model';
import type { BackdropAsset } from './settings';

const cache = new Map<string, { src: string; tex: THREE.Texture | null; loading: boolean }>();
let onLoaded: (() => void) | null = null;

/** Dispose and clear all cached backdrop textures (call when loading a new plan). */
export function clearBackdropCache(): void {
  for (const entry of cache.values()) entry.tex?.dispose();
  cache.clear();
}

/** Called when a backdrop finishes loading (the view re-applies it). */
export function onBackdropLoaded(fn: () => void): void {
  onLoaded = fn;
}

export function backdropsOf(app: App): BackdropAsset[] {
  return app.store.data.renderBackdrops ?? [];
}

export function findBackdrop(app: App, id: string): BackdropAsset | undefined {
  return backdropsOf(app).find((b) => b.id === id);
}

/** The texture for a backdrop (null until it has loaded). */
export function backdropTexture(asset: BackdropAsset | undefined): THREE.Texture | null {
  if (!asset) return null;
  const hit = cache.get(asset.id);
  if (hit && hit.src === asset.src) {
    if (hit.tex) {
      hit.tex.mapping = asset.spherical ? THREE.EquirectangularReflectionMapping : THREE.UVMapping;
    }
    return hit.tex;
  }
  hit?.tex?.dispose();
  const entry = { src: asset.src, tex: null as THREE.Texture | null, loading: true };
  cache.set(asset.id, entry);
  const done = (tex: THREE.Texture): void => {
    if (cache.get(asset.id) !== entry) {
      tex.dispose();
      return;
    }
    tex.mapping = asset.spherical ? THREE.EquirectangularReflectionMapping : THREE.UVMapping;
    tex.name = `backdrop:${asset.name}`;
    entry.tex = tex;
    entry.loading = false;
    onLoaded?.();
  };
  const fail = (err: unknown): void => {
    entry.loading = false;
    console.error('Backdrop image failed to load', err);
  };
  if (asset.hdr) {
    void import('three/examples/jsm/loaders/HDRLoader.js')
      .then(({ HDRLoader }) => new HDRLoader().loadAsync(asset.src))
      .then(done, fail);
  } else {
    new THREE.TextureLoader().load(
      asset.src,
      (tex) => {
        tex.colorSpace = THREE.SRGBColorSpace;
        done(tex);
      },
      undefined,
      fail,
    );
  }
  return null;
}

function readAsDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.onerror = () => reject(r.error);
    r.readAsDataURL(blob);
  });
}

/** File > Import > Import Backdrop: add a picture or .hdr panorama to the plan. Returns its id. */
export async function importBackdrop(app: App): Promise<string | null> {
  const f = await app.files.open([{ name: 'Backdrop images', extensions: ['jpg', 'jpeg', 'png', 'webp', 'hdr'] }], true);
  if (!f?.data) return null;
  const name = f.name.replace(/\.[^.]+$/, '');
  const hdr = /\.hdr$/i.test(f.name);
  const type = hdr ? 'application/octet-stream' : /\.png$/i.test(f.name) ? 'image/png' : /\.webp$/i.test(f.name) ? 'image/webp' : 'image/jpeg';
  const src = await readAsDataUrl(new Blob([f.data], { type }));
  // A 2:1 picture is a 360° panorama.
  let spherical = hdr;
  if (!hdr) {
    try {
      const bmp = await createImageBitmap(new Blob([f.data], { type }));
      spherical = Math.abs(bmp.width / bmp.height - 2) < 0.05;
      bmp.close();
    } catch {
      spherical = false;
    }
  }
  const asset: BackdropAsset = { id: newId('bd'), name, src, spherical, ...(hdr ? { hdr: true } : {}) };
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    d.renderBackdrops = [...(d.renderBackdrops ?? []), asset];
  });
  app.view3d.acceptRevision(before);
  return asset.id;
}

export function setBackdropSpherical(app: App, id: string, spherical: boolean): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    d.renderBackdrops = (d.renderBackdrops ?? []).map((b) => (b.id === id ? { ...b, spherical } : b));
  });
  app.view3d.acceptRevision(before);
}

export function removeBackdrop(app: App, id: string): void {
  cache.get(id)?.tex?.dispose();
  cache.delete(id);
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    d.renderBackdrops = (d.renderBackdrops ?? []).filter((b) => b.id !== id);
  });
  app.view3d.acceptRevision(before);
}
