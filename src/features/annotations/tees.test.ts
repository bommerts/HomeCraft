// Dimensions on whole walls at T-junctions (Chief keeps a wall whole where
// another wall's end meets its middle): Auto Exterior and Auto Room
// Dimensions, temporary dimensions, the snap points of the dimension tools,
// what a drawn dimension line locates, End-to-End on a wall and typing a
// wall length into a dimension give the same results for a plan split at its
// T's (as addWall builds it) and for the same plan with those walls whole,
// compared by geometry (core/tee-fixtures.ts), never by wall id.

import { describe, expect, it } from 'vitest';
import { dist, dot, labelPoint, perp, type Vec2 } from '../../core/geometry';
import { addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { entityTypes } from '../../core/registry';
import { bothForms, FIXTURES, joinSegments, ptKey, segKey, sortedKeys } from '../../core/tee-fixtures';
import '../walls/index';
import { outlinePolygon } from '../walls/pieces';
import { buildAnchorWorld, faceLines, resolveAnchor, snapCandidates, type AnchorWorld } from './anchors';
import type { NewDimension } from './autodims';
import { measureAxis } from './dimgeom';
import { exteriorDimsFor, roomDimsFor } from './dim-tools';
import { objectTempDims, openingTempDims } from './tempdims';
import type { Dimension } from './types';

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
  for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addWall(d, 'L1', P(120, 0), P(120, 180), 4.5, 96);
  addWall(d, 'L1', P(120, 90), P(240, 90), 4.5, 96);
  const on = (at: Vec2): string => d.walls.find((w) => Math.abs(dist(w.a, at) + dist(at, w.b) - dist(w.a, w.b)) < 0.01)!.id;
  const off = (at: Vec2): number => dist(d.walls.find((w) => w.id === on(at))!.a, at);
  d.openings.push(
    { id: 'win1', wallId: on(P(60, 0)), kind: 'window', offset: off(P(60, 0)), width: 36, height: 48, sill: 32 },
    { id: 'win2', wallId: on(P(180, 0)), kind: 'window', offset: off(P(180, 0)), width: 30, height: 48, sill: 32 },
    { id: 'win3', wallId: on(P(240, 140)), kind: 'window', offset: off(P(240, 140)), width: 30, height: 48, sill: 32 },
    { id: 'door1', wallId: on(P(180, 180)), kind: 'door', offset: off(P(180, 180)), width: 32, height: 80, sill: 0 },
  );
  const ids = new Map(d.walls.map((w, i) => [w.id, `w${i + 1}`]));
  for (const w of d.walls) w.id = ids.get(w.id)!;
  for (const o of d.openings) o.wallId = ids.get(o.wallId)!;
  return d;
}

describe('auto dimensions on whole walls', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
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

describe('temporary dimensions on whole walls', () => {
  for (const [name, builder] of Object.entries(FIXTURES)) {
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
  for (const [name, builder] of Object.entries(FIXTURES)) {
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
