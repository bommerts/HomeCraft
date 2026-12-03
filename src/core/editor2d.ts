// The 2D plan editor: canvas viewport (zoom/pan), the display list built by
// registered drawers, tools (from the registry), snapping, selection with
// handles and marquee, keyboard editing (delete, nudge, rotate, copy/paste)
// and the walk-through camera marker. All plan content is drawn through the
// display list; only UI decorations (grid, handles, snap marks) are painted
// directly.

import type { App } from './app';
import { DrawingBuilder, primBounds, type EntityRef, type Prim } from './drawing';
import { add, closestOnSegment, cross, dist, dot, lineIntersect, samePoint, sub, v, type Vec2 } from './geometry';
import { beginFrame, clearRenderImageCache, HOVER_COLOR, primsInRect, rankHits, refsCenter, renderPrims, SELECT_COLOR, watchPixelRatio, type Rect, type RenderOptions } from './render2d';
import type { PlanData, Wall } from './model';
import { installPlanHistory } from './plan-history';
import { applyLayerOverrides, clearDrawnLayers, layerOverride, syncUserLayers } from './plan-layers';
// --- Agent E: Chief Architect plan look, edit handles and view colours
import { applyPlanStyle } from './plan-style';
import { entityCenter, handleCursor, handleProviders, hideStacked, toolCursor, translateDrag, type PlanHandle } from './plan-handles';
import { editPrefs, grayscale, handlePixels, isDarkColor, planInk, viewColors, withAlpha, type EditPrefs, type ViewColors } from './view-colors';
import './ui/theme';
import './opening-headers';
import {
  catalog,
  drawers,
  layers,
  openingStyles,
  roomTypes,
  wallKinds,
  entityTypes,
  overlays,
  registerTool,
  registerToolGroup,
  snapSources,
  tools,
  type DragSession,
  type Handle,
  type SnapOptions,
  type SnapResult,
  type Tool,
  type ToolPointer,
} from './registry';
import { formatLength, isMetric } from './units';
import { openSpecDialog } from './ui/spec-dialog';

/** A click this near an object (the Snap Distance when smaller) picks it by priority; farther, up to the Snap Distance, the nearest object wins. */
const PICK_PX = 4;
const DRAG_THRESHOLD_PX = 3;
/**
 * A right press moves this far (screen px) before it is a drawing tool's
 * right drag (Tool.rightDrag); less is a right click, with its contextual
 * menu. The wall tools' own click-and-drag distance (walls/common.ts DRAG_PX).
 */
const RIGHT_DRAG_PX = 6;
/** Rotation handles sit this many screen pixels outside the selection (Chief). */
const ROTATE_OFFSET_PX = 18;
/** Reference grid spacing (Chief's Residential template: 48"). */
const REF_GRID = 48;
/** A wall end or snap point this near the angle ray (plan inches) lies on it (walls: Allowed Angles before Object Snaps). */
const RAY_TOL = 1 / 16;

/** The Reference Grid size: 48", or 1 m in metric plans. */
const refGridSize = (): number => (isMetric() ? 1000 / 25.4 : REF_GRID);

/** Keys that would edit the selection: while a mouse button is down only Esc applies (Chief). */
const GESTURE_KEYS = new Set(['Tab', 'Enter', 'Delete', 'Backspace', 'ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']);
const MODIFIER_KEYS = new Set(['Shift', 'Control', 'Meta', 'Alt']);

/** The Esc a tool without cancel() gets when two mouse buttons cancel its gesture. */
const escapeKey = (): KeyboardEvent =>
  ({ key: 'Escape', code: 'Escape', shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, repeat: false, preventDefault() {}, stopPropagation() {} }) as unknown as KeyboardEvent;

/** Round a computed snap point: whole inches stay whole, others keep three decimals. */
const tidy = (p: Vec2): Vec2 => {
  const r = (n: number): number => (Math.abs(n - Math.round(n)) < 1e-6 ? Math.round(n) : Math.round(n * 1000) / 1000);
  return v(r(p.x), r(p.y));
};

/** Where the ray from `from` in direction `dir` crosses segment ab (strictly between its ends), or null. */
function rayCrossing(from: Vec2, dir: Vec2, a: Vec2, b: Vec2): Vec2 | null {
  const ab = sub(b, a);
  const x = lineIntersect(from, dir, a, ab);
  if (!x || dot(sub(x, from), dir) <= 0) return null;
  const t = dot(sub(x, a), ab) / Math.max(dot(ab, ab), 1e-9);
  return t > 0 && t < 1 ? x : null;
}

/**
 * Chief's wall joining [M Connecting_Walls]: with the pointer p within the
 * larger of `reach` (the new wall's thickness) and another wall's thickness,
 * the end q joins that wall, even with Object Snaps off: onto its end, else
 * onto its centreline along the new wall's own line (from `from` through q;
 * straight across it when there is no `from`). Never onto `from` itself,
 * the corner the wall starts at. Null when nothing is near.
 */
function joinWall(p: Vec2, q: Vec2, from: Vec2 | null, walls: Wall[], reach: number, ignored: (q: Vec2) => boolean): SnapResult | null {
  if (!(reach > 0)) return null;
  let best: SnapResult | null = null;
  let bestD = Infinity;
  for (const w of walls) {
    for (const e of [w.a, w.b]) {
      const d = dist(p, e);
      if (d <= Math.max(reach, w.thickness) && d < bestD && !ignored(e) && !(from && samePoint(e, from))) {
        best = { point: { ...e }, kind: 'joint', wallId: w.id };
        bestD = d;
      }
    }
  }
  if (best) return best;
  const dir = from && dist(from, q) > 1e-6 ? sub(q, from) : null;
  for (const w of walls) {
    if (ignored(w.a) || ignored(w.b)) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.t <= 0 || c.t >= 1 || c.d > Math.max(reach, w.thickness) || c.d >= bestD) continue;
    const at = from && dir ? rayCrossing(from, dir, w.a, w.b) : c.point;
    if (!at) continue;
    best = { point: tidy(at), kind: 'wall', wallId: w.id };
    bestD = c.d;
  }
  return best;
}

const COLORS = {
  camera: '#e0552f',
};

/** Selection colours features hard-code in their overlays (temporary dimensions...): drawn in the user's Selection Line colour. */
const SELECTION_ALIASES = new Set([SELECT_COLOR, '#2f7de1']);

export interface CameraMarker {
  p: Vec2;
  heading: number;
}

/**
 * Consulted by the select tool when the mouse is pressed, after the selected
 * entity's handles and before normal hit-testing. Return a function that
 * starts a drag (called only once the mouse actually moves; a click without
 * movement selects `hit` as usual), or null to pass.
 */
export type PressHook = (app: App, e: ToolPointer, hit: EntityRef | null) => (() => DragSession | null) | null;

interface Clipboard {
  levelId: string;
  items: { type: string; data: unknown; layer?: string }[];
  /** Centre of the copied objects (Paste mode places it under the pointer). */
  center: Vec2 | null;
}

type Pending =
  | { kind: 'handle'; handle: Handle; start: Vec2; startScreen: Vec2; session?: DragSession | null }
  | { kind: 'hook'; begin: () => DragSession | null; hit: EntityRef | null; start: Vec2; startScreen: Vec2; session?: DragSession | null }
  | { kind: 'move'; ref: EntityRef; start: Vec2; startScreen: Vec2; wasSelected: boolean; session?: DragSession | null }
  | { kind: 'marquee'; hit: EntityRef | null; mod: SelectMod; start: Vec2; startScreen: Vec2; rect?: Rect };

/** Chief's selection modifiers [M p.260]: Shift or Ctrl adds; Ctrl on a selected object (or a Ctrl+marquee) toggles. */
type SelectMod = 'replace' | 'add' | 'toggle';

const refKey = (r: EntityRef): string => `${r.type}:${r.id}`;

/**
 * What a level's drawing is made of: the items of every plan collection that
 * sit on the level (by `levelId`; openings by their wall), plus the levels
 * and settings. Edits on other levels leave it unchanged.
 */
export function levelSignature(d: PlanData, levelId: string): string {
  const rec = d as unknown as Record<string, unknown>;
  const walls = new Set<string>();
  for (const w of d.walls) if (w.levelId === levelId) walls.add(w.id);
  const parts: unknown[] = [d.levels, d.settings];
  for (const k of Object.keys(rec).sort()) {
    const v = rec[k];
    if (!Array.isArray(v) || k === 'levels' || k === 'textures' || k === 'layerSets') continue;
    const mine = k === 'openings' ? d.openings.filter((o) => walls.has(o.wallId)) : v.filter((x) => x && typeof x === 'object' && (x as { levelId?: unknown }).levelId === levelId);
    if (mine.length) parts.push(k, mine);
  }
  return JSON.stringify(parts);
}

/**
 * Chief's hold keys while drawing or dragging [M p.195] (§5.1): Ctrl =
 * unrestricted (no angle snap; snap() then applies no snaps at all), Shift =
 * restrict to 45°/90°, S (held, hovering or dragging) = Object Snaps suspended.
 * Tools written for the old rule pass `free: e.shift`; snapping maps that
 * here, so every tool follows Chief without changes. Updated from each plan
 * pointer event and from the hold keys themselves (PlanEditor.handleKey).
 */
const hold = { shift: false, ctrl: false, alt: false, s: false };

/** Take a key event's modifier keys as the held ones; true when they changed. */
function holdModifiers(e: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): boolean {
  const ctrl = e.ctrlKey || e.metaKey;
  const changed = hold.shift !== e.shiftKey || hold.ctrl !== ctrl || hold.alt !== e.altKey;
  hold.shift = e.shiftKey;
  hold.ctrl = ctrl;
  hold.alt = e.altKey;
  return changed;
}

/** The angle-snap options in force for a caller's `free` flag under Chief's hold keys. */
export function holdAngles(free: boolean | undefined, step?: number): { free: boolean; step: number | undefined } {
  return {
    free: hold.ctrl || (!!free && !hold.shift),
    step: hold.shift ? Math.PI / 4 : step,
  };
}

/** Modes that are not "tools" in the Esc history (Zoom / Pan Window return by themselves; Paste mode). */
const TRANSIENT_TOOLS = new Set(['window-zoom', 'window-pan', 'paste-mode']);
/**
 * The Edit Toolbar's click modes (Tool.subMode): modes of the selection, not
 * tools. A click mode is never put in the Esc history, so Esc never brings
 * back a stale one (Chief: Esc returns to the selection's Main Edit Mode);
 * leaving one for another tool records Select Objects.
 */
const isClickMode = (id: string): boolean => !!tools.get(id)?.subMode;
/** The tool a tool id stands for in the Esc history (a click mode is Select Objects). */
const historyTool = (id: string): string => (isClickMode(id) ? 'select' : id);
const sameRef = (a: EntityRef | null | undefined, b: EntityRef | null | undefined): boolean => !!a && !!b && a.type === b.type && a.id === b.id;

export class PlanEditor {
  readonly canvas: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D;
  /** Pixels per inch. */
  zoom = 1.2;
  /** Plan coordinate at the canvas's top-left corner. */
  origin: Vec2 = v(-60, -60);
  /** Last mouse position in plan coordinates. */
  mouse: Vec2 = v(0, 0);
  /** Position/heading of the walk-through camera, drawn as a marker when set. */
  cameraMarker: CameraMarker | null = null;
  /** See PressHook. The walls feature uses this to drag wall corners. */
  pressHooks: PressHook[] = [];
  onStatus: (hint: string, coords: string) => void = () => {};
  /**
   * Right click without dragging (Chief: select + contextual menu), set by
   * core/ui/contextmenu.ts. `hit` is the entity under the pointer; `toolBusy`
   * is true when the active drawing tool used the click (e.g. it ended a wall chain).
   */
  onContextClick: ((e: ToolPointer, client: Vec2, hit: EntityRef | null, toolBusy: boolean) => void) | null = null;
  /**
   * Consulted by Esc after a drag is cancelled and before the selection is
   * cleared: return true to take the Esc (Chief: Esc in Copy/Paste or
   * Multiple Copy mode returns to Main Edit Mode; the next Esc deselects).
   */
  escHooks: (() => boolean)[] = [];

