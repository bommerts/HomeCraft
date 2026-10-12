// Interface theme (Chief Architect X18 dark mode): Preferences > Colors >
// Interface Colors = System / Force Light / Force Dark. Sets
// `<html data-theme="light|dark">` (and `data-theme-mode` = the choice) so the
// tokens in theme.css restyle every menu, toolbar, dialog, side window and
// the status bar; in the desktop app it also sets Electron's
// nativeTheme.themeSource (native title bar and menus) when the preload
// exposes `desktop.setTheme(mode)` (IPC channel `theme:set`).
//
// View colours (plan background, selection, handles...) are separate, as in
// Chief: the plan stays white in dark mode unless Plan/Detail Background is
// changed (Preferences > Colors, with a one-click "Dark plan background").
//
// Contract (CHIEF-UI §11.2): setInterfaceTheme('system' | 'light' | 'dark').

import './theme.css';
import type { App } from '../app';
import { PREFS_KEY } from '../prefs';
import { commands, registerCommand, registerFeature, registerPrefsSection } from '../registry';
import {
  DARK_PLAN_COLORS,
  DEFAULT_EDIT_PREFS,
  DEFAULT_VIEW_COLORS,
  EDIT_PREFS_KEY,
  editPrefs,
  VIEW_COLORS_KEY,
  viewColors,
  type EditPrefs,
  type ViewColors,
} from '../view-colors';

export type InterfaceTheme = 'system' | 'light' | 'dark';

export const THEME_PREF = 'interfaceTheme';

const THEMES: InterfaceTheme[] = ['system', 'light', 'dark'];

export function isInterfaceTheme(v: unknown): v is InterfaceTheme {
  return typeof v === 'string' && (THEMES as string[]).includes(v);
}

/** The theme actually shown for a choice, given whether the OS is in dark mode. */
export function resolveTheme(mode: InterfaceTheme, systemDark: boolean): 'light' | 'dark' {
  return mode === 'system' ? (systemDark ? 'dark' : 'light') : mode;
}

let app: App | null = null;
let current: InterfaceTheme = 'system';
const listeners: ((effective: 'light' | 'dark') => void)[] = [];

const media = typeof window !== 'undefined' && window.matchMedia ? window.matchMedia('(prefers-color-scheme: dark)') : null;

function systemDark(): boolean {
  return !!media?.matches;
}

/** The interface theme choice (Use System / Force Light / Force Dark). */
export function interfaceTheme(): InterfaceTheme {
  return current;
}

/** 'light' or 'dark': what the interface shows now. */
export function effectiveTheme(): 'light' | 'dark' {
  return resolveTheme(current, systemDark());
}

/** Called with the effective theme whenever it changes (e.g. the 3D view or canvases repaint). */
export function onThemeChange(fn: (effective: 'light' | 'dark') => void): void {
  listeners.push(fn);
}

interface DesktopTheme {
  setTheme?: (mode: InterfaceTheme) => unknown;
}

function apply(): void {
  if (typeof document === 'undefined') return;
  const root = document.documentElement;
  const eff = effectiveTheme();
  const changed = root.dataset.theme !== eff;
  root.dataset.theme = eff;
  root.dataset.themeMode = current;
  root.style.colorScheme = eff;
  try {
    const desktop = (window as unknown as { desktop?: DesktopTheme }).desktop;
    void desktop?.setTheme?.(current);
  } catch (err) {
    console.error('Could not set the native theme', err);
  }
  if (changed) {
    for (const fn of listeners) {
      try {
        fn(eff);
      } catch (err) {
        console.error(err);
      }
    }
  }
}

/** Switch the interface theme (saved in the user's preferences). */
export function setInterfaceTheme(mode: InterfaceTheme): void {
  if (!isInterfaceTheme(mode)) return;
  current = mode;
  if (app && app.prefs.get(THEME_PREF) !== mode) app.prefs.set(THEME_PREF, mode);
  else if (!app) {
    try {
      const raw = localStorage.getItem(PREFS_KEY);
      const data = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
      data[THEME_PREF] = mode;
      localStorage.setItem(PREFS_KEY, JSON.stringify(data));
    } catch {
      // Storage unavailable: the choice lasts for this session.
    }
  }
  apply();
}

// Apply the saved choice as early as possible (before the UI is built) so there is no flash of the wrong theme.
try {
  const raw = typeof localStorage !== 'undefined' ? localStorage.getItem(PREFS_KEY) : null;
  const saved = raw ? (JSON.parse(raw) as Record<string, unknown>)[THEME_PREF] : undefined;
  if (isInterfaceTheme(saved)) current = saved;
} catch {
  // ignore unreadable preferences
}
apply();
media?.addEventListener?.('change', () => {
  if (current === 'system') apply();
});

// ---------------------------------------------------------------------------
// Preferences: Appearance (interface colours), Colors (view colours), Edit (handles, crosshairs)

