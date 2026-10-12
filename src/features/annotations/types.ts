// Data for dimensions and annotations (text, rich text, callouts, markers,
// notes and note schedules, arrows, labels, north arrows, revision clouds).
// Everything is stored in plan inches and extends PlanData / PlanSettings
// by module augmentation with optional fields.

import type { EntityRef } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';

/** End marks on dimension lines, leaders and arrows. */
export type ArrowStyle = 'tick' | 'arrow' | 'open' | 'dot' | 'none';

export type DimKind = 'linear' | 'aligned' | 'horizontal' | 'vertical' | 'angular';

/** The tool that drew a dimension (Chief: its Locate settings and Status Bar name). */
export type DimTool = 'manual' | 'p2p' | 'end' | 'interior' | 'baseline' | 'running' | 'centerline' | 'angular' | 'auto-exterior' | 'auto-room';

/**
 * What a dimension point locates, so the dimension follows the model as it
 * changes (associative dimensions). Resolved by anchors.ts.
 *
 *  wend  the end of a wall run: walking from wall `w` toward its end `end`
 *        through straight continuations, on face `side` (+1 left of a->b,
 *        -1 right, 0 centerline); `off` is added after resolving.
 *  wpt   a point on wall `w`: `s` inches from end a, on face `side`.
 *  open  a door/window: centre or one side ('s0' nearer the wall's a end),
 *        moved `d` inches further out along the wall (rough opening).
 *  obj   a library object: local fractions (-1..1) of half its width/depth.
 *  cad   vertex `i` of a CAD shape (circles: 0 = centre).
 */
export type DimAnchor =
  | { k: 'wend'; w: string; end: 'a' | 'b'; side: -1 | 0 | 1; off?: Vec2 }
  | { k: 'wpt'; w: string; s: number; side: -1 | 0 | 1 }
  | { k: 'open'; o: string; at: 'c' | 's0' | 's1'; side: -1 | 0 | 1; d?: number }
  | { k: 'obj'; o: string; lx: number; ly: number }
  | { k: 'cad'; id: string; i: number };

/** Options of one dimension segment (Chief: SEGMENTS panel, Add Additional Text, label handles). */
export interface DimSegment {
  /** Leading and trailing text around the value. */
  lead?: string;
  trail?: string;
  /** Hide the value (the added text stays). */
  suppress?: boolean;
  /** Blank Segment: no label at all. */
  blank?: boolean;
  /** Label moved by its handle: offset from the automatic position, plan inches. */
  dx?: number;
  dy?: number;
  /** Label angle (radians) set by its rotate handle; absent = automatic. */
  angle?: number;
}

/** Options of one extension line, plus the segment that starts at its point (in measuring order). */
export interface DimExt {
  /** Marked as a Centerline (dashed, with the ℄ symbol). */
  center?: boolean;
  /** Gap from the marked object (overrides the default). */
  gap?: number;
  /** Length past the dimension line (overrides the default). */
  over?: number;
  /** The segment from this point to the next one along the line. */
  seg?: DimSegment;
}

/** Number format of dimension labels (Chief: PRIMARY / SECONDARY FORMAT panels). */
export interface DimFormat {
  /** 'default' follows Preferences (units). */
  units: 'default' | 'ft-in' | 'in' | 'ft' | 'mm' | 'cm' | 'm';
  /** Smallest fraction (1..128) for feet-inches and inches; 0 = Preferences. */
  fraction: number;
  /** Decimal places for decimal units. */
  decimals: number;
  /** Unit indicators (', ", mm...). */
  indicators: boolean;
  /** 0'-6" instead of 6". */
  leadingZeros: boolean;
  /** 12'-0" instead of 12'. */
  trailingZeros: boolean;
  /** Short segments in inches: 11" instead of 0'-11". */
  asInches: boolean;
  asInchesBelow: number;
  /** Angular dimensions: decimal places of degrees. */
  angleDecimals: number;
}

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
  /** Made by Auto Exterior / Auto Room Dimensions (replaced when they run again). */
  auto?: boolean;
  autoKind?: 'exterior' | 'interior' | 'room';
  /** Auto Room Dimensions: the room they measure (its tag or auto id) and a point inside it (Auto Refresh). */
  autoRoom?: string;
  autoAt?: Vec2;
  /** The tool that drew it. */
  tool?: DimTool;
  /** Running dimension: labels give the distance from the first point. */
  running?: boolean;
  /** Display Wall Widths (default true; Interior Dimensions false). */
  wallWidths?: boolean;
  /** Overrides of the plan's dimension defaults. */
  arrow?: ArrowStyle;
  arrowSize?: number;
  textSize?: number;
  textPos?: 'above' | 'centered' | 'below';
  color?: string;
  weight?: number;
  /** Layer (default dimensions / dimensions-auto). */
  layer?: string;
  /** Primary / secondary format overrides (Use Default Formatting unchecked). */
  fmt?: Partial<DimFormat>;
  fmt2?: Partial<DimFormat> & { on?: boolean };
  /** What each point locates, indexed [a, ...mid, b, c]. */
  anchors?: (DimAnchor | null)[];
  /** Extension and segment options, indexed like the points. */
  exts?: (DimExt | null)[];
}

