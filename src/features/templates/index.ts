// Plan templates and saved default settings (Chief Architect's "templates"
// and "Saved Defaults"):
//
//   File › New Plan              a new plan from the default template (Preferences › New Plans)
//   File › New from Template…    pick a built-in or saved template (cards with outline previews)
//   File › Save as Template…     store the current plan (or just its defaults) as a template
//   Edit › Save Defaults as My Defaults / Import Defaults from Plan… / Reset Defaults…
//
// New plans start with My Defaults (plan.settings incl. every feature's
// settings, and wall types) unless that is turned off.

import './templates.css';
import type { App } from '../../core/app';
import { IMPERIAL_GRID, METRIC_GRID } from '../../core/commands';
import { clone, emptyPlan, migrate, type PlanData } from '../../core/model';
import { registerCommand, registerFeature, registerPrefsSection } from '../../core/registry';
import { formatArea, formatLength, isMetric } from '../../core/units';
import { BUILTIN_TEMPLATES, type TemplateUnits } from './builtins';
import {
  applyDefaults,
  deepMerge,
  forgetMyDefaults,
  loadMyDefaults,
  loadUserTemplates,
  mergeWallTypes,
  newTemplateId,
  planFromTemplate,
  saveMyDefaults,
  saveUserTemplates,
  templateFromPlan,
  type SavedDefaults,
  type UserTemplate,
} from './storage';
import { planStats, planThumbnail } from './thumbnail';

export { BUILTIN_TEMPLATES, builtinTemplate } from './builtins';

interface TemplatePrefs {
  /** Start new plans with My Defaults (when saved). */
  useMyDefaults: boolean;
}

function tprefs(app: App): TemplatePrefs {
  return { useMyDefaults: true, ...((app.prefs.get('templates') ?? {}) as Partial<TemplatePrefs>) };
}

/** A template choice: built-in or the user's. */
interface Choice {
  id: string;
  name: string;
  description: string;
  units: TemplateUnits;
  offerUnits: boolean;
  user?: UserTemplate;
  plan(): PlanData;
}

function choices(): Choice[] {
  return [
    ...BUILTIN_TEMPLATES.map((t) => ({ id: t.id, name: t.name, description: t.description, units: t.units, offerUnits: !!t.offerUnits, plan: () => t.build() })),
    ...loadUserTemplates().map((u) => ({ id: u.id, name: u.name, description: u.description, units: u.units, offerUnits: false, user: u, plan: () => planFromTemplate(u) })),
  ];
}

function choiceById(id: string): Choice | undefined {
  return choices().find((c) => c.id === id);
}

const defaultTemplateId = (app: App): string => String(app.prefs.get('defaultTemplate') || 'blank');

const fmtDate = (iso: string): string => {
  const t = Date.parse(iso);
  return Number.isFinite(t) ? new Date(t).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : '';
};

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

// ---------------------------------------------------------------------------
// Creating plans

/** Offer to switch the display units to the template's system. */
async function offerUnits(app: App, units: TemplateUnits): Promise<void> {
  const cur = app.prefs.get('units');
  if (units === 'metric' && !isMetric(cur)) {
    if (!(await app.ui.confirm('This template uses metric defaults. Show lengths in millimetres? (You can change this in Edit › Preferences.)', 'Use millimetres'))) return;
    if (Math.abs(Number(app.prefs.get('grid')) - IMPERIAL_GRID) < 1e-6) app.prefs.set('grid', METRIC_GRID);
    app.prefs.set('units', 'mm');
  } else if (units === 'imperial' && isMetric(cur)) {
    if (!(await app.ui.confirm('This template uses U.S. defaults. Show lengths in feet and inches? (You can change this in Edit › Preferences.)', 'Use feet and inches'))) return;
    if (Math.abs(Number(app.prefs.get('grid')) - METRIC_GRID) < 1e-6) app.prefs.set('grid', IMPERIAL_GRID);
    app.prefs.set('units', 'ft-in');
  }
}

async function createFrom(app: App, c: Choice, useMine: boolean): Promise<boolean> {
  const plan = c.plan();
  const mine = useMine ? loadMyDefaults() : null;
  if (mine) applyDefaults(plan, mine);
  const ok = await app.loadPlan(plan);
  if (!ok) return false;
  if (c.offerUnits) await offerUnits(app, c.units);
  return true;
}

