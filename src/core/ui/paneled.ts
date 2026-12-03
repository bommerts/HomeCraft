// The Chief Architect paneled dialog [M p.20–24]: a panel list on the left
// (a tree list, keyboard navigable), the active panel's settings in the
// middle, an optional preview pane on the right, splitters with pale grey
// grab handles between the columns, and Number Style… / OK / Cancel / Help
// at the bottom. Used by the Specification dialogs, the defaults dialogs
// opened from Default Settings, and Preferences.
//
// Keys: Ctrl+Tab / Ctrl+Shift+Tab (or Ctrl+F6) switch panels, ↑ ↓ move
// through the focused panel list, Enter = OK, Esc = Cancel, F1 = Help.

import { getApp } from '../app';
import type { Field } from '../registry';
import { dialogButton, loadPlacement, openFrame, savePlacement, type DialogFrame } from './dialog';
import { onNumberStyleChange, renderFields } from './fields';
import { openNumberStyleDialog } from './number-style';

export interface PanelGroup {
  /** Group box title (legend); omit for no box title. */
  title?: string;
  fields: Field[];
}

export interface PanelDef {
  name: string;
  /** Greyed out in the list (Chief lists panels we have no content for). */
  disabled?: boolean;
  /** Indent level in the tree (0 = top). */
  depth?: number;
  /** Content: group boxes of fields, or a custom renderer. */
  groups?: PanelGroup[];
  render?(el: HTMLElement): void;
  /** Text shown instead of content (e.g. for disabled panels). */
  note?: string;
}

export interface PaneledOptions {
  title: string;
  /** Remembers size, position, column widths and the last panel. */
  key: string;
  className?: string;
  panels(): PanelDef[];
  /** Panel to open on (else the first, or the last visited when that preference is on). */
  initialPanel?: string;
  /** The right-hand preview column. */
  preview?: HTMLElement;
  width?: number;
  height?: number;
  /** Show the Number Style… button (bottom left). Default true. */
  numberStyle?: boolean;
  okLabel?: string;
  /** Hide Cancel (e.g. a dialog whose changes apply at once). */
  noCancel?: boolean;
  onOk(): void;
  onCancel(): void;
  onHelp?(): void;
  /** Active panel changed. */
  onPanel?(name: string): void;
  /** Rendered above the panel list (e.g. a search field). */
  listHeader?: HTMLElement;
}

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Preference: open dialogs on the last panel visited [M p.128]. */
export function lastPanelPref(): boolean {
  try {
    return !!getApp().prefs.get('dialogLastPanel');
  } catch {
    return false;
  }
}

export class PaneledDialog {
  readonly frame: DialogFrame;
  private readonly list: HTMLElement;
  private readonly center: HTMLElement;
  private readonly content: HTMLElement;
  private panels: PanelDef[] = [];
  private active = '';
  private closed = false;
  private refreshTimer = 0;
  private unsubNumberStyle: (() => void) | null = null;

