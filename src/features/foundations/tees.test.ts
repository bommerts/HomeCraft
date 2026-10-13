// Foundations on whole walls at T-junctions (Chief keeps a wall whole where
// another wall's end meets its middle): every fixture of core/tee-fixtures.ts
// gets the same foundation in its split and whole forms, compared by
// geometry (lines, generated walls, footings, rooms, plan drawing, 3D,
// materials list), and so do foundation walls drawn or generated whole.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import { buildScene } from '../../core/build3d';
import { DrawingBuilder, type Prim } from '../../core/drawing';
import { closestOnSegment, type Vec2 } from '../../core/geometry';
import { addLevel, addWall, emptyPlan, moveJoint, PlanStore, setAutoMergeCollinearWalls, type Opening, type PlanData, type Wall } from '../../core/model';
import { drawers, propsProviders, type Field, type PropSection } from '../../core/registry';
import { addSplitWall, bothForms, ellPlan, FIXTURES, fixtureApp, garagePlan, joinSegments, polyKey, ptKey, segKey, sortedKeys, wholeForm, type PlanBuilder } from '../../core/tee-fixtures';
import { buildAnchorWorld, resolveAnchor } from '../annotations/anchors';
import { footingOutlines, footingPolygon, outsideSides } from './build3d';
import { foundationEstimate } from './estimate';
import { applyFoundation, foundationSegments, wholeRuns, type FoundationSeg } from './generate';
import { firstFloor, foundationLevel, foundationOf, withDefaults, type FoundationType } from './model';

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

/**
 * The plan's lines with straight runs joined (a wall's face drawn in pieces
 * reads as one line) and its other strokes, per layer; fills left out (a
 * whole wall is one polygon where a split one is several).
 */
function strokes(store: PlanStore): string[] {
  const out: string[] = [];
  for (const layer of ['foundation', 'footings']) {
    const ps = prims(store).filter((p) => p.layer === layer && p.k === 'poly' && !p.fill);
    const lines = ps.filter((p) => p.k === 'poly' && p.pts.length === 2 && !p.closed) as { pts: Vec2[] }[];
    out.push(...sortedKeys(joinSegments(lines.map((p) => ({ a: p.pts[0], b: p.pts[1] })))).map((k) => `${layer} line ${k}`));
    out.push(...ps.filter((p) => p.k === 'poly' && (p.pts.length !== 2 || p.closed)).map(primKey));
  }
  return out.sort();
}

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

describe('foundation walls drawn whole at a T', () => {
  /** A 240" x 120" box of foundation walls with one from the middle of the top to the middle of the bottom, a door in it. */
  const drawnTee = (): PlanData => {
    const d = emptyPlan();
    d.foundation = withDefaults({ built: false, auto: false });
    // 30" high under a floor (so they carry sill plates and anchor bolts).
    d.levels[0].height = 30;
    addLevel(d, 'above');
    const box = [P(0, 0), P(240, 0), P(240, 120), P(0, 120)];
    for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', box[i], box[(i + 1) % 4], 8, 30, { kind: 'foundation' });
    const mid = addSplitWall(d, 'L1', P(120, 0), P(120, 120), 8, 30, { kind: 'foundation' });
    d.openings.push({ id: 'o1', wallId: mid.id, kind: 'door', offset: 60, width: 30, height: 24, sill: 0 });
    return d;
  };

  it('is counted per stretch between its T’s in the materials list', async () => {
    const plan = drawnTee();
    const split = new PlanStore();
    split.load(plan);
    const whole = new PlanStore();
    whole.load(wholeForm(plan));
    expect(split.wallsOn('L1')).toHaveLength(7);
    expect(whole.wallsOn('L1')).toHaveLength(5);
    const lines = (s: PlanStore): string[] => foundationEstimate(s.data).map((l) => `${l.code} ${l.qty}`);
    expect(lines(whole)).toContain('anchor-bolt 21');
    expect(lines(whole)).toEqual(lines(split));
  });

  it('is drawn as the pieces of a wall split there are: no end lines at the T, faces open where the walls meet', async () => {
    await bothForms(ellPlan);
    const plan = drawnTee();
    const split = new PlanStore();
    split.load(plan);
    const whole = new PlanStore();
    whole.load(wholeForm(plan));
    expect(strokes(whole)).toEqual(strokes(split));
  });
});

