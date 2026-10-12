// Chief's Materials List Specification dialog [M p.1372] for the list shown:
// CATEGORIES (show or hide each category), COLUMNS (show, hide and order
// them), OPTIONS (Restrict to Floor, Restrict to Supplier, and this plan's
// estimating settings) and APPEARANCE (grid lines and font size). OK applies
// everything as one undo step; Cancel leaves the list as it was.

import type { App } from '../../core/app';
import { PaneledDialog } from '../../core/ui/paneled';
import { CHIEF_CATEGORIES } from './categories';
import type { Scope } from './collect';
import { COLUMNS } from './columns';
import { computeRows, scopeLabel, updateSavedList } from './estimate';
import { defaultSpec } from './master';
import { NO_SUPPLIER, type ListSpec } from './types';
import type { MaterialsListView } from './view';
import { settingsFields } from './view';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function btn(label: string, onClick: () => void, title?: string): HTMLButtonElement {
  const b = h('button', 'cdlg-btn', label);
  b.type = 'button';
  if (title) b.title = title;
  b.addEventListener('click', onClick);
  return b;
}

function check(label: string, value: boolean, set: (v: boolean) => void): HTMLLabelElement {
  const l = h('label', 'est-spec-check');
  const cb = h('input');
  cb.type = 'checkbox';
  cb.checked = value;
  cb.addEventListener('change', () => set(cb.checked));
  l.append(cb, h('span', '', label));
  return l;
}

