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
// side, not the whole wall. A wall split at its T's (older plans) gives the
// same regions.

import * as THREE from 'three';
import type { App } from '../../core/app';
import { add, closestOnSegment, dist, dot, lineIntersect, norm, perp, scale, sub, type Vec2, type WallOutline } from '../../core/geometry';
import { newId, registerNormalizer, registerWallEndSlideHook, registerWallSplitHook, wallLength, type Opening, type PlanData, type PlanStore, type Wall } from '../../core/model';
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
import { REGION_END, takeReplacedRegions } from './anchors';
import { findWall } from './common';
import { wallHooks, type WallProfilePoint } from './index';
import { wallFrame } from './pieces';

export type RegionSide = 'left' | 'right';

export interface WallRegion {
  id: string;
  wallId: string;
  /** The wall face it is on: left or right of the wall's start-to-end direction. */
  side: RegionSide;
  /** Along the wall from its start (inches): the rectangle's ends, or the stretch of the face a `spanned` full region fills. */
  s0: number;
  s1: number;
  /** Heights above the wall's floor; ignored when `full`. */
  y0: number;
  y1: number;
  /** Covers the whole face, cut around doors and windows (Chief's single click). */
  full?: boolean;
  /**
   * A full region fills only the stretches of the face (between the T's
   * along its wall, either side) whose middles lie within s0..s1, so it
   * never grows over a wall it becomes part of. Every full region has it
   * once normalized (older ones fill the whole face: 0 to the wall's length).
   */
  spanned?: boolean;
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

/** Where another wall ends on a wall's middle (a T): at `s` along it, covering [lo, hi] of its face on `side`. */
export interface FaceTee {
  s: number;
  side: RegionSide;
  lo: number;
  hi: number;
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
    if (p !== null && q !== null) out.push({ s: t.s, side: t.side, lo: Math.min(p, q), hi: Math.max(p, q) });
  }
  return out;
}

/**
 * The stretches of its wall's face a region covers, from end a: a
 * rectangle's run along the face, a full region's face stretches (see
 * `spanned`), less where walls tee in on its side.
 */
