// 3D roofs: each plane is a slab of real thickness (roofing on top, soffit
// underneath) with boxed or sloped soffits at the eaves, fascia boards on
// eaves and rakes, ridge caps on ridges and hips, K-style gutters along the
// eaves with downspouts to grade, and small gable walls where a Dutch gable
// sits on the roof. Gable-end walls are raised to the roof underside through
// the walls feature's top-profile hook, so the gable triangle is real wall.

import type * as THREE from 'three';
import { add, cross, dist, dot, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { PlanStore, Wall } from '../../core/model';
import { wallKindOf, type Build3DContext, type MeshMeta } from '../../core/registry';
import { gradeOf, roofHeightAt, type RoofPlane } from '../../core/shared';
import { profileAt } from '../ceilings/geom';
import { wallHooks, type WallProfilePoint } from '../walls/index';
import { analyzeRoof, ccwOutline, type LineKind, type RoofLine, type WallSpan } from './analysis';
import { GeoBuilder, at, v3, type V3 } from './mesh';
import { clipHalfPlane, insideOrOn, lineInside } from './poly';
import { planeSettings, roofingFor, roofRaise, roofSettings, type RoofSettings } from './types';

export const ROOF_LAYER = 'roof';
export const TRIM_LAYER = 'roof-trim';

/** Every wall as a vertical span (for roof edges that run into walls). */
export function wallSpans(store: PlanStore): WallSpan[] {
  const out: WallSpan[] = [];
  for (const level of store.data.levels) {
    const below = store.levelBelow(level.id);
    const bottom = below ? level.elevation - level.floorThickness : level.elevation;
    for (const w of store.wallsOn(level.id)) {
      if (wallKindOf(w).exterior === false) continue;
      out.push({ a: w.a, b: w.b, thickness: w.thickness, bottom, top: level.elevation + w.height, levelId: level.id });
    }
  }
  return out;
}

/** The material a level's exterior walls show outside (painted override, wall hook default, else paint). */
export function exteriorMaterialId(ctx: Build3DContext, levelId: string): string {
  const store = ctx.store;
  const stretches = store.exteriorStretches(levelId);
  for (const w of store.exteriorWalls(levelId)) {
    if (dist(w.a, w.b) < 1) continue;
    // The face outside along an exterior stretch (a wall a wing tees into faces rooms on both sides elsewhere).
    const st = stretches.get(w.id);
    if (!st?.length) continue;
    const side = st[0].outside;
    const painted = ctx.plan.materials[`${w.id}:${side}`];
    if (painted) return painted;
    for (const h of wallHooks.faceMaterial) {
      try {
        const m = h(w, side);
        if (m) return m;
      } catch {
        // ignore a failing hook
      }
    }
    return 'paint-white';
  }
  return 'paint-white';
}

// ---------------------------------------------------------------------------
// Slab geometry

interface Cut {
  /** Distance from the baseline (along `up`) below which the soffit is flat. */
  d: number;
  /** Height of the flat soffit. */
  y: number;
  boxed: boolean;
  /**
   * Flush Eave: the box stops at the gable walls, between these distances
   * along the baseline (from baseA); outside, the rake overhang keeps its
   * sloped soffit. Absent: the box runs out to the gable fascia.
   */
  s0?: number;
  s1?: number;
}

/** A point's distance along a plane's baseline from baseA. */
const alongOfPlane = (plane: RoofPlane, p: Vec2): number => (p.x - plane.baseA.x) * plane.up.y - (p.y - plane.baseA.y) * plane.up.x;

/** Is p within a flush box's run along the eave (always, without Flush Eave)? */
function inBox(cut: Cut, plane: RoofPlane, p: Vec2): boolean {
  if (cut.s0 === undefined && cut.s1 === undefined) return true;
  const s = alongOfPlane(plane, p);
  return s >= (cut.s0 ?? -Infinity) - 1e-6 && s <= (cut.s1 ?? Infinity) + 1e-6;
}

export interface Slab {
  plane: RoofPlane;
  outline: Vec2[];
  kinds: LineKind[];
  h: (p: Vec2) => number;
  /** Underside height at p; `flat` forces the side of the soffit cut. */
  under: (p: Vec2, flat?: boolean) => number;
  dOf: (p: Vec2) => number;
  cut: Cut | null;
  /**
   * Where the underside lies under a point of the top (Square Cut: the eave
   * ends are cut square to the slope, so the underside starts further up).
   */
  foot: (p: Vec2) => Vec2;
  /**
   * Top of a lower roof the plane's edges rest on (a roof return under a
   * gable's rake), or -Infinity: edge trim stops on that roof instead of
   * running down through it.
   */
  floor?: (p: Vec2) => number;
}

const EXTERIOR: LineKind[] = ['eave', 'rake', 'top'];

interface FloorPiece {
  a: Vec2;
  b: Vec2;
  /** Floor heights at a and b (-Infinity: none). */
  fa: number;
  fb: number;
  first: boolean;
  last: boolean;
}

/**
 * An edge piece cut into short runs where the slab has a floor under it (a
 * roof return), so trim can be clamped to it; null when there is none.
 */
function floorSplit(s: Slab, a: Vec2, b: Vec2): FloorPiece[] | null {
  const f = s.floor;
  if (!f) return null;
  const L = dist(a, b);
  const n = Math.max(1, Math.ceil(L / 2));
  const pts: Vec2[] = [];
  const fs: number[] = [];
  for (let i = 0; i <= n; i++) {
    const p = add(a, scale(sub(b, a), i / n));
    pts.push(p);
    fs.push(f(p));
  }
  if (fs.every((x) => x === -Infinity)) return null;
  const out: FloorPiece[] = [];
  for (let i = 0; i < n; i++) out.push({ a: pts[i], b: pts[i + 1], fa: fs[i], fb: fs[i + 1], first: i === 0, last: i === n - 1 });
  return out;
}

/** The roof returns under a plane's rakes, as a floor function for its trim. */
export function returnFloor(plane: RoofPlane, planes: RoofPlane[]): ((p: Vec2) => number) | undefined {
  if (plane.returnOf || plane.dormerId) return undefined;
  const rets = planes.filter((r) => r.returnOf && r.levelId === plane.levelId && r.outline.length >= 3);
  if (!rets.length) return undefined;
  return (p: Vec2): number => {
    let best = -Infinity;
    for (const r of rets) if (insideOrOn(p, r.outline, 1.5)) best = Math.max(best, roofHeightAt(r, p));
    return best;
  };
}

export function slabFor(plane: RoofPlane, kinds: LineKind[], rs: RoofSettings): Slab {
  const outline = ccwOutline(plane);
  const T = Math.max(0.5, plane.thickness);
  const k = plane.pitch / 12;
  const h = (p: Vec2): number => roofHeightAt(plane, p);
  const dOf = (p: Vec2): number => dot(sub(p, plane.baseA), plane.up);
  let cut: Cut | null = null;
  let foot = (p: Vec2): Vec2 => p;
  if (plane.pitch >= 0.5) {
    let dEave = Infinity;
    let dHigh = -Infinity;
    for (let i = 0; i < outline.length; i++) {
      if (kinds[i] !== 'eave') continue;
      const de = dOf(scale(add(outline[i], outline[(i + 1) % outline.length]), 0.5));
      dEave = Math.min(dEave, de);
      dHigh = Math.max(dHigh, de);
    }
    if (Number.isFinite(dEave)) {
      const eaveTop = plane.baseHeight + k * dEave;
      const F = rs.fasciaHeight;
      // A level box needs one eave height: a plane stepped down over a bump-out gets sloped soffits.
      // Dormer roofs keep open eaves, their rafter tails cut plumb at the fascia height.
      const boxed = !plane.dormerId && rs.soffit === 'boxed' && dEave < -2 && dHigh - dEave < 1;
      if (boxed) {
        cut = { d: 0, y: eaveTop - Math.max(F, 1), boxed: true };
        if (rs.flushEave) {
          // Flush Eave: at an end of the eave where a rake (gable) begins, stop the box at the wall line.
          const sb = alongOfPlane(plane, plane.baseB);
          const lo = Math.min(0, sb);
          const hi = Math.max(0, sb);
          const n = outline.length;
          for (let i = 0; i < n; i++) {
            if (kinds[i] !== 'eave') continue;
            const ends: [Vec2, LineKind][] = [
              [outline[i], kinds[(i - 1 + n) % n]],
              [outline[(i + 1) % n], kinds[(i + 1) % n]],
            ];
            for (const [pt, kind] of ends) {
              if (kind !== 'rake') continue;
              const s = alongOfPlane(plane, pt);
              if (s < lo - 0.5) cut.s0 = lo;
              else if (s > hi + 0.5) cut.s1 = hi;
            }
          }
        }
      } else if (rs.cut === 'square') {
        // Rafter tails cut square to the slope: the end face leans back by k*T/(1+k^2).
        const shift = (k * T) / (1 + k * k);
        const line = dEave + shift;
        foot = (p: Vec2): Vec2 => {
          const d = dOf(p);
          return d < line - 1e-6 ? add(p, scale(plane.up, line - d)) : p;
        };
      } else if (T > F + 0.01) cut = { d: dEave + (T - F) / k, y: eaveTop - F, boxed: false };
    }
  }
  const under = (p: Vec2, flat?: boolean): number => {
    const inFlat = (flat ?? (cut ? dOf(p) < cut.d : false)) && (!cut || inBox(cut, plane, p));
    if (cut && inFlat) return cut.boxed ? cut.y : Math.max(h(p) - T, cut.y);
    return h(p) - T;
  };
  return { plane, outline, kinds, h, under, dOf, cut, foot };
}

/** Pieces of edge p-q split where it crosses the soffit cut (and a flush box's ends), with the side each piece is on. */
function edgePieces(s: Slab, p: Vec2, q: Vec2): { a: Vec2; b: Vec2; flat: boolean; start: boolean; end: boolean }[] {
  const cut = s.cut;
  if (!cut) return [{ a: p, b: q, flat: false, start: true, end: true }];
  const ts: number[] = [];
  const crossing = (fp: number, fq: number): void => {
    if (fp < 0 !== fq < 0 && Math.abs(fp - fq) > 1e-9) {
      const t = fp / (fp - fq);
      if (t > 1e-6 && t < 1 - 1e-6) ts.push(t);
    }
  };
  crossing(s.dOf(p) - cut.d, s.dOf(q) - cut.d);
  for (const sx of [cut.s0, cut.s1]) if (sx !== undefined) crossing(alongOfPlane(s.plane, p) - sx, alongOfPlane(s.plane, q) - sx);
  ts.sort((x, y) => x - y);
  const at = (t: number): Vec2 => add(p, scale(sub(q, p), t));
  const cuts = [0, ...ts, 1];
  const out: { a: Vec2; b: Vec2; flat: boolean; start: boolean; end: boolean }[] = [];
  for (let i = 0; i + 1 < cuts.length; i++) {
    const a = i === 0 ? p : at(cuts[i]);
    const b = i + 2 === cuts.length ? q : at(cuts[i + 1]);
    const mid = at((cuts[i] + cuts[i + 1]) / 2);
    out.push({ a, b, flat: s.dOf(mid) < cut.d && inBox(cut, s.plane, mid), start: i === 0, end: i + 2 === cuts.length });
  }
  return out;
}

interface SlabMats {
  top: THREE.Material;
  soffit: THREE.Material;
  fascia: THREE.Material;
  topKey: string;
  soffitKey: string;
  fasciaKey: string;
}

/** Flush Eave: close a boxed eave's ends at the gable walls (and the rake soffit's side that hangs below the box). */
function buildBoxEnds(gb: GeoBuilder, s: Slab, mats: SlabMats): void {
  const cut = s.cut;
  if (!cut?.boxed) return;
  const { plane } = s;
  const along = { x: plane.up.y, y: -plane.up.x };
  const k = plane.pitch / 12;
  const T = Math.max(0.5, plane.thickness);
  const dE = Math.min(...s.outline.map((p) => s.dOf(p)));
  const ends: [number | undefined, 1 | -1][] = [
    [cut.s0, -1],
    [cut.s1, 1],
  ];
  for (const [sx, sign] of ends) {
    if (sx === undefined) continue;
    const P = (d: number): Vec2 => add(add(plane.baseA, scale(along, sx)), scale(plane.up, d));
    const und = (d: number): number => s.h(P(d)) - T;
    // Where the sloped underside comes down to the box's bottom.
    const dStar = k > 1e-9 ? (cut.y - und(0)) / k : -Infinity;
    const out = v3(along.x * sign, 0, along.y * sign);
    const d0 = Math.max(dE, dStar);
    if (d0 < -0.01) gb.quad(mats.soffit, mats.soffitKey, at(P(d0), cut.y), at(P(0), cut.y), at(P(0), und(0)), at(P(d0), und(d0)), out);
    if (dStar > dE + 0.01) {
      const d1 = Math.min(dStar, 0);
      gb.tri(mats.soffit, mats.soffitKey, at(P(dE), und(dE)), at(P(dE), cut.y), at(P(d1), cut.y), v3(-out.x, 0, -out.z));
    }
  }
}

/** Top, underside, edge faces of one plane (own UVs: u along the eave, v up the slope). */
export function buildSlab(gb: GeoBuilder, s: Slab, mats: SlabMats, holes: Vec2[][]): void {
  const { plane, outline, h } = s;
  const up = plane.up;
  const along = { x: up.y, y: -up.x };
  const sec = Math.sqrt(1 + (plane.pitch / 12) ** 2);
  const uvTop = (p: Vec2): [number, number] => [dot(sub(p, plane.baseA), along), s.dOf(p) * sec];
  const holesCcw = holes.filter((x) => x.length >= 3).map((x) => (area2(x) < 0 ? [...x].reverse() : x));
  gb.polygon(mats.top, mats.topKey, outline, holesCcw, (p) => at(p, h(p)), v3(0, 1, 0), uvTop);
  // Underside: flat soffit outside the cut, sloped elsewhere.
  if (s.cut) {
    const cut = s.cut;
    const c = dot(plane.baseA, up) + cut.d;
    const slopedPart = clipHalfPlane(outline, up, c);
    let flatPart = clipHalfPlane(outline, scale(up, -1), -c);
    const inSloped = (hole: Vec2[]): boolean => hole.every((p) => s.dOf(p) >= cut.d - 0.01);
    if (slopedPart.length >= 3) gb.polygon(mats.soffit, mats.soffitKey, slopedPart, holesCcw.filter(inSloped), (p) => at(p, s.under(p, false)), v3(0, -1, 0), uvTop);
    // Flush Eave: past the box's ends the rake overhang keeps its sloped soffit.
    const a0 = dot(plane.baseA, along);
    const below = flatPart;
    if (cut.s0 !== undefined) {
      const rest = clipHalfPlane(below, scale(along, -1), -(a0 + cut.s0));
      if (rest.length >= 3) gb.polygon(mats.soffit, mats.soffitKey, rest, [], (p) => at(p, s.under(p, false)), v3(0, -1, 0), uvTop);
      flatPart = clipHalfPlane(flatPart, along, a0 + cut.s0);
    }
    if (cut.s1 !== undefined) {
      const rest = clipHalfPlane(below, along, a0 + cut.s1);
      if (rest.length >= 3) gb.polygon(mats.soffit, mats.soffitKey, rest, [], (p) => at(p, s.under(p, false)), v3(0, -1, 0), uvTop);
      flatPart = clipHalfPlane(flatPart, scale(along, -1), -(a0 + cut.s1));
    }
    if (flatPart.length >= 3) gb.polygon(mats.soffit, mats.soffitKey, flatPart, holesCcw.filter((x) => !inSloped(x)), (p) => at(p, s.under(p, true)), v3(0, -1, 0), uvTop);
    if (cut.boxed) buildBoxEnds(gb, s, mats);
    if (cut.boxed) {
      // The inner face of the box, just outside the wall line.
      for (let [t0, t1] of lineInside(outline, plane.baseA, along)) {
        t0 = Math.max(t0, cut.s0 ?? -Infinity);
        t1 = Math.min(t1, cut.s1 ?? Infinity);
        if (t1 - t0 < 0.01) continue;
        const a = add(add(plane.baseA, scale(along, t0)), scale(up, -0.25));
        const b = add(add(plane.baseA, scale(along, t1)), scale(up, -0.25));
        const top = plane.baseHeight - plane.thickness;
        if (top - s.cut.y < 0.1) continue;
        gb.quad(mats.soffit, mats.soffitKey, at(a, s.cut.y), at(b, s.cut.y), at(b, top), at(a, top), v3(-up.x, 0, -up.y), [
          [t0, s.cut.y],
          [t1, s.cut.y],
          [t1, top],
          [t0, top],
        ]);
      }
    }
  } else {
    gb.polygon(mats.soffit, mats.soffitKey, outline, holesCcw, (p) => {
      const f = s.foot(p);
      return at(f, s.under(f));
    }, v3(0, -1, 0), uvTop);
  }
  // Edge faces: a thin band of roofing on top (the shingle edge), fascia below on outside edges.
  const n = outline.length;
  for (let i = 0; i < n; i++) {
    const p = outline[i];
    const q = outline[(i + 1) % n];
    const L = dist(p, q);
    if (L < 1e-6) continue;
    const d = scale(sub(q, p), 1 / L);
    const out = v3(d.y, 0, -d.x);
    const exterior = EXTERIOR.includes(s.kinds[i]);
    for (const piece of edgePieces(s, p, q)) {
      const ua = dot(sub(piece.a, p), d);
      const ub = dot(sub(piece.b, p), d);
      const ta = h(piece.a);
      const tb = h(piece.b);
      const fa = s.foot(piece.a);
      const fb = s.foot(piece.b);
      const ba = s.under(fa, piece.flat);
      const bb = s.under(fb, piece.flat);
      const runs = exterior ? floorSplit(s, piece.a, piece.b) : null;
      if (runs) {
        // Resting on a roof return: the edge face stops on the return's roofing.
        const band = 0.75;
        for (const r of runs) {
          const t0 = h(r.a);
          const t1 = h(r.b);
          if (t0 - r.fa < 0.05 && t1 - r.fb < 0.05) continue;
          const f0 = s.foot(r.a);
          const f1 = s.foot(r.b);
          const m0 = Math.min(t0, Math.max(t0 - band, r.fa));
          const m1 = Math.min(t1, Math.max(t1 - band, r.fb));
          const b0 = Math.min(m0, Math.max(s.under(f0, piece.flat), r.fa));
          const b1 = Math.min(m1, Math.max(s.under(f1, piece.flat), r.fb));
          const u0 = dot(sub(r.a, p), d);
          const u1 = dot(sub(r.b, p), d);
          gb.quad(mats.top, mats.topKey, at(r.a, t0), at(r.b, t1), at(r.b, m1), at(r.a, m0), out, [
            [u0, t0],
            [u1, t1],
            [u1, m1],
            [u0, m0],
          ]);
          if (m0 - b0 > 0.01 || m1 - b1 > 0.01) {
            gb.quad(mats.fascia, mats.fasciaKey, at(r.a, m0), at(r.b, m1), at(f1, b1), at(f0, b0), out, [
              [u0, m0],
              [u1, m1],
              [u1, b1],
              [u0, b0],
            ]);
          }
        }
        continue;
      }
      if (exterior) {
        const band = 0.75;
        gb.quad(mats.top, mats.topKey, at(piece.a, ta), at(piece.b, tb), at(piece.b, tb - band), at(piece.a, ta - band), out, [
          [ua, ta],
          [ub, tb],
          [ub, tb - band],
          [ua, ta - band],
        ]);
        gb.quad(mats.fascia, mats.fasciaKey, at(piece.a, ta - band), at(piece.b, tb - band), at(fb, bb), at(fa, ba), out, [
          [ua, ta - band],
          [ub, tb - band],
          [ub, bb],
          [ua, ba],
        ]);
      } else {
        gb.quad(mats.soffit, mats.soffitKey, at(piece.a, ta), at(piece.b, tb), at(fb, bb), at(fa, ba), out, [
          [ua, ta],
          [ub, tb],
          [ub, bb],
          [ua, ba],
        ]);
      }
    }
  }
  // Hole sides (skylight and dormer openings) face into the hole.
  for (const hole of holesCcw) {
    for (let i = 0; i < hole.length; i++) {
      const p = hole[i];
      const q = hole[(i + 1) % hole.length];
      const L = dist(p, q);
      if (L < 1e-6) continue;
      const d = scale(sub(q, p), 1 / L);
      const want = v3(-d.y, 0, d.x);
      gb.quad(mats.soffit, mats.soffitKey, at(p, h(p)), at(q, h(q)), at(q, s.under(q)), at(p, s.under(p)), want, [
        [0, h(p)],
        [L, h(q)],
        [L, s.under(q)],
        [0, s.under(p)],
      ]);
    }
  }
}

function area2(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) a += poly[i].x * poly[(i + 1) % poly.length].y - poly[(i + 1) % poly.length].x * poly[i].y;
  return a;
}

