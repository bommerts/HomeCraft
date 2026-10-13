// Plan mouse and keyboard input against Chief Architect X18: right-button
// drags for drawing tools, two mouse buttons cancel like Esc, Shift / Ctrl
// apply at once mid-drag, Space goes to the tool before Select Objects (and
// no longer pans), and keys that would edit the selection wait for the drag.

import { describe, expect, it } from 'vitest';
import { createTestEditor, type TestEditor } from './editor-test-env';
import { addWall } from './model';
import { registerTool } from './registry';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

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

/** A key event like the shell hands to PlanEditor.handleKey. */
const keyEvent = (key: string, mods: { shift?: boolean; ctrl?: boolean } = {}): KeyboardEvent =>
  ({ key, code: key, shiftKey: !!mods.shift, ctrlKey: !!mods.ctrl, altKey: false, metaKey: false, repeat: false, preventDefault() {}, stopPropagation() {} }) as unknown as KeyboardEvent;

// A drawing tool that logs what it is sent.
const log: string[] = [];
const fmt = (p: { x: number; y: number }): string => `${Math.round(p.x)},${Math.round(p.y)}`;
registerTool({
  id: 'test-draw',
  label: 'Draw probe',
  rightDrag: true,
  pointerDown: (_app, e) => void log.push(`down ${e.button} ${fmt(e.p)}`),
  pointerMove: (_app, e) => void log.push(`move ${fmt(e.p)}${e.shift ? ' shift' : ''}${e.ctrl ? ' ctrl' : ''}`),
  pointerUp: (_app, e) => void log.push(`up ${e.button} ${fmt(e.p)}`),
  cancel: () => void log.push('cancel'),
});
registerTool({
  id: 'test-click',
  label: 'Click probe',
  pointerDown: (_app, e) => void log.push(`down ${e.button}`),
  pointerUp: (_app, e) => void log.push(`up ${e.button}`),
});

describe('right-button drags', () => {
  it('a tool with rightDrag gets the right drag as a drawing gesture from the press point', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    log.length = 0;
    t.down(P(0, 0), { button: 2 });
    t.move(P(20, 0));
    t.move(P(40, 0));
    t.up(P(40, 0), { button: 2 });
    expect(log).toEqual(['down 2 0,0', 'move 20,0', 'move 40,0', 'up 2 40,0']);
  });

  it('a right click without moving keeps the right-click path', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    log.length = 0;
    t.down(P(10, 10), { button: 2 });
    t.up(P(10, 10), { button: 2 });
    expect(log).toEqual(['down 2 10,10', 'up 2 10,10']);
  });

  it('a right press that moves less than a drawing drag (6 px) is still a right click: the contextual menu opens', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    const hits: string[] = [];
    t.editor.onContextClick = (_e, _c, hit) => void hits.push(hit ? `${hit.type}:${hit.id}` : 'none');
    t.setTool('test-draw');
    log.length = 0;
    t.down(P(0, 100), { button: 2 });
    t.move(P(5, 100));
    t.up(P(5, 100), { button: 2 });
    expect(log).toEqual(['move 5,100', 'down 2 5,100', 'up 2 5,100']);
    expect(hits).toEqual(['none']);
    // A wall tool: a right click on a wall with a little hand jitter selects it with the menu.
    t.setTool('wall');
    t.down(P(120, 0), { button: 2 });
    t.move(P(120, 4.5));
    t.up(P(120, 4.5), { button: 2 });
    expect(hits).toEqual(['none', `wall:${id}`]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    // Farther than that it is a drawing drag.
    t.down(P(0, 100), { button: 2 });
    t.move(P(0, 160));
    t.up(P(0, 160), { button: 2 });
    expect(hits).toHaveLength(2);
    expect(t.walls()).toContain('(0,100)-(0,160)');
  });

  it('a tool without rightDrag never sees a right drag as a press', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-click');
    log.length = 0;
    t.down(P(0, 0), { button: 2 });
    t.move(P(40, 0));
    t.up(P(40, 0), { button: 2 });
    expect(log).toEqual([]);
  });
});

