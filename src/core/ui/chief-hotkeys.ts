// Chief Architect X18 default hotkeys (docs/CHIEF-UI.md §5): the key router
// and the keymap's effect on the registries. The key data (which key runs
// which id, in which view) lives in ./hotkeys (CHIEF_KEYMAP, KEY_SCOPES,
// SILENT_KEYS); this module binds it.
//
// One router, routeKey, sees every key the shell gets that is not typed into
// a field, in this order: the walk-through's own keys, the workspace view in
// front (layout, materials list), the active plan tool (typed lengths, Tab =
// Enter Coordinates) when the Floor Plan is the active view, the hold-key
// gate (no letter, digit, Delete, Tab, Enter, Ctrl or Alt hotkey runs while a
// mouse gesture is in progress), the hotkeys (resolveKey), then the plan
// editing keys (Esc, Delete, arrows).
//
// The old command keys that clash with Chief are cleared from the registries,
// and single-letter tool keys are removed. Those that are not X18 keys stay
// available as the opt-in "Classic Open 3D House Designer keys" preset (pref
// `hotkeyPreset`), in the Floor Plan only, and never as hold keys.

import type { App } from '../app';
import type { PlanEditor } from '../editor2d';
import { editToolApplies, editToolEnabled, editTools, runEditTool } from '../edit-tools';
import { commands, tools, workspaceViews, type Command, type Tool } from '../registry';
import { focusedView } from './chief-commands';
import { activeViewType } from './chief-toolbars';
import { isDialogOpen } from './dialog';
import {
  CHIEF_KEYMAP,
  eventKey,
  hotkeyText as keymapHotkeyText,
  isReservedIn,
  isReservedKey,
  KEY_SCOPES,
  matchesShortcut,
  normalizeKey,
  parseShortcut,
  scopeIncludes,
  SILENT_KEYS,
  type KeyView,
} from './hotkeys';

const TEXT_INPUTS = new Set(['text', 'number', 'search', 'email', 'password', 'url', 'tel', '']);
/** Same rule as the shell's isTyping (kept here because the shell imports this module). */
export function isTyping(e: Event): boolean {
  const t = e.target as HTMLElement | null;
  if (!t || !t.tagName) return false;
  if (t.tagName === 'INPUT') return TEXT_INPUTS.has(((t as HTMLInputElement).getAttribute('type') ?? '').toLowerCase());
  return t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable;
}

/**
 * Old command keys that Chief reassigns (§5.2): cleared from the commands so
 * they neither bind nor show. The classic preset gives back the ones that
 * are not X18 keys.
 */
export const CLEARED_COMMAND_KEYS: readonly string[] = [
  'view.plan',
  'view.split',
  'view.3d',
  'view.walk',
  'view.layout',
  'view.fit',
  'help.keys',
  'openings.flipHinge',
  'openings.flipSwing',
];

/** Hotkeys of Edit Toolbar buttons that are not in the keymap under their own id (display text). */
export const CHIEF_OTHER_KEYS: Record<string, string> = {
  'edit.selectObjects': 'Space',
};

/** Keys Chief uses as hold keys while drawing (never assigned by the classic preset). */
const RESERVED_HOLD = new Set(['s', 'f', 'z', 'x', 'c']);

type Preset = 'chief' | 'classic';
const originalToolKeys = new Map<string, string | undefined>();
const originalViewKeys = new Map<string, string | undefined>();
const originalCommandKeys = new Map<string, string | undefined>();

function preset(app: App | null): Preset {
  return app?.prefs.get('hotkeyPreset') === 'classic' ? 'classic' : 'chief';
}

/** A classic key that is neither an X18 key of the Floor Plan nor a hold key. */
function classicAllowed(key: string): boolean {
  const base = normalizeKey(key).split('+').pop() ?? '';
  return !isReservedIn(key, 'plan') && !RESERVED_HOLD.has(base);
}

/** The classic keys of a "Ctrl+Y / Ctrl+Shift+Z" style key text that may still bind. */
function classicKeys(text: string | undefined): string | undefined {
  const keep = (text ?? '')
    .split('/')
    .map((k) => k.trim())
    .filter((k) => k && classicAllowed(k));
  return keep.length ? keep.join(' / ') : undefined;
}

let current: App | null = null;

