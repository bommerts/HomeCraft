// 3D > Materials > Plan Materials [M p.1115]: every material the plan
// references, with Search, a sortable list (Name, In Use, Surfaces) with
// Shift/Ctrl multi-select, a 3D preview, and Chief's management buttons:
// Edit, New, Copy, Purge, Delete, Merge, Add to Library and Replace (plus
// Paint With, which loads the painter). The dialog runs as one undo step:
// OK keeps the changes, Cancel rolls them back.

import type { App } from '../../core/app';
import { materialDefs } from '../../core/registry';
import { blankDraft, draftFrom, isPlanOnly, originalDef, unusedTextures } from './custom';
import { assetDataUrl, editAndSave } from './define';
import { materialName, surfaceIndex } from './painter';
import { applyPaint } from './painter-core';
import { MaterialPreview } from './preview3d';
import { painter, setActiveMaterial } from './state';
import { swatchURL } from './thumbs';
import { addToLibrary, materialForLibrary, userImage } from './user-library';

/** Materials in use: the model's surfaces, painted overrides and the ground. */
export function materialsInPlan(app: App): Map<string, number> {
  const counts = new Map<string, number>();
  const idx = surfaceIndex(app);
  for (const [, info] of idx) counts.set(info.material, (counts.get(info.material) ?? 0) + 1);
  for (const [k, m] of Object.entries(app.store.data.materials)) if (!idx.has(k)) counts.set(m, (counts.get(m) ?? 0) + 1);
  return counts;
}

/** Surfaces (model and painted) showing a material. */
function keysShowing(app: App, id: string): string[] {
  const idx = surfaceIndex(app);
  const keys = [...idx].filter(([, info]) => info.material === id).map(([k]) => k);
  for (const [k, m] of Object.entries(app.store.data.materials)) if (m === id && !idx.has(k)) keys.push(k);
  return keys;
}

/** Replace a material everywhere in the plan (one undo step). Returns how many surfaces changed. */
export function replaceMaterial(app: App, from: string, to: string | null): number {
  return applyPaint(app.store, keysShowing(app, from), to);
}

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Where a listed material's definition comes from. */
function sourceOf(app: App, id: string): string {
  if (isPlanOnly(id)) return 'Plan';
  if (id.startsWith('user:')) return 'User Catalog';
  const edited = app.store.data.customMaterials?.some((m) => m.id === id);
  return edited ? 'Library (edited)' : materialDefs.get(id) ? 'Library' : 'Missing';
}

