// Automatic roofs (Chief Architect's Build Roof): every exterior wall of a
// building's footprint produces a roof plane at the default pitch — a hip
// roof by default. Wall directives turn edges into gables (vertical, the
// planes beside them run past), high shed walls, Dutch gables, saltbox
// pitches and gambrel/mansard upper pitches. The planes come from a weighted
// straight skeleton (./skeleton.ts) of the footprint, so they meet in true
// ridges, hips and valleys for any simple footprint, then each plane is
// extended over the eave and gable overhangs.
//
// Levels: the roof of a level covers the part of its footprint that the level
// above does not cover; edges along the upper level's walls do not move, so
// lower roofs die into the upper walls.

import { add, cross, dist, dot, lineIntersect, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { PlanStore, nonExteriorWallKinds, type Level, type PlanData, type Wall } from '../../core/model';
import { roomKind } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { isRaked } from '../walls/data';
import { ccw, cleanPolygon, distToSegment, insideOrOn, offsetEdges, regionsOf, unionByEdges, unionPolygons, type Region } from './poly';
import { straightSkeleton, type SkEdge, type SkFace } from './skeleton';
import { roofingFor, roofRaise, roofSettings, verticalThickness, type BayRoof, type GableLine, type RoofPlaneOptions, type RoofSettings, type WallRoofDirectives } from './types';

export type EdgeKind = 'eave' | 'gable' | 'shed' | 'upper';

/** One edge of a roof region with the roof rules that apply to it. */
export interface RoofEdge {
  a: Vec2;
  b: Vec2;
  kind: EdgeKind;
  /** Pitch of the plane bearing on the edge (eaves). */
  pitch: number;
  /** Horizontal overhang beyond the wall face. */
  overhang: number;
  /** Absolute height of the roof's top surface over the wall's outer face. */
  base: number;
  /** Scheduled pitch changes (absolute heights); pitch 0 = becomes vertical (Dutch gable). */
  changes: { t: number; pitch: number }[];
  wallIds: string[];
  /** Top of the wall (or the gable's wall) under the edge, above its floor, that the roof bears on; none along an upper floor. */
  top?: number;
}

const MIN_PITCH = 0.25;
const clampPitch = (p: number): number => Math.max(MIN_PITCH, Math.min(48, p));

/** A temporary store over plan data (footprints, rooms, exterior walls) for code that only has PlanData. */
export function storeFor(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.data = d;
  return s;
}

/** The top of wall `w` (above its floor) that a roof edge along it at plan point `at` bears on. */
export type WallTop = (w: Wall, at: Vec2) => number;

/**
 * Wall tops for roof edges: a wall's height, or for a raked wall its top
 * where the stretch of it under the edge starts. Chief keeps a raked wall
 * whole where walls tee into it, and a wall split there starts each piece
 * at that top, so both bear the roof alike.
 */
export function wallTops(st: PlanStore): WallTop {
  return (w, at) => {
    if (!isRaked(w)) return w.height;
    const L = dist(w.a, w.b);
    const s = Math.max(0, Math.min(L, dot(sub(at, w.a), norm(sub(w.b, w.a)))));
    const s0 = st.wallStretches(w.levelId).get(w.id)?.find((x) => s >= x.s0 - 1e-6 && s <= x.s1 + 1e-6)?.s0 ?? 0;
    return Math.round((w.height + (((w.heightB as number) - w.height) * s0) / L) * 1000) / 1000;
  };
}

const plainTop: WallTop = (w) => w.height;

/** Directives of the wall whose face runs along segment a-b (a wall of the level), or null. */
function wallAlong(walls: Wall[], a: Vec2, b: Vec2): Wall | null {
  const m = scale(add(a, b), 0.5);
  const d = norm(sub(b, a));
  let best: Wall | null = null;
  let bestScore = Infinity;
  for (const w of walls) {
    const L = dist(w.a, w.b);
    if (L < 1) continue;
    const u = scale(sub(w.b, w.a), 1 / L);
    if (Math.abs(cross(d, u)) > 0.03) continue;
    const off = Math.abs(dot(sub(m, w.a), perp(u)));
    const score = Math.abs(off - w.thickness / 2);
    if (score > 1.25) continue;
    const s = dot(sub(m, w.a), u);
    if (s < -w.thickness - 1 || s > L + w.thickness + 1) continue;
    if (score < bestScore) {
      bestScore = score;
      best = w;
    }
  }
  return best;
}

function onPolygonEdges(polys: Vec2[][], a: Vec2, b: Vec2): boolean {
  const m = scale(add(a, b), 0.5);
  const d = norm(sub(b, a));
  for (const poly of polys) {
    for (let i = 0; i < poly.length; i++) {
      const p = poly[i];
      const q = poly[(i + 1) % poly.length];
      if (dist(p, q) < 1e-6) continue;
      if (Math.abs(cross(d, norm(sub(q, p)))) > 0.03) continue;
      if (distToSegment(m, p, q) < 1) return true;
    }
  }
  return false;
}

/** Height above the floor where an upper pitch / Dutch gable starts by default. */
export function defaultUpperStart(wallHeight: number): number {
  return wallHeight + 36;
}

// ---------------------------------------------------------------------------
// Gable/Roof Lines: a cross gable over the wall the line is drawn outside of.

/** The area a Gable/Roof Line adds to a footprint, and the rules of its edges. */
export interface GableBump {
  line: GableLine;
  /** Rectangle from the wall face out to the line (counter-clockwise). */
  rect: Vec2[];
  /** The line itself (the gable end) and its outward normal. */
  a: Vec2;
  b: Vec2;
  out: Vec2;
  depth: number;
  /** The line closes an alcove in line with the walls: a plain eave, no gable. */
  alcove: boolean;
  pitch: number | undefined;
  /** Overhang at the gable end. */
  frontOverhang: number;
  /** Height of the wall the gable stands on (above its floor). */
  wallHeight: number;
}

/**
 * Bumps for the Gable/Roof Lines of a level: each line, parallel to and within
 * 10 feet outside a footprint edge facing it, sweeps back to that edge [M p.862].
 */
export function gableBumps(lines: GableLine[], footprints: Vec2[][], walls: Wall[], levelHeight: number, rs: RoofSettings, top: WallTop = plainTop): GableBump[] {
  const out: GableBump[] = [];
  for (const line of lines) {
    const L = dist(line.a, line.b);
    if (L < 12) continue;
    const u = scale(sub(line.b, line.a), 1 / L);
    const mid = scale(add(line.a, line.b), 0.5);
    let best: { off: number; n: Vec2; e: [Vec2, Vec2] } | null = null;
    let alcove = false;
    for (const poly0 of footprints) {
      const poly = polygonArea(poly0) < 0 ? [...poly0].reverse() : poly0;
      for (let i = 0; i < poly.length; i++) {
        const p = poly[i];
        const q = poly[(i + 1) % poly.length];
        const el = dist(p, q);
        if (el < 1) continue;
        const d = scale(sub(q, p), 1 / el);
        if (Math.abs(cross(d, u)) > 0.02) continue;
        const n = { x: d.y, y: -d.x }; // outward of a counter-clockwise footprint
        const off = dot(sub(mid, p), n);
        // Overlap along the edge.
        const t0 = Math.min(dot(sub(line.a, p), d), dot(sub(line.b, p), d));
        const t1 = Math.max(dot(sub(line.a, p), d), dot(sub(line.b, p), d));
        const overlap = Math.min(el, t1) - Math.max(0, t0);
        if (Math.abs(off) <= 0.5 && overlap > -1) {
          alcove = true;
          continue;
        }
        if (off <= 0.5 || off > 120 || overlap < 6) continue;
        if (!best || off < best.off) best = { off, n, e: [p, q] };
      }
    }
    if (!best) continue;
    const back = scale(best.n, -best.off);
    const rect = ccw([line.a, line.b, add(line.b, back), add(line.a, back)]);
    const w = wallAlong(walls, best.e[0], best.e[1]);
    out.push({
      line,
      rect,
      a: line.a,
      b: line.b,
      out: best.n,
      depth: best.off,
      alcove,
      pitch: typeof line.pitch === 'number' && line.pitch >= 0 ? line.pitch : undefined,
      // The gable end reaches at least the eave of the roof it stands out from.
      frontOverhang: line.overhang ?? Math.max(rs.gableOverhang, rs.eaveOverhang - best.off),
      wallHeight: w ? top(w, scale(add(best.e[0], best.e[1]), 0.5)) : levelHeight,
    });
  }
  return out;
}

/** Roof directives for a region edge made by a gable bump (its gable end or one of its sides), or null. */
function bumpEdge(bumps: GableBump[], a: Vec2, b: Vec2): { dir: WallRoofDirectives; height: number } | null {
  const m = scale(add(a, b), 0.5);
  const d = norm(sub(b, a));
  for (const g of bumps) {
    const gu = norm(sub(g.b, g.a));
    const along = (p: Vec2): number => dot(sub(p, g.a), gu);
    const L = dist(g.a, g.b);
    if (Math.abs(cross(d, gu)) < 0.03) {
      // On the line: the gable end (or the eave across an alcove).
      if (Math.abs(dot(sub(m, g.a), g.out)) > 0.5) continue;
      if (along(m) < -1 || along(m) > L + 1) continue;
      return { dir: g.alcove ? (g.pitch !== undefined ? { pitch: g.pitch } : {}) : { gable: true, overhang: g.frontOverhang }, height: g.wallHeight };
    }
    if (Math.abs(dot(d, gu)) < 0.03) {
      // A side of the bump: an eave of the gable's planes.
      const s = along(m);
      if (Math.abs(s) > 0.5 && Math.abs(s - L) > 0.5) continue;
      const o = dot(sub(m, g.a), g.out);
      if (o > 0.5 || o < -g.depth - 0.5) continue;
      return { dir: g.pitch !== undefined ? { pitch: g.pitch } : {}, height: g.wallHeight };
    }
  }
  return null;
}

/** Build the edge description for one region edge from the wall (or Gable/Roof Line) under it. */
function edgeFor(a: Vec2, b: Vec2, level: Level, walls: Wall[], upper: Vec2[][], rs: RoofSettings, bumps: GableBump[] = [], top: WallTop = plainTop): RoofEdge {
  const baseFor = (h: number): number => level.elevation + h + verticalThickness(rs.roofThickness, rs.roofPitch) + roofRaise(rs);
  if (onPolygonEdges(upper, a, b)) {
    return { a, b, kind: 'upper', pitch: rs.roofPitch, overhang: 0, base: baseFor(level.height), changes: [], wallIds: [] };
  }
  const bump = bumps.length ? bumpEdge(bumps, a, b) : null;
  const w = bump ? null : wallAlong(walls, a, b);
  const dir: WallRoofDirectives = bump?.dir ?? w?.roof ?? {};
  const height = bump?.height ?? (w ? top(w, scale(add(a, b), 0.5)) : level.height);
  const base = baseFor(height);
  const startAt = level.elevation + (typeof dir.upperStart === 'number' ? dir.upperStart : defaultUpperStart(height));
  const wallIds = w ? [w.id] : [];
  const upperPitch = typeof dir.upperPitch === 'number' && dir.upperPitch > 0 ? clampPitch(dir.upperPitch) : 0;
  if (dir.gable) {
    return {
      a,
      b,
      kind: 'gable',
      pitch: rs.roofPitch,
      overhang: dir.overhang ?? rs.gableOverhang,
      base,
      changes: upperPitch ? [{ t: startAt, pitch: upperPitch }] : [],
      wallIds,
      top: height,
    };
  }
  if (dir.shedHigh) return { a, b, kind: 'shed', pitch: rs.roofPitch, overhang: dir.overhang ?? rs.eaveOverhang, base, changes: [], wallIds, top: height };
  const pitch = typeof dir.pitch === 'number' && dir.pitch >= 0 ? dir.pitch : rs.roofPitch;
  const changes = dir.dutch ? [{ t: startAt, pitch: 0 }] : upperPitch ? [{ t: startAt, pitch: upperPitch }] : [];
  if (rs.sameHeight) {
    // Chief's "Same Roof Height at Exterior Walls": a steeper or shallower
    // plane gets a shorter or longer overhang so all eaves line up.
    const sameEave = pitch > 0.01 && rs.roofPitch > 0.01 ? Math.min(2, Math.max(0.25, rs.roofPitch / pitch)) : 1;
    const overhang = dir.overhang ?? rs.eaveOverhang * sameEave;
    return { a, b, kind: 'eave', pitch, overhang, base, changes, wallIds, top: height };
  }
  // "Same Height Eaves": the overhang stays, the plane moves up or down so its
  // eave is at the height of a default plane's eave.
  const overhang = dir.overhang ?? rs.eaveOverhang;
  const eave = base - (rs.roofPitch / 12) * rs.eaveOverhang;
  const moved = eave + (pitch / 12) * overhang;
  return { a, b, kind: 'eave', pitch, overhang, base: Math.round(moved * 1e4) / 1e4, changes, wallIds, top: height };
}

const moving = (e: RoofEdge): boolean => e.kind === 'eave';
const len = (e: RoofEdge): number => dist(e.a, e.b);
const dirOf = (e: RoofEdge): Vec2 => norm(sub(e.b, e.a));

/**
 * Merge collinear neighbours (the longer piece's rules win), drop tiny edges,
 * bridge small alcoves: notches narrower than their overhangs, and (Chief's
 * Minimum Alcove Size) notches both narrower and shallower than `minAlcove`.
 */
export function tidyEdges(input: RoofEdge[], minAlcove = 0): RoofEdge[] {
  let edges = input.filter((e) => len(e) > 1e-6).map((e) => ({ ...e, wallIds: [...e.wallIds] }));
  let changed = true;
  let guard = 0;
  while (changed && edges.length > 3 && guard++ < 500) {
    changed = false;
    for (let i = 0; i < edges.length; i++) {
      const e = edges[i];
      const f = edges[(i + 1) % edges.length];
      const c = cross(dirOf(e), dirOf(f));
      if (Math.abs(c) < 2e-3 && dot(dirOf(e), dirOf(f)) > 0) {
        const keep = len(e) >= len(f) ? e : f;
        const merged: RoofEdge = { ...keep, a: e.a, b: f.b, wallIds: [...new Set([...e.wallIds, ...f.wallIds])] };
        edges = edges.filter((x) => x !== e && x !== f);
        edges.splice(Math.min(i, edges.length), 0, merged);
        changed = true;
        break;
      }
    }
    if (changed) continue;
    for (let i = 0; i < edges.length; i++) {
      const e = edges[i];
      if (len(e) >= 0.5) continue;
      const prev = edges[(i - 1 + edges.length) % edges.length];
      const next = edges[(i + 1) % edges.length];
      const x = lineIntersect(prev.a, dirOf(prev), next.a, dirOf(next)) ?? scale(add(e.a, e.b), 0.5);
      prev.b = x;
      next.a = x;
      edges = edges.filter((y) => y !== e);
      changed = true;
      break;
    }
    if (changed || edges.length < 6) continue;
    // A small alcove (notch) whose overhangs would collide: roof straight across it.
    const n = edges.length;
    for (let i = 0; i < n; i++) {
      const cur = edges[i];
      const prev = edges[(i - 1 + n) % n];
      const next = edges[(i + 1) % n];
      const pp = edges[(i - 2 + n) % n];
      const nn = edges[(i + 2) % n];
      const dp = dirOf(prev);
      const dc = dirOf(cur);
      const dn = dirOf(next);
      if (!(cross(dp, dc) < -0.5 && cross(dc, dn) < -0.5 && dot(dp, dn) < -0.99)) continue;
      if (Math.abs(len(prev) - len(next)) > 1) continue;
      const small = len(cur) < minAlcove && Math.max(len(prev), len(next)) < minAlcove;
      if (!small && len(cur) >= prev.overhang + next.overhang + 1) continue;
      const dpp = dirOf(pp);
      if (Math.abs(cross(dpp, dirOf(nn))) > 2e-3 || dot(dpp, dirOf(nn)) < 0) continue;
      if (Math.abs(cross(dpp, sub(nn.a, pp.a))) > 0.5) continue;
      if (pp.kind === 'upper' || nn.kind === 'upper') continue;
      const merged: RoofEdge = { ...(len(pp) >= len(nn) ? pp : nn), a: pp.a, b: nn.b, wallIds: [...new Set([...pp.wallIds, ...nn.wallIds])] };
      const drop = new Set([pp, prev, cur, next, nn]);
      const at = edges.indexOf(pp);
      const rest = edges.filter((x) => !drop.has(x));
      rest.splice(Math.min(at, rest.length), 0, merged);
      edges = rest;
      changed = true;
      break;
    }
  }
  return edges;
}

interface PlaneDraft {
  plane: RoofPlane;
  key: string;
}

/** Extend a skeleton face over the overhangs: its eave line and the rakes along gable lines move outward. */
function extendFace(loop: Vec2[], face: SkFace, edge: RoofEdge, statics: RoofEdge[], t0: number): Vec2[] {
  const pts = cleanPolygon(loop, 1e-4);
  const n = pts.length;
  if (n < 3) return pts;
  type Line = { n: Vec2; c: number };
  const onLine = (p: Vec2, q: Vec2, L: Line): boolean => Math.abs(dot(p, L.n) - L.c) < 0.01 && Math.abs(dot(q, L.n) - L.c) < 0.01;
  const ownLine: Line = { n: face.n, c: face.c + face.s * t0 };
  const replacement = (i: number): Line | null => {
    const p = pts[i];
    const q = pts[(i + 1) % n];
    if (face.stage === 0 && onLine(p, q, ownLine)) return { n: face.n, c: dot(edge.a, face.n) - edge.overhang };
    for (const g of statics) {
      if (g.overhang <= 0) continue;
      const gn = perp(dirOf(g));
      const L: Line = { n: gn, c: dot(g.a, gn) };
      if (!onLine(p, q, L)) continue;
      const m = scale(add(p, q), 0.5);
      const s = dot(sub(m, g.a), dirOf(g));
      if (s < -1 || s > len(g) + 1) continue;
      return { n: gn, c: L.c - g.overhang };
    }
    return null;
  };
  const reps = pts.map((_, i) => replacement(i));
  if (!reps.some((r) => r)) return pts;
  const lineOf = (i: number): { p: Vec2; d: Vec2 } => {
    const r = reps[i];
    const p = pts[i];
    const q = pts[(i + 1) % n];
    const d = norm(sub(q, p));
    if (!r) return { p, d };
    return { p: add(p, scale(r.n, r.c - dot(p, r.n))), d };
  };
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const iPrev = (i - 1 + n) % n;
    if (!reps[iPrev] && !reps[i]) {
      out.push(pts[i]);
      continue;
    }
    const L0 = lineOf(iPrev);
    const L1 = lineOf(i);
    out.push(lineIntersect(L0.p, L0.d, L1.p, L1.d) ?? L1.p);
  }
  return cleanPolygon(out, 1e-4);
}

