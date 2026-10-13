// Select Objects parity with Chief Architect X18: click tolerance (the Snap
// Distance), nearest-object picking, Shift/Ctrl marquees started on an
// object, nudging, the group rotate handle, Select Next Object (Tab) and
// pickAt for other tools.

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from './editor-test-env';
import { addWall } from './model';
import { editTools, runEditTool } from './edit-tools';
import { installEditTools, selectNext } from './edit-tools-builtin';
import { layers } from './registry';
import { EDIT_PREFS_KEY } from './view-colors';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

/** A test editor (1 px per inch) showing the layers a new plan shows: the harness shows every layer, framing included. */
async function editor(): Promise<TestEditor> {
  const t = await createTestEditor({ zoom: 1 });
  t.app.isLayerVisible = (id: string): boolean => layers.get(id)?.visible ?? true;
  t.editor.invalidate();
  return t;
}

/** Add a 6" wall from a to b on the current level; returns its id. */
function wall(t: TestEditor, a: { x: number; y: number }, b: { x: number; y: number }): string {
  let id = '';
  t.app.store.commit((d) => {
    id = addWall(d, t.app.levelId, a, b, 6, 96).id;
  });
  return id;
}

const wallAt = (t: TestEditor, id: string): string => {
  const w = t.app.store.wall(id)!;
  return `(${Math.round(w.a.x)},${Math.round(w.a.y)})-(${Math.round(w.b.x)},${Math.round(w.b.y)})`;
};

describe('click tolerance and picking', () => {
  it('selects a wall clicked within 12 screen px (Chief Snap Distance), not only within 4', async () => {
    const t = await editor();
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    // The wall face is at y = 3: 8 px beside it.
    t.click(P(120, 11));
    expect(t.sel()).toEqual([`wall:${id}`]);
    // 14 px away is outside the Snap Distance.
    t.click(P(120, 17 + 20));
    expect(t.sel()).toEqual([]);
  });

  it('prefers the nearest of two walls within the Snap Distance, not the one drawn last', async () => {
    const t = await editor();
    const a = wall(t, P(0, 0), P(240, 0));
    wall(t, P(0, 30), P(240, 30));
    t.setTool('select');
    // Faces at y = 3 and y = 27: 10 px from the first, 11 px from the second.
    t.click(P(120, 13));
    expect(t.sel()).toEqual([`wall:${a}`]);
  });

  it('keeps rooms as background: a click inside a room near a wall selects the wall, in the middle the room', async () => {
    const t = await editor();
    const top = wall(t, P(0, 0), P(240, 0));
    wall(t, P(240, 0), P(240, 240));
    wall(t, P(240, 240), P(0, 240));
    wall(t, P(0, 240), P(0, 0));
    t.setTool('select');
    t.click(P(120, 11));
    expect(t.sel()).toEqual([`wall:${top}`]);
    t.click(P(80, 50));
    expect(t.sel()).toHaveLength(1);
    expect(t.sel()[0]).toMatch(/^room:/);
  });

  it('follows the Snap Distance preference', async () => {
    const t = await editor();
    wall(t, P(0, 0), P(240, 0));
    t.app.prefs.set(EDIT_PREFS_KEY, { snapDistance: 4 });
    t.setTool('select');
    t.click(P(120, 11));
    expect(t.sel()).toEqual([]);
    t.app.prefs.set(EDIT_PREFS_KEY, {});
  });

  it('a Snap Distance below 4 px narrows the click too (Chief: a lower value helps with small objects)', async () => {
    const t = await editor();
    const id = wall(t, P(0, 0), P(240, 0));
    t.app.prefs.set(EDIT_PREFS_KEY, { snapDistance: 2 });
    t.setTool('select');
    // The wall face is at y = 3: 5 px beside it is beyond 2 px (and its outline).
    t.click(P(120, 8));
    expect(t.sel()).toEqual([]);
    expect(t.editor.pickAt(P(120, 8))).toBeNull();
    t.click(P(120, 4));
    expect(t.sel()).toEqual([`wall:${id}`]);
  });

  it('pickAt returns what a click selects, optionally filtered by type', async () => {
    const t = await editor();
    const top = wall(t, P(0, 0), P(240, 0));
    wall(t, P(240, 0), P(240, 240));
    wall(t, P(240, 240), P(0, 240));
    wall(t, P(0, 240), P(0, 0));
    const isWall = (r: { type: string }): boolean => r.type === 'wall';
    expect(t.editor.pickAt(P(120, 11), isWall)).toEqual({ type: 'wall', id: top });
    expect(t.editor.pickAt(P(80, 50), isWall)).toBeNull();
    expect(t.editor.pickAt(P(80, 50))?.type).toBe('room');
  });
});

