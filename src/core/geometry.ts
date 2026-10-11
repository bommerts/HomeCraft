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

export function samePoint(a: Vec2, b: Vec2): boolean {
  return dist(a, b) < POINT_EPS;
}

/** Closest point on segment ab to p, with its parameter t in [0,1]. */
export function closestOnSegment(p: Vec2, a: Vec2, b: Vec2): { point: Vec2; t: number; d: number } {
  const ab = sub(b, a);
  const l2 = dot(ab, ab);
  const t = l2 < 1e-9 ? 0 : Math.max(0, Math.min(1, dot(sub(p, a), ab) / l2));
  const point = lerp(a, b, t);
  return { point, t, d: dist(p, point) };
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

interface Node {
  key: string;
  p: Vec2;
  /** Walls touching this node, with the direction pointing away from the node. */
  edges: { wall: WallLike; atA: boolean; dir: Vec2; angle: number; other: string }[];
}

function nodeKey(p: Vec2): string {
  return `${Math.round(p.x / POINT_EPS)},${Math.round(p.y / POINT_EPS)}`;
}

function buildGraph(walls: WallLike[]): Map<string, Node> {
  const nodes = new Map<string, Node>();
  const keyFor = (p: Vec2): string => {
    // Snap to an existing node within tolerance so near-coincident ends join.
    for (const n of nodes.values()) if (samePoint(n.p, p)) return n.key;
    const key = nodeKey(p);
    nodes.set(key, { key, p, edges: [] });
    return key;
  };
  for (const w of walls) {
    if (dist(w.a, w.b) < POINT_EPS) continue;
    const ka = keyFor(w.a);
    const kb = keyFor(w.b);
    if (ka === kb) continue;
    const dA = norm(sub(w.b, w.a));
    const dB = scale(dA, -1);
    nodes.get(ka)!.edges.push({ wall: w, atA: true, dir: dA, angle: Math.atan2(dA.y, dA.x), other: kb });
    nodes.get(kb)!.edges.push({ wall: w, atA: false, dir: dB, angle: Math.atan2(dB.y, dB.x), other: ka });
  }
  for (const n of nodes.values()) n.edges.sort((e1, e2) => e1.angle - e2.angle);
  return nodes;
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
  const nodes = buildGraph(walls);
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
    for (let i = 0; i < k; i++) {
      const e1 = node.edges[i];
      const e2 = node.edges[(i + 1) % k];
      // Between consecutive walls (by angle), join e1's left side to e2's right side.
      const n1 = perp(e1.dir);
      const n2 = perp(e2.dir);
      const h1 = e1.wall.thickness / 2;
      const h2 = e2.wall.thickness / 2;
      const p1 = add(node.p, scale(n1, h1));
      const p2 = sub(node.p, scale(n2, h2));
      let corner = lineIntersect(p1, e1.dir, p2, e2.dir);
      const limit = Math.max(h1, h2) * 6;
      if (!corner || dist(corner, node.p) > limit) corner = null;
      const c1 = corner ?? p1;
      const c2 = corner ?? p2;
      // e1's "left of outward direction"; e2's "right of outward direction".
      setCorner(out.get(e1.wall.id)!, e1.atA, 'leftOfOutward', c1);
      setCorner(out.get(e2.wall.id)!, e2.atA, 'rightOfOutward', c2);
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

export interface Room {
  /** Polygon through wall centerlines, counter-clockwise in x/y algebra (positive area). */
  center: Vec2[];
  /** Polygon of the room's inside faces (centerline inset by half wall thickness). */
  inner: Vec2[];
  area: number;
  wallIds: string[];
}

/** Find enclosed rooms as the bounded faces of the planar wall graph. */
export function detectRooms(walls: WallLike[]): Room[] {
  return detectFaces(walls).rooms;
}

/**
 * Outer outlines of the wall graph: for each connected group of rooms, the
 * outside faces of its walls (centerline boundary offset outward by half the
 * wall thickness), counter-clockwise in x/y algebra (positive area).
 */
export function detectOuterBoundaries(walls: WallLike[]): Vec2[][] {
  return detectFaces(walls).outer;
}

/** Rooms (bounded faces) and outer outlines (see detectOuterBoundaries) in one pass. */
export function detectFaces(walls: WallLike[]): { rooms: Room[]; outer: Vec2[][] } {
  const nodes = buildGraph(walls);
  const thickness = new Map(walls.map((w) => [w.id, w.thickness]));
  const outer: Vec2[][] = [];

  // Prune dangling walls (degree-1 nodes), repeatedly, so spikes don't enter rooms.
  const removed = new Set<WallLike>();
  let changed = true;
  while (changed) {
    changed = false;
    for (const n of nodes.values()) {
      const live = n.edges.filter((e) => !removed.has(e.wall));
      if (live.length === 1) {
        removed.add(live[0].wall);
        changed = true;
      }
    }
  }
  for (const n of nodes.values()) n.edges = n.edges.filter((e) => !removed.has(e.wall));

  const visited = new Set<string>(); // half-edge "from|wallId"
  const rooms: Room[] = [];
  for (const start of nodes.values()) {
    for (const startEdge of start.edges) {
      const startId = `${start.key}|${startEdge.wall.id}`;
      if (visited.has(startId)) continue;
      const poly: Vec2[] = [];
      const wallIds: string[] = [];
      let node = start;
      let edge = startEdge;
      let guard = 0;
      while (guard++ < 10000) {
        const id = `${node.key}|${edge.wall.id}`;
        if (visited.has(id)) break;
        visited.add(id);
        poly.push(node.p);
        wallIds.push(edge.wall.id);
        const next = nodes.get(edge.other)!;
        // Arriving at `next` along edge; take the next edge clockwise from the way back.
        const backIdx = next.edges.findIndex((e) => e.wall === edge.wall && e.other === node.key);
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
      rooms.push({ center: poly, inner, area: Math.abs(polygonArea(inner)), wallIds });
    }
  }
  return { rooms, outer };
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
    const prev = lines[(i - 1 + n) % n];
    const cur = lines[i];
    out.push(lineIntersect(prev.p, prev.d, cur.p, cur.d) ?? cur.p);
  }
  return out;
}
