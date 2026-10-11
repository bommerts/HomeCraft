# Open 3D House Designer

Draw a house in 2D and walk through it in 3D. Windows desktop app built with
TypeScript, [three.js](https://threejs.org/) and [Electron](https://www.electronjs.org/)
(all MIT-licensed).

## Run it

```bash
npm install
npm start          # builds, then opens the desktop app
npm run dev        # browser version with live reload at http://localhost:5173
```

## Using it

| Key | Action |
|---|---|
| V / W / D / N | Select, Wall, Door, Window tools |
| 1 / 2 / 3 / 4 | Plan, Split, 3D, Walk-through |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+S / Ctrl+O / Ctrl+N | Save / open / new |
| Delete | Delete the selected wall, door or window |
| F / Shift+F | Flip a door's hinge side / swing direction |
| Wheel, right-drag | Zoom and pan the plan |

**Walls:** click to start, click for each corner, click the first corner to close
the room (or double-click / Esc to stop). While drawing you can type a length such
as `12'6` and press Enter. Walls snap to corners, to other walls, and to 15° angles
(hold Shift for a free angle). Rooms are found automatically when walls enclose a space.

**Walk-through:** click the 3D view, then W A S D to move, mouse to look, Shift to
run, Esc to release the mouse (Esc again to leave). Walls block you; doors don't.

Plans save as `.house` files (JSON). Work is also autosaved between sessions.

## Code map

| File | What it does |
|---|---|
| `src/model.ts` | Walls, doors, windows, undo/redo, the sample house |
| `src/geometry.ts` | Wall corner joins and room detection |
| `src/plan2d.ts` | 2D plan drawing and editing tools |
| `src/view3d.ts` | 3D model, orbit camera, walk-through and collision |
| `src/main.ts` | Toolbar, properties panel, files, keyboard shortcuts |
| `electron/` | Desktop window and native open/save dialogs |

Lengths are stored in inches.
