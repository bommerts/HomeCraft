// Resolves a room's ceiling: its settings with defaults, the effective type
// (rooms that never get a ceiling resolve to 'none'), the height at the walls,
// the height field and the tray/coffer layouts. Results are cached per plan
// revision, so the 2D drawer, 3D builder, wall hook and properties share them.

import type { App } from '../../core/app';
import { labelPoint, pointInPolygon, type Vec2 } from '../../core/geometry';
import type { Room } from '../../core/model';
import { roomKind } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { roomCeilingHeight } from '../rooms/index';
import {
  cathedralPieces,
  cofferLayout,
  envelopeField,
  flatField,
  liftTriangles,
  maxHeight,
  roomFrame,
  slopedPeak,
  trayField,
  trayLayout,
  vaultedPiece,
  type CeilingField,
  type CofferLayout,
  type PlanePiece,
  type RoomFrame,
  type TrayLayout,
} from './geom';
import { ceilingPlanePiece, ceilingPlanesOver } from './planes';
import { CEILING_FINISH, fullSpec, type CeilingType, type FullCeilingSpec } from './spec';

export interface ResolvedCeiling {
  room: Room;
  spec: FullCeilingSpec;
  /** The type that is built ('none' for exterior and attic rooms). */
  type: CeilingType;
  /** Why the room has no ceiling, when it is not the user's choice. */
  noCeilingReason?: string;
  /** Height above the floor where the ceiling meets the (low) walls. */
  base: number;
  /** The settings name an explicit height (else it follows the walls). */
  explicit: boolean;
  field: CeilingField | null;
  frame: RoomFrame;
  /** Highest point of the ceiling above the floor. */
  peak: number;
  tray?: TrayLayout | null;
  /** The tray could not be raised into the floor above, so its band drops instead. */
  trayDropped?: boolean;
  coffers?: CofferLayout | null;
  /** Vaulted: the low side is at the frame's t1 instead of t0. */
  lowAtMax?: boolean;
  /** Cathedral following the roof planes and/or ceiling planes over the room. */
  followsRoof?: boolean;
  /** Ceiling planes the cathedral follows. */
  ceilingPlanes?: number;
  /** Roof planes cover the room. */
  hasRoof: boolean;
  /** Peak of a vault's or cathedral's own slope, before the roof and the floor above limit it. */
  ownPeak: number;
  /** A sloped ceiling was held under the roof or the floor structure above (its own slope would pass through it). */
  capped?: 'roof' | 'floor';
  /** Another floor's rooms sit directly above this room. */
  floorAbove: boolean;
}

let cacheRevision = -1;
let cacheStore: unknown = null;
const cache = new Map<string, ResolvedCeiling>();

/** The room's ceiling (cached per plan revision; `fresh` bypasses the cache, e.g. inside normalizers). */
export function resolveCeiling(app: App, room: Room, fresh = false): ResolvedCeiling {
  if (fresh) return compute(app, room);
  if (cacheRevision !== app.store.revision || cacheStore !== app.store) {
    cache.clear();
    cacheRevision = app.store.revision;
    cacheStore = app.store;
  }
  const key = `${room.levelId}|${room.id}`;
  let r = cache.get(key);
  if (!r) {
    r = compute(app, room);
    cache.set(key, r);
  }
  return r;
}

const overlaps = (a: Vec2[], b: Vec2[]): boolean => a.some((p) => pointInPolygon(p, b)) || b.some((p) => pointInPolygon(p, a));

/** The undersides of the roof planes over a room (its level's roof), as height pieces relative to its floor. */
export function roofPieces(app: App, room: Room): PlanePiece[] {
  const planes = (app.store.data.roofPlanes ?? []) as RoofPlane[];
  if (!Array.isArray(planes) || !planes.length) return [];
  const elev = app.store.elevation(room.levelId);
  const out: PlanePiece[] = [];
  for (const pl of planes) {
    if (!pl || pl.levelId !== room.levelId || !Array.isArray(pl.outline) || pl.outline.length < 3) continue;
    if (!pl.up || !pl.baseA || !Number.isFinite(pl.baseHeight) || !Number.isFinite(pl.pitch)) continue;
    // Only planes that cover part of the room.
    if (!overlaps(room.inner, pl.outline)) continue;
    const thick = Number.isFinite(pl.thickness) ? pl.thickness : 0;
    const k = pl.pitch / 12;
    const g = { x: k * pl.up.x, y: k * pl.up.y };
    const c0 = roofHeightAt(pl, { x: 0, y: 0 });
    out.push({ outline: pl.outline, c: c0 - elev - thick, g });
  }
  return out;
}

