// Paper sizes, drawing scales and scale fitting for layout sheets. Pure (no DOM).
// Sheet coordinates are paper inches with the origin at the top-left corner
// and y running down the page.

export type PaperId = 'letter' | 'legal' | 'tabloid' | 'arch-c' | 'arch-d' | 'arch-e' | 'a4' | 'a3' | 'a2' | 'a1';
export type Orientation = 'landscape' | 'portrait';

export interface Paper {
  id: PaperId;
  label: string;
  /** Portrait width and height in inches. */
  w: number;
  h: number;
  metric: boolean;
}

const mm = (n: number): number => n / 25.4;

export const PAPERS: Paper[] = [
  { id: 'letter', label: 'Letter (8½" × 11")', w: 8.5, h: 11, metric: false },
  { id: 'legal', label: 'Legal (8½" × 14")', w: 8.5, h: 14, metric: false },
  { id: 'tabloid', label: 'Tabloid (11" × 17")', w: 11, h: 17, metric: false },
  { id: 'arch-c', label: 'ARCH C (18" × 24")', w: 18, h: 24, metric: false },
  { id: 'arch-d', label: 'ARCH D (24" × 36")', w: 24, h: 36, metric: false },
  { id: 'arch-e', label: 'ARCH E (36" × 48")', w: 36, h: 48, metric: false },
  { id: 'a4', label: 'A4 (210 × 297 mm)', w: mm(210), h: mm(297), metric: true },
  { id: 'a3', label: 'A3 (297 × 420 mm)', w: mm(297), h: mm(420), metric: true },
  { id: 'a2', label: 'A2 (420 × 594 mm)', w: mm(420), h: mm(594), metric: true },
  { id: 'a1', label: 'A1 (594 × 841 mm)', w: mm(594), h: mm(841), metric: true },
];

export const DEFAULT_PAPER: PaperId = 'arch-d';

export function paperById(id: string): Paper {
  return PAPERS.find((p) => p.id === id) ?? PAPERS.find((p) => p.id === DEFAULT_PAPER)!;
}

export function isPaperId(id: unknown): id is PaperId {
  return typeof id === 'string' && PAPERS.some((p) => p.id === id);
}

/** Sheet width and height in inches for a paper in an orientation. */
export function sheetSize(paper: string, orientation: Orientation): { w: number; h: number } {
  const p = paperById(paper);
  return orientation === 'landscape' ? { w: p.h, h: p.w } : { w: p.w, h: p.h };
}

// ---------------------------------------------------------------------------
// Scales

export interface DrawingScale {
  id: string;
  /** "1/4" = 1'-0"", "1:50". */
  label: string;
  /** Paper inches per plan inch. */
  ratio: number;
  metric: boolean;
}

const imperial = (id: string, num: number, den: number, label: string): DrawingScale => ({ id, label, ratio: num / den / 12, metric: false });
const metric = (n: number): DrawingScale => ({ id: `1:${n}`, label: `1:${n}`, ratio: 1 / n, metric: true });

/** Standard drawing scales, smallest to largest within each system. */
export const SCALES: DrawingScale[] = [
  imperial('1/16', 1, 16, '1/16" = 1\'-0"'),
  imperial('3/32', 3, 32, '3/32" = 1\'-0"'),
  imperial('1/8', 1, 8, '1/8" = 1\'-0"'),
  imperial('3/16', 3, 16, '3/16" = 1\'-0"'),
  imperial('1/4', 1, 4, '1/4" = 1\'-0"'),
  imperial('3/8', 3, 8, '3/8" = 1\'-0"'),
  imperial('1/2', 1, 2, '1/2" = 1\'-0"'),
  imperial('3/4', 3, 4, '3/4" = 1\'-0"'),
  imperial('1', 1, 1, '1" = 1\'-0"'),
  metric(200),
  metric(100),
  metric(50),
  metric(20),
];

export const DEFAULT_SCALE = '1/4';

export function scaleById(id: string): DrawingScale {
  return SCALES.find((s) => s.id === id) ?? SCALES.find((s) => s.id === DEFAULT_SCALE)!;
}

export function isScaleId(id: unknown): boolean {
  return typeof id === 'string' && SCALES.some((s) => s.id === id);
}

/**
 * The largest standard scale at which a plan extent (plan inches) fits a frame
 * (paper inches). `max` caps the scale (e.g. 1/4" = 1' for floor plans);
 * when nothing fits, the smallest scale of the system is returned.
 */
export function fitScale(planW: number, planH: number, frameW: number, frameH: number, opts: { metric?: boolean; max?: string } = {}): DrawingScale {
  const list = SCALES.filter((s) => s.metric === !!opts.metric).sort((a, b) => a.ratio - b.ratio);
  const cap = opts.max ? scaleById(opts.max) : null;
  let best = list[0];
  for (const s of list) {
    if (cap && cap.metric === s.metric && s.ratio > cap.ratio + 1e-12) break;
    if (planW * s.ratio <= frameW + 1e-9 && planH * s.ratio <= frameH + 1e-9) best = s;
  }
  return best;
}

/** Display-list pixels on paper: core draws 1 px lines as 0.25 mm when printed. */
export const MM_PER_PX = 0.25;
/** Paper inches per display-list pixel. */
export const PX_IN = MM_PER_PX / 25.4;
/** Display-list pixels per paper inch (101.6). */
export const PX_PER_PAPER_INCH = 1 / PX_IN;

/**
 * The zoom (pixels per plan inch) to pass to buildDisplayList for a sheet
 * scale, so pixel-sized marks come out at their printed size.
 */
export function zoomForScale(ratio: number): number {
  return ratio * PX_PER_PAPER_INCH;
}
