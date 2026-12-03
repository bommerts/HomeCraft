// Docked side windows [M p.17, p.128]. Every registered side panel is a side
// window: docked left or right, several at one edge sharing a window as tabs
// (tabs along the bottom) or tiled above one another. Windows open and close
// from the View menu (and app.ui.showPanel), drag by their title bar or tab
// to the other edge, onto another window (to tab with it) or above / below it
// (to tile); the dock's inner edge resizes it, the splitters between tiled
// windows resize them, and the title bar's Auto Hide button collapses the
// dock to a strip of vertical tabs. The arrangement is saved in the user's
// preferences; View > Side Windows > Restore Side Windows resets it.
//
// Default arrangement (Chief): Library Browser | Project Browser tabbed on the
// right; Active Layer Display Options, Object Properties and our feature
// panels (Materials, Doors & Windows, Cameras, Estimate...) closed until asked
// for. Calls to showPanel('library' | 'openings-library' | 'materials') open
// the Library Browser on the matching folder, and showPanel('cameras') opens
// the Project Browser, as Chief merged those windows.

import './css/sidewindows.css';
import type { App, SideWindows } from '../app';
import { registerCommand, sidePanels, type SidePanel } from '../registry';
import { popMenu } from './popmenu';
import {
  defaultLayout,
  dockOf,
  hide,
  isOpen,
  isVisible,
  locate,
  move,
  parseLayout,
  reconcile,
  setActive,
  setCollapsed,
  setSizes,
  setWidth,
  show,
  toggle,
  visibleTabs,
  type DockSide,
  type DropTarget,
  type SideLayout,
  type WinInfo,
} from './sidewindows-model';
import { sideIcon } from './view-icons';

const PREF_KEY = 'sideWindows';
/** Pointer travel before a press on a title bar or tab becomes a docking drag. */
const DRAG_START = 6;

/** Chief merged these windows: programmatic showPanel(id) opens the Chief window (and folder). */
export const PANEL_ALIASES: Record<string, { window: string; folder?: string }> = {
  library: { window: 'library-browser' },
  'openings-library': { window: 'library-browser', folder: 'core/Architectural/Doors' },
  materials: { window: 'library-browser', folder: 'core/Materials' },
  cameras: { window: 'project-browser', folder: 'cameras' },
};

/** Side windows that sit directly in the View menu (Chief's View Tools); the rest go in View > Side Windows. */
const SIDE_WINDOW_SLOTS: Record<string, { order: number; key?: string }> = {
  'library-browser': { order: 30, key: 'Ctrl+L' },
  'project-browser': { order: 31 },
  layers: { order: 33 },
  properties: { order: 36 },
};

/** Hooks a Chief window can expose to follow showPanel aliases (navigate to a folder). */
export const sideWindowHooks: Record<string, { reveal?: (folder: string) => void }> = {};

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

export function windowTitle(p: SidePanel): string {
  return p.title ?? p.label;
}

/** The View menu command that opens / closes a side window (Chief's View Tools). */
export function sideWindowCommand(p: SidePanel): { id: string; label: string; menu: string; order: number; key?: string; separator?: boolean } {
  const slot = SIDE_WINDOW_SLOTS[p.id];
  return {
    id: `window.side.${p.id}`,
    label: windowTitle(p),
    menu: slot ? 'View' : 'View/Side Windows',
    order: slot?.order ?? 100 + p.order,
    separator: p.id === 'library-browser',
    key: slot?.key,
  };
}

export class SideWindowManager implements SideWindows {
  private layout: SideLayout;
  private bodies = new Map<string, HTMLElement>();
  private deferred = new Set<string>();
  private docks: Record<DockSide, HTMLElement>;
  private saveTimer = 0;
  private registered = new Set<string>();
  private built = false;

  constructor(private app: App) {
    this.docks = { left: document.getElementById('dock-left')!, right: document.getElementById('dock-right')! };
    this.layout = defaultLayout([]);
  }

  // ---------------------------------------------------------------- setup

