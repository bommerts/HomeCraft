// Pure 2D geometry for the plan: vectors, wall corner joins, and room detection.
// Plan coordinates are inches; x to the right, y down the screen.

export interface Vec2 {
  x: number;
  y: number;
}

export const v = (x: number, y: number): Vec2 => ({ x, y });
export const add = (a: Vec2, b: Vec2): Vec2 => ({ x: a.x + b.x, y: a.y + b.y });
export const sub = (a: Vec2, b: Vec2): Vec2 => ({ x: a.x - b.x, y: a.y - b.y });
export const scale = (a: Vec2, s: number): Vec2 => ({ x: a.x * s, y: a.y * s });
export const dot = (a: Vec2, b: Vec2): number => a.x * b.x + a.y * b.y;
export const cross = (a: Vec2, b: Vec2): number => a.x * b.y - a.y * b.x;
export const len = (a: Vec2): number => Math.hypot(a.x, a.y);
export const dist = (a: Vec2, b: Vec2): number => Math.hypot(a.x - b.x, a.y - b.y);
export const norm = (a: Vec2): Vec2 => {
  const l = len(a);
  return l > 1e-9 ? { x: a.x / l, y: a.y / l } : { x: 0, y: 0 };
};
/** Left-hand normal of a direction (rotate +90 degrees in x/y algebra). */
export const perp = (a: Vec2): Vec2 => ({ x: -a.y, y: a.x });
export const lerp = (a: Vec2, b: Vec2, t: number): Vec2 => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });

export const POINT_EPS = 0.5; // inches; endpoints closer than this are the same joint

const POINT_EPS_SQ = POINT_EPS * POINT_EPS;

export function samePoint(a: Vec2, b: Vec2): boolean {
  const dx = a.x - b.x;
  const dy = a.y - b.y;
  return dx * dx + dy * dy < POINT_EPS_SQ;
}

/** Closest point on segment ab to p, with its parameter t in [0,1]. */
export function closestOnSegment(p: Vec2, a: Vec2, b: Vec2): { point: Vec2; t: number; d: number } {
  const abx = b.x - a.x;
  const aby = b.y - a.y;
  const l2 = abx * abx + aby * aby;
  const t = l2 < 1e-9 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / l2));
  const px = a.x + abx * t;
  const py = a.y + aby * t;
  return { point: { x: px, y: py }, t, d: Math.hypot(p.x - px, p.y - py) };
}

/** Intersection of two infinite lines p + s*d and q + t*e, or null when parallel. */
export function lineIntersect(p: Vec2, d: Vec2, q: Vec2, e: Vec2): Vec2 | null {
  const den = cross(d, e);
  if (Math.abs(den) < 1e-6) return null;
  const s = cross(sub(q, p), e) / den;
  return add(p, scale(d, s));
}

export function polygonArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

export function pointInPolygon(p: Vec2, poly: Vec2[]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i];
    const b = poly[j];
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

/** A point guaranteed inside the polygon, preferring the centroid; used for room labels. */
export function labelPoint(poly: Vec2[]): Vec2 {
  if (!poly.length) return v(0, 0);
  const area = polygonArea(poly);
  let cx = 0;
  let cy = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const f = p.x * q.y - q.x * p.y;
    cx += (p.x + q.x) * f;
    cy += (p.y + q.y) * f;
  }
  const c = Math.abs(area) > 1e-6 ? v(cx / (6 * area), cy / (6 * area)) : poly[0];
  if (pointInPolygon(c, poly)) return c;
  // Fall back to the midpoint of the widest horizontal span through the centroid's row.
  const xs: number[] = [];
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const a = poly[i];
    const b = poly[j];
    if (a.y > c.y !== b.y > c.y) xs.push(((b.x - a.x) * (c.y - a.y)) / (b.y - a.y) + a.x);
  }
  xs.sort((m, n) => m - n);
  let best = c;
  let bestW = -1;
  for (let i = 0; i + 1 < xs.length; i += 2) {
    const w = xs[i + 1] - xs[i];
    if (w > bestW) {
      bestW = w;
      best = v((xs[i] + xs[i + 1]) / 2, c.y);
    }
  }
  return best;
}

