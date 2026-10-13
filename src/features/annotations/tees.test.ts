// Dimensions on whole walls at T-junctions (Chief keeps a wall whole where
// another wall's end meets its middle): Auto Exterior and Auto Room
// Dimensions, temporary dimensions, the snap points of the dimension tools,
// what a drawn dimension line locates, End-to-End on a wall and typing a
// wall length into a dimension give the same results for a plan split at its
// T's (as older plans have it: addSplitWall) and for the same plan with those
// walls whole, compared by geometry (core/tee-fixtures.ts), never by wall id.

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { add, closestOnSegment, dist, dot, labelPoint, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { emptyPlan, PlanStore, type PlanData, type Wall } from '../../core/model';
import { entityTypes } from '../../core/registry';
import { addSplitWall, bothForms, FIXTURES, fixtureApp, joinSegments, ptKey, segKey, sortedKeys, wholeForm, type PlanBuilder } from '../../core/tee-fixtures';
import '../walls/index';
import { outlinePolygon } from '../walls/pieces';
import { buildAnchorWorld, faceLines, resolveAnchor, snapCandidates, walkRun, wallU, type AnchorWorld } from './anchors';
import type { NewDimension } from './autodims';
import { resolvedPoints } from './data';
import { applyWallResize, wallResizeFor } from './dim-entity';
import { exteriorSides } from './dimlocate';
import { measureAxis } from './dimgeom';
import { endToEndDim, exteriorDimsFor, roomDimsFor } from './dim-tools';
import { locateAlong, type LocateInput } from './locate';
import { objectTempDims, openingTempDims } from './tempdims';
import { DEFAULT_LOCATE, type DimAnchor, type Dimension } from './types';

const P = (x: number, y: number): Vec2 => ({ x, y });
const r2 = (x: number): string => (Math.round(x * 100) / 100 + 0).toFixed(2);

function worldOf(store: PlanStore, levelId: string): AnchorWorld {
  return buildAnchorWorld(store.data, levelId, store.outlines(levelId));
}

/** A dimension by where it is: kind, line, points (with the kind of anchor locating each) and room. */
function dimKey(dim: Pick<Dimension, 'kind' | 'a' | 'b' | 'mid' | 'dir' | 'offset' | 'anchors' | 'autoRoom' | 'textPos'>): string {
  const pts = [dim.a, ...(dim.mid ?? []), dim.b];
  const u = measureAxis(dim.kind, dim.a, dim.b, dim.dir);
  const line = dot(dim.a, perp(u)) + dim.offset;
  const marks = pts.map((p, i) => `${ptKey(p)}${dim.anchors?.[i] ? `:${dim.anchors[i]!.k}` : ''}`);
  return `${dim.kind}|${dim.dir ?? ''}|${r2(line)}|${marks.join(' ')}|${dim.autoRoom ?? ''}|${dim.textPos ?? ''}`;
}

/** Every anchor of the dimensions resolves to its point in the plan it was made for. */
function expectAnchored(world: AnchorWorld, dims: NewDimension[]): void {
  for (const dim of dims) {
    const pts = [dim.a, ...(dim.mid ?? []), dim.b];
    dim.anchors?.forEach((an, i) => {
      if (!an) return;
      const p = resolveAnchor(world, an);
      expect(p, JSON.stringify(an)).not.toBeNull();
      expect(dist(p!, pts[i]), JSON.stringify(an)).toBeLessThan(0.01);
    });
  }
}

const levelsOf = (store: PlanStore): string[] => store.data.levels.filter((l) => store.wallsOn(l.id).length).map((l) => l.id);

/** A 240" x 180" box with a wall at x = 120 teeing into the top and bottom, and one from it to the right at y = 90, with doors and windows. */
function ellLike(): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addSplitWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 96);
  addSplitWall(d, 'L1', P(120, 90), P(240, 90), 4.5, 96);
  const on = (at: Vec2): string => d.walls.find((w) => Math.abs(dist(w.a, at) + dist(at, w.b) - dist(w.a, w.b)) < 0.01)!.id;
  const off = (at: Vec2): number => dist(d.walls.find((w) => w.id === on(at))!.a, at);
  d.openings.push(
    { id: 'win1', wallId: on(P(60, 0)), kind: 'window', offset: off(P(60, 0)), width: 36, height: 48, sill: 32 },
    { id: 'win2', wallId: on(P(180, 0)), kind: 'window', offset: off(P(180, 0)), width: 30, height: 48, sill: 32 },
    { id: 'win3', wallId: on(P(240, 140)), kind: 'window', offset: off(P(240, 140)), width: 30, height: 48, sill: 32 },
    { id: 'door1', wallId: on(P(180, 180)), kind: 'door', offset: off(P(180, 180)), width: 32, height: 80, sill: 0 },
  );
  return stableWallIds(d);
}

