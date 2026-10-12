// A small triangle accumulator for stair and railing geometry. Everything a
// stair needs in one material slot (all its treads, all its balusters...)
// goes into one MeshAcc and becomes a single mesh, so a staircase costs a
// handful of draw calls. Coordinates are world inches (X = plan x, Z = plan
// y, Y up); faces are wound outward and get flat normals.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';

export interface V3 {
  x: number;
  y: number;
  z: number;
}

/** A plan point at height y. */
export const P3 = (p: Vec2, y: number): V3 => ({ x: p.x, y, z: p.y });

const subV = (a: V3, b: V3): V3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });
const crossV = (a: V3, b: V3): V3 => ({ x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x });
const dotV = (a: V3, b: V3): number => a.x * b.x + a.y * b.y + a.z * b.z;

function centroid(pts: V3[]): V3 {
  const c = { x: 0, y: 0, z: 0 };
  for (const p of pts) {
    c.x += p.x;
    c.y += p.y;
    c.z += p.z;
  }
  return { x: c.x / pts.length, y: c.y / pts.length, z: c.z / pts.length };
}

function polyArea(poly: Vec2[]): number {
  let a = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a / 2;
}

function clean(poly: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (const p of poly) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 1e-4) out.push(p);
  }
  if (out.length > 1 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) <= 1e-4) out.pop();
  return out;
}

export class MeshAcc {
  readonly pos: number[] = [];

  get empty(): boolean {
    return this.pos.length === 0;
  }

  /** A triangle, flipped if needed so its normal points along `want`. */
  tri(a: V3, b: V3, c: V3, want?: V3): void {
    const n = crossV(subV(b, a), subV(c, a));
    if (dotV(n, n) < 1e-12) return;
    if (want && dotV(n, want) < 0) this.pos.push(a.x, a.y, a.z, c.x, c.y, c.z, b.x, b.y, b.z);
    else this.pos.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
  }

  quad(a: V3, b: V3, c: V3, d: V3, want?: V3): void {
    this.tri(a, b, c, want);
    this.tri(a, c, d, want);
  }

  /** A six-sided solid: bottom ring b[0..3] and top ring t[0..3] (t[i] above b[i]). Faces point away from its centre. */
  hexa(b: V3[], t: V3[]): void {
    const c = centroid([...b, ...t]);
    const face = (q: V3[]): void => {
      const fc = centroid(q);
      this.quad(q[0], q[1], q[2], q[3], subV(fc, c));
    };
    face(b);
    face(t);
    for (let i = 0; i < 4; i++) {
      const j = (i + 1) % 4;
      face([b[i], b[j], t[j], t[i]]);
    }
  }

  /**
   * A slab along the plan segment a-b, `hw` to either side, with its bottom
   * and top at (ya0, ya1) over a and (yb0, yb1) over b (rails, stringers, skirts).
   */
  slab(a: Vec2, b: Vec2, hw: number, ya0: number, ya1: number, yb0: number, yb1: number): void {
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const L = Math.hypot(dx, dy);
    if (L < 1e-6) return;
    const n = { x: (-dy / L) * hw, y: (dx / L) * hw };
    const a0 = { x: a.x - n.x, y: a.y - n.y };
    const a1 = { x: a.x + n.x, y: a.y + n.y };
    const b0 = { x: b.x - n.x, y: b.y - n.y };
    const b1 = { x: b.x + n.x, y: b.y + n.y };
    this.hexa([P3(a0, ya0), P3(b0, yb0), P3(b1, yb0), P3(a1, ya0)], [P3(a0, ya1), P3(b0, yb1), P3(b1, yb1), P3(a1, ya1)]);
  }

