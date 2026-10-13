// Temporary dimensions: when ONE object, door/window or wall is selected,
// blue on-screen dimensions show its distances to the walls (and openings)
// around it. Click a temporary dimension — or a placed dimension that
// locates the selection, or the number of a selected dimension that
// measures one wall — to type a value; the selection moves (or the wall
// resizes) to match. Not printed.

import type { App } from '../../core/app';
import type { DrawingBuilder, EntityRef } from '../../core/drawing';
import { add, dist, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { clampOpening, wallDir } from '../../core/model';
import { entityTypes, registerOverlay, type ToolPointer } from '../../core/registry';
import { SELECT_COLOR } from '../../core/render2d';
import { parseLength } from '../../core/units';
import { freeOffset } from '../openings/index';
import { openingSpan } from '../openings/tees';
import { outlinePolygon } from '../walls/pieces';
import { anchorRefersTo } from './anchors';
import { anchorWorld, dimFormatOf, dimStyleOf, resolvedPoints } from './data';
import { formatDimNumber, textWidth } from './dimgeom';
import { applyWallResize, dimWallResize } from './dim-entity';
import { currentLayout, dimDrawStyle } from './draw';
import { openValueEditor } from './inline';
import { objectTempDims, openingTempDims, tempMove, wallTempDims, type TempDim } from './tempdims';
import { tempDimsOn } from './dim-tools';

const LABEL_PX = 11;

/** Wall outlines on a level as polygons (for ray casting). */
function wallPolys(app: App, levelId: string): Vec2[][] {
  const outlines = app.store.outlines(levelId);
  const out: Vec2[][] = [];
  for (const w of app.store.wallsOn(levelId)) {
    const o = outlines.get(w.id);
    if (o) out.push(outlinePolygon(w, o));
  }
  return out;
}

let cache: { key: string; dims: TempDim[] } | null = null;

/** The temporary dimensions for the current selection. */
export function currentTempDims(app: App): TempDim[] {
  if (!tempDimsOn(app) || app.tool !== 'select' || app.selection.length !== 1) return [];
  const ref = app.selection[0];
  const key = `${app.store.revision}|${app.levelId}|${ref.type}:${ref.id}`;
  if (cache?.key === key) return cache.dims;
  let dims: TempDim[] = [];
  // Setup Temporary: how far temporary dimensions reach.
  const reach = dimStyleOf(app.store.data.settings).tempReach;
  try {
    if (ref.type === 'object') {
      const o = app.store.object(ref.id);
      if (o && o.levelId === app.levelId) dims = objectTempDims(o, wallPolys(app, o.levelId), reach);
    } else if (ref.type === 'opening') {
      const o = app.store.opening(ref.id);
      const w = o && app.store.wall(o.wallId);
      if (o && w && w.levelId === app.levelId) dims = openingTempDims(anchorWorld(app, w.levelId).ix, o, app.store.openingsOn(w.levelId));
    } else if (ref.type === 'wall') {
      const w = app.store.wall(ref.id);
      if (w && w.levelId === app.levelId) dims = wallTempDims(anchorWorld(app, w.levelId).ix, w, reach);
    }
  } catch (err) {
    console.error('Temporary dimensions failed', err);
  }
  cache = { key, dims };
  return dims;
}

interface Placed {
  t: TempDim;
  a: Vec2;
  b: Vec2;
  mid: Vec2;
  text: string;
}

function place(app: App, t: TempDim): Placed {
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const off = t.n && t.offPx ? scale(t.n, t.offPx * px) : { x: 0, y: 0 };
  const a = add(t.a, off);
  const b = add(t.b, off);
  return { t, a, b, mid: scale(add(a, b), 0.5), text: formatDimNumber(t.value, dimFormatOf(dimStyleOf(app.store.data.settings))) };
}

function drawTemp(app: App, d: DrawingBuilder, p: Placed): void {
  const px = 1 / Math.max(app.editor.zoom, 0.02);
  const color = SELECT_COLOR;
  const len = dist(p.a, p.b);
  d.line(p.a, p.b, { color, width: 1 });
  const u = scale(sub(p.b, p.a), 1 / Math.max(len, 1e-9));
  const n = perp(u);
  const ah = Math.min(7 * px, len / 3);
  for (const [tip, dir] of [
    [p.a, scale(u, -1)],
    [p.b, u],
  ] as const) {
    const back = sub(tip, scale(dir, ah));
    d.polygon([tip, add(back, scale(n, ah * 0.35)), sub(back, scale(n, ah * 0.35))], { fill: color });
  }
  if (p.t.n && p.t.offPx) {
    // Short extension marks back to the measured points.
    d.line(p.t.a, add(p.a, scale(p.t.n, 3 * px)), { color, width: 0.75 });
    d.line(p.t.b, add(p.b, scale(p.t.n, 3 * px)), { color, width: 0.75 });
  }
  d.text(p.mid, p.text, { px: LABEL_PX, bold: true, color, bg: 'rgba(255,255,255,0.94)' });
}

/** Is a screen point on a placed label or line? */
function hits(app: App, p: Placed, screen: Vec2): boolean {
  const s = app.editor.planToScreen(p.mid);
  const w = textWidth(p.text, LABEL_PX) / 2 + 5;
  if (Math.abs(screen.x - s.x) <= w && Math.abs(screen.y - s.y) <= LABEL_PX * 0.75 + 3) return true;
  const sa = app.editor.planToScreen(p.a);
  const sb = app.editor.planToScreen(p.b);
  const ab = sub(sb, sa);
  const L2 = dot(ab, ab);
  const k = L2 > 1e-9 ? Math.max(0, Math.min(1, dot(sub(screen, sa), ab) / L2)) : 0;
  return dist(screen, add(sa, scale(ab, k))) <= 4;
}

// ---------------------------------------------------------------------------
// Moving the selection by a typed value

/** Move an object, wall or door/window by a plan vector (one undo step). Returns false if it can't. */
export function moveSelectionBy(app: App, ref: EntityRef, delta: Vec2): boolean {
  if (Math.hypot(delta.x, delta.y) < 1e-6) return true;
  const r = (v: number): number => Math.round(v * 1000) / 1000;
  const dd = { x: r(delta.x), y: r(delta.y) };
  if (ref.type === 'opening') {
    const o = app.store.opening(ref.id);
    const w = o && app.store.wall(o.wallId);
    if (!o || !w) return false;
    const want = o.offset + dot(dd, wallDir(w));
    // It stays between the T's around it (Chief keeps a wall whole at a T), as on the piece of a wall split there.
    const at = freeOffset(w, app.store.data.openings, o.width, want, o.id, openingSpan(app.store.data.walls, w, o.offset));
    if (at === null || Math.abs(at - want) > 0.01) {
      app.ui.toast("There isn't room there without leaving the wall or overlapping another door or window.", 'error');
      return false;
    }
    app.store.commit((d) => {
      const x = d.openings.find((q) => q.id === o.id);
      const xw = d.walls.find((q) => q.id === o.wallId);
      if (!x || !xw) return;
      const span = openingSpan(d.walls, xw, x.offset);
      x.offset = at;
      clampOpening(xw, x, span);
    });
    return true;
  }
  const t = entityTypes.get(ref.type);
  if (!t?.translate) return false;
  const moving = app.editor.withFollowers([ref]);
  app.store.commit((d) => {
    for (const m of moving) entityTypes.get(m.type)?.translate?.(d, m.id, dd, moving);
  });
  return true;
}

function askValue(app: App, at: Vec2, current: number, title: string, apply: (v: number) => boolean): void {
  openValueEditor(app, {
    at,
    value: formatDimNumber(current, dimFormatOf(dimStyleOf(app.store.data.settings))),
    title,
    commit: (text) => {
      const v = parseLength(text);
      if (v === null || !Number.isFinite(v) || v < 0) return false;
      return apply(v);
    },
  });
}

/** A click on a placed dimension: type a new value to move the selected entity it locates, or resize the wall it measures. */
function clickPlacedDimension(app: App, e: ToolPointer): boolean {
  const sel = app.selection[0];
  const dims = app.store.data.dimensions?.filter((x) => x.levelId === app.levelId);
  if (!dims?.length) return false;
  const zoom = app.editor.zoom;
  for (const dim of dims) {
    if (dim.kind === 'angular') continue;
    const isSelected = sel.type === 'dimension' && sel.id === dim.id;
    if (!isSelected && !dim.anchors?.some(Boolean)) continue;
    const L = currentLayout(app, dim);
    for (const t of L.texts) {
      if (t.secondary) continue;
      const s = app.editor.planToScreen(t.center);
      const size = dimDrawStyle(app, dim).textSize * zoom;
      const w = Math.max(textWidth(t.text, size) / 2, 10) + 4;
      const local = sub(e.screen, s);
      const c = Math.cos(-t.angle);
      const sn = Math.sin(-t.angle);
      const lx = local.x * c - local.y * sn;
      const ly = local.x * sn + local.y * c;
      if (Math.abs(lx) > w || Math.abs(ly) > Math.max(size * 0.7, 7) + 3) continue;
      if (isSelected) {
        const r = dimWallResize(app, dim.id);
        if (!r || L.texts.length !== 1) return false;
        askValue(app, t.center, r.value, 'New wall length (Enter applies, Esc cancels)', (v) => applyWallResize(app, r, v));
        return true;
      }
      // One end of this segment locates the selection, the other doesn't.
      const world = anchorWorld(app, dim.levelId);
      const ia = L.order[t.ends[0]];
      const ib = L.order[t.ends[1]];
      const ra = anchorRefersTo(dim.anchors?.[ia], sel.type, sel.id, world);
      const rb = anchorRefersTo(dim.anchors?.[ib], sel.type, sel.id, world);
      if (ra === rb) continue;
      const u = L.u;
      if (sel.type === 'wall') {
        const w = app.store.wall(sel.id);
        if (!w || Math.abs(dot(wallDir(w), u)) > 0.1) continue;
      } else if (sel.type === 'opening') {
        const o = app.store.opening(sel.id);
        const w = o && app.store.wall(o.wallId);
        if (!w || Math.abs(dot(wallDir(w), u)) < 0.9) continue;
      } else if (sel.type !== 'object') continue;
      const pts = resolvedPoints(dim, world);
      const value = Math.abs(dot(sub(pts[ib], pts[ia]), u));
      // Moving the located end away from the other end lengthens the segment.
      const away = dot(sub(pts[rb ? ib : ia], pts[rb ? ia : ib]), u) >= 0 ? u : scale(u, -1);
      askValue(app, t.center, value, 'New distance (Enter moves the selection, Esc cancels)', (v) => moveSelectionBy(app, sel, scale(away, v - value)));
      return true;
    }
  }
  return false;
}

registerOverlay({
  id: 'temporary-dimensions',
  order: 10,
  draw(app, d) {
    for (const t of currentTempDims(app)) drawTemp(app, d, place(app, t));
  },
  click(app, e) {
    if (app.tool !== 'select' || app.selection.length !== 1 || e.shift) return false;
    for (const t of currentTempDims(app)) {
      const p = place(app, t);
      if (!hits(app, p, e.screen)) continue;
      const ref = t.ref;
      askValue(app, p.mid, t.value, 'New distance (Enter moves the selection, Esc cancels)', (v) => moveSelectionBy(app, ref, tempMove(t, v)));
      return true;
    }
    return clickPlacedDimension(app, e);
  },
});

