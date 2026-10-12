// Roof framing from the roof planes (core/shared.ts RoofPlane): rafters on
// centre perpendicular to each plane's baseline, clipped to the plane's
// outline; a ridge board along ridges, hip and valley rafters (one size up)
// along the other sloped edges, subfascia along eaves and collar ties between
// opposing rafters. Planes framed with trusses get king-post or Fink trusses
// (common, mono and jack) instead of rafters, ridge boards and collar ties.

import { add, cross, dot, labelPoint, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import type { EntityRef } from '../../core/drawing';
import type { PlanStore } from '../../core/model';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { deepestFitting, LUMBER_ORDER, lumber, sizeAtLeast, sizeForDepth, sizeUp } from './lumber';
import { at3, cross3, dir3, norm3, sub3, UP, dot3, scale3, type DirectionNote, type Member, type MemberRole, type V3 } from './members';
import { referenceMarker } from './floors';
import { clipLine, layoutPositions, subtractIntervals } from './poly';
import type { FramingSettings } from './settings';

export type EdgeClass = 'eave' | 'ridge' | 'rake' | 'hip' | 'valley';

/** Unit vector along a plane's baseline, perpendicular to `up`. */
export function baselineDir(p: RoofPlane): Vec2 {
  const up = norm(p.up);
  let t = norm(sub(p.baseB, p.baseA));
  t = norm(sub(t, scale(up, dot(t, up))));
  if (t.x === 0 && t.y === 0) t = perp(up);
  return t;
}

/** Classify each outline edge of a roof plane (edge i runs outline[i] -> outline[i+1]). */
export function classifyEdges(p: RoofPlane): EdgeClass[] {
  const o = p.outline;
  const up = norm(p.up);
  const t = baselineDir(p);
  const sign = polygonArea(o) >= 0 ? 1 : -1;
  return o.map((a, i) => {
    const b = o[(i + 1) % o.length];
    const e = norm(sub(b, a));
    const nIn = scale(perp(e), sign);
    const k = dot(nIn, up);
    if (Math.abs(dot(e, t)) > 0.985) return k > 0 ? 'eave' : 'ridge';
    if (Math.abs(dot(e, up)) > 0.985) return 'rake';
    return k < 0 ? 'hip' : 'valley';
  });
}

/** Rafter size for a plane: from rafterDepth, else the deepest lumber fitting the roof thickness (2x6–2x12). */
export function rafterSizeOf(p: RoofPlane): string {
  if (p.rafterDepth && p.rafterDepth > 1) return sizeForDepth(p.rafterDepth);
  const cos = 1 / Math.sqrt(1 + (p.pitch / 12) ** 2);
  if (!(p.thickness > 0)) return '2x8';
  const fit = deepestFitting(p.thickness * cos - 1);
  return LUMBER_ORDER.indexOf(fit) < LUMBER_ORDER.indexOf('2x6') ? '2x6' : fit;
}

interface SharedEdge {
  kind: 'ridge' | 'hip' | 'valley';
  a: Vec2;
  b: Vec2;
  planes: RoofPlane[];
  /** Top-of-framing heights at a and b. */
  ya: number;
  yb: number;
  size: string;
  trusses: boolean;
}

function sameLine(e: SharedEdge, a: Vec2, b: Vec2): boolean {
  const d = norm(sub(e.b, e.a));
  const d2 = norm(sub(b, a));
  if (Math.abs(cross(d, d2)) > 0.02) return false;
  const off = (p: Vec2): number => Math.abs(cross(sub(p, e.a), d));
  if (off(a) > 2 || off(b) > 2) return false;
  const L = Math.hypot(e.b.x - e.a.x, e.b.y - e.a.y);
  const s0 = Math.min(dot(sub(a, e.a), d), dot(sub(b, e.a), d));
  const s1 = Math.max(dot(sub(a, e.a), d), dot(sub(b, e.a), d));
  const overlap = Math.min(L, s1) - Math.max(0, s0);
  return overlap > 0.5 * Math.min(L, s1 - s0);
}

/** Geometry helpers for one plane. */
function planeFrame(p: RoofPlane) {
  const up = norm(p.up);
  const t = baselineDir(p);
  const tan = p.pitch / 12;
  const cos = 1 / Math.sqrt(1 + tan * tan);
  const size = rafterSizeOf(p);
  const d = lumber(size).depth;
  const dV = d / cos;
  // Vertical depth of the assembly above the rafters (sheathing + roofing).
  const drop = Math.max(0, (p.thickness || 0) - dV);
  const topOf = (q: Vec2): number => roofHeightAt(p, q) - drop;
  const rOf = (q: Vec2): number => dot(sub(q, p.baseA), up);
  const sOf = (q: Vec2): number => dot(sub(q, p.baseA), t);
  return { up, t, tan, cos, size, d, dV, drop, topOf, rOf, sOf };
}

/**
 * The roof framing over a plan point: the highest roof plane containing it,
 * the top of its rafters there, the plane's cosine (vertical depth = depth /
 * cos) and rafter size. Null when no plane covers the point.
 */
export function roofFramingAt(store: PlanStore, q: Vec2): { plane: RoofPlane; top: number; cos: number; tan: number; up: Vec2; size: string; dV: number } | null {
  let best: { plane: RoofPlane; top: number; cos: number; tan: number; up: Vec2; size: string; dV: number } | null = null;
  for (const p of store.data.roofPlanes ?? []) {
    if (!Array.isArray(p.outline) || p.outline.length < 3 || !store.level(p.levelId)) continue;
    if (!pointInPolygon(q, p.outline) || (p.holes ?? []).some((h) => pointInPolygon(q, h))) continue;
    const f = planeFrame(p);
    const top = f.topOf(q);
    if (!best || top > best.top) best = { plane: p, top, cos: f.cos, tan: f.tan, up: f.up, size: f.size, dV: f.dV };
  }
  return best;
}

export interface RoofFramingResult {
  members: Member[];
  notes: DirectionNote[];
  roofAreas: { planeId: string; area: number }[];
  trusses: { label: string; span: number; count: number }[];
  /** Plane ids framed with trusses (their bottom chords replace ceiling joists). */
  trussPlanes: RoofPlane[];
}

export interface RoofFramingOptions {
  /** Selection ref for a roof plane's members (when the roofs feature registers an entity type). */
  planeRef?: (id: string) => EntityRef | undefined;
}

/** A member whose depth runs perpendicular to its axis in the vertical plane through it. */
export function sloped(role: MemberRole, size: string, a: V3, b: V3, width: number, depth: number, levelId: string, ref: EntityRef | undefined, plumb = true): Member {
  const axis = norm3(sub3(b, a));
  let D = norm3(sub3(UP, scale3(axis, dot3(UP, axis))));
  if (D.x === 0 && D.y === 0 && D.z === 0) D = { x: 1, y: 0, z: 0 };
  return { role, group: 'roof', size, a, b, width, depth, depthDir: D, plumb, levelId, planLevelId: levelId, ref };
}

/** Roof framing for every roof plane in the plan. */
export function frameRoofs(store: PlanStore, s: FramingSettings, opts: RoofFramingOptions = {}): RoofFramingResult {
  const planes = (store.data.roofPlanes ?? []).filter((p) => Array.isArray(p.outline) && p.outline.length >= 3 && store.level(p.levelId));
  const res: RoofFramingResult = { members: [], notes: [], roofAreas: [], trusses: [], trussPlanes: [] };
  if (!planes.length) return res;

  // Shared ridges, hips and valleys (each built once even though two planes have the edge).
  const shared: SharedEdge[] = [];
  const classes = new Map<string, EdgeClass[]>();
  for (const p of planes) {
    const cls = classifyEdges(p);
    classes.set(p.id, cls);
    const f = planeFrame(p);
    const trusses = p.framing === 'trusses';
    p.outline.forEach((a, i) => {
      const k = cls[i];
      if (k !== 'ridge' && k !== 'hip' && k !== 'valley') return;
      const b = p.outline[(i + 1) % p.outline.length];
      if (Math.hypot(b.x - a.x, b.y - a.y) < 3) return;
      const hit = shared.find((e) => e.kind === k && sameLine(e, a, b));
      if (hit) {
        if (!hit.planes.includes(p)) hit.planes.push(p);
        // Grow to the union of both edges.
        const d = norm(sub(hit.b, hit.a));
        const ts = [0, dot(sub(hit.b, hit.a), d), dot(sub(a, hit.a), d), dot(sub(b, hit.a), d)];
        const lo = Math.min(...ts);
        const hi = Math.max(...ts);
        const base = hit.a;
        const ya = hit.ya;
        const slope = (hit.yb - hit.ya) / Math.max(1e-6, Math.hypot(hit.b.x - hit.a.x, hit.b.y - hit.a.y));
        hit.a = add(base, scale(d, lo));
        hit.b = add(base, scale(d, hi));
        hit.ya = ya + slope * lo;
        hit.yb = ya + slope * hi;
        return;
      }
      // Hips and valleys are one size up from the rafters; a ridge board is also at least as deep as their plumb cut.
      const up1 = sizeUp(f.size);
      const plumbCut = sizeAtLeast(f.dV);
      const size = k === 'ridge' && LUMBER_ORDER.indexOf(plumbCut) > LUMBER_ORDER.indexOf(up1) ? plumbCut : up1;
      shared.push({ kind: k, a, b, planes: [p], ya: f.topOf(a), yb: f.topOf(b), size, trusses });
    });
  }
  const partnerAcross = (p: RoofPlane, a: Vec2, b: Vec2): RoofPlane | undefined => {
    const e = shared.find((x) => x.kind === 'ridge' && sameLine(x, a, b));
    return e?.planes.find((q) => q !== p && dot(norm(q.up), norm(p.up)) < -0.5);
  };

  for (const p of planes) {
    try {
      const before = res.members.length;
      frameRoofPlane(store, p, classes.get(p.id)!, s, opts, res, partnerAcross);
      for (let i = before; i < res.members.length; i++) res.members[i].owner ??= `roof:${p.id}`;
    } catch (err) {
      console.error('Framing a roof plane failed', err);
    }
  }

  // Ridge boards (rafter roofs only), hips and valleys.
  for (const e of shared) {
    const p = e.planes[0];
    const ref = opts.planeRef?.(p.id);
    const lum = lumber(e.size);
    const run = Math.hypot(e.b.x - e.a.x, e.b.y - e.a.y);
    if (run < 3) continue;
    const owner = `roof:${p.id}`;
    if (e.kind === 'ridge') {
      if (e.planes.every((q) => q.framing === 'trusses') || !s.ridgeBoard) continue;
      const y = Math.max(e.ya, e.yb) - lum.depth / 2;
      res.members.push({
        role: 'ridge',
        group: 'roof',
        size: e.size,
        a: at3(e.a, y),
        b: at3(e.b, y),
        width: 1.5,
        depth: lum.depth,
        depthDir: UP,
        levelId: p.levelId,
        planLevelId: p.levelId,
        ref,
        owner,
      });
      continue;
    }
    // Hip / valley: top edge on the line where the planes meet, plumb-cut ends.
    const slope = (e.yb - e.ya) / run;
    const cosH = 1 / Math.sqrt(1 + slope * slope);
    const dropC = lum.depth / cosH / 2;
    const m = sloped(e.kind, e.size, at3(e.a, e.ya - dropC), at3(e.b, e.yb - dropC), 1.5, lum.depth, p.levelId, ref);
    m.owner = owner;
    res.members.push(m);
  }
  return res;
}

function frameRoofPlane(
  store: PlanStore,
  p: RoofPlane,
  cls: EdgeClass[],
  s: FramingSettings,
  opts: RoofFramingOptions,
  res: RoofFramingResult,
  partnerAcross: (p: RoofPlane, a: Vec2, b: Vec2) => RoofPlane | undefined,
): void {
  const f = planeFrame(p);
  const o = p.outline;
  const ref = opts.planeRef?.(p.id);
  const levelId = p.levelId;
  const trusses = p.framing === 'trusses' && f.tan > 0.05;
  if (trusses) res.trussPlanes.push(p);
  const spacing = s.rafterSpacing;
  const lum = lumber(f.size);
  const edgeDir = (i: number): Vec2 => norm(sub(o[(i + 1) % o.length], o[i]));

  // Sloped area for sheathing.
  const holeArea = (p.holes ?? []).reduce((sum, h) => sum + Math.abs(polygonArea(h)), 0);
  res.roofAreas.push({ planeId: p.id, area: Math.max(0, Math.abs(polygonArea(o)) - holeArea) / f.cos });

  let smin = Infinity;
  let smax = -Infinity;
  for (const q of o) {
    smin = Math.min(smin, f.sOf(q));
    smax = Math.max(smax, f.sOf(q));
  }
  /** Pull an end back from the member it meets (ridge board, hip, subfascia, hole header). */
  const pullBack = (edge: number): number => {
    if (edge < 0) return 3;
    const k = cls[edge];
    const sin = Math.max(0.2, Math.abs(cross(f.up, edgeDir(edge))));
    if (k === 'ridge') return trusses || !s.ridgeBoard ? 0 : 0.75;
    if (k === 'hip' || k === 'valley') return 0.75 / sin;
    if (k === 'eave') return s.subfascia ? 1.5 : 0;
    return 0;
  };
  const point = (sAt: number, r: number): Vec2 => add(add(p.baseA, scale(f.t, sAt)), scale(f.up, r));
  const chordSize = trusses ? s.trussChord : f.size;
  const chord = lumber(chordSize);
  const chordDV = chord.depth / f.cos;
  /** Centre-line height of a sloped member of vertical depth dv whose top is on the framing top. */
  const centreY = (q: Vec2, dv: number): number => f.topOf(q) - dv / 2;

  // Truss bearing: the plate height of the level's exterior walls.
  const level = store.level(levelId)!;
  const ext = store.exteriorWalls(levelId);
  const plate = level.elevation + (ext.length ? Math.max(...ext.map((w) => w.height)) : level.height);

  const holes = p.holes ?? [];
  // Lay out over the building (the baseline spans the supporting wall) from its ends; rake
  // overhangs beyond it get a fly rafter at the outline edge.
  const baseLen = dot(sub(p.baseB, p.baseA), f.t);
  let lo = Math.max(smin, Math.min(0, baseLen));
  let hi = Math.min(smax, Math.max(0, baseLen));
  if (hi - lo < 12) {
    lo = smin;
    hi = smax;
  }
  // Use Framing Reference: rafters on layout from the marker (or 0,0) instead of from the plane's ends.
  const marker = s.roofFramingRef ? referenceMarker(store, levelId) ?? { x: 0, y: 0 } : null;
  const lines: { sp: number; overhang: boolean }[] = layoutPositions(lo, hi, spacing, 1.5, marker ? f.sOf(marker) : lo).map((sp) => ({ sp, overhang: false }));
  if (lo - smin > 3) lines.unshift({ sp: smin + 0.75, overhang: true });
  if (smax - hi > 3) lines.push({ sp: smax - 0.75, overhang: true });
  const tieEvery = Math.max(1, Math.round(48 / spacing));
  let index = 0;
  for (const { sp, overhang } of lines) {
    const origin = point(sp, 0);
    const cut = holes.flatMap((h) => clipLine(origin, f.up, h).map((iv) => ({ t0: iv.t0 - 3, t1: iv.t1 + 3 })));
    for (const iv of subtractIntervals(clipLine(origin, f.up, o), cut)) {
      const r0 = iv.t0 + pullBack(iv.e0);
      const r1 = iv.t1 - pullBack(iv.e1);
      if (r1 - r0 < 6) continue;
      const q0 = point(sp, r0);
      const q1 = point(sp, r1);
      const highOnRidge = iv.e1 >= 0 && cls[iv.e1] === 'ridge';
      const lowOnEave = iv.e0 >= 0 && cls[iv.e0] === 'eave';
      if (!trusses) {
        res.members.push(sloped('rafter', f.size, at3(q0, centreY(q0, f.dV)), at3(q1, centreY(q1, f.dV)), lum.width, lum.depth, levelId, ref));
        // Collar ties every ~48" between opposing rafters, in the upper third.
        if (s.collarTies && highOnRidge && !overhang && index % tieEvery === 0) {
          const ea = o[iv.e1];
          const eb = o[(iv.e1 + 1) % o.length];
          const q = partnerAcross(p, ea, eb);
          if (q && p.id < q.id) collarTie(res, p, q, f, sp, iv.t1, levelId, ref);
        }
      } else {
        const partner = partnerAcross(p, o[Math.max(0, iv.e1)], o[(Math.max(0, iv.e1) + 1) % o.length]);
        // Rake overhangs: a top chord only (fly rafter / ladder), no truss below it.
        frameTrussLine(res, p, f, sp, iv.t0, iv.t1, r0, r1, highOnRidge, lowOnEave && !overhang, plate, chordSize, chordDV, levelId, ref, partner);
      }
    }
    if (!overhang) index += 1;
  }

  // Lookouts (Chief: Roof Lookouts) carry gable overhangs: 2x4s on edge from the fly
  // rafter back over the gable wall to the second rafter inside, on lookout spacing up the slope.
  if (!trusses && s.lookouts) {
    const inner = lines.filter((l) => !l.overhang);
    const look = lumber('2x4');
    for (const fly of lines.filter((l) => l.overhang)) {
      const dirIn = inner.length && fly.sp < inner[0].sp ? 1 : -1;
      const ordered = dirIn > 0 ? inner : [...inner].reverse();
      const target = ordered[1] ?? ordered[0];
      if (!target) continue;
      const s0 = fly.sp + dirIn * 0.75;
      const s1 = target.sp - dirIn * 0.75;
      if (Math.abs(s1 - s0) < 6) continue;
      for (const iv of clipLine(point(fly.sp, 0), f.up, o)) {
        // Start one spacing up from the eave (clear of the subfascia), stop short of the ridge.
        for (let r = iv.t0 + s.lookoutSpacing; r < iv.t1 - 6; r += s.lookoutSpacing) {
          const pa = point(s0, r);
          const pb = point(s1, r);
          // Level along the baseline: its top meets the sheathing at the downhill face.
          const y = f.topOf(point(s0, r - look.width / 2)) - look.depth / 2;
          res.members.push({
            role: 'lookout',
            group: 'roof',
            size: '2x4',
            a: at3(pa, y),
            b: at3(pb, y),
            width: look.width,
            depth: look.depth,
            depthDir: UP,
            levelId,
            planLevelId: levelId,
            ref,
          });
        }
      }
    }
  }

  // Subfascia along the eaves (outer face flush with the outline).
  o.forEach((a, i) => {
    if (cls[i] !== 'eave' || !s.subfascia) return;
    const b = o[(i + 1) % o.length];
    const e = norm(sub(b, a));
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    if (len < 6) return;
    const sign = polygonArea(o) >= 0 ? 1 : -1;
    const nIn = scale(perp(e), sign);
    const prev = cls[(i - 1 + o.length) % o.length];
    const next = cls[(i + 1) % o.length];
    // At hips the neighbouring plane's subfascia runs through on the more horizontal eave.
    const vertical = Math.abs(e.x) < Math.abs(e.y);
    const back0 = (prev === 'hip' || prev === 'valley') && vertical ? 1.5 : 0;
    const back1 = (next === 'hip' || next === 'valley') && vertical ? 1.5 : 0;
    const a2 = add(add(a, scale(e, back0)), scale(nIn, 0.75));
    const b2 = add(add(b, scale(e, -back1)), scale(nIn, 0.75));
    const top = f.topOf(a);
    const depth = lum.depth;
    res.members.push({
      role: 'subfascia',
      group: 'roof',
      size: f.size,
      a: at3(a2, top - depth / 2),
      b: at3(b2, top - depth / 2),
      width: 1.5,
      depth,
      depthDir: UP,
      levelId,
      planLevelId: levelId,
      ref,
    });
  });

  // Hole headers (skylights, chimneys): doubled across the rafters.
  for (const h of holes) {
    for (let i = 0; i < h.length; i++) {
      const a = h[i];
      const b = h[(i + 1) % h.length];
      const e = norm(sub(b, a));
      if (Math.abs(dot(e, f.t)) < 0.9) continue;
      const mid = scale(add(a, b), 0.5);
      // Outward from the hole's centre.
      const c = h.reduce((acc, q) => add(acc, scale(q, 1 / h.length)), { x: 0, y: 0 });
      const out = dot(sub(mid, c), f.up) >= 0 ? f.up : scale(f.up, -1);
      for (const k of [0, 1]) {
        const off = scale(out, 0.75 + 1.5 * k);
        const pa = add(a, off);
        const pb = add(b, off);
        res.members.push({
          role: 'hole-header',
          group: 'roof',
          size: f.size,
          a: at3(pa, centreY(pa, f.dV)),
          b: at3(pb, centreY(pb, f.dV)),
          width: 1.5,
          depth: lum.depth,
          depthDir: norm3({ x: -f.tan * f.up.x, y: 1, z: -f.tan * f.up.y }),
          levelId,
          planLevelId: levelId,
          ref,
        });
      }
    }
  }

  // Plan note.
  const run = Math.max(...o.map(f.rOf)) - Math.min(...o.map(f.rOf));
  res.notes.push({
    planLevelId: levelId,
    at: labelPoint(o),
    dir: f.up,
    length: Math.max(24, Math.min(run * 0.5, 96)),
    label: trusses ? `Trusses @ ${spacing}" O.C.` : `${lum.label} rafters @ ${spacing}" O.C.`,
    kind: 'roof',
    owner: `roof:${p.id}`,
    region: o,
  });
}

/** A collar tie beside rafter line `sp` of plane p, reaching the opposing plane q. */
function collarTie(res: RoofFramingResult, p: RoofPlane, q: RoofPlane, f: ReturnType<typeof planeFrame>, sp: number, rRidge: number, levelId: string, ref: EntityRef | undefined): void {
  const g = planeFrame(q);
  const linePt = (r: number): Vec2 => add(add(p.baseA, scale(f.t, sp + 1.5)), scale(f.up, r));
  const yRidge = f.topOf(linePt(rRidge));
  const yEave = f.topOf(linePt(0));
  const rise = yRidge - yEave;
  if (rise < 36) return;
  const tie = lumber('2x6');
  const yTop = yRidge - Math.max(rise / 3, 16);
  // Where the tie's top edge meets each rafter's top.
  const rP = f.tan > 1e-6 ? (yTop - yEave) / f.tan : rRidge - 12;
  const h0 = g.topOf(linePt(0));
  const k = (q.pitch / 12) * dot(norm(q.up), f.up);
  if (Math.abs(k) < 1e-6) return;
  const rQ = (yTop - h0) / k;
  if (!(rQ - rP > 24)) return;
  const y = yTop - tie.depth / 2;
  res.members.push({
    role: 'collar-tie',
    group: 'roof',
    size: '2x6',
    a: at3(linePt(rP), y),
    b: at3(linePt(rQ), y),
    width: 1.5,
    depth: tie.depth,
    depthDir: UP,
    levelId,
    planLevelId: levelId,
    ref,
  });
}

/** One truss half (or mono/jack truss) along rafter line `sp`. */
function frameTrussLine(
  res: RoofFramingResult,
  p: RoofPlane,
  f: ReturnType<typeof planeFrame>,
  sp: number,
  rLow: number,
  rHigh: number,
  r0: number,
  r1: number,
  highOnRidge: boolean,
  lowOnEave: boolean,
  plate: number,
  chordSize: string,
  chordDV: number,
  levelId: string,
  ref: EntityRef | undefined,
  partner: RoofPlane | undefined,
): void {
  const chord = lumber(chordSize);
  const pt = (r: number): Vec2 => add(add(p.baseA, scale(f.t, sp)), scale(f.up, r));
  const tcCentre = (r: number): number => f.topOf(pt(r)) - chordDV / 2;
  const tcBottom = (r: number): number => f.topOf(pt(r)) - chordDV;
  const top = sloped('truss-chord', chordSize, at3(pt(r0), tcCentre(r0)), at3(pt(r1), tcCentre(r1)), chord.width, chord.depth, levelId, ref);
  top.chord = 'top';
  res.members.push(top);
  if (!lowOnEave) return;
  const bcTop = plate + chord.depth;
  // Heel: where the top chord's underside meets the bottom chord (or the wall line for raised heels).
  let rHeel = (bcTop - (f.topOf(pt(0)) - chordDV)) / f.tan;
  const raised = rHeel < 0;
  rHeel = Math.max(rHeel, Math.max(0, rLow + 1.5));
  const rPeak = highOnRidge ? rHigh : r1;
  if (rPeak - rHeel < 24) return;
  const tW = dir3(f.t);
  const web = (a: V3, b: V3): void => {
    if (Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z) < 3) return;
    const axis = norm3(sub3(b, a));
    let D = norm3(cross3(tW, axis));
    if (D.y < 0) D = scale3(D, -1);
    res.members.push({ role: 'truss-web', group: 'roof', size: chordSize, a, b, width: chord.width, depth: chord.depth, depthDir: D, levelId, planLevelId: levelId, ref });
  };
  const bc: Member = {
    role: 'truss-chord',
    group: 'roof',
    size: chordSize,
    a: at3(pt(rHeel), plate + chord.depth / 2),
    b: at3(pt(rPeak), plate + chord.depth / 2),
    width: chord.width,
    depth: chord.depth,
    depthDir: UP,
    levelId,
    planLevelId: levelId,
    ref,
    chord: 'bottom',
  };
  res.members.push(bc);
  if (raised) web(at3(pt(rHeel + 0.75), bcTop), at3(pt(rHeel + 0.75), tcBottom(rHeel + 0.75)));
  const H = rPeak - rHeel;
  const span = partner && highOnRidge ? 2 * H : H;
  const first = !partner || !highOnRidge || p.id < partner.id;
  if (highOnRidge && partner) {
    if (span <= 192) {
      if (first) web(at3(pt(rPeak), bcTop), at3(pt(rPeak), f.topOf(pt(rPeak)) - chordDV));
    } else {
      const rb = rHeel + (2 * H) / 3;
      const rt = rHeel + H / 2;
      web(at3(pt(rb), bcTop), at3(pt(rt), tcBottom(rt)));
      web(at3(pt(rb), bcTop), at3(pt(rPeak - 1), tcBottom(rPeak - 1)));
    }
  } else {
    // Mono / jack truss: a vertical at the high end, and a diagonal on longer spans.
    const rEnd = rPeak - 0.75;
    if (tcBottom(rEnd) - bcTop > 4) web(at3(pt(rEnd), bcTop), at3(pt(rEnd), tcBottom(rEnd)));
    if (H > 120) web(at3(pt(rEnd), bcTop), at3(pt(rHeel + H / 2), tcBottom(rHeel + H / 2)));
  }
  if (first) {
    const total = Math.round(span);
    const ft = Math.floor(total / 12);
    const inch = total - ft * 12;
    const label = `${highOnRidge && partner ? 'Common' : 'Mono/jack'} truss, ${ft}'${inch ? `-${inch}"` : ''} span, ${Math.round(p.pitch * 100) / 100}/12`;
    // The truss is counted by its first half's bottom chord (so built-once trusses still count).
    bc.truss = { label, span };
    const row = res.trusses.find((x) => x.label === label);
    if (row) row.count += 1;
    else res.trusses.push({ label, span, count: 1 });
  }
}