function planeFor(face: SkFace, edge: RoofEdge, outline: Vec2[], level: Level, rs: RoofSettings): RoofPlane {
  const pitch = 12 / face.s;
  const up = face.n;
  let baseA = edge.a;
  let baseB = edge.b;
  let baseHeight = edge.base;
  if (face.stage > 0) {
    const off = face.c + face.s * face.tStart;
    baseA = add(edge.a, scale(up, off - dot(edge.a, up)));
    baseB = add(edge.b, scale(up, off - dot(edge.b, up)));
    baseHeight = face.tStart;
  }
  return {
    id: '',
    levelId: level.id,
    outline: ccw(outline).map((p) => ({ x: round(p.x), y: round(p.y) })),
    baseA: { x: round(baseA.x), y: round(baseA.y) },
    baseB: { x: round(baseB.x), y: round(baseB.y) },
    up: { x: up.x, y: up.y },
    baseHeight: round(baseHeight),
    pitch: Math.round(pitch * 1e6) / 1e6,
    thickness: round(verticalThickness(rs.roofThickness, pitch)),
    rafterDepth: rs.rafterDepth,
    framing: rs.roofFraming,
    auto: true,
    material: roofingFor(rs, pitch),
  };
}

const round = (x: number): number => Math.round(x * 1e4) / 1e4;

