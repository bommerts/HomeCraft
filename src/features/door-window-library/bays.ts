// Bay, box and bow windows [M p.604-605, p.634-642]: the unit's plan shape
// (Bay Angle for bays and boxes, Quantity for bows, Depth) and its component
// windows. Chief builds a bay from component Standard Windows whose type and
// size follow the space available; here each section carries one component
// of the unit's Center or Side type (double hung, casement, fixed...), which
// the 3D model, the plan labels ("Show Component Labels") and the window
// schedule use.

import type { Vec2 } from '../../core/geometry';
import type { Opening } from '../../core/model';
import { windowLabel } from './shapes';
import type { Family } from './styles';
import { BAY_LABEL_OPTIONS, BAY_UNIT_OPTIONS, type BayLabel, type BayUnit } from './types';

export { BAY_LABEL_OPTIONS, BAY_UNIT_OPTIONS, type BayLabel, type BayUnit };

/** The window family a component type is built and labelled as. */
export const UNIT_FAMILY: Record<BayUnit, Family> = {
  fixed: 'win-fixed',
  'double-hung': 'double-hung',
  'single-hung': 'single-hung',
  casement: 'casement',
  awning: 'awning',
};

/** The library style a component is scheduled as. */
export const UNIT_STYLE: Record<BayUnit, string> = {
  fixed: 'window-fixed',
  'double-hung': 'double-hung',
  'single-hung': 'window-single-hung',
  casement: 'window-casement',
  awning: 'window-awning',
};

/** Bays and boxes have side angles (Chief: 45° and 90°); bows a number of sections. */
export const hasBayAngle = (fam: string): boolean => fam === 'bay' || fam === 'box';

/** Bays, boxes and bows are built from component windows (garden windows are one unit). */
export const hasComponents = (fam: string): boolean => fam === 'bay' || fam === 'box' || fam === 'bow';

export function defaultBayAngle(fam: string): number {
  return fam === 'bay' ? 45 : 90;
}

/**
 * Plan polyline of a projecting unit in the exterior-positive frame: (x, z) as
 * Vec2(x, y = z), from the wall's outside face (y = h) out to the unit and back.
 * Bays and boxes: three sections, the sides at `angle` to the wall (90° = box);
 * the sides' run along the wall is kept so the front is at least a foot wide.
 */
export function bayPolyline(family: string, W: number, h: number, depth: number, sections: number, angle = defaultBayAngle(family)): Vec2[] {
  const d = Math.max(4, depth);
  if (family === 'bow') {
    const n = Math.max(2, Math.min(12, sections));
    if (W <= 4) {
      const pts: Vec2[] = [];
      for (let i = 0; i <= n; i++) pts.push({ x: -W / 2 + (W * i) / n, y: h });
      return pts;
    }
    const P = Math.max(0.25, Math.min(d, W / 2 - 1));
    const R = (W * W) / 4 / (2 * P) + P / 2;
    const cz = h + P - R;
    const a0 = Math.atan2(h - cz, -W / 2);
    const a1 = Math.atan2(h - cz, W / 2);
    const pts: Vec2[] = [];
    for (let i = 0; i <= n; i++) {
      const a = a0 + ((a1 - a0) * i) / n;
      pts.push({ x: R * Math.cos(a), y: cz + R * Math.sin(a) });
    }
    pts[0] = { x: -W / 2, y: h };
    pts[n] = { x: W / 2, y: h };
    return pts;
  }
  const a = (Math.max(15, Math.min(90, angle)) * Math.PI) / 180;
  const maxRun = Math.max(0, (W - 12) / 2);
  let run = a >= Math.PI / 2 - 1e-6 ? 0 : d / Math.tan(a);
  let dd = d;
  if (run > maxRun) {
    run = maxRun;
    dd = run * Math.tan(a);
  }
  return [
    { x: -W / 2, y: h },
    { x: -W / 2 + run, y: h + dd },
    { x: W / 2 - run, y: h + dd },
    { x: W / 2, y: h },
  ];
}

/** What a bay needs to lay out its components (an opening's resolved options). */
export interface BayOptions {
  bayDepth: number;
  bowSections: number;
  bayAngle: number;
  bayCenter: BayUnit;
  baySides: BayUnit;
}

export interface BayComponent {
  /** Section index, 0 at the wall's end a side. */
  i: number;
  /** Section ends in the exterior-positive frame (see bayPolyline). */
  a: Vec2;
  b: Vec2;
  /** Section length and the component window's width (less corner posts). */
  length: number;
  width: number;
  unit: BayUnit;
  /** An end section (the Side type). */
  end: boolean;
}

/** Corner post half-width between sections, and the end margin against the wall. */
export const BAY_POST = 1.75;
export const BAY_END = 0.5;

/** The sections of a bay, box or bow window with their component windows. */
export function bayComponents(fam: string, W: number, h: number, r: BayOptions): BayComponent[] {
  if (!hasComponents(fam)) return [];
  const pts = bayPolyline(fam, W, h, r.bayDepth, r.bowSections, r.bayAngle);
  const n = pts.length - 1;
  const out: BayComponent[] = [];
  for (let i = 0; i < n; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    const length = Math.hypot(b.x - a.x, b.y - a.y);
    const end = n >= 3 && (i === 0 || i === n - 1);
    const width = length - (i === 0 ? BAY_END : BAY_POST) - (i === n - 1 ? BAY_END : BAY_POST);
    // A box's sides shrink to nothing when its angle leaves no room: no component there.
    if (width < 6) continue;
    out.push({ i, a, b, length, width, unit: end ? r.baySides : r.bayCenter, end });
  }
  return out;
}

/** A component's automatic label ("2046 DH"). */
export function componentLabel(c: BayComponent, height: number): string {
  return windowLabel(Math.round(c.width), height, UNIT_FAMILY[c.unit]);
}

/** Can any component be shown open (in 3D; in plan only casements draw a swing)? */
export function bayOperable(fam: string, r: Pick<BayOptions, 'bayCenter' | 'baySides' | 'bowSections'>, view: '2d' | '3d'): boolean {
  if (!hasComponents(fam)) return false;
  const units = fam === 'bow' && r.bowSections < 3 ? [r.bayCenter] : [r.bayCenter, r.baySides];
  return units.some((u) => (view === '2d' ? u === 'casement' : u !== 'fixed'));
}

/** Pseudo-openings for a unit's components (schedules, component labels): ids are "<unit id>#<section>". */
export function componentOpenings(o: Opening, comps: BayComponent[], glazing: Pick<Opening, 'lites' | 'glass'> = {}): Opening[] {
  return comps.map((c) => ({
    id: `${o.id}#${c.i}`,
    wallId: o.wallId,
    kind: 'window',
    style: UNIT_STYLE[c.unit],
    offset: o.offset,
    width: Math.round(c.width),
    height: o.height,
    sill: o.sill,
    ...glazing,
  }));
}
