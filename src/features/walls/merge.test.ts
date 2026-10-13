// Auto Merge Collinear Walls (Chief, General Wall Defaults) in the plan
// editor, every feature loaded: a wall drawn on in line with a wall of the
// same specification (also while drawing continuously) becomes part of it,
// as one undo step; walls of another specification, or with the setting off,
// stay apart; a break made with Add Break stays through other edits, saving
// and loading, until the end at it is dragged away and back; and what
// features keep by wall id (wall material regions, dimension points and
// labels, stored framing, roof planes, corner trims, painted sections, the
// selection) goes with the wall the dropped one became part of.

import { describe, expect, it } from 'vitest';
import { autoMergeField } from '../../core/commands';
import { createTestEditor, type TestEditor } from '../../core/editor-test-env';
import { editTools, runEditTool } from '../../core/edit-tools';
import { installEditTools } from '../../core/edit-tools-builtin';
import type { Vec2 } from '../../core/geometry';
import { autoMergeOn, clone, emptyPlan, mergeCollinearWalls, PlanStore, requestWallMerge, reverseWall, splitWall, type Opening, type PlanData, type Wall } from '../../core/model';
import { commands, entityTypes, features, type Field } from '../../core/registry';
import { ptKey } from '../../core/tee-fixtures';
import { sectionsFor } from '../../core/ui/panels';
import type { DimAnchor } from '../annotations/types';
import type { CornerTrim } from '../moldings/corner-trim';
import type { StoredMember } from '../framing/objects';
import { dimPoints } from '../annotations/data';
import { mullComponents } from '../door-window-library/mulled';
import { footingShift } from '../foundations/build3d';
import { sideInfo } from '../door-window-library/resolve';
import { applyWallResize, dimWallResize } from '../annotations/dim-entity';
import { faceSpans, paintedFace, roomFaceKey } from '../rooms/faces';
import { importDefaults, resetSettings } from '../templates/defaults-ui';
import { moveWallEnd } from './anchors';
import { resizedEnds } from './data';
import { wallFrame } from './pieces';

const P = (x: number, y: number): Vec2 => ({ x, y });
const wall = (id: string, a: Vec2, b: Vec2, extra: Partial<Wall> = {}): Wall => ({ id, levelId: 'L1', a, b, thickness: 6, height: 96, ...extra });

/** A test editor on Floor 1 with the walls feature started and `tool` active. */
async function editor(tool = 'wall', plan?: PlanData): Promise<TestEditor> {
  const t = await createTestEditor();
  if (plan) t.app.store.load(plan);
  features.get('walls')?.init?.(t.app);
  installEditTools(t.app);
  t.editor.invalidate();
  t.setTool(tool);
  return t;
}

const faceSpansOf = (s: PlanStore, w: Wall): ReturnType<typeof faceSpans> => faceSpans(s, w, 'left');
const wallsAt = (t: TestEditor, y: number): Wall[] => t.app.store.wallsOn(t.app.levelId).filter((w) => w.a.y === y && w.b.y === y);

