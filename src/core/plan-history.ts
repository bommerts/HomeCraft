// Undo preferences and the Action History side window (Chief: Preferences >
// General > Undo / Maximum Undos; View > Action History lists the recorded
// steps and jumps to any of them).

import type { App } from './app';
import { DEFAULT_MAX_UNDOS } from './model';
import { commands, entityTypes, registerCommand, registerPrefsSection, registerSidePanel, tools } from './registry';
import './plan-history.css';

const PREF_UNDO = 'undoEnabled';
const PREF_MAX = 'maxUndos';

/** Preferences > General: Undo on/off and Maximum Undos (1–100, default 50). */
export function undoPrefs(app: App): { enabled: boolean; max: number } {
  const on = app.prefs.get(PREF_UNDO);
  const max = Number(app.prefs.get(PREF_MAX));
  return {
    enabled: on !== false,
    max: Number.isFinite(max) && max >= 1 ? Math.min(100, Math.round(max)) : DEFAULT_MAX_UNDOS,
  };
}

let installed = false;
/** The command being run (its label names the steps it records), and when it started. */
let running: { label: string; at: number } | null = null;

/** Apply the undo preferences to the store and name recorded steps after the tool or command. Idempotent. */
export function installPlanHistory(app: App): void {
  if (installed) return;
  installed = true;
  const apply = (): void => {
    const p = undoPrefs(app);
    app.store.undoEnabled = p.enabled;
    app.store.maxUndos = p.max;
    app.store.trimHistory();
  };
  apply();
  app.prefs.onChange(apply);
  const run = app.runCommand?.bind(app);
  if (run) {
    app.runCommand = (id: string): void => {
      const c = commands.get(id);
      running = c ? { label: c.label.replace(/[.…]+$/, ''), at: performance.now() } : null;
      try {
        run(id);
      } finally {
        // Commands that open a dialog record their step a little later.
        const mine = running;
        setTimeout(() => {
          if (running === mine) running = null;
        }, 1500);
      }
    };
  }
  app.store.labelProvider = () => {
    if (running && performance.now() - running.at < 1500) return running.label;
    const t = tools.get(app.tool);
    if (t && t.id !== 'select') return t.label;
    // Select Objects: name what was edited (a Specification dialog, an edit handle...).
    const sel = app.selection ?? [];
    if (sel.length === 1) {
      try {
        const title = entityTypes.get(sel[0].type)?.title(app, sel[0].id);
        if (title) return `Edit ${title}`;
      } catch {
        // fall through
      }
    }
    if (sel.length > 1) return `Edit ${sel.length} Objects`;
    return null;
  };
  app.store.onChange(() => panel?.refresh());
}

registerPrefsSection({
  id: 'core.undo',
  title: 'Undo',
  order: 5,
  path: ['General'],
  keywords: ['undo', 'redo', 'history', 'maximum undos'],
  fields: (app) => {
    const p = undoPrefs(app);
    return [
      { kind: 'checkbox', label: 'Enable Undo', value: p.enabled, set: (v) => app.prefs.set(PREF_UNDO, v) },
      { kind: 'number', label: 'Maximum Undos', value: p.max, min: 1, max: 100, step: 1, set: (v) => app.prefs.set(PREF_MAX, Math.max(1, Math.min(100, Math.round(v)))) },
    ];
  },
});

// ---------------------------------------------------------------- Action History side window

const timeText = (t: number): string => new Date(t).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', second: '2-digit' });

class ActionHistoryPanel {
  private host: HTMLElement | null = null;
  private pending = false;
  constructor(private app: App) {}

  render(host: HTMLElement): void {
    this.host = host;
    this.draw();
  }

  /** Redraw after the next change settles (many commits can arrive in one frame). */
  refresh(): void {
    if (!this.host?.isConnected || this.pending) return;
    this.pending = true;
    requestAnimationFrame(() => {
      this.pending = false;
      if (this.host?.isConnected) this.draw();
    });
  }

  private draw(): void {
    const host = this.host;
    if (!host) return;
    const store = this.app.store;
    const { undo, redo } = store.history();
    host.replaceChildren();
    host.classList.add('ah-window');
    const bar = document.createElement('div');
    bar.className = 'ah-bar';
    const mk = (label: string, title: string, enabled: boolean, fn: () => void): void => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = label;
      b.title = title;
      b.disabled = !enabled;
      b.addEventListener('click', fn);
      bar.append(b);
    };
    mk('Undo', 'Undo the last step (Ctrl+Z)', store.canUndo, () => this.app.runCommand('edit.undo'));
    mk('Redo', 'Redo the next step (Ctrl+Y)', store.canRedo, () => this.app.runCommand('edit.redo'));
    host.append(bar);
    const list = document.createElement('ol');
    list.className = 'ah-list';
    list.setAttribute('role', 'listbox');
    list.tabIndex = 0;
    const item = (label: string, time: string, index: number, state: 'done' | 'current' | 'undone'): void => {
      const li = document.createElement('li');
      li.className = `ah-item ${state}`;
      li.setAttribute('role', 'option');
      li.setAttribute('aria-selected', String(state === 'current'));
      const name = document.createElement('span');
      name.className = 'ah-label';
      name.textContent = label;
      const when = document.createElement('span');
      when.className = 'ah-time';
      when.textContent = time;
      li.append(name, when);
      li.title = state === 'undone' ? 'Redo up to this step' : state === 'current' ? 'The plan as it is now' : 'Undo back to this step';
      li.addEventListener('click', () => store.goToHistory(index));
      list.append(li);
    };
    const position = undo.length;
    item('Open Plan', '', 0, position === 0 ? 'current' : 'done');
    undo.forEach((e, i) => item(e.label, timeText(e.time), i + 1, i + 1 === position ? 'current' : 'done'));
    redo.forEach((e, i) => item(e.label, timeText(e.time), position + i + 1, 'undone'));
    host.append(list);
    if (!undo.length && !redo.length) {
      const note = document.createElement('p');
      note.className = 'ah-note';
      note.textContent = store.undoEnabled ? 'Edits you make are listed here. Click a step to go back to it.' : 'Undo is turned off (Preferences > General).';
      host.append(note);
    }
    list.querySelector('.current')?.scrollIntoView({ block: 'nearest' });
    list.addEventListener('keydown', (e) => {
      if (e.key === 'ArrowUp' && store.canUndo) store.undo();
      else if (e.key === 'ArrowDown' && store.canRedo) store.redo();
      else return;
      e.preventDefault();
    });
  }
}

let panel: ActionHistoryPanel | null = null;

registerSidePanel({
  id: 'action-history',
  label: 'Action History',
  title: 'Action History',
  order: 60,
  dock: 'right',
  render(app, host) {
    panel ??= new ActionHistoryPanel(app);
    panel.render(host);
  },
});

registerCommand({
  id: 'view.actionHistory',
  label: 'Action History',
  menu: 'View',
  order: 40,
  description: 'Show the list of recorded actions; click one to undo or redo back to it.',
  checked: (app) => !!app.ui?.sideWindows?.isOpen('action-history'),
  run: (app) => app.ui.sideWindows.toggle('action-history'),
});
