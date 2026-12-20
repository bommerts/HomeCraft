use crate::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use std::ffi::{CStr, CString};

struct MenuItem {
    position: u32,
    label: CString,
    id: CString,
    layout: Option<CString>,
    camera: Option<CString>,
}

impl MenuItem {
    fn new(position: u32, entry: PlanRef<'_>) -> Self {
        Self {
            position,
            label: entry.text(c"label").to_owned(),
            id: entry.id().to_owned(),
            layout: entry
                .has(c"layout")
                .then(|| entry.text(c"layout").to_owned()),
            camera: entry
                .has(c"camera")
                .then(|| entry.text(c"camera").to_owned()),
        }
    }

    fn name(&self, view: i32) -> &CStr {
        match view {
            SHEETS => self.layout.as_deref(),
            ORBIT_VIEW => self.camera.as_deref(),
            _ => None,
        }
        .unwrap_or(&self.id)
    }

    fn title(&self, key: &CStr) -> [u16; 512] {
        let separator = if key.is_empty() { c"" } else { c"\t" };
        let caption = bounded_label(&[&self.label, separator, key], 511);
        let mut title = [0; 512];
        write_wide(&mut title, &caption);
        title
    }
}

// Copy just the fields used when Windows opens a menu. Neither the popup
// nor a status hint needs to keep an address inside the catalog.
struct MenuPane {
    handle: *mut c_void,
    source: Option<CString>,
    windows: bool,
    static_count: i32,
    items: Vec<MenuItem>,
}

struct Menus {
    // Windows owns the attached menu. The application owns its item bitmaps.
    root: *mut c_void,
    panes: Vec<MenuPane>,
    icons: Vec<RefCell<Option<Rc<OwnedBitmap>>>>,
    px: Cell<i32>,
    updating: Cell<bool>,
}

thread_local! {
    static MENUS:RefCell<Option<Rc<Menus>>>=const {RefCell::new(None)};
}

impl Menus {
    fn active(&self) -> bool {
        MENUS.with_borrow(|m| m.as_deref().is_some_and(|live| std::ptr::eq(live, self)))
    }

    fn pane(&self, handle: *mut c_void) -> Option<&MenuPane> {
        self.panes.iter().find(|p| p.handle == handle)
    }

    fn resize(&self, px: i32) {
        if self.px.get() == px {
            return;
        }
        let mut clear = tagMENUITEMINFOW {
            cbSize: size_of::<tagMENUITEMINFOW>() as u32,
            fMask: 128,
            ..Default::default()
        };
        // Keep every bitmap if even one item could still reference it.
        // A later popup can retry the change without losing the old cache.
        for pane in &self.panes {
            for entry in &pane.items {
                // SAFETY: positions belong to this registered pane. The
                // bitmap-only update copies a null handle, with no text.
                if !self.active()
                    || unsafe { SetMenuItemInfoW(pane.handle, entry.position, 1, &mut clear) } == 0
                {
                    return;
                }
            }
        }
        self.px.set(px);
        for slot in &self.icons {
            slot.take();
        }
    }
}

fn menu_units(size: usize, name: &[u16], mut write: impl FnMut(usize, u16)) {
    if size == 0 {
        return;
    }
    let mut used = 0;
    for (i, &ch) in name.iter().enumerate() {
        let ampersand = ch == u16::from(b'&');
        let pair =
            matches!(ch, 0xd800..=0xdbff) && matches!(name.get(i + 1), Some(0xdc00..=0xdfff));
        if ch == 0 || used + 1 + usize::from(ampersand || pair) >= size {
            break;
        }
        if ampersand {
            write(used, ch);
            used += 1;
        }
        write(
            used,
            match ch {
                9 | 10 | 13 => 32,
                _ => ch,
            },
        );
        used += 1;
    }
    write(used, 0);
}

pub(crate) fn write_menu_label(out: &mut [u16], name: &[u16]) {
    menu_units(out.len(), name, |index, unit| out[index] = unit);
}