describe('drawing a wall on in line with another', () => {
  it('makes one wall of a collinear continuation of the same specification, as one undo step', async () => {
    const t = await editor();
    t.drag(P(0, 0), P(240, 0));
    const first = JSON.stringify(t.app.store.data.walls);
    t.drag(P(240, 0), P(480, 0));
    expect(t.walls()).toEqual(['(0,0)-(480,0)']);
    t.app.store.undo();
    expect(JSON.stringify(t.app.store.data.walls)).toBe(first);
    t.app.store.redo();
    expect(t.walls()).toEqual(['(0,0)-(480,0)']);
  });

  it('makes one wall of walls drawn toward or away from each other, as one undo step', async () => {
    const t = await editor();
    t.drag(P(0, 0), P(240, 0));
    const first = JSON.stringify(t.app.store.data.walls);
    // Toward its end from the far side: the new wall is turned around and becomes part of the first.
    t.drag(P(480, 0), P(240, 0));
    expect(t.walls()).toEqual(['(0,0)-(480,0)']);
    t.app.store.undo();
    expect(JSON.stringify(t.app.store.data.walls)).toBe(first);
    // Away from its start: the new wall is turned around and the first becomes part of it.
    t.drag(P(0, 0), P(-240, 0));
    expect(t.walls()).toEqual(['(-240,0)-(240,0)']);
  });

  it('draws one wall along a straight line while drawing continuously, and goes on from its end', async () => {
    for (const tool of ['wall', 'foundation-wall']) {
      const t = await editor(tool);
      t.click(P(0, 0), { alt: true });
      t.click(P(120, 0));
      t.click(P(240, 0));
      t.click(P(360, 0));
      expect(t.walls(), tool).toEqual(['(0,0)-(360,0)']);
      t.click(P(360, 120));
      expect(t.walls(), tool).toEqual(['(0,0)-(360,0)', '(360,0)-(360,120)']);
    }
  });

  it('keeps walls of another thickness, type or height apart', async () => {
    const t = await editor();
    t.drag(P(0, 0), P(240, 0));
    t.setTool('interior-wall');
    t.drag(P(240, 0), P(480, 0));
    expect(wallsAt(t, 0)).toHaveLength(2);
    const h = await editor();
    h.drag(P(0, 0), P(240, 0));
    h.app.store.commit((d) => void (d.walls[0].height = 120));
    h.drag(P(240, 0), P(480, 0));
    expect(wallsAt(h, 0)).toHaveLength(2);
  });

  it('makes one wall of a room wall and its continuation beyond the room, its layers turned outside again', async () => {
    for (const tool of ['wall', 'interior-wall']) {
      const t = await editor(tool);
      t.drag(P(0, 0), P(240, 0));
      t.drag(P(240, 0), P(240, 120));
      t.drag(P(240, 120), P(0, 120));
      t.drag(P(0, 120), P(0, 0));
      // The room's walls turn their exterior layer outside (to the right of each); the wall drawn on has no outside.
      expect(wallsAt(t, 0)[0], tool).toMatchObject({ extSide: 'right', reverseLayers: true });
      t.drag(P(240, 0), P(480, 0));
      expect(wallsAt(t, 0).map((w) => [w.a, w.b]), tool).toEqual([[P(0, 0), P(480, 0)]]);
      expect(wallsAt(t, 0)[0], tool).toMatchObject({ extSide: 'right', reverseLayers: true });
      // Drawn on toward the room's other end, the wall kept is the new one, and it is turned outside too.
      t.drag(P(-240, 0), P(0, 0));
      expect(wallsAt(t, 0).map((w) => [w.a, w.b]), tool).toEqual([[P(-240, 0), P(480, 0)]]);
      expect(wallsAt(t, 0)[0], tool).toMatchObject({ extSide: 'right', reverseLayers: true });
    }
  });

  it('keeps a Reverse Layers chosen on one of them apart', async () => {
    const t = await editor();
    t.drag(P(0, 0), P(240, 0));
    t.drag(P(240, 0), P(240, 120));
    t.drag(P(240, 120), P(0, 120));
    t.drag(P(0, 120), P(0, 0));
    const id = wallsAt(t, 0)[0].id;
    t.app.store.commit((d) => void delete d.walls.find((w) => w.id === id)!.reverseLayers);
    expect(t.app.store.wall(id)!.reverseLayers).toBeUndefined();
    t.drag(P(240, 0), P(480, 0));
    expect(wallsAt(t, 0)).toHaveLength(2);
  });

  it('merges walls of one Wall Type whether it was chosen by hand, by the tool or by position', async () => {
    const t = await editor();
    t.drag(P(0, 0), P(240, 0));
    const typeId = t.app.store.data.walls[0].typeId;
    // Chosen by hand in the Wall Specification (the same type the Exterior Wall tool gives).
    t.app.store.commit((d) => void delete d.walls[0].typeAuto);
    t.drag(P(240, 0), P(480, 0));
    expect(wallsAt(t, 0).map((w) => [w.a, w.b, w.typeId, w.typeAuto])).toEqual([[P(0, 0), P(480, 0), typeId, undefined]]);
    // An older plan's wall typed by position, and a wall drawn on with the tool: the type picked by hand or by the
    // tool stays the merged wall's, rather than following where it is.
    const old = emptyPlan();
    old.walls = [wall('w1', P(0, 0), P(240, 0), { typeAuto: 'position' } as Partial<Wall>)];
    const p = await editor('wall', old);
    expect(p.app.store.wall('w1')).toMatchObject({ typeId, typeAuto: 'position' });
    p.drag(P(240, 0), P(480, 0));
    expect(wallsAt(p, 0).map((w) => [w.id, w.a, w.b, w.typeAuto])).toEqual([['w1', P(0, 0), P(480, 0), 'exterior']]);
    // Another type stays apart.
    p.setTool('interior-wall');
    p.drag(P(480, 0), P(600, 0));
    expect(wallsAt(p, 0)).toHaveLength(2);
  });

  it('merges a wall imported from IFC, or locked at another point, with a wall drawn on from it', async () => {
    for (const extra of [{ ifcGuid: '2O2Fr$t4X7Zf8NOew3FLOH' }, { lock: 'end' }] as Partial<Wall>[]) {
      const d = emptyPlan();
      d.walls = [wall('w1', P(0, 0), P(240, 0), { typeAuto: 'position', ...extra } as Partial<Wall>)];
      const t = await editor('wall', d);
      t.drag(P(240, 0), P(480, 0));
      // The merged wall keeps the kept wall's GlobalId or lock.
      expect(wallsAt(t, 0).map((w) => [w.id, w.a, w.b]), JSON.stringify(extra)).toEqual([['w1', P(0, 0), P(480, 0)]]);
      expect(t.app.store.wall('w1')).toMatchObject(extra);
    }
  });

  it('keeps an imported wall’s IFC GlobalId whichever end a wall is drawn on from, and whichever way', async () => {
    const guid = '2O2Fr$t4X7Zf8NOew3FLOH';
    for (const [a, b] of [
      [P(-240, 0), P(0, 0)],
      [P(0, 0), P(-240, 0)],
      [P(480, 0), P(240, 0)],
    ]) {
      const d = emptyPlan();
      d.walls = [wall('w1', P(0, 0), P(240, 0), { typeAuto: 'position', ifcGuid: guid } as Partial<Wall>)];
      const t = await editor('wall', d);
      t.drag(a, b);
      const merged = wallsAt(t, 0);
      expect(merged, JSON.stringify([a, b])).toHaveLength(1);
      expect(merged[0].ifcGuid, JSON.stringify([a, b])).toBe(guid);
    }
  });

  it('keeps them apart with Auto Merge Collinear Walls off in General Wall Defaults', async () => {
    const t = await editor();
    const field = autoMergeField(t.app);
    expect(field).toMatchObject({ kind: 'checkbox', label: 'Auto Merge Collinear Walls', value: true });
    if (field.kind === 'checkbox') field.set(false);
    expect(t.app.store.data.settings.autoMergeCollinearWalls).toBe(false);
    t.drag(P(0, 0), P(240, 0));
    t.drag(P(240, 0), P(480, 0));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(480,0)']);
    const again = autoMergeField(t.app);
    if (again.kind === 'checkbox') again.set(true);
    expect(t.app.store.data.settings.autoMergeCollinearWalls).toBe(true);
  });

  it('is turned back on by Restore Defaults and by Import Settings from a plan with it on (also an older one)', async () => {
    const off = async (): Promise<TestEditor> => {
      const t = await editor();
      const field = autoMergeField(t.app);
      if (field.kind === 'checkbox') field.set(false);
      expect(autoMergeOn(t.app.store.data.settings)).toBe(false);
      return t;
    };
    const t = await off();
    expect(resetSettings(t.app, 'factory')).toBe(true);
    expect(autoMergeOn(t.app.store.data.settings)).toBe(true);
    for (const old of [false, true]) {
      const m = await off();
      const src = emptyPlan();
      if (old) delete src.settings.autoMergeCollinearWalls;
      (m.app as unknown as { files: unknown }).files = { open: async () => ({ name: 'on.house', text: JSON.stringify(src) }) };
      (m.app.ui as unknown as { dialog: () => Promise<string> }).dialog = async () => 'ok';
      await importDefaults(m.app);
      expect(autoMergeOn(m.app.store.data.settings), `older file ${old}`).toBe(true);
    }
  });
});