  private toolId = 'select';
  /** Chief's tool history: Esc with nothing to cancel goes back, Shift+Esc forward (last 100 tools). */
  private toolBack: string[] = [];
  private toolFwd: string[] = [];
  private historyLock = false;
  private sel: EntityRef[] = [];
  private hover: EntityRef | null = null;
  private selectionListeners: (() => void)[] = [];
  private toolListeners: (() => void)[] = [];
  private needsDraw = true;
  private hasFitted = false;
  private pan: { startScreen: Vec2; startOrigin: Vec2; button: number; moved: boolean } | null = null;
  /** The left button is down: the tool got pointerDown and waits for pointerUp (`deselect`: the press only cleared the selection, the tool never got it). */
  private leftDown: { screen: Vec2; moved: boolean; deselect?: boolean } | null = null;
  /** Left presses so far, and the number of the last one that only cleared the selection (a double-click it is part of is ignored). */
  private presses = 0;
  private deselectPress = -2;
  /** The selection a right-click made, while it lasts (see endContextSelection). */
  private contextSelection: EntityRef[] | null = null;
  /** The right button is down; `drawing` once a rightDrag tool took the drag as its gesture. */
  private rightDown: { screen: Vec2; moved: boolean; press: PointerEvent; drawing: boolean } | null = null;
  /** Two buttons were pressed together: the rest of that gesture is ignored until every button is up. */
  private chorded = false;
  /** The last plan pointer event (hold keys repeat the move there). */
  private lastPointer: PointerEvent | null = null;
  private pending: Pending | null = null;
  private lastSnap: SnapResult | null = null;
  private clipboard: Clipboard | null = null;
  private pasteCount = 0;
  private cache: { key: string; prims: Prim[]; ghosts: Set<Prim> } | null = null;
  private displayEpoch = 0;
  private drawerErrors = new Set<string>();
  // --- Agent E: snap/extension indicators, crosshairs, selected edge, dark plan colours
  /** The `from` point of the last angle snap (drawn as an extension line). */
  private lastSnapFrom: Vec2 | null = null;
  private pointerInside = false;
  /** Where the current selection was clicked: the nearest edge handle is the *selected edge*. */
  private selectClick: Vec2 | null = null;
  private inkCache: { bg: string; map: Map<string, string> } | null = null;

  constructor(
    canvas: HTMLCanvasElement,
    private app: App,
    private lengthEntry: HTMLElement | null,
  ) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d')!;
    canvas.tabIndex = 0;
    app.store.onChange(() => {
      this.validateSelection();
      this.requestDraw();
    });
    app.prefs.onChange(() => this.invalidate());
    // Anything that changes how the plan draws, registered after start-up, redraws it.
    for (const reg of [drawers, layers, wallKinds, openingStyles, roomTypes, catalog]) reg.onChange(() => this.invalidate());
    new ResizeObserver(() => this.resize()).observe(canvas.parentElement!);
    // Moving to a monitor with other scaling changes the pixel ratio without a resize.
    watchPixelRatio(() => this.resize());
    // Preferences > General > Undo / Maximum Undos, and Action History step names.
    installPlanHistory(app, this);
    // The plan's user-defined layers are registered as layers.
    syncUserLayers(app.store.data);
    app.store.onChange(() => syncUserLayers(app.store.data));
    canvas.addEventListener('pointerdown', (e) => this.onPointerDown(e));
    canvas.addEventListener('pointermove', (e) => this.onPointerMove(e));
    canvas.addEventListener('pointerup', (e) => this.onPointerUp(e));
    canvas.addEventListener('pointercancel', (e) => this.onPointerCancel(e));
    // Chromium drops the capture of a press let go outside the window on the next move, with no pointerup.
    canvas.addEventListener('lostpointercapture', (e) => {
      if (!(e.buttons ?? 0) && this.pressing) this.abortPress();
    });
    canvas.addEventListener('dblclick', (e) => this.onDoubleClick(e));
    canvas.addEventListener('wheel', (e) => this.onWheel(e), { passive: false });
    canvas.addEventListener('contextmenu', (e) => e.preventDefault());
    canvas.addEventListener('pointerenter', () => {
      this.pointerInside = true;
    });
    canvas.addEventListener('pointerleave', () => {
      this.pointerInside = false;
      if (this.hover) this.hover = null;
      this.requestDraw();
    });
    // Releasing a hold key applies at once too (see handleKey).
    window.addEventListener('keyup', (e) => {
      const s = e.key === 's' || e.key === 'S';
      if (s) hold.s = false;
      else if (MODIFIER_KEYS.has(e.key)) holdModifiers(e);
      else return;
      this.repeatMove(e);
    });
    window.addEventListener('blur', () => {
      hold.shift = false;
      hold.ctrl = false;
      hold.alt = false;
      hold.s = false;
      // The focus left the window mid-press (Alt+Tab...): its release will not reach the plan.
      if (this.pressing) this.abortPress();
    });
    app.store.onLoad(() => {
      clearDrawnLayers();
      clearRenderImageCache();
    });
    const loop = (): void => {
      // A hidden plan (a 3D, layout or other tab in front) draws when it shows again.
      if (this.needsDraw && this.canvas.clientWidth > 0) {
        this.needsDraw = false;
        try {
          this.draw();
        } catch (err) {
          console.error('Plan draw failed', err);
        }
      }
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
    this.resize();
  }

  // ---------------------------------------------------------------- public API

  /** Draw the plan now (background tabs pause animation frames). */
  drawNow(): void {
    this.needsDraw = false;
    this.draw();
  }

  requestDraw(): void {
    this.needsDraw = true;
  }

  /** Throw away the cached display list (e.g. after a preference or registry change). */
  invalidate(): void {
    this.displayEpoch += 1;
    this.cache = null;
    this.requestDraw();
  }

  /**
   * Chief's Reference Display (Tools > Floor/Reference Display, F9): which
   * floor is drawn faded under the current one on screen. `show` false hides
   * it; `levelId` null is Automatic (the floor below, else the floor above).
   * Set by core/ui/plan-commands.ts; call invalidate() after changing it.
   */
  reference: { show: boolean; levelId: string | null } = { show: true, levelId: null };

  /** The reference floor for a level, or undefined when none is shown. */
  referenceLevelFor(levelId: string): import('./model').Level | undefined {
    if (!this.reference.show) return undefined;
    const store = this.app.store;
    const chosen = this.reference.levelId ? store.level(this.reference.levelId) : undefined;
    if (chosen && chosen.id !== levelId) return chosen;
    return store.levelBelow(levelId) ?? store.levelAbove(levelId);
  }

  get tool(): string {
    return this.toolId;
  }

  get selection(): EntityRef[] {
    return this.sel;
  }

  onSelectionChange(fn: () => void): void {
    this.selectionListeners.push(fn);
  }

  onToolChange(fn: () => void): void {
    this.toolListeners.push(fn);
  }

  setSelection(sel: EntityRef | EntityRef[] | null): void {
    const list = sel === null ? [] : Array.isArray(sel) ? sel : [sel];
    const seen = new Set<string>();
    const next = list.filter((r) => {
      const k = refKey(r);
      if (seen.has(k)) return false;
      seen.add(k);
      return true;
    });
    const same = next.length === this.sel.length && next.every((r, i) => sameRef(r, this.sel[i]));
    this.sel = next;
    if (!same) for (const fn of this.selectionListeners) fn();
    this.updateStatus();
    this.requestDraw();
  }

  isSelected(ref: EntityRef): boolean {
    return this.sel.some((r) => sameRef(r, ref));
  }

  setTool(id: string, opts: { history?: boolean } = {}): void {
    if (!tools.get(id)) return;
    // A click mode is a mode of the selection: in the history it is Select Objects.
    const cur = historyTool(this.toolId);
    const historic = !TRANSIENT_TOOLS.has(cur) && !isClickMode(id) && cur !== id;
    if (!this.historyLock && opts.history !== false && id !== this.toolId && historic) {
      this.toolBack.push(cur);
      if (this.toolBack.length > 100) this.toolBack.shift();
      this.toolFwd = [];
    }
    const old = tools.get(this.toolId);
    this.cancelPending();
    // Drawing tools start with nothing selected, so editing keys (Delete,
    // Backspace, arrows, R) can't change the selection behind the tool.
    if (id !== 'select') this.setSelection(null);
    if (old && this.toolId !== id) {
      try {
        old.deactivate?.(this.app);
      } catch (err) {
        console.error(err);
      }
    }
    this.toolId = id;
    this.setLengthEntry(null);
    const t = tools.get(id)!;
    try {
      t.activate?.(this.app);
    } catch (err) {
      console.error(err);
    }
    this.canvas.style.cursor = this.toolPointer();
    for (const fn of this.toolListeners) fn();
    this.updateStatus();
    this.requestDraw();
  }

  /** The tool active before the current one (Paste mode returns to it). */
  get previousTool(): string {
    return this.toolBack[this.toolBack.length - 1] ?? 'select';
  }

  /** Esc with nothing to cancel: the previously used tool (Shift+Esc: the next one). Returns false at the end of the history. */
  stepToolHistory(dir: -1 | 1): boolean {
    const from = dir < 0 ? this.toolBack : this.toolFwd;
    const to = dir < 0 ? this.toolFwd : this.toolBack;
    const cur = historyTool(this.toolId);
    while (from.length) {
      const id = from.pop()!;
      if (!tools.get(id) || id === this.toolId || id === cur || isClickMode(id)) continue;
      if (!TRANSIENT_TOOLS.has(cur)) to.push(cur);
      this.historyLock = true;
      try {
        this.app.setTool(id);
      } finally {
        this.historyLock = false;
      }
      return true;
    }
    return false;
  }

  screenToPlan(sx: number, sy: number): Vec2 {
    return v(this.origin.x + sx / this.zoom, this.origin.y + sy / this.zoom);
  }

  planToScreen(p: Vec2): Vec2 {
    return v((p.x - this.origin.x) * this.zoom, (p.y - this.origin.y) * this.zoom);
  }

  /** Show text in the typed-length box (null hides it). */
  setLengthEntry(text: string | null): void {
    if (!this.lengthEntry) return;
    this.lengthEntry.hidden = !text;
    this.lengthEntry.textContent = text ?? '';
  }

  /** Zoom and pan so the current level (else the whole plan) is visible. */
  fitToPlan(): void {
    const w = this.canvas.clientWidth;
    const h = this.canvas.clientHeight;
    if (w === 0 || h === 0) return;
    const { prims, ghosts } = this.displayList();
    let b = primBounds(prims.filter((p) => !ghosts.has(p) && p.k !== 'text'));
    if (!b) {
      const walls = this.app.store.data.walls;
      if (walls.length) b = primBounds(walls.map((wl) => ({ k: 'poly', pts: [wl.a, wl.b], layer: 'x' }) as Prim));
    }
    if (!b) {
      // Nothing to fit yet (e.g. the empty plan before the first load): fit
      // again on the next resize instead of keeping this default view.
      this.zoom = 1.2;
      this.origin = v(-60, -60);
    } else {
      const pad = 48;
      this.zoom = Math.min((w - pad * 2) / Math.max(b.maxX - b.minX, 60), (h - pad * 2) / Math.max(b.maxY - b.minY, 60));
      this.zoom = Math.max(0.05, Math.min(10, this.zoom));
      this.origin = v((b.minX + b.maxX) / 2 - w / 2 / this.zoom, (b.minY + b.maxY) / 2 - h / 2 / this.zoom);
      this.hasFitted = true;
    }
    this.requestDraw();
  }

  /**
   * The display list for a level: registered drawers sorted by order. On
   * screen the level below is drawn first as a faded, unselectable ghost.
   * Prims on hidden layers (in the active or given layer set) are dropped.
   * `zoom` (px per inch the output will be viewed at, e.g. a sheet scale) is
   * passed to drawers as DrawOptions.zoom; it defaults to the screen zoom.
   */
  buildDisplayList(levelId: string, opts: { print?: boolean; layerSetId?: string; zoom?: number } = {}): Prim[] {
    return this.makeDisplayList(levelId, opts).prims;
  }

