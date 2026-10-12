// Small helpers that accumulate triangles into one multi-material mesh
// (one draw call per material) for roof slabs, trim, gutters, skylights and
// dormers. World inches: X = plan x, Z = plan y, Y up.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';

export interface V3 {
  x: number;
  y: number;
  z: number;
}

export const v3 = (x: number, y: number, z: number): V3 => ({ x, y, z });
/** A plan point at height y. */
export const at = (p: Vec2, y: number): V3 => ({ x: p.x, y, z: p.y });
export const add3 = (a: V3, b: V3): V3 => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
export const sub3 = (a: V3, b: V3): V3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });
export const scale3 = (a: V3, s: number): V3 => ({ x: a.x * s, y: a.y * s, z: a.z * s });
export const dot3 = (a: V3, b: V3): number => a.x * b.x + a.y * b.y + a.z * b.z;
export const cross3 = (a: V3, b: V3): V3 => ({ x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x });
export const norm3 = (a: V3): V3 => {
  const l = Math.hypot(a.x, a.y, a.z);
  return l > 1e-12 ? scale3(a, 1 / l) : { x: 0, y: 0, z: 0 };
};

interface Group {
  mat: THREE.Material;
  surface: string | null;
  pos: number[];
  uv: number[];
}

export type UV = [number, number];

/**
 * Collects triangles grouped by (material, surface key). Triangles are
 * flipped when needed so they face `want`. With `uvs` the mesh keeps its own
 * UVs (inches), otherwise ctx.add gives it world-space UVs.
 */
export class GeoBuilder {
  private groups: Group[] = [];
  private byKey = new Map<string, Group>();

  constructor(readonly ownUVs = false) {}

  get empty(): boolean {
    return this.groups.every((g) => g.pos.length === 0);
  }

  private group(mat: THREE.Material, surface: string | null): Group {
    const k = `${mat.uuid}|${surface ?? ''}`;
    let g = this.byKey.get(k);
    if (!g) {
      g = { mat, surface, pos: [], uv: [] };
      this.byKey.set(k, g);
      this.groups.push(g);
    }
    return g;
  }

  tri(mat: THREE.Material, surface: string | null, a: V3, b: V3, c: V3, want?: V3, uvs?: [UV, UV, UV]): void {
    const n = cross3(sub3(b, a), sub3(c, a));
    if (Math.hypot(n.x, n.y, n.z) < 1e-10) return;
    const g = this.group(mat, surface);
    const flip = want ? dot3(n, want) < 0 : false;
    const vs = flip ? [a, c, b] : [a, b, c];
    const us = uvs ? (flip ? [uvs[0], uvs[2], uvs[1]] : uvs) : null;
    for (let i = 0; i < 3; i++) {
      g.pos.push(vs[i].x, vs[i].y, vs[i].z);
      if (this.ownUVs) g.uv.push(us ? us[i][0] : 0, us ? us[i][1] : 0);
    }
  }

  /** Quad a-b-c-d (in order around it). */
  quad(mat: THREE.Material, surface: string | null, a: V3, b: V3, c: V3, d: V3, want?: V3, uvs?: [UV, UV, UV, UV]): void {
    this.tri(mat, surface, a, b, c, want, uvs ? [uvs[0], uvs[1], uvs[2]] : undefined);
    this.tri(mat, surface, a, c, d, want, uvs ? [uvs[0], uvs[2], uvs[3]] : undefined);
  }

  /**
   * A planar polygon given in 2D (with holes) and mapped to 3D by `to3`.
   * `uv` gives each 2D point's texture coordinate (own-UV builders).
   */
  polygon(mat: THREE.Material, surface: string | null, contour: Vec2[], holes: Vec2[][], to3: (p: Vec2) => V3, want: V3, uv?: (p: Vec2) => UV): void {
    if (contour.length < 3) return;
    const c2 = contour.map((p) => new THREE.Vector2(p.x, p.y));
    const h2 = holes.filter((h) => h.length >= 3).map((h) => h.map((p) => new THREE.Vector2(p.x, p.y)));
    let faces: number[][];
    try {
      faces = THREE.ShapeUtils.triangulateShape(c2, h2);
    } catch {
      return;
    }
    const all = [...contour, ...holes.filter((h) => h.length >= 3).flat()];
    const p3 = all.map(to3);
    for (const f of faces) {
      const [i, j, k] = f;
      if (all[i] === undefined || all[j] === undefined || all[k] === undefined) continue;
      this.tri(mat, surface, p3[i], p3[j], p3[k], want, uv ? [uv(all[i]), uv(all[j]), uv(all[k])] : undefined);
    }
  }

