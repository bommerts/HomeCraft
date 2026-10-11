// Materials list lines for roofs (category Roofing / Exterior Trim):
// shingles and underlayment by the square (+10% waste), drip edge, ridge and
// hip cap, valley flashing, gutters and downspouts, fascia, soffit, skylights.

import { polygonArea } from '../../core/geometry';
import { registerEstimator, type EstimateLine } from '../../core/registry';
import { analyzeRoof, lineLength, planArea, planeArea } from './analysis';
import { downspoutSpots, gutterRuns, wallSpans } from './build3d';
import { formatLength } from '../../core/units';
import { regionsOf } from './poly';
import { roofSettings } from './types';

const SQ = 144 * 100;
const round = (x: number, step = 1): number => Math.round(Math.ceil(x / step - 1e-9) * step * 100) / 100;

registerEstimator({
  id: 'roofs',
  estimate(app): EstimateLine[] {
    const d = app.store.data;
    const planes = (d.roofPlanes ?? []).filter((p) => p.outline.length >= 3);
    if (!planes.length) return [];
    const rs = roofSettings(d.settings);
    const { lines } = analyzeRoof(planes, wallSpans(app.store));
    const out: EstimateLine[] = [];
    const surface = planes.reduce((s, p) => s + planeArea(p), 0);
    const len = (kinds: string[]): number => lines.filter((l) => kinds.includes(l.kind)).reduce((s, l) => s + lineLength(l), 0) / 12;
    const squares = (surface * 1.1) / SQ;
    out.push({ category: 'Roofing', item: 'Roofing, by the square (incl. 10% waste)', code: 'roofing-sq', qty: round(squares, 1 / 3), unit: 'sq', unitCost: 135, notes: `${Math.round(surface / 144)} sf of roof surface` });
    out.push({ category: 'Roofing', item: 'Synthetic underlayment (incl. 10% waste)', code: 'roof-underlayment-sq', qty: round(squares, 1 / 3), unit: 'sq', unitCost: 28 });
    const drip = len(['eave', 'rake']);
    if (drip > 0) out.push({ category: 'Roofing', item: 'Drip edge', code: 'roof-drip-edge-lf', qty: round(drip * 1.05), unit: 'lf', unitCost: 1.35 });
    const cap = len(['ridge', 'hip']);
    if (cap > 0) out.push({ category: 'Roofing', item: 'Ridge and hip cap', code: 'roof-ridge-cap-lf', qty: round(cap), unit: 'lf', unitCost: 3.25, notes: `ridges ${Math.round(len(['ridge']))} lf, hips ${Math.round(len(['hip']))} lf` });
    const valley = len(['valley']);
    if (valley > 0) out.push({ category: 'Roofing', item: 'Valley flashing', code: 'roof-valley-lf', qty: round(valley), unit: 'lf', unitCost: 4.5 });
    const wall = len(['wall']);
    if (wall > 0) out.push({ category: 'Roofing', item: 'Step/wall flashing', code: 'roof-wall-flashing-lf', qty: round(wall), unit: 'lf', unitCost: 3 });
    if (rs.gutters) {
      const runs = gutterRuns(lines);
      const gl = runs.reduce((s, r) => {
        let L = 0;
        const n = r.pts.length;
        for (let i = 0; i < (r.closed ? n : n - 1); i++) L += Math.hypot(r.pts[(i + 1) % n].x - r.pts[i].x, r.pts[(i + 1) % n].y - r.pts[i].y);
        return s + L / 12;
      }, 0);
      const spouts = runs.reduce((s, r) => s + downspoutSpots(r).length, 0);
      if (gl > 0) {
        out.push({ category: 'Exterior Trim', item: 'K-style gutter, 5"', code: 'gutter-k5-lf', qty: round(gl), unit: 'lf', unitCost: 7.5 });
        out.push({ category: 'Exterior Trim', item: 'Downspout with elbows', code: 'downspout-ea', qty: spouts, unit: 'ea', unitCost: 55 });
      }
    }
    const fascia = len(['eave', 'rake', 'top']);
    if (fascia > 0) out.push({ category: 'Exterior Trim', item: `Fascia board, ${formatLength(rs.fasciaHeight)}`, code: 'fascia-lf', qty: round(fascia * 1.05), unit: 'lf', unitCost: 4.25 });
    // Soffit: roof plan area beyond the walls under it.
    let soffit = 0;
    for (const level of d.levels) {
      const mine = planes.filter((p) => p.levelId === level.id && !p.dormerId);
      if (!mine.length) continue;
      const i = d.levels.indexOf(level);
      const above = d.levels[i + 1];
      const regions = regionsOf(app.store.footprints(level.id), above ? app.store.footprints(above.id) : []);
      const covered = regions.reduce((s, r) => s + Math.abs(polygonArea(r.outer)) - r.holes.reduce((t, h) => t + Math.abs(polygonArea(h)), 0), 0);
      soffit += Math.max(0, mine.reduce((s, p) => s + planArea(p.outline), 0) - covered);
    }
    if (soffit > 0) out.push({ category: 'Exterior Trim', item: rs.soffit === 'boxed' ? 'Soffit, boxed (vented)' : 'Soffit, sloped (vented)', code: 'soffit-sf', qty: round(soffit / 144), unit: 'sf', unitCost: 5.5 });
    const sky = (d.skylights ?? []).length;
    if (sky) out.push({ category: 'Roofing', item: 'Skylight with flashing kit', code: 'skylight-ea', qty: sky, unit: 'ea', unitCost: 680 });
    const dormers = (d.dormers ?? []).length;
    if (dormers) out.push({ category: 'Roofing', item: 'Dormer (framing, sheathing, flashing)', code: 'dormer-ea', qty: dormers, unit: 'ea', unitCost: 2400 });
    return out;
  },
});
