// 3D decks: individual decking boards, joists, rims and ledgers, beams,
// posts on footings, fascia and skirt, railings (balusters, metal, cable,
// glass or horizontal boards), gates, steps with stringers and a landing,
// concrete porch slabs, and patios. Everything of one material is merged
// into one mesh. Polygon decks (plan.decks) and Deck / Porch rooms share the
// platform builders; Deck Railing walls use the railing builders.

import { add, dist, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import type { Build3DContext, MeshMeta } from '../../core/registry';
import { MeshBatch } from '../foundations/mesh';
import { deckContext } from './context';
import { BEAM_PLY, FOOTING_DIAMETER, RAIL_INSET, RAIL_POST, spaced, type DeckLayout, type Seg, type StepsLayout } from './layout';
import { BOARD_THICKNESS, RUN, type Deck, type RailingStyle, type ResolvedDeck } from './model';
import type { Platform } from './rooms';

/** A segment moved sideways by `d` (positive = to its left, i.e. inward for a counter-clockwise outline). */
function shift(s: Seg, d: number): Seg {
  const n = scale(perp(norm(sub(s.b, s.a))), d);
  return { a: add(s.a, n), b: add(s.b, n) };
}

/** Adds a batch as one mesh: slot null = a fixed material, else the surface `${id}:${slot}`. */
export type Add3 = (batch: MeshBatch, slot: string | null, material: string, extra?: Partial<MeshMeta>) => void;

export function adder(ctx: Build3DContext, id: string, meta: MeshMeta): Add3 {
  return (batch, slot, material, extra = {}) => {
    const key = slot ? `${id}:${slot}` : null;
    const mesh = batch.mesh(ctx.mat(key, material));
    if (mesh) ctx.add(mesh, { ...meta, ...(key ? { surface: key } : {}), ...extra });
  };
}

export function buildDeck(ctx: Build3DContext, deck: Deck): void {
  const level = ctx.store.level(deck.levelId);
  if (!level || deck.pts.length < 3) return;
  const { r, layout: lay } = deckContext(ctx.store, deck);
  const meta: MeshMeta = { layer: 'decks', ref: { type: 'deck', id: deck.id }, levelId: deck.levelId };
  const add3 = adder(ctx, deck.id, meta);
  if (r.kind === 'patio') {
    const outline = lay.outline;
    const slab = new MeshBatch();
    slab.prism(outline, lay.top - r.thickness, lay.top);
    add3(slab, 'surface', r.material);
    ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, outline), heightAt: () => lay.top });
    return;
  }
  const steps = lay.steps ? [lay.steps] : [];
  buildFramedPlatform(ctx, add3, r, lay, steps, 'decking', r.kind === 'porch' ? 'trim-white' : 'lumber-treated');
  buildRailings(lay, r, add3);
  for (const s of lay.railRuns) ctx.addBlocker({ a: s.a, b: s.b, thickness: 4, y0: lay.top, y1: lay.top + r.railingHeight });
}

/** A Deck or Porch room's platform (its railings are the Deck Railing walls). */
export function buildDeckRoom(ctx: Build3DContext, p: Platform, supported: (q: Vec2) => boolean): void {
  const meta: MeshMeta = { layer: 'decks', ref: { type: 'room', id: p.tagId }, levelId: p.levelId };
  const add3 = adder(ctx, p.tagId, meta);
  const steps = [...p.steps.values()];
  if (p.slab) buildSlabPlatform(ctx, add3, p.r, p.layout, steps);
  else {
    // Posts and footings that would stand inside the house below (a deck over a room) are left out.
    const lay = { ...p.layout, posts: p.layout.posts.filter(supported), footings: p.layout.footings.filter(supported) };
    buildFramedPlatform(ctx, add3, p.r, lay, steps, 'floor', p.kind === 'porch' ? 'trim-white' : 'lumber-treated');
  }
}

