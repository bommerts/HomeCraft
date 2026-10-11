// Core side windows: Object Properties (selection, tool settings, level
// settings; ours, closed by default — Chief edits through Specification
// dialogs) and Active Layer Display Options (layers of the active layer set:
// display, lock, colour, 3D; spec §9.3), in layers-window.ts.

import type { App } from '../app';
import type { Level } from '../model';
import { entityTypes, propsProviders, registerSidePanel, tools, type Field, type PropSection } from '../registry';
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
  title: 'Object Properties',
  order: 20,
  dock: 'right',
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

export { setLayerVisible } from './layers-window';
