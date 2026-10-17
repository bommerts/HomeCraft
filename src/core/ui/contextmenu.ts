// Contextual (right-click) menus (docs/UI-REFERENCE.md §4.4). On a selected
// object the menu holds the same entries as its Edit Toolbar, in the same
// order with their icons (families become submenus), under a Cut / Copy /
// Paste group. On empty plan or 3D space it offers the view actions; on a
// toolbar, the Toolbars list and Toolbar Configurations.
//
// Contract: openContextMenu(app, refs, screen, where) — used by the plan
// editor (right-click), the 3D view, the toolbars and (later) view tabs.

import * as THREE from 'three';
import type { App } from '../app';
import type { EntityRef } from '../drawing';
import { editToolChecked, editToolEnabled, editToolsFor, runEditTool, type EditTool, type EditView } from '../edit-tools';
import type { MeshMeta } from '../registry';
import { commands, tools } from '../registry';
import { hotkeyText } from './key-router';
import { getToolbar } from './toolbar-wiring';
import { iconFor } from './icons';

export type ContextWhere = 'plan' | '3d' | 'tab' | 'toolbar' | 'statusbar' | 'custom';

export interface MenuEntry {
  label?: string;
  /** Icon id (core/ui/icons) or SVG markup. */
  icon?: string;
  hotkey?: string;
  checked?: boolean;
  /** A radio choice (a dot instead of a check). */
  radio?: boolean;
  disabled?: boolean;
  separator?: boolean;
  /** A non-clickable caption. */
  header?: boolean;
  children?: MenuEntry[];
  /** Run this command (label, icon, hotkey, enabled and checked come from it unless given). */
  command?: string;
  /** Activate this tool. */
  tool?: string;
  run?: () => void;
  /** Status-bar text while hovered. */
  description?: string;
}

let openMenu: HTMLElement | null = null;
let restoreFocus: HTMLElement | null = null;

export function closeContextMenu(): void {
  if (!openMenu) return;
  openMenu.remove();
  openMenu = null;
  restoreFocus?.focus?.({ preventScroll: true });
  restoreFocus = null;
}

export function isContextMenuOpen(): boolean {
  return !!openMenu;
}

// ---------------------------------------------------------------- entry builders

function cmd(id: string, label?: string, icon?: string): MenuEntry {
  return { command: id, label, icon };
}

function fromEditTool(app: App, t: EditTool, refs: EntityRef[]): MenuEntry {
  if (t.children?.length)
    return { label: t.label, icon: t.icon ?? t.id, description: t.description, children: t.children.map((c) => fromEditTool(app, c, refs)), separator: false };
  return {
    label: t.label,
    icon: t.icon ?? t.id,
    hotkey: t.hotkey ?? hotkeyText(t.id),
    description: t.description,
    disabled: !editToolEnabled(app, t, refs),
    checked: editToolChecked(app, t, refs),
    run: () => runEditTool(app, t, refs),
  };
}

/** The same entries as the Edit Toolbar, under Cut / Copy / Paste. */
export function objectEntries(app: App, refs: EntityRef[], view: EditView): MenuEntry[] {
  const out: MenuEntry[] = [cmd('edit.cut'), cmd('edit.copy'), cmd('edit.paste'), { separator: true }];
  let lastOrder = -1;
  for (const t of editToolsFor(app, refs, view)) {
    const o = t.order ?? 300;
    // Separate Chief's groups: common tools, object-specific tools, the tail.
    const band = o < 200 ? 0 : o < 500 ? 1 : 2;
    if (lastOrder >= 0 && band !== lastOrder) out.push({ separator: true });
    else if (t.separator) out.push({ separator: true });
    lastOrder = band;
    out.push(fromEditTool(app, t, refs));
  }
  return out;
}

function planEntries(app: App): MenuEntry[] {
  return [
    cmd('edit.paste'),
    cmd('edit.pasteHold'),
    { separator: true },
    { tool: 'window-zoom', label: 'Zoom' },
    cmd('window.undoZoom'),
    cmd('view.fit', 'Fill Window'),
    cmd('window.fillBuilding'),
    { tool: 'window-pan', label: 'Pan Window' },
    { separator: true },
    cmd('edit.selectAll'),
    { separator: true },
    { label: 'Edit Active View…', icon: 'view.plan', disabled: true, description: 'Not available yet.' },
    { label: 'Display Options…', icon: 'panel.layers', run: () => app.ui.showPanel('layers') },
    cmd('edit.defaults', 'Default Settings…'),
  ];
}

