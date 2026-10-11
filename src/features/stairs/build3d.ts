// 3D for stairs, ramps and landings: treads with nosing, risers, stringers
// (closed skirts, open cut stringers or a centre beam), landings on posts,
// railings, the spiral centre column; stairwell guard railings on the floor
// above; walk-through surfaces that climb smoothly, and blockers.

import { prismSides } from '../../core/build3d';
import { add, dist, dot, norm, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, PlanData } from '../../core/model';
import type { App } from '../../core/app';
import type { Build3DContext, MeshMeta } from '../../core/registry';
import { dirToPlan, footprint, surfaceUnder, toLocal, toPlan, type SidePath, type SideSeg } from './layout';
import { stairInfo, stairsOf, stairsOn, type StairInfo } from './heights';
import { MeshAcc } from './mesh';
import { stairDefaults, type RailStyle, type Stair } from './model';
import { buildRailRun, newRailAccs, type RailAccs, type RailPost, type RailSeg3, type RailSpec } from './rails3d';
import { stairMaterial, type StairSlot } from './materials';
import { stairwellFor, subtractIntervals, type Stairwell } from './stairwell';

const RAIL_INSET = 1.75;

// ---------------------------------------------------------------------------
// Stairwell cache (holes are asked for by the floors and ceilings builders too)

let wellCache: { rev: number; data: PlanData | null; map: Map<string, Stairwell> } = { rev: -1, data: null, map: new Map() };

/** The stairwell openings and guards of a level (cached per plan revision). */
export function stairwellOf(app: App, level: Level): Stairwell {
  const rev = app.store.revision;
  if (wellCache.rev !== rev || wellCache.data !== app.store.data) wellCache = { rev, data: app.store.data, map: new Map() };
  let w = wellCache.map.get(level.id);
  if (!w) {
    const rooms = app.store.rooms(level.id).map((r) => r.center);
    w = stairwellFor(app.store.data, level, rooms);
    wellCache.map.set(level.id, w);
  }
  return w;
}

// ---------------------------------------------------------------------------
// Helpers

interface Accs extends RailAccs {
  tread: MeshAcc;
  riser: MeshAcc;
  stringer: MeshAcc;
}

const newAccs = (): Accs => ({ tread: new MeshAcc(), riser: new MeshAcc(), stringer: new MeshAcc(), ...newRailAccs() });

function emit(ctx: Build3DContext, s: Stair, accs: Partial<Record<StairSlot, MeshAcc>>, meta: MeshMeta): void {
  for (const [slot, acc] of Object.entries(accs) as [StairSlot, MeshAcc][]) {
    if (!acc || acc.empty) continue;
    const surface = `${s.id}:${slot}`;
    const mesh = acc.mesh(ctx.mat(surface, stairMaterial(s, slot)));
    if (!mesh) continue;
    // Glass and thin cables don't cast useful shadows.
    const shadows = !(slot === 'panel' && s.railStyle === 'glass');
    ctx.add(mesh, { ...meta, surface, shadows });
  }
}

function centroidOf(poly: Vec2[]): Vec2 {
  return { x: poly.reduce((a, p) => a + p.x, 0) / poly.length, y: poly.reduce((a, p) => a + p.y, 0) / poly.length };
}

/** Unit normal of segment a-b pointing toward c. */
function normalToward(a: Vec2, b: Vec2, c: Vec2): Vec2 {
  const u = norm(sub(b, a));
  let n = { x: -u.y, y: u.x };
  if (dot(sub(c, a), n) < 0) n = scale(n, -1);
  return n;
}

/** Move the front edge of a tread polygon forward by the nosing. */
function withNosing(poly: Vec2[], front: [Vec2, Vec2], nosing: number): Vec2[] {
  if (nosing <= 0) return poly;
  const i0 = nearestIndex(poly, front[0]);
  const i1 = nearestIndex(poly, front[1]);
  if (i0 === i1) return poly;
  const out = normalToward(front[0], front[1], centroidOf(poly));
  const shift = scale(out, -nosing);
  return poly.map((p, i) => (i === i0 || i === i1 ? add(p, shift) : p));
}

function nearestIndex(poly: Vec2[], p: Vec2): number {
  let best = 0;
  let bd = Infinity;
  poly.forEach((q, i) => {
    const d = dist(p, q);
    if (d < bd) {
      bd = d;
      best = i;
    }
  });
  return best;
}

