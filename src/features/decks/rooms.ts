// Deck and Porch rooms (Chief Architect: Deck Railing walls enclose a room
// whose type becomes "Deck"; a Porch is a room with a ceiling and a roof).
// A room typed Deck, or a Porch on the first floor, gets a platform built by
// this feature instead of the level's floor: planking on joists, a ledger
// against the house, beams, posts and footings, or a concrete porch slab.
// The platform reaches the outer faces of its railings and the faces of the
// house walls. Each Deck Railing segment is a railing, an open deck edge, a
// gate or steps down to grade. Pure (PlanData in, layouts out) apart from
// the per-revision caches keyed on a PlanStore.

import {
  add,
  closestOnSegment,
  cross,
  detectFaces,
  dist,
  dot,
  labelPoint,
  lineIntersect,
  norm,
  perp,
  POINT_EPS,
  pointInPolygon,
  polygonArea,
  samePoint,
  scale,
  sub,
  type RoomEdge,
  type Vec2,
} from '../../core/geometry';
import { definesRooms, newId, type Level, type PlanData, type PlanStore, type Room, type RoomTag, type Wall } from '../../core/model';
import { roomTypes, wallKindOf } from '../../core/registry';
import { gradeOf } from '../../core/shared';
import { cutRuns, deckLayout, stepsLayout, type DeckLayout, type Seg, type StepsLayout } from './layout';
import { DECK_RAILING, RAILING_LABEL, resolve, type Deck, type DeckEdge, type DeckRail, type RailingStyle, type ResolvedDeck } from './model';

export type PlatformKind = 'deck' | 'porch';

/** The parts of a room a platform needs (a core Room or a detected face). */
export interface RoomShape {
  center: Vec2[];
  inner: Vec2[];
  wallIds: string[];
  /** The part of its wall each edge runs along and the wall's side toward the room (a core Room's). */
  edges?: RoomEdge[];
}

/** Railing post size, and the porch post ("post to beam") size. */
export const RAIL_POST_SIZE = 3.5;
export const PORCH_POST_SIZE = 5.5;
/** Beam under the roof on porch posts. */
export const PORCH_BEAM_DEPTH = 9.25;
/** Guards are needed above this height (IRC R312). */
export const GUARD_HEIGHT = 30;

export const isDeckRailing = (w: Pick<Wall, 'kind'> | undefined | null): boolean => w?.kind === DECK_RAILING;
/** Deck railings and stair/loft railings: the platform runs to their outer face. */
export const isRailingWall = (w: Pick<Wall, 'kind'> | undefined | null): boolean => !!w && (w.kind === DECK_RAILING || w.kind === 'railing');
/** Invisible or open partitions (room dividers): the platform runs to their centerline. */
function isDivider(w: Pick<Wall, 'kind'>): boolean {
  const k = wallKindOf(w);
  return k.hostsOpenings === false && k.exterior === false && !isRailingWall(w);
}

/** The first floor (elevation 0): porches there sit on their own platform. */
function firstFloor(d: Pick<PlanData, 'levels'>): Level | undefined {
  return d.levels.find((l) => l.kind === 'floor');
}

/** Does a room with this tag get a platform from this feature? */
export function platformKind(d: Pick<PlanData, 'levels'>, tag: RoomTag | undefined): PlatformKind | null {
  const type = tag?.type;
  if (!type) return null;
  if (type === 'deck') return 'deck';
  if (roomTypes.get(type)?.kind === 'porch' && firstFloor(d)?.id === tag!.levelId) return 'porch';
  return null;
}

/** Concrete, pavers, stone and tile floors make a porch a solid slab; anything else is framed with planking. */
export function isSlabMaterial(id: string): boolean {
  return /^(concrete|pavers|flagstone|stone|tile|brick|slate)/.test(id) || id.includes('concrete');
}

// ---------------------------------------------------------------------------
// Settings of one Deck Railing segment

export interface ResolvedRail {
  edge: DeckEdge;
  style: RailingStyle;
  postSpacing: number;
  postToBeam: boolean;
}

