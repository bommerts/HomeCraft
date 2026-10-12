// 3D for stairs, ramps and landings: treads with nosing, risers, a carpet
// runner, stringers (closed skirts, open cut stringers or a centre beam), a
// skirt under the stair (Open Underneath off), landings on posts, railings
// per section, the spiral centre column, the top landing's nosing; stairwell
// guard railings on the floor above (lined up with the stair's railings);
// walk-through surfaces that climb smoothly, and blockers.

import { prismSides } from '../../core/build3d';
import { add, dist, dot, norm, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level, PlanData } from '../../core/model';
import type { App } from '../../core/app';
import { roomKind, type Build3DContext, type MeshMeta } from '../../core/registry';
import { dirToPlan, footprint, surfaceUnder, toLocal, toPlan, type FlightPiece, type SidePath, type SideSeg } from './layout';
import { stairInfo, stairsOf, stairsOn, type StairInfo } from './heights';
import { MeshAcc } from './mesh';
import { HANDRAIL_HEIGHT, HANDRAIL_WIDTH, NEWEL_WIDTH, STRINGER_ABOVE, STRINGER_BELOW, stairDefaults, type RailStyle, type Stair } from './model';
import { buildRailRun, newRailAccs, type RailAccs, type RailPost, type RailSeg3, type RailSpec } from './rails3d';
import { stairMaterial, type StairSlot } from './materials';
import { guardingWalls, stairRails } from './railsides';
import { stairwellFor, subtractIntervals, type GuardRun, type Stairwell } from './stairwell';

const RAIL_INSET = 1.75;
const RUNNER_T = 0.375;

// ---------------------------------------------------------------------------
// Stairwell cache (holes are asked for by the floors and ceilings builders too)

let wellCache: { rev: number; data: PlanData | null; map: Map<string, Stairwell> } = { rev: -1, data: null, map: new Map() };

/** The stairwell openings and guards of a level (cached per plan revision). */
export function stairwellOf(app: App, level: Level): Stairwell {
  const rev = app.store.revision;
  if (wellCache.rev !== rev || wellCache.data !== app.store.data) wellCache = { rev, data: app.store.data, map: new Map() };
  let w = wellCache.map.get(level.id);
  if (!w) {
    // Guards stand on floor: Open Below rooms have none.
    const rooms = app.store.rooms(level.id).filter((r) => roomKind(r) !== 'open-below').map((r) => r.center);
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
  runner: MeshAcc;
}

const newAccs = (): Accs => ({ tread: new MeshAcc(), riser: new MeshAcc(), stringer: new MeshAcc(), runner: new MeshAcc(), ...newRailAccs() });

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
function skirtProfile(len: number, ya: number, yb: number, floor: number, above: number, below: number): Vec2[] {
  const T0 = ya + above;
  const T1 = yb + above;
  const B0 = ya - below;
  const B1 = yb - below;
  if (B0 >= floor) return [{ x: 0, y: B0 }, { x: len, y: B1 }, { x: len, y: T1 }, { x: 0, y: T0 }];
  if (B1 > floor) {
    const uh = (len * (floor - B0)) / (B1 - B0);
    return [{ x: 0, y: floor }, { x: uh, y: floor }, { x: len, y: B1 }, { x: len, y: T1 }, { x: 0, y: T0 }];
  }
  return [{ x: 0, y: floor }, { x: len, y: floor }, { x: len, y: T1 }, { x: 0, y: T0 }];
}

/** Cut (sawtooth) stringer profile under a flight of m treads starting at tread j0. */
function sawtoothProfile(t: number, m: number, j0: number, rH: number, tt: number, base: number, below = 4.5): Vec2[] {
  const floor = base + j0 * rH;
  const pts: Vec2[] = [{ x: 0, y: floor }];
  for (let i = 0; i < m; i++) {
    const top = base + (j0 + 1 + i) * rH - tt;
    pts.push({ x: i * t, y: top }, { x: (i + 1) * t, y: top });
  }
  const bottomAt = (u: number): number => base + (j0 + u / t) * rH - tt - below;
  const uh = t * ((floor - base + tt + below) / rH - j0);
  if (uh < m * t) pts.push({ x: m * t, y: bottomAt(m * t) }, { x: uh, y: floor });
  else pts.push({ x: m * t, y: floor });
  return pts;
}

// ---------------------------------------------------------------------------
// Rails along a stair side

function railRunForSide(info: StairInfo, side: SidePath, accs: RailAccs, spec: RailSpec, inset: number, landingDelta = 0): void {
  const { s, L, f, h } = info;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const segs = side.segs;
  if (!segs.length) return;
  const perTread = Math.max(1, s.balustersPerTread ?? 2);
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
    const dh = kind === 'flat' ? landingDelta : 0;
    return {
      a: P(a),
      b: P(b),
      ya: base + seg.ha + dh,
      yb: base + seg.hb + dh,
      floorAt: (t: number) => base + surfaceUnder(seg.ha + (seg.hb - seg.ha) * t, L.rH, kind),
      spacing: kind === 'flight' ? (seg.t ?? 10) / perTread : kind === 'ramp' ? 4.5 : 4.25,
      sloped: kind !== 'flat',
      bottom: base + seg.floor,
    };
  });
  const posts: RailPost[] = side.posts.map((p) => {
    let q = p.p;
    const touching = segs.filter((sg) => dist(sg.a, p.p) < 0.5 || dist(sg.b, p.p) < 0.5);
    const ins: Vec2[] = [];
    for (const sg of touching) if (!ins.some((v) => !nonParallel(v, sg.inward))) ins.push(sg.inward);
    for (const v of ins) q = add(q, scale(v, inset));
    const dh = landingDelta > 0 && touching.some((sg) => sg.kind === 'flat') ? landingDelta : 0;
    return { p: P(q), y0: base + p.bottom, ref: base + p.top + dh };
  });
  buildRailRun(accs, segs3, posts, spec);
}

