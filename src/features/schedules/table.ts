// Turning a registered schedule's rows into a display table: formatting,
// "sum similar rows" grouping, totals, and CSV export. Pure (no DOM), so the
// layout feature can lay tables out on sheets and tests can run in node.

import type { ScheduleColumn } from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';

declare module '../../core/registry' {
  interface ScheduleColumn {
    /**
     * How numeric cell values display: 'area' (square inches -> sq ft / m²),
     * 'length' (inches), 'count' or 'number'. Strings always show as given.
     */
    format?: 'area' | 'length' | 'count' | 'number';
    /** Report the column's sum in a Totals row (numeric values only). */
    total?: boolean;
  }
  interface Schedule {
    /**
     * Columns the rows also carry that are not shown by default: offered in
     * the Schedule Specification's Columns to Include list.
     */
    extraColumns?: ScheduleColumn[];
  }
}

export type Cell = string | number;

export interface TableColumn {
  key: string;
  label: string;
  align: 'left' | 'right' | 'center';
}

export interface ScheduleTable {
  title: string;
  columns: TableColumn[];
  /** Display text per row and column. */
  rows: string[][];
  /** Display text of the Totals row, or null when no column totals. */
  totals: string[] | null;
  /** Display Column Headings (default true). */
  headings?: boolean;
}

export interface TableOptions {
  /** Merge rows that are identical apart from marks, quantities and totalled numbers; add a Qty column. */
  sumSimilar?: boolean;
}

const QTY = /^(qty|quantity|count)$/i;
const MARK = /^(no|num|number|mark|#|tag|id|ref)$/i;

function formatCell(v: Cell | undefined, col: ScheduleColumn): string {
  if (v === undefined || v === null) return '';
  if (typeof v === 'string') return v;
  if (!Number.isFinite(v)) return '';
  switch (col.format) {
    case 'area':
      return formatArea(v);
    case 'length':
      return formatLength(v);
    case 'count':
      return String(Math.round(v));
    default:
      return Number.isInteger(v) ? String(v) : String(Math.round(v * 100) / 100);
  }
}

const numeric = (v: Cell | undefined): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);

/** Build the display table for a schedule's columns and rows. */
export function buildTable(title: string, columns: ScheduleColumn[], rows: Record<string, Cell>[], opts: TableOptions = {}): ScheduleTable {
  let cols = columns.slice();
  let data = rows.map((r) => ({ ...r }));
  if (opts.sumSimilar) {
    let qtyCol = cols.find((c) => QTY.test(c.key));
    if (!qtyCol) {
      qtyCol = { key: 'qty', label: 'Qty', align: 'right', format: 'count', total: true };
      const at = cols.findIndex((c) => !MARK.test(c.key));
      cols.splice(at < 0 ? cols.length : at, 0, qtyCol);
    }
    const qtyKey = qtyCol.key;
    const markCols = cols.filter((c) => MARK.test(c.key));
    const summed = cols.filter((c) => c.key !== qtyKey && !MARK.test(c.key) && c.total);
    const keyCols = cols.filter((c) => c.key !== qtyKey && !MARK.test(c.key) && !c.total);
    const groups = new Map<string, Record<string, Cell>>();
    const marks = new Map<string, string[][]>();
    for (const r of data) {
      const key = JSON.stringify(keyCols.map((c) => r[c.key] ?? ''));
      const q = numeric(r[qtyKey]) ?? 1;
      const g = groups.get(key);
      if (!g) {
        groups.set(key, { ...r, [qtyKey]: q });
        marks.set(
          key,
          markCols.map((c) => [String(r[c.key] ?? '')]),
        );
        continue;
      }
      g[qtyKey] = (numeric(g[qtyKey]) ?? 0) + q;
      for (const c of summed) {
        const a = numeric(g[c.key]);
        const b = numeric(r[c.key]);
        if (a !== null && b !== null) g[c.key] = a + b;
      }
      marks.get(key)!.forEach((list, i) => list.push(String(r[markCols[i].key] ?? '')));
    }
    data = [...groups.entries()].map(([key, g]) => {
      const out = { ...g };
      markCols.forEach((c, i) => {
        const list = marks.get(key)![i].filter(Boolean);
        out[c.key] = list.join(', ');
      });
      return out;
    });
    cols = cols.map((c) => (c.key === qtyKey && !c.format ? { ...c, format: 'count' as const } : c));
  }
  const tableCols: TableColumn[] = cols.map((c) => ({ key: c.key, label: c.label, align: c.align ?? (c.format && c.format !== 'length' ? 'right' : 'left') }));
  const out: string[][] = data.map((r) => cols.map((c) => formatCell(r[c.key], c)));
  let totals: string[] | null = null;
  if (cols.some((c) => c.total)) {
    totals = cols.map((c) => {
      if (!c.total) return '';
      let sum = 0;
      for (const r of data) sum += numeric(r[c.key]) ?? 0;
      return formatCell(sum, c);
    });
    if (!cols[0].total) totals[0] = 'TOTAL';
  }
  return { title, columns: tableCols, rows: out, totals };
}

/** RFC 4180 field: quoted when it contains a comma, quote, line break or edge spaces. */
export function csvEscape(v: Cell): string {
  const s = typeof v === 'number' ? String(v) : v;
  return /[",\r\n]/.test(s) || /^\s|\s$/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/** CSV text for a table (header row, rows, totals), CRLF line ends, with a UTF-8 BOM for spreadsheets. */
export function toCsv(t: ScheduleTable): string {
  const lines = [t.columns.map((c) => csvEscape(c.label)), ...t.rows.map((r) => r.map(csvEscape))];
  if (t.totals) lines.push(t.totals.map(csvEscape));
  return '﻿' + lines.map((l) => l.join(',')).join('\r\n') + '\r\n';
}

/** File-name-safe version of a title. */
export function fileSafe(name: string): string {
  return (
    name
      .replace(/[\\/:*?"<>|]+/g, ' ')
      .replace(/\s+/g, ' ')
      .trim() || 'Schedule'
  );
}
