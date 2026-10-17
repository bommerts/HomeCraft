# Open Architect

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
