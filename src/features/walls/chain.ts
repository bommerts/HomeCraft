// The drawing engine shared by every straight wall tool (exterior, interior,
// foundation, pony, glass, half-wall, room divider, slab footing; and the
// Foundation Wall and Deck Railing of features/foundations). They draw like
// Chief's [M Creating Objects > Clicking and Dragging, Creating Walls]:
//  - click and drag draws one wall from the press to the release point; the
//    tool stays active for the next one;
//  - a plain click draws nothing: it selects the wall under the pointer
//    (Shift adds, Ctrl toggles) or clears the selection, and a double-click
//    on a wall opens its Specification dialog [M Selecting Objects]; while
//    something is selected, the first press in empty space only deselects;
//  - right-drag, Alt+drag or Alt+click starts continuous drawing: each click
//    (or drag, even one from the last corner) then adds a wall from the last
//    corner, until Esc, a double-click or a click on the last corner, two
//    mouse buttons, another tool or floor, or a wall that closes a shape
//    (Preferences > Behaviors > Stop When Connected);
//  - while drawing, type a length and press Enter, or press Tab (or Enter
//    with nothing typed) for Chief's Enter Coordinates dialog; either ends a
//    drag.
// The Status Bar shows the length and angle of the wall being drawn.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import type { PlanEditor } from '../../core/editor2d';
import { add, closestOnSegment, cross, dist, dot, norm, perp, samePoint, scale, sub, v, type Vec2 } from '../../core/geometry';
import { addWallPieces, type Wall } from '../../core/model';
import type { EntityRef, Field, PropSection, Tool, ToolPointer } from '../../core/registry';
import { openSpecDialog } from '../../core/ui/spec-dialog';
import { formatLength, parseLength } from '../../core/units';
import { DRAG_PX, kindOptions, lengthDimension, minWallLength, PREVIEW, toolWallType, wallHeight, wallSnapOptions, wallThickness, type NewWallSettings } from './common';
import { enterCoordinates, screenAngle } from './coords';

export interface ChainToolOptions {
  id: string;
  label: string;
  key?: string;
  order: number;
  /** Wall kind drawn (null: the kind chosen in the tool's settings). */
  kind: string | null;
  settings: NewWallSettings;
  icon: string;
  menu: string;
  description?: string;
  /** "a wall", "a pony wall"... for the status bar. */
  noun?: string;
  /** Extra data for every wall drawn (pony preset, rail style, wall type...). */
  extra?: (app: App) => Partial<Wall>;
  /** Title of the tool's settings section (shown while nothing is selected). */
  propsTitle?: string;
  /** More settings for the tool's section. */
  moreFields?: (app: App) => Field[];
  /** Preview as a dashed line (invisible walls). */
  dashed?: boolean;
  /** Defaults that come from the plan (e.g. Foundation Defaults) instead of the kind, until a value is typed for the tool. */
  defaults?: (app: App) => { thickness?: number; height?: number };
  /** Names of the tool's Thickness and Height settings (e.g. a slab footing's Width and Depth). */
  sizeLabels?: { thickness: string; height: string };
}

/** Thickness and height the tool draws with: typed for the tool, else its plan defaults, else the kind's / floor's. */
export function toolSizes(app: App, kind: string, set: NewWallSettings, defaults?: (app: App) => { thickness?: number; height?: number }): { thickness: number; height: number } {
  const def = defaults?.(app) ?? {};
  return {
    thickness: set.thickness ?? def.thickness ?? wallThickness(app, kind, set),
    height: set.height ?? def.height ?? wallHeight(app, kind, set),
  };
}

