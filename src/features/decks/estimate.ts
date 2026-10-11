// Materials list for decks, porches and patios (category "Framing", patio
// paving under "Foundation"): decking, joists by stock length, rims and
// ledgers, beams, posts, footings, railing, stairs; patio concrete / pavers.

import { dist, polygonArea } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import type { EstimateLine } from '../../core/registry';
import { materialName } from './materials';
import { deckContextOf } from './context';
import { BEAM_PLIES, FOOTING_DIAMETER } from './layout';
import { RAILING_LABEL, decksOf } from './model';

const CU_IN_PER_CY = 46656;
const lf = (inches: number): number => Math.ceil(inches / 12);
/** Stock lumber length in feet for a piece (even lengths, 8' to 20'). */
export const stockFeet = (inches: number): number => Math.min(20, Math.max(8, Math.ceil(inches / 24) * 2));

export function deckEstimate(d: PlanData): EstimateLine[] {
  const lines = new Map<string, EstimateLine>();
  const add = (category: string, item: string, code: string, qty: number, unit: EstimateLine['unit'], unitCost: number, notes?: string): void => {
    if (!(qty > 0)) return;
    const hit = lines.get(code);
    if (hit) hit.qty = Math.round((hit.qty + qty) * 100) / 100;
    else lines.set(code, { category, item, code, qty: Math.round(qty * 100) / 100, unit, unitCost, notes });
  };
  for (const deck of decksOf(d)) {
    const { r, layout } = deckContextOf(d, deck);
    if (r.kind === 'patio') {
      const area = Math.abs(polygonArea(deck.pts));
      const sf = Math.ceil((area / 144) * 1.05);
      if (r.material.startsWith('concrete')) add('Foundation', `Concrete, patio slab (${r.thickness}")`, 'concrete-patio', Math.ceil(((area * r.thickness) / CU_IN_PER_CY) * 10) / 10, 'cy', 150);
      else add('Foundation', `${materialName(r.material)} paving`, `paving-${r.material}`, sf, 'sf', r.material.includes('flagstone') ? 9.5 : 5.5);
      add('Foundation', 'Gravel base under patio (4")', 'gravel-base', Math.ceil(((area * 4) / CU_IN_PER_CY) * 10) / 10, 'cy', 48);
      continue;
    }
    const cat = 'Framing';
    add(cat, `Decking, ${materialName(r.material)} 5/4 x ${Math.round(r.boardWidth + 0.5)}`, `decking-${r.material}`, lf(layout.boardLength * 1.1 + (layout.steps?.treads.reduce((s, t) => s + dist(t.poly[0], t.poly[1]), 0) ?? 0)), 'lf', 3.6, 'Includes 10% waste');
    for (const j of layout.joists) {
      const ft = stockFeet(dist(j.a, j.b));
      add(cat, `Joist, ${r.joistSize} treated, ${ft}'`, `joist-pt-${r.joistSize}-${ft}`, 1, 'ea', ft * (r.joistDepth / 7.25) * 1.9);
    }
    const rim = layout.rims.reduce((s, q) => s + dist(q.a, q.b), 0);
    add(cat, `Rim joist, ${r.joistSize} treated`, `rim-pt-${r.joistSize}`, lf(rim), 'lf', 2.1);
    const ledger = layout.ledgers.reduce((s, q) => s + dist(q.a, q.b), 0);
    if (ledger) {
      add(cat, `Ledger, ${r.joistSize} treated`, `ledger-pt-${r.joistSize}`, lf(ledger), 'lf', 2.1);
      add('Hardware', 'Ledger lag screws 1/2" x 4"', 'ledger-lag', Math.ceil(ledger / 16) * 2, 'ea', 1.2);
    }
    add('Hardware', `Joist hanger, ${r.joistSize}`, `joist-hanger-${r.joistSize}`, layout.joists.length * 2, 'ea', 1.6);
    const beam = layout.beams.reduce((s, q) => s + dist(q.a, q.b), 0);
    if (beam) add(cat, `Beam, ${BEAM_PLIES}-ply 2x10 treated`, 'beam-pt-2-2x10', lf(beam), 'lf', 6.5);
    if (layout.posts.length) {
      const h = layout.beamBottom - layout.postBottom;
      const ft = stockFeet(h + 12);
      add(cat, `Post, 6x6 treated, ${ft}'`, `post-pt-6x6-${ft}`, layout.posts.length, 'ea', ft * 4.5);
      add('Hardware', 'Post base, 6x6', 'post-base-6x6', layout.posts.length, 'ea', 22);
    }
    if (layout.footings.length) {
      const vol = Math.PI * (FOOTING_DIAMETER / 2) ** 2 * 42;
      add('Foundation', `Deck footing, ${FOOTING_DIAMETER}" dia x 42"`, 'footing-deck', layout.footings.length, 'ea', 12, `${Math.ceil(((vol * layout.footings.length) / CU_IN_PER_CY) * 10) / 10} cy of concrete`);
    }
    const rail = layout.railRuns.reduce((s, q) => s + dist(q.a, q.b), 0);
    if (rail) add(cat, `Railing, ${RAILING_LABEL[r.railingStyle].toLowerCase()}, ${r.railingHeight}" high`, `railing-${r.railingStyle}`, lf(rail), 'lf', r.railingStyle === 'glass' ? 120 : r.railingStyle === 'cable' ? 85 : r.railingStyle === 'metal' ? 60 : 42);
    if (layout.steps) {
      add(cat, 'Stair stringer, 2x12 treated', 'stringer-pt-2x12', layout.steps.stringers.length, 'ea', 28);
      add('Foundation', 'Concrete landing pad', 'landing-pad', 1, 'ea', 140);
    }
    if (r.skirt) {
      const skirt = layout.skirtRuns.reduce((s, q) => s + dist(q.a, q.b), 0);
      add(cat, 'Skirt boards', 'deck-skirt', lf(skirt), 'lf', 6);
    }
  }
  return [...lines.values()];
}
