// Chief Architect's tabbed view windows [M p.181–187]: the Floor Plan is a
// tab; 3D views (overviews, cameras, elevations and sections, the
// walk-through, ray traces) open as more tabs, and so do the Layout and the
// Materials List (registered workspace views). Tabs close (not the Floor
// Plan), reorder by dragging, close with a middle click, and scroll when they
// overflow; a drop-down lists every open view (X18's Select Current Tab).
//
// Window menu: Tab Windows, Tile Horizontally, Tile Vertically (Shift+F6),
// Swap Views (F7), Select Next/Previous Tab (Ctrl+Tab, Ctrl+Shift+Tab), More
// Windows…; File: Close View (Ctrl+W, Ctrl+F4), Close All 3D Views, Close All
// Views. Tiling shows every open view, most recently active first.
//
// The legacy layouts map onto this (app.layout / app.setLayout): 'plan' is
// the Floor Plan tab, '3d' a 3D tab, 'split' the plan and 3D tiled
// vertically, 'walk' the walk-through tab, a workspace id its tab. See
// views-model.ts for the pure parts and views-3d.ts for the 3D re-targeting.
// views-3d.ts reads the cameras feature, so main.ts imports this module after ./features.

import './css/views.css';
import type { App, ViewOpenOptions, Views, ViewTabInfo } from '../app';
import { commands, registerCommand, workspaceViews, type Command, type ViewKind } from '../registry';
import { popMenu, type PopItem } from './popmenu';
import { VIEW_ICONS } from './view-icons';
import {
  afterClose,
  cycleTab,
  is3dKind,
  isWorkspaceKind,
  KIND_LABELS,
  layoutAction,
  legacyLayout,
  reorder,
  swapTarget,
  tabTitle,
  tileCells,
  tileGrid,
  touchMru,
  workspaceKind,
  type Tiling,
} from './views-model';
import {
  applyDesc,
  applyPose,
  cameraViewActive,
  capturePose,
  currentDesc,
  descKey,
  describe,
  hookCameras,
  isRayTracing,
  playbackActive,
  sameDesc,
  savedViewClosed,
  setRayTracing,
  type Pose,
  type ViewDesc,
} from './views-3d';

interface Tab {
  id: string;
  kind: ViewKind;
  /** Workspace view id (Layout, Materials List...). */
  ws?: string;
  /** 3D tabs: what the view shows, whether it is a ray trace, the camera pose. */
  desc?: ViewDesc;
  rt?: boolean;
  pose?: Pose;
  userMoved?: boolean;
  /** Just created by setLayout('3d'): the next camera view opened takes it over. */
  fresh?: boolean;
  tile: HTMLElement;
  head: HTMLElement;
  body: HTMLElement;
  snap?: HTMLCanvasElement;
  mounted?: boolean;
}

const PLAN = 'plan';
const MAX_MENU_VIEWS = 8;

/** Command ids this module registers (Window menu, File > Close…), for the menu tables. */
export const WINDOW_COMMAND_IDS = [
  'window.swap',
  'window.nextTab',
  'window.prevTab',
  'window.tabWindows',
  'window.tileH',
  'window.tileV',
  ...Array.from({ length: MAX_MENU_VIEWS }, (_, i) => `window.view${i + 1}`),
  'window.moreWindows',
  'window.closeView',
  'window.closeAll3d',
  'window.closeAll',
] as const;

/** Existing commands whose behaviour is re-pointed at the view tabs (ids and hotkeys unchanged). */
export const VIEW_OVERRIDES = ['view.plan', 'view.split', 'view.3d', 'view.walk', 'view.frame3d', 'cameras.exitView'] as const;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

export class ViewManager implements Views {
  private tabs = new Map<string, Tab>();
  private order: string[] = [PLAN];
  private mru: string[] = [PLAN];
  private activeId = PLAN;
  private current3d: string | null = null;
  private _tiling: Tiling = 'tabs';
  private restoring = 0;
  private lastTransient = false;
  private lastRt = false;
  private seq = 0;
  private listeners: (() => void)[] = [];
  private installed = false;
  private emitQueued = false;

  private strip: HTMLElement;
  private scroller: HTMLElement;
  private arrowL: HTMLButtonElement;
  private arrowR: HTMLButtonElement;
  private workspace: HTMLElement;
  private viewPane: HTMLElement;

