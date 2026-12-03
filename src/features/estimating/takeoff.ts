// This feature's own estimators: flooring per room, paint on wall faces and
// ceilings (with primer), ceiling drywall, and counts of library objects in
// the categories no other feature estimates. Every line carries its floor,
// room and source entities so the Materials List can be scoped to a floor,
// a room or the selection.

import type { App } from '../../core/app';
import { pointInPolygon, polygonArea, type Vec2 } from '../../core/geometry';
import type { Level, Opening, Room, Wall } from '../../core/model';
import { catalog, estimators, floorHoleSources, materialDefs, roomKind, wallKinds, type EntityRef } from '../../core/registry';
import { formatArea, formatLength, isMetric } from '../../core/units';
import { faceSpans, paintedFace, stretchAt, wallTopAt, type FaceSpan } from '../rooms/faces';
import { roomCeilingHeight, roomName } from '../rooms/index';
import { wallHooks } from '../walls/index';
import { objectPrice } from './prices';
import { PRIMER_COVERAGE, settingsOf, type TakeoffLine } from './types';

export const OWN_ESTIMATORS = {
  flooring: 'estimating-flooring',
  paint: 'estimating-paint',
  ceilings: 'estimating-ceilings',
  objects: 'estimating-objects',
} as const;

export const OWN_ESTIMATOR_IDS = new Set<string>(Object.values(OWN_ESTIMATORS));

/**
 * Library categories whose objects are counted here (others are estimated by
 * their own features), with Chief's Materials List category for them [M
 * p.1054]: furnishings are Furniture, fixtures (plumbing, fireplaces) are
 * Fixtures, appliances are Appliance, posts and beams are Framing.
 */
export const COUNTED_OBJECT_CATEGORIES: Record<string, { category: string; subcategory?: string }> = {
  Furniture: { category: 'Furniture' },
  Decor: { category: 'Furniture', subcategory: 'Decor' },
  Appliances: { category: 'Appliance' },
  Plumbing: { category: 'Fixtures', subcategory: 'Plumbing' },
  Fireplaces: { category: 'Fixtures', subcategory: 'Fireplaces' },
  Outdoor: { category: 'Furniture', subcategory: 'Outdoor' },
  Structure: { category: 'Framing', subcategory: 'Structure' },
};

/**
 * Library categories that another feature's estimator already counts when it
 * is loaded (fixtures: appliances, plumbing fixtures and fireplaces; structure:
 * columns and soffits). Those objects are left to that estimator so they are
 * not counted twice.
 */
const DEFERRED_OBJECT_CATEGORIES: Record<string, string> = {
  Appliances: 'fixtures',
  Plumbing: 'fixtures',
  Fireplaces: 'fixtures',
  Structure: 'structure',
};

/** The core estimator that measures ceiling drywall by ceiling type (sloped, tray, coffered), when loaded. */
const CEILING_DRYWALL_ESTIMATOR = 'ceilings';

const SQIN_PER_SF = 144;

// ---------------------------------------------------------------------------
// Helpers

/** "floor-gray-wash" -> "Floor Gray Wash". */
export function humanize(id: string): string {
  return id
    .split(/[-_/]+/)
    .filter(Boolean)
    .map((w) => w[0].toUpperCase() + w.slice(1))
    .join(' ');
}

export function materialName(id: string): string {
  return materialDefs.get(id)?.name ?? humanize(id);
}

/** A paint finish (materials in a "Paint" library category, or paint-* ids). */
export function isPaint(id: string): boolean {
  const def = materialDefs.get(id);
  if (def) return /^paint\b/i.test(def.category.trim());
  return id.startsWith('paint-');
}

/** Ground, paving and slab materials are not flooring (site work and foundations estimate them). */
export function isNonFlooring(id: string): boolean {
  if (/^(concrete|asphalt|gravel|mulch|dirt|sand|ground-|water|pavers-|flagstone|block-)/.test(id)) return true;
  const cat = materialDefs.get(id)?.category ?? '';
  return /\b(site|ground|paving|landscap)/i.test(cat);
}

export function centroid(poly: Vec2[]): Vec2 {
  const a = polygonArea(poly);
  if (Math.abs(a) < 1e-9) {
    const n = Math.max(poly.length, 1);
    return { x: poly.reduce((s, p) => s + p.x, 0) / n, y: poly.reduce((s, p) => s + p.y, 0) / n };
  }
  let cx = 0;
  let cy = 0;
  for (let i = 0; i < poly.length; i++) {
    const p = poly[i];
    const q = poly[(i + 1) % poly.length];
    const f = p.x * q.y - q.x * p.y;
    cx += (p.x + q.x) * f;
    cy += (p.y + q.y) * f;
  }
  return { x: cx / (6 * a), y: cy / (6 * a) };
}

