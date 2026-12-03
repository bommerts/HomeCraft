// 3D for pony walls: the core wall builder builds the whole wall with the
// upper type's faces; this builder wraps the part below the split in the
// lower type (its own materials, at its own thickness where that is wider).
//
// The lower part is cut into vertical strips at the edges of the openings
// that reach into it; each strip is solid over some height intervals (below
// a window's sill, above a low opening's head). Only exposed faces are
// emitted: the two wall faces, jambs where a neighbouring strip is open,
// the wall's own ends and the top ledge. The wall faces sit on the core
// wall's faces with a polygon offset so they win the depth test without a
// visible step.

import * as THREE from 'three';
import { computeWallOutlines, dot, scale, type Vec2 } from '../../core/geometry';
import { onMaterialsChanged } from '../../core/materials';
import type { PlanData, Wall } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import type { WallType } from '../../core/shared';
import { clipBand, clipHalfPlane, frameOf, solidPieces } from './clip';
import { displayMaterial, materialClass } from './library';
import { CAP_HEIGHT, CAP_OVERHANG, exteriorSign, faceLayer, faceOnSide, findType, isLayeredWall, ponyBand } from './logic';
import { lowerOutlines } from './plan2d';

/** Lift the lower part's faces this far off the wall's faces (keeps ray tracers from mixing them too). */
const LIFT = 0.02;

const offsetCache = new Map<THREE.Material, THREE.Material>();
onMaterialsChanged(() => {
  for (const m of offsetCache.values()) m.dispose();
  offsetCache.clear();
});

/** A copy of a material drawn in front of coplanar faces. */
function inFront(m: THREE.Material): THREE.Material {
  let c = offsetCache.get(m);
  if (!c) {
    c = m.clone();
    c.polygonOffset = true;
    c.polygonOffsetFactor = -1;
    c.polygonOffsetUnits = -4;
    offsetCache.set(m, c);
  }
  return c;
}

export type Interval = [number, number];

/** base minus cuts (all as [lo, hi] intervals); pieces thinner than `eps` are dropped. */
export function subtractIntervals(base: Interval[], cuts: Interval[], eps = 0.01): Interval[] {
  let out = base.map((i) => [...i] as Interval);
  for (const [c0, c1] of cuts) {
    const next: Interval[] = [];
    for (const [a, b] of out) {
      if (c1 <= a || c0 >= b) next.push([a, b]);
      else {
        if (c0 - a > eps) next.push([a, c0]);
        if (b - c1 > eps) next.push([c1, b]);
      }
    }
    out = next;
  }
  return out.filter(([a, b]) => b - a > eps);
}

/** Collects triangles by (material, surface key) and makes one mesh with a group each. */
class FaceSet {
  private buckets = new Map<string, { mat: THREE.Material; surface: string | null; pos: number[] }>();
  private bucket(mat: THREE.Material, surface: string | null): number[] {
    const key = `${mat.uuid}|${surface ?? ''}`;
    let b = this.buckets.get(key);
    if (!b) this.buckets.set(key, (b = { mat, surface, pos: [] }));
    return b.pos;
  }
  /** Triangle a, b, c turned to face `want`. */
  tri(mat: THREE.Material, surface: string | null, a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, want: THREE.Vector3): void {
    const n = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(c, a));
    if (n.lengthSq() < 1e-12) return;
    const list = this.bucket(mat, surface);
    if (n.dot(want) >= 0) list.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    else list.push(a.x, a.y, a.z, c.x, c.y, c.z, b.x, b.y, b.z);
  }
  /** Vertical quad over plan edge p-q between heights y0..y1, facing plan direction `out`. */
  wall(mat: THREE.Material, surface: string | null, p: Vec2, q: Vec2, y0: number, y1: number, out: Vec2): void {
    if (y1 - y0 < 0.01) return;
    const want = new THREE.Vector3(out.x, 0, out.y);
    const P0 = new THREE.Vector3(p.x, y0, p.y);
    const P1 = new THREE.Vector3(q.x, y0, q.y);
    const P2 = new THREE.Vector3(q.x, y1, q.y);
    const P3 = new THREE.Vector3(p.x, y1, p.y);
    this.tri(mat, surface, P0, P1, P2, want);
    this.tri(mat, surface, P0, P2, P3, want);
  }
  /** Horizontal cap of a plan polygon at height y, facing up or down. */
  cap(mat: THREE.Material, surface: string | null, poly: Vec2[], y: number, up: boolean): void {
    const faces = THREE.ShapeUtils.triangulateShape(poly.map((p) => new THREE.Vector2(p.x, p.y)), []);
    const want = new THREE.Vector3(0, up ? 1 : -1, 0);
    for (const f of faces) {
      const [a, b, c] = f.map((k) => new THREE.Vector3(poly[k].x, y, poly[k].y));
      this.tri(mat, surface, a, b, c, want);
    }
  }
  mesh(): THREE.Mesh | null {
    const all: number[] = [];
    const geo = new THREE.BufferGeometry();
    const mats: THREE.Material[] = [];
    const keys: (string | null)[] = [];
    for (const { mat, surface, pos } of this.buckets.values()) {
      if (!pos.length) continue;
      geo.addGroup(all.length / 3, pos.length / 3, mats.length);
      mats.push(mat);
      keys.push(surface);
      for (const v of pos) all.push(v);
    }
    if (!all.length) return null;
    geo.setAttribute('position', new THREE.Float32BufferAttribute(all, 3));
    geo.computeVertexNormals();
    const mesh = new THREE.Mesh(geo, mats);
    mesh.userData.surfaces = keys;
    return mesh;
  }
}

function polygonArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

export function buildPonyWalls(ctx: Build3DContext): void {
  const d = ctx.plan;
  if (!d.wallTypes?.length) return;
  let openingsByWall: Map<string, PlanData['openings']> | null = null;
  for (const level of d.levels) {
    const walls = ctx.store.wallsOn(level.id);
    if (!walls.some((w) => w.pony)) continue;
    if (!openingsByWall) {
      openingsByWall = new Map();
      for (const o of d.openings) {
        let list = openingsByWall.get(o.wallId);
        if (!list) openingsByWall.set(o.wallId, (list = []));
        list.push(o);
      }
    }
    const outlines = lowerOutlines(d, walls);
    const capFootprints = walls.some((w) => w.pony?.cap) ? capFootprintsOf(d, walls) : null;
    const elev = level.elevation;
    const y0 = ctx.store.levelBelow(level.id) ? elev - level.floorThickness : elev;
    for (const w of walls) {
      if (!w.pony || !isLayeredWall(w)) continue;
      const lower = findType(d, w.pony.lowerTypeId);
      const outline = outlines.get(w.id);
      if (!findType(d, w.typeId) || !lower || !outline) continue;
      const split = Math.min(Math.max(w.pony.height, 1), w.height - 1);
      const splitY = elev + split;
      const band = ponyBand(w, lower, findType(d, w.typeId));
      const half = w.thickness / 2;
      const lo = Math.min(band.lo, -half - LIFT);
      const hi = Math.max(band.hi, half + LIFT);
      const { u, n, L } = frameOf(w);
      const matId = (which: 'exterior' | 'interior'): string => displayMaterial(faceLayer(lower, which)?.material ?? 'default');
      const faceMat = (side: 'left' | 'right'): THREE.Material => inFront(ctx.mat(`${w.id}:lower-${side}`, matId(faceOnSide(w, side))));
      const left = faceMat('left');
      const right = faceMat('right');
      const end = ctx.mat(null, matId('interior'));
      // The ledge where the lower part is wider shows its exterior finish.
      const extSide = faceOnSide(w, 'left') === 'exterior' ? 'left' : 'right';
      const ledge = ctx.mat(`${w.id}:lower-${extSide}`, matId('exterior'));

      const cover = { a: w.a, b: w.b, thickness: 2 * Math.max(-lo, hi) };
      const [whole] = solidPieces(cover, outline, []);
      if (!whole) continue;
      const footprint = clipBand(whole.poly, w.a, n, lo, hi);
      if (footprint.length < 3) continue;
      const sOf = (p: Vec2): number => dot({ x: p.x - w.a.x, y: p.y - w.a.y }, u);
      const sMin = Math.min(...footprint.map(sOf));
      const sMax = Math.max(...footprint.map(sOf));
      // Openings that reach below the split cut the lower part.
      const cuts = (openingsByWall.get(w.id) ?? [])
        .filter((o) => o.sill < split)
        .map((o) => ({ s0: Math.max(0, o.offset - o.width / 2), s1: Math.min(L, o.offset + o.width / 2), y: [elev + o.sill, elev + o.sill + o.height] as Interval }))
        .filter((c) => c.s1 - c.s0 > 0.01);
      const events = [sMin, sMax, ...cuts.flatMap((c) => [c.s0, c.s1]).filter((s) => s > sMin + 0.01 && s < sMax - 0.01)].sort((p, q) => p - q);
      const edges: number[] = [];
      for (const s of events) if (!edges.length || s - edges[edges.length - 1] > 0.01) edges.push(s);
      const strips = edges.slice(0, -1).map((s0, k) => {
        const s1 = edges[k + 1];
        const mid = (s0 + s1) / 2;
        const solid = subtractIntervals([[y0, splitY]], cuts.filter((c) => mid > c.s0 && mid < c.s1).map((c) => c.y));
        let poly = clipHalfPlane(footprint, w.a, u, s0);
        if (poly.length >= 3) poly = clipHalfPlane(poly, w.a, scale(u, -1), -s1);
        return { s0, s1, solid, poly: poly.length >= 3 ? poly : [] };
      });

      const faces = new FaceSet();
      strips.forEach((st, k) => {
        if (!st.poly.length || !st.solid.length) return;
        const area = polygonArea(st.poly);
        const m = st.poly.length;
        for (let i = 0; i < m; i++) {
          const p = st.poly[i];
          const q = st.poly[(i + 1) % m];
          const dx = q.x - p.x;
          const dy = q.y - p.y;
          const len = Math.hypot(dx, dy);
          if (len < 1e-6) continue;
          const out = area > 0 ? { x: dy / len, y: -dx / len } : { x: -dy / len, y: dx / len };
          const kn = dot(out, n);
          if (kn > 0.7 || kn < -0.7) {
            const side = kn > 0 ? 'left' : 'right';
            for (const [ya, yb] of st.solid) faces.wall(side === 'left' ? left : right, `${w.id}:lower-${side}`, p, q, ya, yb, out);
            continue;
          }
          // An end edge: a cut between strips shows only where the neighbour is open.
          const ku = dot(out, u);
          const sEdge = (sOf(p) + sOf(q)) / 2;
          let show = st.solid;
          if (ku > 0.99 && k < strips.length - 1 && Math.abs(sEdge - st.s1) < 0.02) show = subtractIntervals(st.solid, strips[k + 1].solid);
          else if (ku < -0.99 && k > 0 && Math.abs(sEdge - st.s0) < 0.02) show = subtractIntervals(st.solid, strips[k - 1].solid);
          for (const [ya, yb] of show) faces.wall(end, null, p, q, ya, yb, out);
        }
        for (const [ya, yb] of st.solid) {
          faces.cap(yb >= splitY - 0.01 ? ledge : end, yb >= splitY - 0.01 ? `${w.id}:lower-${extSide}` : null, st.poly, yb, true);
          if (ya > y0 + 0.01) faces.cap(end, null, st.poly, ya, false);
        }
      });
      const mesh = faces.mesh();
      if (mesh) ctx.add(mesh, { layer: 'walls', ref: { type: 'wall', id: w.id }, levelId: level.id });
      // The cap (water table) over the lower wall, wherever the lower part reaches the split.
      if (w.pony.cap) {
        const capped: Interval[] = [];
        for (const st of strips) {
          if (!st.solid.some(([, yb]) => yb >= splitY - 0.01)) continue;
          const last = capped[capped.length - 1];
          if (last && Math.abs(last[1] - st.s0) < 0.02) last[1] = st.s1;
          else capped.push([st.s0, st.s1]);
        }
        const capFoot = capFootprints?.get(w.id);
        if (capFoot && capped.length) {
          const mat = ctx.mat(`${w.id}:cap`, capMaterial(lower));
          for (const [s0, s1] of capped) {
            let poly = clipHalfPlane(capFoot, w.a, u, s0 - (s0 <= sMin + 0.02 ? 1e3 : 0));
            if (poly.length >= 3) poly = clipHalfPlane(poly, w.a, scale(u, -1), -(s1 + (s1 >= sMax - 0.02 ? 1e3 : 0)));
            if (poly.length < 3) continue;
            ctx.prism(poly, splitY, splitY + CAP_HEIGHT, mat, { layer: 'walls', ref: { type: 'wall', id: w.id }, levelId: level.id, surface: `${w.id}:cap` });
          }
        }
      }
    }
  }
}

