// Materials list for decks, porches and patios (category "Framing", patio
// and porch concrete under "Foundation"): decking, joists by stock length,
// rims and ledgers, beams, posts, footings, railing, gates, stairs; patio
// concrete / pavers. Polygon decks and Deck / Porch rooms (with their Deck
// Railing walls) are counted the same way.

import { dist, polygonArea, teePoints, type Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import type { EstimateLine } from '../../core/registry';
import { materialName } from './materials';
import { deckContextOf } from './context';
import { FOOTING_DIAMETER, type DeckLayout, type StepsLayout } from './layout';
import { RAILING_LABEL, decksOf, type RailingStyle, type ResolvedDeck } from './model';
import { isDeckRailing, resolveRail, type Platform } from './rooms';

const CU_IN_PER_CY = 46656;
const lf = (inches: number): number => Math.ceil(inches / 12);
/** Stock lumber length in feet for a piece (even lengths, 8' to 20'). */
export const stockFeet = (inches: number): number => Math.min(20, Math.max(8, Math.ceil(inches / 24) * 2));

type Add = (category: string, item: string, code: string, qty: number, unit: EstimateLine['unit'], unitCost: number, notes?: string) => void;

const railCost = (style: RailingStyle): number => (style === 'glass' ? 120 : style === 'cable' ? 85 : style === 'metal' ? 60 : 42);

/** Planking, joists, rims, ledgers, beams, posts, footings, stringers and skirt of a framed platform. */
function framedLines(add: Add, r: ResolvedDeck, layout: DeckLayout, steps: StepsLayout[]): void {
  const cat = 'Framing';
  const treads = steps.reduce((s, st) => s + st.treads.reduce((a, t) => a + dist(t.poly[0], t.poly[1]), 0), 0);
  add(cat, `Decking, ${materialName(r.material)} 5/4 x ${Math.round(r.boardWidth + 0.5)}`, `decking-${r.material}`, lf(layout.boardLength * 1.1 + treads), 'lf', 3.6, 'Includes 10% waste');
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
  if (beam) add(cat, `Beam, ${r.beamPlies}-ply ${r.beamSize} treated`, `beam-pt-${r.beamPlies}-${r.beamSize}`, lf(beam), 'lf', 3.25 * r.beamPlies * (r.beamDepth / 9.25));
  if (layout.posts.length) {
    const h = layout.beamBottom - layout.postBottom;
    const ft = stockFeet(h + 12);
    const ps = r.postSize;
    add(cat, `Post, ${ps} treated, ${ft}'`, `post-pt-${ps}-${ft}`, layout.posts.length, 'ea', ft * (ps === '4x4' ? 2.2 : 4.5));
    add('Hardware', `Post base, ${ps}`, `post-base-${ps}`, layout.posts.length, 'ea', ps === '4x4' ? 14 : 22);
  }
  if (layout.footings.length) {
    const vol = Math.PI * (FOOTING_DIAMETER / 2) ** 2 * 42;
    add('Foundation', `Deck footing, ${FOOTING_DIAMETER}" dia x 42"`, 'footing-deck', layout.footings.length, 'ea', 12, `${Math.ceil(((vol * layout.footings.length) / CU_IN_PER_CY) * 10) / 10} cy of concrete`);
  }
  for (const st of steps) {
    add(cat, 'Stair stringer, 2x12 treated', 'stringer-pt-2x12', st.stringers.length, 'ea', 28);
    add('Foundation', 'Concrete landing pad', 'landing-pad', 1, 'ea', 140);
  }
  if (r.skirt) {
    const skirt = layout.skirtRuns.reduce((s, q) => s + dist(q.a, q.b), 0);
    add(cat, 'Skirt boards', 'deck-skirt', lf(skirt), 'lf', 6);
  }
}

/**
 * Lines for polygon decks and patios (`d.decks`) and for the given Deck /
 * Porch room platforms, with the plan's Deck Railing walls.
 */
export function deckEstimate(d: PlanData, platforms: Platform[] = []): EstimateLine[] {
  const lines = new Map<string, EstimateLine>();
  const add: Add = (category, item, code, qty, unit, unitCost, notes) => {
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
    framedLines(add, r, layout, layout.steps ? [layout.steps] : []);
    const rail = layout.railRuns.reduce((s, q) => s + dist(q.a, q.b), 0);
    if (rail) add('Framing', `Railing, ${RAILING_LABEL[r.railingStyle].toLowerCase()}, ${r.railingHeight}" high`, `railing-${r.railingStyle}`, lf(rail), 'lf', railCost(r.railingStyle));
  }
  for (const p of platforms) {
    const steps = [...p.steps.values()];
    if (p.slab) {
      const area = Math.abs(polygonArea(p.layout.outline));
      const depth = Math.max(4, p.top - p.grade + 6);
      add('Foundation', 'Concrete, porch slab and fill', 'concrete-porch', Math.ceil(((area * depth) / CU_IN_PER_CY) * 10) / 10, 'cy', 150);
      for (const st of steps) add('Foundation', 'Concrete steps', 'concrete-steps', st.risers - 1, 'ea', 95, 'Per tread');
    } else framedLines(add, p.r, p.layout, steps);
  }
  // Deck Railing walls, bay by bay between the railings and walls meeting them
  // (Chief keeps a railing whole where another meets its middle): railing by
  // length, gates, porch posts and beams.
  const porches = platforms.filter((p) => p.kind === 'porch');
  const tees = new Map<string, Map<string, Vec2[]>>();
  for (const w of d.walls) {
    if (!isDeckRailing(w)) continue;
    let levelTees = tees.get(w.levelId);
    if (!levelTees) tees.set(w.levelId, (levelTees = teePoints(d.walls.filter((x) => x.levelId === w.levelId))));
    const L = dist(w.a, w.b);
    const cuts = [0, ...(levelTees.get(w.id) ?? []).map((p) => dist(w.a, p)), L];
    for (let i = 0; i + 1 < cuts.length; i++) {
      const [s0, s1] = [cuts[i], cuts[i + 1]];
      const porch = porches.some((p) => (p.room.edges ? p.room.edges.some((e) => e.wallId === w.id && e.s0 < s1 - 0.01 && e.s1 > s0 + 0.01) : p.room.wallIds.includes(w.id)));
      const rr = resolveRail(w, porch);
      const len = s1 - s0;
      if (rr.edge === 'railing') add('Framing', `Deck railing, ${RAILING_LABEL[rr.style].toLowerCase()}, ${w.height}" high`, `railing-${rr.style}`, lf(len), 'lf', railCost(rr.style));
      if (rr.edge === 'gate') add('Framing', 'Deck gate with hardware', 'deck-gate', 1, 'ea', 180);
      if (rr.postToBeam) {
        add('Framing', 'Porch beam, 3-ply 2x10, wrapped', 'porch-beam', lf(len), 'lf', 14);
        add('Framing', 'Porch post, 6x6 wrapped', 'porch-post', Math.max(1, Math.ceil(len / rr.postSpacing)), 'ea', 85, 'Approximate: one per bay');
      }
    }
  }
  return [...lines.values()];
}