/** Settings fields of a wall tool (its idle properties). */
export function newWallFields(
  app: App,
  kindFixed: string | null,
  set: NewWallSettings,
  title: string,
  more: Field[] = [],
  defaults?: (app: App) => { thickness?: number; height?: number },
  labels: { thickness: string; height: string } = { thickness: 'Thickness', height: 'Height' },
): PropSection[] {
  const kind = kindFixed ?? set.kind;
  const sizes = toolSizes(app, kind, set, defaults);
  const fields: Field[] = [];
  fields.push({
    kind: 'length',
    label: labels.thickness,
    value: sizes.thickness,
    min: 0.5,
    set: (t) => {
      set.thickness = t;
    },
  });
  fields.push({
    kind: 'length',
    label: labels.height,
    value: sizes.height,
    // A footing's depth can be shallow; a wall is at least 6" high.
    min: labels.height === 'Height' ? 6 : 1,
    set: (h) => {
      set.height = h;
    },
  });
  if (!kindFixed) {
    fields.push({
      kind: 'select',
      label: 'Kind',
      value: set.kind,
      options: kindOptions(),
      set: (k) => {
        set.kind = k;
        // A different kind starts from its own defaults.
        set.thickness = null;
        set.height = null;
        app.ui.refreshPanels();
      },
    });
  }
  fields.push(...more);
  fields.push({
    kind: 'button',
    label: 'Use plan defaults',
    run: () => {
      set.thickness = null;
      set.height = null;
      app.ui.refreshPanels();
    },
  });
  return [{ title, fields }];
}

/** A tool with the members core/registry gives drawing tools: right-button drags draw, two mouse buttons pressed together cancel. */
export type DrawingTool = Tool & { rightDrag?: boolean; cancel?(app: App): void };

/** What the drawing engine needs from a straight wall tool. */
export interface WallChainSpec {
  /** The tool's id. */
  id: string;
  /** "a wall", "a pony wall"... for the status bar. */
  noun: string;
  /** Thickness and height of the next wall. */
  sizes(app: App): { thickness: number; height: number };
  /** Fields of every wall drawn (kind, wall type, pony...). */
  extra(app: App): Partial<Wall>;
  /** Draw the wall being drawn, from a to b. */
  preview(app: App, d: DrawingBuilder, a: Vec2, b: Vec2, thickness: number): void;
  /** After each wall is added (outside the commit), with the ids of its pieces. */
  added?(app: App, ids: string[]): void;
}

/** The handlers wallChain gives a tool. */
export type WallChainHandlers = Required<Pick<DrawingTool, 'hint' | 'activate' | 'deactivate' | 'pointerDown' | 'pointerMove' | 'pointerUp' | 'doubleClick' | 'keyDown' | 'overlay' | 'cancel'>> & {
  rightDrag: boolean;
};

/** Two presses this close (canvas px) and this quick (ms) are a double-click. */
const DBL_PX = 4;
const DBL_MS = 500;

const round3 = (x: number): number => Math.round(x * 1000) / 1000;

/** "Length 13' 6", Angle 180°": the Status Bar while a wall is drawn (Chief: angles counter-clockwise from east). */
export function lengthAngle(a: Vec2, b: Vec2): string {
  const deg = Math.round(screenAngle(a, b) * 100) / 100;
  return `Length ${formatLength(dist(a, b))}, Angle ${deg % 360}°`;
}

/**
 * Chief joins a wall end that overshoots another wall by less than the
 * larger of the two thicknesses onto that wall [M Connecting Walls > Wall
 * Snapping]: `end` is pulled back to the last wall the wall from `a` crosses
 * when what is left beyond it is that short, so no stub sticks through. An
 * end that is on a wall already stays.
 */
export function trimOvershoot(walls: readonly Wall[], a: Vec2, end: Vec2, thickness: number): Vec2 {
  if (walls.some((w) => closestOnSegment(end, w.a, w.b).d < 0.5)) return end;
  const d = sub(end, a);
  let best: Vec2 | null = null;
  let left = Infinity;
  for (const w of walls) {
    const e = sub(w.b, w.a);
    const den = cross(d, e);
    if (Math.abs(den) < 1e-9) continue;
    // a + t*d = w.a + s*e, strictly inside both segments.
    const t = cross(sub(w.a, a), e) / den;
    const s = cross(sub(w.a, a), d) / den;
    if (t <= 0 || t >= 1 || s <= 0 || s >= 1) continue;
    const x = add(a, scale(d, t));
    const beyond = dist(x, end);
    if (beyond < Math.max(thickness, w.thickness, 1) && beyond < left) {
      best = x;
      left = beyond;
    }
  }
  return best ? v(round3(best.x), round3(best.y)) : end;
}

