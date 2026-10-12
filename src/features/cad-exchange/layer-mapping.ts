// Layer Mapping (Chief's Import Drawing Assistant, manual p.1294-1295): how
// the layers of an imported drawing map onto plan layers.
//
// - A single layer: every DXF layer on one plan layer (Imported CAD unless
//   another is chosen).
// - Layers with the same names: each DXF layer on the plan layer of that
//   name, created when the plan has none ('cad:<name>').
// - Advanced: a plan layer chosen for each DXF layer.

import type { App } from '../../core/app';
import { layers as layerRegistry, type Field } from '../../core/registry';
import { dataOf, findImport, planLayerName } from './cad-entity';
import { CAD_LAYER, CAD_LAYER_PREFIX, cadLayerId } from './cad-model';
import { el, formDialog, note } from './form';

export type MapMode = 'single' | 'name' | 'advanced';

export interface MappingState {
  mode: MapMode;
  /** Plan layer for 'single'. */
  single: string;
  /** Plan layer per DXF layer for 'advanced' (missing = by name). */
  custom: Map<string, string>;
}

export function defaultMapping(): MappingState {
  return { mode: 'single', single: CAD_LAYER, custom: new Map() };
}

/** The registered plan layer with this name (case-insensitive), if any. */
export function layerByName(name: string): string | undefined {
  const n = name.trim().toLowerCase();
  if (!n) return undefined;
  for (const l of layerRegistry.all()) if (l.name.toLowerCase() === n) return l.id;
  return undefined;
}

/** The plan layer a DXF layer maps to "by name". */
export function byName(dxfLayer: string): string {
  return layerByName(dxfLayer) ?? cadLayerId(dxfLayer);
}

/** The layer map a state gives (undefined = everything on Imported CAD). */
export function layerMapOf(st: MappingState, dxfLayers: string[]): Record<string, string> | undefined {
  if (st.mode === 'single') {
    if (st.single === CAD_LAYER) return undefined;
    return Object.fromEntries(dxfLayers.map((n) => [n, st.single]));
  }
  const map: Record<string, string> = {};
  for (const n of dxfLayers) map[n] = st.mode === 'advanced' ? (st.custom.get(n) ?? byName(n)) : byName(n);
  return map;
}

/** The state that shows an existing layer map. */
export function mappingOf(map: Record<string, string> | undefined, dxfLayers: string[]): MappingState {
  const st = defaultMapping();
  if (!map || !dxfLayers.length) return st;
  const ids = dxfLayers.map((n) => map[n] ?? CAD_LAYER);
  if (ids.every((id) => id === ids[0])) {
    st.single = ids[0];
    return st;
  }
  if (dxfLayers.every((n, i) => ids[i] === byName(n))) {
    st.mode = 'name';
    return st;
  }
  st.mode = 'advanced';
  dxfLayers.forEach((n, i) => st.custom.set(n, ids[i]));
  return st;
}

/** Plan layers to choose from (Imported CAD first, then by name). */
export function planLayerOptions(): { value: string; label: string }[] {
  const list = layerRegistry
    .all()
    .filter((l) => l.id !== CAD_LAYER && l.id !== 'walls-ghost')
    .sort((a, b) => a.name.localeCompare(b.name));
  return [{ value: CAD_LAYER, label: layerRegistry.get(CAD_LAYER)?.name ?? 'Imported CAD' }, ...list.map((l) => ({ value: l.id, label: l.name }))];
}

/** The Layer Mapping choice (a select) and, for a single layer, the plan layer. */
export function mappingFields(st: MappingState, refresh: () => void): Field[] {
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Layer mapping',
      value: st.mode,
      options: [
        { value: 'single', label: 'All layers on a single plan layer' },
        { value: 'name', label: 'Plan layers with the same names' },
        { value: 'advanced', label: 'Advanced: a plan layer for each layer' },
      ],
      set: (v) => {
        st.mode = v as MapMode;
        refresh();
      },
    },
  ];
  if (st.mode === 'single') {
    fields.push({
      kind: 'select',
      label: 'Plan layer',
      value: st.single,
      options: planLayerOptions(),
      set: (v) => {
        st.single = v;
        refresh();
      },
    });
  }
  return fields;
}

/** The plan-layer cell of a DXF layer's row: a select (Advanced) or the target's name. */
export function mappingCell(st: MappingState, dxfLayer: string, refresh: () => void): HTMLElement {
  if (st.mode !== 'advanced') {
    const id = st.mode === 'single' ? st.single : byName(dxfLayer);
    const span = el('span', 'cadx-map-target', planLayerName(id));
    if (id.startsWith(CAD_LAYER_PREFIX) && !layerRegistry.get(id)) span.append(el('span', 'cadx-new', ' new'));
    span.title = span.textContent ?? '';
    return span;
  }
  const sel = el('select', 'cadx-map-select');
  const current = st.custom.get(dxfLayer) ?? byName(dxfLayer);
  const own = cadLayerId(dxfLayer);
  const opts = planLayerOptions();
  if (!opts.some((o) => o.value === own)) opts.splice(1, 0, { value: own, label: `New: ${dxfLayer}` });
  for (const o of opts) {
    const opt = el('option', '', o.label);
    opt.value = o.value;
    if (o.value === current) opt.selected = true;
    sel.append(opt);
  }
  sel.title = 'Plan layer';
  sel.addEventListener('keydown', (e) => e.stopPropagation());
  sel.addEventListener('change', () => {
    st.custom.set(dxfLayer, sel.value);
    refresh();
  });
  return sel;
}

/** Properties > Layer Mapping… for a placed drawing (one undo step). */
export async function layerMappingDialog(app: App, id: string): Promise<void> {
  const imp = findImport(app.store.data, id);
  const data = imp && dataOf(app.store.data, imp);
  if (!imp || !data) return;
  const names = data.layers.map((l) => l.name);
  const st = mappingOf(imp.layerMap, names);
  const r = await formDialog(app, {
    title: 'Layer Mapping',
    width: '560px',
    build(host, refresh) {
      host.append(note(`How the layers of “${imp.name}” map onto plan layers. Mapped layers are shown and hidden with the plan’s Layer Display Options.`));
      app.ui.renderFields(host, mappingFields(st, refresh));
      const list = el('div', 'cadx-layer-list cadx-scroll cadx-map-list');
      for (const n of names) {
        const row = el('div', 'cadx-map-row');
        const name = el('span', 'cadx-layer-name', n);
        name.title = n;
        row.append(name, mappingCell(st, n, refresh));
        list.append(row);
      }
      host.append(list);
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const map = layerMapOf(st, names);
  app.store.commit((d) => {
    const x = findImport(d, id);
    if (!x) return;
    if (map) x.layerMap = map;
    else delete x.layerMap;
  });
  app.ui.refreshPanels();
}

