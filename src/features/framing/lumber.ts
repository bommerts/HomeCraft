// Lumber sizes, header sizing, stock lengths and precut studs. Pure data and
// helpers shared by the framing generators, the plan drawer and the estimator.

/** A framing member size: actual cross-section in inches. */
export interface LumberSize {
  id: string;
  /** Shown in labels and the materials list: '2x6', '11 7/8" I-joist'. */
  label: string;
  /** Actual thickness (the narrow face), e.g. 1.5. */
  width: number;
  /** Actual depth, e.g. 5.5 for a 2x6. */
  depth: number;
  /** Nominal dimensions for board-foot pricing. */
  nominal: [number, number];
  iJoist?: boolean;
}

const L = (id: string, depth: number, nominalDepth: number): LumberSize => ({
  id,
  label: id,
  width: 1.5,
  depth,
  nominal: [2, nominalDepth],
});

const I = (id: string, depth: number, label: string): LumberSize => ({ id, label, width: 2.5, depth, nominal: [2, depth], iJoist: true });

export const LUMBER: Record<string, LumberSize> = {
  '2x3': L('2x3', 2.5, 3),
  '2x4': L('2x4', 3.5, 4),
  '2x6': L('2x6', 5.5, 6),
  '2x8': L('2x8', 7.25, 8),
  '2x10': L('2x10', 9.25, 10),
  '2x12': L('2x12', 11.25, 12),
  'I-9.5': I('I-9.5', 9.5, '9 1/2" I-joist'),
  'I-11.875': I('I-11.875', 11.875, '11 7/8" I-joist'),
  'I-14': I('I-14', 14, '14" I-joist'),
  'I-16': I('I-16', 16, '16" I-joist'),
};

/** Dimensional lumber sizes from shallow to deep. */
export const LUMBER_ORDER = ['2x3', '2x4', '2x6', '2x8', '2x10', '2x12'];
export const IJOIST_ORDER = ['I-9.5', 'I-11.875', 'I-14', 'I-16'];

export function lumber(id: string | undefined): LumberSize {
  return (id && LUMBER[id]) || LUMBER['2x4'];
}

/** The next deeper dimensional size (hips, valleys and ridges are one size up from rafters). */
export function sizeUp(id: string): string {
  const i = LUMBER_ORDER.indexOf(id);
  if (i < 0) return id;
  return LUMBER_ORDER[Math.min(i + 1, LUMBER_ORDER.length - 1)];
}

/** The smallest dimensional size at least `depth` deep (the deepest when none is). */
export function sizeAtLeast(depth: number): string {
  for (const id of LUMBER_ORDER) if (LUMBER[id].depth >= depth - 1e-6) return id;
  return LUMBER_ORDER[LUMBER_ORDER.length - 1];
}

/** The deepest dimensional size that fits in `depth` (2x4 when none does). */
export function deepestFitting(depth: number): string {
  let best = '2x4';
  for (const id of LUMBER_ORDER) if (LUMBER[id].depth <= depth + 1e-6) best = id;
  return best;
}

/** A size from an actual depth (rafterDepth 7.25 -> 2x8, 11.875 -> 11 7/8" I-joist); nearest dimensional size otherwise. */
export function sizeForDepth(depth: number): string {
  for (const id of [...LUMBER_ORDER, ...IJOIST_ORDER]) if (Math.abs(LUMBER[id].depth - depth) < 0.06) return id;
  let best = LUMBER_ORDER[0];
  for (const id of LUMBER_ORDER) if (Math.abs(LUMBER[id].depth - depth) < Math.abs(LUMBER[best].depth - depth)) best = id;
  return best;
}

/** How far an automatic I-joist may reach into the subfloor zone (a nominal 12" floor takes Chief's 11 7/8" I-joists). */
export const IJOIST_TOLERANCE = 0.75;

/**
 * Joists for a floor structure of `floorThickness` under a 3/4" subfloor,
 * like Chief Architect's default floor (3/4" OSB over 11 7/8" I-joists): the
 * deepest I-joist of 11 7/8" or more that fits (within 3/4", so the default
 * 12" floor gets 11 7/8" I-joists), else the deepest dimensional lumber that
 * fits (a 10" floor gets 2x10s).
 */
export function autoJoistSize(floorThickness: number, subfloor = 0.75): string {
  const room = floorThickness - subfloor;
  let best: string | null = null;
  for (const id of IJOIST_ORDER) if (LUMBER[id].depth >= 11.875 && LUMBER[id].depth <= room + IJOIST_TOLERANCE + 1e-6) best = id;
  return best ?? deepestFitting(room);
}

