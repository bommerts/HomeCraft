// Wall Material Regions [M p.1085–1087]: an area on one side of a wall with
// its own material (a stone wainscot, a tiled shower wall, an accent panel).
// Chief draws them on the wall surface in camera and elevation views: with
// Build > Wall > Wall Material Region, click a wall surface in a 3D view to
// cover the whole surface (cut around doors and windows), or drag a
// rectangle on it. In plan view, clicking the side of a wall covers that
// side. A region shows in plan as a line along the wall face (layer "Wall
// Material Regions") and in 3D as a thin panel on the face; its material is
// set in its specification or with the Material Painter.
//
// Chief keeps a wall whole where another wall's end meets its middle (a T):
// the end of the wall teeing in covers that stretch of the face, so no
// region shows there, and a click fills the surface between the T's on that
// side, not the whole wall: the region stops at those T's and goes where
// they go. A wall split at its T's (older plans) gives the same regions.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { add, closestOnSegment, cross, dist, dot, lineIntersect, norm, perp, POINT_EPS, samePoint, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';
import {
  newId,
  registerNormalizer,
  registerWallEndSlideHook,
  registerWallMergeHook,
  registerWallReverseHook,
  registerWallSplitHook,
  wallLength,
  type Opening,
  type PlanData,
  type PlanStore,
  type Wall,
} from '../../core/model';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerFeature,
  registerLayer,
  registerPick3D,
  registerProps,
  registerTool,
  wallKindOf,
  type Build3DContext,
  type Field,
  type PropSection,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { takeReplacedRegions } from './anchors';
import { findWall } from './common';
import { wallHooks, type WallProfilePoint } from './index';
import { wallFrame } from './pieces';

export type RegionSide = 'left' | 'right';

export interface WallRegion {
  id: string;
  wallId: string;
  /** The wall face it is on: left or right of the wall's start-to-end direction. */
  side: RegionSide;
  /** Along the wall from its start (inches): the rectangle's ends, or where a full region's stops are (0 and the wall's length without them). */
  s0: number;
  s1: number;
  /** Heights above the wall's floor; ignored when `full`. */
  y0: number;
  y1: number;
  /** Covers the whole face, cut around doors and windows (Chief's single click). */
  full?: boolean;
  /**
   * Where a full region stops short of its wall's ends: from s0 and to s1.
   * A wall kept whole where others tee into it faces several rooms, and a
   * region over one room's part of it stops at the T's; without stops it
   * fills the face from end to end, whatever length the wall takes.
   */
  from?: RegionStop;
  to?: RegionStop;
}

/**
 * A full region's stop: at the T where end `end` of wall `stem` meets its
 * wall's middle, so it goes wherever that T goes (s0 or s1 says where it was
 * last); without them (or once that wall end has left the wall), at s0 or s1.
 */
export interface RegionStop {
  stem?: string;
  end?: 'a' | 'b';
}

declare module '../../core/model' {
  interface PlanData {
    /** Wall Material Regions (features/walls/regions.ts). */
    wallRegions?: WallRegion[];
  }
}

/** Material of a new region (Wall Material Region Defaults): ledgestone veneer. */
export const REGION_MATERIAL = 'stone-ledgestone';
/** The panel stands this far proud of the wall face (inches). */
const PROUD = 0.25;
const PLAN_COLOR = '#9a6a3a';
const TOOL = 'wall-material-region';

export const regionSurface = (id: string): string => `${id}:face`;

registerLayer({ id: 'wall-regions', name: 'Wall Material Regions', group: 'Architectural', order: 30.7, has3d: true });

// ---------------------------------------------------------------------------
// Geometry (pure)

/** A strip of a region between two points along the wall: flat bottom, top from topA (at sa) to topB (at sb). */
export interface RegionQuad {
  sa: number;
  sb: number;
  bottom: number;
  topA: number;
  topB: number;
}

/** Extent of a wall face along the wall (its mitred ends), measured from end a. */
export function faceRange(w: Wall, outline: WallOutline | undefined, side: RegionSide): [number, number] {
  const L = wallLength(w);
  if (!outline) return [0, L];
  const { u } = wallFrame(w);
  const p = side === 'left' ? [outline.aLeft, outline.bLeft] : [outline.aRight, outline.bRight];
  const s0 = dot(sub(p[0], w.a), u);
  const s1 = dot(sub(p[1], w.a), u);
  return s0 <= s1 ? [s0, s1] : [s1, s0];
}

/** Where another wall (end `stemEnd` of wall `stemId`) ends on a wall's middle (a T): at `s` along it, covering [lo, hi] of its face on `side`. */
export interface FaceTee {
  s: number;
  side: RegionSide;
  lo: number;
  hi: number;
  stemId: string;
  stemEnd: 'a' | 'b';
}

/**
 * The T's along a wall (PlanStore.teeStems), each with the stretch of the
 * face the wall teeing in covers: between its two faces, where they meet
 * this wall's face (as the corners of a wall split there are mitred).
 */
export function faceTees(store: Pick<PlanStore, 'teeStems' | 'wall'>, w: Wall): FaceTee[] {
  const list = store.teeStems(w.levelId).get(w.id);
  if (!list?.length) return [];
  const { u, n, h } = wallFrame(w);
  const out: FaceTee[] = [];
  for (const t of list) {
    const stem = store.wall(t.stemId);
    if (!stem) continue;
    const su = norm(sub(stem[t.stemEnd === 'a' ? 'b' : 'a'], t.p));
    const face = add(w.a, scale(n, (t.side === 'left' ? 1 : -1) * h));
    const at = (k: number): number | null => {
      const x = lineIntersect(add(t.p, scale(perp(su), k * t.half)), su, face, u);
      return x ? dot(sub(x, w.a), u) : null;
    };
    const p = at(1);
    const q = at(-1);
    if (p !== null && q !== null) out.push({ s: t.s, side: t.side, lo: Math.min(p, q), hi: Math.max(p, q), stemId: t.stemId, stemEnd: t.stemEnd });
  }
  return out;
}

/**
 * How far along its wall a full region reaches, from end a: from its `from`
 * stop (else from beyond end a) to its `to` stop (else beyond end b). A stop
 * at a T on the region's side takes in the end of the wall teeing in there
 * (cut away with the rest of it), as the face of a wall split there stops
 * where that wall's faces meet it; on the other side it is at the T.
 */
