// The Chief Architect X18 keymap (docs/UI-REFERENCE.md §5): which keys run which
// command, tool or Edit Toolbar action, by id. The menus (and the toolbar
// tooltips and Tool Search) read their hotkey text from here, so a key is
// described in one place. The key router (key-router.ts) binds them.
//
// The keys are X18's own defaults (its Hotkeys/UserHotkeys.xml). A command's
// own `key` still works when it is not one of these keys: an X18 key always
// means what it means in Chief. Ids that nobody has registered yet are kept
// as reserved keys (and greyed menu placeholders) until a feature registers
// them.

import { commands, tools } from '../registry';

/** Other spellings of key names (normalizeKey). */
const KEY_ALIASES: Record<string, string> = {
  del: 'delete',
  esc: 'escape',
  pgup: 'pageup',
  pgdn: 'pagedown',
  ' ': 'space',
  return: 'enter',
  numpadadd: 'numadd',
  numpadsubtract: 'numsub',
};

/**
 * Chief X18 default hotkeys by command, tool or edit tool id, first key = the
 * one shown in menus. [n] is the command number in X18's UserHotkeys.xml.
 * Several ids on one key are alternatives: the router runs the first one
 * that applies in the active view (KEY_SCOPES), so a disabled or
 * out-of-scope id falls through to the next.
 */
