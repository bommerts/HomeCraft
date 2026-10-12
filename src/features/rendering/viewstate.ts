// Per-view rendering settings. Chief Architect gives every camera, overview,
// cross section/elevation and walk-through its own Rendering Technique, its
// own Rendering Technique Options, Camera View Options and sunlight: changing
// them affects only the active view, and a saved camera keeps them.
//
// There is one 3D renderer; the view tabs (core/ui/views.ts) re-target it to
// whichever 3D tab is live. This module follows the live tab and answers
// "which settings apply now":
//   - a saved camera view (tab with a camId): plan.renderViews[camId]
//   - an unsaved view (overview, unsaved section, walk-through): kept in
//     memory with its tab (like the tab itself, it is not saved)
// Each view stores only the values set in it; the rest come from the plan's
// Rendering Technique Defaults (plan.rendering) and the default technique of
// its kind of view (camera / overview / elevation).

import type { App } from '../../core/app';
import type { ViewKind } from '../../core/registry';
import {
  PLAN_WIDE,
  renderOf,
  sanitizePartial,
  sanitizeRender,
  setRenderDefaults,
  techniqueDefaultsOf,
  type RenderSettings,
  type ViewClass,
} from './settings';

const THREE_D: readonly ViewKind[] = ['camera', 'overview', 'elevation', 'walk', 'raytrace'];

export interface LiveView {
  /** View tab id (null before any 3D tab exists). */
  tabId: string | null;
  /** Saved camera the view looks through. */
  camId: string | null;
  cls: ViewClass;
}

export function viewClassOf(kind: ViewKind | string): ViewClass {
  if (kind === 'camera' || kind === 'walk') return 'camera';
  if (kind === 'elevation') return 'elevation';
  return 'overview';
}

const DEFAULT_TAB = '__default';

export class ViewStates {
  live: LiveView = { tabId: null, camId: null, cls: 'overview' };
  /** Settings of unsaved views, by tab id. */
  private mem = new Map<string, Partial<RenderSettings>>();
  private listeners: (() => void)[] = [];
  /** Bumped whenever unsaved views' settings change (with store.revision it keys the cache). */
  private version = 0;
  private cacheKey = '';
  private cached: RenderSettings | null = null;

  constructor(private app: App) {
    // app.views is created by the shell; it may be missing in tests.
    app.views?.onChange(() => this.refresh());
    app.store.onLoad(() => {
      this.mem.clear();
      this.refresh(true);
    });
    this.refresh(true);
  }

  onChange(fn: () => void): void {
    this.listeners.push(fn);
  }

  private emit(): void {
    this.version += 1;
    for (const fn of this.listeners) {
      try {
        fn();
      } catch (err) {
        console.error(err);
      }
    }
  }

  /** Follow the live 3D tab (the active one, else the one the renderer still shows while the plan is active). */
  refresh(force = false): void {
    const views = this.app.views;
    let next: LiveView = this.live;
    if (views) {
      let list: { id: string; kind: ViewKind; camId?: string | null; active: boolean }[] = [];
      try {
        list = views.list();
      } catch {
        list = [];
      }
      const a = list.find((t) => t.active);
      const ids = new Set(list.map((t) => t.id));
      if (a && THREE_D.includes(a.kind)) next = { tabId: a.id, camId: a.camId ?? null, cls: viewClassOf(a.kind) };
      else if (this.live.tabId && !ids.has(this.live.tabId)) {
        const any = list.find((t) => THREE_D.includes(t.kind));
        next = any ? { tabId: any.id, camId: any.camId ?? null, cls: viewClassOf(any.kind) } : { tabId: null, camId: null, cls: 'overview' };
      } else if (this.live.tabId) {
        const t = list.find((x) => x.id === this.live.tabId);
        if (t) next = { tabId: t.id, camId: t.camId ?? null, cls: viewClassOf(t.kind) };
      }
      // Forget the settings of closed views.
      for (const id of [...this.mem.keys()]) if (id !== DEFAULT_TAB && !ids.has(id)) this.mem.delete(id);
    }
    const changed = force || next.tabId !== this.live.tabId || next.camId !== this.live.camId || next.cls !== this.live.cls;
    // An unsaved view that was just saved as a camera keeps its settings.
    if (next.camId && next.tabId && this.mem.has(next.tabId) && !this.app.store.data.renderViews?.[next.camId]) {
      const keep = this.mem.get(next.tabId)!;
      this.mem.delete(next.tabId);
      this.writeCamera(next.camId, keep, false);
    }
    this.live = next;
    if (changed) this.emit();
  }

