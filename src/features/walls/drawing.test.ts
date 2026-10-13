// Drawing walls the way Chief does, through a real PlanEditor
// (core/editor-test-env): click and drag draws one wall, a plain click
// selects walls, right-drag / Alt start continuous drawing, typed lengths and
// Enter Coordinates end a drag, the Status Bar shows length and angle, and
// the Exterior / Interior tools keep their Wall Type.

import { describe, expect, it, vi } from 'vitest';

vi.mock('../../core/ui/spec-dialog', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../core/ui/spec-dialog')>()),
  openSpecDialog: vi.fn(),
}));

// Enter Coordinates as it is, unless a test says what OK returns.
vi.mock('./coords', async (importOriginal) => {
  const real = await importOriginal<typeof import('./coords')>();
  return { ...real, enterCoordinates: vi.fn(real.enterCoordinates) };
});

import type { App } from '../../core/app';
import { createTestEditor, type TestEditor } from '../../core/editor-test-env';
import { closestOnSegment, lerp, type Vec2 } from '../../core/geometry';
import { addWallPieces, emptyPlan, type Wall } from '../../core/model';
import { commands, tools, type EntityRef, type SnapOptions, type Tool, type ToolPointer } from '../../core/registry';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { formatLength } from '../../core/units';
import { defaultType } from '../wall-types/logic';
import { coveredAlong } from './chain';
import { enterCoordinates } from './coords';

const P = (x: number, y: number): Vec2 => ({ x, y });
const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

type Picker = { pickAt?: (p: Vec2, filter?: (r: EntityRef) => boolean) => EntityRef | null };
type DrawingTool = Tool & { rightDrag?: boolean; cancel?(app: App): void };

/**
 * pickAt belongs to the editor (the object a click selects). Where the
 * editor lacks it, a stand-in: the wall whose centreline is nearest p within
 * 12 screen pixels.
 */
function withPickAt(t: TestEditor): void {
  const ed = t.editor as unknown as Picker;
  ed.pickAt ??= (p, filter) => {
    let best: EntityRef | null = null;
    let bestD = 12 / t.editor.zoom;
    for (const w of t.app.store.wallsOn(t.app.levelId)) {
      const ref = { type: 'wall', id: w.id };
      if (filter && !filter(ref)) continue;
      const d = closestOnSegment(p, w.a, w.b).d;
      if (d < bestD) {
        best = ref;
        bestD = d;
      }
    }
    return best;
  };
}

/** A test editor with the Straight Exterior Wall tool active. */
async function wallEditor(opts: { zoom?: number } = {}): Promise<TestEditor> {
  const t = await createTestEditor(opts);
  withPickAt(t);
  t.setTool('wall');
  return t;
}

const tool = (t: TestEditor): DrawingTool => tools.get(t.app.tool)! as DrawingTool;
const ids = (t: TestEditor): string[] => t.app.store.wallsOn(t.app.levelId).map((w) => w.id);

/** A ToolPointer at plan point p, for calling a tool the way the editor does. */
function ptr(t: TestEditor, p: Vec2, o: { button?: number; alt?: boolean; shift?: boolean; ctrl?: boolean } = {}): ToolPointer {
  return { p, screen: t.editor.planToScreen(p), button: o.button ?? 0, shift: !!o.shift, ctrl: !!o.ctrl, alt: !!o.alt, snap: (opts) => t.editor.snap(p, opts) };
}

/** A right-button drag from a to b as the editor hands it to a tool with `rightDrag`: press point, moves, release (button 2). */
function rightDrag(t: TestEditor, a: Vec2, b: Vec2): void {
  const tl = tool(t);
  tl.pointerDown?.(t.app, ptr(t, a, { button: 2 }));
  for (let i = 1; i <= 4; i++) tl.pointerMove?.(t.app, ptr(t, lerp(a, b, i / 4)));
  tl.pointerUp?.(t.app, ptr(t, b, { button: 2 }));
}

/** Run `fn` with Date.now under the test's control: `later(ms)` moves the clock on (presses farther apart than a quick double-click). */
function withClock(fn: (later: (ms: number) => void) => void): void {
  let now = 1_000_000;
  const spy = vi.spyOn(Date, 'now').mockImplementation(() => now);
  try {
    fn((ms) => {
      now += ms;
    });
  } finally {
    spy.mockRestore();
  }
}

/** A key straight to the active tool's keyDown (the editor offers it first). */
function toolKey(t: TestEditor, key: string): boolean {
  const e = { key, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, preventDefault() {} } as unknown as KeyboardEvent;
  return tool(t).keyDown?.(t.app, e) ?? false;
}

