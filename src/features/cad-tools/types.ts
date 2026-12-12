// CAD linework drawn in the plan: lines, polylines (rectangles are closed
// polylines), circles, arcs, ellipses, splines and points, with line colour,
// weight and style, arrowheads on open ends, and an optional fill for closed
// shapes. Construction lines are lines on their own layer that can run to
// infinity. Defaults for new linework come from Default Settings > CAD.

import type { Vec2 } from '../../core/geometry';

export type CadKind = 'line' | 'polyline' | 'circle' | 'arc' | 'ellipse' | 'spline' | 'point';
export type CadDash = 'solid' | 'dashed' | 'dotted' | 'center' | 'hidden';
export type CadArrow = 'none' | 'arrow' | 'open' | 'dot' | 'tick';

export interface CadShape {
  id: string;
  levelId: string;
  kind: CadKind;
  /**
   * line: [a, b]; polyline: vertices; circle and ellipse: [centre];
   * arc: [start, a point on the arc, end]; spline: control points it
   * passes through; point: [p].
   */
  pts: Vec2[];
  /** Polylines and splines: closed outline. */
  closed?: boolean;
  /** Circles: radius. */
  r?: number;
  /** Ellipses: semi-axes and rotation (radians). */
  rx?: number;
  ry?: number;
  rot?: number;
  /** Ellipses drawn with the Oval tool (rounded ends). */
  oval?: boolean;
  /** Drawn with the Rectangular Polyline tool (shown as "Rectangle"); `box` = Chief's Box (keeps right angles). */
  rect?: boolean;
  box?: boolean;
  /** Picture in plan.textures shown within a rectangular outline. */
  imageId?: string;
  /** A Construction Line (on the Construction Lines layer, optionally infinite). */
  construction?: boolean;
  infinite?: boolean;
  /** Point Markers: a label shown beside the point. */
  label?: string;
  color?: string;
  /** Line weight in px (prints as weight × 0.25 mm). */
  weight?: number;
  dash?: CadDash;
  /** Fill colour of closed shapes; absent = no fill. */
  fill?: string;
  /** Arrowheads at the start / end of open shapes. */
  arrowStart?: CadArrow;
  arrowEnd?: CadArrow;
  /** Layer (default 'cad', construction lines 'cad-construction'). */
  layer?: string;
}

/** Default Settings > CAD (General CAD, Arrows, Line Styles). */
export interface CadDefaults {
  color: string;
  weight: number;
  dash: CadDash;
  /** Fill of new closed shapes ('' = none). */
  fill: string;
  layer: string;
  /** Arrows: default heads and size (plan inches). */
  arrowStart: CadArrow;
  arrowEnd: CadArrow;
  arrowSize: number;
  /** Fillet radius and chamfer distances of the Fillet/Chamfer Lines edit tools. */
  filletRadius: number;
  chamfer: number;
  /** Offset distance of the Offset edit tool. */
  offset: number;
  /** New construction lines are infinite. */
  constructionInfinite: boolean;
}

export const DEFAULT_CAD: CadDefaults = {
  color: '#2b2a26',
  weight: 1,
  dash: 'solid',
  fill: '',
  layer: 'cad',
  arrowStart: 'none',
  arrowEnd: 'none',
  arrowSize: 9,
  filletRadius: 12,
  chamfer: 6,
  offset: 12,
  constructionInfinite: false,
};

declare module '../../core/model' {
  interface PlanData {
    cadShapes?: CadShape[];
  }
  interface PlanSettings {
    cadDefaults?: Partial<CadDefaults>;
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

export const ARROW_HEADS: { value: CadArrow; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'arrow', label: 'Filled arrow' },
  { value: 'open', label: 'Open arrow' },
  { value: 'dot', label: 'Dot' },
  { value: 'tick', label: 'Tick' },
];