/** Apply the keymap to everything registered so far (idempotent). */
export function applyChiefKeymap(app: App | null = current): void {
  const p = preset(app);
  for (const id of CLEARED_COMMAND_KEYS) {
    const c = commands.get(id);
    if (!c) continue;
    if (!originalCommandKeys.has(id)) originalCommandKeys.set(id, c.key);
    const keep = p === 'classic' ? classicKeys(originalCommandKeys.get(id)) : undefined;
    if (keep) c.key = keep;
    else delete c.key;
  }
  for (const t of tools.all()) {
    if (!originalToolKeys.has(t.id)) originalToolKeys.set(t.id, t.key);
    const orig = originalToolKeys.get(t.id);
    if (p === 'classic' && orig && classicAllowed(orig)) t.key = orig;
    else delete t.key;
  }
  for (const v of workspaceViews.all()) {
    if (!originalViewKeys.has(v.id)) originalViewKeys.set(v.id, v.key);
    const orig = originalViewKeys.get(v.id);
    if (p === 'classic' && orig && !isReservedKey(orig)) v.key = orig;
    else delete v.key;
  }
}

/** Hotkey text for an id (tooltips, Tool Search, menus): the first alternative. */
export function hotkeyText(id: string): string | undefined {
  const other = CHIEF_OTHER_KEYS[id];
  if (other) return other;
  return keymapHotkeyText(id);
}

/** "Name (hotkey)" */
export function withHotkey(label: string, id: string): string {
  const k = hotkeyText(id);
  return k ? `${label} (${k})` : label;
}

// ---------------------------------------------------------------- the key router

/** The kind of view keys go to now (the active view tab; the focused tile while plan and 3D are tiled). */
export function keyView(app: App): KeyView {
  return activeViewType(app, focusedView());
}

/** A mouse button is down in a drag, draw or marquee in the plan (Chief's hold keys apply). */
export function gestureActive(app: App): boolean {
  try {
    const ed = app.editor as PlanEditor & { gestureActive?: boolean };
    return !!(ed.gestureActive ?? ed.dragging);
  } catch {
    return false;
  }
}

/** Tools that work in 3D views besides those whose `views` include '3d' (as App.setTool). */
const THREE_D_TOOLS = new Set(['select', 'paint', 'paint-eyedropper']);

/** Chief's "Tool Available In": every tool in the Floor Plan, 3D tools in 3D views, only Select Objects elsewhere. */
function toolAvailable(t: Tool, view: KeyView): boolean {
  if (t.id === 'select' || view === 'plan') return true;
  return view === '3d' && (THREE_D_TOOLS.has(t.id) || !!t.views?.includes('3d'));
}

/** Commands that repeat while their key is held (camera moves, zoom, undo); every other key runs once per press. */
const REPEATS = new Set([
  'view3d.moveForward',
  'view3d.moveBack',
  'view3d.moveLeft',
  'view3d.moveRight',
  'view3d.moveUp',
  'view3d.moveDown',
  'view3d.orbitIn',
  'view3d.orbitOut',
  'window.zoomIn',
  'window.zoomOut',
  'edit.undo',
  'edit.redo',
]);

/** What a key does now. */
export interface KeyMatch {
  /** The id the key is bound to. */
  id: string;
  /** Runs it; null when the key is bound in this view but nothing can run now (the key is still consumed). */
  run: (() => void) | null;
}

interface KeyEntry {
  id: string;
  text: string;
  source: 'keymap' | 'tool' | 'view';
}

/**
 * Every key binding in router order: the Chief keymap, the silent extras,
 * commands' own keys, then the classic preset's tool keys (Floor Plan only)
 * and workspace view keys. Own and classic keys never take an X18 key.
 */
function* keyEntries(view: KeyView): Generator<KeyEntry> {
  for (const map of [CHIEF_KEYMAP, SILENT_KEYS]) for (const [id, keys] of Object.entries(map)) for (const text of keys) yield { id, text, source: 'keymap' };
  for (const c of commands.all()) {
    if (!c.key) continue;
    for (const text of c.key.split('/').map((k) => k.trim())) if (text && !isReservedKey(text)) yield { id: c.id, text, source: 'keymap' };
  }
  if (view === 'plan') for (const t of tools.all()) if (t.key && !isReservedIn(t.key, 'plan')) yield { id: t.id, text: t.key, source: 'tool' };
  for (const w of workspaceViews.all()) if (w.key && !isReservedKey(w.key)) yield { id: w.id, text: w.key, source: 'view' };
}