// ---------------------------------------------------------------------------
// Wall graph

export interface WallLike {
  id: string;
  a: Vec2;
  b: Vec2;
  thickness: number;
}

/** One side of a stretch of wall leaving a node. */
interface GraphEdge {
  wall: WallLike;
  /** Unique id of the stretch (a wall is cut into stretches where other walls end on it). */
  sid: string;
  atA: boolean;
  dir: Vec2;
  angle: number;
  other: string;
  /** This end of the stretch is the wall's own end (not a point where another wall meets its middle). */
  real: boolean;
  /** Where the stretch starts and ends along the wall, from its end a (s0 < s1). */
  s0: number;
  s1: number;
}

/** A stretch of a wall between its ends and the T-junctions along it (one per `${wallId}#i` stretch id). */
interface GraphStretch {
  wall: WallLike;
  index: number;
  sid: string;
  a: Vec2;
  b: Vec2;
  s0: number;
  s1: number;
  /** Nodes at a and b; the same node when the stretch is too short to join anything (it has no edges). */
  ka: string;
  kb: string;
}

interface Node {
  key: string;
  p: Vec2;
  /** Walls touching this node, with the direction pointing away from the node. */
  edges: GraphEdge[];
}

function nodeKey(p: Vec2): string {
  return `${Math.round(p.x / POINT_EPS)},${Math.round(p.y / POINT_EPS)}`;
}

/** A bucket grid of points for "is there a point within POINT_EPS" lookups (cells of 1"). */
class PointGrid<T> {
  private cells = new Map<string, { p: Vec2; v: T }[]>();
  private static cell(x: number): number {
    return Math.floor(x / (2 * POINT_EPS));
  }
  add(p: Vec2, v: T): void {
    const k = `${PointGrid.cell(p.x)},${PointGrid.cell(p.y)}`;
    let list = this.cells.get(k);
    if (!list) this.cells.set(k, (list = []));
    list.push({ p, v });
  }
  /** Every value stored within POINT_EPS of p. */
  near(p: Vec2): T[] {
    const cx = PointGrid.cell(p.x);
    const cy = PointGrid.cell(p.y);
    const out: T[] = [];
    for (let i = -1; i <= 1; i++) {
      for (let j = -1; j <= 1; j++) {
        const list = this.cells.get(`${cx + i},${cy + j}`);
        if (list) for (const e of list) if (samePoint(e.p, p)) out.push(e.v);
      }
    }
    return out;
  }
}

/**
 * For each wall, the points along it (sorted from a to b) where the end of
 * another wall meets its middle: a T-junction. Chief keeps the through wall
 * whole there; room detection and corner joins treat the point as a node.
 */