function fullReach(r: WallRegion, tees: FaceTee[]): [number, number] {
  const at = (k: 'from' | 'to'): number => {
    const stop = r[k];
    const t = stop?.stem ? tees.find((x) => x.stemId === stop.stem && x.stemEnd === stop.end) : undefined;
    if (!t) return k === 'from' ? r.s0 : r.s1;
    return t.side !== r.side ? t.s : k === 'from' ? t.lo : t.hi;
  };
  return [r.from ? at('from') : -Infinity, r.to ? at('to') : Infinity];
}

/**
 * The stretches of its wall's face a region covers, from end a: a
 * rectangle's run along the face, a full region's run between its stops
 * (the whole face without them), less where walls tee in on its side.
 */
export function regionSpans(w: Wall, r: WallRegion, outline: WallOutline | undefined, tees: FaceTee[] = []): [number, number][] {
  const [f0, f1] = faceRange(w, outline, r.side);
  const [lo, hi] = r.full ? fullReach(r, tees) : [Math.min(r.s0, r.s1), Math.max(r.s0, r.s1)];
  let spans: [number, number][] = [[Math.max(lo, f0), Math.min(hi, f1)]];
  for (const t of tees) {
    if (t.side !== r.side) continue;
    spans = spans.flatMap(([a, b]): [number, number][] => {
      if (t.hi <= a || t.lo >= b) return [[a, b]];
      return [
        [a, Math.min(b, t.lo)],
        [Math.max(a, t.hi), b],
      ];
    });
  }
  return spans.filter(([a, b]) => b - a >= 0.01);
}

/** Height of a piecewise-linear top profile (heights above the floor) at s. */
function profileAt(profile: WallProfilePoint[], s: number): number {
  if (s <= profile[0].s) return profile[0].y;
  for (let i = 1; i < profile.length; i++) {
    const p = profile[i - 1];
    const q = profile[i];
    if (s <= q.s) return q.s - p.s < 1e-9 ? q.y : p.y + ((q.y - p.y) * (s - p.s)) / (q.s - p.s);
  }
  return profile[profile.length - 1].y;
}

/**
 * The region split into quads: the face (or the region's rectangle) under
 * the wall's top, minus the doors and windows and the ends of the walls
 * teeing in on its side (`tees`, see faceTees). `profile` is the wall's top
 * as heights above its floor (null: flat at the wall's height).
 */
export function regionQuads(w: Wall, r: WallRegion, outline: WallOutline | undefined, openings: Opening[], profile: WallProfilePoint[] | null, tees: FaceTee[] = []): RegionQuad[] {
  return regionSpans(w, r, outline, tees).flatMap(([lo, hi]) => spanQuads(w, r, lo, hi, openings, profile));
}

/** A region's quads in a plan (its wall's outline, doors and windows and T's); `profile` as for regionQuads. */
export function regionQuadsIn(store: PlanStore, r: WallRegion, profile: WallProfilePoint[] | null = null): RegionQuad[] {
  const w = store.wall(r.wallId);
  return w ? regionQuads(w, r, store.outlines(w.levelId).get(w.id), store.openingsOn(w.levelId), profile, faceTees(store, w)) : [];
}

/** The quads of a region over one stretch [lo, hi] of its face. */
function spanQuads(w: Wall, r: WallRegion, lo: number, hi: number, openings: Opening[], profile: WallProfilePoint[] | null): RegionQuad[] {
  if (hi - lo < 0.01) return [];
  const yLo = r.full ? 0 : Math.max(0, Math.min(r.y0, r.y1));
  const cap = r.full ? Infinity : Math.max(r.y0, r.y1);
  const wallTop = (s: number): number => (profile && profile.length ? profileAt(profile, s) : w.height);
  const topAt = (s: number): number => Math.min(cap, wallTop(s));
  const L = wallLength(w);
  const holes = openings
    .filter((o) => o.wallId === w.id)
    .map((o) => ({ s0: Math.max(0, o.offset - o.width / 2), s1: Math.min(L, o.offset + o.width / 2), y0: o.sill, y1: o.sill + o.height }));
  const cuts = new Set<number>([lo, hi]);
  const within = (s: number): boolean => s > lo + 0.01 && s < hi - 0.01;
  for (const h of holes) for (const s of [h.s0, h.s1]) if (within(s)) cuts.add(s);
  if (profile) {
    for (let i = 0; i < profile.length; i++) {
      if (within(profile[i].s)) cuts.add(profile[i].s);
      const q = profile[i + 1];
      const p = profile[i];
      // Where a sloped top crosses the region's top edge.
      if (q && Number.isFinite(cap) && (p.y - cap) * (q.y - cap) < 0) {
        const s = p.s + ((cap - p.y) * (q.s - p.s)) / (q.y - p.y);
        if (within(s)) cuts.add(s);
      }
    }
  }
  const xs = [...cuts].sort((a, b) => a - b);
  const out: RegionQuad[] = [];
  for (let i = 0; i + 1 < xs.length; i++) {
    const sa = xs[i];
    const sb = xs[i + 1];
    if (sb - sa < 0.01) continue;
    const mid = (sa + sb) / 2;
    const tA = topAt(sa);
    const tB = topAt(sb);
    let cur = yLo;
    const gaps = holes.filter((h) => h.s0 <= mid && h.s1 >= mid).sort((p, q) => p.y0 - q.y0);
    for (const g of gaps) {
      const top = Math.min(g.y0, tA, tB);
      if (top - cur > 0.01) out.push({ sa, sb, bottom: cur, topA: top, topB: top });
      cur = Math.max(cur, g.y1);
    }
    if (Math.max(tA, tB) - cur > 0.01) out.push({ sa, sb, bottom: cur, topA: Math.max(cur, tA), topB: Math.max(cur, tB) });
  }
  return out;
}

/** Area of a region's quads in square inches. */
export function quadsArea(quads: RegionQuad[]): number {
  return quads.reduce((sum, q) => sum + (q.sb - q.sa) * ((q.topA + q.topB) / 2 - q.bottom), 0);
}

