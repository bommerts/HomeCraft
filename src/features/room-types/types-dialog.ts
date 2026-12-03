// The Room Types dialog and the Room Type Defaults dialog (Chief Architect
// X18 [M p.444–446]): Default Settings > Floors and Rooms > Room Types lists
// the plan's room types with Edit, Copy, Rename, Delete, Select All and
// Clear All; Edit opens Room Type Defaults (General: Name, Function, Living
// and Conditioned Area; Moldings; Fill Style; Materials: floor and ceiling
// finish; Label). Changes are plan data: OK keeps them, Cancel discards.

import type { App } from '../../core/app';
import { newId, type PlanData } from '../../core/model';
import { registerCommand, registerDefaultsSection, type Field } from '../../core/registry';
import { openDefaultsSection } from '../../core/ui/defaults-dialog';
import { dialogButton } from '../../core/ui/dialog';
import { PaneledDialog, type PanelDef } from '../../core/ui/paneled';
import { moldingListField } from '../moldings/editor';
import { floorMoldings, moldingDefaults, validList } from '../moldings/settings';
import { FUNCTIONS, type RoomFunction } from './defs';
import { labelDefaults } from './labels';
import { copyType, dropDeletedTypes, editType, planType, planTypes, type PlanRoomType, type RoomTypeEdit } from './types';

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

const FN_LABEL = (fn: RoomFunction): string => {
  const f = FUNCTIONS.find((x) => x.value === fn);
  if (!f) return fn;
  return f.group === 'Interior' ? 'Interior' : `${f.group}: ${f.label}`;
};

export const FUNCTION_OPTIONS = FUNCTIONS.map((f) => ({ value: f.value, label: f.group === 'Interior' ? 'Interior' : `${f.group} — ${f.label}` }));

// ---------------------------------------------------------------------------
// Room Type Defaults

function commitEdit(app: App, ids: string[], fn: (e: RoomTypeEdit, id: string) => void): void {
  app.store.commit((d) => {
    for (const id of ids) editType(d, id, (e) => fn(e, id));
  });
}

