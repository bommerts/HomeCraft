// 3D: foundation walls (concrete from the top of the footing to the
// underside of the floor above, sill plate, footing, crawlspace vents), the
// monolithic slab with thickened edges, garage slabs, and pier foundations.

import type * as THREE from 'three';
import { computeWallOutlines, dot, norm, pointInPolygon, polygonArea, sub, type Vec2, type WallOutline } from '../../core/geometry';
import type { Level, PlanStore, Wall } from '../../core/model';
import type { Build3DContext, EntityRef, MeshMeta } from '../../core/registry';
import { prismSides } from '../../core/build3d';
import { gradeOf } from '../../core/shared';
import { outlinePolygon, wallFrame, wallPieces } from '../walls/pieces';
import { classifyRooms, footprintLoops, foundationSegments, pierLayout, type SidedRoom } from './generate';
import { MeshBatch } from './mesh';
import { BEAM_DEPTH, BEAM_WIDTH, chamferOf, firstFloor, footingOffsetOf, foundationLevel, foundationOf, hasFooting, wallSill, type WallSill } from './model';

export const FOUNDATION_REF: EntityRef = { type: 'foundation', id: 'foundation' };

/**
 * Footing outlines of the foundation walls on a level that have footings
 * (mitred like walls, `footingWidth` wide), each moved by its footing offset.
 */
export function footingOutlines(store: PlanStore, levelId: string): Map<string, WallOutline> {
  const f = foundationOf(store.data);
  const walls = store.wallsOn(levelId).filter((w) => w.kind === 'foundation' && hasFooting(w, f));
  const out = computeWallOutlines(walls.map((w) => ({ id: w.id, a: w.a, b: w.b, thickness: w.footingWidth ?? f.footingWidth })));
  for (const w of walls) {
    const o = out.get(w.id);
    const s = footingShift(store, w);
    if (!o || (!s.x && !s.y)) continue;
    const mv = (p: Vec2): Vec2 => ({ x: p.x + s.x, y: p.y + s.y });
    out.set(w.id, { aLeft: mv(o.aLeft), aRight: mv(o.aRight), bLeft: mv(o.bLeft), bRight: mv(o.bRight) });
  }
  return out;
}

/**
 * How far a foundation wall's footing is moved: its footing offset (Chief:
 * positive toward the wall's interior surface), from Center Footing on Main
 * Layer, Align Footing on Outside or the Footing Offset value.
 */
export function footingShift(store: PlanStore, w: Wall): Vec2 {
  const off = footingOffsetOf(w, foundationOf(store.data), store.data.wallTypes);
  if (Math.abs(off) < 1e-9) return { x: 0, y: 0 };
  const { n } = wallFrame(w);
  // Toward the inside: away from the face that is outside the level's rooms (left when neither is).
  const inside = -(outsideSide(store, w) || 1);
  return { x: n.x * off * inside, y: n.y * off * inside };
}

/** The footing's plan polygon (the wall's ends moved with the footing). */
export function footingPolygon(store: PlanStore, w: Wall, fo: WallOutline): Vec2[] {
  const s = footingShift(store, w);
  return outlinePolygon({ ...w, a: { x: w.a.x + s.x, y: w.a.y + s.y }, b: { x: w.b.x + s.x, y: w.b.y + s.y } }, fo);
}

/**
 * The band of a wall's plan polygon that carries its sill plates: `width`
 * wide, flush with the outside face (centred when neither face is outside).
 */
export function sillBand(poly: Vec2[], w: Wall, side: number, width: number): Vec2[] {
  const h = w.thickness / 2;
  if (width >= w.thickness - 1e-6) return poly;
  const lo = side > 0 ? h - width : side < 0 ? -h : -width / 2;
  const hi = lo + width;
  const { n } = wallFrame(w);
  const t = (p: Vec2): number => (p.x - w.a.x) * n.x + (p.y - w.a.y) * n.y;
  const clip = (pts: Vec2[], keep: (p: Vec2) => number): Vec2[] => {
    const out: Vec2[] = [];
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % pts.length];
      const fp = keep(p);
      const fq = keep(q);
      if (fp >= 0) out.push(p);
      if ((fp >= 0) !== (fq >= 0)) {
        const k = fp / (fp - fq);
        out.push({ x: p.x + (q.x - p.x) * k, y: p.y + (q.y - p.y) * k });
      }
    }
    return out;
  };
  return clip(clip(poly, (p) => t(p) - lo), (p) => hi - t(p));
}