describe('drawing walls by click and drag (Chief: Clicking and Dragging)', () => {
  it('draws one wall per drag; a plain click arms nothing, so the next drag adds no connector wall', async () => {
    const t = await wallEditor();
    t.click(P(0, 0));
    t.drag(P(200, 100), P(400, 100));
    expect(t.walls()).toEqual(['(200,100)-(400,100)']);
    expect(t.app.tool).toBe('wall');
  });

  it('never draws on plain clicks', async () => {
    const t = await wallEditor();
    t.click(P(0, 0));
    t.click(P(240, 0));
    t.click(P(240, 240));
    expect(t.walls()).toEqual([]);
  });

  it('leaves nothing armed after a drag too short to be a wall', async () => {
    const t = await wallEditor({ zoom: 5 });
    t.drag(P(0, 0), P(2, 0));
    t.drag(P(40, 0), P(80, 0));
    expect(t.walls()).toEqual(['(40,0)-(80,0)']);
  });

  it('cancels the drag in progress on Esc', async () => {
    const t = await wallEditor();
    t.move(P(0, 0));
    t.down(P(0, 0));
    t.move(P(120, 0));
    t.key('Escape');
    t.up(P(120, 0));
    expect(t.walls()).toEqual([]);
    expect(t.app.tool).toBe('wall');
  });

  it('shows the length and angle of the wall being drawn in the Status Bar (counter-clockwise from east)', async () => {
    const t = await wallEditor();
    const idle = tool(t).hint!(t.app);
    t.move(P(0, 0));
    t.down(P(0, 0));
    t.move(P(-162, 0));
    expect(tool(t).hint!(t.app)).toBe(`Length ${formatLength(162)}, Angle 180°`);
    t.move(P(0, -120));
    expect(tool(t).hint!(t.app)).toBe(`Length ${formatLength(120)}, Angle 90°`);
    t.up(P(0, -120));
    expect(tool(t).hint!(t.app)).toBe(idle);
  });

  it('snaps with Allowed Angles before Object Snaps and joins ends within the wall thickness (snap options)', async () => {
    const t = await wallEditor();
    const seen: SnapOptions[] = [];
    const snap = t.editor.snap.bind(t.editor);
    t.editor.snap = (p, o) => {
      if (o) seen.push(o);
      return snap(p, o);
    };
    t.drag(P(0, 0), P(240, 10), { shift: true });
    const thickness = t.app.store.data.settings.exteriorWallThickness;
    expect(seen.at(-1)).toMatchObject({ from: P(0, 0), preferAngle: true, joinDistance: thickness, free: false, angleStep: Math.PI / 4 });
    expect(seen[0]).toMatchObject({ preferAngle: true, joinDistance: thickness });
  });

  it('pulls an end that overshoots another wall by less than the wall thickness back onto it (no stub)', async () => {
    const t = await wallEditor({ zoom: 5 });
    t.drag(P(0, 0), P(100, 0));
    t.drag(P(50, -40), P(50, 5));
    expect(t.walls()).toContain('(50,-40)-(50,0)');
    expect(t.walls().filter((w) => w.includes('(50,5)'))).toEqual([]);
  });
});

describe('a press whose release never came (let go outside the window)', () => {
  it('is dropped by the next press: no wall is drawn from the old press point', async () => {
    const t = await wallEditor();
    t.move(P(0, 0));
    t.down(P(0, 0));
    t.move(P(60, 0));
    t.move(P(120, 0));
    // The release is lost; the next press comes with one button down.
    t.move(P(200, 100), { buttons: 0 });
    t.down(P(200, 100), { buttons: 1 });
    t.up(P(200, 100));
    expect(t.walls()).toEqual([]);
    t.drag(P(0, 200), P(240, 200));
    expect(t.walls()).toEqual(['(0,200)-(240,200)']);
  });

  it('a right drag whose release was lost does not block the next left drag', async () => {
    const t = await wallEditor();
    t.move(P(0, 0), { buttons: 0 });
    t.down(P(0, 0), { button: 2 });
    t.move(P(60, 0), { buttons: 2 });
    t.move(P(120, 0), { buttons: 2 });
    t.drag(P(0, 200), P(240, 200), { buttons: 1 });
    expect(t.walls()).toEqual(['(0,200)-(240,200)']);
  });
});

