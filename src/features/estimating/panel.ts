// The Estimate side panel: the estimated cost of the whole plan (or the
// current floor), cost per square foot of living area, and a bar per
// category, recalculated shortly after the plan stops changing. Clicking a
// category opens the Materials List filtered to it.

import type { App } from '../../core/app';
import { estimators, roomKind } from '../../core/registry';
import { formatArea, isMetric, unitSystem } from '../../core/units';
import type { Scope } from './collect';
import { formatMoney, groupRows, summarize, type Summary } from './costing';
import { computeRows, listPrefs, setListPrefs } from './estimate';
import type { MaterialsListView } from './view';
import { openSettingsDialog } from './view';
import { settingsOf } from './types';

interface CategoryTotal {
  category: string;
  total: number;
  material: number;
  markup: number;
  labor: number;
  items: number;
}

interface PanelData {
  summary: Summary;
  categories: CategoryTotal[];
  /** Interior (living) area in scope, square inches. */
  area: number;
  errors: string[];
}

let cache: { key: string; scopeKey: string; data: PanelData } | null = null;
let timer = 0;
let lastRoot: HTMLElement | null = null;

function panelScope(app: App): Scope {
  return listPrefs(app).panelScope === 'level' ? { kind: 'level', levelId: app.levelId } : { kind: 'all' };
}

function compute(app: App, scope: Scope): PanelData {
  const { rows, errors } = computeRows(app, scope, true, false);
  const summary = summarize(rows, settingsOf(app.store.data.estimateSettings).taxRate);
  const categories = groupRows(rows, null)
    .map((g) => ({ category: g.category, total: g.total, material: g.material, markup: g.markup, labor: g.labor, items: g.rows.length }))
    .sort((a, b) => b.total - a.total || a.category.localeCompare(b.category));
  const levels = scope.kind === 'level' ? [scope.levelId] : app.store.data.levels.map((l) => l.id);
  let area = 0;
  for (const id of levels) for (const r of app.store.rooms(id)) if (roomKind(r) === 'interior') area += r.area;
  return { summary, categories, area, errors: errors.map((e) => e.id) };
}

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function hideTip(): void {
  document.querySelectorAll('.est-tip').forEach((t) => t.remove());
}

function showTip(anchor: HTMLElement, c: CategoryTotal, share: number): void {
  hideTip();
  const tip = h('div', 'est-tip');
  tip.setAttribute('role', 'tooltip');
  const value = h('div', 'est-tip-value', formatMoney(c.total));
  const name = h('div', 'est-tip-name', `${c.category} · ${Math.round(share * 100)}% of total`);
  const rows = h('div', 'est-tip-rows');
  for (const [label, v] of [
    ['Materials', c.material],
    ['Markup', c.markup],
    ['Labor', c.labor],
  ] as const) {
    const r = h('div', 'est-tip-row');
    r.append(h('span', '', label), h('span', '', formatMoney(v)));
    rows.append(r);
  }
  const items = h('div', 'est-tip-foot', `${c.items} line item${c.items === 1 ? '' : 's'} · click to open`);
  tip.append(value, name, rows, items);
  document.body.append(tip);
  // Beside the row, toward the plan; below it when there is no room on the left.
  const r = anchor.getBoundingClientRect();
  const w = tip.offsetWidth;
  const th = tip.offsetHeight;
  let left = r.left - w - 10;
  let top = r.top + r.height / 2 - th / 2;
  if (left < 8) {
    left = Math.min(r.left, window.innerWidth - w - 8);
    top = r.bottom + 6;
  }
  tip.style.left = `${Math.max(8, left)}px`;
  tip.style.top = `${Math.max(8, Math.min(top, window.innerHeight - th - 8))}px`;
}

