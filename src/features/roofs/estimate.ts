// Materials list lines for roofs (category Roofing / Exterior Trim):
// shingles and underlayment by the square (+10% waste), low-slope roofing, drip edge, ridge and
// hip cap, valley flashing, gutters and downspouts, fascia, soffit, skylights.

import { polygonArea } from '../../core/geometry';
import { registerEstimator, type EstimateLine } from '../../core/registry';
import { analyzeRoof, lineLength, planArea, planeArea } from './analysis';
import { downspoutSpots, gutterRuns, wallSpans } from './build3d';
import { formatLength } from '../../core/units';
import { regionsOf } from './poly';
import { LOW_SLOPE_PITCH, planeSettings, roofRaise, roofSettings } from './types';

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
    const len = (kinds: string[]): number => lines.filter((l) => kinds.includes(l.kind)).reduce((s, l) => s + lineLength(l), 0) / 12;
    // Steep-slope roofing (shingles, metal, tile) goes over underlayment;
    // flat and near-flat planes get low-slope roofing instead.
    const steep = planes.filter((p) => p.pitch >= LOW_SLOPE_PITCH).reduce((s, p) => s + planeArea(p), 0);
    const low = planes.filter((p) => p.pitch < LOW_SLOPE_PITCH).reduce((s, p) => s + planeArea(p), 0);
    if (steep > 0) {
      const squares = (steep * 1.1) / SQ;
      out.push({ category: 'Roofing', item: 'Roofing, by the square (incl. 10% waste)', code: 'roofing-sq', qty: round(squares, 1 / 3), unit: 'sq', unitCost: 135, notes: `${Math.round(steep / 144)} sf of roof surface` });
      out.push({ category: 'Roofing', item: 'Synthetic underlayment (incl. 10% waste)', code: 'roof-underlayment-sq', qty: round(squares, 1 / 3), unit: 'sq', unitCost: 28 });
    }
    if (low > 0) {
      const squares = (low * 1.1) / SQ;
      const gravel = planes.some((p) => p.pitch < LOW_SLOPE_PITCH && (p.material ?? rs.lowSlopeMaterial) === 'roof-gravel');
      const item = gravel ? 'Built-up roofing with gravel, by the square (incl. 10% waste)' : 'Low-slope roofing membrane, by the square (incl. 10% waste)';
      out.push({ category: 'Roofing', item, code: 'roofing-low-slope-sq', qty: round(squares, 1 / 3), unit: 'sq', unitCost: gravel ? 260 : 190, notes: `${Math.round(low / 144)} sf of roof under 2/12` });
    }
    // Build Roof > Options > Supply decides which of these are listed [M p.832].
    const sup = rs.supply;
    const dripEave = sup.dripEdgeEave ? len(['eave']) : 0;
    const dripGable = sup.dripEdgeGable ? len(['rake']) : 0;
    if (dripEave + dripGable > 0) {
      out.push({ category: 'Roofing', item: 'Metal drip edge', code: 'roof-drip-edge-lf', qty: round((dripEave + dripGable) * 1.05), unit: 'lf', unitCost: 1.35, notes: `eaves ${Math.round(dripEave)} lf, gables ${Math.round(dripGable)} lf` });
    }
    const cap = len(['ridge', 'hip']);
    if (cap > 0 && rs.ridgeCaps) out.push({ category: 'Roofing', item: 'Ridge and hip cap', code: 'roof-ridge-cap-lf', qty: round(cap), unit: 'lf', unitCost: 3.25, notes: `ridges ${Math.round(len(['ridge']))} lf, hips ${Math.round(len(['hip']))} lf` });
    const ridge = len(['ridge']);
    if (sup.ridgeVent && ridge > 0) out.push({ category: 'Roofing', item: 'Ridge vent', code: 'roof-ridge-vent-lf', qty: round(ridge), unit: 'lf', unitCost: 4.75 });
    const valley = len(['valley']);
    if (sup.valleyFlashing && valley > 0) out.push({ category: 'Roofing', item: 'Valley flashing', code: 'roof-valley-lf', qty: round(valley), unit: 'lf', unitCost: 4.5 });
    const wall = len(['wall']);
    if (sup.edgeFlashing && wall > 0) out.push({ category: 'Roofing', item: 'Step/wall flashing', code: 'roof-wall-flashing-lf', qty: round(wall), unit: 'lf', unitCost: 3 });
    {
      const plateTop = (levelId: string): number => {
        const level = app.store.level(levelId);
        return (level ? level.elevation + level.height : 0) + roofRaise(rs);
      };
      const runs = gutterRuns(lines, plateTop, (p) => planeSettings(rs, p).gutters);
      const gl = runs.reduce((s, r) => {
        let L = 0;
        const n = r.pts.length;
        for (let i = 0; i < (r.closed ? n : n - 1); i++) L += Math.hypot(r.pts[(i + 1) % n].x - r.pts[i].x, r.pts[(i + 1) % n].y - r.pts[i].y);
        return s + L / 12;
      }, 0);
      const spouts = runs.reduce((s, r) => s + downspoutSpots(r).length, 0);
      if (gl > 0) {
        if (rs.gutterStyle === 'half-round') out.push({ category: 'Exterior Trim', item: 'Half-round gutter, 6"', code: 'gutter-hr6-lf', qty: round(gl), unit: 'lf', unitCost: 11 });
        else out.push({ category: 'Exterior Trim', item: 'K-style gutter, 5"', code: 'gutter-k5-lf', qty: round(gl), unit: 'lf', unitCost: 7.5 });
        out.push({ category: 'Exterior Trim', item: 'Downspout with elbows', code: 'downspout-ea', qty: spouts, unit: 'ea', unitCost: 55 });
      }
    }
    const fascia = len(['eave', 'rake', 'top']);
    if (fascia > 0) out.push({ category: 'Exterior Trim', item: `Fascia board, ${formatLength(rs.fasciaHeight)}`, code: 'fascia-lf', qty: round(fascia * 1.05), unit: 'lf', unitCost: 4.25 });
    const shadow = lines.filter((l) => (l.kind === 'eave' || l.kind === 'rake') && planeSettings(rs, l.planes[0]).shadowBoards).reduce((sum, l) => sum + lineLength(l), 0) / 12;
    if (shadow > 0) out.push({ category: 'Exterior Trim', item: `Shadow board, ${formatLength(rs.shadowBoardHeight)}`, code: 'shadow-board-lf', qty: round(shadow * 1.05), unit: 'lf', unitCost: 3.1 });
    const frieze = lines.filter((l) => l.kind === 'eave' && planeSettings(rs, l.planes[0]).frieze && !l.planes[0].dormerId).reduce((sum, l) => sum + lineLength(l), 0) / 12;
    if (frieze > 0) out.push({ category: 'Exterior Trim', item: `Frieze board, ${formatLength(rs.friezeHeight)}`, code: 'frieze-lf', qty: round(frieze), unit: 'lf', unitCost: 3.6 });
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
    const sky = (d.skylights ?? []).filter((x) => !x.hole).length;
    if (sky) out.push({ category: 'Roofing', item: 'Skylight with flashing kit', code: 'skylight-ea', qty: sky, unit: 'ea', unitCost: 680 });
    const shafts = (d.skylights ?? []).filter((x) => x.shaft && !x.hole).length;
    if (shafts) out.push({ category: 'Roofing', item: 'Skylight light shaft (framing and drywall)', code: 'skylight-shaft-ea', qty: shafts, unit: 'ea', unitCost: 450 });
    const dormers = (d.dormers ?? []).length;
    if (dormers) out.push({ category: 'Roofing', item: 'Dormer (framing, sheathing, flashing)', code: 'dormer-ea', qty: dormers, unit: 'ea', unitCost: 2400 });
    return out;
  },
});
