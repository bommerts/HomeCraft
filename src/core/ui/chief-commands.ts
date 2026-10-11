// Chief menu items that were missing but cheap to build on existing APIs
// (docs/CHIEF-UI.md §2, "MISSING (cheap)"): the Window menu zoom tools, Fill
// Window variants, Refresh Display, Rebuild 3D, View toggles for the status
// bar and toolbars, Send to Layout, View File Information and Capture View.
// They register like any feature's commands, so other agents can place them
// on toolbars by id, and a feature may replace one by registering the same id.

import type { App } from '../app';
import { primBounds, type EntityRef } from '../drawing';
import type { Vec2 } from '../geometry';
import { commands, registerCommand, registerTool, tools } from '../registry';
import { is3dActive } from './chief-menus';

/** A 3D view that the Window-menu zoom commands can dolly (not the walk-through). */
function orbit3dActive(app: App): boolean {
  return is3dActive(app) && app.layout !== 'walk';
}

/** The plan view is what Window-menu zooming acts on (plan or split layout). */
function planActive(app: App): boolean {
  return !is3dActive(app) && (app.layout === 'plan' || app.layout === 'split');
}

// ---------------------------------------------------------------------------
// Zoom history (Undo Zoom)

interface Viewport {
  zoom: number;
  origin: Vec2;
}

const zoomHistory: Viewport[] = [];

function pushZoom(app: App): void {
  zoomHistory.push({ zoom: app.editor.zoom, origin: { ...app.editor.origin } });
  if (zoomHistory.length > 50) zoomHistory.shift();
}

function setViewport(app: App, zoom: number, center: Vec2): void {
  const ed = app.editor;
  const w = ed.canvas.clientWidth || 1;
  const h = ed.canvas.clientHeight || 1;
  const z = Math.max(0.05, Math.min(12, zoom));
  ed.zoom = z;
  ed.origin = { x: center.x - w / 2 / z, y: center.y - h / 2 / z };
  ed.requestDraw();
}

function viewCenter(app: App): Vec2 {
  const ed = app.editor;
  return ed.screenToPlan((ed.canvas.clientWidth || 1) / 2, (ed.canvas.clientHeight || 1) / 2);
}

/** Zoom the plan so a plan-space rectangle fills the view (with a margin). */
function zoomToBounds(app: App, b: { minX: number; minY: number; maxX: number; maxY: number }, pad = 48): void {
  const ed = app.editor;
  const w = ed.canvas.clientWidth;
  const h = ed.canvas.clientHeight;
  if (!w || !h) return;
  const bw = Math.max(b.maxX - b.minX, 24);
  const bh = Math.max(b.maxY - b.minY, 24);
  const zoom = Math.min((w - pad * 2) / bw, (h - pad * 2) / bh);
  pushZoom(app);
  setViewport(app, Math.min(zoom, 10), { x: (b.minX + b.maxX) / 2, y: (b.minY + b.maxY) / 2 });
}

/** Zoom the 3D camera toward (factor < 1) or away from its target. */
function dolly3d(app: App, factor: number): void {
  const v = app.view3d;
  const cam = v.perspCamera;
  const t = v.orbit.target;
  cam.position.sub(t).multiplyScalar(factor).add(t);
  v.orbit.update();
}

// ---------------------------------------------------------------------------
// The tool that was active before a transient tool (Zoom, Pan Window), so it
// can come back afterwards [M p.184, p.186].

let currentTool = 'select';
let returnTool = 'select';
const TRANSIENT = new Set(['zoom', 'pan-window']);

function finishTransient(app: App): void {
  const back = tools.get(returnTool) && !TRANSIENT.has(returnTool) ? returnTool : 'select';
  app.setTool(back);
}

// ---------------------------------------------------------------------------
// Tools

let zoomDrag: { a: Vec2; b: Vec2; screenA: Vec2; moved: boolean } | null = null;

