// CAD to Walls reports the walls it made, not the CAD lines: lines meeting at
// T-junctions make whole walls, as wall drawing does (Chief keeps a wall
// whole at a T), and a line along a wall already drawn makes none. The count
// also holds for walls split at their T's (as older plans have them).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { addWallPieces, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { addSplitWall, joinSegments, sortedKeys } from '../../core/tee-fixtures';
import { newWalls } from './walls-dialog';

const P = (x: number, y: number): Vec2 => ({ x, y });
const length = (ws: { a: Vec2; b: Vec2 }[]): number => ws.reduce((t, w) => t + Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y), 0);

describe('CAD to Walls', () => {
  it('counts the walls made, whole at the T-junctions or split there', () => {
    // A box over a wall already there, and a line teeing into the middle of its top and bottom.
    const lines = [
      { a: P(0, 0), b: P(240, 0), thickness: 6 },
      { a: P(240, 0), b: P(240, 180), thickness: 6 },
      { a: P(240, 180), b: P(0, 180), thickness: 6 },
      { a: P(0, 180), b: P(0, 0), thickness: 6 },
      { a: P(120, 0), b: P(120, 180), thickness: 4.5 },
    ];
    const made = (add: (d: PlanData, a: Vec2, b: Vec2, thickness: number) => void): { a: Vec2; b: Vec2 }[] => {
      const s = new PlanStore();
      const d0 = emptyPlan();
      add(d0, P(0, 0), P(240, 0), 6);
      s.load(d0);
      const before = s.wallsOn('L1').map((w) => ({ id: w.id, a: { ...w.a }, b: { ...w.b } }));
      s.commit((d) => {
        for (const w of lines) add(d, w.a, w.b, w.thickness);
      });
      return newWalls(before, s.wallsOn('L1'));
    };
    // As the walls dialog adds them (addWallPieces): the walls teed into stay whole.
    const whole = made((d, a, b, t) => void addWallPieces(d, 'L1', a, b, t, 96));
    const split = made((d, a, b, t) => void addSplitWall(d, 'L1', a, b, t, 96));
    // Not the five lines: the line along the wall already there makes none; the bottom is cut at the T, or not.
    expect(whole.length).toBe(4);
    expect(split.length).toBe(5);
    expect(sortedKeys(joinSegments(whole))).toEqual(sortedKeys(joinSegments(split)));
    expect(length(whole)).toBeCloseTo(180 + 240 + 180 + 180, 6);
  });
});
