# Open 3D House Designer

Draw a house in 2D and walk through it in 3D. A Windows desktop app built with
TypeScript, [three.js](https://threejs.org/) and [Electron](https://www.electronjs.org/)
(all MIT-licensed). The feature set is modelled on professional home-design
software such as Chief Architect; see [ROADMAP.md](ROADMAP.md).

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
```

## Using it

The interface follows **Chief Architect Premier X18** (see
[docs/CHIEF-UI.md](docs/CHIEF-UI.md)):

- **Menu bar**: File, Edit, Build, Terrain, CAD, Tools, 3D, View, Window,
  Library, Help. Items show their toolbar icon and hotkey; items
  we do not have yet are shown greyed, as in Chief. The desktop app uses a
  native menu bar with the same contents.
- **Toolbars**: two rows that change with the active view (plan, 3D,
  layout, Materials List). Parent buttons (with a small blue triangle) hold
  a family of child tools, shown in the **Child Tool Palette** on the left;
  Preferences > Appearance > Toolbars switches to **Drop Down** lists. The
  floor control, Saved Plan View and **Select Current Tab** lists and
  **Tool Search** (Ctrl+F) are on the first row. Double-click a tool button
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
  is a searchable tree of defaults dialogs; Edit > Preferences has Chief's
  panels.
- **Status bar**: hover help or the active tool's hint, floor or layout
  page, layer of the selection, coordinates (right-click to choose fields).
- **Dark mode**: Preferences > Colors > Interface Colors = System / Force
  Light / Force Dark. The plan keeps its own View Colors.

| Key | Action |
|---|---|
| Space | Select Objects |
| Esc | Cancel / clear the selection, else back to the previous tool (Shift+Esc forward) |
| Ctrl+E, double-click, Enter | Open Object (Specification dialog) |
| Tab | Select the next object under the last click |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S | New / open / save / save as |
| Ctrl+C / Ctrl+X / Ctrl+D / Ctrl+A | Copy / cut / duplicate / select all |
| Ctrl+V | Paste mode: click where the copy goes (Alt+Shift+V pastes in place) |
| Delete | Delete the selection |
| Arrows (Shift) | Nudge the selection 1" (12"); pan the plan when nothing is selected |
| PageUp / PageDown | Floor up / down |
| F6 | Fill Window |
| Shift+F6 / F7 | Tile Vertically / Swap Views |
| Ctrl+Tab / Ctrl+W | Next tab / close the view |
| Ctrl+L | Library Browser |
| Ctrl+R | Build Roof |
| Ctrl+F | Tool Search |
| F1 | Help (Help > Create Hotkey List lists every key) |
| Wheel, middle-drag | Zoom and pan the plan |

The old single-letter tool keys (V, W, D, N, R rotate...) are available as
the classic hotkey preset (preference `hotkeyPreset: 'classic'`).

**Selecting:** click to select; Shift+click or Ctrl+click adds, Ctrl+click
on a selected object removes it. Drag from empty space to marquee-select
(Preferences > Edit > Marquee Select: Contained by default, Intersected or
Center; Shift adds, Ctrl toggles). Right-click selects an object without
leaving the current tool and opens its contextual menu. A single selection
shows Chief's edit handles (move, rotate, resize, wall ends).

**Walls:** with a wall tool, click and drag a wall to its length (releasing
creates it), or click each corner; click the first corner to close the
room (double-click / right-click / Esc stops). While drawing, type a length
such as `12'6`, `150`, or `3.2m` and press Enter. Walls snap to corners, to
other walls and to 15° angles; hold **Shift** to restrict to 45°/90° and
**Ctrl** for any angle (the same for every drawing tool). Walls drawn
across other walls split them, and drawing over an existing wall doesn't
duplicate it. Drag a wall to move it (connected walls stretch), drag a
corner to reshape. Rooms are found automatically. Room names travel with
their walls when you move or rotate them.

**Doors and windows:** click on a wall to place. Drag to slide along the wall
(or onto a nearby wall); doors and windows never overlap each other. Styles,
sizes and sills are in the Specification dialog; double-click the Door or
Window button for their defaults.

**Floors:** Build › Floor › Build New Floor copies the exterior walls of
the floor below. The floor below shows faded under the plan. 3D shows every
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
| `src/core/ui/` | The Chief Architect X18 interface: menus, toolbars, Child Tool Palette, Tool Search, view tabs, side windows, Edit Toolbar, Specification dialogs, preferences, dark mode |
| `src/core/units.ts`, `prefs.ts`, `files.ts` | Units, user preferences, file access |
| `src/features/<name>/` | One folder per feature (walls, openings, rooms, levels, ...) |
| `electron/` | Desktop window, native menu bar and native open/save dialogs |
| `docs/ARCHITECTURE.md` | The contract for writing features |

Lengths are stored in inches.
