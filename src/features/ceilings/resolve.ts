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
  cathedralField,
  cofferLayout,
  flatField,
  liftTriangles,
  maxHeight,
  roofField,
  roomFrame,
  slopedPeak,
  trayField,
  trayLayout,
  vaultedField,
  type CeilingField,
  type CofferLayout,
  type PlanePiece,
  type RoomFrame,
  type TrayLayout,
} from './geom';
import { fullSpec, type CeilingType, type FullCeilingSpec } from './spec';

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
  /** Cathedral following roof planes. */
  followsRoof?: boolean;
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

/** Roof planes of the room's level, as height pieces relative to its floor. */
function roofPieces(app: App, room: Room): PlanePiece[] {
  const planes = (app.store.data.roofPlanes ?? []) as RoofPlane[];
  if (!Array.isArray(planes) || !planes.length) return [];
  const elev = app.store.elevation(room.levelId);
  const out: PlanePiece[] = [];
  for (const pl of planes) {
    if (!pl || pl.levelId !== room.levelId || !Array.isArray(pl.outline) || pl.outline.length < 3) continue;
    if (!pl.up || !pl.baseA || !Number.isFinite(pl.baseHeight) || !Number.isFinite(pl.pitch)) continue;
    // Only planes that cover part of the room.
    if (!room.inner.some((p) => pointInPolygon(p, pl.outline)) && !pl.outline.some((p) => pointInPolygon(p, room.inner))) continue;
    const thick = Number.isFinite(pl.thickness) ? pl.thickness : 0;
    const k = pl.pitch / 12;
    const g = { x: k * pl.up.x, y: k * pl.up.y };
    const c0 = roofHeightAt(pl, { x: 0, y: 0 });
    out.push({ outline: pl.outline, c: c0 - elev - thick, g });
  }
  return out;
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

/** Which side of a shed vault is low: the side with more exterior wall (ties: t0). */
function lowSideAtMax(app: App, room: Room, f: RoomFrame): boolean {
  const ext = new Set(app.store.exteriorWalls(room.levelId).map((w) => w.id));
  let atMin = 0;
  let atMax = 0;
  for (const id of room.wallIds) {
    if (!ext.has(id)) continue;
    const w = app.store.wall(id);
    if (!w) continue;
    const ta = w.a.x * f.v.x + w.a.y * f.v.y;
    const tb = w.b.x * f.v.x + w.b.y * f.v.y;
    const tol = w.thickness / 2 + 2;
    const len = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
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
  const r: ResolvedCeiling = { room, spec, type, noCeilingReason, base, explicit, field: null, frame, peak: base, floorAbove };
  switch (type) {
    case 'none':
      break;
    case 'flat':
      r.field = flatField(base);
      break;
    case 'vaulted': {
      const lowAtMax = lowSideAtMax(app, room, frame) !== spec.flip;
      r.lowAtMax = lowAtMax;
      r.field = vaultedField(frame, base, spec.pitch, lowAtMax);
      r.peak = slopedPeak(frame, base, spec.pitch, 'vaulted');
      break;
    }
    case 'cathedral': {
      const pieces = spec.followRoof ? roofPieces(app, room) : [];
      if (pieces.length) {
        r.followsRoof = true;
        r.field = roofField(pieces, base);
        r.peak = maxHeight(liftTriangles(room.inner, [], r.field), base);
      } else {
        r.field = cathedralField(frame, base, spec.pitch);
        r.peak = slopedPeak(frame, base, spec.pitch, 'cathedral');
      }
      break;
    }
    case 'tray': {
      // A tray can't be raised into a floor structure that carries rooms above: drop its band instead.
      const recess = spec.trayRecess && !floorAbove;
      r.trayDropped = spec.trayRecess && floorAbove;
      const tray = trayLayout(room.inner, base, { inset: spec.trayInset, rise: spec.trayRise, sides: spec.traySides, recess });
      r.tray = tray;
      r.field = tray ? trayField(tray) : flatField(base);
      r.peak = tray ? tray.topY : base;
      break;
    }
    case 'coffered':
      r.field = flatField(base);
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
 * Ceiling height above the floor at a plan point on a level: the ceiling of
 * the room there (sloped ceilings at that point), else the level's height.
 */
export function ceilingHeightAt(app: App, levelId: string, p: Vec2, fresh = false): number {
  const room = app.store.roomAt(levelId, p);
  const levelHeight = app.store.level(levelId)?.height ?? app.store.data.settings.ceilingHeight;
  if (!room) return levelHeight;
  const r = resolveCeiling(app, room, fresh);
  if (!r.field) return r.base;
  return r.field.at(p);
}
