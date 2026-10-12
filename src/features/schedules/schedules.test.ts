import { describe, expect, it } from 'vitest';
import type { ScheduleColumn } from '../../core/registry';
import { buildTable, csvEscape, toCsv } from './table';

describe('CSV', () => {
  it('escapes commas, quotes, line breaks and edge spaces', () => {
    expect(csvEscape('plain')).toBe('plain');
    expect(csvEscape('a,b')).toBe('"a,b"');
    expect(csvEscape('12\' 6"')).toBe('"12\' 6"""');
    expect(csvEscape('two\nlines')).toBe('"two\nlines"');
    expect(csvEscape(' padded')).toBe('" padded"');
    expect(csvEscape(42)).toBe('42');
  });

  it('writes a header, rows and totals with CRLF and a BOM', () => {
    const t = buildTable(
      'Rooms',
      [
        { key: 'name', label: 'Room, name' },
        { key: 'area', label: 'Area', format: 'area', total: true },
      ],
      [
        { name: 'Kitchen', area: 144 * 100 },
        { name: 'Bed "2"', area: 144 * 120 },
      ],
    );
    expect(toCsv(t)).toBe('﻿"Room, name",Area\r\nKitchen,100 sq ft\r\n"Bed ""2""",120 sq ft\r\nTOTAL,220 sq ft\r\n');
  });
});

describe('schedule tables', () => {
  const cols: ScheduleColumn[] = [
    { key: 'no', label: 'No.' },
    { key: 'name', label: 'Description' },
    { key: 'size', label: 'Size' },
  ];
  const rows = [
    { no: 'F01', name: 'Chair', size: '18"' },
    { no: 'F02', name: 'Table', size: '60"' },
    { no: 'F03', name: 'Chair', size: '18"' },
    { no: 'F04', name: 'Chair', size: '20"' },
  ];

  it('lists every row by default', () => {
    const t = buildTable('Furniture', cols, rows);
    expect(t.rows).toHaveLength(4);
    expect(t.columns.map((c) => c.label)).toEqual(['No.', 'Description', 'Size']);
    expect(t.totals).toBeNull();
  });

  it('sums similar rows into one row with a quantity and merged marks', () => {
    const t = buildTable('Furniture', cols, rows, { sumSimilar: true });
    expect(t.columns.map((c) => c.label)).toEqual(['No.', 'Qty', 'Description', 'Size']);
    expect(t.rows).toEqual([
      ['F01, F03', '2', 'Chair', '18"'],
      ['F02', '1', 'Table', '60"'],
      ['F04', '1', 'Chair', '20"'],
    ]);
    // The added Qty column is totalled.
    expect(t.totals).toEqual(['TOTAL', '4', '', '']);
  });

  it('adds up totalled numeric columns when summing', () => {
    const t = buildTable(
      'Rooms',
      [
        { key: 'type', label: 'Type' },
        { key: 'area', label: 'Area', format: 'area', total: true },
      ],
      [
        { type: 'Bedroom', area: 144 * 100 },
        { type: 'Bedroom', area: 144 * 150 },
        { type: 'Bath', area: 144 * 40 },
      ],
      { sumSimilar: true },
    );
    expect(t.rows).toEqual([
      ['2', 'Bedroom', '250 sq ft'],
      ['1', 'Bath', '40 sq ft'],
    ]);
    expect(t.totals).toEqual(['3', '', '290 sq ft']);
  });
});

describe('rows from the plan', () => {
  it('lists the plan Notes by number, and a room\'s base and crown profiles', async () => {
    const { PlanStore, samplePlan } = await import('../../core/model');
    await import('../walls/index');
    await import('../rooms/index');
    const { noteRows, roomFinishes } = await import('./rows');
    const store = new PlanStore();
    store.load(samplePlan());
    const app = { store } as unknown as import('../../core/app').App;
    const level = store.data.levels[0];
    const room = store.rooms(level.id).find((r) => r.inner.length >= 3)!;
    const at = room.inner.reduce((s, p) => ({ x: s.x + p.x / room.inner.length, y: s.y + p.y / room.inner.length }), { x: 0, y: 0 });
    const data = store.data as unknown as { annotations?: unknown[] };
    data.annotations = [
      { kind: 'note', id: 'n1', levelId: level.id, at, tip: at, text: 'Second', num: 2, size: 8 },
      { kind: 'note', id: 'n2', levelId: level.id, at, tip: at, text: 'First\nline', size: 8 },
      { kind: 'callout', id: 'c1', levelId: level.id, at, text: 'Not a note' },
    ];
    expect(noteRows(app).map((r) => [r.no, r.note])).toEqual([
      ['1', 'First line'],
      ['2', 'Second'],
    ]);
    // Without Notes, callouts with text are listed.
    data.annotations = [{ kind: 'callout', id: 'c1', levelId: level.id, at, text: 'Callout' }];
    expect(noteRows(app).map((r) => r.note)).toEqual(['Callout']);
    const f = roomFinishes(app, room);
    // The living room's type gets the floor default moldings.
    expect(f.base).toMatch(/Colonial/);
    expect(f.crown).toMatch(/Crown/);
  });
});
