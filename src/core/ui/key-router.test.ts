// The key router (chief-hotkeys.ts) on a real PlanEditor: Chief X18's default
// hotkeys by view, the hold-key gate during a mouse gesture, typed wall
// lengths, Tab keeping the focus on the plan, the classic preset, and the
// menu bar leaving a lone Alt tap during a drag alone.

/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeAll, describe, expect, it, vi } from 'vitest';
import type { App } from '../app';
import { createTestEditor, type TestEditor } from '../editor-test-env';

const P = (x: number, y: number): { x: number; y: number } => ({ x, y });

let router: typeof import('./chief-hotkeys');
let hk: typeof import('./hotkeys');
let reg: typeof import('../registry');
let editTools: typeof import('../edit-tools');

beforeAll(async () => {
  await createTestEditor();
  router = await import('./chief-hotkeys');
  hk = await import('./hotkeys');
  reg = await import('../registry');
  editTools = await import('../edit-tools');
  router.applyChiefKeymap(null);
}, 60_000);

interface KeyOpts {
  shift?: boolean;
  ctrl?: boolean;
  alt?: boolean;
  repeat?: boolean;
  code?: string;
  target?: unknown;
  altGraph?: boolean;
}

/** A keydown event like the browser's (code from the key, as the harness does). */
function keyEvent(key: string, o: KeyOpts = {}): KeyboardEvent {
  const code = o.code ?? (key.length === 1 ? (/[a-z]/i.test(key) ? `Key${key.toUpperCase()}` : /\d/.test(key) ? `Digit${key}` : key) : key);
  return {
    key,
    code,
    shiftKey: !!o.shift,
    ctrlKey: !!o.ctrl,
    altKey: !!o.alt,
    metaKey: false,
    repeat: !!o.repeat,
    isComposing: false,
    target: o.target ?? null,
    defaultPrevented: false,
    preventDefault() {
      (this as { defaultPrevented: boolean }).defaultPrevented = true;
    },
    stopPropagation() {},
    getModifierState: (k: string) => k === 'AltGraph' && !!o.altGraph,
  } as unknown as KeyboardEvent;
}

/** Route a keydown the way the shell does; returns the event (defaultPrevented = the key was used). */
function press(t: TestEditor, key: string, o: KeyOpts = {}): KeyboardEvent {
  const e = keyEvent(key, o);
  router.routeKey(t.app, e);
  return e;
}

/** Record the commands the router runs. */
function recordCommands(t: TestEditor): string[] {
  const ran: string[] = [];
  (t.app as any).runCommand = (id: string) => ran.push(id);
  return ran;
}

/** Run commands like App.runCommand (src/main.ts): a drag's preview is dropped first, errors are caught. Returns the ids run. */
function appCommands(t: TestEditor): string[] {
  const ran: string[] = [];
  (t.app as any).runCommand = (id: string) => {
    ran.push(id);
    if (t.app.store.previewing) t.editor.cancelPending();
    try {
      void reg.commands.get(id)?.run(t.app);
    } catch {
      // App.runCommand shows a toast (a dialog command without a DOM here)
    }
  };
  return ran;
}

/** Make the active view a 3D camera tab (or another kind). */
function showView(t: TestEditor, kind: string, layout: string): void {
  (t.app as any).views.active = { kind, id: kind };
  (t.app as any).layout = layout;
}

/** Draw one wall and select it with Select Objects. */
function wallSelected(t: TestEditor, a = P(0, 0), b = P(240, 0)): string {
  t.setTool('wall');
  t.drag(a, b);
  t.key('Escape');
  t.setTool('select');
  t.click(P((a.x + b.x) / 2, (a.y + b.y) / 2));
  expect(t.sel()).toHaveLength(1);
  return t.sel()[0];
}

function addFloorAbove(t: TestEditor): void {
  t.app.store.commit((d) => {
    d.levels.push({ ...d.levels[0], id: 'L-above', name: 'Floor 2' });
  });
}

/** Give the harness app App's onLevelChange: its listeners run after setLevel changes the current floor. */
function levelListeners(t: TestEditor): void {
  const fns: (() => void)[] = [];
  const set = t.app.setLevel;
  (t.app as any).onLevelChange = (fn: () => void) => fns.push(fn);
  (t.app as any).setLevel = (id: string) => {
    const was = t.app.levelId;
    set(id);
    if (t.app.levelId !== was) for (const fn of fns) fn();
  };
}