describe('typed lengths and Enter Coordinates end a drag', () => {
  it('draws the typed length on Enter with the button still down; the release adds nothing', async () => {
    const t = await wallEditor();
    t.move(P(0, 0));
    t.down(P(0, 0));
    t.move(P(50, 0));
    t.move(P(100, 0));
    for (const k of '120') t.key(k);
    t.key('Enter');
    t.move(P(100, 30));
    t.up(P(100, 30));
    expect(t.walls()).toEqual(['(0,0)-(120,0)']);
    t.drag(P(0, 200), P(240, 200));
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(0,200)-(240,200)']);
  });

  it('after Enter Coordinates OK during a drag, the next drag draws only its own wall', async () => {
    const t = await wallEditor();
    (t.app.ui as { dialog: unknown }).dialog = async () => 'ok';
    t.move(P(0, 0));
    t.down(P(0, 0));
    t.move(P(120, 0));
    t.key('Tab');
    t.up(P(120, 0));
    await flush();
    expect(t.walls()).toEqual(['(0,0)-(120,0)']);
    t.drag(P(300, 200), P(400, 200));
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(300,200)-(400,200)']);
  });

  it('draws an exact length however far the plan is zoomed out (typed, or Enter Coordinates; Exterior Wall, Deck Railing)', async () => {
    for (const id of ['wall', 'deck-railing']) {
      // 1/4 px per inch: a click-drawn wall must be 16" (4 px) long, an exact one only 1".
      const typedDrag = await wallEditor({ zoom: 0.25 });
      typedDrag.setTool(id);
      typedDrag.move(P(0, 0));
      typedDrag.down(P(0, 0));
      typedDrag.move(P(100, 0));
      typedDrag.move(P(200, 0));
      for (const k of '12') typedDrag.key(k);
      typedDrag.key('Enter');
      typedDrag.up(P(200, 0));
      expect(typedDrag.walls()).toEqual(['(0,0)-(12,0)']);

      const typed = await wallEditor({ zoom: 0.25 });
      typed.setTool(id);
      typed.click(P(0, 0), { alt: true });
      typed.move(P(200, 0));
      for (const k of '12') typed.key(k);
      typed.key('Enter');
      expect(typed.walls()).toEqual(['(0,0)-(12,0)']);

      const coords = await wallEditor({ zoom: 0.25 });
      coords.setTool(id);
      vi.mocked(enterCoordinates).mockResolvedValueOnce(P(12, 0));
      coords.click(P(0, 0), { alt: true });
      coords.move(P(200, 0));
      coords.key('Tab');
      await flush();
      expect(coords.walls()).toEqual(['(0,0)-(12,0)']);
    }
  });

  it('says so when an exact length is too short for any wall', async () => {
    const t = await wallEditor();
    const toast = vi.fn();
    (t.app.ui as { toast: unknown }).toast = toast;
    t.click(P(0, 0), { alt: true });
    t.move(P(200, 0));
    for (const k of '0.5') t.key(k);
    t.key('Enter');
    expect(t.walls()).toEqual([]);
    expect(toast).toHaveBeenCalledTimes(1);
    // A click on the corner is no exact length: it just ends drawing.
    t.click(P(0, 0));
    expect(toast).toHaveBeenCalledTimes(1);
  });

  it('Cancel in Enter Coordinates draws nothing and ends the drag', async () => {
    const t = await wallEditor();
    (t.app.ui as { dialog: unknown }).dialog = async () => 'cancel';
    t.move(P(0, 0));
    t.down(P(0, 0));
    t.move(P(120, 0));
    t.key('Enter');
    t.up(P(120, 0));
    await flush();
    expect(t.walls()).toEqual([]);
    t.drag(P(300, 200), P(400, 200));
    expect(t.walls()).toEqual(['(300,200)-(400,200)']);
  });
});

