// The house model: levels, walls, the doors/windows set into them, room tags,
// placed library objects, and whatever collections features add, with
// undo/redo. Lengths are inches. Plan x runs right, plan y runs down the
// screen; 3D world X = plan x, world Z = plan y, world Y is up.
//
// Features extend these interfaces with TypeScript module augmentation, e.g.
//
//   declare module '../../core/model' {
//     interface PlanData { stairs?: Stair[] }
//     interface Wall { typeId?: string }
//   }
//
// Added fields must be optional. Fill defaults with registerMigration /
// registerNormalizer instead of making core code aware of them.

import {
  Vec2,
  add,
  closestOnSegment,
  dist,
  dot,
  labelPoint,
  lerp,
  norm,
  perp,
  pointInPolygon,
  samePoint,
  scale,
  sub,
  detectFaces,
  computeWallOutlines,
  Room as GeoRoom,
  WallOutline,
} from './geometry';

// ---------------------------------------------------------------------------
// Data types

export interface Level {
  id: string;
  /** "Floor 1", "Basement"... */
  name: string;
  /** Floor-to-ceiling height; the default height of walls on this level. */
  height: number;
  /** Thickness of the floor structure under this level's floor (joists + subfloor). */
  floorThickness: number;
  /** 'basement' levels sit below the first 'floor' level, which is at elevation 0. */
  kind: 'floor' | 'basement';
  /** Height of this level's finished floor. Derived by normalize(); do not edit. */
  elevation: number;
}

export interface Wall {
  id: string;
  levelId: string;
  a: Vec2;
  b: Vec2;
  thickness: number;
  height: number;
  /**
   * 'wall' when absent. 'divider' is an invisible room divider. Features
   * register more kinds (e.g. 'railing', 'foundation') with registerWallKind.
   */
  kind?: string;
}

export type OpeningKind = 'door' | 'window' | 'opening';

export interface Opening {
  id: string;
  wallId: string;
  kind: OpeningKind;
  /** Style id registered with registerOpeningStyle ('hinged', 'casement', ...). Absent = the kind's default. */
  style?: string;
  /** Distance from wall end `a` to the opening's center, along the wall. */
  offset: number;
  width: number;
  height: number;
  /** Height of the bottom of the opening above the floor (0 for doors). */
  sill: number;
  /** Doors: hinge at the end nearer `a` (false) or `b` (true). */
  hingeAtB?: boolean;
  /** Doors: swing toward the wall's left side (false) or right side (true). */
  swingRight?: boolean;
}

/**
 * Settings attached to a detected room. Rooms themselves are derived from the
 * walls; a tag sits at a point inside the room and is matched to whichever
 * room contains it. Tags are re-centred in their room after every edit.
 */
export interface RoomTag {
  id: string;
  levelId: string;
  at: Vec2;
  /** Shown as the room's label; falls back to the room type's label. */
  name?: string;
  /** Room type id registered with registerRoomType ('kitchen', 'bath', ...). */
  type?: string;
}

/**
 * An instance of a library (catalog) item: furniture, cabinets, fixtures,
 * appliances, electrical devices, plants, columns and so on.
 */
export interface PlacedObject {
  id: string;
  levelId: string;
  /** Catalog item id registered with registerCatalogItem. */
  catalogId: string;
  /** Center of the object's footprint in plan coordinates. */
  x: number;
  y: number;
  /** Plan rotation in radians, positive = clockwise on screen (x toward y). */
  rotation: number;
  /** Size along the object's local x (width), local y (depth) and height. */
  width: number;
  depth: number;
  height: number;
  /** Height of the object's bottom above its level's floor. */
  elevation: number;
  /** Mirror left/right. */
  mirrored?: boolean;
  /** Optional label shown in the plan. */
  label?: string;
  /** Item-specific options (cabinet door style, number of drawers, ...). */
  props?: Record<string, unknown>;
}

export interface LayerSet {
  id: string;
  name: string;
  /** Layer id -> visible. Missing ids use the layer's default. */
  overrides: Record<string, boolean>;
}

/** A user-imported image used as a material texture. */
export interface TextureAsset {
  id: string;
  name: string;
  /** data: URL of the image. */
  dataUrl: string;
  /** Real-world size one copy of the image covers, in inches. */
  width: number;
  height: number;
}

export interface PlanSettings {
  exteriorWallThickness: number;
  interiorWallThickness: number;
  /** Default floor-to-ceiling height for new levels. */
  ceilingHeight: number;
  /** Default floor structure thickness for new levels. */
  floorThickness: number;
  door: { width: number; height: number };
  window: { width: number; height: number; sill: number };
  /** Degrees clockwise from plan "up" to true north. */
  northAngle: number;
  latitude: number;
  longitude: number;
}

export interface PlanData {
  version: 2;
  settings: PlanSettings;
  /** Ordered bottom to top. Always at least one level of kind 'floor'. */
  levels: Level[];
  walls: Wall[];
  openings: Opening[];
  roomTags: RoomTag[];
  objects: PlacedObject[];
  /** Surface key -> material id overrides (see Build3DContext.mat). */
  materials: Record<string, string>;
  /** User-imported textures. Not part of undo history. */
  textures: TextureAsset[];
  layerSets: LayerSet[];
  activeLayerSet: string;
  /** Layer id -> visible in 3D; missing ids use the layer's default. */
  layers3d: Record<string, boolean>;
}