/** File › New Plan: the default template (falls back to Blank). */
async function newPlan(app: App): Promise<void> {
  const c = choiceById(defaultTemplateId(app)) ?? choiceById('blank')!;
  await createFrom(app, { ...c, offerUnits: false }, tprefs(app).useMyDefaults);
}

// ---------------------------------------------------------------------------
// New from Template…

interface PickerState {
  selected: string;
  useMine: boolean;
  makeDefault: boolean;
  /** User template being renamed inline. */
  editing: string | null;
  /** User template whose Delete button asks for a second click. */
  confirmDelete: string | null;
}

async function newFromTemplate(app: App): Promise<void> {
  const mine = loadMyDefaults();
  const state: PickerState = {
    selected: defaultTemplateId(app),
    useMine: !!mine && tprefs(app).useMyDefaults,
    makeDefault: false,
    editing: null,
    confirmDelete: null,
  };
  if (!choiceById(state.selected)) state.selected = 'blank';
  let guard: ((e: KeyboardEvent) => void) | null = null;
  const r = await app.ui.dialog({
    title: 'New Plan from Template',
    width: '760px',
    body: (body) => {
      const host = el('div', 'tpl-picker');
      body.append(host);
      const pressCreate = (): void => body.closest('.modal')?.querySelector<HTMLButtonElement>('.modal-buttons button.primary')?.click();
      const refresh = (): void => {
        host.replaceChildren();
        const all = choices();
        if (!all.some((c) => c.id === state.selected)) state.selected = 'blank';
        const section = (title: string, list: Choice[]): void => {
          if (!list.length) return;
          host.append(el('div', 'tpl-section', title));
          const grid = el('div', 'tpl-grid');
          grid.setAttribute('role', 'listbox');
          for (const c of list) grid.append(card(app, c, state, refresh, pressCreate));
          host.append(grid);
        };
        section('Built-in templates', all.filter((c) => !c.user));
        section('My templates', all.filter((c) => c.user));
        const opts = el('div', 'tpl-options');
        const check = (label: string, value: boolean, disabled: boolean, set: (v: boolean) => void): void => {
          const l = el('label', `fld-check${disabled ? ' disabled' : ''}`);
          const cb = el('input');
          cb.type = 'checkbox';
          cb.checked = value;
          cb.disabled = disabled;
          cb.addEventListener('change', () => set(cb.checked));
          l.append(cb, el('span', '', label));
          opts.append(l);
        };
        check(
          mine ? `Start with My Defaults (saved ${fmtDate(mine.saved)})` : 'Start with My Defaults (none saved yet: Edit › Save Defaults as My Defaults)',
          state.useMine && !!mine,
          !mine,
          (v) => (state.useMine = v),
        );
        const isDefault = defaultTemplateId(app) === state.selected;
        check(isDefault ? 'File › New Plan uses this template' : 'Use this template for File › New Plan', isDefault || state.makeDefault, isDefault, (v) => (state.makeDefault = v));
        host.append(opts);
        host.querySelector<HTMLTextAreaElement>('.tpl-edit textarea')?.focus();
      };
      // Enter/Escape inside an inline rename must not reach the dialog: this
      // listener is added before the dialog's own key handler, so it runs first.
      guard = (e: KeyboardEvent): void => {
        const t = e.target as HTMLElement | null;
        const edit = t?.closest?.('.tpl-edit');
        if (!edit || (e.key !== 'Enter' && e.key !== 'Escape')) return;
        e.stopImmediatePropagation();
        e.preventDefault();
        edit.dispatchEvent(new CustomEvent(e.key === 'Enter' ? 'tpl-save' : 'tpl-cancel'));
      };
      window.addEventListener('keydown', guard, true);
      refresh();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Create Plan', primary: true },
    ],
  });
  if (guard) window.removeEventListener('keydown', guard, true);
  if (r !== 'ok') return;
  const c = choiceById(state.selected);
  if (!c) return;
  if (state.makeDefault) app.prefs.set('defaultTemplate', c.id);
  await createFrom(app, c, state.useMine && !!mine);
}

const visualCache = new Map<string, { svg: string; meta: string }>();

