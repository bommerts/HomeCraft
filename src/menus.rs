use crate::*;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

struct MenuPane {
    handle: *mut c_void,
    definition: *mut Json,
}

struct Menus {
    // Windows owns the attached menu. The application owns its item bitmaps.
    root: *mut c_void,
    panes: Vec<MenuPane>,
    icons: Vec<RefCell<Option<OwnedBitmap>>>,
    px: Cell<i32>,
}

thread_local! {
    static MENUS:RefCell<Option<Rc<Menus>>>=const {RefCell::new(None)};
}

impl Menus {
    fn pane(&self, handle: *mut c_void) -> Option<*mut Json> {
        self.panes
            .iter()
            .find(|p| p.handle == handle)
            .map(|p| p.definition)
    }
}

fn menu_label(out: &mut [std::mem::MaybeUninit<u16>], name: &[u16]) {
    let mut used = 0;
    for &ch in name {
        let ampersand = ch == u16::from(b'&');
        if used + 1 + usize::from(ampersand) >= out.len() {
            break;
        }
        if ampersand {
            out[used].write(ch);
            used += 1;
        }
        out[used].write(match ch {
            9 | 10 | 13 => 32,
            _ => ch,
        });
        used += 1;
    }
    if let Some(end) = out.get_mut(used) {
        end.write(0);
    }
}

