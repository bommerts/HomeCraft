// Chief Architect commands and tools we did not have yet (docs/CHIEF-UI.md
// §2 and §3.2 "MISSING (cheap)"): Zoom, Zoom In/Out, Undo Zoom, Fill Window
// variants, Pan Window, Refresh Display, Rebuild 3D, View toggles for the
// status bar and toolbars, Send to Layout, View File Information, Capture
// View, Object/Angle/Grid Snaps, the 3D Mouse-Orbit/Pan/Dolly modes, Tool
// Search, Open Object and Paste Hold Position, and the hotkey-only General
// Wall Defaults, Foundation Defaults, Start Camera Spin and Break Wall. They
// register like any feature's commands, so the menu and toolbar tables place
// them by id.
//
// Merged from the menus branch (Agent A) and the toolbars branch (Agent B),
// keeping one id per item: tools `window-zoom` / `window-pan`,
// `view.refresh` and `layout.sendToLayout`.

import * as THREE from 'three';
import type { App } from '../app';
import { primBounds, type EntityRef, type Prim } from '../drawing';
import { scale, sub, type Vec2 } from '../geometry';
import { breakPoint, wallClicked } from '../edit-tools-builtin';
import { splitWall, type Wall } from '../model';
import { commands, defaultsSections, entityTypes, registerCommand, registerTool, type SnapOptions, type SnapResult } from '../registry';
import { activeViewType } from './chief-toolbars';
import { openDefaultsSection } from './defaults-dialog';
import { ICONS } from './icons';

// ---------------------------------------------------------------- focus tracking

/** The pane the user last worked in while plan and 3D are tiled (toolbars follow it, like Chief's active window). */
let focusedPane: 'plan' | '3d' = 'plan';
const focusListeners: (() => void)[] = [];
export function focusedView(): 'plan' | '3d' {
  return focusedPane;
}
export function onFocusedViewChange(fn: () => void): void {
  focusListeners.push(fn);
}
function setFocused(p: 'plan' | '3d'): void {
  if (p === focusedPane) return;
  focusedPane = p;
  for (const fn of focusListeners) fn();
}

const viewType = (app: App): ReturnType<typeof activeViewType> => activeViewType(app, focusedPane);
const in3d = (app: App): boolean => viewType(app) === '3d';
const planShowing = (app: App): boolean => app.layout === 'plan' || app.layout === 'split';

// ---------------------------------------------------------------- zoom history (Undo Zoom)

interface ZoomState {
  zoom: number;
  origin: Vec2;
}
const zoomHistory: ZoomState[] = [];

function pushZoom(app: App): void {
  const e = app.editor;
  const last = zoomHistory[zoomHistory.length - 1];
  if (last && last.zoom === e.zoom && last.origin.x === e.origin.x && last.origin.y === e.origin.y) return;
  zoomHistory.push({ zoom: e.zoom, origin: { ...e.origin } });
  if (zoomHistory.length > 50) zoomHistory.shift();
}

function zoomPlanAbout(app: App, factor: number, screen?: Vec2): void {
  const e = app.editor;
  pushZoom(app);
  const c = screen ?? { x: e.canvas.clientWidth / 2, y: e.canvas.clientHeight / 2 };
  const before = e.screenToPlan(c.x, c.y);
  e.zoom = Math.max(0.05, Math.min(12, e.zoom * factor));
  e.origin = { x: before.x - c.x / e.zoom, y: before.y - c.y / e.zoom };
  e.requestDraw();
}

function zoom3d(app: App, factor: number): void {
  const v = app.view3d;
  const cam = v.camera as THREE.PerspectiveCamera | THREE.OrthographicCamera;
  if ((cam as THREE.OrthographicCamera).isOrthographicCamera) {
    cam.zoom = Math.max(0.05, cam.zoom * factor);
    cam.updateProjectionMatrix();
  } else {
    const target = v.orbit.target;
    const offset = cam.position.clone().sub(target).multiplyScalar(1 / factor);
    cam.position.copy(target.clone().add(offset));
    v.orbit.update();
  }
  v.renderNow?.();
}