// ---------------------------------------------------------------------------
// Extend Slope Downward [M p.408]: a bump-out whose front wall has the
// directive is roofed by the main plane behind it, continued down.

interface Extension {
  /** The main wall line across the bump-out (on the main wall's face) and its direction. */
  a: Vec2;
  b: Vec2;
  d: Vec2;
  /** Inward normal of the main wall (the main plane's uphill direction). */
  inward: Vec2;
  depth: number;
  frontOverhang: number;
  sideOverhang: number;
  wallIds: string[];
  /** A Bay/Box/Bow bump-out: its outline from the main wall line out and back, and each edge's overhang. */
  chain?: { pts: Vec2[]; overhangs: number[] };
  /** Use Existing Roof: the main plane is not stretched, it only cuts the bump-out's walls. */
  keepEave?: boolean;
}

/** Edges i0..i1 (inclusive, wrapping) of a loop. */
function edgeRun(edges: RoofEdge[], i0: number, count: number): RoofEdge[] {
  return Array.from({ length: count }, (_, k) => edges[(i0 + k) % edges.length]);
}

/**
 * Bay, box and bow bump-outs whose walls have a Bay/Box/Bow roof option
 * [M p.429]: a run of edges standing out from a straight main wall (the
 * edges before and after it are collinear). Use Existing Roof and Extend
 * Existing Roof Over roof the main wall line straight across (recording an
 * Extension); Rectangular Roof Over replaces the run by its bounding
 * rectangle so the skeleton hips it.
 */