/** installChiefHotkeys on the harness app: `win` fires the window listeners it added, `altUp` an Alt keyup through them. */
function nativeAlt(t: TestEditor): { win: (type: string, e: object) => void; altUp: () => KeyboardEvent } {
  const g = globalThis as any;
  const added: { type: string; fn: (e: unknown) => void }[] = [];
  const add = g.addEventListener;
  g.addEventListener = (type: string, fn: (e: unknown) => void, opt?: unknown): void => {
    added.push({ type, fn });
    add(type, fn, opt);
  };
  try {
    router.installChiefHotkeys(t.app);
  } finally {
    g.addEventListener = add;
  }
  const win = (type: string, e: object): void => {
    for (const l of added) if (l.type === type) l.fn(e);
  };
  const altUp = (): KeyboardEvent => {
    const e = { ...keyEvent('Alt', { code: 'AltLeft' }), key: 'Alt' } as KeyboardEvent;
    win('keyup', e);
    return e;
  };
  return { win, altUp };
}

describe('Chief X18 hotkeys by view', () => {
  it('W is Draw Line in the plan and the layout page line tool in a layout', async () => {
    const t = await createTestEditor();
    expect(router.commandForKey('W', 'plan')).toBe('cad-line');
    expect(router.commandForKey('W', 'layout')).toBe('layout.draw.line');
    press(t, 'w');
    expect(t.app.tool).toBe('cad-line');
  });

  it('R moves a 3D camera right, and is not a hotkey in the plan', async () => {
    const t = await createTestEditor();
    expect(router.resolveKey(t.app, keyEvent('r'))).toBeNull();
    expect(router.commandForKey('R', 'plan')).toBeUndefined();
    showView(t, 'camera', '3d');
    (t.app as any).view3d = { nav: { active: true }, orthoCamera: false };
    const ran = recordCommands(t);
    const e = press(t, 'r');
    expect(ran).toEqual(['view3d.moveRight']);
    expect(e.defaultPrevented).toBe(true);
    expect(router.commandForKey('Shift+R', '3d')).toBe('view3d.moveRight');
  });

  it('Shift+N / Shift+M change floors in plan and 3D views but page a layout', async () => {
    const t = await createTestEditor();
    addFloorAbove(t);
    const ran = recordCommands(t);
    press(t, 'N', { shift: true });
    expect(ran).toEqual(['levels.up']);
    expect(router.commandForKey('Shift+M', 'plan')).toBe('levels.down');
    expect(router.commandForKey('Shift+M', '3d')).toBe('levels.down');
    expect(router.commandForKey('Shift+M', 'layout')).toBe('layout.nextSheet');
    expect(router.commandForKey('Shift+N', 'layout')).toBe('layout.prevSheet');
  });

  it('Shift+Q starts Straight Exterior Wall, in the plan only', async () => {
    const t = await createTestEditor();
    const e = press(t, 'Q', { shift: true });
    expect(t.app.tool).toBe('wall');
    expect(e.defaultPrevented).toBe(true);
    t.setTool('select');
    showView(t, 'camera', '3d');
    expect(router.resolveKey(t.app, keyEvent('Q', { shift: true }))).toBeNull();
  });

  it('Ctrl+D is Make Parallel/Perpendicular, never Duplicate', async () => {
    const t = await createTestEditor();
    wallSelected(t);
    press(t, 'd', { ctrl: true });
    expect(t.app.tool).toBe('edit-parallel');
    expect(t.walls()).toHaveLength(1);
    expect(router.commandForKey('Ctrl+D')).toBe('edit.parallel');
    expect(reg.commands.get('edit.duplicate')?.key).toBeUndefined();
    expect(router.commandForKey('Ctrl+Shift+S')).toBe('framing.settings');
  });

  it('runs the X18 keys of Edit Toolbar actions, commands and defaults dialogs', async () => {
    const t = await createTestEditor();
    const ran = recordCommands(t);
    press(t, 'q', { alt: true });
    press(t, ' ', { ctrl: true, code: 'Space' });
    expect(ran).toEqual(['defaults.generalWall', 'edit.deleteObjects']);
    expect(router.commandForKey('Ctrl+G')).toBe('edit.center');
    expect(router.commandForKey('Ctrl+Alt+C')).toBe('edit.copyPaste');
    expect(router.commandForKey('Ctrl+Alt+V')).toBe('edit.pasteHold');
    expect(router.commandForKey('2')).toBe('roofs.join');
    expect(router.commandForKey('Ctrl+F')).toBe('foundation.build');
    expect(router.commandForKey('~')).toBe('edit.prefs');
    // Display Options (the side window's toggle is registered by the running shell).
    expect(hk.hotkeyText('window.side.layers')).toBe('`');
    expect(router.commandForKey('NumAdd')).toBe('window.zoomIn');
    expect(router.commandForKey('Ctrl+Alt+S', '3d')).toBe('view3d.spin');
  });

  it('3 starts Add Break for a selected wall, Ctrl+B is the Break Wall tool that needs no selection', async () => {
    const t = await createTestEditor();
    wallSelected(t);
    press(t, '3');
    expect(t.app.tool).toBe('edit-break');
    t.key('Escape');
    t.setTool('select');
    t.app.select(null);
    press(t, 'b', { ctrl: true });
    expect(t.app.tool).toBe('edit-break-wall');
    t.click(P(80, 0));
    t.click(P(160, 0));
    expect(t.walls()).toHaveLength(3);
    // The legacy tool stays active for the next wall.
    expect(t.app.tool).toBe('edit-break-wall');
    expect(editTools.editTools.get('edit.addBreak')?.hotkey).toBe('3');
    expect(router.hotkeyText('edit.addBreak')).toBe('3');
  });

  it('F6 fills a layout window with its page, never the hidden Floor Plan', async () => {
    const t = await createTestEditor();
    expect(router.bindingsForKey('F6', 'layout')[0]).toBe('layout.fitSheet');
    expect(router.commandForKey('F6', 'plan')).toBe('window.fillWindow');
    expect(hk.hotkeyText('layout.fitSheet')).toBe('F6');
    const fitPlan = vi.spyOn(t.editor, 'fitToPlan').mockImplementation(() => {});
    showView(t, 'layout', 'layout');
    const ran = appCommands(t);
    // A layout view is mounted: Fill Window (Layout) can run.
    const sheet = reg.commands.get('layout.fitSheet')!;
    const { enabled, run } = sheet;
    const fitPage = vi.fn();
    Object.assign(sheet, { enabled: () => true, run: fitPage });
    try {
      expect(press(t, 'F6').defaultPrevented).toBe(true);
      expect(ran).toEqual(['layout.fitSheet']);
      expect(fitPage).toHaveBeenCalledTimes(1);
      // Window > Fill Window (the menu, the toolbar) fits the page too.
      ran.length = 0;
      t.app.runCommand('window.fillWindow');
      expect(ran).toEqual(['window.fillWindow', 'layout.fitSheet']);
      expect(fitPage).toHaveBeenCalledTimes(2);
    } finally {
      Object.assign(sheet, { enabled, run });
    }
    expect(fitPlan).not.toHaveBeenCalled();
  });

  it('Esc clears the rows selected in a Materials List, and never closes the view', async () => {
    const t = await createTestEditor();
    const { materialsList } = await import('../../features/estimating/index');
    showView(t, 'materials-list', 'materials-list');
    const setLayout = vi.fn();
    (t.app as any).setLayout = setLayout;
    const selected = (materialsList(t.app) as unknown as { selected: Set<string> }).selected;
    selected.add('row-1').add('row-2');
    // Cancel Selection: the rows picked for Delete are no longer selected.
    expect(press(t, 'Escape').defaultPrevented).toBe(true);
    expect(selected.size).toBe(0);
    // Nothing to cancel: views close with Ctrl+W, not Esc.
    expect(press(t, 'Escape').defaultPrevented).toBe(true);
    expect(setLayout).not.toHaveBeenCalled();
  });

  it('Break Wall (Ctrl+B) leaves walls on a locked or hidden layer alone', async () => {
    await import('./layers-window');
    for (const how of ['locked', 'hidden', 'shown'] as const) {
      const t = await createTestEditor();
      t.setTool('wall');
      t.drag(P(0, 0), P(240, 0));
      t.key('Escape');
      t.setTool('select');
      if (how === 'locked') t.app.store.mutateWithoutHistory((d) => (d.layerLocks = { walls: true }));
      if (how === 'hidden') {
        const shown = t.app.isLayerVisible;
        (t.app as any).isLayerVisible = (id: string, set?: string) => id !== 'walls' && shown(id, set);
      }
      t.editor.invalidate();
      press(t, 'b', { ctrl: true });
      expect(t.app.tool).toBe('edit-break-wall');
      t.click(P(80, 0));
      expect(t.walls().sort(), how).toEqual(how === 'shown' ? ['(0,0)-(80,0)', '(80,0)-(240,0)'] : ['(0,0)-(240,0)']);
    }
  });

  it('runs a held key once, except camera moves, zoom and undo', async () => {
    const t = await createTestEditor();
    const e = press(t, 'Q', { shift: true, repeat: true });
    expect(t.app.tool).toBe('select');
    expect(e.defaultPrevented).toBe(true);
    const ran = recordCommands(t);
    t.app.store.commit((d) => {
      d.levels[0].name = 'Main Floor';
    });
    press(t, 'z', { ctrl: true, repeat: true });
    expect(ran).toEqual(['edit.undo']);
  });

  it('never binds an X18 key to a command’s own key, a feature key or the classic preset', async () => {
    const t = await createTestEditor();
    reg.registerCommand({ id: 'test.ownCtrlD', label: 'Own Ctrl+D', menu: 'Tools', key: 'Ctrl+D', run: () => {} });
    reg.registerCommand({ id: 'test.ownFree', label: 'Own free key', menu: 'Tools', key: 'Ctrl+Alt+F11', run: () => {} });
    expect(hk.isReservedKey('Ctrl+D')).toBe(true);
    expect(hk.isReservedKey('P')).toBe(true);
    expect(hk.isReservedKey('Ctrl+Alt+F11')).toBe(false);
    expect(router.commandForKey('Ctrl+D')).toBe('edit.parallel');
    expect(hk.hotkeyText('test.ownCtrlD')).toBeUndefined();
    expect(router.commandForKey('Ctrl+Alt+F11')).toBe('test.ownFree');
    const ran = recordCommands(t);
    press(t, 'F11', { ctrl: true, alt: true });
    expect(ran).toEqual(['test.ownFree']);
  });

  it('types with AltGr without running Ctrl+Alt hotkeys', async () => {
    const t = await createTestEditor();
    expect(router.resolveKey(t.app, keyEvent('v', { ctrl: true, alt: true, altGraph: true }))).toBeNull();
    expect(router.resolveKey(t.app, keyEvent('v', { ctrl: true, alt: true }))?.id).toBe('edit.pasteHold');
  });

  it('ends the drawing in progress on every floor change, from a key or not', async () => {
    const t = await createTestEditor();
    addFloorAbove(t);
    levelListeners(t);
    router.installChiefHotkeys(t.app);
    const floor1 = t.app.store.data.levels[0].id;
    const cancel = vi.fn();
    reg.registerTool({ id: 'test.chain', label: 'Chain', cancel } as never);
    t.setTool('test.chain');
    (t.app as any).runCommand = (id: string) => reg.commands.get(id)?.run(t.app);
    // Up One Floor (Shift+N), Down One Floor (Shift+M).
    press(t, 'N', { shift: true });
    expect(t.app.levelId).toBe('L-above');
    expect(cancel).toHaveBeenCalledTimes(1);
    press(t, 'M', { shift: true });
    expect(t.app.levelId).toBe(floor1);
    expect(cancel).toHaveBeenCalledTimes(2);
    // Build New Floor (Shift+X), Change Floor/Reference (Ctrl+Shift+G), the toolbar's
    // floor list and the Project Browser all make the floor current with setLevel.
    t.app.setLevel('L-above');
    expect(cancel).toHaveBeenCalledTimes(3);
    // Picking the floor that is already current changes nothing.
    t.app.setLevel('L-above');
    expect(cancel).toHaveBeenCalledTimes(3);
  });

  it('ends an Edit Toolbar click mode on a floor change without going back to the floor left', async () => {
    const t = await createTestEditor();
    addFloorAbove(t);
    levelListeners(t);
    router.installChiefHotkeys(t.app);
    // App.select makes the floor of what it selects current (src/main.ts).
    const select = t.app.select;
    (t.app as any).select = (s: any) => {
      const list = s === null ? [] : Array.isArray(s) ? s : [s];
      const lv = list.length ? reg.entityTypes.get(list[0].type)?.levelOf?.(t.app, list[0].id) : undefined;
      if (lv && lv !== t.app.levelId) t.app.setLevel(lv);
      select(s);
    };
    (t.app as any).runCommand = (id: string) => reg.commands.get(id)?.run(t.app);
    const floor1 = t.app.levelId;
    t.app.setLevel('L-above');
    wallSelected(t, P(0, 100), P(240, 100));
    t.app.setLevel(floor1);
    wallSelected(t);
    press(t, '3');
    expect(t.app.tool).toBe('edit-break');
    press(t, 'N', { shift: true });
    expect(t.app.levelId).toBe('L-above');
    expect(t.app.tool).toBe('select');
    // A click on the Floor 2 wall selects it; nothing breaks.
    t.click(P(120, 100));
    expect(t.walls()).toEqual(['(0,100)-(240,100)']);
    expect(t.sel()).toHaveLength(1);
    expect(t.app.levelId).toBe('L-above');
  });

  it('ends the CAD edit and Join Roof Planes click modes on a floor change too', async () => {
    const t = await createTestEditor();
    addFloorAbove(t);
    levelListeners(t);
    router.installChiefHotkeys(t.app);
    (t.app as any).runCommand = (id: string) => reg.commands.get(id)?.run(t.app);
    const floor1 = t.app.levelId;
    const cadLines = (): string[] =>
      (t.app.store.data.cadShapes ?? []).map((s) => `${s.levelId === floor1 ? 'L1' : s.levelId}:(${s.pts.map((p) => `${p.x},${p.y}`).join(')-(')})`);
    t.app.store.commit((d) => {
      (d.cadShapes ??= []).push({ id: 'cad-line', levelId: floor1, kind: 'line', pts: [P(0, 300), P(240, 300)] } as never);
    });
    t.click(P(60, 300));
    expect(t.sel()).toEqual(['cad:cad-line']);
    // 3 is CAD Add Break with a CAD line selected.
    press(t, '3');
    expect(t.app.tool).toBe('edit-cad-pick');
    press(t, 'N', { shift: true });
    expect(t.app.levelId).toBe('L-above');
    expect(t.app.tool).toBe('select');
    // A click on Floor 2 where the line is on Floor 1 breaks nothing.
    t.click(P(120, 300));
    expect(cadLines()).toEqual(['L1:(0,300)-(240,300)']);
    expect(t.app.levelId).toBe('L-above');
    // Join Roof Planes, from a roof plane selected on Floor 1.
    t.app.setLevel(floor1);
    const plane = { id: 'rp-a', levelId: floor1, outline: [P(0, 0), P(100, 0), P(100, 100), P(0, 100)], baseA: P(0, 0), baseB: P(100, 0), up: P(0, 1), baseHeight: 100, pitch: 6, thickness: 6 };
    t.app.store.commit((d) => {
      (d.roofPlanes ??= []).push(plane);
    });
    t.app.select({ type: 'roofPlane', id: 'rp-a' } as never);
    editTools.runEditTool(t.app, editTools.editTools.get('roofs.join')!, [{ type: 'roofPlane', id: 'rp-a' }]);
    expect(t.app.tool).toBe('edit-roof-join');
    t.app.setLevel('L-above');
    expect(t.app.tool).toBe('select');
    // Any tool marked as a click mode of the selection (Tool.subMode).
    reg.registerTool({ id: 'test.clickMode', label: 'Click mode', subMode: true } as never);
    t.setTool('test.clickMode');
    t.app.setLevel(floor1);
    expect(t.app.tool).toBe('select');
  });

  it('ends a press of a tool without cancel() and a Select drag on a floor change', async () => {
    const t = await createTestEditor();
    addFloorAbove(t);
    levelListeners(t);
    router.installChiefHotkeys(t.app);
    const floor1 = t.app.levelId;
    let pressing = false;
    let made = 0;
    const esc = vi.fn((app: App, e: KeyboardEvent) => {
      if (e.key !== 'Escape') return false;
      // Like several placement tools: Esc with nothing in progress goes back to Select Objects.
      if (!pressing) app.setTool('select');
      pressing = false;
      return true;
    });
    reg.registerTool({
      id: 'test.press',
      label: 'Press',
      pointerDown: () => (pressing = true),
      pointerUp: () => {
        if (pressing) made++;
        pressing = false;
      },
      keyDown: esc,
    } as never);
    t.setTool('test.press');
    t.move(P(0, 0), { buttons: 0 });
    t.down(P(0, 0));
    t.move(P(30, 0));
    t.app.setLevel('L-above');
    t.up(P(30, 0));
    expect(made).toBe(0);
    expect(esc).toHaveBeenCalledTimes(1);
    // With nothing in progress the tool stays active on the other floor.
    t.app.setLevel(floor1);
    expect(esc).toHaveBeenCalledTimes(1);
    expect(t.app.tool).toBe('test.press');
    // A Select drag is dropped, not finished on the other floor.
    t.setTool('select');
    wallSelected(t);
    t.move(P(120, 0), { buttons: 0 });
    t.down(P(120, 0));
    t.move(P(120, 30));
    t.move(P(120, 60));
    expect(t.app.store.previewing).toBe(true);
    t.app.setLevel('L-above');
    expect(t.app.store.previewing).toBe(false);
    t.up(P(120, 60));
    t.app.setLevel(floor1);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
  });
});

