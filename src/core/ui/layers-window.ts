// Chief's Active Layer Display Options side window [M p.208–212; spec §9.3].
// It follows the selection: with nothing selected it shows the active Layer
// Set; with objects selected it shows only their layers (Show All Layers
// brings the rest back). Layer Set drop-down and Name Filter at the top; a
// table of Name · Used · Disp · Lock · Color · 3D (ours) sortable by its
// headers; Select All / New / Copy / Rename / Delete / Find below it, and the
// selected layer's properties.
//
// Lock is real: a locked layer's plan objects cannot be selected or edited
// (a last drawer strips their selection refs). Locks are saved with the
// plan, outside undo, like layer sets.

import './css/browsers.css';
import type { App } from '../app';
import type { Prim } from '../drawing';
import { newId, registerHeavyKey } from '../model';
import { layers, registerDrawer, registerSidePanel, type Layer } from '../registry';

declare module '../model' {
  interface PlanData {
    /** Layers locked against selection in the plan (Active Layer Display Options). */
    layerLocks?: Record<string, boolean>;
  }
}

registerHeavyKey('layerLocks');

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** Set a layer's visibility in the active layer set (2D) or the plan's 3D list. Not undoable. */
export function setLayerVisible(app: App, layerId: string, on: boolean, in3d = false): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    if (in3d) d.layers3d[layerId] = on;
    else {
      const set = d.layerSets.find((s) => s.id === d.activeLayerSet) ?? d.layerSets[0];
      if (set) set.overrides[layerId] = on;
    }
  });
  app.view3d.acceptRevision(before);
}

export function isLayerLocked(app: App, layerId: string): boolean {
  return !!app.store.data.layerLocks?.[layerId];
}

export function setLayerLocked(app: App, layerId: string, on: boolean): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    const locks = { ...(d.layerLocks ?? {}) };
    if (on) locks[layerId] = true;
    else delete locks[layerId];
    d.layerLocks = locks;
  });
  app.view3d.acceptRevision(before);
  app.editor.invalidate();
  // Locked objects leave the selection.
  if (on) {
    const keep = app.selection.filter((r) => !refsOnLayer(app, layerId).has(`${r.type}:${r.id}`));
    if (keep.length !== app.selection.length) app.select(keep);
  }
  app.editor.requestDraw();
}

// Locked layers: strip selection refs from their primitives (runs after every other drawer).
registerDrawer({
  id: 'layer-locks',
  order: 1e9,
  draw(app, d, _level, opts) {
    const locks = app.store.data.layerLocks;
    if (!locks || opts.print) return;
    for (const p of d.prims) {
      if (locks[p.layer]) {
        delete p.ref;
        delete p.pick;
      }
    }
  },
});

/** Entities with primitives on a layer in the current plan display list. */
function refsOnLayer(app: App, layerId: string): Set<string> {
  const out = new Set<string>();
  for (const p of app.editor.prims) if (p.layer === layerId && p.ref) out.add(`${p.ref.type}:${p.ref.id}`);
  return out;
}

interface LayerStats {
  count: Map<string, number>;
  color: Map<string, string>;
  selected: Set<string>;
}

/** Use counts and representative colours from the plan's (cached) screen display list; layers of the selection. */
function stats(app: App): LayerStats {
  const count = new Map<string, number>();
  const color = new Map<string, string>();
  const selected = new Set<string>();
  const sel = new Set(app.selection.map((r) => `${r.type}:${r.id}`));
  let prims: Prim[] = [];
  try {
    prims = app.editor.prims;
  } catch {
    prims = [];
  }
  for (const p of prims) {
    count.set(p.layer, (count.get(p.layer) ?? 0) + 1);
    if (!color.has(p.layer)) {
      const c = 'stroke' in p && p.stroke ? p.stroke.color : 'color' in p && typeof p.color === 'string' ? p.color : 'fill' in p && typeof p.fill === 'string' ? p.fill : undefined;
      if (c && c !== 'none' && c !== 'transparent') color.set(p.layer, c);
    }
    if (p.ref && sel.has(`${p.ref.type}:${p.ref.id}`)) selected.add(p.layer);
  }
  return { count, color, selected };
}

