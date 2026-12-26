# Architecture

HomeCraft is a Rust 2021 application for 64-bit Windows. See the
[build instructions and code map](../README.md) for the main files.

## Window and drawing code

- `src/main.rs` starts the Win32 message loop and provides native dialogs.
  `src/windows.rs` creates the controls and canvases, handles window
  messages and dispatches commands. Menus and toolbars share command IDs
  from `src/types.rs`.
- `src/model.rs` loads and upgrades drawings and manages undo and redo.
  Plans are JSON trees with lengths in inches. Plan X runs right and Y
  runs down. The 3D axes for these coordinates are X and Z, with Y up.
- `src/plan.rs` paints floor plans. `src/scene.rs` builds the geometry
  used by the OpenGL viewport in `src/view3d.rs`. The CPU path tracer
  lives in `src/render.rs`.

## Data ownership

The editor uses C-compatible data layouts and `extern "C"` exports where
Win32 callbacks, plugins and the regression tests require them.
`src/sys.rs` declares the Windows, OpenGL and runtime functions used for
drawing, allocation, formatting and file operations. Most `unsafe` code
handles these interfaces or accesses editor data in `browsers.rs`,
`layout_editor.rs`, `plan.rs` and `walls.rs`.

Shared editor state is bound to the main editor thread (`on_editor_thread()`
and `editor_available()`), and exported entry points reject off-thread calls
without touching editor state. Window, dialog, view, toolbar, theme and
browser procedures (`windows.rs`, `inspector.rs`, `views.rs`, `toolbars.rs`,
`theme.rs`, `browsers.rs`) decode Win32 messages into typed events, read and
write lent Win32 notification and draw records field by field with unaligned
raw accesses, and never hold `PlanRef`, `PlanEdit` or `RefCell` borrows
across Win32 calls, modal dialogs or callbacks. Direct fixed-function OpenGL
calls and display-list ownership stay inside `src/gl.rs` scoped passes,
`src/scene.rs` routes native geometry callbacks through `SceneSink` with an
invariant drawing lifetime, `src/ifc.rs` keeps its writer modules under
`#[forbid(unsafe_code)]`, and `src/estimate.rs` and `src/cad_edit.rs` work
on typed views and live selection checks. Check pointer lifetimes at every
remaining FFI boundary, especially when a callback can replace the current
document.

Each editable JSON node owns its children and strings. Use `PlanRef`
from `src/json.rs` for read-only calculations. Its unsafe constructor
requires the original tree to remain alive and unchanged for the whole
borrow. End the borrow before editing or calling back into the editor.
For writes, use `PlanEdit` with exclusive access to the tree. A child
edit borrows its parent, preventing removal or replacement of the child
while it is in use. Merging takes a snapshot first because the source
can itself be a field of the destination.
Copy library data into a plan before changing it. The library uses one
read-only allocation shared by all its nodes.
`src/files.rs` reads plans and stages file writes in temporary files
before replacing the destination.

Geometry and terrain calculations work on slices and owned buffers.
`DetectedFaces` owns room outlines and edges for wall edits, foundations
and binary plan imports. Its wall and tag pointers identify objects in the
source plan. Check that they still belong to the plan after edits.
The geometry is released when the owner goes out of scope.

When a tie can affect a roof outline, a joint or the order of exported
faces, use `crt_sort` to preserve the Windows sort order on a Rust slice.
Use `crt_search` if the choice among duplicate keys matters. Both helpers
are safe Rust. Only the comparison tests call the Windows sort and search
routines. Schedule builders use `PlanEdit::sort_rows` on a list or keyed
report, or `sort_rows_from` for rows belonging to a single floor.

Each joist bay owns its floor panels, including their corner, edge and
rim data. Support cuts finish before panels are grouped. A shared open
edge joins two panels, while a bearing edge keeps them separate.
Dimension hits keep their anchors until ranking finishes. Ranking moves
rejected hits to the end so the caller can release each anchor once.
Roof framing keeps each plane's range in a shared edge vector. Finish
matching beams before borrowing the slices used to cut the rafters.

Walkthroughs build paths in Rust vectors. The finished route owns its
sample arrays, but its keys still refer to the original plan points.
Keep those points alive until playback ends and call `release_route`
before reusing the route, including after a rejected path.
The opaque `WalkWorld` owns its collision index and borrows its plan and
site. Release it with `free_walk_world` before releasing those inputs.
Each plot projection owns its temporary depth, surface and edge buffers.
The cache keeps eight finished plots. Drawing takes a shared handle so
that replacing a plot leaves active draws intact. Release the cache lock
before calling the renderer or Windows.

DXF records use offsets into owned text. The finished drawing exposes a
read-only `DxfFile` view of its items, vertices, labels and layer tree.
Never free individual fields or resize their backing storage. Pass the
original file pointer to `free_dxf` once after importing the drawing.

Mesh export borrows the active plan for visible layers or owns a copy
for all layers. The export owns its batch buffers, material book and
temporary file. Scene callbacks borrow it only for the duration of the
callback.

Plant meshes are shared while drawing. The cache keeps up to 256 meshes
and 24 MiB of mesh data. Eviction leaves active draws intact.
Each drawing thread caches up to 32 plan picture tiles with a combined
limit of 32 MiB of pixel data. A draw holds a reference until it removes
the bitmap from the Windows device context. HDR import validates one
scanline at a time before embedding the original file.

Keep each typed callback paired with its original context. Use `Option`
for callbacks that may be absent. The Windows media and imaging methods
are typed in `src/sys.rs`. OpenXR and OpenGL extension addresses are
converted to function pointers when the driver is loaded in `src/vr.rs`.
The driver must stay loaded for the lifetime of those functions.

Release terrain through `terrain_free`, which also frees cached contours
and grading profiles. The field dimensions must stay unchanged.

Render workers own their jobs and publish completed preview images under
a lock. Stopping a preview cancels the job and joins its worker before
the editor releases its resources. Check the thread ownership rules in
`src/render.rs` before adding pointers to a render job.

## Offline resources

`build.rs` invokes `tools/resources.rs` to combine the 365 original catalog
items with 1,510 stock items and their credits. The generators in `tools/`
add 1,433 meshes, 162 configurable cabinet presets, 72 plant species,
2,652 materials and 365 trim profiles. They append geometry to a build
copy of the model bank, preserving the original offsets. Plans store
catalog IDs. The build checks IDs, material references and triangle
indices before embedding the catalog.

