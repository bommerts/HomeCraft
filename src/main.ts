// Bootstraps the app: creates the store, preferences, files, 2D editor, 3D
// view and UI shell; imports every feature (src/features/*/index.ts) and
// calls each feature's init(app); then builds menus, toolbar and panels.
// Also owns the document: new/open/save, the "Save changes?" question,
// Auto Save and recovery (core/ui/autosave.ts), files from the system
// (command line, a second launch, drag and drop), and the window title; and
// hands the layout to the view tabs (core/ui/views.ts: Floor Plan, 3D views,
// Layout and Materials List tabs, Window menu tiling).

import './style.css';
import { setApp, type App, type LoadPlanOptions } from './core/app';
// Core commands register at module load, before any feature (so features can override them).
import { registerCoreCommands } from './core/commands';
import { PlanEditor } from './core/editor2d';
import { AppFiles, pickFile, PlanSaves, type DesktopApi, type OpenedPlan } from './core/files';
import { emptyPlan, PlanStore, samplePlan, setHookErrorReporter, type Level } from './core/model';
import { LocalPrefs } from './core/prefs';
import { commands, entityTypes, features, layers, registerCommand, tools, workspaceViews, type EntityRef } from './core/registry';
import { Shell } from './core/ui/shell';
import { is3dKind, windowTitle } from './core/ui/views-model';
import {
  archiveMax,
  archiveMode,
  AutosaveManager,
  DesktopAutosaveBackend,
  LocalAutosaveBackend,
  openRecoveryDialog,
  type AutosaveBackend,
  type AutosaveEntry,
  type DesktopAutosaveApi,
} from './core/ui/autosave';

/** Tools that work in 3D views as well as the plan (a tool may also say so with `views: ['3d']`). */
const THREE_D_TOOLS = new Set(['select', 'paint', 'paint-eyedropper']);
import { View3D } from './core/view3d';
import './core/materials';
import './core/catalog';
import './features';
// --- Agent C: view tabs and the Chief side windows. They read feature modules
// (cameras, layout, schedules, openings, materials), so they load after them.
import { ViewManager } from './core/ui/views';
import './core/ui/library-browser';
import './core/ui/toolpalette';
import './core/ui/project-browser';
import './core/ui/plan-commands';
import { importChiefPlanBytes } from './features/chief-plan';

const PLAN_FILTERS = [{ name: 'Open Architect plan', extensions: ['house'] }];
const OPEN_FILTERS = [
  { name: 'All supported plans', extensions: ['house', 'plan'] },
  { name: 'Open Architect plan', extensions: ['house'] },
  { name: 'Chief Architect plan', extensions: ['plan'] },
  { name: 'JSON', extensions: ['json'] },
];

/** The document side of electron/preload.cjs (beyond core/files.ts's DesktopApi). */
interface DesktopDocs extends DesktopApi {
  setDocState?(state: { name: string; dirty: boolean; key: string }): void;
  onSaveAndClose?(fn: () => void): void;
  finishClose?(): void;
  pendingPlans?(): Promise<string[]>;
  onOpenRequest?(fn: (path: string) => void): void;
  openDroppedPlan?(file: File): Promise<{ path: string; text: string } | null>;
  autosave?: DesktopAutosaveApi;
  archives?: { open(planPath: string | null): Promise<{ error?: string; dir?: string }>; count(planPath: string): Promise<number> };
}

const $ = <T extends HTMLElement>(sel: string): T => document.querySelector<T>(sel)!;

class AppImpl implements App {
  readonly store = new PlanStore();
  readonly prefs = new LocalPrefs();
  readonly files = new AppFiles();
  readonly ui: Shell;
  editor!: PlanEditor;
  view3d!: View3D;
  views!: ViewManager;
  readonly autosave: AutosaveManager;
  filePath: string | null = null;
  /** Display name of the plan's file (browser files have a name but no path). */
  fileName: string | null = null;
  readonly saves = new PlanSaves(this.store);
  private _levelId = 'L1';
  private levelListeners: (() => void)[] = [];