/**
 * Typical maximum clear spans (inches) at 16" on centre, for the "long span"
 * hint in the Room Specification: floor joists at 40 psf live load (L/360,
 * #2 SPF), ceiling joists with no attic storage. A rule of thumb only.
 */
const SPAN_16: Record<string, { floor: number; ceiling: number }> = {
  '2x4': { floor: 0, ceiling: 138 },
  '2x6': { floor: 129, ceiling: 217 },
  '2x8': { floor: 170, ceiling: 286 },
  '2x10': { floor: 216, ceiling: 360 },
  '2x12': { floor: 263, ceiling: 420 },
  'I-9.5': { floor: 192, ceiling: 300 },
  'I-11.875': { floor: 234, ceiling: 360 },
  'I-14': { floor: 264, ceiling: 400 },
  'I-16': { floor: 288, ceiling: 440 },
};

/** Typical maximum span for a joist size and spacing (0 when unknown). */
export function typicalSpan(size: string, spacing: number, kind: 'floor' | 'ceiling'): number {
  const row = SPAN_16[size];
  if (!row) return 0;
  // Spans scale roughly with the inverse cube root of the load per joist.
  return row[kind] * Math.cbrt(16 / Math.max(8, spacing));
}

// ---------------------------------------------------------------------------
// Headers

export interface HeaderRow {
  /** Openings up to this width (inches) get this size. */
  upTo: number;
  size: string;
}

/** 2-2x6 up to 3', 2-2x8 to 4', 2-2x10 to 6', 2-2x12 beyond. */
export const DEFAULT_HEADER_TABLE: HeaderRow[] = [
  { upTo: 36, size: '2x6' },
  { upTo: 48, size: '2x8' },
  { upTo: 72, size: '2x10' },
  { upTo: 9999, size: '2x12' },
];

/** Header size for an opening width from a header table (rows sorted by upTo). */
export function headerSize(width: number, table: HeaderRow[] = DEFAULT_HEADER_TABLE): string {
  const rows = [...table].sort((a, b) => a.upTo - b.upTo);
  for (const r of rows) if (width <= r.upTo + 1e-6) return r.size;
  return rows.length ? rows[rows.length - 1].size : '2x12';
}

// ---------------------------------------------------------------------------
// Stock lengths

/** Precut stud lengths for 8', 9' and 10' walls. */
export const PRECUTS: { length: number; label: string; wall: string }[] = [
  { length: 92.625, label: '92 5/8"', wall: "8'" },
  { length: 104.625, label: '104 5/8"', wall: "9'" },
  { length: 116.625, label: '116 5/8"', wall: "10'" },
];

/** Smallest even stock length (8'..maxFeet) that is at least `inches` long, in feet; null if longer than maxFeet. */
export function stockFeet(inches: number, minFeet = 8, maxFeet = 20): number | null {
  for (let ft = minFeet; ft <= maxFeet; ft += 2) if (ft * 12 >= inches - 0.01) return ft;
  return null;
}

/**
 * Stock pieces for a member: one piece of the smallest even length 8'–20',
 * or several equal pieces when the member is longer than 20'.
 */
export function stockPieces(inches: number, minFeet = 8, maxFeet = 20): { feet: number; count: number } {
  const ft = stockFeet(inches, minFeet, maxFeet);
  if (ft !== null) return { feet: ft, count: 1 };
  const count = Math.ceil(inches / (maxFeet * 12));
  return { feet: stockFeet(inches / count, minFeet, maxFeet) ?? maxFeet, count };
}

/**
 * How a stud of `inches` is bought: the shortest precut (92 5/8" for 8'
 * walls, 104 5/8" for 9', 116 5/8" for 10') it can be cut from — jacks and
 * short studs come from the same precuts — else the shortest even stock length.
 */
export function studStock(inches: number): { label: string; code: string; length: number } {
  for (const p of PRECUTS) {
    if (inches <= p.length + 0.01) return { label: `${p.label} precut`, code: `pc${p.wall.replace("'", '')}`, length: p.length };
  }
  const { feet } = stockPieces(inches);
  return { label: `${feet}'`, code: `${feet}`, length: feet * 12 };
}

/** Board feet of a piece. I-joists price by length, so they report linear feet / 12. */
export function boardFeet(size: LumberSize, inches: number): number {
  if (size.iJoist) return inches / 12;
  return (size.nominal[0] * size.nominal[1] * (inches / 12)) / 12;
}

/** Nominal size label for an opening header: "2-2x10". */
export function headerLabel(plies: number, size: string): string {
  return `${plies}-${size}`;
}
