// CAD to Walls reports the walls it made, not the CAD lines: lines meeting at
// T-junctions make walls whole or split as wall drawing does (Chief keeps a
// wall whole at a T), and a line along a wall already drawn makes none.

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { addWall, addWallPieces, emptyPlan, PlanStore } from '../../core/model';
import { joinSegments, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import { newWalls } from './walls-dialog';

const P = (x: number, y: number): Vec2 => ({ x, y });
const length = (ws: { a: Vec2; b: Vec2 }[]): number => ws.reduce((t, w) => t + Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y), 0);

describe('CAD to Walls', () => {
  it('counts the walls made, split or whole at the T-junctions', () => {
    const s = new PlanStore();
    const d0 = emptyPlan();
    addWall(d0, 'L1', P(0, 0), P(240, 0), 6, 96);
    s.load(d0);
    // A box over the wall already there, and a line teeing into the middle of its top and bottom.
    const lines = [
      { a: P(0, 0), b: P(240, 0), thickness: 6 },
      { a: P(240, 0), b: P(240, 180), thickness: 6 },
      { a: P(240, 180), b: P(0, 180), thickness: 6 },
      { a: P(0, 180), b: P(0, 0), thickness: 6 },
      { a: P(120, 0), b: P(120, 180), thickness: 4.5 },
    ];
    const before = s.wallsOn('L1').map((w) => ({ id: w.id, a: { ...w.a }, b: { ...w.b } }));
    s.commit((d) => {
      for (const w of lines) addWallPieces(d, 'L1', w.a, w.b, w.thickness, 96);
    });
    const split = newWalls(before, s.wallsOn('L1'));
    const whole = newWalls(
      before,
      wholeForm(s.data).walls.filter((w) => w.levelId === 'L1'),
    );
    // Not the five lines: the line along the wall already there makes none; the bottom is cut at the T, or not.
    expect(split.length).toBe(5);
    expect(whole.length).toBe(4);
    expect(sortedKeys(joinSegments(whole))).toEqual(sortedKeys(joinSegments(split)));
    expect(length(split)).toBeCloseTo(180 + 240 + 180 + 180, 6);
  });
});
