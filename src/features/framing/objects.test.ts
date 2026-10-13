// Build Framing, stored and drawn framing, platform splitting and label
// placement, against a store without a DOM.

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addLevel, addWall, emptyPlan, PlanStore, samplePlan, type PlanData } from '../../core/model';
import { entityTypes } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import '../walls/index';
import '../rooms/index';
import { autoId, bindAutoFraming, isAutoMember, resolveAuto } from './auto';
import { buildOnce, dropOwners, storeOwners } from './build';
import { blockingRun, drawnFloorTruss, drawnRoofTruss, resolveDrawn } from './drawn';
import { mergeCollinear, platformAt } from './floors';
import { assemblyOf, memberRun, type DirectionNote, type Member } from './members';
import { buildFraming, deriveFraming } from './model';
import { isRetained, memberOf, normalizeFramingObjects, storeMember, type StoredMember } from './objects';
import { boxesOverlap, placeNote, textCorners } from './plan2d';
import { chordsAlong, splitAlong, type TaggedPoly } from './poly';
import { FRAMING_DEFAULTS, framingSettings, platformSettings } from './settings';
import { frameWalls } from './walls';
import './index';

function storeOf(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(d);
  return s;
}

const square = (w: number, h: number): TaggedPoly => ({
  poly: [
    { x: 0, y: 0 },
    { x: w, y: 0 },
    { x: w, y: h },
    { x: 0, y: h },
  ],
  tags: ['ext', 'ext', 'ext', 'ext'],
});

describe('platform splitting', () => {
  it('cuts a platform along a support that crosses it, tagging the cut', () => {
    const parts = splitAlong(square(240, 120), { x: 100, y: -6 }, { x: 100, y: 126 }, 12);
    expect(parts).toHaveLength(2);
    expect(parts.every((p) => p.tags.filter((t) => t === 'cut').length === 1)).toBe(true);
    const areas = parts.map((p) => Math.round(Math.abs(p.poly.reduce((s, q, i) => s + q.x * p.poly[(i + 1) % p.poly.length].y - p.poly[(i + 1) % p.poly.length].x * q.y, 0)) / 2));
    expect(areas.sort((a, b) => a - b)).toEqual([100 * 120, 140 * 120]);
  });

  it("ignores supports that stop short, or run just inside an edge (the wall under a rim)", () => {
    expect(chordsAlong(square(240, 120).poly, { x: 100, y: 0 }, { x: 100, y: 60 }, 12)).toHaveLength(0);
    expect(chordsAlong(square(240, 120).poly, { x: -6, y: 3 }, { x: 246, y: 3 }, 12, 6)).toHaveLength(0);
    // An L-shaped platform cut through both legs' common line gives one chord per crossing.
    const L = [
      { x: 0, y: 0 },
      { x: 300, y: 0 },
      { x: 300, y: 100 },
      { x: 100, y: 100 },
      { x: 100, y: 300 },
      { x: 0, y: 300 },
    ];
    expect(chordsAlong(L, { x: -10, y: 50 }, { x: 310, y: 50 }, 12)).toHaveLength(1);
  });

  it('joins supports that continue each other in a line', () => {
    const merged = mergeCollinear([
      { a: { x: 0, y: 0 }, b: { x: 0, y: 100 }, width: 4.5 },
      { a: { x: 0, y: 100 }, b: { x: 0, y: 160 }, width: 4.5 },
      { a: { x: 0, y: 160 }, b: { x: 0, y: 300 }, width: 6 },
      { a: { x: 50, y: 0 }, b: { x: 50, y: 10 }, width: 4.5 },
    ]);
    expect(merged).toHaveLength(2);
    expect(Math.hypot(merged[0].b.x - merged[0].a.x, merged[0].b.y - merged[0].a.y)).toBeCloseTo(300, 6);
  });
});