export async function replaceDialog(app: App, from: string | null): Promise<void> {
  let find = from;
  let to: string | null = painter.material;
  const r = await app.ui.dialog({
    title: 'Replace Material',
    body: 'Every surface in the plan showing the first material is repainted with the second (one undo step).',
    sections: [
      {
        title: 'Materials',
        fields: [
          { kind: 'material', label: 'Find', value: find, set: (v) => (find = v) },
          { kind: 'material', label: 'Replace with', value: to, set: (v) => (to = v) },
        ],
      },
    ],
    buttons: [
      { id: 'ok', label: 'Replace', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok' || !find || find === to) return;
  const n = replaceMaterial(app, find, to);
  app.ui.toast(n ? `Replaced ${materialName(find)} on ${n} surface${n === 1 ? '' : 's'}.` : `${materialName(find)} isn't used in this plan.`, n ? 'success' : 'info');
}

type SortKey = 'name' | 'use' | 'count';

export async function planMaterialsDialog(app: App): Promise<void> {
  const store = app.store;
  let query = '';
  let sort: SortKey = 'name';
  let desc = false;
  let selected: string[] = painter.material ? [painter.material] : [];
  let anchor: string | null = selected[0] ?? null;
  let purgeTextures = false;
  let rows: { id: string; name: string; count: number; source: string }[] = [];

  const search = h('input', 'fld-input mat-pm-search');
  search.type = 'search';
  search.placeholder = 'Search';
  search.setAttribute('aria-label', 'Search plan materials');
  const table = h('div', 'mat-pm-table');
  table.setAttribute('role', 'listbox');
  table.setAttribute('aria-multiselectable', 'true');
  table.tabIndex = 0;
  const head = h('div', 'mat-pm-head');
  const body = h('div', 'mat-pm-body');
  table.append(head, body);
  const count = h('div', 'muted mat-pm-total');
  const preview = new MaterialPreview(app, (tid) => assetDataUrl(app, tid) ?? userImage(tid));
  const info = h('div', 'mat-pm-info');
  const buttons = h('div', 'mat-pm-buttons');

  const collect = (): void => {
    const used = materialsInPlan(app);
    const ids = new Set<string>([...used.keys(), ...(store.data.customMaterials ?? []).map((m) => m.id)]);
    ids.delete('');
    rows = [...ids].map((id) => ({ id, name: materialName(id), count: used.get(id) ?? 0, source: sourceOf(app, id) }));
    selected = selected.filter((id) => ids.has(id));
  };

  const visible = (): typeof rows => {
    const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
    const list = rows.filter((r) => words.every((w) => r.name.toLowerCase().includes(w)));
    const cmp = (a: (typeof rows)[number], b: (typeof rows)[number]): number => {
      const byName = a.name.localeCompare(b.name);
      const v = sort === 'name' ? byName : sort === 'use' ? Number(b.count > 0) - Number(a.count > 0) || byName : b.count - a.count || byName;
      return desc ? -v : v;
    };
    return list.sort(cmp);
  };

  const btn = (label: string, title: string, run: () => void | Promise<void>, enabled: boolean): HTMLButtonElement => {
    const b = h('button', 'cdlg-btn', label);
    b.type = 'button';
    b.title = title;
    b.disabled = !enabled;
    b.addEventListener('click', async () => {
      b.blur();
      await run();
      refresh();
    });
    return b;
  };

  const editDef = async (copy: boolean): Promise<void> => {
    const id = selected[0];
    const def = id ? materialDefs.get(id) : undefined;
    if (!def) return;
    const draft = draftFrom(def, !copy);
    const out = await editAndSave(app, draft);
    if (out) selected = [out];
  };

  const purge = async (): Promise<void> => {
    const unused = rows.filter((r) => r.count === 0 && store.data.customMaterials?.some((m) => m.id === r.id));
    const ids = new Set(unused.map((r) => r.id));
    if (!ids.size && !unusedTextures(store.data).length) {
      app.ui.toast('There are no unused materials to purge.');
      return;
    }
    store.commit((d) => (d.customMaterials = (d.customMaterials ?? []).filter((m) => !ids.has(m.id))));
    purgeTextures = true;
    app.ui.toast(ids.size ? `Purged ${ids.size} unused material${ids.size === 1 ? '' : 's'}.` : 'Unused images will be removed when you click OK.', 'success');
  };

  const del = (): void => {
    const ids = new Set(selected.filter((id) => store.data.customMaterials?.some((m) => m.id === id) && !(rows.find((r) => r.id === id)?.count ?? 0)));
    if (!ids.size) return;
    store.commit((d) => (d.customMaterials = (d.customMaterials ?? []).filter((m) => !ids.has(m.id))));
    selected = [];
  };

  const merge = (): void => {
    const order = visible().map((r) => r.id);
    const sel = order.filter((id) => selected.includes(id));
    if (sel.length < 2) return;
    const [keep, ...rest] = sel;
    const restSet = new Set(rest);
    const keys = rest.flatMap((id) => keysShowing(app, id));
    // Inside the dialog's transaction: the whole merge is part of its one undo step.
    applyPaint(store, keys, keep);
    store.commit((d) => (d.customMaterials = (d.customMaterials ?? []).filter((m) => !restSet.has(m.id))));
    selected = [keep];
    app.ui.toast(`Merged ${rest.length} material${rest.length === 1 ? '' : 's'} into ${materialName(keep)}.`, 'success');
  };

  const renderButtons = (): void => {
    const one = selected.length === 1 ? selected[0] : null;
    const row = (id: string): (typeof rows)[number] | undefined => rows.find((r) => r.id === id);
    const deletable = selected.length > 0 && selected.every((id) => !!store.data.customMaterials?.some((m) => m.id === id) && !(row(id)?.count ?? 0));
    buttons.replaceChildren(
      btn('Edit…', 'Open the Define Material dialog for the selected material', () => editDef(false), !!one && !!materialDefs.get(one)),
      btn('New…', 'Define a new material for this plan', async () => {
        const id = await editAndSave(app, blankDraft());
        if (id) selected = [id];
      }, true),
      btn('Copy…', 'Copy the selected material and edit the copy', () => editDef(true), !!one && !!materialDefs.get(one)),
      btn('Purge', 'Remove every material that is no longer used in the plan', () => purge(), true),
      btn('Delete', 'Remove the selected material from the plan (only when it is not in use)', () => del(), deletable),
      btn('Merge', 'Replace the other selected materials with the first one listed', () => merge(), selected.length > 1),
      btn('Add to Library', 'Add the selected material to the User Catalog for use in other plans', () => {
        for (const id of selected) {
          const cm = materialForLibrary(id);
          if (cm) addToLibrary(app, cm);
        }
      }, selected.length > 0),
      btn('Replace…', 'Replace the selected material everywhere in the plan', () => replaceDialog(app, one), !!one),
      h('span', 'mat-pm-gap'),
      btn('Paint With', 'Load the selected material into the Material Painter', () => {
        if (one) setActiveMaterial(app, one);
      }, !!one),
    );
  };

  const renderInfo = (): void => {
    const id = selected[0];
    const def = id ? materialDefs.get(id) : undefined;
    preview.show(def ?? null, def ? def.name : 'No material selected');
    info.replaceChildren();
    if (!id) return;
    const r = rows.find((x) => x.id === id);
    const add = (k: string, v: string): void => {
      const line = h('div', 'mat-pm-kv');
      line.append(h('span', 'muted', k), h('span', '', v));
      info.append(line);
    };
    add('Source', r?.source ?? '');
    if (def) add('Folder', def.category.replace(/\//g, ' › '));
    const orig = originalDef(id);
    if (orig && store.data.customMaterials?.some((m) => m.id === id) && !isPlanOnly(id)) add('Library name', orig.name);
    if (selected.length > 1) add('Selected', `${selected.length} materials`);
  };

  const renderTable = (): void => {
    head.replaceChildren();
    const col = (key: SortKey | null, label: string, cls: string): void => {
      const c = h(key ? 'button' : 'span', `mat-pm-col ${cls}`, label);
      if (key && c instanceof HTMLButtonElement) {
        c.type = 'button';
        if (sort === key) c.dataset.sort = desc ? 'desc' : 'asc';
        c.addEventListener('click', () => {
          if (sort === key) desc = !desc;
          else {
            sort = key;
            desc = false;
          }
          renderTable();
        });
      }
      head.append(c);
    };
    col(null, '', 'sw');
    col('name', 'Name', 'name');
    col('use', 'In Use', 'use');
    col('count', 'Surfaces', 'count');
    const list = visible();
    body.replaceChildren();
    if (!list.length) body.append(h('div', 'muted mat-pm-empty', rows.length ? 'No materials match.' : 'Nothing in this plan uses a material yet.'));
    for (const r of list) {
      const def = materialDefs.get(r.id);
      const tr = h('div', 'mat-pm-row' + (selected.includes(r.id) ? ' sel' : '') + (r.id === painter.material ? ' active' : ''));
      tr.setAttribute('role', 'option');
      tr.setAttribute('aria-selected', String(selected.includes(r.id)));
      const img = h('img', 'mat-pm-sw');
      img.alt = '';
      img.width = 22;
      img.height = 22;
      img.style.background = def?.color ?? '#ccc';
      if (def) {
        const url = swatchURL(def, 22, (u) => (img.src = u), true);
        if (url) img.src = url;
      }
      const name = h('span', 'mat-pm-name', r.name);
      name.title = `${r.name} — ${r.source}`;
      tr.append(img, name, h('span', 'mat-pm-use', r.count > 0 ? '✓' : ''), h('span', 'mat-pm-count', String(r.count)));
      tr.addEventListener('click', (e) => {
        if (e.shiftKey && anchor) {
          const ids = list.map((x) => x.id);
          const a = ids.indexOf(anchor);
          const b = ids.indexOf(r.id);
          selected = ids.slice(Math.min(a, b), Math.max(a, b) + 1);
        } else if (e.ctrlKey || e.metaKey) {
          selected = selected.includes(r.id) ? selected.filter((x) => x !== r.id) : [...selected, r.id];
          anchor = r.id;
        } else {
          selected = [r.id];
          anchor = r.id;
        }
        renderTable();
        renderButtons();
        renderInfo();
      });
      tr.addEventListener('dblclick', () => void editDef(false).then(refresh));
      body.append(tr);
    }
    count.textContent = `${rows.length} material${rows.length === 1 ? '' : 's'} · ${rows.filter((r) => r.count > 0).length} in use`;
  };

  const refresh = (): void => {
    collect();
    renderTable();
    renderButtons();
    renderInfo();
  };

  search.addEventListener('input', () => {
    query = search.value;
    renderTable();
  });
  search.addEventListener('keydown', (e) => e.stopPropagation());
  table.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    e.stopPropagation();
    const ids = visible().map((r) => r.id);
    const i = ids.indexOf(selected[0] ?? '');
    const next = ids[Math.max(0, Math.min(ids.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)))];
    if (next) {
      selected = [next];
      anchor = next;
      renderTable();
      renderButtons();
      renderInfo();
      body.querySelector('.sel')?.scrollIntoView({ block: 'nearest' });
    }
  });

  store.beginTransaction();
  let ok = false;
  try {
    refresh();
    const r = await app.ui.dialog({
      title: 'Plan Materials',
      width: '940px',
      body: (b) => {
        const wrap = h('div', 'mat-pm');
        const left = h('div', 'mat-pm-left');
        left.append(search, table, count);
        const right = h('div', 'mat-pm-right');
        right.append(preview.element, info);
        wrap.append(left, buttons, right);
        b.append(wrap);
        requestAnimationFrame(() => {
          preview.render();
          body.querySelector('.sel')?.scrollIntoView({ block: 'nearest' });
        });
      },
      buttons: [
        { id: 'ok', label: 'OK', primary: true },
        { id: 'cancel', label: 'Cancel' },
      ],
    });
    ok = r === 'ok';
  } finally {
    preview.dispose();
    if (ok) store.commitTransaction();
    else store.rollbackTransaction();
  }
  if (ok && purgeTextures) {
    const drop = new Set(unusedTextures(store.data));
    if (drop.size) store.mutateWithoutHistory((d) => (d.textures = d.textures.filter((t) => !drop.has(t.id))));
  }
}
