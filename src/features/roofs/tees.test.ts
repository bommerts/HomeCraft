// Roofs on whole walls at T-junctions. Chief keeps a wall whole where another
// wall's end meets its middle, so one wall can be exterior along part of its
// length only (a wing or a garage tees into it). The split and whole forms of
// the parity fixtures (core/tee-fixtures.ts) must give the same roof planes,
// wall tops under the roof, Roof panel options and gables over openings,
// compared by where they are. Only the features the roof builds on are
// loaded: wall types give a partly exterior whole wall one type (and
// thickness) over its whole length, by design, which moves its faces.

import { describe, expect, it } from 'vitest';
import '../walls/index';
import '../rooms/index';
import '../decks/index';
import '../ceilings/index';
import './index';
import { editTools } from '../../core/edit-tools';
import { dist } from '../../core/geometry';
import { emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import { estimators, propsProviders, type Build3DContext, type PropSection } from '../../core/registry';
import { addSplitWall, bothForms, ellPlan, FIXTURES, fixtureApp, polyKey, ptKey, segKey, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import { topsDiffer, wallTopSamples, wallTopsAt } from '../ceilings/tees-kit';
import { fakeCtx } from '../ceilings/test-kit';
import { wallHooks } from '../walls/index';
import { exteriorMaterialId, roofWallProfile } from './build3d';
import { topOfPlate } from './planespec';
import { applyRoofStyle, STYLE_OPTIONS, type RoofStyle } from './styles';
import { roofSettings } from './types';

// The roofs feature adds its wall hook in init: walls under a roof edge rise to the roof.
wallHooks.topProfile.push((ctx: Build3DContext, w: Wall) => roofWallProfile(ctx, w));

const r2 = (x: number): number => Math.round(x * 100) / 100;

/** Every roof plane by its outline, pitch, slope direction and height. */
const planes = (s: PlanStore): string[] =>
  (s.data.roofPlanes ?? []).map((p) => `${p.levelId} ${polyKey(p.outline)} p${r2(p.pitch)} up${ptKey(p.up)} h${r2(p.baseHeight)}`).sort();

const tops = (s: PlanStore, pts = wallTopSamples(s)): Record<string, number> => wallTopsAt(fixtureApp(s), pts);

/** The roof directives over each exterior stretch, keyed by where the stretch is. */
const directives = (s: PlanStore): Record<string, string> => {
  const out: Record<string, string> = {};
  for (const level of s.data.levels) {
    for (const [id, list] of s.exteriorStretches(level.id)) for (const st of list) out[`${level.id} ${segKey(st.a, st.b)}`] = JSON.stringify(s.wall(id)?.roof ?? {});
  }
  return out;
};

/** The roofing materials list. */
const estimate = (s: PlanStore): string[] => (estimators.get('roofs')?.estimate(fixtureApp(s)) ?? []).map((l) => `${l.code} ${l.qty} ${l.notes ?? ''}`);

/** Walls along x = 240 (the ell's box right wall: exterior above the wing, interior beside it). */
const along240 = (d: PlanData): Wall[] => d.walls.filter((w) => w.levelId === 'L1' && w.a.x === 240 && w.b.x === 240);

/** Draw the walls along x = 240 the other way (bottom to top): their left side faces the wing and the outside. */
function reverse240(d: PlanData): PlanData {
  for (const w of along240(d)) {
    const L = dist(w.a, w.b);
    [w.a, w.b] = [w.b, w.a];
    for (const o of d.openings) if (o.wallId === w.id) o.offset = L - o.offset;
  }
  return d;
}

const load = (d: PlanData): PlanStore => {
  const s = new PlanStore();
  s.load(d);
  return s;
};

describe('roofs on whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`${name}: the same roof planes, roofing and wall tops for every roof style`, async () => {
      for (const style of STYLE_OPTIONS) {
        const { split, whole } = await bothForms(builder, { registries: false });
        for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, style.value, 8, roofSettings(d.settings)));
        expect(directives(whole), style.value).toEqual(directives(split));
        expect(planes(whole), style.value).toEqual(planes(split));
        expect(estimate(whole), style.value).toEqual(estimate(split));
        const pts = wallTopSamples(whole);
        expect(topsDiffer(tops(whole, pts), tops(split, pts)), style.value).toEqual([]);
      }
    });
  }

  it('bears the roof on a raked wall where the stretch under each eave starts', async () => {
    // The raked fixture's top wall (96" up to 144"), with the wall inside teeing into it at x = 60 instead of
    // 120: the eave over the longer stretch, past the T, is the one that counts, as over the longer piece.
    const raked = (): PlanData => {
      const d = emptyPlan();
      const P = (x: number, y: number) => ({ x, y });
      addSplitWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 } as Partial<Wall>);
      addSplitWall(d, 'L1', P(240, 0), P(240, 180), 6, 96);
      addSplitWall(d, 'L1', P(240, 180), P(0, 180), 6, 96);
      addSplitWall(d, 'L1', P(0, 180), P(0, 0), 6, 96);
      addSplitWall(d, 'L1', P(60, 0), P(60, 180), 4.5, 96);
      return d;
    };
    for (const gableLine of [false, true]) {
      const build = (): PlanData => {
        const d = raked();
        // A Gable/Roof Line outside the raked wall, over the longer stretch.
        if (gableLine) d.gableLines = [{ id: 'gl1', levelId: 'L1', a: { x: 120, y: -24 }, b: { x: 200, y: -24 } }];
        return d;
      };
      const { split, whole } = await bothForms(build, { registries: false });
      expect(whole.data.walls.length).toBe(split.data.walls.length - 2);
      expect(planes(whole)).toEqual(planes(split));
    }
    // The roof styles start upper pitches (gambrel, mansard, Dutch gable) over it at the same height.
    for (const style of STYLE_OPTIONS) {
      const { split, whole } = await bothForms(raked, { registries: false });
      for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, style.value, 8, roofSettings(d.settings)));
      expect(planes(whole), style.value).toEqual(planes(split));
    }
  });

  it('starts upper pitches over a raked wall teed at several points where the roof bears on it', async () => {
    // A box whose top wall is raked from 96" up to `high`, with interior walls teeing into it at `tees`. The
    // split form's planes are the ones the roof styles made before whole walls (each piece its own start).
    const box = (width: number, depth: number, tees: number[], high: number) => (): PlanData => {
      const d = emptyPlan();
      const P = (x: number, y: number) => ({ x, y });
      addSplitWall(d, 'L1', P(0, 0), P(width, 0), 6, 96, { heightB: high } as Partial<Wall>);
      addSplitWall(d, 'L1', P(width, 0), P(width, depth), 6, 96);
      addSplitWall(d, 'L1', P(width, depth), P(0, depth), 6, 96);
      addSplitWall(d, 'L1', P(0, depth), P(0, 0), 6, 96);
      for (const x of tees) addSplitWall(d, 'L1', P(x, 0), P(x, depth), 4.5, 96);
      return d;
    };
    const cases: { plan: () => PlanData; style: RoofStyle; planes: string[] }[] = [
      {
        plan: box(240, 180, [100, 140], 144),
        style: 'gambrel',
        planes: [
          'L1 -15.00,-7.50 255.00,-7.50 255.00,25.11 -15.00,25.11 p24 up0.00,1.00 h133.78',
          'L1 -15.00,154.89 -15.00,69.00 255.00,69.00 255.00,154.89 p8 up0.00,-1.00 h162',
          'L1 -15.00,154.89 255.00,154.89 255.00,187.50 -15.00,187.50 p24 up0.00,-1.00 h105.78',
          'L1 -15.00,25.11 255.00,25.11 255.00,69.00 -15.00,69.00 p8 up0.00,1.00 h190',
        ],
      },
      {
        plan: box(240, 180, [100, 140], 192),
        style: 'gambrel',
        planes: [
          'L1 -15.00,-7.50 255.00,-7.50 255.00,25.11 -15.00,25.11 p24 up0.00,1.00 h161.78',
          'L1 -15.00,154.89 -15.00,48.00 255.00,48.00 255.00,154.89 p8 up0.00,-1.00 h162',
          'L1 -15.00,154.89 255.00,154.89 255.00,187.50 -15.00,187.50 p24 up0.00,-1.00 h105.78',
          'L1 -15.00,25.11 255.00,25.11 255.00,48.00 -15.00,48.00 p8 up0.00,1.00 h218',
        ],
      },
      {
        plan: box(240, 180, [90, 130, 170], 144),
        style: 'mansard',
        planes: [
          'L1 -7.50,-16.50 15.61,6.61 15.61,164.39 -7.50,187.50 p24 up1.00,0.00 h105.78',
          'L1 -7.50,187.50 15.61,164.39 224.39,164.39 247.50,187.50 p24 up0.00,-1.00 h105.78',
          'L1 1.50,-7.50 238.50,-7.50 224.39,6.61 170.39,15.61 69.61,15.61 15.61,6.61 p24 up0.00,1.00 h123.78',
          'L1 117.00,63.00 123.00,63.00 224.39,164.39 15.61,164.39 p4 up0.00,-1.00 h143',
          'L1 117.00,63.00 15.61,164.39 15.61,6.61 69.61,15.61 p4 up1.00,0.00 h143',
          'L1 117.00,63.00 69.61,15.61 170.39,15.61 123.00,63.00 p4 up0.00,1.00 h161',
          'L1 123.00,63.00 170.39,15.61 224.39,6.61 224.39,164.39 p4 up-1.00,0.00 h143',
          'L1 224.39,164.39 224.39,6.61 247.50,-16.50 247.50,187.50 p24 up-1.00,0.00 h105.78',
        ],
      },
      {
        // The raked wall is the end of a deep box: a Dutch gable over it.
        plan: box(180, 300, [50, 110], 144),
        style: 'dutch',
        planes: [
          'L1 -16.50,-79.67 78.33,46.77 90.00,46.77 90.00,252.57 34.83,252.57 -16.50,321.00 p8 up1.00,0.00 h105.78',
          'L1 -16.50,321.00 34.83,252.57 145.17,252.57 196.50,321.00 p6 up0.00,-1.00 h105.78',
          'L1 101.67,46.77 196.50,-79.67 196.50,321.00 145.17,252.57 90.00,252.57 90.00,46.77 p8 up-1.00,0.00 h105.78',
          'L1 101.67,46.77 78.33,46.77 27.50,-21.00 152.50,-21.00 p6 up0.00,1.00 h135.12',
        ],
      },
    ];
    for (const c of cases) {
      const { split, whole } = await bothForms(c.plan, { registries: false });
      for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, c.style, 8, roofSettings(d.settings)));
      expect(planes(split), c.style).toEqual(c.planes);
      expect(planes(whole), c.style).toEqual(c.planes);
    }
  });

  it('finds the same top plate under every roof plane', async () => {
    for (const [name, builder] of Object.entries(FIXTURES)) {
      const { split, whole } = await bothForms(builder, { registries: false });
      const plates = (s: PlanStore): string[] =>
        (s.data.roofPlanes ?? []).map((p) => `${polyKey(p.outline)} ${r2(topOfPlate(s.data, p, s.elevation(p.levelId)) ?? NaN)}`).sort();
      expect(plates(whole), name).toEqual(plates(split));
    }
  });

  it('raises a partly exterior wall only along its exterior stretches', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    const pts = wallTopSamples(whole);
    const top = tops(whole, pts);
    expect(topsDiffer(top, tops(split, pts))).toEqual([]);
    // Beside the wing the wall is interior: it keeps its flat top under the roof.
    expect(top[`L1|${ptKey({ x: 240, y: 70 })}`]).toBe(96);
  });

  it('follows the roof down along the interior stretches of a knee wall, under every roof style', () => {
    // The box's right wall is 150" high: above the roof beside the wing, where a knee wall follows the roof down.
    const tall = (d: PlanData): PlanData => {
      for (const w of along240(d)) w.height = 150;
      return d;
    };
    const forms = (): { split: PlanStore; whole: PlanStore } => {
      const splitPlan = tall(ellPlan());
      for (const w of along240(splitPlan)) if (Math.max(w.a.y, w.b.y) > 60) w.roof = { knee: true };
      const wholePlan = wholeForm(tall(ellPlan()));
      expect(along240(wholePlan)).toHaveLength(1);
      along240(wholePlan)[0].roof = { knee: true };
      return { split: load(splitPlan), whole: load(wholePlan) };
    };
    // A roof style rewrites the exterior walls' directives; the whole wall is one of them and keeps its Knee Wall.
    for (const style of STYLE_OPTIONS) {
      const { split, whole } = forms();
      for (const s of [split, whole]) s.commit((d) => applyRoofStyle(d, style.value, 8, roofSettings(d.settings)));
      expect(along240(whole.data)[0].roof?.knee, style.value).toBe(true);
      expect(planes(whole), style.value).toEqual(planes(split));
      const pts = wallTopSamples(whole);
      const top = tops(whole, pts);
      expect(topsDiffer(top, tops(split, pts)), style.value).toEqual([]);
      if (style.value !== 'keep') continue;
      // Exterior above the wing: the wall keeps its 150" top; beside it the knee wall comes down to the roof.
      expect(top[`L1|${ptKey({ x: 240, y: 30 })}`]).toBe(150);
      expect(top[`L1|${ptKey({ x: 240, y: 70 })}`]).toBeLessThan(150);
    }
  });

  it('offers the exterior Roof Options and Knee Wall by stretch', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    const provider = propsProviders.get('roofs-wall')!;
    const labels = (s: PlanStore, w: Wall): string[] => {
      const r = provider.sections(fixtureApp(s), { type: 'wall', id: w.id });
      return (r ? ([] as PropSection[]).concat(r) : []).flatMap((sec) => sec.fields.map((f) => f.label ?? ''));
    };
    const pieces = along240(split.data);
    expect(pieces).toHaveLength(3);
    for (const w of pieces) {
      const exterior = split.exteriorStretches('L1').has(w.id);
      expect(labels(split, w).includes('Roof over wall')).toBe(exterior);
      expect(labels(split, w).includes('Knee Wall')).toBe(!exterior);
    }
    // The whole wall is exterior above the wing and interior beside it: both.
    const [W] = along240(whole.data);
    expect(labels(whole, W)).toContain('Roof over wall');
    expect(labels(whole, W)).toContain('Knee Wall');
    const app = fixtureApp(whole);
    const sections = ([] as PropSection[]).concat(provider.sections(app, { type: 'wall', id: W.id }) ?? []);
    const knee = sections.flatMap((s) => s.fields).find((f) => f.label === 'Knee Wall')!;
    (knee as { set: (v: boolean) => void }).set(true);
    expect(whole.wall(W.id)!.roof?.knee).toBe(true);
  });

  it('makes gables over doors and windows on exterior stretches only, on the outside', async () => {
    const split = load(reverse240(ellPlan()));
    const whole = load(reverse240(wholeForm(ellPlan())));
    const tool = editTools.get('roofs.gableOverOpening')!;
    let made = 0;
    for (const o of split.data.openings) {
      const refs = [{ type: 'opening', id: o.id }];
      const applies = tool.appliesTo!(fixtureApp(split), refs);
      expect(tool.appliesTo!(fixtureApp(whole), refs), o.id).toBe(applies);
      if (!applies) continue;
      for (const s of [split, whole]) void tool.run!(fixtureApp(s), refs);
      made++;
    }
    // The window above the wing (and the ones in the outside walls) get gables; the door beside the wing does not.
    expect(made).toBe(5);
    expect(sortedKeys(whole.data.gableLines ?? [])).toEqual(sortedKeys(split.data.gableLines ?? []));
    const onRight = (whole.data.gableLines ?? []).filter((g) => Math.abs(g.a.x - g.b.x) < 1e-6 && g.a.x > 240);
    expect(onRight.map((g) => g.a.x)).toEqual([244, 364]);
  });

  it('takes the outside material from the outside face of an exterior stretch', () => {
    // The box's right wall first, painted differently on each side; drawn bottom to top its left side faces out.
    const paint = (d: PlanData): PlanData => {
      reverse240(d);
      const right = along240(d);
      d.walls = [...right, ...d.walls.filter((w) => !right.includes(w))];
      for (const w of right) {
        d.materials[`${w.id}:left`] = 'outside-paint';
        d.materials[`${w.id}:right`] = 'inside-paint';
      }
      return d;
    };
    for (const s of [load(paint(ellPlan())), load(paint(wholeForm(ellPlan())))]) {
      expect(exteriorMaterialId(fakeCtx(fixtureApp(s)), 'L1')).toBe('outside-paint');
    }
  });
});