/// # Safety
/// The output must have room for size units and be separate from the
/// null-terminated input. The output may be uninitialized.
#[no_mangle]
pub unsafe extern "C" fn escape_menu(out: *mut u16, size: i32, name: *mut u16) {
    if size > 0 && !out.is_null() {
        let label = unsafe { crate::files::wide_units(name) };
        let dest: &mut [std::mem::MaybeUninit<u16>] =
            unsafe { std::slice::from_raw_parts_mut(out.cast(), size as usize) };
        menu_units(dest.len(), label, |i, unit| {
            dest[i].write(unit);
        });
    }
}

#[test]
fn menu_labels_keep_ampersands_together() {
    let mut out = [99u16; 9];
    let mut name = utf16::<6>("A&\r\nB");
    unsafe { escape_menu(out.as_mut_ptr(), 3, name.as_mut_ptr()) };
    assert_eq!(&out[..4], &[65, 0, 99, 99]);
    unsafe { escape_menu(out.as_mut_ptr(), 7, name.as_mut_ptr()) };
    assert_eq!(&out[..8], &[65, 38, 38, 32, 32, 66, 0, 99]);
}

/// # Safety
/// Retire only after the native owner has finished using the menu.
#[no_mangle]
pub unsafe extern "C" fn dispose_menu_icons() {
    MENUS.take();
}

/// # Safety
/// The editor is starting on the window thread. The main window is
/// live and has no previously installed menu.
pub unsafe fn install_main_menu() {
    let owner = app().main.get();
    let root = unsafe { main_menu() };
    if !root.is_null() && unsafe { SetMenu(owner, root) } == 0 {
        // Windows did not take the menu. Do not retire another menu
        // installed by a nested window message.
        unsafe {
            DestroyMenu(root);
        }
        if MENUS.with_borrow(|m| m.as_ref().is_some_and(|m| m.root == root)) {
            MENUS.take();
        }
    }
}

unsafe fn menu_glyph(menus: &Menus, index: i32) -> Option<Rc<OwnedBitmap>> {
    let slot = menus.icons.get(usize::try_from(index).ok()?)?;
    if let Some(bitmap) = slot.borrow().as_ref() {
        return Some(Rc::clone(bitmap));
    }
    // Windows supplies the menu background independently of the canvas theme.
    let [r, g, b, _] = unsafe { GetSysColor(4) }.to_le_bytes();
    let dark = u32::from(r) + 2 * u32::from(g) + u32::from(b) < 512;
    let px = menus.px.get();
    // SAFETY: indices and icon sheet dimensions are checked before copying.
    let surface = unsafe { action_surface(index, px, dark) }?;
    let bitmap = Rc::new(surface.finish());
    if !menus.active() || menus.px.get() != px {
        return None;
    }
    let mut cached = slot.borrow_mut();
    Some(Rc::clone(cached.get_or_insert(bitmap)))
}

fn build_menu(
    parent: &ToolMenu,
    entries: PlanRef<'_>,
    library: PlanRef<'_>,
    panes: &mut Vec<MenuPane>,
) -> Vec<MenuItem> {
    let mut commands = Vec::new();
    for entry in entries.children() {
        if entry.kind() == NIL {
            parent.separator();
            continue;
        }
        let mut label = [0; 256];
        write_wide(&mut label, entry.text(c"label"));
        if entry.has(c"items") || entry.has(c"source") {
            let Some(child) = ToolMenu::new() else {
                continue;
            };
            let start = panes.len();
            let items = build_menu(&child, entry.field(c"items"), library, panes);
            let pane = MenuPane {
                handle: child.raw(),
                source: entry
                    .has(c"source")
                    .then(|| entry.text(c"source").to_owned()),
                windows: entry.flag(c"windows"),
                static_count: child.len(),
                items,
            };
            if parent.submenu(child, &label) {
                panes.push(pane);
            } else {
                panes.truncate(start);
            }
        } else {
            let cmd = command_for(library, entry.id().to_bytes());
            let position = parent.len() as u32;
            if parent.checked_command(cmd, &label, cmd != 0, false) && !entry.id().is_empty() {
                commands.push(MenuItem::new(position, entry));
            }
        }
    }
    commands
}

