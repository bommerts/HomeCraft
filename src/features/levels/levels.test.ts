// Floor levels: Build New Floor / Insert New Floor (never below Floor 0),
// renumbering, Exchange With Floor Above/Below, Floor Defaults heights.

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import type { Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, restackLevels, type Level, type PlanData } from '../../core/model';
import { buildNewFloor, deleteFloor, exchangeFloors, floorNumber, insertBlocked, insertNewFloor, renumberFloors, setCeilingHeight, setFloorElevation } from './logic';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Floor 1 with a 20' x 15' box, and a foundation level below it like Build Foundation makes. */
function plan(): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, d.levels[0].height);
  const foundation: Level = { id: 'F0', name: 'Foundation', height: 30, floorThickness: 4, kind: 'basement', elevation: 0 };
  d.levels.unshift(foundation);
  for (let i = 0; i < 4; i++) addWall(d, 'F0', pts[i], pts[(i + 1) % 4], 8, 30, { kind: 'foundation', foundationAuto: true, footingWidth: 16 });
  restackLevels(d.levels);
  return d;
}

const names = (d: PlanData): string[] => d.levels.map((l) => l.name);

describe('Build New Floor', () => {
  it('adds a living floor on top, deriving its exterior walls from the floor below', () => {
    const d = plan();
    const ext = d.walls.filter((w) => w.levelId === 'L1');
    const l = buildNewFloor(d, { deriveFrom: 'L1' }, ext);
    expect(names(d)).toEqual(['Foundation', 'Floor 1', 'Floor 2']);
    expect(l.elevation).toBeCloseTo(d.levels[1].height + l.floorThickness, 6);
    const copies = d.walls.filter((w) => w.levelId === l.id);
    expect(copies.length).toBe(4);
    for (const w of copies) expect(w.height).toBe(l.height);
  });

  it('copies walls as ordinary walls of the upper floor (no pony split, foundation or raked top)', () => {
    const d = plan();
    const src = d.walls.filter((w) => w.levelId === 'F0');
    src[0].pony = { height: 30, lowerTypeId: 'x' };
    src[1].heightB = 50;
    const l = buildNewFloor(d, { deriveFrom: 'F0' }, src);
    for (const w of d.walls.filter((x) => x.levelId === l.id)) {
      expect(w.kind).toBeUndefined();
      expect(w.pony).toBeUndefined();
      expect(w.heightB).toBeUndefined();
      expect(w.foundationAuto).toBeUndefined();
      expect(w.footingWidth).toBeUndefined();
    }
  });

  it('makes a blank floor when not deriving', () => {
    const d = plan();
    const l = buildNewFloor(d, { deriveFrom: null });
    expect(d.walls.some((w) => w.levelId === l.id)).toBe(false);
  });
});

describe('Insert New Floor', () => {
  it('never inserts below the foundation (Floor 0)', () => {
    const d = plan();
    expect(insertBlocked(d, 'F0')).toMatch(/Build Foundation/);
    expect(insertNewFloor(d, 'F0', {})).toBeNull();
    expect(names(d)).toEqual(['Foundation', 'Floor 1']);
  });

  it('inserts a new Floor 1 above the foundation and renumbers the floors above', () => {
    const d = plan();
    const ext = d.walls.filter((w) => w.levelId === 'L1');
    const l = insertNewFloor(d, 'L1', { deriveFrom: 'L1' }, ext)!;
    expect(names(d)).toEqual(['Foundation', 'Floor 1', 'Floor 2']);
    expect(d.levels[1].id).toBe(l.id);
    expect(l.kind).toBe('floor');
    expect(l.elevation).toBe(0);
    // The old Floor 1 moved up a storey; the foundation stays at the bottom.
    const old = d.levels.find((x) => x.id === 'L1')!;
    expect(old.elevation).toBeCloseTo(l.height + old.floorThickness, 6);
    expect(d.levels[0].id).toBe('F0');
    expect(d.levels[0].elevation).toBeLessThan(0);
    expect(d.walls.filter((w) => w.levelId === l.id).length).toBe(4);
  });

  it('inserts between upper floors', () => {
    const d = plan();
    buildNewFloor(d, {});
    const f2 = d.levels[2].id;
    insertNewFloor(d, f2, {});
    expect(names(d)).toEqual(['Foundation', 'Floor 1', 'Floor 2', 'Floor 3']);
    expect(floorNumber(d, f2)).toBe(3);
    expect(floorNumber(d, 'F0')).toBe(0);
  });
});