function cardVisual(c: Choice): { svg: string; meta: string } {
  const key = c.user ? `${c.id}:${c.user.created}` : c.id;
  let v = visualCache.get(key);
  if (!v) {
    let svg = '';
    let meta = '';
    try {
      const plan = c.plan();
      svg = planThumbnail(plan, 168, 104, c.units === 'metric' ? 'Metric' : 'Imperial');
      const st = planStats(plan);
      const parts = [`${st.floors} ${st.floors === 1 ? 'floor' : 'floors'}`];
      if (st.area > 0) parts.push(formatArea(st.area));
      else {
        // Blank templates: their wall and ceiling defaults, in the template's own unit system.
        const u = c.units === 'metric' ? 'mm' : 'ft-in';
        parts.push(`${formatLength(plan.settings.exteriorWallThickness, u)} walls`, `${formatLength(plan.settings.ceilingHeight, u)} ceilings`);
      }
      meta = parts.join(' · ');
    } catch (err) {
      console.error(err);
      meta = 'Preview unavailable';
    }
    v = { svg, meta };
    visualCache.set(key, v);
  }
  return v;
}

function smallButton(label: string, cls: string, run: () => void): HTMLButtonElement {
  const b = el('button', `tpl-act ${cls}`.trim(), label);
  b.type = 'button';
  b.addEventListener('click', (e) => {
    e.stopPropagation();
    run();
  });
  b.addEventListener('dblclick', (e) => e.stopPropagation());
  return b;
}

function card(app: App, c: Choice, state: PickerState, refresh: () => void, create: () => void): HTMLElement {
  const selected = state.selected === c.id;
  const b = el('div', `tpl-card${selected ? ' selected' : ''}`);
  b.tabIndex = 0;
  b.setAttribute('role', 'option');
  b.setAttribute('aria-selected', String(selected));
  const { svg, meta } = cardVisual(c);
  const thumb = el('div', 'tpl-thumb');
  thumb.innerHTML = svg;
  const badges = el('div', 'tpl-badges');
  badges.append(el('span', `tpl-badge ${c.units}`, c.units === 'metric' ? 'Metric' : 'Imperial'));
  if (defaultTemplateId(app) === c.id) badges.append(el('span', 'tpl-badge default', 'Default'));
  thumb.append(badges);
  const info = el('div', 'tpl-info');
  b.append(thumb, info);
  const select = (): void => {
    if (state.selected === c.id) return;
    state.selected = c.id;
    state.confirmDelete = null;
    refresh();
  };

  if (c.user && state.editing === c.id) {
    // Inline rename (Enter saves, Escape cancels).
    const edit = el('div', 'tpl-edit');
    const name = el('textarea', 'fld-input tpl-edit-name');
    name.rows = 1;
    name.value = c.name;
    const desc = el('textarea', 'fld-input tpl-edit-desc');
    desc.rows = 2;
    desc.placeholder = 'Description';
    desc.value = c.description;
    const save = (): void => {
      const n = name.value.replace(/\s+/g, ' ').trim();
      if (n) {
        updateUserTemplate(app, c.id, (t) => {
          t.name = n;
          t.description = desc.value.trim();
        });
      }
      state.editing = null;
      refresh();
    };
    const cancel = (): void => {
      state.editing = null;
      refresh();
    };
    edit.addEventListener('tpl-save', save);
    edit.addEventListener('tpl-cancel', cancel);
    const row = el('div', 'tpl-actions');
    row.append(smallButton('Save', 'primary', save), smallButton('Cancel', '', cancel));
    edit.append(name, desc, row);
    edit.addEventListener('click', (e) => e.stopPropagation());
    edit.addEventListener('dblclick', (e) => e.stopPropagation());
    info.append(edit);
  } else {
    info.append(el('div', 'tpl-name', c.name), el('div', 'tpl-desc', c.description || (c.user ? `Saved ${fmtDate(c.user.created)}` : '')), el('div', 'tpl-meta', meta));
    if (c.user) {
      const actions = el('div', 'tpl-actions');
      actions.append(
        smallButton('Rename', '', () => {
          state.editing = c.id;
          state.confirmDelete = null;
          refresh();
        }),
      );
      const confirming = state.confirmDelete === c.id;
      actions.append(
        smallButton(confirming ? 'Click again to delete' : 'Delete', confirming ? 'danger confirm' : 'danger', () => {
          if (!confirming) {
            state.confirmDelete = c.id;
            refresh();
            return;
          }
          try {
            saveUserTemplates(loadUserTemplates().filter((t) => t.id !== c.id));
          } catch (err) {
            app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
          }
          if (app.prefs.get('defaultTemplate') === c.id) app.prefs.set('defaultTemplate', 'blank');
          state.confirmDelete = null;
          app.ui.toast(`Template "${c.name}" deleted.`);
          refresh();
        }),
      );
      info.append(actions);
    }
  }
  b.addEventListener('click', select);
  b.addEventListener('dblclick', () => {
    select();
    create();
  });
  b.addEventListener('keydown', (e) => {
    if (e.target === b && e.key === ' ') {
      e.preventDefault();
      select();
    }
  });
  return b;
}

