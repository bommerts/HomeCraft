// Pure wall-type logic: thicknesses, where each layer sits across a wall,
// which side of a wall faces outside, and the plan normalization that keeps
// every wall's type, thickness and layer orientation consistent.

import { add, detectFaces, norm, perp, pointInPolygon, scale, sub, type Stretch, type Vec2 } from '../../core/geometry';
import { clone, definesRooms, migrationSourceVersion, newId, type PlanData, type Wall, type WallMerge } from '../../core/model';
import { roomTypes, wallKindOf } from '../../core/registry';
import type { WallLayer, WallType } from '../../core/shared';
import { formatLength } from '../../core/units';
import { DEFAULT_EXTERIOR, DEFAULT_INTERIOR, defaultWallTypes, GLASS_WALL, glassWallType } from './library';

/** How a wall picks its type automatically: by where it is, or always the plan's exterior/interior default. */
export type TypeAuto = 'position' | 'exterior' | 'interior';

/** Chief's Align Pony Walls at: Outer Surface, Main Layer Outside, Wall Center, Main Layer Inside, Inner Surface. */
export type PonyAlign = 'exterior' | 'main-outside' | 'center' | 'main-inside' | 'interior';

export const PONY_ALIGNS: PonyAlign[] = ['exterior', 'main-outside', 'center', 'main-inside', 'interior'];

export const ALIGN_LABELS: Record<PonyAlign, string> = {
  exterior: 'Outer Surface',
  'main-outside': 'Main Layer Outside',
  center: 'Wall Center',
  'main-inside': 'Main Layer Inside',
  interior: 'Inner Surface',
};

export interface PonyWall {
  /** Height of the split above the floor. */
  height: number;
  /** Wall type of the lower part (the wall's own type is the upper part). */
  lowerTypeId: string;
  /** Which surfaces of the upper and lower parts line up. Default 'interior'. */
  align?: PonyAlign;
  /** A cap (water table) over the top of the lower wall, projecting past its exterior face (Chief: Wall Cap panel). */
  cap?: boolean;
}

/** Pony Wall Defaults: what the Pony Wall tool and the Pony Wall check box start from. */
export interface PonyDefaults {
  /** Lower wall type of exterior pony walls (interior pony walls use their own type). */
  lowerTypeId?: string;
  height?: number;
  align?: PonyAlign;
  cap?: boolean;
}

declare module '../../core/model' {
  interface Wall {
    /** A pony (split) wall: a different wall type below `height`. */
    pony?: PonyWall;
    /** The type follows the plan defaults (see TypeAuto) instead of being chosen by hand. */
    typeAuto?: TypeAuto;
    /** Side that faced outside when the layers were last oriented automatically. */
    extSide?: 'left' | 'right';
  }
  interface PlanSettings {
    /** Default wall type ids for exterior and interior walls. */
    exteriorWallType?: string;
    interiorWallType?: string;
    /** Pony Wall Defaults. */
    ponyDefaults?: PonyDefaults;
  }
}

export const EPS = 1e-3;
/** Smallest main layer a thickness edit may leave (Chief: 1/16"). */
export const MIN_MAIN = 1 / 16;
export const DEFAULT_PONY_HEIGHT = 36;
/** The cap over a lower pony wall: thickness and how far it projects past the lower wall's exterior face. */
export const CAP_HEIGHT = 1.5;
export const CAP_OVERHANG = 1;

const near = (a: number, b: number, eps = EPS): boolean => Math.abs(a - b) <= eps;

// ---------------------------------------------------------------------------
// Types and layers

export function typeThickness(t: WallType): number {
  let s = 0;
  for (const l of t.layers) s += Math.max(0, l.thickness);
  return Math.round(s * 1e6) / 1e6;
}

export function findType(d: Pick<PlanData, 'wallTypes'>, id: string | undefined): WallType | undefined {
  return id ? d.wallTypes?.find((t) => t.id === id) : undefined;
}