export function resolveRail(w: Pick<Wall, 'deckRail'>, porch: boolean): ResolvedRail {
  const s: DeckRail = w.deckRail ?? {};
  const edge: DeckEdge = s.edge === 'open' || s.edge === 'gate' || s.edge === 'steps' ? s.edge : 'railing';
  const style: RailingStyle = s.style && RAILING_LABEL[s.style] ? s.style : 'balusters';
  const postToBeam = s.postToBeam ?? porch;
  const spacing = Number(s.postSpacing);
  return { edge, style, postToBeam, postSpacing: Number.isFinite(spacing) && spacing >= 24 ? spacing : postToBeam ? 96 : 72 };
}

// ---------------------------------------------------------------------------
// Outline

/**
 * Move each edge i of a counter-clockwise polygon inward by offs[i]
 * (negative = outward). Where two neighbouring edges are parallel with
 * different offsets a short jog joins them. `src[k]` is the input edge the
 * output edge k (pts[k] -> pts[k + 1]) lies on, or -1 for a jog.
 */
export function offsetOutline(poly: Vec2[], offs: number[]): { pts: Vec2[]; src: number[] } {
  const n = poly.length;
  const lines = poly.map((p, i) => {
    const d = norm(sub(poly[(i + 1) % n], p));
    return { p: add(p, scale(perp(d), offs[i] ?? 0)), d };
  });
  const pts: Vec2[] = [];
  const src: number[] = [];
  for (let i = 0; i < n; i++) {
    const j = (i - 1 + n) % n;
    const prev = lines[j];
    const cur = lines[i];
    const reach = 4 * Math.max(Math.abs(offs[i] ?? 0), Math.abs(offs[j] ?? 0), 1) + 12;
    const hit = Math.abs(cross(prev.d, cur.d)) > 1e-6 ? lineIntersect(prev.p, prev.d, cur.p, cur.d) : null;
    if (hit && dist(hit, poly[i]) <= reach) {
      pts.push(hit);
      src.push(i);
      continue;
    }
    const a = add(poly[i], scale(perp(prev.d), offs[j] ?? 0));
    const b = add(poly[i], scale(perp(cur.d), offs[i] ?? 0));
    if (dist(a, b) > 0.01) {
      pts.push(a);
      src.push(-1);
    }
    pts.push(b);
    src.push(i);
  }
  return { pts, src };
}

export interface PlatformEdge {
  /** The wall along this edge (null for a jog). */
  wall: Wall | null;
  /** Lies against a wall of the house (a ledger, no railing). */
  attached: boolean;
  a: Vec2;
  b: Vec2;
}

export interface Platform {
  tagId: string;
  levelId: string;
  kind: PlatformKind;
  room: RoomShape;
  r: ResolvedDeck;
  layout: DeckLayout;
  /** A concrete porch (solid slab) rather than planking on framing. */
  slab: boolean;
  top: number;
  grade: number;
  edges: PlatformEdge[];
  /** Steps on Deck Railing segments set to 'steps', by wall id. */
  steps: Map<string, StepsLayout>;
}

/** Automatic platform height relative to the floor: a deck one step down, a porch 1" down. */
export function autoPlatformHeight(kind: PlatformKind): number {
  return kind === 'porch' ? -1 : -7.5;
}

/** The default floor (planking or slab) material of a platform room. */
export function platformMaterial(d: Pick<PlanData, 'materials'>, tagId: string, kind: PlatformKind): string {
  return d.materials[`${tagId}:floor`] ?? (kind === 'porch' ? 'concrete-broom' : 'decking-cedar');
}