export interface FasciaOptions {
  /** No fascia board on eaves (exposed rafter tails). */
  noEaves?: boolean;
  /** Shadow boards of this height on eaves and rakes. */
  shadow?: number;
}

/** Fascia boards (1" proud of the slab edge) along a plane's eaves, rakes and free tops, with optional shadow boards. */
export function buildFascia(gb: GeoBuilder, s: Slab, mat: THREE.Material, key: string, fasciaHeight: number, opts: FasciaOptions = {}): void {
  const { outline, h } = s;
  const n = outline.length;
  for (let i = 0; i < n; i++) {
    if (!EXTERIOR.includes(s.kinds[i])) continue;
    if (opts.noEaves && s.kinds[i] === 'eave') continue;
    const p = outline[i];
    const q = outline[(i + 1) % n];
    const L = dist(p, q);
    if (L < 0.5) continue;
    const d = scale(sub(q, p), 1 / L);
    const o = { x: d.y, y: -d.x };
    const out3 = v3(o.x, 0, o.y);
    for (const piece of edgePieces(s, p, q)) {
      const runs = floorSplit(s, piece.a, piece.b);
      if (runs) {
        // Over a roof return the board is cut to sit on the return's roofing.
        for (const r of runs) {
          const t0 = h(r.a) - 0.75;
          const t1 = h(r.b) - 0.75;
          if (t0 - r.fa < 0.1 && t1 - r.fb < 0.1) continue;
          const b0 = Math.min(t0, Math.max(Math.min(s.under(s.foot(r.a), piece.flat), h(r.a) - fasciaHeight), r.fa));
          const b1 = Math.min(t1, Math.max(Math.min(s.under(s.foot(r.b), piece.flat), h(r.b) - fasciaHeight), r.fb));
          const a = r.first && piece.start ? sub(r.a, d) : r.a;
          const b = r.last && piece.end ? add(r.b, d) : r.b;
          const sa = sub(s.foot(r.a), r.a);
          const sb = sub(s.foot(r.b), r.b);
          const ao = add(a, o);
          const bo = add(b, o);
          gb.quad(mat, key, at(ao, t0), at(bo, t1), at(add(bo, sb), b1), at(add(ao, sa), b0), out3);
          gb.quad(mat, key, at(a, t0), at(b, t1), at(bo, t1), at(ao, t0), v3(0, 1, 0));
          gb.quad(mat, key, at(add(a, sa), b0), at(add(b, sb), b1), at(add(bo, sb), b1), at(add(ao, sa), b0), v3(0, -1, 0));
          if (r.first && piece.start && t0 - b0 > 0.1) gb.quad(mat, key, at(a, t0), at(ao, t0), at(add(ao, sa), b0), at(add(a, sa), b0), v3(-d.x, 0, -d.y));
          if (r.last && piece.end && t1 - b1 > 0.1) gb.quad(mat, key, at(b, t1), at(bo, t1), at(add(bo, sb), b1), at(add(b, sb), b1), v3(d.x, 0, d.y));
        }
        continue;
      }
      const a = piece.start ? sub(piece.a, d) : piece.a;
      const b = piece.end ? add(piece.b, d) : piece.b;
      const ta = h(piece.a) - 0.75;
      const tb = h(piece.b) - 0.75;
      // Square Cut: the board leans back with the rafter ends.
      const sa = sub(s.foot(piece.a), piece.a);
      const sb = sub(s.foot(piece.b), piece.b);
      const ba = Math.min(s.under(s.foot(piece.a), piece.flat), h(piece.a) - fasciaHeight);
      const bb = Math.min(s.under(s.foot(piece.b), piece.flat), h(piece.b) - fasciaHeight);
      const ao = add(a, o);
      const bo = add(b, o);
      const a1 = add(a, sa);
      const b1 = add(b, sb);
      const ao1 = add(ao, sa);
      const bo1 = add(bo, sb);
      gb.quad(mat, key, at(ao, ta), at(bo, tb), at(bo1, bb), at(ao1, ba), out3);
      gb.quad(mat, key, at(a, ta), at(b, tb), at(bo, tb), at(ao, ta), v3(0, 1, 0));
      gb.quad(mat, key, at(a1, ba), at(b1, bb), at(bo1, bb), at(ao1, ba), v3(0, -1, 0));
      if (piece.start) gb.quad(mat, key, at(a, ta), at(ao, ta), at(ao1, ba), at(a1, ba), v3(-d.x, 0, -d.y));
      if (piece.end) gb.quad(mat, key, at(b, tb), at(bo, tb), at(bo1, bb), at(b1, bb), v3(d.x, 0, d.y));
      if (opts.shadow && s.kinds[i] !== 'top') {
        // A shadow board: a narrower board proud of the fascia, at its bottom.
        const sh = opts.shadow;
        const o2 = add(o, scale(o, 0.75));
        const a2 = add(a, o);
        const b2 = add(b, o);
        const a3 = add(a, o2);
        const b3 = add(b, o2);
        const sa = ba - 0.75;
        const sb = bb - 0.75;
        gb.quad(mat, key, at(a3, sa + sh), at(b3, sb + sh), at(b3, sb), at(a3, sa), out3);
        gb.quad(mat, key, at(a2, sa + sh), at(b2, sb + sh), at(b3, sb + sh), at(a3, sa + sh), v3(0, 1, 0));
        gb.quad(mat, key, at(a2, sa), at(b2, sb), at(b3, sb), at(a3, sa), v3(0, -1, 0));
        if (piece.start) gb.quad(mat, key, at(a2, sa + sh), at(a3, sa + sh), at(a3, sa), at(a2, sa), v3(-d.x, 0, -d.y));
        if (piece.end) gb.quad(mat, key, at(b2, sb + sh), at(b3, sb + sh), at(b3, sb), at(b2, sb), v3(d.x, 0, d.y));
      }
    }
  }
}

