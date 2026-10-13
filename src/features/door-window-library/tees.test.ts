// Doors and windows of the library at T-junctions: a pocket door slides only
// as far as the next T (as to the end of a piece of a wall split there),
// Make Mulled Unit never joins across a T, the specification keeps a door or
// window off the T's, and on a raked wall the 3D parts kept under the wall
// top (a barn door's track) follow the top where the stretch starts, in both
// forms of a plan (core/tee-fixtures.ts), compared by geometry, never by
// wall id.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { DrawingBuilder } from '../../core/drawing';
import { editTools } from '../../core/edit-tools';
import { emptyPlan, newId, pointOnWall, PlanStore, type Opening, type PlanData } from '../../core/model';
import type { Build3DContext } from '../../core/registry';
import { addSplitWall, bothForms, FIXTURES, fixtureApp, ptKey, wholeForm, type PlanBuilder } from '../../core/tee-fixtures';
import '../walls/index';
import '../openings/index';
import '../rooms/index';
import './index';
import { openingFrame } from '../openings/index';
import { buildOpening3d } from './model3d';
import { canMull, makeMulled } from './mulled';
import { drawOpening2d } from './plan2d';
import { editOpening } from './props';

const round = (v: unknown): unknown => (typeof v === 'number' ? Math.round(v * 100) / 100 + 0 : v);

/** A fixture with its doors made pocket doors, shown fully open (slid as far as the wall beside them allows). */
const pockets =
  (builder: PlanBuilder): PlanBuilder =>
  () => {
    const d = builder();
    for (const o of d.openings) if (o.kind === 'door') Object.assign(o, { style: 'door-pocket', openPct: 100 });
    return d;
  };

/** Each opening as drawn and built (2D prims and 3D mesh boxes, in plan and world terms), hinged at either jamb. */
function looks(store: PlanStore, levelId: string): string[] {
  const app = fixtureApp(store, levelId);
  const out: string[] = [];
  for (const o of store.openingsOn(levelId)) {
    for (const hingeAtB of [false, true]) {
      const x: Opening = { ...o, hingeAtB };
      const f = openingFrame(app, x)!;
      const d = new DrawingBuilder('t');
      drawOpening2d(app, d, x, f);
      out.push(`${o.id} ${hingeAtB} 2d ${JSON.stringify(d.prims, (_k, v) => round(v))}`);
      const boxes: string[] = [];
      const ctx = {
        app,
        plan: store.data,
        store,
        add: (m: THREE.Object3D) => {
          const b = new THREE.Box3().setFromObject(m);
          boxes.push(JSON.stringify([b.min.toArray(), b.max.toArray()], (_k, v) => round(v)));
        },
        mat: () => new THREE.MeshStandardMaterial(),
        prism: () => null,
        addBlocker() {},
        addWalkSurface() {},
        addLight() {},
        elevation: () => 0,
        floorHoles: () => [],
      } as unknown as Build3DContext;
      buildOpening3d(ctx, x, f);
      out.push(`${o.id} ${hingeAtB} 3d ${boxes.sort().join(' ')}`);
    }
  }
  return out;
}

/** The first differences between the forms. */
function diffs(a: string[], b: string[]): string[] {
  const out: string[] = [];
  for (let i = 0; i < Math.max(a.length, b.length) && out.length < 4; i++) if (a[i] !== b[i]) out.push(`split ${a[i]?.slice(0, 300)}\nwhole ${b[i]?.slice(0, 300)}`);
  return out;
}

const openingKey = (s: PlanStore, id: string): string => {
  const o = s.opening(id);
  const w = o && s.wall(o.wallId);
  return o && w ? `${ptKey(pointOnWall(w, o.offset))} ${round(o.width)}x${round(o.height)}` : 'gone';
};

describe.each(Object.keys(FIXTURES))('library doors and windows near T-junctions: %s', (name) => {
  it('pocket doors slide into the wall only up to the next T-junction, in 2D and 3D', async () => {
    const { split, whole } = await bothForms(pockets(FIXTURES[name]), { registries: false });
    for (const level of whole.data.levels) {
      if (!whole.openingsOn(level.id).length) continue;
      expect(diffs(looks(split, level.id), looks(whole, level.id)), level.id).toEqual([]);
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
          editOpening(app, o.id, (x) => (x.width = v));
          const key = openingKey(store, o.id);
          store.undo();
          return key;
        });
      };
      expect(keys(whole), o.id).toEqual(keys(split));
    }
  });
});

// ---------------------------------------------------------------------------
// Focused plans

const P = (x: number, y: number) => ({ x, y });

/** The 3D boxes of an opening as built. */
function boxes3d(store: PlanStore, id: string): string[] {
  const app = fixtureApp(store);
  const o = store.opening(id)!;
  const out: string[] = [];
  const ctx = {
    app,
    plan: store.data,
    store,
    add: (m: THREE.Object3D) => {
      const b = new THREE.Box3().setFromObject(m);
      out.push(JSON.stringify([b.min.toArray(), b.max.toArray()], (_k, v) => round(v)));
    },
    mat: () => new THREE.MeshStandardMaterial(),
    prism: () => null,
    addBlocker() {},
    addWalkSurface() {},
    addLight() {},
    elevation: () => 0,
    floorHoles: () => [],
  } as unknown as Build3DContext;
  buildOpening3d(ctx, o, openingFrame(app, o)!);
  return out.sort();
}