// ---------------------------------------------------------------------------
// One stair

export function railSpecOf(d: PlanData, s: Stair): RailSpec {
  const def = stairDefaults(d);
  const style: RailStyle = s.railStyle ?? def.railStyle;
  return {
    style,
    height: s.railHeight ?? def.railHeight,
    postSize: s.newelWidth ?? (s.type === 'spiral' ? 2 : NEWEL_WIDTH),
    bottomRail: false,
    maxPostSpacing: 0,
    newels: s.newels !== false,
    balusterSize: s.balusterWidth,
    railW: s.handrailWidth,
    railH: s.handrailHeight,
  };
}

/** Inset of a stair's railings from its edges (Railing panel: Horizontal Offset). */
export const railInsetOf = (s: Stair): number => (s.type === 'spiral' ? 1.5 : RAIL_INSET) + (s.railOffset ?? 0);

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
    buildTop(info, accs);
    buildRunner(info, accs);
    buildStringers(info, accs);
    if (s.openUnderneath === false) buildUnderSkirt(info, accs);
    if (s.type === 'spiral' && L.arc) {
      accs.newel.cylinder(P({ x: 0, y: 0 }), L.arc.r0, base, base + L.rise + (s.railHeight ?? 36) + 2, 20);
    }
    // Railings, per section.
    const spec = railSpecOf(ctx.plan, s);
    const rails = stairRails(ctx.plan, info);
    const dh = (s.landingRailHeight ?? spec.height) - spec.height;
    for (const side of [rails.left, rails.right]) if (side.segs.length) railRunForSide(info, side, accs, spec, railInsetOf(s), dh);
    buildWallRails(info, rails.wall, accs, spec);
  }
  emit(ctx, s, accs, meta);
  addWalk(ctx, info);
  addBlockers(ctx, info);
}

/** Clearance between a wall and a wall-mounted handrail. */
export const WALL_RAIL_CLEAR = 1.5;
/** Wall handrail brackets: at most this far apart. */
const BRACKET_SPACING = 48;

/** Railing at Wall: a handrail held off the wall on brackets, over each stretch of stair edge along a wall. */
function buildWallRails(info: StairInfo, segs: SideSeg[], accs: Accs, spec: RailSpec): void {
  if (!segs.length) return;
  const { f, h } = info;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const W = spec.railW ?? HANDRAIL_WIDTH;
  const RH = spec.railH ?? HANDRAIL_HEIGHT;
  const off = WALL_RAIL_CLEAR + W / 2;
  for (const seg of segs) {
    const len = dist(seg.a, seg.b);
    if (len < 1) continue;
    const a = P(add(seg.a, scale(seg.inward, off)));
    const b = P(add(seg.b, scale(seg.inward, off)));
    const ya = base + seg.ha + spec.height;
    const yb = base + seg.hb + spec.height;
    accs.rail.slab(a, b, W / 2, ya - RH, ya, yb - RH, yb);
    // Brackets from the wall face to the underside of the rail.
    const k = Math.max(2, Math.ceil(len / BRACKET_SPACING) + 1);
    for (let i = 0; i < k; i++) {
      const t = (i + 0.5) / k;
      const onEdge = add(seg.a, scale(sub(seg.b, seg.a), t));
      const y = ya + (yb - ya) * t - RH;
      accs.rail.slab(P(onEdge), P(add(onEdge, scale(seg.inward, off))), 0.375, y - 1.25, y, y - 1.25, y);
    }
  }
}