  build(): void {
    const saved = parseLayout(this.app.prefs.get(PREF_KEY));
    this.layout = reconcile(saved ?? defaultLayout(this.wins()), this.wins());
    this.built = true;
    this.registerCommands();
    sidePanels.onChange(() => {
      this.layout = reconcile(this.layout, this.wins());
      this.registerCommands();
      this.renderDocks();
      this.save();
    });
    this.renderDocks();
  }

  private wins(): WinInfo[] {
    return sidePanels.sorted().map((p) => ({ id: p.id, dock: p.dock, defaultVisible: p.defaultVisible, order: p.order }));
  }

  private win(id: string): WinInfo {
    const p = sidePanels.get(id);
    return { id, dock: p?.dock, defaultVisible: p?.defaultVisible, order: p?.order };
  }

  private registerCommands(): void {
    for (const p of sidePanels.sorted()) {
      if (this.registered.has(p.id)) continue;
      this.registered.add(p.id);
      registerCommand({
        ...sideWindowCommand(p),
        checked: () => this.isVisible(p.id),
        run: () => this.toggle(p.id),
      });
    }
    if (!this.registered.has('*restore')) {
      this.registered.add('*restore');
      registerCommand({ id: 'window.restoreSideWindows', label: 'Restore Side Windows', menu: 'View/Side Windows', order: 999, separator: true, run: () => this.restore() });
    }
  }

  // ---------------------------------------------------------------- API

  isOpen(id: string): boolean {
    return isOpen(this.layout, id);
  }

  /** Open and in front (what the View menu and toolbar buttons show as checked). */
  isVisible(id: string): boolean {
    return isVisible(this.layout, id);
  }

  show(id: string): void {
    if (!sidePanels.get(id)) return;
    this.apply(show(this.layout, this.win(id)));
  }

  hide(id: string): void {
    this.apply(hide(this.layout, id));
  }

  toggle(id: string): void {
    if (!sidePanels.get(id)) return;
    this.apply(toggle(this.layout, this.win(id)));
  }

  restore(): void {
    this.apply(defaultLayout(this.wins()));
  }

  /** Set the width of the dock a window is in (the Child Tool Palette's Fit Palette). */
  setWidthFor(id: string, width: number): void {
    const at = locate(this.layout, id);
    if (at) this.apply(setWidth(this.layout, at.dock, width));
  }

  /** app.ui.showPanel: open a window, following Chief's merged windows. */
  showPanel(id: string): void {
    const alias = PANEL_ALIASES[id];
    if (alias && sidePanels.get(alias.window)) {
      this.show(alias.window);
      if (alias.folder) sideWindowHooks[alias.window]?.reveal?.(alias.folder);
      return;
    }
    this.show(id);
  }

  private apply(next: SideLayout): void {
    if (next === this.layout) return;
    this.layout = next;
    this.renderDocks();
    this.save();
  }

  private save(): void {
    window.clearTimeout(this.saveTimer);
    this.saveTimer = window.setTimeout(() => this.app.prefs.set(PREF_KEY, this.layout), 300);
  }

  // ---------------------------------------------------------------- content

  /** Re-render the content of every window on screen (app.ui.refreshPanels). */
  refresh(): void {
    if (!this.built) return;
    for (const side of ['left', 'right'] as const) {
      const dock = this.layout.docks[side];
      if (dock.collapsed) continue;
      for (const g of dock.groups) {
        const { active } = visibleTabs(g, (x) => !!sidePanels.get(x));
        if (active) this.renderBody(active);
      }
    }
  }

  private body(id: string): HTMLElement {
    let b = this.bodies.get(id);
    if (!b) {
      b = el('div', 'sw-body');
      b.dataset.window = id;
      b.addEventListener('focusout', () => {
        if (this.deferred.delete(id)) setTimeout(() => this.renderBody(id), 0);
      });
      this.bodies.set(id, b);
    }
    return b;
  }