  constructor() {
    this.ui = new Shell(this);
    const desk = this.docs;
    let backend: AutosaveBackend;
    if (desk?.autosave) backend = new DesktopAutosaveBackend(desk.autosave);
    else {
      let ls: Storage | null = null;
      try {
        ls = window.localStorage;
      } catch {
        ls = null;
      }
      backend = new LocalAutosaveBackend(
        ls ?? {
          getItem: () => null,
          setItem: () => {
            throw new Error('storage is not available');
          },
          removeItem: () => undefined,
        },
      );
    }
    // eslint-disable-next-line @typescript-eslint/no-this-alias
    const self = this;
    this.autosave = new AutosaveManager(
      {
        app: this,
        get dirty() {
          return self.dirty;
        },
        get filePath() {
          return self.filePath;
        },
        displayName: () => this.displayName(),
      },
      backend,
    );
  }

  /** The desktop bridge's document API (undefined in the browser). */
  get docs(): DesktopDocs | undefined {
    return this.files.desktop as DesktopDocs | undefined;
  }

  // ---------------------------------------------------------------- levels

  get levelId(): string {
    return this._levelId;
  }

  level(): Level {
    return this.store.level(this._levelId) ?? this.store.data.levels[0];
  }

  setLevel(id: string): void {
    if (!this.store.level(id)) return;
    const changed = id !== this._levelId;
    if (changed) {
      this._levelId = id;
      // Drop selected things that live on other levels.
      const keep = this.selection.filter((r) => {
        const lv = entityTypes.get(r.type)?.levelOf?.(this, r.id);
        return lv === undefined || lv === id;
      });
      if (keep.length !== this.selection.length) this.editor.setSelection(keep);
    }
    this.editor.requestDraw();
    this.view3d.applyVisibility();
    this.ui.refreshPanels();
    if (changed) for (const fn of this.levelListeners) fn();
  }

  /** Called after the current floor changes (the status bar's Floor Level field...). */
  onLevelChange(fn: () => void): void {
    this.levelListeners.push(fn);
  }

  // ---------------------------------------------------------------- selection & tools

  get selection(): EntityRef[] {
    return this.editor.selection;
  }

  select(sel: EntityRef | EntityRef[] | null): void {
    const list = sel === null ? [] : Array.isArray(sel) ? sel : [sel];
    if (list.length) {
      const lv = entityTypes.get(list[0].type)?.levelOf?.(this, list[0].id);
      if (lv && lv !== this._levelId) this.setLevel(lv);
    }
    this.editor.setSelection(list);
  }

  get tool(): string {
    return this.editor.tool;
  }

  setTool(id: string): void {
    // Plan tools work in the Floor Plan: bring its tab forward unless it is on
    // screen. Select Objects works in every view, and tools that also work in
    // 3D (the Material Painter) stay in a 3D tab.
    if (!this.views.planVisible() && id !== 'select') {
      const kind = this.views.active.kind;
      // A workspace view (the layout) may run its own version of the tool.
      const ws = this.views.active.workspace;
      if (ws && workspaceViews.get(ws)?.takeTool?.(this, id)) return;
      const works3d = THREE_D_TOOLS.has(id) || !!tools.get(id)?.views?.includes('3d');
      if (!(works3d && is3dKind(kind))) this.views.activate('plan');
    }
    this.editor.setTool(id);
  }

  // ---------------------------------------------------------------- layout

  /** The legacy layout name, derived from the view tabs (see App.layout). */
  get layout(): string {
    return this.views.layoutName();
  }

  setLayout(next: string): void {
    this.views.setLayout(next);
  }

  // ---------------------------------------------------------------- layers

  isLayerVisible(layerId: string, layerSetId?: string): boolean {
    const d = this.store.data;
    const set = d.layerSets.find((s) => s.id === (layerSetId ?? d.activeLayerSet)) ?? d.layerSets[0];
    const v = set?.overrides[layerId];
    if (v !== undefined) return v;
    return layers.get(layerId)?.visible ?? true;
  }