export function teePoints(walls: WallLike[]): Map<string, Vec2[]> {
  const out = new Map<string, Vec2[]>();
  if (walls.length < 2) return out;
  // Bucket wall ends on a coarse grid; test every wall against the ends in the cells its box covers.
  const CELL = 96;
  const grid = new Map<string, Vec2[]>();
  for (const w of walls) {
    for (const p of [w.a, w.b]) {
      const k = `${Math.floor(p.x / CELL)},${Math.floor(p.y / CELL)}`;
      let list = grid.get(k);
      if (!list) grid.set(k, (list = []));
      list.push(p);
    }
  }
  for (const w of walls) {
    const L = dist(w.a, w.b);
    if (L < 3 * POINT_EPS) continue;
    const x0 = Math.floor((Math.min(w.a.x, w.b.x) - POINT_EPS) / CELL);
    const x1 = Math.floor((Math.max(w.a.x, w.b.x) + POINT_EPS) / CELL);
    const y0 = Math.floor((Math.min(w.a.y, w.b.y) - POINT_EPS) / CELL);
    const y1 = Math.floor((Math.max(w.a.y, w.b.y) + POINT_EPS) / CELL);
    const ux = (w.b.x - w.a.x) / L;
    const uy = (w.b.y - w.a.y) / L;
    const hits: { t: number; p: Vec2 }[] = [];
    const testPoint = (p: Vec2): void => {
      const dx = p.x - w.a.x;
      const dy = p.y - w.a.y;
      const t = dx * ux + dy * uy;
      if (t <= POINT_EPS || t >= L - POINT_EPS) return;
      if (Math.abs(ux * dy - uy * dx) >= POINT_EPS) return;
      hits.push({ t, p });
    };
    const cellCount = (x1 - x0 + 1) * (y1 - y0 + 1);
    if (!Number.isFinite(cellCount) || cellCount > walls.length * 2) {
      for (const other of walls) {
        if (other === w) continue;
        testPoint(other.a);
        testPoint(other.b);
      }
    } else {
      for (let cx = x0; cx <= x1; cx++) {
        for (let cy = y0; cy <= y1; cy++) {
          const list = grid.get(`${cx},${cy}`);
          if (!list) continue;
          for (const p of list) testPoint(p);
        }
      }
    }
    if (!hits.length) continue;
    hits.sort((m, n) => m.t - n.t);
    const pts: Vec2[] = [];
    let last = -Infinity;
    for (const h of hits) {
      if (h.t - last < POINT_EPS) continue;
      pts.push(h.p);
      last = h.t;
    }
    out.set(w.id, pts);
  }
  return out;
}

function buildGraph(walls: WallLike[]): { nodes: Map<string, Node>; stretches: GraphStretch[] } {
  const nodes = new Map<string, Node>();
  const stretches: GraphStretch[] = [];
  const index = new PointGrid<Node>();
  const keyFor = (p: Vec2): string => {
    // Snap to an existing node within tolerance so near-coincident ends join.
    const near = index.near(p);
    if (near.length) return near[0].key;
    let key = nodeKey(p);
    while (nodes.has(key)) key += "'";
    const n: Node = { key, p, edges: [] };
    nodes.set(key, n);
    index.add(p, n);
    return key;
  };
  const tees = teePoints(walls);
  for (const w of walls) {
    const L = dist(w.a, w.b);
    if (L < POINT_EPS) continue;
    const u = scale(sub(w.b, w.a), 1 / L);
    // Stretches between the wall's ends and the T-junctions along it.
    const pts = [w.a, ...(tees.get(w.id) ?? []), w.b];
    const ss = pts.map((p, i) => (i === 0 ? 0 : i === pts.length - 1 ? L : dot(sub(p, w.a), u)));
    for (let i = 0; i + 1 < pts.length; i++) {
      const pa = pts[i];
      const pb = pts[i + 1];
      const ka = keyFor(pa);
      const kb = keyFor(pb);
      const sid = `${w.id}#${i}`;
      const s0 = ss[i];
      const s1 = ss[i + 1];
      stretches.push({ wall: w, index: i, sid, a: pa, b: pb, s0, s1, ka, kb });
      if (ka === kb) continue;
      const dA = norm(sub(pb, pa));
      const dB = scale(dA, -1);
      nodes.get(ka)!.edges.push({ wall: w, sid, atA: true, dir: dA, angle: Math.atan2(dA.y, dA.x), other: kb, real: i === 0, s0, s1 });
      nodes.get(kb)!.edges.push({ wall: w, sid, atA: false, dir: dB, angle: Math.atan2(dB.y, dB.x), other: ka, real: i + 2 === pts.length, s0, s1 });
    }
  }
  for (const n of nodes.values()) n.edges.sort((e1, e2) => e1.angle - e2.angle);
  return { nodes, stretches };
}

/**
 * Outline of a wall: the four corners after joining with neighbouring walls.
 * "left" is the side to the left of the a->b direction (perp of direction).
 */