  private makeDisplayList(levelId: string, opts: { print?: boolean; layerSetId?: string; zoom?: number }): { prims: Prim[]; ghosts: Set<Prim> } {
    const store = this.app.store;
    const level = store.level(levelId);
    const ghosts = new Set<Prim>();
    if (!level) return { prims: [], ghosts };
    const print = !!opts.print;
    const zoom = opts.zoom ?? this.zoom;
    const out: Prim[] = [];
    const run = (lvl: typeof level, ghost: boolean, style: boolean): Prim[] => {
      const d = new DrawingBuilder();
      for (const dr of drawers.sorted()) {
        if (dr.id === 'layer-locks') continue;
        try {
          dr.draw(this.app, d, lvl, { ghost, print, zoom });
        } catch (err) {
          if (!this.drawerErrors.has(dr.id)) {
            this.drawerErrors.add(dr.id);
            console.error(`Drawer "${dr.id}" failed`, err);
          }
        }
      }
      // Style against each entity's default layer first (walls/rooms/openings keep their look even on custom layers).
      const prims = style ? applyPlanStyle(d.prims, { print, wallFill: editPrefs(this.app.prefs).wallFill }) : d.prims;
      // Objects the user put on another layer (Specification > Layer, Layer Painter).
      applyLayerOverrides(store.data, prims);
      // Apply locked-layer stripping after overrides so locks honor the entity's effective layer.
      if (!ghost && !print) {
        const locks = (store.data as PlanData & { layerLocks?: Record<string, boolean> }).layerLocks;
        if (locks) {
          for (const p of prims) {
            if (locks[p.layer]) {
              delete p.ref;
              delete p.pick;
            }
          }
        }
      }
      return prims;
    };
    if (!print) {
      const below = this.referenceLevelFor(levelId);
      if (below) {
        // The faded level below rarely changes while the current level is edited: reuse its prims.
        const key = `${below.id}|${Math.round(Math.log2(zoom) * 4)}|${this.displayEpoch}|${levelSignature(store.data, below.id)}`;
        let prims = this.ghostCache?.key === key ? this.ghostCache.prims : null;
        if (!prims) {
          prims = run(below, true, false);
          for (const p of prims) {
            delete p.ref;
            delete p.pick;
          }
          this.ghostCache = { key, prims };
        }
        // (Appended in a loop: spreading a huge array into push() overflows the call stack.)
        for (const p of prims) {
          ghosts.add(p);
          out.push(p);
        }
      }
    }
    // Chief's default plan look (white walls with black outlines, no room fill...), for screen and print alike.
    for (const p of run(level, false, true)) out.push(p);
    const visible = out.filter((p) => this.app.isLayerVisible(p.layer, opts.layerSetId));
    return { prims: visible, ghosts };
  }

  /** Prims of the faded level below, and what they were drawn from. */
  private ghostCache: { key: string; prims: Prim[] } | null = null;

  /** The cached screen display list for the current level. */
  private displayList(): { prims: Prim[]; ghosts: Set<Prim> } {
    const key = `${this.app.store.revision}|${this.app.levelId}|${Math.round(Math.log2(this.zoom) * 4)}|${this.displayEpoch}`;
    if (this.cache?.key !== key) {
      const r = this.makeDisplayList(this.app.levelId, {});
      this.cache = { key, ...r };
    }
    return this.cache;
  }

  /** Current screen prims (for hit-testing by features). */
  get prims(): Prim[] {
    return this.displayList().prims;
  }

  // ---------------------------------------------------------------- snapping

  /** Chief's Snap Distance in screen pixels (Preferences > Snap Properties, default 12). */
  private snapPixels(): number {
    return editPrefs(this.app.prefs).snapDistance;
  }

  /**
   * Snap priority: wall joints, registered snap points, then (relative to
   * `from`) 15° angles with whole-inch lengths (also onto walls), then
   * points on walls, else the grid. With `preferAngle` (walls, Chief) the
   * angle comes first and Object Snaps count only on its ray; `joinDistance`
   * joins wall ends within the wall thickness whatever the Object Snaps.
   * Hold keys: Ctrl = unrestricted (no snaps at all; walls still join), S
   * suspends Object Snaps (ends, points, on-wall) and keeps angle and grid.
   */
  snap(p: Vec2, opts: SnapOptions = {}): SnapResult {
    const tol = this.snapPixels() / this.zoom;
    const levelId = this.app.levelId;
    const ignore = opts.ignore ?? [];
    const ignored = (q: Vec2): boolean => ignore.some((i) => samePoint(i, q));
    const walls = this.app.store.wallsOn(levelId);
    const reach = opts.joinDistance ?? 0;
    const join = (q: Vec2, from: Vec2 | null): SnapResult | null => joinWall(p, q, from, walls, reach, ignored);
    if (hold.ctrl) return join(p, opts.from ?? null) ?? { point: { ...p }, kind: 'none' };
    const joints = !hold.s && opts.joints !== false;
    const points = !hold.s && opts.points !== false;
    const onWalls = !hold.s && opts.walls !== false;
    const snapPoints = (): Vec2[] => {
      const out: Vec2[] = [];
      for (const s of snapSources.all()) {
        try {
          for (const q of s.points(this.app, levelId)) out.push(q);
        } catch (err) {
          console.error(err);
        }
      }
      return out;
    };
    const g = opts.grid ?? (Number(this.app.prefs.get('grid')) || 1);
    const ha = holdAngles(opts.free, opts.angleStep);
    let angled: { q: Vec2; dir: Vec2 } | null = null;
    if (opts.from && !ha.free) {
      const from = opts.from;
      const delta = sub(p, from);
      const L = Math.round(dist(p, from) / g) * g;
      const step = ha.step && ha.step > 0 ? ha.step : Math.PI / 12;
      const ang = Math.round(Math.atan2(delta.y, delta.x) / step) * step;
      const dir = v(Math.cos(ang), Math.sin(ang));
      const q = v(from.x + dir.x * L, from.y + dir.y * L);
      q.x = Math.abs(q.x - Math.round(q.x)) < 1e-6 ? Math.round(q.x) : q.x;
      q.y = Math.abs(q.y - Math.round(q.y)) < 1e-6 ? Math.round(q.y) : q.y;
      angled = { q, dir };
    }
    if (opts.preferAngle && opts.from && angled) {
      // Walls: Allowed Angles first [M Creating_Walls]. An end or snap point counts
      // only on the angle ray; an end within the join distance of the pointer still
      // wins, except the corner the wall starts at (a short wall from a corner).
      const from = opts.from;
      const { q, dir } = angled;
      const onRay = (x: Vec2): boolean => dot(sub(x, from), dir) > 0 && Math.abs(cross(dir, sub(x, from))) <= RAY_TOL;
      let best: SnapResult | null = null;
      let bestD = Infinity;
      for (const w of walls) {
        for (const e of [w.a, w.b]) {
          const d = dist(p, e);
          if (d >= bestD || ignored(e)) continue;
          if ((joints && d < tol && onRay(e)) || (reach > 0 && d <= Math.max(reach, w.thickness) && !samePoint(e, from))) {
            best = { point: { ...e }, kind: 'joint', wallId: w.id };
            bestD = d;
          }
        }
      }
      if (best) return best;
      if (points) {
        for (const x of snapPoints()) {
          const d = dist(p, x);
          if (d < tol && d < bestD && !ignored(x) && onRay(x)) {
            best = { point: { ...x }, kind: 'point' };
            bestD = d;
          }
        }
        if (best) return best;
      }
      // On a wall: where the ray crosses its centreline, near the pointer
      // (Object Snaps) or with the pointer within the join distance of the wall.
      for (const w of walls) {
        if (ignored(w.a) || ignored(w.b)) continue;
        const x = rayCrossing(from, dir, w.a, w.b);
        if (!x) continue;
        const d = dist(p, x);
        if (d >= bestD) continue;
        if ((onWalls && d < tol) || (reach > 0 && closestOnSegment(p, w.a, w.b).d <= Math.max(reach, w.thickness))) {
          best = { point: tidy(x), kind: 'wall', wallId: w.id };
          bestD = d;
        }
      }
      return best ?? { point: q, kind: 'angle' };
    }
    if (joints) {
      let best: SnapResult | null = null;
      let bestD = tol;
      for (const w of walls) {
        for (const q of [w.a, w.b]) {
          const d = dist(p, q);
          if (d < bestD && !ignored(q)) {
            best = { point: { ...q }, kind: 'joint', wallId: w.id };
            bestD = d;
          }
        }
      }
      if (best) return best;
    }
    if (points) {
      let best: Vec2 | null = null;
      let bestD = tol;
      for (const q of snapPoints()) {
        const d = dist(p, q);
        if (d < bestD && !ignored(q)) {
          best = q;
          bestD = d;
        }
      }
      if (best) return { point: { ...best }, kind: 'point' };
    }
    const wallSnap = (q: Vec2): SnapResult | null => {
      if (!onWalls) return null;
      let best: SnapResult | null = null;
      let bestD = tol;
      for (const w of walls) {
        if (ignored(w.a) || ignored(w.b)) continue;
        const c = closestOnSegment(q, w.a, w.b);
        if (c.d < bestD && c.t > 0 && c.t < 1) {
          // Land on whole grid units along the wall (measured from its end a).
          const L = dist(w.a, w.b);
          const s = Math.max(0, Math.min(L, Math.round((c.t * L) / g) * g));
          const t = L > 0 ? s / L : 0;
          best = { point: tidy({ x: w.a.x + (w.b.x - w.a.x) * t, y: w.a.y + (w.b.y - w.a.y) * t }), kind: 'wall', wallId: w.id };
          bestD = c.d;
        }
      }
      return best;
    };
    if (angled) return wallSnap(angled.q) ?? join(angled.q, opts.from ?? null) ?? { point: angled.q, kind: 'angle' };
    const onWall = wallSnap(p);
    if (onWall) return onWall;
    const r = (n: number): number => Math.round((Math.round(n / g) * g) * 1e6) / 1e6;
    const gp = v(r(p.x), r(p.y));
    return join(gp, opts.from ?? null) ?? { point: gp, kind: 'grid' };
  }

  /** Mouse position in canvas CSS pixels. */
  private local(e: MouseEvent): Vec2 {
    const r = this.canvas.getBoundingClientRect();
    return v(e.clientX - r.left, e.clientY - r.top);
  }

  private pointer(e: PointerEvent | MouseEvent, button = e.button): ToolPointer {
    hold.shift = e.shiftKey;
    hold.ctrl = e.ctrlKey || e.metaKey;
    hold.alt = e.altKey;
    const screen = this.local(e);
    const p = this.screenToPlan(screen.x, screen.y);
    return {
      p,
      screen,
      button,
      shift: e.shiftKey,
      ctrl: e.ctrlKey || e.metaKey,
      alt: e.altKey,
      snap: (opts?: SnapOptions) => {
        const r = this.snap(p, opts);
        this.lastSnap = r;
        this.lastSnapFrom = opts?.from ?? null;
        return r;
      },
    };
  }

  // ---------------------------------------------------------------- input

  private currentTool(): Tool | undefined {
    return tools.get(this.toolId);
  }

  /**
   * Chief [M Selecting Objects > Right-Clicking]: with a drawing tool active,
   * an object selected by a right-click (which selects whatever tool is
   * active) is unselected by the first left press. A press at plan point p
   * away from every object only unselects it, and the tool is not used for
   * it (the next press uses the tool); a press on an object unselects it too
   * and goes to the tool, as using a drawing tool ends a selection. A
   * selection the tool made itself is the tool's own business. Not for
   * Select Objects, click modes and the transient tools, nor for tools with
   * right drags: the wall tools do this themselves for any selection
   * (walls/chain.ts deselectOnly). True when the press only unselected.
   */
  private endContextSelection(t: Tool | undefined, p: Vec2): boolean {
    if (!t || this.toolId === 'select' || !this.sel.length || this.sel !== this.contextSelection) return false;
    if (t.rightDrag || t.subMode || TRANSIENT_TOOLS.has(this.toolId)) return false;
    // Rooms are background: a press inside one is still away from every object.
    const away = (this.hitsAt(p)[0]?.pick ?? 0) <= 0;
    this.contextSelection = null;
    this.setSelection(null);
    return away;
  }

  private onPointerDown(e: PointerEvent): void {
    try {
      this.canvas.setPointerCapture(e.pointerId);
    } catch {
      // Synthetic events have no capturable pointer.
    }
    this.canvas.focus({ preventScroll: true });
    const sp = this.local(e);
    this.mouse = this.screenToPlan(sp.x, sp.y);
    this.lastPointer = e;
    const buttons = e.buttons ?? 0;
    const twoButtons = (buttons & (buttons - 1)) !== 0;
    // After two buttons, wait until every button is up (a lone press means we missed the last release).
    if (this.chorded && twoButtons) return;
    this.chorded = false;
    // Chief: any two mouse buttons pressed at the same time cancel, like Esc. A
    // mouse reports a second button as a pointermove; a press that carries two counts too.
    if (twoButtons) {
      this.chord();
      return;
    }
    // A press while the last one never got its release (it happened outside, or
    // rendering/alternate.ts relays a right drag as a left one): start over. A
    // tool that got the old press is cancelled; a right press it never got (the
    // relayed one) is only dropped.
    if (this.pan || this.leftDown || this.rightDown) {
      const toolHad = (!!this.leftDown && !this.leftDown.deselect) || !!this.rightDown?.drawing;
      this.pan = null;
      this.leftDown = null;
      this.rightDown = null;
      this.cancelPending();
      if (toolHad) this.cancelTool();
    }
    // Chief: middle-drag pans; a right click selects and opens the contextual menu.
    if (e.button === 1) {
      this.pan = { startScreen: sp, startOrigin: { ...this.origin }, button: e.button, moved: false };
      return;
    }
    if (e.button === 2) {
      this.rightDown = { screen: sp, moved: false, press: e, drawing: false };
      return;
    }
    if (e.button !== 0) return;
    this.presses += 1;
    this.lastSnap = null;
    const t = this.currentTool();
    if (this.endContextSelection(t, this.mouse)) {
      this.leftDown = { screen: sp, moved: false, deselect: true };
      this.deselectPress = this.presses;
      return;
    }
    this.leftDown = { screen: sp, moved: false };
    try {
      t?.pointerDown?.(this.app, this.pointer(e));
    } catch (err) {
      console.error(err);
    }
    this.updateStatus();
    this.requestDraw();
  }

