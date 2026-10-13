import { describe, expect, it, vi } from 'vitest';
import {
  addWall,
  addWallPieces,
  emptyPlan,
  PlanStore,
  registerHeavyKey,
  registerMigration,
  registerNormalizer,
  samplePlan,
  splitWall,
  type PlanData,
} from './model';
import { detectOuterBoundaries, polygonArea } from './geometry';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

/** A 240" x 180" four-wall room on L1. */
function box(d: PlanData): void {
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
}

describe('addWall', () => {
  it('does not duplicate a wall drawn over an existing one', () => {
    const d = emptyPlan();
    box(d);
    const pieces = addWallPieces(d, 'L1', P(0, 0), P(240, 0), 6, 96);
    expect(pieces).toHaveLength(0);
    expect(d.walls).toHaveLength(4);
  });

  it('adds only the part of a wall that is not already there', () => {
    const d = emptyPlan();
    box(d);
    // Extends the top wall 60" to the right: only the new 60" piece is added.
    const pieces = addWallPieces(d, 'L1', P(0, 0), P(300, 0), 6, 96);
    expect(pieces).toHaveLength(1);
    expect(pieces[0].a).toEqual(P(240, 0));
    expect(pieces[0].b).toEqual(P(300, 0));
  });

  it('splits crossed walls and breaks the new wall so rooms are divided', () => {
    const s = new PlanStore();
    const d = emptyPlan();
    box(d);
    s.load(d);
    expect(s.rooms('L1')).toHaveLength(1);
    // A wall from outside the left wall to outside the right wall, crossing both.
    s.commit((dd) => addWall(dd, 'L1', P(-48, 90), P(288, 90), 4, 96));
    expect(s.rooms('L1')).toHaveLength(2);
    // Left and right walls were split at the crossing.
    expect(s.data.walls.filter((w) => w.a.x === 0 && w.b.x === 0)).toHaveLength(2);
    expect(s.data.walls.filter((w) => w.a.x === 240 && w.b.x === 240)).toHaveLength(2);
  });

  it('keeps the new wall whole where other walls end on it, from either side (T-junctions, as Chief does)', () => {
    const d = emptyPlan();
    addWall(d, 'L1', P(120, 0), P(120, 100), 6, 96);
    addWall(d, 'L1', P(120, 200), P(120, 100), 6, 96);
    addWall(d, 'L1', P(60, 0), P(60, 100), 6, 96);
    const pieces = addWallPieces(d, 'L1', P(0, 100), P(240, 100), 6, 96);
    expect(pieces.map((w) => [w.a, w.b])).toEqual([[P(0, 100), P(240, 100)]]);
    expect(d.walls).toHaveLength(4);
  });

  it('keeps a wall whole where a new wall starts or ends on its middle, and rooms are still divided there', () => {
    const s = new PlanStore();
    const d = emptyPlan();
    box(d);
    s.load(d);
    s.commit((dd) => addWall(dd, 'L1', P(120, 0), P(120, 180), 4, 96));
    expect(s.data.walls).toHaveLength(5);
    expect(s.rooms('L1')).toHaveLength(2);
    for (const r of s.rooms('L1')) expect(r.area).toBeCloseTo(115 * 174, 6);
    // A Room Divider is no different.
    s.commit((dd) => addWall(dd, 'L1', P(0, 90), P(120, 90), 2, 96, { kind: 'divider' }));
    s.commit((dd) => addWall(dd, 'L1', P(60, 90), P(60, 180), 4, 96));
    expect(s.data.walls).toHaveLength(7);
    expect(s.rooms('L1')).toHaveLength(4);
  });

  it('builds the sample house with its walls whole where others tee into them', () => {
    const s = new PlanStore();
    s.load(samplePlan());
    expect(s.data.walls).toHaveLength(10);
    expect(s.rooms(s.data.levels[0].id)).toHaveLength(6);
  });

  it('removes exact duplicate walls on normalize and keeps their openings', () => {
    const s = new PlanStore();
    const d = emptyPlan();
    box(d);
    const w = d.walls[0];
    d.walls.push({ ...w, id: 'dup', a: { ...w.b }, b: { ...w.a } });
    d.openings.push({ id: 'o1', wallId: 'dup', kind: 'window', offset: 60, width: 36, height: 48, sill: 32 });
    s.load(d);
    expect(s.data.walls).toHaveLength(4);
    expect(s.data.openings[0].wallId).toBe(w.id);
    expect(s.data.openings[0].offset).toBeCloseTo(180);
  });
});

