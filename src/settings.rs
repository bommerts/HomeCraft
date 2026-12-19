use crate::*;
/* Preferences and templates belong to this Windows account. The saved plan
never contains recent paths, custom hotkeys or machine preferences. */

/// Storage sizes and names are part of the desktop profile format.
/// An empty path keeps changes for this session only.
#[derive(Copy, Clone)]
pub(crate) enum ProfileFile {
    Settings,
    Materials,
    Templates,
}

impl ProfileFile {
    pub(crate) const fn limit(self) -> usize {
        match self {
            Self::Settings => 1024 * 1024,
            Self::Materials => 16 * 1024 * 1024,
            Self::Templates => 32 * 1024 * 1024,
        }
    }

    fn location(self, dir: &[u16]) -> [u16; 1024] {
        let mut path = [0; 1024];
        // Preserve the native initialization limit, including its headroom.
        if dir.is_empty() || dir.len() >= path.len() - 45 || dir.contains(&0) {
            return path;
        }
        let suffix = match self {
            Self::Settings => r"\OpenArchitect-settings.json",
            Self::Materials => r"\OpenArchitect-materials.json",
            Self::Templates => r"\OpenArchitect-templates.json",
        };
        if !write_units(&mut path, dir) || !append_wide(&mut path, suffix) {
            return [0; 1024];
        }
        path
    }

    pub(crate) fn path(self) -> [u16; 1024] {
        match self {
            Self::Settings => app().preferences_path.get(),
            Self::Materials => app().catalog_path.get(),
            Self::Templates => app().templates_path.get(),
        }
    }

    fn load(self) -> json::Owned {
        let path = self.path();
        read_bounded_json(wide_content(&path), self.limit())
            .filter(|data| data.view().kind() == OBJECT)
            .unwrap_or_else(json::Owned::empty_object)
    }

    pub(crate) fn save(self, data: PlanRef<'_>) -> bool {
        if !editor_available() {
            return false;
        }
        let path = self.path();
        save_json(wide_content(&path), data, self.limit())
    }
}

/// Identity and contents of a profile file while a dialog is open.
/// The address is only a comparison token. It may be stale after dispatch.
pub(crate) struct ProfileRevision {
    file: ProfileFile,
    path: Vec<u16>,
    root: *const Json,
    stamp: u64,
}

impl ProfileRevision {
    pub(crate) fn capture(file: ProfileFile, root: PlanRef<'_>) -> Self {
        Self {
            file,
            path: wide_content(&file.path()).to_vec(),
            root: root.as_ptr(),
            stamp: root.stamp(0),
        }
    }

    fn field_stamp(root: PlanRef<'_>, fields: PlanRef<'_>) -> u64 {
        fields
            .children()
            .filter_map(|item| item.key())
            .fold(0, |seed, key| root.field(key).stamp(seed))
    }

    pub(crate) fn capture_fields(
        file: ProfileFile,
        root: PlanRef<'_>,
        fields: PlanRef<'_>,
    ) -> Self {
        Self {
            file,
            path: wide_content(&file.path()).to_vec(),
            root: root.as_ptr(),
            stamp: Self::field_stamp(root, fields),
        }
    }

    /// # Safety
    /// The editor must own readable profile trees on its thread.
    unsafe fn matches(&self, fields: Option<PlanRef<'_>>) -> bool {
        if !on_editor_thread() || wide_content(&self.file.path()) != self.path {
            return false;
        }
        let now = match self.file {
            ProfileFile::Templates => app().templates.get(),
            ProfileFile::Settings => app().prefs.get(),
            ProfileFile::Materials => app().catalog.get(),
        };
        if now.cast_const() != self.root {
            return false;
        }
        // SAFETY: read the newly acquired root, never the saved address.
        let current = unsafe { PlanRef::from_raw(now) };
        self.stamp
            == match fields {
                Some(keys) => Self::field_stamp(current, keys),
                None => current.stamp(0),
            }
    }

    /// # Safety
    /// The editor must own readable profile trees on its thread.
    pub(crate) unsafe fn current(&self) -> bool {
        unsafe { self.matches(None) }
    }

    /// # Safety
    /// As for current. Use the same field list used to capture the revision.
    pub(crate) unsafe fn current_fields(&self, keys: PlanRef<'_>) -> bool {
        unsafe { self.matches(Some(keys)) }
    }
}

/// Validate the complete encoded tree before opening a staged output.
/// A temporary profile has no file, but still obeys the same byte limit.
pub(crate) fn save_json(path: &[u16], data: PlanRef<'_>, limit: usize) -> bool {
    let Some(bytes) = data.encode_bounded(limit) else {
        return false;
    };
    if path.is_empty() {
        return true;
    }
    let Some(path) = DrawingPath::new(path) else {
        return false;
    };
    StagedFile::create(&path).is_some_and(|file| file.write_all(bytes.as_bytes()))
}

/// # Safety
/// Lend a terminated path and a readable, unchanged tree for this call.
#[no_mangle]
pub unsafe extern "C" fn save_bounded_json(path: *mut u16, data: *mut Json, limit: usize) -> bool {
    if path.is_null() {
        return false;
    }
    unsafe { save_json(wide_units(path), PlanRef::from_raw(data), limit) }
}

/// # Safety
/// The editor must own a live, readable catalog on its UI thread.
#[no_mangle]
pub unsafe extern "C" fn catalog_save() -> bool {
    editor_available()
        && ProfileFile::Materials.save(unsafe { PlanRef::from_raw(app().catalog.get()) })
}

thread_local! {
    static IN_PREFERENCES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RESET_OPTIONS: std::cell::Cell<[bool;5]> = const { std::cell::Cell::new([false;5]) };
}

pub(crate) fn preferences_active() -> bool {
    IN_PREFERENCES.get() || template_preferences_active()
}

/// # Safety
/// The editor must own a live, readable preferences tree on its UI thread.
#[no_mangle]
pub unsafe extern "C" fn preferences_save() -> bool {
    editor_available()
        && (IN_PREFERENCES.get()
            || ProfileFile::Settings.save(unsafe { PlanRef::from_raw(app().prefs.get()) }))
}

/// # Safety
/// A non-null directory must be terminated. The editor owns all three
/// existing trees exclusively, including the right to release them.
#[no_mangle]
pub unsafe extern "C" fn preferences_init(dir: *mut u16) {
    if !editor_available() || preferences_active() {
        return;
    }
    // Copy the directory before replacing any of the editor's path buffers.
    let (prefs_path, catalog_path, templates_path) = {
        let dir = unsafe { wide_units(dir) };
        (
            ProfileFile::Settings.location(dir),
            ProfileFile::Materials.location(dir),
            ProfileFile::Templates.location(dir),
        )
    };
    app().preferences_path.set(prefs_path);
    app().catalog_path.set(catalog_path);
    app().templates_path.set(templates_path);
    let mut catalog = ProfileFile::Materials.load();
    let mut prefs = ProfileFile::Settings.load();
    let mut templates = ProfileFile::Templates.load();
    normalize_finishes(catalog.edit());
    normalize_recent(prefs.edit());
    templates.edit().require_array(c"items");
    // SAFETY: the editor acquires each complete replacement exactly once.
    // No reference into the previous profile is used during migration.
    unsafe {
        drop(app().catalog.replace(catalog.into_raw()));
        drop(app().prefs.replace(prefs.into_raw()));
        drop(app().templates.replace(templates.into_raw()));
        migrate_templates();
    }
}

fn display_preferences(prefs: PlanRef<'_>) {
    app().grid.set(prefs.option(c"showGrid", true));
    app().side.set(prefs.option(c"showSidebar", true));
    app().crosshairs.set(prefs.option(c"crosshairs", true));
    app()
        .thin_lines
        .set(!prefs.option(c"showLineWeights", true));
    app().monochrome.set(prefs.flag(c"monochrome"));
    app().ghost.set(prefs.flag(c"showBelow"));
    app().above.set(prefs.flag(c"showAbove"));
}

fn undo_capacity(prefs: PlanRef<'_>) -> i32 {
    if prefs.option(c"undoEnabled", true) {
        clamp(prefs.number(c"maxUndos", 50.), 1., 100.) as i32
    } else {
        0
    }
}

/// # Safety
/// The editor owns a valid profile and exclusive undo history.
#[no_mangle]
pub unsafe extern "C" fn preferences_apply() {
    if !editor_available() {
        return;
    }
    let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
    display_preferences(prefs);
    let limit = undo_capacity(prefs);
    unsafe { history_limit(app().doc.as_ptr(), limit) };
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
    let pos: i32 = ChoicePrompt::read(
        wide_str!("Undo History"),
        PlanRef::from_raw(rows),
        app().doc.get().current,
        wide_str!("Go to Step"),
    )
    .show(null_mut::<c_void>());
    drop(rows);
    if pos >= 0 && pos != app().doc.get().current {
        cancel_drag();
        if travel(app().doc.as_ptr(), pos - app().doc.get().current) {
            select_one(null_mut::<Json>());
            refresh();
        }
    }
}

