// Schedules: the room, room finish, wall, note and library-object schedules
// (other features register door, window, cabinet, electrical... schedules
// with the same registerSchedule API), the Schedule Specification (columns,
// order, totals, sorting, floor/room filters, numbering; plan defaults in
// plan.scheduleSpecs, see spec.ts), the Tools > Schedules dialog with CSV
// export, Send to Layout and Place in Plan, schedules placed in plan view
// (plan-schedule.ts), and the automatic Living Area label (living-area.ts).

import './schedules.css';
import './living-area';
import type { App } from '../../core/app';
import { registerCommand, registerFeature, registerSchedule, schedules, type Schedule } from '../../core/registry';
import { placeSchedule } from '../layout/actions';
import { defaultsTable, scheduleSpecDialog } from '../layout/spec-dialog';
import { placeInPlan } from './plan-schedule';
import { FINISH_COLUMNS, NOTE_COLUMNS, noteRows, OBJECT_COLUMNS, objectRows, ROOM_COLUMNS, ROOM_FINISH_COLUMNS, roomRows, WALL_COLUMNS, wallRows } from './rows';
import { fileSafe, toCsv } from './table';

export { buildTable, toCsv, csvEscape } from './table';
export { roomRows, objectRows } from './rows';

registerSchedule({ id: 'room-schedule', title: 'Room Schedule', order: 12, columns: ROOM_COLUMNS, extraColumns: FINISH_COLUMNS, rows: (app) => roomRows(app) });
registerSchedule({
  id: 'room-finish-schedule',
  title: 'Room Finish Schedule',
  order: 13,
  columns: ROOM_FINISH_COLUMNS,
  extraColumns: [...ROOM_COLUMNS, ...FINISH_COLUMNS],
  rows: (app) => roomRows(app),
});
registerSchedule({ id: 'wall-schedule', title: 'Wall Schedule', order: 14, columns: WALL_COLUMNS, rows: (app) => wallRows(app) });
registerSchedule({ id: 'note-schedule', title: 'Note Schedule', order: 70, columns: NOTE_COLUMNS, rows: (app) => noteRows(app) });

function objectSchedule(id: string, title: string, order: number, cats: string[], prefix: string): Schedule {
  return { id, title, order, columns: OBJECT_COLUMNS, rows: (app) => objectRows(app, cats, prefix) };
}

registerSchedule(objectSchedule('furniture-schedule', 'Furniture Schedule', 60, ['Furniture', 'Decor'], 'F'));

/**
 * Richer schedules other features register for some library categories: the
 * fixtures feature's 'fixtures' schedule (appliances, plumbing fixtures,
 * fireplaces) and the plumbing-hvac feature's plumbing and HVAC schedules.
 * The generic appliance/fixture schedules below leave those categories to
 * them, and are not registered at all when nothing is left.
 */
const RICHER_SCHEDULES: Record<string, string[]> = {
  Appliances: ['fixtures'],
  Plumbing: ['fixtures', 'plumbing-fixture-schedule'],
  Fireplaces: ['fixtures'],
  Mechanical: ['plumbing-fixture-schedule', 'hvac-schedule'],
};

function registerGenericObjectSchedules(): void {
  const uncovered = (cats: string[]): string[] => cats.filter((c) => !(RICHER_SCHEDULES[c] ?? []).some((id) => schedules.get(id)));
  const appliances = uncovered(['Appliances']);
  if (appliances.length) registerSchedule(objectSchedule('appliance-schedule', 'Appliance Schedule', 62, appliances, 'A'));
  const fixtures = uncovered(['Plumbing', 'Mechanical', 'Fireplaces']);
  if (fixtures.length) registerSchedule(objectSchedule('fixture-schedule', 'Fixture Schedule', 64, fixtures, 'P'));
}

// Decided in init(), once every feature folder has registered its schedules.
registerFeature({ id: 'schedules', init: () => registerGenericObjectSchedules() });

// ---------------------------------------------------------------------------
// Tools > Schedules…

/** Per-schedule "sum similar rows" choice for this session. */
const summed = new Map<string, boolean>();
let lastTab: string | null = null;

const defaultSum = (id: string): boolean => summed.get(id) ?? !/^room-/.test(id);

function tableElement(app: App, s: Schedule, sum: boolean): { el: HTMLElement; rows: number } {
  const t = defaultsTable(app, s, sum);
  const wrap = document.createElement('div');
  wrap.className = 'sch-wrap';
  const real = t.rows.filter((r) => r.some(Boolean)).length;
  if (!real) {
    const p = document.createElement('p');
    p.className = 'muted sch-empty';
    p.textContent = 'Nothing in the plan for this schedule yet.';
    wrap.append(p);
    return { el: wrap, rows: 0 };
  }
  const table = document.createElement('table');
  table.className = 'sch-table';
  const cls = (a: string): string => (a === 'right' ? 'r' : a === 'center' ? 'c' : '');
  if (t.headings !== false) {
    const head = table.createTHead().insertRow();
    for (const c of t.columns) {
      const th = document.createElement('th');
      th.textContent = c.label;
      th.className = cls(c.align);
      head.append(th);
    }
  }
  const body = table.createTBody();
  for (const r of t.rows) {
    const tr = body.insertRow();
    r.forEach((v, i) => {
      const td = tr.insertCell();
      td.textContent = v;
      td.className = cls(t.columns[i].align);
    });
  }
  if (t.totals) {
    const tr = table.createTFoot().insertRow();
    t.totals.forEach((v, i) => {
      const td = tr.insertCell();
      td.textContent = v;
      td.className = cls(t.columns[i].align);
    });
  }
  wrap.append(table);
  return { el: wrap, rows: real };
}

