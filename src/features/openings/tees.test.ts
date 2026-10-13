// Doors and windows at T-junctions. Chief keeps a wall whole where another
// wall's end meets its middle; older plans have it split there. Placing,
// dragging, resizing, pasting, nudging and editing a door or window near a T
// must give the same result in both forms of a plan (core/tee-fixtures.ts),
// compared by where the opening is, never by wall id.

import { describe, expect, it } from 'vitest';
import { add, dot, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, newId, pointOnWall, PlanStore, wallDir, wallLength, type Opening, type PlanData, type Wall } from '../../core/model';
import { handleProviders } from '../../core/plan-handles';
import { entityTypes, propsProviders, type PropSection, type ToolPointer } from '../../core/registry';
import { addSplitWall, bothForms, FIXTURES, fixtureApp, ptKey, wholeForm } from '../../core/tee-fixtures';
import '../walls/index';
import './index';
import '../rooms/index';
import '../door-window-library/index';
import { placementCandidate } from './index';
import { moveSelectionBy } from '../annotations/overlay';

const r2 = (x: number): string => (Math.round(x * 100) / 100 + 0).toFixed(2);
const PTR = {} as ToolPointer;

/** Where an opening is and how big: its centre in plan, size, sill and swing (wall ids left out). */
function openingKey(o: Opening, w: Wall | undefined): string {
  if (!w) return 'no wall';
  return `${ptKey(pointOnWall(w, o.offset))} ${r2(o.width)}x${r2(o.height)}@${r2(o.sill)}${o.swingRight ? ' R' : ''}${o.hingeAtB ? ' B' : ''}`;
}

const keyIn = (store: PlanStore, id: string): string => {
  const o = store.opening(id);
  return o ? openingKey(o, store.wall(o.wallId)) : 'gone';
};

/** Levels with walls. */
const levelsOf = (s: PlanStore): string[] => s.data.levels.filter((l) => s.wallsOn(l.id).length).map((l) => l.id);

/** The first differences between two key lists, labelled. */
function diffs(labels: string[], a: string[], b: string[]): string[] {
  const out: string[] = [];
  for (let i = 0; i < labels.length && out.length < 6; i++) if (a[i] !== b[i]) out.push(`${labels[i]}: split ${a[i]} / whole ${b[i]}`);
  return out;
}

/**
 * Points beside every wall of the whole form, both sides, in fractional steps:
 * none lands on a joint, or on the bisector of a corner, where both walls are
 * as near and nothing but the order they are stored in picks one.
 */
function probes(whole: PlanStore, levelId: string, step: number): Vec2[] {
  const out: Vec2[] = [];
  for (const w of whole.wallsOn(levelId)) {
    const u = wallDir(w);
    const n = perp(u);
    for (let s = -5.27; s < wallLength(w) + 6; s += step) {
      for (const side of [1, -1]) out.push(add(pointOnWall(w, s), scale(n, side * (w.thickness / 2 + 1.3))));
    }
  }
  return out;
}

/** Points along an opening's wall line (1.3" off it): to beyond end a, on to beyond end b, and back. */
function linePath(whole: PlanStore, id: string, step: number): Vec2[] {
  const o = whole.opening(id)!;
  const w = whole.wall(o.wallId)!;
  const L = wallLength(w);
  const n = perp(wallDir(w));
  const ss: number[] = [];
  for (let s = o.offset; s > -24; s -= step) ss.push(s);
  for (let s = -24; s < L + 24; s += step) ss.push(s);
  for (let s = L + 24; s > o.offset; s -= step) ss.push(s);
  return ss.map((s) => add(pointOnWall(w, s + 0.17), scale(n, 1.3)));
}

/** An opening as each of its jamb handles is dragged outward, 3.7" a step, until well past what stops it. */
function resizeKeys(store: PlanStore, id: string, levelId: string): string[] {
  const app = fixtureApp(store, levelId);
  const out: string[] = [];
  for (const h of handleProviders.get('opening')!(app, id).filter((x) => x.kind === 'edge')) {
    const x = store.opening(id)!;
    const w = store.wall(x.wallId)!;
    const u = wallDir(w);
    const sign = dot(sub(h.p, pointOnWall(w, x.offset)), u) > 0 ? 1 : -1;
    const s = h.drag(app, h.p);
    store.beginPreview();
    for (let k = 1; k <= 45; k++) {
      store.preview(() => s.move(add(h.p, scale(u, sign * k * 3.7)), PTR));
      out.push(keyIn(store, id));
    }
    store.cancelPreview();
  }
  return out;
}

