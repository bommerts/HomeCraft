// Whole walls at T-junctions: a room's wall faces, its copy, its ceiling
// height and the ceilings over room dividers are the same for a plan whose
// walls are split where other walls tee into them and for the same plan with
// those walls whole (core/tee-fixtures.ts). Compared by geometry, never by
// wall id.

import { describe, expect, it } from 'vitest';
import '../../core/materials';
import '../walls/index';
import './index';
import '../openings/index';
import { add, norm, perp, scale, sub, type Vec2 } from '../../core/geometry';
import { addLevel, addWall, emptyPlan, PlanStore, type PlanData } from '../../core/model';
import { entityTypes, propsProviders, type Field } from '../../core/registry';
import { addSplitWall, bothForms, deckPlan, ellPlan, FIXTURES, garagePlan, fixtureApp, joinSegments, ptKey, segKey, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import { buildNewFloor, exteriorParts } from '../levels/logic';
import { faceSpans, paintedFace, parseSection, roomFaceKey, sectionKey } from './faces';
import { dividerCeilings, roomCeilingHeight, roomWallFaces } from './index';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Where the faces named by surface keys run (a side, or a room's section of it), joined, on the face itself. */
function faceRuns(s: PlanStore, keys: string[]): string[] {
  const segs: { a: Vec2; b: Vec2 }[] = [];
  for (const k of keys) {
    const sec = parseSection(k);
    const i = k.lastIndexOf(':');
    const w = s.wall(sec ? sec.wallId : k.slice(0, i))!;
    const side = sec ? sec.side : (k.slice(i + 1) as 'left' | 'right');
    const u = norm(sub(w.b, w.a));
    const off = scale(perp(u), (side === 'left' ? 1 : -1) * (w.thickness / 2));
    for (const sp of faceSpans(s, w, side)) {
      if (sec && (sp.room?.id ?? null) !== sec.roomId) continue;
      segs.push({ a: add(add(w.a, scale(u, sp.f0)), off), b: add(add(w.a, scale(u, sp.f1)), off) });
    }
  }
  return sortedKeys(joinSegments(segs));
}

/** Where the wall faces showing a painted material run (each part of a side shows its room's section, else the side's paint), joined. */
function painted(s: PlanStore, material: string): string[] {
  const segs: { a: Vec2; b: Vec2 }[] = [];
  for (const level of s.data.levels) {
    for (const w of s.wallsOn(level.id)) {
      const u = norm(sub(w.b, w.a));
      for (const side of ['left', 'right'] as const) {
        const off = scale(perp(u), (side === 'left' ? 1 : -1) * (w.thickness / 2));
        for (const sp of faceSpans(s, w, side)) {
          if (paintedFace(s.data, w.id, side, sp.room?.id ?? null) === material) segs.push({ a: add(add(w.a, scale(u, sp.f0)), off), b: add(add(w.a, scale(u, sp.f1)), off) });
        }
      }
    }
  }
  return sortedKeys(joinSegments(segs));
}

/** What the walls added since `before` look like: their centerlines, door and window centres, and the paint on each side every 6". */
function added(s: PlanStore, before: Set<string>): { walls: string[]; openings: string[]; paint: Record<string, string> } {
  const walls = s.data.walls.filter((w) => !before.has(w.id));
  const ids = new Set(walls.map((w) => w.id));
  const paint: Record<string, string> = {};
  for (const w of walls) {
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    const u = norm(sub(w.b, w.a));
    for (let t = 3; t < L; t += 6) {
      for (const side of ['left', 'right'] as const) {
        const n = scale(perp(u), side === 'left' ? 1 : -1);
        paint[`${ptKey(add(w.a, scale(u, t)))}>${ptKey(n)}`] = s.data.materials[`${w.id}:${side}`] ?? '-';
      }
    }
  }
  const openings = s.data.openings
    .filter((o) => ids.has(o.wallId))
    .map((o) => {
      const w = s.wall(o.wallId)!;
      return `${ptKey(add(w.a, scale(norm(sub(w.b, w.a)), o.offset)))} ${o.kind} ${o.width}`;
    })
    .sort();
  return { walls: sortedKeys(joinSegments(walls)), openings, paint };
}

/** A box with a room divider across it and another from it to the bottom wall (a T on the divider); rooms with their own ceilings. */
function dividedPlan(): PlanData {
  const d = emptyPlan();
  const L = 'L1';
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, pts[i], pts[(i + 1) % 4], 6, 120);
  addSplitWall(d, L, P(0, 90), P(240, 90), 2, 120, { kind: 'divider' });
  addSplitWall(d, L, P(120, 90), P(120, 180), 2, 120, { kind: 'divider' });
  const tag = (id: string, at: Vec2, height: number): void => void d.roomTags.push({ id, levelId: L, at, ceiling: { height } } as PlanData['roomTags'][number]);
  tag('top', P(120, 45), 100);
  tag('sw', P(60, 135), 90);
  tag('se', P(180, 135), 110);
  return d;
}

/**
 * A box with walls teeing into it at a slant: one at 45 degrees across its
 * lower right corner, one cutting off its upper left corner at about 27
 * degrees to the top wall (whose face on the obtuse side runs on past the T).
 */
function slantedPlan(): PlanData {
  const d = emptyPlan();
  const pts = [P(0, 0), P(240, 0), P(240, 180), P(0, 180)];
  for (let i = 0; i < 4; i++) addSplitWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
  addSplitWall(d, 'L1', P(100, 0), P(240, 140), 4.5, 96);
  addSplitWall(d, 'L1', P(0, 120), P(120, 180), 4.5, 96);
  return d;
}

describe('rooms of whole walls at T-junctions', () => {
  it('finds the same wall faces looking into each room where walls tee in at a slant', () => {
    const forms = [slantedPlan(), wholeForm(slantedPlan())].map((d) => {
      const s = new PlanStore();
      s.load(d);
      return s;
    });
    const [split, whole] = forms;
    expect(whole.data.walls.length).toBeLessThan(split.data.walls.length);
    expect(split.allRooms()).toHaveLength(3);
    for (const room of split.allRooms()) {
      const runs = (s: PlanStore): string[] => faceRuns(s, roomWallFaces(fixtureApp(s), s.room(room.id)!));
      expect(runs(whole), room.id).toEqual(runs(split));
    }
    // The bottom wall's face in the big room ends where the 45-degree wall's face meets it, not at its thickness about the T.
    const bottom = whole.wallsOn('L1').find((w) => w.a.y === 0 && w.b.y === 0)!;
    expect(faceSpans(whole, bottom, 'left').map((sp) => [sp.f0, sp.f1].map((x) => x.toFixed(2)))).toEqual([
      ['3.00', '99.82'],
      ['106.18', '237.00'],
    ]);
  });

  for (const [name, builder] of Object.entries(FIXTURES)) {
    it(`finds the same wall faces looking into each room and the same ceiling heights (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      for (const room of split.allRooms()) {
        const other = whole.room(room.id)!;
        expect(faceRuns(whole, roomWallFaces(fixtureApp(whole), other)), room.id).toEqual(faceRuns(split, roomWallFaces(fixtureApp(split), room)));
        expect(roomCeilingHeight(fixtureApp(whole), other)).toBeCloseTo(roomCeilingHeight(fixtureApp(split), room), 6);
      }
    });

    it(`copies each room with the parts of its walls around it (${name})`, async () => {
      const { split, whole } = await bothForms(builder, { registries: false });
      const roomType = entityTypes.get('room')!;
      for (const room of split.allRooms()) {
        const paste = (s: PlanStore): ReturnType<typeof added> => {
          const before = new Set(s.data.walls.map((w) => w.id));
          const clip = roomType.copy!(fixtureApp(s), room.id, [{ type: 'room', id: room.id }]);
          s.commit((d) => void roomType.paste!(d, clip, room.levelId, P(2000, 0)));
          const out = added(s, before);
          s.undo();
          return out;
        };
        expect(paste(whole), room.id).toEqual(paste(split));
      }
    });
  }

  it('copies a room with the paint its walls show toward it and across', async () => {
    const { split, whole } = await bothForms(deckPlan, { registries: false });
    for (const s of [split, whole]) {
      s.commit((d) => {
        for (const k of roomWallFaces(fixtureApp(s), s.room('r1')!)) d.materials[k] = 'paint-sage';
      });
    }
    const roomType = entityTypes.get('room')!;
    const paste = (s: PlanStore): ReturnType<typeof added> => {
      const before = new Set(s.data.walls.map((w) => w.id));
      const clip = roomType.copy!(fixtureApp(s), 'r1', [{ type: 'room', id: 'r1' }]);
      s.commit((d) => void roomType.paste!(d, clip, 'L1', P(2000, 0)));
      return added(s, before);
    };
    const a = paste(split);
    expect(Object.values(a.paint)).toContain('paint-sage');
    expect(paste(whole)).toEqual(a);
  });

  it('copies a room with the paint of each room across a wall that looks into several', async () => {
    const { split, whole } = await bothForms(ellPlan, { registries: false });
    // Beyond the wing's bedroom (r4), the box's right wall looks into the kitchen (r2) and Bedroom 2 (r3).
    for (const s of [split, whole]) {
      s.commit((d) => {
        for (const k of roomWallFaces(fixtureApp(s), s.room('r2')!)) d.materials[k] = 'paint-sage';
        for (const k of roomWallFaces(fixtureApp(s), s.room('r3')!)) d.materials[k] = 'paint-rose';
      });
    }
    const roomType = entityTypes.get('room')!;
    const paste = (s: PlanStore): ReturnType<typeof added> => {
      const before = new Set(s.data.walls.map((w) => w.id));
      const clip = roomType.copy!(fixtureApp(s), 'r4', [{ type: 'room', id: 'r4' }]);
      s.commit((d) => void roomType.paste!(d, clip, 'L1', P(2000, 0)));
      return added(s, before);
    };
    const a = paste(split);
    expect(Object.values(a.paint)).toContain('paint-sage');
    expect(Object.values(a.paint)).toContain('paint-rose');
    expect(paste(whole)).toEqual(a);
  });

  it('copies a room with a wall whole where the rooms across it show the same paint, cut where that paint changes', async () => {
    const { whole } = await bothForms(garagePlan, { registries: false });
    const kitchen = whole.allRooms().find((r) => r.tag?.name === 'Kitchen')!;
    const roomType = entityTypes.get('room')!;
    /** The walls the Kitchen's copy, 2000" to the right, has along its right side. */
    const pastedRight = (): string[] => {
      const before = new Set(whole.data.walls.map((w) => w.id));
      const clip = roomType.copy!(fixtureApp(whole), kitchen.id, [{ type: 'room', id: kitchen.id }]);
      whole.commit((d) => void roomType.paste!(d, clip, 'L1', P(2000, 0)));
      const out = whole.data.walls.filter((w) => !before.has(w.id) && w.a.x === 2480 && w.b.x === 2480).map((w) => segKey(w.a, w.b));
      whole.undo();
      return out.sort();
    };
    // Beyond the house's right wall: the outside, the garage, the outside again, all unpainted.
    expect(pastedRight()).toEqual([segKey(P(2480, 0), P(2480, 360))]);
    // The garage's part of that wall's far side painted: the copy is cut where that paint starts and ends.
    const right = whole.wallsOn('L1').find((w) => w.a.x === 480 && w.b.x === 480 && Math.min(w.a.y, w.b.y) === 0)!;
    const garage = whole.allRooms().find((r) => r.tag?.name === 'Garage')!;
    const far = faceSpans(whole, right, 'left').some((sp) => sp.room?.id === garage.id) ? 'left' : 'right';
    whole.commit((d) => void (d.materials[roomFaceKey(whole, right, far, garage.id)] = 'paint-sage'));
    expect(pastedRight()).toEqual([segKey(P(2480, 0), P(2480, 72)), segKey(P(2480, 72), P(2480, 312)), segKey(P(2480, 312), P(2480, 360))].sort());
  });

  it('gives each stretch of a room divider the lower ceiling of the rooms it divides', () => {
    const plan = dividedPlan();
    const ceilings = (d: PlanData): string[] => {
      const s = new PlanStore();
      s.load(d);
      return dividerCeilings(fixtureApp(s), 'L1').map((c) => `${segKey(c.a, c.b)} ${c.room.id} ${c.h}`).sort();
    };
    const split = ceilings(plan);
    expect(ceilings(wholeForm(plan))).toEqual(split);
    // The divider across: the south-west room's 90" west of the T, the top room's 100" east of it.
    expect(split).toContain(`${segKey(P(0, 90), P(120, 90))} sw 90`);
    expect(split).toContain(`${segKey(P(120, 90), P(240, 90))} top 100`);
  });

  it('paints a room’s walls from its specification, keeping other rooms’ parts of a shared wall', async () => {
    const { split, whole } = await bothForms(deckPlan, { registries: false });
    const provider = propsProviders.get('room-walls-material')!;
    for (const s of [split, whole]) {
      const app = fixtureApp(s);
      // The deck's west room is untagged: painting its walls tags it.
      const room = s.allRooms().find((r) => r.id.startsWith('auto:') && r.center.some((p) => p.x === 0))!;
      const section = provider.sections(app, { type: 'room', id: room.id });
      const fields = (Array.isArray(section) ? section : [section])[0]!.fields as Field[];
      (fields[0] as Extract<Field, { kind: 'material' }>).set('paint-sage');
    }
    const shown = (s: PlanStore): string[] => painted(s, 'paint-sage');
    expect(shown(split).length).toBeGreaterThan(0);
    expect(shown(whole)).toEqual(shown(split));
    expect(whole.data.roomTags.length).toBe(split.data.roomTags.length + 1);
  });

  it('pastes a wall, or derives a floor from it, with the paint its side shows toward a room as the side’s paint', () => {
    // A 40' x 20' box with a wall from top to bottom at x = 160; the top wall's inside looks into rooms r1 and r2, and
    // r2's part (the longer) is painted.
    const d = emptyPlan();
    const pts = [P(0, 0), P(480, 0), P(480, 240), P(0, 240)];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    addWall(d, 'L1', P(160, 0), P(160, 240), 4.5, 96);
    d.roomTags = [
      { id: 'r1', levelId: 'L1', at: P(80, 120) },
      { id: 'r2', levelId: 'L1', at: P(320, 120) },
    ];
    const s = new PlanStore();
    s.load(d);
    const top = s.wallsOn('L1').find((w) => w.a.y === 0 && w.b.y === 0)!;
    const inside = faceSpans(s, top, 'left').some((sp) => sp.room?.id === 'r2') ? 'left' : 'right';
    s.commit((x) => void (x.materials[roomFaceKey(s, top, inside, 'r2')] = 'paint-sage'));
    expect(s.data.materials[sectionKey(top.id, inside, 'r2')]).toBe('paint-sage');
    const sides = (id: string): Record<string, string> => Object.fromEntries(Object.entries(s.data.materials).filter(([k]) => k.startsWith(`${id}:`)));
    // Pasted 600" above, where it looks into no room.
    const wallType = entityTypes.get('wall')!;
    const clip = wallType.copy!(fixtureApp(s), top.id, [{ type: 'wall', id: top.id }]);
    let pasted = '';
    s.commit((x) => void (pasted = wallType.paste!(x, clip, 'L1', P(0, -600))!));
    expect(sides(pasted)).toEqual({ [`${pasted}:${inside}`]: 'paint-sage' });
    s.undo();
    // Floor 2 derived from Floor 1: its top wall.
    let L2 = '';
    s.commit((x) => void (L2 = buildNewFloor(x, { deriveFrom: 'L1' }, exteriorParts(s, 'L1')).id));
    const upper = s.wallsOn(L2).find((w) => w.a.y === 0 && w.b.y === 0)!;
    expect(sides(upper.id)).toEqual({ [`${upper.id}:${inside}`]: 'paint-sage' });
  });

  it('drops a section with its wall or its room', () => {
    const s = new PlanStore();
    const plan = dividedPlan();
    const L2 = addLevel(plan, 'above').id;
    plan.roomTags.push({ id: 'upstairs', levelId: L2, at: P(60, 60) });
    s.load(plan);
    const w = s.wallsOn('L1')[0];
    s.commit((d) => {
      d.materials[sectionKey(w.id, 'left', 'top')] = 'paint-sage';
      d.materials[sectionKey(w.id, 'right', null)] = 'paint-sage';
      d.materials[sectionKey('gone', 'left', 'top')] = 'paint-sage';
      // A room on another floor (a wall pasted there with its paint).
      d.materials[sectionKey(w.id, 'right', 'upstairs')] = 'paint-sage';
    });
    expect(Object.keys(s.data.materials).sort()).toEqual([sectionKey(w.id, 'left', 'top'), sectionKey(w.id, 'right', null)].sort());
    s.commit((d) => (d.roomTags = d.roomTags.filter((t) => t.id !== 'top')));
    expect(Object.keys(s.data.materials)).toEqual([sectionKey(w.id, 'right', null)]);
  });
});
