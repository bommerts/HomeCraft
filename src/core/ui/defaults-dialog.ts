// The Default Settings dialog, X18 style (docs/UI-REFERENCE.md §8.3,
// [M p.101–102]): a Search field, a tree list of categories, Edit / Close /
// Help. Double-click an item (or select it and click Edit, or press Enter)
// to open its defaults dialog, itself paneled like a Specification dialog.
// Several items can be selected with Ctrl/Shift and edited together; a
// category edits everything under it.
//
// Contracts (§11.2): openDefaults(filter?) — filter is a section id (that
// item is selected) or search text; openDefaultsSection(id) opens one
// section's dialog directly (double-click on a child tool button).

import { getApp, type App } from '../app';
import { defaultsSections } from '../registry';
import { dialogButton, openFrame } from './dialog';
import { PaneledDialog } from './paneled';
import { twisty } from './view-icons';
import { buildDefaultsTree, filterDefaultsTree, findDefaultsNode, sectionIdsUnder, type DefaultsNode } from './settings-trees';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function tree(): DefaultsNode[] {
  return buildDefaultsTree(defaultsSections.sorted());
}

/** Field labels of a section, for searching ("ceiling height" finds Floor Defaults). */
function fieldText(app: App, id: string): string {
  try {
    const s = defaultsSections.get(id);
    return s ? s.fields(app).map((f) => ('label' in f ? f.label ?? '' : '')).join(' ') : '';
  } catch {
    return '';
  }
}

const defaultsTitle = (label: string): string => (/defaults?$/i.test(label) ? label : `${label} Defaults`);

/** Open the defaults dialog for one or more sections (by id). */
export function openDefaultsSections(app: App, ids: string[], labels: Record<string, string> = {}): Promise<void> {
  const list = ids.filter((id, i) => ids.indexOf(id) === i && defaultsSections.get(id));
  if (!list.length) return Promise.resolve();
  const nodes = tree();
  const labelOf = (id: string): string => labels[id] ?? findDefaultsNode(nodes, id)?.node.label ?? defaultsSections.get(id)!.title;
  return new Promise((resolve) => {
    const store = app.store;
    if (store.previewing) app.editor.cancelPending();
    store.beginTransaction();
    let done = false;
    let dlg: PaneledDialog | null = null;
    let unsubscribe: (() => void) | undefined;
    let unsubPrefs: (() => void) | void;
    const finish = (ok: boolean): void => {
      if (done) return;
      done = true;
      dlg?.close();
      unsubscribe?.();
      unsubPrefs?.();
      if (ok) store.commitTransaction(title);
      else store.rollbackTransaction();
      app.editor.requestDraw();
      app.ui.refreshPanels();
      resolve();
    };
    const title = list.length === 1 ? defaultsSections.get(list[0])?.dialogTitle ?? defaultsTitle(labelOf(list[0])) : 'Default Settings';
    const paneled = list.length === 1 && !!defaultsSections.get(list[0])?.panels;
    try {
      dlg = new PaneledDialog({
        title,
        key: list.length === 1 ? `defaults:${list[0]}` : 'defaults:multi',
        className: 'defaults-section-dialog',
        width: list.length === 1 && !paneled ? 600 : 720,
        height: list.length === 1 && !paneled ? 460 : 560,
        panels: () =>
          list.flatMap((id) => {
            const s = defaultsSections.get(id);
            // A section with its own panels (e.g. Dimension Defaults) shows them, as one dialog in Chief.
            if (s?.panels && list.length === 1) {
              try {
                return s.panels(app);
              } catch (err) {
                console.error(`Defaults "${id}" failed`, err);
              }
            }
            let fields: ReturnType<NonNullable<typeof s>['fields']> = [];
            try {
              fields = s ? s.fields(app) : [];
            } catch (err) {
              console.error(`Defaults "${id}" failed`, err);
            }
            return [{ name: labelOf(id), groups: [{ fields }] }];
          }),
        onOk: () => finish(true),
        onCancel: () => finish(false),
        onHelp: () =>
          void app.ui.dialog({
            title: `Help: ${title}`,
            body: 'These defaults apply to objects you create from now on in this plan. They are saved with the plan.\n\nClick OK to keep your changes (one undo step) or Cancel to discard them.',
          }),
      });
      unsubscribe = store.onChange(() => !done && dlg?.refresh());
      unsubPrefs = app.prefs.onChange(() => !done && dlg?.refresh());
    } catch (err) {
      finish(false);
      throw err;
    }
  });
}