describe.each(Object.keys(FIXTURES))('doors and windows near T-junctions: %s', (name) => {
  it('placing a door or window gives the same opening in both forms', async () => {
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    for (const levelId of levelsOf(whole)) {
      const pts = probes(whole, levelId, 4.1);
      const keys = (store: PlanStore, tool: string): string[] => {
        const app = fixtureApp(store, levelId);
        return pts.map((p) => {
          const c = placementCandidate(app, tool, p);
          if (!c) return 'none';
          const sel = c.select ? keyIn(store, c.select) : '';
          return `${c.ok}|${c.replace ?? ''}|${sel}|${c.plan.style}|${openingKey(c.o, c.wall)}`;
        });
      };
      for (const tool of ['door', 'window']) {
        expect(diffs(pts.map(ptKey), keys(split, tool), keys(whole, tool)), `${levelId} ${tool}`).toEqual([]);
      }
    }
  });

  it('dragging a door or window along its wall stops and hops at T-junctions alike', async () => {
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    const type = entityTypes.get('opening')!;
    for (const o of whole.data.openings) {
      const levelId = whole.wall(o.wallId)!.levelId;
      const pts = linePath(whole, o.id, 5.3);
      const keys = (store: PlanStore): string[] => {
        const app = fixtureApp(store, levelId);
        const s = type.drag!(app, o.id, pts[0])!;
        store.beginPreview();
        const out = pts.map((p) => {
          store.preview(() => s.move(p, PTR));
          return keyIn(store, o.id);
        });
        store.cancelPreview();
        return out;
      };
      expect(diffs(pts.map(ptKey), keys(split), keys(whole)), o.id).toEqual([]);
    }
  });

  it('resizing a door or window by its end handles stops at T-junctions alike', async () => {
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    for (const o of whole.data.openings) {
      const levelId = whole.wall(o.wallId)!.levelId;
      const a = resizeKeys(split, o.id, levelId);
      expect(diffs(a.map((_, i) => `step ${i}`), a, resizeKeys(whole, o.id, levelId)), o.id).toEqual([]);
    }
  });

  it('pasting a door or window along its wall lands alike', async () => {
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    const type = entityTypes.get('opening')!;
    for (const o of whole.data.openings) {
      const w = whole.wall(o.wallId)!;
      const u = wallDir(w);
      const deltas: Vec2[] = [];
      for (let k = -40; k <= 40; k++) deltas.push(add(scale(u, k * 7.3 + 0.21), scale(perp(u), 0.9)));
      const keys = (store: PlanStore): string[] => {
        const app = fixtureApp(store, w.levelId);
        const data = type.copy!(app, o.id);
        return deltas.map((delta) => {
          const d: PlanData = { ...store.data, openings: [...store.data.openings], materials: { ...store.data.materials } };
          const id = type.paste!(d, data, w.levelId, delta);
          const x = id ? d.openings.find((q) => q.id === id) : undefined;
          return x ? openingKey(x, d.walls.find((q) => q.id === x.wallId)) : 'null';
        });
      };
      expect(diffs(deltas.map(ptKey), keys(split), keys(whole)), o.id).toEqual([]);
    }
  });

  it('nudging a door or window along its wall stops at T-junctions alike', async () => {
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    const type = entityTypes.get('opening')!;
    for (const o of whole.data.openings) {
      const u = wallDir(whole.wall(o.wallId)!);
      const deltas: Vec2[] = [];
      for (let k = -14; k <= 14; k++) deltas.push(scale(u, k * 11.3));
      const keys = (store: PlanStore): string[] =>
        deltas.map((delta) => {
          const d: PlanData = { ...store.data, openings: store.data.openings.map((x) => ({ ...x })) };
          type.translate!(d, o.id, delta, [{ type: 'opening', id: o.id }]);
          const x = d.openings.find((q) => q.id === o.id)!;
          return openingKey(x, store.wall(x.wallId));
        });
      expect(diffs(deltas.map(ptKey), keys(split), keys(whole)), o.id).toEqual([]);
    }
  });

  it('widening a door or window in its specification stays off T-junctions alike', async () => {
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    for (const o of whole.data.openings) {
      const levelId = whole.wall(o.wallId)!.levelId;
      const widths = [o.width + 6, o.width + 30, o.width + 64, o.width + 160];
      const keys = (store: PlanStore): string[] => {
        const app = fixtureApp(store, levelId);
        return widths.map((v) => {
          const sections = [propsProviders.get('opening')!.sections(app, { type: 'opening', id: o.id })].flat() as PropSection[];
          const field = sections.flatMap((s) => s.fields).find((f) => 'label' in f && f.label === 'Width') as { set: (v: number) => void };
          field.set(v);
          const key = keyIn(store, o.id);
          store.undo();
          return key;
        });
      };
      expect(diffs(widths.map(String), keys(split), keys(whole)), o.id).toEqual([]);
    }
  });

  it('raising a door or window in its specification stops at the wall top alike, then resizing keeps it', async () => {
    // On a raked wall the top is where the stretch between the T's starts, as on the piece of a wall split there.
    const { split, whole } = await bothForms(FIXTURES[name], { registries: false });
    for (const o of whole.data.openings) {
      const levelId = whole.wall(o.wallId)!.levelId;
      const heights = [o.height + 12, o.height + 30, o.height + 60];
      const keys = (store: PlanStore): string[] => {
        const app = fixtureApp(store, levelId);
        return heights.flatMap((v) => {
          const sections = [propsProviders.get('opening')!.sections(app, { type: 'opening', id: o.id })].flat() as PropSection[];
          const field = sections.flatMap((s) => s.fields).find((f) => 'label' in f && f.label === 'Height') as { set: (v: number) => void };
          field.set(v);
          const out = [keyIn(store, o.id), ...resizeKeys(store, o.id, levelId).filter((_, i) => i % 9 === 0)];
          store.undo();
          return out;
        });
      };
      const a = keys(split);
      expect(diffs(a.map((_, i) => `${heights[Math.floor(i / 11)]} #${i % 11}`), a, keys(whole)), o.id).toEqual([]);
    }
  });
});