/** Closed skirt board profile for a sloped side segment: (u, absolute height). */
function skirtProfile(len: number, ya: number, yb: number, floor: number): Vec2[] {
  const T0 = ya + 2;
  const T1 = yb + 2;
  const B0 = T0 - 13;
  const B1 = T1 - 13;
  if (B0 >= floor) return [{ x: 0, y: B0 }, { x: len, y: B1 }, { x: len, y: T1 }, { x: 0, y: T0 }];
  if (B1 > floor) {
    const uh = (len * (floor - B0)) / (B1 - B0);
    return [{ x: 0, y: floor }, { x: uh, y: floor }, { x: len, y: B1 }, { x: len, y: T1 }, { x: 0, y: T0 }];
  }
  return [{ x: 0, y: floor }, { x: len, y: floor }, { x: len, y: T1 }, { x: 0, y: T0 }];
}

/** Cut (sawtooth) stringer profile under a flight of m treads starting at tread j0. */
function sawtoothProfile(t: number, m: number, j0: number, rH: number, tt: number, base: number): Vec2[] {
  const floor = base + j0 * rH;
  const pts: Vec2[] = [{ x: 0, y: floor }];
  for (let i = 0; i < m; i++) {
    const top = base + (j0 + 1 + i) * rH - tt;
    pts.push({ x: i * t, y: top }, { x: (i + 1) * t, y: top });
  }
  const bottomAt = (u: number): number => base + (j0 + u / t) * rH - tt - 4.5;
  const uh = t * ((floor - base + tt + 4.5) / rH - j0);
  if (uh < m * t) pts.push({ x: m * t, y: bottomAt(m * t) }, { x: uh, y: floor });
  else pts.push({ x: m * t, y: floor });
  return pts;
}

// ---------------------------------------------------------------------------
// Rails along a stair side

function railRunForSide(info: StairInfo, side: SidePath, accs: RailAccs, spec: RailSpec, inset: number): void {
  const { L, f, h } = info;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const segs = side.segs;
  const joined = (a: SideSeg, b: SideSeg): boolean => dist(a.b, b.a) < 0.5;
  const nonParallel = (a: Vec2, b: Vec2): boolean => Math.abs(a.x * b.y - a.y * b.x) > 0.5;
  const segs3: RailSeg3[] = segs.map((seg, i) => {
    let a = add(seg.a, scale(seg.inward, inset));
    let b = add(seg.b, scale(seg.inward, inset));
    const prev = segs[i - 1];
    const next = segs[i + 1];
    if (prev && joined(prev, seg) && nonParallel(prev.inward, seg.inward)) a = add(a, scale(prev.inward, inset));
    if (next && joined(seg, next) && nonParallel(next.inward, seg.inward)) b = add(b, scale(next.inward, inset));
    const kind = seg.kind;
    return {
      a: P(a),
      b: P(b),
      ya: base + seg.ha,
      yb: base + seg.hb,
      floorAt: (t: number) => base + surfaceUnder(seg.ha + (seg.hb - seg.ha) * t, L.rH, kind),
      spacing: kind === 'flight' ? (seg.t ?? 10) / 2 : kind === 'ramp' ? 4.5 : 4.25,
      sloped: kind !== 'flat',
      bottom: base + seg.floor,
    };
  });
  const posts: RailPost[] = side.posts.map((p) => {
    let q = p.p;
    const touching = segs.filter((s) => dist(s.a, p.p) < 0.5 || dist(s.b, p.p) < 0.5);
    const ins: Vec2[] = [];
    for (const s of touching) if (!ins.some((v) => !nonParallel(v, s.inward))) ins.push(s.inward);
    for (const v of ins) q = add(q, scale(v, inset));
    return { p: P(q), y0: base + p.bottom, ref: base + p.top };
  });
  buildRailRun(accs, segs3, posts, spec);
}

// ---------------------------------------------------------------------------
// One stair

function railSpecOf(d: PlanData, s: Stair): RailSpec {
  const def = stairDefaults(d);
  const style: RailStyle = s.railStyle ?? def.railStyle;
  return { style, height: s.railHeight ?? def.railHeight, postSize: s.type === 'spiral' ? 2 : 3.5, bottomRail: false, maxPostSpacing: 0 };
}

