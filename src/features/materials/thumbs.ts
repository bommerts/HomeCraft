// Material swatches for the Materials panel and dialogs: a patch of the
// material at real-world scale (its texture tiled by MaterialDef.tile and
// multiplied by its tint), with a little shading so metals, gloss, glass and
// glowing materials read at a glance. Rendered lazily in idle time and
// cached as data URLs.

import type { MaterialDef } from '../../core/registry';
import { hasGenerator } from './generators';
import { textureCanvas, textureCanvasAsync } from './texgen';

type Done = (url: string) => void;

/** Resolution of the texture tile a swatch is drawn from. */
const SWATCH_TILE = 192;

const MAX_SWATCH_CACHE = 512;
const MAX_ASSET_IMAGES = 64;

const cache = new Map<string, string>();
const waiting = new Map<string, Done[]>();
const queue: { key: string; def: MaterialDef; size: number; image: HTMLImageElement | null; tex?: HTMLCanvasElement | null }[] = [];
let scheduled = false;

/** Image data for imported textures ("asset:<id>"), supplied by the feature. */
let assetSource: (id: string) => string | null = () => null;
export function setAssetSource(fn: (id: string) => string | null): void {
  assetSource = fn;
}

const assetImages = new Map<string, HTMLImageElement>();

function assetImage(id: string): HTMLImageElement | null {
  const url = assetSource(id);
  if (!url) return null;
  let img = assetImages.get(url);
  if (img) {
    assetImages.delete(url);
    assetImages.set(url, img);
  } else {
    if (assetImages.size >= MAX_ASSET_IMAGES) {
      const oldest = assetImages.keys().next().value;
      if (oldest !== undefined) assetImages.delete(oldest);
    }
    img = new Image();
    img.src = url;
    assetImages.set(url, img);
  }
  return img;
}

function keyOf(def: MaterialDef, size: number): string {
  const asset = def.texture?.startsWith('asset:') ? (assetSource(def.texture.slice(6)) ?? '').length : 0;
  return `${size}|${asset}|${JSON.stringify(def)}`;
}

/** Real-world width (inches) a swatch shows. */
export function swatchSpan(def: MaterialDef): number {
  if (!def.texture) return 24;
  const t = Math.max(def.tile?.[0] ?? 48, def.tile?.[1] ?? 48);
  return Math.min(60, t <= 6 ? t : t <= 30 ? t * 1.5 : t * 0.75);
}

/**
 * A swatch for a material: returns the data URL at once when cached,
 * otherwise null and calls `done` when it has been rendered.
 */
export function swatchURL(def: MaterialDef, size: number, done: Done, urgent = false): string | null {
  const key = keyOf(def, size);
  const hit = cache.get(key);
  if (hit !== undefined) return hit;
  const list = waiting.get(key);
  if (list) {
    list.push(done);
    if (urgent) {
      const i = queue.findIndex((q) => q.key === key);
      if (i > 0) queue.unshift(...queue.splice(i, 1));
    }
    return null;
  }
  waiting.set(key, [done]);
  const image = def.texture?.startsWith('asset:') ? assetImage(def.texture.slice(6)) : null;
  const job = { key, def, size, image };
  if (urgent) queue.unshift(job);
  else queue.push(job);
  schedule();
  return null;
}

/** Work through the queue in short time slices so the UI stays responsive. */
function schedule(): void {
  if (scheduled) return;
  scheduled = true;
  const run = (): void => {
    scheduled = false;
    const start = performance.now();
    while (queue.length) {
      const job = queue[0];
      if (job.image && !(job.image.complete && job.image.naturalWidth > 0)) {
        if (job.image.complete) {
          // Broken image: fall back to solid/procedural swatch so waiters are flushed.
          job.image = null;
        } else {
          // Wait for an imported image to load or fail, then carry on.
          queue.shift();
          const img = job.image;
          const resume = (ok: boolean): void => {
            if (!ok) job.image = null;
            queue.push(job);
            schedule();
          };
          img.addEventListener('load', () => resume(true), { once: true });
          img.addEventListener('error', () => resume(false), { once: true });
          continue;
        }
      }
      const gen = job.def.texture && hasGenerator(job.def.texture) ? job.def.texture : null;
      if (gen && job.tex === undefined) {
        // The pattern tile is made in the background (texture worker), then the swatch.
        queue.shift();
        job.tex = null;
        void textureCanvasAsync(gen, job.def.textureParams ?? {}, SWATCH_TILE).then((c) => {
          job.tex = c;
          queue.push(job);
          schedule();
        });
        continue;
      }
      queue.shift();
      let url = '';
      try {
        url = renderSwatch(job.def, job.size, job.image, job.tex).toDataURL();
      } catch (err) {
        console.error('Material swatch failed', job.def.id, err);
      }
      if (cache.size >= MAX_SWATCH_CACHE) {
        const oldest = cache.keys().next().value;
        if (oldest !== undefined) cache.delete(oldest);
      }
      cache.set(job.key, url);
      const cbs = waiting.get(job.key) ?? [];
      waiting.delete(job.key);
      for (const cb of cbs) cb(url);
      if (performance.now() - start > 10) break;
    }
    if (queue.length) schedule();
  };
  window.setTimeout(run, 4);
}

