// The Edit Toolbar (docs/UI-REFERENCE.md §1.5, §4): docked at the bottom of the
// program window just above the Status Bar. Blank while nothing is
// selected; otherwise the Edit Toolbar tools for the selection (core
// common tools plus object-specific ones registered with registerEditTool /
// registerEditAction), in Chief's order. While the Material Painter is
// active it shows the painter's scoping modes. Families (Ceiling ▸,
// Align/Distribute ▸) open a child list like the toolbar parents.

import type { App } from '../app';
import type { EntityRef } from '../drawing';
import { editTools, editToolChecked, editToolEnabled, editToolsFor, runEditTool, type EditTool } from '../edit-tools';
import { onEditModeChange } from '../edit-tools-builtin';
import { activeViewType } from './toolbar-layout';
import { focusedView, onFocusedViewChange } from './shell-commands';
import { hotkeyText } from './key-router';
import { statusHelp } from './toolbar-wiring';
import { openContextMenu } from './contextmenu';
import { iconFor } from './icons';

export class EditToolbar {
  readonly el: HTMLElement;
  private bar: HTMLElement;
  private sig = '';
  private scheduled = false;

  constructor(private app: App) {
    let el = document.querySelector<HTMLElement>('#edit-toolbar');
    if (!el) {
      el = document.createElement('div');
      el.id = 'edit-toolbar';
      const status = document.querySelector('#statusbar');
      if (status?.parentElement) status.parentElement.insertBefore(el, status);
      else document.body.append(el);
    }
    this.el = el;
    el.className = 'edit-toolbar';
    el.setAttribute('role', 'toolbar');
    el.setAttribute('aria-label', 'Edit Toolbar');
    el.replaceChildren();
    const grip = document.createElement('div');
    grip.className = 'tb-grip';
    this.bar = document.createElement('div');
    this.bar.className = 'tb-bar edit-bar';
    this.bar.append(grip);
    el.append(this.bar);
    el.addEventListener('contextmenu', (e) => e.preventDefault());
    const later = (): void => this.schedule();
    app.editor.onSelectionChange(later);
    app.editor.onToolChange(later);
    app.store.onChange(later);
    app.prefs.onChange(later);
    editTools.onChange(later);
    onEditModeChange(later);
    onFocusedViewChange(later);
    this.refresh();
  }

  private schedule(): void {
    if (this.scheduled) return;
    this.scheduled = true;
    requestAnimationFrame(() => {
      this.scheduled = false;
      this.refresh();
    });
  }

  private view(): 'plan' | '3d' {
    return activeViewType(this.app, focusedView()) === '3d' ? '3d' : 'plan';
  }

  refresh(): void {
    const app = this.app;
    const refs = app.selection;
    const list = editToolsFor(app, refs, this.view());
    const sig = refs.map((r) => `${r.type}:${r.id}`).join(',') + '#' + list.map((t) => `${t.id}:${editToolEnabled(app, t, refs) ? 1 : 0}${editToolChecked(app, t, refs) ? 1 : 0}${t.children?.map((c) => c.id).join('+') ?? ''}`).join('|');
    if (sig === this.sig) return;
    this.sig = sig;
    this.bar.querySelectorAll(':scope > :not(.tb-grip)').forEach((n) => n.remove());
    this.el.classList.toggle('empty', !list.length);
    let lastBand = -1;
    for (const t of list) {
      const o = t.order ?? 300;
      const band = o < 200 ? 0 : o < 500 ? 1 : 2;
      if (lastBand >= 0 && band !== lastBand) this.bar.append(Object.assign(document.createElement('span'), { className: 'tb-sep' }));
      lastBand = band;
      this.bar.append(this.button(t, refs));
    }
  }

  private button(t: EditTool, refs: EntityRef[]): HTMLElement {
    const app = this.app;
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'tb-btn';
    b.dataset.id = t.id;
    const key = t.hotkey ?? hotkeyText(t.id);
    const title = key ? `${t.label} (${key})` : t.label;
    b.title = title;
    b.setAttribute('aria-label', title);
    const icon = t.icon && t.icon.trim().startsWith('<') ? t.icon : iconFor(t.icon ?? t.id, t.label);
    b.innerHTML = `<span class="ico">${icon}</span><span class="tb-check" aria-hidden="true"></span>`;
    b.disabled = !editToolEnabled(app, t, refs);
    b.classList.toggle('active', editToolChecked(app, t, refs));
    b.addEventListener('pointerenter', () => statusHelp(`${t.label}${t.description ? `: ${t.description}` : ''}${key ? `  (${key})` : ''}`, b));
    b.addEventListener('pointerleave', () => statusHelp(null));
    if (t.children?.length) {
      b.classList.add('parent');
      b.insertAdjacentHTML('beforeend', '<span class="tb-tri" aria-hidden="true"></span>');
      b.setAttribute('aria-haspopup', 'menu');
      b.addEventListener('click', () => {
        const r = b.getBoundingClientRect();
        const kids = t.children!;
        openContextMenu(app, null, { x: r.left, y: r.top }, 'custom', [
          { label: t.label, header: true },
          ...kids.map((k) => ({
            label: k.label,
            icon: k.icon ?? k.id,
            hotkey: k.hotkey,
            disabled: !editToolEnabled(app, k, refs),
            checked: editToolChecked(app, k, refs),
            run: () => runEditTool(app, k, app.selection),
          })),
        ]);
        // Open above the button (the Edit Toolbar sits at the bottom of the window).
        const menu = document.querySelector<HTMLElement>('.ctx-menu');
        if (menu) menu.style.top = `${Math.max(2, r.top - menu.getBoundingClientRect().height - 1)}px`;
      });
    } else
      b.addEventListener('click', () => {
        runEditTool(app, t, app.selection);
        b.blur();
        this.sig = '';
        this.schedule();
      });
    return b;
  }
}