export function buildStair(ctx: Build3DContext, info: StairInfo): void {
  const { s, L, h, f } = info;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const accs = newAccs();
  const meta: MeshMeta = { layer: 'stairs', ref: { type: 'stair', id: s.id }, levelId: s.levelId };
  const tt = L.treadThickness;

  if (s.type === 'ramp') buildRamp(ctx, info, meta);
  else if (s.type === 'landing') buildLanding(ctx, info, meta);
  else {
    // Treads, landings (slab on posts) and risers.
    for (const T of L.treads) {
      const poly = T.poly.map(P);
      if (T.landing) {
        accs.tread.prism(poly, base + T.top - tt, base + T.top);
        if (s.type === 'spiral') {
          // The spiral's top landing is a plate hung from the floor edge.
          accs.stringer.prism(poly, base + T.top - tt - 2, base + T.top - tt);
        } else {
          accs.stringer.prism(poly, base + T.top - 9, base + T.top - tt);
          const c = centroidOf(poly);
          for (const corner of poly) {
            const p = add(corner, scale(norm(sub(c, corner)), 2.5));
            accs.stringer.post(p, sub(poly[1], poly[0]), 3.5, base, base + T.top - 9);
          }
        }
      } else {
        const front: [Vec2, Vec2] = [P(T.front[0]), P(T.front[1])];
        accs.tread.prism(withNosing(poly, front, s.nosing), base + T.top - tt, base + T.top);
      }
      if (!s.openRisers) {
        const [a, b] = [P(T.front[0]), P(T.front[1])];
        const n = normalToward(a, b, centroidOf(poly));
        const y0 = base + T.j * L.rH;
        const y1 = base + T.top - tt;
        if (y1 - y0 > 0.1) accs.riser.prism([a, b, add(b, scale(n, 0.75)), add(a, scale(n, 0.75))], y0, y1);
      }
    }
    // The last riser, up to the floor (or landing) at the top.
    const lastTop = L.treads.reduce((m, T) => Math.max(m, T.top), 0);
    if (!s.openRisers && L.rise - lastTop > 0.5 && L.treads.length) {
      const a = P(L.top[0]);
      const b = P(L.top[1]);
      const last = L.treads.reduce((m, T) => (T.top > m.top ? T : m), L.treads[0]);
      const n = normalToward(a, b, centroidOf(last.poly.map(P)));
      accs.riser.prism([a, b, add(b, scale(n, 0.75)), add(a, scale(n, 0.75))], base + lastTop, base + L.rise);
    }
    buildStringers(info, accs);
    if (s.type === 'spiral' && L.arc) {
      accs.newel.cylinder(P({ x: 0, y: 0 }), L.arc.r0, base, base + L.rise + (s.railHeight ?? 36) + 2, 20);
    }
    // Railings.
    const spec = railSpecOf(ctx.plan, s);
    const sides: [SidePath, boolean][] =
      s.type === 'spiral'
        ? [
            [L.left, s.railLeft !== false || s.railRight !== false],
            [L.right, s.railLeft !== false || s.railRight !== false],
          ]
        : [
            [L.left, s.railLeft !== false],
            [L.right, s.railRight !== false],
          ];
    for (const [side, on] of sides) if (on && side.segs.length) railRunForSide(info, side, accs, spec, s.type === 'spiral' ? 1.5 : RAIL_INSET);
  }
  emit(ctx, s, accs, meta);
  addWalk(ctx, info);
  addBlockers(ctx, info);
}

function buildStringers(info: StairInfo, accs: Accs): void {
  const { s, L, h, f } = info;
  if (s.type === 'spiral') return;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const D = (v: Vec2): Vec2 => dirToPlan(f, v);
  const style = s.stringers ?? 'closed';
  const tt = L.treadThickness;
  for (const side of [L.left, L.right]) {
    for (const seg of side.segs) {
      const len = dist(seg.a, seg.b);
      if (len < 0.5) continue;
      const u = D(norm(sub(seg.b, seg.a)));
      const inward = D(seg.inward);
      if (seg.kind === 'flat') {
        const a = P(add(seg.a, scale(seg.inward, 0.75)));
        const b = P(add(seg.b, scale(seg.inward, 0.75)));
        accs.stringer.slab(a, b, 0.75, base + seg.ha - 9, base + seg.ha + 1, base + seg.hb - 9, base + seg.hb + 1);
        continue;
      }
      if (seg.kind === 'flight' && style === 'center') continue;
      if (seg.kind === 'flight' && style === 'open' && seg.t && seg.j0 !== undefined) {
        const m = Math.round((seg.hb - seg.ha) / L.rH);
        accs.stringer.profile(P(add(seg.a, scale(seg.inward, 1))), u, inward, 1.5, sawtoothProfile(seg.t, m, seg.j0, L.rH, tt, base));
        continue;
      }
      // Closed skirt boards straddle the edge so the tread ends are housed in them.
      accs.stringer.profile(P(add(seg.a, scale(seg.inward, -0.75))), u, inward, 1.5, skirtProfile(len, base + seg.ha, base + seg.hb, base + seg.floor));
    }
  }
  if (style === 'center') {
    for (const p of L.pieces) {
      if (p.kind !== 'flight' || p.ramp || p.m <= 0) continue;
      const o = P(add(p.a, scale(p.across, p.width / 2 - 1.75)));
      accs.stringer.profile(o, D(p.dir), D(p.across), 3.5, sawtoothProfile(p.t, p.m, p.j0, L.rH, tt, base));
    }
  }
}