registerTool({
  id: 'zoom',
  label: 'Zoom',
  icon: '<svg viewBox="0 0 16 16" width="16" height="16"><circle cx="6.5" cy="6.5" r="4.2" fill="none" stroke="currentColor" stroke-width="1.4"/><path d="M9.6 9.6 14 14" stroke="currentColor" stroke-width="2"/><rect x="4.2" y="4.6" width="4.6" height="3.8" fill="none" stroke="currentColor" stroke-width="0.9" stroke-dasharray="1.2 0.9"/></svg>',
  cursor: 'zoom-in',
  hint: () => 'Zoom: drag a rectangle around the area to enlarge, or click to zoom in. The previous tool comes back afterwards.',
  activate: () => {
    returnTool = currentTool;
    zoomDrag = null;
  },
  deactivate: () => {
    zoomDrag = null;
  },
  pointerDown: (_app, e) => {
    if (e.button !== 0) return;
    zoomDrag = { a: e.p, b: e.p, screenA: e.screen, moved: false };
  },
  pointerMove: (app, e) => {
    if (!zoomDrag) return;
    zoomDrag.b = e.p;
    if (Math.hypot(e.screen.x - zoomDrag.screenA.x, e.screen.y - zoomDrag.screenA.y) > 4) zoomDrag.moved = true;
    app.editor.requestDraw();
  },
  pointerUp: (app, e) => {
    const d = zoomDrag;
    zoomDrag = null;
    if (!d) return;
    if (d.moved) {
      zoomToBounds(app, { minX: Math.min(d.a.x, e.p.x), minY: Math.min(d.a.y, e.p.y), maxX: Math.max(d.a.x, e.p.x), maxY: Math.max(d.a.y, e.p.y) }, 0);
    } else {
      pushZoom(app);
      setViewport(app, app.editor.zoom * 2, e.p);
    }
    finishTransient(app);
  },
  overlay: (_app, d) => {
    if (!zoomDrag?.moved) return;
    const { a, b } = zoomDrag;
    d.rect(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.abs(b.x - a.x), Math.abs(b.y - a.y), {
      stroke: { color: '#3c8cd7', width: 1, dash: [5, 3] },
      fill: 'rgba(60, 140, 215, 0.08)',
    });
  },
});

let panDrag: { screen: Vec2; origin: Vec2 } | null = null;

registerTool({
  id: 'pan-window',
  label: 'Pan Window',
  icon: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M5 8.5V3.6a1 1 0 0 1 2 0V7m0-4.6a1 1 0 0 1 2 0V7m0-3.6a1 1 0 0 1 2 0V7.5m0-2.4a1 1 0 0 1 2 0v4.6c0 2.6-1.8 4.8-4.6 4.8-2 0-3-1-4-2.4L2.6 9.4a1 1 0 0 1 1.5-1.3L5 9" fill="none" stroke="currentColor" stroke-width="1.1" stroke-linejoin="round"/></svg>',
  cursor: 'grab',
  hint: () => 'Pan Window: drag to move the view. The previous tool comes back afterwards.',
  activate: () => {
    returnTool = currentTool;
    panDrag = null;
  },
  deactivate: () => {
    panDrag = null;
  },
  pointerDown: (app, e) => {
    if (e.button !== 0) return;
    panDrag = { screen: e.screen, origin: { ...app.editor.origin } };
    pushZoom(app);
    app.editor.canvas.style.cursor = 'grabbing';
  },
  pointerMove: (app, e) => {
    if (!panDrag) return;
    const z = app.editor.zoom;
    app.editor.origin = { x: panDrag.origin.x - (e.screen.x - panDrag.screen.x) / z, y: panDrag.origin.y - (e.screen.y - panDrag.screen.y) / z };
    app.editor.requestDraw();
  },
  pointerUp: (app) => {
    if (!panDrag) return;
    panDrag = null;
    finishTransient(app);
  },
});

// ---------------------------------------------------------------------------
// Window menu commands

registerCommand({
  id: 'window.zoomIn',
  label: 'Zoom In',
  menu: 'Window',
  enabled: (app) => planActive(app) || orbit3dActive(app),
  run: (app) => {
    if (orbit3dActive(app)) return dolly3d(app, 0.5);
    pushZoom(app);
    setViewport(app, app.editor.zoom * 2, viewCenter(app));
  },
});

