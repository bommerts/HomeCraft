// Object Snaps for dimension, text and CAD tools (Chief [M p.190]):
// endpoints and wall corners, midpoints, centres, quadrants, intersections,
// door/window and object points, perpendicular (from the last point), wall
// surfaces and "on object" (nearest point of a CAD line, arc or circle),
// then the editor's own snapping (angles, wall centerlines, grid). Snaps on
// the model carry the anchor that makes a dimension point associative.
// Edit > Snap Settings > Object Snaps turns the object snaps off.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { holdAngles } from '../../core/editor2d';
import { add, closestOnSegment, dist, dot, lineIntersect, scale, sub, type Vec2 } from '../../core/geometry';
import { viewColors } from '../../core/view-colors';
import { arcThrough, intersectPieces, nearestOnPiece, perpendicularFoot, shapePieces, type Piece } from '../cad-tools/geom';
import { anchorWorld } from './data';
import { faceAnchor, faceLines, snapCandidates, type AnchorWorld, type SnapCandidate, type SnapKind } from './anchors';
import type { DimAnchor } from './types';

export type AnnoSnapKind = SnapKind | 'mid' | 'center' | 'quadrant' | 'intersection' | 'perp' | 'nearest' | 'angle' | 'grid' | 'wall' | 'point';

export interface AnnoSnap {
  point: Vec2;
  kind: AnnoSnapKind;
  anchor?: DimAnchor;
  /** The CAD shape snapped to (nearest / perpendicular / midpoint), for tools that need it. */
  shapeId?: string;
}

interface Cand {
  p: Vec2;
  kind: AnnoSnapKind;
  anchor?: DimAnchor;
  shapeId?: string;
}

const SNAP_PX = 12;
/** Snaps nearer than this (screen px) to each other: the higher priority wins. */
const TIE_PX = 2.5;
const PRIORITY: Partial<Record<AnnoSnapKind, number>> = {
  joint: 0,
  corner: 0,
  cad: 0,
  point: 0,
  center: 1,
  intersection: 1,
  opening: 2,
  object: 2,
  quadrant: 3,
  mid: 3,
};

interface SnapSet {
  points: Cand[];
  pieces: { piece: Piece; shapeId?: string; wall?: { id: string; side: 1 | -1 } }[];
}

const cache = new WeakMap<AnchorWorld, SnapSet>();

