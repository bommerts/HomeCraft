// Schedules: the room (finish) schedule and library-object schedules
// (furniture, appliances, plumbing/mechanical fixtures), plus the
// Annotate > Schedules… dialog that shows every registered schedule (other
// features register door, window, cabinet, electrical... schedules with the
// same registerSchedule API) with "sum similar rows", CSV export and
// placing the schedule on a layout sheet.

import './schedules.css';
import type { App } from '../../core/app';
import { dist, labelPoint, type Vec2 } from '../../core/geometry';
import { catalog, materialDefs, registerCommand, registerFeature, registerSchedule, roomKind, roomTypes, schedules, type Schedule, type ScheduleColumn } from '../../core/registry';
import { formatLength } from '../../core/units';
import { placeSchedule } from '../layout/actions';
import { roomCeilingHeight, roomName } from '../rooms/index';
import { buildTable, fileSafe, toCsv, type Cell } from './table';

export { buildTable, toCsv, csvEscape } from './table';

function perimeter(poly: Vec2[]): number {
  let s = 0;
  for (let i = 0; i < poly.length; i++) s += dist(poly[i], poly[(i + 1) % poly.length]);
  return s;
}

/** Levels bottom to top, with the room-number prefix: 0 for basements, 1, 2... for floors. */
function orderedLevels(app: App): { id: string; name: string; num: number }[] {
  let floor = 0;
  return app.store.data.levels.map((l) => ({ id: l.id, name: l.name, num: l.kind === 'floor' ? ++floor : 0 }));
}

// ---------------------------------------------------------------------------
// Room schedule

const ROOM_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'name', label: 'Room' },
  { key: 'type', label: 'Type' },
  { key: 'floor', label: 'Floor' },
  { key: 'area', label: 'Area', align: 'right', format: 'area', total: true },
  { key: 'perimeter', label: 'Perimeter', align: 'right', format: 'length' },
  { key: 'ceiling', label: 'Ceiling Ht.', align: 'right', format: 'length' },
  { key: 'finish', label: 'Floor Finish' },
];

export function roomRows(app: App): Record<string, Cell>[] {
  const rows: Record<string, Cell>[] = [];
  for (const level of orderedLevels(app)) {
    const rooms = app.store
      .rooms(level.id)
      .filter((r) => r.area >= 144)
      .map((r) => ({ r, p: labelPoint(r.inner) }))
      .sort((a, b) => a.p.y - b.p.y || a.p.x - b.p.x);
    rooms.forEach(({ r }, i) => {
      const t = r.tag?.type && r.tag.type !== 'unspecified' ? roomTypes.get(r.tag.type)?.label ?? '' : '';
      const kind = roomKind(r);
      const matId = app.store.data.materials[`${r.id}:floor`] ?? 'floor-oak';
      rows.push({
        no: `${level.num}${String(i + 1).padStart(2, '0')}`,
        name: roomName(r),
        type: t,
        floor: level.name,
        area: r.area,
        perimeter: perimeter(r.inner),
        ceiling: kind === 'exterior' || kind === 'attic' ? '—' : roomCeilingHeight(app, r),
        finish: kind === 'open-below' ? '—' : materialDefs.get(matId)?.name ?? matId,
      });
    });
  }
  return rows;
}

registerSchedule({ id: 'room-schedule', title: 'Room Schedule', order: 10, columns: ROOM_COLUMNS, rows: (app) => roomRows(app) });

// ---------------------------------------------------------------------------
// Library-object schedules, by top-level library category

const OBJECT_COLUMNS: ScheduleColumn[] = [
  { key: 'no', label: 'No.', align: 'center' },
  { key: 'name', label: 'Description' },
  { key: 'category', label: 'Category' },
  { key: 'size', label: 'Size (W × D × H)' },
  { key: 'floor', label: 'Floor' },
  { key: 'room', label: 'Room' },
];