describe('Add Break', () => {
  /** A 20' wall broken at 120 with Add Break; the second piece selected. */
  async function brokenWall(): Promise<{ t: TestEditor; first: string; second: string }> {
    const t = await editor();
    t.drag(P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(60, 0));
    runEditTool(t.app, editTools.get('edit.addBreak')!, t.app.selection);
    t.click(P(120, 0));
    t.setTool('select');
    const [first, second] = wallsAt(t, 0)
      .sort((a, b) => a.a.x - b.a.x)
      .map((w) => w.id);
    return { t, first, second };
  }

  it('shows a break as a line across the wall (Chief), unlike a wall end at a corner or a T', async () => {
    /** Lines drawn on the walls layer that are not walls: [x0, y0, x1, y1], rounded. */
    const marks = (t: TestEditor): number[][] =>
      t.editor
        .buildDisplayList(t.app.levelId)
        .flatMap((p) => (p.layer === 'walls' && p.k === 'poly' && !p.closed && !p.ref ? [p.pts.flatMap((q) => [Math.round(q.x * 100) / 100 + 0, Math.round(q.y * 100) / 100 + 0])] : []));
    const { t } = await brokenWall();
    const across = wallsAt(t, 0)[0].thickness;
    expect(marks(t).map((m) => [m[0], m[2], Math.abs(Math.abs(m[1] - m[3]) - across) < 0.02])).toEqual([[120, 120, true]]);
    // In black, over the walls' white fills.
    const prims = t.editor.buildDisplayList(t.app.levelId);
    const mark = prims.findIndex((p) => p.layer === 'walls' && p.k === 'poly' && !p.closed && !p.ref);
    expect(prims[mark]).toMatchObject({ stroke: { color: '#000000' } });
    expect(Math.max(...prims.map((p, i) => (p.layer === 'walls' && p.k === 'poly' && p.closed && p.fill ? i : -1)))).toBeLessThan(mark);
    // A box (corners) with a wall teeing into its top wall: no more marks; none once the break is gone.
    t.setTool('wall');
    t.drag(P(240, 0), P(240, 120));
    t.drag(P(240, 120), P(0, 120));
    t.drag(P(0, 120), P(0, 0));
    t.setTool('interior-wall');
    t.drag(P(60, 0), P(60, 120));
    t.setTool('select');
    expect(marks(t)).toHaveLength(1);
    t.app.store.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(wallsAt(t, 0)).toHaveLength(1);
    expect(marks(t)).toEqual([]);
  });

  it('leaves a break that stays through other edits, saving and loading', async () => {
    const { t } = await brokenWall();
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(120,0)-(240,0)']);
    t.setTool('wall');
    t.drag(P(0, 120), P(240, 120));
    t.app.store.commit((d) => void (d.walls.find((w) => w.a.y === 120)!.height = 108));
    expect(wallsAt(t, 0)).toHaveLength(2);
    const s = new PlanStore();
    s.load(JSON.parse(JSON.stringify(t.app.store.data)));
    s.commit(() => {});
    expect(s.wallsOn(s.data.levels[0].id).filter((w) => w.a.y === 0)).toHaveLength(2);
  });

  it('is removed by dragging the end at it away and back (Chief: Removing Wall Breaks); the selection follows', async () => {
    const { t, first, second } = await brokenWall();
    t.app.select({ type: 'wall', id: second });
    const before = JSON.stringify(t.app.store.data.walls);
    t.down(P(120, 0));
    t.move(P(130, 0));
    t.move(P(150, 0));
    t.move(P(122, 0));
    t.up(P(122, 0));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    expect(t.sel()).toEqual([`wall:${first}`]);
    t.app.store.undo();
    expect(JSON.stringify(t.app.store.data.walls)).toBe(before);
  });

  it('is removed where its end is dragged along the wall', async () => {
    const { t, second } = await brokenWall();
    t.app.select({ type: 'wall', id: second });
    t.drag(P(120, 0), P(160, 0), { steps: 6 });
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
  });

  it('keeps doors and windows where they are when the end at it is dragged over them, removing it', async () => {
    for (const [piece, kind, at, to] of [
      ['second', 'door', 140, P(150, 0)],
      ['first', 'window', 100, P(90, 0)],
    ] as const) {
      const { t, ...ids } = await brokenWall();
      const id = ids[piece];
      const start = t.app.store.wall(id)!.a.x;
      t.app.store.commit((d) => void d.openings.push({ id: 'o', wallId: id, kind, offset: at - start, width: 30, height: 48, sill: kind === 'door' ? 0 : 36 }));
      t.app.select({ type: 'wall', id });
      t.drag(P(120, 0), to, { steps: 6 });
      expect(t.walls(), kind).toEqual(['(0,0)-(240,0)']);
      const o = t.app.store.opening('o')!;
      expect(t.app.store.wall(o.wallId)!.a.x + o.offset, kind).toBeCloseTo(at, 6);
      expect(o.width, kind).toBe(30);
    }
  });

  it('moves, and stays, where a segment’s length or end is typed in the Wall Specification', async () => {
    const field = (t: TestEditor, id: string, label: string): Field => sectionsFor(t.app, { type: 'wall', id }).flatMap((x) => x.fields).find((f) => f.label === label)!;
    const typed = async (piece: 'first' | 'second', label: string, value: number): Promise<string[]> => {
      const b = await brokenWall();
      const f = field(b.t, b[piece], label);
      if (f.kind === 'length') f.set(value);
      return b.t.walls();
    };
    expect(await typed('first', 'Wall length', 100)).toEqual(['(0,0)-(100,0)', '(100,0)-(240,0)']);
    expect(await typed('first', 'Wall length', 150)).toEqual(['(0,0)-(150,0)', '(150,0)-(240,0)']);
    expect(await typed('second', 'Start X', 100)).toEqual(['(0,0)-(100,0)', '(100,0)-(240,0)']);
    const m = await brokenWall();
    m.t.app.store.commit((d) => moveWallEnd(d, m.t.app.levelId, P(120, 0), P(100, 0)));
    expect(m.t.walls()).toEqual(['(0,0)-(100,0)', '(100,0)-(240,0)']);
  });

  it('stays where the end of a wall teeing in at it is dragged without moving the joint', async () => {
    for (const to of [P(120, -30), P(120, 20), P(126, 0)]) {
      const { t } = await brokenWall();
      t.setTool('interior-wall');
      t.drag(P(120, 120), P(120, 0));
      t.setTool('select');
      const stem = t.app.store.wallsOn(t.app.levelId).find((w) => w.a.x === 120 && w.b.x === 120)!;
      t.app.select({ type: 'wall', id: stem.id });
      const before = JSON.stringify(t.app.store.data.walls);
      const steps = t.app.store.history().undo.length;
      t.drag(P(120, 0), to, { steps: 6 });
      expect(wallsAt(t, 0), JSON.stringify(to)).toHaveLength(2);
      expect(JSON.stringify(t.app.store.data.walls), JSON.stringify(to)).toBe(before);
      expect(t.app.store.history().undo.length, JSON.stringify(to)).toBe(steps);
    }
  });

  it('stays where walls meet the break from both sides', async () => {
    const { t, second } = await brokenWall();
    for (const [a, b] of [
      [P(120, 0), P(120, 120)],
      [P(120, -120), P(120, 0)],
    ]) {
      t.setTool('interior-wall');
      t.drag(a, b);
    }
    t.setTool('select');
    expect(t.walls()).toHaveLength(4);
    t.app.select({ type: 'wall', id: second });
    t.down(P(120, 0));
    t.move(P(124, 0));
    t.move(P(121, 0));
    t.up(P(121, 0));
    expect(wallsAt(t, 0)).toHaveLength(2);
  });
});

