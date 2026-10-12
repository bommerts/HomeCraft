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
import { ccw, cleanPolygon, distToSegment, offsetEdges, regionsOf, unionByEdges, type Region } from './poly';
import { straightSkeleton, type SkEdge, type SkFace } from './skeleton';
import { roofSettings, verticalThickness, type RoofSettings, type WallRoofDirectives } from './types';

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
}

const MIN_PITCH = 0.25;
const clampPitch = (p: number): number => Math.max(MIN_PITCH, Math.min(48, p));

/** A temporary store over plan data (footprints, rooms, exterior walls) for code that only has PlanData. */
export function storeFor(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.data = d;
  return s;
}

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

/** Build the edge description for one region edge from the wall under it. */
function edgeFor(a: Vec2, b: Vec2, level: Level, walls: Wall[], upper: Vec2[][], rs: RoofSettings): RoofEdge {
  const baseFor = (h: number): number => level.elevation + h + verticalThickness(rs.roofThickness, rs.roofPitch);
  if (onPolygonEdges(upper, a, b)) {
    return { a, b, kind: 'upper', pitch: rs.roofPitch, overhang: 0, base: baseFor(level.height), changes: [], wallIds: [] };
  }
  const w = wallAlong(walls, a, b);
  const dir: WallRoofDirectives = w?.roof ?? {};
  const height = w?.height ?? level.height;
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
    };
  }
  if (dir.shedHigh) return { a, b, kind: 'shed', pitch: rs.roofPitch, overhang: dir.overhang ?? rs.eaveOverhang, base, changes: [], wallIds };
  const pitch = typeof dir.pitch === 'number' && dir.pitch >= 0 ? dir.pitch : rs.roofPitch;
  // Chief's "Same Roof Height at Exterior Walls": a steeper or shallower
  // plane gets a shorter or longer overhang so all eaves line up.
  const sameEave = pitch > 0.01 && rs.roofPitch > 0.01 ? Math.min(2, Math.max(0.25, rs.roofPitch / pitch)) : 1;
  const overhang = dir.overhang ?? rs.eaveOverhang * sameEave;
  const changes = dir.dutch ? [{ t: startAt, pitch: 0 }] : upperPitch ? [{ t: startAt, pitch: upperPitch }] : [];
  return { a, b, kind: 'eave', pitch, overhang, base, changes, wallIds };
}

const moving = (e: RoofEdge): boolean => e.kind === 'eave';
const len = (e: RoofEdge): number => dist(e.a, e.b);
const dirOf = (e: RoofEdge): Vec2 => norm(sub(e.b, e.a));

/** Merge collinear neighbours (the longer piece's rules win), drop tiny edges, bridge small alcoves. */
export function tidyEdges(input: RoofEdge[]): RoofEdge[] {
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
      if (len(cur) >= prev.overhang + next.overhang + 1) continue;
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
    material: rs.roofMaterial,
  };
}

const round = (x: number): number => Math.round(x * 1e4) / 1e4;

function regionArea(r: Region): number {
  return Math.abs(polygonArea(r.outer)) - r.holes.reduce((s, h) => s + Math.abs(polygonArea(h)), 0);
}

/** Roof planes for one region of a level. */
export function roofRegion(region: Region, level: Level, walls: Wall[], upper: Vec2[][], rs: RoofSettings): { drafts: PlaneDraft[]; ok: boolean } {
  const loops = [region.outer, ...region.holes];
  const edgeLoops = loops.map((loop) => tidyEdges(loop.map((a, i) => edgeFor(a, loop[(i + 1) % loop.length], level, walls, upper, rs))));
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
      material: rs.roofMaterial,
    };
    const cut = edgeLoops.slice(1).map(off).filter((h) => Math.abs(polygonArea(h)) > 1);
    if (cut.length) plane.cutouts = cut;
    return { drafts: [{ plane, key: keyFor(e0) }], ok: true };
  }

  const edges: SkEdge[] = [];
  const skLoops = edgeLoops.map((loop) =>
    loop.map((e) => {
      const n = perp(dirOf(e));
      const s = moving(e) ? 12 / clampPitch(e.pitch) : 0;
      edges.push({
        n,
        c: dot(e.a, n) - s * e.base,
        s,
        changes: e.kind === 'eave' || e.kind === 'gable' ? e.changes.map((ch) => ({ t: ch.t, s: ch.pitch > 0 ? 12 / clampPitch(ch.pitch) : 0 })) : [],
      });
      return { edge: edges.length - 1, p: e.a };
    }),
  );
  const t0 = Math.min(...movingEdges.map((e) => e.base));
  const result = straightSkeleton(edges, skLoops, t0);
  const covered = result.faces.reduce((s, f) => s + f.loops.reduce((a, l) => a + Math.abs(polygonArea(l)), 0), 0);
  const want = regionArea(region);
  const ok = result.ok && Math.abs(covered - want) <= Math.max(1, want * 0.005);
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
  return { drafts: mergeCoplanar(drafts), ok };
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

/**
 * The automatic roof for a whole plan (every level), with stable ids
 * derived from the walls that carry each plane.
 */
export function generateRoofPlanes(d: PlanData, store?: PlanStore): RoofPlane[] {
  const st = store ?? storeFor(d);
  const rs = roofSettings(d.settings);
  const out: RoofPlane[] = [];
  const used = new Set<string>();
  const levels = d.levels;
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
        .filter((r) => roomKind(r) === 'exterior')
        .map((r) => exteriorHole(st, r));
    } catch {
      ext = [];
    }
    const walls = st.wallsOn(level.id).filter((w) => !nonExteriorWallKinds.has(w.kind ?? 'wall'));
    for (const region of regionsOf(F, [...Fa, ...ext])) {
      let res = roofRegion(region, level, walls, Fa, rs);
      if (!res.ok) {
        // Fall back to a plain hip roof at the default pitch if the directives produce something invalid.
        const plain = walls.map((w) => ({ ...w, roof: undefined }));
        const retry = roofRegion(region, level, plain, Fa, rs);
        if (retry.ok || retry.drafts.length >= res.drafts.length) res = retry;
        console.warn('Roofs: the automatic roof for part of this plan could not follow every wall setting.');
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

/** Replace the automatic planes of a plan (manual and dormer planes are kept). */
export function rebuildAutoRoof(d: PlanData, store?: PlanStore): void {
  const keep = (d.roofPlanes ?? []).filter((p) => !p.auto);
  const keepIds = new Set(keep.map((p) => p.id));
  const generated = generateRoofPlanes(d, store).filter((p) => !keepIds.has(p.id) && !retainedOver(p, keep));
  d.roofPlanes = [...generated, ...keep];
}

/** Remove the automatic planes. */
export function deleteAutoRoof(d: PlanData): void {
  d.roofPlanes = (d.roofPlanes ?? []).filter((p) => !p.auto);
}