/** The Room Type Defaults dialog for one or more types (nested in any open transaction). */
export function openRoomTypeDefaults(app: App, ids: string[]): Promise<boolean> {
  const list = ids.filter((id) => planType(app.store.data, id));
  if (!list.length) return Promise.resolve(false);
  return new Promise((resolve) => {
    const store = app.store;
    if (store.previewing) app.editor.cancelPending();
    store.beginTransaction();
    let done = false;
    const finish = (ok: boolean): void => {
      if (done) return;
      dlg.close();
      done = true;
      unsubscribe();
      if (ok) store.commitTransaction();
      else store.rollbackTransaction();
      app.editor.requestDraw();
      app.ui.refreshPanels();
      resolve(ok);
    };
    const t0 = (): PlanRoomType => planType(store.data, list[0])!;
    const title = list.length === 1 ? `${t0().label} Room Type Defaults` : 'Multiple Room Type Defaults';
    const panels = (): PanelDef[] => {
      const t = t0();
      if (!t) return [{ name: 'General', note: 'This room type no longer exists.' }];
      const d = store.data;
      const single = list.length === 1;
      const general: Field[] = [];
      if (single)
        general.push({
          kind: 'text',
          label: 'Name',
          value: t.label,
          set: (v) => {
            const name = v.trim();
            if (!name || t.id === 'unspecified') return;
            commitEdit(app, list, (e) => (e.label = name));
          },
        });
      general.push(
        {
          kind: 'select',
          label: 'Function',
          value: t.fn,
          options: FUNCTION_OPTIONS,
          set: (v) =>
            commitEdit(app, list, (e, id) => {
              if (id === 'unspecified') return;
              e.fn = v as RoomFunction;
              // Living and Conditioned follow the new Function unless set on purpose.
              delete e.living;
              delete e.conditioned;
            }),
        },
        { kind: 'checkbox', label: 'Include in Living Area', value: t.living, set: (v) => commitEdit(app, list, (e) => (e.living = v)) },
        { kind: 'checkbox', label: 'Include in Conditioned Area', value: t.conditioned, set: (v) => commitEdit(app, list, (e) => (e.conditioned = v)) },
        { kind: 'info', label: 'Behavior', value: functionNote(t.fn) },
      );
      const defaults = moldingDefaults(d.settings);
      const moldings: Field[] = single
        ? [
            moldingListField(app, {
              key: `type:${t.id}`,
              own: () => planType(store.data, t.id)?.moldings,
              fallback: () => floorMoldings(t.trim, t.chairRail, defaults),
              defaultLabel: 'Use Floor Default',
              defaultNote: 'Rooms of this type get the floor defaults (Default Settings › Floors and Rooms › Moldings) for their kind of room.',
              set: (items) => commitEdit(app, list, (e) => (e.moldings = items ? validList(items, defaults) : undefined)),
              defaults,
            }),
          ]
        : [
            {
              kind: 'checkbox',
              label: 'Use Floor Default',
              value: !t.moldings,
              set: (v) => commitEdit(app, list, (e, id) => (e.moldings = v ? undefined : floorMoldings(planType(store.data, id)!.trim, planType(store.data, id)!.chairRail, defaults))),
            },
          ];
      const fillMode = t.fill === undefined ? 'default' : t.fill === '' ? 'none' : 'color';
      const fill: Field[] = [
        {
          kind: 'select',
          label: 'Fill',
          value: fillMode,
          options: [
            { value: 'default', label: 'Default (light tint)' },
            { value: 'none', label: 'No Fill' },
            { value: 'color', label: 'Solid Color' },
          ],
          set: (v) => commitEdit(app, list, (e) => (e.fill = v === 'default' ? undefined : v === 'none' ? '' : e.fill || '#e9dfc9')),
        },
      ];
      if (fillMode === 'color') fill.push({ kind: 'color', label: 'Fill color', value: t.fill!, set: (v) => commitEdit(app, list, (e) => (e.fill = v)) });
      const materials: Field[] = [
        { kind: 'material', label: 'Floor finish', value: t.floor ?? null, set: (v) => commitEdit(app, list, (e) => (e.floor = v ?? null)) },
        { kind: 'material', label: 'Ceiling finish', value: t.ceiling ?? null, set: (v) => commitEdit(app, list, (e) => (e.ceiling = v ?? null)) },
      ];
      const ld = labelDefaults(d.settings);
      const part = (key: 'name' | 'dims' | 'area', label: string): Field => ({
        kind: 'checkbox',
        label,
        value: t.labelParts[key] ?? ld[key],
        set: (v) =>
          commitEdit(app, list, (e) => {
            const p = { ...(e.labelParts ?? {}) };
            if (v === ld[key]) delete p[key];
            else p[key] = v;
            e.labelParts = Object.keys(p).length ? p : undefined;
          }),
      });
      return [
        { name: 'General', groups: [{ title: 'Room Type', fields: general }] },
        { name: 'Structure', groups: [{ title: 'Floor and Ceiling', fields: structureInfo(t) }] },
        { name: 'Moldings', groups: [{ fields: moldings }] },
        { name: 'Fill Style', groups: [{ fields: fill }] },
        { name: 'Materials', groups: [{ title: 'Finishes', fields: materials }] },
        { name: 'Label', groups: [{ title: 'Label Content', fields: [part('name', 'Show room label (name)'), part('dims', 'Show interior dimensions'), part('area', 'Show room area')] }] },
      ];
    };
    const dlg = new PaneledDialog({
      title,
      key: 'room-type-defaults',
      className: 'rt-type-defaults',
      width: 640,
      height: 520,
      panels,
      onOk: () => finish(true),
      onCancel: () => finish(false),
      onHelp: () =>
        void app.ui.dialog({
          title: `Help: ${title}`,
          width: '480px',
          body: 'A room type’s defaults apply to every room of that type: its Function (how the room behaves: ceiling, roof, outlets, doors), Living and Conditioned Area, moldings, plan fill, floor and ceiling finishes and label content.\n\nRooms whose finish still is the type’s default follow changes made here; a finish painted on a room is kept. Click OK to keep your changes or Cancel to discard them.',
        }),
    });
    const unsubscribe = store.onChange(() => !done && dlg.refresh());
  });
}

