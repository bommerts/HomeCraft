// The UI shell: menu bar, toolbar, side panel tabs, status bar and the
// global keyboard router. Implements the `Ui` part of the App.

import type { App, DialogOptions, Ui } from '../app';
import { commands, entityTypes, sidePanels, toolGroups, tools, workspaceViews, type Field } from '../registry';
import { confirmDialog, isDialogOpen, promptDialog, showDialog, toast } from './dialog';
import { renderFields } from './fields';
import { findCommandForEvent, matchesShortcut, MenuBar, shortcutsOf } from './menus';
import { Toolbar } from './toolbar';
import './panels';

const TEXT_INPUTS = new Set(['text', 'number', 'search', 'email', 'password', 'url', 'tel', '']);

/**
 * Is the key going into a control that uses it as text? Text-like inputs,
 * textareas, selects (type-ahead) and editable content; not checkboxes,
 * radios, buttons or colour inputs, which leave plan shortcuts working.
 */
export function isTyping(e: Event): boolean {
  const t = e.target as HTMLElement | null;
  if (!t || !t.tagName) return false;
  if (t.tagName === 'INPUT') return TEXT_INPUTS.has(((t as HTMLInputElement).getAttribute('type') ?? '').toLowerCase());
  return t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable;
}

const $ = <T extends HTMLElement>(sel: string): T => {
  const el = document.querySelector<T>(sel);
  if (!el) throw new Error(`Missing element ${sel}`);
  return el;
};

export class Shell implements Ui {
  menuBar: MenuBar | null = null;
  toolbar: Toolbar | null = null;
  private activePanel = 'properties';
  private panelScheduled = false;
  private panelDeferred = false;
  private built = false;
  private hint = '';

  constructor(private app: App) {}

  // ---------------------------------------------------------------- Ui

  toast(message: string, kind: 'info' | 'error' | 'success' = 'info'): void {
    toast(message, kind);
  }

  dialog(opts: DialogOptions): Promise<string | null> {
    return showDialog(opts);
  }

  confirm(message: string, okLabel?: string): Promise<boolean> {
    return confirmDialog(message, okLabel);
  }

  prompt(message: string, value?: string): Promise<string | null> {
    return promptDialog(message, value);
  }

  renderFields(el: HTMLElement, fields: Field[]): void {
    renderFields(el, fields);
  }

  refreshPanels(): void {
    if (!this.built || this.panelScheduled) return;
    this.panelScheduled = true;
    requestAnimationFrame(() => {
      this.panelScheduled = false;
      this.toolbar?.refresh();
      this.renderPanel();
    });
  }

  showPanel(id: string): void {
    if (!sidePanels.get(id)) return;
    this.activePanel = id;
    const side = document.querySelector('#sidepanel');
    if (side?.classList.contains('collapsed')) this.setCollapsed(false);
    this.renderTabs();
    this.renderPanel();
  }

  setHint(text: string): void {
    this.hint = text;
    const el = document.querySelector('#status-hint');
    if (el) el.textContent = text;
  }

  /** Status bar text from the editor. */
  setStatus(hint: string, coords: string): void {
    if (hint !== this.hint) this.setHint(hint);
    const c = document.querySelector('#status-coords');
    if (c) c.textContent = coords;
  }

  // ---------------------------------------------------------------- build

  build(): void {
    const app = this.app;
    this.menuBar = new MenuBar(app, $('#menubar'));
    this.menuBar.build();
    this.toolbar = new Toolbar(app, $('#toolbar'));
    this.toolbar.build();
    this.built = true;

    const collapse = $('#side-collapse');
    collapse.addEventListener('click', () => this.setCollapsed(!$('#sidepanel').classList.contains('collapsed')));
    this.setCollapsed(!!app.prefs.get('sidePanelCollapsed'), false);
    this.renderTabs();
    this.renderPanel();

    const body = $('#panel-body');
    body.addEventListener('focusout', () => {
      if (this.panelDeferred) {
        this.panelDeferred = false;
        setTimeout(() => this.refreshPanels(), 0);
      }
    });

    app.store.onChange(() => {
      // The selected item's title can change (renamed room, door restyled...).
      this.updateSelectionStatus();
      this.refreshPanels();
    });
    app.editor.onSelectionChange(() => {
      this.updateSelectionStatus();
      this.refreshPanels();
    });
    app.editor.onToolChange(() => this.refreshPanels());
    app.prefs.onChange(() => this.refreshPanels());
    sidePanels.onChange(() => {
      this.renderTabs();
      this.refreshPanels();
    });
    // Commands, tools and views registered after start-up show up in the menus and toolbar.
    for (const reg of [commands, tools, toolGroups, workspaceViews]) reg.onChange(() => this.rebuildChromeSoon());

    window.addEventListener('keydown', (e) => this.onKey(e));
    this.updateSelectionStatus();
  }

