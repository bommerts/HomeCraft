// File › Templates › New Plan From Template… (template cards with plan
// previews; the user's templates can be renamed, exported to a file or
// deleted, and template files imported) and File › Templates › Save as
// Template… (Chief Architect [M p.110–113]).

import type { App } from '../../core/app';
import { formatArea, formatLength } from '../../core/units';
import { BLANK_TEMPLATE } from './builtins';
import { defaultDisplay, planUnitsOf } from './plan-units';
import {
  choiceById,
  choices,
  createFrom,
  defaultTemplateId,
  el,
  errorText,
  fmtDate,
  isDefaultTemplate,
  library,
  setDefaultTemplate,
  TEMPLATE_FILTERS,
  tprefs,
  unitsLabel,
  type Choice,
} from './state';
import { loadMyDefaults, newTemplateId, parseTemplateFile, templateFileName, templateFileText, templateFromPlan, type UserTemplate } from './storage';
import { planStats, planThumbnail } from './thumbnail';

interface PickerState {
  selected: string;
  /** Start with My Defaults (for the selected template's units). */
  useMine: boolean;
  /** Make the selected template File › New Plan's template for its units. */
  makeDefault: boolean;
  /** User template being renamed inline. */
  editing: string | null;
  /** User template whose Delete button asks for a second click. */
  confirmDelete: string | null;
}

