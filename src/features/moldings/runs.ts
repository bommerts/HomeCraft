// Where a room's moldings run: along the inside faces of its walls (the
// room's inner polygon), broken at doors and cased openings (and at windows
// a molding would cross), behind base and tall cabinets, and along walls
// that have no face to trim (room dividers, railings). Pure path logic plus
// a store-level helper; no DOM or WebGL.

import { add, closestOnSegment, dot, norm, perp, pointInPolygon, samePoint, scale, sub, type Vec2 } from '../../core/geometry';
import { pointOnWall, type PlacedObject, type PlanStore, type Room, type Wall } from '../../core/model';
import { catalog, wallKindOf } from '../../core/registry';
import { frame } from '../../core/drawing';

/** A molding path along one side of the room: points on the wall faces and, per segment, the unit normal into the room. */
export interface MoldingRun {
  pts: Vec2[];
  normals: Vec2[];
  closed: boolean;
}

export interface EdgeGaps {
  /** No molding along this edge at all. */
  skip?: boolean;
  /** Intervals [from, to] in inches along the edge (from its start vertex) without molding. */
  gaps: [number, number][];
}

/** Pieces shorter than this are dropped (a sliver between a door casing and a corner). */
export const MIN_PIECE = 0.75;
const EPS = 1e-3;

/** The parts of [0, L] not covered by the gaps. */
export function freeIntervals(L: number, gaps: [number, number][]): [number, number][] {
  const g = gaps
    .map(([a, b]): [number, number] => [Math.max(0, Math.min(a, b)), Math.min(L, Math.max(a, b))])
    .filter(([a, b]) => b > a)
    .sort((x, y) => x[0] - y[0]);
  const out: [number, number][] = [];
  let at = 0;
  for (const [a, b] of g) {
    if (a > at) out.push([at, a]);
    at = Math.max(at, b);
  }
  if (at < L) out.push([at, L]);
  return out.filter(([a, b]) => b - a >= MIN_PIECE);
}

/**
 * Molding runs around a positive-area polygon (interior on the left of each
 * edge), one EdgeGaps per edge i (poly[i] -> poly[i+1]). Pieces that meet at
 * a corner join into one run (so the sweep mitres them); a polygon with no
 * gaps is one closed run.
 */
export function moldingRuns(polyIn: Vec2[], edgesIn: EdgeGaps[]): MoldingRun[] {
  // Drop zero-length edges (coincident vertices) so they don't break a run.
  const keep = polyIn.map((p, i) => Math.hypot(polyIn[(i + 1) % polyIn.length].x - p.x, polyIn[(i + 1) % polyIn.length].y - p.y) >= EPS);
  const poly = polyIn.filter((_, i) => keep[i]);
  const edges = edgesIn.filter((_, i) => keep[i]);
  const n = poly.length;
  if (n < 3) return [];
  interface Piece {
    edge: number;
    a: number;
    b: number;
    L: number;
  }
  const perEdge: Piece[][] = [];
  for (let i = 0; i < n; i++) {
    const L = Math.hypot(poly[(i + 1) % n].x - poly[i].x, poly[(i + 1) % n].y - poly[i].y);
    const e = edges[i] ?? { gaps: [] };
    perEdge.push(L < EPS || e.skip ? [] : freeIntervals(L, e.gaps).map(([a, b]) => ({ edge: i, a, b, L })));
  }
  const atStart = (p: Piece): boolean => p.a <= EPS;
  const atEnd = (p: Piece): boolean => p.b >= p.L - EPS;
  // A piece continues into the next edge's first piece through the corner.
  const continues = (p: Piece): boolean => {
    if (!atEnd(p)) return false;
    const next = perEdge[(p.edge + 1) % n][0];
    return !!next && atStart(next);
  };
  const order: Piece[] = perEdge.flat();
  if (!order.length) return [];
  const edgeLine = (i: number): { p: Vec2; u: Vec2; nIn: Vec2 } => {
    const p = poly[i];
    const u = norm(sub(poly[(i + 1) % n], p));
    return { p, u, nIn: perp(u) };
  };
  const pointAt = (piece: Piece, s: number): Vec2 => {
    const { p, u } = edgeLine(piece.edge);
    return add(p, scale(u, s));
  };

  // Closed loop: every edge is one full piece joined at every corner.
  if (perEdge.every((e) => e.length === 1) && order.every((p) => continues(p))) {
    return [{ pts: poly.map((p) => ({ ...p })), normals: poly.map((_, i) => edgeLine(i).nIn), closed: true }];
  }

  // Start each chain at a piece that the previous piece does not run into.
  const prevOf = new Map<Piece, Piece>();
  for (const p of order) if (continues(p)) prevOf.set(perEdge[(p.edge + 1) % n][0], p);
  const runs: MoldingRun[] = [];
  const used = new Set<Piece>();
  for (const start of order) {
    if (used.has(start) || prevOf.has(start)) continue;
    const pts: Vec2[] = [pointAt(start, start.a)];
    const normals: Vec2[] = [];
    let cur = start;
    for (;;) {
      used.add(cur);
      normals.push(edgeLine(cur.edge).nIn);
      pts.push(pointAt(cur, cur.b));
      if (!continues(cur)) break;
      const next = perEdge[(cur.edge + 1) % n][0];
      if (used.has(next)) break;
      cur = next;
    }
    runs.push({ pts, normals, closed: false });
  }
  return runs;
}

