// Core side panels: Properties (selection, tool settings, level settings)
// and Layers (2D/3D visibility per layer set).

import type { App } from '../app';
import { newId, type Level } from '../model';
import { entityTypes, layers, propsProviders, registerSidePanel, tools, type Field, type PropSection } from '../registry';
import { formatArea, formatLength } from '../units';
import { renderSections } from './fields';

function h(tag: string, cls?: string, text?: string): HTMLElement {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/** All property sections for one entity. */
export function sectionsFor(app: App, ref: { type: string; id: string }): PropSection[] {
  const out: PropSection[] = [];
  const providers = propsProviders
    .all()
    .filter((p) => p.type === ref.type || p.type === '*')
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  for (const p of providers) {
    try {
      const s = p.sections(app, ref);
      if (!s) continue;
      out.push(...(Array.isArray(s) ? s : [s]));
    } catch (err) {
      console.error(`Props "${p.id}" failed`, err);
    }
  }
  return out;
}

function levelFields(app: App, level: Level): Field[] {
  const edit = (fn: (l: Level) => void): void =>
    app.store.commit((d) => {
      const l = d.levels.find((x) => x.id === level.id);
      if (l) fn(l);
    });
  return [
    { kind: 'text', label: 'Name', value: level.name, set: (v) => edit((l) => (l.name = v.trim() || l.name)) },
    { kind: 'length', label: 'Ceiling height', value: level.height, min: 24, set: (v) => edit((l) => (l.height = v)) },
    { kind: 'length', label: 'Floor thickness', value: level.floorThickness, min: 0, set: (v) => edit((l) => (l.floorThickness = v)) },
    { kind: 'info', label: 'Floor elevation', value: formatLength(app.store.elevation(level.id)) },
  ];
}

registerSidePanel({
  id: 'properties',
  label: 'Properties',
  order: 0,
  render(app, el) {
    const sel = app.selection;
    if (sel.length === 1) {
      const ref = sel[0];
      const t = entityTypes.get(ref.type);
      let title = ref.type;
      try {
        title = t?.title(app, ref.id) ?? ref.type;
      } catch {
        // keep the type id
      }
      el.append(h('h3', 'panel-title', title));
      const sections = sectionsFor(app, ref);
      if (!sections.length) el.append(h('p', 'muted', 'No editable properties.'));
      renderSections(el, sections);
      return;
    }
    if (sel.length > 1) {
      el.append(h('h3', 'panel-title', `${sel.length} items selected`));
      const counts = new Map<string, number>();
      for (const r of sel) {
        let name = r.type;
        try {
          name = entityTypes.get(r.type)?.title(app, r.id) ?? r.type;
        } catch {
          // keep type id
        }
        counts.set(name, (counts.get(name) ?? 0) + 1);
      }
      const ul = h('ul', 'sel-summary');
      for (const [name, n] of counts) ul.append(h('li', '', `${n} × ${name}`));
      el.append(ul);
      renderSections(el, [
        {
          title: 'Actions',
          fields: [
            { kind: 'button', label: 'Rotate 90° (R)', run: () => app.editor.rotateSelection(Math.PI / 2) },
            { kind: 'button', label: `Delete ${sel.length} items`, danger: true, run: () => app.editor.deleteSelection() },
          ],
        },
      ]);
      return;
    }
    const tool = tools.get(app.tool);
    const idle = tool?.idleProps?.(app);
    if (tool && tool.id !== 'select' && idle?.length) {
      el.append(h('h3', 'panel-title', tool.label));
      renderSections(el, idle);
      return;
    }
    const level = app.level();
    el.append(h('h3', 'panel-title', level.name));
    const rooms = app.store.rooms(level.id);
    const levelArea = rooms.reduce((s, r) => s + r.area, 0);
    const totalArea = app.store.allRooms().reduce((s, r) => s + r.area, 0);
    renderSections(el, [
      { title: 'Floor', fields: levelFields(app, level) },
      {
        title: 'Plan totals',
        order: 10,
        fields: [
          { kind: 'info', label: 'Rooms on this floor', value: String(rooms.length) },
          { kind: 'info', label: 'Area on this floor', value: formatArea(levelArea) },
          { kind: 'info', label: 'Floors', value: String(app.store.data.levels.length) },
          { kind: 'info', label: 'Total interior area', value: formatArea(totalArea) },
        ],
      },
    ]);
    el.append(h('p', 'muted hint', 'Select something in the plan or 3D view to edit it.'));
  },
});

// ---------------------------------------------------------------------------
// Layers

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

registerSidePanel({
  id: 'layers',
  label: 'Layers',
  order: 20,
  render(app, el) {
    const d = app.store.data;
    const top = h('div', 'layer-sets');
    const sel = document.createElement('select');
    sel.className = 'fld-input';
    for (const s of d.layerSets) {
      const o = document.createElement('option');
      o.value = s.id;
      o.textContent = s.name;
      sel.append(o);
    }
    sel.value = d.activeLayerSet;
    sel.addEventListener('keydown', (e) => e.stopPropagation());
    sel.setAttribute('aria-label', 'Layer set');
    sel.addEventListener('change', () => {
      sel.blur();
      const before = app.store.revision;
      app.store.mutateWithoutHistory((dd) => (dd.activeLayerSet = sel.value));
      app.view3d.acceptRevision(before);
      app.ui.refreshPanels();
    });
    const btn = (label: string, fn: () => void, title = label): HTMLButtonElement => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = label;
      b.title = title;
      b.addEventListener('click', fn);
      return b;
    };
    top.append(
      h('label', 'fld-label', 'Layer set'),
      sel,
      btn('New', async () => {
        const name = await app.ui.prompt('Name for the new layer set', 'New Layer Set');
        if (!name) return;
        const cur = d.layerSets.find((s) => s.id === d.activeLayerSet);
        const id = newId('ls');
        app.store.mutateWithoutHistory((dd) => {
          dd.layerSets.push({ id, name, overrides: { ...(cur?.overrides ?? {}) } });
          dd.activeLayerSet = id;
        });
        app.ui.refreshPanels();
      }, 'New layer set (copy of the current one)'),
      btn('Rename', async () => {
        const cur = d.layerSets.find((s) => s.id === d.activeLayerSet);
        if (!cur) return;
        const name = await app.ui.prompt('Rename layer set', cur.name);
        if (!name) return;
        app.store.mutateWithoutHistory((dd) => {
          const s = dd.layerSets.find((x) => x.id === cur.id);
          if (s) s.name = name;
        });
        app.ui.refreshPanels();
      }),
      btn('Delete', async () => {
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
      }),
    );
    el.append(top);

    const groups = new Map<string, ReturnType<typeof layers.all>>();
    for (const l of layers.sorted()) {
      const g = l.group ?? 'Other';
      const list = groups.get(g) ?? [];
      list.push(l);
      groups.set(g, list);
    }
    const table = h('table', 'layer-table');
    const head = h('tr');
    head.append(h('th', '', 'Layer'), h('th', 'c', '2D'), h('th', 'c', '3D'));
    table.append(head);
    for (const [g, list] of groups) {
      const gr = h('tr', 'layer-group');
      const td = h('td', '', g);
      td.setAttribute('colspan', '3');
      gr.append(td);
      table.append(gr);
      for (const l of list) {
        const tr = h('tr');
        const cb = (checked: boolean, label: string, fn: (v: boolean) => void): HTMLElement => {
          const cell = h('td', 'c');
          const i = document.createElement('input');
          i.type = 'checkbox';
          i.checked = checked;
          i.setAttribute('aria-label', label);
          i.title = label;
          i.addEventListener('change', () => {
            fn(i.checked);
            // Give keys back to the plan (tool shortcuts, Ctrl+Z, Space-pan).
            i.blur();
          });
          cell.append(i);
          return cell;
        };
        tr.append(
          h('td', '', l.name),
          cb(app.isLayerVisible(l.id), `${l.name} — show in 2D`, (v) => setLayerVisible(app, l.id, v)),
          l.has3d ? cb(app.isLayerVisible3d(l.id), `${l.name} — show in 3D`, (v) => setLayerVisible(app, l.id, v, true)) : h('td', 'c muted', '—'),
        );
        table.append(tr);
      }
    }
    el.append(table);
    el.append(h('p', 'muted hint', 'Layer sets control what each drawing shows. Visibility is saved with the plan but is not part of undo.'));
  },
});