export const DEFAULT_KEYMAP: Readonly<Record<string, readonly string[]>> = {
  // File
  'file.new': ['Ctrl+N'], // New Plan [101, 23958]
  'file.newLayout': ['Ctrl+Shift+N'], // New Layout [23959]
  'file.open': ['Ctrl+O'], // Open Plan [102]
  'file.save': ['Ctrl+S'], // Save [105]
  'window.closeView': ['Ctrl+W'], // Close View [115]
  'view.close': ['Ctrl+W'],
  'cameras.exitView': ['Ctrl+W'],
  'cad.import': ['Shift+F3'], // Import Drawing (DWG, DXF) [263]
  'cad.exportDxf': ['Shift+F4'], // Export Current View (DWG, DXF) [106]
  'layout.sendToLayout': ['Ctrl+U'], // Send to Layout [112]
  'layout.print': ['Ctrl+P'], // Print [109]
  'file.printPreview': ['Alt+F2'], // Print Preview [20105]
  // Edit
  'edit.undo': ['Ctrl+Z'], // [655]
  'edit.redo': ['Ctrl+Y'], // [667]
  'edit.cut': ['Ctrl+X'], // [20194]
  'edit.copy': ['Ctrl+C'], // [20195]
  'edit.paste': ['Ctrl+V'], // [20196]
  'edit.pasteHold': ['Ctrl+Alt+V'], // Paste Hold Position [20199]
  'edit.pasteSpecial': ['Alt+Shift+V'], // Paste Special [20200]
  'edit.copyPaste': ['Ctrl+Alt+C'], // Copy/Paste edit tool [652]
  'edit.delete': ['Delete'], // [654]
  'edit.deleteObjects': ['Ctrl+Space'], // Delete Objects [644]
  'edit.selectAll': ['Ctrl+A'], // [23428]
  select: ['Space'], // Select Objects [359]
  'edit.selectNext': ['Tab'], // Select Next Object [650] (Tab while drawing = Enter Coordinates)
  'edit.selectSameType': ['Ctrl+J'], // [675]
  'edit.openObject': ['Ctrl+E'], // [651]
  'edit.area': ['Ctrl+H'], // Edit Area [646]
  'edit.parallel': ['Ctrl+D'], // Make Parallel/Perpendicular [237]
  'edit.center': ['Ctrl+G'], // Center Object [663]
  'edit.objectParts': ['Shift+F8'], // Edit Object Parts [499]
  'tools.gridSnaps': ['Ctrl+F9'], // [880]
  'snaps.clear': ['1'], // Clear Snaps [20223]
  'snaps.tangentExtensions': ['['], // [20099]
  'snaps.perpendicularExtensions': [']'], // [20100]
  'snaps.orthogonalExtensions': ['\\'], // [20101]
  'edit.prefs': ['~'], // Preferences [439]
  // Default Settings
  'defaults.generalPlan': ['Ctrl+Shift+R'], // General Plan/Layout Defaults [511]
  'defaults.generalWall': ['Alt+Q'], // General Wall Defaults [20168]
  'levels.settings': ['Ctrl+Shift+Y'], // Floor Defaults [518]
  'defaults.foundation': ['Ctrl+Shift+U'], // Foundation Defaults [519]
  'electrical.defaults': ['Ctrl+Shift+I'], // [520]
  'cabinets.defaults': ['Ctrl+Shift+T'], // All Cabinet Defaults [516]
  'defaults.material': ['Ctrl+Shift+P'], // Material Defaults [573]
  'cameras.viewDefaults': ['Ctrl+1'], // 3D View Defaults [426]
  // Build
  wall: ['Shift+Q'], // Straight Exterior Wall [23754]
  'edit-break-wall': ['Ctrl+B'], // Break Wall, the legacy tool [367]
  'edit.addBreak': ['3'], // Break Line [275] = the Add Break edit tool
  'cad.addBreak': ['3'],
  'cad.toWalls': ['Ctrl+F3'], // [668]
  door: ['Shift+E'], // Hinged Door [335]
  window: ['Shift+W'], // Window [341]
  'cabinet-base': ['Shift+T'], // [330]
  'cabinet-wall': ['Ctrl+T'], // [332]
  soffit: ['T'], // [20093]
  'stair-straight': ['Shift+Y'], // [546]
  'roof-plane': ['Q'], // [230]
  'roofs.join': ['2'], // Join Roof Planes edit tool [231]
  'roofs.build': ['Ctrl+R'], // [380]
  'framing.settings': ['Ctrl+Shift+S'], // Build Framing [382]
  'foundation.build': ['Ctrl+F'], // Build Foundation [21000]
  'levels.addAbove': ['Shift+X'], // Build New Floor [680]
  'build.rebuild': ['F12'], // Rebuild Walls/Floors/Ceilings [479]
  // CAD (a layout runs its own page tools)
  'layout.draw.line': ['W'], // Draw Line [360]
  'cad-line': ['W'],
  'cad-arc': ['E'], // [203]
  'layout.draw.circle': ['K'], // [207]
  'cad-circle': ['K'],
  'layout.draw.rect': ['Shift+P'], // Rectangular Polyline [218]
  'cad-rect': ['Shift+P'],
  'layout.draw.text': ['Y'], // Text [460]
  text: ['Y'],
  arrow: ['Alt+A'], // Text Line with Arrow [20092]
  'leader-line': ['Alt+L'], // [20229]
  'annotate.autoExterior': ['Shift+A'], // Auto Exterior Dimensions [648]
  'cad.blockManagement': ['V'], // [471]
  'cad.detailManagement': ['Shift+V'], // [409]
  // Tools
  'window.side.library-browser': ['Ctrl+L'], // Library Browser [438]
  'view.libraryBrowser': ['Ctrl+L'],
  'interior.library': ['Ctrl+L'],
  'layout.prevSheet': ['Shift+N'], // Page Up [20057] (layout)
  'layout.nextSheet': ['Shift+M'], // Page Down [20056] (layout)
  'levels.up': ['Shift+N'], // Up One Floor [241] (plan and 3D)
  'levels.down': ['Shift+M'], // Down One Floor [240] (plan and 3D)
  'levels.reference': ['F9'], // Reference Floor Display [410]
  'levels.change': ['Ctrl+Shift+G'], // Change Floor/Reference [685]
  'view.layerDisplay': ['`'], // Display Options [406]
  'window.side.layers': ['`'],
  'estimating.prices': ['Ctrl+M'], // Master List [569]
  // 3D
  camera: ['Shift+J'], // Full Camera [431]
  'cameras.perspectiveOverview': ['Shift+K'], // [395]
  'cameras.orthoOverview': ['H'], // Orthographic Full Overview [713]
  'cameras.orthoFloorOverview': ['Shift+G'], // [714]
  section: ['Shift+H'], // Cross Section/Elevation [716]
  'section-back-clipped': ['Shift+F12'], // Backclipped Cross Section [717]
  'materials.planMaterials': ['Shift+C'], // Plan Materials [570]
  'view3d.orbit': ['Alt+O'], // Mouse-Orbit Camera [820]
  'view3d.pan': ['Alt+P'], // Mouse-Pan Camera [821]
  'view3d.dolly': ['Alt+D'], // Mouse-Dolly Camera [822]
  'view3d.mouseTilt': ['Alt+T'], // Mouse-Tilt Camera [20185]
  'view3d.tilt': ['Alt+T'],
  'view3d.keyOrbit': ['Alt+Shift+O'], // Keyboard-Orbit Camera [20187]
  'view3d.keyTilt': ['Alt+Shift+T'], // [20188]
  'view3d.keyDolly': ['Alt+Shift+D'], // [20189]
  'view3d.keyPan': ['Alt+Shift+P'], // [20190]
  'view3d.spin': ['Ctrl+Alt+S'], // Start Camera Spin [20150] (Esc stops it)
  // Move Camera [490-497]; Shift + the key moves without redrawing in Chief [23466-23472].
  'view3d.moveForward': ['F'],
  'view3d.moveBack': ['B', 'Shift+B'],
  'view3d.moveLeft': ['L', 'Shift+L'],
  'view3d.moveRight': ['R', 'Shift+R'],
  'view3d.moveUp': ['U', 'Shift+U'],
  'view3d.moveDown': ['D', 'Shift+D'],
  'view3d.orbitIn': ['I', 'Shift+I'], // Move Camera In [472]
  'view3d.orbitOut': ['O', 'Shift+O'], // Move Camera Out [473]
  // View
  'view.refresh': ['F5'], // Refresh Display [400]
  'view.color': ['F8'], // [427]
  'view.grid': ['Shift+F9'], // Reference Grid [20108]
  'view.drawingSheet': ['Alt+F3'], // [20064]
  // Window
  'window-zoom': ['Shift+Z'], // Zoom [401]
  'window.zoomIn': ['NumAdd'], // [590]
  'window.zoomOut': ['NumSub'], // [403]
  'layout.fitSheet': ['F6'], // Fill Window [404] (layout)
  'window.fillWindow': ['F6'],
  'view.fit': ['F6'],
  'window.tileV': ['Shift+F6'], // Tile Vertically [4005]
  'view.split': ['Shift+F6'],
  'window.swap': ['F7'], // Swap Views [434]
  'window.nextTab': ['Ctrl+Tab'], // [M p.182]
  'window.prevTab': ['Ctrl+Shift+Tab'],
  // Help
  'help.launch': ['F1'], // Launch Help [M p.33]; Create Hotkey List has no default key.
  // Editor keys, not in this map: Esc = Cancel Selection/Previous Command [20151], Shift+Esc = Next Command [20142].
};

