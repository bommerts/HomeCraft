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
  cross,
  faceProbe,
  roomIndexAt,
  teePoints,
  Room as GeoRoom,
  Stretch as GeoStretch,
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
  /**
   * General Wall Defaults > Auto Merge Collinear Walls (Chief, on by
   * default; plans load with it filled in, and absent still means on):
   * collinear walls of identical specifications that an edit joins end to
   * end become one wall (requestWallMerge). False keeps them apart.
   */
  autoMergeCollinearWalls?: boolean;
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

/**
 * A stretch of a wall between its ends and the T-junctions along it (where
 * other walls end on its middle), with the room on each side
 * (PlanStore.wallStretches). Chief keeps a wall whole at a T, so one wall
 * can face several rooms, and be exterior along part of its length only.
 */
export interface WallStretch {
  wallId: string;
  /** Order along the wall from end a (0 = the stretch at end a). */
  index: number;
  /** Along the wall from its end a (s0 < s1), and the centerline points there. */
  s0: number;
  s1: number;
  a: Vec2;
  b: Vec2;
  /** The room on the wall's left (perp of a->b, as WallOutline's aLeft) and right side; null = outside. */
  left: Room | null;
  right: Room | null;
}

/** A stretch with a room on one side and the outside on the other (PlanStore.exteriorStretches). */
export interface ExteriorStretch extends WallStretch {
  /** The side that faces outside. */
  outside: 'left' | 'right';
}

/** Where a wall end (the stem) meets the middle of another wall (the host): a T-junction (PlanStore.teeStems). */
export interface TeeStem {
  /** Along the host from its end a, and the point on its centerline. */
  s: number;
  p: Vec2;
  /** The host's side the stem stands on (left = perp of the host's a->b). */
  side: 'left' | 'right';
  stemId: string;
  stemEnd: 'a' | 'b';
  /** Half the stem's thickness: the stem covers [s - half, s + half] of the host's face on `side`. */
  half: number;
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
  autoMergeCollinearWalls: true,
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

/** True when a top-level plan key is kept out of undo snapshots (textures, layer sets, heavy collections). */
export function isNonHistoryKey(key: string): boolean {
  return NON_HISTORY_KEYS.has(key);
}

interface Derived {
  rooms: Room[];
  outlines: Map<string, WallOutline>;
  footprints: Vec2[][];
  /** Stretches of the room-bounding walls, from the same faces as `rooms` (sides are indices into it). */
  stretches: GeoStretch[];
  /** Built on first use. */
  wallStretches?: Map<string, WallStretch[]>;
  exteriorStretches?: Map<string, ExteriorStretch[]>;
  teeStems?: Map<string, TeeStem[]>;
}

/**
 * An undo snapshot: the JSON of each plan key kept in history. Keys that did
 * not change share their string with the previous snapshot, so a long undo
 * history of small edits costs little memory.
 */
type Snap = Map<string, string>;

/** Undo can return to a saved snapshot, but does not rewind textures or view settings. */
export interface PlanSavePoint {
  readonly snapshot: ReadonlyMap<string, string>;
  readonly outsideHistory: number;
}

/** One step in the undo (or redo) history. */
export interface HistoryEntry {
  /** What the step did ("Move", "Straight Exterior Wall"...), for the Action History. */
  label: string;
  /** Date.now() when the step was recorded. */
  time: number;
}

interface HistoryStep extends HistoryEntry {
  /** The plan before the step (undo stack) or after it (redo stack). */
  snap: Snap;
}

function sameSnap(a: Snap, b: Snap): boolean {
  if (a.size !== b.size) return false;
  for (const [k, v] of a) if (b.get(k) !== v) return false;
  return true;
}

function changedSnapKeys(a: Snap, b: Snap): string[] {
  const out: string[] = [];
  for (const [k, v] of a) if (b.get(k) !== v) out.push(k);
  for (const k of b.keys()) if (!a.has(k)) out.push(k);
  return out;
}

/** Chief's default Maximum Undos (Preferences > General). */
export const DEFAULT_MAX_UNDOS = 50;

/** A wall end that meets the middle of another wall (a T-junction), followed when that wall moves. */
interface Tee {
  stem: string;
  end: 'a' | 'b';
  host: string;
  hostA: Vec2;
  hostB: Vec2;
  /** Where the stem end was when the T was found, and where it was last put. */
  base: Vec2;
  last: Vec2;
}

/** Holds the current plan plus history. Every edit goes through `commit` or a preview. */
export class PlanStore {
  data: PlanData = emptyPlan();
  private undoStack: HistoryStep[] = [];
  private redoStack: HistoryStep[] = [];
  private listeners: Listener[] = [];
  private loadListeners: Listener[] = [];
  private derivedCache = new Map<string, Derived>();
  /** Bumps on every change so views can cheaply tell whether to rebuild. */
  revision = 0;
  /** Chief Preferences > General > Maximum Undos (1–100). Older steps are dropped. */
  maxUndos = DEFAULT_MAX_UNDOS;
  /** Chief Preferences > General > Undo. When off, edits record no history. */
  undoEnabled = true;
  /**
   * Names the step being recorded when a commit passes no label (the app
   * sets it to the active tool's or command's name).
   */
  labelProvider: (() => string | null) | null = null;
  /** Version of the file the current plan was loaded from (1 = converted from the oldest format). */
  loadedVersion = 2;
  /** The snapshot of the plan as it is now, when known (reused so unchanged keys share memory). */
  private current: Snap | null = null;
  private outsideHistory = 0;

  /** Use the existing undo snapshot so a pointer move never has to serialize a plan. */
  savePoint(): PlanSavePoint {
    const snapshot = this.previewBase ?? (this.current ??= this.snapshot());
    return { snapshot, outsideHistory: this.outsideHistory };
  }

  matchesSavePoint(point: PlanSavePoint): boolean {
    return point.outsideHistory === this.outsideHistory && point.snapshot === (this.previewBase ?? this.current);
  }

  /** Revision at which each plan key last changed, and the last revision whose changes are unknown. */
  private keyRevisions = new Map<string, number>();
  private unknownRevision = 0;
  private labelOverride: string | null = null;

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

  /** Walls merged by the normalization under way (dropped id -> kept id), reported with the next change. */
  private merging = new Map<string, string>();
  /** Walls merged by the change just reported (see wallMergedInto). */
  private merged = new Map<string, string>();

  private emit(keys: Iterable<string> | null = null): void {
    this.merged = this.merging;
    this.merging = new Map();
    this.derivedCache.clear();
    this.revision += 1;
    if (keys) for (const k of keys) this.keyRevisions.set(k, this.revision);
    else this.unknownRevision = this.revision;
    for (const fn of [...this.listeners]) fn();
  }

  /**
   * The plan keys that changed after `revision` (e.g. 'walls', 'objects',
   * 'dimensions'), or 'all' when that is not known (a load, a drag preview,
   * a change outside history, or history older than the store keeps).
   * Views use it to skip work (the 3D view ignores 2D-only keys).
   */
  changedKeysSince(revision: number): Set<string> | 'all' {
    if (this.unknownRevision > revision || revision < 0) return 'all';
    const out = new Set<string>();
    for (const [k, r] of this.keyRevisions) if (r > revision) out.add(k);
    return out;
  }

  /**
   * The wall that wall `id` became part of when Auto Merge Collinear Walls
   * merged it in the change just reported to the listeners (through a chain
   * of merges, the wall kept in the end), or undefined. A selection, or a
   * tool holding a new wall's id, follows the wall this way.
   */
  wallMergedInto(id: string): string | undefined {
    let out: string | undefined;
    for (let next = this.merged.get(id); next !== undefined && next !== out; next = this.merged.get(next)) out = next;
    return out;
  }

  /** Run `fn` with every step it records named `label` in the Action History. */
  withLabel<T>(label: string, fn: () => T): T {
    const prev = this.labelOverride;
    this.labelOverride = label;
    try {
      return fn();
    } finally {
      this.labelOverride = prev;
    }
  }

  private stepLabel(label?: string): string {
    let s = label ?? this.labelOverride;
    if (!s) {
      try {
        s = this.labelProvider?.() ?? null;
      } catch {
        s = null;
      }
    }
    return s || 'Edit';
  }

  private snapshot(): Snap {
    const prev = this.current;
    const snap: Snap = new Map();
    const d = this.data as unknown as Record<string, unknown>;
    for (const k of Object.keys(d)) {
      if (NON_HISTORY_KEYS.has(k)) continue;
      const json = JSON.stringify(d[k]);
      if (json === undefined) continue;
      const old = prev?.get(k);
      snap.set(k, old === json ? old : json);
    }
    return snap;
  }

  private restore(snap: Snap): void {
    const keep: Record<string, unknown> = {};
    const cur = this.data as unknown as Record<string, unknown>;
    for (const k of NON_HISTORY_KEYS) if (k in cur) keep[k] = cur[k];
    const next: Record<string, unknown> = {};
    for (const [k, json] of snap) next[k] = JSON.parse(json);
    this.data = { ...(next as unknown as PlanData), ...keep };
    this.current = snap;
    this.merging = new Map();
    this.derivedCache.clear();
  }

