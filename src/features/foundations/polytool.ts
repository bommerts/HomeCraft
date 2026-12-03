// Drawing a closed outline in the plan (Chief's slab and deck tools): drag a
// rectangle, or click corners and close the shape (click the first corner,
// double-click, Enter or right-click). Points snap to wall faces and their
// corners (so a slab or deck butts the house), to the tool's own corners
// (other slabs, decks), and otherwise to 15° angles and the grid. Shared by
// the Slab tools here and the Deck / Porch / Patio tools.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, closestOnSegment, computeWallOutlines, dist, dot, lineIntersect, norm, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { wallKindOf, type PropSection, type Tool, type ToolPointer } from '../../core/registry';
import { formatArea } from '../../core/units';
import { lengthDimension } from '../walls/index';

const PREVIEW = '#2f7de1';
export const SNAP_PX = 10;

export interface Face {
  a: Vec2;
  b: Vec2;
}

/** Faces (both sides) of every solid wall on a level. */
export function wallFaces(d: PlanData, levelId: string): Face[] {
  const walls = d.walls.filter((w) => {
    if (w.levelId !== levelId) return false;
    const k = wallKindOf(w);
    return k.boundsRooms !== false && (k.hostsOpenings !== false || k.exterior !== false) && w.kind !== 'divider' && w.kind !== 'slab-footing' && w.kind !== 'railing';
  });
  const outlines = computeWallOutlines(walls);
  const faces: Face[] = [];
  for (const w of walls) {
    const o = outlines.get(w.id);
    if (!o) continue;
    faces.push({ a: o.aLeft, b: o.bLeft }, { a: o.aRight, b: o.bRight });
  }
  return faces;
}

export interface SnapHit {
  point: Vec2;
  kind: 'corner' | 'face' | 'grid';
}

const faceCache = { rev: -1, levelId: '', data: null as PlanData | null, faces: [] as Face[] };

function facesFor(app: App): Face[] {
  if (faceCache.rev !== app.store.revision || faceCache.levelId !== app.levelId || faceCache.data !== app.store.data) {
    faceCache.rev = app.store.revision;
    faceCache.levelId = app.levelId;
    faceCache.data = app.store.data;
    faceCache.faces = wallFaces(app.store.data, app.levelId);
  }
  return faceCache.faces;
}

export const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/**
 * Snap a point for outline drawing: wall-face corners and `corners`, then a
 * wall face (where the 15° direction from `from` crosses it, or the nearest
 * whole grid step along it), else the editor's angle/grid snap.
 */
export function snapPlanPoint(app: App, e: ToolPointer, from: Vec2 | null, ignore: Vec2[] = [], corners: Vec2[] = []): SnapHit {
  const p = e.p;
  const tol = SNAP_PX / Math.max(app.editor.zoom, 0.01);
  const faces = facesFor(app);
  const ignored = (q: Vec2): boolean => ignore.some((i) => dist(i, q) < 0.01);
  let best: Vec2 | null = null;
  let bestD = tol;
  const consider = (q: Vec2): void => {
    const d = dist(p, q);
    if (d < bestD && !ignored(q)) {
      best = q;
      bestD = d;
    }
  };
  for (const f of faces) {
    consider(f.a);
    consider(f.b);
  }
  for (const q of corners) consider(q);
  if (best) return { point: r3(best), kind: 'corner' };
  const grid = Number(app.prefs.get('grid')) || 1;
  // The 15° direction from the last corner (computed here so the editor shows no stray snap mark).
  let angled: Vec2 | null = null;
  if (from && !e.shift && dist(p, from) > 1e-6) {
    const step = Math.PI / 12;
    const a = Math.round(Math.atan2(p.y - from.y, p.x - from.x) / step) * step;
    angled = { x: from.x + Math.cos(a) * dist(p, from), y: from.y + Math.sin(a) * dist(p, from) };
  }
  let face: { f: Face; d: number; t: number } | null = null;
  for (const f of faces) {
    const c = closestOnSegment(p, f.a, f.b);
    if (c.d < tol && c.t > 0 && c.t < 1 && (!face || c.d < face.d)) face = { f, d: c.d, t: c.t };
  }
  if (face) {
    const { f } = face;
    const L = dist(f.a, f.b);
    const u = norm(sub(f.b, f.a));
    if (angled && from) {
      // Keep the 15° direction from the last corner and land exactly on the face.
      const dir = sub(angled, from);
      const hit = dir.x !== 0 || dir.y !== 0 ? lineIntersect(from, norm(dir), f.a, u) : null;
      if (hit && dist(hit, p) < tol * 2) {
        const t = dot(sub(hit, f.a), u);
        if (t >= -0.01 && t <= L + 0.01) return { point: r3(hit), kind: 'face' };
      }
    }
    const s = Math.max(0, Math.min(L, Math.round((face.t * L) / grid) * grid));
    return { point: r3(add(f.a, scale(u, s))), kind: 'face' };
  }
  return { point: e.snap({ from, free: e.shift, joints: false, walls: false }).point, kind: 'grid' };
}

export function drawSnapMark(app: App, d: DrawingBuilder, s: SnapHit): void {
  if (s.kind === 'grid') return;
  const px = 1 / Math.max(app.editor.zoom, 0.01);
  const r = 5 * px;
  const p = s.point;
  const color = s.kind === 'corner' ? '#16a34a' : '#d97706';
  if (s.kind === 'corner') d.polygon([{ x: p.x - r, y: p.y - r }, { x: p.x + r, y: p.y - r }, { x: p.x + r, y: p.y + r }, { x: p.x - r, y: p.y + r }], { stroke: { color, width: 1.5 } });
  else {
    d.line({ x: p.x - r, y: p.y - r }, { x: p.x + r, y: p.y + r }, { color, width: 1.5 });
    d.line({ x: p.x + r, y: p.y - r }, { x: p.x - r, y: p.y + r }, { color, width: 1.5 });
  }
}

