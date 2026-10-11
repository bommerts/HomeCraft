// The menu bar: Chief Architect X18's twelve menus (chief-menus.ts), rendered
// as a Windows-style HTML menu bar in the browser, or as the real native menu
// bar in the Electron desktop app (native-menu.ts). Exactly one is shown.
//
// HTML menu bar behaviour follows Windows: Alt shows the access-key
// underlines and focuses the bar, Alt+letter opens a menu, arrows / Enter /
// Esc / letters navigate, and moving the mouse over another top-level menu
// while one is open switches to it.
//
// Also: keyboard shortcut parsing and the command lookup used by the shell's
// key router (each command's own key plus the Chief keymap in hotkeys.ts).

import type { App } from '../app';
import { getApp } from '../app';
import { commands, type Command } from '../registry';
import { installChiefCommands } from './chief-commands';
import { isLayoutActive, is3dActive, MENU_ORDER as CHIEF_MENU_ORDER } from './chief-menus';
import { isDialogOpen } from './dialog';
import { CHIEF_KEYMAP, KEY_SCOPES } from './hotkeys';
import { resolveMenus, type MenuEnv, type MenuNode } from './menu-model';
import { NativeMenuBridge, nativeMenuApi } from './native-menu';
import './css/menus.css';

/** Top-level menus in Chief order (the single place to change the order). */
export const MENU_ORDER: readonly string[] = CHIEF_MENU_ORDER;

// ---------------------------------------------------------------------------
// Shortcuts

export interface Shortcut {
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  /** Lower-case key name: 'a', '1', 'f5', 'home', 'pageup', 'delete', 'escape'... */
  key: string;
}

export function parseShortcut(text: string): Shortcut | null {
  const parts = text.split('+').map((p) => p.trim()).filter(Boolean);
  if (!parts.length) return null;
  const s: Shortcut = { ctrl: false, shift: false, alt: false, key: '' };
  for (const p of parts) {
    const l = p.toLowerCase();
    if (l === 'ctrl' || l === 'cmd' || l === 'control' || l === 'meta' || l === 'cmdorctrl') s.ctrl = true;
    else if (l === 'shift') s.shift = true;
    else if (l === 'alt' || l === 'option') s.alt = true;
    else s.key = l === 'del' ? 'delete' : l === 'esc' ? 'escape' : l === 'pgup' ? 'pageup' : l === 'pgdn' ? 'pagedown' : l;
  }
  return s.key ? s : null;
}

/** The key name of a keyboard event, normalized like parseShortcut. */
export function eventKey(e: KeyboardEvent): string {
  if (e.code.startsWith('Key') && e.code.length === 4) return e.code.slice(3).toLowerCase();
  if (e.code.startsWith('Digit')) return e.code.slice(5);
  if (e.code.startsWith('Numpad') && /^\d$/.test(e.key)) return e.key;
  const k = e.key.toLowerCase();
  if (k === ' ') return 'space';
  if (k === 'del') return 'delete';
  if (k === 'esc') return 'escape';
  return k;
}

export function matchesShortcut(e: KeyboardEvent, s: Shortcut): boolean {
  return (e.ctrlKey || e.metaKey) === s.ctrl && e.shiftKey === s.shift && e.altKey === s.alt && eventKey(e) === s.key;
}

/** Commands bound to a key ("Ctrl+Y / Ctrl+Shift+Z" style alternatives are split on '/'). */
export function shortcutsOf(c: { key?: string }): Shortcut[] {
  if (!c.key) return [];
  return c.key
    .split('/')
    .map((k) => parseShortcut(k))
    .filter((s): s is Shortcut => !!s);
}

function scopeAllows(id: string): boolean {
  const scope = KEY_SCOPES[id];
  if (!scope) return true;
  let app: App;
  try {
    app = getApp();
  } catch {
    return false;
  }
  return scope === 'layout' ? isLayoutActive(app) : is3dActive(app);
}

/**
 * The command a key runs: a command's own key first (as always), then the
 * Chief keymap (F6 Fill Window, Ctrl+L Library Browser, Ctrl+R Build Roof...).
 */
