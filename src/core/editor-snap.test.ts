// The editor's snap engine against Chief Architect X18: Allowed Angles beat
// Object Snaps for walls (preferAngle), wall ends join within the wall
// thickness even with Object Snaps off (joinDistance), Ctrl turns every snap
// off, and holding S suspends Object Snaps.

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from './editor-test-env';
import { addWall } from './model';
import { registerTool, type SnapOptions, type SnapResult } from './registry';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

function wall(t: TestEditor, a: { x: number; y: number }, b: { x: number; y: number }, thickness = 6): string {
  let id = '';
  t.app.store.commit((d) => {
    id = addWall(d, t.app.levelId, a, b, thickness, 96).id;
  });
  return id;
}

// A tool that snaps the pointer like a drawing tool does, with the options a test sets.
let snapOpts: SnapOptions = {};
let lastSnap: SnapResult | null = null;
registerTool({
  id: 'test-snap',
  label: 'Snap probe',
  pointerDown: (_app, e) => void (lastSnap = e.snap(snapOpts)),
  pointerMove: (_app, e) => void (lastSnap = e.snap(snapOpts)),
});

/** Snap p as a plain pointer (no modifier keys held). */
const snapAt = (t: TestEditor, p: { x: number; y: number }, opts: SnapOptions): SnapResult => {
  t.move(p);
  return t.editor.snap(p, opts);
};

describe('walls: Allowed Angles before Object Snaps (preferAngle)', () => {
  it('does not bend a wall onto a wall end that is off the angle ray', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(240, 10), P(240, 200));
    const opts: SnapOptions = { from: P(0, 0), preferAngle: true, joinDistance: 6 };
    const s = snapAt(t, P(236, 0), opts);
    expect(s.kind).toBe('angle');
    expect(s.point).toEqual({ x: 236, y: 0 });
    // Without preferAngle (CAD and other tools) the end point still wins.
    expect(snapAt(t, P(236, 0), { from: P(0, 0) })).toMatchObject({ kind: 'joint', point: { x: 240, y: 10 } });
  });

  it('accepts a wall end that lies on the angle ray', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(240, 0), P(240, 200));
    const s = snapAt(t, P(232, 4), { from: P(0, 0), preferAngle: true, joinDistance: 6 });
    expect(s).toMatchObject({ kind: 'joint', point: { x: 240, y: 0 } });
  });

  it('meets a wall where the angle ray crosses its centreline, keeping the angle', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(0, 0), P(240, 0));
    const s = snapAt(t, P(95, 5), { from: P(0, 100), preferAngle: true, joinDistance: 6 });
    expect(s.kind).toBe('wall');
    expect(s.point.x).toBeCloseTo(100, 6);
    expect(s.point.y).toBeCloseTo(0, 6);
  });
});

describe('walls join within the wall thickness (joinDistance)', () => {
  const off: SnapOptions = { joints: false, walls: false, points: false };

  it('joins another wall end even with Object Snaps off', async () => {
    const t = await createTestEditor({ zoom: 5 });
    wall(t, P(0, 0), P(80, 0), 7);
    expect(snapAt(t, P(0, 4), { from: P(0, 80), ...off })).toMatchObject({ kind: 'angle', point: { x: 0, y: 4 } });
    expect(snapAt(t, P(0, 4), { from: P(0, 80), preferAngle: true, joinDistance: 6, ...off })).toMatchObject({ kind: 'joint', point: { x: 0, y: 0 } });
  });

  it('meets another wall centreline along its own line', async () => {
    const t = await createTestEditor({ zoom: 5 });
    wall(t, P(0, 0), P(80, 0), 7);
    const s = snapAt(t, P(40, 4), { from: P(40, 80), preferAngle: true, joinDistance: 6, ...off });
    expect(s.kind).toBe('wall');
    expect(s.point.x).toBeCloseTo(40, 6);
    expect(s.point.y).toBeCloseTo(0, 6);
  });

  it('uses the larger of the two thicknesses', async () => {
    const t = await createTestEditor({ zoom: 5 });
    wall(t, P(0, 0), P(80, 0), 10);
    expect(snapAt(t, P(0, 8), { from: P(0, 80), preferAngle: true, joinDistance: 4, ...off })).toMatchObject({ kind: 'joint', point: { x: 0, y: 0 } });
  });

  it('never joins a wall end to the corner it starts from: a short wall from a corner can be drawn', async () => {
    const t = await createTestEditor({ zoom: 4 });
    wall(t, P(0, 0), P(240, 0), 7.1875);
    const opts: SnapOptions = { from: P(240, 0), preferAngle: true, joinDistance: 7.1875 };
    expect(snapAt(t, P(240, 6), opts)).toMatchObject({ kind: 'angle', point: { x: 240, y: 6 } });
    // Ctrl (unrestricted) still joins other walls, never the start corner.
    t.move(P(240, 6), { ctrl: true });
    expect(t.editor.snap(P(240, 6), opts)).toMatchObject({ kind: 'none', point: { x: 240, y: 6 } });
    t.move(P(240, 6));
    // The Straight Exterior Wall tool draws the 6" wall from the corner.
    t.setTool('wall');
    t.drag(P(240, 0), P(240, 6));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,6)']);
    // Drawing continuously, a click 6" from the last corner adds a jog instead of ending the drawing there.
    t.click(P(0, 200), { alt: true });
    t.click(P(120, 200));
    t.click(P(120, 206));
    t.key('Escape');
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,6)', '(0,200)-(120,200)', '(120,200)-(120,206)']);
  });

  it('joins a start point (no `from`) too', async () => {
    const t = await createTestEditor({ zoom: 5 });
    wall(t, P(0, 0), P(80, 0), 7);
    expect(snapAt(t, P(3, 3), { preferAngle: true, joinDistance: 6, ...off })).toMatchObject({ kind: 'joint', point: { x: 0, y: 0 } });
  });
});