/** Exposed rafter tails under a plane's eaves: 2x tails at 24" on centre, reaching `extend` past the roof edge. */
export function buildRafterTails(gb: GeoBuilder, s: Slab, mat: THREE.Material, key: string, depth: number, extend: number): void {
  const { outline, h, plane } = s;
  const n = outline.length;
  const k = plane.pitch / 12;
  if (k < 0.05) return;
  const up = plane.up;
  const side = v3(-up.y, 0, up.x);
  for (let i = 0; i < n; i++) {
    if (s.kinds[i] !== 'eave') continue;
    const p = outline[i];
    const q = outline[(i + 1) % n];
    const L = dist(p, q);
    if (L < 12) continue;
    const d = scale(sub(q, p), 1 / L);
    const count = Math.max(1, Math.floor((L - 6) / 24));
    const start = (L - (count - 1) * 24) / 2;
    for (let c = 0; c < count; c++) {
      const e = add(p, scale(d, start + c * 24));
      const dEdge = s.dOf(e);
      // From the wall line (or 12" back from the edge) out past the edge, following the slope under the roofing.
      const inner = add(e, scale(up, Math.min(-dEdge, 12) + 2));
      const outer = sub(e, scale(up, extend));
      const t = Math.min(depth, Math.max(2, plane.thickness - 1.5));
      const yi = h(inner) - 1 - t / 2;
      const yo = h(outer) - 1 - t / 2;
      gb.boxAlong(mat, key, at(inner, yi), at(outer, yo), side, 1.5, t * 0.9);
    }
  }
}