describe('two mouse buttons at once cancel (Chief)', () => {
  it('cancels a Select Objects drag and never commits it, whichever button is released last', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    const undo = t.app.store.history().undo.length;
    t.down(P(120, 0));
    t.move(P(120, 20));
    t.move(P(120, 40));
    expect(t.editor.dragging).toBe(true);
    // The right button joins in: a chorded pointermove (buttons = 3).
    t.move(P(120, 40), { buttons: 3 });
    expect(t.editor.dragging).toBe(false);
    expect(wallAt(t, id)).toBe('(0,0)-(240,0)');
    // Left released first, then right.
    t.move(P(120, 50), { buttons: 2 });
    t.pointer('pointerup', P(120, 50), { button: 2, buttons: 0 });
    expect(t.app.store.previewing).toBe(false);
    expect(wallAt(t, id)).toBe('(0,0)-(240,0)');
    expect(t.app.store.history().undo.length).toBe(undo);
    // The selection stays (the drag was what got cancelled).
    expect(t.sel()).toEqual([`wall:${id}`]);
    expect(t.editor.gestureActive).toBe(false);
  });

  it('with nothing being dragged it clears the selection', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    expect(t.sel()).toEqual([`wall:${id}`]);
    t.down(P(120, 0));
    t.down(P(120, 0), { button: 2 });
    t.up(P(120, 0));
    t.up(P(120, 0), { button: 2 });
    expect(t.sel()).toEqual([]);
  });

  it('cancels a drawing tool: cancel() instead of pointerUp, no context menu', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    let menus = 0;
    t.editor.onContextClick = () => void (menus += 1);
    log.length = 0;
    t.down(P(0, 0));
    t.move(P(30, 0));
    t.move(P(40, 0), { buttons: 3 });
    t.move(P(50, 0), { buttons: 1 });
    t.up(P(50, 0), { buttons: 0 });
    expect(log).toEqual(['down 0 0,0', 'move 30,0', 'cancel']);
    expect(menus).toBe(0);
  });

  it('a wall drag cancelled with both buttons draws no wall', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('wall');
    t.down(P(0, 0));
    t.move(P(60, 0));
    t.move(P(120, 0));
    t.move(P(120, 0), { buttons: 3 });
    // Right released first, then left.
    t.move(P(130, 0), { buttons: 1 });
    t.up(P(130, 0), { buttons: 0 });
    expect(t.walls()).toEqual([]);
    // The next drag draws normally.
    t.drag(P(0, 100), P(120, 100));
    expect(t.walls()).toEqual(['(0,100)-(120,100)']);
  });
});

describe('gestures', () => {
  it('gestureActive is true while a button is down', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    expect(t.editor.gestureActive).toBe(false);
    t.down(P(0, 0));
    expect(t.editor.gestureActive).toBe(true);
    t.up(P(0, 0));
    expect(t.editor.gestureActive).toBe(false);
  });

  it('Shift and Ctrl pressed or released mid-drag apply at once', async () => {
    const t = await createTestEditor({ zoom: 1 });
    // Its own tool: the harness keeps earlier editors' key listeners, whose tools repeat their moves too.
    const live: string[] = [];
    registerTool({
      id: 'test-live',
      label: 'Live probe',
      pointerDown: (_app, e) => void live.push(`down ${e.button} ${fmt(e.p)}`),
      pointerMove: (_app, e) => void live.push(`move ${fmt(e.p)}${e.shift ? ' shift' : ''}${e.ctrl ? ' ctrl' : ''}`),
      pointerUp: (_app, e) => void live.push(`up ${e.button} ${fmt(e.p)}`),
    });
    t.setTool('test-live');
    t.down(P(0, 0));
    t.move(P(30, 10));
    expect(t.key('Shift', { shift: true })).toBe(true);
    t.keyUp('Shift');
    expect(t.key('Control', { ctrl: true })).toBe(true);
    t.keyUp('Control');
    t.up(P(30, 10));
    expect(live).toEqual(['down 0 0,0', 'move 30,10', 'move 30,10 shift', 'move 30,10', 'move 30,10 ctrl', 'move 30,10', 'up 0 30,10']);
  });

  it('a new press after a lost release cancels the stale Select drag first', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    t.down(P(120, 0));
    t.move(P(120, 30));
    expect(t.app.store.previewing).toBe(true);
    // The release never arrived; the next press starts over.
    t.click(P(500, 500));
    expect(t.app.store.previewing).toBe(false);
    expect(wallAt(t, id)).toBe('(0,0)-(240,0)');
  });
});

