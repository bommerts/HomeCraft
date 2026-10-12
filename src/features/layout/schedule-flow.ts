// Flowing schedule tables onto layout pages: tables stack down a column,
// a table that does not fit below the previous one starts the next column,
// and a table taller than the page wraps into side-by-side tables (each
// repeating its heading row) and continues on the next page when the page
// is full. Every piece stays inside the drawable area. Pure (measures with
// compose.ts), unit-tested.

import type { ScheduleTable } from '../schedules/table';
import { composeSchedule, scheduleMetrics, WRAP_GAP, wrapRows } from './compose';
import type { Rect } from './elements';

export interface FlowInput {
  key: string;
  table: ScheduleTable | null;
  fontSize: number;
}

export interface FlowPiece {
  key: string;
  /** 0-based page index (0 = the first page given). */
  page: number;
  x: number;
  y: number;
  /** Width of one table. */
  w: number;
  /** Wrapped tables at most this tall. */
  wrap?: number;
  rowFrom?: number;
  rowTo?: number;
  /** Overall size of the piece on the page. */
  width: number;
  height: number;
}

/** Gap between tables (paper inches). */
export const FLOW_GAP = 0.45;

export function flowSchedules(inputs: FlowInput[], area: Rect, opts: { gap?: number; start?: { x: number; y: number } } = {}): FlowPiece[] {
  const gap = opts.gap ?? FLOW_GAP;
  const right = area.x + area.w;
  const bottom = area.y + area.h;
  const eps = 1e-6;
  const out: FlowPiece[] = [];
  let page = 0;
  let x = opts.start?.x ?? area.x;
  let y = opts.start?.y ?? area.y;
  let colW = 0;
  const nextColumn = (): void => {
    x += colW + gap;
    y = area.y;
    colW = 0;
  };
  const nextPage = (): void => {
    page += 1;
    x = area.x;
    y = area.y;
    colW = 0;
  };
  for (const inp of inputs) {
    const t = inp.table;
    const natural = composeSchedule(t, { w: 1, fontSize: inp.fontSize, showTitle: true }).naturalWidth;
    const w = Math.min(area.w, Math.max(2, natural));
    const n = t?.rows.length ?? 0;
    let from = 0;
    for (let guard = 0; guard < 500; guard++) {
      if (x + w > right + eps && (x > area.x + eps || y > area.y + eps)) nextPage();
      const rest = composeSchedule(t, { w, fontSize: inp.fontSize, showTitle: true, rowFrom: from });
      if (y + rest.height <= bottom + eps) {
        out.push({ key: inp.key, page, x, y, w, ...(from ? { rowFrom: from } : {}), width: rest.width, height: rest.height });
        y += rest.height + gap;
        colW = Math.max(colW, rest.width);
        break;
      }
      if (y > area.y + eps) {
        // Not enough room left in this column: start the next one (or the next page).
        nextColumn();
        continue;
      }
      // At the top of a column and taller than the page: wrap across the width that is left.
      if (!t) break;
      const m = scheduleMetrics(t, w, inp.fontSize, true);
      const per = Math.max(1, Math.floor((area.h - m.titleH - m.headH + eps) / m.rowH));
      const tablesFit = Math.max(1, Math.floor((right - x + WRAP_GAP + eps) / (m.tableW + WRAP_GAP)));
      let to = Math.min(n, from + tablesFit * per);
      // When this piece ends the schedule, its totals row must fit under the last table too.
      while (to === n && to > from + 1 && wrapRows(to - from, m, area.h, !!t.totals).length > tablesFit) to -= 1;
      const piece = composeSchedule(t, { w, fontSize: inp.fontSize, showTitle: true, wrap: area.h, rowFrom: from, rowTo: to });
      out.push({ key: inp.key, page, x, y, w, wrap: area.h, ...(from ? { rowFrom: from } : {}), ...(to < n ? { rowTo: to } : {}), width: piece.width, height: piece.height });
      colW = Math.max(colW, piece.width);
      from = to;
      if (from < n) {
        nextPage();
        continue;
      }
      nextColumn();
      break;
    }
  }
  return out;
}