describe('hold keys during a mouse gesture', () => {
  it('ignores letters, Delete and Shift+letters while a selection is dragged; Esc still cancels', async () => {
    const t = await createTestEditor();
    wallSelected(t);
    t.move(P(120, 0), { buttons: 0 });
    t.down(P(120, 0));
    t.move(P(120, 30));
    t.move(P(120, 60));
    expect(t.editor.dragging).toBe(true);
    expect(press(t, 'w').defaultPrevented).toBe(true);
    press(t, 'Z', { shift: true });
    press(t, 'Delete');
    press(t, 'z', { ctrl: true });
    expect(t.app.tool).toBe('select');
    expect(t.walls()).toHaveLength(1);
    press(t, 'Escape');
    t.up(P(120, 60));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
  });

  it('runs no Ctrl or Alt hotkey while a selection is dragged with Ctrl or Alt held', async () => {
    const t = await createTestEditor();
    const id = wallSelected(t);
    const ran = appCommands(t);
    t.move(P(120, 0), { buttons: 0 });
    t.down(P(120, 0));
    t.move(P(120, 30));
    t.move(P(120, 60), { ctrl: true });
    expect(t.editor.dragging).toBe(true);
    // Ctrl (unrestricted) and X (Resize) are both Chief hold keys mid-drag: Ctrl+X is not Cut.
    press(t, 'Control', { ctrl: true, code: 'ControlLeft' });
    for (const k of ['x', 'd', 'b', 'a', 'v', 'n', ' ']) expect(press(t, k, { ctrl: true, code: k === ' ' ? 'Space' : undefined }).defaultPrevented).toBe(true);
    for (const k of ['q', 'l', 'F2', 'F3']) expect(press(t, k, { alt: true }).defaultPrevented).toBe(true);
    expect(press(t, 'v', { ctrl: true, alt: true }).defaultPrevented).toBe(true);
    expect(ran).toEqual([]);
    expect(t.app.tool).toBe('select');
    expect(t.sel()).toEqual([id]);
    expect(t.editor.dragging).toBe(true);
    expect(t.walls()).toHaveLength(1);
    // Esc still cancels the drag.
    press(t, 'Escape');
    t.up(P(120, 60));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    // Once the button is up the hotkeys work again.
    press(t, 'a', { ctrl: true });
    expect(ran).toEqual(['edit.selectAll']);
  });

  it('still sends typed wall lengths to the wall tool while drawing', async () => {
    const t = await createTestEditor();
    t.setTool('wall');
    t.move(P(0, 0), { buttons: 0 });
    t.down(P(0, 0));
    t.move(P(30, 0));
    t.move(P(60, 0));
    for (const k of ['1', '2', '0']) expect(press(t, k).defaultPrevented).toBe(true);
    press(t, 'Enter');
    expect(t.walls()).toContain('(0,0)-(120,0)');
    expect(t.app.tool).toBe('wall');
  });
});

