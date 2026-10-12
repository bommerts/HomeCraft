// Accumulates flat-shaded triangles for many small parts (fence posts,
// pickets, rails) so a whole fence becomes one mesh per material. Faces are
// wound outward automatically. World coordinates: X = plan x, Y up, Z = plan y.

import * as THREE from 'three';

export type V3 = [number, number, number];

export class TriBuilder {
  readonly pos: number[] = [];

  get empty(): boolean {
    return this.pos.length === 0;
  }

  /** A quad a-b-c-d, wound so its normal points away from `inside`. */
  quad(a: V3, b: V3, c: V3, d: V3, inside: V3): void {
    const ux = b[0] - a[0];
    const uy = b[1] - a[1];
    const uz = b[2] - a[2];
    const vx = c[0] - a[0];
    const vy = c[1] - a[1];
    const vz = c[2] - a[2];
    const nx = uy * vz - uz * vy;
    const ny = uz * vx - ux * vz;
    const nz = ux * vy - uy * vx;
    const mx = (a[0] + c[0]) / 2 - inside[0];
    const my = (a[1] + c[1]) / 2 - inside[1];
    const mz = (a[2] + c[2]) / 2 - inside[2];
    if (nx * mx + ny * my + nz * mz >= 0) this.pos.push(...a, ...b, ...c, ...a, ...c, ...d);
    else this.pos.push(...a, ...c, ...b, ...a, ...d, ...c);
  }

  /** A triangle wound so its normal points away from `inside`. */
  tri(a: V3, b: V3, c: V3, inside: V3): void {
    const ux = b[0] - a[0];
    const uy = b[1] - a[1];
    const uz = b[2] - a[2];
    const vx = c[0] - a[0];
    const vy = c[1] - a[1];
    const vz = c[2] - a[2];
    const nx = uy * vz - uz * vy;
    const ny = uz * vx - ux * vz;
    const nz = ux * vy - uy * vx;
    const mx = (a[0] + b[0] + c[0]) / 3 - inside[0];
    const my = (a[1] + b[1] + c[1]) / 3 - inside[1];
    const mz = (a[2] + b[2] + c[2]) / 3 - inside[2];
    if (nx * mx + ny * my + nz * mz >= 0) this.pos.push(...a, ...b, ...c);
    else this.pos.push(...a, ...c, ...b);
  }

  /** A double-sided quad (thin panels such as chain-link fabric). */
  panel(a: V3, b: V3, c: V3, d: V3): void {
    this.pos.push(...a, ...b, ...c, ...a, ...c, ...d, ...a, ...c, ...b, ...a, ...d, ...c);
  }

  /** A hexahedron from its bottom ring (b0..b3) and top ring (t0..t3) in the same order. */
  hexa(b: V3[], t: V3[]): void {
    const c: V3 = [0, 0, 0];
    for (const p of [...b, ...t]) {
      c[0] += p[0] / 8;
      c[1] += p[1] / 8;
      c[2] += p[2] / 8;
    }
    this.quad(b[0], b[1], b[2], b[3], c);
    this.quad(t[0], t[1], t[2], t[3], c);
    for (let i = 0; i < 4; i++) {
      const j = (i + 1) % 4;
      this.quad(b[i], b[j], t[j], t[i], c);
    }
  }

  /**
   * A beam between two plan points whose cross-section stays vertical (it
   * shears to follow a slope, like a fence rail): bottom heights ya/yb at
   * each end, `height` tall, `width` thick, offset sideways by `side`.
   */
  beam(ax: number, az: number, ya: number, bx: number, bz: number, yb: number, width: number, height: number, side = 0): void {
    const L = Math.hypot(bx - ax, bz - az);
    if (L < 1e-6) return;
    const nx = -(bz - az) / L;
    const nz = (bx - ax) / L;
    const o1 = side - width / 2;
    const o2 = side + width / 2;
    const b: V3[] = [
      [ax + nx * o1, ya, az + nz * o1],
      [bx + nx * o1, yb, bz + nz * o1],
      [bx + nx * o2, yb, bz + nz * o2],
      [ax + nx * o2, ya, az + nz * o2],
    ];
    const t: V3[] = b.map((p, i) => [p[0], (i === 0 || i === 3 ? ya : yb) + height, p[2]]);
    this.hexa(b, t);
  }