export function findCommandForEvent(e: KeyboardEvent): Command | null {
  for (const c of commands.all()) {
    if (shortcutsOf(c).some((s) => matchesShortcut(e, s))) return c;
  }
  for (const [id, keys] of Object.entries(CHIEF_KEYMAP)) {
    const c = commands.get(id);
    if (!c || !scopeAllows(id)) continue;
    if (keys.some((k) => {
      const s = parseShortcut(k);
      return !!s && matchesShortcut(e, s);
    }))
      return c;
  }
  return null;
}

// ---------------------------------------------------------------------------
// The menu bar

function menuEnv(native: boolean): MenuEnv {
  const plat = (navigator as { userAgentData?: { platform?: string } }).userAgentData?.platform ?? navigator.platform ?? '';
  return { desktop: !!(window as { desktop?: unknown }).desktop, mac: /mac/i.test(plat), native };
}

/** A label with its access key wrapped in <u> (shown while keyboard cues are on). */
function labelEl(label: string, access: number): HTMLElement {
  const span = document.createElement('span');
  span.className = 'cm-label';
  if (access >= 0 && access < label.length) {
    const u = document.createElement('u');
    u.textContent = label[access];
    span.append(label.slice(0, access), u, label.slice(access + 1));
  } else span.textContent = label;
  return span;
}

const CHECK_SVG = '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M3.5 8.5 6.5 11.5 12.5 4.5" fill="none" stroke="currentColor" stroke-width="1.6"/></svg>';
const ARROW_SVG = '<svg viewBox="0 0 8 8" width="8" height="8"><path d="M2 0.5 6 4 2 7.5Z" fill="currentColor"/></svg>';

interface OpenMenu {
  el: HTMLElement;
  nodes: MenuNode[];
  items: (HTMLElement | null)[];
  index: number;
}

export class MenuBar {
  private native: NativeMenuBridge | null = null;
  private tops: MenuNode[] = [];
  private actions = new Map<string, () => void>();
  private topEls: HTMLElement[] = [];
  /** Open dropdowns, outermost first. */
  private stack: OpenMenu[] = [];
  /** The open top-level menu, or -1. */
  private openTop = -1;
  /** Keyboard focus on the bar itself (Alt pressed, no dropdown), or -1. */
  private barFocus = -1;
  private altArmed = false;
  private keyboardCues = false;
  private hoverTimer = 0;
  private listening = false;

  constructor(
    private app: App,
    private host: HTMLElement,
  ) {
    installChiefCommands(app);
  }

  /** True while a menu is open or the bar has keyboard focus. */
  get isOpen(): boolean {
    return this.openTop >= 0 || this.barFocus >= 0;
  }

  /** (Re)build the bar. Called at start-up and when registries change. */
  build(): void {
    const api = nativeMenuApi();
    if (api) {
      // Desktop: the native menu bar replaces the HTML one.
      document.documentElement.classList.add('chief-native-menubar');
      this.host.replaceChildren();
      this.native ??= new NativeMenuBridge(this.app, api, menuEnv(true));
      this.native.refreshSoon();
      return;
    }
    this.listen();
    this.close();
    this.host.classList.add('chief-menubar');
    this.host.setAttribute('role', 'menubar');
    this.host.replaceChildren();
    this.topEls = [];
    this.tops = resolveMenus(this.app, menuEnv(false)).tops;
    this.tops.forEach((t, i) => {
      const el = document.createElement('div');
      el.className = 'cm-top';
      el.setAttribute('role', 'menuitem');
      el.setAttribute('aria-haspopup', 'true');
      el.append(labelEl(t.label, t.access));
      el.addEventListener('pointerdown', (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        if (this.openTop === i) this.close();
        else this.openMenu(i, false);
      });
      el.addEventListener('pointerenter', () => {
        if (this.openTop >= 0 && this.openTop !== i) this.openMenu(i, false);
        else if (this.barFocus >= 0 && this.openTop < 0) this.setBarFocus(i);
      });
      this.host.append(el);
      this.topEls.push(el);
    });
  }

  /** Close every menu and leave keyboard mode. */
  close(): void {
    window.clearTimeout(this.hoverTimer);
    const wasOpen = this.openTop >= 0;
    for (const m of this.stack) m.el.remove();
    this.stack = [];
    this.openTop = -1;
    this.barFocus = -1;
    this.setCues(false);
    this.topEls.forEach((el) => el.classList.remove('open', 'active'));
    if (wasOpen) {
      try {
        this.app.editor.updateStatus();
      } catch {
        // editor not ready
      }
    }
  }

