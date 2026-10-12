// The LIGHT DATA panel of a light fixture's Specification dialog [M p.701]:
// the Light Sources table (Add Light, Copy Light, Delete Light; click a row
// to edit it), Light Characteristics (Point or Spot, Max Intensity in
// lumens, Color or Temperature, Tilt / Direction / Cut Off angles and Drop
// Off Rate for spots), Offset (From Base, X, Y Position) and Options (On in
// the light set in use, Casts Shadows, Show Position in Camera View), plus
// Adjust Brightness for the whole fixture. Data model: lightsources.ts.

import type { App } from '../../core/app';
import type { PlacedObject } from '../../core/model';
import { catalog, registerProps, type CatalogItem, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import { ID } from './ids';
import { activeLightSet, fixtureSources, lightState, setBrightness, setLightsOn, storeSources, type SourceData } from './lightsources';
import { KELVIN_PRESETS, LUMEN_PRESETS, kelvinToHex } from './photometry';

/** The selected row of each fixture's Light Sources table (kept while the dialog refreshes). */
const selected = new Map<string, number>();

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function editSources(app: App, id: string, fn: (list: SourceData[], o: PlacedObject, item: CatalogItem | undefined) => void): void {
  app.store.commit((d) => {
    const o = d.objects.find((x) => x.id === id);
    if (!o) return;
    const item = catalog.get(o.catalogId);
    const list = fixtureSources(o, item);
    fn(list, o, item);
    storeSources(o, list);
  });
}

function setSource(app: App, id: string, i: number, patch: Partial<SourceData>): void {
  editSources(app, id, (list) => {
    if (list[i]) Object.assign(list[i], patch);
  });
}

function colorText(s: SourceData): string {
  return s.kelvin === null ? (s.color ?? '#ffffff') : `${s.kelvin} K`;
}

function swatch(s: SourceData): HTMLElement {
  const sw = h('span', 'elec-swatch');
  sw.style.background = s.kelvin === null ? s.color ?? '#ffffff' : kelvinToHex(s.kelvin);
  return sw;
}

/** Light Characteristics, Offset and Options of one source. */
function sourceFields(app: App, o: PlacedObject, src: SourceData, i: number): Field[] {
  const set = (patch: Partial<SourceData>): void => setSource(app, o.id, i, patch);
  const lOpts = LUMEN_PRESETS.map((l) => ({ value: String(l.value), label: l.label }));
  if (!LUMEN_PRESETS.some((l) => l.value === src.lumens)) lOpts.unshift({ value: String(src.lumens), label: `Custom Lumens (${src.lumens} lm)` });
  const kOpts = KELVIN_PRESETS.map((k) => ({ value: String(k.value), label: k.label }));
  if (src.kelvin !== null && !KELVIN_PRESETS.some((k) => k.value === src.kelvin)) kOpts.unshift({ value: String(src.kelvin), label: `${src.kelvin} K` });
  kOpts.push({ value: 'custom', label: 'Custom Color' });
  const lightSet = activeLightSet(app.store.data);
  const fields: Field[] = [
    {
      kind: 'select',
      label: 'Source Type',
      value: src.type,
      options: [
        { value: 'point', label: 'Point Light' },
        { value: 'spot', label: 'Spot Light' },
      ],
      set: (v) => set({ type: v === 'spot' ? 'spot' : 'point' }),
    },
    { kind: 'select', label: 'Max Intensity', value: String(src.lumens), options: lOpts, set: (v) => set({ lumens: Number(v) }) },
    { kind: 'number', label: 'Intensity', value: src.lumens, min: 0, max: 100000, step: 50, unit: 'lm', set: (v) => set({ lumens: v }) },
    {
      kind: 'select',
      label: 'Temperature',
      value: src.kelvin === null ? 'custom' : String(src.kelvin),
      options: kOpts,
      set: (v) => (v === 'custom' ? set({ kelvin: null, color: src.color ?? kelvinToHex(src.kelvin ?? 2700) }) : set({ kelvin: Number(v), color: undefined })),
    },
  ];
  if (src.kelvin === null) fields.push({ kind: 'color', label: 'Color', value: src.color ?? '#ffffff', set: (v) => set({ color: v, kelvin: null }) });
  if (src.type === 'spot') {
    fields.push(
      { kind: 'number', label: 'Tilt Angle', value: src.tilt, min: -90, max: 90, step: 5, unit: '°', set: (v) => set({ tilt: v }) },
      { kind: 'number', label: 'Direction Angle', value: src.direction, min: -360, max: 360, step: 15, unit: '°', set: (v) => set({ direction: ((v % 360) + 360) % 360 }) },
      { kind: 'number', label: 'Cut Off Angle', value: src.cutoff, min: 1, max: 180, step: 5, unit: '°', set: (v) => set({ cutoff: v }) },
      { kind: 'number', label: 'Drop Off Rate', value: Math.round(src.dropoff * 100), min: 0, max: 100, step: 5, unit: '%', set: (v) => set({ dropoff: v / 100 }) },
    );
  } else fields.push({ kind: 'info', label: 'Angles', value: 'Tilt, Direction, Cut Off and Drop Off apply to Spot Lights.' });
  fields.push(
    { kind: 'length', label: 'From Base', value: src.fromBase, set: (v) => set({ fromBase: v }) },
    { kind: 'length', label: 'X Position', value: src.x, set: (v) => set({ x: v }) },
    { kind: 'length', label: 'Y Position', value: src.y, set: (v) => set({ y: v }) },
    { kind: 'checkbox', label: 'On (this light)', value: src.on, set: (v) => set({ on: v }) },
    { kind: 'checkbox', label: 'Casts Shadows', value: src.shadows, set: (v) => set({ shadows: v }) },
    { kind: 'checkbox', label: 'Show Position in Camera View', value: src.showPosition, set: (v) => set({ showPosition: v }) },
  );
  if (lightSet) fields.push({ kind: 'info', label: 'Light Set', value: `Fixture On and Brightness below are for "${lightSet.name}".` });
  return fields;
}

/** The Light Sources table with its buttons, and the selected source's settings under it. */
function sourcesEditor(app: App, o: PlacedObject, el: HTMLElement): void {
  const item = catalog.get(o.catalogId);
  const list = fixtureSources(o, item);
  let sel = Math.min(selected.get(o.id) ?? 0, Math.max(0, list.length - 1));
  const box = h('div', 'elec-sources');
  const table = h('table', 'elec-sources-table');
  const head = h('tr');
  for (const t of ['Name', 'Type', 'Intensity', 'Color', 'On']) head.append(h('th', undefined, t));
  table.append(head);
  const detail = h('div', 'elec-source-detail');
  const renderDetail = (): void => {
    detail.replaceChildren();
    const src = list[sel];
    if (!src) return;
    const title = h('div', 'elec-source-title', `${src.name} — Light Characteristics`);
    const fields = h('div');
    app.ui.renderFields(fields, sourceFields(app, o, src, sel));
    detail.append(title, fields);
  };
  list.forEach((src, i) => {
    const tr = h('tr');
    if (i === sel) tr.classList.add('sel');
    tr.tabIndex = 0;
    const c = h('td');
    c.append(swatch(src), h('span', undefined, colorText(src)));
    tr.append(h('td', undefined, src.name), h('td', undefined, src.type === 'spot' ? 'Spot' : 'Point'), h('td', 'num', `${src.lumens} lm`), c, h('td', 'num', src.on ? '✓' : '—'));
    const pick = (): void => {
      sel = i;
      selected.set(o.id, i);
      for (const row of table.querySelectorAll('tr')) row.classList.remove('sel');
      tr.classList.add('sel');
      renderDetail();
    };
    tr.addEventListener('click', pick);
    tr.addEventListener('keydown', (e) => {
      if (e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        pick();
      }
    });
    table.append(tr);
  });
  const buttons = h('div', 'elec-sources-buttons');
  const btn = (label: string, run: () => void, disabled = false): void => {
    const b = h('button', 'cdlg-btn elec-btn', label);
    b.type = 'button';
    b.disabled = disabled;
    b.addEventListener('click', run);
    buttons.append(b);
  };
  btn('Add Light', () =>
    editSources(app, o.id, (l) => {
      l.push({ name: `Light ${l.length + 1}`, type: 'point', lumens: 800, kelvin: 2700, tilt: -90, direction: 0, cutoff: 90, dropoff: 0.65, fromBase: 2, x: 0, y: 0, on: true, shadows: false, showPosition: false });
      selected.set(o.id, l.length - 1);
    }),
  );
  btn(
    'Copy Light',
    () =>
      editSources(app, o.id, (l) => {
        const src = l[sel];
        if (!src) return;
        l.push({ ...src, name: `${src.name} copy` });
        selected.set(o.id, l.length - 1);
      }),
    !list[sel],
  );
  btn(
    'Delete Light',
    () =>
      editSources(app, o.id, (l) => {
        l.splice(sel, 1);
        selected.set(o.id, Math.max(0, sel - 1));
      }),
    list.length <= 1,
  );
  box.append(table, buttons, detail);
  el.append(box);
  renderDetail();
}

registerProps({
  id: 'electrical-light',
  type: 'object',
  order: 6,
  sections(app, ref) {
    const o = app.store.object(ref.id);
    const item = o && catalog.get(o.catalogId);
    if (!o || !item?.lights) return null;
    const lightSet = activeLightSet(app.store.data);
    const state = lightState(app.store.data, o, lightSet);
    const sources = fixtureSources(o, item);
    const total = sources.reduce((s, x) => s + x.lumens, 0);
    const out: PropSection[] = [
      {
        title: 'Light Sources',
        panel: 'Light Data',
        order: 6,
        fields: [{ kind: 'custom', render: (el) => sourcesEditor(app, o, el) }],
      },
      {
        title: 'Fixture',
        panel: 'Light Data',
        order: 7,
        fields: [
          {
            kind: 'checkbox',
            label: lightSet ? `Light(s) On in "${lightSet.name}"` : 'Light(s) On in 3D',
            value: state.on,
            set: (v) => app.store.commit((d) => setLightsOn(d, [o.id], v)),
          },
          {
            kind: 'number',
            label: 'Brightness',
            value: Math.round(state.brightness * 100),
            min: 0,
            max: 200,
            step: 5,
            unit: '%',
            set: (v) => app.store.commit((d) => setBrightness(d, [o.id], v)),
          },
          { kind: 'info', label: 'Total output', value: `${Math.round(total * state.brightness)} lm from ${sources.length} light source${sources.length === 1 ? '' : 's'}` },
          {
            kind: 'info',
            label: 'Mounted',
            value:
              o.catalogId === ID.addedLight
                ? `Added light, ${formatLength(o.elevation + o.height / 2)} above the floor`
                : item.mount === 'wall'
                  ? `On the wall, ${formatLength(o.elevation + o.height / 2)} to centre`
                  : item.mount === 'ceiling'
                    ? 'On the ceiling'
                    : 'Free-standing',
          },
          { kind: 'info', label: 'Note', value: app.view3d.interiorLights ? 'Interior lights are on in 3D (3D > Lighting).' : 'Turn on 3D > Lighting > Interior Lights to see it lit.' },
        ],
      },
    ];
    return out;
  },
});
