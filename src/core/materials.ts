// Material resolution for the 3D view: turns registered MaterialDefs into
// cached three.js materials, with textures from registered procedural
// generators or user-imported images (plan.textures, "asset:<id>").
// Meshes carry world-space UVs in inches, so a texture's repeat is 1/tile.
//
// Also registers the small starter library the core builders use; the
// Materials feature adds the full catalog.

import * as THREE from 'three';
import { getApp } from './app';
import { materialDefs, registerMaterial, registerTextureGenerator, textureGenerators, type MaterialDef } from './registry';
import type { TextureAsset } from './model';

const MAX_CANVAS_CACHE = 128;
const cache = new Map<string, THREE.Material>();
const canvasCache = new Map<string, HTMLCanvasElement>();
const assetImages = new Map<string, HTMLImageElement>();
const assetWaiters = new Map<string, Set<THREE.Texture>>();
const disposedTextures = new WeakSet<THREE.Texture>();
const listeners: (() => void)[] = [];
let lastAssets: { id: string; width: number; height: number; dataUrl: string }[] = [];

function getCachedCanvas(key: string): HTMLCanvasElement | undefined {
  const c = canvasCache.get(key);
  if (!c) return undefined;
  canvasCache.delete(key);
  canvasCache.set(key, c);
  return c;
}

function setCachedCanvas(key: string, canvas: HTMLCanvasElement): void {
  canvasCache.delete(key);
  canvasCache.set(key, canvas);
  while (canvasCache.size > MAX_CANVAS_CACHE) {
    const oldest = canvasCache.keys().next().value;
    if (oldest === undefined) break;
    canvasCache.delete(oldest);
  }
}

/** Called when cached materials were thrown away (e.g. a texture finished loading); the 3D view rebuilds. */
export function onMaterialsChanged(fn: () => void): void {
  listeners.push(fn);
}

/** Drop every cached material (they are rebuilt on next use) and notify listeners. */
export function invalidateMaterials(): void {
  for (const m of cache.values()) disposeMaterial(m);
  cache.clear();
  for (const fn of listeners) fn();
}

materialDefs.onChange(() => invalidateMaterials());
textureGenerators.onChange(() => {
  canvasCache.clear();
  invalidateMaterials();
});

function disposeMaterial(m: THREE.Material): void {
  const std = m as THREE.MeshStandardMaterial;
  if (std.map) {
    disposedTextures.add(std.map);
    std.map.dispose();
  }
  if (std.bumpMap) {
    disposedTextures.add(std.bumpMap);
    std.bumpMap.dispose();
  }
  m.dispose();
}

function planTextures(): TextureAsset[] {
  try {
    return getApp().store.data.textures ?? [];
  } catch {
    return [];
  }
}

/** Call when plan.textures may have changed; invalidates materials that use imported images. */
export function syncTextureAssets(): void {
  const cur = planTextures();
  if (
    cur.length === lastAssets.length &&
    cur.every((t, i) => {
      const p = lastAssets[i];
      return p.id === t.id && p.width === t.width && p.height === t.height && p.dataUrl === t.dataUrl;
    })
  ) {
    return;
  }
  lastAssets = cur.map((t) => ({ id: t.id, width: t.width, height: t.height, dataUrl: t.dataUrl }));
  assetImages.clear();
  assetWaiters.clear();
  invalidateMaterials();
}

/** The cached three.js material for a material id (falls back to 'default'). */
export function getMaterial(id: string): THREE.Material {
  const hit = cache.get(id);
  if (hit) return hit;
  const def = materialDefs.get(id) ?? materialDefs.get('default') ?? FALLBACK;
  const m = createMaterial(def);
  m.name = def.id;
  cache.set(id, m);
  return m;
}

const FALLBACK: MaterialDef = { id: 'default', name: 'Default', category: 'Basic', color: '#c8c4bc', roughness: 0.9 };

export function materialDef(id: string): MaterialDef | undefined {
  return materialDefs.get(id);
}

function createMaterial(def: MaterialDef): THREE.Material {
  const params: THREE.MeshStandardMaterialParameters = {
    color: new THREE.Color(def.color),
    roughness: def.roughness ?? 0.85,
    metalness: def.metalness ?? 0,
    side: def.doubleSided ? THREE.DoubleSide : THREE.FrontSide,
  };
  if (def.opacity !== undefined && def.opacity < 1) {
    params.transparent = true;
    params.opacity = def.opacity;
    params.depthWrite = false;
  }
  if (def.emissive) {
    params.emissive = new THREE.Color(def.emissive);
    params.emissiveIntensity = def.emissiveIntensity ?? 1;
  }
  const m = def.transmission
    ? new THREE.MeshPhysicalMaterial({ ...params, transmission: def.transmission, thickness: 0.25, ior: 1.5 })
    : new THREE.MeshStandardMaterial(params);
  if (def.texture) applyTexture(m, def);
  if (m.map && def.tint) m.color.set(def.tint);
  return m;
}