/** Total length of runs (along the wall faces). */
export function runsLength(runs: MoldingRun[]): number {
  let s = 0;
  for (const r of runs) {
    const m = r.closed ? r.pts.length : r.pts.length - 1;
    for (let i = 0; i < m; i++) {
      const a = r.pts[i];
      const b = r.pts[(i + 1) % r.pts.length];
      s += Math.hypot(b.x - a.x, b.y - a.y);
    }
  }
  return s;
}

// ---------------------------------------------------------------------------
// Rooms in a plan

/** Width of the flat casing the core door/window styles put around openings. */
export const CASING = 3.5;
/** Below a window's sill: the stool and apron. */
const APRON = 3.5;

/** Catalog categories whose objects hide moldings behind them (base, tall and bath cabinets). */
export function suppressesMoldings(category: string): boolean {
  const c = category.toLowerCase();
  if (!c.startsWith('cabinets')) return false;
  if (/\b(wall|upper)\b/.test(c)) return false;
  return /\b(base|full height|full-height|tall|pantry|bath|vanity|vanities|utility|island)\b/.test(c);
}

function overlaps(a0: number, a1: number, b0: number, b1: number): boolean {
  return a1 > b0 + 1e-6 && b1 > a0 + 1e-6;
}

/** Can a wall carry room moldings in the band [y0, y1]? (Not dividers, railings or walls lower than the molding.) */
function trimmable(wall: Wall, y1: number): boolean {
  const kind = wallKindOf(wall);
  return kind.hostsOpenings !== false && kind.snapsObjects !== false && wall.height >= y1 - 0.01;
}

/**
 * Gaps along one wall face from p to q (the room on its left): openings in
 * `wall` whose trim the band [y0, y1] would hit, and cabinets standing
 * against the face.
 */
function faceGaps(store: PlanStore, wall: Wall, p: Vec2, q: Vec2, y0: number, y1: number, cabinets: PlacedObject[]): [number, number][] {
  const u = norm(sub(q, p));
  const nIn = perp(u);
  const L = Math.hypot(q.x - p.x, q.y - p.y);
  const gaps: [number, number][] = [];
  for (const o of store.data.openings) {
    if (o.wallId !== wall.id) continue;
    const top = o.sill + o.height + CASING;
    const bottom = o.kind === 'window' ? o.sill - APRON : 0;
    if (!overlaps(bottom, top, y0, y1)) continue;
    const c = dot(sub(pointOnWall(wall, o.offset), p), u);
    const half = o.width / 2 + CASING;
    gaps.push([c - half, c + half]);
  }
  for (const o of cabinets) {
    const local = frame({ x: o.x, y: o.y }, o.rotation);
    const w = o.width / 2;
    const h = o.depth / 2;
    const corners = [local({ x: -w, y: -h }), local({ x: w, y: -h }), local({ x: w, y: h }), local({ x: -w, y: h })];
    const across = corners.map((c) => dot(sub(c, p), nIn));
    const along = corners.map((c) => dot(sub(c, p), u));
    // Its back (or side) must sit against this wall face, on the room side.
    if (Math.min(...across) > 3 || Math.max(...across) < 0.5) continue;
    const a = Math.min(...along);
    const b = Math.max(...along);
    if (b <= 0 || a >= L) continue;
    gaps.push([a, b]);
  }
  return gaps;
}