/** The last riser up to the floor (or landing) at the top, and the nosing on the platform edge. */
function buildTop(info: StairInfo, accs: Accs): void {
  const { s, L, h, f } = info;
  if (!L.treads.length) return;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const tt = L.treadThickness;
  const lastTop = L.treads.reduce((m, T) => Math.max(m, T.top), 0);
  if (L.rise - lastTop < 0.5) return;
  const a = P(L.top[0]);
  const b = P(L.top[1]);
  const last = L.treads.reduce((m, T) => (T.top > m.top ? T : m), L.treads[0]);
  // n points from the top edge back over the stair.
  const n = normalToward(a, b, centroidOf(last.poly.map(P)));
  const nosing = s.nosingAtTop !== false && s.nosing > 0;
  if (!s.openRisers && s.riserAtTop !== false) accs.riser.prism([a, b, add(b, scale(n, 0.75)), add(a, scale(n, 0.75))], base + lastTop, base + L.rise - (nosing ? tt : 0));
  if (nosing) {
    // A nosing on the platform edge, flush with the floor, overhanging the top riser.
    accs.tread.prism([a, b, add(b, scale(n, s.nosing)), add(a, scale(n, s.nosing))], base + L.rise - tt, base + L.rise);
  }
}

/** Carpet runner down the middle of the flights: on each tread and down each riser. */
function buildRunner(info: StairInfo, accs: Accs): void {
  const { s, L, h, f } = info;
  const rw = s.runnerWidth ?? 0;
  if (rw <= 0 || s.openRisers) return;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const tt = L.treadThickness;
  const tucked = s.runnerTucked !== false;
  const flights = L.pieces.filter((p): p is FlightPiece => p.kind === 'flight' && !p.ramp && p.m > 0);
  for (const p of flights) {
    const w = Math.min(rw, p.width);
    const x0 = (p.width - w) / 2;
    const at = (u: number, x: number): Vec2 => P(add(add(p.a, scale(p.dir, u)), scale(p.across, x)));
    for (let i = 0; i < p.m; i++) {
      const j = p.j0 + i;
      const top = base + (j + 1) * L.rH;
      // On the tread, wrapping the nosing.
      const u0 = i * p.t - s.nosing;
      const u1 = (i + 1) * p.t;
      accs.runner.prism([at(u0, x0), at(u0, x0 + w), at(u1, x0 + w), at(u1, x0)], top, top + RUNNER_T);
      // Down the riser below: tucked under the nosing, or dropping straight from it.
      const uf = tucked ? -RUNNER_T : -s.nosing - RUNNER_T;
      const ub = tucked ? 0 : -s.nosing;
      const y0 = base + j * L.rH;
      const y1 = tucked ? top - tt : top;
      if (y1 - y0 > 0.1)
        accs.runner.prism([at(i * p.t + uf, x0), at(i * p.t + uf, x0 + w), at(i * p.t + ub, x0 + w), at(i * p.t + ub, x0)], y0, y1);
    }
  }
  // Across landings between the flights.
  for (const T of L.treads) {
    if (!T.landing || s.type === 'spiral') continue;
    const piece = L.pieces[T.piece];
    if (!piece || piece.kind !== 'poly') continue;
    const c = centroidOf(T.poly);
    const inset = Math.max(0, (L.width - Math.min(rw, L.width)) / 2);
    const poly = T.poly.map((q) => {
      const d = sub(c, q);
      const len = Math.hypot(d.x, d.y) || 1;
      return P(add(q, scale(d, Math.min(inset * Math.SQRT2, len * 0.45) / len)));
    });
    accs.runner.prism(poly, base + T.top, base + T.top + RUNNER_T);
  }
}

function buildStringers(info: StairInfo, accs: Accs): void {
  const { s, L, h, f } = info;
  if (s.type === 'spiral') return;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const D = (v: Vec2): Vec2 => dirToPlan(f, v);
  const style = s.stringers ?? 'closed';
  const tt = L.treadThickness;
  const above = s.stringerAbove ?? STRINGER_ABOVE;
  const below = s.stringerBelow ?? STRINGER_BELOW;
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
        accs.stringer.profile(P(add(seg.a, scale(seg.inward, 1))), u, inward, 1.5, sawtoothProfile(seg.t, m, seg.j0, L.rH, tt, base, Math.max(2, below - 6.5)));
        continue;
      }
      // Closed skirt boards straddle the edge so the tread ends are housed in them.
      accs.stringer.profile(P(add(seg.a, scale(seg.inward, -0.75))), u, inward, 1.5, skirtProfile(len, base + seg.ha, base + seg.hb, base + seg.floor, above, below));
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