/** Which face of a wall is outside the level's rooms: 1 = left, -1 = right, 0 = both/neither. */
export function outsideSide(store: PlanStore, w: Wall): number {
  const rooms = store.rooms(w.levelId);
  const { n } = wallFrame(w);
  const mid = { x: (w.a.x + w.b.x) / 2, y: (w.a.y + w.b.y) / 2 };
  const off = w.thickness / 2 + 3;
  const inside = (s: number): boolean => rooms.some((r) => pointInPolygon({ x: mid.x + n.x * off * s, y: mid.y + n.y * off * s }, r.center));
  const l = inside(1);
  const r = inside(-1);
  return l === r ? 0 : l ? -1 : 1;
}

/** Top of the sill plates / concrete of a foundation wall. */
function wallTops(ctx: Build3DContext, w: Wall, level: Level): { top: number; concrete: number; sill: WallSill } {
  const f = foundationOf(ctx.plan);
  const top = level.elevation + w.height;
  // Sill plates only sit on walls that carry the floor above.
  const s = wallSill(w, f);
  const carries = w.height >= level.height - 0.01 && !!ctx.store.levelAbove(level.id);
  const sill = carries ? s : { ...s, on: false, total: 0 };
  return { top, concrete: top - sill.total, sill };
}

/** Build one foundation wall (registered as the 'foundation' wall kind's build3d). */
export function buildFoundationWall(ctx: Build3DContext, w: Wall, outline: WallOutline): void {
  const store = ctx.store;
  const level = store.level(w.levelId);
  if (!level) return;
  const f = foundationOf(ctx.plan);
  const E = level.elevation;
  const y0 = store.levelBelow(level.id) ? E - level.floorThickness : E;
  const { top, concrete, sill } = wallTops(ctx, w, level);
  const meta: MeshMeta = { layer: 'foundation', ref: { type: 'wall', id: w.id }, levelId: level.id };
  const { u, n } = wallFrame(w);
  const left = ctx.mat(`${w.id}:left`, 'concrete');
  const right = ctx.mat(`${w.id}:right`, 'concrete');
  const plain = ctx.mat(null, 'concrete');
  const sideKind = (out: Vec2): 'left' | 'right' | 'end' => {
    const k = dot(out, n);
    return k > 0.7 ? 'left' : k < -0.7 ? 'right' : 'end';
  };
  const side = (_i: number, out: Vec2): THREE.Material => {
    const k = sideKind(out);
    return k === 'left' ? left : k === 'right' ? right : plain;
  };
  const surfaces = {
    sideSurface: (_i: number, out: Vec2): string | null => {
      const k = sideKind(out);
      return k === 'end' ? null : `${w.id}:${k}`;
    },
  };
  const add = (poly: Vec2[], ya: number, yb: number): void => {
    if (yb - ya < 0.01) return;
    const mesh = prismSides(poly, ya, yb, side, plain, plain, surfaces);
    if (mesh) ctx.add(mesh, meta);
  };
  const openings = ctx.plan.openings.filter((o) => o.wallId === w.id);
  const { pieces, gaps } = wallPieces(w, outline, openings);
  const sillBatch = new MeshBatch();
  const at = (s: number): Vec2 => ({ x: w.a.x + u.x * s, y: w.a.y + u.y * s });
  const block = (s0: number, s1: number, ya: number, yb: number): void => {
    if (yb - ya > 0.01 && s1 - s0 > 0.01) ctx.addBlocker({ a: at(s0), b: at(s1), thickness: w.thickness, y0: ya, y1: yb });
  };
  const outSide = sill.on ? outsideSide(store, w) : 0;
  const sillOn = (poly: Vec2[]): void => {
    if (!sill.on) return;
    const band = sillBand(poly, w, outSide, sill.width);
    if (band.length < 3) return;
    // Stacked plates, a hairline apart so each board reads.
    for (let k = 0; k < sill.count; k++) sillBatch.prism(band, concrete + k * sill.height, concrete + (k + 1) * sill.height - (k + 1 < sill.count ? 0.02 : 0));
  };
  for (const p of pieces) {
    add(p.poly, y0, concrete);
    sillOn(p.poly);
    block(p.s0, p.s1, y0, top);
  }
  for (const g of gaps) {
    const o = g.opening;
    const sillY = Math.min(concrete, E + o.sill);
    const headY = E + o.sill + o.height;
    add(g.rect, y0, sillY);
    if (headY < concrete) {
      add(g.rect, headY, concrete);
      sillOn(g.rect);
    }
    if (o.kind === 'window') block(g.s0, g.s1, y0, top);
    else {
      block(g.s0, g.s1, y0, sillY);
      if (headY < top) block(g.s0, g.s1, headY, top);
    }
  }
  const sillMesh = sillBatch.mesh(ctx.mat(`${w.id}:sill`, 'lumber-treated'));
  if (sillMesh) ctx.add(sillMesh, { ...meta, surface: `${w.id}:sill` });

  // Footing.
  const key = `foundation:footings:${level.id}`;
  let footings = ctx.shared.get(key) as Map<string, WallOutline> | undefined;
  if (!footings) ctx.shared.set(key, (footings = footingOutlines(store, level.id)));
  const fo = footings.get(w.id);
  const depth = w.footingDepth ?? f.footingDepth;
  if (fo && hasFooting(w, f)) {
    const fb = new MeshBatch();
    fb.prism(footingPolygon(store, w, fo), y0 - depth, y0 - 0.05);
    const mesh = fb.mesh(ctx.mat(`${w.id}:footing`, 'concrete'));
    if (mesh) ctx.add(mesh, { layer: 'footings', ref: { type: 'wall', id: w.id }, levelId: level.id, surface: `${w.id}:footing` });
  }

  // Crawlspace vents in the exposed band of auto-generated exterior stem walls.
  if (f.built && f.type === 'crawlspace' && f.vents && w.foundationAuto) buildVents(ctx, w, concrete, meta);
}

