// Auto Place Outlets / Lights with whole walls at T-junctions (Chief keeps a
// wall whole where another wall ends on its middle): the same devices as on
// the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, type PlanData, type PlanStore } from '../../core/model';
import { addSplitWall, bothForms, FIXTURES, ptKey } from '../../core/tee-fixtures';
import { planCeilingLights, planExteriorOutlets, planRoomOutlets, planSwitches, planVanityLights, roomEdges, type AutoSpot } from './autoplace';
import { autoFixtures, autoOpenings, autoRoom, autoWalls, ceilingOf, exteriorWallsOf } from './collect';
import { electricalSettings } from './types';

const spot = (s: AutoSpot): string => `${s.catalogId} ${s.reason} ${ptKey(s.at)} ${ptKey(s.inward)} ${s.center}`;

/** Every device Auto Place would put on the living floors, by where it goes. */
function devices(s: PlanStore): string[] {
  const settings = electricalSettings(s.data.settings);
  const out: string[] = [];
  for (const level of s.data.levels.filter((l) => l.kind === 'floor')) {
    const walls = autoWalls(s, level.id);
    const openings = autoOpenings(s, level.id);
    const fixtures = autoFixtures(s, level.id);
    for (const room of s.rooms(level.id)) {
      const ar = autoRoom(s, room);
      const edges = roomEdges(ar, walls, openings, fixtures);
      out.push(...planRoomOutlets(ar, edges, settings).map(spot));
      out.push(...planSwitches(ar, edges, walls, settings).map(spot));
      out.push(...planVanityLights(ar, edges).map(spot));
      out.push(...planCeilingLights(ar).map((c) => `${c.catalogId} ceiling ${ptKey(c.at)} ${ar.ceiling}`));
    }
    out.push(...planExteriorOutlets(exteriorWallsOf(s, level.id, walls, openings), settings).map(spot));
  }
  return out.sort();
}

/**
 * Both forms of a fixture. In ell and garage a partly exterior wall has one
 * type (and thickness) over its whole length, by design: there every wall
 * gets the Interior type, so the geometry matches.
 */
async function forms(name: string): Promise<{ split: PlanStore; whole: PlanStore }> {
  const f = await bothForms(FIXTURES[name]);
  if (name === 'ell' || name === 'garage') for (const s of [f.split, f.whole]) s.commit((d) => d.walls.forEach((w) => (w.typeAuto = 'interior')));
  return f;
}

const P = (x: number, y: number): Vec2 => ({ x, y });

/** A box of 150" walls whose top wall is raked from 96" (x = 0) to 144" (x = 240), a wall teeing into it at x = 120. */
function rakedRooms(): PlanData {
  const d = emptyPlan();
  addSplitWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 });
  addSplitWall(d, 'L1', P(240, 0), P(240, 180), 6, 150);
  addSplitWall(d, 'L1', P(240, 180), P(0, 180), 6, 150);
  addSplitWall(d, 'L1', P(0, 180), P(0, 0), 6, 150);
  addSplitWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 150);
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: P(60, 90), name: 'West', type: 'living' }, { id: 'r2', levelId: 'L1', at: P(180, 90), name: 'East', type: 'bedroom' });
  return d;
}

/**
 * A 360" x 240" box cut into five rooms by partitions teeing into it and into
 * each other, with no doors or windows: every room's wall space runs all the
 * way around it.
 */
function doorlessRooms(): PlanData {
  const d = emptyPlan();
  for (const [a, b] of [
    [P(0, 0), P(360, 0)],
    [P(360, 0), P(360, 240)],
    [P(360, 240), P(0, 240)],
    [P(0, 240), P(0, 0)],
  ])
    addSplitWall(d, 'L1', a, b, 6, 96);
  addSplitWall(d, 'L1', P(72, 0), P(72, 240), 4.5, 96);
  addSplitWall(d, 'L1', P(180, 0), P(180, 240), 4.5, 96);
  addSplitWall(d, 'L1', P(0, 84), P(72, 84), 4.5, 96);
  addSplitWall(d, 'L1', P(180, 96), P(360, 96), 4.5, 96);
  for (const [x, y, name] of [
    [36, 42, 'A0'],
    [36, 160, 'B0'],
    [126, 120, 'M'],
    [270, 48, 'A2'],
    [270, 170, 'B2'],
  ] as const)
    d.roomTags.push({ id: name, levelId: 'L1', at: P(x, y), name, type: 'bedroom' });
  return d;
}

/**
 * An L whose back steps from y = 0 to y = 60 at x = 300, with a partition
 * teeing into the first back wall at x = 120: its stretch 120..300 and the
 * stepped back wall 300..480 are both 180" with no door, and in the split
 * form the piece 120..300 comes after the stepped wall in the plan.
 */
function steppedBack(): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(300, 0), P(300, 60), P(480, 60), P(480, 240), P(0, 240)];
  pts.forEach((p, i) => addSplitWall(d, 'L1', p, pts[(i + 1) % pts.length], 6, 96));
  addSplitWall(d, 'L1', P(120, 0), P(120, 240), 4.5, 96);
  return d;
}

describe('auto placed outlets, switches and lights with whole walls at T-junctions', () => {
  it('spaces outlets around a room without doors from the same corner in both forms', async () => {
    const { split, whole } = await bothForms(doorlessRooms);
    const want = devices(split);
    expect(want.filter((d) => d.includes(' wall ')).length).toBeGreaterThan(5);
    expect(devices(whole)).toEqual(want);
  });

  it('breaks a tie between equal exterior stretches by where they are, not by wall order', async () => {
    const { split, whole } = await bothForms(steppedBack);
    const want = devices(split).filter((d) => d.includes(' exterior '));
    expect(want).toHaveLength(2);
    expect(devices(whole).filter((d) => d.includes(' exterior '))).toEqual(want);
    // Whatever order the stretches come in.
    const settings = electricalSettings(whole.data.settings);
    const ext = exteriorWallsOf(whole, 'L1', autoWalls(whole, 'L1'), autoOpenings(whole, 'L1'));
    expect(planExteriorOutlets([...ext].reverse(), settings).map(spot)).toEqual(planExteriorOutlets(ext, settings).map(spot));
  });

  it('takes a room ceiling under a raked wall from where the room runs along it', async () => {
    const { split, whole } = await bothForms(rakedRooms);
    const ceilings = (s: PlanStore): Record<string, number> => Object.fromEntries(s.rooms('L1').map((r) => [r.tag!.id, ceilingOf(s, r)]));
    expect(ceilings(split)).toEqual({ r1: 96, r2: 120 });
    expect(ceilings(whole)).toEqual(ceilings(split));
  });

  for (const name of Object.keys(FIXTURES)) {
    it(`gives the split form's devices: ${name}`, async () => {
      const { split, whole } = await forms(name);
      const want = devices(split);
      expect(want.some((d) => d.includes(' exterior '))).toBe(true);
      expect(devices(whole)).toEqual(want);
    });
  }
});
