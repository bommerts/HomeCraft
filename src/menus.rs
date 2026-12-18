use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct MenuPane {
    pub handle: *mut c_void,
    pub definition: *mut Json,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct MenusRecord9 {
    pub root: *mut c_void,
    pub panes: *mut MenuPane,
    pub n: i32,
    pub icons: *mut *mut c_void,
    pub count: i32,
    pub px: i32,
}
static mut menus: MenusRecord9 = unsafe { zeroed::<MenusRecord9>() };
#[no_mangle]
pub unsafe extern "C" fn escape_menu(out: *mut u16, size: i32, name: *mut u16) {
    let mut j: i32 = 0;
    if size <= 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while ((*name.offset(i as isize) as i32) != 0 && j + 1 < size) {
            {
                if (*name.offset(i as isize) as i32) == 38 {
                    if j + 2 >= size {
                        break 'cycle1;
                    }
                    (*out.offset({
                        let place = &raw mut j;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = 38u16;
                }
                (*out.offset({
                    let place = &raw mut j;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = (if (*name.offset(i as isize) as i32) == 9
                    || (*name.offset(i as isize) as i32) == 10
                    || (*name.offset(i as isize) as i32) == 13
                {
                    (32u16 as i32)
                } else {
                    (*name.offset(i as isize) as i32)
                }) as u16;
            }
            i += 1;
        }
    }
    (*out.offset(j as isize)) = 0u16;
}

#[no_mangle]
pub unsafe extern "C" fn dispose_menu_icons() {
    {
        let mut i: i32 = 0;
        while i < menus.count {
            if !(*menus.icons.offset(i as isize)).is_null() {
                DeleteObject(*menus.icons.offset(i as isize));
            }
            i += 1;
        }
    }
    free(menus.icons as *mut c_void);
    free(menus.panes as *mut c_void);
    memset(&raw mut menus as *mut c_void, 0, size_of::<MenusRecord9>());
}

/* Windows uses its own menu background, independent of the canvas theme. */

unsafe fn menu_glyph(key: *mut i8) -> *mut c_void {
    if !option(app.prefs, c"menuShowIcons".as_ptr().cast_mut(), true) {
        return null_mut::<c_void>();
    }
    let index: i32 = number(
        get(app.lib.data, c"icons".as_ptr().cast_mut()),
        key,
        -1i32 as f64,
    ) as i32;
    if index < 0 || index >= menus.count {
        return null_mut::<c_void>();
    }
    if (*menus.icons.offset(index as isize)).is_null() {
        let c: u32 = GetSysColor(4);
        (*menus.icons.offset(index as isize)) = action_bitmap(
            key,
            menus.px,
            (((((c as u64) & 255u64) as u8) as i32)
                + 2 * (((((((c as u16) as i32) >> 8) as u64) & 255u64) as u8) as i32)
                + (((((c >> 16) as u64) & 255u64) as u8) as i32)
                < 512),
        );
    }
    return *menus.icons.offset(index as isize);
}

unsafe fn build_menu(parent: *mut c_void, list: *mut Json) {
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
                    menus.panes = (resize(
                        menus.panes as *mut c_void,
                        (((menus.n + 1) as usize) * size_of::<MenuPane>()),
                    ) as *mut MenuPane);
                    (*menus.panes.offset({
                        let place = &raw mut menus.n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = MenuPane {
                        handle: sub,
                        definition: entry,
                    };
                    build_menu(sub, items);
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
    menus.root = CreateMenu();
    menus.px = clamp(ui_metric(49) as f64, 16.0f64, 96.0f64) as i32;
    let count0: i32 = num(app.lib.data, c"iconCount".as_ptr().cast_mut()) as i32;
    if count0 > 0 && count0 <= 2048 {
        menus.icons = (calloc(count0 as usize, size_of::<*mut c_void>()) as *mut *mut c_void);
        if !menus.icons.is_null() {
            menus.count = count0;
        }
    }
    if !menus.root.is_null() {
        build_menu(menus.root, get(app.lib.data, c"menus".as_ptr().cast_mut()));
    }
    return menus.root;
}

unsafe fn recent_plans(m: *mut c_void) {
    let files: *mut Json = get(app.prefs, c"recentFiles".as_ptr().cast_mut());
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
        get(app.lib.data, c"templates".as_ptr().cast_mut())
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
        text(app.sel, c"typeId".as_ptr().cast_mut())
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
                    && (get(app.sel, c"thickness".as_ptr().cast_mut()).is_null()
                        || (item_locked(app.sel) as i32) != 0)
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
                    AppendMenuW(
                        m,
                        state,
                        (UNITS_MENU + i) as u64,
                        *(&raw mut labels as *mut *mut u16).offset(i as isize),
                    );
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
        return app.edit_mode == cmd;
    }
    if cmd == SELECT_TOOL && app.edit_mode != 0 {
        return false;
    }
    if cmd == DIM_EXTENSIONS {
        return app.dim_extensions;
    }
    if cmd >= STYLES && cmd < UNITS_MENU {
        return !app.style.is_null()
            && app.style
                == at(
                    get(app.lib.data, c"styles".as_ptr().cast_mut()),
                    cmd - STYLES,
                );
    }
    if is_library_command(cmd) {
        return app.tool == PLACE
            && app.item
                == at(
                    get(app.lib.data, c"items".as_ptr().cast_mut()),
                    cmd - LIBRARY_ITEM,
                );
    }
    if cmd >= DOCK_FIRST && cmd < DOCK_FIRST + PANEL_COUNT {
        return panel_visible(cmd - DOCK_FIRST);
    }
    if cmd == TOOLS_PANEL {
        return panel_visible(P_PALETTE);
    }
    return (cmd == app.variant && app.variant != 0)
        || ((is(
            action,
            c"category".as_ptr().cast_mut(),
            c"tool".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && app.variant == 0
            && cmd == app.tool);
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
    {
        let mut i: i32 = 0;
        'cycle1: while i < menus.n {
            {
                if (*menus.panes.offset(i as isize)).handle != menu {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let items: *mut Json = get(
                    (*menus.panes.offset(i as isize)).definition,
                    c"items".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(items) {
                        {
                            let name: *mut i8 = menu_action(at(items, j), view);
                            if (*name) == 0 || command_id(name) != cmd {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let a: *mut Json =
                                find_id(get(app.lib.data, c"actions".as_ptr().cast_mut()), name);
                            let message: *mut i8 =
                                if (*text(a, c"hint".as_ptr().cast_mut()) as i32) != 0 {
                                    text(a, c"hint".as_ptr().cast_mut())
                                } else {
                                    text(a, c"label".as_ptr().cast_mut())
                                };
                            if (*message) == 0 {
                                return false;
                            }
                            let mut line: [u16; 1200] = [0; 1200];
                            wide(
                                &raw mut line as *mut u16,
                                ((size_of::<[u16; 1200]>() / size_of::<u16>()) as i32),
                                message,
                            );
                            SetWindowTextW(app.status, &raw mut line as *mut u16);
                            return true;
                        }
                        j += 1;
                    }
                }
                break 'cycle1;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn menu_entry(m: *mut c_void, position: i32, entry: *mut Json, view: i32) {
    let name: *mut i8 = menu_action(entry, view);
    let cmd: i32 = command_id(name);
    if cmd == 0 {
        return;
    }
    let action: *mut Json = find_id(get(app.lib.data, c"actions".as_ptr().cast_mut()), name);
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
        ..zeroed()
    };
    mi.fMask = (((2 | 64) | 1) | 128) as u32;
    mi.wID = cmd as u32;
    mi.fState = state;
    mi.dwTypeData = &raw mut title as *mut u16;
    mi.hbmpItem = if (state & 8u32) != 0 {
        null_mut::<c_void>()
    } else {
        menu_glyph(name)
    };
    SetMenuItemInfoW(m, position as u32, 1, &raw mut mi);
}

#[no_mangle]
pub unsafe extern "C" fn main_menu_popup(m: *mut c_void, view: i32) -> bool {
    let mut pane: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < menus.n {
            if (*menus.panes.offset(i as isize)).handle == m {
                pane = (*menus.panes.offset(i as isize)).definition;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if pane.is_null() {
        return false;
    }
    let px: i32 = clamp(ui_metric(49) as f64, 16.0f64, 96.0f64) as i32;
    if menus.px != px {
        let mut clear: tagMENUITEMINFOW = tagMENUITEMINFOW {
            cbSize: (size_of::<tagMENUITEMINFOW>() as u32),
            fMask: 128u32,
            ..zeroed()
        };
        {
            let mut k: i32 = 0;
            while k < menus.n {
                {
                    let popup: *mut c_void = (*menus.panes.offset(k as isize)).handle;
                    let n: i32 = GetMenuItemCount(popup);
                    {
                        let mut j: i32 = 0;
                        while j < n {
                            SetMenuItemInfoW(popup, j as u32, 1, &raw mut clear);
                            j += 1;
                        }
                    }
                }
                k += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < menus.count {
                {
                    if !(*menus.icons.offset(i as isize)).is_null() {
                        DeleteObject(*menus.icons.offset(i as isize));
                    }
                    (*menus.icons.offset(i as isize)) = null_mut::<c_void>();
                }
                i += 1;
            }
        }
        menus.px = px;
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
                        menu_entry(m, i, entry, view);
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
