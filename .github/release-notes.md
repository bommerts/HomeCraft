HomeCraft 0.2.1 brings in more of your Chief Architect workspace and adds a floor plan preview for compatible local assistants.

Fix: The Detail Browser now finds CAD details stored in named views, including supported polylines and text notes. Choose one view or import all named views together.

- Open a `.caproj` archive, select a plan and save the result as a new `.house` file. Import is partial. Check the drawing against the original.
- Choose **Customize > Import Workspace** to review XML hotkeys, `.toolbar` files and JSON macros. Use **Map Tool** to assign an equivalent command, then activate the saved workspace under **Customize > Workspaces**.
- Assign two or three keys in order, such as `W, A`. Review skipped shortcuts and buttons before switching workspaces.
- Selected text and measurement macros can be translated. Scripts never run. Object and schedule values may need manual entry.
- A compatible local assistant can request a PNG preview and check room labels before submitting a draft. See the [guide](https://github.com/bommerts/HomeCraft/blob/v0.2.1/README.md#optional-local-design-assistant-connection).

- After you approve a future update, HomeCraft can install it quietly and reopen automatically.

## Downloads

| Windows 10/11 x64 | File to choose |
|---|---|
| **Installer (recommended)** | Choose the file ending in `-Setup.exe` to install for your Windows account and add a Start menu shortcut. |
| Portable ZIP | Extract the ZIP and run `HomeCraft.exe`. The archive includes the license. |
| Standalone app | Run the file ending in `-win-x64.exe` directly. |

Windows N editions require the Media Feature Pack for video export.

The app and installer are unsigned. Windows SmartScreen may show a warning.
