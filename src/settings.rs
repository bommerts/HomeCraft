use crate::*;
/* Preferences and templates belong to this Windows account. The saved plan
never contains recent paths, custom hotkeys or machine preferences. */

unsafe fn read_local(path: *mut u16, limit: u32) -> *mut Json {
    let mut info: _WIN32_FILE_ATTRIBUTE_DATA = _WIN32_FILE_ATTRIBUTE_DATA::default();
    if ((*path as i32) != 0
        && GetFileAttributesExW(path, GetFileExInfoStandard, &raw mut info as *mut c_void) != 0
        && info.nFileSizeHigh == 0
        && info.nFileSizeLow <= limit)
    {
        let j: *mut Json = read_plan(path);
        if !j.is_null() && (*j).kind == OBJECT {
            return j;
        }
        drop(j);
    }
    return node(OBJECT);
}

#[no_mangle]
pub unsafe extern "C" fn save_bounded_json(path: *mut u16, data: *mut Json, limit: usize) -> bool {
    let bytes: *mut i8 = encode(data);
    let ok: bool = (!bytes.is_null()
        && strlen(bytes) <= limit
        && ((*path) == 0 || (save_bytes(path, bytes) as i32) != 0));
    free(bytes as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn catalog_save() -> bool {
    return save_bounded_json(
        app().catalog_path.as_ptr().cast::<u16>(),
        app().catalog.get(),
        (16u32 * 1024u32 * 1024u32) as usize,
    );
}

thread_local! {
    static IN_PREFERENCES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RESET_OPTIONS: std::cell::Cell<[bool;5]> = const { std::cell::Cell::new([false;5]) };
}
#[no_mangle]
pub unsafe extern "C" fn preferences_save() -> bool {
    if IN_PREFERENCES.get() {
        return true;
    }
    return save_bounded_json(
        app().preferences_path.as_ptr().cast::<u16>(),
        app().prefs.get(),
        (1024 * 1024) as usize,
    );
}

#[no_mangle]
pub unsafe extern "C" fn preferences_init(dir: *mut u16) {
    app().preferences_path.as_array_of_cells()[0].set({
        let value = {
            let value = 0u16;
            app().catalog_path.as_array_of_cells()[0].set(value);
            value
        };
        app().templates_path.as_array_of_cells()[0].set(value);
        value
    });
    if (!dir.is_null()
        && (*dir as i32) != 0
        && wcslen(dir) < ((((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) - 45) as usize))
    {
        swprintf(
            app().preferences_path.as_ptr().cast::<u16>(),
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\\OpenArchitect-settings.json"),
            dir,
        );
        swprintf(
            app().catalog_path.as_ptr().cast::<u16>(),
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\\OpenArchitect-materials.json"),
            dir,
        );
        swprintf(
            app().templates_path.as_ptr().cast::<u16>(),
            (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\\OpenArchitect-templates.json"),
            dir,
        );
    }
    drop(app().prefs.get());
    drop(app().templates.get());
    drop(app().catalog.get());
    app().catalog.set(read_local(
        app().catalog_path.as_ptr().cast::<u16>(),
        16u32 * 1024u32 * 1024u32,
    ));
    normalize_materials(app().catalog.get());
    app().prefs.set(read_local(
        app().preferences_path.as_ptr().cast::<u16>(),
        (1024 * 1024) as u32,
    ));
    app().templates.set(read_local(
        app().templates_path.as_ptr().cast::<u16>(),
        32u32 * 1024u32 * 1024u32,
    ));
    normalize_recent(PlanEdit::from_raw(app().prefs.get()));
    if ensure(app().templates.get(), c"items".as_ptr().cast_mut(), ARRAY).is_null() {
        put(
            app().templates.get(),
            c"items".as_ptr().cast_mut(),
            node(ARRAY),
        );
    }
    migrate_templates();
}

unsafe fn display_preferences() {
    app().grid.set(option(
        app().prefs.get(),
        c"showGrid".as_ptr().cast_mut(),
        true,
    ));
    app().side.set(option(
        app().prefs.get(),
        c"showSidebar".as_ptr().cast_mut(),
        true,
    ));
    app().crosshairs.set(option(
        app().prefs.get(),
        c"crosshairs".as_ptr().cast_mut(),
        true,
    ));
    app().thin_lines.set(!option(
        app().prefs.get(),
        c"showLineWeights".as_ptr().cast_mut(),
        true,
    ));
    app()
        .monochrome
        .set(flag(app().prefs.get(), c"monochrome".as_ptr().cast_mut()));
    app()
        .ghost
        .set(flag(app().prefs.get(), c"showBelow".as_ptr().cast_mut()));
    app()
        .above
        .set(flag(app().prefs.get(), c"showAbove".as_ptr().cast_mut()));
}

#[no_mangle]
pub unsafe extern "C" fn preferences_apply() {
    display_preferences();
    history_limit(
        app().doc.as_ptr(),
        if (option(app().prefs.get(), c"undoEnabled".as_ptr().cast_mut(), true) as i32) != 0 {
            (clamp(
                number(app().prefs.get(), c"maxUndos".as_ptr().cast_mut(), 50.0f64),
                1.0f64,
                100.0f64,
            ) as i32)
        } else {
            0
        },
    );
}

const RECENT_LIMIT: usize = 10;

fn recent_path(item: PlanRef<'_>) -> Option<DrawingPath> {
    let path: Vec<_> = windows_units(item.as_text())
        .take(DRAWING_PATH_UNITS)
        .collect();
    DrawingPath::new(&path).filter(|p| !p.is_empty())
}

fn normalize_recent(mut prefs: PlanEdit<'_>) {
    let list = prefs.view().field(c"recentFiles");
    if list.kind() != ARRAY {
        prefs.set_strings(c"recentFiles", []);
        return;
    }
    let keep: Vec<_> = list
        .children()
        .enumerate()
        .map(|(index, item)| index < RECENT_LIMIT && recent_path(item).is_some())
        .collect();
    prefs.field(c"recentFiles").retain_slots(&keep);
}

/// # Safety
/// Read on the desktop thread with live preferences. No tree reference
/// escapes the call, even when opening the drawing dispatches messages.
pub unsafe fn recent_drawing(index: i32) -> Option<DrawingPath> {
    if !(0..RECENT_LIMIT as i32).contains(&index) {
        return None;
    }
    recent_path(
        PlanRef::from_raw(app().prefs.get())
            .field(c"recentFiles")
            .at(index),
    )
}

fn remember_path(mut prefs: PlanEdit<'_>, path: &DrawingPath) -> bool {
    if path.is_empty() || prefs.view().is_null() {
        return false;
    }
    // Match WideCharToMultiByte with WC_ERR_INVALID_CHARS. A path that
    // cannot be represented in the JSON preferences is never substituted.
    let Ok(text) = String::from_utf16(path.units()) else {
        return false;
    };
    let Ok(first) = std::ffi::CString::new(text) else {
        return false;
    };
    let mut files = Vec::with_capacity(RECENT_LIMIT);
    files.push(first);
    for old in prefs.view().field(c"recentFiles").children() {
        if let Some(other) = recent_path(old) {
            if !path.same_file_name(&other) {
                files.push(old.as_text().to_owned());
                if files.len() == RECENT_LIMIT {
                    break;
                }
            }
        }
    }
    prefs.set_strings(c"recentFiles", files.iter().map(|s| s.as_c_str()));
    true
}

/// # Safety
/// The desktop must own editable preferences on the current thread.
pub unsafe fn remember_drawing(path: &DrawingPath) {
    if remember_path(PlanEdit::from_raw(app().prefs.get()), path) {
        preferences_save();
    }
}

#[no_mangle]
pub unsafe extern "C" fn preferences_recent(path: *mut u16) {
    if let Some(path) = DrawingPath::from_native(path) {
        remember_drawing(&path);
    }
}

unsafe fn standard_wall(w: *mut Json) -> bool {
    return ((*text(w, c"kind".as_ptr().cast_mut())) == 0
        || (is(w, c"kind".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()) as i32) != 0)
        && !flag(w, c"foundationAuto".as_ptr().cast_mut());
}

unsafe fn ceiling(f: *mut Faces, room: i32) -> *mut Json {
    return (if room >= 0 && room < (*f).n {
        get(
            (*(*f).room.offset(room as isize)).tag,
            c"ceiling".as_ptr().cast_mut(),
        )
    } else {
        null_mut::<Json>()
    });
}

fn ceiling_height(c: PlanRef<'_>) -> f64 {
    return if (c.option(c"adjustWalls", true) as i32) != 0 && !c.is(c"type", c"none") {
        c.num(c"height")
    } else {
        0.0f64
    };
}

#[no_mangle]
pub unsafe extern "C" fn reset_defaults(
    p: *mut Json,
    level: *mut i8,
    heights: bool,
    directives: bool,
    wall_heights: bool,
    dimension_text: bool,
) -> i32 {
    let mut n: i32 = 0;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                if !level.is_null() && !is(l, c"id".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut faces: Faces = Faces::default();
                if (heights as i32) != 0 || (wall_heights as i32) != 0 {
                    faces = detect(p, id(l));
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if !is(w, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (directives as i32) != 0
                                && !get(w, c"roof".as_ptr().cast_mut()).is_null()
                            {
                                unset(w, c"roof".as_ptr().cast_mut());
                                n += 1;
                            }
                            if (!heights && !wall_heights) || !standard_wall(w) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut target: f64 = num(l, c"height".as_ptr().cast_mut());
                            let h: f64 = num(w, c"height".as_ptr().cast_mut());
                            let mut reset: bool = wall_heights;
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < faces.edges {
                                    {
                                        let e: *mut Stretch = faces.edge.offset(k as isize);
                                        if (*e).wall != w {
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let left: *mut Json = ceiling(&raw mut faces, (*e).left);
                                        let right: *mut Json = ceiling(&raw mut faces, (*e).right);
                                        if heights {
                                            if (((option(
                                                left,
                                                c"adjustWalls".as_ptr().cast_mut(),
                                                true,
                                            )
                                                as i32)
                                                != 0
                                                && !get(left, c"height".as_ptr().cast_mut())
                                                    .is_null()
                                                && fabs(
                                                    num(left, c"height".as_ptr().cast_mut()) - h,
                                                ) <= 0.001f64)
                                                || ((option(
                                                    right,
                                                    c"adjustWalls".as_ptr().cast_mut(),
                                                    true,
                                                )
                                                    as i32)
                                                    != 0
                                                    && !get(right, c"height".as_ptr().cast_mut())
                                                        .is_null()
                                                    && fabs(
                                                        num(right, c"height".as_ptr().cast_mut())
                                                            - h,
                                                    ) <= 0.001f64))
                                            {
                                                reset = true;
                                            }
                                        } else {
                                            target = fmax(
                                                target,
                                                fmax(
                                                    ceiling_height(PlanRef::from_raw(left)),
                                                    ceiling_height(PlanRef::from_raw(right)),
                                                ),
                                            );
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if (reset as i32) != 0
                                && (fabs(target - h) > 1e-06f64
                                    || ((wall_heights as i32) != 0
                                        && !get(w, c"heightB".as_ptr().cast_mut()).is_null()))
                            {
                                setnum(w, c"height".as_ptr().cast_mut(), target);
                                if wall_heights {
                                    unset(w, c"heightB".as_ptr().cast_mut());
                                }
                                n += 1;
                            }
                        }
                        j += 1;
                    }
                }
                if heights {
                    {
                        let mut k: i32 = 0;
                        'cycle4: while k < faces.n {
                            {
                                let c: *mut Json = ceiling(&raw mut faces, k);
                                if get(c, c"height".as_ptr().cast_mut()).is_null()
                                    || (*get(c, c"height".as_ptr().cast_mut())).kind != NUMBER
                                {
                                    {
                                        k += 1;
                                        continue 'cycle4;
                                    }
                                }
                                unset(c, c"height".as_ptr().cast_mut());
                                if count(c) == 0
                                    || (count(c) == 1
                                        && (is(
                                            c,
                                            c"type".as_ptr().cast_mut(),
                                            c"flat".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0)
                                {
                                    unset(
                                        (*faces.room.offset(k as isize)).tag,
                                        c"ceiling".as_ptr().cast_mut(),
                                    );
                                }
                                n += 1;
                            }
                            k += 1;
                        }
                    }
                }
                free_faces(&raw mut faces);
            }
            i += 1;
        }
    }
    if dimension_text {
        let a: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(a) {
                if !get(at(a, i), c"textOverride".as_ptr().cast_mut()).is_null()
                    && (*get(at(a, i), c"textOverride".as_ptr().cast_mut())).kind == STRING
                {
                    unset(at(a, i), c"textOverride".as_ptr().cast_mut());
                    n += 1;
                }
                i += 1;
            }
        }
    }
    return n;
}

unsafe fn reset_objects() {
    let mut options: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Reset"),
            path: c"all".as_ptr().cast_mut(),
            label: wide_ptr!("All floors"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"heights".as_ptr().cast_mut(),
            label: wide_ptr!("Room ceiling heights"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof directives in walls"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"walls".as_ptr().cast_mut(),
            label: wide_ptr!("Wall heights at both ends"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"dims".as_ptr().cast_mut(),
            label: wide_ptr!("Dimension text (all floors)"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"_level".as_ptr().cast_mut(),
            label: wide_ptr!("Current floor"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(floor_data(), c"name".as_ptr().cast_mut()),
            ..Default::default()
        },
    ];
    let values = node(OBJECT);
    for (field, setting) in options.iter().zip(RESET_OPTIONS.get()) {
        setbool(values, field.path, setting);
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Reset to Defaults"),
        target: values,
        fields: &raw mut options as *mut Setting,
        count: ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let previous: [bool; 5] = std::array::from_fn(|i| flag(values, options[i].path));
        RESET_OPTIONS.set(previous);
        if previous[1..].contains(&true) {
            let n: i32 = reset_defaults(
                plan(),
                (if (flag(values, c"all".as_ptr().cast_mut()) as i32) != 0 {
                    null_mut::<i8>()
                } else {
                    level_id()
                }),
                flag(values, c"heights".as_ptr().cast_mut()),
                flag(values, c"roof".as_ptr().cast_mut()),
                flag(values, c"walls".as_ptr().cast_mut()),
                flag(values, c"dims".as_ptr().cast_mut()),
            );
            if n != 0 {
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"Reset to Defaults (%d setting%s)".as_ptr().cast_mut(),
                    n,
                    if n == 1 {
                        c"".as_ptr().cast_mut()
                    } else {
                        c"s".as_ptr().cast_mut()
                    },
                );
                changed(true);
            } else {
                notice(wide_ptr!("The selected items already use their defaults."));
            }
        }
    }
    drop(values);
}

unsafe fn history() {
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i <= app().doc.get().last {
            {
                let snap: *mut Snapshot =
                    (&raw mut (*app().doc.as_ptr()).history as *mut Snapshot).offset(i as isize);
                let mut label: [i8; 256] = [0; 256];
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%s%d. %s  %s%s".as_ptr().cast_mut(),
                    if i == app().doc.get().current {
                        c"Current: ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    i,
                    &raw mut (*snap).time_label as *mut i8,
                    &raw mut (*snap).label as *mut i8,
                    if (*snap).revision == app().doc.get().saved {
                        c" (saved)".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                list_row(
                    rows,
                    &raw mut label as *mut i8,
                    if i <= app().doc.get().current {
                        c"Return to this step. You can still redo later steps until you edit the plan.".as_ptr().cast_mut()
                    } else {
                        c"Redo through this step.".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
    let pos: i32 = choose_item(
        null_mut::<c_void>(),
        wide_ptr!("Undo History"),
        rows,
        app().doc.get().current,
        wide_ptr!("Go to Step"),
    );
    drop(rows);
    if pos >= 0 && pos != app().doc.get().current {
        cancel_drag();
        if travel(app().doc.as_ptr(), pos - app().doc.get().current) {
            select_one(null_mut::<Json>());
            refresh();
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct PreferenceDraft {
    pub templates: [*mut Json; 2],
    pub footprint: u64,
}
unsafe extern "C" fn preview_preferences(h: *mut c_void, changes: *mut Json, data: *mut c_void) {
    let draft: *mut PreferenceDraft = data as *mut PreferenceDraft;
    template_preferences_edit(h, changes, &raw mut (*draft).templates as *mut *mut Json);
    let preset: bool = (flag(changes, c"_darkDrawing".as_ptr().cast_mut()) as i32) != 0
        || (flag(changes, c"_resetDrawing".as_ptr().cast_mut()) as i32) != 0;
    if preset {
        drawing_preset(
            app().prefs.get(),
            flag(changes, c"_darkDrawing".as_ptr().cast_mut()),
        );
        {
            let mut i: i32 = count(changes) - 1;
            while i >= 0 {
                if strncmp(
                    (*at(changes, i)).key,
                    c"viewColors.".as_ptr().cast_mut(),
                    11usize,
                ) == 0
                {
                    remove_at(changes, i);
                }
                i -= 1;
            }
        }
        let mut fields: [*mut i8; 14] = [
            c"planBackground".as_ptr().cast_mut(),
            c"selectionLine".as_ptr().cast_mut(),
            c"selectionLineOpacity".as_ptr().cast_mut(),
            c"selectionFill".as_ptr().cast_mut(),
            c"selectionFillOpacity".as_ptr().cast_mut(),
            c"handleFill".as_ptr().cast_mut(),
            c"secondaryHandleFill".as_ptr().cast_mut(),
            c"selectedEdgeHandleFill".as_ptr().cast_mut(),
            c"referenceGrid".as_ptr().cast_mut(),
            c"referenceGridMajor".as_ptr().cast_mut(),
            c"reference".as_ptr().cast_mut(),
            c"snap".as_ptr().cast_mut(),
            c"extension".as_ptr().cast_mut(),
            c"crosshair".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 14]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let mut path: [i8; 80] = [0; 80];
                    snprintf(
                        &raw mut path as *mut i8,
                        size_of::<[i8; 80]>(),
                        c"viewColors.%s".as_ptr().cast_mut(),
                        fields[i as usize],
                    );
                    refresh_inspector_field(h, &raw mut path as *mut i8);
                }
                i += 1;
            }
        }
    }
    let stamp: u64 = json_stamp(0u64, changes);
    if (*draft).footprint == 0 {
        (*draft).footprint = stamp;
        return;
    }
    if !preset && stamp == (*draft).footprint {
        return;
    }
    (*draft).footprint = stamp;
    let mode: bool = is(
        app().prefs.get(),
        c"toolbarMode".as_ptr().cast_mut(),
        c"dropdown".as_ptr().cast_mut(),
    );
    let theme: bool = !get(changes, c"interfaceTheme".as_ptr().cast_mut()).is_null()
        && !is(
            app().prefs.get(),
            c"interfaceTheme".as_ptr().cast_mut(),
            text(changes, c"interfaceTheme".as_ptr().cast_mut()),
        );
    {
        let mut i: i32 = 0;
        while i < count(changes) {
            {
                let item: *mut Json = at(changes, i);
                if (*(*item).key.offset(0isize) as i32) != 95 {
                    assign_property(app().prefs.get(), (*item).key, copy(item));
                }
            }
            i += 1;
        }
    }
    if !get(changes, c"_buttonSize".as_ptr().cast_mut()).is_null() {
        setnum(
            app().prefs.get(),
            c"toolbarButtonSize".as_ptr().cast_mut(),
            atoi(text(changes, c"_buttonSize".as_ptr().cast_mut())) as f64,
        );
    }
    if (mode as i32)
        != (is(
            app().prefs.get(),
            c"toolbarMode".as_ptr().cast_mut(),
            c"dropdown".as_ptr().cast_mut(),
        ) as i32)
    {
        let layout: *mut Json =
            dock_layout(get(app().prefs.get(), c"sideWindows".as_ptr().cast_mut()));
        dock_show(layout, P_PALETTE, mode);
        put(
            app().prefs.get(),
            c"sideWindows".as_ptr().cast_mut(),
            layout,
        );
    }
    if theme {
        theme_update();
        theme_apply(h);
    }
    display_preferences();
    app().rebuild.set(true);
    arrange_windows();
    update_ui();
    redraw();
}

unsafe fn reset_preferences() {
    reset_dialog_memory();
    let favorites: *mut Json = copy(property(
        app().prefs.get(),
        c"libraryBrowser.favorites".as_ptr().cast_mut(),
    ));
    {
        let mut i: i32 = count(app().prefs.get()) - 1;
        while i >= 0 {
            {
                let key: *mut i8 = (*at(app().prefs.get(), i)).key;
                if !(strcmp(key, c"recentFiles".as_ptr().cast_mut()) == 0)
                    && !(strcmp(key, c"mainWindow".as_ptr().cast_mut()) == 0)
                    && !(strcmp(key, c"estimatingMasterList".as_ptr().cast_mut()) == 0)
                {
                    remove_at(app().prefs.get(), i);
                }
            }
            i -= 1;
        }
    }
    if !favorites.is_null() {
        assign_property(
            app().prefs.get(),
            c"libraryBrowser.favorites".as_ptr().cast_mut(),
            favorites,
        );
    }
    setstr(
        app().prefs.get(),
        c"newPlanUnits".as_ptr().cast_mut(),
        c"imperial".as_ptr().cast_mut(),
    );
    sync_plan_display();
    dock_init();
}

unsafe fn preferences() {
    if IN_PREFERENCES.get() {
        return;
    }
    let sizes: *mut Json = toolbar_sizes();
    let imperial: *mut Json = node(ARRAY);
    let metric: *mut Json = node(ARRAY);
    let mut templates: [*mut Json; 2] = [
        get(scene_library().data, c"templates".as_ptr().cast_mut()),
        get(app().templates.get(), c"items".as_ptr().cast_mut()),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut Json; 2]>() / size_of::<*mut Json>()) as i32)) {
            {
                let mut j: i32 = 0;
                'cycle2: while (j < count(templates[i as usize])) {
                    {
                        let entry: *mut Json = at(templates[i as usize], j);
                        let p: *mut Json = get(entry, c"plan".as_ptr().cast_mut());
                        if p.is_null()
                            || (flag(entry, c"defaultsOnly".as_ptr().cast_mut()) as i32) != 0
                        {
                            {
                                j += 1;
                                continue 'cycle2;
                            }
                        }
                        let list: *mut Json = if (metric_plan(p) as i32) != 0 {
                            metric
                        } else {
                            imperial
                        };
                        setstr(
                            list_row(
                                list,
                                text(entry, c"name".as_ptr().cast_mut()),
                                null_mut::<i8>(),
                            ),
                            c"id".as_ptr().cast_mut(),
                            id(entry),
                        );
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    let mut f: [Setting; 89] = [
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"contextMenus".as_ptr().cast_mut(),
            label: wide_ptr!("Contextual menus"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"show=Show Contextual Menus|twice=Click Twice to Display|off=Do Not Show"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"wallFill".as_ptr().cast_mut(),
            label: wide_ptr!("Wall fill in plan"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=Layer lines only|solid=Solid fill"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"monochrome".as_ptr().cast_mut(),
            label: wide_ptr!("Grayscale plan"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"showLineWeights".as_ptr().cast_mut(),
            label: wide_ptr!("Show line weights"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"showToolbars".as_ptr().cast_mut(),
            label: wide_ptr!("Show toolbars"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"menuShowIcons".as_ptr().cast_mut(),
            label: wide_ptr!("Show icons in menus"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"showStatusBar".as_ptr().cast_mut(),
            label: wide_ptr!("Show status bar"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Appearance"),
            path: c"showSidebar".as_ptr().cast_mut(),
            label: wide_ptr!("Show side windows"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Toolbars"),
            path: c"toolbarMode".as_ptr().cast_mut(),
            label: wide_ptr!("Child tools"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"palette=Child Tool Palette|dropdown=Drop Down"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Toolbars"),
            path: c"_buttonSize".as_ptr().cast_mut(),
            label: wide_ptr!("Toolbar button size"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: sizes,
        },
        Setting {
            page: wide_ptr!("Dimensions"),
            path: c"temporaryDimensions".as_ptr().cast_mut(),
            label: wide_ptr!("Show temporary dimensions"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dimensions"),
            path: c"dimSeparationSnaps".as_ptr().cast_mut(),
            label: wide_ptr!("Dimension line separation snaps"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"interfaceTheme".as_ptr().cast_mut(),
            label: wide_ptr!("Interface theme"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"system=Use System|light=Force Light|dark=Force Dark"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"_darkDrawing".as_ptr().cast_mut(),
            label: wide_ptr!("Plan background"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Use dark plan colors".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"_resetDrawing".as_ptr().cast_mut(),
            label: wide_ptr!("Drawing colors"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Reset view colors".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.planBackground".as_ptr().cast_mut(),
            label: wide_ptr!("Plan background"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ffffff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.selectionLine".as_ptr().cast_mut(),
            label: wide_ptr!("Selection line"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#0a64ff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.selectionLineOpacity".as_ptr().cast_mut(),
            label: wide_ptr!("Selection line opacity (%)"),
            type_: INTEGER,
            initial: 100.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.selectionFill".as_ptr().cast_mut(),
            label: wide_ptr!("Selection fill"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#0a64ff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.selectionFillOpacity".as_ptr().cast_mut(),
            label: wide_ptr!("Selection fill opacity (%)"),
            type_: INTEGER,
            initial: 12.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.handleFill".as_ptr().cast_mut(),
            label: wide_ptr!("Handle fill"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ffffff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.secondaryHandleFill".as_ptr().cast_mut(),
            label: wide_ptr!("Secondary handle"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#00b050".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.selectedEdgeHandleFill".as_ptr().cast_mut(),
            label: wide_ptr!("Selected edge handle"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ff8c00".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.referenceGrid".as_ptr().cast_mut(),
            label: wide_ptr!("Reference grid"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#e6e6e6".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.referenceGridMajor".as_ptr().cast_mut(),
            label: wide_ptr!("Major grid"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#d0d0d0".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.reference".as_ptr().cast_mut(),
            label: wide_ptr!("Reference display"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#e05050".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.snap".as_ptr().cast_mut(),
            label: wide_ptr!("Snap indicators"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#ff00ff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.extension".as_ptr().cast_mut(),
            label: wide_ptr!("Extension lines"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#1e78ff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Colors"),
            path: c"viewColors.crosshair".as_ptr().cast_mut(),
            label: wide_ptr!("Crosshairs"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#3c78ff".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dialogs/Side Windows"),
            path: c"dialogMemory".as_ptr().cast_mut(),
            label: wide_ptr!("Remember size and position"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"always=Always|session=Per Session|never=Never"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dialogs/Side Windows"),
            path: c"dialogLastPanel".as_ptr().cast_mut(),
            label: wide_ptr!("Reopen last panel visited"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Dialogs/Side Windows"),
            path: c"dialogPreview".as_ptr().cast_mut(),
            label: wide_ptr!("Dialog previews"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"standard=Standard|vector=Vector View".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Library Browser"),
            path: c"doorWindowLibrary.sumSimilar".as_ptr().cast_mut(),
            label: wide_ptr!("Group matching doors and windows"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("New Plans"),
            path: c"newPlanUnits".as_ptr().cast_mut(),
            label: wide_ptr!("New plan units"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"imperial=U.S. units|metric=Metric".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("New Plans"),
            path: c"defaultTemplate".as_ptr().cast_mut(),
            label: wide_ptr!("U.S. template"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: imperial,
        },
        Setting {
            page: wide_ptr!("New Plans"),
            path: c"defaultMetricTemplate".as_ptr().cast_mut(),
            label: wide_ptr!("Metric template"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: metric,
        },
        Setting {
            page: wide_ptr!("New Plans"),
            path: c"templates.useMyDefaults".as_ptr().cast_mut(),
            label: wide_ptr!("Apply My Defaults"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("New Plans"),
            path: c"_browseUS".as_ptr().cast_mut(),
            label: wide_ptr!("U.S. template file"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Browse...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("New Plans"),
            path: c"_browseMetric".as_ptr().cast_mut(),
            label: wide_ptr!("Metric template file"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Browse...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("My Defaults"),
            path: c"_savedDefaults".as_ptr().cast_mut(),
            label: wide_ptr!("Saved defaults"),
            type_: READ_FIELD,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("My Defaults"),
            path: c"_importMine".as_ptr().cast_mut(),
            label: wide_ptr!("Import My Defaults"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Import...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("My Defaults"),
            path: c"_exportMine".as_ptr().cast_mut(),
            label: wide_ptr!("Export My Defaults"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Export...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("My Defaults"),
            path: c"_forgetMine".as_ptr().cast_mut(),
            label: wide_ptr!("Forget My Defaults"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Forget...".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"startup".as_ptr().cast_mut(),
            label: wide_ptr!("When the program starts"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"new=Open New Plan|last=Open Last Plan".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"undoEnabled".as_ptr().cast_mut(),
            label: wide_ptr!("Enable Undo"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"maxUndos".as_ptr().cast_mut(),
            label: wide_ptr!("Maximum Undos"),
            type_: INTEGER,
            initial: 50.0f64,
            min: 1.0f64,
            max: 100.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"_historyNote".as_ptr().cast_mut(),
            label: wide_ptr!("Undo history"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Turning Undo off clears all saved steps."
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"autosave".as_ptr().cast_mut(),
            label: wide_ptr!("Save recovery copy"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"recoveryMinutes".as_ptr().cast_mut(),
            label: wide_ptr!("Auto Save every (minutes)"),
            type_: INTEGER,
            initial: 10.0f64,
            min: 1.0f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"autoArchive".as_ptr().cast_mut(),
            label: wide_ptr!("Auto Archive Files"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"previous=Previous Save|daily=Daily|hourly=Hourly|off=Off"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"autoArchiveWarning".as_ptr().cast_mut(),
            label: wide_ptr!("Auto Archive Warning"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"autoArchiveMax".as_ptr().cast_mut(),
            label: wide_ptr!("Dated backups per plan"),
            type_: INTEGER,
            initial: 30.0f64,
            min: 1.0f64,
            max: 999.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"_saveLimit".as_ptr().cast_mut(),
            label: wide_ptr!("Shared archive limit"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"512 files or 512 MB".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("File Management"),
            path: c"_recoveryLimit".as_ptr().cast_mut(),
            label: wide_ptr!("Recovery limit"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"30 plans or 256 MB".as_ptr().cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"showGrid".as_ptr().cast_mut(),
            label: wide_ptr!("Show grid"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"displayGrid".as_ptr().cast_mut(),
            label: wide_ptr!("Drawing grid size"),
            type_: POSITIVE,
            initial: if units(plan()) >= MM {
                (1000.0f64 / 25.4f64)
            } else {
                48.0f64
            },
            min: 0.01f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"axesFixed".as_ptr().cast_mut(),
            label: wide_ptr!("Fixed axes"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"axesFloating".as_ptr().cast_mut(),
            label: wide_ptr!("Floating axes"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"axesOrigin".as_ptr().cast_mut(),
            label: wide_ptr!("Origin"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"showBelow".as_ptr().cast_mut(),
            label: wide_ptr!("Show reference floor"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Coordinate System"),
            path: c"showAbove".as_ptr().cast_mut(),
            label: wide_ptr!("Also show floor above in plan"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Edit"),
            path: c"crosshairs".as_ptr().cast_mut(),
            label: wide_ptr!("Crosshairs"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Edit"),
            path: c"hotkeyPreset".as_ptr().cast_mut(),
            label: wide_ptr!("Keyboard shortcuts"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"default=Default|classic=Classic Open Architect keys"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Edit"),
            path: c"crosshairSize".as_ptr().cast_mut(),
            label: wide_ptr!("Crosshair size (%)"),
            type_: INTEGER,
            initial: 100.0f64,
            min: 1.0f64,
            max: 100.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Edit"),
            path: c"handleSize".as_ptr().cast_mut(),
            label: wide_ptr!("Edit handle size"),
            type_: INTEGER,
            initial: 4.0f64,
            min: 1.0f64,
            max: 12.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Edit"),
            path: c"startEndIndicators".as_ptr().cast_mut(),
            label: wide_ptr!("Start and end indicators"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Edit"),
            path: c"marquee".as_ptr().cast_mut(),
            label: wide_ptr!("Marquee select"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options:
                c"contained=Select Contained|intersected=Select Intersected|center=Select Center"
                    .as_ptr()
                    .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"gridSnaps".as_ptr().cast_mut(),
            label: wide_ptr!("Grid snaps"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"grid".as_ptr().cast_mut(),
            label: wide_ptr!("Snap grid size"),
            type_: POSITIVE,
            initial: if units(plan()) >= MM {
                (10.0f64 / 25.4f64)
            } else {
                1.0f64
            },
            min: 0.001f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"angleSnaps".as_ptr().cast_mut(),
            label: wide_ptr!("Angle snaps"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"angleStep".as_ptr().cast_mut(),
            label: wide_ptr!("Angle increment (degrees)"),
            type_: ANGLE_VALUE,
            initial: 15.0f64,
            min: 0.01f64,
            max: 180.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"objectSnaps".as_ptr().cast_mut(),
            label: wide_ptr!("Object snaps"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"stopWhenConnected".as_ptr().cast_mut(),
            label: wide_ptr!("Stop when connected"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"snapRadius".as_ptr().cast_mut(),
            label: wide_ptr!("Snap distance (pixels)"),
            type_: INTEGER,
            initial: 12.0f64,
            min: 1.0f64,
            max: 80.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Snap Properties"),
            path: c"scrollDistance".as_ptr().cast_mut(),
            label: wide_ptr!("Arrow-key pan distance"),
            type_: POSITIVE,
            initial: if units(plan()) >= MM {
                (300.0f64 / 25.4f64)
            } else {
                12.0f64
            },
            min: 0.001f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"ends".as_ptr().cast_mut(),
            label: wide_ptr!("Endpoints"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"midpoints".as_ptr().cast_mut(),
            label: wide_ptr!("Midpoints"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"nearest".as_ptr().cast_mut(),
            label: wide_ptr!("Nearest on line"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"intersections".as_ptr().cast_mut(),
            label: wide_ptr!("Intersections"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"centers".as_ptr().cast_mut(),
            label: wide_ptr!("Centers"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"perpendicular".as_ptr().cast_mut(),
            label: wide_ptr!("Perpendicular"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"quadrants".as_ptr().cast_mut(),
            label: wide_ptr!("Circle quadrants"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Object snaps"),
            path: c"showSnap".as_ptr().cast_mut(),
            label: wide_ptr!("Show snap marker"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Render"),
            path: c"lighting.autoOn".as_ptr().cast_mut(),
            label: wide_ptr!("Interior lights in walk and night views"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Render"),
            path: c"lighting.brightness".as_ptr().cast_mut(),
            label: wide_ptr!("Brightness multiplier"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 10.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Render"),
            path: c"lighting.maxLights".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic light limit"),
            type_: INTEGER,
            initial: 12.0f64,
            min: 0.0f64,
            max: 64.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset Options"),
            path: c"_resetDialogs".as_ptr().cast_mut(),
            label: wide_ptr!("Reset dialog positions"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset Options"),
            path: c"_resetPrefs".as_ptr().cast_mut(),
            label: wide_ptr!("Reset preferences"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Reset Options"),
            path: c"_resetHint".as_ptr().cast_mut(),
            label: wide_ptr!("Kept after reset"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Recent files, favorites, master prices, templates and catalogs"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
    ];
    let autosave: bool = option(app().prefs.get(), c"autosave".as_ptr().cast_mut(), true);
    let before: *mut Json = app().prefs.get();
    app().prefs.set(copy(before));
    let mut pixels: [i8; 24] = [0; 24];
    snprintf(
        &raw mut pixels as *mut i8,
        size_of::<[i8; 24]>(),
        c"%.0f".as_ptr().cast_mut(),
        clamp(
            number(before, c"toolbarButtonSize".as_ptr().cast_mut(), 20.0f64),
            16.0f64,
            40.0f64,
        ),
    );
    setstr(
        app().prefs.get(),
        c"_buttonSize".as_ptr().cast_mut(),
        &raw mut pixels as *mut i8,
    );
    let mut draft: PreferenceDraft = PreferenceDraft {
        templates: [imperial, metric],
        ..Default::default()
    };
    let mut ui: Inspector = Inspector { title: wide_ptr!("Preferences"), target:  app().prefs.get(), fields:   &raw mut f  as *mut Setting , count: ((size_of::<[Setting; 89]>() / size_of::<Setting>()) as i32), help: wide_ptr!("Preferences apply to the program across plans. You can preview changes such as the interface colors and toolbar layout while this dialog is open."), ..Default::default() };
    ui.on_edit = Some(preview_preferences);
    ui.context = &raw mut draft as *mut c_void;
    template_preferences_begin();
    let accepted = scoped_value(&IN_PREFERENCES, true, || {
        let mut accepted: bool = inspect_settings(&raw mut ui);
        if !template_preferences_end(accepted) {
            accepted = false;
            notice(wide_ptr!(
                "The template library could not be saved. Preferences were left unchanged."
            ));
        }
        if !accepted {
            drop(app().prefs.get());
            app().prefs.set(before);
        } else {
            drop(before);
            if flag(app().prefs.get(), c"_resetDialogs".as_ptr().cast_mut()) {
                reset_dialog_memory();
            }
            if   (flag( app().prefs.get(), c"_resetPrefs".as_ptr().cast_mut()) as i32) != 0  &&  native_prompt( app().main.get(), wide_ptr!("Reset the application preferences? Recent plans, favorites, templates, catalogs and master prices will be kept."), wide_ptr!("Preferences"),  ((32 | 4) | 256) as u32 ) == 6   {
reset_preferences();
}
            unset(app().prefs.get(), c"_savedDefaults".as_ptr().cast_mut());
            unset(app().prefs.get(), c"_buttonSize".as_ptr().cast_mut());
            unset(app().prefs.get(), c"_colorPreset".as_ptr().cast_mut());
            unset(app().prefs.get(), c"_resetDialogs".as_ptr().cast_mut());
            unset(app().prefs.get(), c"_resetPrefs".as_ptr().cast_mut());
            if (autosave as i32) != 0
                && !option(app().prefs.get(), c"autosave".as_ptr().cast_mut(), true)
            {
                recovery_close(true);
            }
        }
        accepted
    });
    preferences_apply();
    theme_update();
    browser_refresh(P_HISTORY, true);
    view_refresh();
    app().rebuild.set(true);
    if (accepted as i32) != 0 && !preferences_save() {
        notice(wide_ptr!(
            "Preferences are in use for this session. Windows could not save them."
        ));
    }
    arrange_windows();
    update_ui();
    redraw();
    drop(sizes);
    drop(imperial);
    drop(metric);
}

const units_options: &[i8; 71] = &[
    102i8, 116, 45, 105, 110, 61, 70, 101, 101, 116, 32, 97, 110, 100, 32, 105, 110, 99, 104, 101,
    115, 124, 105, 110, 61, 73, 110, 99, 104, 101, 115, 124, 109, 109, 61, 77, 105, 108, 108, 105,
    109, 101, 116, 101, 114, 115, 124, 99, 109, 61, 67, 101, 110, 116, 105, 109, 101, 116, 101,
    114, 115, 124, 109, 61, 77, 101, 116, 101, 114, 115, 0,
];
const ELECTRICAL_SLOTS: i32 = 16;
#[repr(C)]
#[derive(Copy, Clone)]
struct DeviceChoices {
    pub paths: [[i8; 96]; 16],
    pub labels: [[u16; 128]; 16],
    pub lists: [*mut Json; 16],
    pub working: *mut Json,
}
impl Default for DeviceChoices {
    fn default() -> Self {
        Self {
            paths: [[0; 96]; 16],
            labels: [[0; 128]; 16],
            lists: [null_mut(); 16],
            working: null_mut(),
        }
    }
}

unsafe fn device_fields(out: *mut Setting, choices: *mut DeviceChoices, cfg: *mut Json) -> i32 {
    let slots: *mut Json = property(
        scene_library().data,
        c"electrical.slots".as_ptr().cast_mut(),
    );
    let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
    let mut n: i32 = 0;
    (*choices).working = if !cfg.is_null() {
        copy(cfg)
    } else {
        copy(property(
            scene_library().data,
            c"electrical.defaults".as_ptr().cast_mut(),
        ))
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(slots) {
            {
                if i >= ELECTRICAL_SLOTS {
                    break 'cycle1;
                }
                let slot: *mut i8 = str(at(at(slots, i), 0));
                let name: *mut i8 = str(at(at(slots, i), 1));
                let list: *mut Json = {
                    let value = node(ARRAY);
                    (*choices).lists[i as usize] = value;
                    value
                };
                {
                    let mut j: i32 = 0;
                    while j < count(items) {
                        {
                            let it: *mut Json = at(items, j);
                            if device_fits_slot(it, slot) {
                                setstr(
                                    list_row(
                                        list,
                                        text(it, c"name".as_ptr().cast_mut()),
                                        text(it, c"category".as_ptr().cast_mut()),
                                    ),
                                    c"id".as_ptr().cast_mut(),
                                    id(it),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                snprintf(
                    (&raw mut (*choices).paths as *mut [i8; 96]).offset(i as isize) as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"electrical.library.%s".as_ptr().cast_mut(),
                    slot,
                );
                wide(
                    (&raw mut (*choices).labels as *mut [u16; 128]).offset(i as isize) as *mut u16,
                    ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
                    name,
                );
                (*out.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = Setting {
                    page: if strncmp(slot, c"light".as_ptr().cast_mut(), 5usize) == 0 {
                        wide_ptr!("Light fixtures")
                    } else {
                        wide_ptr!("Outlets and switches")
                    },
                    path: (&raw mut (*choices).paths as *mut [i8; 96]).offset(i as isize)
                        as *mut i8,
                    label: (&raw mut (*choices).labels as *mut [u16; 128]).offset(i as isize)
                        as *mut u16,
                    type_: CHOICE,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: 0.0f64,
                    options: null_mut::<i8>(),
                    items: list,
                };
            }
            i += 1;
        }
    }
    (*out.offset({
        let old = n;
        n += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Light fixtures"),
        path: c"_resetElectrical".as_ptr().cast_mut(),
        label: wide_ptr!("Reset all device defaults"),
        type_: CHECK_BOX,
        ..Default::default()
    };
    return n;
}

unsafe fn free_device_choices(choices: *mut DeviceChoices) {
    drop((*choices).working);
    {
        let mut i: i32 = 0;
        while i < ELECTRICAL_SLOTS {
            drop((*choices).lists[i as usize]);
            i += 1;
        }
    }
}

fn editable_device(it: PlanRef<'_>) -> bool {
    return (it.field(c"electrical").is(c"kind", c"switch") as i32) != 0
        || it.field(c"lights").count() > 0;
}

unsafe fn edit_device_default(owner: *mut c_void, cfg: *mut Json, slot: *mut i8) {
    let it: *mut Json = get(
        get(scene_library().data, c"items".as_ptr().cast_mut()),
        text(get(cfg, c"library".as_ptr().cast_mut()), slot),
    );
    if !device_fits_slot(it, slot) || !editable_device(PlanRef::from_raw(it)) {
        return;
    }
    let draft: *mut Json = node(OBJECT);
    setstr(draft, c"catalogId".as_ptr().cast_mut(), id(it));
    let mut dims: [*mut i8; 4] = [
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            setnum(draft, dims[i as usize], num(it, dims[i as usize]));
            i += 1;
        }
    }
    let props: *mut Json = ensure(draft, c"props".as_ptr().cast_mut(), OBJECT);
    merge_fields(props, get(it, c"defaultProps".as_ptr().cast_mut()));
    merge_fields(
        props,
        get(get(cfg, c"libraryProps".as_ptr().cast_mut()), slot),
    );
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Default device"),
            path: c"_item".as_ptr().cast_mut(),
            label: wide_ptr!("Library object"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(it, c"name".as_ptr().cast_mut()),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Default device"),
            path: c"autoType".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic switch type"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Electrical Device Defaults"),
        target: props,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
        owner: owner,
        ..Default::default()
    };
    let sw: bool = is(
        get(it, c"electrical".as_ptr().cast_mut()),
        c"kind".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
    );
    if (if (sw as i32) != 0 {
        (inspect_settings(&raw mut ui) as i32)
    } else {
        (light_device_defaults(owner, draft) as i32)
    }) != 0
    {
        select_device_default(cfg, slot, it, props);
    }
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct DeviceTable {
    pub h: *mut c_void,
    pub grid: *mut c_void,
    pub cfg: *mut Json,
    pub selected: *mut Json,
    pub slot: *mut i8,
    pub rows: *mut *mut Json,
    pub n: i32,
    pub busy: bool,
    pub preview: SpecPreview,
    pub layout: DialogLayout,
}
unsafe fn device_columns(d: *mut DeviceTable) {
    let names: [&[u16]; 2] = [
        if !(*d).slot.is_null() {
            wide_str!("Category")
        } else {
            wide_str!("Tool")
        },
        wide_str!("Library object"),
    ];
    let weights: [i32; 2] = [4, 6];
    list_columns((*d).grid, names, weights);
}

unsafe fn slot_item(d: *mut DeviceTable, i: i32) -> *mut Json {
    if i < 0 || i >= (*d).n {
        return null_mut::<Json>();
    }
    return if !(*d).slot.is_null() {
        (*(*d).rows.offset(i as isize))
    } else {
        get(
            get(scene_library().data, c"items".as_ptr().cast_mut()),
            text(
                get((*d).cfg, c"library".as_ptr().cast_mut()),
                str(at(*(*d).rows.offset(i as isize), 0)),
            ),
        )
    };
}

unsafe fn device_selection(d: *mut DeviceTable) {
    let i: i32 = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let it: *mut Json = {
        let value = slot_item(d, i);
        (*d).selected = value;
        value
    };
    EnableWindow(GetDlgItem((*d).h, 12), (i >= 0) as i32);
    EnableWindow(
        GetDlgItem((*d).h, 13),
        editable_device(PlanRef::from_raw(it)) as i32,
    );
    EnableWindow(GetDlgItem((*d).h, 14), (i >= 0) as i32);
    EnableWindow(
        GetDlgItem((*d).h, 1),
        (((*d).slot.is_null() || it != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    preview_dispose(&raw mut (*d).preview);
    let mut name: [u16; 256] = [
        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut info: [u16; 512] = [
        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ];
    if !it.is_null() {
        write_wide(&mut name, PlanRef::from_raw(it).text(c"name"));
        write_wide(
            &mut info,
            PlanRef::from_raw(get(it, c"electrical".as_ptr().cast_mut())).text(c"description"),
        );
        preview_asset(&raw mut (*d).preview, it, LIB_OBJECT);
    } else if (*d).n == 0 {
        wcscpy(
            &raw mut info as *mut u16,
            wide_ptr!("No compatible objects match. Try another search."),
        );
    }
    SetDlgItemTextW((*d).h, 16, &raw mut name as *mut u16);
    SetDlgItemTextW((*d).h, 17, &raw mut info as *mut u16);
    InvalidateRect(GetDlgItem((*d).h, 15), null_mut::<tagRECT>(), 0);
}

unsafe fn device_fill(d: *mut DeviceTable, mut focus: i32) {
    let grid: *mut c_void = (*d).grid;
    (*d).busy = true;
    (*d).n = 0;
    SendMessageW(grid, 11u32, 0u64, 0i64);
    (SendMessageW(grid, (4096 + 9) as u32, 0u64, 0i64) as i32);
    if !(*d).slot.is_null() {
        let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
        let mut query: [u16; 256] = [0; 256];
        GetDlgItemTextW(
            (*d).h,
            11,
            &raw mut query as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(items) {
                {
                    let it: *mut Json = at(items, i);
                    if !device_fits_slot(it, (*d).slot) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut path: [i8; 1024] = [0; 1024];
                    if (*(&raw mut query as *mut u16)) == 0
                        || ((library_path(it, LIB_OBJECT, &raw mut path as *mut i8) as i32) != 0
                            && (library_match(
                                it,
                                LIB_OBJECT,
                                &raw mut path as *mut i8,
                                &raw mut query as *mut u16,
                            ) as i32)
                                != 0)
                    {
                        (*(*d).rows.offset({
                            let old = (*d).n;
                            (*d).n += 1;
                            old
                        } as isize)) = it;
                    }
                }
                i += 1;
            }
        }
        if (*d).n > 1 {
            // SAFETY: the picker owns n initialized pointers until the next refresh.
            let items = std::slice::from_raw_parts_mut((*d).rows, (*d).n as usize);
            crt_sort(items, |&x, &y| {
                let (a, b) = (PlanRef::from_raw(x), PlanRef::from_raw(y));
                compare_names(a.text(c"category"), b.text(c"category"))
                    .then_with(|| compare_names(a.text(c"name"), b.text(c"name")))
            });
        }
    } else {
        let slots: *mut Json = property(
            scene_library().data,
            c"electrical.slots".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            while i < count(slots) {
                (*(*d).rows.offset({
                    let old = (*d).n;
                    (*d).n += 1;
                    old
                } as isize)) = at(slots, i);
                i += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let it: *mut Json = slot_item(d, i);
                let mut group: [u16; 256] = [0; 256];
                let mut name: [u16; 256] = [0; 256];
                wide_source(
                    &mut group,
                    if !(*d).slot.is_null() {
                        text(it, c"category".as_ptr().cast_mut())
                    } else {
                        str(at(*(*d).rows.offset(i as isize), 1))
                    },
                );
                wide_source(
                    &mut name,
                    if !it.is_null() {
                        text(it, c"name".as_ptr().cast_mut())
                    } else {
                        c"Unavailable".as_ptr().cast_mut()
                    },
                );
                let cells: [&[u16]; 2] = [&group, &name];
                insert_report_row(grid, cells);
                if !(*d).slot.is_null() && (*d).selected == it {
                    focus = i;
                }
            }
            i += 1;
        }
    }
    if (*d).n != 0 {
        if focus < 0 || focus >= (*d).n {
            focus = 0;
        }
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                grid,
                (4096 + 43) as u32,
                focus as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(grid, (4096 + 67) as u32, 0u64, focus as i64) as i32);
        (SendMessageW(
            grid,
            (4096 + 19) as u32,
            focus as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    SendMessageW(grid, 11u32, 1u64, 0i64);
    InvalidateRect(grid, null_mut::<tagRECT>(), 1);
    (*d).busy = false;
    device_selection(d);
}

unsafe fn device_action(d: *mut DeviceTable, cmd: i32, i: i32) {
    if i < 0 || i >= (*d).n {
        return;
    }
    if !(*d).slot.is_null() {
        if cmd == 12 && !(*d).selected.is_null() {
            EndDialog((*d).h, 1i64);
        }
        return;
    }
    let key: *mut i8 = str(at(*(*d).rows.offset(i as isize), 0));
    if cmd == 12 {
        choose_device((*d).h, (*d).cfg, key);
    } else if cmd == 13 {
        edit_device_default((*d).h, (*d).cfg, key);
    } else if cmd == 14 {
        let defaults: *mut Json = property(
            scene_library().data,
            c"electrical.defaults.library".as_ptr().cast_mut(),
        );
        setstr(
            ensure((*d).cfg, c"library".as_ptr().cast_mut(), OBJECT),
            key,
            text(defaults, key),
        );
        unset(get((*d).cfg, c"libraryProps".as_ptr().cast_mut()), key);
    } else {
        return;
    }
    device_fill(d, i);
    SetFocus((*d).grid);
}

unsafe extern "C" fn device_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut DeviceTable = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut DeviceTable);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 11] = [
            DialogAnchor {
                id: 10,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: 11,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 12,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 14,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 15,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 16,
                flags: MOVE_X,
            },
            DialogAnchor {
                id: 17,
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 18,
                flags: GROW_X,
            },
            DialogAnchor {
                id: 1,
                flags: MOVE_X | MOVE_Y,
            },
            DialogAnchor {
                id: 2,
                flags: MOVE_X | MOVE_Y,
            },
        ];
        d = lp as *mut DeviceTable;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).h = h;
        (*d).grid = GetDlgItem(h, 10);
        (*d).layout = dialog_layout(h, &anchors);
        if !(*d).slot.is_null() {
            SetWindowTextW(h, wide_ptr!("Choose a Library Object"));
            {
                let mut i: i32 = 12;
                while i <= 14 {
                    ShowWindow(GetDlgItem(h, i), 0);
                    i += 1;
                }
            }
            ShowWindow(GetDlgItem(h, 18), 0);
            SendDlgItemMessageW(h, 11, 197u32, 255u64, 0i64);
            SendDlgItemMessageW(
                h,
                11,
                (5376 + 1) as u32,
                1u64,
                wide_ptr!("Search compatible library objects") as i64,
            );
        } else {
            ShowWindow(GetDlgItem(h, 11), 0);
        }
        (SendMessageW(
            (*d).grid,
            (4096 + 54) as u32,
            0u64,
            (((1 | 32) | 65536) | 16384) as i64,
        ) as u32);
        device_columns(d);
        device_fill(d, 0);
        SetFocus(if !(*d).slot.is_null() {
            GetDlgItem(h, 11)
        } else {
            (*d).grid
        });
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            device_columns(d);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 15u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        if (*d).preview.plan.is_null()
            || !preview_paint(&raw mut (*d).preview, (*di).hDC, (*di).rcItem)
        {
            FillRect((*di).hDC, &raw mut (*di).rcItem, GetSysColorBrush(5));
        }
        return 1i64;
    }
    if (*d).busy {
        return 0i64;
    }
    if msg == 78u32 && wp == 10u64 {
        let note: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*note).code == (-101i32 as u32) {
            let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            if (((*lv).uNewState ^ (*lv).uOldState) & 2u32) != 0 {
                device_selection(d);
            }
        }
        if (*note).code == (-3i32 as u32) {
            device_action(d, 12, (*(lp as *mut tagNMITEMACTIVATE)).iItem);
        }
        if (*note).code == (-155i32 as u32) {
            let key: u16 = (*(lp as *mut tagLVKEYDOWN)).wVKey;
            if (key as i32) == 113 {
                device_action(
                    d,
                    13,
                    (SendMessageW(
                        (*d).grid,
                        (4096 + 12) as u32,
                        -1i32 as u64,
                        (((((((2u64 & 65535u64) as u16) as u32)
                            | ((((0u64 & 65535u64) as u16) as u32) << 16))
                            as i32) as u32) as i64),
                    ) as i32),
                );
            }
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 2 {
        EndDialog(h, 0i64);
    } else if cmd == 1 {
        if (*d).slot.is_null() || !(*d).selected.is_null() {
            EndDialog(h, 1i64);
        }
    } else if cmd == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 768 && !(*d).slot.is_null()
    {
        device_fill(d, 0);
    } else if cmd >= 12 && cmd <= 14 {
        device_action(
            d,
            cmd,
            (SendMessageW(
                (*d).grid,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32),
        );
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn choose_device(owner: *mut c_void, cfg: *mut Json, slot: *mut i8) -> bool {
    let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
    let mut d: DeviceTable = DeviceTable {
        cfg: cfg,
        slot: slot,
        ..Default::default()
    };
    if !slot.is_null() {
        d.selected = get(items, text(get(cfg, c"library".as_ptr().cast_mut()), slot));
    }
    let n: i32 = count(if !slot.is_null() {
        items
    } else {
        property(
            scene_library().data,
            c"electrical.slots".as_ptr().cast_mut(),
        )
    });
    d.rows = (resize(
        null_mut::<c_void>(),
        (((n + 1) as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    let ok: bool = native_dialog(
        app().instance.get(),
        (230u16 as u64) as *mut u16,
        owner,
        device_dialog,
        &raw mut d as i64,
    ) == 1i64;
    if (ok as i32) != 0 && !slot.is_null() && !d.selected.is_null() {
        select_device_default(cfg, slot, d.selected, null_mut::<Json>());
    }
    preview_dispose(&raw mut d.preview);
    free(d.rows as *mut c_void);
    return ok;
}

unsafe fn device_table_edit(h: *mut c_void, changes: *mut Json, d: *mut DeviceChoices) {
    if !flag(changes, c"_devices".as_ptr().cast_mut()) {
        return;
    }
    let trial: *mut Json = copy((*d).working);
    let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
    let slots: *mut Json = property(
        scene_library().data,
        c"electrical.slots".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(slots) {
            {
                if i >= ELECTRICAL_SLOTS {
                    break 'cycle1;
                }
                let value: *mut Json = get(
                    changes,
                    (&raw mut (*d).paths as *mut [i8; 96]).offset(i as isize) as *mut i8,
                );
                if !value.is_null() {
                    select_device_default(
                        trial,
                        str(at(at(slots, i), 0)),
                        get(items, str(value)),
                        null_mut::<Json>(),
                    );
                }
            }
            i += 1;
        }
    }
    if !choose_device(h, trial, null_mut::<i8>()) {
        drop(trial);
        return;
    }
    drop((*d).working);
    (*d).working = trial;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(slots) {
            {
                if i >= ELECTRICAL_SLOTS {
                    break 'cycle2;
                }
                let key: *mut i8 = str(at(at(slots, i), 0));
                let choice: *mut i8 = text(get(trial, c"library".as_ptr().cast_mut()), key);
                if (*choice) != 0 {
                    setstr(
                        changes,
                        (&raw mut (*d).paths as *mut [i8; 96]).offset(i as isize) as *mut i8,
                        choice,
                    );
                }
            }
            i += 1;
        }
    }
    setbool(changes, c"_resetElectrical".as_ptr().cast_mut(), false);
}

unsafe fn save_device_choices(s: *mut Json, choices: *mut DeviceChoices) {
    let cfg: *mut Json = get(s, c"electrical".as_ptr().cast_mut());
    if flag(s, c"_resetElectrical".as_ptr().cast_mut()) {
        let defaults: *mut Json = property(
            scene_library().data,
            c"electrical.defaults".as_ptr().cast_mut(),
        );
        let mut names: [*mut i8; 9] = [
            c"useDefaultHeights".as_ptr().cast_mut(),
            c"outletHeight".as_ptr().cast_mut(),
            c"switchHeight".as_ptr().cast_mut(),
            c"aboveCabinet".as_ptr().cast_mut(),
            c"cabinetSide".as_ptr().cast_mut(),
            c"garageHeight".as_ptr().cast_mut(),
            c"autoSwitches".as_ptr().cast_mut(),
            c"library".as_ptr().cast_mut(),
            c"libraryProps".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
                put(
                    cfg,
                    names[i as usize],
                    copy(get(defaults, names[i as usize])),
                );
                i += 1;
            }
        }
    } else {
        let lib: *mut Json = get(cfg, c"library".as_ptr().cast_mut());
        let props: *mut Json = get((*choices).working, c"libraryProps".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(lib) {
                {
                    let slot: *mut i8 = (*at(lib, i)).key;
                    if !is(
                        get((*choices).working, c"library".as_ptr().cast_mut()),
                        slot,
                        text(lib, slot),
                    ) {
                        unset(props, slot);
                    }
                }
                i += 1;
            }
        }
        if !props.is_null() {
            put(cfg, c"libraryProps".as_ptr().cast_mut(), copy(props));
        }
    }
    unset(s, c"_resetElectrical".as_ptr().cast_mut());
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PlanDefaultsEdit {
    pub fence: *mut Json,
    pub height: *mut Setting,
    pub last_height: f64,
    pub devices: *mut DeviceChoices,
}
unsafe fn site_defaults_edit(h: *mut c_void, changes: *mut Json, state: *mut PlanDefaultsEdit) {
    let base: *mut Json = property(scene_library().data, c"site.defaults".as_ptr().cast_mut());
    if flag(changes, c"_resetSite".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            while i < count(base) {
                {
                    let item: *mut Json = at(base, i);
                    let mut path: [i8; 80] = [0; 80];
                    snprintf(
                        &raw mut path as *mut i8,
                        size_of::<[i8; 80]>(),
                        c"site.%s".as_ptr().cast_mut(),
                        (*item).key,
                    );
                    put(changes, &raw mut path as *mut i8, copy(item));
                    refresh_inspector_field(h, &raw mut path as *mut i8);
                }
                i += 1;
            }
        }
    }
    let style: *mut i8 = text(changes, c"site.fenceStyle".as_ptr().cast_mut());
    let next: *mut Json = get(
        property(scene_library().data, c"site.styles".as_ptr().cast_mut()),
        style,
    );
    let mut height: *mut Json = get(changes, c"site.fenceHeight".as_ptr().cast_mut());
    if !next.is_null() && next != (*state).fence {
        (*state).fence = next;
        (*(*state).height).initial = num(next, c"height".as_ptr().cast_mut());
        if height.is_null() || (*height).kind != NUMBER || (*height).number == (*state).last_height
        {
            height = put(changes, c"site.fenceHeight".as_ptr().cast_mut(), node(NIL));
            refresh_inspector_field(h, c"site.fenceHeight".as_ptr().cast_mut());
        }
    }
    if !height.is_null() {
        (*state).last_height = if (*height).kind == NUMBER {
            (*height).number
        } else {
            (*(*state).height).initial
        };
    }
}

unsafe extern "C" fn plan_format_edit(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    site_defaults_edit(h, changes, ctx as *mut PlanDefaultsEdit);
    device_table_edit(h, changes, (*(ctx as *mut PlanDefaultsEdit)).devices);
    if flag(changes, c"_defaultDisplay".as_ptr().cast_mut()) {
        setstr(
            changes,
            c"unitDisplay.units".as_ptr().cast_mut(),
            if (metric_plan(plan()) as i32) != 0 {
                c"mm".as_ptr().cast_mut()
            } else {
                c"ft-in".as_ptr().cast_mut()
            },
        );
        setstr(
            changes,
            c"_fraction".as_ptr().cast_mut(),
            c"8".as_ptr().cast_mut(),
        );
        setstr(
            changes,
            c"_decimalPlaces".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        );
        refresh_inspector_field(h, c"unitDisplay.units".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_fraction".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_decimalPlaces".as_ptr().cast_mut());
    }
    let mut u: i32 = units(plan());
    {
        let mut i: i32 = FEET;
        while i <= METERS {
            if is(
                changes,
                c"unitDisplay.units".as_ptr().cast_mut(),
                unit_name(i).as_ptr().cast_mut(),
            ) {
                u = i;
            }
            i += 1;
        }
    }
    enable_inspector_field(h, c"_fraction".as_ptr().cast_mut(), u < MM);
    enable_inspector_field(h, c"_decimalPlaces".as_ptr().cast_mut(), u >= MM);
    let fraction: i32 = if !get(changes, c"_fraction".as_ptr().cast_mut()).is_null() {
        atoi(text(changes, c"_fraction".as_ptr().cast_mut()))
    } else {
        plan_fraction(plan())
    };
    let places: i32 = if get(changes, c"_decimalPlaces".as_ptr().cast_mut()).is_null() {
        plan_decimals(plan())
    } else {
        (if (is(
            changes,
            c"_decimalPlaces".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (-1i32)
        } else {
            atoi(text(changes, c"_decimalPlaces".as_ptr().cast_mut()))
        })
    };
    let mut long0: [i8; 64] = [0; 64];
    let mut short0: [i8; 64] = [0; 64];
    let mut example: [i8; 160] = [0; 160];
    format_measurement(&raw mut long0 as *mut i8, 150.5f64, u, fraction, places);
    format_measurement(&raw mut short0 as *mut i8, 4.5f64, u, fraction, places);
    snprintf(
        &raw mut example as *mut i8,
        size_of::<[i8; 160]>(),
        c"%s, %s".as_ptr().cast_mut(),
        &raw mut long0 as *mut i8,
        &raw mut short0 as *mut i8,
    );
    setstr(
        changes,
        c"_example".as_ptr().cast_mut(),
        &raw mut example as *mut i8,
    );
    refresh_inspector_field(h, c"_example".as_ptr().cast_mut());
}

unsafe fn accept_format(s: *mut Json) {
    let display: *mut Json = ensure(s, c"unitDisplay".as_ptr().cast_mut(), OBJECT);
    if !get(s, c"_fraction".as_ptr().cast_mut()).is_null() {
        setnum(
            display,
            c"fraction".as_ptr().cast_mut(),
            atoi(text(s, c"_fraction".as_ptr().cast_mut())) as f64,
        );
    }
    if is(
        s,
        c"_decimalPlaces".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    ) {
        put(display, c"decimals".as_ptr().cast_mut(), node(NIL));
    } else if !get(s, c"_decimalPlaces".as_ptr().cast_mut()).is_null() {
        setnum(
            display,
            c"decimals".as_ptr().cast_mut(),
            atoi(text(s, c"_decimalPlaces".as_ptr().cast_mut())) as f64,
        );
    }
    unset(s, c"_example".as_ptr().cast_mut());
    unset(s, c"_fraction".as_ptr().cast_mut());
    unset(s, c"_decimalPlaces".as_ptr().cast_mut());
    normalize_plan_units(plan());
}

#[no_mangle]
pub unsafe extern "C" fn plan_defaults(page: *mut u16) {
    let types: *mut Json = get(plan(), c"wallTypes".as_ptr().cast_mut());
    let s: *mut Json = settings(plan());
    let dm: *mut Json = get(s, c"roofDormerDefaults".as_ptr().cast_mut());
    let dp: f64 = dormer_pitch(dm);
    let old_pitch: f64 = number(dm, c"pitch".as_ptr().cast_mut(), dp);
    let mut thicknesses: [*mut i8; 2] = [
        c"exteriorWallThickness".as_ptr().cast_mut(),
        c"interiorWallThickness".as_ptr().cast_mut(),
    ];
    let mut defaults: [*mut i8; 2] = [
        c"exteriorWallType".as_ptr().cast_mut(),
        c"interiorWallType".as_ptr().cast_mut(),
    ];
    let mut before: [f64; 2] = [num(s, thicknesses[0]), num(s, thicknesses[1])];
    let terrain_materials: *mut Json = material_list();
    let paving: *mut Json = property(scene_library().data, c"site.materials".as_ptr().cast_mut());
    let site: *mut Json = site_prefs(plan());
    let fence: *mut Json = get(
        property(scene_library().data, c"site.styles".as_ptr().cast_mut()),
        text(site, c"fenceStyle".as_ptr().cast_mut()),
    );
    let mut f: [Setting; 120] = [Setting { page: wide_ptr!("Plan"), path: c"_system".as_ptr().cast_mut(), label: wide_ptr!("Plan units"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:  if  (metric_plan(plan()) as i32) != 0  { c"Metric".as_ptr().cast_mut() } else { c"U.S. units".as_ptr().cast_mut() } , ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"unitDisplay.units".as_ptr().cast_mut(), label: wide_ptr!("Display units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   units_options.as_ptr().cast_mut() , ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"_fraction".as_ptr().cast_mut(), label: wide_ptr!("Smallest fraction"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"2=1/2 inch|4=1/4 inch|8=1/8 inch|16=1/16 inch|32=1/32 inch".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"_decimalPlaces".as_ptr().cast_mut(), label: wide_ptr!("Decimal places"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|0=0|1=1|2=2|3=3|4=4".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"_example".as_ptr().cast_mut(), label: wide_ptr!("Example"), type_: READ_FIELD, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"_defaultDisplay".as_ptr().cast_mut(), label: wide_ptr!("Display format"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Use plan units".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"ceilingHeight".as_ptr().cast_mut(), label: wide_ptr!("Ceiling height"), type_: POSITIVE, initial: 109.125f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Plan"), path: c"floorThickness".as_ptr().cast_mut(), label: wide_ptr!("Floor structure"), type_: POSITIVE, initial: 12.625f64, min: 0.01f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Walls"), path: c"exteriorWallType".as_ptr().cast_mut(), label: wide_ptr!("Exterior wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Walls"), path: c"interiorWallType".as_ptr().cast_mut(), label: wide_ptr!("Interior wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Walls"), path: c"exteriorWallThickness".as_ptr().cast_mut(), label: wide_ptr!("Exterior wall thickness"), type_: POSITIVE, initial: 7.1875f64, min: 0.01f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Walls"), path: c"interiorWallThickness".as_ptr().cast_mut(), label: wide_ptr!("Interior wall thickness"), type_: POSITIVE, initial: 4.5f64, min: 0.01f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Walls"), path: c"autoMergeCollinearWalls".as_ptr().cast_mut(), label: wide_ptr!("Merge straight walls"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pony walls"), path: c"ponyDefaults.lowerTypeId".as_ptr().cast_mut(), label: wide_ptr!("Lower wall type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"stone-8".as_ptr().cast_mut(), items: types }, Setting { page: wide_ptr!("Pony walls"), path: c"ponyDefaults.height".as_ptr().cast_mut(), label: wide_ptr!("Split above floor"), type_: POSITIVE, initial: 36.0f64, min: 1.0f64, max: 10000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Pony walls"), path: c"ponyDefaults.align".as_ptr().cast_mut(), label: wide_ptr!("Alignment"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"main-inside=Main layer inside|main-outside=Main layer outside|interior=Interior|exterior=Exterior|center=Center".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Pony walls"), path: c"ponyDefaults.cap".as_ptr().cast_mut(), label: wide_ptr!("Cap lower section"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.door-interior.width".as_ptr().cast_mut(), label: wide_ptr!("Interior door width"), type_: POSITIVE, initial: 32.0f64, min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.door-interior.height".as_ptr().cast_mut(), label: wide_ptr!("Interior door height"), type_: POSITIVE, initial: 80.0f64, min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.door-exterior.width".as_ptr().cast_mut(), label: wide_ptr!("Exterior door width"), type_: POSITIVE, initial: 36.0f64, min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.door-exterior.height".as_ptr().cast_mut(), label: wide_ptr!("Exterior door height"), type_: POSITIVE, initial: 80.0f64, min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.window.width".as_ptr().cast_mut(), label: wide_ptr!("Window width"), type_: POSITIVE, initial: 36.0f64, min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.window.height".as_ptr().cast_mut(), label: wide_ptr!("Window height"), type_: POSITIVE, initial: 48.0f64, min: 0.1f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Doors and windows"), path: c"openingDefaults.window.sill".as_ptr().cast_mut(), label: wide_ptr!("Window sill"), type_: DISTANCE, initial: 32.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Schedule labels"), path: c"scheduleLabels.door.format".as_ptr().cast_mut(), label: wide_ptr!("Door labels"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"both=Callout and label|label=Label only|callout=Callout only".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Schedule labels"), path: c"scheduleLabels.door.prefix".as_ptr().cast_mut(), label: wide_ptr!("Door prefix"), type_: LABEL, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"D".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Schedule labels"), path: c"scheduleLabels.door.start".as_ptr().cast_mut(), label: wide_ptr!("First door number"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 999999.0f64, ..Default::default() }, Setting { page: wide_ptr!("Schedule labels"), path: c"scheduleLabels.window.format".as_ptr().cast_mut(), label: wide_ptr!("Window labels"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"both=Callout and label|label=Label only|callout=Callout only".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Schedule labels"), path: c"scheduleLabels.window.prefix".as_ptr().cast_mut(), label: wide_ptr!("Window prefix"), type_: LABEL, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"W".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Schedule labels"), path: c"scheduleLabels.window.start".as_ptr().cast_mut(), label: wide_ptr!("First window number"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 999999.0f64, ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.name".as_ptr().cast_mut(), label: wide_ptr!("Name"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.dims".as_ptr().cast_mut(), label: wide_ptr!("Dimensions"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.area".as_ptr().cast_mut(), label: wide_ptr!("Area"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.areaKind".as_ptr().cast_mut(), label: wide_ptr!("Measure to"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"interior=Interior|standard=Standard".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.size".as_ptr().cast_mut(), label: wide_ptr!("Text height"), type_: POSITIVE, initial: 9.0f64, min: 0.1f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.uppercase".as_ptr().cast_mut(), label: wide_ptr!("Uppercase names"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Room labels"), path: c"roomLabels.unspecified".as_ptr().cast_mut(), label: wide_ptr!("Unnamed rooms"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"none=Hide|size=Show size only".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofPitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: 6.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofPitchDegrees".as_ptr().cast_mut(), label: wide_ptr!("Pitch in degrees"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"autoRoof".as_ptr().cast_mut(), label: wide_ptr!("Auto rebuild roofs"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"eaveOverhang".as_ptr().cast_mut(), label: wide_ptr!("Eave overhang"), type_: DISTANCE, initial: 18.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"gableOverhang".as_ptr().cast_mut(), label: wide_ptr!("Gable overhang"), type_: DISTANCE, initial: 12.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofThickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 8.75f64, min: 0.01f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"rafterDepth".as_ptr().cast_mut(), label: wide_ptr!("Rafter depth"), type_: POSITIVE, initial: 7.25f64, min: 0.01f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"roofFraming".as_ptr().cast_mut(), label: wide_ptr!("Framing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"rafters=Rafters|trusses=Trusses".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"fasciaHeight".as_ptr().cast_mut(), label: wide_ptr!("Fascia height"), type_: DISTANCE, initial: 7.25f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"soffit".as_ptr().cast_mut(), label: wide_ptr!("Soffit"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"boxed=Boxed|sloped=Sloped|open=Open".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Roof"), path: c"gutters".as_ptr().cast_mut(), label: wide_ptr!("Gutters"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.type".as_ptr().cast_mut(), label: wide_ptr!("Roof style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"gable=Gable|hip=Hip|shed=Shed|gambrel=Gambrel|mansard=Mansard|barrel=Barrel".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 66.0f64, min: 24.0f64, max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.wallHeight".as_ptr().cast_mut(), label: wide_ptr!("Wall height"), type_: POSITIVE, initial: 48.0f64, min: 18.0f64, max: 144.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.pitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: dp, min: 0.5f64, max: 24.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.upperPitch".as_ptr().cast_mut(), label: wide_ptr!("Upper pitch"), type_: ROOF_PITCH, initial:  (if  (is(dm, c"type".as_ptr().cast_mut(), c"mansard".as_ptr().cast_mut()) as i32) != 0  { 4 } else { 5 }) as f64 , min: 0.5f64, max: 24.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.inFromEave".as_ptr().cast_mut(), label: wide_ptr!("In from eave"), type_: POSITIVE, initial:  (if  (is(dm, c"type".as_ptr().cast_mut(), c"mansard".as_ptr().cast_mut()) as i32) != 0  { 14 } else { 18 }) as f64 , min: 2.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.overhang".as_ptr().cast_mut(), label: wide_ptr!("Overhang"), type_: DISTANCE, initial: 6.0f64, min: 0.0f64, max: 36.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.windowWidth".as_ptr().cast_mut(), label: wide_ptr!("Window width"), type_: DISTANCE, initial: 36.0f64, min: 0.0f64, max: 240.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dormer"), path: c"roofDormerDefaults.windowHeight".as_ptr().cast_mut(), label: wide_ptr!("Window height"), type_: DISTANCE, initial: 30.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.textSize".as_ptr().cast_mut(), label: wide_ptr!("Text height"), type_: POSITIVE, initial: 6.0f64, min: 0.1f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.arrow".as_ptr().cast_mut(), label: wide_ptr!("End marks"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"tick=Tick|arrow=Arrow|dot=Dot|none=None".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.arrowSize".as_ptr().cast_mut(), label: wide_ptr!("End mark size (0 = auto)"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.extGap".as_ptr().cast_mut(), label: wide_ptr!("Extension gap"), type_: DISTANCE, initial: 3.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.extOver".as_ptr().cast_mut(), label: wide_ptr!("Extension beyond line"), type_: DISTANCE, initial: 3.0f64, min: 0.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.firstOffset".as_ptr().cast_mut(), label: wide_ptr!("First line offset"), type_: POSITIVE, initial: 40.0f64, min: 1.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.separation".as_ptr().cast_mut(), label: wide_ptr!("Line separation"), type_: POSITIVE, initial: 20.0f64, min: 1.0f64, max: 1200.0f64, ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.color".as_ptr().cast_mut(), label: wide_ptr!("Line color (#RRGGBB)"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#22211e".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Dimensions"), path: c"dimStyle.weight".as_ptr().cast_mut(), label: wide_ptr!("Weight"), type_: REAL_VALUE, initial: 0.75f64, min: 0.01f64, max: 20.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.useDefaultHeights".as_ptr().cast_mut(), label: wide_ptr!("Use default heights"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.outletHeight".as_ptr().cast_mut(), label: wide_ptr!("Outlet height"), type_: DISTANCE, initial: 14.0f64, min: 2.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.switchHeight".as_ptr().cast_mut(), label: wide_ptr!("Switch height"), type_: DISTANCE, initial: 48.0f64, min: 2.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.aboveCabinet".as_ptr().cast_mut(), label: wide_ptr!("Above cabinet"), type_: DISTANCE, initial: 6.0f64, min: 0.0f64, max: 60.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.cabinetSide".as_ptr().cast_mut(), label: wide_ptr!("Cabinet side"), type_: DISTANCE, initial: 32.0f64, min: 2.0f64, max: 96.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.garageHeight".as_ptr().cast_mut(), label: wide_ptr!("Garage outlet"), type_: DISTANCE, initial: 48.0f64, min: 2.0f64, max: 120.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.autoSwitches".as_ptr().cast_mut(), label: wide_ptr!("Automatic switches"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"electrical.showLabels".as_ptr().cast_mut(), label: wide_ptr!("Show labels"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Electrical"), path: c"_devices".as_ptr().cast_mut(), label: wide_ptr!("Default library objects"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Choose and Edit...".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Wiring"), path: c"electrical.curvature".as_ptr().cast_mut(), label: wide_ptr!("Curvature"), type_: REAL_VALUE, initial: 0.2f64, min: 0.0f64, max: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Wiring"), path: c"electrical.lineStyle".as_ptr().cast_mut(), label: wide_ptr!("Line style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"dashed=Dashed|dotted=Dotted|solid=Solid".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Wiring"), path: c"electrical.lineColor".as_ptr().cast_mut(), label: wide_ptr!("Wire color (#RRGGBB)"), type_: HEX_COLOR, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"#3a3732".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"studSpacing".as_ptr().cast_mut(), label: wide_ptr!("Stud spacing"), type_: POSITIVE, initial: 16.0f64, min: 8.0f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"joistSpacing".as_ptr().cast_mut(), label: wide_ptr!("Joist spacing"), type_: POSITIVE, initial: 16.0f64, min: 8.0f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"rafterSpacing".as_ptr().cast_mut(), label: wide_ptr!("Rafter spacing"), type_: POSITIVE, initial: 24.0f64, min: 8.0f64, max: 48.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"topPlates".as_ptr().cast_mut(), label: wide_ptr!("Top plates"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 3.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"bottomPlates".as_ptr().cast_mut(), label: wide_ptr!("Bottom plates"), type_: INTEGER, initial: 1.0f64, min: 1.0f64, max: 2.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"headerPlies".as_ptr().cast_mut(), label: wide_ptr!("Header plies"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 4.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"rimJoists".as_ptr().cast_mut(), label: wide_ptr!("Rim joists"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"midspanBlocking".as_ptr().cast_mut(), label: wide_ptr!("Midspan blocking"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Framing"), path: c"collarTies".as_ptr().cast_mut(), label: wide_ptr!("Collar ties"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"latitude".as_ptr().cast_mut(), label: wide_ptr!("Latitude"), type_: REAL_VALUE, initial: 39.1f64, min:   -90i32  as f64 , max: 90.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"longitude".as_ptr().cast_mut(), label: wide_ptr!("Longitude"), type_: REAL_VALUE, initial:  -94.6f64 , min:   -180i32  as f64 , max: 180.0f64, ..Default::default() }, Setting { page: wide_ptr!("Site"), path: c"northAngle".as_ptr().cast_mut(), label: wide_ptr!("North angle (degrees)"), type_: REAL_VALUE, initial: 0.0f64, min:   -360i32  as f64 , max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"site.terrainMaterial".as_ptr().cast_mut(), label: wide_ptr!("Surface material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: terrain_materials }, Setting { page: wide_ptr!("Terrain"), path: c"site.skirtMaterial".as_ptr().cast_mut(), label: wide_ptr!("Skirt material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: terrain_materials }, Setting { page: wide_ptr!("Terrain"), path: c"site.skirt".as_ptr().cast_mut(), label: wide_ptr!("Skirt thickness"), type_: POSITIVE, initial: 24.0f64, min: 1.0f64, max: 360.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"site.pad".as_ptr().cast_mut(), label: wide_ptr!("Flatten building pad"), type_: CHECK_BOX, initial: 1.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"site.padMargin".as_ptr().cast_mut(), label: wide_ptr!("Pad margin"), type_: DISTANCE, initial: 60.0f64, min: 0.0f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"site.terrainWallHeight".as_ptr().cast_mut(), label: wide_ptr!("Terrain wall height"), type_: POSITIVE, initial: 60.0f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"site.curbHeight".as_ptr().cast_mut(), label: wide_ptr!("Terrain curb height"), type_: POSITIVE, initial: 6.0f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain"), path: c"_resetSite".as_ptr().cast_mut(), label: wide_ptr!("Terrain and site defaults"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Reset all".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Terrain modifiers"), path: c"site.hillHeight".as_ptr().cast_mut(), label: wide_ptr!("Hill height"), type_: POSITIVE, initial: 48.0f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain modifiers"), path: c"site.valleyDepth".as_ptr().cast_mut(), label: wide_ptr!("Valley depth"), type_: POSITIVE, initial: 48.0f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain modifiers"), path: c"site.raisedHeight".as_ptr().cast_mut(), label: wide_ptr!("Raised region height"), type_: POSITIVE, initial: 24.0f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Terrain modifiers"), path: c"site.loweredDepth".as_ptr().cast_mut(), label: wide_ptr!("Lowered region depth"), type_: POSITIVE, initial: 24.0f64, min: 1.0f64, max: 12000.0f64, ..Default::default() }, Setting { page: wide_ptr!("Driveways"), path: c"site.drivewayWidth".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 144.0f64, min: 24.0f64, max: 600.0f64, ..Default::default() }, Setting { page: wide_ptr!("Driveways"), path: c"site.drivewayMaterial".as_ptr().cast_mut(), label: wide_ptr!("Material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: paving }, Setting { page: wide_ptr!("Driveways"), path: c"site.drivewayThickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 24.0f64, ..Default::default() }, Setting { page: wide_ptr!("Driveways"), path: c"site.drivewayCurb".as_ptr().cast_mut(), label: wide_ptr!("Curbs"), type_: CHECK_BOX, ..Default::default() }, Setting { page: wide_ptr!("Sidewalks"), path: c"site.sidewalkWidth".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 48.0f64, min: 12.0f64, max: 240.0f64, ..Default::default() }, Setting { page: wide_ptr!("Sidewalks"), path: c"site.sidewalkMaterial".as_ptr().cast_mut(), label: wide_ptr!("Material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: paving }, Setting { page: wide_ptr!("Sidewalks"), path: c"site.sidewalkThickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Sidewalks"), path: c"site.pathWidth".as_ptr().cast_mut(), label: wide_ptr!("Garden path width"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 240.0f64, ..Default::default() }, Setting { page: wide_ptr!("Sidewalks"), path: c"site.pavingThickness".as_ptr().cast_mut(), label: wide_ptr!("Garden path thickness"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 12.0f64, ..Default::default() }, Setting { page: wide_ptr!("Fencing"), path: c"site.fenceStyle".as_ptr().cast_mut(), label: wide_ptr!("Style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   fence_styles.as_ptr().cast_mut() , ..Default::default() }, Setting { page: wide_ptr!("Fencing"), path: c"site.fenceHeight".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: number(fence, c"height".as_ptr().cast_mut(), 72.0f64), min: 12.0f64, max: 144.0f64, ..Default::default() }, Setting { page: wide_ptr!("Fencing"), path: c"site.postSpacing".as_ptr().cast_mut(), label: wide_ptr!("Maximum post spacing"), type_: POSITIVE, initial: 96.0f64, min: 24.0f64, max: 192.0f64, ..Default::default() }, Setting { page: wide_ptr!("Plants"), path: c"plantGrowthYears".as_ptr().cast_mut(), label: wide_ptr!("Age of new plants"), type_: INTEGER, initial: 5.0f64, min: 0.0f64, max: 20.0f64, ..Default::default() }, Setting { page: wide_ptr!("Plants"), path: c"plantSeason".as_ptr().cast_mut(), label: wide_ptr!("Season shown"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"growing=Growing season|spring=Spring|summer=Summer|fall=Fall|winter=Winter".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Plants"), path: c"plantRender".as_ptr().cast_mut(), label: wide_ptr!("Place new plants as"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"3d=3D plant|image=Plant image".as_ptr().cast_mut(), ..Default::default() }, Setting { page: wide_ptr!("Plants"), path: c"plantZone".as_ptr().cast_mut(), label: wide_ptr!("Hardiness zone (0 for none)"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 13.0f64, ..Default::default() }, Setting { page: wide_ptr!("Reset Settings"), path: c"_restore".as_ptr().cast_mut(), label: wide_ptr!("Apply when I click OK"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:  if ! get( app().templates.get(),  if  (metric_plan(plan()) as i32) != 0  { c"metric".as_ptr().cast_mut() } else { c"imperial".as_ptr().cast_mut() } ) .is_null() { c"keep=Keep my edits|mine=Reset to My Defaults|factory=Reset to factory defaults".as_ptr().cast_mut() } else { c"keep=Keep my edits|factory=Reset to factory defaults".as_ptr().cast_mut() } , ..Default::default() }, Setting { page: wide_ptr!("Reset Settings"), path: c"_scope".as_ptr().cast_mut(), label: wide_ptr!("Reset applies to"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"This plan's default settings.".as_ptr().cast_mut(), ..Default::default() }];
    let mut devices0: DeviceChoices = DeviceChoices::default();
    let mut combined: [Setting; 150] = [Setting::default(); 150];
    let mut prefix: i32 = 0;
    while (prefix < ((size_of::<[Setting; 120]>() / size_of::<Setting>()) as i32)
        && wcscmp(f[prefix as usize].page, wide_ptr!("Wiring")) != 0)
    {
        prefix += 1;
    }
    memcpy(
        (&raw mut combined as *mut Setting) as *mut c_void,
        (&raw mut f as *mut Setting) as *mut c_void,
        ((prefix as usize) * size_of::<Setting>()),
    );
    let mut extra: i32 = device_fields(
        (&raw mut combined as *mut Setting).offset(prefix as isize),
        &raw mut devices0,
        get(s, c"electrical".as_ptr().cast_mut()),
    );
    memcpy(
        (&raw mut combined as *mut Setting)
            .offset(prefix as isize)
            .offset(extra as isize) as *mut c_void,
        (&raw mut f as *mut Setting).offset(prefix as isize) as *mut c_void,
        (((((size_of::<[Setting; 120]>() / size_of::<Setting>()) as i32) - prefix) as usize)
            * size_of::<Setting>()),
    );
    let layers: *mut Json = cad_layer_choices(text(
        get(s, c"cadDefaults".as_ptr().cast_mut()),
        c"layer".as_ptr().cast_mut(),
    ));
    extra += cad_default_fields(
        (&raw mut combined as *mut Setting)
            .offset((((size_of::<[Setting; 120]>() / size_of::<Setting>()) as i32) as isize))
            .offset(extra as isize),
        layers,
    );
    let mut plant_keys: [*mut i8; 4] = [
        c"plantGrowthYears".as_ptr().cast_mut(),
        c"plantSeason".as_ptr().cast_mut(),
        c"plantRender".as_ptr().cast_mut(),
        c"plantZone".as_ptr().cast_mut(),
    ];
    let plant_values: *mut Json = node(OBJECT);
    put(plant_values, c"site".as_ptr().cast_mut(), site);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let v0: *mut Json = get(plan(), plant_keys[i as usize]);
                if !v0.is_null() {
                    put(plant_values, plant_keys[i as usize], copy(v0));
                }
            }
            i += 1;
        }
    }
    let mut precision: [i8; 32] = [0; 32];
    snprintf(
        &raw mut precision as *mut i8,
        size_of::<[i8; 32]>(),
        c"%d".as_ptr().cast_mut(),
        plan_fraction(plan()),
    );
    setstr(
        plant_values,
        c"_fraction".as_ptr().cast_mut(),
        &raw mut precision as *mut i8,
    );
    snprintf(
        &raw mut precision as *mut i8,
        size_of::<[i8; 32]>(),
        c"%d".as_ptr().cast_mut(),
        plan_decimals(plan()),
    );
    setstr(
        plant_values,
        c"_decimalPlaces".as_ptr().cast_mut(),
        (if plan_decimals(plan()) < 0 {
            c"auto".as_ptr().cast_mut()
        } else {
            (&raw mut precision as *mut i8)
        }),
    );
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Default Settings"),
        target: s,
        fields: &raw mut combined as *mut Setting,
        count: (((size_of::<[Setting; 120]>() / size_of::<Setting>()) as i32) + extra),
        owner: null_mut::<c_void>(),
        initial_page: page,
        defaults: plant_values,
        ..Default::default()
    };
    let mut state: PlanDefaultsEdit = PlanDefaultsEdit {
        fence: fence,
        height: null_mut::<Setting>(),
        last_height: number(
            site,
            c"fenceHeight".as_ptr().cast_mut(),
            number(fence, c"height".as_ptr().cast_mut(), 72.0f64),
        ),
        devices: &raw mut devices0,
    };
    {
        let mut i: i32 = 0;
        while i < ui.count {
            if strcmp(
                combined[i as usize].path,
                c"site.fenceHeight".as_ptr().cast_mut(),
            ) == 0
            {
                state.height = (&raw mut combined as *mut Setting).offset(i as isize);
            }
            i += 1;
        }
    }
    ui.context = &raw mut state as *mut c_void;
    ui.on_edit = Some(plan_format_edit);
    if inspect_settings(&raw mut ui) {
        {
            let mut i: i32 = 0;
            'cycle4: while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let key: *mut i8 = plant_keys[i as usize];
                    let value: *mut Json = get(s, key);
                    if value.is_null() {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    if strcmp(key, c"plantZone".as_ptr().cast_mut()) == 0 {
                        reset_plant_search();
                    }
                    if (strcmp(key, c"plantSeason".as_ptr().cast_mut()) == 0
                        && strcmp(str(value), c"growing".as_ptr().cast_mut()) == 0)
                        || (strcmp(key, c"plantRender".as_ptr().cast_mut()) == 0
                            && strcmp(str(value), c"3d".as_ptr().cast_mut()) == 0)
                        || (strcmp(key, c"plantZone".as_ptr().cast_mut()) == 0
                            && num(s, key) == 0.0)
                    {
                        unset(plan(), key);
                    } else {
                        put(plan(), key, copy(value));
                    }
                    unset(s, key);
                }
                i += 1;
            }
        }
        accept_format(s);
        save_device_choices(s, &raw mut devices0);
        update_dormer_pitch(
            get(s, c"roofDormerDefaults".as_ptr().cast_mut()),
            dp,
            old_pitch,
        );
        {
            let mut i: i32 = 0;
            'cycle5: while i < 2 {
                {
                    let width: f64 = num(s, thicknesses[i as usize]);
                    if (fabs(width - before[i as usize]) <= 0.001f64) {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                    let type_: *mut Json = sized_wall_type(
                        plan(),
                        find_id(types, text(s, defaults[i as usize])),
                        width,
                    );
                    if !type_.is_null() {
                        setstr(s, defaults[i as usize], id(type_));
                    } else {
                        notice(wide_ptr!("Choose an existing wall type. The plan has reached the limit for automatically sized types."));
                        setnum(s, thicknesses[i as usize], before[i as usize]);
                    }
                }
                i += 1;
            }
        }
        if (is(
            s,
            c"_restore".as_ptr().cast_mut(),
            c"mine".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                s,
                c"_restore".as_ptr().cast_mut(),
                c"factory".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            reset_plan_settings(
                plan(),
                is(
                    s,
                    c"_restore".as_ptr().cast_mut(),
                    c"mine".as_ptr().cast_mut(),
                ),
            );
        }
        unset(s, c"_restore".as_ptr().cast_mut());
        let labels: *mut Json = get(settings(plan()), c"roomLabels".as_ptr().cast_mut());
        if !labels.is_null() {
            setnum(labels, c"rev".as_ptr().cast_mut(), 2.0f64);
        }
        changed(true);
    }
    drop(plant_values);
    drop(terrain_materials);
    drop(layers);
    free_device_choices(&raw mut devices0);
}

unsafe fn information_row(rows: *mut Json, label: *mut i8, value: *mut i8) {
    let row: *mut Json = push(rows, node(ARRAY));
    push(row, string_value(label));
    push(row, string_value(value));
}

unsafe fn file_information() {
    const fields: &[*mut i8; 2] = &[
        c"Property".as_ptr().cast_mut(),
        c"Value".as_ptr().cast_mut(),
    ];
    let table: *mut Json = report_table(
        c"File Information".as_ptr().cast_mut(),
        fields.as_ptr().cast_mut(),
        ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32),
        2,
    );
    let rows: *mut Json = get(table, c"rows".as_ptr().cast_mut());
    let bytes: *mut i8 = app().current_snapshot().map_or(null_mut(), |s| s.json);
    let size: usize = if !bytes.is_null() {
        strlen(bytes)
    } else {
        0usize
    };
    let mut value: [i8; 96] = [0; 96];
    let path: *mut u16 = if (*(app().path.as_ptr().cast::<u16>()) as i32) != 0 {
        (app().path.as_ptr().cast::<u16>())
    } else {
        wide_ptr!("Untitled")
    };
    let n: i32 = WideCharToMultiByte(
        65001u32,
        0u32,
        path,
        -1i32,
        null_mut::<i8>(),
        0,
        null_mut::<i8>(),
        null_mut::<i32>(),
    );
    let name: *mut i8 = (resize(null_mut::<c_void>(), (n as usize) + 1usize) as *mut i8);
    if WideCharToMultiByte(
        65001u32,
        0u32,
        path,
        -1i32,
        name,
        n,
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0
    {
        (*name.offset(0isize)) = 0 as i8;
    }
    information_row(rows, c"File".as_ptr().cast_mut(), name);
    free(name as *mut c_void);
    if size > ((1024u32 * 1024u32) as usize) {
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 96]>(),
            c"%.1f MB".as_ptr().cast_mut(),
            (size as f64) / 1048576.0f64,
        );
    } else {
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 96]>(),
            c"%zu KB".as_ptr().cast_mut(),
            if size < 1024usize {
                1usize
            } else {
                ((size + 512usize) / 1024usize)
            },
        );
    }
    information_row(rows, c"Size".as_ptr().cast_mut(), &raw mut value as *mut i8);
    information_row(
        rows,
        c"Unsaved changes".as_ptr().cast_mut(),
        if (dirty(app().doc.as_ptr()) as i32) != 0 {
            c"Yes".as_ptr().cast_mut()
        } else {
            c"No".as_ptr().cast_mut()
        },
    );
    let p: *mut Json = plan();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(p) {
            {
                let items: *mut Json = at(p, i);
                if (*items).kind != ARRAY || count(items) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut label: [i8; 256] = [0; 256];
                let mut at0: usize = 0usize;
                {
                    let mut s: *mut i8 = (*items).key;
                    while ((*s as i32) != 0 && at0 + 2usize < size_of::<[i8; 256]>()) {
                        {
                            let mut c: i8 = *s;
                            if (at0 != 0 && (c as i32) >= 65 && (c as i32) <= 90) {
                                label[{
                                    let old = at0;
                                    at0 += 1;
                                    old
                                } as usize] = 32 as i8;
                            }
                            if (at0 == 0 && (c as i32) >= 97 && (c as i32) <= 122) {
                                {
                                    let place = &raw mut c;
                                    *place = ((*place as i32) - (97 - 65)) as i8;
                                    *place
                                };
                            }
                            label[{
                                let old = at0;
                                at0 += 1;
                                old
                            } as usize] = c;
                        }
                        s = s.add(1);
                    }
                }
                label[at0 as usize] = 0 as i8;
                snprintf(
                    &raw mut value as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%d".as_ptr().cast_mut(),
                    count(items),
                );
                information_row(rows, &raw mut label as *mut i8, &raw mut value as *mut i8);
            }
            i += 1;
        }
    }
    show_report(table);
    drop(table);
}

unsafe fn plan_info() {
    let old: *mut Json = property(plan(), c"layout.titleBlock".as_ptr().cast_mut());
    let block: *mut Json = if !old.is_null() && (*old).kind == OBJECT {
        copy(old)
    } else {
        node(OBJECT)
    };
    if (title_block_dialog(app().main.get(), block) as i32) != 0
        && json_stamp(0u64, block) != json_stamp(0u64, old)
        && (!old.is_null() || count(block) != 0)
    {
        changed(assign_property(
            plan(),
            c"layout.titleBlock".as_ptr().cast_mut(),
            block,
        ));
    } else {
        drop(block);
    }
}

#[no_mangle]
pub unsafe extern "C" fn settings_action(cmd: i32) -> bool {
    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct SettingsRecord1165 {
        pub cmd: i32,
        pub key: *mut i8,
        pub initial: bool,
    }
    let mut toggles: [SettingsRecord1165; 11] = [
        SettingsRecord1165 {
            cmd: GRID,
            key: c"showGrid".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: SHOW_GHOST,
            key: c"showBelow".as_ptr().cast_mut(),
            ..Default::default()
        },
        SettingsRecord1165 {
            cmd: TOGGLE_SIDE,
            key: c"showSidebar".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: TOGGLE_TOOLBARS,
            key: c"showToolbars".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: TOGGLE_STATUS,
            key: c"showStatusBar".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: SHOW_LINE_WEIGHTS,
            key: c"showLineWeights".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: OBJECT_SNAPS,
            key: c"objectSnaps".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: ANGLE_SNAPS,
            key: c"angleSnaps".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: GRID_SNAPS,
            key: c"gridSnaps".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: CROSSHAIRS,
            key: c"crosshairs".as_ptr().cast_mut(),
            initial: true,
        },
        SettingsRecord1165 {
            cmd: COLOR_MODE,
            key: c"monochrome".as_ptr().cast_mut(),
            ..Default::default()
        },
    ];
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[SettingsRecord1165; 11]>() / size_of::<SettingsRecord1165>()) as i32))
        {
            if toggles[i as usize].cmd == cmd {
                let key: *mut i8 = toggles[i as usize].key;
                setbool(
                    app().prefs.get(),
                    key,
                    !option(app().prefs.get(), key, toggles[i as usize].initial),
                );
                preferences_apply();
                preferences_save();
                arrange_windows();
                update_ui();
                redraw();
                return true;
            }
            i += 1;
        }
    }
    'cases2: {
        match cmd {
            SHOW_ABOVE => {
                app().hide_above.set(!app().hide_above.get());
                app().rebuild.set(true);
                preview_stop();
                update_ui();
                redraw();
            }
            IMPORT_PROFILE => {
                import_profile();
            }
            PREFERENCES => {
                preferences();
            }
            USER_TEMPLATES | SAVE_TEMPLATE | SAVE_DEFAULTS | IMPORT_DEFAULTS => {
                template_command(cmd);
            }
            RESET_DEFAULTS => {
                reset_objects();
            }
            FILE_DETAILS => {
                file_information();
            }
            PLAN_INFO => {
                plan_info();
            }
            ACTION_HISTORY => {
                history();
            }
            DEFAULTS => {
                default_settings(null_mut::<i8>());
            }
            CLEAR_RECENT => {
                put(
                    app().prefs.get(),
                    c"recentFiles".as_ptr().cast_mut(),
                    node(ARRAY),
                );
                preferences_save();
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[test]
fn recent_files_deduplicate_windows_names_and_reject_bad_utf16() {
    let mut prefs = crate::json::Owned::empty_object();
    let new = |s: &str| DrawingPath::new(&s.encode_utf16().collect::<Vec<_>>()).unwrap();
    for i in 0..12 {
        assert!(remember_path(
            prefs.edit(),
            &new(&format!("C:\\Étude\\{i}.house"))
        ));
    }
    assert!(remember_path(prefs.edit(), &new("c:\\étude\\6.house")));
    let invalid = DrawingPath::new(&[0xd801]).unwrap();
    assert!(!remember_path(prefs.edit(), &invalid));
    assert!(!remember_path(prefs.edit(), &DrawingPath::default()));
    let list = prefs.view().field(c"recentFiles");
    assert_eq!(list.count(), 10);
    assert_eq!(list.at(0).as_text(), c"c:\\étude\\6.house");
    assert_eq!(list.at(1).as_text(), c"C:\\Étude\\11.house");
    assert_eq!(list.at(9).as_text(), c"C:\\Étude\\2.house");
}

#[test]
fn recent_preferences_are_compacted_without_changing_valid_order() {
    let mut prefs =
        crate::json::Owned::from_bytes(br#"{"recentFiles":["","a",17,null,"b"]}"#).unwrap();
    normalize_recent(prefs.edit());
    let list = prefs.view().field(c"recentFiles");
    assert_eq!(list.count(), 2);
    assert_eq!(list.at(0).as_text(), c"a");
    assert_eq!(list.at(1).as_text(), c"b");
    let long = std::ffi::CString::new("x".repeat(DRAWING_PATH_UNITS)).unwrap();
    prefs.edit().set_strings(c"recentFiles", [long.as_c_str()]);
    normalize_recent(prefs.edit());
    assert_eq!(prefs.view().field(c"recentFiles").count(), 0);
}
