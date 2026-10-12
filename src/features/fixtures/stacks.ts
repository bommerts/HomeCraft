// Chimney stacks and stovepipes above fireplaces: where they are in the plan,
// how high they go (chimney.ts), and their 3D geometry (one segment per
// level, so "show levels above" hides the right parts), plan outlines on the
// floors they pass through, floor holes and walk-through blockers.

import * as THREE from 'three';
import { frame } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject, PlanStore } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { chimneyTop } from './chimney';
import { defOf } from './defs';
import { flues } from './fireplaces';
import { Parts } from './geom';

export interface Stack {
  objectId: string;
  levelId: string;
  kind: 'masonry' | 'pipe';
  /** Plan footprint (a polygon; a 16-gon around a pipe). */
  poly: Vec2[];
  /** Pipe center and radius. */
  center: Vec2;
  r: number;
  /** Absolute heights: start of the stack, its top, and (pipes) where the black stovepipe ends at the ceiling. */
  base: number;
  top: number;
  ceiling: number;
  /** Highest roof the height was taken from (null: no roof near). */
  roof: number | null;
  /** The pipe stops at the ceiling (no chimney above it). */
  toCeilingOnly: boolean;
  /** An exterior chimney (outside the fireplace, from the ground up): shown on the fireplace's own floor too. */
  exterior?: boolean;
}

let cacheRev = -1;
let cacheData: unknown = null;
const cache = new Map<string, Stack | null>();

/** The chimney stack or stovepipe above a fixture, or null (none, or not a fireplace). */
export function stackOf(store: PlanStore, o: PlacedObject): Stack | null {
  if (store.revision !== cacheRev || store.data !== cacheData) {
    cache.clear();
    cacheRev = store.revision;
    cacheData = store.data;
  }
  const key = `${o.id}|${o.x}|${o.y}|${o.rotation}|${o.width}|${o.depth}|${o.height}|${o.elevation}|${o.levelId}|${JSON.stringify(o.props ?? {})}`;
  if (cache.has(key)) return cache.get(key)!;
  const s = computeStack(store, o);
  cache.set(key, s);
  return s;
}

function computeStack(store: PlanStore, o: PlacedObject): Stack | null {
  const def = defOf(o);
  const flueOf = flues.get(o.catalogId);
  if (!def || !flueOf) return null;
  const flue = flueOf(o);
  if (!flue) return null;
  const level = store.level(o.levelId);
  if (!level) return null;
  const L = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const elev = level.elevation;
  const exterior = flue.kind === 'masonry' && !!flue.fromGround;
  const base = exterior ? Math.min(gradeOf(store.data.settings), elev + o.elevation) : elev + o.elevation + flue.baseY;
  const ceiling = elev + level.height;
  let poly: Vec2[];
  let center: Vec2;
  let r = 0;
  if (flue.kind === 'pipe') {
    center = L({ x: flue.x, y: flue.z });
    r = flue.r;
    poly = [];
    for (let i = 0; i < 16; i++) {
      const a = (i / 16) * Math.PI * 2;
      poly.push({ x: center.x + Math.cos(a) * (r + 1.5), y: center.y + Math.sin(a) * (r + 1.5) });
    }
  } else {
    poly = flue.footprint.map(([x, z]) => L({ x, y: z }));
    center = { x: poly.reduce((s, p) => s + p.x, 0) / poly.length, y: poly.reduce((s, p) => s + p.y, 0) / poly.length };
  }
  if (flue.kind === 'pipe' && flue.mode === 'ceiling') {
    if (ceiling <= base + 1) return null;
    return { objectId: o.id, levelId: o.levelId, kind: 'pipe', poly, center, r, base, top: ceiling, ceiling, roof: null, toCeilingOnly: true };
  }
  // Highest wall top on this level and the levels above (fallback when no roof is near).
  let wallTop = -Infinity;
  for (const w of store.data.walls) {
    const lv = store.level(w.levelId);
    if (lv && lv.elevation >= elev - 1) wallTop = Math.max(wallTop, lv.elevation + w.height);
  }
  if (!Number.isFinite(wallTop)) wallTop = ceiling;
  const res = chimneyTop({ footprint: poly, planes: store.data.roofPlanes ?? [], wallTop, base });
  return { objectId: o.id, levelId: o.levelId, kind: flue.kind, poly, center, r, base, top: res.top, ceiling, roof: res.roof, toCeilingOnly: false, exterior };
}