function view3dEntries(app: App): MenuEntry[] {
  const techniques = commands.all().filter((c) => c.id.startsWith('rendering.technique.'));
  return [
    cmd('view.frame3d', 'Fill Window'),
    { separator: true },
    cmd('view3d.orbit'),
    cmd('view3d.pan'),
    cmd('view3d.dolly'),
    { separator: true },
    ...(techniques.length ? [{ label: 'Rendering Techniques', icon: 'rendering.technique.standard', children: techniques.map((c) => cmd(c.id)) }] : []),
    { separator: true },
    { label: 'Edit Active View…', icon: 'camera', disabled: true, description: 'Not available yet.' },
    { label: 'Display Options…', icon: 'panel.layers', run: () => app.ui.showPanel('layers') },
  ];
}

function tabEntries(): MenuEntry[] {
  return [cmd('view.split', 'Tile Vertically'), { separator: true }, cmd('view.plan', 'Floor Plan'), cmd('view.3d', 'Perspective Full Overview')];
}

/** Resolve a command/tool entry into display values. */
function resolve(app: App, e: MenuEntry): MenuEntry {
  if (e.command) {
    const c = commands.get(e.command);
    if (!c) return { ...e, label: e.label ?? e.command, disabled: true };
    let enabled = true;
    let checked = false;
    try {
      enabled = c.enabled ? c.enabled(app) : true;
      checked = c.checked ? c.checked(app) : false;
    } catch {
      enabled = false;
    }
    return {
      ...e,
      label: e.label ?? c.label,
      icon: e.icon ?? e.command,
      hotkey: e.hotkey ?? hotkeyText(e.command),
      description: e.description ?? (c as { description?: string }).description,
      disabled: e.disabled ?? !enabled,
      checked: e.checked ?? checked,
      run: e.run ?? (() => app.runCommand(e.command!)),
    };
  }
  if (e.tool) {
    const t = tools.get(e.tool);
    if (!t) return { ...e, disabled: true };
    return {
      ...e,
      label: e.label ?? t.label,
      icon: e.icon ?? e.tool,
      hotkey: e.hotkey ?? hotkeyText(e.tool),
      checked: e.checked ?? app.tool === e.tool,
      run: e.run ?? (() => app.setTool(e.tool!)),
    };
  }
  return e;
}

// ---------------------------------------------------------------- rendering

