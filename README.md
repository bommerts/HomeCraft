# Open Architect

Draw a house in 2D and walk through it in 3D. Open Architect is a native
Windows desktop application written in pure C17, modelled on professional
home-design software such as Chief Architect (see [ROADMAP.md](ROADMAP.md)
and [docs/UI-REFERENCE.md](docs/UI-REFERENCE.md)).

The build produces a single self-contained executable, **Open Architect.exe**,
with the plan templates, object library, door and window styles, material
definitions, 3D models, pricing data and toolbar icons embedded inside. It
uses standard Windows system libraries (Win32 controls, GDI, Direct2D, OpenGL,
Windows Imaging Component and Media Foundation) with no Node, Electron or
third-party runtime dependencies. Windows N editions require the Media Feature
Pack for MP4 video export.

## Build and test

Requires CMake 3.22+, the Visual Studio C compiler (MSVC) and the Windows SDK
targeting 64-bit Windows (`x64`). Run these commands from the repository root:

```powershell
cmake -S . -B build/desktop -A x64
cmake --build build/desktop --config Release
ctest --test-dir build/desktop -C Release --output-on-failure
```

The build compiles strictly as C17 (`/TC /W4 /WX`) using only
[CMakeLists.txt](CMakeLists.txt) and the files under `native/`, and outputs
`Open Architect.exe` in the repository root. The automated test suites
(`house_tests` and `shell_tests`) exercise the core model, geometry, file
importers/exporters and desktop UI using memory-backed surfaces and temporary
files.

In VS Code, press **F5** with the **Open Architect (C17)** launch configuration
(using the Microsoft C/C++ extension) to build and run the app.

## Using the editor

- **Plans and templates**: Choose **File > New from Template**, open an
  existing `.house` file, or drag and drop `.house`, `.plan`, `.ifc`, `.dxf`
  or `.dwg` files onto the window. Plans save as `.house` (JSON), storing
  lengths in inches. Earlier Electron-edition saved data and preferences can
  be imported from the File menu.
- **Drawing and editing**: Drag to draw walls (`Shift+Q` for exterior walls,
  `Shift+E` for doors, `Shift+W` for windows). Hold `Alt` to chain walls.
  Type a length while drawing (such as `12'6`, `150`, or `3.2m`) and press
  `Enter`. Use the mouse wheel to zoom, middle-drag to pan and `F6` to fit.
- **Selection and specifications**: Press `Space` to select. Double-click an
  item (or press `Ctrl+E`) to open its Specification dialog. Right-click for
  contextual commands. Drag from empty space to marquee-select, `Shift`-click
  to toggle, `Ctrl+A` to select visible items on the current floor, and move,
  rotate, cut, copy, paste or delete selections of up to 4,096 items.
- **Side panels and toolbars**: Two view-aware toolbars, Child Tool Palette,
  Edit Toolbar, Tool Search, Library Browser (`Ctrl+L`), Project Browser,
  Active Layer Display Options and Object Properties dock left or right, with
  light and dark themes.
- **3D views and walkthroughs**: Open tabs for Plan, Perspective, Floor
  Overview, Walkthrough, Framing and Elevations/Sections. Drag to orbit or
  look around; in Walkthrough mode, use `WASD` to move. OpenXR VR viewing is
  supported when a system OpenXR runtime is installed.
- **Stairs, roofs, framing and foundations**: Includes straight, L, U, winder,
  spiral and curved stairs with automatic stairwell openings; automatic and
  manual roof planes, cutouts, dormers and straight-skeleton hip roofs; full
  wall, floor, ceiling and roof framing; foundations, decks, railings,
  cabinets, countertops, moldings, electrical, lighting and plumbing/HVAC.
- **Site and terrain**: Draw terrain perimeters, survey bearings, elevation
  points and lines, hills, valleys, retaining walls, driveways, pads, contour
  lines and plants.

### Stock objects

Press **Ctrl+L** to search 1,875 objects in the Library Browser. Try
`rocking chair`, `desk lamp` or `quaking aspen`. If a folder filter is active,
use **Show All Folders** to search across the catalog. Select an object to
preview it, then place it in the plan. The library works offline. Saved plans
reference the embedded models by ID.

