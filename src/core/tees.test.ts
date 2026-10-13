// Whole walls at T-junctions (Chief keeps a wall whole where another wall's
// end meets its middle): the store's per-stretch wall information (rooms on
// each side, exterior stretches, T stems), T stems that follow their host,
// splitting and merging walls, and the parity fixtures (tee-fixtures.ts):
// core geometry is the same for a plan split at its T's and for the same
// plan with those walls whole, merged back or drawn fresh.

import { describe, expect, it } from 'vitest';
import { buildAnchorWorld, resolveAnchor } from '../features/annotations/anchors';
import { getApp } from './app';
import { add, dist, pointInPolygon, scale, sub, norm, perp, type Vec2 } from './geometry';
import {
  addWall,
  addWallPieces,
  clone,
  emptyPlan,
  mergeCollinearWalls,
  nonRoomWallKinds,
  PlanStore,
  registerNormalizer,
  registerWallEndSlideHook,
  registerWallMergeSpec,
  registerWallSplitHook,
  requestWallMerge,
  samplePlan,
  splitWall,
  type PlanData,
  type Wall,
} from './model';
import {
  addSplitWall,
  bothForms,
  crossEndsPlan,
  drawnForm,
  ellPlan,
  FIXTURES,
  fixtureApp,
  garagePlan,
  joinSegments,
  mergeAtTees,
  polyKey,
  ptKey,
  rakedPlan,
  samplePlanFixture,
  segKey,
  sortedKeys,
  twoFloorPlan,
  wholeForm,
  wholeIsDrawn,
} from './tee-fixtures';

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
    for (const d of [tee(), ell(), samplePlan(), samplePlan(addSplitWall)]) {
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
    const s = load(samplePlan(addSplitWall));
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
    const split = load(samplePlan(addSplitWall));
    expect(split.teeStems(split.data.levels[0].id).size).toBe(0);
    // As walls are drawn now, the sample's walls stay whole where others tee into them.
    const whole = load(samplePlan());
    expect([...whole.teeStems(whole.data.levels[0].id).values()].flat()).toHaveLength(11);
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

  it('puts a stem back where it was when a drag returns its host to where it started', () => {
    const s = withDoor();
    const rooms = (): string[] => s.rooms('L1').map((r) => `${r.id} ${r.area}`);
    const was = rooms();
    s.beginPreview();
    s.preview((d) => raiseTop(d, 6));
    expect(s.wall('mid')!.a).toEqual(P(120, -6));
    // The Move handle snaps back to its start: the drag puts the walls it moves back there.
    s.preview((d) => raiseTop(d, -6));
    expect(s.wall('mid')!.a).toEqual(P(120, 0));
    expect(s.opening('door')!.offset).toBe(30);
    s.endPreview();
    expect(s.wall('mid')!.a).toEqual(P(120, 0));
    expect(rooms()).toEqual(was);
    expect(at(s, 'door')).toEqual(P(120, 30));
    // Nothing changed, so there is nothing to undo.
    expect(s.canUndo).toBe(false);
  });

  it('tells the end slide hooks how far a stem end a slid, so what features measure from it stays put', () => {
    const seen: string[] = [];
    registerWallEndSlideHook((_d, wallId, shift) => seen.push(`${wallId} ${shift}`));
    const s = withDoor();
    s.commit((d) => raiseTop(d, 24));
    expect(seen).toEqual(['mid 24']);
    s.beginPreview();
    s.preview((d) => raiseTop(d, -6));
    s.preview((d) => raiseTop(d, 6));
    s.endPreview();
    // End b sliding changes no distance from end a.
    s.commit((d) => {
      for (const w of d.walls) {
        if (w.id === 'bottom') Object.assign(w, { a: P(240, 132), b: P(0, 132) });
        if (w.id === 'right') w.b = P(240, 132);
        if (w.id === 'left') w.a = P(0, 132);
      }
    });
    expect(seen).toEqual(['mid 24', 'mid -6', 'mid 6']);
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

  it('cuts the raked top of a new wall broken where it crosses a wall, and keeps it whole where a wall tees into it', () => {
    const d = emptyPlan();
    addWall(d, 'L1', P(60, 0), P(60, 120), 4.5, 96);
    addWall(d, 'L1', P(180, -60), P(180, 60), 4.5, 96);
    // As a pasted or imported raked wall is added: its top runs from `height` at a to heightB at b.
    const pieces = addWallPieces(d, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 } as Partial<Wall>) as Raked[];
    expect(pieces.map((w) => [w.a.x, w.b.x, w.height, w.heightB])).toEqual([
      [0, 180, 96, 132],
      [180, 240, 132, 144],
    ]);
    // The crossed wall is split; the tee'd one is not. Pieces meeting at a crossing never merge.
    expect(d.walls.filter((w) => w.a.x === 180 && w.b.x === 180)).toHaveLength(2);
    expect(mergeCollinearWalls(d)).toEqual([]);
    // Added as older plans were drawn (split at the T as well), its pieces slope on and merge back at the T.
    const old = emptyPlan();
    addWall(old, 'L1', P(60, 0), P(60, 120), 4.5, 96);
    addWall(old, 'L1', P(180, -60), P(180, 60), 4.5, 96);
    addSplitWall(old, 'L1', P(0, 0), P(240, 0), 6, 96, { heightB: 144 } as Partial<Wall>);
    const three = old.walls.filter((w) => w.a.y === 0 && w.b.y === 0) as Raked[];
    expect(three.map((w) => [w.a.x, w.b.x, w.height, w.heightB])).toEqual([
      [0, 60, 96, 108],
      [60, 180, 108, 132],
      [180, 240, 132, 144],
    ]);
    expect(mergeCollinearWalls(old).map((m) => [m.kept.id, m.shift])).toEqual([[three[0].id, 60]]);
    const merged = old.walls.find((w) => w.id === three[0].id) as Raked;
    expect([merged.a, merged.b, merged.height, merged.heightB]).toEqual([P(0, 0), P(180, 0), 96, 132]);
    // A level wall's pieces stay level.
    const flat = emptyPlan();
    addWall(flat, 'L1', P(180, -60), P(180, 60), 4.5, 96);
    for (const w of addWallPieces(flat, 'L1', P(0, 0), P(240, 0), 6, 96)) expect('heightB' in w).toBe(false);
  });

  it('tells the split hooks which pieces cover which part of the old wall', () => {
    const seen: string[] = [];
    registerWallSplitHook((_d, oldId, pieces) => seen.push(`${oldId}: ${pieces.map((p) => `${p.id === oldId ? 'old' : 'new'} ${p.s0}-${p.s1}`).join(', ')}`));
    const d = emptyPlan();
    d.walls = [wall('host', P(0, 0), P(240, 0))];
    splitWall(d, d.walls[0], P(90, 0));
    expect(seen).toEqual(['host: old 0-90, new 90-240']);
    // A wall drawn onto another wall's middle leaves it whole (a T); one drawn across it splits it the same way.
    addWall(d, 'L1', P(150, 0), P(150, 120), 4.5, 96);
    expect(seen).toHaveLength(1);
    addWall(d, 'L1', P(200, -60), P(200, 60), 4.5, 96);
    expect(seen[1]).toMatch(/^w\S+: old 0-110, new 110-150$/);
  });
});