  constructor(private app: App) {
    this.strip = document.getElementById('view-tabs')!;
    this.workspace = document.getElementById('workspace')!;
    this.viewPane = document.getElementById('view-pane')!;
    const planPane = document.getElementById('plan-pane')!;
    this.scroller = el('div', 'vt-scroll');
    this.scroller.setAttribute('role', 'tablist');
    this.arrowL = el('button', 'vt-arrow', '◂');
    this.arrowR = el('button', 'vt-arrow', '▸');
    const list = el('button', 'vt-list');
    list.type = this.arrowL.type = this.arrowR.type = 'button';
    list.title = 'Select Current Tab';
    list.innerHTML = '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>';
    this.arrowL.title = 'Scroll tabs left';
    this.arrowR.title = 'Scroll tabs right';
    this.arrowL.addEventListener('click', () => this.scroller.scrollBy({ left: -160, behavior: 'smooth' }));
    this.arrowR.addEventListener('click', () => this.scroller.scrollBy({ left: 160, behavior: 'smooth' }));
    list.addEventListener('click', () => {
      const r = list.getBoundingClientRect();
      popMenu(r.right - 240, r.bottom + 2, this.list().map((t) => ({ label: t.title, checked: t.active, run: () => this.activate(t.id) })));
    });
    this.scroller.addEventListener('scroll', () => this.updateArrows());
    new ResizeObserver(() => this.updateArrows()).observe(this.scroller);
    this.strip.replaceChildren(this.arrowL, this.scroller, this.arrowR, list);

    const plan = this.makeTab(PLAN, 'plan');
    plan.body.append(planPane);
    // The live 3D view waits, parked out of sight, until a 3D tab takes it.
    this.viewPane.classList.add('vt-parked');
    this.workspace.replaceChildren(plan.tile, this.viewPane);
    this.tabs.set(PLAN, plan);

    // A new document starts with just its Floor Plan (registered before any
    // feature, so the cameras feature's own exit on load finds no tabs).
    app.store.onLoad(() => this.resetForNewPlan());
  }

  // ---------------------------------------------------------------- setup

  /** Called once every feature has started: hook the 3D view and register the Window commands. */
  install(): void {
    if (this.installed) return;
    this.installed = true;
    const app = this.app;
    hookCameras(
      app,
      () => this.onCameraViewChange(),
      // Esc never closes a 3D view (Close View does). In the plan it only leaves the camera view
      // when the plan has nothing else to cancel; then there is nothing for it to do at all.
      () => {
        if (!cameraViewActive()) return false;
        if (is3dKind(this.tab(this.activeId).kind)) return true;
        if (this.activeId !== PLAN) return false;
        return app.tool === 'select' && !app.selection.length && !app.editor.dragging;
      },
    );
    app.view3d.frameHooks.push(() => this.onFrame());
    app.view3d.orbit.addEventListener('start', () => {
      const cur = this.current3d ? this.tabs.get(this.current3d) : undefined;
      if (cur && !this.restoring) cur.userMoved = true;
    });
    app.store.onChange(() => this.queueRender());
    this.registerCommands();
    this.render();
    window.setInterval(() => this.snapshotLive(), 1500);
  }

  // ---------------------------------------------------------------- Views API

  get tiling(): Tiling {
    return this._tiling;
  }

  get active(): ViewTabInfo {
    return this.info(this.tab(this.activeId));
  }

  list(): ViewTabInfo[] {
    return this.order.map((id) => this.info(this.tab(id)));
  }

  onChange(fn: () => void): void {
    this.listeners.push(fn);
  }

  open(kind: ViewKind, opts: ViewOpenOptions = {}): string {
    const activate = opts.activate !== false;
    if (kind === 'plan') {
      if (activate) this.activate(PLAN);
      return PLAN;
    }
    if (isWorkspaceKind(kind)) {
      const ws = opts.workspace ?? (kind === 'workspace' ? undefined : kind);
      if (!ws || !workspaceViews.get(ws)) throw new Error(`No workspace view "${ws ?? kind}"`);
      let t = this.order.map((id) => this.tab(id)).find((x) => x.ws === ws);
      if (!t) {
        t = this.makeTab(this.nextId(), workspaceKind(ws, workspaceViews.get(ws)?.kind));
        t.ws = ws;
        this.addTab(t);
      }
      if (activate) this.activate(t.id);
      else this.render();
      return t.id;
    }
    let desc: ViewDesc;
    if (opts.camId) desc = { type: 'saved', camId: opts.camId };
    else if (kind === 'walk') desc = { type: 'walk' };
    else desc = { type: 'overview' };
    const raytrace = kind === 'raytrace';
    const key = descKey(desc, raytrace);
    let t = this.order.map((id) => this.tab(id)).find((x) => x.desc && descKey(x.desc, x.rt) === key);
    if (!t) {
      t = this.make3dTab(desc, raytrace);
      this.addTab(t);
    }
    if (activate) this.activate(t.id);
    return t.id;
  }

  activate(id: string): void {
    const t = this.tabs.get(id);
    if (!t) return;
    this.activeId = id;
    this.mru = touchMru(this.mru, id);
    if (t.desc && this.current3d !== id) this.switch3d(t, true);
    this.render();
    this.emit();
  }

  close(id: string): void {
    const t = this.tabs.get(id);
    if (!t || id === PLAN) return;
    // A saved camera's view: the cameras feature offers to keep a moved camera's position (after the tab is gone).
    const savedView = t.desc?.type === 'saved' && !t.rt && t.pose ? { camId: t.desc.camId, pose: t.pose, moved: !!t.userMoved } : null;
    if (this.current3d === id) {
      this.restoring += 1;
      try {
        if (t.rt) setRayTracing(this.app, false);
        // Leave the camera view so nothing (clip planes, the plan's camera marker) lingers.
        applyDesc(this.app, { type: 'overview' });
      } catch (err) {
        console.error(err);
      } finally {
        this.restoring -= 1;
      }
      this.current3d = null;
      this.lastRt = isRayTracing(this.app);
      // Park the live 3D view where it cannot be seen until another 3D tab takes it.
      this.tab(PLAN).tile.after(this.viewPane);
      this.viewPane.classList.add('vt-parked');
    }
    this.unmount(t);
    t.tile.remove();
    this.tabs.delete(id);
    this.order = this.order.filter((x) => x !== id);
    this.mru = this.mru.filter((x) => x !== id);
    if (this.order.length < 2) this._tiling = 'tabs';
    if (this.activeId === id) this.activate(afterClose(this.mru, id, PLAN));
    else {
      this.render();
      this.emit();
    }
    if (savedView) savedViewClosed(savedView.camId, savedView.pose, savedView.moved);
  }