/** Rows for library objects whose top-level category is one of `cats`. */
export function objectRows(app: App, cats: string[], prefix: string): Record<string, Cell>[] {
  const want = new Set(cats.map((c) => c.toLowerCase()));
  const rows: Record<string, Cell>[] = [];
  let n = 0;
  for (const level of orderedLevels(app)) {
    const objs = app.store
      .objectsOn(level.id)
      .map((o) => ({ o, item: catalog.get(o.catalogId) }))
      .filter(({ item }) => !!item && want.has(item.category.split('/')[0].trim().toLowerCase()))
      .sort((a, b) => (a.o.label || a.item!.name).localeCompare(b.o.label || b.item!.name));
    for (const { o, item } of objs) {
      n += 1;
      const parts = item!.category.split('/').map((s) => s.trim());
      const room = app.store.roomAt(level.id, { x: o.x, y: o.y });
      rows.push({
        no: `${prefix}${String(n).padStart(2, '0')}`,
        name: o.label || item!.name,
        category: parts.slice(1).join(' / ') || parts[0],
        size: `${formatLength(o.width)} × ${formatLength(o.depth)} × ${formatLength(o.height)}`,
        floor: level.name,
        room: room ? roomName(room) : '',
      });
    }
  }
  return rows;
}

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
// Annotate > Schedules…

/** Per-schedule "sum similar rows" choice for this session. */
const summed = new Map<string, boolean>();
let lastTab: string | null = null;

const defaultSum = (id: string): boolean => summed.get(id) ?? id !== 'room-schedule';

function tableElement(app: App, s: Schedule, sum: boolean): { el: HTMLElement; rows: number } {
  let rows: Record<string, Cell>[] = [];
  try {
    rows = s.rows(app);
  } catch (err) {
    console.error(`Schedule "${s.id}" failed`, err);
  }
  const t = buildTable(s.title, s.columns, rows, { sumSimilar: sum });
  const wrap = document.createElement('div');
  wrap.className = 'sch-wrap';
  if (!t.rows.length) {
    const p = document.createElement('p');
    p.className = 'muted sch-empty';
    p.textContent = 'Nothing in the plan for this schedule yet.';
    wrap.append(p);
    return { el: wrap, rows: 0 };
  }
  const table = document.createElement('table');
  table.className = 'sch-table';
  const cls = (a: string): string => (a === 'right' ? 'r' : a === 'center' ? 'c' : '');
  const head = table.createTHead().insertRow();
  for (const c of t.columns) {
    const th = document.createElement('th');
    th.textContent = c.label;
    th.className = cls(c.align);
    head.append(th);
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
  return { el: wrap, rows: t.rows.length };
}

export async function openSchedulesDialog(app: App, initial?: string): Promise<void> {
  const list = schedules.sorted();
  if (!list.length) {
    app.ui.toast('No schedules are available.', 'error');
    return;
  }
  let current = list.find((s) => s.id === (initial ?? lastTab))?.id ?? list[0].id;
  let place: { id: string; sum: boolean } | null = null;
  await app.ui.dialog({
    title: 'Schedules',
    width: '900px',
    body: (el) => {
      const tabs = document.createElement('div');
      tabs.className = 'sch-tabs';
      const tools = document.createElement('div');
      tools.className = 'sch-tools';
      const host = document.createElement('div');
      el.append(tabs, tools, host);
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
        count.textContent = `${rows} row${rows === 1 ? '' : 's'}`;
        const csv = document.createElement('button');
        csv.type = 'button';
        csv.textContent = 'Export CSV…';
        csv.disabled = !rows;
        csv.addEventListener('click', async () => {
          let data: Record<string, Cell>[] = [];
          try {
            data = s.rows(app);
          } catch (err) {
            console.error(err);
          }
          const text = toCsv(buildTable(s.title, s.columns, data, { sumSimilar: defaultSum(s.id) }));
          const saved = await app.files.save(`${fileSafe(s.title)}.csv`, text, [{ name: 'CSV (comma separated)', extensions: ['csv'] }]);
          if (saved) app.ui.toast('Schedule exported', 'success');
        });
        const onSheet = document.createElement('button');
        onSheet.type = 'button';
        onSheet.className = 'primary';
        onSheet.textContent = 'Place on Sheet';
        onSheet.title = 'Add this schedule to the current layout sheet';
        onSheet.addEventListener('click', () => {
          place = { id: s.id, sum: defaultSum(s.id) };
          (el.closest('.modal')?.querySelector('.modal-buttons button') as HTMLButtonElement | null)?.click();
        });
        tools.replaceChildren(label, count, csv, onSheet);
        host.replaceChildren(table);
      };
      render();
    },
    buttons: [{ id: 'close', label: 'Close' }],
  });
  const p = place as { id: string; sum: boolean } | null;
  if (p) placeSchedule(app, p.id, p.sum);
}

registerCommand({ id: 'schedules.open', label: 'Schedules…', menu: 'Annotate', order: 50, separator: true, run: (app) => openSchedulesDialog(app) });