describe('moving and joining walls', () => {
  /** Walls along y = 0: a (0..120) and b (120..240) broken at 120, and c (300..480) on its own. */
  function row(): PlanData {
    const d = emptyPlan();
    d.walls = [wall('a', P(0, 0), P(120, 0)), wall('b', P(120, 0), P(240, 0)), wall('c', P(300, 0), P(480, 0))];
    return d;
  }
  const move = (t: TestEditor, ids: string[], delta: Vec2): void => {
    const refs = ids.map((id) => ({ type: 'wall', id }));
    t.app.store.commit((d) => {
      for (const r of refs) entityTypes.get('wall')!.translate!(d, r.id, delta, refs);
    });
  };

  it('merges a wall moved end to end onto a collinear wall that stays, not walls moved together', async () => {
    const t = await editor('select', row());
    move(t, ['c'], P(-60, 0));
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(120,0)-(420,0)']);
    expect(t.app.store.wall('c')).toBeUndefined();
    t.app.store.undo();
    // Moved together, a and b keep the break between them.
    move(t, ['a', 'b'], P(0, 24));
    expect(t.walls()).toEqual(['(0,24)-(120,24)', '(120,24)-(240,24)', '(300,0)-(480,0)']);
  });

  it('merges a copy pasted end to end onto a collinear wall, which is then selected as the wall it became part of', async () => {
    const t = await editor('select', row());
    t.app.select({ type: 'wall', id: 'c' });
    t.editor.copySelection();
    t.editor.beginPasteMode();
    // The copy's centre lands at the pointer: from 300..480 to 120..300, along b (not added again) and on to
    // c, so it joins both of them. The break at 120 stays.
    t.move(P(210, 0));
    t.click(P(210, 0));
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(120,0)-(480,0)']);
    expect(t.sel()).toEqual(['wall:b']);
  });

  it('keeps the wall a moved or replicated wall became part of selected (Point to Point Move, Transform/Replicate)', async () => {
    const t = await editor('select', row());
    t.app.select({ type: 'wall', id: 'c' });
    runEditTool(t.app, editTools.get('edit.p2pMove')!, t.app.selection);
    t.click(P(300, 0));
    t.click(P(240, 0));
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(120,0)-(420,0)']);
    expect(t.sel()).toEqual(['wall:b']);
    // Transform/Replicate: one copy of a, 120" on, starts at a's end and becomes part of it.
    const d = emptyPlan();
    d.walls = [wall('a', P(0, 0), P(120, 0))];
    const r = await editor('select', d);
    r.app.select({ type: 'wall', id: 'a' });
    const doc = (globalThis as { document?: unknown }).document;
    const inputs: { value: string }[] = [];
    const el = (tag: string): Record<string, unknown> => {
      const x: Record<string, unknown> = { classList: { add() {} }, append() {}, addEventListener() {}, value: '' };
      if (tag === 'input') inputs.push(x as { value: string });
      return x;
    };
    (globalThis as { document?: unknown }).document = { createElement: el };
    try {
      (r.app.ui as unknown as { dialog: (o: { body: (el: unknown) => void }) => Promise<string> }).dialog = async (o) => {
        o.body(el('div'));
        // X, Y, Angle, Copies.
        [inputs[0].value, inputs[1].value, inputs[2].value, inputs[3].value] = ['120', '0', '0', '1'];
        return 'ok';
      };
      runEditTool(r.app, editTools.get('edit.transform')!, r.app.selection);
      await new Promise((done) => setTimeout(done, 20));
    } finally {
      (globalThis as { document?: unknown }).document = doc;
    }
    expect(r.walls()).toEqual(['(0,0)-(240,0)']);
    expect(r.sel()).toEqual(['wall:a']);
  });

  it('merges walls a typed length joins end to end, in the Wall Specification or a dimension, keeping windows in place', async () => {
    // a (0..100) with a window at 50, b (120..240).
    const gap = (): PlanData => {
      const d = emptyPlan();
      d.walls = [wall('a', P(0, 0), P(100, 0)), wall('b', P(120, 0), P(240, 0))];
      d.openings = [{ id: 'win', wallId: 'a', kind: 'window', offset: 50, width: 24, height: 36, sill: 30 }];
      return d;
    };
    const t = await editor('select', gap());
    const f = sectionsFor(t.app, { type: 'wall', id: 'a' }).flatMap((x) => x.fields).find((x) => x.label === 'Wall length')!;
    if (f.kind === 'length') f.set(120);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    const center = (e: TestEditor): number => {
      const o = e.app.store.opening('win')!;
      const w = e.app.store.wall(o.wallId)!;
      return w.a.x + o.offset;
    };
    // Typed into a dimension from a's start to its end (the end moves), and from its end to its start (the start moves).
    for (const [ends, walls] of [
      [['a', 'b'], ['(0,0)-(240,0)']],
      [['b', 'a'], ['(-20,0)-(100,0)', '(120,0)-(240,0)']],
    ] as const) {
      const e = await editor('select', gap());
      e.app.store.commit((d) => {
        const at = (end: 'a' | 'b'): Vec2 => (end === 'a' ? P(0, 0) : P(100, 0));
        d.dimensions = [{ id: 'd1', levelId: 'L1', kind: 'aligned', a: at(ends[0]), b: at(ends[1]), offset: 30, anchors: ends.map((end) => ({ k: 'wend', w: 'a', end, side: 0 })) as DimAnchor[] }];
      });
      const r = dimWallResize(e.app, 'd1');
      expect(r, ends.join()).not.toBeNull();
      expect(applyWallResize(e.app, r!, 120), ends.join()).toBe(true);
      expect(e.walls(), ends.join()).toEqual(walls);
      expect(center(e), ends.join()).toBeCloseTo(50, 6);
    }
  });

  it('merges the walls Fix Wall Connections joins end to end, not those a wall is drawn to', async () => {
    const d = row();
    d.walls[2] = wall('c', P(244, 0), P(480, 0));
    const t = await editor('select', d);
    commands.get('walls.fixConnections')!.run(t.app);
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(120,0)-(480,0)']);
    // A wall drawn to the break tees in there; the break stays.
    t.setTool('interior-wall');
    t.drag(P(120, 120), P(120, 0));
    t.key('Escape');
    expect(wallsAt(t, 0)).toHaveLength(2);
  });
});

