// Extension points. Each feature lives in src/features/<name>/index.ts and
// registers what it adds — entity types, tools, menu commands, layers, 2D
// drawers, 3D builders, library items, materials, estimators — at module load.
// src/features/index.ts imports every feature automatically, so adding a
// feature never requires editing a shared file.
//
// Registration order: core modules (core/*.ts, including the core File/Edit/
// View/Help commands) register first, then the core-owned features (walls,
// openings, rooms, levels), then every other feature folder in alphabetical
// order. A later registration with the same id replaces an earlier one,
// which is how a feature overrides a default (e.g. a richer 'ceilings' 3D
// builder, or 'file.new' from a templates feature) — at module load or in init().

import type * as THREE from 'three';
import type { App } from './app';
import type { DrawingBuilder, EntityRef } from './drawing';
import type { Vec2 } from './geometry';
import type { Level, PlacedObject, PlanData, PlanStore, Room, Wall, Opening } from './model';
import { nonExteriorWallKinds, nonRoomWallKinds } from './model';
import type { WallOutline } from './geometry';

export type { EntityRef } from './drawing';
export { registerHeavyKey, registerMigration, registerNormalizer } from './model';

/** Registries keyed by id: later registrations replace earlier ones. */
class Registry<T extends { id: string }> {
  private map = new Map<string, T>();
  private listeners: (() => void)[] = [];
  add(item: T): void {
    this.map.set(item.id, item);
    for (const fn of this.listeners) fn();
  }
  get(id: string): T | undefined {
    return this.map.get(id);
  }
  /** Remove an item (e.g. a layer created for imported data that is gone); listeners run when it was there. */
  remove(id: string): boolean {
    if (!this.map.delete(id)) return false;
    for (const fn of this.listeners) fn();
    return true;
  }
  all(): T[] {
    return [...this.map.values()];
  }
  /** All items sorted by their `order` (then id). */
  sorted(): T[] {
    return this.all().sort((a, b) => ((a as { order?: number }).order ?? 0) - ((b as { order?: number }).order ?? 0) || a.id.localeCompare(b.id));
  }
  onChange(fn: () => void): void {
    this.listeners.push(fn);
  }
}

// ---------------------------------------------------------------------------
// Features

export interface Feature {
  id: string;
  /** Called once after the app (store, editor, 3D view, UI) exists. */
  init?(app: App): void;
}
export const features = new Registry<Feature>();
export function registerFeature(f: Feature): void {
  features.add(f);
}

// ---------------------------------------------------------------------------
// Entity types: anything selectable in the plan (walls, openings, objects,
// rooms, roof planes, stairs, dimensions, text...).

/** A drag in progress; called inside store.preview. */
export interface DragSession {
  move(p: Vec2, e: ToolPointer): void;
  /** Optional cleanup before the preview is committed. */
  end?(): void;
}

export interface Handle {
  /** Plan position of the handle. */
  p: Vec2;
  /** 'corner' squares, 'edge' diamonds, 'rotate' circles, 'move' crosses. */
  kind?: 'corner' | 'edge' | 'rotate' | 'move';
  /** Draw as a diamond instead of Chief's square (e.g. the Electrical Connection handle). */
  shape?: 'diamond';
  cursor?: string;
  /** Start dragging this handle; return the session. */
  drag(app: App, start: Vec2): DragSession;
}

export interface EntityType {
  /** Matches EntityRef.type. */
  id: string;
  /** Title for the properties panel, e.g. "Wall", "Base Cabinet". */
  title(app: App, id: string): string;
  exists(app: App, id: string): boolean;
  /**
   * The id an entity that no longer exists has now that walls merged (Auto
   * Merge Collinear Walls, PlanStore.wallMergedInto), so the selection
   * follows it (a wall: the wall it became part of); undefined when it is gone.
   */
  mergedId?(app: App, id: string): string | undefined;
  /** Level the entity is on (undefined = shown on every level, e.g. site items). */
  levelOf?(app: App, id: string): string | undefined;
  /** Delete inside a commit. */
  remove?(d: PlanData, id: string): void;
  /**
   * Move by delta inside a commit/preview. Enables generic drag-move, nudging
   * and multi-select moves. `moving` lists everything moving together (so a
   * wall can stretch neighbours that are not moving, but not ones that are).
   */
  translate?(d: PlanData, id: string, delta: Vec2, moving: EntityRef[]): void;
  /** Rotate by angle (radians, clockwise on screen) about a point. */
  rotate?(d: PlanData, id: string, angle: number, about: Vec2): void;
  /**
   * Data to put on the clipboard. `selection` is everything being copied, so
   * an entity carried by another one (a door in a copied wall) can return
   * null to avoid being pasted twice.
   */
  copy?(app: App, id: string, selection?: EntityRef[]): unknown;
  /** Paste clipboard data onto a level offset by delta; returns the new id. */
  paste?(d: PlanData, data: unknown, levelId: string, delta: Vec2): string | null;
  /** Edit handles shown when this entity is the only selection. */
  handles?(app: App, id: string): Handle[];
  /** Custom body drag (e.g. walls move perpendicular). Defaults to translate. */
  drag?(app: App, id: string, start: Vec2): DragSession | null;
  /** Double-click action, e.g. open a specification dialog. */
  open?(app: App, id: string): void;
  /** Extra decorations while selected (e.g. a wall's length dimension), in plan coordinates. */
  overlay?(app: App, id: string, d: DrawingBuilder): void;
  /**
   * Entities of this type that should move/rotate along with `moving` although
   * they are not selected (e.g. a room's name tag when all of its walls move).
   * The editor adds them to translate/rotate/drag operations.
   */
  followers?(app: App, moving: EntityRef[]): EntityRef[];

