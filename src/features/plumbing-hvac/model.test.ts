import { describe, expect, it } from 'vitest';
import {
  cleanPoints,
  elbowPoints,
  findTees,
  length3D,
  makeRun,
  offsetPolyline,
  orthoLegs,
  orthoPoint,
  pipeOD,
  pipeSizeLabel,
  planLength,
  runBaseHeight,
  runElbows,
  runLabel,
  runPath3D,
  sanitizeRun,
  type MepRun,
} from './model';

const level = { elevation: 0, height: 96, floorThickness: 12 };

describe('sizes and labels', () => {
  it('writes trade sizes as fractions of an inch', () => {
    expect(pipeSizeLabel(0.5)).toBe('1/2"');
    expect(pipeSizeLabel(0.75)).toBe('3/4"');
    expect(pipeSizeLabel(1.25)).toBe('1-1/4"');
    expect(pipeSizeLabel(1.5)).toBe('1-1/2"');
    expect(pipeSizeLabel(3)).toBe('3"');
  });

  it('labels pipes and ducts the way plans do', () => {
    expect(runLabel(makeRun('a', 'L1', 'cold', [{ x: 0, y: 0 }, { x: 10, y: 0 }]))).toBe('3/4" CW');
    expect(runLabel(makeRun('b', 'L1', 'return-duct', [{ x: 0, y: 0 }, { x: 10, y: 0 }], { shape: 'rect', ductWidth: 14, ductHeight: 8 }))).toBe('14x8 RA');
    expect(runLabel(makeRun('c', 'L1', 'supply-duct', [{ x: 0, y: 0 }, { x: 10, y: 0 }]))).toBe('6" Ø SA');
  });

  it('uses iron pipe outside diameters for PVC and copper tube sizes for PEX', () => {
    expect(pipeOD(makeRun('a', 'L1', 'drain', [], { size: 3 }))).toBeCloseTo(3.5);
    expect(pipeOD(makeRun('a', 'L1', 'cold', [], { size: 0.75 }))).toBeCloseTo(0.875);
  });
});

describe('run length and fittings', () => {
  const L: MepRun = makeRun('r1', 'L1', 'cold', [
    { x: 0, y: 0 },
    { x: 120, y: 0 },
    { x: 120, y: 60 },
  ]);

  it('measures plan length and 3D length with risers', () => {
    expect(planLength(L.pts)).toBe(180);
    const run = { ...L, riseEnd: 18 };
    const base = runBaseHeight(run, level);
    expect(base).toBe(-6);
    const path = runPath3D(run, base, 0);
    expect(path).toHaveLength(4);
    expect(path[3]).toEqual({ x: 120, y: 18, z: 60 });
    expect(length3D(path)).toBeCloseTo(180 + 24);
  });

  it('puts runs in the joists, the ceiling or at a custom height', () => {
    expect(runBaseHeight({ elevation: 'joists' }, level)).toBe(-6);
    expect(runBaseHeight({ elevation: 'ceiling' }, level, { elevation: 108, height: 96, floorThickness: 10 })).toBe(101);
    expect(runBaseHeight({ elevation: 'ceiling' }, level, null, 12)).toBe(102);
    expect(runBaseHeight({ elevation: 'custom', z: 30 }, { ...level, elevation: 108 })).toBe(138);
  });

  it('lets drains fall along their length', () => {
    const drain = makeRun('d', 'L1', 'drain', [
      { x: 0, y: 0 },
      { x: 120, y: 0 },
    ]);
    expect(drain.slope).toBe(0.25);
    const path = runPath3D(drain, 0, 0);
    expect(path[1].y).toBeCloseTo(-2.5);
  });

  it('counts an elbow at each turn and each riser', () => {
    expect(runElbows(L)).toBe(1);
    expect(runElbows({ ...L, riseStart: 40, riseEnd: 18 })).toBe(3);
    const straight = makeRun('s', 'L1', 'hot', [
      { x: 0, y: 0 },
      { x: 50, y: 0 },
      { x: 100, y: 0 },
    ]);
    expect(runElbows(straight)).toBe(0);
    expect(elbowPoints(L.pts)).toEqual([{ x: 120, y: 0 }]);
  });

  it('finds tees where a branch ends on the middle of a main of the same system', () => {
    const main = makeRun('main', 'L1', 'cold', [
      { x: 0, y: 0 },
      { x: 200, y: 0 },
    ]);
    const branch = makeRun('br', 'L1', 'cold', [
      { x: 80, y: 0 },
      { x: 80, y: 60 },
    ]);
    const hot = makeRun('hot', 'L1', 'hot', [
      { x: 120, y: 0 },
      { x: 120, y: 60 },
    ]);
    const end = makeRun('end', 'L1', 'cold', [
      { x: 200, y: 0 },
      { x: 260, y: 0 },
    ]);
    const tees = findTees([main, branch, hot, end]);
    expect(tees).toEqual([{ runId: 'br', hostId: 'main', at: { x: 80, y: 0 } }]);
    // A branch that rises at its end into a fixture still tees at its other end.
    expect(findTees([main, { ...branch, riseEnd: 20 }])).toHaveLength(1);
  });
});

