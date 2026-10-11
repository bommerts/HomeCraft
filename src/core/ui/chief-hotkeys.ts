// Chief Architect X18 default hotkeys (docs/CHIEF-UI.md §5). The key data
// (which key runs which id) lives in Agent A's ./hotkeys (CHIEF_KEYMAP), which
// the menu bar's key router, the menus and the native menu read. This module
// applies the §5.2 decisions to the registries by id: the old command keys
// that clash with Chief are cleared, the
// single-letter tool keys (W, D, N...) and the layout digits (1-5) are
// removed because Chief has no single-letter drawing-tool defaults and uses
// letters and digits as hold-keys. The old keys stay available as the opt-in
// "Classic Open 3D House Designer keys" preset (pref `hotkeyPreset`).
//
// Keys that are not commands (Space = Select Objects, Tab = Select Next
// Object, 3 / Ctrl+B = Add Break) are handled by a small key listener that
// runs after the shell's own routing.

import type { App } from '../app';
import { commands, tools, workspaceViews } from '../registry';
import { editTools, runEditTool } from '../edit-tools';
import { selectNext } from '../edit-tools-builtin';
import { isDialogOpen } from './dialog';
import { matchesShortcut, parseShortcut, shortcutsOf } from './menus';
import { CHIEF_KEYMAP, hotkeyText as keymapHotkeyText, normalizeKey } from './hotkeys';

const TEXT_INPUTS = new Set(['text', 'number', 'search', 'email', 'password', 'url', 'tel', '']);
/** Same rule as the shell's isTyping (kept local to avoid an import cycle). */
function isTyping(e: Event): boolean {
  const t = e.target as HTMLElement | null;
  if (!t || !t.tagName) return false;
  if (t.tagName === 'INPUT') return TEXT_INPUTS.has(((t as HTMLInputElement).getAttribute('type') ?? '').toLowerCase());
  return t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable;
}

/**
 * Old command keys that Chief reassigns (§5.2): cleared from the commands so
 * they neither bind nor show. The Chief keys themselves come from CHIEF_KEYMAP.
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

/** Hotkeys of tools and Edit Toolbar actions that are not commands (display text). */
export const CHIEF_OTHER_KEYS: Record<string, string> = {
  select: 'Space',
  'edit.selectObjects': 'Space',
  'edit.selectNext': 'Tab',
  'edit.addBreak': 'Ctrl+B',
};

/** Keys of the classic preset that Chief reserves as hold-keys (never assigned). */
const RESERVED_HOLD = new Set(['s', 'f', 'z', 'x', 'c']);

type Preset = 'chief' | 'classic';
const originalToolKeys = new Map<string, string | undefined>();
const originalViewKeys = new Map<string, string | undefined>();

function preset(app: App | null): Preset {
  return app?.prefs.get('hotkeyPreset') === 'classic' ? 'classic' : 'chief';
}

let current: App | null = null;

/** Apply the keymap to everything registered so far (idempotent). */
export function applyChiefKeymap(app: App | null = current): void {
  const p = preset(app);
  for (const id of CLEARED_COMMAND_KEYS) {
    const c = commands.get(id);
    if (c?.key) delete c.key;
  }
  for (const t of tools.all()) {
    if (!originalToolKeys.has(t.id)) originalToolKeys.set(t.id, t.key);
    const orig = originalToolKeys.get(t.id);
    if (p === 'classic' && orig && !RESERVED_HOLD.has(orig.toLowerCase())) t.key = orig;
    else delete t.key;
  }
  for (const v of workspaceViews.all()) {
    if (!originalViewKeys.has(v.id)) originalViewKeys.set(v.id, v.key);
    if (p === 'classic') v.key = originalViewKeys.get(v.id);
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

// ---------------------------------------------------------------- non-command keys

interface KeyBinding {
  keys: string[];
  /** Return true if handled. */
  run(app: App, e: KeyboardEvent): boolean;
}

const planShowing = (app: App): boolean => app.layout === 'plan' || app.layout === 'split' || app.layout === '3d';

const BINDINGS: KeyBinding[] = [
  {
    keys: ['Space'],
    run: (app) => {
      if (app.layout === 'walk') return false;
      if (app.tool !== 'select') app.setTool('select');
      return true;
    },
  },
  {
    keys: ['Tab'],
    run: (app) => {
      if (!planShowing(app) || !app.selection.length) return false;
      return selectNext(app);
    },
  },
  {
    keys: ['Ctrl+B', '3'],
    run: (app) => {
      const sel = app.selection;
      if (!planShowing(app) || sel.length !== 1 || sel[0].type !== 'wall') return false;
      const t = editTools.get('edit.addBreak');
      if (!t) return false;
      runEditTool(app, t, sel);
      return true;
    },
  },
];

function onKey(app: App, e: KeyboardEvent): void {
  if (e.defaultPrevented || isDialogOpen() || isTyping(e)) return;
  for (const b of BINDINGS) {
    if (!b.keys.some((k) => {
      const s = parseShortcut(k);
      return !!s && matchesShortcut(e, s);
    })) continue;
    if (b.run(app, e)) {
      e.preventDefault();
      return;
    }
  }
}

/** Apply the keymap now and to later registrations; listen for the non-command keys. */
export function installChiefHotkeys(app: App): void {
  current = app;
  applyChiefKeymap(app);
  for (const reg of [commands, tools, workspaceViews]) reg.onChange(() => applyChiefKeymap(app));
  app.prefs.onChange(() => applyChiefKeymap(app));
  // Registered after the shell's router (which is added later in Shell.build), so it only sees unhandled keys.
  setTimeout(() => window.addEventListener('keydown', (e) => onKey(app, e)), 0);
  // Space+drag still pans; keep Space from scrolling or "clicking" a focused toolbar button.
  window.addEventListener('keyup', (e) => {
    if (e.key === ' ' && !isTyping(e) && (e.target as HTMLElement | null)?.tagName === 'BUTTON') e.preventDefault();
  });
}

/**
 * The command bound to a key in the current registries (for tests and the
 * hotkey list), in the menu bar router's order: a command's own key first,
 * then the Chief keymap.
 */
export function commandForKey(key: string): string | undefined {
  const s = parseShortcut(key);
  if (!s) return undefined;
  const own = commands.all().find((c) => shortcutsOf(c).some((x) => x.ctrl === s.ctrl && x.shift === s.shift && x.alt === s.alt && x.key === s.key));
  if (own) return own.id;
  const n = normalizeKey(key);
  for (const [id, keys] of Object.entries(CHIEF_KEYMAP)) if (commands.get(id) && keys.some((k) => normalizeKey(k) === n)) return id;
  return undefined;
}
