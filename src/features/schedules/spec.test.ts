import { describe, expect, it } from 'vitest';
import type { ScheduleColumn } from '../../core/registry';
import { compareCells, scheduleNumber, specColumns, specRows, specTable } from './spec';

const columns: ScheduleColumn[] = [
  { key: 'mark', label: 'Mark' },
  { key: 'size', label: 'Size' },
  { key: 'floor', label: 'Floor' },
  { key: 'room', label: 'Room' },
  { key: 'area', label: 'Area', format: 'number', total: true },
];
const extra: ScheduleColumn[] = [{ key: 'finish', label: 'Finish' }];
const rows = [
  { mark: 'D2', size: '3068', floor: 'Floor 1', room: 'Kitchen', area: 10, finish: 'Paint' },
  { mark: 'D10', size: '2868', floor: 'Floor 2', room: 'Bed 2', area: 20, finish: 'Stain' },
  { mark: 'D1', size: '3068', floor: 'Floor 1', room: 'Kitchen / Dining', area: 30, finish: 'Paint' },
];
const schedule = { title: 'Door Schedule', columns, extraColumns: extra };

describe('schedule specification', () => {
  it('picks, orders and renames columns, including extra ones', () => {
    const cols = specColumns([...columns, ...extra], columns, { columns: ['room', 'finish', 'mark'], labels: { mark: 'No.' } });
    expect(cols.map((c) => c.key)).toEqual(['room', 'finish', 'mark']);
    expect(cols[2].label).toBe('No.');
    // Unknown keys are dropped; nothing chosen = the defaults.
    expect(specColumns(columns, columns, { columns: ['nope'] }).map((c) => c.key)).toEqual(columns.map((c) => c.key));
  });

  it('filters by floor and room (cells listing several rooms match any)', () => {
    expect(specRows(rows, columns, { floors: ['Floor 1'] }).map((r) => r.mark)).toEqual(['D2', 'D1']);
    expect(specRows(rows, columns, { rooms: ['dining'] }).map((r) => r.mark)).toEqual(['D1']);
  });

  it('sorts naturally, ascending or descending', () => {
    expect(specRows(rows, columns, { sortBy: 'mark' }).map((r) => r.mark)).toEqual(['D1', 'D2', 'D10']);
    expect(specRows(rows, columns, { sortBy: 'area', sortDesc: true }).map((r) => r.mark)).toEqual(['D1', 'D10', 'D2']);
    expect(compareCells('', 'a')).toBeGreaterThan(0);
  });

  it('numbers rows, sets totals, hides headings and pads to the minimum rows', () => {
    const t = specTable(schedule, rows, { sortBy: 'mark', prefix: 'X', start: 5, leadingZero: true, totals: ['area'], headings: false, minRows: 5, title: 'Doors' });
    expect(t.title).toBe('Doors');
    expect(t.rows.slice(0, 3).map((r) => r[0])).toEqual(['X05', 'X06', 'X07']);
    expect(t.rows).toHaveLength(5);
    expect(t.totals?.[4]).toBe('60');
    expect(t.headings).toBe(false);
    // Without totals the Totals row goes away.
    expect(specTable(schedule, rows, { totals: [] }).totals).toBeNull();
    expect(scheduleNumber('W', 3)).toBe('W3');
  });

  it('sums similar rows after filtering', () => {
    const t = specTable(schedule, rows, { columns: ['size', 'floor'] }, { sumSimilar: true });
    expect(t.columns.map((c) => c.key)).toEqual(['qty', 'size', 'floor']);
    expect(t.rows).toEqual([
      ['2', '3068', 'Floor 1'],
      ['1', '2868', 'Floor 2'],
    ]);
  });
});