describe('orthogonal drawing', () => {
  it('snaps legs to the dominant axis with grid lengths', () => {
    expect(orthoPoint({ x: 0, y: 0 }, { x: 50, y: 10 })).toEqual({ x: 50, y: 0 });
    expect(orthoPoint({ x: 0, y: 0 }, { x: 50, y: 10 }, 12)).toEqual({ x: 48, y: 0 });
    expect(orthoPoint({ x: 10, y: 10 }, { x: 14, y: -40 }, 1)).toEqual({ x: 10, y: -40 });
  });

  it('adds an elbow to reach an unaligned point, continuing the current direction first', () => {
    expect(orthoLegs({ x: 0, y: 0 }, { x: 40, y: 0 })).toEqual([{ x: 40, y: 0 }]);
    expect(orthoLegs({ x: 0, y: 0 }, { x: 40, y: 10 })).toEqual([{ x: 40, y: 0 }, { x: 40, y: 10 }]);
    expect(orthoLegs({ x: 0, y: 0 }, { x: 40, y: 10 }, { x: 0, y: 1 })).toEqual([{ x: 0, y: 10 }, { x: 40, y: 10 }]);
  });

  it('cleans repeated and straight-through points but keeps reversals', () => {
    const pts = cleanPoints([
      { x: 0, y: 0 },
      { x: 0, y: 0 },
      { x: 50, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 50 },
      { x: 100, y: 20 },
    ]);
    expect(pts).toEqual([
      { x: 0, y: 0 },
      { x: 100, y: 0 },
      { x: 100, y: 50 },
      { x: 100, y: 20 },
    ]);
  });

  it('offsets a polyline with mitred corners (duct outlines)', () => {
    const pts = [
      { x: 0, y: 0 },
      { x: 10, y: 0 },
      { x: 10, y: 10 },
    ];
    const left = offsetPolyline(pts, 1);
    expect(left[0]).toEqual({ x: 0, y: 1 });
    expect(left[1].x).toBeCloseTo(9);
    expect(left[1].y).toBeCloseTo(1);
    expect(left[2].x).toBeCloseTo(9);
  });
});

describe('sanitizing', () => {
  it('drops runs on missing levels or with too few points, and fixes bad values', () => {
    const levels = new Set(['L1']);
    const ok = { ...makeRun('a', 'L1', 'cold', [{ x: 0, y: 0 }, { x: 10, y: 0 }]), size: -1, kind: 'bogus' } as unknown as MepRun;
    expect(sanitizeRun(ok, levels)).toBe(true);
    expect(ok.kind).toBe('cold');
    expect(ok.size).toBe(0.75);
    expect(sanitizeRun(makeRun('b', 'L9', 'cold', [{ x: 0, y: 0 }, { x: 10, y: 0 }]), levels)).toBe(false);
    expect(sanitizeRun(makeRun('c', 'L1', 'cold', [{ x: 0, y: 0 }, { x: 0, y: 0 }]), levels)).toBe(false);
    const duct = makeRun('d', 'L1', 'supply-duct', [{ x: 0, y: 0 }, { x: 10, y: 0 }], { shape: 'rect' });
    sanitizeRun(duct, levels);
    expect(duct.ductWidth).toBe(12);
    expect(duct.ductHeight).toBe(8);
  });
});