/**
 * Molding runs of a room for a molding occupying heights [y0, y1] above the
 * floor: along the inside faces of its walls, broken at openings whose trim
 * the molding would hit and behind molding-suppressing cabinets, skipping
 * walls without a face to trim (kinds that host no openings or objects,
 * e.g. room dividers) or lower than the molding. Walls standing inside the
 * room (a stub between two areas, a freestanding wall) are trimmed on every
 * face that looks into the room.
 */
export function roomRuns(store: PlanStore, room: Room, y0: number, y1: number): MoldingRun[] {
  const poly = room.inner;
  const n = poly.length;
  const cabinets: PlacedObject[] = store.objectsOn(room.levelId).filter((o) => {
    const item = catalog.get(o.catalogId);
    // An object's own Suppress Adjacent Room Moldings setting (e.g. a cabinet's) wins over its category.
    const own = (o.props as { suppressRoomMoldings?: boolean } | undefined)?.suppressRoomMoldings;
    return (own ?? (!!item && suppressesMoldings(item.category))) && overlaps(o.elevation, o.elevation + o.height, y0, y1);
  });
  const edges: EdgeGaps[] = [];
  for (let i = 0; i < n; i++) {
    const wall = store.wall(room.wallIds[i]);
    if (!wall || !trimmable(wall, y1)) {
      edges.push({ skip: true, gaps: [] });
      continue;
    }
    edges.push({ gaps: faceGaps(store, wall, poly[i], poly[(i + 1) % n], y0, y1, cabinets) });
  }
  const runs = moldingRuns(poly, edges);
  runs.push(...innerWallRuns(store, room, y0, y1, cabinets));
  return runs;
}

/** Runs around walls that stand inside a room without bounding it. */
function innerWallRuns(store: PlanStore, room: Room, y0: number, y1: number, cabinets: PlacedObject[]): MoldingRun[] {
  const bounding = new Set(room.wallIds);
  const walls = store.wallsOn(room.levelId);
  const others = store.rooms(room.levelId).filter((r) => r.id !== room.id);
  const outlines = store.outlines(room.levelId);
  const runs: MoldingRun[] = [];
  for (const w of walls) {
    if (bounding.has(w.id) || !trimmable(w, y1)) continue;
    const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
    if (!pointInPolygon(mid, room.inner)) continue;
    const o = outlines.get(w.id);
    if (!o) continue;
    // Around the wall with its outside on the left of every edge: left face, end b, right face, end a.
    const quad = [o.aLeft, o.bLeft, o.bRight, o.aRight];
    const joined = (p: Vec2): boolean => walls.some((x) => x.id !== w.id && (samePoint(x.a, p) || samePoint(x.b, p) || closestOnSegment(p, x.a, x.b).d < 0.5));
    const edges: EdgeGaps[] = quad.map((p, i) => {
      const q = quad[(i + 1) % 4];
      const isEnd = i === 1 || i === 3;
      if (isEnd && joined(i === 1 ? w.b : w.a)) return { skip: true, gaps: [] };
      // Only faces that look into this room (not into a room nested inside it).
      const u = norm(sub(q, p));
      const probe = add(scale(add(p, q), 0.5), scale(perp(u), 2));
      if (!pointInPolygon(probe, room.inner) || others.some((r) => pointInPolygon(probe, r.inner))) return { skip: true, gaps: [] };
      return { gaps: isEnd ? [] : faceGaps(store, w, p, q, y0, y1, cabinets) };
    });
    runs.push(...moldingRuns(quad, edges));
  }
  return runs;
}