/** Area of the holes (stairwells...) whose centre lies in `poly`, capped at the polygon's area. */
export function holeArea(poly: Vec2[], holes: Vec2[][]): number {
  let cut = 0;
  for (const h of holes) {
    if (h.length < 3) continue;
    if (pointInPolygon(centroid(h), poly)) cut += Math.abs(polygonArea(h));
  }
  return Math.min(cut, Math.abs(polygonArea(poly)));
}

function holesOf(app: App, level: Level | undefined): Vec2[][] {
  if (!level) return [];
  const out: Vec2[][] = [];
  for (const s of floorHoleSources.all()) {
    try {
      out.push(...s.holes(app, level));
    } catch (err) {
      console.error(`Floor holes "${s.id}" failed`, err);
    }
  }
  return out;
}

/** "@ 350 sf/gal × 2 coats" (or m²/L in metric). */
export function coverageText(sfPerGal: number, coats: number): string {
  const rate = isMetric() ? `${(Math.round(((sfPerGal * 0.09290304) / 3.785411784) * 10) / 10).toString()} m²/L` : `${Math.round(sfPerGal)} sf/gal`;
  return `@ ${rate}${coats > 1 ? ` × ${coats} coats` : ', 1 coat'}`;
}

const roomRef = (room: Room): EntityRef => ({ type: 'room', id: room.id });

function roomAtPoint(rooms: Room[], p: Vec2): Room | undefined {
  return rooms.find((r) => pointInPolygon(p, r.inner));
}

// ---------------------------------------------------------------------------
// Flooring

