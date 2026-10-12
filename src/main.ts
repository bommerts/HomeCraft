// Bootstraps the app: creates the store, preferences, files, 2D editor, 3D
// view and UI shell; imports every feature (src/features/*/index.ts) and
// calls each feature's init(app); then builds menus, toolbar and panels.
// Also owns file handling (new/open/save, autosave, window title) and hands
// the layout to the view tabs (core/ui/views.ts: Floor Plan, 3D views,
// Layout and Materials List tabs, Window menu tiling).

import './style.css';
import { setApp, type App, type LoadPlanOptions } from './core/app';
// Core commands register at module load, before any feature (so features can override them).
import { registerCoreCommands } from './core/commands';
import { PlanEditor } from './core/editor2d';
import { AppFiles } from './core/files';
import { emptyPlan, PlanStore, samplePlan, setHookErrorReporter, type Level } from './core/model';
import { LocalPrefs } from './core/prefs';
import { commands, entityTypes, features, layers, tools, type EntityRef } from './core/registry';
import { Shell } from './core/ui/shell';
import { is3dKind, windowTitle } from './core/ui/views-model';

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

const AUTOSAVE_KEY = 'house-designer:autosave';
/** { path, name, clean } of the autosaved plan: its file, and whether it matched that file when saved. */
const AUTOSAVE_META_KEY = 'house-designer:autosave-meta';

interface AutosaveMeta {
  path: string | null;
  name: string | null;
  clean: boolean;
}
const PLAN_FILTERS = [{ name: 'Open 3D House Designer plan', extensions: ['house'] }];

const $ = <T extends HTMLElement>(sel: string): T => document.querySelector<T>(sel)!;

class AppImpl implements App {
  readonly store = new PlanStore();
  readonly prefs = new LocalPrefs();
  readonly files = new AppFiles();
  readonly ui: Shell;
  editor!: PlanEditor;
  view3d!: View3D;
  views!: ViewManager;
  filePath: string | null = null;
  /** Display name of the plan's file (browser files have a name but no path). */
  fileName: string | null = null;
  /** store.revision when the plan last matched its file; -1 = never (e.g. recovered from autosave). */
  savedRevision = 0;
  private _levelId = 'L1';