export interface WallOutline {
  aLeft: Vec2;
  aRight: Vec2;
  bLeft: Vec2;
  bRight: Vec2;
}

export function computeWallOutlines(walls: WallLike[]): Map<string, WallOutline> {
  const { nodes } = buildGraph(walls);
  const out = new Map<string, WallOutline>();
  for (const w of walls) {
    const d = norm(sub(w.b, w.a));
    const n = perp(d);
    const h = w.thickness / 2;
    out.set(w.id, {
      aLeft: add(w.a, scale(n, h)),
      aRight: sub(w.a, scale(n, h)),
      bLeft: add(w.b, scale(n, h)),
      bRight: sub(w.b, scale(n, h)),
    });
  }

  for (const node of nodes.values()) {
    const k = node.edges.length;
    if (k < 2) continue;
    /**
     * An edge's line at the node: a wall running through a T on its middle
     * keeps its own line there, also where the wall teeing in ends a
     * fraction of an inch off it (the node is that wall's end).
     */
    const lineOf = (e: GraphEdge): { p: Vec2; dir: Vec2 } => {
      if (e.real) return { p: node.p, dir: e.dir };
      const u = norm(sub(e.wall.b, e.wall.a));
      return { p: add(e.wall.a, scale(u, dot(sub(node.p, e.wall.a), u))), dir: e.atA ? u : scale(u, -1) };
    };
    for (let i = 0; i < k; i++) {
      const e1 = node.edges[i];
      const e2 = node.edges[(i + 1) % k];
      const l1 = lineOf(e1);
      const l2 = lineOf(e2);
      // Between consecutive walls (by angle), join e1's left side to e2's right side.
      const n1 = perp(l1.dir);
      const n2 = perp(l2.dir);
      const h1 = e1.wall.thickness / 2;
      const h2 = e2.wall.thickness / 2;
      const p1 = add(l1.p, scale(n1, h1));
      const p2 = sub(l2.p, scale(n2, h2));
      let corner = lineIntersect(p1, l1.dir, p2, l2.dir);
      const limit = Math.max(h1, h2) * 6;
      if (!corner || dist(corner, node.p) > limit) corner = null;
      const c1 = corner ?? p1;
      const c2 = corner ?? p2;
      // e1's "left of outward direction"; e2's "right of outward direction".
      // A wall running through a T-junction keeps its straight faces there.
      if (e1.real) setCorner(out.get(e1.wall.id)!, e1.atA, 'leftOfOutward', c1);
      if (e2.real) setCorner(out.get(e2.wall.id)!, e2.atA, 'rightOfOutward', c2);
    }
  }
  return out;
}

function setCorner(o: WallOutline, atA: boolean, which: 'leftOfOutward' | 'rightOfOutward', p: Vec2): void {
  // At end a, outward = a->b, so left-of-outward is the wall's left side.
  // At end b, outward = b->a, so left-of-outward is the wall's right side.
  if (atA) {
    if (which === 'leftOfOutward') o.aLeft = p;
    else o.aRight = p;
  } else {
    if (which === 'leftOfOutward') o.bRight = p;
    else o.bLeft = p;
  }
}

/** The part of a wall that one edge of a room runs along. */
export interface RoomEdge {
  wallId: string;
  /** Where the edge starts and ends along the wall, from its end a (s0 < s1). */
  s0: number;
  s1: number;
  /** The wall's face toward the room: left or right of its a->b direction (left = perp, as in WallOutline). */
  side: 'left' | 'right';
}

export interface Room {
  /** Polygon through wall centerlines, counter-clockwise in x/y algebra (positive area). */
  center: Vec2[];
  /** Polygon of the room's inside faces (centerline inset by half wall thickness). */
  inner: Vec2[];
  area: number;
  /** Wall of each edge center[i] -> center[i + 1]. */
  wallIds: string[];
  /**
   * The part of the wall each edge center[i] -> center[i + 1] runs along. A
   * wall that other walls tee into is in several rooms, each with its own
   * span of it; a wall split at the T is a span of its own.
   */
  edges: RoomEdge[];
}