  // --- Agent B: optional hooks used by the Edit Toolbar (core/edit-tools-builtin.ts)
  /** Plan bounding box (Center Object, Align/Distribute). Defaults to the bounds of the entity's prims. */
  bounds?(app: App, id: string): { minX: number; minY: number; maxX: number; maxY: number } | null;
  /** Mirror across the line a-b inside a commit (Reflect About Object). */
  reflect?(d: PlanData, id: string, a: Vec2, b: Vec2): void;
  /** Layer id(s) of the entity (Object Layer field). Defaults to the layers of its prims. */
  layerOf?(app: App, id: string): string | string[] | undefined;
}
export const entityTypes = new Registry<EntityType>();
export function registerEntityType(t: EntityType): void {
  entityTypes.add(t);
}

// ---------------------------------------------------------------------------
// Properties panel. Several features can contribute sections for one entity
// type (e.g. "Wall", "Wall Type", "Materials"); type '*' applies to all.

export type Field =
  | { kind: 'length'; label: string; value: number; min?: number; max?: number; set(v: number): void }
  | { kind: 'number'; label: string; value: number; min?: number; max?: number; step?: number; unit?: string; set(v: number): void }
  | { kind: 'angle'; label: string; /** degrees */ value: number; set(v: number): void }
  | { kind: 'text'; label: string; value: string; multiline?: boolean; set(v: string): void }
  | { kind: 'select'; label: string; value: string; options: { value: string; label: string }[]; set(v: string): void }
  | { kind: 'checkbox'; label: string; value: boolean; set(v: boolean): void }
  | { kind: 'color'; label: string; value: string; set(v: string): void }
  | { kind: 'material'; label: string; /** material id or null for the default */ value: string | null; set(v: string | null): void }
  | { kind: 'button'; label: string; danger?: boolean; primary?: boolean; run(): void }
  | { kind: 'info'; label: string; value: string }
  | { kind: 'custom'; label?: string; render(el: HTMLElement): void };

export interface PropSection {
  title: string;
  fields: Field[];
  /** Sections sort by order; the entity's own section should use 0. */
  order?: number;
  collapsed?: boolean;
  // --- Agent D: specification dialogs
  /** Chief panel this section belongs to in the Specification dialog (overrides core/ui/spec-panels.ts). */
  panel?: string;
}

export interface PropsProvider {
  id: string;
  /** Entity type id or '*'. */
  type: string;
  order?: number;
  sections(app: App, ref: EntityRef): PropSection | PropSection[] | null;
}
export const propsProviders = new Registry<PropsProvider>();
export function registerProps(p: PropsProvider): void {
  propsProviders.add(p);
}

// ---------------------------------------------------------------------------
// Tools (plan editing modes)

export interface SnapOptions {
  /** Angle-snap relative to this point (15° steps), with lengths rounded to the grid. */
  from?: Vec2 | null;
  /** Disable angle snapping (Chief: Ctrl held while drawing = unrestricted). */
  free?: boolean;
  /** Angle-snap step in radians (default 15°; Chief: Shift held restricts to 45°/90°, use Math.PI / 4). */
  angleStep?: number;
  /** Snap to wall joints / points on walls / registered snap points. Default true. */
  joints?: boolean;
  walls?: boolean;
  points?: boolean;
  /** Grid size in inches (default: 1, or the user's grid preference). */
  grid?: number;
  /** Points to ignore (e.g. the joint being dragged). */
  ignore?: Vec2[];
  /**
   * Walls (Chief): Allowed Angles take priority over Object Snaps. With `from`
   * set, a wall end or snap point is used only if it lies on the angle ray,
   * and an on-wall snap lands where the ray crosses the wall's centreline;
   * a wall end within `joinDistance` of the pointer still wins.
   */
  preferAngle?: boolean;
  /**
   * Plan inches: an end within this distance (or the other wall's thickness,
   * whichever is larger) joins another wall's end or centreline, even with
   * Object Snaps off (Chief joins walls within the larger wall thickness).
   */
  joinDistance?: number;
}

