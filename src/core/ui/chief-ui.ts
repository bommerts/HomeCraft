// One-time wiring of the Chief Architect toolbar area: the extra commands
// and snaps, the hotkeys, the Edit Toolbar, the status bar and the
// contextual menus in the plan and 3D views. Called by the Toolbar when the
// shell builds it (the editor and the 3D view exist by then).

import type { App } from '../app';
import { installEditTools } from '../edit-tools-builtin';
import { installChiefCommands } from './chief-commands';
import { installChiefHotkeys } from './chief-hotkeys';
import { install3dContextMenu, installContextMenuDismiss, planContextClick } from './contextmenu';
import { EditToolbar } from './edittoolbar';
import { StatusBar } from './statusbar';
import type { Toolbar } from './toolbar';

let installed: App | null = null;
let statusBar: StatusBar | null = null;
let editToolbar: EditToolbar | null = null;
let toolbar: Toolbar | null = null;

export function getToolbar(): Toolbar | null {
  return toolbar;
}

export function setToolbar(t: Toolbar): void {
  toolbar = t;
}

export function getStatusBar(): StatusBar | null {
  return statusBar;
}

/**
 * Hover help in the status bar's Active Status field (null restores the tool
 * hint). `source` is the hovered element: the help goes once the pointer
 * moves off it, even when it was removed without a pointerleave.
 */
export function statusHelp(text: string | null, source?: Element): void {
  statusBar?.setHelp(text, source);
}

/** Set a status bar field by name ('floor', 'layer', 'coords', 'size', 'render', 'group'...). */
export function setStatusField(name: string, text: string): void {
  statusBar?.setField(name, text);
}

export function installChiefUi(app: App): void {
  if (installed === app) return;
  installed = app;
  installChiefCommands(app);
  installChiefHotkeys(app);
  installEditTools(app);
  installContextMenuDismiss();
  statusBar = new StatusBar(app);
  editToolbar = new EditToolbar(app);
  app.editor.onContextClick = (_e, client, hit, busy) => {
    if (!busy) planContextClick(app, client, hit);
  };
  install3dContextMenu(app);
  // Expose the status-field contract on the UI object (app.ui.setStatusField).
  (app.ui as unknown as { setStatusField?: typeof setStatusField }).setStatusField = setStatusField;
  // Debug handle (dev builds), next to window.__app.
  if (import.meta.env?.DEV) Object.assign(window, { __chiefUi: { statusBar, editToolbar, getToolbar } });
}
