// Undo preferences and the Action History side window (Chief: Preferences >
// General > Undo / Maximum Undos; View > Action History lists the recorded
// steps and jumps to any of them).

import type { App } from './app';
import { DEFAULT_MAX_UNDOS } from './model';
import { commands, entityTypes, registerCommand, registerPrefsSection, registerSidePanel, tools, workspaceViews } from './registry';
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
/**
 * The command being run: its label names the steps recorded while it runs
 * and, for a command that returns a promise (one that waits for a dialog),
 * until that promise settles or the tool changes. A command run from inside
 * another hands the name back when it ends.
 */
interface Running {
  label: string;
  prev: Running | null;
  done: boolean;
}
let running: Running | null = null;

/** Apply the undo preferences to the store and name recorded steps after the tool or command. Idempotent. */
export function installPlanHistory(app: App, editor: { onToolChange(fn: () => void): void } | null = app.editor ?? null): void {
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
    app.runCommand = (id: string): void | Promise<void> => {
      const c = commands.get(id);
      const mine: Running | null = c ? { label: c.label.replace(/[.…]+$/, ''), prev: running, done: false } : null;
      if (mine) running = mine;
      let result: void | Promise<void> = undefined;
      try {
        result = run(id);
        return result;
      } finally {
        const done = (): void => {
          if (!mine) return;
          mine.done = true;
          while (running?.done) running = running.prev;
        };
        // A command that waits for a dialog records its step when the dialog closes.
        if (result && typeof (result as Promise<void>).then === 'function') (result as Promise<void>).then(done, done);
        else done();
      }
    };
    // Picking a tool ends any command still waiting (steps are the tool's now).
    editor?.onToolChange(() => (running = null));
  }
  app.store.labelProvider = () => {
    if (running) return running.label;
    // A workspace view in front (Layout, Materials List): its own edits, not the hidden plan's tool or selection.
    const ws = workspaceViews.get(app.layout);
    if (ws) return `Edit ${ws.label}`;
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
  private lastSig = '';
  constructor(private app: App) {}

  render(host: HTMLElement): void {
    this.host = host;
    this.lastSig = '';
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
    const uLast = undo.at(-1);
    const rFirst = redo[0];
    const sig = `${store.undoEnabled ? 1 : 0}|${undo.length}|${uLast?.time ?? 0}|${uLast?.label ?? ''}|${redo.length}|${rFirst?.time ?? 0}|${rFirst?.label ?? ''}`;
    if (sig === this.lastSig) return;
    this.lastSig = sig;
    const keepFocus = typeof document !== 'undefined' && host.contains(document.activeElement) && document.activeElement?.tagName === 'OL';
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
    if (keepFocus) list.focus({ preventScroll: true });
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