/** Frieze boards on the outer face of the walls under a plane's eave, up against the soffit. */
export function buildFrieze(gb: GeoBuilder, a: Vec2, b: Vec2, out: Vec2, top: number, height: number, mat: THREE.Material, key: string | null): void {
  const L = dist(a, b);
  if (L < 6 || height < 0.5) return;
  const u = scale(sub(b, a), 1 / L);
  const a0 = sub(a, scale(u, 0.75));
  const b0 = add(b, scale(u, 0.75));
  const a1 = add(a0, scale(out, 0.75));
  const b1 = add(b0, scale(out, 0.75));
  const y0 = top - height;
  const o3 = v3(out.x, 0, out.y);
  gb.quad(mat, key, at(a1, y0), at(b1, y0), at(b1, top), at(a1, top), o3);
  gb.quad(mat, key, at(a0, y0), at(b0, y0), at(b1, y0), at(a1, y0), v3(0, -1, 0));
  gb.quad(mat, key, at(a0, y0), at(a1, y0), at(a1, top), at(a0, top), v3(-u.x, 0, -u.y));
  gb.quad(mat, key, at(b0, y0), at(b1, y0), at(b1, top), at(b0, top), v3(u.x, 0, u.y));
}

/** Ridge and hip caps: two narrow strips folded over the line. */
export function buildRidgeCap(gb: GeoBuilder, line: RoofLine, mat: THREE.Material, key: string | null): void {
  const [A, B] = line.planes;
  if (!B) return;
  let a = line.a;
  let b = line.b;
  let ha = line.ha;
  let hb = line.hb;
  const L0 = dist(a, b);
  if (L0 < 4) return;
  // Hips stop just short of the eave so the cap doesn't hang past the fascia.
  if (line.kind === 'hip') {
    const trim = Math.min(3, L0 / 4);
    const t = trim / L0;
    if (ha < hb) {
      a = add(a, scale(sub(b, a), t));
      ha += (hb - ha) * t;
    } else {
      b = add(b, scale(sub(a, b), t));
      hb += (ha - hb) * t;
    }
  }
  const L = dist(a, b);
  const d = scale(sub(b, a), 1 / L);
  const nA = perp(d);
  const L3 = Math.hypot(L, hb - ha);
  const apexA = at(a, ha + 0.9);
  const apexB = at(b, hb + 0.9);
  for (const [P, side] of [
    [A, nA],
    [B, scale(nA, -1)],
  ] as [RoofPlane, Vec2][]) {
    const w = 5.5;
    const k = (P.pitch / 12) * dot(side, P.up);
    const len3 = Math.hypot(1, k);
    const off = scale(side, w / len3);
    const rise = (w * k) / len3;
    const pa = add(a, off);
    const pb = add(b, off);
    const ya = roofHeightAt(P, a) + rise + 0.4;
    const yb = roofHeightAt(P, b) + rise + 0.4;
    // Courses run across the cap (v along the line), like overlapping cap shingles.
    gb.quad(mat, key, apexA, apexB, at(pb, yb), at(pa, ya), v3(0, 1, 0), [
      [0, 0],
      [0, L3],
      [w, L3],
      [w, 0],
    ]);
    gb.quad(mat, key, at(pa, ya), at(pb, yb), at(pb, yb - 0.5), at(pa, ya - 0.5), v3(side.x, 0, side.y), [
      [w, 0],
      [w, L3],
      [w + 0.5, L3],
      [w + 0.5, 0],
    ]);
  }
}