export async function newFromTemplate(app: App): Promise<void> {
  await library.ready();
  const state: PickerState = {
    selected: defaultTemplateId(app),
    useMine: tprefs(app).useMyDefaults,
    makeDefault: false,
    editing: null,
    confirmDelete: null,
  };
  if (!choiceById(state.selected)) state.selected = BLANK_TEMPLATE.imperial;
  let guard: ((e: KeyboardEvent) => void) | null = null;
  let unsubscribe: (() => void) | null = null;
  const r = await app.ui.dialog({
    title: 'New Plan From Template',
    width: '780px',
    body: (body) => {
      const host = el('div', 'tpl-picker');
      body.append(host);
      const pressCreate = (): void => body.closest('.modal')?.querySelector<HTMLButtonElement>('.modal-buttons button.primary')?.click();
      const refresh = (): void => {
        const scroll = host.querySelector('.tpl-scroll')?.scrollTop ?? 0;
        host.replaceChildren();
        const all = choices();
        if (!all.some((c) => c.id === state.selected)) state.selected = BLANK_TEMPLATE.imperial;
        const scroller = el('div', 'tpl-scroll');
        const section = (title: string, list: Choice[]): void => {
          if (!list.length) return;
          scroller.append(el('div', 'tpl-section', title));
          const grid = el('div', 'tpl-grid');
          grid.setAttribute('role', 'listbox');
          grid.setAttribute('aria-label', title);
          for (const c of list) grid.append(card(app, c, state, refresh, pressCreate));
          scroller.append(grid);
        };
        section('Built-in templates', all.filter((c) => !c.user));
        section('My templates', all.filter((c) => c.user));
        host.append(scroller);
        scroller.scrollTop = scroll;

        const sel = all.find((c) => c.id === state.selected)!;
        const opts = el('div', 'tpl-options');
        const check = (label: string, value: boolean, disabled: boolean, set: (v: boolean) => void): void => {
          const l = el('label', `fld-check${disabled ? ' disabled' : ''}`);
          const cb = el('input');
          cb.type = 'checkbox';
          cb.checked = value;
          cb.disabled = disabled;
          cb.addEventListener('change', () => {
            set(cb.checked);
            refresh();
          });
          l.append(cb, el('span', '', label));
          opts.append(l);
        };
        const mine = loadMyDefaults(sel.units);
        const sys = unitsLabel(sel.units);
        check(
          mine ? `Start with My Defaults for ${sys} plans (saved ${fmtDate(mine.saved)})` : `Start with My Defaults (none saved for ${sys} plans)`,
          state.useMine && !!mine,
          !mine,
          (v) => (state.useMine = v),
        );
        const isDefault = isDefaultTemplate(app, sel);
        check(
          isDefault ? `“${sel.name}” is the template for new ${sys} plans` : `Set “${sel.name}” as the template for new ${sys} plans`,
          isDefault || state.makeDefault,
          isDefault,
          (v) => (state.makeDefault = v),
        );
        const spacer = el('span', 'tpl-spacer');
        const importBtn = el('button', 'tpl-import', 'Import Template…');
        importBtn.type = 'button';
        importBtn.title = 'Add a template from a .house plan or template file (exported from this program on any computer)';
        importBtn.addEventListener('click', () => void importTemplate(app).then((id) => {
          if (!id) return;
          state.selected = id;
          state.makeDefault = false;
          refresh();
        }));
        opts.append(spacer, importBtn);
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
      unsubscribe = library.onChange(refresh);
      refresh();
    },
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Create Plan', primary: true },
    ],
  });
  if (guard) window.removeEventListener('keydown', guard, true);
  (unsubscribe as (() => void) | null)?.();
  if (r !== 'ok') return;
  const c = choiceById(state.selected);
  if (!c) return;
  if (state.makeDefault) setDefaultTemplate(app, c.units, c.id);
  await createFrom(app, c, state.useMine && !!loadMyDefaults(c.units));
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
      svg = planThumbnail(plan, 168, 104, c.units === 'metric' ? 'Metric' : 'U.S. Units');
      const st = planStats(plan);
      const units = plan.settings.unitDisplay?.units ?? defaultDisplay(c.units).units;
      const parts: string[] = [];
      if (st.floors) parts.push(`${st.floors} ${st.floors === 1 ? 'floor' : 'floors'}`);
      if (st.living > 0) parts.push(`${formatArea(st.living, units)} living`);
      if (st.garage > 0) parts.push(`${formatArea(st.garage, units)} garage`);
      if (!st.walls) {
        // Blank templates: their wall and ceiling defaults, in the template's own units.
        parts.push(`${formatLength(st.settings.exteriorWallThickness, units)} walls`, `${formatLength(st.settings.ceilingHeight, units)} ceilings`);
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

function smallButton(label: string, cls: string, run: () => void, title?: string): HTMLButtonElement {
  const b = el('button', `tpl-act ${cls}`.trim(), label);
  b.type = 'button';
  if (title) b.title = title;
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
  badges.append(el('span', `tpl-badge ${c.units}`, c.units === 'metric' ? 'Metric' : 'U.S.'));
  if (isDefaultTemplate(app, c)) badges.append(el('span', 'tpl-badge default', 'Default'));
  thumb.append(badges);
  const info = el('div', 'tpl-info');
  b.append(thumb, info);
  const select = (): void => {
    if (state.selected === c.id) return;
    state.selected = c.id;
    state.confirmDelete = null;
    state.makeDefault = false;
    refresh();
  };

  if (c.user && state.editing === c.id) {
    // Inline rename (Enter saves, Escape cancels).
    const edit = el('div', 'tpl-edit');
    const name = el('textarea', 'fld-input tpl-edit-name');
    name.rows = 1;
    name.value = c.name;
    name.setAttribute('aria-label', 'Template name');
    const desc = el('textarea', 'fld-input tpl-edit-desc');
    desc.rows = 2;
    desc.placeholder = 'Description';
    desc.value = c.description;
    const save = (): void => {
      const n = name.value.replace(/\s+/g, ' ').trim();
      state.editing = null;
      if (!n) return refresh();
      void library
        .update(c.id, (t) => {
          t.name = n;
          t.description = desc.value.trim();
        })
        .catch((err) => app.ui.toast(errorText(err), 'error'))
        .finally(refresh);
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
      const user = c.user;
      const actions = el('div', 'tpl-actions');
      actions.append(
        smallButton('Rename', '', () => {
          state.editing = c.id;
          state.confirmDelete = null;
          refresh();
        }),
        smallButton('Export…', '', () => void exportTemplate(app, user), 'Save this template as a .house file to share or back up'),
      );
      const confirming = state.confirmDelete === c.id;
      actions.append(
        smallButton(confirming ? 'Click again to delete' : 'Delete', confirming ? 'danger confirm' : 'danger', () => {
          if (!confirming) {
            state.confirmDelete = c.id;
            refresh();
            return;
          }
          state.confirmDelete = null;
          void library
            .remove(c.id)
            .then(() => {
              if (isDefaultTemplate(app, c)) setDefaultTemplate(app, c.units, BLANK_TEMPLATE[c.units]);
              app.ui.toast(`Template "${c.name}" deleted.`);
            })
            .catch((err) => app.ui.toast(errorText(err), 'error'))
            .finally(refresh);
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

// ---------------------------------------------------------------------------
// Template files

export async function exportTemplate(app: App, t: UserTemplate): Promise<void> {
  try {
    const saved = await app.files.save(templateFileName(t.name), templateFileText(t), [TEMPLATE_FILTERS[0]]);
    if (saved) app.ui.toast(`Template "${t.name}" exported. Import it on any computer with New Plan From Template › Import Template….`, 'success');
  } catch (err) {
    app.ui.toast(`The template could not be exported: ${errorText(err)}`, 'error');
  }
}

/** A name not used by another of the user's templates ("Name (2)"...). */
function freeName(name: string): string {
  const taken = new Set(library.all().map((t) => t.name.toLowerCase()));
  if (!taken.has(name.toLowerCase())) return name;
  for (let i = 2; ; i++) if (!taken.has(`${name} (${i})`.toLowerCase())) return `${name} (${i})`;
}

/** Ask for a template file and add it to the user's templates; returns its id. */
export async function importTemplate(app: App): Promise<string | null> {
  const file = await app.files.open(TEMPLATE_FILTERS);
  if (!file) return null;
  const text = file.text ?? (file.data ? new TextDecoder().decode(file.data) : '');
  let t: UserTemplate;
  try {
    const p = parseTemplateFile(text, file.name);
    t = { id: p.id, name: freeName(p.name), description: p.description, created: p.created, units: p.units, plan: p.plan };
  } catch (err) {
    await app.ui.dialog({ title: "Couldn't import that template", body: errorText(err) });
    return null;
  }
  try {
    await library.put(t);
  } catch (err) {
    app.ui.toast(`The template could not be saved: ${errorText(err)}`, 'error');
    return null;
  }
  app.ui.toast(`Template "${t.name}" (${unitsLabel(t.units)}) imported.`, 'success');
  return t.id;
}

// ---------------------------------------------------------------------------
// Save as Template…

function currentName(app: App): string {
  const fromPath = app.filePath?.split(/[\\/]/).pop()?.replace(/\.(house|json)$/i, '');
  if (fromPath) return fromPath;
  const n = document.title.split(' — ')[0].replace(/\s*•\s*$/, '').trim();
  return n && n !== 'Untitled' ? n : '';
}

export async function saveAsTemplate(app: App): Promise<void> {
  await library.ready();
  const units = planUnitsOf(app.store.data);
  const sys = unitsLabel(units);
  const form = { name: currentName(app) || 'My Template', description: '', keepDrawing: false, makeDefault: false, openNew: false };
  const hasDrawing = app.store.data.walls.length > 0 || app.store.data.objects.length > 0;
  const r = await app.ui.dialog({
    title: 'Save as Plan Template',
    width: '500px',
    body: (body) => {
      body.append(
        el(
          'p',
          'muted',
          `A template is the starting point for new plans: its default settings (every Default Settings section), units (${sys}), wall types and layer sets, and the drawing if you keep it. Templates are kept in this program's template library; Export in New Plan From Template saves one as a file to share or back up.`,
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
          { kind: 'checkbox', label: `Set Template as Default for ${sys} Plans`, value: form.makeDefault, set: (v) => (form.makeDefault = v) },
          { kind: 'checkbox', label: 'Open New Plan After Saving Template', value: form.openNew, set: (v) => (form.openNew = v) },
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
  const existing = library.all().find((t) => t.name.toLowerCase() === name.toLowerCase());
  if (existing && !(await app.ui.confirm(`A template named "${existing.name}" already exists. Replace it?`, 'Replace'))) return;
  const t: UserTemplate = {
    id: existing?.id ?? newTemplateId(),
    name,
    description: form.description.trim(),
    created: new Date().toISOString(),
    units,
    plan: templateFromPlan(app.store.data, form.keepDrawing),
  };
  try {
    await library.put(t);
  } catch (err) {
    console.error(err);
    app.ui.toast(`The template could not be saved: ${errorText(err)}`, 'error');
    return;
  }
  if (form.makeDefault) setDefaultTemplate(app, units, t.id);
  app.ui.toast(
    `Template "${name}" saved${form.makeDefault ? ` and used for new ${sys} plans` : ''}. Find it in File › Templates › New Plan From Template….`,
    'success',
  );
  if (form.openNew) {
    const c = choiceById(t.id);
    if (c) await createFrom(app, c, false);
  }
}
