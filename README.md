# Open Architect

## Windows desktop edition in C17

Run **Open Architect.exe** in the repository root. This is the native Windows
edition. All application code in this build is C17. The executable contains
the seven plan templates, the object library, door and window styles, material
colors and toolbar icons. It uses Windows controls, GDI, OpenGL, Windows
Imaging Component and Media Foundation. Windows N editions need the
Media Feature Pack. The C build has no Node or Electron dependency.

The port is in progress. The original TypeScript source remains available for
features that still need to be ported. The existing installers and release
workflow are for that original edition.

### Build and test

Use CMake with the Visual Studio C compiler, Windows SDK and a 64-bit target.
Run these commands from the repository root.

```powershell
cmake -S . -B build/desktop -A x64
cmake --build build/desktop --config Release
ctest --test-dir build/desktop -C Release --output-on-failure
```

The build only uses CMakeLists.txt and the files under native/. The tests use
memory-backed drawing surfaces and temporary files. They do not open the
desktop app. In VS Code, select **Open Architect (C17)** to build and start it
with F5 using the Microsoft C/C++ extension.

### Using the C editor

- Choose File > New from Template, open an existing .house file or drop one
  onto the window. You can also drop .plan, .ifc, .dxf and .dwg drawings
  to import them. Use Save As for an existing project while checking the port.
  The editor preserves extra JSON fields but cannot interpret every feature or
  update all its references when you change the underlying walls and floors.
- Drag to draw. Shift+Q selects exterior walls. Shift+E and Shift+W place
  doors and windows on a wall. Hold Alt to chain walls. Enter a length while
  drawing and press Enter. The wheel zooms, middle-drag pans and F6 fits.
- Press Space to select. Double-click a room or object to edit it. Right-click
  inside a room to choose its type. The right panel has library search,
  material colors, layer visibility and saved cameras.
- Drag from empty space to enclose a group. Shift-click toggles one item.
  Ctrl+A selects the visible items on the floor. Move, rotate, cut, copy,
  paste or delete a selection of up to 4,096 items. Include the wall when
  moving a group containing its doors or windows.
- Use the tabs for plan, perspective, walkthrough, framing and elevations.
  Floor Overview shows the current floor with the roof removed.
  Drag to change the camera direction. In Walkthrough, use WASD to move.
- Build > Stairs, Ramps and Landings includes straight, L, U, winder, spiral
  and curved stairs. Drag in the direction of travel. For spiral and curved
  stairs, start at the center of the arc. Double-click to adjust dimensions.
  The 3D model opens the floor and ceiling above steps with less than the
  required headroom. The default is 80 inches.
- Build Roof follows closed exterior walls. Flat and shed roofs can follow
  recessed corners. A gable ridge runs parallel to the longest edge and must
  split the outline into two connected faces. Hip roofs support convex
  outlines and right-angled wings with up to 40 corners. Roof cutouts affect
  the plan, 3D model, framing and roofing quantities.
  Rebuild roofs, foundations and exterior dimensions after wall changes.
- Use Terrain to draw a perimeter, add survey points, elevation lines, hills
  and valleys, or adjust the building pad and contour spacing. Click an
  existing point with Elevation Point to change its height. Clear Terrain
  hides the surface and Build Terrain restores it.
- File > Import DXF or DWG Drawing reads points, lines, polylines, arcs, circles, ellipses
  and text from ASCII DXF files. Select lines and use CAD > Build Walls from
  Selected Lines to use wall face pairs or centerlines. The original CAD
  drawing stays in the plan. A closed polyline can define the site perimeter.
  Export the active floor or all floors. All Floors adds a floor number to
  each layer name. DWG uses a separately installed ODA File Converter in
  Program Files. DXF works without it.
- File > Import Chief Architect Plan opens a binary .plan drawing as an
  unsaved project. Check the import summary for skipped records, adjusted
  openings and estimated stairs, passages or roofs. Save as a .house file.
  Keep the original drawing for comparison.
- File > Import IFC Building opens an uncompressed IFC file as a new,
  unsaved plan. Review the counts before importing. File > Export > Building
  Model writes IFC4 in meters. The editor keeps project and element IDs for
  matching revisions across exports.