export function regionSpans(w: Wall, r: WallRegion, outline: WallOutline | undefined, tees: FaceTee[] = []): [number, number][] {
  const [f0, f1] = faceRange(w, outline, r.side);
  const lo = Math.min(r.s0, r.s1);
  const hi = Math.max(r.s0, r.s1);
  let spans: [number, number][] = [];
  if (r.full && r.spanned) {
    // The face's stretches between the T's, as the faces of a wall split there end: where the wall teeing in on its
    // side covers it, or at the T on the other side. It fills those whose middles are within its span.
    const gaps = tees.map((t): [number, number] => (t.side === r.side ? [t.lo, t.hi] : [t.s, t.s])).sort((m, n) => m[0] - n[0]);
    const stretch = (a: number, b: number): void => {
      const mid = (a + b) / 2;
      if (b - a < 0.01 || mid < lo - 0.01 || mid > hi + 0.01) return;
      const last = spans[spans.length - 1];
      if (last && Math.abs(last[1] - a) < 1e-9) last[1] = b;
      else spans.push([a, b]);
    };
    let from = f0;
    for (const [a, b] of gaps) {
      stretch(from, Math.min(a, f1));
      from = Math.max(from, b);
    }
    stretch(from, f1);
  } else spans = [r.full ? [f0, f1] : [Math.max(lo, f0), Math.min(hi, f1)]];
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

// Regions follow their walls: gone with the wall, kept within its length.
registerNormalizer((d) => {
  const moved = takeReplacedRegions(d);
  if (!d.wallRegions?.length) return;
  if (moved.size) passOn(d, moved);
  const keep: WallRegion[] = [];
  for (const r of d.wallRegions) {
    const w = d.walls.find((x) => x.id === r.wallId);
    if (!w) {
      delete d.materials[regionSurface(r.id)];
      continue;
    }
    const L = wallLength(w);
    // An older full region fills the whole face: from end a to end b.
    if (r.full && !r.spanned) Object.assign(r, { s0: 0, s1: Math.round(L * 1000) / 1000, spanned: true });
    const reach = w.thickness;
    const a = Math.max(-reach, Math.min(r.s0, r.s1));
    const b = Math.min(L + reach, Math.max(r.s0, r.s1));
    if (b - a < 0.5 || (!r.full && Math.abs(r.y1 - r.y0) < 0.5)) {
      delete d.materials[regionSurface(r.id)];
      continue;
    }
    if (a !== r.s0 || b !== r.s1) {
      r.s0 = a;
      r.s1 = b;
    }
    keep.push(r);
  }
  if (keep.length !== d.wallRegions.length) d.wallRegions = keep;
});

// A T stem's end a slid with the wall it tees into: its regions stay where they are, as its doors and windows do
// (a full region reaching end a still does).
registerWallEndSlideHook((d, wallId, shift) => {
  for (const r of d.wallRegions ?? []) {
    if (r.wallId !== wallId || (r.full && !r.spanned)) continue;
    const lo = Math.min(r.s0, r.s1);
    const hi = Math.max(r.s0, r.s1);
    r.s0 = r.full && lo <= REGION_END ? lo : Math.round((lo + shift) * 1000) / 1000;
    r.s1 = Math.round((hi + shift) * 1000) / 1000;
  }
});

// Add Break (or a wall drawn onto this one) divides a wall: each piece gets the part of a region on it (a copy, with the
// same material, on every piece after the first), so the regions stay where they were.
registerWallSplitHook((d, oldId, pieces) => {
  const regions = (d.wallRegions ?? []).filter((r) => r.wallId === oldId && (!r.full || r.spanned));
  for (const r of regions) {
    const lo = Math.min(r.s0, r.s1);
    const hi = Math.max(r.s0, r.s1);
    let first = true;
    pieces.forEach((p, i) => {
      // Past the old wall's ends (its mitred corners) belongs to its first and last pieces.
      const a = Math.max(lo, i === 0 ? -Infinity : p.s0);
      const b = Math.min(hi, i === pieces.length - 1 ? Infinity : p.s1);
      if (b - a < 0.5) return;
      const part = { s0: Math.round((a - p.s0) * 1000) / 1000, s1: Math.round((b - p.s0) * 1000) / 1000 };
      if (first) {
        Object.assign(r, { wallId: p.id }, part);
        first = false;
        return;
      }
      const id = newId('mr');
      d.wallRegions!.push({ ...r, id, wallId: p.id, ...part });
      const m = d.materials[regionSurface(r.id)];
      if (m) d.materials[regionSurface(id)] = m;
    });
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
    for (const r of regions) {
      const w = ctx.store.wall(r.wallId);
      const level = w && ctx.store.level(w.levelId);
      if (!w || !level || !canCarry(w)) continue;
      const E = level.elevation;
      const quads = regionQuadsIn(ctx.store, r, topProfile(ctx, w, E));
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
            if (on) Object.assign(x, { full: true, spanned: true, s0: fill[0], s1: fill[1] });
            else {
              delete x.full;
              delete x.spanned;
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
 * The surface of a wall face around `s` along the wall: between the walls
 * teeing in on that side nearest it (their centerlines), or the wall's ends.
 */
export function fullSpan(store: Pick<PlanStore, 'teeStems' | 'wall'>, w: Wall, side: RegionSide, s: number): [number, number] {
  let lo = 0;
  let hi = Math.round(wallLength(w) * 1000) / 1000;
  for (const t of faceTees(store, w)) {
    if (t.side !== side) continue;
    if (t.s <= s) lo = Math.max(lo, t.s);
    else hi = Math.min(hi, t.s);
  }
  return [Math.round(lo * 1000) / 1000, hi];
}

/** Chief's single click at `s` along a wall: a region over that wall surface (see fullSpan), cut around doors and windows. */
function addFull(app: App, w: Wall, side: RegionSide, s: number): void {
  const [s0, s1] = fullSpan(app.store, w, side, s);
  const had = regionsOf(app.store.data).find((r) => r.full && r.wallId === w.id && r.side === side && (!r.spanned || (Math.min(r.s0, r.s1) <= s && s <= Math.max(r.s0, r.s1))));
  if (had) {
    app.select([{ type: 'wall-region', id: had.id }]);
    app.ui.toast('That wall surface already has a Wall Material Region.');
    return;
  }
  app.store.commit((d) => void addRegion(d, { wallId: w.id, side, s0, s1, y0: 0, y1: w.height, full: true, spanned: true }));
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
    drag = null;
    view.orbit.enabled = true;
    endPreview();
    if (!d || !e) return;
    const moved = Math.hypot(e.clientX - d.x, e.clientY - d.y) > 4;
    if (!moved) {
      addFull(app, d.wall, d.side, d.start.s);
      return;
    }
    const end = at(e) ?? d.cur;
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
      // The rectangle covers every wall it crosses along this wall line (walls are split where others tee in).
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
