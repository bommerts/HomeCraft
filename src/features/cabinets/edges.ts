// Countertop slabs with an edge profile (Square, Eased, Bevel, Full
// Bullnose): an extrusion whose top and bottom edges are rounded or
// chamfered without growing the outline, so overhangs stay as set.

import * as THREE from 'three';
import { prismGeometry } from '../../core/build3d';
import type { Vec2 } from '../../core/geometry';
import type { CounterEdge } from './spec';

/** The bevel of an edge profile on a slab of thickness t (null for a square edge). */
export function edgeBevel(edge: CounterEdge | undefined, t: number): { size: number; thickness: number; segments: number } | null {
  switch (edge) {
    case 'eased':
      return { size: Math.min(0.1875, t / 4), thickness: Math.min(0.1875, t / 4), segments: 2 };
    case 'bevel':
      return { size: Math.min(0.375, t / 3), thickness: Math.min(0.375, t / 3), segments: 1 };
    case 'bullnose':
      return { size: t / 2 - 0.005, thickness: t / 2 - 0.005, segments: 5 };
    default:
      return null;
  }
}

/** A countertop slab between heights y0..y1 over a plan outline with holes, with the edge profile. */
export function counterGeometry(poly: Vec2[], y0: number, y1: number, holes: Vec2[][], edge: CounterEdge | undefined): THREE.BufferGeometry | null {
  const b = edgeBevel(edge, y1 - y0);
  if (!b || poly.length < 3 || y1 - y0 < 0.05) return prismGeometry(poly, y0, y1, holes);
  const shape = new THREE.Shape(poly.map((p) => new THREE.Vector2(p.x, -p.y)));
  for (const h of holes) if (h.length >= 3) shape.holes.push(new THREE.Path(h.map((p) => new THREE.Vector2(p.x, -p.y))));
  const depth = Math.max(0.01, y1 - y0 - 2 * b.thickness);
  const geo = new THREE.ExtrudeGeometry(shape, {
    depth,
    bevelEnabled: true,
    bevelThickness: b.thickness,
    bevelSize: b.size,
    bevelOffset: -b.size,
    bevelSegments: b.segments,
    curveSegments: 4,
  });
  geo.rotateX(-Math.PI / 2);
  geo.translate(0, y0 + b.thickness, 0);
  return geo;
}