/** Zoom the plan so a plan-space rectangle fills the view (with a margin). */
function zoomToBounds(app: App, b: { minX: number; minY: number; maxX: number; maxY: number }, pad = 48): void {
  const e = app.editor;
  const w = e.canvas.clientWidth;
  const h = e.canvas.clientHeight;
  if (!w || !h) return;
  pushZoom(app);
  const bw = Math.max(b.maxX - b.minX, 24);
  const bh = Math.max(b.maxY - b.minY, 24);
  e.zoom = Math.max(0.05, Math.min(10, Math.min((w - pad * 2) / bw, (h - pad * 2) / bh)));
  e.origin = { x: (b.minX + b.maxX) / 2 - w / 2 / e.zoom, y: (b.minY + b.maxY) / 2 - h / 2 / e.zoom };
  e.requestDraw();
}

/** Fit the plan view to the walls only (Fill Window Building Only). */
function fillBuilding(app: App): void {
  const walls = app.store.wallsOn(app.levelId);
  const e = app.editor;
  const w = e.canvas.clientWidth;
  const h = e.canvas.clientHeight;
  const b = primBounds(walls.map((wl) => ({ k: 'poly', pts: [wl.a, wl.b], layer: 'walls' }) as Prim));
  if (!b || !w || !h) return e.fitToPlan();
  pushZoom(app);
  const pad = 40;
  e.zoom = Math.max(0.05, Math.min(10, Math.min((w - pad * 2) / Math.max(b.maxX - b.minX, 60), (h - pad * 2) / Math.max(b.maxY - b.minY, 60))));
  e.origin = { x: (b.minX + b.maxX) / 2 - w / 2 / e.zoom, y: (b.minY + b.maxY) / 2 - h / 2 / e.zoom };
  e.requestDraw();
}

// ---------------------------------------------------------------- snaps

type SnapKind = 'snapObjects' | 'snapAngles' | 'snapGrid';
export function snapOn(app: App, k: SnapKind): boolean {
  return app.prefs.get(k) !== false;
}
function toggleSnap(app: App, k: SnapKind, label: string): void {
  const on = !snapOn(app, k);
  app.prefs.set(k, on);
  app.ui.toast(`${label} ${on ? 'on' : 'off'}`);
}

/** Wrap the editor's snapping once so the three snap toggles apply to every tool. */
export function installSnapToggles(app: App): void {
  const ed = app.editor as unknown as { snap(p: Vec2, o?: SnapOptions): SnapResult; __chiefSnaps?: boolean };
  if (ed.__chiefSnaps) return;
  ed.__chiefSnaps = true;
  const orig = ed.snap.bind(app.editor);
  ed.snap = (p: Vec2, opts: SnapOptions = {}): SnapResult => {
    const o: SnapOptions = { ...opts };
    if (!snapOn(app, 'snapObjects')) {
      o.joints = false;
      o.points = false;
      o.walls = false;
    }
    if (!snapOn(app, 'snapAngles')) o.free = true;
    if (!snapOn(app, 'snapGrid') && o.grid === undefined) o.grid = 1 / 16;
    return orig(p, o);
  };
}

// ---------------------------------------------------------------- 3D mouse modes

export type Mouse3dMode = 'orbit' | 'pan' | 'dolly';
let mouse3d: Mouse3dMode = 'orbit';

/** Chief: left-drag does the active Mouse-Orbit/Pan/Dolly mode, middle-drag pans, the wheel zooms, right-click opens the contextual menu. */
export function applyMouse3d(app: App, mode: Mouse3dMode = mouse3d): void {
  mouse3d = mode;
  const orbit = app.view3d?.orbit as unknown as { mouseButtons: Record<string, number | null> } | undefined;
  if (!orbit) return;
  const left = mode === 'pan' ? THREE.MOUSE.PAN : mode === 'dolly' ? THREE.MOUSE.DOLLY : THREE.MOUSE.ROTATE;
  orbit.mouseButtons = { LEFT: left, MIDDLE: THREE.MOUSE.PAN, RIGHT: null };
}