function snapSet(world: AnchorWorld): SnapSet {
  let s = cache.get(world);
  if (s) return s;
  // CAD points from the model: circle, ellipse and arc centres are Center snaps, other points ends.
  const kindOf = (c: SnapCandidate): AnnoSnapKind => {
    if (c.anchor?.k !== 'cad') return c.kind;
    const sh = world.cad.get(c.anchor.id);
    if (!sh) return c.kind;
    if ((sh.kind === 'circle' || sh.kind === 'ellipse') && c.anchor.i === 0) return 'center';
    if (sh.kind === 'arc' && c.anchor.i === 3) return 'center';
    return c.kind;
  };
  const points: Cand[] = snapCandidates(world).map((c: SnapCandidate) => {
    const kind = kindOf(c);
    return { p: c.p, kind, anchor: c.anchor, shapeId: kind === 'center' && c.anchor?.k === 'cad' ? c.anchor.id : undefined };
  });
  const pieces: SnapSet['pieces'] = [];
  for (const sh of world.cad.values()) {
    const ps = shapePieces(sh);
    for (const pc of ps) pieces.push({ piece: pc, shapeId: sh.id });
    // Midpoints of straight edges, centres and quadrants of arcs and circles.
    for (const pc of ps) {
      if (pc.kind === 'line' && pc.edge >= 0) points.push({ p: scale(add(pc.a, pc.b), 0.5), kind: 'mid', shapeId: sh.id });
    }
    if (sh.kind === 'circle') {
      const c = sh.pts[0];
      const r = sh.r ?? 0;
      for (const [dx, dy] of [
        [1, 0],
        [-1, 0],
        [0, 1],
        [0, -1],
      ])
        points.push({ p: { x: c.x + dx * r, y: c.y + dy * r }, kind: 'quadrant', shapeId: sh.id });
    } else if (sh.kind === 'arc' && sh.pts.length === 3) {
      // The middle of the arc (its centre comes from the model's CAD points above).
      const a = arcThrough(sh.pts[0], sh.pts[1], sh.pts[2]);
      if (a) points.push({ p: { x: a.c.x + Math.cos((a.a0 + a.a1) / 2) * a.r, y: a.c.y + Math.sin((a.a0 + a.a1) / 2) * a.r }, kind: 'mid', shapeId: sh.id });
    }
  }
  const cadCount = pieces.length;
  for (const f of faceLines(world)) pieces.push({ piece: { kind: 'line', a: f.a, b: f.b, edge: -1 }, wall: { id: f.wall.id, side: f.side } });
  // Midpoints of wall faces.
  for (const f of faceLines(world)) {
    const m = scale(add(f.a, f.b), 0.5);
    points.push({ p: m, kind: 'mid', anchor: faceAnchor(f.wall, f.side, m) });
  }
  // Intersections: CAD with CAD, and CAD with wall surfaces (capped for huge drawings).
  if (cadCount <= 1500) {
    for (let i = 0; i < cadCount; i++) {
      for (let j = i + 1; j < pieces.length; j++) {
        const A = pieces[i];
        const B = pieces[j];
        if (A.shapeId && A.shapeId === B.shapeId && A.piece.kind === 'line' && B.piece.kind === 'line') {
          // Neighbouring edges of one polyline meet at a vertex already.
          if (Math.abs(A.piece.edge - B.piece.edge) <= 1) continue;
        }
        for (const x of intersectPieces(A.piece, B.piece)) points.push({ p: x, kind: 'intersection', shapeId: A.shapeId });
      }
    }
  }
  s = { points, pieces };
  cache.set(world, s);
  return s;
}

/** Extra snap points by floor (e.g. temporary CAD points), registered by other modules. */
export const extraSnapSources: ((levelId: string) => Vec2[])[] = [];

/** Is Edit > Snap Settings > Object Snaps on? */
export function objectSnapsOn(app: App): boolean {
  return app.prefs.get('snapObjects') !== false;
}

/**
 * Snap a plan point for an annotation or CAD tool. `from` enables angle
 * steps from that point (Chief hold keys: Shift 45°/90°, Ctrl free) and
 * perpendicular snaps. `objects: false` limits object snaps to wall corners.
 */