describe('Shift / Ctrl marquees', () => {
  const setup = async (): Promise<{ t: TestEditor; a: string; b: string; c: string }> => {
    const t = await editor();
    const a = wall(t, P(0, 0), P(240, 0));
    const b = wall(t, P(0, 100), P(240, 100));
    const c = wall(t, P(0, 200), P(240, 200));
    t.app.prefs.set(EDIT_PREFS_KEY, { marquee: 'intersected' });
    t.setTool('select');
    t.click(P(120, 0));
    return { t, a, b, c };
  };

  it('a Shift press on an object followed by a drag is a marquee that adds', async () => {
    const { t, a, b, c } = await setup();
    t.drag(P(120, 100), P(130, 210), { shift: true });
    expect(t.sel().sort()).toEqual([`wall:${a}`, `wall:${b}`, `wall:${c}`].sort());
  });

  it('a Ctrl press on an object followed by a drag is a marquee that toggles', async () => {
    const { t, a, b } = await setup();
    t.drag(P(60, 0), P(70, 110), { ctrl: true });
    expect(t.sel()).toEqual([`wall:${b}`]);
    expect(a).toBeTruthy();
  });

  it('Shift and Ctrl clicks without a drag still add and toggle the object', async () => {
    const { t, a, b } = await setup();
    t.click(P(120, 100), { shift: true });
    expect(t.sel()).toEqual([`wall:${a}`, `wall:${b}`]);
    t.click(P(120, 0), { ctrl: true });
    expect(t.sel()).toEqual([`wall:${b}`]);
  });
});

describe('nudging with the arrow keys', () => {
  it('moves the selection by the Snap Grid Unit, Shift by the Reference Grid', async () => {
    const t = await editor();
    const id = wall(t, P(0, 0), P(240, 0));
    t.app.prefs.set('grid', 6);
    t.setTool('select');
    t.click(P(120, 0));
    t.key('ArrowDown');
    expect(wallAt(t, id)).toBe('(0,6)-(240,6)');
    t.key('ArrowDown', { shift: true });
    expect(wallAt(t, id)).toBe('(0,54)-(240,54)');
    t.app.prefs.set('grid', 1);
  });

  it('uses the metric Reference Grid (1 m) in a metric plan', async () => {
    const t = await editor();
    const id = wall(t, P(0, 0), P(240, 0));
    t.app.prefs.set('units', 'mm');
    try {
      t.setTool('select');
      t.click(P(120, 0));
      t.key('ArrowRight', { shift: true });
      expect(t.app.store.wall(id)!.a.x).toBeCloseTo(1000 / 25.4, 2);
    } finally {
      t.app.prefs.set('units', 'ft-in');
    }
  });

  it('with nothing selected pans by the Arrow Key Scroll Distance (12")', async () => {
    const t = await editor();
    t.setTool('select');
    const x0 = t.editor.origin.x;
    t.key('ArrowRight');
    expect(t.editor.origin.x - x0).toBeCloseTo(12, 6);
  });
});

describe('moving a group', () => {
  /** A 360" x 240" box with a partition across it at y = 120 (5 walls: the sides stay whole at its T's); top and bottom selected. */
  async function box(): Promise<{ t: TestEditor; before: string[]; undo: number }> {
    const t = await editor();
    wall(t, P(0, 0), P(360, 0));
    wall(t, P(360, 0), P(360, 240));
    wall(t, P(360, 240), P(0, 240));
    wall(t, P(0, 240), P(0, 0));
    wall(t, P(0, 120), P(360, 120));
    const before = t.walls();
    expect(before).toHaveLength(5);
    t.setTool('select');
    t.click(P(180, 0));
    t.click(P(180, 240), { shift: true });
    expect(t.sel()).toHaveLength(2);
    return { t, before, undo: t.app.store.history().undo.length };
  }

  /** Press at a, go down by 10" steps to `depth` below it and back up to a, then release. */
  function downAndBack(t: TestEditor, a: { x: number; y: number }, depth: number): void {
    t.move(a, { buttons: 0 });
    t.down(a);
    for (let y = 10; y <= depth; y += 10) t.move(P(a.x, a.y + y));
    for (let y = depth - 10; y >= 0; y -= 10) t.move(P(a.x, a.y + y));
    t.up(a);
  }

  it('lands where the pointer is, whatever the way: over the partition and back changes nothing', async () => {
    const { t, before, undo } = await box();
    // The group's Move handle, at the centre of the two walls.
    downAndBack(t, P(180, 120), 150);
    expect(t.walls()).toEqual(before);
    expect(t.app.store.history().undo.length).toBe(undo);
  });

  it('a Copy/Paste drag over the partition and back leaves the walls and no copies', async () => {
    const { t, before, undo } = await box();
    installEditTools(t.app);
    runEditTool(t.app, editTools.get('edit.copyPaste')!, t.app.selection);
    // A drag on the top wall itself, which is selected.
    downAndBack(t, P(100, 0), 150);
    expect(t.walls()).toEqual(before);
    expect(t.app.store.history().undo.length).toBe(undo);
  });
});