/** How near a wall's line (in) its ends must be to run along it (addWallPieces' tolerance). */
const ON_LINE = 0.5;

/**
 * Does a wall that is there already run along the whole of a-b? A wall of
 * kind `kind` drawn there would then add nothing: addWallPieces never
 * duplicates a stretch, and only a Room Divider gives way to a wall of
 * another kind drawn along it.
 */
export function coveredAlong(walls: readonly Wall[], a: Vec2, b: Vec2, kind: string): boolean {
  const L = dist(a, b);
  if (L < 1) return false;
  const u = scale(sub(b, a), 1 / L);
  const n = perp(u);
  const spans: [number, number][] = [];
  for (const w of walls) {
    if (Math.abs(dot(sub(w.a, a), n)) >= ON_LINE || Math.abs(dot(sub(w.b, a), n)) >= ON_LINE) continue;
    if (w.kind === 'divider' && kind !== 'divider') continue;
    const ta = dot(sub(w.a, a), u);
    const tb = dot(sub(w.b, a), u);
    const lo = Math.max(0, Math.min(ta, tb));
    const hi = Math.min(L, Math.max(ta, tb));
    if (hi - lo > 1) spans.push([lo, hi]);
  }
  spans.sort((p, q) => p[0] - q[0]);
  let reach = 0;
  for (const [lo, hi] of spans) {
    if (lo > reach + ON_LINE) return false;
    reach = Math.max(reach, hi);
  }
  return reach >= L - ON_LINE;
}

type Picking = { pickAt?(p: Vec2, filter?: (ref: EntityRef) => boolean): EntityRef | null };

/** The wall a click at p selects (the editor's pickAt: Snap Distance and Select Objects' priorities); undefined where the editor cannot pick. */
function wallAt(app: App, p: Vec2): EntityRef | null | undefined {
  const ed = app.editor as PlanEditor & Picking;
  return ed.pickAt ? ed.pickAt(p, (r) => r.type === 'wall') : undefined;
}

const sameRef = (a: EntityRef, b: EntityRef): boolean => a.type === b.type && a.id === b.id;

/** A plain click with a wall tool selects walls only (Chief: Selecting Similar Objects): Shift adds, Ctrl toggles; on empty space it clears the selection. */
export function selectWallClick(app: App, e: ToolPointer): void {
  const hit = wallAt(app, e.p);
  if (hit === undefined) return;
  const sel = app.selection;
  if (!hit) {
    if (!e.shift && !e.ctrl) app.select(null);
    return;
  }
  const has = sel.some((r) => sameRef(r, hit));
  if (e.ctrl) app.select(has ? sel.filter((r) => !sameRef(r, hit)) : [...sel, hit]);
  else if (e.shift) app.select(has ? sel : [...sel, hit]);
  else app.select(hit);
}

/**
 * Chief: while something is selected (by a right-click, or a click on a
 * wall), the first left press with a drawing tool in empty space only clears
 * the selection; the tool is not used until the next press [M Selecting
 * Objects > Right-Clicking]. True when the press at e did that. A press on a
 * wall still draws (a T).
 */
export function deselectOnly(app: App, e: ToolPointer): boolean {
  if (e.button !== 0 || !app.selection.length || wallAt(app, e.p) !== null) return false;
  app.select(null);
  return true;
}

/** Preferences > Behaviors > Continuous Drawing Behavior > Stop When Connected (default on). */
const stopWhenConnected = (app: App): boolean => app.prefs.get('stopWhenConnected') !== false;

