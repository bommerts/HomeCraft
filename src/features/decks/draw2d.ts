// Plan symbols: decks and porches show their outline, decking board lines,
// dashed posts below, railings (double line with posts) and steps with a
// "DN" arrow; patios show a hatch for their paving. Each gets a label.

import type { App } from '../../core/app';
import type { DrawingBuilder, Hatch, Stroke } from '../../core/drawing';
import { add, dot, labelPoint, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import type { Level } from '../../core/model';
import type { DrawOptions } from '../../core/registry';
import { formatArea } from '../../core/units';
import { deckContext } from './context';
import { FOOTING_DIAMETER, RAIL_POST, type DeckLayout } from './layout';
import { KIND_LABEL, deckArea, decksOf, type Deck } from './model';
import { platformsOn, type Platform } from './rooms';

const OUTLINE: Stroke = { color: '#3f382f', width: 1.25 };
const BOARD: Stroke = { color: '#9c8668', width: 0.5 };
const POST: Stroke = { color: '#5d5448', width: 0.75, dash: [4, 3] };
const RAIL: Stroke = { color: '#3b3a36', width: 0.75 };
const STEP: Stroke = { color: '#3f382f', width: 0.75 };
const LABEL = '#4f4536';

const FILL: Record<Deck['kind'], string> = {
  deck: 'rgba(196, 160, 112, 0.20)',
  porch: 'rgba(150, 156, 166, 0.20)',
  patio: 'rgba(196, 192, 182, 0.35)',
};

function square(c: Vec2, size: number, axis: Vec2): Vec2[] {
  const u = scale(axis, size / 2);
  const v = scale(perp(axis), size / 2);
  return [add(add(c, u), v), add(sub(c, u), v), sub(sub(c, u), v), sub(add(c, u), v)];
}

/** Hatches for a patio surface (by material family). */
function patioHatches(material: string): Hatch[] {
  if (material.startsWith('pavers')) {
    const c = '#a69a86';
    return [
      { spacing: 4, angle: 0, color: c },
      { spacing: 8, angle: 90, color: c },
    ];
  }
  if (material.includes('flagstone') || material.startsWith('stone')) {
    const c = '#a39a8a';
    return [
      { spacing: 15, angle: 22, color: c },
      { spacing: 11, angle: 113, color: c },
      { spacing: 19, angle: 160, color: c },
    ];
  }
  return [{ spacing: 6, angle: 45, color: '#bab5aa' }];
}

export function drawDecks(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void {
  if (opts.ghost) return;
  for (const deck of decksOf(app.store.data)) {
    if (deck.levelId !== level.id || deck.pts.length < 3) continue;
    try {
      drawDeck(app, d, deck);
    } catch (err) {
      console.error(`Deck ${deck.id} failed to draw`, err);
    }
  }
  for (const p of platformsOn(app.store, level.id)) {
    try {
      drawPlatform(d, p);
    } catch (err) {
      console.error(`Deck room ${p.tagId} failed to draw`, err);
    }
  }
}

/** Plank lines: a line at each joint between field planks, the butt joints, and the border planks. */
function drawPlanks(d: DrawingBuilder, lay: DeckLayout): void {
  const tmin = Math.min(...lay.outline.map((q) => dot(q, lay.v)));
  // With a border the field's first row needs its line too (it meets the border).
  const edge = lay.borders.length ? -Infinity : tmin + 0.05;
  for (const q of lay.boards) if (dot(q[0], lay.v) > edge) d.line(q[0], q[1], BOARD);
  for (const j of lay.joints) d.line(j.a, j.b, BOARD);
  for (const q of lay.borders) d.polygon(q, { stroke: BOARD });
}

/**
 * A Deck or Porch room's platform: plank joints and the posts and footings
 * below (dashed), or a light hatch for a concrete porch. Not selectable on
 * its own: clicking it selects the room.
 */
function drawPlatform(d: DrawingBuilder, p: Platform): void {
  const lay = p.layout;
  const outline = lay.outline;
  d.with({ layer: 'decks', ref: null }, () => {
    if (p.slab) {
      d.polygon(outline, { fill: FILL.patio, hatch: { spacing: 6, angle: 45, color: '#c9c4b8' } });
      d.polygon(outline, { stroke: OUTLINE });
      return;
    }
    d.polygon(outline, { fill: FILL[p.kind] });
    drawPlanks(d, lay);
    for (const q of lay.posts) d.polygon(square(q, lay.postSize, lay.u), { stroke: POST });
    for (const q of lay.footings) if (!lay.posts.some((o) => o.x === q.x && o.y === q.y)) d.circle(q, FOOTING_DIAMETER / 2, { stroke: POST });
    // The deck's edge where it runs past the railings and along the house.
    for (const e of p.edges) if (!e.wall || e.attached) d.line(e.a, e.b, OUTLINE);
  });
}

function drawDeck(app: App, d: DrawingBuilder, deck: Deck): void {
  const { r, layout: lay } = deckContext(app.store, deck);
  const ref = { type: 'deck', id: deck.id };
  const outline = lay.outline;
  // The tint is not part of the selectable symbol, so a selected deck is outlined, not flooded.
  d.with({ layer: 'decks', ref: null }, () => d.polygon(outline, { fill: FILL[r.kind] }));
  d.with({ layer: 'decks', ref, pick: 0.5 }, () => {
    if (r.kind === 'patio') {
      for (const h of patioHatches(r.material)) d.polygon(outline, { hatch: h });
    } else {
      drawPlanks(d, lay);
      for (const p of lay.posts) d.polygon(square(p, lay.postSize, lay.u), { stroke: POST });
      // Footings without posts (a low deck's beams sit right on them).
      for (const p of lay.footings) if (!lay.posts.some((q) => q.x === p.x && q.y === p.y)) d.circle(p, FOOTING_DIAMETER / 2, { stroke: POST });
    }
    d.polygon(outline, { stroke: OUTLINE });
    // Railings: a double line with the posts.
    for (const run of lay.railRuns) {
      const n = scale(perp(norm(sub(run.b, run.a))), RAIL_POST / 2 - 0.25);
      d.line(add(run.a, n), add(run.b, n), RAIL);
      d.line(sub(run.a, n), sub(run.b, n), RAIL);
    }
    for (const p of lay.railPosts) d.polygon(square(p, RAIL_POST, lay.u), { fill: '#3b3a36' });
    const st = lay.steps;
    if (st) {
      const len = st.run;
      const at = (s: Vec2, k: number): Vec2 => add(s, scale(st.out, k));
      d.polygon([st.a, st.b, at(st.b, len), at(st.a, len)], { stroke: STEP });
      for (let k = 1; k < st.risers - 1; k++) d.line(at(st.a, (k * len) / (st.risers - 1)), at(st.b, (k * len) / (st.risers - 1)), STEP);
      d.polygon(st.landing, { stroke: { color: '#7d776c', width: 0.5 } });
      // Arrow down the steps.
      const mid = scale(add(st.a, st.b), 0.5);
      const from = at(mid, 3);
      const to = at(mid, Math.max(6, len - 3));
      const along = norm(sub(st.b, st.a));
      d.line(from, to, STEP);
      d.poly([add(at(to, -4), scale(along, 2.5)), to, add(at(to, -4), scale(along, -2.5))], { stroke: STEP });
      if (len > 14) d.text(at(add(mid, scale(along, Math.min(st.width / 2 - 6, 9))), len / 2), 'DN', { size: 5, color: LABEL, bold: true });
    }
    const p = labelPoint(outline);
    const area = deckArea(deck);
    if (area >= 144 * 12) {
      d.text({ x: p.x, y: p.y - 5 }, KIND_LABEL[r.kind].toUpperCase(), { size: 8, bold: true, color: LABEL, bg: 'rgba(255,255,255,0.7)' });
      d.text({ x: p.x, y: p.y + 6 }, formatArea(area), { size: 6, color: LABEL });
    }
  });
}
