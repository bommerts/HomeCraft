// Test helper: a real PlanEditor on a fake canvas, driven with plan-coordinate
// pointer and key events, in Vitest's node environment. Every registry is
// loaded (loadAllRegistries), so the real tools, drawers and entity types run.
// The key helpers call the editor the way the shell does (tool keys, then edit
// keys); they do not run the menu bar's command router. Only for *.test.ts files.

/* eslint-disable @typescript-eslint/no-explicit-any */
import type { App } from './app';
import type { PlanEditor } from './editor2d';
import type { Vec2 } from './geometry';
import type { EntityRef } from './registry';

export interface PointerOpts {
  shift?: boolean;
  ctrl?: boolean;
  alt?: boolean;
  /** 0 left (default), 1 middle, 2 right. */
  button?: number;
  /** Buttons held (pointermove); defaults from `button` while a press is down. */
  buttons?: number;
}

export interface KeyOpts {
  shift?: boolean;
  ctrl?: boolean;
  alt?: boolean;
  /** KeyboardEvent.code; defaults from the key. */
  code?: string;
}

export interface TestEditor {
  app: App;
  editor: PlanEditor;
  /** Fire a pointer event at a plan point. */
  pointer(type: 'pointerdown' | 'pointermove' | 'pointerup', p: Vec2, o?: PointerOpts): void;
  down(p: Vec2, o?: PointerOpts): void;
  move(p: Vec2, o?: PointerOpts): void;
  up(p: Vec2, o?: PointerOpts): void;
  /** Move to p, press and release there (no drag). */
  click(p: Vec2, o?: PointerOpts): void;
  /** A browser dblclick event at p (fire two clicks first, as a browser does). */
  dblclick(p: Vec2, o?: PointerOpts): void;
  /** Press at a, move in `steps` steps to b, release at b. */
  drag(a: Vec2, b: Vec2, o?: PointerOpts & { steps?: number }): void;
  /** A keydown routed like the shell does: tool keys, then edit keys. Returns true if handled. */
  key(key: string, o?: KeyOpts): boolean;
  /** A keyup, sent to the window listeners (Space release...). */
  keyUp(key: string, o?: KeyOpts): void;
  /** Selection as "type:id" strings. */
  sel(): string[];
  setTool(id: string): void;
  /** Walls on the current level as "(ax,ay)-(bx,by)" with whole inches. */
  walls(): string[];
  /** Every held button is let go where the plan never hears of it (outside the window): no event, the buttons read 0 from now on. */
  loseRelease(): void;
  /** The window loses the focus (Alt+Tab...): its blur listeners run. */
  blur(): void;
  /** The canvas loses the pointer capture with no button down (Chromium, after a release outside the window). */
  lostCapture(p: Vec2): void;
}

/** window listeners added after the stubs are installed (the editor's keyup / blur...). */
const windowListeners: Listener[] = [];

function stubDom(): void {
  const g = globalThis as any;
  g.addEventListener = (type: string, fn: (e: any) => void) => windowListeners.push({ type, fn });
  g.removeEventListener = (type: string, fn: (e: any) => void) => {
    const i = windowListeners.findIndex((l) => l.type === type && l.fn === fn);
    if (i >= 0) windowListeners.splice(i, 1);
  };
  if (!g.ResizeObserver) {
    g.ResizeObserver = class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    };
  }
  if (g.devicePixelRatio === undefined) g.devicePixelRatio = 1;
}

interface Listener {
  type: string;
  fn: (e: any) => void;
}

