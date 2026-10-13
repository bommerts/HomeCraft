// Foundations on whole walls at T-junctions (Chief keeps a wall whole where
// another wall's end meets its middle): every fixture of core/tee-fixtures.ts
// gets the same foundation in its split and whole forms, compared by
// geometry (lines, generated walls, footings, rooms, plan drawing, 3D and
// materials list).

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { buildScene } from '../../core/build3d';
import { DrawingBuilder, type Prim } from '../../core/drawing';
import { closestOnSegment, type Vec2 } from '../../core/geometry';
import { PlanStore, setAutoMergeCollinearWalls, type PlanData, type Wall } from '../../core/model';
import { drawers, propsProviders, type Field, type PropSection } from '../../core/registry';
import { bothForms, ellPlan, FIXTURES, fixtureApp, garagePlan, joinSegments, polyKey, ptKey, segKey, sortedKeys, type PlanBuilder } from '../../core/tee-fixtures';
import { footingOutlines, footingPolygon } from './build3d';
import { foundationEstimate } from './estimate';
import { applyFoundation, foundationSegments } from './generate';
import { firstFloor, foundationLevel, foundationOf, type FoundationType } from './model';

const P = (x: number, y: number): Vec2 => ({ x, y });
const r2 = (x: number): number => Math.round(x * 100) / 100 + 0;

/** What the foundation makes on a plan, keyed by where it is. */
function outputs(store: PlanStore): Record<string, unknown> {
  const d = store.data;
  const f = foundationOf(d);
  const floor1 = firstFloor(d)!;
  const level = foundationLevel(d);
  const lines = foundationSegments(d, floor1.id, f.wallThickness)
    .map((s) => `${segKey(s.a, s.b)}${s.exterior ? ' exterior' : ''}${s.garage ? ' garage' : ''}`)
    .sort();
  const walls = level ? store.wallsOn(level.id).map((w) => `${segKey(w.a, w.b)} ${w.thickness} ${w.height} ${w.kind}${w.foundationAuto ? ' auto' : ''}`).sort() : [];
  const rooms = level
    ? store
        .rooms(level.id)
        .map((r) => `${polyKey(r.center)} ${r.tag?.name ?? ''} ${r.tag?.type ?? ''} ${d.materials[`${r.tag?.id}:floor`] ?? ''}`)
        .sort()
    : [];
  const footings = level ? [...footingOutlines(store, level.id)].map(([id, fo]) => polyKey(footingPolygon(store, store.wall(id)!, fo))).sort() : [];
  const estimate = foundationEstimate(d)
    .map((l) => `${l.code} ${l.qty} ${l.notes ?? ''}`)
    .sort();
  const levels = d.levels.map((l) => `${l.name} ${l.kind} ${l.elevation} ${l.height}`);
  return { lines, walls, rooms, footings, estimate, levels, grade: d.settings.grade };
}

/** A plan primitive by its geometry (a polyline the same either way round). */
function primKey(p: Prim): string {
  if (p.k === 'poly') {
    if (p.closed) return `${p.layer} polygon ${polyKey(p.pts)}`;
    const fwd = p.pts.map(ptKey).join(' ');
    const back = [...p.pts].reverse().map(ptKey).join(' ');
    return `${p.layer} poly ${fwd < back ? fwd : back}`;
  }
  if (p.k === 'arc') return `${p.layer} arc ${ptKey(p.c)} ${r2(p.r)}`;
  return `${p.layer} ${p.k}`;
}

/** The foundation's plan primitives on every level (the foundation and footings layers). */
function prims(store: PlanStore): Prim[] {
  const app = fixtureApp(store);
  const out: Prim[] = [];
  for (const level of store.data.levels) {
    const db = new DrawingBuilder();
    for (const id of ['walls', 'foundation']) drawers.get(id)!.draw(app, db, level, { ghost: false, print: false, zoom: 1 });
    for (const p of db.prims) if (p.layer === 'foundation' || p.layer === 'footings') out.push(p);
  }
  return out;
}

const plan2d = (store: PlanStore): string[] => prims(store).map(primKey).sort();

/** Volume and surface area of a mesh (world space). */
function measure(mesh: THREE.Mesh): { volume: number; area: number } {
  const geo = mesh.geometry as THREE.BufferGeometry;
  const pos = geo.getAttribute('position');
  const idx = geo.index;
  const n = idx ? idx.count : pos.count;
  const v = (i: number): THREE.Vector3 => new THREE.Vector3().fromBufferAttribute(pos, idx ? idx.getX(i) : i).applyMatrix4(mesh.matrixWorld);
  let volume = 0;
  let area = 0;
  for (let i = 0; i + 2 < n; i += 3) {
    const a = v(i);
    const b = v(i + 1);
    const c = v(i + 2);
    volume += a.dot(new THREE.Vector3().crossVectors(b, c)) / 6;
    area += new THREE.Vector3().crossVectors(b.clone().sub(a), c.clone().sub(a)).length() / 2;
  }
  return { volume: Math.abs(volume), area };
}