export interface PolygonToolOptions {
  id: string;
  label: string;
  group: string;
  menu: string;
  order: number;
  icon: string;
  description?: string;
  /** The thing drawn, for the preview label and messages ("Slab"). */
  noun: string;
  /** Status hint before the first corner. */
  idleHint: string;
  /** Called with the finished outline (3+ points). */
  create(app: App, pts: Vec2[]): void;
  /** Extra corners to snap to (other slabs, decks). */
  corners?(app: App): Vec2[];
  idleProps?(app: App): PropSection[] | null;
}

/** A tool that draws a closed outline (rectangle by dragging, or corner by corner). */
export function polygonTool(o: PolygonToolOptions): Tool {
  const st = {
    pts: [] as Vec2[],
    cursor: null as SnapHit | null,
    press: null as { p: Vec2; screen: Vec2 } | null,
    down: false,
    rect: false,
  };
  const reset = (): void => {
    st.pts = [];
    st.press = null;
    st.rect = false;
    st.down = false;
  };
  const finish = (app: App): void => {
    const pts = st.pts;
    reset();
    if (pts.length >= 3) o.create(app, pts);
  };
  const snap = (app: App, e: ToolPointer, from: Vec2 | null): SnapHit => snapPlanPoint(app, e, from, [], o.corners?.(app) ?? []);
  const rectPts = (a: Vec2, b: Vec2): Vec2[] => [a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }];
  return {
    id: o.id,
    label: o.label,
    group: o.group,
    menu: o.menu,
    order: o.order,
    icon: o.icon,
    description: o.description,
    hint: () =>
      st.rect
        ? 'Release at the opposite corner.'
        : st.pts.length
          ? 'Click the next corner (snaps to wall faces). Click the first corner, double-click, Enter or right-click to finish; Backspace removes a corner; Esc cancels. Shift: 45°/90° only; Ctrl: any angle.'
          : o.idleHint,
    deactivate: () => reset(),
    pointerDown(app, e) {
      if (e.button === 2) {
        if (st.pts.length >= 3) finish(app);
        else reset();
        return;
      }
      const last = st.pts[st.pts.length - 1] ?? null;
      const s = snap(app, e, last);
      st.cursor = s;
      st.down = true;
      if (!st.pts.length) {
        st.pts = [s.point];
        st.press = { p: s.point, screen: e.screen };
        return;
      }
      const tol = SNAP_PX / Math.max(app.editor.zoom, 0.01);
      if (st.pts.length >= 3 && dist(s.point, st.pts[0]) < tol) {
        finish(app);
        return;
      }
      if (last && dist(s.point, last) < 1) return;
      st.pts.push(s.point);
    },
    pointerMove(app, e) {
      const last = st.rect ? null : st.pts[st.pts.length - 1] ?? null;
      st.cursor = snap(app, e, last);
      if (st.down && st.press && st.pts.length === 1 && Math.hypot(e.screen.x - st.press.screen.x, e.screen.y - st.press.screen.y) > 6) st.rect = true;
    },
    pointerUp(app) {
      st.down = false;
      if (st.rect && st.press && st.cursor) {
        const a = st.press.p;
        const b = st.cursor.point;
        reset();
        if (Math.abs(b.x - a.x) < 12 || Math.abs(b.y - a.y) < 12) {
          app.ui.toast(`Drag a larger rectangle for the ${o.noun.toLowerCase()}.`);
          return;
        }
        o.create(app, rectPts(a, b));
        return;
      }
      st.press = null;
    },
    doubleClick(app) {
      if (st.pts.length >= 3) finish(app);
    },
    keyDown(app, e) {
      if (!st.pts.length) return false;
      if (e.key === 'Escape') {
        reset();
        return true;
      }
      if (e.key === 'Enter') {
        finish(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        st.pts.pop();
        if (!st.pts.length) reset();
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const c = st.cursor;
      if (c) drawSnapMark(app, d, c);
      if (!c || !st.pts.length) return;
      const pts = st.rect && st.press ? rectPts(st.press.p, c.point) : [...st.pts, c.point];
      if (pts.length >= 3) {
        d.polygon(pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: PREVIEW, width: 1.25 } });
        const area = Math.abs(polygonArea(pts));
        const mid = pts.reduce((m, q) => ({ x: m.x + q.x / pts.length, y: m.y + q.y / pts.length }), { x: 0, y: 0 });
        if (area > 144) d.text(mid, `${o.noun} · ${formatArea(area)}`, { px: 11, color: PREVIEW, bold: true, bg: 'rgba(255,255,255,0.85)' });
      } else d.line(pts[0], pts[1], { color: PREVIEW, width: 1.25 });
      if (st.rect && st.press) {
        const r = rectPts(st.press.p, c.point);
        // Dimensions outside the rectangle (counter-clockwise order puts them outside).
        const ccw = polygonArea(r) > 0 ? r : [...r].reverse();
        lengthDimension(app, d, ccw[1], ccw[0], 0);
        lengthDimension(app, d, ccw[2], ccw[1], 0);
      } else {
        const a = st.pts[st.pts.length - 1];
        if (dist(a, c.point) >= 1) lengthDimension(app, d, a, c.point, 0);
      }
    },
    idleProps: o.idleProps,
  };
}