function renderMenu(app: App, entries: MenuEntry[], x: number, y: number, sub = false): HTMLElement {
  const menu = document.createElement('div');
  menu.className = 'ctx-menu' + (sub ? ' sub' : '');
  menu.setAttribute('role', 'menu');
  const list = entries.map((e) => resolve(app, e));
  // Collapse leading, trailing and doubled separators.
  const clean: MenuEntry[] = [];
  for (const e of list) {
    if (e.separator && (!clean.length || clean[clean.length - 1].separator)) continue;
    clean.push(e);
  }
  while (clean.length && clean[clean.length - 1].separator) clean.pop();
  for (const e of clean) {
    if (e.separator) {
      menu.append(Object.assign(document.createElement('div'), { className: 'ctx-sep' }));
      continue;
    }
    if (e.header) {
      menu.append(Object.assign(document.createElement('div'), { className: 'ctx-header', textContent: e.label ?? '' }));
      continue;
    }
    const item = document.createElement('button');
    item.type = 'button';
    item.className = 'ctx-item';
    item.setAttribute('role', e.radio ? 'menuitemradio' : e.checked !== undefined ? 'menuitemcheckbox' : 'menuitem');
    if (e.checked) item.classList.add('checked');
    if (e.radio) item.classList.add('radio');
    item.disabled = !!e.disabled;
    const icon = document.createElement('span');
    icon.className = 'ctx-icon';
    if (e.icon) icon.innerHTML = e.icon.trim().startsWith('<') ? e.icon : iconFor(e.icon, e.label);
    else if (e.checked) icon.textContent = e.radio ? '●' : '✓';
    const lbl = document.createElement('span');
    lbl.className = 'ctx-label';
    lbl.textContent = e.label ?? '';
    const key = document.createElement('span');
    key.className = 'ctx-key';
    key.textContent = e.children ? '' : e.hotkey ?? '';
    const arrow = document.createElement('span');
    arrow.className = 'ctx-arrow';
    arrow.textContent = e.children ? '▸' : '';
    item.append(icon, lbl, key, arrow);
    if (e.children?.length) {
      item.setAttribute('aria-haspopup', 'menu');
      const openSub = (): void => {
        menu.querySelectorAll(':scope > .ctx-menu').forEach((m) => m.remove());
        menu.querySelectorAll(':scope > .ctx-item.sub-open').forEach((m) => m.classList.remove('sub-open'));
        item.classList.add('sub-open');
        const ir = item.getBoundingClientRect();
        const s = renderMenu(app, e.children!, 0, 0, true);
        menu.append(s);
        const sr = s.getBoundingClientRect();
        const mr = menu.getBoundingClientRect();
        let left = ir.right - 2;
        if (left + sr.width > window.innerWidth - 2) left = ir.left - sr.width + 2;
        const top = Math.min(ir.top - 4, window.innerHeight - sr.height - 2);
        s.style.left = `${left - mr.left}px`;
        s.style.top = `${top - mr.top}px`;
      };
      item.addEventListener('pointerenter', openSub);
      item.addEventListener('click', openSub);
      item.addEventListener('keydown', (ev) => {
        if (ev.key === 'ArrowRight') {
          ev.preventDefault();
          openSub();
          (menu.querySelector(':scope > .ctx-menu .ctx-item:not(:disabled)') as HTMLElement | null)?.focus();
        }
      });
    } else {
      item.addEventListener('pointerenter', () => {
        menu.querySelectorAll(':scope > .ctx-menu').forEach((m) => m.remove());
        menu.querySelectorAll(':scope > .ctx-item.sub-open').forEach((m) => m.classList.remove('sub-open'));
      });
      item.addEventListener('click', () => {
        closeContextMenu();
        try {
          e.run?.();
        } catch (err) {
          console.error(err);
        }
        app.ui.refreshPanels();
      });
    }
    if (e.description) {
      item.addEventListener('pointerenter', () => statusText(`${e.label}: ${e.description}`));
      item.addEventListener('pointerleave', () => statusText(null));
    }
    menu.append(item);
  }
  menu.addEventListener('keydown', (ev) => {
    const items = [...menu.querySelectorAll<HTMLButtonElement>(':scope > .ctx-item:not(:disabled)')];
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
      ev.preventDefault();
      ev.stopPropagation();
      items[(i + (ev.key === 'ArrowDown' ? 1 : items.length - 1) + items.length) % items.length]?.focus();
    } else if (ev.key === 'ArrowLeft' && sub) {
      ev.preventDefault();
      ev.stopPropagation();
      const owner = menu.parentElement?.querySelector<HTMLElement>(':scope > .ctx-item.sub-open');
      menu.remove();
      owner?.focus();
    } else if (ev.key === 'Escape') {
      ev.preventDefault();
      ev.stopPropagation();
      closeContextMenu();
    }
  });
  if (!sub) {
    menu.style.left = `${x}px`;
    menu.style.top = `${y}px`;
  }
  return menu;
}

let statusSink: ((text: string | null) => void) | null = null;
/** Where hovered entries write their description (set by the status bar). */
export function setContextStatusSink(fn: (text: string | null) => void): void {
  statusSink = fn;
}
function statusText(t: string | null): void {
  statusSink?.(t);
}

/**
 * Open a contextual menu at a screen point (client coordinates). `refs`
 * non-empty: the object menu for that selection; otherwise the menu for
 * `where` ('plan', '3d', 'toolbar', 'tab'), or `entries` for 'custom'.
 */