/** The pointer, key and overlay handlers of a straight wall tool (see the top of this file). */
export function wallChain(spec: WallChainSpec): WallChainHandlers {
  const st = {
    /** The corner the wall being drawn starts at: the press point of a drag, or the last corner while drawing continuously. */
    from: null as Vec2 | null,
    /** First corner of continuous drawing (a wall ending there closes the shape). */
    chainStart: null as Vec2 | null,
    /** Continuous drawing is on: each click adds a wall from `from`. */
    continuous: false,
    /** Walls added by continuous drawing. */
    drawn: 0,
    /** The floor drawing started on. */
    levelId: '',
    /** The snapped pointer. */
    snap: null as Vec2 | null,
    typed: '',
    /**
     * The button held: where it went down, whether the gesture draws
     * continuously (right button or Alt), and whether it went down on the
     * corner continuous drawing goes on from (a click there ends drawing).
     */
    press: null as { screen: Vec2; button: number; continuous: boolean; onCorner: boolean } | null,
    /**
     * The latest press, to tell the second press of a double-click: whether
     * continuous drawing was on, whether it came where the press before it
     * did while drawing (`near`), and the selection it found.
     */
    prev: null as { screen: Vec2; time: number; drawing: boolean; near: boolean; selection: EntityRef[] } | null,
    /** The store revision right after the wall the latest press added, if it added one. */
    placed: null as number | null,
    /** The rest of a double-click that ended drawing is ignored (its release and its dblclick). */
    swallowUp: false,
    swallowDbl: false,
    /** The Enter Coordinates dialog is open. */
    asking: false,
  };
  let watchedStore: unknown = null;
  let watchedApp: unknown = null;
  const showTyped = (app: App): void => app.editor.setLengthEntry(st.typed ? `Length: ${st.typed}` : null);
  /** End whatever is being drawn (the walls added stay). */
  const finish = (app: App): void => {
    st.from = null;
    st.chainStart = null;
    st.continuous = false;
    st.drawn = 0;
    st.typed = '';
    st.press = null;
    showTyped(app);
    app.editor.updateStatus();
  };
  const drawing = (): boolean => st.continuous || (!!st.press && !!st.from);
  const beginContinuous = (from: Vec2): void => {
    st.continuous = true;
    st.chainStart = from;
    st.drawn = 0;
  };
  const snapPoint = (app: App, e: ToolPointer, from: Vec2 | null): Vec2 => e.snap(wallSnapOptions(e, from, spec.sizes(app).thickness)).point;
  /** Drawing ends on another floor: no wall starts from a corner on the floor left behind. */
  const checkLevel = (app: App): void => {
    if (st.from && st.levelId !== app.levelId) finish(app);
  };
  /**
   * Add a wall from `from` to `end`. In continuous drawing the next wall
   * starts at its end unless it closed a shape; otherwise the gesture is over.
   * `exact`: the end was typed (a length, or Enter Coordinates), not clicked.
   */
  const placeWall = (app: App, end: Vec2, exact = false): void => {
    const from0 = st.from;
    if (!from0) return;
    const { thickness: t, height: h } = spec.sizes(app);
    const walls = app.store.wallsOn(app.levelId);
    const first = !st.continuous || st.drawn === 0;
    const from = first ? trimOvershoot(walls, end, from0, t) : from0;
    const to = trimOvershoot(walls, from, end, t);
    // A clicked wall shorter than this is two clicks at the same spot, never
    // a wall (Chief); a typed length is meant however short or far zoomed out.
    if (dist(to, from) < (exact ? 1 : minWallLength(app, t))) {
      st.typed = '';
      showTyped(app);
      if (exact) app.ui.toast('No wall was drawn: the length is too short.');
      if (!st.continuous) finish(app);
      return;
    }
    const extra = spec.extra(app);
    if (st.chainStart && samePoint(st.chainStart, from0)) st.chainStart = from;
    if (coveredAlong(walls, from, to, extra.kind ?? 'wall')) {
      // Nothing to add, so nothing changes: no break is left in the wall that
      // is there. Continuous drawing goes on from the end as if the wall had
      // been drawn (the next wall makes the corner or T there).
      app.ui.toast('No wall was drawn: another wall already runs along there.');
      st.typed = '';
      showTyped(app);
      if (!st.continuous || (!!st.chainStart && samePoint(to, st.chainStart) && stopWhenConnected(app))) finish(app);
      else st.from = to;
      return;
    }
    const rooms = st.continuous ? app.store.rooms(app.levelId).length : 0;
    const rev = app.store.revision;
    let ids: string[] = [];
    app.store.commit((d) => {
      ids = addWallPieces(d, app.levelId, from, to, t, h, extra).map((w) => w.id);
    });
    // A new wall that continues a collinear wall of one specification became part of it (Auto Merge Collinear Walls).
    ids = [...new Set(ids.map((id) => app.store.wallMergedInto(id) ?? id))];
    if (app.store.revision !== rev) st.placed = app.store.revision;
    spec.added?.(app, ids);
    if (!ids.some((id) => app.store.wall(id))) app.ui.toast('No wall was drawn: another wall already runs along there.');
    // Chief moves the selection to the new wall: none stays behind it.
    if (app.selection.length) app.select(null);
    st.typed = '';
    showTyped(app);
    if (!st.continuous) {
      finish(app);
      return;
    }
    st.drawn += 1;
    const closed = (!!st.chainStart && samePoint(to, st.chainStart)) || app.store.rooms(app.levelId).length > rooms;
    if (closed && stopWhenConnected(app)) finish(app);
    else st.from = to;
  };
  /** Tab / Enter while drawing: Chief's Enter Coordinates dialog for the wall's end. OK draws it; a drag ends with the dialog, continuous drawing goes on. */
  const askCoordinates = (app: App): void => {
    const from = st.from;
    if (!from || st.asking) return;
    const continuous = st.continuous || !!st.press?.continuous;
    // The release (with the dialog open) adds nothing.
    st.press = null;
    st.asking = true;
    const current = st.snap && dist(st.snap, from) > 0.5 ? st.snap : add(from, v(120, 0));
    void enterCoordinates(app, from, current).then((end) => {
      st.asking = false;
      if (app.tool !== spec.id || !st.from || !samePoint(st.from, from)) return;
      if (end) {
        if (continuous && !st.continuous) beginContinuous(from);
        placeWall(app, end, true);
        if (st.from) st.snap = { ...end };
      } else if (!st.continuous) finish(app);
      app.editor.requestDraw();
    });
  };
  /** A typed length + Enter: a wall that long toward the pointer. With the button still down it ends the drag (the release adds nothing). */
  const placeTyped = (app: App, length: number): void => {
    const from = st.from;
    if (!from) return;
    let dir = norm(sub(st.snap ?? app.editor.mouse, from));
    if (dir.x === 0 && dir.y === 0) dir = v(1, 0);
    if (st.press?.continuous && !st.continuous) beginContinuous(from);
    st.press = null;
    placeWall(app, add(from, scale(dir, length)), true);
  };
  return {
    rightDrag: true,
    hint: () => {
      const a = st.from;
      const b = st.snap;
      if (a && b && dist(a, b) >= 0.5) return lengthAngle(a, b);
      return st.continuous
        ? 'Click at the next corner, type a length and press Enter, or press Tab to enter coordinates. Double-click or Esc finishes.'
        : `Click and drag to draw ${spec.noun}; right-drag or Alt+drag to draw continuously. Click a wall to select it. Shift: 45°/90° only; Ctrl: any angle.`;
    },
    activate(app) {
      finish(app);
      if (watchedStore !== app.store) {
        watchedStore = app.store;
        // Undo/redo (or any other edit) can remove the wall drawing goes on
        // from: end it instead of continuing from a corner that no longer
        // exists. (The corner can be on a wall's middle: after a stretch
        // traced along that wall, or where the last wall drawn went on in
        // line and merged with the one before it, Auto Merge Collinear Walls.)
        app.store.onChange(() => {
          const from = st.from;
          if (app.tool !== spec.id || !st.continuous || !from || st.drawn === 0) return;
          if (!app.store.wallsOn(app.levelId).some((w) => closestOnSegment(from, w.a, w.b).d < ON_LINE)) finish(app);
        });
      }
      if (watchedApp !== app) {
        watchedApp = app;
        (app as App & { onLevelChange?(fn: () => void): void }).onLevelChange?.(() => {
          if (app.tool === spec.id) checkLevel(app);
        });
      }
    },
    deactivate: (app) => finish(app),
    cancel: (app) => finish(app),
    pointerDown(app, e) {
      if (e.button !== 0 && e.button !== 2) return;
      if (st.press) {
        // The press before this one was let go where its release never came
        // (outside the window): drop it, so nothing is drawn from its point
        // and its button no longer holds up this gesture.
        st.press = null;
        if (!st.continuous) st.from = null;
      }
      checkLevel(app);
      const now = Date.now();
      const prev = st.prev;
      const near = !!prev?.drawing && Math.hypot(e.screen.x - prev.screen.x, e.screen.y - prev.screen.y) < DBL_PX;
      st.prev = { screen: e.screen, time: now, drawing: st.continuous, near, selection: [...app.selection] };
      st.placed = null;
      st.swallowUp = false;
      st.swallowDbl = false;
      // The second press of a double-click ends continuous drawing there
      // instead of making a stub wall (doubleClick takes back what the second
      // press of a slower one did).
      if (near && !!prev && now - prev.time < DBL_MS) {
        finish(app);
        st.swallowUp = true;
        st.swallowDbl = true;
        return;
      }
      if (!st.continuous && deselectOnly(app, e)) {
        st.swallowUp = true;
        return;
      }
      if (!st.continuous) {
        st.from = snapPoint(app, e, null);
        st.levelId = app.levelId;
      }
      st.snap = st.continuous ? snapPoint(app, e, st.from) : st.from;
      // A press that snaps onto the last corner: a click there ends drawing, a drag draws from it (pointerUp).
      const onCorner = st.continuous && !!st.from && !!st.snap && samePoint(st.snap, st.from);
      st.press = { screen: e.screen, button: e.button, continuous: st.continuous || e.button === 2 || e.alt, onCorner };
    },
    pointerMove(app, e) {
      checkLevel(app);
      st.snap = snapPoint(app, e, st.from);
    },
    // Chief: click and drag a wall to its length; releasing creates it [M p.195, p.374].
    pointerUp(app, e) {
      const press = st.press;
      // Another button's release belongs to no gesture of ours (the editor cancels two-button chords).
      if (press && e.button !== press.button) return;
      st.press = null;
      if (st.swallowUp) {
        st.swallowUp = false;
        return;
      }
      checkLevel(app);
      if (!press || !st.from) return;
      const end = snapPoint(app, e, st.from);
      st.snap = end;
      const dragged = Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) > DRAG_PX;
      // Continuous drawing: a click, or the end of a drag, adds a wall from the last corner.
      if (st.continuous) {
        if (press.onCorner && !dragged) {
          // A click on the corner just placed (the second click of a double-click) ends drawing there: no stub wall.
          finish(app);
          st.swallowDbl = true;
          return;
        }
        placeWall(app, end);
        return;
      }
      if (dragged) {
        // A drag: one wall; with the right button or Alt, continuous drawing goes on from its end.
        if (press.continuous) beginContinuous(st.from);
        placeWall(app, end);
        return;
      }
      if (press.continuous && press.button === 0) {
        // Alt+click: the start point; each click now adds a wall (no selection stays behind the drawing).
        beginContinuous(st.from);
        if (app.selection.length) app.select(null);
        app.editor.updateStatus();
        return;
      }
      // A plain click draws nothing (a right click is the contextual menu's).
      finish(app);
      if (press.button === 0) selectWallClick(app, e);
    },
    doubleClick(app, e) {
      const placed = st.placed;
      st.placed = null;
      if (st.swallowDbl) {
        st.swallowDbl = false;
        return;
      }
      const press = st.prev;
      if (press?.near) {
        // A double-click slower than DBL_MS (the system's double-click time
        // can be longer) still ends continuous drawing at its first click:
        // what its second press did is taken back (the stub wall it added,
        // while that is still the last change, and the wall it selected).
        if (placed === app.store.revision) app.store.undo();
        app.select(press.selection);
        finish(app);
        return;
      }
      if (drawing()) {
        finish(app);
        return;
      }
      // The release of a drag pressed within the double-click time of a click: it drew, it opens nothing.
      if (placed !== null || (press && Math.hypot(e.screen.x - press.screen.x, e.screen.y - press.screen.y) > DRAG_PX)) return;
      // Chief: double-clicking an object with its tool opens its Specification dialog.
      const hit = wallAt(app, e.p);
      if (!hit) return;
      app.select(hit);
      openSpecDialog(app, [hit]);
    },
    keyDown(app, e) {
      checkLevel(app);
      if (!drawing()) return false;
      if (e.ctrlKey || e.metaKey || e.altKey) return false;
      if (e.key === 'Tab') {
        e.preventDefault();
        askCoordinates(app);
        return true;
      }
      // A space inside a length (12' 6) is typed; a lone space stays Select Objects.
      if (/^[0-9.'"/ \-mcMC]$/.test(e.key) && !(e.key === ' ' && st.typed === '') && !(/[mcMC]/.test(e.key) && st.typed === '')) {
        st.typed += e.key;
        showTyped(app);
        return true;
      }
      if (e.key === 'Backspace' || e.key === 'Delete') {
        // Swallowed while drawing so an extra press never deletes anything else.
        if (st.typed) {
          st.typed = st.typed.slice(0, -1);
          showTyped(app);
        }
        return true;
      }
      if (e.key === 'Enter') {
        if (!st.typed.trim()) {
          // Chief: Enter (or Tab) while drawing opens Enter Coordinates.
          askCoordinates(app);
          return true;
        }
        // The length is used up whether or not it makes a wall: the next one starts afresh.
        const L = parseLength(st.typed);
        st.typed = '';
        showTyped(app);
        if (L !== null && L > 0) placeTyped(app, L);
        return true;
      }
      if (e.key === 'Escape') {
        finish(app);
        return true;
      }
      return false;
    },
    overlay(app, d) {
      const a = st.from;
      const b = st.snap;
      if (!a || !b || dist(a, b) < 0.5) return;
      const t = spec.sizes(app).thickness;
      spec.preview(app, d, a, b, t);
      lengthDimension(app, d, a, b, t);
    },
  };
}

