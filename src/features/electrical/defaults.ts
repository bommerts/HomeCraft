// Edit > Default Settings > Electrical [M p.691-692]:
//  - Electrical Defaults: the Default Library Objects each Electrical tool
//    places (with Library… to choose another object, Edit… for its light
//    output or switch behaviour, and a preview), Use Default Heights, the
//    Outlet, Switch, Above Base Cabinet (from the countertop) and On Cabinet
//    Side heights.
//  - Electrical Connection Defaults: Curvature Ratio (Spline), Line Style,
//    and whether connection labels show (Label).
// Double-clicking an Electrical tool opens Electrical Defaults; the
// Electrical Connection tool opens Electrical Connection Defaults.

import type { App } from '../../core/app';
import { itemThumbnail } from '../../core/catalog';
import { catalog, registerCommand, registerDefaultsSection, type CatalogItem, type Field } from '../../core/registry';
import { KELVIN_PRESETS, LUMEN_PRESETS } from './photometry';
import { elecMeta } from './items';
import { slotAccepts } from './tools';
import { ELECTRICAL_DEFAULTS, electricalSettings, type ElectricalSettings, type LibrarySlot } from './types';

/** Chief's list of Default Library Objects, in its order. */
export const SLOT_LABELS: [LibrarySlot, string][] = [
  ['outlet110', '110V Outlet'],
  ['outletGfci', 'GFCI Outlet'],
  ['outlet220', '220V Outlet'],
  ['outletFloor', 'Floor Outlet'],
  ['outletExterior', 'Exterior Outlet'],
  ['switch', 'Switch'],
  ['switchExterior', 'Exterior Switch'],
  ['lightCeiling', 'Ceiling Light'],
  ['lightWall', 'Wall Light'],
  ['lightExterior', 'Exterior Wall Light'],
  ['lightPath', 'Path Light'],
  ['lightSink', 'Sink Light'],
];

export function setElectricalDefault(app: App, patch: Partial<ElectricalSettings>): void {
  app.store.commit((d) => {
    d.settings.electrical = { ...electricalSettings(d.settings), ...patch };
  });
}

function setSlot(app: App, slot: LibrarySlot, id: string, props?: Record<string, unknown>): void {
  app.store.commit((d) => {
    const cur = electricalSettings(d.settings);
    const libraryProps = { ...cur.libraryProps };
    if (props) libraryProps[slot] = props;
    else if (cur.library[slot] !== id) delete libraryProps[slot];
    d.settings.electrical = { ...cur, library: { ...cur.library, [slot]: id }, libraryProps };
  });
}

/** The Default Library Objects slot a placed object would update with Set as Default. */
export function slotFor(_app: App, catalogId: string, exterior: boolean): LibrarySlot | null {
  const item = catalog.get(catalogId);
  if (!item) return null;
  const m = elecMeta(catalogId);
  if (m?.kind === 'switch') return exterior ? 'switchExterior' : 'switch';
  if (m?.kind === 'outlet' || m?.kind === 'jack') {
    if (item.mount === 'floor') return 'outletFloor';
    if (m.circuit) return 'outlet220';
    if (exterior) return 'outletExterior';
    return /gfci|gfi/.test(catalogId) ? 'outletGfci' : 'outlet110';
  }
  if (item.lights) {
    if (item.mount === 'wall') return exterior ? 'lightExterior' : 'lightWall';
    if (item.mount === 'ceiling') return 'lightCeiling';
    return 'lightPath';
  }
  return null;
}

/** Remember which list entry is selected while the dialog refreshes. */
const ui = { slot: 'outlet110' as LibrarySlot };

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function button(label: string, run: () => void, title?: string): HTMLButtonElement {
  const b = h('button', 'cdlg-btn elec-btn', label);
  b.type = 'button';
  if (title) b.title = title;
  b.addEventListener('click', run);
  return b;
}