/** Wall ids w1, w2, ... in drawing order. */
function stableWallIds(d: PlanData): PlanData {
  const ids = new Map(d.walls.map((w, i) => [w.id, `w${i + 1}`]));
  for (const w of d.walls) w.id = ids.get(w.id)!;
  for (const o of d.openings) o.wallId = ids.get(o.wallId)!;
  return d;
}

/**
 * A 240" x 180" box whose top wall steps (120" high to x = 60, 96" on), with
 * a wall teeing into the 96" part from below at x = 120 and a garden wall
 * from above at x = 180. The plain joint at x = 60 stays in the whole form,
 * so runs cross it onto a whole wall with T's further along.
 */
function steppedPlan(): PlanData {
  const d = emptyPlan();
  addSplitWall(d, 'L1', P(0, 0), P(60, 0), 6, 120);
  const pts = [P(60, 0), P(240, 0), P(240, 180), P(0, 180), P(0, 0)];
  for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[i + 1], 6, 96);
  addSplitWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 96);
  addSplitWall(d, 'L1', P(180, 0), P(180, -60), 4.5, 48);
  const on = (at: Vec2): Wall => d.walls.find((w) => Math.abs(dist(w.a, at) + dist(at, w.b) - dist(w.a, w.b)) < 0.01)!;
  const place = (id: string, at: Vec2, width: number): void => {
    const w = on(at);
    d.openings.push({ id, wallId: w.id, kind: 'window', offset: dist(w.a, at), width, height: 48, sill: 32 });
  };
  place('win1', P(30, 0), 24);
  place('win2', P(210, 0), 24);
  place('win3', P(150, 0), 20);
  return stableWallIds(d);
}

/** The fixtures and the plans of this file every parity test runs on. */
const PLANS: Record<string, PlanBuilder> = { ...FIXTURES, stepped: steppedPlan };

describe('auto dimensions on whole walls', () => {
  for (const [name, builder] of Object.entries(PLANS)) {
    it(`${name}: Auto Exterior Dimensions are the same rows and points`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const levelId of levelsOf(split)) {
        const s = exteriorDimsFor(split.data, levelId);
        const w = exteriorDimsFor(whole.data, levelId);
        expect(w.map(dimKey).sort(), levelId).toEqual(s.map(dimKey).sort());
        expectAnchored(worldOf(split, levelId), s);
        expectAnchored(worldOf(whole, levelId), w);
      }
    });

    it(`${name}: Auto Room Dimensions stay within each room`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const levelId of levelsOf(split)) {
        const s = roomDimsFor(split.data, levelId, null);
        const w = roomDimsFor(whole.data, levelId, null);
        expect(w.map(dimKey).sort(), levelId).toEqual(s.map(dimKey).sort());
        expectAnchored(worldOf(split, levelId), s);
        expectAnchored(worldOf(whole, levelId), w);
      }
    });
  }

  it('room dimensions follow a wall that tees into another when it moves along it', async () => {
    const { split, whole } = await bothForms(ellLike, { registries: false });
    const rows = (store: PlanStore): string[] => {
      // Kept as drawn dimensions (Auto Refresh would make them again): their anchors follow the walls.
      store.commit((d) => {
        d.dimensions = roomDimsFor(d, 'L1', null).map(({ auto: _a, autoKind: _k, autoRoom: _r, autoAt: _t, ...x }, i) => ({ ...x, id: `d${i}` }));
      });
      // The wall at x = 120 moves 12" right (as dragging it does), along the top and bottom walls it tees into.
      const wallType = entityTypes.get('wall')!;
      store.commit((d) => {
        const moving = d.walls.filter((w) => w.a.x === 120 && w.b.x === 120).map((w) => ({ type: 'wall', id: w.id }));
        for (const m of moving) wallType.translate!(d, m.id, P(12, 0), moving);
      });
      return store.data.dimensions!.map(dimKey).sort();
    };
    const s = rows(split);
    expect(rows(whole)).toEqual(s);
    // The rooms either side of it are measured to its new faces.
    expect(s.some((k) => k.includes('129.75,'))).toBe(true);
  });
});