describe('material overrides', () => {
  it('splitWall copies painted faces to the new piece', () => {
    const d = emptyPlan();
    box(d);
    const w = d.walls[0];
    d.materials[`${w.id}:left`] = 'brick';
    const second = splitWall(d, w, P(100, 0))!;
    expect(d.materials[`${second.id}:left`]).toBe('brick');
  });
});

describe('footprints', () => {
  it('outlines the outside faces of the walls', () => {
    const d = emptyPlan();
    box(d);
    const [outline] = detectOuterBoundaries(d.walls);
    expect(Math.abs(polygonArea(outline))).toBeCloseTo(246 * 186, 3);
    const s = new PlanStore();
    s.load(d);
    expect(s.footprints('L1')).toHaveLength(1);
  });

  it('lists exterior walls but not interior ones', () => {
    const s = new PlanStore();
    s.load(samplePlan());
    const ext = s.exteriorWalls(s.data.levels[0].id);
    // Exterior walls are on x = 0 / 528 or y = 0 / 384 (44' x 32').
    expect(ext.length).toBeGreaterThan(0);
    expect(ext.every((w) => [w.a.x, w.b.x].every((x) => x === 0 || x === 528) || [w.a.y, w.b.y].every((y) => y === 0 || y === 384))).toBe(true);
  });
});

describe('PlanStore history', () => {
  it('keeps layer visibility and layer sets out of undo', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    s.commit((d) => addWall(d, 'L1', P(0, 0), P(120, 0), 6, 96));
    s.mutateWithoutHistory((d) => {
      d.layerSets[0].overrides.doors = false;
      d.layers3d.doors = false;
    });
    s.undo();
    expect(s.data.walls).toHaveLength(0);
    expect(s.data.layerSets[0].overrides.doors).toBe(false);
    expect(s.data.layers3d.doors).toBe(false);
  });

  it('keeps registered heavy keys out of undo', () => {
    registerHeavyKey('underlays');
    const s = new PlanStore();
    s.load(emptyPlan());
    s.commit((d) => (d.levels[0].name = 'Main'));
    s.mutateWithoutHistory((d) => ((d as unknown as { underlays: string[] }).underlays = ['big']));
    s.undo();
    expect(s.data.levels[0].name).toBe('Floor 1');
    expect((s.data as unknown as { underlays: string[] }).underlays).toEqual(['big']);
  });

  it('rolls back an edit that throws', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    expect(() =>
      s.commit((d) => {
        d.levels[0].name = 'Half done';
        throw new Error('boom');
      }),
    ).toThrow('boom');
    expect(s.data.levels[0].name).toBe('Floor 1');
    expect(s.canUndo).toBe(false);
  });

  it('ignores undo while a drag preview is open', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    s.commit((d) => (d.levels[0].name = 'A'));
    s.beginPreview();
    s.preview((d) => (d.levels[0].height = 100));
    s.undo();
    expect(s.data.levels[0].name).toBe('A');
    s.endPreview();
    s.undo();
    expect(s.data.levels[0].height).toBe(96);
    s.undo();
    expect(s.data.levels[0].name).toBe('Floor 1');
  });

  it('survives a throwing normalizer and migration', () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => {});
    let calls = 0;
    registerNormalizer(() => {
      calls += 1;
      throw new Error('bad normalizer');
    });
    registerMigration(() => {
      throw new Error('bad migration');
    });
    const s = new PlanStore();
    expect(() => s.load(emptyPlan())).not.toThrow();
    s.commit((d) => (d.levels[0].name = 'Still works'));
    expect(s.data.levels[0].name).toBe('Still works');
    expect(calls).toBeGreaterThan(0);
    quiet.mockRestore();
  });
});
