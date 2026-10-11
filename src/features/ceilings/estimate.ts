// Materials-list lines for ceilings: drywall area by ceiling type (sloped
// ceilings measured on the slope, trays including their sides, coffers
// including the beams), tray crown molding and coffer beams.

import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { floorHoleSources, registerEstimator, roomKind, type EstimateLine } from '../../core/registry';
import { holesIn } from '../rooms/index';
import { liftTriangles, liftedArea, perimeter } from './geom';
import { resolveCeiling, type ResolvedCeiling } from './resolve';
import type { CeilingType } from './spec';

export interface CeilingQuantities {
  /** Drywall surface (square inches) by ceiling type. */
  drywall: Partial<Record<CeilingType, number>>;
  /** Crown molding in trays (inches). */
  crown: number;
  /** Coffer beams (inches, perimeter beams included). */
  cofferBeams: number;
}

/** Surface area of one room's ceiling finish (square inches), and its extras. */
export function roomCeilingQuantities(r: ResolvedCeiling, holes: Vec2[][]): { area: number; crown: number; beams: number } {
  if (r.type === 'none' || !r.field) return { area: 0, crown: 0, beams: 0 };
  const cut = holesIn(r.room.inner, holes);
  if (cut.covered) return { area: 0, crown: 0, beams: 0 };
  let area = liftedArea(liftTriangles(r.room.inner, cut.holes, r.field));
  let crown = 0;
  let beams = 0;
  if (r.type === 'tray' && r.tray && !r.tray.sloped) {
    area += perimeter(r.tray.inner) * (r.tray.topY - r.tray.bandY);
    if (r.spec.trayCrown) crown += perimeter(r.tray.inner);
  }
  const band = r.coffers?.band;
  if (r.type === 'coffered' && r.coffers && band) {
    const grid = r.coffers.beams.reduce((s, b) => s + Math.hypot(b.b.x - b.a.x, b.b.y - b.a.y), 0);
    const ring = perimeter(band);
    beams = grid + ring;
    // Beam sides add drywall (two sides per grid beam, the inner side of the perimeter beam).
    area += grid * 2 * r.spec.beamDepth + ring * r.spec.beamDepth;
  }
  return { area, crown, beams };
}

export function ceilingQuantities(app: App): CeilingQuantities {
  const q: CeilingQuantities = { drywall: {}, crown: 0, cofferBeams: 0 };
  for (const level of app.store.data.levels) {
    const above = app.store.levelAbove(level.id);
    const holes: Vec2[][] = [];
    if (above) {
      for (const src of floorHoleSources.all()) {
        try {
          holes.push(...src.holes(app, above));
        } catch {
          // A failing source is reported by the 3D build.
        }
      }
      holes.push(...app.store.rooms(above.id).filter((r) => roomKind(r) === 'open-below').map((r) => r.center));
    }
    for (const room of app.store.rooms(level.id)) {
      const r = resolveCeiling(app, room);
      const x = roomCeilingQuantities(r, holes);
      if (x.area <= 0) continue;
      q.drywall[r.type] = (q.drywall[r.type] ?? 0) + x.area;
      q.crown += x.crown;
      q.cofferBeams += x.beams;
    }
  }
  return q;
}

const LABELS: Record<CeilingType, string> = {
  flat: 'flat',
  vaulted: 'vaulted (measured on slope)',
  cathedral: 'cathedral (measured on slope)',
  tray: 'tray (incl. sides)',
  coffered: 'coffered (incl. beam sides)',
  none: '',
};

/** Installed cost per square foot: sloped and detailed ceilings cost more to hang and finish. */
const COST: Record<CeilingType, number> = { flat: 1.9, vaulted: 2.4, cathedral: 2.4, tray: 2.7, coffered: 3.1, none: 0 };

registerEstimator({
  id: 'ceilings',
  estimate(app) {
    const q = ceilingQuantities(app);
    const lines: EstimateLine[] = [];
    for (const type of ['flat', 'vaulted', 'cathedral', 'tray', 'coffered'] as CeilingType[]) {
      const a = q.drywall[type];
      if (!a) continue;
      lines.push({
        category: 'Drywall',
        item: `Ceiling drywall 1/2", ${LABELS[type]}`,
        code: `drywall-ceiling-${type}`,
        qty: Math.ceil(a / 144),
        unit: 'sf',
        unitCost: COST[type],
      });
    }
    if (q.crown > 0) lines.push({ category: 'Trim', item: 'Crown molding, tray ceilings', code: 'crown-tray', qty: Math.ceil(q.crown / 12), unit: 'lf', unitCost: 4.5 });
    if (q.cofferBeams > 0) lines.push({ category: 'Trim', item: 'Coffer box beams (drywall/trim wrapped)', code: 'coffer-beam', qty: Math.ceil(q.cofferBeams / 12), unit: 'lf', unitCost: 28 });
    return lines;
  },
});
