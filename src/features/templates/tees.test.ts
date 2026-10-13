// Starter-plan doors on whole walls (Chief keeps a wall whole where another
// wall ends on its middle): hinged and swinging as on the walls split at
// their T's.

import { describe, expect, it } from 'vitest';
import { add, scale, type Vec2 } from '../../core/geometry';
import { pointOnWall, wallDir, type PlanData } from '../../core/model';
import { addSplitWall, ptKey } from '../../core/tee-fixtures';
import { Draft } from './builtins';

const P = (x: number, y: number): Vec2 => ({ x: x * 12, y: y * 12 });

/** Each door's hinge and swing side, in plan. */
function doors(d: PlanData): string[] {
  return d.openings
    .filter((o) => o.kind === 'door')
    .map((o) => {
      const w = d.walls.find((x) => x.id === o.wallId)!;
      const u = wallDir(w);
      const hinge = add(pointOnWall(w, o.offset), scale(u, ((o.hingeAtB ? 1 : -1) * o.width) / 2));
      const swing = scale({ x: -u.y, y: u.x }, o.swingRight ? -1 : 1);
      return `${ptKey(hinge)} ${ptKey(swing)}`;
    })
    .sort();
}

/**
 * The Two-Story Starter's first floor with its doors, its walls whole at the
 * T's (as the starter plans draw them) or split there (as older plans have them).
 */
function floor(whole: boolean): PlanData {
  const t = new Draft();
  const f = t.first;
  const s = t.d.settings;
  const wall = (a: Vec2, b: Vec2, exterior = false): void => {
    if (whole) t.wall(f, a, b, exterior);
    else addSplitWall(t.d, f.id, a, b, exterior ? s.exteriorWallThickness : s.interiorWallThickness, f.height);
  };
  const W = 36;
  const D = 28;
  const box = [P(0, 0), P(W, 0), P(W, D), P(0, D)];
  box.forEach((p, i) => wall(p, box[(i + 1) % box.length], true));
  wall(P(22, 0), P(22, D));
  wall(P(0, 13), P(22, 13));
  wall(P(22, 10), P(W, 10));
  wall(P(30, 10), P(30, D));
  wall(P(30, 17), P(W, 17));
  t.door(f, P(26, D), 36, P(26, 20), P(23, D));
  t.door(f, P(26, 10), 32, P(26, 5), P(23, 10));
  t.door(f, P(30, 13.5), 28, P(33, 13.5), P(30, 11));
  t.door(f, P(30, 22.5), 30, P(33, 22.5), P(30, 18));
  return t.d;
}

describe('starter plan doors on whole walls', () => {
  it('hinge toward the point given, as on the split walls', () => {
    const split = floor(false);
    const whole = floor(true);
    expect(whole.walls.length).toBeLessThan(split.walls.length);
    expect(doors(whole)).toEqual(doors(split));
  });
});
