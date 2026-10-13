// Whole walls at T-junctions (Chief keeps a wall whole where another wall's
// end meets its middle): the store's per-stretch wall information (rooms on
// each side, exterior stretches, T stems), T stems that follow their host,
// splitting and merging walls.

import { describe, expect, it } from 'vitest';
import { add, dist, pointInPolygon, scale, sub, norm, perp, type Vec2 } from './geometry';
import {
  addWall,
  emptyPlan,
  mergeCollinearWalls,
  nonRoomWallKinds,
  PlanStore,
  registerNormalizer,
  registerWallSplitHook,
  samplePlan,
  setAutoMergeCollinearWalls,
  splitWall,
  type PlanData,
  type Wall,
} from './model';

const P = (x: number, y: number): Vec2 => ({ x, y });
const wall = (id: string, a: Vec2, b: Vec2, extra: Partial<Wall> = {}): Wall => ({ id, levelId: 'L1', a, b, thickness: 6, height: 96, ...extra });

/** A box with a middle wall ending on the middle of the top and bottom walls, which stay whole. */
function tee(): PlanData {
  const d = emptyPlan();
  d.walls = [
    wall('top', P(0, 0), P(240, 0)),
    wall('right', P(240, 0), P(240, 120)),
    wall('bottom', P(240, 120), P(0, 120)),
    wall('left', P(0, 120), P(0, 0)),
    wall('mid', P(120, 0), P(120, 120), { thickness: 4 }),
  ];
  return d;
}

/** An L: a 240 x 180 box with a wing on its right from y = 60 down, every wall whole (Chief). */
function ell(): PlanData {
  const d = emptyPlan();
  d.walls = [
    wall('top', P(0, 0), P(240, 0)),
    wall('right', P(240, 0), P(240, 180)),
    wall('bottom', P(360, 180), P(0, 180)),
    wall('left', P(0, 180), P(0, 0)),
    wall('wingTop', P(240, 60), P(360, 60)),
    wall('wingEnd', P(360, 60), P(360, 180)),
  ];
  return d;
}

const load = (d: PlanData): PlanStore => {
  const s = new PlanStore();
  s.load(d);
  return s;
};

/** PlanStore.exteriorWalls as it was: a wall is exterior when the points 3" off its faces at its midpoint differ in being inside a room. */
function midpointExterior(s: PlanStore, levelId: string): string[] {
  const rooms = s.rooms(levelId);
  const inside = (p: Vec2): boolean => rooms.some((r) => pointInPolygon(p, r.center));
  return s
    .wallsOn(levelId)
    .filter((w) => {
      if (w.kind === 'divider') return false;
      const mid = scale(add(w.a, w.b), 0.5);
      const n = perp(norm(sub(w.b, w.a)));
      const off = w.thickness / 2 + 3;
      return inside(add(mid, scale(n, off))) !== inside(sub(mid, scale(n, off)));
    })
    .map((w) => w.id);
}

