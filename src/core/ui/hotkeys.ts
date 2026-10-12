// The Chief Architect X18 keymap (docs/CHIEF-UI.md §5): which keys run which
// command or tool, by id. The menus (and the toolbar tooltips and Tool Search)
// read their hotkey text from here, so a key is described in one place.
//
// The keymap is additive: a command's own `key` keeps working as before, and
// the Chief keys below are bound as well (F6 Fill Window, Ctrl+L Library
// Browser, Ctrl+R Build Roof...). Ids that nobody has registered yet are
// simply ignored until a feature registers them.

import { commands, tools } from '../registry';

/**
 * Chief X18 default hotkeys by command/tool id, first key = the one shown in
 * menus. Confirmed defaults from the manual and tutorial, plus the likely
 * defaults of §5.1 and the keys we keep from before (§5.2).
 */
export const CHIEF_KEYMAP: Readonly<Record<string, readonly string[]>> = {
  // Tools
  select: ['Space'],
  // File
  'file.new': ['Ctrl+N'],
  'file.open': ['Ctrl+O'],
  'file.save': ['Ctrl+S'],
  'file.saveAs': ['Ctrl+Shift+S'],
  'window.closeView': ['Ctrl+W', 'Ctrl+F4'],
  'view.close': ['Ctrl+W', 'Ctrl+F4'],
  'cameras.exitView': ['Ctrl+W', 'Ctrl+F4'],
  'layout.sendToLayout': ['Ctrl+U'],
  'layout.print': ['Ctrl+P'],
  // Edit
  'edit.undo': ['Ctrl+Z'],
  'edit.redo': ['Ctrl+Y'],
  'edit.cut': ['Ctrl+X'],
  'edit.copy': ['Ctrl+C'],
  'edit.paste': ['Ctrl+V'],
  'edit.pasteHold': ['Alt+Shift+V'],
  'edit.duplicate': ['Ctrl+D'],
  'edit.delete': ['Delete'],
  'edit.selectAll': ['Ctrl+A'],
  'edit.openObject': ['Ctrl+E'],
  'tools.gridSnaps': ['Ctrl+F9'],
  'tools.angleSnaps': ['F10'],
  // Build
  'roofs.build': ['Ctrl+R'],
  // Tools
  'levels.up': ['PageUp'],
  'levels.down': ['PageDown'],
  'levels.reference': ['F9'],
  'layout.prevSheet': ['Shift+N'],
  'layout.nextSheet': ['Shift+M'],
  'tools.toolSearch': ['Ctrl+F'],
  // View
  'view.refresh': ['F5'],
  'window.side.library-browser': ['Ctrl+L'],
  'view.libraryBrowser': ['Ctrl+L'],
  'interior.library': ['Ctrl+L'],
  // Window
  'window.fillWindow': ['F6'],
  'view.fit': ['F6'],
  'window.tileV': ['Shift+F6'],
  'view.split': ['Shift+F6'],
  'window.swap': ['F7'],
  'window.nextTab': ['Ctrl+Tab'],
  'window.prevTab': ['Ctrl+Shift+Tab'],
  // 3D
  'view3d.spin': ['Ctrl+Alt+S'],
  // Help
  // F1 is Launch Help; Create Hotkey List has no default key.
  'help.launch': ['F1'],
};

/**
 * Chief keys that only apply in one kind of view (Shift+N / Shift+M page
 * through a layout; elsewhere they are ordinary keys).
 */
export const KEY_SCOPES: Readonly<Record<string, 'layout' | '3d'>> = {
  'layout.prevSheet': 'layout',
  'layout.nextSheet': 'layout',
};

/**
 * Hold keys while drawing or dragging (§5.1). They are not commands; the
 * plan editor consults them.
 */
export const holdKeys = {
  /** Unrestricted movement (no snaps, no bumping). */
  unrestricted: ['Control'],
  /** Restrict angles to 90°/45°. */
  restrictAngles: ['Shift'],
  /** Alternate edit behaviour / continuous drawing. */
  alternate: ['Alt'],
  /** Move edit behaviour. */
  moveBehaviour: ['z', '/'],
  /** Default edit behaviour. */
  defaultBehaviour: ['Alt+z', 'Alt+/'],
  /** Resize edit behaviour. */
  resizeBehaviour: ['x', '.'],
  concentric: ['c'],
  fillet: ['f'],
  /** Suspend Object Snaps (extension snaps still work). */
  suspendSnaps: ['s'],
  /** Clear extension snap anchors. */
  clearAnchors: ['1'],
} as const;