function fakeCanvas(width: number, height: number): { canvas: any; listeners: Listener[] } {
  const listeners: Listener[] = [];
  const ctxHandler: ProxyHandler<any> = {
    get: (_t, k) => {
      if (k === 'measureText') return (s: string) => ({ width: String(s).length * 7, actualBoundingBoxAscent: 8, actualBoundingBoxDescent: 2 });
      if (k === 'canvas') return canvas;
      return new Proxy(function () {}, ctxHandler);
    },
    apply: () => new Proxy(function () {}, ctxHandler),
    set: () => true,
  };
  const canvas: any = {
    width,
    height,
    clientWidth: width,
    clientHeight: height,
    tabIndex: 0,
    style: {} as Record<string, string>,
    parentElement: { clientWidth: width, clientHeight: height },
    getContext: () => new Proxy(function () {}, ctxHandler),
    getBoundingClientRect: () => ({ left: 0, top: 0, right: width, bottom: height, width, height, x: 0, y: 0 }),
    addEventListener: (type: string, fn: (e: any) => void) => listeners.push({ type, fn }),
    removeEventListener: (type: string, fn: (e: any) => void) => {
      const i = listeners.findIndex((l) => l.type === type && l.fn === fn);
      if (i >= 0) listeners.splice(i, 1);
    },
    setPointerCapture: () => {},
    releasePointerCapture: () => {},
    hasPointerCapture: () => false,
    focus: () => {},
    dispatchEvent: () => true,
  };
  return { canvas, listeners };
}

