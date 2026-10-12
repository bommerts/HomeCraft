// Default settings commands and panels:
//
//   File › Templates › Save Defaults as My Defaults   (ours; one set per unit system)
//   File › Import › Import Settings…                   (Chief [M p.114])
//   Edit › Reset to Defaults…                          (Chief [M p.118], reset.ts)
//   Default Settings › Plan › Reset Default Settings   (factory / My Defaults; undoable)
//   Default Settings › Dimension › Primary Format      (the plan's display units and accuracy)
//   Preferences › New Plans                            (U.S. / Metric units, a template for each, My Defaults)

import type { App } from '../../core/app';
import { clone, emptyPlan, migrate, type PlanData } from '../../core/model';
import type { Field } from '../../core/registry';
import { formatLength } from '../../core/units';
import { applyMetricDefaults, BLANK_TEMPLATE, builtinTemplate } from './builtins';
import { describeReset, resetToDefaults, type ResetOptions, type RoomInfo } from './reset';
import {
  defaultDisplay,
  FRACTION_OPTIONS,
  isMetricUnit,
  normalizeDisplay,
  planUnitsOf,
  UNIT_OPTIONS,
  unitDecimals,
  type PlanUnits,
  type UnitDisplay,
} from './plan-units';
import { choices, defaultTemplateId, el, errorText, fmtDate, library, newPlanUnits, setDefaultTemplate, TEMPLATE_FILTERS, tprefs, unitsLabel } from './state';
import {
  deepMerge,
  forgetMyDefaults,
  loadMyDefaults,
  mergeWallTypes,
  parseTemplateFile,
  saveMyDefaults,
  templateFileName,
  templateFileText,
  templateFromPlan,
  type SavedDefaults,
} from './storage';

const CORE_SETTING_KEYS = ['exteriorWallThickness', 'interiorWallThickness', 'ceilingHeight', 'floorThickness', 'door', 'window', 'northAngle', 'latitude', 'longitude', 'unitDisplay'];