/** Is a wall drawn and built as a standard layered wall (not a divider, railing or other special kind)? */
export function isLayeredWall(w: Pick<Wall, 'kind'>): boolean {
  const k = wallKindOf(w);
  return !k.draw2d && !k.build3d && k.hostsOpenings !== false;
}

/** Can the user give this wall a type at all (everything but invisible dividers)? */
export function canHaveType(w: Pick<Wall, 'kind'>): boolean {
  const k = wallKindOf(w);
  return !(k.hostsOpenings === false && k.exterior === false);
}

/** +1 when the exterior face of the wall is on its left side (perp of a->b), -1 when on its right. */
export function exteriorSign(w: Pick<Wall, 'reverseLayers'>): 1 | -1 {
  return w.reverseLayers ? -1 : 1;
}

export interface LayerBand {
  layer: WallLayer;
  index: number;
  /** Perpendicular offsets from the wall centerline (positive = the wall's left side) of the layer's two faces. */
  o0: number;
  o1: number;
}

/**
 * Where each layer of `t` lies across wall `w`, exterior first. The layers
 * are fitted to the wall's thickness (they match after normalization).
 * `faceAt` shifts the band: the exterior face sits `faceAt` from the
 * centerline instead of thickness / 2 (used for the lower part of pony walls).
 */
export function layerBands(w: Pick<Wall, 'thickness' | 'reverseLayers'>, t: WallType, faceAt?: number): LayerBand[] {
  const total = typeThickness(t);
  const sign = exteriorSign(w);
  const k = faceAt === undefined && total > 0 ? w.thickness / total : 1;
  const start = faceAt ?? w.thickness / 2;
  const out: LayerBand[] = [];
  let e = 0;
  t.layers.forEach((layer, index) => {
    const th = Math.max(0, layer.thickness) * k;
    out.push({ layer, index, o0: sign * (start - e), o1: sign * (start - e - th) });
    e += th;
  });
  return out;
}

/** The first (or last) layer that is visible on a face: air gaps and empty layers are skipped. */
export function faceLayer(t: WallType, which: 'exterior' | 'interior'): WallLayer | undefined {
  const list = t.layers.filter((l) => l.role !== 'air' && l.thickness > 0);
  return which === 'exterior' ? list[0] : list[list.length - 1];
}

/** Which face ('exterior' / 'interior') of the wall's type is on a geometric side. */
export function faceOnSide(w: Pick<Wall, 'reverseLayers'>, side: 'left' | 'right'): 'exterior' | 'interior' {
  return (side === 'left') === !w.reverseLayers ? 'exterior' : 'interior';
}

/** Is `t` a sensible default for a use? */
const usable = (t: WallType | undefined, use: 'exterior' | 'interior'): boolean => !!t && (t.use === undefined || t.use === use || t.use === 'other');

/** The plan's default type for exterior or interior walls. */
export function defaultType(d: PlanData, which: 'exterior' | 'interior'): WallType | undefined {
  const id = which === 'exterior' ? d.settings.exteriorWallType : d.settings.interiorWallType;
  return findType(d, id) ?? d.wallTypes?.find((t) => t.use === which) ?? d.wallTypes?.[0];
}

/** Two types are built the same (layers and main layer). */
export function sameBuild(a: WallType, b: WallType): boolean {
  return a.main === b.main && JSON.stringify(a.layers) === JSON.stringify(b.layers);
}

/** "Siding-6 (8 1/4")" -> "Siding-6". */
export function baseName(name: string): string {
  return name.replace(/\s*\([^()]*\)\s*$/, '').trim() || name;
}

export function uniqueName(types: WallType[], want: string, exceptId?: string): string {
  const taken = new Set(types.filter((t) => t.id !== exceptId).map((t) => t.name.toLowerCase()));
  if (!taken.has(want.toLowerCase())) return want;
  for (let i = 2; ; i++) {
    const n = `${want} ${i}`;
    if (!taken.has(n.toLowerCase())) return n;
  }
}

