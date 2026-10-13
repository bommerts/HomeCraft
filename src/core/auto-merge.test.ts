// Auto Merge Collinear Walls (Chief, General Wall Defaults), core alone:
// collinear walls of one specification merge only at the joints an edit asks
// for (requestWallMerge), at the end of the normalization of that edit, as
// one undo step; never where walls meet from both sides or a wall runs
// through, never a raked top that bends, never with the setting off, and
// never on load or at a break Add Break (splitWall) or a crossing made.

import { describe, expect, it } from 'vitest';
import type { Vec2 } from './geometry';
import {
  addLevel,
  addWall,
  addWallPieces,
  autoMergeOn,
  emptyPlan,
  PlanStore,
  registerWallMergeCheck,
  registerWallMergeHook,
  registerWallReverseHook,
  requestWallMerge,
  reverseWall,
  splitWall,
  turnedSlot,
  type PlanData,
  type Wall,
  type WallMerge,
} from './model';

const P = (x: number, y: number): Vec2 => ({ x, y });
const wall = (id: string, a: Vec2, b: Vec2, extra: Partial<Wall> = {}): Wall => ({ id, levelId: 'L1', a, b, thickness: 6, height: 96, ...extra });
type Raked = Wall & { heightB?: number };

const load = (d: PlanData): PlanStore => {
  const s = new PlanStore();
  s.load(d);
  return s;
};
const segs = (s: PlanStore): string[] => s.data.walls.map((w) => `${w.id} ${w.a.x},${w.a.y}-${w.b.x},${w.b.y}`);

/** Two walls meeting end to end in a straight line at (120, 0), as Add Break leaves a wall. */
function broken(extra: Partial<Wall> = {}): PlanData {
  const d = emptyPlan();
  d.walls = [wall('a', P(0, 0), P(120, 0)), wall('b', P(120, 0), P(240, 0), extra)];
  d.openings = [{ id: 'o1', wallId: 'b', kind: 'window', offset: 60, width: 36, height: 48, sill: 32 }];
  return d;
}