function functionNote(fn: RoomFunction): string {
  switch (fn) {
    case 'interior':
      return 'Flat ceiling, roof above, moldings, outlets';
    case 'deck':
    case 'balcony':
    case 'court':
      return 'Open to the outside: no ceiling, roof or moldings; exterior doors and outdoor fixtures';
    case 'attic':
      return 'No ceiling; ignored by automatic roofs';
    case 'garage':
      return 'Ceiling and roof; concrete slab on the foundation, curbs';
    case 'slab':
      return 'Ceiling and roof; concrete slab floor';
    case 'porch':
      return 'Ceiling and roof; no outlets; exterior doors';
    case 'open-below':
      return 'No floor (stairwells, two-storey spaces); crown molding only';
  }
}

function structureInfo(t: PlanRoomType): Field[] {
  return [
    { kind: 'info', label: 'Floor', value: t.kind === 'open-below' ? 'None (open below)' : t.fn === 'garage' || t.fn === 'slab' ? 'Concrete slab' : t.kind === 'exterior' ? 'Decking / paving' : 'Floor level default' },
    { kind: 'info', label: 'Ceiling', value: t.kind === 'exterior' || t.kind === 'attic' ? 'None' : 'Flat ceiling (floor level default)' },
    { kind: 'info', label: 'Floor height', value: 'Set per room on the Room Specification Structure panel' },
  ];
}

// ---------------------------------------------------------------------------
// Room Types (Default Settings > Floors and Rooms > Room Types)

const selectedTypes = new Set<string>();
let anchorType: string | null = null;

async function copyTypes(app: App, ids: string[]): Promise<void> {
  const id = ids[0];
  const src = planType(app.store.data, id);
  if (!src) return;
  const name = (await app.ui.prompt('Name of the new room type', `${src.label} 2`))?.trim();
  if (!name) return;
  let made = '';
  app.store.commit((d) => {
    made = copyType(d, id, name, () => newId('rt'));
  });
  selectedTypes.clear();
  selectedTypes.add(made);
  anchorType = made;
  await openRoomTypeDefaults(app, [made]);
}

async function renameType(app: App, id: string): Promise<void> {
  const t = planType(app.store.data, id);
  if (!t || id === 'unspecified') return;
  const name = (await app.ui.prompt('Rename room type', t.label))?.trim();
  if (!name || name === t.label) return;
  commitEdit(app, [id], (e) => (e.label = name));
}

async function deleteTypes(app: App, ids: string[]): Promise<void> {
  const list = ids.filter((id) => id !== 'unspecified').map((id) => planType(app.store.data, id)).filter((t): t is PlanRoomType => !!t);
  if (!list.length) return;
  const used = app.store.data.roomTags.filter((t) => t.type && list.some((x) => x.id === t.type)).length;
  const what = list.length === 1 ? `the ${list[0].label} room type` : `${list.length} room types`;
  const ok = await app.ui.confirm(`Delete ${what} from this plan?${used ? ` ${used} room${used === 1 ? '' : 's'} using ${list.length === 1 ? 'it' : 'them'} will become Unspecified.` : ''}`, 'Delete');
  if (!ok) return;
  app.store.commit((d: PlanData) => {
    for (const t of list) {
      if (t.custom) {
        for (const tag of d.roomTags) if (tag.type === t.id) tag.type = undefined;
        editType(d, t.id, (e) => {
          for (const k of Object.keys(e)) delete (e as Record<string, unknown>)[k];
        });
      } else editType(d, t.id, (e) => (e.deleted = true));
    }
    dropDeletedTypes(d);
  });
  for (const t of list) {
    selectedTypes.delete(t.id);
    if (anchorType === t.id) anchorType = null;
  }
}