describe('lost and cancelled presses', () => {
  /** A pointercancel (the system took the pointer): no button is reported, and no pointerup follows. */
  const cancel = (t: TestEditor, p: { x: number; y: number }): void => t.pointer('pointercancel' as never, p, { button: -1, buttons: 0 });

  it('a pointercancel during a right press ends it: keys are not held back and the next click is an ordinary click', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-click');
    let menus = 0;
    t.editor.onContextClick = () => void (menus += 1);
    log.length = 0;
    t.down(P(0, 0), { button: 2 });
    expect(t.editor.gestureActive).toBe(true);
    cancel(t, P(0, 0));
    expect(t.editor.gestureActive).toBe(false);
    expect(t.editor.handleKey(keyEvent('Delete'))).toBe(false);
    expect(t.editor.handleKey(keyEvent('z', { ctrl: true }))).toBe(false);
    // The harness still counts the right button as held: give the real buttons.
    t.pointer('pointerdown', P(10, 0), { button: 0, buttons: 1 });
    t.pointer('pointerup', P(10, 0), { button: 0, buttons: 0 });
    expect(log).toEqual(['down 0', 'up 0']);
    expect(menus).toBe(0);
  });

  it('a pointercancel never ends the selection; it cancels the tool gesture without a pointerUp', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    // A press on empty space (a marquee waiting for a drag) cancelled by the system.
    t.down(P(300, 300));
    cancel(t, P(300, 300));
    expect(t.sel()).toEqual([`wall:${id}`]);
    expect(t.editor.gestureActive).toBe(false);
    // A drawing tool's drag: cancel(), never pointerUp.
    t.setTool('test-draw');
    log.length = 0;
    t.pointer('pointerdown', P(0, 0), { button: 0, buttons: 1 });
    t.pointer('pointermove', P(30, 0), { buttons: 1 });
    cancel(t, P(30, 0));
    expect(log).toEqual(['down 0 0,0', 'move 30,0', 'cancel']);
    expect(t.editor.gestureActive).toBe(false);
  });

  it('a press carrying one button after a lost release starts a new gesture, not a two-button cancel', async () => {
    const t = await createTestEditor({ zoom: 1 });
    // A tool without rightDrag (as the camera tools, whose right drags rendering/alternate.ts relays as left drags).
    const relay: string[] = [];
    registerTool({
      id: 'test-relay',
      label: 'Relay probe',
      pointerDown: (_app, e) => void relay.push(`down ${e.button} ${fmt(e.p)}`),
      pointerMove: (_app, e) => void relay.push(`move ${fmt(e.p)}`),
      pointerUp: (_app, e) => void relay.push(`up ${e.button} ${fmt(e.p)}`),
      cancel: () => void relay.push('cancel'),
    });
    t.setTool('test-relay');
    let menus = 0;
    t.editor.onContextClick = () => void (menus += 1);
    // The right button goes down; a left press (one button) arrives while the editor still has the right press.
    t.down(P(0, 0), { button: 2 });
    t.pointer('pointerdown', P(0, 0), { button: 0, buttons: 1 });
    t.move(P(10, 0), { buttons: 2 });
    t.move(P(20, 0), { buttons: 2 });
    t.pointer('pointerup', P(20, 0), { button: 0, buttons: 0 });
    t.pointer('pointerup', P(20, 0), { button: 2, buttons: 0 });
    expect(relay).toEqual(['down 0 0,0', 'move 10,0', 'move 20,0', 'up 0 20,0']);
    expect(menus).toBe(0);
    expect(t.editor.gestureActive).toBe(false);
  });

  it('a move with no button down ends a press whose release was lost: keys reach the selection again, which stays', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    // A marquee from empty space; the button is let go outside the window (Alt+Tab mid-drag).
    t.down(P(300, 300));
    t.move(P(310, 310));
    t.loseRelease();
    t.move(P(400, 400));
    t.move(P(500, 500));
    expect(t.editor.gestureActive).toBe(false);
    expect(t.sel()).toEqual([`wall:${id}`]);
    // Delete is no longer held back for a drag that is over.
    expect(t.key('Delete')).toBe(true);
    expect(t.walls()).toEqual([]);
  });

  it('a wall tool forgets a press whose release was lost: the next drag draws from its own press', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('wall');
    t.down(P(0, 0));
    t.move(P(60, 0));
    t.loseRelease();
    t.move(P(200, 100));
    expect(t.editor.gestureActive).toBe(false);
    t.drag(P(300, 300), P(300, 500));
    expect(t.walls()).toEqual(['(300,300)-(300,500)']);
  });

  it('a press while the tool still has an older press cancels the tool first', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('wall');
    t.down(P(0, 0));
    t.move(P(60, 0));
    t.loseRelease();
    // No move in between: the next press is the first the plan hears of it.
    t.down(P(300, 300));
    t.move(P(300, 400));
    t.move(P(300, 500));
    t.up(P(300, 500));
    expect(t.walls()).toEqual(['(300,300)-(300,500)']);
  });

  it('the window losing the focus or the canvas losing the capture mid-press cancels like a pointercancel', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    log.length = 0;
    t.down(P(0, 0));
    t.move(P(30, 0));
    t.blur();
    expect(t.editor.gestureActive).toBe(false);
    expect(log).toEqual(['down 0 0,0', 'move 30,0', 'cancel']);
    t.loseRelease();
    log.length = 0;
    // A right drag the tool draws with, its capture lost after a release outside the window.
    t.down(P(0, 0), { button: 2 });
    t.move(P(40, 0));
    t.loseRelease();
    t.lostCapture(P(40, 0));
    expect(t.editor.gestureActive).toBe(false);
    expect(log).toEqual(['down 2 0,0', 'move 40,0', 'cancel']);
    // An ordinary release after the capture went with it changes nothing.
    t.up(P(40, 0), { button: 2 });
    expect(log).toEqual(['down 2 0,0', 'move 40,0', 'cancel']);
  });

  it('a press carrying one button after a lost right click starts a new gesture without cancelling the tool', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    log.length = 0;
    // A right press the tool never got (no drag), then a left press: nothing to cancel.
    t.down(P(0, 0), { button: 2 });
    t.loseRelease();
    t.down(P(10, 0));
    t.up(P(10, 0));
    expect(log).toEqual(['down 0 10,0', 'up 0 10,0']);
  });

  it('a press that does carry two buttons is still a two-button cancel', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('test-draw');
    log.length = 0;
    t.down(P(0, 0));
    t.down(P(0, 0), { button: 2 });
    t.up(P(0, 0));
    t.up(P(0, 0), { button: 2 });
    expect(log).toEqual(['down 0 0,0', 'cancel']);
  });
});

