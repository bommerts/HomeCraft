// Esc in the Edit Toolbar's sub-modes (Chief Architect X18): Esc returns to
// the selection's Main Edit Mode, a later Esc deselects, and the sub-mode is
// never reactivated as a "previous tool".

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from './editor-test-env';
import { addWall } from './model';
import { editTools, runEditTool } from './edit-tools';
import { getCopyMode, installEditTools } from './edit-tools-builtin';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

function wall(t: TestEditor, a: { x: number; y: number }, b: { x: number; y: number }): string {
  let id = '';
  t.app.store.commit((d) => {
    id = addWall(d, t.app.levelId, a, b, 6, 96).id;
  });
  return id;
}

const run = (t: TestEditor, id: string): void => runEditTool(t.app, editTools.get(id)!, t.app.selection);

describe('edit sub-modes and Esc', () => {
  for (const [tool, mode] of [
    ['edit.addBreak', 'edit-break'],
    ['edit.p2pMove', 'edit-p2p-move'],
    ['edit.center', 'edit-center'],
    ['edit.parallel', 'edit-parallel'],
  ] as const) {
    it(`Esc, Esc, Esc after ${mode} goes back to the tool before it, not to the stale mode`, async () => {
      const t = await createTestEditor({ zoom: 1 });
      const id = wall(t, P(0, 0), P(240, 0));
      t.setTool('wall');
      t.setTool('select');
      t.click(P(120, 0));
      run(t, tool);
      expect(t.app.tool).toBe(mode);
      // Esc: back to Main Edit Mode with the wall still selected.
      t.key('Escape');
      expect(t.app.tool).toBe('select');
      expect(t.sel()).toEqual([`wall:${id}`]);
      // Esc: deselect.
      t.key('Escape');
      expect(t.sel()).toEqual([]);
      // Esc: the previous tool (the wall tool), never the sub-mode.
      t.key('Escape');
      expect(t.app.tool).toBe('wall');
      // Shift+Esc (forward) returns to Select Objects, not to the sub-mode either.
      t.key('Escape', { shift: true });
      expect(t.app.tool).toBe('select');
    });
  }

  it('Esc, Esc, Esc after a CAD edit click mode (Add Break) goes back to the CAD tool, not to the stale mode', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.app.store.commit((d) => {
      (d as unknown as { cadShapes: unknown[] }).cadShapes = [{ id: 'cl1', levelId: t.app.levelId, kind: 'line', pts: [P(0, 300), P(240, 300)] }];
    });
    t.setTool('cad-line');
    t.setTool('select');
    t.app.select({ type: 'cad', id: 'cl1' });
    run(t, 'cad.addBreak');
    expect(t.app.tool).toBe('edit-cad-pick');
    t.key('Escape');
    expect(t.app.tool).toBe('select');
    expect(t.sel()).toEqual(['cad:cl1']);
    t.key('Escape');
    expect(t.sel()).toEqual([]);
    t.key('Escape');
    expect(t.app.tool).toBe('cad-line');
    t.key('Escape', { shift: true });
    expect(t.app.tool).toBe('select');
  });

  it('Esc, Esc after Join Roof Planes goes back to the tool before it, not to the stale mode', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.app.store.commit((d) => {
      (d as unknown as { roofPlanes: unknown[] }).roofPlanes = [
        { id: 'rp1', levelId: t.app.levelId, outline: [P(0, 0), P(240, 0), P(240, 120), P(0, 120)], baseHeight: 96, pitch: 6 },
      ];
    });
    t.setTool('wall');
    t.setTool('select');
    t.app.select({ type: 'roofPlane', id: 'rp1' });
    run(t, 'roofs.join');
    expect(t.app.tool).toBe('edit-roof-join');
    t.key('Escape');
    expect(t.app.tool).toBe('select');
    t.key('Escape');
    expect(t.app.tool).toBe('wall');
  });

  it('a tool chosen from a click mode goes back to Select Objects on Esc (the mode belongs to the selection)', async () => {
    const t = await createTestEditor({ zoom: 1 });
    wall(t, P(0, 0), P(240, 0));
    t.setTool('wall');
    t.setTool('select');
    t.click(P(120, 0));
    run(t, 'edit.p2pMove');
    expect(t.app.tool).toBe('edit-p2p-move');
    t.setTool('door');
    // Esc: the previously used tool was Select Objects, not the wall tool before it.
    t.key('Escape');
    expect(t.app.tool).toBe('select');
    // Shift+Esc goes forward to the door tool again; Esc, Esc back through Select to the wall tool.
    t.key('Escape', { shift: true });
    expect(t.app.tool).toBe('door');
    t.key('Escape');
    expect(t.app.tool).toBe('select');
    t.key('Escape');
    expect(t.app.tool).toBe('wall');
  });

  it('two mouse buttons in a click mode return to Main Edit Mode with the selection kept, as Esc does', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    wall(t, P(0, 100), P(240, 100));
    t.setTool('select');
    t.click(P(120, 0));
    run(t, 'edit.parallel');
    expect(t.app.tool).toBe('edit-parallel');
    // The right button goes down, then the left joins it (a move holding both).
    t.down(P(300, 300), { button: 2 });
    t.move(P(300, 300), { buttons: 3 });
    t.move(P(300, 300), { buttons: 0 });
    expect(t.app.tool).toBe('select');
    expect(t.sel()).toEqual([`wall:${id}`]);
  });

  it('Esc in Copy/Paste mode returns to Main Edit Mode first; a second Esc deselects', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    installEditTools(t.app);
    t.setTool('select');
    t.click(P(120, 0));
    run(t, 'edit.copyPaste');
    expect(getCopyMode()).toBe('once');
    t.key('Escape');
    expect(getCopyMode()).toBe('off');
    expect(t.sel()).toEqual([`wall:${id}`]);
    t.key('Escape');
    expect(t.sel()).toEqual([]);
  });

  it('Esc in Multiple Copy mode returns to Main Edit Mode first', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    installEditTools(t.app);
    t.setTool('select');
    t.click(P(120, 0));
    run(t, 'edit.multipleCopy');
    expect(getCopyMode()).toBe('multi');
    t.key('Escape');
    expect(getCopyMode()).toBe('off');
    expect(t.sel()).toEqual([`wall:${id}`]);
  });
});
