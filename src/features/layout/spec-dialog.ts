// The Schedule Specification dialog [M p.719-725] for a schedule placed on
// a layout page (Open Object / double-click), or for a schedule's defaults
// (Tools > Schedules, the plan's Schedule Defaults that placed schedules
// follow unless they have their own): General (Main Title, Include Objects
// from Floor / Room), Columns/Rows (Columns to Include and their order,
// renaming, Calculate Total, Display Column Headings, Sum Similar Rows,
// Minimum Rows, Automatically Sort by, Wrapping) and Schedule Number
// (prefix, first number, leading zero). OK applies everything as one undo
// step; Cancel changes nothing.

import type { App } from '../../core/app';
import { schedules, type Schedule, type ScheduleColumn } from '../../core/registry';
import { availableColumns, filterKeys, MARK_KEY, specTable, type ScheduleSpec } from '../schedules/spec';
import type { Cell } from '../schedules/table';
import type {} from '../schedules/plan-schedule';
import { editLayout, findItem, getLayout } from './state';

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function panel(title: string): { box: HTMLElement; body: HTMLElement } {
  const box = el('fieldset', 'spec-group');
  box.append(el('legend', '', title));
  const body = el('div', 'spec-group-body');
  box.append(body);
  return { box, body };
}

function check(label: string, value: boolean, onChange: (v: boolean) => void): HTMLLabelElement {
  const l = el('label', 'fld-check spec-check');
  const cb = el('input');
  cb.type = 'checkbox';
  cb.checked = value;
  cb.addEventListener('change', () => onChange(cb.checked));
  l.append(cb, document.createTextNode(label));
  return l;
}

function row(label: string, control: HTMLElement): HTMLElement {
  const r = el('label', 'spec-row');
  r.append(el('span', 'spec-label', label), control);
  return r;
}

/** The columns a schedule offers: its own, extra ones, and Qty (added when similar rows are summed). */
function columnsOf(s: Schedule): ScheduleColumn[] {
  const all = availableColumns(s);
  if (!all.some((c) => /^(qty|quantity|count)$/i.test(c.key))) all.push({ key: 'qty', label: 'Qty', align: 'right' });
  return all;
}

export interface SpecDraft {
  spec: ScheduleSpec;
  sumSimilar: boolean;
}

/**
 * Edit a schedule specification. `itemId` = a schedule on a layout page
 * (its own spec, falling back to the plan's defaults); else the plan's
 * defaults for `scheduleId`.
 */