describe('selecting with a wall tool (Chief: Selecting Similar Objects)', () => {
  it('a click on a wall selects it, Shift adds, Ctrl toggles, a click on empty space clears; nothing is drawn', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    t.drag(P(0, 120), P(240, 120));
    const [w1, w2] = ids(t).map((id) => `wall:${id}`);
    t.click(P(120, 0));
    expect(t.sel()).toEqual([w1]);
    t.click(P(120, 120), { shift: true });
    expect(t.sel()).toEqual([w1, w2]);
    t.click(P(120, 0), { ctrl: true });
    expect(t.sel()).toEqual([w2]);
    t.click(P(120, 60));
    expect(t.sel()).toEqual([]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(0,120)-(240,120)']);
    expect(t.app.tool).toBe('wall');
  });

  it('a drag that starts on a wall draws (a T), whatever is selected', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    t.click(P(120, 0));
    expect(t.sel()).toHaveLength(1);
    t.drag(P(120, 0), P(120, 120));
    expect(t.walls()).toContain('(120,0)-(120,120)');
  });

  it('a double-click on a wall opens its Specification dialog and draws nothing', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    const [id] = ids(t);
    vi.mocked(openSpecDialog).mockClear();
    t.click(P(120, 0));
    t.click(P(120, 0));
    t.dblclick(P(120, 0));
    expect(openSpecDialog).toHaveBeenCalledWith(t.app, [{ type: 'wall', id }]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
  });

  it('after a right-click selection, the first left click on empty space only deselects; a right click alone keeps the contextual menu', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    const [id] = ids(t);
    const menus: boolean[] = [];
    // The contextual menu selects what was right-clicked unless the tool used the click.
    t.editor.onContextClick = (_e, _client, hit, busy) => {
      menus.push(busy);
      if (!busy && hit) t.app.select(hit);
    };
    t.click(P(120, 0), { button: 2 });
    expect(menus).toEqual([false]);
    expect(t.sel()).toEqual([`wall:${id}`]);
    t.click(P(300, 200));
    expect(t.sel()).toEqual([]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    t.drag(P(300, 200), P(400, 200));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(300,200)-(400,200)']);
  });

  it('after a right-click selection, the first drag on empty space only deselects too; the next drag draws', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    const [id] = ids(t);
    t.editor.onContextClick = (_e, _client, hit, busy) => {
      if (!busy && hit) t.app.select(hit);
    };
    t.click(P(120, 0), { button: 2 });
    expect(t.sel()).toEqual([`wall:${id}`]);
    t.drag(P(300, 200), P(400, 200));
    expect(t.sel()).toEqual([]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    t.drag(P(300, 200), P(400, 200));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(300,200)-(400,200)']);
  });

  it('the release of a drag pressed right after a click opens no Specification dialog (the browser may call the two a double-click)', async () => {
    const t = await wallEditor();
    vi.mocked(openSpecDialog).mockClear();
    t.click(P(0, 0));
    t.drag(P(0, 0), P(240, 0));
    // The browser's dblclick comes at the release, on the end of the new wall.
    t.dblclick(P(240, 0));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    expect(openSpecDialog).not.toHaveBeenCalled();
  });
});

describe('curved wall tools (Chief: Start/End/On Arc)', () => {
  it('draws from a drag and a bending click; a plain click selects a wall and starts nothing', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    const [id] = ids(t);
    t.setTool('curved-wall');
    t.click(P(120, 0));
    expect(t.sel()).toEqual([`wall:${id}`]);
    t.click(P(0, 100));
    expect(t.sel()).toEqual([]);
    t.drag(P(0, 200), P(240, 200));
    t.click(P(120, 260));
    const facets = t.app.store.wallsOn(t.app.levelId).filter((w) => w.curve);
    expect(facets.length).toBeGreaterThan(1);
    expect(Math.min(...facets.flatMap((w) => [w.a.y, w.b.y]))).toBeGreaterThanOrEqual(200);
  });

  it('ends the wall being bent on a floor change (Up One Floor) and on cancel, so none is built from the old floor’s ends', async () => {
    const router = await import('../../core/ui/chief-hotkeys');
    for (const id of ['curved-wall', 'curved-interior-wall', 'curved-foundation-wall', 'curved-half-wall']) {
      const t = await wallEditor();
      t.app.store.commit((d) => {
        d.levels.push({ ...d.levels[0], id: 'L-up', name: 'Floor 2' });
      });
      const floor1 = t.app.levelId;
      // App's onLevelChange (main.ts): its listeners run once setLevel has changed the floor.
      const fns: (() => void)[] = [];
      const set = t.app.setLevel;
      const app = t.app as App & { onLevelChange(fn: () => void): void };
      app.onLevelChange = (fn) => fns.push(fn);
      app.setLevel = (level: string) => {
        const was = t.app.levelId;
        set(level);
        if (t.app.levelId !== was) for (const fn of fns) fn();
      };
      app.runCommand = (cmd: string) => void commands.get(cmd)?.run(t.app);
      router.installChiefHotkeys(t.app);
      t.setTool(id);
      t.drag(P(0, 0), P(240, 0));
      // The bend stage holds no button, so Shift+N goes through.
      router.routeKey(t.app, { key: 'N', code: 'KeyN', shiftKey: true, ctrlKey: false, altKey: false, metaKey: false, repeat: false, isComposing: false, target: null, preventDefault() {}, stopPropagation() {}, getModifierState: () => false } as unknown as KeyboardEvent);
      expect(t.app.levelId).toBe('L-up');
      t.click(P(120, 60));
      expect(t.app.store.wallsOn('L-up')).toEqual([]);
      expect(t.app.store.wallsOn(floor1)).toEqual([]);
      // Cancel (two mouse buttons) ends it too.
      t.drag(P(0, 0), P(240, 0));
      tool(t).cancel!(t.app);
      t.click(P(120, 60));
      expect(t.app.store.wallsOn('L-up')).toEqual([]);
    }
  });

  it('a drag on empty space while a wall is selected only deselects', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    t.setTool('curved-wall');
    t.click(P(120, 0));
    expect(t.sel()).toHaveLength(1);
    t.drag(P(0, 200), P(240, 200));
    t.click(P(120, 260));
    expect(t.sel()).toEqual([]);
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    t.drag(P(0, 200), P(240, 200));
    t.click(P(120, 260));
    expect(t.app.store.wallsOn(t.app.levelId).filter((w) => w.curve).length).toBeGreaterThan(1);
  });
});