describe('paint on one room’s part of a side (sections)', () => {
  /**
   * A 30' x 10' box whose bottom wall is broken at x = 180 (Add Break) into
   * A (0..180) and B (180..360, or drawn back from 360: `turned`); walls tee
   * in from inside at x = 90 and 270, so A's inside faces rooms r1 and r2,
   * and B's r2 and r3.
   */
  function plan(turned: boolean): PlanData {
    const d = emptyPlan();
    d.walls = [
      wall('A', P(0, 0), P(180, 0)),
      turned ? wall('B', P(360, 0), P(180, 0)) : wall('B', P(180, 0), P(360, 0)),
      wall('C', P(360, 0), P(360, 120)),
      wall('D', P(360, 120), P(0, 120)),
      wall('E', P(0, 120), P(0, 0)),
      wall('S1', P(90, 0), P(90, 120), { thickness: 4.5 }),
      wall('S2', P(270, 0), P(270, 120), { thickness: 4.5 }),
    ];
    d.roomTags = [
      { id: 'r1', levelId: 'L1', at: P(45, 60) },
      { id: 'r2', levelId: 'L1', at: P(180, 60) },
      { id: 'r3', levelId: 'L1', at: P(315, 60) },
    ];
    return d;
  }
  /** The plan with each room part of A's and B's inside painted, by the keys the Material Painter writes. */
  async function painted(paint: { A?: Record<string, string>; B?: Record<string, string> }, turned = false): Promise<TestEditor> {
    const t = await editor('select', plan(turned));
    const s = t.app.store;
    s.commit((d) => {
      for (const id of ['A', 'B'] as const) {
        const inside = id === 'B' && turned ? 'right' : 'left';
        for (const [room, m] of Object.entries(paint[id] ?? {})) d.materials[roomFaceKey(s, s.wall(id)!, inside, room)] = m;
      }
    });
    return t;
  }
  const merge = (t: TestEditor): void => t.app.store.commit((d) => requestWallMerge(d, 'L1', P(180, 0), ['B']));
  const sections = (t: TestEditor): Record<string, string> => Object.fromEntries(Object.entries(t.app.store.data.materials).filter(([k]) => k.includes('@')));

  it('keeps apart walls whose parts of one room are painted differently, or on one of them only', async () => {
    for (const turned of [false, true]) {
      for (const paint of [{ A: { r2: 'paint-blue' }, B: { r2: 'paint-red' } }, { B: { r2: 'paint-red' } }, { A: { r2: 'paint-blue' } }]) {
        const t = await painted(paint, turned);
        const before = sections(t);
        const why = JSON.stringify({ paint, turned });
        expect(Object.keys(before).length, why).toBeGreaterThan(0);
        merge(t);
        expect(wallsAt(t, 0), why).toHaveLength(2);
        expect(sections(t), why).toEqual(before);
      }
    }
  });

  it('merges walls painted alike in the rooms both face, with the paint of rooms only one faces', async () => {
    for (const turned of [false, true]) {
      const t = await painted({ A: { r1: 'paint-green', r2: 'paint-blue' }, B: { r2: 'paint-blue', r3: 'paint-red' } }, turned);
      merge(t);
      expect(wallsAt(t, 0).map((w) => [w.id, w.a, w.b]), String(turned)).toEqual([['A', P(0, 0), P(360, 0)]]);
      expect(sections(t), String(turned)).toEqual({ 'A:left@r1': 'paint-green', 'A:left@r2': 'paint-blue', 'A:left@r3': 'paint-red' });
    }
  });
});

describe('paint on part of a side, by the room it faces, as walls are broken and joined again', () => {
  /** A 40' x 20' box whose top wall (0,0)-(480,0) meets a wall from the top to the bottom at x = 240: rooms rL and rR. */
  function box(): PlanData {
    const d = emptyPlan();
    d.walls = [
      wall('T', P(0, 0), P(480, 0)),
      wall('R', P(480, 0), P(480, 240)),
      wall('B', P(480, 240), P(0, 240)),
      wall('L', P(0, 240), P(0, 0)),
      wall('S', P(240, 0), P(240, 240), { thickness: 4.5 }),
    ];
    d.roomTags = [
      { id: 'rL', levelId: 'L1', at: P(120, 120) },
      { id: 'rR', levelId: 'L1', at: P(360, 120) },
    ];
    return d;
  }
  /** Paint a room's part of the top walls' inside (+y, their left side), by the key the Material Painter writes. */
  const paint = (t: TestEditor, room: string, m: string): void => {
    const s = t.app.store;
    s.commit((d) => {
      for (const w of wallsAt(t, 0)) if (faceSpansOf(s, w).some((sp) => sp.room?.id === room)) d.materials[roomFaceKey(s, w, 'left', room)] = m;
    });
  };
  /** What the inside of the top shows every 30", by room. */
  const shown = (t: TestEditor): string[] =>
    [...Array(16).keys()].map((i) => {
      const x = 15 + i * 30;
      const w = wallsAt(t, 0).find((v) => Math.min(v.a.x, v.b.x) < x && Math.max(v.a.x, v.b.x) > x)!;
      const sp = faceSpansOf(t.app.store, w).find((f) => {
        const s = Math.abs(x - w.a.x);
        return f.f0 <= s && f.f1 >= s;
      });
      return `${x} ${sp?.room?.id} ${paintedFace(t.app.store.data, w.id, 'left', sp?.room?.id ?? null) ?? '-'}`;
    });
  const breakAt = (t: TestEditor, x: number): void => t.app.store.commit((d) => void splitWall(d, d.walls.find((w) => w.id === 'T')!, P(x, 0)));
  const join = (t: TestEditor, x: number): void => t.app.store.commit((d) => requestWallMerge(d, 'L1', P(x, 0)));

  it('removes a break painted before or after it was made (dragged away and back), each room’s part keeping its paint', async () => {
    for (const order of ['break, paint', 'paint, break']) {
      const t = await editor('select', box());
      if (order === 'break, paint') breakAt(t, 120);
      paint(t, 'rL', 'paint-red');
      if (order === 'paint, break') breakAt(t, 120);
      expect(wallsAt(t, 0), order).toHaveLength(2);
      const before = shown(t);
      expect(before.filter((x) => x.endsWith('paint-red')), order).toHaveLength(8);
      join(t, 120);
      expect(wallsAt(t, 0), order).toHaveLength(1);
      expect(shown(t), order).toEqual(before);
    }
  });

  it('removes a break made at a T after a room on one side is painted again', async () => {
    const t = await editor('select', box());
    paint(t, 'rL', 'paint-red');
    paint(t, 'rR', 'paint-blue');
    breakAt(t, 240);
    paint(t, 'rL', 'paint-green');
    const before = shown(t);
    expect(before.filter((x) => x.endsWith('paint-green'))).toHaveLength(8);
    join(t, 240);
    expect(wallsAt(t, 0)).toHaveLength(1);
    expect(shown(t)).toEqual(before);
  });
});

