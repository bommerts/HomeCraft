// Core menu commands (File, Edit, View, Help), the Preferences and Default
// Settings dialogs, and the core sections in them.
//
// The commands are registered when this module loads, before any feature
// folder, so a feature can replace one by id (e.g. a templates feature
// re-registering 'file.new' and calling app.loadPlan). main.ts supplies the
// file actions with registerCoreCommands().

import { PRODUCT_NAME, versionLine } from './product';
import type { App, UnitSystem } from './app';
import { autoMergeOn, type PlanSettings } from './model';
import { DEFAULT_PREFS } from './prefs';
import { editTools } from './edit-tools';
import { commands, entityTypes, registerCommand, registerDefaultsSection, registerPrefsSection, tools, type Field } from './registry';
import { MENU_BAR, type MenuSpec } from './ui/menu-bar';
import { openDefaults } from './ui/defaults-dialog';
import { DEFAULT_KEYMAP, formatKey, KEY_SCOPES, keysFor, type KeyScope } from './ui/hotkeys';
import { resetDialogPlacements } from './ui/dialog';
import { openPreferences as openPreferencesDialog } from './ui/prefs-dialog';
// Specification dialogs: the Open Object command (edit.openObject), double-click in 3D, Enter.
import './ui/spec-dialog';

export interface CoreActions {
  newPlan(): void | Promise<void>;
  openPlan(): void | Promise<void>;
  savePlan(saveAs: boolean): void | Promise<void>;
  loadSample(): void | Promise<void>;
}

let actions: CoreActions | null = null;

/** Supply the file actions behind the core File commands (called once by main.ts). */
export function registerCoreCommands(a: CoreActions): void {
  actions = a;
}

function act(): CoreActions {
  if (!actions) throw new Error('The app has not started yet.');
  return actions;
}

/** Plan-editing commands only apply where the plan (or 3D selection) is showing. */
const planShowing = (app: App): boolean => app.layout === 'plan' || app.layout === 'split' || app.layout === '3d';

// File
registerCommand({ id: 'file.new', label: 'New Plan', menu: 'File', order: 10, key: 'Ctrl+N', run: () => act().newPlan() });
registerCommand({ id: 'file.open', label: 'Open…', menu: 'File', order: 20, key: 'Ctrl+O', run: () => act().openPlan() });
registerCommand({ id: 'file.save', label: 'Save', menu: 'File', order: 30, key: 'Ctrl+S', run: () => act().savePlan(false) });
// Save As has no key: Ctrl+Shift+S is Chief's Build Framing.
registerCommand({ id: 'file.saveAs', label: 'Save As…', menu: 'File', order: 40, run: () => act().savePlan(true) });
registerCommand({ id: 'file.sample', label: 'Load Sample House', menu: 'File', order: 50, separator: true, run: () => act().loadSample() });

// Edit
registerCommand({ id: 'edit.undo', label: 'Undo', menu: 'Edit', order: 1, key: 'Ctrl+Z', enabled: (app) => app.store.canUndo, run: (app) => app.store.undo() });
registerCommand({
  id: 'edit.redo',
  label: 'Redo',
  menu: 'Edit',
  order: 2,
  key: 'Ctrl+Y / Ctrl+Shift+Z',
  enabled: (app) => app.store.canRedo,
  run: (app) => app.store.redo(),
});
const hasSel = (app: App): boolean => planShowing(app) && app.selection.length > 0;
/** Something selected can be copied (its type copies and pastes). */
const canCopySelection = (app: App): boolean =>
  hasSel(app) &&
  app.selection.some((r) => {
    const t = entityTypes.get(r.type);
    return !!t?.copy && !!t.paste;
  });
registerCommand({ id: 'edit.cut', label: 'Cut', menu: 'Edit', order: 10, key: 'Ctrl+X', separator: true, enabled: canCopySelection, run: (app) => app.editor.cut() });
registerCommand({ id: 'edit.copy', label: 'Copy', menu: 'Edit', order: 11, key: 'Ctrl+C', enabled: canCopySelection, run: (app) => void app.editor.copySelection() });
registerCommand({
  id: 'edit.paste',
  label: 'Paste',
  menu: 'Edit',
  order: 12,
  key: 'Ctrl+V',
  enabled: (app) => planShowing(app) && app.editor.canPaste,
  // Chief: Paste turns on Paste mode; a click in the plan places the copy (Paste Hold Position pastes in place).
  run: (app) => app.editor.beginPasteMode(),
});
// Duplicate has no key: Ctrl+D is Chief's Make Parallel/Perpendicular.
registerCommand({ id: 'edit.duplicate', label: 'Duplicate', menu: 'Edit', order: 13, enabled: canCopySelection, run: (app) => app.editor.duplicate() });
registerCommand({ id: 'edit.delete', label: 'Delete', menu: 'Edit', order: 14, key: 'Delete', enabled: hasSel, run: (app) => app.editor.deleteSelection() });
registerCommand({ id: 'edit.selectAll', label: 'Select All', menu: 'Edit', order: 15, key: 'Ctrl+A', enabled: planShowing, run: (app) => app.editor.selectAll() });
registerCommand({ id: 'edit.prefs', label: 'Preferences…', menu: 'Edit', order: 90, separator: true, run: (app) => openPreferences(app) });
registerCommand({ id: 'edit.defaults', label: 'Default Settings…', menu: 'Edit', order: 91, run: (app) => openDefaultSettings(app) });