describe('hold keys', () => {
  it('Ctrl turns every snap off: no joint, on-wall, angle or grid snap', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(0, 0), P(240, 0));
    snapOpts = { from: P(0, 100) };
    t.setTool('test-snap');
    t.move(P(237.3, 2.6), { ctrl: true });
    expect(lastSnap!.kind).toBe('none');
    expect(lastSnap!.point.x).toBeCloseTo(237.3, 6);
    expect(lastSnap!.point.y).toBeCloseTo(2.6, 6);
    t.move(P(237.3, 2.6));
    expect(lastSnap!.kind).toBe('joint');
  });

  it('holding S during a drag suspends Object Snaps but keeps the grid', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(0, 0), P(240, 0));
    snapOpts = {};
    t.setTool('test-snap');
    t.down(P(100, 100));
    t.move(P(237.3, 2.6));
    expect(lastSnap!.kind).toBe('joint');
    expect(t.key('s')).toBe(true);
    expect(lastSnap).toMatchObject({ kind: 'grid', point: { x: 237, y: 3 } });
    t.keyUp('s');
    expect(lastSnap!.kind).toBe('joint');
    t.up(P(237.3, 2.6));
  });

  it('holding S while a drawing tool hovers suspends Object Snaps too (before the click, between clicks)', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(0, 0), P(240, 0));
    snapOpts = {};
    t.setTool('test-snap');
    t.move(P(237.3, 2.6));
    expect(lastSnap!.kind).toBe('joint');
    expect(t.key('s')).toBe(true);
    expect(lastSnap).toMatchObject({ kind: 'grid', point: { x: 237, y: 3 } });
    t.move(P(237.4, 2.5));
    expect(lastSnap!.kind).toBe('grid');
    t.keyUp('s');
    expect(lastSnap!.kind).toBe('joint');
  });

  it('S pressed in Select Objects before a drag is held for that drag', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(0, 0), P(100, 0));
    wall(t, P(240, 0), P(240, 200));
    t.setTool('select');
    t.click(P(50, 0));
    // Nothing is in progress: S is not taken (it binds nothing), but it is held.
    expect(t.key('s')).toBe(false);
    // Dragging the corner handle near the other wall's end does not snap onto it.
    t.drag(P(100, 0), P(229, 3));
    t.keyUp('s');
    expect(t.walls()).toContain('(0,0)-(229,0)');
  });

  it('S held past the mouse release stays a hold key: its autorepeat never reaches the router', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('select');
    const s = { key: 's', code: 'KeyS', shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, preventDefault() {}, stopPropagation() {} };
    t.down(P(300, 300));
    t.move(P(340, 340));
    expect(t.key('s')).toBe(true);
    t.up(P(340, 340));
    expect(t.editor.gestureActive).toBe(false);
    expect(t.editor.handleKey({ ...s, repeat: true } as unknown as KeyboardEvent)).toBe(true);
    t.keyUp('s');
    // Released, a plain S in Select Objects with nothing in progress is an ordinary key again.
    expect(t.editor.handleKey({ ...s, repeat: false } as unknown as KeyboardEvent)).toBe(false);
    t.keyUp('s');
  });
});
