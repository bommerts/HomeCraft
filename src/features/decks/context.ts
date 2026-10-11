// Deck layouts in the context of the plan: which edges lie against the
// house (no railing, a ledger instead of a rim), the grade, and a cache so
// the plan drawer, the 3D builder and the estimator share one layout per
// deck per plan revision.

import { computeWallOutlines, type Vec2 } from '../../core/geometry';
import type { PlanData, PlanStore } from '../../core/model';
import { gradeOf } from '../../core/shared';
import { alongFaces, deckLayout, type DeckLayout, type Seg } from './layout';
import { resolve, type Deck, type ResolvedDeck } from './model';

/** Faces (both sides) of every wall on a level. */
export function wallFaces(d: PlanData, levelId: string): Seg[] {
  const walls = d.walls.filter((w) => w.levelId === levelId);
  const outlines = computeWallOutlines(walls);
  const faces: Seg[] = [];
  for (const w of walls) {
    const o = outlines.get(w.id);
    if (!o) continue;
    faces.push({ a: o.aLeft, b: o.bLeft }, { a: o.aRight, b: o.bRight });
  }
  return faces;
}

/** Per edge of an outline: does it run along a wall face? */
export function attachedEdges(pts: Vec2[], faces: Seg[]): boolean[] {
  return pts.map((p, i) => alongFaces(p, pts[(i + 1) % pts.length], faces, 2));
}

export interface DeckContext {
  r: ResolvedDeck;
  layout: DeckLayout;
}

const cache = new Map<string, { rev: number; data: PlanData; value: DeckContext }>();
const faceCache = new Map<string, { rev: number; data: PlanData; faces: Seg[] }>();

/** Layout of a deck in a plan (pure; `rev` keys the cache, -1 skips it). */
export function deckContextOf(d: PlanData, deck: Deck, rev = -1): DeckContext {
  const hit = cache.get(deck.id);
  if (rev >= 0 && hit && hit.rev === rev && hit.data === d) return hit.value;
  const level = d.levels.find((l) => l.id === deck.levelId);
  const elev = level?.elevation ?? 0;
  const grade = gradeOf(d.settings);
  const r = resolve(deck, elev, grade);
  let faces: Seg[];
  const fh = faceCache.get(deck.levelId);
  if (rev >= 0 && fh && fh.rev === rev && fh.data === d) faces = fh.faces;
  else {
    faces = wallFaces(d, deck.levelId);
    if (rev >= 0) faceCache.set(deck.levelId, { rev, data: d, faces });
  }
  const layout = deckLayout({
    outline: deck.pts,
    attached: attachedEdges(deck.pts, faces),
    levelElevation: elev,
    grade,
    deck: r,
    boardAngle: typeof deck.boardAngle === 'number' ? deck.boardAngle : null,
  });
  const value = { r, layout };
  if (rev >= 0) cache.set(deck.id, { rev, data: d, value });
  return value;
}

/** Cached layout for the current plan. */
export function deckContext(store: PlanStore, deck: Deck): DeckContext {
  return deckContextOf(store.data, deck, store.revision);
}