/** Open Underneath off: a single-faced skirt from the floor up to the stringers along both sides. */
function buildUnderSkirt(info: StairInfo, accs: Accs): void {
  const { s, L, h, f } = info;
  if (s.type === 'spiral') return;
  const base = h.base;
  const P = (p: Vec2): Vec2 => toPlan(f, p);
  const D = (v: Vec2): Vec2 => dirToPlan(f, v);
  const below = s.stringerBelow ?? STRINGER_BELOW;
  const inset = s.skirtInset ?? 0;
  for (const side of [L.left, L.right]) {
    for (const seg of side.segs) {
      const len = dist(seg.a, seg.b);
      if (len < 0.5) continue;
      const u = D(norm(sub(seg.b, seg.a)));
      const inward = D(seg.inward);
      const top0 = seg.kind === 'flat' ? seg.ha - 9 : seg.ha - below;
      const top1 = seg.kind === 'flat' ? seg.hb - 9 : seg.hb - below;
      if (Math.max(top0, top1) <= 0.5) continue;
      const prof = [
        { x: 0, y: base },
        { x: len, y: base },
        { x: len, y: base + Math.max(0, top1) },
        { x: 0, y: base + Math.max(0, top0) },
      ];
      accs.stringer.profile(P(add(seg.a, scale(seg.inward, inset + 0.75))), u, inward, 0.5, prof);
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
  const rails = stairRails(ctx.plan, info);
  for (const side3 of [rails.left, rails.right]) if (side3.segs.length) railRunForSide(info, side3, accs, { ...spec, maxPostSpacing: 72 }, railInsetOf(s));
  emit(ctx, s, accs, meta);
}

/** Landing edge `i` (counter-clockwise from the front): Front, Right, Back, Left. */
export const LANDING_EDGE_LABELS = ['Front edge', 'Right edge', 'Back edge', 'Left edge'];

/**
 * Edges of a landing with a railing: automatic edges are railed except where
 * a stair starts or ends and along walls; edges set to Has Railing / No
 * Railing (railEdges "edge:<i>") are railed in full or not at all.
 */
export function openLandingEdges(d: PlanData, info: StairInfo): { a: Vec2; b: Vec2; inward: Vec2; edge: number }[] {
  const { s, L, f } = info;
  const poly = footprint(L)[0].map((p) => toPlan(f, p));
  const others = stairsOn(d, s.levelId).filter((o) => o.id !== s.id && o.type !== 'landing');
  const ends: [Vec2, Vec2][] = [];
  for (const o of others) {
    const oi = stairInfo(d, o);
    ends.push([toPlan(oi.f, oi.L.bottom[0]), toPlan(oi.f, oi.L.bottom[1])], [toPlan(oi.f, oi.L.top[0]), toPlan(oi.f, oi.L.top[1])]);
  }
  const walls = guardingWalls(d, s.levelId);
  const c = centroidOf(poly);
  const out: { a: Vec2; b: Vec2; inward: Vec2; edge: number }[] = [];
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const len = dist(a, b);
    if (len < 1) continue;
    const mode = s.railEdges?.[`edge:${i}`];
    if (mode === 'off') continue;
    const inward = normalToward(a, b, c);
    if (mode === 'on') {
      out.push({ a, b, inward, edge: i });
      continue;
    }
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
      out.push({ a: add(a, scale(u, s0)), b: add(a, scale(u, s1)), inward, edge: i });
    }
  }
  return out;
}

/** Does a landing have railings at all (Railing on open sides, or any edge forced on)? */
export const landingRailed = (s: Stair): boolean => !!s.railLeft || Object.values(s.railEdges ?? {}).includes('on');