/** Every stack in the plan. */
export function allStacks(store: PlanStore): Stack[] {
  const out: Stack[] = [];
  for (const o of store.data.objects) {
    if (!flues.has(o.catalogId)) continue;
    const s = stackOf(store, o);
    if (s) out.push(s);
  }
  return out;
}

/** Does a stack pass through the floor of `levelId` (i.e. needs a hole there)? */
export function passesFloor(store: PlanStore, s: Stack, levelId: string): boolean {
  if (levelId === s.levelId) return false;
  const lv = store.level(levelId);
  if (!lv) return false;
  return s.base < lv.elevation - 0.5 && s.top > lv.elevation + 0.5;
}

/** Does a stack show on a level's plan (passes through that storey, above the fireplace's own level)? */
export function showsOn(store: PlanStore, s: Stack, levelId: string): boolean {
  if (levelId === s.levelId) return !!s.exterior;
  const lv = store.level(levelId);
  if (!lv) return false;
  const top = s.toCeilingOnly ? s.ceiling : s.top;
  return s.base < lv.elevation + lv.height && top > lv.elevation + 1;
}

/** Split [y0, y1] at the levels' floor structures; each piece tagged with its level. */
function segments(store: PlanStore, fromLevel: string, y0: number, y1: number): { levelId: string; y0: number; y1: number }[] {
  const levels = store.data.levels;
  const i0 = Math.max(0, levels.findIndex((l) => l.id === fromLevel));
  const out: { levelId: string; y0: number; y1: number }[] = [];
  for (let i = i0; i < levels.length; i++) {
    const lv = levels[i];
    const next = levels[i + 1];
    const lo = i === i0 ? -Infinity : lv.elevation - lv.floorThickness;
    const hi = next ? next.elevation - next.floorThickness : Infinity;
    const a = Math.max(y0, lo);
    const b = Math.min(y1, hi);
    if (b - a > 0.01) out.push({ levelId: lv.id, y0: a, y1: b });
  }
  return out;
}