/** Thickness the main layer of `type` would need for a total of `thickness`. */
export function mainAfter(type: WallType, thickness: number): number {
  const main = type.layers[Math.min(Math.max(0, type.main), type.layers.length - 1)];
  return main ? main.thickness + thickness - typeThickness(type) : 0;
}

/**
 * The type a wall of `type` gets when its total thickness is set to
 * `thickness` by hand (Chief Architect behaviour): a copy of the type whose
 * main layer absorbs the difference, named after the new thickness. An
 * existing type built the same way is reused. `minMain` limits how thin the
 * main layer may get. Returns the (possibly new, already added) type.
 */
export function typeForThickness(d: PlanData, type: WallType, thickness: number, minMain = MIN_MAIN): WallType {
  const mainIdx = Math.min(Math.max(0, type.main), type.layers.length - 1);
  if (!type.layers[mainIdx]) return type;
  const layers = clone(type.layers);
  layers[mainIdx].thickness = Math.max(minMain, Math.round(mainAfter(type, thickness) * 1e4) / 1e4);
  const candidate: WallType = { id: '', name: '', layers, main: mainIdx, ...(type.use ? { use: type.use } : {}) };
  if (sameBuild(candidate, type)) return type;
  const types = d.wallTypes ?? (d.wallTypes = []);
  const existing = types.find((t) => sameBuild(t, candidate) && (t.use ?? '') === (type.use ?? ''));
  if (existing) return existing;
  candidate.id = newId('wt');
  candidate.name = uniqueName(types, `${baseName(type.name)} (${formatLength(typeThickness(candidate))})`);
  types.push(candidate);
  return candidate;
}

// ---------------------------------------------------------------------------
// Position: which side of a wall faces outside

export interface RoomRegion {
  poly: Vec2[];
  /** Decks, courts, porches: they count as outside for siding. */
  outdoor: boolean;
}

/** The rooms of a level, and the stretches of its room-bounding walls (between T points) with the rooms beside them. */
export interface LevelRooms {
  regions: RoomRegion[];
  /** By wall id; `left` and `right` index `regions` (-1: outside). */
  stretches: Map<string, Stretch[]>;
}

/** Rooms on a level as plain polygons (centerline outlines), from the walls alone, with the walls' stretches. */
export function levelRooms(d: PlanData, levelId: string): LevelRooms {
  const stretches = new Map<string, Stretch[]>();
  const walls = d.walls.filter((w) => w.levelId === levelId && definesRooms(w));
  if (walls.length < 3) return { regions: [], stretches };
  const tags = d.roomTags.filter((t) => t.levelId === levelId);
  const faces = detectFaces(walls);
  const regions = faces.rooms.map((r) => {
    const tag = tags.find((t) => pointInPolygon(t.at, r.center));
    const kind = roomTypes.get(tag?.type ?? '')?.kind ?? 'interior';
    return { poly: r.center, outdoor: kind === 'exterior' || kind === 'porch' };
  });
  for (const st of faces.stretches) {
    let list = stretches.get(st.wallId);
    if (!list) stretches.set(st.wallId, (list = []));
    list.push(st);
  }
  return { regions, stretches };
}

/** Rooms on a level as plain polygons (centerline outlines), from the walls alone. */
export function levelRegions(d: PlanData, levelId: string): RoomRegion[] {
  return levelRooms(d, levelId).regions;
}

export interface WallPosition {
  /** 'exterior' when at least one side (of some stretch) faces no indoor room. */
  position: 'exterior' | 'interior';
  /** The side facing outside when exactly one side does. */
  outside: 'left' | 'right' | null;
}

/**
 * Which side of wall `w` faces outside. Given the wall's stretches between T
 * points (levelRooms), the wall is exterior when any stretch is (a house
 * wall a garage tees into is exterior on either side of the garage), and its
 * outside is that of its longest stretch with an indoor room on one side
 * only. Otherwise (a wall that bounds no rooms) the points 3" off its faces
 * at its midpoint decide.
 */
