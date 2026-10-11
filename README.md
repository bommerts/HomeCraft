# Open 3D House Designer

Draw a house in 2D and walk through it in 3D. A Windows desktop app built with
TypeScript, [three.js](https://threejs.org/) and [Electron](https://www.electronjs.org/)
(all MIT-licensed). The feature set is modelled on professional home-design
software such as Chief Architect; see [ROADMAP.md](ROADMAP.md).

## Run it

```bash
npm install
npm start          # builds, then opens the desktop app
npm run dev        # browser version with live reload at http://localhost:5173
npm test           # unit tests (Vitest)
npm run typecheck  # TypeScript
```

## Using it

The window has a menu bar (File, Edit, View, Build, Openings, Help and more as
features add them), a toolbar with drawing tools, a floor selector and layout
buttons, the plan and 3D views, a side panel (Properties, Library, Layers) and
a status bar with hints and coordinates.

| Key | Action |
|---|---|
| V / W / D / N | Select, Wall, Door, Window tools |
| 1 / 2 / 3 / 4 | Plan, Split, 3D, Walk-through |
| Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z) | Undo / redo |
| Ctrl+N / Ctrl+O / Ctrl+S / Ctrl+Shift+S | New / open / save / save as |
| Ctrl+C / Ctrl+V / Ctrl+D / Ctrl+X / Ctrl+A | Copy / paste / duplicate / cut / select all |
| Delete | Delete the selection |
| Arrows (Shift) | Nudge the selection 1" (12") |
| R / Shift+R | Rotate the selection 90° clockwise / counter-clockwise |
| F / Shift+F | Flip a door's hinge side / swing direction |
| PageUp / PageDown | Floor up / down |
| Home | Fit the plan to the window |
| F1 | All keyboard shortcuts |
| Wheel, right/middle-drag, Space+drag | Zoom and pan the plan |

**Selecting:** click to select (Shift adds or removes). Drag a selected or
unselected item to move it. Drag from empty space to marquee-select: left to
right takes things entirely inside, right to left takes anything touched.
A single selection shows handles (wall ends, object rotate/resize); double-click
opens its properties.

**Walls:** with the Wall tool click to start, click for each corner, click the
first corner to close the room (or double-click / right-click / Esc to stop).
While drawing, type a length such as `12'6`, `150`, or `3.2m` and press Enter.
Walls snap to corners, to other walls, and to 15° angles (hold Shift for a free
angle). **Interior Wall** (I) draws with the plan's interior wall thickness.
The **Room** tool (in the Wall flyout) drags a rectangle of four walls;
**Room Divider** draws invisible walls that split rooms. Walls drawn across
other walls split them, and drawing over an existing wall doesn't duplicate
it. Drag a wall to move it (connected walls stretch), drag a corner to
reshape. Rooms are found automatically; select one to name it and set its
type. Room names travel with their walls when you move or rotate them.

**Doors and windows:** click on a wall to place. Drag to slide along the wall
(or onto a nearby wall); doors and windows never overlap each other. Styles,
sizes and sills are in the properties panel; the tool's defaults show in the
panel while the tool is active.

**Floors:** Build › Floors › Add Floor Above copies the exterior walls of the
floor below. The floor below shows faded under the plan. 3D shows every floor
with its floor structure; View › Show Levels Above Current hides upper floors.

**Library:** the Library tab lists objects by category with a search box.
Click an item, then click in the plan to place it (R rotates; near a wall it
backs onto the wall). Esc ends.

**Layers:** the Layers tab toggles each layer in 2D and 3D, and manages layer
sets (saved with the plan).

**Preferences** (Edit menu): units (feet-inches, inches, mm, cm, m), fraction
precision, snap grid, grid display, autosave. **Default Settings**: wall
thicknesses, ceiling height, floor thickness, door and window sizes, location
and north (saved with the plan, undoable).

**Walk-through:** click the 3D view, then W A S D to move, mouse to look,
Shift to run, Esc to release the mouse (Esc again to leave). Walls block you;
doors don't. You step onto floors up to 14" higher, and the plan follows the
floor you are on.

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
| `src/core/ui/` | Menu bar, toolbar, side panels, property fields, dialogs |
| `src/core/units.ts`, `prefs.ts`, `files.ts` | Units, user preferences, file access |
| `src/features/<name>/` | One folder per feature (walls, openings, rooms, levels, ...) |
| `electron/` | Desktop window and native open/save dialogs |
| `docs/ARCHITECTURE.md` | The contract for writing features |

Lengths are stored in inches.