  private onPointerMove(e: PointerEvent): void {
    const sp = this.local(e);
    this.mouse = this.screenToPlan(sp.x, sp.y);
    this.lastPointer = e;
    const buttons = e.buttons ?? 0;
    // No button down during a press: its release was lost (let go outside the
    // window). The press ends as a pointercancel ends it; the move is a hover.
    if (!buttons && e.pointerType !== 'touch' && (this.leftDown || this.rightDown || this.pan)) this.abortPress();
    if (this.chorded) {
      if (!buttons) this.chorded = false;
      return;
    }
    // A second button pressed during a drag arrives as a pointermove holding two buttons.
    if ((this.pan || this.leftDown || this.rightDown) && (buttons & (buttons - 1)) !== 0) {
      this.chord();
      return;
    }
    const pan = this.pan;
    if (pan) {
      const dx = sp.x - pan.startScreen.x;
      const dy = sp.y - pan.startScreen.y;
      if (Math.hypot(dx, dy) > DRAG_THRESHOLD_PX) pan.moved = true;
      if (pan.moved) {
        this.canvas.style.cursor = 'grabbing';
        this.origin = v(pan.startOrigin.x - dx / this.zoom, pan.startOrigin.y - dy / this.zoom);
        this.requestDraw();
      }
      return;
    }
    const ld = this.leftDown;
    if (ld && Math.hypot(sp.x - ld.screen.x, sp.y - ld.screen.y) > DRAG_THRESHOLD_PX) ld.moved = true;
    this.lastSnap = null;
    const t = this.currentTool();
    const rd = this.rightDown;
    const draws = !!t?.rightDrag && this.toolId !== 'select';
    if (rd && !rd.moved && Math.hypot(sp.x - rd.screen.x, sp.y - rd.screen.y) > (draws ? RIGHT_DRAG_PX : DRAG_THRESHOLD_PX)) {
      rd.moved = true;
      // Chief: a right drag draws with a tool that takes it (walls); the press is its pointerDown.
      if (draws) {
        rd.drawing = true;
        try {
          t.pointerDown?.(this.app, this.pointer(rd.press, 2));
        } catch (err) {
          console.error(err);
        }
      }
    }
    try {
      t?.pointerMove?.(this.app, this.pointer(e));
    } catch (err) {
      console.error(err);
    }
    this.updateStatus();
    if (this.toolId !== 'select' || this.pending || editPrefs(this.app.prefs).crosshairs) this.requestDraw();
  }