/** Extra keys we keep: bound after DEFAULT_KEYMAP, never displayed, none of them an X18 key. */
export const SILENT_KEYS: Readonly<Record<string, readonly string[]>> = {
  'edit.redo': ['Ctrl+Shift+Z'],
  'levels.up': ['PageUp'],
  'levels.down': ['PageDown'],
  'window.closeView': ['Ctrl+F4'],
  'view.close': ['Ctrl+F4'],
  'cameras.exitView': ['Ctrl+F4'],
};

/** Where a key works: the Floor Plan, a 3D view, a layout, or 'model' = the Floor Plan or a 3D view. */
export type KeyScope = 'plan' | '3d' | 'layout' | 'model';

/** The kind of view a key goes to (core/ui/toolbar-layout.ts activeViewType). */
export type KeyView = 'plan' | '3d' | 'layout' | 'materials-list';

/**
 * Keys that only apply in some views (Chief's "Tool Available In"). Ids not
 * listed work everywhere their command is enabled; tools and edit tools take
 * their views from their own data (key-router.ts).
 */
export const KEY_SCOPES: Readonly<Record<string, KeyScope>> = {
  'layout.prevSheet': 'layout',
  'layout.nextSheet': 'layout',
  'levels.up': 'model',
  'levels.down': 'model',
  'layout.draw.line': 'layout',
  'layout.draw.circle': 'layout',
  'layout.draw.rect': 'layout',
  'layout.draw.text': 'layout',
  'layout.fitSheet': 'layout',
  'cameras.orthoOverview': 'model',
  'cameras.orthoFloorOverview': 'model',
  'cameras.perspectiveOverview': 'model',
  'annotate.autoExterior': 'plan',
  'edit.deleteObjects': 'model',
  'view3d.moveForward': '3d',
  'view3d.moveBack': '3d',
  'view3d.moveLeft': '3d',
  'view3d.moveRight': '3d',
  'view3d.moveUp': '3d',
  'view3d.moveDown': '3d',
  'view3d.orbitIn': '3d',
  'view3d.orbitOut': '3d',
  'view3d.orbit': '3d',
  'view3d.pan': '3d',
  'view3d.dolly': '3d',
  'view3d.mouseTilt': '3d',
  'view3d.tilt': '3d',
  'view3d.keyOrbit': '3d',
  'view3d.keyPan': '3d',
  'view3d.keyDolly': '3d',
  'view3d.keyTilt': '3d',
  'view3d.spin': '3d',
};

