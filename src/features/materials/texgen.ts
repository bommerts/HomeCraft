// Procedural texture tiles without stalling the page. A tile is handed out
// at once as a canvas holding a quick low-resolution version of the pattern
// (the right colours, a little soft); the full tile is rendered by a small
// pool of Web Workers (texgen.worker.ts) and drawn into the same canvas,
// and the 3D view is told to re-upload it. In built apps finished tiles are
// also kept in IndexedDB, so the next session starts with them. Without
// workers the page renders the tiles itself in idle time.
//
// The core asks for textures synchronously (registerTextureGenerator), so
// this keeps that contract: the canvas exists immediately and fills later.

import { registerTextureGenerator, textureGenerators } from '../../core/registry';
import { generatorList, hasGenerator, renderTile, TILE_PX, type CanvasFactory } from './generators';
import type { Params, Rendered } from './tex';

export interface Tile {
  key: string;
  id: string;
  params: Params;
  size: number;
  color: HTMLCanvasElement;
  /** Height map (3D tiles only). */
  height: HTMLCanvasElement | null;
  ready: boolean;
  waiters: (() => void)[];
}

const domCanvas: CanvasFactory = (size) => {
  const c = document.createElement('canvas');
  c.width = size;
  c.height = size;
  return c;
};

const tiles = new Map<string, Tile>();
const TILE_LIMIT = 260;

export function tileKey(id: string, params: Params, size: number): string {
  return `${id}|${size}|${JSON.stringify(params ?? {})}`;
}

// ---------------------------------------------------------------------------
// Notification (the 3D view re-uploads textures whose canvas filled in)

const readyListeners: ((canvases: Set<HTMLCanvasElement>) => void)[] = [];
let readyBatch = new Set<HTMLCanvasElement>();
let readyScheduled = false;

/** Called (batched per frame) with the canvases that just got their full tile. */
export function onTilesReady(fn: (canvases: Set<HTMLCanvasElement>) => void): void {
  readyListeners.push(fn);
}

function announce(t: Tile): void {
  readyBatch.add(t.color);
  if (t.height) readyBatch.add(t.height);
  if (readyScheduled) return;
  readyScheduled = true;
  const run = (): void => {
    readyScheduled = false;
    const batch = readyBatch;
    readyBatch = new Set();
    for (const fn of readyListeners) {
      try {
        fn(batch);
      } catch (err) {
        console.error(err);
      }
    }
  };
  if (typeof requestAnimationFrame === 'function') requestAnimationFrame(run);
  else setTimeout(run, 16);
}

// ---------------------------------------------------------------------------
// Filling canvases

function putPixels(c: HTMLCanvasElement, size: number, rgba: Uint8ClampedArray): void {
  const g = c.getContext('2d')!;
  const img = g.createImageData(size, size);
  img.data.set(rgba);
  g.putImageData(img, 0, 0);
}

function grayToRgba(gray: Uint8ClampedArray): Uint8ClampedArray {
  const out = new Uint8ClampedArray(gray.length * 4);
  for (let i = 0; i < gray.length; i++) {
    const v = gray[i];
    out[i * 4] = v;
    out[i * 4 + 1] = v;
    out[i * 4 + 2] = v;
    out[i * 4 + 3] = 255;
  }
  return out;
}

function finish(t: Tile): void {
  if (t.ready) return;
  t.ready = true;
  announce(t);
  const w = t.waiters.splice(0);
  for (const fn of w) fn();
}

function fill(t: Tile, rgba: Uint8ClampedArray, height: Uint8ClampedArray | null): void {
  if (t.ready) return;
  putPixels(t.color, t.size, rgba);
  if (t.height && height) putPixels(t.height, t.size, grayToRgba(height));
  finish(t);
  if (t.size === TILE_PX) void persist(t);
}

/** A quick low-resolution version of the pattern while the full tile is made. */
function placeholder(t: Tile): void {
  const q = 24;
  let quick: Rendered | null = null;
  try {
    quick = renderTile(t.id, t.params, q, domCanvas);
  } catch {
    quick = null;
  }
  const g = t.color.getContext('2d')!;
  if (quick) {
    const small = domCanvas(q) as HTMLCanvasElement;
    putPixels(small, q, quick.rgba);
    g.imageSmoothingEnabled = true;
    g.imageSmoothingQuality = 'high';
    g.drawImage(small, 0, 0, t.size, t.size);
  } else {
    g.fillStyle = '#9a9a9a';
    g.fillRect(0, 0, t.size, t.size);
  }
  if (t.height) {
    // Flat until the real height map arrives (no bump rather than a blurry one).
    const h = t.height.getContext('2d')!;
    h.fillStyle = '#808080';
    h.fillRect(0, 0, t.size, t.size);
  }
}

// ---------------------------------------------------------------------------
// Render queue: workers, else idle time on the page

