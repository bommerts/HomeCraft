// Whole walls at T-junctions with every feature loaded (tees.test.ts tests
// core alone): what features keep along a T stem stays where it is when the
// stem follows its host (wall material regions, dimension points), dragging
// the host with the walls feature's Move handle, and merging walls
// automatically (Auto Merge Collinear Walls at the joints an edit asks for)
// settles.

import { describe, expect, it } from 'vitest';
import type { DimAnchor } from '../features/annotations/types';
import { add, norm, scale, sub, type Vec2 } from './geometry';
import { emptyPlan, PlanStore, type PlanData, type Wall } from './model';
import { entityTypes, type ToolPointer } from './registry';
import { FIXTURES, fixtureApp, garagePlan, requestEveryJoint, segKey, wholeForm } from './tee-fixtures';
import { loadAllRegistries } from './ui/chief-test-env';

const P = (x: number, y: number): Vec2 => ({ x, y });
const wall = (id: string, a: Vec2, b: Vec2, extra: Partial<Wall> = {}): Wall => ({ id, levelId: 'L1', a, b, thickness: 6, height: 96, ...extra });

/**
 * A box with a middle wall ending on the middle of the top and bottom walls,
 * which stay whole. The middle wall has a door (30" from its end a), a wall
 * material region (60" to 90") and a dimension between points on it (60" and 90").
 */
function teePlan(): PlanData {
  const d = emptyPlan();
  d.walls = [
    wall('top', P(0, 0), P(240, 0)),
    wall('right', P(240, 0), P(240, 120)),
    wall('bottom', P(240, 120), P(0, 120)),
    wall('left', P(0, 120), P(0, 0)),
    wall('mid', P(120, 0), P(120, 120), { thickness: 4.5 }),
  ];
  d.openings.push({ id: 'door', wallId: 'mid', kind: 'door', offset: 30, width: 30, height: 80, sill: 0 });
  d.wallRegions = [{ id: 'reg', wallId: 'mid', side: 'left', s0: 60, s1: 90, y0: 0, y1: 36 }];
  const anchors: DimAnchor[] = [
    { k: 'wpt', w: 'mid', s: 60, side: 0 },
    { k: 'wpt', w: 'mid', s: 90, side: 0 },
  ];
  d.dimensions = [{ id: 'dim', levelId: 'L1', a: P(120, 60), b: P(120, 90), offset: 24, kind: 'aligned', anchors }];
  return d;
}

/** Where things measured along the middle wall are in plan: the door's center, the region's ends, the dimension's points. */
function along(s: PlanStore): Record<string, string> {
  const w = s.wall('mid')!;
  const u = norm(sub(w.b, w.a));
  const at = (x: number): string => {
    const p = add(w.a, scale(u, x));
    return `${p.x},${p.y}`;
  };
  const r = s.data.wallRegions![0];
  const dim = s.data.dimensions![0];
  const an = dim.anchors!.map((x) => (x?.k === 'wpt' ? at(x.s) : '?'));
  return { door: at(s.opening('door')!.offset), region: `${at(r.s0)} ${at(r.s1)}`, dim: `${dim.a.x},${dim.a.y} ${dim.b.x},${dim.b.y}`, anchors: an.join(' ') };
}

const STAYS = { door: '120,30', region: '120,60 120,90', dim: '120,60 120,90', anchors: '120,60 120,90' };