describe('Build Framing', () => {
  it('keeps the framing of an assembly that no longer rebuilds automatically', () => {
    const store = storeOf(samplePlan());
    const derived = deriveFraming(store).members;
    const walls0 = derived.filter((m) => assemblyOf(m.owner) === 'wall').length;
    expect(walls0).toBeGreaterThan(300);
    // Turn Wall off and build once (what the Build Framing dialog does).
    store.commit((d) => {
      d.settings.framingAuto = { ...framingSettings(d.settings).framingAuto, wall: false };
      buildOnce(d, derived, 'wall');
    });
    expect(store.data.framingMembers!.length).toBe(walls0);
    let model = buildFraming(store);
    expect(model.members.filter((m) => m.group === 'wall').every((m) => !!m.storedId)).toBe(true);
    expect(model.members.filter((m) => m.group === 'wall')).toHaveLength(walls0);
    // Moving a wall now leaves its framing where it was built (Chief: framing only updates when rebuilt).
    const w = store.data.walls.find((x) => x.a.y === 0 && x.b.y === 0)!;
    const before = model.members.filter((m) => m.owner === `wall:${w.id}`).map((m) => m.a.z);
    expect(before.length).toBeGreaterThan(0);
    store.commit((d) => {
      const x = d.walls.find((q) => q.id === w.id)!;
      x.a = { ...x.a, y: -12 };
      x.b = { ...x.b, y: -12 };
    });
    model = buildFraming(store);
    expect(model.members.filter((m) => m.owner === `wall:${w.id}`).map((m) => m.a.z)).toEqual(before);
    // Deleting a member is an ordinary undoable edit.
    const id = store.data.framingMembers![0].id;
    store.commit((d) => (d.framingMembers = d.framingMembers!.filter((m) => m.id !== id)));
    expect(buildFraming(store).members.some((m) => m.storedId === id)).toBe(false);
    store.undo();
    expect(buildFraming(store).members.some((m) => m.storedId === id)).toBe(true);
  });

  it('retains an owner while its assembly rebuilds automatically', () => {
    const store = storeOf(samplePlan());
    const derived = deriveFraming(store).members;
    const w = store.data.walls[0];
    const owner = `wall:${w.id}`;
    store.commit((d) => {
      d.walls[0].retainFraming = true;
      storeOwners(d, derived, new Set([owner]));
    });
    expect(isRetained(store.data, owner)).toBe(true);
    const model = buildFraming(store);
    const mine = model.members.filter((m) => m.owner === owner);
    expect(mine.length).toBeGreaterThan(5);
    expect(mine.every((m) => !!m.storedId)).toBe(true);
    // Other walls are still live (not stored).
    expect(model.members.filter((m) => m.group === 'wall' && m.owner !== owner).every((m) => !m.storedId)).toBe(true);
    // Back to automatic: the stored copy goes.
    store.commit((d) => {
      delete d.walls[0].retainFraming;
      dropOwners(d, (o) => o === owner);
    });
    expect(store.data.framingMembers ?? []).toHaveLength(0);
  });

  it('edits an automatic member by retaining its assembly first', () => {
    const store = storeOf(samplePlan());
    const toasts: string[] = [];
    const app = { store, ui: { toast: (t: string) => toasts.push(t) } } as unknown as App;
    bindAutoFraming(app);
    const et = entityTypes.get('framing-member')!;
    const studs = deriveFraming(store, app).members.filter((m) => m.role === 'stud' && isAutoMember(m));
    const stud = studs[0];
    const id = autoId(stud);
    const owner = stud.owner!;
    // Selectable as a framing member while it still rebuilds automatically.
    expect(et.exists(app, id)).toBe(true);
    expect(et.title(app, id)).toMatch(/^Stud \(2x/);
    expect(resolveAuto(app, id)?.live).toBeTruthy();
    // Deleting it retains the wall's framing (stored member by member) and removes just that stud.
    const count = deriveFraming(store, app).members.filter((m) => m.owner === owner).length;
    store.commit((d) => et.remove!(d, id));
    expect(isRetained(store.data, owner)).toBe(true);
    expect(store.data.framingMembers!.filter((m) => m.owner === owner)).toHaveLength(count - 1);
    expect(et.exists(app, id)).toBe(false);
    // Another member of that wall now resolves to its stored copy; moving it moves the copy.
    const other = autoId(studs.find((m) => m.owner === owner && m !== stud)!);
    expect(resolveAuto(app, other)?.stored).toBeTruthy();
    const y0 = resolveAuto(app, other)!.stored!.g[2];
    store.commit((d) => et.translate!(d, other, { x: 0, y: 2 }, []));
    expect(resolveAuto(app, other)!.stored!.g[2]).toBeCloseTo(y0 + 2);
    // Undo twice: the wall rebuilds automatically again and the stud is live once more.
    store.undo();
    store.undo();
    expect(isRetained(store.data, owner)).toBe(false);
    expect(store.data.framingMembers ?? []).toHaveLength(0);
    expect(resolveAuto(app, id)?.live).toBeTruthy();
  });

  it('drops stored framing whose wall was deleted', () => {
    const d = samplePlan();
    const store = storeOf(d);
    const derived = deriveFraming(store).members;
    const w = store.data.walls[0];
    store.commit((x) => storeOwners(x, derived, new Set([`wall:${w.id}`])));
    expect(store.data.framingMembers!.length).toBeGreaterThan(0);
    store.commit((x) => {
      x.walls = x.walls.filter((q) => q.id !== w.id);
      normalizeFramingObjects(x);
    });
    expect(store.data.framingMembers ?? []).toHaveLength(0);
  });

  it('round-trips a stored member', () => {
    const m: Member = {
      role: 'rafter',
      group: 'roof',
      size: '2x8',
      a: { x: 1, y: 2, z: 3 },
      b: { x: 4, y: 5.12345, z: 6 },
      width: 1.5,
      depth: 7.25,
      depthDir: { x: 0, y: 0.9, z: 0.4 },
      plumb: true,
      levelId: 'L1',
      planLevelId: 'L0',
      owner: 'roof:p1',
    };
    const back = memberOf(storeMember(m, 'fm1'));
    expect(back.b.y).toBeCloseTo(5.123, 3);
    expect(back.plumb).toBe(true);
    expect(back.planLevelId).toBe('L0');
    expect(back.owner).toBe('roof:p1');
    expect(back.ref).toEqual({ type: 'framing-member', id: 'fm1' });
  });
});

describe('drawn framing', () => {
  function gable(): PlanData {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: 480, y: 0 },
      { x: 480, y: 336 },
      { x: 0, y: 336 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    const plane = (id: string, y0: number, y1: number, up: number): RoofPlane => ({
      id,
      levelId: 'L1',
      outline: [
        { x: -12, y: y0 },
        { x: 492, y: y0 },
        { x: 492, y: y1 },
        { x: -12, y: y1 },
      ],
      baseA: { x: 0, y: up > 0 ? -3 : 339 },
      baseB: { x: 480, y: up > 0 ? -3 : 339 },
      up: { x: 0, y: up },
      baseHeight: 100,
      pitch: 6,
      thickness: 9,
      rafterDepth: 7.25,
      framing: 'rafters',
    });
    d.roofPlanes = [plane('p1', -18, 168, 1), plane('p2', 354, 168, -1)];
    return d;
  }

  it('keeps a drawn rafter on its roof plane and a drawn joist on its platform', () => {
    const store = storeOf(gable());
    const s = framingSettings(store.data.settings);
    const rafter: StoredMember = { id: 'r1', levelId: 'L1', role: 'rafter', group: 'roof', size: '2x8', g: [100, 0, 20, 100, 0, 150, 1.5, 7.25, 0, 1, 0], follow: 'roof' };
    const m = resolveDrawn(store, s, rafter);
    // 6/12: the rafter climbs 65" over its 130" run.
    expect((m.b.y - m.a.y) / Math.abs(m.b.z - m.a.z)).toBeCloseTo(0.5, 5);
    expect(m.plumb).toBe(true);
    const plat = platformAt(store, s, 'L1', { x: 200, y: 200 })!;
    expect(plat.kind).toBe('ceiling');
    const joist: StoredMember = { id: 'j1', levelId: 'L1', role: 'ceiling-joist', group: 'ceiling', size: '2x6', g: [50, 0, 50, 50, 0, 250, 1.5, 5.5, 0, 1, 0], follow: 'platform' };
    const j = resolveDrawn(store, s, joist);
    expect(j.a.y + j.depth / 2).toBeCloseTo(plat.top, 6);
    expect(j.a.y).toBeCloseTo(96 + 5.5 / 2, 6);
  });

  it('blocks between the joists a Blocking line crosses', () => {
    const store = storeOf(gable());
    const model = buildFraming(store);
    const blocks = blockingRun({ id: 'b1', kind: 'blocking', levelId: 'L1', a: { x: 10, y: 100 }, b: { x: 200, y: 100 } }, model.members, framingSettings(store.data.settings));
    expect(blocks.length).toBeGreaterThan(8);
    expect(blocks.every((m) => m.role === 'blocking' && memberRun(m) < 16)).toBe(true);
    expect(blocks.every((m) => m.ref?.type === 'framing-line')).toBe(true);
  });

  it('builds a drawn roof truss under the planes it crosses', () => {
    const store = storeOf(gable());
    const s = framingSettings(store.data.settings);
    const truss = drawnRoofTruss(store, s, { id: 't1', kind: 'roof-truss', levelId: 'L1', a: { x: 200, y: -3 }, b: { x: 200, y: 339 } });
    const bottom = truss.filter((m) => m.chord === 'bottom');
    expect(bottom).toHaveLength(1);
    expect(bottom[0].truss?.label).toMatch(/^Roof truss, 28'-6" span/);
    expect(bottom[0].a.y).toBeCloseTo(96 + 1.75, 3);
    expect(truss.filter((m) => m.chord === 'top')).toHaveLength(2);
    expect(truss.some((m) => m.role === 'truss-web')).toBe(true);
    const girder = drawnRoofTruss(store, s, { id: 't2', kind: 'girder-truss', levelId: 'L1', a: { x: 200, y: -3 }, b: { x: 200, y: 339 }, plies: 3 });
    expect(girder.filter((m) => m.chord === 'bottom')).toHaveLength(3);
    const floor = drawnFloorTruss(store, s, { id: 't3', kind: 'floor-truss', levelId: 'L1', a: { x: 10, y: 10 }, b: { x: 10, y: 300 } });
    expect(floor.filter((m) => m.role === 'truss-chord')).toHaveLength(2);
    expect(floor.filter((m) => m.role === 'truss-web').length).toBeGreaterThan(8);
  });

  it('counts drawn trusses in the model', () => {
    const d = gable();
    d.framingLines = [{ id: 't1', kind: 'roof-truss', levelId: 'L1', a: { x: 200, y: -3 }, b: { x: 200, y: 339 } }];
    const model = buildFraming(storeOf(d));
    expect(model.trusses.some((t) => /drawn/.test(t.label) && t.count === 1)).toBe(true);
  });
});

describe('framing options', () => {
  it('frames corners with two studs when set to Reduced Stud', () => {
    const d = emptyPlan();
    const pts = [
      { x: 0, y: 0 },
      { x: 240, y: 0 },
      { x: 240, y: 180 },
      { x: 0, y: 180 },
    ];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    const store = storeOf(d);
    const reduced = frameWalls(store, 'L1', { settings: { ...FRAMING_DEFAULTS, wallCorners: 'reduced' } });
    expect(reduced.filter((m) => m.role === 'corner-stud')).toHaveLength(4);
    const blocked = frameWalls(store, 'L1', { settings: { ...FRAMING_DEFAULTS, wallBlockingExt: true } });
    const blocks = blocked.filter((m) => m.role === 'blocking');
    expect(blocks.length).toBeGreaterThan(20);
    // Half-way up the wall, staggered 1 1/2".
    expect(new Set(blocks.map((m) => Math.round(m.a.y * 4) / 4)).size).toBe(2);
    expect(blocks.every((m) => Math.abs(m.a.y - 48) <= 1.51)).toBe(true);
  });

  it('applies per-floor overrides over the plan defaults', () => {
    const d = samplePlan();
    const upper = addLevel(d, 'above');
    upper.framing = { floorSize: '2x10', floorSpacing: 12, floorBear: 'butt' };
    const s = framingSettings(d.settings);
    const ps = platformSettings(s, upper, 'floor');
    expect(ps).toMatchObject({ size: '2x10', spacing: 12, bear: 'butt', rims: true });
    expect(platformSettings(s, d.levels[0], 'ceiling')).toMatchObject({ size: '2x6', spacing: 16, bear: 'lap' });
  });
});

describe('framing plan labels', () => {
  it('moves a direction note clear of a pitch label', () => {
    const note: DirectionNote & { region?: { x: number; y: number }[] } = {
      planLevelId: 'L1',
      at: { x: 0, y: 0 },
      dir: { x: 0, y: -1 },
      length: 60,
      label: '2x8 rafters @ 24" O.C.',
      kind: 'roof',
      region: [
        { x: -200, y: -200 },
        { x: 200, y: -200 },
        { x: 200, y: 200 },
        { x: -200, y: 200 },
      ],
    };
    const pitch = textCorners({ at: { x: 0, y: 0 }, text: '6/12', size: 7 }, 1);
    const lay = placeNote(note, [pitch], 1);
    expect(lay.boxes.every((b) => !boxesOverlap(b, pitch))).toBe(true);
    expect(Math.hypot(lay.at.x, lay.at.y)).toBeGreaterThan(0);
    // With nothing in the way it stays put.
    expect(placeNote(note, [], 1).at).toEqual({ x: 0, y: 0 });
  });

  it('keeps a direction label off a wall but lets the arrow cross it', () => {
    const note: DirectionNote = { planLevelId: 'L1', at: { x: 0, y: 0 }, dir: { x: 0, y: -1 }, length: 60, label: '2x8 rafters @ 24" O.C.', kind: 'roof' };
    // A 4 1/2" wall running along the arrow, right where the label would sit.
    const at0 = placeNote(note, [], 1);
    const label = at0.boxes[1];
    const cx = label.reduce((s, p) => s + p.x, 0) / label.length;
    const wall = [
      { x: cx - 2.25, y: -200 },
      { x: cx + 2.25, y: -200 },
      { x: cx + 2.25, y: 200 },
      { x: cx - 2.25, y: 200 },
    ];
    const lay = placeNote(note, [], 1, [wall]);
    expect(boxesOverlap(lay.boxes[1], wall)).toBe(false);
    // A wall that meets the arrow on the side away from the label is no reason to move.
    const away = cx < 0 ? 1 : -1;
    const stub = [
      { x: away * 2, y: 20 },
      { x: away * 40, y: 20 },
      { x: away * 40, y: 24 },
      { x: away * 2, y: 24 },
    ];
    expect(boxesOverlap(at0.boxes[0], stub)).toBe(true);
    expect(boxesOverlap(label, stub)).toBe(false);
    expect(placeNote(note, [], 1, [stub]).at).toEqual({ x: 0, y: 0 });
  });
});