function buildLanding(ctx: Build3DContext, info: StairInfo, meta: MeshMeta): void {
  const { s, L, h, f } = info;
  const base = h.base;
  const H = L.rise;
  const poly = footprint(L)[0].map((p) => toPlan(f, p));
  const top = ctx.mat(`${s.id}:tread`, stairMaterial(s, 'tread'));
  const side = ctx.mat(`${s.id}:riser`, stairMaterial(s, 'riser'));
  const mesh = prismSides(poly, base, base + Math.max(0.5, H), () => side, top, null, { sideSurface: () => `${s.id}:riser`, topSurface: `${s.id}:tread` });
  if (mesh) ctx.add(mesh, meta);
  const accs = newRailAccs();
  const spec = { ...railSpecOf(ctx.plan, s), height: s.landingRailHeight ?? s.railHeight ?? stairDefaults(ctx.plan).railHeight, bottomRail: true, maxPostSpacing: 72 };
  const inset = RAIL_INSET + (s.railOffset ?? 0);
  for (const e of openLandingEdges(ctx.plan, info)) {
    if (!s.railLeft && s.railEdges?.[`edge:${e.edge}`] !== 'on') continue;
    const a = add(e.a, scale(e.inward, inset));
    const b = add(e.b, scale(e.inward, inset));
    const y = base + H;
    buildRailRun(accs, [{ a, b, ya: y, yb: y, floorAt: () => y, spacing: 4 }], [
      { p: a, y0: y, ref: y },
      { p: b, y0: y, ref: y },
    ], spec);
  }
  emit(ctx, s, accs, meta);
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
    for (let i = 0; i < poly.length; i++) ctx.addBlocker({ a: poly[i], b: poly[(i + 1) % poly.length], thickness: 1, y0: base, y1: base + L.rise + (landingRailed(s) ? RH : 0) });
    return;
  }
  const rails = stairRails(ctx.plan, info);
  // Low blockers along every edge; railings block up to the handrail.
  const strip = (segs: SideSeg[], rail: boolean): void => {
    for (const seg of segs) {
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
  };
  strip([...L.left.segs, ...L.right.segs], false);
  strip([...rails.left.segs, ...rails.right.segs], true);
}

// ---------------------------------------------------------------------------
// Stairwell guards on the floor above

export function buildGuards(ctx: Build3DContext, level: Level, well: Stairwell): void {
  if (!well.guards.length) return;
  const d = ctx.plan;
  const y = level.elevation;
  const byStair = new Map<string, GuardRun[]>();
  for (const g of well.guards) {
    let list = byStair.get(g.stairId);
    if (!list) byStair.set(g.stairId, (list = []));
    list.push(g);
    ctx.addBlocker({ a: g.ra, b: g.rb, thickness: 3.5, y0: y, y1: y + 36 });
  }
  for (const [id, runs] of byStair) {
    const s = stairsOf(d).find((x) => x.id === id);
    if (!s) continue;
    const accs = newRailAccs();
    const base = { ...railSpecOf(d, s), postSize: s.newelWidth ?? NEWEL_WIDTH, bottomRail: true, maxPostSpacing: 72 };
    const level3: { segs: RailSeg3[]; posts: RailPost[] } = { segs: [], posts: [] };
    for (const g of runs) {
      const len = dist(g.ra, g.rb);
      if (len < 0.5) continue;
      const at = (t: number): Vec2 => add(g.ra, scale(sub(g.rb, g.ra), t));
      const f = g.follow;
      // Over the stair's own railing: the guard's infill sits on its handrail.
      const top = (t: number): number => (f ? f.ya + (f.yb - f.ya) * t : -Infinity);
      let tc = 1;
      if (f && Math.abs(f.yb - f.ya) > 1e-6) tc = Math.max(0, Math.min(1, (y - f.ya) / (f.yb - f.ya)));
      else if (f && f.ya >= y) tc = 0;
      const below = f ? (f.yb >= f.ya ? [0, tc] : [tc, 1]) : [0, 1];
      const over = f ? (f.yb >= f.ya ? [tc, 1] : [0, tc]) : null;
      if (below[1] - below[0] > 1e-3) {
        const a = at(below[0]);
        const b = at(below[1]);
        level3.segs.push({ a, b, ya: y, yb: y, floorAt: () => y, spacing: 4 });
        // No post where the stair's handrail passes up through the guard.
        if (below[0] <= 1e-3 && g.postA) level3.posts.push({ p: a, y0: y, ref: y });
        if (below[1] >= 1 - 1e-3 && g.postB) level3.posts.push({ p: b, y0: y, ref: y });
      }
      if (over && over[1] - over[0] > 1e-3) {
        const t0 = over[0];
        const t1 = over[1];
        const a = at(t0);
        const b = at(t1);
        buildRailRun(
          accs,
          [{ a, b, ya: y, yb: y, floorAt: (t) => top(t0 + (t1 - t0) * t), spacing: 4 }],
          [...(t0 <= 1e-3 && g.postA ? [{ p: a, y0: top(t0), ref: y }] : []), ...(t1 >= 1 - 1e-3 && g.postB ? [{ p: b, y0: top(t1), ref: y }] : [])],
          { ...base, bottomRail: false, maxPostSpacing: 0 },
        );
      }
    }
    if (level3.segs.length) buildRailRun(accs, level3.segs, level3.posts, base);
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
