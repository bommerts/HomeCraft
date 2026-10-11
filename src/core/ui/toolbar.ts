// The toolbar: file/undo buttons, tool groups (flyouts when a group has
// several tools), the level selector and the layout buttons.

import type { App } from '../app';
import { commands, toolGroups, tools, workspaceViews, type Tool } from '../registry';

const ICONS: Record<string, string> = {
  new: '<svg viewBox="0 0 16 16"><path d="M4 1.5h5.5L13 5v9.5H4z" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M9.5 1.5V5H13" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>',
  open: '<svg viewBox="0 0 16 16"><path d="M1.5 3.5h4l1.5 1.5h7.5v8.5h-13z" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>',
  save: '<svg viewBox="0 0 16 16"><path d="M2.5 2.5h9l2 2v9h-11z" fill="none" stroke="currentColor" stroke-width="1.3"/><rect x="5" y="2.5" width="5" height="3.5" fill="currentColor"/><rect x="4.5" y="9" width="7" height="4.5" fill="none" stroke="currentColor" stroke-width="1.1"/></svg>',
  undo: '<svg viewBox="0 0 16 16"><path d="M5 4 2 7l3 3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M2.5 7H10a3.5 3.5 0 0 1 0 7H7" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
  redo: '<svg viewBox="0 0 16 16"><path d="m11 4 3 3-3 3" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M13.5 7H6a3.5 3.5 0 0 0 0 7h3" fill="none" stroke="currentColor" stroke-width="1.5"/></svg>',
};

function button(label: string, title: string, onClick: () => void, icon?: string): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.title = title;
  if (icon) {
    b.innerHTML = icon;
    b.classList.add('icon');
    const s = document.createElement('span');
    s.className = 'btn-label';
    s.textContent = label;
    b.append(s);
  } else b.textContent = label;
  b.addEventListener('click', () => {
    onClick();
    b.blur();
  });
  return b;
}

function group(...children: HTMLElement[]): HTMLElement {
  const g = document.createElement('div');
  g.className = 'tb-group';
  g.append(...children);
  return g;
}

function shortcutText(c: string | undefined): string {
  return c ? ` (${c})` : '';
}

export class Toolbar {
  private lastUsed = new Map<string, string>();
  private toolButtons: { el: HTMLButtonElement; ids: string[]; group: string }[] = [];
  private layoutButtons = new Map<string, HTMLButtonElement>();
  private levelSelect: HTMLSelectElement | null = null;
  private undoBtn: HTMLButtonElement | null = null;
  private redoBtn: HTMLButtonElement | null = null;
  private flyout: HTMLElement | null = null;

  constructor(
    private app: App,
    private host: HTMLElement,
  ) {
    document.addEventListener('pointerdown', (e) => {
      if (this.flyout && !this.flyout.contains(e.target as Node)) this.closeFlyout();
    });
  }

  build(): void {
    const app = this.app;
    this.host.replaceChildren();
    this.toolButtons = [];
    this.layoutButtons.clear();
    const cmd = (id: string): (() => void) => () => app.runCommand(id);
    const key = (id: string): string => shortcutText(commands.get(id)?.key);

    this.undoBtn = button('Undo', `Undo${key('edit.undo')}`, cmd('edit.undo'), ICONS.undo);
    this.redoBtn = button('Redo', `Redo${key('edit.redo')}`, cmd('edit.redo'), ICONS.redo);
    this.host.append(
      group(
        button('New', `New plan${key('file.new')}`, cmd('file.new'), ICONS.new),
        button('Open', `Open plan${key('file.open')}`, cmd('file.open'), ICONS.open),
        button('Save', `Save plan${key('file.save')}`, cmd('file.save'), ICONS.save),
      ),
      group(this.undoBtn, this.redoBtn),
    );

    // Tool groups
    const toolsBox = group();
    toolsBox.classList.add('tb-tools');
    for (const g of toolGroups.sorted()) {
      const members = tools
        .all()
        .filter((t) => t.group === g.id)
        .sort((a, b) => (a.order ?? 0) - (b.order ?? 0) || a.label.localeCompare(b.label));
      if (!members.length) continue;
      const main = document.createElement('button');
      main.type = 'button';
      main.className = 'tool-btn';
      main.addEventListener('click', () => {
        const id = this.lastUsed.get(g.id) ?? members[0].id;
        app.setTool(id);
        main.blur();
      });
      const wrap = document.createElement('div');
      wrap.className = 'tool-wrap';
      wrap.append(main);
      if (members.length > 1) {
        const arrow = document.createElement('button');
        arrow.type = 'button';
        arrow.className = 'tool-arrow';
        arrow.title = `${g.label} tools`;
        arrow.setAttribute('aria-label', `${g.label} tools`);
        arrow.innerHTML = '<svg viewBox="0 0 12 12" aria-hidden="true"><path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>';
        arrow.addEventListener('click', (e) => {
          e.stopPropagation();
          this.openFlyout(arrow, members);
        });
        wrap.append(arrow);
      }
      toolsBox.append(wrap);
      this.toolButtons.push({ el: main, ids: members.map((t) => t.id), group: g.id });
    }
    this.host.append(toolsBox);

    // Levels
    const sel = document.createElement('select');
    sel.className = 'level-select';
    sel.title = 'Current floor';
    sel.addEventListener('change', () => {
      app.setLevel(sel.value);
      sel.blur();
    });
    sel.addEventListener('keydown', (e) => e.stopPropagation());
    this.levelSelect = sel;
    const levelBox = group(
      sel,
      button('▲', 'Floor up (PageUp)', () => this.stepLevel(1)),
      button('▼', 'Floor down (PageDown)', () => this.stepLevel(-1)),
      button('+ Floor', 'Add a floor above', () => {
        if (commands.get('levels.addAbove')) app.runCommand('levels.addAbove');
      }),
    );
    levelBox.classList.add('tb-levels');
    this.host.append(levelBox);

    // Layouts
    const views = group();
    views.classList.add('tb-views');
    const layouts: { id: string; label: string; title: string; primary?: boolean }[] = [
      { id: 'plan', label: 'Plan', title: 'Floor plan only (1)' },
      { id: 'split', label: 'Split', title: 'Plan and 3D side by side (2)' },
      { id: '3d', label: '3D', title: '3D only (3)' },
    ];
    for (const v of workspaceViews.sorted()) layouts.push({ id: v.id, label: v.label, title: v.label + shortcutText(v.key) });
    layouts.push({ id: 'walk', label: 'Walk through', title: 'Walk through in first person (4)', primary: true });
    for (const l of layouts) {
      const b = button(l.label, l.title, () => {
        if (l.id === 'walk' && app.layout === 'walk') app.setLayout('split');
        else app.setLayout(l.id);
      });
      if (l.primary) b.classList.add('primary');
      this.layoutButtons.set(l.id, b);
      views.append(b);
    }
    this.host.append(views);
    this.refresh();
  }

