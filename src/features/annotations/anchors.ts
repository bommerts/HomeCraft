// Associative dimension points. A dimension point can be anchored to what it
// locates (a wall run's end on one face, a point on a wall face, a door or
// window, a library object, a CAD vertex) and is re-resolved from the model,
// so dimensions follow walls and objects as they move.
//
// Wall runs: a wall may be split where other walls meet it (older plans) or
// stay whole there (Chief keeps a wall whole where another wall's end meets
// its middle, a T), so "the end of this wall" means walking along straight
// continuations until the face actually turns (or, for the centerline, until
// a real joint); a wall the run ends on the middle of, or a T on a wall it
// walks onto, stops it as walls ending there would. That keeps a dimension
// on the outside of a wall correct when an interior wall is later T'd into
// it. The corner a T makes on a whole wall's face is the end of the wall
// teeing in (teeCorner). Pure (no DOM).

import { add, computeWallOutlines, cross, dist, dot, norm, perp, scale, sub, teePoints, type Vec2, type WallOutline } from '../../core/geometry';
import type { Opening, PlacedObject, PlanData, Wall } from '../../core/model';
import type { CadShape } from '../cad-tools/types';
import { arcThrough } from '../cad-tools/geom';
import type { DimAnchor } from './types';

const JOINT_EPS = 0.5;

export interface WallIndex {
  walls: Map<string, Wall>;
  outlines: Map<string, WallOutline>;
  /** Wall ends at plan point p. */
  at(p: Vec2): { wall: Wall; end: 'a' | 'b' }[];
  /** Per wall id, the T-junctions along it from end a (teePoints: where other walls end on its middle). */
  tees: Map<string, Vec2[]>;
  /** Walls that point p lies on the middle of: p is a T-junction on them. */
  hostsAt(p: Vec2): Wall[];
}

export function buildWallIndex(walls: Wall[], outlines?: Map<string, WallOutline>): WallIndex {
  const map = new Map(walls.map((w) => [w.id, w]));
  const outs = outlines ?? computeWallOutlines(walls);
  const grid = new Map<string, { wall: Wall; end: 'a' | 'b' }[]>();
  const key = (x: number, y: number): string => `${x},${y}`;
  for (const w of walls) {
    for (const end of ['a', 'b'] as const) {
      const p = w[end];
      const k = key(Math.round(p.x), Math.round(p.y));
      let list = grid.get(k);
      if (!list) grid.set(k, (list = []));
      list.push({ wall: w, end });
    }
  }
  const tees = teePoints(walls);
  const hostGrid = new Map<string, { wall: Wall; p: Vec2 }[]>();
  for (const [id, pts] of tees) {
    for (const p of pts) {
      const k = key(Math.round(p.x), Math.round(p.y));
      let list = hostGrid.get(k);
      if (!list) hostGrid.set(k, (list = []));
      list.push({ wall: map.get(id)!, p });
    }
  }
  /** Entries of a grid within JOINT_EPS of p. */
  const near = <T>(g: Map<string, T[]>, p: Vec2, at: (e: T) => Vec2): T[] => {
    const out: T[] = [];
    const cx = Math.round(p.x);
    const cy = Math.round(p.y);
    for (let dx = -1; dx <= 1; dx++) {
      for (let dy = -1; dy <= 1; dy++) {
        for (const e of g.get(key(cx + dx, cy + dy)) ?? []) if (dist(at(e), p) < JOINT_EPS) out.push(e);
      }
    }
    return out;
  };
  return {
    walls: map,
    outlines: outs,
    at: (p) => near(grid, p, (e) => e.wall[e.end]),
    tees,
    hostsAt: (p) => [...new Set(near(hostGrid, p, (e) => e.p).map((e) => e.wall))],
  };
}

export const wallU = (w: Wall): Vec2 => norm(sub(w.b, w.a));

/** Outline corner of a wall end on a side (+1 left of a->b, -1 right). */
export function outlineCorner(o: WallOutline, end: 'a' | 'b', side: 1 | -1): Vec2 {
  if (end === 'a') return side > 0 ? o.aLeft : o.aRight;
  return side > 0 ? o.bLeft : o.bRight;
}