/** Walk surfaces of a platform, its steps and their landings. */
function walkPlatform(ctx: Build3DContext, lay: DeckLayout, steps: StepsLayout[]): void {
  const outline = lay.outline;
  const top = lay.top;
  ctx.addWalkSurface({ contains: (p) => pointInPolygon(p, outline), heightAt: () => top });
  for (const st of steps) {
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
  // From the ground, the side of a high platform is a wall (low ones are a step up).
  if (top - lay.grade > 14) for (const s of lay.openRuns) ctx.addBlocker({ a: s.a, b: s.b, thickness: 2, y0: lay.grade, y1: top });
}

/** Planking, joists, rims, ledgers, beams, posts, footings, fascia, skirt and wooden steps. */
export function buildFramedPlatform(ctx: Build3DContext, add3: Add3, r: ResolvedDeck, lay: DeckLayout, steps: StepsLayout[], deckingSlot: string, skirtMaterial: string): void {
  const top = lay.top;
  // Decking (and the step treads, in the same boards).
  const boards = new MeshBatch();
  for (const q of [...lay.borders, ...lay.boards]) boards.prism(q, top - BOARD_THICKNESS, top);
  for (const st of steps) for (const t of st.treads) boards.prism(t.poly, t.top - BOARD_THICKNESS, t.top);
  add3(boards, deckingSlot, r.material);

  // Framing.
  const framing = new MeshBatch();
  for (const j of lay.joists) framing.bar(j.a, j.b, 1.5, lay.joistBottom, lay.joistTop);
  for (const s of [...lay.rims, ...lay.ledgers]) {
    const inner = shift(s, 0.75);
    framing.bar(inner.a, inner.b, 1.5, lay.joistBottom, lay.joistTop);
  }
  // Built-up beams: one board per ply, a hairline apart.
  const plies = Math.max(1, Math.round(lay.beamWidth / BEAM_PLY));
  for (const b of lay.beams) {
    for (let k = 0; k < plies; k++) {
      const ply = shift(b, (k - (plies - 1) / 2) * BEAM_PLY);
      framing.bar(ply.a, ply.b, BEAM_PLY - 0.03, lay.beamBottom, lay.beamTop);
    }
  }
  for (const p of lay.posts) framing.post(p, lay.postSize, lay.postBottom, lay.beamBottom, lay.u);
  for (const st of steps) buildStringers(framing, st, top, lay.grade);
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
    add3(skirt, 'skirt', skirtMaterial);
  }

  // Footings at grade, landings at the foot of the steps.
  const footings = new MeshBatch();
  for (const p of lay.footings) footings.cylinder(p, FOOTING_DIAMETER / 2, lay.grade - 12, lay.postBottom, 14);
  for (const st of steps) footings.prism(st.landing, lay.grade - 4, lay.grade + 0.5);
  add3(footings, null, 'concrete', { layer: 'footings' });

  walkPlatform(ctx, lay, steps);
}

/** A concrete porch: a solid slab down to below grade, its finish on top, and concrete steps. */
export function buildSlabPlatform(ctx: Build3DContext, add3: Add3, r: ResolvedDeck, lay: DeckLayout, steps: StepsLayout[]): void {
  const top = lay.top;
  const finish = 0.5;
  const body = new MeshBatch();
  body.prism(lay.outline, Math.min(lay.grade - 6, top - 4), top - finish, { top: false });
  for (const st of steps) {
    // One block per tread, from below grade up to the tread, stepping out from the porch.
    for (let k = 1; k < st.risers; k++) {
      const y = top - k * st.rise;
      const d0 = (k - 1) * RUN;
      const d1 = k * RUN;
      body.prism([add(st.a, scale(st.out, d0)), add(st.b, scale(st.out, d0)), add(st.b, scale(st.out, d1)), add(st.a, scale(st.out, d1))], lay.grade - 4, y);
    }
    body.prism(st.landing, lay.grade - 4, lay.grade + 0.5);
  }
  add3(body, 'slab', 'concrete');
  const top0 = new MeshBatch();
  top0.prism(lay.outline, top - finish, top);
  add3(top0, 'floor', r.material);
  walkPlatform(ctx, lay, steps);
}

/**
 * Notched stringers from the deck edge down to grade: a sloped body whose
 * top runs through the back of each tread, with a triangular tooth under
 * each tread (so the treads sit on the stringer instead of being cut by it).
 */
