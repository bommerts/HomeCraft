// Pure edits of one roof plane as the Roof Plane Specification dialog makes
// them [M p.845-847]: Ridge Top, Baseline and Fascia Top heights and the
// Pitch are interlocked. The locked value is the pivot: changing the pitch
// turns the plane about it; changing another height turns the plane about
// it too, or, with the Pitch locked, moves the plane up or down. Heights are
// absolute (from Floor 1's 0" datum), at the top of the roof structure.

import { add, dot, scale, sub, type Vec2 } from '../../core/geometry';
import type { RoofPlane } from '../../core/shared';
import { verticalThickness } from './types';

export type HeightLock = 'baseline' | 'ridge' | 'fascia' | 'pitch';
export type HeightKind = 'baseline' | 'ridge' | 'fascia';

/** Horizontal distance from the baseline, uphill (negative over the eave overhang). */
export const runOf = (p: RoofPlane, q: Vec2): number => dot(sub(q, p.baseA), p.up);

export interface PlaneHeights {
  baseline: number;
  /** Highest point (the ridge for most planes). */
  ridge: number;
  /** The eave (lowest edge) top. */
  fascia: number;
  runRidge: number;
  runFascia: number;
}

export function planeHeights(p: RoofPlane): PlaneHeights {
  const runs = p.outline.map((q) => runOf(p, q));
  const runRidge = Math.max(...runs);
  const runFascia = Math.min(...runs);
  const k = p.pitch / 12;
  return { baseline: p.baseHeight, ridge: p.baseHeight + k * runRidge, fascia: p.baseHeight + k * runFascia, runRidge, runFascia };
}

const runFor = (h: PlaneHeights, which: HeightKind): number => (which === 'baseline' ? 0 : which === 'ridge' ? h.runRidge : h.runFascia);
const r4 = (x: number): number => Math.round(x * 1e4) / 1e4;

/** Keep the plane's square (perpendicular) thickness when its pitch changes. */
function repitch(p: RoofPlane, pitch: number): void {
  const square = p.thickness / Math.sqrt(1 + (p.pitch / 12) ** 2);
  p.pitch = Math.max(0, pitch);
  p.thickness = r4(verticalThickness(square, p.pitch));
}

/** Change the pitch, pivoting about the locked height (the baseline when the pitch itself is locked). */
export function setPlanePitch(p: RoofPlane, pitch: number, lock: HeightLock = 'baseline'): void {
  const h = planeHeights(p);
  const pivot: HeightKind = lock === 'pitch' ? 'baseline' : lock;
  const run = runFor(h, pivot);
  const keep = h[pivot];
  repitch(p, pitch);
  p.baseHeight = r4(keep - (p.pitch / 12) * run);
}

/**
 * Set one of the three heights. With the pitch locked (or when the changed
 * height is the locked one) the plane moves vertically; otherwise it turns
 * about the locked height so both values hold.
 */
export function setPlaneHeight(p: RoofPlane, which: HeightKind, value: number, lock: HeightLock = 'baseline'): void {
  const h = planeHeights(p);
  const runX = runFor(h, which);
  if (lock === 'pitch' || lock === which) {
    p.baseHeight = r4(p.baseHeight + (value - h[which]));
    return;
  }
  const runL = runFor(h, lock);
  if (Math.abs(runX - runL) < 0.5) {
    p.baseHeight = r4(p.baseHeight + (value - h[which]));
    return;
  }
  const pitch = (12 * (value - h[lock])) / (runX - runL);
  if (pitch < 0) return; // would turn the plane over: keep it
  repitch(p, pitch);
  p.baseHeight = r4(h[lock] - (p.pitch / 12) * runL);
}

/** Overhang from Baseline: move the plane's lowest edge so it lies `overhang` outside the baseline. */
export function setPlaneOverhang(p: RoofPlane, overhang: number): void {
  const h = planeHeights(p);
  const target = -Math.max(0, overhang);
  const delta = target - h.runFascia;
  if (Math.abs(delta) < 1e-6) return;
  // The points on the eave line move straight out; the rest stay.
  p.outline = p.outline.map((q) => (Math.abs(runOf(p, q) - h.runFascia) < 0.05 ? roundPt(add(q, scale(p.up, delta))) : q));
}

const roundPt = (q: Vec2): Vec2 => ({ x: Math.round(q.x * 1000) / 1000, y: Math.round(q.y * 1000) / 1000 });