// ---------------------------------------------------------------- registration

const WINDOW = 'Window';

registerCommand({
  id: 'window.zoomIn',
  label: 'Zoom In',
  menu: WINDOW,
  order: 61,
  description: 'Zoom in on the center of the active view (also the mouse wheel).',
  run: (app) => (in3d(app) ? zoom3d(app, 1.6) : zoomPlanAbout(app, 2)),
});
registerCommand({
  id: 'window.zoomOut',
  label: 'Zoom Out',
  menu: WINDOW,
  order: 62,
  description: 'Zoom out from the center of the active view.',
  run: (app) => (in3d(app) ? zoom3d(app, 1 / 1.6) : zoomPlanAbout(app, 0.5)),
});
registerCommand({
  id: 'window.undoZoom',
  label: 'Undo Zoom',
  menu: WINDOW,
  order: 63,
  description: 'Return the plan view to the previous zoom and position.',
  enabled: () => zoomHistory.length > 0,
  run: (app) => {
    const s = zoomHistory.pop();
    if (!s) return;
    app.editor.zoom = s.zoom;
    app.editor.origin = { ...s.origin };
    app.editor.requestDraw();
  },
});
registerCommand({
  id: 'window.fillBuilding',
  label: 'Fill Window Building Only',
  menu: WINDOW,
  order: 65,
  description: 'Zoom so the building (the walls) fills the view, ignoring terrain and annotation.',
  run: (app) => (in3d(app) ? app.view3d.frameHouse() : fillBuilding(app)),
});
registerCommand({
  id: 'layout.sendToLayout',
  label: 'Send to Layout',
  menu: 'File',
  order: 75,
  description: 'Send the active plan or 3D view to the layout as a view.',
  enabled: (app) => !!commands.get(in3d(app) ? 'layout.add3d' : 'layout.addPlan'),
  run: (app) => app.runCommand(in3d(app) ? 'layout.add3d' : 'layout.addPlan'),
});
registerCommand({
  id: 'tools.objectSnaps',
  label: 'Object Snaps',
  menu: 'Tools/Snap Settings',
  order: 10,
  description: 'Snap to wall ends, wall surfaces and object points while drawing and editing.',
  checked: (app) => snapOn(app, 'snapObjects'),
  run: (app) => toggleSnap(app, 'snapObjects', 'Object Snaps'),
});
registerCommand({
  id: 'tools.angleSnaps',
  label: 'Angle Snaps',
  menu: 'Tools/Snap Settings',
  order: 11,
  description: 'Restrict drawing angles to 15° increments.',
  checked: (app) => snapOn(app, 'snapAngles'),
  run: (app) => toggleSnap(app, 'snapAngles', 'Angle Snaps'),
});
registerCommand({
  id: 'tools.gridSnaps',
  label: 'Grid Snaps',
  menu: 'Tools/Snap Settings',
  order: 12,
  description: 'Snap points to the snap grid (Preferences > Units and Drawing).',
  checked: (app) => snapOn(app, 'snapGrid'),
  run: (app) => toggleSnap(app, 'snapGrid', 'Grid Snaps'),
});
registerCommand({
  id: 'tools.toolSearch',
  label: 'Tool Search',
  menu: 'Tools',
  order: 1,
  description: 'Find any tool or command by name or description.',
  run: () => {
    const f = document.querySelector<HTMLInputElement>('.tool-search input');
    f?.focus();
    f?.select();
  },
});
// edit.openObject (Open Object, Ctrl+E) is registered by the dialogs branch in ./spec-dialog.
registerCommand({
  id: 'edit.pasteHold',
  label: 'Paste Hold Position',
  menu: 'Edit',
  order: 12.5,
  description: 'Paste the clipboard at the position it was copied from.',
  enabled: (app) => app.editor.canPaste && planShowing(app),
  run: (app) => {
    // A paste count of -1 makes the next paste land at offset 0 (see PlanEditor.cut).
    (app.editor as unknown as { pasteCount: number }).pasteCount = -1;
    app.editor.paste();
  },
});
registerCommand({
  id: 'help.launch',
  label: 'Launch Help',
  menu: 'Help',
  order: 0,
  key: 'F1',
  description: 'How the program window works, with a link to the hotkey list.',
  run: async (app) => {
    const res = await app.ui.dialog({
      title: 'Open 3D House Designer Help',
      width: '520px',
      body:
        'The window works like Chief Architect: menus and two toolbar rows at the top (parent buttons open their child tools in the Child Tool Palette, or in a drop-down list), view tabs in the middle, side windows (Library Browser, Project Browser, Active Layer Display Options) at the sides, and the Edit Toolbar and status bar at the bottom.\n\n' +
        'Select an object to see its Edit Toolbar; double-click it (or Ctrl+E) to open its Specification dialog. Double-click a toolbar button for its defaults. Esc cancels, or goes back to the previous tool. Tool Search (top right) finds any tool or command by name.',
      buttons: [
        { id: 'keys', label: 'Create Hotkey List' },
        { id: 'ok', label: 'OK', primary: true },
      ],
    });
    if (res === 'keys' && commands.get('help.keys')) app.runCommand('help.keys');
  },
});
registerCommand({
  id: 'edit.copyPasteInPlace',
  label: 'Copy and Paste in Place',
  menu: 'Edit',
  order: 11.5,
  description: 'Make a copy of the selection at the same location and leave the copy selected (not for walls, railings or fencing).',
  enabled: (app) =>
    planShowing(app) &&
    app.selection.length > 0 &&
    !app.selection.some((r) => r.type === 'wall' || /fenc|railing/i.test(r.type)) &&
    app.selection.some((r) => !!entityTypes.get(r.type)?.copy && !!entityTypes.get(r.type)?.paste),
  run: (app) => {
    if (!app.editor.copySelection()) return;
    (app.editor as unknown as { pasteCount: number }).pasteCount = -1;
    app.editor.paste();
  },
});
for (const [mode, label, desc] of [
  ['orbit', 'Mouse-Orbit Camera', 'Left-drag orbits the camera around the model.'],
  ['pan', 'Mouse-Pan Camera', 'Left-drag moves the camera without turning it.'],
  ['dolly', 'Mouse-Dolly Camera', 'Drag up and down to move the camera forward and back.'],
] as [Mouse3dMode, string, string][]) {
  registerCommand({
    id: `view3d.${mode}`,
    label,
    menu: '3D/Move Camera With Mouse',
    order: 10,
    description: desc,
    checked: () => mouse3d === mode,
    run: (app) => applyMouse3d(app, mode),
  });
}