  /** A square post of `size` at plan point p, turned to direction u, from y0 to y1. */
  post(p: Vec2, u: Vec2, size: number, y0: number, y1: number): void {
    if (y1 - y0 < 0.01) return;
    const L = Math.hypot(u.x, u.y) || 1;
    const h = size / 2;
    const ux = { x: (u.x / L) * h, y: (u.y / L) * h };
    this.slab({ x: p.x - ux.x, y: p.y - ux.y }, { x: p.x + ux.x, y: p.y + ux.y }, h, y0, y1, y0, y1);
  }

  /** A vertical prism of a simple plan polygon from y0 to y1, with caps. */
  prism(poly: Vec2[], y0: number, y1: number, caps = true): void {
    const pts = clean(poly);
    if (pts.length < 3 || y1 - y0 < 0.01) return;
    const area = polyArea(pts);
    if (Math.abs(area) < 1e-4) return;
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % pts.length];
      const dx = q.x - p.x;
      const dy = q.y - p.y;
      const out = area > 0 ? { x: dy, y: 0, z: -dx } : { x: -dy, y: 0, z: dx };
      this.quad(P3(p, y0), P3(q, y0), P3(q, y1), P3(p, y1), out);
    }
    if (!caps) return;
    const faces = THREE.ShapeUtils.triangulateShape(
      pts.map((p) => new THREE.Vector2(p.x, p.y)),
      [],
    );
    for (const f of faces) {
      const [a, b, c] = f.map((k) => pts[k]);
      this.tri(P3(a, y1), P3(b, y1), P3(c, y1), { x: 0, y: 1, z: 0 });
      this.tri(P3(a, y0), P3(b, y0), P3(c, y0), { x: 0, y: -1, z: 0 });
    }
  }

  /**
   * Extrude a vertical profile: profile points are (u, v) = (distance along
   * plan direction `dir` from `o`, absolute height). The solid spans from the
   * plane through `o` to `thickness` along the plan normal `n`.
   */
  profile(o: Vec2, dir: Vec2, n: Vec2, thickness: number, prof: Vec2[]): void {
    const pts = clean(prof);
    if (pts.length < 3) return;
    const area = polyArea(pts);
    if (Math.abs(area) < 1e-4) return;
    const at = (q: Vec2, off: number): V3 => ({ x: o.x + dir.x * q.x + n.x * off, y: q.y, z: o.y + dir.y * q.x + n.y * off });
    const nv: V3 = { x: n.x, y: 0, z: n.y };
    const back: V3 = { x: -n.x, y: 0, z: -n.y };
    const faces = THREE.ShapeUtils.triangulateShape(
      pts.map((p) => new THREE.Vector2(p.x, p.y)),
      [],
    );
    for (const f of faces) {
      const [a, b, c] = f.map((k) => pts[k]);
      this.tri(at(a, 0), at(b, 0), at(c, 0), back);
      this.tri(at(a, thickness), at(b, thickness), at(c, thickness), nv);
    }
    for (let i = 0; i < pts.length; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % pts.length];
      const du = q.x - p.x;
      const dv = q.y - p.y;
      // Outward normal of the profile edge in (u, v), turned into world space.
      const ou = area > 0 ? dv : -dv;
      const ov = area > 0 ? -du : du;
      const want: V3 = { x: dir.x * ou, y: ov, z: dir.y * ou };
      this.quad(at(p, 0), at(q, 0), at(q, thickness), at(p, thickness), want);
    }
  }

  /** A vertical cylinder. */
  cylinder(c: Vec2, r: number, y0: number, y1: number, segments = 16): void {
    const ring: Vec2[] = [];
    for (let i = 0; i < segments; i++) {
      const a = (i / segments) * Math.PI * 2;
      ring.push({ x: c.x + r * Math.cos(a), y: c.y + r * Math.sin(a) });
    }
    this.prism(ring, y0, y1);
  }

  /** The accumulated triangles as a mesh (null when empty). */
  mesh(material: THREE.Material): THREE.Mesh | null {
    if (this.empty) return null;
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(this.pos, 3));
    geo.computeVertexNormals();
    return new THREE.Mesh(geo, material);
  }
}