  /** A box between two points with a square-ish section (w along `side`, d across). */
  boxAlong(mat: THREE.Material, surface: string | null, from: V3, to: V3, side: V3, w: number, d: number): void {
    const z = norm3(sub3(to, from));
    if (Math.hypot(z.x, z.y, z.z) < 1e-9) return;
    let x = sub3(side, scale3(z, dot3(side, z)));
    if (Math.hypot(x.x, x.y, x.z) < 1e-6) x = Math.abs(z.y) < 0.9 ? cross3(z, v3(0, 1, 0)) : cross3(z, v3(1, 0, 0));
    x = norm3(x);
    const y = norm3(cross3(z, x));
    const hw = scale3(x, w / 2);
    const hd = scale3(y, d / 2);
    const corner = (p: V3, sx: number, sy: number): V3 => add3(add3(p, scale3(hw, sx)), scale3(hd, sy));
    const f = [corner(from, -1, -1), corner(from, 1, -1), corner(from, 1, 1), corner(from, -1, 1)];
    const t = [corner(to, -1, -1), corner(to, 1, -1), corner(to, 1, 1), corner(to, -1, 1)];
    const center = scale3(add3(from, to), 0.5);
    const outward = (a: V3, b: V3, c: V3): V3 => sub3(scale3(add3(add3(a, b), c), 1 / 3), center);
    for (let i = 0; i < 4; i++) {
      const j = (i + 1) % 4;
      this.quad(mat, surface, f[i], f[j], t[j], t[i], outward(f[i], f[j], t[j]));
    }
    this.quad(mat, surface, f[0], f[1], f[2], f[3], scale3(z, -1));
    this.quad(mat, surface, t[0], t[1], t[2], t[3], z);
  }

  /** A box given in some local frame (x0..x1, y0..y1, z0..z1) mapped to world by `to3`. */
  box(mat: THREE.Material, surface: string | null, to3: (x: number, y: number, z: number) => V3, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number): void {
    if (x1 - x0 < 1e-6 || y1 - y0 < 1e-6 || z1 - z0 < 1e-6) return;
    const c = [to3(x0, y0, z0), to3(x1, y0, z0), to3(x1, y1, z0), to3(x0, y1, z0), to3(x0, y0, z1), to3(x1, y0, z1), to3(x1, y1, z1), to3(x0, y1, z1)];
    const centre = to3((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2);
    const faces = [
      [0, 1, 2, 3],
      [4, 5, 6, 7],
      [0, 1, 5, 4],
      [3, 2, 6, 7],
      [0, 3, 7, 4],
      [1, 2, 6, 5],
    ];
    for (const [a, b, cc, d] of faces) {
      const fc = scale3(add3(add3(c[a], c[b]), add3(c[cc], c[d])), 0.25);
      this.quad(mat, surface, c[a], c[b], c[cc], c[d], sub3(fc, centre));
    }
  }

  /**
   * A solid from a vertical polygon: 2D points (s along `dir`, y absolute
   * height) from `origin`, extruded `thickness` along the plan direction `into`.
   * The first face (at origin) faces away from `into`.
   */
  verticalSolid(
    mat: THREE.Material,
    surface: string | null,
    origin: Vec2,
    dir: Vec2,
    into: Vec2,
    outline: Vec2[],
    holes: Vec2[][],
    thickness: number,
    backMat?: THREE.Material,
  ): void {
    if (outline.length < 3) return;
    const to3 = (p: Vec2, off: number): V3 => at({ x: origin.x + dir.x * p.x + into.x * off, y: origin.y + dir.y * p.x + into.y * off }, p.y);
    const front = scale3(v3(into.x, 0, into.y), -1);
    this.polygon(mat, surface, outline, holes, (p) => to3(p, 0), front);
    this.polygon(backMat ?? mat, backMat ? null : surface, outline, holes, (p) => to3(p, thickness), scale3(front, -1));
    const sides = (loop: Vec2[]): void => {
      let a2 = 0;
      for (let i = 0; i < loop.length; i++) a2 += loop[i].x * loop[(i + 1) % loop.length].y - loop[(i + 1) % loop.length].x * loop[i].y;
      for (let i = 0; i < loop.length; i++) {
        const p = loop[i];
        const q = loop[(i + 1) % loop.length];
        // Outward (2D) for the solid: out of the outline, into the holes.
        const e = { x: q.x - p.x, y: q.y - p.y };
        let nrm = a2 >= 0 ? { x: e.y, y: -e.x } : { x: -e.y, y: e.x };
        if (loop !== outline) nrm = { x: -nrm.x, y: -nrm.y };
        const want = add3(scale3(v3(dir.x, 0, dir.y), nrm.x), v3(0, nrm.y, 0));
        this.quad(mat, null, to3(p, 0), to3(q, 0), to3(q, thickness), to3(p, thickness), want);
      }
    };
    sides(outline);
    for (const h of holes) sides(h);
  }

  /** The finished mesh (null when empty); `userData.surfaces` holds each group's surface key. */
  mesh(): THREE.Mesh | null {
    const groups = this.groups.filter((g) => g.pos.length);
    if (!groups.length) return null;
    const geo = new THREE.BufferGeometry();
    const pos: number[] = [];
    const uv: number[] = [];
    const mats: THREE.Material[] = [];
    const keys: (string | null)[] = [];
    for (const g of groups) {
      geo.addGroup(pos.length / 3, g.pos.length / 3, mats.length);
      mats.push(g.mat);
      keys.push(g.surface);
      for (const x of g.pos) pos.push(x);
      for (const x of g.uv) uv.push(x);
    }
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    if (this.ownUVs) geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.computeVertexNormals();
    const mesh = new THREE.Mesh(geo, mats);
    mesh.userData.surfaces = keys;
    if (this.ownUVs) mesh.userData.keepUVs = true;
    return mesh;
  }
}