  constructor(private readonly opts: PaneledOptions) {
    const remembered = loadPlacement(opts.key);
    this.frame = openFrame({
      title: opts.title,
      key: opts.key,
      className: `cdlg-paneled${opts.preview ? ' with-preview' : ''}${opts.className ? ` ${opts.className}` : ''}`,
      width: opts.width ?? (opts.preview ? 920 : 720),
      height: opts.height ?? 580,
      resizable: true,
      onCancel: () => opts.onCancel(),
      onHelp: opts.onHelp,
    });
    const { body } = this.frame;
    body.classList.add('cdlg-columns');
    const listCol = h('div', 'cdlg-listcol');
    if (opts.listHeader) listCol.append(opts.listHeader);
    this.list = h('div', 'cdlg-tree');
    this.list.setAttribute('role', 'tree');
    this.list.setAttribute('aria-label', 'Panels');
    this.list.tabIndex = 0;
    listCol.append(this.list);
    this.center = h('div', 'cdlg-center');
    this.content = h('div', 'cdlg-panel');
    this.content.setAttribute('role', 'tabpanel');
    this.center.append(this.content);
    const extra = remembered.extra ?? {};
    const listW = Number(extra.listW) || 170;
    const prevW = Number(extra.previewW) || 300;
    listCol.style.width = `${listW}px`;
    body.append(listCol, this.splitter(listCol, 'listW', 1), this.center);
    if (opts.preview) {
      const prevCol = h('div', 'cdlg-previewcol');
      prevCol.style.width = `${prevW}px`;
      prevCol.append(opts.preview);
      body.append(this.splitter(prevCol, 'previewW', -1), prevCol);
    }

    // Footer: Number Style… on the left; OK, Cancel, Help on the right.
    if (opts.numberStyle !== false) {
      this.frame.footerLeft.append(dialogButton('Number Style…', () => openNumberStyleDialog(), { title: 'Dialog Number/Angle Style' }));
    }
    this.frame.footerRight.append(dialogButton(opts.okLabel ?? 'OK', () => opts.onOk(), { primary: true }));
    if (!opts.noCancel) this.frame.footerRight.append(dialogButton('Cancel', () => opts.onCancel()));
    if (opts.onHelp) this.frame.footerRight.append(dialogButton('Help', () => opts.onHelp?.()));

    this.frame.onKey = (e) => this.onKey(e);
    this.list.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
      e.preventDefault();
      e.stopPropagation();
      const enabled = this.panels.filter((p) => !p.disabled);
      const i = enabled.findIndex((p) => p.name === this.active);
      const next = e.key === 'Home' ? 0 : e.key === 'End' ? enabled.length - 1 : i + (e.key === 'ArrowDown' ? 1 : -1);
      if (enabled[next]) this.select(enabled[next].name);
    });

    try {
      this.panels = opts.panels();
      let first = opts.initialPanel;
      if (!first && lastPanelPref()) first = typeof extra.lastPanel === 'string' ? extra.lastPanel : undefined;
      const ok = (n: string | undefined): boolean => !!n && this.panels.some((p) => p.name === n && !p.disabled);
      this.active = ok(first) ? first! : this.panels.find((p) => !p.disabled)?.name ?? '';
      this.renderList();
      this.renderContent(false);
      this.unsubNumberStyle = onNumberStyleChange(() => !this.closed && this.refresh());
    } catch (err) {
      this.close();
      throw err;
    }
    // Focus the first setting, like Chief (Tab moves on from there).
    setTimeout(() => {
      if (this.closed) return;
      const f = this.content.querySelector<HTMLElement>('input:not([type=checkbox]), select, textarea');
      (f ?? this.list).focus();
      if (f instanceof HTMLInputElement) f.select();
    }, 0);
  }

  get activePanel(): string {
    return this.active;
  }

  /** Make a column splitter with a pale grey grab handle [M p.23]. */
  private splitter(col: HTMLElement, key: string, sign: 1 | -1): HTMLElement {
    const s = h('div', 'cdlg-splitter');
    s.setAttribute('role', 'separator');
    s.setAttribute('aria-orientation', 'vertical');
    s.append(h('span', 'cdlg-grab'));
    s.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      s.setPointerCapture(e.pointerId);
      const start = e.clientX;
      const w0 = col.getBoundingClientRect().width;
      // The middle column keeps at least 220 px.
      const room = Math.max(0, this.center.getBoundingClientRect().width - 220);
      const move = (ev: PointerEvent): void => {
        const delta = (ev.clientX - start) * sign;
        const w = Math.max(110, Math.min(w0 + delta, w0 + room));
        col.style.width = `${Math.round(w)}px`;
      };
      const up = (): void => {
        s.removeEventListener('pointermove', move);
        s.removeEventListener('pointerup', up);
        s.removeEventListener('pointercancel', up);
        savePlacement(this.opts.key, { extra: { [key]: Math.round(col.getBoundingClientRect().width) } });
      };
      s.addEventListener('pointermove', move);
      s.addEventListener('pointerup', up);
      s.addEventListener('pointercancel', up);
    });
    return s;
  }

  private onKey(e: KeyboardEvent): boolean {
    const cycle = (e.ctrlKey && e.key === 'Tab') || (e.ctrlKey && e.key === 'F6');
    if (cycle) {
      const enabled = this.panels.filter((p) => !p.disabled);
      const i = enabled.findIndex((p) => p.name === this.active);
      const n = enabled.length;
      if (!n) return true;
      const next = enabled[(i + (e.shiftKey ? -1 : 1) + n) % n];
      this.select(next.name);
      return true;
    }
    if (e.key === 'Enter' && !e.ctrlKey && !e.altKey) {
      const t = e.target as HTMLElement | null;
      if (t && (t.tagName === 'TEXTAREA' || t.tagName === 'BUTTON' || t.tagName === 'SELECT' || t.closest('.cdlg-search'))) return false;
      if (t && t.tagName === 'INPUT' && this.frame.box.contains(t)) {
        // Let the field commit on its own keydown, then OK.
        setTimeout(() => !this.closed && this.opts.onOk(), 0);
        return false;
      }
      this.opts.onOk();
      return true;
    }
    return false;
  }

  /** Switch to a panel by name. */
  select(name: string): void {
    const p = this.panels.find((x) => x.name === name);
    if (!p || p.disabled) return;
    if (name === this.active) return;
    // Commit a field being edited before its panel goes away.
    const a = document.activeElement as HTMLElement | null;
    if (a && this.content.contains(a)) a.blur();
    this.active = name;
    savePlacement(this.opts.key, { extra: { lastPanel: name } });
    this.renderList();
    this.renderContent(false);
    this.opts.onPanel?.(name);
  }

  private renderList(): void {
    this.list.replaceChildren();
    for (const p of this.panels) {
      const item = h('div', 'cdlg-tree-item');
      item.setAttribute('role', 'treeitem');
      item.textContent = p.name;
      item.style.paddingLeft = `${8 + (p.depth ?? 0) * 14}px`;
      if (p.disabled) {
        item.classList.add('disabled');
        item.setAttribute('aria-disabled', 'true');
      }
      if (p.name === this.active) {
        item.classList.add('active');
        item.setAttribute('aria-selected', 'true');
      }
      item.addEventListener('click', () => this.select(p.name));
      this.list.append(item);
    }
    this.list.querySelector('.active')?.scrollIntoView({ block: 'nearest' });
  }

  /** Render the active panel; `keepFocus` restores the focused control after a refresh. */
  private renderContent(keepFocus: boolean): void {
    const p = this.panels.find((x) => x.name === this.active);
    const scroll = this.content.scrollTop;
    let focusIndex = -1;
    let selStart: number | null = null;
    if (keepFocus) {
      const a = document.activeElement as HTMLElement | null;
      if (a && this.content.contains(a)) {
        focusIndex = [...this.content.querySelectorAll('input, select, textarea, button')].indexOf(a);
        if (a instanceof HTMLInputElement) selStart = a.selectionStart;
      }
    }
    this.content.replaceChildren();
    this.content.setAttribute('aria-label', p?.name ?? '');
    if (!p) return;
    if (p.note) this.content.append(h('p', 'cdlg-note', p.note));
    if (p.render) {
      try {
        p.render(this.content);
      } catch (err) {
        console.error(`Panel "${p.name}" failed`, err);
        this.content.append(h('p', 'cdlg-note', 'This panel failed to load. See the console for details.'));
      }
    }
    for (const g of p.groups ?? []) {
      const box = h('fieldset', 'cdlg-group');
      if (g.title) box.append(h('legend', '', g.title));
      const inner = h('div', 'cdlg-fields');
      renderFields(inner, g.fields);
      box.append(inner);
      this.content.append(box);
    }
    if (!p.render && !p.groups?.length && !p.note) this.content.append(h('p', 'cdlg-note', 'There are no settings in this panel.'));
    this.content.scrollTop = scroll;
    if (focusIndex >= 0) {
      const el = this.content.querySelectorAll<HTMLElement>('input, select, textarea, button')[focusIndex];
      if (el) {
        el.focus({ preventScroll: true });
        if (el instanceof HTMLInputElement && selStart !== null) {
          try {
            el.select();
          } catch {
            // not a text input
          }
        }
      }
    }
  }

  /**
   * Recompute the panels (after the plan or prefs changed) and redraw,
   * keeping the active panel. Waits while the user is typing in a field.
   */
  refresh(): void {
    if (this.closed) return;
    window.clearTimeout(this.refreshTimer);
    this.refreshTimer = window.setTimeout(() => this.refreshNow(), 0);
  }

  private refreshNow(): void {
    if (this.closed) return;
    const a = document.activeElement as HTMLElement | null;
    if (a && this.content.contains(a) && a.dataset.edited) {
      // Don't yank a field the user is typing in; try again when it commits.
      a.addEventListener('change', () => this.refresh(), { once: true });
      a.addEventListener('blur', () => this.refresh(), { once: true });
      return;
    }
    if (document.querySelector('.mat-popover')) {
      // A material drop-down is open over this panel: wait until it closes.
      this.refreshTimer = window.setTimeout(() => this.refreshNow(), 250);
      return;
    }
    const names = this.panels.map((p) => `${p.name}|${p.disabled ? 1 : 0}`).join('\n');
    this.panels = this.opts.panels();
    if (!this.panels.some((p) => p.name === this.active && !p.disabled)) this.active = this.panels.find((p) => !p.disabled)?.name ?? '';
    if (this.panels.map((p) => `${p.name}|${p.disabled ? 1 : 0}`).join('\n') !== names) this.renderList();
    this.renderContent(true);
  }

  /** Re-render the list only (e.g. after a search filter changed). */
  relist(): void {
    this.panels = this.opts.panels();
    if (!this.panels.some((p) => p.name === this.active && !p.disabled)) {
      this.active = this.panels.find((p) => !p.disabled)?.name ?? '';
      this.renderContent(false);
    }
    this.renderList();
  }

  setTitle(t: string): void {
    this.frame.setTitle(t);
  }

  close(): void {
    if (this.closed) return;
    this.closed = true;
    this.unsubNumberStyle?.();
    this.unsubNumberStyle = null;
    window.clearTimeout(this.refreshTimer);
    this.frame.close();
  }
}
