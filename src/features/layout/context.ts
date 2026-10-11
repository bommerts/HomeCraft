// The ComposeContext backed by the running app: print display lists for plan
// viewports (cached until the plan itself changes), schedule tables, the
// image store and the title block.

import type { App } from '../../core/app';
import type { Prim } from '../../core/drawing';
import { schedules } from '../../core/registry';
import { unitSystem } from '../../core/units';
import { buildTable, type ScheduleTable } from '../schedules/table';
import type { ComposeContext, ImageInfo } from './compose';
import { jpegDataUrlSize } from './images';
import { geometryRev, getLayout } from './state';

const primCache = new Map<string, Prim[]>();
const tableCache = new Map<string, ScheduleTable | null>();
const imageCache = new Map<string, ImageInfo>();
let cacheRev = -1;

function checkRev(): void {
  const r = geometryRev();
  if (r !== cacheRev) {
    cacheRev = r;
    primCache.clear();
    tableCache.clear();
  }
}

/** Natural size of an image data URL (JPEG header, else decoded once in the browser). */
const pendingSizes = new Map<string, { w: number; h: number }>();
function imageSize(src: string): { w: number; h: number } | null {
  const j = jpegDataUrlSize(src);
  if (j) return j;
  const known = pendingSizes.get(src.slice(0, 64) + src.length);
  if (known) return known;
  if (typeof Image !== 'undefined') {
    const img = new Image();
    img.onload = () => pendingSizes.set(src.slice(0, 64) + src.length, { w: img.naturalWidth, h: img.naturalHeight });
    img.src = src;
  }
  return null;
}

export function today(): string {
  return new Date().toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
}

/** Rows of a registered schedule as a display table (null if not registered). */
export function scheduleTable(app: App, id: string, sumSimilar: boolean): ScheduleTable | null {
  checkRev();
  const key = `${id}|${sumSimilar ? 1 : 0}|${unitSystem()}`;
  if (tableCache.has(key)) return tableCache.get(key)!;
  const s = schedules.get(id);
  let t: ScheduleTable | null = null;
  if (s) {
    try {
      t = buildTable(s.title, s.columns, s.rows(app), { sumSimilar });
    } catch (err) {
      console.error(`Schedule "${id}" failed`, err);
      t = buildTable(s.title, s.columns, [], {});
    }
  }
  tableCache.set(key, t);
  return t;
}

export function composeContext(app: App, opts: { screen?: boolean } = {}): ComposeContext {
  checkRev();
  const layout = getLayout(app);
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
    schedule(id, sumSimilar) {
      return scheduleTable(app, id, sumSimilar);
    },
    image(id) {
      if (!id) return undefined;
      const src = app.store.data.layoutImages?.[id];
      if (!src) return undefined;
      const hit = imageCache.get(id);
      if (hit && hit.src === src) return hit;
      const size = imageSize(src);
      if (!size) return { src, w: 4, h: 3 };
      const info = { src, w: size.w, h: size.h };
      imageCache.set(id, info);
      return info;
    },
    titleBlock: layout.titleBlock,
    defaults: layout.defaults,
    today: today(),
    screen: !!opts.screen,
  };
}
