// The application object handed to every feature callback. It ties together
// the plan store, the 2D editor, the 3D view, the UI shell, user preferences
// and file access. Feature code receives it as a parameter; it is also
// available as `getApp()` once main.ts has created it.

import type { EntityRef } from './drawing';
import type { Level, PlanStore } from './model';
import type { Field, PropSection, ViewKind } from './registry';
import type { PlanEditor } from './editor2d';
import type { View3D } from './view3d';

export type UnitSystem = 'ft-in' | 'in' | 'mm' | 'cm' | 'm';

/** Per-user settings, saved in localStorage (they are not part of a plan). */
export interface PrefsData {
  units: UnitSystem;
  /** Display precision for imperial fractions: 2, 4, 8, 16. */
  fraction: number;
  /** Snap grid in inches when nothing else snaps. */
  grid: number;
  showGrid: boolean;
  autosave: boolean;
  /** Last N opened files (desktop). */
  recentFiles: string[];
  /** Template id used by File > New. */
  defaultTemplate: string;
  /** Feature-owned preferences, keyed by feature id. */
  [key: string]: unknown;
}

export interface Prefs {
  readonly data: PrefsData;
  get<K extends keyof PrefsData>(key: K): PrefsData[K];
  set<K extends keyof PrefsData>(key: K, value: PrefsData[K]): void;
  onChange(fn: () => void): (() => void) | void;
}

export interface FileFilter {
  name: string;
  extensions: string[];
}

export interface OpenedFile {
  name: string;
  /** Full path on desktop; null in the browser. */
  path: string | null;
  text?: string;
  data?: ArrayBuffer;
}

/** Native file access in the desktop app, with browser download/upload fallbacks. */
export interface Files {
  /** Save data under a suggested name. Returns the saved path/name, or null if cancelled. */
  save(suggestedName: string, data: string | Blob | ArrayBuffer, filters?: FileFilter[]): Promise<string | null>;
  /** Ask the user for a file. */
  open(filters: FileFilter[], binary?: boolean): Promise<OpenedFile | null>;
  /** True inside the Electron desktop app. */
  readonly isDesktop: boolean;
  /**
   * Desktop-only extras exposed by electron/preload.cjs (undefined in the browser).
   * See DesktopApi in core/files.ts.
   */
  readonly desktop: import('./files').DesktopApi | undefined;
}

export interface DialogButton {
  id: string;
  label: string;
  primary?: boolean;
  danger?: boolean;
}

export interface DialogOptions {
  title: string;
  /** Plain text, or a function that fills the dialog body. */
  body?: string | ((el: HTMLElement) => void);
  sections?: PropSection[];
  buttons?: DialogButton[];
  /** CSS width, e.g. '640px'. */
  width?: string;
}

export interface Ui {
  /** Short non-blocking message. */
  toast(message: string, kind?: 'info' | 'error' | 'success'): void;
  /** Modal dialog; resolves with the clicked button id, or null if dismissed. */
  dialog(opts: DialogOptions): Promise<string | null>;
  confirm(message: string, okLabel?: string): Promise<boolean>;
  prompt(message: string, value?: string): Promise<string | null>;
  /** Render editable fields into an element (same widgets as the properties panel). */
  renderFields(el: HTMLElement, fields: Field[]): void;
  /** Re-render the properties panel and side panels. */
  refreshPanels(): void;
  /** Show a side panel tab by id ('properties', 'library', 'layers', ...). */
  showPanel(id: string): void;
  /** Update the status bar hint. */
  setHint(text: string): void;
  /**
   * Rebuild the menu bar and toolbar. Happens automatically (debounced) when
   * commands, tools, tool groups or workspace views are registered after start-up.
   */
  rebuildChrome(): void;
  /** Agent C: the side windows (open, close, toggle by side panel id). */
  readonly sideWindows: SideWindows;
}

// --- Agent C: view tabs (app.views) and side windows (app.ui.sideWindows)

/** One open view window (a tab, or a tile while the views are tiled). */
export interface ViewTabInfo {
  id: string;
  kind: ViewKind;
  /** View type shown in the tab and title bar: "Floor Plan", "Full Camera", "Layout"... */
  typeLabel: string;
  /** Saved view name ("Camera 1", "Working Plan"), if the view has one. */
  name: string | null;
  /** Tab text: "<document> [<type>: <name>]". */
  title: string;
  /** The Floor Plan tab cannot be closed. */
  closable: boolean;
  active: boolean;
  /** The saved camera a 3D tab looks through (plan.cameras id), if any. */
  camId?: string | null;
  /** The workspace view a Layout / Materials List tab shows. */
  workspace?: string | null;
}

