// Ceilings on whole walls at T-junctions. Chief keeps a wall whole where
// another wall's end meets its middle, so one wall can bound several rooms
// with different ceilings. The split and whole forms of the parity fixtures
// (core/tee-fixtures.ts) must give the same ceilings, ceiling quantities and
// wall tops under sloped ceilings, compared by where they are; a ceiling
// height change moves a whole wall to the highest ceiling along it. Only the
// features ceilings build on are loaded: wall types give a partly exterior
// whole wall one type (and thickness) over its whole length, by design,
// which moves its faces and so the rooms' inside outlines.

import { describe, expect, it } from 'vitest';
import '../walls/index';
import '../rooms/index';
import '../decks/index';
import './index';
import '../roofs/index';
import { closestOnSegment, cross, labelPoint, norm, sub } from '../../core/geometry';
import type { PlanStore, Wall } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { bothForms, ellPlan, FIXTURES, fixtureApp, polyKey, ptKey, type PlanBuilder } from '../../core/tee-fixtures';
import { roofWallProfile } from '../roofs/build3d';
import { isRaked } from '../walls/data';
import { wallHooks } from '../walls/index';
import { ceilingQuantities } from './estimate';
import { setHeight } from './props';
import { resolveCeiling } from './resolve';
import type { CeilingSpec } from './spec';
import { topsDiffer, wallTopSamples, wallTopsAt } from './tees-kit';

// The roofs feature adds its wall hook in init (the ceilings hook merges it in).
wallHooks.topProfile.push((ctx: Build3DContext, w: Wall) => roofWallProfile(ctx, w));

const r2 = (x: number): number => Math.round(x * 100) / 100;

/** Ceiling settings given to the fixtures' rooms in turn. */
const VARIANTS: Record<string, CeilingSpec[]> = {
  flat: [{ type: 'flat' }],
  vaulted: [{ type: 'vaulted' }],
  'vaulted, low wall along x': [{ type: 'vaulted', direction: 'x' }],
  'vaulted, low wall along y': [{ type: 'vaulted', direction: 'y' }],
  'vaulted, flipped': [{ type: 'vaulted', direction: 'x', flip: true }],
  cathedral: [{ type: 'cathedral' }],
  'cathedral, own pitch': [{ type: 'cathedral', followRoof: false }],
  mixed: [{ type: 'vaulted', direction: 'x' }, { type: 'flat' }, { type: 'cathedral', followRoof: false }, { type: 'vaulted', direction: 'y' }, { type: 'tray' }],
};

const withCeilings =
  (builder: PlanBuilder, specs: CeilingSpec[]): PlanBuilder =>
  () => {
    const d = builder();
    d.roomTags.forEach((t, i) => (t.ceiling = { ...specs[i % specs.length] }));
    return d;
  };

/** Every room's ceiling (type, heights, low side, heights at its corners and middle), keyed by the room's outline. */
function ceilings(s: PlanStore): Record<string, string> {
  const app = fixtureApp(s);
  const out: Record<string, string> = {};
  for (const level of s.data.levels) {
    for (const room of s.rooms(level.id)) {
      const r = resolveCeiling(app, room);
      const at = r.field ? [...room.inner, labelPoint(room.inner)].map((p) => `${ptKey(p)}=${r2(r.field!.at(p))}`).sort().join(' ') : '-';
      // (A room with no ceiling, a deck, has no height to compare.)
      out[`${level.id} ${polyKey(room.center, { collinear: false })}`] = r.type === 'none' ? 'none' : `${r.type} base ${r2(r.base)} peak ${r2(r.peak)} lowAtMax ${!!r.lowAtMax} at ${at}`;
    }
  }
  return out;
}

const quantities = (s: PlanStore): Record<string, number> => {
  const q = ceilingQuantities(fixtureApp(s));
  return { ...Object.fromEntries(Object.entries(q.drywall).map(([k, v]) => [k, r2(v ?? 0)])), crown: r2(q.crown), cofferBeams: r2(q.cofferBeams) };
};

