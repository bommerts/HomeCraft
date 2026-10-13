// Automatic dimensions (pure):
//
// Auto Exterior Dimensions, like Chief Architect: for each side of each
// building outline on a level, up to three rows outside the house —
//   1. openings (centres), interior walls and wall jogs,
//   2. wall segments: jogs and interior walls,
//   3. the overall size —
// skipping a row that would repeat the next one. Walls set back further
// than the exterior Reach get rows of their own next to them, and rows run
// outside decks, porches and patios attached to that side. Every point is
// anchored (associative) so the rows follow later wall moves.
//
// Auto Room Dimensions: inside each room, a row along each wall offset
// from it (clear of the room label), locating its corners and openings.
// autoInteriorDims (the room's clear width and depth) is kept for the
// Interior Dimension tool.
//
// Chief keeps a wall whole where another wall's end meets its middle (a T),
// so both work per stretch of wall (between its ends and its T's) and per
// room edge, never per whole wall: a wall can be exterior along part of its
// length only, and face several rooms.

import {
  add,
  computeWallOutlines,
  detectFaces,
  dist,
  dot,
  faceProbe,
  labelPoint,
  lineIntersect,
  norm,
  perp,
  pointInPolygon,
  polygonArea,
  roomIndexAt,
  scale,
  sub,
  type RoomEdge,
  type Vec2,
} from '../../core/geometry';
import { nonExteriorWallKinds, nonRoomWallKinds, type Opening, type PlanData, type Room, type Wall, type WallStretch } from '../../core/model';
import { buildWallIndex, faceAnchor, openingPoint, outlineCorner, teeCorner, wallU, walkRun, type WallIndex } from './anchors';
import { readableAngle, textUp } from './dimgeom';
import { RO_ALLOWANCE } from './locate';
import { DEFAULT_LOCATE, type DimAnchor, type DimKind, type Dimension, type LocateSettings } from './types';

export type NewDimension = Omit<Dimension, 'id'>;

/** A stretch of a wall between its ends and T-junctions: along it from end a, and its ends (PlanStore.exteriorStretches). */
export type StretchSpan = Pick<WallStretch, 's0' | 's1' | 'a' | 'b'>;

export interface ExteriorInput {
  levelId: string;
  ix: WallIndex;
  /** Building outlines on the level (PlanStore.footprints): outside faces, positive area. */
  footprints: Vec2[][];
  /** Walls separating a room from the outside along some of their length (PlanStore.exteriorWalls). */
  exteriorWallIds: Set<string>;
  /** Their exterior stretches (PlanStore.exteriorStretches); without them each counts as exterior over its whole length. */
  exteriorStretches?: ReadonlyMap<string, readonly StretchSpan[]>;
  openings: Opening[];
  /** Outlines of decks, porches and patios on the level: rows run outside them. */
  decks?: Vec2[][];
}