// ---------------------------------------------------------------------------
// Focused plans

const P = (x: number, y: number): Vec2 => ({ x, y });

/**
 * A 240" x 120" box whose top wall a partition tees into at x = `tee`, with a
 * 36" window on the top wall either side of the T (at x = 70 and 200).
 */
function teeBox(tee = 100): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const pts = [P(0, 0), P(240, 0), P(240, 120), P(0, 120)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, pts[i], pts[(i + 1) % 4], 6, 96);
  addSplitWall(d, L, P(tee, 120), P(tee, 0), 4.5, 96);
  for (const x of [70, 200]) {
    const w = d.walls.find((q) => q.a.y === 0 && q.b.y === 0 && Math.min(q.a.x, q.b.x) < x && Math.max(q.a.x, q.b.x) > x)!;
    d.openings.push({ id: newId('o'), wallId: w.id, kind: 'window', offset: Math.abs(x - w.a.x), width: 36, height: 48, sill: 32 });
  }
  return d;
}

function forms(plan: PlanData): { split: PlanStore; whole: PlanStore } {
  const split = new PlanStore();
  split.load(plan);
  const whole = new PlanStore();
  whole.load(wholeForm(plan));
  return { split, whole };
}

const allKeys = (s: PlanStore): string[] => s.data.openings.map((o) => openingKey(o, s.wall(o.wallId))).sort();

