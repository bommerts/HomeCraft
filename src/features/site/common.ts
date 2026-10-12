// Shared UI pieces for the site tools: colours, the polyline drawing tool,
// vertex/edge handles, and a generic entity type for polyline-based site
// objects (property lines, paths, fences, elevation lines).

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { dist, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import { registerEntityType, type DragSession, type Handle, type PropSection, type Tool, type ToolPointer } from '../../core/registry';
import { formatLength, parseLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { centroidOf, rotatePoint, splineOf } from './geom';
import { siteLevelId } from './model';

export const COLORS = {
  perimeter: '#4b6a35',
  perimeterFill: 'rgba(118, 156, 84, 0.07)',
  contourMajor: '#8a6a45',
  contourMinor: '#b9a687',
  contourLabel: '#6f5233',
  elev: '#6b4a26',
  modifier: '#8a6230',
  modifierFill: 'rgba(150, 110, 60, 0.06)',
  property: '#8c3b2a',
  setback: '#8f857a',
  paveStroke: '#6e6a62',
  fence: '#3f3b34',
  preview: '#2f7de1',
  label: '#3d3a33',
  labelBg: 'rgba(247, 246, 242, 0.88)',
};

/** Elevation text: 101' (whole feet) or 101' 6" (follows the unit preference). */
export function formatElev(inches: number): string {
  const t = formatLength(inches);
  return t.replace(/ 0"$/, '');
}

/** Is this the level whose plan shows the site? */
export function isSiteLevel(app: App, levelId: string): boolean {
  return siteLevelId(app.store.data) === levelId;
}

/** Switch the plan to the site level (site tools draw there). */
export function ensureSiteLevel(app: App): void {
  const id = siteLevelId(app.store.data);
  if (app.levelId !== id) {
    app.setLevel(id);
    app.ui.toast('Site objects are drawn on the first floor plan.');
  }
}

export const px = (app: App): number => 1 / Math.max(app.editor.zoom, 0.02);

// ---------------------------------------------------------------------------
// Polyline drawing tool

export interface PolyToolOptions {
  id: string;
  label: string;
  menu: string;
  order: number;
  icon: string;
  /** 'always': a closed polygon; 'optional': closes when the first point is clicked; 'never': open. */
  close: 'never' | 'optional' | 'always';
  /** "fence", "driveway centreline"... (for hints). */
  noun: string;
  /** Extra preview while drawing (points so far + cursor). */
  preview?(app: App, d: DrawingBuilder, pts: Vec2[], closed: boolean): void;
  finish(app: App, pts: Vec2[], closed: boolean): void | Promise<void>;
  idleProps?(app: App): PropSection[] | null;
  activate?(app: App): void;
  /** Click-and-drag draws one straight section and finishes the object (Chief's straight driveways and sidewalks). */
  dragFinishes?: boolean;
  /** Status-bar hint before the first point (default "Click to start the <noun>."). */
  startHint?: string;
}

/** Pixels the pointer must move between press and release to count as a drag. */
export const DRAG_PX = 6;

/**
 * A tool that draws a polyline (or polygon) by clicking points, or by
 * dragging sections, with typed lengths. Double-click, right-click, Enter
 * or Esc finish (Chief: Esc stops drawing and keeps what was drawn).
 */
export function polyTool(o: PolyToolOptions): Tool {
  const st = { pts: [] as Vec2[], cursor: null as Vec2 | null, typed: '', lastClick: null as Vec2 | null, press: null as Vec2 | null };
  const showTyped = (app: App): void => app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);
  const reset = (app: App): void => {
    st.pts = [];
    st.typed = '';
    st.lastClick = null;
    st.press = null;
    showTyped(app);
  };
  const done = (app: App, closed: boolean): void => {
    const pts = st.pts;
    reset(app);
    const need = closed ? 3 : 2;
    if (pts.length < need) return;
    void Promise.resolve(o.finish(app, pts, closed)).catch((err) => {
      console.error(err);
      app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
    });
  };
  const add = (app: App, p: Vec2): void => {
    const last = st.pts[st.pts.length - 1];
    if (last && dist(last, p) < 0.5) return;
    st.pts.push({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });
    st.typed = '';
    showTyped(app);
  };
  const nearFirst = (app: App, screen: Vec2): boolean => {
    if (o.close === 'never' || st.pts.length < 3) return false;
    const s = app.editor.planToScreen(st.pts[0]);
    return Math.hypot(s.x - screen.x, s.y - screen.y) < 10;
  };
  return {
    id: o.id,
    label: o.label,
    group: 'site',
    menu: o.menu,
    order: o.order,
    icon: o.icon,
    hint: () => {
      if (!st.pts.length) return o.startHint ?? `Click to start the ${o.noun}, or click and drag a section.`;
      const close = o.close === 'never' ? '' : o.close === 'always' ? ' Click the first point (or double-click) to close it.' : ' Click the first point to close it.';
      return `Click the next point, or type a length and press Enter.${close} Double-click, right-click, Enter or Esc finishes; Backspace removes a point. Shift: 45°/90° only; Ctrl: any angle.`;
    },
    activate(app) {
      ensureSiteLevel(app);
      reset(app);
      o.activate?.(app);
    },
    deactivate(app) {
      reset(app);
      st.cursor = null;
    },
    pointerDown(app, e) {
      if (e.button === 2) {
        done(app, o.close === 'always');
        return;
      }
      if (nearFirst(app, e.screen)) {
        done(app, true);
        return;
      }
      // The second press of a double-click (which finishes) must not add a point.
      const prev = st.lastClick;
      st.lastClick = { ...e.screen };
      if (prev && st.pts.length && Math.hypot(prev.x - e.screen.x, prev.y - e.screen.y) < 5) return;
      const last = st.pts[st.pts.length - 1] ?? null;
      add(app, e.snap({ from: last, free: e.shift }).point);
      st.press = { ...e.screen };
    },
    pointerMove(_app, e) {
      const last = st.pts[st.pts.length - 1] ?? null;
      st.cursor = e.snap({ from: last, free: e.shift }).point;
    },
    // Chief: click and drag a section; releasing sets its end.
    pointerUp(app, e) {
      const press = st.press;
      st.press = null;
      if (!press || e.button !== 0 || !st.pts.length) return;
      if (Math.hypot(e.screen.x - press.x, e.screen.y - press.y) <= DRAG_PX) return; // a click: keep clicking points
      const last = st.pts[st.pts.length - 1];
      const before = st.pts.length;
      add(app, e.snap({ from: last, free: e.shift }).point);
      st.lastClick = null;
      if (o.dragFinishes && st.pts.length > before) done(app, false);
    },
    doubleClick(app) {
      done(app, o.close === 'always');
    },
    keyDown(app, e) {
      if (e.ctrlKey || e.metaKey || e.altKey) return false;
      if (!st.pts.length) return false;
      if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
        st.typed += e.key;
        showTyped(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        if (st.typed) st.typed = st.typed.slice(0, -1);
        else st.pts.pop();
        showTyped(app);
        return true;
      }
      if (e.key === 'Enter') {
        if (st.typed) {
          const L = parseLength(st.typed);
          st.typed = '';
          showTyped(app);
          if (L === null || L <= 0) return true;
          const last = st.pts[st.pts.length - 1];
          const target = st.cursor ?? app.editor.mouse;
          let dx = target.x - last.x;
          let dy = target.y - last.y;
          const n = Math.hypot(dx, dy);
          if (n < 1e-9) {
            dx = 1;
            dy = 0;
          } else {
            dx /= n;
            dy /= n;
          }
          add(app, { x: last.x + dx * L, y: last.y + dy * L });
          return true;
        }
        done(app, o.close === 'always');
        return true;
      }
      if (e.key === 'Escape') {
        // Chief: Esc stops drawing and keeps the sections already drawn (only the rubber band goes).
        if (st.typed) {
          st.typed = '';
          showTyped(app);
          return true;
        }
        const need = o.close === 'always' ? 3 : 2;
        if (st.pts.length >= need) done(app, o.close === 'always');
        else reset(app);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const pts = st.cursor && st.pts.length ? [...st.pts, st.cursor] : st.pts;
      if (!pts.length) return;
      const closing = !!st.cursor && nearFirst(app, app.editor.planToScreen(st.cursor));
      if (o.preview) o.preview(app, d, pts, o.close === 'always' && pts.length >= 3);
      d.poly(pts, { stroke: { color: COLORS.preview, width: 1.5 } });
      if (o.close === 'always' && pts.length >= 3) d.line(pts[pts.length - 1], pts[0], { color: COLORS.preview, width: 1, dash: [4, 4] });
      const r = 3.5 * px(app);
      for (const p of st.pts) d.circle(p, r, { fill: '#ffffff', stroke: { color: COLORS.preview, width: 1.25 } });
      if (closing) d.circle(st.pts[0], r * 2.2, { stroke: { color: '#16a34a', width: 2 } });
      const a = st.pts[st.pts.length - 1];
      if (st.cursor && dist(a, st.cursor) > 1) lengthDimension(app, d, a, st.cursor, 0);
    },
    idleProps: o.idleProps,
  };
}

// ---------------------------------------------------------------------------
// Rectangle / round / kidney shape tool (features, regions, modifiers)

export type ShapeKind = 'rect' | 'round' | 'kidney';

export interface ShapeToolOptions {
  id: string;
  label: string;
  menu: string;
  order: number;
  icon: string;
  shape: ShapeKind;
  /** "garden bed", "terrain hole"... (for hints). */
  noun: string;
  /** Side of the square a single click places (rect), in inches. */
  clickSize: number;
  /** Area a single click places (round, kidney), in square inches. */
  clickArea?: number;
  finish(app: App, pts: Vec2[], spline: boolean): void | Promise<void>;
  idleProps?(app: App): PropSection[] | null;
  activate?(app: App): void;
}

/** Control points of a round (or kidney-shaped) spline feature filling the box a–b. */
export function shapePoints(shape: ShapeKind, a: Vec2, b: Vec2): Vec2[] {
  const cx = (a.x + b.x) / 2;
  const cy = (a.y + b.y) / 2;
  const rx = Math.abs(b.x - a.x) / 2;
  const ry = Math.abs(b.y - a.y) / 2;
  if (shape === 'rect')
    return [
      { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) },
      { x: Math.max(a.x, b.x), y: Math.min(a.y, b.y) },
      { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) },
      { x: Math.min(a.x, b.x), y: Math.max(a.y, b.y) },
    ];
  // Smoothing (corner cutting) pulls the curve inside its control points: push them out to compensate.
  const k = 1.1;
  if (shape === 'round') {
    const out: Vec2[] = [];
    for (let i = 0; i < 8; i++) {
      const t = (i / 8) * Math.PI * 2;
      out.push({ x: Math.round((cx + Math.cos(t) * rx * k) * 100) / 100, y: Math.round((cy + Math.sin(t) * ry * k) * 100) / 100 });
    }
    return out;
  }
  // Kidney: an L-ish bean with a right-angle bend.
  const K: [number, number][] = [
    [-1, -1],
    [0.1, -1],
    [1, -0.85],
    [1, 0.35],
    [0.55, 1],
    [-0.15, 0.9],
    [-0.2, 0.15],
    [-0.75, 0.1],
    [-1, -0.3],
  ];
  return K.map(([u, v]) => ({ x: Math.round((cx + u * rx * k) * 100) / 100, y: Math.round((cy + v * ry * k) * 100) / 100 }));
}

/** Chief's rectangle-or-click tools: click once for a default-size shape, or click and drag from corner to corner. */
export function shapeTool(o: ShapeToolOptions): Tool {
  const st = { start: null as Vec2 | null, cur: null as Vec2 | null, press: null as Vec2 | null };
  const box = (app: App, a: Vec2, b: Vec2): [Vec2, Vec2] => {
    const dragged = st.press && dist(a, b) * app.editor.zoom >= DRAG_PX;
    if (dragged && Math.abs(b.x - a.x) >= 6 && Math.abs(b.y - a.y) >= 6) return [a, b];
    let h = o.clickSize / 2;
    if (o.shape !== 'rect' && o.clickArea) h = Math.sqrt(o.clickArea / (o.shape === 'round' ? Math.PI : 2.6));
    return [
      { x: a.x - h, y: a.y - h },
      { x: a.x + h, y: a.y + h },
    ];
  };
  const clickText = (): string => {
    if (o.shape === 'rect') return `a ${formatLength(o.clickSize)} square ${o.noun}`;
    return `a ${o.shape === 'round' ? 'round' : 'kidney-shaped'} ${o.noun}`;
  };
  return {
    id: o.id,
    label: o.label,
    group: 'site',
    menu: o.menu,
    order: o.order,
    icon: o.icon,
    hint: () => `Click to place ${clickText()}, or click and drag from corner to corner. Esc ends.`,
    activate(app) {
      ensureSiteLevel(app);
      o.activate?.(app);
    },
    deactivate() {
      st.start = st.cur = st.press = null;
    },
    pointerDown(_app, e) {
      if (e.button !== 0) return;
      st.start = e.snap().point;
      st.cur = st.start;
      st.press = { ...e.screen };
    },
    pointerMove(_app, e) {
      if (st.start) st.cur = e.snap({ joints: false }).point;
    },
    pointerUp(app, e) {
      if (!st.start || e.button !== 0) return;
      const moved = st.press ? Math.hypot(e.screen.x - st.press.x, e.screen.y - st.press.y) > DRAG_PX : false;
      const a = st.start;
      const b = moved ? (st.cur ?? a) : a;
      const [p, q] = box(app, a, b);
      st.start = st.cur = st.press = null;
      void Promise.resolve(o.finish(app, shapePoints(o.shape, p, q), o.shape !== 'rect')).catch((err) => {
        console.error(err);
        app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
      });
    },
    keyDown(_app, e) {
      if (e.key === 'Escape' && st.start) {
        st.start = st.cur = st.press = null;
        return true;
      }
      return false;
    },
    overlay(app, d) {
      if (!st.start || !st.cur) return;
      const [p, q] = box(app, st.start, st.cur);
      let pts = shapePoints(o.shape, p, q);
      if (o.shape !== 'rect') pts = splineOf(pts, true);
      d.polygon(pts, { fill: 'rgba(47,125,225,0.10)', stroke: { color: COLORS.preview, width: 1.25, dash: [6, 3] } });
    },
    idleProps: o.idleProps,
  };
}

// ---------------------------------------------------------------------------
// Handles

/**
 * Vertex handles (drag to move, with snapping) and edge-midpoint handles
 * (drag to insert a vertex) for a polyline. `live(d)` returns the polyline's
 * point array inside the plan being edited.
 */
export function polyHandles(app: App, pts: Vec2[], closed: boolean, live: (d: PlanData) => Vec2[] | undefined, insert = true): Handle[] {
  const out: Handle[] = [];
  const vertexDrag = (index: number): DragSession => ({
    move(_p: Vec2, e: ToolPointer) {
      const arr = live(app.store.data);
      if (!arr || !arr[index]) return;
      const n = arr.length;
      const anchor = index > 0 ? arr[index - 1] : closed ? arr[n - 1] : arr[1];
      const target = e.snap({ from: anchor ?? null, free: e.shift, ignore: [arr[index]] }).point;
      arr[index] = { x: target.x, y: target.y };
    },
  });
  pts.forEach((p, i) => {
    out.push({ p: { ...p }, kind: 'corner', cursor: 'crosshair', drag: () => vertexDrag(i) });
  });
  if (insert) {
    const n = closed ? pts.length : pts.length - 1;
    for (let i = 0; i < n; i++) {
      const a = pts[i];
      const b = pts[(i + 1) % pts.length];
      if (dist(a, b) * app.editor.zoom < 28) continue;
      out.push({
        p: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
        kind: 'edge',
        cursor: 'copy',
        drag: () => {
          const arr = live(app.store.data);
          if (arr) arr.splice(i + 1, 0, { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
          return vertexDrag(i + 1);
        },
      });
    }
  }
  return out;
}

/** Length dimensions along each segment (selection overlay). */
export function segmentDimensions(app: App, d: DrawingBuilder, pts: Vec2[], closed: boolean, offset = 0): void {
  const n = closed ? pts.length : pts.length - 1;
  for (let i = 0; i < n; i++) lengthDimension(app, d, pts[i], pts[(i + 1) % pts.length], offset);
}

// ---------------------------------------------------------------------------
// Generic polyline entity

export interface PolyEntityConfig<T extends { id: string; pts: Vec2[] }> {
  type: string;
  prefix: string;
  list(d: PlanData): T[] | undefined;
  ensureList(d: PlanData): T[];
  title(app: App, item: T): string;
  closed(item: T): boolean;
  /** Extra handles (e.g. fence gates). */
  extraHandles?(app: App, item: T): Handle[];
  overlay?(app: App, item: T, d: DrawingBuilder): void;
  /** Also move other data with the polyline (e.g. fence gates are relative, so nothing). */
  afterTransform?(item: T): void;
}

export function registerPolyEntity<T extends { id: string; pts: Vec2[] }>(cfg: PolyEntityConfig<T>): void {
  const find = (d: PlanData, id: string): T | undefined => cfg.list(d)?.find((x) => x.id === id);
  registerEntityType({
    id: cfg.type,
    title: (app, id) => {
      const it = find(app.store.data, id);
      return it ? cfg.title(app, it) : cfg.type;
    },
    exists: (app, id) => !!find(app.store.data, id),
    levelOf: (app) => siteLevelId(app.store.data),
    remove(d, id) {
      const l = cfg.list(d);
      if (l) {
        const i = l.findIndex((x) => x.id === id);
        if (i >= 0) l.splice(i, 1);
      }
    },
    translate(d, id, delta) {
      const it = find(d, id);
      if (!it) return;
      it.pts = it.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y }));
      cfg.afterTransform?.(it);
    },
    rotate(d, id, angle, about) {
      const it = find(d, id);
      if (!it) return;
      it.pts = it.pts.map((p) => rotatePoint(p, about, angle));
      cfg.afterTransform?.(it);
    },
    copy: (app, id) => find(app.store.data, id) ?? null,
    paste(d, data, _levelId, delta) {
      const src = data as T;
      if (!src || !Array.isArray(src.pts)) return null;
      const it = { ...clone(src), id: newId(cfg.prefix), pts: src.pts.map((p) => ({ x: p.x + delta.x, y: p.y + delta.y })) } as T;
      cfg.ensureList(d).push(it);
      return it.id;
    },
    handles(app, id) {
      const it = find(app.store.data, id);
      if (!it) return [];
      const hs = polyHandles(app, it.pts, cfg.closed(it), (d) => find(d, id)?.pts);
      if (cfg.extraHandles) hs.push(...cfg.extraHandles(app, it));
      return hs;
    },
    open: (app) => app.ui.showPanel('properties'),
    overlay(app, id, d) {
      const it = find(app.store.data, id);
      if (it && cfg.overlay) cfg.overlay(app, it, d);
    },
  });
}