function collapseBays(loop: RoofEdge[], walls: Wall[], out: Extension[]): RoofEdge[] {
  const modeOf = (e: RoofEdge): BayRoof | undefined => e.wallIds.map((id) => walls.find((w) => w.id === id)?.roof?.bayRoof).find((m) => !!m);
  let edges = loop;
  for (let guard = 0; guard < 24; guard++) {
    const n = edges.length;
    if (n < 5) break;
    let hit: { i0: number; count: number; mode: BayRoof } | null = null;
    for (let i = 0; i < n && !hit; i++) {
      const mode = modeOf(edges[i]);
      if (!mode || modeOf(edges[(i - 1 + n) % n])) continue;
      // The run: consecutive edges with a bay option, starting at i.
      let count = 1;
      while (count < n - 2 && modeOf(edges[(i + count) % n])) count++;
      const pp = edges[(i - 1 + n) % n];
      const nn = edges[(i + count) % n];
      if (pp.kind === 'upper' || nn.kind === 'upper' || pp === nn) continue;
      const d = dirOf(pp);
      if (dot(d, dirOf(nn)) < 0.999 || Math.abs(cross(d, sub(nn.a, pp.a))) > 0.5 || dot(sub(nn.a, pp.b), d) < 1) continue;
      const run = edgeRun(edges, i, count);
      // It must stand outside the main wall line (inward is perp(d)).
      const outside = run.slice(0, -1).every((e) => dot(sub(e.b, pp.b), perp(d)) < -0.5);
      if (!outside) continue;
      hit = { i0: i, count, mode };
    }
    if (!hit) break;
    const { i0, count, mode } = hit;
    const pp = edges[(i0 - 1 + n) % n];
    const nn = edges[(i0 + count) % n];
    const run = edgeRun(edges, i0, count);
    const d = dirOf(pp);
    const outward = scale(perp(d), -1);
    const wallIds = [...new Set(run.flatMap((e) => e.wallIds))];
    let replacement: RoofEdge[];
    if (mode === 'rect') {
      const depth = Math.max(...run.map((e) => dot(sub(e.b, pp.b), outward)), ...run.map((e) => dot(sub(e.a, pp.b), outward)));
      const front = run.reduce((best, e) => (len(e) > len(best) ? e : best), run[0]);
      const p0 = pp.b;
      const p3 = nn.a;
      const p1 = add(p0, scale(outward, depth));
      const p2 = add(p3, scale(outward, depth));
      replacement = [
        { ...front, a: p0, b: p1, wallIds: [...wallIds], changes: [...front.changes] },
        { ...front, a: p1, b: p2, wallIds: [...wallIds], changes: [...front.changes] },
        { ...front, a: p2, b: p3, wallIds: [...wallIds], changes: [...front.changes] },
      ];
    } else {
      out.push({
        a: pp.b,
        b: nn.a,
        d,
        inward: perp(d),
        depth: Math.max(...run.map((e) => dot(sub(e.b, pp.b), outward))),
        frontOverhang: 0,
        sideOverhang: 0,
        wallIds,
        chain: { pts: [run[0].a, ...run.map((e) => e.b)], overhangs: run.map((e) => e.overhang) },
        keepEave: mode === 'existing',
      });
      replacement = [{ ...pp, a: pp.b, b: nn.a, wallIds: [], changes: [...pp.changes] }];
    }
    const drop = new Set(run);
    const rest: RoofEdge[] = [];
    for (const e of edges) {
      if (e === run[0]) rest.push(...replacement);
      if (!drop.has(e)) rest.push(e);
    }
    edges = rest;
  }
  return edges;
}

/** The main plane's outline with a bay/box/bow footprint (plus its overhangs) added to its eave, or null. */
function bulgeChain(p: RoofPlane, x: Extension): Vec2[] | null {
  const chain = x.chain;
  if (!chain || chain.pts.length < 3) return null;
  const out = ccw(p.outline);
  const run = (q: Vec2): number => dot(sub(q, p.baseA), p.up);
  const r0 = Math.min(...out.map(run));
  const along = (q: Vec2): number => dot(sub(q, x.a), x.d);
  // Offset lines of the bump-out's edges, and the main eave line.
  const lines = chain.pts.slice(1).map((q, j) => {
    const a = chain.pts[j];
    const dj = norm(sub(q, a));
    const o = scale(perp(dj), -1);
    return { p: add(a, scale(o, chain.overhangs[j] ?? 0)), d: dj };
  });
  const eaveAt = add(x.a, scale(p.up, r0 - run(x.a)));
  const pts: Vec2[] = [];
  const first = lineIntersect(eaveAt, x.d, lines[0].p, lines[0].d);
  if (!first) return null;
  pts.push(first);
  for (let j = 1; j < lines.length; j++) {
    const q = lineIntersect(lines[j - 1].p, lines[j - 1].d, lines[j].p, lines[j].d);
    if (!q) return null;
    pts.push(q);
  }
  const last = lineIntersect(lines[lines.length - 1].p, lines[lines.length - 1].d, eaveAt, x.d);
  if (!last) return null;
  pts.push(last);
  const ins = pts.map((q) => ({ x: round(q.x), y: round(q.y) }));
  const s0 = Math.min(along(first), along(last));
  const s1 = Math.max(along(first), along(last));
  for (let i = 0; i < out.length; i++) {
    const q0 = out[i];
    const q1 = out[(i + 1) % out.length];
    if (Math.abs(run(q0) - r0) > 0.05 || Math.abs(run(q1) - r0) > 0.05) continue;
    const a0 = along(q0);
    const a1 = along(q1);
    if (Math.min(a0, a1) > s0 + 0.01 || Math.max(a0, a1) < s1 - 0.01) continue;
    return cleanPolygon([...out.slice(0, i + 1), ...(a1 > a0 ? ins : [...ins].reverse()), ...out.slice(i + 1)], 1e-3);
  }
  return null;
}

