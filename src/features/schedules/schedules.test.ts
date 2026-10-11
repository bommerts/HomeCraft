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