### Cameras, sunlight and video

- Use 3D > Sun by Location and Time to set the date, local time, standard
  UTC offset and north angle. Enter 840 minutes for 2 PM. For a fixed
  direction use 3D > Set Sun Angle. Azimuth runs clockwise from north.
- Choose a 3D view, then File > Export > Path Traced Image or 360 Panorama.
  Both write PNG files. More samples reduce grain. Light bounces add
  reflected light. The panorama covers the full sphere from the camera
  position. From the floor plan, exports use an exterior overview.
- Use 3D > Draw Walkthrough Path and click points on the plan. Backspace
  removes the last point. Enter, double-click or right-click finishes the
  path. Click the first point to close a loop. Escape cancels. You can also
  select connected CAD lines and choose Walkthrough from Selected CAD Lines.
- Open 3D > Walkthrough Paths to preview a route, change its speed or
  record a silent H.264 MP4. Move the slider and click Edit nearest key
  frame to change eye height, tilt, camera turn, speed or pause at a point.
  Enter 1 in Clear key to remove that key frame. File > Export > Orbit
  Video records one full turn around the current target.

### Drawings, estimates and exports

- File > Layout Sheets manages paper sizes, the title block, sheet order,
  text, a sheet index, plan scale and view frames. New plan adds the active
  floor and layer set. New 3D sheet captures a camera position. The views
  redraw from the current model. Use Fit after changing the paper size.
- File > Export > Construction Sheets writes a multi-page PDF. With no
  sheets it creates a temporary page for the active floor. Check the preview
  for clipping at your chosen scale. Print the PDF at actual size for scale
  drawings. File > Print Floor Plan fits the active floor to one page.
- Tools > Materials and Costs shows the whole project or the current floor.
  Double-click a row to edit rates. Defaults controls markup, material tax,
  flooring waste and paint coverage. Manual items and rates stay in the
  project. Estimates use US dollars and imperial quantities. A missing price
  contributes zero material cost. Check quantities and rates before use.
- File > Export also writes schedules and materials lists as CSV, plan or 3D
  images as PNG, 2D and 3D DXF in inches, OBJ in inches, STL in millimeters,
  and 3D Studio (3DS), glTF, GLB, USDZ and COLLADA (DAE) in meters. The
  single-file glTF embeds its vertex data. 3DS uses Z up and splits large
  models into meshes with up to 65,535 vertices each.

### Current limits

Library objects use scaled default models. Stairwells, rails, framing,
foundations and utilities are simplified. The terrain grid approximates
irregular edges and uses up to 320 elevation samples and 128 circular
modifiers. Advanced parametric editing, complex roof intersections, detailed
site grading, full estimating and VR still require the original edition.

Chief import is partial. It recognizes straight walls and layers, doors,
windows, floor heights, room names, cabinets, fixtures, devices, roof planes
and some stair layouts. Support for CAD details, dimensions, molding and
formatted notes varies by file version. Images and unsupported objects may
be omitted. Check the geometry and library matches before using a drawing.
Only synthetic drawings have been tested. Import accepts up to 32 MiB,
250,000 binary records, 5,000 source walls and 16,000 floor items. Roof
estimates use the plan pitch when placed planes are absent. Check lower
roofs where upper stories overlap. Cutout processing supports up to 2,048
combined outline and opening vertices per surface.

DWG conversion uses the AutoCAD 2018 format, a temporary drawing copy and
a three-minute timeout. Press Escape to cancel. DWG files and imported DXF
files are limited to 32 MiB. The automated tests use a stand-in for ODA. Real converter output
has not been checked.

IFC exchange covers straight walls, hosted doors and windows, room labels,
floor levels, beams, simple decks, roof planes and furnishing outlines.
Stairs export as solid steps. Imports omit stairs, detailed wall layers,
complex solids and unsupported site elements. Unknown furniture may come
in as boxes. Keep the original file and check the imported geometry.
The IFC file limit is 32 MiB. Import handles up to 500,000 entities,
16,384 building elements and 100,000 profile points.