/** Replace bump-outs whose front wall extends the slope down by the straight main wall line (outer loop, counter-clockwise). */
function collapseBumpOuts(loop: RoofEdge[], walls: Wall[], out: Extension[]): RoofEdge[] {
  const byId = new Map(walls.map((w) => [w.id, w]));
  let edges = loop;
  for (let guard = 0; guard < 24; guard++) {
    const n = edges.length;
    if (n < 6) break;
    let found = -1;
    for (let i = 0; i < n; i++) {
      const e = edges[i];
      if (e.kind !== 'eave' || !e.wallIds.some((id) => byId.get(id)?.roof?.extendDown)) continue;
      const prev = edges[(i - 1 + n) % n];
      const next = edges[(i + 1) % n];
      const pp = edges[(i - 2 + n) % n];
      const nn = edges[(i + 2) % n];
      const [dpp, dp, de, dn, dnn] = [pp, prev, e, next, nn].map(dirOf);
      if (!(cross(dpp, dp) < -0.99 && cross(dp, de) > 0.99 && cross(de, dn) > 0.99 && cross(dn, dnn) < -0.99)) continue;
      if (dot(dpp, de) < 0.99 || dot(dnn, de) < 0.99 || Math.abs(len(prev) - len(next)) > 1) continue;
      if (Math.abs(cross(dpp, sub(nn.a, pp.a))) > 0.5 || pp.kind === 'upper' || nn.kind === 'upper') continue;
      found = i;
      break;
    }
    if (found < 0) break;
    const i = found;
    const e = edges[i];
    const prev = edges[(i - 1 + n) % n];
    const next = edges[(i + 1) % n];
    const pp = edges[(i - 2 + n) % n];
    const d = dirOf(e);
    out.push({
      a: prev.a,
      b: next.b,
      d,
      inward: perp(d),
      depth: len(prev),
      frontOverhang: e.overhang,
      sideOverhang: Math.max(prev.overhang, next.overhang),
      wallIds: [...e.wallIds, ...prev.wallIds, ...next.wallIds],
    });
    const virtual: RoofEdge = { ...pp, a: prev.a, b: next.b, wallIds: [], changes: [...pp.changes] };
    const drop = new Set([prev, e, next]);
    const at = edges.indexOf(prev);
    const rest = edges.filter((x) => !drop.has(x));
    rest.splice(Math.min(at, rest.length), 0, virtual);
    edges = rest;
  }
  return edges;
}

/** The main plane's outline with the bump-out (plus its overhangs) added to its eave, or null when its eave doesn't span it. */
function bulgeOutline(p: RoofPlane, x: Extension): Vec2[] | null {
  const out = ccw(p.outline);
  const run = (q: Vec2): number => dot(sub(q, p.baseA), p.up);
  const r0 = Math.min(...out.map(run));
  const along = (q: Vec2): number => dot(sub(q, x.a), x.d);
  const L = dist(x.a, x.b);
  const s0 = -x.sideOverhang;
  const s1 = L + x.sideOverhang;
  const rOut = run(x.a) - x.depth - x.frontOverhang;
  const at = (sv: number, rv: number): Vec2 => {
    const q = add(add(x.a, scale(x.d, sv)), scale(p.up, rv - run(x.a)));
    return { x: round(q.x), y: round(q.y) };
  };
  for (let i = 0; i < out.length; i++) {
    const q0 = out[i];
    const q1 = out[(i + 1) % out.length];
    if (Math.abs(run(q0) - r0) > 0.05 || Math.abs(run(q1) - r0) > 0.05) continue;
    const a0 = along(q0);
    const a1 = along(q1);
    if (Math.min(a0, a1) > s0 + 0.01 || Math.max(a0, a1) < s1 - 0.01) return null;
    const ins = a1 > a0 ? [at(s0, r0), at(s0, rOut), at(s1, rOut), at(s1, r0)] : [at(s1, r0), at(s1, rOut), at(s0, rOut), at(s0, r0)];
    return cleanPolygon([...out.slice(0, i + 1), ...ins, ...out.slice(i + 1)], 1e-3);
  }
  return null;
}

// ---------------------------------------------------------------------------
// Auto Roof Returns [M p.429, p.875] at the eave corners of gable walls.

function returnDrafts(loop: RoofEdge[], walls: Wall[], level: Level, rs: RoofSettings): PlaneDraft[] {
  const byId = new Map(walls.map((w) => [w.id, w]));
  const out: PlaneDraft[] = [];
  const n = loop.length;
  loop.forEach((g, i) => {
    if (g.kind !== 'gable') return;
    const wall = g.wallIds.map((id) => byId.get(id)).find((w) => w?.roof?.roofReturn);
    const ret = wall?.roof?.roofReturn;
    if (!wall || !ret) return;
    const prev = loop[(i - 1 + n) % n];
    const next = loop[(i + 1) % n];
    const dg = dirOf(g);
    const o = { x: dg.y, y: -dg.x }; // outward
    const Lg = len(g);
    const D = Math.max(1, g.overhang + Math.max(0, ret.extend));
    const make = (key: string, corner: Vec2, dir: Vec2, nb: RoofEdge, s1: number, hipEnd: boolean): void => {
      if (nb.kind !== 'eave' || nb.pitch < 0.5) return;
      const k = nb.pitch / 12;
      const eaveTop = nb.base - k * nb.overhang;
      const s0 = -nb.overhang;
      const P = (sv: number, ov: number): Vec2 => {
        const q = add(add(corner, scale(dir, sv)), scale(o, ov));
        return { x: round(q.x), y: round(q.y) };
      };
      const pitch = ret.sloping ? nb.pitch : 0;
      const T = pitch ? verticalThickness(rs.roofThickness, pitch) : rs.fasciaHeight + 1.5;
      // The return's Include options (gutters only when asked for).
      const options: RoofPlaneOptions = { gutters: !!ret.gutters };
      if (ret.shadowBoards !== undefined) options.shadowBoards = ret.shadowBoards;
      if (ret.ridgeCaps !== undefined) options.ridgeCaps = ret.ridgeCaps;
      const common = { levelId: level.id, rafterDepth: rs.rafterDepth, framing: rs.roofFraming, auto: true, material: roofingFor(rs, pitch), returnOf: wall.id } as const;
      const hip = hipEnd && ret.sloping && s1 - D > s0;
      out.push({
        key: `${wall.id}_ret${key}`,
        plane: {
          id: '',
          ...common,
          options: { ...options },
          outline: ccw(hip ? [P(s0, 0), P(s0, D), P(s1, D), P(s1 - D, 0)] : [P(s0, 0), P(s0, D), P(s1, D), P(s1, 0)]),
          baseA: P(s0, D),
          baseB: P(s1, D),
          up: scale(o, -1),
          baseHeight: round(eaveTop),
          pitch,
          thickness: round(T),
        },
      });
      if (hip) {
        out.push({
          key: `${wall.id}_ret${key}_h`,
          plane: {
            id: '',
            ...common,
            options: { ...options },
            outline: ccw([P(s1, D), P(s1, 0), P(s1 - D, 0)]),
            baseA: P(s1, D),
            baseB: P(s1, 0),
            up: scale(dir, -1),
            baseHeight: round(eaveTop),
            pitch,
            thickness: round(T),
          },
        });
      }
    };
    if (ret.style === 'full') {
      if (prev.kind === 'eave' && next.kind === 'eave') make('', g.a, dg, prev, Lg + next.overhang, false);
      return;
    }
    const L = Math.min(Math.max(6, ret.length), Lg / 2);
    make('a', g.a, dg, prev, L, ret.style === 'hip');
    make('b', g.b, scale(dg, -1), next, L, ret.style === 'hip');
  });
  return out;
}