describe('continuous drawing (Chief: right-drag, Alt+click, Alt+drag)', () => {
  it('right-drag draws the first wall, then every click adds one from the last corner until Esc', async () => {
    const t = await wallEditor();
    expect(tool(t).rightDrag).toBe(true);
    rightDrag(t, P(0, 0), P(240, 0));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    t.click(P(240, 120));
    // A right click adds one too.
    tool(t).pointerDown?.(t.app, ptr(t, P(120, 240), { button: 2 }));
    tool(t).pointerUp?.(t.app, ptr(t, P(120, 240), { button: 2 }));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,120)', '(240,120)-(120,240)']);
    t.key('Escape');
    t.click(P(500, 500));
    expect(t.walls()).toHaveLength(3);
  });

  it('Alt+drag draws the first wall and goes on from its end', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0), { alt: true });
    t.click(P(240, 120));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,120)']);
  });

  it('Alt+click sets the start point; each click then adds a wall, and a drag ends at its release point', async () => {
    const t = await wallEditor();
    t.click(P(0, 0), { alt: true });
    expect(t.walls()).toEqual([]);
    t.click(P(240, 0));
    t.drag(P(300, 60), P(240, 120));
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,120)']);
  });

  it('a double-click ends it without a stub wall, even where the angle snap moved the corner', async () => {
    const t = await wallEditor();
    vi.mocked(openSpecDialog).mockClear();
    t.click(P(0, 0), { alt: true });
    t.click(P(300, 39));
    t.click(P(300, 39));
    t.dblclick(P(300, 39));
    expect(t.walls()).toEqual(['(0,0)-(303,0)']);
    expect(openSpecDialog).not.toHaveBeenCalledWith(t.app, expect.anything());
    t.click(P(400, 200));
    expect(t.walls()).toEqual(['(0,0)-(303,0)']);
  });

  it('a drag that starts on the last corner adds a wall from it; a click on the corner ends drawing', async () => {
    const t = await wallEditor();
    withClock((later) => {
      rightDrag(t, P(0, 0), P(240, 0));
      later(600);
      t.drag(P(240, 0), P(240, 120));
      expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,120)']);
      later(600);
      t.drag(P(240, 120), P(0, 120));
      expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,120)', '(240,120)-(0,120)']);
      later(600);
      t.click(P(0, 120));
      later(600);
      t.click(P(0, 300));
    });
    expect(t.walls()).toHaveLength(3);
  });

  it('a double-click slower than 500 ms (a longer system double-click time) also ends it without a stub wall', async () => {
    const t = await wallEditor();
    vi.mocked(openSpecDialog).mockClear();
    withClock((later) => {
      t.click(P(0, 0), { alt: true });
      later(1000);
      t.click(P(300, 39));
      later(600);
      t.click(P(300, 39));
      t.dblclick(P(300, 39));
      expect(t.walls()).toEqual(['(0,0)-(303,0)']);
      later(1000);
      t.click(P(400, 200));
    });
    expect(t.walls()).toEqual(['(0,0)-(303,0)']);
    expect(openSpecDialog).not.toHaveBeenCalled();
  });

  it('a slow double-click on the corner that closes the shape selects nothing and opens no dialog', async () => {
    const t = await wallEditor();
    vi.mocked(openSpecDialog).mockClear();
    withClock((later) => {
      rightDrag(t, P(0, 0), P(240, 0));
      for (const p of [P(240, 240), P(0, 240), P(0, 0)]) {
        later(1000);
        t.click(p);
      }
      later(600);
      t.click(P(0, 0));
      t.dblclick(P(0, 0));
    });
    expect(t.walls()).toHaveLength(4);
    expect(t.sel()).toEqual([]);
    expect(openSpecDialog).not.toHaveBeenCalled();
  });

  it('two mouse buttons at once (tool.cancel) end it like Esc', async () => {
    const t = await wallEditor();
    t.click(P(0, 0), { alt: true });
    t.click(P(240, 0));
    tool(t).cancel!(t.app);
    t.click(P(240, 240));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
  });

  it('typed lengths and Enter Coordinates add walls from the last corner and keep going', async () => {
    const t = await wallEditor();
    (t.app.ui as { dialog: unknown }).dialog = async () => 'ok';
    t.click(P(0, 0), { alt: true });
    t.move(P(200, 0));
    for (const k of '120') t.key(k);
    t.key('Enter');
    t.move(P(120, 100));
    t.key('Tab');
    await flush();
    t.click(P(0, 100));
    expect(t.walls()).toEqual(['(0,0)-(120,0)', '(120,0)-(120,100)', '(120,100)-(0,100)']);
  });

  it('starts the next typed length afresh after one too short for a wall (Exterior Wall, Deck Railing)', async () => {
    for (const id of ['wall', 'deck-railing']) {
      const t = await wallEditor();
      t.setTool(id);
      const entries: (string | null)[] = [];
      const setLengthEntry = t.editor.setLengthEntry.bind(t.editor);
      t.editor.setLengthEntry = (text) => {
        entries.push(text);
        setLengthEntry(text);
      };
      t.click(P(0, 0), { alt: true });
      t.move(P(60, 0));
      for (const k of '0.5') t.key(k);
      t.key('Enter');
      expect(t.walls()).toEqual([]);
      expect(entries.at(-1)).toBeNull();
      for (const k of '120') t.key(k);
      t.key('Enter');
      expect(t.walls()).toEqual(['(0,0)-(120,0)']);
    }
  });

  it('takes a space typed inside a length; a lone space is left to Select Objects', async () => {
    const t = await wallEditor();
    t.click(P(0, 0), { alt: true });
    t.move(P(200, 0));
    expect(toolKey(t, ' ')).toBe(false);
    for (const k of "12'") expect(toolKey(t, k)).toBe(true);
    expect(toolKey(t, ' ')).toBe(true);
    toolKey(t, '6');
    toolKey(t, 'Enter');
    expect(t.walls()).toEqual(['(0,0)-(150,0)']);
  });

  it('stops when a wall lands on the chain start or closes a room (Stop When Connected)', async () => {
    const t = await wallEditor();
    rightDrag(t, P(0, 0), P(240, 0));
    t.click(P(240, 240));
    t.click(P(0, 240));
    t.click(P(0, 0));
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(1);
    t.click(P(120, 120));
    expect(t.walls()).toHaveLength(4);
    // An L-shaped partition from the top wall to the right wall closes a second room.
    t.setTool('interior-wall');
    t.click(P(120, 0), { alt: true });
    t.click(P(120, 120));
    t.click(P(240, 120));
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(2);
    const n = t.walls().length;
    t.click(P(200, 200));
    expect(t.walls()).toHaveLength(n);
  });

  it('keeps drawing after a room closes when Stop When Connected is off', async () => {
    const t = await wallEditor();
    t.app.prefs.set('stopWhenConnected', false);
    rightDrag(t, P(0, 0), P(240, 0));
    t.click(P(240, 240));
    t.click(P(0, 240));
    t.click(P(0, 0));
    t.click(P(-120, 0));
    // The wall drawn on from the corner runs on in line with the first one, which becomes part of it (Auto Merge
    // Collinear Walls turns the new wall around to run the same way).
    expect(t.walls()).toHaveLength(4);
    expect(t.walls()).toContain('(-120,0)-(240,0)');
  });

  it('ends when the floor changes, so no wall starts from the old floor’s corner', async () => {
    const t = await wallEditor();
    t.app.store.commit((d) => {
      d.levels.push({ id: 'L-up', name: 'Floor 2', height: 96, floorThickness: 12, kind: 'floor', elevation: 0 });
    });
    t.click(P(0, 0), { alt: true });
    t.click(P(240, 0));
    t.app.setLevel('L-up');
    t.click(P(240, 240));
    expect(t.app.store.wallsOn('L-up')).toEqual([]);
  });

  it('ends when undo removes the corner it would go on from', async () => {
    const t = await wallEditor();
    t.click(P(0, 0), { alt: true });
    t.click(P(240, 0));
    t.app.store.undo();
    t.click(P(240, 240));
    expect(t.walls()).toEqual([]);
  });

  it('works the same for Deck Railing (features/foundations chain tool)', async () => {
    const t = await wallEditor();
    t.setTool('deck-railing');
    t.click(P(0, 0));
    t.drag(P(0, 100), P(200, 100));
    expect(t.walls()).toEqual(['(0,100)-(200,100)']);
    rightDrag(t, P(0, 200), P(200, 200));
    t.click(P(200, 300));
    expect(t.walls()).toEqual(['(0,100)-(200,100)', '(0,200)-(200,200)', '(200,200)-(200,300)']);
    expect(tool(t).rightDrag).toBe(true);
  });
});