/** A straight wall tool (walls, interior walls, room dividers and the other straight wall tools). */
export function chainTool(opts: ChainToolOptions): DrawingTool {
  const kindOf = (): string => opts.kind ?? opts.settings.kind;
  const chain = wallChain({
    id: opts.id,
    noun: opts.noun ?? (opts.settings.interior ? 'an interior wall' : 'a wall'),
    sizes: (app) => toolSizes(app, kindOf(), opts.settings, opts.defaults),
    extra: (app) => {
      const kind = kindOf();
      return { ...(kind === 'wall' ? {} : { kind }), ...toolWallType(opts.settings, kind), ...(opts.extra?.(app) ?? {}) };
    },
    preview(_app, d, a, b, t) {
      if (opts.dashed || kindOf() === 'divider') d.line(a, b, { color: PREVIEW, width: 1.5, dash: [6, 4] });
      else {
        const n = scale(perp(norm(sub(b, a))), t / 2);
        d.polygon([add(a, n), add(b, n), sub(b, n), sub(a, n)], {
          fill: 'rgba(47,125,225,0.35)',
          stroke: { color: PREVIEW, width: 1 },
        });
      }
    },
  });
  return {
    id: opts.id,
    label: opts.label,
    group: 'walls',
    menu: opts.menu,
    key: opts.key,
    order: opts.order,
    icon: opts.icon,
    description: opts.description,
    ...chain,
    idleProps: (app) =>
      newWallFields(
        app,
        opts.kind,
        opts.settings,
        opts.propsTitle ?? (opts.kind === 'divider' ? 'New room dividers' : opts.settings.interior ? 'New interior walls' : 'New walls'),
        opts.moreFields?.(app) ?? [],
        opts.defaults,
        opts.sizeLabels,
      ),
  };
}