  private stepLevel(dir: number): void {
    const levels = this.app.store.data.levels;
    const i = levels.findIndex((l) => l.id === this.app.levelId);
    const next = levels[i + dir];
    if (next) this.app.setLevel(next.id);
  }

  private openFlyout(anchor: HTMLElement, members: Tool[]): void {
    this.closeFlyout();
    const pop = document.createElement('div');
    pop.className = 'popover tool-flyout';
    for (const t of members) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'flyout-item' + (this.app.tool === t.id ? ' active' : '');
      const icon = document.createElement('span');
      icon.className = 'flyout-icon';
      if (t.icon?.trim().startsWith('<')) icon.innerHTML = t.icon;
      else icon.textContent = t.icon ?? '';
      const lab = document.createElement('span');
      lab.textContent = t.label;
      const k = document.createElement('span');
      k.className = 'menu-key';
      k.textContent = t.key ? t.key.toUpperCase() : '';
      b.append(icon, lab, k);
      b.addEventListener('click', () => {
        this.closeFlyout();
        this.app.setTool(t.id);
      });
      pop.append(b);
    }
    document.body.append(pop);
    const r = anchor.getBoundingClientRect();
    pop.style.left = `${Math.max(4, r.left - 120)}px`;
    pop.style.top = `${r.bottom + 4}px`;
    this.flyout = pop;
  }

  private closeFlyout(): void {
    this.flyout?.remove();
    this.flyout = null;
  }

  /** Update active states, labels, level list and undo/redo enablement. */
  refresh(): void {
    const app = this.app;
    for (const tb of this.toolButtons) {
      if (tb.ids.includes(app.tool)) this.lastUsed.set(tb.group, app.tool);
      const id = this.lastUsed.get(tb.group) ?? tb.ids[0];
      const t = tools.get(id);
      if (!t) continue;
      tb.el.classList.toggle('active', tb.ids.includes(app.tool));
      tb.el.title = `${t.label}${t.key ? ` (${t.key.toUpperCase()})` : ''}`;
      const html = t.icon?.trim().startsWith('<') ? `<span class="tool-icon">${t.icon}</span>` : t.icon ? `<span class="tool-icon glyph">${t.icon}</span>` : '<span class="tool-icon"></span>';
      const label = t.label.replace(/ Tool$/, '');
      const sig = `${id}|${label}|${tb.ids.join(',')}`;
      if (tb.el.dataset.sig !== sig) {
        tb.el.dataset.sig = sig;
        tb.el.innerHTML = `${html}<span class="btn-label tool-labels"></span>`;
        const box = tb.el.querySelector('.tool-labels')!;
        // All labels of the group share one cell; only the current one is visible.
        for (const mid of tb.ids) {
          const s = document.createElement('span');
          s.textContent = (tools.get(mid)?.label ?? mid).replace(/ Tool$/, '');
          if (mid !== id) s.className = 'inactive';
          box.append(s);
        }
      }
    }
    for (const [id, b] of this.layoutButtons) {
      b.classList.toggle('active', app.layout === id);
      if (id === 'walk') b.textContent = app.layout === 'walk' ? 'Exit walk-through' : 'Walk through';
    }
    if (this.undoBtn) this.undoBtn.disabled = !app.store.canUndo;
    if (this.redoBtn) this.redoBtn.disabled = !app.store.canRedo;
    const sel = this.levelSelect;
    if (sel) {
      const levels = [...app.store.data.levels].reverse();
      const sig = levels.map((l) => `${l.id}:${l.name}`).join('|');
      if (sel.dataset.sig !== sig) {
        sel.dataset.sig = sig;
        sel.replaceChildren(
          ...levels.map((l) => {
            const o = document.createElement('option');
            o.value = l.id;
            o.textContent = l.name;
            return o;
          }),
        );
      }
      sel.value = app.levelId;
    }
  }
}
