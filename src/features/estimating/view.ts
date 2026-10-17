// The Materials List: a workspace view (Chief Architect's Materials List
// window) with the live, priced list or a saved Report — scope, search, Sum
// similar rows, grouping with subtotals, sorting, row selection, editable
// cells (Chief's columns), line items added by hand, Update From / to Master
// List, saving, the Specification dialog, find-in-plan, print and export —
// and a Master List tab to view, edit, import and export the prices shared
// by every plan.

import type { App } from '../../core/app';
import type { EntityRef, Field } from '../../core/registry';
import { entityTypes } from '../../core/registry';
import { isMetric } from '../../core/units';
import { roomName } from '../rooms/index';
import { ESTIMATE_CATEGORIES } from './categories';
import type { Scope } from './collect';
import { COLUMNS, NUMERIC_COLUMNS } from './columns';
import { displayUnit, formatMoney, formatQty, parseNumber, type Row } from './costing';
import {
  addManualRow,
  addReportRow,
  addRowsToMaster,
  computeRows,
  defaultListSpec,
  deleteManualRows,
  deleteReportRows,
  exportDoc,
  FOOTNOTE,
  listPrefs,
  listView,
  resetRows,
  saveLiveList,
  saveReport,
  savedList,
  scopeLabel,
  setCost,
  setListPrefs,
  updateManualRow,
  updateReportRow,
  updateRowsFromMaster,
  updateSavedList,
  type ListSource,
  type ListView,
} from './estimate';
import { parsePriceListCSV, priceListToCSV, toDelimited, toExcelXml, toHtml, type PriceRow } from './export';
import { openManagement } from './manage';
import { masterList, replaceMaster, updateMaster } from './master';
import { DEFAULT_PRICES, lookupDefaultPrice, type PriceSource } from './prices';
import { openSpecDialog } from './spec-dialog';
import { ESTIMATE_UNITS, settingsOf, type ColumnId, type CostEntry, type ListSpec, type ManualRow, type ReportRow } from './types';

export const VIEW_ID = 'materials-list';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(label: string, onClick: () => void, opts: { cls?: string; title?: string } = {}): HTMLButtonElement {
  const b = h('button', opts.cls, label);
  b.type = 'button';
  if (opts.title) b.title = opts.title;
  b.addEventListener('click', onClick);
  return b;
}

const SOURCE_LABEL: Record<PriceSource, string> = {
  plan: 'This plan',
  master: 'Master List',
  item: 'Item default',
  list: 'Built-in',
  none: 'No price',
};

const SOURCE_TIP: Record<PriceSource, string> = {
  plan: 'Price typed in this plan (saved with the plan). Clear the cell to use the Master List or the default.',
  master: 'Price from your Master List (shared by every plan). Type a price to set one for this plan only.',
  item: 'Default price supplied with the item. Type a price to set your own.',
  list: 'Built-in price list (typical 2026 US average). Type a price to set your own.',
  none: 'No price yet. Type a price.',
};

/** Plan name for titles and file names. */
export function planName(app: App): string {
  const fromPath = app.filePath?.split(/[\\/]/).pop()?.replace(/\.(house|json)$/i, '');
  if (fromPath) return fromPath;
  const t = document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim();
  return t && t !== 'Open 3D House Designer' && t !== 'Untitled' ? t : 'My House';
}