describe('Tab and the keyboard focus (kb-07)', () => {
  it('keeps Tab on the plan when there is nothing to cycle', async () => {
    const t = await createTestEditor();
    expect(press(t, 'Tab').defaultPrevented).toBe(true);
    showView(t, 'camera', '3d');
    expect(press(t, 'Tab').defaultPrevented).toBe(true);
  });

  it('cycles with a selection, and leaves Tab alone in a side window with nothing to cycle', async () => {
    const t = await createTestEditor();
    wallSelected(t);
    expect(press(t, 'Tab').defaultPrevented).toBe(true);
    t.app.select(null);
    const button = { tagName: 'BUTTON' };
    expect(press(t, 'Tab', { target: button }).defaultPrevented).toBe(false);
  });

  it('keeps the release of a Space that ran Select Objects from clicking a button, and only that one', async () => {
    const t = await createTestEditor();
    const { win } = nativeAlt(t);
    const button = { tagName: 'BUTTON' };
    const spaceUp = (): KeyboardEvent => {
      const e = keyEvent(' ', { code: 'Space', target: button });
      win('keyup', e);
      return e;
    };
    // Space on a focused toolbar button is Select Objects, not a click on the button.
    t.setTool('wall');
    expect(press(t, ' ', { code: 'Space', target: button }).defaultPrevented).toBe(true);
    expect(t.app.tool).toBe('select');
    expect(spaceUp().defaultPrevented).toBe(true);
    // A key the router never gets (a dialog is open: OK, Cancel, a tab button) presses the button.
    expect(spaceUp().defaultPrevented).toBe(false);
    // Nor does a Space the router left alone (it belongs to the walk-through).
    (t.app as any).layout = 'walk';
    expect(press(t, ' ', { code: 'Space', target: button }).defaultPrevented).toBe(false);
    expect(spaceUp().defaultPrevented).toBe(false);
  });
});

