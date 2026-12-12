// Drawing CAD shapes into the display list (so they print and export), with
// arrowheads on open ends. Infinite construction lines are extended across
// the view by an on-screen overlay (never printed), and temporary CAD points
// show as small crosses.

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, dist, norm, scale, sub, type Vec2 } from '../../core/geometry';
import { registerDrawer, registerOverlay, registerSnapPoints } from '../../core/registry';
import { drawMark } from '../annotations/draw';
import { arcThrough, shapeOutline, shapeSnapPoints, splinePoints } from './geom';
import { cadDefaultsOf, shapeLayer, tempPoints } from './data';
import { CAD_COLOR, DASHES, type CadArrow, type CadShape } from './types';

export const PICK_CAD = 4;

export function strokeOf(s: Pick<CadShape, 'color' | 'weight' | 'dash' | 'construction'>, color?: string): Stroke {
  const st: Stroke = { color: color ?? s.color ?? (s.construction ? '#6f8fb3' : CAD_COLOR), width: s.weight ?? (s.construction ? 0.75 : 1) };
  const dash = DASHES[s.dash ?? (s.construction ? 'dashed' : 'solid')];
  if (dash) st.dash = dash;
  return st;
}

/** The ends of an open shape and the direction each points out of the shape. */
function openEnds(s: CadShape): { start: [Vec2, Vec2]; end: [Vec2, Vec2] } | null {
  let pts: Vec2[];
  if (s.kind === 'line' || s.kind === 'polyline') {
    if (s.kind === 'polyline' && s.closed) return null;
    pts = s.pts;
  } else if (s.kind === 'arc' || (s.kind === 'spline' && !s.closed)) pts = shapeOutline(s);
  else return null;
  if (pts.length < 2) return null;
  const n = pts.length;
  return { start: [pts[0], sub(pts[0], pts[1])], end: [pts[n - 1], sub(pts[n - 1], pts[n - 2])] };
}

function drawArrowHead(d: DrawingBuilder, at: Vec2, dir: Vec2, head: CadArrow | undefined, size: number, color: string): void {
  if (!head || head === 'none') return;
  drawMark(d, at, dir, head, size, color);
}

/** Draw a CAD shape (unfilled closed shapes only hit on their outline). */
export function drawShape(d: DrawingBuilder, s: CadShape, color?: string, arrowSize = 9): void {
  const stroke = strokeOf(s, color);
  switch (s.kind) {
    case 'line':
      if (s.pts.length >= 2) d.line(s.pts[0], s.pts[1], stroke);
      break;
    case 'polyline':
      if (s.closed && s.fill) d.polygon(s.pts, { fill: s.fill, stroke });
      else if (s.closed) d.poly([...s.pts, s.pts[0]], { stroke });
      else d.poly(s.pts, { stroke });
      break;
    case 'circle':
      d.circle(s.pts[0], s.r ?? 0, s.fill ? { stroke, fill: s.fill } : { stroke });
      break;
    case 'arc': {
      const a = s.pts.length === 3 ? arcThrough(s.pts[0], s.pts[1], s.pts[2]) : null;
      if (a) d.arc(a.c, a.r, a.a0, a.a1, { stroke, ccw: a.ccw });
      else if (s.pts.length >= 2) d.line(s.pts[0], s.pts[s.pts.length - 1], stroke);
      break;
    }
    case 'ellipse': {
      const pts = shapeOutline(s);
      d.polygon(pts, s.fill ? { fill: s.fill, stroke } : { stroke });
      break;
    }
    case 'spline': {
      const pts = splinePoints(s.pts, !!s.closed);
      if (s.closed) d.polygon(pts, s.fill ? { fill: s.fill, stroke } : { stroke });
      else d.poly(pts, { stroke });
      break;
    }
    case 'point': {
      const p = s.pts[0];
      const k = 3;
      d.line(add(p, { x: -k, y: -k }), add(p, { x: k, y: k }), stroke);
      d.line(add(p, { x: -k, y: k }), add(p, { x: k, y: -k }), stroke);
      if (s.label) d.text(add(p, { x: k * 1.6, y: 0 }), s.label, { size: 6, color: stroke.color, align: 'left', baseline: 'middle' });
      break;
    }
  }
  const ends = openEnds(s);
  if (ends) {
    drawArrowHead(d, ends.start[0], ends.start[1], s.arrowStart, arrowSize, stroke.color);
    drawArrowHead(d, ends.end[0], ends.end[1], s.arrowEnd, arrowSize, stroke.color);
  }
}

registerDrawer({
  id: 'cad',
  order: 75,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const size = cadDefaultsOf(app.store.data.settings).arrowSize;
    for (const s of app.store.data.cadShapes ?? []) {
      if (s.levelId !== level.id) continue;
      d.with({ layer: shapeLayer(s), ref: { type: 'cad', id: s.id }, pick: PICK_CAD }, () => {
        if (s.imageId && s.pts.length === 4) {
          const src = app.store.data.textures.find(t => t.id === s.imageId)?.dataUrl;
          if (src?.startsWith('data:image/jpeg;base64,')) {
            const [a, b, , c] = s.pts;
            d.image(src, a, dist(a, b), dist(a, c), { angle: Math.atan2(b.y - a.y, b.x - a.x) });
            return;
          }
        }
        drawShape(d, s, undefined, size);
      });
    }
  },
});

registerSnapPoints({
  id: 'cad',
  points(app, levelId) {
    const out: Vec2[] = [];
    for (const s of app.store.data.cadShapes ?? []) if (s.levelId === levelId) out.push(...shapeSnapPoints(s));
    for (const t of tempPoints) if (t.levelId === levelId) out.push(t.p);
    return out;
  },
});

// Infinite construction lines across the view, and temporary points (screen only).
registerOverlay({
  id: 'cad-construction',
  order: 2,
  draw(app, d) {
    const shapes = (app.store.data.cadShapes ?? []).filter((s) => s.levelId === app.levelId && s.construction && s.infinite && s.kind === 'line' && s.pts.length >= 2);
    const canvas = app.editor.canvas;
    if (shapes.length) {
      const a = app.editor.screenToPlan(0, 0);
      const b = app.editor.screenToPlan(canvas.clientWidth, canvas.clientHeight);
      const span = Math.hypot(b.x - a.x, b.y - a.y) * 2;
      const mid = scale(add(a, b), 0.5);
      for (const s of shapes) {
        const u = norm(sub(s.pts[1], s.pts[0]));
        const t = (mid.x - s.pts[0].x) * u.x + (mid.y - s.pts[0].y) * u.y;
        const c = add(s.pts[0], scale(u, t));
        d.line(sub(c, scale(u, span)), add(c, scale(u, span)), { ...strokeOf(s), width: 0.75 });
      }
    }
    const px = 1 / Math.max(app.editor.zoom, 0.02);
    for (const t of tempPoints) {
      if (t.levelId !== app.levelId) continue;
      const k = 4 * px;
      d.line(add(t.p, { x: -k, y: 0 }), add(t.p, { x: k, y: 0 }), { color: '#d4006e', width: 1.25 });
      d.line(add(t.p, { x: 0, y: -k }), add(t.p, { x: 0, y: k }), { color: '#d4006e', width: 1.25 });
    }
  },
});