export interface Room extends GeoRoom {
  /** The tag's id, or an "auto:" id derived from the room's position. */
  id: string;
  levelId: string;
  tag?: RoomTag;
}

// ---------------------------------------------------------------------------
// Defaults and helpers

export const DEFAULT_SETTINGS: PlanSettings = {
  exteriorWallThickness: 6,
  interiorWallThickness: 4.5,
  ceilingHeight: 96,
  floorThickness: 12,
  door: { width: 36, height: 80 },
  window: { width: 36, height: 48, sill: 32 },
  northAngle: 0,
  latitude: 39.1,
  longitude: -94.6,
};

/** Back-compat alias used by older code. */
export const DEFAULTS = {
  wallThickness: DEFAULT_SETTINGS.exteriorWallThickness,
  wallHeight: DEFAULT_SETTINGS.ceilingHeight,
  door: { ...DEFAULT_SETTINGS.door, sill: 0 },
  window: { ...DEFAULT_SETTINGS.window },
};

let idCounter = 0;
export function newId(prefix: string): string {
  idCounter += 1;
  return `${prefix}${Date.now().toString(36)}${idCounter.toString(36)}`;
}

export function clone<T>(x: T): T {
  return JSON.parse(JSON.stringify(x)) as T;
}

export function emptyPlan(): PlanData {
  const level: Level = {
    id: 'L1',
    name: 'Floor 1',
    height: DEFAULT_SETTINGS.ceilingHeight,
    floorThickness: DEFAULT_SETTINGS.floorThickness,
    kind: 'floor',
    elevation: 0,
  };
  return {
    version: 2,
    settings: clone(DEFAULT_SETTINGS),
    levels: [level],
    walls: [],
    openings: [],
    roomTags: [],
    objects: [],
    materials: {},
    textures: [],
    layerSets: [{ id: 'working', name: 'Working Plan', overrides: {} }],
    activeLayerSet: 'working',
    layers3d: {},
  };
}

export function wallLength(w: Wall): number {
  return dist(w.a, w.b);
}

export function wallDir(w: Wall): Vec2 {
  return norm(sub(w.b, w.a));
}

export function pointOnWall(w: Wall, offset: number): Vec2 {
  return add(w.a, scale(wallDir(w), offset));
}

/** Recompute level elevations: the first 'floor' level is at 0. */
export function restackLevels(levels: Level[]): void {
  if (levels.length === 0) return;
  let base = levels.findIndex((l) => l.kind === 'floor');
  if (base < 0) {
    levels[levels.length - 1].kind = 'floor';
    base = levels.length - 1;
  }
  levels[base].elevation = 0;
  for (let i = base + 1; i < levels.length; i++) {
    const below = levels[i - 1];
    levels[i].elevation = below.elevation + below.height + levels[i].floorThickness;
  }
  for (let i = base - 1; i >= 0; i--) {
    const above = levels[i + 1];
    levels[i].elevation = above.elevation - above.floorThickness - levels[i].height;
  }
}

// ---------------------------------------------------------------------------
// Extension hooks (kept here, not in registry.ts, to avoid an import cycle)

type PlanHook = (d: PlanData) => void;
const migrations: PlanHook[] = [];
const normalizers: PlanHook[] = [];
/** Wall kinds that do not bound rooms (registry.registerWallKind fills this). */
export const nonRoomWallKinds = new Set<string>();
/** Wall kinds that never count as exterior walls (registry.registerWallKind fills this). */
export const nonExteriorWallKinds = new Set<string>(['divider']);
/** Single walls that do not bound rooms (e.g. a wall's No Room Definition option); features push tests. */
export const nonRoomWallTests: ((w: Wall) => boolean)[] = [];
/** Does this wall take part in room definition? */
export function definesRooms(w: Wall): boolean {
  return !nonRoomWallKinds.has(w.kind ?? 'wall') && !nonRoomWallTests.some((t) => t(w));
}

/** Run on every loaded plan after core migration: fill your collections' defaults. */
export function registerMigration(fn: PlanHook): void {
  migrations.push(fn);
}

/** Run after every edit: keep your data consistent (e.g. drop items whose wall was deleted). */
export function registerNormalizer(fn: PlanHook): void {
  normalizers.push(fn);
}

let hookErrorReporter: (kind: 'migration' | 'normalizer', err: unknown) => void = () => {};
const reportedHooks = new Set<PlanHook>();

/** Set by the app: called once per failing migration/normalizer (e.g. to show a toast). */
export function setHookErrorReporter(fn: (kind: 'migration' | 'normalizer', err: unknown) => void): void {
  hookErrorReporter = fn;
}

/** Migrations and normalizers that throw are logged and skipped, never fatal. */
function runHook(kind: 'migration' | 'normalizer', fn: PlanHook, d: PlanData): void {
  try {
    fn(d);
  } catch (err) {
    console.error(`A plan ${kind} failed`, err);
    if (!reportedHooks.has(fn)) {
      reportedHooks.add(fn);
      try {
        hookErrorReporter(kind, err);
      } catch {
        // ignore
      }
    }
  }
}

// ---------------------------------------------------------------------------
// Store

type Listener = () => void;

/**
 * Plan keys kept out of undo snapshots: large data (textures) and view state
 * that is saved with the plan but deliberately not undoable (layer sets and
 * 3D layer visibility). Undo/redo keep their current values; change them with
 * store.mutateWithoutHistory.
 */