  isLayerVisible3d(layerId: string): boolean {
    const v = this.store.data.layers3d[layerId];
    if (v !== undefined) return v;
    const l = layers.get(layerId);
    return l ? l.visible3d ?? l.visible ?? true : true;
  }

  // ---------------------------------------------------------------- commands

  runCommand(id: string): void | Promise<void> {
    const c = commands.get(id);
    if (!c) {
      console.warn(`Unknown command ${id}`);
      return;
    }
    // A command (undo, delete, open...) during a drag would interleave with
    // the drag's preview and scramble the undo history: drop the drag first.
    if (this.store.previewing) this.editor.cancelPending();
    try {
      const r = c.run(this);
      if (r && typeof (r as Promise<void>).catch === 'function') {
        return (r as Promise<void>).catch((err) => {
          console.error(err);
          this.ui.toast(`${c.label}: ${err instanceof Error ? err.message : String(err)}`, 'error');
        });
      }
    } catch (err) {
      console.error(err);
      this.ui.toast(`${c.label}: ${err instanceof Error ? err.message : String(err)}`, 'error');
    }
  }

  // ---------------------------------------------------------------- files

  get dirty(): boolean {
    return this.saves.dirty;
  }

  /** The plan's display name without the .house extension. */
  displayName(): string {
    const n = this.fileName ?? (this.filePath ? this.filePath.split(/[\\/]/).pop()! : null);
    return n ? n.replace(/\.(house|json)$/i, '') : 'Untitled';
  }

  private nativeTitle = '';
  private docState = '';

  updateTitle(): void {
    // The page title keeps "<plan> • — <app>" (features read the plan name from it);
    // the desktop window shows Chief's "<plan> - [<view type>: <view name>] - <app>".
    const title = `${this.displayName()}${this.dirty ? ' •' : ''} — Open Architect`;
    if (document.title !== title) {
      document.title = title;
      this.views?.refresh();
    }
    const v = this.views?.active;
    const native = v ? windowTitle(this.displayName(), this.dirty, v.typeLabel, v.name, 'Open Architect') : title;
    if (native !== this.nativeTitle) {
      this.nativeTitle = native;
      void this.files.desktop?.setTitle(native);
    }
    // The desktop close question names the plan and knows its Auto Save file.
    const st = { name: this.displayName(), dirty: this.dirty, key: this.autosave.key };
    const json = JSON.stringify(st);
    if (json !== this.docState) {
      this.docState = json;
      this.docs?.setDocState?.(st);
    }
  }