// ---------------------------------------------------------------------------
// Gutters and downspouts

/** K-style gutter profile: (distance out from the fascia line, height below the roof edge). */
const K_STYLE: Vec2[] = [
  { x: 1.0, y: -0.9 },
  { x: 1.0, y: -5.9 },
  { x: 4.6, y: -5.9 },
  { x: 5.2, y: -5.2 },
  { x: 5.2, y: -3.6 },
  { x: 5.9, y: -2.9 },
  { x: 5.9, y: -1.0 },
  { x: 5.8, y: -1.0 },
  { x: 5.8, y: -2.85 },
  { x: 5.1, y: -3.55 },
  { x: 5.1, y: -5.15 },
  { x: 4.55, y: -5.8 },
  { x: 1.1, y: -5.8 },
  { x: 1.1, y: -0.9 },
];

/** Half-round gutter profile (6"): an outer and an inner semicircle with a rolled bead at the front. */
const HALF_ROUND: Vec2[] = (() => {
  const pts: Vec2[] = [{ x: 1.0, y: -1.0 }];
  const c = { x: 4, y: -1.5 };
  for (let i = 0; i <= 12; i++) {
    const t = Math.PI + (Math.PI * i) / 12;
    pts.push({ x: c.x + 3 * Math.cos(t), y: c.y + 3 * Math.sin(t) });
  }
  pts.push({ x: 7.35, y: -1.15 }, { x: 7.35, y: -1.45 });
  for (let i = 12; i >= 0; i--) {
    const t = Math.PI + (Math.PI * i) / 12;
    pts.push({ x: c.x + 2.9 * Math.cos(t), y: c.y + 2.9 * Math.sin(t) });
  }
  pts.push({ x: 1.1, y: -1.0 });
  return pts;
})();

export interface GutterRun {
  pts: Vec2[];
  closed: boolean;
  /** Height of the roof edge (eave top). */
  y: number;
  /** Planes of the run's segments (for overhang and refs). */
  planes: RoofPlane[];
}

/**
 * Chain eave lines into gutter runs (level eaves that meet end to end).
 * `plateTop(levelId)` (the level's wall tops plus any roof raise) lets eaves
 * below or near the plates qualify; without it, eaves near each level's
 * lowest eave do. `wants(plane)` drops planes without gutters.
 */
export function gutterRuns(lines: RoofLine[], plateTop?: (levelId: string) => number, wants: (p: RoofPlane) => boolean = () => true): GutterRun[] {
  // A roof return's eave takes the gutter round the corner only when its Include Gutters is on.
  const eaves = lines.filter((l) => l.kind === 'eave' && l.planes[0].pitch >= 1 && !l.planes[0].dormerId && (!l.planes[0].returnOf || l.planes[0].options?.gutters === true) && wants(l.planes[0]) && dist(l.a, l.b) > 0.5);
  // Gutters hang on the main eaves of each level, not on high little eaves (a half hip's clipped end).
  const lowest = new Map<string, number>();
  for (const l of eaves) lowest.set(l.planes[0].levelId, Math.min(lowest.get(l.planes[0].levelId) ?? Infinity, l.ha, l.hb));
  const low = (l: RoofLine): boolean => {
    const h = Math.min(l.ha, l.hb);
    const level = l.planes[0].levelId;
    return h <= (lowest.get(level) ?? 0) + 12 || (plateTop ? h <= plateTop(level) + 24 : false);
  };
  const segs = eaves
    .filter(low)
    .map((l) => ({ a: l.a, b: l.b, y: (l.ha + l.hb) / 2, plane: l.planes[0], used: false }));
  const same = (p: Vec2, q: Vec2): boolean => dist(p, q) < 0.5;
  const runs: GutterRun[] = [];
  for (const s of segs) {
    if (s.used) continue;
    s.used = true;
    const chain = [s];
    // Extend forward then backward.
    for (;;) {
      const last = chain[chain.length - 1];
      const next = segs.find((x) => !x.used && same(x.a, last.b) && Math.abs(x.y - last.y) < 0.5);
      if (!next) break;
      next.used = true;
      chain.push(next);
    }
    for (;;) {
      const first = chain[0];
      const prev = segs.find((x) => !x.used && same(x.b, first.a) && Math.abs(x.y - first.y) < 0.5);
      if (!prev) break;
      prev.used = true;
      chain.unshift(prev);
    }
    const closed = chain.length > 2 && same(chain[chain.length - 1].b, chain[0].a);
    const pts = chain.map((c) => c.a);
    if (!closed) pts.push(chain[chain.length - 1].b);
    runs.push({ pts, closed, y: chain[0].y, planes: chain.map((c) => c.plane) });
  }
  return runs;
}

/** Sweep the gutter profile along a run (mitred corners, capped ends). */
export function buildGutter(gb: GeoBuilder, run: GutterRun, mat: THREE.Material, key: string | null, style: 'k' | 'half-round' = 'k'): void {
  const GUTTER = style === 'half-round' ? HALF_ROUND : K_STYLE;
  const pts = run.pts;
  const n = pts.length;
  const segCount = run.closed ? n : n - 1;
  if (segCount < 1) return;
  const normals: Vec2[] = [];
  for (let i = 0; i < segCount; i++) {
    const d = norm(sub(pts[(i + 1) % n], pts[i]));
    normals.push({ x: d.y, y: -d.x });
  }
  // Offset direction at each path vertex (mitre).
  const mitre = (i: number): Vec2 => {
    const nIn = run.closed ? normals[(i - 1 + segCount) % segCount] : normals[Math.max(0, i - 1)];
    const nOut = run.closed ? normals[i % segCount] : normals[Math.min(segCount - 1, i)];
    if (!run.closed && i === 0) return nOut;
    if (!run.closed && i === n - 1) return nIn;
    const s = 1 + dot(nIn, nOut);
    return s < 0.2 ? nOut : scale(add(nIn, nOut), 1 / s);
  };
  const ring = (i: number): V3[] => {
    const m = mitre(i);
    return GUTTER.map((g) => at(add(pts[i], scale(m, g.x)), run.y + g.y));
  };
  const rings = pts.map((_, i) => ring(i));
  const m = GUTTER.length;
  for (let i = 0; i < segCount; i++) {
    const r0 = rings[i];
    const r1 = rings[(i + 1) % n];
    const centre = (k: number): V3 => {
      const p = GUTTER[k];
      const q = GUTTER[(k + 1) % m];
      return v3(-(q.y - p.y), q.x - p.x, 0);
    };
    for (let k = 0; k < m; k++) {
      const k2 = (k + 1) % m;
      // Outward of the profile (2D, counter-clockwise check below) mapped to 3D.
      const e = centre(k);
      const nn = normals[i];
      const want = v3(nn.x * -e.x, -e.y, nn.y * -e.x);
      gb.quad(mat, key, r0[k], r1[k], r1[k2], r0[k2], want);
    }
  }
  if (!run.closed) {
    const cap = (i: number, dir: Vec2): void => {
      const mm = mitre(i);
      gb.polygon(mat, key, GUTTER, [], (g) => at(add(pts[i], scale(mm, g.x)), run.y + g.y), v3(dir.x, 0, dir.y));
    };
    cap(0, scale(norm(sub(pts[1], pts[0])), -1));
    cap(n - 1, norm(sub(pts[n - 1], pts[n - 2])));
  }
}

