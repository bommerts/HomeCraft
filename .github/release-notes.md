HomeCraft 0.2.3 checks drawing sets for problems, compares revisions, builds complete sheet sets and shares office standards between projects.

Fix: Clearing the note or assignee of a redline no longer fails with a message about the size of the plan.

Fix: Macros in section notes now show their values, and renaming a macro updates the notes that use it. Older notes that show a macro's name will now print its value.

Fix: Undo and redo no longer leave old Smart Macro text on the drawing.

Fix: A sheet material with no price now shows as missing in the wall takeoff instead of costing zero.

Fix: The Detail Browser is less likely to treat two nearly identical details as the same.

- **Drawing Inspector:** **Tools > Checks > Drawing Inspector** lists broken references, unresolved text, conflicting notes, items off the paper and missing information. Go to each one, or ignore it.
- **Object labels by view:** **CAD > Text > Object Labels by View** gives an object different label text in plans, elevations and sections.
- **Construction assemblies:** Define a wall, floor or roof once in **Build > Construction Assemblies**. Details, schedules and quantities follow it.
- **Compare revisions:** **Tools > Compare Drawing Revisions** shows what changed on the drawing and in a list. Add revision clouds if you want them.
- **Redline tasks:** **CAD > Redline Manager** suggests which PDF markups belong together. Merge, split and track them as tasks.
- **Office standards:** **Tools > Office Standards** shares templates, details, macros, assemblies and drawing standards from one library. Review each difference before anything changes.
- **Sheet sets:** **Tools > Layout > Generate Sheet Set** builds a full set from a reusable template and keeps pages you made or changed.
- **Complete estimate:** **Tools > Materials List > Complete Estimate** finds missing prices, quantities and codes, then suggests matches from your own price lists. You approve each line.
- **Renovation overlay:** **Tools > Renovation Overlay** compares existing and proposed work, shows demolition and lists material differences. Quantities are estimates and demolition is not priced.
- **Property Inspector:** **CAD > Text > Property Inspector** shows an object's live values and turns them into Smart Macros without typing names.

## Downloads

| Windows 10/11 x64 | File to choose |
|---|---|
| **Installer (recommended)** | Choose the file ending in `-Setup.exe` to install for your Windows account and add a Start menu shortcut. |
| Portable app | Choose the file ending in `-Portable.exe` and run it. Nothing to install or extract. Settings are saved in your Windows account. |
| Portable ZIP | The same app in a smaller download, with the license. Extract the ZIP and run `HomeCraft.exe`. |

The file ending in `-win-x64.exe` is identical to the portable app.

Windows N editions require the Media Feature Pack for video export.

The app and installer are unsigned. Windows SmartScreen may show a warning.