/**
 * The underside of the floor structure above a room, over the rooms of the
 * floor above (open-below rooms have no floor), as flat height pieces.
 */
export function floorAbovePieces(app: App, room: Room): PlanePiece[] {
  const above = app.store.levelAbove(room.levelId);
  const level = app.store.level(room.levelId);
  if (!above || !level) return [];
  const under = above.elevation - above.floorThickness - level.elevation;
  if (!Number.isFinite(under)) return [];
  return app.store
    .rooms(above.id)
    .filter((r) => roomKind(r) !== 'open-below' && overlaps(room.inner, r.center))
    .map((r) => ({ outline: r.center, c: under, g: { x: 0, y: 0 } }));
}

/**
 * The highest a room's ceiling can be (above its floor) under the floor
 * structure of the rooms over it, or undefined when no rooms (other than open
 * below ones) are over it. Chief ties a room's ceiling to the floor of the
 * room above; here the floor above stays put, so the ceiling stops under it.
 */
export function ceilingLimit(app: App, room: Room): number | undefined {
  const caps = floorAbovePieces(app, room);
  return caps.length ? Math.min(...caps.map((c) => c.c)) : undefined;
}

/** True when the plan has roof planes over this room's level. */
export function hasRoofOver(app: App, room: Room): boolean {
  return roofPieces(app, room).length > 0;
}

function floorAboveRoom(app: App, room: Room): boolean {
  const above = app.store.levelAbove(room.levelId);
  if (!above) return false;
  const p = labelPoint(room.inner);
  return app.store.rooms(above.id).some((r) => roomKind(r) !== 'open-below' && (pointInPolygon(p, r.center) || r.center.some((q) => pointInPolygon(q, room.inner))));
}

/**
 * Which side of a shed vault is low: the side with more exterior wall (ties:
 * t0), counting the room's own edges that run along exterior stretches (a
 * wall a wing tees into is exterior along part of its length only).
 */
function lowSideAtMax(app: App, room: Room, f: RoomFrame): boolean {
  const ext = app.store.exteriorStretches(room.levelId);
  let atMin = 0;
  let atMax = 0;
  for (const e of room.edges) {
    if (!ext.get(e.wallId)?.some((st) => st.s0 < e.s1 - 1e-6 && st.s1 > e.s0 + 1e-6)) continue;
    const w = app.store.wall(e.wallId);
    if (!w) continue;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    if (L < 1e-9) continue;
    // The edge's ends on the wall's centerline.
    const t = (s: number): number => ((w.a.x + ((w.b.x - w.a.x) * s) / L) * f.v.x + (w.a.y + ((w.b.y - w.a.y) * s) / L) * f.v.y);
    const ta = t(e.s0);
    const tb = t(e.s1);
    const tol = w.thickness / 2 + 2;
    const len = e.s1 - e.s0;
    if (Math.abs(ta - f.t0) <= tol && Math.abs(tb - f.t0) <= tol) atMin += len;
    if (Math.abs(ta - f.t1) <= tol && Math.abs(tb - f.t1) <= tol) atMax += len;
  }
  return atMax > atMin + 1e-6;
}