fn preference_fields(choices: &[InspectorChoices; 2], metric: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Appearance"),
            c"contextMenus",
            wide_str!("Contextual menus"),
            CHOICE,
        )
        .options(c"show=Show Contextual Menus|twice=Click Twice to Display|off=Do Not Show");
    fields
        .add(
            wide_str!("Appearance"),
            c"wallFill",
            wide_str!("Wall fill in plan"),
            CHOICE,
        )
        .options(c"none=Layer lines only|solid=Solid fill");
    fields.add(
        wide_str!("Appearance"),
        c"monochrome",
        wide_str!("Grayscale plan"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Appearance"),
            c"showLineWeights",
            wide_str!("Show line weights"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Appearance"),
            c"showToolbars",
            wide_str!("Show toolbars"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Appearance"),
            c"menuShowIcons",
            wide_str!("Show icons in menus"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Appearance"),
            c"showStatusBar",
            wide_str!("Show status bar"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Appearance"),
            c"showSidebar",
            wide_str!("Show side windows"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Toolbars"),
            c"toolbarMode",
            wide_str!("Child tools"),
            CHOICE,
        )
        .options(c"palette=Child Tool Palette|dropdown=Drop Down");
    fields
        .add(
            wide_str!("Toolbars"),
            c"_buttonSize",
            wide_str!("Toolbar button size"),
            CHOICE,
        )
        .initial(1.)
        .items(toolbar_choices());
    fields
        .add(
            wide_str!("Dimensions"),
            c"temporaryDimensions",
            wide_str!("Show temporary dimensions"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimSeparationSnaps",
            wide_str!("Dimension line separation snaps"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Colors"),
            c"interfaceTheme",
            wide_str!("Interface theme"),
            CHOICE,
        )
        .options(c"system=Use System|light=Force Light|dark=Force Dark");
    fields
        .add(
            wide_str!("Colors"),
            c"_darkDrawing",
            wide_str!("Plan background"),
            ACTION_FIELD,
        )
        .options(c"Use dark plan colors");
    fields
        .add(
            wide_str!("Colors"),
            c"_resetDrawing",
            wide_str!("Drawing colors"),
            ACTION_FIELD,
        )
        .options(c"Reset view colors");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.planBackground",
            wide_str!("Plan background"),
            HEX_COLOR,
        )
        .options(c"#ffffff");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.selectionLine",
            wide_str!("Selection line"),
            HEX_COLOR,
        )
        .options(c"#0a64ff");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.selectionLineOpacity",
            wide_str!("Selection line opacity (%)"),
            INTEGER,
        )
        .range(100., 0., 100.);
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.selectionFill",
            wide_str!("Selection fill"),
            HEX_COLOR,
        )
        .options(c"#0a64ff");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.selectionFillOpacity",
            wide_str!("Selection fill opacity (%)"),
            INTEGER,
        )
        .range(12., 0., 100.);
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.handleFill",
            wide_str!("Handle fill"),
            HEX_COLOR,
        )
        .options(c"#ffffff");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.secondaryHandleFill",
            wide_str!("Secondary handle"),
            HEX_COLOR,
        )
        .options(c"#00b050");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.selectedEdgeHandleFill",
            wide_str!("Selected edge handle"),
            HEX_COLOR,
        )
        .options(c"#ff8c00");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.referenceGrid",
            wide_str!("Reference grid"),
            HEX_COLOR,
        )
        .options(c"#e6e6e6");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.referenceGridMajor",
            wide_str!("Major grid"),
            HEX_COLOR,
        )
        .options(c"#d0d0d0");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.reference",
            wide_str!("Reference display"),
            HEX_COLOR,
        )
        .options(c"#e05050");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.snap",
            wide_str!("Snap indicators"),
            HEX_COLOR,
        )
        .options(c"#ff00ff");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.extension",
            wide_str!("Extension lines"),
            HEX_COLOR,
        )
        .options(c"#1e78ff");
    fields
        .add(
            wide_str!("Colors"),
            c"viewColors.crosshair",
            wide_str!("Crosshairs"),
            HEX_COLOR,
        )
        .options(c"#3c78ff");
    fields
        .add(
            wide_str!("Dialogs/Side Windows"),
            c"dialogMemory",
            wide_str!("Remember size and position"),
            CHOICE,
        )
        .options(c"always=Always|session=Per Session|never=Never");
    fields.add(
        wide_str!("Dialogs/Side Windows"),
        c"dialogLastPanel",
        wide_str!("Reopen last panel visited"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Dialogs/Side Windows"),
            c"dialogPreview",
            wide_str!("Dialog previews"),
            CHOICE,
        )
        .options(c"standard=Standard|vector=Vector View");
    fields
        .add(
            wide_str!("Library Browser"),
            c"doorWindowLibrary.sumSimilar",
            wide_str!("Group matching doors and windows"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("New Plans"),
            c"newPlanUnits",
            wide_str!("New plan units"),
            CHOICE,
        )
        .options(c"imperial=U.S. units|metric=Metric");
    fields
        .add(
            wide_str!("New Plans"),
            c"defaultTemplate",
            wide_str!("U.S. template"),
            CHOICE,
        )
        .shared_items(&choices[0]);
    fields
        .add(
            wide_str!("New Plans"),
            c"defaultMetricTemplate",
            wide_str!("Metric template"),
            CHOICE,
        )
        .shared_items(&choices[1]);
    fields
        .add(
            wide_str!("New Plans"),
            c"templates.useMyDefaults",
            wide_str!("Apply My Defaults"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("New Plans"),
            c"_browseUS",
            wide_str!("U.S. template file"),
            ACTION_FIELD,
        )
        .options(c"Browse...");
    fields
        .add(
            wide_str!("New Plans"),
            c"_browseMetric",
            wide_str!("Metric template file"),
            ACTION_FIELD,
        )
        .options(c"Browse...");
    fields.add(
        wide_str!("My Defaults"),
        c"_savedDefaults",
        wide_str!("Saved defaults"),
        READ_FIELD,
    );
    fields
        .add(
            wide_str!("My Defaults"),
            c"_importMine",
            wide_str!("Import My Defaults"),
            ACTION_FIELD,
        )
        .options(c"Import...");
    fields
        .add(
            wide_str!("My Defaults"),
            c"_exportMine",
            wide_str!("Export My Defaults"),
            ACTION_FIELD,
        )
        .options(c"Export...");
    fields
        .add(
            wide_str!("My Defaults"),
            c"_forgetMine",
            wide_str!("Forget My Defaults"),
            ACTION_FIELD,
        )
        .options(c"Forget...");
    fields
        .add(
            wide_str!("General"),
            c"startup",
            wide_str!("When the program starts"),
            CHOICE,
        )
        .options(c"new=Open New Plan|last=Open Last Plan");
    fields
        .add(
            wide_str!("General"),
            c"undoEnabled",
            wide_str!("Enable Undo"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("General"),
            c"maxUndos",
            wide_str!("Maximum Undos"),
            INTEGER,
        )
        .range(50., 1., 100.);
    fields
        .add(
            wide_str!("General"),
            c"_historyNote",
            wide_str!("Undo history"),
            READ_FIELD,
        )
        .options(c"Turning Undo off clears all saved steps.");
    fields
        .add(
            wide_str!("File Management"),
            c"autosave",
            wide_str!("Save recovery copy"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("File Management"),
            c"recoveryMinutes",
            wide_str!("Auto Save every (minutes)"),
            INTEGER,
        )
        .range(10., 1., 120.);
    fields
        .add(
            wide_str!("File Management"),
            c"autoArchive",
            wide_str!("Auto Archive Files"),
            CHOICE,
        )
        .options(c"previous=Previous Save|daily=Daily|hourly=Hourly|off=Off");
    fields
        .add(
            wide_str!("File Management"),
            c"autoArchiveWarning",
            wide_str!("Auto Archive Warning"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("File Management"),
            c"autoArchiveMax",
            wide_str!("Dated backups per plan"),
            INTEGER,
        )
        .range(30., 1., 999.);
    fields
        .add(
            wide_str!("File Management"),
            c"_saveLimit",
            wide_str!("Shared archive limit"),
            READ_FIELD,
        )
        .options(c"512 files or 512 MB");
    fields
        .add(
            wide_str!("File Management"),
            c"_recoveryLimit",
            wide_str!("Recovery limit"),
            READ_FIELD,
        )
        .options(c"30 plans or 256 MB");
    fields
        .add(
            wide_str!("Coordinate System"),
            c"showGrid",
            wide_str!("Show grid"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Coordinate System"),
            c"displayGrid",
            wide_str!("Drawing grid size"),
            POSITIVE,
        )
        .range(if metric { 1000. / 25.4 } else { 48. }, 0.01, 12000.);
    fields.add(
        wide_str!("Coordinate System"),
        c"axesFixed",
        wide_str!("Fixed axes"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Coordinate System"),
            c"axesFloating",
            wide_str!("Floating axes"),
            CHECK_BOX,
        )
        .initial(1.);
    fields.add(
        wide_str!("Coordinate System"),
        c"axesOrigin",
        wide_str!("Origin"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Coordinate System"),
        c"showBelow",
        wide_str!("Show reference floor"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Coordinate System"),
        c"showAbove",
        wide_str!("Also show floor above in plan"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Edit"),
            c"crosshairs",
            wide_str!("Crosshairs"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Edit"),
            c"hotkeyPreset",
            wide_str!("Keyboard shortcuts"),
            CHOICE,
        )
        .options(c"default=Default|classic=Classic Open Architect keys");
    fields
        .add(
            wide_str!("Edit"),
            c"crosshairSize",
            wide_str!("Crosshair size (%)"),
            INTEGER,
        )
        .range(100., 1., 100.);
    fields
        .add(
            wide_str!("Edit"),
            c"handleSize",
            wide_str!("Edit handle size"),
            INTEGER,
        )
        .range(4., 1., 12.);
    fields
        .add(
            wide_str!("Edit"),
            c"startEndIndicators",
            wide_str!("Start and end indicators"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Edit"),
            c"marquee",
            wide_str!("Marquee select"),
            CHOICE,
        )
        .options(c"contained=Select Contained|intersected=Select Intersected|center=Select Center");
    fields
        .add(
            wide_str!("Snap Properties"),
            c"gridSnaps",
            wide_str!("Grid snaps"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"grid",
            wide_str!("Snap grid size"),
            POSITIVE,
        )
        .range(if metric { 10. / 25.4 } else { 1. }, 0.001, 12000.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"angleSnaps",
            wide_str!("Angle snaps"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"angleStep",
            wide_str!("Angle increment (degrees)"),
            ANGLE_VALUE,
        )
        .range(15., 0.01, 180.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"objectSnaps",
            wide_str!("Object snaps"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"stopWhenConnected",
            wide_str!("Stop when connected"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"snapRadius",
            wide_str!("Snap distance (pixels)"),
            INTEGER,
        )
        .range(12., 1., 80.);
    fields
        .add(
            wide_str!("Snap Properties"),
            c"scrollDistance",
            wide_str!("Arrow-key pan distance"),
            POSITIVE,
        )
        .range(if metric { 300. / 25.4 } else { 12. }, 0.001, 12000.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"ends",
            wide_str!("Endpoints"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"midpoints",
            wide_str!("Midpoints"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"nearest",
            wide_str!("Nearest on line"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"intersections",
            wide_str!("Intersections"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"centers",
            wide_str!("Centers"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"perpendicular",
            wide_str!("Perpendicular"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"quadrants",
            wide_str!("Circle quadrants"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Object snaps"),
            c"showSnap",
            wide_str!("Show snap marker"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Render"),
            c"lighting.autoOn",
            wide_str!("Interior lights in walk and night views"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Render"),
            c"lighting.brightness",
            wide_str!("Brightness multiplier"),
            REAL_VALUE,
        )
        .range(1., 0., 10.);
    fields
        .add(
            wide_str!("Render"),
            c"lighting.maxLights",
            wide_str!("Automatic light limit"),
            INTEGER,
        )
        .range(12., 0., 64.);
    fields.add(
        wide_str!("Reset Options"),
        c"_resetDialogs",
        wide_str!("Reset dialog positions"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Reset Options"),
        c"_resetPrefs",
        wide_str!("Reset preferences"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Reset Options"),
            c"_resetHint",
            wide_str!("Kept after reset"),
            READ_FIELD,
        )
        .options(c"Recent files, favorites, master prices, templates and catalogs");
    fields
}

struct PreferenceDraft {
    templates: [InspectorChoices; 2],
    footprint: std::cell::Cell<Option<u64>>,
    updating: std::cell::Cell<bool>,
}

const PRESET_PATHS: [&CStr; 14] = [
    c"viewColors.planBackground",
    c"viewColors.selectionLine",
    c"viewColors.selectionLineOpacity",
    c"viewColors.selectionFill",
    c"viewColors.selectionFillOpacity",
    c"viewColors.handleFill",
    c"viewColors.secondaryHandleFill",
    c"viewColors.selectedEdgeHandleFill",
    c"viewColors.referenceGrid",
    c"viewColors.referenceGridMajor",
    c"viewColors.reference",
    c"viewColors.snap",
    c"viewColors.extension",
    c"viewColors.crosshair",
];

#[derive(Default)]
struct PreferenceEffects {
    preset: bool,
    theme: bool,
    redraw: bool,
}

fn preview_fields(
    mut prefs: PlanEdit<'_>,
    mut changes: PlanEdit<'_>,
    last: &std::cell::Cell<Option<u64>>,
) -> PreferenceEffects {
    let dark = changes.view().flag(c"_darkDrawing");
    let preset = dark || changes.view().flag(c"_resetDrawing");
    if preset {
        apply_preset(prefs.reborrow(), dark);
        changes.retain_fields(|key| !key.to_bytes().starts_with(b"viewColors."));
    }
    let edits = changes.view();
    let stamp = edits.stamp(0);
    let previous = last.replace(Some(stamp));
    if previous.is_none() || !preset && previous == Some(stamp) {
        return PreferenceEffects {
            preset,
            ..Default::default()
        };
    }
    let dropdown = prefs.view().is(c"toolbarMode", c"dropdown");
    let theme = edits.has(c"interfaceTheme")
        && !prefs
            .view()
            .is(c"interfaceTheme", edits.text(c"interfaceTheme"));
    for change in edits.children() {
        if let Some(path) = change
            .key()
            .filter(|path| !path.to_bytes().starts_with(b"_"))
        {
            prefs.copy_property(path, change);
        }
    }
    if edits.has(c"_buttonSize") {
        let size = edits
            .text(c"_buttonSize")
            .to_str()
            .ok()
            .and_then(|value| value.parse::<i32>().ok())
            .unwrap_or(0);
        prefs.set_number(c"toolbarButtonSize", f64::from(size));
    }
    if dropdown != prefs.view().is(c"toolbarMode", c"dropdown") {
        let mut layout = normalized_layout(prefs.view().field(c"sideWindows"));
        show_panel(layout.edit(), P_PALETTE, dropdown);
        prefs.replace(c"sideWindows", layout);
    }
    PreferenceEffects {
        preset,
        theme,
        redraw: true,
    }
}

/// # Safety
/// Attached only to a registered Preferences inspector. The trial pins the
/// active profile until this call and all nested windows have returned.
unsafe extern "C" fn preview_preferences(h: *mut c_void, changes: *mut Json, data: *mut c_void) {
    let Some(state) = InspectorContext::<PreferenceDraft>::lookup(data) else {
        return;
    };
    let Some(ui) = InspectorUpdate::for_edit(h, changes, data) else {
        return;
    };
    if state.updating.get() || !IN_PREFERENCES.get() {
        return;
    }
    let _busy = TemporaryCell::new(&state.updating, true);
    if !unsafe { edit_template_choices(h, &ui, &state.templates) } {
        return;
    }
    // SAFETY: the editor owns its trial profile. The inspector has a
    // distinct changes tree. Finish both edits before updating Windows.
    let Some(effects) = ui.edit(|edits| {
        preview_fields(
            unsafe { PlanEdit::from_raw(app().prefs.get()) },
            edits,
            &state.footprint,
        )
    }) else {
        return;
    };
    if effects.preset {
        for path in PRESET_PATHS {
            ui.refresh(path);
        }
    }
    if !effects.redraw || !ui.active() {
        return;
    }
    if effects.theme {
        unsafe { theme_update() };
        if ui.active() {
            unsafe { theme_apply(h) };
        }
    }
    if !ui.active() {
        return;
    }
    display_preferences(unsafe { PlanRef::from_raw(app().prefs.get()) });
    app().rebuild.set(true);
    // SAFETY: the live editor owns its controls and handles nested layout.
    unsafe {
        arrange_windows();
        update_ui();
        redraw();
    }
}

fn restore_preferences(mut prefs: PlanEdit<'_>) {
    let favorites = prefs
        .view()
        .property(c"libraryBrowser.favorites")
        .duplicate();
    prefs.retain_fields(|key| {
        matches!(
            key.to_bytes(),
            b"recentFiles" | b"mainWindow" | b"estimatingMasterList"
        )
    });
    if let Some(favorites) = favorites {
        prefs.replace_property(c"libraryBrowser.favorites", Some(favorites));
    }
    prefs.set_text(c"newPlanUnits", c"imperial");
}

fn preference_copy(before: PlanRef<'_>) -> json::Owned {
    let mut preview = before.duplicate().unwrap_or_else(json::Owned::empty_object);
    let size = clamp(before.number(c"toolbarButtonSize", 20.), 16., 40.);
    let pixels = CString::new(format!("{size:.0}")).unwrap();
    preview.edit().set_text(c"_buttonSize", &pixels);
    preview
}

/// The editor owns the currently visible trial settings. This guard owns
/// the original tree. Cancellation restores its identity as well as its data.
struct PreferenceTrial {
    original: Option<json::Owned>,
    autosave: bool,
    rollback: bool,
    pending_templates: bool,
}

impl PreferenceTrial {
    /// # Safety
    /// Hold IN_PREFERENCES until this guard is dropped. Profile loading,
    /// import and nested preference sessions must respect that exclusion.
    unsafe fn begin() -> Self {
        let before = unsafe { PlanRef::from_raw(app().prefs.get()) };
        let autosave = before.option(c"autosave", true);
        let copy = preference_copy(before);
        let original = unsafe { json::Owned::take_root(app().prefs.replace(copy.into_raw())) };
        template_preferences_begin();
        Self {
            original,
            autosave,
            rollback: true,
            pending_templates: true,
        }
    }

    /// # Safety
    /// The editor, main window and active trial must still be live.
    unsafe fn finish(mut self, accepted: bool) -> bool {
        let saved = unsafe { template_preferences_end(accepted) };
        self.pending_templates = false;
        if !saved {
            unsafe {
                notice(wide_ptr!(
                    "The template library could not be saved. Preferences were left unchanged."
                ))
            };
            return false;
        }
        if !accepted {
            return false;
        }
        self.rollback = false;
        let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
        let (dialogs, reset) = (prefs.flag(c"_resetDialogs"), prefs.flag(c"_resetPrefs"));
        if dialogs {
            unsafe { reset_dialog_memory() };
        }
        if reset
            && unsafe {
                let message = wide_ptr!(
                    "Reset the application preferences? Recent plans, favorites, templates, catalogs and master prices will be kept."
                );
                native_prompt(
                    app().main.get(),
                    message,
                    wide_ptr!("Preferences"),
                    32 | 4 | 256,
                )
            } == 6
        {
            unsafe { reset_dialog_memory() };
            restore_preferences(unsafe { PlanEdit::from_raw(app().prefs.get()) });
            unsafe {
                sync_plan_display();
                dock_init();
            }
        }
        let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
        for path in [
            c"_savedDefaults",
            c"_buttonSize",
            c"_colorPreset",
            c"_resetDialogs",
            c"_resetPrefs",
        ] {
            prefs.unset(path);
        }
        if self.autosave && !prefs.view().option(c"autosave", true) {
            unsafe { recovery_close(true) };
        }
        true
    }
}

impl Drop for PreferenceTrial {
    fn drop(&mut self) {
        // SAFETY: the active trial owns the previous tree and excludes
        // other profile replacement until both restorations have finished.
        if self.pending_templates {
            unsafe { template_preferences_end(false) };
        }
        if self.rollback {
            let old = self
                .original
                .take()
                .map_or(null_mut(), json::Owned::into_raw);
            unsafe { drop(app().prefs.replace(old)) };
        }
    }
}

/// # Safety
/// Open on the editor thread with live preferences, templates and controls.
unsafe fn preferences() {
    if !editor_available() || preferences_active() {
        return;
    }
    let accepted = scoped_value(&IN_PREFERENCES, true, || {
        let (templates, metric) = unsafe {
            (
                template_choices(
                    PlanRef::from_raw(scene_library().data),
                    PlanRef::from_raw(app().templates.get()),
                ),
                plan_units(PlanRef::from_raw(plan())) >= MM,
            )
        };
        let mut fields = preference_fields(&templates, metric);
        let draft = Rc::new(PreferenceDraft {
            templates,
            footprint: std::cell::Cell::new(None),
            updating: std::cell::Cell::new(false),
        });
        let Some(registration) = InspectorContext::register(draft) else {
            return false;
        };
        let trial = unsafe { PreferenceTrial::begin() };
        // SAFETY: all refreshes read the same trial root. Replacement and
        // cleanup are excluded until the synchronous inspector returns.
        let options = Inspector {
            help: wide_ptr!(
                "Preferences apply to the program across plans. You can preview changes such as the interface colors and toolbar layout while this dialog is open."
            ),
            on_edit: Some(preview_preferences),
            context: registration.token(),
            ..Default::default()
        };
        let accepted =
            unsafe { fields.inspect_live(wide_str!("Preferences"), app().prefs.get(), options) };
        std::mem::drop(registration);
        unsafe { trial.finish(accepted) }
    });
    // SAFETY: no dialog borrows survive and the selected profile is installed.
    unsafe {
        preferences_apply();
        theme_update();
        browser_refresh(P_HISTORY, true);
        view_refresh();
    }
    app().rebuild.set(true);
    if accepted && !unsafe { preferences_save() } {
        unsafe {
            notice(wide_ptr!(
                "Preferences are in use for this session. Windows could not save them."
            ))
        };
    }
    unsafe {
        arrange_windows();
        update_ui();
        redraw();
    }
}

const units_options: &[i8; 71] = &[
    102i8, 116, 45, 105, 110, 61, 70, 101, 101, 116, 32, 97, 110, 100, 32, 105, 110, 99, 104, 101,
    115, 124, 105, 110, 61, 73, 110, 99, 104, 101, 115, 124, 109, 109, 61, 77, 105, 108, 108, 105,
    109, 101, 116, 101, 114, 115, 124, 99, 109, 61, 67, 101, 110, 116, 105, 109, 101, 116, 101,
    114, 115, 124, 109, 61, 77, 101, 116, 101, 114, 115, 0,
];
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::rc::Rc;

const ELECTRICAL_SLOTS: usize = 16;

struct DeviceField {
    slot: CString,
    path: CString,
    label: [u16; 128],
    items: json::Owned,
}

struct DeviceChoices {
    fields: Box<[DeviceField]>,
    working: RefCell<json::Owned>,
}

fn device_in<'a>(library: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
    library.field(c"items").field(key)
}

impl DeviceChoices {
    fn new(library: PlanRef<'_>, cfg: PlanRef<'_>) -> Self {
        let electrical = library.field(c"electrical");
        let fields = electrical
            .field(c"slots")
            .children()
            .take(ELECTRICAL_SLOTS)
            .map(|entry| {
                let slot = entry.at(0).as_text();
                let mut label = [0; 128];
                write_wide(&mut label, entry.at(1).as_text());
                let mut items = json::Owned::empty_array();
                for item in library
                    .field(c"items")
                    .children()
                    .filter(|item| compatible_device(*item, slot))
                {
                    let mut list = items.edit();
                    let mut row = list.append_object();
                    row.set_text(c"label", item.text(c"name"));
                    row.set_text(c"hint", item.text(c"category"));
                    row.set_text(c"id", item.id());
                }
                DeviceField {
                    slot: slot.into(),
                    path: bounded_label(&[c"electrical.library.", slot], 95),
                    label,
                    items,
                }
            })
            .collect();
        let working = cfg
            .duplicate()
            .or_else(|| electrical.field(c"defaults").duplicate())
            .unwrap_or_else(json::Owned::empty_object);
        Self {
            fields,
            working: RefCell::new(working),
        }
    }

    // The boxed field storage, terminated labels and item lists never
    // move or change while the inspector borrows its Setting records.
    fn append_fields(&self, out: &mut Vec<Setting>) {
        out.extend(self.fields.iter().map(|field| Setting {
            page: if field.slot.as_bytes().starts_with(b"light") {
                wide_ptr!("Light fixtures")
            } else {
                wide_ptr!("Outlets and switches")
            },
            label: field.label.as_ptr().cast_mut(),
            path: field.path.as_ptr().cast_mut(),
            type_: CHOICE,
            items: field.items.as_ptr().cast_mut(),
            ..Default::default()
        }));
        out.push(Setting {
            page: wide_ptr!("Light fixtures"),
            path: c"_resetElectrical".as_ptr().cast_mut(),
            label: wide_ptr!("Reset all device defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        });
    }

    fn draft(
        &self,
        current: PlanRef<'_>,
        changes: PlanRef<'_>,
        library: PlanRef<'_>,
    ) -> Option<json::Owned> {
        let mut trial = current.duplicate()?;
        for field in &self.fields {
            let value = changes.field(&field.path);
            if value.is_null() {
                continue;
            }
            let item = device_in(library, value.as_text());
            if let Some(selection) = DeviceDefault::new(&field.slot, item, PlanRef::empty()) {
                selection.apply(trial.edit());
            }
        }
        Some(trial)
    }

    fn publish(&self, trial: PlanRef<'_>, mut changes: PlanEdit<'_>) {
        for field in &self.fields {
            let id = trial.field(c"library").text(&field.slot);
            if !id.is_empty() {
                changes.set_text(&field.path, id);
            }
        }
        changes.set_flag(c"_resetElectrical", false);
    }

    fn save(&self, mut settings: PlanEdit<'_>, library: PlanRef<'_>) {
        let reset = settings.view().flag(c"_resetElectrical");
        let mut cfg = settings.field(c"electrical");
        if reset {
            let defaults = library.field(c"electrical").field(c"defaults");
            for key in [
                c"useDefaultHeights",
                c"outletHeight",
                c"switchHeight",
                c"aboveCabinet",
                c"cabinetSide",
                c"garageHeight",
                c"autoSwitches",
                c"library",
                c"libraryProps",
            ] {
                cfg.copy_field(defaults, key);
            }
        } else {
            let current = self.working.borrow();
            let working = current.view();
            if let Some(mut props) = working.field(c"libraryProps").duplicate() {
                for entry in cfg.view().field(c"library").children() {
                    let Some(slot) = entry.key() else {
                        continue;
                    };
                    if !working.field(c"library").is(slot, entry.as_text()) {
                        props.edit().unset(slot);
                    }
                }
                cfg.replace(c"libraryProps", props);
            }
        }
        settings.unset(c"_resetElectrical");
    }
}

fn editable_device(item: PlanRef<'_>) -> bool {
    item.field(c"electrical").is(c"kind", c"switch") || item.field(c"lights").count() > 0
}

fn device_draft(item: PlanRef<'_>, properties: PlanRef<'_>) -> json::Owned {
    let mut draft = json::Owned::empty_object();
    let mut target = draft.edit();
    target.set_text(c"catalogId", item.id());
    for key in [c"width", c"depth", c"height", c"elevation"] {
        target.set_number(key, item.num(key));
    }
    target.replace_object(c"props");
    let mut props = target.field(c"props");
    props.merge_from(item.field(c"defaultProps"));
    props.merge_from(properties);
    draft
}

unsafe fn edit_device_default(owner: *mut c_void, cfg: &mut json::Owned, slot: &CStr) {
    // Read all library data into the draft before dispatching another dialog.
    let id = cfg.view().field(c"library").text(slot).to_owned();
    let (switch, name, mut draft) = {
        let item = device_in(unsafe { PlanRef::from_raw(scene_library().data) }, &id);
        if !compatible_device(item, slot) || !editable_device(item) {
            return;
        }
        (
            item.field(c"electrical").is(c"kind", c"switch"),
            item.text(c"name").to_owned(),
            device_draft(item, cfg.view().field(c"libraryProps").field(slot)),
        )
    };
    let ok = if switch {
        let mut fields = [
            Setting {
                page: wide_ptr!("Default device"),
                path: c"_item".as_ptr().cast_mut(),
                label: wide_ptr!("Library object"),
                type_: READ_FIELD,
                options: name.as_ptr().cast_mut(),
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Default device"),
                path: c"autoType".as_ptr().cast_mut(),
                label: wide_ptr!("Automatic switch type"),
                type_: CHECK_BOX,
                initial: 1.,
                ..Default::default()
            },
        ];
        let mut ui = Inspector {
            title: wide_ptr!("Electrical Device Defaults"),
            target: draft.edit().field(c"props").as_mut_ptr(),
            fields: fields.as_mut_ptr(),
            count: fields.len() as i32,
            owner,
            ..Default::default()
        };
        // SAFETY: the draft owns the editable target and all labels live
        // until the modal inspector has released the field array.
        unsafe { inspect_settings(&raw mut ui) }
    } else {
        // SAFETY: light editing has exclusive access to the local draft.
        unsafe { edit_light_defaults(owner, draft.edit()) }
    };
    if ok {
        let item = device_in(unsafe { PlanRef::from_raw(scene_library().data) }, &id);
        if let Some(selection) = DeviceDefault::new(slot, item, draft.view().field(c"props")) {
            selection.apply(cfg.edit());
        }
    }
}

struct DeviceRow {
    key: CString,
    id: Option<CString>,
    group: CString,
    name: CString,
}

impl DeviceRow {
    fn from_item(key: &CStr, group: &CStr, item: PlanRef<'_>) -> Self {
        Self {
            key: key.into(),
            id: (!item.is_null()).then(|| item.id().to_owned()),
            group: group.into(),
            name: if item.is_null() {
                c"Unavailable".into()
            } else {
                item.text(c"name").into()
            },
        }
    }
}

fn device_rows(
    library: PlanRef<'_>,
    config: PlanRef<'_>,
    slot: Option<&CStr>,
    query: &[u16],
    unit: i32,
) -> Vec<DeviceRow> {
    let Some(slot) = slot else {
        let objects = config.field(c"library");
        return library
            .field(c"electrical")
            .field(c"slots")
            .children()
            .map(|entry| {
                let key = entry.at(0).as_text();
                let item = device_in(library, objects.text(key));
                DeviceRow::from_item(key, entry.at(1).as_text(), item)
            })
            .collect();
    };
    let source = AssetSource::Object;
    let mut choices: Vec<_> = library
        .field(c"items")
        .children()
        .filter(|&item| compatible_device(item, slot))
        .filter(|&item| {
            wide_content(query).is_empty()
                || source
                    .path(item)
                    .is_some_and(|path| catalog_matches(item, source, &path, query, unit))
        })
        .map(|item| DeviceRow::from_item(slot, item.text(c"category"), item))
        .collect();
    crt_sort(&mut choices, |x, y| {
        compare_names(&x.group, &y.group).then_with(|| compare_names(&x.name, &y.name))
    });
    choices
}

struct DeviceTable {
    config: json::Owned,
    slot: Option<CString>,
    selected: Option<CString>,
    rows: Vec<DeviceRow>,
    generation: u32,
    preview: CatalogPreview,
    layout: DialogLayout,
}

impl DeviceTable {
    fn new(config: json::Owned, slot: Option<&CStr>) -> Self {
        let selected = slot.map(|key| config.view().field(c"library").text(key).to_owned());
        Self {
            config,
            slot: slot.map(CStr::to_owned),
            selected,
            rows: Vec::new(),
            generation: 0,
            preview: CatalogPreview::default(),
            layout: DialogLayout::default(),
        }
    }

    fn refresh(
        &mut self,
        library: PlanRef<'_>,
        query: &[u16],
        unit: i32,
        focus: usize,
    ) -> Option<usize> {
        self.generation = self.generation.wrapping_add(1);
        self.rows = device_rows(
            library,
            self.config.view(),
            self.slot.as_deref(),
            query,
            unit,
        );
        if self.rows.is_empty() {
            return None;
        }
        if self.slot.is_some() && self.selected.is_some() {
            if let Some(index) = self.rows.iter().position(|row| row.id == self.selected) {
                return Some(index);
            }
        }
        Some(if focus < self.rows.len() { focus } else { 0 })
    }

    fn row_for(&self, tag: i64) -> Option<usize> {
        control_index(tag, self.generation, self.rows.len())
    }

    fn reset(&mut self, key: &CStr, library: PlanRef<'_>) {
        let default = library
            .field(c"electrical")
            .field(c"defaults")
            .field(c"library")
            .text(key);
        let mut cfg = self.config.edit();
        if cfg.view().field(c"library").kind() == NIL {
            cfg.replace_object(c"library");
        }
        cfg.field(c"library").set_text(key, default);
        cfg.field(c"libraryProps").unset(key);
    }

    fn finish(mut self, library: PlanRef<'_>) -> Option<json::Owned> {
        if let Some(slot) = self.slot {
            let item = device_in(library, self.selected.as_deref()?);
            let selected = DeviceDefault::new(&slot, item, PlanRef::empty())?;
            if !selected.apply(self.config.edit()) {
                return None;
            }
        }
        Some(self.config)
    }

    unsafe fn columns(&self, grid: *mut c_void) {
        let title: &[u16] = if self.slot.is_some() {
            wide_str!("Category")
        } else {
            wide_str!("Tool")
        };
        unsafe {
            list_columns(grid, [title, wide_str!("Library object")], [4, 6]);
        }
    }

    unsafe fn current(&self, grid: *mut c_void, position: Option<i32>) -> Option<usize> {
        // SAFETY: resolve only numeric tags from this list. Invalid and
        // delayed notifications do not address the new row collection.
        unsafe {
            let index =
                position.unwrap_or_else(|| SendMessageW(grid, 4096 + 12, u64::MAX, 2) as i32);
            self.row_for(list_item_tag(grid, index)?)
        }
    }

    unsafe fn update_selection(&mut self, window: DialogWindow<'_>, grid: *mut c_void) {
        let h = window.handle;
        let index = unsafe { self.current(grid, None) };
        if !window.is_live() {
            return;
        }
        self.selected = index.and_then(|i| self.rows.get(i)?.id.clone());
        self.preview = CatalogPreview::default();
        let mut name = [0; 256];
        let mut info = [0; 512];
        let mut editable = false;
        // SAFETY: re-resolve the owned id and copy the strings before
        // notifying any controls. The preview gets its own scene.
        if let Some(id) = &self.selected {
            let item = device_in(unsafe { PlanRef::from_raw(scene_library().data) }, id);
            if item.is_null() {
                self.selected = None;
            } else {
                editable = editable_device(item);
                write_wide(&mut name, item.text(c"name"));
                write_wide(&mut info, item.field(c"electrical").text(c"description"));
                unsafe {
                    self.preview.load_object(item);
                }
            }
        } else if self.rows.is_empty() {
            write_wide(
                &mut info,
                c"No compatible objects match. Try another search.",
            );
        }
        // SAFETY: the registered dialog pins the callback and the strings
        // are copied synchronously from local buffers.
        unsafe {
            for (control, enabled) in [
                (12, index.is_some()),
                (13, editable),
                (14, index.is_some()),
                (1, self.slot.is_none() || self.selected.is_some()),
            ] {
                if !window.is_live() {
                    return;
                }
                EnableWindow(GetDlgItem(h, control), i32::from(enabled));
            }
            if !window.is_live() {
                return;
            }
            SetDlgItemTextW(h, 16, name.as_mut_ptr());
            SetDlgItemTextW(h, 17, info.as_mut_ptr());
            InvalidateRect(GetDlgItem(h, 15), null_mut(), 0);
        }
    }

    unsafe fn fill(&mut self, window: DialogWindow<'_>, grid: *mut c_void, focus: usize) {
        let mut query = [0; 256];
        if self.slot.is_some() {
            unsafe {
                GetDlgItemTextW(window.handle, 11, query.as_mut_ptr(), query.len() as i32);
            }
        }
        // SAFETY: no native catalog node escapes the construction of these
        // rows. The dialog's exclusive borrow rejects nested edits.
        let focus = unsafe {
            self.refresh(
                PlanRef::from_raw(scene_library().data),
                &query,
                plan_units(PlanRef::from_raw(plan())),
                focus,
            )
        };
        if !window.is_live() {
            return;
        }
        unsafe {
            SendMessageW(grid, 11, 0, 0);
            SendMessageW(grid, 4096 + 9, 0, 0);
            let mut position = None;
            for (i, row) in self.rows.iter().enumerate() {
                if !window.is_live() {
                    return;
                }
                let Some(tag) = control_tag(self.generation, i) else {
                    break;
                };
                let mut group = [0; 256];
                let mut name = [0; 256];
                write_wide(&mut group, &row.group);
                write_wide(&mut name, &row.name);
                let shown = insert_tagged_row(grid, [&group[..], &name[..]], tag);
                if shown < 0 {
                    break;
                }
                if focus == Some(i) {
                    position = Some(shown);
                }
            }
            if let Some(i) = position {
                let mut selected = tagLVITEMW {
                    stateMask: 3,
                    state: 3,
                    ..Default::default()
                };
                SendMessageW(grid, 4096 + 43, i as u64, &raw mut selected as i64);
                SendMessageW(grid, 4096 + 67, 0, i64::from(i));
                SendMessageW(grid, 4096 + 19, i as u64, 0);
            }
            SendMessageW(grid, 11, 1, 0);
            InvalidateRect(grid, null_mut(), 1);
            if window.is_live() {
                self.update_selection(window, grid);
            }
        }
    }

    unsafe fn action(
        &mut self,
        window: DialogWindow<'_>,
        grid: *mut c_void,
        cmd: i32,
        position: Option<i32>,
    ) {
        let Some(i) = (unsafe { self.current(grid, position) }) else {
            return;
        };
        let Some(row) = self.rows.get(i) else {
            return;
        };
        if !window.is_live() {
            return;
        }
        let h = window.handle;
        if self.slot.is_some() {
            if cmd == 12 && row.id.is_some() {
                self.selected.clone_from(&row.id);
                unsafe {
                    EndDialog(h, 1);
                }
            }
            return;
        }
        let key = row.key.clone();
        // SAFETY: a second dialog takes its own private draft. It never
        // receives a row pointer or a borrow of this dialog's state.
        unsafe {
            match cmd {
                12 => {
                    let Some(trial) = self.config.view().duplicate() else {
                        return;
                    };
                    if let Some(chosen) = choose_device(h, trial, Some(&key)) {
                        self.config = chosen;
                    }
                }
                13 => edit_device_default(h, &mut self.config, &key),
                14 => self.reset(&key, PlanRef::from_raw(scene_library().data)),
                _ => return,
            }
            if window.is_live() {
                self.fill(window, grid, i);
            }
            if window.is_live() {
                SetFocus(grid);
            }
        }
    }
}

static DEVICE_ANCHORS: [DialogAnchor; 11] = [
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

unsafe fn device_message(
    d: &mut DeviceTable,
    window: DialogWindow<'_>,
    msg: u32,
    wp: u64,
    lp: i64,
) -> i64 {
    let h = window.handle;
    // SAFETY: the ticket is bound to this dialog. All control handles
    // belong to this instance, and no callback can borrow d again.
    unsafe {
        let grid = GetDlgItem(h, 10);
        if msg == 272 {
            d.layout = dialog_layout(h, &DEVICE_ANCHORS);
            let picker = d.slot.is_some();
            if picker {
                SetWindowTextW(h, wide_ptr!("Choose a Library Object"));
                for i in [12, 13, 14, 18] {
                    ShowWindow(GetDlgItem(h, i), 0);
                }
                SendDlgItemMessageW(h, 11, 197, 255, 0);
                SendDlgItemMessageW(
                    h,
                    11,
                    5376 + 1,
                    1,
                    wide_ptr!("Search compatible library objects") as i64,
                );
            } else {
                ShowWindow(GetDlgItem(h, 11), 0);
            }
            SendMessageW(grid, 4096 + 54, 0, 1 | 32 | 65536 | 16384);
            d.columns(grid);
            d.fill(window, grid, 0);
            if window.is_live() {
                SetFocus(if picker { GetDlgItem(h, 11) } else { grid });
            }
            return 0;
        }
        if resize_dialog(h, d.layout, msg, wp, lp) {
            if msg == 5 && window.is_live() {
                d.columns(grid);
            }
            return 1;
        }
        if msg == 43 && wp == 15 && lp != 0 {
            return i64::from(d.preview.draw_control(window, 15, lp));
        }
        if msg == 78 && wp == 10 && lp != 0 {
            // The notification header selects the exact Win32 payload.
            let note = lp as *const tagNMHDR;
            if (*note).hwndFrom != grid {
                return 0;
            }
            match (*note).code as i32 {
                -101 => {
                    let change = lp as *const tagNMLISTVIEW;
                    if ((*change).uNewState ^ (*change).uOldState) & 2 != 0 {
                        d.update_selection(window, grid);
                    }
                }
                -3 => d.action(
                    window,
                    grid,
                    12,
                    Some((*(lp as *const tagNMITEMACTIVATE)).iItem),
                ),
                -155 if (*(lp as *const tagLVKEYDOWN)).wVKey == 113 => {
                    d.action(window, grid, 13, None)
                }
                _ => {}
            }
            return 0;
        }
        if msg != 273 {
            return 0;
        }
        match wp as u16 as i32 {
            2 => {
                EndDialog(h, 0);
            }
            1 => {
                if d.slot.is_none()
                    || (d.selected.is_some()
                        && d.current(grid, None)
                            .and_then(|i| d.rows.get(i))
                            .is_some_and(|row| row.id == d.selected))
                {
                    EndDialog(h, 1);
                }
            }
            11 if (wp >> 16) as u16 == 768 && d.slot.is_some() => d.fill(window, grid, 0),
            cmd @ 12..=14 => d.action(window, grid, cmd, None),
            _ => return 0,
        }
        1
    }
}

unsafe fn choose_device(
    owner: *mut c_void,
    config: json::Owned,
    slot: Option<&CStr>,
) -> Option<json::Owned> {
    let table = Rc::new(RefCell::new(DeviceTable::new(config, slot)));
    let callback = table.clone();
    // SAFETY: the editor thread owns the modal dialog and its complete
    // state. Reject notifications from old windows or nested dispatch.
    let ok = unsafe {
        run_dialog(owner, 230, move |window, msg, wp, lp| {
            if !window.is_live() {
                return 0;
            }
            let Ok(mut d) = callback.try_borrow_mut() else {
                return i64::from(msg == 273);
            };
            device_message(&mut d, window, msg, wp, lp)
        })
    };
    if ok != 1 {
        return None;
    }
    let table = Rc::try_unwrap(table).ok()?.into_inner();
    table.finish(unsafe { PlanRef::from_raw(scene_library().data) })
}

unsafe fn device_table_edit(h: *mut c_void, changes: *mut Json, choices: &DeviceChoices) {
    // SAFETY: the inspector owns its change set until this edit returns.
    // Borrow it once for the initial snapshot, and only again on acceptance.
    let Ok(mut working) = choices.working.try_borrow_mut() else {
        return;
    };
    let trial = unsafe {
        let changes = PlanRef::from_raw(changes);
        if !changes.flag(c"_devices") {
            return;
        }
        choices.draft(
            working.view(),
            changes,
            PlanRef::from_raw(scene_library().data),
        )
    };
    let Some(trial) = trial else {
        return;
    };
    let Some(edited) = (unsafe { choose_device(h, trial, None) }) else {
        return;
    };
    choices.publish(edited.view(), unsafe { PlanEdit::from_raw(changes) });
    *working = edited;
}

struct SiteDefaults {
    fence: Option<CString>,
    height: f64,
    last_height: f64,
}

impl SiteDefaults {
    fn new(site: PlanRef<'_>, style: PlanRef<'_>) -> Self {
        let height = style.number(c"height", 72.);
        Self {
            fence: style.key().map(CStr::to_owned),
            height,
            last_height: site.number(c"fenceHeight", height),
        }
    }

    // Finish every edit before refreshing controls. A refresh can replace
    // any field in the change set or start another inspector callback.
    fn update(
        &mut self,
        mut changes: PlanEdit<'_>,
        site: PlanRef<'_>,
    ) -> (Option<f64>, Vec<CString>) {
        let mut refresh = Vec::new();
        if changes.view().flag(c"_resetSite") {
            for item in site.field(c"defaults").children() {
                let Some(key) = item.key() else { continue };
                let path = bounded_label(&[c"site.", key], 79);
                changes.copy_value(&path, item);
                refresh.push(path);
            }
        }
        let mut default = None;
        let style = changes.view().text(c"site.fenceStyle");
        let next = site.field(c"styles").field(style);
        if !next.is_null() && Some(style) != self.fence.as_deref() {
            self.fence = Some(style.into());
            self.height = next.num(c"height");
            default = Some(self.height);
            let value = changes.view().field(c"site.fenceHeight");
            if value.kind() != NUMBER || value.scalar_number() == self.last_height {
                changes.set_null(c"site.fenceHeight");
                refresh.push(c"site.fenceHeight".into());
            }
        }
        let height = changes.view().field(c"site.fenceHeight");
        if !height.is_null() {
            self.last_height = height.as_number(self.height);
        }
        (default, refresh)
    }
}

struct PlanDefaultsEdit {
    site: RefCell<SiteDefaults>,
    devices: DeviceChoices,
}

unsafe extern "C" fn plan_format_edit(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    // SAFETY: inspect_settings pins this context until the last callback
    // returns. The inspector and the catalog are separate trees.
    let state = unsafe { &*ctx.cast::<PlanDefaultsEdit>() };
    let (height, refresh) = unsafe {
        state.site.borrow_mut().update(
            PlanEdit::from_raw(changes),
            PlanRef::from_raw(scene_library().data).field(c"site"),
        )
    };
    if let Some(height) = height {
        inspector_number_default(h, c"site.fenceHeight", height, None);
    }
    for path in refresh {
        refresh_inspector_field(h, path.as_ptr().cast_mut());
    }
    device_table_edit(h, changes, &state.devices);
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
    let devices = DeviceChoices::new(
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(s).field(c"electrical"),
    );
    let prefix = f
        .iter()
        .position(|field| {
            !field.page.is_null() && wide_units(field.page) == wide_content(wide_str!("Wiring"))
        })
        .unwrap_or(f.len());
    let mut combined = Vec::with_capacity(f.len() + devices.fields.len() + 13);
    combined.extend_from_slice(&f[..prefix]);
    devices.append_fields(&mut combined);
    combined.extend_from_slice(&f[prefix..]);
    let layers = json::Owned::take_root(cad_layer_choices(
        PlanRef::from_raw(s)
            .field(c"cadDefaults")
            .text(c"layer")
            .as_ptr()
            .cast_mut(),
    ));
    combined.extend(cad_defaults(
        layers.as_ref().map_or(PlanRef::empty(), json::Owned::view),
    ));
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
        fields: combined.as_mut_ptr(),
        count: combined.len() as i32,
        owner: null_mut::<c_void>(),
        initial_page: page,
        defaults: plant_values,
        ..Default::default()
    };
    let mut state: PlanDefaultsEdit = PlanDefaultsEdit {
        site: RefCell::new(SiteDefaults::new(
            PlanRef::from_raw(site),
            PlanRef::from_raw(fence),
        )),
        devices,
    };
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
        state.devices.save(
            PlanEdit::from_raw(s),
            PlanRef::from_raw(scene_library().data),
        );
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

#[cfg(test)]
mod preference_tests {
    use super::*;

    fn data(bytes: &[u8]) -> json::Owned {
        json::Owned::from_bytes(bytes).unwrap()
    }

    #[test]
    fn preference_trial_restores_the_original_tree_on_exit_or_unwind() {
        let original = data(br#"{"autosave":false,"toolbarButtonSize":20}"#).into_raw();
        let old = app().prefs.replace(original);
        for unwind in [false, true] {
            let result = std::panic::catch_unwind(|| {
                scoped_value(&IN_PREFERENCES, true, || {
                    // SAFETY: this test thread owns both isolated editor roots.
                    let trial = unsafe { PreferenceTrial::begin() };
                    let preview = app().prefs.get();
                    assert_ne!(preview, original);
                    assert!(preferences_active());
                    unsafe { PlanEdit::from_raw(preview) }.set_number(c"toolbarButtonSize", 40.);
                    unsafe { preferences_init(null_mut()) };
                    assert_eq!(app().prefs.get(), preview);
                    if unwind {
                        panic!("abandon open preferences");
                    }
                    assert!(!unsafe { trial.finish(false) });
                })
            });
            assert_eq!(result.is_err(), unwind);
            assert!(!preferences_active());
            assert_eq!(app().prefs.get(), original);
            let restored = unsafe { PlanRef::from_raw(original) };
            assert_eq!(restored.num(c"toolbarButtonSize"), 20.);
            assert!(!restored.has(c"_buttonSize"));
        }
        unsafe { drop(app().prefs.replace(old)) };
    }

    #[test]
    fn preference_preview_copies_dotted_paths_once_and_skips_internal_actions() {
        let mut prefs = data(br#"{"toolbarMode":"palette"}"#);
        let mut edits = json::Owned::empty_object();
        let last = std::cell::Cell::new(None);
        assert!(!preview_fields(prefs.edit(), edits.edit(), &last).redraw);
        edits=data(br#"{"_buttonSize":"28","_resetDialogs":true,"toolbarMode":"dropdown","interfaceTheme":"dark","lighting.maxLights":17}"#);
        let effects = preview_fields(prefs.edit(), edits.edit(), &last);
        assert!(effects.redraw && effects.theme && !effects.preset);
        assert_eq!(prefs.view().num(c"toolbarButtonSize"), 28.);
        assert_eq!(prefs.view().field(c"lighting").num(c"maxLights"), 17.);
        assert!(!prefs.view().has(c"_resetDialogs"));
        assert!(!preview_fields(prefs.edit(), edits.edit(), &last).redraw);
        edits.edit().set_number(c"lighting.maxLights", 3.);
        assert_eq!(prefs.view().field(c"lighting").num(c"maxLights"), 17.);
    }

    #[test]
    fn drawing_presets_discard_only_color_overrides() {
        let mut prefs = json::Owned::empty_object();
        let mut edits=data(br##"{"_darkDrawing":true,"viewColors.selectionFill":"#abc","viewColors.custom":"#aaa","viewColorsEnabled":true,"custom":12}"##);
        let last = std::cell::Cell::new(Some(0));
        assert!(preview_fields(prefs.edit(), edits.edit(), &last).preset);
        assert_eq!(
            prefs.view().field(c"viewColors").text(c"selectionFill"),
            c"#4c9bff"
        );
        assert!(prefs.view().flag(c"viewColorsEnabled"));
        assert!(!edits.view().has(c"viewColors.custom"));
        assert_eq!(prefs.view().num(c"custom"), 12.);
        let mut reset = data(br#"{"_resetDrawing":true}"#);
        assert!(preview_fields(prefs.edit(), reset.edit(), &last).preset);
        assert!(!prefs.view().has(c"viewColors"));
    }

    #[test]
    fn preference_reset_preserves_only_the_saved_lists_and_window() {
        let mut prefs=data(br#"{"recentFiles":["a"],"mainWindow":{"left":50},"libraryBrowser":{"favorites":["x"],"expanded":true},"custom":45,"estimatingMasterList":{"x":25},"newPlanUnits":"metric"}"#);
        restore_preferences(prefs.edit());
        assert_eq!(prefs.view().count(), 5);
        assert_eq!(prefs.view().field(c"recentFiles").at(0).as_text(), c"a");
        assert_eq!(
            prefs
                .view()
                .property(c"libraryBrowser.favorites")
                .at(0)
                .as_text(),
            c"x"
        );
        assert_eq!(prefs.view().field(c"libraryBrowser").count(), 1);
        assert_eq!(prefs.view().field(c"mainWindow").num(c"left"), 50.);
        assert_eq!(prefs.view().field(c"estimatingMasterList").num(c"x"), 25.);
        assert!(prefs.view().is(c"newPlanUnits", c"imperial"));
    }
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

#[cfg(test)]
mod device_tests {
    use super::*;

    fn tree(input: &[u8]) -> json::Owned {
        json::Owned::from_bytes(input).unwrap()
    }

    #[test]
    fn profile_paths_keep_utf16_and_leave_insufficient_space_empty() {
        for (kind, name) in [
            (ProfileFile::Settings, "settings"),
            (ProfileFile::Materials, "materials"),
            (ProfileFile::Templates, "templates"),
        ] {
            let dir = r"C:\Home\設計".encode_utf16().collect::<Vec<_>>();
            let expected = format!(r"C:\Home\設計\OpenArchitect-{name}.json")
                .encode_utf16()
                .collect::<Vec<_>>();
            assert_eq!(wide_content(&kind.location(&dir)), expected);
            assert!(wide_content(&kind.location(&[])).is_empty());
            assert!(wide_content(&kind.location(&[1, 0, 3])).is_empty());
            assert!(wide_content(&kind.location(&[77; 979])).is_empty());
            assert!(!wide_content(&kind.location(&[77; 978])).is_empty());
        }
    }

    #[test]
    fn a_profile_writer_counts_escaped_bytes_and_preserves_original_number_spelling() {
        let input = br#"{"amount":3.2500,"quote":"a\"b"}"#;
        let value = tree(input);
        let out = value.view().encode_bounded(input.len()).unwrap();
        assert_eq!(out.as_bytes(), input);
        for size in [0, 1, input.len() - 1] {
            assert!(value.view().encode_bounded(size).is_none());
            assert!(!save_json(&[], value.view(), size));
        }
        assert!(save_json(&[], value.view(), input.len()));
        assert!(PlanRef::empty().encode_bounded(usize::MAX).is_none());
    }

    #[test]
    fn undo_limits_keep_the_same_defaults_and_disable_setting() {
        for (data, cap) in [
            (r#"{}"#, 50),
            (r#"{"maxUndos":0}"#, 1),
            (r#"{"maxUndos":1000}"#, 100),
            (r#"{"undoEnabled":false}"#, 0),
        ] {
            assert_eq!(undo_capacity(tree(data.as_bytes()).view()), cap);
        }
    }

    fn library() -> json::Owned {
        tree(br#"{
            "items":{
                "b":{"id":"b","name":"Bright","category":"Lighting/Ceiling","mount":"ceiling","lights":[{}]},
                "a":{"id":"a","name":"Amber","category":"Lighting/Ceiling","mount":"ceiling","lights":[{}]},
                "s":{"id":"s","name":"Switch","electrical":{"kind":"switch"},"mount":"wall"}
            },
            "electrical":{
                "slots":[["lightCeiling","Ceiling"],["switch","Switch"]],
                "defaults":{"library":{"lightCeiling":"a","switch":"s"},"libraryProps":{}}
            }
        }"#)
    }

    #[test]
    fn inspector_options_own_their_names_and_keep_stable_storage() {
        let mut out = Vec::new();
        let choices = {
            let data = library();
            let choices = DeviceChoices::new(data.view(), PlanRef::empty());
            choices.append_fields(&mut out);
            choices
        };
        assert_eq!(out.len(), 3);
        assert_eq!(out[2].type_, CHECK_BOX);
        for (field, setting) in choices.fields.iter().zip(&out) {
            assert_eq!(setting.label.cast_const(), field.label.as_ptr());
            assert_eq!(setting.path.cast_const(), field.path.as_ptr());
            assert_eq!(setting.items.cast_const(), field.items.as_ptr());
        }
        assert_eq!(choices.fields[0].items.view().count(), 2);
        assert_eq!(choices.fields[1].items.view().count(), 1);
        assert_eq!(
            choices.fields[0].path.as_c_str(),
            c"electrical.library.lightCeiling"
        );
        assert_eq!(
            wide_content(&choices.fields[0].label),
            wide_content(wide_str!("Ceiling"))
        );
    }

    #[test]
    fn draft_rejects_other_roles_and_commits_only_on_acceptance() {
        let data = library();
        let choices = DeviceChoices::new(data.view(), PlanRef::empty());
        let mut changes = tree(br#"{"electrical.library.lightCeiling":"b","electrical.library.switch":"a","_resetElectrical":true}"#);
        let draft = choices
            .draft(choices.working.borrow().view(), changes.view(), data.view())
            .unwrap();
        assert!(draft.view().field(c"library").is(c"lightCeiling", c"b"));
        assert!(draft.view().field(c"library").is(c"switch", c"s"));
        assert!(choices
            .working
            .borrow()
            .view()
            .field(c"library")
            .is(c"lightCeiling", c"a"));
        choices.publish(draft.view(), changes.edit());
        assert!(!changes.view().flag(c"_resetElectrical"));
        assert!(changes.view().is(c"electrical.library.switch", c"s"));
        let mut reset = tree(br#"{"electrical":{"library":{"lightCeiling":"b"},"curvature":0.25},"_resetElectrical":true}"#);
        choices.save(reset.edit(), data.view());
        let saved = reset.view().field(c"electrical");
        assert!(saved.field(c"library").is(c"lightCeiling", c"a"));
        assert_eq!(saved.num(c"curvature"), 0.25);
        assert!(reset.view().field(c"_resetElectrical").is_null());
    }

    #[test]
    fn a_refreshed_device_list_rejects_old_tags_and_removed_items() {
        let data = library();
        let cfg = tree(br#"{"library":{"lightCeiling":"b"}}"#);
        let mut table = DeviceTable::new(cfg, Some(c"lightCeiling"));
        assert_eq!(table.refresh(data.view(), &[], FEET, 99), Some(1));
        let tag = control_tag(table.generation, 1).unwrap();
        assert_eq!(table.row_for(tag), Some(1));
        assert_eq!(table.refresh(data.view(), &[], FEET, usize::MAX), Some(1));
        assert_eq!(table.row_for(tag), None);
        assert_eq!(
            table.row_for(control_tag(table.generation, 2).unwrap()),
            None
        );
        assert!(table.finish(PlanRef::empty()).is_none());
        assert!(control_tag(0, i32::MAX as usize).is_none());
    }

    #[test]
    fn device_properties_are_filtered_and_follow_the_same_fixture_only() {
        let data = library();
        let mut cfg = json::Owned::empty_object();
        let item = device_in(data.view(), c"a");
        let key = c"lightCeiling";
        let props =
            tree(br#"{"lumens":1234,"lightSources":[{"kelvin":2700}],"name":"Room label"}"#);
        let saved = DeviceDefault::new(key, item, props.view()).unwrap();
        std::mem::drop(props);
        assert!(saved.apply(cfg.edit()));
        assert!(DeviceDefault::new(key, item, PlanRef::empty())
            .unwrap()
            .apply(cfg.edit()));
        let p = cfg.view().field(c"libraryProps").field(key);
        assert_eq!(p.count(), 2);
        assert_eq!(p.num(c"lumens"), 1234.);
        assert_eq!(p.field(c"lightSources").at(0).num(c"kelvin"), 2700.);
        let change =
            DeviceDefault::new(key, device_in(data.view(), c"b"), PlanRef::empty()).unwrap();
        assert!(change.apply(cfg.edit()));
        assert!(cfg.view().field(c"libraryProps").field(key).is_null());
        let mut invalid = tree(br#"{"libraryProps":7}"#);
        assert!(!DeviceDefault::new(key, item, PlanRef::empty())
            .unwrap()
            .apply(invalid.edit()));
        assert!(invalid.view().field(c"library").is_null());
    }

    #[test]
    fn fence_changes_copy_defaults_and_keep_custom_heights() {
        let site = tree(br#"{"styles":{"picket":{"height":36},"privacy":{"height":72}},"defaults":{"fenceStyle":"picket","fenceHeight":36}}"#);
        let mut state = SiteDefaults::new(PlanRef::empty(), PlanRef::empty());
        let mut changes = tree(br#"{"site.fenceStyle":"picket","site.fenceHeight":72}"#);
        let (default, refresh) = state.update(changes.edit(), site.view());
        assert_eq!(default, Some(36.));
        assert_eq!(refresh, [c"site.fenceHeight".to_owned()]);
        assert_eq!(changes.view().field(c"site.fenceHeight").kind(), NIL);
        let mut custom = tree(br#"{"site.fenceStyle":"privacy","site.fenceHeight":48}"#);
        let (default, refresh) = state.update(custom.edit(), site.view());
        assert_eq!(default, Some(72.));
        assert!(refresh.is_empty());
        assert_eq!(custom.view().num(c"site.fenceHeight"), 48.);
        custom.edit().set_flag(c"_resetSite", true);
        let (default, refresh) = state.update(custom.edit(), site.view());
        assert_eq!(default, Some(36.));
        assert_eq!(refresh.len(), 2);
        assert_eq!(custom.view().num(c"site.fenceHeight"), 36.);
    }
}