  /**
   * Before the plan is replaced (New, Open, a template, a dropped file):
   * Chief's "Do you want to save changes to <plan>?" with Save, Don't Save and
   * Cancel. Save runs File > Save (Save As for an untitled plan) first.
   */
  private async confirmDiscard(): Promise<boolean> {
    const r = await this.ui.dialog({
      title: 'Open Architect',
      body: `Do you want to save changes to ${this.displayName()}?\n\nYour changes will be lost if you don't save them.`,
      buttons: [
        { id: 'save', label: 'Save', primary: true },
        { id: 'discard', label: "Don't Save" },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    if (r === 'save') return this.savePlan(false);
    return r === 'discard';
  }

  async loadPlan(data: unknown, opts: LoadPlanOptions = {}): Promise<boolean> {
    if (this.store.previewing) this.editor.cancelPending();
    if (opts.confirm !== false) {
      const approved = await this.saves.approveReplacement(() => this.confirmDiscard());
      if (approved === null || !this.saves.canReplace(approved)) return false;
    }
    if (this.store.previewing || this.store.inTransaction) return false;
    this.store.load(data);
    this.filePath = opts.path ?? null;
    this.fileName = opts.name ?? null;
    // The previous document's changes were saved or discarded: its Auto Save goes.
    this.saves.reset(opts.unsaved || this.store.loadedVersion < 2);
    this.autosave.newDocument();
    this.afterLoad();
    return true;
  }

  async newPlan(data: unknown = emptyPlan()): Promise<void> {
    await this.loadPlan(data);
  }

  /** Ask before reading, especially when re-opening the same file. A slow read
   * must never replace edits or another document opened while it was pending. */
  private async openFile(read: () => Promise<OpenedPlan | null>): Promise<boolean> {
    if (this.store.previewing) this.editor.cancelPending();
    const approved = await this.saves.approveReplacement(() => this.confirmDiscard());
    if (approved === null) return false;
    try {
      const file = await read();
      if (!file) return false;
      if (!this.saves.canReplace(approved)) {
        this.ui.toast('Open cancelled because the current plan changed. Try opening the file again.');
        return false;
      }
      if (file.data) {
        const name = file.name ?? file.path?.split(/[\\/]/).pop() ?? 'Chief Plan.plan';
        return await importChiefPlanBytes(this, file.data, name, false);
      }
      if (file.text === undefined) return false;
      const ok = await this.loadPlan(JSON.parse(file.text), { path: file.path, name: file.name, confirm: false });
      if (ok && file.path) this.prefs.addRecent(file.path);
      return ok;
    } catch (err) {
      await this.ui.dialog({ title: "Couldn't open that file", body: err instanceof Error ? err.message : String(err) });
      return false;
    }
  }

  private async readBrowserFile(file: File): Promise<OpenedPlan> {
    return /\.plan$/i.test(file.name)
      ? { path: null, name: file.name, data: await file.arrayBuffer() }
      : { path: null, name: file.name, text: await file.text() };
  }

  async openPlan(): Promise<void> {
    await this.openFile(async () => {
      if (this.files.desktop) return this.files.desktop.openPlan();
      const picked = await pickFile(OPEN_FILTERS);
      return picked ? this.readBrowserFile(picked) : null;
    });
  }

  /** File > Open Recent Documents, a plan from the command line or a second launch (desktop): open a plan by path. */
  openPlanPath(path: string): Promise<boolean> {
    return this.openFile(async () => {
      if (!this.docs?.openPlanPath) return null;
      const file = await this.docs.openPlanPath(path);
      if (!file) {
        this.ui.toast(`Couldn't open ${path}`, 'error');
        this.prefs.set('recentFiles', this.prefs.get('recentFiles').filter((p) => p !== path));
      }
      return file;
    });
  }

  /** A .house or Chief Architect .plan file dropped on the window. */
  openDropped(file: File): Promise<boolean> {
    return this.openFile(async () => {
      if (/\.house$/i.test(file.name) && this.docs?.openDroppedPlan) {
        const opened = await this.docs.openDroppedPlan(file);
        if (opened) return opened;
      }
      return this.readBrowserFile(file);
    });
  }

  /** File > Save / Save As. True only if the active document is now safe to close. */
  async savePlan(saveAs: boolean): Promise<boolean> {
    if (this.store.previewing) this.editor.cancelPending();
    if (this.store.previewing || this.store.inTransaction) {
      this.ui.toast('Finish or cancel the current edit before saving.');
      return false;
    }
    const desktop = this.docs;
    const key = this.autosave.key;
    try {
      return await this.saves.save(
        (text) => {
          const name = `${this.displayName() === 'Untitled' ? 'My House' : this.displayName()}.house`;
          if (!desktop) return this.files.save(name, text, PLAN_FILTERS);
          return desktop.savePlan(text, this.filePath ?? name, saveAs || !this.filePath, archiveMode(this), archiveMax(this));
        },
        (saved) => {
          if (desktop) {
            this.filePath = saved;
            this.fileName = null;
            this.prefs.addRecent(saved);
          } else this.fileName = saved;
          this.updateTitle();
          const cleanup = this.autosave.saved();
          if (this.dirty) this.ui.toast('Saved the earlier changes. Newer edits still need saving.');
          else this.ui.toast('Plan saved', 'success');
          void this.archiveWarning();
          return cleanup;
        },
      );
    } catch (err) {
      console.warn('Save failed', err);
      if (key !== this.autosave.key) return false;
      await this.ui.dialog({
        title: "Couldn't save the plan",
        body: `${this.displayName()} was not saved: ${err instanceof Error ? err.message.replace(/^Error invoking remote method '[^']+': (Error: )?/, '') : String(err)}\n\nThe file on disk was left as it was. Try Save As to save it somewhere else.`,
      });
      return false;
    }
  }

  /** Auto Archive Warning: too many archive files for this plan [M p.75]. */
  private async archiveWarning(): Promise<void> {
    const desk = this.docs;
    if (!desk?.archives || !this.filePath || this.prefs.get('autoArchiveWarning') === false || archiveMode(this) === 'off') return;
    const max = archiveMax(this);
    const path = this.filePath;
    const n = await desk.archives.count(path).catch(() => 0);
    if (n <= max || this.filePath !== path) return;
    const r = await this.ui.dialog({
      title: 'Archived Files',
      body: `${this.displayName()} has ${n} dated backups, above the limit of ${max}.\n\nOpen its Archive folder to review them?`,
      buttons: [
        { id: 'yes', label: 'Yes', primary: true },
        { id: 'no', label: 'No' },
      ],
    });
    if (r === 'yes') void desk.archives.open(path);
  }

  /** File > Manage Auto Archives: the plan's Archive folder (desktop) or the browser's Auto Save files. */
  async manageArchives(): Promise<void> {
    const desk = this.docs;
    if (desk?.archives) {
      const r = await desk.archives.open(this.filePath);
      if (r?.error) this.ui.toast(`Couldn't open the Archive folder: ${r.error}`, 'error');
      return;
    }
    await openRecoveryDialog(this.autosave, await this.autosave.recoverable(), { startup: false, open: (e) => this.recover(e) });
  }

  /** Open an Auto Save file: the plan comes back with unsaved changes (Save writes it to its file). */
  async recover(entry: AutosaveEntry): Promise<boolean> {
    const text = await this.autosave.backend.read(entry.key);
    if (!text) {
      this.ui.toast('That Auto Save file could not be read.', 'error');
      return false;
    }
    let ok = false;
    try {
      ok = await this.loadPlan(JSON.parse(text), { unsaved: true, path: entry.path, name: entry.path ? null : entry.name === 'Untitled' ? null : `${entry.name}.house` });
    } catch (err) {
      await this.ui.dialog({ title: "Couldn't recover that plan", body: err instanceof Error ? err.message : String(err) });
      return false;
    }
    if (!ok) return false;
    this.autosave.adopt(entry);
    this.updateTitle();
    return true;
  }

  private firstFloorId(): string {
    const d = this.store.data;
    return (d.levels.find((l) => l.kind === 'floor') ?? d.levels[0]).id;
  }

  afterLoad(): void {
    // A plan converted from an older format is not the file on disk any more: offer to save it.
    if (this.store.loadedVersion < 2) {
      this.ui.toast('Converted from an older file format. Save to keep it in the current format.');
    }
    this.editor.setSelection(null);
    this.setLevel(this.firstFloorId());
    this.editor.fitToPlan();
    this.view3d.frameHouse();
    this.updateTitle();
  }

  /** Before the features start: an empty plan, replaced by the start-up document once the UI is built. */
  loadInitial(): void {
    this.store.load(emptyPlan());
    this._levelId = this.firstFloorId();
    this.saves.reset();
  }

  /**
   * Start-up (Preferences > General > Startup [M p.132]): a plan named on
   * the command line, else a new plan from the default template (or the
   * last plan, when that is the preference); then any Auto Save files a
   * crash or a closed tab left behind are offered for recovery.
   */
  async startup(): Promise<void> {
    const desk = this.docs;
    const pending = (await desk?.pendingPlans?.().catch(() => [] as string[])) ?? [];
    let opened = false;
    // An imported drawing is open even though it has no .house destination.
    if (pending.length) opened = await this.openPlanPath(pending[pending.length - 1]);
    if (!opened && this.prefs.get('startup') === 'last' && desk?.openPlanPath) {
      const last = this.prefs.get('recentFiles')[0];
      if (last) opened = await this.openPlanPath(last);
    }
    if (!opened) {
      // File > New Plan: the default template (the templates feature), else an empty plan.
      if (commands.get('file.new')) await this.runCommand('file.new');
      else await this.loadPlan(emptyPlan(), { confirm: false });
    }
    // Like Chief, only work cut off by an improper shutdown is offered; files of a
    // normal close stay in File > Manage Auto Archives.
    const left = (await this.autosave.recoverable()).filter((e) => !e.closed);
    if (left.length) await openRecoveryDialog(this.autosave, left, { startup: true, open: (e) => this.recover(e) });
  }
}

// ---------------------------------------------------------------- start

const app = new AppImpl();
setApp(app);
app.editor = new PlanEditor($<HTMLCanvasElement>('#plan-canvas'), app, $('#length-entry'));
app.view3d = new View3D($('#view-host'), app);
// View tabs: before the features start, so a new plan's reset runs first.
app.views = new ViewManager(app);
app.editor.onStatus = (hint, coords) => app.ui.setStatus(hint, coords);
// A failing feature migration/normalizer is skipped (logged); tell the user once.
setHookErrorReporter((kind) => app.ui.toast(`A feature's plan ${kind} failed and was skipped — see the console.`, 'error'));

registerCoreCommands({
  newPlan: () => app.newPlan(),
  openPlan: () => app.openPlan(),
  savePlan: async (saveAs) => {
    await app.savePlan(saveAs);
  },
  loadSample: () => app.newPlan(samplePlan()),
});

registerCommand({
  id: 'file.autoArchives',
  label: 'Manage Auto Archives…',
  menu: 'File',
  order: 45,
  description: "Open the current plan's Archive folder (archive copies made on every save, and Auto Save files).",
  run: () => app.manageArchives(),
});

// Feature setup (registrations already ran when ./features was imported).
for (const f of features.all()) {
  try {
    f.init?.(app);
  } catch (err) {
    console.error(`Feature "${f.id}" failed to start`, err);
    app.ui.toast(`Feature "${f.id}" failed to start — see the console.`, 'error');
  }
}

app.loadInitial();

// Walk-through wiring: the plan becomes a mini-map that follows the walker.
// While the walk-through tab shows the plan as a mini-map, the plan is
// centred on the walker at a fixed scale (and follows when the marker nears
// an edge); the user's own plan viewport comes back when the mini-map goes.
let minimapSaved: { zoom: number; origin: { x: number; y: number } } | null = null;
const minimapShowing = (): boolean => !!document.querySelector('.vt-tile.vt-minimap');
const restorePlanViewport = (): void => {
  if (!minimapSaved || minimapShowing()) return;
  app.editor.zoom = minimapSaved.zoom;
  app.editor.origin = minimapSaved.origin;
  minimapSaved = null;
  app.editor.requestDraw();
};
const planCanvas = $<HTMLCanvasElement>('#plan-canvas');
app.view3d.onWalkerMove = (p, heading, levelId) => {
  app.editor.cameraMarker = p ? { p, heading } : null;
  if (levelId && levelId !== app.levelId) app.setLevel(levelId);
  const ed = app.editor;
  if (p && minimapShowing() && planCanvas.clientWidth > 0) {
    const w = planCanvas.clientWidth;
    const h = planCanvas.clientHeight;
    let recentre = false;
    if (!minimapSaved) {
      minimapSaved = { zoom: ed.zoom, origin: { ...ed.origin } };
      ed.zoom = 0.5; // about 37' across the 220 px mini-map
      recentre = true;
    }
    const sp = ed.planToScreen(p);
    if (recentre || sp.x < w * 0.2 || sp.x > w * 0.8 || sp.y < h * 0.2 || sp.y > h * 0.8) ed.origin = { x: p.x - w / 2 / ed.zoom, y: p.y - h / 2 / ed.zoom };
  } else restorePlanViewport();
  ed.requestDraw();
};
/** The walk-through tab is the active view and the 3D view is walking (not a camera view opened from it). */
const walkTabActive = (): boolean => app.views.active.kind === 'walk' && app.view3d.mode === 'walk';
app.view3d.onLockChange = (locked) => {
  $('#walk-hint').hidden = locked || !walkTabActive() || app.view3d.lockUnavailable;
};
app.views.onChange(() => {
  restorePlanViewport();
  $('#walk-hint').hidden = !walkTabActive() || app.view3d.look.isLocked || app.view3d.lockUnavailable;
  app.updateTitle();
});
app.view3d.onLockError = () => {
  $('#walk-hint').hidden = true;
  app.ui.toast('Mouse capture is not available here: drag to look around, W A S D or the arrow keys to move, Esc to stop.');
};
$('#walk-hint').addEventListener('click', () => app.view3d.lockPointer());

app.store.onChange(() => {
  if (!app.store.level(app.levelId)) app.setLevel(app.store.data.levels.find((l) => l.kind === 'floor')?.id ?? app.store.data.levels[0].id);
  app.updateTitle();
});
let autosaveWasOn = !!app.prefs.get('autosave');
app.prefs.onChange(() => {
  // Turning Auto Save off forgets this plan's Auto Save file, so a later start doesn't bring back stale work.
  const on = !!app.prefs.get('autosave');
  if (autosaveWasOn && !on) void app.autosave.clear();
  autosaveWasOn = on;
});
app.autosave.start();

// Closing with unsaved changes asks first: the browser shows its own "Leave site?"
// question; the desktop app asks Save / Don't Save / Cancel (electron/main.cjs).
window.addEventListener('beforeunload', (e) => {
  if (app.store.previewing) app.editor.cancelPending();
  if (!app.dirty && !app.saves.busy) {
    // Nothing unsaved (e.g. every change undone): no Auto Save file to keep.
    void app.autosave.backend.remove(app.autosave.key).catch(() => undefined);
    return;
  }
  // Browser: keep the work recoverable whatever is answered (the desktop question removes it on Don't Save).
  if (!app.docs) void app.autosave.writeNow();
  e.preventDefault();
  e.returnValue = '';
});
window.addEventListener('pagehide', () => {
  // The tab is going away: its Auto Save files are no longer "in use" (the next start may recover them).
  const backend = app.autosave.backend as AutosaveBackend & { release?(session: string): void };
  backend.release?.(app.autosave.session);
});

// Desktop: "Save" in the close question, files from the system.
app.docs?.onSaveAndClose?.(() => {
  const key = app.autosave.key;
  void app.savePlan(false).then((ok) => {
    if (ok && key === app.autosave.key && !app.dirty && !app.saves.busy) app.docs?.finishClose?.();
  });
});
app.docs?.onOpenRequest?.((p) => void app.openPlanPath(p));

// A .house file dropped anywhere on the window opens it (other files are ignored, never navigated to).
const hasFiles = (e: DragEvent): boolean => !!e.dataTransfer && [...e.dataTransfer.types].includes('Files');
window.addEventListener('dragover', (e) => {
  if (!hasFiles(e) || e.defaultPrevented) return;
  e.preventDefault();
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
});
window.addEventListener('drop', (e) => {
  if (!hasFiles(e) || e.defaultPrevented) return;
  e.preventDefault();
  const file = [...(e.dataTransfer?.files ?? [])].find((f) => /\.(house|plan|json)$/i.test(f.name));
  if (file) void app.openDropped(file);
  else app.ui.toast('Drop an Open Architect (.house) or Chief Architect (.plan) file to open it.');
});

app.views.install();
app.ui.build();
app.editor.setTool('select');
app.updateTitle();
// Once the layout has settled, open the start-up document (it fits the plan and
// frames it in 3D). A hidden window or background tab gets no animation frames,
// so a timer stands in for them.
let started = false;
const startDocument = (): void => {
  if (started) return;
  started = true;
  app.editor.fitToPlan();
  void app.startup().catch((err) => console.error('Start-up failed', err));
};
requestAnimationFrame(() => requestAnimationFrame(startDocument));
window.setTimeout(startDocument, 250);

// Debug handle for inspecting the app from the dev tools.
if (import.meta.env.DEV) Object.assign(window, { __app: app });