interface AnnoBase {
  id: string;
  levelId: string;
  color?: string;
  /** Layer (default per kind). */
  layer?: string;
}

/** A leader attached to a text: from the text toward `pts[pts.length - 1]` (the arrow tip). */
export interface TextLeader {
  /** Bends and the tip (the attachment point on the text is computed). */
  pts: Vec2[];
  head: ArrowStyle;
  curved?: boolean;
}

/** Character formatting a Text Style supplies (Chief: TEXT STYLE panel). */
export interface TextStyleProps {
  /** Character height in plan inches. */
  size: number;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  color?: string;
  /** Background fill behind the text (absent = transparent). */
  fill?: string;
}

/** A named Text Style (Default Settings > Text, Callouts and Markers > Text Styles). */
export interface TextStyle extends TextStyleProps {
  id: string;
  name: string;
}

export interface TextNote extends AnnoBase {
  kind: 'text';
  /** Anchor point: top-left / top-centre / top-right of the first line (by alignment). */
  at: Vec2;
  text: string;
  /** Character height in plan inches (an override of the text style when `style` is set). */
  size: number;
  /** Text Style id: its values apply where this object has none of its own. */
  style?: string;
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
  fill?: string;
  align?: 'left' | 'center' | 'right';
  /** Radians, clockwise on screen. */
  angle?: number;
  /** Rich Text: wraps inside this width (plan inches). */
  rich?: boolean;
  width?: number;
  /** Display Border (a box around the text). */
  border?: boolean;
  /** Arrows attached to the text (Leader Line, Text Line with Arrow, Add an Arrow). */
  leaders?: TextLeader[];
}

export type CalloutShape = 'box' | 'circle' | 'bubble' | 'hexagon';

export interface CalloutNote extends AnnoBase {
  kind: 'callout';
  /** Centre of the callout. */
  at: Vec2;
  /** End of the leader (arrow point); equal to `at` for no leader. */
  tip: Vec2;
  /** Upper text (detail number). */
  text: string;
  /** Lower text (sheet / page number); when set the shape is split in two. */
  lower?: string;
  size: number;
  shape: CalloutShape;
  arrow?: ArrowStyle;
  bold?: boolean;
  /** Cross-section "hat": an arrow wedge on the shape pointing this way (radians). */
  hat?: number;
  /** Linked callout: the layout page whose number the lower text shows. */
  linkPage?: string;
}

export type MarkerStyle = 'point' | 'boring' | 'level' | 'target';

/** Chief's Marker tool: Point Markers, Test Borings and Level Lines. */
export interface MarkerNote extends AnnoBase {
  kind: 'marker';
  at: Vec2;
  style: MarkerStyle;
  /** Label (e.g. "B-1", "T.O. PLATE"). */
  text?: string;
  /** Second line (e.g. an elevation). */
  lower?: string;
  /** Symbol size in plan inches. */
  size: number;
  /** Level Lines: length of the line. */
  length?: number;
}

/** A Note: a numbered callout tied to the Note Schedule. */
export interface NoteNote extends AnnoBase {
  kind: 'note';
  at: Vec2;
  /** Leader tip (equal to `at` for no leader). */
  tip: Vec2;
  /** The note's text (listed in the Note Schedule). */
  text: string;
  /** Note Type (Note Type Management). */
  type?: string;
  /** Number shown in the symbol (assigned in placing order; can be fixed). */
  num?: number;
  size: number;
}

