// Splitting a run's countertop (or backsplash) mesh among the cabinets under
// it: each cabinet's cell is the intersection of half-planes along the edges
// it shares with its neighbours in the run, so the pieces fit together into
// exactly the original surface (no seams, edge profiles intact). Each piece
// belongs to its cabinet: clicking the counter in 3D selects the cabinet
// below it, and a cabinet's Specification preview shows its own part of the
// counter, as in Chief Architect.
//
// Plan x/y map to 3D x/z (y is up), as everywhere in the 3D builders.

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';

/** A vertical half-plane in plan: the points p with dot(p, n) >= c. */
export interface HalfPlane {
  n: Vec2;
  c: number;
}

/** A cabinet's share of a run: the intersection of its half-planes (all of the plan when empty). */
export interface RunCell {
  id: string;
  planes: HalfPlane[];
}

/** A vertex: position then normal. */
type V = [number, number, number, number, number, number];

const EPS = 1e-7;

function side(v: V, h: HalfPlane): number {
  return v[0] * h.n.x + v[2] * h.n.y - h.c;
}

function lerp(a: V, b: V, t: number): V {
  return a.map((x, i) => x + (b[i] - x) * t) as V;
}

/** Sutherland–Hodgman: the part of a convex polygon on the kept side (`sign` = 1 inside, -1 outside). */
function clip(poly: V[], h: HalfPlane, sign: 1 | -1): V[] {
  const out: V[] = [];
  const n = poly.length;
  for (let i = 0; i < n; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % n];
    const da = sign * side(a, h);
    const db = sign * side(b, h);
    if (da >= 0) out.push(a);
    if ((da >= 0) !== (db >= 0)) {
      const t = da / (da - db);
      out.push(lerp(a, b, t));
    }
  }
  return out;
}

function area2(poly: V[]): number {
  // Twice the area of the polygon in 3D (length of the summed cross products).
  let x = 0;
  let y = 0;
  let z = 0;
  const p0 = poly[0];
  for (let i = 1; i + 1 < poly.length; i++) {
    const a = poly[i];
    const b = poly[i + 1];
    const ux = a[0] - p0[0];
    const uy = a[1] - p0[1];
    const uz = a[2] - p0[2];
    const vx = b[0] - p0[0];
    const vy = b[1] - p0[1];
    const vz = b[2] - p0[2];
    x += uy * vz - uz * vy;
    y += uz * vx - ux * vz;
    z += ux * vy - uy * vx;
  }
  return Math.hypot(x, y, z);
}

/** Split a polygon by a half-plane into its inside and outside parts (a face lying in the plane stays inside). */
function split(poly: V[], h: HalfPlane): [V[] | null, V[] | null] {
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of poly) {
    const d = side(v, h);
    lo = Math.min(lo, d);
    hi = Math.max(hi, d);
  }
  if (lo >= -EPS) return [poly, null];
  if (hi <= EPS) return [null, poly];
  const a = clip(poly, h, 1);
  const b = clip(poly, h, -1);
  return [a.length >= 3 && area2(a) > 1e-9 ? a : null, b.length >= 3 && area2(b) > 1e-9 ? b : null];
}

function triangles(geo: THREE.BufferGeometry): V[][] {
  const g = geo.index ? geo.toNonIndexed() : geo;
  const pos = g.getAttribute('position');
  const nor = g.getAttribute('normal');
  const out: V[][] = [];
  for (let i = 0; i + 2 < pos.count; i += 3) {
    const tri: V[] = [];
    for (let k = 0; k < 3; k++) {
      const j = i + k;
      tri.push([pos.getX(j), pos.getY(j), pos.getZ(j), nor ? nor.getX(j) : 0, nor ? nor.getY(j) : 1, nor ? nor.getZ(j) : 0]);
    }
    out.push(tri);
  }
  if (g !== geo) g.dispose();
  return out;
}

function toGeometry(polys: V[][]): THREE.BufferGeometry {
  const pos: number[] = [];
  const nor: number[] = [];
  for (const p of polys) {
    for (let i = 1; i + 1 < p.length; i++) {
      for (const v of [p[0], p[i], p[i + 1]]) {
        pos.push(v[0], v[1], v[2]);
        const L = Math.hypot(v[3], v[4], v[5]) || 1;
        nor.push(v[3] / L, v[4] / L, v[5] / L);
      }
    }
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
  return geo;
}

/**
 * Split a mesh geometry among cells, in order (a part inside two cells goes
 * to the first). What no cell takes goes to `fallback`. Returns one geometry
 * per id that got anything; the input geometry is not changed.
 */
export function splitByCells(geo: THREE.BufferGeometry, cells: RunCell[], fallback: string): Map<string, THREE.BufferGeometry> {
  let rest: V[][] = triangles(geo);
  const parts = new Map<string, V[][]>();
  const take = (id: string, polys: V[][]): void => {
    if (!polys.length) return;
    const list = parts.get(id) ?? [];
    list.push(...polys);
    parts.set(id, list);
  };
  for (const cell of cells) {
    if (!rest.length) break;
    let inside = rest;
    const outside: V[][] = [];
    for (const h of cell.planes) {
      const next: V[][] = [];
      for (const p of inside) {
        const [a, b] = split(p, h);
        if (a) next.push(a);
        if (b) outside.push(b);
      }
      inside = next;
    }
    take(cell.id, inside);
    rest = outside;
  }
  take(fallback, rest);
  const out = new Map<string, THREE.BufferGeometry>();
  for (const [id, polys] of parts) out.set(id, toGeometry(polys));
  return out;
}

/** Total surface area of a geometry (for tests). */
export function surfaceArea(geo: THREE.BufferGeometry): number {
  return triangles(geo).reduce((s, t) => s + area2(t) / 2, 0);
}