export interface SnapResult {
  point: Vec2;
  kind: 'joint' | 'wall' | 'point' | 'angle' | 'grid' | 'none';
  /** The wall snapped to, for kind 'wall'/'joint'. */
  wallId?: string;
}

export interface ToolPointer {
  /** Raw plan position. */
  p: Vec2;
  /** Position in canvas pixels. */
  screen: Vec2;
  button: number;
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  /** Snap p with the editor's snapping (see SnapOptions). */
  snap(opts?: SnapOptions): SnapResult;
}

export interface Tool {
  id: string;
  label: string;
  /** Toolbar group id (registerToolGroup). Tools without a group appear only in menus. */
  group?: string;
  /** Menu path for the menu bar, e.g. "Build/Walls". */
  menu?: string;
  /** Single-key shortcut, e.g. 'w'. */
  key?: string;
  order?: number;
  /** Short inline SVG markup or a 1–2 character glyph for the toolbar. */
  icon?: string;
  /** Agent B: longer description for the status bar and Tool Search. */
  description?: string;
  cursor?: string;
  /** View types the tool works in (default: the plan only). With '3d', choosing it in a 3D tab does not bring the Floor Plan forward. */
  views?: ('plan' | '3d')[];
  /**
   * A click-to-place tool (Chief: doors, windows, cabinets, library objects)
   * that also works in camera views: a click there is handed to pointerMove,
   * pointerDown and pointerUp at the plan point where the pointer ray hits a
   * wall (just outside the clicked face) or a floor, on that floor's level.
   * Default: true for the place-object tool and the doors, windows and
   * cabinets tool groups (core/view3d-nav.ts), false otherwise.
   */
  place3d?: boolean;
  /** Status-bar hint. */
  hint?(app: App): string;
  activate?(app: App): void;
  /** Leave the tool (finish any in-progress action). */
  deactivate?(app: App): void;
  pointerDown?(app: App, e: ToolPointer): void;
  pointerMove?(app: App, e: ToolPointer): void;
  pointerUp?(app: App, e: ToolPointer): void;
  doubleClick?(app: App, e: ToolPointer): void;
  /**
   * The tool takes right-button drags as drawing gestures (Chief: a right
   * drag draws a wall and starts continuous drawing): pointerDown at the
   * press point, pointerMove, pointerUp, all with button 2 and no contextual
   * menu. A right click without a drag stays a right click.
   */
  rightDrag?: boolean;
  /** Abort the gesture or chain in progress (two mouse buttons pressed at once, like Esc). */
  cancel?(app: App): void;
  /**
   * A mode of the selection rather than a tool (Chief's Edit Toolbar click
   * modes: Point to Point Move, Add Break...): never in the Esc tool history,
   * and leaving it for another tool records Select Objects there. An
   * internal tool (no toolbar group or menu) an Edit Toolbar entry switches
   * to as it runs counts as one unless it sets this to false
   * (core/edit-tools.ts).
   */
  subMode?: boolean;
  /** Return true if the key was handled. */
  keyDown?(app: App, e: KeyboardEvent): boolean;
  /** Draw previews (plan coordinates) on top of the plan. */
  overlay?(app: App, d: DrawingBuilder): void;
  /** Properties panel content while this tool is active and nothing is selected. */
  idleProps?(app: App): PropSection[] | null;
  /** Double-click on its toolbar button: this tool's own defaults (Default Settings section ids, or a command id). */
  defaults?: string | string[];
}
export const tools = new Registry<Tool>();
export function registerTool(t: Tool): void {
  tools.add(t);
}

export interface ToolGroup {
  id: string;
  label: string;
  order: number;
}
export const toolGroups = new Registry<ToolGroup>();
export function registerToolGroup(g: ToolGroup): void {
  toolGroups.add(g);
}

// ---------------------------------------------------------------------------
// Menu commands

export interface Command {
  id: string;
  label: string;
  /** Menu path: "File", "File/Export", "3D/Render"... */
  menu: string;
  order?: number;
  /** Shortcut shown in the menu and bound globally, e.g. "Ctrl+Shift+E", "F5". */
  key?: string;
  run(app: App): void | Promise<void>;
  enabled?(app: App): boolean;
  checked?(app: App): boolean;
  /** Draw a separator above this item. */
  separator?: boolean;
  // --- Agent B: toolbar presentation (optional; core/ui/icons supplies icons by id when absent)
  /** Inline SVG markup for toolbar buttons and menus. */
  icon?: string;
  /** Longer description for the status bar and Tool Search. */
  description?: string;
  /** Double-click on its toolbar button: its own defaults (Default Settings section ids, or a command id). */
  defaults?: string | string[];
}
export const commands = new Registry<Command>();
export function registerCommand(c: Command): void {
  commands.add(c);
}