/// # Safety
/// The output must have room for size units and be separate from the
/// null-terminated input. The output may be uninitialized.
#[no_mangle]
pub unsafe extern "C" fn escape_menu(out: *mut u16, size: i32, name: *mut u16) {
    if size > 0 && !out.is_null() {
        let label = unsafe { crate::files::wide_units(name) };
        let dest = unsafe { std::slice::from_raw_parts_mut(out.cast(), size as usize) };
        menu_label(dest, label);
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

#[no_mangle]
pub extern "C" fn dispose_menu_icons() {
    MENUS.take();
}

unsafe fn menu_glyph(menus: &Menus, key: *mut i8) -> *mut c_void {
    if !option(
        app().prefs.get(),
        c"menuShowIcons".as_ptr().cast_mut(),
        true,
    ) {
        return null_mut();
    }
    let index = number(
        get(scene_library().data, c"icons".as_ptr().cast_mut()),
        key,
        -1.,
    ) as i32;
    let Some(slot) = menus.icons.get(index as usize) else {
        return null_mut();
    };
    if let Some(bitmap) = slot.borrow().as_ref() {
        return bitmap.handle();
    }
    // Windows supplies the menu background independently of the canvas theme.
    let [r, g, b, _] = GetSysColor(4).to_le_bytes();
    let dark = u32::from(r) + 2 * u32::from(g) + u32::from(b) < 512;
    let px = menus.px.get();
    let Some(surface) = action_surface(key, px, dark) else {
        return null_mut();
    };
    if menus.px.get() != px {
        return null_mut();
    }
    slot.borrow_mut()
        .get_or_insert_with(|| surface.finish())
        .handle()
}

unsafe fn build_menu(parent: *mut c_void, list: *mut Json, panes: &mut Vec<MenuPane>) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let entry: *mut Json = at(list, i);
                let items: *mut Json = get(entry, c"items".as_ptr().cast_mut());
                if entry.is_null() || (*entry).kind == NIL {
                    AppendMenuW(parent, 2048u32, 0u64, null_mut::<u16>());
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut label: [u16; 256] = [0; 256];
                wide(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(entry, c"label".as_ptr().cast_mut()),
                );
                if !items.is_null() || !get(entry, c"source".as_ptr().cast_mut()).is_null() {
                    let sub: *mut c_void = CreatePopupMenu();
                    if sub.is_null()
                        || AppendMenuW(parent, 16u32, sub as u64, &raw mut label as *mut u16) == 0
                    {
                        if !sub.is_null() {
                            DestroyMenu(sub);
                        }
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    panes.push(MenuPane {
                        handle: sub,
                        definition: entry,
                    });
                    build_menu(sub, items, panes);
                } else {
                    let cmd: i32 = command_id(id(entry));
                    AppendMenuW(
                        parent,
                        (0 | (if cmd != 0 { 0 } else { 1 })) as u32,
                        cmd as u64,
                        &raw mut label as *mut u16,
                    );
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn main_menu() -> *mut c_void {
    dispose_menu_icons();
    let root = CreateMenu();
    if root.is_null() {
        return root;
    }
    let px = ui_metric(49).clamp(16, 96);
    let n = num(scene_library().data, c"iconCount".as_ptr().cast_mut()) as i32;
    let count = if (1..=2048).contains(&n) { n } else { 0 };
    let icons = (0..count).map(|_| RefCell::new(None)).collect();
    let mut panes = Vec::new();
    build_menu(
        root,
        get(scene_library().data, c"menus".as_ptr().cast_mut()),
        &mut panes,
    );
    MENUS.set(Some(Rc::new(Menus {
        root,
        px: Cell::new(px),
        panes,
        icons,
    })));
    root
}

unsafe fn recent_plans(m: *mut c_void) {
    let files: *mut Json = get(app().prefs.get(), c"recentFiles".as_ptr().cast_mut());
    let n: i32 = count(files);
    let path: *mut u16 = if n != 0 {
        file_buffer()
    } else {
        null_mut::<u16>()
    };
    {
        let mut i: i32 = 0;
        while i < n && i < CLEAR_RECENT - RECENT_PLAN {
            {
                let mut label: [u16; 640] = [0; 640];
                wide(path, PATH_CHARS, str(at(files, i)));
                let len: usize = wcslen(path);
                let skip: usize = if len > 300usize {
                    (len - 300usize)
                } else {
                    0usize
                };
                let start: i32 = swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("&%d  %ls"),
                    (i + 1) % 10,
                    if skip != 0 {
                        wide_ptr!("...")
                    } else {
                        wide_ptr!("")
                    },
                );
                escape_menu(
                    (&raw mut label as *mut u16).offset(start as isize),
                    (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) - start),
                    path.offset(skip as isize),
                );
                AppendMenuW(
                    m,
                    0u32,
                    (RECENT_PLAN + i) as u64,
                    &raw mut label as *mut u16,
                );
            }
            i += 1;
        }
    }
    free(path as *mut c_void);
    if n != 0 {
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
        AppendMenuW(
            m,
            0u32,
            CLEAR_RECENT as u64,
            wide_ptr!("Clear Recent Files"),
        );
    } else {
        AppendMenuW(m, 1u32, 0u64, wide_ptr!("No recent files"));
    }
}

unsafe fn definition_menu(m: *mut c_void, source: *mut i8) {
    let wall: bool = strcmp(source, c"wall-types".as_ptr().cast_mut()) == 0;
    let templates: bool = strcmp(source, c"templates".as_ptr().cast_mut()) == 0;
    let options: *mut Json = if (templates as i32) != 0 {
        get(scene_library().data, c"templates".as_ptr().cast_mut())
    } else {
        get(
            plan(),
            if (wall as i32) != 0 {
                c"wallTypes".as_ptr().cast_mut()
            } else {
                c"layerSets".as_ptr().cast_mut()
            },
        )
    };
    let selected0: *mut i8 = if (wall as i32) != 0 {
        text(app().sel.get(), c"typeId".as_ptr().cast_mut())
    } else {
        text(plan(), c"activeLayerSet".as_ptr().cast_mut())
    };
    let base: i32 = if (wall as i32) != 0 {
        WALL_TYPES
    } else {
        (if (templates as i32) != 0 {
            TEMPLATES
        } else {
            LAYER_SETS
        })
    };
    let end: i32 = if (wall as i32) != 0 {
        LAYER_SETS
    } else {
        (if (templates as i32) != 0 {
            STYLES
        } else {
            RECENT_PLAN
        })
    };
    {
        let mut i: i32 = 0;
        while i < count(options) && base + i < end {
            {
                let item: *mut Json = at(options, i);
                let mut name: [u16; 256] = [0; 256];
                let mut label: [u16; 512] = [0; 512];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(item, c"name".as_ptr().cast_mut()),
                );
                escape_menu(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    &raw mut name as *mut u16,
                );
                let mut mode: u32 = (if !templates && strcmp(id(item), selected0) == 0 {
                    8
                } else {
                    0
                }) as u32;
                if (wall as i32) != 0
                    && (get(app().sel.get(), c"thickness".as_ptr().cast_mut()).is_null()
                        || (item_locked(app().sel.get()) as i32) != 0)
                {
                    mode |= 1u32;
                }
                AppendMenuW(m, mode, (base + i) as u64, &raw mut label as *mut u16);
            }
            i += 1;
        }
    }
    if count(options) == 0 {
        AppendMenuW(m, 1u32, 0u64, wide_ptr!("No definitions in this plan"));
    }
}

unsafe fn populate(m: *mut c_void, source: *mut i8) {
    'cycle1: while GetMenuItemCount(m) > 0 {
        if DeleteMenu(m, 0u32, 1024u32) == 0 {
            break 'cycle1;
        }
    }
    if strcmp(source, c"toolbars".as_ptr().cast_mut()) == 0 {
        tools_menu(m);
    } else if strcmp(source, c"recent".as_ptr().cast_mut()) == 0 {
        recent_plans(m);
    } else if strcmp(source, c"units".as_ptr().cast_mut()) == 0 {
        let mut labels: [*mut u16; 5] = [
            wide_ptr!("Feet and inches"),
            wide_ptr!("Inches"),
            wide_ptr!("Millimeters"),
            wide_ptr!("Centimeters"),
            wide_ptr!("Meters"),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32)) {
                {
                    let state: u32 = (if i == units(plan()) { 8 } else { 0 }) as u32;
                    AppendMenuW(m, state, (UNITS_MENU + i) as u64, labels[i as usize]);
                }
                i += 1;
            }
        }
    } else {
        definition_menu(m, source);
    }
}

