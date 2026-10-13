// Whole walls at T-junctions: this feature's estimates are the same for a
// plan whose walls are split where other walls tee into them and for the same
// plan with those walls whole, as Chief keeps them (core/tee-fixtures.ts).
// Compared by room and by where faces run, never by wall id.

import { describe, expect, it } from 'vitest';
import '../../core/materials';
import '../walls/index';
import '../rooms/index';
import '../openings/index';
import { add, dist, norm, perp, scale, sub } from '../../core/geometry';
import { emptyPlan, PlanStore } from '../../core/model';
import { registerEstimator } from '../../core/registry';
import { addSplitWall, bothForms, ellPlan, FIXTURES, fixtureApp, joinSegments, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import { roomFaceKeys } from '../rooms/faces';
import { collectLines } from './collect';
import { ceilingLines, flooringLines, objectLines, OWN_ESTIMATORS, paintLines, wallFaces, type WallFace } from './takeoff';

for (const [id, fn] of [
  [OWN_ESTIMATORS.flooring, flooringLines],
  [OWN_ESTIMATORS.paint, paintLines],
  [OWN_ESTIMATORS.ceilings, ceilingLines],
  [OWN_ESTIMATORS.objects, objectLines],
] as const) {
  registerEstimator({ id, estimate: fn });
}

// Drywall sheets on both faces of every wall, measured along its joined outline as wall types measure their layers.
registerEstimator({
  id: 'test-drywall',
  estimate: (app) => {
    let sf = 0;
    for (const level of app.store.data.levels) {
      const outlines = app.store.outlines(level.id);
      for (const w of app.store.wallsOn(level.id)) {
        const o = outlines.get(w.id);
        if (o) sf += ((dist(o.aLeft, o.bLeft) + dist(o.aRight, o.bRight)) * w.height) / 144;
      }
    }
    return sf > 0 ? [{ category: 'Wallboard', item: 'Drywall sheets', code: 'test-drywall', qty: Math.ceil((sf * 1.1) / 32), unit: 'ea' }] : [];
  },
});

/** Quantities summed per key. */
function totals<T>(items: T[], key: (x: T) => string, qty: (x: T) => number): Record<string, number> {
  const out: Record<string, number> = {};
  for (const x of items) out[key(x)] = (out[key(x)] ?? 0) + qty(x);
  return out;
}

function expectSame(split: Record<string, number>, whole: Record<string, number>, digits = 6): void {
  expect(Object.keys(whole).sort()).toEqual(Object.keys(split).sort());
  for (const k of Object.keys(split)) expect(whole[k], k).toBeCloseTo(split[k], digits);
}

/** Where a face runs, on the wall's face it measures. */
function faceLine(f: WallFace): { a: { x: number; y: number }; b: { x: number; y: number } } {
  const w = f.wall;
  const u = norm(sub(w.b, w.a));
  const off = scale(perp(u), (f.side === 'left' ? 1 : -1) * (w.thickness / 2));
  return { a: add(add(w.a, scale(u, f.s0)), off), b: add(add(w.a, scale(u, f.s1)), off) };
}

const faceKey = (f: WallFace): string => `${f.room?.id ?? 'outside'}|${f.exterior ? 'ext' : 'int'}|${f.material}`;

/** Faces per room: their area and where they run (joined, so a face cut at a T reads as one). */
function facesOf(s: PlanStore): { area: Record<string, number>; lines: Record<string, string[]> } {
  const faces = wallFaces(fixtureApp(s));
  const lines: Record<string, string[]> = {};
  for (const k of new Set(faces.map(faceKey))) lines[k] = sortedKeys(joinSegments(faces.filter((f) => faceKey(f) === k).map(faceLine)));
  return { area: totals(faces, faceKey, (f) => f.area), lines };
}

const byCode = (lines: { code: string; roomId?: string; qty: number }[]): Record<string, number> => totals(lines, (l) => `${l.code}|${l.roomId ?? ''}`, (l) => l.qty);

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

describe('estimates of whole walls at T-junctions', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`measures the same wall faces in each room (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      const a = facesOf(split);
      const b = facesOf(whole);
      expectSame(a.area, b.area);
      expect(b.lines).toEqual(a.lines);
    });

    it(`lists the same paint, flooring and ceilings, plan-wide and per room with the wallboard facing it (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const fn of [paintLines, flooringLines, ceilingLines]) expectSame(byCode(fn(fixtureApp(split))), byCode(fn(fixtureApp(whole))));
      for (const room of split.allRooms()) {
        const list = (s: PlanStore): Record<string, number> => byCode(collectLines(fixtureApp(s), { kind: 'room', roomId: room.id }).lines);
        const a = list(split);
        expect(Object.keys(a).some((k) => k.startsWith('test-drywall'))).toBe(true);
        expectSame(a, list(whole));
      }
    });
  }

  it('measures the same faces and paint per room where walls tee in at a slant', () => {
    // A box with a wall across its lower right corner at 45 degrees and one across its upper left corner at about 27 degrees to the top wall.
    const plan = emptyPlan();
    const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
    for (let i = 0; i < 4; i++) addSplitWall(plan, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    addSplitWall(plan, 'L1', P(100, 0), P(240, 140), 4.5, 96);
    addSplitWall(plan, 'L1', P(0, 120), P(120, 180), 4.5, 96);
    const [split, whole] = [plan, wholeForm(plan)].map((d) => {
      const s = new PlanStore();
      s.load(d);
      return s;
    });
    expect(whole.data.walls.length).toBeLessThan(split.data.walls.length);
    const a = facesOf(split);
    const b = facesOf(whole);
    expectSame(a.area, b.area);
    expect(b.lines).toEqual(a.lines);
    expectSame(byCode(paintLines(fixtureApp(split))), byCode(paintLines(fixtureApp(whole))));
    for (const room of split.allRooms()) {
      const list = (s: PlanStore): Record<string, number> => byCode(collectLines(fixtureApp(s), { kind: 'room', roomId: room.id }).lines);
      expectSame(list(split), list(whole));
    }
  });

  it('paints only the part of a shared wall that faces the painted room', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    for (const s of [split, whole]) {
      // Bedroom 2 (r3) shares the box's right wall with the wing's bedroom and the kitchen.
      const room = s.room('r3')!;
      const keys = roomFaceKeys(s, room);
      s.commit((d) => {
        for (const k of keys) d.materials[k] = 'paint-sage';
      });
    }
    // The whole right wall gets a section for the bedroom; the pieces their own sides.
    expect(Object.keys(whole.data.materials).some((k) => k.includes('@r3'))).toBe(true);
    expect(Object.keys(split.data.materials).some((k) => k.includes('@'))).toBe(false);
    const paint = (s: PlanStore): Record<string, number> => byCode(paintLines(fixtureApp(s)));
    expectSame(paint(split), paint(whole));
    expect(Object.keys(paint(whole)).filter((k) => k.startsWith('paint/interior/paint-sage')).map((k) => k.split('|')[1])).toEqual(['r3']);
    expectSame(facesOf(split).area, facesOf(whole).area);
  });
});