function commandEnabled(app: App, c: Command): boolean {
  try {
    return c.enabled ? c.enabled(app) : true;
  } catch {
    return false;
  }
}

/**
 * Edit Toolbar click modes, modes of the selection: the built-in wall and
 * object modes, the CAD edit clicks (Add Break, Join, Fillet, Chamfer, Trim,
 * Extend) and Join Roof Planes. A tool marked Tool.subMode counts too. Their
 * Esc reselects the objects on the floor left (the wall modes make it current
 * again), so a floor change only returns to Select Objects.
 */
const CLICK_MODES = new Set(['edit-p2p-move', 'edit-center', 'edit-break', 'edit-parallel', 'edit-reflect', 'edit-cad-pick', 'edit-roof-join']);

const isClickMode = (id: string, t: Tool | undefined): boolean => !!(t as (Tool & { subMode?: boolean }) | undefined)?.subMode || CLICK_MODES.has(id);

/** The Esc a tool without cancel() gets, as from the editor's two-button cancel. */
const escapeKey = (): KeyboardEvent =>
  ({ key: 'Escape', code: 'Escape', shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, repeat: false, preventDefault() {}, stopPropagation() {} }) as unknown as KeyboardEvent;

/**
 * End the drawing or edit in progress after a floor change: the tool's
 * cancel() (a wall chain); else the Select drag or marquee, an Edit Toolbar
 * click mode (back to Select Objects, without reselecting objects on the
 * floor left) and a press the tool is drawing with (its Esc). An idle tool
 * stays active on the new floor.
 */
function cancelActiveTool(app: App): void {
  const id = app.tool;
  const t = tools.get(id) as (Tool & { cancel?(app: App): void }) | undefined;
  try {
    if (t?.cancel) return t.cancel(app);
    const pressed = gestureActive(app);
    app.editor.cancelPending();
    if (isClickMode(id, t)) app.setTool('select');
    else if (pressed && id !== 'select') t?.keyDown?.(app, escapeKey());
  } catch (err) {
    console.error(err);
  }
}

/** What the keymap id does in this view: null when it does not apply here (the next binding gets the key). */
function keymapMatch(app: App, id: string, view: KeyView, repeat: boolean): KeyMatch | null {
  if (!scopeIncludes(KEY_SCOPES[id], view)) return null;
  // A held key runs once, except the REPEATS.
  const mayRun = !repeat || REPEATS.has(id);
  const c = commands.get(id);
  if (c) return { id, run: mayRun && commandEnabled(app, c) ? () => app.runCommand(id) : null };
  const t = tools.get(id);
  if (t) {
    if (!toolAvailable(t, view)) return null;
    if (!mayRun) return { id, run: null };
    return {
      id,
      run: () => {
        // The key of the active tool keeps it (setTool would cancel a drag in progress).
        if (app.tool !== id) app.setTool(id);
      },
    };
  }
  const et = editTools.get(id);
  if (et) {
    if (view !== 'plan' && view !== '3d') return null;
    if (et.views && !et.views.includes(view)) return null;
    const refs = [...app.selection];
    const ok = mayRun && editToolApplies(app, et, refs, view) && editToolEnabled(app, et, refs);
    return { id, run: ok ? () => runEditTool(app, et, refs) : null };
  }
  // Not registered yet: the key stays reserved for it (a greyed menu placeholder).
  return { id, run: null };
}

/**
 * What a key does in the active view: the first binding that can run now,
 * else the first that is bound here but cannot run (disabled, nothing
 * selected...), else null. A registered command, tool or edit tool that does
 * not apply falls through to the next id on the same key (Shift+M pages a
 * layout but changes floors in plan; 3 breaks a wall or a CAD line).
 */