unsafe fn tool_checked(cmd: i32, action: *mut Json) -> bool {
    if cmd == LAYER_PAINT || cmd == LAYER_PICK || cmd == ZOOM_REGION || cmd == PAN_TOOL {
        return app().edit_mode.get() == cmd;
    }
    if cmd == SELECT_TOOL && app().edit_mode.get() != 0 {
        return false;
    }
    if cmd == DIM_EXTENSIONS {
        return app().dim_extensions.get();
    }
    if cmd >= STYLES && cmd < UNITS_MENU {
        return !app().style.get().is_null()
            && app().style.get()
                == at(
                    get(scene_library().data, c"styles".as_ptr().cast_mut()),
                    cmd - STYLES,
                );
    }
    if is_library_command(cmd) {
        return app().tool.get() == PLACE
            && app().item.get()
                == at(
                    get(scene_library().data, c"items".as_ptr().cast_mut()),
                    cmd - LIBRARY_ITEM,
                );
    }
    if cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT {
        return panel_visible(cmd - DOCK_FIRST);
    }
    if cmd == TOOLS_PANEL {
        return panel_visible(P_PALETTE);
    }
    return (cmd == app().variant.get() && app().variant.get() != 0)
        || ((is(
            action,
            c"category".as_ptr().cast_mut(),
            c"tool".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && app().variant.get() == 0
            && cmd == app().tool.get());
}

unsafe fn menu_action(entry: *mut Json, view: i32) -> *mut i8 {
    let mut name: *mut i8 = id(entry);
    if view == SHEETS && !get(entry, c"layout".as_ptr().cast_mut()).is_null() {
        name = text(entry, c"layout".as_ptr().cast_mut());
    } else if view == ORBIT_VIEW && !get(entry, c"camera".as_ptr().cast_mut()).is_null() {
        name = text(entry, c"camera".as_ptr().cast_mut());
    }
    return name;
}

#[no_mangle]
pub unsafe extern "C" fn menu_help(menu: *mut c_void, cmd: i32, view: i32) -> bool {
    let Some(menus) = MENUS.with_borrow(Clone::clone) else {
        return false;
    };
    let Some(pane) = menus.pane(menu) else {
        return false;
    };
    let items = get(pane, c"items".as_ptr().cast_mut());
    for j in 0..count(items) {
        let name = menu_action(at(items, j), view);
        if *name == 0 || command_id(name) != cmd {
            continue;
        }
        let action = find_id(
            get(scene_library().data, c"actions".as_ptr().cast_mut()),
            name,
        );
        let hint = text(action, c"hint".as_ptr().cast_mut());
        let message = if *hint != 0 {
            hint
        } else {
            text(action, c"label".as_ptr().cast_mut())
        };
        if *message == 0 {
            return false;
        }
        let mut line = [0u16; 1200];
        wide(line.as_mut_ptr(), line.len() as i32, message);
        SetWindowTextW(app().status.get(), line.as_mut_ptr());
        return true;
    }
    false
}

unsafe fn menu_entry(menus: &Menus, m: *mut c_void, position: i32, entry: *mut Json, view: i32) {
    let name: *mut i8 = menu_action(entry, view);
    let cmd: i32 = command_id(name);
    if cmd == 0 {
        return;
    }
    let action: *mut Json = find_id(
        get(scene_library().data, c"actions".as_ptr().cast_mut()),
        name,
    );
    let key: *mut i8 = if cmd == EXIT_APP {
        c"Alt+F4".as_ptr().cast_mut()
    } else {
        hotkey_text(action)
    };
    let mut caption: [i8; 512] = [0; 512];
    snprintf(
        &raw mut caption as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        text(entry, c"label".as_ptr().cast_mut()),
        if (*key as i32) != 0 {
            c"\t".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        key,
    );
    let mut title: [u16; 512] = [0; 512];
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        &raw mut caption as *mut i8,
    );
    let mut state: u32 = GetMenuState(menus.root, cmd as u32, 0u32);
    if state == (-1i32 as u32) {
        state = 0u32;
    }
    state &= (3 | 8) as u32;
    if (cmd == DIM_EXTENSIONS
        || (is(
            action,
            c"category".as_ptr().cast_mut(),
            c"tool".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (cmd >= STYLES && cmd < UNITS_MENU)
        || is_library_command(cmd))
    {
        state &= !8 as u32;
    }
    if tool_checked(cmd, action) {
        state |= 8u32;
    }
    let mut mi: tagMENUITEMINFOW = tagMENUITEMINFOW {
        cbSize: (size_of::<tagMENUITEMINFOW>() as u32),
        ..Default::default()
    };
    mi.fMask = (((2 | 64) | 1) | 128) as u32;
    mi.wID = cmd as u32;
    mi.fState = state;
    mi.dwTypeData = &raw mut title as *mut u16;
    mi.hbmpItem = if (state & 8u32) != 0 {
        null_mut::<c_void>()
    } else {
        menu_glyph(menus, name)
    };
    SetMenuItemInfoW(m, position as u32, 1, &raw mut mi);
}

#[no_mangle]
pub unsafe extern "C" fn main_menu_popup(m: *mut c_void, view: i32) -> bool {
    let Some(menus) = MENUS.with_borrow(Clone::clone) else {
        return false;
    };
    let Some(pane) = menus.pane(m) else {
        return false;
    };
    let px = ui_metric(49).clamp(16, 96);
    if menus.px.replace(px) != px {
        let mut clear = tagMENUITEMINFOW {
            cbSize: size_of::<tagMENUITEMINFOW>() as u32,
            fMask: 128,
            ..Default::default()
        };
        for popup in &menus.panes {
            for j in 0..GetMenuItemCount(popup.handle) {
                SetMenuItemInfoW(popup.handle, j as u32, 1, &mut clear);
            }
        }
        for slot in &menus.icons {
            slot.take();
        }
    }
    let items: *mut Json = get(pane, c"items".as_ptr().cast_mut());
    if !get(pane, c"source".as_ptr().cast_mut()).is_null() {
        populate(m, text(pane, c"source".as_ptr().cast_mut()));
    } else {
        {
            let mut i: i32 = 0;
            while i < count(items) {
                {
                    let entry: *mut Json = at(items, i);
                    if (*id(entry)) != 0 {
                        menu_entry(&menus, m, i, entry, view);
                    }
                }
                i += 1;
            }
        }
        if flag(pane, c"windows".as_ptr().cast_mut()) {
            view_menu(m, count(items));
        }
    }
    return true;
}