describe('doors and windows near a T-junction (focused)', () => {
  it('the top wall is whole in one form and split at the T in the other', () => {
    const { split, whole } = forms(teeBox());
    const top = (s: PlanStore): Wall[] => s.data.walls.filter((w) => w.a.y === 0 && w.b.y === 0);
    expect(top(split)).toHaveLength(2);
    expect(top(whole)).toHaveLength(1);
    expect(allKeys(whole)).toEqual(allKeys(split));
  });

  it('a window dragged toward the T stops a margin short of it, then hops past it', () => {
    const { split, whole } = forms(teeBox());
    const run = (s: PlanStore): string[] => {
      const id = s.data.openings.find((o) => Math.abs(pointOnWall(s.wall(o.wallId)!, o.offset).x - 70) < 1)!.id;
      const app = fixtureApp(s);
      const drag = entityTypes.get('opening')!.drag!(app, id, P(70, 0))!;
      s.beginPreview();
      const out: string[] = [];
      for (const x of [80, 95, 101, 103.5, 110]) {
        s.preview(() => drag.move(P(x, -1.3), PTR));
        out.push(keyIn(s, id));
      }
      s.cancelPreview();
      return out;
    };
    const a = run(split);
    // 36" wide: its jamb stops 3" + 1" from the T (the top wall's half thickness and a gap), until the cursor is 2" past it.
    expect(a.slice(0, 3)).toEqual(['78.00,0.00 36.00x48.00@32.00', '78.00,0.00 36.00x48.00@32.00', '78.00,0.00 36.00x48.00@32.00']);
    expect(a.slice(3)).toEqual(['122.00,0.00 36.00x48.00@32.00', '122.00,0.00 36.00x48.00@32.00']);
    expect(run(whole)).toEqual(a);
  });

  it('resizing by a jamb handle measures whole inches from a T, as from the end of the piece split there', () => {
    // T's a fraction of an inch off the grid: a split piece starts there, so its jambs land on that fraction.
    for (const tee of [100.25, 100.5, 100.75]) {
      const { split, whole } = forms(teeBox(tee));
      for (const at of [70, 200]) {
        const id = (s: PlanStore): string => s.data.openings.find((o) => Math.abs(pointOnWall(s.wall(o.wallId)!, o.offset).x - at) < 1)!.id;
        const a = resizeKeys(split, id(split), split.data.levels[0].id);
        const b = resizeKeys(whole, id(whole), whole.data.levels[0].id);
        expect(diffs(a.map((_, i) => `T ${tee} window ${at} step ${i}`), a, b)).toEqual([]);
      }
    }
  });

  it('a typed move keeps a window off the T’s, refusing a move past one or into a stretch too narrow for it, in both forms', () => {
    // T's at 100 and 140 (a 40" stretch between them); the 36" window at 70 moved by a typed distance.
    const plan = teeBox();
    addSplitWall(plan, plan.levels[0].id, P(140, 120), P(140, 0), 4.5, 96);
    const run = (s: PlanStore, by: number): string => {
      const id = s.data.openings.find((o) => Math.abs(pointOnWall(s.wall(o.wallId)!, o.offset).x - 70) < 1)!.id;
      const ok = moveSelectionBy(fixtureApp(s), { type: 'opening', id }, P(by, 0));
      const out = `${ok} ${keyIn(s, id)}`;
      if (ok) s.undo();
      return out;
    };
    for (const [by, ok] of [
      [5, true],
      [20, false],
      [50, false],
      [60, false],
      [120, false],
    ] as const) {
      const { split, whole } = forms(plan);
      const a = run(split, by);
      expect(a.startsWith(String(ok)), `${by}: ${a}`).toBe(true);
      expect(run(whole, by), String(by)).toBe(a);
    }
  });

  it('a wall ending on a window pushes it off the T in both forms', () => {
    const { split, whole } = forms(teeBox());
    // As older plans were drawn, the wall it ends on split there; as walls are drawn now (and in Chief), that wall stays whole.
    split.commit((d) => addSplitWall(d, d.levels[0].id, P(180, 120), P(180, 0), 4.5, 96));
    whole.commit((d) => addWall(d, d.levels[0].id, P(180, 120), P(180, 0), 4.5, 96));
    expect(split.data.walls.filter((w) => w.a.y === 0 && w.b.y === 0)).toHaveLength(3);
    expect(whole.data.walls.filter((w) => w.a.y === 0 && w.b.y === 0)).toHaveLength(1);
    expect(allKeys(whole)).toEqual(allKeys(split));
  });
});