describe('a drawing tool while something is selected (Chief: Selecting Objects > Right-Clicking)', () => {
  // A drawing tool without rightDrag that logs what it is sent, double-clicks included.
  const probe: string[] = [];
  registerTool({
    id: 'test-place',
    label: 'Place probe',
    pointerDown: (_app, e) => void probe.push(`down ${fmt(e.p)}`),
    pointerMove: (_app, e) => void probe.push(`move ${fmt(e.p)}`),
    pointerUp: (_app, e) => void probe.push(`up ${fmt(e.p)}`),
    doubleClick: (_app, e) => void probe.push(`dbl ${fmt(e.p)}`),
  });

  /** A wall, the tool, and the wall selected by a right click (the contextual menu's click selects). */
  async function rightClicked(tool: string): Promise<{ t: TestEditor; id: string }> {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.editor.onContextClick = (_e, _c, hit) => {
      if (hit) t.app.select(hit);
    };
    t.setTool(tool);
    t.click(P(120, 0), { button: 2 });
    expect(t.sel()).toEqual([`wall:${id}`]);
    return { t, id };
  }

  it('the first press in empty space only deselects; the next one uses the tool', async () => {
    const { t } = await rightClicked('test-place');
    probe.length = 0;
    t.drag(P(300, 200), P(400, 200), { steps: 2 });
    expect(t.sel()).toEqual([]);
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual([]);
    expect(t.app.tool).toBe('test-place');
    t.click(P(300, 300));
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual(['down 300,300', 'up 300,300']);
  });

  it('a first press on an object uses the tool and ends the right-click selection: later presses in empty space use the tool too', async () => {
    const { t } = await rightClicked('test-place');
    probe.length = 0;
    t.click(P(60, 0));
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual(['down 60,0', 'up 60,0']);
    expect(t.sel()).toEqual([]);
    t.click(P(300, 300));
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual(['down 60,0', 'up 60,0', 'down 300,300', 'up 300,300']);
  });

  it('a double-click whose first press only deselected does nothing', async () => {
    const { t } = await rightClicked('test-place');
    // Deselect, then a double-click there: its second click is the tool's, the dblclick is not.
    probe.length = 0;
    t.click(P(300, 300));
    t.click(P(300, 300));
    t.dblclick(P(300, 300));
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual(['down 300,300', 'up 300,300']);
    t.click(P(300, 300));
    t.click(P(300, 300));
    t.dblclick(P(300, 300));
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual(['down 300,300', 'up 300,300', 'down 300,300', 'up 300,300', 'down 300,300', 'up 300,300', 'dbl 300,300']);
  });

  it('a selection the tool made itself (a slab it just drew...) is left to the tool', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('test-place');
    t.app.select({ type: 'wall', id });
    probe.length = 0;
    t.click(P(300, 300));
    expect(probe.filter((x) => !x.startsWith('move'))).toEqual(['down 300,300', 'up 300,300']);
    expect(t.sel()).toEqual([`wall:${id}`]);
  });

  it('CAD Draw Line deselects first as the wall tools do', async () => {
    const { t } = await rightClicked('cad-line');
    const shapes = (): number => ((t.app.store.data as unknown as { cadShapes?: unknown[] }).cadShapes ?? []).length;
    t.drag(P(300, 200), P(400, 200));
    expect(t.sel()).toEqual([]);
    expect(shapes()).toBe(0);
    t.drag(P(300, 200), P(400, 200));
    expect(shapes()).toBe(1);
  });

  it('CAD Draw Line: a line whose first click lands on the right-clicked wall ends with a click in empty space', async () => {
    const { t } = await rightClicked('cad-line');
    const lines = (): string[] =>
      ((t.app.store.data as unknown as { cadShapes?: { pts: { x: number; y: number }[] }[] }).cadShapes ?? []).map((s) => s.pts.map(fmt).join(' '));
    t.click(P(60, 0));
    t.click(P(60, 200));
    expect(lines()).toEqual(['60,3 60,200']);
  });

  it('the wall tools keep their own rule (a press in empty space deselects, the next one draws)', async () => {
    const { t } = await rightClicked('wall');
    t.drag(P(300, 200), P(400, 200));
    expect(t.sel()).toEqual([]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    t.drag(P(300, 200), P(400, 200));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(300,200)-(400,200)']);
  });
});