describe('mergeCollinearWalls', () => {
  type Raked = Wall & { heightB?: number };

  it('merges the pieces of a raked wall whose top slopes on, but not a top that bends or steps', () => {
    const d = emptyPlan();
    d.walls = [wall('w', P(0, 0), P(240, 0), { heightB: 144 } as Partial<Wall>)];
    addSplitWall(d, 'L1', P(60, 0), P(60, 120), 4.5, 96);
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

  it('compares what the merge specifications leave, and never merges walls they keep apart', () => {
    let on = true;
    registerWallMergeSpec((w, spec) => {
      if (!on) return;
      // As a normalizer works it out from where the wall is.
      delete spec.testSide;
      if ((w as Wall & { testGenerated?: boolean }).testGenerated) return false;
    });
    try {
      const d = emptyPlan();
      d.walls = [
        wall('a1', P(0, 0), P(120, 0), { testSide: 'left' } as Partial<Wall>),
        wall('a2', P(120, 0), P(240, 0), { testSide: 'right' } as Partial<Wall>),
        wall('g1', P(0, 100), P(120, 100), { testGenerated: true } as Partial<Wall>),
        wall('g2', P(120, 100), P(240, 100), { testGenerated: true } as Partial<Wall>),
      ];
      expect(mergeCollinearWalls(d).map((m) => `${m.droppedId}->${m.kept.id}`)).toEqual(['a2->a1']);
      // The kept wall keeps its own fields; normalizers work them out again.
      expect(d.walls.map((w) => w.id)).toEqual(['a1', 'g1', 'g2']);
      expect((d.walls[0] as Wall & { testSide?: string }).testSide).toBe('left');
    } finally {
      on = false;
    }
  });

  it('runs the normalizers once more over walls merged in the last pass', () => {
    let active = false;
    const seen: number[] = [];
    registerNormalizer((d) => {
      if (!active) return;
      seen.push(d.walls.length);
      // The first two passes change a wall; the third lets the pieces merge.
      const other = d.walls.find((w) => w.id === 'other');
      if (seen.length < 3 && other) other.thickness += 1;
      if (seen.length === 3) for (const w of d.walls) delete (w as Wall & { testBlock?: number }).testBlock;
    });
    const d = emptyPlan();
    d.walls = [
      wall('a1', P(0, 0), P(120, 0), { testBlock: 1 } as Partial<Wall>),
      wall('a2', P(120, 0), P(240, 0), { testBlock: 2 } as Partial<Wall>),
      wall('stem', P(120, 0), P(120, 100)),
      wall('other', P(0, 200), P(0, 300)),
    ];
    const s = load(d);
    active = true;
    try {
      // An edit joined the pieces there (Auto Merge Collinear Walls).
      s.commit((x) => requestWallMerge(x, 'L1', P(120, 0)));
      expect(seen).toEqual([4, 4, 4, 3]);
      expect(s.data.walls.map((w) => w.id)).toEqual(['a1', 'stem', 'other']);
    } finally {
      active = false;
    }
  });

  it('runs after the feature normalizers when merging automatically, so fields they fill count', () => {
    let fill = false;
    registerNormalizer((d) => {
      if (fill) for (const w of d.walls) (w as Wall & { testType?: string }).testType ??= 'ext';
    });
    const d = emptyPlan();
    d.walls = [wall('a1', P(0, 0), P(120, 0), { testType: 'ext' } as Partial<Wall>), wall('a2', P(120, 0), P(240, 0)), wall('stem', P(120, 0), P(120, 100))];
    const s = load(d);
    expect(s.data.walls).toHaveLength(3);
    fill = true;
    try {
      s.commit((x) => requestWallMerge(x, 'L1', P(120, 0)));
      expect(s.data.walls.map((w) => w.id)).toEqual(['a1', 'stem']);
      expect(s.wall('a1')!.b).toEqual(P(240, 0));
    } finally {
      fill = false;
    }
  });
});

// ---------------------------------------------------------------------------
// Parity: the fixtures split at their T's (as older plans have them: addSplitWall) and whole (Chief)

describe('parity fixtures: split and whole forms', () => {
  const forms = (name: string, drawn?: boolean): Promise<{ split: PlanStore; whole: PlanStore }> => bothForms(FIXTURES[name], { registries: false, drawn });
  /** Each stretch as "from>to L:<room> R:<room>", the same whichever way its wall runs. */
  const stretchKeys = (s: PlanStore, levelId: string): string[] =>
    [...s.wallStretches(levelId).values()]
      .flat()
      .map((st) => {
        const flip = ptKey(st.a) > ptKey(st.b);
        const [a, b, l, r] = flip ? [st.b, st.a, st.right, st.left] : [st.a, st.b, st.left, st.right];
        return `${ptKey(a)}>${ptKey(b)} L:${l?.id ?? '-'} R:${r?.id ?? '-'}`;
      })
      .sort();
  const exteriorKeys = (s: PlanStore, levelId: string): string[] =>
    [...s.exteriorStretches(levelId).values()]
      .flat()
      .map((st) => {
        const flip = ptKey(st.a) > ptKey(st.b);
        const out = flip ? (st.outside === 'left' ? 'right' : 'left') : st.outside;
        return `${segKey(st.a, st.b)} outside ${out}`;
      })
      .sort();

  /** The rooms, outlines, stretches and doors and windows of each fixture's whole form, merged (wholeForm) or drawn fresh (drawnForm). */
  const sameCore = (name: string, drawn?: boolean): void => {
    it('has the same rooms and outer outlines', async () => {
      const { split, whole } = await forms(name, drawn);
      expect(whole.data.walls.length).toBeLessThan(split.data.walls.length);
      for (const l of split.data.levels) {
        const rooms = (s: PlanStore): string[] => s.rooms(l.id).map((r) => `${r.id} ${r.area.toFixed(3)} ${polyKey(r.center)} | ${polyKey(r.inner)}`).sort();
        expect(rooms(whole)).toEqual(rooms(split));
        expect(rooms(split).length).toBeGreaterThan(0);
        const outer = (s: PlanStore): string[] => s.footprints(l.id).map((p) => polyKey(p)).sort();
        expect(outer(whole)).toEqual(outer(split));
      }
    });

    it('has the same wall stretches with the same rooms beside them, and the same exterior stretches', async () => {
      const { split, whole } = await forms(name, drawn);
      for (const l of split.data.levels) {
        expect(stretchKeys(whole, l.id)).toEqual(stretchKeys(split, l.id));
        expect(exteriorKeys(whole, l.id)).toEqual(exteriorKeys(split, l.id));
        // Split at every T, the store lists the exterior walls the midpoint test did.
        expect(split.exteriorWalls(l.id).map((w) => w.id)).toEqual(midpointExterior(split, l.id));
        // Every room edge is a stretch of its wall in both forms.
        for (const s of [split, whole]) {
          for (const r of s.rooms(l.id)) {
            for (const e of r.edges) expect(s.wallStretches(l.id).get(e.wallId)!.some((st) => st.s0 === e.s0 && st.s1 === e.s1 && st[e.side] === r)).toBe(true);
          }
        }
      }
    });

    it('keeps every door and window where it was', async () => {
      const { split, whole } = await forms(name, drawn);
      const where = (s: PlanStore): string[] =>
        s.data.openings
          .map((o) => {
            const w = s.wall(o.wallId)!;
            const u = norm(sub(w.b, w.a));
            const c = add(w.a, scale(u, o.offset));
            return `${o.id} ${ptKey(c)} ${o.width} ${o.hingeAtB ? 'B' : 'A'}${o.swingRight ? 'R' : 'L'} ${ptKey(u)}`;
          })
          .sort();
      expect(where(whole)).toEqual(where(split));
    });
  };

  /** Where drawing keeps a wall whole with walls ending on it from both sides (wholeForm leaves it split there). */
  const BOTH_SIDES: Record<string, string[]> = { crossEnds: ['L1 240.00,180.00'] };

  for (const name of Object.keys(FIXTURES)) {
    describe(name, () => {
      sameCore(name);

      it('has T stems in the whole form exactly where hosts were merged (or drawn whole), none split', async () => {
        const plan = FIXTURES[name]();
        const joints = mergeAtTees(clone(plan)).map((m) => {
          const w = plan.walls.find((x) => x.id === m.droppedId)!;
          return `${w.levelId} ${ptKey(w.a)}`;
        });
        if (wholeIsDrawn(FIXTURES[name])) joints.push(...(BOTH_SIDES[name] ?? []));
        const { split, whole } = await forms(name);
        const tees: string[] = [];
        for (const l of whole.data.levels) {
          expect(split.teeStems(l.id).size).toBe(0);
          for (const [hostId, stems] of whole.teeStems(l.id)) {
            const host = whole.wall(hostId)!;
            for (const t of stems) {
              tees.push(`${l.id} ${ptKey(t.p)}`);
              const stem = whole.wall(t.stemId)!;
              expect(dist(stem[t.stemEnd], t.p)).toBeLessThan(0.5);
              expect(dist(add(host.a, scale(norm(sub(host.b, host.a)), t.s)), t.p)).toBeLessThan(1e-6);
              const far = stem[t.stemEnd === 'a' ? 'b' : 'a'];
              const c = (host.b.x - host.a.x) * (far.y - host.a.y) - (host.b.y - host.a.y) * (far.x - host.a.x);
              expect(t.side).toBe(c > 0 ? 'left' : 'right');
              expect(t.half).toBe(stem.thickness / 2);
              // Split, the stem and two pieces of the host end there.
              expect(split.wallsOn(l.id).filter((w) => dist(w.a, t.p) < 0.5 || dist(w.b, t.p) < 0.5).length).toBeGreaterThanOrEqual(3);
            }
          }
        }
        expect([...new Set(tees)].sort()).toEqual([...new Set(joints)].sort());
      });
    });

    // Every fixture drawn fresh too, as the walls tools draw it today.
    if (!wholeIsDrawn(FIXTURES[name])) describe(`${name} drawn`, () => sameCore(name, true));
  }

  it('merges every piece of a host split only at T points, and nothing else', () => {
    const counts = Object.fromEntries(
      Object.entries(FIXTURES).map(([k, b]) => {
        const plan = b();
        return [k, `${plan.walls.length} -> ${wholeForm(plan).walls.length}`];
      }),
    );
    expect(counts).toEqual({ sample: '21 -> 10', ell: '14 -> 8', garage: '12 -> 8', deck: '13 -> 9', twoFloor: '22 -> 14', raked: '9 -> 7', crossEnds: '12 -> 8' });
  });

  it('draws walls whole where wholeForm cannot merge them, and apart where it merges walls drawn apart', () => {
    const walls = (d: PlanData, y: number): string[] =>
      d.walls
        .filter((w) => w.a.y === y && w.b.y === y)
        .map((w) => segKey(w.a, w.b))
        .sort();
    // The wall across crossEnds: whole drawn, though walls end on it from both sides at x = 240; merged, still in two.
    expect(walls(drawnForm(crossEndsPlan), 180)).toEqual([segKey(P(0, 180), P(480, 180))]);
    expect(walls(wholeForm(crossEndsPlan()), 180)).toEqual([segKey(P(0, 180), P(240, 180)), segKey(P(240, 180), P(480, 180))].sort());
    // The ell's bottom wall and the wing's, drawn end to end where the box's right wall ends too: two walls drawn, one merged.
    expect(walls(drawnForm(ellPlan), 180)).toEqual([segKey(P(0, 180), P(240, 180)), segKey(P(240, 180), P(360, 180))].sort());
    expect(walls(wholeForm(ellPlan()), 180)).toEqual([segKey(P(0, 180), P(360, 180))]);
    // Drawing leaves no T split: the drawn sample is the merged one.
    expect(drawnForm(samplePlanFixture).walls).toHaveLength(10);
  });

  it('keeps a crossing split, and pieces whose tops differ apart', () => {
    const two = wholeForm(twoFloorPlan());
    expect(two.walls.filter((w) => w.levelId === 'L1' && (dist(w.a, P(240, 180)) < 0.5 || dist(w.b, P(240, 180)) < 0.5))).toHaveLength(4);
    type Raked = Wall & { heightB?: number };
    const raked = wholeForm(rakedPlan());
    const top = raked.walls.find((w) => w.a.y === 0 && w.b.y === 0) as Raked;
    expect([top.a, top.b, top.height, top.heightB]).toEqual([P(0, 0), P(240, 0), 96, 144]);
    expect(raked.walls.filter((w) => w.a.y === 180 && w.b.y === 180).map((w) => w.height)).toEqual([96, 120]);
    // Split, the raked top's pieces slope on from one to the next.
    const split = rakedPlan().walls.filter((w) => w.a.y === 0 && w.b.y === 0) as Raked[];
    expect(split.map((w) => [w.a.x, w.b.x, w.height, w.heightB]).sort((m, n) => m[0]! - n[0]!)).toEqual([
      [0, 120, 96, 120],
      [120, 180, 120, 132],
      [180, 240, 132, 144],
    ]);
  });

  it('moves painted faces, wall material regions and dimension points to the whole wall', () => {
    const plan = garagePlan();
    const whole = wholeForm(plan);
    const right = whole.walls.find((w) => w.a.x === 480 && w.b.x === 480 && w.a.y === 0)!;
    expect(right.b).toEqual(P(480, 360));
    expect(Object.keys(whole.materials).filter((k) => k.endsWith(':left'))).toEqual([`${right.id}:left`]);
    expect(whole.wallRegions).toEqual([expect.objectContaining({ wallId: right.id, side: 'right', s0: 318, s1: 342 })]);
    const resolved = (d: PlanData): string[] => {
      const world = buildAnchorWorld(d, 'L1');
      return d.dimensions![0].anchors!.map((an) => ptKey(resolveAnchor(world, an!)!));
    };
    expect(resolved(whole)).toEqual(resolved(plan));
    expect(resolved(whole)).toEqual([ptKey(P(483, 36)), ptKey(P(483, 336))]);
    expect(whole.dimensions![0].anchors!.every((an) => an?.k === 'wpt' && an.w === right.id)).toBe(true);
    // Run ends: at the garage's corners on the outside face (the T's), on the centerline at the T, and at
    // the wall's far end; the inside face runs on past the garage's T to that far end.
    const runs = garagePlan();
    const [top, mid, low] = runs.walls.filter((w) => w.a.x === 480 && w.b.x === 480).sort((m, n) => m.a.y - n.a.y);
    expect([top.b, mid.b, low.b]).toEqual([P(480, 72), P(480, 312), P(480, 360)]);
    runs.dimensions![0].anchors = [
      { k: 'wend', w: top.id, end: 'b', side: -1 },
      { k: 'wend', w: mid.id, end: 'b', side: 1 },
      { k: 'wend', w: mid.id, end: 'b', side: 0 },
      { k: 'wend', w: low.id, end: 'b', side: -1 },
    ];
    const merged = wholeForm(runs);
    expect(resolved(merged)).toEqual(resolved(runs));
    expect(merged.dimensions![0].anchors!.map((an) => (an!.k === 'wend' ? `wend ${an!.end}` : an!.k))).toEqual(['wpt', 'wend b', 'wpt', 'wend b']);
  });
});

describe('geometry keys for comparing the forms', () => {
  it('compare polygons from any start, and runs however they were cut', () => {
    expect(polyKey([P(0, 0), P(10, 0), P(10, 10)])).toBe(polyKey([P(10, 10), P(0, 0), P(10, 0)]));
    expect(polyKey([P(0, 0), P(5, 0), P(10, 0), P(10, 10)], { collinear: false })).toBe(polyKey([P(0, 0), P(10, 0), P(10, 10)]));
    expect(segKey(P(0, 0), P(1, 2))).toBe(segKey(P(1, 2), P(0, 0)));
    const joined = joinSegments([
      { a: P(0, 0), b: P(120, 0) },
      { a: P(240, 0), b: P(120, 0) },
      { a: P(300, 0), b: P(360, 0) },
      { a: P(0, 10), b: P(0, 50) },
    ]);
    expect(sortedKeys(joined)).toEqual(
      sortedKeys([
        { a: P(0, 0), b: P(240, 0) },
        { a: P(300, 0), b: P(360, 0) },
        { a: P(0, 10), b: P(0, 50) },
      ]),
    );
  });

  it('gives feature code a running app around a fixture store', async () => {
    const { whole } = await bothForms(ellPlan, { registries: false });
    const app = fixtureApp(whole);
    expect(app.store).toBe(whole);
    expect(app.levelId).toBe('L1');
    expect(app.editor.zoom).toBe(1);
    expect(getApp()).toBe(app);
  });
});