describe('a pocket door beside a T-junction', () => {
  /** A 240" wall, a partition teeing into it at x = `tee`, and a fully open pocket door at x = 70 sliding toward the T. */
  const plan = (tee: number): PlanData => {
    const d = emptyPlan();
    const L = d.levels[0].id;
    addSplitWall(d, L, P(0, 0), P(240, 0), 6, 96);
    addSplitWall(d, L, P(tee, 0), P(tee, 120), 4.5, 96);
    // The same ids whatever `tee` is, so only the T tells the plans apart.
    d.walls.forEach((q, i) => (q.id = `w${i + 1}`));
    const w = d.walls.find((q) => q.a.x === 0 && q.a.y === 0)!;
    d.openings.push({ id: 'pocket', wallId: w.id, kind: 'door', style: 'door-pocket', offset: 70, width: 30, height: 80, sill: 0, hingeAtB: true, openPct: 100 } as Opening);
    return d;
  };
  const load = (d: PlanData): PlanStore => {
    const s = new PlanStore();
    s.load(d);
    return s;
  };

  it('is built anew when the T moves, though its own wall did not change', () => {
    const near = boxes3d(load(wholeForm(plan(100))), 'pocket');
    const far = boxes3d(load(wholeForm(plan(110))), 'pocket');
    expect(far).not.toEqual(near);
    expect(far).toEqual(boxes3d(load(plan(110)), 'pocket'));
  });
});

describe('a barn door on a raked wall beyond a T-junction', () => {
  it('keeps its track under the wall top where the stretch starts, as on the split piece', async () => {
    // The raked wall rises from 96" to 144"; the door at x = 150 is between the T's at x = 120 and 180 (top 120" there).
    const tall: PlanBuilder = () => {
      const d = FIXTURES.raked();
      const door = d.openings.find((o) => o.kind === 'door' && o.width === 30 && Math.abs(o.offset - 30) < 1e-6)!;
      Object.assign(door, { style: 'door-barn', height: 90 });
      return d;
    };
    const { split, whole } = await bothForms(tall, { registries: false });
    const door = (s: PlanStore): string => s.data.openings.find((o) => o.style === 'door-barn')!.id;
    expect(boxes3d(whole, door(whole))).toEqual(boxes3d(split, door(split)));
  });
});

// ---------------------------------------------------------------------------
// Make Mulled Unit across a T

/** A 240" wall with a partition teeing into it at x = 120 and a 24" window 8" either side of the T. */
function teeWindows(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  addSplitWall(d, L, P(0, 0), P(240, 0), 6, 96);
  addSplitWall(d, L, P(120, 0), P(120, 120), 4.5, 96);
  for (const x of [100, 140]) {
    const w = d.walls.find((q) => q.a.y === 0 && q.b.y === 0 && Math.min(q.a.x, q.b.x) < x && Math.max(q.a.x, q.b.x) > x)!;
    d.openings.push({ id: newId('o'), wallId: w.id, kind: 'window', offset: Math.abs(x - w.a.x), width: 24, height: 48, sill: 32 });
  }
  return d;
}

describe('Make Mulled Unit near a T-junction', () => {
  it('never joins doors and windows on either side of a T, whole or split', () => {
    const plan = teeWindows();
    const split = new PlanStore();
    split.load(plan);
    const whole = new PlanStore();
    whole.load(wholeForm(plan));
    expect(whole.data.walls.filter((w) => w.a.y === 0 && w.b.y === 0)).toHaveLength(1);
    const tool = editTools.get('dwl.makeMulled')!;
    for (const s of [split, whole]) {
      const refs = s.data.openings.map((o) => ({ type: 'opening', id: o.id }));
      expect(canMull(s.data.openings, s.data.walls)).toBe(false);
      expect(tool.enabled!(fixtureApp(s) as App, refs)).toBe(false);
      let unit: string | null = 'none';
      s.commit((d) => (unit = makeMulled(d, refs.map((r) => r.id))));
      expect(unit).toBeNull();
      expect(s.data.openings).toHaveLength(2);
    }
  });

  it('still joins two windows on one side of the T', () => {
    const plan = teeWindows();
    // Beside the window at x = 140, one at x = 176 (12" apart).
    const near = plan.openings[1];
    plan.openings.push({ id: newId('o'), wallId: near.wallId, kind: 'window', offset: near.offset + 36, width: 24, height: 48, sill: 32 });
    const whole = new PlanStore();
    whole.load(wholeForm(plan));
    const pair = whole.data.openings.slice(1);
    expect(canMull(pair, whole.data.walls)).toBe(true);
  });
});