const tops = (s: PlanStore, pts = wallTopSamples(s)): Record<string, number> => wallTopsAt(fixtureApp(s), pts);

/** The walls of `s` lying along wall w (on its line, within its ends). */
const along = (s: PlanStore, w: Wall): Wall[] =>
  s.data.walls.filter((x) => x.levelId === w.levelId && closestOnSegment(x.a, w.a, w.b).d < 0.5 && closestOnSegment(x.b, w.a, w.b).d < 0.5 && Math.abs(cross(norm(sub(x.b, x.a)), norm(sub(w.b, w.a)))) < 1e-6);

describe('ceilings on whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`${name}: the same ceilings, quantities and wall tops for every ceiling type`, async () => {
      for (const [variant, specs] of Object.entries(VARIANTS)) {
        const { split, whole } = await bothForms(withCeilings(builder, specs), { registries: false });
        expect(ceilings(whole), variant).toEqual(ceilings(split));
        expect(quantities(whole), variant).toEqual(quantities(split));
        const pts = wallTopSamples(whole);
        expect(topsDiffer(tops(whole, pts), tops(split, pts)), variant).toEqual([]);
      }
    });
  }

  it('raises a wall under a vault only along the vaulted room', async () => {
    // The ell's Kitchen is vaulted up from its outside wall at y = 0; Bedroom 2 (below it, along the same wall at x = 240) is flat.
    const { split, whole } = await bothForms(withCeilings(ellPlan, [{ type: 'flat' }, { type: 'vaulted', direction: 'x' }, { type: 'flat' }, { type: 'flat' }]), { registries: false });
    const pts = wallTopSamples(whole);
    const top = tops(whole, pts);
    expect(topsDiffer(top, tops(split, pts))).toEqual([]);
    expect(top[`L1|${ptKey({ x: 240, y: 46 })}`]).toBeGreaterThan(97);
    expect(top[`L1|${ptKey({ x: 240, y: 134 })}`]).toBe(96);
  });

  it('finds a vault’s low side from the room’s own exterior stretches', async () => {
    // Bedroom 2 vaults across x between interior walls: at x = 120, and at x = 240 beside the wing (that wall is exterior above the wing only).
    const { split, whole } = await bothForms(withCeilings(ellPlan, [{ type: 'flat' }, { type: 'flat' }, { type: 'vaulted', direction: 'y' }, { type: 'flat' }]), { registries: false });
    const low = (s: PlanStore): boolean | undefined => resolveCeiling(fixtureApp(s), s.roomAt('L1', { x: 180, y: 135 })!).lowAtMax;
    expect(low(split)).toBe(false);
    expect(low(whole)).toBe(false);
  });

  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`${name}: a new ceiling height moves a whole wall to the highest ceiling along it`, async () => {
      const ids = builder().roomTags.map((t) => t.id);
      for (const id of ids) {
        for (const h of [110, 84]) {
          const { split, whole } = await bothForms(builder, { registries: false });
          const raked = new Map(whole.data.walls.filter(isRaked).map((w) => [w.id, [w.height, w.heightB]]));
          for (const s of [split, whole]) setHeight(fixtureApp(s), id, h);
          const what = `${id} at ${h}`;
          expect(ceilings(whole), what).toEqual(ceilings(split));
          for (const w of whole.data.walls) {
            // A raked wall keeps the top typed for it.
            if (raked.has(w.id)) expect([w.height, w.heightB], what).toEqual(raked.get(w.id));
            else expect(w.height, `${what}: ${w.id}`).toBe(Math.max(...along(split, w).map((x) => x.height)));
          }
          const pts = wallTopSamples(whole).filter(({ p }) => whole.data.walls.some((w) => raked.has(w.id) && closestOnSegment(p, w.a, w.b).d < 0.01));
          expect(topsDiffer(tops(whole, pts), tops(split, pts)), what).toEqual([]);
        }
      }
    });
  }
});