  /** Open a top-level menu by its label ("File", "Build"...). */
  open(name: string): void {
    const i = this.tops.findIndex((t) => t.label.toLowerCase() === name.toLowerCase());
    if (i >= 0) this.openMenu(i, false);
  }

  // ---------------------------------------------------------------- opening

  private openMenu(i: number, keyboard: boolean): void {
    window.clearTimeout(this.hoverTimer);
    for (const m of this.stack) m.el.remove();
    this.stack = [];
    this.topEls.forEach((el) => el.classList.remove('open', 'active'));
    // Fresh state (enabled, checked, the open-view list) every time a menu opens.
    const resolved = resolveMenus(this.app, menuEnv(false));
    this.tops = resolved.tops;
    this.actions = resolved.actions;
    const top = this.tops[i];
    const topEl = this.topEls[i];
    if (!top || !topEl) return;
    this.openTop = i;
    this.barFocus = -1;
    topEl.classList.add('open');
    const r = topEl.getBoundingClientRect();
    const menu = this.renderMenu(top.children ?? [], 0);
    this.place(menu.el, r.left, r.bottom, null);
    if (keyboard) this.highlight(menu, this.firstIndex(menu, 1));
  }

  private renderMenu(nodes: MenuNode[], depth: number): OpenMenu {
    const el = document.createElement('div');
    el.className = 'cm-menu';
    el.setAttribute('role', 'menu');
    if (this.keyboardCues) el.classList.add('cm-cues');
    const menu: OpenMenu = { el, nodes, items: [], index: -1 };
    nodes.forEach((n, idx) => {
      if (n.type === 'sep') {
        const s = document.createElement('div');
        s.className = 'cm-sep';
        s.setAttribute('role', 'separator');
        el.append(s);
        menu.items.push(null);
        return;
      }
      const it = document.createElement('div');
      it.className = 'cm-item';
      it.setAttribute('role', 'menuitem');
      if (!n.enabled) {
        it.classList.add('disabled');
        it.setAttribute('aria-disabled', 'true');
      }
      const icon = document.createElement('span');
      icon.className = 'cm-icon';
      if (n.icon) {
        if (n.icon.trim().startsWith('<')) icon.innerHTML = n.icon;
        else icon.textContent = n.icon;
        if (n.checked) icon.classList.add('checked');
      } else if (n.checked) icon.innerHTML = CHECK_SVG;
      if (n.checked !== undefined) it.setAttribute('aria-checked', String(!!n.checked));
      const key = document.createElement('span');
      key.className = 'cm-key';
      key.textContent = n.hotkey ?? '';
      const arrow = document.createElement('span');
      arrow.className = 'cm-arrow';
      if (n.type === 'sub') {
        arrow.innerHTML = ARROW_SVG;
        it.setAttribute('aria-haspopup', 'true');
      }
      it.append(icon, labelEl(n.label, n.access), key, arrow);
      // pointermove, not pointerenter: a menu opening under a still mouse must not steal the keyboard highlight.
      it.addEventListener('pointermove', () => {
        if (menu.index !== idx || !it.classList.contains('active')) this.onItemHover(menu, depth, idx);
      });
      it.addEventListener('pointerdown', (e) => e.preventDefault());
      it.addEventListener('click', (e) => {
        e.stopPropagation();
        this.activate(menu, depth, idx, false);
      });
      el.append(it);
      menu.items.push(it);
    });
    el.addEventListener('contextmenu', (e) => e.preventDefault());
    document.body.append(el);
    this.stack[depth] = menu;
    return menu;
  }

  /** Position a dropdown in the viewport (submenus flip left / shift up as needed). */
  private place(el: HTMLElement, x: number, y: number, parent: DOMRect | null): void {
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    el.style.left = '0px';
    el.style.top = '0px';
    el.style.maxHeight = `${vh - 8}px`;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    let left = x;
    let top = y;
    if (left + w > vw - 2) left = parent ? parent.left - w + 3 : vw - w - 2;
    if (top + h > vh - 2) top = parent ? Math.max(2, vh - h - 2) : Math.max(2, Math.min(y, vh - h - 2));
    el.style.left = `${Math.max(2, left)}px`;
    el.style.top = `${Math.max(2, top)}px`;
  }