// View
const layout = (id: string, label: string, key: string, order: number): void =>
  registerCommand({ id: `view.${id}`, label, menu: 'View', order, key, checked: (app) => app.layout === id, run: (app) => app.setLayout(id) });
layout('plan', 'Plan', '1', 1);
layout('split', 'Split (Plan + 3D)', '2', 2);
layout('3d', '3D', '3', 3);
layout('walk', 'Walk Through', '4', 4);
registerCommand({ id: 'view.fit', label: 'Fit Plan to Window', menu: 'View', order: 10, key: 'Home', separator: true, run: (app) => app.editor.fitToPlan() });
registerCommand({
  id: 'view.grid',
  label: 'Show Grid',
  menu: 'View',
  order: 11,
  checked: (app) => !!app.prefs.get('showGrid'),
  run: (app) => app.prefs.set('showGrid', !app.prefs.get('showGrid')),
});
registerCommand({
  id: 'view.levelsAbove',
  label: 'Show Levels Above Current (3D)',
  menu: 'View',
  order: 12,
  checked: (app) => app.view3d.showLevelsAbove,
  run: (app) => {
    app.view3d.showLevelsAbove = !app.view3d.showLevelsAbove;
  },
});
registerCommand({ id: 'view.frame3d', label: 'Frame House in 3D', menu: 'View', order: 13, run: (app) => app.view3d.frameHouse() });

// Help
registerCommand({ id: 'help.keys', label: 'Keyboard Shortcuts', menu: 'Help', order: 1, key: 'F1', run: (app) => showShortcuts(app) });
registerCommand({ id: 'help.about', label: 'About Open Architect', menu: 'Help', order: 2, run: (app) => showAbout(app) });

// ---------------------------------------------------------------------------
// Dialogs

/** Edit > Preferences (Chief-style paneled dialog, core/ui/prefs-dialog.ts). */
export async function openPreferences(app: App, panel?: string): Promise<void> {
  openPreferencesDialog(panel, app);
}

/** Edit > Default Settings (X18 searchable tree, core/ui/defaults-dialog.ts). */
export async function openDefaultSettings(app: App, filter?: string): Promise<void> {
  openDefaults(filter, app);
}

/** Where a hotkey limited to some views works (KEY_SCOPES), for the hotkey list. */
const SCOPE_TEXT: Record<KeyScope, string> = { plan: 'plan', '3d': '3D views', layout: 'layout', model: 'plan and 3D views' };

/** A menu label without its access-key marks ("&&" is a literal "&") and trailing ellipsis. */
const plainLabel = (s: string): string => s.replace(/&&/g, '\u0000').replace(/&/g, '').replace(/\u0000/g, '&').replace(/(…|\.\.\.)$/, '');

/** Chief's menu path of every id the menus name ("Build › Wall › Straight Exterior Wall"), first place wins. */
function menuPaths(): Map<string, string> {
  const out = new Map<string, string>();
  const walk = (items: readonly MenuSpec[], path: string[]): void => {
    for (const s of items) {
      if (s.kind === 'sub') walk(s.items, [...path, plainLabel(s.label)]);
      else if (s.kind === 'item')
        for (const r of s.refs) {
          const id = r.replace(/^(tool|panel|view):/, '');
          if (!out.has(id)) out.set(id, [...path, plainLabel(s.label)].join(' › '));
        }
    }
  };
  for (const t of MENU_BAR) walk(t.items, [plainLabel(t.label)]);
  return out;
}

/**
 * Help > Create Hotkey List: the keys that run something, from the X18 keymap
 * (core/ui/hotkeys.ts) and the commands' and tools' own keys, then the plan
 * editor's keys and hold keys.
 */