/** Thin panels on the wall face for the quads (world inches; X = plan x, Z = plan y). */
function panelGeometry(w: Wall, side: RegionSide, quads: RegionQuad[], elevation: number): THREE.BufferGeometry {
  const { u, n } = wallFrame(w);
  const sg = side === 'left' ? 1 : -1;
  const out = { x: n.x * sg, y: n.y * sg };
  const back = w.thickness / 2 + 0.02;
  const front = w.thickness / 2 + PROUD;
  const P = (s: number, y: number, d: number): THREE.Vector3 =>
    new THREE.Vector3(w.a.x + u.x * s + out.x * d, elevation + y, w.a.y + u.y * s + out.y * d);
  const pos: number[] = [];
  const e1 = new THREE.Vector3();
  const e2 = new THREE.Vector3();
  const tri = (a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, want: THREE.Vector3): void => {
    e1.subVectors(b, a);
    e2.subVectors(c, a);
    const flip = e1.cross(e2).dot(want) < 0;
    for (const p of flip ? [a, c, b] : [a, b, c]) pos.push(p.x, p.y, p.z);
  };
  const quad = (a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, d: THREE.Vector3, want: THREE.Vector3): void => {
    tri(a, b, c, want);
    tri(a, c, d, want);
  };
  const N = new THREE.Vector3(out.x, 0, out.y);
  const U = new THREE.Vector3(u.x, 0, u.y);
  const up = new THREE.Vector3(0, 1, 0);
  for (const q of quads) {
    const f = [P(q.sa, q.bottom, front), P(q.sb, q.bottom, front), P(q.sb, q.topB, front), P(q.sa, q.topA, front)];
    const b = [P(q.sa, q.bottom, back), P(q.sb, q.bottom, back), P(q.sb, q.topB, back), P(q.sa, q.topA, back)];
    quad(f[0], f[1], f[2], f[3], N);
    quad(b[0], b[1], f[1], f[0], up.clone().negate());
    quad(f[3], f[2], b[2], b[3], up);
    quad(b[0], f[0], f[3], b[3], U.clone().negate());
    quad(f[1], b[1], b[2], f[2], U);
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  return geo;
}

// ---------------------------------------------------------------------------
// Data helpers

export function regionsOf(d: Pick<PlanData, 'wallRegions'>): WallRegion[] {
  return d.wallRegions ?? [];
}

function findRegion(d: Pick<PlanData, 'wallRegions'>, id: string): WallRegion | undefined {
  return d.wallRegions?.find((r) => r.id === id);
}

/** Add a region inside a commit; returns its id. */
export function addRegion(d: PlanData, r: Omit<WallRegion, 'id'>): string {
  const id = newId('mr');
  (d.wallRegions ??= []).push({ id, ...r });
  return id;
}

function removeRegion(d: PlanData, id: string): void {
  if (!d.wallRegions) return;
  d.wallRegions = d.wallRegions.filter((r) => r.id !== id);
  delete d.materials[regionSurface(id)];
}

/** The wall carrying wall w's line on from its end `end`: joined there, in line and as thick (a piece of the same wall split where others tee in). */
function carriesOn(d: PlanData, w: Wall, end: 'a' | 'b'): Wall | undefined {
  const p = w[end];
  const u = scale(wallFrame(w).u, end === 'b' ? 1 : -1);
  const on = d.walls.filter((o) => {
    if (o === w || o.levelId !== w.levelId || o.curve || Math.abs(o.thickness - w.thickness) > 0.01) return false;
    const far = dist(o.a, p) < 0.5 ? o.b : dist(o.b, p) < 0.5 ? o.a : null;
    if (!far || dist(far, p) < 1e-6) return false;
    const v = norm(sub(far, p));
    return dot(u, v) > 0.99999;
  });
  return on.length === 1 ? on[0] : undefined;
}

/**
 * Rectangles an edit left reaching past an end of their wall where the next
 * piece of the same wall carries on (a wall split where others tee into it,
 * whose joint slid along it): the part beyond goes onto that piece, joining
 * a rectangle there that it touches (same face, material and heights), so
 * they stay where they were, as on the one wall Chief keeps.
 */
function passOn(d: PlanData, ids: Set<string>): void {
  const queue = (d.wallRegions ?? []).filter((r) => ids.has(r.id) && !r.full);
  for (let k = 0; k < queue.length && k < 1000; k++) {
    const r = queue[k];
    const w = d.walls.find((x) => x.id === r.wallId);
    if (!w) continue;
    const L = wallLength(w);
    for (const end of ['a', 'b'] as const) {
      const lo = Math.min(r.s0, r.s1);
      const hi = Math.max(r.s0, r.s1);
      const over = end === 'a' ? -lo : hi - L;
      if (over <= 0.01 || hi - lo < 0.01) continue;
      const o = carriesOn(d, w, end);
      if (!o) continue;
      // How far past the end, measured along o (which runs on from it either way round).
      const forward = dist(o.a, w[end]) < 0.5;
      const Lo = wallLength(o);
      const onO = (t: number): number => Math.round((forward ? t : Lo - t) * 1000) / 1000;
      const [t0, t1] = end === 'b' ? [Math.max(0, lo - L), hi - L] : [Math.max(0, -hi), -lo];
      const a = Math.min(onO(t0), onO(t1));
      const b = Math.max(onO(t0), onO(t1));
      const side: RegionSide = forward === (end === 'b') ? r.side : r.side === 'left' ? 'right' : 'left';
      if (end === 'b') Object.assign(r, { s0: lo, s1: Math.min(hi, L) });
      else Object.assign(r, { s0: Math.max(lo, 0), s1: hi });
      const material = d.materials[regionSurface(r.id)];
      const y = [Math.min(r.y0, r.y1), Math.max(r.y0, r.y1)];
      const touching = (d.wallRegions ?? []).find(
        (x) =>
          x !== r &&
          x.wallId === o.id &&
          !x.full &&
          x.side === side &&
          d.materials[regionSurface(x.id)] === material &&
          Math.abs(Math.min(x.y0, x.y1) - y[0]) < 0.01 &&
          Math.abs(Math.max(x.y0, x.y1) - y[1]) < 0.01 &&
          Math.min(x.s0, x.s1) <= b + 0.01 &&
          Math.max(x.s0, x.s1) >= a - 0.01,
      );
      if (touching) Object.assign(touching, { s0: Math.min(a, touching.s0, touching.s1), s1: Math.max(b, touching.s0, touching.s1) });
      const next = touching ?? { ...r, id: newId('mr'), wallId: o.id, side, s0: a, s1: b };
      if (!touching) {
        d.wallRegions!.push(next);
        if (material) d.materials[regionSurface(next.id)] = material;
      }
      queue.push(next);
    }
  }
}

const round3 = (x: number): number => Math.round(x * 1000) / 1000;

/** A T on a wall's middle (PlanStore.teeStems, found in the plan's walls): end `stemEnd` of wall `stemId` meets it at `s`. */
interface PlanTee {
  s: number;
  side: RegionSide;
  stemId: string;
  stemEnd: 'a' | 'b';
}

/** The T's on wall w's middle, from the walls of plan d (inside a commit, where the store's are not up to date). */
function teesOn(d: PlanData, w: Wall): PlanTee[] {
  const L = wallLength(w);
  if (L < 3 * POINT_EPS) return [];
  const { u } = wallFrame(w);
  const out: PlanTee[] = [];
  for (const o of d.walls) {
    if (o === w || o.levelId !== w.levelId) continue;
    for (const end of ['a', 'b'] as const) {
      const p = o[end];
      const s = dot(sub(p, w.a), u);
      if (s <= POINT_EPS || s >= L - POINT_EPS || Math.abs(cross(u, sub(p, w.a))) >= POINT_EPS) continue;
      // A wall lying along this one overlaps it rather than meeting it.
      const c = cross(u, norm(sub(o[end === 'a' ? 'b' : 'a'], p)));
      if (Math.abs(c) >= 1e-6) out.push({ s, side: c > 0 ? 'left' : 'right', stemId: o.id, stemEnd: end });
    }
  }
  return out;
}

/** Where a stop's T is along wall w's line (from its end a), from the wall end that meets it; `s` when it has none, or that end is off the line. */
function stopAlong(d: PlanData, w: Wall, stop: RegionStop, s: number): number {
  const stem = stop.stem ? d.walls.find((x) => x.id === stop.stem) : undefined;
  if (!stem) return s;
  const p = stem[stop.end === 'b' ? 'b' : 'a'];
  const { u } = wallFrame(w);
  return Math.abs(cross(u, sub(p, w.a))) < POINT_EPS ? dot(sub(p, w.a), u) : s;
}

/**
 * A full region's stops as the plan's walls are now: each at its T (or, when
 * it has none or that wall end has left the wall, at a T at its distance, a
 * wall teeing in on the region's side first: where a wall was merged back
 * whole), and none where the region reaches its wall's end (it fills on to
 * it). s0 and s1 are 0 and the wall's length without stops. False when the
 * region is left nothing to fill.
 */
function settleStops(d: PlanData, walls: Map<string, Wall>, w: Wall, r: WallRegion): boolean {
  const L = wallLength(w);
  let tees: PlanTee[] | null = null;
  for (const k of ['from', 'to'] as const) {
    const stop = r[k];
    if (!stop) continue;
    const sk = k === 'from' ? 's0' : 's1';
    const stem = stop.stem ? walls.get(stop.stem) : undefined;
    // That wall end at this wall's end now (the wall split at the T): the region fills on to it.
    if (stem && samePoint(stem[stop.end === 'b' ? 'b' : 'a'], k === 'from' ? w.a : w.b)) {
      delete r[k];
      continue;
    }
    tees ??= teesOn(d, w);
    const t =
      tees.find((x) => x.stemId === stop.stem && x.stemEnd === stop.end) ??
      tees.filter((x) => Math.abs(x.s - r[sk]) < 0.01).sort((m, n) => Number(n.side === r.side) - Number(m.side === r.side))[0];
    if (t) {
      r[sk] = round3(t.s);
      r[k] = { stem: t.stemId, end: t.stemEnd };
    } else if (stop.stem) r[k] = {};
    if (k === 'from' ? r.s0 <= 0.01 : r.s1 >= L - 0.01) delete r[k];
  }
  if (!r.from) r.s0 = 0;
  if (!r.to) r.s1 = round3(L);
  return r.s1 - r.s0 >= 0.5;
}

/** A rectangle kept within its wall's length (and as far past an end as its corner reaches); false when nothing is left. */
function clampRect(w: Wall, r: WallRegion): boolean {
  const L = wallLength(w);
  const reach = w.thickness;
  const a = Math.max(-reach, Math.min(r.s0, r.s1));
  const b = Math.min(L + reach, Math.max(r.s0, r.s1));
  if (b - a < 0.5 || Math.abs(r.y1 - r.y0) < 0.5) return false;
  if (a !== r.s0 || b !== r.s1) {
    r.s0 = a;
    r.s1 = b;
  }
  return true;
}

// Regions follow their walls: gone with the wall, rectangles kept within its length, full regions at their T's.
registerNormalizer((d) => {
  const moved = takeReplacedRegions(d);
  if (!d.wallRegions?.length) return;
  if (moved.size) passOn(d, moved);
  const walls = new Map(d.walls.map((w) => [w.id, w]));
  const keep: WallRegion[] = [];
  for (const r of d.wallRegions) {
    const w = walls.get(r.wallId);
    if (w && (r.full ? settleStops(d, walls, w, r) : clampRect(w, r))) keep.push(r);
    else delete d.materials[regionSurface(r.id)];
  }
  if (keep.length !== d.wallRegions.length) d.wallRegions = keep;
});

// A T stem's end a slid with the wall it tees into: its regions stay where they are, as its doors and windows do (a
// full region fills on to its wall's ends or its T's: only where its stops were last moves).
registerWallEndSlideHook((d, wallId, shift) => {
  for (const r of d.wallRegions ?? []) {
    if (r.wallId !== wallId) continue;
    if (!r.full || r.from) r.s0 = round3(r.s0 + shift);
    if (!r.full || r.to) r.s1 = round3(r.s1 + shift);
  }
});

// Add Break (or a wall drawn onto this one) divides a wall: each piece gets the part of a region on it (a copy, with the
// same material, on every piece after the first), so the regions stay where they were. A full region's part stops
// where the region did and fills on to the piece's ends elsewhere.
registerWallSplitHook((d, oldId, pieces) => {
  const regions = (d.wallRegions ?? []).filter((r) => r.wallId === oldId);
  // The first piece keeps the old wall's end a and line.
  const line = d.walls.find((x) => x.id === oldId);
  if (!regions.length || !line) return;
  for (const r of regions) {
    const lo = !r.full ? Math.min(r.s0, r.s1) : r.from ? stopAlong(d, line, r.from, r.s0) : -Infinity;
    const hi = !r.full ? Math.max(r.s0, r.s1) : r.to ? stopAlong(d, line, r.to, r.s1) : Infinity;
    const { from, to } = r;
    let first = true;
    pieces.forEach((p, i) => {
      // Past the old wall's ends (its mitred corners) belongs to its first and last pieces.
      const a = Math.max(lo, i === 0 ? -Infinity : p.s0);
      const b = Math.min(hi, i === pieces.length - 1 ? Infinity : p.s1);
      if (b - a < 0.5) return;
      const part = r.full ? { s0: lo > p.s0 + 0.01 ? round3(lo - p.s0) : 0, s1: round3((hi < p.s1 - 0.01 ? hi : p.s1) - p.s0) } : { s0: round3(a - p.s0), s1: round3(b - p.s0) };
      const x = first ? r : { ...r, id: newId('mr') };
      Object.assign(x, { wallId: p.id }, part);
      delete x.from;
      delete x.to;
      if (r.full && from && lo > p.s0 + 0.01) x.from = from;
      if (r.full && to && hi < p.s1 - 0.01) x.to = to;
      if (first) {
        first = false;
        return;
      }
      d.wallRegions!.push(x);
      const m = d.materials[regionSurface(r.id)];
      if (m) d.materials[regionSurface(x.id)] = m;
    });
  }
});

// Collinear walls merged (Auto Merge Collinear Walls): the regions of the dropped wall go on the kept one, as far along
// as it started, so every region stays where it was. A full region stops where its own wall ended: one on the kept wall
// up to the old joint, one on the dropped wall from it (a T there ties the stop to the wall teeing in; at a plain joint
// the two meet there), so neither grows over the other's part.
registerWallMergeHook((d, m) => {
  for (const r of d.wallRegions ?? []) {
    if (r.wallId === m.kept.id) {
      if (r.full && !r.to) {
        r.to = {};
        r.s1 = round3(m.shift);
      }
      continue;
    }
    if (r.wallId !== m.droppedId) continue;
    r.wallId = m.kept.id;
    if (!r.full) {
      r.s0 = round3(r.s0 + m.shift);
      r.s1 = round3(r.s1 + m.shift);
      continue;
    }
    r.s0 = round3((r.from ? r.s0 : 0) + m.shift);
    r.s1 = round3(r.s1 + m.shift);
    if (!r.from) r.from = {};
  }
});

// A wall turned around (Auto Merge Collinear Walls, for walls drawn toward each other): its regions stay where they
// are, on the face named the other way, measured from its other end, a full region's stops swapped.
registerWallReverseHook((d, w, L) => {
  for (const r of d.wallRegions ?? []) {
    if (r.wallId !== w.id) continue;
    r.side = r.side === 'left' ? 'right' : 'left';
    [r.s0, r.s1] = [round3(L - r.s1), round3(L - r.s0)];
    const { from, to } = r;
    delete r.from;
    delete r.to;
    if (to) r.from = to;
    if (from) r.to = from;
  }
});

/**
 * What a wall face looks onto at `s` along the wall: the room on that side
 * of the wall's stretch there (a wall kept whole where others tee in faces
 * several rooms), or the outside.
 */
function faceLabel(app: App, w: Wall, side: RegionSide, s: number): string {
  const list = app.store.wallStretches(w.levelId).get(w.id) ?? [];
  const st = list.find((x) => s <= x.s1 + 1e-6) ?? list[list.length - 1];
  const room = st ? (side === 'left' ? st.left : st.right) : null;
  return room ? `Facing ${room.tag?.name?.trim() || 'the room'}` : 'Facing outside';
}

/** Where along its wall a region is: the middle of what it covers (of its span when it covers nothing). */
function regionMiddle(store: PlanStore, w: Wall, r: WallRegion): number {
  const spans = regionSpans(w, r, store.outlines(w.levelId).get(w.id), faceTees(store, w));
  return spans.length ? (spans[0][0] + spans[spans.length - 1][1]) / 2 : (r.s0 + r.s1) / 2;
}

// ---------------------------------------------------------------------------
// Plan view: a line along the wall face

registerDrawer({
  id: 'wall-regions',
  order: 33,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const regions = regionsOf(app.store.data);
    if (!regions.length) return;
    const outlines = app.store.outlines(level.id);
    const px = 2.5 / Math.max(opts.zoom || 1, 0.01);
    for (const r of regions) {
      const w = app.store.wall(r.wallId);
      if (!w || w.levelId !== level.id) continue;
      const { u, n } = wallFrame(w);
      const off = scale(n, (r.side === 'left' ? 1 : -1) * (w.thickness / 2 + px));
      for (const [sa, sb] of regionSpans(w, r, outlines.get(w.id), faceTees(app.store, w))) {
        const a = add(add(w.a, scale(u, sa)), off);
        const b = add(add(w.a, scale(u, sb)), off);
        d.with({ layer: 'wall-regions', ref: { type: 'wall-region', id: r.id }, pick: 2 }, () => d.line(a, b, { color: PLAN_COLOR, width: 3 }));
      }
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

/** The wall's top as heights above its floor, from the wall hooks (gables, raked tops), or null when flat. */
function topProfile(ctx: Build3DContext, w: Wall, elevation: number): WallProfilePoint[] | null {
  for (const h of wallHooks.topProfile) {
    try {
      const p = h(ctx, w);
      if (p && p.length) return [...p].sort((a, b) => a.s - b.s).map((q) => ({ s: q.s, y: q.y - elevation }));
    } catch (err) {
      console.error('Wall hook failed', err);
    }
  }
  return null;
}

registerBuilder3D({
  id: 'wall-regions',
  order: 11,
  build(ctx) {
    const regions = regionsOf(ctx.plan);
    if (!regions.length) return;
    const openingsByWall = new Map<string, Opening[]>();
    for (const o of ctx.plan.openings) {
      let list = openingsByWall.get(o.wallId);
      if (!list) openingsByWall.set(o.wallId, (list = []));
      list.push(o);
    }
    const teesByWall = new Map<string, FaceTee[]>();
    const profileByWall = new Map<string, WallProfilePoint[] | null>();
    for (const r of regions) {
      const w = ctx.store.wall(r.wallId);
      const level = w && ctx.store.level(w.levelId);
      if (!w || !level || !canCarry(w)) continue;
      const E = level.elevation;
      let tees = teesByWall.get(w.id);
      if (!tees) teesByWall.set(w.id, (tees = faceTees(ctx.store, w)));
      let profile = profileByWall.get(w.id);
      if (profile === undefined) profileByWall.set(w.id, (profile = topProfile(ctx, w, E)));
      const quads = regionQuads(w, r, ctx.store.outlines(w.levelId).get(w.id), openingsByWall.get(w.id) ?? [], profile, tees);
      if (!quads.length) continue;
      const mesh = new THREE.Mesh(panelGeometry(w, r.side, quads, E), ctx.mat(regionSurface(r.id), REGION_MATERIAL));
      ctx.add(mesh, { layer: 'wall-regions', ref: { type: 'wall-region', id: r.id }, levelId: level.id, surface: regionSurface(r.id) });
    }
  },
});

// ---------------------------------------------------------------------------
// Entity and specification

registerEntityType({
  id: 'wall-region',
  title: () => 'Wall Material Region',
  exists: (app, id) => !!findRegion(app.store.data, id),
  levelOf: (app, id) => {
    const r = findRegion(app.store.data, id);
    return r ? app.store.wall(r.wallId)?.levelId : undefined;
  },
  remove: (d, id) => removeRegion(d, id),
  // Slides along its wall.
  translate(d, id, delta) {
    const r = findRegion(d, id);
    const w = r && findWall(d, r.wallId);
    if (!r || !w || r.full) return;
    const ds = dot(delta, wallFrame(w).u);
    r.s0 = Math.round((r.s0 + ds) * 1000) / 1000;
    r.s1 = Math.round((r.s1 + ds) * 1000) / 1000;
  },
  layerOf: () => 'wall-regions',
});

function editRegion(app: App, id: string, fn: (r: WallRegion, w: Wall) => void): void {
  app.store.commit((d) => {
    const r = findRegion(d, id);
    const w = r && findWall(d, r.wallId);
    if (r && w) fn(r, w);
  });
}

registerProps({
  id: 'wall-region',
  type: 'wall-region',
  order: 0,
  sections(app, ref) {
    const d = app.store.data;
    const r = findRegion(d, ref.id);
    const w = r && app.store.wall(r.wallId);
    if (!r || !w) return null;
    const id = r.id;
    const outline = app.store.outlines(w.levelId).get(w.id);
    const spans = regionSpans(w, r, outline, faceTees(app.store, w));
    // What it covers now, from end to end (the whole face when it covers nothing).
    const [f0, f1] = spans.length ? [spans[0][0], spans[spans.length - 1][1]] : faceRange(w, outline, r.side);
    const mid = regionMiddle(app.store, w, r);
    const fill = fullSpan(app.store, w, r.side, mid);
    const area = quadsArea(regionQuadsIn(app.store, r));
    const general: Field[] = [
      {
        kind: 'material',
        label: 'Material',
        value: d.materials[regionSurface(id)] ?? REGION_MATERIAL,
        set: (m) =>
          app.store.commit((dd) => {
            if (m && m !== REGION_MATERIAL) dd.materials[regionSurface(id)] = m;
            else delete dd.materials[regionSurface(id)];
          }),
      },
      {
        kind: 'select',
        label: 'Wall surface',
        value: r.side,
        options: (['left', 'right'] as const).map((s) => ({ value: s, label: faceLabel(app, w, s, mid) })),
        set: (v) => editRegion(app, id, (x) => (x.side = v === 'right' ? 'right' : 'left')),
      },
      {
        kind: 'checkbox',
        label: 'Fill the wall surface (cut around doors and windows)',
        value: !!r.full,
        set: (on) =>
          editRegion(app, id, (x, xw) => {
            if (on) Object.assign(x, { full: true }, fill);
            else {
              delete x.full;
              delete x.from;
              delete x.to;
              // Start from the surface it filled as a rectangle.
              x.s0 = f0;
              x.s1 = f1;
              x.y0 = 0;
              x.y1 = xw.height;
            }
          }),
      },
    ];
    const onWall: Field = {
      kind: 'info',
      label: 'Wall',
      value: `${formatLength(wallLength(w))} long${w.levelId === app.levelId ? '' : `, on ${app.store.level(w.levelId)?.name ?? 'another floor'}`}`,
    };
    general.push(onWall, { kind: 'button', label: 'Delete region', danger: true, run: () => app.editor.deleteSelection() });
    const polyline: Field[] = [];
    if (!r.full) {
      const lo = Math.min(r.s0, r.s1);
      const width = Math.abs(r.s1 - r.s0);
      polyline.push(
        // Start moves the region along the wall; Width, Bottom and Top move one edge.
        { kind: 'length', label: 'Start (from wall start)', value: lo, set: (v) => editRegion(app, id, (x) => ((x.s0 = v), (x.s1 = v + width))) },
        { kind: 'length', label: 'Width', value: width, min: 1, set: (v) => editRegion(app, id, (x) => (x.s1 = Math.min(x.s0, x.s1) + v)) },
        { kind: 'length', label: 'Bottom (above floor)', value: Math.min(r.y0, r.y1), min: 0, set: (v) => editRegion(app, id, (x) => ((x.y1 = Math.max(x.y0, x.y1, v + 1)), (x.y0 = v))) },
        { kind: 'length', label: 'Top (above floor)', value: Math.max(r.y0, r.y1), min: 1, set: (v) => editRegion(app, id, (x) => ((x.y0 = Math.min(x.y0, x.y1, v - 1)), (x.y1 = v))) },
      );
    } else polyline.push({ kind: 'info', label: 'Shape', value: 'The whole wall surface, cut around doors and windows' });
    polyline.push({ kind: 'info', label: 'Area', value: `${Math.round((area / 144) * 10) / 10} sq ft` });
    const sections: PropSection[] = [
      { title: 'Wall Material Region', order: 0, panel: 'General', fields: general },
      // Chief's Polyline panel: the region's shape and area.
      { title: 'Region', order: 1, panel: 'Polyline', fields: polyline },
    ];
    return sections;
  },
});

// ---------------------------------------------------------------------------
// The tool

/** The wall face under a plan point on the current floor (within the wall's thickness and a few pixels). */
function faceAt(app: App, p: Vec2): { wall: Wall; side: RegionSide; s: number } | null {
  const px = 4 / Math.max(app.editor.zoom, 0.01);
  let best: { wall: Wall; side: RegionSide; s: number } | null = null;
  let bestD = Infinity;
  for (const w of app.store.wallsOn(app.levelId)) {
    if (!canCarry(w) || dist(w.a, w.b) < 1e-6) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d > w.thickness / 2 + px || c.d >= bestD) continue;
    bestD = c.d;
    best = { wall: w, side: dot(sub(p, c.point), wallFrame(w).n) >= 0 ? 'left' : 'right', s: c.t * dist(w.a, w.b) };
  }
  return best;
}

/**
 * The surface of a wall face around `s` along the wall, as a full region's
 * reach: between the walls teeing in on that side nearest it (stops at
 * their T's), or the wall's ends.
 */
export function fullSpan(store: Pick<PlanStore, 'teeStems' | 'wall'>, w: Wall, side: RegionSide, s: number): Pick<WallRegion, 's0' | 's1' | 'from' | 'to'> {
  let lo: FaceTee | null = null;
  let hi: FaceTee | null = null;
  for (const t of faceTees(store, w)) {
    if (t.side !== side) continue;
    if (t.s <= s) lo = lo && lo.s >= t.s ? lo : t;
    else hi = hi && hi.s <= t.s ? hi : t;
  }
  const out: Pick<WallRegion, 's0' | 's1' | 'from' | 'to'> = { s0: lo ? round3(lo.s) : 0, s1: round3(hi ? hi.s : wallLength(w)) };
  if (lo) out.from = { stem: lo.stemId, end: lo.stemEnd };
  if (hi) out.to = { stem: hi.stemId, end: hi.stemEnd };
  return out;
}

/** Chief's single click at `s` along a wall: a region over that wall surface (see fullSpan), cut around doors and windows. */
function addFull(app: App, w: Wall, side: RegionSide, s: number): void {
  const tees = faceTees(app.store, w);
  const had = regionsOf(app.store.data).find((r) => {
    if (!r.full || r.wallId !== w.id || r.side !== side) return false;
    const [lo, hi] = fullReach(r, tees);
    return lo <= s && s <= hi;
  });
  if (had) {
    app.select([{ type: 'wall-region', id: had.id }]);
    app.ui.toast('That wall surface already has a Wall Material Region.');
    return;
  }
  const span = fullSpan(app.store, w, side, s);
  app.store.commit((d) => void addRegion(d, { wallId: w.id, side, ...span, y0: 0, y1: w.height, full: true }));
  app.ui.toast(`Wall Material Region added (${faceLabel(app, w, side, s).toLowerCase()}).`, 'success');
}

/** Walls that can carry a region: standard (layered) walls and foundation walls. */
function canCarry(w: Wall): boolean {
  const k = wallKindOf(w);
  return w.kind === 'foundation' || (!k.build3d && !k.draw2d);
}

registerTool({
  id: TOOL,
  label: 'Wall Material Region',
  group: 'walls',
  menu: 'Build/Walls',
  order: 51,
  // Chief draws Wall Material Regions in camera and elevation views.
  views: ['plan', '3d'],
  description: 'Covers part of a wall surface with another material: in a 3D view click a wall surface (the whole surface) or drag a rectangle on it; in plan view click the side of a wall.',
  icon: '<svg viewBox="0 0 16 16"><rect x="1.5" y="2.5" width="13" height="11" fill="none" stroke="currentColor"/><rect x="3.5" y="7" width="9" height="5" fill="currentColor" opacity=".55"/></svg>',
  hint: () => 'Wall Material Region: in a 3D or elevation view click a wall surface to cover it, or drag a rectangle on it; in plan view click the side of a wall. Esc stops.',
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const hit = faceAt(app, e.p);
    if (!hit) {
      app.ui.toast('Click the side of a wall (or draw on a wall surface in a 3D view).');
      return;
    }
    addFull(app, hit.wall, hit.side, hit.s);
  },
  keyDown(app, e) {
    if (e.key !== 'Escape') return false;
    app.setTool('select');
    return true;
  },
});

// 3D views: the tool's clicks never select (the pointer handlers below draw instead).
registerPick3D({
  id: 'walls.material-region',
  pick: (app) => app.tool === TOOL,
});

/** The wall face of a 3D hit: the wall and side (null for wall ends, tops and anything else). */
function hitFace(app: App, hit: THREE.Intersection): { wall: Wall; side: RegionSide } | null {
  const meta = hit.object.userData as { ref?: { type: string; id: string }; surfaces?: (string | null)[]; surface?: string };
  if (meta.ref?.type === 'wall-region') {
    // Drawing over a region: the wall face it is on.
    const r = findRegion(app.store.data, meta.ref.id);
    const w = r && app.store.wall(r.wallId);
    return r && w ? { wall: w, side: r.side } : null;
  }
  if (meta.ref?.type !== 'wall') return null;
  const w = app.store.wall(meta.ref.id);
  if (!w || !canCarry(w)) return null;
  const surface = meta.surfaces?.[hit.face?.materialIndex ?? 0] ?? meta.surface ?? '';
  if (surface.endsWith(':left')) return { wall: w, side: 'left' };
  if (surface.endsWith(':right')) return { wall: w, side: 'right' };
  return null;
}

/**
 * The wall face under the pointer. A door or window counts as the face of
 * the wall it is in (the side looking at the camera): a region drawn over it
 * is cut around it.
 */
function faceUnder(app: App, hits: THREE.Intersection[], dir: THREE.Vector3): { wall: Wall; side: RegionSide; point: THREE.Vector3 } | null {
  const h = hits[0];
  if (!h) return null;
  const ref = (h.object.userData as { ref?: { type: string; id: string } }).ref;
  if (ref?.type === 'opening') {
    const o = app.store.opening(ref.id);
    const w = o && app.store.wall(o.wallId);
    if (!w || !canCarry(w)) return null;
    const { n } = wallFrame(w);
    return { wall: w, side: n.x * dir.x + n.y * dir.z < 0 ? 'left' : 'right', point: h.point };
  }
  const face = hitFace(app, h);
  return face ? { ...face, point: h.point } : null;
}

/**
 * The walls a rectangle from p0 to p1 along `wall`'s `side` face covers: the
 * wall itself and the collinear walls of the same thickness that continue
 * it on its floor, each with its own side and range along it.
 */
export function rectSpan(d: PlanData, wall: Wall, side: RegionSide, p0: Vec2, p1: Vec2): { wall: Wall; side: RegionSide; s0: number; s1: number }[] {
  const { u, n } = wallFrame(wall);
  const N = scale(n, side === 'left' ? 1 : -1);
  // On the same line: parallel, no offset, same thickness.
  const line = d.walls.filter((w) => {
    if (w.levelId !== wall.levelId || !canCarry(w) || Math.abs(w.thickness - wall.thickness) > 0.01) return false;
    return Math.abs(Math.abs(dot(wallFrame(w).u, u)) - 1) < 1e-4 && Math.abs(dot(sub(w.a, wall.a), n)) < 0.5;
  });
  const continued = (w: Wall, p: Vec2): boolean => line.some((o) => o.id !== w.id && (dist(o.a, p) < 0.01 || dist(o.b, p) < 0.01));
  const out: { wall: Wall; side: RegionSide; s0: number; s1: number }[] = [];
  for (const w of line) {
    const f = wallFrame(w);
    const ws: RegionSide = dot(f.n, N) > 0 ? 'left' : 'right';
    const a = dot(sub(p0, w.a), f.u);
    const b = dot(sub(p1, w.a), f.u);
    const L = wallLength(w);
    // Past a free end only as far as its corner (the face's mitre); where the line continues, the next wall takes over.
    const lo = Math.max(Math.min(a, b), continued(w, w.a) ? 0 : -w.thickness);
    const hi = Math.min(Math.max(a, b), continued(w, w.b) ? L : L + w.thickness);
    if (hi - lo >= 1) out.push({ wall: w, side: ws, s0: lo, s1: hi });
  }
  return out;
}

/** Click a wall surface in 3D to cover it; drag a rectangle on it to cover that part. */
function init3D(app: App): void {
  const view = app.view3d;
  const el = view?.renderer?.domElement;
  if (!el) return;
  const ray = new THREE.Raycaster();
  const ndc = new THREE.Vector2();
  const visible = (o: THREE.Object3D): boolean => {
    for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
    return true;
  };
  const aim = (e: PointerEvent): void => {
    const r = el.getBoundingClientRect();
    ndc.set(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(ndc, view.camera);
  };
  /** A press with the tool that missed every wall face (a click there explains the tool). */
  let missed: { x: number; y: number } | null = null;
  let drag: { wall: Wall; side: RegionSide; plane: THREE.Plane; start: { s: number; y: number }; cur: { s: number; y: number }; x: number; y: number; E: number } | null = null;
  const preview = new THREE.Mesh(
    new THREE.BufferGeometry(),
    new THREE.MeshBasicMaterial({ color: 0x2f7de1, transparent: true, opacity: 0.35, depthTest: false, side: THREE.DoubleSide }),
  );
  preview.renderOrder = 999;
  const at = (e: PointerEvent): { s: number; y: number } | null => {
    if (!drag) return null;
    aim(e);
    const p = ray.ray.intersectPlane(drag.plane, new THREE.Vector3());
    if (!p) return null;
    const { u } = wallFrame(drag.wall);
    return { s: dot(sub({ x: p.x, y: p.z }, drag.wall.a), u), y: p.y - drag.E };
  };
  const showPreview = (): void => {
    if (!drag) return;
    const r: WallRegion = { id: '', wallId: drag.wall.id, side: drag.side, s0: drag.start.s, s1: drag.cur.s, y0: drag.start.y, y1: drag.cur.y };
    const quads = regionQuads(drag.wall, r, app.store.outlines(drag.wall.levelId).get(drag.wall.id), [], null, faceTees(app.store, drag.wall));
    preview.geometry.dispose();
    preview.geometry = panelGeometry(drag.wall, drag.side, quads, drag.E);
    if (!preview.parent) view.scene.add(preview);
    view.renderNow();
  };
  const endPreview = (): void => {
    if (preview.parent) preview.parent.remove(preview);
    view.renderNow();
  };
  el.addEventListener(
    'pointerdown',
    (e) => {
      drag = null;
      missed = null;
      if (app.tool !== TOOL || e.button !== 0 || view.mode !== 'orbit') return;
      aim(e);
      const face = faceUnder(app, ray.intersectObject(view.root, true).filter((h) => (h.object as THREE.Mesh).isMesh && visible(h.object)), ray.ray.direction);
      if (!face) {
        missed = { x: e.clientX, y: e.clientY };
        return;
      }
      const level = app.store.level(face.wall.levelId);
      if (!level) return;
      const { u, n } = wallFrame(face.wall);
      const sg = face.side === 'left' ? 1 : -1;
      const normal = new THREE.Vector3(n.x * sg, 0, n.y * sg);
      const onFace = add(face.wall.a, scale(n, sg * (face.wall.thickness / 2)));
      const plane = new THREE.Plane().setFromNormalAndCoplanarPoint(normal, new THREE.Vector3(onFace.x, 0, onFace.y));
      // Start on the face plane itself (the hit may be on a door's casing or a region panel).
      const onPlane = ray.ray.intersectPlane(plane, new THREE.Vector3()) ?? face.point;
      const start = { s: dot(sub({ x: onPlane.x, y: onPlane.z }, face.wall.a), u), y: onPlane.y - level.elevation };
      drag = { wall: face.wall, side: face.side, plane, start, cur: start, x: e.clientX, y: e.clientY, E: level.elevation };
      // Drawing, not orbiting; keep the pointer until it is released.
      view.orbit.enabled = false;
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        // Synthetic events have no capturable pointer.
      }
    },
    true,
  );
  let crosshair = false;
  el.addEventListener('pointermove', (e) => {
    // The tool's crosshair over the 3D view (put back when another tool is chosen).
    const want = app.tool === TOOL && view.mode === 'orbit';
    if (want !== crosshair) {
      crosshair = want;
      el.style.cursor = want ? 'crosshair' : '';
    }
    if (!drag) return;
    const p = at(e);
    if (!p) return;
    drag.cur = p;
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) > 4) showPreview();
  });
  const finish = (e: PointerEvent | null): void => {
    const d = drag;
    const end = d && e ? (at(e) ?? d.cur) : null;
    drag = null;
    view.orbit.enabled = true;
    endPreview();
    if (!d || !e || !end) return;
    const moved = Math.hypot(e.clientX - d.x, e.clientY - d.y) > 4;
    if (!moved) {
      addFull(app, d.wall, d.side, d.start.s);
      return;
    }
    const s0 = Math.min(d.start.s, end.s);
    const s1 = Math.max(d.start.s, end.s);
    const y0 = Math.max(0, Math.min(d.start.y, end.y));
    const y1 = Math.max(d.start.y, end.y);
    if (s1 - s0 < 1 || y1 - y0 < 1) return;
    const r8 = (x: number): number => Math.round(x * 8) / 8;
    const { u } = wallFrame(d.wall);
    const p0 = add(d.wall.a, scale(u, s0));
    const p1 = add(d.wall.a, scale(u, s1));
    let n = 0;
    app.store.commit((dd) => {
      // The rectangle covers every wall it crosses along this wall line (one wall line can be several walls: Add
      // Break, crossings, or older plans split at their T's).
      for (const piece of rectSpan(dd, d.wall, d.side, p0, p1)) {
        addRegion(dd, { wallId: piece.wall.id, side: piece.side, s0: r8(piece.s0), s1: r8(piece.s1), y0: r8(y0), y1: r8(y1) });
        n += 1;
      }
    });
    if (n) app.ui.toast(`Wall Material Region added: ${formatLength(s1 - s0)} x ${formatLength(y1 - y0)}${n > 1 ? ` over ${n} walls` : ''}.`, 'success');
  };
  el.addEventListener('pointerup', (e) => {
    if (drag) finish(e);
    else if (missed && app.tool === TOOL && Math.hypot(e.clientX - missed.x, e.clientY - missed.y) <= 4) {
      app.ui.toast('Click the side of a wall to add a Wall Material Region.');
    }
    missed = null;
  });
  el.addEventListener('pointercancel', () => finish(null));
}

registerFeature({
  id: 'walls-regions',
  init(app) {
    if (app.view3d?.renderer) init3D(app);
  },
});