export async function scheduleSpecDialog(
  app: App,
  itemId: string | null,
  scheduleId?: string,
  opts: { sumSimilar?: boolean; onSum?: (v: boolean) => void; planScheduleId?: string } = {},
): Promise<boolean> {
  const found = itemId ? findItem(getLayout(app), itemId) : null;
  const layoutItem = found?.item.kind === 'schedule' ? found.item : null;
  const planItem = opts.planScheduleId ? app.store.data.planSchedules?.find((x) => x.id === opts.planScheduleId) ?? null : null;
  const item = layoutItem ?? planItem;
  const sid = item?.scheduleId ?? scheduleId;
  const s = sid ? schedules.get(sid) : undefined;
  if (!s) {
    app.ui.toast('That schedule is not available.', 'error');
    return false;
  }
  const defaults = app.store.data.scheduleSpecs?.[s.id];
  const start: ScheduleSpec = JSON.parse(JSON.stringify(item?.spec ?? defaults ?? {}));
  const draft: SpecDraft = { spec: start, sumSimilar: item ? item.sumSimilar : opts.sumSimilar ?? false };
  const spec = draft.spec;
  const all = columnsOf(s);
  const byKey = new Map(all.map((c) => [c.key, c]));
  let included = (spec.columns?.filter((k) => byKey.has(k)) ?? s.columns.map((c) => c.key)).slice();
  let rows: Record<string, Cell>[] = [];
  try {
    rows = s.rows(app);
  } catch (err) {
    console.error(err);
  }
  const keys = filterKeys(all);
  const r = await app.ui.dialog({
    title: `${s.title} Specification`,
    width: '760px',
    body: (host) => {
      host.classList.add('spec-dialog');
      const grid = el('div', 'spec-grid');
      host.append(grid);
      const left = el('div', 'spec-col');
      const right = el('div', 'spec-col');
      grid.append(left, right);

      // ---- General
      const gen = panel('General');
      const title = el('input');
      title.type = 'text';
      title.value = spec.title ?? s.title;
      title.addEventListener('change', () => {
        const t = title.value.trim();
        if (!t || t === s.title) delete spec.title;
        else spec.title = t;
      });
      gen.body.append(row('Main title', title));
      left.append(gen.box);

      // ---- Include Options
      const inc = panel('Include Options');
      const levels = app.store.data.levels.map((l) => l.name);
      const floorList = el('div', 'spec-checklist');
      const roomList = el('div', 'spec-checklist');
      const renderFloors = (): void => {
        floorList.replaceChildren(
          ...levels.map((n) =>
            check(n, !spec.floors || spec.floors.includes(n), (v) => {
              const set = new Set(spec.floors ?? levels);
              if (v) set.add(n);
              else set.delete(n);
              spec.floors = levels.filter((x) => set.has(x));
              renderRooms();
            }),
          ),
        );
        floorList.hidden = !spec.floors;
      };
      const roomNames = (): string[] => {
        if (!keys.room) return [];
        const want = spec.floors ? new Set(spec.floors.map((f) => f.toLowerCase())) : null;
        const names = new Set<string>();
        for (const r of rows) {
          if (want && keys.floor && !String(r[keys.floor] ?? '').split(/\s*,\s*/).some((f) => want.has(f.toLowerCase()))) continue;
          for (const n of String(r[keys.room] ?? '').split(/\s*(?:,|\/)\s*/)) if (n && n !== '—') names.add(n);
        }
        return [...names].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
      };
      const renderRooms = (): void => {
        const names = roomNames();
        roomList.replaceChildren(
          ...names.map((n) =>
            check(n, !spec.rooms || spec.rooms.includes(n), (v) => {
              const set = new Set(spec.rooms ?? names);
              if (v) set.add(n);
              else set.delete(n);
              spec.rooms = names.filter((x) => set.has(x));
            }),
          ),
        );
        roomList.hidden = !spec.rooms;
      };
      if (keys.floor) {
        inc.body.append(
          check('Include objects from all floors', !spec.floors, (v) => {
            if (v) {
              delete spec.floors;
              delete spec.rooms;
            } else spec.floors = levels.slice();
            renderFloors();
            renderRooms();
            roomsAll.hidden = !spec.floors || !keys.room;
          }),
          floorList,
        );
      } else inc.body.append(el('p', 'muted spec-note', 'This schedule has no Floor column to filter by.'));
      const roomsAll = el('div');
      if (keys.room) {
        roomsAll.append(
          check('Include objects from all rooms', !spec.rooms, (v) => {
            if (v) delete spec.rooms;
            else spec.rooms = roomNames();
            renderRooms();
          }),
          roomList,
        );
        roomsAll.hidden = !!keys.floor && !spec.floors;
        inc.body.append(roomsAll);
      }
      renderFloors();
      renderRooms();
      left.append(inc.box);

      // ---- Schedule Number
      const num = panel('Schedule Number');
      const markCol = all.find((c) => MARK_KEY.test(c.key));
      if (markCol) {
        const own = check('Number rows (replaces the schedule’s own marks)', spec.prefix !== undefined || spec.start !== undefined, (v) => {
          if (v) {
            spec.prefix = spec.prefix ?? (rows.find((r) => r[markCol.key])?.[markCol.key]?.toString().replace(/\d+$/, '') ?? '');
            spec.start = spec.start ?? 1;
          } else {
            delete spec.prefix;
            delete spec.start;
            delete spec.leadingZero;
          }
          numFields.hidden = !v;
          sync();
        });
        const numFields = el('div', 'spec-sub');
        const prefix = el('input');
        prefix.type = 'text';
        prefix.maxLength = 8;
        prefix.addEventListener('change', () => (spec.prefix = prefix.value));
        const first = el('input');
        first.type = 'number';
        first.min = '0';
        first.addEventListener('change', () => (spec.start = Math.max(0, Math.round(Number(first.value) || 0))));
        const lead = check('Leading zero (D01)', !!spec.leadingZero, (v) => (spec.leadingZero = v || undefined));
        const sync = (): void => {
          prefix.value = spec.prefix ?? '';
          first.value = String(spec.start ?? 1);
        };
        sync();
        numFields.append(row('Prefix', prefix), row('First number', first), lead);
        numFields.hidden = spec.prefix === undefined && spec.start === undefined;
        num.body.append(own, numFields);
      } else num.body.append(el('p', 'muted spec-note', 'This schedule has no number column.'));
      left.append(num.box);

      // ---- Columns
      const cols = panel('Columns');
      const lists = el('div', 'spec-lists');
      const avail = el('select', 'spec-list');
      avail.multiple = true;
      avail.size = 10;
      const incl = el('select', 'spec-list');
      incl.multiple = true;
      incl.size = 10;
      const label = (k: string): string => spec.labels?.[k] || byKey.get(k)?.label || k;
      const renderLists = (keep?: string[]): void => {
        avail.replaceChildren(
          ...all
            .filter((c) => !included.includes(c.key))
            .sort((a, b) => a.label.localeCompare(b.label))
            .map((c) => {
              const o = el('option', '', c.label);
              o.value = c.key;
              return o;
            }),
        );
        incl.replaceChildren(
          ...included.map((k) => {
            const o = el('option', '', label(k) + (totals().has(k) ? '   Σ' : ''));
            o.value = k;
            o.selected = !!keep?.includes(k);
            return o;
          }),
        );
        renderTotal();
      };
      const picked = (s: HTMLSelectElement): string[] => [...s.selectedOptions].map((o) => o.value);
      const btn = (text: string, fn: () => void): HTMLButtonElement => {
        const b = el('button', '', text);
        b.type = 'button';
        b.addEventListener('click', fn);
        return b;
      };
      const mid = el('div', 'spec-list-btns');
      mid.append(
        btn('Add ▶', () => {
          included = [...included, ...picked(avail)];
          renderLists(picked(avail));
        }),
        btn('◀ Remove', () => {
          const p = picked(incl);
          if (included.length - p.length < 1) return;
          included = included.filter((k) => !p.includes(k));
          renderLists();
        }),
      );
      avail.addEventListener('dblclick', () => {
        included = [...included, ...picked(avail)];
        renderLists();
      });
      const side = el('div', 'spec-list-btns');
      const move = (dir: -1 | 1): void => {
        const p = picked(incl);
        if (p.length !== 1) return;
        const i = included.indexOf(p[0]);
        const j = i + dir;
        if (j < 0 || j >= included.length) return;
        [included[i], included[j]] = [included[j], included[i]];
        renderLists(p);
      };
      side.append(
        btn('Move Up', () => move(-1)),
        btn('Move Down', () => move(1)),
        btn('Rename…', async () => {
          const p = picked(incl);
          if (p.length !== 1) return;
          const name = await app.ui.prompt('Column heading', label(p[0]));
          if (name === null) return;
          spec.labels ??= {};
          if (!name.trim() || name.trim() === byKey.get(p[0])?.label) delete spec.labels[p[0]];
          else spec.labels[p[0]] = name.trim();
          renderLists(p);
        }),
        btn('Reset Names', () => {
          delete spec.labels;
          renderLists();
        }),
      );
      const listsL = el('div', 'spec-listcol');
      listsL.append(el('div', 'spec-list-cap', 'Available columns'), avail);
      const listsR = el('div', 'spec-listcol');
      listsR.append(el('div', 'spec-list-cap', 'Columns to include'), incl);
      lists.append(listsL, mid, listsR, side);
      // Calculate Total for the selected column.
      const totals = (): Set<string> => new Set(spec.totals ?? all.filter((c) => (c as ScheduleColumn & { total?: boolean }).total).map((c) => c.key));
      const totalBox = el('div', 'spec-sub');
      const renderTotal = (): void => {
        const p = picked(incl);
        totalBox.replaceChildren();
        if (p.length !== 1) {
          totalBox.append(el('p', 'muted spec-note', 'Select one column to Calculate Total. Σ marks totalled columns.'));
          return;
        }
        totalBox.append(
          check(`Calculate Total for "${label(p[0])}"`, totals().has(p[0]), (v) => {
            const t = totals();
            if (v) t.add(p[0]);
            else t.delete(p[0]);
            spec.totals = [...t];
            renderLists(p);
          }),
        );
      };
      incl.addEventListener('change', renderTotal);
      cols.body.append(
        lists,
        totalBox,
        check('Display column headings', spec.headings !== false, (v) => (v ? delete spec.headings : (spec.headings = false))),
      );
      renderLists();
      right.append(cols.box);

      // ---- Rows
      const rws = panel('Rows');
      const sortSel = el('select');
      const optNone = el('option', '', '(schedule order)');
      optNone.value = '';
      sortSel.append(optNone, ...all.map((c) => Object.assign(el('option', '', c.label), { value: c.key })));
      sortSel.value = spec.sortBy ?? '';
      sortSel.addEventListener('change', () => (sortSel.value ? (spec.sortBy = sortSel.value) : delete spec.sortBy));
      const dirSel = el('select');
      dirSel.append(Object.assign(el('option', '', 'Ascending'), { value: 'asc' }), Object.assign(el('option', '', 'Descending'), { value: 'desc' }));
      dirSel.value = spec.sortDesc ? 'desc' : 'asc';
      dirSel.addEventListener('change', () => (dirSel.value === 'desc' ? (spec.sortDesc = true) : delete spec.sortDesc));
      const minRows = el('input');
      minRows.type = 'number';
      minRows.min = '0';
      minRows.max = '200';
      minRows.value = String(spec.minRows ?? 0);
      minRows.addEventListener('change', () => {
        const n = Math.max(0, Math.min(200, Math.round(Number(minRows.value) || 0)));
        if (n) spec.minRows = n;
        else delete spec.minRows;
      });
      rws.body.append(
        check('Sum similar rows (group identical objects, with a quantity)', draft.sumSimilar, (v) => {
          draft.sumSimilar = v;
          opts.onSum?.(v);
        }),
        row('Automatically sort by', sortSel),
        row('Order', dirSel),
        row('Minimum rows', minRows),
      );
      right.append(rws.box);
    },
    buttons: [
      { id: 'ok', label: 'OK', primary: true },
      { id: 'reset', label: item ? 'Use Schedule Defaults' : 'Reset' },
      { id: 'cancel', label: 'Cancel' },
    ],
  });
  if (r !== 'ok' && r !== 'reset') return false;
  const sameAsDefault = JSON.stringify(included) === JSON.stringify(s.columns.map((c) => c.key));
  if (sameAsDefault) delete spec.columns;
  else spec.columns = included;
  const clean = (x: ScheduleSpec): ScheduleSpec | undefined => (Object.keys(x).length ? x : undefined);
  if (layoutItem) {
    editLayout(app, (l) => {
      const f = findItem(l, layoutItem.id);
      if (f?.item.kind !== 'schedule') return;
      f.item.sumSimilar = draft.sumSimilar;
      const v = r === 'reset' ? undefined : clean(spec);
      if (v) f.item.spec = v;
      else delete f.item.spec;
    });
  } else if (planItem) {
    app.store.commit((d) => {
      const x = d.planSchedules?.find((q) => q.id === planItem.id);
      if (!x) return;
      x.sumSimilar = draft.sumSimilar;
      const v = r === 'reset' ? undefined : clean(spec);
      if (v) x.spec = v;
      else delete x.spec;
    });
  } else {
    app.store.commit((d) => {
      d.scheduleSpecs ??= {};
      const v = r === 'reset' ? undefined : clean(spec);
      if (v) d.scheduleSpecs[s.id] = v;
      else delete d.scheduleSpecs[s.id];
      if (!Object.keys(d.scheduleSpecs).length) delete d.scheduleSpecs;
    });
  }
  return true;
}

/** The display table of a schedule with its plan defaults (for the Schedules dialog). */
export function defaultsTable(app: App, s: Schedule, sumSimilar: boolean): ReturnType<typeof specTable> {
  let rows: Record<string, Cell>[] = [];
  try {
    rows = s.rows(app);
  } catch (err) {
    console.error(`Schedule "${s.id}" failed`, err);
  }
  return specTable(s, rows, app.store.data.scheduleSpecs?.[s.id], { sumSimilar });
}