const NON_HISTORY_KEYS = new Set<string>(['textures', 'layerSets', 'activeLayerSet', 'layers3d']);

/**
 * Keep a (large) plan collection out of undo history, e.g. imported CAD
 * linework, underlay images or terrain grids. Such data must be changed with
 * store.mutateWithoutHistory; undo and redo leave it as it is.
 */
export function registerHeavyKey(key: string): void {
  NON_HISTORY_KEYS.add(key);
}

interface Derived {
  rooms: Room[];
  outlines: Map<string, WallOutline>;
  footprints: Vec2[][];
}

/** Holds the current plan plus history. Every edit goes through `commit` or a preview. */
export class PlanStore {
  data: PlanData = emptyPlan();
  private undoStack: string[] = [];
  private redoStack: string[] = [];
  private listeners: Listener[] = [];
  private loadListeners: Listener[] = [];
  private derivedCache = new Map<string, Derived>();
  /** Bumps on every change so views can cheaply tell whether to rebuild. */
  revision = 0;

  /** Listen to every change; returns a function that stops listening. */
  onChange(fn: Listener): () => void {
    this.listeners.push(fn);
    return () => {
      const i = this.listeners.indexOf(fn);
      if (i >= 0) this.listeners.splice(i, 1);
    };
  }

  /** Called after a whole new plan is loaded (new/open/template). */
  onLoad(fn: Listener): void {
    this.loadListeners.push(fn);
  }

  private emit(): void {
    this.derivedCache.clear();
    this.revision += 1;
    for (const fn of [...this.listeners]) fn();
  }

  private snapshot(): string {
    const light: Record<string, unknown> = { ...this.data };
    for (const k of NON_HISTORY_KEYS) delete light[k];
    return JSON.stringify(light);
  }

  private restore(snap: string): void {
    const keep: Record<string, unknown> = {};
    const cur = this.data as unknown as Record<string, unknown>;
    for (const k of NON_HISTORY_KEYS) if (k in cur) keep[k] = cur[k];
    this.data = { ...(JSON.parse(snap) as PlanData), ...keep };
    this.derivedCache.clear();
  }

  /**
   * Apply an edit as one undoable step. If the edit (or core normalization)
   * throws, the plan is rolled back and the error rethrown.
   */
  commit(edit: (d: PlanData) => void): void {
    const before = this.snapshot();
    try {
      edit(this.data);
      this.normalize();
    } catch (err) {
      this.restore(before);
      throw err;
    }
    if (this.snapshot() === before) return;
    this.pushUndo(before);
    this.emit();
  }

  /** Change something outside undo history (e.g. textures, view settings). */
  mutateWithoutHistory(edit: (d: PlanData) => void): void {
    edit(this.data);
    this.emit();
  }

  private pushUndo(snap: string): void {
    // Inside a transaction the whole transaction becomes one step on commitTransaction().
    if (this.txBases.length) return;
    this.undoStack.push(snap);
    if (this.undoStack.length > 200) this.undoStack.shift();
    this.redoStack = [];
  }

  /**
   * For drags: snapshot once at drag start, then mutate freely with `preview`,
   * then `endPreview` to record a single undo step.
   */
  private previewBase: string | null = null;
  get previewing(): boolean {
    return this.previewBase !== null;
  }
  beginPreview(): void {
    this.previewBase = this.snapshot();
  }
  preview(edit: (d: PlanData) => void): void {
    edit(this.data);
    this.emit();
  }
  endPreview(): void {
    if (this.previewBase === null) return;
    const base = this.previewBase;
    this.previewBase = null;
    this.normalize();
    if (this.snapshot() !== base) this.pushUndo(base);
    this.emit();
  }
  cancelPreview(): void {
    if (this.previewBase === null) return;
    this.restore(this.previewBase);
    this.previewBase = null;
    this.emit();
  }

  // --- Agent D: transactions (specification dialogs) -----------------------
  //
  // A transaction groups any number of commits (and drag previews) into ONE
  // undo step. Every commit still applies, normalizes and notifies listeners
  // at once, so views update live (a dialog's preview, the plan behind it),
  // but nothing is pushed on the undo stack until commitTransaction(), and
  // rollbackTransaction() restores the plan as it was at beginTransaction().
  // Transactions nest: an inner commit folds into the outer one, an inner
  // rollback restores the inner start. Undo/redo are ignored meanwhile.

  /** Snapshots at the start of each open transaction (outermost first). */
  private txBases: string[] = [];

  /** True while a transaction is open. */
  get inTransaction(): boolean {
    return this.txBases.length > 0;
  }

  /** Start grouping commits into one undo step. */
  beginTransaction(): void {
    this.txBases.push(this.snapshot());
  }

  /**
   * Close the innermost transaction keeping its changes. Closing the
   * outermost one records a single undo step when the plan changed.
   * Returns true if the transaction changed the plan.
   */
  commitTransaction(): boolean {
    const base = this.txBases.pop();
    if (base === undefined) return false;
    const changed = this.snapshot() !== base;
    if (!this.txBases.length && changed) {
      this.pushUndo(base);
      // Listeners (Undo menu state, title) learn about the new undo step.
      this.emit();
    }
    return changed;
  }