function buildRamp(ctx: Build3DContext, info: StairInfo, meta: MeshMeta): void {
  const { s, L, h, f } = info;
  const base = h.base;
  const len = Math.max(1, L.t);
  const poly = footprint(L)[0].map((p) => toPlan(f, p));
  const top = ctx.mat(`${s.id}:tread`, stairMaterial(s, 'tread'));
  const side = ctx.mat(`${s.id}:stringer`, stairMaterial(s, 'stringer'));
  const mesh = prismSides(
    poly,
    base,
    (p) => base + Math.max(0.05, (L.rise * Math.max(0, Math.min(len, toLocal(f, p).y))) / len),
    () => side,
    top,
    null,
    { sideSurface: () => `${s.id}:stringer`, topSurface: `${s.id}:tread` },
  );
  if (mesh) ctx.add(mesh, meta);
  const accs = newRailAccs();
  const spec = railSpecOf(ctx.plan, s);
  for (const [side3, on] of [
    [L.left, s.railLeft !== false],
    [L.right, s.railRight !== false],
  ] as [SidePath, boolean][]) {
    if (on) railRunForSide(info, side3, accs, { ...spec, maxPostSpacing: 72 }, RAIL_INSET);
  }
  emit(ctx, s, accs, meta);
}

/** Edges of a landing that are open: not where a stair starts or ends, and not along a wall. */
export function openLandingEdges(d: PlanData, info: StairInfo): { a: Vec2; b: Vec2; inward: Vec2 }[] {
  const { s, L, f } = info;
  const poly = footprint(L)[0].map((p) => toPlan(f, p));
  const others = stairsOn(d, s.levelId).filter((o) => o.id !== s.id && o.type !== 'landing');
  const ends: [Vec2, Vec2][] = [];
  for (const o of others) {
    const oi = stairInfo(d, o);
    ends.push([toPlan(oi.f, oi.L.bottom[0]), toPlan(oi.f, oi.L.bottom[1])], [toPlan(oi.f, oi.L.top[0]), toPlan(oi.f, oi.L.top[1])]);
  }
  const walls = d.walls.filter((w) => w.levelId === s.levelId && w.thickness >= 2.5);
  const c = centroidOf(poly);
  const out: { a: Vec2; b: Vec2; inward: Vec2 }[] = [];
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const len = dist(a, b);
    if (len < 1) continue;
    const u = scale(sub(b, a), 1 / len);
    const n = { x: -u.y, y: u.x };
    const cuts: [number, number][] = [];
    const cover = (p: Vec2, q: Vec2, tol: number, pad: number): void => {
      if (Math.abs(dot(sub(p, a), n)) > tol || Math.abs(dot(sub(q, a), n)) > tol) return;
      const s0 = dot(sub(p, a), u);
      const s1 = dot(sub(q, a), u);
      cuts.push([Math.min(s0, s1) - pad, Math.max(s0, s1) + pad]);
    };
    for (const [p, q] of ends) cover(p, q, 2, 0);
    for (const w of walls) {
      const wu = norm(sub(w.b, w.a));
      if (Math.abs(wu.x * u.y - wu.y * u.x) > 0.02) continue;
      cover(w.a, w.b, w.thickness / 2 + 2, w.thickness / 2);
    }
    for (const [s0, s1] of subtractIntervals(len, cuts)) {
      if (s1 - s0 < 2) continue;
      out.push({ a: add(a, scale(u, s0)), b: add(a, scale(u, s1)), inward: normalToward(a, b, c) });
    }
  }
  return out;
}

function buildLanding(ctx: Build3DContext, info: StairInfo, meta: MeshMeta): void {
  const { s, L, h, f } = info;
  const base = h.base;
  const H = L.rise;
  const poly = footprint(L)[0].map((p) => toPlan(f, p));
  const top = ctx.mat(`${s.id}:tread`, stairMaterial(s, 'tread'));
  const side = ctx.mat(`${s.id}:riser`, stairMaterial(s, 'riser'));
  const mesh = prismSides(poly, base, base + Math.max(0.5, H), () => side, top, null, { sideSurface: () => `${s.id}:riser`, topSurface: `${s.id}:tread` });
  if (mesh) ctx.add(mesh, meta);
  if (s.railLeft) {
    const accs = newRailAccs();
    const spec = { ...railSpecOf(ctx.plan, s), bottomRail: true, maxPostSpacing: 72 };
    for (const e of openLandingEdges(ctx.plan, info)) {
      const a = add(e.a, scale(e.inward, RAIL_INSET));
      const b = add(e.b, scale(e.inward, RAIL_INSET));
      const y = base + H;
      buildRailRun(accs, [{ a, b, ya: y, yb: y, floorAt: () => y, spacing: 4 }], [
        { p: a, y0: y, ref: y },
        { p: b, y0: y, ref: y },
      ], spec);
    }
    emit(ctx, s, accs, meta);
  }
}