  private renderBody(id: string): void {
    const panel = sidePanels.get(id);
    const body = this.body(id);
    if (!panel) return;
    const active = document.activeElement;
    if (active && body.contains(active) && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA' || active.tagName === 'SELECT')) {
      // Don't yank a field out from under the user; refresh when focus leaves.
      this.deferred.add(id);
      return;
    }
    // Windows that keep their own DOM (the browsers) update in place: no scroll jumps.
    if (body.firstElementChild?.hasAttribute('data-sw-persistent')) {
      try {
        panel.render(this.app, body);
      } catch (err) {
        console.error(`Panel "${panel.id}" failed`, err);
      }
      return;
    }
    const scroll = body.scrollTop;
    body.replaceChildren();
    try {
      panel.render(this.app, body);
    } catch (err) {
      console.error(`Panel "${panel.id}" failed`, err);
      body.textContent = 'This window failed to load. See the console for details.';
    }
    body.scrollTop = scroll;
  }

  // ---------------------------------------------------------------- docks

  private renderDocks(): void {
    for (const side of ['left', 'right'] as const) this.renderDock(side);
    this.refresh();
  }

  private renderDock(side: DockSide): void {
    const host = this.docks[side];
    const dock = this.layout.docks[side];
    const registered = (x: string): boolean => !!sidePanels.get(x);
    const groups = dock.groups.map((g, i) => ({ g, i, tabs: visibleTabs(g, registered) })).filter((x) => x.tabs.ids.length);
    host.replaceChildren();
    host.className = `sw-dock sw-dock-${side}`;
    host.classList.toggle('empty', !groups.length);
    host.classList.toggle('collapsed', dock.collapsed && groups.length > 0);
    host.style.width = '';
    host.dataset.side = side;
    if (!groups.length) return;

    if (dock.collapsed) {
      const strip = el('div', 'sw-strip');
      for (const { tabs } of groups) {
        for (const id of tabs.ids) {
          const p = sidePanels.get(id)!;
          const b = el('button', 'sw-strip-tab');
          b.type = 'button';
          b.title = windowTitle(p);
          const icon = el('span', 'sw-icon');
          icon.innerHTML = sideIcon(id);
          b.append(icon, el('span', 'sw-strip-label', windowTitle(p)));
          b.addEventListener('click', () => this.apply(setActive(setCollapsed(this.layout, side, false), id)));
          strip.append(b);
        }
      }
      host.append(strip);
      return;
    }

    host.style.width = `${dock.width}px`;
    const resizer = el('div', 'sw-resizer');
    resizer.title = 'Drag to resize';
    this.resizeDrag(resizer, side);
    const col = el('div', 'sw-col');
    groups.forEach(({ g, i, tabs }, n) => {
      if (n > 0) col.append(this.splitter(side, col));
      col.append(this.renderGroup(side, i, g.size, tabs.ids, tabs.active!));
    });
    if (side === 'right') host.append(resizer, col);
    else host.append(col, resizer);
  }