/** The keys bound to an id: the Chief keys first, then the item's own key(s). */
export function keysFor(id: string): string[] {
  const out: string[] = [...(CHIEF_KEYMAP[id] ?? [])];
  const own = commands.get(id)?.key;
  if (own) for (const k of own.split('/').map((s) => s.trim()).filter(Boolean)) if (!out.some((o) => sameKey(o, k))) out.push(k);
  const t = tools.get(id)?.key;
  if (t && !out.some((o) => sameKey(o, t))) out.push(t.length === 1 ? t.toUpperCase() : t);
  return out;
}

/** The hotkey shown for a command or tool id (menus, tooltips, Tool Search), if any. */
export function hotkeyText(id: string): string | undefined {
  const k = keysFor(id)[0];
  return k ? formatKey(k) : undefined;
}

function sameKey(a: string, b: string): boolean {
  return normalizeKey(a) === normalizeKey(b);
}

/** Canonical form of a key text: modifiers in Ctrl, Alt, Shift order, lower case. */
export function normalizeKey(text: string): string {
  const parts = text
    .split('+')
    .map((p) => p.trim().toLowerCase())
    .filter(Boolean);
  const mods = new Set<string>();
  let key = '';
  for (const p of parts) {
    if (p === 'ctrl' || p === 'control' || p === 'cmd' || p === 'meta' || p === 'cmdorctrl') mods.add('ctrl');
    else if (p === 'alt' || p === 'option') mods.add('alt');
    else if (p === 'shift') mods.add('shift');
    else key = KEY_ALIASES[p] ?? p;
  }
  return [...['ctrl', 'alt', 'shift'].filter((m) => mods.has(m)), key].join('+');
}

const KEY_ALIASES: Record<string, string> = { del: 'delete', esc: 'escape', pgup: 'pageup', pgdn: 'pagedown', ' ': 'space', return: 'enter' };

const KEY_LABELS: Record<string, string> = {
  pageup: 'PgUp',
  pagedown: 'PgDn',
  delete: 'Delete',
  escape: 'Esc',
  space: 'Space',
  home: 'Home',
  end: 'End',
  tab: 'Tab',
  enter: 'Enter',
  backspace: 'Backspace',
  insert: 'Ins',
  arrowup: 'Up',
  arrowdown: 'Down',
  arrowleft: 'Left',
  arrowright: 'Right',
};

/** Display text for a key, Windows style: "Ctrl+Shift+S", "F6", "PgUp". */
export function formatKey(text: string): string {
  const norm = normalizeKey(text);
  const parts = norm.split('+');
  const key = parts.pop() ?? '';
  const label = KEY_LABELS[key] ?? (/^f\d{1,2}$/.test(key) ? key.toUpperCase() : key.length === 1 ? key.toUpperCase() : key.charAt(0).toUpperCase() + key.slice(1));
  return [...parts.map((m) => (m === 'ctrl' ? 'Ctrl' : m === 'alt' ? 'Alt' : 'Shift')), label].join('+');
}

const ELECTRON_KEYS: Record<string, string> = {
  pageup: 'PageUp',
  pagedown: 'PageDown',
  delete: 'Delete',
  escape: 'Escape',
  space: 'Space',
  home: 'Home',
  end: 'End',
  tab: 'Tab',
  enter: 'Enter',
  backspace: 'Backspace',
  insert: 'Insert',
  arrowup: 'Up',
  arrowdown: 'Down',
  arrowleft: 'Left',
  arrowright: 'Right',
  '+': 'Plus',
};

/**
 * An Electron accelerator for a key text ("Ctrl+Shift+S" → "CmdOrCtrl+Shift+S"),
 * or undefined when Electron cannot express it.
 */
export function toElectronAccelerator(text: string): string | undefined {
  const norm = normalizeKey(text);
  if (!norm) return undefined;
  const parts = norm.split('+');
  const key = parts.pop() ?? '';
  let k: string | undefined;
  if (ELECTRON_KEYS[key]) k = ELECTRON_KEYS[key];
  else if (/^f([1-9]|1\d|2[0-4])$/.test(key)) k = key.toUpperCase();
  else if (/^[a-z0-9]$/.test(key)) k = key.toUpperCase();
  else if (/^[-=[\];',./`\\]$/.test(key)) k = key;
  if (!k) return undefined;
  return [...parts.map((m) => (m === 'ctrl' ? 'CmdOrCtrl' : m === 'alt' ? 'Alt' : 'Shift')), k].join('+');
}