/** Roof planes for one region of a level. */
export function roofRegion(region: Region, level: Level, walls: Wall[], upper: Vec2[][], rs: RoofSettings, bumps: GableBump[] = [], top: WallTop = plainTop): { drafts: PlaneDraft[]; ok: boolean } {
  const loops = [region.outer, ...region.holes];
  const extensions: Extension[] = [];
  const edgeLoops = loops.map((loop, li) => {
    let edges = tidyEdges(loop.map((a, i) => edgeFor(a, loop[(i + 1) % loop.length], level, walls, upper, rs, bumps, top)), rs.minAlcove);
    if (li > 0) return edges;
    if (walls.some((w) => w.roof?.bayRoof)) {
      const before = edges.length;
      const collapsed = collapseBays(edges, walls, extensions);
      if (collapsed.length !== before || collapsed.some((e, i) => e !== edges[i])) edges = tidyEdges(collapsed, rs.minAlcove);
    }
    if (!walls.some((w) => w.roof?.extendDown)) return edges;
    const before = extensions.length;
    const collapsed = collapseBumpOuts(edges, walls, extensions);
    return extensions.length > before ? tidyEdges(collapsed, rs.minAlcove) : edges;
  });
  const all = edgeLoops.flat();
  const movingEdges = all.filter(moving);
  if (!movingEdges.length) return { drafts: [], ok: true };
  const keyFor = (e: RoofEdge): string => (e.wallIds.length ? [...e.wallIds].sort()[0] : `${level.id}_${Math.round((e.a.x + e.b.x) / 2)}_${Math.round((e.a.y + e.b.y) / 2)}`);

  // Flat roof: one plane over the whole region.
  if (movingEdges.every((e) => e.pitch < 0.01 && !e.changes.length)) {
    const off = (loop: RoofEdge[]): Vec2[] => offsetEdges(loop.map((e) => e.a), loop.map((e) => (e.kind === 'upper' ? 0 : e.overhang)));
    const outer = off(edgeLoops[0]);
    const e0 = edgeLoops[0][0];
    const plane: RoofPlane = {
      id: '',
      levelId: level.id,
      outline: ccw(outer),
      baseA: e0.a,
      baseB: e0.b,
      up: perp(dirOf(e0)),
      baseHeight: round(e0.base - verticalThickness(rs.roofThickness, rs.roofPitch) + rs.roofThickness),
      pitch: 0,
      thickness: rs.roofThickness,
      rafterDepth: rs.rafterDepth,
      framing: rs.roofFraming,
      auto: true,
      material: rs.lowSlopeMaterial,
    };
    const cut = edgeLoops.slice(1).map(off).filter((h) => Math.abs(polygonArea(h)) > 1);
    if (cut.length) plane.cutouts = cut;
    return { drafts: [{ plane, key: keyFor(e0) }], ok: true };
  }

  const edges: SkEdge[] = [];
  const t0 = Math.min(...movingEdges.map((e) => e.base));
  const skLoops = edgeLoops.map((loop) => {
    const recs = loop.map((e) => {
      const n = perp(dirOf(e));
      const s = moving(e) ? 12 / clampPitch(e.pitch) : 0;
      edges.push({
        n,
        c: dot(e.a, n) - s * e.base,
        s,
        changes: e.kind === 'eave' || e.kind === 'gable' ? e.changes.map((ch) => ({ t: ch.t, s: ch.pitch > 0 ? 12 / clampPitch(ch.pitch) : 0 })) : [],
      });
      return edges.length - 1;
    });
    // Where each edge's line is at the lowest base height: a plane that starts
    // higher (Same Height Eaves, taller walls) reaches lower outside its wall.
    return loop.map((e, i) => {
      const prev = edges[recs[(i - 1 + loop.length) % loop.length]];
      const cur = edges[recs[i]];
      const offset = (E: SkEdge): Vec2 => scale(E.n, E.c + E.s * t0);
      const along = (E: SkEdge): Vec2 => ({ x: E.n.y, y: -E.n.x });
      const x = Math.abs(cross(along(prev), along(cur))) > 1e-6 ? lineIntersect(offset(prev), along(prev), offset(cur), along(cur)) : null;
      return { edge: recs[i], p: x && dist(x, e.a) < 1e4 ? x : e.a };
    });
  });
  const result = straightSkeleton(edges, skLoops, t0);
  const covered = result.faces.reduce((s, f) => s + f.loops.reduce((a, l) => a + Math.abs(polygonArea(l)), 0), 0);
  const startArea = skLoops.reduce((sum, loop, i) => sum + (i === 0 ? 1 : -1) * Math.abs(polygonArea(loop.map((v) => v.p))), 0);
  // (Bump-outs under an extended slope are already left out of the loops.)
  const want = startArea;
  let ok = result.ok && Math.abs(covered - want) <= Math.max(1, want * 0.005);
  const statics = all.filter((e) => e.kind === 'gable' || e.kind === 'shed');
  const drafts: PlaneDraft[] = [];
  for (const face of result.faces) {
    const edge = all[face.edge];
    face.loops.forEach((loop, k) => {
      if (Math.abs(polygonArea(loop)) < 4) return;
      const outline = extendFace(loop, face, edge, statics, t0);
      if (outline.length < 3 || Math.abs(polygonArea(outline)) < 4) return;
      const key = `${keyFor(edge)}${face.stage ? `_u${face.stage}` : ''}${k ? `_${k + 1}` : ''}`;
      drafts.push({ plane: planeFor(face, edge, outline, level, rs), key });
    });
  }
  const merged = mergeCoplanar(drafts);
  // Extend Slope Downward: stretch the main plane over each bump-out.
  for (const x of extensions) {
    const probe = add(scale(add(x.a, x.b), 0.5), scale(x.inward, 1));
    const target = merged.find((dr) => dot(dr.plane.up, x.inward) > 0.999 && insideOrOn(probe, dr.plane.outline, 0.01));
    if (target && x.keepEave) {
      // Use Existing Roof: the eave runs straight past; walls under the overhang stop at the roof.
      target.plane.clipWalls = [...new Set([...(target.plane.clipWalls ?? []), ...x.wallIds])];
      continue;
    }
    const outline = target ? (x.chain ? bulgeChain(target.plane, x) : bulgeOutline(target.plane, x)) : null;
    if (!target || !outline) {
      ok = false;
      continue;
    }
    target.plane.outline = outline;
    target.plane.clipWalls = [...new Set([...(target.plane.clipWalls ?? []), ...x.wallIds])];
  }
  merged.push(...returnDrafts(edgeLoops[0], walls, level, rs));
  return { drafts: merged, ok };
}

