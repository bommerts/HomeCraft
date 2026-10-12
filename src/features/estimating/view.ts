// The Materials List: a workspace view (like Chief Architect's Materials List
// window) with the live, priced list — scope, search, Sum similar rows,
// grouping with subtotals, sorting, inline price edits, find-in-plan, print
// and export — and a Price List tab to view, edit, import and export prices.

import type { App } from '../../core/app';
import type { EntityRef, Field } from '../../core/registry';
import { entityTypes } from '../../core/registry';
import { isMetric } from '../../core/units';
import { roomName } from '../rooms/index';
import type { Scope } from './collect';
import { displayUnit, formatMoney, formatQty, parseNumber, type Row, type SortKey } from './costing';
import { clearCost, computeRows, exportDoc, FOOTNOTE, listPrefs, listView, scopeLabel, setCost, setListPrefs, type ListView } from './estimate';
import { parsePriceListCSV, priceListToCSV, toDelimited, toExcelXml, toHtml, type PriceRow } from './export';
import { DEFAULT_PRICES, lookupOverride, resolvePrice, type PriceSource } from './prices';
import { settingsOf, type CostEntry } from './types';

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
  plan: 'Your price',
  item: 'Item default',
  list: 'Built-in',
  none: 'No price',
};

const SOURCE_TIP: Record<PriceSource, string> = {
  plan: 'Your price (saved with the plan). Clear the cell to go back to the default.',
  item: "Default price supplied with the item. Type a price to set your own.",
  list: 'Built-in price list (typical 2026 US average). Type a price to set your own.',
  none: 'No price yet. Type a unit cost.',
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
// Printing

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

// ---------------------------------------------------------------------------
// The view

type PriceShow = 'used' | 'mine' | 'all';

interface PriceListRow {
  code: string;
  description: string;
  unit: Row['unit'];
  unitCost: number;
  labor: number;
  markup: number;
  waste?: number;
  source: PriceSource;
  notes?: string;
  /** The plan has an entry for exactly this code. */
  own: boolean;
  used: boolean;
}

export class MaterialsListView {
  scope: Scope = { kind: 'all' };
  tab: 'list' | 'prices' = 'list';
  query = '';
  private priceQuery = '';
  private priceShow: PriceShow = 'used';
  private collapsed = new Set<string>();
  private prevLayout = 'split';
  private host: HTMLElement | null = null;
  private root: HTMLElement | null = null;
  private timer = 0;
  private deferred = false;
  private view: ListView | null = null;

  constructor(private app: App) {
    app.store.onChange(() => this.schedule());
    app.prefs.onChange(() => this.schedule());
  }

  get mounted(): boolean {
    return !!this.host;
  }

  /** Show the list (optionally for a scope / on a tab). */
  open(scope?: Scope, tab?: 'list' | 'prices'): void {
    if (scope) {
      this.scope = scope;
      this.query = '';
    }
    if (tab) this.tab = tab;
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
    if (e.key === 'Escape') {
      this.close();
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
    const focusKey = active && this.root?.contains(active) ? active.dataset.focus : undefined;
    const sel = active instanceof HTMLInputElement && focusKey ? [active.selectionStart, active.selectionEnd] : null;
    const scroll = this.root?.querySelector<HTMLElement>('.est-scroll')?.scrollTop ?? 0;
    // A floor that no longer exists (deleted, or undone) falls back to the whole plan.
    if (this.scope.kind === 'level' && !this.app.store.level(this.scope.levelId)) this.scope = { kind: 'all' };

    const root = h('div', 'est-view');
    root.tabIndex = -1;
    root.append(this.header());
    const body = h('div', 'est-body');
    root.append(body);
    if (this.tab === 'list') this.renderList(body);
    else this.renderPrices(body);
    host.replaceChildren(root);
    this.root = root;

    const sc = root.querySelector<HTMLElement>('.est-scroll');
    if (sc) sc.scrollTop = scroll;
    if (focusKey) {
      const el = root.querySelector<HTMLInputElement>(`[data-focus="${CSS.escape(focusKey)}"]`);
      if (el) {
        el.focus({ preventScroll: true });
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
      ['list', 'Materials List'],
      ['prices', 'Price List'],
    ] as const) {
      const b = button(label, () => {
        this.tab = id;
        this.render();
      });
      b.className = 'est-tab' + (this.tab === id ? ' active' : '');
      b.setAttribute('role', 'tab');
      b.setAttribute('aria-selected', String(this.tab === id));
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
    if (this.scope.kind === 'room' && !app.store.room(this.scope.roomId)) add(rooms, `room:${this.scope.roomId}`, 'Room no longer in the plan');
    if (rooms.childElementCount) sel.append(rooms);
    const selRefs = this.scope.kind === 'selection' ? this.scope.refs : app.selection;
    if (selRefs.length) add(sel, 'selection', this.scope.kind === 'selection' ? scopeLabel(app, this.scope) : `Selection (${selRefs.length} item${selRefs.length === 1 ? '' : 's'})`);
    sel.value =
      this.scope.kind === 'all' ? 'all' : this.scope.kind === 'level' ? `level:${this.scope.levelId}` : this.scope.kind === 'room' ? `room:${this.scope.roomId}` : 'selection';
    sel.addEventListener('keydown', (e) => e.stopPropagation());
    sel.addEventListener('change', () => {
      const v = sel.value;
      if (v === 'all') this.scope = { kind: 'all' };
      else if (v.startsWith('level:')) this.scope = { kind: 'level', levelId: v.slice(6) };
      else if (v.startsWith('room:')) this.scope = { kind: 'room', roomId: v.slice(5) };
      else if (v === 'selection' && this.scope.kind !== 'selection') this.scope = { kind: 'selection', refs: [...app.selection] };
      sel.blur();
      this.render();
    });
    return sel;
  }

  private checkbox(label: string, checked: boolean, set: (v: boolean) => void, focus: string): HTMLElement {
    const wrap = h('label', 'est-check');
    const cb = h('input');
    cb.type = 'checkbox';
    cb.checked = checked;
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

  private renderList(body: HTMLElement): void {
    const app = this.app;
    const prefs = listPrefs(app);
    const view = listView(app, this.scope, prefs, this.query);
    this.view = view;
    const metric = isMetric();

    // Toolbar
    const bar = h('div', 'est-toolbar');
    const scopeWrap = h('label', 'est-field');
    scopeWrap.append(h('span', 'est-field-label', 'Calculate for'), this.scopeSelect());
    bar.append(
      scopeWrap,
      this.searchBox(
        this.query,
        'Search items, codes, notes…',
        (v) => {
          this.query = v;
          this.render();
        },
        'search',
      ),
      this.checkbox('Sum similar rows', prefs.sumSimilar, (v) => setListPrefs(app, { sumSimilar: v }), 'sum'),
      this.checkbox('Group by category', prefs.group, (v) => setListPrefs(app, { group: v }), 'group'),
      h('span', 'est-spacer'),
      button('Settings…', () => void openSettingsDialog(app), { title: 'Markup, sales tax, waste and paint settings' }),
      button('Print…', () => this.print(), { title: 'Print the list (Ctrl+P)' }),
    );
    const exp = button('Export ▾', () => this.exportMenu(exp), { title: 'Save the list as CSV, Excel, HTML or text' });
    bar.append(exp);
    body.append(bar);

    if (view.errors.length) {
      const warn = h('div', 'est-warn');
      warn.textContent = `Some estimators failed and were skipped: ${view.errors.map((e) => `${e.id} (${e.message})`).join('; ')}. See the console for details.`;
      body.append(warn);
    }
    if (this.scope.kind === 'selection' || this.scope.kind === 'room') {
      const note = h('div', 'est-note');
      note.textContent =
        this.scope.kind === 'room'
          ? 'Room lists include the floor, ceiling and wall finishes facing the room and the objects inside it; framing, doors and windows are not included.'
          : 'Selection lists include the selected objects and their components (doors and windows in selected walls; floor, ceiling and wall finishes of selected rooms).';
      body.append(note);
    }

    // Table
    const scroll = h('div', 'est-scroll');
    const table = h('table', 'est-table');
    const cols: { key: SortKey; label: string; num?: boolean; cls?: string }[] = [
      ...(prefs.group ? [] : [{ key: 'category' as SortKey, label: 'Category', cls: 'c-cat' }]),
      { key: 'floor', label: 'Floor', cls: 'c-floor' },
      { key: 'item', label: 'Item', cls: 'c-item' },
      { key: 'code', label: 'Code', cls: 'c-code' },
      { key: 'qty', label: 'Qty', num: true, cls: 'c-qty' },
      { key: 'extra', label: 'Extra', num: true, cls: 'c-extra' },
      { key: 'unit', label: 'Unit', cls: 'c-unit' },
      { key: 'unitCost', label: 'Unit Cost', num: true, cls: 'c-money' },
      { key: 'markup', label: 'Markup %', num: true, cls: 'c-pct' },
      { key: 'labor', label: 'Labor/Unit', num: true, cls: 'c-money' },
      { key: 'total', label: 'Total', num: true, cls: 'c-total' },
      { key: 'notes', label: 'Notes', cls: 'c-notes' },
    ];
    const colgroup = h('colgroup');
    for (const c of cols) colgroup.append(h('col', c.cls));
    table.append(colgroup);
    const thead = h('thead');
    const hr = h('tr');
    for (const c of cols) {
      const th = h('th', c.num ? 'n' : '');
      const b = button(c.label, () => {
        const s = prefs.sort;
        const next = !s || s.key !== c.key ? { key: c.key, dir: 1 as const } : s.dir === 1 ? { key: c.key, dir: -1 as const } : null;
        setListPrefs(app, { sort: next });
      });
      b.className = 'est-sort';
      const sorted = prefs.sort?.key === c.key;
      if (sorted) b.append(h('span', 'est-arrow', prefs.sort!.dir === 1 ? ' ▲' : ' ▼'));
      th.setAttribute('aria-sort', sorted ? (prefs.sort!.dir === 1 ? 'ascending' : 'descending') : 'none');
      b.title = `Sort by ${c.label}`;
      th.append(b);
      hr.append(th);
    }
    thead.append(hr);
    table.append(thead);
    const tbody = h('tbody');
    const rowEl = (r: Row): HTMLTableRowElement => {
      const du = displayUnit(r.unit, metric);
      const tr = h('tr', 'est-row');
      tr.dataset.id = r.id;
      if (r.refs.length) tr.title = 'Double-click to find in the plan';
      const td = (text: string, cls = ''): HTMLTableCellElement => {
        const c = h('td', cls, text);
        return c;
      };
      if (!prefs.group) tr.append(td(r.category, 'c-cat'));
      const item = td(r.item, 'c-item');
      item.title = r.item;
      const code = td(r.code, 'c-code mono');
      code.title = r.source === 'plan' && r.overrideKey && r.overrideKey !== r.code ? `${r.code} (priced by ${r.overrideKey})` : r.code;
      tr.append(td(r.floor, 'c-floor'), item, code);
      tr.append(td(formatQty(r.qty * du.factor, r.unit), 'n'), td(r.extra > 0 ? formatQty(r.extra * du.factor, r.unit) : '', 'n muted'), td(du.label, 'c-unit'));
      const costCell = h('td', 'n edit');
      costCell.append(
        this.cell(r, 'unitCost', r.unitCost / du.factor, (n) => ({ unitCost: n * du.factor }), {
          money: true,
          tip: SOURCE_TIP[r.source],
          mark: r.source,
        }),
      );
      const markupCell = h('td', 'n edit');
      const markupOwn = finiteOwn(app.store.data.costs, r.code, 'markup');
      markupCell.append(this.cell(r, 'markup', r.markup, (n) => ({ markup: n }), { pct: true, tip: markupOwn ? 'Your markup for this code' : 'Default markup (Settings)', mark: markupOwn ? 'plan' : 'list' }));
      const laborCell = h('td', 'n edit');
      const laborOwn = finiteOwn(app.store.data.costs, r.code, 'labor');
      laborCell.append(this.cell(r, 'labor', r.labor / du.factor, (n) => ({ labor: n * du.factor }), { money: true, tip: laborOwn ? 'Your labor rate' : 'Default labor rate', mark: laborOwn ? 'plan' : 'list' }));
      const total = td(formatMoney(r.total), 'n c-total');
      total.title = `Materials ${formatMoney(r.material)} · Markup ${formatMoney(r.markupAmount)} · Labor ${formatMoney(r.laborAmount)}`;
      const notesCell = h('td', 'edit c-notes');
      notesCell.append(this.notesCell(r));
      tr.append(costCell, markupCell, laborCell, total, notesCell);
      tr.addEventListener('dblclick', (e) => {
        if ((e.target as HTMLElement).closest('input')) return;
        this.findInPlan(r.refs);
      });
      return tr;
    };
    const span = cols.length - 2;
    if (prefs.group) {
      for (const g of view.groups) {
        const open = !this.collapsed.has(g.category);
        const tr = h('tr', 'est-cat' + (open ? '' : ' closed'));
        const lead = h('td');
        lead.colSpan = span;
        const toggle = button(open ? '▾' : '▸', () => {
          if (open) this.collapsed.add(g.category);
          else this.collapsed.delete(g.category);
          this.render();
        });
        toggle.className = 'est-toggle';
        toggle.setAttribute('aria-expanded', String(open));
        toggle.setAttribute('aria-label', `${open ? 'Collapse' : 'Expand'} ${g.category}`);
        lead.append(toggle, h('span', 'est-cat-name', g.category), h('span', 'est-cat-count', `${g.rows.length} item${g.rows.length === 1 ? '' : 's'}`));
        const sub = h('td', 'n est-subtotal', formatMoney(g.total));
        sub.title = `Materials ${formatMoney(g.material)} · Markup ${formatMoney(g.markup)} · Labor ${formatMoney(g.labor)}`;
        tr.append(lead, sub, h('td'));
        tr.addEventListener('click', (e) => {
          if ((e.target as HTMLElement).closest('button')) return;
          toggle.click();
        });
        tbody.append(tr);
        if (open) for (const r of g.rows) tbody.append(rowEl(r));
      }
    } else for (const r of view.rows) tbody.append(rowEl(r));
    table.append(tbody);
    scroll.append(table);
    if (!view.rows.length) {
      const empty = h('div', 'est-empty');
      empty.textContent = this.query.trim()
        ? `No line items match “${this.query.trim()}”.`
        : this.scope.kind === 'all'
          ? 'Nothing to list yet. Draw walls and rooms, place doors, windows and library objects, and the materials appear here.'
          : `Nothing to list for ${scopeLabel(app, this.scope)}.`;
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
    stats.append(stat('Line items', `${s.rows}${this.query.trim() ? ` of ${view.all.rows}` : ''}`), stat('Materials', formatMoney(s.material)), stat('Markup', formatMoney(s.markup)), stat('Labor', formatMoney(s.labor)));
    if (s.tax > 0) stats.append(stat(`Sales tax ${settingsOf(app.store.data.estimateSettings).taxRate}%`, formatMoney(s.tax)));
    const grand = h('div', 'est-grand');
    grand.append(h('span', 'est-stat-label', this.query.trim() ? 'Total (filtered)' : 'Grand total'), h('span', 'est-grand-value', formatMoney(s.total)));
    foot.append(stats, grand);
    body.append(foot);
    body.append(h('div', 'est-foot-note', FOOTNOTE));
  }

  /** An editable number cell; empty input clears the plan's value (back to the default). */
  private cell(
    r: Row,
    field: 'unitCost' | 'markup' | 'labor',
    value: number,
    toPatch: (n: number) => Partial<CostEntry>,
    opts: { money?: boolean; pct?: boolean; tip: string; mark: PriceSource },
  ): HTMLInputElement {
    const input = h('input', `est-cell src-${opts.mark}`);
    const text = opts.money ? formatMoney(value) : `${Math.round(value * 100) / 100}`;
    input.value = text;
    input.dataset.initial = text;
    input.dataset.focus = `${r.id}|${field}`;
    input.dataset.col = field;
    input.title = opts.tip;
    input.setAttribute('aria-label', `${r.item} ${field === 'unitCost' ? 'unit cost' : field === 'markup' ? 'markup percent' : 'labor per unit'}`);
    input.inputMode = 'decimal';
    this.wireCell(input, (t) => {
      if (t.trim() === '') {
        setCost(this.app, r.code, { [field]: undefined });
        return true;
      }
      const n = parseNumber(t);
      if (n === null || (field !== 'markup' && n < 0)) return false;
      setCost(this.app, r.code, toPatch(n));
      return true;
    });
    return input;
  }

  private notesCell(r: Row): HTMLInputElement {
    const input = h('input', 'est-cell est-notes' + (r.userNotes ? ' src-plan' : ''));
    const text = r.userNotes ?? '';
    input.value = text;
    input.dataset.initial = text;
    input.placeholder = r.notes;
    input.title = r.userNotes ? `Your note (auto: ${r.notes || '—'})` : r.notes || 'Add a note';
    input.dataset.focus = `${r.id}|notes`;
    input.dataset.col = 'notes';
    input.setAttribute('aria-label', `${r.item} notes`);
    this.wireCell(input, (t) => {
      setCost(this.app, r.code, { notes: t.trim() || undefined });
      return true;
    });
    return input;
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
    app.select(same);
    app.ui.showPanel('properties');
  }

  // ---------------------------------------------------------------- print / export

  private doc(): ReturnType<typeof exportDoc> {
    const view = this.view ?? listView(this.app, this.scope, listPrefs(this.app), this.query);
    return exportDoc(this.app, this.scope, view, planName(this.app));
  }

  print(): void {
    printHtml(toHtml(this.doc()));
  }

  private exportMenu(anchor: HTMLElement): void {
    document.querySelector('.est-menu')?.remove();
    const menu = h('div', 'popover est-menu');
    menu.setAttribute('role', 'menu');
    const base = fileSafe(`${planName(this.app)} - Materials List`);
    const items: [string, string, () => void][] = [
      ['Excel spreadsheet (.xls)', 'Excel 2003 XML with live totals', () => void this.save(`${base}.xls`, toExcelXml(this.doc()), 'Excel spreadsheet', 'xls', 'application/vnd.ms-excel')],
      ['CSV (comma-separated)', 'For spreadsheets and estimating software', () => void this.save(`${base}.csv`, '﻿' + toDelimited(this.doc(), ','), 'CSV', 'csv', 'text/csv')],
      ['Web page (.html)', 'Printable page', () => void this.save(`${base}.html`, toHtml(this.doc()), 'Web page', 'html', 'text/html')],
      ['Text (tab-delimited)', 'Plain text', () => void this.save(`${base}.txt`, '﻿' + toDelimited(this.doc(), '\t'), 'Text', 'txt', 'text/plain')],
    ];
    for (const [label, sub, run] of items) {
      const b = button('', () => {
        close();
        run();
      });
      b.className = 'menu-item est-menu-item';
      b.setAttribute('role', 'menuitem');
      b.append(h('span', 'est-menu-label', label), h('span', 'est-menu-sub', sub));
      menu.append(b);
    }
    document.body.append(menu);
    const r = anchor.getBoundingClientRect();
    menu.style.top = `${r.bottom + 4}px`;
    menu.style.left = `${Math.max(8, Math.min(r.right - menu.offsetWidth, window.innerWidth - menu.offsetWidth - 8))}px`;
    const onDown = (e: Event): void => {
      if (!menu.contains(e.target as Node) && e.target !== anchor) close();
    };
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        e.preventDefault();
        close();
      }
    };
    function close(): void {
      menu.remove();
      document.removeEventListener('pointerdown', onDown, true);
      window.removeEventListener('keydown', onKey, true);
    }
    document.addEventListener('pointerdown', onDown, true);
    window.addEventListener('keydown', onKey, true);
    menu.querySelector<HTMLButtonElement>('button')?.focus();
  }

  private async save(name: string, text: string, filterName: string, ext: string, mime: string): Promise<void> {
    const data = this.app.files.isDesktop ? text : new Blob([text], { type: `${mime};charset=utf-8` });
    const saved = await this.app.files.save(name, data, [{ name: filterName, extensions: [ext] }]);
    if (saved) this.app.ui.toast(`Saved ${saved.split(/[\\/]/).pop()}`, 'success');
  }

  // ---------------------------------------------------------------- price list tab

  private priceRows(): PriceListRow[] {
    const app = this.app;
    const costs = app.store.data.costs ?? {};
    const st = settingsOf(app.store.data.estimateSettings);
    const out = new Map<string, PriceListRow>();
    const { rows } = computeRows(app, { kind: 'all' }, true, false);
    for (const r of rows) {
      if (out.has(r.code)) continue;
      const waste = resolvePrice({ code: r.code, unit: r.unit, item: r.item }, costs, st.markup).waste;
      out.set(r.code, {
        code: r.code,
        description: r.item,
        unit: r.unit,
        unitCost: r.unitCost,
        labor: r.labor,
        markup: r.markup,
        waste: waste ?? (r.qty > 0 && r.extra > 0 ? Math.round((r.extra / r.qty) * 1000) / 10 : undefined),
        source: r.source,
        notes: costs[r.code]?.notes,
        own: !!costs[r.code],
        used: true,
      });
    }
    if (this.priceShow !== 'used') {
      for (const [code, e] of Object.entries(costs)) {
        if (out.has(code)) continue;
        const list = DEFAULT_PRICES.find((p) => p.code === code);
        out.set(code, {
          code,
          description: e.description ?? list?.description ?? '',
          unit: e.unit ?? list?.unit ?? 'ea',
          unitCost: e.unitCost ?? list?.unitCost ?? 0,
          labor: e.labor ?? list?.labor ?? 0,
          markup: e.markup ?? st.markup,
          waste: e.waste ?? list?.waste,
          source: 'plan',
          notes: e.notes,
          own: true,
          used: false,
        });
      }
    }
    if (this.priceShow === 'all') {
      for (const p of DEFAULT_PRICES) {
        if (out.has(p.code)) continue;
        const ov = lookupOverride(costs, p.code)?.entry;
        out.set(p.code, {
          code: p.code,
          description: p.description,
          unit: p.unit,
          unitCost: ov?.unitCost ?? p.unitCost,
          labor: ov?.labor ?? p.labor,
          markup: ov?.markup ?? st.markup,
          waste: ov?.waste ?? p.waste,
          source: ov?.unitCost !== undefined ? 'plan' : 'list',
          notes: ov?.notes,
          own: false,
          used: false,
        });
      }
    }
    let list = [...out.values()];
    if (this.priceShow === 'mine') list = list.filter((r) => r.own);
    const words = this.priceQuery.toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length) list = list.filter((r) => words.every((w) => `${r.code} ${r.description} ${r.unit} ${r.notes ?? ''}`.toLowerCase().includes(w)));
    return list.sort((a, b) => Number(b.used) - Number(a.used) || a.code.localeCompare(b.code));
  }

  private renderPrices(body: HTMLElement): void {
    const app = this.app;
    const metric = isMetric();
    const bar = h('div', 'est-toolbar');
    const showWrap = h('label', 'est-field');
    const show = h('select', 'fld-input');
    for (const [v, label] of [
      ['used', 'Prices used in this plan'],
      ['mine', 'My prices'],
      ['all', 'All prices (with built-in list)'],
    ] as const) {
      const o = h('option', '', label);
      o.value = v;
      show.append(o);
    }
    show.value = this.priceShow;
    show.addEventListener('keydown', (e) => e.stopPropagation());
    show.addEventListener('change', () => {
      this.priceShow = show.value as PriceShow;
      show.blur();
      this.render();
    });
    showWrap.append(h('span', 'est-field-label', 'Show'), show);
    bar.append(
      showWrap,
      this.searchBox(
        this.priceQuery,
        'Search codes and descriptions…',
        (v) => {
          this.priceQuery = v;
          this.render();
        },
        'price-search',
      ),
      h('span', 'est-spacer'),
      button('Add Price…', () => void this.addPrice(), { title: 'Set a price for a code or a code prefix (e.g. flooring/tile-)' }),
      button('Import CSV…', () => void this.importPrices(), { title: 'Read prices from a CSV file: code, description, unit, unitCost, labor' }),
      button('Export CSV…', () => void this.exportPrices(), { title: 'Save these prices as a CSV file' }),
    );
    const mine = Object.keys(app.store.data.costs ?? {}).length;
    const clear = button('Clear My Prices', () => void this.clearPrices(), { cls: 'danger', title: 'Remove every price you set in this plan' });
    clear.disabled = mine === 0;
    bar.append(clear);
    body.append(bar);

    const rows = this.priceRows();
    const scroll = h('div', 'est-scroll');
    const table = h('table', 'est-table est-prices');
    const colgroup = h('colgroup');
    for (const c of ['p-code', 'p-desc', 'c-unit', 'c-money', 'c-money', 'c-pct', 'c-pct', 'p-src', 'c-notes', 'p-reset']) colgroup.append(h('col', c));
    table.append(colgroup);
    const thead = h('thead');
    const hr = h('tr');
    for (const [label, num] of [
      ['Code', false],
      ['Description', false],
      ['Unit', false],
      ['Unit Cost', true],
      ['Labor/Unit', true],
      ['Markup %', true],
      ['Waste %', true],
      ['Source', false],
      ['Notes', false],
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
      const codeTd = h('td', 'mono p-code', r.code);
      codeTd.title = r.code;
      const descTd = h('td', '', r.description);
      descTd.title = r.description;
      tr.append(codeTd, descTd, h('td', 'c-unit', du.label));
      const key = `price:${r.code}`;
      const own = app.store.data.costs?.[r.code];
      const mk = (field: 'unitCost' | 'labor' | 'markup' | 'waste', value: number | undefined, factor: number, money: boolean): HTMLTableCellElement => {
        const td = h('td', 'n edit');
        const has = own && typeof own[field] === 'number';
        const input = h('input', `est-cell src-${has ? 'plan' : r.source === 'none' ? 'none' : 'list'}`);
        const text = value === undefined ? '' : money ? formatMoney(value / factor) : `${Math.round(value * 100) / 100}`;
        input.value = text;
        input.dataset.initial = text;
        input.dataset.focus = `${key}|${field}`;
        input.dataset.col = `p-${field}`;
        input.inputMode = 'decimal';
        input.title = has ? 'Your price. Clear the cell to use the default.' : 'Type to set your own value for this code.';
        input.setAttribute('aria-label', `${r.code} ${field}`);
        this.wireCell(input, (t) => {
          if (t.trim() === '') {
            setCost(app, r.code, { [field]: undefined });
            return true;
          }
          const n = parseNumber(t);
          if (n === null || (field !== 'markup' && n < 0)) return false;
          setCost(app, r.code, { [field]: money ? n * factor : n, ...(own ? {} : { description: r.description, unit: r.unit }) });
          return true;
        });
        td.append(input);
        return td;
      };
      tr.append(mk('unitCost', r.unitCost, du.factor, true), mk('labor', r.labor, du.factor, true), mk('markup', r.markup, 1, false), mk('waste', r.waste, 1, false));
      const src = h('td', `p-src src-${r.source}`, r.own ? 'Your price' : SOURCE_LABEL[r.source]);
      tr.append(src);
      const notesTd = h('td', 'edit c-notes');
      const notes = h('input', 'est-cell est-notes' + (r.notes ? ' src-plan' : ''));
      notes.value = r.notes ?? '';
      notes.dataset.initial = notes.value;
      notes.dataset.focus = `${key}|notes`;
      notes.dataset.col = 'p-notes';
      notes.setAttribute('aria-label', `${r.code} notes`);
      this.wireCell(notes, (t) => {
        setCost(app, r.code, { notes: t.trim() || undefined });
        return true;
      });
      notesTd.append(notes);
      tr.append(notesTd);
      const resetTd = h('td', 'p-reset');
      if (r.own) {
        const b = button('Reset', () => clearCost(app, r.code), { cls: 'est-reset', title: `Remove your price for ${r.code}` });
        resetTd.append(b);
      }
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
          this.priceQuery.trim() ? `No prices match “${this.priceQuery.trim()}”.` : this.priceShow === 'mine' ? 'You have not set any prices in this plan yet.' : 'No priced items in this plan yet.',
        ),
      );
    }
    body.append(scroll);
    const foot = h('div', 'est-foot-note');
    foot.textContent =
      'Prices you set are saved with the plan (and undoable) and apply to every line with that code — or, for a code prefix such as “flooring/tile-”, to every code that starts with it. Built-in prices are typical 2026 US averages. Clear a cell to return to the default.';
    body.append(foot);
  }

  private async addPrice(): Promise<void> {
    const app = this.app;
    const code = (await app.ui.prompt('Code or code prefix to price (e.g. flooring/tile- or object/sofa)', ''))?.trim();
    if (!code) return;
    const st = settingsOf(app.store.data.estimateSettings);
    const known = this.priceRows().find((r) => r.code === code);
    const p = resolvePrice({ code, unit: known?.unit ?? DEFAULT_PRICES.find((x) => x.code === code)?.unit ?? 'ea', item: known?.description }, app.store.data.costs, st.markup);
    setCost(app, code, { unitCost: p.unitCost, labor: p.labor, description: known?.description ?? p.description, unit: known?.unit });
    this.priceShow = this.priceShow === 'used' ? 'mine' : this.priceShow;
    this.render();
    setTimeout(() => this.root?.querySelector<HTMLInputElement>(`[data-focus="${CSS.escape(`price:${code}|unitCost`)}"]`)?.focus(), 0);
  }

  private async importPrices(): Promise<void> {
    const app = this.app;
    const f = await app.files.open([{ name: 'Price list', extensions: ['csv', 'txt'] }]);
    if (!f?.text) return;
    const { entries, count, skipped } = parsePriceListCSV(f.text);
    if (!count) {
      app.ui.toast('No prices found. Expected columns: code, description, unit, unitCost, labor.', 'error');
      return;
    }
    app.store.commit((d) => {
      d.costs = { ...(d.costs ?? {}) };
      for (const [code, e] of Object.entries(entries)) d.costs[code] = { ...(d.costs[code] ?? {}), ...e };
    });
    this.priceShow = 'mine';
    this.render();
    app.ui.toast(`Imported ${count} price${count === 1 ? '' : 's'}${skipped ? ` (${skipped} row${skipped === 1 ? '' : 's'} skipped)` : ''}.`, 'success');
  }

  private async exportPrices(): Promise<void> {
    const rows: PriceRow[] = this.priceRows().map((r) => ({
      code: r.code,
      description: r.description,
      unit: r.unit,
      unitCost: Math.round(r.unitCost * 10000) / 10000,
      labor: Math.round(r.labor * 10000) / 10000,
      markup: r.markup,
      waste: r.waste,
      notes: r.notes,
    }));
    await this.save(`${fileSafe(`${planName(this.app)} - Price List`)}.csv`, '﻿' + priceListToCSV(rows), 'CSV', 'csv', 'text/csv');
  }

  private async clearPrices(): Promise<void> {
    const app = this.app;
    const n = Object.keys(app.store.data.costs ?? {}).length;
    if (!n || !(await app.ui.confirm(`Remove all ${n} price${n === 1 ? '' : 's'} you set in this plan? Built-in and item prices will apply again. You can undo this.`, 'Clear prices'))) return;
    app.store.commit((d) => {
      d.costs = {};
    });
  }
}

function finiteOwn(costs: Record<string, CostEntry> | undefined, code: string, field: keyof CostEntry): boolean {
  const e = lookupOverride(costs, code)?.entry;
  return !!e && typeof e[field] === 'number' && Number.isFinite(e[field] as number);
}

