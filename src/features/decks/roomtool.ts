// Polygon Shaped Deck and Porch: an outline drawn in the plan becomes a
// Deck or Porch room bounded by Deck Railing walls (Chief: "the Polygon
// Shaped Deck tool ... create[s] that deck room"). Edges drawn against the
// house move onto the house walls' centerlines, so the railings join those
// walls and the room closes; stretches the house already covers get no
// railing. One open edge facing away from the house gets steps when the
// platform is high enough.

import { add, cross, dist, dot, labelPoint, norm, perp, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { addWallPieces, newId, type PlanData, type RoomTag, type Wall } from '../../core/model';
import { roomTypes, wallKindOf } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { DECK_RAILING, type DeckEdge, type DeckRail, type DeckRoomSettings, type RailingStyle } from './model';
import { GUARD_HEIGHT, RAIL_POST_SIZE, autoPlatformHeight, isRailingWall, offsetOutline, type PlatformKind } from './rooms';

export interface NewDeckRoom {
  /** Platform height relative to the floor (absent: automatic). */
  height?: number | null;
  /** Planking / slab material (absent: the room type's). */
  material?: string | null;
  /** Railings on the open edges: 'railing', 'open', or 'auto' (railing above 30", porches open below). */
  edges?: 'railing' | 'open' | 'auto';
  steps?: boolean;
  style?: RailingStyle;
  railHeight?: number;
  /** Settings carried over (e.g. from a converted polygon deck). */
  settings?: DeckRoomSettings;
}

/** Walls that can carry a ledger: anything but railings and invisible dividers. */
function houseWall(w: Wall): boolean {
  const k = wallKindOf(w);
  return !isRailingWall(w) && !(k.hostsOpenings === false && k.exterior === false);
}

/**
 * For each edge of a counter-clockwise outline, how far outward it must move
 * to land on the centerline of a house wall whose face it was drawn against
 * (0 when it is not against a wall).
 */
export function houseOffsets(pts: Vec2[], walls: Wall[]): number[] {
  const n = pts.length;
  return pts.map((a, i) => {
    const b = pts[(i + 1) % n];
    const L = dist(a, b);
    if (L < 1) return 0;
    const u = scale(sub(b, a), 1 / L);
    const inward = perp(u);
    let best = 0;
    let bestOverlap = Math.min(12, L * 0.25);
    for (const w of walls) {
      if (!houseWall(w)) continue;
      const wl = dist(w.a, w.b);
      if (wl < 1) continue;
      const wu = scale(sub(w.b, w.a), 1 / wl);
      if (Math.abs(cross(u, wu)) > 0.02) continue;
      // The wall's centerline must lie outside the deck, half its thickness away.
      const sd = dot(sub(w.a, a), inward);
      if (sd > -0.5 || Math.abs(-sd - w.thickness / 2) > 1.5) continue;
      const t0 = dot(sub(w.a, a), u);
      const t1 = dot(sub(w.b, a), u);
      const overlap = Math.min(L, Math.max(t0, t1)) - Math.max(0, Math.min(t0, t1));
      if (overlap > bestOverlap) {
        bestOverlap = overlap;
        best = sd;
      }
    }
    return best;
  });
}

/**
 * The open edge best for steps: facing away from the house (the edges
 * against it, else `houseCenter` for a free-standing deck), else the
 * longest; null if none is long enough.
 */
export function stepsEdge(pts: Vec2[], attached: boolean[], width: number, houseCenter: Vec2 | null = null): number | null {
  const n = pts.length;
  const mids = pts.map((p, i) => scale(add(p, pts[(i + 1) % n]), 0.5));
  const house = mids.filter((_, i) => attached[i]);
  const center = house.length ? scale(house.reduce((s, m) => add(s, m), { x: 0, y: 0 }), 1 / house.length) : houseCenter;
  let best: number | null = null;
  let bestScore = -Infinity;
  for (let i = 0; i < n; i++) {
    if (attached[i]) continue;
    const a = pts[i];
    const b = pts[(i + 1) % n];
    const L = dist(a, b);
    if (L < width + 2 * RAIL_POST_SIZE + 12) continue;
    const u = norm(sub(b, a));
    const out = { x: u.y, y: -u.x };
    const away = center ? dot(norm(sub(mids[i], center)), out) : 0;
    const score = away * 1000 + L;
    if (score > bestScore) {
      bestScore = score;
      best = i;
    }
  }
  return best;
}

/** The middle of the house on a level (the centre of its walls' bounds), or null without walls. */
export function houseCenter(walls: Wall[]): Vec2 | null {
  const pts = walls.filter(houseWall).flatMap((w) => [w.a, w.b]);
  if (!pts.length) return null;
  const xs = pts.map((p) => p.x);
  const ys = pts.map((p) => p.y);
  return { x: (Math.min(...xs) + Math.max(...xs)) / 2, y: (Math.min(...ys) + Math.max(...ys)) / 2 };
}

/**
 * Add a Deck or Porch room with outline `raw` on a level (inside a commit):
 * Deck Railing walls on its open edges and a room tag of the type. Returns
 * the tag id, or null when the outline is unusable.
 */
export function addDeckRoom(d: PlanData, levelId: string, kind: PlatformKind, raw: Vec2[], o: NewDeckRoom = {}): string | null {
  const level = d.levels.find((l) => l.id === levelId);
  if (!level) return null;
  let pts = raw.filter((p, i) => i === 0 || dist(p, raw[i - 1]) > 0.25).map((p) => ({ x: p.x, y: p.y }));
  while (pts.length > 1 && dist(pts[0], pts[pts.length - 1]) <= 0.25) pts.pop();
  if (pts.length < 3 || Math.abs(polygonArea(pts)) < 144 * 4) return null;
  if (polygonArea(pts) < 0) pts = pts.reverse();
  const walls = d.walls.filter((w) => w.levelId === levelId);
  const offs = houseOffsets(pts, walls);
  const { pts: moved, src } = offsetOutline(pts, offs);
  const r3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });
  let poly = moved.map(r3);
  let attached = src.map((i) => i >= 0 && offs[i] !== 0);
  const rel = typeof o.height === 'number' ? o.height : autoPlatformHeight(kind);
  const above = level.elevation + rel - gradeOf(d.settings);
  const edgeMode: DeckEdge = o.edges === 'railing' ? 'railing' : o.edges === 'open' ? 'open' : kind === 'porch' && above <= GUARD_HEIGHT ? 'open' : 'railing';
  // Steps: a segment of their own in the middle of the edge facing away from the house.
  let stepsAt = -1;
  if (o.steps !== false && above > 4) {
    const width = kind === 'porch' ? 60 : 48;
    const i = stepsEdge(poly, attached, width, houseCenter(walls));
    if (i !== null) {
      const a = poly[i];
      const b = poly[(i + 1) % poly.length];
      const u = norm(sub(b, a));
      const half = (width + RAIL_POST_SIZE + 1) / 2;
      const mid = scale(add(a, b), 0.5);
      const s0 = r3(add(mid, scale(u, -half)));
      const s1 = r3(add(mid, scale(u, half)));
      poly = [...poly.slice(0, i + 1), s0, s1, ...poly.slice(i + 1)];
      attached = [...attached.slice(0, i + 1), false, false, ...attached.slice(i + 1)];
      stepsAt = i + 1;
    }
  }
  const style = o.style && o.style !== 'balusters' ? o.style : undefined;
  const height = o.railHeight ?? 36;
  for (let k = 0; k < poly.length; k++) {
    if (attached[k]) continue;
    const rail: DeckRail = {};
    const edge: DeckEdge = k === stepsAt ? 'steps' : edgeMode;
    if (edge !== 'railing') rail.edge = edge;
    if (style) rail.style = style;
    const extra: Partial<Wall> = Object.keys(rail).length ? { kind: DECK_RAILING, deckRail: rail } : { kind: DECK_RAILING };
    addWallPieces(d, levelId, poly[k], poly[(k + 1) % poly.length], 3.5, height, extra);
  }
  // Edges along the house: only the stretch the house doesn't cover gets a railing (addWallPieces skips the rest).
  for (let k = 0; k < poly.length; k++) {
    if (!attached[k]) continue;
    const extra: Partial<Wall> = { kind: DECK_RAILING, ...(edgeMode !== 'railing' ? { deckRail: { edge: edgeMode } } : {}) };
    addWallPieces(d, levelId, poly[k], poly[(k + 1) % poly.length], 3.5, height, extra);
  }
  const at = labelPoint(poly);
  const tag: RoomTag = { id: newId('r'), levelId, at: { x: Math.round(at.x * 100) / 100, y: Math.round(at.y * 100) / 100 }, type: kind };
  d.roomTags.push(tag);
  roomTypes.get(kind)?.apply?.(d, tag.id);
  const s: DeckRoomSettings = { ...(o.settings ?? {}) };
  if (typeof o.height === 'number') s.height = o.height;
  if (Object.keys(s).length) tag.deck = s;
  if (o.material) d.materials[`${tag.id}:floor`] = o.material;
  return tag.id;
}