/** Two planes are the same surface (same pitch, direction and height). */
export function coplanar(a: RoofPlane, b: RoofPlane): boolean {
  if (Math.abs(a.pitch - b.pitch) > 1e-6) return false;
  if (a.pitch < 1e-6) return Math.abs(a.baseHeight - b.baseHeight) < 1e-3;
  if (dot(a.up, b.up) < 1 - 1e-9) return false;
  return Math.abs(roofHeightAt(a, b.baseA) - b.baseHeight) < 1e-3;
}

const ekey = (p: Vec2): string => `${Math.round(p.x * 100)},${Math.round(p.y * 100)}`;

function shareEdge(a: Vec2[], b: Vec2[]): boolean {
  const set = new Set<string>();
  for (let i = 0; i < a.length; i++) set.add(`${ekey(a[i])}>${ekey(a[(i + 1) % a.length])}`);
  for (let i = 0; i < b.length; i++) if (set.has(`${ekey(b[(i + 1) % b.length])}>${ekey(b[i])}`)) return true;
  return false;
}

/** Union planes that are the same surface and share an edge (e.g. the two halves of a wall split by a wing). */
function mergeCoplanar(drafts: PlaneDraft[]): PlaneDraft[] {
  const parent = drafts.map((_, i) => i);
  const find = (i: number): number => (parent[i] === i ? i : (parent[i] = find(parent[i])));
  for (let i = 0; i < drafts.length; i++) {
    for (let j = i + 1; j < drafts.length; j++) {
      if (find(i) === find(j)) continue;
      if (coplanar(drafts[i].plane, drafts[j].plane) && shareEdge(drafts[i].plane.outline, drafts[j].plane.outline)) parent[find(j)] = find(i);
    }
  }
  const groups = new Map<number, PlaneDraft[]>();
  drafts.forEach((dr, i) => groups.set(find(i), [...(groups.get(find(i)) ?? []), dr]));
  const out: PlaneDraft[] = [];
  for (const g of groups.values()) {
    if (g.length === 1) {
      out.push(g[0]);
      continue;
    }
    const loops = unionByEdges(g.map((x) => x.plane.outline));
    if (loops.length !== 1 || polygonArea(loops[0]) <= 0) {
      out.push(...g);
      continue;
    }
    const first = [...g].sort((x, y) => x.key.localeCompare(y.key))[0];
    out.push({ key: first.key, plane: { ...first.plane, outline: loops[0] } });
  }
  return out;
}

/**
 * An exterior room (a deck) as a hole in the roofed footprint: its inside
 * faces, but out to the outer face of railings and other walls that are
 * never exterior (they are part of the footprint), so no sliver of roof is
 * left over the deck's railings.
 */
function exteriorHole(st: PlanStore, r: { center: Vec2[]; inner: Vec2[]; wallIds: string[] }): Vec2[] {
  const poly = r.center;
  const n = poly.length;
  if (n < 3 || r.wallIds.length !== n) return r.inner;
  const offs = r.wallIds.map((id) => {
    const w = st.wall(id);
    if (!w) return 0;
    return nonExteriorWallKinds.has(w.kind ?? 'wall') ? -w.thickness / 2 : w.thickness / 2;
  });
  const lines = poly.map((p, i) => {
    const d = norm(sub(poly[(i + 1) % n], p));
    return { p: add(p, scale(perp(d), offs[i])), d };
  });
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    const j = (i - 1 + n) % n;
    const hit = Math.abs(cross(lines[j].d, lines[i].d)) > 1e-6 ? lineIntersect(lines[j].p, lines[j].d, lines[i].p, lines[i].d) : null;
    if (hit && dist(hit, poly[i]) < 4 * Math.max(Math.abs(offs[i]), Math.abs(offs[j]), 1) + 12) {
      out.push(hit);
      continue;
    }
    // Collinear neighbours with different offsets (a house wall continuing as a railing): a small jog.
    const a = add(poly[i], scale(perp(lines[j].d), offs[j]));
    const b = add(poly[i], scale(perp(lines[i].d), offs[i]));
    if (dist(a, b) > 0.01) out.push(a);
    out.push(b);
  }
  return out;
}

/** What the automatic roof of one level is built from. */
interface LevelRoof {
  level: Level;
  /** The level's walls that can carry a roof. */
  walls: Wall[];
  /** Footprints of the level above: roof edges along them do not move. */
  upper: Vec2[][];
  bumps: GableBump[];
  regions: Region[];
}

/** The levels the automatic roof covers, with their footprint regions, walls and Gable/Roof Line bumps. */
function levelRoofs(d: PlanData, st: PlanStore, rs: RoofSettings, top: WallTop): LevelRoof[] {
  // Ignore Top Floor: the roof bears on the walls of the floor below the top living floor.
  let levels = d.levels;
  if (rs.ignoreTopFloor) {
    const living = levels.filter((l) => l.kind !== 'basement' && st.footprints(l.id).length);
    const topFloor = living.length > 1 ? living[living.length - 1] : null;
    if (topFloor) levels = levels.slice(0, levels.indexOf(topFloor));
  }
  const out: LevelRoof[] = [];
  for (let li = 0; li < levels.length; li++) {
    const level = levels[li];
    if (level.kind === 'basement') continue;
    const F = st.footprints(level.id);
    if (!F.length) continue;
    const above = levels[li + 1];
    const Fa = above ? st.footprints(above.id) : [];
    let ext: Vec2[][] = [];
    try {
      ext = st
        .rooms(level.id)
        // Room Specification > Roof Over This Room (tag.roofOver; absent = every room but exterior ones).
        .filter((r) => (r.tag?.roofOver ?? roomKind(r) !== 'exterior') === false)
        // Exterior rooms (decks, porches) are cut out to their railings' outer faces, so no roof slivers over them.
        .map((r) => (roomKind(r) === 'exterior' ? exteriorHole(st, r) : r.inner));
    } catch {
      ext = [];
    }
    const walls = st.wallsOn(level.id).filter((w) => !nonExteriorWallKinds.has(w.kind ?? 'wall'));
    // Gable/Roof Lines add their cross gables to the footprint.
    const bumps = gableBumps((d.gableLines ?? []).filter((g) => g.levelId === level.id), F, walls, level.height, rs, top);
    const Fb = bumps.length ? unionPolygons([...F, ...bumps.map((b) => b.rect)]) : F;
    out.push({ level, walls, upper: Fa, bumps, regions: regionsOf(Fb.length ? Fb : F, [...Fa, ...ext]) });
  }
  return out;
}

