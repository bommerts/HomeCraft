// Moldings and corner trim on whole walls at T-junctions (Chief keeps a wall
// whole where another wall ends on its middle): the same corners, trims and
// molding runs as on the plan split at its T's (core/tee-fixtures.ts).

import { describe, expect, it } from 'vitest';
import type { Vec2 } from '../../core/geometry';
import { clone, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { commands, estimators } from '../../core/registry';
import { addSplitWall, bothForms, FIXTURES, fixtureApp, joinSegments, polyKey, ptKey, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import { wallCorners } from './corner-geom';
import { levelCorners, resolveCorner, trimExtent } from './corner-trim';
import { moldingTotals, roomCeiling, roomMoldings } from './plan';
import { roomRuns, runsLength, type MoldingRun } from './runs';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Living floors only: generated foundations differ between the forms (the foundations feature's own work). */
const levels = (s: PlanStore): string[] => s.data.levels.filter((l) => l.kind === 'floor').map((l) => l.id);

/** Every corner where trim can go, by position. */
const corners = (s: PlanStore): string[] =>
  levels(s)
    .flatMap((l) => levelCorners(s, l).map((c) => `${l} ${ptKey(c.p)} ${c.exterior ? 'ext' : 'int'} ${c.outside ? 'out' : 'in'}`))
    .sort();

/** Auto Place Corner Boards on every floor, inside corners too. */
function autoPlace(s: PlanStore): void {
  s.commit((d) => void (d.settings.cornerBoards = { insideCorners: true }));
  const app = fixtureApp(s);
  for (const l of levels(s)) {
    app.setLevel(l);
    void commands.get('moldings.autoCornerBoards')!.run(app);
  }
}

/** Placed trims: where each resolves and how high it runs. */
const trims = (s: PlanStore): string[] =>
  (s.data.cornerTrims ?? [])
    .filter((t) => levels(s).includes(t.levelId))
    .map((t) => {
      const c = resolveCorner(s, t, levelCorners(s, t.levelId));
      const ext = c && trimExtent(s, t, c);
      return `${t.levelId} ${ptKey(t.at)} ${c ? ptKey(c.p) : '-'} ${ext ? `${ext.y0.toFixed(2)}..${ext.y1.toFixed(2)}` : '-'}`;
    })
    .sort();

const segs = (runs: MoldingRun[]): { a: Vec2; b: Vec2 }[] =>
  runs.flatMap((r) => r.pts.slice(0, r.closed ? r.pts.length : r.pts.length - 1).map((a, i) => ({ a, b: r.pts[(i + 1) % r.pts.length] })));

/** Per room (by id): its ceiling, its molding runs at a few heights and the moldings it gets. */
function roomOutputs(s: PlanStore): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const room of levels(s).flatMap((l) => s.rooms(l))) {
    const bands = [
      [0, 3.5],
      [32, 35],
      [90, 95],
    ].map(([y0, y1]) => {
      const runs = roomRuns(s, room, y0, y1);
      return { length: Math.round(runsLength(runs) * 100) / 100, segs: sortedKeys(joinSegments(segs(runs))) };
    });
    const moldings = roomMoldings(s, room).map((m) => `${m.type} ${m.y.toFixed(2)} ${m.length.toFixed(2)}`);
    // By geometry: Deck room tags are made per store.
    out[polyKey(room.center, { collinear: false })] = { ceiling: roomCeiling(s, room), bands, moldings };
  }
  return out;
}

const estimate = (s: PlanStore, id: string): unknown => estimators.get(id)!.estimate(fixtureApp(s));

/** Molding totals of the living floors' rooms (what the Materials List orders). */
const totals = (s: PlanStore): string[] =>
  moldingTotals(s, levels(s).flatMap((l) => s.rooms(l))).map((t) => `${t.type} ${t.profile.id} ${t.size} ${t.length.toFixed(2)} ${t.rooms}`);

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

describe('corner trim at whole walls', () => {
  it('finds the corners of a wall running through a T as at its pieces', () => {
    const split = [
      { id: 'a', a: P(0, 0), b: P(50, 0), thickness: 6 },
      { id: 'b', a: P(50, 0), b: P(100, 0), thickness: 6 },
      { id: 'c', a: P(50, 0), b: P(50, 80), thickness: 4 },
    ];
    const whole = [{ id: 'a', a: P(0, 0), b: P(100, 0), thickness: 6 }, split[2]];
    const key = (cs: ReturnType<typeof wallCorners>): string[] => cs.map((c) => `${ptKey(c.p)} ${c.outside}`).sort();
    expect(key(wallCorners(whole))).toEqual(key(wallCorners(split)));
    expect(wallCorners(whole)).toHaveLength(2);
  });

  for (const name of Object.keys(FIXTURES)) {
    it(`has the split form's corners and auto-placed trims: ${name}`, async () => {
      const { split, whole } = await forms(name);
      expect(corners(whole)).toEqual(corners(split));
      autoPlace(split);
      autoPlace(whole);
      expect(trims(split).length).toBeGreaterThan(0);
      expect(trims(whole)).toEqual(trims(split));
      expect(estimate(whole, 'corner-trim')).toEqual(estimate(split, 'corner-trim'));
    });
  }

  it('keeps trims placed on the split form when its walls are whole (the garage T corners)', async () => {
    const { split } = await forms('garage');
    autoPlace(split);
    // Layer sides follow each piece's outside; the whole wall's are worked out again on load.
    const plan = clone(split.data);
    for (const w of plan.walls) {
      delete w.extSide;
      delete w.reverseLayers;
    }
    const whole = new PlanStore();
    whole.load(wholeForm(plan));
    expect(whole.wallsOn('L1').some((w) => w.a.x === 480 && w.b.x === 480 && w.a.y === 0 && w.b.y === 360)).toBe(true);
    expect(whole.wallsOn('L1').length).toBeLessThan(split.wallsOn('L1').length);
    expect(trims(whole)).toEqual(trims(split));
    // Where the garage's top wall tees into the house, outside both.
    expect(whole.data.cornerTrims!.some((t) => Math.abs(t.at.x - 482.25) < 0.01 && Math.abs(t.at.y - 69.75) < 0.01)).toBe(true);
  });
});

describe('room moldings along whole walls', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`runs where the split form's do: ${name}`, async () => {
      const { split, whole } = await forms(name);
      expect(roomOutputs(whole)).toEqual(roomOutputs(split));
      expect(totals(whole)).toEqual(totals(split));
    });
  }

  /**
   * A room with a freestanding wall in it, which another freestanding wall
   * tees into, and a door in the through wall close to the T.
   */
  function islandPlan(): PlanData {
    const d = emptyPlan();
    const pts = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
    for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    addSplitWall(d, 'L1', P(60, 120), P(300, 120), 4.5, 96);
    addSplitWall(d, 'L1', P(180, 120), P(180, 200), 4.5, 96);
    const host = d.walls.find((w) => w.a.x === 180 && w.a.y === 120 && w.b.y === 120)!;
    d.openings.push({ id: 'o1', wallId: host.id, kind: 'door', offset: 24, width: 30, height: 80, sill: 0 });
    d.roomTags.push({ id: 'r1', levelId: 'L1', at: P(30, 30), name: 'Great Room', type: 'living' });
    return d;
  }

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

  it('takes the ceiling and trims under a raked wall where each room runs along it', async () => {
    const { split, whole } = await bothForms(rakedRooms);
    const east = whole.rooms('L1').find((r) => r.tag?.id === 'r2')!;
    expect(roomCeiling(whole, east)).toBe(120);
    expect(roomOutputs(whole)).toEqual(roomOutputs(split));
  });

  it('runs around a freestanding wall that another tees into as around its pieces', async () => {
    const { split, whole } = await bothForms(islandPlan);
    expect(whole.wallsOn('L1').length).toBe(split.wallsOn('L1').length - 1);
    const out = roomOutputs(whole);
    expect(out).toEqual(roomOutputs(split));
  });
});