describe('a T stem following its host, every feature loaded', () => {
  it('keeps its regions and dimension points with its doors when the host moves', async () => {
    await loadAllRegistries();
    const s = new PlanStore();
    s.load(teePlan());
    expect(along(s)).toEqual(STAYS);
    s.commit((d) => {
      for (const w of d.walls) {
        if (w.id === 'top') Object.assign(w, { a: P(0, -24), b: P(240, -24) });
        if (w.id === 'right') w.a = P(240, -24);
        if (w.id === 'left') w.b = P(0, -24);
      }
    });
    expect(s.wall('mid')!.a).toEqual(P(120, -24));
    expect(along(s)).toEqual(STAYS);
    expect(s.data.wallRegions![0]).toMatchObject({ s0: 84, s1: 114 });
  });

  it('follows the Move handle step by step and back to where the host started', async () => {
    await loadAllRegistries();
    const s = new PlanStore();
    s.load(teePlan());
    const app = fixtureApp(s);
    const rooms = s.rooms('L1').length;
    const pointer = (p: Vec2): ToolPointer => ({ p, screen: p, button: 0, shift: false, ctrl: false, alt: false, snap: () => ({ point: p, kind: 'none' }) });
    const session = entityTypes.get('wall')!.drag!(app, 'top', P(60, 0))!;
    const move = (p: Vec2): void => s.preview(() => session.move(p, pointer(p)));
    s.beginPreview();
    move(P(60, -24));
    expect(s.wall('top')!.a.y).toBe(-24);
    expect(s.wall('mid')!.a).toEqual(P(120, -24));
    expect(along(s)).toMatchObject({ door: STAYS.door, region: STAYS.region });
    move(P(60, -12));
    expect(s.wall('mid')!.a).toEqual(P(120, -12));
    // Within the Snap Distance of its start the wall sticks there.
    move(P(60, -2));
    expect(s.wall('top')!.a.y).toBe(0);
    s.endPreview();
    expect(s.wall('mid')!.a).toEqual(P(120, 0));
    expect(s.rooms('L1')).toHaveLength(rooms);
    expect(along(s)).toEqual(STAYS);
    expect(s.data.wallRegions![0]).toMatchObject({ s0: 60, s1: 90 });
    expect(s.opening('door')!.offset).toBe(30);
  });
});

describe('Auto Merge Collinear Walls, every feature loaded', () => {
  /** Every wall drawn (not generated) by level name, kind, where it is and its type. */
  const walls = (s: PlanStore): string[] =>
    s.data.walls
      .filter((w) => !w.foundationAuto)
      .map((w) => `${s.level(w.levelId)!.name} ${w.kind ?? 'wall'} ${segKey(w.a, w.b)} ${w.typeId} ${w.thickness} ${w.extSide ?? '-'}`)
      .sort();

  it('merges a house wall a garage tees into back into one exterior wall, and then settles', async () => {
    await loadAllRegistries();
    const s = new PlanStore();
    s.load(garagePlan());
    // Loading merges nothing: older plans keep the walls they were saved with.
    expect(s.wallsOn('L1').filter((w) => w.a.x === 480 && w.b.x === 480)).toHaveLength(3);
    s.commit((d) => requestEveryJoint(d));
    const right = s.wallsOn('L1').filter((w) => w.a.x === 480 && w.b.x === 480);
    expect(right.map((w) => [w.a, w.b])).toEqual([[P(480, 0), P(480, 360)]]);
    // Exterior beside the outside above and below the garage, so the exterior type, siding outside (+x).
    expect(right[0]).toMatchObject({ typeAuto: 'position', typeId: 'siding-6', thickness: 7.1875, extSide: 'right', reverseLayers: true });
    // A no-op edit changes nothing (generated foundation walls are not merged, so not rebuilt).
    const before = JSON.stringify(s.data);
    s.commit(() => {});
    expect(JSON.stringify(s.data)).toBe(before);
    // Undo takes the merge back in one step.
    s.undo();
    expect(s.wallsOn('L1').filter((w) => w.a.x === 480 && w.b.x === 480)).toHaveLength(3);
  });

  it('turns each fixture split at its T-junctions into its whole form when merging is asked at every joint, which then stays as it is', async () => {
    await loadAllRegistries();
    for (const name of Object.keys(FIXTURES)) {
      const whole = new PlanStore();
      whole.load(wholeForm(FIXTURES[name]()));
      const merged = new PlanStore();
      merged.load(FIXTURES[name]());
      merged.commit((d) => requestEveryJoint(d));
      // The walls drawn; the foundation rebuilt along the way is not always cut where the whole form's is.
      expect({ name, walls: walls(merged) }).toEqual({ name, walls: walls(whole) });
      const before = JSON.stringify(merged.data);
      merged.commit(() => {});
      expect({ name, same: JSON.stringify(merged.data) === before }).toEqual({ name, same: true });
    }
  });
});
