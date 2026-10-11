import { describe, expect, it } from 'vitest';
import { addLevel, emptyPlan, migrate, PlanStore, restackLevels, samplePlan, type Level } from './model';

/** A plan as saved by version 0.1 (v1 format: no levels, no levelIds). */
function v1Plan(): unknown {
  return {
    version: 1,
    walls: [
      { id: 'w1', a: { x: 0, y: 0 }, b: { x: 240, y: 0 }, thickness: 6, height: 96 },
      { id: 'w2', a: { x: 240, y: 0 }, b: { x: 240, y: 180 }, thickness: 6, height: 96 },
      { id: 'w3', a: { x: 240, y: 180 }, b: { x: 0, y: 180 }, thickness: 6, height: 96 },
      { id: 'w4', a: { x: 0, y: 180 }, b: { x: 0, y: 0 }, thickness: 6, height: 96 },
    ],
    openings: [
      { id: 'o1', wallId: 'w1', kind: 'door', offset: 60, width: 36, height: 80, sill: 0, hingeAtB: true },
      { id: 'o2', wallId: 'w3', kind: 'window', offset: 120, width: 48, height: 48, sill: 32 },
    ],
  };
}

describe('migrate', () => {
  it('turns a v1 plan into v2 with a level for every wall', () => {
    const d = migrate(v1Plan());
    expect(d.version).toBe(2);
    expect(d.levels).toHaveLength(1);
    expect(d.levels[0]).toMatchObject({ kind: 'floor', elevation: 0 });
    const L = d.levels[0].id;
    expect(d.walls.every((w) => w.levelId === L)).toBe(true);
    expect(d.openings).toHaveLength(2);
    expect(d.openings[0]).toMatchObject({ kind: 'door', hingeAtB: true });
    expect(d.roomTags).toEqual([]);
    expect(d.objects).toEqual([]);
    expect(d.layerSets.length).toBeGreaterThan(0);
    expect(d.layerSets.some((s) => s.id === d.activeLayerSet)).toBe(true);
  });

  it('keeps unknown keys so feature data survives', () => {
    const raw = { ...(v1Plan() as object), stairs: [{ id: 's1' }] };
    const d = migrate(raw) as unknown as { stairs: unknown[] };
    expect(d.stairs).toEqual([{ id: 's1' }]);
  });

  it('rejects things that are not plans', () => {
    expect(() => migrate({ hello: 1 })).toThrow();
    expect(() => migrate({ version: 99, walls: [] })).toThrow();
  });

  it('loads into a store and finds the room', () => {
    const s = new PlanStore();
    s.load(v1Plan());
    const L = s.data.levels[0].id;
    expect(s.rooms(L)).toHaveLength(1);
    // 240 x 180 centerline, inset by 3" all round -> 234 x 174
    expect(s.rooms(L)[0].area).toBeCloseTo(234 * 174, 3);
  });

  it('round-trips the sample plan', () => {
    const d = samplePlan();
    const again = migrate(JSON.parse(JSON.stringify(d)));
    expect(again.walls).toHaveLength(d.walls.length);
    expect(again.roomTags).toHaveLength(6);
  });
});

describe('restackLevels', () => {
  it('stacks a basement and two floors around elevation 0', () => {
    const lv = (id: string, kind: Level['kind'], height: number, floorThickness: number): Level => ({ id, name: id, kind, height, floorThickness, elevation: 123 });
    const levels = [lv('B', 'basement', 96, 10), lv('F1', 'floor', 108, 12), lv('F2', 'floor', 96, 14)];
    restackLevels(levels);
    expect(levels[1].elevation).toBe(0);
    // Floor 2 sits on Floor 1's ceiling plus its own floor structure.
    expect(levels[2].elevation).toBe(108 + 14);
    // The basement's ceiling is under Floor 1's floor structure.
    expect(levels[0].elevation).toBe(-12 - 96);
  });

  it('addLevel puts new floors on top and basements underneath', () => {
    const d = emptyPlan();
    const up = addLevel(d, 'above');
    const down = addLevel(d, 'below');
    expect(d.levels.map((l) => l.id)).toEqual([down.id, 'L1', up.id]);
    expect(d.levels.find((l) => l.id === 'L1')!.elevation).toBe(0);
    expect(up.elevation).toBe(d.settings.ceilingHeight + d.settings.floorThickness);
    expect(down.kind).toBe('basement');
    expect(down.elevation).toBeLessThan(0);
  });
});

describe('PlanStore', () => {
  it('undoes and redoes commits', () => {
    const s = new PlanStore();
    s.load(emptyPlan());
    s.commit((d) => d.levels[0].name = 'Main');
    expect(s.data.levels[0].name).toBe('Main');
    s.undo();
    expect(s.data.levels[0].name).toBe('Floor 1');
    s.redo();
    expect(s.data.levels[0].name).toBe('Main');
  });
});
