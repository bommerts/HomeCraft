// Linked layout views [M p.1401-1403]: 3D views (rendered pictures or Plot
// Lines) and elevation/section views (Plot Lines) are generated from the
// model when a page shows them, when they are updated, and when pages are
// printed or exported. Results live in memory only (never in the plan file),
// tagged with the model revision they were made from: a view whose model has
// changed since is "out of date" until it is updated (Update on Demand), or
// re-rendered automatically when the item is set to Always Update.

import type { App } from '../../core/app';
import type { SavedCamera } from '../../core/shared';
import { framedPose, poseOfCamera, renderPose, renderSize } from './capture';
import type { LinkedView } from './compose-views';
import { jpegDataUrlSize } from './images';
import type { CameraPose, ElevationItem, View3DItem } from './model';
import { computePlotLines, poseCamera, sideCamera, viewPoint, type PlotCamera, type PlotLines } from './plotlines';
import { modelRev } from './state';

export interface LinkedResult {
  /** Signature of the inputs (camera, size, style) it was made from. */
  sig: string;
  /** Model revision it was made from. */
  rev: number;
  image?: { src: string; w: number; h: number };
  lines?: PlotLines;
  /** Plot Lines of a 3D view: the view-plane point at the frame centre and the half height shown. */
  view?: { cx: number; cy: number; halfH: number };
  /** Loaded from an older file (shown until updated). */
  legacy?: boolean;
}

export type LinkedItem = View3DItem | ElevationItem;

export interface LinkedState {
  result?: LinkedResult;
  /** The model changed since it was generated. */
  stale: boolean;
  /** A (re)generation is queued or running. */
  pending: boolean;
}

const cache = new Map<string, LinkedResult>();
const queue = new Map<string, () => void>();
let running = false;
const listeners: (() => void)[] = [];

/** Called after a background render finishes (the layout view redraws). */
export function onLinkedRendered(fn: () => void): void {
  listeners.push(fn);
}

/** Forget every render (a new document was loaded). */
export function clearLinked(): void {
  cache.clear();
  queue.clear();
}

/** Renders of an older file's 3D views, shown until each view is updated. */
export function seedLegacy(images: Map<string, string>): void {
  for (const [id, src] of images) {
    const size = jpegDataUrlSize(src) ?? { w: 4, h: 3 };
    cache.set(id, { sig: '', rev: -1, image: { src, w: size.w, h: size.h }, legacy: true });
  }
}

/** Copy a render to a duplicated item. */
export function copyLinked(fromId: string, toId: string): void {
  const r = cache.get(fromId);
  if (r) cache.set(toId, r);
}

// ---------------------------------------------------------------------------
// Inputs

interface Spec {
  sig: string;
  make(): LinkedResult;
}

function poseKey(p: CameraPose): string {
  const f = (v: number): string => v.toFixed(2);
  return `${p.kind}:${f(p.position.x)},${f(p.position.y)},${f(p.position.z)}>${f(p.target.x)},${f(p.target.y)},${f(p.target.z)}@${f(p.fov)}`;
}

function clipKey(c: SavedCamera['clip'] | undefined): string {
  return c ? `${c.normal.x.toFixed(4)},${c.normal.y.toFixed(4)},${c.normal.z.toFixed(4)},${c.constant.toFixed(2)}` : '';
}

function savedCamera(app: App, id: string | null | undefined): SavedCamera | undefined {
  return id ? (app.store.data.cameras ?? []).find((c) => c.id === id) : undefined;
}

/** Pose and section clip of a 3D view item. */
export function viewPose(app: App, it: View3DItem): { pose: CameraPose; clip?: SavedCamera['clip'] } {
  const cam = savedCamera(app, it.cameraId);
  if (cam) return { pose: poseOfCamera(cam), clip: cam.clip ?? undefined };
  return { pose: it.pose ?? framedPose(app, Math.abs(it.w) / Math.max(Math.abs(it.h), 0.1)) };
}

/** The Plot Lines camera of an elevation item. */
export function elevationCamera(app: App, it: ElevationItem): PlotCamera {
  const cam = savedCamera(app, it.cameraId);
  if (cam) {
    const pose = poseOfCamera(cam);
    return poseCamera({ ...pose, kind: 'orthographic' }, cam.clip ?? undefined);
  }
  return sideCamera(it.side ?? 'front');
}

function specFor(app: App, it: LinkedItem): Spec {
  if (it.kind === 'elevation') {
    const cam = savedCamera(app, it.cameraId);
    const key = cam ? `cam:${poseKey(poseOfCamera(cam))}|${clipKey(cam.clip)}` : `side:${it.side ?? 'front'}`;
    return { sig: `elev|${key}`, make: () => ({ sig: '', rev: 0, lines: computePlotLines(app, elevationCamera(app, it)) }) };
  }
  const { pose, clip } = viewPose(app, it);
  const aspect = Math.abs(it.w) / Math.max(Math.abs(it.h), 0.01);
  if (it.style === 'lines') {
    return {
      sig: `lines|${poseKey(pose)}|${clipKey(clip)}|${aspect.toFixed(3)}`,
      make: () => {
        const cam = poseCamera(pose, clip, aspect);
        let view: LinkedResult['view'];
        if (pose.kind === 'orthographic') {
          const c = viewPoint(cam, pose.target);
          view = { cx: c.x, cy: c.y, halfH: Math.max(pose.fov, 1) / 2 };
        } else view = { cx: 0, cy: 0, halfH: Math.tan(((Math.max(5, Math.min(120, pose.fov || 55)) * Math.PI) / 180) / 2) };
        const hw = view.halfH * aspect * 1.05;
        const hh = view.halfH * 1.05;
        const lines = computePlotLines(app, cam, { window: [view.cx - hw, view.cy - hh, view.cx + hw, view.cy + hh] });
        return { sig: '', rev: 0, lines, view };
      },
    };
  }
  const size = renderSize(Math.abs(it.w), Math.abs(it.h));
  return {
    sig: `img|${poseKey(pose)}|${clipKey(clip)}|${size.w}x${size.h}`,
    make: () => ({ sig: '', rev: 0, image: { src: renderPose(app, pose, size.w, size.h, clip), w: size.w, h: size.h } }),
  };
}

