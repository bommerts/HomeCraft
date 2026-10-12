# Roadmap

Features planned for Open 3D House Designer. The app is modelled on Chief
Architect Premier X18: its feature set and its interface (menus, toolbars,
specification dialogs, view tabs, side windows, hotkeys). See
[docs/CHIEF-UI.md](docs/CHIEF-UI.md) for the interface specification.

## Done

### Basics

- [x] Walls drawn on a 2D plan, with angle and corner snapping and typed lengths
- [x] Clean corner joins between walls, and T-junctions
- [x] Doors and windows: drag to move, edit sizes, flip a door's hinge or swing
- [x] Automatic room detection with square footage
- [x] 3D orbit view ("dollhouse")
- [x] First-person walk-through where walls stop you, plus a mini-map
- [x] Undo and redo, `.house` files, autosave
- [x] Windows desktop app (Electron)
- [x] Chief Architect X18 interface: one menu bar (native in the desktop app),
      icon toolbars with flyouts and a Child Tool Palette, Tool Search, Edit
      Toolbar, right-click menus, view tabs and tiling, Library Browser,
      Project Browser, Active Layer Display Options, Specification dialogs
      with live 3D preview, searchable Default Settings, Chief hotkeys, dark mode

### Structure

- [x] Automatic roofs: hip, gable, Dutch gable, shed, gambrel, mansard, saltbox, flat; pitch and overhang settings; per-wall roof directives; manual roof planes
- [x] Roof extras: dormers, skylights, gutters and downspouts, fascia and soffit
- [x] Multiple floors, with stairs (straight, L, U, winder, spiral, curved), ramps, landings, railings and stairwell openings
- [x] Foundations: slab, crawlspace and basement, with footings, and piers
- [x] Ceiling types: flat, vaulted, cathedral, tray and coffered, with heights set per room
- [x] Framing for walls, floors and roofs, with 3D framing views and framing plans
- [x] Wall types made of layers (siding, sheathing, studs, drywall), plus railings and pony walls
- [x] Columns, beams and soffits
- [x] Decks, porches and patios

### Doors, windows and openings

- [x] A library of door and window types (hinged, French, sliding, pocket, bifold, barn, garage, casement, awning, hopper, double-hung, bay, bow, box...)
- [x] Trim and casing styles, sills and headers
- [x] Empty openings and arches

### Interiors

- [x] Furniture, appliances and fixtures library
- [x] Cabinets: base, wall, full-height, islands, vanities, countertops, backsplashes
- [x] Plumbing fixtures: toilets, tubs, showers, sinks
- [x] Room types with automatic labels (Kitchen, Bath and so on) and their own defaults
- [x] Moldings: baseboard, crown and chair rail
- [x] Fireplaces, with chimneys through the roof

### Materials and appearance

- [x] Materials and colors: paint, flooring, tile, siding, roofing, countertops (procedural textures)
- [x] A "material painter" for clicking any surface to apply a material (component, object, room and plan scopes)
- [x] Texture library, with the option to import your own

### Electrical, plumbing and HVAC

- [x] Outlets, switches and light fixtures, including automatic placement
- [x] Wiring connections from switches to lights
- [x] Plumbing and HVAC layouts

### 3D and rendering

- [x] Sun position by location, date and time, with shadow studies
- [x] Interior light sources that actually light the 3D view
- [x] Photo-realistic (path-traced) rendering
- [x] Saved camera views, and recorded walk-through videos
- [x] 360° panoramas and VR viewing
- [x] Cross-sections and elevations, inside and outside
- [x] Rendering techniques: standard, clay, glass house, technical illustration, line drawing, watercolor

### Construction drawings

- [x] Dimensions, both automatic and manual, plus temporary dimensions
- [x] Printable plans: layout sheets with title blocks and scale
- [x] Text, callouts, arrows and labels, and CAD drawing tools
- [x] Layers and layer sets to control what shows on each drawing
- [x] Door, window, room, cabinet, electrical and fixture schedules
- [x] Export to PDF

### Site and landscape

- [x] Terrain with elevations and slopes
- [x] Property lines (surveyor bearings), driveways, sidewalks and fences
- [x] Plants and trees library, with growth over time

### Estimating

- [x] Materials lists (lumber, drywall, roofing and so on)
- [x] Cost estimating from those lists, with CSV and Excel export

### File formats

- [x] DWG and DXF import and export (DWG through the free ODA File Converter)
- [x] OBJ, glTF, STL, COLLADA (for SketchUp) and USDZ export for 3D
- [x] IFC import and export for other building-design software
- [x] Plan templates and saved default settings

### Selling the app

- [x] Licensing and activation (offline-verified license keys; see docs/LICENSING.md)
- [x] Saved user preferences, such as feet-and-inches or metric units

## Still to do

- [ ] A Windows installer and auto-updates
- [ ] Replace the development license key pair with a production one before release
- [ ] Float side windows and toolbars (they dock left or right today)
- [ ] Verify DWG conversion with the ODA File Converter installed, and IFC files in Revit/ArchiCAD
- [ ] Split the main JavaScript bundle (about 3.9 MB) into smaller chunks