/** Tools > Schedules…: every schedule, with its specification (the plan's Schedule Defaults), CSV, Send to Layout and Place in Plan. */
export async function openSchedulesDialog(app: App, initial?: string): Promise<void> {
  const list = schedules.sorted();
  if (!list.length) {
    app.ui.toast('No schedules are available.', 'error');
    return;
  }
  let current = list.find((s) => s.id === (initial ?? lastTab))?.id ?? list[0].id;
  let after: (() => void) | null = null;
  let rerender: () => void = () => {};
  const close = (el: HTMLElement): void => (el.closest('.modal, .cdlg')?.querySelector('.modal-buttons button, .cdlg-footer button') as HTMLButtonElement | null)?.click();
  await app.ui.dialog({
    title: 'Schedules',
    width: '920px',
    body: (el) => {
      const tabs = document.createElement('div');
      tabs.className = 'sch-tabs';
      const tools = document.createElement('div');
      tools.className = 'sch-tools';
      const host = document.createElement('div');
      el.append(tabs, tools, host);
      const button = (text: string, title: string, fn: () => void, primary = false): HTMLButtonElement => {
        const b = document.createElement('button');
        b.type = 'button';
        b.textContent = text;
        b.title = title;
        if (primary) b.className = 'primary';
        b.addEventListener('click', fn);
        return b;
      };
      const render = (): void => {
        lastTab = current;
        const s = schedules.get(current) ?? list[0];
        tabs.replaceChildren(
          ...list.map((x) => {
            const b = document.createElement('button');
            b.type = 'button';
            b.className = 'sch-tab' + (x.id === s.id ? ' active' : '');
            b.textContent = x.title.replace(/ Schedule$/, '');
            b.title = x.title;
            b.addEventListener('click', () => {
              current = x.id;
              render();
            });
            return b;
          }),
        );
        const sum = defaultSum(s.id);
        const { el: table, rows } = tableElement(app, s, sum);
        const label = document.createElement('label');
        label.className = 'fld-check';
        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = sum;
        cb.addEventListener('change', () => {
          summed.set(s.id, cb.checked);
          render();
        });
        label.append(cb, document.createTextNode('Sum similar rows'));
        const count = document.createElement('span');
        count.className = 'muted grow';
        const custom = !!app.store.data.scheduleSpecs?.[s.id];
        count.textContent = `${rows} row${rows === 1 ? '' : 's'}${custom ? ' · custom specification' : ''}`;
        const spec = button('Specification…', 'Columns, order, totals, sorting, floor and room filters, numbering', () => {
          void scheduleSpecDialog(app, null, s.id, { sumSimilar: sum, onSum: (v) => summed.set(s.id, v) }).then(() => render());
        });
        const csv = button('Export CSV…', 'Save the schedule as a spreadsheet file', async () => {
          const text = toCsv(defaultsTable(app, s, defaultSum(s.id)));
          const saved = await app.files.save(`${fileSafe(s.title)}.csv`, text, [{ name: 'CSV (comma separated)', extensions: ['csv'] }]);
          if (saved) app.ui.toast('Schedule exported', 'success');
        });
        csv.disabled = !rows;
        const inPlan = button('Place in Plan', 'Place the schedule on the current floor of the plan', () => {
          after = () => {
            placeInPlan(app, s.id, defaultSum(s.id));
            if (app.layout === 'layout') app.views.activate('plan');
          };
          close(el);
        });
        const onSheet = button(
          'Send to Layout',
          'Add the schedule to the current layout page (long schedules wrap and continue on new pages)',
          () => {
            after = () => placeSchedule(app, s.id, defaultSum(s.id));
            close(el);
          },
          true,
        );
        tools.replaceChildren(label, count, spec, csv, inPlan, onSheet);
        host.replaceChildren(table);
      };
      rerender = render;
      render();
    },
    buttons: [{ id: 'close', label: 'Close' }],
  });
  void rerender;
  const run = after as (() => void) | null;
  if (run) run();
}

registerCommand({ id: 'schedules.open', label: 'Schedules…', menu: 'Tools/Schedules', order: 50, separator: true, run: (app) => openSchedulesDialog(app) });
for (const [id, label, schedule, order] of [
  ['schedules.door', 'Door Schedule', 'door-schedule', 51],
  ['schedules.window', 'Window Schedule', 'window-schedule', 52],
  ['schedules.roomFinish', 'Room Finish Schedule', 'room-finish-schedule', 53],
  ['schedules.wall', 'Wall Schedule', 'wall-schedule', 54],
  ['schedules.note', 'Note Schedule', 'note-schedule', 55],
] as const) {
  registerCommand({
    id,
    label,
    menu: 'Tools/Schedules',
    order,
    description: `Show the ${label}: specification, CSV, Send to Layout or Place in Plan.`,
    enabled: () => !!schedules.get(schedule),
    run: (app) => openSchedulesDialog(app, schedule),
  });
}