  closeAll(only3d = false): void {
    for (const id of [...this.order]) {
      const t = this.tab(id);
      if (id === PLAN) continue;
      if (only3d && !t.desc) continue;
      this.close(id);
    }
  }

  tile(dir: 'v' | 'h'): void {
    this._tiling = dir;
    // Every 3D tab shows while tiled: give the live renderer to the most recent one.
    if (!this.current3d) {
      const recent = this.mru.map((id) => this.tab(id)).find((t) => !!t.desc);
      if (recent) this.switch3d(recent, true);
    }
    this.render();
    this.emit();
    this.refitPlanSoon();
  }

  untile(): void {
    if (this._tiling === 'tabs') return;
    this._tiling = 'tabs';
    this.render();
    this.emit();
    this.refitPlanSoon();
  }

  /** The plan's window changed shape a lot (tiling on or off): fit the drawing to it once it settles. */
  private refitPlanSoon(): void {
    requestAnimationFrame(() => requestAnimationFrame(() => this.app.editor.fitToPlan()));
  }

  swap(): void {
    const id = swapTarget(this.mru);
    if (id) this.activate(id);
  }

  next(): void {
    this.activate(cycleTab(this.order, this.activeId, 1));
  }

  prev(): void {
    this.activate(cycleTab(this.order, this.activeId, -1));
  }

  // ---------------------------------------------------------------- legacy layouts

  /** app.layout */
  layoutName(): string {
    const a = this.tab(this.activeId);
    return legacyLayout({
      activeKind: a.kind,
      activeWorkspace: a.ws ?? null,
      tiling: this._tiling,
      openKinds: this.order.map((id) => this.tab(id).kind),
    });
  }

  /** app.setLayout: map a legacy layout name onto tabs and tiling. */
  setLayout(name: string): boolean {
    // Restoring a tab replays its view through the features; their "show the 3D view" calls are already answered.
    if (this.restoring) return true;
    const action = layoutAction(name, workspaceViews.all().map((w) => w.id));
    switch (action.kind) {
      case 'activate-plan':
        this.activate(PLAN);
        return true;
      case 'show-3d':
        this.show3d();
        return true;
      case 'tile-split': {
        if (!this.order.some((id) => !!this.tab(id).desc)) {
          const t = this.make3dTab({ type: 'overview' }, false);
          t.fresh = true;
          this.addTab(t);
          this.switch3d(t, true);
          setTimeout(() => (t.fresh = false), 0);
        }
        this.tile('v');
        return true;
      }
      case 'walk':
        this.open('walk');
        return true;
      case 'workspace':
        this.open(workspaceKind(action.id, workspaceViews.get(action.id)?.kind), { workspace: action.id });
        return true;
      default:
        return false;
    }
  }

  /** Is the Floor Plan on screen (its tab active, or tiled)? */
  planVisible(): boolean {
    return this.activeId === PLAN || this._tiling !== 'tabs';
  }

  /** Show a 3D view: the live one, the most recent 3D tab, or a new Perspective Full Overview. */
  private show3d(): void {
    // A tab being restored asks the cameras feature for its view, which asks for the 3D view: it is already there.
    if (this.restoring) return;
    const a = this.tab(this.activeId);
    if (a.desc) return;
    if (this.current3d) {
      this.activate(this.current3d);
      return;
    }
    const recent = this.mru.map((id) => this.tab(id)).find((t) => !!t.desc);
    if (recent) {
      this.activate(recent.id);
      return;
    }
    const t = this.make3dTab({ type: 'overview' }, false);
    t.fresh = true;
    this.addTab(t);
    this.activate(t.id);
    setTimeout(() => (t.fresh = false), 0);
  }

  // ---------------------------------------------------------------- 3D re-targeting

  private switch3d(t: Tab, restore: boolean): void {
    const prev = this.current3d ? this.tabs.get(this.current3d) : undefined;
    // Its last picture (only while the renderer still shows it: an outside change has already moved on).
    if (prev && prev !== t && restore) this.snapshot(prev);
    this.current3d = t.id;
    this.viewPane.classList.remove('vt-parked');
    if (this.viewPane.parentElement !== t.body) t.body.append(this.viewPane);
    // Size the tiles first: the cameras fit their views to the pane's shape.
    this.renderLayout();
    if (!restore) return;
    if (t.desc?.type === 'walk') {
      // Walking needs the Select tool and no half-finished plan edit.
      if (this.app.editor.tool !== 'select') this.app.editor.setTool('select');
      this.app.editor.cancelPending();
    }
    this.restoring += 1;
    try {
      if (prev?.rt && !t.rt) setRayTracing(this.app, false);
      const ok = applyDesc(this.app, t.desc!);
      if (!ok) {
        // The saved camera is gone: show an overview instead.
        t.desc = { type: 'overview' };
        applyDesc(this.app, t.desc);
      }
      if (t.pose && (t.userMoved || t.desc!.type === 'walk')) applyPose(this.app, t.pose, t.desc!.type === 'walk');
      else if (t.desc!.type === 'overview') this.app.view3d.frameHouse();
      if (t.rt) setRayTracing(this.app, true);
    } catch (err) {
      console.error('Could not show the 3D view', err);
    } finally {
      this.restoring -= 1;
    }
    this.lastTransient = false;
    this.lastRt = isRayTracing(this.app) || !!t.rt;
  }