describe('classic hotkey preset', () => {
  it('keeps only old keys that are not X18 keys, in the Floor Plan', async () => {
    const t = await createTestEditor();
    t.app.prefs.set('hotkeyPreset', 'classic');
    router.applyChiefKeymap(t.app);
    try {
      expect(reg.tools.get('door')?.key).toBe('d');
      expect(reg.tools.get('wall')?.key).toBeUndefined(); // W is Draw Line
      expect(reg.tools.get('stair')?.key).toBeUndefined(); // S is a hold key
      expect(reg.tools.get('select')?.key).toBeUndefined(); // V is CAD Block Management
      expect(reg.commands.get('view.walk')?.key).toBe('4');
      expect(reg.commands.get('view.plan')?.key).toBeUndefined(); // 1 is Clear Snaps
      press(t, 'd');
      expect(t.app.tool).toBe('door');
      // In a 3D view D moves the camera down.
      expect(router.commandForKey('D', '3d')).toBe('view3d.moveDown');
    } finally {
      t.app.prefs.set('hotkeyPreset', 'chief');
      router.applyChiefKeymap(t.app);
    }
    expect(reg.tools.get('door')?.key).toBeUndefined();
    expect(reg.commands.get('view.walk')?.key).toBeUndefined();
  });
});

describe('the menu bar and Alt (kb-08)', () => {
  /** A MenuBar listening on a fake document, with one top-level menu ("Library"). */
  async function menuBar(t: TestEditor): Promise<{ bar: any; doc: (type: string, e: object) => void }> {
    const g = globalThis as any;
    const listeners: { type: string; fn: (e: unknown) => void }[] = [];
    const el = (): object => ({ classList: { add() {}, remove() {}, toggle() {} }, append() {}, setAttribute() {}, replaceChildren() {} });
    g.document = { addEventListener: (type: string, fn: (e: unknown) => void) => listeners.push({ type, fn }), removeEventListener() {}, createElement: el, documentElement: el(), body: el() };
    (t.app as any).view3d = { renderer: { domElement: { addEventListener() {} } } };
    const { MenuBar } = await import('./menus');
    const bar: any = new MenuBar(t.app as App, el() as HTMLElement);
    bar.listen();
    bar.topEls = [el()];
    bar.tops = [{ label: 'Library', access: 0, type: 'sub', key: 'Library', enabled: true }];
    bar.openMenu = vi.fn();
    const doc = (type: string, e: object): void => {
      for (const l of listeners) if (l.type === type) l.fn(e);
    };
    return { bar, doc };
  }

  const alt = (type: 'down' | 'up'): KeyboardEvent => ({ ...keyEvent('Alt', { alt: type === 'down', code: 'AltLeft' }), key: 'Alt' }) as KeyboardEvent;

  it('focuses the menu bar on a lone Alt tap, but not when Alt is tapped during a drag', async () => {
    const t = await createTestEditor();
    const { bar, doc } = await menuBar(t);
    bar.onKeyDown(alt('down'));
    bar.onKeyUp(alt('up'));
    expect(bar.isOpen).toBe(true);
    bar.close();
    // Mouse button held (a drag in the plan or 3D view), then Alt pressed and released.
    doc('pointerdown', { target: t.editor.canvas, buttons: 1 });
    bar.onKeyDown(alt('down'));
    bar.onKeyUp(alt('up'));
    expect(bar.isOpen).toBe(false);
    doc('pointerup', { target: t.editor.canvas, buttons: 0 });
    bar.onKeyDown(alt('down'));
    bar.onKeyUp(alt('up'));
    expect(bar.isOpen).toBe(true);
  });

  it('keeps Alt during a drag from the native menu bar (the key is used)', async () => {
    const t = await createTestEditor();
    const { win, altUp } = nativeAlt(t);
    expect(altUp().defaultPrevented).toBe(false);
    wallSelected(t);
    t.move(P(120, 0), { buttons: 0 });
    t.down(P(120, 0));
    t.move(P(120, 40));
    expect(altUp().defaultPrevented).toBe(true);
    t.up(P(120, 40));
    win('pointerdown', { buttons: 1 });
    expect(altUp().defaultPrevented).toBe(true);
    win('pointerup', { buttons: 0 });
    expect(altUp().defaultPrevented).toBe(false);
  });

  it('keeps the Alt release after an Alt+F-key or Ctrl+Alt hotkey from the native menu bar', async () => {
    const t = await createTestEditor();
    const { win, altUp } = nativeAlt(t);
    const altDown = (): void => win('keydown', { ...keyEvent('Alt', { alt: true, code: 'AltLeft' }), key: 'Alt' });
    /** A keydown through the window listeners, then the shell's router. */
    const combo = (key: string, o: KeyOpts): KeyboardEvent => {
      const e = keyEvent(key, o);
      win('keydown', e);
      router.routeKey(t.app, e);
      return e;
    };
    // Print Preview, Drawing Sheet and Paste Hold Position type no character, so the menu bar
    // never learns the key went by: Alt released first (F2 still held) must not focus it.
    for (const [key, o] of [
      ['F2', { alt: true }],
      ['F3', { alt: true }],
      ['v', { ctrl: true, alt: true }],
    ] as const) {
      altDown();
      expect(combo(key, o).defaultPrevented).toBe(true);
      expect(altUp().defaultPrevented).toBe(true);
    }
    // A lone Alt tap still reaches the menu bar, also after the window lost the keyboard mid-combo.
    altDown();
    expect(altUp().defaultPrevented).toBe(false);
    altDown();
    combo('F2', { alt: true });
    win('blur', {});
    expect(altUp().defaultPrevented).toBe(false);
  });

  it('lets an Alt+letter hotkey run instead of opening the menu with that access key', async () => {
    const t = await createTestEditor();
    const { bar } = await menuBar(t);
    // Alt+L is Leader Line in the plan, not the Library menu.
    bar.onKeyDown(keyEvent('l', { alt: true }));
    expect(bar.openMenu).not.toHaveBeenCalled();
    expect(router.resolveKey(t.app, keyEvent('l', { alt: true }))?.id).toBe('leader-line');
    // Held past the keyboard's repeat delay: the repeats never open the menu either,
    // they go on to the router, which uses them without running Leader Line again.
    const held = keyEvent('l', { alt: true, repeat: true });
    bar.onKeyDown(held);
    expect(bar.openMenu).not.toHaveBeenCalled();
    expect(held.defaultPrevented).toBe(false);
    expect(press(t, 'l', { alt: true, repeat: true }).defaultPrevented).toBe(true);
    expect(t.app.tool).toBe('select');
  });

  it('gets over a pointer release it never saw on the next mouse move', async () => {
    const t = await createTestEditor();
    const { bar, doc } = await menuBar(t);
    // A window listener (a section view's annotation tool) stopped the release on its way to the bar.
    doc('pointerdown', { target: t.editor.canvas, buttons: 1 });
    doc('pointermove', { target: t.editor.canvas, buttons: 0 });
    bar.onKeyDown(alt('down'));
    bar.onKeyUp(alt('up'));
    expect(bar.isOpen).toBe(true);
    bar.close();
    // A move with the button still held is still a drag.
    doc('pointerdown', { target: t.editor.canvas, buttons: 1 });
    doc('pointermove', { target: t.editor.canvas, buttons: 1 });
    bar.onKeyDown(alt('down'));
    bar.onKeyUp(alt('up'));
    expect(bar.isOpen).toBe(false);
  });

  it('lets Alt reach the native menu bar again after a lost pointer release, on the next mouse move', async () => {
    const t = await createTestEditor();
    const { win, altUp } = nativeAlt(t);
    win('pointerdown', { buttons: 1 });
    win('pointermove', { buttons: 1 });
    expect(altUp().defaultPrevented).toBe(true);
    // The release never came (stopped by another window listener, or let go outside the window).
    win('pointermove', { buttons: 0 });
    expect(altUp().defaultPrevented).toBe(false);
  });
});