/** The platform of a Deck or Porch room, or null for any other room. */
export function platformOf(d: PlanData, room: RoomShape, tag: RoomTag | undefined): Platform | null {
  if (!tag) return null;
  const kind = platformKind(d, tag);
  if (!kind || room.center.length < 3) return null;
  const level = d.levels.find((l) => l.id === tag.levelId);
  if (!level) return null;
  const byId = new Map(d.walls.map((w) => [w.id, w]));
  const walls = room.wallIds.map((id) => byId.get(id) ?? null);
  const offs = walls.map((w) => (!w ? 0 : isRailingWall(w) ? -w.thickness / 2 : isDivider(w) ? 0 : w.thickness / 2));
  const { pts, src } = offsetOutline(room.center, offs);
  const edgeWalls = src.map((i) => (i >= 0 ? walls[i] : null));
  const attached = edgeWalls.map((w) => !!w && !isRailingWall(w) && !isDivider(w));
  const s = tag.deck ?? {};
  const material = platformMaterial(d, tag.id, kind);
  const deck: Deck = {
    id: tag.id,
    levelId: tag.levelId,
    kind,
    pts,
    height: typeof s.height === 'number' && Number.isFinite(s.height) ? s.height : autoPlatformHeight(kind),
    material,
    boardWidth: s.boardWidth,
    boardGap: s.boardGap,
    overhang: s.overhang,
    joistSize: s.joistSize,
    joistSpacing: s.joistSpacing,
    beams: s.beams,
    beamSpacing: s.beamSpacing,
    posts: s.posts,
    postSpacing: s.postSpacing,
    footings: s.footings,
    skirt: s.skirt,
    borderPlanks: s.borderPlanks,
    noBorderAgainstWalls: s.noBorderAgainstWalls,
    maxPlankLength: s.maxPlankLength,
    beamSize: s.beamSize,
    beamPlies: s.beamPlies,
    beamPosition: s.beamPosition,
    beamEdgeOffset: s.beamEdgeOffset,
    postSize: s.postSize,
    railing: false,
    steps: null,
  };
  const grade = gradeOf(d.settings);
  const r = resolve(deck, level.elevation, grade);
  r.heightAuto = typeof s.height !== 'number';
  const layout = deckLayout({
    outline: pts,
    attached,
    levelElevation: level.elevation,
    grade,
    deck: r,
    boardAngle: typeof s.boardAngle === 'number' && Number.isFinite(s.boardAngle) ? s.boardAngle : null,
  });
  const n = pts.length;
  const edges: PlatformEdge[] = pts.map((p, k) => ({ wall: edgeWalls[k], attached: attached[k], a: p, b: pts[(k + 1) % n] }));
  // Steps down from 'steps' segments: across the segment, between its end posts.
  const steps = new Map<string, StepsLayout>();
  const openings: Seg[] = [];
  for (const e of edges) {
    const w = e.wall;
    if (!w || !isDeckRailing(w) || resolveRail(w, kind === 'porch').edge !== 'steps') continue;
    const L = dist(e.a, e.b);
    if (L < 1) continue;
    const u = scale(sub(e.b, e.a), 1 / L);
    const ta = Math.max(0, Math.min(L, dot(sub(w.a, e.a), u)));
    const tb = Math.max(0, Math.min(L, dot(sub(w.b, e.a), u)));
    const t0 = Math.min(ta, tb) + RAIL_POST_SIZE / 2 + 0.5;
    const t1 = Math.max(ta, tb) - RAIL_POST_SIZE / 2 - 0.5;
    if (t1 - t0 < 18) continue;
    const a = add(e.a, scale(u, t0));
    const b = add(e.a, scale(u, t1));
    const st = stepsLayout(a, b, { x: u.y, y: -u.x }, layout.top, grade, r.boardGap);
    if (!st) continue;
    steps.set(w.id, st);
    openings.push({ a, b });
  }
  if (openings.length) {
    // The skirt and the ground-level blockers stop at the steps (the rims and fascia run on behind them).
    const shiftIn = (s: Seg, k: number): Seg => {
      const nn = scale(perp(norm(sub(s.b, s.a))), k);
      return { a: add(s.a, nn), b: add(s.b, nn) };
    };
    const opened = openings.flatMap((o) => [o, shiftIn(o, r.overhang)]);
    layout.skirtRuns = cutRuns(layout.skirtRuns, opened);
    layout.openRuns = cutRuns(layout.openRuns, opened);
  }
  return {
    tagId: tag.id,
    levelId: tag.levelId,
    kind,
    room,
    r,
    layout,
    slab: kind === 'porch' && isSlabMaterial(material),
    top: layout.top,
    grade,
    edges,
    steps,
  };
}

// ---------------------------------------------------------------------------
// Platforms in a store (cached per plan revision)