function applyTexture(m: THREE.MeshStandardMaterial, def: MaterialDef): void {
  const tex = def.texture!;
  if (tex.startsWith('asset:')) {
    const asset = planTextures().find((t) => t.id === tex.slice(6));
    if (!asset) return;
    const tile: [number, number] = def.tile ?? [asset.width || 48, asset.height || 48];
    let img = assetImages.get(asset.id);
    if (!img) {
      img = new Image();
      const id = asset.id;
      const owned = img;
      img.addEventListener(
        'load',
        () => {
          if (assetImages.get(id) !== owned) return;
          const set = assetWaiters.get(id);
          assetWaiters.delete(id);
          let updated = false;
          if (set) {
            for (const tx of set) {
              if (disposedTextures.has(tx)) continue;
              tx.needsUpdate = true;
              updated = true;
            }
          }
          if (updated) for (const fn of listeners) fn();
        },
        { once: true },
      );
      img.addEventListener(
        'error',
        () => {
          if (assetImages.get(id) === owned) assetWaiters.delete(id);
        },
        { once: true },
      );
      img.src = asset.dataUrl;
      assetImages.set(id, img);
    }
    const t = new THREE.Texture(img);
    configure(t, tile, true, def);
    m.map = t;
    if (img.complete) {
      if (img.naturalWidth > 0) t.needsUpdate = true;
    } else {
      let set = assetWaiters.get(asset.id);
      if (!set) assetWaiters.set(asset.id, (set = new Set()));
      set.add(t);
    }
    return;
  }
  const gen = textureGenerators.get(tex);
  if (!gen) return;
  const params = def.textureParams ?? {};
  const key = `${tex}:${JSON.stringify(params)}`;
  let canvas = getCachedCanvas(key);
  if (!canvas) {
    try {
      canvas = gen.generate(params);
    } catch (err) {
      console.error(`Texture generator ${tex} failed`, err);
      return;
    }
    setCachedCanvas(key, canvas);
  }
  const tile = def.tile ?? [48, 48];
  const t = new THREE.CanvasTexture(canvas);
  configure(t, tile, true, def);
  m.map = t;
  if (def.bump) {
    let height = canvas;
    if (gen.bump) {
      const bumpKey = `bump:${key}`;
      let hc = getCachedCanvas(bumpKey);
      if (!hc) {
        try {
          hc = gen.bump(params);
          setCachedCanvas(bumpKey, hc);
        } catch (err) {
          console.error(`Texture generator ${tex} (bump) failed`, err);
        }
      }
      if (hc) height = hc;
    }
    const b = new THREE.CanvasTexture(height);
    configure(b, tile, false, def);
    m.bumpMap = b;
    m.bumpScale = def.bump;
  }
}

function configure(t: THREE.Texture, tile: [number, number], color: boolean, def?: MaterialDef): void {
  t.wrapS = THREE.RepeatWrapping;
  t.wrapT = THREE.RepeatWrapping;
  t.colorSpace = color ? THREE.SRGBColorSpace : THREE.NoColorSpace;
  t.anisotropy = 8;
  t.repeat.set(1 / Math.max(tile[0], 0.01), 1 / Math.max(tile[1], 0.01));
  // Offset and Angle: the texture origin sits at the X/Y Position (inches) and
  // the texture turns counterclockwise by the Angle. UVs are world inches;
  // three.js rotates them, scales them to tiles, then adds the offset.
  const a = ((def?.angle ?? 0) * Math.PI) / 180;
  if (a) t.rotation = a;
  const [ox, oy] = def?.offset ?? [0, 0];
  if (ox || oy) {
    const c = Math.cos(a);
    const s = Math.sin(a);
    t.offset.set(-(c * ox + s * oy) / Math.max(tile[0], 0.01), -(-s * ox + c * oy) / Math.max(tile[1], 0.01));
  }
}

// ---------------------------------------------------------------------------
// Procedural textures

/** A small deterministic PRNG so generated textures are stable. */
export function seededRandom(seed: number): () => number {
  let s = Math.max(1, Math.floor(seed) % 2147483647);
  return () => {
    s = (s * 16807) % 2147483647;
    return s / 2147483647;
  };
}

function makeCanvas(size = 512): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement('canvas');
  c.width = size;
  c.height = size;
  return [c, c.getContext('2d')!];
}