/// # Safety
/// Use on the editor thread with a live catalog and no other attached
/// application menu. The caller takes the returned menu and must retire
/// its bitmap registration after destruction.
#[no_mangle]
pub unsafe extern "C" fn main_menu() -> *mut c_void {
    if !editor_available() {
        return null_mut();
    }
    let Some(menu) = ToolMenu::bar() else {
        return null_mut();
    };
    let px = ui_metric(49).clamp(16, 96);
    // SAFETY: construction uses only detached menus. No popup message
    // loop or dispatch runs while borrowing the catalog.
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let n = library.num(c"iconCount") as i32;
    let count = if (1..=2048).contains(&n) { n } else { 0 };
    let icons = (0..count).map(|_| RefCell::new(None)).collect();
    let mut panes = Vec::new();
    build_menu(&menu, library.field(c"menus"), library, &mut panes);
    let root = menu.into_raw();
    MENUS.set(Some(Rc::new(Menus {
        root,
        px: Cell::new(px),
        panes,
        icons,
        updating: Cell::new(false),
    })));
    root
}

fn recent_label(index: usize, path: &DrawingPath) -> Vec<u16> {
    let units = path.units();
    let mut skip = units.len().saturating_sub(300);
    let mut label = vec![38, u16::from(b'0') + ((index + 1) % 10) as u16, 32, 32];
    if skip != 0 {
        // Keep the full path for opening. The menu shows its last 300
        // units, starting after a split UTF-16 pair if necessary.
        if matches!(units[skip], 0xdc00..=0xdfff) && matches!(units[skip - 1], 0xd800..=0xdbff) {
            skip += 1;
        }
        label.extend([46; 3]);
    }
    menu_units(640 - label.len(), &units[skip..], |_, unit| {
        label.push(unit)
    });
    label
}

struct MenuChoice {
    label: Vec<u16>,
    id: i32,
    flags: u32,
}

impl MenuChoice {
    fn command(id: i32, label: &[u16], enabled: bool, checked: bool) -> Self {
        Self {
            id,
            label: label.to_vec(),
            flags: u32::from(!enabled) | 8 * u32::from(checked),
        }
    }
}

fn recent_plans(files: impl Iterator<Item = (i32, DrawingPath)>) -> Vec<MenuChoice> {
    let mut rows: Vec<_> = files
        .map(|(i, path)| MenuChoice {
            label: recent_label(i as usize, &path),
            id: RECENT_PLAN + i,
            flags: 0,
        })
        .collect();
    if rows.is_empty() {
        rows.push(MenuChoice::command(
            0,
            wide_str!("No recent files"),
            false,
            false,
        ));
    } else {
        rows.push(MenuChoice {
            id: 0,
            label: Vec::new(),
            flags: 2048,
        });
        rows.push(MenuChoice::command(
            CLEAR_RECENT,
            wide_str!("Clear Recent Files"),
            true,
            false,
        ));
    }
    rows
}

