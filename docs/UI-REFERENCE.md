# User interface reference

This is the spec for the Open 3D House Designer interface. Its menus, toolbars,
hotkeys and workflows follow the conventions of Chief Architect Premier X18,
so that people who know that product feel at home. The icons, text and code are
written for this project. Chief Architect is a trademark of Chief Architect, Inc.;
this project is not affiliated with or endorsed by Chief Architect, Inc.

The work is split into parallel pieces (see
[§11](#11-implementation-split)). Every command, tool, tool group, side panel
and workspace view we have today is placed somewhere in this structure.
[Appendix A](#appendix-a-every-registered-id-and-where-it-goes) lists all 351
of them and was checked by a script against the live registries.

## 0. How to read this document

**Source tags.** Each statement carries one of these tags:

| Tag | Meaning |
|---|---|
| **[M p.N]** | Read in the *Chief Architect Premier X18 Reference Manual*, page N. |
| **[T]** | Read in the X18 *Tutorial Guide*. Its "Hotkeys used in this chapter" boxes list some default hotkeys. |
| **[H]** | Read in X18's installed default hotkey file (`Hotkeys/UserHotkeys.xml`), joined by key with Chief's public default-hotkey list for the command names. The complete list of default keys (§5.1). |
| **[N]** | Read in the X18 new-features list, changelog or update notes. |
| **[I]** | **Inferred.** Not stated in the texts we have. It comes from familiarity with the Chief X-series UI (screenshots, earlier versions) or is a design decision made here. Check it against the running product when you can. Where an [I] item is a *decision* rather than a recollection, it says so. |

The manual describes *what* each item does and *which menu it lives in*. It
does **not** print the full menu order, the default toolbar layout or a
complete hotkey table, because those appear only as screenshots. Menu and
toolbar **order** below is therefore [I] unless an item is marked otherwise.
The **membership** of each menu is [M]. Every item was found as a
`Menu> Submenu> Item` path in the manual.

**Mapping notation** (used in §2, §3 and §4):

- `→ file.save` means one of our existing command ids (or tool ids) implements the item.
- `→ OURS` marks one of our features that has no Chief equivalent, placed where Chief would naturally put it.
- `MISSING (cheap: …)` means we lack the item and it can be built with existing APIs in about a day or less. The note says how.
- `MISSING (skip)` means we lack it and will not build it now. The item is still shown, greyed out, so the menus *look* like Chief's (see the §2 rule).

**Names used throughout**

- *Tab* means a view window in the tabbed document area (Chief: "view window").
- *Side window* means a dockable panel (Chief: Library Browser, Project Browser, …).
- *Parent button* means a toolbar button with a blue triangle that opens a family of *child tools*.
- *Edit Toolbar* means the selection-dependent toolbar above the status bar.

---

## 1. Program window anatomy and default arrangement

### 1.1 Default arrangement (Windows, Default Toolbar Configuration)

```
┌───────────────────────────────────────────────────────────────────────────────────────┐
│ [icon] Chief-style title: "Sample House - [Floor Plan: Working Plan View] - Open 3D…" _ □ X │ title bar (native)
├───────────────────────────────────────────────────────────────────────────────────────┤
│ File Edit Build Terrain CAD Tools 3D View Window Library Account Help                  │ menu bar
├───────────────────────────────────────────────────────────────────────────────────────┤
│ ⋮ [Std: New Open Save Print | Undo Redo | Cut Copy Paste] [View: Zoom…Fill…] [Floor ▼▲] │ toolbar row 1
│   [3D: Camera▸ Overview▸ Section▸] [Layout] [Snaps] [Plan View ▼]   [🔍 Tool Search  ] │
├───────────────────────────────────────────────────────────────────────────────────────┤
│ ⋮ [Select] [Wall▸ Rail▸ Cabinet▸ Door▸ Window▸ Stairs▸ Roof▸ Floor▸ Framing▸ Elec▸]    │ toolbar row 2
│   [Dimension▸ Text▸ CAD▸] [Painter▸] [Library] [Layers]                                 │
├──────┬──────────────────────────────────────────────────────────┬─────────────────────┤
│Child │ [▣ Floor Plan ×][▣ Camera 1 ×][▣ Overview ×] ◂ ▸          │ Library Browser |   │ ← tabs
│Tool  │                                                          │ Project Browser     │
│Palet-│                 active view window                        │ (tabbed, docked     │
│te    │                 (plan / 3D / elevation / layout /         │  right)             │
│(left,│                  materials list)                          │                     │
│ when │                                                          │                     │
│ that │                                                          │                     │
│ mode)│ ⤡ axes indicator (bottom-left)                           │                     │
├──────┴──────────────────────────────────────────────────────────┴─────────────────────┤
│ Edit Toolbar: [Next][Open][Copy/Paste][Delete][Transform][Multi Copy]… (blank if none)  │ edit toolbar
├───────────────────────────────────────────────────────────────────────────────────────┤
│ Active status / tool hint …… │ Floor 1 │ Layer: Walls │ X 23' 4" Y 10' 2" Z 0" │ 1342×812 │ status bar
└───────────────────────────────────────────────────────────────────────────────────────┘
                                                              toast ⇢ bottom-right corner
```

The pieces, top to bottom:

1. **Title bar.** Native window frame [I]. In Electron keep `frame: true` (Windows) and set the title from the active tab: `<Document> - [<view type>: <view name>] - Open 3D House Designer` [I]. Chief names the document and the view type, or the saved view's name if it has one, in every view window's title and tab [M p.181].
2. **Menu bar** directly below the title bar [M p.18]. Items with an icon on the left also have a toolbar button. Default hotkeys are shown right-aligned [M p.18]. A submenu shows an arrow on its right [M p.18].
3. **Toolbars** are docked at the top in **two rows** in the Default configuration [I]. Toolbars belong to *view types*: the toolbars in a plan view differ from those in a camera view, a layout or a Materials List [M p.158]. A tool that cannot be used in the current view is drawn pale grey [M p.158]. Every toolbar has a dotted grab bar on its left and can be docked to any side or floated [M p.161]. The button size defaults to 20 px [M p.160]. See §3.
4. **Child Tool Palette.** A side window docked on the **left** by default [M p.158]. It shows the child tools of the last parent button pressed. It applies only when Preferences > Appearance > Toolbars is set to *Child Tool Palette*. The other mode is *Drop Down*, where an arrow beside a parent button opens a list [M p.125]. **Decision [I]:** ship *Child Tool Palette* as the default and support both.
5. **View tab bar.** A row of tabs above the active view [M p.181] (§1.3).
6. **Side windows.** Library Browser and Project Browser are docked **right** and share one tabbed window [M p.54, p.990][T]. Active Layer Display Options and Action History dock right when opened [M p.211, p.317]. See §1.4.
7. **Edit Toolbar.** Docked at the **bottom, just above the Status Bar**. It is blank when nothing is selected [M p.159].
8. **Status Bar** across the bottom [M p.25] (§1.6).
9. **Toast notifications** appear in the **bottom-right corner** of the program window. Each toast has buttons on its right to open it as a message box or close it. Some toasts have a "Do not show this message again" check box under Expand [M p.27].
10. **Coordinate indicators.** The *Floating Axes Indicator* is always at the lower-left of a view window. Fixed axes and the origin crosshair are optional [M p.176].

### 1.2 Toolbar rows (default contents, left to right)

The full button list with icons is in §3. Summary:

| Row / location | Contents (left → right) [I unless noted] |
|---|---|
| Row 1, top | **Standard:** New Plan, Open Plan, Save, Print · **Edit:** Undo, Redo, Cut, Copy, Paste, Delete · **View/Zoom:** Zoom, Zoom In, Zoom Out, Undo Zoom, Fill Window, Fill Window Building Only, Pan Window · **Floor:** Down One Floor, Change Floor/Reference (shows "Floor 1"), Up One Floor, Reference Display · **3D:** Camera ▸, Overview ▸, Cross Section/Elevation ▸ · **Layout:** Send to Layout · **Snaps:** Object Snaps, Angle Snaps, Grid Snaps · **Saved Plan View** drop-down [M p.159] · *(right-aligned)* **Tool Search** field [M p.19] |
| Row 2, top | **Architectural:** Select Objects, Wall ▸, Railing and Deck ▸, Cabinet ▸, Door ▸, Window ▸, Stairs ▸, Roof ▸, Floor ▸, Framing ▸, Electrical ▸ · **Annotation:** Dimension ▸, Text ▸, CAD ▸ · **Materials:** Material Painter ▸ · **Side-window toggles:** Library Browser, Project Browser, Active Layer Display Options |
| Left | Child Tool Palette (side window, see above) [M p.158] |
| Bottom | Edit Toolbar [M p.159] |
| 3D tab, replaces row 2 | **3D navigation:** Mouse-Orbit, Mouse-Pan, Mouse-Dolly, Mouse-Tilt (on by default in 3D views [M p.1160]), Rendering Technique ▸, Material Painter ▸, Walkthrough ▸ |
| Layout tab, replaces row 2 | Page Down / page number / Page Up, Layout Box tools, Text, Dimension, CAD |
| Terrain configuration | Terrain toolbar (switched with the Toolbar Configuration buttons) [M p.160, p.1307] |

### 1.3 View tabs (tabbed document interface)

- Chief opens view windows as **tabs by default** [M p.181]. Each tab shows an **icon for its view type** (the same icons as in the Project Browser), the **file name, view type and view name**, and a **close ×** [M p.181].
- Hovering a tab shows the full path of the file [M p.181].
- Click a tab to activate it. **Middle-click a tab to close it** [M p.15, p.187]. Tabs can be reordered by dragging. When the tabs overflow, left and right **scroll arrows** appear [M p.181].
- **How views open as tabs:**
  - A new plan opens a **Floor Plan** tab (unsaved "Plan View", or the last Saved Plan View) [M p.177].
  - Every 3D tool opens a **new tab**: Full Camera, Overview, Cross Section/Elevation, Wall Elevation, Auto Elevations. Full Camera and Cross Section/Elevation are *drawn* in plan view (click-drag a line of sight) and the tab opens when you release the mouse [M p.1151]. Overviews open immediately [I].
  - A **Layout** is a separate document and opens as its own tab [M p.175].
  - **Materials Lists** and **CAD Details** are also view windows, so they open as tabs [M p.17].
  - Double-clicking an item in the Project Browser opens its view as a tab [M p.55].
- **Window menu** [M p.181–184]:
  - **Tile Horizontally**, and **Tile Vertically** (Shift+F6). Tiling orders views from most to least recently active, starting top or left.
  - **Tab Windows** ends tiling. Double-clicking the program window's title bar also ends it [M p.182].
  - Dragging a tab or title bar into part of the drawing area docks it there, tiled.
  - Dragging a tab **completely out** of the window creates a **second program window** with its own menus and toolbars [M p.182]. MISSING (skip for v1). In Electron it would need a second `BrowserWindow` sharing the store.
- **Switching views:**
  - **Swap Views** (F7) toggles between the two most recent views.
  - **Select Next Tab** / **Select Previous Tab** are Ctrl+Tab and Ctrl+Shift+Tab.
  - The bottom of the Window menu lists the open views with a check mark beside the active one. With more than 8 open, **More Windows…** opens a Select Window dialog [M p.182–183].
  - X18 adds a **Select Current Tab** toolbar drop-down listing all open views [N].
- **Closing:** Ctrl+W or Ctrl+F4 closes the active view. File > Close All 3D Views and File > Close All Views close many at once [M p.187].
- **How this replaces our layouts:**
  - Our layout `split` becomes *Window > Tile Vertically* of a Floor Plan tab and a 3D tab.
  - `3d` becomes a Perspective Full Overview tab.
  - `walk` becomes a Full Camera tab.
  - `layout` becomes a Layout tab.
  - `plan` becomes the Floor Plan tab.
  - The workspace views `layout` and `materials-list` become tabs. See Appendix A.

### 1.4 Side windows and their defaults

General behaviour [M p.17]:

- Side windows can be docked to any edge or floated.
- **Several side windows docked at one location share a window**, either as **tabs** (drag one on top of another until it highlights) or **tiled** (drag towards one edge).
- To undock: use the title-bar **Undock** button or drag the title bar out. Double-clicking the title bar re-docks the window at its last location.
- Holding Ctrl while dragging prevents docking.
- Preferences > Dialogs/Side Windows controls *Side Window Drag Docking* and, per window, *Top/Bottom docking* [M p.128].
- Preferences > Reset Options > **Restore Side Windows** resets them [M p.128].
- Every side window opens and closes from the **View** menu and from its toolbar button [M p.17].

| Side window | Default dock | Visible at first launch | Notes |
|---|---|---|---|
| **Library Browser** | right [M p.990] | **yes**, tabbed with the Project Browser [T][I] | Ctrl+L toggles it [M p.990] |
| **Project Browser** | right [M p.54] | **yes**, tab beside Library [T] | File > Show in Project Browser selects the active view [M p.54] |
| **Child Tool Palette** | left [M p.158] | yes in Child-Tool-Palette mode [I] | View > Tool Palette; Settings button: Fit Palette / Grid View / List View / Maintain Width [M p.159] |
| **Active Layer Display Options** | right [M p.211] | no [I] | View > Active Layer Display Options |
| **Action History** | right [M p.317] | no | View > Action History. MISSING (cheap: list of undo-stack labels, click to roll back) |
| **Walkthrough Preview** | right | no | View > Walkthrough Preview, 3D > Walkthroughs, Edit Toolbar on a path (cameras/preview.ts) |
| *Object Properties* (OURS) | right, tabbed with the others | **no** | Our current Properties panel, kept as an optional side window. Chief edits objects through Specification dialogs (§8) |

### 1.5 Edit Toolbar placement

The Edit Toolbar sits **at the bottom of the program window, just above the
Status Bar**. It has buttons only while something is selected. The buttons
depend on the type of object selected, the view, and *how* it was selected
[M p.159, p.257]. You cannot add or remove its buttons [M p.161]. When a
Painter tool is active, the Painter scoping modes appear on it [M p.305].
Contents are in §4.

### 1.6 Status Bar fields (left → right)

What it reports is [M p.25, p.124]. The order and which fields show by default are [I].

| # | Field (Preferences > Appearance > Status Bar) | Content | Default |
|---|---|---|---|
| 1 | **Active Status** (stretches) | Hover help for a toolbar button, menu item or edit handle. Otherwise the active tool's name, a short description and its hotkey. Otherwise the selected object's type, or "N objects selected". While drawing: length and angle ("Length 13' 6", Angle 180°"). In the Library Browser: the selected item's information. 3D surface count [M p.25, p.124]. | on |
| 2 | **Floor Level / Layout Page** | "Floor 1" or "Page 3" | on |
| 3 | **Object Layer** | Layer of the selection, or "Multiple Values" | on |
| 4 | **Object Drawing Group** | Drawing group of the selection | off [I] |
| 5 | **Coordinates** | X, Y, Z of the pointer, using the dimension number format | on |
| 6 | **View Window Size** | Width × height in pixels | off [I] |
| 7 | **Render Status** | "Rendering" / "Finished Rendering" / "N samples" in ray-traced views | on in 3D [I] |
| 8 | **Screen Redraw Time** | Seconds per redraw | off [I] |

Status Bar text **also reports the description of the edit handle under the
pointer** [M p.24], and pressing **F1** over a button, menu item, selected
object or edit handle opens Help on that topic [M p.33].

### 1.7 Pointer (cursor) and interface toggles

- The pointer shows the **active tool's icon**. Select Objects is a **white arrow**. A Cabinet tool shows a **base cabinet with a small cross** [M p.16]. **Decision [I]:** generate cursors from the tool's toolbar icon at 16 px with a crosshair hotspot.
- **Behaviour icons follow the pointer** whenever a non-default behaviour is on: Angle Snaps off, Alternate, Move, Resize, Concentric, Fillet, Connect CAD Segments off, Rotate/Resize About Current Point. They also flag a bad wall connection, an irregular wall angle and a reversed wall [M p.16].
- **Toggles:** an active tool or a toggle that is on shows a **small check mark at the lower right of its toolbar icon**, and its menu icon looks the same [M p.14, p.158].

---

## 2. The menu bar

**Top-level order:** **File · Edit · Build · Terrain · CAD · Tools · 3D · View · Window · Library · Account · Help**. (Our app omits Account: it has no licensing or online account.)

- All twelve menus exist [M]. Each is used as a `Menu>` path prefix in the manual: File 126×, Build 158×, Tools 138×, Edit 95×, CAD 91×, 3D 86×, View 52×, Terrain 38×, Window 23×, Library 10×, Help 9×, Account 5×.
- The order is [I]. It follows the long-standing Chief/Home Designer sequence `File Edit Build Terrain CAD Tools 3D View Window Help`, with Library and Account inserted before Help. (`ca-x18-reference.md` lists `… Tools, 3D, CAD, View …`. If a screenshot settles it, change only `MENU_ORDER`.)
- On macOS the app menu ("Open 3D House Designer") comes first and holds About, Preferences and Quit [M p.123].

**Rules for Agent A**

- Our menu bar must contain exactly these menus. `Openings`, `Interior`, `Electrical`, `Site` and `Annotate` disappear: their items move to the places shown.
- Show `MISSING (skip)` items **disabled** (greyed) so the menus look like Chief's. Hide only items marked *hidden*. `MISSING (cheap)` items are disabled until someone builds them.
- Each item shows its toolbar icon on the left, if it has one [M p.18, p.125] (Preferences > Appearance > Menus > Show Icons). The hotkey is right-aligned. A submenu shows ▸.
- Separators are shown as `———`.
- Hotkeys in **bold** are Chief defaults confirmed in [M]/[T]/[H]. Others are [I] or ours. §5.1 is the complete default list.

### 2.1 File

| Item | Hotkey | Mapping |
|---|---|---|
| Dashboard | | MISSING (cheap: start page tab with New / Open / Recent / Sample buttons) |
| ——— | | |
| New Plan | Ctrl+N [I] | → `file.new` |
| New Layout | | MISSING (cheap: opens an empty Layout tab; the layout feature already stores sheets) |
| New Project | | MISSING (skip: Chief Project Management) |
| Templates ▸ New Plan From Template… | | → `templates.new` |
| Templates ▸ Save as Template… | | → `templates.save` |
| Templates ▸ Save Defaults as My Defaults | | → `templates.saveDefaults` (OURS) |
| Templates ▸ New Layout From Template… | | MISSING (skip) |
| Open Plan… | Ctrl+O [I] | → `file.open` |
| Open Layout… | | → `layout.open`, `view.layout` (layouts live inside the .house file, so this opens the Layout tab) |
| Open Recent Documents ▸ (files) · Clear Recent Documents · Clear Pinned Documents | | MISSING (cheap: keep the last 10 paths in prefs) |
| Download Sample Plans | | → `file.sample` (relabel **Open Sample Plan**) |
| ——— | | |
| Close View | **Ctrl+W**, **Ctrl+F4** [M p.187] | → `cameras.exitView`, generalised to close the active tab |
| Close All 3D Views | | MISSING (cheap: close every camera, overview and elevation tab) |
| Close All Views | | MISSING (cheap) |
| ——— | | |
| Save | **Ctrl+S** [M p.70][T] | → `file.save` |
| Save As… | (none: Ctrl+Shift+S is Build Framing [H]) | → `file.saveAs` |
| Save Thumbnail Image | | MISSING (skip) |
| Backup Entire Plan… | | MISSING (cheap: save a copy with embedded textures) |
| Manage Auto Archives… | | MISSING (cheap: list the autosave snapshot(s) and restore) |
| Back Up and Restore ▸ | | MISSING (skip) |
| ——— | | |
| Import ▸ | | see below |
| Export ▸ | | see below |
| Export Materials List… | | → `estimating.export` |
| ——— | | |
| Send to Layout | **Ctrl+U** [T] | → `layout.addPlan` (plan tab), `layout.add3d` (camera tab) |
| Show in Project Browser | | MISSING (cheap: reveal the active view in the Project Browser tree) |
| ——— | | |
| Print ▸ Print… | Ctrl+P [I] | → `layout.print` |
| Print ▸ Print Preview | | MISSING (cheap: = View > Drawing Sheet + line weights) |
| Print ▸ Print Image… · Drawing Sheet Setup… · Customize Sheet Sizes… · Center Sheet · Clear Printer Info | | MISSING (skip; Drawing Sheet Setup is cheap later) |
| ——— | | |
| View File Information… | | MISSING (cheap: counts of walls, rooms, objects, file size) |
| ——— | | |
| Exit | Alt+F4 (system) | Electron `app.quit()`; hidden in the browser build |

**File > Import ▸**

| Item | Mapping |
|---|---|
| Import Drawing (DWG/DXF)… | → `cad.import` |
| Import IFC (BIM)… | → `ifc.import` (OURS, Chief has no IFC; placed right after Import Drawing) |
| Import PDF… | MISSING (skip) |
| Import Picture… | MISSING (cheap: image as a scalable CAD underlay object) |
| Import 3D Symbol… | MISSING (cheap: three.js OBJ/GLTF loaders into a library object) |
| Import Texture as Material… | → `materials.import` (OURS) |
| Import Backdrop… | MISSING (skip) |
| Import Metafile… · Import Line Styles… · Import Patterns… | MISSING (skip) |
| Terrain Data… | → `site.importTerrainData` (CSV, TXT, XYZ and P,N,E,Z,D points) |
| GPS Data… · Import Room Planner File… · Import Chief As-Built File… | MISSING (skip) |
| Import Settings… | → `templates.importDefaults` |
| Legacy Settings Import ▸ | MISSING (skip) |
| Hotkeys… | MISSING (cheap, with Customize Hotkeys) |

**File > Export ▸**

| Item | Mapping |
|---|---|
| Export Drawing ▸ Current View… / All Floors… | → `cad.exportDxf` |
| Export IFC (BIM)… | → `ifc.export` (OURS) |
| Export PDF… | → `layout.exportPlanPdf` (plan tab), `layout.exportSheetsPdf` / `layout.exportSheetPdf` (layout tab: one dialog with All Pages / Current Page) |
| Export Picture… | → `cad.exportPlanImage` (plan tab), `cad.export3dImage` / `rendering.saveImage` (3D tab; merge into one dialog) |
| Export Metafile… | MISSING (skip) |
| 3D Model ▸ (3DS / COLLADA / STL / 3D DWG/DXF in Chief) | → `cad.export3d` (one dialog; our extra formats glTF/OBJ/USDZ are OURS) |
| Export 360 Panorama… | → `cameras.panorama` |
| Export Chief Architect 3D Viewer File… | MISSING (skip) |
| Export All Wall Framing… · Thermal Envelope Data… | MISSING (skip) |
| Hotkeys… | MISSING (cheap) |

### 2.2 Edit

| Item | Hotkey | Mapping |
|---|---|---|
| Undo | **Ctrl+Z** [M p.316] | → `edit.undo` |
| Redo | **Ctrl+Y** [M p.316] | → `edit.redo` (Ctrl+Shift+Z stays a silent alias) |
| ——— | | |
| Cut | **Ctrl+X** [M p.198] | → `edit.cut` |
| Copy | **Ctrl+C** [M p.198] | → `edit.copy` |
| Paste ▸ Paste | **Ctrl+V** [M p.198] | → `edit.paste`. Chief enters *Paste mode*: you then click where to paste [M p.198]. Match this. |
| Paste ▸ Paste Hold Position | **Ctrl+Alt+V** [H] (the tutorial shows Alt+Shift+V, which X18's file gives to Paste Special) | → `edit.pasteHold` |
| Paste ▸ Paste Special… | **Alt+Shift+V** [H] | MISSING (skip; greyed as `edit.pasteSpecial`) |
| Paste ▸ Duplicate | (none: Ctrl+D is Make Parallel/Perpendicular [H]) | → `edit.duplicate` (OURS) |
| Delete | **Delete** [M p.170] | → `edit.delete` |
| Delete Objects… | | MISSING (cheap: dialog of object categories and a scope (room / floor / all) → `entityTypes.remove`) |
| ——— | | |
| Select All | **Ctrl+A** [M p.261] | → `edit.selectAll` |
| Select Objects | **Space** [M p.258][T] | → tool `select` |
| Edit Area ▸ Edit Area · Edit Area Visible · Edit Area (All Floors) · Edit Area (All Floors) Visible | | MISSING (cheap without wall cutting: a marquee that selects all types; skip cutting) |
| Stretch CAD | | → tool `edit-stretch-cad`: drag a rectangle through the CAD, then drag its Move handle; points inside move |
| ——— | | |
| Edit Behaviors ▸ Default · Alternate · Move · Resize · Concentric · Fillet · ——— · Connect CAD Segments · Rotate/Resize About Current Point | | MISSING (cheap for Default / Alternate / Move; skip the rest). See §6. |
| Arc Creation Modes ▸ Free Form Arc · Center/Radius/End · Start/End/On Arc · Start/Tangent/End · Arc About Center | | → `cad.arcMode.free\|center\|startEndOn\|tangent\|about` (preference `arcCreationMode`, Free Form by default; CAD > Arcs > Draw Arc follows it) |
| Snap Settings ▸ Object Snaps · Angle Snaps · Grid Snaps · Bumping/Pushing (each lists its hotkey on the right [M p.190]) | Grid **Ctrl+F9** [M p.194][H] (the tutorial names F10 for Angle Snaps; X18's file has no F10 key) | MISSING (cheap: global toggles fed into `SnapOptions`; also add toolbar toggles) |
| ——— | | |
| Find/Replace Text… | | → `edit.findReplace` (text, callouts, markers, notes, schedules, revision clouds and dimension text) |
| Replace Fonts… · Start Dictation (Mac) | | MISSING (skip) |
| ——— | | |
| Default Settings… | | → `edit.defaults` (§8.3) |
| Reset to Defaults… | | → `templates.resetDefaults` [M p.118] |
| Preferences… | | → `edit.prefs` (Windows: Edit menu; macOS: app menu [M p.123]) |

### 2.3 Build

The order of the submenus is [I]. Plumbing and HVAC is OURS: Chief has no MEP
drawing tools, so it goes right after Electrical.

| Item | Mapping |
|---|---|
| **Wall ▸** | |
| Straight Exterior Wall | → `wall` |
| Straight Interior Wall | → `interior-wall` |
| Straight Foundation Wall | → `foundation-wall` (concrete wall with a footing; Wall Specification > Foundation) |
| Straight Slab Footing · Straight Pony Wall · Straight Glass Pony Wall | MISSING (skip) |
| Straight Glass Wall | MISSING (cheap: wall kind using a single glass layer) |
| Straight Half-Wall | MISSING (cheap: `railing` with style Solid at 36") |
| Room Divider | → `divider` |
| ——— Curved Exterior / Interior / Foundation / Pony / Half-Wall | MISSING (skip: curved walls) |
| ——— Polygon Shaped Room… | MISSING (cheap: dialog (sides, size) → `addWall` loop) |
| Rectangular Room | → `room-rect` (OURS, next to Polygon Shaped Room) |
| Wall Hatching · Wall Material Region | MISSING (skip) |
| Fix Wall Connections | MISSING (cheap: join wall ends within 3" with `moveJoint`) |
| CAD to Walls | → `cad.toWalls` |
| ——— Define Wall Types… | → `wallTypes.edit` |
| **Railing and Deck ▸** | |
| Straight Railing | → `railing` |
| Straight Deck Railing | → `deck-railing` (the room it encloses becomes a Deck room; each segment a railing, open edge, gate or steps) |
| Polygon Shaped Deck… | → `deck` (drag or click an outline: a Deck room bounded by Deck Railing) |
| Porch | → `porch` (OURS: a Porch room bounded by Deck Railing, posts to a beam, covered by the automatic roof) |
| Curved Railing · Curved Deck Railing | MISSING (skip) |
| **Fencing ▸** Fencing · Curved Fencing | → `site-fence` · MISSING (skip) |
| **Door ▸** | |
| Hinged Door | → `door` (also `dwl.place.hinged`) |
| Doorway | → `opening` (also `dwl.place.cased-opening`) |
| Sliding Door | → `sliding-door` (also `dwl.place.door-sliding-2`, `dwl.place.door-bypass`) |
| Pocket Door | → `dwl.place.door-pocket` |
| Bifold Door | → `dwl.place.door-bifold-2` |
| Garage Door | → `garage-door` (also `dwl.place.door-garage-16`) |
| Fixed Door | → `dwl.place.door-fixed` |
| Barn Door | → `dwl.place.door-barn` |
| Shower Door | → `dwl.place.door-shower` |
| **Window ▸** | |
| Window | → `window` (also `dwl.place.double-hung`) |
| Bay Window | → `bay-window` (also `dwl.place.window-bay`) |
| Box Window | → `dwl.place.window-box` |
| Bow Window | → `bow-window` (also `dwl.place.window-bow`) |
| Pass-Through | → `dwl.place.opening-pass-through` |
| Wall Niche | → `dwl.place.window-niche` |
| **Cabinet ▸** | |
| Base Cabinet | → `cabinet-base` |
| Wall Cabinet | → `cabinet-wall` |
| Full Height Cabinet | → `cabinet-tall` |
| Island Cabinet · Vanity Cabinet | → `cabinet-island`, `cabinet-vanity` (OURS) |
| Cabinet Filler · Wall Filler · Full Height Filler | → `cabinet-filler`, `wall-filler`, `tall-filler` (3" fillers; gaps up to 3" also get automatic fillers) |
| Soffit | → `soffit` |
| Shelf · Partition | → `shelf`, `partition` |
| Custom Countertop · Custom Counter Hole · Custom Backsplash | → `custom-countertop`, `counter-hole`, `custom-backsplash` (drag a rectangle or click; backsplash: drag along a wall in plan) |
| **Stairs ▸** | |
| Draw Stairs | → `stair` |
| Straight Stairs | → `stair-straight` (click: full-height stair, or up to a nearby landing) |
| L-Shaped Stairs | → `stair-l` |
| U-Shaped Stairs | → `stair-u` |
| Curve to Left · Curve to Right | → `stair-curved` |
| Landing | → `landing` |
| Ramp | → `ramp` |
| Winder Stairs · Spiral Stairs | → `stair-winder`, `stair-spiral` (OURS) |
| **Roof ▸** | |
| Build Roof… (**Ctrl+R** [T]) | → `roofs.build` |
| Rebuild Roof | → `roofs.rebuild` (OURS) |
| Auto Rebuild Roofs | → `roofs.autoRebuild` |
| ——— Roof Plane | → `roof-plane` |
| Ceiling Plane | → `roof.ceilingPlane` (ceilings feature: baseline + extent, followed by rooms without a flat ceiling) |
| Gable/Roof Line | MISSING (cheap if the roofs feature exposes a per-wall gable flag) |
| Tray Ceiling Polyline | → `ceilings.tray` (room-based) |
| Skylight | → `skylight` |
| Roof Hole | MISSING (skip) |
| Auto Dormer · Auto Floating Dormer | → `dormer` |
| ——— Edit All Roof Planes… | MISSING (cheap: select all roof planes and Open Object) |
| Delete Roof Planes | → `roofs.deleteAuto` |
| Delete Ceiling Planes | → `roof.deleteCeilingPlanes` |
| **Floor ▸** | |
| Build New Floor… | → `levels.addAbove` |
| Insert New Floor… | → `levels.addBelow` |
| Exchange With Floor Above · Exchange With Floor Below | MISSING (cheap: swap levels and restack) |
| Delete Current Floor | → `levels.delete` |
| Floor Defaults… (Chief: double-click the Floor parent button, or Default Settings > Floors and Rooms) | → `levels.settings` |
| ——— Build Foundation… | → `foundation.build` |
| Auto Rebuild Foundation | → `foundation.auto` (OURS toggle) |
| Select Foundation | → `foundation.select` (OURS) |
| Delete Foundation | → `foundation.delete` |
| ——— Floor/Ceiling Hole · Floor Material Region | MISSING (skip) |
| Rebuild Walls/Floors/Ceilings | MISSING (cheap: re-normalise and rebuild 3D) |
| **Framing ▸** | |
| Build Framing… | → `framing.settings` |
| Build All Framing | MISSING (cheap: same call with every type checked) |
| Framing Plan View | → `framing.plan` (OURS) |
| ——— Joist · Rafter · Roof Beam · Blocking · General Framing · Bearing Line · Joist Direction · Roof Truss · Floor/Ceiling Truss · Girder Truss · Framing Reference Marker | MISSING (skip) |
| Floor/Ceiling Beam | → `beam` |
| Post | → `column` |
| **Electrical ▸** | |
| Outlet (110V) | → `outlet` |
| 220V Outlet · GFCI Outlet | MISSING (cheap: outlet variants) |
| Switch | → `switch` |
| Light | → `light` |
| Rope Light | MISSING (skip) |
| Electrical Connection | → `wire` |
| ——— Auto Place Outlets | → `electrical.autoOutlets` |
| Auto Place Lights | → `electrical.autoLights` (OURS) |
| Delete Electrical Connections on This Floor | → `electrical.deleteWiring` (OURS) |
| **Plumbing and HVAC ▸** (OURS) | |
| Pipe | → `pipe` |
| Cold Water Pipe · Hot Water Pipe · Drain Pipe · Vent Pipe · Gas Pipe | → `plumbing.draw.cold`, `.hot`, `.drain`, `.vent`, `.gas` |
| Duct | → `duct` |
| Supply Duct · Return Duct · Flex Duct | → `hvac.draw.supply-duct`, `.return-duct`, `.flex-duct` |
| ——— Connect Fixtures… | → `plumbing.connect` |
| Connect Registers… | → `hvac.connect` |
| Remove Auto-Routed Pipes | → `plumbing.removeAuto` |
| ——— Plumbing and HVAC Defaults… | → `plumbing.defaults` (Default Settings > Plumbing and HVAC; also the family's double-click) |
| **Trim ▸** Molding Line · Molding Polyline · Corner Boards · Quoins · Auto Place Corner Boards · Auto Place Quoins · Replace Moldings | MISSING (skip) |
| **Slab ▸** Slab · Slab Hole · Slab With Footing · Round Pier · Square Pad | → `slab` · `slab-hole` · `slab-with-footing` · `pier-round` · `pad-square` |
| **Slab ▸** Patio Slab | → `patio` (OURS) |
| **Fireplace** (legacy masonry tool [M p.756]) | → `fixtures.place.fx-fireplace-masonry` |
| **3D Solid ▸** · **Distributed Object** · **Image ▸** | MISSING (skip) |

### 2.4 Terrain

These items are the Terrain Toolbar Configuration's parent tools [M p.1307]. The order is [I].

| Item | Mapping |
|---|---|
| Create Terrain Perimeter | → `site-terrain-perimeter` (one step: fitted to the house and site objects; with a terrain, draws a replacement polygon) |
| Terrain Specification… | → `site.terrainSpec` (greyed without a terrain) |
| Build Terrain | → `site.buildTerrain` (tool `site-build-terrain` is the same action) |
| Clear Terrain | → `site.clearTerrain` (`site.deleteTerrain` is kept as an alias; both only hide the generated contours and 3D surface) |
| Show Contours | → `site.showContours` (OURS toggle) |
| ——— **Elevation Data ▸** Elevation Point | → `site-elev-point` |
| Elevation Line · Elevation Spline · Elevation Region · Terrain Break | → `site-elev-line`, `site-elev-spline`, `site-elev-region`, `site-terrain-break` |
| **Modifier ▸** Hill · Valley · Raised Region · Lowered Region · Flat Region | → `site-hill`, `site-valley`, `site-raised`, `site-lowered`, `site-flat` |
| **Terrain Feature ▸** Polyline Feature · Round Feature · Kidney Shaped Feature · Terrain Hole | → `site-patio`, `site-feature-round`, `site-feature-kidney`, `site-hole` |
| **Garden Bed ▸** Polyline · Round · Kidney Shaped | → `site-garden-bed`, `site-garden-bed-round`, `site-garden-bed-kidney` |
| **Grass Region ▸** · **Water Feature ▸** (ponds) · **Stepping Stones ▸** | → `site-grass*`, `site-pond*`, `site-stepping*`; Stream MISSING |
| **Terrain Wall/Curb ▸** | → `site-terrain-wall*`, `site-retaining-wall*`, `site-terrain-curb*` |
| ——— **Road ▸** | MISSING (skip) |
| **Driveway ▸** Straight · Spline · Polyline Driveway | → `site-driveway`, `site-driveway-spline`, `site-driveway-polyline` |
| **Sidewalk ▸** Straight · Spline · Polyline Sidewalk | → `site-sidewalk`, `site-sidewalk-spline`, `site-sidewalk-polyline` |
| **Sidewalk ▸** Garden Path | → `site-path` (OURS) |
| Property Line | → `site-property-line` (OURS; Chief draws a CAD line on the *Property Lines* layer) |
| ——— **Plant ▸** Plant Chooser… · Create Plant Image… | → `plants.chooser`, `plants.createImage` |
| Grow All Plants… | → `plants.growth` |
| Plant Library | → `plants.library` (OURS alias) |
| Show Hardiness Zones | → `plants.hardinessZones` |
| **Sprinkler ▸** | MISSING (skip) |

### 2.5 CAD

| Item | Mapping |
|---|---|
| **Points ▸** Place Point · Input Point · Point Marker · Delete Temporary Points | → `cad-point`, `cad.inputPoint`, `cad-point-marker`, `cad.deleteTempPoints` |
| **Lines ▸** Draw Line | → `cad-line` |
| Polyline | → `cad-polyline` (OURS) |
| Line With Arrow | → `cad-line-arrow` |
| Input Line… | → `cad.inputLine` (start point, then length and angle or the end point); bearings are Terrain > Property Line by Bearings |
| Input Arc… · Construction Line | → `cad.inputArc`, `cad-construction` |
| Disconnect Edges · Line Style Management | MISSING (skip) |
| **Arcs ▸** Draw Arc | → `cad-arc` (in the current Arc Creation Mode) |
| **Boxes ▸** Rectangular Polyline | → `cad-rect` |
| **Boxes ▸** Box | → `cad-box` |
| **Circles ▸** Circle | → `cad-circle` |
| **Circles ▸** Circle About Center · Ellipse · Oval | → `cad-circle-center`, `cad-ellipse`, `cad-oval` |
| Spline | → `cad-spline` |
| Revision Cloud | → `revision-cloud` |
| ——— **Dimensions ▸** Manual Dimension | → `dim-manual` (drag along the line; on release it locates every wall, opening and object within Reach) |
| End-to-End Dimension | → `dim-end-to-end` |
| Point to Point Dimension | → `dim-point-to-point` |
| Interior Dimension | → `dim-interior` |
| Baseline · Running · Centerline | → `dim-baseline`, `dim-running`, `dim-centerline` |
| Elevation Marker | MISSING (skip) |
| Angular Dimension | → `dim-angular` |
| Tape Measure | → `dim-tape` |
| ——— Delete Dimensions… | → `annotate.deleteAllDims` |
| **Automatic Dimensions ▸** Auto Exterior Dimensions | → `annotate.autoExterior` |
| Auto Interior Dimensions | → `annotate.autoInterior` (Auto Room Dimensions for every room; the Edit Toolbar's `annotate.autoRoomDims` does the selected rooms) |
| Delete Auto Dimensions | → `annotate.deleteAutoDims` (OURS) |
| Auto Elevation Dimensions · Auto Story Pole Dimensions | MISSING (skip) |
| **Text ▸** Text | → `text` |
| Rich Text | → `rich-text` |
| Callout | → `callout` |
| Marker | → `marker` (Point Marker, Test Boring, Level Line; Label (OURS) → `label`) |
| Text Line with Arrow | → `arrow` (the same tool also appears under Lines) |
| Note · Leader Line · Note Type Management · Text Macro Management | → `note`, `leader-line`, `annotate.noteTypes`, `annotate.textMacros` (Tools > Schedules > Place Note Schedule → `note-schedule`, the table placed in the plan; Tools > Schedules > Note Schedule → `schedules.note` lists the same Notes in the Schedules dialog) |
| ——— North Pointer | → `north-arrow` |
| Sun Angle | MISSING (cheap: a placeable sun symbol whose Open Object runs `rendering.sun.settings`) |
| Plan Footprint | MISSING (cheap: polyline around the exterior walls) |
| CAD Block Management | → `cad.blockManagement` (rename, insert); the Edit Toolbar has Make CAD Block `cad.makeBlock` and Explode CAD Block `cad.explodeBlock` |
| CAD Detail · CAD Detail From View · CAD Detail Management · CAD Blocks ▸ Add Insertion Point · Patterns ▸ · Current CAD Layer · Auto Detail | MISSING (skip) |

### 2.6 Tools

| Item | Hotkey | Mapping |
|---|---|---|
| **Space Planning ▸** Space Planning · Build House | | MISSING (skip) |
| ——— **Active View ▸** Edit Active View… | | MISSING (cheap: Plan View Specification: GENERAL / SELECTED DEFAULTS / REFERENCE DISPLAY [M p.179]) |
| Active View ▸ Save Active View | | MISSING (cheap) |
| Active View ▸ Save Active View As… | | → `cameras.save` |
| New Plan View | | MISSING (cheap: another Floor Plan tab) |
| Active Defaults… · Default Sets… | | MISSING (skip) |
| ——— **Floor/Reference Display ▸** Up One Floor | **Shift+N** [H] (PageUp kept) | → `levels.up` |
| Down One Floor | (PageDown, ours) | → `levels.down` |
| Change Floor/Reference… | | MISSING (cheap: dialog picking the current floor and the reference floor) |
| Reference Display | **F9** [T] | MISSING (cheap: the editor already draws a `ghost` level; make it a toggle) |
| Edit Reference Document Offset | | MISSING (skip) |
| **Layer Settings ▸** Display Options… | **`** | → side panel `layers` as a dialog form (Layer Display Options dialog [M p.208]) |
| Layer Settings ▸ Layer Set Management · Layer Painter · Layer Eyedropper · Layer Hider | | MISSING (skip) |
| ——— **Checks ▸** Plan Check… | | MISSING (cheap: room-type guessing already exists in `rooms.autoName`, plus overlap warnings) |
| Checks ▸ Auto-Name Rooms | | → `rooms.autoName` (OURS) |
| Checks ▸ Area Summary… | | → `rooms.areaSummary` (OURS) |
| Checks ▸ Spell Check · Missing Files Check · Reset Notification Icons | | MISSING (skip) |
| Reverse Plan | | MISSING (cheap if every entity type gets `reflect`; see §4) |
| Rotate Plan View… | | MISSING (skip) |
| ——— **Schedules ▸** Door · Window · Room Finish · Wall · Fixture · Furniture · Plant · Framing · Note | | → `schedules.open` (the existing schedule picker becomes the submenu items) |
| Schedules ▸ Cabinet Schedule | | → `cabinets.schedule` |
| Schedules ▸ Electrical Schedule | | → `electrical.schedule` |
| Schedules ▸ Plumbing Fixture Schedule · HVAC Schedule · Molding Report | | → `plumbing.schedule`, `hvac.schedule`, `moldings.report` (OURS names) |
| Schedules ▸ Manage Custom Schedule Categories | | MISSING (skip) |
| **Materials List ▸** Calculate Materials for All Floors | | → `estimating.all` |
| Calculate Materials for Current Floor | | → `estimating.floor` (OURS) |
| Calculate Materials From Selection | | → `estimating.selection` |
| Calculate Materials for Room | | → `estimating.room` |
| ——— Master List… | | → `estimating.prices` |
| Materials List Management… | | → `estimating.settings` |
| Materials List Polyline · Structural Member Reporting | | MISSING (skip) |
| **Layout ▸** Page Up | **Shift+N** [M p.1417] | → `layout.prevSheet` |
| Page Down | **Shift+M** [M p.1417] | → `layout.nextSheet` |
| Change Layout Page… | | MISSING (cheap) |
| Insert Page Before | | MISSING (cheap) |
| Insert Page After | | → `layout.newSheet` |
| Duplicate Page | | → `layout.duplicateSheet` |
| Delete Page | | → `layout.deleteSheet` |
| Exchange With Previous Page · Exchange With Next Page | | MISSING (cheap) |
| Renumber Pages · Create Default Pages | | → `layout.renumber`, `layout.defaultSheets` (OURS) |
| Edit Page Information… | | → `layout.titleBlock` |
| Update Layout Views ▸ Update All Views | | → `layout.refresh3d` |
| Update Layout Views ▸ Update All Live Views · Update All Plot Line Views | | MISSING (skip) |
| Layout Page Table · Layout Revision Table · Add Layout Revision · Referenced Plan Files | | MISSING (skip) |
| ——— Object Painter ▸ · Fill Style Painter · Color Chooser | | MISSING (skip) |
| **Screen Capture ▸** Capture View | | MISSING (cheap: copy the active canvas to the clipboard) |
| Symbol ▸ · Plan Database ▸ · Loan Calculator · Time Tracker ▸ · Ruby Console | | MISSING (skip) |
| Project Information… | | MISSING (cheap: plan metadata dialog, used by title-block macros) |
| ——— **Toolbars and Hotkeys ▸** Customize Toolbars… | | MISSING (skip v1) |
| Customize Hotkeys… | | MISSING (cheap: §5 keymap editor) |
| Create Hotkey List | | → `help.keys` |
| Lock Toolbars | | MISSING (cheap) |
| Gamepad Settings… | | MISSING (skip) |

### 2.7 3D

| Item | Hotkey | Mapping |
|---|---|---|
| **Create Perspective View ▸** Full Camera | | → tool `camera`; `view.walk` opens a Full Camera at the plan centre |
| Perspective Full Overview | | → `cameras.perspectiveOverview`, `view.3d` |
| Perspective Floor Overview | | → `cameras.floorOverview` |
| Perspective Framing Overview | | → `framing.overview` |
| **Create Orthographic View ▸** Cross Section/Elevation | | → tool `section` |
| Back Clipped Cross Section | | MISSING (cheap: section with a far clip at the end of the drag) |
| Wall Elevation | | → tool `wall-elevation` |
| Orthographic Full Overview | | → `cameras.orthoOverview` |
| Orthographic Floor Overview | | MISSING (cheap) |
| Orthographic Framing Overview | | → `framing.overview2` |
| Isometric Overviews | | → `cameras.isometric` |
| **Create Auto Elevations ▸** Front · Back · Left · Right · All Elevations | | → `cameras.elevationFront`, `…Back`, `…Left`, `…Right`, `…All` |
| ——— **Move Camera With Mouse ▸** Mouse-Orbit Camera · Mouse-Pan Camera · Mouse-Dolly Camera · Mouse-Tilt Camera · 3D Center Camera on Point · 3D Focus on Object | | MISSING (cheap: modes on the existing View3D controls; §6.2) |
| **Move Camera With Keyboard ▸** Keyboard-Orbit · Keyboard-Pan · Keyboard-Dolly · Keyboard-Tilt | | MISSING (cheap) |
| **Move Camera ▸** Forward · Back · Left · Right · Up · Down | | MISSING (cheap) |
| **Orbit Camera ▸** In · Out · Upward · Downward · Left · Right | | MISSING (cheap) |
| **Tilt Camera ▸** | | MISSING (cheap) |
| ——— **Rendering Techniques ▸** Standard | | → `rendering.technique.standard` |
| Vector View | | → `rendering.technique.lines` |
| Physically Based | | → `rendering.technique.pbr`, `rendering.raytrace` (one entry) |
| Clay | | → `rendering.technique.clay` |
| Glass House | | → `rendering.technique.glass` |
| Technical Illustration | | → `rendering.technique.technical` |
| Watercolor | | → `rendering.technique.watercolor` |
| Hand Drawn Lines (toggle) | | MISSING (skip) |
| ——— Rendering Technique Options… | | → `rendering.options` |
| **Camera View Options ▸** Toggle Shadows · Toggle Reflections · Depth Cue · Cross Section Slider · Hide Camera-Facing Exterior Walls · Clip Sides · Denoise View · Rotate Spherical Backdrop | | MISSING (cheap: Toggle Shadows, Hide Camera-Facing Walls; skip the rest) |
| Camera View Options ▸ Ambient Occlusion · Bloom · Generated Sky | | → `rendering.ao`, `rendering.bloom`, `rendering.sun.sky` |
| Camera View Options ▸ Show Floors Above · Show Framing · Show Plumbing · Show HVAC · Plumbing and HVAC X-Ray | | → `view.levelsAbove`, `framing.show3d`, `plumbing.show3d`, `hvac.show3d`, `mep.xray` (all OURS) |
| Rebuild 3D | | MISSING (cheap: force a rebuild) |
| ——— **Lighting ▸** Adjust Sunlight… | | → `rendering.sun.settings` |
| Lighting ▸ Set Sun to Current Date and Time | | → `rendering.sun.now` (OURS) |
| Lighting ▸ Toggle Sunlight | | MISSING (cheap) |
| Lighting ▸ Move Sun · Move Moon | | MISSING (skip) |
| Lighting ▸ Adjust Lights… · Add Lights | | MISSING (cheap: list of light fixtures with on/off; skip Add Lights) |
| Lighting ▸ Interior Lights · Interior Lights On After Sunset | | → `electrical.interiorLights`, `rendering.sun.nightLights` (OURS) |
| Lighting ▸ Turn On All Lights on This Floor · Turn Off All Lights on This Floor | | → `electrical.lightsOn`, `electrical.lightsOff` (OURS) |
| **Material Painter ▸** Material Painter | | → tool `paint` |
| Material Painter ▸ Material Eyedropper | | → tool `paint-eyedropper` |
| Material Painter ▸ Blend Colors With Materials | | → `materials.blend` (makes "<texture>--PAINTED: <colour>" plan materials) |
| **Materials ▸** Plan Materials… | | → `materials.planMaterials` |
| Materials ▸ Define New Material… | | → `materials.new` |
| Materials ▸ Adjust Material Definition… | | → tool `paint-adjust` (`materials.edit` starts it; own scoping mode, Plan by default) |
| Materials ▸ Replace Material in Plan… | | → `materials.replace` (OURS alias) |
| Materials ▸ Remove Unused Textures… | | → `materials.purgeTextures` (OURS) |
| Materials ▸ Convert Textures | | MISSING (skip) |
| Materials ▸ Create Plan Materials Library | | → `materials.createPlanLibrary` (User Catalog > Materials > *plan name*) |
| Material Builder… · Adjust 3D Cladding ▸ | | MISSING (skip) |
| ——— **Walkthroughs ▸** Create Walkthrough Path | | → tool `walk-path` |
| Create Orbital Walkthrough Path | | → `cameras.turntable` |
| Create Stationary Walkthrough | | → `rendering.sun.study` |
| Save Shadow Study Images… | | → `rendering.sun.images` (OURS) |
| Record Walkthrough | | → `cameras.recordStart` |
| Pause Recording | | MISSING (cheap) |
| Stop Recording | | → `cameras.recordStop` |
| Play Walkthrough | | → `cameras.playPath` |
| Stop Playback | | → `cameras.stopPlayback` |
| Save Frame | | MISSING (cheap) |
| Virtual Reality | | → `cameras.vr` |
| ——— 3D View Defaults… | | → Default Settings > Camera Tools > 3D View Defaults (our `cameras` defaults section) |

Ctrl+Alt+S spins the camera in camera views and overviews, and Esc stops it
[M p.1160]. MISSING (cheap).

### 2.8 View

These are the View Tools [M p.183–184].

| Item | Hotkey | Mapping |
|---|---|---|
| Refresh Display | **F5** [M p.219] | MISSING (cheap: invalidate caches and redraw) |
| ——— Library Browser | **Ctrl+L** [M p.990][T] | → `interior.library`, `dwl.library`, `materials.library` |
| Project Browser | | → `cameras.panel` |
| Tool Palette | | (Agent B) the Child Tool Palette side window |
| Active Layer Display Options | | → side panel `layers` |
| Walkthrough Preview | | → side window `walkthrough-preview` |
| Action History | | MISSING (cheap) |
| Object Properties | | → side panel `properties` (OURS, off by default) |
| ——— Status Bar | | MISSING (cheap toggle) |
| Scrollbars | | MISSING (skip) |
| Toolbars | | MISSING (cheap toggle) |
| ——— Color | | MISSING (cheap: grayscale filter on plan and Vector View) |
| Crosshairs | | MISSING (cheap; on by default in the Residential template [T]) |
| Coordinate System Indicator — Floating · Fixed · Origin | | MISSING (cheap) |
| Reference Grid | | → `view.grid` |
| Angle Snap Grid | | MISSING (skip) |
| Temporary Dimensions | | → `annotate.tempDims` |
| Arc Centers and Ends | | MISSING (skip) |
| Line Weights | | MISSING (cheap: draw layer line weights) |
| Drawing Sheet | | MISSING (cheap: printable area in a blue border [M p.1432]) |
| Watermarks | | MISSING (skip) |

### 2.9 Window

These are the Window and Zoom tools [M p.181–186].

| Item | Hotkey | Mapping |
|---|---|---|
| Zoom | | MISSING (cheap: marquee zoom; afterwards the previous tool comes back [M p.184]) |
| Zoom In · Zoom Out | | MISSING (cheap: ×2 about the screen centre) |
| Undo Zoom | | MISSING (cheap: a stack of viewports) |
| Fill Window | **F6** [M p.185][T] | → `view.fit` (plan); `view.frame3d` (3D) |
| Fill Window Building Only | | → `view.frame3d`. MISSING in plan (cheap: bounds of walls, railings and roofs) |
| Fill Window Selected Objects | | MISSING (cheap) |
| Pan Window | | MISSING (cheap: hand tool; double-click keeps it active [M p.186]) |
| ——— Swap Views | **F7** [M p.182] | MISSING (cheap: Agent C) |
| Select Next Tab | **Ctrl+Tab** [M p.182][T] | MISSING (cheap: Agent C) |
| Select Previous Tab | **Ctrl+Shift+Tab** [M p.182] | MISSING (cheap: Agent C) |
| ——— Tab Windows | | MISSING (cheap: Agent C) |
| Tile Horizontally | | MISSING (cheap: Agent C) |
| Tile Vertically | **Shift+F6** [M p.182][T] | → `view.split` |
| ——— (1…8 open views, ✓ beside the active one) · More Windows… | | → `view.plan` activates the Floor Plan entry. Other entries come from the tab list (Agent C). |

### 2.10 Library

| Item | Mapping |
|---|---|
| Get Additional Content · Install Core Content · Update Library Catalogs | MISSING (skip: online catalogs) |
| Import Library… | MISSING (cheap: import a JSON catalog into the User Catalog) |
| ——— **Quick Place ▸** (OURS; Chief places these only from the Library Browser) | |
| Quick Place ▸ Appliances ▸ Refrigerator · Range · Cooktop · Wall Oven · Microwave · Dishwasher · Range Hood · Washer · Dryer · More in the Library… | → `fixtures.place.fx-fridge-french-36`, `…fx-range-gas-30`, `…fx-cooktop-gas-30`, `…fx-wall-oven-double-30`, `…fx-microwave-otr-30`, `…fx-dishwasher-24`, `…fx-hood-wall-30`, `…fx-washer-front-27`, `…fx-dryer-front-27`, `fixtures.library.appliances` |
| Quick Place ▸ Bath and Kitchen Fixtures ▸ Toilet · Bathtub · Shower · Bathroom Sink · Kitchen Sink · More… | → `fixtures.place.fx-toilet-elongated`, `…fx-tub-alcove-60x30`, `…fx-shower-48x36`, `…fx-sink-pedestal`, `…fx-sink-kitchen-double-33`, `fixtures.library.plumbing-fixtures` |
| Quick Place ▸ Fireplaces ▸ Masonry Fireplace · Corner Fireplace · Zero-Clearance Fireplace · Linear Gas Fireplace · Wood Stove · More… | → `fixtures.place.fx-fireplace-masonry`, `…fx-fireplace-corner`, `…fx-fireplace-zero-clearance`, `…fx-fireplace-linear-60`, `…fx-wood-stove`, `fixtures.library.fireplaces` |
| Quick Place ▸ Cabinets… | → `cabinets.library` |

### 2.11 Account

| Item | Mapping |
|---|---|
| (signed-in status line) · Sign In to … Account · Sign Out · My Account | MISSING (skip) |
| (Account menu omitted: the app has no licensing or online account.) | |

### 2.12 Help

| Item | Hotkey | Mapping |
|---|---|---|
| Launch Help | **F1** [M p.33][T] | → `help.launch` (F1); the hotkey list (`help.keys`) is Tools > Toolbars and Hotkeys > Create Hotkey List. |
| View Reference Manual · View Tutorial Guide · View Online Help Videos | | MISSING (cheap: links to our docs; skip the videos) |
| ——— Technical Support · ChiefTalk · Export Logs | | MISSING (skip; Export Logs is cheap in Electron) |
| Download Program Updates | | MISSING (skip) |
| Visit … Web Site | | MISSING (cheap link) |
| ——— About Open 3D House Designer | | → `help.about` |

### 2.13 Native Electron menu (Agent A)

- `electron/main.cjs` sets `Menu.setApplicationMenu(null)` today. Replace that with a **native menu built from the same tree**. The renderer sends a serialised tree over IPC: label, accelerator, enabled, checked, submenu, separator, plus the command id. Clicks travel back over IPC to `commands.get(id).run(app)`.
- **Windows:** use the native menu bar and remove the HTML `#menubar`. Accelerators come from §5. Use `registerAccelerator: false` so the renderer's key router stays the single source of truth and keys do not fire twice.
- **macOS:** add the app menu (About, Preferences… Cmd+,, Hide, Quit), and use `role: 'windowMenu'` merged into our Window menu.
- **Browser build:** keep the HTML menu bar, styled as a native Windows menu bar (§10).
- Enabled and checked states: refresh them on the `menu-will-show` event by asking the renderer.

---

## 3. Default toolbars

### 3.1 Mechanics

These are all [M p.158–166].

**Parent buttons**
- A parent button has a **small blue triangle in its lower-right corner** [M p.158].
- In *Child Tool Palette* mode, clicking a parent shows its children in the Child Tool Palette side window. The palette opens if it was closed [M p.158].
- In *Drop Down* mode there is a **▾ arrow to the right of the parent**. It lists the children, and **the most recently used child replaces the parent's face** [M p.158].
- If you pick a tool that has no family, the palette keeps showing the previous family [M p.159].
- **Double-click a parent button** to open the Default Settings dialog filtered to that family. **Double-click a child button** to open that tool's defaults dialog [M p.102]. Our mapping: parent → `edit.defaults` filtered to the matching `registerDefaultsSection` id. Child → that section.

**State and size**
- The button for the active tool, or a toggle that is on, is **shaded and shows a small check mark at its lower right** [M p.158].
- Buttons that do not work in the current view are pale grey [M p.158].
- Button size defaults to **20 px**, which you can change in Preferences > Appearance [M p.160]. On Windows the icons scale with high DPI unless that is turned off [M p.125].

**Tooltips**
- A tooltip shows the tool name. The Status Bar shows its longer description [M p.33].

**Toolbar context menu**
- Right-clicking empty toolbar space opens: **Toolbars ▸** (check list of the toolbars for this view type), the **Toolbar Configurations** (Default, Terrain, Space Planning, Extended), and **Customize Toolbars…** [M p.160–161].

**Toolbar Configurations**
- Default (architectural), **Terrain**, **Space Planning** and **Extended** [M p.160].
- We ship Default, Terrain and Extended. Extended also carries the OURS families: Plumbing and HVAC, Site extras and Structure.

### 3.2 Default configuration, plan view: every button in order

The order and the per-row grouping are [I]. The tools and the parent/child
families are [M], except where marked OURS. The icon notes describe Chief's
motif for the icon designer. Draw every icon at 20×20 and 16×16, in a light
and a dark set (X18 ships dark-mode toolbar images [N]).

**Row 1: Standard · Edit · View · Floor · 3D · Snaps · Saved Plan View · Tool Search**

| # | Button (parent ▸ children) | Mapping | Icon motif |
|---|---|---|---|
| 1 | New Plan | `file.new` | white sheet with a folded corner and a small blue house outline |
| 2 | Open Plan | `file.open` | yellow open folder |
| 3 | Save | `file.save` | blue floppy disk |
| 4 | Print | `layout.print` | grey printer with a sheet coming out |
| 5 | Undo | `edit.undo` | curved arrow pointing left (blue) |
| 6 | Redo | `edit.redo` | curved arrow pointing right (blue) |
| 7 | Cut | `edit.cut` | open scissors |
| 8 | Copy | `edit.copy` | two overlapping sheets |
| 9 | Paste | `edit.paste` | clipboard holding a sheet |
| 10 | Delete | `edit.delete` | red ✕ |
| 11 | Zoom | MISSING (cheap) | magnifier with a dashed marquee rectangle |
| 12 | Zoom In | MISSING (cheap) | magnifier with + |
| 13 | Zoom Out | MISSING (cheap) | magnifier with − |
| 14 | Undo Zoom | MISSING (cheap) | magnifier with a small back arrow |
| 15 | Fill Window | `view.fit` | magnifier over a rectangle with arrows to its corners |
| 16 | Fill Window Building Only | `view.frame3d` (3D) / MISSING plan | house outline inside corner brackets |
| 17 | Pan Window | MISSING (cheap) | open hand |
| 18 | Down One Floor | `levels.down` | two stacked floor slabs with a down arrow |
| 19 | Change Floor/Reference (shows "1") | MISSING (cheap) | floor-slab stack with the current floor number |
| 20 | Up One Floor | `levels.up` | two stacked floor slabs with an up arrow |
| 21 | Reference Display (F9) | MISSING (cheap) | ghosted grey plan behind a black plan |
| 22 | **Camera ▸** Full Camera | `camera`, `view.walk` | video camera on a tripod |
| 23 | **Overview ▸** Perspective Full Overview · Perspective Floor Overview · Perspective Framing Overview · Orthographic Full Overview · Orthographic Framing Overview · Isometric | `view.3d`, `cameras.perspectiveOverview`, `cameras.floorOverview`, `framing.overview`, `cameras.orthoOverview`, `framing.overview2`, `cameras.isometric` | small 3D house seen from above at an angle ("doll house"). Floor = roofless box; Framing = stick frame; Ortho = parallel-edged house. |
| 24 | **Cross Section/Elevation ▸** Cross Section/Elevation · Back Clipped Cross Section · Wall Elevation · Front · Back · Left · Right · All Elevations | `section`, MISSING, `wall-elevation`, `cameras.elevationFront`…`All` | house front elevation with a red section arrow / camera-line symbol |
| 25 | Send to Layout | `layout.addPlan` / `layout.add3d` | sheet with a title block and an arrow going in |
| 26 | Object Snaps | MISSING (cheap) | magnet over a square endpoint marker |
| 27 | Angle Snaps | MISSING (cheap) | protractor arc with a 15° ray |
| 28 | Grid Snaps (Ctrl+F9) | MISSING (cheap) | dotted grid with a point snapped on it |
| 29 | Saved Plan View ▾ (drop-down [M p.159]) | MISSING (cheap: lists saved plan views; the tab title follows) | text drop-down |
| 30 | **Tool Search** (right-aligned text field, about 180 px) | Agent B | magnifier glass inside the field, placeholder "Search" |

**Row 2: Architectural · Annotation · Materials · Side windows**

| # | Button (parent ▸ children, in order) | Mapping | Icon motif |
|---|---|---|---|
| 1 | Select Objects | `select` | white arrow pointer with a black outline |
| 2 | **Wall ▸** Straight Exterior Wall · Straight Interior Wall · Straight Foundation Wall · Straight Pony Wall · Straight Glass Wall · Straight Half-Wall · Room Divider · Curved Exterior Wall · Curved Interior Wall · Polygon Shaped Room · Rectangular Room (OURS) · Wall Hatching · Fix Wall Connections · CAD to Walls · Define Wall Types | `wall`, `interior-wall`, `foundation-wall`, MISSING, MISSING, MISSING, `divider`, MISSING, MISSING, MISSING, `room-rect`, MISSING, MISSING, `cad.toWalls`, `wallTypes.edit` | Exterior: short thick wall slab in plan, siding hatch on one face and a grey framing core. Interior: thinner plain grey slab. Foundation: concrete-stipple slab with a footing. Divider: dashed thin line. Glass: pale-blue slab. Polygon room: hexagon of walls. Define Wall Types: wall cross-section showing its layers. |
| 3 | **Railing and Deck ▸** Straight Railing · Straight Deck Railing · Polygon Shaped Deck · Porch (OURS) · Fencing | `railing`, `deck-railing`, `deck`, `porch`, `site-fence` | railing: balusters under a top rail; deck: planks with a railing corner; fencing: picket fence |
| 4 | **Cabinet ▸** Base Cabinet · Wall Cabinet · Full Height Cabinet · Island (OURS) · Vanity (OURS) · Base/Wall/Full Height Filler · Soffit · Shelf · Partition · Custom Countertop · Custom Counter Hole · Custom Backsplash | `cabinet-base`, `cabinet-wall`, `cabinet-tall`, `cabinet-island`, `cabinet-vanity`, `cabinet-filler`, `wall-filler`, `tall-filler`, `soffit`, `shelf`, `partition`, `custom-countertop`, `counter-hole`, `custom-backsplash` | 3D wood-tone cabinet: base = drawer over two doors with a countertop; wall = upper box with two doors; full height = tall pantry; soffit = plain box against a ceiling line |
| 5 | **Door ▸** Hinged Door · Doorway · Sliding Door · Pocket Door · Bifold Door · Garage Door · Fixed Door · Barn Door · Shower Door | `door`, `opening`, `sliding-door`, `dwl.place.door-pocket`, `dwl.place.door-bifold-2`, `garage-door`, `dwl.place.door-fixed`, `dwl.place.door-barn`, `dwl.place.door-shower` | plan door: wall gap with a leaf and a quarter-circle swing arc. Doorway = gap with casing ticks. Sliding = two offset panels with an arrow. Pocket = leaf half inside the wall. Bifold = zig-zag. Garage = sectional door in elevation. Barn = panel on a rail. |
| 6 | **Window ▸** Window · Bay Window · Box Window · Bow Window · Pass-Through · Wall Niche | `window`, `bay-window`, `dwl.place.window-box`, `bow-window`, `dwl.place.opening-pass-through`, `dwl.place.window-niche` | plan window: wall gap with three thin parallel glass lines; bay = angled three-part projection; bow = arc; box = square projection; niche = recess |
| 7 | **Stairs ▸** Draw Stairs · Straight Stairs · L-Shaped Stairs · U-Shaped Stairs · Curve to Left · Curve to Right · Winder (OURS) · Spiral (OURS) · Landing · Ramp | `stair`, `stair-straight`, `stair-l`, `stair-u`, `stair-curved`, `stair-curved`, `stair-winder`, `stair-spiral`, `landing`, `ramp` | 3D wood staircase rising left to right; L/U show the turn in plan with an UP arrow; ramp = inclined plane |
| 8 | **Roof ▸** Build Roof · Roof Plane · Skylight · Auto Dormer · Auto Floating Dormer · Gable/Roof Line · Tray Ceiling Polyline · Ceiling Plane · Delete Roof Planes | `roofs.build`, `roof-plane`, `skylight`, `dormer`, `dormer`, MISSING, `ceilings.tray`, `roof.ceilingPlane`, `roofs.deleteAuto` | house with a red/brown hip roof; Roof Plane = single sloped plane with a pitch triangle; skylight = glass rectangle on a plane; dormer = small gable on a roof |
| 9 | **Floor ▸** Build New Floor · Insert New Floor · Delete Current Floor · Build Foundation · Delete Foundation (double-click opens the current Floor Defaults dialog [M p.762]) | `levels.addAbove`, `levels.addBelow`, `levels.delete`, `foundation.build`, `foundation.delete` | stacked floor slabs with a green +; foundation = grey concrete stem wall with a footing |
| 10 | **Framing ▸** Build Framing · Floor/Ceiling Beam · Post · Framing Plan View (OURS) | `framing.settings`, `beam`, `column`, `framing.plan` | wood stud wall frame; beam = timber with end grain; post = vertical timber |
| 11 | **Electrical ▸** Outlet · Switch · Light · Electrical Connection · Auto Place Outlets · Auto Place Lights (OURS) | `outlet`, `switch`, `light`, `wire`, `electrical.autoOutlets`, `electrical.autoLights` | outlet = duplex receptacle face (two slots); switch = toggle plate; light = ceiling fixture / bulb; connection = dashed spline with dots |
| 12 | **Dimension ▸** Manual · End-to-End · Point to Point · Interior · Angular · Tape Measure · Auto Exterior Dimensions | `dim-manual`, `dim-end-to-end`, MISSING, `dim-interior`, `dim-angular`, `dim-tape`, `annotate.autoExterior` | horizontal dimension line with tick marks and extension lines, value label above; angular = arc dimension; tape = yellow tape measure |
| 13 | **Text ▸** Text · Rich Text · Callout · Marker · Text Line with Arrow · North Pointer · Revision Cloud | `text`, MISSING, `callout`, `label`, `arrow`, `north-arrow`, `revision-cloud` | text = serif capital "A" with a cursor bar; callout = circle split by a line with a leader; marker = hexagon tag; north = N arrow; cloud = scalloped outline |
| 14 | **CAD ▸** Draw Line · Polyline (OURS) · Draw Arc · Rectangular Polyline · Circle · Box | `cad-line`, `cad-polyline`, `cad-arc`, `cad-rect`, `cad-circle`, MISSING | pencil drawing a line with endpoint squares; arc; rectangle; circle |
| 15 | **Material Painter ▸** Material Painter · Material Eyedropper | `paint`, `paint-eyedropper` | paint bucket pouring a colour swatch; eyedropper |
| 16 | Library Browser (Ctrl+L) | `interior.library` | three book spines with a chair silhouette |
| 17 | Project Browser | `cameras.panel` | tree of folders with a plan sheet |
| 18 | Active Layer Display Options | side panel `layers` | stack of three offset layer sheets with an eye |

**Extended configuration adds** [I]:

- **Plumbing and HVAC ▸** (OURS): Pipe, Cold, Hot, Drain, Vent, Gas, Duct, Supply, Return, Flex, Connect Fixtures, Connect Registers; double-click opens the per-system Pipe/Duct defaults. Icons: pipe elbow / duct with an airflow arrow.
- **Structure ▸** (OURS): Beam, Column, Soffit, the same tools as above.
- **Electrical extras.**
- **Rendering Technique ▸**.
- **Edit Behaviors ▸**.

**Terrain configuration** [M p.1307]. Replaces row 2:

| Parent ▸ children | Mapping | Icon motif |
|---|---|---|
| **Elevation ▸** Create Terrain Perimeter · Terrain Specification · Build Terrain · Clear Terrain | `site-terrain-perimeter`, `site.terrainSpec`, `site.buildTerrain`, `site.deleteTerrain` | green rolling hill with contour lines |
| **Elevation Data ▸** Elevation Point · Elevation Line | `site-elev-point`, `site-elev-line` | survey point with an elevation label; line of points |
| **Terrain Modifier ▸** Hill · Valley · Raised Region · Lowered Region · Flat Region | `site-hill`, `site-valley`, `site-raised`, `site-lowered`, `site-flat` | hump / dip / raised plateau / sunken box / flat pad |
| **Terrain Feature ▸** Polyline Feature (paved) · Garden Path (OURS) | `site-patio`, `site-path` | grey paved polygon; stepping stones |
| **Driveway ▸** Straight Driveway | `site-driveway` | asphalt strip with a car-width arrow |
| **Sidewalk ▸** Straight Sidewalk | `site-sidewalk` | scored concrete strip |
| **Plant ▸** Plant Chooser · Grow All Plants · Plant Library (OURS) | `plants.chooser`, `plants.growth`, `plants.library` | green deciduous tree |
| Property Line (OURS) | `site-property-line` | dash-dot boundary with a bearing label |
| Fencing | `site-fence` | picket fence |

**3D tab toolbar** (replaces row 2 in camera views and overviews) [M p.1160, rest I]:

- Select Objects.
- **Mouse-Orbit, Mouse-Pan, Mouse-Dolly, Mouse-Tilt.** Icons: curved arrows around a camera / hand / camera with a forward arrow / camera tilted.
- 3D Center Camera on Point, 3D Focus on Object.
- **Rendering Technique ▸** (Standard, Vector View, Physically Based, Clay, Glass House, Technical Illustration, Watercolor). Icons: shaded house / outlined house / glowing house / white clay house / transparent house / blueprint lines / painted house.
- Material Painter ▸.
- Walkthroughs ▸ (Record, Stop, Play).
- Export Picture.

**Layout tab toolbar** [I]: Page Up · current page number (click to open *Go To Layout Page* [M p.1417]) · Page Down · Insert Page · Text ▸ · Dimension ▸ · CAD ▸ · Update All Views.

### 3.3 Tool Search

The behaviour is [M p.19].

- A text field in the default configuration, **right-aligned on row 1** [I].
- Typing opens a **drop-down list under the field** that updates as you type. It matches **tool names and tool descriptions**.
- Clicking a result activates that tool or runs that command.
- A custom hotkey can focus the field. Chief ships no default for this, and neither do we: Ctrl+F is X18's Build Foundation [H].
- In Child Tool Palette mode, results include parent tools. Clicking a parent shows its family in the palette. In Drop Down mode, parents are excluded [M p.20].
- **Our data:** search `commands` and `tools`, using their label plus a new optional `description` field. Each result row shows the icon, the label, the menu path in grey ("Build › Door") and the hotkey on the right. Keyboard: ↑ ↓ to move, Enter to run, Esc to close.

### 3.4 Child Tool Palette (Agent B)

The behaviour is [M p.158–159].

- A side window docked left that lists the last-used family.
- The **Settings** button at its foot offers: Fit Palette (one row wide), Grid View (icons only, wraps), List View (icon + name per row) and Maintain Width.
- When a parent is clicked, that family shows. Its first child, or the last child used, becomes active [I].

### 3.5 How we register this (Agent B)

Do not edit 60 feature files.

- **`src/core/ui/toolbar-layout.ts`** holds the layout:
  - Rows and configurations, as arrays of parent descriptors `{ id, label, icon, children: string[] /* tool or command ids */ }`, per view type (`plan`, `3d`, `layout`, `terrain`, `extended`).
  - Unknown ids are skipped with a console warning.
  - Tools whose `group` is not in any parent fall into the Extended configuration, so nothing disappears.
- **`src/core/ui/icons.ts`** is one SVG per id, with the light and dark variants as `currentColor` plus accent tokens.
- `registerToolGroup` keeps working. The `group` field only decides the fallback placement.

---

## 4. The Edit Toolbar and contextual menus

### 4.1 Rules

- The Edit Toolbar shows **only while something is selected**. Its buttons depend on: (a) the object type, or the common subset when several are selected; (b) the view (plan or 3D); and (c) how the object was selected [M p.159, p.257].
- **The right-click contextual menu shows the same commands as the Edit Toolbar**, as a vertical menu with icons [M p.19].
- A right-click **selects** the object under the pointer whatever tool is active. Then the menu opens [M p.258].
- Preferences > Appearance has two options [M p.123]:
  - *Contextual Menus* on/off. When off, a right-click only selects.
  - *Click Twice to Display*. The first right-click selects; the second opens the menu.
- In 3D, both clicks must be on the same surface [M p.124].
- Some edit buttons switch the Edit Toolbar into a sub-mode. Examples: Concentric Resize, Edit Cutout Polyline, Material Painter scopes. The sub-mode ends with **Main Edit Mode** or Esc [M p.289].
- **Our API:** add `src/core/edit-tools.ts` with
  `registerEditTool({ id, label, icon, order, types: string[] | '*', multi?: boolean, views?: ('plan'|'3d')[], enabled?(app, refs), run(app, refs) })`.
  Features register object-specific tools there. The common tools below are registered by core (Agent B).

### 4.2 Common buttons (any selection), in Chief's order

The order is [M p.264], taken from the line-based object list, which is the longest. Support status uses today's `EntityType` hooks (Appendix B).

| # | Button | What it does [M] | Our support |
|---|---|---|---|
| 1 | **Select Next Object** (Tab) | cycles through the objects stacked under the click point [M p.258] | → `edit.selectNext`: the next of `editor.pickAllAt` at the last left or right click (the click's own order and Snap Distance); a group selection is left as it is |
| 2 | **Open Object** (**Ctrl+E** [T]) | opens the Specification dialog; double-click does the same [M p.21] | all types: `open()` if present, else the Spec dialog built from `registerProps` sections (§8) |
| 3 | **Copy/Paste** | toggles copy mode: the next move, rotate or Point to Point Move leaves the original in place [M p.200] | types with `copy` + `paste` (all except `room`, `wire`, `foundation`) |
| 4 | **Delete** | deletes [M p.312] | all types with `remove` (all) |
| 5 | **Transform/Replicate Object** | dialog: Move (x, y, z), Rotate (angle, about), Resize (%), Reflect, Copy count, "Replicate Mode" [M p.250] | Move, Rotate and Copy: types with `translate` / `rotate` / `copy`. Resize and Reflect: MISSING (needs new optional hooks `scale?` and `reflect?`). Our R / "Rotate 90°" becomes a preset button in this dialog. |
| 6 | **Multiple Copy** | each drag of the selection leaves a copy at that spacing [M p.202] | cheap: `copy` + `paste` + delta |
| 7 | **Make Parallel/Perpendicular** | click a reference edge [M p.244] | cheap for `wall`, `cad`, `roofPlane` via `rotate` about the selected edge's midpoint; others MISSING |
| 8 | **Point to Point Move** | pick point A on the object, then point B; uses object snaps [M p.238] | all types with `translate` |
| 9 | **Center Object** | click a wall or object; the selection centres along it [M p.239] | cheap: needs an optional `bounds?(app,id)` hook (objects, openings along walls, cabinets) |
| 10 | **Reflect About Object** | click a line or wall to mirror the selection across it [M p.248] | MISSING (cheap: optional `reflect?(d,id,a,b)` on object, cad, text, wall, stair) |
| 11 | **View Drawing Group Edit Tools** | ▸ Bring to Front · Forward · Backward · Send to Back [M p.218] | MISSING (skip in plan; layout elements already have "Send to back") |
| — | *(object-specific buttons, §4.3)* | | |
| 12 | **Object Layer Properties** | layer of the selection, editable [M p.216] | cheap: needs an optional `layerOf?` hook; opens Active Layer Display Options focused on that layer |
| 13 | **Align/Distribute Objects** (multi only) | left / right / top / bottom / centres / distribute [M p.241] | cheap: `translate` + `bounds` |
| 14 | **Align/Distribute Along Line** | | MISSING (skip) |
| 15 | **Concentric Resize** | | MISSING (skip) |
| 16 | **Set as Default** | copies this object's settings into its defaults [M p.104] | cheap for wall, opening, cabinet, stair, dimension, text (per-type hook `setAsDefault?`) |
| 17 | **Add to Library** / **Add to Library As** | saves into the User Catalog [M p.1009] | cheap for `object` (catalog user items); MISSING elsewhere |
| 18 | **Match Properties** · Apply Properties | | MISSING (skip) |
| 19 | **Revision Cloud(s) Around Objects** | | cheap: `revision-cloud` entity + `bounds` |
| 20 | **Calculate Materials From Selection** | | → `estimating.selection` |
| 21 | **Fence Select** · Add to Style Palette · Build Framing for Selected | | MISSING (skip) |

**Not in Chief's Edit Toolbar.** Do not add any of these as buttons.

- **Rotate.** Use the triangular Rotate *handle* [M p.24] or Transform/Replicate.
- **Group.** Chief uses Make CAD Block / Make Architectural Block [M p.1057], MISSING (skip).
- **Lock.** Chief locks *layers*: the Lock column in Layer Display Options [M p.208]. X18 adds wall-end locks [N].
- **Layer…** is "Object Layer Properties".

### 4.3 Object-specific buttons

These appear between rows 11 and 12 above.

| Object (our entity type) | Chief buttons [M] | Mapping / support |
|---|---|---|
| **Wall** (`wall`) | **Add Break** (hotkey **3** [T][H]; the legacy Wall Break tool, which needs no selection, is **Ctrl+B** [M p.375][H]) | → `edit.addBreak`; Ctrl+B → tool `edit-break-wall` |
| | **Reverse Layers** | → `wallTypes.reverseLayers` |
| | **Edit Wall Intersections** · Reset Wall Layer Intersections | MISSING (skip) |
| | **Make Parallel/Perpendicular** | see §4.2 |
| | Align With Wall Above / Below [T] | MISSING (cheap: `moveJoint` to the other level's coordinates) |
| | Hip Wall(s) / Full Gable Wall(s) (roof directive) | cheap if the roofs feature exposes the per-wall gable flag |
| | Make Wall(s) Visible / Invisible | MISSING (cheap: switch to and from the `divider` kind) |
| | Change Line/Arc · Connect Walls · Find Wall · Build Framing for Selected | MISSING (skip) |
| **Railing / fence** (`wall` railing kind, `fence`) | Move Newels · Reset Newels · Add Break | MISSING (skip), except Add Break (cheap) |
| **Door** (`opening`) | **Change Opening/Hinge Side** | → `openings.flipHinge` |
| | **Change Swing Side** | → `openings.flipSwing` |
| | **Show Open in 2D / Show Closed in 2D** (plan) · **Show Open in 3D / Show Closed in 3D** (camera) [M p.576][N] | cheap if the opening has an open-angle field |
| | Gable Over Door/Window | MISSING (skip) |
| | Make Mulled Unit · Explode Mulled Unit | MISSING (skip) |
| | Add to Library | MISSING (cheap: user door-and-window catalog) |
| | Center Object | see §4.2 |
| **Window** (`opening`) | Gable Over Door/Window · Make Mulled Unit · Show Open / Closed · **Change Wall Side** (Wall Niche only) | MISSING (cheap for Change Wall Side: flip the opening side) |
| **Cabinet** (`object` with a cabinet item) | **Open Cabinet Doors/Drawers · Close Cabinet Doors/Drawers** | → `cabinets.openDoors`, `cabinets.closeDoors`, `cabinets.openDrawers`, `cabinets.closeDrawers` |
| | Generate Custom Countertop · Make Cabinet Molding Polyline | Generate Custom Countertop → `cabinets.generateCountertop`; Make Cabinet Molding Polyline MISSING (skip) |
| | Select Next Object (a fixture inserted in the cabinet) · Open Symbol | Select Next: cheap; Open Symbol: skip |
| | Add to Library / Add to Library As (Cabinet Module / Doors and Drawers) | cheap |
| **Room** (`room`) | **Calculate Materials for Room** | → `estimating.room` |
| | **Make Tray Ceiling in Room** | → `ceilings.tray` |
| | **Make Nested Tray Ceiling** | → `ceilings.coffered` |
| | Make Room Polyline · Make Standard Area Polyline · Make Living Area Polyline | MISSING (cheap: `cad` polyline from the room polygon) |
| | **Create Room Elevation Views** | MISSING (cheap: run `wall-elevation` for each wall of the room) |
| | Auto Room Dimensions | MISSING (cheap: `annotate.autoInterior` limited to the room) |
| | Create Schedule from Room · Expand Room Polyline · Make Room Molding Polyline · Build Deck Framing · Add to Style Palette · Build Framing | MISSING (skip) |
| | OURS: **Ceiling ▸** Flat / Vaulted / Cathedral / None | → `ceilings.flat` / `.vaulted` / `.cathedral` / `.none` |
| | OURS: **Reset Moldings to Default** | → `moldings.resetSelected` |
| **Roof plane** (`roofPlane`) | **Join Roof Planes** (hotkey **2** [T]) | MISSING (skip v1) |
| | Make Parallel/Perpendicular · Intersect/Join Two Lines · Place Roof Plane Intersection Point · Make Coplanar · Straighten Curved Edge · Delete Gable Over Opening | MISSING (skip) |
| **Dormer / skylight** | Explode Auto Dormer · Edit Skylight Shape | MISSING (skip) |
| **Stairs** (`stair`) | **Auto Stairwell** | → `stairs.autoStairwell` (Open Below "Stairwell" room enclosed by railings) |
| | Add Breakline · Remove Breakline | → `stairs.addBreakline`, `stairs.removeBreakline` (Has Breakline) |
| | Flare/Curve Stairs · Starter Tread · Add Break · Complete Break · Disconnect Selected Subsection | MISSING (skip) |
| **Library symbol** (fixture, furniture, appliance; `object`) | **Replace From Library** (scoping: this object / all identical) [M p.1019] | MISSING (cheap: swap the catalog item id) |
| | Open Symbol · Edit Cutout Polyline | MISSING (skip) |
| | Add to Library · Center Object | cheap |
| **Electrical** (`object` electrical, `wire`) | Make Ganged Electrical Block · Explode · Reset Curvature (connection) | MISSING (skip) |
| **Dimension** (`dimension`) | **Edit Extensions** · **Add Additional Text** · Centerline · Remove Centerline Mark | MISSING (cheap: Add Additional Text; skip the rest) |
| **Text / callout / marker** | Spell Check · Follow Hyperlink | MISSING (skip) |
| **CAD** (`cad`, `cad-import`) | **CAD to Walls** | → `cad.toWalls` |
| | Change Line/Arc · Fillet Lines · Chamfer Lines · Trim · Extend · Convert Polyline · Close Polyline · Add Break · Complete Break | MISSING (skip v1; Close Polyline and Add Break are cheap) |
| **Camera / elevation symbol** (`camera`) | **Open View** (opens or activates its tab) · Update View | cheap: the cameras feature already has "Open View in 3D" |
| **Walkthrough path** (`walkpath`) | Walkthrough Along Path · Record Walkthrough Along Path · Add Key Frame · Walkthrough Preview · Delete Key Frame · Create Camera View | → `cameras.playPath`, `cameras.recordAlongPath`, `cameras.addKeyFrame`, `cameras.deleteKeyFrame`, `cameras.walkPreview`; Create Camera View is in the Walkthrough Preview |
| **Terrain** (`terrain`, `terrain-mod`, `elev-*`, `paved`) | Hole(s) Around Building(s) · Convert to Terrain Feature | MISSING (skip) |
| **Schedule** (layout or plan) | **Send to Layout** · Open Row Object(s) · Find Object in Plan | → `layout.addSchedule`; the others are cheap |
| **Material Painter active** | scoping modes **Component · Object · Room · Floor · Plan** [M p.305] | → `materials.scope.component` / `.object` / `.room` / `.floor` / `.plan` |
| | OURS toggle *Only Replace the Clicked Material* · Copy Selected Material · Use Default Material · Blend Colors With Materials [M p.1103-1104] | → `materials.match`, edit tools `materials.copySelected` / `.useDefault` / `.blend` |

### 4.4 Contextual menus

- **On a selected object:** the same entries as its Edit Toolbar, in the same order, each with its icon. Sub-modes and flyouts become submenus [M p.19]. **Decision [I]:** put **Cut · Copy · Paste** as a group at the top. This matches Windows convention and Chief's plan view menu [M p.19 figure].
- **On empty plan space** [M p.19, p.184; contents I]:
  - Paste, Paste Hold Position
  - ———
  - Zoom, Undo Zoom, Fill Window, Fill Window Building Only, Pan Window
  - ———
  - Select All
  - ———
  - Edit Active View…, Display Options…, Default Settings…
- **On empty 3D space:** Fill Window, the Move Camera With Mouse modes, Rendering Techniques ▸, Edit Active View… (camera spec).
- **On a toolbar:** Toolbars ▸ (check list), Toolbar Configurations (radio), Customize Toolbars… [M p.160].
- **On a tab** [I]: Close, Close All But This, Close All, ———, Tile Vertically, Tile Horizontally, ———, Show in Project Browser.
- **Library Browser and Project Browser:** see §9.
- **Text fields in dialogs:** Undo, Cut, Copy, Paste, Select All [M p.19]. These are native.

---

## 5. Default hotkeys

### 5.1 Chief X18 defaults

**The default keys are X18's own.** They come from the hotkey file X18
installs, `Hotkeys/UserHotkeys.xml` (129 command numbers on 125 keys),
joined by key with Chief's public default-hotkey list for the command names
**[H]**. The number in brackets is the X18 command number. The manual and
the tutorial confirm many of them ([M], [T]). Chief has **many single-letter
defaults** (W Draw Line, Q Roof Plane, T Soffit, the 3D camera letters...);
an earlier version of this section said it had none, which was wrong.

Our keymap is `DEFAULT_KEYMAP` in `core/ui/hotkeys.ts`. An id nobody has
registered yet keeps its key reserved and shows greyed in the menus with
its hotkey. *Where* is Chief's "Tool Available In": keys of tools and Edit
Toolbar actions work where the tool or action does; the others work in
every view unless a view is named.

**File**

| Key | Command (Chief) [n] | Where | Our id |
|---|---|---|---|
| **Ctrl+N** | New Plan [101, 23958] | | `file.new` |
| **Ctrl+Shift+N** | New Layout [23959] (name inferred from the number) | | `file.newLayout` |
| **Ctrl+O** | Open Plan [102] | | `file.open` |
| **Ctrl+S** | Save [105] [M p.70] | | `file.save` |
| **Ctrl+W** | Close View [115] [M p.187] | | `window.closeView` (`cameras.exitView`) |
| **Shift+F3** | Import Drawing (DWG, DXF) [263] | | `cad.import` |
| **Shift+F4** | Export Current View (DWG, DXF) [106] | | `cad.exportDxf` |
| **Ctrl+U** | Send to Layout [112] | | `layout.sendToLayout` |
| **Ctrl+P** | Print [109] | | `layout.print` |
| **Alt+F2** | Print Preview [20105] | | `file.printPreview` |

**Edit**

| Key | Command (Chief) [n] | Where | Our id |
|---|---|---|---|
| **Ctrl+Z / Ctrl+Y** | Undo [655] / Redo [667] [M p.316] | | `edit.undo` / `edit.redo` |
| **Ctrl+X / Ctrl+C / Ctrl+V** | Cut / Copy / Paste [20194–20196] [M p.198] | | `edit.cut` / `edit.copy` / `edit.paste` |
| **Ctrl+Alt+V** | Paste Hold Position [20199] (the tutorial shows Alt+Shift+V; the X18 file wins) | | `edit.pasteHold` |
| **Alt+Shift+V** | Paste Special [20200] | | MISSING (`edit.pasteSpecial`, greyed) |
| **Ctrl+Alt+C** | Copy/Paste edit tool [652] | selection | edit tool `edit.copyPaste` |
| **Del** | Delete [654] (cannot be reassigned [M p.170]) | | `edit.delete` |
| **Ctrl+Space** | Delete Objects [644] | plan, 3D | `edit.deleteObjects` |
| **Ctrl+A** | Select All [23428] [M p.261] | | `edit.selectAll` |
| **Space** | Select Objects [359] [M p.258][T] | every view | tool `select` |
| **Tab** | Select Next Object [650] [M p.258]; while drawing: Enter Coordinates [T][M p.196] | plan | edit tool `edit.selectNext`; the wall tools |
| **Ctrl+J** | Select Same Type [675] | | MISSING (`edit.selectSameType`) |
| **Ctrl+E** | Open Object [651] [T] | | `edit.openObject` |
| **Ctrl+H** | Edit Area [646] | | MISSING (`edit.area`) |
| **Ctrl+D** | Make Parallel/Perpendicular [237] | plan, a wall selected | edit tool `edit.parallel` |
| **Ctrl+G** | Center Object [663] | plan, selection | edit tool `edit.center` |
| **Shift+F8** | Edit Object Parts [499] | | MISSING (`edit.objectParts`) |
| **Ctrl+F9** | Grid Snaps [880] [M p.194] | | `tools.gridSnaps` |
| **1** | Clear Snaps [20223] (also the hold key that clears extension anchors) | | MISSING (`snaps.clear`) |
| **[ / ] / \\** | Tangent / Perpendicular / Orthogonal Extensions [20099–20101] | | MISSING (`snaps.*Extensions`) |
| **~** | Preferences [439] | | `edit.prefs` |

**Default Settings**

| Key | Command (Chief) [n] | Our id |
|---|---|---|
| **Ctrl+Shift+R** | General Plan/Layout Defaults [511] | MISSING (`defaults.generalPlan`) |
| **Alt+Q** | General Wall Defaults [20168] (no menu item; "press Alt+Q", manual *Wall, Railing and Fencing Defaults*): the Default Settings 'walls' section, with Auto Merge Collinear Walls (`settings.autoMergeCollinearWalls`, on by default) | `defaults.generalWall` (hotkey only) |
| **Ctrl+Shift+Y** | Floor Defaults [518] | `levels.settings` |
| **Ctrl+Shift+U** | Foundation Defaults [519] | `defaults.foundation` (hotkey only) |
| **Ctrl+Shift+I** | Electrical Defaults [520] | `electrical.defaults` |
| **Ctrl+Shift+T** | All Cabinet Defaults [516] | `cabinets.defaults` |
| **Ctrl+Shift+P** | Material Defaults [573] | MISSING (`defaults.material`) |
| **Ctrl+1** | 3D View Defaults [426] | `cameras.viewDefaults` |

**Build**

| Key | Command (Chief) [n] | Where | Our id |
|---|---|---|---|
| **Shift+Q** | Straight Exterior Wall [23754] | plan | tool `wall` |
| **Ctrl+B** | Wall Break, the legacy tool: breaks walls without a selection and stays active [367] [M p.375] | plan | tool `edit-break-wall` (hotkey only) |
| **3** | Break Line = the Add Break edit tool [275] [T] | plan, a wall or CAD object selected | edit tools `edit.addBreak` / `cad.addBreak` |
| **Ctrl+F3** | CAD to Walls [668] | | `cad.toWalls` |
| **Shift+E** | Hinged Door [335] | plan, 3D | tool `door` |
| **Shift+W** | Window [341] | plan, 3D | tool `window` |
| **Shift+T / Ctrl+T** | Base Cabinet [330] / Wall Cabinet [332] | plan, 3D | tools `cabinet-base` / `cabinet-wall` |
| **T** | Soffit [20093] | plan | tool `soffit` |
| **Shift+Y** | Straight Stairs [546] | plan | tool `stair-straight` |
| **Q** | Roof Plane [230] | plan | tool `roof-plane` |
| **2** | Join Roof Planes [231] [T] | plan, a roof plane selected | edit tool `roofs.join` |
| **Ctrl+R** | Build Roof [380] [T] | | `roofs.build` |
| **Ctrl+Shift+S** | Build Framing [382] | | `framing.settings` |
| **Ctrl+F** | Build Foundation [21000] | | `foundation.build` |
| **Shift+X** | Build New Floor [680] | | `levels.addAbove` |
| **F12** | Rebuild Walls/Floors/Ceilings [479] | | `build.rebuild` |

**CAD**

| Key | Command (Chief) [n] | Where | Our id |
|---|---|---|---|
| **W** | Draw Line [360] | plan; layout | tool `cad-line`; `layout.draw.line` |
| **E** | Draw Arc [203] | plan | tool `cad-arc` |
| **K** | Circle [207] | plan; layout | tool `cad-circle`; `layout.draw.circle` |
| **Shift+P** | Rectangular Polyline [218] | plan; layout | tool `cad-rect`; `layout.draw.rect` |
| **Y** | Text [460] | plan; layout | tool `text`; `layout.draw.text` |
| **Alt+A** | Text Line with Arrow [20092] | plan | tool `arrow` |
| **Alt+L** | Leader Line [20229] | plan | tool `leader-line` |
| **Shift+A** | Auto Exterior Dimensions [648] | plan | `annotate.autoExterior` |
| **V** | CAD Block Management [471] | | `cad.blockManagement` |
| **Shift+V** | CAD Detail Management [409] | | MISSING (`cad.detailManagement`) |

**Tools**

| Key | Command (Chief) [n] | Where | Our id |
|---|---|---|---|
| **Ctrl+L** | Library Browser [438] [M p.990][T] | | `window.side.library-browser` (`interior.library`) |
| **Shift+N / Shift+M** | Up One Floor [241] / Down One Floor [240] | plan, 3D | `levels.up` / `levels.down` |
| **Shift+N / Shift+M** | Page Up [20057] / Page Down [20056] [M p.1417] | layout | `layout.prevSheet` / `layout.nextSheet` |
| **F9** | Reference Floor Display [410] [T] | | `levels.reference` |
| **Ctrl+Shift+G** | Change Floor/Reference [685] | | `levels.change` |
| **\`** | Display Options [406] | | `window.side.layers` |
| **Ctrl+M** | Master List [569] | | `estimating.prices` |

**3D**

| Key | Command (Chief) [n] | Where | Our id |
|---|---|---|---|
| **Shift+J** | Full Camera [431] | plan | tool `camera` |
| **Shift+K** | Perspective Full Overview [395] | plan, 3D | `cameras.perspectiveOverview` |
| **H** | Orthographic Full Overview [713] | plan, 3D | `cameras.orthoOverview` |
| **Shift+G** | Orthographic Floor Overview [714] | plan, 3D | `cameras.orthoFloorOverview` |
| **Shift+H** | Cross Section/Elevation [716] | plan | tool `section` |
| **Shift+F12** | Backclipped Cross Section [717] | plan | tool `section-back-clipped` |
| **Shift+C** | Plan Materials [570] | | `materials.planMaterials` |
| **Alt+O / Alt+P / Alt+D / Alt+T** | Mouse-Orbit / Mouse-Pan / Mouse-Dolly / Mouse-Tilt Camera [820–822, 20185] | 3D | `view3d.orbit` / `.pan` / `.dolly` / `.mouseTilt` |
| **Alt+Shift+O / T / D / P** | Keyboard-Orbit / Tilt / Dolly / Pan Camera [20187–20190] | 3D | `view3d.keyOrbit` / `.keyTilt` / `.keyDolly` / `.keyPan` |
| **Ctrl+Alt+S** | Start Camera Spin [20150]; Esc stops it [M Repositioning Cameras] | camera views and overviews | `view3d.spin` (hotkey only) |
| **F, B, L, R, U, D** | Move Camera Forward, Backward, Left, Right, Up, Down [490–497] | 3D | `view3d.moveForward` ... `view3d.moveDown` |
| **I / O** | Move Camera In / Out [472, 473] | 3D | `view3d.orbitIn` / `view3d.orbitOut` |
| **Shift+B, L, R, U, D, I, O** | The same moves; Chief redraws only when Shift is released [23466–23472] [M Repositioning Cameras] | 3D | the same ids (we redraw each time) |

**View, Window, Help**

| Key | Command (Chief) [n] | Our id |
|---|---|---|
| **F5** | Refresh Display [400] [M p.219] | `view.refresh` |
| **F8** | Color [427] | `view.color` |
| **Shift+F9** | Reference Grid [20108] | `view.grid` |
| **Alt+F3** | Drawing Sheet [20064] | `view.drawingSheet` |
| **Shift+Z** | Zoom [401] | tool `window-zoom` |
| **Num + / Num -** | Zoom In [590] / Zoom Out [403] (names inferred from the numbers) | `window.zoomIn` / `window.zoomOut` |
| **F6** | Fill Window [404] [M p.185][T] | `window.fillWindow`; `layout.fitSheet` in a layout (the page) |
| **Shift+F6** | Tile Vertically [4005] [M p.182][T] | `window.tileV` |
| **F7** | Swap Views [434] [M p.182] | `window.swap` |
| **Ctrl+Tab / Ctrl+Shift+Tab** | Select Next / Previous Tab [M p.182][T] | `window.nextTab` / `window.prevTab` |
| **F1** | Launch Help (context-sensitive) [M p.33][T] | `help.launch` |

**Editor keys** (not in the keymap; the plan editor handles them):

| Key | Command (Chief) | Source | Our id |
|---|---|---|---|
| **Esc** | Cancel Selection / Previous Command [20151]: cancels the selection or the action in progress; with nothing to cancel, reactivates the previous tool | [M p.169] | editor |
| **Shift+Esc** | Next Command [20142] (walks forward through up to 100 recent tools) | [M p.169] | editor |
| **Arrow keys** | Nudge the selection by the Snap Unit. With nothing selected: scroll the plan by the Arrow Key Scroll Distance (12", 300 mm), move the camera in 3D | [M p.237, p.1163] | editor |
| **Shift+Arrow** | Nudge Further (Reference Grid size: 48", 1 m metric). X18: nudges by the grid. With nothing selected in plan: scroll the view | [M p.185, p.237][N] | editor |
| Enter | Closes most dialogs and applies (OK) | [M p.24] | dialogs |
| Ctrl+Tab / Ctrl+Shift+Tab (or Ctrl+F6 / Ctrl+Shift+F6) **inside dialogs** | next / previous panel | [M p.20] | Agent D |

**Reserved keys whose command we cannot name** (in the X18 file, not in the
public list): L in plan [202], Shift+S [505], Ctrl+K [676], Ctrl+0 [683],
J [873], P [20043]. Nothing else may bind them.

**Not X18 defaults** (they appear only in public lists, not in the X18 file;
never bound): 4–9 snap toggles, F10 Angle Snaps (the tutorial names it; F10
is also Windows' menu-bar key), F11 Bumping/Pushing, Shift+F11 Object Snaps,
N/W field of view, - and / zoom, Alt+F, Alt+I, Ctrl+Shift+Q. Save As,
Duplicate, Tool Search, Default Settings and Auto Interior Dimensions have
no default key.

**Extra keys we keep** (bound, never shown in menus, none of them an X18
key): Ctrl+Shift+Z redo, Backspace delete, PageUp / PageDown floor up /
down, Ctrl+F4 close view, the layout's - = + and Home zoom, the Materials
List's Ctrl+F find, the walk-through's W A S D.

**Hold-keys while dragging an edit handle or drawing.** These are temporary edit behaviours [M p.253–256, p.190–192]. While a mouse button is held in a drag, draw or marquee, the key router never runs a hotkey for a letter, digit, Space, Del, Tab, Enter or any Ctrl or Alt combination (so holding Shift and pressing Z mid-drag is not Zoom, and Ctrl+X with Ctrl held is not Cut); the active tool still gets typed lengths and Tab first, and Esc still cancels.

| Hold | Effect | Our support |
|---|---|---|
| Ctrl | unrestricted movement (no snaps, no bumping) | editor: no angle, grid or object snaps (walls still join within the wall thickness); a Select drag moves off the grid |
| Shift | restrict angles to 90°/45° (Restrictive Angle Snaps) | editor |
| Alt (or right mouse button) | Alternate edit behaviour; continuous drawing. Alt tapped during a drag never focuses the menu bar | continuous drawing: the straight wall tools, Foundation Wall and Deck Railing (right-drag, Alt+drag or Alt+click); Alternate: a wall's Move handle with Alt moves in any direction at Allowed Angles. Right-button editing and Alternate for other objects: MISSING. Alt and the menu bar: menus.ts |
| Z or / | Move edit behaviour | MISSING (cheap) |
| Alt+Z or Alt+/ | Default edit behaviour | MISSING (cheap) |
| X or . | Resize | MISSING (skip) |
| C | Concentric | MISSING (skip) |
| F | Fillet | MISSING (skip) |
| S | suspend Object Snaps (extension snaps still work) | editor, whenever S is down: hovering before a click, between the clicks of continuous drawing, during a drag |
| 1 | clear extension anchors | MISSING (cheap) |
| any two mouse buttons | cancel the operation (same as Esc) | editor: a press or move that carries two buttons; the selection ends too when nothing was being dragged (a click mode keeps it, as with Esc) |

Shift, Ctrl, Alt and S take effect when pressed or released, without moving the mouse.

### 5.2 Conflicts with our earlier keys, and the decision

**Chief wins.** Every key X18 uses means what it means in X18, in the views
where X18 uses it. Our earlier keys that X18 does not use stay available as
the opt-in hotkey preset *"Classic Open 3D House Designer keys"* (pref
`hotkeyPreset: 'classic'`), only in the Floor Plan and only when they are not
X18 keys there. The preset never assigns a hold key (S, F, Z, X, C).

| Our key before | Ours | X18 meaning | Decision |
|---|---|---|---|
| V | Select Objects | CAD Block Management | **X18**; Space is Select Objects |
| W | Wall | Draw Line | **X18**; Shift+Q is Straight Exterior Wall |
| I | Interior Wall | Move Camera In (3D only) | classic preset, plan only |
| D | Door | Move Camera Down (3D only) | classic preset, plan only; Shift+E is Hinged Door |
| N | Window | none (Shift+N is Up One Floor) | classic preset; Shift+W is Window |
| O | Empty Opening | Move Camera Out (3D only) | classic preset, plan only |
| S | Straight Stair | hold S = suspend Object Snaps | never bound; Shift+Y is Straight Stairs |
| B | Base Cabinet | Move Camera Backward (3D only) | classic preset, plan only; Shift+T is Base Cabinet |
| E | Outlet | Draw Arc | **X18** |
| P | Material Painter | reserved [20043] | never bound |
| R / Shift+R | Rotate 90° (editor) | Move Camera Right (3D only) | classic preset, plan only; otherwise the Rotate handle or Transform/Replicate |
| F / Shift+F | Flip hinge / flip swing | hold F = Fillet; F = Move Camera Forward (3D) | removed; Change Opening/Hinge Side and Change Swing Side are on the door Edit Toolbar |
| 1–3 | Plan / Split / 3D layouts | 1 Clear Snaps, 2 Join Roof Planes, 3 Add Break | **X18**; layouts are tabs and tiling (§1.3) |
| 4 / 5 | Walk / Layout | none | classic preset |
| Home | Fit plan | none | classic preset; **F6** Fill Window |
| F1 | Keyboard Shortcuts | Launch Help | **X18**; the list is Tools > Toolbars and Hotkeys > Create Hotkey List |
| Space (hold + drag) | Pan | Space = Select Objects | **X18**: middle-drag pans (plan and layout) |
| Right-drag | Pan | right-click = select + contextual menu; right-drag = Alternate behaviour | **Chief** (§6) |
| Shift (while drawing) | Free angle | Shift = restrict to 90°/45°; Ctrl = unrestricted | **Chief** |
| PageUp / PageDown | Floor up / down | none (Shift+N / Shift+M) | kept silently |
| Ctrl+D | Duplicate | Make Parallel/Perpendicular | **X18**; Duplicate has no key (plan and layout) |
| Ctrl+Shift+S | Save As | Build Framing | **X18**; Save As has no key |
| Alt+Shift+V | Paste Hold Position | Paste Special | **X18**: Paste Hold Position is Ctrl+Alt+V |
| Ctrl+F | Tool Search | Build Foundation | **X18**; Tool Search has no key (as in Chief) |
| F10 | Angle Snaps | none in the X18 file | removed |
| Ctrl+B / 3 | Add Break (one selected wall) | Ctrl+B Wall Break tool; 3 Add Break | **X18** |
| Ctrl+F4 | Close View (shown) | none | kept silently |
| Ctrl+Shift+Z | Redo alias | none | kept silently |
| Backspace | Delete | none | kept as an alias of Delete |

### 5.3 Keymap implementation

- **`src/core/ui/hotkeys.ts`** holds the data: `DEFAULT_KEYMAP` (`{ [commandToolOrEditToolId]: string[] }`, the first key is the one shown), `SILENT_KEYS`, `KEY_SCOPES` (`plan`, `3d`, `layout`, or `model` = plan and 3D), `X18_RESERVED_KEYS` (every X18 key plus the six unnamed ones), key parsing (`parseShortcut`, `eventKey`: physical keys, so \` [ ] \\ and Num + / Num - work on any layout; ~ is Shift+\`; an IME or dead key on those keys, such as 半角/全角, runs nothing), display text (Del, Num +, ~) and Electron accelerators. The menus, the Tool Search results, the Edit Toolbar and the tooltips read their hotkey text from here. A command's or tool's own `key` is shown and bound only when it is not an X18 key.
- **`src/core/ui/key-router.ts`** is the one key router, `routeKey`, which the shell calls for every keydown that is not typed into a field: the walk-through's keys; the workspace view's `keyDown`; the active plan tool's `keyDown` (only while the Floor Plan is the active view: typed lengths, Tab / Enter = Enter Coordinates); the hold-key gate (`editor.gestureActive`); `resolveKey`; Tab never leaves the plan or 3D view; then the editor's editing keys (Esc, Del, arrows).
- **`resolveKey`** walks the keymap, the silent keys, commands' own keys, then the classic preset's tool keys (plan) and workspace view keys. A command runs if it is enabled; a tool if it is available in the view (every tool in the plan, tools whose `views` include '3d' in 3D views, only Select Objects elsewhere); an Edit Toolbar id if it applies to the selection and is enabled. A registered id that does not apply falls through to the next id on the same key (Shift+M, W, 3); an id bound in the view that cannot run now still takes the key. A held key runs once, except camera moves, zoom and undo. AltGr never runs a Ctrl+Alt key. Every floor change calls the active tool's `cancel` (`installHotkeys` listens to `App.onLevelChange`), whatever changed the floor: Shift+N / Shift+M, Build New Floor, Change Floor/Reference, the toolbar's floor list or the Project Browser. A wall chain never continues on another floor. Without a `cancel`, a Select drag is dropped, an Edit Toolbar click mode (the CAD edit clicks and Join Roof Planes too) returns to Select Objects (it never reselects, and so never returns to, the floor left) and a tool with a button down gets Esc.
- The HTML menu bar opens a menu for Alt+letter only when that key is not a hotkey that can run in the active view (Alt+T tilts a 3D camera, Alt+L draws a leader line in plan), and never from a held key's auto-repeat (the router uses the repeats of a held hotkey). Alt pressed or released while a mouse button is held never focuses the bar; every pointer move re-reads the buttons, so a release that another listener stopped, or one let go outside the window, does not leave the bar thinking a drag goes on. Releasing Alt after an Alt or Ctrl+Alt hotkey (Alt+F2, Ctrl+Alt+V) is not a lone Alt tap either: the native menu bar never sees that release.
- The native menu's accelerators are display only on Windows and Linux; macOS registers them itself, so there an item shows an accelerator only when it has Cmd or Alt.
- Hold-keys (§5.1) are not commands. The editor handles them (`holdKeys` lists them).
- Customize Hotkeys dialog [M p.169]: a search field ("Show Commands/Hotkeys Containing"), a list of commands with their hotkeys, *Tool Available In* (view types), a description, an *Edit hotkey for this command* capture field (up to 4-stroke sequences allowed in Chief; we allow 1) and **Reset Hotkeys**. MISSING; user overrides would be saved in prefs.

---

## 6. Mouse and navigation

### 6.1 Plan view (and elevations, CAD details, layout)

| Input | Behaviour | Source |
|---|---|---|
| Mouse wheel | Zoom about the pointer, about 10% per notch. Some mouse drivers need Ctrl+wheel. | [M p.185] |
| **Middle button drag** | Pan; the pointer becomes a hand | [M p.15, p.186] |
| Middle click on a tab | Close that tab | [M p.15] |
| Left click (Select Objects) | Select the object (also its label). Click tolerance is 12 screen px (= Snap Distance). The edge nearest the click becomes the *selected edge*. Ours: objects within 4 px (the Snap Distance when smaller) by pick priority, then the nearest; else the nearest object within the Snap Distance (Preferences > Snap Properties); rooms only as background. | [M p.258] |
| Left click with a drawing tool active | Selects only objects of that tool's type (e.g. the Wall tool selects walls). Ours: the straight and curved wall tools select walls (Shift adds, Ctrl toggles), and a double-click with a straight wall tool opens the wall's Specification dialog; a drag draws. | [M p.258] |
| **Right click** | Selects any object whatever tool is active, **and opens the contextual menu**. If a drawing tool is active, a left click on empty space then deselects without using the tool. Ours: with a wall tool, while anything is selected, the first press away from walls only deselects; the next one draws. With any other drawing tool, after a right-click selection, the first left press deselects: away from every object it only deselects, on an object the tool uses it. | [M p.258] |
| Right drag | Alternate edit behaviour while editing or drawing; continuous drawing. Ours: with the straight wall tools (and Foundation Wall, Deck Railing) a right drag draws a wall and starts continuous drawing, as Alt+drag and Alt+click do; right-drag editing in Select Objects is MISSING. | [M p.15, p.253] |
| **Double-click** an object (Select Objects or that object's tool) | Open Object: the Specification dialog | [M p.22] |
| Double-click a toolbar parent or child button | Open its Defaults dialog | [M p.102] |
| Drawing walls, lines, dimensions, stairs | **click-and-drag** from start to end. Doors, windows, cabinets and symbols: **single click**. | [M p.14] |
| Drag an edit handle | Move, resize or rotate according to the handle (§7.2) and the current Edit Behaviour. Esc or both mouse buttons cancels. | [M p.24] |
| **Shift + drag** on empty space (Select Objects) | Marquee; adds to the selection. Ours: also when the drag starts on an object. | [M p.260] |
| **Ctrl + drag** on empty space | Marquee; toggles (objects already selected are deselected). Ours: also from an object. | [M p.260] |
| Shift + drag with a drawing tool active | Marquee-select only objects of that tool's type. Ours: MISSING (with a wall tool, Shift+drag draws a wall at 45°/90°). | [M p.260] |
| Shift / Ctrl + click | Add to the selection / toggle | [M p.261] |
| Marquee mode (Preferences > Edit) | *Select Intersected* · *Select Contained* · *Select by Center* | [M p.146] |
| Plain drag on empty space | **Decision [I]: marquee (Contained)**, as today. The manual documents only Shift/Ctrl marquee, but removing plain marquee would break muscle memory. Our left→right / right→left AutoCAD distinction is removed: the mode comes from the preference. |  |
| Drag on an object's body | Move it (walls move perpendicular to themselves). Ctrl = unrestricted. Bumping/Pushing applies when on. Ours: walls move in snap-grid steps and stick at their original position while Object Snaps are on; the walls joined to them extend or contract along their own lines; Alt moves a wall in any direction at Allowed Angles. | [M p.236–237][I for body drag] |
| Arrow keys | Nudge by the Snap Unit (default 1"). Shift+arrow nudges by the Reference Grid size. With nothing selected, scroll by the Arrow Key Scroll Distance (12", 300 mm). Directions follow the Snap Grid. | [M p.237, p.185] |
| Any two mouse buttons | Cancel, like Esc (a drag, a marquee or a drawing in progress) | [M p.24] |
| Esc | Cancel the action or selection. Press it again with nothing to cancel to return to the previous tool. | [M p.169] |
| Space | Select Objects | [M p.258] |
| Pointer at the view edge while dragging | Auto-scroll (X18); speed set in Preferences > Edit | [M p.146][N] |
| Pinch (trackpad, touch) | Zoom. Two-finger pan works on Windows touch screens only. | [M p.15] |

### 6.2 3D views (camera views, overviews)

| Input | Behaviour | Source |
|---|---|---|
| Mouse wheel | **Zoom by moving the camera**, speed scaled by the distance to the object under the pointer. Shift is faster, Ctrl slower. | [M p.1161] |
| Middle drag | Pan (moves camera position and direction; scaled by line-of-sight length) | [M p.1161] |
| Left click / double-click | Select / Open Object. Selection shows the bounding box and edit handles **on the clicked side**; *Select Next Side* cycles. | [M p.258–259] |
| Right click | Select + contextual menu | [M p.19] |
| **Mouse-Orbit Camera** | Left-drag orbits around the focal point; **right-drag tilts**. *Throw*: release while moving to keep spinning; click to stop. | [M p.1162] |
| **Mouse-Pan Camera** | Left-drag moves the camera without turning it; right-drag orbits | [M p.1162] |
| **Mouse-Dolly Camera** | Drag up/down moves forward/back; drag left/right turns; right-drag tilts | [M p.1162] |
| **Mouse-Tilt Camera** | Drag changes direction, not position; right-drag orbits | [M p.1162] |
| 3D Center Camera on Point · 3D Focus on Object | Click a point to aim at it · click an object to frame it | [M p.1163] |
| Arrow keys | Move the camera per the active *Keyboard* mode (Orbit, Pan, Dolly, Tilt). Increments come from the camera's *Incremental Move Distance / Rotate Angle*. Shift suppresses the redraw until it is released. | [M p.1160, p.1163] |
| Up One Floor / Down One Floor in a camera tab | Move the camera to the next floor | [M p.1160] |
| Full Camera behaviour | Bumps off walls; climbs stairs with Move Camera Forward/Back | [M p.1163] |

**Decisions for our View3D [I]**

- **Overview tabs open with Mouse-Orbit active.** **Full Camera tabs open with Mouse-Dolly active.** The 3D toolbar buttons switch the mode. Space returns to Select Objects. While Select Objects is active, a left-drag on *empty sky or ground* still orbits in overviews, so a new user never gets stuck.
- Our pointer-lock **walk mode** (W A S D + mouse look) stays as the Full Camera's *Keyboard-Dolly* plus an OURS "Walk" toggle on the 3D toolbar. Chief's arrow keys keep working.
- In ortho overviews, navigation centres on the focal point. In perspective views, Preferences > Render chooses camera or focal point [M p.1161].

---

## 7. Plan and 3D appearance

### 7.1 Plan view defaults

| Element | Chief behaviour | Our target values (Agent E) |
|---|---|---|
| Background | *Plan/Detail Background* colour (Preferences > Colors). A 3D view can reuse it [M p.126]. Default white [I]. | `#FFFFFF`, also in dark mode (see §10) |
| Walls | Drawn from the **Wall Type layers**: each layer is a band with its own line and fill from the layer's material *Fill Style* (Wall Layer Specification: Line Style, Fill Style [M p.412–420]). The Main Layer drives joins. Walls display by the "Walls" layers [M p.414]. [I] Residential look: thin black layer lines; framing layers unfilled (white); siding / masonry / concrete layers with their hatch; solid black outer outline. | Draw each layer of the wall type. Layer boundary lines 0.5 px `#000`. Outer faces 1 px `#000`. Fill = the material's plan pattern (a new optional `planFill` on materials; default none). Today's solid grey fill becomes "Fill Wall Layers: off". |
| Doors / windows | Plan symbol in the wall gap: leaf line + **90° swing arc** (doors); frame, sash and glass lines + sill (windows). Header lines dashed when the "Opening Header Lines" layer is on; garage door shown dashed when open [M p.575, p.606]. | Keep our symbols. Swing arc 0.5 px; dashed header lines on a new layer `opening-headers` (off by default). |
| Rooms and labels | A room label shows on the "Rooms, Labels" layer in that layer's Text Style [M p.475]. X18 room labels have their own LABEL panel, text style and fill, and also show in 3D and sections [N]. Content [I]: **name** (line 1) and **interior dimensions** `12' 4" x 10' 0"` (line 2). Area optional. Living area summed per floor [N]. | Line 1 = name, bold, 10 pt at 1/4" scale. Line 2 = interior W × D (off for non-rectangular rooms). Line 3 = area (default off). Room fill none unless the room type sets one. |
| **Selection** | Highlight with *Selection Line* (colour + opacity) and *Selection Fill* (colour + opacity). The bounding box is drawn round the selection. Handles use *Handle Fill*. The selected edge uses *Selected Edge Handle Fill*. Special handles (key frames) use *Secondary Handle Fill* [M p.126]. Default colours [I]. | Tokens: `--sel-line #0A64FF` α 1.0 · `--sel-fill #0A64FF` α 0.12 · `--handle-fill #FFFFFF` with a 1 px `--sel-line` border · `--handle-selected-edge #FF8C00` · `--handle-secondary #00B050` |
| **Edit handles** | Size from Preferences > Edit > Edit Handle Size (default **4 → 9×9 px**, = 2n+1). They do not scale with zoom and hide when they would stack [M p.24, p.145]. | Change our handle kinds: |
| · Move | **Square at the centre** of a box or polyline object or a group. Pointer = 4-headed arrow. Moves orthogonal to the edges [M p.24]. | `move`: 9×9 square with a tiny 4-arrow glyph (was a cross) |
| · Resize/Reshape | **Squares on edges and corners**. Pointer = 2-headed arrow. Not shown for multi-selection [M p.24]. | `corner` and `edge`: squares (edge was a diamond) |
| · Rotate | **Triangle**, placed by the selected edge or the object's front. Pointer = circular arrow. Always shown when zoomed out [M p.25]. | `rotate`: 9 px filled triangle pointing away from the object, 18 px outside the front edge (was a circle) |
| · Line-based (walls, CAD lines) | **End handles** at both ends + a **middle handle** that moves the line perpendicular to itself [M p.263]. Arc-based: 7 handles [M p.265]. *S* and *E* start/end indicators on a selected wall or edge (Preferences > Edit, default on) [M p.145]. | Walls: 2 end squares + middle move square, and a Rotate triangle beside a straight wall (it snaps the wall's direction to Allowed Angles; it moves clear of the wall's temporary dimensions, which take a press first). An end handle turns the wall about its far end at Allowed Angles. Draw "S" / "E" 9 px labels at the ends. |
| · Special | Door Change Swing/Hinge handle; dimension extension handles; label move/rotate handles; schedule column handles [M p.25] | Keep the existing feature handles; restyle them as squares |
| Temporary dimensions | Appear on selection (View > Temporary Dimensions, default on). They locate the selected edge to parallel objects within **Reach**, up to the *Dimension Row Limit*. In 3D they report the width and height of doors, windows and cabinet sides [M p.500, p.482]. Click the number to type a new value; this moves the object; math allowed [M p.511, p.20]. Minimum on-screen size in Preferences > Appearance [M p.125]. Look [I]: dimension style in the selection colour. | Draw in `--sel-line` with tick ends, text 11 px min. Keep the click-to-type overlay. |
| Reference grid | View > Reference Grid. Lines or dots; colour in Preferences > Colors; size per plan (Angle/Grid panel) [M p.122, p.194]. **On by default in the Residential template** [T]. Size [I] 48". | grid lines `--grid-ref #E6E6E6` every 48", major `#D0D0D0` |
| Snap grid | Snap Unit **1"** (plans), 1/16" (layout); *Show Snap Grid* option [M p.122] | 1"; not shown by default |
| Angle snaps | **15°** increments by default; Shift restricts to 45/90 [M p.192] | 15° |
| Object snap indicators | Size and colour in Preferences > Snap Properties. **Snap Distance 12 px** [M p.150]. Extension anchors = **small blue circles**; extension lines = **blue dashed** [M p.191]. Marker shapes [I]: Endpoint □, Midpoint △, Center ○, Quadrant ◇, Intersection ✕, On Object ·, Perpendicular ⊥. | `--snap #FF00FF` markers 7 px; extension `#1E78FF` dashed 4-3. Snap Distance is a preference (Snap Properties > Options, default 12, 1–50 px): the reach of a click and of object snaps |
| Crosshairs | **Blue** crosshairs at the pointer; on by default in plan and elevation views; colour, width, size (% of window) and aperture are preferences [M p.16, p.145] | `#3C78FF` 1 px, 100% size, 0 aperture; toggle View > Crosshairs |
| Pointer | White arrow (Select); tool icon + cross; hand while panning; 4-arrow over Move; ↔ over Resize; ⟳ over Rotate; behaviour icons trail the pointer [M p.16, p.24] | see §1.7 |
| Coordinate indicators | Floating axes at the lower left; fixed axes and origin optional [M p.176] | X red, Y green (Z blue in 3D), 40 px |
| Reference Display (F9) | Another floor drawn as reference [M p.89]. Example in the manual: Floor 1 walls shown **in red** when you go up a floor [M p.82]. | ghost level in `--reference #E05050` α 0.6 (we already render a ghost) |
| Line weights | View > Line Weights; minimum display weight preference [M p.124] | off on screen by default [I] |
| Color off | View > Color shows the plan in black and white or grayscale [M p.125] | CSS/canvas grayscale |

### 7.2 3D view defaults

| Element | Chief | Our target |
|---|---|---|
| Technique | **Standard** for cameras and overviews; Vector View, Physically Based (GPU path tracing), Clay, Glass House, Technical Illustration, Watercolor and Hand Drawn Lines on demand [M p.1224][I default] | Standard |
| Background | Per camera BACKDROP panel: generated sky, HDR or image backdrops, or the plan background colour [M p.1192][I default sky] | today's sky (`#bcd8ee` → `#eaf4ff` gradient) is fine |
| Edges | Standard: no surface edge lines. Vector View: edge lines black and solid at weight 0, unless *Use Layer Settings* [M p.1149] | Standard: none. Vector View = our "lines" technique |
| Selection in 3D | Bounding-box outline + edit handles on the **clicked side**; Select Next Side; temporary dimensions show width and height [M p.258, p.500] | selection colour outline of the bbox; side handles (Agent E) |
| Sun/Moon indicator | bottom-left when moving the sun [M p.148] | optional |
| Axes | floating axes at the lower left [M p.176] | add a small XYZ gizmo |

---

## 8. Specification dialogs, Default Settings and Preferences

### 8.1 Specification dialog layout

Everything in this subsection is [M p.20–24] unless tagged.

```
┌ Wall Specification ──────────────────────────────────────────────────────── ? X ┐
│ ┌──────────────┐┊┌───────────────────────────────┐┊┌───────────────────────────┐ │
│ │ General      │┊│  (settings of the panel)      │┊│[Standard▾][⛶][⟲][●][≡]    │ │
│ │ Structure    │┊│  Wall Type  [Siding-6     ▾]  │┊│                           │ │
│ │ Roof         │┊│  Thickness  [6 1/2"      ]    │┊│      live 3D preview      │ │
│ │ Foundation   │┊│  ☑ Default (dynamic default)  │┊│  "Interior"   "Exterior"  │ │
│ │ Wall Types   │┊│  …                            │┊│                           │ │
│ │ …            │┊└───────────────────────────────┘┊└───────────────────────────┘ │
│ └──────────────┘                                                                │
│ [Number Style…]                                         [ OK ] [Cancel] [Help]   │
└─────────────────────────────────────────────────────────────────────────────────┘
```

- **Title** is "<Object> Specification", e.g. "Wall Specification", "Interior Door Specification" [M p.585].
- **Panel list on the left**, as a tree list. Click a panel, or press Ctrl+Tab / Ctrl+Shift+Tab (or Ctrl+F6). With the list focused, ↑ ↓ move through it. The dialog opens on the **first** panel, or on the last panel visited when that preference is set [M p.20, p.128].
- **Three resizable columns.** The splitters have pale grey vertical grab handles. The dialog is movable and resizable. Size and position are remembered: *Always*, *Per Session* or *Never* [M p.21, p.23, p.128].
- **Preview pane on the right** [M p.22]:
  - It updates when you **click into another field or press Tab**.
  - It shows the view that suits the panel: 3D for General, **plan view** for Fill Style. In plan view it shows the primary and secondary layers.
  - Click in it and the pointer becomes a 4-headed arrow. **Drag to orbit, wheel to zoom.**
  - Walls, doors and windows show **"Interior" / "Exterior"** labels.
- **Buttons above the preview:**
  - Rendering technique drop-down: Standard / Vector View / Glass House / **Plan View**.
  - **Fill Window**.
  - **Mouse Orbit Camera** toggle.
  - **Color** toggle.
  - **Show Line Weights** (plan view only).
  - Object-specific extras, e.g. *Select Cabinet Face Item* for cabinets [M p.23].
- **Bottom row** [I for positions]:
  - **Number Style…** at the bottom left opens the *Dialog Number/Angle Style* dialog [M p.156], i.e. the number format and angle style used in dialogs.
  - **OK · Cancel · Help** at the bottom right.
  - Enter = OK [M p.24].
  - **No Apply button [I]**: edits apply on OK and Cancel discards them. **Decision:** run the dialog on a draft (`store.preview`) so the preview and the plan behind it update live. OK commits as **one undo step**. Cancel rolls back.
- **Values and multi-selection**:
  - Fields accept math: `+`, `-`, `*`, ` /`, one operation at a time [M p.20].
  - **Multi-selection** [M p.22]:
    - A field whose values differ shows **"No Change"**. Typing **N** restores No Change.
    - A check box whose values differ shows a **solid fill**.
    - Some fields show a "No Change" radio button.
- **Dynamic defaults** [M p.103] appear as a **Default** check box beside the value, a "Use Default" choice in a drop-down, or an *Active Defaults* icon in the field.
- **Open it from:**
  - double-click,
  - the Open Object edit button or Ctrl+E,
  - Tools > Active View > Edit Active View (view spec),
  - a schedule row (Open Row Objects) [M p.21–22].
- **Our implementation (Agent D)** builds the dialog from the existing `registerProps` sections.
  - Each `PropSection.title` maps to a Chief panel name through `src/core/ui/spec-panels.ts`, a table per entity type.
  - Unmapped sections become their own panels after the mapped ones, so nothing is lost.
  - Sections with the same Chief panel are concatenated.
  - The preview uses a small `View3D`-like renderer that builds only the selected refs (builders filtered by `MeshMeta.ref`), or `buildDisplayList` clipped to the refs for the Plan View preview.

### 8.2 Panel lists (Chief, in order)

| Dialog | Panels | Source |
|---|---|---|
| **Wall Specification** | General · Structure · Roof · Foundation · Wall Types · Wall Cap (X18) · Wall Covering · Rail Style* · Newels/Balusters* · Rails* · Layer · Materials · Label · Components · Object Information · Schedule (*railings/fencing only) | [M p.422–440] |
| **Door Specification** (Interior/Exterior) | General · Options · Casing · Lintel · Sill/Threshold · Lites · Jamb · Arch · Hardware · Shutters · Opening Indicators · Rough Opening · Framing · Energy Values · Layer · Materials · Label · Manufacturer · Components · Object Information · Schedule | [M p.585] |
| **Window Specification** | General · Options · Casing · Lintel · Sill/Threshold · Sash · Frame · Lites · Shape · Arch · Treatments · Shutters · Opening Indicators · Rough Opening · Framing · Energy Values · Layer · Materials · Label · Manufacturer · Components · Object Information · Schedule | [M p.618] |
| **Room Specification** | General · Structure · Deck* · Deck Support* · Moldings · Wall Covering · Layer · Fill Style · Materials · Label (X18) · Components · Object Information · Schedule (*deck rooms) | [M p.464–475][N] |
| **Cabinet Specification** (Base/Wall/Full Height) | General · Box Construction · Front/Sides/Back · Door/Drawer · Accessories · Opening Indicators · Moldings · Layer · Fill Style · Materials · Label · Components · Object Information · Schedule · Manufacturer | [M p.668] |
| **Fixture / Furniture / Appliance** (Symbol Object Specification) | General · Light Data (lights) · Options · Advanced Sizing · Opening (door/window symbols) · Plan View · Layer · Fill Style · Materials · Label · Components · Object Information · Schedule · Manufacturer | [M p.1029] |
| **Roof Plane Specification** | General · Options · Structure · Rafter Tails · Ridge Caps · Gutter · Frieze · Shadow Boards · Polyline · Selected Line · Line Style · Fill Style · Arrow · Materials · Label · Components · Object Information · Schedule | [M p.845] |
| **Build Roof** (roof defaults) | Roof · Options · Structure · Rafter Tails · Ridge Caps · Gutter · Frieze · Shadow Boards · Materials · Roof Styles | [M p.823][I for order] |
| **Staircase Specification** | General · Style · Stringers · Plan Display · Railing · Newels/Balusters · Rails · Line Style · Fill Style · Materials · Arrow · Components | [M p.802] |
| **Floor N Defaults** (Floor Level Defaults) | Structure · Moldings · Fill Style · Materials. The settings match the Room Specification panels, as floor defaults. Opens when you add a floor; double-click the Floor Tools parent button to open it. | [M p.762] |
| **Plan View Specification** | General · Selected Defaults · Reference Display | [M p.179] |
| **Camera Specification** | Camera · Positioning · Below Grade · Selected Defaults · Plan Display · Backdrop · Layer · Label | [M p.1186] |
| **Dimension Defaults** | General · Setup Automatic · Setup Temporary · Locate Manual · Locate End to End · Locate Centerline · Locate Interior · Locate Auto Exterior · Locate Auto Room · Locate Auto Elevation · Locate Elevations · Primary Format · Secondary Format · Extensions · Layer · Arrow · Text Style | [M p.478–492] |

**Mapping our sections → Chief panels** (starter table for `spec-panels.ts`; Agent D completes it by reading each feature's `registerProps`):

- Wall
  - "Wall" → General
  - "Wall Type" → Wall Types
  - "Roof" → Roof
  - "Foundation" → Foundation
  - "Railing" → Rail Style
  - "Moldings" → Wall Covering
  - "Materials" → Materials
- Opening / door / window
  - "Door"/"Window" → General
  - "Trim" → Casing
  - "Glass"/"Grilles" → Lites
  - "Hardware" → Hardware
  - "Framing" → Framing
  - "Materials" → Materials
- Room
  - "Room" → General
  - "Ceiling" → Structure
  - "Moldings" → Moldings (also the target of `moldings.editSelected`)
  - "Materials" → Materials
  - "Label" → Label
- Cabinet (the cabinets feature names its panels itself)
  - "Cabinet", "Countertop", "Backsplash", "Toe Kick", "Options" → General
  - "Box Construction" → Box Construction
  - "Face Items" (face item editor), "Show Open" → Front/Sides/Back
  - "Doors & Drawers" → Door/Drawer
  - "Moldings" (crown, light rail, base molding) → Moldings
  - "Finish" → Materials
  - "Label" → Label
- Object
  - "Object" → General
  - "Light" → Light Data
  - "Materials" → Materials
- Roof plane
  - "Roof Plane" → General
  - "Structure" → Structure
  - "Gutter" → Gutter
- Stair
  - "Stair" → General
  - "Railing" → Railing
- Shared panels
  - Our "Layer" section → Layer
  - Schedule fields → Schedule
  - Estimator fields → Components

### 8.3 Default Settings dialog (X18, searchable)

The behaviour is [M p.101–102].

- A modeless-looking dialog titled **Default Settings** with:
  - a **Search** field at the top (new in X18 [N]): typing filters the tree;
  - a **tree list** of categories with ▸ arrows;
  - **Edit** and **Close** buttons.
- Double-click an item, or select it and press Edit, to open its own defaults dialog. That dialog is itself paneled, like §8.1.
- Several similar items can be multi-selected and edited together (Shift/Ctrl), e.g. several floors or several wall defaults.
- Items with Multiple Saved Defaults (Dimensions, Text, Callouts, Markers) open a Saved Defaults manager.
- Double-click a toolbar parent button to open this dialog filtered to that family.

**Tree** (categories [M]; order [I], alphabetical as in X18). Our `registerDefaultsSection` ids are in brackets. `← id` names an existing command that opens that node directly.

```
Cabinets ▸ Base Cabinet · Wall Cabinet · Full Height Cabinet · General Cabinet    [cabinets-base|wall|tall|general] ← cabinets.defaults opens all four (the active cabinet tool's first)
CAD ▸ General CAD · Arrows · Line Styles                                          (cad-general, cad-arrows, cad-line-styles)
Camera Tools ▸ 3D View Defaults · Full Camera · Overviews · Cross Section/Elevation · Wall Elevation · Walkthroughs   [cameras]
Default Sets                                                                       (MISSING skip)
Dimension ▸ Dimensions · Auto Story Pole Dimensions                                [dimensions] ← annotate.dimDefaults
Doors ▸ Door Defaults (Hinged, Sliding, Pocket, Bifold, Garage, Barn, Shower…)     [doors]
Electrical ▸ Electrical · Rope Light                                               [electrical]
Floors and Rooms ▸ Floor Levels ▸ Floor 0 … Floor N · Room Types ▸ … · Room Labels · Moldings   [floors, room-labels, moldings] ← levels.settings, moldings.defaults
Foundation                                                                          [foundation]
Framing ▸ Floor · Ceiling · Wall · Roof · Trusses · Deck                           [framing]
Layer Sets                                                                          (→ Active Layer Display Options)
Layout                                                                              (layout feature settings)
Materials ▸ Material Defaults · Materials List / Estimating (OURS)                 [estimating]
Plan ▸ General Plan Defaults · Location and North (OURS) · Sun and Time Zone       [location, sun]
Roofs and Custom Ceilings ▸ Build Roof · Skylight · Dormer · Tray Ceiling          [roofs]
Schedules ▸ Door · Window · Room · Cabinet · Electrical · Fixture …                (schedules feature)
Stairs and Ramps ▸ Stairs · Ramps · Landings                                       [stairs]
Structural Member Reporting                                                        (MISSING skip)
Terrain ▸ Terrain · Driveways · Sidewalks · Plants · Fencing                       [site]
Text, Callouts and Markers ▸ Text · Rich Text · Callouts · Markers · Text Styles  [text]
Walls ▸ General Wall Defaults (wall types, Auto Merge Collinear Walls) · Exterior/Interior Wall · Foundation Wall · Glass Wall · Half-Wall · Railing · Deck Railing · Fencing   [walls]
Windows ▸ Window Defaults                                                          [windows]
```

`registerDefaultsSection` gains an optional `path: string[]`, e.g.
`['Floors and Rooms','Room Labels']`, and optional `keywords` for search. A
section with no `path` goes under its `title` at the top level.

### 8.4 Preferences dialog

The dialog is global, not per file. It opens from Edit > Preferences on
Windows and the app menu on macOS, and works without a plan open [M p.123].
Panels in the manual's order [M p.123–155]:

1. **Appearance**:
   - Contextual Menus (+ Click Twice to Display).
   - Status Bar on/off and its fields (§1.6).
   - Line Weights (Show, Minimum Display Weight).
   - Display (Images in colour, Menus > Show Icons, Color Off is B&W/Grayscale).
   - **Toolbars**: Child Tool Palette / Drop Down, Scale Toolbar Icons for High DPI, **Button Size**.
   - Minimum Display Size of temporary dimensions and labels.
2. **Colors**:
   - View Colors: Plan/Detail Background, Layout Background, Preview Background, Selection Line + opacity, Selection Fill + opacity, Handle Fill, Secondary Handle Fill, Selected Edge Handle Fill, Snap Grid, Reference Grid, Reset.
   - **Interface Colors**: System / Force Light / Force Dark / Custom Color Theme (theme table, Copy, Rename, Delete, element colours, Toolbar Button/Image Backgrounds, *Use Dark Mode Toolbar Buttons* [N]).
3. **Dialogs/Side Windows**: Save Dialog Size/Position (Always / Per Session / Never), Open Dialogs to the Last Panel Visited, Dialog Previews technique, Material Previews, Side Window Drag Docking, Top/Bottom docking per side window.
4. **Library Browser**: Include Web Results, Enable Filtering, Rename behaviour, Show Names in Tile Mode, Double-Click Closes Browser, Preview technique, Lock Panels, Section Title Bars, Reset Panel Layout.
5. **Project Browser**: panel layout, filter and file options.
6. **Text**.
7. **Pattern Editor**.
8. **General**: Undo levels, Check for Updates, Startup, Dashboard, Troubleshooting, Defaults, Pinch Zoom Sensitivity.
9. **File Management**: Auto Save, File Locking, Recent Document List, Thumbnails, Auto Archive.
10. **Folders**.
11. **Project Management**.
12. **Ruby**.
13. **New Plans**: units for new plans and layouts, default templates, designer/client info.
14. **Unit Conversions**.
15. **Time Tracker**.
16. **Architectural**: Walls, Stairs, Skylight Ceiling Hole Default.
17. **CAD**.
18. **Edit**:
    - Crosshairs (enable in plan/elevation, enable in perspective, synchronise, colour, width, size %, aperture).
    - Selection (Edit Handle Size = 4, Edit Handle Tolerance = 0, Show Start and End Indicators and their size).
    - Marquee Selection mode.
    - Automatic View Scrolling + 2D/3D speed.
19. **Coordinate System**: axes and origin indicators per view type, colours, line length, label height, Sun/Moon indicator.
20. **Behaviors**: Rotate/Resize About (Object Center / Current Point), Rotate Jump, Center/Reflect Find Angles, Primary Movement (Orthogonal / Polar), Continuous Drawing *Stop When Connected*, Edit Type (Default…Fillet), Concentric Jump, Behavior Indicators. Ours: the wall tools read Stop When Connected from pref `stopWhenConnected` (default on); there is no checkbox yet.
21. **Snap Properties**:
    - Objects in History.
    - **Snap Distance 12**. Ours: Snap Properties > Options (`editPrefs().snapDistance`, 1–50 px).
    - Maximum Bump Distance.
    - Snap Cabinets After Paste.
    - Always Snap Walls on Allowed Angles. Ours: walls always do while Angle Snaps are on (`SnapOptions.preferAngle`); no checkbox.
    - Snap Indicator size and colour; Extension and Angle Snap Grid colours.
    - Object Snaps (Endpoint, Midpoint, Center, Quadrant, On Object, Points/Markers, Intersection) and Extension Snaps (Tangent, Perpendicular, Orthogonal).
    - Bumping/Pushing, Bumping for Type-in, Dimension Line Separation Snaps, Angle Snaps, Angle Increment Override (Shift).
22. **Master List**.
23. **Render**: includes the camera-vs-focal-point navigation centre.
24. **Video Card Status**.
25. **Reset Options**: Reset Message Boxes, Restore Side Windows, Reset dialog sizes, Reset Toolbars.

**Our sections** fold into these panels:

| Our section | Goes to |
|---|---|
| `core` "Units and Drawing" | New Plans (units) and Snap Properties / Edit (grid, snapping) |
| `templates` "New Plans" | New Plans |
| `annotations` "Dimensions" | Appearance > Minimum Display Size (plus anything plan-specific moves to Default Settings > Dimension) |
| `door-window-library` | Library Browser |
| `interior-lighting` | Render |

Panels we have no content for are **listed but disabled** (greyed in the
tree). Agent D shows *Appearance, Colors, Dialogs/Side Windows, Library
Browser, General, New Plans, Edit, Behaviors, Snap Properties, Render, Reset
Options* as live.

---

## 9. Side windows

### 9.1 Library Browser

The behaviour is [M p.990–996, p.1016–1019].

**Layout, top to bottom**

- **Filters panel**:
  - A search field. Its drop-down of suggestions updates as you type. Enter commits the text as a parameter. `Path: Folder/Sub` filters by folder.
  - Active search parameters appear as **rectangular chips** below the field. Click a chip to remove it.
  - Buttons: **Back** and **Forward** through the filter history, **Advanced Search**, and the *Include Web Results* toggle (MISSING, skip).
- **Folders panel**: a tree with categories **Core Catalogs**, (Bonus Catalogs), (Manufacturer Catalogs), **User Catalog** and **Trash**. Grey ▸ expand arrows. Items are always alphabetical. Keyboard: ← → collapse/expand, ↑ ↓ move.
- **Filter Results panel**: the match count in its header, e.g. "Filter Results (128)". **List Mode** (sortable Name column) or **Tile Mode** (thumbnails, names optional). Ctrl+wheel resizes the tiles.
- **Tags panel** (hidden by default): the system tag **Favorites** plus custom tags with colours. Click a tag to filter.
- **Details panel**: Type, Catalog, Folders, Tags, Notes (Edit Notes).
- **Preview panel**:
  - 3D items rotate and zoom with the mouse.
  - Buttons above the preview: Standard / Vector View / Glass House / Plan View, Fill Window, Color.
  - Materials preview on a Teapot (default), Cube, Sphere or 2D Plane, in front of a default room or a backdrop.
- **Toolbar at the bottom**: Settings (which panels show, Section Title Bars, Lock Panels), Tile Mode, Plant Chooser, Update Library Catalogs, Preferences, Search Subfolders, Include Folders in Text Search, Select Libraries.
- Splitters between the panels. Panels can be re-ordered by dragging their title bars.

**Placing from the browser**

1. Click an item. The pointer becomes that item's type icon.
2. Click in a 2D or 3D view to place it. Keep clicking to place more copies.
3. Click Select Objects, or press Space or Esc, to stop.

Other placement rules:

- *Inserted* items (doors and windows into walls; appliances and sinks into cabinets) are placed by clicking the host. A warning says where the item can go.
- *Assigned* items (materials, fill and line styles, moldings) are applied by clicking a surface, like the Material Painter.
- When the pointer shows the **Replace From Library** icon, a click replaces the object under the pointer.
- With *Double-Click Closes Browser* on, double-clicking an item also closes the side window.
- Library items **snap and auto-mount**: on the floor, on a counter, on a wall within 8", or under a wall cabinet.

**Contextual menu** (items vary by type): Update · Cut/Copy/Paste · Copy to User Catalog · Copy Item List · Search in Folder(s) · New ▸ · Regenerate Thumbnail · Delete · Duplicate · Rename (F2) · Add Link · Move to Folder · Tags ▸ · Export Library · Adjust Lights · Open Object/Open Symbol · Manage Folders · Search Attributes · Download Catalog · Expand All/Collapse All · Show in Folder · Restore from Trash. Keyboard: F2 renames, Delete deletes.
Ours: Paint With / Place · Add to Favorites · Show in Folder · Copy Item Name; User Catalog materials also have Open Object… (Define Material on the library entry) and Delete.

**Mapping our data**

- Our `registerCatalogItem` categories become **Core Catalogs ▸ Architectural** (Cabinets, Doors, Windows, Doorways, Electrical, Fireplaces, Stairs), **Interiors** (Appliances, Bath, Kitchen, Furniture, Lighting, Plumbing Fixtures), **Exteriors** (Plants, Outdoor), and **Materials** (by material category).
- The side panels `library`, `openings-library` and `materials` merge into this one window.
- Placement runs through our existing internal tool `place-object` (the Chief pointer-shows-item behaviour above).
- Door and window **style presets** that are not Chief tools become library items under Core Catalogs ▸ Architectural, not Build-menu entries:
  - Doors: `dwl.place.door-slab`, `dwl.place.door-shaker`, `dwl.place.door-double`, `dwl.place.door-entry`.
  - Windows: `dwl.place.window-single-hung`, `dwl.place.window-fixed`, `dwl.place.window-casement`, `dwl.place.window-awning`, `dwl.place.window-hopper`, `dwl.place.window-sliding-2`, `dwl.place.window-garden`, `dwl.place.window-round-top`, `dwl.place.window-transom`, `dwl.place.window-octagon`, `dwl.place.window-round`.
  - Doorways: `dwl.place.opening-arched`, `dwl.place.opening-wrapped`.
  - The presets that match a Chief tool run from the Build menu instead (§2.3).
- Favorites, User Catalog and Trash are cheap, stored in prefs. Web content is skipped.

### 9.2 Project Browser

The behaviour is [M p.54–61].

**Panels**

- **Filters**: text filter with chips; sort by Name / Date Modified / Date Created / Size, ascending or descending; Advanced Search.
- **Project Folders/Tags**: Project Management only. Skip.
- **Projects**: a tree, described below.
- **Details**: Modified, Created, Size, Location, Notes.
- **Preview**: double-click the preview to open the item.
- **Toolbar**: Settings, Update Preview(s), Preferences, Refresh Browser.

**The Projects tree** (Traditional File Management, which is what we have). Only **open** documents are listed. **Open views and the active page show a small green dot** on their icon.

```
▾ ▣ Sample House (plan)
   ▸ CAD Details
   ▾ Cameras            ← by floor: "Camera 1", "Perspective Full Overview"…   [cameras feature saved views]
   ▸ Cross Sections     ← cross sections / elevations / wall elevations           [cameras feature: section, elevations]
   ▾ Floor Levels       ← Floor 0 (Foundation), Floor 1, Floor 2, Attic          [levels]
   ▸ Materials Lists    ← saved estimates                                          [estimating]
   ▾ Plan Views         ← Saved Plan Views ("Working Plan View", "Electrical"…)   MISSING (cheap)
   ▸ Schedules          ← every schedule in the plan                               [schedules]
   ▸ Wall Details       ← framed walls by floor                                    [framing] (skip)
▾ ▤ Sample House (layout)
   ▸ CAD Details
   ▾ Pages              ← icons: Page Template / Used Page / Blank Page          [layout sheets]
   ▸ Tables
```

**Behaviour**

- Click to select. **Double-click opens the view** in a tab, or activates it if it is already open. On a Floor Level, double-click switches the plan's current floor. On a page, it opens the layout at that page [M p.55, p.1417].
- Contextual menu by item type:
  - **Views**: Open View · Close View · Save View · Edit View… (spec) · Duplicate · Rename · Delete · Find in Plan.
  - **Categories**: New View Folder · Expand All · Collapse All · Select All.
  - **Floor Levels**: Floor Defaults… · Delete Floor.
  - **Pages**: Show Page · Insert Before/After · Delete.
- Folders can be added to view categories. Views are dragged into them [M p.60].
- Chief does **not** list materials here. Plan materials are in 3D > Materials > Plan Materials. The task's "materials…" therefore maps to that dialog, not to the Project Browser.

### 9.3 Active Layer Display Options

The behaviour is [M p.208–212].

- A side window docked right that **follows the selection**.
  - Nothing selected: it shows the active **Layer Set**.
  - Objects selected: it shows their **Object Layer Properties**.
- **Layer Set drop-down** at the top; **Name Filter** field.
- **Table columns**: **Name · Used** (icon) **· Disp** (✓) **· Lock** (🔒) **· Color · Fill · Line Style · Line Weight · Text Style**. Sort by clicking a header. Double-click a name to rename it.
- **Buttons** below the table: Select All, New, Copy, Merge, Delete, Find (Find Objects on Layer(s)).
- **Properties for Selected Layer** below the table: Display, Lock, Color, Line Weight, Line Style, Text Style, Fill Style.
- **Options** button: Layer Set Control, Layer Management, Layer Name Filter, Layer Edit Buttons, Layer Properties, Show All Layers, Columns.
- **Ours**: the `layers` side panel becomes this window. Keep our **3D** visibility column as an extra column (OURS). Lock is MISSING (cheap: a `locked` flag per layer that the editor's hit-test respects).

---

## 10. Dark mode and visual style

### 10.1 Chief's look

The character of the program:

- A dense Windows desktop application [I].
- Native title bar and menu bar.
- Flat light-grey chrome.
- Toolbars of 20 px **full-colour, detailed icons** with small blue accents. A blue triangle marks a parent button and a check mark marks active tools [M p.158].
- Segoe UI 9 pt in menus and dialogs.
- Grouped dialogs with plain labels and native controls, and tree lists on the left.
- No rounded "web cards", no large paddings, no shadows except on menus and dialogs.

**Light theme tokens (Agent E puts these in `:root`)** [I]:

| Token | Light | Dark | Use |
|---|---|---|---|
| `--chrome` | `#F0F0F0` | `#2B2B2B` | menu bar, toolbars, status bar, dialog background |
| `--chrome-raised` | `#FFFFFF` | `#333333` | text fields, lists, tree, side-window bodies |
| `--chrome-border` | `#C8C8C8` | `#3F3F3F` | 1 px separators, panel borders |
| `--text` | `#1A1A1A` | `#E6E6E6` | |
| `--text-muted` | `#6B6B6B` | `#A0A0A0` | disabled, hotkey column |
| `--hover` | `#E5F1FB` | `#3A4A5A` | hover on buttons and menu items (Windows blue tint) |
| `--pressed` / active tool | `#CCE4F7` + `#3C8CD7` 1 px border | `#2F4F6F` + `#5AA0E6` | |
| `--accent` | `#0A64FF` | `#4C9BFF` | parent triangles, focus, selection highlight in lists |
| `--tab-active` | `#FFFFFF` | `#1E1E1E` | active view tab (connects to the view) |
| `--tab-inactive` | `#E1E1E1` | `#2B2B2B` | |
| `--menu-bg` | `#F9F9F9` | `#2B2B2B` | popup menus |
| `--plan-bg` | `#FFFFFF` | `#FFFFFF` (*View Colors* are separate from the Interface theme [M p.126]) | |
| fonts | `"Segoe UI", system-ui, -apple-system, sans-serif`, 12 px (= 9 pt) | | |

**Density**

| Element | Size |
|---|---|
| menu bar | 22 px |
| toolbar | 30 px (20 px icon + 5 px padding) |
| view tabs | 24 px |
| status bar | 22 px |
| Edit Toolbar | 30 px |
| dialog field rows | 22–24 px, 6 px gaps |
| side-window title bars | 20 px |

### 10.2 Dark mode (X18)

What X18 offers:

- Preferences > Colors > **Interface Colors** has four options [M p.127][N]:
  - **System** follows the OS light/dark setting.
  - **Force Light**.
  - **Force Dark**.
  - **Custom Color Theme**: locked built-in themes that can be copied, renamed and edited per element; *Toolbar Button/Image Backgrounds*; *Use Dark Mode Toolbar Buttons*.
- On Windows, a few elements change only after a restart [M p.127].
- Dark mode has its own **toolbar button images** [N].
- **View colours are independent of the theme.** The plan background stays white unless *Plan/Detail Background* is changed [M p.126].

**Our implementation (Agent E):**

- `src/core/ui/theme.ts` sets `document.documentElement.dataset.theme = 'light' | 'dark'`. It also tells Electron `nativeTheme.themeSource = 'system' | 'light' | 'dark'` over IPC. Agent A adds the IPC channel `theme:set` in `electron/main.cjs` and `preload.cjs`.
- CSS has `:root` light tokens, `:root[data-theme="dark"]` dark tokens, and `@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) {…} }` for System.
- Icons switch to their dark variants through `currentColor` and accent tokens (§3.5).
- The plan canvas and 3D view use the *View Colors* tokens, not the chrome tokens.
- The Colors panel offers a one-click **"Dark plan background"** preset (OURS convenience; Chief would do it by editing Plan/Detail Background).

---

## 11. Implementation split

Five agents work in parallel. Each **owns** the files listed below. An agent
does not edit another agent's files; it calls the *contract* functions named
here instead. Agree the contracts on day 1 as stubs, so everyone compiles
against them.

### 11.1 Shared-file rules

- **`src/core/registry.ts`**: additive, optional fields only. Each agent adds its own block under a `// --- Agent X: …` comment.
  - **B** adds `description?: string` on `Command` and `Tool`, and the optional EntityType hooks `bounds?`, `reflect?`, `layerOf?` and `setAsDefault?`.
  - **C** adds `dock?: 'left'|'right'|'bottom'`, `defaultVisible?: boolean` and `title?: string` on `SidePanel`, and `kind?: ViewKind` on `WorkspaceView`.
  - **D** adds `path?: string[]` and `keywords?: string[]` on `DefaultsSection` and `PrefsSection`, plus `panel?: string` (the Chief panel name) on `PropSection`.
  - Nobody changes existing signatures.
- **`src/style.css`**:
  - **E** owns the `:root` tokens and the global base styles.
  - Every other agent puts new CSS in its own file (below), imported from its TS module.
  - An agent may *delete* only the old `style.css` block for an element it now owns: `#menubar` (A), `#toolbar` (B), `#statusbar` (B), `#sidepanel` / `#panel-*` / `#workspace` (C), `.dialog*` (D). Those blocks do not overlap, so the merges stay clean.
- **Feature folders (`src/features/*`)** stay untouched except:
  - E's drawing changes in `walls/` and `rooms/` (§11.6);
  - optional one-line `description` additions by B;
  - per-type hooks (`reflect`, `bounds`) that B may add to `walls/`, `openings/`, `core/catalog.ts` (the object type), `annotations/` and `cad-tools/`.
  - All relocation (menus, toolbars, panels) is done **by id** in the agents' central tables. Appendix A is the source.

### 11.2 Contracts (stubs on day 1)

| Contract | Owner | Signature | Used by |
|---|---|---|---|
| Hotkey text | A | `hotkeyText(id: string): string \| undefined` in `core/ui/hotkeys.ts` | B (tooltips, Tool Search), D (Customize Hotkeys list) |
| Hold keys | A | `holdKeys: { moveBehaviour: string[]; suspendSnaps: string[]; … }` | E |
| Context menu | B | `openContextMenu(app, refs: EntityRef[] \| null, screen: Vec2, where: 'plan'\|'3d'\|'tab'\|'toolbar')` in `core/ui/contextmenu.ts` | E (right-click in plan / 3D), C (tabs) |
| Edit tools | B | `registerEditTool(…)`, `editToolsFor(app, refs)` in `core/edit-tools.ts` | E (Tab = Select Next), features |
| Status fields | B | `app.ui.setStatus(hint, coords)` (exists) + `app.ui.setStatusField(name, text)` | E, C |
| Views / tabs | C | `app.views.open(kind, opts) → tabId`, `.activate(id)`, `.close(id)`, `.list()`, `.active`, `.tile('v'\|'h')`, `.untile()`, `.swap()`, `.next()`, `.prev()`; `kind ∈ 'plan'\|'camera'\|'overview'\|'elevation'\|'layout'\|'materials-list'` | A (Window menu, open-view list), E (3D views per tab), features (cameras) |
| Side windows | C | `app.ui.sideWindows.toggle(id)`, `.show(id)`, `.isOpen(id)` | A (View menu), B (toolbar buttons) |
| Spec dialog | D | `openSpecDialog(app, refs: EntityRef[])`; `openDefaults(filter?: string)`; `openPreferences(panel?: string)` | B (Open Object, parent double-click), E (double-click) |
| Theme | E | `setInterfaceTheme('system'\|'light'\|'dark')`, CSS tokens (§10) | everyone's CSS |

### 11.3 Agent A: menus, native Electron menu, hotkeys

- **Owns:**
  - `src/core/ui/menus.ts` (MENU_ORDER, menu rendering, shortcut parsing)
  - new `src/core/ui/menu-bar.ts` (§2 as data: the tree, order, separators, `→ id` bindings, disabled placeholders for MISSING items)
  - new `src/core/ui/hotkeys.ts` (§5 keymap, user overrides, Customize Hotkeys dialog, Create Hotkey List)
  - new `src/core/ui/css/menus.css`
  - `electron/main.cjs`, `electron/preload.cjs` (native menu, IPC: `menu:set`, `menu:invoke`, `theme:set`)
- **Delivers:**
  - the twelve menus in Chief order, with every id from Appendix A at its place;
  - hotkeys from §5;
  - the classic-keys preset;
  - the native menu on Windows/macOS and the HTML menu in the browser;
  - macOS app menu.
- **Does not touch** `commands.ts`. Labels are overridden in `menu-bar.ts`, e.g. "Open…" → "Open Plan…".

### 11.4 Agent B: toolbars, icons, Tool Search, Child Tool Palette, Edit Toolbar, contextual menus, status bar

- **Owns:**
  - `src/core/ui/toolbar.ts`
  - new `src/core/ui/toolbar-layout.ts` (§3 rows, configurations, parent families)
  - new `src/core/ui/icons.ts` (all icons, light and dark)
  - new `src/core/ui/toolsearch.ts`, `toolpalette.ts` (renders into a side window from C), `edittoolbar.ts`, `contextmenu.ts`, `statusbar.ts`
  - new `src/core/edit-tools.ts` (registry + the common tools of §4.2)
  - new `src/core/edit-tools-builtin.ts` (object-specific tools of §4.3 that wrap existing commands: Reverse Layers, Change Hinge/Swing, room ceiling ▸, Calculate Materials for Room, Send to Layout, painter scopes)
  - new `src/core/ui/css/toolbars.css`
- **Delivers:**
  - two toolbar rows plus per-view-type rows (3D, layout) and the Terrain and Extended configurations;
  - parent buttons in Drop Down and Child-Tool-Palette modes, with double-click → `openDefaults`;
  - Tool Search;
  - the Edit Toolbar above the status bar and identical right-click menus;
  - the status bar fields of §1.6;
  - the Transform/Replicate and Multiple Copy dialogs.

### 11.5 Agent C: view tabs, Window menu tiling, side windows

- **Owns:**
  - `index.html`
  - `src/main.ts` (layout/workspace code → tabs)
  - `src/core/app.ts` (`views` API, side-window API)
  - `src/core/ui/shell.ts`
  - `src/core/ui/panels.ts` (Properties → Object Properties window; Layers → Active Layer Display Options per §9.3)
  - new `src/core/ui/views.ts` (tab bar, tiling, swap/next/prev, open-view list, tab context menu via B's `openContextMenu`; registers `window.tabWindows`, `window.tileH`, `window.tileV`, `window.swap`, `window.nextTab`, `window.prevTab` commands that A places)
  - new `src/core/ui/sidewindows.ts` (docking: left/right/bottom, tabbed/tiled groups, undock/float, persistence, "Restore Side Windows")
  - new `src/core/ui/library-browser.ts` (§9.1, built on `catalog` and `materials` data; supersedes the `library`, `openings-library` and `materials` panels)
  - new `src/core/ui/project-browser.ts` (§9.2; supersedes the `cameras` panel; reads levels, camera views, layout sheets, schedules and estimates through their feature APIs)
  - new `src/core/ui/css/views.css`, `sidewindows.css`
- **Coordinates with E**: 3D rendering per tab. View3D becomes instantiable per tab, or one renderer re-targeted to the active tab's canvas.
- **Delivers:**
  - every former layout and workspace view as a tab type;
  - the default dock (Library | Project tabbed on the right, Tool Palette on the left);
  - the `estimate` panel retired into the Materials List tab.

### 11.6 Agent D: specification dialogs, Default Settings, Preferences

- **Owns:**
  - `src/core/ui/dialog.ts`, `src/core/ui/fields.ts` (Windows-style controls, "No Change" multi-value states, math in fields, Default check boxes)
  - `src/core/commands.ts` (the Preferences and Default Settings code; core File/Edit commands untouched apart from that)
  - `src/core/prefs.ts`
  - new `src/core/ui/specdialog.ts` (§8.1 frame, panel tree, splitters, preview pane, Number Style, OK/Cancel/Help, draft/commit)
  - new `src/core/ui/spec-panels.ts` (section → Chief panel table, §8.2)
  - new `src/core/ui/defaults-dialog.ts` (§8.3 searchable tree)
  - new `src/core/ui/prefs-dialog.ts` (§8.4 panels; hosts the colour and theme settings that call E's `setInterfaceTheme`)
  - new `src/core/ui/css/dialogs.css`
- **Delivers:**
  - Open Object for every entity type;
  - double-click integration (E calls `openSpecDialog`);
  - parent and child button double-click to defaults (B calls `openDefaults`);
  - the Preferences dialog with Chief's 25 panels (live or greyed).

### 11.7 Agent E: plan and 3D appearance, selection and handles, mouse, dark mode

- **Owns:**
  - `src/core/render2d.ts`, `src/core/editor2d.ts` (handles, selection colours, temporary dimensions style, crosshairs, snap indicators, cursor icons, mouse map of §6.1, hold-keys from A, right-click → B's `openContextMenu`, double-click → D's `openSpecDialog`, Space/Esc/Tab, arrow nudging)
  - `src/core/drawing.ts` (if new primitive styles are needed)
  - `src/core/view3d.ts` (Mouse-Orbit/Pan/Dolly/Tilt modes, wheel and middle-drag, per-tab instances with C, 3D selection styling)
  - `src/style.css` tokens
  - new `src/core/ui/theme.ts`
  - the drawing code in `src/features/walls/` (layered wall display) and `src/features/rooms/` (room label format)
- **Delivers:**
  - §7 visuals and §6 behaviour;
  - the §10 light and dark tokens;
  - the `system` / `light` / `dark` switch, with A's IPC for `nativeTheme`.

### 11.8 Order of work and acceptance

1. **Day 1:** contract stubs (§11.2) merged first by whoever finishes them. Each agent works behind them.
2. **Acceptance:**
   - Every id in Appendix A is reachable at its listed place, by menu, toolbar, Edit Toolbar, contextual menu or side window. A test can iterate the registries and query `menu-bar.ts`, `toolbar-layout.ts` and `edit-tools.ts`.
   - The default keymap equals §5.1.
   - Nothing in the UI says "Openings", "Interior", "Annotate", "Site" or "Split" as a top-level menu or layout button.
   - `npm test` and the existing integration tests still pass.

---

## Appendix B. Entity type capabilities today (from the registry dump)

| Entity type | translate | rotate | copy/paste | remove | handles | open | custom drag |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| object (library objects, cabinets, fixtures, electrical devices) | ✓ | ✓ | ✓ | ✓ | ✓ | – | – |
| wall | ✓ | ✓ | ✓ | ✓ | ✓ | – | ✓ |
| opening | ✓ | – | ✓ | ✓ | – | – | ✓ |
| room | ✓ | ✓ | – | ✓ | – | – | – |
| dimension, text, callout, arrow, north-arrow, revision-cloud, label | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| cad-import | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | – |
| cad, walkpath, stair, beam | ✓ | ✓ | ✓ | ✓ | ✓ | – | – |
| camera, deck, run (pipe/duct), roofPlane, terrain-mod, elev-line, property-line, paved, fence | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | – |
| elev-point | ✓ | ✓ | ✓ | ✓ | – | ✓ | – |
| terrain | ✓ | ✓ | – | ✓ | ✓ | ✓ | – |
| skylight, dormer | ✓ | – | ✓ | ✓ | – | – | – |
| wire | – | – | – | ✓ | – | – | – |
| foundation | – | – | – | ✓ | – | ✓ | – |

"open" ✓ means the type has its own `open()`. Today all other types fall back
to showing the Properties panel. In the new UI they fall back to the
generated Specification dialog (§8.1). Missing hooks needed by §4:
`bounds` (Center, Align, Revision Cloud Around), `reflect` (Reflect, Reverse
Plan), `layerOf` (Object Layer Properties) and `setAsDefault`.

---

## Appendix A. Every registered id and where it goes

This table was generated from a dump of the live registries: core modules plus
every feature loaded through `src/features/index.ts`. A script checked that
**all 351 entries have a placement**: 246 commands, 79 tools, 17 tool groups,
7 side panels and 2 workspace views. "Today" is our current menu path and key
(`[…]`). "Chief X18 placement" is where the item lives in the new UI. When an
item appears in two places (e.g. a Build menu item and its toolbar child),
the menu location is given. For toolbar positions see §3, for Edit Toolbar
positions see §4.

| Kind | Id | Our label | Today (menu path, key) | Chief X18 placement | Note |
|---|---|---|---|---|---|
| command | `file.new` | New Plan | File [Ctrl+N] | File > New Plan |  |
| command | `file.open` | Open… | File [Ctrl+O] | File > Open Plan… |  |
| command | `file.save` | Save | File [Ctrl+S] | File > Save |  |
| command | `file.saveAs` | Save As… | File [Ctrl+Shift+S] | File > Save As… | key dropped (X18: Build Framing) |
| command | `file.sample` | Load Sample House | File | File > Download Sample Plans (relabel "Open Sample Plan") |  |
| command | `edit.undo` | Undo | Edit [Ctrl+Z] | Edit > Undo |  |
| command | `edit.redo` | Redo | Edit [Ctrl+Y / Ctrl+Shift+Z] | Edit > Redo | menu shows Ctrl+Y only; Ctrl+Shift+Z stays a silent alias |
| command | `edit.cut` | Cut | Edit [Ctrl+X] | Edit > Cut |  |
| command | `edit.copy` | Copy | Edit [Ctrl+C] | Edit > Copy |  |
| command | `edit.paste` | Paste | Edit [Ctrl+V] | Edit > Paste > Paste |  |
| command | `edit.duplicate` | Duplicate | Edit [Ctrl+D] | Edit > Paste > Duplicate | OURS; key dropped (X18: Make Parallel/Perpendicular) |
| command | `edit.delete` | Delete | Edit [Delete] | Edit > Delete |  |
| command | `edit.selectAll` | Select All | Edit [Ctrl+A] | Edit > Select All |  |
| command | `edit.prefs` | Preferences… | Edit | Edit > Preferences… |  |
| command | `edit.defaults` | Default Settings… | Edit | Edit > Default Settings… |  |
| command | `view.plan` | Plan | View [1] | Window > open-view list (Floor Plan tab); Project Browser > Floor Levels | key 1 dropped (Chief 1 = clear extension anchors) |
| command | `view.split` | Split (Plan + 3D) | View [2] | Window > Tile Vertically | key 2 dropped (Chief 2 = Join Roof Planes) |
| command | `view.3d` | 3D | View [3] | 3D > Create Perspective View > Perspective Full Overview | key 3 dropped (Chief 3 = Add Break) |
| command | `view.walk` | Walk Through | View [4] | 3D > Create Perspective View > Full Camera (walk = Mouse-Dolly / Keyboard-Dolly) | key 4 dropped |
| command | `view.fit` | Fit Plan to Window | View [Home] | Window > Fill Window | Home dropped; F6 |
| command | `view.grid` | Show Grid | View | View > Reference Grid |  |
| command | `view.levelsAbove` | Show Levels Above Current (3D) | View | 3D > Camera View Options > Show Floors Above | OURS (Chief: Floor Overview vs Full Overview) |
| command | `view.frame3d` | Frame House in 3D | View | Window > Fill Window Building Only (3D tab active) |  |
| command | `help.keys` | Keyboard Shortcuts | Help [F1] | Tools > Toolbars and Hotkeys > Create Hotkey List | F1 moves to Help > Launch Help |
| command | `help.about` | About Open 3D House Designer | Help | Help > About Open 3D House Designer |  |
| command | `openings.flipHinge` | Flip Door Hinge Side | Openings [F] | Door Edit Toolbar: Change Opening/Hinge Side | key F dropped (Chief F = Fillet edit behavior) |
| command | `openings.flipSwing` | Flip Door Swing | Openings [Shift+F] | Door Edit Toolbar: Change Swing Side | Shift+F dropped |
| command | `levels.addAbove` | Add Floor Above… | Build/Floors | Build > Floor > Build New Floor… |  |
| command | `levels.addBelow` | Add Floor Below (Basement)… | Build/Floors | Build > Floor > Insert New Floor… (below current) |  |
| command | `levels.delete` | Delete Current Floor… | Build/Floors | Build > Floor > Delete Current Floor |  |
| command | `levels.settings` | Floor Settings… | Build/Floors | Edit > Default Settings > Floors and Rooms > Floor N Defaults; Project Browser > Floor Levels contextual |  |
| command | `levels.up` | Floor Up | Build/Floors [PageUp] | Tools > Floor/Reference Display > Up One Floor | Shift+N (X18); PageUp kept as a silent extra |
| command | `levels.down` | Floor Down | Build/Floors [PageDown] | Tools > Floor/Reference Display > Down One Floor | Shift+M (X18); PageDown kept as a silent extra |
| command | `annotate.autoExterior` | Auto Exterior Dimensions | Annotate/Dimensions | CAD > Automatic Dimensions > Auto Exterior Dimensions |  |
| command | `annotate.autoInterior` | Auto Interior Dimensions | Annotate/Dimensions | CAD > Automatic Dimensions > Auto Interior Dimensions |  |
| command | `annotate.deleteAutoDims` | Delete Auto Dimensions | Annotate/Dimensions | CAD > Automatic Dimensions > Delete Auto Dimensions | OURS variant |
| command | `annotate.deleteAllDims` | Delete All Dimensions on This Floor… | Annotate/Dimensions | CAD > Dimensions > Delete Dimensions… |  |
| command | `annotate.tempDims` | Temporary Dimensions | Annotate/Dimensions | View > Temporary Dimensions |  |
| command | `annotate.dimDefaults` | Dimension Defaults… | Annotate/Dimensions | Edit > Default Settings > Dimension > Dimensions (double-click the Dimension parent button) |  |
| command | `cabinets.defaults` | Cabinet Defaults… | Interior/Cabinets | Edit > Default Settings > Cabinets (double-click the Cabinet parent button) |  |
| command | `cabinets.schedule` | Cabinet Schedule… | Interior/Cabinets | Tools > Schedules > Cabinet Schedule |  |
| command | `cabinets.library` | Cabinet Library | Interior/Cabinets | Library Browser on Core Catalogs > Architectural > Cabinets |  |
| command | `cad.import` | DXF or DWG Drawing… | File/Import | File > Import > Import Drawing (DWG/DXF)… |  |
| command | `cad.exportDxf` | DXF/DWG (AutoCAD)… | File/Export | File > Export > Export Drawing (DWG/DXF)… |  |
| command | `cad.export3d` | 3D Model (glTF, OBJ, STL, DAE, USDZ)… | File/Export | File > Export > 3D Model… | OURS formats (glTF, USDZ) beyond Chief (3DS, DAE, STL, 3D DWG/DXF) |
| command | `cad.exportPlanImage` | Plan Image… | File/Export | File > Export > Export Picture… (plan tab active) |  |
| command | `cad.export3dImage` | 3D Image… | File/Export | File > Export > Export Picture… (3D tab active) |  |
| command | `cad.toWalls` | Convert CAD to Walls… | Build/Walls | Build > Wall > CAD to Walls; CAD Edit Toolbar: CAD to Walls |  |
| command | `cameras.save` | Save Camera View… | 3D/Cameras | Tools > Active View > Save Active View As… |  |
| command | `cameras.perspectiveOverview` | Perspective Overview | 3D/Cameras | 3D > Create Perspective View > Perspective Full Overview |  |
| command | `cameras.orthoOverview` | Orthographic Overview | 3D/Cameras | 3D > Create Orthographic View > Orthographic Full Overview |  |
| command | `cameras.floorOverview` | Floor Overview | 3D/Cameras | 3D > Create Perspective View > Perspective Floor Overview |  |
| command | `cameras.isometric` | Isometric | 3D/Cameras | 3D > Isometric Overviews |  |
| command | `cameras.panel` | Cameras Panel | 3D/Cameras | View > Project Browser (Cameras / Cross Sections) |  |
| command | `cameras.elevationFront` | Front Elevation | 3D/Views | 3D > Create Auto Elevations > Front Elevation |  |
| command | `cameras.elevationBack` | Back Elevation | 3D/Views | 3D > Create Auto Elevations > Back Elevation |  |
| command | `cameras.elevationLeft` | Left Elevation | 3D/Views | 3D > Create Auto Elevations > Left Elevation |  |
| command | `cameras.elevationRight` | Right Elevation | 3D/Views | 3D > Create Auto Elevations > Right Elevation |  |
| command | `cameras.elevationAll` | All Elevations | 3D/Views | 3D > Create Auto Elevations > All Elevations |  |
| command | `cameras.exitView` | Exit View | 3D/Views | File > Close View |  |
| command | `cameras.recordStart` | Start Recording | 3D/Record | 3D > Walkthroughs > Record Walkthrough |  |
| command | `cameras.recordStop` | Stop Recording | 3D/Record | 3D > Walkthroughs > Stop Recording |  |
| command | `cameras.playPath` | Play Walkthrough Path… | 3D/Record | 3D > Walkthroughs > Play Walkthrough |  |
| command | `cameras.turntable` | Record Turntable… | 3D/Record | 3D > Walkthroughs > Create Orbital Walkthrough Path |  |
| command | `cameras.stopPlayback` | Stop Playback | 3D/Record | 3D > Walkthroughs > Stop Playback |  |
| command | `cameras.panorama` | Export 360° Panorama… | 3D | File > Export > Export 360 Panorama… |  |
| command | `cameras.vr` | Enter VR | 3D | 3D > Virtual Reality |  |
| command | `ceilings.flat` | Flat Ceiling | Build/Ceilings | Room contextual menu > Ceiling > Flat | OURS (Chief: Room Specification STRUCTURE panel) |
| command | `ceilings.vaulted` | Vaulted Ceiling | Build/Ceilings | Room contextual menu > Ceiling > Vaulted (manual: Build > Roof > Ceiling Plane) |  |
| command | `ceilings.cathedral` | Cathedral Ceiling | Build/Ceilings | Room contextual menu > Ceiling > Cathedral | Chief: clear "Flat Ceiling Over This Room" |
| command | `ceilings.tray` | Tray Ceiling | Build/Ceilings | Room Edit Toolbar: Make Tray Ceiling in Room |  |
| command | `ceilings.coffered` | Coffered Ceiling | Build/Ceilings | Room Edit Toolbar: Make Nested Tray Ceiling |  |
| command | `ceilings.none` | No Ceiling | Build/Ceilings | Room contextual menu > Ceiling > None | OURS |
| tool | `roof.ceilingPlane` | Ceiling Plane | group roof; Build/Roof | Build > Roof > Ceiling Plane |  |
| command | `roof.deleteCeilingPlanes` | Delete Ceiling Planes | Build/Roof | Build > Roof > Delete Ceiling Planes |  |
| command | `dwl.place.hinged` | Hinged Door | Openings/Doors | Build > Door > Hinged Door | the Build menu item runs this preset |
| command | `dwl.place.door-slab` | Slab Door | Openings/Doors | Library Browser: Core Catalogs > Architectural > Doors | style preset = library item |
| command | `dwl.place.door-shaker` | Shaker 2-Panel Door | Openings/Doors | Library Browser: Core Catalogs > Architectural > Doors | style preset = library item |
| command | `dwl.place.door-double` | Double French Door | Openings/Doors | Library Browser: Core Catalogs > Architectural > Doors | style preset = library item |
| command | `dwl.place.door-entry` | Entry Door with Sidelights | Openings/Doors | Library Browser: Core Catalogs > Architectural > Doors | style preset = library item |
| command | `dwl.place.door-sliding-2` | Sliding Glass Door | Openings/Doors | Build > Door > Sliding Door | the Build menu item runs this preset |
| command | `dwl.place.door-bypass` | Bypass Closet Doors | Openings/Doors | Build > Door > Sliding Door (bypass) | the Build menu item runs this preset |
| command | `dwl.place.door-pocket` | Pocket Door | Openings/Doors | Build > Door > Pocket Door | the Build menu item runs this preset |
| command | `dwl.place.door-bifold-2` | Bifold Door | Openings/Doors | Build > Door > Bifold Door | the Build menu item runs this preset |
| command | `dwl.place.door-barn` | Barn Door | Openings/Doors | Build > Door > Barn Door | the Build menu item runs this preset |
| command | `dwl.place.door-garage-16` | Garage Door | Openings/Doors | Build > Door > Garage Door | the Build menu item runs this preset |
| command | `dwl.place.door-fixed` | Fixed Door / Sidelite | Openings/Doors | Build > Door > Fixed Door | the Build menu item runs this preset |
| command | `dwl.place.door-shower` | Shower Door | Openings/Doors | Build > Door > Shower Door | the Build menu item runs this preset |
| command | `dwl.place.double-hung` | Double-Hung Window | Openings/Windows | Build > Window > Window | the Build menu item runs this preset |
| command | `dwl.place.window-single-hung` | Single-Hung Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-fixed` | Picture Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-casement` | Casement Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-awning` | Awning Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-hopper` | Hopper Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-sliding-2` | Sliding Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-bay` | Bay Window | Openings/Windows | Build > Window > Bay Window | the Build menu item runs this preset |
| command | `dwl.place.window-box` | Box Window | Openings/Windows | Build > Window > Box Window | the Build menu item runs this preset |
| command | `dwl.place.window-bow` | Bow Window | Openings/Windows | Build > Window > Bow Window | the Build menu item runs this preset |
| command | `dwl.place.window-garden` | Garden Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-round-top` | Arched Round-Top Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-transom` | Transom Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-octagon` | Octagon Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.window-round` | Round Window | Openings/Windows | Library Browser: Core Catalogs > Architectural > Windows | style preset = library item |
| command | `dwl.place.cased-opening` | Cased Opening | Openings/Doorways & Niches | Build > Door > Doorway | the Build menu item runs this preset |
| command | `dwl.place.opening-arched` | Arched Opening | Openings/Doorways & Niches | Library Browser: Core Catalogs > Architectural > Doorways | style preset = library item |
| command | `dwl.place.opening-wrapped` | Drywall-Wrapped Opening | Openings/Doorways & Niches | Library Browser: Core Catalogs > Architectural > Doorways | style preset = library item |
| command | `dwl.place.opening-pass-through` | Pass-Through | Openings/Doorways & Niches | Build > Window > Pass-Through | the Build menu item runs this preset |
| command | `dwl.place.window-niche` | Wall Niche | Openings/Doorways & Niches | Build > Window > Wall Niche | the Build menu item runs this preset |
| command | `dwl.library` | Doors & Windows Library… | Openings | View > Library Browser (Doors / Windows folders) |  |
| command | `electrical.interiorLights` | Interior Lights | 3D | 3D > Lighting > Interior Lights (toggle) | OURS (Chief: light sets) |
| command | `electrical.autoOutlets` | Auto Place Outlets | Electrical | Build > Electrical > Auto Place Outlets |  |
| command | `electrical.autoLights` | Auto Place Lights | Electrical | Build > Electrical > Auto Place Lights | OURS |
| command | `electrical.lightsOn` | Turn On All Lights on This Floor | Electrical | 3D > Lighting > Turn On All Lights on This Floor | OURS |
| command | `electrical.lightsOff` | Turn Off All Lights on This Floor | Electrical | 3D > Lighting > Turn Off All Lights on This Floor | OURS |
| command | `electrical.deleteWiring` | Delete Wiring on This Floor | Electrical | Build > Electrical > Delete Electrical Connections on This Floor | OURS |
| command | `electrical.schedule` | Electrical Schedule… | Electrical | Tools > Schedules > Electrical Schedule |  |
| command | `estimating.all` | Calculate Materials for All Floors… | Tools/Materials List | Tools > Materials List > Calculate Materials for All Floors |  |
| command | `estimating.floor` | Calculate Materials for Current Floor… | Tools/Materials List | Tools > Materials List > Calculate Materials for Current Floor | OURS variant |
| command | `estimating.selection` | Calculate Materials From Selection… | Tools/Materials List | Tools > Materials List > Calculate Materials From Selection |  |
| command | `estimating.room` | Calculate Materials for Room… | Tools/Materials List | Tools > Materials List > Calculate Materials for Room; Room Edit Toolbar |  |
| command | `estimating.prices` | Price List… | Tools/Materials List | Tools > Materials List > Master List… |  |
| command | `estimating.export` | Export Materials List… | Tools/Materials List | File > Export Materials List… |  |
| command | `estimating.settings` | Estimate Settings… | Tools/Materials List | Tools > Materials List > Materials List Management… |  |
| command | `fixtures.place.fx-fridge-french-36` | Refrigerator | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-range-gas-30` | Range | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-cooktop-gas-30` | Cooktop | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-wall-oven-double-30` | Wall Oven | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-microwave-otr-30` | Microwave | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-dishwasher-24` | Dishwasher | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-hood-wall-30` | Range Hood | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-washer-front-27` | Washer | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-dryer-front-27` | Dryer | Interior/Appliances | Library Browser item (Core Catalogs > Interiors > Appliances); Library > Quick Place > Appliances | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-toilet-elongated` | Toilet | Interior/Plumbing Fixtures | Library Browser item (Core Catalogs > Interiors > Bath and Kitchen Fixtures); Library > Quick Place > Bath and Kitchen Fixtures | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-tub-alcove-60x30` | Bathtub | Interior/Plumbing Fixtures | Library Browser item (Core Catalogs > Interiors > Bath and Kitchen Fixtures); Library > Quick Place > Bath and Kitchen Fixtures | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-shower-48x36` | Shower | Interior/Plumbing Fixtures | Library Browser item (Core Catalogs > Interiors > Bath and Kitchen Fixtures); Library > Quick Place > Bath and Kitchen Fixtures | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-sink-pedestal` | Bathroom Sink | Interior/Plumbing Fixtures | Library Browser item (Core Catalogs > Interiors > Bath and Kitchen Fixtures); Library > Quick Place > Bath and Kitchen Fixtures | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-sink-kitchen-double-33` | Kitchen Sink | Interior/Plumbing Fixtures | Library Browser item (Core Catalogs > Interiors > Bath and Kitchen Fixtures); Library > Quick Place > Bath and Kitchen Fixtures | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-fireplace-masonry` | Masonry Fireplace | Interior/Fireplaces | Library Browser item (Core Catalogs > Interiors > Fireplaces); Library > Quick Place > Fireplaces | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-fireplace-corner` | Corner Fireplace | Interior/Fireplaces | Library Browser item (Core Catalogs > Interiors > Fireplaces); Library > Quick Place > Fireplaces | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-fireplace-zero-clearance` | Zero-Clearance Fireplace | Interior/Fireplaces | Library Browser item (Core Catalogs > Interiors > Fireplaces); Library > Quick Place > Fireplaces | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-fireplace-linear-60` | Linear Gas Fireplace | Interior/Fireplaces | Library Browser item (Core Catalogs > Interiors > Fireplaces); Library > Quick Place > Fireplaces | OURS menu (Chief: Library Browser only) |
| command | `fixtures.place.fx-wood-stove` | Wood Stove | Interior/Fireplaces | Library Browser item (Core Catalogs > Interiors > Fireplaces); Library > Quick Place > Fireplaces | OURS menu (Chief: Library Browser only) |
| command | `fixtures.library.appliances` | More in the Library… | Interior/Appliances | Library > Quick Place > More in the Library… | opens the Library Browser on that folder |
| command | `fixtures.library.plumbing-fixtures` | More in the Library… | Interior/Plumbing Fixtures | Library > Quick Place > More in the Library… | opens the Library Browser on that folder |
| command | `fixtures.library.fireplaces` | More in the Library… | Interior/Fireplaces | Library > Quick Place > More in the Library… | opens the Library Browser on that folder |
| command | `foundation.build` | Build Foundation… | Build/Foundation | Build > Floor > Build Foundation… |  |
| command | `foundation.auto` | Auto Rebuild Foundation | Build/Foundation | Build > Floor > Auto Rebuild Foundation (toggle) | OURS menu toggle |
| command | `foundation.select` | Select Foundation | Build/Foundation | Build > Floor > Select Foundation | OURS |
| command | `foundation.delete` | Delete Foundation… | Build/Foundation | Build > Floor > Delete Foundation |  |
| command | `framing.overview` | Framing Overview | 3D | 3D > Create Perspective View > Perspective Framing Overview |  |
| command | `framing.show3d` | Show Framing | 3D | 3D > Camera View Options > Show Framing | OURS toggle (Chief: framing layers) |
| command | `framing.settings` | Framing Settings… | Build/Framing | Build > Framing > Build Framing… |  |
| command | `framing.plan` | Framing Plan (2D) | Build/Framing | Build > Framing > Framing Plan View | OURS shortcut (Chief: a Saved Plan View with the Framing layer set) |
| command | `framing.overview2` | Framing Overview (3D) | Build/Framing | 3D > Create Orthographic View > Orthographic Framing Overview |  |
| command | `interior.library` | Library… | Interior | View > Library Browser |  |
| command | `ifc.import` | IFC (BIM)… | File/Import | File > Import > Import IFC (BIM)… | OURS |
| command | `ifc.export` | IFC (BIM)… | File/Export | File > Export > Export IFC (BIM)… | OURS: Chief has no IFC |
| command | `view.layout` | Layout Sheets | View [5] | File > Open Layout (opens the Layout tab) | key 5 dropped |
| command | `layout.exportPlanPdf` | Plan as PDF… | File/Export | File > Export > Export PDF… (plan tab active) |  |
| command | `layout.exportSheetsPdf` | Layout Sheets as PDF… | File/Export | File > Export > Export PDF… (layout tab active, all pages) |  |
| command | `layout.exportSheetPdf` | Current Sheet as PDF… | File/Export | File > Export > Export PDF… (layout tab active, current page) |  |
| command | `layout.print` | Print… | File | File > Print > Print… |  |
| command | `layout.open` | Open Layout | Tools/Layout | File > Open Layout |  |
| command | `layout.newSheet` | New Sheet | Tools/Layout | Tools > Layout > Insert Page After |  |
| command | `layout.duplicateSheet` | Duplicate Sheet | Tools/Layout | Tools > Layout > Duplicate Page |  |
| command | `layout.deleteSheet` | Delete Sheet… | Tools/Layout | Tools > Layout > Delete Page |  |
| command | `layout.renumber` | Renumber Sheets | Tools/Layout | Tools > Layout > Renumber Pages | OURS |
| command | `layout.defaultSheets` | Create Default Sheets | Tools/Layout | Tools > Layout > Create Default Pages | OURS |
| command | `layout.titleBlock` | Title Block… | Tools/Layout | Tools > Layout > Edit Page Information… |  |
| command | `layout.addPlan` | Add Plan View… | Tools/Layout | File > Send to Layout (from a plan tab) |  |
| command | `layout.add3d` | Add 3D View… | Tools/Layout | File > Send to Layout (from a camera tab) |  |
| command | `layout.addSchedule` | Add Schedule… | Tools/Layout | Schedule Edit Toolbar: Send to Layout |  |
| command | `layout.refresh3d` | Refresh 3D Views | Tools/Layout | Tools > Layout > Update Layout Views > Update All Views |  |
| command | `layout.prevSheet` | Previous Sheet | Tools/Layout | Tools > Layout > Page Up |  |
| command | `layout.nextSheet` | Next Sheet | Tools/Layout | Tools > Layout > Page Down |  |
| command | `materials.library` | Materials Library | 3D/Materials | View > Library Browser (Materials catalog) |  |
| command | `materials.planMaterials` | Plan Materials… | 3D/Materials | 3D > Materials > Plan Materials… |  |
| command | `materials.new` | Define New Material… | 3D/Materials | 3D > Materials > Define New Material… | also Library Browser > User Catalog > New > Material |
| command | `materials.edit` | Adjust Material Definition… | 3D/Materials | 3D > Materials > Adjust Material Definition… | starts tool `paint-adjust` |
| command | `materials.import` | Import Texture as Material… | 3D/Materials | File > Import > Import Texture as Material… | OURS (Chief imports textures inside Define Material) |
| command | `materials.scope.component` | Component | 3D/Materials/Painter Scope | Material Painter Edit Toolbar: Component scoping mode |  |
| command | `materials.scope.object` | Object | 3D/Materials/Painter Scope | Material Painter Edit Toolbar: Object scoping mode |  |
| command | `materials.scope.room` | Room | 3D/Materials/Painter Scope | Material Painter Edit Toolbar: Room scoping mode |  |
| command | `materials.scope.floor` | Floor | 3D/Materials/Painter Scope | Material Painter Edit Toolbar: Floor scoping mode |  |
| command | `materials.scope.plan` | Plan | 3D/Materials/Painter Scope | Material Painter Edit Toolbar: Plan scoping mode |  |
| command | `materials.match` | Only Replace the Clicked Material | 3D/Materials/Painter Scope | Material Painter Edit Toolbar: Only Replace the Clicked Material | OURS |
| command | `materials.blend` | Blend Colors With Materials | 3D/Material Painter | 3D > Material Painter > Blend Colors With Materials |  |
| command | `materials.createPlanLibrary` | Create Plan Materials Library | 3D/Materials | 3D > Materials > Create Plan Materials Library |  |
| command | `materials.replace` | Replace Material in Plan… | Tools | 3D > Materials > Replace Material in Plan… (and the Plan Materials dialog) | OURS menu alias |
| command | `materials.purgeTextures` | Remove Unused Textures… | Tools | 3D > Materials > Remove Unused Textures… | OURS |
| command | `moldings.defaults` | Molding Defaults… | Interior/Moldings | Edit > Default Settings > Floors and Rooms > Floor N Defaults > MOLDINGS panel |  |
| command | `moldings.editSelected` | Moldings of Selected Rooms… | Interior/Moldings | Room Specification > MOLDINGS panel (Open Object on the selected rooms) |  |
| command | `moldings.resetSelected` | Reset Selected Rooms to Default Moldings | Interior/Moldings | Room contextual menu > Reset Moldings to Default | OURS |
| command | `moldings.report` | Molding Report… | Interior/Moldings | Tools > Schedules > Molding Report | OURS |
| command | `plants.chooser` | Plant Chooser… | Site/Plants | Terrain > Plant > Plant Chooser… |  |
| command | `plants.growth` | Plant Growth… | Site/Plants | Terrain > Plant > Grow All Plants… |  |
| command | `plants.library` | Plant Library | Site/Plants | Terrain > Plant > Plant Library (Library Browser on Plants) | OURS alias |
| command | `plumbing.draw.cold` | Cold Water Pipe | Build/Plumbing | Build > Plumbing and HVAC > Cold Water Pipe | OURS |
| command | `plumbing.draw.hot` | Hot Water Pipe | Build/Plumbing | Build > Plumbing and HVAC > Hot Water Pipe | OURS |
| command | `plumbing.draw.drain` | Drain Pipe | Build/Plumbing | Build > Plumbing and HVAC > Drain Pipe | OURS |
| command | `plumbing.draw.vent` | Vent Pipe | Build/Plumbing | Build > Plumbing and HVAC > Vent Pipe | OURS |
| command | `plumbing.draw.gas` | Gas Pipe | Build/Plumbing | Build > Plumbing and HVAC > Gas Pipe | OURS |
| command | `hvac.draw.supply-duct` | Supply Duct | Build/HVAC | Build > Plumbing and HVAC > Supply Duct | OURS (Chief has no MEP drawing tools) |
| command | `hvac.draw.return-duct` | Return Duct | Build/HVAC | Build > Plumbing and HVAC > Return Duct | OURS |
| command | `hvac.draw.flex-duct` | Flex Duct | Build/HVAC | Build > Plumbing and HVAC > Flex Duct | OURS |
| command | `plumbing.connect` | Connect Fixtures… | Build/Plumbing | Build > Plumbing and HVAC > Connect Fixtures… | OURS |
| command | `hvac.connect` | Connect Registers… | Build/HVAC | Build > Plumbing and HVAC > Connect Registers… | OURS |
| command | `plumbing.removeAuto` | Remove Auto-Routed Pipes | Build/Plumbing | Build > Plumbing and HVAC > Remove Auto-Routed Pipes | OURS |
| command | `plumbing.defaults` | Plumbing and HVAC Defaults… | Build/Plumbing | Build > Plumbing and HVAC > Plumbing and HVAC Defaults…; double-click the Plumbing and HVAC toolbar family | OURS (Default Settings > Plumbing and HVAC) |
| command | `plumbing.schedule` | Plumbing Fixture Schedule… | Build/Plumbing | Tools > Schedules > Plumbing Fixture Schedule | Chief: Fixture Schedule |
| command | `hvac.schedule` | HVAC Schedule… | Build/HVAC | Tools > Schedules > HVAC Schedule | OURS |
| command | `plumbing.show3d` | Show Plumbing | 3D | 3D > Camera View Options > Show Plumbing | OURS |
| command | `hvac.show3d` | Show HVAC | 3D | 3D > Camera View Options > Show HVAC | OURS |
| command | `mep.xray` | Plumbing & HVAC X-Ray | 3D | 3D > Camera View Options > Plumbing and HVAC X-Ray | OURS |
| command | `rendering.sun.settings` | Sun Settings… | 3D/Sun | 3D > Lighting > Adjust Sunlight… |  |
| command | `rendering.sun.study` | Sun Study… | 3D/Sun | 3D > Walkthroughs > Create Stationary Walkthrough | Chief X17 sun study |
| command | `rendering.sun.images` | Save Shadow Study Images… | 3D/Sun | 3D > Walkthroughs > Save Shadow Study Images… | OURS |
| command | `rendering.sun.now` | Set Sun to Current Date and Time | 3D/Sun | 3D > Lighting > Set Sun to Current Date and Time | OURS |
| command | `rendering.sun.sky` | Generated Sky | 3D/Sun | 3D > Camera View Options > Generated Sky | Chief: camera BACKDROP panel |
| command | `rendering.sun.nightLights` | Interior Lights On After Sunset | 3D/Sun | 3D > Lighting > Interior Lights On After Sunset | OURS |
| command | `rendering.technique.standard` | Standard | 3D/Rendering/Technique | 3D > Rendering Techniques > Standard |  |
| command | `rendering.technique.clay` | Clay | 3D/Rendering/Technique | 3D > Rendering Techniques > Clay |  |
| command | `rendering.technique.glass` | Glass House | 3D/Rendering/Technique | 3D > Rendering Techniques > Glass House |  |
| command | `rendering.technique.technical` | Technical Illustration | 3D/Rendering/Technique | 3D > Rendering Techniques > Technical Illustration |  |
| command | `rendering.technique.lines` | Line Drawing | 3D/Rendering/Technique | 3D > Rendering Techniques > Vector View | ours "Line Drawing"; Hand Drawn Lines is a separate Chief toggle |
| command | `rendering.technique.watercolor` | Watercolor | 3D/Rendering/Technique | 3D > Rendering Techniques > Watercolor |  |
| command | `rendering.technique.pbr` | Physically Based (Ray Trace) | 3D/Rendering/Technique | 3D > Rendering Techniques > Physically Based |  |
| command | `rendering.raytrace` | Ray Trace View | 3D/Rendering | 3D > Rendering Techniques > Physically Based | merge with rendering.technique.pbr |
| command | `rendering.ao` | Ambient Occlusion | 3D/Rendering | 3D > Camera View Options > Ambient Occlusion |  |
| command | `rendering.bloom` | Bloom | 3D/Rendering | 3D > Camera View Options > Bloom |  |
| command | `rendering.options` | Rendering Options… | 3D/Rendering | 3D > Rendering Techniques > Rendering Technique Options… |  |
| command | `rendering.saveImage` | Save Image… | 3D | File > Export > Export Picture… (camera tab active) | merge with cad.export3dImage |
| command | `roofs.build` | Build Roof… | Build/Roof | Build > Roof > Build Roof… |  |
| command | `roofs.rebuild` | Rebuild Roof | Build/Roof | Build > Roof > Rebuild Roof | OURS shortcut |
| command | `roofs.autoRebuild` | Auto Rebuild Roofs | Build/Roof | Build > Roof > Auto Rebuild Roofs (toggle) |  |
| command | `roofs.deleteAuto` | Delete Auto Roof | Build/Roof | Build > Roof > Delete Roof Planes |  |
| command | `rooms.areaSummary` | Area Summary… | Tools | Tools > Checks > Area Summary… | OURS |
| command | `rooms.autoName` | Auto-Name Rooms | Tools | Tools > Checks > Auto-Name Rooms (beside Plan Check) | OURS |
| command | `schedules.open` | Schedules… | Annotate | Tools > Schedules (schedule tool list) |  |
| command | `site.buildTerrain` | Build Terrain | Site/Terrain | Terrain > Build Terrain |  |
| command | `site.terrainSpec` | Terrain Specification… | Site/Terrain | Terrain > Terrain Specification… |  |
| command | `site.showContours` | Show Contours | Site/Terrain | Terrain > Show Contours (toggle; also Terrain Specification > CONTOURS) | OURS alias |
| command | `site.deleteTerrain` | Delete Terrain… | Site/Terrain | Terrain > Clear Terrain… |  |
| command | `site.propertyBearings` | Property Line by Bearings… | Site/Property | CAD > Lines > Input Line… (bearings, Property Lines layer) | Chief draws property lines as CAD lines |
| command | `templates.new` | New Plan From Template… | File | File > Templates > New Plan From Template… |  |
| command | `templates.save` | Save as Template… | File | File > Templates > Save as Template… |  |
| command | `templates.saveDefaults` | Save Defaults as My Defaults | File | File > Templates > Save Defaults as My Defaults | OURS (one set per unit system) |
| command | `templates.importDefaults` | Import Settings… | File/Import | File > Import > Import Settings… |  |
| command | `templates.resetDefaults` | Reset to Defaults… | Edit | Edit > Reset to Defaults… | Chief's object reset [M p.118]; factory settings reset is Default Settings > Plan > Restore Defaults |
| command | `wallTypes.edit` | Wall Types… | Build/Walls | Build > Wall > Define Wall Types… |  |
| command | `wallTypes.reverseLayers` | Reverse Wall Layers | Build/Walls | Wall Edit Toolbar: Reverse Layers |  |
| tool | `place-object` | Place Library Object | no group | Library Browser placement mode (internal tool behind Place Library Object) |  |
| tool | `select` | Select Objects | group select; Edit [V] | Edit > Select Objects; arrow button | key V dropped (Space) |
| tool | `wall` | Wall | group walls; Build/Walls [W] | Build > Wall > Straight Exterior Wall | key W dropped |
| tool | `interior-wall` | Interior Wall | group walls; Build/Walls [I] | Build > Wall > Straight Interior Wall | key I dropped |
| tool | `divider` | Room Divider | group walls; Build/Walls | Build > Wall > Room Divider |  |
| tool | `room-rect` | Room | group walls; Build/Walls | Build > Wall > Rectangular Room | OURS child beside Polygon Shaped Room |
| tool | `door` | Door | group doors; Openings [D] | Build > Door > Hinged Door | key D dropped |
| tool | `window` | Window | group windows; Openings [N] | Build > Window > Window | key N dropped |
| tool | `dim-manual` | Manual Dimension | group dimensions; Annotate/Dimensions [M] | CAD > Dimensions > Manual Dimension | key M dropped |
| tool | `dim-end-to-end` | End-to-End Dimension | group dimensions; Annotate/Dimensions | CAD > Dimensions > End-to-End Dimension |  |
| tool | `dim-interior` | Interior Dimension | group dimensions; Annotate/Dimensions | CAD > Dimensions > Interior Dimension |  |
| tool | `dim-angular` | Angular Dimension | group dimensions; Annotate/Dimensions | CAD > Dimensions > Angular Dimension |  |
| tool | `dim-tape` | Tape Measure | group dimensions; Annotate/Dimensions | CAD > Dimensions > Tape Measure |  |
| tool | `text` | Text | group text; Annotate/Text [T] | CAD > Text > Text | key T dropped |
| tool | `callout` | Callout | group text; Annotate/Text | CAD > Text > Callout |  |
| tool | `label` | Label | group text; Annotate/Text | CAD > Text > Marker |  |
| tool | `arrow` | Arrow | group text; Annotate/Text | CAD > Text > Text Line with Arrow |  |
| tool | `north-arrow` | North Arrow | group text; Annotate/Text | CAD > North Pointer |  |
| tool | `revision-cloud` | Revision Cloud | group text; Annotate/Text | CAD > Revision Cloud |  |
| tool | `cabinet-base` | Base | group cabinets; Interior/Cabinets [B] | Build > Cabinet > Base Cabinet | key B dropped |
| tool | `cabinet-wall` | Wall | group cabinets; Interior/Cabinets | Build > Cabinet > Wall Cabinet |  |
| tool | `cabinet-tall` | Full Height | group cabinets; Interior/Cabinets | Build > Cabinet > Full Height Cabinet |  |
| tool | `cabinet-island` | Island | group cabinets; Interior/Cabinets | Build > Cabinet > Island Cabinet | OURS |
| tool | `cabinet-vanity` | Vanity | group cabinets; Interior/Cabinets | Build > Cabinet > Vanity Cabinet | OURS |
| tool | `cabinet-filler` | Base Cabinet Filler | group cabinets; Interior/Cabinets | Build > Cabinet > Cabinet Filler |  |
| tool | `wall-filler` | Wall Cabinet Filler | group cabinets; Interior/Cabinets | Build > Cabinet > Wall Filler |  |
| tool | `tall-filler` | Full Height Filler | group cabinets; Interior/Cabinets | Build > Cabinet > Full Height Filler |  |
| tool | `shelf` | Shelf | group cabinets; Interior/Cabinets | Build > Cabinet > Shelf |  |
| tool | `partition` | Partition | group cabinets; Interior/Cabinets | Build > Cabinet > Partition |  |
| tool | `custom-countertop` | Custom Countertop | group cabinets; Interior/Cabinets | Build > Cabinet > Custom Countertop |  |
| tool | `counter-hole` | Custom Counter Hole | group cabinets; Interior/Cabinets | Build > Cabinet > Custom Counter Hole |  |
| tool | `custom-backsplash` | Custom Backsplash | group cabinets; Interior/Cabinets | Build > Cabinet > Custom Backsplash | drawn in plan along a wall (Chief: elevation/camera views) |
| tool | `cad-line` | Line | group cad; Annotate/CAD | CAD > Lines > Draw Line |  |
| tool | `cad-polyline` | Polyline | group cad; Annotate/CAD | CAD > Lines > Polyline | OURS (Chief: continuous Draw Line) |
| tool | `cad-rect` | Rectangle | group cad; Annotate/CAD | CAD > Boxes > Rectangular Polyline |  |
| tool | `cad-circle` | Circle | group cad; Annotate/CAD | CAD > Circles > Circle |  |
| tool | `cad-arc` | Arc (3 points) | group cad; Annotate/CAD | CAD > Arcs > Draw Arc |  |
| tool | `camera` | Camera | group cameras; 3D/Cameras | 3D > Create Perspective View > Full Camera |  |
| tool | `section` | Section/Elevation | group cameras; 3D/Views | 3D > Create Orthographic View > Cross Section/Elevation |  |
| tool | `wall-elevation` | Wall Elevation | group cameras; 3D/Views | 3D > Create Orthographic View > Wall Elevation |  |
| tool | `walk-path` | Walkthrough Path | group cameras; 3D/Record | 3D > Walkthroughs > Create Walkthrough Path |  |
| tool | `deck` | Deck | group foundation; Build/Decks | Build > Railing and Deck > Deck (Polygon Shaped Deck family) |  |
| tool | `porch` | Porch | group foundation; Build/Decks | Build > Railing and Deck > Porch | OURS (Chief: room type Porch) |
| tool | `patio` | Patio | group foundation; Build/Decks | Build > Slab > Patio Slab | OURS (Chief: Slab tool) |
| tool | `opening` | Empty Opening | group doors; Openings [O] | Build > Door > Doorway | key O dropped |
| tool | `sliding-door` | Sliding Door | group doors; Openings | Build > Door > Sliding Door |  |
| tool | `garage-door` | Garage Door | group doors; Openings | Build > Door > Garage Door |  |
| tool | `bay-window` | Bay Window | group windows; Openings | Build > Window > Bay Window |  |
| tool | `bow-window` | Bow Window | group windows; Openings | Build > Window > Bow Window |  |
| tool | `outlet` | Outlet | group electrical; Electrical [E] | Build > Electrical > Outlet | key E dropped |
| tool | `switch` | Switch | group electrical; Electrical | Build > Electrical > Switch |  |
| tool | `light` | Light | group electrical; Electrical | Build > Electrical > Light |  |
| tool | `wire` | Wire | group electrical; Electrical | Build > Electrical > Electrical Connection |  |
| tool | `paint` | Material Painter | group materials; 3D/Materials [P] | 3D > Material Painter > Material Painter | key P dropped |
| tool | `paint-eyedropper` | Material Eyedropper | group materials; 3D/Materials | 3D > Material Painter > Material Eyedropper |  |
| tool | `paint-adjust` | Adjust Material Definition | 3D/Materials | 3D > Materials > Adjust Material Definition… | Material Painter family |
| tool | `pipe` | Pipe | group plumbing; Build/Plumbing | Build > Plumbing and HVAC > Pipe | OURS |
| tool | `duct` | Duct | group plumbing; Build/HVAC | Build > Plumbing and HVAC > Duct | OURS |
| tool | `roof-plane` | Roof Plane | group roof; Build/Roof | Build > Roof > Roof Plane |  |
| tool | `skylight` | Skylight | group roof; Build/Roof | Build > Roof > Skylight |  |
| tool | `dormer` | Dormer | group roof; Build/Roof | Build > Roof > Auto Dormer |  |
| tool | `site-terrain-perimeter` | Terrain Perimeter | group site; Site/Terrain | Terrain > Create Terrain Perimeter |  |
| tool | `site-build-terrain` | Build Terrain | group site | Terrain > Build Terrain | merge with site.buildTerrain |
| tool | `site-elev-point` | Elevation Point | group site; Site/Terrain | Terrain > Elevation Data > Elevation Point |  |
| tool | `site-elev-line` | Elevation Line | group site; Site/Terrain | Terrain > Elevation Data > Elevation Line |  |
| tool | `site-hill` | Hill | group site; Site/Terrain | Terrain > Modifier > Hill |  |
| tool | `site-valley` | Valley | group site; Site/Terrain | Terrain > Modifier > Valley |  |
| tool | `site-flat` | Flat Region | group site; Site/Terrain | Terrain > Modifier > Flat Region |  |
| tool | `site-raised` | Raised Region | group site; Site/Terrain | Terrain > Modifier > Raised Region |  |
| tool | `site-lowered` | Lowered Region | group site; Site/Terrain | Terrain > Modifier > Lowered Region |  |
| tool | `site-property-line` | Property Line | group site; Site/Property | Terrain > Property Line | OURS tool (Chief: CAD line on Property Lines layer) |
| tool | `site-driveway` | Driveway | group site; Site/Paths | Terrain > Driveway > Straight Driveway |  |
| tool | `site-sidewalk` | Sidewalk | group site; Site/Paths | Terrain > Sidewalk > Straight Sidewalk |  |
| tool | `site-path` | Garden Path | group site; Site/Paths | Terrain > Sidewalk > Garden Path | OURS (Chief: Stepping Stone tools) |
| tool | `site-patio` | Paved Area | group site; Site/Paths | Terrain > Terrain Feature > Polyline Feature |  |
| tool | `site-fence` | Fence | group site; Site/Fences | Build > Fencing > Fencing |  |
| tool | `stair` | Draw Stairs | group stairs; Build/Stairs [S] | Build > Stairs > Draw Stairs | key S dropped (Chief: hold S = suspend Object Snaps) |
| tool | `stair-straight` | Straight Stairs | group stairs; Build/Stairs | Build > Stairs > Straight Stairs |  |
| tool | `stair-l` | L-Shaped Stair | group stairs; Build/Stairs | Build > Stairs > L-Shaped Stairs |  |
| tool | `stair-winder` | Winder Stair | group stairs; Build/Stairs | Build > Stairs > Winder Stairs | OURS (Chief: winders are a stair option) |
| tool | `stair-u` | U-Shaped Stair | group stairs; Build/Stairs | Build > Stairs > U-Shaped Stairs |  |
| tool | `stair-spiral` | Spiral Stair | group stairs; Build/Stairs | Build > Stairs > Spiral Stairs | OURS (Chief: spiral stairs are library symbols) |
| tool | `stair-curved` | Curved Stair | group stairs; Build/Stairs | Build > Stairs > Curve to Left / Curve to Right |  |
| tool | `ramp` | Ramp | group stairs; Build/Stairs | Build > Stairs > Ramp |  |
| tool | `landing` | Landing | group stairs; Build/Stairs | Build > Stairs > Landing |  |
| tool | `railing` | Railing | group walls; Build/Railings | Build > Railing and Deck > Straight Railing |  |
| tool | `beam` | Beam | group structure; Build/Structure | Build > Framing > Floor/Ceiling Beam |  |
| tool | `column` | Column | group structure; Build/Structure | Build > Framing > Post |  |
| tool | `soffit` | Soffit | group structure; Build/Structure | Build > Cabinet > Soffit |  |
| tool group | `select` | Select | toolbar group, order 0 | Select Objects button |  |
| tool group | `walls` | Walls | toolbar group, order 10 | Wall parent + Railing and Deck parent |  |
| tool group | `doors` | Doors | toolbar group, order 20 | Door parent |  |
| tool group | `windows` | Windows | toolbar group, order 30 | Window parent |  |
| tool group | `dimensions` | Dimensions | toolbar group, order 80 | Dimension parent |  |
| tool group | `text` | Text | toolbar group, order 85 | Text parent |  |
| tool group | `cabinets` | Cabinets | toolbar group, order 50 | Cabinet parent |  |
| tool group | `cad` | CAD | toolbar group, order 87 | CAD parent |  |
| tool group | `cameras` | Cameras | toolbar group, order 95 | Camera parent + Overview parent + Cross Section parent |  |
| tool group | `foundation` | Foundation & Decks | toolbar group, order 40 | Railing and Deck parent (Deck, Porch) + Slab child (Patio) |  |
| tool group | `electrical` | Electrical | toolbar group, order 60 | Electrical parent |  |
| tool group | `materials` | Materials | toolbar group, order 70 | Material Painter parent |  |
| tool group | `plumbing` | Plumbing & HVAC | toolbar group, order 65 | Plumbing and HVAC parent (OURS; Extended configuration only) |  |
| tool group | `roof` | Roof | toolbar group, order 35 | Roof parent |  |
| tool group | `site` | Site | toolbar group, order 90 | Terrain Toolbar Configuration parents |  |
| tool group | `stairs` | Stairs | toolbar group, order 32 | Stairs parent |  |
| tool group | `structure` | Structure | toolbar group, order 45 | Framing parent (Beam, Post) + Cabinet parent (Soffit) |  |
| side panel | `library` | Library | right-hand tab, order 10 | Library Browser side window (docked right, tabbed with Project Browser) |  |
| side panel | `properties` | Properties | right-hand tab, order 0 | Object Properties side window (OURS, closed by default, View menu); the default edit path is the Specification dialog | OURS |
| side panel | `layers` | Layers | right-hand tab, order 20 | Active Layer Display Options side window |  |
| side panel | `cameras` | Cameras | right-hand tab, order 30 | Project Browser side window (Cameras, Cross Sections, Plan Views…) |  |
| side panel | `openings-library` | Doors & Windows | right-hand tab, order 12 | Library Browser: Core Catalogs > Architectural > Doors / Windows | merged |
| side panel | `estimate` | Estimate | right-hand tab, order 40 | Materials List view tab | side panel retires |
| side panel | `materials` | Materials | right-hand tab, order 15 | Library Browser: Materials catalog + 3D > Materials > Plan Materials dialog | merged |
| workspace view | `materials-list` | Materials List | layout button | Materials List view tab (Tools > Materials List > Calculate…) |  |
| workspace view | `layout` | Layout | layout button [5] | Layout tab (File > Open Layout) |  |