const levelCache = new Map<string, { rev: number; data: PlanData; value: Platform[] }>();
let levelCacheData: PlanData | null = null;
let levelCacheRev = -1;

/** The Deck and Porch platforms on a level. */
export function platformsOn(store: PlanStore, levelId: string): Platform[] {
  if (levelCacheData !== store.data || levelCacheRev !== store.revision) {
    levelCache.clear();
    levelCacheData = store.data;
    levelCacheRev = store.revision;
  }
  const hit = levelCache.get(levelId);
  if (hit) return hit.value;
  const value: Platform[] = [];
  for (const room of store.rooms(levelId)) {
    try {
      const p = platformOf(store.data, room, room.tag);
      if (p) value.push(p);
    } catch (err) {
      console.error(`Deck room ${room.id} failed to lay out`, err);
    }
  }
  levelCache.set(levelId, { rev: store.revision, data: store.data, value });
  return value;
}

/** The platform of a room (by tag id), or null. */
export function platformOfRoom(store: PlanStore, room: Room): Platform | null {
  return platformsOn(store, room.levelId).find((p) => p.tagId === room.tag?.id) ?? null;
}

// ---------------------------------------------------------------------------
// A Deck Railing segment in its plan

export interface RailContext {
  rail: ResolvedRail;
  /** The platform the railing stands on (the highest one it bounds), or null. */
  platform: Platform | null;
  /** Absolute height of what the railing stands on. */
  base: number;
  /** Unit vector away from the platform (null: no platform). */
  out: Vec2 | null;
  porch: boolean;
  steps: StepsLayout | null;
  /** The run from end post to end post (wall ends trimmed to the faces of the walls they meet). */
  run: Seg;
  /** Absolute height of the beam's top under the roof (post to beam). */
  plate: number;
}

/** Which side of a wall a room lies on: 1 = left (perp of a -> b), -1 = right, 0 = neither. */
export function roomSide(w: Wall, poly: Vec2[]): number {
  const L = dist(w.a, w.b);
  if (L < 1e-6) return 0;
  const nrm = perp(scale(sub(w.b, w.a), 1 / L));
  const mid = scale(add(w.a, w.b), 0.5);
  const off = w.thickness / 2 + 1;
  if (pointInPolygon(add(mid, scale(nrm, off)), poly)) return 1;
  if (pointInPolygon(sub(mid, scale(nrm, off)), poly)) return -1;
  return 0;
}

const railCache = new Map<string, { rev: number; data: PlanData; value: RailContext }>();
let railCacheData: PlanData | null = null;
let railCacheRev = -1;

/** Everything a Deck Railing segment needs to draw and build itself. */
export function railContext(store: PlanStore, w: Wall): RailContext {
  if (railCacheData !== store.data || railCacheRev !== store.revision) {
    railCache.clear();
    railCacheData = store.data;
    railCacheRev = store.revision;
  }
  const hit = railCache.get(w.id);
  if (hit) return hit.value;
  const level = store.level(w.levelId);
  const elev = level?.elevation ?? 0;
  const platforms = platformsOn(store, w.levelId).filter((p) => p.room.wallIds.includes(w.id));
  const platform = platforms.reduce<Platform | null>((m, p) => (!m || p.top > m.top ? p : m), null);
  const porch = platforms.some((p) => p.kind === 'porch');
  // Also a porch room drawn around with railings on an upper floor (no platform): posts to beam.
  const porchRoom = porch || store.rooms(w.levelId).some((r) => r.wallIds.includes(w.id) && roomTypes.get(r.tag?.type ?? '')?.kind === 'porch');
  const rail = resolveRail(w, porchRoom);
  let out: Vec2 | null = null;
  if (platform) {
    // The side of the platform room's own edge along this railing (its middle may be a T where another railing meets it).
    const edge = platform.room.edges?.find((e) => e.wallId === w.id);
    const side = edge ? (edge.side === 'left' ? 1 : -1) : roomSide(w, platform.room.center);
    if (side) out = scale(perp(norm(sub(w.b, w.a))), -side);
  }
  const outline = store.outlines(w.levelId).get(w.id);
  const mid = (p: Vec2, q: Vec2): Vec2 => scale(add(p, q), 0.5);
  const run: Seg = outline ? { a: mid(outline.aLeft, outline.aRight), b: mid(outline.bLeft, outline.bRight) } : { a: w.a, b: w.b };
  const value: RailContext = {
    rail,
    platform,
    base: platform ? platform.top : elev,
    out,
    porch: porchRoom,
    steps: platform?.steps.get(w.id) ?? null,
    run,
    plate: elev + (level?.height ?? 96),
  };
  railCache.set(w.id, { rev: store.revision, data: store.data, value });
  return value;
}

