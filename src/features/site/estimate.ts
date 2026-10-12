// Materials list lines for site work (Chief lists terrain objects under
// Landscaping): paving by material at an installed price per square foot
// (the concrete or gravel volume is a note, not a second priced line),
// garden-bed mulch, ponds, curbs, fences (length; posts are included in the
// fence price; gates), terrain walls, and terrain grading / lawn areas.

import { pointInPolygon } from '../../core/geometry';
import { registerEstimator, type EstimateLine } from '../../core/registry';
import { isMetric } from '../../core/units';
import { layoutOf } from './fences';
import { resolvedPerimeter } from './field';
import { polylineLength, signedArea } from './geom';
import { FENCE_STYLES, PAVED_KINDS, PAVING_MATERIALS, siteLevelId, TERRAIN_WALL_KINDS, type FenceStyle, type PavedKind } from './model';
import { pavedArea, pavedMaterial } from './paths';
import { wallFaceArea } from './walls';

/** A materials-list line; `labor` 0 marks an installed price (the Materials List adds no labor of its own). */
type SiteLine = EstimateLine & { labor?: number };

const SF = 144;
const CY = 46656;
const r2 = (n: number): number => Math.round(n * 100) / 100;
const CATEGORY = 'Landscaping';

/** Installed prices per square foot. */
const PAVING_COST: Record<string, number> = {
  concrete: 8,
  'concrete-broom': 8.5,
  'concrete-stamped': 14,
  asphalt: 5,
  'pavers-brick': 20,
  'pavers-gray': 17,
  gravel: 2.5,
  flagstone: 24,
  sand: 2,
  dirt: 1.5,
};

/** Installed prices per linear foot (posts included). */
const FENCE_COST: Record<FenceStyle, number> = {
  picket: 30,
  privacy: 38,
  horizontal: 55,
  'split-rail': 18,
  'chain-link': 20,
  'wrought-iron': 60,
};

const volumeNote = (cubicInches: number): string => (isMetric() ? `≈ ${(cubicInches * 0.0254 ** 3).toFixed(2)} m³` : `≈ ${(cubicInches / CY).toFixed(2)} cu yd`);