  /** Close the innermost transaction and restore the plan to its start. */
  rollbackTransaction(): void {
    const base = this.txBases.pop();
    if (base === undefined) return;
    this.previewBase = null;
    if (this.snapshot() === base) return;
    this.restore(base);
    this.emit();
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }
  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  /** Undo/redo are ignored while a drag preview or a transaction is open (cancel the drag first). */
  undo(): void {
    if (this.previewing || this.inTransaction) return;
    const prev = this.undoStack.pop();
    if (!prev) return;
    this.redoStack.push(this.snapshot());
    this.restore(prev);
    this.emit();
  }

  redo(): void {
    if (this.previewing || this.inTransaction) return;
    const next = this.redoStack.pop();
    if (!next) return;
    this.undoStack.push(this.snapshot());
    this.restore(next);
    this.emit();
  }

  /** Replace the whole plan (open/new). Clears history. Throws on unreadable data. */
  load(raw: unknown): void {
    const data = migrate(raw);
    this.previewBase = null;
    this.txBases = [];
    this.data = data;
    this.normalize();
    this.undoStack = [];
    this.redoStack = [];
    this.emit();
    for (const fn of this.loadListeners) fn();
  }

  // ---------------------------------------------------------------- lookups

  wall(id: string): Wall | undefined {
    return this.data.walls.find((w) => w.id === id);
  }

  opening(id: string): Opening | undefined {
    return this.data.openings.find((o) => o.id === id);
  }

  object(id: string): PlacedObject | undefined {
    return this.data.objects.find((o) => o.id === id);
  }

  level(id: string): Level | undefined {
    return this.data.levels.find((l) => l.id === id);
  }

  roomTag(id: string): RoomTag | undefined {
    return this.data.roomTags.find((t) => t.id === id);
  }

  /** Level of a wall, opening, object or room tag id; undefined if unknown. */
  levelIdOf(id: string): string | undefined {
    const w = this.wall(id);
    if (w) return w.levelId;
    const o = this.opening(id);
    if (o) return this.wall(o.wallId)?.levelId;
    return this.object(id)?.levelId ?? this.roomTag(id)?.levelId;
  }

  wallsOn(levelId: string): Wall[] {
    return this.data.walls.filter((w) => w.levelId === levelId);
  }

  openingsOn(levelId: string): Opening[] {
    const ids = new Set(this.wallsOn(levelId).map((w) => w.id));
    return this.data.openings.filter((o) => ids.has(o.wallId));
  }

  objectsOn(levelId: string): PlacedObject[] {
    return this.data.objects.filter((o) => o.levelId === levelId);
  }

  /** The level directly below, or undefined for the bottom level. */
  levelBelow(levelId: string): Level | undefined {
    const i = this.data.levels.findIndex((l) => l.id === levelId);
    return i > 0 ? this.data.levels[i - 1] : undefined;
  }

  levelAbove(levelId: string): Level | undefined {
    const i = this.data.levels.findIndex((l) => l.id === levelId);
    return i >= 0 && i < this.data.levels.length - 1 ? this.data.levels[i + 1] : undefined;
  }

  /** Elevation of a level's finished floor. */
  elevation(levelId: string): number {
    return this.level(levelId)?.elevation ?? 0;
  }

  // ---------------------------------------------------------------- derived

  rooms(levelId: string): Room[] {
    return this.derived(levelId).rooms;
  }

  allRooms(): Room[] {
    return this.data.levels.flatMap((l) => this.rooms(l.id));
  }

  outlines(levelId: string): Map<string, WallOutline> {
    return this.derived(levelId).outlines;
  }

  /**
   * The building's outer outline(s) on a level: the outside faces of the
   * room-bounding walls around each connected group of rooms (one polygon per
   * group). For roofs, foundations, exterior dimensions and framing.
   */
  footprints(levelId: string): Vec2[][] {
    return this.derived(levelId).footprints;
  }

  /**
   * Walls on a level that separate a room from the outside. Kinds registered
   * with `exterior: false` (dividers, railings...) never count.
   */
  exteriorWalls(levelId: string): Wall[] {
    const rooms = this.rooms(levelId);
    const inside = (p: Vec2): boolean => rooms.some((r) => pointInPolygon(p, r.center));
    return this.wallsOn(levelId).filter((w) => {
      if (nonExteriorWallKinds.has(w.kind ?? 'wall')) return false;
      const mid = scale(add(w.a, w.b), 0.5);
      const n = perp(norm(sub(w.b, w.a)));
      const off = w.thickness / 2 + 3;
      return inside(add(mid, scale(n, off))) !== inside(sub(mid, scale(n, off)));
    });
  }

  /** Outline of any wall on any level. */
  outline(wallId: string): WallOutline | undefined {
    const w = this.wall(wallId);
    return w ? this.outlines(w.levelId).get(w.id) : undefined;
  }

  /** A room by tag id or "auto:" id. */
  room(id: string): Room | undefined {
    if (id.startsWith('auto:')) {
      const [, levelId, xy] = id.split(':');
      const [x, y] = xy.split(',').map(Number);
      return this.rooms(levelId).find((r) => pointInPolygon({ x, y }, r.center));
    }
    const tag = this.roomTag(id);
    return tag ? this.rooms(tag.levelId).find((r) => r.tag?.id === id) : undefined;
  }

  /** The room containing plan point p on a level. */
  roomAt(levelId: string, p: Vec2): Room | undefined {
    return this.rooms(levelId).find((r) => pointInPolygon(p, r.center));
  }