  /** The cameras feature changed what the 3D view shows. */
  private onCameraViewChange(): void {
    if (this.restoring || !this.installed) {
      this.queueRender();
      return;
    }
    const d = currentDesc(this.app);
    if (!d) {
      // Walkthrough playback or VR: it plays in the current 3D tab.
      this.lastTransient = true;
      return;
    }
    const cur = this.current3d ? this.tabs.get(this.current3d) : undefined;
    if (cur?.desc && sameDesc(cur.desc, d)) {
      this.lastTransient = false;
      this.queueRender();
      return;
    }
    if (d.type === 'overview') {
      if (!cur) return;
      if (this.lastTransient) {
        // Playback or VR ended: back to the tab's own view.
        this.lastTransient = false;
        this.switch3d(cur, true);
        return;
      }
      if (cur.fresh) {
        cur.desc = d;
        this.queueRender();
        return;
      }
      if (this.activeId === cur.id) {
        // Exit View from the view itself (its bar button, Close View): close the tab.
        this.close(cur.id);
      } else {
        // Left by something aimed at another view (Esc in the plan...): keep showing the tab's view.
        this.switch3d(cur, true);
      }
      return;
    }
    this.lastTransient = false;
    // A camera or elevation asked for while walking gets its own tab (never replayed into the walk tab):
    // replay it there, which ends the walk first.
    const fromWalk = this.app.view3d.mode === 'walk' && d.type !== 'walk';
    if (cur?.fresh && !fromWalk) {
      cur.desc = d;
      cur.rt = false;
      cur.fresh = false;
      cur.pose = undefined;
      cur.userMoved = false;
      this.retitle(cur);
      this.activate(cur.id);
      return;
    }
    // Chief: every 3D tool opens a new view window. Only a saved view (opened
    // from the Project Browser or the Window menu) brings its existing tab back.
    const key = descKey(d);
    let t = d.type === 'saved' ? this.order.map((id) => this.tab(id)).find((x) => x.desc && !x.rt && descKey(x.desc) === key) : undefined;
    if (!t) {
      t = this.make3dTab(d, false);
      this.addTab(t);
    }
    this.switch3d(t, fromWalk);
    this.activate(t.id);
  }

  private onFrame(): void {
    if (this.restoring) return;
    const cur = this.current3d ? this.tabs.get(this.current3d) : undefined;
    if (cur) {
      try {
        cur.pose = capturePose(this.app);
      } catch {
        // keep the last pose
      }
    }
    const rt = isRayTracing(this.app);
    if (rt !== this.lastRt) {
      this.lastRt = rt;
      if (rt && cur && !cur.rt && cur.desc) {
        // A ray trace opens in its own tab, from the view it traces.
        const t = this.make3dTab(cur.desc, true);
        t.pose = cur.pose;
        t.userMoved = true;
        this.addTab(t);
        this.switch3d(t, false);
        this.activate(t.id);
      } else if (!rt && cur?.rt) {
        // Stopped from its menu item: the ray trace window closes.
        const base = this.order.map((id) => this.tab(id)).find((x) => x.desc && !x.rt && cur.desc && sameDesc(x.desc, cur.desc));
        this.close(cur.id);
        if (base) this.activate(base.id);
      }
    }
  }

  private snapshot(t: Tab): void {
    const canvas = this.app.view3d.renderer.domElement;
    if (!canvas.width || !canvas.height || !canvas.isConnected || canvas.clientWidth === 0) return;
    try {
      this.app.view3d.renderNow();
      const snap = t.snap ?? el('canvas', 'vt-snap');
      const k = Math.min(1, 900 / canvas.width);
      snap.width = Math.round(canvas.width * k);
      snap.height = Math.round(canvas.height * k);
      snap.getContext('2d')?.drawImage(canvas, 0, 0, snap.width, snap.height);
      t.snap = snap;
    } catch (err) {
      console.warn('3D snapshot failed', err);
    }
  }

  private lastSnapKey = '';

  /** Keep the live 3D tab's picture current, for when another 3D view takes the renderer (shown while tiled). */
  private snapshotLive(): void {
    if (this.restoring || !this.current3d || this._tiling === 'tabs') return;
    if (typeof document !== 'undefined' && document.hidden) return;
    if (this.order.filter((id) => !!this.tab(id).desc).length < 2) return;
    const t = this.tabs.get(this.current3d);
    if (!t) return;
    const v3 = this.app.view3d;
    const cp = v3.camera.position;
    const ct = v3.orbit.target;
    const key = `${this.current3d}|${this.app.store.revision}|${cp.x.toFixed(1)},${cp.y.toFixed(1)},${cp.z.toFixed(1)}|${ct.x.toFixed(1)},${ct.y.toFixed(1)},${ct.z.toFixed(1)}|${v3.mode}`;
    if (key === this.lastSnapKey && t.snap) return;
    this.lastSnapKey = key;
    this.snapshot(t);
  }