export interface RunEnd {
  /** The last wall of the run and the end it was walked toward (a T on that wall may stop it short: then `joint` is that T). */
  wall: Wall;
  end: 'a' | 'b';
  /** The face side relative to that last wall's own a->b direction. */
  side: -1 | 0 | 1;
  /** Centerline joint at the run's end. */
  joint: Vec2;
  /** The located point: the joint (side 0) or the face corner. */
  point: Vec2;
  /** Every wall walked through, starting with the first. */
  walls: Wall[];
}

/**
 * Walk from wall `w` toward its end `end` while the wall continues straight:
 * for the centerline (side 0) only through plain splits (exactly one other
 * wall, collinear); for a face, also past walls meeting on the other side,
 * stopping where a wall meets on this face's side or the thickness changes.
 * A wall running through the joint (the walked wall tees into its middle)
 * meets it from both sides, as the two pieces of a wall split there would.
 * On each wall walked onto, the first T past the joint (any, for the
 * centerline; a wall teeing into this face, for a face) ends the run, as the
 * end of the piece split there would.
 */
export function walkRun(ix: WallIndex, w: Wall, end: 'a' | 'b', side: -1 | 0 | 1): RunEnd {
  let cur = w;
  let curEnd = end;
  let curSide = side;
  const walls: Wall[] = [w];
  const seen = new Set<string>([w.id]);
  for (let guard = 0; guard < 500; guard++) {
    const J = cur[curEnd];
    const u = wallU(cur);
    const t = curEnd === 'b' ? u : scale(u, -1);
    // Face side measured against the traversal direction's left normal.
    const sT = curSide * (curEnd === 'b' ? 1 : -1);
    const others = ix.at(J).filter((e) => e.wall.id !== cur.id);
    const dirAway = (e: { wall: Wall; end: 'a' | 'b' }): Vec2 => (e.end === 'a' ? wallU(e.wall) : scale(wallU(e.wall), -1));
    const through = ix.hostsAt(J).flatMap((h) => (h.id === cur.id ? [] : [wallU(h), scale(wallU(h), -1)]));
    const cont = others.find((e) => dot(dirAway(e), t) > 0.9999 && !seen.has(e.wall.id));
    let go = !!cont;
    if (cont) {
      if (curSide === 0) go = others.length === 1 && !through.length;
      else {
        if (Math.abs(cont.wall.thickness - cur.thickness) > 0.01) go = false;
        for (const d of [...others.filter((e) => e !== cont).map(dirAway), ...through]) {
          const c = cross(t, d);
          if (Math.abs(c) < 1e-6) continue;
          if (Math.sign(c) === sT) go = false;
        }
      }
    }
    if (!go || !cont) {
      const o = ix.outlines.get(cur.id);
      const point = curSide === 0 || !o ? { ...J } : { ...outlineCorner(o, curEnd, curSide as 1 | -1) };
      return { wall: cur, end: curEnd, side: curSide, joint: { ...J }, point, walls };
    }
    const next = cont.wall;
    const nextEnd: 'a' | 'b' = cont.end === 'a' ? 'b' : 'a';
    // Keep the same physical face: express it against the next wall's direction.
    curSide = (nextEnd === 'b' ? sT : -sT) as -1 | 0 | 1;
    cur = next;
    curEnd = nextEnd;
    seen.add(next.id);
    walls.push(next);
    const tee = teeStop(ix, next, nextEnd, curSide);
    if (tee) return { wall: next, end: nextEnd, side: curSide, ...tee, walls };
  }
  return { wall: cur, end: curEnd, side: curSide, joint: { ...cur[curEnd] }, point: { ...cur[curEnd] }, walls };
}

/**
 * The first T on wall w walking toward its end `end` from the other one:
 * for the centerline (side 0) any T, located at the T; for a face, the
 * nearest wall teeing into that face, located at its corner on the face.
 */
