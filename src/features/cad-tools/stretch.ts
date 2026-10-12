// Edit > Stretch CAD (Chief X18 [M p.300]): drag a rectangle through the
// CAD you want to reshape, then drag its Move handle (or anywhere inside
// it): every CAD point inside moves, so lines and polylines crossing an
// edge stretch or contract and shapes wholly inside move. Circles,
// ellipses and points move when their centre is inside; text, callouts,
// markers and notes move but are not reshaped. Each drag is one undo step;
// the rectangle stays for further stretches until Esc.

import type { App } from '../../core/app';
import { add, sub, type Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { registerTool } from '../../core/registry';
import { SELECT_COLOR } from '../../core/render2d';
import { formatLength } from '../../core/units';
import { annoSnap, drawSnapMarker, type AnnoSnap } from '../annotations/snapping';
import { r3 } from './data';
import { rectCorners } from './geom';

interface Box {
  a: Vec2;
  b: Vec2;
}

const inBox = (p: Vec2, box: Box): boolean => p.x >= Math.min(box.a.x, box.b.x) - 1e-6 && p.x <= Math.max(box.a.x, box.b.x) + 1e-6 && p.y >= Math.min(box.a.y, box.b.y) - 1e-6 && p.y <= Math.max(box.a.y, box.b.y) + 1e-6;

/** A change to apply for a drag of `delta` (from the values at the start of the drag). */
type Mover = (d: PlanData, delta: Vec2) => void;

/** What a stretch through `box` moves on a floor: CAD points inside it, and annotations whose anchor is inside. */
export function stretchMovers(data: PlanData, levelId: string, box: Box): Mover[] {
  const out: Mover[] = [];
  const movePts = (pts: Vec2[], idx: number[]): ((dst: Vec2[], delta: Vec2) => void) => {
    const orig = idx.map((i) => ({ ...pts[i] }));
    return (dst, delta) => idx.forEach((i, k) => (dst[i] = r3(add(orig[k], delta))));
  };
  for (const s of data.cadShapes ?? []) {
    if (s.levelId !== levelId || !s.pts.length) continue;
    const whole = s.kind === 'circle' || s.kind === 'ellipse' || s.kind === 'point';
    const idx = whole ? (inBox(s.pts[0], box) ? s.pts.map((_, i) => i) : []) : s.pts.map((p, i) => (inBox(p, box) ? i : -1)).filter((i) => i >= 0);
    if (!idx.length) continue;
    const mv = movePts(s.pts, idx);
    const moveAll = idx.length === s.pts.length;
    const id = s.id;
    out.push((d, delta) => {
      const x = d.cadShapes?.find((q) => q.id === id);
      if (!x) return;
      mv(x.pts, delta);
      // A rectangle stretched on one side is still a rectangle; a box keeps its right angles.
      if (!moveAll && x.rect && x.pts.length === 4 && !(Math.abs(delta.x) < 1e-9 || Math.abs(delta.y) < 1e-9)) delete x.rect;
    });
  }
  for (const a of data.annotations ?? []) {
    if (a.levelId !== levelId) continue;
    const id = a.id;
    if ('pts' in a && Array.isArray(a.pts)) {
      const idx = a.pts.map((p, i) => (inBox(p, box) ? i : -1)).filter((i) => i >= 0);
      if (!idx.length) continue;
      const mv = movePts(a.pts, idx);
      out.push((d, delta) => {
        const x = d.annotations?.find((q) => q.id === id) as { pts?: Vec2[] } | undefined;
        if (x?.pts) mv(x.pts, delta);
      });
      continue;
    }
    if (!('at' in a) || !inBox(a.at, box)) continue;
    // Moved, not reshaped: the text with its leaders, a callout or note with its tip.
    const at = { ...a.at };
    const tip = 'tip' in a ? { ...a.tip } : null;
    const leaders = a.kind === 'text' ? (a.leaders ?? []).map((l) => l.pts.map((p) => ({ ...p }))) : [];
    out.push((d, delta) => {
      const x = d.annotations?.find((q) => q.id === id);
      if (!x || !('at' in x)) return;
      x.at = r3(add(at, delta));
      if (tip && 'tip' in x && a.kind !== 'label') x.tip = r3(add(tip, delta));
      if (x.kind === 'text') x.leaders?.forEach((l, i) => (l.pts = (leaders[i] ?? l.pts).map((p) => r3(add(p, delta)))));
    });
  }
  return out;
}

const st = {
  box: null as Box | null,
  mode: 'none' as 'none' | 'box' | 'move',
  start: null as Vec2 | null,
  delta: { x: 0, y: 0 } as Vec2,
  movers: [] as Mover[],
  hover: null as AnnoSnap | null,
};

function reset(app: App): void {
  if (st.mode === 'move' && app.store.previewing) app.store.cancelPreview();
  st.box = null;
  st.mode = 'none';
  st.start = null;
  st.movers = [];
  st.delta = { x: 0, y: 0 };
}

const moveHandle = (box: Box): Vec2 => ({ x: (box.a.x + box.b.x) / 2, y: (box.a.y + box.b.y) / 2 });

registerTool({
  id: 'edit-stretch-cad',
  label: 'Stretch CAD',
  menu: 'Edit',
  order: 300,
  cursor: 'crosshair',
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 4.5h8v7h-8z" fill="none" stroke="currentColor" stroke-dasharray="2 1.5"/><path d="M5 8h9.5M12 5.5 14.5 8 12 10.5" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>',
  description: 'Drag a rectangle through CAD objects, then drag its Move handle: the points inside move, so the objects stretch.',
  hint: () =>
    st.mode === 'move'
      ? `Stretching ${formatLength(Math.hypot(st.delta.x, st.delta.y))}. Release to finish.`
      : st.box
        ? 'Drag the rectangle\'s Move handle (or inside it) to stretch the CAD it crosses; drag outside for a new rectangle. Esc ends.'
        : 'Drag a rectangle through the CAD objects to stretch: an edge must cross them, the opposite edge pass outside.',
  deactivate: (app) => reset(app),
  pointerDown(app, e) {
    if (e.button !== 0) {
      reset(app);
      return;
    }
    const s = annoSnap(app, e.p, { free: true });
    if (st.box && inBox(e.p, st.box)) {
      st.mode = 'move';
      st.start = s.point;
      st.delta = { x: 0, y: 0 };
      st.movers = stretchMovers(app.store.data, app.levelId, st.box);
      app.store.beginPreview();
      return;
    }
    st.mode = 'box';
    st.start = s.point;
    st.box = null;
  },
  pointerMove(app, e) {
    if (st.mode === 'move' && st.start) {
      st.hover = annoSnap(app, e.p, { from: st.start, free: e.shift });
      st.delta = sub(st.hover.point, st.start);
      const delta = st.delta;
      app.store.preview((d) => st.movers.forEach((m) => m(d, delta)));
      return;
    }
    st.hover = annoSnap(app, e.p, { free: true });
    if (st.mode === 'box' && st.start) st.box = { a: st.start, b: st.hover.point };
  },
  pointerUp(app) {
    if (st.mode === 'move') {
      app.store.endPreview();
      if (st.box) st.box = { a: add(st.box.a, st.delta), b: add(st.box.b, st.delta) };
      st.mode = 'none';
      st.movers = [];
      st.delta = { x: 0, y: 0 };
      return;
    }
    if (st.mode === 'box') {
      st.mode = 'none';
      const b = st.box;
      if (!b || Math.abs(b.a.x - b.b.x) < 1 || Math.abs(b.a.y - b.b.y) < 1) st.box = null;
    }
  },
  keyDown(app, e) {
    if (e.key !== 'Escape') return false;
    if (st.box || st.mode !== 'none') {
      reset(app);
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const box = st.box;
    if (box) {
      const shown = st.mode === 'move' ? { a: add(box.a, st.delta), b: add(box.b, st.delta) } : box;
      d.polygon(rectCorners(shown.a, shown.b), { stroke: { color: SELECT_COLOR, width: 1.25, dash: [6, 4] }, fill: 'rgba(10,100,255,0.05)' });
      if (st.mode !== 'box') {
        const c = moveHandle(shown);
        const k = 5 / Math.max(app.editor.zoom, 0.05);
        d.polygon(rectCorners({ x: c.x - k, y: c.y - k }, { x: c.x + k, y: c.y + k }), { fill: '#ffffff', stroke: { color: SELECT_COLOR, width: 1.25 } });
        d.line({ x: c.x - k * 0.6, y: c.y }, { x: c.x + k * 0.6, y: c.y }, { color: SELECT_COLOR, width: 1 });
        d.line({ x: c.x, y: c.y - k * 0.6 }, { x: c.x, y: c.y + k * 0.6 }, { color: SELECT_COLOR, width: 1 });
      }
    }
    if (st.mode !== 'move') drawSnapMarker(app, d, st.hover);
  },
});
