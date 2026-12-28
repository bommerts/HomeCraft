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
    static APPLYING_HISTORY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static IN_PREFERENCES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RESET_OPTIONS: std::cell::Cell<[bool;5]> = const { std::cell::Cell::new([false;5]) };
}

pub fn preferences_active() -> bool {
    IN_PREFERENCES.get() || template_preferences_active()
}

pub(crate) fn persist_preferences(prefs: PlanRef<'_>) -> bool {
    editor_available() && (IN_PREFERENCES.get() || ProfileFile::Settings.save(prefs))
}

/// # Safety
/// The editor must own a live, readable preferences tree on its UI thread.
#[no_mangle]
pub unsafe extern "C" fn preferences_save() -> bool {
    editor_available() && persist_preferences(unsafe { PlanRef::from_raw(app().prefs.get()) })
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
    normalize_update_preferences(prefs.edit());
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

fn normalize_update_preferences(mut prefs: PlanEdit<'_>) {
    // Before 0.1.2 one setting controlled both startup and daily checks.
    if !prefs.view().has(c"checkUpdatesOnStartup") {
        let enabled = prefs.view().option(c"checkForUpdates", true);
        prefs.set_flag(c"checkUpdatesOnStartup", enabled);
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

/// # Safety
/// The caller owns the active editor and its controls. Canceling a drag
/// can pump messages, so check the chosen step again before traveling.
pub(crate) unsafe fn go_to_history(position: HistoryPosition, target: i32) {
    APPLYING_HISTORY.with(|busy| {
        if busy.get() {
            return;
        }
        let _guard = TemporaryCell::new(busy, true);
        let Some(delta) = position.delta_to(target) else {
            return;
        };
        if !position.active() {
            return;
        }
        let Some(drawing) = DrawingMark::capture() else {
            return;
        };
        let view = ViewMark::capture();
        // SAFETY: no row, label or plan borrow is held across a control call.
        unsafe { cancel_drag() };
        if position.active() && drawing.current() && view.current() {
            // SAFETY: travel revalidates the cursor and replaces the tree
            // before the selection and the rest of the UI are refreshed.
            unsafe {
                if travel(app().doc.as_ptr(), delta) {
                    select_one(null_mut());
                    refresh();
                }
            }
        }
    });
}

unsafe fn history() {
    let Some(list) = HistoryList::capture() else {
        return;
    };
    let Some(drawing) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let position = list.position;
    let rows = list
        .entries
        .into_iter()
        .map(|row| {
            let hint = if row.index <= position.current {
                c"Return to this step. You can still redo later steps until you edit the plan."
            } else {
                c"Redo through this step."
            };
            ListChoice::new(&row.label, hint, row.index, true)
        })
        .collect();
    let prompt = ChoicePrompt::new(
        wide_str!("Undo History"),
        rows,
        position.current,
        wide_str!("Go to Step"),
    );
    // SAFETY: the prompt owns all strings. Only the original view may
    // honor the answer, even if a nested edit left the same cursor.
    let target = unsafe { prompt.show(null_mut()) };
    if drawing.current() && view.current() {
        unsafe { go_to_history(position, target) };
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
            wide_str!("General"),
            c"checkForUpdates",
            wide_str!("Check for updates daily"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("General"),
            c"checkUpdatesOnStartup",
            wide_str!("Check for updates on startup"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("General"),
            c"_checkUpdates",
            wide_str!("HomeCraft updates"),
            ACTION_FIELD,
        )
        .options(c"Check for Updates");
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
        .options(c"default=Default|classic=Classic HomeCraft keys");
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
    if ui.edit(|edits| edits.view().flag(c"_checkUpdates")) == Some(true) {
        // SAFETY: WM_COMMAND carries only the menu ID. No edits are borrowed.
        unsafe { SendMessageW(app().main.get(), 273, CHECK_UPDATES as u64, 0) };
        return;
    }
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
            b"recentFiles" | b"mainWindow" | b"estimatingMasterList" | b"workspaces" | b"libraryPresets"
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

const DISPLAY_UNITS: &CStr =
    c"ft-in=Feet and inches|in=Inches|mm=Millimeters|cm=Centimeters|m=Meters";
use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::rc::Rc;

const ELECTRICAL_SLOTS: usize = 16;

struct DeviceField {
    slot: CString,
    path: CString,
    label: [u16; 128],
    items: InspectorChoices,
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
                    items: InspectorChoices::new(items),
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

    fn append_fields(&self, fields: &mut InspectorFields) {
        for field in &self.fields {
            let page: &[u16] = if field.slot.as_bytes().starts_with(b"light") {
                wide_str!("Light fixtures")
            } else {
                wide_str!("Outlets and switches")
            };
            fields
                .add(page, &field.path, &field.label, CHOICE)
                .shared_items(&field.items);
        }
        fields.add(
            wide_str!("Light fixtures"),
            c"_resetElectrical",
            wide_str!("Reset all device defaults"),
            CHECK_BOX,
        );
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
    layout: DialogFrame,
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
            layout: DialogFrame::default(),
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

/// # Safety
/// The registered inspector is on the UI thread. Its host owns any nested
/// device picker. No changes or device table borrow crosses that dispatch.
unsafe fn edit_default_devices(h: *mut c_void, update: &InspectorUpdate, choices: &DeviceChoices) {
    let trial = update.edit(|changes| {
        if !changes.view().flag(c"_devices") {
            return None;
        }
        let current = choices.working.try_borrow().ok()?;
        choices.draft(current.view(), changes.view(), unsafe {
            PlanRef::from_raw(scene_library().data)
        })
    });
    let Some(Some(trial)) = trial else {
        return;
    };
    let Some(edited) = (unsafe { choose_device(h, trial, None) }) else {
        return;
    };
    let Ok(mut working) = choices.working.try_borrow_mut() else {
        return;
    };
    if update
        .edit(|changes| choices.publish(edited.view(), changes))
        .is_some()
    {
        *working = edited;
    }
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

#[derive(Clone, Copy)]
struct DisplayExample {
    metric: bool,
    units: i32,
    fraction: i32,
    decimals: i32,
}

fn display_integer(value: &CStr) -> i32 {
    value
        .to_str()
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

impl DisplayExample {
    fn read(drawing: PlanRef<'_>) -> Self {
        let (fraction, decimals) = display_precision(drawing);
        Self {
            metric: uses_metric(drawing),
            units: plan_units(drawing),
            fraction,
            decimals,
        }
    }

    fn reset(self, mut changes: PlanEdit<'_>) -> bool {
        if !changes.view().flag(c"_defaultDisplay") {
            return false;
        }
        changes.set_text(
            c"unitDisplay.units",
            if self.metric { c"mm" } else { c"ft-in" },
        );
        changes.set_text(c"_fraction", c"8");
        changes.set_text(c"_decimalPlaces", c"auto");
        true
    }

    fn units(self, changes: PlanRef<'_>) -> i32 {
        (FEET..=METERS)
            .find(|&u| changes.is(c"unitDisplay.units", unit_name(u)))
            .unwrap_or(self.units)
    }

    fn render(self, changes: PlanRef<'_>, units: i32) -> CString {
        let fraction = if changes.has(c"_fraction") {
            display_integer(changes.text(c"_fraction"))
        } else {
            self.fraction
        };
        let decimals = if !changes.has(c"_decimalPlaces") {
            self.decimals
        } else if changes.is(c"_decimalPlaces", c"auto") {
            -1
        } else {
            display_integer(changes.text(c"_decimalPlaces"))
        };
        let long = measurement_text(150.5, units, fraction, decimals);
        let short = measurement_text(4.5, units, fraction, decimals);
        CString::new(format!("{long}, {short}")).unwrap_or_default()
    }

    fn preview(self, update: &InspectorUpdate) {
        if update.edit(|changes| self.reset(changes)) == Some(true) {
            for key in [c"unitDisplay.units", c"_fraction", c"_decimalPlaces"] {
                update.refresh(key);
            }
        }
        let Some(units) = update.edit(|changes| self.units(changes.view())) else {
            return;
        };
        update.enable(c"_fraction", units < MM);
        update.enable(c"_decimalPlaces", units >= MM);
        update.edit(|mut changes| {
            let example = self.render(changes.view(), units);
            changes.set_text(c"_example", &example);
        });
        update.refresh(c"_example");
    }
}

struct PlanDefaultsEdit {
    site: RefCell<SiteDefaults>,
    devices: DeviceChoices,
    display: DisplayExample,
    dispatching: std::cell::Cell<bool>,
}

/// # Safety
/// The inspector invokes this callback synchronously on its owner thread.
/// A stale window or a retired context is ignored before reading editor data.
unsafe extern "C" fn plan_format_edit(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let Some(state) = InspectorContext::<PlanDefaultsEdit>::lookup(ctx) else {
        return;
    };
    let Some(update) = InspectorUpdate::for_edit(h, changes, ctx) else {
        return;
    };
    if state.dispatching.get() {
        return;
    }
    let _dispatch = TemporaryCell::new(&state.dispatching, true);
    let Some((height, refresh)) = update.edit(|changes| {
        let library = unsafe { PlanRef::from_raw(scene_library().data) };
        state
            .site
            .borrow_mut()
            .update(changes, library.field(c"site"))
    }) else {
        return;
    };
    if let Some(height) = height {
        inspector_number_default(h, c"site.fenceHeight", height, None);
    }
    for path in refresh {
        update.refresh(&path);
    }
    unsafe { edit_default_devices(h, &update, &state.devices) };
    state.display.preview(&update);
}

fn accept_format(mut settings: PlanEdit<'_>) {
    let fraction = settings.view().field(c"_fraction");
    let fraction = (!fraction.is_null()).then(|| display_integer(fraction.as_text()));
    let places = settings.view().field(c"_decimalPlaces");
    let places = (!places.is_null()).then(|| places.as_text().to_owned());
    let mut display = settings.ensure_object(c"unitDisplay");
    if let Some(fraction) = fraction {
        display.set_number(c"fraction", f64::from(fraction));
    }
    if let Some(places) = places {
        if places.as_c_str() == c"auto" {
            display.set_null(c"decimals");
        } else {
            display.set_number(c"decimals", f64::from(display_integer(&places)));
        }
    }
    for key in [c"_example", c"_fraction", c"_decimalPlaces"] {
        settings.unset(key);
    }
}

#[test]
fn display_edits_keep_preview_values_out_of_the_saved_settings() {
    let mut draft = json::Owned::from_bytes(
        br#"{"_defaultDisplay":true,"_fraction":"4","_decimalPlaces":"3","_example":"before"}"#,
    )
    .unwrap();
    let metric = DisplayExample {
        metric: true,
        units: FEET,
        fraction: 16,
        decimals: 2,
    };
    assert!(metric.reset(draft.edit()));
    assert_eq!(metric.units(draft.view()), MM);
    assert!(!metric.render(draft.view(), MM).is_empty());
    accept_format(draft.edit());
    assert_eq!(
        draft
            .view()
            .property(c"unitDisplay.fraction")
            .scalar_number(),
        8.
    );
    assert_eq!(draft.view().property(c"unitDisplay.decimals").kind(), NIL);
    assert!(!draft.view().has(c"_example"));
    assert!(!draft.view().has(c"_decimalPlaces"));
}

const PLANT_KEYS: [&CStr; 4] = [
    c"plantGrowthYears",
    c"plantSeason",
    c"plantRender",
    c"plantZone",
];
const WALL_KEYS: [(&CStr, &CStr); 2] = [
    (c"exteriorWallThickness", c"exteriorWallType"),
    (c"interiorWallThickness", c"interiorWallType"),
];

fn default_choices(
    drawing: PlanRef<'_>,
    devices: &DeviceChoices,
    has_saved: bool,
    height: f64,
    catalog: PlanRef<'_>,
    library: PlanRef<'_>,
) -> InspectorFields {
    let metric = uses_metric(drawing);
    let dormer = drawing.settings().field(c"roofDormerDefaults");
    let dp = default_dormer_pitch(dormer);
    let mansard = dormer.is(c"type", c"mansard");
    let types = drawing
        .field(c"wallTypes")
        .duplicate()
        .map(InspectorChoices::new);
    let terrain_materials = InspectorChoices::new(material_choices(library, catalog, drawing));
    let paving = library
        .field(c"site")
        .field(c"materials")
        .duplicate()
        .map(InspectorChoices::new);
    let mut fields = InspectorFields::default();
    fields
        .add(
            wide_str!("Plan"),
            c"_system",
            wide_str!("Plan units"),
            READ_FIELD,
        )
        .options(if metric { c"Metric" } else { c"U.S. units" });
    fields
        .add(
            wide_str!("Plan"),
            c"unitDisplay.units",
            wide_str!("Display units"),
            CHOICE,
        )
        .options(DISPLAY_UNITS);
    fields
        .add(
            wide_str!("Plan"),
            c"_fraction",
            wide_str!("Smallest fraction"),
            CHOICE,
        )
        .options(c"2=1/2 inch|4=1/4 inch|8=1/8 inch|16=1/16 inch|32=1/32 inch");
    fields
        .add(
            wide_str!("Plan"),
            c"_decimalPlaces",
            wide_str!("Decimal places"),
            CHOICE,
        )
        .options(c"auto=Automatic|0=0|1=1|2=2|3=3|4=4");
    fields.add(
        wide_str!("Plan"),
        c"_example",
        wide_str!("Example"),
        READ_FIELD,
    );
    fields
        .add(
            wide_str!("Plan"),
            c"_defaultDisplay",
            wide_str!("Display format"),
            ACTION_FIELD,
        )
        .options(c"Use plan units");
    fields
        .add(
            wide_str!("Plan"),
            c"ceilingHeight",
            wide_str!("Ceiling height"),
            POSITIVE,
        )
        .range(109.125, 1., 12000.);
    fields
        .add(
            wide_str!("Plan"),
            c"floorThickness",
            wide_str!("Floor structure"),
            POSITIVE,
        )
        .range(12.625, 0.01, 1200.);
    let field = fields.add(
        wide_str!("Walls"),
        c"exteriorWallType",
        wide_str!("Exterior wall type"),
        CHOICE,
    );
    if let Some(items) = &types {
        field.shared_items(items);
    }
    let field = fields.add(
        wide_str!("Walls"),
        c"interiorWallType",
        wide_str!("Interior wall type"),
        CHOICE,
    );
    if let Some(items) = &types {
        field.shared_items(items);
    }
    fields
        .add(
            wide_str!("Walls"),
            c"exteriorWallThickness",
            wide_str!("Exterior wall thickness"),
            POSITIVE,
        )
        .range(7.1875, 0.01, 1200.);
    fields
        .add(
            wide_str!("Walls"),
            c"interiorWallThickness",
            wide_str!("Interior wall thickness"),
            POSITIVE,
        )
        .range(4.5, 0.01, 1200.);
    fields
        .add(
            wide_str!("Walls"),
            c"autoMergeCollinearWalls",
            wide_str!("Merge straight walls"),
            CHECK_BOX,
        )
        .initial(1.);
    let field = fields
        .add(
            wide_str!("Pony walls"),
            c"ponyDefaults.lowerTypeId",
            wide_str!("Lower wall type"),
            CHOICE,
        )
        .options(c"stone-8");
    if let Some(items) = &types {
        field.shared_items(items);
    }
    fields
        .add(
            wide_str!("Pony walls"),
            c"ponyDefaults.height",
            wide_str!("Split above floor"),
            POSITIVE,
        )
        .range(36., 1., 10000.);
    fields.add(wide_str!("Pony walls"),c"ponyDefaults.align",wide_str!("Alignment"),CHOICE).options(c"main-inside=Main layer inside|main-outside=Main layer outside|interior=Interior|exterior=Exterior|center=Center");
    fields
        .add(
            wide_str!("Pony walls"),
            c"ponyDefaults.cap",
            wide_str!("Cap lower section"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.door-interior.width",
            wide_str!("Interior door width"),
            POSITIVE,
        )
        .range(32., 0.1, 1200.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.door-interior.height",
            wide_str!("Interior door height"),
            POSITIVE,
        )
        .range(80., 0.1, 1200.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.door-exterior.width",
            wide_str!("Exterior door width"),
            POSITIVE,
        )
        .range(36., 0.1, 1200.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.door-exterior.height",
            wide_str!("Exterior door height"),
            POSITIVE,
        )
        .range(80., 0.1, 1200.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.window.width",
            wide_str!("Window width"),
            POSITIVE,
        )
        .range(36., 0.1, 1200.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.window.height",
            wide_str!("Window height"),
            POSITIVE,
        )
        .range(48., 0.1, 1200.);
    fields
        .add(
            wide_str!("Doors and windows"),
            c"openingDefaults.window.sill",
            wide_str!("Window sill"),
            DISTANCE,
        )
        .range(32., 0., 1200.);
    fields
        .add(
            wide_str!("Schedule labels"),
            c"scheduleLabels.door.format",
            wide_str!("Door labels"),
            CHOICE,
        )
        .options(c"both=Callout and label|label=Label only|callout=Callout only");
    fields
        .add(
            wide_str!("Schedule labels"),
            c"scheduleLabels.door.prefix",
            wide_str!("Door prefix"),
            LABEL,
        )
        .options(c"D");
    fields
        .add(
            wide_str!("Schedule labels"),
            c"scheduleLabels.door.start",
            wide_str!("First door number"),
            INTEGER,
        )
        .range(1., 0., 999999.);
    fields
        .add(
            wide_str!("Schedule labels"),
            c"scheduleLabels.window.format",
            wide_str!("Window labels"),
            CHOICE,
        )
        .options(c"both=Callout and label|label=Label only|callout=Callout only");
    fields
        .add(
            wide_str!("Schedule labels"),
            c"scheduleLabels.window.prefix",
            wide_str!("Window prefix"),
            LABEL,
        )
        .options(c"W");
    fields
        .add(
            wide_str!("Schedule labels"),
            c"scheduleLabels.window.start",
            wide_str!("First window number"),
            INTEGER,
        )
        .range(1., 0., 999999.);
    fields
        .add(
            wide_str!("Room labels"),
            c"roomLabels.name",
            wide_str!("Name"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Room labels"),
            c"roomLabels.dims",
            wide_str!("Dimensions"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Room labels"),
            c"roomLabels.area",
            wide_str!("Area"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Room labels"),
            c"roomLabels.areaKind",
            wide_str!("Measure to"),
            CHOICE,
        )
        .options(c"interior=Interior|standard=Standard");
    fields
        .add(
            wide_str!("Room labels"),
            c"roomLabels.size",
            wide_str!("Text height"),
            POSITIVE,
        )
        .range(9., 0.1, 120.);
    fields.add(
        wide_str!("Room labels"),
        c"roomLabels.uppercase",
        wide_str!("Uppercase names"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Room labels"),
            c"roomLabels.unspecified",
            wide_str!("Unnamed rooms"),
            CHOICE,
        )
        .options(c"none=Hide|size=Show size only");
    fields
        .add(
            wide_str!("Roof"),
            c"roofPitch",
            wide_str!("Pitch"),
            ROOF_PITCH,
        )
        .range(6., 0., 120.);
    fields.add(
        wide_str!("Roof"),
        c"roofPitchDegrees",
        wide_str!("Pitch in degrees"),
        CHECK_BOX,
    );
    fields.add(
        wide_str!("Roof"),
        c"autoRoof",
        wide_str!("Auto rebuild roofs"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Roof"),
            c"eaveOverhang",
            wide_str!("Eave overhang"),
            DISTANCE,
        )
        .range(18., 0., 1200.);
    fields
        .add(
            wide_str!("Roof"),
            c"gableOverhang",
            wide_str!("Gable overhang"),
            DISTANCE,
        )
        .range(12., 0., 1200.);
    fields
        .add(
            wide_str!("Roof"),
            c"roofThickness",
            wide_str!("Thickness"),
            POSITIVE,
        )
        .range(8.75, 0.01, 1200.);
    fields
        .add(
            wide_str!("Roof"),
            c"rafterDepth",
            wide_str!("Rafter depth"),
            POSITIVE,
        )
        .range(7.25, 0.01, 1200.);
    fields
        .add(
            wide_str!("Roof"),
            c"roofFraming",
            wide_str!("Framing"),
            CHOICE,
        )
        .options(c"rafters=Rafters|trusses=Trusses");
    fields
        .add(
            wide_str!("Roof"),
            c"fasciaHeight",
            wide_str!("Fascia height"),
            DISTANCE,
        )
        .range(7.25, 0., 120.);
    fields
        .add(wide_str!("Roof"), c"soffit", wide_str!("Soffit"), CHOICE)
        .options(c"boxed=Boxed|sloped=Sloped|open=Open");
    fields
        .add(
            wide_str!("Roof"),
            c"gutters",
            wide_str!("Gutters"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.type",
            wide_str!("Roof style"),
            CHOICE,
        )
        .options(c"gable=Gable|hip=Hip|shed=Shed|gambrel=Gambrel|mansard=Mansard|barrel=Barrel");
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.width",
            wide_str!("Width"),
            POSITIVE,
        )
        .range(66., 24., 360.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.wallHeight",
            wide_str!("Wall height"),
            POSITIVE,
        )
        .range(48., 18., 144.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.pitch",
            wide_str!("Pitch"),
            ROOF_PITCH,
        )
        .range(dp, 0.5, 24.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.upperPitch",
            wide_str!("Upper pitch"),
            ROOF_PITCH,
        )
        .range(if mansard { 4. } else { 5. }, 0.5, 24.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.inFromEave",
            wide_str!("In from eave"),
            POSITIVE,
        )
        .range(if mansard { 14. } else { 18. }, 2., 120.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.overhang",
            wide_str!("Overhang"),
            DISTANCE,
        )
        .range(6., 0., 36.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.windowWidth",
            wide_str!("Window width"),
            DISTANCE,
        )
        .range(36., 0., 240.);
    fields
        .add(
            wide_str!("Dormer"),
            c"roofDormerDefaults.windowHeight",
            wide_str!("Window height"),
            DISTANCE,
        )
        .range(30., 0., 120.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.textSize",
            wide_str!("Text height"),
            POSITIVE,
        )
        .range(6., 0.1, 120.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.arrow",
            wide_str!("End marks"),
            CHOICE,
        )
        .options(c"tick=Tick|arrow=Arrow|dot=Dot|none=None");
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.arrowSize",
            wide_str!("End mark size (0 = auto)"),
            DISTANCE,
        )
        .range(0., 0., 120.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.extGap",
            wide_str!("Extension gap"),
            DISTANCE,
        )
        .range(3., 0., 1200.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.extOver",
            wide_str!("Extension beyond line"),
            DISTANCE,
        )
        .range(3., 0., 1200.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.firstOffset",
            wide_str!("First line offset"),
            POSITIVE,
        )
        .range(40., 1., 1200.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.separation",
            wide_str!("Line separation"),
            POSITIVE,
        )
        .range(20., 1., 1200.);
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.color",
            wide_str!("Line color (#RRGGBB)"),
            HEX_COLOR,
        )
        .options(c"#22211e");
    fields
        .add(
            wide_str!("Dimensions"),
            c"dimStyle.weight",
            wide_str!("Weight"),
            REAL_VALUE,
        )
        .range(0.75, 0.01, 20.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.useDefaultHeights",
            wide_str!("Use default heights"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.outletHeight",
            wide_str!("Outlet height"),
            DISTANCE,
        )
        .range(14., 2., 120.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.switchHeight",
            wide_str!("Switch height"),
            DISTANCE,
        )
        .range(48., 2., 120.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.aboveCabinet",
            wide_str!("Above cabinet"),
            DISTANCE,
        )
        .range(6., 0., 60.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.cabinetSide",
            wide_str!("Cabinet side"),
            DISTANCE,
        )
        .range(32., 2., 96.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.garageHeight",
            wide_str!("Garage outlet"),
            DISTANCE,
        )
        .range(48., 2., 120.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.autoSwitches",
            wide_str!("Automatic switches"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Electrical"),
            c"electrical.showLabels",
            wide_str!("Show labels"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Electrical"),
            c"_devices",
            wide_str!("Default library objects"),
            ACTION_FIELD,
        )
        .options(c"Choose and Edit...");
    devices.append_fields(&mut fields);
    fields
        .add(
            wide_str!("Wiring"),
            c"electrical.curvature",
            wide_str!("Curvature"),
            REAL_VALUE,
        )
        .range(0.2, 0., 1.);
    fields
        .add(
            wide_str!("Wiring"),
            c"electrical.lineStyle",
            wide_str!("Line style"),
            CHOICE,
        )
        .options(c"dashed=Dashed|dotted=Dotted|solid=Solid");
    fields
        .add(
            wide_str!("Wiring"),
            c"electrical.lineColor",
            wide_str!("Wire color (#RRGGBB)"),
            HEX_COLOR,
        )
        .options(c"#3a3732");
    fields
        .add(
            wide_str!("Framing"),
            c"studSpacing",
            wide_str!("Stud spacing"),
            POSITIVE,
        )
        .range(16., 8., 48.);
    fields
        .add(
            wide_str!("Framing"),
            c"joistSpacing",
            wide_str!("Joist spacing"),
            POSITIVE,
        )
        .range(16., 8., 48.);
    fields
        .add(
            wide_str!("Framing"),
            c"rafterSpacing",
            wide_str!("Rafter spacing"),
            POSITIVE,
        )
        .range(24., 8., 48.);
    fields
        .add(
            wide_str!("Framing"),
            c"topPlates",
            wide_str!("Top plates"),
            INTEGER,
        )
        .range(2., 1., 3.);
    fields
        .add(
            wide_str!("Framing"),
            c"bottomPlates",
            wide_str!("Bottom plates"),
            INTEGER,
        )
        .range(1., 1., 2.);
    fields
        .add(
            wide_str!("Framing"),
            c"headerPlies",
            wide_str!("Header plies"),
            INTEGER,
        )
        .range(2., 1., 4.);
    fields
        .add(
            wide_str!("Framing"),
            c"rimJoists",
            wide_str!("Rim joists"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Framing"),
            c"midspanBlocking",
            wide_str!("Midspan blocking"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Framing"),
            c"collarTies",
            wide_str!("Collar ties"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Site"),
            c"latitude",
            wide_str!("Latitude"),
            REAL_VALUE,
        )
        .range(39.1, -90., 90.);
    fields
        .add(
            wide_str!("Site"),
            c"longitude",
            wide_str!("Longitude"),
            REAL_VALUE,
        )
        .range(-94.6, -180., 180.);
    fields
        .add(
            wide_str!("Site"),
            c"northAngle",
            wide_str!("North angle (degrees)"),
            REAL_VALUE,
        )
        .range(0., -360., 360.);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.terrainMaterial",
            wide_str!("Surface material"),
            CHOICE,
        )
        .shared_items(&terrain_materials);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.skirtMaterial",
            wide_str!("Skirt material"),
            CHOICE,
        )
        .shared_items(&terrain_materials);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.skirt",
            wide_str!("Skirt thickness"),
            POSITIVE,
        )
        .range(24., 1., 360.);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.pad",
            wide_str!("Flatten building pad"),
            CHECK_BOX,
        )
        .initial(1.);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.padMargin",
            wide_str!("Pad margin"),
            DISTANCE,
        )
        .range(60., 0., 600.);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.terrainWallHeight",
            wide_str!("Terrain wall height"),
            POSITIVE,
        )
        .range(60., 1., 12000.);
    fields
        .add(
            wide_str!("Terrain"),
            c"site.curbHeight",
            wide_str!("Terrain curb height"),
            POSITIVE,
        )
        .range(6., 1., 12000.);
    fields
        .add(
            wide_str!("Terrain"),
            c"_resetSite",
            wide_str!("Terrain and site defaults"),
            ACTION_FIELD,
        )
        .options(c"Reset all");
    fields
        .add(
            wide_str!("Terrain modifiers"),
            c"site.hillHeight",
            wide_str!("Hill height"),
            POSITIVE,
        )
        .range(48., 1., 12000.);
    fields
        .add(
            wide_str!("Terrain modifiers"),
            c"site.valleyDepth",
            wide_str!("Valley depth"),
            POSITIVE,
        )
        .range(48., 1., 12000.);
    fields
        .add(
            wide_str!("Terrain modifiers"),
            c"site.raisedHeight",
            wide_str!("Raised region height"),
            POSITIVE,
        )
        .range(24., 1., 12000.);
    fields
        .add(
            wide_str!("Terrain modifiers"),
            c"site.loweredDepth",
            wide_str!("Lowered region depth"),
            POSITIVE,
        )
        .range(24., 1., 12000.);
    fields
        .add(
            wide_str!("Driveways"),
            c"site.drivewayWidth",
            wide_str!("Width"),
            POSITIVE,
        )
        .range(144., 24., 600.);
    let field = fields.add(
        wide_str!("Driveways"),
        c"site.drivewayMaterial",
        wide_str!("Material"),
        CHOICE,
    );
    if let Some(items) = &paving {
        field.shared_items(items);
    }
    fields
        .add(
            wide_str!("Driveways"),
            c"site.drivewayThickness",
            wide_str!("Thickness"),
            POSITIVE,
        )
        .range(4., 1., 24.);
    fields.add(
        wide_str!("Driveways"),
        c"site.drivewayCurb",
        wide_str!("Curbs"),
        CHECK_BOX,
    );
    fields
        .add(
            wide_str!("Sidewalks"),
            c"site.sidewalkWidth",
            wide_str!("Width"),
            POSITIVE,
        )
        .range(48., 12., 240.);
    let field = fields.add(
        wide_str!("Sidewalks"),
        c"site.sidewalkMaterial",
        wide_str!("Material"),
        CHOICE,
    );
    if let Some(items) = &paving {
        field.shared_items(items);
    }
    fields
        .add(
            wide_str!("Sidewalks"),
            c"site.sidewalkThickness",
            wide_str!("Thickness"),
            POSITIVE,
        )
        .range(4., 1., 12.);
    fields
        .add(
            wide_str!("Sidewalks"),
            c"site.pathWidth",
            wide_str!("Garden path width"),
            POSITIVE,
        )
        .range(36., 12., 240.);
    fields
        .add(
            wide_str!("Sidewalks"),
            c"site.pavingThickness",
            wide_str!("Garden path thickness"),
            POSITIVE,
        )
        .range(4., 1., 12.);
    fields
        .add(
            wide_str!("Fencing"),
            c"site.fenceStyle",
            wide_str!("Style"),
            CHOICE,
        )
        .options(fixed_cstr(&fence_styles));
    fields
        .add(
            wide_str!("Fencing"),
            c"site.fenceHeight",
            wide_str!("Height"),
            POSITIVE,
        )
        .range(height, 12., 144.);
    fields
        .add(
            wide_str!("Fencing"),
            c"site.postSpacing",
            wide_str!("Maximum post spacing"),
            POSITIVE,
        )
        .range(96., 24., 192.);
    fields
        .add(
            wide_str!("Plants"),
            c"plantGrowthYears",
            wide_str!("Age of new plants"),
            INTEGER,
        )
        .range(5., 0., 20.);
    fields
        .add(
            wide_str!("Plants"),
            c"plantSeason",
            wide_str!("Season shown"),
            CHOICE,
        )
        .options(c"growing=Growing season|spring=Spring|summer=Summer|fall=Fall|winter=Winter");
    fields
        .add(
            wide_str!("Plants"),
            c"plantRender",
            wide_str!("Place new plants as"),
            CHOICE,
        )
        .options(c"3d=3D plant|image=Plant image");
    fields
        .add(
            wide_str!("Plants"),
            c"plantZone",
            wide_str!("Hardiness zone (0 for none)"),
            INTEGER,
        )
        .range(0., 0., 13.);
    fields
        .add(
            wide_str!("Reset Settings"),
            c"_restore",
            wide_str!("Apply when I click OK"),
            CHOICE,
        )
        .options(if has_saved {
            c"keep=Keep my edits|mine=Reset to My Defaults|factory=Reset to factory defaults"
        } else {
            c"keep=Keep my edits|factory=Reset to factory defaults"
        });
    fields
        .add(
            wide_str!("Reset Settings"),
            c"_scope",
            wide_str!("Reset applies to"),
            READ_FIELD,
        )
        .options(c"This plan's default settings.");
    let current = drawing.settings().field(c"cadDefaults").text(c"layer");
    append_cad_defaults(&mut fields, cad_layers(library, drawing, current));
    fields
}

fn plant_defaults(drawing: PlanRef<'_>, site: json::Owned, display: DisplayExample) -> json::Owned {
    let mut values = json::Owned::empty_object();
    let mut defaults = values.edit();
    defaults.replace(c"site", site);
    for key in PLANT_KEYS {
        defaults.copy_field(drawing, key);
    }
    defaults.set_text(c"_fraction", &decimal_key(f64::from(display.fraction)));
    let decimals = decimal_key(f64::from(display.decimals));
    defaults.set_text(
        c"_decimalPlaces",
        if display.decimals < 0 {
            c"auto"
        } else {
            &decimals
        },
    );
    values
}

fn save_plant_defaults(mut drawing: PlanEdit<'_>) {
    for key in PLANT_KEYS {
        let value = drawing.view().settings().field(key);
        if value.is_null() {
            continue;
        }
        if key == c"plantZone" {
            reset_plant_search();
        }
        if key == c"plantSeason" && value.as_text() == c"growing"
            || key == c"plantRender" && value.as_text() == c"3d"
            || key == c"plantZone" && drawing.view().settings().num(key) == 0.
        {
            drawing.unset(key);
        } else if let Some(next) = value.duplicate() {
            drawing.replace(key, next);
        }
        drawing.field(c"settings").unset(key);
    }
}

/// Preserve the original width if the plan has no slot for a resized type.
fn save_wall_defaults(mut drawing: PlanEdit<'_>, before: [f64; 2]) -> usize {
    let mut rejected = 0;
    for ((thickness, key), old) in WALL_KEYS.into_iter().zip(before) {
        let settings = drawing.view().settings();
        let width = settings.num(thickness);
        if (width - old).abs() <= 0.001 {
            continue;
        }
        let current = drawing
            .view()
            .field(c"wallTypes")
            .id_index(settings.text(key));
        if let Some(index) = current.and_then(|i| resize_wall_type(drawing.reborrow(), i, width)) {
            let (mut settings, types) = drawing.field_with(c"settings", c"wallTypes");
            settings.set_text(key, types.at(index).id());
        } else {
            drawing.field(c"settings").set_number(thickness, old);
            rejected += 1;
        }
    }
    rejected
}

fn defaults_stamp(drawing: PlanRef<'_>, templates: PlanRef<'_>) -> u64 {
    [
        c"settings",
        c"units",
        c"wallTypes",
        c"userLayers",
        c"customMaterials",
    ]
    .into_iter()
    .chain(PLANT_KEYS)
    .fold(
        templates.field(template_units(drawing)).stamp(0),
        |stamp, key| drawing.field(key).stamp(stamp),
    )
}

/// This inspector only assigns properties. Reuse existing groups and
/// untouched values, including arrays shared with native settings tools.
fn write_setting_values(mut current: PlanEdit<'_>, draft: PlanRef<'_>) {
    for value in draft.children() {
        let Some(key) = value.key() else {
            continue;
        };
        let prior = current.view().field(key);
        if value.kind() == OBJECT && prior.kind() == OBJECT {
            write_setting_values(current.field(key), value);
        } else if !same_data(prior, value) {
            current.copy_value(key, value);
        }
    }
}

#[test]
fn publishing_plan_settings_reuses_groups_and_untouched_values() {
    let mut live =
        json::Owned::from_bytes(br#"{"electrical":{"number":1,"items":[1,2]}}"#).unwrap();
    let mut draft = live.view().duplicate().unwrap();
    let group = live.view().field(c"electrical");
    let items = group.field(c"items").as_ptr();
    let id = group.as_ptr();
    draft.edit().field(c"electrical").set_number(c"number", 2.);
    draft.edit().set_flag(c"changed", true);
    write_setting_values(live.edit(), draft.view());
    let group = live.view().field(c"electrical");
    assert_eq!(group.as_ptr(), id);
    assert_eq!(group.field(c"items").as_ptr(), items);
    assert_eq!(group.num(c"number"), 2.);
    assert!(live.view().flag(c"changed"));
}

struct DefaultForm {
    draft: json::Owned,
    defaults: json::Owned,
    fields: InspectorFields,
    state: Rc<PlanDefaultsEdit>,
    stamp: u64,
    widths: [f64; 2],
    pitch: (f64, f64),
}

impl DefaultForm {
    fn prepare(
        drawing: PlanRef<'_>,
        templates: PlanRef<'_>,
        catalog: PlanRef<'_>,
        library: PlanRef<'_>,
    ) -> Option<Self> {
        let settings = drawing.settings();
        let draft = settings.duplicate()?;
        let stamp = defaults_stamp(drawing, templates);
        let widths = WALL_KEYS.map(|(key, _)| settings.num(key));
        let dormer = settings.field(c"roofDormerDefaults");
        let slope = default_dormer_pitch(dormer);
        let pitch = (slope, dormer.number(c"pitch", slope));
        let site = site_preferences(drawing, library.field(c"site"));
        let fence = library
            .field(c"site")
            .field(c"styles")
            .field(site.view().text(c"fenceStyle"));
        let site_values = SiteDefaults::new(site.view(), fence);
        let devices = DeviceChoices::new(library, settings.field(c"electrical"));
        let fields = default_choices(
            drawing,
            &devices,
            templates.has(template_units(drawing)),
            site_values.height,
            catalog,
            library,
        );
        let display = DisplayExample::read(drawing);
        let defaults = plant_defaults(drawing, site, display);
        let state = Rc::new(PlanDefaultsEdit {
            site: RefCell::new(site_values),
            devices,
            display,
            dispatching: std::cell::Cell::new(false),
        });
        Some(Self {
            draft,
            defaults,
            fields,
            state,
            stamp,
            widths,
            pitch,
        })
    }

    /// # Safety
    /// Run on the active editor thread. The form owns the target and every
    /// choice list. The token expires when this dispatch returns.
    unsafe fn show(&mut self, page: Option<&[u16]>) -> bool {
        let Some(context) = InspectorContext::register(self.state.clone()) else {
            return false;
        };
        let mut page = page.map(|text| {
            wide_content(text)
                .iter()
                .copied()
                .chain([0])
                .collect::<Vec<_>>()
        });
        let options = Inspector {
            initial_page: page.as_mut().map_or(null_mut(), Vec::as_mut_ptr),
            defaults: self.defaults.as_mut_ptr(),
            context: context.token(),
            on_edit: Some(plan_format_edit),
            ..Inspector::default()
        };
        unsafe {
            self.fields
                .edit_using(wide_str!("Default Settings"), &mut self.draft, options)
        }
    }

    fn apply(
        self,
        mut drawing: PlanEdit<'_>,
        templates: PlanRef<'_>,
        prefs: PlanRef<'_>,
        library: PlanRef<'_>,
    ) -> Option<usize> {
        if defaults_stamp(drawing.view(), templates) != self.stamp {
            return None;
        }
        write_setting_values(drawing.field(c"settings"), self.draft.view());
        save_plant_defaults(drawing.reborrow());
        accept_format(drawing.field(c"settings"));
        normalize_display(&mut drawing, prefs);
        self.state.devices.save(drawing.field(c"settings"), library);
        adjust_dormer_pitch(
            drawing.field(c"settings").field(c"roofDormerDefaults"),
            self.pitch.0,
            self.pitch.1,
        );
        let rejected = save_wall_defaults(drawing.reborrow(), self.widths);
        let restore = drawing.view().settings().text(c"_restore");
        if matches!(restore.to_bytes(), b"mine" | b"factory") {
            let mine = restore == c"mine";
            restore_settings(drawing.reborrow(), library, templates, mine);
        }
        let mut settings = drawing.field(c"settings");
        settings.unset(c"_restore");
        if settings.view().has(c"roomLabels") {
            settings.field(c"roomLabels").set_number(c"rev", 2.);
        }
        Some(rejected)
    }
}

/// # Safety
/// The editor owns the current drawing, library and profiles. A non-null
/// page is a readable terminated string until the dialog opens.
#[no_mangle]
pub unsafe extern "C" fn plan_defaults(page: *mut u16) {
    let Some(mark) = DrawingMark::capture() else {
        return;
    };
    let _guard = EditorGuard::enter();
    let Some(mut form) = (unsafe {
        DefaultForm::prepare(
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(app().catalog.get()),
            PlanRef::from_raw(scene_library().data),
        )
    }) else {
        return;
    };
    let page = (!page.is_null()).then(|| unsafe { wide_units(page) }.to_vec());
    if !unsafe { form.show(page.as_deref()) } || !mark.current() {
        return;
    }
    // No editor or window call occurs during publication. All trees are
    // reacquired after the modal loop and before inspecting their contents.
    let Some(rejected) = (unsafe {
        form.apply(
            PlanEdit::from_raw(plan()),
            PlanRef::from_raw(app().templates.get()),
            PlanRef::from_raw(app().prefs.get()),
            PlanRef::from_raw(scene_library().data),
        )
    }) else {
        return;
    };
    unsafe { changed(true) };
    for _ in 0..rejected {
        unsafe {
            notice(wide_ptr!("Choose an existing wall type. The plan has reached the limit for automatically sized types."))
        };
    }
}

fn collection_label(key: &std::ffi::CStr) -> std::ffi::CString {
    let mut label = Vec::with_capacity(key.count_bytes().min(255));
    for &c in key.to_bytes() {
        if label.len() >= 254 {
            break;
        }
        if !label.is_empty() && c.is_ascii_uppercase() {
            label.push(b' ')
        }
        label.push(if label.is_empty() {
            c.to_ascii_uppercase()
        } else {
            c
        });
    }
    std::ffi::CString::new(label).unwrap_or_default()
}

fn file_details(
    drawing: PlanRef<'_>,
    path: &DrawingPath,
    bytes: usize,
    dirty: bool,
) -> json::Owned {
    let mut table = report_data(c"File Information", [c"Property", c"Value"], 2);
    let mut rows = table.edit().into_field(c"rows");
    let mut add = |label: &std::ffi::CStr, value: &std::ffi::CStr| {
        let mut row = json::Owned::empty_array();
        row.edit().append_owned(json::Owned::text(label));
        row.edit().append_owned(json::Owned::text(value));
        rows.append_owned(row);
    };
    let name = if path.is_empty() {
        c"Untitled".to_owned()
    } else {
        std::ffi::CString::new(String::from_utf16_lossy(path.units())).unwrap_or_default()
    };
    add(c"File", &name);
    let size = if bytes > 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.)
    } else {
        format!("{} KB", ((bytes + 512) / 1024).max(1))
    };
    add(c"Size", &std::ffi::CString::new(size).unwrap_or_default());
    add(c"Unsaved changes", if dirty { c"Yes" } else { c"No" });
    for items in drawing
        .children()
        .filter(|row| row.kind() == ARRAY && row.count() > 0)
    {
        let Some(key) = items.key() else { continue };
        let count = std::ffi::CString::new(items.count().to_string()).unwrap_or_default();
        add(&collection_label(key), &count);
    }
    table
}

/// # Safety
/// Read history and the drawing on their owner thread. Only a private
/// report is lent to the modal display.
unsafe fn file_information() {
    let doc = app().doc.get();
    let path = DrawingPath::current(&app());
    let table = file_details(
        unsafe { PlanRef::from_raw(doc.plan) },
        &path,
        unsafe { doc.committed_size() },
        doc.unsaved(),
    );
    unsafe { show_owned_report(table) }
}

#[test]
fn file_details_own_their_values_and_keep_the_size_thresholds() {
    let source = json::Owned::from_bytes(br#"{"roomTags":[{},{}],"walls":[],"floor":3}"#).unwrap();
    let path = DrawingPath::new(&"C:\\設計.house".encode_utf16().collect::<Vec<_>>()).unwrap();
    let table = file_details(source.view(), &path, 1024 * 1024, true);
    std::mem::drop(source);
    let rows = table.view().field(c"rows");
    assert_eq!(rows.count(), 4);
    assert_eq!(
        rows.at(0).at(1).as_text().to_bytes(),
        "C:\\設計.house".as_bytes()
    );
    assert_eq!(rows.at(1).at(1).as_text(), c"1024 KB");
    assert_eq!(rows.at(2).at(1).as_text(), c"Yes");
    assert_eq!(rows.at(3).at(0).as_text(), c"Room Tags");
    assert_eq!(rows.at(3).at(1).as_text(), c"2");
    for (size, label) in [
        (0, c"1 KB"),
        (1535, c"1 KB"),
        (1536, c"2 KB"),
        (1048577, c"1.0 MB"),
    ] {
        let table = file_details(PlanRef::empty(), &DrawingPath::default(), size, false);
        let rows = table.view().field(c"rows");
        assert_eq!(rows.at(0).at(1).as_text(), c"Untitled");
        assert_eq!(rows.at(1).at(1).as_text(), label);
    }
    let limit = std::ffi::CString::new("X".repeat(10000)).unwrap();
    assert_eq!(collection_label(&limit).count_bytes(), 255);
}

/// # Safety
/// The live editor owns its drawing on this thread. The title block
/// dialog checks document identity and contents across nested commands.
unsafe fn plan_info(options: bool) {
    let path = c"layout.titleBlock";
    let original = unsafe { PlanRef::from_raw(plan()) }.property(path);
    let stamp = original.stamp(0);
    let present = !original.is_null();
    let mut draft = if original.kind() == OBJECT {
        original.duplicate()
    } else {
        None
    }
    .unwrap_or_else(json::Owned::empty_object);
    if !unsafe { edit_project_info(app().main.get(), &mut draft, options) }
        || draft.view().stamp(0) == stamp
        || (!present && draft.view().count() == 0)
    {
        return;
    }
    let updated = unsafe { PlanEdit::from_raw(plan()) }.replace_property(path, Some(draft));
    unsafe { changed(updated) }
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
    let toggles: [SettingsRecord1165; 11] = [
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
            PLAN_INFO | LAYOUT_OPTIONS => {
                plan_info(cmd == LAYOUT_OPTIONS);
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
    fn startup_checks_default_on_and_respect_existing_choices() {
        let mut prefs = json::Owned::empty_object();
        normalize_update_preferences(prefs.edit());
        assert!(prefs.view().flag(c"checkUpdatesOnStartup"));
        let mut prefs = data(br#"{"checkForUpdates":false}"#);
        normalize_update_preferences(prefs.edit());
        assert!(!prefs.view().option(c"checkUpdatesOnStartup", true));
        prefs.edit().set_flag(c"checkForUpdates", true);
        normalize_update_preferences(prefs.edit());
        assert!(!prefs.view().flag(c"checkUpdatesOnStartup"));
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
        let mut prefs=data(br#"{"recentFiles":["a"],"mainWindow":{"left":50},"libraryBrowser":{"favorites":["x"],"expanded":true},"custom":45,"estimatingMasterList":{"x":25},"workspaces":[{"name":"Details"}],"newPlanUnits":"metric"}"#);
        restore_preferences(prefs.edit());
        assert_eq!(prefs.view().count(), 6);
        assert!(prefs.view().field(c"workspaces").at(0).is(c"name", c"Details"));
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
        let mut fields = InspectorFields::default();
        {
            let data = library();
            let choices = DeviceChoices::new(data.view(), PlanRef::empty());
            choices.append_fields(&mut fields);
        }
        let (key, label, kind, count) = fields.entry(0).unwrap();
        assert_eq!(key, c"electrical.library.lightCeiling");
        assert_eq!(wide_content(label), wide_content(wide_str!("Ceiling")));
        assert_eq!(kind, CHOICE);
        assert_eq!(count, 2);
        assert_eq!(fields.entry(1).unwrap().3, 1);
        assert_eq!(fields.entry(2).unwrap().2, CHECK_BOX);
        assert!(fields.entry(3).is_none());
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