  private derived(levelId: string): Derived {
    let d = this.derivedCache.get(levelId);
    if (!d) {
      const walls = this.wallsOn(levelId);
      const roomWalls = walls.filter(definesRooms);
      const faces = detectFaces(roomWalls);
      d = {
        rooms: matchRooms(levelId, faces.rooms, this.data.roomTags),
        outlines: computeWallOutlines(walls),
        footprints: faces.outer,
      };
      this.derivedCache.set(levelId, d);
    }
    return d;
  }

  // ---------------------------------------------------------------- normalize

  /**
   * Keep the plan consistent after an edit. Normalizers run in feature load
   * order, so one that changes walls (e.g. wall types setting thicknesses)
   * can run after ones that follow the walls (foundation, roof, room tags).
   * When the normalizers changed any wall, the pass runs again (at most
   * three passes) so the plan is settled within this edit, not the next one.
   */
  private normalize(): void {
    for (let pass = 0; pass < 3; pass++) {
      const before = wallSignature(this.data);
      this.normalizePass();
      if (wallSignature(this.data) === before) break;
    }
  }

  private normalizePass(): void {
    const d = this.data;
    restackLevels(d.levels);
    const levelIds = new Set(d.levels.map((l) => l.id));
    d.walls = d.walls.filter((w) => dist(w.a, w.b) >= 1 && levelIds.has(w.levelId));
    removeDuplicateWalls(d);
    const wallIds = new Set(d.walls.map((w) => w.id));
    d.openings = d.openings.filter((o) => wallIds.has(o.wallId));
    for (const o of d.openings) clampOpening(this.wall(o.wallId)!, o);
    d.openings = d.openings.filter((o) => o.width > 1);
    d.objects = d.objects.filter((o) => levelIds.has(o.levelId));
    d.roomTags = d.roomTags.filter((t) => levelIds.has(t.levelId));
    // Re-centre each tag in its room so it stays inside as walls move.
    this.derivedCache.clear();
    for (const level of d.levels) {
      for (const r of this.rooms(level.id)) {
        if (!r.tag) continue;
        const p = labelPoint(r.inner);
        r.tag.at = { x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 };
      }
    }
    this.derivedCache.clear();
    for (const fn of normalizers) runHook('normalizer', fn, d);
    this.derivedCache.clear();
  }
}

/** The wall geometry that rooms, outlines and wall-following features derive from. */
function wallSignature(d: PlanData): string {
  let s = '';
  for (const w of d.walls) s += `${w.id}|${w.levelId}|${w.kind ?? ''}|${w.a.x},${w.a.y}|${w.b.x},${w.b.y}|${w.thickness}|${w.height};`;
  return s;
}

/** Remove walls that exactly coincide with an earlier wall on the same level; their openings move over. */
function removeDuplicateWalls(d: PlanData): void {
  const keep: Wall[] = [];
  const drop = new Map<string, { into: Wall; reversed: boolean }>();
  for (const w of d.walls) {
    const twin = keep.find(
      (k) => k.levelId === w.levelId && ((samePoint(k.a, w.a) && samePoint(k.b, w.b)) || (samePoint(k.a, w.b) && samePoint(k.b, w.a))),
    );
    if (twin) drop.set(w.id, { into: twin, reversed: samePoint(twin.a, w.b) });
    else keep.push(w);
  }
  if (!drop.size) return;
  d.walls = keep;
  for (const o of d.openings) {
    const m = drop.get(o.wallId);
    if (!m) continue;
    o.wallId = m.into.id;
    if (m.reversed) {
      o.offset = wallLength(m.into) - o.offset;
      if (o.hingeAtB) delete o.hingeAtB;
      else o.hingeAtB = true;
      if (o.swingRight) delete o.swingRight;
      else o.swingRight = true;
    }
  }
}

function matchRooms(levelId: string, rooms: GeoRoom[], tags: RoomTag[]): Room[] {
  const levelTags = tags.filter((t) => t.levelId === levelId);
  const used = new Set<string>();
  return rooms.map((r) => {
    const tag = levelTags.find((t) => !used.has(t.id) && pointInPolygon(t.at, r.center));
    if (tag) {
      used.add(tag.id);
      return { ...r, id: tag.id, levelId, tag };
    }
    const p = labelPoint(r.inner);
    return { ...r, id: `auto:${levelId}:${Math.round(p.x)},${Math.round(p.y)}`, levelId };
  });
}

/**
 * The tag for a room, creating one at the room's label point if needed.
 * Call inside store.commit. Returns the tag (now part of `d`).
 */
export function ensureRoomTag(d: PlanData, room: Room): RoomTag {
  const existing = room.tag && d.roomTags.find((t) => t.id === room.tag!.id);
  if (existing) return existing;
  const tag: RoomTag = { id: newId('r'), levelId: room.levelId, at: labelPoint(room.inner) };
  d.roomTags.push(tag);
  return tag;
}

export function clampOpening(w: Wall, o: Opening): void {
  const L = wallLength(w);
  const margin = Math.min(w.thickness / 2 + 1, L / 4);
  o.width = Math.min(o.width, L - 2 * margin);
  o.offset = Math.max(margin + o.width / 2, Math.min(L - margin - o.width / 2, o.offset));
  o.height = Math.max(1, Math.min(o.height, w.height - o.sill));
  o.sill = Math.max(0, Math.min(o.sill, w.height - 1));
}