function buildVents(ctx: Build3DContext, w: Wall, concreteTop: number, meta: MeshMeta): void {
  const outward = outsideSide(ctx.store, w);
  if (!outward) return;
  const grade = gradeOf(ctx.plan.settings);
  const exposed = concreteTop - grade;
  if (exposed < 3.5) return;
  const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
  if (L < 60) return;
  const { u, n } = wallFrame(w);
  const width = 16;
  const height = Math.min(6, exposed - 1.5);
  const ventTop = concreteTop - 0.75;
  const count = Math.max(1, Math.floor(L / 120));
  const gaps = ctx.plan.openings.filter((o) => o.wallId === w.id).map((o) => [o.offset - o.width / 2 - 12, o.offset + o.width / 2 + 12]);
  const frame = new MeshBatch();
  const louver = new MeshBatch();
  const face = (w.thickness / 2) * outward;
  for (let k = 0; k < count; k++) {
    const s = (L * (k + 0.5)) / count;
    if (gaps.some(([g0, g1]) => s + width / 2 > g0 && s - width / 2 < g1)) continue;
    const c = { x: w.a.x + u.x * s + n.x * face, y: w.a.y + u.y * s + n.y * face };
    // A dark recess with a galvanized frame and louvers, a hair proud of the wall.
    const out = { x: n.x * outward, y: n.y * outward };
    const at = (d: number): Vec2 => ({ x: c.x + out.x * d, y: c.y + out.y * d });
    frame.post(at(0.1), width, ventTop - height, ventTop, out, 0.4);
    for (let i = 1; i <= 3; i++) {
      const y = ventTop - (height * i) / 4;
      louver.post(at(0.35), width - 2, y - 0.35, y + 0.35, out, 0.3);
    }
    louver.post(at(0.3), width, ventTop - 0.6, ventTop, out, 0.4);
    louver.post(at(0.3), width, ventTop - height, ventTop - height + 0.6, out, 0.4);
  }
  const fm = frame.mesh(ctx.mat(null, 'metal-black'));
  if (fm) ctx.add(fm, { ...meta, shadows: false });
  const lm = louver.mesh(ctx.mat(null, 'metal-galvanized'));
  if (lm) ctx.add(lm, { ...meta, shadows: false });
}

/** Rooms of Floor 1 with what is under them, cached for one build. */
function floor1Rooms(ctx: Build3DContext, levelId: string): SidedRoom[] {
  const key = `foundation:rooms:${levelId}`;
  let rooms = ctx.shared.get(key) as SidedRoom[] | undefined;
  if (!rooms) ctx.shared.set(key, (rooms = classifyRooms(ctx.plan, levelId)));
  return rooms;
}

