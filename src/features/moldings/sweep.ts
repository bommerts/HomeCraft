// Sweep a molding profile along runs: one non-indexed BufferGeometry with
// mitred corners, smooth shading across the profile's curves, crisp edges
// at its corners and mitres, and end caps where a run stops at a door
// casing or cabinet. World: X = plan x, Z = plan y, Y up (inches).

import * as THREE from 'three';
import type { Vec2 } from '../../core/geometry';
import type { MoldingRun } from './runs';

/** Normals of adjacent profile faces closer than this (degrees) are smoothed. */
const SMOOTH_DEG = 38;

interface ProfileEdge {
  a: Vec2;
  b: Vec2;
  /** Shading normals (profile space: x = out from the wall, y = up) at a and b. */
  na: Vec2;
  nb: Vec2;
}

function unit(v: Vec2): Vec2 {
  const l = Math.hypot(v.x, v.y);
  return l > 1e-12 ? { x: v.x / l, y: v.y / l } : { x: 0, y: 0 };
}

/** Profile edges of a counter-clockwise outline, with smoothed shading normals. */
function profileEdges(outline: Vec2[]): ProfileEdge[] {
  const m = outline.length;
  // Outward face normal of edge k (right of a -> b for a CCW outline).
  const face = outline.map((a, k) => {
    const b = outline[(k + 1) % m];
    return unit({ x: b.y - a.y, y: -(b.x - a.x) });
  });
  const cos = Math.cos((SMOOTH_DEG * Math.PI) / 180);
  const at = (k: number, other: number): Vec2 => {
    const f = face[k];
    const g = face[(other + m) % m];
    return f.x * g.x + f.y * g.y >= cos ? unit({ x: f.x + g.x, y: f.y + g.y }) : f;
  };
  return outline.map((a, k) => ({ a, b: outline[(k + 1) % m], na: at(k, k - 1), nb: at(k, k + 1) }));
}

/**
 * Corner offset directions of a run: at a joint between segments with
 * inward normals n1 and n2 the profile follows the mitre (n1 + n2) /
 * (1 + n1·n2), which keeps it at its true depth from both walls.
 */
export function mitreVectors(run: MoldingRun): Vec2[] {
  const { pts, normals, closed } = run;
  const n = pts.length;
  const segs = normals.length;
  const out: Vec2[] = [];
  for (let j = 0; j < n; j++) {
    const hasPrev = closed || j > 0;
    const hasNext = closed || j < n - 1;
    const prev = hasPrev ? normals[(j - 1 + segs) % segs] : null;
    const next = hasNext ? normals[j % segs] : null;
    if (prev && next) {
      const d = 1 + prev.x * next.x + prev.y * next.y;
      if (d < 0.05) out.push(next);
      else out.push({ x: (prev.x + next.x) / d, y: (prev.y + next.y) / d });
    } else out.push((prev ?? next)!);
  }
  return out;
}

class Collector {
  pos: number[] = [];
  nrm: number[] = [];
  tri(a: THREE.Vector3, b: THREE.Vector3, c: THREE.Vector3, na: THREE.Vector3, nb: THREE.Vector3, nc: THREE.Vector3): void {
    const e1 = new THREE.Vector3().subVectors(b, a);
    const e2 = new THREE.Vector3().subVectors(c, a);
    const g = new THREE.Vector3().crossVectors(e1, e2);
    if (g.lengthSq() < 1e-14) return;
    // Wind so the front face looks along the shading normals.
    const want = new THREE.Vector3().add(na).add(nb).add(nc);
    if (g.dot(want) < 0) {
      this.push(a, na);
      this.push(c, nc);
      this.push(b, nb);
    } else {
      this.push(a, na);
      this.push(b, nb);
      this.push(c, nc);
    }
  }
  private push(p: THREE.Vector3, n: THREE.Vector3): void {
    this.pos.push(p.x, p.y, p.z);
    this.nrm.push(n.x, n.y, n.z);
  }
}

/**
 * Sweep `outline` (profile space, counter-clockwise) along each run at base
 * height `y` (the floor for base and chair rail, the ceiling for crown).
 * Returns null when nothing is produced.
 */
export function sweepRuns(runs: MoldingRun[], outline: Vec2[], y: number): THREE.BufferGeometry | null {
  if (outline.length < 3) return null;
  const edges = profileEdges(outline);
  const capTris = THREE.ShapeUtils.triangulateShape(
    outline.map((p) => new THREE.Vector2(p.x, p.y)),
    [],
  );
  const out = new Collector();
  const V = (p: Vec2, m: Vec2, q: Vec2): THREE.Vector3 => new THREE.Vector3(p.x + m.x * q.x, y + q.y, p.y + m.y * q.x);
  const W = (n: Vec2, q: Vec2): THREE.Vector3 => new THREE.Vector3(n.x * q.x, q.y, n.y * q.x).normalize();
  for (const run of runs) {
    const n = run.pts.length;
    if (n < 2) continue;
    const mitre = mitreVectors(run);
    const segs = run.closed ? n : n - 1;
    for (let j = 0; j < segs; j++) {
      const p0 = run.pts[j];
      const p1 = run.pts[(j + 1) % n];
      const m0 = mitre[j];
      const m1 = mitre[(j + 1) % n];
      const nIn = run.normals[j];
      // Keep a very short segment between two inside corners from turning inside out.
      const u = { x: p1.x - p0.x, y: p1.y - p0.y };
      for (const e of edges) {
        let a0 = V(p0, m0, e.a);
        let a1 = V(p1, m1, e.a);
        let b0 = V(p0, m0, e.b);
        let b1 = V(p1, m1, e.b);
        if ((a1.x - a0.x) * u.x + (a1.z - a0.z) * u.y < 0) a0 = a1 = a0.clone().add(a1).multiplyScalar(0.5);
        if ((b1.x - b0.x) * u.x + (b1.z - b0.z) * u.y < 0) b0 = b1 = b0.clone().add(b1).multiplyScalar(0.5);
        const na = W(nIn, e.na);
        const nb = W(nIn, e.nb);
        out.tri(a0, a1, b1, na, na, nb);
        out.tri(a0, b1, b0, na, nb, nb);
      }
    }
    if (!run.closed) {
      // End caps, facing away from the run at its start and at its end.
      const ends: [number, number][] = [
        [0, 1],
        [n - 1, n - 2],
      ];
      for (const [j, k] of ends) {
        const p = run.pts[j];
        const dir = { x: p.x - run.pts[k].x, y: p.y - run.pts[k].y };
        const len = Math.hypot(dir.x, dir.y) || 1;
        const cn = new THREE.Vector3(dir.x / len, 0, dir.y / len);
        for (const t of capTris) {
          const [a, b, c] = t.map((i) => V(p, mitre[j], outline[i]));
          out.tri(a, b, c, cn, cn, cn);
        }
      }
    }
  }
  if (!out.pos.length) return null;
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(out.pos, 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute(out.nrm, 3));
  return geo;
}