/** Does a scope include a view? */
export function scopeIncludes(scope: KeyScope | undefined, view: KeyView): boolean {
  if (!scope) return true;
  if (scope === 'model') return view === 'plan' || view === '3d';
  return scope === view;
}

/**
 * X18 default keys whose command we cannot name (UserHotkeys.xml ids 202,
 * 505, 676, 683, 873, 20043): reserved, so nothing else ever binds them.
 */
export const X18_UNKNOWN_KEYS: readonly string[] = ['L', 'Shift+S', 'Ctrl+K', 'Ctrl+0', 'J', 'P'];

/** Every X18 default key (normalized). A command's own key, a feature key or the classic preset never binds one. */
export const X18_RESERVED_KEYS: ReadonlySet<string> = new Set([...Object.values(DEFAULT_KEYMAP).flat(), ...X18_UNKNOWN_KEYS].map(normalizeKey));

/** Is this key an X18 default key? */
export function isReservedKey(text: string): boolean {
  return X18_RESERVED_KEYS.has(normalizeKey(text));
}

/** Is this key an X18 default key in this view (the unknown ones count everywhere)? */
export function isReservedIn(text: string, view: KeyView): boolean {
  const n = normalizeKey(text);
  if (X18_UNKNOWN_KEYS.some((k) => normalizeKey(k) === n)) return true;
  for (const [id, keys] of Object.entries(DEFAULT_KEYMAP)) if (scopeIncludes(KEY_SCOPES[id], view) && keys.some((k) => normalizeKey(k) === n)) return true;
  return false;
}

/**
 * Hold keys while drawing or dragging (§5.1). They are not commands; the
 * plan editor consults them, and the key router never runs a hotkey for a
 * letter or digit while a mouse gesture is in progress.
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

/**
 * The keys shown for an id: the Chief keys first, then the item's own key(s)
 * that are not X18 keys of something else.
 */
