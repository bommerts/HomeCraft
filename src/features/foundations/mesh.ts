// MeshBatch: collects many small solids (boards, joists, balusters, piers...)
// into one non-indexed BufferGeometry so a deck or a pier grid is a handful
// of meshes instead of hundreds. Coordinates are world inches built from plan
// points: world X = plan x, world Z = plan y, Y up. Faces are wound outward
// (checked against a wanted normal), so plain FrontSide materials work.

import * as THREE from 'three';
import { add, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';

type V3 = THREE.Vector3;

const e1 = new THREE.Vector3();
const e2 = new THREE.Vector3();
const nn = new THREE.Vector3();

const V = (p: Vec2, y: number): V3 => new THREE.Vector3(p.x, y, p.y);

export class MeshBatch {
  private pos: number[] = [];

  get empty(): boolean {
    return this.pos.length === 0;
  }

  /** Number of triangles so far. */
  get triangles(): number {
    return this.pos.length / 9;
  }

  /** One triangle, flipped if needed so its normal points along `want`. */
  tri(a: V3, b: V3, c: V3, want: V3): void {
    e1.subVectors(b, a);
    e2.subVectors(c, a);
    nn.crossVectors(e1, e2);
    if (nn.lengthSq() < 1e-14) return;
    if (nn.dot(want) >= 0) this.pos.push(a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z);
    else this.pos.push(a.x, a.y, a.z, c.x, c.y, c.z, b.x, b.y, b.z);
  }

  /** A planar quad a-b-c-d facing `want`. */
  quad(a: V3, b: V3, c: V3, d: V3, want: V3): void {
    this.tri(a, b, c, want);
    this.tri(a, c, d, want);
  }

  /**
   * Extrude a simple plan polygon (any winding, may be concave) between
   * absolute heights y0..y1. `top`/`bottom` caps default on.
   */
  prism(poly: Vec2[], y0: number, y1: number, caps: { top?: boolean; bottom?: boolean } = {}): void {
    const pts = dedupe(poly);
    if (pts.length < 3 || y1 - y0 < 1e-4) return;
    const area = polygonArea(pts);
    if (Math.abs(area) < 1e-6) return;
    const n = pts.length;
    for (let i = 0; i < n; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % n];
      const d = norm(sub(q, p));
      // Positive area: interior on the left, so outward is the right normal.
      const out = area > 0 ? { x: d.y, y: -d.x } : { x: -d.y, y: d.x };
      this.quad(V(p, y0), V(q, y0), V(q, y1), V(p, y1), new THREE.Vector3(out.x, 0, out.y));
    }
    if (caps.top === false && caps.bottom === false) return;
    const faces = THREE.ShapeUtils.triangulateShape(
      pts.map((p) => new THREE.Vector2(p.x, p.y)),
      [],
    );
    const up = new THREE.Vector3(0, 1, 0);
    const down = new THREE.Vector3(0, -1, 0);
    for (const [i, j, k] of faces) {
      if (caps.top !== false) this.tri(V(pts[i], y1), V(pts[j], y1), V(pts[k], y1), up);
      if (caps.bottom !== false) this.tri(V(pts[i], y0), V(pts[j], y0), V(pts[k], y0), down);
    }
  }

  /** A board / beam from plan point a to b, `width` across, between heights y0..y1. */
  bar(a: Vec2, b: Vec2, width: number, y0: number, y1: number): void {
    const u = norm(sub(b, a));
    if (u.x === 0 && u.y === 0) return;
    const n = scale(perp(u), width / 2);
    this.prism([add(a, n), add(b, n), sub(b, n), sub(a, n)], y0, y1);
  }

  /** A square post / block centred on c, `w` by `d` (d along `u`, default plan axes). */
  post(c: Vec2, w: number, y0: number, y1: number, u: Vec2 = { x: 1, y: 0 }, d = w): void {
    const along = scale(u, d / 2);
    this.bar(sub(c, along), add(c, along), w, y0, y1);
  }

  /**
   * A solid in a vertical plane: `profile` points are (s along `dir` from
   * `origin`, absolute height y), extruded `thickness` across (centred).
   * The profile must be convex.
   */
  profile(origin: Vec2, dir: Vec2, profile: Vec2[], thickness: number): void {
    const pts = dedupe(profile);
    if (pts.length < 3) return;
    const u = norm(dir);
    const side = scale(perp(u), thickness / 2);
    const at = (p: Vec2, s: number): V3 => V(add(add(origin, scale(u, p.x)), scale(side, s)), p.y);
    const c = pts.reduce((m, p) => ({ x: m.x + p.x / pts.length, y: m.y + p.y / pts.length }), { x: 0, y: 0 });
    const center = at(c, 0);
    const n = pts.length;
    const sideA = new THREE.Vector3(side.x, 0, side.y);
    const sideB = sideA.clone().negate();
    for (let i = 1; i + 1 < n; i++) {
      this.tri(at(pts[0], 1), at(pts[i], 1), at(pts[i + 1], 1), sideA);
      this.tri(at(pts[0], -1), at(pts[i], -1), at(pts[i + 1], -1), sideB);
    }
    for (let i = 0; i < n; i++) {
      const p = pts[i];
      const q = pts[(i + 1) % n];
      const mid = at({ x: (p.x + q.x) / 2, y: (p.y + q.y) / 2 }, 0);
      this.quad(at(p, 1), at(q, 1), at(q, -1), at(p, -1), mid.sub(center));
    }
  }

  /** A bar sloping from (a, ya) to (b, yb), `width` across and `depth` deep (measured vertically, below the line). */
  slopedBar(a: Vec2, ya: number, b: Vec2, yb: number, width: number, depth: number): void {
    const L = Math.hypot(b.x - a.x, b.y - a.y);
    if (L < 1e-6) return;
    this.profile(a, sub(b, a), [
      { x: 0, y: ya },
      { x: L, y: yb },
      { x: L, y: yb - depth },
      { x: 0, y: ya - depth },
    ], width);
  }

  /**
   * A chamfer along the inside of a footing ring: the sloped face from the
   * ring's inner face `loop` at `yTop - height` up to the underside of the
   * slab at `yTop`, `width` further in. (The other two faces of the wedge lie
   * against the footing and the slab.)
   */
  chamfer(loop: Vec2[], width: number, height: number, yTop: number): void {
    let pts = dedupe(loop);
    if (pts.length < 3 || width <= 0 || height <= 0) return;
    if (polygonArea(pts) < 0) pts = [...pts].reverse();
    const n = pts.length;
    // Each edge moved inward (left of a counter-clockwise loop) by `width`, corners re-intersected.
    const lines = pts.map((p, i) => {
      const u = norm(sub(pts[(i + 1) % n], p));
      return { p: add(p, scale(perp(u), width)), u, inward: perp(u) };
    });
    const inner = lines.map((cur, i) => {
      const prev = lines[(i - 1 + n) % n];
      const den = prev.u.x * cur.u.y - prev.u.y * cur.u.x;
      if (Math.abs(den) < 1e-9) return cur.p;
      const t = ((cur.p.x - prev.p.x) * cur.u.y - (cur.p.y - prev.p.y) * cur.u.x) / den;
      return add(prev.p, scale(prev.u, t));
    });
    // Too narrow a loop for the chamfer (an inset edge turned round): leave it off.
    for (let i = 0; i < n; i++) {
      const e = sub(inner[(i + 1) % n], inner[i]);
      if (e.x * lines[i].u.x + e.y * lines[i].u.y <= 1e-6) return;
    }
    const y0 = yTop - height;
    for (let i = 0; i < n; i++) {
      const j = (i + 1) % n;
      const want = new THREE.Vector3(lines[i].inward.x * height, -width, lines[i].inward.y * height);
      this.quad(V(pts[i], y0), V(pts[j], y0), V(inner[j], yTop), V(inner[i], yTop), want);
    }
  }

  /** A vertical cylinder (or prism with `segments` sides). */
  cylinder(c: Vec2, r: number, y0: number, y1: number, segments = 12): void {
    const pts: Vec2[] = [];
    for (let i = 0; i < segments; i++) {
      const a = (i / segments) * Math.PI * 2;
      pts.push({ x: c.x + Math.cos(a) * r, y: c.y + Math.sin(a) * r });
    }
    this.prism(pts, y0, y1);
  }

  /** The merged mesh (null when nothing was added). */
  mesh(material: THREE.Material): THREE.Mesh | null {
    if (!this.pos.length) return null;
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(this.pos, 3));
    geo.computeVertexNormals();
    return new THREE.Mesh(geo, material);
  }
}

function dedupe(poly: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (const p of poly) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 1e-5) out.push(p);
  }
  if (out.length > 1 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) <= 1e-5) out.pop();
  return out;
}