/** Build the stacks (3D builder). */
export function buildStacks(ctx: Build3DContext): void {
  for (const o of ctx.plan.objects) {
    const def = defOf(o);
    if (!def || !flues.has(o.catalogId)) continue;
    const s = stackOf(ctx.store, o);
    const meta = (levelId: string) => ({ layer: def.layer ?? 'fixtures', ref: { type: 'object', id: o.id }, levelId });
    const kit = { mat: (slot: string): THREE.Material => ctx.mat(`${o.id}:${slot}`, def.slots?.[slot] ?? 'default') };
    const elev0 = ctx.elevation(o.levelId) + o.elevation;
    const group = (): THREE.Group => {
      const g = new THREE.Group();
      g.position.set(o.x, elev0, o.y);
      g.rotation.y = -o.rotation;
      if (o.mirrored) g.scale.x = -1;
      return g;
    };
    // A masonry fireplace blocks walking.
    if (def.fx.chimney === 'masonry') blockFootprint(ctx, o, elev0, elev0 + o.height);
    if (!s) continue;
    const flue = flues.get(o.catalogId)!(o)!;
    if (s.kind === 'masonry' && flue.kind === 'masonry') {
      const fp = flue.footprint;
      const x0 = Math.min(...fp.map((p) => p[0]));
      const x1 = Math.max(...fp.map((p) => p[0]));
      const z0 = Math.min(...fp.map((p) => p[1]));
      const z1 = Math.max(...fp.map((p) => p[1]));
      const crown = 3;
      const stackTop = s.top - crown;
      const segs = segments(ctx.store, o.levelId, s.base, stackTop);
      segs.forEach((seg, i) => {
        const m = new Parts(kit, (slot) => `${o.id}:${slot}`);
        m.span(x0, x1, seg.y0 - elev0, seg.y1 - elev0, z0, z1, 'masonry');
        if (i === segs.length - 1) {
          const ly = stackTop - elev0;
          // Corbelled band, concrete crown and a clay flue liner.
          if (stackTop - s.base > 10) m.span(x0 - 0.75, x1 + 0.75, ly - 6, ly - 3, z0 - 0.75, z1 + 0.75, 'masonry');
          m.span(x0 - 1.5, x1 + 1.5, ly, ly + crown, z0 - 1.5, z1 + 1.5, 'crown');
          const cx = (x0 + x1) / 2;
          const cz = (z0 + z1) / 2;
          const fw = Math.min(13, (x1 - x0) * 0.5);
          const fd = Math.min(9, (z1 - z0) * 0.5);
          m.span(cx - fw / 2, cx + fw / 2, ly + crown, ly + crown + 4, cz - fd / 2, cz + fd / 2, 'flue');
        }
        const g = group();
        g.add(m.build());
        ctx.add(g, meta(seg.levelId));
        blockFootprint(ctx, o, seg.y0, seg.y1, fp);
      });
      continue;
    }
    if (flue.kind !== 'pipe') continue;
    const px = flue.x;
    const pz = flue.z;
    const pipeTop = Math.min(s.ceiling, s.top);
    for (const seg of segments(ctx.store, o.levelId, s.base, pipeTop)) {
      const m = new Parts(kit, (slot) => `${o.id}:${slot}`);
      m.cyl(flue.r, seg.y1 - seg.y0, px, seg.y0 - elev0, pz, 'pipe', 20);
      if (seg.levelId === o.levelId) {
        // Ceiling support box trim where the pipe meets the ceiling.
        m.cbox(px, s.ceiling - elev0 - 0.4, pz, 13, 0.8, 13, 'pipe');
        // Pipe joints.
        for (let y = seg.y0 + 24; y < seg.y1 - 6; y += 24) m.cyl(flue.r + 0.12, 0.8, px, y - elev0, pz, 'pipe', 20);
      }
      const g = group();
      g.add(m.build());
      ctx.add(g, meta(seg.levelId));
    }
    if (!s.toCeilingOnly && s.top > s.ceiling + 1) {
      // Insulated class-A chimney above the ceiling, with a rain cap.
      const segs = segments(ctx.store, o.levelId, s.ceiling, s.top);
      segs.forEach((seg, i) => {
        const m = new Parts(kit, (slot) => `${o.id}:${slot}`);
        m.cyl(flue.r + 1, seg.y1 - seg.y0, px, seg.y0 - elev0, pz, 'chimney', 24);
        if (i === segs.length - 1) {
          const ly = seg.y1 - elev0;
          m.cyl(flue.r + 1.6, 0.8, px, ly - 0.8, pz, 'chimney', 24);
          for (let k = 0; k < 4; k++) {
            const a = (k / 4) * Math.PI * 2 + Math.PI / 4;
            m.rod([px + Math.cos(a) * (flue.r + 0.8), ly, pz + Math.sin(a) * (flue.r + 0.8)], [px + Math.cos(a) * (flue.r + 0.8), ly + 3.5, pz + Math.sin(a) * (flue.r + 0.8)], 0.15, 'chimney', 6);
          }
          m.cyl(flue.r + 3, 2.6, px, ly + 3.4, pz, 'chimney', 24, 0.8);
        }
        const g = group();
        g.add(m.build());
        ctx.add(g, meta(seg.levelId));
      });
    }
  }
}

/** Walk-through blocker over a local footprint (default: the whole object) between absolute y0..y1. */
function blockFootprint(ctx: Build3DContext, o: PlacedObject, y0: number, y1: number, fp?: [number, number][]): void {
  const pts = fp ?? [
    [-o.width / 2, -o.depth / 2],
    [o.width / 2, o.depth / 2],
  ];
  const x0 = Math.min(...pts.map((p) => p[0]));
  const x1 = Math.max(...pts.map((p) => p[0]));
  const z0 = Math.min(...pts.map((p) => p[1]));
  let z1 = Math.max(...pts.map((p) => p[1]));
  if (!fp) {
    // Only the fireplace body (the hearth is walkable).
    const body = o.props?.hearthDepth;
    if (typeof body === 'number') z1 = Math.max(z0 + 6, z1 - body);
  }
  const L = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const zc = (z0 + z1) / 2;
  const a = L({ x: x0, y: zc });
  const b = L({ x: x1, y: zc });
  if (y1 - y0 > 1) ctx.addBlocker({ a, b, thickness: Math.abs(z1 - z0), y0, y1 });
}
