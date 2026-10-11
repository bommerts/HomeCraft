// Materials list lines for stairs, ramps, landings and railings:
// stringers, landing and ramp framing (Framing); treads, risers, skirt
// boards, newels, balusters, handrail and railing runs (Interior Trim).

import { dist } from '../../core/geometry';
import type { App } from '../../core/app';
import { registerEstimator, type EstimateLine } from '../../core/registry';
import { stairwellOf } from './build3d';
import { stairInfo, stairsOf } from './heights';
import { treadsOf, type SidePath } from './layout';
import { RAIL_STYLE_LABELS, stairDefaults, type RailStyle } from './model';

const RAILING_COST: Record<RailStyle, number> = { balusters: 55, solid: 40, glass: 180, cable: 95 };

export interface StairTakeoff {
  treads: number;
  risers: number;
  stringers: number;
  stringerLf: number;
  skirtLf: number;
  landingSf: number;
  rampSf: number;
  newels: number;
  balusters: number;
  handrailLf: number;
  /** Level railings (railing walls and stairwell guards) by style, in linear feet. */
  railingLf: Partial<Record<RailStyle, number>>;
}

function sideRail(side: SidePath, style: RailStyle, out: StairTakeoff): void {
  for (const seg of side.segs) {
    const run = dist(seg.a, seg.b);
    const len3 = Math.hypot(run, seg.hb - seg.ha);
    out.handrailLf += len3 / 12;
    if (style !== 'balusters') continue;
    const spacing = seg.kind === 'flight' ? (seg.t ?? 10) / 2 : 4.25;
    out.balusters += Math.max(0, Math.round(run / spacing) - 1);
  }
  out.newels += side.posts.length;
}

/** Quantities for the whole plan. */
export function stairTakeoff(app: App): StairTakeoff {
  const d = app.store.data;
  const def = stairDefaults(d);
  const out: StairTakeoff = { treads: 0, risers: 0, stringers: 0, stringerLf: 0, skirtLf: 0, landingSf: 0, rampSf: 0, newels: 0, balusters: 0, handrailLf: 0, railingLf: {} };
  for (const s of stairsOf(d)) {
    const info = stairInfo(d, s);
    const { L } = info;
    if (s.type === 'landing') {
      out.landingSf += (s.width * (s.length ?? s.width)) / 144;
      continue;
    }
    if (s.type === 'ramp') out.rampSf += (s.width * L.t) / 144;
    else {
      out.treads += treadsOf(L);
      if (!s.openRisers) out.risers += L.n;
      for (const p of L.pieces) {
        if (p.kind === 'poly') {
          if (p.landing) {
            let a = 0;
            for (let i = 0; i < p.poly.length; i++) {
              const q = p.poly[i];
              const r = p.poly[(i + 1) % p.poly.length];
              a += q.x * r.y - r.x * q.y;
            }
            out.landingSf += Math.abs(a / 2) / 144;
          }
          continue;
        }
        if (p.ramp || p.m <= 0) continue;
        const slope = Math.hypot(p.len, p.m * L.rH) + 12;
        const count = s.stringers === 'center' ? 1 : p.width > 30 ? 3 : 2;
        out.stringers += count;
        out.stringerLf += (count * slope) / 12;
        if ((s.stringers ?? 'closed') === 'closed') out.skirtLf += (2 * slope) / 12;
      }
    }
    const style = s.railStyle ?? def.railStyle;
    if (s.type === 'spiral') {
      if (s.railLeft !== false || s.railRight !== false) for (const side of [L.left, L.right]) if (side.segs.length) sideRail(side, style, out);
    } else {
      if (s.railLeft !== false) sideRail(L.left, style, out);
      if (s.railRight !== false) sideRail(L.right, style, out);
    }
  }
  const addRailing = (style: RailStyle, inches: number): void => {
    out.railingLf[style] = (out.railingLf[style] ?? 0) + inches / 12;
  };
  for (const w of d.walls) if (w.kind === 'railing') addRailing(w.railStyle ?? 'balusters', dist(w.a, w.b));
  for (const level of d.levels) {
    for (const g of stairwellOf(app, level).guards) {
      const s = stairsOf(d).find((x) => x.id === g.stairId);
      addRailing(s?.railStyle ?? 'balusters', dist(g.a, g.b));
    }
  }
  return out;
}

const r1 = (n: number): number => Math.round(n * 10) / 10;

registerEstimator({
  id: 'stairs',
  estimate(app): EstimateLine[] {
    const t = stairTakeoff(app);
    const lines: EstimateLine[] = [];
    const add = (line: EstimateLine): void => {
      if (line.qty > 0) lines.push({ ...line, qty: line.unit === 'ea' ? Math.round(line.qty) : r1(line.qty) });
    };
    add({ category: 'Framing', item: 'Stair stringer, 2x12', code: 'stair-stringer-2x12', qty: t.stringers, unit: 'ea', unitCost: 38, notes: `${r1(t.stringerLf)} lf total` });
    add({ category: 'Framing', item: 'Stair landing framing', code: 'stair-landing-framing', qty: t.landingSf, unit: 'sf', unitCost: 9 });
    add({ category: 'Framing', item: 'Ramp', code: 'ramp', qty: t.rampSf, unit: 'sf', unitCost: 16 });
    add({ category: 'Interior Trim', item: 'Stair tread, oak', code: 'stair-tread-oak', qty: t.treads, unit: 'ea', unitCost: 48 });
    add({ category: 'Interior Trim', item: 'Stair riser, primed', code: 'stair-riser', qty: t.risers, unit: 'ea', unitCost: 14 });
    add({ category: 'Interior Trim', item: 'Stair skirt board', code: 'stair-skirt', qty: t.skirtLf, unit: 'lf', unitCost: 6 });
    add({ category: 'Interior Trim', item: 'Newel post', code: 'stair-newel', qty: t.newels, unit: 'ea', unitCost: 135 });
    add({ category: 'Interior Trim', item: 'Baluster', code: 'stair-baluster', qty: t.balusters, unit: 'ea', unitCost: 9 });
    add({ category: 'Interior Trim', item: 'Handrail', code: 'stair-handrail', qty: t.handrailLf, unit: 'lf', unitCost: 14 });
    for (const [style, lf] of Object.entries(t.railingLf) as [RailStyle, number][]) {
      add({ category: 'Interior Trim', item: `Railing, ${RAIL_STYLE_LABELS[style].toLowerCase()}`, code: `railing-${style}`, qty: lf, unit: 'lf', unitCost: RAILING_COST[style] });
    }
    return lines;
  },
});