function buildStringers(batch: MeshBatch, st: StepsLayout, top: number, grade: number): void {
  const slope = st.rise / RUN;
  const depth = 7.25;
  // The line through the back-bottom corner of every tread.
  const base0 = top - st.rise - BOARD_THICKNESS;
  const reach = Math.max(0, (base0 - grade) / slope);
  const reachLow = (base0 - depth - grade) / slope;
  for (const s of st.stringers) {
    if (reach > 0.5) {
      const body =
        reachLow > 0.5
          ? [
              { x: 0, y: base0 },
              { x: reach, y: grade },
              { x: reachLow, y: grade },
              { x: 0, y: base0 - depth },
            ]
          : [
              { x: 0, y: base0 },
              { x: reach, y: grade },
              { x: 0, y: grade },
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

// ---------------------------------------------------------------------------
// Railings

export interface RailBatches {
  rail: MeshBatch;
  infill: MeshBatch;
  glass: MeshBatch;
  cable: MeshBatch;
}

export const newRailBatches = (): RailBatches => ({ rail: new MeshBatch(), infill: new MeshBatch(), glass: new MeshBatch(), cable: new MeshBatch() });

/** Balusters, cables, glass or boards between a and b (the faces of two posts). */
function infillBetween(rb: RailBatches, a: Vec2, b: Vec2, base: number, h: number, style: RailingStyle): void {
  const L = dist(a, b);
  if (L < 1) return;
  const u = scale(sub(b, a), 1 / L);
  const capY = base + h;
  const bottomRail = base + 3.5;
  switch (style) {
    case 'balusters':
    case 'metal': {
      const size = style === 'metal' ? 0.75 : 1.5;
      const pitch = style === 'metal' ? 4.5 : 5.5;
      const count = Math.max(1, Math.round(L / pitch) - 1);
      for (let k = 1; k <= count; k++) rb.infill.post(add(a, scale(u, (L * k) / (count + 1))), size, bottomRail + 1.5, capY - 1.5, u);
      break;
    }
    case 'cable':
      for (let y = bottomRail + 4; y < capY - 3; y += 3) rb.cable.bar(a, b, 0.25, y, y + 0.25);
      break;
    case 'glass':
      rb.glass.bar(add(a, scale(u, 0.5)), add(b, scale(u, -0.5)), 0.5, base + 4, capY - 2.5);
      break;
    case 'horizontal':
      for (let y = bottomRail + 3; y + 3.5 < capY - 2; y += 5) rb.infill.bar(a, b, 0.75, y, y + 3.5);
      break;
  }
}

/**
 * A railing from a to b standing on `base`: a 2x6 cap, a 2x4 bottom rail
 * (none with glass) and the infill between consecutive `posts` (centres,
 * `postSize` wide). Posts themselves are built by the caller.
 */
export function railRun(rb: RailBatches, a: Vec2, b: Vec2, posts: Vec2[], base: number, h: number, style: RailingStyle, postSize = RAIL_POST): void {
  if (dist(a, b) < 1) return;
  const u = norm(sub(b, a));
  const capY = base + h;
  const bottomRail = base + 3.5;
  rb.rail.bar(a, b, 5.5, capY - 1.5, capY);
  if (style !== 'glass') rb.rail.bar(a, b, 3.5, bottomRail, bottomRail + 1.5);
  for (let i = 0; i + 1 < posts.length; i++) infillBetween(rb, add(posts[i], scale(u, postSize / 2)), add(posts[i + 1], scale(u, -postSize / 2)), base, h, style);
}

/** A gate between the faces of two posts: a framed leaf with the railing's infill and a latch. */
export function gateLeaf(rb: RailBatches, a: Vec2, b: Vec2, base: number, h: number, style: RailingStyle, latch: MeshBatch): void {
  const L = dist(a, b);
  if (L < 8) return;
  const u = scale(sub(b, a), 1 / L);
  const s = add(a, scale(u, 0.5));
  const e = add(b, scale(u, -0.5));
  const y0 = base + 3;
  const y1 = base + h - 1;
  rb.rail.post(add(s, scale(u, 1.75)), 3.5, y0, y1, u, 3.5);
  rb.rail.post(add(e, scale(u, -1.75)), 3.5, y0, y1, u, 3.5);
  rb.rail.bar(s, e, 3.5, y1 - 3.5, y1);
  rb.rail.bar(s, e, 3.5, y0, y0 + 3.5);
  // A diagonal brace from the bottom of the hinge side to the top of the latch side.
  const ia = add(s, scale(u, 3.5));
  const ib = add(e, scale(u, -3.5));
  rb.rail.slopedBar(ia, y0 + 3.5 + 2, ib, y1 - 3.5, 3.5, 3);
  infillBetween(rb, add(s, scale(u, 3.5)), add(e, scale(u, -3.5)), y0, y1 - y0, style === 'glass' ? 'balusters' : style);
  latch.post(add(e, scale(u, -2)), 4.25, base + h - 10, base + h - 7, u, 1.5);
}

/** Posts: square, from y0 to y1. */
export function railPostsMesh(rb: RailBatches, posts: { p: Vec2; size: number; y0: number; y1: number }[], axis: Vec2): void {
  for (const p of posts) rb.rail.post(p.p, p.size, p.y0, p.y1, axis);
}

/**
 * Sloped stair railings on both sides of a flight of four risers or more,
 * from the deck railing's post at the opening down to a post past the last tread.
 */
export function stairRails(rb: RailBatches, st: StepsLayout, top: number, grade: number, h: number, style: RailingStyle): void {
  if (st.risers < 4) return;
  const capY = top + h;
  const inward = scale(st.out, -RAIL_INSET);
  const axis = norm(sub(st.b, st.a));
  for (const edge of [st.a, st.b]) {
    const side = add(edge, inward);
    const reach = st.run + RUN * 0.5 + RAIL_INSET;
    const foot = add(side, scale(st.out, reach));
    const yFoot = grade + h;
    rb.rail.post(foot, RAIL_POST, grade, yFoot + 1, axis);
    rb.rail.slopedBar(side, capY, foot, yFoot, 3.5, 1.5);
    if (style !== 'balusters' && style !== 'metal') continue;
    const size = style === 'metal' ? 0.75 : 1.5;
    const pitch = style === 'metal' ? 4.5 : 5.5;
    const count = Math.max(1, Math.round(reach / pitch) - 1);
    for (let k = 1; k <= count; k++) {
      const t = k / (count + 1);
      const d = reach * t - RAIL_INSET;
      if (d < 1) continue;
      const p = add(side, scale(st.out, reach * t));
      const step = Math.floor(d / RUN) + 1;
      const base = step >= st.risers ? grade : top - step * st.rise;
      const yRail = capY + (yFoot - capY) * t - 1.5;
      if (yRail - base > 2) rb.infill.post(p, size, base, yRail, st.out);
    }
  }
}

/** Add the railing batches as meshes (rail and infill paintable; cable and glass fixed). */
export function addRailBatches(rb: RailBatches, add3: Add3, style: RailingStyle, material: string): void {
  add3(rb.rail, 'railing', material);
  add3(rb.infill, 'balusters', style === 'metal' ? 'metal-black' : material);
  add3(rb.cable, null, 'metal-stainless');
  add3(rb.glass, null, 'glass-clear', { shadows: false });
}

/** A polygon deck's railings along its open edges, and stair rails. */
function buildRailings(lay: DeckLayout, r: ResolvedDeck, add3: Add3): void {
  if (!lay.railRuns.length) return;
  const top = lay.top;
  const h = r.railingHeight;
  const rb = newRailBatches();
  for (const run of lay.railRuns) railRun(rb, run.a, run.b, spaced(run.a, run.b, 72), top, h, r.railingStyle);
  for (const p of lay.railPosts) rb.rail.post(p, RAIL_POST, top - 0.5, top + h + 1, lay.u);
  if (lay.steps) stairRails(rb, lay.steps, top, lay.grade, h, r.railingStyle);
  addRailBatches(rb, add3, r.railingStyle, r.railingMaterial);
}