registerCommand({
  id: 'window.zoomOut',
  label: 'Zoom Out',
  menu: 'Window',
  enabled: (app) => planActive(app) || orbit3dActive(app),
  run: (app) => {
    if (orbit3dActive(app)) return dolly3d(app, 2);
    pushZoom(app);
    setViewport(app, app.editor.zoom / 2, viewCenter(app));
  },
});

registerCommand({
  id: 'window.undoZoom',
  label: 'Undo Zoom',
  menu: 'Window',
  enabled: (app) => planActive(app) && zoomHistory.length > 0,
  run: (app) => {
    const v = zoomHistory.pop();
    if (!v) return;
    app.editor.zoom = v.zoom;
    app.editor.origin = { ...v.origin };
    app.editor.requestDraw();
  },
});

registerCommand({
  id: 'window.fillWindow',
  label: 'Fill Window',
  menu: 'Window',
  run: (app) => {
    if (is3dActive(app)) {
      if (commands.get('view.frame3d')) app.runCommand('view.frame3d');
      else app.view3d.frameHouse();
      return;
    }
    pushZoom(app);
    if (commands.get('view.fit')) app.runCommand('view.fit');
    else app.editor.fitToPlan();
  },
});

/** Bounds of the walls (and railings) on the current floor, else of all walls. */
function buildingBounds(app: App): { minX: number; minY: number; maxX: number; maxY: number } | null {
  const all = app.store.data.walls;
  const onLevel = all.filter((w) => w.levelId === app.levelId);
  const list = onLevel.length ? onLevel : all;
  if (!list.length) return null;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const w of list) {
    for (const p of [w.a, w.b]) {
      minX = Math.min(minX, p.x);
      minY = Math.min(minY, p.y);
      maxX = Math.max(maxX, p.x);
      maxY = Math.max(maxY, p.y);
    }
  }
  return { minX, minY, maxX, maxY };
}

registerCommand({
  id: 'window.fillBuilding',
  label: 'Fill Window Building Only',
  menu: 'Window',
  enabled: (app) => is3dActive(app) || (planActive(app) && app.store.data.walls.length > 0),
  run: (app) => {
    if (is3dActive(app)) {
      if (commands.get('view.frame3d')) app.runCommand('view.frame3d');
      else app.view3d.frameHouse();
      return;
    }
    const b = buildingBounds(app);
    if (b) zoomToBounds(app, b);
  },
});

const refKey = (r: EntityRef): string => `${r.type}:${r.id}`;

registerCommand({
  id: 'window.fillSelected',
  label: 'Fill Window Selected Objects',
  menu: 'Window',
  enabled: (app) => planActive(app) && app.selection.length > 0,
  run: (app) => {
    const sel = new Set(app.selection.map(refKey));
    const prims = app.editor.buildDisplayList(app.levelId).filter((p) => p.ref && sel.has(refKey(p.ref)));
    const b = primBounds(prims);
    if (b) zoomToBounds(app, b);
  },
});

// ---------------------------------------------------------------------------
// View menu

registerCommand({
  id: 'view.refresh',
  label: 'Refresh Display',
  menu: 'View',
  run: (app) => {
    app.editor.invalidate();
    app.view3d.requestRebuild();
    app.ui.refreshPanels();
  },
});

registerCommand({
  id: 'view.rebuild3d',
  label: 'Rebuild 3D',
  menu: '3D',
  run: (app) => {
    app.view3d.requestRebuild();
    app.view3d.ensureBuilt();
  },
});

/** View > Status Bar and View > Toolbars: show/hide the chrome (saved in preferences). */
function chromeToggle(id: string, label: string, pref: string, cls: string): void {
  const apply = (app: App): void => {
    document.documentElement.classList.toggle(cls, app.prefs.get(pref) === false);
  };
  registerCommand({
    id,
    label,
    menu: 'View',
    checked: (app) => app.prefs.get(pref) !== false,
    run: (app) => {
      app.prefs.set(pref, app.prefs.get(pref) === false);
      apply(app);
      // The views resize; let the plan refit its canvas.
      window.dispatchEvent(new Event('resize'));
    },
  });
  chromeAppliers.push(apply);
}