// ---------------------------------------------------------------------------
// Layers: every primitive and 3D mesh names a layer; layer sets control
// what each drawing shows.

export interface Layer {
  id: string;
  name: string;
  /** Group heading in the layers panel ("Architectural", "Electrical", "Annotation"...). */
  group?: string;
  order?: number;
  /** Visible in 2D by default. Default true. */
  visible?: boolean;
  /** Visible in 3D by default. Default true. Layers that never appear in 3D can ignore this. */
  visible3d?: boolean;
  /** Has 3D content (shown in the 3D column of the layers panel). */
  has3d?: boolean;
}
export const layers = new Registry<Layer>();
export function registerLayer(l: Layer): void {
  layers.add(l);
}
/** Remove a layer registered at run time (plan-specific layers such as imported CAD layers). */
export function unregisterLayer(id: string): void {
  layers.remove(id);
}

// ---------------------------------------------------------------------------
// 2D drawers: emit the display list for one level.

export interface DrawOptions {
  /** Drawing a reference copy (e.g. the level below, faded). Draw only walls/outlines. */
  ghost: boolean;
  /** Drawing for print/export rather than the screen (skip hover-only decorations). */
  print: boolean;
  /**
   * Pixels per inch the output will be viewed at: the screen zoom, or the
   * sheet scale passed to buildDisplayList({zoom}) for layouts/print/export.
   * Use it only for sizes meant to look constant on the page (dimension
   * offsets, tick marks); prefer zoom-independent output.
   */
  zoom: number;
}

export interface Drawer {
  id: string;
  /** Paint order: terrain 0, rooms 10, floors/decks 15, walls 30, openings 40, objects 50, roof 60, annotations 80. */
  order: number;
  draw(app: App, d: DrawingBuilder, level: Level, opts: DrawOptions): void;
}
export const drawers = new Registry<Drawer>();
export function registerDrawer(dr: Drawer): void {
  drawers.add(dr);
}

// ---------------------------------------------------------------------------
// Plan overlays: decorations drawn on top of the plan every frame (not printed,
// not layer-filtered), e.g. temporary dimensions for the selection.

export interface Overlay {
  id: string;
  order?: number;
  /** Draw in plan coordinates. Called on every redraw; keep it cheap. */
  draw(app: App, d: DrawingBuilder): void;
  /**
   * The Select tool offers clicks to overlays before hit-testing; return true
   * to consume the click (e.g. clicking a temporary dimension to type a value).
   */
  click?(app: App, e: ToolPointer): boolean;
}
export const overlays = new Registry<Overlay>();
export function registerOverlay(o: Overlay): void {
  overlays.add(o);
}

// ---------------------------------------------------------------------------
// Snapping targets contributed by features (object corners, stair ends, CAD points...)

export interface SnapPointSource {
  id: string;
  points(app: App, levelId: string): Vec2[];
}
export const snapSources = new Registry<SnapPointSource>();
export function registerSnapPoints(s: SnapPointSource): void {
  snapSources.add(s);
}

// ---------------------------------------------------------------------------
// 3D builders

export interface MeshMeta {
  /** Layer id (controls 3D visibility). */
  layer: string;
  /** Entity the mesh belongs to: clicking it in 3D selects that entity. */
  ref?: EntityRef;
  levelId?: string;
  /** Material surface key (e.g. "w123:left") for the material painter. */
  surface?: string;
  /**
   * Per-material-group surface keys for meshes with several groups (walls:
   * `w12:left` / `w12:right`, null for unpaintable faces). A painter resolves
   * a hit with `userData.surfaces?.[hit.face.materialIndex] ?? userData.surface`.
   */
  surfaces?: (string | null)[];
  /** Cast and receive shadows. Default true. */
  shadows?: boolean;
  /** Keep the geometry's own UVs instead of world-space inch UVs. */
  keepUVs?: boolean;
}

/** A vertical obstacle for walk-through collision (absolute heights). */
export interface Blocker {
  a: Vec2;
  b: Vec2;
  /** Total thickness across the segment. */
  thickness: number;
  y0: number;
  y1: number;
}

/** Something you can stand on in walk-through mode (floors, stairs, ramps, decks, terrain). */
export interface WalkSurface {
  contains(p: Vec2): boolean;
  /** Absolute height of the surface at p. */
  heightAt(p: Vec2): number;
}