describe('Auto Merge Collinear Walls: requested joints', () => {
  it('is on unless General Wall Defaults turns it off', () => {
    expect(autoMergeOn(emptyPlan().settings)).toBe(true);
    expect(autoMergeOn({ autoMergeCollinearWalls: false })).toBe(false);
  });

  it('never merges on load, nor at a joint no edit asked for', () => {
    const s = load(broken());
    expect(segs(s)).toEqual(['a 0,0-120,0', 'b 120,0-240,0']);
    s.commit((d) => void (d.walls[1].height = 96));
    s.commit((d) => requestWallMerge(d, 'L1', P(0, 0)));
    expect(s.data.walls).toHaveLength(2);
    // A request made outside an edit is forgotten by the next normalization (a load).
    requestWallMerge(s.data, 'L1', P(120, 0));
    s.load(JSON.parse(JSON.stringify(s.data)));
    s.commit(() => {});
    expect(s.data.walls).toHaveLength(2);
  });

  it('merges a pair only with a wall the edit drew or moved there, when it names them', () => {
    const d = broken();
    d.walls.push(wall('stem', P(120, 0), P(120, 100)));
    const s = load(d);
    // A wall drawn to the break leaves it (Chief merges the wall being drawn with the walls it meets)...
    s.commit((x) => requestWallMerge(x, 'L1', P(120, 0), ['stem']));
    expect(s.data.walls).toHaveLength(3);
    // ...the end at the break dragged away and back takes it away.
    s.commit((x) => requestWallMerge(x, 'L1', P(120, 0), ['b']));
    expect(segs(s)).toEqual(['a 0,0-240,0', 'stem 120,0-120,100']);
    // A new wall filling a gap between two collinear walls joins all three: it goes on as the wall it became part of.
    const gap = emptyPlan();
    gap.walls = [wall('a', P(0, 0), P(120, 0)), wall('c', P(240, 0), P(360, 0))];
    const g = load(gap);
    g.commit((x) => void addWall(x, 'L1', P(120, 0), P(240, 0), 6, 96));
    expect(segs(g)).toEqual(['a 0,0-360,0']);
  });

  it('merges the walls an edit joins, as one undo step that brings both back exactly', () => {
    const s = load(broken());
    const before = JSON.stringify(s.data);
    const seen: WallMerge[] = [];
    registerWallMergeHook((_d, m) => seen.push(m));
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(segs(s)).toEqual(['a 0,0-240,0']);
    // The door or window keeps its place along the merged wall; the hooks are told where the dropped wall began.
    expect(s.opening('o1')).toMatchObject({ wallId: 'a', offset: 180 });
    expect(seen.map((m) => [m.kept.id, m.droppedId, m.shift, m.dropped.a, m.dropped.b])).toEqual([['a', 'b', 120, P(120, 0), P(240, 0)]]);
    // The store tells listeners (the selection) which wall the dropped one became part of, for that change only.
    expect(s.wallMergedInto('b')).toBe('a');
    expect(s.history().undo).toHaveLength(1);
    s.undo();
    expect(JSON.stringify(s.data)).toBe(before);
    expect(s.wallMergedInto('b')).toBeUndefined();
    s.redo();
    expect(segs(s)).toEqual(['a 0,0-240,0']);
  });

  it('keeps the walls apart with Auto Merge Collinear Walls off', () => {
    const d = broken();
    d.settings.autoMergeCollinearWalls = false;
    const s = load(d);
    s.commit((x) => requestWallMerge(x, 'L1', P(120, 0)));
    expect(s.data.walls).toHaveLength(2);
  });

  it('keeps walls of another specification apart', () => {
    for (const extra of [{ thickness: 4.5 }, { height: 108 }, { kind: 'railing' }] as Partial<Wall>[]) {
      const s = load(broken(extra));
      s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
      expect(s.data.walls, JSON.stringify(extra)).toHaveLength(2);
    }
    const painted = broken();
    painted.materials['a:left'] = 'brick';
    const p = load(painted);
    p.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(p.data.walls).toHaveLength(2);
    // A wall put on another layer (Layer Painter, Specification > Layer) is specified differently too.
    const layered = broken() as PlanData & { objectLayers?: Record<string, string> };
    layered.objectLayers = { 'wall:b': 'user:x' };
    const l = load(layered);
    l.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(l.data.walls).toHaveLength(2);
  });

  it('merges walls running toward each other, the other one turned around where it was', () => {
    const turned: string[] = [];
    registerWallReverseHook((_d, w, L) => turned.push(`${w.id} ${L}`));
    // b runs from 240 back to the joint, its top on down the slope a rises by, painted on its left (-y) side.
    const head = emptyPlan();
    head.walls = [wall('a', P(0, 0), P(120, 0), { heightB: 120 } as Partial<Wall>), wall('b', P(240, 0), P(120, 0), { height: 144, heightB: 120 } as Partial<Wall>)];
    head.openings = [{ id: 'door', wallId: 'b', kind: 'door', offset: 30, width: 36, height: 80, sill: 0 }];
    head.materials = { 'a:right': 'brick', 'b:left': 'brick' };
    const s = load(head);
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(segs(s)).toEqual(['a 0,0-240,0']);
    expect(turned).toEqual(['b 120']);
    expect([(s.wall('a') as Raked).height, (s.wall('a') as Raked).heightB]).toEqual([96, 144]);
    // The door stays at x = 210, hinged at its end toward 240 and swinging to -y (the merged wall's right).
    expect(s.opening('door')).toMatchObject({ wallId: 'a', offset: 210, hingeAtB: true, swingRight: true });
    expect(s.data.materials).toEqual({ 'a:right': 'brick' });
    // Painted on opposite sides, they are not painted alike.
    const apart = emptyPlan();
    apart.walls = [wall('a', P(0, 0), P(120, 0)), wall('b', P(240, 0), P(120, 0))];
    apart.materials = { 'a:left': 'brick', 'b:left': 'brick' };
    const p = load(apart);
    p.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(p.data.walls).toHaveLength(2);
    expect(p.data.materials).toEqual(apart.materials);
  });

  it('merges walls running away from each other, the wall kept turned around', () => {
    const tail = emptyPlan();
    tail.walls = [wall('c', P(120, 0), P(0, 0)), wall('e', P(120, 0), P(240, 0))];
    tail.openings = [{ id: 'win', wallId: 'e', kind: 'window', offset: 90, width: 36, height: 48, sill: 32 }];
    const s = load(tail);
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(segs(s)).toEqual(['e 240,0-0,0']);
    expect(s.opening('win')).toMatchObject({ wallId: 'e', offset: 30 });
  });

  it('turns a wall around in place (reverseWall): paint, layers, doors and windows stay where they are', () => {
    const d = emptyPlan();
    d.walls = [wall('w', P(0, 0), P(100, 0), { typeId: 't', heightB: 120 } as Partial<Wall>)];
    d.openings = [{ id: 'o', wallId: 'w', kind: 'door', offset: 30, width: 36, height: 80, sill: 0, hingeAtB: true }];
    d.materials = { 'w:left': 'a', 'w:right@r1': 'b', 'w:lower-left': 'c', 'w:cap': 'd' };
    reverseWall(d, d.walls[0]);
    expect(d.walls[0]).toMatchObject({ a: P(100, 0), b: P(0, 0), height: 120, heightB: 96, reverseLayers: true });
    expect(d.openings[0]).toMatchObject({ offset: 70, swingRight: true });
    expect(d.openings[0].hingeAtB).toBeUndefined();
    expect(d.materials).toEqual({ 'w:right': 'a', 'w:left@r1': 'b', 'w:lower-right': 'c', 'w:cap': 'd' });
    expect(turnedSlot('left@outside')).toBe('right@outside');
  });

  it('keeps apart a pair the features say no to (registerWallMergeCheck), told the walls as they are', () => {
    const seen: string[] = [];
    let veto = false;
    registerWallMergeCheck((d, kept, other) => {
      seen.push(`${kept.id}>${other.id} ${d.walls.length}`);
      return !veto;
    });
    veto = true;
    const s = load(broken());
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(s.data.walls).toHaveLength(2);
    expect(seen).toEqual(['a>b 2']);
    veto = false;
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(segs(s)).toEqual(['a 0,0-240,0']);
  });

  it('merges through a T from one side, never where walls meet from both sides or one runs through', () => {
    const one = broken();
    one.walls.push(wall('stem', P(120, 0), P(120, 100)));
    const s1 = load(one);
    s1.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(segs(s1)).toEqual(['a 0,0-240,0', 'stem 120,0-120,100']);
    const both = broken();
    both.walls.push(wall('down', P(120, 0), P(120, 100)), wall('up', P(120, 0), P(120, -100)));
    const s2 = load(both);
    s2.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(s2.data.walls).toHaveLength(4);
    const through = broken();
    through.walls.push(wall('x', P(120, -100), P(120, 100)));
    const s3 = load(through);
    s3.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(s3.data.walls).toHaveLength(3);
  });

  it('merges raked walls only where the slope carries on', () => {
    const on = emptyPlan();
    on.walls = [wall('a', P(0, 0), P(120, 0), { heightB: 120 } as Partial<Wall>), wall('b', P(120, 0), P(240, 0), { height: 120, heightB: 144 } as Partial<Wall>)];
    const s = load(on);
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    const w = s.wall('a') as Raked;
    expect([s.data.walls.length, w.b, w.height, w.heightB]).toEqual([1, P(240, 0), 96, 144]);
    const bent = emptyPlan();
    bent.walls = [wall('a', P(0, 0), P(120, 0), { heightB: 120 } as Partial<Wall>), wall('b', P(120, 0), P(240, 0), { height: 120 })];
    const t = load(bent);
    t.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(t.data.walls).toHaveLength(2);
  });

  it('asks at the ends of a new wall, which then continues a collinear wall as one, but not where it crosses another', () => {
    const s = load(broken());
    s.commit((d) => void addWall(d, 'L1', P(240, 0), P(360, 0), 6, 96));
    expect(segs(s)).toEqual(['a 0,0-120,0', 'b 120,0-360,0']);
    // A wall drawn across another splits both there and asks nothing at the crossing: the pieces stay four.
    const x = load(emptyPlan());
    x.commit((d) => void addWall(d, 'L1', P(0, 0), P(240, 0), 6, 96));
    x.commit((d) => void addWall(d, 'L1', P(120, -120), P(120, 120), 6, 96));
    expect(x.data.walls).toHaveLength(4);
    // A wall drawn over a collinear one that runs past its end only adds the rest, and merges with it.
    const over = load(emptyPlan());
    over.commit((d) => void addWall(d, 'L1', P(0, 0), P(120, 0), 6, 96));
    over.commit((d) => void addWall(d, 'L1', P(60, 0), P(240, 0), 6, 96));
    expect(over.data.walls.map((w) => [w.a, w.b])).toEqual([[P(0, 0), P(240, 0)]]);
    // Walls added for an import, or generated, ask nothing.
    const imp = load(broken());
    imp.commit((d) => void addWallPieces(d, 'L1', P(240, 0), P(360, 0), 6, 96, {}, { merge: false }));
    expect(imp.data.walls).toHaveLength(3);
  });

  it('never merges back a break Add Break made, until an edit joins the walls again', () => {
    const s = load(emptyPlan());
    s.commit((d) => void addWall(d, 'L1', P(0, 0), P(240, 0), 6, 96));
    s.commit((d) => void splitWall(d, d.walls[0], P(120, 0)));
    expect(s.data.walls).toHaveLength(2);
    s.commit((d) => void addWall(d, 'L1', P(0, 120), P(240, 120), 6, 96));
    s.commit((d) => void (d.walls[0].height = 96));
    expect(s.wallsOn('L1').filter((w) => w.a.y === 0)).toHaveLength(2);
    const saved = load(JSON.parse(JSON.stringify(s.data)));
    expect(saved.wallsOn('L1').filter((w) => w.a.y === 0)).toHaveLength(2);
    saved.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(saved.wallsOn('L1').filter((w) => w.a.y === 0)).toHaveLength(1);
  });

  it('merges only on the level asked for, and forgets what a cancelled drag asked', () => {
    const d = broken();
    const up = addLevel(d, 'above');
    d.walls.push({ ...d.walls[0], id: 'a2', levelId: up.id }, { ...d.walls[1], id: 'b2', levelId: up.id });
    const s = load(d);
    s.commit((x) => requestWallMerge(x, up.id, P(120, 0)));
    expect(s.wallsOn('L1')).toHaveLength(2);
    expect(s.wallsOn(up.id)).toHaveLength(1);
    s.beginPreview();
    s.preview((x) => requestWallMerge(x, 'L1', P(120, 0)));
    s.cancelPreview();
    s.commit(() => {});
    expect(s.wallsOn('L1')).toHaveLength(2);
  });
});
