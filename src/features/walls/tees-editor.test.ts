// Whole walls at T-junctions in the plan editor, every feature loaded
// (tees.test.ts compares the walls feature alone): the end of a wall teeing
// into a whole wall, dragged by its handle or from a press on that wall near
// the T, slides along it just as along the pieces of a wall split there
// (two teeing in from both sides in line hold their joint, as the four-way
// joint of the walls split there does); continuous drawing goes on from a
// corner on a whole wall's middle; and a wall drawn, dragged or joined (Fix
// Wall Connections) onto another wall's middle leaves that wall whole, with
// the same rooms, foundation, roof and automatic dimensions as the wall
// split there, while Add Break and a wall drawn across another still divide
// walls.

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from '../../core/editor-test-env';
import { closestOnSegment, dist, type Vec2 } from '../../core/geometry';
import { editTools, runEditTool } from '../../core/edit-tools';
import { installEditTools } from '../../core/edit-tools-builtin';
import { addWall, clone, emptyPlan, PlanStore, splitWall, type PlanData } from '../../core/model';
import { commands, features, layers } from '../../core/registry';
import { addSplitWall, joinSegments, polyKey, ptKey, segKey, sortedKeys, wholeForm } from '../../core/tee-fixtures';
import type { NewDimension } from '../annotations/autodims';
import { exteriorDimsFor, roomDimsFor } from '../annotations/dim-tools';
import { foundationLevel } from '../foundations/model';

const P = (x: number, y: number): Vec2 => ({ x, y });

/** A 30' x 20' box; a wall at x = 120 tees into the middle of its top and bottom walls, split there (as older plans have them). */
function teePlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const box = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
  for (let i = 0; i < 4; i++) addSplitWall(d, L, box[i], box[(i + 1) % 4], 6, 96);
  addSplitWall(d, L, P(120, 0), P(120, 240), 4.5, 96);
  return d;
}

/**
 * A plan editor at 1 px per inch on `plan` with the walls feature started
 * (its corner press hook) and Select Objects active, the automatic roof
 * hidden (its planes would cover the walls' outer faces).
 */
async function editor(plan: PlanData): Promise<TestEditor> {
  const t = await createTestEditor();
  const app = t.app as unknown as { isLayerVisible: (id: string, setId?: string) => boolean };
  app.isLayerVisible = (id) => id !== 'roof' && (layers.get(id)?.visible ?? true);
  t.app.store.load(plan);
  features.get('walls')?.init?.(t.app);
  t.editor.invalidate();
  t.setTool('select');
  return t;
}

/** The walls as joined runs, by thickness. */
function shapes(t: TestEditor): string[] {
  const by = new Map<number, Vec2[][]>();
  for (const w of t.app.store.wallsOn(t.app.levelId)) by.set(w.thickness, [...(by.get(w.thickness) ?? []), [w.a, w.b]]);
  return [...by].flatMap(([k, segs]) => sortedKeys(joinSegments(segs.map(([a, b]) => ({ a, b })))).map((x) => `${k} ${x}`)).sort();
}

/** The same gesture on the plan split at its T's and on the plan with those walls whole: the walls come out the same. */
async function bothForms(gesture: (t: TestEditor) => void): Promise<{ split: string[]; whole: string[] }> {
  const plan = teePlan();
  const out: string[][] = [];
  for (const form of [clone(plan), wholeForm(plan)]) {
    const t = await editor(form);
    gesture(t);
    out.push(shapes(t));
  }
  return { split: out[0], whole: out[1] };
}