export function openContextMenu(app: App, refs: EntityRef[] | null, screen: { x: number; y: number }, where: ContextWhere, entries?: MenuEntry[]): void {
  closeContextMenu();
  let list: MenuEntry[];
  if (entries) list = entries;
  else if (refs?.length) list = objectEntries(app, refs, where === '3d' ? '3d' : 'plan');
  else if (where === 'plan') list = planEntries(app);
  else if (where === '3d') list = view3dEntries(app);
  else if (where === 'toolbar') list = getToolbar()?.contextEntries() ?? [];
  else if (where === 'tab') list = tabEntries();
  else list = [];
  if (!list.length) return;
  restoreFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  const menu = renderMenu(app, list, screen.x, screen.y);
  document.body.append(menu);
  // Keep it on screen.
  const r = menu.getBoundingClientRect();
  if (r.right > window.innerWidth - 2) menu.style.left = `${Math.max(2, screen.x - r.width)}px`;
  if (r.bottom > window.innerHeight - 2) menu.style.top = `${Math.max(2, window.innerHeight - r.height - 2)}px`;
  openMenu = menu;
  (menu.querySelector('.ctx-item:not(:disabled)') as HTMLElement | null)?.focus({ preventScroll: true });
}

// ---------------------------------------------------------------- plan and 3D wiring

/** A right-click in the plan (from PlanEditor.onContextClick): select what is under the pointer, then open the menu. */
export function planContextClick(app: App, screenClient: { x: number; y: number }, hit: EntityRef | null): void {
  let refs: EntityRef[] = [];
  let already = false;
  if (hit) {
    already = app.selection.some((r) => r.type === hit.type && r.id === hit.id);
    // Chief: a right-click selects the object whatever tool is active, and the tool stays active.
    if (!already) app.select(hit);
    refs = app.selection;
  }
  if (!menuAllowed(app, !hit || already)) return;
  openContextMenu(app, refs.length ? refs : null, screenClient, 'plan');
}

/**
 * Preferences > Appearance > Contextual Menus: shown (default), Click Twice
 * to Display (the first right-click on an object only selects it), or off.
 */
function menuAllowed(app: App, secondClick: boolean): boolean {
  const mode = app.prefs?.get('contextMenus');
  if (mode === 'off') return false;
  if (mode === 'twice') return secondClick;
  return true;
}

function isShown(o: THREE.Object3D | null): boolean {
  for (let n: THREE.Object3D | null = o; n; n = n.parent) if (!n.visible) return false;
  return true;
}

/** The entity under a point of the 3D view, if any. */
export function pick3dRef(app: App, clientX: number, clientY: number): EntityRef | null {
  const v = app.view3d;
  const el = v.renderer.domElement;
  const rect = el.getBoundingClientRect();
  const ndc = new THREE.Vector2(((clientX - rect.left) / rect.width) * 2 - 1, -((clientY - rect.top) / rect.height) * 2 + 1);
  const ray = new THREE.Raycaster();
  ray.setFromCamera(ndc, v.camera);
  const hits = ray.intersectObject(v.root, true).filter((h) => isShown(h.object) && (h.object as THREE.Mesh).isMesh);
  for (const h of hits) {
    const meta = h.object.userData as MeshMeta;
    if (meta?.ref) return meta.ref;
  }
  return null;
}

/** Right-click (without dragging) in the 3D view: select + contextual menu. */
export function install3dContextMenu(app: App): void {
  const el = app.view3d.renderer.domElement;
  let down: { x: number; y: number } | null = null;
  el.addEventListener('pointerdown', (e) => {
    down = e.button === 2 ? { x: e.clientX, y: e.clientY } : null;
  });
  el.addEventListener('pointerup', (e) => {
    const d = down;
    down = null;
    // Every 3D view (overview, camera, walk, elevation): not while the walker holds the pointer.
    if (!d || e.button !== 2 || document.pointerLockElement) return;
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 4) return;
    const ref = pick3dRef(app, e.clientX, e.clientY);
    const already = !!ref && app.selection.some((r) => r.type === ref.type && r.id === ref.id);
    if (ref && !already) app.select(ref);
    if (!menuAllowed(app, !ref || already)) return;
    openContextMenu(app, ref ? app.selection : null, { x: e.clientX, y: e.clientY }, '3d');
  });
  el.addEventListener('contextmenu', (e) => e.preventDefault());
}

/** Close menus on outside clicks, window blur and resize. */
export function installContextMenuDismiss(): void {
  document.addEventListener(
    'pointerdown',
    (e) => {
      if (openMenu && !openMenu.contains(e.target as Node)) closeContextMenu();
    },
    true,
  );
  window.addEventListener('blur', () => closeContextMenu());
  window.addEventListener('resize', () => closeContextMenu());
  window.addEventListener(
    'keydown',
    (e) => {
      if (openMenu && e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        closeContextMenu();
      }
    },
    true,
  );
}
