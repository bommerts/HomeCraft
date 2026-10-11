// Materials list lines for site work: paving by material (square feet, and
// cubic yards for concrete and gravel), curbs, fences (length, posts, gates)
// and terrain grading / lawn areas.

import { pointInPolygon } from '../../core/geometry';
import { registerEstimator, type EstimateLine } from '../../core/registry';
import { layoutOf } from './fences';
import { resolvedPerimeter } from './field';
import { polylineLength, signedArea } from './geom';
import { FENCE_STYLES, PAVING_MATERIALS, siteLevelId, type FenceStyle } from './model';
import { pavedArea } from './paths';

const SF = 144;
const CY = 46656;
const r2 = (n: number): number => Math.round(n * 100) / 100;

const PAVING_COST: Record<string, number> = {
  concrete: 8,
  'concrete-broom': 8.5,
  'concrete-stamped': 14,
  asphalt: 5,
  'pavers-brick': 20,
  'pavers-gray': 17,
  gravel: 2.5,
  flagstone: 24,
  mulch: 1.5,
};

const FENCE_COST: Record<FenceStyle, number> = {
  picket: 30,
  privacy: 38,
  horizontal: 55,
  'split-rail': 18,
  'chain-link': 20,
  'wrought-iron': 60,
};

registerEstimator({
  id: 'site',
  estimate(app) {
    const d = app.store.data;
    const out: EstimateLine[] = [];
    // Paving
    const byMat = new Map<string, { area: number; volume: number; items: number }>();
    let curbLf = 0;
    for (const p of d.paved ?? []) {
      const a = pavedArea(p);
      const m = byMat.get(p.material) ?? { area: 0, volume: 0, items: 0 };
      m.area += a;
      m.volume += a * p.thickness;
      m.items += 1;
      byMat.set(p.material, m);
      if (p.curb && p.shape === 'line') curbLf += 2 * polylineLength(p.pts);
    }
    for (const [mat, m] of byMat) {
      const label = PAVING_MATERIALS.find((x) => x.id === mat)?.label ?? mat;
      const concrete = mat.startsWith('concrete');
      out.push({
        category: concrete ? 'Concrete' : 'Landscaping',
        item: `${label} paving`,
        code: `paving-${mat}`,
        qty: r2(m.area / SF),
        unit: 'sf',
        unitCost: PAVING_COST[mat] ?? 8,
        notes: `${m.items} area${m.items === 1 ? '' : 's'}`,
      });
      if (concrete) out.push({ category: 'Concrete', item: `Ready-mix concrete (${label.toLowerCase()})`, code: 'concrete-readymix', qty: r2((m.volume / CY) * 1.05), unit: 'cy', unitCost: 165, notes: 'Includes 5% waste' });
      if (mat === 'gravel') out.push({ category: 'Landscaping', item: 'Gravel, delivered', code: 'gravel-delivered', qty: r2((m.volume / CY) * 1.1), unit: 'cy', unitCost: 45, notes: 'Includes 10% compaction' });
    }
    if (curbLf > 0) out.push({ category: 'Concrete', item: 'Concrete curb, 6"', code: 'curb-6', qty: r2(curbLf / 12), unit: 'lf', unitCost: 22 });
    // Fences
    const fences = new Map<FenceStyle, { lf: number; posts: number; gates: number; height: number }>();
    for (const f of d.fences ?? []) {
      const lay = layoutOf(f);
      const e = fences.get(f.style) ?? { lf: 0, posts: 0, gates: 0, height: f.height };
      e.lf += lay.length;
      e.posts += lay.posts.length;
      e.gates += f.gates?.length ?? 0;
      e.height = Math.max(e.height, f.height);
      fences.set(f.style, e);
    }
    for (const [style, e] of fences) {
      const label = FENCE_STYLES[style].label;
      out.push({ category: 'Landscaping', item: `Fence, ${label.toLowerCase()}, ${Math.round(e.height)}" high`, code: `fence-${style}`, qty: r2(e.lf / 12), unit: 'lf', unitCost: FENCE_COST[style] });
      out.push({ category: 'Landscaping', item: `Fence posts (${label.toLowerCase()})`, code: `fence-post-${style}`, qty: e.posts, unit: 'ea', unitCost: style === 'chain-link' ? 28 : 40 });
      if (e.gates) out.push({ category: 'Landscaping', item: `Gate (${label.toLowerCase()})`, code: `fence-gate-${style}`, qty: e.gates, unit: 'ea', unitCost: 350 });
    }
    // Terrain: rough grading and lawn.
    const t = d.terrain;
    if (t) {
      const per = resolvedPerimeter(app.store, t);
      const total = Math.abs(signedArea(per));
      const fps = app.store.footprints(siteLevelId(d));
      const built = fps.reduce((s, fp) => s + Math.abs(signedArea(fp)), 0);
      const paved = (d.paved ?? []).reduce((s, p) => s + (p.pts.some((q) => pointInPolygon(q, per)) ? pavedArea(p) : 0), 0);
      const graded = Math.max(0, total - built);
      const lawn = Math.max(0, graded - paved);
      if (graded > 0) out.push({ category: 'Landscaping', item: 'Rough grading', code: 'grading-rough', qty: r2(graded / SF), unit: 'sf', unitCost: 0.6 });
      if (lawn > 0) {
        out.push({ category: 'Landscaping', item: 'Topsoil, 4"', code: 'topsoil-4in', qty: r2(((lawn * 4) / CY) * 1.1), unit: 'cy', unitCost: 38, notes: 'Includes 10% settlement' });
        out.push({ category: 'Landscaping', item: 'Sod / seeded lawn', code: 'lawn-sod', qty: r2(lawn / SF), unit: 'sf', unitCost: 1.2 });
      }
    }
    return out;
  },
});