export function flooringLines(app: App): TakeoffLine[] {
  const store = app.store;
  const plan = store.data;
  const st = settingsOf(plan.estimateSettings);
  const out: TakeoffLine[] = [];
  for (const level of plan.levels) {
    const holes = holesOf(app, level);
    for (const room of store.rooms(level.id)) {
      const kind = roomKind(room);
      // Open-below rooms have no floor; decks and courts are the deck feature's.
      if (kind === 'open-below' || kind === 'exterior') continue;
      const mat = plan.materials[`${room.id}:floor`] ?? 'floor-oak';
      if (isNonFlooring(mat)) continue;
      const area = Math.max(0, room.area - holeArea(room.inner, holes));
      if (area < 1) continue;
      const sf = area / SQIN_PER_SF;
      out.push({
        category: 'Flooring',
        item: materialName(mat),
        code: `flooring/${mat}`,
        qty: sf,
        extra: (sf * st.flooringWaste) / 100,
        unit: 'sf',
        notes: `${roomName(room)}: ${formatArea(area)} + ${st.flooringWaste}% waste`,
        levelId: level.id,
        roomId: room.id,
        refs: [roomRef(room)],
        label: roomName(room),
        source: OWN_ESTIMATORS.flooring,
      });
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Wall paint

/** The material of the part of a wall side that looks into a room (null: outside): painted (its section, else the side), else the wall's own. */
function faceMaterial(app: App, w: Wall, side: 'left' | 'right', roomId: string | null): string {
  const painted = paintedFace(app.store.data, w.id, side, roomId);
  if (painted) return painted;
  for (const h of wallHooks.faceMaterial) {
    try {
      const m = h(w, side);
      if (m) return m;
    } catch (err) {
      console.error('Wall hook failed', err);
    }
  }
  return 'paint-white';
}

/** A wall face's paintable area: length × height less the openings in it (square inches). */
export function faceArea(length: number, height: number, openings: { width: number; height: number; sill: number }[]): number {
  let area = length * height;
  for (const o of openings) {
    const top = Math.min(o.sill + o.height, height);
    const bottom = Math.max(o.sill, 0);
    area -= Math.min(o.width, length) * Math.max(0, top - bottom);
  }
  return Math.max(0, area);
}

export interface WallFace {
  wall: Wall;
  side: 'left' | 'right';
  level: Level;
  /** The room the face looks into (undefined = outside). */
  room?: Room;
  exterior: boolean;
  /** Square inches. */
  area: number;
  material: string;
  /** Where the face runs along the wall from its end a (a wall others tee into has a face per room on each side). */
  s0: number;
  s1: number;
  /** The wall's stretches it belongs to, along its centerline from end a. */
  stretch: { s0: number; s1: number };
}

/**
 * Every visible face of the standard walls on every level, with the room it
 * faces: one per run of a wall side looking into one room (`perStretch`:
 * one per stretch), so a wall that others tee into gives the same faces kept
 * whole as split at its T's.
 */
export function wallFaces(app: App, opts: { perStretch?: boolean } = {}): WallFace[] {
  const store = app.store;
  const out: WallFace[] = [];
  const openingsByWall = new Map<string, Opening[]>();
  for (const o of store.data.openings) {
    let list = openingsByWall.get(o.wallId);
    if (!list) openingsByWall.set(o.wallId, (list = []));
    list.push(o);
  }
  for (const level of store.data.levels) {
    const outlines = store.outlines(level.id);
    const below = !!store.levelBelow(level.id);
    for (const w of store.wallsOn(level.id)) {
      // Kinds with their own 3D (railings, invisible dividers, foundations...) have no paintable faces.
      if (wallKinds.get(w.kind ?? 'wall')?.build3d) continue;
      if (!outlines.get(w.id)) continue;
      const openings = openingsByWall.get(w.id) ?? [];
      for (const side of ['left', 'right'] as const) {
        const spans = faceSpans(store, w, side);
        // Each door or window cuts the face of the stretch it is in.
        const holes = new Map<FaceSpan, Opening[]>();
        for (const o of openings) {
          const st = stretchAt(store, w, o.offset);
          const mine = spans.filter((s) => s.stretch === st);
          const span = mine.find((s) => o.offset >= s.f0 && o.offset <= s.f1) ?? mine[0];
          if (span) holes.set(span, [...(holes.get(span) ?? []), o]);
        }
        let face: WallFace | null = null;
        for (const span of spans) {
          const room = span.room ?? undefined;
          const kind = room ? roomKind(room) : undefined;
          if (kind === 'attic') continue;
          const exterior = !room || kind === 'exterior';
          // A raked top where the stretch starts (each piece of a raked wall split at its T's has its own height there).
          const top = wallTopAt(w, span.stretch.s0);
          const height = exterior ? top + (below ? level.floorThickness : 0) : Math.min(top, roomCeilingHeight(app, room!));
          const area = faceArea(span.f1 - span.f0, height, holes.get(span) ?? []);
          const material = faceMaterial(app, w, side, room?.id ?? null);
          const onRoom = exterior ? undefined : room;
          // The side runs on past a T on the far side: one face while it looks into the same room.
          if (!opts.perStretch && face && face.room === onRoom && face.exterior === exterior && face.material === material && Math.abs(face.s1 - span.f0) < 0.01) {
            face.area += area;
            face.s1 = span.f1;
            face.stretch.s1 = span.stretch.s1;
            continue;
          }
          if (face && face.area >= 1) out.push(face);
          face = { wall: w, side, level, room: onRoom, exterior, area, material, s0: span.f0, s1: span.f1, stretch: { s0: span.stretch.s0, s1: span.stretch.s1 } };
        }
        if (face && face.area >= 1) out.push(face);
      }
    }
  }
  return out;
}

export function paintLines(app: App): TakeoffLine[] {
  const st = settingsOf(app.store.data.estimateSettings);
  const coverage = coverageText(st.paintCoverage, st.paintCoats);
  const out: TakeoffLine[] = [];
  for (const f of wallFaces(app)) {
    if (!isPaint(f.material)) continue;
    const sf = f.area / SQIN_PER_SF;
    const refs: EntityRef[] = [{ type: 'wall', id: f.wall.id }];
    if (f.room) refs.push(roomRef(f.room));
    const label = f.room ? roomName(f.room) : 'Exterior';
    const where = f.exterior ? 'exterior' : 'interior';
    const base = { levelId: f.level.id, roomId: f.room?.id, refs, label, area: f.area, source: OWN_ESTIMATORS.paint };
    out.push({
      ...base,
      // Chief: wall coverings are Interior Trim; an exterior finish belongs with the Siding.
      category: f.exterior ? 'Siding' : 'Interior Trim',
      subcategory: 'Paint',
      item: `${materialName(f.material)} — ${where} walls`,
      code: `paint/${where}/${f.material}`,
      qty: (sf * st.paintCoats) / st.paintCoverage,
      unit: 'gal',
      detail: coverage,
      notes: `${label}: ${formatArea(f.area)} ${coverage}`,
    });
    if (!f.exterior && st.primer) {
      const primer = coverageText(PRIMER_COVERAGE, 1);
      out.push({
        ...base,
        category: 'Interior Trim',
        subcategory: 'Paint',
        item: 'Drywall primer (PVA)',
        code: 'primer/interior',
        qty: sf / PRIMER_COVERAGE,
        unit: 'gal',
        detail: primer,
        notes: `${label}: ${formatArea(f.area)} ${primer}`,
      });
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Ceilings: drywall, primer and paint (or another ceiling finish)

export function ceilingLines(app: App): TakeoffLine[] {
  const store = app.store;
  const plan = store.data;
  const st = settingsOf(plan.estimateSettings);
  const coverage = coverageText(st.paintCoverage, st.paintCoats);
  const out: TakeoffLine[] = [];
  // The ceilings feature measures ceiling drywall itself (on the slope, tray sides, coffer beams) when it is loaded.
  const drywallElsewhere = !!estimators.get(CEILING_DRYWALL_ESTIMATOR);
  for (const level of plan.levels) {
    const above = store.levelAbove(level.id);
    // Stairwells in the floor above and rooms above that are open to this level cut the ceiling.
    const holes = above ? [...holesOf(app, above), ...store.rooms(above.id).filter((r) => roomKind(r) === 'open-below').map((r) => r.center)] : [];
    for (const room of store.rooms(level.id)) {
      const kind = roomKind(room);
      if (kind === 'exterior' || kind === 'attic') continue;
      const area = Math.max(0, room.area - holeArea(room.inner, holes));
      if (area < 1) continue;
      const sf = area / SQIN_PER_SF;
      const mat = plan.materials[`${room.id}:ceiling`] ?? 'paint-ceiling';
      const label = roomName(room);
      const base = { levelId: level.id, roomId: room.id, refs: [roomRef(room)], label, source: OWN_ESTIMATORS.ceilings };
      if (!isPaint(mat)) {
        out.push({
          ...base,
          // Chief lists ceiling finish materials under Wallboard [M p.838].
          category: 'Wallboard',
          subcategory: 'Ceiling',
          item: `${materialName(mat)} — ceiling`,
          code: `ceiling-finish/${mat}`,
          qty: sf,
          unit: 'sf',
          notes: `${label}: ${formatArea(area)}`,
        });
        continue;
      }
      if (!drywallElsewhere) out.push({
        ...base,
        category: 'Wallboard',
        subcategory: 'Ceiling',
        item: `${isMetric() ? '12.5 mm' : formatLength(0.5, 'in')} ceiling drywall — hang, tape & finish`,
        code: 'drywall/ceiling',
        qty: sf,
        unit: 'sf',
        notes: `${label}: ${formatArea(area)}`,
      });
      if (st.primer) {
        const primer = coverageText(PRIMER_COVERAGE, 1);
        out.push({
          ...base,
          category: 'Interior Trim',
          subcategory: 'Paint',
          item: 'Drywall primer (PVA)',
          code: 'primer/interior',
          qty: sf / PRIMER_COVERAGE,
          unit: 'gal',
          area,
          detail: primer,
          notes: `${label}: ${formatArea(area)} ${primer}`,
        });
      }
      out.push({
        ...base,
        category: 'Interior Trim',
        subcategory: 'Paint',
        item: `${materialName(mat)} — ceilings`,
        code: `paint/ceiling/${mat}`,
        qty: (sf * st.paintCoats) / st.paintCoverage,
        unit: 'gal',
        area,
        detail: coverage,
        notes: `${label}: ${formatArea(area)} ${coverage}`,
      });
    }
  }
  return out;
}

// ---------------------------------------------------------------------------
// Library objects

export function objectLines(app: App): TakeoffLine[] {
  const store = app.store;
  const out: TakeoffLine[] = [];
  const roomsByLevel = new Map<string, Room[]>();
  for (const o of store.data.objects) {
    const item = catalog.get(o.catalogId);
    if (!item) continue;
    const top = item.category.split('/')[0].trim();
    const counted = COUNTED_OBJECT_CATEGORIES[top];
    if (!counted) continue;
    const owner = DEFERRED_OBJECT_CATEGORIES[top];
    if (owner && estimators.get(owner)) continue;
    let rooms = roomsByLevel.get(o.levelId);
    if (!rooms) roomsByLevel.set(o.levelId, (rooms = store.rooms(o.levelId)));
    const room = roomAtPoint(rooms, { x: o.x, y: o.y });
    const price = objectPrice(top, item.name, [...(item.keywords ?? []), ...item.category.split('/').slice(1)]);
    const label = o.label || (room ? roomName(room) : undefined);
    out.push({
      category: counted.category,
      ...(counted.subcategory ? { subcategory: counted.subcategory } : {}),
      item: item.name,
      code: `object/${item.id}`,
      qty: 1,
      unit: 'ea',
      unitCost: price.unitCost,
      labor: price.labor,
      notes: label,
      levelId: o.levelId,
      roomId: room?.id,
      refs: [{ type: 'object', id: o.id }],
      label,
      ...(o.label ? { planLabel: o.label } : {}),
      source: OWN_ESTIMATORS.objects,
    });
  }
  return out;
}