  /**
   * Apply an edit as one undoable step. If the edit (or core normalization)
   * throws, the plan is rolled back and the error rethrown. `label` names the
   * step in the Action History (default: the active tool or command).
   */
  commit(edit: (d: PlanData) => void, label?: string): void {
    const before = this.current ?? this.snapshot();
    try {
      const tees = this.captureTees();
      edit(this.data);
      this.followTees(tees);
      this.normalize();
    } catch (err) {
      this.restore(before);
      throw err;
    }
    this.current = before;
    const after = this.snapshot();
    if (sameSnap(after, before)) return;
    this.current = after;
    this.pushUndo(before, label);
    this.emit(changedSnapKeys(before, after));
  }

  /**
   * Change something outside undo history (e.g. textures, view settings).
   * `keys` names the plan keys the edit changes, when known (views skip work
   * for keys that do not concern them).
   */
  mutateWithoutHistory(edit: (d: PlanData) => void, keys?: string[]): void {
    edit(this.data);
    this.outsideHistory++;
    this.current = null;
    this.emit(keys ?? null);
  }

  private pushUndo(snap: Snap, label?: string): void {
    // Inside a transaction the whole transaction becomes one step on commitTransaction().
    if (this.txBases.length) return;
    this.redoStack = [];
    if (!this.undoEnabled) {
      this.undoStack = [];
      return;
    }
    this.undoStack.push({ snap, label: this.stepLabel(label), time: Date.now() });
    const max = Math.max(1, Math.min(100, Math.round(this.maxUndos) || DEFAULT_MAX_UNDOS));
    if (this.undoStack.length > max) this.undoStack.splice(0, this.undoStack.length - max);
  }

  /** Drop history beyond the Maximum Undos (after the preference changes). */
  trimHistory(): void {
    if (!this.undoEnabled) {
      this.undoStack = [];
      this.redoStack = [];
    }
    const max = Math.max(1, Math.min(100, Math.round(this.maxUndos) || DEFAULT_MAX_UNDOS));
    if (this.undoStack.length > max) this.undoStack.splice(0, this.undoStack.length - max);
    if (this.redoStack.length > max) this.redoStack.splice(0, this.redoStack.length - max);
  }

  /**
   * For drags: snapshot once at drag start, then mutate freely with `preview`,
   * then `endPreview` to record a single undo step.
   */
  private previewBase: Snap | null = null;
  private previewTees: Tee[] = [];
  /** Keys known to have changed during the open preview. */
  private previewKeys = new Set<string>();
  get previewing(): boolean {
    return this.previewBase !== null;
  }
  beginPreview(): void {
    this.previewBase = this.current ?? this.snapshot();
    this.current = null;
    this.previewKeys = new Set();
    try {
      this.previewTees = this.captureTees();
    } catch {
      this.previewTees = [];
    }
  }
  preview(edit: (d: PlanData) => void): void {
    this.current = null;
    edit(this.data);
    this.followTees(this.previewTees);
    this.emit(this.previewChanges());
  }
  /** The keys that differ from the preview's start (only keys not yet known to differ are compared). */
  private previewChanges(): string[] | null {
    const base = this.previewBase;
    if (!base) return null;
    const d = this.data as unknown as Record<string, unknown>;
    const keys = new Set([...Object.keys(d), ...base.keys()]);
    for (const k of keys) {
      if (NON_HISTORY_KEYS.has(k) || this.previewKeys.has(k)) continue;
      if (JSON.stringify(d[k]) !== base.get(k)) this.previewKeys.add(k);
    }
    // Report every key changed so far: views compare against their own last build.
    return [...this.previewKeys];
  }
  endPreview(label?: string): void {
    if (this.previewBase === null) return;
    const base = this.previewBase;
    this.previewBase = null;
    this.previewTees = [];
    try {
      this.normalize();
    } catch (err) {
      this.restore(base);
      throw err;
    }
    this.current = base;
    const after = this.snapshot();
    const changed = !sameSnap(after, base);
    this.current = changed ? after : base;
    if (changed) this.pushUndo(base, label);
    this.emit(changedSnapKeys(base, after));
  }
  cancelPreview(): void {
    if (this.previewBase === null) return;
    const base = this.previewBase;
    this.restore(base);
    this.previewBase = null;
    this.previewTees = [];
    const keys = [...this.previewKeys];
    this.emit(keys);
  }

  // ---------------------------------------------------------------- T-junctions

  /** Wall ends lying on the middle of another wall of the same level (T-junctions). */
  private captureTees(): Tee[] {
    const walls = this.data.walls;
    if (walls.length < 2) return [];
    const out: Tee[] = [];
    const byLevel = new Map<string, Wall[]>();
    for (const w of walls) {
      let list = byLevel.get(w.levelId);
      if (!list) byLevel.set(w.levelId, (list = []));
      list.push(w);
    }
    for (const list of byLevel.values()) {
      const tees = teePoints(list);
      if (!tees.size) continue;
      const index = new WallEndIndex();
      for (const w of list) index.add(w);
      for (const host of list) {
        const pts = tees.get(host.id);
        if (!pts) continue;
        for (const p of pts) {
          for (const w of index.near(p)) {
            if (w === host) continue;
            for (const end of ['a', 'b'] as const) {
              if (!samePoint(w[end], p)) continue;
              out.push({ stem: w.id, end, host: host.id, hostA: { ...host.a }, hostB: { ...host.b }, base: { ...w[end] }, last: { ...w[end] } });
            }
          }
        }
      }
    }
    return out;
  }

