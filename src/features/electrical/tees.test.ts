// Auto Place Outlets / Lights with whole walls at T-junctions (Chief keeps a
// wall whole where another wall ends on its middle): the same devices as on
// the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { PlanStore } from '../../core/model';
import { bothForms, FIXTURES, ptKey } from '../../core/tee-fixtures';
import { planCeilingLights, planExteriorOutlets, planRoomOutlets, planSwitches, planVanityLights, roomEdges, type AutoSpot } from './autoplace';
import { autoFixtures, autoOpenings, autoRoom, autoWalls, exteriorWallsOf } from './collect';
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

describe('auto placed outlets, switches and lights with whole walls at T-junctions', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`gives the split form's devices: ${name}`, async () => {
      const { split, whole } = await forms(name);
      const want = devices(split);
      expect(want.some((d) => d.includes(' exterior '))).toBe(true);
      expect(devices(whole)).toEqual(want);
    });
  }
});