/** A Note Schedule: a table of the plan's notes. */
export interface NoteSchedule extends AnnoBase {
  kind: 'note-schedule';
  /** Top-left corner. */
  at: Vec2;
  title?: string;
  size: number;
  /** Only notes of this type ('' or absent = all). */
  type?: string;
  /** Notes from every floor (else only this floor's). */
  allFloors?: boolean;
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

export type Annotation = TextNote | CalloutNote | MarkerNote | NoteNote | NoteSchedule | ArrowNote | NorthArrow | RevisionCloud | LabelNote;
export type AnnotationKind = Annotation['kind'];

/** How a dimension tool locates objects (Chief: the LOCATE panels of Dimension Defaults). */
export interface LocateSettings {
  /** Walls: located at their surfaces, or not at all. */
  walls: 'surfaces' | 'none';
  /** Exterior walls: primary (outside) and secondary (inside) side. */
  extPrimary: boolean;
  extSecondary: boolean;
  /** Interior walls: primary (left / bottom) and secondary (right / top) side, and centers. */
  intPrimary: boolean;
  intSecondary: boolean;
  intCenters: boolean;
  /** Display Wall Widths: show the segments that measure a wall's thickness. */
  wallWidths: boolean;
  /** Doors and windows. */
  openings: boolean;
  openSides: boolean;
  openCenters: boolean;
  openRough: boolean;
  /** Cabinets, fixtures, furniture and other library objects. */
  objects: boolean;
  objSides: boolean;
  objCenters: boolean;
  /** CAD: lines perpendicular to the dimension, and ends/corners. */
  cad: boolean;
  cadLines: boolean;
  cadEnds: boolean;
}

export type LocateTool = 'manual' | 'end' | 'centerline' | 'interior' | 'autoExterior' | 'autoRoom';

/** Plan-wide dimension defaults (Default Settings > Dimension > Dimensions). */
export interface DimStyle {
  /** Character height of dimension numbers, plan inches. */
  textSize: number;
  arrow: ArrowStyle;
  /** Arrow size in plan inches (0 = from the character height). */
  arrowSize: number;
  /** Gap between the located object and the start of its extension line. */
  extGap: number;
  /** How far extension lines run past the dimension line. */
  extOver: number;
  /** Auto exterior dimensions: distance from the building to the first row. */
  firstOffset: number;
  /** Distance between rows of auto dimensions. */
  separation: number;
  /** Line colour. */
  color: string;
  /** Line weight (px). */
  weight: number;
  // GENERAL
  /** How far manually drawn dimensions reach to locate objects. */
  reach: number;
  /** Distance between Baseline Dimension lines. */
  baselineSep: number;
  rounding: 'grid' | 'distance';
  /** Rounded Value Indicators. */
  roundPlus: boolean;
  roundTilde: boolean;
  textPos: 'above' | 'centered' | 'below';
  /** Leader lines for offset labels. */
  leader: 'none' | 'straight' | 'square';
  leaderArrow: boolean;
  // SETUP AUTOMATIC
  /** Where the First Line Offset is measured from. */
  offsetFrom: 'surface' | 'center';
  /** Walls set back further than this get their own rows. */
  extReach: number;
  /** Minimum room area (sq in) for Auto Exterior / Auto Room Dimensions. */
  minArea: number;
  overall: boolean;
  inner: boolean;
  /** Regenerate Auto Exterior Dimensions after model changes. */
  autoRefresh: boolean;
  /** Auto Room Dimensions. */
  roomMinArea: number;
  roomOverall: boolean;
  roomLinePos: 'inside' | 'outside';
  roomOffset: number;
  roomAutoRefresh: boolean;
  // SETUP TEMPORARY
  tempRowLimit: number;
  tempReach: number;
  tempWalls: 'surfaces' | 'centers';
  // LOCATE panels
  locate: Record<LocateTool, LocateSettings>;
  // PRIMARY / SECONDARY FORMAT
  fmt: DimFormat;
  fmt2: DimFormat & { on: boolean };
  // EXTENSIONS
  extMode: 'gap' | 'toward';
  /** Length towards the marked object (extMode 'toward'). */
  extToward: number;
  autoCenter: boolean;
  centerSameAngle: boolean;
  centerOffset: number;
  // TEXT STYLE
  textBold: boolean;
  textItalic: boolean;
  textColor: string;
  /** Labels filled with the background colour. */
  textFill: boolean;
  // LAYER
  layer: string;
}

export const DEFAULT_FORMAT: DimFormat = {
  units: 'default',
  fraction: 0,
  decimals: 0,
  indicators: true,
  leadingZeros: false,
  trailingZeros: true,
  asInches: false,
  asInchesBelow: 12,
  angleDecimals: 1,
};

const LOCATE_ALL: LocateSettings = {
  walls: 'surfaces',
  extPrimary: true,
  extSecondary: true,
  intPrimary: true,
  intSecondary: true,
  intCenters: false,
  wallWidths: true,
  openings: true,
  openSides: false,
  openCenters: true,
  openRough: false,
  objects: true,
  objSides: true,
  objCenters: false,
  cad: true,
  cadLines: true,
  cadEnds: false,
};

export const DEFAULT_LOCATE: Record<LocateTool, LocateSettings> = {
  manual: { ...LOCATE_ALL },
  end: { ...LOCATE_ALL },
  centerline: { ...LOCATE_ALL, walls: 'none', extPrimary: false, extSecondary: false, intPrimary: false, intSecondary: false, intCenters: true, objSides: false, objCenters: true, cadLines: false, cadEnds: false },
  interior: { ...LOCATE_ALL, extPrimary: false, wallWidths: false, openings: false, objects: false, cad: false },
  autoExterior: { ...LOCATE_ALL, extSecondary: false, intPrimary: false, intSecondary: false, intCenters: true, objects: false, cad: false },
  autoRoom: { ...LOCATE_ALL, extPrimary: false, wallWidths: false, openSides: true, openCenters: false, objects: false, cad: false },
};

export const DEFAULT_DIM_STYLE: DimStyle = {
  textSize: 6,
  arrow: 'tick',
  arrowSize: 0,
  extGap: 3,
  extOver: 3,
  firstOffset: 40,
  separation: 20,
  color: '#22211e',
  weight: 0.75,
  reach: 24,
  baselineSep: 16,
  rounding: 'grid',
  roundPlus: false,
  roundTilde: false,
  textPos: 'above',
  leader: 'straight',
  leaderArrow: false,
  offsetFrom: 'surface',
  extReach: 120,
  minArea: 144,
  overall: true,
  inner: true,
  autoRefresh: true,
  roomMinArea: 20 * 144,
  roomOverall: false,
  roomLinePos: 'inside',
  roomOffset: 18,
  roomAutoRefresh: true,
  tempRowLimit: 1,
  tempReach: 600,
  tempWalls: 'surfaces',
  locate: DEFAULT_LOCATE,
  fmt: DEFAULT_FORMAT,
  fmt2: { ...DEFAULT_FORMAT, units: 'mm', on: false },
  extMode: 'gap',
  extToward: 12,
  autoCenter: true,
  centerSameAngle: false,
  centerOffset: 2,
  textBold: false,
  textItalic: false,
  textColor: '',
  textFill: true,
  layer: 'dimensions',
};

export interface TextDefaults {
  /** Character height of new text (legacy; the Default text style's size). */
  size: number;
  /** Text Style of new text, callouts and markers. */
  style?: string;
  align?: 'left' | 'center' | 'right';
  /** Arrow of new text arrows and leader lines. */
  arrow?: ArrowStyle;
  /** Callouts. */
  calloutShape?: CalloutShape;
  /** Rich text: the default box width. */
  richWidth?: number;
  /** Markers: the type of new markers. */
  markerStyle?: MarkerStyle;
}

export const TEXT_SIZES: { value: number; label: string }[] = [
  { value: 4.5, label: 'Small' },
  { value: 6, label: 'Medium' },
  { value: 9, label: 'Large' },
  { value: 12, label: 'Title' },
];

/** The text styles a new plan has (Chief: Saved Text Styles). */
export const DEFAULT_TEXT_STYLES: TextStyle[] = [
  { id: 'default', name: 'Default', size: 6 },
  { id: 'small', name: 'Small', size: 4.5 },
  { id: 'large', name: 'Large', size: 9 },
  { id: 'title', name: 'Title', size: 12, bold: true },
];

/** Note types (Note Type Management). */
export interface NoteType {
  id: string;
  name: string;
  /** Symbol around the number. */
  shape: CalloutShape;
}

export const DEFAULT_NOTE_TYPES: NoteType[] = [
  { id: 'general', name: 'General', shape: 'hexagon' },
  { id: 'construction', name: 'Construction', shape: 'circle' },
  { id: 'electrical', name: 'Electrical', shape: 'box' },
];

declare module '../../core/model' {
  interface PlanData {
    dimensions?: Dimension[];
    annotations?: Annotation[];
  }
  interface PlanSettings {
    dimStyle?: DimStyle;
    textDefaults?: TextDefaults;
    textStyles?: TextStyle[];
    noteTypes?: NoteType[];
    /** Auto Exterior / Room Dimensions: the model signature they were made for, per level (Auto Refresh). */
    autoDimSig?: Record<string, string>;
  }
}

/** Entity type id (registerEntityType) of each annotation kind. */
export const ENTITY_OF: Record<AnnotationKind, string> = {
  text: 'text',
  callout: 'callout',
  marker: 'marker',
  note: 'note',
  'note-schedule': 'note-schedule',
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
  marker: 'text',
  note: 'text',
  'note-schedule': 'text',
  label: 'text',
  arrow: 'annotations',
  north: 'annotations',
  cloud: 'annotations',
};

export const ANNO_COLOR = '#22211e';