// ---------------------------------------------------------------- Zoom and Pan Window tools

let zoomRect: { a: Vec2; b: Vec2 } | null = null;
let prevTool = 'select';

registerTool({
  id: 'window-zoom',
  label: 'Zoom',
  menu: WINDOW,
  order: 60,
  cursor: 'zoom-in',
  description: 'Drag a rectangle around the area to zoom in on; click to zoom in about a point.',
  hint: () => 'Drag a rectangle to zoom into it, or click to zoom in. Esc returns to the previous tool.',
  activate: (app) => {
    prevTool = app.tool === 'window-zoom' || app.tool === 'window-pan' ? prevTool : app.tool;
    zoomRect = null;
  },
  deactivate: () => (zoomRect = null),
  pointerDown: (_app, e) => {
    if (e.button !== 0) return;
    zoomRect = { a: e.p, b: e.p };
  },
  pointerMove: (_app, e) => {
    if (zoomRect) zoomRect.b = e.p;
  },
  pointerUp: (app, e) => {
    const zr = zoomRect;
    zoomRect = null;
    if (!zr) return;
    const ed = app.editor;
    const sa = ed.planToScreen(zr.a);
    const sb = ed.planToScreen(e.p);
    if (Math.abs(sa.x - sb.x) < 6 || Math.abs(sa.y - sb.y) < 6) zoomPlanAbout(app, 2, sb);
    else {
      pushZoom(app);
      const w = ed.canvas.clientWidth;
      const h = ed.canvas.clientHeight;
      const minX = Math.min(zr.a.x, e.p.x);
      const minY = Math.min(zr.a.y, e.p.y);
      const bw = Math.abs(zr.a.x - e.p.x);
      const bh = Math.abs(zr.a.y - e.p.y);
      ed.zoom = Math.max(0.05, Math.min(12, Math.min(w / bw, h / bh)));
      ed.origin = { x: minX + bw / 2 - w / 2 / ed.zoom, y: minY + bh / 2 - h / 2 / ed.zoom };
      ed.requestDraw();
    }
    app.setTool(prevTool);
  },
  overlay: (_app, d) => {
    if (!zoomRect) return;
    const { a, b } = zoomRect;
    d.with({ layer: 'overlay' }, () =>
      d.poly(
        [a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }],
        { closed: true, stroke: { color: '#d8392b', width: 1, dash: [4, 3] } },
      ),
    );
  },
});