describe('floor names and order', () => {
  it('renumbers only "Floor N" names', () => {
    const d = plan();
    buildNewFloor(d, {});
    buildNewFloor(d, { name: 'Loft' });
    d.levels[1].name = 'Floor 7';
    renumberFloors(d);
    expect(names(d)).toEqual(['Foundation', 'Floor 1', 'Floor 2', 'Loft']);
  });

  it('exchanges a floor with the floor above or below, never with the foundation', () => {
    const d = plan();
    const f2 = buildNewFloor(d, {});
    f2.height = 120;
    expect(exchangeFloors(d, 'L1', -1)).toBe(false);
    expect(exchangeFloors(d, 'L1', 1)).toBe(true);
    expect(d.levels.map((l) => l.id)).toEqual(['F0', f2.id, 'L1']);
    expect(d.levels[1].name).toBe('Floor 1');
    expect(d.levels[1].elevation).toBe(0);
    expect(d.levels[2].elevation).toBeCloseTo(120 + d.levels[2].floorThickness, 6);
  });

  it('offers Delete Current Floor only when the floor can go', async () => {
    await import('./index');
    const { commands } = await import('../../core/registry');
    const d = plan();
    const store = new PlanStore();
    store.load(d);
    let current = 'L1';
    const app = { store, level: () => store.data.levels.find((l) => l.id === current)! } as unknown as App;
    const enabled = (): boolean => !!commands.get('levels.delete')!.enabled!(app);
    // The foundation and Floor 1: the last living floor stays, the foundation can go.
    expect(enabled()).toBe(false);
    current = 'F0';
    expect(enabled()).toBe(true);
    store.commit((x) => void buildNewFloor(x, {}));
    current = 'L1';
    expect(enabled()).toBe(true);
  });

  it('shows the floor above next when a floor is deleted', () => {
    const d = plan();
    const f2 = buildNewFloor(d, {});
    expect(deleteFloor(d, 'L1')).toBe(f2.id);
    expect(names(d)).toEqual(['Foundation', 'Floor 1']);
  });
});

describe('Floor Defaults heights', () => {
  it('moves walls at the default height and every floor above with the ceiling', () => {
    const d = plan();
    const f2 = buildNewFloor(d, {});
    d.walls.push({ id: 'half', levelId: 'L1', a: P(10, 10), b: P(100, 10), thickness: 4, height: 36 });
    setCeilingHeight(d, 'L1', 120);
    expect(d.levels[1].height).toBe(120);
    for (const w of d.walls.filter((x) => x.levelId === 'L1' && x.id !== 'half')) expect(w.height).toBe(120);
    expect(d.walls.find((w) => w.id === 'half')!.height).toBe(36);
    expect(d.levels.find((l) => l.id === f2.id)!.elevation).toBeCloseTo(120 + f2.floorThickness, 6);
  });

  it("sets an upper floor's absolute floor height through the ceiling below", () => {
    const d = plan();
    const f2 = buildNewFloor(d, {});
    expect(setFloorElevation(d, f2.id, 130)).toBe(true);
    expect(d.levels.find((l) => l.id === f2.id)!.elevation).toBeCloseTo(130, 6);
    expect(d.levels[1].height).toBeCloseTo(130 - f2.floorThickness, 6);
    // Floor 1 is the datum.
    expect(setFloorElevation(d, 'L1', 20)).toBe(false);
  });

  it('keeps everything through a store commit', () => {
    const store = new PlanStore();
    store.load(plan());
    store.commit((d) => void insertNewFloor(d, 'L1', {}));
    expect(store.data.levels.map((l) => l.kind)).toEqual(['basement', 'floor', 'floor']);
    store.undo();
    expect(store.data.levels.length).toBe(2);
  });
});