export function wallPosition(w: Wall, regions: RoomRegion[], stretches?: Stretch[]): WallPosition {
  if (stretches?.length) {
    const indoor = (i: number): boolean => i >= 0 && !!regions[i] && !regions[i].outdoor;
    let exterior = false;
    let outside: 'left' | 'right' | null = null;
    let longest = 0;
    for (const st of stretches) {
      const left = indoor(st.left);
      const right = indoor(st.right);
      if (left && right) continue;
      exterior = true;
      if (left !== right && st.s1 - st.s0 > longest + 1e-9) {
        longest = st.s1 - st.s0;
        outside = left ? 'right' : 'left';
      }
    }
    return exterior ? { position: 'exterior', outside } : { position: 'interior', outside: null };
  }
  const u = norm(sub(w.b, w.a));
  const n = perp(u);
  const mid = scale(add(w.a, w.b), 0.5);
  const off = w.thickness / 2 + 3;
  const indoor = (p: Vec2): boolean => regions.some((r) => !r.outdoor && pointInPolygon(p, r.poly));
  const left = indoor(add(mid, scale(n, off)));
  const right = indoor(sub(mid, scale(n, off)));
  if (left && right) return { position: 'interior', outside: null };
  if (left) return { position: 'exterior', outside: 'right' };
  if (right) return { position: 'exterior', outside: 'left' };
  return { position: 'exterior', outside: null };
}

// ---------------------------------------------------------------------------
// Library sanity

function cleanLayer(raw: unknown): WallLayer | null {
  if (!raw || typeof raw !== 'object') return null;
  const l = raw as Partial<WallLayer>;
  const role = l.role === 'framing' || l.role === 'cladding' || l.role === 'air' ? l.role : 'standard';
  const thickness = Number(l.thickness);
  const out: WallLayer = {
    ...(l as object),
    name: String(l.name ?? 'Layer'),
    thickness: Number.isFinite(thickness) && thickness >= 0 ? thickness : 0.5,
    material: typeof l.material === 'string' && l.material ? l.material : 'default',
    role,
  };
  if (role !== 'framing') {
    delete out.stud;
    delete out.spacing;
  }
  return out;
}

/** Make d.wallTypes a valid library (the default library when absent). Returns true when it was absent. */
export function ensureLibrary(d: PlanData): boolean {
  const fresh = !Array.isArray(d.wallTypes);
  if (fresh) d.wallTypes = defaultWallTypes();
  const seen = new Set<string>();
  const types: WallType[] = [];
  for (const raw of d.wallTypes as unknown[]) {
    if (!raw || typeof raw !== 'object') continue;
    const t = raw as Partial<WallType>;
    let id = typeof t.id === 'string' && t.id ? t.id : newId('wt');
    if (seen.has(id)) id = newId('wt');
    seen.add(id);
    const layers = (Array.isArray(t.layers) ? t.layers : []).map(cleanLayer).filter((l): l is WallLayer => !!l);
    if (!layers.length) layers.push({ name: 'Wall', thickness: 4.5, material: 'default', role: 'standard' });
    const main = Number.isInteger(t.main) && (t.main as number) >= 0 && (t.main as number) < layers.length ? (t.main as number) : 0;
    const use = t.use === 'exterior' || t.use === 'interior' || t.use === 'foundation' || t.use === 'railing' || t.use === 'other' ? t.use : undefined;
    types.push({ ...(t as object), id, name: String(t.name ?? 'Wall Type'), layers, main, ...(use ? { use } : {}) } as WallType);
    if (!use) delete types[types.length - 1].use;
  }
  if (!types.length) types.push(...defaultWallTypes());
  d.wallTypes = types;
  // Plan defaults
  const s = d.settings;
  if (!findType(d, s.exteriorWallType)) s.exteriorWallType = (findType(d, DEFAULT_EXTERIOR) ?? types.find((t) => usable(t, 'exterior')) ?? types[0]).id;
  if (!findType(d, s.interiorWallType)) s.interiorWallType = (findType(d, DEFAULT_INTERIOR) ?? types.find((t) => usable(t, 'interior')) ?? types[0]).id;
  return fresh;
}