  // ---------------------------------------------------------------- tabs

  private nextId(): string {
    this.seq += 1;
    return `v${this.seq}`;
  }

  private tab(id: string): Tab {
    return this.tabs.get(id) ?? this.tabs.get(PLAN)!;
  }

  private makeTab(id: string, kind: ViewKind): Tab {
    const tile = el('section', 'vt-tile');
    tile.dataset.view = id;
    const head = el('div', 'vt-tile-head');
    const body = el('div', 'vt-tile-body');
    tile.append(head, body);
    const t: Tab = { id, kind, tile, head, body };
    // Clicking anywhere in a tiled view makes it the active view.
    tile.addEventListener(
      'pointerdown',
      () => {
        if (this.activeId !== id && this.tabs.has(id)) this.activate(id);
      },
      true,
    );
    head.addEventListener('dblclick', (e) => {
      if ((e.target as HTMLElement).closest('button')) return;
      this.activate(id);
      this.untile();
    });
    return t;
  }

  private make3dTab(desc: ViewDesc, rt: boolean): Tab {
    const t = this.makeTab(this.nextId(), 'overview');
    t.desc = desc;
    t.rt = rt;
    this.retitle(t);
    return t;
  }

  private retitle(t: Tab): void {
    if (t.desc) t.kind = describe(this.app, t.desc, !!t.rt).kind;
  }

  private addTab(t: Tab): void {
    this.tabs.set(t.id, t);
    // New tabs open right after the active one.
    const i = this.order.indexOf(this.activeId);
    this.order = [...this.order.slice(0, i + 1), t.id, ...this.order.slice(i + 1)];
    this.mru = [...this.mru, t.id];
    this.workspace.append(t.tile);
  }

  private info(t: Tab): ViewTabInfo {
    const { typeLabel: baseType, name: base } = this.labels(t);
    let typeLabel = baseType;
    // Several unsaved views of one type are numbered, as in Chief ("Perspective Full Overview 2"); the
    // number follows the view type, before its name ("Perspective Floor Overview 2: Floor 2").
    const name = base;
    if (t.desc && t.desc.type !== 'saved') {
      const same = this.order.filter((id) => {
        const o = this.tabs.get(id);
        if (!o?.desc || o.desc.type === 'saved') return false;
        const l = this.labels(o);
        return l.typeLabel === baseType && l.name === base;
      });
      const n = same.indexOf(t.id) + 1;
      if (n > 1) typeLabel = `${baseType} ${n}`;
    }
    return {
      id: t.id,
      kind: t.kind,
      typeLabel,
      name,
      title: tabTitle(this.docName(), typeLabel, name),
      closable: t.id !== PLAN,
      active: t.id === this.activeId,
      camId: t.desc?.type === 'saved' && !t.rt ? t.desc.camId : null,
      workspace: t.ws ?? null,
    };
  }

  private labels(t: Tab): { typeLabel: string; name: string | null } {
    if (t.id === PLAN) {
      const d = this.app.store.data;
      const set = d.layerSets.find((s) => s.id === d.activeLayerSet);
      return { typeLabel: 'Floor Plan', name: set ? `${set.name} View` : null };
    }
    if (t.desc) {
      const r = describe(this.app, t.desc, !!t.rt);
      return { typeLabel: r.typeLabel, name: r.name };
    }
    if (t.ws) {
      const w = workspaceViews.get(t.ws);
      return { typeLabel: KIND_LABELS[t.kind] === 'View' ? w?.label ?? t.ws : KIND_LABELS[t.kind], name: null };
    }
    return { typeLabel: KIND_LABELS[t.kind], name: null };
  }

  private docName(): string {
    const t = document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim();
    return t || 'Untitled';
  }

  private resetForNewPlan(): void {
    if (!this.installed) return;
    this.restoring += 1;
    try {
      for (const id of [...this.order]) {
        if (id === PLAN) continue;
        const t = this.tab(id);
        if (this.current3d === id) {
          if (t.rt) setRayTracing(this.app, false);
          if (t.desc?.type === 'walk') this.app.view3d.stopWalk();
          this.current3d = null;
        }
        this.unmount(t);
        t.tile.remove();
        this.tabs.delete(id);
      }
    } catch (err) {
      console.error(err);
    } finally {
      this.restoring -= 1;
    }
    this.order = [PLAN];
    this.mru = [PLAN];
    this.activeId = PLAN;
    this._tiling = 'tabs';
    this.tab(PLAN).tile.after(this.viewPane);
    this.viewPane.classList.add('vt-parked');
    this.render();
    this.emit();
  }

  // ---------------------------------------------------------------- rendering

  private renderQueued = false;

  /** Re-render tab titles (the document was renamed, a camera renamed...). */
  refresh(): void {
    this.queueRender();
  }

  private queueRender(): void {
    if (this.renderQueued) return;
    this.renderQueued = true;
    requestAnimationFrame(() => {
      this.renderQueued = false;
      this.renderTabs();
      this.renderHeads();
    });
  }

