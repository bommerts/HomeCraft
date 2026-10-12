// 3D ceilings: replaces the core flat-ceiling builder with per-room ceilings
// (flat, vaulted, cathedral, tray, coffered), cut by stairwells and rooms
// open to the floor above. Every room's ceiling is one mesh per material.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';
import { add, norm, perp, pointInPolygon, scale, sub } from '../../core/geometry';
import type { Build3DContext, MeshMeta } from '../../core/registry';
import { roomKind } from '../../core/registry';
import { holesIn } from '../rooms/index';
import { beamRect, liftTriangles, offsetPolygon, triangulateRing, type LiftedTri } from './geom';
import { resolveCeiling, type ResolvedCeiling } from './resolve';
import { CEILING_FINISH, TRAY_CROWN } from './spec';

/** Default thickness of the ceiling finish (its underside is 1/2" below the ceiling height, like the core ceiling). */
export const FINISH = CEILING_FINISH;

/** Collects triangles, each oriented to face a wanted direction. */
export class TriSink {
  readonly pos: number[] = [];
  private e1 = new THREE.Vector3();
  private e2 = new THREE.Vector3();
  private n = new THREE.Vector3();

  /** Add triangle a,b,c (world coordinates) facing roughly along `want`. */
  tri(a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, want: THREE.Vector3): void {
    this.e1.subVectors(b, a);
    this.e2.subVectors(c, a);
    this.n.crossVectors(this.e1, this.e2);
    if (this.n.lengthSq() < 1e-10) return;
    if (this.n.dot(want) >= 0) this.pos.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    else this.pos.push(a.x, a.y, a.z, c.x, c.y, c.z, b.x, b.y, b.z);
  }

  /** A quad a,b,c,d (in order around it). */
  quad(a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, d: THREE.Vector3, want: THREE.Vector3): void {
    this.tri(a, b, c, want);
    this.tri(a, c, d, want);
  }

  get empty(): boolean {
    return this.pos.length === 0;
  }

  geometry(): THREE.BufferGeometry {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(this.pos, 3));
    geo.computeVertexNormals();
    return geo;
  }
}

const V = (p: Vec2, y: number): THREE.Vector3 => new THREE.Vector3(p.x, y, p.y);
const UP = new THREE.Vector3(0, 1, 0);
const DOWN = new THREE.Vector3(0, -1, 0);

/** The ceiling finish over lifted triangles: an underside `finish` below the ceiling facing down and a top facing up. */
export function addSheet(sink: TriSink, tris: LiftedTri[], elev: number, finish = FINISH): void {
  for (const t of tris) {
    const [a, b, c] = t.p;
    sink.tri(V(a, elev + t.h[0] - finish), V(b, elev + t.h[1] - finish), V(c, elev + t.h[2] - finish), DOWN);
    sink.tri(V(a, elev + t.h[0]), V(b, elev + t.h[1]), V(c, elev + t.h[2]), UP);
  }
}

/** Vertical faces along a closed polygon between heights y0..y1, facing both ways. */
function addSkirt(sink: TriSink, poly: Vec2[], y0: number, y1: number): void {
  if (y1 - y0 < 0.01) return;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const n = perp(norm(sub(q, p)));
    const inward = new THREE.Vector3(n.x, 0, n.y);
    sink.quad(V(p, y0), V(q, y0), V(q, y1), V(p, y1), inward);
    sink.quad(V(p, y0), V(q, y0), V(q, y1), V(p, y1), inward.clone().negate());
  }
}

/**
 * Crown molding inside the top of a vertical tray: a cove of size `c` in the
 * corner between the tray's sides (`poly`) and its top at height `top`.
 */
export function addTrayCrown(sink: TriSink, poly: Vec2[], top: number, c: number): void {
  const rings: { pts: Vec2[]; y: number }[] = [];
  for (const deg of [180, 157.5, 135, 112.5, 90]) {
    const a = (deg * Math.PI) / 180;
    const off = c + c * Math.cos(a);
    const y = top - c + c * Math.sin(a);
    const pts = off < 1e-6 ? poly : offsetPolygon(poly, off);
    if (!pts || pts.length !== poly.length) return;
    rings.push({ pts, y });
  }
  for (let k = 0; k + 1 < rings.length; k++) {
    const A = rings[k];
    const B = rings[k + 1];
    for (let i = 0; i < poly.length; i++) {
      const j = (i + 1) % poly.length;
      const n = perp(norm(sub(poly[j], poly[i])));
      // Faces look down and in, toward the room.
      const want = new THREE.Vector3(n.x, -1, n.y);
      sink.quad(V(A.pts[i], A.y), V(A.pts[j], A.y), V(B.pts[j], B.y), V(B.pts[i], B.y), want);
    }
  }
}