export interface LightMeta {
  /** 'interior' lights switch on with the "interior lighting" toggle. */
  kind: 'interior' | 'exterior';
  levelId?: string;
  ref?: EntityRef;
}

export interface Build3DContext {
  app: App;
  plan: PlanData;
  store: PlanStore;
  /** Add an object (already positioned in world inches). Meshes inside get `meta`. */
  add(obj: THREE.Object3D, meta: MeshMeta): void;
  /**
   * Material for a surface: the plan's override for `surface` (set by the
   * material painter) if any, else `defaultId`. Pass surface null for fixed materials.
   */
  mat(surface: string | null, defaultId: string): THREE.Material;
  /** Extrude a plan polygon between absolute heights y0..y1 and add it. */
  prism(poly: Vec2[], y0: number, y1: number, material: THREE.Material, meta: MeshMeta, holes?: Vec2[][]): THREE.Mesh | null;
  addBlocker(b: Blocker): void;
  addWalkSurface(s: WalkSurface): void;
  addLight(light: THREE.Light, meta: LightMeta): void;
  /** Absolute floor height of a level. */
  elevation(levelId: string): number;
  /** Floor holes (stairwells...) for a level, from registerFloorHoles. */
  floorHoles(levelId: string): Vec2[][];
  /** Scratch space shared by builders during one build. */
  shared: Map<string, unknown>;
}

export interface Builder3D {
  id: string;
  /** walls 10, floors 20, ceilings 30, roofs 40, objects 50, site 60. */
  order: number;
  build(ctx: Build3DContext): void;
}
export const builders3d = new Registry<Builder3D>();
export function registerBuilder3D(b: Builder3D): void {
  builders3d.add(b);
}

export interface FloorHoleSource {
  id: string;
  /**
   * Polygons cut out of this level's floor (e.g. the stairwell above a stair).
   * The core builders cut them from `level`'s floor and from the ceiling of
   * the level below.
   */
  holes(app: App, level: Level): Vec2[][];
}
export const floorHoleSources = new Registry<FloorHoleSource>();
export function registerFloorHoles(s: FloorHoleSource): void {
  floorHoleSources.add(s);
}

/** Handles clicks in the 3D view before selection (e.g. the material painter). */
export interface Pick3DHandler {
  id: string;
  /** Return true if handled. `hit.object.userData` has the MeshMeta. */
  pick(app: App, hit: THREE.Intersection, e: PointerEvent): boolean;
}
export const pick3dHandlers = new Registry<Pick3DHandler>();
export function registerPick3D(h: Pick3DHandler): void {
  pick3dHandlers.add(h);
}

// ---------------------------------------------------------------------------
// Walls, openings and rooms

export interface WallKind {
  /** Matches Wall.kind. */
  id: string;
  label: string;
  /** Does this kind enclose rooms? (dividers and railings do). Default true. */
  boundsRooms?: boolean;
  /** Can doors and windows be placed in it? Default true. */
  hostsOpenings?: boolean;
  /** Do wall-mounted / floor library objects back onto it? Default true. */
  snapsObjects?: boolean;
  /** Can it be an exterior wall (copied up by Add Floor, part of the footprint)? Default true. */
  exterior?: boolean;
  /** Defaults for new walls of this kind (else the plan's wall thickness and the floor height). */
  defaults?: { thickness?: number; height?: number };
  /** Draw in the plan instead of the standard filled wall. */
  draw2d?(app: App, d: DrawingBuilder, wall: Wall, outline: WallOutline, opts: DrawOptions): void;
  /** Build in 3D instead of the standard wall. */
  build3d?(ctx: Build3DContext, wall: Wall, outline: WallOutline): void;
}
export const wallKinds = new Registry<WallKind>();
export function registerWallKind(k: WallKind): void {
  wallKinds.add(k);
  if (k.boundsRooms === false) nonRoomWallKinds.add(k.id);
  else nonRoomWallKinds.delete(k.id);
  if (k.exterior === false) nonExteriorWallKinds.add(k.id);
  else nonExteriorWallKinds.delete(k.id);
}

const PLAIN_WALL: WallKind = { id: 'wall', label: 'Wall' };

/** The registered kind of a wall (a plain 'wall' kind when unregistered), for its flags. */
export function wallKindOf(w: Pick<Wall, 'kind'>): WallKind {
  return wallKinds.get(w.kind ?? 'wall') ?? PLAIN_WALL;
}

/** Geometry of an opening in its wall, for drawing and building. */
export interface OpeningFrame {
  wall: Wall;
  /** Unit vector along the wall (a -> b) and its left normal. */
  u: Vec2;
  n: Vec2;
  /** Distances along the wall of the opening's two sides. */
  s0: number;
  s1: number;
  /** Plan points on the wall centerline at s0/s1. */
  c0: Vec2;
  c1: Vec2;
  /** Absolute height of the level floor. */
  floorY: number;
}