export function resolveKey(app: App, e: KeyboardEvent): KeyMatch | null {
  const ctrl = e.ctrlKey || e.metaKey;
  // AltGr (Ctrl+Alt on Windows) types characters; it never runs a Ctrl+Alt hotkey.
  if (ctrl && e.altKey && e.getModifierState?.('AltGraph')) return null;
  const view = keyView(app);
  let bound: KeyMatch | null = null;
  for (const entry of keyEntries(view)) {
    const s = parseShortcut(entry.text);
    if (!s || !matchesShortcut(e, s)) continue;
    let m: KeyMatch | null;
    if (entry.source === 'keymap') m = keymapMatch(app, entry.id, view, !!e.repeat);
    else if (entry.source === 'tool') m = { id: entry.id, run: e.repeat ? null : () => app.setTool(entry.id) };
    else m = { id: entry.id, run: e.repeat ? null : () => app.setLayout(entry.id) };
    if (m?.run) return m;
    bound ??= m;
  }
  return bound;
}

/**
 * The registered ids a key text is bound to in a view, in router order,
 * whether or not they are enabled now: for tests and hotkey lists.
 */
export function bindingsForKey(key: string, view: KeyView = 'plan'): string[] {
  const n = normalizeKey(key);
  const out: string[] = [];
  for (const { id, text, source } of keyEntries(view)) {
    if (normalizeKey(text) !== n || out.includes(id)) continue;
    if (source !== 'keymap') out.push(id);
    else if (!scopeIncludes(KEY_SCOPES[id], view)) continue;
    else if (commands.get(id)) out.push(id);
    else if (tools.get(id)) {
      if (toolAvailable(tools.get(id)!, view)) out.push(id);
    } else {
      const et = editTools.get(id);
      if (et && (view === 'plan' || view === '3d') && (!et.views || et.views.includes(view))) out.push(id);
    }
  }
  return out;
}

/** The first registered id a key text runs in a view (see bindingsForKey). */
export function commandForKey(key: string, view: KeyView = 'plan'): string | undefined {
  return bindingsForKey(key, view)[0];
}

/**
 * Keys that never run a hotkey while a mouse gesture is in progress: letters,
 * digits, Space, Delete, Tab, Enter, and any key with Ctrl, Alt or Meta down
 * except Esc. Ctrl and Alt are hold keys mid-drag (unrestricted, alternate),
 * so Ctrl+X while dragging with Ctrl held is Resize, not Cut.
 */
function heldDuringGesture(e: KeyboardEvent): boolean {
  const k = eventKey(e);
  if (e.ctrlKey || e.metaKey || e.altKey) return k !== 'escape';
  return k.length === 1 || k === 'space' || k === 'delete' || k === 'backspace' || k === 'tab' || k === 'enter';
}

/** The key went to the drawing area (the plan or 3D canvas, or nothing focused), not to a side window or toolbar. */
function inDrawingArea(app: App, e: KeyboardEvent): boolean {
  const t = e.target as unknown;
  if (!t || (typeof document !== 'undefined' && (t === document.body || t === document.documentElement))) return true;
  if (t === app.editor.canvas) return true;
  try {
    return t === app.view3d.renderer.domElement;
  } catch {
    return false;
  }
}

/** The router used the last Space press (Select Objects, a typed length...): its release must not click a button. */
let spaceUsed = false;

/**
 * The shell's key handling for one keydown (see the top of this file). Calls
 * preventDefault for every key it uses.
 */
export function routeKey(app: App, e: KeyboardEvent): void {
  const prevented = e.defaultPrevented;
  routeKeyDown(app, e);
  if (e.key === ' ') spaceUsed = !prevented && e.defaultPrevented;
}