/** The foundation's 3D meshes (foundation and footings layers, and the foundation builder's floors). */
function meshes(store: PlanStore): THREE.Mesh[] {
  const { root } = buildScene(fixtureApp(store));
  const out: THREE.Mesh[] = [];
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const layer = mesh.userData.layer as string;
    if (layer === 'foundation' || layer === 'footings' || mesh.userData.builder === 'foundation') out.push(mesh);
  });
  return out;
}

const materialOf = (mesh: THREE.Mesh): string => (Array.isArray(mesh.material) ? mesh.material.map((m) => m.name).join('+') : mesh.material.name);

/** The foundation's 3D model: volume and area per layer and material. */
function model3d(store: PlanStore): Record<string, number> {
  const out: Record<string, number> = {};
  for (const mesh of meshes(store)) {
    const { volume, area } = measure(mesh);
    const k = `${mesh.userData.layer} ${materialOf(mesh)}`;
    out[`${k} volume`] = r2((out[`${k} volume`] ?? 0) + volume);
    out[`${k} area`] = r2((out[`${k} area`] ?? 0) + area);
  }
  return out;
}

const TYPES: FoundationType[] = ['crawlspace', 'basement', 'slab', 'piers'];

function setType(store: PlanStore, type: FoundationType): void {
  if (foundationOf(store.data).type !== type) store.commit((d) => applyFoundation(d, { ...foundationOf(d), type }));
}

/**
 * Type the drawn walls of the split form as the whole walls they are pieces
 * of, by hand in both forms. Chief gives a wall one type over its whole
 * length (a wall exterior along part of it is exterior throughout: wall
 * types), so where the split form typed its pieces apart the rooms' inside
 * faces differ by design (the garage's slab follows its inside face).
 */
function sameWallTypes(split: PlanStore, whole: PlanStore): void {
  const drawn = (d: PlanData, w: Wall): boolean => d.levels.find((l) => l.id === w.levelId)?.kind === 'floor';
  const host = (w: Wall): Wall | undefined =>
    whole.data.walls.find((x) => x.levelId === w.levelId && drawn(whole.data, x) && closestOnSegment(w.a, x.a, x.b).d < 0.01 && closestOnSegment(w.b, x.a, x.b).d < 0.01);
  const types = new Map(split.data.walls.map((w) => [w.id, host(w)]));
  split.commit((d) => {
    for (const w of d.walls) {
      const h = types.get(w.id);
      if (!h || !drawn(d, w)) continue;
      Object.assign(w, { typeId: h.typeId, thickness: h.thickness, extSide: h.extSide, reverseLayers: h.reverseLayers });
      delete w.typeAuto;
    }
  });
  whole.commit((d) => {
    for (const w of d.walls) if (drawn(d, w)) delete w.typeAuto;
  });
}

/** Ids of the generated foundation walls. */
const generatedIds = (s: PlanStore): string[] =>
  s.data.walls
    .filter((w) => w.foundationAuto)
    .map((w) => w.id)
    .sort();

/** Both forms of a fixture, typed alike (sameWallTypes). */
async function forms(builder: PlanBuilder): Promise<{ split: PlanStore; whole: PlanStore }> {
  const f = await bothForms(builder);
  sameWallTypes(f.split, f.whole);
  return f;
}