  /** A vertical box (post, picket) centred on (x, z), rotated so its width runs along (ux, uz). */
  post(x: number, z: number, y0: number, y1: number, w: number, d: number, ux = 1, uz = 0): void {
    const nx = -uz;
    const nz = ux;
    const hw = w / 2;
    const hd = d / 2;
    const ring = (y: number): V3[] => [
      [x - ux * hw - nx * hd, y, z - uz * hw - nz * hd],
      [x + ux * hw - nx * hd, y, z + uz * hw - nz * hd],
      [x + ux * hw + nx * hd, y, z + uz * hw + nz * hd],
      [x - ux * hw + nx * hd, y, z - uz * hw + nz * hd],
    ];
    this.hexa(ring(y0), ring(y1));
  }

  /** A pyramid (picket points, finials) on a w × d base at y0 with apex at y0 + h. */
  pyramid(x: number, z: number, y0: number, h: number, w: number, d: number, ux = 1, uz = 0): void {
    const nx = -uz;
    const nz = ux;
    const hw = w / 2;
    const hd = d / 2;
    const base: V3[] = [
      [x - ux * hw - nx * hd, y0, z - uz * hw - nz * hd],
      [x + ux * hw - nx * hd, y0, z + uz * hw - nz * hd],
      [x + ux * hw + nx * hd, y0, z + uz * hw + nz * hd],
      [x - ux * hw + nx * hd, y0, z - uz * hw + nz * hd],
    ];
    const apex: V3 = [x, y0 + h, z];
    const c: V3 = [x, y0 + h / 4, z];
    this.quad(base[0], base[1], base[2], base[3], c);
    for (let i = 0; i < 4; i++) this.tri(base[i], base[(i + 1) % 4], apex, c);
  }

  /** A vertical cylinder (round posts) with `seg` sides. */
  cylinder(x: number, z: number, y0: number, y1: number, r: number, seg = 8): void {
    const c: V3 = [x, (y0 + y1) / 2, z];
    const pt = (i: number, y: number): V3 => [x + Math.cos((i / seg) * Math.PI * 2) * r, y, z + Math.sin((i / seg) * Math.PI * 2) * r];
    for (let i = 0; i < seg; i++) {
      this.quad(pt(i, y0), pt(i + 1, y0), pt(i + 1, y1), pt(i, y1), c);
      this.tri([x, y1, z], pt(i, y1), pt(i + 1, y1), [x, y0, z]);
    }
  }

  /** A round rail between two points (cross-section `seg`-gon of radius r, kept vertical). */
  tube(ax: number, az: number, ya: number, bx: number, bz: number, yb: number, r: number, seg = 6): void {
    const L = Math.hypot(bx - ax, bz - az);
    if (L < 1e-6) return;
    const nx = -(bz - az) / L;
    const nz = (bx - ax) / L;
    const ring = (x: number, z: number, y: number, i: number): V3 => {
      const a = (i / seg) * Math.PI * 2;
      return [x + nx * Math.cos(a) * r, y + Math.sin(a) * r, z + nz * Math.cos(a) * r];
    };
    for (let i = 0; i < seg; i++) {
      const mid: V3 = [(ax + bx) / 2, (ya + yb) / 2, (az + bz) / 2];
      this.quad(ring(ax, az, ya, i), ring(bx, bz, yb, i), ring(bx, bz, yb, i + 1), ring(ax, az, ya, i + 1), mid);
    }
  }

  geometry(): THREE.BufferGeometry {
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(this.pos, 3));
    g.computeVertexNormals();
    return g;
  }
}