describe('the Wall Type of the Exterior and Interior Wall tools (Chief: Exterior and Interior Walls)', () => {
  it('keeps the exterior type on an Exterior Wall tool wall wherever it is drawn, and the interior type on an Interior one', async () => {
    const t = await wallEditor();
    t.drag(P(0, 0), P(240, 0));
    t.drag(P(240, 0), P(240, 240));
    t.drag(P(240, 240), P(0, 240));
    t.drag(P(0, 240), P(0, 0));
    expect(t.app.store.rooms(t.app.levelId)).toHaveLength(1);
    // A wall across the room, between two interior rooms, drawn with the Exterior tool.
    t.drag(P(120, 0), P(120, 240));
    const d = t.app.store.data;
    const across = d.walls.find((w) => w.a.x === 120 && w.b.x === 120)!;
    expect(across.typeId).toBe(defaultType(d, 'exterior')!.id);
    expect(across.thickness).toBe(d.settings.exteriorWallThickness);
    t.setTool('interior-wall');
    t.drag(P(0, 120), P(120, 120));
    const inner = d.walls.find((w) => w.a.y === 120 && w.b.y === 120)!;
    expect(inner.typeId).toBe(defaultType(d, 'interior')!.id);
  });

  it('applies to the Rectangular Room, Curved and Pony Wall tools too', async () => {
    const t = await wallEditor();
    const walls = (): Wall[] => t.app.store.wallsOn(t.app.levelId);
    t.setTool('room-rect');
    t.drag(P(0, 0), P(240, 240));
    expect(walls().map((w) => w.typeAuto)).toEqual(['exterior', 'exterior', 'exterior', 'exterior']);
    t.setTool('curved-interior-wall');
    t.drag(P(360, 0), P(360, 240));
    t.click(P(420, 120));
    const facets = walls().filter((w) => w.curve);
    expect(facets.length).toBeGreaterThan(1);
    expect(new Set(facets.map((w) => w.typeAuto))).toEqual(new Set(['interior']));
    t.setTool('pony-wall');
    t.drag(P(0, 400), P(240, 400));
    expect(walls().find((w) => w.pony)?.typeAuto).toBe('exterior');
  });

  it('gives a wall drawn at a thickness typed for the tool a type of its own, at that thickness', async () => {
    const t = await wallEditor();
    const { exteriorSettings } = await import('./common');
    exteriorSettings.thickness = 10;
    try {
      t.drag(P(0, 0), P(240, 0));
    } finally {
      exteriorSettings.thickness = null;
    }
    const [w] = t.app.store.wallsOn(t.app.levelId);
    expect(w.thickness).toBe(10);
    expect(w.typeAuto).toBeUndefined();
  });
});