describe('wall runs onto whole walls', () => {
  for (const [name, builder] of Object.entries(PLANS)) {
    it(`${name}: a wall in both forms locates the same run ends`, async () => {
      // A dimension point stored on a wall the merge leaves alone (as an old plan has it) stays where it was.
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const levelId of levelsOf(split)) {
        const ws = worldOf(split, levelId);
        const ww = worldOf(whole, levelId);
        for (const w of split.wallsOn(levelId)) {
          const kept = whole.wallsOn(levelId).find((x) => dist(x.a, w.a) < 0.01 && dist(x.b, w.b) < 0.01);
          if (!kept) continue;
          for (const end of ['a', 'b'] as const) {
            for (const side of [1, 0, -1] as const) {
              const at = (world: AnchorWorld, id: string): string => ptKey(resolveAnchor(world, { k: 'wend', w: id, end, side })!);
              expect(at(ww, kept.id), `${w.id} ${end} ${side}`).toBe(at(ws, w.id));
            }
          }
        }
      }
    });
  }

  it('a run crossing a plain joint stops at the first T on the whole wall past it', async () => {
    const { split, whole } = await bothForms(steppedPlan, { registries: false });
    // The 120" part of the top wall is kept; the 96" part is one wall in the whole form.
    expect(whole.wallsOn('L1').length).toBeLessThan(split.wallsOn('L1').length);
    for (const store of [split, whole]) {
      const world = worldOf(store, 'L1');
      const A = store.wallsOn('L1').find((w) => w.a.x === 0 && w.a.y === 0 && w.b.x === 60)!;
      // Inside: the face of the wall teeing in from below; outside: the garden wall's; centerline: the first T.
      expect(ptKey(walkRun(world.ix, A, 'b', 1).point)).toBe(ptKey(P(117.75, 3)));
      expect(ptKey(walkRun(world.ix, A, 'b', -1).point)).toBe(ptKey(P(177.75, -3)));
      expect(ptKey(walkRun(world.ix, A, 'b', 0).point)).toBe(ptKey(P(120, 0)));
    }
  });
});

describe('temporary dimensions on whole walls', () => {
  for (const [name, builder] of Object.entries(PLANS)) {
    it(`${name}: a door or window measures to the same corners and openings`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      const temps = (store: PlanStore, id: string, side: 1 | -1): string[] => {
        const o = store.opening(id)!;
        const levelId = store.wall(o.wallId)!.levelId;
        return openingTempDims(worldOf(store, levelId).ix, o, store.openingsOn(levelId), side)
          .map((t) => `${segKey(t.a, t.b)}|${r2(t.value)}|${ptKey(t.dir)}`)
          .sort();
      };
      for (const o of split.data.openings) {
        for (const side of [1, -1] as const) expect(temps(whole, o.id, side), `${o.id} ${side}`).toEqual(temps(split, o.id, side));
      }
    });

    it(`${name}: an object measures to the same wall surfaces`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      const polys = (store: PlanStore, levelId: string): Vec2[][] => {
        const outlines = store.outlines(levelId);
        return store.wallsOn(levelId).map((w) => outlinePolygon(w, outlines.get(w.id)!));
      };
      for (const levelId of levelsOf(split)) {
        for (const r of split.rooms(levelId)) {
          const p = labelPoint(r.inner);
          const o = { id: 'obj', levelId, catalogId: 'shape-box', x: p.x, y: p.y, rotation: 0, width: 24, depth: 18, height: 30, elevation: 0 };
          const key = (store: PlanStore): string[] => objectTempDims(o, polys(store, levelId)).map((t) => `${segKey(t.a, t.b)}|${r2(t.value)}`).sort();
          expect(key(whole)).toEqual(key(split));
        }
      }
    });
  }
});

describe('dimension tool snaps on whole walls', () => {
  for (const [name, builder] of Object.entries(PLANS)) {
    it(`${name}: the same corners and wall surfaces`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const levelId of levelsOf(split)) {
        const key = (store: PlanStore): string[] => {
          const world = worldOf(store, levelId);
          return snapCandidates(world)
            .filter((c) => c.kind === 'joint' || c.kind === 'corner')
            .map((c) => {
              // Each corner resolves to where it is.
              expect(dist(resolveAnchor(world, c.anchor)!, c.p)).toBeLessThan(0.01);
              return `${c.kind}|${ptKey(c.p)}`;
            })
            .sort();
        };
        expect(key(whole), levelId).toEqual(key(split));
        // Wall surfaces, interrupted where walls meet them.
        const faces = (store: PlanStore): string[] => sortedKeys(joinSegments(faceLines(worldOf(store, levelId))));
        expect(faces(whole), levelId).toEqual(faces(split));
      }
    });
  }
});