function fileSafe(s: string): string {
  return s.replace(/[\\/:*?"<>|]+/g, ' ').replace(/\s+/g, ' ').trim() || 'Materials List';
}

// ---------------------------------------------------------------------------
// Estimate settings fields (also in Default Settings > Estimating)

export function settingsFields(app: App): Field[] {
  const s = settingsOf(app.store.data.estimateSettings);
  const set = (patch: Record<string, unknown>): void =>
    app.store.commit((d) => {
      d.estimateSettings = { ...(d.estimateSettings ?? {}), ...patch };
    });
  const metric = isMetric();
  const coverage = metric ? Math.round(((s.paintCoverage * 0.09290304) / 3.785411784) * 10) / 10 : s.paintCoverage;
  return [
    { kind: 'number', label: 'Default markup', value: s.markup, min: -100, max: 1000, step: 1, unit: '%', set: (v) => set({ markup: v }) },
    { kind: 'number', label: 'Sales tax on materials', value: s.taxRate, min: 0, max: 100, step: 0.25, unit: '%', set: (v) => set({ taxRate: v }) },
    { kind: 'number', label: 'Flooring waste', value: s.flooringWaste, min: 0, max: 100, step: 1, unit: '%', set: (v) => set({ flooringWaste: v }) },
    {
      kind: 'number',
      label: 'Paint coverage per coat',
      value: coverage,
      min: metric ? 1 : 50,
      max: metric ? 50 : 2000,
      step: metric ? 0.1 : 10,
      unit: metric ? 'm²/L' : 'sf/gal',
      set: (v) => set({ paintCoverage: metric ? (v * 3.785411784) / 0.09290304 : v }),
    },
    { kind: 'number', label: 'Paint coats', value: s.paintCoats, min: 1, max: 6, step: 1, set: (v) => set({ paintCoats: Math.round(v) }) },
    { kind: 'checkbox', label: 'Prime new drywall before painting', value: s.primer, set: (v) => set({ primer: v }) },
  ];
}

export async function openSettingsDialog(app: App): Promise<void> {
  await app.ui.dialog({
    title: 'Estimate Settings',
    width: '440px',
    body: (el) => {
      const p = h('p', 'muted', 'Saved with the plan; changes can be undone. The same settings are under Edit › Default Settings › Estimating.');
      el.append(p);
    },
    sections: [{ title: 'Estimating', fields: settingsFields(app) }],
    buttons: [{ id: 'ok', label: 'Close', primary: true }],
  });
}

// ---------------------------------------------------------------------------
// Printing and small pop-up menus

/** Print an HTML document through a hidden frame (works in the browser and the desktop app). */
export function printHtml(html: string): void {
  const frame = h('iframe');
  frame.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden';
  frame.setAttribute('aria-hidden', 'true');
  document.body.append(frame);
  const doc = frame.contentDocument;
  if (!doc || !frame.contentWindow) {
    frame.remove();
    return;
  }
  doc.open();
  doc.write(html);
  doc.close();
  const win = frame.contentWindow;
  const done = (): void => {
    setTimeout(() => frame.remove(), 1000);
  };
  win.addEventListener('afterprint', done, { once: true });
  setTimeout(() => {
    try {
      win.focus();
      win.print();
    } finally {
      // Some browsers never fire afterprint for a hidden frame.
      setTimeout(done, 60_000);
    }
  }, 50);
}

interface MenuItem {
  label: string;
  sub?: string;
  disabled?: boolean;
  separator?: boolean;
  run(): void;
}

/** A drop-down menu under a toolbar button. */
function popupMenu(anchor: HTMLElement, items: MenuItem[]): void {
  document.querySelector('.est-menu')?.remove();
  const menu = h('div', 'popover est-menu');
  menu.setAttribute('role', 'menu');
  for (const it of items) {
    if (it.separator) menu.append(h('div', 'est-menu-sep'));
    const b = button('', () => {
      close();
      it.run();
    });
    b.className = 'menu-item est-menu-item';
    b.setAttribute('role', 'menuitem');
    b.disabled = !!it.disabled;
    b.append(h('span', 'est-menu-label', it.label));
    if (it.sub) b.append(h('span', 'est-menu-sub', it.sub));
    menu.append(b);
  }
  document.body.append(menu);
  const r = anchor.getBoundingClientRect();
  menu.style.top = `${Math.min(r.bottom + 4, window.innerHeight - menu.offsetHeight - 8)}px`;
  menu.style.left = `${Math.max(8, Math.min(r.right - menu.offsetWidth, window.innerWidth - menu.offsetWidth - 8))}px`;
  const onDown = (e: Event): void => {
    if (!menu.contains(e.target as Node) && e.target !== anchor) close();
  };
  const onKey = (e: KeyboardEvent): void => {
    const buttons = [...menu.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === 'Escape') {
      e.stopPropagation();
      e.preventDefault();
      close();
      anchor.focus();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.stopPropagation();
      e.preventDefault();
      buttons[(i + (e.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length]?.focus();
    }
  };
  function close(): void {
    menu.remove();
    document.removeEventListener('pointerdown', onDown, true);
    window.removeEventListener('keydown', onKey, true);
  }
  document.addEventListener('pointerdown', onDown, true);
  window.addEventListener('keydown', onKey, true);
  menu.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
}

// ---------------------------------------------------------------------------
// The view

type MasterShow = 'master' | 'used' | 'all';

interface MasterRow {
  code: string;
  description: string;
  unit: Row['unit'];
  /** The Master List entry (exact code), if any. */
  entry?: CostEntry;
  /** What applies without a Master List value. */
  fallback: { unitCost: number; labor: number; waste?: number; source: PriceSource };
  /** This plan overrides the price. */
  planPrice?: number;
  used: boolean;
}

type CellPatch = { col: ColumnId; value: string };

export class MaterialsListView {
  scope: Scope = { kind: 'all' };
  /** A saved Materials List or Report shown instead of the unsaved list. */
  listId: string | undefined;
  tab: 'list' | 'master' = 'list';
  query = '';
  private masterQuery = '';
  private masterShow: MasterShow = 'used';
  private collapsed = new Set<string>();
  /** Selected rows (row-number column), by row id. */
  private selected = new Set<string>();
  private anchor: string | undefined;
  private prevLayout = 'split';
  private host: HTMLElement | null = null;
  private root: HTMLElement | null = null;
  private timer = 0;
  private deferred = false;
  private view: ListView | null = null;
  private pendingFocus: string | undefined;

  constructor(private app: App) {
    app.store.onChange(() => this.schedule());
    app.prefs.onChange(() => this.schedule());
  }

  get mounted(): boolean {
    return !!this.host;
  }

  /** The saved list shown, if it still exists. */
  get saved(): ReturnType<typeof savedList> {
    return savedList(this.app, this.listId);
  }

  /** What the list shows and how. */
  get source(): ListSource {
    const s = this.saved;
    const spec = s?.spec ?? defaultListSpec(this.app);
    if (s?.kind === 'report') return { scope: s.scope as Scope, spec, report: s };
    return { scope: s ? (s.scope as Scope) : this.scope, spec };
  }

  /** The list's title: the saved name, or "Materials List". */
  get title(): string {
    return this.saved?.name ?? 'Materials List';
  }

  /** Change the specification of the list shown (a saved list keeps its own; an unsaved one sets the defaults). */
  setSpec(spec: ListSpec): void {
    const s = this.saved;
    if (s) updateSavedList(this.app, s.id, { spec });
    else setListPrefs(this.app, { spec });
  }

  /** Show the list (optionally for a scope / on a tab). A scope starts a new, unsaved list. */
  open(scope?: Scope, tab?: 'list' | 'master'): void {
    if (scope) {
      this.scope = scope;
      this.listId = undefined;
      this.query = '';
      this.selected.clear();
    }
    if (tab) this.tab = tab;
    this.show();
  }

  /** Show a saved Materials List or Report. */
  openSaved(id: string): void {
    const s = savedList(this.app, id);
    if (!s) return;
    this.listId = id;
    if (s.kind === 'live') this.scope = s.scope as Scope;
    this.tab = 'list';
    this.query = '';
    this.selected.clear();
    this.show();
  }

  private show(): void {
    const app = this.app;
    if (app.layout !== VIEW_ID) {
      this.prevLayout = app.layout === 'walk' ? 'split' : app.layout;
      app.setLayout(VIEW_ID);
    } else this.render();
  }

  close(): void {
    this.app.setLayout(this.prevLayout && this.prevLayout !== VIEW_ID ? this.prevLayout : 'split');
  }

  mount(el: HTMLElement): void {
    this.host = el;
    this.render();
    this.root?.focus({ preventScroll: true });
  }

  unmount(): void {
    window.clearTimeout(this.timer);
    this.host = null;
    this.root = null;
  }

  keyDown(e: KeyboardEvent): boolean {
    const ctrl = e.ctrlKey || e.metaKey;
    const inField = (e.target as HTMLElement | null)?.closest?.('input, select, textarea');
    if (e.key === 'Escape') {
      // Cancel Selection; with nothing selected Esc does nothing (Chief closes views with Ctrl+W).
      if (!this.selected.size) return false;
      this.selected.clear();
      this.render();
      return true;
    }
    if (ctrl && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'f') {
      this.root?.querySelector<HTMLInputElement>('.est-search')?.focus();
      return true;
    }
    if (ctrl && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'p' && this.tab === 'list') {
      this.print();
      return true;
    }
    if (this.tab === 'list' && !inField) {
      if (ctrl && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'a') {
        for (const r of this.view?.rows ?? []) this.selected.add(r.id);
        this.render();
        return true;
      }
      if ((e.key === 'Delete' || e.key === 'Backspace') && this.selected.size) {
        void this.deleteSelected();
        return true;
      }
    }
    return false;
  }

  /** Re-render soon (after plan or preference changes). */
  schedule(): void {
    if (!this.host) return;
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.render(), 120);
  }

  // ---------------------------------------------------------------- render

  render(): void {
    const host = this.host;
    if (!host) return;
    const active = document.activeElement as HTMLInputElement | null;
    // Never yank a cell out from under the user while they type in it.
    if (active && this.root?.contains(active) && active.classList.contains('est-cell') && active.value !== active.dataset.initial) {
      if (!this.deferred) {
        this.deferred = true;
        active.addEventListener(
          'blur',
          () => {
            this.deferred = false;
            this.schedule();
          },
          { once: true },
        );
      }
      return;
    }
    const focusKey = this.pendingFocus ?? (active && this.root?.contains(active) ? active.dataset.focus : undefined);
    const fromPending = !!this.pendingFocus;
    this.pendingFocus = undefined;
    const sel = !fromPending && active instanceof HTMLInputElement && focusKey ? [active.selectionStart, active.selectionEnd] : null;
    const scroll = this.root?.querySelector<HTMLElement>('.est-scroll')?.scrollTop ?? 0;
    // A floor that no longer exists (deleted, or undone) falls back to the whole plan; so does a deleted saved list.
    if (this.scope.kind === 'level' && !this.app.store.level(this.scope.levelId)) this.scope = { kind: 'all' };
    if (this.listId && !this.saved) this.listId = undefined;

    const root = h('div', 'est-view');
    root.tabIndex = -1;
    root.append(this.header());
    const body = h('div', 'est-body');
    root.append(body);
    if (this.tab === 'list') this.renderList(body);
    else this.renderMaster(body);
    host.replaceChildren(root);
    this.root = root;

    const sc = root.querySelector<HTMLElement>('.est-scroll');
    if (sc) sc.scrollTop = scroll;
    if (focusKey) {
      const el = root.querySelector<HTMLInputElement>(`[data-focus="${CSS.escape(focusKey)}"]`);
      if (el) {
        el.focus({ preventScroll: !fromPending });
        if (fromPending && el instanceof HTMLInputElement) el.select();
        if (sel && el instanceof HTMLInputElement && el.type !== 'checkbox') {
          try {
            el.setSelectionRange(sel[0], sel[1]);
          } catch {
            // not a text input
          }
        }
      }
    } else if (!active || active === document.body || !document.contains(active)) {
      root.focus({ preventScroll: true });
    }
  }

  private header(): HTMLElement {
    const head = h('div', 'est-head');
    const tabs = h('div', 'est-tabs');
    tabs.setAttribute('role', 'tablist');
    for (const [id, label] of [
      ['list', this.title],
      ['master', 'Master List'],
    ] as const) {
      const b = button(label, () => {
        this.tab = id;
        this.render();
      });
      b.className = 'est-tab' + (this.tab === id ? ' active' : '');
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', String(this.tab === id));
      if (id === 'list' && this.saved) b.append(h('span', 'est-badge', this.saved.kind === 'report' ? 'Report' : 'Saved'));
      tabs.append(b);
    }
    // The same document name as the tab and title bar; the tab's own × closes the view (no extra Close button).
    const title = h('div', 'est-plan', document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim() || 'Untitled');
    head.append(tabs, title);
    return head;
  }

  // ---------------------------------------------------------------- list tab

  private scopeSelect(): HTMLSelectElement {
    const app = this.app;
    const sel = h('select', 'fld-input est-scope');
    sel.setAttribute('aria-label', 'Calculate materials for');
    const add = (parent: HTMLElement, value: string, label: string): void => {
      const o = h('option', '', label);
      o.value = value;
      parent.append(o);
    };
    const report = this.source.report;
    if (report) {
      add(sel, 'report', `Report: ${report.scopeLabel || 'Materials'}`);
      sel.disabled = true;
      sel.title = 'A Report is a static copy; it does not recalculate. Calculate a new list from the Tools menu.';
      return sel;
    }
    add(sel, 'all', 'All floors');
    const floors = h('optgroup');
    floors.label = 'Floor';
    for (const l of app.store.data.levels) add(floors, `level:${l.id}`, l.name);
    sel.append(floors);
    const rooms = h('optgroup');
    rooms.label = 'Room';
    const multi = app.store.data.levels.length > 1;
    for (const l of app.store.data.levels) {
      for (const r of app.store.rooms(l.id)) add(rooms, `room:${r.id}`, `${roomName(r)}${multi ? ` — ${l.name}` : ''}`);
    }
    const scope = this.source.scope;
    if (scope.kind === 'room' && !app.store.room(scope.roomId)) add(rooms, `room:${scope.roomId}`, 'Room no longer in the plan');
    if (rooms.childElementCount) sel.append(rooms);
    const selRefs = scope.kind === 'selection' ? scope.refs : app.selection;
    if (selRefs.length) add(sel, 'selection', scope.kind === 'selection' ? scopeLabel(app, scope) : `Selection (${selRefs.length} item${selRefs.length === 1 ? '' : 's'})`);
    sel.value = scope.kind === 'all' ? 'all' : scope.kind === 'level' ? `level:${scope.levelId}` : scope.kind === 'room' ? `room:${scope.roomId}` : 'selection';
    sel.addEventListener('keydown', (e) => e.stopPropagation());
    sel.addEventListener('change', () => {
      const v = sel.value;
      let next: Scope | undefined;
      if (v === 'all') next = { kind: 'all' };
      else if (v.startsWith('level:')) next = { kind: 'level', levelId: v.slice(6) };
      else if (v.startsWith('room:')) next = { kind: 'room', roomId: v.slice(5) };
      else if (v === 'selection' && scope.kind !== 'selection') next = { kind: 'selection', refs: [...app.selection] };
      if (next) {
        // A saved live list keeps what it was calculated for; another scope is a new list.
        this.scope = next;
        this.listId = undefined;
        this.selected.clear();
      }
      sel.blur();
      this.render();
    });
    return sel;
  }

  private checkbox(label: string, checked: boolean, set: (v: boolean) => void, focus: string, disabled = false): HTMLElement {
    const wrap = h('label', 'est-check' + (disabled ? ' disabled' : ''));
    const cb = h('input');
    cb.type = 'checkbox';
    cb.checked = checked;
    cb.disabled = disabled;
    cb.dataset.focus = focus;
    cb.addEventListener('change', () => set(cb.checked));
    wrap.append(cb, h('span', '', label));
    return wrap;
  }

  private searchBox(value: string, placeholder: string, onInput: (v: string) => void, focus: string): HTMLInputElement {
    const s = h('input', 'fld-input est-search');
    s.type = 'search';
    s.placeholder = placeholder;
    s.value = value;
    s.dataset.focus = focus;
    s.setAttribute('aria-label', placeholder);
    s.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') {
        if (s.value) {
          s.value = '';
          onInput('');
        } else s.blur();
      }
    });
    s.addEventListener('input', () => onInput(s.value));
    return s;
  }

  /** The visible columns, in the specification's order (Category only when not grouping). */
  private visibleColumns(spec: ListSpec, group: boolean): ColumnId[] {
    return spec.columns.filter((c) => c.visible && !(group && c.id === 'category')).map((c) => c.id);
  }

  /** Selected rows (with every column's value), or every row shown when none is selected. */
  private targetRows(): { rows: Row[]; all: boolean } {
    const v = this.view;
    if (!v) return { rows: [], all: true };
    const pick = (r: Row): Row => v.raw.get(r.id) ?? r;
    const sel = v.rows.filter((r) => this.selected.has(r.id)).map(pick);
    return sel.length ? { rows: sel, all: false } : { rows: v.rows.map(pick), all: true };
  }

  private renderList(body: HTMLElement): void {
    const app = this.app;
    const prefs = listPrefs(app);
    const src = this.source;
    const report = src.report;
    const view = listView(app, src, prefs, this.query);
    this.view = view;
    for (const id of [...this.selected]) if (!view.rows.some((r) => r.id === id)) this.selected.delete(id);
    const metric = isMetric();

    // Toolbar
    const bar = h('div', 'est-toolbar');
    const scopeWrap = h('label', 'est-field');
    scopeWrap.append(h('span', 'est-field-label', 'Calculate for'), this.scopeSelect());
    bar.append(
      scopeWrap,
      this.searchBox(
        this.query,
        'Search descriptions, codes, comments…',
        (v) => {
          this.query = v;
          this.render();
        },
        'search',
      ),
      this.checkbox('Sum similar rows', report ? false : prefs.sumSimilar, (v) => setListPrefs(app, { sumSimilar: v }), 'sum', !!report),
      this.checkbox('Group by category', prefs.group, (v) => setListPrefs(app, { group: v }), 'group'),
      h('span', 'est-spacer'),
    );
    const canAdd = !!report || src.scope.kind === 'all' || src.scope.kind === 'level';
    const addBtn = button('Add Row', () => this.addRow(), { title: canAdd ? 'Add a line item of your own' : 'Line items can be added to an all-floors or floor list' });
    addBtn.disabled = !canAdd;
    const master = button('Master List ▾', () => this.masterMenu(master), { title: 'Update the selected rows from or to your Master List' });
    const save = button('Save ▾', () => this.saveMenu(save), { title: 'Save this list, generate a Report, or manage saved lists' });
    const spec = button('Specification…', () => openSpecDialog(app, this), { title: 'Categories, columns, options and appearance of this list' });
    const print = button('Print…', () => this.print(), { title: 'Print the list (Ctrl+P)' });
    const exp = button('Export ▾', () => this.exportMenu(exp), { title: 'Save the list as Excel, CSV, HTML or text' });
    bar.append(addBtn, master, save, spec, print, exp);
    body.append(bar);

    if (view.errors.length) {
      const warn = h('div', 'est-warn');
      warn.textContent = `Some estimators failed and were skipped: ${view.errors.map((e) => `${e.id} (${e.message})`).join('; ')}. See the console for details.`;
      body.append(warn);
    }
    const notes: string[] = [];
    if (report) notes.push(`Report generated ${new Date(report.created).toLocaleString('en-US', { dateStyle: 'medium', timeStyle: 'short' })} for ${report.scopeLabel || 'the plan'}. It no longer follows the model; edit any cell.`);
    else if (src.scope.kind === 'room') notes.push('Room lists include the objects in the room, its floor and ceiling finishes, moldings and subflooring, and the wall surfaces facing it; framing, doors and windows are not included.');
    else if (src.scope.kind === 'selection') notes.push('Selection lists include the selected objects and their components (doors and windows in selected walls; the finishes, moldings and subflooring of selected rooms).');
    if (view.hidden) notes.push(`${view.hidden} line item${view.hidden === 1 ? ' is' : 's are'} in hidden categories (Specification › Categories); exports include them.`);
    for (const n of notes) body.append(h('div', 'est-note', n));

    // Table
    const cols = this.visibleColumns(src.spec, prefs.group);
    const scroll = h('div', 'est-scroll');
    const g = src.spec.grid;
    const table = h('table', `est-table est-list${g.horizontal ? ' grid-h' : ''}${g.vertical ? ' grid-v' : ''}${g.solid ? '' : ' grid-dashed'} font-${src.spec.fontSize}`);
    const colgroup = h('colgroup');
    colgroup.append(h('col', 'c-num'));
    for (const c of cols) colgroup.append(h('col', COLUMNS[c].cls));
    table.append(colgroup);
    // Wide enough for the columns shown; the list scrolls sideways in a narrow window.
    table.style.minWidth = `${38 + cols.reduce((s, c) => s + COLUMNS[c].minWidth, 0)}px`;
    const thead = h('thead');
    const hr = h('tr');
    const corner = h('th', 'c-num');
    const all = button('#', () => {
      if (this.selected.size === view.rows.length && view.rows.length) this.selected.clear();
      else for (const r of view.rows) this.selected.add(r.id);
      this.render();
    });
    all.className = 'est-sort est-num-all';
    all.title = 'Select all rows (click again to clear)';
    corner.append(all);
    hr.append(corner);
    for (const c of cols) {
      const def = COLUMNS[c];
      const th = h('th', NUMERIC_COLUMNS.has(c) ? 'n' : '');
      const b = button(def.label, () => {
        const s = prefs.sort;
        const next = !s || s.key !== c ? { key: c, dir: 1 as const } : s.dir === 1 ? { key: c, dir: -1 as const } : null;
        setListPrefs(app, { sort: next });
      });
      b.className = 'est-sort';
      const sorted = prefs.sort?.key === c;
      if (sorted) b.append(h('span', 'est-arrow', prefs.sort!.dir === 1 ? ' ▲' : ' ▼'));
      th.setAttribute('aria-sort', sorted ? (prefs.sort!.dir === 1 ? 'ascending' : 'descending') : 'none');
      b.title = `${def.hint}. Click to sort.`;
      th.append(b);
      hr.append(th);
    }
    thead.append(hr);
    table.append(thead);
    const tbody = h('tbody');
    // Rows in the order shown (by group when grouping), for Shift+click ranges.
    const order = (prefs.group ? view.groups.flatMap((g) => g.rows) : view.rows).map((r) => r.id);
    let n = 0;
    const rowEl = (r: Row): HTMLTableRowElement => {
      n += 1;
      const du = displayUnit(r.unit, metric);
      const tr = h('tr', 'est-row' + (this.selected.has(r.id) ? ' sel' : '') + (r.kind === 'manual' ? ' manual' : ''));
      tr.dataset.id = r.id;
      if (r.refs.length) tr.title = 'Double-click to find in the plan';
      const num = h('td', 'c-num');
      const nb = button(String(n), () => undefined);
      nb.className = 'est-num';
      nb.title = 'Select the row (Shift: a range, Ctrl: add or remove)';
      nb.addEventListener('click', (e) => this.selectRow(r.id, e, order));
      num.append(nb);
      tr.append(num);
      for (const c of cols) tr.append(this.cell(r, c, du));
      tr.addEventListener('dblclick', (e) => {
        if ((e.target as HTMLElement).closest('input, select, button')) return;
        this.findInPlan(r.refs);
      });
      return tr;
    };
    const totalAt = cols.indexOf('total');
    if (prefs.group) {
      for (const grp of view.groups) {
        const open = !this.collapsed.has(grp.category);
        const tr = h('tr', 'est-cat' + (open ? '' : ' closed'));
        const lead = h('td');
        lead.colSpan = 1 + (totalAt >= 0 ? totalAt : cols.length);
        const toggle = button(open ? '▾' : '▸', () => {
          if (open) this.collapsed.add(grp.category);
          else this.collapsed.delete(grp.category);
          this.render();
        });
        toggle.className = 'est-toggle';
        toggle.setAttribute('aria-expanded', String(open));
        toggle.setAttribute('aria-label', `${open ? 'Collapse' : 'Expand'} ${grp.category}`);
        lead.append(toggle, h('span', 'est-cat-name', grp.category), h('span', 'est-cat-count', `${grp.rows.length} item${grp.rows.length === 1 ? '' : 's'}`));
        tr.append(lead);
        if (totalAt >= 0) {
          const sub = h('td', 'n est-subtotal', formatMoney(grp.total));
          sub.title = `Materials ${formatMoney(grp.material)} · Markup ${formatMoney(grp.markup)} · Labor ${formatMoney(grp.labor)}${grp.equipment ? ` · Equipment ${formatMoney(grp.equipment)}` : ''}`;
          tr.append(sub);
          if (cols.length - totalAt - 1 > 0) {
            const rest = h('td');
            rest.colSpan = cols.length - totalAt - 1;
            tr.append(rest);
          }
        }
        tr.addEventListener('click', (e) => {
          if ((e.target as HTMLElement).closest('button')) return;
          toggle.click();
        });
        tbody.append(tr);
        if (open) for (const r of grp.rows) tbody.append(rowEl(r));
        else n += grp.rows.length;
      }
    } else for (const r of view.rows) tbody.append(rowEl(r));
    table.append(tbody);
    scroll.append(table);
    if (!view.rows.length) {
      const empty = h('div', 'est-empty');
      empty.textContent = this.query.trim()
        ? `No line items match “${this.query.trim()}”.`
        : report
          ? 'This Report has no line items. Use Add Row to add some.'
          : src.scope.kind === 'all'
            ? 'Nothing to list yet. Draw walls and rooms, place doors, windows and library objects, and the materials appear here.'
            : `Nothing to list for ${scopeLabel(app, src.scope)}.`;
      scroll.append(empty);
    }
    body.append(scroll);

    // Footer
    const s = view.summary;
    const foot = h('div', 'est-foot');
    const stats = h('div', 'est-stats');
    const stat = (label: string, value: string): HTMLElement => {
      const d = h('div', 'est-stat');
      d.append(h('span', 'est-stat-label', label), h('span', 'est-stat-value', value));
      return d;
    };
    const filtered = this.query.trim() || view.hidden;
    stats.append(
      stat('Line items', `${s.rows}${filtered ? ` of ${view.all.rows}` : ''}`),
      stat('Materials', formatMoney(s.material)),
      stat('Markup', formatMoney(s.markup)),
      stat('Labor', formatMoney(s.labor)),
    );
    if (s.equipment > 0) stats.append(stat('Equipment', formatMoney(s.equipment)));
    if (s.tax > 0) stats.append(stat(`Sales tax ${settingsOf(app.store.data.estimateSettings).taxRate}%`, formatMoney(s.tax)));
    if (this.selected.size) {
      const selRows = view.rows.filter((r) => this.selected.has(r.id));
      stats.append(stat(`${selRows.length} selected`, formatMoney(selRows.reduce((t, r) => t + r.total, 0))));
    }
    const grand = h('div', 'est-grand');
    grand.append(h('span', 'est-stat-label', filtered ? 'Total (shown)' : 'Grand total'), h('span', 'est-grand-value', formatMoney(s.total)));
    foot.append(stats, grand);
    body.append(foot);
    body.append(h('div', 'est-foot-note', FOOTNOTE));
  }

  private selectRow(id: string, e: MouseEvent, order: string[]): void {
    if (e.shiftKey && this.anchor && order.includes(this.anchor)) {
      const a = order.indexOf(this.anchor);
      const b = order.indexOf(id);
      if (!e.ctrlKey && !e.metaKey) this.selected.clear();
      for (let i = Math.min(a, b); i <= Math.max(a, b); i++) this.selected.add(order[i]);
    } else if (e.ctrlKey || e.metaKey) {
      if (this.selected.has(id)) this.selected.delete(id);
      else this.selected.add(id);
      this.anchor = id;
    } else {
      const only = this.selected.size === 1 && this.selected.has(id);
      this.selected.clear();
      if (!only) this.selected.add(id);
      this.anchor = id;
    }
    this.render();
  }

  // ---------------------------------------------------------------- cells

  /** The display text of a cell. */
  private cellText(r: Row, c: ColumnId, du: { label: string; factor: number }): string {
    switch (c) {
      case 'qty':
        return formatQty(r.qty * du.factor, r.unit);
      case 'extra':
        return r.extra > 0 ? formatQty(r.extra * du.factor, r.unit) : '';
      case 'unit':
        return du.label;
      case 'unitCost':
        return formatMoney(r.unitCost / du.factor);
      case 'labor':
        return formatMoney(r.labor / du.factor);
      case 'equipment':
        return r.equipment ? formatMoney(r.equipment / du.factor) : '';
      case 'markup':
        return `${Math.round(r.markup * 100) / 100}`;
      case 'total':
        return formatMoney(r.total);
      case 'notes':
        return r.userNotes ?? '';
      case 'code':
        return r.sku;
      default:
        return String(r[c] ?? '');
    }
  }

  private cell(r: Row, c: ColumnId, du: { label: string; factor: number }): HTMLTableCellElement {
    const def = COLUMNS[c];
    const num = NUMERIC_COLUMNS.has(c);
    const editable = def.edit.includes(r.kind);
    const text = this.cellText(r, c, du);
    if (!editable) {
      const td = h('td', [num ? 'n' : '', def.cls, c === 'code' ? 'mono' : '', c === 'qty' ? '' : ''].filter(Boolean).join(' '), text);
      if (c === 'total') td.title = `Materials ${formatMoney(r.material)} · Markup ${formatMoney(r.markupAmount)} · Labor ${formatMoney(r.laborAmount)}${r.equipmentAmount ? ` · Equipment ${formatMoney(r.equipmentAmount)}` : ''}`;
      else if (c === 'qty' && r.kind === 'live') td.title = `${r.qty * du.factor} ${du.label} (calculated)`;
      else if (text) td.title = text;
      return td;
    }
    const td = h('td', `edit ${num ? 'n ' : ''}${def.cls}`);
    const focus = `${r.id}|${c}`;
    if (def.editor === 'category' || def.editor === 'unit' || (def.editor === 'floor' && r.kind === 'manual')) {
      td.append(this.selectCell(r, c, focus));
      return td;
    }
    const input = h('input', `est-cell${r.own[c] ? ' src-plan' : ''}${c === 'unitCost' && r.kind === 'live' ? ` src-${r.source}` : ''}${c === 'code' ? ' mono' : ''}`);
    input.value = text;
    input.dataset.initial = text;
    input.dataset.focus = focus;
    input.dataset.col = c;
    if (num) input.inputMode = 'decimal';
    if (c === 'notes') {
      input.classList.add('est-notes');
      input.placeholder = r.notes;
      input.title = r.userNotes ? `Your comment${r.notes ? ` (calculated: ${r.notes})` : ''}` : r.notes || 'Add a comment';
    } else if (c === 'unitCost' && r.kind === 'live') input.title = SOURCE_TIP[r.source];
    else if (c === 'extra' && r.kind === 'live') input.title = r.own.extra ? 'Extra you typed for this item. Clear the cell to use the waste percentage again.' : 'Waste allowance. Type an amount to replace it.';
    else input.title = r.own[c] ? `${def.label} you set for this item. Clear the cell to go back.` : def.hint;
    input.setAttribute('aria-label', `${r.item || 'Row'} ${def.label}`);
    this.wireCell(input, (t) => this.commitCell(r, { col: c, value: t }, du));
    td.append(input);
    return td;
  }

  private selectCell(r: Row, c: ColumnId, focus: string): HTMLSelectElement {
    const s = h('select', `est-cell est-select${r.own[c] ? ' src-plan' : ''}`);
    s.dataset.focus = focus;
    s.dataset.col = c;
    const add = (value: string, label: string): void => {
      const o = h('option', '', label);
      o.value = value;
      s.append(o);
    };
    let value = '';
    if (c === 'category') {
      for (const cat of ESTIMATE_CATEGORIES) add(cat, cat);
      if (!(ESTIMATE_CATEGORIES as readonly string[]).includes(r.category)) add(r.category, r.category);
      value = r.category;
    } else if (c === 'unit') {
      for (const u of ESTIMATE_UNITS) add(u, u);
      value = r.unit;
    } else {
      add('', 'All floors');
      for (const l of this.app.store.data.levels) add(l.id, l.name);
      value = r.levelIds[0] ?? '';
    }
    s.value = value;
    // A committed choice must not hold back re-rendering (see render()).
    s.dataset.initial = s.value;
    s.setAttribute('aria-label', `${r.item || 'Row'} ${COLUMNS[c].label}`);
    s.title = COLUMNS[c].hint;
    s.addEventListener('keydown', (e) => e.stopPropagation());
    s.addEventListener('change', () => {
      s.dataset.initial = s.value;
      this.commitCell(r, { col: c, value: s.value }, { label: r.unit, factor: 1 });
    });
    return s;
  }

  /** Save a typed cell. Returns false when the text is not valid. */
  private commitCell(r: Row, p: CellPatch, du: { label: string; factor: number }): boolean {
    const app = this.app;
    const t = p.value.trim();
    const c = p.col;
    const isNum = NUMERIC_COLUMNS.has(c);
    let n: number | undefined;
    if (isNum && t !== '') {
      const v = parseNumber(t);
      if (v === null || (c !== 'markup' && v < 0)) return false;
      n = v;
    }
    // Typed numbers are in display units: quantities convert by ÷ factor, prices by × factor.
    const toBase = (v: number | undefined): number | undefined => {
      if (v === undefined) return undefined;
      if (c === 'qty' || c === 'extra') return v / du.factor;
      if (c === 'unitCost' || c === 'labor' || c === 'equipment') return v * du.factor;
      return v;
    };
    const value = toBase(n);
    if (r.kind === 'live') {
      const code = r.code;
      switch (c) {
        case 'category':
          setCost(app, code, { category: t && t !== r.calcCategory ? t : undefined });
          if (t && t !== r.category && this.collapsed.has(t)) this.collapsed.delete(t);
          return true;
        case 'item':
          setCost(app, code, { descriptionEdit: t && t !== r.calcItem ? t : undefined });
          return true;
        case 'code':
          setCost(app, code, { sku: t && t !== code ? t : undefined });
          return true;
        case 'notes':
          setCost(app, code, { notes: t || undefined });
          return true;
        case 'extra': {
          // The Extra typed for this row; spread over the code's rows when they are not summed.
          let typed = value;
          if (typed !== undefined && this.view) {
            const rows = [...this.view.raw.values()].filter((x) => x.kind === 'live' && x.code === code);
            const totalQty = rows.reduce((s, x) => s + x.qty, 0);
            if (r.qty > 0 && totalQty > r.qty) typed = (typed * totalQty) / r.qty;
          }
          setCost(app, code, { extra: typed });
          return true;
        }
        case 'unitCost':
        case 'markup':
        case 'labor':
        case 'equipment':
          setCost(app, code, { [c]: value });
          return true;
        case 'subcategory':
        case 'label':
        case 'supplier':
        case 'manufacturer':
        case 'size':
          setCost(app, code, { [c]: t || undefined });
          return true;
        default:
          return false;
      }
    }
    if (r.kind === 'manual') {
      const id = r.id.slice('manual:'.length);
      const patch: Partial<ManualRow> = {};
      switch (c) {
        case 'item':
          patch.description = t;
          break;
        case 'code':
          patch.code = t || undefined;
          break;
        case 'floor':
          patch.levelId = t || undefined;
          break;
        case 'unit':
          patch.unit = t as ManualRow['unit'];
          break;
        case 'qty':
          patch.qty = value ?? 0;
          break;
        case 'category':
          patch.category = t || 'General';
          break;
        case 'extra':
        case 'unitCost':
        case 'markup':
        case 'labor':
        case 'equipment':
          patch[c] = value;
          break;
        case 'subcategory':
        case 'label':
        case 'supplier':
        case 'manufacturer':
        case 'size':
        case 'notes':
          patch[c] = t || undefined;
          break;
        default:
          return false;
      }
      updateManualRow(app, id, patch);
      return true;
    }
    // Report rows
    const list = this.saved;
    if (!list) return false;
    const id = r.id.slice('report:'.length);
    const patch: Partial<ReportRow> = {};
    switch (c) {
      case 'item':
      case 'code':
      case 'floor':
        patch[c] = t;
        break;
      case 'category':
        patch.category = t || 'General';
        break;
      case 'unit':
        patch.unit = t as ReportRow['unit'];
        break;
      case 'qty':
      case 'extra':
      case 'unitCost':
      case 'markup':
      case 'labor':
      case 'equipment':
        patch[c] = value ?? 0;
        break;
      case 'subcategory':
      case 'label':
      case 'supplier':
      case 'manufacturer':
      case 'size':
      case 'notes':
        patch[c] = t || undefined;
        break;
      default:
        return false;
    }
    updateReportRow(app, list.id, id, patch);
    return true;
  }

  /** Enter commits (and moves down), Esc reverts, blur/Tab commits. */
  private wireCell(input: HTMLInputElement, commit: (text: string) => boolean): void {
    let reverting = false;
    const doCommit = (): void => {
      if (reverting || input.value === input.dataset.initial) return;
      if (!commit(input.value)) {
        input.classList.add('invalid');
        setTimeout(() => input.classList.remove('invalid'), 700);
        input.value = input.dataset.initial ?? '';
      } else input.dataset.initial = input.value;
    };
    // Select the whole value when the cell is entered. A focusing click places
    // the caret after the focus event, so that case selects on mouseup.
    let selectOnUp = false;
    input.addEventListener('mousedown', () => {
      if (document.activeElement !== input) selectOnUp = true;
    });
    input.addEventListener('mouseup', (e) => {
      if (!selectOnUp) return;
      selectOnUp = false;
      e.preventDefault();
      input.select();
    });
    input.addEventListener('focus', () => input.select());
    input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') {
        e.preventDefault();
        const col = input.dataset.col;
        const all = [...(this.root?.querySelectorAll<HTMLInputElement>(`input.est-cell[data-col="${col}"]`) ?? [])];
        const next = all[all.indexOf(input) + (e.shiftKey ? -1 : 1)];
        doCommit();
        if (next) {
          next.focus();
          next.select();
        } else input.blur();
      } else if (e.key === 'Escape') {
        e.preventDefault();
        reverting = true;
        input.value = input.dataset.initial ?? '';
        input.blur();
        reverting = false;
      }
    });
    input.addEventListener('change', doCommit);
  }

  private findInPlan(refs: EntityRef[]): void {
    const app = this.app;
    const live = refs.filter((r) => {
      try {
        return entityTypes.get(r.type)?.exists(app, r.id) ?? false;
      } catch {
        return false;
      }
    });
    if (!live.length) {
      app.ui.toast('This line is not tied to items you can select (it is calculated for the whole plan).');
      return;
    }
    const levelOf = (r: EntityRef): string | undefined => entityTypes.get(r.type)?.levelOf?.(app, r.id);
    const level = levelOf(live[0]);
    const same = live.filter((r) => levelOf(r) === level);
    this.close();
    if (level && level !== app.levelId) app.setLevel(level);
    app.select(same);
  }

  // ---------------------------------------------------------------- row actions

  /** Add Row: a line item of your own (on the list's floor), its Description ready to type. */
  addRow(): void {
    const app = this.app;
    const src = this.source;
    if (src.report) {
      const id = addReportRow(app, src.report.id, { category: 'General', floor: '' });
      this.afterAdd(`report:${id}`);
      return;
    }
    if (src.scope.kind !== 'all' && src.scope.kind !== 'level') {
      app.ui.toast('Line items can be added to an all-floors or floor list.');
      return;
    }
    const id = addManualRow(app, src.scope.kind === 'level' ? { levelId: src.scope.levelId } : {});
    this.afterAdd(`manual:${id}`);
  }

  private afterAdd(rowId: string): void {
    this.query = '';
    this.collapsed.delete('General');
    this.selected.clear();
    this.selected.add(rowId);
    this.pendingFocus = `${rowId}|item`;
    this.render();
  }

  /** Delete the selected rows typed by hand (calculated rows can't be deleted). */
  async deleteSelected(): Promise<void> {
    const app = this.app;
    const rows = (this.view?.rows ?? []).filter((r) => this.selected.has(r.id));
    const manual = rows.filter((r) => r.kind === 'manual').map((r) => r.id.slice('manual:'.length));
    const report = rows.filter((r) => r.kind === 'report').map((r) => r.id.slice('report:'.length));
    if (!manual.length && !report.length) {
      app.ui.toast('Calculated line items follow the model and can’t be deleted. Hide their category in the Specification instead.');
      return;
    }
    const n = manual.length + report.length;
    if (n > 1 && !(await app.ui.confirm(`Delete ${n} line items? You can undo this.`, 'Delete'))) return;
    if (manual.length) deleteManualRows(app, manual);
    if (report.length && this.saved) deleteReportRows(app, this.saved.id, report);
    this.selected.clear();
  }

  private masterMenu(anchor: HTMLElement): void {
    const live = !this.source.report;
    const sel = this.selected.size;
    const what = sel ? `${sel} selected row${sel === 1 ? '' : 's'}` : 'every row shown';
    popupMenu(anchor, [
      { label: 'Update From Master List', sub: live ? `Copy Master List prices into this plan for ${what}` : 'Not available in a Report', disabled: !live, run: () => this.fromMaster() },
      { label: 'Update to Master List', sub: `Save the prices and information of ${what} for every plan`, run: () => void this.toMaster() },
      { label: 'Reset to Default', sub: live ? `Clear what this plan typed for ${what}` : 'Not available in a Report', disabled: !live, separator: true, run: () => void this.resetSelected() },
      { label: 'Open Master List', sub: 'View and edit the prices shared by every plan', separator: true, run: () => this.open(undefined, 'master') },
    ]);
  }

  fromMaster(): void {
    const { rows, all } = this.targetRows();
    const n = updateRowsFromMaster(this.app, rows);
    this.app.ui.toast(n ? `Updated ${n} item${n === 1 ? '' : 's'} from the Master List.` : `No Master List entries for ${all ? 'these items' : 'the selected rows'}. Use Update to Master List first.`, n ? 'success' : 'info');
  }

  async toMaster(): Promise<void> {
    const { rows, all } = this.targetRows();
    if (!rows.length) return;
    // Chief updates the selected rows; with none selected, ask before saving the whole list.
    if (all && rows.length > 1 && !(await this.app.ui.confirm(`No rows are selected. Save all ${rows.length} rows shown to the Master List for every plan?`, 'Save All'))) return;
    const n = addRowsToMaster(this.app, rows);
    this.app.ui.toast(n ? `Saved ${n} item${n === 1 ? '' : 's'} to the Master List.` : 'Nothing to save.', n ? 'success' : 'info');
  }

  private async resetSelected(): Promise<void> {
    const { rows, all } = this.targetRows();
    if (all && !(await this.app.ui.confirm('Clear every price and value this plan typed for the rows shown? The Master List and default prices apply again. You can undo this.', 'Reset'))) return;
    const n = resetRows(this.app, rows);
    if (!n) this.app.ui.toast('Nothing to reset: these rows use the Master List or default values.');
  }

  private saveMenu(anchor: HTMLElement): void {
    const s = this.saved;
    popupMenu(anchor, [
      { label: s ? 'Save As…' : 'Save Materials List…', sub: s ? 'Save a copy of this list under a new name' : 'Keep this list and its specification with the plan', run: () => void this.saveAs() },
      { label: 'Generate a Report…', sub: 'A static copy that no longer follows the model', disabled: !!this.source.report, run: () => void this.generateReport() },
      { label: 'Materials List Management…', sub: 'Open, copy, rename or delete saved lists', separator: true, run: () => openManagement(this.app, this) },
    ]);
  }

  /** Save the list shown as a new saved Live Materials List (or a copy of a Report). */
  async saveAs(): Promise<void> {
    const app = this.app;
    const src = this.source;
    const s = this.saved;
    const suggested = s ? `${s.name} copy` : src.scope.kind === 'all' ? 'Materials List' : scopeLabel(app, src.scope);
    const name = (await app.ui.prompt('Save Materials List as', suggested))?.trim();
    if (!name) return;
    if (s?.kind === 'report') {
      const rows = (this.view ? [...this.view.raw.values()] : []).filter((r) => r.kind === 'report');
      this.listId = saveReport(app, name, src.scope, s.scopeLabel, src.spec, rows);
    } else this.listId = saveLiveList(app, name, src.scope, src.spec);
    app.ui.toast(`Saved “${this.saved?.name ?? name}”.`, 'success');
    this.render();
  }

  /** Generate a Report: a static copy of the list (every row in scope). */
  async generateReport(): Promise<void> {
    const app = this.app;
    const src = this.source;
    if (src.report) return;
    const label = scopeLabel(app, src.scope);
    const name = (await app.ui.prompt('Report name', `${this.saved?.name ?? (src.scope.kind === 'all' ? 'Materials List' : label)} Report`))?.trim();
    if (!name) return;
    const view = listView(app, src, listPrefs(app), '');
    const rows = view.exportRows.map((r) => view.raw.get(r.id) ?? r);
    this.listId = saveReport(app, name, src.scope, label, src.spec, rows);
    this.selected.clear();
    app.ui.toast(`Generated the Report “${this.saved?.name ?? name}”.`, 'success');
    this.render();
  }

  // ---------------------------------------------------------------- print / export

  private doc(): ReturnType<typeof exportDoc> {
    const src = this.source;
    const view = this.view ?? listView(this.app, src, listPrefs(this.app), this.query);
    const label = src.report ? `${src.report.name} (Report: ${src.report.scopeLabel})` : this.saved ? `${this.saved.name} · ${scopeLabel(this.app, src.scope)}` : scopeLabel(this.app, src.scope);
    return exportDoc(this.app, label, view, planName(this.app), src.spec, src.report ? 'Materials List Report' : 'Materials List');
  }

  print(): void {
    printHtml(toHtml(this.doc()));
  }

  private exportMenu(anchor: HTMLElement): void {
    const base = fileSafe(`${planName(this.app)} - ${this.title}`);
    popupMenu(anchor, [
      { label: 'Excel spreadsheet (.xls)', sub: 'Excel 2003 XML with live totals', run: () => void this.save(`${base}.xls`, toExcelXml(this.doc()), 'Excel spreadsheet', 'xls', 'application/vnd.ms-excel') },
      { label: 'CSV (comma-separated)', sub: 'For spreadsheets and estimating software', run: () => void this.save(`${base}.csv`, '﻿' + toDelimited(this.doc(), ','), 'CSV', 'csv', 'text/csv') },
      { label: 'Web page (.html)', sub: 'Printable page', run: () => void this.save(`${base}.html`, toHtml(this.doc()), 'Web page', 'html', 'text/html') },
      { label: 'Text (tab-delimited)', sub: 'Plain text', run: () => void this.save(`${base}.txt`, '﻿' + toDelimited(this.doc(), '\t'), 'Text', 'txt', 'text/plain') },
    ]);
  }

  private async save(name: string, text: string, filterName: string, ext: string, mime: string): Promise<void> {
    const data = this.app.files.isDesktop ? text : new Blob([text], { type: `${mime};charset=utf-8` });
    const saved = await this.app.files.save(name, data, [{ name: filterName, extensions: [ext] }]);
    if (saved) this.app.ui.toast(`Saved ${saved.split(/[\\/]/).pop()}`, 'success');
  }

  // ---------------------------------------------------------------- Master List tab

  private masterRows(): MasterRow[] {
    const app = this.app;
    const master = masterList(app);
    const costs = app.store.data.costs ?? {};
    const out = new Map<string, MasterRow>();
    const fallbackFor = (code: string, unit: Row['unit'], item: string, itemCost?: number, itemLabor?: number): MasterRow['fallback'] => {
      const list = lookupDefaultPrice(code, unit, item);
      if (itemCost !== undefined) return { unitCost: itemCost, labor: itemLabor ?? list?.labor ?? 0, waste: list?.waste, source: 'item' };
      if (list) return { unitCost: list.unitCost, labor: list.labor, waste: list.waste, source: 'list' };
      return { unitCost: 0, labor: 0, source: 'none' };
    };
    // Codes used in this plan.
    const { rows } = computeRows(app, { kind: 'all' }, true, false);
    for (const r of rows) {
      if (r.kind !== 'live' || out.has(r.code)) continue;
      // What applies without the Master List: the item default or the built-in price.
      const withoutMaster = r.source === 'master' || r.source === 'plan' ? fallbackFor(r.code, r.unit, r.item) : { unitCost: r.unitCost, labor: r.labor, source: r.source };
      out.set(r.code, {
        code: r.code,
        description: master[r.code]?.description ?? r.item,
        unit: r.unit,
        entry: master[r.code],
        fallback: withoutMaster,
        planPrice: typeof costs[r.code]?.unitCost === 'number' ? costs[r.code].unitCost : undefined,
        used: true,
      });
    }
    // Master List entries.
    for (const [code, e] of Object.entries(master)) {
      if (out.has(code)) continue;
      const list = DEFAULT_PRICES.find((p) => p.code === code);
      const unit = e.unit ?? list?.unit ?? 'ea';
      out.set(code, { code, description: e.description ?? list?.description ?? '', unit, entry: e, fallback: fallbackFor(code, unit, e.description ?? ''), used: false });
    }
    if (this.masterShow === 'all') {
      for (const p of DEFAULT_PRICES) {
        if (out.has(p.code)) continue;
        out.set(p.code, { code: p.code, description: p.description, unit: p.unit, fallback: { unitCost: p.unitCost, labor: p.labor, waste: p.waste, source: 'list' }, used: false });
      }
    }
    let list = [...out.values()];
    if (this.masterShow === 'master') list = list.filter((r) => r.entry);
    const words = this.masterQuery.toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length)
      list = list.filter((r) => words.every((w) => `${r.code} ${r.description} ${r.unit} ${r.entry?.supplier ?? ''} ${r.entry?.manufacturer ?? ''} ${r.entry?.notes ?? ''}`.toLowerCase().includes(w)));
    return list.sort((a, b) => Number(b.used) - Number(a.used) || a.code.localeCompare(b.code));
  }

  private renderMaster(body: HTMLElement): void {
    const app = this.app;
    const metric = isMetric();
    const master = masterList(app);
    const count = Object.keys(master).length;
    const bar = h('div', 'est-toolbar');
    const showWrap = h('label', 'est-field');
    const show = h('select', 'fld-input');
    for (const [v, label] of [
      ['used', 'Items in this plan and the Master List'],
      ['master', `Master List entries (${count})`],
      ['all', 'Everything (with built-in prices)'],
    ] as const) {
      const o = h('option', '', label);
      o.value = v;
      show.append(o);
    }
    show.value = this.masterShow;
    show.addEventListener('keydown', (e) => e.stopPropagation());
    show.addEventListener('change', () => {
      this.masterShow = show.value as MasterShow;
      show.blur();
      this.render();
    });
    showWrap.append(h('span', 'est-field-label', 'Show'), show);
    bar.append(
      showWrap,
      this.searchBox(
        this.masterQuery,
        'Search codes, descriptions, suppliers…',
        (v) => {
          this.masterQuery = v;
          this.render();
        },
        'master-search',
      ),
      h('span', 'est-spacer'),
      button('Add Entry…', () => void this.addMasterEntry(), { title: 'Add a Master List entry for a code or a code prefix (e.g. flooring/tile-)' }),
      button('Import CSV…', () => void this.importMaster(), { title: 'Read entries from a CSV file: code, description, unit, unitCost, labor…' }),
      button('Export CSV…', () => void this.exportMaster(), { title: 'Save the Master List as a CSV file (a backup, or to share it)' }),
    );
    const clear = button('Clear Master List…', () => void this.clearMaster(), { cls: 'danger', title: 'Remove every Master List entry' });
    clear.disabled = count === 0;
    bar.append(clear);
    body.append(bar);

    const rows = this.masterRows();
    const scroll = h('div', 'est-scroll');
    const table = h('table', 'est-table est-prices grid-h');
    const colgroup = h('colgroup');
    for (const c of ['p-code', 'p-desc', 'c-unit', 'c-money', 'c-money', 'c-money', 'c-pct', 'c-pct', 'c-supplier', 'c-supplier', 'p-src', 'c-notes', 'p-reset']) colgroup.append(h('col', c));
    table.append(colgroup);
    const thead = h('thead');
    const hr = h('tr');
    for (const [label, num] of [
      ['Code', false],
      ['Description', false],
      ['Units', false],
      ['Price', true],
      ['Labor', true],
      ['Equipment', true],
      ['% Markup', true],
      ['Waste %', true],
      ['Supplier', false],
      ['Manufacturer', false],
      ['Source', false],
      ['Comment', false],
      ['', false],
    ] as const) {
      const th = h('th', num ? 'n' : '');
      th.append(h('span', 'est-th', label));
      hr.append(th);
    }
    thead.append(hr);
    table.append(thead);
    const tbody = h('tbody');
    for (const r of rows) {
      const du = displayUnit(r.unit, metric);
      const tr = h('tr', 'est-row' + (r.used ? '' : ' unused'));
      const typed = r.code.startsWith('desc:');
      const codeTd = h('td', `mono p-code${typed ? ' muted' : ''}`, typed ? '(by description)' : r.code);
      codeTd.title = typed ? 'A line item typed without a code: matched by its description' : r.code;
      tr.append(codeTd);
      const key = `master:${r.code}`;
      const e = r.entry;
      const mkText = (field: 'description' | 'supplier' | 'manufacturer' | 'notes', value: string, placeholder = ''): HTMLTableCellElement => {
        const td = h('td', 'edit');
        const input = h('input', `est-cell${e?.[field] !== undefined && field !== 'description' ? ' src-master' : ''}`);
        input.value = value;
        input.dataset.initial = value;
        input.placeholder = placeholder;
        input.dataset.focus = `${key}|${field}`;
        input.dataset.col = `m-${field}`;
        input.setAttribute('aria-label', `${r.code} ${field}`);
        this.wireCell(input, (t) => {
          updateMaster(app, { [r.code]: { [field]: t.trim() || undefined, ...(e ? {} : { description: r.description, unit: r.unit }) } });
          return true;
        });
        td.append(input);
        return td;
      };
      const desc = mkText('description', e?.description ?? '', r.description);
      tr.append(desc, h('td', 'c-unit', du.label));
      const mkNum = (field: 'unitCost' | 'labor' | 'equipment' | 'markup' | 'waste', fallback: number | undefined, money: boolean, factor: number): HTMLTableCellElement => {
        const td = h('td', 'n edit');
        const has = typeof e?.[field] === 'number';
        const value = has ? (e![field] as number) : fallback;
        const input = h('input', `est-cell ${has ? 'src-master' : r.fallback.source === 'none' && field === 'unitCost' ? 'src-none' : 'src-list'}`);
        const text = value === undefined ? '' : money ? formatMoney(value / factor) : `${Math.round(value * 100) / 100}`;
        input.value = has ? text : '';
        input.placeholder = has ? '' : text;
        input.dataset.initial = input.value;
        input.dataset.focus = `${key}|${field}`;
        input.dataset.col = `m-${field}`;
        input.inputMode = 'decimal';
        input.title = has ? 'Master List value (every plan). Clear the cell to remove it.' : `Not in the Master List${text ? ` (${SOURCE_LABEL[r.fallback.source].toLowerCase()}: ${text})` : ''}. Type a value to add it.`;
        input.setAttribute('aria-label', `${r.code} ${field}`);
        this.wireCell(input, (t) => {
          if (t.trim() === '') {
            updateMaster(app, { [r.code]: { [field]: undefined } });
            return true;
          }
          const n = parseNumber(t);
          if (n === null || (field !== 'markup' && n < 0)) return false;
          updateMaster(app, { [r.code]: { [field]: money ? n * factor : n, ...(e ? {} : { description: r.description, unit: r.unit }) } });
          return true;
        });
        td.append(input);
        return td;
      };
      tr.append(
        mkNum('unitCost', r.fallback.unitCost, true, du.factor),
        mkNum('labor', r.fallback.labor, true, du.factor),
        mkNum('equipment', undefined, true, du.factor),
        mkNum('markup', undefined, false, 1),
        mkNum('waste', r.fallback.waste, false, 1),
        mkText('supplier', e?.supplier ?? ''),
        mkText('manufacturer', e?.manufacturer ?? ''),
      );
      const srcLabel = typeof e?.unitCost === 'number' ? 'Master List' : SOURCE_LABEL[r.fallback.source];
      const src = h('td', `p-src src-${typeof e?.unitCost === 'number' ? 'master' : r.fallback.source}`, srcLabel);
      if (r.planPrice !== undefined) {
        src.append(h('span', 'est-plan-mark', ' · plan'));
        src.title = `This plan uses its own price, ${formatMoney(r.planPrice / du.factor)} per ${du.label}.`;
      }
      tr.append(src, mkText('notes', e?.notes ?? ''));
      const resetTd = h('td', 'p-reset');
      if (e) resetTd.append(button('Remove', () => updateMaster(app, { [r.code]: null }), { cls: 'est-reset', title: `Remove ${r.code} from the Master List` }));
      tr.append(resetTd);
      tbody.append(tr);
    }
    table.append(tbody);
    scroll.append(table);
    if (!rows.length) {
      scroll.append(
        h(
          'div',
          'est-empty',
          this.masterQuery.trim()
            ? `No entries match “${this.masterQuery.trim()}”.`
            : this.masterShow === 'master'
              ? 'The Master List is empty. Type prices here, or select rows in a Materials List and choose Master List › Update to Master List.'
              : 'No priced items in this plan yet.',
        ),
      );
    }
    body.append(scroll);
    const foot = h('div', 'est-foot-note');
    foot.textContent =
      'The Master List is saved on this computer and used by every plan: its prices apply wherever a plan has no price of its own. Prices typed in a Materials List are saved with that plan and win over it. A code prefix such as “flooring/tile-” prices every code that starts with it. Built-in prices are typical 2026 US averages.';
    body.append(foot);
  }

  private async addMasterEntry(): Promise<void> {
    const app = this.app;
    const code = (await app.ui.prompt('Code or code prefix for the Master List (e.g. flooring/tile- or object/sofa)', ''))?.trim();
    if (!code) return;
    const known = this.masterRows().find((r) => r.code === code);
    const unit = known?.unit ?? DEFAULT_PRICES.find((x) => x.code === code)?.unit ?? 'ea';
    const fallback = known?.fallback ?? (() => {
      const list = lookupDefaultPrice(code, unit);
      return { unitCost: list?.unitCost ?? 0, labor: list?.labor ?? 0 };
    })();
    updateMaster(app, { [code]: { unitCost: fallback.unitCost, labor: fallback.labor, description: known?.description ?? DEFAULT_PRICES.find((x) => x.code === code)?.description, unit } });
    this.masterShow = 'master';
    this.pendingFocus = `master:${code}|unitCost`;
    this.render();
  }

  private async importMaster(): Promise<void> {
    const app = this.app;
    const f = await app.files.open([{ name: 'Master List', extensions: ['csv', 'txt'] }]);
    if (!f?.text) return;
    const { entries, count, skipped } = parsePriceListCSV(f.text);
    if (!count) {
      app.ui.toast('No entries found. Expected columns: code, description, unit, unitCost, labor.', 'error');
      return;
    }
    updateMaster(app, entries);
    this.masterShow = 'master';
    this.render();
    app.ui.toast(`Imported ${count} entr${count === 1 ? 'y' : 'ies'} into the Master List${skipped ? ` (${skipped} row${skipped === 1 ? '' : 's'} skipped)` : ''}.`, 'success');
  }

  private async exportMaster(): Promise<void> {
    const rows: PriceRow[] = this.masterRows().map((r) => {
      const e = r.entry;
      return {
        code: r.code,
        description: e?.description ?? r.description,
        unit: r.unit,
        unitCost: Math.round((e?.unitCost ?? r.fallback.unitCost) * 10000) / 10000,
        labor: Math.round((e?.labor ?? r.fallback.labor) * 10000) / 10000,
        equipment: e?.equipment,
        markup: e?.markup,
        waste: e?.waste ?? r.fallback.waste,
        supplier: e?.supplier,
        manufacturer: e?.manufacturer,
        notes: e?.notes,
      };
    });
    await this.save(`${fileSafe('Master List')}.csv`, '﻿' + priceListToCSV(rows), 'CSV', 'csv', 'text/csv');
  }

  private async clearMaster(): Promise<void> {
    const app = this.app;
    const n = Object.keys(masterList(app)).length;
    if (!n || !(await app.ui.confirm(`Remove all ${n} Master List entr${n === 1 ? 'y' : 'ies'}? Every plan will use its own and the built-in prices. This can’t be undone; export the Master List first to keep a copy.`, 'Clear'))) return;
    replaceMaster(app, {});
  }
}