  private renderGroup(side: DockSide, index: number, size: number, ids: string[], active: string): HTMLElement {
    const panel = sidePanels.get(active)!;
    const box = el('div', 'sw-group');
    box.style.flexGrow = String(size);
    box.dataset.group = String(index);

    const title = el('div', 'sw-title');
    const icon = el('span', 'sw-icon');
    icon.innerHTML = sideIcon(active);
    const text = el('span', 'sw-title-text', windowTitle(panel));
    const pin = el('button', 'sw-btn');
    pin.type = 'button';
    pin.title = 'Auto Hide (collapse to the edge)';
    pin.innerHTML = '<svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true"><path d="M2 2v8M5 6h5M7.5 3.5 10 6 7.5 8.5" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>';
    if (side === 'left') pin.style.transform = 'scaleX(-1)';
    pin.addEventListener('click', () => this.apply(setCollapsed(this.layout, side, true)));
    const close = el('button', 'sw-btn sw-close', '×');
    close.type = 'button';
    close.title = `Close ${windowTitle(panel)}`;
    close.addEventListener('click', () => this.hide(active));
    title.append(icon, text, pin, close);
    this.dockDrag(title, active);
    title.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      this.windowMenu(active, e.clientX, e.clientY);
    });

    const bodyHost = el('div', 'sw-body-host');
    bodyHost.append(this.body(active));

    box.append(title, bodyHost);
    if (ids.length > 1) {
      // Three or more tabs: the others shrink to their icons (full name in the tooltip), the front one keeps its name.
      const tabs = el('div', 'sw-tabs' + (ids.length > 2 ? ' compact' : ''));
      tabs.setAttribute('role', 'tablist');
      for (const id of ids) {
        const p = sidePanels.get(id)!;
        const t = el('button', 'sw-tab' + (id === active ? ' active' : ''));
        t.type = 'button';
        t.setAttribute('role', 'tab');
        t.setAttribute('aria-selected', String(id === active));
        t.title = windowTitle(p);
        const ti = el('span', 'sw-icon');
        ti.innerHTML = sideIcon(id);
        t.append(ti, el('span', 'sw-tab-label', windowTitle(p)));
        t.addEventListener('click', () => {
          if (!this.justDragged) this.apply(setActive(this.layout, id));
        });
        t.addEventListener('auxclick', (e) => {
          if (e.button === 1) this.hide(id);
        });
        this.dockDrag(t, id);
        t.addEventListener('contextmenu', (e) => {
          e.preventDefault();
          this.windowMenu(id, e.clientX, e.clientY);
        });
        tabs.append(t);
      }
      box.append(tabs);
    }

    return box;
  }

  private zone(box: HTMLElement, y: number): 'above' | 'below' | 'tab' {
    const r = box.getBoundingClientRect();
    if (y < r.top + r.height * 0.25) return 'above';
    if (y > r.bottom - r.height * 0.25) return 'below';
    return 'tab';
  }

  private justDragged = false;

  /**
   * Drag docking [M p.17]: drag a title bar or tab onto another side window
   * (middle: tab with it; top or bottom quarter: tile above or below it), onto
   * a dock's free space or an empty edge (a new window at that edge).
   */
  private dockDrag(handle: HTMLElement, id: string): void {
    handle.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || (e.target as HTMLElement).closest('.sw-btn')) return;
      const x0 = e.clientX;
      const y0 = e.clientY;
      let ghost: HTMLElement | null = null;
      let target: DropTarget | null = null;
      let marked: HTMLElement | null = null;
      handle.setPointerCapture(e.pointerId);
      const mark = (el2: HTMLElement | null, zone?: string): void => {
        if (marked && marked !== el2) {
          delete marked.dataset.drop;
          marked.classList.remove('drop-end');
        }
        marked = el2;
        if (!el2) return;
        if (zone) el2.dataset.drop = zone;
        else el2.classList.add('drop-end');
      };
      const onMove = (ev: PointerEvent): void => {
        if (!ghost) {
          if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < DRAG_START) return;
          ghost = el('div', 'sw-ghost', windowTitle(sidePanels.get(id)!));
          document.body.append(ghost);
          document.body.classList.add('sw-dragging');
        }
        ghost.style.left = `${ev.clientX + 12}px`;
        ghost.style.top = `${ev.clientY + 8}px`;
        target = null;
        const under = document.elementFromPoint(ev.clientX, ev.clientY) as HTMLElement | null;
        const group = under?.closest<HTMLElement>('.sw-group');
        const dock = under?.closest<HTMLElement>('.sw-dock');
        const side = dock?.dataset.side as DockSide | undefined;
        if (group && side && !ev.ctrlKey) {
          const z = this.zone(group, ev.clientY);
          target = { dock: side, group: Number(group.dataset.group), as: z } as DropTarget;
          mark(group, z);
        } else if (dock && side && !ev.ctrlKey) {
          target = { dock: side, as: 'end' };
          mark(dock);
        } else mark(null);
      };
      const onUp = (): void => {
        handle.removeEventListener('pointermove', onMove);
        handle.removeEventListener('pointerup', onUp);
        handle.removeEventListener('pointercancel', onUp);
        mark(null);
        if (!ghost) return;
        ghost.remove();
        document.body.classList.remove('sw-dragging');
        // The click that follows a drag must not also switch tabs.
        this.justDragged = true;
        setTimeout(() => (this.justDragged = false), 0);
        if (target) this.apply(move(this.layout, id, target));
      };
      handle.addEventListener('pointermove', onMove);
      handle.addEventListener('pointerup', onUp);
      handle.addEventListener('pointercancel', onUp);
    });
  }

  private resizeDrag(handle: HTMLElement, side: DockSide): void {
    handle.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const host = this.docks[side];
      const start = e.clientX;
      const w0 = this.layout.docks[side].width;
      handle.setPointerCapture(e.pointerId);
      document.body.classList.add('sw-resizing');
      let w = w0;
      const onMove = (ev: PointerEvent): void => {
        const dx = ev.clientX - start;
        w = Math.max(170, Math.min(640, side === 'right' ? w0 - dx : w0 + dx));
        host.style.width = `${w}px`;
      };
      const onUp = (): void => {
        handle.removeEventListener('pointermove', onMove);
        handle.removeEventListener('pointerup', onUp);
        handle.removeEventListener('pointercancel', onUp);
        document.body.classList.remove('sw-resizing');
        this.apply(setWidth(this.layout, side, w));
      };
      handle.addEventListener('pointermove', onMove);
      handle.addEventListener('pointerup', onUp);
      handle.addEventListener('pointercancel', onUp);
    });
    handle.addEventListener('dblclick', () => this.apply(setWidth(this.layout, side, side === 'right' ? 300 : 220)));
  }

  /** A horizontal splitter between two tiled windows of a dock. */
  private splitter(side: DockSide, col: HTMLElement): HTMLElement {
    const s = el('div', 'sw-split');
    s.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const above = s.previousElementSibling as HTMLElement | null;
      const below = s.nextElementSibling as HTMLElement | null;
      if (!above || !below) return;
      const groups = [...col.querySelectorAll<HTMLElement>(':scope > .sw-group')];
      const heights = groups.map((g) => g.getBoundingClientRect().height);
      const ia = groups.indexOf(above);
      const ib = groups.indexOf(below);
      const y0 = e.clientY;
      s.setPointerCapture(e.pointerId);
      document.body.classList.add('sw-resizing-v');
      const onMove = (ev: PointerEvent): void => {
        const dy = ev.clientY - y0;
        const ha = Math.max(60, heights[ia] + dy);
        const hb = Math.max(60, heights[ia] + heights[ib] - ha);
        const sizes = heights.slice();
        sizes[ia] = heights[ia] + heights[ib] - hb;
        sizes[ib] = hb;
        groups.forEach((g, i) => (g.style.flexGrow = String(sizes[i])));
      };
      const onUp = (): void => {
        s.removeEventListener('pointermove', onMove);
        s.removeEventListener('pointerup', onUp);
        s.removeEventListener('pointercancel', onUp);
        document.body.classList.remove('sw-resizing-v');
        const total = groups.reduce((a, g) => a + g.getBoundingClientRect().height, 0) || 1;
        const sizes = groups.map((g) => (g.getBoundingClientRect().height / total) * groups.length);
        this.layout = setSizes(this.layout, side, sizes);
        this.save();
      };
      s.addEventListener('pointermove', onMove);
      s.addEventListener('pointerup', onUp);
      s.addEventListener('pointercancel', onUp);
    });
    return s;
  }

  private windowMenu(id: string, x: number, y: number): void {
    const at = locate(this.layout, id);
    const side = at?.dock ?? dockOf(this.win(id));
    popMenu(x, y, [
      { label: 'Dock Left', checked: side === 'left', disabled: side === 'left', run: () => this.apply(move(this.layout, id, { dock: 'left', as: 'end' })) },
      { label: 'Dock Right', checked: side === 'right', disabled: side === 'right', run: () => this.apply(move(this.layout, id, { dock: 'right', as: 'end' })) },
      { label: 'Auto Hide', run: () => this.apply(setCollapsed(this.layout, side, true)) },
      { label: 'Close', separator: true, run: () => this.hide(id) },
      { label: 'Restore Side Windows', separator: true, run: () => this.restore() },
    ]);
  }
}