const chromeAppliers: ((app: App) => void)[] = [];
chromeToggle('view.statusBar', 'Status Bar', 'chiefShowStatusBar', 'chief-hide-statusbar');
chromeToggle('view.toolbars', 'Toolbars', 'chiefShowToolbars', 'chief-hide-toolbars');

// ---------------------------------------------------------------------------
// File menu

registerCommand({
  id: 'file.sendToLayout',
  label: 'Send to Layout',
  menu: 'File',
  enabled: (app) => !!commands.get(is3dActive(app) ? 'layout.add3d' : 'layout.addPlan'),
  run: (app) => app.runCommand(is3dActive(app) ? 'layout.add3d' : 'layout.addPlan'),
});

registerCommand({
  id: 'file.info',
  label: 'View File Information…',
  menu: 'File',
  run: (app) => {
    const d = app.store.data as unknown as Record<string, unknown>;
    const json = JSON.stringify(d);
    const rows: [string, string][] = [];
    const name = document.title.replace(/ [•—].*$/, '');
    rows.push(['File', app.filePath ?? name]);
    rows.push(['Size', json.length > 1048576 ? `${(json.length / 1048576).toFixed(1)} MB` : `${Math.max(1, Math.round(json.length / 1024))} KB`]);
    rows.push(['Unsaved changes', app.dirty ? 'Yes' : 'No']);
    const label = (k: string): string => k.replace(/([A-Z])/g, ' $1').replace(/^./, (c) => c.toUpperCase());
    for (const [k, v] of Object.entries(d)) {
      if (Array.isArray(v) && v.length) rows.push([label(k), String(v.length)]);
    }
    void app.ui.dialog({
      title: 'File Information',
      width: '380px',
      body: (el) => {
        const t = document.createElement('table');
        t.className = 'chief-info-table';
        for (const [k, v] of rows) {
          const tr = document.createElement('tr');
          const th = document.createElement('th');
          th.textContent = k;
          const td = document.createElement('td');
          td.textContent = v;
          tr.append(th, td);
          t.append(tr);
        }
        el.append(t);
      },
      buttons: [{ id: 'ok', label: 'OK', primary: true }],
    });
  },
});

registerCommand({
  id: 'file.clearRecent',
  label: 'Clear Recent Documents',
  menu: 'File',
  enabled: (app) => (app.prefs.get('recentFiles') ?? []).length > 0,
  run: (app) => app.prefs.set('recentFiles', []),
});

// ---------------------------------------------------------------------------
// Tools > Screen Capture > Capture View: the active view as a picture on the clipboard.

registerCommand({
  id: 'tools.captureView',
  label: 'Capture View',
  menu: 'Tools',
  enabled: () => typeof ClipboardItem !== 'undefined' && !!navigator.clipboard?.write,
  run: async (app) => {
    let blob: Blob | null;
    if (is3dActive(app)) {
      const host = app.view3d.renderer.domElement;
      blob = await app.view3d.captureImage(host.clientWidth || 1280, host.clientHeight || 800);
    } else {
      app.editor.drawNow();
      blob = await new Promise<Blob | null>((res) => app.editor.canvas.toBlob(res, 'image/png'));
    }
    if (!blob) throw new Error('The view could not be captured.');
    await navigator.clipboard.write([new ClipboardItem({ 'image/png': blob })]);
    app.ui.toast('View copied to the clipboard', 'success');
  },
});

// ---------------------------------------------------------------------------

let installed = false;

/** Hook the commands to the running app (tool tracking, saved View toggles). */
export function installChiefCommands(app: App): void {
  if (installed) return;
  installed = true;
  currentTool = app.tool;
  app.editor.onToolChange(() => {
    currentTool = app.tool;
  });
  for (const apply of chromeAppliers) apply(app);
}