/** Does this segment have posts at its ends? */
export function needsPosts(c: RailContext): boolean {
  return c.rail.edge === 'railing' || c.rail.edge === 'gate' || c.rail.postToBeam || (c.rail.edge === 'steps' && !!c.steps && c.steps.risers >= 4);
}

export interface RailPost {
  p: Vec2;
  size: number;
  /** Runs up to the porch beam. */
  toBeam: boolean;
}

/**
 * The posts of one segment: its intermediate posts, plus each end post when
 * this segment owns it (the lowest-id Deck Railing at a joint that needs a
 * post there builds it, so corners get one post). End posts against a house
 * wall stand clear of its face. Where railings meet at a T the post stands
 * on the joint, and a railing that runs on through a T (Chief keeps it
 * whole) has a post there too, with its posts spaced bay by bay between
 * them, as if it were split there. `all` lists every post position along
 * the run (owned or not), for the railing infill between them.
 */
export function railPosts(store: PlanStore, w: Wall, c: RailContext): { own: RailPost[]; all: Vec2[] } {
  if (!needsPosts(c)) return { own: [], all: [] };
  const walls = store.wallsOn(w.levelId);
  const { a, b } = c.run;
  const L = dist(a, b);
  if (L < 1) return { own: [], all: [] };
  const u = scale(sub(b, a), 1 / L);
  const size = (toBeam: boolean): number => (toBeam ? PORCH_POST_SIZE : RAIL_POST_SIZE);
  /** The Deck Railings at a joint that need a post there: who builds it, and whether it runs up to a beam. */
  const shared = (others: Wall[]): { own: boolean; toBeam: boolean } => {
    const rails = others.filter((o) => isDeckRailing(o)).map((o) => ({ o, c: railContext(store, o) })).filter((x) => needsPosts(x.c));
    return { own: !rails.some((x) => x.o.id < w.id), toBeam: c.rail.postToBeam || rails.some((x) => x.c.rail.postToBeam) };
  };
  const endPost = (joint: Vec2, at: Vec2, dir: number): { p: Vec2; own: boolean; toBeam: boolean } => {
    const ends = walls.filter((o) => o.id !== w.id && (samePoint(o.a, joint) || samePoint(o.b, joint)));
    // Walls the joint lies on the middle of: they run on through it (a T).
    const through = walls.filter((o) => o.id !== w.id && !ends.includes(o) && dist(o.a, o.b) > 1 && closestOnSegment(joint, o.a, o.b).d < POINT_EPS);
    const others = [...ends, ...through];
    const { own, toBeam } = shared(others);
    // Against a wall of the house (or a free-standing end), keep the post inside the run.
    const house = others.some((o) => !isRailingWall(o) && !isDivider(o));
    const free = !others.length;
    const tee = 1 + ends.length + 2 * through.length >= 3;
    const p = house || free ? add(at, scale(u, (dir * size(toBeam)) / 2)) : tee ? { ...joint } : at;
    return { p, own, toBeam };
  };
  const s = endPost(w.a, a, 1);
  const e = endPost(w.b, b, -1);
  // Posts where other railings (or dividers) end on this one's middle.
  const tees: { p: Vec2; own: boolean; toBeam: boolean }[] = [];
  for (const t of store.teeStems(w.levelId).get(w.id) ?? []) {
    const along = dot(sub(t.p, s.p), u);
    if (along < 1 || along > dot(sub(e.p, s.p), u) - 1 || tees.some((x) => samePoint(x.p, t.p))) continue;
    const stems = walls.filter((o) => o.id !== w.id && (samePoint(o.a, t.p) || samePoint(o.b, t.p)));
    if (stems.some((o) => !isRailingWall(o) && !isDivider(o))) continue;
    tees.push({ p: { ...t.p }, ...shared(stems) });
  }
  tees.sort((m, n) => dot(sub(m.p, s.p), u) - dot(sub(n.p, s.p), u));
  const toBeam = c.rail.postToBeam;
  const stops = [s, ...tees, e];
  const own: RailPost[] = [];
  const all: Vec2[] = [];
  stops.forEach((x, i) => {
    if (x.own) own.push({ p: x.p, size: size(x.toBeam), toBeam: x.toBeam });
    all.push(x.p);
    const next = stops[i + 1];
    if (!next) return;
    // Intermediate posts, evenly spaced in the bay to the next stop.
    const span = dist(x.p, next.p);
    if (span > c.rail.postSpacing + 1e-6 && (c.rail.edge === 'railing' || toBeam)) {
      const count = Math.ceil(span / c.rail.postSpacing - 1e-9);
      for (let k = 1; k < count; k++) {
        const p = add(x.p, scale(norm(sub(next.p, x.p)), (span * k) / count));
        own.push({ p, size: size(toBeam), toBeam });
        all.push(p);
      }
    }
  });
  return { own, all };
}