// ---------------------------------------------------------------------------
// Loading: validation and migration

const num = (x: unknown, fallback: number): number => {
  const n = Number(x);
  return Number.isFinite(n) ? n : fallback;
};
const pt = (p: unknown): Vec2 => {
  const q = (p ?? {}) as Partial<Vec2>;
  return { x: num(q.x, 0), y: num(q.y, 0) };
};

/** Turn any supported file contents (v1 or v2) into a valid v2 plan. */
export function migrate(input: unknown): PlanData {
  const raw = clone(input) as Record<string, unknown> | null;
  if (!raw || typeof raw !== 'object' || !Array.isArray(raw.walls)) {
    throw new Error('This file is not an Open 3D House Designer plan.');
  }
  if (raw.version !== 1 && raw.version !== 2) {
    throw new Error(`Unsupported plan version: ${String(raw.version)}`);
  }
  const base = emptyPlan();
  // Keep unknown keys so feature data survives a round trip.
  const d = { ...base, ...raw, version: 2 } as PlanData;
  d.settings = { ...base.settings, ...((raw.settings as object) ?? {}) };
  d.settings.door = { ...base.settings.door, ...((raw.settings as PlanSettings | undefined)?.door ?? {}) };
  d.settings.window = { ...base.settings.window, ...((raw.settings as PlanSettings | undefined)?.window ?? {}) };

  const levels = Array.isArray(raw.levels) && raw.levels.length ? (raw.levels as Partial<Level>[]) : base.levels;
  d.levels = levels.map((l, i) => ({
    ...l,
    id: String(l.id ?? `L${i + 1}`),
    name: String(l.name ?? `Floor ${i + 1}`),
    height: num(l.height, d.settings.ceilingHeight),
    floorThickness: num(l.floorThickness, d.settings.floorThickness),
    kind: l.kind === 'basement' ? 'basement' : 'floor',
    elevation: 0,
  }));
  const firstLevel = d.levels.find((l) => l.kind === 'floor')!.id;
  const levelIds = new Set(d.levels.map((l) => l.id));

  d.walls = (raw.walls as Partial<Wall>[]).map((w) => ({
    ...w,
    id: String(w.id),
    levelId: w.levelId && levelIds.has(String(w.levelId)) ? String(w.levelId) : firstLevel,
    a: pt(w.a),
    b: pt(w.b),
    thickness: num(w.thickness, d.settings.exteriorWallThickness) || d.settings.exteriorWallThickness,
    height: num(w.height, d.settings.ceilingHeight) || d.settings.ceilingHeight,
  }));
  d.openings = (Array.isArray(raw.openings) ? (raw.openings as Partial<Opening>[]) : []).map((o) => ({
    ...o,
    id: String(o.id),
    wallId: String(o.wallId),
    kind: o.kind === 'window' || o.kind === 'opening' ? o.kind : 'door',
    offset: num(o.offset, 0),
    width: num(o.width, 36),
    height: num(o.height, 80),
    sill: num(o.sill, 0),
  }));
  d.roomTags = (Array.isArray(raw.roomTags) ? (raw.roomTags as Partial<RoomTag>[]) : []).map((t) => ({
    ...t,
    id: String(t.id),
    levelId: t.levelId && levelIds.has(String(t.levelId)) ? String(t.levelId) : firstLevel,
    at: pt(t.at),
  }));
  d.objects = (Array.isArray(raw.objects) ? (raw.objects as Partial<PlacedObject>[]) : []).map((o) => ({
    ...o,
    id: String(o.id),
    levelId: o.levelId && levelIds.has(String(o.levelId)) ? String(o.levelId) : firstLevel,
    catalogId: String(o.catalogId),
    x: num(o.x, 0),
    y: num(o.y, 0),
    rotation: num(o.rotation, 0),
    width: num(o.width, 24),
    depth: num(o.depth, 24),
    height: num(o.height, 24),
    elevation: num(o.elevation, 0),
  }));
  d.materials = raw.materials && typeof raw.materials === 'object' ? (raw.materials as Record<string, string>) : {};
  d.textures = Array.isArray(raw.textures) ? (raw.textures as TextureAsset[]) : [];
  d.layerSets = Array.isArray(raw.layerSets) && raw.layerSets.length ? (raw.layerSets as LayerSet[]) : base.layerSets;
  d.activeLayerSet = d.layerSets.some((s) => s.id === raw.activeLayerSet) ? String(raw.activeLayerSet) : d.layerSets[0].id;
  d.layers3d = raw.layers3d && typeof raw.layers3d === 'object' ? (raw.layers3d as Record<string, boolean>) : {};
  restackLevels(d.levels);
  for (const fn of migrations) runHook('migration', fn, d);
  return d;
}

// ---------------------------------------------------------------------------
// Edit operations (call inside store.commit / store.preview)

/**
 * Split `wall` at point p (which should lie on it). Openings move to whichever
 * piece contains their center. Returns the new second piece.
 */
export function splitWall(d: PlanData, wall: Wall, p: Vec2): Wall | null {
  const L = wallLength(wall);
  const t = dot(sub(p, wall.a), wallDir(wall));
  if (t < 1 || t > L - 1) return null;
  const second: Wall = { ...clone(wall), id: newId('w'), a: { ...p }, b: { ...wall.b } };
  wall.b = { ...p };
  d.walls.push(second);
  copyMaterialOverrides(d, wall.id, second.id);
  for (const o of d.openings) {
    if (o.wallId !== wall.id) continue;
    if (o.offset > t) {
      o.wallId = second.id;
      o.offset -= t;
    }
  }
  return second;
}