fn definition_menu(
    source: &CStr,
    drawing: PlanRef<'_>,
    library: PlanRef<'_>,
    selection: PlanRef<'_>,
    locked: bool,
) -> Vec<MenuChoice> {
    let (options, selected, enabled, base, end) = match source.to_bytes() {
        b"wall-types" => (
            drawing.field(c"wallTypes"),
            Some(selection.text(c"typeId")),
            selection.has(c"thickness") && !locked,
            WALL_TYPES,
            LAYER_SETS,
        ),
        b"templates" => (library.field(c"templates"), None, true, TEMPLATES, STYLES),
        _ => (
            drawing.field(c"layerSets"),
            Some(drawing.text(c"activeLayerSet")),
            true,
            LAYER_SETS,
            RECENT_PLAN,
        ),
    };
    if options.count() == 0 {
        return vec![MenuChoice::command(
            0,
            wide_str!("No definitions in this plan"),
            false,
            false,
        )];
    }
    (0..options.count().min(end - base))
        .map(|i| {
            let item = options.at(i);
            let mut name = [0; 256];
            let mut label = [0; 512];
            write_wide(&mut name, item.text(c"name"));
            write_menu_label(&mut label, &name);
            MenuChoice::command(base + i, &label, enabled, Some(item.id()) == selected)
        })
        .collect()
}

fn unit_menu(current: i32) -> Vec<MenuChoice> {
    [
        wide_str!("Feet and inches") as &[u16],
        wide_str!("Inches"),
        wide_str!("Millimeters"),
        wide_str!("Centimeters"),
        wide_str!("Meters"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, label)| MenuChoice::command(UNITS_MENU + i as i32, label, true, i as i32 == current))
    .collect()
}

unsafe fn menu_choices(source: &CStr) -> Vec<MenuChoice> {
    // SAFETY: read the current editor values into owned labels before
    // modifying the native menu. No references cross a Windows callback.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    match source.to_bytes() {
        b"recent" => recent_plans(
            (0..CLEAR_RECENT - RECENT_PLAN)
                .filter_map(|i| unsafe { recent_drawing(i) }.map(|path| (i, path))),
        ),
        b"units" => unit_menu(plan_units(drawing)),
        _ => {
            let library = unsafe { PlanRef::from_raw(scene_library().data) };
            let selection = if source == c"wall-types" {
                app().sel.get()
            } else {
                null_mut()
            };
            let locked = !selection.is_null() && unsafe { item_locked(selection) };
            definition_menu(
                source,
                drawing,
                library,
                unsafe { PlanRef::from_raw(selection) },
                locked,
            )
        }
    }
}

unsafe fn populate(menus: &Menus, pane: &MenuPane, source: &CStr) {
    let m = pane.handle;
    if source == c"toolbars" {
        unsafe { tools_menu(m) };
        return;
    }
    let rows = unsafe { menu_choices(source) };
    // SAFETY: m belongs to this live registration. These operations
    // only change native entries and do not run a popup loop.
    unsafe {
        MenuEntries::with_native(m, |menu| {
            if !menus.active() || !menu.truncate(0) {
                return;
            }
            for row in rows {
                if !menus.active() {
                    return;
                }
                if row.flags == 2048 {
                    menu.separator();
                } else {
                    menu.checked_command(
                        row.id,
                        &row.label,
                        row.flags & 1 == 0,
                        row.flags & 8 != 0,
                    );
                }
            }
        })
    };
}

fn library_item_command(library: PlanRef<'_>, cmd: i32) -> bool {
    cmd >= LIBRARY_ITEM && cmd - LIBRARY_ITEM < library.field(c"items").count()
}

fn tool_checked(cmd: i32, library: PlanRef<'_>, action: PlanRef<'_>) -> bool {
    if matches!(cmd, LAYER_PAINT | LAYER_PICK | ZOOM_REGION | PAN_TOOL) {
        return app().edit_mode.get() == cmd;
    }
    if cmd == SELECT_TOOL && app().edit_mode.get() != 0 {
        return false;
    }
    if cmd == DIM_EXTENSIONS {
        return app().dim_extensions.get();
    }
    if (STYLES..UNITS_MENU).contains(&cmd) {
        let style = app().style.get();
        return !style.is_null()
            && style.cast_const() == library.field(c"styles").at(cmd - STYLES).as_ptr();
    }
    if library_item_command(library, cmd) {
        return app().tool.get() == PLACE
            && app().item.get().cast_const()
                == library.field(c"items").at(cmd - LIBRARY_ITEM).as_ptr();
    }
    if (DOCK_FIRST..DOCK_FIRST + PANEL_COUNT).contains(&cmd) {
        return panel_visible(cmd - DOCK_FIRST);
    }
    if cmd == TOOLS_PANEL {
        return panel_visible(P_PALETTE);
    }
    let variant = app().variant.get();
    if variant != 0 {
        cmd == variant
    } else {
        action.is(c"category", c"tool") && cmd == app().tool.get()
    }
}