function compute(app: App, room: Room): ResolvedCeiling {
  const spec = fullSpec(room.tag?.ceiling);
  const kind = roomKind(room);
  const explicit = spec.height !== undefined;
  const base = spec.height ?? roomCeilingHeight(app, room);
  const floorAbove = floorAboveRoom(app, room);
  let type: CeilingType = spec.type;
  let noCeilingReason: string | undefined;
  if (kind === 'exterior' || kind === 'attic') {
    type = 'none';
    noCeilingReason = kind === 'exterior' ? 'Exterior rooms (decks, balconies) have no ceiling.' : 'Attics have no ceiling.';
  }
  const frame = roomFrame(room.inner, spec.direction);
  const sloped = type === 'vaulted' || type === 'cathedral';
  // A sloped ceiling stays inside the building: under the roof planes over the
  // room and under the floor structure of any rooms above it (Chief builds
  // vaults and cathedrals from the roof's underside and ceiling planes, so
  // walls never rise through the roof).
  const roof = sloped ? roofPieces(app, room) : [];
  const floorCaps = type === 'none' ? [] : floorAbovePieces(app, room);
  const under = floorCaps.length ? Math.min(...floorCaps.map((c) => c.c)) : undefined;
  // A ceiling higher than the floor structure over it (a floor built above it
  // later, an older plan) is held under that floor: stepped where the rooms
  // above cover only part of the room. `low` is the lowest a ceiling goes.
  const held = under !== undefined && base > under + 0.01 ? under : undefined;
  const low = held ?? base;
  const r: ResolvedCeiling = { room, spec, type, noCeilingReason, base, explicit, field: null, frame, peak: base, ownPeak: base, hasRoof: roof.length > 0, floorAbove };
  const lift = (field: CeilingField): number => maxHeight(liftTriangles(room.inner, [], field), low);
  const markCapped = (): void => {
    if (r.peak >= r.ownPeak - 0.5) return;
    r.capped = under !== undefined && Math.abs(r.peak - Math.max(low, under)) < 0.5 ? 'floor' : 'roof';
  };
  if (held !== undefined && (type === 'tray' || type === 'coffered')) {
    // Trays and coffers drop to the floor above as a whole.
    r.base = held;
    r.peak = held;
    r.capped = 'floor';
  }
  switch (type) {
    case 'none':
      break;
    case 'flat':
      if (held !== undefined) {
        r.field = envelopeField([{ c: base, g: { x: 0, y: 0 } }, ...floorCaps], held);
        r.peak = lift(r.field);
        r.capped = 'floor';
        // Covered all over: the whole ceiling sits under the floor above.
        if (r.peak <= held + 0.01) r.base = held;
      } else r.field = flatField(base);
      break;
    case 'vaulted': {
      const lowAtMax = lowSideAtMax(app, room, frame) !== spec.flip;
      r.lowAtMax = lowAtMax;
      r.ownPeak = slopedPeak(frame, base, spec.pitch, 'vaulted');
      r.field = envelopeField([vaultedPiece(frame, base, spec.pitch, lowAtMax), ...roof, ...floorCaps], low);
      r.peak = lift(r.field);
      markCapped();
      break;
    }
    case 'cathedral': {
      const planes = spec.followRoof ? ceilingPlanesOver(app.store.data, room.levelId, room.inner).map((p) => ceilingPlanePiece(p)) : [];
      r.ceilingPlanes = planes.length;
      if (spec.followRoof && (roof.length || planes.length)) {
        // Flat Ceiling Over This Room unchecked: the ceiling is the underside of the roof, or the ceiling planes under it.
        r.followsRoof = true;
        r.field = envelopeField([...roof, ...planes, ...floorCaps], low);
        r.peak = lift(r.field);
        r.ownPeak = r.peak;
      } else {
        r.ownPeak = slopedPeak(frame, base, spec.pitch, 'cathedral');
        r.field = envelopeField([...cathedralPieces(frame, base, spec.pitch), ...roof, ...floorCaps], low);
        r.peak = lift(r.field);
        markCapped();
      }
      break;
    }
    case 'tray': {
      // A tray can't be raised into a floor structure that carries rooms above: drop its band instead.
      const recess = spec.trayRecess && !floorAbove;
      r.trayDropped = spec.trayRecess && floorAbove;
      const tray = trayLayout(room.inner, r.base, { inset: spec.trayInset, rise: spec.trayRise, sides: spec.traySides, recess });
      r.tray = tray;
      r.field = tray ? trayField(tray) : flatField(r.base);
      r.peak = tray ? tray.topY : r.base;
      break;
    }
    case 'coffered':
      r.field = flatField(r.base);
      r.coffers = cofferLayout(room.inner, [], frame, spec.cofferSpacing, spec.beamWidth);
      break;
  }
  return r;
}

/** Is this a sloped ceiling that raises the walls around it? */
export function raisesWalls(r: ResolvedCeiling): boolean {
  return (r.type === 'vaulted' || r.type === 'cathedral') && !!r.field;
}

/**
 * Ceiling height above the level's floor at a plan point, where objects meet
 * it (columns, beams, soffits): the ceiling of the room there (sloped ceilings
 * at that point), else the level's height. Objects tuck into a default 1/2"
 * finish; a thicker finish (a lowered ceiling) brings the ceiling down.
 */
export function ceilingHeightAt(app: App, levelId: string, p: Vec2, fresh = false): number {
  const room = app.store.roomAt(levelId, p);
  const levelHeight = app.store.level(levelId)?.height ?? app.store.data.settings.ceilingHeight;
  if (!room) return levelHeight;
  const r = resolveCeiling(app, room, fresh);
  const lowered = Math.max(0, r.spec.finish - CEILING_FINISH);
  if (!r.field) return r.base - lowered;
  return r.field.at(p) - lowered;
}
