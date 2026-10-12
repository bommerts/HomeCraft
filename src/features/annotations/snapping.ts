// Snapping for dimension and annotation tools: real wall corners (centerline
// and faces), door/window sides and centres, object corners/edges/centres,
// CAD vertices, then wall surfaces, then the editor's own snapping (angles,
// wall centerlines, grid). Snaps carry the anchor that makes the dimension
// point associative.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { holdAngles } from '../../core/editor2d';
import { add, closestOnSegment, dist, dot, lineIntersect, scale, sub, type Vec2 } from '../../core/geometry';
import { anchorWorld } from './data';
import { faceAnchor, faceLines, snapCandidates, type AnchorWorld, type SnapCandidate, type SnapKind } from './anchors';
import type { DimAnchor } from './types';

export interface AnnoSnap {
  point: Vec2;
  kind: SnapKind | 'angle' | 'grid' | 'wall' | 'point';
  anchor?: DimAnchor;
}

const SNAP_PX = 12;
const candCache = new WeakMap<AnchorWorld, SnapCandidate[]>();

function candidates(world: AnchorWorld): SnapCandidate[] {
  let c = candCache.get(world);
  if (!c) candCache.set(world, (c = snapCandidates(world)));
  return c;
}

/** Snap a plan point for an annotation tool. `from` enables 15° angle steps (Chief hold keys: Shift 45°/90°, Ctrl free). */
export function annoSnap(app: App, p: Vec2, opts: { from?: Vec2 | null; free?: boolean; objects?: boolean } = {}): AnnoSnap {
  const tol = SNAP_PX / Math.max(app.editor.zoom, 0.01);
  const world = anchorWorld(app, app.levelId);
  let best: SnapCandidate | null = null;
  let bestD = tol;
  for (const c of candidates(world)) {
    if (opts.objects === false && c.kind !== 'joint' && c.kind !== 'corner') continue;
    const d = dist(c.p, p);
    if (d < bestD) {
      best = c;
      bestD = d;
    }
  }
  if (best) return { point: { ...best.p }, kind: best.kind, anchor: best.anchor };
  const faces = faceLines(world);
  const ha = holdAngles(opts.free);
  if (opts.from && !ha.free) {
    const from = opts.from;
    const step = ha.step ?? Math.PI / 12;
    const ang = Math.round(Math.atan2(p.y - from.y, p.x - from.x) / step) * step;
    const dir = { x: Math.cos(ang), y: Math.sin(ang) };
    const q = add(from, scale(dir, Math.max(0, dot(sub(p, from), dir))));
    let hit: AnnoSnap | null = null;
    let hitD = tol;
    for (const f of faces) {
      const e = sub(f.b, f.a);
      const x = lineIntersect(from, dir, f.a, e);
      if (!x) continue;
      const L2 = dot(e, e);
      const s = L2 > 1e-9 ? dot(sub(x, f.a), e) / L2 : -1;
      if (s < -1e-6 || s > 1 + 1e-6 || dot(sub(x, from), dir) < 0.5) continue;
      const d = dist(x, q);
      if (d < hitD) {
        hitD = d;
        hit = { point: x, kind: 'surface', anchor: faceAnchor(f.wall, f.side, x) };
      }
    }
    if (hit) return hit;
    const r = app.editor.snap(p, { from, free: false, joints: false, points: false });
    return { point: r.point, kind: r.kind === 'wall' ? 'wall' : 'angle' };
  }
  let surf: AnnoSnap | null = null;
  let surfD = tol;
  const g = Number(app.prefs.get('grid')) || 1;
  for (const f of faces) {
    const c = closestOnSegment(p, f.a, f.b);
    if (c.d < surfD) {
      surfD = c.d;
      // Land on whole grid units along the face (measured from its start), like wall snapping.
      const L = dist(f.a, f.b);
      const sAlong = Math.max(0, Math.min(L, Math.round((c.t * L) / g) * g));
      const q = L > 0 ? add(f.a, scale(sub(f.b, f.a), sAlong / L)) : c.point;
      const pt = { x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 };
      surf = { point: pt, kind: 'surface', anchor: faceAnchor(f.wall, f.side, pt) };
    }
  }
  if (surf) return surf;
  const r = app.editor.snap(p, { from: opts.from ?? null, free: opts.free, joints: false, points: false });
  return { point: r.point, kind: r.kind === 'wall' ? 'wall' : r.kind === 'angle' ? 'angle' : 'grid' };
}

const MARK_COLORS: Record<AnnoSnap['kind'], string> = {
  joint: '#16a34a',
  corner: '#16a34a',
  surface: '#d97706',
  wall: '#d97706',
  opening: '#9333ea',
  object: '#0e7490',
  cad: '#9333ea',
  point: '#9333ea',
  angle: '#2f7de1',
  grid: '#2f7de1',
};

/** A small on-screen marker showing what a snap locked onto (tool overlays). */
export function drawSnapMarker(app: App, d: DrawingBuilder, s: AnnoSnap | null): void {
  if (!s) return;
  const px = 1 / Math.max(app.editor.zoom, 0.01);
  const p = s.point;
  const color = MARK_COLORS[s.kind];
  const r = 5 * px;
  const stroke = { color, width: 1.5 };
  switch (s.kind) {
    case 'joint':
    case 'corner':
      d.polygon([add(p, { x: -r, y: -r }), add(p, { x: r, y: -r }), add(p, { x: r, y: r }), add(p, { x: -r, y: r })], { stroke });
      break;
    case 'opening':
    case 'cad':
    case 'point':
      d.polygon([add(p, { x: 0, y: -r * 1.2 }), add(p, { x: r * 1.2, y: 0 }), add(p, { x: 0, y: r * 1.2 }), add(p, { x: -r * 1.2, y: 0 })], { stroke });
      break;
    case 'object':
      d.circle(p, r, { stroke });
      break;
    case 'surface':
    case 'wall':
      d.line(add(p, { x: -r, y: -r }), add(p, { x: r, y: r }), stroke);
      d.line(add(p, { x: r, y: -r }), add(p, { x: -r, y: r }), stroke);
      break;
    default:
      d.line(add(p, { x: -r * 1.3, y: 0 }), add(p, { x: r * 1.3, y: 0 }), stroke);
      d.line(add(p, { x: 0, y: -r * 1.3 }), add(p, { x: 0, y: r * 1.3 }), stroke);
  }
}

const lastPress = { t: -1e9, x: 0, y: 0 };

/**
 * True for the second press of a double-click (quick, same spot): click-by-
 * click tools ignore it so finishing with a double-click adds no extra point.
 * Call once at the start of each pointerDown.
 */
export function isRepeatPress(e: { screen: Vec2 }): boolean {
  const now = typeof performance !== 'undefined' ? performance.now() : Date.now();
  const rep = now - lastPress.t < 450 && Math.hypot(e.screen.x - lastPress.x, e.screen.y - lastPress.y) < 6;
  lastPress.t = now;
  lastPress.x = e.screen.x;
  lastPress.y = e.screen.y;
  return rep;
}