describe('generated foundation walls whole at a T', () => {
  /**
   * A foundation level under an empty Floor 1 (auto rebuild off): a 480" x
   * 360" box of generated stem walls with a wing teeing into its right wall
   * from y = 72 to y = 312, that wall whole or split at the T's.
   */
  const stemPlan = (whole: boolean): PlanData => {
    const d = emptyPlan();
    d.levels.unshift({ id: 'F', name: 'Foundation', height: 30, floorThickness: 4, kind: 'basement', elevation: 0 });
    d.foundation = withDefaults({ built: true, auto: false, type: 'crawlspace', levelId: 'F' });
    d.settings.grade = -19.5;
    let n = 0;
    const wall = (a: Vec2, b: Vec2): void => void d.walls.push({ id: `s${++n}`, levelId: 'F', a, b, thickness: 8, height: 30, kind: 'foundation', foundationAuto: true });
    wall(P(0, 0), P(480, 0));
    if (whole) wall(P(480, 0), P(480, 360));
    else for (const [y0, y1] of [[0, 72], [72, 312], [312, 360]]) wall(P(480, y0), P(480, y1));
    wall(P(480, 360), P(0, 360));
    wall(P(0, 360), P(0, 0));
    wall(P(480, 72), P(720, 72));
    wall(P(720, 72), P(720, 312));
    wall(P(720, 312), P(480, 312));
    return d;
  };
  const load = (d: PlanData): PlanStore => {
    const s = new PlanStore();
    s.load(d);
    return s;
  };

  it('faces outside per stretch: exterior beside the outside, neither beside the wing', async () => {
    await bothForms(ellPlan);
    const whole = load(stemPlan(true));
    const right = whole.wallsOn('F').find((w) => w.a.x === 480 && w.b.x === 480)!;
    expect(outsideSides(whole, right).map((s) => [s.s0, s.s1, s.side])).toEqual([
      [0, 72, -1],
      [72, 312, 0],
      [312, 360, -1],
    ]);
  });

  it('gets the vents, sill plates, footings and materials list of the split wall', async () => {
    await bothForms(ellPlan);
    const split = load(stemPlan(false));
    const whole = load(stemPlan(true));
    const lines = (s: PlanStore): string[] => foundationEstimate(s.data).map((l) => `${l.code} ${l.qty}`);
    expect(lines(whole)).toEqual(lines(split));
    // Vents: in the outside stretches only, where the split wall's pieces have them.
    const vents = (s: PlanStore): number[] =>
      meshes(s)
        .filter((m) => /metal/.test(materialOf(m)))
        .map((m) => r2(measure(m).volume))
        .sort((a, b) => a - b);
    expect(vents(whole)).toEqual(vents(split));
    expect(vents(whole).length).toBeGreaterThan(0);
    // Sill plates along x = 480 (5 1/2" on the 8" wall): flush with the outside face beside the outside, centred beside the wing.
    const sillAt = (s: PlanStore): string[] => {
      const sills = meshes(s).filter((m) => /:sill$/.test(String(m.userData.surface)));
      const ray = new THREE.Raycaster();
      const out: string[] = [];
      for (const z of [36, 192, 336]) {
        for (let x = 476.5; x <= 484.5; x += 0.5) {
          ray.set(new THREE.Vector3(x, 100, z), new THREE.Vector3(0, -1, 0));
          if (ray.intersectObjects(sills).length) out.push(`${x},${z}`);
        }
      }
      return out;
    };
    const row = (from: number, to: number, z: number): string[] => Array.from({ length: (to - from) * 2 + 1 }, (_, i) => `${from + i / 2},${z}`);
    expect(sillAt(whole)).toEqual([...row(478.5, 484, 36), ...row(477.5, 482.5, 192), ...row(478.5, 484, 336)]);
    expect(sillAt(whole)).toEqual(sillAt(split));
    expect(strokes(whole)).toEqual(strokes(split));
  });
});