fn help_line(pane: &MenuPane, cmd: i32, view: i32, library: PlanRef<'_>) -> Option<[u16; 1200]> {
    let name = pane
        .items
        .iter()
        .map(|entry| entry.name(view))
        .find(|name| !name.is_empty() && command_for(library, name.to_bytes()) == cmd)?;
    let action = library.field(c"actions").find_id(name);
    let hint = action.text(c"hint");
    let message = if hint.is_empty() {
        action.text(c"label")
    } else {
        hint
    };
    if message.is_empty() {
        return None;
    }
    let mut line = [0; 1200];
    write_wide(&mut line, message);
    Some(line)
}

/// # Safety
/// Call on the editor thread while the status control and catalog are live.
#[no_mangle]
pub unsafe extern "C" fn menu_help(menu: *mut c_void, cmd: i32, view: i32) -> bool {
    let Some(menus) = MENUS.with_borrow(Clone::clone) else {
        return false;
    };
    let Some(pane) = menus.pane(menu) else {
        return false;
    };
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let Some(mut line) = help_line(pane, cmd, view, library) else {
        return false;
    };
    unsafe {
        SetWindowTextW(app().status.get(), line.as_mut_ptr());
    }
    true
}

struct MenuUpdate {
    title: [u16; 512],
    cmd: i32,
    checked: bool,
    reset_check: bool,
    icon: i32,
}

fn menu_update(
    entry: &MenuItem,
    view: i32,
    library: PlanRef<'_>,
    prefs: PlanRef<'_>,
) -> Option<MenuUpdate> {
    let name = entry.name(view);
    let cmd = command_for(library, name.to_bytes());
    if cmd == 0 {
        return None;
    }
    let action = library.field(c"actions").find_id(name);
    let key = if cmd == EXIT_APP {
        c"Alt+F4"
    } else {
        ShortcutMap::new(library, prefs, shortcut_context()).caption(action)
    };
    Some(MenuUpdate {
        title: entry.title(key),
        cmd,
        checked: tool_checked(cmd, library, action),
        reset_check: cmd == DIM_EXTENSIONS
            || action.is(c"category", c"tool")
            || (STYLES..UNITS_MENU).contains(&cmd)
            || library_item_command(library, cmd),
        icon: if prefs.option(c"menuShowIcons", true) {
            icon_number(library, name)
        } else {
            -1
        },
    })
}

unsafe fn menu_entry(menus: &Menus, pane: &MenuPane, entry: &MenuItem, view: i32) {
    // SAFETY: finish reading the catalog and preferences before any icon
    // rendering or calls which can dispatch nested UI work.
    let Some(mut update) = (unsafe {
        menu_update(
            entry,
            view,
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(app().prefs.get()),
        )
    }) else {
        return;
    };
    let cmd = update.cmd as u32;
    let mut state = unsafe { GetMenuState(menus.root, cmd, 0) };
    if state == u32::MAX {
        state = 0;
    }
    state &= if update.reset_check { 3 } else { 3 | 8 };
    if update.checked {
        state |= 8;
    }
    let bitmap = if state & 8 == 0 {
        unsafe { menu_glyph(menus, update.icon) }
    } else {
        None
    };
    if !menus.active() {
        return;
    }
    let mut info = tagMENUITEMINFOW {
        cbSize: size_of::<tagMENUITEMINFOW>() as u32,
        fMask: 2 | 64 | 1 | 128,
        wID: cmd,
        fState: state,
        dwTypeData: update.title.as_mut_ptr(),
        hbmpItem: bitmap.as_ref().map_or(null_mut(), |b| b.handle()),
        ..Default::default()
    };
    // SAFETY: Windows copies the label and borrows the bitmap. The live
    // registration retains the bitmap beyond this call.
    unsafe {
        SetMenuItemInfoW(pane.handle, entry.position, 1, &mut info);
    }
}