  private emit(): void {
    if (this.emitQueued) return;
    this.emitQueued = true;
    queueMicrotask(() => {
      this.emitQueued = false;
      for (const fn of this.listeners) {
        try {
          fn();
        } catch (err) {
          console.error(err);
        }
      }
    });
  }

  render(): void {
    this.renderLayout();
    this.renderTabs();
    this.renderHeads();
  }

  /** Which views are on screen, their tiles, and the workspace views mounted in them. */
  private renderLayout(): void {
    const tiled = this._tiling !== 'tabs';
    const ws = this.workspace;
    ws.classList.toggle('vt-tiled', tiled);
    ws.classList.toggle('vt-tiled-v', this._tiling === 'v');
    ws.classList.toggle('vt-tiled-h', this._tiling === 'h');
    this.strip.classList.toggle('vt-hidden-tiled', tiled);
    const active = this.tab(this.activeId);
    const visible = new Set<string>(tiled ? this.order : [this.activeId]);
    if (tiled) {
      const ids = this.mru.filter((id) => this.tabs.has(id));
      const { cols, rows } = tileGrid(ids.length, this._tiling as 'v' | 'h');
      ws.style.gridTemplateColumns = `repeat(${cols}, minmax(0, 1fr))`;
      ws.style.gridTemplateRows = `repeat(${rows}, minmax(0, 1fr))`;
      const cells = tileCells(ids.length, this._tiling as 'v' | 'h');
      ids.forEach((id, i) => {
        const c = cells[i];
        this.tab(id).tile.style.gridArea = `${c.row + 1} / ${c.col + 1} / span ${c.rowSpan} / span ${c.colSpan}`;
      });
    } else {
      ws.style.gridTemplateColumns = '';
      ws.style.gridTemplateRows = '';
      for (const t of this.tabs.values()) t.tile.style.gridArea = '';
    }
    // Walk-through in a tab: the plan rides along as a mini-map in the corner.
    const minimap = !tiled && active.desc?.type === 'walk';
    for (const t of this.tabs.values()) {
      const show = visible.has(t.id) || (minimap && t.id === PLAN);
      t.tile.hidden = !show;
      t.tile.classList.toggle('vt-active', t.id === this.activeId);
      t.tile.classList.toggle('vt-minimap', minimap && t.id === PLAN);
      if (t.desc) {
        const live = this.current3d === t.id;
        if (!live && t.snap && t.snap.parentElement !== t.body) t.body.append(t.snap);
        if (t.snap) t.snap.hidden = live;
        t.body.classList.toggle('vt-snapshot', !live);
      }
    }
    // Mount the workspace views that show; unmount the ones that do not.
    for (const t of this.tabs.values()) if (t.ws && !visible.has(t.id)) this.unmount(t);
    for (const t of this.tabs.values()) if (t.ws && visible.has(t.id)) this.mount(t);
  }

  private mount(t: Tab): void {
    if (t.mounted || !t.ws) return;
    const v = workspaceViews.get(t.ws);
    if (!v) return;
    t.mounted = true;
    t.body.replaceChildren();
    t.body.classList.add('vt-workspace');
    try {
      v.mount(this.app, t.body);
    } catch (err) {
      console.error(err);
      this.app.ui.toast(`"${v.label}" failed to open.`, 'error');
    }
  }

  private unmount(t: Tab): void {
    if (!t.mounted || !t.ws) return;
    t.mounted = false;
    try {
      workspaceViews.get(t.ws)?.unmount?.(this.app);
    } catch (err) {
      console.error(err);
    }
    t.body.replaceChildren();
  }