/** New walls drawn with the plan's default thicknesses get the default types; keep those thicknesses in step. */
export function syncDefaultThickness(d: PlanData): void {
  const ext = defaultType(d, 'exterior');
  const int = defaultType(d, 'interior');
  if (ext) d.settings.exteriorWallThickness = typeThickness(ext);
  if (int) d.settings.interiorWallThickness = typeThickness(int);
}

// ---------------------------------------------------------------------------
// Migration and normalization

/**
 * Run on load: create the library for plans that have none and let their
 * walls pick types by position. Walls of the oldest files (v1) keep their
 * thickness, as Chief opens an older plan unchanged: each gets the type its
 * thickness and position call for (normalization gives a wall at a thickness
 * of its own a copy of the default type sized to it).
 */
export function migrateWallTypes(d: PlanData): void {
  const fresh = ensureLibrary(d);
  // Plans from before the Glass Wall tool get its type.
  if (!findType(d, GLASS_WALL)) d.wallTypes!.push(glassWallType());
  if (fresh) {
    const keepThickness = migrationSourceVersion() === 1;
    for (const w of d.walls) {
      if (!isLayeredWall(w)) continue;
      delete w.typeId;
      if (keepThickness) delete w.typeAuto;
      else w.typeAuto = 'position';
    }
  }
  syncDefaultThickness(d);
}

/**
 * Keep walls consistent with the wall types (run after every edit):
 * - walls without a type get the plan's exterior or interior default by position
 *   (a wall drawn at the interior default thickness gets the interior type; one
 *   drawn at another thickness gets a copy of the default sized to it);
 * - walls whose type follows the defaults (typeAuto) switch when that changes;
 * - every typed wall's thickness is its type's total; a thickness changed by
 *   hand gives the wall a copy of its type with the new thickness (Chief);
 * - exterior walls turn their exterior layer outside whenever the side that
 *   faces outside changes (a manual Reverse Layers stays until then);
 * - pony walls keep a valid lower type and split height.
 */
export function normalizeWallTypes(d: PlanData): void {
  ensureLibrary(d);
  const s = d.settings;
  const rooms = new Map<string, LevelRooms>();
  const roomsOf = (levelId: string): LevelRooms => {
    let r = rooms.get(levelId);
    if (!r) rooms.set(levelId, (r = levelRooms(d, levelId)));
    return r;
  };
  const extDefault = defaultType(d, 'exterior')!;
  const intDefault = defaultType(d, 'interior')!;
  for (const w of d.walls) {
    let t = findType(d, w.typeId);
    const layered = isLayeredWall(w);
    if (w.typeId && !t) {
      // Its type is gone (deleted elsewhere, or pasted from another plan).
      delete w.typeId;
      if (layered) w.typeAuto = 'position';
    }
    if (!layered) {
      if (w.typeAuto) {
        delete w.typeId;
        delete w.typeAuto;
        t = undefined;
      }
      delete w.pony;
      if (!t || !canHaveType(w)) {
        delete w.typeId;
        delete w.extSide;
        continue;
      }
    }
    let pos: WallPosition | null = null;
    const position = (): WallPosition => {
      if (pos) return pos;
      const r = roomsOf(w.levelId);
      return (pos = wallPosition(w, r.regions, r.stretches.get(w.id)));
    };
    const autoType = (mode: TypeAuto): WallType =>
      mode === 'exterior' ? extDefault : mode === 'interior' ? intDefault : position().position === 'interior' ? intDefault : extDefault;
    let fresh = false;
    if (!t) {
      fresh = true;
      if (w.typeAuto) t = autoType(w.typeAuto);
      else if (near(w.thickness, s.interiorWallThickness) && !near(s.interiorWallThickness, s.exteriorWallThickness)) {
        // Drawn with the Interior Wall tool.
        w.typeAuto = 'interior';
        t = intDefault;
      } else {
        t = autoType('position');
        if (near(w.thickness, s.exteriorWallThickness) || near(w.thickness, typeThickness(t))) w.typeAuto = 'position';
        else {
          // Drawn at a thickness of its own: a copy of the default sized to it, if that leaves a real main layer.
          if (mainAfter(t, w.thickness) >= 1) t = typeForThickness(d, t, w.thickness);
          else w.typeAuto = 'position';
        }
      }
      w.typeId = t.id;
    } else if (w.typeAuto) {
      const want = autoType(w.typeAuto);
      if (want.id !== t.id) {
        t = want;
        w.typeId = t.id;
        fresh = true;
      }
    }
    const total = typeThickness(t);
    if (!near(w.thickness, total)) {
      if (fresh || total <= 0) w.thickness = total > 0 ? total : w.thickness;
      else {
        // Thickness edited by hand: the wall gets its own copy of the type.
        t = typeForThickness(d, t, w.thickness);
        w.typeId = t.id;
        delete w.typeAuto;
        w.thickness = typeThickness(t);
      }
    }
    // Orientation: the exterior layer faces outside (when that side changes).
    const side = position().outside;
    if (side) {
      if (side !== w.extSide) {
        if (side === 'right') w.reverseLayers = true;
        else delete w.reverseLayers;
        w.extSide = side;
      }
    } else if (position().position === 'interior') delete w.extSide;
    // Pony walls
    if (w.pony) {
      const p = w.pony;
      if (!p || typeof p !== 'object') delete w.pony;
      else {
        if (!findType(d, p.lowerTypeId)) p.lowerTypeId = t.id;
        const h = Number(p.height);
        p.height = Math.min(Math.max(Number.isFinite(h) ? h : DEFAULT_PONY_HEIGHT, 1), Math.max(1, w.height - 1));
        if (!PONY_ALIGNS.includes(p.align as PonyAlign)) delete p.align;
        if (p.cap !== true) delete p.cap;
      }
    }
  }
  syncDefaultThickness(d);
}

