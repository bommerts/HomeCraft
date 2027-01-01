# <img src="native/HomeCraft.png" width="48" alt=""> HomeCraft

Draw a floor plan in 2D, compare it with the 3D model side by side, and
walk through the house.

[Download HomeCraft for Windows x64](https://github.com/bommerts/HomeCraft/releases/latest).
Choose the **Setup.exe** installer for a Start menu shortcut, or run
**Portable.exe** with nothing to install. The portable ZIP is a smaller download.

[![HomeCraft showing the Two-Story Starter in 3D beside its labeled first-floor plan](docs/screenshots/overview.png)](docs/screenshots/overview.png)

**Open a `.plan` or `.caproj` file.** Choose **File > Open Plan**
or drop the file onto the window. For a project archive, bring in the
[whole project](#bring-in-a-whole-chief-project) or choose one plan. Review
the summary, then save a new `.house` file. HomeCraft leaves the original
untouched. Import support is [partial](#limits-and-operational-caps).

HomeCraft is a native Windows desktop application written in Rust.
See the [roadmap](ROADMAP.md) and [interface reference](docs/UI-REFERENCE.md).

## Screenshots

**Meadow House** is a copy of the **Ranch Starter** furnished with items
from HomeCraft's library. Compare the 3D view with the floor plan and
framing below. Select any image to view it at full size.

[![3D cutaway of Meadow House showing the open kitchen, dining area, living room, and bedrooms](docs/screenshots/floor-overview.png)](docs/screenshots/floor-overview.png)

| Furnished floor plan | Wall and roof framing |
| :---: | :---: |
| [![Meadow House floor plan with furniture, door swings, and window labels](docs/screenshots/furnished-plan.png)](docs/screenshots/furnished-plan.png) | [![Meadow House in 3D with the wall studs and roof rafters exposed](docs/screenshots/framing.png)](docs/screenshots/framing.png) |

<details>
<summary>Explore both floors of the Two-Story Starter</summary>

| First floor | Second floor |
| :---: | :---: |
| [![First floor with a kitchen and dining area, living room, office, and laundry](docs/screenshots/first-floor.png)](docs/screenshots/first-floor.png) | [![Second floor with three bedrooms, two bathrooms, and a loft beneath the roof plan](docs/screenshots/second-floor.png)](docs/screenshots/second-floor.png) |

To try the side-by-side view, choose **File > Templates > Built-in Plans >
Two-Story Starter**. Press `Shift+K` to open the 3D overview, then
`Shift+F6` to tile the views vertically.

</details>

## Updates

Choose **Help > Check for Updates** or use **Check for Updates** in
**Edit > Preferences > General**. Both work even when automatic checks are off.

<details>
<summary>Show update settings in Preferences</summary>

[![General preferences with startup and daily checks enabled and a Check for Updates button](docs/screenshots/preferences.png)](docs/screenshots/preferences.png)

</details>

In **General**, **Check for updates on startup** and **Check for updates daily**
are independent. Both are on by default. If you previously turned off automatic
checks, both stay off. Daily checks run every 24 hours while HomeCraft is open.

Choose **Yes** to download the Windows update. HomeCraft checks its size
and SHA-256 checksum, asks about unsaved changes, installs the update
silently, and reopens automatically. Canceling the save prompt cancels the
update. Setup installs HomeCraft for your Windows account. Portable copies
stay unchanged.

HomeCraft keeps at most one installer (128 MiB maximum) and removes it on
the next startup.

## Build and test

The build produces a single self-contained executable, **HomeCraft.exe**,
with the plan templates, object library, door and window styles, material
definitions, 3D models, pricing data and toolbar icons embedded inside. It
uses standard Windows system libraries (Win32 controls, GDI, Direct2D, OpenGL,
Windows Imaging Component and Media Foundation) with no Node, Electron or
third-party runtime dependencies. Windows N editions require the Media Feature
Pack for MP4 video export.

On 64-bit Windows, use stable Rust and Cargo for
`x86_64-pc-windows-msvc`, Visual Studio Build Tools with the MSVC x64 tools
and Windows SDK, and PowerShell 7. From the repository root, run

```powershell
.\build.ps1
```

The script sets up the Visual Studio developer shell, builds the release
executable with Cargo and puts **HomeCraft.exe** in the repository
root. Run that file. The Rust 2021 project uses no third-party crates.

To package a release, install Inno Setup 6 and run `.\package.ps1` after
building. It puts four downloads in `release`, using the version from
**HomeCraft.exe**: the installer, the portable app, the same app under the
older `-win-x64.exe` name and a ZIP with the license.

Every release includes the portable app. After pushing the release commit to
`main`, run `.\package.ps1 -Publish`. It checks the version, commit and
release notes, uploads the files as a draft, compares their checksums and
then publishes.

Use `.\build.ps1 -Test` to build and run the Rust unit tests (2,300+ tests)
and the **house** (3,180,000+ checks) and **shell** (300,000+ checks)
regression suites. These suites exercise the plan model, geometry,
importers, exporters, thread safety and desktop UI.
They use temporary files and offscreen drawing surfaces.
Releases are built and published from your PC with the scripts above.
Pushing a commit or version tag does not start a release build.

In VS Code, press **F5** with the **HomeCraft (Rust)** launch
configuration. The tasks use PowerShell 7 (`pwsh`) and the debugger comes
from the Microsoft C/C++ extension.

## Using the editor

- **Plans and templates**: Choose **File > Templates > New Plan From Template**, open an
  existing `.house` file, or drag and drop `.house`, `.plan`, `.caproj`, `.ifc`, `.dxf`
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

### Customize your workspace

Open **Customize > Tool Search** and try words like “hotkeys”, “personal
details” or “sheet title”. The results show the command's menu path and
assigned shortcut. Use **Customize > Keyboard Shortcuts** to change a key
for the view where you use it. Check **Include unassigned** to give a
command its first shortcut. For a sequence, start with a letter
and add one or two letters or digits separated by commas, such as `W, A`. Press them in order, within
0.9 seconds of each other. If the first key also starts a command by itself,
pause to use that command. Separate alternative shortcuts with `|`.

To put the Detail Browser on a toolbar, open the plan view and choose
**Customize > Customize Toolbars**. Search for “Detail Browser”, select a
toolbar and click **Add**. Move the button up or down in the list, then
choose **OK**. **Restore Default** resets the selected toolbar. Button
choices apply to the current view and toolbar configuration.

Arrange your side panels and choose **Customize > Workspaces**. Enter a
name and click **Save Current**. Select a saved workspace and choose **Use**
to restore its toolbars, shortcuts and panel arrangement. Up to 16 named
workspaces are kept in your Windows profile.

### Find a tool or edit a library item

Open **Help > Toolbar Guide** or **Customize > Toolbar Guide**. Filter by
a toolbar in your current view or search all commands by name, shortcut
or menu. The selected command shows its icon, menu, shortcut and usage
notes. Click the icon or **Run Tool** to start an available command.

In **Library Browser** (Ctrl+L), double-click an object, door or window to
adjust its dimensions. Choose whether to place it, save a preset or both.
Use **Library > My Library** to place, edit or remove a saved preset. Up to
256 presets (128 KB total) share the catalog's geometry. Existing objects
keep their dimensions. To replace selected objects, use Enter or right-click
and choose **Replace Selected With This**.

Double-click a material to open its definition. A built-in material can be
edited in this plan or duplicated. A User Catalog material opens its saved
definition. Right-click to see the available copy and save commands.
Use the preview pane to rotate and zoom an object.

### Make a wood, masonry or tile material

Choose **3D > Materials > Material Generator**. Pick a wood, masonry, stone or
tile preset, then adjust its layout, sizes, joints and colors. The preview
updates as you work, and the pattern repeats without a visible seam at real
size. Apply the result to your selection, paint with it or save it to your
User Catalog.

To change a generated material, run Material Generator again and choose
**Edit**. Every surface that uses it updates. The live 3D view does not show
raised texture. Path traced images do.

### Bring in a workspace

Choose **Customize > Import Workspace**. Select a Chief Architect hotkey
XML, `.toolbar` configuration, macro JSON, or a CSV, TSV or JSON export.
A ZIP can combine these. If it has several versions of a file type, choose
one for this workspace. Open project drawings separately.

Review the ready and skipped rows. If an imported shortcut clashes with one
of yours, HomeCraft asks which to keep. A **Released** row shows a built-in
shortcut that the imported one replaces. Nothing changes until you use the
workspace. Use **Map Tool** to assign a shortcut
or button to a different HomeCraft command, or **Skip Row** to leave it
out. Unknown commands, duplicate buttons and conflicting keys can be
skipped. Confirm, then open **Customize > Workspaces**, select the saved
workspace and choose **Use**. Supported toolbar groups take the accepted
buttons in file order. Check the result before relying on your shortcuts.

Text macros go into the current drawing in one undo step. Existing macros
are preserved. HomeCraft never runs Ruby or other scripts. Macros it
understands become live [Smart Macros](#text-that-follows-your-plan). The rest
are listed with the reason, including long scripts and properties HomeCraft
does not have. Some need a value typed in once, such as `schedule.FLR02`. Check
the converted text.

Example CSV using HomeCraft command IDs

~~~csv
Type,Name,Value
hotkey,cad.detailBrowser,Ctrl+Shift+F9
toolbar,Standard,file.new
toolbar,Standard,file.open
toolbar,Standard,cad.detailBrowser
macro,office_note,"For review, preliminary"
~~~

JSON exports can use the same names and IDs

~~~json
{
  "hotkeys": {"cad.detailBrowser": ["Ctrl+Shift+F9"]},
  "toolbars": {"Standard": ["file.new", "file.open", "cad.detailBrowser"]},
  "textMacros": [{"name": "office_note", "value": "For review"}]
}
~~~

The importer reads up to 2,048 entries and 4 MB of text. ZIPs can have up to
512 entries and 64 MB on disk, with up to 2 MB per text file.

### Bring in a whole Chief project

Choose **File > Import > Import Chief Project** and select a `.caproj`. The
list shows every plan, layout, picture and document, with a reason for
anything that cannot be used. Skip what you do not need, then choose a
folder.

- Each readable plan becomes its own `.house` file with its named CAD
  details.
- Layout pages become sheets with their paper size, names, CAD, text and
  linked views. A view that cannot be read becomes a labeled empty frame.
- Pictures become project materials. DXF and DWG drawings become reusable
  details. PDF and CSV files are copied beside the plans.
- A text summary records what came in, what was skipped and what is missing.

The original archive stays unchanged, and existing files are replaced only
if you agree. Pictures and PDFs placed on layout pages, some CAD shapes and
layout line styles are not read. Materials are not applied to surfaces. Check
each sheet against the original.

### Track PDF markups

Choose **CAD > Redline Manager** and add one or more review PDFs. HomeCraft
lists the lines, ink, text callouts, rectangles and circles drawn on them.
The PDFs stay unchanged.

1. Link a PDF page to a layout sheet, or place it on a floor by matching two
   points. HomeCraft suggests sheets with matching numbers or names.
2. Choose **Go To** to open the sheet or floor centered on the markup.
3. Set a status, note, assignee and completion date. Print the correction
   list or export it as CSV.
4. Review the suggested tasks, which group markups that belong together.
   Merge, split or rename a task, or give the whole task a status, note and
   assignee.

Adding a newer version of the same PDF keeps the status of each markup.
Markups print with your sheets only if you ask.

### Reuse named CAD details

Open **CAD > Detail Browser** and import a `.plan` or `.caproj`. Choose
one floor or detail, or **All named detail views** when several are
available. The Detail Browser skips duplicates with identical content.
Review the imported shapes and notes. Each selected view can
contain up to 4,096 items. Verify scale, text placement and linework
against the original. Use DXF for geometry the importer cannot read.

### Text that follows your plan

Choose **CAD > Text > Smart Macros** to show current sizes, framing, room,
schedule and project values in your text. Pick a value, name it, then insert
it into the selected text. The text updates when the plan changes, on plans,
sheets, prints and DXF exports.

A deleted object shows `[missing object]`, and macros that refer to each
other in a loop show `[circular macro]`. Schedule values use the printed mark,
so check them after renumbering. Text on a layout sheet needs a chosen object,
schedule or project value.

To build a macro without typing names, select an object and choose **CAD >
Text > Property Inspector**. Browse its live values, insert the ones you
want, set the units and rounding, then choose **Create Macro**.

### Label objects differently in each view

Choose **CAD > Text > Object Labels by View**. For each kind of object, set
what its label says in plans, elevations and sections. The sample shows the
result before you choose **OK**. Labels follow the object when it changes.

### Create a floor plan from a PDF or image

1. Open a new plan or a floor without walls. Choose **File > Create Floor
   Plan from PDF or Image**. Select a PDF page, PNG, JPEG, BMP or TIFF.
2. Click the two ends of a known dimension, enter the distance in inches
   and click **Trace**. Use a straight, high-contrast drawing cropped to
   one floor. The preview uses up to 2,048 pixels on its longest side.
3. Click a wall to check its endpoints and thickness. Skip dimension lines
   or other marks. Review each proposed gap using **Opening**. Change a
   door to a window, adjust its width or remove it. Reset to recalibrate.
4. Choose **Add to Plan**, check the room count and confirm. HomeCraft
   creates editable walls and openings. Check the result in 3D and compare
   measurements with the source. One Undo removes the import.

Tracing looks for horizontal and vertical walls, with a limit of 256 walls.
Gaps are estimates. Angled walls, faint lines, symbols and text can be
missed or misread. Names and printed dimensions are not read automatically.
PDF, image and ZIP decoding use Windows PowerShell locally. The file limit
is 64 MB. No drawing is sent to an online service by HomeCraft.

### Optional local design assistant connection

A compatible MCP client can look at a drawing you share and propose changes.
It can also propose geometry from an image or PDF you give that client.
Check its privacy settings before sharing project files.
Configure a local stdio server with the full path to HomeCraft.exe and the
argument `--mcp`. For example, replace the path below with your own.

~~~json
{
  "mcpServers": {
    "homecraft": {
      "command": "C:/Path/To/HomeCraft.exe",
      "args": ["--mcp"]
    }
  }
}
~~~

**Edit an open drawing.** Choose **Tools > Review Assistant Changes** and
share the drawing or only the current floor. The assistant can then list,
measure and preview items, search materials and the library, and suggest
edits, additions, deletions and finishes. Return to the same menu to compare
before and after pictures and accept or skip each change. One Undo reverses
them all. Nothing in your drawing changes until you accept it.

Nothing is shared until you choose it. File names, project information,
pictures, prices and layouts are left out. The copy stays in your private app
data folder, is limited to 8 MB and expires after 24 hours. Choose **Stop
sharing** to remove it sooner. Your assistant may send what it reads to its
own service.

The assistant cannot edit curved walls, joined window units or sloped wall
heights, or delete rooms.

**Start a new floor plan.** Ask the client to use `validate_floor_plan` to check dimensions, openings
and room labels, then `preview_floor_plan` for a PNG of the proposed walls,
openings and room locations. Review the preview and warnings before using
`propose_floor_plan` to save a draft. Coordinates are inches,
positive right and down. Walls use centerlines. An opening offset measures
the distance from the start of its wall to its center. This example also
works as a standalone .hcplan file.

~~~json
{
  "walls": [
    {"x1":0,"y1":0,"x2":144,"y2":0,"thickness":6,
     "openings":[{"kind":"window","offset":72,"width":36}]},
    {"x1":144,"y1":0,"x2":144,"y2":120},
    {"x1":144,"y1":120,"x2":0,"y2":120},
    {"x1":0,"y1":120,"x2":0,"y2":0,
     "openings":[{"kind":"door","offset":60,"width":32}]}
  ],
  "rooms": [{"name":"Office","x":72,"y":60}]
}
~~~

Each successful proposal replaces one local file, up to 1 MB, at
`%LOCALAPPDATA%/HomeCraft/Latest.hcplan`. Use **File > Create Floor Plan
from PDF or Image > Review latest local proposal** to inspect it.

### Reuse a detail in another project

1. Open **CAD > Detail Browser**. Select a detail from **This plan** and
   choose **Save to My Details**. To get started with an empty plan, choose
   **Manage Plan Details** and load the construction examples.
2. Open the destination project. In the browser, choose **My Details**,
   search by name and drag a detail onto the plan. Double-clicking starts
   the placement tool. The project gets its own copy. Replacing or removing
   a personal copy leaves details in earlier projects intact.
3. Use **Export** for one `.hcdetail` file with its supporting resources, or
   a full-size 2D DXF in inches. DXF converts notes to text and omits images
   and live links. **Import** accepts `.hcdetail`, details from a `.house`
   project, editable DXF or supported CAD and text from one floor of a
   binary `.plan`. Check the DXF units and compare imported geometry and
   notes with the original. Binary plan import is partial and read-only.

My Details is local to your Windows profile. It holds up to 512 details
or 32 MB in total. Export a copy before removing a detail you want to keep.

### Share office standards between projects

1. Choose **Tools > Office Standards**, then **New Library** or **Open
   Library**. Pick a folder other projects can reach.
2. Choose **Publish** to share templates, details, macros, wall types,
   assemblies and drawing standards from the open project.
3. In another project, open the same library to see what is new or changed.
   Review both versions, then keep the office item, the project item or both.
4. Use **History** to restore an earlier version. The library keeps up to
   five earlier versions of each item.

Undo reverses changes to the project. It does not remove a template that was
added to My Templates.

### Construction assemblies

Choose **Build > Construction Assemblies** to define a wall, floor or roof
once. Its details, text, schedules and material quantities follow that
definition. Assemblies can be renumbered or reordered without breaking links.

### Check, compare and finish a drawing set

- **Drawing Inspector**: **Tools > Checks > Drawing Inspector** lists broken
  references, unresolved text, empty title block fields, items off the paper,
  missing pictures, conflicting notes, open redlines and missing prices.
  Choose **Go To** to fix one, or **Ignore** to leave it alone. The check can
  also run before you print sheets or export a PDF.
- **Sheet sets**: **Tools > Layout > Generate Sheet Set** adds a full set of
  pages from a template you can save and reuse. Review the pages, scales and
  numbers first. Pages you made or changed are kept. One Undo reverses it.
- **Revisions**: **Tools > Compare Drawing Revisions** compares the drawing
  with its last saved copy, a backup or another `.house` file. Review the
  changes on the drawing or as a list, then add revision clouds if you want
  them.
- **Renovation**: **Tools > Renovation Overlay** keeps an existing condition
  from the current drawing or an as-built file. View existing, demolition,
  proposed or combined work and list the material differences.
- **Estimates**: **Tools > Materials List > Complete Estimate** finds missing
  prices, quantities, units and accounting codes. It suggests matches only
  from the Master List, this project, saved lists or a price file you pick.
  Only lines you tick are changed.

Review the results before you issue drawings or place orders. The inspector
cannot find every mistake, and renovation quantities are estimates.
Demolition is not priced.

### Automatic sheet titles

Choose **File > Project Information > Layout Options**, or open **File >
Layout Options** directly. Automatic titles are enabled in new built-in
templates. Turn them on in existing projects when you want to change the
printed labels.

- Choose **Existing**, **Proposed**, **No prefix** or **From file name**.
  The last option recognizes `-AB`, “existing”, “as built” and “as-built”
  for Existing, and `-N`, “new” and “proposed” for Proposed. “Newport” and
  “Smith-North” do not match.
- The three lists match words in the view name or layer set. By default,
  “schedule, legend, site, plot, render” skips the Existing or Proposed
  prefix. Clear a list to remove those exceptions. Hiding a scale label
  leaves the actual drawing scale unchanged.
- Edit a frame's **View title** to keep your wording. Its **Title** tab
  lets you return to automatic naming or override the scale label.

### Connected plan views and construction details

1. Frame a floor in plan view. In **Tools > Layer Settings > Manage Saved
   Views**, copy the active layer set, name it and check **Save floor, pan
   and zoom**. Open that view again in the Project Browser to return to
   the same spot. Existing layer sets still work without a saved position.
2. Choose **File > Send to Layout**. Under **Plan or detail**, pick the
   linked view. Its sheet frame follows the floor, center and visible layers.
   Set the print scale on the sheet. To change the saved position, use
   **Update floor, pan and zoom** in Manage Saved Views. Panning the frame
   directly on the sheet detaches it.
3. Press **Shift+V** for **CAD > CAD Detail Management**. Load construction
   detail examples or save a selection of CAD shapes and text. **Insert**
   places a linked instance. To change the source, place an editable copy,
   edit and select its parts, then choose **Update from selection** on the
   original detail. Duplicate it first for an independent variation.
4. Send a CAD detail to layout and give it a number. **Link to a different
   view** on the frame's shortcut menu swaps the detail while keeping its
   box, scale and alignment. Use **CAD > Text > Callout**, then **Ctrl+E**
   on the callout to link it to a plan view, sheet or placed detail.
   Double-click the callout to follow it. A question mark flags a broken link.
5. Edit shared wording in **CAD > Text > Text Macro Management**. A detail
   note containing `%trim%` uses the value of the `trim` macro. Set floor
   overrides in **CAD > Detail Designations**. On a sheet, the detail
   frame's floor chooses which wording appears.
6. Use **CAD > Create Detail Sheet** for a numbered 4 by 4 grid or a
   stacked wall section. For a first section, load all 70 example details
   and symbols, choose **Stacked wall section**, and accept the defaults.
   To make your own stackable section, use construction points at the
   local origin and where the next section starts. Choose the same scale
   for the whole stack. Individual details can use scales up to full size.

Project details and saved views live in the `.house` file. **Tools > Project
Standards and Analysis** can copy details and default wording from another
plan, add schedules and view presets, and report areas by floor and room
type. Review the example details and adapt them to the project before use.

**Tools > Style and Rendering Presets** includes ten architectural palettes
for selected doors, windows, stairs, railings, cabinets and fixtures. Locked
items stay unchanged. Its fourteen rendering presets can change a 3D view
or set the plan defaults. Choose **Details** to review the settings first.

### Wall finishes and editing shortcuts

| Shortcut | Action |
| --- | --- |
| Ctrl+Alt+R | Draw a wall material region in plan or 3D. |
| Ctrl+Alt+M | Switch to the Material Painter. |
| Ctrl+Shift+B | Apply a material band to selected walls. |
| Ctrl+C, Ctrl+V | Copy a selected region's finish and elevations, then paste on another wall. |

To wrap a foundation or add wainscoting, select the walls first. In 3D,
Shift-click each wall face. Choose **Build > Wall > Apply Material Band**,
pick the material and enter the bottom and top above each floor. Choose
the picked faces, exterior, interior, left, right or both sides. The band
follows the full width of each target at the time of placement. Doors and
windows cut through it automatically. One undo removes the batch.
A matching band can be repainted. A different overlapping region or
a locked target stops the batch without changing other walls.

After copying a region, select walls before pasting to review the settings
for a batch. With no walls selected, paste and click each destination face.
Press Esc when finished. These shortcuts can be reassigned in the shortcut editor.

Use **Angle Snaps** to level a note leader by dragging its bend or tip.
Enable object and endpoint snaps to join a tip to an existing endpoint.
Hold Ctrl for free placement. The arrowhead stays attached.

In Build Roof, enter a pitch as a rise per 12 or a ratio such as `12:12`.
Choose **Gable** and enable **Build roof planes now** or **Auto rebuild roofs**.
The style stays with the roof on later rebuilds. Your wall settings stay intact.
Select **Use wall settings** to follow individual wall pitches and gables again.
To put a style on the walls, check **Update wall settings** and review the old
and new values before choosing **Apply All**. Cancel leaves the plan unchanged.
**Roof options** controls which floors and existing planes to include.

For **Join Roof Planes**, select a plane and click inside the other one, or
start with no selection and click the two facing edges. Both edges move to
their shared line in one undo step. If the baselines are slightly out of
parallel, the ridge can slope even when both planes have the same peak height.
The status bar reports the slope. A message explains any unmatched ends or gaps.

### Entry gables, gutters and porches

Select an exterior door or window and choose **Build > Roof > Gable Over
Door or Window**. Check the proposed slopes, width and host wall. **Roof
changes** lists the planes that will change. The preview tells you whether
the gable can join an existing eave or needs a roof rebuild. If the roof is
hidden, check **3D Display Options** and use a full camera.

When you draw a manual roof plane, review each exposed eave before accepting
it. To change it later, select the plane and choose **Build > Roof > Gutters
and Downspouts**. Trim the gutter from A or B, attach it to the fascia or
omit it. Position each pipe from its trimmed end and choose an automatic
or specific wall attachment within 48 inches. Red marks an unsupported or
blocked pipe. Automatic placement skips it. For a manual attachment, move the
pipe, choose another wall or omit the pipe. **Reset eave** restores automatic
placement. Use it first if adding a gable or fitting a porch roof would move
custom drainage to a different edge.

The **Porch** tool previews stairs, posts and the beam before placing them.
To adjust an existing porch, select it or a railing and choose **Build >
Railing and Deck > Porch Edges and Stairs**. Each edge includes the entire
straight run across the stair opening.

- On **Edge**, turn the stairs and landing or the beam on or off separately.
  Choose end A or B and enter the distance to the near edge of the opening.
  The opening includes 2 1/4 inches of clearance on each side of the stair.
- On **Posts**, choose equal spacing between the two ends or include both
  ends in the count. You can also add, move or remove a single post. To keep
  only the beam, set the post count to zero.
- In plan or 3D, select a tread or the landing. Drag the square handle on
  the landing along the edge. Check the new position and opening in the
  preview, then choose **OK**. **Cancel** keeps the original placement.

For a porch ceiling, use **Room Specification > Ceiling > Vaulted (shed)**.
Changing the shed opens **Porch Ceiling and Roof Fit** on OK. You can also
open it from **Shed preview**. Pick the low edge in plan and enter a low
height with either pitch or high height. **Move walls with ceiling** controls
wall changes separately. **Follow roof above** fits the ceiling under roof
planes and uses the chosen slope in uncovered areas.

Review the section and 3D view. Red marks overlap with the requested slope
and gold marks missing cover. **Roof planes** identifies each affected plane.
**Leave roof unchanged** preserves the roof and its automatic rebuild setting.
Confirm any remaining conflicts to keep them. **Update roof to fit** creates
or refits a manual shed, trims the listed planes and turns off automatic roof
rebuilding. The preview lists any automatic porch planes it will replace.
A protected detail, a split plane or removal of an entire manual plane blocks
the update. The dialog explains which change needs attention.

### Objects and finishes

Press **Ctrl+L** to search 6,201 objects, 5,684 materials and 179 opening
styles in the Library Browser. Try `kitchen island`, `shower`, `fireplace`,
`rocking chair`, `desk lamp` or `quaking aspen`. If a folder filter is active,
use **Show All Folders** to search across the catalog. Select an object to
preview it, then place it in the plan. The library works offline. Saved plans
reference the embedded models by ID.

Under **Doors > Garage**, search for `Craftsman` to find divided top
windows. The 24 new presets come in 9 ft and 16 ft widths. Use **Specialty**
to change the panel design, toggle windows or move them to a side stack
or the full door. **Glass and hardware** controls the grid and glazing.
These are editable HomeCraft designs. Prices are planning allowances.

The design references include [Haas carriage doors](https://www.haasdoor.com/residential/AmericanTradition/index.html)
for overlays and divided glazing, [Clopay Gallery](https://www.clopaydoor.com/gallerysteel)
for panel lengths and grooves, [Clopay Modern Steel](https://www.clopaydoor.com/modern-steel-plank)
for wood-look planks, [Raynor VersaView](https://raynor.com/decorative-window-options/versaview-window-gallery/)
for stacked windows and [Overhead Door](https://www.overheaddoor.com/residential/details/glass-panel-garage-doors)
for full-view glass.

Under **Cabinets > Configurable**, the 319 presets use the cabinet editor.
Other new objects include closets, shelves, bath assemblies, fireplaces,
garden structures, window accessories, railings, stair parts and mechanical,
electrical and plumbing fixtures. A freestanding model can be resized
and painted. For functional stairs or openings, use the building tools.
Room trim has a separate selection of 759 molding profiles.

Choose **Tools > X18 Library** to search by entry name, folder, type or
plant variety. For example, search for `Clemson spineless`, choose the
okra plant and click **Use** to place it. The hint below the list includes
a row number to distinguish entries with the same name. For presets that
modify an existing object, select the object before opening the library.

The picker covers all 6,792 entries in the November 25, 2026
[Rabbitt Design X18 inventory](https://www.rabbittdesign.net/shop/p/full-rabbitt-design-library-x18).
It includes 5,798 assets and 994 editor commands. HomeCraft supplies its
own designs and tool behavior. Some variants share designs. Check sizes,
finishes and notes before using them on a project.

Planting paths place fixed rows of plants. Cladding uses a relief finish.
Some artwork uses abstract designs. Reapply the area and footing tools
after editing the plan to update their totals. Fill in circuit numbers
on the electrical panel schedule by hand.

The library includes 1,510 models adapted from the eight free
[Sweet Home 3D collections](https://www.sweethome3d.com/import-models/)
in release 1.9.3. These include 52 lights with editable light sources and
25 tree models under **Exteriors > Plants > Trees > 3D Models**. Fixed plant
models follow terrain. For seasonal appearance and growth, use the plant presets
in **Plant Chooser**. Doors, windows, stairs and cabinets labeled **(Model)**
are freestanding objects. Use the dedicated building tools for wall openings,
stairwells and configurable cabinets.

HomeCraft uses simplified geometry and its own paintable finishes.
Source texture maps and fine details can look different. The library works
offline without a login.

### Common hotkeys

See the [default hotkeys](docs/UI-REFERENCE.md#5-default-hotkeys).
A classic preset is also available in Preferences.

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

In a 3D overview, choose **Reset to House** to frame the building and center
rotation on it. Drag to orbit. Release to stop or use **Spin** to keep turning.
**3D > Keep Camera Above Ground** limits the camera to the surface of the site
or higher. It starts on. Turn it off for a view from below.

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
- **Priced materials lists**: **Tools > Materials List > Import Priced
  Materials List** reads a CSV with quantities and prices and shows every line
  for review. Update the plan, the Master List or both. Imported lines can
  replace calculated lines, update only their prices, or be added. Importing
  the same file again updates its lines, so nothing is counted twice. See
  subtotals by category, floor, supplier or accounting code. **Full estimate
  CSV** exports every column, ready to edit and import again.
- **Wall insulation**: **Tools > Wall Insulation Calculator** estimates a
  wall's effective R, RSI and U-value from its layers and framing. Start from
  20 common walls or choose **Use Wall**, then save, print or attach the
  result to a wall type. Steel stud results are approximate. This is a
  calculation aid, not a code compliance finding.
- **CAD, BIM and 3D exchange**:
  - **DXF / DWG**: Import ASCII DXF (points, lines, polylines, arcs, circles,
    ellipses, text) and convert selected lines to walls; export 2D/3D DXF in
    inches. DWG import uses a separately installed ODA File Converter in
    Program Files.
  - **Binary plans and projects**: Import a `.plan` drawing or select one
    inside a `.caproj` archive. Review the summary before saving.
  - **IFC**: Import uncompressed IFC models and export IFC4 in meters while
    preserving project and element IDs.
  - **3D and image exports**: OBJ (inches), STL (millimeters), 3DS, glTF, GLB,
    USDZ, COLLADA (DAE), PNG, WebP and WebM.

## Limits and operational caps

- **Plans and history**: Native `.house` files are capped at 32 MiB and 1,000,000 JSON
  values. Undo and redo share up to 50 edits (~64 MiB of snapshots).
- **Recovery copies**: Choose **Ignore** to stop seeing a copy at startup.
  You can still open it from **File > Recover Auto Save**. New or changed
  copies appear at startup. **Cancel** dismisses the prompt for now.
  **Delete** asks for confirmation before removing the selected copy.
  HomeCraft keeps up to 30 autosaves (256 MiB total) in
  `%LOCALAPPDATA%\OpenArchitect-Archives\AutoSave`, protecting active sessions.
- **Importers**:
  - `.plan` import is partial (focused on straight walls, layers,
    openings, floors, rooms, cabinets, fixtures, devices, roofs and common
    stairs) and capped at 64 MiB, 250,000 binary records, 5,000 source walls
    and 16,000 floor items. A `.caproj` can contain up to 8,192 archive
    entries within 512 MiB. A whole project import reads up to 32 plans, 128
    sheets and 1,024 pictures.
  - DWG conversion uses AutoCAD 2018 format with a 3-minute timeout and 32 MiB
    limit; automated tests use a converter stand-in rather than the external
    ODA binary.
  - IFC import is capped at 32 MiB, 500,000 entities, 16,384 building elements
    and 100,000 profile points; complex solids, stairs and some site elements
    may be simplified or omitted.
  - DXF import handles up to 10,000 entities, 100,000 polyline vertices and
    2,048 converted wall segments.
- **Redlines and estimates**: A plan holds up to 32 marked-up PDFs (64 MB
  each) and 4,000 markups. Encrypted PDFs cannot be read. Page pictures are
  gray and need the original PDF. A priced list can be up to 4 MB, with up to
  3,000 imported and manual lines per plan. A plan keeps up to 64 saved
  insulation assemblies and 256 construction assemblies.
- **Office Standards and checks**: A library holds up to 2,000 items or
  32 MB. The Drawing Inspector lists up to 2,000 problems. Compare Drawing
  Revisions lists up to 5,000 changes and adds up to 200 clouds at a time.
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

HomeCraft uses safe Rust interfaces for plan editing, geometry, rendering,
file exchange and Windows message handling. See the
[architecture notes](docs/ARCHITECTURE.md) for details on data ownership,
thread safety and native interfaces. The [Windows benchmarks](docs/PERFORMANCE.md)
cover startup, editing, 3D navigation, memory use and build times.

| Path | What it does |
|---|---|
| `build.ps1`, `Cargo.toml`, `build.rs`, `tools/resources.rs` | Windows release build, resource packing and test setup |
| `package.ps1`, `HomeCraft.iss` | Installer, portable app and ZIP, and publishing a release |
| `src/main.rs`, `windows.rs` | Application entry point, Win32 window shell and dialogs |
| `src/lib.rs`, `types.rs`, `sys.rs` | Shared editor modules, data structures and system interfaces |
| `src/json.rs`, `files.rs`, `units.rs`, `geometry.rs`, `model.rs`, `plan.rs` | JSON, files, unit conversion, geometry, plan drawing and undo/redo |
| `src/editor.rs`, `selection.rs`, `clipboard.rs`, `commands.rs` | 2D plan editor, snapping, selection, clipboard and command dispatch |
| `src/menus.rs`, `toolbars.rs`, `docks.rs`, `browsers.rs`, `inspector.rs`, `spec.rs`, `theme.rs` | Menus, toolbars, dockable browsers, Specification dialogs and theming |
| `src/walls.rs`, `openings.rs`, `rooms.rs`, `levels.rs`, `stairs.rs`, `roofs.rs`, `foundations.rs`, `framing.rs`, `decks.rs`, `railings.rs` | Architectural building systems and structural framing |
| `src/cabinets.rs`, `counters.rs`, `fixtures.rs`, `moldings.rs`, `electrical.rs`, `lighting.rs`, `mep.rs`, `site.rs`, `terrain.rs`, `plants.rs` | Interiors, MEP, site, terrain and landscaping |
| `src/scene.rs`, `view3d.rs`, `render.rs`, `shadows.rs`, `solar.rs`, `effects.rs`, `textures.rs`, `walkthrough.rs`, `movie.rs`, `vr.rs` | 3D scene builder, OpenGL viewport, CPU path tracer, video and OpenXR VR |
| `src/layout.rs`, `layout_editor.rs`, `sheets.rs`, `pdf.rs`, `schedules.rs`, `materials_list.rs`, `estimate.rs`, `price_import.rs`, `insulation.rs` | Layout sheets, PDF/print output, schedules and cost estimating |
| `src/dxf*.rs`, `dwg.rs`, `ifc.rs`, `binary_plan.rs`, `mesh.rs`, `svg.rs`, `images.rs`, `project_import.rs`, `pdf_read.rs`, `redlines.rs`, `legacy.rs` | CAD, BIM, binary plan, 3D mesh, image and legacy Electron data exchange |
| `src/drawing_check.rs`, `revisions.rs`, `renovation.rs`, `redline_tasks.rs`, `sheet_sets.rs` | Drawing checks, revision comparison, renovation overlay, redline tasks and sheet sets |
| `src/smart_macros.rs`, `property_browser.rs`, `view_labels.rs`, `construction.rs`, `office_standards.rs`, `estimate_review.rs` | Live text, labels by view, assemblies, shared standards and estimate completion |
| `native/resources.rc`, `library.json`, `models.bin`, `icons.svg` | Embedded Windows resources, catalog/pricing metadata, indexed 3D geometry and toolbar icons |
| `native/stock.json`, `stock.bin` | Additional object definitions, source credits, floor-plan outlines and indexed meshes |
| `native/tests.c`, `shell_tests.c`, `*.h` | Regression tests for the editor and Windows interface |

## Authors

HomeCraft is written by [bommerts](https://github.com/bommerts).

## License

Copyright (C) 2026 the HomeCraft authors.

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
HomeCraft contributors converted dimensions to inches, simplified and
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
