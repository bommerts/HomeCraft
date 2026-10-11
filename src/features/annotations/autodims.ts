// Automatic dimensions (pure):
//
// Auto Exterior Dimensions, like Chief Architect: for each side of each
// building outline on a level, up to three rows outside the house —
//   1. openings (centres), interior walls and wall jogs,
//   2. wall segments: jogs and interior walls,
//   3. the overall size —
// skipping a row that would repeat the next one. Every point is anchored
// (associative) so the rows follow later wall moves.
//
// Auto Interior Dimensions: each room's clear width and depth.

import { add, dist, dot, lineIntersect, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Opening, Room, Wall } from '../../core/model';
import { faceAnchor, openingPoint, outlineCorner, wallU, walkRun, type WallIndex } from './anchors';
import type { DimAnchor, DimKind, Dimension } from './types';

export type NewDimension = Omit<Dimension, 'id'>;

export interface ExteriorInput {
  levelId: string;
  ix: WallIndex;
  /** Building outlines on the level (PlanStore.footprints): outside faces, positive area. */
  footprints: Vec2[][];
  /** Walls separating a room from the outside (PlanStore.exteriorWalls). */
  exteriorWallIds: Set<string>;
  openings: Opening[];
}

export interface AutoOptions {
  firstOffset: number;
  separation: number;
}

interface Located {
  p: Vec2;
  anchor: DimAnchor | null;
}

/** Remove repeated and collinear vertices. */
export function cleanPolygon(poly: Vec2[]): Vec2[] {
  let pts = poly.filter((p, i) => dist(p, poly[(i + 1) % poly.length]) > 0.05);
  let changed = true;
  while (changed && pts.length > 3) {
    changed = false;
    for (let i = 0; i < pts.length; i++) {
      const p = pts[(i - 1 + pts.length) % pts.length];
      const q = pts[i];
      const r = pts[(i + 1) % pts.length];
      const a = norm(sub(q, p));
      const b = norm(sub(r, q));
      if (Math.abs(a.x * b.y - a.y * b.x) < 1e-4 && dot(a, b) > 0) {
        pts = pts.filter((_, j) => j !== i);
        changed = true;
        break;
      }
    }
  }
  return pts;
}

function signedArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

/** Anchor for a footprint corner: the outline corner of a wall end on its outside face. */
function cornerAnchor(ix: WallIndex, p: Vec2): DimAnchor | null {
  let best: DimAnchor | null = null;
  let bestD = 0.75;
  for (const w of ix.walls.values()) {
    const o = ix.outlines.get(w.id);
    if (!o) continue;
    for (const end of ['a', 'b'] as const) {
      for (const side of [1, -1] as const) {
        const c = outlineCorner(o, end, side);
        const d = dist(c, p);
        if (d < bestD) {
          // Only a real corner of that face (the run must stop here).
          if (walkRun(ix, w, end, side).wall.id !== w.id) continue;
          best = { k: 'wend', w: w.id, end, side };
          bestD = d;
        }
      }
    }
  }
  return best;
}

function dedupe(list: Located[], u: Vec2): Located[] {
  const sorted = [...list].sort((p, q) => dot(p.p, u) - dot(q.p, u));
  const out: Located[] = [];
  for (const l of sorted) {
    const prev = out[out.length - 1];
    if (prev && Math.abs(dot(prev.p, u) - dot(l.p, u)) < 0.25) {
      if (!prev.anchor && l.anchor) out[out.length - 1] = l;
      continue;
    }
    out.push(l);
  }
  return out;
}

const sameRow = (x: Located[], y: Located[], u: Vec2): boolean =>
  x.length === y.length && x.every((p, i) => Math.abs(dot(p.p, u) - dot(y[i].p, u)) < 0.25);

function axisKind(u: Vec2): { kind: DimKind; dir?: number } {
  if (Math.abs(u.y) < 1e-6) return { kind: 'horizontal' };
  if (Math.abs(u.x) < 1e-6) return { kind: 'vertical' };
  return { kind: 'linear', dir: Math.atan2(u.y, u.x) };
}