/**
 * What counts when collinear walls merge (registerWallMergeSpec): not the
 * layer orientation worked out for where a wall is (an exterior wall turns
 * its exterior layer outside, and a wall drawn on beyond a room has no
 * outside yet), only a Reverse Layers the user chose against it; the merged
 * wall is oriented again from its whole length. A wall with no side
 * outside has nothing to keep it oriented to: the merged wall takes the
 * kept wall's layers. The Wall Type is compared per pair (wallTypeMergeCheck),
 * however it was chosen.
 */
export function wallTypeMergeSpec(w: Wall, spec: Record<string, unknown>): void {
  delete spec.extSide;
  if (w.extSide && !!w.reverseLayers !== (w.extSide === 'right')) spec.reverseLayers = true;
  else delete spec.reverseLayers;
  if (!isLayeredWall(w)) return;
  delete spec.typeId;
  delete spec.thickness;
  delete spec.typeAuto;
}

/**
 * Do two collinear walls have one Wall Type (registerWallMergeCheck; Chief:
 * "the same Wall Type and identical specifications")? Walls whose type
 * follows their position do, whatever type each has where it is now (a
 * house wall is exterior beside the outside and interior beside a garage
 * teeing into it; the merged wall gets one from its whole length). Any other
 * pair needs the same type and thickness, whether chosen by hand, by the
 * tool that drew it or by position.
 */
export function wallTypeMergeCheck(_d: PlanData, kept: Wall, other: Wall): boolean {
  if (!isLayeredWall(kept)) return true;
  if (kept.typeAuto === 'position' && other.typeAuto === 'position') return true;
  return kept.typeId === other.typeId && near(kept.thickness, other.thickness);
}

/**
 * Walls merged (registerWallMergeHook): the merged wall keeps the more
 * definite of the two ways its type was chosen: by hand, else a tool's
 * default, else by position (so a type the user picked does not start
 * following where the wall is).
 */
export function wallTypeMerged(_d: PlanData, m: WallMerge): void {
  const rank = (w: Wall): number => (!w.typeAuto ? 2 : w.typeAuto === 'position' ? 0 : 1);
  if (!isLayeredWall(m.kept) || rank(m.dropped) <= rank(m.kept)) return;
  if (m.dropped.typeAuto) m.kept.typeAuto = m.dropped.typeAuto;
  else delete m.kept.typeAuto;
}