type SortKey = 'name' | 'used' | 'disp' | 'lock' | 'd3';

class LayersWindow {
  readonly root = h('div', 'ald');
  private filter = '';
  private showAll = false;
  private sort: { key: SortKey; dir: 1 | -1 } = { key: 'name', dir: 1 };
  private selectedRows = new Set<string>();

  constructor(private app: App) {
    this.root.dataset.swPersistent = '';
  }

  render(host: HTMLElement): void {
    if (this.root.parentElement !== host) host.replaceChildren(this.root);
    // Keep focus in the name filter while typing.
    if (this.root.contains(document.activeElement) && document.activeElement?.tagName === 'INPUT' && (document.activeElement as HTMLInputElement).type === 'search') return;
    this.build();
  }

  private build(): void {
    const app = this.app;
    const d = app.store.data;
    const root = this.root;
    const scroll = root.querySelector('.ald-table-wrap')?.scrollTop ?? 0;
    root.replaceChildren();
    const st = stats(app);
    const followSel = app.selection.length > 0 && !this.showAll;

    // Layer Set + Name Filter
    const top = h('div', 'ald-top');
    const setRow = h('label', 'ald-field');
    setRow.append(h('span', '', 'Layer Set:'));
    const sel = h('select', 'fld-input');
    for (const s of d.layerSets) {
      const o = h('option', '', s.name);
      o.value = s.id;
      sel.append(o);
    }
    sel.value = d.activeLayerSet;
    sel.setAttribute('aria-label', 'Layer set');
    sel.addEventListener('keydown', (e) => e.stopPropagation());
    sel.addEventListener('change', () => {
      sel.blur();
      const before = app.store.revision;
      app.store.mutateWithoutHistory((dd) => (dd.activeLayerSet = sel.value));
      app.view3d.acceptRevision(before);
      app.ui.refreshPanels();
    });
    setRow.append(sel);
    const filterRow = h('label', 'ald-field');
    filterRow.append(h('span', '', 'Name Filter:'));
    const filt = h('input', 'fld-input');
    filt.type = 'search';
    filt.value = this.filter;
    filt.placeholder = 'Layer name';
    filt.addEventListener('keydown', (e) => e.stopPropagation());
    filt.addEventListener('input', () => {
      this.filter = filt.value;
      this.renderRows(tbody, st, followSel);
    });
    filterRow.append(filt);
    top.append(setRow, filterRow);
    root.append(top);

    if (app.selection.length) {
      const note = h('label', 'ald-follow');
      const cb = h('input');
      cb.type = 'checkbox';
      cb.checked = this.showAll;
      cb.addEventListener('change', () => {
        this.showAll = cb.checked;
        cb.blur();
        this.build();
      });
      note.append(cb, h('span', '', `Show All Layers (showing the layers of ${app.selection.length === 1 ? 'the selected object' : `${app.selection.length} selected objects`})`));
      root.append(note);
    }

    // Table
    const wrap = h('div', 'ald-table-wrap');
    const table = h('table', 'ald-table');
    const head = h('tr');
    const col = (key: SortKey, label: string, title: string, cls = 'c'): HTMLElement => {
      const th = h('th', cls, label + (this.sort.key === key ? (this.sort.dir === 1 ? ' ▴' : ' ▾') : ''));
      th.title = `${title} — click to sort`;
      th.addEventListener('click', () => {
        this.sort = { key, dir: this.sort.key === key ? ((-this.sort.dir) as 1 | -1) : 1 };
        this.build();
      });
      return th;
    };
    head.append(col('name', 'Name', 'Layer name', ''), col('used', 'Used', 'Objects on this floor use the layer'), col('disp', 'Disp', 'Display in plan view'), col('lock', 'Lock', 'Locked: objects cannot be selected'), h('th', 'c', 'Color'), col('d3', '3D', 'Display in 3D views (ours)'));
    const thead = h('thead');
    thead.append(head);
    const tbody = h('tbody');
    table.append(thead, tbody);
    wrap.append(table);
    root.append(wrap);
    this.renderRows(tbody, st, followSel);
    wrap.scrollTop = scroll;

    // Buttons
    const btns = h('div', 'ald-buttons');
    const btn = (label: string, title: string, fn: () => void, disabled = false): void => {
      const b = h('button', '', label);
      b.type = 'button';
      b.title = title;
      b.disabled = disabled;
      b.addEventListener('click', () => {
        fn();
        b.blur();
      });
      btns.append(b);
    };
    const visible = this.visibleLayers(st, followSel);
    btn('Select All', 'Select every layer row', () => {
      this.selectedRows = new Set(visible.map((l) => l.id));
      this.build();
    });
    btn('New', 'New layer set (a copy of the current one)', () => void this.newSet(false));
    btn('Copy', 'Copy the current layer set', () => void this.newSet(true));
    btn('Rename', 'Rename the current layer set', () => void this.renameSet());
    btn('Delete', 'Delete the current layer set', () => void this.deleteSet(), d.layerSets.length < 2);
    btn('Find', 'Find Objects on Layer(s): select the objects on the selected layers', () => this.find(), !this.selectedRows.size);
    root.append(btns);

    // Properties for Selected Layer
    const one = this.selectedRows.size === 1 ? layers.get([...this.selectedRows][0]) : undefined;
    const props = h('div', 'ald-props');
    props.append(h('div', 'ald-props-head', 'Properties for Selected Layer'));
    if (one) {
      const t = h('table', 'lb-details');
      const rows: [string, string][] = [
        ['Name', one.name],
        ['Group', one.group ?? 'Other'],
        ['Display', app.isLayerVisible(one.id) ? 'On' : 'Off'],
        ['Lock', isLayerLocked(app, one.id) ? 'Locked' : 'Unlocked'],
        ['Objects', String(st.count.get(one.id) ?? 0)],
      ];
      for (const [k, v] of rows) {
        const tr = h('tr');
        tr.append(h('th', '', k), h('td', '', v));
        t.append(tr);
      }
      props.append(t);
    } else props.append(h('p', 'lb-empty', this.selectedRows.size ? `${this.selectedRows.size} layers selected.` : 'Click a layer name to select it.'));
    root.append(props);
  }