/** Auto exterior dimension rows for a level. */
export function autoExteriorDims(input: ExteriorInput, opts: AutoOptions): NewDimension[] {
  const out: NewDimension[] = [];
  const { ix } = input;
  for (const raw of input.footprints) {
    const F = cleanPolygon(raw);
    if (F.length < 3) continue;
    const ccw = signedArea(F) > 0;
    // Outward normal of each edge.
    const edges = F.map((p, i) => {
      const q = F[(i + 1) % F.length];
      const e = norm(sub(q, p));
      const out = ccw ? { x: e.y, y: -e.x } : { x: -e.y, y: e.x };
      return { p, q, len: dist(p, q), N: out };
    });
    // Principal directions: the longest edge's normal and its right angles.
    const longest = edges.reduce((m, e) => (e.len > m.len ? e : m), edges[0]);
    const base = Math.atan2(longest.N.y, longest.N.x);
    const isPrincipal = (N: Vec2): boolean => {
      const a = Math.atan2(N.y, N.x) - base;
      const k = Math.round(a / (Math.PI / 2));
      return Math.abs(a - k * (Math.PI / 2)) < 0.01;
    };
    // Group edges by outward normal.
    const groups: { N: Vec2; edges: typeof edges }[] = [];
    for (const e of edges) {
      const g = groups.find((x) => dot(x.N, e.N) > 0.9998);
      if (g) g.edges.push(e);
      else groups.push({ N: e.N, edges: [e] });
    }
    // Exterior walls on this outline, with their outside side.
    const facing: { w: Wall; side: 1 | -1; N: Vec2 }[] = [];
    for (const id of input.exteriorWallIds) {
      const w = ix.walls.get(id);
      if (!w) continue;
      const u = wallU(w);
      const n = perp(u);
      const mid = scale(add(w.a, w.b), 0.5);
      const h = w.thickness / 2;
      const side: 1 | -1 = pointInPolygon(add(mid, scale(n, h + 1)), F) ? -1 : 1;
      // The outside face must lie on this outline.
      const face = add(mid, scale(n, side * h));
      const onOutline = edges.some((e) => {
        const t = dot(sub(face, e.p), norm(sub(e.q, e.p)));
        return t > -0.5 && t < e.len + 0.5 && Math.abs(dot(sub(face, e.p), e.N)) < 0.75;
      });
      if (onOutline) facing.push({ w, side, N: scale(n, side) });
    }
    for (const g of groups) {
      const N = g.N;
      // Measuring axis reading left-to-right / top-to-bottom.
      let u = { x: -N.y, y: N.x };
      if (u.x < -1e-9 || (Math.abs(u.x) < 1e-9 && u.y < 0)) u = scale(u, -1);
      const principal = isPrincipal(N);
      const extent = Math.max(...F.map((v) => dot(v, N)));
      const corners: Located[] = [];
      for (const e of g.edges) for (const p of [e.p, e.q]) corners.push({ p, anchor: cornerAnchor(ix, p) });
      const walls = facing.filter((f) => dot(f.N, N) > 0.9998);
      const junctions: Located[] = [];
      const opens: Located[] = [];
      for (const f of walls) {
        const h = f.w.thickness / 2;
        for (const end of ['a', 'b'] as const) {
          const J = f.w[end];
          for (const e of ix.at(J)) {
            if (e.wall.id === f.w.id || input.exteriorWallIds.has(e.wall.id)) continue;
            const away = e.end === 'a' ? wallU(e.wall) : scale(wallU(e.wall), -1);
            // An interior wall running into the house from this exterior wall.
            if (dot(away, f.N) > -0.5) continue;
            const off = scale(f.N, h);
            junctions.push({ p: add(J, off), anchor: { k: 'wend', w: e.wall.id, end: e.end, side: 0, off } });
          }
        }
        for (const o of input.openings) {
          if (o.wallId !== f.w.id) continue;
          opens.push({ p: openingPoint(f.w, o, 'c', f.side), anchor: { k: 'open', o: o.id, at: 'c', side: f.side } });
        }
      }
      const rows: Located[][] = [];
      const row2 = dedupe([...corners, ...junctions], u);
      const row1 = dedupe([...corners, ...junctions, ...opens], u);
      if (principal) {
        let lo = F[0];
        let hi = F[0];
        for (const v of F) {
          const s = dot(v, u);
          const near = (a: Vec2): boolean => Math.abs(dot(a, u) - s) < 0.25 && dot(v, N) > dot(a, N);
          if (s < dot(lo, u) - 0.25 || near(lo)) lo = v;
          if (s > dot(hi, u) + 0.25 || near(hi)) hi = v;
        }
        const row3 = dedupe([{ p: lo, anchor: cornerAnchor(ix, lo) }, { p: hi, anchor: cornerAnchor(ix, hi) }], u);
        if (!sameRow(row1, row2, u)) rows.push(row1);
        if (!sameRow(row2, row3, u)) rows.push(row2);
        rows.push(row3);
      } else {
        if (!sameRow(row1, row2, u)) rows.push(row1);
        rows.push(row2);
      }
      const { kind, dir } = axisKind(u);
      rows.forEach((row, k) => {
        if (row.length < 2) return;
        const lineAt = extent + opts.firstOffset + k * opts.separation;
        const a = row[0].p;
        const offset = Math.round((lineAt - dot(a, N)) * dot(N, perp(u)) * 1000) / 1000;
        const dim: NewDimension = {
          levelId: input.levelId,
          kind,
          a: { ...a },
          b: { ...row[row.length - 1].p },
          offset,
          auto: true,
          autoKind: 'exterior',
        };
        if (dir !== undefined) dim.dir = dir;
        if (row.length > 2) dim.mid = row.slice(1, -1).map((l) => ({ ...l.p }));
        if (row.some((l) => l.anchor)) dim.anchors = row.map((l) => l.anchor);
        out.push(dim);
      });
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Interior (room) dimensions

/** Where a ray from p along dir first meets the room's inner outline: the hit and the edge index. */
function rayToEdge(poly: Vec2[], p: Vec2, dir: Vec2): { at: Vec2; edge: number; t: number } | null {
  let best: { at: Vec2; edge: number; t: number } | null = null;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const e = sub(b, a);
    const x = lineIntersect(p, dir, a, e);
    if (!x) continue;
    const t = dot(sub(x, p), dir);
    const L = dot(e, e);
    const s = L > 1e-9 ? dot(sub(x, a), e) / L : -1;
    if (t <= 1e-6 || s < -1e-6 || s > 1 + 1e-6) continue;
    if (!best || t < best.t) best = { at: x, edge: i, t };
  }
  return best;
}

/** Clear width (horizontal) or depth (vertical) of a room through point p, anchored to the wall faces. */
export function roomSpan(room: Room, ix: WallIndex, p: Vec2, axis: 'h' | 'v'): NewDimension | null {
  if (!pointInPolygon(p, room.inner)) return null;
  const u = axis === 'h' ? { x: 1, y: 0 } : { x: 0, y: 1 };
  const lo = rayToEdge(room.inner, p, scale(u, -1));
  const hi = rayToEdge(room.inner, p, u);
  if (!lo || !hi) return null;
  const anchorFor = (hit: { at: Vec2; edge: number }): DimAnchor | null => {
    const w = ix.walls.get(room.wallIds[hit.edge]);
    if (!w) return null;
    const side = dot(sub(hit.at, w.a), perp(wallU(w))) >= 0 ? 1 : -1;
    return faceAnchor(w, side, hit.at);
  };
  const r = (q: Vec2): Vec2 => ({ x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 });
  const dim: NewDimension = {
    levelId: room.levelId,
    kind: axis === 'h' ? 'horizontal' : 'vertical',
    a: r(lo.at),
    b: r(hi.at),
    offset: 0,
  };
  const anchors = [anchorFor(lo), anchorFor(hi)];
  if (anchors.some(Boolean)) dim.anchors = anchors;
  return dim;
}

/** Auto interior dimensions: each room's width and depth, set in from its top-left so they clear the room label. */
export function autoInteriorDims(rooms: Room[], ix: WallIndex, minSpan = 36): NewDimension[] {
  const out: NewDimension[] = [];
  for (const room of rooms) {
    const xs = room.inner.map((p) => p.x);
    const ys = room.inner.map((p) => p.y);
    const minX = Math.min(...xs);
    const maxX = Math.max(...xs);
    const minY = Math.min(...ys);
    const maxY = Math.max(...ys);
    if (maxX - minX < minSpan || maxY - minY < minSpan) continue;
    // Close to the top / left walls, clear of the centred room name.
    const inset = (lo: number, hi: number): number => lo + Math.min(Math.max(18, (hi - lo) * 0.12), (hi - lo) / 2);
    // Try a few positions so L-shaped rooms still get a span.
    const tries = [0.2, 0.35, 0.5, 0.65, 0.8];
    const pick = (axis: 'h' | 'v'): NewDimension | null => {
      for (const f of [-1, ...tries]) {
        const p =
          axis === 'h'
            ? { x: (minX + maxX) / 2, y: f < 0 ? inset(minY, maxY) : minY + (maxY - minY) * f }
            : { x: f < 0 ? inset(minX, maxX) : minX + (maxX - minX) * f, y: (minY + maxY) / 2 };
        const d = roomSpan(room, ix, p, axis);
        if (d && dist(d.a, d.b) >= minSpan) return d;
      }
      return null;
    };
    for (const axis of ['h', 'v'] as const) {
      const d = pick(axis);
      if (!d) continue;
      d.auto = true;
      d.autoKind = 'interior';
      out.push(d);
    }
  }
  return out;
}