const queue: Tile[] = [];
let workers: { w: Worker; job: Tile | null }[] | null = null;
let workersFailed = typeof Worker === 'undefined';
const inflight = new Map<string, Tile>();

function startWorkers(): void {
  if (workers || workersFailed) return;
  try {
    const n = Math.max(1, Math.min(3, (navigator.hardwareConcurrency || 2) - 1));
    workers = [];
    for (let i = 0; i < n; i++) {
      const w = new Worker(new URL('./texgen.worker.ts', import.meta.url), { type: 'module' });
      const slot = { w, job: null as Tile | null };
      w.onmessage = (e: MessageEvent<{ key: string; rgba?: Uint8ClampedArray; height?: Uint8ClampedArray; error?: string }>) => {
        const t = slot.job;
        slot.job = null;
        if (t) inflight.delete(t.key);
        const m = e.data;
        if (t && m.key === t.key) {
          if (m.rgba) fill(t, m.rgba, m.height ?? null);
          else renderHere(t); // e.g. a canvas-drawn pattern without OffscreenCanvas
        }
        pump();
      };
      w.onerror = (e) => {
        e.preventDefault();
        workersBroke();
      };
      workers.push(slot);
    }
  } catch {
    workersBroke();
  }
}

function workersBroke(): void {
  if (workersFailed) return;
  workersFailed = true;
  for (const s of workers ?? []) {
    if (s.job && !s.job.ready) queue.unshift(s.job);
    s.w.terminate();
  }
  workers = null;
  inflight.clear();
  pump();
}

function renderHere(t: Tile): void {
  if (t.ready) return;
  try {
    const r = renderTile(t.id, t.params, t.size, domCanvas);
    if (r) fill(t, r.rgba, r.height);
    else finish(t);
  } catch (err) {
    console.error(`Texture ${t.id} failed`, err);
    finish(t);
  }
}

let idleScheduled = false;

function pump(): void {
  if (!workersFailed) {
    startWorkers();
    if (workers) {
      for (const slot of workers) {
        if (slot.job) continue;
        const t = nextJob();
        if (!t) return;
        slot.job = t;
        inflight.set(t.key, t);
        slot.w.postMessage({ key: t.key, id: t.id, params: t.params, size: t.size });
      }
      return;
    }
  }
  // No workers: one tile per idle slice.
  if (idleScheduled || !queue.length) return;
  idleScheduled = true;
  const run = (): void => {
    idleScheduled = false;
    const t = nextJob();
    if (t) renderHere(t);
    pump();
  };
  const ric = (globalThis as { requestIdleCallback?: (fn: () => void, o?: { timeout: number }) => void }).requestIdleCallback;
  if (ric) ric(run, { timeout: 200 });
  else setTimeout(run, 8);
}

function nextJob(): Tile | null {
  while (queue.length) {
    const t = queue.shift()!;
    if (!t.ready && !inflight.has(t.key)) return t;
  }
  return null;
}

function enqueue(t: Tile, urgent: boolean): void {
  if (urgent) queue.unshift(t);
  else queue.push(t);
  pump();
}

// ---------------------------------------------------------------------------
// Persistent cache (built apps only: in development the generators change)

const CACHE_ON = !import.meta.env?.DEV && typeof indexedDB !== 'undefined';
const CACHE_LIMIT = 160;
/** The built chunk's name carries a content hash: a new build never reads tiles of an older one. */
const CACHE_VERSION = String(import.meta.url).split(/[\\/]/).pop() ?? 'v1';

let dbPromise: Promise<IDBDatabase | null> | null = null;

