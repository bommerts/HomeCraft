// Schedule Specification [M p.719-722]: which columns a schedule shows and
// in what order (Columns to Include, renamed headings), Calculate Total per
// column, sorting, the Include Objects from Floor / Room filters, Schedule
// Number formatting (prefix, first number, leading zero), Display Column
// Headings and Minimum Rows. Applied to a registered schedule's rows before
// they become a display table. Pure (no DOM), unit-tested.

import type { Schedule, ScheduleColumn } from '../../core/registry';
import { buildTable, type Cell, type ScheduleTable } from './table';

export interface ScheduleSpec {
  /** Main title (absent = the schedule's own). */
  title?: string;
  /** Columns to Include, left to right (absent = the schedule's default columns). */
  columns?: string[];
  /** Renamed column headings by key. */
  labels?: Record<string, string>;
  /** Columns that Calculate Total (absent = the schedule's defaults). */
  totals?: string[];
  /** Display Column Headings (default true). */
  headings?: boolean;
  /** Automatically Sort by this column. */
  sortBy?: string;
  sortDesc?: boolean;
  /** Include Objects from Floor: level names (absent = all floors). */
  floors?: string[];
  /** Include Objects from Room: room names (absent = all rooms). */
  rooms?: string[];
  /** Schedule Number format: prefix, first number, leading zero (absent = the schedule's own marks). */
  prefix?: string;
  start?: number;
  leadingZero?: boolean;
  /** Minimum Rows (blank rows are added). */
  minRows?: number;
}

declare module '../../core/model' {
  interface PlanData {
    /** Schedule Defaults: the specification each schedule uses unless a placed schedule has its own. */
    scheduleSpecs?: Record<string, ScheduleSpec>;
  }
}

/** Columns that identify a row (the Schedule Number). */
export const MARK_KEY = /^(no|num|number|mark|#|tag|id|ref)$/i;
const FLOOR_KEY = /^(floor|level)$/i;
const ROOM_KEY = /^(room|location)$/i;

/** The column keys a schedule can show: its own columns plus extra ones it offers. */
export function availableColumns(s: Pick<Schedule, 'columns'> & { extraColumns?: ScheduleColumn[] }): ScheduleColumn[] {
  const out = [...s.columns];
  for (const c of s.extraColumns ?? []) if (!out.some((x) => x.key === c.key)) out.push(c);
  return out;
}

/** The floor and room columns a schedule's rows can be filtered by. */
export function filterKeys(columns: ScheduleColumn[]): { floor?: string; room?: string } {
  return { floor: columns.find((c) => FLOOR_KEY.test(c.key))?.key, room: columns.find((c) => ROOM_KEY.test(c.key))?.key };
}

/** Does a cell listing one or more names ("Floor 1, Floor 2", "Kitchen / Dining") match any wanted name? */
function cellMatches(v: Cell | undefined, wanted: Set<string>): boolean {
  if (v === undefined || v === null) return false;
  const parts = String(v)
    .split(/\s*(?:,|\/)\s*/)
    .map((s) => s.trim().toLowerCase())
    .filter(Boolean);
  return parts.some((p) => wanted.has(p));
}

const collator = typeof Intl !== 'undefined' ? new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' }) : null;

/** Compare two cells: numbers numerically, text naturally ("D2" before "D10"). */
export function compareCells(a: Cell | undefined, b: Cell | undefined): number {
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  const sa = a === undefined || a === null ? '' : String(a);
  const sb = b === undefined || b === null ? '' : String(b);
  if (!sa && sb) return 1;
  if (sa && !sb) return -1;
  return collator ? collator.compare(sa, sb) : sa < sb ? -1 : sa > sb ? 1 : 0;
}

/** The columns a spec shows, with renamed headings and totals applied. */
export function specColumns(all: ScheduleColumn[], defaults: ScheduleColumn[], spec: ScheduleSpec | undefined): ScheduleColumn[] {
  const byKey = new Map(all.map((c) => [c.key, c]));
  const keys = spec?.columns?.filter((k) => byKey.has(k)) ?? [];
  const chosen = keys.length ? keys.map((k) => byKey.get(k)!) : defaults;
  const totals = spec?.totals ? new Set(spec.totals) : null;
  return chosen.map((c) => ({
    ...c,
    label: spec?.labels?.[c.key]?.trim() || c.label,
    ...(totals ? { total: totals.has(c.key) } : {}),
  }));
}

/** Filter and sort raw rows by a spec (before rows are summed). */
export function specRows(rows: Record<string, Cell>[], columns: ScheduleColumn[], spec: ScheduleSpec | undefined): Record<string, Cell>[] {
  if (!spec) return rows;
  let out = rows;
  const keys = filterKeys(columns);
  if (spec.floors && keys.floor) {
    const want = new Set(spec.floors.map((f) => f.toLowerCase()));
    out = out.filter((r) => cellMatches(r[keys.floor!], want));
  }
  if (spec.rooms && keys.room) {
    const want = new Set(spec.rooms.map((f) => f.toLowerCase()));
    out = out.filter((r) => cellMatches(r[keys.room!], want));
  }
  if (spec.sortBy) {
    const k = spec.sortBy;
    const dir = spec.sortDesc ? -1 : 1;
    out = out
      .map((r, i) => ({ r, i }))
      .sort((a, b) => compareCells(a.r[k], b.r[k]) * dir || a.i - b.i)
      .map((x) => x.r);
  }
  return out;
}

/** "D" + 1 -> "D1"; with a leading zero "D01". */
export function scheduleNumber(prefix: string, n: number, leadingZero = false): string {
  return `${prefix}${leadingZero && n < 10 ? `0${n}` : n}`;
}

/**
 * Build a schedule's display table with a specification applied: filtered
 * and sorted rows, chosen columns, totals, numbering, minimum rows.
 * `allColumns` lists every column the rows carry (default: the schedule's own).
 */
export function specTable(
  s: Pick<Schedule, 'title' | 'columns'> & { extraColumns?: ScheduleColumn[] },
  rows: Record<string, Cell>[],
  spec: ScheduleSpec | undefined,
  opts: { sumSimilar?: boolean } = {},
): ScheduleTable {
  const all = availableColumns(s);
  const cols = specColumns(all, s.columns, spec);
  const data = specRows(rows, all, spec);
  const t = buildTable(spec?.title?.trim() || s.title, cols, data, { sumSimilar: opts.sumSimilar });
  if (spec && (spec.prefix !== undefined || spec.start !== undefined)) {
    const at = t.columns.findIndex((c) => MARK_KEY.test(c.key));
    if (at >= 0) {
      const start = Number.isFinite(spec.start) ? Math.round(spec.start!) : 1;
      const prefix = spec.prefix ?? '';
      t.rows.forEach((r, i) => (r[at] = scheduleNumber(prefix, start + i, spec.leadingZero)));
    }
  }
  const min = Math.max(0, Math.min(200, Math.round(spec?.minRows ?? 0)));
  while (t.rows.length < min) t.rows.push(t.columns.map(() => ''));
  if (spec?.headings === false) t.headings = false;
  return t;
}