function teeStop(ix: WallIndex, w: Wall, end: 'a' | 'b', side: -1 | 0 | 1): { joint: Vec2; point: Vec2 } | null {
  if (side === 0) {
    const ts = ix.tees.get(w.id) ?? [];
    const J = end === 'b' ? ts[0] : ts[ts.length - 1];
    return J ? { joint: { ...J }, point: { ...J } } : null;
  }
  const gaps = teeGapList(ix, w, side);
  if (!gaps.length) return null;
  const g = end === 'b' ? gaps[0] : gaps.reduce((m, x) => (x.s1 > m.s1 ? x : m));
  const u = wallU(w);
  const s = end === 'b' ? g.s0 : g.s1;
  return { joint: { ...g.J }, point: add(add(w.a, scale(u, s)), scale(perp(u), (side * w.thickness) / 2)) };
}

/** teeGaps with the T each gap is at. */
function teeGapList(ix: WallIndex, w: Wall, side: 1 | -1): { s0: number; s1: number; J: Vec2 }[] {
  const u = wallU(w);
  const out: { s0: number; s1: number; J: Vec2 }[] = [];
  for (const J of ix.tees.get(w.id) ?? []) {
    for (const e of ix.at(J)) {
      if (e.wall.id === w.id) continue;
      const c = cross(u, sub(e.wall[e.end === 'a' ? 'b' : 'a'], J));
      if (Math.abs(c) < 1e-6 || Math.sign(c) !== side) continue;
      const o = ix.outlines.get(e.wall.id);
      const ss = (o ? [outlineCorner(o, e.end, 1), outlineCorner(o, e.end, -1)] : [J]).map((p) => dot(sub(p, w.a), u));
      out.push({ s0: Math.min(...ss), s1: Math.max(...ss), J });
    }
  }
  return out.sort((m, n) => m.s0 - n.s0);
}

/**
 * Along wall w from its end a, where the walls teeing into its face on
 * `side` (+1 left of a->b, -1 right) meet that face: from one corner of the
 * wall teeing in to the other, sorted. Such a wall interrupts the face as
 * the pieces of w split at the T would end there.
 */
export function teeGaps(ix: WallIndex, w: Wall, side: 1 | -1): [number, number][] {
  return teeGapList(ix, w, side).map((g) => [g.s0, g.s1]);
}

/**
 * The corner at p that a wall teeing into the middle of `host` makes with
 * its face (Chief keeps the host whole there), as an anchor on the end of
 * the wall teeing in; null when no T of the host has a corner at p.
 */
export function teeCorner(ix: WallIndex, host: Wall, p: Vec2): DimAnchor | null {
  for (const J of ix.tees.get(host.id) ?? []) {
    for (const e of ix.at(J)) {
      const o = ix.outlines.get(e.wall.id);
      if (!o || e.wall.id === host.id) continue;
      for (const side of [1, -1] as const) {
        if (dist(outlineCorner(o, e.end, side), p) >= 0.75) continue;
        if (walkRun(ix, e.wall, e.end, side).wall.id === e.wall.id) return { k: 'wend', w: e.wall.id, end: e.end, side };
      }
    }
  }
  return null;
}

/** Every wall on the same straight line as w, connected end to end (passing through T junctions). */
export function straightLine(ix: WallIndex, w: Wall): Wall[] {
  const out: Wall[] = [w];
  const seen = new Set<string>([w.id]);
  for (const start of ['a', 'b'] as const) {
    let cur = w;
    let end: 'a' | 'b' = start;
    for (let guard = 0; guard < 500; guard++) {
      const t = end === 'b' ? wallU(cur) : scale(wallU(cur), -1);
      const next = ix.at(cur[end]).find((e) => !seen.has(e.wall.id) && dot(e.end === 'a' ? wallU(e.wall) : scale(wallU(e.wall), -1), t) > 0.9999);
      if (!next) break;
      seen.add(next.wall.id);
      out.push(next.wall);
      cur = next.wall;
      end = next.end === 'a' ? 'b' : 'a';
    }
  }
  return out;
}

/** Everything anchors can locate on one level. */
export interface AnchorWorld {
  levelId: string;
  ix: WallIndex;
  openings: Map<string, Opening>;
  objects: Map<string, PlacedObject>;
  cad: Map<string, CadShape>;
}