function routeKeyDown(app: App, e: KeyboardEvent): void {
  if (e.defaultPrevented || isDialogOpen() || isTyping(e) || e.isComposing || e.key === 'Process') return;
  if (app.layout === 'walk') {
    // Movement keys belong to the walker; Esc (once the mouse is released) closes the walk-through.
    if (e.key === 'Escape') {
      e.preventDefault();
      app.views.close(app.views.active.id);
      return;
    }
    // Window commands (Close View, Swap Views, next tab...) still work.
    const m = resolveKey(app, e);
    if (m?.run && m.id.startsWith('window.') && (e.ctrlKey || e.metaKey || /^F\d/.test(e.key))) {
      e.preventDefault();
      m.run();
    }
    return;
  }
  const view = keyView(app);
  const planShowing = app.layout === 'plan' || app.layout === 'split' || app.layout === '3d';
  const ws = planShowing ? undefined : workspaceViews.get(app.layout);
  if (ws?.keyDown) {
    let handled = false;
    try {
      handled = ws.keyDown(app, e);
    } catch (err) {
      console.error(err);
    }
    if (handled) {
      e.preventDefault();
      return;
    }
  }
  // Chief: Esc in a Materials List (or schedule) window cancels the row selection (the view's
  // own keyDown) and nothing else; views close with File > Close View (Ctrl+W), never by Esc.
  // Inline edits handle their own Esc.
  if (e.key === 'Escape' && !e.ctrlKey && !e.altKey && !e.metaKey && view === 'materials-list') {
    e.preventDefault();
    return;
  }
  // The active plan tool: typed lengths, Tab / Enter = Enter Coordinates, its own Esc.
  if (view === 'plan' && app.editor.handleKey(e)) {
    e.preventDefault();
    return;
  }
  // During a drag, Chief's hold keys (S, Z, X, C, F, 1...), Shift+letters and Ctrl/Alt combinations never run hotkeys.
  if (gestureActive(app) && heldDuringGesture(e)) {
    e.preventDefault();
    return;
  }
  const tab = e.key === 'Tab' && !e.ctrlKey && !e.metaKey && !e.altKey;
  const m = resolveKey(app, e);
  if (m && (m.run || !tab)) {
    e.preventDefault();
    m.run?.();
    return;
  }
  // Tab with nothing to cycle still never moves the keyboard focus out of the drawing window.
  if (tab && (view === 'plan' || view === '3d') && inDrawingArea(app, e)) {
    e.preventDefault();
    return;
  }
  // Plan editing keys (Esc, Delete, arrows) never reach the hidden plan behind a workspace view.
  if ((view === 'plan' || view === '3d') && app.editor.handleEditKey(e)) e.preventDefault();
}

/** Apply the keymap now and to later registrations; keep Space and Alt where they belong. */
export function installChiefHotkeys(app: App): void {
  current = app;
  applyChiefKeymap(app);
  for (const reg of [commands, tools, workspaceViews]) reg.onChange(() => applyChiefKeymap(app));
  app.prefs.onChange(() => applyChiefKeymap(app));
  // Every floor change ends the drawing in progress, whatever changed the floor (Shift+N/M,
  // Build New Floor, Change Floor/Reference, the toolbar's floor list, the Project Browser):
  // a wall chain never goes on from a corner on the floor left behind.
  (app as App & { onLevelChange?(fn: () => void): void }).onLevelChange?.(() => cancelActiveTool(app));
  // Space is Select Objects: keep it from "clicking" a focused toolbar button on release. A Space
  // the router left alone (a dialog's OK, Cancel or tab buttons) still presses the button.
  window.addEventListener('keyup', (e) => {
    if (e.key !== ' ') return;
    if (spaceUsed && !isDialogOpen() && !isTyping(e) && (e.target as HTMLElement | null)?.tagName === 'BUTTON') e.preventDefault();
    spaceUsed = false;
  });
  // Alt held or tapped during a drag belongs to the drag (Chief's Alternate behaviour): it never
  // hands the keyboard to the native menu bar (the HTML menu bar checks the same in menus.ts).
  // Moves re-read the buttons too, so a release another listener stopped (or let go outside the
  // window) never leaves Alt kept from the native menu bar.
  let buttons = 0;
  for (const type of ['pointerdown', 'pointermove', 'pointerup', 'pointercancel'] as const) window.addEventListener(type, (e) => (buttons = e.buttons), true);
  // Nor is the Alt release after a key pressed with Alt held a lone Alt tap. A hotkey that types
  // no character (Alt+F2, Alt+F3, Ctrl+Alt+V...) never reaches Electron's menu bar, which would
  // take the keyboard from the dialog or view it opened when Alt is let go before the key.
  // Seen in the capture phase: a dialog may stop a key it uses.
  let altCombo = false;
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.key === 'Alt') {
        if (!e.repeat) altCombo = false;
      } else if (e.altKey && e.key !== 'AltGraph') altCombo = true;
    },
    true,
  );
  window.addEventListener('blur', () => {
    buttons = 0;
    altCombo = false;
    spaceUsed = false;
  });
  for (const type of ['keydown', 'keyup'] as const)
    window.addEventListener(type, (e) => {
      if (e.key !== 'Alt') return;
      if (buttons !== 0 || gestureActive(app) || (type === 'keyup' && altCombo)) e.preventDefault();
      if (type === 'keyup') altCombo = false;
    });
}