/// # Safety
/// Windows must still own the registered menu on the editor thread.
#[no_mangle]
pub unsafe extern "C" fn main_menu_popup(m: *mut c_void, view: i32) -> bool {
    let Some(menus) = MENUS.with_borrow(Clone::clone) else {
        return false;
    };
    let Some(pane) = menus.pane(m) else {
        return false;
    };
    if menus.updating.get() {
        return true;
    }
    let _updating = TemporaryCell::new(&menus.updating, true);
    menus.resize(ui_metric(49).clamp(16, 96));
    if !menus.active() {
        return false;
    }
    if let Some(source) = &pane.source {
        unsafe { populate(&menus, pane, source) };
    } else {
        for entry in &pane.items {
            if !menus.active() {
                return false;
            }
            unsafe { menu_entry(&menus, pane, entry, view) };
        }
        if pane.windows && menus.active() {
            unsafe {
                view_menu(m, pane.static_count);
            }
        }
    }
    true
}

#[test]
fn menu_labels_and_view_actions_survive_replacing_the_definition() {
    let entry = {
        let definition = json::Owned::from_bytes(
            br#"{"label":"&Copy","id":"copy","layout":"sheet","camera":"picture"}"#,
        )
        .unwrap();
        MenuItem::new(2, definition.view())
    };
    assert_eq!(entry.name(PLAN_VIEW), c"copy");
    assert_eq!(entry.name(SHEETS), c"sheet");
    assert_eq!(entry.name(ORBIT_VIEW), c"picture");
    assert!(entry.title(c"F5").starts_with(wide_str!("&Copy\tF5")));
    assert!(entry.title(c"").starts_with(wide_str!("&Copy")));
}

#[test]
fn dynamic_menu_choices_own_their_text_and_checkmarks() {
    let rows = {
        let drawing = json::Owned::from_bytes(
            br#"{"wallTypes":[{"name":"A&B","id":"A"},{"name":"B","id":"B"}]}"#,
        )
        .unwrap();
        let selection = json::Owned::from_bytes(br#"{"thickness":5,"typeId":"A"}"#).unwrap();
        definition_menu(
            c"wall-types",
            drawing.view(),
            drawing.view(),
            selection.view(),
            true,
        )
    };
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].flags, 9);
    assert_eq!(rows[1].flags, 1);
    assert!(rows[0].label.starts_with(wide_str!("A&&B")));
    assert_eq!(
        unit_menu(2)
            .iter()
            .map(|item| item.flags)
            .collect::<Vec<_>>(),
        [0, 0, 8, 0, 0]
    );
}

#[test]
fn recent_menu_keeps_shortcuts_and_never_splits_a_character() {
    let name = format!("Q{}&{}", '\u{1f30d}', "x".repeat(298));
    let path = DrawingPath::new(&name.encode_utf16().collect::<Vec<_>>()).unwrap();
    let label = recent_label(9, &path);
    assert_eq!(label.last(), Some(&0));
    assert_eq!(
        String::from_utf16(&label[..label.len() - 1]).unwrap(),
        format!("&0  ...&&{}", "x".repeat(298))
    );
    let mut dest = [86; 4];
    write_menu_label(&mut dest[..3], &[65, 0xd83c, 0xdf0d, 0]);
    assert_eq!(dest, [65, 0, 86, 86]);
    write_menu_label(&mut dest, &[65, 0xd83c, 0xdf0d, 0]);
    assert_eq!(dest, [65, 0xd83c, 0xdf0d, 0]);
}
