// 3D decks: individual decking boards, joists, rims and ledgers, beams,
// posts on footings, fascia and skirt, railings (balusters, metal, cable,
// glass or horizontal boards), steps with stringers and a landing, and
// patios. Everything of one material is merged into one mesh.

import { add, dist, norm, perp, pointInPolygon, scale, sub } from '../../core/geometry';
import type { Build3DContext, MeshMeta } from '../../core/registry';
import { MeshBatch } from '../foundations/mesh';
import { deckContext } from './context';
import { BEAM_PLIES, BEAM_PLY, FOOTING_DIAMETER, POST_SIZE, RAIL_INSET, RAIL_POST, spaced, type DeckLayout, type Seg } from './layout';
import { BOARD_THICKNESS, RUN, type Deck, type ResolvedDeck } from './model';

/** A segment moved sideways by `d` (positive = to its left, i.e. inward for a counter-clockwise outline). */
function shift(s: Seg, d: number): Seg {
  const n = scale(perp(norm(sub(s.b, s.a))), d);
  return { a: add(s.a, n), b: add(s.b, n) };
}

export function buildDeck(ctx: Build3DContext, deck: Deck): void {
  const level = ctx.store.level(deck.levelId);
  if (!level || deck.pts.length < 3) return;
  const { r, layout: lay } = deckContext(ctx.store, deck);
  const id = deck.id;
  const meta: MeshMeta = { layer: 'decks', ref: { type: 'deck', id }, levelId: deck.levelId };
  const add3 = (batch: MeshBatch, slot: string | null, material: string, extra: Partial<MeshMeta> = {}): void => {
    const key = slot ? `${id}:${slot}` : null;
    const mesh = batch.mesh(ctx.mat(key, material));
    if (mesh) ctx.add(mesh, { ...meta, ...(key ? { surface: key } : {}), ...extra });
  };
  const top = lay.top;
  const outline = lay.outline;

  if (r.kind === 'patio') {
    const slab = new MeshBatch();
    slab.prism(outline, top - r.thickness, top);
    add3(slab, 'surface', r.material);
    ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, outline), heightAt: () => top });
    return;
  }

  // Decking (and the step treads, in the same boards).
  const boards = new MeshBatch();
  for (const q of lay.boards) boards.prism(q, top - BOARD_THICKNESS, top);
  if (lay.steps) for (const t of lay.steps.treads) boards.prism(t.poly, t.top - BOARD_THICKNESS, t.top);
  add3(boards, 'decking', r.material);

  // Framing.
  const framing = new MeshBatch();
  for (const j of lay.joists) framing.bar(j.a, j.b, 1.5, lay.joistBottom, lay.joistTop);
  for (const s of [...lay.rims, ...lay.ledgers]) {
    const inner = shift(s, 0.75);
    framing.bar(inner.a, inner.b, 1.5, lay.joistBottom, lay.joistTop);
  }
  for (const b of lay.beams) framing.bar(b.a, b.b, BEAM_PLY * BEAM_PLIES, lay.beamBottom, lay.beamTop);
  for (const p of lay.posts) framing.post(p, POST_SIZE, lay.postBottom, lay.beamBottom, lay.u);
  if (lay.steps) buildStringers(framing, lay);
  add3(framing, 'framing', 'lumber-treated');

  // Fascia over the rims, skirt below.
  const fascia = new MeshBatch();
  for (const s of lay.rims) {
    const f = shift(s, -0.375);
    fascia.bar(f.a, f.b, 0.75, lay.joistBottom - 0.5, lay.joistTop);
  }
  add3(fascia, 'fascia', r.material);
  if (r.skirt && top - lay.grade > 4) {
    const skirt = new MeshBatch();
    for (const s of lay.skirtRuns) {
      const k = shift(s, -0.375);
      skirt.bar(k.a, k.b, 0.75, lay.grade - 1, lay.joistBottom - 0.5);
    }
    add3(skirt, 'skirt', r.kind === 'porch' ? 'trim-white' : 'lumber-treated');
  }

  // Footings at grade.
  const footings = new MeshBatch();
  for (const p of lay.footings) footings.cylinder(p, FOOTING_DIAMETER / 2, lay.grade - 12, lay.postBottom, 14);
  if (lay.steps) footings.prism(lay.steps.landing, lay.grade - 4, lay.grade + 0.5);
  add3(footings, null, 'concrete', { layer: 'footings' });

  buildRailings(lay, r, add3);

  // Walking: the deck, each step, the landing; railings and high edges block.
  ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, outline), heightAt: () => top });
  if (lay.steps) {
    const st = lay.steps;
    for (let k = 1; k < st.risers; k++) {
      const y = top - k * st.rise;
      const d0 = (k - 1) * RUN;
      const d1 = k * RUN + 1;
      const rect = [add(st.a, scale(st.out, d0)), add(st.b, scale(st.out, d0)), add(st.b, scale(st.out, d1)), add(st.a, scale(st.out, d1))];
      ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, rect), heightAt: () => y });
    }
    const landing = st.landing;
    ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, landing), heightAt: () => lay.grade + 0.5 });
  }
  for (const s of lay.railRuns) ctx.addBlocker({ a: s.a, b: s.b, thickness: 4, y0: top, y1: top + r.railingHeight });
  if (top - lay.grade > 14) for (const s of lay.openRuns) ctx.addBlocker({ a: s.a, b: s.b, thickness: 2, y0: lay.grade, y1: top });
}

/**
 * Notched stringers from the deck edge down to grade: a sloped body whose
 * top runs through the back of each tread, with a triangular tooth under
 * each tread (so the treads sit on the stringer instead of being cut by it).
 */