/** The Default Library Objects list, the object's name and preview, Library… and Edit…. */
function libraryList(app: App, el: HTMLElement): void {
  const s = electricalSettings(app.store.data.settings);
  const wrap = h('div', 'elec-libdefs');
  const list = h('div', 'elec-libdefs-list');
  list.setAttribute('role', 'listbox');
  list.setAttribute('aria-label', 'Default Library Objects');
  list.tabIndex = 0;
  const side = h('div', 'elec-libdefs-side');
  const preview = h('div', 'elec-libdefs-preview');
  const name = h('div', 'elec-libdefs-name');
  const actions = h('div', 'elec-libdefs-actions');
  const show = (): void => {
    for (const row of list.children) row.classList.toggle('sel', (row as HTMLElement).dataset.slot === ui.slot);
    for (const row of list.children) row.setAttribute('aria-selected', String((row as HTMLElement).dataset.slot === ui.slot));
    const item = catalog.get(s.library[ui.slot]);
    preview.replaceChildren();
    if (item) {
      const img = h('img');
      img.src = itemThumbnail(item, 132);
      img.alt = item.name;
      preview.append(img);
    }
    name.textContent = item?.name ?? s.library[ui.slot];
    const edit = button('Edit…', () => void editDefault(app, ui.slot), 'Edit the settings new objects of this type get');
    edit.disabled = !item || !editable(item);
    actions.replaceChildren(button('Library…', () => void chooseFromLibrary(app, ui.slot), 'Choose another object from the library'), edit);
  };
  for (const [slot, label] of SLOT_LABELS) {
    const row = h('div', 'elec-libdefs-row');
    row.dataset.slot = slot;
    row.setAttribute('role', 'option');
    const t = h('span', 'elec-libdefs-tool', label);
    const v = h('span', 'elec-libdefs-obj', catalog.get(s.library[slot])?.name ?? s.library[slot]);
    row.append(t, v);
    row.addEventListener('click', () => {
      ui.slot = slot;
      show();
    });
    row.addEventListener('dblclick', () => void chooseFromLibrary(app, slot));
    list.append(row);
  }
  list.addEventListener('keydown', (e) => {
    const i = SLOT_LABELS.findIndex(([k]) => k === ui.slot);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const j = Math.max(0, Math.min(SLOT_LABELS.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
      ui.slot = SLOT_LABELS[j][0];
      show();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      void chooseFromLibrary(app, ui.slot);
    }
  });
  side.append(preview, name, actions);
  wrap.append(list, side);
  el.append(wrap);
  show();
}

function editable(item: CatalogItem): boolean {
  return !!item.lights || elecMeta(item.id)?.kind === 'switch';
}

/** Library…: pick another object for a slot from the compatible library items. */
export async function chooseFromLibrary(app: App, slot: LibrarySlot): Promise<void> {
  const s = electricalSettings(app.store.data.settings);
  const items = catalog
    .all()
    .filter((i) => slotAccepts(slot, i))
    .sort((a, b) => a.category.localeCompare(b.category) || a.name.localeCompare(b.name));
  let chosen = s.library[slot];
  const label = SLOT_LABELS.find(([k]) => k === slot)?.[1] ?? slot;
  const res = await app.ui.dialog({
    title: `Select Library Object: ${label}`,
    width: '560px',
    body: (el) => {
      const search = h('input', 'fld-input elec-lib-search');
      search.type = 'search';
      search.placeholder = 'Search';
      search.setAttribute('aria-label', 'Search the library');
      const grid = h('div', 'elec-lib-grid');
      grid.setAttribute('role', 'listbox');
      const render = (): void => {
        const q = search.value.trim().toLowerCase();
        grid.replaceChildren();
        for (const item of items) {
          if (q && !`${item.name} ${item.category} ${(item.keywords ?? []).join(' ')}`.toLowerCase().includes(q)) continue;
          const cell = h('button', 'elec-lib-cell');
          cell.type = 'button';
          cell.setAttribute('role', 'option');
          cell.setAttribute('aria-selected', String(item.id === chosen));
          if (item.id === chosen) cell.classList.add('sel');
          const img = h('img');
          img.src = itemThumbnail(item, 64);
          img.alt = '';
          cell.append(img, h('span', 'elec-lib-name', item.name), h('span', 'elec-lib-cat', item.category.split('/').pop() ?? ''));
          cell.addEventListener('click', () => {
            chosen = item.id;
            render();
          });
          cell.addEventListener('dblclick', () => {
            chosen = item.id;
            (el.closest('.modal')?.querySelector('[data-id="ok"], button.primary') as HTMLButtonElement | null)?.click();
          });
          grid.append(cell);
        }
        if (!grid.children.length) grid.append(h('p', 'muted', 'Nothing matches.'));
      };
      search.addEventListener('input', render);
      el.append(search, grid);
      render();
      setTimeout(() => search.focus(), 0);
    },
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (res !== 'ok' || !chosen) return;
  setSlot(app, slot, chosen);
}

/** Edit…: the settings new objects of a slot get (light output and colour, or a switch's automatic type). */
export async function editDefault(app: App, slot: LibrarySlot): Promise<void> {
  const s = electricalSettings(app.store.data.settings);
  const item = catalog.get(s.library[slot]);
  if (!item) return;
  const props: Record<string, unknown> = { ...(item.defaultProps ?? {}), ...(s.libraryProps[slot] ?? {}) };
  const fields = (): Field[] => {
    const out: Field[] = [{ kind: 'info', label: 'Object', value: item.name }];
    if (item.lights) {
      let rated = 0;
      try {
        rated = item.lights({ id: 'x', levelId: '', catalogId: item.id, x: 0, y: 0, rotation: 0, width: item.width, depth: item.depth, height: item.height, elevation: 0 }).reduce((a, l) => a + l.lumens, 0);
      } catch {
        rated = 800;
      }
      const lumens = Number.isFinite(Number(props.lumens)) ? Number(props.lumens) : rated;
      const kelvin = Number.isFinite(Number(props.kelvin)) ? Number(props.kelvin) : 2700;
      const lOpts = LUMEN_PRESETS.map((l) => ({ value: String(l.value), label: l.label }));
      if (!LUMEN_PRESETS.some((l) => l.value === lumens)) lOpts.unshift({ value: String(lumens), label: `Custom Lumens (${lumens} lm)` });
      const kOpts = KELVIN_PRESETS.map((k) => ({ value: String(k.value), label: k.label }));
      if (!KELVIN_PRESETS.some((k) => k.value === kelvin)) kOpts.unshift({ value: String(kelvin), label: `${kelvin} K` });
      out.push(
        { kind: 'select', label: 'Max Intensity', value: String(lumens), options: lOpts, set: (v) => (props.lumens = Number(v)) },
        { kind: 'number', label: 'Intensity', value: lumens, min: 0, max: 50000, step: 50, unit: 'lm', set: (v) => (props.lumens = v) },
        { kind: 'select', label: 'Color Temperature', value: String(kelvin), options: kOpts, set: (v) => (props.kelvin = Number(v)) },
      );
    }
    if (elecMeta(item.id)?.kind === 'switch') {
      out.push({ kind: 'checkbox', label: 'Automatically Change Switch Type When Wiring', value: props.autoType !== false, set: (v) => (props.autoType = v) });
    }
    return out;
  };
  const res = await app.ui.dialog({
    title: `${item.name} Defaults`,
    width: '460px',
    body: (el) => {
      const box = h('div', 'elec-edit-default');
      const render = (): void => {
        box.replaceChildren();
        app.ui.renderFields(
          box,
          fields().map((f) => ('set' in f ? { ...f, set: (v: never) => ((f.set as (x: never) => void)(v), render()) } : f) as Field),
        );
      };
      render();
      el.append(box);
    },
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (res !== 'ok') return;
  const keep: Record<string, unknown> = {};
  for (const k of ['lumens', 'kelvin', 'autoType']) if (props[k] !== undefined) keep[k] = props[k];
  setSlot(app, slot, item.id, keep);
}

registerDefaultsSection({
  id: 'electrical',
  title: 'Electrical',
  order: 60,
  keywords: ['outlet', 'switch', 'light', 'gfci', 'receptacle', 'default library objects', 'height'],
  fields: (app) => {
    const s = electricalSettings(app.store.data.settings);
    const set = (patch: Partial<ElectricalSettings>): void => setElectricalDefault(app, patch);
    return [
      { kind: 'custom', label: 'Default Library Objects', render: (el) => libraryList(app, el) },
      { kind: 'checkbox', label: 'Use Default Heights', value: s.useDefaultHeights, set: (v) => set({ useDefaultHeights: v }) },
      { kind: 'length', label: 'Outlet', value: s.outletHeight, min: 2, set: (v) => set({ outletHeight: v }) },
      { kind: 'length', label: 'Switch', value: s.switchHeight, min: 2, set: (v) => set({ switchHeight: v }) },
      { kind: 'length', label: 'Above Base Cabinet', value: s.aboveCabinet, min: 0, set: (v) => set({ aboveCabinet: v }) },
      { kind: 'length', label: 'On Cabinet Side', value: s.cabinetSide, min: 2, set: (v) => set({ cabinetSide: v }) },
      { kind: 'info', label: 'Heights', value: 'To the centre of the object: from the floor, the countertop (Above Base Cabinet) or the cabinet bottom (On Cabinet Side).' },
      { kind: 'length', label: 'Garage outlets (Auto Place)', value: s.garageHeight, min: 2, set: (v) => set({ garageHeight: v }) },
      { kind: 'checkbox', label: 'Auto Place Lights adds switches and wiring', value: s.autoSwitches, set: (v) => set({ autoSwitches: v }) },
      {
        kind: 'button',
        label: 'Reset Electrical Defaults',
        run: () =>
          set({
            useDefaultHeights: ELECTRICAL_DEFAULTS.useDefaultHeights,
            outletHeight: ELECTRICAL_DEFAULTS.outletHeight,
            switchHeight: ELECTRICAL_DEFAULTS.switchHeight,
            aboveCabinet: ELECTRICAL_DEFAULTS.aboveCabinet,
            cabinetSide: ELECTRICAL_DEFAULTS.cabinetSide,
            garageHeight: ELECTRICAL_DEFAULTS.garageHeight,
            autoSwitches: ELECTRICAL_DEFAULTS.autoSwitches,
            library: { ...ELECTRICAL_DEFAULTS.library },
            libraryProps: {},
          }),
      },
    ];
  },
});

registerDefaultsSection({
  id: 'electrical-connection',
  title: 'Electrical Connection Defaults',
  path: ['Electrical', 'Electrical Connection Defaults'],
  order: 61,
  keywords: ['wire', 'wiring', 'connection', 'spline', 'curvature', 'circuit'],
  fields: (app) => {
    const s = electricalSettings(app.store.data.settings);
    const set = (patch: Partial<ElectricalSettings>): void => setElectricalDefault(app, patch);
    return [
      { kind: 'number', label: 'Curvature Ratio', value: s.curvature, min: 0, max: 1, step: 0.05, set: (v) => set({ curvature: v }) },
      { kind: 'info', label: 'Spline', value: 'A lower ratio draws gentle curves, a higher one tight curves. Reset Curvature applies it to an edited connection.' },
      {
        kind: 'select',
        label: 'Line Style',
        value: s.lineStyle,
        options: [
          { value: 'dashed', label: 'Dashed' },
          { value: 'dotted', label: 'Dotted' },
          { value: 'solid', label: 'Solid' },
        ],
        set: (v) => set({ lineStyle: v as ElectricalSettings['lineStyle'] }),
      },
      { kind: 'color', label: 'Line Color', value: s.lineColor, set: (v) => set({ lineColor: v }) },
      { kind: 'checkbox', label: 'Show Labels', value: s.showLabels, set: (v) => set({ showLabels: v }) },
    ];
  },
});

registerCommand({
  id: 'electrical.defaults',
  label: 'Electrical Defaults…',
  menu: 'Edit/Default Settings',
  order: 90,
  icon: '<svg viewBox="0 0 16 16"><rect x="1.8" y="1.5" width="9" height="13" rx="1.5" fill="none" stroke="currentColor"/><path d="M4.6 4.4v2.2M8 4.4v2.2M4.6 9.4v2.2M8 9.4v2.2" stroke="currentColor"/><circle cx="12.2" cy="11.6" r="2.3" fill="none" stroke="currentColor" stroke-width="1.6" stroke-dasharray="1.2 .9"/><circle cx="12.2" cy="11.6" r=".9" fill="currentColor"/></svg>',
  description: 'Electrical Defaults (or, with the Electrical Connection tool active, Electrical Connection Defaults).',
  run: async (app) => {
    const id = app.tool === 'wire' ? 'electrical-connection' : 'electrical';
    // Loaded on demand: the Default Settings dialog is UI the feature doesn't need at start-up.
    const { openDefaultsSection } = await import('../../core/ui/defaults-dialog');
    openDefaultsSection(id, app);
  },
});