/** Open the Materials List Specification dialog for the list in `view`. */
export function openSpecDialog(app: App, view: MaterialsListView): void {
  const src = view.source;
  const report = src.report;
  const saved = view.saved;
  const spec: ListSpec = JSON.parse(JSON.stringify(src.spec)) as ListSpec;
  let scope: Scope = src.scope;
  let activeColumn = spec.columns[0]?.id;
  const canRestrict = !report && (scope.kind === 'all' || scope.kind === 'level');
  // Suppliers named in the list, for Restrict to Supplier.
  const suppliers = [...new Set(computeRows(app, scope, true, false).rows.map((r) => r.supplier.trim()).filter(Boolean))].sort((a, b) => a.localeCompare(b));
  if (spec.supplier && spec.supplier !== NO_SUPPLIER && !suppliers.includes(spec.supplier)) suppliers.push(spec.supplier);

  app.store.beginTransaction();
  let done = false;
  const finish = (ok: boolean): void => {
    if (done) return;
    done = true;
    if (ok) {
      // Apply the specification (and a new floor restriction) inside the open transaction: one undo step.
      if (saved) updateSavedList(app, saved.id, { spec, ...(saved.kind === 'live' ? { scope, scopeLabel: scopeLabel(app, scope) } : {}) });
      app.store.commitTransaction();
      if (!saved) {
        view.setSpec(spec);
        view.scope = scope;
      }
      view.render();
    } else app.store.rollbackTransaction();
    dlg.close();
  };

  const categoriesPanel = (el: HTMLElement): void => {
    el.append(h('p', 'cdlg-note', 'Checked categories display in this Materials List, in this order. A hidden category is still part of the list and is exported.'));
    const box = h('div', 'est-spec-list');
    box.setAttribute('role', 'group');
    box.setAttribute('aria-label', 'Categories');
    const hidden = new Set(spec.hiddenCategories);
    for (const c of CHIEF_CATEGORIES) {
      box.append(
        check(c, !hidden.has(c), (v) => {
          if (v) hidden.delete(c);
          else hidden.add(c);
          spec.hiddenCategories = CHIEF_CATEGORIES.filter((x) => hidden.has(x));
        }),
      );
    }
    const buttons = h('div', 'est-spec-buttons');
    buttons.append(
      btn('Select All', () => {
        spec.hiddenCategories = [];
        dlg.refresh();
      }),
      btn('Clear All', () => {
        spec.hiddenCategories = [...CHIEF_CATEGORIES];
        dlg.refresh();
      }),
    );
    el.append(box, buttons);
  };

  const columnsPanel = (el: HTMLElement): void => {
    el.append(h('p', 'cdlg-note', 'Checked columns display in this order. Count and Price always count toward Total; a hidden Extra, % Markup, Labor or Equipment column counts as 0, as in Chief.'));
    const wrap = h('div', 'est-spec-columns');
    const list = h('div', 'est-spec-list est-spec-collist');
    list.setAttribute('role', 'listbox');
    list.setAttribute('aria-label', 'Columns');
    for (const c of spec.columns) {
      const def = COLUMNS[c.id];
      const row = h('div', 'est-spec-col' + (c.id === activeColumn ? ' active' : ''));
      row.setAttribute('role', 'option');
      row.setAttribute('aria-selected', String(c.id === activeColumn));
      const cb = h('input');
      cb.type = 'checkbox';
      cb.checked = c.visible;
      cb.setAttribute('aria-label', `Show ${def.label}`);
      cb.addEventListener('change', () => {
        c.visible = cb.checked;
      });
      const name = h('span', 'est-spec-col-name', def.label);
      row.title = def.hint;
      row.append(cb, name, h('span', 'est-spec-col-hint', def.hint));
      row.addEventListener('click', (e) => {
        if (e.target === cb) return;
        activeColumn = c.id;
        dlg.refresh();
      });
      list.append(row);
    }
    const move = (d: -1 | 1): void => {
      const i = spec.columns.findIndex((c) => c.id === activeColumn);
      const j = i + d;
      if (i < 0 || j < 0 || j >= spec.columns.length) return;
      const [c] = spec.columns.splice(i, 1);
      spec.columns.splice(j, 0, c);
      dlg.refresh();
    };
    const i = spec.columns.findIndex((c) => c.id === activeColumn);
    const side = h('div', 'est-spec-buttons vertical');
    const up = btn('Move Up', () => move(-1), 'Move the selected column up one place');
    const down = btn('Move Down', () => move(1), 'Move the selected column down one place');
    up.disabled = i <= 0;
    down.disabled = i < 0 || i >= spec.columns.length - 1;
    side.append(up, down);
    wrap.append(list, side);
    el.append(wrap);
  };

  const optionsGroups = () => {
    const floors = [{ value: '', label: 'All Floors' }, ...app.store.data.levels.map((l) => ({ value: l.id, label: l.name }))];
    const supplierOptions = [
      { value: '', label: 'Show All Suppliers' },
      { value: NO_SUPPLIER, label: 'Show Only No Supplier' },
      ...suppliers.map((s) => ({ value: s, label: s })),
    ];
    return [
      {
        title: 'Materials List',
        fields: [
          canRestrict
            ? {
                kind: 'select' as const,
                label: 'Restrict to Floor',
                value: scope.kind === 'level' ? scope.levelId : '',
                options: floors,
                set: (v: string) => {
                  scope = v ? { kind: 'level', levelId: v } : { kind: 'all' };
                },
              }
            : { kind: 'info' as const, label: 'Restrict to Floor', value: report ? 'A Report keeps its rows' : scopeLabel(app, scope) },
          {
            kind: 'select' as const,
            label: 'Restrict to Supplier',
            value: spec.supplier,
            options: supplierOptions,
            set: (v: string) => {
              spec.supplier = v;
            },
          },
        ],
      },
      { title: 'Estimating (this plan)', fields: settingsFields(app) },
    ];
  };

  const appearancePanel = (el: HTMLElement): void => {
    const grid = h('fieldset', 'cdlg-group');
    grid.append(h('legend', '', 'Grid'));
    const g = h('div', 'est-spec-stack');
    g.append(
      check('Horizontal Lines', spec.grid.horizontal, (v) => (spec.grid.horizontal = v)),
      check('Vertical Lines', spec.grid.vertical, (v) => (spec.grid.vertical = v)),
      check('Solid Lines', spec.grid.solid, (v) => (spec.grid.solid = v)),
    );
    grid.append(g);
    const font = h('fieldset', 'cdlg-group');
    font.append(h('legend', '', 'Font'));
    const fl = h('label', 'est-spec-row');
    const sel = h('select', 'fld-input');
    for (const [v, label] of [
      ['small', 'Small'],
      ['normal', 'Normal'],
      ['large', 'Large'],
    ] as const) {
      const o = h('option', '', label);
      o.value = v;
      sel.append(o);
    }
    sel.value = spec.fontSize;
    sel.addEventListener('change', () => (spec.fontSize = sel.value as ListSpec['fontSize']));
    fl.append(h('span', '', 'Font Size'), sel);
    font.append(fl);
    const reset = h('div', 'est-spec-buttons');
    reset.append(
      btn('Reset to Defaults', () => {
        const d = defaultSpec();
        spec.grid = d.grid;
        spec.fontSize = d.fontSize;
        dlg.refresh();
      }),
    );
    el.append(grid, font, reset);
  };

  const title = report ? `Materials List Report Specification — ${report.name}` : saved ? `Materials List Specification — ${saved.name}` : 'Materials List Specification';
  const dlg: PaneledDialog = new PaneledDialog({
    title,
    key: 'estimating-spec',
    className: 'est-spec-dialog',
    width: 640,
    height: 520,
    numberStyle: false,
    panels: () => [
      { name: 'Categories', render: categoriesPanel },
      { name: 'Columns', render: columnsPanel },
      { name: 'Options', groups: optionsGroups() },
      { name: 'Appearance', render: appearancePanel },
    ],
    onOk: () => finish(true),
    onCancel: () => finish(false),
  });
}