// ---------------------------------------------------------------------------
// Rooms enclosed by Deck Railing become Deck rooms (Chief)

/** The smallest room a Deck Railing makes a Deck (smaller faces are slivers between walls). */
const MIN_DECK_AREA = 144;

/**
 * Give every room bounded by Deck Railing that has no room type the type
 * "Deck" (a tag is created for an untagged room). Runs as a normalizer; the
 * user's own choice of type is never changed.
 */
export function typeDeckRooms(d: PlanData): void {
  for (const level of d.levels) {
    const walls = d.walls.filter((w) => w.levelId === level.id);
    const railIds = new Set(walls.filter((w) => isDeckRailing(w)).map((w) => w.id));
    if (!railIds.size) continue;
    // The same faces, matched to tags the same way, as the plan's rooms.
    const faces = detectFaces(walls.filter(definesRooms));
    const tags = d.roomTags.filter((t) => t.levelId === level.id);
    const used = new Set<string>();
    for (const r of faces.rooms) {
      let tag = tags.find((t) => !used.has(t.id) && pointInPolygon(t.at, r.center));
      if (tag) used.add(tag.id);
      if (!r.wallIds.some((id) => railIds.has(id))) continue;
      if (tag && tag.type && tag.type !== 'unspecified') continue;
      if (!tag) {
        // A sliver (a railing ending just short of a wall corner) has an inside
        // outline that folds over itself: its label point lies outside it, in
        // the next room, so a tag there would never be its own. Skip those.
        if (r.area < MIN_DECK_AREA || polygonArea(r.inner) <= 0) continue;
        const p = labelPoint(r.inner);
        const at = { x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 };
        if (!pointInPolygon(at, r.center) || tags.some((t) => dist(t.at, at) < 0.5)) continue;
        tag = { id: newId('r'), levelId: level.id, at };
        d.roomTags.push(tag);
        tags.push(tag);
        used.add(tag.id);
      }
      tag.type = 'deck';
      roomTypes.get('deck')?.apply?.(d, tag.id);
    }
  }
}

/**
 * Plans saved while slivers between a Deck Railing and a wall made a new
 * Deck tag on every edit hold piles of identical tags at one point: keep the
 * first, drop the other unnamed Deck tags there and their material overrides.
 */
export function dropStackedDeckTags(d: PlanData): void {
  const seen = new Set<string>();
  const drop = new Set<string>();
  for (const t of d.roomTags) {
    const k = `${t.levelId}|${Math.round(t.at.x * 100)}|${Math.round(t.at.y * 100)}`;
    if (!seen.has(k)) seen.add(k);
    else if (t.type === 'deck' && !t.name) drop.add(t.id);
  }
  if (!drop.size) return;
  d.roomTags = d.roomTags.filter((t) => !drop.has(t.id));
  for (const key of Object.keys(d.materials)) {
    const i = key.indexOf(':');
    if (i > 0 && drop.has(key.slice(0, i))) delete d.materials[key];
  }
}