describe('generated foundation walls through edits of Floor 1', () => {
  /** A 600" x 300" house with a garage beyond a separator at x = `sep`, the garage's end wall at x = `end`. */
  const garageBox = (sep: number, end = 600): PlanData => {
    const d = emptyPlan();
    const box = [P(0, 0), P(end, 0), P(end, 300), P(0, 300)];
    for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', box[i], box[(i + 1) % 4], 6, 96);
    addSplitWall(d, 'L1', P(sep, 0), P(sep, 300), 4.5, 96);
    d.roomTags.push({ id: 'g1', levelId: 'L1', at: P(480, 150), type: 'garage' });
    return d;
  };
  const load = (d: PlanData): PlanStore => {
    const s = new PlanStore();
    s.load(d);
    return s;
  };
  const FORMS = { split: (d: PlanData) => d, whole: wholeForm };
  /** Drag the wall at x = `from` (its ends, and the ends of split walls there) to x = `to`. */
  const slide = (s: PlanStore, from: number, to: number): void =>
    s.commit((d) => {
      moveJoint(d, 'L1', P(from, 0), P(to, 0));
      moveJoint(d, 'L1', P(from, 300), P(to, 300));
    });
  /** The generated walls along the top of the foundation, left to right, as "x0-x1" by id. */
  const top = (s: PlanStore): Map<string, string> => {
    const auto = s.data.walls.filter((w) => w.foundationAuto && Math.abs(w.a.y - w.b.y) < 1e-6);
    const y = Math.min(...auto.map((w) => w.a.y));
    const along = auto.filter((w) => w.a.y === y).sort((p, q) => Math.min(p.a.x, p.b.x) - Math.min(q.a.x, q.b.x));
    return new Map(along.map((w) => [w.id, `${r2(Math.min(w.a.x, w.b.x))}-${r2(Math.max(w.a.x, w.b.x))}`]));
  };

  it('builds the walls along a run whose T moved as a fresh build does: no cuts left where the T was', async () => {
    await bothForms(ellPlan);
    for (const [form, make] of Object.entries(FORMS)) {
      const s = load(make(garageBox(360)));
      slide(s, 360, 300);
      expect({ form, ...outputs(s) }).toEqual({ form, ...outputs(load(make(garageBox(300)))) });
      slide(s, 300, 400);
      expect({ form, ...outputs(s) }).toEqual({ form, ...outputs(load(make(garageBox(400)))) });
      expect({ form, top: [...top(s).values()] }).toEqual({ form, top: ['0.41-599.59'] });
    }
  });

  it('keeps a wall along a run whole through a T, with its id and paint, when part of the run past the T changes', async () => {
    await bothForms(ellPlan);
    for (const [form, make] of Object.entries(FORMS)) {
      const s = load(make(garageBox(360)));
      const [id, at] = [...top(s)][0];
      expect(at).toBe('0.41-599.59');
      s.commit((d) => {
        d.materials[`${id}:left`] = 'brick';
        d.materials[`${id}:right`] = 'paint-white';
      });
      // The garage's end wall moves out: the run along the top grows beyond the T.
      slide(s, 600, 650);
      expect({ form, top: [...top(s)] }).toEqual({ form, top: [[id, '0.41-649.59']] });
      expect([s.data.materials[`${id}:left`], s.data.materials[`${id}:right`]]).toEqual(['brick', 'paint-white']);
      expect({ form, ...outputs(s) }).toEqual({ form, ...outputs(load(make(garageBox(360, 650)))) });
    }
  });

  it('drops a door or window of a run that got shorter where no wall runs any more, though the wall keeps its id', async () => {
    await bothForms(ellPlan);
    for (const [form, make] of Object.entries(FORMS)) {
      const s = load(make(garageBox(360)));
      const [[id, at]] = [...top(s)];
      expect(at).toBe('0.41-599.59');
      const w = s.wall(id)!;
      const vent = (ventId: string, x: number): Opening => ({ id: ventId, wallId: id, kind: 'window', offset: Math.abs(x - w.a.x), width: 16, height: 8, sill: 12 });
      s.commit((d) => void d.openings.push(vent('v1', 200), vent('v2', 500)));
      // The garage's end wall moves in to x = 400: the run along the top now ends short of the vent at x = 500.
      slide(s, 600, 400);
      expect({ form, top: [...top(s)] }).toEqual({ form, top: [[id, '0.41-399.59']] });
      const vents = s.data.openings.map((o) => {
        const host = s.wall(o.wallId)!;
        return `${o.id} ${host.id === id ? 'top' : host.id} x ${r2(host.a.x + Math.sign(host.b.x - host.a.x) * o.offset)}`;
      });
      expect({ form, vents }).toEqual({ form, vents: ['v1 top x 200'] });
    }
  });

  it('keeps wall material regions and dimension points where they were on a run that grows or shrinks at its wall’s end a', async () => {
    await bothForms(ellPlan);
    for (const [form, make] of Object.entries(FORMS)) {
      // The house's left wall or the garage's end wall moves: one of them is at the top wall's end a.
      for (const [from, to] of [
        [0, -50],
        [0, 30],
        [600, 650],
        [600, 560],
      ]) {
        const s = load(make(garageBox(360)));
        const F = foundationLevel(s.data)!.id;
        const [[id]] = [...top(s)];
        const w = s.wall(id)!;
        const along = (x: number): number => Math.abs(x - w.a.x);
        const [s0, s1] = [along(200), along(260)].sort((m, n) => m - n);
        s.commit((d) => {
          d.wallRegions = [{ id: 'reg1', wallId: id, side: w.a.x < w.b.x ? 'right' : 'left', s0, s1, y0: 0, y1: 20 }];
          d.dimensions = [
            {
              id: 'dim1',
              levelId: F,
              a: P(200, -10),
              b: P(260, -10),
              offset: 12,
              kind: 'aligned',
              anchors: [
                { k: 'wpt', w: id, s: along(200), side: 0 },
                { k: 'wpt', w: id, s: along(260), side: 0 },
              ],
            },
          ];
        });
        const where = (): string[] => {
          const d = s.data;
          const r = d.wallRegions!.find((x) => x.id === 'reg1')!;
          const host = s.wall(r.wallId)!;
          const x = (t: number): number => r2(host.a.x + Math.sign(host.b.x - host.a.x) * t);
          const world = buildAnchorWorld(d, F);
          return [`region ${[x(r.s0), x(r.s1)].sort((m, n) => m - n).join('..')}`, ...d.dimensions![0].anchors!.map((an) => `point ${ptKey(resolveAnchor(world, an!)!)}`)];
        };
        const before = where();
        expect(before).toEqual(['region 200..260', `point ${ptKey(P(200, 0.41))}`, `point ${ptKey(P(260, 0.41))}`]);
        slide(s, from, to);
        expect(top(s).has(id)).toBe(true);
        expect({ form, from, to, at: where() }).toEqual({ form, from, to, at: before });
      }
    }
  });

  it('keeps a wall whole through a T, also one a foundation wall drawn from it makes, and its pieces where a wall crosses it', async () => {
    await bothForms(ellPlan);
    const s = load(garageBox(360));
    const F = foundationLevel(s.data)!.id;
    // The generated wall along the top runs whole through the separator's T, as walls are drawn.
    const [whole] = top(s);
    expect(whole[1]).toBe('0.41-599.59');
    s.commit(() => {});
    expect([...top(s)]).toEqual([whole]);
    // A foundation wall drawn into the crawl space from it leaves it whole.
    s.commit((d) => void addWall(d, F, P(200, 0.41), P(200, 120), 8, 30, { kind: 'foundation' }));
    let ids = generatedIds(s);
    s.commit(() => {});
    expect(generatedIds(s)).toEqual(ids);
    expect([...top(s)]).toEqual([whole]);
    // One drawn across it cuts it there, and only there.
    s.commit((d) => void addWall(d, F, P(400, -60), P(400, 120), 8, 30, { kind: 'foundation' }));
    ids = generatedIds(s);
    s.commit(() => {});
    expect(generatedIds(s)).toEqual(ids);
    expect([...top(s).values()]).toEqual(['0.41-400', '400-599.59']);
  });
});

describe('wholeRuns', () => {
  const seg = (a: Vec2, b: Vec2): FoundationSeg => ({ a, b, exterior: true, garage: false });

  it('joins a straight run through a T and keeps its direction', () => {
    const runs = wholeRuns([seg(P(0, 0), P(100, 0)), seg(P(100, 0), P(240, 0)), seg(P(100, 0), P(100, 120))]);
    expect(runs.map((s) => segKey(s.a, s.b)).sort()).toEqual([segKey(P(0, 0), P(240, 0)), segKey(P(100, 0), P(100, 120))].sort());
    expect(runs.find((s) => s.a.y === 0 && s.b.y === 0)).toMatchObject({ a: P(0, 0), b: P(240, 0) });
  });

  it('never joins where lines meet from both sides, or at a plain joint', () => {
    const cross = [seg(P(0, 0), P(100, 0)), seg(P(100, 0), P(240, 0)), seg(P(100, 0), P(100, 120)), seg(P(100, -60), P(100, 0))];
    expect(wholeRuns(cross)).toHaveLength(4);
    expect(wholeRuns([seg(P(0, 0), P(100, 0)), seg(P(100, 0), P(240, 0))])).toHaveLength(2);
  });
});