describe('wall stretches', () => {
  it('cuts a whole wall where walls tee into it and names the room on each side', () => {
    const s = load(tee());
    const rooms = s.rooms('L1');
    const west = rooms.find((r) => pointInPolygon(P(60, 60), r.center))!;
    const east = rooms.find((r) => pointInPolygon(P(180, 60), r.center))!;
    const top = s.wallStretches('L1').get('top')!;
    // The top wall runs +x, so its left side (+y) faces the rooms.
    expect(top.map((st) => [st.index, st.s0, st.s1, st.left?.id, st.right])).toEqual([
      [0, 0, 120, west.id, null],
      [1, 120, 240, east.id, null],
    ]);
    expect(top[1].a).toEqual(P(120, 0));
    expect(top[1].b).toEqual(P(240, 0));
    const mid = s.wallStretches('L1').get('mid')!;
    expect(mid.map((st) => [st.left?.id, st.right?.id])).toEqual([[west.id, east.id]]);
    // Every wall of the level is listed, and the result is kept until the plan changes.
    expect([...s.wallStretches('L1').keys()].sort()).toEqual(['bottom', 'left', 'mid', 'right', 'top']);
    expect(s.wallStretches('L1')).toBe(s.wallStretches('L1'));
    s.commit((d) => (d.walls[0].height = 100));
    expect(s.wallStretches('L1').get('top')).toHaveLength(2);
  });

  it('agrees with the rooms: each room edge is a stretch with that room on the side it faces', () => {
    for (const d of [tee(), ell(), samplePlan()]) {
      const s = load(d);
      const levelId = s.data.levels[0].id;
      const stretches = s.wallStretches(levelId);
      for (const r of s.rooms(levelId)) {
        for (const e of r.edges) {
          const st = stretches.get(e.wallId)!.find((x) => Math.abs(x.s0 - e.s0) < 1e-9 && Math.abs(x.s1 - e.s1) < 1e-9);
          expect(st?.[e.side]).toBe(r);
        }
      }
    }
  });

  it('gives a wall that bounds no rooms one stretch with the rooms around it', () => {
    nonRoomWallKinds.add('test-screen');
    const d = tee();
    d.walls.push(wall('screen', P(30, 30), P(90, 30), { kind: 'test-screen' }));
    const s = load(d);
    const west = s.roomAt('L1', P(60, 60))!;
    expect(s.wallStretches('L1').get('screen')!.map((st) => [st.s0, st.s1, st.left, st.right])).toEqual([[0, 60, west, west]]);
    nonRoomWallKinds.delete('test-screen');
  });
});

describe('exterior walls and stretches', () => {
  it('keeps the exterior walls of a plan split at its T-junctions as they were', () => {
    const s = load(samplePlan());
    const levelId = s.data.levels[0].id;
    expect(s.exteriorWalls(levelId).map((w) => w.id)).toEqual(midpointExterior(s, levelId));
    // Three pieces on the top, bottom and right walls, two on the left.
    expect(s.exteriorWalls(levelId)).toHaveLength(11);
  });

  it('finds a whole wall exterior along part of its length, and which side is outside', () => {
    const s = load(ell());
    const ext = s.exteriorStretches('L1');
    // The right wall runs +y: its left side (-x) faces the box, its right side the outside above the wing (y < 60).
    expect(ext.get('right')!.map((st) => [st.s0, st.s1, st.outside])).toEqual([[0, 60, 'right']]);
    expect(ext.get('bottom')!.map((st) => [st.s0, st.s1, st.outside])).toEqual([
      [0, 120, 'right'],
      [120, 360, 'right'],
    ]);
    expect(ext.has('wingTop')).toBe(true);
    // The midpoint test missed it: both sides of the right wall's middle are inside rooms.
    expect(midpointExterior(s, 'L1')).not.toContain('right');
    expect(s.exteriorWalls('L1').map((w) => w.id).sort()).toEqual(['bottom', 'left', 'right', 'top', 'wingEnd', 'wingTop']);
  });

  it('never counts kinds that are not exterior', () => {
    const d = tee();
    d.walls[1].kind = 'divider';
    const s = load(d);
    expect(s.exteriorStretches('L1').has('right')).toBe(false);
    expect(s.exteriorWalls('L1').map((w) => w.id)).not.toContain('right');
  });
});

describe('T stems', () => {
  it('lists the walls ending on the middle of each host, the side they stand on and their half thickness', () => {
    const s = load(tee());
    const stems = s.teeStems('L1');
    expect([...stems.keys()].sort()).toEqual(['bottom', 'top']);
    // top runs +x: left is +y, where the middle wall goes.
    expect(stems.get('top')).toEqual([{ s: 120, p: P(120, 0), side: 'left', stemId: 'mid', stemEnd: 'a', half: 2 }]);
    // bottom runs -x: left is -y (up), where the middle wall comes from.
    expect(stems.get('bottom')).toEqual([{ s: 120, p: P(120, 120), side: 'left', stemId: 'mid', stemEnd: 'b', half: 2 }]);
  });

  it('lists stems from both sides and sorts them along the host; a plan split at its T-junctions has none', () => {
    const d = tee();
    d.walls.push(wall('out', P(60, 0), P(60, -48), { thickness: 4.5 }));
    const s = load(d);
    expect(s.teeStems('L1').get('top')!.map((t) => [t.s, t.side, t.stemId, t.half])).toEqual([
      [60, 'right', 'out', 2.25],
      [120, 'left', 'mid', 2],
    ]);
    const split = load(samplePlan());
    expect(split.teeStems(split.data.levels[0].id).size).toBe(0);
  });
});