/** Where a gutter run's downspouts go: both ends of an open run, up to four outside corners of a closed one. */
export function downspoutSpots(run: GutterRun): DownspoutSpot[] {
  const pts = run.pts;
  const n = pts.length;
  const spots: DownspoutSpot[] = [];
  if (run.closed) {
    const corners: DownspoutSpot[] = [];
    for (let i = 0; i < n; i++) {
      const dIn = norm(sub(pts[i], pts[(i - 1 + n) % n]));
      const dOut = norm(sub(pts[(i + 1) % n], pts[i]));
      if (cross(dIn, dOut) > 0.5) corners.push({ p: pts[i], dIn, out: { x: dIn.y, y: -dIn.x }, len: dist(pts[i], pts[(i - 1 + n) % n]), plane: run.planes[(i - 1 + n) % n] });
    }
    const step = Math.max(1, Math.ceil(corners.length / 4));
    for (let i = 0; i < corners.length; i += step) spots.push(corners[i]);
  } else if (n >= 2) {
    const d0 = norm(sub(pts[1], pts[0]));
    const d1 = norm(sub(pts[n - 1], pts[n - 2]));
    // Outside is to the right of the run's direction at both ends.
    spots.push({ p: pts[0], dIn: scale(d0, -1), out: { x: d0.y, y: -d0.x }, len: dist(pts[0], pts[1]), plane: run.planes[0] });
    spots.push({ p: pts[n - 1], dIn: d1, out: { x: d1.y, y: -d1.x }, len: dist(pts[n - 1], pts[n - 2]), plane: run.planes[run.planes.length - 1] });
  }
  return spots;
}

export interface DownspoutSpot {
  p: Vec2;
  /** Along the gutter, toward the end the downspout sits at. */
  dIn: Vec2;
  /** Away from the building (the gutter's outside). */
  out: Vec2;
  /** Length of the gutter segment that ends at the spot. */
  len: number;
  plane: RoofPlane;
}

/**
 * Downspouts at the ends of open runs and at outside corners of closed runs.
 * `landing(p, below)` gives the height a downspout at p drains onto (a lower
 * roof under it), or null to run down to grade.
 */
export function buildDownspouts(
  gb: GeoBuilder,
  run: GutterRun,
  mat: THREE.Material,
  key: string | null,
  grade: number,
  landing: (p: Vec2, below: number) => number | null = () => null,
  wallGap: (p: Vec2, dir: Vec2, levelId: string) => number | null = () => null,
): void {
  for (const s of downspoutSpots(run)) {
    const o = s.out;
    const back = scale(o, -1);
    const lvl = s.plane.levelId;
    // Back to the wall under the eave (which need not be the plane's baseline: a slope
    // extended down over a bump-out, a roof return), else across the plane's overhang.
    // Past a gable overhang the end of the gutter is beyond the wall's corner: slide in
    // along the gutter until the downspout is in front of the wall the eave runs over.
    const along = (t: number): Vec2 => add(sub(s.p, scale(s.dIn, t)), scale(o, 3.5));
    const ref = wallGap(along(Math.min(s.len / 2, 120)), back, lvl);
    let t = 6;
    let gap = wallGap(along(t), back, lvl);
    if (ref !== null && (gap === null || gap > ref + 1)) {
      for (let k = 7; k <= Math.min(48, s.len / 2); k += 1) {
        const gk = wallGap(along(k), back, lvl);
        if (gk !== null && gk <= ref + 1) {
          t = k + 2;
          gap = wallGap(along(t), back, lvl);
          break;
        }
      }
    }
    const g = along(t);
    const overhang = Math.max(0, -dot(sub(s.p, s.plane.baseA), s.plane.up));
    const toWall = gap !== null ? gap - 1.5 : overhang + 3.5 - 1.5;
    const w = sub(g, scale(o, toWall > 3 ? toWall : 0));
    const yTop = run.y - 5.4;
    const y1 = yTop - 3;
    const drop = dist(g, w);
    const y2 = y1 - drop;
    const roof = landing(w, y2 - 6);
    const floor = roof ?? grade;
    const yBottom = floor + (roof !== null ? 5 : 8);
    if (y2 - yBottom < 6) continue;
    const side = v3(s.dIn.x, 0, s.dIn.y);
    gb.boxAlong(mat, key, at(g, yTop), at(g, y1), side, 3, 2);
    if (drop > 0.5) gb.boxAlong(mat, key, at(g, y1 + 1), at(w, y2 - 1), side, 3, 2);
    gb.boxAlong(mat, key, at(w, y2), at(w, yBottom), side, 3, 2);
    // Kick-out at the bottom (onto a splash block, or onto the lower roof).
    const kick = add(w, scale(o, roof !== null ? 6 : 10));
    gb.boxAlong(mat, key, at(w, yBottom + 1), at(kick, (landing(kick, yBottom) ?? floor) + 2.5), side, 3, 2);
  }
}

// ---------------------------------------------------------------------------
// Wall top profiles (gable ends) and roof envelopes

interface Piece {
  s0: number;
  s1: number;
  y0: number;
  slope: number;
}

/** Linear pieces of the roof underside (or top) along a line through `origin` in direction `u`. */
function envelopePieces(planes: RoofPlane[], origin: Vec2, u: Vec2, lo: number, hi: number, underside: boolean, tol = 0): Piece[] {
  const out: Piece[] = [];
  for (const p of planes) {
    const y = (s: number): number => roofHeightAt(p, add(origin, scale(u, s))) - (underside ? p.thickness : 0);
    let spans: [number, number][];
    if (tol > 0) {
      // A line lying along the outline (e.g. a Dutch gable's base): the stretch of boundary on it.
      const n = perp(u);
      const ts = p.outline.filter((q) => Math.abs(dot(sub(q, origin), n)) <= tol).map((q) => dot(sub(q, origin), u));
      spans = ts.length >= 2 ? [[Math.min(...ts), Math.max(...ts)]] : [];
    } else spans = lineInside(p.outline, origin, u);
    for (const [a, b] of spans) {
      const s0 = Math.max(lo, a);
      const s1 = Math.min(hi, b);
      if (s1 - s0 < 1e-6) continue;
      out.push({ s0, s1, y0: y(s0) - (y(s1) - y(s0)) / (s1 - s0) * s0, slope: (y(s1) - y(s0)) / (s1 - s0) });
    }
  }
  return out;
}

/** Sorted (s, min height) samples of the lower envelope of pieces; `fallback` where nothing covers. */
function envelope(pieces: Piece[], lo: number, hi: number, fallback: number | null): WallProfilePoint[] {
  const cand = new Set<number>([lo, hi]);
  for (const p of pieces) {
    for (const s of [p.s0, p.s1]) {
      cand.add(s);
      cand.add(Math.max(lo, s - 0.01));
      cand.add(Math.min(hi, s + 0.01));
    }
  }
  for (let i = 0; i < pieces.length; i++) {
    for (let j = i + 1; j < pieces.length; j++) {
      const A = pieces[i];
      const B = pieces[j];
      if (Math.abs(A.slope - B.slope) < 1e-12) continue;
      const s = (B.y0 - A.y0) / (A.slope - B.slope);
      if (s > Math.max(A.s0, B.s0) && s < Math.min(A.s1, B.s1)) cand.add(s);
    }
  }
  const out: WallProfilePoint[] = [];
  for (const s of [...cand].sort((a, b) => a - b)) {
    let y = Infinity;
    for (const p of pieces) if (s >= p.s0 - 1e-9 && s <= p.s1 + 1e-9) y = Math.min(y, p.y0 + p.slope * s);
    if (y === Infinity) {
      if (fallback === null) continue;
      y = fallback;
    }
    if (out.length && Math.abs(out[out.length - 1].s - s) < 1e-4) continue;
    out.push({ s, y });
  }
  return out;
}

interface ProfileData {
  /** Walls a plane cuts (bump-out walls under a slope extended downward). */
  clip: Set<string>;
  byLevel: Map<string, RoofPlane[]>;
}

function profileData(ctx: Build3DContext): ProfileData {
  const cached = ctx.shared.get('roofs:profiles') as ProfileData | undefined;
  if (cached) return cached;
  const clip = new Set<string>();
  const byLevel = new Map<string, RoofPlane[]>();
  for (const p of ctx.plan.roofPlanes ?? []) {
    // Dormers and roof returns sit outside the walls: they never shape them.
    if (p.dormerId || p.returnOf || p.outline.length < 3) continue;
    byLevel.set(p.levelId, [...(byLevel.get(p.levelId) ?? []), p]);
    for (const id of p.clipWalls ?? []) clip.add(id);
  }
  const data = { clip, byLevel };
  ctx.shared.set('roofs:profiles', data);
  return data;
}