describe('what features keep by wall id goes with the merged wall', () => {
  /**
   * A 20' x 10' box whose top wall is broken at x = 120, where a wall tees in
   * from inside: w2 (0..120, kept when they merge) and w1 (120..240, dropped;
   * its id sorts first, so the roof plane over the top would be renamed).
   */
  function plan(): PlanData {
    const d = emptyPlan();
    const retain = { retainFraming: true } as Partial<Wall>;
    d.walls = [
      wall('w2', P(0, 0), P(120, 0), retain),
      wall('w1', P(120, 0), P(240, 0), retain),
      wall('w3', P(240, 0), P(240, 120)),
      wall('w4', P(240, 120), P(0, 120)),
      wall('w5', P(0, 120), P(0, 0)),
      wall('w6', P(120, 0), P(120, 120), { thickness: 4.5 }),
    ];
    d.roomTags = [
      { id: 'r1', levelId: 'L1', at: P(180, 60) },
      { id: 'r2', levelId: 'L1', at: P(60, 60) },
    ];
    // Left of the top walls (+y) is inside.
    d.wallRegions = [
      { id: 'm1', wallId: 'w1', side: 'left', s0: 30, s1: 60, y0: 0, y1: 48 },
      { id: 'm2', wallId: 'w1', side: 'left', s0: 0, s1: 120, y0: 0, y1: 0, full: true },
    ];
    d.dimensions = [
      {
        id: 'dim',
        levelId: 'L1',
        a: P(180, 0),
        b: P(240, 0),
        offset: -24,
        kind: 'aligned',
        anchors: [{ k: 'wpt', w: 'w1', s: 60, side: 0 }, { k: 'wend', w: 'w1', end: 'b', side: 0 }] as DimAnchor[],
      },
    ];
    d.annotations = [{ id: 'lab', levelId: 'L1', kind: 'label', target: { type: 'wall', id: 'w1' }, at: P(180, -30), tip: P(180, 0), size: 8 }];
    const stud: StoredMember = { id: 'sm1', levelId: 'L1', role: 'stud', group: 'wall', size: '2x4', g: [180, 0, 0, 180, 92, 0, 1.5, 3.5, 1, 0, 0], owner: 'wall:w1' };
    d.framingMembers = [stud];
    d.materials['w1:left@r1'] = 'paint-blue';
    return d;
  }

  it('re-homes regions, dimension points and labels, stored framing, painted sections and roof planes', async () => {
    const t = await editor('select', plan());
    const s = t.app.store;
    const roofIds = (s.data.roofPlanes ?? []).filter((p) => p.auto).map((p) => p.id).sort();
    expect(roofIds).toContain('rf_w1');
    s.data.materials['rf_w1:surface'] = 'roof-red';
    const points = dimPoints(s.data.dimensions![0]);
    s.commit((d) => requestWallMerge(d, 'L1', P(120, 0)));
    expect(s.wall('w1')).toBeUndefined();
    expect(s.wall('w2')).toMatchObject({ a: P(0, 0), b: P(240, 0) });
    // A rectangle stays where it was; the full region on the dropped part still starts at the T, which it follows.
    expect(s.data.wallRegions!.find((r) => r.id === 'm1')).toMatchObject({ wallId: 'w2', s0: 150, s1: 180 });
    expect(s.data.wallRegions!.find((r) => r.id === 'm2')).toMatchObject({ wallId: 'w2', s0: 120, s1: 240, from: { stem: 'w6', end: 'a' } });
    const dim = s.data.dimensions![0];
    expect(dim.anchors).toEqual([
      { k: 'wpt', w: 'w2', s: 180, side: 0 },
      { k: 'wend', w: 'w2', end: 'b', side: 0 },
    ]);
    expect(dimPoints(dim)).toEqual(points);
    expect(s.data.annotations!.find((a) => a.id === 'lab')).toMatchObject({ target: { type: 'wall', id: 'w2' } });
    expect(s.data.framingMembers!.find((m) => m.id === 'sm1')).toMatchObject({ owner: 'wall:w2' });
    expect(s.data.materials['w2:left@r1']).toBe('paint-blue');
    expect(Object.keys(s.data.materials).some((k) => k.startsWith('w1:'))).toBe(false);
    // The roof over the merged wall is the same, so its planes keep their ids, and their paint.
    expect((s.data.roofPlanes ?? []).filter((p) => p.auto).map((p) => p.id).sort()).toEqual(roofIds);
    expect(s.data.materials['rf_w1:surface']).toBe('roof-red');
    // A selected automatic framing member of the dropped wall becomes the merged wall's member there.
    expect(entityTypes.get('framing-member')!.mergedId!(t.app, 'auto:wall:w1|stud|1,2,3|4,5,6')).toBe('auto:wall:w2|stud|1,2,3|4,5,6');
    expect(entityTypes.get('framing-member')!.mergedId!(t.app, 'auto:wall:w3|stud|1,2,3|4,5,6')).toBeUndefined();
  });

  it('keeps Lock Start or End on the same point of a wall turned around to merge', async () => {
    // b, drawn from 240 back to 0 with Lock End (0,0), merges tail to tail with a (240..480): b is kept, turned around.
    for (const lock of ['end', undefined] as const) {
      const d = emptyPlan();
      d.walls = [wall('a', P(240, 0), P(480, 0)), wall('b', P(240, 0), P(0, 0), lock ? { lock } : {})];
      const t = await editor('select', d);
      const pinned = lock === 'end' ? P(0, 0) : P(240, 0);
      t.app.store.commit((x) => requestWallMerge(x, 'L1', P(240, 0), ['b']));
      const kept = t.app.store.wall('b')!;
      expect([kept.a, kept.b], String(lock)).toEqual([P(0, 0), P(480, 0)]);
      // A typed length keeps the locked end in place: (0,0) under Lock End; the start b had at 240 is its end now
      // (which the merge carried on to 480), so Lock Start became Lock End.
      const ends = resizedEnds(kept, 400, kept.lock ?? 'start');
      expect(lock === 'end' ? ends.a : ends.b, String(lock)).toEqual(lock === 'end' ? pinned : P(480, 0));
    }
    // reverseWall alone: Lock End and Start trade places, Center stays.
    for (const [lock, turned] of [
      ['end', undefined],
      [undefined, 'end'],
      ['start', 'end'],
      ['center', 'center'],
    ] as const) {
      const d = emptyPlan();
      const w = wall('w', P(0, 0), P(120, 0), lock ? { lock } : {});
      d.walls = [w];
      reverseWall(d, w);
      expect(w.lock, String(lock)).toBe(turned);
    }
  });

  it('keeps a window’s exterior side on a wall turned around to merge', async () => {
    /** Where the window (or a unit's component) is, and the plan direction its exterior faces. */
    const outside = (t: TestEditor, o: Opening): string => {
      const w = t.app.store.wall(o.wallId)!;
      const { u, n, at } = wallFrame(w);
      const E = sideInfo(t.app, o, w, u, n).E;
      return `${ptKey(at(o.offset, 0))} ${Math.round(E * n.x) + 0},${Math.round(E * n.y) + 0}`;
    };
    const all = (t: TestEditor): string[] => t.app.store.data.openings.flatMap((o) => [outside(t, o), ...(o.mulled ? mullComponents(o).map((c) => outside(t, c)) : [])]).sort();
    const box = [wall('o1', P(0, -120), P(240, -120)), wall('o2', P(240, -120), P(240, 120)), wall('o3', P(240, 120), P(0, 120)), wall('o4', P(0, 120), P(0, -120))];
    const unit: Opening = {
      id: 'unit',
      wallId: 'w2',
      kind: 'window',
      offset: 30,
      width: 50,
      height: 48,
      sill: 36,
      mulled: {
        components: [
          { x: 0, kind: 'window', style: 'casement', width: 24, height: 48, sill: 36 },
          { x: 26, kind: 'window', style: 'casement', width: 24, height: 48, sill: 36, reverseSides: true },
        ],
      },
    } as Opening;
    // w2 runs from 240 back to 120, head to head with w1 (0..120): turned around to merge. Free-standing (no rooms), between
    // two rooms, and as the outer wall of a room below it (where the rooms decide the exterior side).
    for (const where of ['free', 'between', 'outer'] as const) {
      const d = emptyPlan();
      const y = where === 'outer' ? -120 : 0;
      d.walls = [...(where === 'free' ? [] : box.filter((w) => where === 'between' || w.id !== 'o1')), wall('w1', P(0, y), P(120, y)), wall('w2', P(240, y), P(120, y))];
      if (where !== 'free') d.roomTags = [{ id: 'r1', levelId: 'L1', at: P(120, 60) }, ...(where === 'between' ? [{ id: 'r2', levelId: 'L1', at: P(120, -60) }] : [])];
      d.openings = [{ id: 'win', wallId: 'w2', kind: 'window', offset: 80, width: 30, height: 48, sill: 36 }, clone(unit)];
      const t = await editor('select', d);
      const before = all(t);
      t.app.store.commit((x) => requestWallMerge(x, 'L1', P(120, y)));
      expect(t.app.store.wall('w2'), where).toBeUndefined();
      expect(all(t), where).toEqual(before);
    }
  });

  it('keeps a foundation wall’s footing on the side it is moved to', async () => {
    const fw = (id: string, a: Vec2, b: Vec2): Wall => wall(id, a, b, { kind: 'foundation', footingOffset: 4 } as Partial<Wall>);
    const box = [fw('o2', P(240, -120), P(240, 120)), fw('o3', P(240, 120), P(0, 120)), fw('o4', P(0, 120), P(0, -120))];
    // The plan direction each part of the line is moved toward, at x = 60 and 180.
    const shifts = (t: TestEditor, y: number): string[] =>
      [60, 180].map((x) => {
        const w = t.app.store.wallsOn('L1').find((v) => v.a.y === y && v.b.y === y && Math.min(v.a.x, v.b.x) < x && Math.max(v.a.x, v.b.x) > x)!;
        return ptKey(footingShift(t.app.store, w));
      });
    // w1 (0..120) and w2: running the same way, or w2 back from 240 (turned around to merge), free-standing or the top of a room.
    for (const [turned, room, merges] of [
      [false, false, true],
      [true, false, false],
      [true, true, true],
    ] as const) {
      const d = emptyPlan();
      const y = room ? -120 : 0;
      d.walls = [...(room ? box : []), fw('w1', P(0, y), P(120, y)), turned ? fw('w2', P(240, y), P(120, y)) : fw('w2', P(120, y), P(240, y))];
      const t = await editor('select', d);
      const before = shifts(t, y);
      t.app.store.commit((x) => requestWallMerge(x, 'L1', P(120, y)));
      const why = JSON.stringify({ turned, room });
      expect(t.app.store.wallsOn('L1').filter((w) => w.a.y === y && w.b.y === y), why).toHaveLength(merges ? 1 : 2);
      expect(shifts(t, y), why).toEqual(before);
    }
  });

  it('keeps everything in place on a wall running the other way, turned around to merge', async () => {
    // The plan with w1 drawn from 240 back to the T: its right side (+y) is inside.
    const d = plan();
    const w1 = d.walls.find((w) => w.id === 'w1')!;
    [w1.a, w1.b] = [w1.b, w1.a];
    d.wallRegions = [
      { id: 'm1', wallId: 'w1', side: 'right', s0: 30, s1: 60, y0: 0, y1: 48 },
      { id: 'm2', wallId: 'w1', side: 'right', s0: 0, s1: 120, y0: 0, y1: 0, full: true },
    ];
    d.openings = [
      { id: 'door', wallId: 'w1', kind: 'door', offset: 30, width: 36, height: 80, sill: 0 },
      {
        id: 'unit',
        wallId: 'w1',
        kind: 'window',
        offset: 80,
        width: 62,
        height: 48,
        sill: 36,
        mulled: {
          components: [
            { x: 0, kind: 'window', style: 'casement', width: 24, height: 48, sill: 36 },
            { x: 26, kind: 'window', style: 'casement', width: 36, height: 48, sill: 36, hingeAtB: true },
          ],
        },
      } as Opening,
    ];
    d.dimensions = [
      {
        id: 'dim',
        levelId: 'L1',
        a: P(180, 0),
        mid: [P(240, 0)],
        b: P(228, 0),
        offset: -24,
        kind: 'aligned',
        anchors: [{ k: 'wpt', w: 'w1', s: 60, side: 1 }, { k: 'wend', w: 'w1', end: 'a', side: 1 }, { k: 'open', o: 'door', at: 's0', side: 1 }] as DimAnchor[],
      },
    ];
    d.cornerTrims = [{ id: 'far', levelId: 'L1', kind: 'board', at: P(243, -3), exterior: true, wallId: 'w1', end: 'a', side: 'left' }] as CornerTrim[];
    d.materials = { 'w2:right': 'brick', 'w1:left': 'brick', 'w1:right@r1': 'paint-blue', 'unit:c0:glass': 'tint' };
    const t = await editor('select', d);
    const s = t.app.store;
    const points = dimPoints(s.data.dimensions![0]);
    // On the outside face (-y): at x = 180, the corner past x = 240, and the door's edge at x = 228.
    expect(points.map((p) => [Math.round(p.x), Math.sign(p.y)])).toEqual([
      [180, -1],
      [244, -1],
      [228, -1],
    ]);
    s.commit((x) => requestWallMerge(x, 'L1', P(120, 0)));
    expect(s.wall('w1')).toBeUndefined();
    expect(s.wall('w2')).toMatchObject({ a: P(0, 0), b: P(240, 0) });
    expect(s.data.wallRegions!.find((r) => r.id === 'm1')).toMatchObject({ wallId: 'w2', side: 'left', s0: 180, s1: 210 });
    expect(s.data.wallRegions!.find((r) => r.id === 'm2')).toMatchObject({ wallId: 'w2', side: 'left', s0: 120, s1: 240, from: { stem: 'w6', end: 'a' } });
    // The door stays at x = 210, hinged toward 240 and swinging outside (-y): the merged wall's right.
    expect(s.opening('door')).toMatchObject({ wallId: 'w2', offset: 210, hingeAtB: true, swingRight: true });
    // The unit stays centred at x = 160, its components each where they were (the 36" one now first from end a).
    const unit = s.opening('unit')!;
    expect([unit.wallId, unit.offset]).toEqual(['w2', 160]);
    expect(unit.mulled!.components.map((c) => [c.width, c.x, !!c.hingeAtB])).toEqual([
      [36, 0, false],
      [24, 38, true],
    ]);
    expect(s.data.dimensions![0].anchors).toEqual([
      { k: 'wpt', w: 'w2', s: 180, side: -1 },
      { k: 'wend', w: 'w2', end: 'b', side: -1 },
      { k: 'open', o: 'door', at: 's1', side: -1 },
    ]);
    expect(dimPoints(s.data.dimensions![0])).toEqual(points);
    expect(s.data.cornerTrims!.find((x) => x.id === 'far')).toMatchObject({ wallId: 'w2', end: 'b', side: 'right' });
    expect(s.data.materials).toMatchObject({ 'w2:right': 'brick', 'w2:left@r1': 'paint-blue', 'unit:c1:glass': 'tint' });
    expect(Object.keys(s.data.materials).filter((k) => k.startsWith('w1:') || k === 'unit:c0:glass')).toEqual([]);
  });

  it('puts a dimension point at the joint on the end of the wall teeing in there, so it follows that T', async () => {
    const d = plan();
    d.dimensions = [{ id: 'dim', levelId: 'L1', a: P(0, 0), b: P(120, 0), offset: -24, kind: 'aligned', anchors: [{ k: 'wend', w: 'w2', end: 'a', side: 0 }, { k: 'wend', w: 'w2', end: 'b', side: 0 }] }];
    const t = await editor('select', d);
    const s = t.app.store;
    const points = dimPoints(s.data.dimensions![0]);
    s.commit((x) => requestWallMerge(x, 'L1', P(120, 0)));
    const dim = s.data.dimensions![0];
    expect(dim.anchors![0]).toEqual({ k: 'wend', w: 'w2', end: 'a', side: 0 });
    expect(dim.anchors![1]).toMatchObject({ k: 'wend', w: 'w6', end: 'a' });
    expect(dimPoints(dim)).toEqual(points);
    // The T moves: the point goes with it.
    s.commit((x) => {
      const stem = x.walls.find((w) => w.id === 'w6')!;
      stem.a = P(100, 0);
      stem.b = P(100, 120);
    });
    expect(s.data.dimensions![0].b.x).toBeCloseTo(100, 6);
  });

  it('moves corner trims at the joint to the wall teeing in, and those at the dropped wall’s far end to the merged wall', () => {
    const d = plan();
    d.cornerTrims = [
      { id: 'far', levelId: 'L1', kind: 'board', at: P(243, -3), exterior: true, wallId: 'w1', end: 'b', side: 'right' },
      { id: 'tee', levelId: 'L1', kind: 'board', at: P(117.75, 3), exterior: false, wallId: 'w2', end: 'b', side: 'left' },
      { id: 'out', levelId: 'L1', kind: 'board', at: P(120, -3), exterior: true, wallId: 'w1', end: 'a', side: 'right' },
    ] as CornerTrim[];
    mergeCollinearWalls(d, { joint: (p) => p.x === 120 && p.y === 0 });
    const by = new Map(d.cornerTrims.map((x) => [x.id, x]));
    expect(by.get('far')).toMatchObject({ wallId: 'w2', end: 'b', side: 'right' });
    expect(by.get('tee')).toMatchObject({ wallId: 'w6', end: 'a', side: 'left' });
    // No wall tees in on the outside: no corner is left there.
    expect(by.get('out')).toMatchObject({ wallId: 'w2' });
    expect(by.get('out')!.end).toBeUndefined();
    // Divided again (Add Break), the trim at the far end goes with the last piece.
    const second = splitWall(d, d.walls.find((w) => w.id === 'w2')!, P(60, 0))!;
    expect(by.get('far')).toMatchObject({ wallId: second.id, end: 'b' });
    expect(by.get('tee')).toMatchObject({ wallId: 'w6' });
  });

  it('gives each piece of a divided wall its stored framing, dimension points and label', async () => {
    const d = plan();
    d.walls = d.walls.filter((w) => w.id !== 'w2' && w.id !== 'w1').concat(wall('w1', P(0, 0), P(240, 0), { retainFraming: true } as Partial<Wall>));
    d.wallRegions = [];
    d.materials = {};
    d.dimensions = [{ id: 'dim', levelId: 'L1', a: P(180, 0), b: P(240, 0), offset: -24, kind: 'aligned', anchors: [{ k: 'wpt', w: 'w1', s: 180, side: 0 }, { k: 'wend', w: 'w1', end: 'b', side: 0 }] }];
    const t = await editor('select', d);
    const s = t.app.store;
    t.app.select({ type: 'wall', id: 'w1' });
    runEditTool(t.app, editTools.get('edit.addBreak')!, t.app.selection);
    t.click(P(60, 0));
    const second = s.wallsOn('L1').find((w) => w.a.x === 60 && w.a.y === 0)!.id;
    expect(s.data.framingMembers!.find((m) => m.id === 'sm1')).toMatchObject({ owner: `wall:${second}` });
    expect(s.data.dimensions![0].anchors).toEqual([
      { k: 'wpt', w: second, s: 120, side: 0 },
      { k: 'wend', w: second, end: 'b', side: 0 },
    ]);
    expect(s.data.annotations!.find((a) => a.id === 'lab')).toMatchObject({ target: { type: 'wall', id: second } });
  });
});
