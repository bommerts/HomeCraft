// PlanStore history (Maximum Undos, Action History labels and jumps), changed
// keys for views, id lookups, T-junctions that follow their wall, and the
// collinear-wall merge.

import { describe, expect, it } from 'vitest';
import {
  emptyPlan,
  mergeCollinearWalls,
  migrationSourceVersion,
  PlanStore,
  registerMigration,
  registerWallMergeHook,
  samplePlan,
  type PlanData,
  type Wall,
} from './model';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });
const wall = (id: string, a: { x: number; y: number }, b: { x: number; y: number }, extra: Partial<Wall> = {}): Wall => ({
  id,
  levelId: 'L1',
  a,
  b,
  thickness: 6,
  height: 96,
  ...extra,
});

describe('Maximum Undos and the Action History', () => {
  it('keeps at most maxUndos steps (Chief default 50)', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    expect(s.maxUndos).toBe(50);
    s.maxUndos = 3;
    for (let i = 0; i < 6; i++) s.commit((d) => (d.levels[0].name = `F${i}`));
    expect(s.history().undo).toHaveLength(3);
    s.undo();
    s.undo();
    s.undo();
    s.undo(); // nothing left
    expect(s.data.levels[0].name).toBe('F2');
  });

  it('records nothing with Undo turned off', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    s.undoEnabled = false;
    s.commit((d) => (d.levels[0].name = 'A'));
    expect(s.canUndo).toBe(false);
  });

  it('labels steps and jumps to any point in the history', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    s.labelProvider = () => 'Tool';
    s.commit((d) => (d.levels[0].name = 'A'), 'Rename');
    s.commit((d) => (d.levels[0].height = 100));
    s.withLabel('Move', () => s.commit((d) => (d.levels[0].height = 110)));
    expect(s.history().undo.map((e) => e.label)).toEqual(['Rename', 'Tool', 'Move']);
    s.goToHistory(1);
    expect(s.data.levels[0].name).toBe('A');
    expect(s.data.levels[0].height).toBe(96);
    expect(s.history().redo.map((e) => e.label)).toEqual(['Tool', 'Move']);
    s.goToHistory(3);
    expect(s.data.levels[0].height).toBe(110);
    s.goToHistory(0);
    expect(s.data.levels[0].name).toBe('Floor 1');
    s.redo();
    expect(s.data.levels[0].name).toBe('A');
  });
});

describe('changed keys', () => {
  it('names the plan keys each change touched', () => {
    const s = new PlanStore();
    s.load(samplePlan());
    const r0 = s.revision;
    expect(s.changedKeysSince(r0 - 1)).toBe('all');
    s.commit((d) => ((d as unknown as { dimensions: unknown[] }).dimensions = [{ id: 'd1' }]));
    expect([...(s.changedKeysSince(r0) as Set<string>)]).toEqual(['dimensions']);
    const r1 = s.revision;
    s.beginPreview();
    s.preview((d) => (d.objects = [...d.objects]));
    s.preview((d) => (d.walls[0].height += 1));
    expect([...(s.changedKeysSince(r1) as Set<string>)]).toEqual(['walls']);
    s.endPreview();
    s.undo();
    expect(s.changedKeysSince(r1)).toEqual(new Set(['walls']));
    s.mutateWithoutHistory((d) => (d.layers3d.walls = false), ['layers3d']);
    expect(s.changedKeysSince(r1)).toEqual(new Set(['walls', 'layers3d']));
    s.mutateWithoutHistory(() => {});
    expect(s.changedKeysSince(r1)).toBe('all');
  });
});

describe('id lookups', () => {
  it('find items after in-place edits', () => {
    const s = new PlanStore();
    s.load(samplePlan());
    const w = s.data.walls[3];
    expect(s.wall(w.id)).toBe(w);
    // Replaced in place (same length) and reordered.
    const copy = { ...w, id: 'swapped' };
    s.data.walls[3] = copy;
    expect(s.wall('swapped')).toBe(copy);
    expect(s.wall(w.id)).toBeUndefined();
    s.data.walls.reverse();
    expect(s.wall('swapped')).toBe(copy);
    s.data.walls.push(w);
    expect(s.wall(w.id)).toBe(w);
  });
});