describe('the end of a wall teeing into a whole wall', () => {
  it('slides along that wall when its end handle is dragged, as along the pieces of a split wall', async () => {
    // To Allowed Angles of the wall turning about its far end: 15° either way, 30°.
    for (const to of [P(185, 5), P(55, -3), P(258, 10)]) {
      const { split, whole } = await bothForms((t) => {
        const stem = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.x === 120 && w.b.x === 120)!;
        t.app.select({ type: 'wall', id: stem.id });
        t.drag(P(120, 0), to, { steps: 8 });
      });
      expect(whole, `${to.x},${to.y}`).toEqual(split);
      // The top wall is still one straight run from corner to corner, and the end moved.
      expect(whole.some((k) => k.endsWith(segKey(P(0, 0), P(360, 0))))).toBe(true);
      expect(whole.some((k) => k.endsWith(segKey(P(120, 0), P(120, 240))))).toBe(false);
    }
  });

  it('slides along it from a press on that wall near the T', async () => {
    for (const [press, to] of [
      [P(123, 1), P(170, 40)],
      [P(117, -1), P(80, 30)],
    ]) {
      const { split, whole } = await bothForms((t) => t.drag(press, to, { steps: 8 }));
      expect(whole, `${press.x},${press.y}`).toEqual(split);
      expect(whole.some((k) => k.endsWith(segKey(P(0, 0), P(360, 0))))).toBe(true);
    }
  });
});

describe('the ends of walls teeing into a whole wall from both sides at one point', () => {
  /**
   * A 40' x 30' box with a wall across it at y = 180 and two walls ending on
   * that wall's middle at (240, 180): one from the middle of the top wall,
   * one from `from` below. `add` adds the walls: addWall keeps the wall
   * across whole there, addSplitWall splits it (a four-way joint).
   */
  const crossEnds = (add: typeof addWall, from: Vec2): PlanData => {
    const d = emptyPlan();
    const L = d.levels[0].id;
    const box = [P(0, 0), P(480, 0), P(480, 360), P(0, 360)];
    for (let i = 0; i < 4; i++) add(d, L, box[i], box[(i + 1) % 4], 6, 96);
    add(d, L, P(0, 180), P(480, 180), 4.5, 96);
    add(d, L, P(240, 0), P(240, 180), 4.5, 96);
    add(d, L, from, P(240, 180), 4.5, 96);
    return d;
  };
  /** Drag the end handle of the wall from the top wall to `to`, in each form: the walls after, by form. */
  const dragged = async (from: Vec2, to: Vec2): Promise<{ split: string[]; whole: string[]; before: string[] }> => {
    const out: string[][] = [];
    let before: string[] = [];
    for (const add of [addSplitWall, addWall]) {
      const t = await editor(crossEnds(add, from));
      before = shapes(t);
      const stem = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.x === 240 && w.b.x === 240 && Math.max(w.a.y, w.b.y) <= 180)!;
      t.app.select({ type: 'wall', id: stem.id });
      t.drag(P(240, 180), to, { steps: 8 });
      out.push(shapes(t));
    }
    return { split: out[0], whole: out[1], before };
  };

  it('stays where it is when they continue each other in a straight line: they cross the wall as one wall would', async () => {
    // Along the wall, off it, and back up the stem.
    for (const to of [P(300, 180), P(300, 186), P(200, 150)]) {
      const { split, whole, before } = await dragged(P(240, 360), to);
      expect({ to, whole }).toEqual({ to, whole: before });
      expect({ to, split }).toEqual({ to, split: before });
    }
  });

  it('slides along the wall with both their ends when they meet it at an angle, as at the joint of a wall split there', async () => {
    const { split, whole, before } = await dragged(P(360, 360), P(300, 186));
    expect(whole).toEqual(split);
    expect(whole).not.toEqual(before);
    // The wall across stays one straight run; both ends left (240, 180) together.
    expect(whole).toContain(`4.5 ${segKey(P(0, 180), P(480, 180))}`);
    expect(whole.some((k) => k.includes(ptKey(P(240, 180))))).toBe(false);
  });
});