/** Edit one item of a site list as a single undo step. */
export function editItem<T extends { id: string }>(app: App, list: (d: PlanData) => T[] | undefined, id: string, fn: (it: T, d: PlanData) => void): void {
  app.store.commit((d) => {
    const it = list(d)?.find((x) => x.id === id);
    if (it) fn(it, d);
  });
}

/** Label position for a polygon or polyline. */
export function labelAt(pts: Vec2[], closed: boolean): Vec2 {
  if (closed) return centroidOf(pts);
  const mid = Math.floor((pts.length - 1) / 2);
  const a = pts[mid];
  const b = pts[Math.min(mid + 1, pts.length - 1)];
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

// ---------------------------------------------------------------------------
// Toolbar icons (16 × 16)

const svg = (body: string): string => `<svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${body}</svg>`;

export const ICONS = {
  perimeter: svg('<path d="M2 3.5h12v9H2z" stroke-dasharray="3 1.6"/><path d="M4 10c2-3 4-1 5-3s3-2 4-1" stroke-width="1"/>'),
  buildTerrain: svg('<path d="M1.5 13 6 6l2.5 3.5L10.5 7l4 6z" fill="currentColor" fill-opacity=".18"/><path d="M12 2.5v3M10.5 4h3"/>'),
  elevPoint: svg('<circle cx="8" cy="8" r="3.2"/><path d="M8 2v12M2 8h12" stroke-width="1"/>'),
  elevLine: svg('<path d="M1.5 11c2.5-4 4.5 1 6.5-3s4.5-3 6.5-3" stroke-dasharray="4 1.5 1 1.5"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/>'),
  hill: svg('<path d="M1.5 13c3-1 3.5-8 6.5-8s3.5 7 6.5 8"/><path d="M1 13.5h14" stroke-width="1"/>'),
  valley: svg('<path d="M1.5 4c3 1 3.5 8 6.5 8s3.5-7 6.5-8"/><path d="M1 3.5h14" stroke-width="1"/>'),
  flat: svg('<path d="M1.5 13 5 7h6l3.5 6"/><path d="M5 7h6" stroke-width="2"/>'),
  raised: svg('<path d="M1.5 13 4.5 8.5c1-.8 6-.8 7 0L14.5 13"/><path d="M8 2.5v4M6.5 4 8 2.5 9.5 4"/>'),
  lowered: svg('<path d="M1.5 6 4.5 10.5c1 .8 6 .8 7 0L14.5 6"/><path d="M8 7.5v-4M6.5 6 8 7.5 9.5 6"/>'),
  property: svg('<path d="M2 3h12v10H2z" stroke-dasharray="5 1.5 1 1.5"/><circle cx="2" cy="3" r="1.2" fill="currentColor"/>'),
  bearings: svg('<path d="M8 14V2M8 2l-2 3M8 2l2 3"/><path d="M8 9l5-3" stroke-dasharray="2 1.3"/><path d="M8 6.5a2.5 2.5 0 0 1 2 .6" stroke-width="1"/>'),
  driveway: svg('<path d="M5 15 6.5 1M11 15 9.5 1"/><path d="M8 13v-2M8 8V6M8 3V1.5" stroke-width="1"/>'),
  sidewalk: svg('<path d="M1.5 6h13M1.5 10h13"/><path d="M5 6v4M9 6v4M13 6v4" stroke-width="1"/>'),
  path: svg('<ellipse cx="4" cy="12" rx="2" ry="1.4"/><ellipse cx="8" cy="8.5" rx="2" ry="1.4"/><ellipse cx="12" cy="4.5" rx="2" ry="1.4"/>'),
  paved: svg('<path d="M2 4 9 2l5 4-2 8-9-1z" fill="currentColor" fill-opacity=".18"/><path d="M5 3v10M9 2.5v11" stroke-width=".8"/>'),
  fence: svg('<path d="M3 14V4l1-1.5L5 4v10M8 14V4l1-1.5L10 4v10M13 14V4"/><path d="M1.5 6.5h13M1.5 11h13"/>'),
  elevSpline: svg('<path d="M1.5 12c2-6 5-7 6.5-4s4.5 2 6.5-5" stroke-dasharray="4 1.5 1 1.5"/><circle cx="8" cy="8" r="1.2" fill="currentColor"/>'),
  elevRegion: svg('<path d="M2.5 3.5h11v9h-11z" stroke-dasharray="4 1.5 1 1.5" fill="currentColor" fill-opacity=".12"/><path d="M5 8h6" stroke-width="1.6"/>'),
  terrainBreak: svg('<path d="M2 13 14 3" stroke-dasharray="2.5 2"/><path d="M3.5 9.5l2 2M7 6.5l2 2M10.5 3.5l2 2" stroke-width="1"/>'),
  hole: svg('<path d="M2 4h12v9H2z" stroke-dasharray="3 1.6"/><path d="M5 6.5h6v4H5z" fill="currentColor" fill-opacity=".45"/>'),
  refPoint: svg('<circle cx="8" cy="8" r="3.4"/><path d="M8 1.5v4M8 10.5v4M1.5 8h4M10.5 8h4"/>'),
  refPointRemove: svg('<circle cx="7" cy="7" r="3"/><path d="M7 1.5v3M7 9.5v3M1.5 7h3M9.5 7h3"/><path d="M10.5 10.5l4 4M14.5 10.5l-4 4" stroke-width="1.5"/>'),
  gardenBed: svg('<path d="M2 11c0-3 3-5 6-5s6 2 6 5z" fill="currentColor" fill-opacity=".25"/><path d="M5 7.5V5M8 6V3M11 7.5V5" stroke-width="1"/><circle cx="8" cy="2.6" r="1"/>'),
  pond: svg('<path d="M2.5 9c0-3 3-5 6-5s5 2 5 4-2 4.5-6 4.5S2.5 11 2.5 9z" fill="currentColor" fill-opacity=".22"/><path d="M5 8.5c1-.8 2-.8 3 0s2 .8 3 0" stroke-width="1"/>'),
  grass: svg('<path d="M2 13.5h12"/><path d="M3.5 13.5 3 8M6 13.5 6.5 6M8.5 13.5 8 7.5M11 13.5l.8-6M13 13.5 13.5 9" stroke-width="1"/>'),
  stepping: svg('<ellipse cx="4" cy="12" rx="2.2" ry="1.4" fill="currentColor" fill-opacity=".25"/><ellipse cx="8.5" cy="8.5" rx="2.2" ry="1.4" fill="currentColor" fill-opacity=".25"/><ellipse cx="12.5" cy="4.5" rx="2" ry="1.3" fill="currentColor" fill-opacity=".25"/>'),
  roundFeature: svg('<circle cx="8" cy="8" r="5.5" fill="currentColor" fill-opacity=".18"/>'),
  kidney: svg('<path d="M3 4.5C3 3 5 2.5 8 3s5 1.5 5 4-2 6-5 6-3-2-3.5-3.5S3 7 3 4.5z" fill="currentColor" fill-opacity=".18"/>'),
  drivewayPoly: svg('<path d="M4 15 5.5 3h5L12 15z" fill="currentColor" fill-opacity=".18"/><circle cx="5.5" cy="3" r="1" fill="currentColor"/><circle cx="12" cy="15" r="1" fill="currentColor"/>'),
  drivewaySpline: svg('<path d="M4 15c0-5 4-6 4-9s-1-4-1-5M10 15c0-5 4-6 4-9s-1-4-1-5"/>'),
  terrainWall: svg('<path d="M1.5 12c3-2 6-2 13-1" stroke-width="1"/><path d="M2 12V6.5c3-2 6-2 12-1V11" fill="currentColor" fill-opacity=".2"/>'),
  curb: svg('<path d="M1.5 12.5h13"/><path d="M2 12.5v-3h12v3" fill="currentColor" fill-opacity=".25"/>'),
  retaining: svg('<path d="M1.5 6h6v8"/><path d="M7.5 14h7"/><path d="M6 6v8h3V6z" fill="currentColor" fill-opacity=".3"/>'),
  importData: svg('<path d="M8 2v7M5 6l3 3 3-3"/><circle cx="3.5" cy="13" r="1" fill="currentColor"/><circle cx="8" cy="12" r="1" fill="currentColor"/><circle cx="12.5" cy="13.5" r="1" fill="currentColor"/>'),
};