/** A profile raised to at least `min`, with the points where it crosses `min` (so it is exact between its points). */
function atLeast(profile: WallProfilePoint[], min: number): WallProfilePoint[] {
  const out: WallProfilePoint[] = [];
  profile.forEach((p, i) => {
    const q = profile[i - 1];
    if (q && (q.y - min) * (p.y - min) < 0) out.push({ s: q.s + ((p.s - q.s) * (min - q.y)) / (p.y - q.y), y: min });
    out.push({ s: p.s, y: Math.max(min, p.y) });
  });
  return out;
}

/** The part of a profile from s = a to s = b. */
const profileBetween = (profile: WallProfilePoint[], a: number, b: number): WallProfilePoint[] => [
  { s: a, y: profileAt(profile, a) },
  ...profile.filter((p) => p.s > a + 1e-4 && p.s < b - 1e-4),
  { s: b, y: profileAt(profile, b) },
];

type WallRule = 'exterior' | 'knee' | null;

/**
 * Top profile for a wall under the roof: an exterior wall under a roof edge
 * rises to the roof's underside (gable ends); a wall a plane is extended down
 * over, and a Knee Wall, follow the roof's underside up or down. Chief keeps
 * a wall whole where a wing tees into it, so this goes by stretch: only the
 * exterior stretches rise to the roof, a Knee Wall follows it along the
 * others, and the rest keeps the flat top, as walls split there would.
 */
export function roofWallProfile(ctx: Build3DContext, wall: Wall): WallProfilePoint[] | null {
  const data = profileData(ctx);
  const L = dist(wall.a, wall.b);
  if (L < 1) return null;
  const own = data.byLevel.get(wall.levelId);
  const exterior = own?.length ? (ctx.store.exteriorStretches(wall.levelId).get(wall.id) ?? []) : [];
  const lo = -wall.thickness;
  const hi = L + wall.thickness;
  // Runs of stretches under one rule, from end a to end b (past the mitred corners).
  const spans: { a: number; b: number; rule: WallRule }[] = [];
  for (const st of ctx.store.wallStretches(wall.levelId).get(wall.id) ?? [{ s0: 0, s1: L }]) {
    const rule: WallRule = exterior.some((x) => x.s0 < st.s1 - 1e-6 && x.s1 > st.s0 + 1e-6) ? 'exterior' : wall.roof?.knee ? 'knee' : null;
    const last = spans[spans.length - 1];
    if (last?.rule === rule) last.b = st.s1;
    else spans.push({ a: st.s0, b: st.s1, rule });
  }
  if (spans.every((sp) => !sp.rule)) return null;
  spans[0].a = lo;
  spans[spans.length - 1].b = hi;
  const u = scale(sub(wall.b, wall.a), 1 / L);
  const n = perp(u);
  const floor = ctx.store.elevation(wall.levelId);
  const flatTop = floor + wall.height;
  const below = ctx.store.levelBelow(wall.levelId);
  const cut = (rule: WallRule): boolean => rule === 'knee' || (rule === 'exterior' && data.clip.has(wall.id));
  const profiles = new Map<WallRule, WallProfilePoint[] | null>();
  const profileOf = (rule: WallRule): WallProfilePoint[] | null => {
    if (!rule) return null;
    if (profiles.has(rule)) return profiles.get(rule)!;
    // A Knee Wall with no roof on its own floor follows the roof over the floor below.
    const planes = rule === 'exterior' || own?.length ? own : below ? data.byLevel.get(below.id) : undefined;
    const pieces = planes?.length
      ? [
          ...envelopePieces(planes, add(wall.a, scale(n, wall.thickness / 2)), u, lo, hi, true),
          ...envelopePieces(planes, sub(wall.a, scale(n, wall.thickness / 2)), u, lo, hi, true),
        ]
      : [];
    const prof = pieces.length ? atLeast(envelope(pieces, lo, hi, flatTop), cut(rule) ? floor + 12 : flatTop) : null;
    profiles.set(rule, prof);
    return prof;
  };
  // A stretch whose top would rise less than 1" keeps the flat top, as a wall of its own would (judged past its ends too).
  const raised = (sp: { a: number; b: number; rule: WallRule }): WallProfilePoint[] | null => {
    const prof = profileOf(sp.rule);
    if (!prof || cut(sp.rule)) return prof;
    const a = sp.a > lo ? sp.a - wall.thickness : lo;
    const b = sp.b < hi ? sp.b + wall.thickness : hi;
    return profileBetween(prof, a, b).some((p) => p.y - flatTop > 1) ? prof : null;
  };
  if (spans.length === 1) return raised(spans[0]);
  // The stretches' tops joined, each stepping just past the T point it starts at.
  const out: WallProfilePoint[] = [];
  let any = false;
  spans.forEach((sp, i) => {
    const prof = raised(sp);
    const a = i ? sp.a + 0.01 : sp.a;
    any ||= !!prof;
    out.push(...(prof ? profileBetween(prof, a, sp.b) : [{ s: a, y: flatTop }, { s: sp.b, y: flatTop }]));
  });
  return any ? out : null;
}

/** Vertical gable infill on a plane's free top edge below other planes (Dutch gables). */
export function buildInfill(gb: GeoBuilder, line: RoofLine, others: RoofPlane[], mat: THREE.Material): void {
  const L = dist(line.a, line.b);
  if (L < 6) return;
  const u = scale(sub(line.b, line.a), 1 / L);
  const base = (line.ha + line.hb) / 2;
  const pieces = envelopePieces(others, line.a, u, 0, L, true, 0.1);
  const env = envelope(pieces, 0, L, null);
  // Keep the part above the base, with the crossing points interpolated.
  const top: WallProfilePoint[] = [];
  for (let i = 0; i < env.length; i++) {
    const p = env[i];
    const prev = env[i - 1];
    if (prev && (prev.y > base) !== (p.y > base) && Math.abs(p.y - prev.y) > 1e-9) {
      const t = (base - prev.y) / (p.y - prev.y);
      top.push({ s: prev.s + (p.s - prev.s) * t, y: base });
    }
    if (p.y > base) top.push(p);
  }
  if (top.length < 3 || top[top.length - 1].s - top[0].s < 6) return;
  const s0 = top[0].s;
  const s1 = top[top.length - 1].s;
  const outline: Vec2[] = [{ x: s0, y: base - 1 }, { x: s1, y: base - 1 }, ...[...top].reverse().map((p) => ({ x: p.s, y: p.y }))];
  gb.verticalSolid(mat, null, line.a, u, line.out, outline.reverse(), [], 3.5);
}

// ---------------------------------------------------------------------------
// The builder