let panStart: { screen: Vec2; origin: Vec2 } | null = null;
registerTool({
  id: 'window-pan',
  label: 'Pan Window',
  menu: WINDOW,
  order: 66,
  cursor: 'grab',
  description: 'Drag to move the view. Middle-drag pans with any tool.',
  hint: () => 'Drag to pan the view. Middle-drag pans with any tool; Space returns to Select Objects.',
  pointerDown: (app, e) => {
    if (e.button !== 0) return;
    panStart = { screen: e.screen, origin: { ...app.editor.origin } };
    app.editor.canvas.style.cursor = 'grabbing';
  },
  pointerMove: (app, e) => {
    if (!panStart) return;
    const d = scale(sub(e.screen, panStart.screen), 1 / app.editor.zoom);
    app.editor.origin = sub(panStart.origin, d);
    app.editor.requestDraw();
  },
  pointerUp: (app) => {
    if (panStart) pushZoom(app);
    panStart = null;
    app.editor.canvas.style.cursor = 'grab';
  },
  deactivate: () => (panStart = null),
});


// ---------------------------------------------------------------- Fill Window variants

registerCommand({
  id: 'window.fillWindow',
  label: 'Fill Window',
  menu: 'Window',
  run: (app) => {
    // Chief fills the active window: in a layout, its page (never the plan behind it).
    if (viewType(app) === 'layout' && commands.get('layout.fitSheet')) return app.runCommand('layout.fitSheet');
    if (in3d(app)) {
      if (commands.get('view.frame3d')) app.runCommand('view.frame3d');
      else app.view3d.frameHouse();
      return;
    }
    if (commands.get('view.fit')) app.runCommand('view.fit');
    else app.editor.fitToPlan();
  },
});

const refKey = (r: EntityRef): string => `${r.type}:${r.id}`;

