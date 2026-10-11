// The application object handed to every feature callback. It ties together
// the plan store, the 2D editor, the 3D view, the UI shell, user preferences
// and file access. Feature code receives it as a parameter; it is also
// available as `getApp()` once main.ts has created it.

import type { EntityRef } from './drawing';
import type { Level, PlanStore } from './model';
import type { Field, PropSection } from './registry';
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
  onChange(fn: () => void): void;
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
}

export interface LoadPlanOptions {
  /** File path the plan now belongs to (desktop); null/absent = a new, unsaved plan. */
  path?: string | null;
  /** Display name (e.g. an opened browser file's name); defaults to the path's file name. */
  name?: string | null;
  /** Ask before discarding unsaved changes to the current plan. Default true. */
  confirm?: boolean;
}

export interface App {
  store: PlanStore;
  editor: PlanEditor;
  view3d: View3D;
  ui: Ui;
  prefs: Prefs;
  files: Files;

  /** The level being edited in the plan. */
  readonly levelId: string;
  level(): Level;
  setLevel(id: string): void;

  readonly selection: EntityRef[];
  select(sel: EntityRef | EntityRef[] | null): void;

  /** Active plan tool id. */
  readonly tool: string;
  setTool(id: string): void;

  /** 'plan' | 'split' | '3d' | 'walk' or a registered workspace view id. */
  readonly layout: string;
  setLayout(id: string): void;

  /** Visibility of a layer in the active (or given) layer set. */
  isLayerVisible(layerId: string, layerSetId?: string): boolean;
  isLayerVisible3d(layerId: string): boolean;

  runCommand(id: string): void;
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