function db(): Promise<IDBDatabase | null> {
  if (!CACHE_ON) return Promise.resolve(null);
  dbPromise ??= new Promise((resolve) => {
    try {
      const req = indexedDB.open('house-designer-textures', 1);
      req.onupgradeneeded = () => {
        const store = req.result.createObjectStore('tiles');
        store.createIndex('t', 't');
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => resolve(null);
      req.onblocked = () => resolve(null);
    } catch {
      resolve(null);
    }
  });
  return dbPromise;
}

interface Stored {
  color: Blob;
  height: Blob | null;
  t: number;
}

function toBlob(c: HTMLCanvasElement): Promise<Blob | null> {
  return new Promise((resolve) => c.toBlob((b) => resolve(b), 'image/png'));
}

async function persist(t: Tile): Promise<void> {
  const d = await db();
  if (!d) return;
  try {
    const color = await toBlob(t.color);
    const height = t.height ? await toBlob(t.height) : null;
    if (!color) return;
    const tx = d.transaction('tiles', 'readwrite');
    const store = tx.objectStore('tiles');
    store.put({ color, height, t: Date.now() } satisfies Stored, `${CACHE_VERSION}|${t.key}`);
    const count = store.count();
    count.onsuccess = () => {
      let extra = count.result - CACHE_LIMIT;
      if (extra <= 0) return;
      store.index('t').openCursor().onsuccess = (e) => {
        const cur = (e.target as IDBRequest<IDBCursorWithValue | null>).result;
        if (!cur || extra-- <= 0) return;
        cur.delete();
        cur.continue();
      };
    };
  } catch {
    // Quota or private mode: the cache is only an optimisation.
  }
}

/** Fill a tile from the persistent cache; false when it isn't there. */
async function restore(t: Tile): Promise<boolean> {
  const d = await db();
  if (!d) return false;
  try {
    const rec = await new Promise<Stored | undefined>((resolve) => {
      const req = d.transaction('tiles', 'readonly').objectStore('tiles').get(`${CACHE_VERSION}|${t.key}`);
      req.onsuccess = () => resolve(req.result as Stored | undefined);
      req.onerror = () => resolve(undefined);
    });
    if (!rec || t.ready) return !!rec;
    const draw = async (blob: Blob, c: HTMLCanvasElement): Promise<void> => {
      const bmp = await createImageBitmap(blob);
      const g = c.getContext('2d')!;
      g.clearRect(0, 0, c.width, c.height);
      g.drawImage(bmp, 0, 0, c.width, c.height);
      bmp.close();
    };
    await draw(rec.color, t.color);
    if (t.height && rec.height) await draw(rec.height, t.height);
    finish(t);
    return true;
  } catch {
    return false;
  }
}

// ---------------------------------------------------------------------------
// Public API

function touch(t: Tile): Tile {
  tiles.delete(t.key);
  tiles.set(t.key, t);
  return t;
}

/**
 * A tile of one of our generators, returned at once: the canvas holds a
 * quick version until the full tile arrives (`ready`). 3D tiles (TILE_PX)
 * also have a height map.
 */
export function tile(id: string, params: Params, size: number, urgent = false): Tile {
  const key = tileKey(id, params, size);
  const hit = tiles.get(key);
  if (hit) {
    if (urgent && !hit.ready && !inflight.has(key)) {
      const i = queue.indexOf(hit);
      if (i > 0) queue.unshift(...queue.splice(i, 1));
    }
    return touch(hit);
  }
  const t: Tile = {
    key,
    id,
    params: JSON.parse(JSON.stringify(params ?? {})),
    size,
    color: domCanvas(size) as HTMLCanvasElement,
    height: size === TILE_PX ? (domCanvas(size) as HTMLCanvasElement) : null,
    ready: false,
    waiters: [],
  };
  placeholder(t);
  tiles.set(key, t);
  // Evict old tiles (the core keeps the canvases it uses itself).
  while (tiles.size > TILE_LIMIT) {
    const old = tiles.keys().next().value!;
    const o = tiles.get(old)!;
    tiles.delete(old);
    const i = queue.indexOf(o);
    if (i >= 0) queue.splice(i, 1);
    const waiters = o.waiters.splice(0);
    for (const w of waiters) w();
  }
  if (size === TILE_PX && CACHE_ON) {
    void restore(t).then((ok) => {
      if (tiles.get(t.key) !== t) return;
      if (!ok && !t.ready) enqueue(t, urgent);
    });
  } else enqueue(t, urgent);
  return t;
}

/** The finished tile canvas, rendered here and now if needed (one-off previews). */
export function textureCanvas(id: string, params: Params, size = 128): HTMLCanvasElement | null {
  if (hasGenerator(id)) {
    const t = tile(id, params, size);
    if (!t.ready) renderHere(t);
    return t.color;
  }
  const g = textureGenerators.get(id);
  if (!g) return null;
  try {
    return g.generate(params ?? {});
  } catch {
    return null;
  }
}

/** The finished tile canvas, made in the background (swatches). */
export function textureCanvasAsync(id: string, params: Params, size = 128): Promise<HTMLCanvasElement | null> {
  if (!hasGenerator(id)) return Promise.resolve(textureCanvas(id, params, size));
  const t = tile(id, params, size);
  if (t.ready) return Promise.resolve(t.color);
  return new Promise((resolve) => t.waiters.push(() => resolve(t.color)));
}

/** For tools and tests: how the tile cache and render queue stand. */
export function texgenStats(): { tiles: number; ready: number; queued: number; inflight: number; workers: number; workersFailed: boolean; cache: boolean } {
  let ready = 0;
  for (const t of tiles.values()) if (t.ready) ready++;
  return { tiles: tiles.size, ready, queued: queue.length, inflight: inflight.size, workers: workers?.length ?? 0, workersFailed, cache: CACHE_ON };
}

/** Register every generator with the core (replacing core and fallback versions of the same ids). */
export function registerGenerators(): void {
  for (const g of generatorList()) {
    registerTextureGenerator({
      id: g.id,
      generate: (params) => tile(g.id, params, TILE_PX, true).color,
      bump: (params) => tile(g.id, params, TILE_PX, true).height!,
    });
  }
}