/** A wall turned around (registerWallReverseHook; core turned its layers): the side that faced outside is named the other way. */
export function wallTypeReversed(_d: PlanData, w: Wall): void {
  if (w.extSide) w.extSide = w.extSide === 'left' ? 'right' : 'left';
}

/** Set every wall of a type to its current total thickness (after the type was edited). */
export function applyTypeThickness(d: PlanData): void {
  for (const w of d.walls) {
    const t = findType(d, w.typeId);
    if (t) {
      const total = typeThickness(t);
      if (total > 0) w.thickness = total;
    }
  }
  syncDefaultThickness(d);
}

// ---------------------------------------------------------------------------
// Pony walls

/** Distances from a type's exterior face to the outside and inside of its main layer. */
export function mainOffsets(t: WallType): { out: number; in: number } {
  const main = Math.min(Math.max(0, t.main), t.layers.length - 1);
  let e = 0;
  for (let i = 0; i < main; i++) e += Math.max(0, t.layers[i].thickness);
  return { out: e, in: e + Math.max(0, t.layers[main]?.thickness ?? 0) };
}

/** Pony Wall Defaults with every field filled. */
export function ponyDefaults(d: PlanData): Required<PonyDefaults> {
  const p = d.settings.ponyDefaults ?? {};
  const h = Number(p.height);
  return {
    lowerTypeId: findType(d, p.lowerTypeId)?.id ?? findType(d, 'stone-8')?.id ?? defaultType(d, 'exterior')?.id ?? '',
    height: Number.isFinite(h) && h >= 1 ? h : DEFAULT_PONY_HEIGHT,
    align: PONY_ALIGNS.includes(p.align as PonyAlign) ? (p.align as PonyAlign) : 'main-inside',
    cap: p.cap !== false,
  };
}

/** A new pony setting for a wall from the Pony Wall Defaults (exterior walls get the default lower type, interior ones their own type). */
export function newPony(d: PlanData, w: Pick<Wall, 'height' | 'extSide' | 'typeId'>, exterior = !!w.extSide): PonyWall {
  const def = ponyDefaults(d);
  const lower = exterior ? findType(d, def.lowerTypeId) : findType(d, w.typeId);
  const lowerId = lower?.id ?? def.lowerTypeId;
  return {
    height: Math.min(def.height, Math.max(1, w.height - 12)),
    lowerTypeId: lowerId,
    ...(def.align !== 'interior' ? { align: def.align } : {}),
    ...(def.cap && exterior ? { cap: true } : {}),
  };
}

/**
 * Across-wall extent of the lower part of a pony wall, as perpendicular
 * offsets from the centerline: `faceAt` is where the lower type's exterior
 * face sits (signed like layerBands), `lo..hi` the band it covers.
 */
export function ponyBand(w: Wall, lower: WallType, upper?: WallType): { faceAt: number; lo: number; hi: number } {
  const T = w.thickness;
  const TL = typeThickness(lower);
  const align = w.pony?.align ?? 'interior';
  // e0: how far in from the upper wall's exterior face the lower part's exterior face is.
  let e0: number;
  if ((align === 'main-outside' || align === 'main-inside') && upper) {
    // The main layers line up (Chief positions walls about their main layers).
    const k = typeThickness(upper) > 0 ? T / typeThickness(upper) : 1;
    const up = mainOffsets(upper);
    const lo = mainOffsets(lower);
    e0 = align === 'main-outside' ? up.out * k - lo.out : up.in * k - lo.in;
  } else if (align === 'exterior' || align === 'main-outside') e0 = 0;
  else if (align === 'center') e0 = (T - TL) / 2;
  else e0 = T - TL;
  const sign = exteriorSign(w);
  const faceAt = T / 2 - e0;
  const a = sign * faceAt;
  const b = sign * (faceAt - TL);
  return { faceAt, lo: Math.min(a, b), hi: Math.max(a, b) };
}