  private renderTabs(): void {
    const box = this.scroller;
    const sig = JSON.stringify([this.activeId, this.list().map((t) => [t.id, t.title, t.kind])]);
    if (box.dataset.sig === sig) return;
    box.dataset.sig = sig;
    box.replaceChildren();
    for (const info of this.list()) {
      const t = this.tab(info.id);
      const b = el('div', 'vt-tab' + (info.active ? ' active' : ''));
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', String(info.active));
      b.tabIndex = -1;
      b.draggable = true;
      b.dataset.view = info.id;
      b.title = this.tooltip(info);
      const icon = el('span', 'vt-icon');
      icon.innerHTML = VIEW_ICONS[t.kind];
      const label = el('span', 'vt-label', info.title);
      b.append(icon, label);
      if (info.closable) {
        const x = el('button', 'vt-close', '×');
        x.type = 'button';
        x.title = 'Close View (Ctrl+W)';
        x.tabIndex = -1;
        x.addEventListener('click', (e) => {
          e.stopPropagation();
          this.close(info.id);
        });
        b.append(x);
      }
      b.addEventListener('mousedown', (e) => {
        if (e.button === 1) e.preventDefault();
      });
      b.addEventListener('click', () => this.activate(info.id));
      b.addEventListener('auxclick', (e) => {
        if (e.button === 1 && info.closable) {
          e.preventDefault();
          this.close(info.id);
        }
      });
      b.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        this.tabMenu(info.id, e.clientX, e.clientY);
      });
      b.addEventListener('dragstart', (e) => {
        e.dataTransfer?.setData('application/x-view-tab', info.id);
        if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
        b.classList.add('dragging');
      });
      b.addEventListener('dragend', () => b.classList.remove('dragging'));
      b.addEventListener('dragover', (e) => {
        if (!e.dataTransfer?.types.includes('application/x-view-tab')) return;
        e.preventDefault();
        const r = b.getBoundingClientRect();
        b.classList.toggle('drop-before', e.clientX < r.left + r.width / 2);
        b.classList.toggle('drop-after', e.clientX >= r.left + r.width / 2);
      });
      b.addEventListener('dragleave', () => b.classList.remove('drop-before', 'drop-after'));
      b.addEventListener('drop', (e) => {
        const src = e.dataTransfer?.getData('application/x-view-tab');
        b.classList.remove('drop-before', 'drop-after');
        if (!src || src === info.id) return;
        e.preventDefault();
        const r = b.getBoundingClientRect();
        const i = this.order.indexOf(info.id);
        const before = e.clientX < r.left + r.width / 2 ? info.id : this.order[i + 1] ?? null;
        this.order = reorder(this.order, src, before === src ? null : before);
        this.render();
        this.emit();
      });
      box.append(b);
    }
    requestAnimationFrame(() => {
      box.querySelector('.vt-tab.active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      this.updateArrows();
    });
  }

  private tooltip(info: ViewTabInfo): string {
    const path = this.app.filePath ?? `${this.docName()} (not saved to a file)`;
    return `${info.title}\n${path}`;
  }

  /** Title bars of tiled views. */
  private renderHeads(): void {
    for (const t of this.tabs.values()) {
      const info = this.info(t);
      const sig = JSON.stringify([info.title, info.active, info.kind, this._tiling]);
      if (t.head.dataset.sig === sig) continue;
      t.head.dataset.sig = sig;
      t.head.replaceChildren();
      const icon = el('span', 'vt-icon');
      icon.innerHTML = VIEW_ICONS[t.kind];
      const title = el('span', 'vt-head-title', info.title);
      t.head.append(icon, title);
      const max = el('button', 'vt-head-btn', '□');
      max.type = 'button';
      max.title = 'Tab Windows (show only this view)';
      max.addEventListener('click', () => {
        this.activate(t.id);
        this.untile();
      });
      t.head.append(max);
      if (info.closable) {
        const x = el('button', 'vt-head-btn vt-head-close', '×');
        x.type = 'button';
        x.title = 'Close View';
        x.addEventListener('click', (e) => {
          e.stopPropagation();
          this.close(t.id);
        });
        t.head.append(x);
      }
      t.head.oncontextmenu = (e) => {
        e.preventDefault();
        this.tabMenu(t.id, e.clientX, e.clientY);
      };
    }
  }

  private updateArrows(): void {
    const s = this.scroller;
    const over = s.scrollWidth > s.clientWidth + 1;
    this.arrowL.hidden = this.arrowR.hidden = !over;
    this.arrowL.disabled = s.scrollLeft <= 0;
    this.arrowR.disabled = s.scrollLeft + s.clientWidth >= s.scrollWidth - 1;
  }

  private tabMenu(id: string, x: number, y: number): void {
    const t = this.tab(id);
    const items: PopItem[] = [
      { label: 'Close View', hint: 'Ctrl+W', icon: 'window.closeView', disabled: id === PLAN, run: () => this.close(id) },
      {
        label: 'Close All But This',
        disabled: !this.order.some((v) => v !== id && v !== PLAN),
        run: () => {
          for (const v of [...this.order]) if (v !== id && v !== PLAN) this.close(v);
          this.activate(id);
        },
      },
      { label: 'Close All 3D Views', disabled: !this.order.some((v) => !!this.tab(v).desc), run: () => this.closeAll(true) },
      { label: 'Close All Views', disabled: this.order.length < 2, run: () => this.closeAll() },
      { label: 'Tab Windows', separator: true, checked: this._tiling === 'tabs', run: () => this.untile() },
      { label: 'Tile Horizontally', checked: this._tiling === 'h', run: () => this.tile('h') },
      { label: 'Tile Vertically', hint: 'Shift+F6', checked: this._tiling === 'v', run: () => this.tile('v') },
    ];
    if (t.desc?.type === 'saved' || id === PLAN || t.ws === 'layout') {
      items.push({
        label: 'Show in Project Browser',
        separator: true,
        run: () => {
          this.activate(id);
          if (commands.get('window.showInProjectBrowser')) this.app.runCommand('window.showInProjectBrowser');
          else this.app.ui.sideWindows.show('project-browser');
        },
      });
    }
    popMenu(x, y, items);
  }

  // ---------------------------------------------------------------- commands

  private registerCommands(): void {
    const app = this.app;
    const many = (): boolean => this.order.length > 1;
    registerCommand({ id: 'window.swap', label: 'Swap Views', menu: 'Window', order: 10, key: 'F7', enabled: () => this.mru.length > 1, run: () => this.swap() });
    registerCommand({ id: 'window.nextTab', label: 'Select Next Tab', menu: 'Window', order: 11, key: 'Ctrl+Tab', enabled: many, run: () => this.next() });
    registerCommand({ id: 'window.prevTab', label: 'Select Previous Tab', menu: 'Window', order: 12, key: 'Ctrl+Shift+Tab', enabled: many, run: () => this.prev() });
    registerCommand({ id: 'window.tabWindows', label: 'Tab Windows', menu: 'Window', order: 20, separator: true, checked: () => this._tiling === 'tabs', run: () => this.untile() });
    registerCommand({ id: 'window.tileH', label: 'Tile Horizontally', menu: 'Window', order: 21, checked: () => this._tiling === 'h', run: () => this.tile('h') });
    registerCommand({ id: 'window.tileV', label: 'Tile Vertically', menu: 'Window', order: 22, key: 'Shift+F6', checked: () => this._tiling === 'v', run: () => this.tile('v') });
    // The open-view list at the bottom of the Window menu (Chief lists 8, then More Windows…).
    for (let i = 0; i < MAX_MENU_VIEWS; i++) {
      const at = (): ViewTabInfo | undefined => this.list()[i];
      registerCommand({
        id: `window.view${i + 1}`,
        get label() {
          const v = at();
          return v ? `${i + 1} ${v.title}` : '';
        },
        menu: 'Window',
        order: 80 + i,
        separator: i === 0,
        enabled: () => !!at(),
        checked: () => !!at()?.active,
        run: () => {
          const v = at();
          if (v) this.activate(v.id);
        },
      } as Command);
    }
    registerCommand({ id: 'window.moreWindows', label: 'More Windows…', menu: 'Window', order: 90, separator: true, run: () => void this.selectWindowDialog() });
    registerCommand({
      id: 'window.closeView',
      label: 'Close View',
      menu: 'File',
      order: 45,
      separator: true,
      key: 'Ctrl+W / Ctrl+F4',
      enabled: () => this.activeId !== PLAN,
      run: () => this.close(this.activeId),
    });
    registerCommand({ id: 'window.closeAll3d', label: 'Close All 3D Views', menu: 'File', order: 46, enabled: () => this.order.some((id) => !!this.tab(id).desc), run: () => this.closeAll(true) });
    registerCommand({ id: 'window.closeAll', label: 'Close All Views', menu: 'File', order: 47, enabled: many, run: () => this.closeAll() });

    // The old layout commands, mapped onto tabs (ids, hotkeys-by-id and feature calls keep working).
    const override = (id: string, patch: Partial<Command>): void => {
      const c = commands.get(id);
      if (c) registerCommand({ ...c, ...patch });
    };
    override('view.plan', { checked: () => this.activeId === PLAN, run: () => this.activate(PLAN) });
    override('view.split', { checked: () => this._tiling === 'v', run: () => void this.setLayout('split') });
    // The overview tools generate a new overview window each time (Chief [M p.1153]).
    const newOverview = (): void => {
      const t = this.make3dTab({ type: 'overview' }, false);
      this.addTab(t);
      this.activate(t.id);
    };
    override('view.3d', { checked: () => this.tab(this.activeId).desc?.type === 'overview', run: newOverview });
    override('cameras.perspectiveOverview', { run: newOverview });
    override('view.walk', {
      checked: () => this.tab(this.activeId).desc?.type === 'walk',
      run: () => {
        const w = this.order.find((id) => this.tab(id).desc?.type === 'walk');
        if (w && this.activeId === w) this.close(w);
        else this.open('walk');
      },
    });
    override('view.frame3d', {
      run: () => {
        const cur = this.current3d ? this.tabs.get(this.current3d) : undefined;
        if (cur?.desc && cur.desc.type !== 'overview' && cur.desc.type !== 'walk') {
          // Fill Window in a camera view: back to the view's own framing.
          cur.userMoved = false;
          cur.pose = undefined;
          this.switch3d(cur, true);
        } else app.view3d.frameHouse();
      },
    });
    const exit = commands.get('cameras.exitView');
    if (exit) {
      override('cameras.exitView', {
        enabled: (a) => this.activeId !== PLAN || !!exit.enabled?.(a),
        run: (a) => {
          if (playbackActive() || this.activeId === PLAN) return exit.run(a);
          this.close(this.activeId);
        },
      });
    }
  }

  private async selectWindowDialog(): Promise<void> {
    let chosen = this.activeId;
    const res = await this.app.ui.dialog({
      title: 'Select Window',
      width: '420px',
      body: (body) => {
        const list = el('select', 'fld-input vt-select-window');
        list.size = Math.min(12, Math.max(4, this.order.length));
        for (const info of this.list()) {
          const o = el('option', '', info.title);
          o.value = info.id;
          o.selected = info.active;
          list.append(o);
        }
        list.addEventListener('change', () => (chosen = list.value));
        list.addEventListener('dblclick', () => {
          chosen = list.value;
          (body.closest('.modal')?.querySelector('.modal-buttons button.primary') as HTMLButtonElement | null)?.click();
        });
        body.append(list);
        setTimeout(() => list.focus(), 0);
      },
      buttons: [
        { id: 'cancel', label: 'Cancel' },
        { id: 'ok', label: 'OK', primary: true },
      ],
    });
    if (res === 'ok') this.activate(chosen);
  }

  /** The first views for the Window menu's open-view list (Chief shows 8, then More Windows…). */
  menuViews(): ViewTabInfo[] {
    return this.list().slice(0, MAX_MENU_VIEWS);
  }
}