/** If p lands on the middle of an existing wall on the level, split it there so walls join. */
export function splitAtPoint(d: PlanData, p: Vec2, levelId: string, exceptIds: string[] = []): void {
  for (const w of [...d.walls]) {
    if (w.levelId !== levelId || exceptIds.includes(w.id)) continue;
    if (samePoint(w.a, p) || samePoint(w.b, p)) continue;
    const c = closestOnSegment(p, w.a, w.b);
    if (c.d < 0.5) splitWall(d, w, c.point);
  }
}

/** Copy the painted surface overrides of one entity ("<fromId>:<slot>") to another id. */
export function copyMaterialOverrides(d: PlanData, fromId: string, toId: string): void {
  const prefix = `${fromId}:`;
  for (const [k, val] of Object.entries(d.materials)) {
    if (k.startsWith(prefix)) d.materials[`${toId}:${k.slice(prefix.length)}`] = val;
  }
}

const ON_LINE = 0.5;
const round3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

/**
 * Add a wall from a to b the way Chief Architect does: existing walls are
 * split where the new wall starts, ends or crosses them; the new wall is
 * broken wherever another wall meets or crosses it (so rooms are divided);
 * and stretches already covered by a collinear wall are not added again.
 * Returns the new pieces in order from a to b (none if all was covered).
 */
export function addWallPieces(
  d: PlanData,
  levelId: string,
  a: Vec2,
  b: Vec2,
  thickness: number,
  height: number,
  extra: Partial<Wall> = {},
): Wall[] {
  const make = (p: Vec2, q: Vec2): Wall => ({ ...clone(extra), id: newId('w'), levelId, a: { ...p }, b: { ...q }, thickness, height });
  const L = dist(a, b);
  if (L < 1) {
    // Degenerate; normalize() drops it.
    const w = make(a, b);
    d.walls.push(w);
    return [w];
  }
  splitAtPoint(d, a, levelId);
  splitAtPoint(d, b, levelId);
  const u = scale(sub(b, a), 1 / L);
  const n = perp(u);
  const cuts: number[] = [0, L];
  const covered: [number, number][] = [];
  const interior = (t: number): boolean => t > ON_LINE && t < L - ON_LINE;
  for (const w of [...d.walls]) {
    if (w.levelId !== levelId) continue;
    const da = dot(sub(w.a, a), n);
    const db = dot(sub(w.b, a), n);
    const ta = dot(sub(w.a, a), u);
    const tb = dot(sub(w.b, a), u);
    if (Math.abs(da) < ON_LINE && Math.abs(db) < ON_LINE) {
      // Collinear: the part of the new wall it already covers is not added again.
      const lo = Math.max(0, Math.min(ta, tb));
      const hi = Math.min(L, Math.max(ta, tb));
      if (hi - lo > 1) covered.push([lo, hi]);
      for (const t of [ta, tb]) if (interior(t)) cuts.push(t);
      continue;
    }
    // Another wall ending on the new wall's middle (a T): break the new wall there.
    if (Math.abs(da) < ON_LINE && interior(ta)) cuts.push(ta);
    if (Math.abs(db) < ON_LINE && interior(tb)) cuts.push(tb);
    // A proper crossing: split the crossed wall and break the new one.
    if ((da > ON_LINE && db < -ON_LINE) || (da < -ON_LINE && db > ON_LINE)) {
      const p = round3(lerp(w.a, w.b, da / (da - db)));
      const t = dot(sub(p, a), u);
      if (!interior(t)) continue;
      splitWall(d, w, p);
      cuts.push(t);
    }
  }
  cuts.sort((x, y) => x - y);
  const ts: number[] = [];
  for (const t of cuts) if (!ts.length || t - ts[ts.length - 1] > ON_LINE) ts.push(t);
  ts[ts.length - 1] = L;
  const at = (t: number): Vec2 => (t <= 0 ? { ...a } : t >= L ? { ...b } : round3(add(a, scale(u, t))));
  const out: Wall[] = [];
  for (let i = 0; i + 1 < ts.length; i++) {
    const mid = (ts[i] + ts[i + 1]) / 2;
    if (covered.some(([lo, hi]) => mid > lo && mid < hi)) continue;
    const w = make(at(ts[i]), at(ts[i + 1]));
    d.walls.push(w);
    out.push(w);
  }
  return out;
}

/**
 * Add a wall (see addWallPieces). Returns the first new piece, or the
 * existing wall that already covers the segment when nothing was added.
 */
export function addWall(
  d: PlanData,
  levelId: string,
  a: Vec2,
  b: Vec2,
  thickness: number,
  height: number,
  extra: Partial<Wall> = {},
): Wall {
  const pieces = addWallPieces(d, levelId, a, b, thickness, height, extra);
  if (pieces.length) return pieces[0];
  const mid = scale(add(a, b), 0.5);
  return d.walls.find((w) => w.levelId === levelId && closestOnSegment(mid, w.a, w.b).d < ON_LINE)!;
}