/** Wood planks running across the tile; params: planks (count), base (0-255 grey level), seed. */
registerTextureGenerator({
  id: 'wood-planks',
  generate(params) {
    const [c, g] = makeCanvas(512);
    const rawPlanks = Math.round(Number(params.planks ?? 16));
    const planks = Number.isFinite(rawPlanks) && rawPlanks > 0 ? Math.min(128, rawPlanks) : 16;
    const ph = c.height / planks;
    const rnd = seededRandom(Number(params.seed ?? 7));
    const tone = Number(params.base ?? 150);
    for (let i = 0; i < planks; i++) {
      const base = tone + rnd() * 30;
      const offset = rnd() * c.width;
      for (const shift of [0, c.width / 2 + rnd() * 120]) {
        const x = (offset + shift) % c.width;
        g.fillStyle = `rgb(${base + 40}, ${base}, ${base - 55})`;
        g.fillRect(x - c.width, i * ph, c.width, ph);
        g.fillRect(x, i * ph, c.width, ph);
      }
      for (let s = 0; s < 18; s++) {
        g.strokeStyle = `rgba(90, 60, 30, ${0.05 + rnd() * 0.08})`;
        g.lineWidth = 1;
        const y = i * ph + rnd() * ph;
        g.beginPath();
        g.moveTo(0, y);
        g.bezierCurveTo(c.width * 0.3, y + rnd() * 4 - 2, c.width * 0.6, y + rnd() * 4 - 2, c.width, y);
        g.stroke();
      }
      g.fillStyle = 'rgba(60, 40, 20, 0.45)';
      g.fillRect(0, i * ph, c.width, 1);
      const jx = rnd() * c.width;
      g.fillRect(jx, i * ph, 1, ph);
    }
    return c;
  },
});

/** Speckled noise (concrete, grass, stucco); params: base, spread, dots, seed, tint ('#rrggbb'). */
registerTextureGenerator({
  id: 'noise',
  generate(params) {
    const [c, g] = makeCanvas(256);
    const rnd = seededRandom(Number(params.seed ?? 11));
    g.fillStyle = String(params.tint ?? '#ffffff');
    g.fillRect(0, 0, c.width, c.height);
    const rawDots = Math.round(Number(params.dots ?? 5000));
    const dots = Number.isFinite(rawDots) ? Math.max(0, Math.min(50000, rawDots)) : 5000;
    const spread = Number(params.spread ?? 0.18);
    for (let i = 0; i < dots; i++) {
      const v = rnd();
      const dark = v < 0.5;
      g.fillStyle = dark ? `rgba(0,0,0,${rnd() * spread})` : `rgba(255,255,255,${rnd() * spread})`;
      const s = 1 + rnd() * 2.5;
      g.fillRect(rnd() * c.width, rnd() * c.height, s, s);
    }
    return c;
  },
});

// ---------------------------------------------------------------------------
// Starter library (ids used by core builders)

const starter: MaterialDef[] = [
  { id: 'default', name: 'Default Grey', category: 'Basic', color: '#c8c4bc', roughness: 0.9 },
  { id: 'paint-white', name: 'Warm White Paint', category: 'Paint', color: '#efe9de', roughness: 0.92 },
  { id: 'paint-ceiling', name: 'Ceiling White', category: 'Paint', color: '#fbfbf8', roughness: 1, emissive: '#4a4945', emissiveIntensity: 0.35 },
  { id: 'trim-white', name: 'Trim White (Semi-Gloss)', category: 'Trim', color: '#fbfaf6', roughness: 0.55 },
  { id: 'window-frame-white', name: 'Window Frame White', category: 'Windows', color: '#f4f4f2', roughness: 0.5 },
  { id: 'door-wood', name: 'Stained Wood Door', category: 'Doors', color: '#9b7650', roughness: 0.7 },
  { id: 'metal-brushed', name: 'Brushed Nickel', category: 'Metal', color: '#b8b2a6', roughness: 0.3, metalness: 0.9 },
  { id: 'glass-clear', name: 'Clear Glass', category: 'Glass', color: '#bfe3f5', roughness: 0.05, metalness: 0.1, opacity: 0.28, doubleSided: true },
  { id: 'floor-oak', name: 'Oak Plank Flooring', category: 'Flooring/Wood', color: '#ffffff', roughness: 0.75, texture: 'wood-planks', tile: [96, 96] },
  { id: 'concrete', name: 'Concrete', category: 'Masonry', color: '#b9b5ad', roughness: 0.95, texture: 'noise', textureParams: { spread: 0.12 }, tile: [48, 48], bump: 0.4 },
  { id: 'ground-grass', name: 'Lawn', category: 'Site', color: '#7d9a5a', roughness: 1, texture: 'noise', textureParams: { spread: 0.25, dots: 9000, seed: 3 }, tile: [72, 72] },
  { id: 'floor-structure', name: 'Floor Framing', category: 'Framing', color: '#d9cfbf', roughness: 0.95 },
];
for (const m of starter) registerMaterial(m);