/**
 * The wall top (above its floor) the automatic roof bears on over each wall,
 * by wall id. Collinear roof edges merge pair by pair in loop order and the
 * longer one's bearing wins (tidyEdges), so over a raked wall it is the top
 * where one stretch under the merged edge starts, the same whether the wall
 * is kept whole at its T's or split there. A wall under several roof edges
 * takes the one over most of it.
 */
export function roofBearings(d: PlanData, store?: PlanStore): Map<string, number> {
  const st = store ?? storeFor(d);
  const rs = roofSettings(d.settings);
  const top = wallTops(st);
  const out = new Map<string, number>();
  const most = new Map<string, number>();
  for (const { level, walls, upper, bumps, regions } of levelRoofs(d, st, rs, top)) {
    const byId = new Map(walls.map((w) => [w.id, w]));
    for (const loop of regions.flatMap((r) => [r.outer, ...r.holes])) {
      for (const e of tidyEdges(loop.map((a, i) => edgeFor(a, loop[(i + 1) % loop.length], level, walls, upper, rs, bumps, top)), rs.minAlcove)) {
        if (e.top === undefined) continue;
        const u = dirOf(e);
        for (const id of e.wallIds) {
          const w = byId.get(id);
          if (!w) continue;
          // How much of the wall the edge runs along.
          const [p, q] = [dot(sub(w.a, e.a), u), dot(sub(w.b, e.a), u)];
          const over = Math.min(len(e), Math.max(p, q)) - Math.max(0, Math.min(p, q));
          if (over <= (most.get(id) ?? -Infinity)) continue;
          most.set(id, over);
          out.set(id, e.top);
        }
      }
    }
  }
  return out;
}

/**
 * The automatic roof for a whole plan (every level), with stable ids
 * derived from the walls that carry each plane.
 */
export function generateRoofPlanes(d: PlanData, store?: PlanStore, onFallback?: (level: Level) => void): RoofPlane[] {
  const st = store ?? storeFor(d);
  const rs = roofSettings(d.settings);
  const out: RoofPlane[] = [];
  const used = new Set<string>();
  const top = wallTops(st);
  for (const { level, walls, upper: Fa, bumps, regions } of levelRoofs(d, st, rs, top)) {
    for (const region of regions) {
      let res = roofRegion(region, level, walls, Fa, rs, bumps, top);
      if (!res.ok) {
        // Fall back to a plain hip roof at the default pitch if the directives produce something invalid.
        const plain = walls.map((w) => ({ ...w, roof: undefined }));
        const retry = roofRegion(region, level, plain, Fa, rs, [], top);
        if (retry.ok || retry.drafts.length >= res.drafts.length) res = retry;
        if (onFallback) onFallback(level);
        else console.warn('Roofs: the automatic roof for part of this plan could not follow every wall setting.');
      }
      for (const dr of res.drafts) {
        let id = `rf_${dr.key}`;
        for (let k = 2; used.has(id); k++) id = `rf_${dr.key}_${k}`;
        used.add(id);
        out.push({ ...dr.plane, id });
      }
    }
  }
  return out;
}

/** Is an auto plane hidden by a retained manual plane (same surface, the manual plane covers its middle)? */
function retainedOver(p: RoofPlane, manual: RoofPlane[]): boolean {
  return manual.some((m) => m.levelId === p.levelId && coplanar(m, p) && pointInPolygon(centroid(p.outline), m.outline));
}

function centroid(poly: Vec2[]): Vec2 {
  let x = 0;
  let y = 0;
  for (const p of poly) {
    x += p.x;
    y += p.y;
  }
  return { x: x / poly.length, y: y / poly.length };
}

/** Is a non-automatic plane kept when the roof is rebuilt (Retain Manually Drawn / Retain Edited Roof Planes)? */
export function retained(p: RoofPlane, rs: RoofSettings): boolean {
  if (p.auto) return false;
  if (p.dormerId) return true;
  return p.edited ? rs.retainEdited : rs.retainManual;
}

/** Same level, slope and outline (from any start vertex, to 0.01"). */
function samePlane(a: RoofPlane, b: RoofPlane): boolean {
  if (a.levelId !== b.levelId || Math.abs(a.pitch - b.pitch) > 1e-6 || Math.abs(a.baseHeight - b.baseHeight) > 0.01 || dist(a.up, b.up) > 1e-6) return false;
  const n = a.outline.length;
  if (b.outline.length !== n) return false;
  for (let k = 0; k < n; k++) if (a.outline.every((p, i) => dist(p, b.outline[(i + k) % n]) < 0.01)) return true;
  return false;
}

/**
 * Keep the ids of automatic planes a rebuild only renamed: an automatic
 * plane's id comes from the walls under it (generateRoofPlanes), so walls
 * merged (Auto Merge Collinear Walls) or divided under an unchanged roof
 * would rename it, and lose what is kept by plane id (painted surfaces,
 * retained roof framing, layers). A new plane exactly where a plane of the
 * old roof was whose id is gone takes that id.
 */
function keepRenamedIds(before: RoofPlane[], generated: RoofPlane[]): void {
  const ids = new Set(generated.map((p) => p.id));
  const gone = before.filter((p) => p.auto && !ids.has(p.id));
  if (!gone.length) return;
  const had = new Set(before.map((p) => p.id));
  for (const p of generated) {
    if (had.has(p.id)) continue;
    const i = gone.findIndex((o) => samePlane(o, p));
    if (i < 0) continue;
    p.id = gone[i].id;
    gone.splice(i, 1);
  }
}

/** Replace the automatic planes of a plan (dormer planes, and the manual and edited planes the settings retain, are kept). */
export function rebuildAutoRoof(d: PlanData, store?: PlanStore): void {
  const rs = roofSettings(d.settings);
  const keep = (d.roofPlanes ?? []).filter((p) => retained(p, rs));
  const keepIds = new Set(keep.map((p) => p.id));
  const generated = generateRoofPlanes(d, store).filter((p) => !keepIds.has(p.id) && !retainedOver(p, keep));
  keepRenamedIds(d.roofPlanes ?? [], generated);
  d.roofPlanes = [...generated, ...keep];
}

/** Remove the automatic planes. */
export function deleteAutoRoof(d: PlanData): void {
  d.roofPlanes = (d.roofPlanes ?? []).filter((p) => !p.auto);
}

/** Chief's Delete Roof Planes: every roof plane (automatic, edited and manual); dormers rebuild their own. */
export function deleteAllRoofPlanes(d: PlanData): void {
  d.roofPlanes = (d.roofPlanes ?? []).filter((p) => !!p.dormerId);
}