registerEstimator({
  id: 'site',
  estimate(app) {
    const d = app.store.data;
    const out: SiteLine[] = [];
    // Paving and terrain features, by what they are made of.
    const byMat = new Map<string, { area: number; volume: number; items: number; kinds: Set<PavedKind> }>();
    let curbLf = 0;
    for (const p of d.paved ?? []) {
      const a = pavedArea(p);
      const mat = pavedMaterial(d, p);
      const key = p.kind === 'pond' || mat === 'water' ? 'pond' : p.kind === 'grass' || mat === 'ground-grass' ? 'grass' : mat;
      const m = byMat.get(key) ?? { area: 0, volume: 0, items: 0, kinds: new Set<PavedKind>() };
      m.area += a;
      m.volume += a * p.thickness;
      m.items += 1;
      m.kinds.add(p.kind);
      byMat.set(key, m);
      if (p.curb && p.shape === 'line') curbLf += 2 * polylineLength(p.pts);
    }
    for (const [mat, m] of byMat) {
      const count = `${m.items} area${m.items === 1 ? '' : 's'}`;
      if (mat === 'pond') {
        out.push({ category: CATEGORY, item: 'Pond, excavated and lined', code: 'pond-lined', qty: r2(m.area / SF), unit: 'sf', unitCost: 14, labor: 0, notes: count });
        continue;
      }
      if (mat === 'grass') {
        // Sod at the price list's material and labor.
        out.push({ category: CATEGORY, item: 'Sod (grass regions)', code: 'sod-region', qty: r2(m.area / SF), unit: 'sf', notes: count });
        continue;
      }
      if (mat === 'mulch') {
        out.push({ category: CATEGORY, item: 'Mulch (garden beds and paths)', code: 'mulch-beds', qty: r2((m.volume / CY) * 1.1), unit: 'cy', notes: `${count}, ${Math.round(m.area / SF)} sf, includes 10% settlement` });
        continue;
      }
      const label = PAVING_MATERIALS.find((x) => x.id === mat)?.label ?? mat;
      const what = [...m.kinds].map((k) => PAVED_KINDS[k].label.toLowerCase()).join(', ');
      const volume = mat.startsWith('concrete') || mat === 'gravel' || mat === 'asphalt' ? ` · ${volumeNote(m.volume * (mat === 'gravel' ? 1.1 : 1.05))}` : '';
      out.push({
        category: CATEGORY,
        item: `${label} paving (installed)`,
        code: `paving-${mat}`,
        qty: r2(m.area / SF),
        unit: 'sf',
        unitCost: PAVING_COST[mat] ?? 8,
        labor: 0,
        notes: `${count}: ${what}${volume}`,
      });
    }
    if (curbLf > 0) out.push({ category: CATEGORY, item: 'Concrete curb, 6" (installed)', code: 'curb-6', qty: r2(curbLf / 12), unit: 'lf', unitCost: 22, labor: 0 });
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
      out.push({ category: CATEGORY, item: `Fence, ${label.toLowerCase()}, ${Math.round(e.height)}" high (installed)`, code: `fence-${style}`, qty: r2(e.lf / 12), unit: 'lf', unitCost: FENCE_COST[style], labor: 0, notes: `${e.posts} posts included` });
      if (e.gates) out.push({ category: CATEGORY, item: `Gate (${label.toLowerCase()}, installed)`, code: `fence-gate-${style}`, qty: e.gates, unit: 'ea', unitCost: 350, labor: 0 });
    }
    // Terrain walls and curbs
    const walls = new Map<string, { sf: number; lf: number; label: string }>();
    for (const w of d.terrainWalls ?? []) {
      const e = walls.get(w.kind) ?? { sf: 0, lf: 0, label: TERRAIN_WALL_KINDS[w.kind].label };
      e.lf += polylineLength(w.pts);
      e.sf += wallFaceArea(app.store, w);
      walls.set(w.kind, e);
    }
    for (const [kind, e] of walls) {
      if (kind === 'curb') out.push({ category: CATEGORY, item: 'Landscape curb, concrete (installed)', code: 'curb-landscape', qty: r2(e.lf / 12), unit: 'lf', unitCost: 18, labor: 0 });
      else if (kind === 'retaining') out.push({ category: CATEGORY, item: 'Retaining wall', code: 'retaining-wall', qty: r2(e.sf / SF), unit: 'sf', notes: `${r2(e.lf / 12)} lf` });
      else out.push({ category: CATEGORY, item: `${e.label}, concrete (installed)`, code: 'terrain-wall', qty: r2(e.sf / SF), unit: 'sf', unitCost: 32, labor: 0, notes: `${r2(e.lf / 12)} lf` });
    }
    // Terrain: rough grading and lawn.
    const t = d.terrain;
    if (t) {
      const per = resolvedPerimeter(app.store, t);
      const total = Math.abs(signedArea(per));
      const fps = app.store.footprints(siteLevelId(d));
      const built = fps.reduce((s, fp) => s + Math.abs(signedArea(fp)), 0);
      const covered = (d.paved ?? []).reduce((s, p) => s + (p.pts.some((q) => pointInPolygon(q, per)) ? pavedArea(p) : 0), 0);
      const graded = Math.max(0, total - built);
      const lawn = Math.max(0, graded - covered);
      if (graded > 0) out.push({ category: CATEGORY, item: 'Rough grading', code: 'grading-rough', qty: r2(graded / SF), unit: 'sf', unitCost: 0.6, labor: 0 });
      if (lawn > 0) {
        out.push({ category: CATEGORY, item: 'Topsoil, 4"', code: 'topsoil-4in', qty: r2(((lawn * 4) / CY) * 1.1), unit: 'cy', notes: 'Includes 10% settlement' });
        out.push({ category: CATEGORY, item: 'Sod / seeded lawn', code: 'lawn-sod', qty: r2(lawn / SF), unit: 'sf' });
      }
    }
    return out;
  },
});