export function buildAnchorWorld(d: PlanData, levelId: string, outlines?: Map<string, WallOutline>): AnchorWorld {
  const walls = d.walls.filter((w) => w.levelId === levelId);
  const ix = buildWallIndex(walls, outlines);
  const openings = new Map<string, Opening>();
  for (const o of d.openings) if (ix.walls.has(o.wallId)) openings.set(o.id, o);
  const objects = new Map<string, PlacedObject>();
  for (const o of d.objects) if (o.levelId === levelId) objects.set(o.id, o);
  const cad = new Map<string, CadShape>();
  for (const s of d.cadShapes ?? []) if (s.levelId === levelId) cad.set(s.id, s);
  return { levelId, ix, openings, objects, cad };
}

/** Local axes of a placed object. */
export function objectAxes(o: PlacedObject): { ux: Vec2; uy: Vec2 } {
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  return { ux: { x: c, y: s }, uy: { x: -s, y: c } };
}

/** Plan point of an opening position on a face (side 0 = centerline). */
export function openingPoint(w: Wall, o: Opening, at: 'c' | 's0' | 's1', side: -1 | 0 | 1, d = 0): Vec2 {
  const u = wallU(w);
  const s = at === 'c' ? o.offset : at === 's0' ? o.offset - o.width / 2 - d : o.offset + o.width / 2 + d;
  return add(add(w.a, scale(u, s)), scale(perp(u), (side * w.thickness) / 2));
}

/**
 * Where an anchor is now, or null when what it located is gone. `prev` is
 * where the point was: a point on a wall face keeps its place along the
 * wall (projected onto the face) when the wall is stretched or moved.
 */
export function resolveAnchor(world: AnchorWorld, an: DimAnchor, prev?: Vec2): Vec2 | null {
  switch (an.k) {
    case 'wend': {
      const w = world.ix.walls.get(an.w);
      if (!w) return null;
      const p = walkRun(world.ix, w, an.end, an.side).point;
      return an.off ? add(p, an.off) : p;
    }
    case 'wpt': {
      const w = world.ix.walls.get(an.w);
      if (!w) return null;
      const u = wallU(w);
      const s = prev ? dot(sub(prev, w.a), u) : an.s;
      return add(add(w.a, scale(u, s)), scale(perp(u), (an.side * w.thickness) / 2));
    }
    case 'open': {
      const o = world.openings.get(an.o);
      const w = o && world.ix.walls.get(o.wallId);
      if (!o || !w) return null;
      return openingPoint(w, o, an.at, an.side, an.d ?? 0);
    }
    case 'obj': {
      const o = world.objects.get(an.o);
      if (!o) return null;
      const { ux, uy } = objectAxes(o);
      const lx = o.mirrored ? -an.lx : an.lx;
      return add(add({ x: o.x, y: o.y }, scale(ux, (lx * o.width) / 2)), scale(uy, (an.ly * o.depth) / 2));
    }
    case 'cad': {
      const s = world.cad.get(an.id);
      if (!s) return null;
      if (s.kind === 'arc' && an.i === 3 && s.pts.length === 3) return arcThrough(s.pts[0], s.pts[1], s.pts[2])?.c ?? null;
      const p = s.pts[an.i];
      return p ? { ...p } : null;
    }
  }
}

/** Does an anchor locate the given entity? */
export function anchorRefersTo(an: DimAnchor | null | undefined, type: string, id: string, world?: AnchorWorld): boolean {
  if (!an) return false;
  switch (an.k) {
    case 'wend':
      if (type !== 'wall') return false;
      if (an.w === id) return true;
      if (!world) return false;
      {
        const w = world.ix.walls.get(an.w);
        return !!w && walkRun(world.ix, w, an.end, an.side).walls.some((x) => x.id === id);
      }
    case 'wpt':
      return type === 'wall' && an.w === id;
    case 'open':
      return type === 'opening' && an.o === id;
    case 'obj':
      return type === 'object' && an.o === id;
    case 'cad':
      return type === 'cad' && an.id === id;
  }
}