describe('a store without T-junctions', () => {
  it('gives a lone wall one stretch with the outside on both sides', () => {
    const d = emptyPlan();
    addWall(d, 'L1', P(0, 0), P(120, 0), 6, 96);
    const s = load(d);
    const [st] = s.wallStretches('L1').get(s.data.walls[0].id)!;
    expect([st.s0, st.s1, st.left, st.right]).toEqual([0, 120, null, null]);
    expect(dist(st.a, st.b)).toBe(120);
    expect(s.exteriorWalls('L1')).toEqual([]);
  });
});

describe('T stems following their host', () => {
  /** Where an opening's center is in plan. */
  const at = (s: PlanStore, id: string): Vec2 => {
    const o = s.opening(id)!;
    const w = s.wall(o.wallId)!;
    return add(w.a, scale(norm(sub(w.b, w.a)), o.offset));
  };
  /** Move the top wall and its corners up by dy (as the walls feature does); the middle wall's end follows. */
  const raiseTop = (d: PlanData, dy: number): void => {
    for (const w of d.walls) {
      if (w.id === 'top') {
        w.a = P(w.a.x, w.a.y - dy);
        w.b = P(w.b.x, w.b.y - dy);
      }
      if (w.id === 'right') w.a = P(w.a.x, w.a.y - dy);
      if (w.id === 'left') w.b = P(w.b.x, w.b.y - dy);
    }
  };
  const withDoor = (): PlanStore => {
    const d = tee();
    d.openings.push({ id: 'door', wallId: 'mid', kind: 'door', offset: 30, width: 30, height: 80, sill: 0 });
    return load(d);
  };

  it('keeps the doors and windows of a stem in place when its end a slides with the host', () => {
    const s = withDoor();
    expect(at(s, 'door')).toEqual(P(120, 30));
    s.commit((d) => raiseTop(d, 24));
    expect(s.wall('mid')!.a).toEqual(P(120, -24));
    expect(s.opening('door')!.offset).toBe(54);
    expect(at(s, 'door')).toEqual(P(120, 30));
  });

  it('keeps them in place step by step during a drag preview, and when the stem end b slides', () => {
    const s = withDoor();
    s.beginPreview();
    for (let i = 0; i < 3; i++) s.preview((d) => raiseTop(d, 8));
    expect(at(s, 'door')).toEqual(P(120, 30));
    s.endPreview();
    expect(s.opening('door')!.offset).toBe(54);
    s.commit((d) => {
      const b = d.walls.find((w) => w.id === 'bottom')!;
      b.a = P(b.a.x, b.a.y + 12);
      b.b = P(b.b.x, b.b.y + 12);
      d.walls.find((w) => w.id === 'right')!.b = P(240, 132);
      d.walls.find((w) => w.id === 'left')!.a = P(0, 132);
    });
    expect(s.wall('mid')!.b).toEqual(P(120, 132));
    expect(at(s, 'door')).toEqual(P(120, 30));
  });

  it('leaves the openings of a stem the edit moved itself to the edit', () => {
    const s = withDoor();
    s.commit((d) => {
      raiseTop(d, 12);
      d.walls.find((w) => w.id === 'mid')!.a = P(120, -12);
    });
    expect(s.opening('door')!.offset).toBe(30);
  });
});