function showShortcuts(app: App): void {
  void app.ui.dialog({
    title: 'Keyboard Shortcuts',
    width: '560px',
    body: (el) => {
      const table = document.createElement('table');
      table.className = 'keys-table';
      const row = (k: string, what: string): void => {
        const tr = document.createElement('tr');
        const a = document.createElement('td');
        const kbd = document.createElement('kbd');
        kbd.textContent = k;
        a.append(kbd);
        const b = document.createElement('td');
        b.textContent = what;
        tr.append(a, b);
        table.append(tr);
      };
      const head = (t: string): void => {
        const tr = document.createElement('tr');
        const td = document.createElement('td');
        td.colSpan = 2;
        td.className = 'keys-head';
        td.textContent = t;
        tr.append(td);
        table.append(tr);
      };
      // The X18 keymap in its order, by Chief menu path: one row per key and view, for what is registered.
      head('Default hotkeys');
      const paths = menuPaths();
      const listed = new Set<string>();
      for (const id of Object.keys(DEFAULT_KEYMAP)) {
        // Ids nobody registered keep their key reserved but run nothing: not listed.
        const own = commands.get(id)?.label ?? tools.get(id)?.label;
        const et = own ? undefined : editTools.get(id)?.label;
        if (!own && !et) continue;
        const label = paths.get(id) ?? (et ? `Edit Toolbar › ${et}` : own!);
        const keys = keysFor(id);
        const scope = KEY_SCOPES[id];
        const seen = `${keys[0] ?? ''}|${scope ?? ''}`;
        if (!keys.length || listed.has(seen)) continue;
        listed.add(seen);
        row(keys.map(formatKey).join(' / '), plainLabel(label) + (scope ? ` (${SCOPE_TEXT[scope]})` : ''));
      }
      // Keys outside the keymap: commands' own keys (never an X18 key) and, with the classic preset, tool keys (plan only).
      const other: [string, string][] = [];
      for (const c of commands.all()) {
        const keys = c.id in DEFAULT_KEYMAP ? [] : keysFor(c.id);
        if (keys.length) other.push([keys.map(formatKey).join(' / '), plainLabel(c.label)]);
      }
      for (const t of tools.all()) {
        const k = t.key && formatKey(t.key.length === 1 ? t.key.toUpperCase() : t.key);
        if (k && !keysFor(t.id).map(formatKey).includes(k)) other.push([k, `${plainLabel(t.label)} (plan)`]);
      }
      if (other.length) head('Other keys');
      for (const [k, what] of other) row(k, what);
      head('Plan editing');
      row('Esc', 'Cancel the action in progress, else clear the selection, else go back to the previous tool');
      row('Shift+Esc', 'Go forward to the next tool');
      row('Delete / Backspace', 'Delete the selection');
      row('Enter', 'Open the selected object (as Ctrl+E or a double-click)');
      row('Arrows', 'Nudge the selection one Snap Grid unit; with nothing selected, scroll the plan 12" (300 mm)');
      row('Shift+arrows', 'Nudge the selection one Reference Grid step (48", 1 m)');
      if (app.prefs.get('hotkeyPreset') === 'classic') row('R / Shift+R', 'Rotate the selection 90° clockwise / counter-clockwise (classic keys)');
      row('Tab / Enter (drawing walls)', 'Enter Coordinates; after a typed length, Enter draws a wall that long');
      row('Shift+click / Ctrl+click', 'Add to the selection / toggle in or out of it');
      row('Shift+drag / Ctrl+drag', 'Marquee that adds / toggles');
      row('Right-click', 'Select the object and open its contextual menu (the tool stays)');
      row('Two mouse buttons', 'Cancel, like Esc');
      row('Wheel', 'Zoom about the pointer');
      row('Middle drag', 'Pan the plan');
      head('Hold keys while drawing or dragging');
      row('Shift', 'Restrict angles to 45° / 90°');
      row('Ctrl', 'Unrestricted: no angle, grid or object snaps');
      row('S', 'Suspend Object Snaps');
      row('Alt, right drag', 'Wall tools: draw continuously. A wall\'s Move handle: move at Allowed Angles');
      head('Walk-through');
      row('W A S D / arrows', 'Move (Shift to run), mouse to look');
      row('Esc', 'Release the mouse; Esc again leaves walk-through');
      el.append(table);
    },
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

function showAbout(app: App): void {
  void app.ui.dialog({
    title: `About ${PRODUCT_NAME}`,
    body: `${PRODUCT_NAME}\n${versionLine()}\n\nDraw a house in 2D and walk through it in 3D.\n\nBuilt with TypeScript, three.js and Electron (MIT-licensed). Plans are saved as .house files (JSON); lengths are stored in inches.`,
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

// ---------------------------------------------------------------------------
// Preferences: core section

const isMetric = (u: UnitSystem): boolean => u === 'mm' || u === 'cm' || u === 'm';
/** Default snap grids: 1" for imperial units, 10 mm for metric. */
export const IMPERIAL_GRID = 1;
export const METRIC_GRID = 10 / 25.4;

registerPrefsSection({
  id: 'core',
  title: 'Units',
  order: 0,
  path: ['New Plans'],
  keywords: ['units', 'metric', 'imperial', 'fraction'],
  fields: (app) => {
    const units = app.prefs.get('units');
    return [
      {
        kind: 'select',
        label: 'Units',
        value: units,
        options: [
          { value: 'ft-in', label: 'Feet and inches (12\' 6")' },
          { value: 'in', label: 'Inches (150")' },
          { value: 'mm', label: 'Millimetres' },
          { value: 'cm', label: 'Centimetres' },
          { value: 'm', label: 'Metres' },
        ],
        set: (v) => {
          const next = v as UnitSystem;
          const grid = Number(app.prefs.get('grid'));
          // Swap the default grid when switching between imperial and metric.
          if (isMetric(next) && !isMetric(units) && Math.abs(grid - IMPERIAL_GRID) < 1e-6) app.prefs.set('grid', METRIC_GRID);
          else if (!isMetric(next) && isMetric(units) && Math.abs(grid - METRIC_GRID) < 1e-6) app.prefs.set('grid', IMPERIAL_GRID);
          app.prefs.set('units', next);
        },
      },
      ...(isMetric(units)
        ? []
        : [
            {
              kind: 'select' as const,
              label: 'Fraction precision',
              value: String(app.prefs.get('fraction')),
              options: [
                { value: '2', label: '1/2"' },
                { value: '4', label: '1/4"' },
                { value: '8', label: '1/8"' },
                { value: '16', label: '1/16"' },
              ],
              set: (v: string) => app.prefs.set('fraction', Number(v)),
            },
          ]),
    ];
  },
});

// Chief's Preferences panels for the rest (core/ui/settings-trees.ts places them by id).
registerPrefsSection({
  id: 'core.snap',
  title: 'Grid Snaps',
  order: 1,
  path: ['Snap Properties'],
  keywords: ['grid', 'snap'],
  fields: (app) => [
    { kind: 'length', label: 'Snap grid', value: app.prefs.get('grid'), min: 0.03, set: (v) => app.prefs.set('grid', v) },
    { kind: 'checkbox', label: 'Show grid', value: !!app.prefs.get('showGrid'), set: (v) => app.prefs.set('showGrid', v) },
  ],
});

registerPrefsSection({
  id: 'core.autosave',
  title: 'Auto Save',
  order: 2,
  path: ['File Management'],
  fields: (app) => [
    { kind: 'checkbox', label: 'Autosave between sessions', value: !!app.prefs.get('autosave'), set: (v) => app.prefs.set('autosave', v) },
  ],
});

registerPrefsSection({
  id: 'core.dialogs',
  title: 'Dialogs',
  order: 3,
  path: ['Dialogs/Side Windows'],
  fields: (app) => [
    {
      kind: 'select',
      label: 'Save Dialog Size/Position',
      value: String(app.prefs.get('dialogMemory') ?? 'always'),
      options: [
        { value: 'always', label: 'Always' },
        { value: 'session', label: 'Per Session' },
        { value: 'never', label: 'Never' },
      ],
      set: (v) => app.prefs.set('dialogMemory', v),
    },
    {
      kind: 'checkbox',
      label: 'Open Dialogs to the Last Panel Visited',
      value: !!app.prefs.get('dialogLastPanel'),
      set: (v) => app.prefs.set('dialogLastPanel', v),
    },
    {
      kind: 'select',
      label: 'Dialog Previews',
      value: app.prefs.get('dialogPreview') === 'vector' ? 'vector' : 'standard',
      options: [
        { value: 'standard', label: 'Standard' },
        { value: 'vector', label: 'Vector View' },
      ],
      set: (v) => app.prefs.set('dialogPreview', v),
    },
  ],
});

registerPrefsSection({
  id: 'core.reset',
  title: 'Reset Options',
  order: 99,
  path: ['Reset Options'],
  fields: (app) => [
    {
      kind: 'button',
      label: 'Reset Dialog Sizes',
      run: () => {
        resetDialogPlacements();
        app.ui.toast('Dialog sizes and positions are reset.', 'success');
      },
    },
    {
      kind: 'button',
      label: 'Reset Preferences…',
      danger: true,
      run: async () => {
        if (!(await app.ui.confirm('Restore all preferences to the values originally installed with the program?', 'Reset Preferences'))) return;
        for (const k of Object.keys(app.prefs.data)) {
          if (k === 'recentFiles') continue;
          if (Object.prototype.hasOwnProperty.call(DEFAULT_PREFS, k)) app.prefs.set(k, structuredClone(DEFAULT_PREFS[k]));
          else app.prefs.set(k, undefined);
        }
        for (const [k, v] of Object.entries(DEFAULT_PREFS)) if (k !== 'recentFiles') app.prefs.set(k, structuredClone(v));
      },
    },
  ],
});

// ---------------------------------------------------------------------------
// Default settings: core sections (plan settings, undoable)

function setting(app: App, fn: (s: PlanSettings) => void): void {
  app.store.commit((d) => fn(d.settings));
}

/**
 * General Wall Defaults > Auto Merge Collinear Walls (Chief; on by default):
 * collinear walls of one specification joined end to end become one wall.
 */
export function autoMergeField(app: App): Field {
  return {
    kind: 'checkbox',
    label: 'Auto Merge Collinear Walls',
    value: autoMergeOn(app.store.data.settings),
    // Stored either way, so Restore Defaults and Import Settings (which merge in the keys they have) turn it back on.
    set: (v) => setting(app, (x) => void (x.autoMergeCollinearWalls = v)),
  };
}

registerDefaultsSection({
  id: 'walls',
  title: 'Walls',
  order: 0,
  fields: (app) => {
    const s = app.store.data.settings;
    return [
      { kind: 'length', label: 'Exterior wall thickness', value: s.exteriorWallThickness, min: 1, set: (v) => setting(app, (x) => (x.exteriorWallThickness = v)) },
      { kind: 'length', label: 'Interior wall thickness', value: s.interiorWallThickness, min: 1, set: (v) => setting(app, (x) => (x.interiorWallThickness = v)) },
      autoMergeField(app),
    ];
  },
});

registerDefaultsSection({
  id: 'floors',
  title: 'Floors & Ceilings',
  order: 10,
  fields: (app) => {
    const s = app.store.data.settings;
    return [
      { kind: 'length', label: 'Ceiling height (new floors)', value: s.ceilingHeight, min: 24, set: (v) => setting(app, (x) => (x.ceilingHeight = v)) },
      { kind: 'length', label: 'Floor structure thickness', value: s.floorThickness, min: 0, set: (v) => setting(app, (x) => (x.floorThickness = v)) },
    ];
  },
});

registerDefaultsSection({
  id: 'doors',
  title: 'Doors',
  order: 20,
  fields: (app) => {
    const s = app.store.data.settings;
    return [
      { kind: 'length', label: 'Width', value: s.door.width, min: 6, set: (v) => setting(app, (x) => (x.door.width = v)) },
      { kind: 'length', label: 'Height', value: s.door.height, min: 12, set: (v) => setting(app, (x) => (x.door.height = v)) },
    ];
  },
});

registerDefaultsSection({
  id: 'windows',
  title: 'Windows',
  order: 30,
  fields: (app) => {
    const s = app.store.data.settings;
    return [
      { kind: 'length', label: 'Width', value: s.window.width, min: 6, set: (v) => setting(app, (x) => (x.window.width = v)) },
      { kind: 'length', label: 'Height', value: s.window.height, min: 6, set: (v) => setting(app, (x) => (x.window.height = v)) },
      { kind: 'length', label: 'Sill height', value: s.window.sill, min: 0, set: (v) => setting(app, (x) => (x.window.sill = v)) },
    ];
  },
});

registerDefaultsSection({
  id: 'location',
  title: 'Location & North',
  order: 40,
  fields: (app) => {
    const s = app.store.data.settings;
    return [
      { kind: 'number', label: 'Latitude', value: s.latitude, min: -90, max: 90, step: 0.1, unit: '°', set: (v) => setting(app, (x) => (x.latitude = v)) },
      { kind: 'number', label: 'Longitude', value: s.longitude, min: -180, max: 180, step: 0.1, unit: '°', set: (v) => setting(app, (x) => (x.longitude = v)) },
      { kind: 'angle', label: 'North (clockwise from up)', value: s.northAngle, set: (v) => setting(app, (x) => (x.northAngle = ((v % 360) + 360) % 360)) },
    ];
  },
});