/** Open one defaults section's dialog directly. */
export function openDefaultsSection(id: string, app: App = getApp()): void {
  void openDefaultsSections(app, [id]);
}

let defaultsOpen = false;

/** The Default Settings dialog. `filter`: a section id to select, or search text. */
export function openDefaults(filter?: string, app: App = getApp()): void {
  if (defaultsOpen) return;
  defaultsOpen = true;
  const expanded = new Set<string>();
  const selected = new Set<string>();
  let anchor: string | null = null;
  let query = '';
  const keyOf = (trail: string[], n: DefaultsNode): string => [...trail, n.label].join('\u0001');

  if (filter) {
    const found = findDefaultsNode(tree(), filter);
    if (found) {
      for (let i = 1; i <= found.trail.length; i++) expanded.add(found.trail.slice(0, i).join('\u0001'));
      selected.add(keyOf(found.trail, found.node));
      anchor = keyOf(found.trail, found.node);
    } else query = filter;
  }

  const close = (): void => {
    frame.close();
    defaultsOpen = false;
  };
  const frame = openFrame({ title: 'Default Settings', key: 'default-settings', className: 'cdlg-defaults', width: 440, height: 640, resizable: true, onCancel: close, onHelp: () => help() });
  const search = h('input', 'fld-input cdlg-search');
  search.type = 'search';
  search.placeholder = 'Search';
  search.setAttribute('aria-label', 'Search default settings');
  search.value = query;
  const treeEl = h('div', 'cdlg-tree cdlg-defaults-tree');
  treeEl.setAttribute('role', 'tree');
  treeEl.setAttribute('aria-multiselectable', 'true');
  treeEl.tabIndex = 0;
  frame.body.append(search, treeEl);
  const btnEdit = dialogButton('Edit…', () => void edit(), { primary: true });
  frame.footerRight.append(btnEdit, dialogButton('Close', close), dialogButton('Help', () => help()));

  /** Visible rows: [key, node, depth, trail]. */
  let rows: { key: string; node: DefaultsNode; depth: number }[] = [];
  const fieldCache = new Map<string, string>();
  const extra = (n: DefaultsNode): string => {
    if (!n.id) return '';
    let t = fieldCache.get(n.id);
    if (t === undefined) fieldCache.set(n.id, (t = fieldText(app, n.id)));
    return t;
  };

  const render = (): void => {
    const nodes = filterDefaultsTree(tree(), query, extra);
    rows = [];
    const searching = query.trim() !== '';
    const walk = (list: DefaultsNode[], trail: string[], depth: number): void => {
      for (const n of list) {
        const key = keyOf(trail, n);
        rows.push({ key, node: n, depth });
        if (n.children.length && (searching || expanded.has(key))) walk(n.children, [...trail, n.label], depth + 1);
      }
    };
    walk(nodes, [], 0);
    treeEl.replaceChildren();
    for (const r of rows) {
      const row = h('div', 'cdlg-tree-item');
      row.setAttribute('role', 'treeitem');
      row.style.paddingLeft = `${4 + r.depth * 16}px`;
      const tw = h('span', 'cdlg-twisty');
      if (r.node.children.length) tw.innerHTML = twisty(searching || expanded.has(r.key));
      if (r.node.children.length) row.setAttribute('aria-expanded', String(searching || expanded.has(r.key)));
      tw.addEventListener('click', (e) => {
        e.stopPropagation();
        toggle(r.key);
      });
      row.append(tw, h('span', 'cdlg-tree-label', r.node.label));
      if (r.node.missing) {
        row.classList.add('disabled');
        row.setAttribute('aria-disabled', 'true');
        row.title = 'Not available in this version';
      }
      if (selected.has(r.key)) {
        row.classList.add('active');
        row.setAttribute('aria-selected', 'true');
      }
      row.addEventListener('click', (e) => click(r.key, e));
      row.addEventListener('dblclick', (e) => {
        e.preventDefault();
        if (r.node.children.length && !r.node.id) toggle(r.key);
        else {
          selected.clear();
          selected.add(r.key);
          void edit();
        }
      });
      treeEl.append(row);
    }
    if (!rows.length) treeEl.append(h('div', 'cdlg-note', 'No default settings match your search.'));
    const sel = selectedNodes();
    btnEdit.disabled = !sel.some((n) => sectionIdsUnder(n).length || n.action);
  };

  const selectedNodes = (): DefaultsNode[] => rows.filter((r) => selected.has(r.key)).map((r) => r.node);

  const toggle = (key: string): void => {
    if (expanded.has(key)) expanded.delete(key);
    else expanded.add(key);
    render();
  };

  const click = (key: string, e: MouseEvent): void => {
    if (e.shiftKey && anchor) {
      const a = rows.findIndex((r) => r.key === anchor);
      const b = rows.findIndex((r) => r.key === key);
      if (a >= 0 && b >= 0) {
        if (!e.ctrlKey) selected.clear();
        for (let i = Math.min(a, b); i <= Math.max(a, b); i++) selected.add(rows[i].key);
      }
    } else if (e.ctrlKey || e.metaKey) {
      if (selected.has(key)) selected.delete(key);
      else selected.add(key);
      anchor = key;
    } else {
      selected.clear();
      selected.add(key);
      anchor = key;
    }
    render();
    treeEl.focus();
  };

  const edit = async (): Promise<void> => {
    const nodes = selectedNodes();
    if (nodes.some((n) => n.action === 'layers')) {
      close();
      app.ui.showPanel('layers');
      return;
    }
    const labels: Record<string, string> = {};
    const ids: string[] = [];
    const collect = (n: DefaultsNode): void => {
      if (n.id) {
        ids.push(n.id);
        labels[n.id] = n.label;
      }
      n.children.forEach(collect);
    };
    nodes.forEach(collect);
    if (!ids.length) return;
    await openDefaultsSections(app, ids, labels);
    fieldCache.clear();
    if (defaultsOpen) {
      render();
      treeEl.focus();
    }
  };

  const help = (): void =>
    void app.ui.dialog({
      title: 'Help: Default Settings',
      width: '480px',
      body: 'Default settings control the initial values of new objects in this plan.\n\nType in Search to filter the list (it also finds settings by name). Double-click an item, or select it and click Edit, to open its defaults dialog. Hold Ctrl or Shift to select several items and edit them together; selecting a category edits everything in it.',
    });

  search.addEventListener('input', () => {
    query = search.value;
    render();
  });
  search.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (rows[0] && !selected.size) {
        selected.add(rows[0].key);
        anchor = rows[0].key;
        render();
      }
      treeEl.focus();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const first = rows.find((r) => r.node.id || r.node.action);
      if (first) {
        selected.clear();
        selected.add(first.key);
        render();
        void edit();
      }
    }
  });
  treeEl.addEventListener('keydown', (e) => {
    const i = rows.findIndex((r) => r.key === anchor);
    const go = (j: number): void => {
      const r = rows[Math.max(0, Math.min(rows.length - 1, j))];
      if (!r) return;
      if (!e.shiftKey) selected.clear();
      selected.add(r.key);
      anchor = r.key;
      render();
      treeEl.querySelector('.cdlg-tree-item.active:last-of-type')?.scrollIntoView({ block: 'nearest' });
    };
    if (e.key === 'ArrowDown') go(i + 1);
    else if (e.key === 'ArrowUp') go(i < 0 ? 0 : i - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(rows.length - 1);
    else if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && i >= 0) {
      const r = rows[i];
      const open = expanded.has(r.key);
      if (r.node.children.length && (e.key === 'ArrowRight') !== open) toggle(r.key);
    } else if (e.key === 'Enter') void edit();
    else return;
    e.preventDefault();
    e.stopPropagation();
  });
  frame.onKey = (e) => {
    if (e.key === 'Enter' && (e.target as HTMLElement | null)?.tagName !== 'BUTTON' && e.target !== search && e.target !== treeEl) {
      void edit();
      return true;
    }
    return false;
  };
  render();
  if (selected.size) treeEl.focus();
  else search.focus();
}