describe('continuous drawing', () => {
  it('goes on from a corner on the middle of a whole wall (a T)', async () => {
    const t = await editor(wholeForm(teePlan()));
    t.setTool('wall');
    t.click(P(60, -120), { alt: true });
    t.click(P(60, 0));
    const at = (p: Vec2): boolean => t.app.store.wallsOn(t.app.levelId).some((w) => closestOnSegment(p, w.a, w.b).d < 0.5 && dist(p, w.a) > 1 && dist(p, w.b) > 1);
    // The top wall stays whole: the corner drawing goes on from is on its middle.
    expect(at(P(60, 0))).toBe(true);
    t.click(P(180, -120));
    // A wall from that corner to the click (at 45°, on the snap grid).
    const drawn = (w: { a: Vec2; b: Vec2 }): boolean => (dist(w.a, P(60, 0)) < 0.5 && dist(w.b, P(180, -120)) < 1) || (dist(w.b, P(60, 0)) < 0.5 && dist(w.a, P(180, -120)) < 1);
    expect(t.app.store.wallsOn(t.app.levelId).some(drawn)).toBe(true);
  });
});

describe('walls kept whole at T-junctions, as Chief draws them', () => {
  /** The walls on Floor 1 as "(x,y)-(x,y)" keys (either way round), sorted. */
  const keys = (t: TestEditor): string[] => t.app.store.wallsOn(t.app.levelId).map((w) => segKey(w.a, w.b)).sort();
  const BOX = [segKey(P(0, 0), P(360, 0)), segKey(P(360, 0), P(360, 240)), segKey(P(360, 240), P(0, 240)), segKey(P(0, 240), P(0, 0))];
  const PARTITION = [...BOX, segKey(P(180, 0), P(180, 240))].sort();

  /** A 30' x 20' room drawn with the Rectangular Room tool, then an Interior Wall from the middle of its top wall to the middle of its bottom wall. */
  async function drawn(): Promise<TestEditor> {
    const t = await editor(emptyPlan());
    t.setTool('room-rect');
    t.drag(P(0, 0), P(360, 240));
    t.setTool('interior-wall');
    t.drag(P(180, 0), P(180, 240));
    t.key('Escape');
    t.setTool('select');
    return t;
  }

  /** The same plan as older plans have it: each wall others tee into split there. */
  function splitCopy(t: TestEditor): PlanStore {
    const d = clone(t.app.store.data);
    for (const [hostId, stems] of t.app.store.teeStems(t.app.levelId)) {
      // From the far end back, so the host keeps its id and each cut is on the piece still holding it.
      for (const s of [...stems].reverse()) splitWall(d, d.walls.find((w) => w.id === hostId)!, s.p);
    }
    const s = new PlanStore();
    s.load(d);
    return s;
  }

  it('leaves the top and bottom walls whole when a wall is drawn from one to the other, and divides the room', async () => {
    const t = await drawn();
    expect(keys(t)).toEqual(PARTITION);
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(2);
    // A click either side of the T selects the one top wall.
    const top = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.y === 0 && w.b.y === 0)!;
    for (const x of [60, 300]) {
      t.app.select(null);
      t.click(P(x, 0));
      expect(t.sel()).toEqual([`wall:${top.id}`]);
    }
    // One undo step takes the wall away again (the top and bottom walls were never cut); redo brings it back.
    t.app.store.undo();
    expect(keys(t)).toEqual([...BOX].sort());
    t.app.store.redo();
    expect(keys(t)).toEqual(PARTITION);
  });

  it('builds the same foundation, roof and automatic dimensions as the plan split at its T’s', async () => {
    const t = await drawn();
    const whole = t.app.store;
    const split = splitCopy(t);
    const L = t.app.levelId;
    expect(split.wallsOn(L)).toHaveLength(7);
    expect([...split.teeStems(L).values()].flat()).toHaveLength(0);
    expect([...whole.teeStems(L).values()].flat()).toHaveLength(2);
    const area = (s: PlanStore): string[] => s.rooms(L).map((r) => r.area.toFixed(3)).sort();
    expect(area(whole)).toEqual(area(split));
    // Foundation: stem walls under the box only (the partition bears nothing), whole from corner to corner.
    const stems = (s: PlanStore): { a: Vec2; b: Vec2 }[] => s.data.walls.filter((w) => w.levelId === foundationLevel(s.data)?.id && w.kind === 'foundation');
    expect(stems(whole)).toHaveLength(4);
    expect(sortedKeys(joinSegments(stems(whole)))).toEqual(sortedKeys(joinSegments(stems(split))));
    // Roof planes.
    const roof = (s: PlanStore): string[] => (s.data.roofPlanes ?? []).map((p) => `${polyKey(p.outline)} ${p.pitch}`).sort();
    expect(roof(whole).length).toBeGreaterThan(0);
    expect(roof(whole)).toEqual(roof(split));
    // Auto Exterior and Room Dimensions: the same rows, the top and bottom rows locating the partition.
    const dims = (rows: NewDimension[]): string[] => rows.map((x) => [x.a, ...(x.mid ?? []), x.b].map(ptKey).sort().join(' ')).sort();
    const ext = exteriorDimsFor(whole.data, L);
    expect(dims(ext)).toEqual(dims(exteriorDimsFor(split.data, L)));
    expect(ext.some((x) => (x.mid ?? []).some((p) => Math.abs(p.x - 180) < 0.01))).toBe(true);
    expect(dims(roomDimsFor(whole.data, L, null))).toEqual(dims(roomDimsFor(split.data, L, null)));
  });

  it('makes a T without splitting the wall a dragged wall end lands on (undo and redo)', async () => {
    const t = await editor(emptyPlan());
    t.setTool('room-rect');
    t.drag(P(0, 0), P(360, 240));
    t.setTool('interior-wall');
    t.drag(P(180, 60), P(180, 240));
    t.key('Escape');
    t.setTool('select');
    const stem = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.x === 180 && w.b.x === 180)!;
    t.click(P(180, 150));
    expect(t.sel()).toEqual([`wall:${stem.id}`]);
    const before = keys(t);
    // Its free end dragged onto the middle of the top wall.
    t.drag(P(180, 60), P(180, 0), { steps: 8 });
    expect(keys(t)).toEqual(PARTITION);
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(2);
    t.app.store.undo();
    expect(keys(t)).toEqual(before);
    t.app.store.redo();
    expect(keys(t)).toEqual(PARTITION);
  });

  it('Fix Wall Connections joins a wall to the middle of another without splitting it (undo and redo)', async () => {
    const d = emptyPlan();
    const pts = [P(0, 0), P(360, 0), P(360, 240), P(0, 240)];
    for (let i = 0; i < 4; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % 4], 6, 96);
    // 4" short of the top wall's centerline (1" short of its face).
    addWall(d, 'L1', P(180, 240), P(180, 4), 4.5, 96);
    const t = await editor(d);
    const before = keys(t);
    commands.get('walls.fixConnections')!.run(t.app);
    expect(keys(t)).toEqual(PARTITION);
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(2);
    t.app.store.undo();
    expect(keys(t)).toEqual(before);
    t.app.store.redo();
    expect(keys(t)).toEqual(PARTITION);
  });

  it('Add Break still divides a wall, at a T or anywhere along it, and the break stays (undo and redo)', async () => {
    for (const x of [180, 90]) {
      const t = await drawn();
      installEditTools(t.app);
      const top = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.y === 0 && w.b.y === 0)!;
      t.click(P(270, 0));
      expect(t.sel()).toEqual([`wall:${top.id}`]);
      runEditTool(t.app, editTools.get('edit.addBreak')!, t.app.selection);
      t.click(P(x, 0));
      const broken = [...BOX.slice(1), segKey(P(0, 0), P(x, 0)), segKey(P(x, 0), P(360, 0)), segKey(P(180, 0), P(180, 240))].sort();
      expect(keys(t), `${x}`).toEqual(broken);
      // Another edit leaves the break.
      t.app.store.commit((dd) => void (dd.walls.find((w) => w.a.x === 180 && w.b.x === 180)!.height = 100));
      expect(keys(t), `${x}`).toEqual(broken);
      t.app.store.undo();
      t.app.store.undo();
      expect(keys(t), `${x}`).toEqual(PARTITION);
      t.app.store.redo();
      expect(keys(t), `${x}`).toEqual(broken);
    }
  });

  it('Add Break breaks the selected wall where another tees in, never the wall teeing in', async () => {
    // Clicks inside the top wall's body beside the partition, on either side of it: the top wall breaks at the T.
    for (const at of [P(179, 2), P(181, 1.5), P(182, 3)]) {
      const t = await drawn();
      installEditTools(t.app);
      const top = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.y === 0 && w.b.y === 0)!;
      t.app.select({ type: 'wall', id: top.id });
      runEditTool(t.app, editTools.get('edit.addBreak')!, t.app.selection);
      t.click(at);
      expect(keys(t), ptKey(at)).toEqual([...BOX.slice(1), segKey(P(0, 0), P(180, 0)), segKey(P(180, 0), P(360, 0)), segKey(P(180, 0), P(180, 240))].sort());
    }
  });

  it('Add Break divides a house wall at both corners of a garage teeing into it', async () => {
    const t = await editor(emptyPlan());
    installEditTools(t.app);
    const toasts: string[] = [];
    (t.app.ui as unknown as { toast: (m: string) => void }).toast = (m) => toasts.push(m);
    const draw = (pts: Vec2[]): void => {
      for (let i = 0; i + 1 < pts.length; i++) {
        t.setTool('wall');
        t.drag(pts[i], pts[i + 1], { steps: 4 });
      }
      t.setTool('select');
    };
    draw([P(0, 0), P(480, 0), P(480, 360), P(0, 360), P(0, 0)]);
    draw([P(480, 60), P(720, 60), P(720, 300), P(480, 300)]);
    const garage = [segKey(P(480, 60), P(720, 60)), segKey(P(720, 60), P(720, 300)), segKey(P(720, 300), P(480, 300))];
    const L = t.app.levelId;
    const right = (): string[] => keys(t).filter((k) => !garage.includes(k) && t.app.store.wallsOn(L).some((w) => segKey(w.a, w.b) === k && w.a.x === 480 && w.b.x === 480));
    expect(right()).toEqual([segKey(P(480, 0), P(480, 360))]);
    // The second break is on the newer piece, listed after the garage walls; the clicks are on the garage side of the house wall's centerline.
    for (const [y, at] of [[60, P(481, 60.5)], [300, P(482, 300.4)]] as const) {
      const w = t.app.store.wallsOn(L).find((x) => x.a.x === 480 && x.b.x === 480 && Math.min(x.a.y, x.b.y) < y && Math.max(x.a.y, x.b.y) > y)!;
      t.app.select({ type: 'wall', id: w.id });
      runEditTool(t.app, editTools.get('edit.addBreak')!, t.app.selection);
      t.click(at);
    }
    expect(toasts).toEqual([]);
    expect(right().sort()).toEqual([segKey(P(480, 0), P(480, 60)), segKey(P(480, 60), P(480, 300)), segKey(P(480, 300), P(480, 360))].sort());
    expect(garage.every((k) => keys(t).includes(k))).toBe(true);
    expect(t.app.store.wallsOn(L)).toHaveLength(9);
  });

  it('Break Wall (no selection) breaks the wall whose body is clicked, not the end of one teeing into it', async () => {
    for (const at of [P(179, 2), P(180, 3), P(182, 3)]) {
      const t = await drawn();
      t.setTool('edit-break-wall');
      t.click(at);
      expect(keys(t), ptKey(at)).toEqual([...BOX.slice(1), segKey(P(0, 0), P(180, 0)), segKey(P(180, 0), P(360, 0)), segKey(P(180, 0), P(180, 240))].sort());
    }
  });

  it('still splits both walls where a new wall crosses another (undo and redo)', async () => {
    const t = await drawn();
    t.setTool('interior-wall');
    t.drag(P(0, 120), P(360, 120));
    t.key('Escape');
    // The partition and the new wall cross at (180, 120): both split there; the walls they tee into stay whole.
    const crossed = [...BOX, ...[P(180, 0), P(180, 240), P(0, 120), P(360, 120)].map((p) => segKey(p, P(180, 120)))].sort();
    expect(keys(t)).toEqual(crossed);
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(4);
    t.app.store.undo();
    expect(keys(t)).toEqual(PARTITION);
    t.app.store.redo();
    expect(keys(t)).toEqual(crossed);
  });
});