  constructor() {
    this.ui = new Shell(this);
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
    if (id !== this._levelId) {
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

  runCommand(id: string): void {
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
        (r as Promise<void>).catch((err) => {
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
    return this.store.revision !== this.savedRevision;
  }

  /** The plan's display name without the .house extension. */
  private displayName(): string {
    const n = this.fileName ?? (this.filePath ? this.filePath.split(/[\\/]/).pop()! : null);
    return n ? n.replace(/\.(house|json)$/i, '') : 'Untitled';
  }

  private nativeTitle = '';

  updateTitle(): void {
    // The page title keeps "<plan> • — <app>" (features read the plan name from it);
    // the desktop window shows Chief's "<plan> - [<view type>: <view name>] - <app>".
    const title = `${this.displayName()}${this.dirty ? ' •' : ''} — Open 3D House Designer`;
    if (document.title !== title) {
      document.title = title;
      this.views?.refresh();
    }
    const v = this.views?.active;
    const native = v ? windowTitle(this.displayName(), this.dirty, v.typeLabel, v.name, 'Open 3D House Designer') : title;
    if (native !== this.nativeTitle) {
      this.nativeTitle = native;
      void this.files.desktop?.setTitle(native);
    }
  }

  async confirmDiscard(): Promise<boolean> {
    return !this.dirty || this.ui.confirm('Discard unsaved changes to this plan?', 'Discard changes');
  }

  async loadPlan(data: unknown, opts: LoadPlanOptions = {}): Promise<boolean> {
    if (opts.confirm !== false && !(await this.confirmDiscard())) return false;
    if (this.store.previewing) this.editor.cancelPending();
    this.store.load(data);
    this.filePath = opts.path ?? null;
    this.fileName = opts.name ?? null;
    this.afterLoad();
    return true;
  }

  async newPlan(data: unknown = emptyPlan()): Promise<void> {
    await this.loadPlan(data);
  }

  async openPlan(): Promise<void> {
    if (!(await this.confirmDiscard())) return;
    let result: { path: string | null; name: string | null; text: string } | null = null;
    const desktop = this.files.desktop;
    if (desktop) {
      const r = await desktop.openPlan();
      result = r ? { path: r.path, name: null, text: r.text } : null;
    } else {
      const f = await this.files.open([...PLAN_FILTERS, { name: 'JSON', extensions: ['json'] }]);
      result = f?.text !== undefined ? { path: f.path, name: f.name, text: f.text } : null;
    }
    if (!result) return;
    try {
      await this.loadPlan(JSON.parse(result.text), { path: result.path, name: result.name, confirm: false });
    } catch (err) {
      await this.ui.dialog({ title: "Couldn't open that file", body: err instanceof Error ? err.message : String(err) });
      return;
    }
    if (result.path) this.prefs.addRecent(result.path);
  }

  /** File > Open Recent Documents (desktop): reopen a plan by path. */
  async openPlanPath(path: string): Promise<void> {
    const desktop = this.files.desktop;
    if (!desktop?.openPlanPath || !(await this.confirmDiscard())) return;
    const r = await desktop.openPlanPath(path);
    if (!r) {
      this.ui.toast(`Couldn't open ${path}`, 'error');
      this.prefs.set('recentFiles', this.prefs.get('recentFiles').filter((p) => p !== path));
      return;
    }
    try {
      await this.loadPlan(JSON.parse(r.text), { path: r.path, confirm: false });
    } catch (err) {
      await this.ui.dialog({ title: "Couldn't open that file", body: err instanceof Error ? err.message : String(err) });
      return;
    }
    this.prefs.addRecent(r.path);
  }

  async savePlan(saveAs: boolean): Promise<void> {
    // Compact JSON: indentation made files several times larger for nothing.
    const text = JSON.stringify(this.store.data);
    const revision = this.store.revision;
    const desktop = this.files.desktop;
    if (desktop) {
      const saved = await desktop.savePlan(text, this.filePath, saveAs);
      if (!saved) return;
      this.filePath = saved;
      this.fileName = null;
      this.prefs.addRecent(saved);
    } else {
      // Browser: a download named after the opened file.
      const name = `${this.displayName() === 'Untitled' ? 'My House' : this.displayName()}.house`;
      const saved = await this.files.save(name, text, PLAN_FILTERS);
      if (!saved) return;
      this.fileName = name;
    }
    this.savedRevision = revision;
    this.updateTitle();
    this.flushAutosave();
    this.ui.toast('Plan saved', 'success');
  }

  private firstFloorId(): string {
    const d = this.store.data;
    return (d.levels.find((l) => l.kind === 'floor') ?? d.levels[0]).id;
  }

  afterLoad(): void {
    this.savedRevision = this.store.revision;
    // A plan converted from an older format is not the file on disk any more: offer to save it.
    if (this.store.loadedVersion < 2) {
      this.savedRevision = -1;
      this.ui.toast('Converted from an older file format. Save to keep it in the current format.');
    }
    this.editor.setSelection(null);
    this.setLevel(this.firstFloorId());
    this.editor.fitToPlan();
    this.view3d.frameHouse();
    this.updateTitle();
  }

  /**
   * Start-up: recover the autosaved plan (only while autosave is on), else
   * the sample. Recovered work that was never saved to a file counts as
   * unsaved, so New/Open/closing still ask before discarding it.
   */
  loadInitial(): void {
    let data: unknown = null;
    let meta: AutosaveMeta | null = null;
    if (this.prefs.get('autosave')) {
      try {
        const raw = localStorage.getItem(AUTOSAVE_KEY);
        if (raw) data = JSON.parse(raw);
        const m = localStorage.getItem(AUTOSAVE_META_KEY);
        if (m) meta = JSON.parse(m) as AutosaveMeta;
      } catch {
        data = null;
      }
    }
    let recovered = false;
    try {
      if (data) {
        this.store.load(data);
        recovered = true;
      }
    } catch (err) {
      console.warn('Autosave could not be loaded; starting from the sample.', err);
    }
    if (!recovered) {
      try {
        this.store.load(samplePlan());
      } catch (err) {
        console.error('The sample plan could not be loaded', err);
        this.store.load(emptyPlan());
      }
    }
    this._levelId = this.firstFloorId();
    this.filePath = recovered ? meta?.path ?? null : null;
    this.fileName = recovered ? meta?.name ?? null : null;
    this.savedRevision = recovered && !meta?.clean ? -1 : this.store.revision;
  }

  flushAutosave(): void {
    if (!this.prefs.get('autosave')) return;
    try {
      localStorage.setItem(AUTOSAVE_KEY, JSON.stringify(this.store.data));
      const meta: AutosaveMeta = { path: this.filePath, name: this.fileName, clean: !this.dirty };
      localStorage.setItem(AUTOSAVE_META_KEY, JSON.stringify(meta));
    } catch {
      // Storage full or unavailable; the explicit Save still works.
    }
  }

  /** Forget the autosave (when the user turns autosave off). */
  clearAutosave(): void {
    try {
      localStorage.removeItem(AUTOSAVE_KEY);
      localStorage.removeItem(AUTOSAVE_META_KEY);
    } catch {
      // ignore
    }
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
  savePlan: (saveAs) => app.savePlan(saveAs),
  loadSample: () => app.newPlan(samplePlan()),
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
app.view3d.onWalkerMove = (p, heading, levelId) => {
  app.editor.cameraMarker = p ? { p, heading } : null;
  if (levelId && levelId !== app.levelId) app.setLevel(levelId);
  const ed = app.editor;
  const canvas = $<HTMLCanvasElement>('#plan-canvas');
  if (p && minimapShowing() && canvas.clientWidth > 0) {
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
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

let autosaveTimer = 0;
app.store.onChange(() => {
  if (!app.store.level(app.levelId)) app.setLevel(app.store.data.levels.find((l) => l.kind === 'floor')?.id ?? app.store.data.levels[0].id);
  window.clearTimeout(autosaveTimer);
  autosaveTimer = window.setTimeout(() => app.flushAutosave(), 400);
  app.updateTitle();
});
app.prefs.onChange(() => {
  // Turning autosave off forgets the autosave, so a later start doesn't bring back stale work.
  if (!app.prefs.get('autosave')) app.clearAutosave();
});
window.addEventListener('beforeunload', (e) => {
  app.flushAutosave();
  // Without autosave, unsaved work would be lost: ask first (Electron shows its own prompt, see main.cjs).
  if (app.dirty && !app.prefs.get('autosave')) {
    e.preventDefault();
    e.returnValue = '';
  }
});

app.views.install();
app.ui.build();
app.editor.setTool('select');
app.updateTitle();
// Once the layout has settled, fit the loaded plan and frame it in 3D.
requestAnimationFrame(() =>
  requestAnimationFrame(() => {
    app.editor.fitToPlan();
    // Not once a 3D view is open (re-framing would leave its camera view).
    if (app.views.list().every((v) => v.kind === 'plan')) app.view3d.frameHouse();
  }),
);

// Debug handle for inspecting the app from the dev tools.
if (import.meta.env.DEV) Object.assign(window, { __app: app });