describe('key names and display text', () => {
  it('parses and shows Chief key names', () => {
    expect(hk.formatKey('Delete')).toBe('Del');
    expect(hk.formatKey('NumAdd')).toBe('Num +');
    expect(hk.formatKey('NumSub')).toBe('Num -');
    expect(hk.formatKey('~')).toBe('~');
    expect(hk.formatKey('Shift+`')).toBe('~');
    expect(hk.formatKey('`')).toBe('`');
    expect(hk.parseShortcut('~')).toEqual({ ctrl: false, shift: true, alt: false, key: '`' });
    expect(hk.parseShortcut('\\')?.key).toBe('\\');
    expect(hk.eventKey(keyEvent('{', { shift: true, code: 'BracketLeft' }))).toBe('[');
    expect(hk.eventKey(keyEvent('+', { code: 'NumpadAdd' }))).toBe('numadd');
    expect(hk.eventKey(keyEvent('-', { code: 'NumpadSubtract' }))).toBe('numsub');
    expect(hk.matchesShortcut(keyEvent('~', { shift: true, code: 'Backquote' }), hk.parseShortcut('~')!)).toBe(true);
    expect(hk.matchesShortcut(keyEvent('`', { code: 'Backquote' }), hk.parseShortcut('~')!)).toBe(false);
    expect(hk.toElectronAccelerator('~')).toBe('~');
    expect(hk.toElectronAccelerator('NumAdd')).toBe('numadd');
  });

  it('never runs Display Options from an IME or dead key on the ` key', async () => {
    const t = await createTestEditor();
    const ran = recordCommands(t);
    // 半角/全角 on a Japanese keyboard has the code Backquote.
    for (const key of ['Zenkaku', 'Hankaku', 'ZenkakuHankaku', 'KanjiMode', 'Dead']) {
      expect(hk.eventKey(keyEvent(key, { code: 'Backquote' }))).toBe(key.toLowerCase());
      expect(press(t, key, { code: 'Backquote' }).defaultPrevented).toBe(false);
    }
    expect(ran).toEqual([]);
    expect(hk.eventKey(keyEvent('`', { code: 'Backquote' }))).toBe('`');
    expect(router.resolveKey(t.app, keyEvent('`', { code: 'Backquote' }))?.id).toBe('view.layerDisplay');
    press(t, '~', { shift: true, code: 'Backquote' });
    expect(ran).toEqual(['edit.prefs']);
  });
});