/** Draw a swatch now (size in CSS px; drawn at 2x). `tex` is the pattern tile when already made. */
export function renderSwatch(def: MaterialDef, size: number, image: HTMLImageElement | null = null, tex?: HTMLCanvasElement | null): HTMLCanvasElement {
  const px = Math.round(size * 2);
  const c = document.createElement('canvas');
  c.width = px;
  c.height = px;
  const g = c.getContext('2d')!;
  const opacity = def.opacity ?? 1;
  if (opacity < 1) {
    // Checkerboard behind transparent materials.
    const s = px / 6;
    for (let j = 0; j < 6; j++) for (let i = 0; i < 6; i++) {
      g.fillStyle = (i + j) % 2 ? '#d9d9d9' : '#f4f4f4';
      g.fillRect(i * s, j * s, s, s);
    }
  }
  g.save();
  g.globalAlpha = opacity < 1 ? Math.max(0.35, opacity) : 1;
  let src: CanvasImageSource | null = null;
  let srcW = 0;
  let srcH = 0;
  if (def.texture) {
    if (def.texture.startsWith('asset:')) {
      if (image && image.complete && image.naturalWidth > 0) {
        src = image;
        srcW = image.naturalWidth;
        srcH = image.naturalHeight;
      }
    } else {
      const t = tex ?? textureCanvas(def.texture, def.textureParams ?? {}, SWATCH_TILE);
      if (t) {
        src = t;
        srcW = t.width;
        srcH = t.height;
      }
    }
  }
  if (src) {
    const span = swatchSpan(def);
    const tile = def.tile ?? [48, 48];
    const pat = g.createPattern(src, 'repeat');
    if (pat) {
      // The texture origin at the X/Y Position (Y up on the surface, so up the swatch).
      const off = def.offset ?? [0, 0];
      pat.setTransform(
        new DOMMatrix()
          .translate((px * off[0]) / span, (-px * off[1]) / span)
          .rotate(-(def.angle ?? 0))
          .scale((px * tile[0]) / span / srcW, (px * tile[1]) / span / srcH),
      );
      g.fillStyle = pat;
      g.imageSmoothingQuality = 'high';
      g.fillRect(0, 0, px, px);
    }
    const tint = def.tint ?? def.color;
    if (!/^#f{6}$/i.test(tint)) {
      g.globalCompositeOperation = 'multiply';
      g.fillStyle = tint;
      g.fillRect(0, 0, px, px);
      g.globalCompositeOperation = 'source-over';
    }
  } else {
    g.fillStyle = def.color;
    g.fillRect(0, 0, px, px);
  }
  g.restore();
  shade(g, def, px);
  return c;
}

/** Lighting cues: a soft top-left light, a sheen for glossy and metallic materials, a glow for lights. */
function shade(g: CanvasRenderingContext2D, def: MaterialDef, px: number): void {
  const metal = def.metalness ?? 0;
  const rough = def.roughness ?? 0.85;
  const light = g.createLinearGradient(0, 0, px, px);
  light.addColorStop(0, 'rgba(255,255,255,0.10)');
  light.addColorStop(0.55, 'rgba(255,255,255,0)');
  light.addColorStop(1, 'rgba(0,0,0,0.10)');
  g.fillStyle = light;
  g.fillRect(0, 0, px, px);
  const gloss = Math.max(0, 1 - rough / 0.6) * 0.5 + metal * 0.35;
  if (gloss > 0.05) {
    const sheen = g.createLinearGradient(0, px * 0.15, px, px * 0.65);
    sheen.addColorStop(0, 'rgba(255,255,255,0)');
    sheen.addColorStop(0.42, `rgba(255,255,255,${(0.32 * gloss).toFixed(3)})`);
    sheen.addColorStop(0.5, `rgba(255,255,255,${(0.5 * gloss).toFixed(3)})`);
    sheen.addColorStop(0.62, 'rgba(255,255,255,0)');
    g.fillStyle = sheen;
    g.fillRect(0, 0, px, px);
  }
  if (def.emissive && (def.emissiveIntensity ?? 1) > 0.5) {
    const glow = g.createRadialGradient(px / 2, px / 2, px * 0.05, px / 2, px / 2, px * 0.7);
    glow.addColorStop(0, 'rgba(255,255,240,0.85)');
    glow.addColorStop(1, 'rgba(255,240,200,0)');
    g.fillStyle = glow;
    g.fillRect(0, 0, px, px);
  }
}