describe('keys', () => {
  it('Space goes to the tool first (a typed length "12 6"), then means Select Objects', async () => {
    const t = await createTestEditor({ zoom: 1 });
    t.setTool('wall');
    // Alt+click starts continuous drawing (a plain click only selects, as in Chief).
    t.click(P(0, 0), { alt: true });
    t.key('1');
    t.key('2');
    expect(t.key(' ')).toBe(true);
    t.key('6');
    expect(t.app.tool).toBe('wall');
  });

  it('a held Esc goes back one tool, not one per auto-repeat (a held key runs once)', async () => {
    const t = await createTestEditor({ zoom: 1 });
    for (const id of ['wall', 'door', 'window', 'cad-line', 'text', 'select']) t.setTool(id);
    const esc = (repeat: boolean, shift = false): boolean => {
      const e = { ...keyEvent('Escape', { shift }), repeat } as KeyboardEvent;
      return t.editor.handleKey(e) || t.editor.handleEditKey(e);
    };
    expect(esc(false)).toBe(true);
    expect(t.app.tool).toBe('text');
    // The repeats are still used (nothing else may act on them), but change no tool.
    for (let i = 0; i < 4; i++) expect(esc(true)).toBe(true);
    expect(t.app.tool).toBe('text');
    expect(esc(false)).toBe(true);
    expect(t.app.tool).toBe('cad-line');
    // Shift+Esc held goes forward once.
    expect(esc(false, true)).toBe(true);
    for (let i = 0; i < 3; i++) esc(true, true);
    expect(t.app.tool).toBe('text');
    // A held Esc still ends what is in progress: here the selection.
    wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    t.key('Escape');
    expect(t.sel()).toEqual([]);
    t.click(P(120, 0));
    expect(esc(true)).toBe(true);
    expect(t.sel()).toEqual([]);
    expect(t.app.tool).toBe('select');
  });

  it('Space no longer turns a left press into a pan: the click selects', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    const origin = { ...t.editor.origin };
    t.key(' ');
    t.drag(P(120, 0), P(122, 1), { steps: 1 });
    t.keyUp(' ');
    expect(t.sel()).toEqual([`wall:${id}`]);
    expect(t.editor.origin).toEqual(origin);
  });

  it('Tab, Enter, Delete and Backspace wait for a Select drag to end', async () => {
    const t = await createTestEditor({ zoom: 1 });
    const id = wall(t, P(0, 0), P(240, 0));
    t.setTool('select');
    t.click(P(120, 0));
    t.down(P(120, 0));
    t.move(P(120, 30));
    for (const k of ['Tab', 'Enter', 'Delete', 'Backspace']) expect(t.editor.handleKey(keyEvent(k))).toBe(true);
    // Undo and Redo wait too (the shell runs commands after handleKey).
    expect(t.editor.handleKey(keyEvent('z', { ctrl: true }))).toBe(true);
    expect(t.editor.handleKey(keyEvent('y', { ctrl: true }))).toBe(true);
    expect(t.editor.dragging).toBe(true);
    t.up(P(120, 30));
    expect(wallAt(t, id)).toBe('(0,30)-(240,30)');
  });
});