function setView(a: App, patch: Partial<ViewColors> | null): void {
  a.prefs.set(VIEW_COLORS_KEY, patch === null ? {} : { ...viewColors(a.prefs), ...patch });
  a.editor.requestDraw();
}

function setEdit(a: App, patch: Partial<EditPrefs>): void {
  a.prefs.set(EDIT_PREFS_KEY, { ...editPrefs(a.prefs), ...patch });
  a.editor.requestDraw();
}

/** Preferences > Appearance keys (read by contextmenu.ts, menu-model.ts and toolbar.ts). */
export const APPEARANCE_PREFS = {
  /** 'show' | 'twice' (Click Twice to Display) | 'off'. */
  contextMenus: 'contextMenus',
  /** Menus > Show Icons (default on). */
  menuShowIcons: 'menuShowIcons',
  /** Toolbars: 'palette' (Child Tool Palette, default) | 'dropdown'. */
  toolbarMode: 'toolbarMode',
  /** Toolbars > Button Size in px: 20 (default), 24 or 32. */
  toolbarButtonSize: 'toolbarButtonSize',
} as const;

registerPrefsSection({
  id: 'appearance-interface',
  title: 'Appearance',
  order: 1,
  fields: (a) => [
    {
      kind: 'select',
      label: 'Contextual menus',
      value: String(a.prefs.get(APPEARANCE_PREFS.contextMenus) ?? 'show'),
      options: [
        { value: 'show', label: 'Show Contextual Menus' },
        { value: 'twice', label: 'Click Twice to Display' },
        { value: 'off', label: 'Do Not Show' },
      ],
      set: (v) => a.prefs.set(APPEARANCE_PREFS.contextMenus, v),
    },
    {
      kind: 'checkbox',
      label: 'Show icons in menus',
      value: a.prefs.get(APPEARANCE_PREFS.menuShowIcons) !== false,
      set: (v) => a.prefs.set(APPEARANCE_PREFS.menuShowIcons, v),
    },
    {
      kind: 'select',
      label: 'Toolbars',
      value: a.prefs.get(APPEARANCE_PREFS.toolbarMode) === 'dropdown' ? 'dropdown' : 'palette',
      options: [
        { value: 'palette', label: 'Child Tool Palette' },
        { value: 'dropdown', label: 'Drop Down' },
      ],
      set: (v) => a.prefs.set(APPEARANCE_PREFS.toolbarMode, v),
    },
    {
      kind: 'select',
      label: 'Toolbar button size',
      value: String(a.prefs.get(APPEARANCE_PREFS.toolbarButtonSize) ?? 20),
      options: [
        { value: '20', label: '20 px (default)' },
        { value: '24', label: '24 px' },
        { value: '32', label: '32 px' },
      ],
      set: (v) => a.prefs.set(APPEARANCE_PREFS.toolbarButtonSize, Number(v)),
    },
    {
      kind: 'select',
      label: 'Wall fill in plan',
      value: editPrefs(a.prefs).wallFill,
      options: [
        { value: 'none', label: 'Layer lines only (Chief default)' },
        { value: 'solid', label: 'Solid fill (poché)' },
      ],
      set: (v) => setEdit(a, { wallFill: v === 'solid' ? 'solid' : 'none' }),
    },
    {
      kind: 'checkbox',
      label: 'Color (off = grayscale plan)',
      value: editPrefs(a.prefs).color,
      set: (v) => setEdit(a, { color: v }),
    },
  ],
});

registerPrefsSection({
  id: 'view-colors',
  title: 'Colors',
  order: 2,
  fields: (a) => {
    const c = viewColors(a.prefs);
    const color = (label: string, key: keyof ViewColors): { kind: 'color'; label: string; value: string; set(v: string): void } => ({
      kind: 'color',
      label,
      value: String(c[key]),
      set: (v: string) => setView(a, { [key]: v } as Partial<ViewColors>),
    });
    const pct = (label: string, key: 'selectionLineOpacity' | 'selectionFillOpacity') => ({
      kind: 'number' as const,
      label,
      value: Math.round(c[key] * 100),
      min: 0,
      max: 100,
      step: 5,
      unit: '%',
      set: (v: number) => setView(a, { [key]: Math.max(0, Math.min(100, v)) / 100 } as Partial<ViewColors>),
    });
    return [
      color('Plan/Detail background', 'planBackground'),
      color('Selection line', 'selectionLine'),
      pct('Selection line opacity', 'selectionLineOpacity'),
      color('Selection fill', 'selectionFill'),
      pct('Selection fill opacity', 'selectionFillOpacity'),
      color('Handle fill', 'handleFill'),
      color('Secondary handle fill', 'secondaryHandleFill'),
      color('Selected edge handle fill', 'selectedEdgeHandleFill'),
      color('Reference grid', 'referenceGrid'),
      color('Reference display', 'reference'),
      color('Snap indicators', 'snap'),
      color('Crosshairs', 'crosshair'),
      { kind: 'button', label: 'Dark plan background', run: () => setView(a, DARK_PLAN_COLORS) },
      { kind: 'button', label: 'Reset view colors', run: () => setView(a, null) },
      // Chief: Interface Colors sits on the Colors panel, below View Colors.
      {
        kind: 'select',
        label: 'Interface colors',
        value: interfaceTheme(),
        options: [
          { value: 'system', label: 'System' },
          { value: 'light', label: 'Force Light' },
          { value: 'dark', label: 'Force Dark' },
        ],
        set: (v) => setInterfaceTheme(v as InterfaceTheme),
      },
    ];
  },
});