/**
 * A stretch of a wall between its ends and the points where other walls end
 * on its middle (teePoints), with the room on each side: the room-graph
 * stretch `${wallId}#${index}` (detectFaces), so it agrees with the rooms.
 */
export interface Stretch {
  wallId: string;
  index: number;
  /** Along the wall from its end a (s0 < s1), and the points there. */
  s0: number;
  s1: number;
  a: Vec2;
  b: Vec2;
  /** Index of the room on the wall's left (perp of a->b) and right; -1 = no room (outside). */
  left: number;
  right: number;
}

/** Find enclosed rooms as the bounded faces of the planar wall graph. */
export function detectRooms(walls: WallLike[]): Room[] {
  return detectFaces(walls).rooms;
}

/** Index of the smallest room whose centerline polygon contains p, or -1 (rooms may lie inside others). */
export function roomIndexAt(rooms: Pick<Room, 'center' | 'area'>[], p: Vec2): number {
  let best = -1;
  for (let i = 0; i < rooms.length; i++) {
    if (!pointInPolygon(p, rooms[i].center)) continue;
    if (best < 0 || rooms[i].area < rooms[best].area) best = i;
  }
  return best;
}

/**
 * The point 3" beyond a wall's face at the middle of a stretch, on its left
 * (side 1) or right (side -1): where a room on that side is looked for when
 * the wall graph cannot tell (PlanStore.exteriorWalls probes the same way).
 */
export function faceProbe(a: Vec2, b: Vec2, thickness: number, side: 1 | -1): Vec2 {
  const mid = scale(add(a, b), 0.5);
  return add(mid, scale(perp(norm(sub(b, a))), side * (thickness / 2 + 3)));
}

/**
 * Outer outlines of the wall graph: for each connected group of rooms, the
 * outside faces of its walls (centerline boundary offset outward by half the
 * wall thickness), counter-clockwise in x/y algebra (positive area).
 */
export function detectOuterBoundaries(walls: WallLike[]): Vec2[][] {
  return detectFaces(walls).outer;
}

/**
 * Rooms (bounded faces) and outer outlines (see detectOuterBoundaries) in one
 * pass, plus every stretch of the walls with the room on each side. A side
 * the faces leave open (the outside of walls standing inside a room, or a
 * dangling wall) gets the room around it, found by faceProbe.
 */