  private onItemHover(menu: OpenMenu, depth: number, idx: number): void {
    this.highlight(menu, idx);
    const n = menu.nodes[idx];
    this.app.ui.setHint(n.description || n.label);
    window.clearTimeout(this.hoverTimer);
    const child = this.stack[depth + 1];
    if (n.type === 'sub' && n.enabled) {
      if (child && child.nodes === n.children) return;
      this.hoverTimer = window.setTimeout(() => this.openSub(menu, depth, idx, false), 220);
    } else if (child) {
      this.hoverTimer = window.setTimeout(() => this.closeFrom(depth + 1), 260);
    }
  }

  private openSub(menu: OpenMenu, depth: number, idx: number, keyboard: boolean): void {
    const n = menu.nodes[idx];
    const it = menu.items[idx];
    if (!it || n.type !== 'sub' || !n.enabled) return;
    if (this.stack[depth + 1]?.nodes === n.children) {
      if (keyboard) this.highlight(this.stack[depth + 1], this.firstIndex(this.stack[depth + 1], 1));
      return;
    }
    this.closeFrom(depth + 1);
    it.classList.add('expanded');
    const sub = this.renderMenu(n.children ?? [], depth + 1);
    const r = it.getBoundingClientRect();
    this.place(sub.el, r.right - 3, r.top - 3, r);
    if (keyboard) this.highlight(sub, this.firstIndex(sub, 1));
  }

  private closeFrom(depth: number): void {
    while (this.stack.length > depth) this.stack.pop()?.el.remove();
    const parent = this.stack[depth - 1];
    parent?.items.forEach((it) => it?.classList.remove('expanded'));
  }

  private highlight(menu: OpenMenu, idx: number): void {
    menu.items.forEach((it, i) => it?.classList.toggle('active', i === idx));
    menu.index = idx;
    menu.items[idx]?.scrollIntoView({ block: 'nearest' });
  }

  private activate(menu: OpenMenu, depth: number, idx: number, keyboard: boolean): void {
    const n = menu.nodes[idx];
    if (!n || n.type === 'sep' || !n.enabled) return;
    if (n.type === 'sub') {
      window.clearTimeout(this.hoverTimer);
      this.openSub(menu, depth, idx, keyboard);
      return;
    }
    const run = this.actions.get(n.key);
    this.close();
    if (run) run();
  }

  /** The next item (not a separator) from `from` in direction `dir`, wrapping. */
  private firstIndex(menu: OpenMenu, dir: 1 | -1, from = -1): number {
    const len = menu.nodes.length;
    if (!len) return -1;
    let i = from;
    for (let step = 0; step < len; step++) {
      i = (i + dir + len) % len;
      if (menu.nodes[i].type !== 'sep') return i;
    }
    return -1;
  }

  // ---------------------------------------------------------------- keyboard

  private listen(): void {
    if (this.listening) return;
    this.listening = true;
    window.addEventListener('keydown', (e) => this.onKeyDown(e), true);
    window.addEventListener('keyup', (e) => this.onKeyUp(e), true);
    document.addEventListener(
      'pointerdown',
      (e) => {
        this.altArmed = false;
        const t = e.target as Node;
        if (!this.isOpen) return;
        if (this.host.contains(t) || this.stack.some((m) => m.el.contains(t))) return;
        this.close();
      },
      true,
    );
    window.addEventListener('blur', () => {
      this.altArmed = false;
      this.close();
    });
    window.addEventListener('resize', () => this.close());
  }

  private setCues(on: boolean): void {
    this.keyboardCues = on;
    this.host.classList.toggle('cm-cues', on);
    for (const m of this.stack) m.el.classList.toggle('cm-cues', on);
  }

  private setBarFocus(i: number): void {
    this.barFocus = i;
    this.topEls.forEach((el, k) => el.classList.toggle('active', k === i));
  }

  private topForChar(ch: string): number {
    const c = ch.toLowerCase();
    return this.tops.findIndex((t) => t.access >= 0 && t.label[t.access].toLowerCase() === c);
  }