registerCommand({
  id: 'window.fillSelected',
  label: 'Fill Window Selected Objects',
  menu: 'Window',
  enabled: (app) => !in3d(app) && planShowing(app) && app.selection.length > 0,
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
  description: 'Redraw the plan and rebuild the 3D model.',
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
    if (in3d(app)) {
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
// Hotkey-only commands (docs/CHIEF-UI.md §5.1): X18 runs these from its default
// hotkeys or a toolbar button the user adds; they have no menu item.

// They share the icons of the closest buttons (as icons/index.ts does for the Edit Toolbar click modes).
ICONS['defaults.generalWall'] = ICONS['edit.defaults'];
ICONS['defaults.foundation'] = ICONS['foundation.build'];
ICONS['edit-break-wall'] = ICONS['edit.addBreak'];

registerCommand({
  id: 'defaults.generalWall',
  label: 'General Wall Defaults…',
  menu: 'Edit/Default Settings',
  description: 'Defaults for the behaviour and display of every wall, railing and fence (Alt+Q).',
  enabled: () => !!defaultsSections.get('walls'),
  run: (app) => openDefaultsSection('walls', app),
});
registerCommand({
  id: 'defaults.foundation',
  label: 'Foundation Defaults…',
  menu: 'Edit/Default Settings',
  description: 'Defaults for automatically built foundations and new foundation walls.',
  enabled: () => !!defaultsSections.get('foundation'),
  run: (app) => openDefaultsSection('foundation', app),
});

/** The 3D navigation's orbit "throw" (radians per second): Start Camera Spin sets it, a click in the view or Esc stops it. */
interface Spinner {
  spin: number;
  readonly active: boolean;
}
const spinner = (app: App): Spinner | null => (app.view3d as unknown as { nav?: Spinner } | undefined)?.nav ?? null;

registerCommand({
  id: 'view3d.spin',
  label: 'Start Camera Spin',
  menu: '3D',
  description: 'Spin the camera around its focal point until Esc is pressed (camera views and overviews).',
  enabled: (app) => !!spinner(app)?.active && ['camera', 'overview'].includes(app.views?.active.kind ?? ''),
  run: (app) => {
    const s = spinner(app);
    if (s) s.spin = 0.5;
    app.view3d.requestRender();
  },
});

// Chief's legacy Wall Break tool [M Wall_Tools]: the Add Break edit tool without
// a selection, staying active so several walls can be broken in a row (Ctrl+B).
registerTool({
  id: 'edit-break-wall',
  label: 'Break Wall',
  cursor: 'crosshair',
  description: 'Click walls to break them into separate segments; the tool stays active.',
  hint: () => 'Click a wall where it should break. Esc returns to the previous tool.',
  pointerDown: (app, e) => {
    if (e.button !== 0) return;
    const hit = wallNear(app, e.p);
    if (!hit) return;
    const at = breakPoint(app, e, hit.wall, hit.point);
    let ok = false;
    app.store.commit((d) => {
      const w = d.walls.find((x) => x.id === hit.wall.id);
      if (w) ok = !!splitWall(d, w, at);
    }, 'Break Wall');
    if (!ok) app.ui.toast('Too close to the end of the wall to break it.');
  },
});

/**
 * The wall a click at a plan point breaks, of those Select Objects could pick
 * there (within the Snap Distance, never one on a locked or hidden layer):
 * the one whose body holds the point before a wall merely ending there (see
 * wallClicked), and the nearest point on it.
 */
function wallNear(app: App, p: Vec2): { wall: Wall; point: Vec2 } | null {
  const walls = app.editor
    .pickAllAt(p)
    .filter((r) => r.type === 'wall')
    .map((r) => app.store.wall(r.id))
    .filter((w): w is Wall => !!w && w.levelId === app.levelId);
  return wallClicked(app, p, walls);
}

let installed = false;

/** Wire focus tracking, the Undo Zoom history for wheel zooms, the 3D mouse map and the saved View toggles. */
export function installChiefCommands(app: App): void {
  if (installed) return;
  installed = true;
  for (const apply of chromeAppliers) apply(app);
  installSnapToggles(app);
  applyMouse3d(app);
  const plan = app.editor.canvas;
  plan.addEventListener('pointerdown', () => setFocused('plan'), true);
  let wheelT = 0;
  plan.addEventListener(
    'wheel',
    () => {
      // One history entry per burst of wheel steps.
      if (performance.now() - wheelT > 600) pushZoom(app);
      wheelT = performance.now();
    },
    { capture: true, passive: true },
  );
  app.view3d.renderer.domElement.addEventListener('pointerdown', () => setFocused('3d'), true);
  // Esc stops a spinning 3D view (Start Camera Spin, or an orbit throw) before it does anything else.
  window.addEventListener(
    'keydown',
    (e) => {
      const s = spinner(app);
      if (e.key !== 'Escape' || !s?.spin) return;
      s.spin = 0;
      e.preventDefault();
      e.stopPropagation();
    },
    true,
  );
  // Fit (F6 / Fill Window) is undoable too.
  const fit = app.editor.fitToPlan.bind(app.editor);
  app.editor.fitToPlan = () => {
    if (app.editor.canvas.clientWidth) pushZoom(app);
    fit();
  };
}

