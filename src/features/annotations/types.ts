// Data for dimensions and annotations (text, callouts, arrows, labels, north
// arrows, revision clouds). Everything is stored in plan inches and extends
// PlanData / PlanSettings by module augmentation with optional fields.

import type { EntityRef } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';

/** End marks on dimension lines, leaders and arrows. */
export type ArrowStyle = 'tick' | 'arrow' | 'open' | 'dot' | 'none';

export type DimKind = 'linear' | 'aligned' | 'horizontal' | 'vertical' | 'angular';

/**
 * What a dimension point locates, so the dimension follows the model as it
 * changes (associative dimensions). Resolved by anchors.ts.
 *
 *  wend  the end of a wall run: walking from wall `w` toward its end `end`
 *        through straight continuations, on face `side` (+1 left of a->b,
 *        -1 right, 0 centerline); `off` is added after resolving.
 *  wpt   a point on wall `w`: `s` inches from end a, on face `side`.
 *  open  a door/window: centre or one side ('s0' nearer the wall's a end).
 *  obj   a library object: local fractions (-1..1) of half its width/depth.
 *  cad   vertex `i` of a CAD shape (circles: 0 = centre).
 */
export type DimAnchor =
  | { k: 'wend'; w: string; end: 'a' | 'b'; side: -1 | 0 | 1; off?: Vec2 }
  | { k: 'wpt'; w: string; s: number; side: -1 | 0 | 1 }
  | { k: 'open'; o: string; at: 'c' | 's0' | 's1'; side: -1 | 0 | 1 }
  | { k: 'obj'; o: string; lx: number; ly: number }
  | { k: 'cad'; id: string; i: number };

export interface Dimension {
  id: string;
  levelId: string;
  /** First and last located points (angular: points on the two rays). */
  a: Vec2;
  b: Vec2;
  /** Located points between a and b (a dimension string). */
  mid?: Vec2[];
  /**
   * Signed distance of the dimension line from `a`, measured along the
   * left normal of the measuring axis. Angular: the arc radius.
   */
  offset: number;
  kind: DimKind;
  /** Measuring direction (radians) of a 'linear' dimension; 0 = horizontal. */
  dir?: number;
  /** Angular dimensions: the vertex. */
  c?: Vec2;
  /** Replaces the measured text; "<>" inserts the measured value. */
  textOverride?: string;
  /** Made by Auto Exterior / Auto Interior Dimensions (replaced when they run again). */
  auto?: boolean;
  autoKind?: 'exterior' | 'interior';
  /** Overrides of the plan's dimension defaults. */
  arrow?: ArrowStyle;
  textSize?: number;
  /** What each point locates, indexed [a, ...mid, b, c]. */
  anchors?: (DimAnchor | null)[];
}

interface AnnoBase {
  id: string;
  levelId: string;
  color?: string;
}

export interface TextNote extends AnnoBase {
  kind: 'text';
  /** Anchor point: top-left / top-centre / top-right of the first line (by alignment). */
  at: Vec2;
  text: string;
  /** Character height in plan inches. */
  size: number;
  bold?: boolean;
  italic?: boolean;
  align?: 'left' | 'center' | 'right';
  /** Radians, clockwise on screen. */
  angle?: number;
}

export type CalloutShape = 'box' | 'circle' | 'bubble' | 'hexagon';

export interface CalloutNote extends AnnoBase {
  kind: 'callout';
  /** Centre of the box. */
  at: Vec2;
  /** End of the leader (arrow point). */
  tip: Vec2;
  text: string;
  size: number;
  shape: CalloutShape;
  arrow?: ArrowStyle;
  bold?: boolean;
}

export interface ArrowNote extends AnnoBase {
  kind: 'arrow';
  /** From the tail to the head. */
  pts: Vec2[];
  head: ArrowStyle;
  tail?: ArrowStyle;
  /** Draw a smooth curve through the points. */
  curved?: boolean;
  /** Line weight in px. */
  weight?: number;
  /** Arrowhead length in plan inches. */
  size?: number;
}

export type NorthStyle = 'classic' | 'compass' | 'simple';

export interface NorthArrow extends AnnoBase {
  kind: 'north';
  at: Vec2;
  /** Overall diameter in plan inches. */
  size: number;
  style: NorthStyle;
}

export interface RevisionCloud extends AnnoBase {
  kind: 'cloud';
  /** Closed outline. */
  pts: Vec2[];
  /** Typical arc (scallop) length in plan inches. */
  arc: number;
  weight?: number;
  /** Revision number shown in a delta triangle. */
  tag?: string;
}

export interface LabelNote extends AnnoBase {
  kind: 'label';
  /** The labelled entity. */
  target: EntityRef;
  /** Centre of the label text. */
  at: Vec2;
  /** Where the leader points (kept up to date while the target exists). */
  tip: Vec2;
  /** Replaces the entity's name. */
  text?: string;
  size: number;
  arrow?: ArrowStyle;
}

export type Annotation = TextNote | CalloutNote | ArrowNote | NorthArrow | RevisionCloud | LabelNote;
export type AnnotationKind = Annotation['kind'];

/** Plan-wide dimension defaults (Default Settings > Dimensions). */
export interface DimStyle {
  /** Character height of dimension numbers, plan inches. */
  textSize: number;
  arrow: ArrowStyle;
  /** Gap between the located object and the start of its extension line. */
  extGap: number;
  /** How far extension lines run past the dimension line. */
  extOver: number;
  /** Auto exterior dimensions: distance from the building to the first row. */
  firstOffset: number;
  /** Distance between rows of auto dimensions. */
  separation: number;
  color: string;
}

export const DEFAULT_DIM_STYLE: DimStyle = {
  textSize: 6,
  arrow: 'tick',
  extGap: 3,
  extOver: 3,
  firstOffset: 40,
  separation: 20,
  color: '#22211e',
};

export interface TextDefaults {
  size: number;
}

export const TEXT_SIZES: { value: number; label: string }[] = [
  { value: 4.5, label: 'Small' },
  { value: 6, label: 'Medium' },
  { value: 9, label: 'Large' },
  { value: 12, label: 'Title' },
];

declare module '../../core/model' {
  interface PlanData {
    dimensions?: Dimension[];
    annotations?: Annotation[];
  }
  interface PlanSettings {
    dimStyle?: DimStyle;
    textDefaults?: TextDefaults;
  }
}

/** Entity type id (registerEntityType) of each annotation kind. */
export const ENTITY_OF: Record<AnnotationKind, string> = {
  text: 'text',
  callout: 'callout',
  arrow: 'arrow',
  north: 'north-arrow',
  cloud: 'revision-cloud',
  label: 'label',
};

export const KIND_OF_ENTITY: Record<string, AnnotationKind> = Object.fromEntries(Object.entries(ENTITY_OF).map(([k, v]) => [v, k as AnnotationKind]));

/** Plan layer of each annotation kind. */
export const LAYER_OF: Record<AnnotationKind, string> = {
  text: 'text',
  callout: 'text',
  label: 'text',
  arrow: 'annotations',
  north: 'annotations',
  cloud: 'annotations',
};

export const ANNO_COLOR = '#22211e';
