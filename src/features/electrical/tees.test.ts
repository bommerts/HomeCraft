// Auto Place Outlets / Lights with whole walls at T-junctions (Chief keeps a
// wall whole where another wall ends on its middle): the same devices as on
// the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, type PlanData, type PlanStore } from '../../core/model';
import { bothForms, FIXTURES, ptKey } from '../../core/tee-fixtures';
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
  addWall(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 });
  addWall(d, 'L1', P(240, 0), P(240, 180), 6, 150);
  addWall(d, 'L1', P(240, 180), P(0, 180), 6, 150);
  addWall(d, 'L1', P(0, 180), P(0, 0), 6, 150);
  addWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 150);
  d.roomTags.push({ id: 'r1', levelId: 'L1', at: P(60, 90), name: 'West', type: 'living' }, { id: 'r2', levelId: 'L1', at: P(180, 90), name: 'East', type: 'bedroom' });
  return d;
}

describe('auto placed outlets, switches and lights with whole walls at T-junctions', () => {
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