/** Move every wall end on the level that sits at `from` to `to`. */
export function moveJoint(d: PlanData, levelId: string, from: Vec2, to: Vec2): void {
  for (const w of d.walls) {
    if (w.levelId !== levelId) continue;
    if (samePoint(w.a, from)) w.a = { ...to };
    if (samePoint(w.b, from)) w.b = { ...to };
  }
}

export function deleteWall(d: PlanData, id: string): void {
  d.walls = d.walls.filter((w) => w.id !== id);
  d.openings = d.openings.filter((o) => o.wallId !== id);
}

export function deleteOpening(d: PlanData, id: string): void {
  d.openings = d.openings.filter((o) => o.id !== id);
}

/** Add a level above the top level (or a basement below the bottom). Returns it. */
export function addLevel(d: PlanData, where: 'above' | 'below'): Level {
  const n = d.levels.filter((l) => l.kind === 'floor').length;
  const level: Level = {
    id: newId('L'),
    name: where === 'above' ? `Floor ${n + 1}` : 'Basement',
    height: d.settings.ceilingHeight,
    floorThickness: d.settings.floorThickness,
    kind: where === 'above' ? 'floor' : 'basement',
    elevation: 0,
  };
  if (where === 'above') d.levels.push(level);
  else d.levels.unshift(level);
  restackLevels(d.levels);
  return level;
}

// ---------------------------------------------------------------------------
// Sample house: a 44' x 32' single-storey plan with a few rooms.

export function samplePlan(): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const T = d.settings.exteriorWallThickness;
  const I = d.settings.interiorWallThickness;
  const H = d.levels[0].height;
  const ft = (n: number): number => n * 12;
  const P = (x: number, y: number): Vec2 => ({ x: ft(x), y: ft(y) });

  // Exterior
  const ext = [P(0, 0), P(44, 0), P(44, 32), P(0, 32)];
  for (let i = 0; i < 4; i++) addWall(d, L, ext[i], ext[(i + 1) % 4], T, H);
  // Interior: living/kitchen on the left, bedrooms on the right with a hall.
  addWall(d, L, P(24, 0), P(24, 32), I, H);
  addWall(d, L, P(24, 14), P(44, 14), I, H);
  addWall(d, L, P(24, 19), P(44, 19), I, H);
  addWall(d, L, P(34, 19), P(34, 32), I, H);
  addWall(d, L, P(34, 0), P(34, 14), I, H);
  addWall(d, L, P(0, 18), P(12, 18), I, H);

  const find = (a: Vec2, b: Vec2): Wall => {
    const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
    return d.walls.find((w) => closestOnSegment(mid, w.a, w.b).d < 1)!;
  };
  const place = (a: Vec2, b: Vec2, kind: OpeningKind, at: Vec2, extra: Partial<Opening> = {}): void => {
    const w = find(a, b);
    const offset = dist(w.a, at);
    const def = kind === 'door' ? { ...d.settings.door, sill: 0 } : d.settings.window;
    d.openings.push({ id: newId('o'), wallId: w.id, kind, offset, ...def, ...extra });
  };

  // Front door and windows on the bottom (y = 32) wall
  place(P(0, 32), P(24, 32), 'door', P(16, 32));
  place(P(0, 32), P(24, 32), 'window', P(6, 32), { width: 60 });
  place(P(24, 32), P(34, 32), 'window', P(29, 32));
  place(P(34, 32), P(44, 32), 'window', P(39, 32));
  // Back windows (y = 0)
  place(P(0, 0), P(24, 0), 'window', P(6, 0), { width: 48, sill: 42, height: 38 });
  place(P(0, 0), P(24, 0), 'window', P(17, 0), { width: 72 });
  place(P(24, 0), P(34, 0), 'window', P(29, 0));
  place(P(34, 0), P(44, 0), 'window', P(39, 0));
  // Side windows
  place(P(44, 0), P(44, 14), 'window', P(44, 7));
  place(P(44, 19), P(44, 32), 'window', P(44, 26));
  place(P(0, 0), P(0, 18), 'window', P(0, 9), { width: 48 });
  // Interior doors
  place(P(24, 14), P(24, 19), 'door', P(24, 16.5), { width: 32, swingRight: true });
  place(P(24, 14), P(34, 14), 'door', P(29, 14), { width: 30 });
  place(P(34, 14), P(44, 14), 'door', P(39, 14), { width: 30, hingeAtB: true });
  place(P(24, 19), P(34, 19), 'door', P(29, 19), { width: 30, swingRight: true });
  place(P(34, 19), P(44, 19), 'door', P(39, 19), { width: 30, swingRight: true, hingeAtB: true });
  // Opening between kitchen area and living room
  place(P(0, 18), P(12, 18), 'door', P(8, 18), { width: 32 });
  for (const o of d.openings) clampOpening(d.walls.find((w) => w.id === o.wallId)!, o);

  // Name the rooms.
  const tag = (x: number, y: number, name: string, type: string): void => {
    d.roomTags.push({ id: newId('r'), levelId: L, at: P(x, y), name, type });
  };
  tag(12, 8, 'Great Room', 'living');
  tag(29, 7, 'Bedroom 2', 'bedroom');
  tag(39, 7, 'Bath', 'bath');
  tag(34, 16.5, 'Hall', 'hall');
  tag(29, 25, 'Bedroom 3', 'bedroom');
  tag(39, 25, 'Primary Bedroom', 'bedroom');
  return d;
}