/** A box beam under the ceiling: sides and bottom (the top is hidden). */
export function addBeam(sink: TriSink, a: Vec2, b: Vec2, width: number, y0: number, y1: number): void {
  const r = beamRect(a, b, width);
  const c = scale(add(a, b), 0.5);
  for (let i = 0; i < 4; i++) {
    const p = r[i];
    const q = r[(i + 1) % 4];
    const mid = scale(add(p, q), 0.5);
    const out = norm(sub(mid, c));
    sink.quad(V(p, y0), V(q, y0), V(q, y1), V(p, y1), new THREE.Vector3(out.x, 0, out.y));
  }
  sink.quad(V(r[0], y0), V(r[1], y0), V(r[2], y0), V(r[3], y0), DOWN);
}

/** The perimeter beam of a coffered ceiling: the ring between the walls and `band`. */
function addPerimeterBeam(sink: TriSink, poly: Vec2[], band: Vec2[], y0: number, y1: number): void {
  for (const [a, b, c] of triangulateRing(poly, band)) sink.tri(V(a, y0), V(b, y0), V(c, y0), DOWN);
  for (let i = 0; i < band.length; i++) {
    const p = band[i];
    const q = band[(i + 1) % band.length];
    const n = perp(norm(sub(q, p)));
    sink.quad(V(p, y0), V(q, y0), V(q, y1), V(p, y1), new THREE.Vector3(n.x, 0, n.y));
  }
}

/** Other features' holes in a level's ceilings (e.g. skylight shafts from the roofs feature). */
export const ceilingHoleSources: ((ctx: Build3DContext, levelId: string) => Vec2[][])[] = [];

/** Holes cut in a level's ceilings: stairwells in the floor above, rooms above that are open below, and ceilingHoleSources. */
export function ceilingHolesFor(ctx: Build3DContext, levelId: string): Vec2[][] {
  const extra: Vec2[][] = [];
  for (const source of ceilingHoleSources) {
    try {
      extra.push(...source(ctx, levelId));
    } catch (err) {
      console.error('Ceiling holes failed', err);
    }
  }
  const above = ctx.store.levelAbove(levelId);
  if (!above) return extra;
  return [...ctx.floorHoles(above.id), ...ctx.store.rooms(above.id).filter((r) => roomKind(r) === 'open-below').map((r) => r.center), ...extra];
}

/** Build one room's ceiling meshes. Returns false when the room has none. */
export function buildRoomCeiling(ctx: Build3DContext, r: ResolvedCeiling, holesAbove: Vec2[][]): boolean {
  if (r.type === 'none' || !r.field) return false;
  const room = r.room;
  const cut = holesIn(room.inner, holesAbove);
  if (cut.covered) return false;
  const elev = ctx.elevation(room.levelId);
  const meta: MeshMeta = { layer: 'ceilings', ref: { type: 'room', id: room.id }, levelId: room.levelId, shadows: false };
  const add3 = (sink: TriSink, surface: string, defaultId: string): void => {
    if (sink.empty) return;
    const mesh = new THREE.Mesh(sink.geometry(), ctx.mat(surface, defaultId));
    ctx.add(mesh, { ...meta, surface });
  };

  const fin = r.spec.finish;
  const ceiling = new TriSink();
  const tris = liftTriangles(room.inner, cut.holes, r.field);
  addSheet(ceiling, tris, elev, fin);

  if (r.type === 'tray' && r.tray && !r.tray.sloped) {
    addSkirt(ceiling, r.tray.inner, elev + r.tray.bandY - fin, elev + r.tray.topY - fin);
    if (r.spec.trayCrown) {
      const crown = new TriSink();
      addTrayCrown(crown, r.tray.inner, elev + r.tray.topY - fin, Math.min(TRAY_CROWN, (r.tray.topY - r.tray.bandY) * 0.8));
      add3(crown, `${room.id}:crown`, 'trim-white');
    }
  }
  add3(ceiling, `${room.id}:ceiling`, 'paint-ceiling');

  if (r.type === 'coffered' && r.coffers?.band) {
    const beams = new TriSink();
    const y1 = elev + r.base - fin;
    const y0 = y1 - r.spec.beamDepth;
    addPerimeterBeam(beams, room.inner, r.coffers.band, y0, y1);
    for (const b of r.coffers.beams) {
      // Beams over a stairwell are left out.
      const mid = scale(add(b.a, b.b), 0.5);
      if (cut.holes.some((h) => pointInPolygon(mid, h))) continue;
      addBeam(beams, b.a, b.b, r.spec.beamWidth, y0, y1);
    }
    add3(beams, `${room.id}:beams`, 'paint-ceiling');
  }
  return true;
}

/** The 'ceilings' 3D builder. */
export function buildCeilings(ctx: Build3DContext): void {
  for (const level of ctx.plan.levels) {
    const holes = ceilingHolesFor(ctx, level.id);
    for (const room of ctx.store.rooms(level.id)) {
      try {
        buildRoomCeiling(ctx, resolveCeiling(ctx.app, room), holes);
      } catch (err) {
        console.error(`Ceiling of room ${room.id} failed`, err);
      }
    }
  }
}