export interface OpeningStyle {
  id: string;
  kind: Opening['kind'];
  label: string;
  /** Library path, e.g. "Doors/Exterior". */
  category?: string;
  order?: number;
  defaults: { width: number; height: number; sill: number };
  /** Plan symbol (the wall gap is already cleared). */
  draw2d(app: App, d: DrawingBuilder, o: Opening, f: OpeningFrame, opts: DrawOptions): void;
  /** 3D frame, leaves, glass and trim (the wall hole is already cut). */
  build3d(ctx: Build3DContext, o: Opening, f: OpeningFrame): void;
}
export const openingStyles = new Registry<OpeningStyle>();
export function registerOpeningStyle(s: OpeningStyle): void {
  openingStyles.add(s);
}

/**
 * How a room type behaves (Chief Architect's room "function"):
 * interior — ceiling, roof above, counts as living area, moldings, outlets;
 * exterior — deck/balcony/court: no ceiling, roof or moldings, weatherproof outlets;
 * garage / porch / slab — ceiling and roof but not living area (slab: a
 * concrete slab floor, like a garage without its foundation curbs);
 * attic — no ceiling; open-below — no floor (stairwells), crown molding only.
 */
export type RoomKind = 'interior' | 'exterior' | 'garage' | 'porch' | 'slab' | 'attic' | 'open-below';

export interface RoomType {
  id: string;
  label: string;
  order?: number;
  /** Default 'interior'. */
  kind?: RoomKind;
  /** Applied to a room's tag (and plan.materials) when the user picks this type. */
  apply?(d: PlanData, tagId: string): void;
}
export const roomTypes = new Registry<RoomType>();
export function registerRoomType(t: RoomType): void {
  roomTypes.add(t);
}

/** The behaviour of a room, from its tag's room type (default 'interior'). */
export function roomKind(room: Room): RoomKind {
  return roomTypes.get(room.tag?.type ?? '')?.kind ?? 'interior';
}

// ---------------------------------------------------------------------------
// Library (catalog) objects

export interface LightSpec {
  type: 'point' | 'spot' | 'rect';
  /** Local position relative to the object's bottom center (x width, y up, z front). */
  position: [number, number, number];
  color?: string;
  /** Approximate output in lumens. */
  lumens: number;
  /** Spot: cone half-angle in degrees; spot/rect: direction to aim at (local). */
  angle?: number;
  target?: [number, number, number];
  /** Rect lights: size in inches. */
  width?: number;
  height?: number;
}

/**
 * Helpers for building library models: everything in local inches. Meshes
 * made by the kit carry `userData.surface = "<objectId>:<slot>"` (the
 * material painter's key). Meshes get world-space UVs unless a mesh sets
 * `mesh.userData.keepUVs = true` (models with authored UVs, e.g. fabric).
 */
export interface ModelKit {
  /** Material for a slot of this object (user override, else the item's default). */
  mat(slot: string): THREE.Material;
  /** A box with its bottom-center at (x, y, z). */
  box(w: number, h: number, d: number, x: number, y: number, z: number, slot: string): THREE.Mesh;
  /** A vertical cylinder with its bottom-center at (x, y, z). */
  cylinder(rTop: number, rBottom: number, h: number, x: number, y: number, z: number, slot: string, segments?: number): THREE.Mesh;
  /** A sphere centered at (x, y, z). */
  sphere(r: number, x: number, y: number, z: number, slot: string): THREE.Mesh;
  /** Extrude a 2D outline (in the X/Y plane) along Z by depth, with its back face at z. */
  extrude(outline: Vec2[], depth: number, z: number, slot: string): THREE.Mesh;
  /** Lathe a profile (x = radius, y = height) around the Y axis. */
  lathe(profile: Vec2[], slot: string, segments?: number): THREE.Mesh;
  group(...children: THREE.Object3D[]): THREE.Group;
  THREE: typeof THREE;
}