  private onKeyDown(e: KeyboardEvent): void {
    if (isDialogOpen()) return;
    if (e.key === 'Alt' || e.key === 'AltGraph') {
      if (!e.ctrlKey && !e.metaKey && !e.repeat) {
        this.altArmed = true;
        if (!this.isOpen) this.setCues(true);
      }
      return;
    }
    this.altArmed = false;
    const ch = e.key.length === 1 ? e.key : '';
    if (!this.isOpen) {
      // Alt+letter opens that menu.
      if (e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && /^[a-z0-9]$/i.test(ch)) {
        const i = this.topForChar(ch);
        if (i >= 0) {
          e.preventDefault();
          e.stopPropagation();
          this.setCues(true);
          this.openMenu(i, true);
        }
      }
      return;
    }
    // The menus own the keyboard while open.
    e.preventDefault();
    e.stopPropagation();
    if (e.altKey && /^[a-z0-9]$/i.test(ch)) {
      const i = this.topForChar(ch);
      if (i >= 0) this.openMenu(i, true);
      return;
    }
    if (this.openTop < 0) return this.barKey(e, ch);
    const depth = this.stack.length - 1;
    const menu = this.stack[depth];
    if (!menu) return;
    switch (e.key) {
      case 'ArrowDown':
        this.highlight(menu, this.firstIndex(menu, 1, menu.index));
        break;
      case 'ArrowUp':
        this.highlight(menu, this.firstIndex(menu, -1, menu.index < 0 ? 0 : menu.index));
        break;
      case 'Home':
        this.highlight(menu, this.firstIndex(menu, 1));
        break;
      case 'End':
        this.highlight(menu, this.firstIndex(menu, -1, 0));
        break;
      case 'ArrowRight': {
        const n = menu.nodes[menu.index];
        if (n?.type === 'sub' && n.enabled) this.openSub(menu, depth, menu.index, true);
        else this.openMenu((this.openTop + 1) % this.tops.length, true);
        break;
      }
      case 'ArrowLeft':
        if (depth > 0) this.closeFrom(depth);
        else this.openMenu((this.openTop - 1 + this.tops.length) % this.tops.length, true);
        break;
      case 'Enter':
      case ' ':
        if (menu.index >= 0) this.activate(menu, depth, menu.index, true);
        break;
      case 'Escape':
        if (depth > 0) this.closeFrom(depth);
        else {
          const top = this.openTop;
          this.close();
          this.setCues(true);
          this.setBarFocus(top);
        }
        break;
      case 'Tab':
        break;
      default:
        if (/^[a-z0-9]$/i.test(ch)) this.accessKeyInMenu(menu, depth, ch);
    }
  }

  /** Keys while the bar has focus but no menu is open. */
  private barKey(e: KeyboardEvent, ch: string): void {
    const n = this.tops.length;
    switch (e.key) {
      case 'ArrowRight':
        this.setBarFocus((this.barFocus + 1) % n);
        break;
      case 'ArrowLeft':
        this.setBarFocus((this.barFocus - 1 + n) % n);
        break;
      case 'ArrowDown':
      case 'ArrowUp':
      case 'Enter':
      case ' ':
        this.openMenu(this.barFocus, true);
        break;
      case 'Escape':
        this.close();
        break;
      default:
        if (/^[a-z0-9]$/i.test(ch)) {
          const i = this.topForChar(ch);
          if (i >= 0) this.openMenu(i, true);
        }
    }
  }

  /** A letter inside a menu: one match runs it, several cycle the highlight. */
  private accessKeyInMenu(menu: OpenMenu, depth: number, ch: string): void {
    const c = ch.toLowerCase();
    const hits = menu.nodes.map((n, i) => (n.type !== 'sep' && n.access >= 0 && n.label[n.access].toLowerCase() === c ? i : -1)).filter((i) => i >= 0);
    if (!hits.length) return;
    if (hits.length === 1) {
      this.highlight(menu, hits[0]);
      this.activate(menu, depth, hits[0], true);
      return;
    }
    const next = hits.find((i) => i > menu.index) ?? hits[0];
    this.highlight(menu, next);
  }

  private onKeyUp(e: KeyboardEvent): void {
    if (e.key !== 'Alt' && e.key !== 'AltGraph') return;
    if (isDialogOpen()) return;
    const armed = this.altArmed;
    this.altArmed = false;
    if (!armed) {
      if (!this.isOpen) this.setCues(false);
      return;
    }
    // A lone Alt press toggles keyboard focus on the menu bar (Windows).
    e.preventDefault();
    if (this.isOpen) this.close();
    else if (this.topEls.length) {
      this.setCues(true);
      this.setBarFocus(0);
    }
  }
}