/** Build an app with a real PlanStore, prefs and PlanEditor (plan view active, Floor 1). */
export async function createTestEditor(opts: { width?: number; height?: number; zoom?: number } = {}): Promise<TestEditor> {
  const { loadAllRegistries } = await import('./ui/chief-test-env');
  await loadAllRegistries();
  stubDom();
  const { PlanStore, emptyPlan } = await import('./model');
  const { LocalPrefs } = await import('./prefs');
  const { PlanEditor } = await import('./editor2d');
  const { entityTypes } = await import('./registry');

  const width = opts.width ?? 1000;
  const height = opts.height ?? 800;
  const { canvas, listeners } = fakeCanvas(width, height);
  const store = new PlanStore();
  store.load(emptyPlan());
  const prefs = new LocalPrefs('test-editor-prefs');
  let levelId = store.data.levels[0]?.id ?? 'L1';
  const noop = (): void => {};
  const ui: any = new Proxy(
    {
      toast: noop,
      dialog: async () => null,
      confirm: async () => false,
      prompt: async () => null,
      renderFields: noop,
      refreshPanels: noop,
      showPanel: noop,
      setHint: noop,
      rebuildChrome: noop,
      sideWindows: new Proxy({}, { get: () => noop }),
    },
    { get: (t, k) => (k in t ? (t as any)[k] : noop) },
  );
  const app: any = {
    store,
    prefs,
    ui,
    files: {},
    view3d: new Proxy({}, { get: () => noop }),
    views: new Proxy({ active: { kind: 'plan' } }, { get: (t, k) => (k in t ? (t as any)[k] : noop) }),
    get levelId() {
      return levelId;
    },
    level: () => store.level(levelId) ?? store.data.levels[0],
    setLevel: (id: string) => {
      if (!store.level(id)) return;
      levelId = id;
      const keep = app.editor.selection.filter((r: EntityRef) => {
        const lv = entityTypes.get(r.type)?.levelOf?.(app, r.id);
        return lv === undefined || lv === id;
      });
      if (keep.length !== app.editor.selection.length) app.editor.setSelection(keep);
    },
    get selection() {
      return app.editor.selection;
    },
    select: (s: EntityRef | EntityRef[] | null) => app.editor.setSelection(s),
    get tool() {
      return app.editor.tool;
    },
    setTool: (id: string) => app.editor.setTool(id),
    layout: 'plan',
    setLayout: noop,
    isLayerVisible: () => true,
    isLayerVisible3d: () => true,
    runCommand: noop,
    filePath: null,
    dirty: false,
    loadPlan: async () => false,
  };
  const editor = new PlanEditor(canvas, app as App, null);
  app.editor = editor;
  const { setApp } = await import('./app');
  setApp(app as App);
  if (opts.zoom) (editor as any).zoom = opts.zoom;
  (editor as any).origin = { x: -100, y: -100 };

  const fire = (type: string, e: any): void => {
    for (const l of [...listeners]) if (l.type === type) l.fn(e);
  };
  let held = 0;
  const evt = (p: Vec2, o: PointerOpts = {}, extra: Record<string, unknown> = {}): any => {
    const s = editor.planToScreen(p);
    return {
      clientX: s.x,
      clientY: s.y,
      button: o.button ?? 0,
      buttons: o.buttons ?? held,
      shiftKey: !!o.shift,
      ctrlKey: !!o.ctrl,
      metaKey: false,
      altKey: !!o.alt,
      pointerId: 1,
      pointerType: 'mouse',
      isPrimary: true,
      detail: 1,
      defaultPrevented: false,
      preventDefault() {
        this.defaultPrevented = true;
      },
      stopPropagation: noop,
      ...extra,
    };
  };
  const bit = (button: number): number => (button === 2 ? 2 : button === 1 ? 4 : 1);
  const pointer = (type: 'pointerdown' | 'pointermove' | 'pointerup', p: Vec2, o: PointerOpts = {}): void => {
    if (type === 'pointerdown') held |= bit(o.button ?? 0);
    if (type === 'pointerup') held &= ~bit(o.button ?? 0);
    fire(type, evt(p, o, type === 'pointermove' ? { button: -1 } : {}));
  };
  const keyEvent = (key: string, o: KeyOpts = {}): any => ({
    key,
    code: o.code ?? (key.length === 1 ? (/[a-z]/i.test(key) ? `Key${key.toUpperCase()}` : /\d/.test(key) ? `Digit${key}` : key) : key),
    shiftKey: !!o.shift,
    ctrlKey: !!o.ctrl,
    altKey: !!o.alt,
    metaKey: false,
    repeat: false,
    isComposing: false,
    target: null,
    defaultPrevented: false,
    preventDefault() {
      this.defaultPrevented = true;
    },
    stopPropagation: noop,
    getModifierState: () => false,
  });
  const te: TestEditor = {
    app: app as App,
    editor,
    pointer,
    down: (p, o) => pointer('pointerdown', p, o),
    move: (p, o) => pointer('pointermove', p, o),
    up: (p, o) => pointer('pointerup', p, o),
    click: (p, o = {}) => {
      pointer('pointermove', p, { ...o, buttons: 0 });
      pointer('pointerdown', p, o);
      pointer('pointerup', p, o);
    },
    dblclick: (p, o = {}) => fire('dblclick', evt(p, o, { detail: 2 })),
    drag: (a, b, o = {}) => {
      const n = o.steps ?? 8;
      pointer('pointermove', a, { ...o, buttons: 0 });
      pointer('pointerdown', a, o);
      for (let i = 1; i <= n; i++) pointer('pointermove', { x: a.x + ((b.x - a.x) * i) / n, y: a.y + ((b.y - a.y) * i) / n }, o);
      pointer('pointerup', b, o);
    },
    key: (key, o) => {
      const e = keyEvent(key, o);
      if (editor.handleKey(e)) return true;
      return editor.handleEditKey(e);
    },
    keyUp: (key, o) => {
      const e = keyEvent(key, o);
      for (const l of [...windowListeners]) if (l.type === 'keyup') l.fn(e);
    },
    sel: () => editor.selection.map((r) => `${r.type}:${r.id}`),
    setTool: (id) => editor.setTool(id),
    walls: () =>
      store
        .wallsOn(levelId)
        .map((w) => `(${Math.round(w.a.x)},${Math.round(w.a.y)})-(${Math.round(w.b.x)},${Math.round(w.b.y)})`),
    loseRelease: () => {
      held = 0;
    },
    blur: () => {
      for (const l of [...windowListeners]) if (l.type === 'blur') l.fn({ type: 'blur' });
    },
    lostCapture: (p) => fire('lostpointercapture', evt(p, { button: -1, buttons: 0 })),
  };
  return te;
}