  /** What a view stores (only the values set in it). */
  stored(v: LiveView = this.live): Partial<RenderSettings> {
    if (v.camId) return this.app.store.data.renderViews?.[v.camId] ?? {};
    return this.mem.get(v.tabId ?? DEFAULT_TAB) ?? {};
  }

  /** The defaults a new view of a class starts from. */
  defaultsFor(cls: ViewClass): RenderSettings {
    const plan = this.app.store.data;
    return { ...renderOf(plan), technique: techniqueDefaultsOf(plan)[cls] };
  }

  /** Effective settings of a view (the live one by default). */
  settingsFor(v: LiveView = this.live): RenderSettings {
    const d = this.defaultsFor(v.cls);
    const s = sanitizeRender({ ...d, ...this.stored(v) });
    // Plan-wide values always come from the plan.
    for (const k of PLAN_WIDE) (s as unknown as Record<string, unknown>)[k] = d[k];
    return s;
  }

  /** Settings of a saved camera (for its plan symbol, layouts...). */
  cameraSettings(camId: string, cls: ViewClass = 'camera'): RenderSettings {
    return this.settingsFor({ tabId: null, camId, cls });
  }

  current(): RenderSettings {
    const v = this.live;
    const key = `${this.app.store.revision}|${this.version}|${v.tabId}|${v.camId}|${v.cls}`;
    if (key !== this.cacheKey || !this.cached) {
      this.cached = this.settingsFor(v);
      this.cacheKey = key;
    }
    return this.cached;
  }

  /** Change settings of the live view (plan-wide values go to the plan defaults). */
  patch(p: Partial<RenderSettings>): void {
    const planWide: Partial<RenderSettings> = {};
    const own: Partial<RenderSettings> = {};
    for (const [k, v] of Object.entries(p)) {
      if (v === undefined) continue;
      ((PLAN_WIDE.includes(k as keyof RenderSettings) ? planWide : own) as Record<string, unknown>)[k] = v;
    }
    if (Object.keys(planWide).length) setRenderDefaults(this.app, planWide);
    if (!Object.keys(own).length) return;
    const v = this.live;
    if (v.camId) {
      this.writeCamera(v.camId, { ...this.stored(v), ...own }, true);
      return;
    }
    const key = v.tabId ?? DEFAULT_TAB;
    const next = sanitizePartial({ ...(this.mem.get(key) ?? {}), ...own });
    if (JSON.stringify(next) === JSON.stringify(this.mem.get(key) ?? {})) return;
    this.mem.set(key, next);
    this.emit();
  }

  /** The id of the view the settings belong to (for per-view caches). */
  get key(): string {
    return this.live.camId ? `cam:${this.live.camId}` : `tab:${this.live.tabId ?? DEFAULT_TAB}`;
  }

  /** A copy of what the live view stores (to undo a dialog's live changes on Cancel). */
  snapshot(): Partial<RenderSettings> {
    return { ...this.stored() };
  }

  /** Put back what snapshot() returned. */
  restore(values: Partial<RenderSettings>): void {
    const v = this.live;
    if (v.camId) this.writeCamera(v.camId, values, true, true);
    else {
      this.mem.set(v.tabId ?? DEFAULT_TAB, sanitizePartial(values));
      this.emit();
    }
  }

  /** Put the live view back to the defaults (all, or only some keys). */
  reset(keys?: (keyof RenderSettings)[]): void {
    const v = this.live;
    const cur = { ...this.stored(v) } as Record<string, unknown>;
    if (keys) for (const k of keys) delete cur[k];
    const next = keys ? (cur as Partial<RenderSettings>) : {};
    if (v.camId) this.writeCamera(v.camId, next, true, true);
    else {
      this.mem.set(v.tabId ?? DEFAULT_TAB, next);
      this.emit();
    }
  }

  /** Change what a saved camera stores, live or not (e.g. a new camera made with the Alternate technique). */
  patchCamera(camId: string, patch: Partial<RenderSettings>): void {
    this.writeCamera(camId, { ...(this.app.store.data.renderViews?.[camId] ?? {}), ...patch }, true);
  }

  private writeCamera(camId: string, values: Partial<RenderSettings>, emit: boolean, replace = false): void {
    const app = this.app;
    const next = sanitizePartial(values);
    const prev = app.store.data.renderViews?.[camId];
    if (!replace && prev && JSON.stringify(prev) === JSON.stringify(next)) return;
    const before = app.store.revision;
    app.store.mutateWithoutHistory((d) => {
      d.renderViews = { ...(d.renderViews ?? {}), [camId]: next };
    });
    app.view3d.acceptRevision(before);
    if (emit) this.emit();
  }
}