export interface AutoOptions {
  firstOffset: number;
  separation: number;
  /** Walls set back further than this from the outermost wall of a side get their own rows (default: never). */
  extReach?: number;
  /** Overall Dimension and Inner Dimension rows (default both). */
  overall?: boolean;
  inner?: boolean;
  /** What the rows locate (Chief: LOCATE AUTO EXTERIOR). */
  locate?: LocateSettings;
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
  const loc = opts.locate ?? DEFAULT_LOCATE.autoExterior;
  const reach = opts.extReach ?? Infinity;
  const wantOverall = opts.overall !== false;
  const wantInner = opts.inner !== false;
  const stretchesOf = (w: Wall): readonly StretchSpan[] =>
    input.exteriorStretches ? (input.exteriorStretches.get(w.id) ?? []) : input.exteriorWallIds.has(w.id) ? [{ s0: 0, s1: dist(w.a, w.b), a: w.a, b: w.b }] : [];
  /** Is the stretch of w running from s (along it from end a) toward its end b (dir 1) or a (dir -1) exterior? */
  const exteriorFrom = (w: Wall, s: number, dir: 1 | -1): boolean => stretchesOf(w).some((st) => st.s0 <= s + dir * 1e-3 && s + dir * 1e-3 <= st.s1);
  type Meeting = { wall: Wall; away: Vec2; exterior: boolean; at: { wall: Wall; end: 'a' | 'b' } };
  /**
   * The walls meeting point J other than `skip`, each going away from it
   * (one way per wall ending there, both ways along a wall J is a T on),
   * whether that part of it is exterior, and the wall end anchoring J.
   */
  const meeting = (J: Vec2, skip: Wall): Meeting[] => {
    const ends = ix.at(J);
    const out: Meeting[] = [];
    for (const e of ends) {
      if (e.wall.id === skip.id) continue;
      const u = wallU(e.wall);
      out.push({ wall: e.wall, away: e.end === 'a' ? u : scale(u, -1), exterior: e.end === 'a' ? exteriorFrom(e.wall, 0, 1) : exteriorFrom(e.wall, dist(e.wall.a, e.wall.b), -1), at: e });
    }
    const at = ends.find((e) => e.wall.id === skip.id) ?? ends[0];
    for (const h of ix.hostsAt(J)) {
      if (h.id === skip.id || !at) continue;
      const u = wallU(h);
      const s = dot(sub(J, h.a), u);
      for (const dir of [1, -1] as const) out.push({ wall: h, away: scale(u, dir), exterior: exteriorFrom(h, s, dir), at });
    }
    return out;
  };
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
    // Exterior stretches of walls on this outline, with their outside side.
    const facing: { w: Wall; st: StretchSpan; side: 1 | -1; N: Vec2; ext: number }[] = [];
    for (const id of input.exteriorWallIds) {
      const w = ix.walls.get(id);
      if (!w) continue;
      const u = wallU(w);
      const n = perp(u);
      const h = w.thickness / 2;
      for (const st of stretchesOf(w)) {
        const mid = scale(add(st.a, st.b), 0.5);
        const side: 1 | -1 = pointInPolygon(add(mid, scale(n, h + 1)), F) ? -1 : 1;
        // The outside face must lie on this outline.
        const face = add(mid, scale(n, side * h));
        const onOutline = edges.some((e) => {
          const t = dot(sub(face, e.p), norm(sub(e.q, e.p)));
          return t > -0.5 && t < e.len + 0.5 && Math.abs(dot(sub(face, e.p), e.N)) < 0.75;
        });
        if (onOutline) facing.push({ w, st, side, N: scale(n, side), ext: dot(face, scale(n, side)) });
      }
    }
    for (const g of groups) {
      const N = g.N;
      // Measuring axis reading left-to-right / top-to-bottom.
      let u = { x: -N.y, y: N.x };
      if (u.x < -1e-9 || (Math.abs(u.x) < 1e-9 && u.y < 0)) u = scale(u, -1);
      const principal = isPrincipal(N);
      const extent = Math.max(...F.map((v) => dot(v, N)));
      // Tiers: the outermost walls, and walls set back further than Reach (each with their own rows).
      const extOf = (e: (typeof edges)[number]): number => dot(e.p, N);
      const tiers: { top: number; edges: typeof edges }[] = [];
      for (const e of [...g.edges].sort((a, b) => extOf(b) - extOf(a))) {
        const t = tiers.find((x) => x.top - extOf(e) <= reach + 0.5);
        if (t) t.edges.push(e);
        else tiers.push({ top: extOf(e), edges: [e] });
      }
      // The outermost tier sits at the outline's extent on this side.
      tiers[0].top = Math.max(tiers[0].top, extent);
      const walls = facing.filter((f) => dot(f.N, N) > 0.9998);
      const tierOfExt = (x: number): number => {
        let best = 0;
        let bestD = Infinity;
        tiers.forEach((t, i) => {
          const dmin = Math.min(...t.edges.map((e) => Math.abs(extOf(e) - x)));
          if (dmin < bestD) {
            bestD = dmin;
            best = i;
          }
        });
        return best;
      };
      // Decks, porches and patios on this side push the rows outward.
      let pushOut = 0;
      const span0 = Math.min(...F.map((v) => dot(v, u)));
      const span1 = Math.max(...F.map((v) => dot(v, u)));
      for (const dk of input.decks ?? []) {
        if (dk.length < 3) continue;
        const du0 = Math.min(...dk.map((v) => dot(v, u)));
        const du1 = Math.max(...dk.map((v) => dot(v, u)));
        if (du1 <= span0 + 1 || du0 >= span1 - 1) continue;
        const dn = Math.max(...dk.map((v) => dot(v, N)));
        // Only decks that reach out past this side (attached to it).
        if (dn > extent + 1 && Math.min(...dk.map((v) => dot(v, N))) < extent + 24) pushOut = Math.max(pushOut, dn - extent);
      }
      const { kind, dir } = axisKind(u);
      const emit = (row: Located[], lineAt: number): void => {
        if (row.length < 2) return;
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
          tool: 'auto-exterior',
        };
        if (dir !== undefined) dim.dir = dir;
        if (row.length > 2) dim.mid = row.slice(1, -1).map((l) => ({ ...l.p }));
        if (row.some((l) => l.anchor)) dim.anchors = row.map((l) => l.anchor);
        out.push(dim);
      };
      tiers.forEach((tier, ti) => {
        const corners: Located[] = [];
        for (const e of tier.edges) for (const p of [e.p, e.q]) corners.push({ p, anchor: cornerAnchor(ix, p) });
        const junctions: Located[] = [];
        const opens: Located[] = [];
        for (const f of walls) {
          if (tiers.length > 1 && tierOfExt(f.ext) !== ti) continue;
          const h = f.w.thickness / 2;
          // The stretch's ends: the wall's ends and the T's along it.
          for (const J of [f.st.a, f.st.b]) {
            for (const e of meeting(J, f.w)) {
              // An interior wall running into the house from this exterior wall.
              if (e.exterior || dot(e.away, f.N) > -0.5) continue;
              const off = scale(f.N, h);
              const { wall, end } = e.at;
              if (loc.intCenters) junctions.push({ p: add(J, off), anchor: { k: 'wend', w: wall.id, end, side: 0, off } });
              if (loc.intPrimary || loc.intSecondary) {
                const half = e.wall.thickness / 2;
                for (const sgn of [-1, 1]) {
                  const face = add(add(J, off), scale(u, sgn * half));
                  junctions.push({ p: face, anchor: { k: 'wend', w: wall.id, end, side: 0, off: add(off, scale(u, sgn * half)) } });
                }
              }
            }
          }
          if (!loc.openings) continue;
          for (const o of input.openings) {
            if (o.wallId !== f.w.id || o.offset < f.st.s0 || o.offset > f.st.s1) continue;
            if (loc.openCenters) opens.push({ p: openingPoint(f.w, o, 'c', f.side), anchor: { k: 'open', o: o.id, at: 'c', side: f.side } });
            if (loc.openSides) for (const at of ['s0', 's1'] as const) opens.push({ p: openingPoint(f.w, o, at, f.side), anchor: { k: 'open', o: o.id, at, side: f.side } });
            if (loc.openRough) for (const at of ['s0', 's1'] as const) opens.push({ p: openingPoint(f.w, o, at, f.side, RO_ALLOWANCE), anchor: { k: 'open', o: o.id, at, side: f.side, d: RO_ALLOWANCE } });
          }
        }
        const row2 = dedupe([...corners, ...junctions], u);
        const row1 = dedupe([...corners, ...junctions, ...opens], u);
        const lineBase = (ti === 0 ? tier.top + pushOut : tier.top) + opts.firstOffset;
        const rows: Located[][] = [];
        if (ti === 0 && principal) {
          let lo = F[0];
          let hi = F[0];
          for (const v of F) {
            const s = dot(v, u);
            const near = (a: Vec2): boolean => Math.abs(dot(a, u) - s) < 0.25 && dot(v, N) > dot(a, N);
            if (s < dot(lo, u) - 0.25 || near(lo)) lo = v;
            if (s > dot(hi, u) + 0.25 || near(hi)) hi = v;
          }
          const row3 = dedupe([{ p: lo, anchor: cornerAnchor(ix, lo) }, { p: hi, anchor: cornerAnchor(ix, hi) }], u);
          if (wantInner && !sameRow(row1, row2, u)) rows.push(row1);
          if (wantInner && (!wantOverall || !sameRow(row2, row3, u))) rows.push(row2);
          if (wantOverall) rows.push(row3);
        } else if (wantInner) {
          if (!sameRow(row1, row2, u)) rows.push(row1);
          rows.push(row2);
        } else if (ti === 0 && wantOverall) rows.push(row2);
        rows.forEach((row, k) => emit(row, lineBase + k * opts.separation));
      });
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Inputs from plan data (shared by the commands and Auto Refresh)

/** Outlines of decks, porches and patios on a level (from the decks feature's data, if any). */
export function deckOutlines(d: PlanData, levelId: string): Vec2[][] {
  const decks = (d as unknown as { decks?: { levelId?: string; pts?: Vec2[] }[] }).decks ?? [];
  return decks.filter((k) => k.levelId === levelId && Array.isArray(k.pts) && k.pts.length >= 3).map((k) => k.pts!);
}

/**
 * Rooms, outlines and exterior walls of a level computed from plan data
 * (like PlanStore): a wall is exterior along each stretch (between its ends
 * and T's) with a room on one side only (PlanStore.exteriorStretches).
 */
export function levelGeometry(
  d: PlanData,
  levelId: string,
): { walls: Wall[]; ix: WallIndex; rooms: import('../../core/geometry').Room[]; footprints: Vec2[][]; exterior: Set<string>; exteriorStretches: Map<string, StretchSpan[]> } {
  const walls = d.walls.filter((w) => w.levelId === levelId);
  const outlines = computeWallOutlines(walls);
  const ix = buildWallIndex(walls, outlines);
  const faces = detectFaces(walls.filter((w) => !nonRoomWallKinds.has(w.kind ?? 'wall')));
  const stretches = new Map<string, { s0: number; s1: number; a: Vec2; b: Vec2; left: number; right: number }[]>();
  for (const st of faces.stretches) {
    let list = stretches.get(st.wallId);
    if (!list) stretches.set(st.wallId, (list = []));
    list.push(st);
  }
  const exteriorStretches = new Map<string, StretchSpan[]>();
  for (const w of walls) {
    if (nonExteriorWallKinds.has(w.kind ?? 'wall')) continue;
    // Walls that bound no rooms: one stretch, a room looked for beside its middle.
    const probe = (side: 1 | -1): number => roomIndexAt(faces.rooms, faceProbe(w.a, w.b, w.thickness, side));
    const list = stretches.get(w.id) ?? [{ s0: 0, s1: dist(w.a, w.b), a: w.a, b: w.b, left: probe(1), right: probe(-1) }];
    const ext = list.filter((st) => st.left < 0 !== st.right < 0).map((st) => ({ s0: st.s0, s1: st.s1, a: st.a, b: st.b }));
    if (ext.length) exteriorStretches.set(w.id, ext);
  }
  return { walls, ix, rooms: faces.rooms, footprints: faces.outer, exterior: new Set(exteriorStretches.keys()), exteriorStretches };
}

/** The Auto Exterior input of a level, from plan data. */
export function exteriorInput(d: PlanData, levelId: string, minArea = 0): ExteriorInput {
  const g = levelGeometry(d, levelId);
  const ids = new Set(g.walls.map((w) => w.id));
  // Outlines enclosing less than the Minimum Area are left alone.
  const footprints = g.footprints.filter((f) => Math.abs(polygonArea(f)) >= minArea);
  return {
    levelId,
    ix: g.ix,
    footprints,
    exteriorWallIds: g.exterior,
    exteriorStretches: g.exteriorStretches,
    openings: d.openings.filter((o) => ids.has(o.wallId)),
    decks: deckOutlines(d, levelId),
  };
}

// ---------------------------------------------------------------------------
// Auto Room Dimensions

export interface RoomLike {
  id?: string;
  levelId: string;
  inner: Vec2[];
  wallIds: string[];
  /** The part of its wall each edge runs along (Room.edges); without them, the whole wall. */
  edges?: RoomEdge[];
}

export interface RoomDimOptions {
  /** Distance of the rows from the walls (inside the room). */
  offset: number;
  locate?: LocateSettings;
  /** Rows outside the room instead of inside. */
  outside?: boolean;
  /** Repeat a row that another wall of the room already gives. */
  allowDuplicates?: boolean;
  /** The room label's box (centre and half sizes): rows inside the room stay clear of it. */
  label?: { at: Vec2; hw: number; hh: number };
  /** Character height of the labels (default 6"). */
  textSize?: number;
  /** The default text position: unless it is 'centered', each row's text goes on its wall's side, away from the room's middle. */
  textPos?: 'above' | 'centered' | 'below';
}

/** Approximate box of a room label (name, size and area lines) centred at `at`. */
export function roomLabelBox(at: Vec2, name: string, sizeText = "00'-0\" x 00'-0\""): { at: Vec2; hw: number; hh: number } {
  const w = Math.max(name.length * 9 * 0.6, sizeText.length * 6 * 0.6);
  return { at, hw: w / 2 + 2, hh: ((name ? 9 : 0) + 6 + 6) * 0.675 + 1 };
}

/** Auto Room Dimensions for one room: a row along each wall, inside the room. */
export function autoRoomDims(room: RoomLike, ix: WallIndex, openings: Opening[], opts: RoomDimOptions): NewDimension[] {
  const loc = opts.locate ?? DEFAULT_LOCATE.autoRoom;
  const poly = room.inner;
  const n = poly.length;
  if (n < 3) return [];
  const out: NewDimension[] = [];
  const seen = new Set<string>();
  const inside = (p: Vec2): boolean => pointInPolygon(p, poly);
  // Merge collinear edges into runs, keeping the wall of their first piece
  // and the part of each wall the run covers (a wall others tee into is in
  // several rooms).
  type Span = { wallId: string; s0: number; s1: number };
  const spanOf = (i: number): Span => room.edges?.[i] ?? { wallId: room.wallIds[i], s0: -Infinity, s1: Infinity };
  const runs: { a: Vec2; b: Vec2; walls: string[]; spans: Span[] }[] = [];
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    if (dist(a, b) < 0.05) continue;
    const last = runs[runs.length - 1];
    if (last && Math.abs(dot(norm(sub(last.b, last.a)), norm(sub(b, a))) - 1) < 1e-6 && dist(last.b, a) < 0.05) {
      last.b = b;
      last.walls.push(room.wallIds[i]);
      last.spans.push(spanOf(i));
    } else runs.push({ a, b, walls: [room.wallIds[i]], spans: [spanOf(i)] });
  }
  if (runs.length > 1) {
    const f = runs[0];
    const l = runs[runs.length - 1];
    if (Math.abs(dot(norm(sub(f.b, f.a)), norm(sub(l.b, l.a))) - 1) < 1e-6 && dist(l.b, f.a) < 0.05) {
      f.a = l.a;
      f.walls = [...l.walls, ...f.walls];
      f.spans = [...l.spans, ...f.spans];
      runs.pop();
    }
  }
  for (const r of runs) {
    const L = dist(r.a, r.b);
    if (L < 24) continue;
    const u0 = norm(sub(r.b, r.a));
    let inward = perp(u0);
    const mid = scale(add(r.a, r.b), 0.5);
    if (!inside(add(mid, scale(inward, 1)))) inward = scale(inward, -1);
    // Measure left to right / top to bottom.
    const u = u0.x < -1e-9 || (Math.abs(u0.x) < 1e-9 && u0.y < 0) ? scale(u0, -1) : u0;
    const depth = Math.max(...poly.map((v) => dot(sub(v, r.a), inward)));
    let off = Math.min(opts.offset, depth / 4);
    const lab = opts.label;
    if (lab && !opts.outside) {
      // Keep the row clear of the room label when the label sits over this wall.
      const sa = dot(r.a, u);
      const sb = dot(r.b, u);
      const along = Math.abs(u.x) * lab.hw + Math.abs(u.y) * lab.hh;
      const across = Math.abs(inward.x) * lab.hw + Math.abs(inward.y) * lab.hh;
      const c = dot(lab.at, u);
      if (c + along > Math.min(sa, sb) && c - along < Math.max(sa, sb)) {
        const edge = dot(sub(lab.at, r.a), inward) - across - 3;
        const minOff = Math.min(off, (opts.textSize ?? 6) * 1.5);
        if (edge < off) off = Math.max(minOff, edge);
      }
    }
    const lineAt = opts.outside ? sub(r.a, scale(inward, opts.offset)) : add(r.a, scale(inward, off));
    const w = ix.walls.get(r.walls[0]);
    const pts: Located[] = [];
    const sideOf = (x: Wall, p: Vec2): 1 | -1 => (dot(sub(add(p, scale(inward, 1)), x.a), perp(wallU(x))) >= 0 ? 1 : -1);
    const runWalls = [...new Set(r.walls)].flatMap((id) => ix.walls.get(id) ?? []);
    const cornerOf = (p: Vec2): DimAnchor | null => {
      if (!w) return null;
      // The end of the run's face at p, from any of its walls (a wall ending on the face blocks the walk from the others).
      for (const x of runWalls) {
        const side = sideOf(x, p);
        for (const end of ['a', 'b'] as const) {
          const rr = walkRun(ix, x, end, side);
          if (dist(rr.point, p) < 0.75) return { k: 'wend', w: x.id, end, side };
        }
      }
      // A corner where a wall tees into the run (Chief keeps the wall whole there): at that wall's end.
      for (const host of runWalls) {
        const t = teeCorner(ix, host, p);
        if (t) return t;
      }
      return faceAnchor(w, sideOf(w, p), p);
    };
    pts.push({ p: r.a, anchor: cornerOf(r.a) }, { p: r.b, anchor: cornerOf(r.b) });
    if (loc.openings) {
      for (const sp of r.spans) {
        const ww = ix.walls.get(sp.wallId);
        if (!ww) continue;
        const side: 1 | -1 = dot(sub(add(mid, scale(inward, 1)), ww.a), perp(wallU(ww))) >= 0 ? 1 : -1;
        for (const o of openings) {
          // Only the openings along this room's part of the wall.
          if (o.wallId !== sp.wallId || o.offset < sp.s0 || o.offset > sp.s1) continue;
          const marks: { at: 'c' | 's0' | 's1'; d?: number }[] = [];
          if (loc.openCenters) marks.push({ at: 'c' });
          if (loc.openSides) marks.push({ at: 's0' }, { at: 's1' });
          if (loc.openRough) marks.push({ at: 's0', d: RO_ALLOWANCE }, { at: 's1', d: RO_ALLOWANCE });
          for (const m of marks) pts.push({ p: openingPoint(ww, o, m.at, side, m.d ?? 0), anchor: { k: 'open', o: o.id, at: m.at, side, ...(m.d ? { d: m.d } : {}) } });
        }
      }
    }
    const row = dedupe(pts, u);
    if (row.length < 2) continue;
    // A row another wall of the room already gives (e.g. the opposite wall of a plain room) is skipped.
    const key = `${Math.abs(u.x) > Math.abs(u.y) ? 'h' : 'v'}|${row.map((l) => Math.round(dot(l.p, u) * 10)).join(',')}`;
    if (!opts.allowDuplicates && seen.has(key)) continue;
    seen.add(key);
    const { kind, dir } = axisKind(u);
    const a = row[0].p;
    const nu = perp(u);
    const dim: NewDimension = {
      levelId: room.levelId,
      kind,
      a: { ...a },
      b: { ...row[row.length - 1].p },
      offset: Math.round((dot(lineAt, nu) - dot(a, nu)) * 1000) / 1000,
      auto: true,
      autoKind: 'room',
      tool: 'auto-room',
      wallWidths: false,
      autoAt: labelPoint(poly),
    };
    if (room.id) dim.autoRoom = room.id;
    if (opts.textPos && opts.textPos !== 'centered') {
      // The text on the wall's side of the line, so the middle of the room (and its label) stays clear.
      const up = textUp(readableAngle(Math.atan2(u.y, u.x)));
      dim.textPos = dot(up, inward) < 0 ? 'above' : 'below';
    }
    if (dir !== undefined) dim.dir = dir;
    if (row.length > 2) dim.mid = row.slice(1, -1).map((l) => ({ ...l.p }));
    if (row.some((l) => l.anchor)) dim.anchors = row.map((l) => l.anchor);
    out.push(dim);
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
    tool: 'interior',
    wallWidths: false,
  };
  const anchors = [anchorFor(lo), anchorFor(hi)];
  if (anchors.some(Boolean)) dim.anchors = anchors;
  return dim;
}

/** Each room's width and depth, set in from its top-left so they clear the room label. */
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