export function keysFor(id: string): string[] {
  const out: string[] = [...(DEFAULT_KEYMAP[id] ?? [])];
  const add = (k: string): void => {
    if (!out.some((o) => sameKey(o, k)) && !isReservedKey(k)) out.push(k);
  };
  const own = commands.get(id)?.key;
  if (own) for (const k of own.split('/').map((s) => s.trim()).filter(Boolean)) add(k);
  const t = tools.get(id)?.key;
  if (t) add(t.length === 1 ? t.toUpperCase() : t);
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

/** Canonical form of a key text: modifiers in Ctrl, Alt, Shift order, lower case ("~" is Shift+`). */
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
  if (key === '~') {
    mods.add('shift');
    key = '`';
  }
  return [...['ctrl', 'alt', 'shift'].filter((m) => mods.has(m)), key].join('+');
}

const KEY_LABELS: Record<string, string> = {
  pageup: 'PgUp',
  pagedown: 'PgDn',
  delete: 'Del',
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
  numadd: 'Num +',
  numsub: 'Num -',
};

/** Display text for a key, Windows style like Chief's menus: "Ctrl+Shift+S", "F6", "Del", "Num +", "~". */
export function formatKey(text: string): string {
  const norm = normalizeKey(text);
  if (norm === 'shift+`') return '~';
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
  numadd: 'numadd',
  numsub: 'numsub',
};

/**
 * An Electron accelerator for a key text ("Ctrl+Shift+S" → "CmdOrCtrl+Shift+S",
 * "~" → "~"), or undefined when Electron cannot express it.
 */
export function toElectronAccelerator(text: string): string | undefined {
  const norm = normalizeKey(text);
  if (!norm) return undefined;
  if (norm === 'shift+`') return '~';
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

// ---------------------------------------------------------------------------
// Shortcuts (key text ↔ keyboard events)

export interface Shortcut {
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  /** Lower-case key name: 'a', '1', 'f5', 'home', 'pageup', 'delete', 'escape', '`', 'numadd'... */
  key: string;
}

export function parseShortcut(text: string): Shortcut | null {
  const norm = normalizeKey(text);
  const parts = norm.split('+');
  const key = parts.pop() ?? '';
  if (!key) return null;
  return { ctrl: parts.includes('ctrl'), shift: parts.includes('shift'), alt: parts.includes('alt'), key };
}

/** Punctuation and keypad keys by KeyboardEvent.code (the key itself, whatever Shift makes of it). */
const CODE_KEYS: Record<string, string> = {
  Backquote: '`',
  BracketLeft: '[',
  BracketRight: ']',
  Backslash: '\\',
  Slash: '/',
  Period: '.',
  Comma: ',',
  Minus: '-',
  Equal: '=',
  Semicolon: ';',
  Quote: "'",
  NumpadAdd: 'numadd',
  NumpadSubtract: 'numsub',
};

/** The key name of a keyboard event, normalized like parseShortcut. */
export function eventKey(e: KeyboardEvent): string {
  const code = e.code ?? '';
  if (code.startsWith('Key') && code.length === 4) return code.slice(3).toLowerCase();
  if (code.startsWith('Digit')) return code.slice(5);
  if (code.startsWith('Numpad') && /^\d$/.test(e.key)) return e.key;
  // Only when the key types a character: an IME key (半角/全角 on a Japanese keyboard is
  // Backquote) or a dead key keeps its own name and runs no hotkey.
  if (CODE_KEYS[code] && e.key.length === 1) return CODE_KEYS[code];
  const k = e.key.toLowerCase();
  if (k === ' ') return 'space';
  if (k === 'del') return 'delete';
  if (k === 'esc') return 'escape';
  if (k === '~') return '`';
  return k;
}

export function matchesShortcut(e: KeyboardEvent, s: Shortcut): boolean {
  return (e.ctrlKey || e.metaKey) === s.ctrl && e.shiftKey === s.shift && e.altKey === s.alt && eventKey(e) === s.key;
}

/** Commands bound to a key ("Ctrl+Y / Ctrl+Shift+Z" style alternatives are split on '/'). */
export function shortcutsOf(c: { key?: string }): Shortcut[] {
  if (!c.key) return [];
  return c.key
    .split('/')
    .map((k) => parseShortcut(k))
    .filter((s): s is Shortcut => !!s);
}