describe('group rotate handle', () => {
  /** Two walls selected; drag the group rotate handle by `deg` degrees about the group centre. */
  const rotate = async (deg: number, mods: { shift?: boolean; ctrl?: boolean }): Promise<number> => {
    const t = await editor();
    const a = wall(t, P(0, 0), P(240, 0));
    wall(t, P(0, 100), P(240, 100));
    t.setTool('select');
    t.click(P(120, 0));
    t.click(P(120, 100), { shift: true });
    expect(t.sel()).toHaveLength(2);
    // Bounds y -3..103: centre (120, 50); the rotate handle sits 18 px above the top.
    const c = P(120, 50);
    const h = P(120, -3 - 18);
    const r = 71;
    const ang = -Math.PI / 2 + (deg * Math.PI) / 180;
    t.drag(h, P(c.x + r * Math.cos(ang), c.y + r * Math.sin(ang)), mods);
    const w = t.app.store.wall(a)!;
    return (Math.atan2(w.b.y - w.a.y, w.b.x - w.a.x) * 180) / Math.PI;
  };

  it('snaps to the Allowed Angles (15°) by default', async () => {
    expect(await rotate(32, {})).toBeCloseTo(30, 3);
  });
  it('Shift restricts to 45°/90°', async () => {
    expect(await rotate(32, { shift: true })).toBeCloseTo(45, 3);
  });
  it('Ctrl is unrestricted', async () => {
    expect(await rotate(32, { ctrl: true })).toBeCloseTo(32, 0);
  });
});

describe('Select Next Object (Tab)', () => {
  it('does nothing for a group selection', async () => {
    const t = await editor();
    wall(t, P(0, 0), P(240, 0));
    wall(t, P(0, 100), P(240, 100));
    installEditTools(t.app);
    t.setTool('select');
    t.click(P(120, 0));
    t.click(P(120, 100), { shift: true });
    const before = t.sel();
    expect(selectNext(t.app)).toBe(false);
    expect(t.sel()).toEqual(before);
  });

  it('cycles at the last left click, not at a middle-button (pan) press', async () => {
    const t = await editor();
    const top = wall(t, P(0, 0), P(240, 0));
    wall(t, P(240, 0), P(240, 240));
    wall(t, P(240, 240), P(0, 240));
    wall(t, P(0, 240), P(0, 0));
    installEditTools(t.app);
    t.setTool('select');
    t.click(P(120, 0));
    expect(t.sel()).toEqual([`wall:${top}`]);
    // A middle-button pan that starts over the room (away from the roof planes drawn over it).
    t.down(P(80, 50), { button: 1 });
    t.up(P(80, 50), { button: 1 });
    // Tab: the objects at the wall click are the wall and the room next to it.
    selectNext(t.app);
    expect(t.sel()[0]).toMatch(/^room:/);
    selectNext(t.app);
    expect(t.sel()).toEqual([`wall:${top}`]);
  });

  it('cycles at a right click that selected (Chief: a right-click selects whatever tool is active)', async () => {
    const t = await editor();
    const a = wall(t, P(0, 0), P(240, 0));
    const b = wall(t, P(400, 300), P(600, 300));
    const c = wall(t, P(600, 300), P(600, 500));
    installEditTools(t.app);
    // The contextual menu's right click selects what is under the pointer (core/ui/contextmenu.ts).
    t.editor.onContextClick = (_e, _client, hit) => {
      if (hit) t.app.select(hit);
    };
    t.setTool('select');
    t.click(P(120, 0));
    expect(t.sel()).toEqual([`wall:${a}`]);
    // A right click on the corner of walls B and C.
    t.click(P(600, 300), { button: 2 });
    const first = t.sel()[0];
    expect([`wall:${b}`, `wall:${c}`]).toContain(first);
    // Tab: the other wall at that corner, never wall A at the older left click.
    selectNext(t.app);
    expect(t.sel()).toHaveLength(1);
    expect([`wall:${b}`, `wall:${c}`].filter((r) => r !== first)).toEqual(t.sel());
  });
});