/** Settings summary lines, in the given display units. */
function settingsLines(s: PlanData['settings']): string[] {
  const u = s.unitDisplay?.units;
  const L = (v: number): string => formatLength(v, u);
  return [
    `Walls: ${L(s.exteriorWallThickness)} exterior, ${L(s.interiorWallThickness)} interior`,
    `Floors: ${L(s.ceilingHeight)} ceilings, ${L(s.floorThickness)} floor structure`,
    `Doors: ${L(s.door.width)} × ${L(s.door.height)}`,
    `Windows: ${L(s.window.width)} × ${L(s.window.height)}, ${L(s.window.sill)} sill`,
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

// ---------------------------------------------------------------------------
// Save Defaults as My Defaults

export async function saveDefaults(app: App): Promise<void> {
  const d = app.store.data;
  const units = planUnitsOf(d);
  const sys = unitsLabel(units);
  const extra = Object.keys(d.settings).filter((k) => !CORE_SETTING_KEYS.includes(k)).length;
  const types = d.wallTypes?.length ?? 0;
  const also = ['location and north', extra ? `${extra} more feature setting${extra === 1 ? '' : 's'}` : '', types ? `${types} wall type${types === 1 ? '' : 's'}` : ''].filter(Boolean).join(', ');
  const old = loadMyDefaults(units);
  const r = await app.ui.dialog({
    title: 'Save Defaults as My Defaults',
    width: '500px',
    body: summaryBody(
      `This plan's default settings become My Defaults for ${sys} plans${old ? ` (replacing those saved ${fmtDate(old.saved)})` : ''}. New ${sys} plans start with them (Edit › Preferences › New Plans).`,
      [...settingsLines(d.settings), `Also: ${also}`],
    ),
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Save as My Defaults', primary: true },
    ],
  });
  if (r !== 'ok') return;
  try {
    saveMyDefaults(d);
  } catch (err) {
    app.ui.toast(errorText(err), 'error');
    return;
  }
  app.ui.toast(`Saved as My Defaults. New ${sys} plans will start with these settings.`, 'success');
}

// ---------------------------------------------------------------------------
// Import Settings…

export async function importDefaults(app: App): Promise<void> {
  const file = await app.files.open([
    { name: 'Open 3D House Designer plan', extensions: ['house'] },
    { name: 'JSON', extensions: ['json'] },
  ]);
  if (!file?.text) return;
  let src: PlanData;
  try {
    src = migrate(JSON.parse(file.text));
  } catch (err) {
    await app.ui.dialog({ title: "Couldn't read that plan", body: errorText(err) });
    return;
  }
  const here = planUnitsOf(app.store.data);
  const there = planUnitsOf(src);
  const types = src.wallTypes?.length ?? 0;
  const sets = src.layerSets.length;
  const pick = { settings: true, wallTypes: types > 0, layerSets: false };
  const r = await app.ui.dialog({
    title: 'Import Settings',
    width: '500px',
    body: summaryBody(
      `Import settings from "${file.name}" into this plan. Walls, doors and windows already drawn are not changed, and the import can be undone.` +
        (here !== there ? ` That plan uses ${unitsLabel(there)}; this plan keeps ${unitsLabel(here)} and its own dimension format.` : ''),
      settingsLines(src.settings),
    ),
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
      if (pick.settings) {
        const keep = d.settings.unitDisplay;
        d.settings = deepMerge(d.settings, src.settings);
        // The display format follows the plan's own units.
        if (here !== there) d.settings.unitDisplay = keep;
      }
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
  app.ui.toast(`Settings imported from "${file.name}".`, 'success');
}

// ---------------------------------------------------------------------------
// Edit › Reset to Defaults… (Chief's object reset)

interface ResetForm extends ResetOptions {
  scope: 'current' | 'all';
}

let lastReset: ResetForm = { scope: 'current', heights: false, roofDirectives: false, wallHeights: false, dimensionText: false };

export async function resetObjectsDialog(app: App): Promise<void> {
  const form: ResetForm = { ...lastReset };
  const level = app.store.level(app.levelId);
  const r = await app.ui.dialog({
    title: 'Reset to Defaults',
    width: '440px',
    body: (body) => {
      body.append(el('p', 'muted', 'Reset critical structural settings in this plan to their default values. The reset can be undone.'));
      const group = (title: string): HTMLElement => {
        const fs = el('fieldset', 'tpl-group');
        fs.append(el('legend', '', title));
        body.append(fs);
        return fs;
      };
      const scope = group('Reset Scope');
      for (const [value, label] of [
        ['current', `Current Floor${level ? ` (${level.name})` : ''}`],
        ['all', 'All Floors'],
      ] as const) {
        const l = el('label', 'fld-check');
        const rb = el('input');
        rb.type = 'radio';
        rb.name = 'tpl-reset-scope';
        rb.checked = form.scope === value;
        rb.addEventListener('change', () => rb.checked && (form.scope = value));
        l.append(rb, el('span', '', label));
        scope.append(l);
      }
      const what = group('Default');
      const item = (label: string, key: keyof ResetOptions | null, title?: string): void => {
        const l = el('label', `fld-check${key ? '' : ' disabled'}`);
        const cb = el('input');
        cb.type = 'checkbox';
        cb.disabled = !key;
        cb.checked = key ? form[key] : false;
        if (key) cb.addEventListener('change', () => (form[key] = cb.checked));
        l.append(cb, el('span', '', label));
        if (title) l.title = title;
        what.append(l);
      };
      item('Floor and/or Ceiling Heights', 'heights', 'Rooms follow their floor’s ceiling height again (Floor Defaults); walls raised or lowered with a room return too.');
      item('Roof Groups', null, 'Not used in this version.');
      item('Roof Directives in Walls', 'roofDirectives', 'Every wall’s Roof panel (gable, pitch, overhang…) goes back to the default.');
      item('Roof Gable Lines (Delete)', null, 'Not used in this version.');
      item('Wall Top Heights and Wall Bottom Heights', 'wallHeights', 'Walls return to their floor’s height (or the ceiling height of a room that sets its own).');
      item('Wall Auto Connections', null, 'Not used in this version.');
      item('Overridden Dimension Text (Entire Plan)', 'dimensionText', 'Dimensions show their measured values again.');
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'OK', primary: true },
    ],
  });
  if (r !== 'ok') return;
  lastReset = { ...form };
  if (!(form.heights || form.roofDirectives || form.wallHeights || form.dimensionText)) return;
  const levelIds = form.scope === 'all' ? app.store.data.levels.map((l) => l.id) : [app.levelId];
  // Rooms of every floor (a wall's default height also depends on rooms elsewhere on its floor).
  const rooms: RoomInfo[] = app.store.data.levels.flatMap((l) => app.store.rooms(l.id).map((rm) => ({ levelId: rm.levelId, wallIds: rm.wallIds, tagId: rm.tag?.id })));
  let counts = { rooms: 0, roofWalls: 0, walls: 0, dimensions: 0 };
  app.store.commit((d) => {
    counts = resetToDefaults(d, rooms, levelIds, form);
  });
  app.ui.refreshPanels();
  const what = describeReset(counts);
  app.ui.toast(what ? `Reset to defaults: ${what}.` : 'Nothing needed resetting.', what ? 'success' : 'info');
}

// ---------------------------------------------------------------------------
// Default Settings › Plan › Reset Default Settings

/** Factory defaults of a unit system: its blank template's settings after every feature's migration. */
export function factorySettings(units: PlanUnits): PlanData['settings'] {
  const plan = units === 'metric' ? applyMetricDefaults(emptyPlan()) : (builtinTemplate(BLANK_TEMPLATE.imperial)?.build() ?? emptyPlan());
  return migrate(plan).settings;
}

/** Reset the plan's default settings (factory or My Defaults); one undo step. */
export function resetSettings(app: App, to: 'factory' | 'mine'): boolean {
  const units = planUnitsOf(app.store.data);
  const mine: SavedDefaults | null = loadMyDefaults(units);
  if (to === 'mine' && !mine) return false;
  const factory = factorySettings(units);
  const next = to === 'mine' && mine ? deepMerge(factory, mine.settings) : factory;
  app.store.commit((d) => {
    d.settings = deepMerge(d.settings, next);
    if (to === 'mine' && mine?.wallTypes) mergeWallTypes(d, mine.wallTypes);
  });
  app.ui.refreshPanels();
  return true;
}

export function resetSettingsFields(app: App): Field[] {
  const units = planUnitsOf(app.store.data);
  const sys = unitsLabel(units);
  const mine = loadMyDefaults(units);
  return [
    {
      kind: 'custom',
      render: (host) => {
        host.append(
          el(
            'p',
            'muted tpl-note',
            `Put every Default Settings section of this plan (walls, floors, doors, windows, framing, roofs, stairs, site…) back to the values new ${sys} plans start with. Objects already drawn are not changed. Click Cancel to undo.`,
          ),
        );
      },
    },
    {
      kind: 'button',
      label: mine ? `Reset to My Defaults (saved ${fmtDate(mine.saved)})` : 'Reset to My Defaults (none saved)',
      run: () => {
        if (!resetSettings(app, 'mine')) app.ui.toast(`No My Defaults are saved for ${sys} plans (File › Templates › Save Defaults as My Defaults).`);
        else app.ui.toast('Default settings reset to My Defaults.', 'success');
      },
    },
    {
      kind: 'button',
      label: 'Reset to Factory Defaults…',
      danger: true,
      run: async () => {
        if (!(await app.ui.confirm(`Reset every default setting of this plan to the factory defaults for ${sys} plans?`, 'Reset'))) return;
        resetSettings(app, 'factory');
        app.ui.toast('Default settings reset to the factory defaults.', 'success');
      },
    },
  ];
}

// ---------------------------------------------------------------------------
// Default Settings › Dimension › Primary Format

export function primaryFormatFields(app: App): Field[] {
  const d = app.store.data;
  const units = planUnitsOf(d);
  const disp = normalizeDisplay(d.settings.unitDisplay, units);
  const set = (fn: (x: UnitDisplay) => void): void =>
    app.store.commit((dd) => {
      const cur = normalizeDisplay(dd.settings.unitDisplay, planUnitsOf(dd));
      fn(cur);
      dd.settings.unitDisplay = cur;
    });
  const metric = isMetricUnit(disp.units);
  const fields: Field[] = [
    { kind: 'info', label: 'Plan units', value: `${unitsLabel(units)} (set by the template; cannot be changed)` },
    {
      kind: 'select',
      label: 'Units',
      value: disp.units,
      options: UNIT_OPTIONS,
      set: (v) => set((x) => (x.units = v as UnitDisplay['units'])),
    },
  ];
  if (metric) {
    fields.push({
      kind: 'select',
      label: 'Decimal places',
      value: disp.decimals === null ? '' : String(disp.decimals),
      options: [{ value: '', label: `Default (${unitDecimals(disp.units)})` }, ...[0, 1, 2, 3].map((n) => ({ value: String(n), label: String(n) }))],
      set: (v) => set((x) => (x.decimals = v === '' ? null : Number(v))),
    });
  } else {
    fields.push({ kind: 'select', label: 'Smallest fraction', value: String(disp.fraction), options: FRACTION_OPTIONS, set: (v) => set((x) => (x.fraction = Number(v))) });
  }
  fields.push({ kind: 'info', label: 'Example', value: `${formatLength(150.5)}  ·  ${formatLength(4.5)}` });
  if (isMetricUnit(disp.units) !== (units === 'metric')) {
    fields.push({
      kind: 'custom',
      render: (host) =>
        host.append(el('p', 'muted tpl-note', `This ${unitsLabel(units)} plan shows ${metric ? 'metric' : 'U.S.'} lengths; its defaults stay ${units === 'metric' ? 'metric' : 'U.S.'} sizes.`)),
    });
  }
  if (JSON.stringify(disp) !== JSON.stringify(defaultDisplay(units))) {
    fields.push({
      kind: 'button',
      label: `Use the ${unitsLabel(units)} format (${units === 'metric' ? 'millimeters' : 'feet and inches, 1/8"'})`,
      run: () => set((x) => Object.assign(x, defaultDisplay(units))),
    });
  }
  return fields;
}

// ---------------------------------------------------------------------------
// Preferences › New Plans

async function browseTemplate(app: App, units: PlanUnits): Promise<void> {
  const file = await app.files.open(TEMPLATE_FILTERS);
  if (!file) return;
  const text = file.text ?? (file.data ? new TextDecoder().decode(file.data) : '');
  try {
    const t = parseTemplateFile(text, file.name);
    if (t.units !== units) {
      app.ui.toast(`"${file.name}" is a ${unitsLabel(t.units)} plan. Choose a ${unitsLabel(units)} template for ${unitsLabel(units)} plans.`, 'error');
      return;
    }
    // Same file again: replace the template imported from it before.
    const twin = library.all().find((x) => x.name === t.name && x.units === t.units);
    const tpl = { id: twin?.id ?? t.id, name: t.name, description: t.description, created: t.created, units: t.units, plan: t.plan };
    await library.put(tpl);
    setDefaultTemplate(app, units, tpl.id);
    app.ui.toast(`New ${unitsLabel(units)} plans now start from "${t.name}".`, 'success');
  } catch (err) {
    app.ui.toast(`That file can't be used as a template: ${errorText(err)}`, 'error');
  }
}

export function newPlansFields(app: App): Field[] {
  const current = newPlanUnits(app);
  return [
    {
      kind: 'custom',
      render: (host) => {
        const box = el('div', 'tpl-np');
        for (const units of ['imperial', 'metric'] as PlanUnits[]) {
          const radio = el('label', 'fld-check tpl-np-sys');
          const rb = el('input');
          rb.type = 'radio';
          rb.name = 'tpl-np-units';
          rb.checked = current === units;
          rb.addEventListener('change', () => rb.checked && app.prefs.set('newPlanUnits', units));
          radio.append(rb, el('span', '', unitsLabel(units)));
          const row = el('div', `tpl-np-row${current === units ? '' : ' off'}`);
          const sel = el('select', 'fld-input');
          sel.setAttribute('aria-label', `Plan template for ${unitsLabel(units)}`);
          const id = defaultTemplateId(app, units);
          for (const c of choices(units)) {
            const o = el('option', '', c.user ? `${c.name} (my template)` : c.name);
            o.value = c.id;
            o.selected = c.id === id;
            sel.append(o);
          }
          sel.addEventListener('change', () => setDefaultTemplate(app, units, sel.value));
          const browse = el('button', 'tpl-np-browse', 'Browse…');
          browse.type = 'button';
          browse.title = 'Use a template or plan file (.house) as the template for new plans';
          browse.addEventListener('click', () => void browseTemplate(app, units));
          row.append(el('span', 'fld-label', 'Plan Template'), sel, browse);
          box.append(radio, row);
        }
        box.append(
          el(
            'p',
            'muted tpl-note',
            'A new plan keeps the units of the template it is created from; they cannot be changed later. File › Templates › New Plan From Template… creates a plan of either kind without changing this preference. How lengths are shown in a plan is set in Default Settings › Dimension › Primary Format.',
          ),
        );
        host.append(box);
      },
    },
  ];
}

export function myDefaultsFields(app: App): Field[] {
  const units = newPlanUnits(app);
  const sys = unitsLabel(units);
  const mine = loadMyDefaults(units);
  const fields: Field[] = [
    {
      kind: 'checkbox',
      label: mine ? `Start new ${sys} plans with My Defaults (saved ${fmtDate(mine.saved)})` : `Start new ${sys} plans with My Defaults (none saved)`,
      value: !!mine && tprefs(app).useMyDefaults,
      set: (v) => app.prefs.set('templates', { ...tprefs(app), useMyDefaults: v }),
    },
  ];
  if (!mine) {
    fields.push({
      kind: 'custom',
      render: (host) => host.append(el('p', 'muted tpl-note', `Save them from a ${sys} plan with File › Templates › Save Defaults as My Defaults, or import a file exported on another computer.`)),
    });
  }
  fields.push({ kind: 'button', label: 'Import My Defaults…', run: () => void importMyDefaults(app) });
  if (mine) {
    fields.push(
      { kind: 'button', label: 'Export My Defaults…', run: () => void exportMyDefaults(app, units, mine) },
      {
        kind: 'button',
        label: `Forget My Defaults for ${sys} Plans…`,
        danger: true,
        run: async () => {
          if (!(await app.ui.confirm(`Forget My Defaults for ${sys} plans? New plans will start with the template's defaults.`, 'Forget'))) return;
          forgetMyDefaults(units);
          app.ui.toast('My Defaults forgotten.');
          touchPrefs(app);
        },
      },
    );
  }
  return fields;
}

async function exportMyDefaults(app: App, units: PlanUnits, mine: SavedDefaults): Promise<void> {
  const plan = emptyPlan();
  plan.settings = clone(mine.settings);
  if (mine.wallTypes) plan.wallTypes = clone(mine.wallTypes);
  plan.units = units;
  const name = `My Defaults (${unitsLabel(units)})`;
  const text = templateFileText({ name, description: `Saved ${fmtDate(mine.saved)}`, units, created: mine.saved, plan: templateFromPlan(plan, false) }, 'defaults');
  try {
    const saved = await app.files.save(templateFileName(name), text, [TEMPLATE_FILTERS[0]]);
    if (saved) app.ui.toast('My Defaults exported.', 'success');
  } catch (err) {
    app.ui.toast(`My Defaults could not be exported: ${errorText(err)}`, 'error');
  }
}

async function importMyDefaults(app: App): Promise<void> {
  const file = await app.files.open(TEMPLATE_FILTERS);
  if (!file) return;
  const text = file.text ?? (file.data ? new TextDecoder().decode(file.data) : '');
  try {
    const t = parseTemplateFile(text, file.name);
    const plan = migrate(t.plan);
    const sys = unitsLabel(t.units);
    const old = loadMyDefaults(t.units);
    if (old && !(await app.ui.confirm(`Replace My Defaults for ${sys} plans (saved ${fmtDate(old.saved)}) with the settings in "${file.name}"?`, 'Replace'))) return;
    saveMyDefaults(plan);
    app.ui.toast(`My Defaults for ${sys} plans imported from "${file.name}".`, 'success');
    touchPrefs(app);
  } catch (err) {
    app.ui.toast(`Couldn't import My Defaults: ${errorText(err)}`, 'error');
  }
}

/** Redraw an open Preferences dialog after My Defaults changed (they are not a preference themselves). */
function touchPrefs(app: App): void {
  app.prefs.set('myDefaultsChanged', Date.now());
}