export function renderEstimatePanel(app: App, el: HTMLElement, list: () => MaterialsListView): void {
  hideTip();
  const scope = panelScope(app);
  const scopeKey = JSON.stringify(scope);
  const key = [app.store.revision, scopeKey, unitSystem(), estimators.all().length].join('|');
  let stale = false;
  if (!cache || cache.key !== key) {
    if (!cache || cache.scopeKey !== scopeKey) cache = { key, scopeKey, data: compute(app, scope) };
    else {
      // The plan is changing: show the last totals and recalculate once it settles.
      stale = true;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        const s = panelScope(app);
        cache = { key: [app.store.revision, JSON.stringify(s), unitSystem(), estimators.all().length].join('|'), scopeKey: JSON.stringify(s), data: compute(app, s) };
        if (lastRoot?.isConnected) app.ui.refreshPanels();
      }, 350);
    }
  }
  const data = cache.data;
  const root = h('div', 'est-panel' + (stale ? ' stale' : ''));
  lastRoot = root;

  // Title and scope switch
  const head = h('div', 'est-panel-head');
  head.append(h('h3', 'panel-title', 'Estimate'));
  const seg = h('div', 'est-seg');
  seg.setAttribute('role', 'group');
  seg.setAttribute('aria-label', 'Estimate scope');
  for (const [v, label] of [
    ['all', 'All floors'],
    ['level', 'This floor'],
  ] as const) {
    const b = h('button', listPrefs(app).panelScope === v ? 'active' : '', label);
    b.type = 'button';
    b.setAttribute('aria-pressed', String(listPrefs(app).panelScope === v));
    if (v === 'level') b.title = app.level().name;
    b.addEventListener('click', () => setListPrefs(app, { panelScope: v }));
    seg.append(b);
  }
  head.append(seg);
  root.append(head);

  // Stat tile
  const s = data.summary;
  const tile = h('div', 'est-tile');
  tile.append(h('div', 'est-tile-label', scope.kind === 'level' ? `Estimated cost — ${app.level().name}` : 'Estimated cost — all floors'));
  tile.append(h('div', 'est-tile-value', formatMoney(s.total, false)));
  const metric = isMetric();
  const unitArea = metric ? data.area * 0.00064516 : data.area / 144;
  if (unitArea > 1 && s.total > 0) {
    tile.append(h('div', 'est-tile-sub', `${formatMoney(s.total / unitArea, false)} per ${metric ? 'm²' : 'sq ft'} · ${formatArea(data.area)} living area`));
  }
  const split = h('div', 'est-tile-split');
  for (const [label, v] of [
    ['Materials', s.material + s.markup + s.tax],
    ['Labor', s.labor],
  ] as const) {
    const d = h('div');
    d.append(h('span', 'est-tile-k', label), h('span', 'est-tile-v', formatMoney(v, false)));
    split.append(d);
  }
  tile.append(split);
  if (stale) tile.append(h('div', 'est-updating', 'Updating…'));
  root.append(tile);

  // Category bars (one series: one color; sorted by cost)
  if (data.categories.length) {
    const max = Math.max(...data.categories.map((c) => c.total), 1);
    const listEl = h('div', 'est-bars');
    listEl.setAttribute('role', 'list');
    listEl.setAttribute('aria-label', 'Cost by category');
    for (const c of data.categories) {
      const b = h('button', 'est-bar-row');
      b.type = 'button';
      b.setAttribute('role', 'listitem');
      b.setAttribute('aria-label', `${c.category}: ${formatMoney(c.total)}`);
      const top = h('div', 'est-bar-top');
      top.append(h('span', 'est-bar-name', c.category), h('span', 'est-bar-value', formatMoney(c.total, false)));
      const track = h('div', 'est-bar-track');
      const fill = h('div', 'est-bar-fill');
      fill.style.width = `${Math.max(c.total > 0 ? 1.5 : 0, (c.total / max) * 100)}%`;
      track.append(fill);
      b.append(top, track);
      const share = s.subtotal > 0 ? c.total / s.subtotal : 0;
      b.addEventListener('pointerenter', () => showTip(b, c, share));
      b.addEventListener('pointerleave', hideTip);
      b.addEventListener('focus', () => showTip(b, c, share));
      b.addEventListener('blur', hideTip);
      b.addEventListener('click', () => {
        hideTip();
        const v = list();
        v.open(scope, 'list');
        v.query = c.category;
        v.render();
      });
      listEl.append(b);
    }
    root.append(listEl);
  } else {
    root.append(h('p', 'muted est-panel-empty', 'Nothing to estimate yet. Walls, rooms, doors, windows and library objects are priced as you draw.'));
  }
  if (data.errors.length) root.append(h('p', 'est-panel-warn', `Skipped (failed): ${data.errors.join(', ')}`));

  // Actions
  const actions = h('div', 'est-panel-actions');
  const open = h('button', 'primary', 'Open Materials List');
  open.type = 'button';
  open.addEventListener('click', () => list().open(scope, 'list'));
  const prices = h('button', '', 'Master List…');
  prices.type = 'button';
  prices.title = 'Prices shared by every plan';
  prices.addEventListener('click', () => list().open(undefined, 'master'));
  const settings = h('button', '', 'Settings…');
  settings.type = 'button';
  settings.addEventListener('click', () => void openSettingsDialog(app));
  actions.append(open, prices, settings);
  root.append(actions);
  root.append(h('p', 'muted hint', 'Prices are typical 2026 US averages until you set your own in a Materials List or the Master List. Totals update as you edit.'));
  el.append(root);
}