// ---------------------------------------------------------------------------
// Snap candidates for dimension tools

export type SnapKind = 'joint' | 'corner' | 'surface' | 'opening' | 'object' | 'cad';

export interface SnapCandidate {
  p: Vec2;
  kind: SnapKind;
  anchor: DimAnchor;
}

/** Points dimensions can lock onto: real wall corners (centerline and faces), door/window sides and centres, object corners/edges/centres, CAD vertices. */
export function snapCandidates(world: AnchorWorld): SnapCandidate[] {
  const out: SnapCandidate[] = [];
  const seen = new Set<string>();
  const push = (c: SnapCandidate): void => {
    const k = `${Math.round(c.p.x * 4)},${Math.round(c.p.y * 4)}`;
    if (seen.has(k)) return;
    seen.add(k);
    out.push(c);
  };
  for (const w of world.ix.walls.values()) {
    for (const end of ['a', 'b'] as const) {
      for (const side of [0, 1, -1] as const) {
        const r = walkRun(world.ix, w, end, side);
        if (r.wall.id !== w.id) continue; // not a real corner: the run goes on
        push({ p: r.point, kind: side === 0 ? 'joint' : 'corner', anchor: { k: 'wend', w: w.id, end, side } });
      }
    }
  }
  for (const o of world.openings.values()) {
    const w = world.ix.walls.get(o.wallId);
    if (!w) continue;
    for (const at of ['s0', 'c', 's1'] as const) {
      for (const side of [1, -1, 0] as const) push({ p: openingPoint(w, o, at, side), kind: 'opening', anchor: { k: 'open', o: o.id, at, side } });
    }
  }
  for (const o of world.objects.values()) {
    const { ux, uy } = objectAxes(o);
    for (const lx of [-1, 0, 1]) {
      for (const ly of [-1, 0, 1]) {
        const ax = o.mirrored ? -lx : lx;
        const p = add(add({ x: o.x, y: o.y }, scale(ux, (ax * o.width) / 2)), scale(uy, (ly * o.depth) / 2));
        push({ p, kind: 'object', anchor: { k: 'obj', o: o.id, lx, ly } });
      }
    }
  }
  for (const s of world.cad.values()) {
    s.pts.forEach((p, i) => push({ p: { ...p }, kind: 'cad', anchor: { k: 'cad', id: s.id, i } }));
    if (s.kind === 'arc' && s.pts.length === 3) {
      const a = arcThrough(s.pts[0], s.pts[1], s.pts[2]);
      if (a) push({ p: a.c, kind: 'cad', anchor: { k: 'cad', id: s.id, i: 3 } });
    }
  }
  return out;
}

/** Wall face lines for surface snapping: [start, end] with the wall and side; a wall teeing into a face interrupts it. */
export function faceLines(world: AnchorWorld): { a: Vec2; b: Vec2; wall: Wall; side: 1 | -1 }[] {
  const out: { a: Vec2; b: Vec2; wall: Wall; side: 1 | -1 }[] = [];
  for (const w of world.ix.walls.values()) {
    const o = world.ix.outlines.get(w.id);
    if (!o) continue;
    const u = wallU(w);
    for (const side of [1, -1] as const) {
      const a = side > 0 ? o.aLeft : o.aRight;
      const b = side > 0 ? o.bLeft : o.bRight;
      const sa = dot(sub(a, w.a), u);
      const at = (s: number): Vec2 => add(a, scale(u, s - sa));
      let from = a;
      for (const [s0, s1] of teeGaps(world.ix, w, side)) {
        out.push({ a: from, b: at(s0), wall: w, side });
        from = at(s1);
      }
      out.push({ a: from, b, wall: w, side });
    }
  }
  return out;
}

/** Anchor for a point on a wall face. */
export function faceAnchor(w: Wall, side: -1 | 0 | 1, p: Vec2): DimAnchor {
  const s = Math.round(dot(sub(p, w.a), wallU(w)) * 1000) / 1000;
  return { k: 'wpt', w: w.id, s, side };
}