export function buildRoofs(ctx: Build3DContext): void {
  const d = ctx.plan;
  const planes = (d.roofPlanes ?? []).filter((p) => p.outline.length >= 3 && Number.isFinite(p.baseHeight));
  if (!planes.length) return;
  const rs = roofSettings(d.settings);
  const { lines, kinds } = analyzeRoof(planes, wallSpans(ctx.store));
  const grade = gradeOf(d.settings);
  const refOf = (p: RoofPlane): MeshMeta['ref'] => (p.dormerId ? { type: 'dormer', id: p.dormerId } : { type: 'roofPlane', id: p.id });
  const settingsOf = new Map<RoofPlane, RoofSettings>(planes.map((p) => [p, planeSettings(rs, p)]));
  const slabs = new Map<RoofPlane, Slab>();
  planes.forEach((plane, i) => {
    const ps = settingsOf.get(plane)!;
    const slab = slabFor(plane, kinds[i], ps);
    slab.floor = returnFloor(plane, planes);
    slabs.set(plane, slab);
    const topKey = `${plane.id}:surface`;
    const soffitKey = `${plane.id}:soffit`;
    const fasciaKey = `${plane.id}:fascia`;
    const owner = plane.dormerId ?? plane.id;
    const mats: SlabMats = {
      top: ctx.mat(topKey, plane.material ?? roofingFor(rs, plane.pitch)),
      soffit: ctx.mat(`${owner}:soffit`, rs.soffitMaterial),
      fascia: ctx.mat(`${owner}:fascia`, rs.fasciaMaterial),
      topKey,
      soffitKey: plane.dormerId ? `${owner}:soffit` : soffitKey,
      fasciaKey: plane.dormerId ? `${owner}:fascia` : fasciaKey,
    };
    const gb = new GeoBuilder(true);
    buildSlab(gb, slab, mats, [...(plane.holes ?? [])]);
    const mesh = gb.mesh();
    if (mesh) {
      // The Specification dialog's preview looks at the plane from its downslope side, above it.
      if (!plane.dormerId) mesh.userData.previewDir = { x: -plane.up.x * 0.9 + plane.up.y * 0.35, y: plane.pitch < 0.5 ? 1.4 : 0.75 + plane.pitch / 24, z: -plane.up.y * 0.9 - plane.up.x * 0.35 };
      ctx.add(mesh, { layer: ROOF_LAYER, ref: refOf(plane), levelId: plane.levelId, keepUVs: true });
    }
    const trim = new GeoBuilder();
    const tails = ps.rafterTails && ps.soffit === 'sloped' && !plane.dormerId;
    buildFascia(trim, slab, mats.fascia, mats.fasciaKey, rs.fasciaHeight, { noEaves: tails, shadow: ps.shadowBoards ? rs.shadowBoardHeight : 0 });
    if (tails) buildRafterTails(trim, slab, mats.fascia, mats.fasciaKey, plane.rafterDepth ?? rs.rafterDepth, rs.rafterTailLength);
    const tm = trim.mesh();
    if (tm) ctx.add(tm, { layer: TRIM_LAYER, ref: refOf(plane), levelId: plane.levelId });
  });
  // Ridge and hip caps (on unless both planes turn them off).
  for (const line of lines) {
    if (line.kind !== 'ridge' && line.kind !== 'hip') continue;
    const A = line.planes[0];
    const B = line.planes[1];
    if (!settingsOf.get(A)?.ridgeCaps && (!B || !settingsOf.get(B)?.ridgeCaps)) continue;
    const gb = new GeoBuilder(true);
    buildRidgeCap(gb, line, ctx.mat(`${A.id}:surface`, A.material ?? roofingFor(rs, A.pitch)), `${A.id}:surface`);
    const mesh = gb.mesh();
    if (mesh) ctx.add(mesh, { layer: ROOF_LAYER, ref: refOf(A), levelId: A.levelId, keepUVs: true });
  }
  // Dutch gables and other free tops under higher planes.
  for (const line of lines) {
    if (line.kind !== 'top') continue;
    const A = line.planes[0];
    if (A.dormerId || A.returnOf) continue;
    const others = planes.filter((p) => p !== A && p.levelId === A.levelId && !p.dormerId && !p.returnOf);
    const gb = new GeoBuilder();
    buildInfill(gb, line, others, ctx.mat(null, exteriorMaterialId(ctx, A.levelId)));
    const mesh = gb.mesh();
    if (mesh) ctx.add(mesh, { layer: ROOF_LAYER, ref: refOf(A), levelId: A.levelId });
  }
  buildFriezes(ctx, planes, slabs, settingsOf, rs, refOf);
  // Gutters and downspouts (draining onto a lower roof where there is one).
  const landing = (p: Vec2, below: number): number | null => {
    let best: number | null = null;
    for (const q of planes) {
      if (!pointInPolygon(p, q.outline)) continue;
      const h = roofHeightAt(q, p);
      if (h < below && (best === null || h > best)) best = h;
    }
    return best;
  };
  const plateTop = (levelId: string): number => {
    const level = ctx.store.level(levelId);
    return (level ? level.elevation + level.height : 0) + roofRaise(rs);
  };
  /** Distance from p along dir to the outside face of the level's walls (within 20'), or null. */
  const wallGap = (p: Vec2, dir: Vec2, levelId: string): number | null => {
    let best: number | null = null;
    for (const poly of ctx.store.footprints(levelId)) {
      for (let i = 0; i < poly.length; i++) {
        const a = poly[i];
        const e = sub(poly[(i + 1) % poly.length], a);
        const den = cross(dir, e);
        if (Math.abs(den) < 1e-9) continue;
        const t = cross(sub(a, p), e) / den;
        const v = cross(sub(a, p), dir) / den;
        if (t > 0.01 && t < 240 && v >= -1e-6 && v <= 1 + 1e-6 && (best === null || t < best)) best = t;
      }
    }
    return best;
  };
  for (const run of gutterRuns(lines, plateTop, (p) => !!settingsOf.get(p)?.gutters)) {
    const P = run.planes[0];
    const key = `${P.id}:gutter`;
    const mat = ctx.mat(key, rs.gutterMaterial);
    const gb = new GeoBuilder();
    buildGutter(gb, run, mat, key, rs.gutterStyle);
    buildDownspouts(gb, run, mat, key, grade, landing, wallGap);
    const mesh = gb.mesh();
    if (mesh) ctx.add(mesh, { layer: TRIM_LAYER, ref: refOf(P), levelId: P.levelId });
  }
}

/** Frieze boards under the eaves (Build Roof > Frieze, per plane; a wall can leave it out with Include Frieze). */
function buildFriezes(
  ctx: Build3DContext,
  planes: RoofPlane[],
  slabs: Map<RoofPlane, Slab>,
  settingsOf: Map<RoofPlane, RoofSettings>,
  rs: RoofSettings,
  refOf: (p: RoofPlane) => MeshMeta['ref'],
): void {
  if (!planes.some((p) => settingsOf.get(p)?.frieze)) return;
  for (const level of ctx.plan.levels) {
    const mine = planes.filter((p) => p.levelId === level.id && !p.dormerId && !p.returnOf && settingsOf.get(p)?.frieze);
    if (!mine.length) continue;
    const walls = ctx.store.exteriorWalls(level.id);
    for (const poly0 of ctx.store.footprints(level.id)) {
      const poly = area2(poly0) < 0 ? [...poly0].reverse() : poly0;
      for (let i = 0; i < poly.length; i++) {
        const a = poly[i];
        const b = poly[(i + 1) % poly.length];
        const L = dist(a, b);
        if (L < 6) continue;
        const u = scale(sub(b, a), 1 / L);
        const inward = perp(u);
        const out = scale(inward, -1);
        const mid = scale(add(a, b), 0.5);
        const P = mine.find((p) => dot(p.up, inward) > 0.999 && Math.abs(dot(sub(mid, p.baseA), p.up)) < 0.75 && pointInPolygon(add(mid, scale(out, 2)), p.outline));
        if (!P) continue;
        const wall = walls.find((w) => {
          const wl = dist(w.a, w.b);
          if (wl < 1) return false;
          const wu = scale(sub(w.b, w.a), 1 / wl);
          if (Math.abs(cross(wu, u)) >= 0.03 || Math.abs(Math.abs(dot(sub(mid, w.a), perp(wu))) - w.thickness / 2) >= 1.5) return false;
          const sa = dot(sub(a, w.a), wu);
          const sb = dot(sub(b, w.a), wu);
          return Math.min(sa, sb) < wl + 1 && Math.max(sa, sb) > -1;
        });
        if (wall?.roof?.noFrieze) continue;
        const slab = slabs.get(P)!;
        const top = slab.under(add(mid, scale(out, 0.5)));
        const gb = new GeoBuilder();
        const key = `${P.id}:fascia`;
        buildFrieze(gb, a, b, out, top, rs.friezeHeight, ctx.mat(key, rs.fasciaMaterial), key);
        const mesh = gb.mesh();
        if (mesh) ctx.add(mesh, { layer: TRIM_LAYER, ref: refOf(P), levelId: P.levelId });
      }
    }
  }
}