export function annoSnap(app: App, p: Vec2, opts: { from?: Vec2 | null; free?: boolean; objects?: boolean; ignore?: string } = {}): AnnoSnap {
  const zoom = Math.max(app.editor.zoom, 0.01);
  const tol = SNAP_PX / zoom;
  const tie = TIE_PX / zoom;
  const world = anchorWorld(app, app.levelId);
  const objSnaps = objectSnapsOn(app);
  if (objSnaps) {
    const set = snapSet(world);
    let best: Cand | null = null;
    let bestD = tol;
    const extra: Cand[] = [];
    for (const src of extraSnapSources) for (const q of src(app.levelId)) extra.push({ p: q, kind: 'point' });
    for (const c of extra.length ? [...extra, ...set.points] : set.points) {
      if (opts.objects === false && c.kind !== 'joint' && c.kind !== 'corner') continue;
      if (opts.ignore && c.shapeId === opts.ignore && c.kind !== 'intersection') continue;
      const d = dist(c.p, p);
      if (d > tol) continue;
      if (!best || d < bestD - tie || (d < bestD + tie && (PRIORITY[c.kind] ?? 4) < (PRIORITY[best.kind] ?? 4))) {
        best = c;
        bestD = Math.min(d, bestD);
      }
    }
    if (best) return { point: { ...best.p }, kind: best.kind, anchor: best.anchor, shapeId: best.shapeId };
    if (opts.from && opts.objects !== false) {
      // Perpendicular from the last point to a CAD line or wall surface.
      let perp: AnnoSnap | null = null;
      let perpD = tol;
      for (const x of set.pieces) {
        if (opts.ignore && x.shapeId === opts.ignore) continue;
        const f = perpendicularFoot(x.piece, opts.from);
        if (!f || dist(f, opts.from) < 0.5) continue;
        const d = dist(f, p);
        if (d < perpD) {
          perpD = d;
          perp = { point: f, kind: 'perp', shapeId: x.shapeId, anchor: x.wall ? faceAnchor(world.ix.walls.get(x.wall.id)!, x.wall.side, f) : undefined };
        }
      }
      if (perp) return perp;
    }
  }
  const faces = objSnaps ? faceLines(world) : [];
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
  if (objSnaps) {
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
    // On Object: the nearest point of a CAD line, arc or circle.
    for (const x of snapSet(world).pieces) {
      if (!x.shapeId || x.shapeId === opts.ignore) continue;
      const n = nearestOnPiece(x.piece, p);
      if (n.d < surfD) {
        surfD = n.d;
        surf = { point: { x: Math.round(n.point.x * 1000) / 1000, y: Math.round(n.point.y * 1000) / 1000 }, kind: 'nearest', shapeId: x.shapeId };
      }
    }
    if (surf) return surf;
  }
  const r = app.editor.snap(p, { from: opts.from ?? null, free: opts.free, joints: false, points: false });
  return { point: r.point, kind: r.kind === 'wall' ? 'wall' : r.kind === 'angle' ? 'angle' : 'grid' };
}

/** A small on-screen marker showing what a snap locked onto (Chief's snap indicators). */
export function drawSnapMarker(app: App, d: DrawingBuilder, s: AnnoSnap | null): void {
  if (!s) return;
  const px = 1 / Math.max(app.editor.zoom, 0.01);
  const p = s.point;
  let color = '#ff00ff';
  try {
    color = viewColors(app.prefs).snap;
  } catch {
    /* default */
  }
  const r = 5 * px;
  const stroke = { color, width: 1.5 };
  const box = (k: number): Vec2[] => [add(p, { x: -k, y: -k }), add(p, { x: k, y: -k }), add(p, { x: k, y: k }), add(p, { x: -k, y: k })];
  switch (s.kind) {
    case 'joint':
    case 'corner':
    case 'cad':
      // Endpoint: a square.
      d.polygon(box(r), { stroke });
      break;
    case 'mid':
      d.polygon([add(p, { x: 0, y: -r * 1.2 }), add(p, { x: r * 1.1, y: r * 0.8 }), add(p, { x: -r * 1.1, y: r * 0.8 })], { stroke });
      break;
    case 'center':
    case 'object':
      d.circle(p, r, { stroke });
      break;
    case 'quadrant':
    case 'opening':
    case 'point':
      d.polygon([add(p, { x: 0, y: -r * 1.2 }), add(p, { x: r * 1.2, y: 0 }), add(p, { x: 0, y: r * 1.2 }), add(p, { x: -r * 1.2, y: 0 })], { stroke });
      break;
    case 'intersection':
    case 'surface':
    case 'wall':
      d.line(add(p, { x: -r, y: -r }), add(p, { x: r, y: r }), stroke);
      d.line(add(p, { x: r, y: -r }), add(p, { x: -r, y: r }), stroke);
      break;
    case 'perp':
      d.line(add(p, { x: -r, y: r }), add(p, { x: r, y: r }), stroke);
      d.line(add(p, { x: 0, y: r }), add(p, { x: 0, y: -r }), stroke);
      break;
    case 'nearest':
      d.circle(p, r * 0.45, { fill: color });
      d.polygon(box(r), { stroke: { color, width: 1 } });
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