/** The Locate input of a level (as dimlocate.locateInput builds it for the app). */
function locateInputOf(store: PlanStore, levelId: string): LocateInput {
  return { world: worldOf(store, levelId), exterior: exteriorSides(store, levelId) };
}

describe('locating along a dimension line on whole walls', () => {
  for (const [name, builder] of Object.entries(PLANS)) {
    it(`${name}: lines across the rooms and along the walls locate the same points`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const levelId of levelsOf(split)) {
        const walls = split.wallsOn(levelId);
        const xs = walls.flatMap((w) => [w.a.x, w.b.x]);
        const ys = walls.flatMap((w) => [w.a.y, w.b.y]);
        const lines: [Vec2, Vec2][] = [];
        for (const r of split.rooms(levelId)) {
          const p = labelPoint(r.inner);
          lines.push([P(Math.min(...xs) - 48, p.y), P(Math.max(...xs) + 48, p.y)], [P(p.x, Math.min(...ys) - 48), P(p.x, Math.max(...ys) + 48)]);
        }
        // Along each wall (piece), 10" off its centerline on each side.
        for (const w of walls) {
          const u = norm(sub(w.b, w.a));
          for (const s of [1, -1]) lines.push([add(sub(w.a, scale(u, 30)), scale(perp(u), s * 10)), add(add(w.b, scale(u, 30)), scale(perp(u), s * 10))]);
        }
        const si = locateInputOf(split, levelId);
        const wi = locateInputOf(whole, levelId);
        for (const [S, E] of lines) {
          for (const tool of ['manual', 'centerline', 'interior'] as const) {
            const key = (input: LocateInput): string[] =>
              locateAlong(input, S, E, DEFAULT_LOCATE[tool], 24).map((l) => `${ptKey(l.p)}${l.anchor ? `:${l.anchor.k}` : ''}${l.center ? 'c' : ''}`);
            expect(key(wi), `${tool} ${ptKey(S)} -> ${ptKey(E)}`).toEqual(key(si));
          }
        }
      }
    });

    it(`${name}: End-to-End on a wall dimensions the same run`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const levelId of levelsOf(split)) {
        for (const piece of split.wallsOn(levelId)) {
          const u = norm(sub(piece.b, piece.a));
          for (const s of [1, -1]) {
            // A click just off the middle of each piece, on each side.
            const p = add(scale(add(piece.a, piece.b), 0.5), scale(perp(u), s * (piece.thickness / 2 + 1)));
            const key = (store: PlanStore): string => {
              const app = fixtureApp(store, levelId);
              const w = store.wallsOn(levelId).reduce((m, x) => (closestOnSegment(p, x.a, x.b).d < closestOnSegment(p, m.a, m.b).d ? x : m));
              const dim = endToEndDim(app, w, dot(sub(p, w.a), perp(wallU(w))) >= 0 ? 1 : -1, p);
              if (dim) expectAnchored(worldOf(store, levelId), [dim]);
              return dim ? dimKey(dim) : 'none';
            };
            expect(key(whole), `${piece.id} ${s}`).toEqual(key(split));
          }
        }
      }
    });
  }
});

