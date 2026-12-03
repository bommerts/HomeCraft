// The ComposeContext backed by the running app: print display lists for plan
// viewports (cached until the plan itself changes), schedule tables with
// their specification, linked 3D and elevation views, pages and revisions
// for layout tables, the picture store and the title block.

import type { App } from '../../core/app';
import type { Prim } from '../../core/drawing';
import { schedules } from '../../core/registry';
import { formatLength, unitSystem } from '../../core/units';
import { specTable, type ScheduleSpec } from '../schedules/spec';
import { buildTable, type ScheduleTable } from '../schedules/table';
import type { ComposeContext, ImageInfo } from './compose';
import { jpegDataUrlSize } from './images';
import { linkedView } from './linked';
import { geometryRev, getLayout } from './state';

const primCache = new Map<string, Prim[]>();
const tableCache = new Map<string, ScheduleTable | null>();
const imageCache = new Map<string, ImageInfo>();
const MAX_IMAGE_CACHE = 64;
let cacheRev = -1;

function checkRev(): void {
  const r = geometryRev();
  if (r !== cacheRev) {
    cacheRev = r;
    primCache.clear();
    tableCache.clear();
  }
}

/** Clear cached layout image metadata (e.g. when a new plan loads). */
export function clearLayoutImageCache(): void {
  imageCache.clear();
  pendingSizes.clear();
  loadingSizes.clear();
}

/** Natural size of an image data URL (JPEG header, else decoded once in the browser). */
const pendingSizes = new Map<string, { w: number; h: number }>();
const loadingSizes = new Set<string>();
function imageSize(src: string): { w: number; h: number } | null {
  const j = jpegDataUrlSize(src);
  if (j) return j;
  const key = src.slice(0, 64) + '|' + src.length + '|' + src.slice(-32);
  const known = pendingSizes.get(key);
  if (known) return known;
  if (typeof Image !== 'undefined' && !loadingSizes.has(key)) {
    loadingSizes.add(key);
    const img = new Image();
    img.onload = () => {
      loadingSizes.delete(key);
      if (pendingSizes.size >= MAX_IMAGE_CACHE) pendingSizes.clear();
      pendingSizes.set(key, { w: img.naturalWidth || 4, h: img.naturalHeight || 3 });
    };
    img.onerror = () => {
      loadingSizes.delete(key);
      if (pendingSizes.size >= MAX_IMAGE_CACHE) pendingSizes.clear();
      pendingSizes.set(key, { w: 4, h: 3 });
    };
    img.src = src;
  }
  return null;
}

export function today(): string {
  return new Date().toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

/**
 * Rows of a registered schedule as a display table (null if not
 * registered), with a Schedule Specification: the item's own, else the
 * plan's defaults for that schedule (plan.scheduleSpecs).
 */
export function scheduleTable(app: App, id: string, sumSimilar: boolean, spec?: ScheduleSpec): ScheduleTable | null {
  checkRev();
  const use = spec ?? app.store.data.scheduleSpecs?.[id];
  const key = `${id}|${sumSimilar ? 1 : 0}|${unitSystem()}|${use ? JSON.stringify(use) : ''}`;
  if (tableCache.has(key)) return tableCache.get(key)!;
  const s = schedules.get(id);
  let t: ScheduleTable | null = null;
  if (s) {
    try {
      t = specTable(s, s.rows(app), use, { sumSimilar });
    } catch (err) {
      console.error(`Schedule "${id}" failed`, err);
      t = buildTable(s.title, s.columns, [], {});
    }
  }
  if (tableCache.size > 64) tableCache.clear();
  tableCache.set(key, t);
  return t;
}

export function composeContext(app: App, opts: { screen?: boolean; request?: boolean } = {}): ComposeContext {
  checkRev();
  const layout = getLayout(app);
  const request = opts.request ?? !!opts.screen;
  return {
    planPrims(levelId, layerSetId, zoom) {
      checkRev();
      const key = `${levelId}|${layerSetId ?? ''}|${zoom.toFixed(5)}`;
      let prims = primCache.get(key);
      if (!prims) {
        prims = app.editor.buildDisplayList(levelId, { print: true, layerSetId, zoom });
        if (primCache.size > 24) primCache.clear();
        primCache.set(key, prims);
      }
      return prims;
    },
    levelName(levelId) {
      return app.store.level(levelId)?.name ?? null;
    },
    schedule(id, sumSimilar, spec) {
      return scheduleTable(app, id, sumSimilar, spec);
    },
    linked(it) {
      return linkedView(app, it, request);
    },
    pages: layout.sheets.map((s) => ({ id: s.id, number: s.number, name: s.name, description: s.description, inTable: s.inTable })),
    revisions: layout.revisions ?? [],
    master: layout.master ?? [],
    hidden: layout.hidden ?? [],
    formatLength: (inches) => formatLength(inches),
    image(id) {
      if (!id) return undefined;
      const src = app.store.data.layoutImages?.[id];
      if (!src) return undefined;
      const hit = imageCache.get(id);
      if (hit && hit.src === src) return hit;
      const size = imageSize(src);
      if (!size) return { src, w: 4, h: 3 };
      const info = { src, w: size.w, h: size.h };
      if (imageCache.size >= MAX_IMAGE_CACHE) {
        const oldest = imageCache.keys().next().value;
        if (oldest !== undefined) imageCache.delete(oldest);
      }
      imageCache.set(id, info);
      return info;
    },
    titleBlock: layout.titleBlock,
    defaults: layout.defaults,
    today: today(),
    screen: !!opts.screen,
  };
}
