// Materials-list lines for structure: beams by size (linear feet), drywall
// wrapping, columns by style and soffits (linear feet).

import type { App } from '../../core/app';
import { catalog, registerEstimator, type EstimateLine } from '../../core/registry';
import { formatLength } from '../../core/units';
import { beamLabel, beamLength, nominalFor, PLY, type Beam } from './beam-data';
import { fitKindOf } from './fit';

/** Lumber cost per linear foot of one ply (2x6..2x12). */
const PLY_COST: Record<string, number> = { '2x4': 0.7, '2x6': 1.05, '2x8': 1.35, '2x10': 1.75, '2x12': 2.4 };
const COLUMN_COST: Record<string, number> = { 'col-square-post': 48, 'col-round': 185, 'col-craftsman': 340, 'col-tuscan': 420 };

/** Feet of beam, each beam rounded up to whole feet (as lumber is bought). */
const feet = (b: Beam): number => Math.ceil(beamLength(b) / 12 - 1e-6);

export function beamLines(beams: Beam[]): EstimateLine[] {
  const groups = new Map<string, { item: string; code: string; qty: number; unitCost: number }>();
  let wrap = 0;
  for (const b of beams) {
    const nominal = nominalFor(b.depth);
    const builtUp = !!nominal && Math.abs(b.width - b.plies * PLY) < 0.06;
    const name = beamLabel({ ...b, label: undefined }).replace(/ BEAM$/, '');
    const code = builtUp ? `beam-${b.plies}-${nominal}` : `beam-${b.width}x${b.depth}`;
    const unitCost = builtUp && nominal ? b.plies * (PLY_COST[nominal] ?? 1.75) : Math.round(((b.width * b.depth) / 12) * 0.9 * 100) / 100;
    const g = groups.get(code) ?? { item: builtUp ? `Built-up beam ${name}` : `Beam ${name} (solid / LVL)`, code, qty: 0, unitCost };
    g.qty += feet(b);
    groups.set(code, g);
    if (b.material === 'drywall') wrap += (beamLength(b) * (b.width + 2 * b.depth)) / 144;
  }
  const out: EstimateLine[] = [...groups.values()].map((g) => ({ category: 'Framing', item: g.item, code: g.code, qty: g.qty, unit: 'lf', unitCost: g.unitCost }));
  if (wrap > 0) out.push({ category: 'Drywall', item: 'Drywall wrap on beams', code: 'drywall-beam-wrap', qty: Math.ceil(wrap), unit: 'sf', unitCost: 2.6 });
  return out;
}

registerEstimator({
  id: 'structure',
  estimate(app: App) {
    const lines = beamLines(app.store.data.beams ?? []);
    const columns = new Map<string, { item: string; qty: number }>();
    let soffit = 0;
    for (const o of app.store.data.objects) {
      const kind = fitKindOf(o);
      if (kind === 'column') {
        const name = catalog.get(o.catalogId)?.name ?? 'Column';
        const key = `${o.catalogId}|${Math.round(o.height)}`;
        const c = columns.get(key) ?? { item: `${name}, ${formatLength(o.height)} tall`, qty: 0 };
        c.qty += 1;
        columns.set(key, c);
      } else if (kind === 'soffit') soffit += Math.max(o.width, o.depth);
    }
    for (const [key, c] of columns) {
      const id = key.split('|')[0];
      lines.push({ category: 'Structure', item: c.item, code: `column-${id}`, qty: c.qty, unit: 'ea', unitCost: COLUMN_COST[id] ?? 150 });
    }
    if (soffit > 0) lines.push({ category: 'Drywall', item: 'Framed drywall soffit', code: 'soffit-drywall', qty: Math.ceil(soffit / 12), unit: 'lf', unitCost: 24 });
    return lines;
  },
});