function buildStringers(batch: MeshBatch, lay: DeckLayout): void {
  const st = lay.steps!;
  const slope = st.rise / RUN;
  const depth = 7.25;
  const top = lay.top;
  // The line through the back-bottom corner of every tread.
  const base0 = top - st.rise - BOARD_THICKNESS;
  const reach = Math.max(0, (base0 - lay.grade) / slope);
  const reachLow = (base0 - depth - lay.grade) / slope;
  for (const s of st.stringers) {
    if (reach > 0.5) {
      const body =
        reachLow > 0.5
          ? [
              { x: 0, y: base0 },
              { x: reach, y: lay.grade },
              { x: reachLow, y: lay.grade },
              { x: 0, y: base0 - depth },
            ]
          : [
              { x: 0, y: base0 },
              { x: reach, y: lay.grade },
              { x: 0, y: lay.grade },
            ];
      batch.profile(s, st.out, body, 1.5);
    }
    for (let k = 1; k < st.risers; k++) {
      const y = top - k * st.rise - BOARD_THICKNESS;
      const d0 = (k - 1) * RUN;
      const d1 = k * RUN;
      batch.profile(s, st.out, [
        { x: d0, y },
        { x: d1, y },
        { x: d1, y: y - st.rise },
      ], 1.5);
    }
  }
}

type Add3 = (batch: MeshBatch, slot: string | null, material: string, extra?: Partial<MeshMeta>) => void;

function buildRailings(lay: DeckLayout, r: ResolvedDeck, add3: Add3): void {
  if (!lay.railRuns.length) return;
  const top = lay.top;
  const h = r.railingHeight;
  const rail = new MeshBatch();
  const infill = new MeshBatch();
  const glass = new MeshBatch();
  const cable = new MeshBatch();
  const capY = top + h;
  const bottomRail = top + 3.5;
  for (const run of lay.railRuns) {
    const u = norm(sub(run.b, run.a));
    // Top rail (2x6 laid flat) and bottom rail (2x4).
    rail.bar(run.a, run.b, 5.5, capY - 1.5, capY);
    if (r.railingStyle !== 'glass') rail.bar(run.a, run.b, 3.5, bottomRail, bottomRail + 1.5);
    const posts = spaced(run.a, run.b, 72);
    for (let i = 0; i + 1 < posts.length; i++) {
      const a = add(posts[i], scale(u, RAIL_POST / 2));
      const b = add(posts[i + 1], scale(u, -RAIL_POST / 2));
      const L = dist(a, b);
      if (L < 1) continue;
      switch (r.railingStyle) {
        case 'balusters':
        case 'metal': {
          const size = r.railingStyle === 'metal' ? 0.75 : 1.5;
          const pitch = r.railingStyle === 'metal' ? 4.5 : 5.5;
          const count = Math.max(1, Math.round(L / pitch) - 1);
          for (let k = 1; k <= count; k++) infill.post(add(a, scale(u, (L * k) / (count + 1))), size, bottomRail + 1.5, capY - 1.5, u);
          break;
        }
        case 'cable':
          for (let y = bottomRail + 4; y < capY - 3; y += 3) cable.bar(a, b, 0.25, y, y + 0.25);
          break;
        case 'glass':
          glass.bar(add(a, scale(u, 0.5)), add(b, scale(u, -0.5)), 0.5, top + 4, capY - 2.5);
          break;
        case 'horizontal':
          for (let y = bottomRail + 3; y + 3.5 < capY - 2; y += 5) infill.bar(a, b, 0.75, y, y + 3.5);
          break;
      }
    }
  }
  for (const p of lay.railPosts) rail.post(p, RAIL_POST, top - 0.5, capY + 1, lay.u);
  // Stair railings: a sloped rail on each side when the flight is four risers or more,
  // from the deck railing's post at the opening down to a post past the last tread.
  const st = lay.steps;
  if (st && st.risers >= 4) {
    const inward = scale(st.out, -RAIL_INSET);
    for (const edge of [st.a, st.b]) {
      const side = add(edge, inward);
      const reach = st.run + RUN * 0.5 + RAIL_INSET;
      const foot = add(side, scale(st.out, reach));
      const yFoot = lay.grade + h;
      rail.post(foot, RAIL_POST, lay.grade, yFoot + 1, lay.u);
      rail.slopedBar(side, capY, foot, yFoot, 3.5, 1.5);
      if (r.railingStyle !== 'balusters' && r.railingStyle !== 'metal') continue;
      const size = r.railingStyle === 'metal' ? 0.75 : 1.5;
      const pitch = r.railingStyle === 'metal' ? 4.5 : 5.5;
      const count = Math.max(1, Math.round(reach / pitch) - 1);
      for (let k = 1; k <= count; k++) {
        const t = k / (count + 1);
        const d = reach * t - RAIL_INSET;
        if (d < 1) continue;
        const p = add(side, scale(st.out, reach * t));
        const step = Math.floor(d / RUN) + 1;
        const base = step >= st.risers ? lay.grade : top - step * st.rise;
        const yRail = capY + (yFoot - capY) * t - 1.5;
        if (yRail - base > 2) infill.post(p, size, base, yRail, st.out);
      }
    }
  }
  const railMat = r.railingMaterial;
  add3(rail, 'railing', railMat);
  add3(infill, 'balusters', r.railingStyle === 'metal' ? 'metal-black' : railMat);
  add3(cable, null, 'metal-stainless');
  add3(glass, null, 'glass-clear', { shadows: false });
}