  /**
   * Keep T-joined walls attached when the wall they meet moves (Chief: the
   * walls connected to a moved wall stretch with it): a stem end the edit did
   * not move itself slides along its own line onto the host's new centerline.
   * The stem's doors and windows stay where they are in plan (offsets are
   * measured from end a, so they are re-measured when end a slides), and so
   * does what features measure from end a (registerWallEndSlideHook).
   */
  private followTees(tees: Tee[]): void {
    for (const t of tees) {
      const host = this.wall(t.host);
      const stem = this.wall(t.stem);
      if (!host || !stem || host.levelId !== stem.levelId) continue;
      const cur = stem[t.end];
      if (!samePoint(cur, t.last) && !samePoint(cur, t.base)) continue;
      // A host where it was when the T was found: a stem end a drag step
      // moved goes back there (the Move handle snaps back to its start).
      const hostMoved = dist(host.a, t.hostA) + dist(host.b, t.hostB) >= 1e-9;
      if (!hostMoved && dist(cur, t.base) < 1e-9) continue;
      const other = stem[t.end === 'a' ? 'b' : 'a'];
      let next: Vec2;
      if (hostMoved) {
        const L = dist(host.a, host.b);
        if (L < 1) continue;
        const hu = scale(sub(host.b, host.a), 1 / L);
        const sd = sub(cur, other);
        let q: Vec2 | null = null;
        if (dist(cur, other) > 1e-6 && Math.abs(sd.x * hu.y - sd.y * hu.x) > 1e-9) {
          // Where the stem's line crosses the host's centerline.
          const den = sd.x * hu.y - sd.y * hu.x;
          const s = ((host.a.x - other.x) * hu.y - (host.a.y - other.y) * hu.x) / den;
          q = add(other, scale(sd, s));
        }
        if (!q) continue;
        const along = dot(sub(q, host.a), hu);
        if (along < -ON_LINE || along > L + ON_LINE) continue;
        next = round3(q);
        // A stem that would vanish (with its doors and windows) or turn around
        // stays where it is: drags stop short of that (the walls feature), and
        // a typed move leaves it rather than deleting it.
        if (dist(next, other) < 1 || dot(sub(next, other), sub(t.base, other)) <= 0) continue;
      } else next = { ...t.base };
      if (t.end === 'a' && dist(next, cur) > 1e-9) {
        // Openings are measured from end a: re-measure them from where it is now.
        const was = norm(sub(other, cur));
        const now = norm(sub(other, next));
        for (const o of this.data.openings) {
          if (o.wallId !== stem.id) continue;
          const c = add(cur, scale(was, o.offset));
          o.offset = Math.round(dot(sub(c, next), now) * 1000) / 1000;
        }
        // The stem slid along its own line: every other distance from end a changes by as much.
        notifyWallEndSlide(this.data, stem.id, Math.round(dot(sub(cur, next), now) * 1000) / 1000);
      }
      stem[t.end] = next;
      t.last = { ...next };
    }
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
  private txBases: Snap[] = [];

  /** True while a transaction is open. */
  get inTransaction(): boolean {
    return this.txBases.length > 0;
  }

  /** Start grouping commits into one undo step. */
  beginTransaction(): void {
    const snap = this.current ?? this.snapshot();
    this.current = snap;
    this.txBases.push(snap);
  }

  /**
   * Close the innermost transaction keeping its changes. Closing the
   * outermost one records a single undo step when the plan changed
   * (named `label` in the Action History).
   * Returns true if the transaction changed the plan.
   */
  commitTransaction(label?: string): boolean {
    const base = this.txBases.pop();
    if (base === undefined) return false;
    const now = this.current ?? this.snapshot();
    const changed = !sameSnap(now, base);
    this.current = changed ? now : base;
    if (!this.txBases.length && changed) {
      this.pushUndo(base, label);
      // Listeners (Undo menu state, title) learn about the new undo step.
      this.emit([]);
    }
    return changed;
  }

  /** Close the innermost transaction and restore the plan to its start. */
  rollbackTransaction(): void {
    const base = this.txBases.pop();
    if (base === undefined) return;
    this.previewBase = null;
    this.previewTees = [];
    const now = this.current ?? this.snapshot();
    if (sameSnap(now, base)) {
      this.current = base;
      return;
    }
    this.restore(base);
    this.emit(changedSnapKeys(now, base));
  }

  get canUndo(): boolean {
    return this.undoStack.length > 0;
  }
  get canRedo(): boolean {
    return this.redoStack.length > 0;
  }

  /**
   * The Action History: undoable steps (oldest first) and redoable steps
   * (next first). `undo.length` is the current position.
   */
  history(): { undo: HistoryEntry[]; redo: HistoryEntry[] } {
    const plain = (s: HistoryStep): HistoryEntry => ({ label: s.label, time: s.time });
    return { undo: this.undoStack.map(plain), redo: [...this.redoStack].reverse().map(plain) };
  }

  /**
   * Go to a point in the Action History: the state after `count` of the
   * steps listed by history() (undo steps first, then redo steps) as one change.
   */
  goToHistory(count: number): void {
    if (this.previewing || this.inTransaction) return;
    const target = Math.max(0, Math.min(this.undoStack.length + this.redoStack.length, Math.round(count)));
    if (target === this.undoStack.length) return;
    const start = this.current ?? this.snapshot();
    this.current = start;
    let cur = start;
    while (this.undoStack.length > target) {
      const prev = this.undoStack.pop()!;
      this.redoStack.push({ snap: cur, label: prev.label, time: prev.time });
      cur = prev.snap;
    }
    while (this.undoStack.length < target && this.redoStack.length) {
      const next = this.redoStack.pop()!;
      this.undoStack.push({ snap: cur, label: next.label, time: next.time });
      cur = next.snap;
    }
    this.restore(cur);
    this.emit(changedSnapKeys(start, cur));
  }

  /** Undo/redo are ignored while a drag preview or a transaction is open (cancel the drag first). */
  undo(): void {
    if (this.previewing || this.inTransaction || !this.undoStack.length) return;
    this.goToHistory(this.undoStack.length - 1);
  }

  redo(): void {
    if (this.previewing || this.inTransaction || !this.redoStack.length) return;
    this.goToHistory(this.undoStack.length + 1);
  }

  /** Replace the whole plan (open/new). Clears history. Throws on unreadable data. */
  load(raw: unknown): void {
    const version = Number((raw as { version?: unknown } | null)?.version);
    const data = migrate(raw);
    this.previewBase = null;
    this.previewTees = [];
    this.txBases = [];
    this.data = data;
    this.loadedVersion = Number.isFinite(version) ? version : 2;
    this.current = null;
    // Nothing merges on load: older plans keep the walls they were saved with.
    mergeRequests.delete(data);
    this.normalize();
    this.undoStack = [];
    this.redoStack = [];
    this.keyRevisions.clear();
    this.emit();
    for (const fn of this.loadListeners) fn();
  }

  // ---------------------------------------------------------------- lookups

  /** id -> array position, per looked-up array (rebuilt when the array or its length changes). */
  private lookupIndex = new WeakMap<object, { length: number; map: Map<string, number> }>();

  /** Find an item by id through an index (the plan arrays are edited in place, so hits are verified). */
  private byId<T extends { id: string }>(arr: T[], id: string): T | undefined {
    if (!arr) return undefined;
    const build = (): { length: number; map: Map<string, number> } => {
      const map = new Map<string, number>();
      for (let i = 0; i < arr.length; i++) if (!map.has(arr[i].id)) map.set(arr[i].id, i);
      const idx = { length: arr.length, map };
      this.lookupIndex.set(arr, idx);
      return idx;
    };
    let idx = this.lookupIndex.get(arr);
    if (!idx || idx.length !== arr.length) idx = build();
    let i = idx.map.get(id);
    if (i !== undefined && arr[i]?.id === id) return arr[i];
    if (i !== undefined) {
      // Items moved inside the array: re-index once.
      i = build().map.get(id);
      return i !== undefined ? arr[i] : undefined;
    }
    // Not indexed: items may have been replaced in place, so look the slow way.
    const hit = arr.find((x) => x.id === id);
    if (hit) build();
    return hit;
  }

  wall(id: string): Wall | undefined {
    return this.byId(this.data.walls, id);
  }

  opening(id: string): Opening | undefined {
    return this.byId(this.data.openings, id);
  }

  object(id: string): PlacedObject | undefined {
    return this.byId(this.data.objects, id);
  }

  level(id: string): Level | undefined {
    return this.data.levels.find((l) => l.id === id);
  }

  roomTag(id: string): RoomTag | undefined {
    return this.byId(this.data.roomTags, id);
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
   * Walls on a level that separate a room from the outside along at least
   * part of their length (see exteriorStretches). Kinds registered with
   * `exterior: false` (dividers, railings...) never count.
   */
  exteriorWalls(levelId: string): Wall[] {
    const ext = this.exteriorStretches(levelId);
    return this.wallsOn(levelId).filter((w) => ext.has(w.id));
  }

  /**
   * Per wall id, the stretches of every wall on a level in order from end a,
   * with the room on each side. Room-bounding walls are cut where other
   * room-bounding walls end on their middle (the stretches of the room graph,
   * so the sides agree with rooms()); a side no room is traced on gets the
   * room around it, if any (walls standing inside a room). Other walls (No
   * Room Definition, footings...) are one stretch whose sides are probed the
   * same way. Cached until the next change.
   */
  wallStretches(levelId: string): Map<string, WallStretch[]> {
    const der = this.derived(levelId);
    if (der.wallStretches) return der.wallStretches;
    const rooms = der.rooms;
    const room = (i: number): Room | null => (i >= 0 ? (rooms[i] ?? null) : null);
    const out = new Map<string, WallStretch[]>();
    for (const st of der.stretches) {
      let list = out.get(st.wallId);
      if (!list) out.set(st.wallId, (list = []));
      list.push({ wallId: st.wallId, index: st.index, s0: st.s0, s1: st.s1, a: { ...st.a }, b: { ...st.b }, left: room(st.left), right: room(st.right) });
    }
    for (const w of this.wallsOn(levelId)) {
      if (out.has(w.id)) continue;
      const L = dist(w.a, w.b);
      const probe = (side: 1 | -1): Room | null => (L > 1e-9 ? room(roomIndexAt(rooms, faceProbe(w.a, w.b, w.thickness, side))) : null);
      out.set(w.id, [{ wallId: w.id, index: 0, s0: 0, s1: L, a: { ...w.a }, b: { ...w.b }, left: probe(1), right: probe(-1) }]);
    }
    der.wallStretches = out;
    return out;
  }

  /**
   * Per wall id, the stretches of a level's walls that have a room on one
   * side and the outside on the other, and which side is outside. A wall a
   * garage or a wing tees into is exterior along part of its length only.
   * Kinds registered with `exterior: false` are left out.
   */
  exteriorStretches(levelId: string): Map<string, ExteriorStretch[]> {
    const der = this.derived(levelId);
    if (der.exteriorStretches) return der.exteriorStretches;
    const out = new Map<string, ExteriorStretch[]>();
    const stretches = this.wallStretches(levelId);
    for (const w of this.wallsOn(levelId)) {
      if (nonExteriorWallKinds.has(w.kind ?? 'wall')) continue;
      for (const st of stretches.get(w.id) ?? []) {
        if (!st.left === !st.right) continue;
        let list = out.get(w.id);
        if (!list) out.set(w.id, (list = []));
        list.push({ ...st, outside: st.left ? 'right' : 'left' });
      }
    }
    der.exteriorStretches = out;
    return out;
  }

  /**
   * Per host wall id, the T-junctions along it (sorted by `s`): every wall
   * end of the level lying on the host's middle, any kind. A stretch of the
   * host's face is covered by a stem over [s - half, s + half] on its side.
   */
  teeStems(levelId: string): Map<string, TeeStem[]> {
    const der = this.derived(levelId);
    if (der.teeStems) return der.teeStems;
    const walls = this.wallsOn(levelId);
    const out = new Map<string, TeeStem[]>();
    const tees = teePoints(walls);
    if (tees.size) {
      const index = new WallEndIndex();
      for (const w of walls) index.add(w);
      for (const host of walls) {
        const pts = tees.get(host.id);
        if (!pts) continue;
        const u = norm(sub(host.b, host.a));
        const list: TeeStem[] = [];
        for (const p of pts) {
          for (const stem of index.near(p)) {
            if (stem === host) continue;
            for (const end of ['a', 'b'] as const) {
              if (!samePoint(stem[end], p)) continue;
              const far = stem[end === 'a' ? 'b' : 'a'];
              // A wall lying along the host overlaps it rather than meeting it.
              const c = cross(u, norm(sub(far, stem[end])));
              if (Math.abs(c) < 1e-6) continue;
              list.push({ s: dot(sub(p, host.a), u), p: { ...p }, side: c > 0 ? 'left' : 'right', stemId: stem.id, stemEnd: end, half: stem.thickness / 2 });
            }
          }
        }
        if (list.length) out.set(host.id, list.sort((m, n) => m.s - n.s));
      }
    }
    der.teeStems = out;
    return out;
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
      if (!levelId || !xy) return undefined;
      const [x, y] = xy.split(',').map(Number);
      if (!Number.isFinite(x) || !Number.isFinite(y)) return undefined;
      return this.roomAt(levelId, { x, y });
    }
    const tag = this.roomTag(id);
    return tag ? this.rooms(tag.levelId).find((r) => r.tag?.id === id) : undefined;
  }

  /** The smallest room containing plan point p on a level (handles nested/island rooms). */
  roomAt(levelId: string, p: Vec2): Room | undefined {
    const list = this.rooms(levelId);
    const i = roomIndexAt(list, p);
    return i >= 0 ? list[i] : undefined;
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
        stretches: faces.stretches,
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
   * Each pass ends merging walls at the joints the edit asked for (Auto
   * Merge Collinear Walls, requestWallMerge); walls merged in the last pass
   * get one more pass of the normalizers (without merging), so nothing is
   * left for the next edit to settle. The requests are dropped at the end.
   */
  private normalize(): void {
    const d = this.data;
    try {
      let merged = false;
      for (let pass = 0; pass < 3; pass++) {
        const before = wallSignature(this.data);
        this.heldOpenings = false;
        merged = this.normalizePass(true);
        // Doors and windows held for a merge that did not happen were placed after the normalizers ran: once more.
        if (wallSignature(this.data) === before && !this.heldOpenings) return;
      }
      if (merged || this.heldOpenings) this.normalizePass(false);
    } finally {
      mergeRequests.delete(d);
    }
  }

  /** Set by a normalization pass that held doors or windows for a merge (see normalizePass). */
  private heldOpenings = false;

  /** One pass of normalization; true when it merged walls (at the requested joints, when `merge`). */
  private normalizePass(merge: boolean): boolean {
    const d = this.data;
    restackLevels(d.levels);
    const levelIds = new Set(d.levels.map((l) => l.id));
    d.walls = d.walls.filter((w) => dist(w.a, w.b) >= 1 && levelIds.has(w.levelId));
    removeDuplicateWalls(d);
    const wallIds = new Set(d.walls.map((w) => w.id));
    d.openings = d.openings.filter((o) => wallIds.has(o.wallId));
    // A door or window reaching past an end of its wall where the edit asked walls to merge waits for the merge
    // (Chief removes a break by dragging the end at it over them): on the merged wall it stays where it is.
    const merging = merge && autoMergeOn(d.settings);
    const waits = (w: Wall, o: Opening): boolean => {
      const asked = merging ? mergeRequests.get(d) : undefined;
      if (!asked?.length) return false;
      const L = wallLength(w);
      const margin = w.thickness / 2 + 1;
      const at = (p: Vec2): boolean => asked.some((r) => r.levelId === w.levelId && samePoint(r.p, p));
      return (o.offset - o.width / 2 < margin && at(w.a)) || (o.offset + o.width / 2 > L - margin && at(w.b));
    };
    // A door or window keeps to the stretch of its wall between the T-junctions around its centre, as on a wall split
    // there: a wall ending on one pushes it off the T, narrowing it (dropped at 1" or less), under a raked top where the stretch starts.
    const held: Opening[] = [];
    const clampOpenings = (list: Opening[]): void => {
      const tees = new Map<string, Map<string, Vec2[]>>();
      for (const o of list) {
        const w = this.wall(o.wallId);
        if (!w) continue;
        let level = tees.get(w.levelId);
        if (!level) tees.set(w.levelId, (level = teePoints(this.wallsOn(w.levelId))));
        clampOpening(w, o, teeStretch(w, level.get(w.id), o.offset));
      }
      d.openings = d.openings.filter((o) => o.width > 1);
    };
    clampOpenings(
      d.openings.filter((o) => {
        if (!waits(this.wall(o.wallId)!, o)) return true;
        held.push(o);
        return false;
      }),
    );
    d.objects = d.objects.filter((o) => levelIds.has(o.levelId));
    d.roomTags = d.roomTags.filter((t) => levelIds.has(t.levelId));
    // Re-centre each tag in its room so it stays inside as walls move (skip levels with no tags).
    this.derivedCache.clear();
    if (d.roomTags.length) {
      const tagLevels = new Set(d.roomTags.map((t) => t.levelId));
      for (const level of d.levels) {
        if (!tagLevels.has(level.id)) continue;
        for (const r of this.rooms(level.id)) {
          if (!r.tag) continue;
          const p = labelPoint(r.inner);
          r.tag.at = { x: Math.round(p.x * 100) / 100, y: Math.round(p.y * 100) / 100 };
        }
      }
      this.derivedCache.clear();
    }
    for (const fn of normalizers) runHook('normalizer', fn, d);
    this.derivedCache.clear();
    // Merging comes last: the comparison reads specification fields the
    // feature normalizers fill (a new wall's Wall Type...). A merge changes
    // the walls, so normalize() runs another pass over the merged walls.
    const asked = merging ? mergeRequests.get(d) : undefined;
    if (!asked?.length) return false;
    const mine = (r: MergeRequest, w: Wall): boolean => !r.walls || r.walls.has(w.id);
    const merges = mergeCollinearWalls(d, {
      at: (p, levelId) => asked.some((r) => r.levelId === levelId && samePoint(r.p, p)),
      joint: (p, levelId, _others, [p1, p2]) => asked.some((r) => r.levelId === levelId && samePoint(r.p, p) && (mine(r, p1) || mine(r, p2))),
      // A wall an edit drew or moved goes on as the wall it became part of, for the next joint along it.
      merged: (m) => {
        for (const r of asked) if (r.walls?.has(m.droppedId)) r.walls.add(m.kept.id);
      },
    });
    if (merges.length) {
      for (const m of merges) this.merging.set(m.droppedId, m.kept.id);
      this.derivedCache.clear();
    }
    if (held.length) {
      // On the merged walls, or clamped to their own after all.
      this.derivedCache.clear();
      clampOpenings(held);
      this.derivedCache.clear();
      this.heldOpenings = true;
    }
    return merges.length > 0;
  }
}

/** The wall geometry that rooms, outlines and wall-following features derive from. */
function wallSignature(d: PlanData): string {
  let s = '';
  for (const w of d.walls) s += `${w.id}|${w.levelId}|${w.kind ?? ''}|${w.a.x},${w.a.y}|${w.b.x},${w.b.y}|${w.thickness}|${w.height};`;
  return s;
}

/** Buckets of walls by the 1" cell of an end point, for "walls ending near p" lookups. */
class WallEndIndex {
  private cells = new Map<string, Wall[]>();
  private static key(x: number, y: number): string {
    return `${Math.floor(x)},${Math.floor(y)}`;
  }
  add(w: Wall, points: Vec2[] = [w.a, w.b]): void {
    for (const p of points) {
      const k = WallEndIndex.key(p.x, p.y);
      let list = this.cells.get(k);
      if (!list) this.cells.set(k, (list = []));
      if (!list.includes(w)) list.push(w);
    }
  }
  /** Forget `w` at the given end points (call before moving them). */
  remove(w: Wall, points: Vec2[] = [w.a, w.b]): void {
    for (const p of points) {
      const list = this.cells.get(WallEndIndex.key(p.x, p.y));
      const i = list ? list.indexOf(w) : -1;
      if (i >= 0) list!.splice(i, 1);
    }
  }
  /** Walls with an end within POINT_EPS of p. */
  near(p: Vec2): Wall[] {
    const out: Wall[] = [];
    const cx = Math.floor(p.x);
    const cy = Math.floor(p.y);
    for (let i = -1; i <= 1; i++) {
      for (let j = -1; j <= 1; j++) {
        for (const w of this.cells.get(`${cx + i},${cy + j}`) ?? []) {
          if ((samePoint(w.a, p) || samePoint(w.b, p)) && !out.includes(w)) out.push(w);
        }
      }
    }
    return out;
  }
}

/** Remove walls that exactly coincide with an earlier wall on the same level; their openings move over. */
function removeDuplicateWalls(d: PlanData): void {
  const keep: Wall[] = [];
  const index = new WallEndIndex();
  const drop = new Map<string, { into: Wall; reversed: boolean }>();
  for (const w of d.walls) {
    const twin = index
      .near(w.a)
      .find((k) => k.levelId === w.levelId && ((samePoint(k.a, w.a) && samePoint(k.b, w.b)) || (samePoint(k.a, w.b) && samePoint(k.b, w.a))));
    if (twin) drop.set(w.id, { into: twin, reversed: samePoint(twin.a, w.b) });
    else {
      keep.push(w);
      index.add(w);
    }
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

/** A joint an edit asked Auto Merge Collinear Walls to merge at (requestWallMerge). */
interface MergeRequest {
  levelId: string;
  p: Vec2;
  /** The walls the edit drew or moved there: one of the two merging must be one of them (null: any two). */
  walls: Set<string> | null;
}
const mergeRequests = new WeakMap<PlanData, MergeRequest[]>();

/** Is Auto Merge Collinear Walls on (General Wall Defaults; on unless turned off)? */
export function autoMergeOn(settings: Pick<PlanSettings, 'autoMergeCollinearWalls'>): boolean {
  return settings.autoMergeCollinearWalls !== false;
}

/**
 * Ask Auto Merge Collinear Walls (Chief, General Wall Defaults) to merge the
 * walls that meet end to end at p on a level, from inside a commit or a drag
 * preview: the edit joined them there (Chief: walls whose ends snap together
 * with "identical specifications and are collinear ... merge to become a
 * single wall"). `walls` are the walls the edit drew or moved there: one of
 * the two must be one of them (so a wall drawn to a break between two others
 * leaves it; default: any two walls meeting there). New walls
 * (addWallPieces), a dragged or moved wall end, a moved wall and Fix Wall
 * Connections ask at the ends they make. The store merges at the end of
 * normalization, after the feature normalizers, with mergeCollinearWalls'
 * checks, and then forgets the requests. Nothing else merges walls: a break
 * made by Add Break, Break Wall or a wall drawn across another, an imported
 * plan and a plan loaded from a file keep their walls apart until an edit
 * joins them again (Chief, Removing Wall Breaks: drag the end at the break
 * away and back).
 */
export function requestWallMerge(d: PlanData, levelId: string, p: Vec2, walls?: Iterable<string>): void {
  let list = mergeRequests.get(d);
  if (!list) mergeRequests.set(d, (list = []));
  const ids = walls ? new Set(walls) : null;
  const r = list.find((x) => x.levelId === levelId && samePoint(x.p, p));
  if (!r) list.push({ levelId, p: { x: p.x, y: p.y }, walls: ids });
  else if (!ids) r.walls = null;
  else if (r.walls) for (const id of ids) r.walls.add(id);
}

/** Told when walls merge: wall `dropped` became part of `kept` (see registerWallMergeHook). */
export interface WallMerge {
  kept: Wall;
  /** The wall merged into `kept` (no longer in the plan), as it was: its end a is where `kept` ended. */
  dropped: Wall;
  droppedId: string;
  /** Distance along `kept` (from its end a) where the dropped wall started: its length before the merge. */
  shift: number;
}
const wallMergeHooks: ((d: PlanData, m: WallMerge) => void)[] = [];

/**
 * Collinear walls with identical specifications joined end to end become one
 * wall (Chief: Connecting Walls [M p.388], Aligning Collinear Walls [M p.405]),
 * also where other walls meet them from one side (a T-junction). Openings and
 * painted faces move over automatically; a feature that keeps its own
 * references to wall ids (and distances along walls) re-homes them here. The
 * hook runs with the merged wall in the plan and the dropped one gone; the
 * dropped wall's painted faces (equal to the kept wall's, or ones a
 * specification hook left out of the comparison) are still there, and those
 * no hook moved are dropped after the hooks.
 */
export function registerWallMergeHook(fn: (d: PlanData, m: WallMerge) => void): void {
  wallMergeHooks.push(fn);
}

const wallMergeSpecs: ((w: Wall, spec: Record<string, unknown>) => boolean | void)[] = [];

/**
 * Say what "identical specifications" means when collinear walls merge.
 * `fn` gets a wall and its specification (a copy of its fields but id, a,
 * b and the top heights; `materials`: its painted faces by slot, when it
 * has any; `layer`: the layer it was put on, when it was) and may delete or
 * replace what a normalizer works out from where the wall is (a Wall Type
 * chosen by position): those are worked out again for the merged wall, so
 * only what the user chose is compared. A slot left out of `materials` is
 * moved by the feature's merge hook, or dropped. Returning false keeps the
 * wall from merging at all (walls a feature generates and keeps in step
 * itself). A wall that runs the other way and is to be turned around to
 * merge is compared as it will run: its layers and painted sides in `spec`
 * are turned already, while `w` is the wall as it is (a hook that keeps a
 * field naming a side compares what does not change when it is turned).
 */
export function registerWallMergeSpec(fn: (w: Wall, spec: Record<string, unknown>) => boolean | void): void {
  wallMergeSpecs.push(fn);
}

const wallMergeChecks: ((d: PlanData, kept: Wall, other: Wall, turned: Wall | null) => boolean)[] = [];

/**
 * Say whether two walls whose specifications match (registerWallMergeSpec)
 * may merge, for what only the pair can tell: `kept` (to end at the joint)
 * and `other` (to start there) as they are in `d`, before the merge, and
 * `turned`, the one of them that runs the other way, if one does (walls
 * meeting head to head or tail to tail): it is turned around (reverseWall)
 * before they merge, so its left side is the merged wall's right.
 * Returning false keeps them apart (e.g. a field the specification left out,
 * a wall's own choice that the other wall's differs from, or paint on part
 * of a side that the other wall's part would take over).
 */
export function registerWallMergeCheck(fn: (d: PlanData, kept: Wall, other: Wall, turned: Wall | null) => boolean): void {
  wallMergeChecks.push(fn);
}

/** Do the features let walls `kept` and `other` merge (registerWallMergeCheck)? */
function mergeAllowed(d: PlanData, kept: Wall, other: Wall, turned: Wall | null): boolean {
  for (const fn of wallMergeChecks) {
    try {
      if (!fn(d, kept, other, turned)) return false;
    } catch (err) {
      console.error('A wall merge check failed', err);
      return false;
    }
  }
  return true;
}

const wallReverseHooks: ((d: PlanData, w: Wall, L: number) => void)[] = [];

/**
 * Told when a wall is turned around (reverseWall): `w`, `L` long, now runs
 * from its old end b to its old end a. Core has swapped its ends and tops,
 * turned its layers (`reverseLayers`, when it has a Wall Type) and painted
 * sides (`left` and `right` in its slots), and measured its doors and
 * windows from the new end a, hinge and swing kept where they were. A
 * feature flips what it keeps by the wall's direction (a side of its own in
 * the wall, distances along it, its ends and sides in the feature's data),
 * so nothing moves.
 */
export function registerWallReverseHook(fn: (d: PlanData, w: Wall, L: number) => void): void {
  wallReverseHooks.push(fn);
}

/** A painted slot of a wall turned around: the same face, by the side it is on now ('left' <-> 'right', 'lower-left', 'left@r3'). */
export function turnedSlot(slot: string): string {
  return slot.replace(/^((?:[a-z]+-)?)(left|right)(?=@|$)/, (_m, pre: string, side: string) => `${pre}${side === 'left' ? 'right' : 'left'}`);
}

/**
 * Turn a wall around in place: the same wall where it was, run from its end
 * b to its end a (Auto Merge Collinear Walls turns a wall drawn toward, or
 * away from, a collinear wall's end, so the two run one way). Its doors,
 * windows, layers, paint and what features keep along it stay where they
 * are (registerWallReverseHook). Call inside a commit.
 */
export function reverseWall(d: PlanData, w: Wall): void {
  const L = dist(w.a, w.b);
  const [ta, tb] = wallTops(w);
  [w.a, w.b] = [w.b, w.a];
  if ((w as RakedWall).heightB !== undefined) {
    w.height = tb;
    (w as RakedWall).heightB = ta;
  }
  if (w.typeId) {
    if (w.reverseLayers) delete w.reverseLayers;
    else w.reverseLayers = true;
  }
  for (const o of d.openings) {
    if (o.wallId !== w.id) continue;
    o.offset = L - o.offset;
    if (o.hingeAtB) delete o.hingeAtB;
    else o.hingeAtB = true;
    if (o.swingRight) delete o.swingRight;
    else o.swingRight = true;
  }
  const prefix = `${w.id}:`;
  const sides: [string, string][] = [];
  for (const [k, m] of Object.entries(d.materials)) {
    if (!k.startsWith(prefix)) continue;
    const key = prefix + turnedSlot(k.slice(prefix.length));
    if (key === k) continue;
    sides.push([key, m]);
    delete d.materials[k];
  }
  for (const [k, m] of sides) d.materials[k] = m;
  for (const fn of wallReverseHooks) {
    try {
      fn(d, w, L);
    } catch (err) {
      console.error('A wall reverse hook failed', err);
    }
  }
}

/**
 * The specification of a wall (everything but its id, position and top
 * heights, with its painted faces and layer, as registerWallMergeSpec leaves
 * it), for "identical specifications"; null when it never merges. Tops are
 * compared by sameSlope: a raked wall split in two still slopes as one. A
 * wall to be `turned` around (reverseWall) is compared as it will be: its
 * layers and painted sides turned (the hooks see the wall as it is).
 */
function wallSpecKey(w: Wall, slots: [string, string][], layer: string | undefined, turned = false): string | null {
  const rec = w as unknown as Record<string, unknown>;
  const spec: Record<string, unknown> = {};
  for (const k of Object.keys(rec)) {
    if (k !== 'id' && k !== 'a' && k !== 'b' && k !== 'height' && k !== 'heightB' && rec[k] !== undefined) spec[k] = rec[k];
  }
  if (turned && w.typeId) spec.reverseLayers = w.reverseLayers ? undefined : true;
  if (turned) slots = slots.map(([s, m]): [string, string] => [turnedSlot(s), m]).sort((x, y) => (x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : 0));
  if (slots.length) spec.materials = Object.fromEntries(slots);
  if (layer !== undefined) spec.layer = layer;
  for (const fn of wallMergeSpecs) {
    try {
      if (fn(w, spec) === false) return null;
    } catch (err) {
      console.error('A wall merge specification failed', err);
      return null;
    }
  }
  const keys = Object.keys(spec)
    .filter((k) => spec[k] !== undefined)
    .sort();
  return JSON.stringify(keys.map((k) => [k, spec[k]]));
}

/**
 * Does the second wall (from the first's end b on, tops `t2` from its end a)
 * carry on the first's top (`t1`): the same height at the joint, which lies
 * on the merged wall's top (from the first's start to the second's end)?
 */
function sameSlope([a1, b1]: [number, number], L1: number, [a2, b2]: [number, number], L2: number): boolean {
  if (Math.abs(b1 - a2) > 0.01) return false;
  return Math.abs(a1 + ((b2 - a1) * L1) / (L1 + L2) - b1) <= 0.01;
}

/** Two walls mergeCollinearWalls may join at a point: `first` ends there and is kept, `second` runs on from it. */
interface MergePair {
  first: Wall;
  second: Wall;
  /** The one of them that runs the other way, turned around before they merge (null: neither). */
  turned: Wall | null;
  /** Along their line. */
  u: Vec2;
}

/** Which joints mergeCollinearWalls may merge at. */
export interface MergeOptions {
  /**
   * Accept the joint `p` on a level, where `pair` would merge (the wall
   * ending there, which is kept, and the one starting there) and `others`
   * are the other walls ending there (T stems). Default: every joint. Auto
   * Merge passes the joints an edit asked for; the parity fixtures only T
   * joints.
   */
  joint?: (p: Vec2, levelId: string, others: Wall[], pair: [Wall, Wall]) => boolean;
  /** A quick test of a joint before the walls meeting there are compared (Auto Merge: is it a joint asked for?). */
  at?: (p: Vec2, levelId: string) => boolean;
  /** Told of each merge as it is made (before the merge hooks). */
  merged?: (m: WallMerge) => void;
}

/**
 * Merge collinear walls of identical specification (and painted faces, and
 * a top that carries on) that meet end to end, unless walls meet that point
 * from both sides (a crossing), another wall runs through it, or a feature
 * keeps the pair apart (registerWallMergeCheck). Rooms and wall joins treat
 * the T-junctions this leaves along a wall as nodes (core/geometry.ts).
 *
 * Walls meeting head to head or tail to tail (drawn toward, or away from,
 * each other) merge too, compared as they will run: the other wall of the
 * pair is turned around first (reverseWall). The first wall (whose end b is
 * the joint) is kept and stretched to the second's end b; the second's
 * openings move to it with `shift` (the first wall's length) added to their
 * offsets, the merge hooks are told (with the second wall already out of the
 * plan) and its painted faces and layer are dropped (they equal the first's,
 * or a hook moved them). Run it after the feature normalizers: they fill
 * specification fields that the comparison reads (a new wall's Wall Type);
 * registerWallMergeSpec leaves out the fields they work out from position,
 * and walls that never merge. Returns the merges in the order they were made.
 */
export function mergeCollinearWalls(d: PlanData, opts: MergeOptions = {}): WallMerge[] {
  const merges: WallMerge[] = [];
  if (d.walls.length < 2) return merges;
  const layers = (d as PlanData & { objectLayers?: Record<string, string> }).objectLayers;
  /** Painted slots of every entity, by id (refreshed for a kept wall after its merge hooks). */
  const slots = new Map<string, [string, string][]>();
  const slotsOf = (id: string): [string, string][] => {
    const prefix = `${id}:`;
    return Object.entries(d.materials)
      .filter(([k]) => k.startsWith(prefix))
      .map(([k, m]): [string, string] => [k.slice(prefix.length), m])
      .sort((x, y) => (x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : 0));
  };
  for (const [k, m] of Object.entries(d.materials)) {
    const i = k.indexOf(':');
    if (i <= 0) continue;
    const id = k.slice(0, i);
    let list = slots.get(id);
    if (!list) slots.set(id, (list = []));
    list.push([k.slice(i + 1), m]);
  }
  for (const list of slots.values()) list.sort((x, y) => (x[0] < y[0] ? -1 : x[0] > y[0] ? 1 : 0));
  /** Specifications by wall, as it runs ([0]) and turned around ([1]). */
  const specs = new Map<Wall, [string | null | undefined, string | null | undefined]>();
  const spec = (w: Wall, turned = false): string | null => {
    let s = specs.get(w);
    if (!s) specs.set(w, (s = [undefined, undefined]));
    const i = turned ? 1 : 0;
    if (s[i] === undefined) s[i] = wallSpecKey(w, slots.get(w.id) ?? [], layers?.[`wall:${w.id}`], turned);
    return s[i] as string | null;
  };
  /** The wall carrying p1's line on past its end `end` at J, of p1's specification and slope, if one does. */
  const pairAt = (p1: Wall, end: 'a' | 'b', J: Vec2, at: Wall[]): MergePair | null => {
    const key = spec(p1);
    if (key === null) return null;
    const L1 = dist(p1.a, p1.b);
    const u = scale(sub(J, end === 'b' ? p1.a : p1.b), 1 / L1);
    for (const w of at) {
      const starts = samePoint(w.a, J);
      // At p1's end a only a wall also starting there (tail to tail): one ending there pairs from its own end b.
      if (starts === samePoint(w.b, J) || (end === 'a' && !starts)) continue;
      const far = starts ? w.b : w.a;
      const L2 = dist(w.a, w.b);
      if (L2 < 1 || dot(u, scale(sub(far, J), 1 / L2)) < 1 - 1e-6 || Math.abs(cross(u, sub(far, J))) > 0.25) continue;
      // Head to head or tail to tail: w runs the other way, and is turned around to merge.
      const turned = end === 'a' || !starts;
      if (spec(w, turned) !== key) continue;
      const tops = (x: Wall): [number, number] => {
        const [ta, tb] = wallTops(x);
        return x === w && turned ? [tb, ta] : [ta, tb];
      };
      const [first, second] = end === 'b' ? [p1, w] : [w, p1];
      if (!sameSlope(tops(first), dist(first.a, first.b), tops(second), dist(second.a, second.b))) continue;
      return { first, second, turned: turned ? w : null, u };
    }
    return null;
  };
  const index = new WallEndIndex();
  for (const w of d.walls) index.add(w);
  const dropped = new Set<string>();
  let changed = true;
  for (let guard = 0; changed && guard < 50; guard++) {
    changed = false;
    for (const p1 of [...d.walls]) {
      if (dropped.has(p1.id) || dist(p1.a, p1.b) < 1) continue;
      for (const end of ['b', 'a'] as const) {
        const J = p1[end];
        if (opts.at && !opts.at(J, p1.levelId)) continue;
        const at = index.near(J).filter((w) => w !== p1 && !dropped.has(w.id) && w.levelId === p1.levelId);
        const pair = at.length ? pairAt(p1, end, J, at) : null;
        if (!pair) continue;
        const { first, second, turned, u } = pair;
        const partner = first === p1 ? second : first;
        const others = at.filter((o) => o !== partner);
        if (opts.joint && !opts.joint(J, p1.levelId, others, [first, second])) continue;
        // Other walls ending here must all come from one side (a T), not both (a crossing).
        let side = 0;
        let ok = true;
        for (const o of others) {
          const far = samePoint(o.a, J) ? o.b : o.a;
          const c = u.x * (far.y - J.y) - u.y * (far.x - J.x);
          if (Math.abs(c) < ON_LINE) {
            ok = false;
            break;
          }
          const s = Math.sign(c);
          if (side && s !== side) {
            ok = false;
            break;
          }
          side = s;
        }
        if (!ok) continue;
        // A wall running through the joint (crossing it unsplit) keeps the pieces apart too.
        const through = d.walls.some((w) => {
          if (w === first || w === second || dropped.has(w.id) || w.levelId !== p1.levelId) return false;
          if (samePoint(w.a, J) || samePoint(w.b, J)) return false;
          return closestOnSegment(J, w.a, w.b).d < ON_LINE;
        });
        if (through || !mergeAllowed(d, first, second, turned)) continue;
        if (turned) {
          reverseWall(d, turned);
          slots.set(turned.id, slotsOf(turned.id));
          specs.delete(turned);
        }
        merges.push(mergePair(d, first, second, index, opts, layers));
        dropped.add(second.id);
        // A hook may have moved painted faces over (parts of a side facing one room): compare them anew.
        slots.set(first.id, slotsOf(first.id));
        specs.delete(first);
        changed = true;
        break;
      }
    }
  }
  return merges;
}

/**
 * Merge `second` (starting where `first` ends) into `first` (mergeCollinearWalls):
 * `first` runs on to its end, takes its openings and top, and the hooks are told.
 */
function mergePair(d: PlanData, first: Wall, second: Wall, index: WallEndIndex, opts: MergeOptions, layers: Record<string, string> | undefined): WallMerge {
  const L1 = dist(first.a, first.b);
  const was = clone(second);
  index.remove(first, [first.b]);
  index.remove(second);
  first.b = { ...second.b };
  // The kept wall's top runs on to the second's far end.
  const top = wallTops(second)[1];
  if (Math.abs(top - first.height) > 0.01) (first as RakedWall).heightB = top;
  else delete (first as RakedWall).heightB;
  index.add(first, [first.b]);
  d.walls.splice(d.walls.indexOf(second), 1);
  for (const o of d.openings) {
    if (o.wallId !== second.id) continue;
    o.wallId = first.id;
    o.offset += L1;
  }
  const m: WallMerge = { kept: first, dropped: was, droppedId: second.id, shift: L1 };
  opts.merged?.(m);
  for (const fn of wallMergeHooks) {
    try {
      fn(d, m);
    } catch (err) {
      console.error('A wall merge hook failed', err);
    }
  }
  const prefix = `${second.id}:`;
  for (const k of Object.keys(d.materials)) if (k.startsWith(prefix)) delete d.materials[k];
  if (layers) delete layers[`wall:${second.id}`];
  return m;
}

function matchRooms(levelId: string, rooms: GeoRoom[], tags: RoomTag[]): Room[] {
  const levelTags = tags.filter((t) => t.levelId === levelId);
  const used = new Set<string>();
  const out = new Array<Room>(rooms.length);
  // Match smallest rooms first so tags inside an enclosed island room bind to it rather than the outer room.
  const order = rooms.map((_, i) => i).sort((a, b) => rooms[a].area - rooms[b].area);
  for (const i of order) {
    const r = rooms[i];
    const tag = levelTags.find((t) => !used.has(t.id) && pointInPolygon(t.at, r.center));
    if (tag) {
      used.add(tag.id);
      out[i] = { ...r, id: tag.id, levelId, tag };
    } else {
      const p = labelPoint(r.inner);
      out[i] = { ...r, id: `auto:${levelId}:${Math.round(p.x)},${Math.round(p.y)}`, levelId };
    }
  }
  return out;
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

/**
 * Keep an opening inside its wall, clear of the wall's ends and under its
 * top. `span` (distances from end a; default the whole wall) is the stretch
 * it keeps to on a wall other walls end on (T-junctions, features/openings
 * tees.ts): there it stops short of the T's and under a raked top where the
 * stretch starts, as on the piece of a wall split there.
 */
export function clampOpening(w: Wall, o: Opening, span?: { s0: number; s1: number }): void {
  const fullL = wallLength(w);
  const s0 = span?.s0 ?? 0;
  const s1 = span?.s1 ?? fullL;
  const L = s1 - s0;
  const margin = Math.min(w.thickness / 2 + 1, L / 4);
  o.width = Math.min(o.width, L - 2 * margin);
  o.offset = Math.max(s0 + margin + o.width / 2, Math.min(s1 - margin - o.width / 2, o.offset));
  const hb = (w as RakedWall).heightB;
  const top = s0 > 0 && fullL > 0 && typeof hb === 'number' && Number.isFinite(hb) ? Math.round((w.height + ((hb - w.height) * s0) / fullL) * 1000) / 1000 : w.height;
  o.sill = Math.max(0, Math.min(o.sill, Math.max(0, top - 1)));
  o.height = Math.max(1, Math.min(o.height, top - o.sill));
}

/**
 * The stretch of wall w (distances from end a) between its ends and its T
 * points `tees` (core/geometry teePoints, in order) that holds s; at a T, the
 * one before it (as splitWall keeps an opening centred there).
 */
function teeStretch(w: Wall, tees: readonly Vec2[] | undefined, s: number): { s0: number; s1: number } {
  let s0 = 0;
  let s1 = wallLength(w);
  const u = wallDir(w);
  for (const p of tees ?? []) {
    const t = dot(sub(p, w.a), u);
    if (t < s) s0 = t;
    else {
      s1 = t;
      break;
    }
  }
  return { s0, s1 };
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

let migrating: { version: number } | null = null;

/**
 * While migrations run: the format version of the plan being loaded (1 for
 * the oldest files). A migration can use it to leave content of older files
 * alone (Chief opens an older plan unchanged: roofs and foundations are only
 * built when asked for). Null outside migrate().
 */
export function migrationSourceVersion(): number | null {
  return migrating?.version ?? null;
}

/** Turn any supported file contents (v1 or v2) into a valid v2 plan. */
export function migrate(input: unknown): PlanData {
  const raw = clone(input) as Record<string, unknown> | null;
  if (!raw || typeof raw !== 'object' || !Array.isArray(raw.walls)) {
    throw new Error('This file is not an Open Architect plan.');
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

  const levels = Array.isArray(raw.levels) && raw.levels.length ? (raw.levels as Partial<Level>[]).filter((l) => l && typeof l === 'object') : base.levels;
  d.levels = (levels.length ? levels : base.levels).map((l, i) => ({
    ...l,
    id: String(l.id ?? `L${i + 1}`),
    name: String(l.name ?? `Floor ${i + 1}`),
    height: num(l.height, d.settings.ceilingHeight),
    floorThickness: num(l.floorThickness, d.settings.floorThickness),
    kind: l.kind === 'basement' ? 'basement' : 'floor',
    elevation: 0,
  }));
  restackLevels(d.levels);
  const firstLevel = (d.levels.find((l) => l.kind === 'floor') ?? d.levels[d.levels.length - 1]).id;
  const levelIds = new Set(d.levels.map((l) => l.id));

  const posNum = (x: unknown, fallback: number): number => {
    const n = num(x, fallback);
    return n > 0 ? n : fallback;
  };
  d.walls = (raw.walls as Partial<Wall>[])
    .filter((w) => w && typeof w === 'object')
    .map((w) => ({
      ...w,
      id: String(w.id),
      levelId: w.levelId && levelIds.has(String(w.levelId)) ? String(w.levelId) : firstLevel,
      a: pt(w.a),
      b: pt(w.b),
      thickness: posNum(w.thickness, d.settings.exteriorWallThickness),
      height: posNum(w.height, d.settings.ceilingHeight),
    }));
  d.openings = (Array.isArray(raw.openings) ? (raw.openings as Partial<Opening>[]).filter((o) => o && typeof o === 'object') : []).map((o) => ({
    ...o,
    id: String(o.id),
    wallId: String(o.wallId),
    kind: o.kind === 'window' || o.kind === 'opening' ? o.kind : 'door',
    offset: num(o.offset, 0),
    width: num(o.width, 36),
    height: num(o.height, 80),
    sill: num(o.sill, 0),
  }));
  d.roomTags = (Array.isArray(raw.roomTags) ? (raw.roomTags as Partial<RoomTag>[]).filter((t) => t && typeof t === 'object') : []).map((t) => ({
    ...t,
    id: String(t.id),
    levelId: t.levelId && levelIds.has(String(t.levelId)) ? String(t.levelId) : firstLevel,
    at: pt(t.at),
  }));
  d.objects = (Array.isArray(raw.objects) ? (raw.objects as Partial<PlacedObject>[]).filter((o) => o && typeof o === 'object') : []).map((o) => ({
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
  d.materials = raw.materials && typeof raw.materials === 'object' && !Array.isArray(raw.materials) ? (raw.materials as Record<string, string>) : {};
  d.textures = Array.isArray(raw.textures) ? (raw.textures as TextureAsset[]) : [];
  const rawSets = Array.isArray(raw.layerSets)
    ? (raw.layerSets as Partial<LayerSet>[])
        .filter((s) => s && typeof s === 'object' && typeof s.id === 'string')
        .map((s) => ({
          id: s.id!,
          name: String(s.name ?? s.id),
          overrides: s.overrides && typeof s.overrides === 'object' && !Array.isArray(s.overrides) ? s.overrides : {},
        }))
    : [];
  d.layerSets = rawSets.length ? rawSets : base.layerSets;
  d.activeLayerSet = d.layerSets.some((s) => s.id === raw.activeLayerSet) ? String(raw.activeLayerSet) : d.layerSets[0].id;
  d.layers3d = raw.layers3d && typeof raw.layers3d === 'object' && !Array.isArray(raw.layers3d) ? (raw.layers3d as Record<string, boolean>) : {};
  const outer = migrating;
  migrating = { version: raw.version };
  try {
    for (const fn of migrations) runHook('migration', fn, d);
  } finally {
    migrating = outer;
  }
  return d;
}

// ---------------------------------------------------------------------------
// Edit operations (call inside store.commit / store.preview)

/** One of the walls a split wall became: it covers [s0, s1] along the old wall, from its end a. */
export interface WallSplitPiece {
  id: string;
  s0: number;
  s1: number;
}
const wallSplitHooks: ((d: PlanData, oldId: string, pieces: WallSplitPiece[]) => void)[] = [];

/**
 * Told when splitWall divides wall `oldId` (Add Break, Break Wall, or a wall
 * drawn across it): `pieces` in order from the old wall's end a; the first
 * keeps `oldId`.
 * Openings and painted faces move over automatically; a feature that keeps
 * its own references to wall ids (and distances along walls) re-homes them
 * here (the counterpart of registerWallMergeHook).
 */
export function registerWallSplitHook(fn: (d: PlanData, oldId: string, pieces: WallSplitPiece[]) => void): void {
  wallSplitHooks.push(fn);
}

const wallEndSlideHooks: ((d: PlanData, wallId: string, shift: number) => void)[] = [];

/**
 * Told when end a of wall `wallId` slid along the wall's own line because
 * the wall it tees into moved (a T stem following its host, inside a commit
 * or drag preview), or a rebuilt wall took its id (notifyWallEndSlide):
 * every distance measured from end a changes by `shift`
 * (inches, rounded to 0.001; negative when end a slid toward end b) for it
 * to stay where it is in plan. The wall's doors and windows are re-measured
 * already; a feature that keeps its own distances along walls re-measures
 * them here.
 */
export function registerWallEndSlideHook(fn: (d: PlanData, wallId: string, shift: number) => void): void {
  wallEndSlideHooks.push(fn);
}

/**
 * Tell the end slide hooks (registerWallEndSlideHook) that end a of wall
 * `wallId` slid `shift` along the wall's line: a T stem following its host,
 * or a rebuilt wall that goes on under the id of the wall it replaces with
 * end a somewhere else (generated foundation walls), so what features
 * measure from end a stays where it is in plan.
 */
export function notifyWallEndSlide(d: PlanData, wallId: string, shift: number): void {
  for (const fn of wallEndSlideHooks) {
    try {
      fn(d, wallId, shift);
    } catch (err) {
      console.error('A wall end slide hook failed', err);
    }
  }
}

/** A wall with a raked top (features/walls adds `heightB`: the top at end b; `height` is the top at end a). */
type RakedWall = Wall & { heightB?: number };

/** Top heights at a wall's two ends (equal unless it is raked). */
function wallTops(w: Wall): [number, number] {
  const hb = (w as RakedWall).heightB;
  return [w.height, typeof hb === 'number' && Number.isFinite(hb) ? hb : w.height];
}

/**
 * Split `wall` at point p (which should lie on it). Openings move to whichever
 * piece contains their center; a raked top is cut at its height at p, so the
 * pieces slope on as one wall did. Returns the new second piece.
 */
export function splitWall(d: PlanData, wall: Wall, p: Vec2): Wall | null {
  const L = wallLength(wall);
  const t = dot(sub(p, wall.a), wallDir(wall));
  if (t < 1 || t > L - 1) return null;
  const second: Wall = { ...clone(wall), id: newId('w'), a: { ...p }, b: { ...wall.b } };
  const [ha, hb] = wallTops(wall);
  if (Math.abs(hb - ha) > 0.01) {
    const hp = Math.round((ha + ((hb - ha) * t) / L) * 1000) / 1000;
    (wall as RakedWall).heightB = hp;
    second.height = hp;
  }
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
  const pieces: WallSplitPiece[] = [
    { id: wall.id, s0: 0, s1: t },
    { id: second.id, s0: t, s1: L },
  ];
  for (const fn of wallSplitHooks) {
    try {
      fn(d, wall.id, pieces);
    } catch (err) {
      console.error('A wall split hook failed', err);
    }
  }
  return second;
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
 * Add a wall from a to b the way Chief Architect does: a wall the new one
 * starts or ends on the middle of stays whole (a T-junction, which rooms and
 * wall joins treat as a node), and so does the new wall where other walls
 * end on its middle; where the new wall crosses another (an X) both are
 * split there. Stretches already covered by a collinear wall are not added
 * again, except a Room Divider's: an invisible wall gives way to a new wall
 * of another kind drawn along it (the stretch they share becomes the new
 * wall). A raked top (`extra.heightB`) slopes on from piece to piece.
 * The new pieces' ends ask Auto Merge Collinear Walls to merge them with a
 * collinear wall of the same specification they continue (requestWallMerge;
 * never where the new wall crosses another), unless `opts.merge` is false
 * (walls imported, generated or pasted, which ask for themselves).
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
  opts: { merge?: boolean } = {},
): Wall[] {
  const make = (p: Vec2, q: Vec2): Wall => ({ ...clone(extra), id: newId('w'), levelId, a: { ...p }, b: { ...q }, thickness, height });
  const L = dist(a, b);
  if (L < 1) {
    // Degenerate; normalize() drops it.
    const w = make(a, b);
    d.walls.push(w);
    return [w];
  }
  const u = scale(sub(b, a), 1 / L);
  const n = perp(u);
  const cuts: number[] = [0, L];
  /** Where the new wall crosses another (an X): the pieces there never merge. */
  const crossings: number[] = [];
  const covered: [number, number][] = [];
  const interior = (t: number): boolean => t > ON_LINE && t < L - ON_LINE;
  const newKind = extra.kind ?? 'wall';
  const along = (w: Wall): boolean => Math.abs(dot(sub(w.a, a), n)) < ON_LINE && Math.abs(dot(sub(w.b, a), n)) < ON_LINE;
  // A Room Divider running on past the new wall's ends is cut there, so the stretch they share can give way to it below.
  if (newKind !== 'divider') {
    for (const p of [a, b]) {
      for (const w of [...d.walls]) {
        if (w.levelId !== levelId || w.kind !== 'divider' || !along(w) || samePoint(w.a, p) || samePoint(w.b, p)) continue;
        if (closestOnSegment(p, w.a, w.b).d < ON_LINE) splitWall(d, w, p);
      }
    }
  }
  for (const w of [...d.walls]) {
    if (w.levelId !== levelId) continue;
    const da = dot(sub(w.a, a), n);
    const db = dot(sub(w.b, a), n);
    const ta = dot(sub(w.a, a), u);
    const tb = dot(sub(w.b, a), u);
    // A divider (or the piece of one cut above) lying along the new wall is replaced by it.
    const lies = along(w) && Math.min(ta, tb) > -ON_LINE && Math.max(ta, tb) < L + ON_LINE;
    if (lies && w.kind === 'divider' && newKind !== 'divider' && Math.abs(tb - ta) > 1) {
      d.walls.splice(d.walls.indexOf(w), 1);
      continue;
    }
    if (along(w)) {
      // Collinear: the part of the new wall it already covers is not added again.
      const lo = Math.max(0, Math.min(ta, tb));
      const hi = Math.min(L, Math.max(ta, tb));
      if (hi - lo > 1) covered.push([lo, hi]);
      for (const t of [ta, tb]) if (interior(t)) cuts.push(t);
      continue;
    }
    // A wall ending on the new wall's middle (a T) leaves it whole. A proper
    // crossing (an X): split the crossed wall and break the new one.
    if ((da > ON_LINE && db < -ON_LINE) || (da < -ON_LINE && db > ON_LINE)) {
      const p = round3(lerp(w.a, w.b, da / (da - db)));
      const t = dot(sub(p, a), u);
      if (!interior(t)) continue;
      splitWall(d, w, p);
      cuts.push(t);
      crossings.push(t);
    }
  }
  cuts.sort((x, y) => x - y);
  const ts: number[] = [];
  for (const t of cuts) if (!ts.length || t - ts[ts.length - 1] > ON_LINE) ts.push(t);
  ts[ts.length - 1] = L;
  const at = (t: number): Vec2 => (t <= 0 ? { ...a } : t >= L ? { ...b } : round3(add(a, scale(u, t))));
  // A raked top (`heightB`, the top at b) is cut at its height where the wall is broken, as splitWall does.
  const hb = (extra as Partial<RakedWall>).heightB;
  const raked = typeof hb === 'number' && Number.isFinite(hb) && Math.abs(hb - height) > 0.01;
  const top = (t: number): number => (t <= 0 ? height : t >= L ? hb! : Math.round((height + ((hb! - height) * t) / L) * 1000) / 1000);
  const out: Wall[] = [];
  for (let i = 0; i + 1 < ts.length; i++) {
    const mid = (ts[i] + ts[i + 1]) / 2;
    if (covered.some(([lo, hi]) => mid > lo && mid < hi)) continue;
    const w = make(at(ts[i]), at(ts[i + 1]));
    if (raked) {
      w.height = top(ts[i]);
      const end = top(ts[i + 1]);
      if (Math.abs(end - w.height) > 0.01) (w as RakedWall).heightB = end;
      else delete (w as RakedWall).heightB;
    }
    d.walls.push(w);
    out.push(w);
    if (opts.merge === false) continue;
    for (const t of [ts[i], ts[i + 1]]) if (!crossings.some((x) => Math.abs(x - t) <= ON_LINE)) requestWallMerge(d, levelId, at(t), [w.id]);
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
  opts: { merge?: boolean } = {},
): Wall {
  const pieces = addWallPieces(d, levelId, a, b, thickness, height, extra, opts);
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

/**
 * The sample house. `add` adds each wall (the parity fixtures pass one that
 * splits walls at their T's, as older plans have them).
 */
export function samplePlan(add: typeof addWall = addWall): PlanData {
  const d = emptyPlan();
  const L = d.levels[0].id;
  const T = d.settings.exteriorWallThickness;
  const I = d.settings.interiorWallThickness;
  const H = d.levels[0].height;
  const ft = (n: number): number => n * 12;
  const P = (x: number, y: number): Vec2 => ({ x: ft(x), y: ft(y) });

  // Exterior
  const ext = [P(0, 0), P(44, 0), P(44, 32), P(0, 32)];
  for (let i = 0; i < 4; i++) add(d, L, ext[i], ext[(i + 1) % 4], T, H);
  // Interior: living/kitchen on the left, bedrooms on the right with a hall.
  add(d, L, P(24, 0), P(24, 32), I, H);
  add(d, L, P(24, 14), P(44, 14), I, H);
  add(d, L, P(24, 19), P(44, 19), I, H);
  add(d, L, P(34, 19), P(34, 32), I, H);
  add(d, L, P(34, 0), P(34, 14), I, H);
  add(d, L, P(0, 18), P(12, 18), I, H);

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
