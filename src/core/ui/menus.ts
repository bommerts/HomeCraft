// The menu bar, built from registered commands (and tools that name a menu
// path). Submenus come from paths like "File/Export". Enabled/checked states
// are evaluated each time a menu opens. Also: keyboard shortcut parsing.

import type { App } from '../app';
import { commands, tools, type Command, type Tool } from '../registry';

export const MENU_ORDER = ['File', 'Edit', 'View', 'Build', 'Openings', 'Interior', 'Electrical', 'Site', 'Annotate', '3D', 'Tools', 'Help'];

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
    if (l === 'ctrl' || l === 'cmd' || l === 'control' || l === 'meta') s.ctrl = true;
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

export function findCommandForEvent(e: KeyboardEvent): Command | null {
  for (const c of commands.all()) {
    if (shortcutsOf(c).some((s) => matchesShortcut(e, s))) return c;
  }
  return null;
}

// ---------------------------------------------------------------------------
// Menu tree

type Entry = { kind: 'command'; cmd: Command; order: number } | { kind: 'tool'; tool: Tool; order: number } | { kind: 'sub'; name: string; node: MenuNode; order: number };

interface MenuNode {
  entries: Entry[];
  subs: Map<string, MenuNode>;
}

function newNode(): MenuNode {
  return { entries: [], subs: new Map() };
}

function buildTree(): Map<string, MenuNode> {
  const tops = new Map<string, MenuNode>();
  const nodeFor = (path: string): MenuNode => {
    const parts = path.split('/').map((s) => s.trim()).filter(Boolean);
    const top = parts[0] ?? 'Tools';
    let node: MenuNode | undefined = tops.get(top);
    if (!node) {
      node = newNode();
      tops.set(top, node);
    }
    for (const part of parts.slice(1)) {
      let sub: MenuNode | undefined = node.subs.get(part);
      if (!sub) {
        sub = newNode();
        node.subs.set(part, sub);
        node.entries.push({ kind: 'sub', name: part, node: sub, order: Infinity });
      }
      node = sub;
    }
    return node;
  };
  for (const c of commands.all()) nodeFor(c.menu).entries.push({ kind: 'command', cmd: c, order: c.order ?? 100 });
  for (const t of tools.all()) if (t.menu) nodeFor(t.menu).entries.push({ kind: 'tool', tool: t, order: t.order ?? 100 });
  // A submenu sorts by its smallest member order.
  const fix = (n: MenuNode): number => {
    let min = Infinity;
    for (const e of n.entries) {
      if (e.kind === 'sub') e.order = fix(e.node);
      min = Math.min(min, e.order);
    }
    n.entries.sort((a, b) => a.order - b.order || label(a).localeCompare(label(b)));
    return min === Infinity ? 100 : min;
  };
  for (const n of tops.values()) fix(n);
  return tops;
}

function label(e: Entry): string {
  return e.kind === 'command' ? e.cmd.label : e.kind === 'tool' ? e.tool.label : e.name;
}

export function orderedTopMenus(names: string[]): string[] {
  const known = MENU_ORDER.filter((m) => names.includes(m) || m === 'Help');
  const unknown = names.filter((n) => !MENU_ORDER.includes(n)).sort();
  const helpIdx = known.indexOf('Help');
  return [...known.slice(0, helpIdx), ...unknown, ...known.slice(helpIdx)].filter((m) => names.includes(m));
}

export class MenuBar {
  private openTop: string | null = null;
  private dropdown: HTMLElement | null = null;
  private buttons = new Map<string, HTMLButtonElement>();

  constructor(
    private app: App,
    private host: HTMLElement,
  ) {
    document.addEventListener('pointerdown', (e) => {
      if (this.openTop && !this.host.contains(e.target as Node) && !this.dropdown?.contains(e.target as Node)) this.close();
    });
    window.addEventListener('blur', () => this.close());
    window.addEventListener('resize', () => this.close());
  }

  get isOpen(): boolean {
    return this.openTop !== null;
  }

  build(): void {
    this.host.replaceChildren();
    this.buttons.clear();
    const tree = buildTree();
    for (const name of orderedTopMenus([...tree.keys()])) {
      const b = document.createElement('button');
      b.className = 'menu-top';
      b.textContent = name;
      b.addEventListener('click', () => (this.openTop === name ? this.close() : this.open(name)));
      b.addEventListener('pointerenter', () => {
        if (this.openTop && this.openTop !== name) this.open(name);
      });
      this.host.append(b);
      this.buttons.set(name, b);
    }
  }

  close(): void {
    this.dropdown?.remove();
    this.dropdown = null;
    if (this.openTop) this.buttons.get(this.openTop)?.classList.remove('open');
    this.openTop = null;
  }

  open(name: string): void {
    this.close();
    const node = buildTree().get(name);
    const btn = this.buttons.get(name);
    if (!node || !btn) return;
    this.openTop = name;
    btn.classList.add('open');
    const r = btn.getBoundingClientRect();
    this.dropdown = this.renderNode(node, r.left, r.bottom);
    document.body.append(this.dropdown);
  }

  private renderNode(node: MenuNode, x: number, y: number): HTMLElement {
    const menu = document.createElement('div');
    menu.className = 'menu-dropdown';
    menu.style.left = `${x}px`;
    menu.style.top = `${y}px`;
    let first = true;
    for (const e of node.entries) {
      if (e.kind === 'command' && e.cmd.separator && !first) menu.append(Object.assign(document.createElement('div'), { className: 'menu-sep' }));
      first = false;
      const item = document.createElement('button');
      item.className = 'menu-item';
      const check = document.createElement('span');
      check.className = 'menu-check';
      const text = document.createElement('span');
      text.className = 'menu-label';
      text.textContent = label(e);
      const key = document.createElement('span');
      key.className = 'menu-key';
      item.append(check, text, key);
      if (e.kind === 'command') {
        const c = e.cmd;
        let enabled = true;
        let checked = false;
        try {
          enabled = c.enabled ? c.enabled(this.app) : true;
          checked = c.checked ? c.checked(this.app) : false;
        } catch (err) {
          console.error(err);
        }
        item.disabled = !enabled;
        check.textContent = checked ? '✓' : '';
        key.textContent = c.key ?? '';
        item.addEventListener('click', () => {
          this.close();
          this.app.runCommand(c.id);
        });
      } else if (e.kind === 'tool') {
        const t = e.tool;
        check.textContent = this.app.tool === t.id ? '•' : '';
        key.textContent = t.key ? t.key.toUpperCase() : '';
        item.addEventListener('click', () => {
          this.close();
          this.app.setTool(t.id);
        });
      } else {
        key.textContent = '▸';
        item.classList.add('has-sub');
        const openSub = (): void => {
          menu.querySelectorAll(':scope > .menu-dropdown').forEach((m) => m.remove());
          const ir = item.getBoundingClientRect();
          const mr = menu.getBoundingClientRect();
          const sub = this.renderNode(e.node, ir.right - mr.left - 2, ir.top - mr.top - 4);
          sub.classList.add('submenu');
          menu.append(sub);
        };
        item.addEventListener('pointerenter', openSub);
        item.addEventListener('click', openSub);
      }
      if (e.kind !== 'sub') {
        item.addEventListener('pointerenter', () => menu.querySelectorAll(':scope > .menu-dropdown').forEach((m) => m.remove()));
      }
      menu.append(item);
    }
    return menu;
  }
}
