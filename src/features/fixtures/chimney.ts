// Chimney height: the stack ends 24" above the highest roof surface within
// 10 feet of it horizontally (which includes the roof it passes through —
// the IRC "2 feet higher than anything within 10 feet" rule), or 36" above
// the top of the highest wall when there is no roof nearby. Pure functions
// (no DOM, no three.js) so they are unit-tested in node.

import { closestOnSegment, pointInPolygon, type Vec2 } from '../../core/geometry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';

export const CHIMNEY_CLEARANCE = 24;
export const NO_ROOF_CLEARANCE = 36;
/** Horizontal distance within which roofs count (10 ft). */
export const CHIMNEY_RADIUS = 120;

export interface ChimneyInput {
  /** The stack's plan footprint. */
  footprint: Vec2[];
  planes: RoofPlane[];
  /** Absolute height of the highest wall top (used when no roof is near). */
  wallTop: number;
  /** Absolute height where the stack starts. */
  base: number;
  clearance?: number;
  noRoofClearance?: number;
  radius?: number;
}

export interface ChimneyResult {
  /** Absolute height of the top of the stack. */
  top: number;
  /** The highest roof surface considered, or null when there is no roof near. */
  roof: number | null;
}

/** Distance from p to a polygon (0 inside). */
export function distToPolygon(p: Vec2, poly: Vec2[]): number {
  if (poly.length >= 3 && pointInPolygon(p, poly)) return 0;
  let best = Infinity;
  for (let i = 0; i < poly.length; i++) best = Math.min(best, closestOnSegment(p, poly[i], poly[(i + 1) % poly.length]).d);
  return best;
}

/** Highest roof surface height within `radius` of the footprint, or null. */
export function highestRoofNear(footprint: Vec2[], planes: RoofPlane[], radius = CHIMNEY_RADIUS): number | null {
  if (!footprint.length || !planes.length) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const p of footprint) {
    minX = Math.min(minX, p.x);
    minY = Math.min(minY, p.y);
    maxX = Math.max(maxX, p.x);
    maxY = Math.max(maxY, p.y);
  }
  // Candidate points: the footprint itself, a grid around it, and points
  // along every roof outline edge (ridges and hips are outline edges).
  const pts: Vec2[] = [...footprint, { x: (minX + maxX) / 2, y: (minY + maxY) / 2 }];
  const step = 6;
  for (let x = minX - radius; x <= maxX + radius + 1e-6; x += step) for (let y = minY - radius; y <= maxY + radius + 1e-6; y += step) pts.push({ x, y });
  for (const plane of planes) {
    const o = plane.outline;
    for (let i = 0; i < o.length; i++) {
      const a = o[i];
      const b = o[(i + 1) % o.length];
      const len = Math.hypot(b.x - a.x, b.y - a.y);
      const n = Math.max(1, Math.ceil(len / 3));
      for (let k = 0; k <= n; k++) pts.push({ x: a.x + ((b.x - a.x) * k) / n, y: a.y + ((b.y - a.y) * k) / n });
    }
  }
  let best: number | null = null;
  for (const p of pts) {
    if (distToPolygon(p, footprint) > radius + 1e-6) continue;
    for (const plane of planes) {
      if (!plane.outline || plane.outline.length < 3) continue;
      // Points on the outline count as inside (ridges).
      if (!pointInPolygon(p, plane.outline) && distToPolygon(p, plane.outline) > 0.01) continue;
      const h = roofHeightAt(plane, p);
      if (Number.isFinite(h) && (best === null || h > best)) best = h;
    }
  }
  return best;
}

export function chimneyTop(input: ChimneyInput): ChimneyResult {
  const roof = highestRoofNear(input.footprint, input.planes, input.radius ?? CHIMNEY_RADIUS);
  const top = roof !== null ? roof + (input.clearance ?? CHIMNEY_CLEARANCE) : input.wallTop + (input.noRoofClearance ?? NO_ROOF_CLEARANCE);
  return { top: Math.max(top, input.base + 12), roof };
}