/** Cast stone over masonry, painted trim over anything else. */
function capMaterial(lower: WallType): string {
  const face = faceLayer(lower, 'exterior');
  const cls = face ? materialClass(face.material) : 'other';
  return cls === 'stone' || cls === 'brick' || cls === 'block' || cls === 'concrete' ? 'concrete' : 'trim-white';
}

/**
 * Plan footprints of the caps of a level's capped pony walls: the band from
 * the upper wall's exterior face out past the lower part's face, mitred at
 * the corners where capped walls meet.
 */
function capFootprintsOf(d: PlanData, walls: Wall[]): Map<string, Vec2[]> {
  const out = new Map<string, Vec2[]>();
  const reach = (w: Wall): number => {
    const lower = w.pony?.cap ? findType(d, w.pony.lowerTypeId) : undefined;
    if (!lower) return w.thickness / 2;
    const band = ponyBand(w, lower, findType(d, w.typeId));
    return Math.max(band.faceAt, w.thickness / 2) + CAP_OVERHANG;
  };
  const wide = walls.map((w) => ({ ...w, thickness: 2 * reach(w) }));
  const wallById = new Map(walls.map((w) => [w.id, w]));
  const outlines = computeWallOutlines(wide);
  for (const w of wide) {
    if (!w.pony?.cap) continue;
    const outline = outlines.get(w.id);
    if (!outline) continue;
    const [whole] = solidPieces(w, outline, []);
    if (!whole) continue;
    const sign = exteriorSign(w);
    const half = (wallById.get(w.id)?.thickness ?? 0) / 2;
    const inner = sign * (half - 0.25);
    const outer = sign * (w.thickness / 2);
    const foot = clipBand(whole.poly, w.a, frameOf(w).n, Math.min(inner, outer), Math.max(inner, outer));
    if (foot.length >= 3) out.set(w.id, foot);
  }
  return out;
}