export function detectFaces(walls: WallLike[]): { rooms: Room[]; outer: Vec2[][]; stretches: Stretch[] } {
  const { nodes, stretches } = buildGraph(walls);
  const thickness = new Map(walls.map((w) => [w.id, w.thickness]));
  const outer: Vec2[][] = [];
  /** Half-edge "from|stretch id" -> index of the room it bounds. */
  const faceOf = new Map<string, number>();

  // Prune dangling walls (degree-1 nodes) with a linear-time queue so spikes do not enter rooms.
  const removed = new Set<string>();
  const degree = new Map<string, number>();
  const queue: Node[] = [];
  for (const n of nodes.values()) {
    const deg = n.edges.length;
    degree.set(n.key, deg);
    if (deg === 1) queue.push(n);
  }
  for (let qi = 0; qi < queue.length; qi++) {
    const n = queue[qi];
    if ((degree.get(n.key) ?? 0) !== 1) continue;
    const edge = n.edges.find((e) => !removed.has(e.sid));
    if (!edge) continue;
    removed.add(edge.sid);
    degree.set(n.key, 0);
    const other = nodes.get(edge.other);
    if (!other) continue;
    const nextDeg = (degree.get(other.key) ?? 0) - 1;
    degree.set(other.key, nextDeg);
    if (nextDeg === 1) queue.push(other);
  }
  if (removed.size) for (const n of nodes.values()) n.edges = n.edges.filter((e) => !removed.has(e.sid));

  const visited = new Set<string>(); // half-edge "from|stretch id"
  const rooms: Room[] = [];
  for (const start of nodes.values()) {
    for (const startEdge of start.edges) {
      const startId = `${start.key}|${startEdge.sid}`;
      if (visited.has(startId)) continue;
      const poly: Vec2[] = [];
      const wallIds: string[] = [];
      const edges: RoomEdge[] = [];
      const halves: string[] = [];
      let node = start;
      let edge = startEdge;
      let guard = 0;
      while (guard++ < 10000) {
        const id = `${node.key}|${edge.sid}`;
        if (visited.has(id)) break;
        visited.add(id);
        halves.push(id);
        poly.push(node.p);
        wallIds.push(edge.wall.id);
        // The face lies left of the way it is traced: the wall's left side when traced from a to b.
        edges.push({ wallId: edge.wall.id, s0: edge.s0, s1: edge.s1, side: edge.atA ? 'left' : 'right' });
        const next = nodes.get(edge.other)!;
        // Arriving at `next` along edge; take the next edge clockwise from the way back.
        const backIdx = next.edges.findIndex((e) => e.sid === edge.sid && e.other === node.key);
        const m = next.edges.length;
        const nextEdge = next.edges[(backIdx - 1 + m) % m];
        node = next;
        edge = nextEdge;
      }
      if (poly.length < 3) continue;
      const area = polygonArea(poly);
      const insets = wallIds.map((id) => (thickness.get(id) ?? 0) / 2);
      if (area < -1) {
        // The outer boundary of a group of rooms (traced with the outside on
        // its left): offsetting to the left moves it out to the wall faces.
        outer.push(insetPolygon(poly, insets).reverse());
        continue;
      }
      if (area <= 1) continue;
      const inner = insetPolygon(poly, insets);
      for (const h of halves) faceOf.set(h, rooms.length);
      rooms.push({ center: poly, inner, area: Math.abs(polygonArea(inner)), wallIds, edges });
    }
  }
  const sides: Stretch[] = stretches.map((st) => {
    // The faces bounded by the stretch traced from a (its left) and from b (its right).
    const fl = st.ka !== st.kb ? faceOf.get(`${st.ka}|${st.sid}`) : undefined;
    const fr = st.ka !== st.kb ? faceOf.get(`${st.kb}|${st.sid}`) : undefined;
    let left = fl ?? -1;
    let right = fr ?? -1;
    // An open side takes the room around it, never the room the other side bounds.
    if (fl === undefined && rooms.length) {
      const r = roomIndexAt(rooms, faceProbe(st.a, st.b, st.wall.thickness, 1));
      if (r !== fr) left = r;
    }
    if (fr === undefined && rooms.length) {
      const r = roomIndexAt(rooms, faceProbe(st.a, st.b, st.wall.thickness, -1));
      if (r !== fl) right = r;
    }
    return { wallId: st.wall.id, index: st.index, s0: st.s0, s1: st.s1, a: st.a, b: st.b, left, right };
  });
  return { rooms, outer, stretches: sides };
}

/** Offset each edge i (poly[i] -> poly[i+1]) to its left by insets[i]; positive-area input. */
function insetPolygon(poly: Vec2[], insets: number[]): Vec2[] {
  const n = poly.length;
  const lines = poly.map((p, i) => {
    const q = poly[(i + 1) % n];
    const d = norm(sub(q, p));
    return { p: add(p, scale(perp(d), insets[i])), d };
  });
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const prevIdx = (i - 1 + n) % n;
    const prev = lines[prevIdx];
    const cur = lines[i];
    const hit = lineIntersect(prev.p, prev.d, cur.p, cur.d);
    const limit = Math.max(Math.abs(insets[prevIdx]), Math.abs(insets[i])) * 6;
    out.push(hit && (limit === 0 || dist(hit, poly[i]) <= limit) ? hit : cur.p);
  }
  return out;
}