// ---------------------------------------------------------------------------
// State and generation

/** What the layout has for an item now; with `request`, queue whatever is missing. */
export function linkedState(app: App, it: LinkedItem, request = false): LinkedState {
  const r = cache.get(it.id);
  let spec: Spec | null = null;
  let sigOk = false;
  try {
    spec = specFor(app, it);
    sigOk = !!r && (r.legacy || r.sig === spec.sig);
  } catch (err) {
    console.error(err);
  }
  const stale = !!r && (r.legacy ? true : r.rev !== modelRev());
  if (request && spec && (!r || !sigOk || (stale && it.kind === 'view3d' && it.always && !r.legacy))) schedule(app, it.id);
  return { result: r, stale: !!r && (stale || !sigOk), pending: queue.has(it.id) };
}

const MAX_LINKED_CACHE = 48;

function generate(app: App, it: LinkedItem): LinkedResult | null {
  const spec = specFor(app, it);
  const res = spec.make();
  res.sig = spec.sig;
  res.rev = modelRev();
  cache.delete(it.id);
  cache.set(it.id, res);
  if (cache.size > MAX_LINKED_CACHE) {
    // First prune items that no longer exist in the layout, then evict oldest LRU entries.
    for (const k of [...cache.keys()]) {
      if (k !== it.id && !findLinked(app, k)) cache.delete(k);
    }
    while (cache.size > MAX_LINKED_CACHE) {
      const oldest = cache.keys().next().value;
      if (oldest === undefined) break;
      cache.delete(oldest);
    }
  }
  return res;
}

let timer: ReturnType<typeof setTimeout> | null = null;

/** Queue a background (re)generation of an item. */
function schedule(app: App, id: string): void {
  if (queue.has(id)) return;
  queue.set(id, () => {
    const it = findLinked(app, id);
    if (it) {
      try {
        generate(app, it);
      } catch (err) {
        console.error('Layout view failed', err);
      }
    }
  });
  if (!running && !timer) timer = setTimeout(() => void drain(), 120);
}

async function drain(): Promise<void> {
  timer = null;
  if (running) return;
  running = true;
  try {
    while (queue.size) {
      const [id, job] = queue.entries().next().value as [string, () => void];
      job();
      queue.delete(id);
      for (const fn of listeners) fn();
      await new Promise((r) => setTimeout(r, 16));
    }
  } finally {
    running = false;
  }
}

function findLinked(app: App, id: string): LinkedItem | null {
  const l = app.store.data.layout;
  if (!l) return null;
  for (const it of [...l.sheets.flatMap((s) => s.items), ...(l.master ?? [])]) if (it.id === id && (it.kind === 'view3d' || it.kind === 'elevation')) return it;
  return null;
}

/**
 * Bring items up to date now (printing, exporting, Update View): missing,
 * changed and out-of-date views are regenerated. Returns how many were made.
 */
export async function updateLinked(app: App, items: LinkedItem[], opts: { onlyMissing?: boolean; progress?: (done: number, total: number) => void } = {}): Promise<number> {
  const todo = items.filter((it) => {
    const s = linkedState(app, it);
    return !s.result || (!opts.onlyMissing && s.stale);
  });
  let done = 0;
  for (const it of todo) {
    opts.progress?.(done, todo.length);
    // Let the status paint before the (synchronous) work.
    await new Promise((r) => setTimeout(r, 20));
    try {
      generate(app, it);
    } catch (err) {
      console.error('Layout view failed', err);
      continue;
    }
    queue.delete(it.id);
    done += 1;
  }
  if (done) for (const fn of listeners) fn();
  return done;
}

/** Re-render items regardless of their state (Update View). */
export async function forceUpdate(app: App, items: LinkedItem[]): Promise<void> {
  for (const it of items) cache.delete(it.id);
  await updateLinked(app, items);
}

/** A linked item's content for the composer; with `request`, missing or changed views are queued. */
export function linkedView(app: App, it: LinkedItem, request = false): LinkedView | null {
  const s = linkedState(app, it, request);
  const r = s.result;
  if (!r) return s.pending ? { stale: false, pending: true } : null;
  return {
    ...(r.image && r.image.w > 0 ? { image: r.image } : {}),
    ...(r.lines ? { lines: r.lines } : {}),
    ...(r.view ? { view: r.view } : {}),
    stale: s.stale,
    pending: s.pending,
  };
}

/** Approximate memory the renders hold, for the item's info line. */
export function linkedSize(id: string): number {
  const r = cache.get(id);
  if (!r) return 0;
  if (r.image) return Math.round(r.image.src.length * 0.75);
  if (r.lines) return (r.lines.segs.length + r.lines.below.length + r.lines.cut.length) * 4;
  return 0;
}
