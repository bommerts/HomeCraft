// Decks, porches and patios: plan.decks. A deck is a polygon on a level (the
// outer edge of the decking) with its framing, posts, railings and steps
// derived from a few settings; a porch is a deck just below the floor; a
// patio is a slab or pavers at grade.

import { dist, polygonArea, type Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';

export type DeckKind = 'deck' | 'porch' | 'patio';
export type RailingStyle = 'balusters' | 'metal' | 'cable' | 'glass' | 'horizontal';
export type JoistSize = '2x6' | '2x8' | '2x10' | '2x12';

export interface DeckSteps {
  /** Edge index (pts[edge] -> pts[edge + 1]). */
  edge: number;
  width: number;
  /** Centre of the steps along the edge, 0..1. */
  at: number;
}

export interface Deck {
  id: string;
  levelId: string;
  kind: DeckKind;
  /** Outline of the decking / slab, counter-clockwise in x/y algebra (positive area). */
  pts: Vec2[];
  /** Top of the surface relative to the level's floor; absent = automatic for the kind. */
  height?: number;
  /** Decking (deck, porch) or paving (patio) material id; absent = the kind's default. */
  material?: string;
  /** Board direction in degrees (plan, clockwise on screen from +x); absent = along the house. */
  boardAngle?: number;
  boardWidth?: number;
  boardGap?: number;
  joistSize?: JoistSize;
  joistSpacing?: number;
  beams?: boolean;
  /** Maximum spacing between beams. */
  beamSpacing?: number;
  posts?: boolean;
  /** Maximum spacing between posts along a beam. */
  postSpacing?: number;
  /** Concrete footings under the posts. */
  footings?: boolean;
  /** Decking overhang past the rim joists. */
  overhang?: number;
  /** Boards around the base, from grade to the decking. */
  skirt?: boolean;
  /** Railings on the open edges (not along the house). */
  railing?: boolean;
  railingStyle?: RailingStyle;
  railingHeight?: number;
  railingMaterial?: string;
  /** Steps down to grade on one edge, or null for none. */
  steps?: DeckSteps | null;
  /** Patio slab / paver bed thickness. */
  thickness?: number;
}

/**
 * What one Deck Railing wall segment is (Chief draws decks with Deck Railing
 * walls; a segment can be a railing, an open deck edge, a gate or a flight of
 * steps down to grade, and the room stays enclosed either way).
 */
export type DeckEdge = 'railing' | 'open' | 'gate' | 'steps';

export interface DeckRail {
  /** Absent = 'railing'. */
  edge?: DeckEdge;
  style?: RailingStyle;
  /** Maximum spacing of the railing posts (or of the porch posts with postToBeam). */
  postSpacing?: number;
  /** Chief's "Post to Beam": posts run up to a beam under the roof. Absent = on around porches. */
  postToBeam?: boolean;
}

/** Deck / Deck Support settings of a Deck or Porch room (Room Specification > Deck, Deck Support). */
export interface DeckRoomSettings {
  /** Top of the planking (or porch slab) relative to the floor; absent = automatic. */
  height?: number;
  boardWidth?: number;
  boardGap?: number;
  /** Plank direction in degrees; absent = automatic (along the house). */
  boardAngle?: number;
  /** Plank overhang past the rim joists. */
  overhang?: number;
  joistSize?: JoistSize;
  joistSpacing?: number;
  beams?: boolean;
  beamSpacing?: number;
  posts?: boolean;
  postSpacing?: number;
  footings?: boolean;
  skirt?: boolean;
}

declare module '../../core/model' {
  interface PlanData {
    decks?: Deck[];
  }
  interface Wall {
    /** Deck Railing walls: the segment's settings. */
    deckRail?: DeckRail;
  }
  interface RoomTag {
    /** Deck and Porch rooms: planking, framing and supports. */
    deck?: DeckRoomSettings;
  }
}

/** The wall kind drawn by the Deck Railing tool. */
export const DECK_RAILING = 'deck-railing';

export const EDGE_LABEL: Record<DeckEdge, string> = {
  railing: 'Railing',
  open: 'Open deck edge (no railing)',
  gate: 'Gate',
  steps: 'Steps down to grade',
};

export const KIND_LABEL: Record<DeckKind, string> = { deck: 'Deck', porch: 'Porch', patio: 'Patio' };

export const JOIST_DEPTH: Record<JoistSize, number> = { '2x6': 5.5, '2x8': 7.25, '2x10': 9.25, '2x12': 11.25 };

export const RAILING_LABEL: Record<RailingStyle, string> = {
  balusters: 'Wood balusters',
  metal: 'Metal balusters',
  cable: 'Cable',
  glass: 'Glass panels',
  horizontal: 'Horizontal boards',
};

/** Decking thickness (5/4 boards and composite). */
export const BOARD_THICKNESS = 1;
/** Decking overhang past the rim joists. */
export const OVERHANG = 1.5;
export const MAX_RISE = 7.75;
export const RUN = 11;

/** Every setting resolved (defaults filled in). */
export interface ResolvedDeck {
  kind: DeckKind;
  /** Height of the top surface relative to the level floor. */
  rel: number;
  heightAuto: boolean;
  material: string;
  boardAngleAuto: boolean;
  boardWidth: number;
  boardGap: number;
  joistSize: JoistSize;
  joistDepth: number;
  joistSpacing: number;
  beams: boolean;
  beamSpacing: number;
  posts: boolean;
  postSpacing: number;
  footings: boolean;
  /** Decking overhang past the rim joists. */
  overhang: number;
  skirt: boolean;
  railing: boolean;
  railingStyle: RailingStyle;
  railingHeight: number;
  railingMaterial: string;
  steps: DeckSteps | null;
  thickness: number;
}

export function defaultMaterial(kind: DeckKind): string {
  return kind === 'patio' ? 'concrete-broom' : kind === 'porch' ? 'decking-composite-gray' : 'decking-composite-brown';
}

/** Settings with defaults. `levelElevation` and `grade` set a patio's automatic height. */
export function resolve(deck: Deck, levelElevation: number, grade: number): ResolvedDeck {
  const kind = deck.kind;
  const autoRel = kind === 'patio' ? grade - levelElevation : kind === 'porch' ? -1 : -7.5;
  const joistSize = deck.joistSize && JOIST_DEPTH[deck.joistSize] ? deck.joistSize : '2x8';
  const railingStyle = deck.railingStyle && RAILING_LABEL[deck.railingStyle] ? deck.railingStyle : 'balusters';
  return {
    kind,
    rel: typeof deck.height === 'number' && Number.isFinite(deck.height) ? deck.height : autoRel,
    heightAuto: typeof deck.height !== 'number',
    material: deck.material || defaultMaterial(kind),
    boardAngleAuto: typeof deck.boardAngle !== 'number',
    boardWidth: Math.max(1, deck.boardWidth ?? 5.5),
    boardGap: Math.max(0, deck.boardGap ?? 0.25),
    joistSize,
    joistDepth: JOIST_DEPTH[joistSize],
    joistSpacing: Math.max(6, deck.joistSpacing ?? 16),
    beams: deck.beams ?? true,
    beamSpacing: Math.max(24, deck.beamSpacing ?? 96),
    posts: deck.posts ?? true,
    postSpacing: Math.max(24, deck.postSpacing ?? 72),
    footings: deck.footings ?? true,
    overhang: Math.max(0, Math.min(12, deck.overhang ?? OVERHANG)),
    skirt: deck.skirt ?? kind === 'porch',
    railing: deck.railing ?? kind !== 'patio',
    railingStyle,
    railingHeight: Math.max(12, deck.railingHeight ?? 36),
    railingMaterial: deck.railingMaterial || (kind === 'porch' ? 'trim-white' : railingStyle === 'metal' || railingStyle === 'cable' || railingStyle === 'glass' ? 'metal-black' : 'trim-white'),
    steps: deck.steps && deck.pts.length >= 3 ? { ...deck.steps, edge: ((Math.round(deck.steps.edge) % deck.pts.length) + deck.pts.length) % deck.pts.length } : null,
    thickness: Math.max(1, deck.thickness ?? 4),
  };
}

export function deckArea(deck: Pick<Deck, 'pts'>): number {
  return Math.abs(polygonArea(deck.pts));
}

export function deckPerimeter(deck: Pick<Deck, 'pts'>): number {
  return deck.pts.reduce((s, p, i) => s + dist(p, deck.pts[(i + 1) % deck.pts.length]), 0);
}

/**
 * Make a deck's outline counter-clockwise (positive area) and drop repeated
 * points, keeping the step edge pointing at the same side.
 */
export function normalizeDeck(deck: Deck): void {
  const pts: Vec2[] = [];
  const keep: number[] = [];
  deck.pts.forEach((p, i) => {
    const last = pts[pts.length - 1];
    if (!last || dist(last, p) > 0.25) {
      pts.push({ x: p.x, y: p.y });
      keep.push(i);
    }
  });
  while (pts.length > 1 && dist(pts[0], pts[pts.length - 1]) <= 0.25) {
    pts.pop();
    keep.pop();
  }
  let edge = deck.steps ? keep.findIndex((k) => k === deck.steps!.edge) : -1;
  let at = deck.steps ? Number(deck.steps.at) : 0.5;
  if (polygonArea(pts) < 0) {
    pts.reverse();
    if (edge >= 0) edge = (pts.length - 2 - edge + pts.length) % pts.length;
    at = 1 - at;
  }
  deck.pts = pts;
  if (deck.steps) {
    if (edge < 0 || pts.length < 3) deck.steps = null;
    else deck.steps = { ...deck.steps, edge, at: Number.isFinite(at) ? Math.min(1, Math.max(0, at)) : 0.5 };
  }
}

export function decksOf(d: PlanData): Deck[] {
  return d.decks ?? [];
}