The library includes 1,510 models adapted from the eight free
[Sweet Home 3D collections](https://www.sweethome3d.com/import-models/)
in release 1.9.3. These include 52 lights with editable light sources and
25 tree models under **Exteriors > Plants > Trees > 3D Models**. Fixed plant
models follow terrain. For seasonal appearance and growth, use the 98 species
in **Plant Chooser**. Doors, windows, stairs and cabinets labeled **(Model)**
are freestanding objects. Use the dedicated building tools for wall openings,
stairwells and configurable cabinets.

Open Architect uses simplified geometry and its own paintable finishes.
Source texture maps and fine details can look different. No Chief Architect
catalogs, login or network connection are used.

### Common hotkeys

The default hotkeys follow Chief Architect X18 conventions (see
[docs/UI-REFERENCE.md](docs/UI-REFERENCE.md#5-default-hotkeys)); a classic
preset is also available in Preferences.

| Key | Action |
|---|---|
| `Space` | Select Objects |
| `Esc` | Cancel / clear selection, or return to previous tool |
| `Ctrl+E`, double-click, `Enter` | Open Object (Specification dialog) |
| `Tab` | Cycle selection under cursor (while drawing: enter coordinates) |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+N` / `Ctrl+O` / `Ctrl+S` | New / open / save |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste (`Ctrl+Alt+V` pastes in place) |
| `Ctrl+A` / `Del` | Select all / delete selection |
| `Shift+Q` / `Shift+E` / `Shift+W` | Straight Exterior Wall / Hinged Door / Window |
| `W` / `E` / `K` / `Y` | Draw Line / Draw Arc / Circle / Text |
| `Ctrl+D` / `Ctrl+G` / `3` / `Ctrl+B` | Make Parallel/Perpendicular / Center Object / Add Break / Break Wall |
| `Shift+N` / `Shift+M` | Up / down one floor (in layout: previous / next page) |
| `F`, `B`, `L`, `R`, `U`, `D`, `I`, `O` | Move 3D camera forward, back, left, right, up, down, in, out |
| `F6` / `Shift+F6` / `F7` | Fill Window / Tile Vertically / Swap Views |
| `Ctrl+Tab` / `Ctrl+W` | Next view tab / close view |
| `Ctrl+L` | Library Browser |
| `Ctrl+R` / `Ctrl+F` | Build Roof / Build Foundation |
| `F1` | Help |

## Cameras, sunlight, rendering and video

- **Sunlight**: Use **3D > Sun by Location and Time** for date, local time,
  UTC offset and north angle, or **3D > Set Sun Angle** for a fixed direction.
- **Rendering and panoramas**: Choose a 3D view and use **File > Export > Path
  Traced Image** or **360 Panorama** to write PNG stills with configurable
  samples and bounces.
- **Walkthrough paths and video**: Use **3D > Draw Walkthrough Path** (or
  convert selected CAD lines) and manage routes in **3D > Walkthrough Paths**
  to preview, adjust key frames and record silent H.264 MP4 videos. **File >
  Export > Orbit Video** records a full turn around the camera target.

## Drawings, estimates and file exchange

- **Layout sheets and PDF**: Manage paper sizes, title blocks, revisions,
  sheet indexes, schedules, pictures and scaled plan/3D view frames in
  **File > Layout Sheets**. Export multi-page PDF sets with **File > Export >
  Construction Sheets** or print directly.
- **Materials lists and estimating**: **Tools > Materials and Costs** computes
  whole-project, floor, room or selection takeoffs with editable rates,
  master list sync, markup, tax, waste factors and CSV export.
- **CAD, BIM and 3D exchange**:
  - **DXF / DWG**: Import ASCII DXF (points, lines, polylines, arcs, circles,
    ellipses, text) and convert selected lines to walls; export 2D/3D DXF in
    inches. DWG import uses a separately installed ODA File Converter in
    Program Files.
  - **Chief Architect (`.plan`)**: Import binary `.plan` drawings as unsaved
    projects with an import summary.
  - **IFC**: Import uncompressed IFC models and export IFC4 in meters while
    preserving project and element IDs.
  - **3D and image exports**: OBJ (inches), STL (millimeters), 3DS, glTF, GLB,
    USDZ, COLLADA (DAE), PNG, WebP and WebM.

## Limits and operational caps

- **Plans and history**: Plan files are capped at 32 MiB and 1,000,000 JSON
  values. Undo and redo share up to 50 edits (~64 MiB of snapshots). Autosave
  replaces a single recovery file every minute while unsaved changes exist at
  `%LOCALAPPDATA%\OpenArchitect-recovery.house` (**File > Recover Autosave**).
- **Importers**:
  - Chief `.plan` import is partial (focused on straight walls, layers,
    openings, floors, rooms, cabinets, fixtures, devices, roofs and common
    stairs) and capped at 32 MiB, 250,000 binary records, 5,000 source walls
    and 16,000 floor items. Only synthetic drawings have been tested.
  - DWG conversion uses AutoCAD 2018 format with a 3-minute timeout and 32 MiB
    limit; automated tests use a converter stand-in rather than the external
    ODA binary.
  - IFC import is capped at 32 MiB, 500,000 entities, 16,384 building elements
    and 100,000 profile points; complex solids, stairs and some site elements
    may be simplified or omitted.
  - DXF import handles up to 10,000 entities, 100,000 polyline vertices and
    2,048 converted wall segments.
- **Rendering, PDF and exports**:
  - Still renders accept up to 1,000,000 triangles and 16 million pixels;
    videos support even dimensions up to 1920 x 1080, 60 fps, 5 minutes and
    512 MiB, encoded one frame at a time with automatic cleanup on failure or
    cancel.
  - PDF sets support up to 128 pages and 16 million pixels per page; PDF and
    3D exports are capped at 512 MiB.
  - Materials lists are capped at 4,096 rows; terrain grids use up to 320
    elevation samples and 128 circular modifiers.

## Code map

| Path | What it does |
|---|---|
| `CMakeLists.txt` | C17 Windows build and CTest configuration |
| `native/main.c`, `windows.c` | Application entry point, Win32 window shell and dialogs |
| `native/house.h`, `desktop.h`, `exchange.h`, `layout.h` | Core data structures, desktop shell, file exchange and layout headers |
| `native/json.c`, `units.c`, `geometry.c`, `model.c`, `plan.c` | JSON DOM, unit conversion, 2D/3D math, plan model, undo/redo |
| `native/editor.c`, `selection.c`, `clipboard.c`, `commands.c` | 2D plan editor, snapping, selection, clipboard and command dispatch |
| `native/menus.c`, `toolbars.c`, `docks.c`, `browsers.c`, `inspector.c`, `spec.c`, `theme.c` | Menus, toolbars, dockable browsers, Specification dialogs and theming |
| `native/walls.c`, `openings.c`, `rooms.c`, `levels.c`, `stairs.c`, `roofs.c`, `foundations.c`, `framing.c`, `decks.c`, `railings.c` | Architectural building systems and structural framing |
| `native/cabinets.c`, `counters.c`, `fixtures.c`, `moldings.c`, `electrical.c`, `lighting.c`, `mep.c`, `site.c`, `terrain.c`, `plants.c` | Interiors, MEP, site, terrain and landscaping |
| `native/scene.c`, `view3d.c`, `render.c`, `shadows.c`, `solar.c`, `effects.c`, `textures.c`, `walkthrough.c`, `movie.c`, `vr.c` | 3D scene builder, OpenGL viewport, CPU path tracer, video and OpenXR VR |
| `native/layout.c`, `layout_editor.c`, `sheets.c`, `pdf.c`, `schedules.c`, `materials_list.c`, `estimate.c` | Layout sheets, PDF/print output, schedules and cost estimating |
| `native/dxf*.c`, `dwg.c`, `ifc.c`, `chief.c`, `mesh.c`, `svg.c`, `images.c`, `legacy.c` | CAD, BIM, Chief Architect, 3D mesh, image and legacy Electron data exchange |
| `native/resources.rc`, `library.json`, `models.bin`, `icons.svg` | Embedded Windows resources, catalog/pricing metadata, indexed 3D geometry and toolbar icons |
| `native/stock.json`, `stock.bin` | Additional object definitions, source credits, floor-plan outlines and indexed meshes |
| `native/tests.c`, `shell_tests.c` | Core model/exchange and desktop UI automated test suites |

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

### Model credits

Right-click an added object and choose **Object Credits** for the original
title, creator, download location and license. The same information is in
[`native/stock.json`](native/stock.json). The models are separately licensed.
Open Architect contributors converted dimensions to inches, simplified and
indexed the geometry, mapped finishes, and added plan outlines and lighting.
The adapted models retain their respective licenses.

- Contributions, LucaPresidente and Trees use the
  [Free Art License 1.3](https://artlibre.org/licence/lal/en/).
- Scopia and Blend Swap CC BY use [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
  Scopia models are credited to Scopia Visual Interfaces Systems, s.l.
  (2006-2024) and Space Mushrooms (2024).
- Andrew Kator and Jennifer Legaz (2003-2008) and Reallusion (2008-2016)
  use [CC BY 3.0 US](https://creativecommons.org/licenses/by/3.0/us/).
- Blend Swap CC0 uses [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/).

Each `mesh.stockOffset` is a byte offset into [`native/stock.bin`](native/stock.bin).
Read `count` signed 16-bit XYZ triples, multiply by `scale`, then read
`triangles` unsigned 16-bit quadruples (three zero-based vertex indices and
a material slot index). All values are little-endian, with Y up.

## Trademarks

Chief Architect is a trademark of Chief Architect, Inc. Open Architect
is an independent project. It is not affiliated with, sponsored by or endorsed
by Chief Architect, Inc. The name is used only to describe the interface
conventions this app follows.