// ---------------------------------------------------------------------------
// Walk-through

function addWalk(ctx: Build3DContext, info: StairInfo): void {
  const { L, h, f } = info;
  const base = h.base;
  for (const r of L.walk) {
    const poly = r.poly;
    ctx.addWalkSurface({
      contains: (p) => pointInPolygon(toLocal(f, p), poly),
      heightAt: (p) => base + r.height(toLocal(f, p)),
    });
  }
}

function addBlockers(ctx: Build3DContext, info: StairInfo): void {
  const { s, L, h, f } = info;
  const base = h.base;
  const RH = s.railHeight ?? 36;
  if (s.type === 'landing') {
    const poly = footprint(L)[0].map((p) => toPlan(f, p));
    for (let i = 0; i < poly.length; i++) ctx.addBlocker({ a: poly[i], b: poly[(i + 1) % poly.length], thickness: 1, y0: base, y1: base + L.rise + (s.railLeft ? RH : 0) });
    return;
  }
  const sides: [SidePath, boolean][] = [
    [L.left, s.railLeft !== false],
    [L.right, s.railRight !== false],
  ];
  for (const [side, rail] of sides) {
    for (const seg of side.segs) {
      const len = dist(seg.a, seg.b);
      const k = Math.max(1, Math.ceil(len / 12));
      for (let i = 0; i < k; i++) {
        const t0 = i / k;
        const t1 = (i + 1) / k;
        const ha = seg.ha + (seg.hb - seg.ha) * t0;
        const hb = seg.ha + (seg.hb - seg.ha) * t1;
        const lo = s.type === 'ramp' ? Math.min(ha, hb) - 2 : surfaceUnder(Math.min(ha, hb), L.rH, seg.kind) - 10;
        const hi = Math.max(ha, hb) + (rail ? RH : 2);
        const a = toPlan(f, add(seg.a, scale(sub(seg.b, seg.a), t0)));
        const b = toPlan(f, add(seg.a, scale(sub(seg.b, seg.a), t1)));
        ctx.addBlocker({ a, b, thickness: rail ? 3 : 1.5, y0: base + Math.max(0, lo), y1: base + hi });
      }
    }
  }
}

// ---------------------------------------------------------------------------
// Stairwell guards on the floor above

export function buildGuards(ctx: Build3DContext, level: Level, well: Stairwell): void {
  if (!well.guards.length) return;
  const d = ctx.plan;
  const byStair = new Map<string, { segs: RailSeg3[]; posts: RailPost[] }>();
  const y = level.elevation;
  for (const g of well.guards) {
    const a = add(g.a, scale(g.out, RAIL_INSET));
    const b = add(g.b, scale(g.out, RAIL_INSET));
    let e = byStair.get(g.stairId);
    if (!e) byStair.set(g.stairId, (e = { segs: [], posts: [] }));
    e.segs.push({ a, b, ya: y, yb: y, floorAt: () => y, spacing: 4 });
    e.posts.push({ p: a, y0: y, ref: y }, { p: b, y0: y, ref: y });
    ctx.addBlocker({ a, b, thickness: 3.5, y0: y, y1: y + 36 });
  }
  for (const [id, e] of byStair) {
    const s = stairsOf(d).find((x) => x.id === id);
    if (!s) continue;
    const accs = newRailAccs();
    const spec = { ...railSpecOf(d, s), postSize: 3.5, bottomRail: true, maxPostSpacing: 72 };
    buildRailRun(accs, e.segs, e.posts, spec);
    emit(ctx, s, accs, { layer: 'railings', ref: { type: 'stair', id: s.id }, levelId: level.id });
  }
}

/** Every stair's 3D on every level, plus stairwell guards. */
export function buildAllStairs(ctx: Build3DContext, app: App): void {
  const d = ctx.plan;
  for (const s of stairsOf(d)) {
    try {
      buildStair(ctx, stairInfo(d, s));
    } catch (err) {
      console.error(`Stair ${s.id} failed to build`, err);
    }
  }
  for (const level of d.levels) buildGuards(ctx, level, stairwellOf(app, level));
}