describe('T-junctions', () => {
  /** A box with an interior wall ending on the middle of the top and bottom walls, which are not split. */
  function tee(): PlanData {
    const d = emptyPlan();
    d.walls = [
      wall('top', P(0, 0), P(240, 0)),
      wall('right', P(240, 0), P(240, 120)),
      wall('bottom', P(240, 120), P(0, 120)),
      wall('left', P(0, 120), P(0, 0)),
      wall('mid', P(120, 0), P(120, 120), { thickness: 4 }),
    ];
    return d;
  }

  it('finds the rooms of walls that meet without being split', () => {
    const s = new PlanStore();
    s.load(tee());
    expect(s.rooms('L1')).toHaveLength(2);
  });

  it('keeps T-joined walls attached when the wall they meet moves', () => {
    const s = new PlanStore();
    s.load(tee());
    // Move the top wall up 24": the corners move with it (as the walls feature does) and the T follows.
    s.commit((d) => {
      for (const w of d.walls) {
        if (w.id === 'top') {
          w.a.y -= 24;
          w.b.y -= 24;
        }
        if (w.id === 'right') w.a.y -= 24;
        if (w.id === 'left') w.b.y -= 24;
      }
    });
    expect(s.wall('mid')!.a).toEqual(P(120, -24));
    expect(s.rooms('L1')).toHaveLength(2);
    // A drag preview follows too, step by step.
    s.beginPreview();
    for (let i = 1; i <= 3; i++) {
      s.preview((d) => {
        const b = d.walls.find((w) => w.id === 'bottom')!;
        b.a.y += 4;
        b.b.y += 4;
      });
    }
    s.endPreview();
    expect(s.wall('mid')!.b).toEqual(P(120, 132));
  });

  it('leaves a stem the edit moved itself', () => {
    const s = new PlanStore();
    s.load(tee());
    s.commit((d) => {
      const t = d.walls.find((w) => w.id === 'top')!;
      t.a.y -= 12;
      t.b.y -= 12;
      d.walls.find((w) => w.id === 'mid')!.a = P(100, 0);
    });
    expect(s.wall('mid')!.a).toEqual(P(100, 0));
  });
});

describe('mergeCollinearWalls', () => {
  it('merges identical collinear pieces through a T, moving openings and keeping one id', () => {
    const d = emptyPlan();
    d.walls = [wall('t1', P(0, 0), P(120, 0)), wall('t2', P(120, 0), P(240, 0)), wall('stem', P(120, 0), P(120, 100))];
    d.openings = [{ id: 'o1', wallId: 't2', kind: 'window', offset: 60, width: 36, height: 48, sill: 32 }];
    d.materials = { 't1:left': 'brick', 't2:left': 'brick' };
    const seen: string[] = [];
    registerWallMergeHook((_d, m) => seen.push(`${m.droppedId}->${m.kept.id}@${m.shift}`));
    mergeCollinearWalls(d);
    expect(d.walls.map((w) => w.id)).toEqual(['t1', 'stem']);
    expect(d.walls[0].b).toEqual(P(240, 0));
    expect(d.openings[0]).toMatchObject({ wallId: 't1', offset: 180 });
    expect(d.materials).toEqual({ 't1:left': 'brick' });
    expect(seen).toEqual(['t2->t1@120']);
  });

  it('keeps pieces apart at crossings and when they differ', () => {
    const d = emptyPlan();
    d.walls = [
      wall('a1', P(0, 0), P(120, 0)),
      wall('a2', P(120, 0), P(240, 0)),
      wall('up', P(120, 0), P(120, -100)),
      wall('down', P(120, 0), P(120, 100)),
      wall('b1', P(0, 200), P(120, 200)),
      wall('b2', P(120, 200), P(240, 200), { height: 120 }),
      wall('c1', P(0, 300), P(120, 300)),
      wall('c2', P(240, 300), P(120, 300)),
    ];
    d.materials = {};
    mergeCollinearWalls(d);
    expect(d.walls).toHaveLength(8);
  });
});

describe('loading older files', () => {
  it('tells migrations and the app which format version is being converted', () => {
    const seen: (number | null)[] = [];
    registerMigration(() => {
      seen.push(migrationSourceVersion());
    });
    const s = new PlanStore();
    s.load({ version: 1, walls: [{ id: 'w1', a: { x: 0, y: 0 }, b: { x: 120, y: 0 }, thickness: 6, height: 96 }] });
    expect(seen.at(-1)).toBe(1);
    expect(s.loadedVersion).toBe(1);
    s.load(emptyPlan());
    expect(seen.at(-1)).toBe(2);
    expect(s.loadedVersion).toBe(2);
    expect(migrationSourceVersion()).toBeNull();
  });
});