export interface CatalogItem {
  id: string;
  name: string;
  /** Library path, e.g. "Furniture/Living Room". */
  category: string;
  width: number;
  depth: number;
  height: number;
  /** Default height of the bottom above the floor. */
  elevation?: number;
  /** Floor items rest on the floor; wall items snap their back to a wall; ceiling items hang from the ceiling. */
  mount?: 'floor' | 'wall' | 'ceiling';
  /** Floor items back onto a nearby wall when placed (default true); false for free-standing things such as trees. */
  snapToWalls?: boolean;
  /** Plan layer; default 'objects'. */
  layer?: string;
  /** Material slots -> default material id. */
  slots?: Record<string, string>;
  defaultProps?: Record<string, unknown>;
  keywords?: string[];
  /**
   * Plan symbol. `local` maps local points to plan points: local x runs
   * across the width (-w/2..w/2), local y across the depth with the back
   * at -d/2 and the front at +d/2.
   */
  symbol(d: DrawingBuilder, o: PlacedObject, local: (p: Vec2) => Vec2): void;
  /**
   * 3D model in local inches: origin at bottom-center, X = width, Y = up, front faces +Z.
   * Models are built once per distinct (item, size, elevation, mirrored,
   * props, painted slots) and shared by every object that matches, so a
   * model must depend only on those (models that read the object's position,
   * rotation or level are detected and built per object).
   */
  model(o: PlacedObject, kit: ModelKit): THREE.Object3D;
  /** Set false to build this item's model for every object (never shared). */
  cacheModel?: boolean;
  /** Extra property fields (item options). */
  props?(app: App, o: PlacedObject): Field[];
  lights?(o: PlacedObject): LightSpec[];
}
export const catalog = new Registry<CatalogItem>();
export function registerCatalogItem(item: CatalogItem): void {
  catalog.add(item);
}

// ---------------------------------------------------------------------------
// Materials

export interface MaterialDef {
  id: string;
  name: string;
  /** Library path, e.g. "Paint", "Flooring/Wood", "Roofing". */
  category: string;
  /** Base color (multiplies the texture unless `tint` is set; also the swatch colour in the UI). */
  color: string;
  /**
   * Colour multiplied with the texture in 3D when it should differ from
   * `color`, e.g. '#ffffff' for a texture that already carries its colours
   * (brick and mortar); `color` then stays the representative swatch colour.
   */
  tint?: string;
  roughness?: number;
  metalness?: number;
  /** < 1 for glass etc. */
  opacity?: number;
  /** Physically-based transmission for glass (ray tracing). */
  transmission?: number;
  emissive?: string;
  emissiveIntensity?: number;
  /**
   * Texture: a generator id from registerTextureGenerator (e.g. "wood-planks"),
   * or "asset:<TextureAsset id>" for an imported image.
   */
  texture?: string;
  textureParams?: Record<string, unknown>;
  /** Real-world size one texture tile covers, in inches: [width, height]. */
  tile?: [number, number];
  /** Texture origin offset in inches [x, y] and angle in degrees (counterclockwise), Chief's Offset and Angle. */
  offset?: [number, number];
  angle?: number;
  /** Generate a matching bump map from the texture. */
  bump?: number;
  doubleSided?: boolean;
}
export const materialDefs = new Registry<MaterialDef>();
export function registerMaterial(m: MaterialDef): void {
  materialDefs.add(m);
}

export interface TextureGenerator {
  id: string;
  /** Draw one seamless tile. */
  generate(params: Record<string, unknown>): HTMLCanvasElement;
  /** Optional matching height map (light = raised) for MaterialDef.bump; defaults to the colour tile. */
  bump?(params: Record<string, unknown>): HTMLCanvasElement;
}
export const textureGenerators = new Registry<TextureGenerator>();
export function registerTextureGenerator(g: TextureGenerator): void {
  textureGenerators.add(g);
}

// ---------------------------------------------------------------------------
// Estimating, schedules, settings dialogs, side panels, workspace views

export type EstimateUnit = 'ea' | 'lf' | 'sf' | 'sy' | 'cy' | 'bf' | 'sq' | 'gal' | 'lb' | 'hr';

export interface EstimateLine {
  /** "Framing", "Drywall", "Roofing", "Doors", "Cabinets"... */
  category: string;
  /** Human description, e.g. "2x6 stud, 8'". */
  item: string;
  /** Stable key for the unit-cost table, e.g. "stud-2x6-8". */
  code: string;
  qty: number;
  unit: EstimateUnit;
  /** Default unit cost in dollars, used until the user sets one. */
  unitCost?: number;
  notes?: string;
}

export interface Estimator {
  id: string;
  estimate(app: App): EstimateLine[];
  /**
   * Optional: the same lines for the whole plan, each tagged with the floor
   * it belongs to when the estimator knows it (framing members know their
   * floor). The Materials List uses it for its Floor column instead of
   * estimating each floor alone; lines left without a levelId are split the
   * usual way.
   */
  estimateByLevel?(app: App): (EstimateLine & { levelId?: string })[];
}
export const estimators = new Registry<Estimator>();
export function registerEstimator(e: Estimator): void {
  estimators.add(e);
}

export interface ScheduleColumn {
  key: string;
  label: string;
  align?: 'left' | 'right' | 'center';
}