The CPU renderer uses the model's material colors, daylight and simplified
glass. Detailed texture maps and interior lighting are still limited.
Walkthroughs follow the path at the chosen heights and can pass through
walls. The preview uses OpenGL. Video uses direct lighting. The renderer
accepts up to one million triangles and 16 million pixels per still.
Video uses even dimensions up to 1920 x 1080, up to 60 fps, five minutes
and 512 MiB. It encodes one frame at a time and discards the temporary
file if the export fails or is canceled.

PDF pages are rasterized one at a time with up to 16 million pixels per
page. Unsupported sheet items such as section cuts or embedded images
prevent PDF export. PDF sets are limited to 128 pages. PDF and 3D model
exports are capped at 512 MiB. DXF import handles up to 10,000 entities
and 100,000 polyline vertices. The wall conversion accepts up to 2,048
segments. Materials lists are limited to 4,096 rows.

Plans are limited to 32 MiB and one million JSON values. Undo and redo share
up to 50 edits and roughly 64 MiB of snapshots. File > Recover Autosave
opens the last recovery copy as an unsaved plan. The editor replaces this
single copy every minute while there are unsaved changes. Its location is
`%LOCALAPPDATA%\OpenArchitect-recovery.house`.

The embedded data in native/ comes from this project's original catalog,
templates, estimating data and icon definitions. library.json contains the
metadata, 197 base price entries, item prices and 2D
symbols. models.bin contains indexed geometry with 16-bit coordinates and
material slots. icons.bin contains 24-pixel toolbar bitmaps.

## Original Electron edition

The remaining instructions describe the original implementation.