function restoreDeleted(app: App): void {
  app.store.commit((d) => {
    for (const [id, e] of Object.entries(d.roomTypeEdits ?? {})) if (e.deleted) editType(d, id, (x) => delete x.deleted);
  });
}

/** The Room Types list and its buttons (a defaults section field). */
function roomTypesField(app: App): Field {
  return {
    kind: 'custom',
    render(el) {
      el.classList.add('rt-types');
      const types = planTypes(app.store.data);
      for (const id of [...selectedTypes]) if (!types.some((t) => t.id === id)) selectedTypes.delete(id);
      if (anchorType && !types.some((t) => t.id === anchorType)) anchorType = null;
      const lead = h('p', 'rt-types-lead', 'Available Room Types');
      const top = h('div', 'rt-types-top');
      const wrap = h('div', 'rt-types-list');
      wrap.tabIndex = 0;
      wrap.setAttribute('role', 'listbox');
      wrap.setAttribute('aria-multiselectable', 'true');
      wrap.setAttribute('aria-label', 'Available Room Types');
      const tbl = h('table', 'rt-table rt-types-table');
      const head = h('tr');
      for (const [c, title] of [
        ['Name', 'Room type name (room labels and schedules)'],
        ['Function', 'Room Function'],
        ['Living', 'Included in the Living Area'],
        ['Cond.', 'Included in the Conditioned Area'],
      ]) {
        const th = h('th', '', c);
        th.title = title;
        head.append(th);
      }
      tbl.append(head);
      const rows: HTMLTableRowElement[] = [];
      types.forEach((t, i) => {
        const tr = h('tr', selectedTypes.has(t.id) ? 'active' : '');
        tr.setAttribute('role', 'option');
        tr.setAttribute('aria-selected', String(selectedTypes.has(t.id)));
        const name = h('td', '', t.label);
        if (t.custom) name.append(h('span', 'rt-badge', 'plan'));
        else if (t.edited) name.title = 'Changed in this plan';
        tr.append(name, h('td', '', FN_LABEL(t.fn)), h('td', '', t.living ? 'Yes' : 'No'), h('td', '', t.conditioned ? 'Yes' : 'No'));
        tr.addEventListener('click', (e) => {
          if (e.shiftKey && anchorType) {
            const a = types.findIndex((x) => x.id === anchorType);
            if (!e.ctrlKey) selectedTypes.clear();
            if (a >= 0) {
              for (let k = Math.min(a, i); k <= Math.max(a, i); k++) selectedTypes.add(types[k].id);
            } else {
              selectedTypes.add(t.id);
              anchorType = t.id;
            }
          } else if (e.ctrlKey || e.metaKey) {
            if (selectedTypes.has(t.id)) selectedTypes.delete(t.id);
            else selectedTypes.add(t.id);
            anchorType = t.id;
          } else {
            selectedTypes.clear();
            selectedTypes.add(t.id);
            anchorType = t.id;
          }
          sync();
        });
        tr.addEventListener('dblclick', () => {
          selectedTypes.clear();
          selectedTypes.add(t.id);
          anchorType = t.id;
          sync();
          void openRoomTypeDefaults(app, [t.id]);
        });
        rows.push(tr);
        tbl.append(tr);
      });
      wrap.append(tbl);
      wrap.addEventListener('keydown', (e) => {
        const i = types.findIndex((x) => x.id === anchorType);
        if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Enter') return;
        e.preventDefault();
        e.stopPropagation();
        if (e.key === 'Enter') {
          if (selectedTypes.size) void openRoomTypeDefaults(app, [...selectedTypes]);
          return;
        }
        const j = Math.max(0, Math.min(types.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
        if (!e.shiftKey) selectedTypes.clear();
        selectedTypes.add(types[j].id);
        anchorType = types[j].id;
        sync();
        rows[j]?.scrollIntoView({ block: 'nearest' });
      });

      const buttons = h('div', 'rt-types-buttons');
      const btn = (label: string, run: () => void): HTMLButtonElement => {
        const b = dialogButton(label, run);
        buttons.append(b);
        return b;
      };
      const sel = (): string[] => types.filter((t) => selectedTypes.has(t.id)).map((t) => t.id);
      const editB = btn('Edit…', () => void openRoomTypeDefaults(app, sel()));
      const copyB = btn('Copy…', () => void copyTypes(app, sel()));
      const renameB = btn('Rename…', () => void renameType(app, sel()[0]));
      const deleteB = btn('Delete', () => void deleteTypes(app, sel()));
      const allB = btn('Select All', () => {
        for (const t of types) selectedTypes.add(t.id);
        sync();
      });
      const clearB = btn('Clear All', () => {
        selectedTypes.clear();
        sync();
      });
      const checks: [HTMLButtonElement, () => boolean][] = [
        [editB, () => sel().length > 0],
        [copyB, () => sel().length === 1],
        [renameB, () => sel().length === 1 && sel()[0] !== 'unspecified'],
        [deleteB, () => sel().some((id) => id !== 'unspecified')],
        [allB, () => true],
        [clearB, () => selectedTypes.size > 0],
      ];
      function sync(): void {
        rows.forEach((tr, i) => {
          const on = selectedTypes.has(types[i].id);
          tr.classList.toggle('active', on);
          tr.setAttribute('aria-selected', String(on));
        });
        for (const [b, f] of checks) b.disabled = !f();
      }
      top.append(wrap, buttons);
      el.append(lead, top);
      // Chief calls this dialog "Room Types" (the generic defaults title would add "Defaults").
      setTimeout(() => {
        const box = el.closest<HTMLElement>('.cdlg');
        const title = box?.querySelector('.cdlg-title');
        if (!box || !title || (title.textContent !== 'Room Types Defaults' && title.textContent !== 'Room Types')) return;
        title.textContent = 'Room Types';
        // Room for the list and its buttons the first time the dialog opens at its generic size.
        if (!box.dataset.rtSized && box.getBoundingClientRect().width < 740 && !box.classList.contains('cdlg-pinned')) {
          box.dataset.rtSized = '1';
          box.style.width = '780px';
          box.style.height = '540px';
        }
      }, 0);
      const deleted = Object.values(app.store.data.roomTypeEdits ?? {}).filter((e) => e.deleted).length;
      const foot = h('div', 'rt-types-foot');
      foot.append(h('span', 'muted', `${types.length} room types. Double-click a type, or select types and click Edit, to change their defaults.`));
      if (deleted) {
        const r = dialogButton(`Restore ${deleted} Deleted`, () => restoreDeleted(app));
        foot.append(r);
      }
      el.append(foot);
      sync();
    },
  };
}

registerDefaultsSection({
  id: 'room-types',
  title: 'Room Types',
  order: 44,
  path: ['Floors and Rooms', 'Room Types'],
  keywords: ['room type', 'function', 'living area', 'conditioned', 'kitchen', 'bedroom', 'garage', 'slab', 'court'],
  fields: (app) => [roomTypesField(app)],
});

/** Room Types… (Chief's Room Types button): the Room Types dialog. */
export function openRoomTypes(app: App, select?: string): void {
  if (select) {
    selectedTypes.clear();
    selectedTypes.add(select);
    anchorType = select;
  }
  app.runCommand('levels.roomTypes');
}

registerCommand({
  id: 'levels.roomTypes',
  label: 'Room Types…',
  menu: 'Build/Floors',
  order: 60,
  description: 'Edit, copy, rename and delete the plan’s room types (Default Settings › Floors and Rooms › Room Types).',
  run: (app) => openDefaultsSection('room-types', app),
});