  private chromeScheduled = false;

  private rebuildChromeSoon(): void {
    if (this.chromeScheduled) return;
    this.chromeScheduled = true;
    setTimeout(() => {
      this.chromeScheduled = false;
      this.rebuildChrome();
    }, 0);
  }

  /** Rebuild menus and toolbar (after registries change at runtime). */
  rebuildChrome(): void {
    if (!this.built) return;
    this.menuBar?.build();
    this.toolbar?.build();
  }

  private setCollapsed(collapsed: boolean, save = true): void {
    const side = $('#sidepanel');
    side.classList.toggle('collapsed', collapsed);
    $('#side-collapse').textContent = collapsed ? '‹' : '›';
    $('#side-collapse').title = collapsed ? 'Show side panel' : 'Hide side panel';
    if (save) this.app.prefs.set('sidePanelCollapsed', collapsed);
  }

  private renderTabs(): void {
    const tabs = $('#panel-tabs');
    tabs.replaceChildren();
    const panels = sidePanels.sorted();
    if (!panels.some((p) => p.id === this.activePanel) && panels[0]) this.activePanel = panels[0].id;
    for (const p of panels) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'panel-tab' + (p.id === this.activePanel ? ' active' : '');
      b.textContent = p.label;
      b.addEventListener('click', () => this.showPanel(p.id));
      tabs.append(b);
    }
  }

  private renderPanel(): void {
    const body = document.querySelector<HTMLElement>('#panel-body');
    if (!body) return;
    const active = document.activeElement;
    if (active && body.contains(active) && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA' || active.tagName === 'SELECT')) {
      // Don't yank a field out from under the user; refresh when focus leaves.
      this.panelDeferred = true;
      return;
    }
    const panel = sidePanels.get(this.activePanel);
    const scroll = body.scrollTop;
    body.replaceChildren();
    if (!panel) return;
    try {
      panel.render(this.app, body);
    } catch (err) {
      console.error(`Panel "${panel.id}" failed`, err);
      body.textContent = 'This panel failed to load. See the console for details.';
    }
    body.scrollTop = scroll;
  }

  private updateSelectionStatus(): void {
    const el = document.querySelector('#status-sel');
    if (!el) return;
    const sel = this.app.selection;
    if (!sel.length) el.textContent = '';
    else if (sel.length === 1) {
      let t = sel[0].type;
      try {
        t = entityTypes.get(sel[0].type)?.title(this.app, sel[0].id) ?? t;
      } catch {
        // keep type id
      }
      el.textContent = `Selected: ${t}`;
    } else el.textContent = `${sel.length} items selected`;
  }

  // ---------------------------------------------------------------- keys

  private onKey(e: KeyboardEvent): void {
    if (e.defaultPrevented || isDialogOpen() || isTyping(e)) return;
    const app = this.app;
    if (this.menuBar?.isOpen && e.key === 'Escape') {
      this.menuBar.close();
      e.preventDefault();
      return;
    }
    if (app.layout === 'walk') {
      // Movement keys belong to the walker; Esc (once the mouse is released) leaves.
      if (e.key === 'Escape') {
        e.preventDefault();
        app.setLayout('split');
      }
      return;
    }
    const planActive = app.layout === 'plan' || app.layout === 'split';
    const planShowing = planActive || app.layout === '3d';
    const view = planShowing ? undefined : workspaceViews.get(app.layout);
    if (view?.keyDown) {
      let handled = false;
      try {
        handled = view.keyDown(app, e);
      } catch (err) {
        console.error(err);
      }
      if (handled) {
        e.preventDefault();
        return;
      }
    }
    if (planActive && app.editor.handleKey(e)) {
      e.preventDefault();
      return;
    }
    const cmd = findCommandForEvent(e);
    if (cmd) {
      e.preventDefault();
      let enabled = true;
      try {
        enabled = cmd.enabled ? cmd.enabled(app) : true;
      } catch {
        enabled = false;
      }
      if (enabled) app.runCommand(cmd.id);
      return;
    }
    const wv = workspaceViews.all().find((w) => shortcutsOf(w).some((s) => matchesShortcut(e, s)));
    if (wv) {
      e.preventDefault();
      app.setLayout(wv.id);
      return;
    }
    // Plan editing keys never reach the hidden plan behind a workspace view.
    if (planShowing && app.editor.handleEditKey(e)) {
      e.preventDefault();
      return;
    }
    if (!e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey && e.key.length === 1) {
      const k = e.key.toLowerCase();
      const tool = tools.all().find((t) => t.key && t.key.toLowerCase() === k);
      if (tool) {
        e.preventDefault();
        app.setTool(tool.id);
      }
    }
  }
}
