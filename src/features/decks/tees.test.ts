// Deck and porch rooms with whole walls and railings at T-junctions (Chief
// keeps a wall whole where another wall ends on its middle): the same
// platforms, railing posts and materials as the plan split at its T's
// (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, type PlanData, type PlanStore } from '../../core/model';
import { addSplitWall, bothForms, FIXTURES, joinSegments, polyKey, ptKey, segKey, sortedKeys } from '../../core/tee-fixtures';
import { deckEstimate } from './estimate';
import { DECK_RAILING } from './model';
import { isDeckRailing, platformsOn, railContext, railPosts } from './rooms';

const P = (x: number, y: number): Vec2 => ({ x, y });
const floors = (s: PlanStore): string[] => s.data.levels.filter((l) => l.kind === 'floor').map((l) => l.id);

/** Platforms by outline: their top and framing. */
const platforms = (s: PlanStore): string[] =>
  floors(s)
    .flatMap((l) => platformsOn(s, l))
    .map((p) => `${polyKey(p.layout.outline, { collinear: false })} ${p.kind} ${p.top} joists ${p.layout.joists.length} posts ${p.layout.posts.length}`)
    .sort();

/** Every railing post built (where, how big, to the beam or not), and how many railings build it. */
function posts(s: PlanStore): Record<string, number> {
  const out: Record<string, number> = {};
  for (const l of floors(s)) {
    for (const w of s.wallsOn(l).filter(isDeckRailing)) {
      for (const p of railPosts(s, w, railContext(s, w)).own) {
        const k = `${ptKey(p.p)} ${p.size}${p.toBeam ? ' beam' : ''}`;
        out[k] = (out[k] ?? 0) + 1;
      }
    }
  }
  return out;
}

/** Each railing's stretches: what it stands on and which way is out of the deck. */
function rails(s: PlanStore): string[] {
  const out: string[] = [];
  for (const l of floors(s)) {
    for (const w of s.wallsOn(l).filter(isDeckRailing)) {
      const c = railContext(s, w);
      for (const st of s.wallStretches(l).get(w.id) ?? []) out.push(`${segKey(st.a, st.b)} ${c.rail.edge} base ${c.base} out ${c.out ? ptKey(c.out) : '-'}`);
    }
  }
  return out.sort();
}

/** The railing infill: every post position along each railing run, joined into runs between posts. */
function infill(s: PlanStore): string[] {
  const segs: { a: Vec2; b: Vec2 }[] = [];
  const stops = new Set<string>();
  for (const l of floors(s)) {
    for (const w of s.wallsOn(l).filter(isDeckRailing)) {
      const { all } = railPosts(s, w, railContext(s, w));
      for (let i = 0; i + 1 < all.length; i++) segs.push({ a: all[i], b: all[i + 1] });
      for (const p of all) stops.add(ptKey(p));
    }
  }
  return [...sortedKeys(joinSegments(segs)), ...[...stops].sort()];
}

const estimate = (s: PlanStore): Record<string, number> =>
  Object.fromEntries(deckEstimate(s.data, floors(s).flatMap((l) => platformsOn(s, l))).map((x) => [x.code, x.qty]));

function outputs(s: PlanStore): unknown {
  return { platforms: platforms(s), posts: posts(s), rails: rails(s), infill: infill(s), estimate: estimate(s) };
}

describe('decks with whole walls at T-junctions', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`gives the split form's platforms, posts and materials: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      expect(outputs(whole)).toEqual(outputs(split));
    });
  }

  it('puts one post where a railing tees into a railing (deck)', async () => {
    const { split, whole } = await bothForms(FIXTURES.deck);
    for (const s of [split, whole]) {
      const at = Object.entries(posts(s)).filter(([k]) => k.startsWith('180.00,384.00 '));
      expect(at).toEqual([['180.00,384.00 3.5', 1]]);
    }
  });

  /** A porch (posts to a beam) and a deck side by side below a house, a railing between them teeing into the outer railing. */
  function porchPlan(): PlanData {
    const d = emptyPlan();
    const pts = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
    for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    const rail = { kind: DECK_RAILING };
    addSplitWall(d, 'L1', P(360, 240), P(360, 384), 3.5, 36, rail);
    addSplitWall(d, 'L1', P(360, 384), P(0, 384), 3.5, 36, rail);
    addSplitWall(d, 'L1', P(0, 384), P(0, 240), 3.5, 36, rail);
    addSplitWall(d, 'L1', P(150, 384), P(150, 240), 3.5, 36, rail);
    d.roomTags.push({ id: 'house', levelId: 'L1', at: P(180, 120), name: 'Living', type: 'living' });
    d.roomTags.push({ id: 'porch', levelId: 'L1', at: P(60, 300), name: 'Porch', type: 'porch' });
    d.roomTags.push({ id: 'deck', levelId: 'L1', at: P(250, 300), name: 'Deck', type: 'deck' });
    return d;
  }

  // The railing's own settings (what it stands on, posts up to a beam) are still per railing, by design for now:
  // its 3D and plan symbol follow the highest platform it bounds.
  it('counts porch posts and beams per stretch of a railing that a porch and a deck share', async () => {
    const { split, whole } = await bothForms(porchPlan);
    expect(whole.wallsOn('L1').length).toBe(split.wallsOn('L1').length - 2);
    expect(platforms(whole)).toEqual(platforms(split));
    expect(estimate(whole)).toEqual(estimate(split));
    expect(estimate(split)['porch-post']).toBeGreaterThan(0);
  });
});