describe('foundations in the split and whole forms of the T fixtures', () => {
  for (const name of Object.keys(FIXTURES)) {
    it(`${name}: the same lines, walls, footings, rooms and materials list for every type`, async () => {
      const { split, whole } = await forms(FIXTURES[name]);
      for (const type of TYPES) {
        setType(split, type);
        setType(whole, type);
        expect({ type, ...outputs(whole) }).toEqual({ type, ...outputs(split) });
        // The generated walls stay as they are (same ids) through an edit that changes nothing.
        const ids = [generatedIds(split), generatedIds(whole)];
        split.commit(() => {});
        whole.commit(() => {});
        expect({ type, ids: [generatedIds(split), generatedIds(whole)] }).toEqual({ type, ids });
      }
    });

    it(`${name}: the same plan drawing and 3D model for every type`, async () => {
      const { split, whole } = await forms(FIXTURES[name]);
      for (const type of TYPES) {
        setType(split, type);
        setType(whole, type);
        expect({ type, plan: plan2d(whole) }).toEqual({ type, plan: plan2d(split) });
        expect({ type, model: model3d(whole) }).toEqual({ type, model: model3d(split) });
      }
    });
  }

  it('garage, typed as loaded: only the garage slab differs, following the garage inside the thicker whole wall', async () => {
    const { split, whole } = await bothForms(garagePlan);
    const slabArea = (s: PlanStore): number => {
      const garage = s.rooms('L1').find((r) => r.tag?.type === 'garage')!;
      return garage.area;
    };
    // The house's right wall is one exterior type over its whole length (7 3/16"), the piece beside the garage interior (4 1/2").
    expect(slabArea(split) - slabArea(whole)).toBeCloseTo(((7.1875 - 4.5) / 2) * (240 - 7.1875), 1);
    const slab = (s: PlanStore): number => Number(foundationEstimate(s.data).find((l) => l.code === 'concrete-slab')!.notes!.split(' ')[0]);
    expect(slab(whole)).toBe(Math.ceil(slabArea(whole) / 144));
    expect(slab(split)).toBe(Math.ceil(slabArea(split) / 144));
    const garageSlab = /^(concrete-slab|wire-mesh|vapor-barrier-6mil) /;
    const rest = (s: PlanStore): Record<string, unknown> => {
      const o = outputs(s);
      return { ...o, estimate: (o.estimate as string[]).filter((l) => !garageSlab.test(l)) };
    };
    expect(rest(whole)).toEqual(rest(split));
  });

  it('a split fixture loaded with Auto Merge Collinear Walls gets the whole form’s foundation', async () => {
    for (const name of Object.keys(FIXTURES)) {
      const { whole } = await bothForms(FIXTURES[name]);
      setAutoMergeCollinearWalls(true);
      try {
        const merged = new PlanStore();
        merged.load(FIXTURES[name]());
        expect({ name, ...outputs(merged) }).toEqual({ name, ...outputs(whole) });
      } finally {
        setAutoMergeCollinearWalls(false);
      }
    }
  });
});

describe('footings under bearing walls kept whole at a T', () => {
  /** The ell with its x = 120 wall (a wall tees into it) and its right wall (part exterior) marked as bearing. */
  const bearingEll = (): PlanData => {
    const d = ellPlan();
    for (const w of d.walls) if (w.a.x === w.b.x && (w.a.x === 120 || w.a.x === 240)) w.bearingFooting = true;
    return d;
  };

  it('gets the same footing lines, walls and slab footings in both forms', async () => {
    const { split, whole } = await forms(bearingEll);
    const bearing = (s: PlanStore): string[] =>
      sortedKeys(joinSegments(foundationSegments(s.data, 'L1', 8).filter((x) => !x.exterior && !x.garage)));
    // Under all of x = 120, and under the right wall beside the wing only (the outside part has its stem wall).
    expect(bearing(whole)).toEqual([segKey(P(120, 0.41), P(120, 179.59)), segKey(P(239.59, 60.41), P(239.59, 179.59))].sort());
    expect(bearing(split)).toEqual(bearing(whole));
    expect(outputs(whole)).toEqual(outputs(split));
    for (const type of ['slab', 'piers'] as const) {
      setType(split, type);
      setType(whole, type);
      expect({ type, ...outputs(whole), plan: plan2d(whole), model: model3d(whole) }).toEqual({ type, ...outputs(split), plan: plan2d(split), model: model3d(split) });
    }
  });

  it('offers the Create wall/footing below check box for a whole wall with house rooms on both sides along part of it', async () => {
    const { split, whole } = await bothForms(ellPlan);
    const panel = (s: PlanStore, w: Wall): Field[] => {
      const app = fixtureApp(s);
      const out = propsProviders.get('foundation-bearing')!.sections(app, { type: 'wall', id: w.id }) as PropSection | null;
      return out?.fields ?? [];
    };
    const labels = (fields: Field[]): string[] => fields.map((f) => `${f.label}${f.kind === 'info' ? `: ${f.value}` : ''}`);
    const along = (s: PlanStore, x: number): Wall[] => s.wallsOn('L1').filter((w) => w.a.x === x && w.b.x === x);
    // The right wall: exterior above the wing, between the kitchen or bedroom 2 and bedroom 1 beside it.
    const [right] = along(whole, 240);
    expect(labels(panel(whole, right))).toEqual(['Footing: The foundation runs under part of this wall.', 'Create wall/footing below', 'Note: A foundation wall with a footing is built below it.']);
    const pieces = along(split, 240).map((w) => labels(panel(split, w))[0]);
    expect(pieces.sort()).toEqual(['Create wall/footing below', 'Create wall/footing below', 'Footing: The foundation runs under this wall.']);
    // x = 120 has house rooms on both sides all along.
    const [mid] = along(whole, 120);
    expect(labels(panel(whole, mid))[0]).toBe('Create wall/footing below');
    // The top wall is exterior all along.
    const top = whole.wallsOn('L1').find((w) => w.a.y === 0 && w.b.y === 0)!;
    expect(labels(panel(whole, top))).toEqual(['Footing: The foundation runs under this wall.']);
  });
});
