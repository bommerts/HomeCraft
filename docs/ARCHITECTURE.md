# Architecture

Open 3D House Designer is a TypeScript + three.js app (Vite for the browser
build, Electron for the desktop shell). This document is the contract that
every feature module follows.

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
    ui/                menu bar, toolbar, side panels, dialogs, property fields
  features/
    index.ts           imports ./*/index.ts automatically (import.meta.glob)
    <feature>/index.ts one folder per feature; registers everything it adds
```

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
   up by id.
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
   (`app.prefs`) and imported textures (outside undo).
9. **No new runtime dependencies** without a strong reason. Prefer small
   self-written code (DXF/IFC/PDF writers, solar position...) over packages.

## Extension points (core/registry.ts)

| Register | What it adds |
|---|---|
| `registerFeature({id, init})` | one-time setup with the running `App` |
| `registerEntityType` | a selectable kind of thing (move/rotate/delete/copy/handles) |
| `registerProps` | property-panel sections for an entity type (or `'*'`) |
| `registerTool`, `registerToolGroup` | plan editing tools and toolbar groups |
| `registerCommand` | menu items with optional shortcuts |
| `registerLayer` | drawing layers (2D and 3D visibility, layer sets) |
| `registerDrawer` | 2D display-list output for a level |
| `registerSnapPoints` | extra snap targets |
| `registerBuilder3D` | 3D geometry, lights, walk-through blockers/surfaces |
| `registerFloorHoles` | holes cut in a level's floor (stairwells) |
| `registerPick3D` | handle clicks in the 3D view (material painter...) |
| `registerWallKind` | wall variants (railing, foundation, divider...) |
| `registerOpeningStyle` | door/window/opening styles (2D symbol + 3D model) |
| `registerRoomType` | room types and their defaults |
| `registerCatalogItem` | library objects (furniture, cabinets, fixtures, electrical, plants...) |
| `registerMaterial`, `registerTextureGenerator` | materials and procedural textures |
| `registerEstimator` | materials-list lines for estimating |
| `registerSchedule` | door/window/room/... schedules |
| `registerDefaultsSection`, `registerPrefsSection` | settings dialogs |
| `registerSidePanel`, `registerWorkspaceView` | panels and alternative workspaces |
| `registerMigration`, `registerNormalizer` | data defaults and consistency |

## Layers (ids)

Core: `walls`, `walls-ghost`, `doors`, `windows`, `rooms`, `room-labels`,
`objects`, `floors`, `ceilings`, `ground`. Features add their own (e.g.
`roof`, `stairs`, `cabinets`, `electrical`, `plumbing`, `hvac`,
`dimensions`, `text`, `framing`, `terrain`, `site`, `plants`, `cad`).

## Testing

- `npm run typecheck` — TypeScript, strict.
- `npm test` — Vitest unit tests (`*.test.ts` next to the code). Test pure
  logic (geometry, generators, writers, parsers) without a DOM.
- `npm run dev` — the browser build at http://localhost:5173 with
  `window.__app` (the App) for inspection in dev builds.
