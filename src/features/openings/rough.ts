// Rough opening and opening framing of a door or window: Chief's Rough
// Opening panel (Clearance Gap: side, top and bottom) and Framing panel
// (header size, trimmer and king stud counts) [M p.598-601]. The values live
// on the opening; wall framing reads them through roughOpening().

import type { Opening } from '../../core/model';

declare module '../../core/model' {
  interface Opening {
    /** Rough Opening clearance gaps (inches): each side, above, and below windows. Absent = the defaults. */
    roSide?: number;
    roTop?: number;
    roBottom?: number;
    /** Framing: header lumber ('2x10'; absent = from the width), trimmers (jacks) and king studs on each side. */
    headerSize?: string;
    trimmers?: number;
    kings?: number;
  }
}

/** Header sizes offered for an opening (nominal 2x lumber). */
export const HEADER_SIZES = ['2x4', '2x6', '2x8', '2x10', '2x12'];

export interface RoughOpening {
  /** Clearance between the unit and the trimmers on each side, above it, and (windows) below it. */
  side: number;
  top: number;
  bottom: number;
  /** Rough opening width and height (doors: from the subfloor). */
  width: number;
  height: number;
  /** Header lumber, or null for the framing defaults' size for the width. */
  headerSize: string | null;
  trimmers: number;
  kings: number;
}

/** Does the opening reach the floor (doors, doorways, floor-level openings)? */
export function atFloor(o: Pick<Opening, 'kind' | 'sill'>): boolean {
  return o.kind === 'door' || (o.kind === 'opening' && o.sill < 1);
}

const num = (v: unknown, lo: number, hi: number): number | null => (typeof v === 'number' && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : null);

/** The rough opening of a door or window: its own values, else 1" doors / 1/2" windows, 1-2 trimmers and one king. */
export function roughOpening(o: Opening): RoughOpening {
  const door = atFloor(o);
  const side = num(o.roSide, 0, 12) ?? (door ? 1 : 0.5);
  const top = num(o.roTop, 0, 12) ?? side;
  const bottom = door ? 0 : num(o.roBottom, 0, 12) ?? 0.5;
  const trimmers = Math.round(num(o.trimmers, 0, 4) ?? (o.width > 72 ? 2 : 1));
  const kings = Math.round(num(o.kings, 0, 4) ?? 1);
  return {
    side,
    top,
    bottom,
    width: o.width + 2 * side,
    height: o.height + top + bottom,
    headerSize: o.headerSize && HEADER_SIZES.includes(o.headerSize) ? o.headerSize : null,
    trimmers,
    kings,
  };
}

/** Drop invalid rough opening / framing values (older or hand-edited files). */
export function sanitizeRough(o: Opening): void {
  for (const k of ['roSide', 'roTop', 'roBottom', 'trimmers', 'kings'] as const) {
    if (o[k] !== undefined && num(o[k], 0, k.startsWith('ro') ? 12 : 4) === null) delete o[k];
  }
  if (o.headerSize !== undefined && !HEADER_SIZES.includes(o.headerSize)) delete o.headerSize;
}
