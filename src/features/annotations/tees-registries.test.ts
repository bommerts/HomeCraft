// Auto Exterior and Auto Room Dimensions on whole walls at T-junctions with
// every feature loaded (wall types, decks, foundations...), as the app opens
// each fixture: the same rows on every floor for a plan split at its T's and
// for the same plan with those walls whole (tees.test.ts runs core only).

import { describe, expect, it } from 'vitest';
import { dot, perp } from '../../core/geometry';
import type { PlanStore } from '../../core/model';
import { bothForms, FIXTURES, ptKey } from '../../core/tee-fixtures';
import type { NewDimension } from './autodims';
import { measureAxis } from './dimgeom';
import { exteriorDimsFor, roomDimsFor } from './dim-tools';

const r2 = (x: number): string => (Math.round(x * 100) / 100 + 0).toFixed(2);

/**
 * A dimension by where it is: kind, line, points (with the kind of anchor
 * locating each) and the room's label point (deck room tags get new ids in
 * each form).
 */
function dimKey(dim: NewDimension): string {
  const pts = [dim.a, ...(dim.mid ?? []), dim.b];
  const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
  const marks = pts.map((p, i) => `${ptKey(p)}${dim.anchors?.[i] ? `:${dim.anchors[i]!.k}` : ''}`);
  return `${dim.kind}|${dim.dir ?? ''}|${r2(dot(dim.a, perp(u)) + dim.offset)}|${marks.join(' ')}|${dim.autoAt ? ptKey(dim.autoAt) : ''}|${dim.textPos ?? ''}`;
}

/** The fixture's own floors (generated levels such as the Foundation are made per form). */
const floorsOf = (split: PlanStore, whole: PlanStore): string[] => split.data.levels.filter((l) => whole.level(l.id) && split.wallsOn(l.id).length).map((l) => l.id);

describe('auto dimensions on whole walls, every feature loaded', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`${name}: the same rows on every floor`, async () => {
      const { split, whole } = await bothForms(builder);
      for (const levelId of floorsOf(split, whole)) {
        expect(exteriorDimsFor(whole.data, levelId).map(dimKey).sort(), levelId).toEqual(exteriorDimsFor(split.data, levelId).map(dimKey).sort());
        // In ell and garage a partly exterior wall has one Wall Type over its whole length (as in Chief), thicker
        // beside the wing or garage than the split pieces there, so the rooms there are smaller.
        if (name === 'ell' || name === 'garage') continue;
        expect(roomDimsFor(whole.data, levelId, null).map(dimKey).sort(), levelId).toEqual(roomDimsFor(split.data, levelId, null).map(dimKey).sort());
      }
    });
  }
});