Draw a house in 2D and walk through it in 3D. A desktop app for Windows, macOS and Linux, built with
TypeScript, [three.js](https://threejs.org/) and [Electron](https://www.electronjs.org/)
(all MIT-licensed). The feature set is modelled on professional home-design
software such as Chief Architect; see [ROADMAP.md](ROADMAP.md).

## Download

Installers for Windows, macOS and Linux are on the
[Releases page](https://github.com/bommerts/Open-Architect/releases/latest).
They are not code-signed yet; the release notes say how to open them.

## Run it

**In VS Code:** open the folder and press **F5**. The first run installs the
npm packages; then it starts the dev server (live reload) and opens the
desktop app. The Run and Debug list also has "Browser (Edge)", "Browser
(Chrome)" and "Desktop app + page debugging" (breakpoints in `src/`).

From a terminal:

```bash
npm install
npm start          # builds, then opens the desktop app
npm run dev        # browser version with live reload at http://localhost:5173
npm test           # unit tests (Vitest)
npm run typecheck  # TypeScript
npm run dist       # installer for this system, in release/
```

## Using it

The interface follows the conventions of Chief Architect Premier X18, so
people who know that product feel at home (see
[docs/UI-REFERENCE.md](docs/UI-REFERENCE.md)):

- **Menu bar**: File, Edit, Build, Terrain, CAD, Tools, 3D, View, Window,
  Library, Help. Items show their toolbar icon and hotkey; items
  we do not have yet are shown greyed. The desktop app uses a
  native menu bar with the same contents.
- **Toolbars**: two rows that change with the active view (plan, 3D,
  layout, Materials List). Parent buttons (with a small blue triangle) hold
  a family of child tools, shown in the **Child Tool Palette** on the left;
  Preferences > Appearance > Toolbars switches to **Drop Down** lists. The
  floor control, Saved Plan View and **Select Current Tab** lists and
  **Tool Search** are on the first row. Double-click a tool button
  for its defaults; drag a toolbar by its dotted grab bar to move it.
- **View tabs**: the Floor Plan, every 3D view (overviews, Full Camera,
  elevations, the walkthrough, ray traces), the Layout and the Materials
  List open as tabs. Window > Tile Vertically / Horizontally shows them side
  by side; F7 swaps the last two; Ctrl+Tab cycles; Ctrl+W closes a view.
- **Side windows**: Library Browser and Project Browser (tabbed, right),
  Active Layer Display Options, Object Properties (optional), all from the
  View menu; dock them left or right, tab or tile them, or auto-hide them.
- **Edit Toolbar** above the status bar: the edit buttons for the current
  selection (Open Object, Copy/Paste, Delete, Transform/Replicate, Point to
  Point Move, door hinge and swing, ...). Right-click an object for the same
  commands.
- **Specification dialogs**: double-click an object, or select it and
  press Ctrl+E, for its paneled Specification dialog with a live preview
  (OK is one undo step, Cancel undoes everything). Edit > Default Settings
  is a searchable tree of defaults dialogs; Edit > Preferences holds the
  app's settings.
- **Status bar**: hover help or the active tool's hint, floor or layout
  page, layer of the selection, coordinates (right-click to choose fields).
- **Dark mode**: Preferences > Colors > Interface Colors = System / Force
  Light / Force Dark. The plan keeps its own View Colors.

The default keys match Chief Architect X18's (the full table is in
[docs/UI-REFERENCE.md §5](docs/UI-REFERENCE.md#5-default-hotkeys)); the most used:

| Key | Action |
|---|---|
| Space | Select Objects |
| Esc | Cancel / clear the selection, else back to the previous tool (Shift+Esc forward) |
| Ctrl+E, double-click, Enter | Open Object (Specification dialog) |
| Tab | Select the next object under the last click (while drawing: Enter Coordinates) |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+N / Ctrl+O / Ctrl+S | New / open / save |
| Ctrl+C / Ctrl+X / Ctrl+A | Copy / cut / select all |
| Ctrl+V | Paste mode: click where the copy goes (Ctrl+Alt+V pastes in place) |
| Del | Delete the selection |
| Arrows (Shift) | Nudge the selection one snap grid unit (one reference grid step, 48"); scroll the plan 12" when nothing is selected |
| Shift+Q / Shift+E / Shift+W | Straight Exterior Wall / Hinged Door / Window |
| W / E / K / Y | Draw Line / Draw Arc / Circle / Text |
| Ctrl+D / Ctrl+G / 3 | Make Parallel/Perpendicular / Center Object / Add Break (selected object) |
| Ctrl+B | Break Wall (click walls to break them) |
| Shift+N / Shift+M | Up / down one floor (in a layout: previous / next page) |
| F, B, L, R, U, D, I, O | Move a 3D camera forward, back, left, right, up, down, in, out |
| F6 | Fill Window |
| Shift+F6 / F7 | Tile Vertically / Swap Views |
| Ctrl+Tab / Ctrl+W | Next tab / close the view |
| Ctrl+L | Library Browser |
| Ctrl+R / Ctrl+F | Build Roof / Build Foundation |
| F1 | Help (Help > Create Hotkey List lists every key) |
| Wheel, middle-drag | Zoom and pan the plan |

Keys only work in their own views (W draws a line in the plan and on a layout
page; R moves a 3D camera), and while a mouse button is held letters and
digits are hold keys, never hotkeys. The old single-letter tool keys that
X18 does not use (I, D, N, O, B in the plan; 4, 5, Home; R rotate) are
available as the classic hotkey preset (preference `hotkeyPreset:
'classic'`).

**Selecting:** click to select (a click reaches objects within the Snap
Distance, Preferences > Snap Properties, 12 px by default); Shift+click or
Ctrl+click adds, Ctrl+click on a selected object removes it; Tab selects
the next object under the last click. Drag from empty space to
marquee-select (Preferences > Edit > Marquee Select: Contained by default,
Intersected or Center); Shift+drag adds and Ctrl+drag toggles, even when
the drag starts on an object. Right-click selects an object without
leaving the current tool and opens its contextual menu. Pressing both
mouse buttons cancels, like Esc. A single selection shows edit
handles (move, rotate, resize, wall ends).

**Walls:** with a straight wall tool, click and drag to draw one wall; a
plain click selects a wall (Shift adds, Ctrl toggles) and a double-click
opens its Specification dialog. Right-drag, Alt+drag or Alt+click draws
walls continuously: each click adds a wall from the last corner, and so
does a drag from the last corner. It
stops on Esc, a double-click, a click on the last corner, both mouse
buttons, another tool or floor, or when the walls close a room. While
something is selected, the first press in empty space only deselects; the
next one draws. While drawing, type a length such as `12'6`, `150`, or
`3.2m` and press Enter, or press Tab to enter coordinates; the status bar
shows the length and angle. Walls snap to 15° angles first (corners and
walls count where that line meets them) and join a wall within their
thickness; hold **Shift** to restrict to 45°/90°, **Ctrl** for no snaps
and **S** to suspend object snaps (the same for every drawing tool). A
wall stays whole where another wall starts or ends on its middle
(a T, also when a wall end is dragged there or Fix Wall Connections joins
one there): Add Break (3) and Break Wall (Ctrl+B) divide walls, and walls
drawn across each other are split where they cross. A wall drawn, dragged
or moved on in line with a wall of the same specification becomes part of
it, whichever way each was drawn (Auto Merge Collinear Walls in General
Wall Defaults, Alt+Q); a break
made with Add Break stays until the end at it is dragged away and back,
and a plan opened from a file keeps its walls as saved. Drawing over an
existing wall doesn't duplicate it, and drawing along a Room Divider
replaces it. Drag a wall to move it (the walls joined to it extend or
shorten along their own lines, and walls teeing into it slide along
theirs), drag an end or a corner to reshape, and turn a selected wall with
its rotate handle. Rooms are found automatically. Room names travel with
their walls when you move or rotate them.

**Doors and windows:** click on a wall to place. Drag to slide along the wall
(or onto a nearby wall); doors and windows never overlap each other or a
wall that meets theirs. Styles, sizes and sills are in the Specification
dialog; double-click the Door or Window button for their defaults.

**Floors:** Build › Floor › Build New Floor copies the exterior walls of
the floor below (only the exterior part of a wall a wing or garage tees
into). The floor below shows faded under the plan. 3D shows every
floor with its floor structure.

**Library Browser** (Ctrl+L): catalogs as a folder tree with search; click
an item, then click in the plan to place it (near a wall it backs onto the
wall). Esc ends.

**Layers:** View › Active Layer Display Options toggles each layer in 2D
and 3D and manages layer sets (Saved Plan Views, saved with the plan).

**Walkthrough:** 3D › Create Perspective View › Walkthrough Camera opens a Full Camera tab: click the 3D
view, then W A S D to move, mouse to look, Shift to run, Esc to release the
mouse. Walls block you; doors don't. You step onto floors up to 14" higher,
and a plan mini-map follows you.

Plans save as `.house` files (JSON). Work is also autosaved between sessions.

## Code map

| Path | What it does |
|---|---|
| `src/main.ts` | Starts everything: store, editor, 3D view, UI shell, features; files, autosave, layouts |
| `src/core/model.ts` | Plan data (levels, walls, openings, rooms, objects...), undo/redo, migration |
| `src/core/registry.ts` | Every extension point features register with |
| `src/core/drawing.ts`, `render2d.ts` | The 2D display list, canvas rendering and hit-testing |
| `src/core/editor2d.ts` | Plan editor: viewport, tools, snapping, selection, handles, marquee, keys |
| `src/core/view3d.ts`, `build3d.ts` | 3D scene, builder pipeline, picking, walk-through, geometry helpers |
| `src/core/materials.ts` | Materials and procedural textures |
| `src/core/catalog.ts` | Library objects: placing, editing, Library panel |
| `src/core/commands.ts` | File / Edit / View / Help commands, Preferences, Default Settings |
| `src/core/ui/` | The interface: menus, toolbars, Child Tool Palette, Tool Search, view tabs, side windows, Edit Toolbar, Specification dialogs, preferences, dark mode |
| `src/core/units.ts`, `prefs.ts`, `files.ts` | Units, user preferences, file access |
| `src/features/<name>/` | One folder per feature (walls, openings, rooms, levels, ...) |
| `electron/` | Desktop window, native menu bar and native open/save dialogs |
| `docs/ARCHITECTURE.md` | The contract for writing features |

Lengths are stored in inches.

## Authors

Open Architect is written by [bommerts](https://github.com/bommerts).

## License

Copyright (C) 2026 the Open Architect authors.

This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
PARTICULAR PURPOSE. See [LICENSE](LICENSE) for the full text.

## Trademarks

Chief Architect is a trademark of Chief Architect, Inc. Open Architect
is an independent project. It is not affiliated with, sponsored by or endorsed
by Chief Architect, Inc. The name is used only to describe the interface
conventions this app follows.