The second pass uses the public [X18 catalog index](https://rabbitt-youtube-data.fly.dev/catalog-data.json)
dated November 25, 2026. The offline table in `native/x18.tsv` stores one
record per source UUID. Each row contains the ID, type, name and primary
folder. Optional columns hold the scientific name, common name, variety
and alternate folder or name. The app and resource compiler share the parser and
destination mapping in `src/inventory.rs`. Each saved asset uses a stable
`x18-<uuid>` key, independent of search order and duplicate names.
The build verifies every asset against its intended collection. It counts
the other 994 entries separately because they invoke editor operations.
Those operations and original procedural models approximate the public
descriptions. An ID match alone cannot verify visual or functional parity.

The resource builder shares the editor's JSON parser, stores repeated
strings once and compresses the stock meshes individually. The Windows
resource compiler embeds the data, combined model bank, icons and dialogs
in the EXE using `native/resources.rc`. The browser accepts up to 16,384
entries and renders thumbnails on demand into a 256-entry cache.

`src/files.rs` unpacks stock geometry on demand. Each thread caches up to
64 meshes or 1 MiB of mesh data, whichever limit comes first. A reference
keeps a mesh alive while a renderer is using it, even if a nested draw
removes it from the cache.

## Regression tests

`.\build.ps1 -Test` enables the Cargo `regression` feature for the test
targets. MSVC compiles `native/tests.c` and `native/shell_tests.c` into
separate test drivers. They exercise the Rust editor through its C calling
interface. Keep the matching declarations and structure layouts in the
test headers up to date when that interface changes.

The [Windows benchmark](PERFORMANCE.md) measures editing and navigation
on a private desktop with temporary profiles. It checks that the saved
plan and two PNG exports match across runs. To compare builds, pass
multiple release executables with the same catalog to `tools/benchmark.py`.
Use `--outputs` with a new directory to keep one set of files per build.

## Historical design notes

<details>
<summary>Retired TypeScript, three.js and Electron edition</summary>

These notes document the earlier implementation for reference when
working with older drawings. The module paths, extension APIs and npm
commands below apply only to that edition.

## Units and coordinates

- All lengths are **inches** (stored as numbers). Angles in data are radians
  unless a field says degrees. Display/parse lengths only through
  `core/units.ts` (`formatLength`, `parseLength`, `formatArea`), which follow
  the user's unit preference (feet-inches, inches, mm, cm, m).
- Plan: x runs right, y runs **down** the screen.
- 3D world: X = plan x, Z = plan y, Y is up. A plan rotation θ (clockwise on
  screen) is a world rotation of `-θ` about Y.
- Level elevations are absolute heights of each level's finished floor; the
  first non-basement level is at 0.

## Layout of the source

```
src/
  main.ts              bootstraps: creates the store, editor, 3D view and UI shell,
                       imports every feature, calls each feature's init(app)
  core/
    model.ts           PlanData types, PlanStore (undo/redo, previews), migration,
                       normalization, derived rooms/outlines per level, edit helpers
    registry.ts        every extension point (see below)
    drawing.ts         the 2D display list (DrawingBuilder, Prim types)
    app.ts             the App interface handed to feature callbacks
    geometry.ts        2D vector math, wall joins, room detection, polygons
    units.ts           length/area formatting and parsing
    prefs.ts           user preferences (localStorage)
    files.ts           desktop bridge + browser fallbacks for save/open
    render2d.ts        draws a display list to a canvas; hit-testing
    editor2d.ts        PlanEditor: viewport, tools, selection, handles, snapping
    view3d.ts          View3D: scene, orbit/walk cameras, builder pipeline, picking
    build3d.ts         Build3DContext implementation and 3D helpers (world UVs...)
    materials.ts       material + texture-generator resolution and a starter library
    catalog.ts         library objects: entity type, place tool, Library panel, ModelKit
    commands.ts        core File/Edit/View/Help commands, Preferences and Default Settings
    edit-tools*.ts     the Edit Toolbar / contextual-menu registry and built-in edit tools
    ui/                the user interface (docs/UI-REFERENCE.md):
      shell.ts           Ui object + key listener; builds menus, toolbars, side windows
      menu-bar.ts     the 12 menus as data; menu-model.ts resolves them
                         (labels, access keys, hotkeys, icons, states) for menus.ts
                         (HTML menu bar) and native-menu.ts (Electron menu bar)
      hotkeys.ts         default keymap by id and view scope, key parsing and display;
                         key-router.ts is the key router (routeKey) and the
                         classic preset (pref hotkeyPreset 'classic')
      toolbar-layout.ts  toolbar rows per view type and configuration (data);
                         toolbar.ts renders them, toolpalette.ts is the Child Tool
                         Palette, toolsearch.ts Tool Search, icons/ the icon set
      edittoolbar.ts, contextmenu.ts, statusbar.ts, popmenu.ts
      views.ts           view tabs, tiling (views-model.ts, views-3d.ts)
      sidewindows.ts     docked side windows (sidewindows-model.ts); library-browser.ts,
                         project-browser.ts, layers-window.ts, panels.ts (Object Properties)
      spec-dialog.ts     Specification dialogs (spec-panels.ts, spec-merge.ts,
                         spec-preview.ts); defaults-dialog.ts, prefs-dialog.ts,
                         paneled.ts, dialog.ts, fields.ts
      theme.ts/.css      light and dark interface tokens, Appearance/Colors/Edit preferences
  features/
    index.ts           imports the core-owned features, then ./all-features
    all-features.ts    imports ./*/index.ts automatically (import.meta.glob)
    <feature>/index.ts one folder per feature; registers everything it adds
    walls/ openings/ rooms/ levels/   core-owned features (see README)
```

**Load order and overriding.** Core modules register first (including the
core File/Edit/View/Help commands in core/commands.ts), then the core-owned
features (walls, openings, rooms, levels), then every other feature folder in
alphabetical order. A later registration with the same id replaces an earlier
one, so a feature overrides a core default simply by registering the same id
(a `ceilings` 3D builder, a `file.new` command, the `door` tool...), at
module load or in `init()`.

## Rules for feature modules

1. **Stay in your folder.** A feature is `src/features/<name>/` with an
   `index.ts` that performs its registrations at module load. Put CSS in the
   folder and import it from `index.ts`. Do not edit `src/core/*`, `main.ts`,
   `index.html` or another feature's folder unless it is unavoidable; if it is,
   keep the change small and additive.
2. **Extend data with module augmentation**, never by editing `model.ts`:
   ```ts
   declare module '../../core/model' {
     interface PlanData { stairs?: Stair[] }
     interface Wall { typeId?: string }
     interface PlanSettings { roofPitch?: number }
   }
   ```
   Added fields must be optional. Fill defaults in `registerMigration` (runs on
   load) and keep data consistent in `registerNormalizer` (runs after every
   edit, e.g. to drop items whose wall was deleted). Unknown keys survive
   save/load and undo automatically.
3. **Every edit goes through the store**: `store.commit(d => ...)` for one
   undoable step; `beginPreview / preview / endPreview` for drags. Never keep
   references to plan objects across commits (undo replaces them); look them
   up by id. `beginTransaction / commitTransaction / rollbackTransaction`
   group any number of commits into one undo step (or none, on rollback);
   the Specification and defaults dialogs run their fields inside one, so
   setters keep calling `store.commit` as usual. `commit(edit, label?)`,
   `endPreview(label?)` and `commitTransaction(label?)` name the step in the
   Action History (else `store.withLabel`, then the command being run, while
   it runs or until the promise it returns settles, then the active tool, the
   workspace view in front or the selection; Edit Toolbar buttons name their
   steps); `history()` and
   `goToHistory(n)` list and jump; `maxUndos` / `undoEnabled` follow
   Preferences > General.
4. **Draw the plan only through drawers** (`registerDrawer`), emitting
   primitives with a `layer` and, for selectable things, a `ref` and `pick`
   priority. Never paint plan content straight to a canvas: the display list
   is also used for hit-testing, printing, DXF/SVG/PDF export.
5. **Build 3D only through builders** (`registerBuilder3D`). Use
   `ctx.mat(surfaceKey, defaultMaterialId)` for every user-visible surface so
   the material painter works; surface keys are `"<entityId>:<slot>"` (e.g.
   `w12:left`, `w12:right`, `r3:floor`, `o7:body`). Pass a `MeshMeta` with a
   layer and the entity `ref` so 3D clicks select it. Meshes get world-space
   UVs in inches automatically (1 UV unit = 1 inch), so textures tile at real
   size.
6. **Selection and editing** work through `registerEntityType` (exists,
   remove, translate, rotate, copy/paste, handles, custom drag) and
   `registerProps` (property panel sections; several features may add
   sections to the same entity type).
7. **UI entry points**: tools (`registerTool`, grouped by `registerToolGroup`),
   menu commands (`registerCommand`, menu paths like `"File/Export"`), side
   panel tabs (`registerSidePanel`), workspace views (`registerWorkspaceView`),
   default-settings and preferences sections. Dialogs via `app.ui.dialog`.
8. **Everything is undoable and saved in the plan** except user preferences
   (`app.prefs`), and these plan keys, which are saved but kept out of undo:
   `textures`, `layerSets`, `activeLayerSet`, `layers3d` (change them with
   `store.mutateWithoutHistory`; undo/redo leave them as they are). Large
   feature collections (CAD linework, underlays, terrain grids) should do
   the same with `registerHeavyKey('<key>')`.
9. **No new runtime dependencies** without a strong reason. Prefer small
   self-written code (DXF/IFC/PDF writers, solar position...) over packages.
10. **Failures are contained.** Drawers, builders, props, tools, migrations
   and normalizers that throw are logged and skipped (one toast); a
   `store.commit` whose edit throws is rolled back and rethrown. Undo/redo
   are ignored while a drag preview is open, and commands cancel an open
   drag first.

## Extension points (core/registry.ts)

| Register | What it adds |
|---|---|
| `registerFeature({id, init})` | one-time setup with the running `App` |
| `registerEntityType` | a selectable kind of thing (move/rotate/delete/copy/handles) |
| `registerProps` | property-panel sections for an entity type (or `'*'`) |
| `registerTool`, `registerToolGroup` | plan editing tools (optional `rightDrag`, `cancel`, `subMode`; see Tools below) and toolbar groups |
| `registerCommand` | menu items with optional shortcuts |
| `registerLayer` | drawing layers (2D and 3D visibility, layer sets) |
| `registerDrawer` | 2D display-list output for a level |
| `registerSnapPoints` | extra snap targets |
| `registerOverlay` | on-screen plan decorations (not printed), e.g. temporary dimensions; may consume Select-tool clicks |
| `registerBuilder3D` | 3D geometry, lights, walk-through blockers/surfaces |
| `registerFloorHoles` | holes cut in a level's floor (stairwells) |
| `registerPick3D` | handle clicks in the 3D view (material painter...) |
| `registerWallKind` | wall variants (railing, foundation, divider...) |
| `registerOpeningStyle` | door/window/opening styles (2D symbol + 3D model) |
| `registerRoomType` | room types and their defaults |
| `registerCatalogItem` | library objects (furniture, cabinets, fixtures, electrical, plants...) |
| `registerMaterial`, `registerTextureGenerator` | materials and procedural textures |
| `registerEstimator` | materials-list lines for estimating (optional `estimateByLevel`: the same lines tagged with their floor, used for the Materials List's Floor column) |
| `registerSchedule` | door/window/room/... schedules |
| `registerDefaultsSection`, `registerPrefsSection` | settings dialogs (optional `path` places a section in the Default Settings tree or a Preferences panel, see core/ui/settings-trees.ts) |
| `registerSidePanel`, `registerWorkspaceView` | panels and alternative workspaces |
| `registerMigration`, `registerNormalizer` | data defaults and consistency |
| `registerHeavyKey` | keep a large plan collection out of undo snapshots |
| `registerEditTool`, `registerEditAction` | Edit Toolbar buttons and right-click menu entries for a selection (core/edit-tools.ts) |

Notes on some of these:

- **Entity types**: `copy(app, id, selection)` gets the whole selection, so
  an entity carried by another (a door in a copied wall) returns null rather
  than being pasted twice. `followers(app, moving)` names unselected entities
  that move/rotate with a selection (rooms use it so a room's name tag
  follows its walls). `mergedId(app, id)` gives the id of what an entity
  that is gone became part of when walls merged (Auto Merge Collinear
  Walls, `PlanStore.wallMergedInto`): a wall's kept wall, a wall's automatic
  framing member the merged wall's; the editor keeps such a selection, and
  pasted walls that merged, on that.
- **Wall kinds** (`registerWallKind`): flags `boundsRooms`, `hostsOpenings`,
  `snapsObjects`, `exterior` (all default true) and `defaults: {thickness,
  height}` for new walls of the kind. Read them with `wallKindOf(wall)`;
  never compare kind ids (core's `divider` is just a kind with
  hostsOpenings/snapsObjects/exterior false and a 2" thickness).
- **Floor holes** (`registerFloorHoles`) are cut from that level's floor
  and from the ceiling of the level below; rooms typed `open-below` also
  cut the ceiling below them.
- **Tools**: `rightDrag: true` makes a right-button drag a drawing gesture
  for a tool other than Select Objects (pointerDown at the press point once
  the pointer moves more than 6 px, then pointerMove and pointerUp, all
  with button 2 and no contextual menu; a right click, or a right press
  that moves less, stays a right click).
  `cancel(app)` ends the gesture or chain in progress; the editor calls it
  for two mouse buttons, and for a pointercancel or a lost release (a move
  with no button down, a lost pointer capture, the window losing the focus,
  a new press) after a press the tool
  received, and `installHotkeys` on every floor change (after the
  floor has changed), so it must be harmless with nothing in progress. A
  tool without `cancel` gets an Esc `keyDown` from the editor instead (on a
  floor change only while a button is down; an Edit Toolbar click mode then
  returns to Select Objects, and a Select drag is dropped).
  `subMode: true` marks an Edit Toolbar click mode (a mode of the
  selection, kept out of the Esc tool history); an internal tool (no group
  or menu) that an Edit Toolbar entry switches to as it runs gets it
  automatically (`runEditTool`), unless it sets `subMode: false`.
- **Workspace views**: each opens as a view tab; `key` is a global shortcut
  that opens the view (classic hotkey preset only);
  `keyDown(app, e)` sees keys first while the view is showing. Plan editing
  keys and the Edit commands never reach the hidden plan behind a view.
  `takeTool(app, toolId)` lets the view run its own version of a plan tool
  chosen while it is active (the layout maps CAD, text and dimension tools
  onto its page tools) instead of bringing the Floor Plan forward;
  `hint(app)` supplies its Active Status text.

## Core services features can use

- **Editor (`app.editor`, core/editor2d.ts)**: `buildDisplayList(levelId,
  {print?, layerSetId?, zoom?})` (drawers run in order; on screen, while
  Reference Display is on, the reference floor (the level below by
  default) is drawn first as an unselectable faded ghost with `opts.ghost =
  true`; pass the sheet scale in px per inch as `zoom` for layouts, print and
  export so zoom-dependent sizes don't follow the screen),
  `reference` (Reference Display: `{show, levelId}`, set by
  core/ui/plan-commands.ts; F9), `prims` (current screen list; for what a
  plan holds whether displayed or not use `planInventory` in
  core/ui/plan-inventory.ts), `snap(p, opts)`, `screenToPlan` /
  `planToScreen`, `zoom`, `mouse`, `selection` / `setSelection` /
  `onSelectionChange`, `setTool` / `onToolChange`, `requestDraw()`,
  `invalidate()` (drop the cached display list), `fitToPlan()`,
  `setLengthEntry(text)` (the typed-length box), `cameraMarker`, and editing
  operations (`deleteSelection`, `translateSelection`, `rotateSelection`,
  `copySelection` / `paste` / `duplicate` / `cut`, `selectAll`,
  `withFollowers(refs)`, `dragging`, `cancelPending()`), `pickAt(p,
  filter?)` (what a click at p selects, picked as Select Objects picks;
  `filter` limits the candidates, e.g. walls only for a wall tool's click),
  `pickAllAt(p)` (every candidate, best first; Select Next Object cycles
  them), `gestureActive` (true from a left or right press in the plan
  until its release, or until a move with no button down, a lost pointer
  capture or the window losing the focus shows the release was lost, and
  while a two-button cancel waits for every button
  to come up; a middle-button pan does not count) and `escHooks` (asked by
  Esc after a drag is cancelled and before the selection is cleared; return
  true to take the Esc). Switching to any tool other than Select clears the
  selection. Snapping onto a wall lands on whole grid units along it;
  angle-snapped lengths round to the grid. The snap tolerance is the Snap
  Distance. `SnapOptions.preferAngle` (walls) puts Allowed Angles before
  Object Snaps: with `from` set, a wall end or snap point counts only on the
  angle ray, and an on-wall snap lands where the ray crosses the wall's
  centreline. `SnapOptions.joinDistance` joins the end to another wall's end,
  else its centreline, when the pointer is within that distance or the
  other wall's thickness, whichever is larger, even with Object Snaps off
  (never onto `from`, the corner the wall starts at).
  `editor.pressHooks` lets a feature claim a mouse press in the select tool
  before hit-testing (walls use it to drag a corner when the press is on a
  wall near its end, and that wall turns about its far end at Allowed
  Angles; a press on empty space or a room near a corner is a marquee, a
  press never takes the corner of a wall on a locked or hidden layer, though
  such walls move with a corner they share, and the joints between a
  curved wall's facets are not corners); the drag starts only once the mouse moves, a plain click still
  selects.
- **Select tool behaviour**: a click selects within
  the Snap Distance (Preferences > Snap Properties, default 12 screen px):
  objects with `pick > 0` within 4 px (the Snap Distance when smaller) by
  highest `pick`, then the nearest,
  then the last drawn; else the nearest selectable object within the Snap
  Distance; rooms (`pick <= 0`) only as background. Shift+click or
  Ctrl+click adds, Ctrl+click on a selected object removes it; drag on a
  selected/unselected entity moves it (`EntityType.drag` for a single
  selection, else `translate` with a grid-rounded delta from the plan as
  the drag found it, so the way the pointer went does not matter
  (`translateDrag` in core/plan-handles.ts, also Copy/Paste drags); Ctrl
  moves off the grid); handles of a single selection win over hits (a single straight
  wall also shows the Rotate handle); dragging from empty space or a
  `pick <= 0` background (rooms) is a marquee whose mode is the Edit
  preference Marquee Select (Contained by default, Intersected, Center);
  Shift+drag and Ctrl+drag are marquees even when they start on an object:
  Shift adds, Ctrl toggles. Tab (Select Next Object) selects the next of
  `pickAllAt` at the last left or right click; it leaves a group selection alone. A
  right-click selects whatever tool is active (the tool stays) and opens the
  contextual menu (Preferences > Appearance > Contextual Menus). Two mouse
  buttons pressed together (a press or move that carries both) cancel like
  Esc: the drag, marquee or tool gesture ends (the tool's `cancel`), and so
  does the selection when nothing was being dragged (an Edit Toolbar click
  mode, as with Esc, returns to Main Edit Mode with it); the rest of that
  gesture is ignored until every button is up. A pointercancel, or a
  release that never reached the plan (a move with no button down, a lost
  pointer capture, the window losing the focus), ends the
  gesture the same way but never the selection. The middle button is the
  only pan (Space+drag is gone: Space is Select Objects). Keys: Delete; Esc
  cancels, then `escHooks` (Copy/Paste and Multiple Copy return to Main Edit
  Mode), clears the selection, else returns to the previous tool
  (`stepToolHistory`, Shift+Esc forward, once for a held Esc; an Edit
  Toolbar click mode
  (`Tool.subMode`) counts as Select Objects in that history, so Esc never
  brings one back); arrows
  nudge the selection by the Snap Grid Unit, Shift+arrow by the Reference
  Grid (48", 1 m metric), and with nothing selected scroll the plan 12"
  (300 mm); Ctrl+C/X/A and Ctrl+V = Paste mode (`beginPasteMode`: the copy
  follows the pointer, a click places it); Edit > Paste Hold Position
  (Ctrl+Alt+V) and Copy and Paste in Place paste at the original spot
  (Edit > Paste > Duplicate has no key: Ctrl+D is Make
  Parallel/Perpendicular). R / Shift+R rotate only with the classic hotkey
  preset (R moves a 3D camera).
- **Hold keys while drawing** (`holdAngles` in editor2d.ts): Ctrl =
  unrestricted, meaning no angle, grid or object snaps (walls still join
  through `joinDistance`); Shift = 45°/90° only; S held suspends Object
  Snaps (wall ends, snap points, on-wall snaps; angles and grid stay)
  whenever it is down: hovering before a click, between the clicks of
  continuous drawing and during a drag. Shift, Ctrl, Alt and S apply at
  once, without moving the mouse (the editor repeats the last move).
  Snapping maps a caller's `free: e.shift` onto this, so every tool follows
  the same rules. New tools may pass `angleStep` in `SnapOptions`. Manual Dimension
  and Draw Line accept click-and-drag (release sets the end) as well as a
  click per point. For straight walls
  (walls/chain.ts): a drag draws one wall; a plain click selects a wall
  (Shift adds, Ctrl toggles; the curved wall tools do the same) and a
  double-click on a wall opens its Specification dialog; right-drag,
  Alt+drag or Alt+click draws continuously until Esc, a double-click, a
  click on the last corner, two mouse buttons, another tool or floor, or a
  wall that closes a room (Stop When Connected: pref
  `stopWhenConnected`, default true). With a wall tool, a press away from
  walls while something is selected only clears the selection. The
  straight and curved wall tools do this through `deselectOnly` in walls/chain.ts. With any other drawing
  tool (no `rightDrag`), the editor does it for an object selected by a
  right-click, on the first left press only: a press away from every object
  (rooms are background) only clears it, and a double-click that press is
  part of is ignored; a press on an object clears it and goes to the tool.
- **Hit-testing (core/render2d.ts)**: `rankHits(prims, p, tol, zoom,
  near?)` lists every entity at p, best first, one primitive each:
  selectable ones (`pick > 0`) within `tol` by highest `pick`, then the
  nearest, then the last drawn; then selectable ones within `near` by
  distance; then backgrounds (`pick <= 0`) within `tol`. `hitTest(prims, p,
  tol, zoom, near?)` returns the first. `primDistance(prim, p, zoom)` is the
  plan distance from p to what a primitive draws (0 inside a closed shape),
  and `primHit` compares it with the tolerance.
- **Tools in 3D views**: `app.setTool` brings the Floor Plan tab forward for
  plan tools; Select Objects, the Material Painter and tools with
  `views: ['3d']` stay in a 3D tab.
- **3D view (`app.view3d`, core/view3d.ts)**: `scene`, `renderer`, `camera`
  (active), `orbit`, `sun`, `hemi`, `ground`, `root` (the built house),
  `frameHooks`, `renderOverride`, `onPick`, `setOrthographic({position,
  target, height})` / `setPerspective()`, `captureImage(w, h)`,
  `requestRebuild()`, `ensureBuilt()` (make `root`, `bounds`, `blockers`...
  current now, even while the 3D pane is hidden: call it before exporting
  or rendering `scene` elsewhere; `buildScene(app)` in core/build3d.ts
  builds a private copy), `acceptRevision(rev)` (keep the build after a
  geometry-free change such as a layer toggle), `applyVisibility()`,
  `interiorLights`, `showLevelsAbove`, `frameHouse()` (fits the pane's
  aspect), `updateHighlight()` (selected entities are outlined in 3D).
  Builders that throw are skipped (console error + one toast); frame hooks,
  `renderOverride`, `onRebuild` hooks and walk surfaces that throw are logged
  and the loop keeps running. Registering builders, catalog items, wall
  kinds, opening styles, room types or floor holes after start-up rebuilds
  the model. The `ceilings` layer is hidden in the orbit view and shown
  while walking; the ground is hidden in the orbit view while the current
  level is below grade. The ground uses `plan.materials['ground']` (default
  `ground-grass`).
  **Drawing on demand**: a frame renders only when the camera, sun, lights,
  ground, background, exposure or scene changed, after `requestRender()`,
  briefly after user input, while walking, in VR or while ray tracing
  (plus a slow safety refresh). Frame hooks still run every frame; a hook
  that animates something else calls `requestRender()` or holds
  `keepRendering(reason, true)`. The sun's shadow map updates only when the
  model, sun or visibility change (`requestRender({ shadows: true })`).
  **Rebuilds**: edits to keys in `PLAN_KEYS_2D` (dimensions, annotations,
  CAD, layout, layer sets, saved cameras...; `store.changedKeysSince`) keep
  the build; dragging library objects moves their models; other drags
  rebuild at most every 150 ms. Library object models are shared per
  (item, size, options, painted slots) and their parts merged per material
  (an item whose `model` reads the object's x/y/rotation/level is built per
  object; `CatalogItem.cacheModel: false` opts out). The model is not built
  while no 3D view shows.
  **Navigation** (`view3d.nav`, core/view3d-nav.ts): per-tab mouse and
  keyboard modes, Move/Orbit/Tilt Camera commands, Full Camera wall bumping
  and stair climbing, `raycast(x, y)`, `cameraFloorAt(p, levelId)`. Tools
  with `place3d` (default: place-object and the doors, windows and cabinets
  groups) work in camera views: a click goes to the tool at the plan point
  where the pointer ray hits a wall face or floor.
- **Layers of objects (core/plan-layers.ts)**: `plan.userLayers` become
  registered layers (group "User Defined"); `plan.objectLayers["type:id"]`
  puts an entity's prims and meshes on another layer (Specification >
  Layer, Layer Painter).
- **Walk-through**: stands on the highest `WalkSurface` at most 14" above the
  feet (step up), otherwise falls to the next lower one (or the ground at
  `gradeOf(settings)` from core/shared.ts, default 0); `Blocker`s block when
  their [y0, y1] overlaps [feet + 14, feet + eye height]; the eye height is
  the plan's Camera Defaults (`eyeHeightOf`, default 60"); player radius 10". The
  plan follows the walker's level and shows a camera marker. If the browser
  refuses pointer lock, walking still works: keys move, left-drag looks.
- **Build helpers (core/build3d.ts)**: `prismSides(poly, y0, y1,
  sideMaterial(edgeIndex, outwardNormal), top, bottom, surfaces?)` (a mesh
  with one material group per material + surface key; `y1` may be a
  function of the plan point for sloped tops; with `surfaces.sideSurface`
  etc. it sets `userData.surfaces[group]`), `prismGeometry`,
  `applyWorldUVs` (applied automatically by `ctx.add` unless the meta or
  the mesh's own userData has `keepUVs`). `ctx.add` keeps values a mesh
  already has in userData (e.g. `surface`) unless the meta sets them.
- **Material painter keys**: resolve a 3D hit's surface with
  `userData.surfaces?.[hit.face.materialIndex] ?? userData.surface`. Walls
  key their faces `w12:left` / `w12:right`; doors and windows
  `o7:trim|frame|glass|leaf|hardware`; library objects `<objectId>:<slot>`;
  rooms `<roomId>:floor|ceiling`. For an untagged (`auto:`) room, create a
  tag first with `ensureRoomTag()` inside the commit and use the tag id, or
  the override is lost when the walls move. Overrides follow walls when
  they are split (`copyMaterialOverrides`), pasted or copied to a new floor.
  A wall side that looks into several rooms is painted per room with a
  section key `w12:left@<roomId>` (`@outside` for no room; rooms/faces.ts
  `roomFaceKey`, `paintedFace`), kept by the room's tag and drawn over the
  face by the materials feature; the Material Painter's Component, Object
  and Room modes and a room's Walls material paint only the clicked room's
  part of such a side.
- **Walls (features/walls)**: a wall stays whole where another
  wall's end meets its middle (a T-junction): `addWall` / `addWallPieces`
  (model.ts) leave a wall whole where a new wall starts or ends on its
  middle, and the new wall whole where other walls end on its middle, and
  so do a dragged wall end (`jointDrag`) and Fix Wall Connections; only
  where a new wall crosses another (an X) are both split. They never
  duplicate a stretch that an existing collinear wall covers, except a Room
  Divider, which gives way to a new wall of another kind drawn along it;
  exact duplicates are removed by normalization; a raked top (`heightB`)
  slopes on from piece to piece. Older plans keep their walls split at the
  T's, which every feature handles too. Core geometry treats a wall end on
  another wall's middle as a T-junction node (rooms, joins), and walls
  T-joined to a moved wall follow it (also back to where a drag started):
  their doors and windows stay put, and
  `registerWallEndSlideHook((d, wallId, shift))` tells features how far
  a stem's end a slid along its line (wall material regions and `wpt`
  dimension points add `shift`). Auto Merge Collinear Walls (General
  Wall Defaults; `settings.autoMergeCollinearWalls`, on unless false,
  `autoMergeOn`): collinear walls of identical specifications that an edit
  joins end to end become one wall. An edit asks for it at the joints it
  makes, `requestWallMerge(d, levelId, p, walls?)` (per plan object, inside
  a commit or drag preview; `walls`: those it drew or moved there, one of
  the pair must be one of them, so a wall drawn to a break leaves it): new
  walls (`addWallPieces` at the new pieces' ends, never where the new wall
  crosses another; `{ merge: false }` for imported, generated and pasted
  walls), the joint a wall end is dragged to (`jointDrag`, also back where
  it started: dragging the end away and back removes a break),
  `moveWallEnd`, Fix Wall Connections, the walls feature's moved,
  turned and pasted walls (at their ends where a collinear wall that stayed
  ends: walls moved together keep the breaks between them) and a floor
  derived from the one below (levels). At the end of each normalization
  pass, after the feature normalizers (they fill specification fields the
  comparison reads, a new wall's Wall Type), the store merges at the
  requested joints (`mergeCollinearWalls` with a `joint` filter), runs the
  normalizers again over the merged walls, and forgets the requests; so a
  draw that merged is one undo step. Nothing else merges: a break made by
  Add Break, Break Wall or a crossing, an imported plan and a plan loaded
  from a file (older plans keep their walls split at T's) stay as they are.
  `mergeCollinearWalls` keeps the first wall (the one whose end b is the
  joint) and adds its length to the second's opening offsets, merges raked
  pieces only where the top slopes on, and never merges where walls meet
  from both sides or another wall runs through. Walls meeting head to head
  or tail to tail (drawn toward or away from each other) merge too: the
  other wall of the pair is compared as it will run and turned around first
  (`reverseWall`: its ends, tops, layers, painted sides and doors and
  windows, hinge and swing kept; `registerWallReverseHook((d, w, L))` for
  what features keep by a wall's direction: wall types' `extSide`, wall
  material regions, dimension points `wpt`, `wend` and `open`, corner trims,
  mulled units' components), so nothing moves. `PlanStore.wallMergedInto`
  names the wall a dropped one became part of in the change just reported
  (the drawing tools and the selection follow it). "Identical
  specifications" is every wall field but id, ends and tops, plus its
  painted faces (`materials`) and layer (`layer`), as
  `registerWallMergeSpec((w, spec))` leaves it: wall types drop the layer
  orientation worked out for where a wall is (`extSide`; only a Reverse
  Layers chosen against it counts, and the merged wall is oriented again)
  and the type, thickness and how the type was chosen (`typeAuto`), rooms
  drop the painted sections of one room's part of a side (`left@<room>`),
  IFC the GlobalId a wall was imported with (`ifcGuid`) and walls its Lock
  Start / Center / End (`lock`), neither of which specifies the wall,
  and generated foundation walls never merge (return false: the foundation
  rebuild, which works per stretch, makes each straight run through a T
  one wall itself, and a run it rebuilds keeps the id, and so the paint, of
  the generated wall along it; `notifyWallEndSlide` tells the end slide
  hooks when its end a moved), and `registerWallMergeCheck((d, kept,
  other, turned))` keeps apart a pair whose specifications match, for what
  only the pair can tell (`turned`: the one to be turned around, whose left
  is then the merged wall's right): wall types want one Wall Type (both typed by position,
  or the same type and thickness however chosen; the merged wall keeps the
  more definite choice: by hand, a tool's default, by position), and rooms
  want each room's part of the merged side to show what it showed on each
  wall (its section's paint, else the side's; a section of a room only one
  of them faces is that wall's own). `splitWall` (Add Break, Break Wall, a wall
  drawn across another) cuts a raked top at the split and tells
  `registerWallSplitHook` listeners the pieces (`{id, s0, s1}` along the
  old wall). Features that keep wall ids and distances along walls re-home
  them in the split, merge and end slide hooks; `registerWallMergeHook((d,
  {kept, dropped, droppedId, shift}))` runs with the dropped wall gone
  (`dropped` as it was; its painted faces no hook moved are dropped after
  the hooks): wall material regions (merge: on the kept wall, `shift`
  further along; a full region stops where its own wall ended; split, end
  slide), dimension points and wall labels (annotations/data.ts: a point
  on the old joint goes on the end of a wall teeing in there; split),
  stored framing (`wall:<id>` owners; split: by the member's middle),
  roof planes (`clipWalls`, `returnOf`; an automatic plane the rebuild only
  renamed keeps its id, roofs/generate.ts, so its paint and retained
  framing stay), corner trims (moldings/corner-trim.ts: one at the old joint
  follows the wall teeing in on its side; split: the far end's to the last
  piece) and painted sections (rooms/index.ts). Openings and painted faces
  are core's; electrical devices find their wall again by position (their
  normalizer). Wall material regions (walls/regions.ts) are cut
  where walls tee in on their side (`faceTees`, `regionQuadsIn`); a full
  one fills its face from end to end, whatever length the wall takes, or
  stops at T's (`from`/`to`: the wall end teeing in there, so the stop goes
  where the T goes; a click fills the surface between the T's on that
  side), so it never grows over a wall it becomes part of. `wallHooks.topProfile` (raise or clip a wall's top along a
  profile, e.g. gable walls under roof planes) and `wallHooks.faceMaterial`
  (default face materials, e.g. siding outside) extend the default builder;
  `jointDrag(app, from, ownerId?)` (the optional owner is the wall whose end
  is dragged), `lengthDimension`, `wallPieces` are exported.
  Drawing: every straight wall tool runs `wallChain` (walls/chain.ts; the
  Foundation Wall and Deck Railing of features/foundations use it too).
  `wallSnapOptions(e, from, thickness)` (walls/common.ts) gives the snap
  options for drawing or dragging walls (the hold keys, `preferAngle`, and
  `joinDistance` = the wall's thickness); `toolWallType` gives the Wall
  Type of a tool's walls, so walls drawn by the Exterior and Interior tools
  at their default thickness keep `typeAuto: 'exterior'` or `'interior'`.
  A typed length or Enter Coordinates draws a wall down to 1" at any zoom
  (a click needs half the thickness and 4 screen px), and a wall drawn
  where walls already run changes nothing (`coveredAlong`; continuous
  drawing still goes on from its end).
  Editing (anchors.ts `segmentMoves`,
  `followTurnedWalls`, `TurnedCorners`): walls joined end to end to a moved,
  nudged or turned wall extend or contract along their own lines. A joined
  wall within 5° of the moved wall's line follows it like a collinear one,
  and when a corner cannot slide along a wall within about 15° of in line,
  that wall follows the moved wall instead of stopping the move. A wall
  moved on its own while joined at an angle to walls that stay moves only
  across itself. The selected pieces of a wall split where others tee into
  it (older plans) move as a single wall (`wallRun`): the walls
  teeing in where they meet slide along their own lines, as they follow a
  whole wall. The doors, windows and wall material regions of a moved wall
  move with its line (a wall held at both ends by the walls it meets cannot
  move along itself, and neither can its openings); those of the walls that
  stretch stay put (a full region goes on filling to its wall's ends and T's).
  Turning walls (`rotate`: the group rotate handle, Make
  Parallel/Perpendicular, Transform) keeps their corners after every turn
  (a wall teeing into one turned with it slides along its new line, so a
  whole floor turns as one), so a drag's preview matches its drop (the
  plan is indexed once per edit, so turning a whole floor stays linear in
  its walls). Handles: the Move
  handle (or a drag on the wall) moves a wall across itself in snap-grid
  steps, sticking at its original position within the Snap Distance while
  Object Snaps are on; Ctrl moves it freely, Alt in any direction at
  Allowed Angles. A selected straight wall has a Rotate handle (beside its
  middle, moved clear of its temporary dimensions, which take a press
  first) that snaps the wall's direction to Allowed Angles while Angle
  Snaps are on (Shift 45°/90°; Ctrl or Angle Snaps off turn it freely). End
  handles turn the wall about its far end at Allowed Angles, snap back to a
  connected corner when dragged less than the wall's thickness, and never
  collapse a wall; at a T only the end of the wall teeing in moves: the
  wall it meets stays straight, whole or split there (the joint slides
  along it, between the T's next to it; two walls teeing into it from both
  sides in a straight line hold the joint, as at the four-way joint of
  those walls split there), and a curved wall has end handles only at its
  two ends.
- **Openings (features/openings)**: `freeOffset(wall, openings, width,
  want, exceptId?, span?)` (nearest spot that doesn't overlap other
  openings; placement, dragging, pasting and resizing all use it). A door or
  window keeps to the stretch of its wall between the T-junctions around it
  (openings/tees.ts: `wallTees`, `openingSpan`; pass the span to
  `freeOffset` and to core `clampOpening(w, o, span)`), with the end margins
  of a piece of a wall split there, so whole and split walls give the same
  result; a wall ending on an opening pushes it off the T (core normalize).
  `registerPlacementTool(spec)`
  (a door/window tool: swing toward the clicked side, press-and-drag
  hinge, doorway fill), `placementHooks` (the door-window-library supplies
  the type defaults: `plan`, `openDefaults`, `title`; Door and Window
  Defaults live in `settings.openingDefaults` by type, and options an
  opening hasn't set follow them dynamically), `roughOpening(o)`
  (openings/rough.ts: the Rough Opening and Framing panels' clearances,
  header size, trimmers and kings, read by wall framing). Bay, box and bow
  windows are one opening whose sections and component windows come from
  `bayComponents` (door-window-library/bays.ts); with Show Component Labels
  their components are labelled and scheduled as `<opening id>#<section>`.
  `startPlacingOpening(app, styleId, {type?})` (place a library style with
  the internal `place-opening` tool, so the Build > Door / Window tools
  keep their own type; a non-default style's
  `defaults` size is used), `openingKit`, `styleOf`.
- **Room structure and ceilings (features/ceilings)**: Room Specification >
  Structure data on the room tag — `ceiling` (type, height, `finish`...),
  `structure` {`floorOffset`, `floorFinish`} for sunken / step-up rooms, and
  `roofOver` (Roof Over This Room, read by the automatic roof). The core
  'floors' and 'objects' builders are wrapped in init so a room's floor,
  walk surface and the objects in it follow its floor offset
  (`floorOffsetAt`). `ceilingHeightAt(app, levelId, p)` is the ceiling over a
  point (sloped ceilings, ceiling planes and the roof's underside included).
  A ceiling never rises into the floor structure of rooms above it
  (`ceilingLimit`): edits stop there with a toast, and an older higher
  ceiling is held under it (stepped where the floor above ends).
  Floors above stay at their original height.
  A vaulted or cathedral room raises its walls only along its own span of
  each (`room.edges`); a new ceiling height moves the room's walls, a wall
  running past several rooms to the highest ceiling along it. A raked wall
  is never lowered: its low end comes up until it reaches the ceiling along
  the room.
  `PlanData.ceilingPlanes` holds ceiling planes. Structure/Columns
  and Structure/Soffits objects with `props.fitCeiling` (Floor to Ceiling /
  Place Under Ceiling) are kept fitted to that ceiling by a structure
  normalizer; `props.fitted` is the size last fitted, and editing the height
  or elevation by hand turns the fit off.
- **Plan geometry (`app.store`)**: `rooms(levelId)`, `outlines(levelId)`,
  `footprints(levelId)` (outer outlines of the building's walls, for roofs,
  foundations, exterior dimensions), `exteriorWalls(levelId)` (walls with
  an exterior stretch). A wall stays whole where another wall's end
  meets its middle (a T), so one wall can face several rooms and be
  exterior along part of its length only; work per stretch, not per wall
  midpoint (wall types do: wall-types/logic.ts `wallPosition` with the
  `levelRooms` stretches; dimensions do: annotations/anchors.ts
  `WallIndex.hostsAt` and `tees`, `teeGaps`, `teeCorner`, where a T on a
  whole wall's face ends a run and its corner is the end of the wall
  teeing in): `wallStretches(levelId)` (per wall id, its stretches between
  its ends and its T points, `{index, s0, s1, a, b, left, right}` with the
  Room on each side, null = outside; the same faces as `rooms`),
  `exteriorStretches(levelId)` (those with the outside on one side, and
  `outside: 'left' | 'right'`), `teeStems(levelId)` (per host wall id, the
  walls ending on its middle: `{s, p, side, stemId, stemEnd, half}`), and
  each room's `edges[i]` (`{wallId, s0, s1, side}`: the part of the wall
  that edge `center[i] -> center[i + 1]` runs along and the face toward
  the room). `s` is measured along the wall from its end a; left is the
  perp of a->b, as in `WallOutline`. All are cached until the next change.
  features/rooms/faces.ts gives each side's faces per stretch (`faceSpans`:
  the room it looks into and where its face runs, cut back where a stem's
  faces meet it, as a host split there ends, slanted stems too) and a
  raked wall's top along it (`wallTopAt`); estimating, schedules, room
  areas and the painter read rooms through them.
- **Materials (core/materials.ts)**: `getMaterial(id)` (cached; unknown ids
  fall back to `default`), `invalidateMaterials()`, `onMaterialsChanged`.
  Starter ids: `default`, `paint-white`, `paint-ceiling`, `trim-white`,
  `window-frame-white`, `door-wood`, `metal-brushed`, `glass-clear`,
  `floor-oak`, `concrete`, `ground-grass`, `floor-structure`; texture
  generators `wood-planks` and `noise`. `MaterialDef.offset` / `angle`
  place a texture (Offset and Angle: the texture origin sits at
  the X/Y Position in inches, Y up on the surface, and the texture turns
  counterclockwise). The Materials feature adds an optional
  `MaterialDef.pattern` by module augmentation (material pattern
  for Vector Views; `materialPattern(def)` in
  features/materials/material-pattern.ts derives one from the texture when
  a material has none, and `patternTile()` draws it as a repeating
  texture). Plan materials
  (`plan.customMaterials`: custom, imported, blended, and the plan's own
  definitions of library ids) are registered only while their plan is
  open (`materialDefs.remove` drops them, restoring a library definition);
  User Catalog materials (`user:` ids) live in the user's profile and are
  copied into a plan that paints with them; the Library Browser's
  contextual menu opens (Define Material) or deletes them through
  `itemActions` in core/ui/library-sources.ts.
- **Library (core/catalog.ts)**: `startPlacing(app, itemId)`,
  `placement(app, item, p, rotation)` (wall snapping/mounting rules),
  `boxSymbol`, `drawObjectSymbol`, `itemThumbnail`, `lumensToIntensity`.
- **UI (`app.ui`)**: dialogs (`dialog`, `confirm`, `prompt`, `toast`),
  `renderFields` (same widgets as the properties panel, core/ui/fields.ts),
  `refreshPanels`, `showPanel`, `setHint`, `rebuildChrome` (automatic when
  commands, tools, tool groups or workspace views are registered after
  start-up).
- **Menus** (core/ui/menu-bar.ts): File, Edit, Build, Terrain,
  CAD, Tools, 3D, View, Window, Library, Help, laid out as data by
  id. A command or tool the table does not name is still shown: its old
  `menu` path is mapped onto the current menus (`fallbackPath`), so features
  keep using paths like `"Build/Roof"`. Items show their toolbar icon
  (Preferences > Appearance > Show icons in menus), the default hotkey from
  hotkeys.ts, and greyed placeholders for unavailable items. The same
  resolved tree drives the HTML menu bar and, on the desktop, the native
  Electron menu (greyed while a modal dialog is open; File > Open Recent
  Documents lists recent plans). On macOS the native menu shows only
  accelerators with Cmd or Alt (macOS would take plain keys from the
  page). Command `key` strings like `"Ctrl+Shift+E"`, `"F5"`, `"PageUp"`,
  and alternatives separated by `/` are bound globally after the default
  keymap, unless the key is already assigned to another command (see
  Hotkeys below).
- **Toolbars** (core/ui/toolbar-layout.ts): two rows per view type (plan;
  3D for every camera, overview, elevation, walk-through and ray-trace tab;
  layout; Materials List) and Toolbar Configuration (Default, Terrain,
  Extended). Parent buttons hold a family of child tools: in Child Tool
  Palette mode (the default) a click shows the family in the Child Tool
  Palette side window (docked left; View > Tool Palette), in Drop Down mode
  an arrow or click-and-hold opens a list (Preferences > Appearance >
  Toolbars). Double-click a parent or child for the family's defaults.
  Toolbars move by their grab bar; Button Size is a preference. Tools whose
  group is in no family appear in the Extended configuration. Tool Search
  shows command labels and menu paths. Select Current Tab lists the open
  views.
- **Edit Toolbar and contextual menus** (core/edit-tools.ts):
  `registerEditTool` / `registerEditAction` add buttons for a selection;
  the right-click menu on an object lists the same entries under Cut /
  Copy / Paste. Tab, side-window and browser menus use the same
  contextual menu (`popMenu`).
- **Status bar** (core/ui/statusbar.ts): Active Status (hover help, else the
  tool's hint; the Select tool's hint is the selection's type or "N objects
  selected"; 3D, layout and Materials List tabs show their own text), Floor
  or Layout Page, Object Layer, optional Drawing Group, Coordinates (plan
  only), View Window Size, Render Status. Right-click picks the fields.
- **Plan overlays**: the Floating Axes Indicator (lower left, X red, Y
  green) and optional fixed axes / origin crosshair (View > Coordinate
  System Indicator) are drawn on screen only, never printed.
- **View tabs and side windows (core/ui/views.ts,
  sidewindows.ts)**: `app.views` opens views as tabs — `open(kind, {camId?,
  workspace?})` with kind `plan | camera | overview | elevation | walk |
  raytrace | layout | materials-list`, `activate`, `close`, `list()`,
  `active`, `tile('v'|'h')`, `untile()`, `swap()`, `next()`, `prev()`,
  `closeAll(only3d?)`, `onChange`. There is one 3D renderer; a 3D tab is a
  view description (overview, saved camera, section, walk-through, ray
  trace) replayed through the cameras feature when the tab becomes live, so
  camera views opened by features get their own tab automatically.
  `app.layout` / `setLayout` still work: 'plan', '3d', 'split' (plan and 3D
  tiled), 'walk' and workspace ids map onto tabs. Every registered side
  panel is a dockable side window (`dock`, `defaultVisible`, `title` on
  `registerSidePanel`); `app.ui.sideWindows.show/hide/toggle/isOpen/
  isVisible` (toggle brings a window hidden behind another tab to the
  front; only a visible one closes), and `app.ui.showPanel(id)` opens one
  ('library', 'openings-library' and 'materials' open the Library Browser,
  'cameras' the Project Browser). `showPanel('properties')` is ignored:
  Object Properties is an optional side window the user opens from the
  View menu; objects are edited in Specification dialogs. Each 3D tool
  opens a new, numbered tab; saved views reuse theirs.
- **Files (`app.files`, core/files.ts)**: `save(name, data, filters)` and
  `open(filters, binary)` use native dialogs in Electron (`file:save` /
  `file:open` IPC, binary-safe) and download links / file inputs in the
  browser.
- **Documents (`app`)**: `loadPlan(data, {path?, name?, confirm?})` replaces
  the plan as a new document (asks "Save changes to <plan>?" with
  Save / Don't Save / Cancel, resets the file path, selection and history,
  fits the views); templates and importers use it instead of `store.load`.
  `dirty`, `filePath`. Start-up opens a new plan from the default template
  (or a plan named on the command line), then offers Auto Save files left
  by a crash (core/ui/autosave.ts: one entry per document, written every N
  minutes and on blur; desktop files under userData/Archives/AutoSave,
  browser localStorage). Desktop saves are atomic and copy the replaced
  file into the plan's Archive folder (Auto Archive Files); a second launch
  hands its .house file to the running window (electron/main.cjs).
- **Prefs (`app.prefs`, core/prefs.ts)**: localStorage
  `house-designer:prefs`; setting `units`/`fraction` switches
  core/units.ts. Feature preferences may use their own keys.
- **Units of a plan (features/templates)**: every plan is U.S. Units or
  Metric (`PlanData.units`, set by its template, fixed) and shows lengths
  per `settings.unitDisplay` (Default Settings > Dimension > Primary
  Format). The templates feature mirrors the open plan's display into the
  `units`/`fraction` preferences (and `setMetricDecimals`), so read lengths
  through core/units.ts as before; `newPlanUnits` and the default template
  per system are the New Plans preferences.
- **Specification dialogs (core/ui/spec-dialog.ts)**: `openSpecDialog(app,
  refs)` is Open Object (`edit.openObject`, Ctrl+E, double-click in plan or
  3D, Enter on a selection). A type's own `open()` still runs; one that only
  shows the Properties panel gets the generated "<Object> Specification"
  dialog: `registerProps` sections grouped into panels
  (core/ui/spec-panels.ts; a section may name its `panel`), a live 3D
  preview, OK = one undo step, Cancel = rolled back. `openDefaults(filter?)`
  and `openDefaultsSection(id)` (core/ui/defaults-dialog.ts) and
  `openPreferences(panel?)` (core/ui/prefs-dialog.ts) open the Default
  Settings tree and the Preferences panels.
- Core command ids (registered when core/commands.ts loads, before any
  feature): `file.new|open|save|saveAs|sample`,
  `edit.undo|redo|cut|copy|paste|duplicate|delete|selectAll|prefs|defaults`,
  `view.plan|split|3d|walk|fit|grid|levelsAbove|frame3d`, `help.keys|about`;
  `levels.addAbove|addBelow|delete|settings|up|down`;
  `openings.flipHinge|flipSwing`. The UI adds (core/ui/shell-commands.ts
  and friends) `edit.pasteHold|copyPasteInPlace|openObject`, `help.launch`
  (F1), `view.toolPalette`, `view.axesFloating|axesFixed|axesOrigin`,
  `window.*` (tabs, tiling, side windows) and the zoom/pan window tools.
- **Dark mode**: core/ui/theme.css defines the chrome tokens (`--chrome`,
  `--chrome-raised`, `--chrome-border`, `--text`, `--text-muted`, `--hover`,
  `--accent`, `--field-bg`, `--hud-bg`/`--hud-text` for on-view readouts,
  `--note-bg`/`--note-fg` for notes...) for light and dark; Preferences >
  Colors > Interface Colors chooses System / Force Light / Force Dark.
  Feature CSS should use these tokens, never `var(--text)` as a background
  or hard-coded light colours. The plan and 3D view keep their View Colors.

## Conventions shared by all features

- **Menus**: top level (File, Edit, Build, Terrain, CAD, Tools, 3D,
  View, Window, Library, Help). Place new items in
  core/ui/menu-bar.ts by id; a `menu` path on the command is the
  fallback (old names such as Openings, Interior, Site and Annotate are
  mapped onto the current menus).
- **Toolbar groups** (order): select 0, walls 10, doors 20, windows 25,
  stairs 30, roof 35, foundation 40, structure 45, cabinets 50,
  electrical 60, plumbing 65, materials 70, dimensions 80, text 85, cad 87,
  site 90, cameras 95.
- **Hotkeys**: the default keymap (`DEFAULT_KEYMAP` in core/ui/hotkeys.ts,
  docs/UI-REFERENCE.md §5) owns the keys, by command, tool or Edit Toolbar id:
  Space Select Objects, Shift+Q Straight Exterior Wall, W Draw Line, Ctrl+D
  Make Parallel/Perpendicular, 3 Add Break, F6 Fill Window, the camera
  letters in 3D views... `KEY_SCOPES` limits ids to the plan, 3D views,
  layouts or 'model' (plan and 3D); tools work in the views their `views`
  allow, Edit Toolbar ids for a selection they apply to. Several ids on one
  key are alternatives: the first that applies in the active view runs
  (Shift+M: Down One Floor in plan, Page Down in a layout). The one key
  router is `routeKey` (core/ui/key-router.ts): workspace view
  `keyDown`, the plan tool's `keyDown` (Floor Plan active only), the hold-key
  gate (no letter, digit, Delete, Tab, Enter, Ctrl or Alt hotkey runs while
  `editor.gestureActive`), the keymap, then the plan editing keys. A
  command's own `key` and a feature's key never take a reserved key.
  Tools' own single-letter `key`s apply only with
  the classic preset (pref `hotkeyPreset`), in the plan, and only when
  they are not reserved there. Every floor change, from a key or not, calls
  the active tool's `cancel` (`installHotkeys` listens to
  `App.onLevelChange`), so no drawing goes on across floors.
- **Library categories** (top level of `CatalogItem.category`): Furniture,
  Decor, Appliances, Plumbing, Cabinets, Lighting, Electrical, Mechanical,
  Fireplaces, Structure, Plants, Outdoor, Shapes.
- **Material ids**: use the canonical ids in docs/MATERIAL-IDS.md so the
  Materials feature can supply textured versions.
- **Shared data** owned by one feature and read by others is declared in
  core/shared.ts (wall types, roof planes, saved cameras, grade).
- **Room behaviour**: read it with `roomKind(room)` (interior, exterior,
  garage, porch, slab, attic, open-below), never by comparing type ids.
  Room types are plan data (Room Types dialog, `plan.roomTypeEdits`); the
  rooms feature keeps the `roomTypes` registry in step with the plan, so
  labels and kinds follow renamed, copied and re-functioned types.
- **Decks and porches** (features/decks): Deck Railing is the
  `deck-railing` wall kind (bounds rooms, never exterior); a room it
  encloses becomes a Deck room. Deck rooms and first-floor Porch rooms get
  their floor platform (planking and framing, or a porch slab) from the
  decks feature (`platformsOn(store, levelId)`), cut out of the level's
  floor as a floor hole; foundations leave them out, the automatic roof
  covers porches but not decks.

## Layers (ids)

Core: `walls`, `walls-ghost`, `doors`, `windows`, `rooms`, `room-labels`,
`objects`, `floors`, `ceilings`, `ground`. Features add their own (e.g.
`roof`, `stairs`, `cabinets`, `electrical`, `plumbing`, `hvac`,
`dimensions`, `text`, `framing`, `terrain`, `site`, `plants`, `cad`).

## Testing

- `npm run typecheck` — TypeScript, strict.
- `npm test` — Vitest unit tests (`*.test.ts` next to the code). Test pure
  logic (geometry, generators, writers, parsers) without a DOM. Test
  helpers: `core/ui/ui-test-env.ts` (`loadAllRegistries`),
  `core/editor-test-env.ts` (`createTestEditor`), and
  `core/tee-fixtures.ts`: plans split at their T-junctions as older plans
  have them (`addSplitWall` adds walls the way `addWall` did before walls
  stayed whole at T's) and the same plans with those walls whole (merged,
  `wholeForm`, or drawn fresh with today's `addWall`,
  `drawnForm`; `bothForms(builder, { drawn })`, `fixtureApp`; `bothForms`
  checks the split form has no T left and the whole form has some, and
  draws the whole form of `crossEnds`, whose walls end on a whole wall
  from both sides, a shape only drawing makes); a feature must
  give the same results for both, compared by geometry (`ptKey`, `segKey`,
  `polyKey`, `joinSegments`), never by wall id. Asked to merge at every
  joint (`requestEveryJoint`, in a commit), each split fixture becomes its
  whole form (`core/tees-registries.test.ts`); with every feature loaded
  `wholeForm` re-homes wall-keyed data through the features' merge hooks,
  so the parity tests check those too.
- `npm run dev` — the browser build at http://localhost:5173 (any port: `npx vite --port 5181`;
  set `VITE_CACHE_DIR` to give parallel dev servers separate dependency caches) with
  `window.__app` (the App) for inspection in dev builds.

</details>