function updateUserTemplate(app: App, id: string, fn: (t: UserTemplate) => void): void {
  const list = loadUserTemplates();
  const t = list.find((x) => x.id === id);
  if (!t) return;
  fn(t);
  try {
    saveUserTemplates(list);
  } catch (err) {
    app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
  }
}

// ---------------------------------------------------------------------------
// Save as Template…

function currentName(): string {
  const n = document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim();
  return n && n !== 'Untitled' ? n : '';
}

async function saveAsTemplate(app: App): Promise<void> {
  const form = { name: currentName() || 'My Template', description: '', keepDrawing: false, makeDefault: false };
  const hasDrawing = app.store.data.walls.length > 0 || app.store.data.objects.length > 0;
  const r = await app.ui.dialog({
    title: 'Save as Template',
    width: '480px',
    body: (body) => {
      body.append(
        el(
          'p',
          'muted',
          'A template is the starting point for new plans: its default settings (every Default Settings section), wall types and layer sets, and the drawing if you keep it. Templates are saved for your user on this computer.',
        ),
      );
    },
    sections: [
      {
        title: 'Template',
        fields: [
          { kind: 'text', label: 'Name', value: form.name, set: (v) => (form.name = v) },
          { kind: 'text', label: 'Description', value: form.description, set: (v) => (form.description = v) },
          ...(hasDrawing
            ? [{ kind: 'checkbox' as const, label: 'Keep the drawing (walls, rooms, doors, windows, objects…)', value: form.keepDrawing, set: (v: boolean) => (form.keepDrawing = v) }]
            : []),
          { kind: 'checkbox', label: 'Use it for File › New Plan', value: form.makeDefault, set: (v) => (form.makeDefault = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Save Template', primary: true },
    ],
  });
  if (r !== 'ok') return;
  const name = form.name.replace(/\s+/g, ' ').trim() || 'My Template';
  const list = loadUserTemplates();
  const existing = list.find((t) => t.name.toLowerCase() === name.toLowerCase());
  if (existing && !(await app.ui.confirm(`A template named "${existing.name}" already exists. Replace it?`, 'Replace'))) return;
  const t: UserTemplate = {
    id: existing?.id ?? newTemplateId(),
    name,
    description: form.description.trim(),
    created: new Date().toISOString(),
    units: isMetric(app.prefs.get('units')) ? 'metric' : 'imperial',
    plan: templateFromPlan(app.store.data, form.keepDrawing),
  };
  const next = existing ? list.map((x) => (x.id === existing.id ? t : x)) : [...list, t];
  try {
    saveUserTemplates(next);
  } catch (err) {
    console.error(err);
    app.ui.toast(
      form.keepDrawing && app.store.data.textures.length
        ? 'Not enough storage for this template (imported textures are large). Try without keeping the drawing.'
        : `The template could not be saved: ${err instanceof Error ? err.message : String(err)}`,
      'error',
    );
    return;
  }
  if (form.makeDefault) app.prefs.set('defaultTemplate', t.id);
  app.ui.toast(`Template "${name}" saved${form.makeDefault ? ' and used for new plans' : ''}. Find it in File › New from Template.`, 'success');
}

// ---------------------------------------------------------------------------
// Saved defaults

const CORE_SETTING_KEYS = ['exteriorWallThickness', 'interiorWallThickness', 'ceilingHeight', 'floorThickness', 'door', 'window', 'northAngle', 'latitude', 'longitude'];

function settingsLines(s: PlanData['settings']): string[] {
  return [
    `Walls: ${formatLength(s.exteriorWallThickness)} exterior, ${formatLength(s.interiorWallThickness)} interior`,
    `Floors: ${formatLength(s.ceilingHeight)} ceilings, ${formatLength(s.floorThickness)} floor structure`,
    `Doors: ${formatLength(s.door.width)} × ${formatLength(s.door.height)}`,
    `Windows: ${formatLength(s.window.width)} × ${formatLength(s.window.height)}, ${formatLength(s.window.sill)} sill`,
  ];
}

function summaryBody(intro: string, lines: string[]): (body: HTMLElement) => void {
  return (body) => {
    body.append(el('p', 'muted', intro));
    const box = el('div', 'tpl-summary');
    for (const line of lines) box.append(el('div', '', line));
    body.append(box);
  };
}

async function saveDefaults(app: App): Promise<void> {
  const d = app.store.data;
  const extra = Object.keys(d.settings).filter((k) => !CORE_SETTING_KEYS.includes(k)).length;
  const types = d.wallTypes?.length ?? 0;
  const also = ['location and north', extra ? `${extra} more feature setting${extra === 1 ? '' : 's'}` : '', types ? `${types} wall type${types === 1 ? '' : 's'}` : ''].filter(Boolean).join(', ');
  const r = await app.ui.dialog({
    title: 'Save Defaults as My Defaults',
    width: '480px',
    body: summaryBody("This plan's default settings become My Defaults. New plans start with them (see Edit › Preferences › New Plans).", [...settingsLines(d.settings), `Also: ${also}`]),
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Save as My Defaults', primary: true },
    ],
  });
  if (r !== 'ok') return;
  try {
    saveMyDefaults(d);
  } catch (err) {
    app.ui.toast(err instanceof Error ? err.message : String(err), 'error');
    return;
  }
  app.ui.toast('Saved as My Defaults. New plans will start with these settings.', 'success');
}

async function importDefaults(app: App): Promise<void> {
  const file = await app.files.open([
    { name: 'Open 3D House Designer plan', extensions: ['house'] },
    { name: 'JSON', extensions: ['json'] },
  ]);
  if (!file?.text) return;
  let src: PlanData;
  try {
    src = migrate(JSON.parse(file.text));
  } catch (err) {
    await app.ui.dialog({ title: "Couldn't read that plan", body: err instanceof Error ? err.message : String(err) });
    return;
  }
  const types = src.wallTypes?.length ?? 0;
  const sets = src.layerSets.length;
  const pick = { settings: true, wallTypes: types > 0, layerSets: false };
  const r = await app.ui.dialog({
    title: 'Import Defaults from Plan',
    width: '480px',
    body: summaryBody(`Import settings from "${file.name}" into this plan. Walls, doors and windows already drawn are not changed, and the import can be undone.`, settingsLines(src.settings)),
    sections: [
      {
        title: 'Import',
        fields: [
          { kind: 'checkbox', label: 'Default settings (all sections)', value: pick.settings, set: (v) => (pick.settings = v) },
          ...(types ? [{ kind: 'checkbox' as const, label: `Wall types (${types}; same names are replaced)`, value: pick.wallTypes, set: (v: boolean) => (pick.wallTypes = v) }] : []),
          { kind: 'checkbox', label: `Layer sets (${sets}; same names are replaced)`, value: pick.layerSets, set: (v) => (pick.layerSets = v) },
        ],
      },
    ],
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Import', primary: true },
    ],
  });
  if (r !== 'ok' || !(pick.settings || pick.wallTypes || pick.layerSets)) return;
  if (pick.settings || pick.wallTypes) {
    app.store.commit((d) => {
      if (pick.settings) d.settings = deepMerge(d.settings, src.settings);
      if (pick.wallTypes && src.wallTypes) {
        // Same name -> same type (keep this plan's id so walls using it follow).
        const incoming = src.wallTypes.map((t) => {
          const twin = d.wallTypes?.find((x) => x.name.toLowerCase() === t.name.toLowerCase());
          return twin ? { ...clone(t), id: twin.id } : clone(t);
        });
        mergeWallTypes(d, incoming);
      }
    });
  }
  if (pick.layerSets) {
    app.store.mutateWithoutHistory((d) => {
      for (const s of src.layerSets) {
        const twin = d.layerSets.find((x) => x.name.toLowerCase() === s.name.toLowerCase());
        if (twin) twin.overrides = clone(s.overrides);
        else d.layerSets.push({ ...clone(s), id: d.layerSets.some((x) => x.id === s.id) ? `${s.id}-${Date.now().toString(36)}` : s.id });
      }
    });
  }
  app.ui.refreshPanels();
  app.ui.toast(`Defaults imported from "${file.name}".`, 'success');
}

/** Factory defaults: an empty plan's settings after every feature's migration. */
function factorySettings(): PlanData['settings'] {
  return migrate(emptyPlan()).settings;
}

async function resetDefaults(app: App): Promise<void> {
  const mine: SavedDefaults | null = loadMyDefaults();
  const r = await app.ui.dialog({
    title: 'Reset Default Settings',
    width: '520px',
    body: (body) => {
      body.append(
        el(
          'p',
          '',
          "Reset this plan's default settings: wall thicknesses, ceiling and floor heights, door and window sizes, location and every other Default Settings section. Walls, doors and windows already drawn are not changed, and the reset can be undone.",
        ),
      );
      body.append(el('p', 'muted', mine ? `My Defaults were saved ${fmtDate(mine.saved)}.` : 'No My Defaults are saved (Edit › Save Defaults as My Defaults).'));
    },
    buttons: [
      ...(mine ? [{ id: 'forget', label: 'Forget My Defaults', danger: true }] : []),
      { id: 'cancel', label: 'Cancel' },
      ...(mine ? [{ id: 'mine', label: 'Reset to My Defaults' }] : []),
      { id: 'factory', label: 'Reset to Factory Defaults', primary: true },
    ],
  });
  if (r === 'forget') {
    if (!(await app.ui.confirm('Forget My Defaults? New plans will start with the template defaults.', 'Forget'))) return;
    forgetMyDefaults();
    app.ui.toast('My Defaults forgotten.');
    return;
  }
  if (r !== 'factory' && r !== 'mine') return;
  const factory = factorySettings();
  const next = r === 'mine' && mine ? deepMerge(factory, mine.settings) : factory;
  app.store.commit((d) => {
    d.settings = deepMerge(d.settings, next);
  });
  app.ui.refreshPanels();
  app.ui.toast(r === 'mine' ? 'Default settings reset to My Defaults.' : 'Default settings reset to the factory defaults.', 'success');
}

// ---------------------------------------------------------------------------
// Registration

registerCommand({ id: 'templates.new', label: 'New from Template…', menu: 'File', order: 11, run: (app) => newFromTemplate(app) });
registerCommand({ id: 'templates.save', label: 'Save as Template…', menu: 'File', order: 41, run: (app) => saveAsTemplate(app) });
registerCommand({ id: 'templates.saveDefaults', label: 'Save Defaults as My Defaults', menu: 'Edit', order: 92, run: (app) => saveDefaults(app) });
registerCommand({ id: 'templates.importDefaults', label: 'Import Defaults from Plan…', menu: 'Edit', order: 93, run: (app) => importDefaults(app) });
registerCommand({ id: 'templates.resetDefaults', label: 'Reset Defaults…', menu: 'Edit', order: 94, run: (app) => resetDefaults(app) });

registerPrefsSection({
  id: 'templates',
  title: 'New Plans',
  order: 5,
  fields: (app) => {
    const mine = loadMyDefaults();
    const current = defaultTemplateId(app);
    const options = choices().map((c) => ({ value: c.id, label: c.user ? `${c.name} (mine)` : c.name }));
    if (!options.some((o) => o.value === current)) options.unshift({ value: current, label: 'Blank (Imperial)' });
    return [
      { kind: 'select', label: 'File › New uses', value: current, options, set: (v) => app.prefs.set('defaultTemplate', v) },
      {
        kind: 'checkbox',
        label: mine ? `Start new plans with My Defaults (saved ${fmtDate(mine.saved)})` : 'Start new plans with My Defaults (none saved yet)',
        value: tprefs(app).useMyDefaults,
        set: (v) => app.prefs.set('templates', { ...tprefs(app), useMyDefaults: v }),
      },
    ];
  },
});

registerFeature({
  id: 'templates',
  init() {
    // File › New Plan uses the default template (replaces the core command, registered before features load).
    registerCommand({ id: 'file.new', label: 'New Plan', menu: 'File', order: 10, key: 'Ctrl+N', run: (app) => newPlan(app) });
  },
});