  private visibleLayers(st: LayerStats, followSel: boolean): Layer[] {
    const q = this.filter.trim().toLowerCase();
    const list = layers.all().filter((l) => (!q || l.name.toLowerCase().includes(q)) && (!followSel || st.selected.has(l.id)));
    const app = this.app;
    const val = (l: Layer): number | string => {
      switch (this.sort.key) {
        case 'name':
          return l.name.toLowerCase();
        case 'used':
          return st.count.get(l.id) ? 0 : 1;
        case 'disp':
          return app.isLayerVisible(l.id) ? 0 : 1;
        case 'lock':
          return isLayerLocked(app, l.id) ? 0 : 1;
        case 'd3':
          return l.has3d ? (app.isLayerVisible3d(l.id) ? 0 : 1) : 2;
      }
    };
    return list.sort((a, b) => {
      const x = val(a);
      const y = val(b);
      const c = typeof x === 'string' ? x.localeCompare(y as string) : x - (y as number);
      return (c || a.name.localeCompare(b.name)) * this.sort.dir;
    });
  }

  private renderRows(tbody: HTMLElement, st: LayerStats, followSel: boolean): void {
    const app = this.app;
    tbody.replaceChildren();
    const list = this.visibleLayers(st, followSel);
    if (!list.length) {
      const tr = h('tr');
      const td = h('td', 'lb-empty', 'No layers match.');
      td.colSpan = 6;
      tr.append(td);
      tbody.append(tr);
      return;
    }
    for (const l of list) {
      const tr = h('tr', this.selectedRows.has(l.id) ? 'selected' : '');
      const name = h('td', 'ald-name', l.name);
      name.title = `${l.name} (${l.group ?? 'Other'})`;
      name.addEventListener('click', (e) => {
        if (e.ctrlKey || e.metaKey) {
          if (this.selectedRows.has(l.id)) this.selectedRows.delete(l.id);
          else this.selectedRows.add(l.id);
        } else this.selectedRows = new Set([l.id]);
        this.build();
      });
      name.addEventListener('dblclick', () => {
        this.selectedRows = new Set([l.id]);
        this.find();
      });
      const used = h('td', 'c');
      const n = st.count.get(l.id) ?? 0;
      if (n) {
        const dot = h('span', 'ald-used');
        dot.title = `${n} drawing item${n === 1 ? '' : 's'} on this floor`;
        used.append(dot);
      }
      const cb = (checked: boolean, label: string, fn: (v: boolean) => void, cls = ''): HTMLElement => {
        const cell = h('td', `c ${cls}`.trim());
        const i = h('input');
        i.type = 'checkbox';
        i.checked = checked;
        i.title = label;
        i.setAttribute('aria-label', label);
        i.addEventListener('change', () => {
          fn(i.checked);
          // Give keys back to the plan.
          i.blur();
          app.ui.refreshPanels();
        });
        cell.append(i);
        return cell;
      };
      const color = h('td', 'c');
      const c = st.color.get(l.id);
      if (c) {
        const sw = h('span', 'ald-swatch');
        sw.style.background = c;
        sw.title = c;
        color.append(sw);
      }
      tr.append(
        name,
        used,
        cb(app.isLayerVisible(l.id), `${l.name} — display in plan`, (v) => setLayerVisible(app, l.id, v)),
        cb(isLayerLocked(app, l.id), `${l.name} — lock`, (v) => setLayerLocked(app, l.id, v), 'ald-lock'),
        color,
        l.has3d ? cb(app.isLayerVisible3d(l.id), `${l.name} — display in 3D`, (v) => setLayerVisible(app, l.id, v, true)) : h('td', 'c muted', '—'),
      );
      tbody.append(tr);
    }
  }