describe('typing a wall length into a dimension on whole walls', () => {
  function load(d: PlanData): PlanStore {
    const s = new PlanStore();
    s.load(d);
    return s;
  }

  /** The 'wend' anchor of the wall corner at p, the wall along p -> q when one has a corner there. */
  function cornerAt(world: AnchorWorld, p: Vec2, q: Vec2): DimAnchor {
    const along = norm(sub(q, p));
    let best: { an: DimAnchor; par: boolean } | null = null;
    for (const w of world.ix.walls.values()) {
      for (const end of ['a', 'b'] as const) {
        for (const side of [1, -1] as const) {
          const r = walkRun(world.ix, w, end, side);
          if (r.wall.id !== w.id || dist(r.point, p) > 0.01) continue;
          const par = Math.abs(dot(wallU(w), along)) > 0.99;
          if (!best || (par && !best.par)) best = { an: { k: 'wend', w: w.id, end, side }, par };
        }
      }
    }
    if (!best) throw new Error(`No corner at ${ptKey(p)}`);
    return best.an;
  }

  /** Resize what a dimension from p to q (anchored at the corners there, or by `anchors`) measures to `target`; the walls after, joined into runs. */
  function resize(store: PlanStore, p: Vec2, q: Vec2, target: number, anchors?: (world: AnchorWorld) => DimAnchor[]): { value: number; walls: string[] } | null {
    const world = worldOf(store, 'L1');
    const dim: Dimension = { id: 'dim', levelId: 'L1', kind: 'aligned', a: p, b: q, offset: 24, anchors: anchors?.(world) ?? [cornerAt(world, p, q), cornerAt(world, q, p)] };
    store.commit((d) => (d.dimensions = [dim]));
    const r = wallResizeFor(world, dim, resolvedPoints(dim, world));
    if (!r) return null;
    applyWallResize({ store, levelId: 'L1' } as unknown as App, r, target);
    const after = store.data.dimensions![0];
    return { value: Math.round(dist(after.a, after.b) * 100) / 100, walls: sortedKeys(joinSegments(store.wallsOn('L1'))) };
  }

  const cases: { what: string; p: Vec2; q: Vec2; target: number }[] = [
    // The wall at x = 120 from its foot to where it tees into the top wall (inside faces): the top wall moves up.
    { what: 'a wall teeing into another (the other wall moves, the T stays)', p: P(117.75, 177), q: P(117.75, 3), target: 198 },
    // The top wall's inside face from the left corner to the T: the wall at x = 120 moves along it.
    { what: 'a wall from its corner to a T (the wall at the T moves)', p: P(3, 3), q: P(117.75, 3), target: 102 },
    // The other way round: the corner wall moves.
    { what: 'a wall from a T to its corner (the corner wall moves)', p: P(122.25, 3), q: P(237, 3), target: 120 },
    // The right wall's inside face from the y = 90 wall's T down to the corner: the bottom wall moves.
    { what: 'a wall between a T and the corner below', p: P(237, 92.25), q: P(237, 177), target: 96 },
  ];
  for (const c of cases) {
    it(c.what, async () => {
      const { split, whole } = await bothForms(ellLike, { registries: false });
      const s = resize(split, c.p, c.q, c.target);
      expect(s).not.toBeNull();
      expect(s!.value).toBeCloseTo(c.target);
      expect(resize(whole, c.p, c.q, c.target)).toEqual(s);
    });
  }

  it('measures the same wall between two T stems on one side', () => {
    // The top wall with two walls teeing into it from below at x = 80 and x = 160.
    const d = emptyPlan();
    const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
    for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    addSplitWall(d, 'L1', P(80, 0), P(80, 180), 4, 96);
    addSplitWall(d, 'L1', P(160, 0), P(160, 180), 4, 96);
    const split = load(d);
    const whole = load(wholeForm(d));
    expect(whole.wallsOn('L1').length).toBeLessThan(split.wallsOn('L1').length);
    const s = resize(split, P(82, 3), P(158, 3), 88);
    expect(s).not.toBeNull();
    expect(resize(whole, P(82, 3), P(158, 3), 88)).toEqual(s);
  });

  it('resizes a run stored on a wall that crosses a plain joint onto a whole wall', async () => {
    // Both points on the 120" part of the stepped top wall, its end b walking past the step to the T at x = 120.
    const { split, whole } = await bothForms(steppedPlan, { registries: false });
    const anchors = (world: AnchorWorld): DimAnchor[] => {
      const A = [...world.ix.walls.values()].find((w) => w.a.x === 0 && w.a.y === 0 && w.b.x === 60)!;
      return [
        { k: 'wend', w: A.id, end: 'a', side: 1 },
        { k: 'wend', w: A.id, end: 'b', side: 1 },
      ];
    };
    const s = resize(split, P(3, 3), P(117.75, 3), 102, anchors);
    expect(s).not.toBeNull();
    expect(s!.value).toBeCloseTo(102);
    expect(resize(whole, P(3, 3), P(117.75, 3), 102, anchors)).toEqual(s);
  });

  it('is not offered across a T on the measured face', async () => {
    // The top wall's inside face from corner to corner passes the T at x = 120 (split: two pieces).
    const { split, whole } = await bothForms(ellLike, { registries: false });
    expect(resize(split, P(3, 3), P(237, 3), 240)).toBeNull();
    expect(resize(whole, P(3, 3), P(237, 3), 240)).toBeNull();
  });
});