export interface Schedule {
  id: string;
  title: string;
  order?: number;
  columns: ScheduleColumn[];
  rows(app: App): Record<string, string | number>[];
}
export const schedules = new Registry<Schedule>();
export function registerSchedule(s: Schedule): void {
  schedules.add(s);
}

/** A section in the "Default Settings" dialog (plan defaults saved with the plan). */
export interface DefaultsSection {
  id: string;
  title: string;
  order?: number;
  fields(app: App): Field[];
  // --- Agent D: Default Settings tree
  /** Place in the Default Settings tree, e.g. ['Floors and Rooms', 'Room Labels'] (see core/ui/defaults-dialog.ts). */
  path?: string[];
  /** Extra words the Default Settings search matches. */
  keywords?: string[];
  /** A defaults dialog with several panels (Chief's paneled defaults dialogs); `fields` stays the single-panel form. */
  panels?(app: App): { name: string; groups: { title?: string; fields: Field[] }[] }[];
  /** Title of its defaults dialog (default: "<tree label> Defaults"). */
  dialogTitle?: string;
}
export const defaultsSections = new Registry<DefaultsSection>();
export function registerDefaultsSection(s: DefaultsSection): void {
  defaultsSections.add(s);
}

/** A section in the "Preferences" dialog (per-user settings). */
export interface PrefsSection {
  id: string;
  title: string;
  order?: number;
  fields(app: App): Field[];
  // --- Agent D: Preferences panels
  /** Preferences panel (first element) this section goes in, e.g. ['Render'] (see core/ui/prefs-dialog.ts). */
  path?: string[];
  /** Extra words for searching. */
  keywords?: string[];
}
export const prefsSections = new Registry<PrefsSection>();
export function registerPrefsSection(s: PrefsSection): void {
  prefsSections.add(s);
}

// --- Agent C: view tabs and side windows
/** Dock location of a side window. */
export type SideDock = 'left' | 'right' | 'bottom';
/** Type of a view tab (Chief's view window types). */
export type ViewKind = 'plan' | 'camera' | 'overview' | 'elevation' | 'walk' | 'raytrace' | 'layout' | 'materials-list' | 'workspace';

/** A tab in the right-hand side panel (Properties, Library, Layers, Materials, Cameras...). */
export interface SidePanel {
  id: string;
  label: string;
  order: number;
  /** Render into `el` (called whenever the panel is shown or app.ui.refreshPanels() runs). */
  render(app: App, el: HTMLElement): void;
  // --- Agent C: side windows (core/ui/sidewindows.ts)
  /** Side window title (Chief name, e.g. "Library Browser"); defaults to `label`. */
  title?: string;
  /** Where the side window docks by default. Default 'right'. */
  dock?: SideDock;
  /** Open at first launch (and after Restore Side Windows). Default false. */
  defaultVisible?: boolean;
}
export const sidePanels = new Registry<SidePanel>();
export function registerSidePanel(p: SidePanel): void {
  sidePanels.add(p);
}

/**
 * An alternative main workspace, shown instead of the plan/3D panes
 * (e.g. layout sheets). Built-in layouts are 'plan', 'split', '3d', 'walk'.
 */
export interface WorkspaceView {
  id: string;
  label: string;
  order?: number;
  /** Shortcut that opens this view (bound globally like command keys). */
  key?: string;
  mount(app: App, el: HTMLElement): void;
  unmount?(app: App): void;
  /**
   * Keys while this view is showing; return true if handled. Plan editing
   * keys and Edit commands never reach the (hidden) plan while it is shown.
   */
  keyDown?(app: App, e: KeyboardEvent): boolean;
  /**
   * A plan tool chosen while this view is active (menus, toolbars, Tool
   * Search). Return true when the view runs its own version of the tool (the
   * layout's dimension, text and CAD tools); the Floor Plan then stays hidden.
   */
  takeTool?(app: App, toolId: string): boolean;
  /** Active Status text while this view is showing (e.g. the hint of its own tool); null for the default. */
  hint?(app: App): string | null;
  // --- Agent C: view tabs (core/ui/views.ts)
  /** The view type of its tab (icon and title). Default: 'layout' for id 'layout', 'materials-list' for 'materials-list', else 'workspace'. */
  kind?: ViewKind;
}
export const workspaceViews = new Registry<WorkspaceView>();
export function registerWorkspaceView(v: WorkspaceView): void {
  workspaceViews.add(v);
}

// --- Agent B: Edit Toolbar / contextual menu actions (see core/edit-tools.ts)
export { registerEditTool, registerEditAction, editTools, editToolsFor, type EditTool, type EditAction } from './edit-tools';

// Re-exported for convenience in feature code.
export type { App, Level, PlacedObject, PlanData, Room, Wall, Opening, DrawingBuilder, Vec2 };