describe('drawing along a wall that is already there', () => {
  it('a wall drawn over a Room Divider replaces the divider there', () => {
    const d = emptyPlan();
    const L = d.levels[0].id;
    addWallPieces(d, L, P(-120, 0), P(360, 0), 2, 96, { kind: 'divider' });
    const added = addWallPieces(d, L, P(0, 0), P(240, 0), 6, 96);
    expect(added).toHaveLength(1);
    const lines = d.walls.map((w) => `${w.kind ?? 'wall'} (${w.a.x},${w.a.y})-(${w.b.x},${w.b.y})`).sort();
    expect(lines).toEqual(['divider (-120,0)-(0,0)', 'divider (240,0)-(360,0)', 'wall (0,0)-(240,0)']);
  });

  it('a divider drawn over a wall adds nothing (the wall already divides the rooms)', () => {
    const d = emptyPlan();
    const L = d.levels[0].id;
    addWallPieces(d, L, P(0, 0), P(240, 0), 6, 96);
    expect(addWallPieces(d, L, P(0, 0), P(240, 0), 2, 96, { kind: 'divider' })).toEqual([]);
  });

  it('knows when the walls there already cover a stretch (coveredAlong)', () => {
    const d = emptyPlan();
    const L = d.levels[0].id;
    addWallPieces(d, L, P(0, 0), P(100, 0), 6, 96);
    addWallPieces(d, L, P(100, 0), P(240, 0), 6, 96);
    addWallPieces(d, L, P(300, 0), P(400, 0), 2, 96, { kind: 'divider' });
    expect(coveredAlong(d.walls, P(240, 0), P(20, 0), 'wall')).toBe(true);
    expect(coveredAlong(d.walls, P(20, 0), P(260, 0), 'wall')).toBe(false);
    expect(coveredAlong(d.walls, P(20, 1), P(200, 1), 'wall')).toBe(false);
    // A Room Divider gives way to another kind of wall, not to another divider.
    expect(coveredAlong(d.walls, P(320, 0), P(380, 0), 'wall')).toBe(false);
    expect(coveredAlong(d.walls, P(320, 0), P(380, 0), 'divider')).toBe(true);
  });

  it('draws an Exterior Wall over a Room Divider with the tool', async () => {
    const t = await wallEditor();
    t.setTool('divider');
    t.drag(P(0, 0), P(240, 0));
    t.setTool('wall');
    t.drag(P(0, 0), P(240, 0));
    expect(t.app.store.wallsOn(t.app.levelId).map((w) => w.kind ?? 'wall')).toEqual(['wall']);
  });

  it('says so when nothing was drawn because a wall already runs there', async () => {
    const t = await wallEditor();
    const toast = vi.fn();
    (t.app.ui as { toast: unknown }).toast = toast;
    t.drag(P(0, 0), P(240, 0));
    expect(toast).not.toHaveBeenCalled();
    t.setTool('divider');
    t.drag(P(0, 0), P(240, 0));
    expect(t.walls()).toEqual(['(0,0)-(240,0)']);
    expect(toast).toHaveBeenCalledTimes(1);
  });

  it('leaves the wall already there whole when nothing is drawn along part of it (no hidden breaks, no undo step)', async () => {
    for (const [id, o] of [
      ['divider', {}],
      ['wall', {}],
      ['wall', { alt: true }],
    ] as const) {
      const t = await wallEditor();
      const toast = vi.fn();
      (t.app.ui as { toast: unknown }).toast = toast;
      t.drag(P(0, 0), P(240, 0));
      t.key('Escape');
      const rev = t.app.store.revision;
      const steps = t.app.store.history().undo.length;
      t.setTool(id);
      t.drag(P(60, 0), P(180, 0), o);
      expect(t.walls()).toEqual(['(0,0)-(240,0)']);
      expect(t.app.store.revision).toBe(rev);
      expect(t.app.store.history().undo.length).toBe(steps);
      expect(toast).toHaveBeenCalledTimes(1);
    }
  });

  it('goes on from the end of a stretch traced along a wall while drawing continuously (click, typed length, Alt-drag, right-drag)', async () => {
    const traces: [string, (t: TestEditor) => void][] = [
      ['clicks', (t) => {
        t.click(P(0, 0), { alt: true });
        t.click(P(240, 0));
      }],
      ['typed length', (t) => {
        t.click(P(0, 0), { alt: true });
        t.move(P(200, 0));
        for (const k of '240') t.key(k);
        t.key('Enter');
      }],
      ['Alt-drag', (t) => t.drag(P(0, 0), P(240, 0), { alt: true })],
      ['right-drag', (t) => rightDrag(t, P(0, 0), P(240, 0))],
    ];
    for (const [, trace] of traces) {
      const t = await wallEditor();
      (t.app.ui as { toast: unknown }).toast = vi.fn();
      t.drag(P(0, 0), P(240, 0));
      t.key('Escape');
      t.setTool('wall');
      const steps = t.app.store.history().undo.length;
      trace(t);
      expect(t.app.store.history().undo.length).toBe(steps);
      t.click(P(240, 240));
      expect(t.walls().sort()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,240)']);
    }
    // Part of the way along: the next wall tees into the wall there, which stays whole.
    const t = await wallEditor();
    (t.app.ui as { toast: unknown }).toast = vi.fn();
    t.drag(P(0, 0), P(240, 0));
    t.key('Escape');
    t.setTool('wall');
    t.click(P(0, 0), { alt: true });
    t.click(P(120, 0));
    t.click(P(120, 240));
    expect(t.walls().sort()).toEqual(['(0,0)-(240,0)', '(120,0)-(120,240)']);
    // A corner on a wall's middle after walls were drawn: another edit meanwhile does not end drawing there.
    t.key('Escape');
    t.setTool('wall');
    t.click(P(360, -120), { alt: true });
    t.click(P(240, 0));
    t.click(P(180, 0));
    t.app.store.commit((d) => {
      addWallPieces(d, t.app.levelId, P(0, 600), P(240, 600), 6, 96);
    });
    t.click(P(180, 240));
    expect(t.walls()).toContain('(180,0)-(180,240)');
  });

  it('ends continuous drawing when the stretch traced along walls comes back to its first corner (Stop When Connected)', async () => {
    const t = await wallEditor();
    (t.app.ui as { toast: unknown }).toast = vi.fn();
    t.setTool('room-rect');
    t.drag(P(0, 0), P(240, 240));
    t.setTool('wall');
    const before = t.walls().sort();
    t.click(P(0, 0), { alt: true });
    for (const p of [P(240, 0), P(240, 240), P(0, 240), P(0, 0)]) t.click(p);
    t.click(P(120, 120));
    expect(t.walls().sort()).toEqual(before);
  });
});