  private find(): void {
    const app = this.app;
    const want = this.selectedRows;
    const refs = new Map<string, { type: string; id: string }>();
    for (const p of app.editor.prims) if (want.has(p.layer) && p.ref) refs.set(`${p.ref.type}:${p.ref.id}`, p.ref);
    if (!refs.size) {
      app.ui.toast('Nothing on the selected layer(s) on this floor.');
      return;
    }
    app.views.activate('plan');
    app.select([...refs.values()]);
  }

  private async newSet(copy: boolean): Promise<void> {
    const app = this.app;
    const d = app.store.data;
    const cur = d.layerSets.find((s) => s.id === d.activeLayerSet);
    const name = await app.ui.prompt(copy ? 'Name for the copy of this layer set' : 'Name for the new layer set', copy && cur ? `${cur.name} Copy` : 'New Layer Set');
    if (!name) return;
    const id = newId('ls');
    app.store.mutateWithoutHistory((dd) => {
      dd.layerSets.push({ id, name, overrides: { ...(cur?.overrides ?? {}) } });
      dd.activeLayerSet = id;
    });
    app.ui.refreshPanels();
  }

  private async renameSet(): Promise<void> {
    const app = this.app;
    const d = app.store.data;
    const cur = d.layerSets.find((s) => s.id === d.activeLayerSet);
    if (!cur) return;
    const name = await app.ui.prompt('Rename layer set', cur.name);
    if (!name) return;
    app.store.mutateWithoutHistory((dd) => {
      const s = dd.layerSets.find((x) => x.id === cur.id);
      if (s) s.name = name;
    });
    app.ui.refreshPanels();
  }

  private async deleteSet(): Promise<void> {
    const app = this.app;
    const d = app.store.data;
    if (d.layerSets.length <= 1) {
      app.ui.toast('A plan needs at least one layer set.', 'error');
      return;
    }
    const cur = d.layerSets.find((s) => s.id === d.activeLayerSet);
    if (!cur || !(await app.ui.confirm(`Delete the layer set "${cur.name}"?`, 'Delete'))) return;
    app.store.mutateWithoutHistory((dd) => {
      dd.layerSets = dd.layerSets.filter((s) => s.id !== cur.id);
      dd.activeLayerSet = dd.layerSets[0].id;
    });
    app.ui.refreshPanels();
  }
}

let win: LayersWindow | null = null;

registerSidePanel({
  id: 'layers',
  label: 'Layers',
  title: 'Active Layer Display Options',
  order: 10,
  dock: 'right',
  render(app, host) {
    win ??= new LayersWindow(app);
    win.render(host);
  },
});
