// CAD linework drawn in the plan: lines, polylines (rectangles are closed
// polylines), circles and three-point arcs, with stroke colour, weight and
// line style, and an optional fill for closed shapes.

import type { Vec2 } from '../../core/geometry';

export type CadKind = 'line' | 'polyline' | 'circle' | 'arc';
export type CadDash = 'solid' | 'dashed' | 'dotted' | 'center' | 'hidden';

export interface CadShape {
  id: string;
  levelId: string;
  kind: CadKind;
  /**
   * line: [a, b]; polyline: vertices; circle: [centre];
   * arc: [start, a point on the arc, end].
   */
  pts: Vec2[];
  /** Polylines: closed outline. */
  closed?: boolean;
  /** Circles: radius. */
  r?: number;
  /** Drawn with the Rectangle tool (shown as "Rectangle"). */
  rect?: boolean;
  color?: string;
  /** Line weight in px (prints as weight × 0.25 mm). */
  weight?: number;
  dash?: CadDash;
  /** Fill colour of closed shapes; absent = no fill. */
  fill?: string;
}

declare module '../../core/model' {
  interface PlanData {
    cadShapes?: CadShape[];
  }
}

export const CAD_COLOR = '#2b2a26';

/** Dash patterns in screen px. */
export const DASHES: Record<CadDash, number[] | undefined> = {
  solid: undefined,
  dashed: [9, 5],
  dotted: [1.5, 3],
  center: [16, 4, 3, 4],
  hidden: [5, 4],
};

export const DASH_OPTIONS: { value: CadDash; label: string }[] = [
  { value: 'solid', label: 'Solid' },
  { value: 'dashed', label: 'Dashed' },
  { value: 'dotted', label: 'Dotted' },
  { value: 'center', label: 'Centerline' },
  { value: 'hidden', label: 'Hidden' },
];

export const WEIGHT_OPTIONS: { value: string; label: string }[] = [
  { value: '0.5', label: 'Fine (0.5)' },
  { value: '0.75', label: 'Thin (0.75)' },
  { value: '1', label: 'Medium (1)' },
  { value: '1.5', label: 'Heavy (1.5)' },
  { value: '2', label: 'Bold (2)' },
  { value: '3', label: 'Extra bold (3)' },
];