describe('splitWall', () => {
  type Raked = Wall & { heightB?: number };

  it('cuts a raked top at its height there, so the pieces slope on as one wall', () => {
    const d = emptyPlan();
    d.walls = [wall('w', P(0, 0), P(240, 0), { heightB: 144 } as Partial<Wall>)];
    const second = splitWall(d, d.walls[0], P(60, 0)) as Raked;
    const first = d.walls[0] as Raked;
    expect([first.height, first.heightB]).toEqual([96, 108]);
    expect([second.height, second.heightB]).toEqual([108, 144]);
    // A level top stays level, with no heightB.
    const flat = emptyPlan();
    flat.walls = [wall('f', P(0, 0), P(240, 0))];
    const piece = splitWall(flat, flat.walls[0], P(60, 0)) as Raked;
    expect('heightB' in piece || 'heightB' in flat.walls[0]).toBe(false);
  });

  it('tells the split hooks which pieces cover which part of the old wall', () => {
    const seen: string[] = [];
    registerWallSplitHook((_d, oldId, pieces) => seen.push(`${oldId}: ${pieces.map((p) => `${p.id === oldId ? 'old' : 'new'} ${p.s0}-${p.s1}`).join(', ')}`));
    const d = emptyPlan();
    d.walls = [wall('host', P(0, 0), P(240, 0))];
    splitWall(d, d.walls[0], P(90, 0));
    expect(seen).toEqual(['host: old 0-90, new 90-240']);
    // A wall drawn onto another wall's middle splits it the same way.
    addWall(d, 'L1', P(150, 0), P(150, 120), 4.5, 96);
    expect(seen[1]).toMatch(/^w\S+: old 0-60, new 60-150$/);
  });
});

describe('mergeCollinearWalls', () => {
  type Raked = Wall & { heightB?: number };

  it('merges the pieces of a raked wall whose top slopes on, but not a top that bends or steps', () => {
    const d = emptyPlan();
    d.walls = [wall('w', P(0, 0), P(240, 0), { heightB: 144 } as Partial<Wall>)];
    addWall(d, 'L1', P(60, 0), P(60, 120), 4.5, 96);
    expect(d.walls).toHaveLength(3);
    const merges = mergeCollinearWalls(d);
    expect(merges.map((m) => [m.kept.id, m.shift])).toEqual([['w', 60]]);
    const w = d.walls.find((x) => x.id === 'w') as Raked;
    expect([w.b, w.height, w.heightB]).toEqual([P(240, 0), 96, 144]);
    const bent = emptyPlan();
    bent.walls = [wall('a', P(0, 0), P(120, 0), { heightB: 120 } as Partial<Wall>), wall('b', P(120, 0), P(240, 0), { height: 120 })];
    const stepped = emptyPlan();
    stepped.walls = [wall('a', P(0, 0), P(120, 0)), wall('b', P(120, 0), P(240, 0), { height: 108 })];
    for (const x of [bent, stepped]) expect(mergeCollinearWalls(x)).toEqual([]);
  });

  it('merges only at the joints the caller accepts; a merged level wall keeps no top height at end b', () => {
    const d = emptyPlan();
    d.walls = [
      wall('a1', P(0, 0), P(120, 0), { heightB: 96 } as Partial<Wall>),
      wall('a2', P(120, 0), P(240, 0)),
      wall('stem', P(120, 0), P(120, 100)),
      wall('b1', P(0, 200), P(120, 200)),
      wall('b2', P(120, 200), P(240, 200)),
    ];
    const merges = mergeCollinearWalls(d, { joint: (_p, levelId, others) => levelId === 'L1' && others.length > 0 });
    expect(merges.map((m) => `${m.droppedId}->${m.kept.id}`)).toEqual(['a2->a1']);
    expect(d.walls.map((w) => w.id)).toEqual(['a1', 'stem', 'b1', 'b2']);
    expect('heightB' in d.walls[0]).toBe(false);
  });

  it('runs after the feature normalizers when merging automatically, so fields they fill count', () => {
    let fill = false;
    registerNormalizer((d) => {
      if (fill) for (const w of d.walls) (w as Wall & { testType?: string }).testType ??= 'ext';
    });
    const d = emptyPlan();
    d.walls = [wall('a1', P(0, 0), P(120, 0), { testType: 'ext' } as Partial<Wall>), wall('a2', P(120, 0), P(240, 0)), wall('stem', P(120, 0), P(120, 100))];
    fill = true;
    setAutoMergeCollinearWalls(true);
    try {
      const s = load(d);
      expect(s.data.walls.map((w) => w.id)).toEqual(['a1', 'stem']);
      expect(s.wall('a1')!.b).toEqual(P(240, 0));
    } finally {
      setAutoMergeCollinearWalls(false);
      fill = false;
    }
  });
});
