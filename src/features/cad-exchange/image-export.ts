// Image export: the plan (print styling, rendered offscreen with
// core/render2d) and the 3D view (View3D.captureImage), as PNG, JPEG or WebP.

import type { App } from '../../core/app';
import { primBounds, type Prim } from '../../core/drawing';
import { renderPrims, type Viewport } from '../../core/render2d';

export type ImageFormat = 'png' | 'jpeg' | 'webp';

export const IMAGE_FORMATS: { id: ImageFormat; label: string; mime: string; ext: string }[] = [
  { id: 'png', label: 'PNG (lossless)', mime: 'image/png', ext: 'png' },
  { id: 'jpeg', label: 'JPEG (smaller)', mime: 'image/jpeg', ext: 'jpg' },
  { id: 'webp', label: 'WebP', mime: 'image/webp', ext: 'webp' },
];

/** Largest canvas side browsers reliably support. */
const MAX_SIDE = 16000;

export interface PlanImageOptions {
  levelId: string;
  layerSetId?: string;
  format: ImageFormat;
  /** Resolution multiplier (1, 2, 4). */
  scale: number;
  area: 'floor' | 'view';
}

export interface PlanImageLayout {
  prims: Prim[];
  vp: Viewport;
  /** Size at 1x in CSS px. */
  width: number;
  height: number;
  /** Multiplier actually used (reduced for huge images). */
  scale: number;
}

/** Plan inches per pixel at 1x for whole-floor images: 1/4" = 1'-0" at 96 dpi, capped at 4000 px. */
const FLOOR_ZOOM = 2;

export function planImageLayout(app: App, o: PlanImageOptions): PlanImageLayout | null {
  if (o.area === 'view') {
    const zoom = app.editor.zoom;
    const prims = app.editor.buildDisplayList(o.levelId, { print: true, layerSetId: o.layerSetId, zoom });
    const width = Math.max(1, Math.round(app.editor.canvas.clientWidth || 1200));
    const height = Math.max(1, Math.round(app.editor.canvas.clientHeight || 800));
    const scale = Math.min(o.scale, MAX_SIDE / Math.max(width, height));
    return { prims, vp: { zoom, origin: { ...app.editor.origin } }, width, height, scale };
  }
  let zoom = FLOOR_ZOOM;
  const prims0 = app.editor.buildDisplayList(o.levelId, { print: true, layerSetId: o.layerSetId, zoom });
  const b = primBounds(prims0);
  if (!b) return null;
  const margin = 36; // inches
  const w = b.maxX - b.minX + margin * 2;
  const h = b.maxY - b.minY + margin * 2;
  zoom = Math.min(FLOOR_ZOOM, 4000 / Math.max(w, h));
  const prims = zoom === FLOOR_ZOOM ? prims0 : app.editor.buildDisplayList(o.levelId, { print: true, layerSetId: o.layerSetId, zoom });
  const width = Math.ceil(w * zoom);
  const height = Math.ceil(h * zoom);
  const scale = Math.min(o.scale, MAX_SIDE / Math.max(width, height));
  return { prims, vp: { zoom, origin: { x: b.minX - margin, y: b.minY - margin } }, width, height, scale };
}

function toBlob(canvas: HTMLCanvasElement, mime: string): Promise<Blob> {
  return new Promise((resolve, reject) =>
    canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('The image could not be created (it may be too large).'))), mime, 0.92),
  );
}

export async function renderPlanImage(app: App, o: PlanImageOptions): Promise<Blob> {
  const L = planImageLayout(app, o);
  if (!L) throw new Error('This floor has nothing to export.');
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(L.width * L.scale);
  canvas.height = Math.round(L.height * L.scale);
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas is not available.');
  // Preload any uncached underlay images before drawing so exports wait for all of them without sleeping on cached ones.
  const imgUrls = new Set<string>();
  for (const p of L.prims) if (p.k === 'image' && p.src) imgUrls.add(p.src);
  if (imgUrls.size) {
    await Promise.race([
      Promise.all(
        [...imgUrls].map(
          (src) =>
            new Promise<void>((resolve) => {
              const im = new Image();
              im.onload = () => resolve();
              im.onerror = () => resolve();
              im.src = src;
              if (im.complete) resolve();
            }),
        ),
      ),
      new Promise<void>((resolve) => setTimeout(resolve, 2000)),
    ]);
  }
  let loaded = false;
  const draw = (): void => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.setTransform(L.scale, 0, 0, L.scale, 0, 0);
    renderPrims(ctx, L.prims, L.vp, { onImageLoad: () => (loaded = true) });
  };
  draw();
  if (imgUrls.size) {
    // Allow render2d's own image cache objects (if newly created above) to fire synchronous/microtask load before finishing.
    await new Promise((r) => setTimeout(r, 0));
    if (loaded) draw();
  }
  const fmt = IMAGE_FORMATS.find((f) => f.id === o.format) ?? IMAGE_FORMATS[0];
  return toBlob(canvas, fmt.mime);
}

/** The 3D view as an image of the given size. */
export async function render3DImage(app: App, width: number, height: number, format: ImageFormat): Promise<Blob> {
  const w = Math.max(16, Math.min(8192, Math.round(width)));
  const h = Math.max(16, Math.min(8192, Math.round(height)));
  const png = await app.view3d.captureImage(w, h);
  if (format === 'png') return png;
  const fmt = IMAGE_FORMATS.find((f) => f.id === format) ?? IMAGE_FORMATS[0];
  const bmp = await createImageBitmap(png);
  const canvas = document.createElement('canvas');
  canvas.width = bmp.width;
  canvas.height = bmp.height;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.drawImage(bmp, 0, 0);
  bmp.close();
  return toBlob(canvas, fmt.mime);
}

/** Size of the 3D pane in CSS px (0 when hidden). */
export function view3dSize(app: App): { w: number; h: number } {
  const el = app.view3d.renderer.domElement;
  return { w: el.clientWidth, h: el.clientHeight };
}