  private onPointerUp(e: PointerEvent): void {
    try {
      if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    this.lastPointer = e;
    if (this.chorded) {
      if (!e.buttons) this.chorded = false;
      return;
    }
    const pan = this.pan;
    if (pan) {
      this.pan = null;
      this.canvas.style.cursor = this.toolPointer();
      return;
    }
    // A right drag a tool drew with ends as its pointerUp; a right click without
    // dragging goes to the drawing tool first, then the contextual menu (rightClick).
    const rd = this.rightDown;
    if (rd && e.button === 2) {
      this.rightDown = null;
      if (rd.drawing) {
        try {
          this.currentTool()?.pointerUp?.(this.app, this.pointer(e, 2));
        } catch (err) {
          console.error(err);
        }
        this.updateStatus();
        this.requestDraw();
      } else if (!rd.moved) this.rightClick(e);
      return;
    }
    // A left gesture ended by another button: both were held.
    if (this.leftDown && e.button !== 0) {
      this.chord();
      if (!e.buttons) this.chorded = false;
      return;
    }
    if (e.button !== 0) return;
    const ld = this.leftDown;
    this.leftDown = null;
    // A press that only cleared the selection has no release for the tool either.
    if (ld?.deselect) return;
    try {
      this.currentTool()?.pointerUp?.(this.app, this.pointer(e));
    } catch (err) {
      console.error(err);
    }
    this.updateStatus();
    this.requestDraw();
  }

  /**
   * Two mouse buttons pressed at the same time (Chief): like Esc, cancel the
   * Select drag or marquee and the tool's gesture or chain (its cancel(),
   * else its Esc); with nothing being dragged the selection ends, unless the
   * tool took the Esc (an Edit Toolbar click mode returns to Main Edit Mode
   * with its selection). The rest of the gesture is ignored until every
   * button is up: no pointerUp, no contextual menu.
   */
  private chord(): void {
    const p = this.pending;
    const dragging = this.dragging || (p?.kind === 'marquee' && !!p.rect) || !!this.leftDown?.moved || !!this.rightDown?.drawing;
    this.chorded = true;
    this.leftDown = null;
    this.rightDown = null;
    this.pan = null;
    this.cancelPending();
    const tookEsc = this.cancelTool();
    if (!dragging && !tookEsc) this.setSelection(null);
    this.canvas.style.cursor = this.toolPointer();
    this.updateStatus();
    this.requestDraw();
  }

  /**
   * Abort the active tool's gesture or chain: its cancel(), else its Esc
   * (Select Objects has pending only). True when a tool without cancel()
   * took that Esc, as a real Esc would have been taken.
   */
  private cancelTool(): boolean {
    const t = this.currentTool();
    try {
      if (t?.cancel) t.cancel(this.app);
      else if (t && this.toolId !== 'select') return !!t.keyDown?.(this.app, escapeKey());
    } catch (err) {
      console.error(err);
    }
    return false;
  }

  /** The system took the pointer (pointercancel): the press is over without a release (abortPress). */
  private onPointerCancel(e: PointerEvent): void {
    try {
      if (this.canvas.hasPointerCapture(e.pointerId)) this.canvas.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    this.lastPointer = e;
    this.abortPress();
  }

  /** A press (left, right or a middle-button pan) or a two-button cancel waits for its release. */
  private get pressing(): boolean {
    return this.gestureActive || !!this.pan;
  }

  /**
   * End the press in progress without its release: a pointercancel, or a
   * release that never reached the plan (a move or a lost capture with no
   * button down, the window losing the focus). The Select drag or marquee is
   * dropped and a tool that got the press is cancelled (no pointerUp);
   * unlike two buttons, the selection stays.
   */
  private abortPress(): void {
    const pressed = (!!this.leftDown && !this.leftDown.deselect) || !!this.rightDown?.drawing;
    this.leftDown = null;
    this.rightDown = null;
    this.pan = null;
    this.chorded = false;
    this.cancelPending();
    if (pressed) this.cancelTool();
    this.canvas.style.cursor = this.toolPointer();
    this.updateStatus();
    this.requestDraw();
  }

  /**
   * True while a mouse button is down in the plan for a drag, a drawing or a
   * marquee (not a middle-button pan). Keys that would edit the selection
   * wait for it (Chief).
   */
  get gestureActive(): boolean {
    return !!this.leftDown || !!this.rightDown || this.chorded;
  }

  /**
   * Run the tool's pointerMove (the Select drag too) again at the last
   * pointer position with the modifier keys of `mods`, so a hold key pressed
   * or released without moving the mouse applies at once (Chief: Shift
   * "at any time while editing").
   */
  private repeatMove(mods: { shiftKey: boolean; ctrlKey: boolean; metaKey: boolean; altKey: boolean }): void {
    const last = this.lastPointer;
    if (!last || this.chorded || this.pan || (!this.gestureActive && this.toolId === 'select')) return;
    const e = {
      clientX: last.clientX,
      clientY: last.clientY,
      button: -1,
      buttons: last.buttons,
      shiftKey: mods.shiftKey,
      ctrlKey: mods.ctrlKey,
      metaKey: mods.metaKey,
      altKey: mods.altKey,
    } as PointerEvent;
    this.lastSnap = null;
    try {
      this.currentTool()?.pointerMove?.(this.app, this.pointer(e));
    } catch (err) {
      console.error(err);
    }
    this.updateStatus();
    this.requestDraw();
  }

  /**
   * A right click: a drawing tool gets it first (it may end a wall chain or
   * cancel a placement); then, unless the tool used it, the contextual menu.
   */
  private rightClick(e: PointerEvent): void {
    const t = this.currentTool();
    let busy = false;
    if (t && this.toolId !== 'select') {
      const hintOf = (): string => {
        try {
          return t.hint?.(this.app) ?? '';
        } catch {
          return '';
        }
      };
      const hint = hintOf();
      const rev = this.app.store.revision;
      const tool = this.toolId;
      try {
        t.pointerDown?.(this.app, this.pointer(e, 2));
        t.pointerUp?.(this.app, this.pointer(e, 2));
      } catch (err) {
        console.error(err);
      }
      busy = hintOf() !== hint || this.app.store.revision !== rev || this.toolId !== tool;
      this.requestDraw();
    }
    const p = this.screenToPlan(this.local(e).x, this.local(e).y);
    const hit = this.hitAt(p);
    const before = this.sel;
    try {
      this.onContextClick?.(this.pointer(e, 2), v(e.clientX, e.clientY), hit?.ref ?? null, busy);
    } catch (err) {
      console.error(err);
    }
    if (this.sel !== before && this.sel.length) this.contextSelection = this.sel;
    this.updateStatus();
  }

  private onDoubleClick(e: MouseEvent): void {
    // One of its two presses only cleared the selection: the tool had no click to double.
    if (this.presses - this.deselectPress <= 1) return;
    try {
      this.currentTool()?.doubleClick?.(this.app, this.pointer(e, 0));
    } catch (err) {
      console.error(err);
    }
    this.requestDraw();
  }

  private onWheel(e: WheelEvent): void {
    e.preventDefault();
    const sp = this.local(e);
    const before = this.screenToPlan(sp.x, sp.y);
    const factor = Math.exp(-e.deltaY * 0.0015);
    this.zoom = Math.max(0.05, Math.min(12, this.zoom * factor));
    this.origin = v(before.x - sp.x / this.zoom, before.y - sp.y / this.zoom);
    this.requestDraw();
  }

  /**
   * Keyboard handling for the plan (the UI shell calls this for keys that
   * are not typed into inputs, before command shortcuts). Returns true if
   * handled. Hold keys come first; then the active tool sees the key, Space
   * included (a typed length "12 6"): only a Space the tool passes on is
   * Select Objects (the shell's). While a mouse button is down, keys that
   * would edit the selection (and Undo / Redo) are swallowed; Esc still
   * cancels.
   */
  handleKey(e: KeyboardEvent): boolean {
    // Chief's hold keys apply at once mid-drag: Shift (45°/90°), Ctrl (unrestricted), Alt.
    if (MODIFIER_KEYS.has(e.key)) {
      if (holdModifiers(e)) this.repeatMove(e);
      // Taken while a button is down, so the shell routes nothing for it. The HTML
      // menu bar (core/ui/menus.ts) sees Alt first, in the capture phase, so it must
      // check gestureActive itself before a lone Alt focuses the bar.
      return this.gestureActive;
    }
    // S held suspends Object Snaps (Chief): while hovering before a click, between
    // the clicks of a chain and during a drag. S binds nothing else (key-router
    // RESERVED_HOLD); it is taken with a drawing tool, mid-gesture and while held
    // (autorepeat), so it never reaches the router. Idle in Select Objects it is
    // still held for a drag that starts while it is down.
    if ((e.key === 's' || e.key === 'S') && !(e.ctrlKey || e.metaKey || e.altKey)) {
      const taken = hold.s || this.gestureActive || this.toolId !== 'select';
      if (!hold.s) {
        hold.s = true;
        this.repeatMove(e);
      }
      if (taken) return true;
    }
    const t = this.currentTool();
    if (t?.keyDown) {
      try {
        if (t.keyDown(this.app, e)) {
          this.requestDraw();
          return true;
        }
      } catch (err) {
        console.error(err);
      }
    }
    // Undo / Redo would drop the drag and undo the step before it.
    return this.gestureActive && (GESTURE_KEYS.has(e.key) || ((e.ctrlKey || e.metaKey) && /^[zy]$/i.test(e.key)));
  }

  /** Editing keys that apply after tools and command shortcuts had their chance. */
  handleEditKey(e: KeyboardEvent): boolean {
    const ctrl = e.ctrlKey || e.metaKey;
    if (ctrl || e.altKey) return false;
    // While a drag is in progress only Esc (cancel) applies; other edits would
    // interleave with the drag's preview and scramble the undo history.
    if ((this.dragging || this.gestureActive) && e.key !== 'Escape') return GESTURE_KEYS.has(e.key);
    switch (e.key) {
      case 'Escape':
        // Chief: Cancel Selection / Previous Command. With nothing to cancel,
        // Esc activates the previously used tool (Shift+Esc the next one).
        // An edit sub-mode (Copy/Paste...) takes it first: back to Main Edit Mode.
        if (this.cancelPending()) return true;
        for (const hook of this.escHooks) {
          try {
            if (hook()) return true;
          } catch (err) {
            console.error(err);
          }
        }
        if (this.sel.length) {
          this.setSelection(null);
          return true;
        }
        // A held Esc changes the tool once (a held key runs once): its auto-repeats are used up here.
        if (e.repeat) return true;
        if (this.stepToolHistory(e.shiftKey ? 1 : -1)) return true;
        if (this.toolId !== 'select') {
          this.app.setTool('select');
          return true;
        }
        return false;
      case 'Delete':
      case 'Backspace':
        if (!this.sel.length) return false;
        this.deleteSelection();
        return true;
      case 'ArrowLeft':
      case 'ArrowRight':
      case 'ArrowUp':
      case 'ArrowDown': {
        if (!this.sel.length) {
          // Chief: with nothing selected an arrow key scrolls the view by the Arrow Key Scroll Distance (12", 300 mm).
          const s = isMetric() ? 300 / 25.4 : 12;
          const pan = { ArrowLeft: v(-s, 0), ArrowRight: v(s, 0), ArrowUp: v(0, -s), ArrowDown: v(0, s) }[e.key];
          this.origin = v(this.origin.x + pan.x, this.origin.y + pan.y);
          this.requestDraw();
          return true;
        }
        // Chief's Nudge: one Snap Grid Unit; Shift (Nudge Further) one Reference Grid step.
        const s = e.shiftKey ? refGridSize() : Number(this.app.prefs.get('grid')) || 1;
        const d = { ArrowLeft: v(-s, 0), ArrowRight: v(s, 0), ArrowUp: v(0, -s), ArrowDown: v(0, s) }[e.key];
        this.translateSelection(d);
        return true;
      }
      case 'r':
      case 'R':
        // Chief has no rotate key (use the rotate handle or Transform/Replicate); the Classic hotkey preset keeps R / Shift+R.
        if (this.app.prefs.get('hotkeyPreset') !== 'classic' || !this.sel.length) return false;
        return this.rotateSelection(e.shiftKey ? -Math.PI / 2 : Math.PI / 2);
    }
    return false;
  }

  /** True while a select-tool drag (move, handle, corner) holds a store preview. */
  get dragging(): boolean {
    const p = this.pending;
    return !!p && 'session' in p && !!p.session;
  }

  /** Cancel an in-progress drag/marquee. Returns true if there was one. */
  cancelPending(): boolean {
    // Paste mode's preview is dropped too (a command must never see or save it); it reappears on the next move.
    if (this.pasteMode?.delta && this.app.store.previewing) {
      this.app.store.cancelPreview();
      this.pasteMode = { delta: null, created: [] };
    }
    const p = this.pending;
    if (!p) return false;
    this.pending = null;
    if ('session' in p && p.session) this.app.store.cancelPreview();
    this.requestDraw();
    return true;
  }

  // ---------------------------------------------------------------- editing operations

  deleteSelection(): void {
    const sel = [...this.sel];
    if (!sel.length) return;
    this.app.store.commit((d) => {
      for (const r of sel) entityTypes.get(r.type)?.remove?.(d, r.id);
    }, 'Delete');
    this.setSelection(null);
  }

  /** The refs plus everything that follows them (EntityType.followers, e.g. room tags of moved walls). */
  withFollowers(refs: EntityRef[]): EntityRef[] {
    const out = [...refs];
    const keys = new Set(refs.map(refKey));
    for (const t of entityTypes.all()) {
      if (!t.followers) continue;
      let extra: EntityRef[] = [];
      try {
        extra = t.followers(this.app, refs);
      } catch (err) {
        console.error(err);
      }
      for (const r of extra) {
        const k = refKey(r);
        if (keys.has(k)) continue;
        keys.add(k);
        out.push(r);
      }
    }
    return out;
  }

  translateSelection(delta: Vec2): void {
    const sel = this.withFollowers([...this.sel]);
    this.app.store.commit((d) => {
      for (const r of sel) entityTypes.get(r.type)?.translate?.(d, r.id, delta, sel);
    }, 'Move');
  }

  /** Rotate the selection about its center (radians, clockwise on screen). */
  rotateSelection(angle: number): boolean {
    const own = this.sel.filter((r) => entityTypes.get(r.type)?.rotate);
    if (!own.length) return false;
    const c = refsCenter(this.prims, own);
    if (!c) return false;
    const sel = this.withFollowers(own).filter((r) => entityTypes.get(r.type)?.rotate);
    this.app.store.commit((d) => {
      for (const r of sel) entityTypes.get(r.type)!.rotate!(d, r.id, angle, c);
    }, 'Rotate');
    return true;
  }

  copySelection(): boolean {
    const items: Clipboard['items'] = [];
    const selection = [...this.sel];
    for (const r of selection) {
      const t = entityTypes.get(r.type);
      if (!t?.copy || !t.paste) continue;
      const data = t.copy(this.app, r.id, selection);
      if (data !== undefined && data !== null) items.push({ type: r.type, data: JSON.parse(JSON.stringify(data)), layer: layerOverride(this.app.store.data, r) });
    }
    if (!items.length) return false;
    this.clipboard = { levelId: this.app.levelId, items, center: refsCenter(this.prims, selection) };
    this.pasteCount = 0;
    return true;
  }

  // --- Paste mode (Chief [M p.198]): Edit > Paste turns it on; a click places the clipboard there.

  private pasteMode: { delta: Vec2 | null; created: EntityRef[] } | null = null;

  /** Edit > Paste: start Paste mode (the clipboard follows the pointer; click to place, Esc cancels). */
  beginPasteMode(): void {
    if (!this.clipboard?.items.length) return;
    this.app.setTool('paste-mode');
  }

  /** @internal paste-mode tool */
  pasteModeStart(): void {
    this.pasteMode = { delta: null, created: [] };
  }

  /** @internal paste-mode tool: show the clipboard with its centre at `p` (a preview, nothing committed). */
  pasteModeMove(p: Vec2): void {
    const pm = this.pasteMode;
    const clip = this.clipboard;
    if (!pm || !clip) return;
    const grid = Number(this.app.prefs.get('grid')) || 1;
    const c = clip.center ?? p;
    const delta = v(Math.round((p.x - c.x) / grid) * grid, Math.round((p.y - c.y) / grid) * grid);
    if (pm.delta && pm.delta.x === delta.x && pm.delta.y === delta.y) return;
    const store = this.app.store;
    if (store.previewing) store.cancelPreview();
    store.beginPreview();
    const created: EntityRef[] = [];
    try {
      store.preview((d) => {
        for (const it of clip.items) {
          const t = entityTypes.get(it.type);
          const id = t?.paste?.(d, JSON.parse(JSON.stringify(it.data)), this.app.levelId, delta);
          if (id) created.push({ type: it.type, id });
          if (id && it.layer) (d.objectLayers ??= {})[`${it.type}:${id}`] = it.layer;
        }
      });
    } catch (err) {
      console.error(err);
    }
    pm.delta = delta;
    pm.created = created;
  }

  /** @internal paste-mode tool: commit the copy where it is shown. Returns the new objects. */
  pasteModeCommit(): EntityRef[] {
    const pm = this.pasteMode;
    const store = this.app.store;
    if (!pm || !store.previewing) return [];
    store.endPreview('Paste');
    this.pasteMode = { delta: null, created: [] };
    return this.living(pm.created);
  }

  /** @internal paste-mode tool: drop the preview. */
  pasteModeCancel(): void {
    if (this.pasteMode && this.app.store.previewing) this.app.store.cancelPreview();
    this.pasteMode = null;
  }

  get canPaste(): boolean {
    return !!this.clipboard?.items.length;
  }

  paste(): void {
    const clip = this.clipboard;
    if (!clip) return;
    this.pasteCount += 1;
    const sameLevel = clip.levelId === this.app.levelId;
    const off = sameLevel ? 24 * this.pasteCount : 0;
    const delta = v(off, off);
    const created: EntityRef[] = [];
    this.app.store.commit((d) => {
      for (const it of clip.items) {
        const t = entityTypes.get(it.type);
        const id = t?.paste?.(d, JSON.parse(JSON.stringify(it.data)), this.app.levelId, delta);
        if (id) created.push({ type: it.type, id });
        if (id && it.layer) (d.objectLayers ??= {})[`${it.type}:${id}`] = it.layer;
      }
    }, 'Paste');
    this.setSelection(this.living(created));
  }

  duplicate(): void {
    const saved = this.clipboard;
    const savedCount = this.pasteCount;
    if (this.copySelection()) this.paste();
    this.clipboard = saved;
    this.pasteCount = savedCount;
  }

  cut(): void {
    if (this.copySelection()) {
      this.deleteSelection();
      this.pasteCount = -1; // paste back in place first
    }
  }

  /** Select everything selectable on the current level (rooms excluded). */
  selectAll(): void {
    const seen = new Set<string>();
    const out: EntityRef[] = [];
    for (const p of this.prims) {
      if (!p.ref || (p.pick ?? 0) <= 0) continue;
      const k = refKey(p.ref);
      if (seen.has(k)) continue;
      seen.add(k);
      out.push(p.ref);
    }
    this.setSelection(out);
  }

  private exists(r: EntityRef): boolean {
    const t = entityTypes.get(r.type);
    try {
      return !!t && t.exists(this.app, r.id);
    } catch {
      return false;
    }
  }

  /**
   * The refs that still exist, once each; one that walls merged into another
   * (Auto Merge Collinear Walls) became part of is the ref of what it became
   * part of (the entity type's mergedId). Call right after the change that
   * merged them (the store remembers the merges of the last change only).
   */
  living(refs: readonly EntityRef[]): EntityRef[] {
    const out: EntityRef[] = [];
    const seen = new Set<string>();
    for (const r of refs) {
      let ref: EntityRef | null = r;
      if (!this.exists(r)) {
        let id: string | undefined;
        try {
          id = entityTypes.get(r.type)?.mergedId?.(this.app, r.id);
        } catch {
          id = undefined;
        }
        ref = id !== undefined && this.exists({ type: r.type, id }) ? { type: r.type, id } : null;
      }
      if (ref && !seen.has(refKey(ref))) {
        seen.add(refKey(ref));
        out.push(ref);
      }
    }
    return out;
  }

  private validateSelection(): void {
    if (!this.sel.every((r) => this.exists(r))) this.setSelection(this.living(this.sel));
    if (this.hover && !entityTypes.get(this.hover.type)?.exists(this.app, this.hover.id)) this.hover = null;
  }

  // ---------------------------------------------------------------- the select tool

  /** Every entity a click at p could select, best first (rankHits with Chief's Snap Distance, which a click never reaches past). */
  private hitsAt(p: Vec2, filter?: (ref: EntityRef) => boolean): Prim[] {
    const prims = filter ? this.prims.filter((pr) => pr.ref && filter(pr.ref)) : this.prims;
    const px = this.snapPixels();
    return rankHits(prims, p, Math.min(PICK_PX, px) / this.zoom, this.zoom, px / this.zoom);
  }

  private hitAt(p: Vec2): Prim | null {
    return this.hitsAt(p)[0] ?? null;
  }

  /**
   * The object a click at plan point p selects, as Select Objects picks it:
   * within the Snap Distance (12 screen px by default), selectable objects
   * by priority, then the nearest, rooms only as background. `filter`
   * restricts the candidates (e.g. walls only for a wall tool's click).
   */
  pickAt(p: Vec2, filter?: (ref: EntityRef) => boolean): EntityRef | null {
    return this.hitsAt(p, filter)[0]?.ref ?? null;
  }

  /** Every object a click at p could select, best first (Select Next Object cycles them). */
  pickAllAt(p: Vec2): EntityRef[] {
    return this.hitsAt(p).map((pr) => pr.ref!);
  }

  // --- Agent E: Chief edit handles -------------------------------------------

  /** Screen centre of the selection (the move handle; resize pointers point away from it). */
  private selectionCenter(): Vec2 | null {
    if (!this.sel.length) return null;
    if (this.sel.length === 1) {
      const r = this.sel[0];
      const c = entityCenter(this.app, r.type, r.id);
      if (c) return c;
      return refsCenter(this.prims, [r]);
    }
    const b = this.selectionBounds();
    return b ? v((b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2) : null;
  }

  /** Bounds of the selected entities' (non-text, selectable) prims. */
  private selectionBounds(): Rect | null {
    const keys = new Set(this.sel.map(refKey));
    return primBounds(this.prims.filter((p) => p.ref && p.k !== 'text' && (p.pick ?? 0) > 0 && keys.has(refKey(p.ref))));
  }

  /**
   * The edit handles of the selection, as Chief shows them: the entity's own
   * handles plus extra ones from `handleProviders`, a move handle at the
   * centre, and for a multi-selection a move and a rotate handle for the group.
   */
  private handles(): PlanHandle[] {
    if (!this.sel.length) return [];
    if (this.sel.length > 1) return this.groupHandles();
    const r = this.sel[0];
    const t = entityTypes.get(r.type);
    let hs: PlanHandle[] = [];
    try {
      hs = [...(t?.handles?.(this.app, r.id) ?? []), ...(handleProviders.get(r.type)?.(this.app, r.id) ?? [])];
    } catch (err) {
      console.error(err);
      return [];
    }
    // Rooms (pick <= 0 backgrounds) have no move handle; everything movable does.
    const movable = !!(t?.drag || t?.translate) && r.type !== 'room';
    if (movable && !hs.some((h) => h.kind === 'move')) {
      const c = this.selectionCenter();
      if (c) hs.push({ p: c, kind: 'move', drag: (_a, start) => this.moveSession(r, start) as DragSession });
    }
    return hs;
  }

  private groupHandles(): PlanHandle[] {
    const b = this.selectionBounds();
    if (!b) return [];
    const c = v((b.minX + b.maxX) / 2, (b.minY + b.maxY) / 2);
    const first = this.sel[0];
    const hs: PlanHandle[] = [{ p: c, kind: 'move', drag: (_a, start) => this.moveSession(first, start) as DragSession }];
    const rotatable = this.sel.filter((r) => entityTypes.get(r.type)?.rotate);
    if (rotatable.length) {
      hs.push({
        p: v(c.x, b.minY - ROTATE_OFFSET_PX / this.zoom),
        kind: 'rotate',
        drag: (_a, start) => {
          const own = this.withFollowers(rotatable).filter((r) => entityTypes.get(r.type)?.rotate);
          const a0 = Math.atan2(start.y - c.y, start.x - c.x);
          let applied = 0;
          return {
            move: (p) => {
              let ang = Math.atan2(p.y - c.y, p.x - c.x) - a0;
              // Allowed Angles (15°); Shift 45°/90°, Ctrl (or Angle Snaps off) unrestricted.
              const ha = holdAngles(this.app.prefs.get('snapAngles') === false, Math.PI / 12);
              if (!ha.free && ha.step) ang = Math.round(ang / ha.step) * ha.step;
              const step = ang - applied;
              if (Math.abs(step) < 1e-9) return;
              const d = this.app.store.data;
              for (const r of own) entityTypes.get(r.type)!.rotate!(d, r.id, step, c);
              applied = ang;
            },
          };
        },
      });
    }
    return hs;
  }

  /** Handles with their screen positions, stacked ones hidden (Chief). */
  private visibleHandles(): { h: PlanHandle; s: Vec2 }[] {
    const px = handlePixels(editPrefs(this.app.prefs).handleSize);
    return hideStacked(
      this.handles().map((h) => ({ h, s: this.planToScreen(h.p) })),
      px,
    );
  }

  private handleAt(screen: Vec2): Handle | null {
    let best: Handle | null = null;
    let bestD = handlePixels(editPrefs(this.app.prefs).handleSize) / 2 + 3;
    for (const { h, s } of this.visibleHandles()) {
      const d = Math.max(Math.abs(s.x - screen.x), Math.abs(s.y - screen.y));
      if (d <= bestD) {
        best = h;
        bestD = d;
      }
    }
    return best;
  }

  /** The pointer of the active tool: Chief's arrow for Select Objects, a cross with the tool's icon for drawing tools. */
  private toolPointer(): string {
    const t = this.currentTool();
    if (this.toolId === 'select') return t?.cursor && t.cursor !== 'default' ? t.cursor : 'default';
    if (t?.cursor && t.cursor !== 'crosshair') return t.cursor;
    return toolCursor(t?.icon);
  }

  /** @internal select tool */
  selectDown(e: ToolPointer): void {
    // A drag whose release never arrived must not leave its preview open.
    if (this.pending) this.cancelPending();
    for (const o of overlays.sorted()) {
      try {
        if (o.click?.(this.app, e)) {
          this.requestDraw();
          return;
        }
      } catch (err) {
        console.error(err);
      }
    }
    const handle = this.handleAt(e.screen);
    if (handle) {
      this.pending = { kind: 'handle', handle, start: e.p, startScreen: e.screen };
      return;
    }
    const hit = this.hitAt(e.p);
    const hitRef = hit?.ref ?? null;
    this.selectClick = e.p;
    const mod: SelectMod = e.ctrl ? 'toggle' : e.shift ? 'add' : 'replace';
    if (mod === 'replace') {
      for (const hook of this.pressHooks) {
        let begin: (() => DragSession | null) | null = null;
        try {
          begin = hook(this.app, e, hitRef);
        } catch (err) {
          console.error(err);
        }
        if (begin) {
          this.pending = { kind: 'hook', begin, hit: hitRef, start: e.p, startScreen: e.screen };
          return;
        }
      }
    }
    if (hit && hitRef && (hit.pick ?? 0) > 0 && mod === 'replace') {
      const wasSelected = this.isSelected(hitRef);
      if (!wasSelected) this.setSelection(hitRef);
      this.pending = { kind: 'move', ref: hitRef, start: e.p, startScreen: e.screen, wasSelected };
      return;
    }
    // Empty space or a room, or Shift / Ctrl on anything: a drag is a marquee
    // (Chief: Shift adds, Ctrl toggles); a click selects, adds or toggles the hit.
    this.pending = { kind: 'marquee', hit: hitRef, mod, start: e.p, startScreen: e.screen };
  }

  /** The selection after adding (Shift/Ctrl) or toggling (Ctrl) `refs`. */
  private modSelect(refs: EntityRef[], mod: SelectMod): EntityRef[] {
    if (mod === 'replace') return refs;
    if (mod === 'add') return [...this.sel, ...refs.filter((r) => !this.isSelected(r))];
    const keys = new Set(refs.map(refKey));
    return [...this.sel.filter((r) => !keys.has(refKey(r))), ...refs.filter((r) => !this.isSelected(r))];
  }

  /** @internal select tool */
  selectMove(e: ToolPointer): void {
    const pend = this.pending;
    if (!pend) {
      const h = this.handleAt(e.screen);
      const hit = h ? null : this.hitAt(e.p);
      const ref = hit && (hit.pick ?? 0) > 0 ? hit.ref ?? null : null;
      if (!sameRef(ref, this.hover) || (!ref && this.hover)) {
        this.hover = ref;
        this.requestDraw();
      }
      if (h) {
        const c = this.selectionCenter();
        this.canvas.style.cursor = handleCursor(h, this.planToScreen(h.p), c ? this.planToScreen(c) : null);
      } else this.canvas.style.cursor = this.toolPointer();
      return;
    }
    const moved = Math.hypot(e.screen.x - pend.startScreen.x, e.screen.y - pend.startScreen.y) > DRAG_THRESHOLD_PX;
    if (pend.kind === 'marquee') {
      if (!moved && !pend.rect) return;
      pend.rect = {
        minX: Math.min(pend.start.x, e.p.x),
        minY: Math.min(pend.start.y, e.p.y),
        maxX: Math.max(pend.start.x, e.p.x),
        maxY: Math.max(pend.start.y, e.p.y),
      };
      return;
    }
    const store = this.app.store;
    if (pend.session === undefined) {
      if (!moved) return;
      store.beginPreview();
      let session: DragSession | null = null;
      try {
        if (pend.kind === 'handle') session = pend.handle.drag(this.app, pend.start);
        else if (pend.kind === 'hook') session = pend.begin();
        else session = this.moveSession(pend.ref, pend.start);
      } catch (err) {
        console.error(err);
      }
      pend.session = session;
      if (!pend.session) {
        store.cancelPreview();
        this.pending = null;
        return;
      }
      this.hover = null;
    }
    const s = pend.session;
    if (s) store.preview(() => s.move(e.p, e));
  }

  /** @internal select tool */
  selectUp(_e: ToolPointer): void {
    const pend = this.pending;
    this.pending = null;
    if (!pend) return;
    const store = this.app.store;
    if ((pend.kind === 'handle' || pend.kind === 'hook' || pend.kind === 'move') && pend.session) {
      const s = pend.session;
      if (s.end) store.preview(() => s.end!());
      store.endPreview(pend.kind === 'move' ? 'Move' : pend.kind === 'handle' ? 'Edit Handle' : undefined);
      return;
    }
    if (pend.kind === 'hook') {
      // A click without dragging: select what was under the mouse.
      this.setSelection(pend.hit);
      return;
    }
    if (pend.kind === 'move') {
      if (pend.wasSelected && this.sel.length > 1) this.setSelection(pend.ref);
      return;
    }
    if (pend.kind === 'marquee') {
      if (pend.rect) {
        // Preferences > Edit > Marquee Select (Chief: Select Contained by default; not the drag direction).
        const mode = editPrefs(this.app.prefs).marquee;
        let refs: EntityRef[];
        if (mode === 'center') {
          const r = pend.rect;
          const byRef = new Map<string, { ref: EntityRef; prims: Prim[] }>();
          for (const p of this.prims) {
            if (!p.ref) continue;
            const k = refKey(p.ref);
            let entry = byRef.get(k);
            if (!entry) byRef.set(k, (entry = { ref: p.ref, prims: [] }));
            entry.prims.push(p);
          }
          refs = [];
          for (const entry of byRef.values()) {
            const b = primBounds(entry.prims);
            if (!b) continue;
            const cx = (b.minX + b.maxX) / 2;
            const cy = (b.minY + b.maxY) / 2;
            if (cx >= r.minX && cx <= r.maxX && cy >= r.minY && cy <= r.maxY) refs.push(entry.ref);
          }
        } else refs = primsInRect(this.prims, pend.rect, mode === 'intersected' ? 'crossing' : 'window', this.zoom);
        // Rooms (pick <= 0) are backgrounds: only take them when fully enclosed.
        if (mode !== 'contained') {
          const inside = new Set(primsInRect(this.prims, pend.rect, 'window', this.zoom).map(refKey));
          const bg = new Set(this.prims.filter((p) => p.ref && (p.pick ?? 0) <= 0).map((p) => refKey(p.ref!)));
          refs = refs.filter((r) => !bg.has(refKey(r)) || inside.has(refKey(r)));
        }
        this.setSelection(this.modSelect(refs, pend.mod));
      } else if (pend.hit) {
        this.setSelection(this.modSelect([pend.hit], pend.mod));
      } else if (pend.mod === 'replace') this.setSelection(null);
    }
  }

  /** @internal select tool */
  selectDoubleClick(e: ToolPointer): void {
    const hit = this.hitAt(e.p);
    if (!hit?.ref) return;
    if (!this.isSelected(hit.ref)) this.setSelection(hit.ref);
    // Chief: double-click = Open Object (the type's own dialog, else its Specification dialog).
    openSpecDialog(this.app, [hit.ref]);
  }

  private moveSession(ref: EntityRef, start: Vec2): DragSession | null {
    if (this.sel.length === 1) {
      const t = entityTypes.get(ref.type);
      if (t?.drag) {
        const s = t.drag(this.app, ref.id, start);
        if (s) return s;
      }
    }
    const sel = this.withFollowers(this.sel).filter((r) => entityTypes.get(r.type)?.translate);
    if (!sel.length) return null;
    return translateDrag(this.app, sel, start);
  }

  // ---------------------------------------------------------------- status

  updateStatus(): void {
    const t = this.currentTool();
    let hint = '';
    try {
      hint = t?.hint?.(this.app) ?? t?.label ?? '';
    } catch {
      hint = t?.label ?? '';
    }
    const coords = `X ${formatLength(this.mouse.x)}  Y ${formatLength(this.mouse.y)}`;
    this.onStatus(hint, coords);
  }

  // ---------------------------------------------------------------- drawing

  private resize(): void {
    const parent = this.canvas.parentElement!;
    const dpr = window.devicePixelRatio || 1;
    const w = parent.clientWidth;
    const h = parent.clientHeight;
    this.canvas.width = Math.max(1, Math.round(w * dpr));
    this.canvas.height = Math.max(1, Math.round(h * dpr));
    this.canvas.style.width = `${w}px`;
    this.canvas.style.height = `${h}px`;
    if (!this.hasFitted && w > 0 && h > 0) this.fitToPlan();
    this.requestDraw();
  }

  private viewport(): { zoom: number; origin: Vec2 } {
    return { zoom: this.zoom, origin: this.origin };
  }

  // --- Agent E: Chief Architect plan drawing ----------------------------------

  /** Colour mapping for a dark Plan/Detail Background (black lines draw light), or undefined on a light one. */
  private ink(vc: ViewColors, ep: EditPrefs): ((c: string) => string) | undefined {
    const dark = isDarkColor(vc.planBackground);
    if (!dark && ep.color) return undefined;
    const key = `${vc.planBackground}|${ep.color}`;
    if (this.inkCache?.bg !== key) this.inkCache = { bg: key, map: new Map() };
    const cache = this.inkCache.map;
    const bg = vc.planBackground;
    return (c: string): string => {
      let r = cache.get(c);
      if (r === undefined) {
        r = ep.color ? c : grayscale(c);
        if (dark) r = planInk(r, bg);
        cache.set(c, r);
      }
      return r;
    };
  }

  private draw(): void {
    const ctx = this.ctx;
    const dpr = window.devicePixelRatio || 1;
    const W = this.canvas.width / dpr;
    const H = this.canvas.height / dpr;
    const vc = viewColors(this.app.prefs);
    const ep = editPrefs(this.app.prefs);
    beginFrame(ctx, dpr);
    ctx.fillStyle = vc.planBackground;
    ctx.fillRect(0, 0, W, H);
    if (this.app.prefs.get('showGrid')) this.drawGrid(W, H, vc);

    const vp = this.viewport();
    const ink = this.ink(vc, ep);
    const { prims, ghosts } = this.displayList();
    const onImageLoad = (): void => this.requestDraw();
    // The floor below is Chief's Reference Display: outlines in the reference colour.
    renderPrims(ctx, prims, vp, { reference: (p) => ghosts.has(p), referenceColor: vc.reference, mapColor: ink, onImageLoad });

    const selKeys = new Set(this.sel.map(refKey));
    if (this.hover && !selKeys.has(refKey(this.hover)) && !this.dragging) {
      const hk = refKey(this.hover);
      const hover = ink ? ink(HOVER_COLOR) : HOVER_COLOR;
      renderPrims(
        ctx,
        prims.filter((p) => p.ref && refKey(p.ref) === hk),
        vp,
        { highlight: hover, highlightAlpha: 0.75, highlightFill: hover, highlightFillAlpha: 0.06 },
      );
    }
    if (selKeys.size) {
      // Chief's Selection Line and Selection Fill (colour + opacity).
      // The fill is composited once, so overlapping parts of a symbol don't stack up darker.
      const selPrims = prims.filter((p) => p.ref && selKeys.has(refKey(p.ref)));
      const sel: RenderOptions = {
        highlight: vc.selectionLine,
        highlightAlpha: vc.selectionLineOpacity,
        highlightFill: vc.selectionFill,
        highlightFillAlpha: 1,
      };
      const hasFill = vc.selectionFillOpacity > 0 && selPrims.some((p) => (p.k === 'poly' || p.k === 'arc') && !!p.fill);
      const off = hasFill ? this.scratchCanvas() : null;
      const octx = off?.getContext('2d');
      if (off && octx) {
        octx.setTransform(1, 0, 0, 1, 0, 0);
        octx.clearRect(0, 0, off.width, off.height);
        beginFrame(octx, dpr);
        renderPrims(octx, selPrims, vp, { ...sel, part: 'fill' });
        ctx.save();
        ctx.setTransform(1, 0, 0, 1, 0, 0);
        ctx.globalAlpha = vc.selectionFillOpacity;
        ctx.drawImage(off, 0, 0);
        ctx.restore();
      }
      renderPrims(ctx, selPrims, vp, { ...sel, part: 'line' });
    }

    // Decorations from the selected entity and the active tool (not layer-filtered).
    // Several selected items get one overall size instead of a pile of dimensions.
    const deco = new DrawingBuilder('overlay');
    if (this.sel.length === 1) {
      const r = this.sel[0];
      this.boundingBoxOverlay(deco, r, vc);
      try {
        entityTypes.get(r.type)?.overlay?.(this.app, r.id, deco);
      } catch (err) {
        console.error(err);
      }
    } else if (this.sel.length > 1) {
      this.selectionBoundsOverlay(deco, prims, selKeys, vc);
    }
    for (const o of overlays.sorted()) {
      try {
        o.draw(this.app, deco);
      } catch (err) {
        console.error(err);
      }
    }
    try {
      this.currentTool()?.overlay?.(this.app, deco);
    } catch (err) {
      console.error(err);
    }
    // Overlays drawn in "the selection colour" by features (temporary dimensions...) follow the user's Selection Line.
    const decoColor = (c: string): string => (SELECTION_ALIASES.has(c.toLowerCase()) ? vc.selectionLine : ink ? ink(c) : c);
    renderPrims(ctx, deco.prims, vp, { mapColor: decoColor, onImageLoad });

    const pend = this.pending;
    if (pend?.kind === 'marquee' && pend.rect) this.drawMarquee(pend.rect, ep.marquee === 'intersected', vc);
    if (!pend || !('session' in pend) || !pend.session) {
      this.drawHandles(vc, ep);
      this.drawStartEnd(vc, ep);
    }
    this.drawCameraMarker();
    this.drawSnapIndicator(vc);
    this.drawCrosshairs(W, H, vc, ep);
    this.drawAxes(H, ep);
  }

  /**
   * Coordinate System Indicator (View menu) [M p.176]: the Floating Axes
   * Indicator in the lower-left corner (X red, Y green, 40 px), axes fixed at
   * the origin, and an origin crosshair. Screen-only, never printed.
   */
  private drawAxes(H: number, ep: EditPrefs): void {
    const ctx = this.ctx;
    const axis = (o: Vec2, dx: number, dy: number, color: string, label: string): void => {
      ctx.strokeStyle = color;
      ctx.fillStyle = color;
      ctx.beginPath();
      ctx.moveTo(o.x, o.y);
      ctx.lineTo(o.x + dx, o.y + dy);
      ctx.stroke();
      const len = Math.hypot(dx, dy) || 1;
      const ux = dx / len;
      const uy = dy / len;
      const tip = v(o.x + dx, o.y + dy);
      ctx.beginPath();
      ctx.moveTo(tip.x, tip.y);
      ctx.lineTo(tip.x - ux * 7 - uy * 3.5, tip.y - uy * 7 + ux * 3.5);
      ctx.lineTo(tip.x - ux * 7 + uy * 3.5, tip.y - uy * 7 - ux * 3.5);
      ctx.closePath();
      ctx.fill();
      ctx.fillText(label, tip.x + ux * 9 - 3, tip.y + uy * 9 + 4);
    };
    ctx.save();
    ctx.lineWidth = 1.5;
    ctx.setLineDash([]);
    ctx.font = 'bold 11px Segoe UI, Arial, sans-serif';
    if (ep.axesFloating) {
      // Plan y runs down the screen, so the Y axis points down.
      const o = v(16.5, H - 58.5);
      axis(o, 40, 0, '#d8392b', 'X');
      axis(o, 0, 40, '#2e9a3a', 'Y');
    }
    const origin = this.planToScreen(v(0, 0));
    if (ep.axesFixed) {
      axis(origin, 40, 0, '#d8392b', 'X');
      axis(origin, 0, 40, '#2e9a3a', 'Y');
    }
    if (ep.axesOrigin) {
      ctx.strokeStyle = '#2a78d6';
      ctx.beginPath();
      ctx.moveTo(origin.x - 10, origin.y);
      ctx.lineTo(origin.x + 10, origin.y);
      ctx.moveTo(origin.x, origin.y - 10);
      ctx.lineTo(origin.x, origin.y + 10);
      ctx.stroke();
    }
    ctx.restore();
  }

  private scratch: HTMLCanvasElement | null = null;

  /** An offscreen canvas the size of the plan canvas (selection fill compositing). */
  private scratchCanvas(): HTMLCanvasElement | null {
    if (typeof document === 'undefined') return null;
    const c = (this.scratch ??= document.createElement('canvas'));
    if (c.width !== this.canvas.width || c.height !== this.canvas.height) {
      c.width = this.canvas.width;
      c.height = this.canvas.height;
    }
    return c;
  }

  /** A thin dashed box round a selected library object (its width x depth, turned with it). */
  private boundingBoxOverlay(d: DrawingBuilder, r: EntityRef, vc: ViewColors): void {
    if (r.type !== 'object') return;
    const o = this.app.store.object(r.id);
    if (!o) return;
    const c = Math.cos(o.rotation);
    const s = Math.sin(o.rotation);
    const at = (x: number, y: number): Vec2 => v(o.x + x * c - y * s, o.y + x * s + y * c);
    const w = o.width / 2;
    const h = o.depth / 2;
    d.polygon([at(-w, -h), at(w, -h), at(w, h), at(-w, h)], { stroke: { color: withAlpha(vc.selectionLine, 0.85), width: 1, dash: [4, 3] } });
  }

  /** A dashed box around a multi-selection with its overall width and depth. */
  private selectionBoundsOverlay(d: DrawingBuilder, prims: Prim[], selKeys: Set<string>, vc: ViewColors): void {
    const b = primBounds(prims.filter((p) => p.ref && p.k !== 'text' && (p.pick ?? 0) > 0 && selKeys.has(refKey(p.ref))));
    if (!b) return;
    const px = 1 / Math.max(this.zoom, 0.02);
    const color = vc.selectionLine;
    d.polygon(
      [
        { x: b.minX, y: b.minY },
        { x: b.maxX, y: b.minY },
        { x: b.maxX, y: b.maxY },
        { x: b.minX, y: b.maxY },
      ],
      { stroke: { color, width: 1, dash: [4, 3] } },
    );
    const label = { px: 11, color, bg: withAlpha(vc.planBackground, 0.92) } as const;
    const top = b.maxY + 18 * px;
    this.tempDimension(d, { x: b.minX, y: top }, { x: b.maxX, y: top }, color, px);
    d.text({ x: (b.minX + b.maxX) / 2, y: top }, formatLength(b.maxX - b.minX), label);
    const left = b.minX - 18 * px;
    this.tempDimension(d, { x: left, y: b.minY }, { x: left, y: b.maxY }, color, px);
    d.text({ x: left, y: (b.minY + b.maxY) / 2 }, formatLength(b.maxY - b.minY), label);
  }

  /** A temporary dimension line with Chief's tick (slash) ends. */
  private tempDimension(d: DrawingBuilder, a: Vec2, b: Vec2, color: string, px: number): void {
    d.line(a, b, { color, width: 1 });
    const L = dist(a, b);
    if (L < 1e-9) return;
    const u = v((b.x - a.x) / L, (b.y - a.y) / L);
    const t = 4 * px;
    // 45° ticks across each end.
    const k = v((u.x - u.y) * t * 0.7071, (u.y + u.x) * t * 0.7071);
    for (const p of [a, b]) d.line(sub(p, k), add(p, k), { color, width: 1.25 });
  }

  /** Chief's reference grid: lines every 48" (1 m in metric plans), a darker line every fifth. */
  private drawGrid(W: number, H: number, vc: ViewColors): void {
    const ctx = this.ctx;
    const base = refGridSize();
    let step = base;
    while (step * this.zoom < 9) step *= 5;
    const major = step * 5;
    const fine = step === base && base * this.zoom >= 160 ? (isMetric() ? 100 / 25.4 : 12) : 0;
    const x1 = this.origin.x + W / this.zoom;
    const y1 = this.origin.y + H / this.zoom;
    ctx.save();
    ctx.lineWidth = 1;
    ctx.setLineDash([]);
    const lines = (every: number, keep: (n: number) => boolean, color: string, alpha = 1): void => {
      ctx.strokeStyle = color;
      ctx.globalAlpha = alpha;
      ctx.beginPath();
      for (let x = Math.floor(this.origin.x / every) * every; x <= x1; x += every) {
        if (!keep(x)) continue;
        const sx = Math.round((x - this.origin.x) * this.zoom) + 0.5;
        ctx.moveTo(sx, 0);
        ctx.lineTo(sx, H);
      }
      for (let y = Math.floor(this.origin.y / every) * every; y <= y1; y += every) {
        if (!keep(y)) continue;
        const sy = Math.round((y - this.origin.y) * this.zoom) + 0.5;
        ctx.moveTo(0, sy);
        ctx.lineTo(W, sy);
      }
      ctx.stroke();
    };
    const on = (n: number, every: number): boolean => Math.abs(n / every - Math.round(n / every)) < 1e-6;
    if (fine) lines(fine, (n) => !on(n, step), vc.referenceGrid, 0.5);
    lines(step, (n) => !on(n, major), vc.referenceGrid);
    lines(major, () => true, vc.referenceGridMajor);
    ctx.restore();
  }

  private drawMarquee(r: Rect, crossing: boolean, vc: ViewColors): void {
    const ctx = this.ctx;
    const a = this.planToScreen({ x: r.minX, y: r.minY });
    const b = this.planToScreen({ x: r.maxX, y: r.maxY });
    ctx.save();
    ctx.fillStyle = withAlpha(vc.selectionFill, Math.min(0.08, vc.selectionFillOpacity));
    ctx.strokeStyle = vc.selectionLine;
    ctx.setLineDash(crossing ? [6, 3] : [3, 3]);
    ctx.lineWidth = 1;
    ctx.fillRect(a.x, a.y, b.x - a.x, b.y - a.y);
    ctx.strokeRect(Math.round(a.x) + 0.5, Math.round(a.y) + 0.5, Math.round(b.x - a.x), Math.round(b.y - a.y));
    ctx.restore();
  }

  /**
   * Chief's edit handles: (2n+1) px squares for move (with a 4-arrow glyph)
   * and resize, a triangle pointing away from the object for rotate,
   * special handles in the Secondary Handle Fill and the selected edge's
   * handle in the Selected Edge Handle Fill. They never scale with zoom.
   */
  private drawHandles(vc: ViewColors, ep: EditPrefs): void {
    const items = this.visibleHandles();
    if (!items.length) return;
    const ctx = this.ctx;
    const n = handlePixels(ep.handleSize);
    const half = n / 2;
    const cPlan = this.selectionCenter();
    const cs = cPlan ? this.planToScreen(cPlan) : null;
    // The selected edge: the resize handle nearest the click that selected the object.
    let edge: PlanHandle | null = null;
    if (this.selectClick && this.sel.length === 1) {
      let best = Infinity;
      const click = this.planToScreen(this.selectClick);
      for (const { h, s } of items) {
        if (h.kind !== 'edge' || h.secondary || h.shape) continue;
        const d = dist(s, click);
        if (d < best) {
          best = d;
          edge = h;
        }
      }
    }
    ctx.save();
    ctx.setLineDash([]);
    ctx.lineWidth = 1;
    ctx.lineJoin = 'miter';
    ctx.strokeStyle = vc.selectionLine;
    for (const { h, s } of items) {
      const x = Math.round(s.x);
      const y = Math.round(s.y);
      ctx.fillStyle = h.secondary ? vc.secondaryHandleFill : h === edge ? vc.selectedEdgeHandleFill : vc.handleFill;
      ctx.beginPath();
      if (h.kind === 'rotate' || h.secondary) {
        // Triangle pointing away from the object's centre.
        let dx = 0;
        let dy = -1;
        if (cs && Math.hypot(s.x - cs.x, s.y - cs.y) > 1) {
          const L = Math.hypot(s.x - cs.x, s.y - cs.y);
          dx = (s.x - cs.x) / L;
          dy = (s.y - cs.y) / L;
        }
        const r = half + 1;
        ctx.moveTo(x + dx * r, y + dy * r);
        ctx.lineTo(x - dx * r * 0.7 - dy * r, y - dy * r * 0.7 + dx * r);
        ctx.lineTo(x - dx * r * 0.7 + dy * r, y - dy * r * 0.7 - dx * r);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        continue;
      }
      if (h.shape === 'diamond') {
        // A special handle (e.g. Chief's Electrical Connection handle): a diamond in the Secondary Handle Fill.
        const r = half + 1.5;
        ctx.fillStyle = vc.secondaryHandleFill;
        ctx.moveTo(x + 0.5, y + 0.5 - r);
        ctx.lineTo(x + 0.5 + r, y + 0.5);
        ctx.lineTo(x + 0.5, y + 0.5 + r);
        ctx.lineTo(x + 0.5 - r, y + 0.5);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
        continue;
      }
      ctx.rect(x - half + 0.5, y - half + 0.5, n - 1, n - 1);
      ctx.fill();
      ctx.stroke();
      if (h.kind === 'move') {
        // Tiny 4-headed arrow.
        const a = half - 1.5;
        const t = Math.max(1.5, a * 0.45);
        ctx.fillStyle = vc.selectionLine;
        ctx.beginPath();
        for (const [ux, uy] of [
          [1, 0],
          [-1, 0],
          [0, 1],
          [0, -1],
        ]) {
          ctx.moveTo(x + 0.5 + ux * a, y + 0.5 + uy * a);
          ctx.lineTo(x + 0.5 + ux * (a - t) - uy * t, y + 0.5 + uy * (a - t) + ux * t);
          ctx.lineTo(x + 0.5 + ux * (a - t) + uy * t, y + 0.5 + uy * (a - t) - ux * t);
          ctx.closePath();
        }
        ctx.fill();
        ctx.beginPath();
        ctx.moveTo(x + 0.5 - a + t, y + 0.5);
        ctx.lineTo(x + 0.5 + a - t, y + 0.5);
        ctx.moveTo(x + 0.5, y + 0.5 - a + t);
        ctx.lineTo(x + 0.5, y + 0.5 + a - t);
        ctx.stroke();
      }
    }
    ctx.restore();
  }

  /** "S" and "E" at the start and end of a selected wall (Preferences > Edit > Show Start and End Indicators). */
  private drawStartEnd(vc: ViewColors, ep: EditPrefs): void {
    if (!ep.startEndIndicators || this.sel.length !== 1 || this.sel[0].type !== 'wall') return;
    const w = this.app.store.wall(this.sel[0].id);
    if (!w) return;
    const a = this.planToScreen(w.a);
    const b = this.planToScreen(w.b);
    const L = dist(a, b);
    if (L < 24) return;
    const u = v((b.x - a.x) / L, (b.y - a.y) / L);
    const n = v(-u.y, u.x);
    const off = handlePixels(ep.handleSize) + 4;
    const ctx = this.ctx;
    ctx.save();
    ctx.font = `600 9px "Segoe UI", system-ui, sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = vc.selectionLine;
    ctx.fillText('S', a.x + u.x * off + n.x * off, a.y + u.y * off + n.y * off);
    ctx.fillText('E', b.x - u.x * off + n.x * off, b.y - u.y * off + n.y * off);
    ctx.restore();
  }

  private drawCameraMarker(): void {
    if (!this.cameraMarker) return;
    const ctx = this.ctx;
    const p = this.planToScreen(this.cameraMarker.p);
    ctx.save();
    ctx.translate(p.x, p.y);
    ctx.rotate(this.cameraMarker.heading);
    ctx.fillStyle = 'rgba(224,85,47,0.18)';
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.arc(0, 0, 60, -0.5, 0.5);
    ctx.closePath();
    ctx.fill();
    ctx.fillStyle = COLORS.camera;
    ctx.beginPath();
    ctx.moveTo(10, 0);
    ctx.lineTo(-6, -6);
    ctx.lineTo(-6, 6);
    ctx.closePath();
    ctx.fill();
    ctx.restore();
  }

  /**
   * Chief's object snap indicators (Snap Properties): Endpoint as a square,
   * a snap point as a diamond, On Object as a dot, all 7 px in the snap
   * colour; an angle snap shows a blue extension anchor (small circle) at
   * the point it is measured from and a dashed blue extension line.
   */
  private drawSnapIndicator(vc: ViewColors): void {
    const s = this.lastSnap;
    if (!s || s.kind === 'none' || s.kind === 'grid') return;
    const ctx = this.ctx;
    const p = this.planToScreen(s.point);
    const x = Math.round(p.x) + 0.5;
    const y = Math.round(p.y) + 0.5;
    const r = 3.5;
    ctx.save();
    ctx.setLineDash([]);
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = vc.snap;
    ctx.fillStyle = vc.snap;
    ctx.beginPath();
    if (s.kind === 'joint') {
      ctx.rect(x - r, y - r, r * 2, r * 2);
      ctx.stroke();
    } else if (s.kind === 'point') {
      ctx.moveTo(x, y - r - 1);
      ctx.lineTo(x + r + 1, y);
      ctx.lineTo(x, y + r + 1);
      ctx.lineTo(x - r - 1, y);
      ctx.closePath();
      ctx.stroke();
    } else if (s.kind === 'wall') {
      ctx.arc(x, y, 2.5, 0, Math.PI * 2);
      ctx.fill();
    } else if (s.kind === 'angle') {
      const from = this.lastSnapFrom;
      ctx.strokeStyle = vc.extension;
      ctx.lineWidth = 1;
      if (from) {
        const f = this.planToScreen(from);
        const L = dist(f, p);
        ctx.arc(f.x, f.y, 3.5, 0, Math.PI * 2);
        ctx.stroke();
        if (L > 1) {
          // The extension line runs on past the pointer along the snapped angle.
          const ux = (p.x - f.x) / L;
          const uy = (p.y - f.y) / L;
          ctx.beginPath();
          ctx.setLineDash([4, 3]);
          ctx.moveTo(p.x, p.y);
          ctx.lineTo(p.x + ux * 60, p.y + uy * 60);
          ctx.stroke();
        }
      }
    }
    ctx.restore();
  }

  /** Blue crosshairs at the pointer (View > Crosshairs; colour and size in Preferences). */
  private drawCrosshairs(W: number, H: number, vc: ViewColors, ep: EditPrefs): void {
    if (!ep.crosshairs || !this.pointerInside || this.pan) return;
    const p = this.planToScreen(this.mouse);
    const x = Math.round(p.x) + 0.5;
    const y = Math.round(p.y) + 0.5;
    const reach = (Math.max(W, H) * ep.crosshairSize) / 100;
    const ctx = this.ctx;
    ctx.save();
    ctx.strokeStyle = vc.crosshair;
    ctx.lineWidth = 1;
    ctx.globalAlpha = 0.85;
    ctx.setLineDash([]);
    ctx.beginPath();
    ctx.moveTo(Math.max(0, x - reach), y);
    ctx.lineTo(Math.min(W, x + reach), y);
    ctx.moveTo(x, Math.max(0, y - reach));
    ctx.lineTo(x, Math.min(H, y + reach));
    ctx.stroke();
    ctx.restore();
  }
}

// ---------------------------------------------------------------------------
// The core select tool. It drives the editor's selection machinery.

registerToolGroup({ id: 'select', label: 'Select', order: 0 });

registerTool({
  id: 'select',
  label: 'Select Objects',
  group: 'select',
  menu: 'Edit',
  key: 'v',
  order: 16,
  icon: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M3 1.5 L3 13 L6 10 L8.5 15 L10.5 14 L8 9 L12.5 9 Z" fill="currentColor"/></svg>',
  cursor: 'default',
  // Chief's Active Status: the selected object's type or "N objects selected", else the tool's name and description.
  hint: (app) => {
    const sel = app.selection;
    if (sel.length === 1) {
      let t = sel[0].type;
      try {
        t = entityTypes.get(sel[0].type)?.title(app, sel[0].id) ?? t;
      } catch {
        // keep the type id
      }
      return `${t} selected`;
    }
    if (sel.length > 1) return `${sel.length} objects selected`;
    return 'Select Objects: select, move and edit objects (Space)';
  },
  pointerDown: (app, e) => app.editor.selectDown(e),
  pointerMove: (app, e) => app.editor.selectMove(e),
  pointerUp: (app, e) => app.editor.selectUp(e),
  doubleClick: (app, e) => app.editor.selectDoubleClick(e),
});

// Paste mode: a transient tool started by Edit > Paste (Ctrl+V). The pasted
// objects follow the pointer as a preview; a left or right click places them
// (they stay selected, back in the previous tool); Esc cancels.
registerTool({
  id: 'paste-mode',
  label: 'Paste',
  cursor: 'copy',
  hint: () => 'Paste: click where the copy goes (its centre lands at the pointer). Esc cancels.',
  activate: (app) => app.editor.pasteModeStart(),
  deactivate: (app) => app.editor.pasteModeCancel(),
  pointerMove: (app, e) => app.editor.pasteModeMove(e.snap({ walls: false, joints: false }).point),
  pointerDown: (app, e) => {
    app.editor.pasteModeMove(e.snap({ walls: false, joints: false }).point);
    const created = app.editor.pasteModeCommit();
    const back = app.editor.previousTool;
    app.editor.setTool(back === 'paste-mode' ? 'select' : back, { history: false });
    if (created.length) app.editor.setSelection(created);
  },
  keyDown: (app, e) => {
    if (e.key !== 'Escape') return false;
    app.editor.pasteModeCancel();
    const back = app.editor.previousTool;
    app.editor.setTool(back === 'paste-mode' ? 'select' : back, { history: false });
    return true;
  },
});

/** Helper for features: a delta-tracking drag that applies incremental moves. */
export function deltaDrag(start: Vec2, apply: (step: Vec2, total: Vec2) => void, grid = 1): DragSession {
  let applied = v(0, 0);
  return {
    move: (p) => {
      const raw = sub(p, start);
      const total = v(Math.round(raw.x / grid) * grid, Math.round(raw.y / grid) * grid);
      const step = sub(total, applied);
      if (step.x === 0 && step.y === 0) return;
      apply(step, total);
      applied = add(applied, step);
    },
  };
}
