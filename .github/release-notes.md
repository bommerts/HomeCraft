HomeCraft 0.2.2 brings in whole Chief Architect projects, tracks PDF markups, reads priced materials lists and lets a local assistant suggest edits that you review.

Fix: Imported Chief Architect shortcuts for Find/Replace, Build Foundation, Floor Overview, Point to Point Dimension and about 40 others now run the right command. Shortcuts that share a key are no longer dropped silently.

Fix: Imported shortcuts show readable names, list the built-in shortcuts they replace and ask before overriding one of yours.

Fix: Saving a drawing, picture or export no longer fails when HomeCraft is reading a PDF or ZIP at the same moment.

Fix: Materials list amounts are rounded to the cent on every line, so subtotals always add up. Totals in older plans can shift slightly.

- **Smart Macros:** Choose **CAD > Text > Smart Macros** to add text that follows openings, walls, framing, rooms, schedules and project details. Supported Chief macros import as live text. Scripts never run, and anything skipped is listed with the reason.
- **Whole projects:** Choose **File > Import > Import Chief Project** to bring in the plans, layout pages, CAD details and pictures from a `.caproj`. A summary lists anything missing or not supported. Import is partial. Check each drawing against the original.
- **PDF markups:** **CAD > Redline Manager** lists the comments on review PDFs, jumps to each one on your sheets or floors and tracks corrections to completion.
- **Estimating:** **Tools > Materials List > Import Priced Materials List** reviews every line before anything changes and avoids counting items twice. See subtotals by category, floor, supplier or accounting code.
- **Wall insulation:** **Tools > Wall Insulation Calculator** estimates effective R, RSI and U-values and prints a summary. It is a calculation aid, not a code compliance finding.
- **Materials:** **3D > Materials > Material Generator** makes seamless wood, masonry, stone and tile finishes at real size.
- **Design assistant:** Share a drawing with a compatible local assistant, then accept or skip each suggested change in **Tools > Review Assistant Changes**. One Undo reverses them all. See the [guide](https://github.com/bommerts/HomeCraft/blob/v0.2.2/README.md#optional-local-design-assistant-connection).

## Downloads

| Windows 10/11 x64 | File to choose |
|---|---|
| **Installer (recommended)** | Choose the file ending in `-Setup.exe` to install for your Windows account and add a Start menu shortcut. |
| Portable app | Choose the file ending in `-Portable.exe` and run it. Nothing to install or extract. Settings are saved in your Windows account. |
| Portable ZIP | The same app in a smaller download, with the license. Extract the ZIP and run `HomeCraft.exe`. |

The file ending in `-win-x64.exe` is identical to the portable app.

Windows N editions require the Media Feature Pack for video export.

The app and installer are unsigned. Windows SmartScreen may show a warning.