export interface ViewOpenOptions {
  /** 'camera' / 'elevation' / 'overview': a saved camera (plan.cameras) to look through. */
  camId?: string;
  /** A registered workspace view id (kinds 'layout', 'materials-list', 'workspace'). */
  workspace?: string;
  /** Make the new tab active. Default true. */
  activate?: boolean;
}

/** Chief's tabbed view windows and the Window menu (tiling, swapping, the open-view list). */
export interface Views {
  /** Open (or activate an open) view of a kind; returns its tab id. */
  open(kind: ViewKind, opts?: ViewOpenOptions): string;
  activate(id: string): void;
  close(id: string): void;
  /** Open views in tab order. */
  list(): ViewTabInfo[];
  readonly active: ViewTabInfo;
  /** 'tabs' (Window > Tab Windows), or tiled vertically ('v', side by side) / horizontally ('h'). */
  readonly tiling: 'tabs' | 'v' | 'h';
  tile(dir: 'v' | 'h'): void;
  untile(): void;
  /** Window > Swap Views: the view that was active before this one. */
  swap(): void;
  next(): void;
  prev(): void;
  /** File > Close All Views (everything but the Floor Plan) / Close All 3D Views. */
  closeAll(only3d?: boolean): void;
  /** Called after tabs open, close or switch. */
  onChange(fn: () => void): void;
}

/** Dockable side windows (Library Browser, Project Browser, Active Layer Display Options...). */
export interface SideWindows {
  show(id: string): void;
  hide(id: string): void;
  toggle(id: string): void;
  isOpen(id: string): boolean;
  /** Open and the front tab of its group (toggles close only a visible window). */
  isVisible?(id: string): boolean;
  /** Preferences > Reset Options > Restore Side Windows. */
  restore(): void;
}

export interface LoadPlanOptions {
  /** File path the plan now belongs to (desktop); null/absent = a new, unsaved plan. */
  path?: string | null;
  /** Display name (e.g. an opened browser file's name); defaults to the path's file name. */
  name?: string | null;
  /** Ask before discarding unsaved changes to the current plan. Default true. */
  confirm?: boolean;
  /** A conversion or recovery has no matching saved file yet. */
  unsaved?: boolean;
}

export interface App {
  store: PlanStore;
  editor: PlanEditor;
  view3d: View3D;
  ui: Ui;
  prefs: Prefs;
  files: Files;
  /** Agent C: the view tabs (Floor Plan, cameras, overviews, elevations, Layout, Materials List). */
  views: Views;

  /** The level being edited in the plan. */
  readonly levelId: string;
  level(): Level;
  setLevel(id: string): void;

  readonly selection: EntityRef[];
  select(sel: EntityRef | EntityRef[] | null): void;

  /** Active plan tool id. */
  readonly tool: string;
  setTool(id: string): void;

  /**
   * The legacy layout name derived from the view tabs: 'plan' (Floor Plan tab
   * active), '3d' (a 3D tab active), 'split' (plan and a 3D view tiled), 'walk'
   * (walk-through tab active) or the active workspace view id. setLayout maps
   * those names onto tabs and tiling (see core/ui/views.ts).
   */
  readonly layout: string;
  setLayout(id: string): void;

  /** Visibility of a layer in the active (or given) layer set. */
  isLayerVisible(layerId: string, layerSetId?: string): boolean;
  isLayerVisible3d(layerId: string): boolean;

  /** Run a command; a command that finishes later (after a dialog) returns its promise. */
  runCommand(id: string): void | Promise<void>;
  /** Current plan file path (desktop) or null. */
  readonly filePath: string | null;
  /** True when the plan has changes that are not saved to a file. */
  readonly dirty: boolean;
  /**
   * Replace the current plan as a whole document (templates, importers that
   * open as a new plan, recovery): asks before discarding unsaved changes,
   * loads the data (migrated like an opened file), resets the file path and
   * name, selection and undo history, and fits the plan and 3D views.
   * Resolves false if the user cancelled; throws if the data can't be read.
   * Use this rather than store.load, which only swaps the data.
   */
  loadPlan(data: unknown, opts?: LoadPlanOptions): Promise<boolean>;
}

let current: App | null = null;

export function setApp(app: App): void {
  current = app;
}

/** The running app. Only valid after startup (inside callbacks, not at module load). */
export function getApp(): App {
  if (!current) throw new Error('App not started yet');
  return current;
}
