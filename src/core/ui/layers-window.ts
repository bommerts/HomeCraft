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
import { layersOf } from '../edit-tools-builtin';
import { newId, registerHeavyKey } from '../model';
import { layers, registerDrawer, registerSidePanel, type Layer } from '../registry';
import { formatLength } from '../units';
import { popMenu } from './popmenu';
import { activeViewType } from './toolbar-layout';
import { planInventory, type Inventory, type LayerUse } from './plan-inventory';
import { ITEM_LABELS } from '../../features/layout/model';
import { currentSheet, editLayout, onLayoutState, selectedItem, selectItem } from '../../features/layout/state';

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
  app.store.mutateWithoutHistory(
    (d) => {
      const locks = { ...(d.layerLocks ?? {}) };
      if (on) locks[layerId] = true;
      else delete locks[layerId];
      d.layerLocks = locks;
    },
    ['layerLocks'],
  );
  app.view3d.acceptRevision(before);
  app.editor.invalidate();
  // Locked objects leave the selection.
  if (on) {
    const locked = refsOnLayer(app, layerId);
    const keep = app.selection.filter((r) => !locked.has(`${r.type}:${r.id}`));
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

/** Entities with primitives on a layer (any floor, displayed or not). */
function refsOnLayer(app: App, layerId: string): Set<string> {
  const out = new Set<string>();
  for (const [k, e] of planInventory(app).entities) if (e.layers.includes(layerId)) out.add(k);
  return out;
}

interface LayerStats {
  /** Layer -> its use (objects on all floors, primitives, style). Layers the plan does not use are absent. */
  use: Map<string, LayerUse>;
  selected: Set<string>;
}

/**
 * In-use layers, their styles and the layers of the selection, from the
 * plan's inventory (every floor, whether or not the layer is displayed):
 * Chief's Used column means the layer holds objects [M p.206].
 */
function stats(app: App): LayerStats {
  let inv: Inventory;
  try {
    inv = planInventory(app);
  } catch (err) {
    console.warn('Layer statistics failed', err);
    return { use: new Map(), selected: new Set() };
  }
  const selected = new Set<string>();
  for (const r of app.selection) for (const l of inv.entities.get(`${r.type}:${r.id}`)?.layers ?? []) selected.add(l);
  // Selected objects that draw nothing (or only on hidden helper layers) still name their layer.
  for (const r of app.selection) for (const l of layersOf(app, r)) selected.add(l);
  return { use: inv.layers, selected };
}

/** Optional columns of the layer table (Chief's Columns submenu). */
const COLUMNS = [
  { id: 'color', label: 'Color' },
  { id: 'fill', label: 'Fill' },
  { id: 'lineStyle', label: 'Line Style' },
  { id: 'weight', label: 'Line Weight' },
  { id: 'textStyle', label: 'Text Style' },
  { id: 'd3', label: '3D' },
] as const;
type ColumnId = (typeof COLUMNS)[number]['id'];

function shownColumns(app: App): Set<ColumnId> {
  const p = app.prefs.get('layerColumns');
  const hidden = new Set(Array.isArray(p) ? (p as string[]) : []);
  return new Set(COLUMNS.map((c) => c.id).filter((id) => !hidden.has(id)));
}

function toggleColumn(app: App, id: ColumnId): void {
  const p = app.prefs.get('layerColumns');
  const hidden = new Set(Array.isArray(p) ? (p as string[]) : []);
  if (hidden.has(id)) hidden.delete(id);
  else hidden.add(id);
  app.prefs.set('layerColumns', [...hidden]);
}

type SortKey = 'name' | 'used' | 'disp' | 'lock' | 'color' | 'fill' | 'lineStyle' | 'weight' | 'textStyle' | 'd3';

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
    // A layout window shows its page's views and their layer sets, not the plan's layers.
    if (activeViewType(this.app) === 'layout') this.buildLayout();
    else this.build();
  }

  /**
   * Layout Page Display Options: the current page's layout views; a plan
   * view draws with its own layer set (Chief: each view sent to layout
   * keeps the layer set of its saved plan view).
   */
  private buildLayout(): void {
    const app = this.app;
    const root = this.root;
    root.replaceChildren();
    const sheet = currentSheet(app);
    const top = h('div', 'ald-top');
    top.append(h('div', 'ald-props-head', `Layout Page Display Options${sheet ? ` — ${sheet.number} ${sheet.name}`.trimEnd() : ''}`));
    root.append(top);
    if (!sheet) {
      root.append(h('p', 'ald-layout-note', 'This layout has no pages yet. Send a view to layout or create the default pages.'));
      return;
    }
    const wrap = h('div', 'ald-table-wrap');
    const table = h('table', 'ald-table ald-layout-table');
    const head = h('tr');
    head.append(h('th', '', 'Layout View'), h('th', '', 'Type'), h('th', '', 'Layer Set'));
    const thead = h('thead');
    thead.append(head);
    const tbody = h('tbody');
    const sel = selectedItem(app);
    const sets = [{ value: '', label: 'Active layer set' }, ...app.store.data.layerSets.map((s) => ({ value: s.id, label: s.name }))];
    for (const it of sheet.items) {
      const tr = h('tr', sel?.id === it.id ? 'selected' : '');
      const title = 'title' in it && typeof it.title === 'string' && it.title ? it.title : ITEM_LABELS[it.kind];
      const name = h('td', 'ald-name', title);
      name.title = title;
      name.addEventListener('click', () => {
        selectItem(it.id);
        this.buildLayout();
      });
      const ls = h('td');
      if (it.kind === 'plan') {
        const s = h('select', 'fld-input');
        for (const o of sets) {
          const opt = h('option', '', o.label);
          opt.value = o.value;
          s.append(opt);
        }
        s.value = it.layerSetId ?? '';
        s.setAttribute('aria-label', `${title} — layer set`);
        s.addEventListener('keydown', (e) => e.stopPropagation());
        s.addEventListener('change', () => {
          const v = s.value;
          editLayout(app, (l) => {
            for (const sh of l.sheets)
              for (const x of sh.items)
                if (x.id === it.id && x.kind === 'plan') {
                  if (v) x.layerSetId = v;
                  else delete x.layerSetId;
                }
          });
          s.blur();
        });
        ls.append(s);
      } else ls.append(h('span', 'muted', '—'));
      tr.append(name, h('td', '', ITEM_LABELS[it.kind]), ls);
      tbody.append(tr);
    }
    if (!sheet.items.length) {
      const tr = h('tr');
      const td = h('td', 'lb-empty', 'This page is empty.');
      td.colSpan = 3;
      tr.append(td);
      tbody.append(tr);
    }
    table.append(thead, tbody);
    wrap.append(table);
    root.append(wrap);
    root.append(h('p', 'ald-layout-note', 'Plan views on a layout page draw with their own layer set. Return to the Floor Plan tab to change which layers each set displays.'));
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
    const cols = shownColumns(app);
    // The name column keeps room to read; the table scrolls sideways in a narrow window.
    const wide = ['lineStyle', 'weight', 'textStyle'].filter((c) => cols.has(c as ColumnId)).length;
    table.style.minWidth = `${150 + (3 + cols.size - wide) * 34 + wide * 56}px`;
    head.append(col('name', 'Name', 'Layer name', ''), col('used', 'Used', 'In use: objects in the plan are on this layer (any floor)'), col('disp', 'Disp', 'Display in plan view'), col('lock', 'Lock', 'Locked: objects cannot be selected'));
    if (cols.has('color')) head.append(col('color', 'Color', 'Line color'));
    if (cols.has('fill')) head.append(col('fill', 'Fill', 'Fill style'));
    if (cols.has('lineStyle')) head.append(col('lineStyle', 'Line Style', 'Line style', 'c w'));
    if (cols.has('weight')) head.append(col('weight', 'Line Wt', 'Line weight', 'c w'));
    if (cols.has('textStyle')) head.append(col('textStyle', 'Text Style', 'Text style (character height)', 'c w'));
    if (cols.has('d3')) head.append(col('d3', '3D', 'Display in 3D views'));
    // Right-click the header for the Columns submenu [M p.211].
    head.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      popMenu(
        e.clientX,
        e.clientY,
        COLUMNS.map((c) => ({ label: c.label, checked: cols.has(c.id), run: () => toggleColumn(app, c.id) })),
      );
    });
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
      const use = st.use.get(one.id);
      const style = use?.style ?? {};
      const rows: [string, string][] = [
        ['Name', one.name],
        ['Group', one.group ?? 'Other'],
        ['Display', app.isLayerVisible(one.id) ? 'On' : 'Off'],
        ['Lock', isLayerLocked(app, one.id) ? 'Locked' : 'Unlocked'],
        ['Objects', use ? `${use.objects} in the plan${use.objects !== use.objectsHere ? `, ${use.objectsHere} on this floor` : ''}` : 'None'],
        ['Line Color', style.color ?? '—'],
        ['Fill Style', fillText(style)],
        ['Line Style', style.lineStyle ?? '—'],
        ['Line Weight', style.weight !== undefined ? weightText(style.weight) : '—'],
        ['Text Style', style.textSize !== undefined ? textStyleText(style.textSize) : '—'],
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
      const style = st.use.get(l.id)?.style ?? {};
      switch (this.sort.key) {
        case 'name':
          return l.name.toLowerCase();
        case 'used':
          return st.use.get(l.id)?.objects ? 0 : 1;
        case 'disp':
          return app.isLayerVisible(l.id) ? 0 : 1;
        case 'lock':
          return isLayerLocked(app, l.id) ? 0 : 1;
        case 'color':
          return style.color ?? '~';
        case 'fill':
          return fillText(style);
        case 'lineStyle':
          return style.lineStyle ?? '~';
        case 'weight':
          return style.weight ?? 999;
        case 'textStyle':
          return style.textSize ?? 999;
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
    const cols = shownColumns(app);
    if (!list.length) {
      const tr = h('tr');
      const td = h('td', 'lb-empty', 'No layers match.');
      td.colSpan = 4 + cols.size;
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
      const use = st.use.get(l.id);
      const n = use?.objects ?? 0;
      if (n) {
        const dot = h('span', 'ald-used');
        dot.title = `In use: ${n} object${n === 1 ? '' : 's'} in the plan${use && use.objectsHere !== n ? ` (${use.objectsHere} on this floor)` : ''}`;
        used.append(dot);
      }
      const style = use?.style ?? {};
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
      tr.append(
        name,
        used,
        cb(app.isLayerVisible(l.id), `${l.name} — display in plan`, (v) => setLayerVisible(app, l.id, v)),
        cb(isLayerLocked(app, l.id), `${l.name} — lock`, (v) => setLayerLocked(app, l.id, v), 'ald-lock'),
      );
      if (cols.has('color')) {
        const color = h('td', 'c');
        if (style.color) {
          const sw = h('span', 'ald-swatch');
          sw.style.background = style.color;
          sw.title = style.color;
          color.append(sw);
        }
        tr.append(color);
      }
      if (cols.has('fill')) {
        const fill = h('td', 'c');
        if (style.fill || style.hatch) {
          const sw = h('span', `ald-swatch ald-fill${style.hatch ? ' hatch' : ''}`);
          if (style.fill) sw.style.background = style.fill;
          sw.title = fillText(style);
          fill.append(sw);
        }
        tr.append(fill);
      }
      if (cols.has('lineStyle')) {
        const ls = h('td', 'c w');
        if (style.lineStyle) {
          const sample = h('span', `ald-line ${style.lineStyle.toLowerCase()}`);
          sample.title = style.lineStyle;
          ls.append(sample);
        }
        tr.append(ls);
      }
      if (cols.has('weight')) tr.append(h('td', 'c w ald-num', style.weight !== undefined ? weightText(style.weight) : ''));
      if (cols.has('textStyle')) tr.append(h('td', 'c w ald-num', style.textSize !== undefined ? textStyleText(style.textSize) : ''));
      if (cols.has('d3')) tr.append(l.has3d ? cb(app.isLayerVisible3d(l.id), `${l.name} — display in 3D`, (v) => setLayerVisible(app, l.id, v, true)) : h('td', 'c muted', '—'));
      tbody.append(tr);
    }
  }

  /** Find Objects on Layer(s): select them on this floor, else on the first floor that has some. */
  private find(): void {
    const app = this.app;
    const want = this.selectedRows;
    const byLevel = new Map<string, { type: string; id: string }[]>();
    for (const e of planInventory(app).entities.values()) {
      if (!e.layers.some((l) => want.has(l) && !isLayerLocked(app, l))) continue;
      for (const lv of e.levels) {
        let arr = byLevel.get(lv);
        if (!arr) byLevel.set(lv, (arr = []));
        arr.push(e.ref);
      }
    }
    const level = byLevel.has(app.levelId) ? app.levelId : app.store.data.levels.map((l) => l.id).find((id) => byLevel.has(id));
    if (!level) {
      app.ui.toast('No objects are on the selected layer(s).');
      return;
    }
    if (!app.isLayerVisible([...want][0]) && want.size === 1) app.ui.toast('That layer is turned off: its objects are selected but not displayed.');
    app.views.activate('plan');
    if (level !== app.levelId) app.setLevel(level);
    app.select(byLevel.get(level)!);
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

function fillText(s: { fill?: string; hatch?: boolean }): string {
  if (s.hatch) return s.fill ? 'Pattern + Solid' : 'Pattern';
  return s.fill ? 'Solid' : 'None';
}

/** Line weight as Chief shows it: px on screen, 1/100" printed (weight × 0.25 mm). */
function weightText(px: number): string {
  return String(Math.round(px * 10));
}

function textStyleText(size: number): string {
  return formatLength(size);
}

let win: LayersWindow | null = null;

registerSidePanel({
  id: 'layers',
  label: 'Layers',
  title: 'Active Layer Display Options',
  order: 10,
  dock: 'right',
  render(app, host) {
    if (!win) {
      win = new LayersWindow(app);
      // Layout pages and their selection change outside the plan store.
      onLayoutState(() => {
        if (activeViewType(app) === 'layout') app.ui.refreshPanels();
      });
    }
    win.render(host);
  },
});
