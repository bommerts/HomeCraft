// The Specification dialog's room preview with whole walls at T-junctions
// (Chief keeps a wall whole where another wall ends on its middle): the
// room's own doors and windows, as on the plan split at its T's
// (core/tee-fixtures.ts). Its walls are shown whole (one wall, one model).

import { describe, expect, it } from 'vitest';
import type { PlanStore } from '../model';
import { bothForms, FIXTURES, polyKey } from '../tee-fixtures';
import { previewKeysOf } from './spec-preview';

/** Per room (by outline: Deck tags are made per store): the doors and windows its preview shows. */
function roomOpenings(s: PlanStore): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const l of s.data.levels.filter((x) => x.kind === 'floor')) {
    for (const room of s.rooms(l.id)) {
      if (!room.tag) continue;
      out[polyKey(room.center, { collinear: false })] = [...previewKeysOf(s, [{ type: 'room', id: room.id }])].filter((k) => k.startsWith('opening:')).sort();
    }
  }
  return out;
}

describe('room preview with whole walls at T-junctions', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`shows the split form's doors and windows of each room: ${name}`, async () => {
      const { split, whole } = await bothForms(FIXTURES[name]);
      const want = roomOpenings(split);
      expect(Object.values(want).some((x) => x.length > 0)).toBe(true);
      expect(roomOpenings(whole)).toEqual(want);
    });
  }
});