/** Slabs (monolithic, garage), piers and beams. */
export function buildFoundation(ctx: Build3DContext): void {
  const d = ctx.plan;
  const f = d.foundation;
  if (!f?.built) return;
  const floor1 = firstFloor(d);
  if (!floor1) return;
  const rooms = floor1Rooms(ctx, floor1.id);
  if (!rooms.length) return;
  const grade = gradeOf(d.settings);
  const fl = foundationLevel(d);
  const meta: MeshMeta = { layer: 'foundation', ref: FOUNDATION_REF, levelId: fl?.id ?? floor1.id };
  const E1 = floor1.elevation;

  // Garage slabs, lowered by garageDrop (the stem walls / slab edge around them form a curb).
  const garages = rooms.filter((r) => r.side === 'garage');
  for (const g of garages) {
    const top = E1 - f.garageDrop;
    const key = g.tagId ? `${g.tagId}:floor` : null;
    const ref: EntityRef = g.tagId ? { type: 'room', id: g.tagId } : FOUNDATION_REF;
    ctx.prism(g.inner, top - f.slabThickness, top, ctx.mat(key, 'concrete'), { layer: 'floors', ref, levelId: floor1.id, surface: key ?? undefined });
    const poly = g.center;
    ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, poly), heightAt: () => top });
    if (f.type === 'piers') {
      // A slab on fill with a concrete edge, down to just below grade.
      ctx.prism(g.inner, Math.min(grade - 4, top - f.slabThickness - 1), top - f.slabThickness, ctx.mat('foundation:slab', 'concrete'), { ...meta, surface: 'foundation:slab' });
    }
  }

  if (f.type === 'slab') {
    const outer = footprintLoops(d, floor1.id, 0, rooms);
    const inner = footprintLoops(d, floor1.id, f.footingWidth, rooms);
    const slabMat = ctx.mat('foundation:slab', 'concrete');
    for (const loop of outer) {
      const holes = garages.map((g) => g.inner).filter((h) => pointInPolygon(h[0], loop));
      ctx.prism(loop, E1 - f.slabThickness, E1 - 0.02, slabMat, { ...meta, surface: 'foundation:slab' }, holes);
      const ring = inner.filter((h) => pointInPolygon(h[0], loop) && Math.abs(polygonArea(h)) < Math.abs(polygonArea(loop)));
      if (f.slabEdgeDepth > f.slabThickness) {
        ctx.prism(loop, E1 - f.slabEdgeDepth, E1 - f.slabThickness, ctx.mat('foundation:footing', 'concrete'), { layer: 'footings', ref: FOUNDATION_REF, levelId: floor1.id, surface: 'foundation:footing' }, ring);
        // Chamfer where the thickened edge meets the underside of the slab.
        const ch = chamferOf(f);
        if (ch) {
          const cb = new MeshBatch();
          for (const h of ring) cb.chamfer(h, ch.width, ch.height, E1 - f.slabThickness);
          const mesh = cb.mesh(ctx.mat('foundation:footing', 'concrete'));
          if (mesh) ctx.add(mesh, { layer: 'footings', ref: FOUNDATION_REF, levelId: floor1.id, surface: 'foundation:footing' });
        }
      }
    }
    // Thickened footings under interior bearing walls.
    if (f.slabEdgeDepth > f.slabThickness) {
      const fb = new MeshBatch();
      for (const s of foundationSegments(d, floor1.id, f.footingWidth, { rooms })) {
        if (!s.exterior && !s.garage) fb.bar(s.a, s.b, f.footingWidth, E1 - f.slabEdgeDepth, E1 - f.slabThickness);
      }
      const mesh = fb.mesh(ctx.mat('foundation:footing', 'concrete'));
      if (mesh) ctx.add(mesh, { layer: 'footings', ref: FOUNDATION_REF, levelId: floor1.id, surface: 'foundation:footing' });
    }
    return;
  }

  if (f.type === 'piers' && fl) {
    const lines = foundationSegments(d, floor1.id, BEAM_WIDTH, { rooms });
    const layout = pierLayout(lines, footprintLoops(d, floor1.id, 0, rooms), f.pierSpacing, BEAM_WIDTH);
    const beamTop = E1 - floor1.floorThickness;
    const beamBottom = beamTop - BEAM_DEPTH;
    const padTop = fl.elevation;
    const pierTop = Math.min(grade + 8, beamBottom - 2);
    const longest = lines.length ? lines.reduce((m, s) => (Math.hypot(s.b.x - s.a.x, s.b.y - s.a.y) > Math.hypot(m.b.x - m.a.x, m.b.y - m.a.y) ? s : m)) : null;
    const axis = longest ? norm(sub(longest.b, longest.a)) : { x: 1, y: 0 };
    const beams = new MeshBatch();
    const posts = new MeshBatch();
    const piers = new MeshBatch();
    const pads = new MeshBatch();
    for (const b of layout.beams) beams.bar(b.a, b.b, BEAM_WIDTH, beamBottom, beamTop);
    const pad = padSize(f.pierDiameter);
    for (const p of layout.piers) {
      piers.cylinder(p, f.pierDiameter / 2, padTop, pierTop, 16);
      if (beamBottom - pierTop > 0.5) posts.post(p, 5.5, pierTop, beamBottom, axis);
      pads.post(p, pad, padTop - f.footingDepth, padTop, axis);
    }
    const add = (batch: MeshBatch, slot: string, material: string, layer = 'foundation'): void => {
      const mesh = batch.mesh(ctx.mat(`foundation:${slot}`, material));
      if (mesh) ctx.add(mesh, { ...meta, layer, surface: `foundation:${slot}` });
    };
    add(beams, 'beams', 'lumber-treated');
    add(posts, 'posts', 'lumber-treated');
    add(piers, 'piers', 'concrete');
    add(pads, 'footing', 'concrete', 'footings');
  }
}

/** Square pad under a round pier. */
export function padSize(pierDiameter: number): number {
  return Math.max(24, Math.round(pierDiameter * 2));
}