registerPrefsSection({
  id: 'edit-display',
  title: 'Edit',
  order: 3,
  fields: (a) => {
    const e = editPrefs(a.prefs);
    return [
      { kind: 'checkbox', label: 'Crosshairs in plan views', value: e.crosshairs, set: (v) => setEdit(a, { crosshairs: v }) },
      { kind: 'number', label: 'Crosshair size', value: e.crosshairSize, min: 1, max: 100, step: 5, unit: '%', set: (v) => setEdit(a, { crosshairSize: v }) },
      { kind: 'number', label: 'Edit handle size', value: e.handleSize, min: 1, max: 12, step: 1, set: (v) => setEdit(a, { handleSize: v }) },
      { kind: 'checkbox', label: 'Show start and end indicators', value: e.startEndIndicators, set: (v) => setEdit(a, { startEndIndicators: v }) },
      {
        kind: 'select',
        label: 'Marquee select',
        value: e.marquee,
        options: [
          { value: 'contained', label: 'Select Contained' },
          { value: 'intersected', label: 'Select Intersected' },
          { value: 'center', label: 'Select Center' },
        ],
        set: (v) => setEdit(a, { marquee: v === 'intersected' || v === 'center' ? v : 'contained' }),
      },
    ];
  },
});

// Chief's Snap Distance (Preferences > Snap Properties > Options): how near a click selects and snaps take hold.
registerPrefsSection({
  id: 'snap-distance',
  title: 'Options',
  order: 2,
  path: ['Snap Properties'],
  keywords: ['snap', 'distance', 'select', 'pixels'],
  fields: (a) => [
    { kind: 'number', label: 'Snap distance', value: editPrefs(a.prefs).snapDistance, min: 1, max: 50, step: 1, unit: 'px', set: (v) => setEdit(a, { snapDistance: v }) },
  ],
});

// View > Crosshairs and View > Color (Chief's toggles). Registered only if nobody else owns the ids.
if (!commands.get('view.crosshairs')) {
  registerCommand({
    id: 'view.crosshairs',
    label: 'Crosshairs',
    menu: 'View',
    order: 12,
    checked: (a) => editPrefs(a.prefs).crosshairs,
    run: (a) => setEdit(a, { crosshairs: !editPrefs(a.prefs).crosshairs }),
  });
}
if (!commands.get('view.color')) {
  registerCommand({
    id: 'view.color',
    label: 'Color',
    menu: 'View',
    order: 13,
    checked: (a) => editPrefs(a.prefs).color,
    run: (a) => setEdit(a, { color: !editPrefs(a.prefs).color }),
  });
}

// View > Coordinate System Indicator > Floating / Fixed / Origin (plan views).
for (const [id, label, key] of [
  ['view.axesFloating', 'Floating', 'axesFloating'],
  ['view.axesFixed', 'Fixed', 'axesFixed'],
  ['view.axesOrigin', 'Origin', 'axesOrigin'],
] as const) {
  if (commands.get(id)) continue;
  registerCommand({
    id,
    label,
    menu: 'View/Coordinate System Indicator',
    order: 14,
    checked: (a) => editPrefs(a.prefs)[key],
    run: (a) => setEdit(a, { [key]: !editPrefs(a.prefs)[key] }),
  });
}

registerFeature({
  id: 'interface-theme',
  init(a) {
    app = a;
    const saved = a.prefs.get(THEME_PREF);
    if (isInterfaceTheme(saved)) current = saved;
    apply();
    a.prefs.onChange(() => {
      // No stored choice (e.g. Preferences cancelled before one was saved) means System.
      const v = a.prefs.get(THEME_PREF);
      const want = isInterfaceTheme(v) ? v : 'system';
      if (want !== current) {
        current = want;
        apply();
      }
    });
    // Repaint the plan when the theme changes (its overlays use theme-aware label backgrounds).
    onThemeChange(() => a.editor.requestDraw());
  },
});

export { DEFAULT_EDIT_PREFS, DEFAULT_VIEW_COLORS };
