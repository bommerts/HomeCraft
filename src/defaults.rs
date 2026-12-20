use crate::*;
use std::ffi::{CStr, CString};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Provider {
    Plan,
    Camera,
    Trim,
    Note,
    Cabinet,
    Opening,
    Mep,
    Other,
    Manager,
}

impl Provider {
    fn shared(self) -> bool {
        matches!(self, Self::Plan | Self::Camera | Self::Trim | Self::Note)
    }

    fn prefix(self) -> bool {
        matches!(self, Self::Cabinet | Self::Opening | Self::Mep)
    }
}

#[derive(Clone, Copy)]
struct Section<'a> {
    id: &'a CStr,
    page: &'static [u16],
    provider: Provider,
}

impl<'a> Section<'a> {
    fn for_key(id: &'a CStr) -> Self {
        let (provider, page): (Provider, &'static [u16]) = match id.to_bytes() {
            b"walls" => (Provider::Plan, wide_str!("Walls")),
            b"pony-walls" => (Provider::Plan, wide_str!("Pony walls")),
            b"floors" => (Provider::Plan, wide_str!("Plan")),
            b"room-labels" => (Provider::Plan, wide_str!("Room labels")),
            b"electrical" => (Provider::Plan, wide_str!("Electrical")),
            b"electrical-connection" => (Provider::Plan, wide_str!("Wiring")),
            b"site" => (Provider::Plan, wide_str!("Terrain")),
            b"site-driveways" => (Provider::Plan, wide_str!("Driveways")),
            b"site-sidewalks" => (Provider::Plan, wide_str!("Sidewalks")),
            b"site-fencing" => (Provider::Plan, wide_str!("Fencing")),
            b"site-plants" => (Provider::Plan, wide_str!("Plants")),
            b"location" => (Provider::Plan, wide_str!("Site")),
            b"cad-general" => (Provider::Plan, wide_str!("CAD")),
            b"cad-line-styles" => (Provider::Plan, wide_str!("CAD")),
            b"cad-arrows" => (Provider::Plan, wide_str!("CAD arrows")),
            b"schedules.door" => (Provider::Plan, wide_str!("Schedule labels")),
            b"schedules.window" => (Provider::Plan, wide_str!("Schedule labels")),
            b"templates.primaryFormat" => (Provider::Plan, wide_str!("Plan")),
            b"templates.resetSettings" => (Provider::Plan, wide_str!("Reset Settings")),
            b"roofs" => (Provider::Plan, wide_str!("Roof")),
            b"dormers" => (Provider::Plan, wide_str!("Dormer")),
            b"cameras" => (Provider::Camera, wide_str!("Camera")),
            b"cameras.fullCamera" => (Provider::Camera, wide_str!("Camera")),
            b"cameras.perspectiveFloorOverview" => (Provider::Camera, wide_str!("Overviews")),
            b"cameras.orthoFullOverview" => (Provider::Camera, wide_str!("Overviews")),
            b"cameras.orthoFloorOverview" => (Provider::Camera, wide_str!("Overviews")),
            b"cameras.section" => (Provider::Camera, wide_str!("Sections")),
            b"cameras.backClipped" => (Provider::Camera, wide_str!("Sections")),
            b"cameras.wallElevation" => (Provider::Camera, wide_str!("Wall elevations")),
            b"cameras.walkPath" => (Provider::Camera, wide_str!("Walkthrough")),
            b"corner-boards" => (Provider::Trim, wide_str!("Corner boards")),
            b"quoins" => (Provider::Trim, wide_str!("Quoins")),
            b"moldings" => (Provider::Trim, wide_str!("Moldings")),
            b"text" => (Provider::Note, wide_str!("Text")),
            b"rich-text" => (Provider::Note, wide_str!("Text")),
            b"callouts" => (Provider::Note, wide_str!("Symbols")),
            b"markers" => (Provider::Note, wide_str!("Symbols")),
            b"layers" => (Provider::Manager, &[]),
            b"room-types" => (Provider::Manager, &[]),
            b"text-styles" => (Provider::Manager, &[]),
            b"notes" => (Provider::Manager, &[]),
            key if key.starts_with(b"cabinets-") => (Provider::Cabinet, &[]),
            key if key.starts_with(b"doors") || key.starts_with(b"windows") => {
                (Provider::Opening, &[])
            }
            key if key.starts_with(b"mep-defaults-") => (Provider::Mep, &[]),
            _ => (Provider::Other, &[]),
        };
        Self { id, page, provider }
    }

    fn includes(self, field: PlanRef<'_>) -> bool {
        if field.num(c"type") as i32 == ACTION_FIELD {
            return false;
        }
        if self.page.is_empty() {
            return true;
        }
        let page = field.text(c"page");
        let id = self.id.to_bytes();
        if matches!(
            (id, page.to_bytes()),
            (b"electrical", b"Outlets and switches" | b"Light fixtures")
                | (b"site", b"Terrain modifiers")
                | (b"cad-general", b"CAD editing")
                | (b"moldings", b"Finish")
        ) {
            return true;
        }
        let mut title = [0; 160];
        write_wide(&mut title, page);
        if wide_content(&title) != wide_content(self.page) {
            return false;
        }
        let path = field.key().unwrap_or_default().to_bytes();
        match id {
            b"schedules.door" => path.starts_with(b"scheduleLabels.door."),
            b"schedules.window" => path.starts_with(b"scheduleLabels.window."),
            b"floors" | b"templates.primaryFormat" => {
                matches!(path, b"ceilingHeight" | b"floorThickness") == (id == b"floors")
            }
            b"cameras" | b"cameras.fullCamera" => {
                matches!(path, b"bumpWalls" | b"alwaysShowActive") == (id == b"cameras")
            }
            b"cameras.section" | b"cameras.backClipped" => {
                (path == b"backClippedPoche") == (id == b"cameras.backClipped")
            }
            b"cameras.perspectiveFloorOverview" => path.starts_with(b"floor"),
            b"cameras.orthoFullOverview" => path == b"orthoShadows",
            b"cameras.orthoFloorOverview" => path.starts_with(b"orthoFloor"),
            b"cad-line-styles" => path == b"cadDefaults.dash",
            b"rich-text" | b"text" => (path == b"richWidth") == (id == b"rich-text"),
            b"callouts" | b"markers" => (path == b"calloutShape") == (id == b"callouts"),
            _ => true,
        }
    }
}

fn technique_fields(render: PlanRef<'_>) -> Option<InspectorFields> {
    let choices = InspectorChoices::new(render.field(c"modes").duplicate()?);
    let page = wide_str!("Default Techniques");
    let rows: [(&CStr, &[u16]); 6] = [
        (c"camera", wide_str!("Full cameras")),
        (c"cameraAlt", wide_str!("Alternate camera")),
        (c"overview", wide_str!("Overviews")),
        (c"overviewAlt", wide_str!("Alternate overview")),
        (c"elevation", wide_str!("Cross sections and elevations")),
        (c"elevationAlt", wide_str!("Alternate elevation")),
    ];
    let mut fields = InspectorFields::default();
    for (key, label) in rows {
        fields.add(page, key, label, CHOICE).shared_items(&choices);
    }
    fields
        .add(page, c"_alternate", wide_str!("Alternate"), READ_FIELD)
        .options(c"Right-drag with a camera tool to use the alternate technique.");
    Some(fields)
}

/// # Safety
/// Run on the editor thread with an active plan and scene library.
unsafe fn technique_defaults() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let render = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"render");
    let Some(mut fields) = technique_fields(render) else {
        return;
    };
    let Some(mut draft) = render.field(c"techniques").duplicate() else {
        return;
    };
    draft
        .edit()
        .merge_from(unsafe { PlanRef::from_raw(plan()) }.property(c"rendering.techniques"));
    // SAFETY: all fields and their sources are owned by this dialog.
    if unsafe { fields.edit(wide_str!("Rendering Techniques"), &mut draft) }
        && unsafe { mark.current() }
    {
        unsafe { PlanEdit::from_raw(plan()) }
            .ensure_object(c"rendering")
            .replace(c"techniques", draft);
        unsafe { changed(true) };
    }
}

/// # Safety
/// The editor thread owns the drawing and UI. The key is independent of
/// any plan, window or profile that the dispatched command may update.
pub(crate) unsafe fn edit_default_section(key: &CStr) {
    if !on_editor_thread() {
        return;
    }
    let section = Section::for_key(key);
    let page = section.page.as_ptr().cast_mut();
    // SAFETY: page providers use only static, terminated captions. None
    // of the commands retain the borrowed section key.
    unsafe {
        match section.provider {
            Provider::Plan => plan_defaults(page),
            Provider::Camera => camera_default_page(page),
            Provider::Trim => molding_default_page(page),
            Provider::Note => annotation_default_page(page),
            Provider::Cabinet => cabinet_defaults_for(match key.to_bytes() {
                b"cabinets-general" => 0,
                b"cabinets-base" => 1,
                b"cabinets-wall" => 2,
                _ => 3,
            }),
            Provider::Opening => {
                let name = key
                    .to_bytes_with_nul()
                    .splitn(2, |&ch| ch == b'.')
                    .nth(1)
                    .and_then(|suffix| CStr::from_bytes_with_nul(suffix).ok())
                    .unwrap_or(if key == c"doors" {
                        c"door-interior"
                    } else {
                        c"window"
                    });
                edit_named_opening(name);
            }
            Provider::Mep => {
                if let Some(name) = key
                    .to_bytes_with_nul()
                    .strip_prefix(b"mep-defaults-")
                    .and_then(|suffix| CStr::from_bytes_with_nul(suffix).ok())
                {
                    mep_defaults_for(name.as_ptr().cast_mut());
                }
            }
            Provider::Manager if visiting_specs() => {}
            Provider::Manager => match key.to_bytes() {
                b"layers" => {
                    panel(P_LAYERS);
                }
                b"room-types" => {
                    room_command(ROOM_DEFINITIONS);
                }
                b"notes" => {
                    note_command(NOTE_TYPES);
                }
                _ => {
                    note_command(NOTE_STYLES);
                }
            },
            Provider::Other => match key.to_bytes() {
                b"dimensions" => {
                    dim_edit_command(DIM_DEFAULTS);
                }
                b"foundation" => {
                    foundation_command(FOUNDATION_DEFAULTS);
                }
                b"framing" => {
                    frame_command(FRAMING_DEFAULTS);
                }
                b"stairs" => {
                    stair_command(STAIR_DEFAULTS);
                }
                b"estimating" => {
                    estimate_defaults();
                }
                b"rendering-techniques" => technique_defaults(),
                b"sun" => {
                    solar_command(SUN_DATE);
                }
                _ => {}
            },
        }
    }
}

/// # Safety
/// Supply a terminated key on the editor thread. The command can replace
/// the original storage, so copy before dispatch.
#[no_mangle]
pub unsafe extern "C" fn default_editor(key: *mut i8) {
    if !key.is_null() {
        let owned = unsafe { CStr::from_ptr(key) }.to_owned();
        unsafe { edit_default_section(&owned) };
    }
}

/// # Safety
/// Run with the editor's UI and plan on their owning thread.
pub(crate) unsafe fn default_field_list(key: &CStr) -> Option<json::Owned> {
    let section = Section::for_key(key);
    let mut fields = unsafe { PropertySource::Defaults(key).collect() }?;
    for i in (0..fields.view().count()).rev() {
        if !section.includes(fields.view().at(i)) {
            fields.edit().remove(i);
        }
    }
    Some(fields)
}

/// # Safety
/// Supply a terminated key on the editor thread. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn default_fields_for(key: *mut i8) -> *mut Json {
    if key.is_null() {
        return null_mut();
    }
    let owned = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { default_field_list(&owned) }.map_or(null_mut(), json::Owned::into_raw)
}

#[derive(Clone)]
struct DefaultChoice {
    id: CString,
    label: CString,
}

impl DefaultChoice {
    fn from_entry(item: PlanRef<'_>) -> Self {
        Self {
            id: item.id().to_owned(),
            label: item.text(c"label").to_owned(),
        }
    }
}

struct DefaultGroup {
    entry: DefaultChoice,
    provider: Provider,
    fields: json::Owned,
    include: Vec<bool>,
    changes: json::Owned,
}

struct BatchKey {
    group: usize,
    path: CString,
    name: CString,
}

#[derive(Default)]
struct DefaultBatch {
    groups: Vec<DefaultGroup>,
    keys: Vec<BatchKey>,
    fields: InspectorFields,
}

impl DefaultBatch {
    fn collect(
        wanted: &[DefaultChoice],
        mut load: impl FnMut(&CStr) -> Option<json::Owned>,
    ) -> Option<Self> {
        let mut batch = Self::default();
        for choice in wanted {
            let section = Section::for_key(&choice.id);
            let provider = section.provider;
            if provider == Provider::Manager {
                continue;
            }
            let index = batch
                .groups
                .iter()
                .position(|g| provider.shared() && g.provider == provider);
            let group = if let Some(index) = index {
                batch.groups.get_mut(index)?
            } else {
                let fields = load(&choice.id)?;
                let include = vec![false; fields.view().count() as usize];
                batch.groups.push(DefaultGroup {
                    entry: choice.clone(),
                    provider,
                    fields,
                    include,
                    changes: json::Owned::empty_object(),
                });
                batch.groups.last_mut()?
            };
            for (include, field) in group.include.iter_mut().zip(group.fields.view().children()) {
                *include |= section.includes(field);
            }
        }
        Some(batch)
    }

    fn build(&mut self) -> json::Owned {
        let mut defaults = json::Owned::empty_object();
        for (index, group) in self.groups.iter().enumerate() {
            let mut name = [0; 80];
            write_wide(&mut name, &group.entry.label);
            for (&include, field) in group.include.iter().zip(group.fields.view().children()) {
                if !include {
                    continue;
                }
                let Some(path) = field.key() else {
                    continue;
                };
                let mut page = [0; 160];
                let mut label = [0; 256];
                write_wide(&mut page, field.text(c"page"));
                write_wide(&mut label, field.text(c"label"));
                let heading = if group.provider.prefix() {
                    [
                        wide_content(&name),
                        wide_content(wide_str!(" - ")),
                        wide_content(&page),
                    ]
                    .concat()
                } else {
                    wide_content(&page).to_vec()
                };
                let key = CString::new(format!("setting{}", self.keys.len())).unwrap();
                let descriptor = self
                    .fields
                    .add(&heading, &key, &label, field.num(c"type") as i32)
                    .range(field.num(c"initial"), field.num(c"min"), field.num(c"max"));
                if let Some(items) = field.field(c"items").duplicate() {
                    descriptor.items(items);
                }
                defaults.edit().copy_value(&key, field.field(c"value"));
                self.keys.push(BatchKey {
                    group: index,
                    path: path.to_owned(),
                    name: key,
                });
            }
        }
        defaults
    }

    fn distribute(&mut self, changes: PlanRef<'_>) {
        for key in &self.keys {
            if let Some(group) = self.groups.get_mut(key.group) {
                group
                    .changes
                    .edit()
                    .copy_value(&key.path, changes.field(&key.name));
            }
        }
    }
}

#[test]
fn batch_keeps_same_named_fields_separate_beyond_the_old_row_limit() {
    let choices: Vec<_> = (0..160)
        .map(|i| DefaultChoice {
            id: CString::new(format!("doors.{i}")).unwrap(),
            label: CString::new(format!("Door {i}")).unwrap(),
        })
        .collect();
    let mut batch = DefaultBatch::collect(&choices, |_| {
        json::Owned::from_bytes(br#"{"width":{"page":"Size","label":"Width","type":1,"value":36}}"#)
    })
    .unwrap();
    let defaults = batch.build();
    assert_eq!(defaults.view().count(), 160);
    assert_eq!(defaults.view().num(c"setting159"), 36.);
    let changes = json::Owned::from_bytes(br#"{"setting0":28,"setting159":42}"#).unwrap();
    batch.distribute(changes.view());
    std::mem::drop(changes);
    assert_eq!(batch.groups[0].changes.view().num(c"width"), 28.);
    assert_eq!(batch.groups[1].changes.view().count(), 0);
    assert_eq!(batch.groups[159].changes.view().num(c"width"), 42.);
}

#[test]
fn batch_loads_shared_sections_once_and_excludes_actions() {
    let choices =
        [c"floors", c"templates.primaryFormat", c"floors", c"layers"].map(|id| DefaultChoice {
            id: id.to_owned(),
            label: id.to_owned(),
        });
    let mut reads = 0;
    let mut batch=DefaultBatch::collect(&choices,|_|{
        reads+=1;
        let mut fields=json::Owned::from_bytes(br#"{"ceilingHeight":{"page":"Plan","value":96},"template":{"page":"Plan","value":"A"},"action":{"page":"Plan"},"unrelated":{"page":"Walls","value":1}}"#)?;
        fields.edit().field(c"action").set_number(c"type",ACTION_FIELD as f64);
        Some(fields)
    }).unwrap();
    let defaults = batch.build();
    assert_eq!(reads, 1);
    assert_eq!(defaults.view().count(), 2);
    assert_eq!(defaults.view().num(c"setting0"), 96.);
    assert!(defaults.view().is(c"setting1", c"A"));
}

/// # Safety
/// The supplied owner is the current editor or its defaults dialog.
/// Each provider runs synchronously on the editor thread.
unsafe fn batch_defaults(owner: *mut c_void, wanted: &[DefaultChoice]) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let Some(drawing) = DrawingMark::capture() else {
        return;
    };
    let view = ViewMark::capture();
    let Some(mut batch) = DefaultBatch::collect(wanted, |key| unsafe {
        PropertySource::Defaults(key).collect()
    }) else {
        if unsafe { mark.current() } {
            unsafe {
                native_prompt(
                    owner,
                    wide_ptr!("Open this section by itself to edit its defaults."),
                    wide_ptr!("Default Settings"),
                    64,
                )
            };
        }
        return;
    };
    if !unsafe { mark.current() } {
        return;
    }
    let mut defaults = batch.build();
    if batch.keys.is_empty() {
        for choice in wanted {
            if !view.current() || !drawing.same_drawing() {
                return;
            }
            unsafe { edit_default_section(&choice.id) };
        }
        return;
    }
    let mut changes = json::Owned::empty_object();
    let options = Inspector {
        owner,
        defaults: defaults.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: the settings, keys and defaults are private and live for
    // the entire inspector. Changes are copied back by group and name.
    if !unsafe {
        batch
            .fields
            .edit_using(wide_str!("Edit Default Settings"), &mut changes, options)
    } || changes.view().count() == 0
        || !unsafe { mark.current() }
    {
        return;
    }
    batch.distribute(changes.view());
    let mut ok = true;
    for group in &batch.groups {
        if group.changes.view().count() == 0 {
            continue;
        }
        ok = unsafe {
            PropertySource::Defaults(&group.entry.id)
                .apply(group.fields.view(), group.changes.view())
        };
        // Providers can prompt while applying a change. Never commit or
        // roll back a newer undo step or a different drawing.
        if !drawing.current() || !view.current() {
            return;
        }
        if !ok {
            break;
        }
    }
    unsafe { changed(ok) };
}

fn category_entries(items: PlanRef<'_>, first: &CStr) -> Option<Vec<DefaultChoice>> {
    for item in items.children() {
        let children = item.field(c"children");
        let initial = children.find_id(first);
        if initial.is_null() {
            continue;
        }
        let others = children
            .children()
            .filter(|row| !row.same_node(initial) && !row.id().is_empty());
        return Some(
            std::iter::once(initial)
                .chain(others)
                .map(DefaultChoice::from_entry)
                .collect(),
        );
    }
    None
}

/// # Safety
/// Run on the editor thread with a live scene library and terminated key.
#[no_mangle]
pub unsafe extern "C" fn category_defaults(first: *mut i8) {
    if first.is_null() || !on_editor_thread() {
        return;
    }
    let key = unsafe { CStr::from_ptr(first) }.to_owned();
    let items = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"defaultSections");
    if let Some(wanted) = category_entries(items, &key) {
        unsafe { batch_defaults(app().main.get(), &wanted) };
    } else {
        unsafe { edit_default_section(&key) };
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct TreeRow {
    pub item: *mut Json,
    pub node: *mut c_void,
    pub parent: i32,
    pub visible: bool,
    pub chosen: bool,
    pub expanded: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct DefaultTree {
    pub layout: DialogFrame,
    pub tree: *mut c_void,
    pub rows: [TreeRow; 128],
    pub n: i32,
    pub anchor: i32,
    pub updating: bool,
    pub search: bool,
    pub first: *mut i8,
}
impl Default for DefaultTree {
    fn default() -> Self {
        Self {
            layout: Default::default(),
            tree: null_mut(),
            rows: [Default::default(); 128],
            n: 0,
            anchor: 0,
            updating: false,
            search: false,
            first: null_mut(),
        }
    }
}

unsafe fn row_index(d: *mut DefaultTree, node0: *mut c_void) -> i32 {
    if node0.is_null() {
        return -1i32;
    }
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            if (*d).rows[i as usize].node == node0 {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn tree_cursor(d: *mut DefaultTree) -> i32 {
    return row_index(
        d,
        (SendMessageW(
            (*d).tree,
            (4352 + 10) as u32,
            9u64,
            (null_mut::<c_void>() as i64),
        ) as *mut c_void),
    );
}

unsafe fn unfolded(d: *mut DefaultTree, i: i32) -> bool {
    let parent: i32 = (*d).rows[i as usize].parent;
    return (((*d).rows[i as usize].visible as i32) != 0
        && (parent < 0
            || ((SendMessageW(
                (*d).tree,
                (4352 + 39) as u32,
                (*d).rows[parent as usize].node as u64,
                32i64,
            ) as u32)
                & 32u32)
                != 0));
}

unsafe fn selected_entries(d: *mut DefaultTree, entries: *mut *mut Json) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                if ((*r).visible as i32) != 0
                    && (*id((*r).item) as i32) != 0
                    && ((((*r).chosen as i32) != 0 && (unfolded(d, i) as i32) != 0)
                        || ((*r).parent >= 0
                            && ((*d).rows[(*r).parent as usize].chosen as i32) != 0))
                {
                    if !entries.is_null() {
                        (*entries.offset(n as isize)) = (*r).item;
                    }
                    n += 1;
                }
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn tree_detail(h: *mut c_void, d: *mut DefaultTree) {
    let n: i32 = selected_entries(d, null_mut::<*mut Json>());
    EnableWindow(GetDlgItem(h, 1), (n > 0) as i32);
    let mut label: [u16; 256] = [0; 256];
    if (SendMessageW((*d).tree, (4352 + 5) as u32, 0u64, 0i64) as u32) == 0 {
        wcscpy(
            &raw mut label as *mut u16,
            wide_ptr!("No default settings match your search."),
        );
    } else if n > 1 {
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d sections selected"),
            n,
        );
    } else {
        wcscpy(
            &raw mut label as *mut u16,
            wide_ptr!("Use Ctrl or Shift to select multiple sections."),
        );
    }
    SetDlgItemTextW(h, 12, &raw mut label as *mut u16);
    InvalidateRect((*d).tree, null_mut::<tagRECT>(), 0);
}

unsafe fn tree_select(h: *mut c_void, d: *mut DefaultTree, i: i32, ctrl: bool, shift: bool) {
    if i < 0 || i >= (*d).n {
        return;
    }
    if !ctrl {
        {
            let mut k: i32 = 0;
            while k < (*d).n {
                (*d).rows[k as usize].chosen = false;
                k += 1;
            }
        }
    }
    if (shift as i32) != 0 && (*d).anchor >= 0 && (unfolded(d, (*d).anchor) as i32) != 0 {
        {
            let mut k: i32 = if (*d).anchor < i { (*d).anchor } else { i };
            while k <= (if (*d).anchor > i { (*d).anchor } else { i }) {
                if unfolded(d, k) {
                    (*d).rows[k as usize].chosen = true;
                }
                k += 1;
            }
        }
    } else {
        (*d).rows[i as usize].chosen = !ctrl || !(*d).rows[i as usize].chosen;
        (*d).anchor = i;
    }
    (*d).updating = true;
    (SendMessageW(
        (*d).tree,
        (4352 + 11) as u32,
        9u64,
        (*d).rows[i as usize].node as i64,
    ) as i32);
    (SendMessageW(
        (*d).tree,
        (4352 + 20) as u32,
        0u64,
        (*d).rows[i as usize].node as i64,
    ) as i32);
    (*d).updating = false;
    tree_detail(h, d);
}

unsafe fn contains_words(item: *mut Json, words: *mut *mut u16, n: i32) -> bool {
    if n == 0 {
        return true;
    }
    let mut name: [u16; 256] = [0; 256];
    let mut terms: [u16; 4096] = [0; 4096];
    write_wide(&mut name, PlanRef::from_raw(item).text(c"label"));
    write_wide(&mut terms, PlanRef::from_raw(item).text(c"keywords"));
    {
        let mut i: i32 = 0;
        while i < n {
            if StrStrIW(&raw mut name as *mut u16, *words.offset(i as isize)).is_null()
                && StrStrIW(&raw mut terms as *mut u16, *words.offset(i as isize)).is_null()
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn tree_filter(h: *mut c_void, d: *mut DefaultTree) {
    let mut query: [u16; 256] = [0; 256];
    let mut words: [*mut u16; 128] = [null_mut::<u16>(); 128];
    let mut ctx: *mut u16 = null_mut::<u16>();
    GetDlgItemTextW(
        h,
        11,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    let mut n: i32 = 0;
    {
        let mut word: *mut u16 = wcstok_s(
            &raw mut query as *mut u16,
            wide_ptr!(" \t\r\n"),
            &raw mut ctx,
        );
        while (!word.is_null()
            && n < ((size_of::<[*mut u16; 128]>() / size_of::<*mut u16>()) as i32))
        {
            words[{
                let old = n;
                n += 1;
                old
            } as usize] = word;
            word = wcstok_s(null_mut::<u16>(), wide_ptr!(" \t\r\n"), &raw mut ctx);
        }
    }
    (*d).search = n > 0;
    (*d).updating = true;
    SendMessageW((*d).tree, 11u32, 0u64, 0i64);
    (SendMessageW(
        (*d).tree,
        (4352 + 1) as u32,
        0u64,
        ((-65536i32 as u64) as *mut c_void) as i64,
    ) as i32);
    let mut show_group: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                (*r).node = null_mut::<c_void>();
                (*r).chosen = false;
                if (*r).parent < 0 {
                    show_group = contains_words((*r).item, &raw mut words as *mut *mut u16, n);
                }
                (*r).visible = (show_group as i32) != 0
                    || (contains_words((*r).item, &raw mut words as *mut *mut u16, n) as i32) != 0;
                if (*r).parent >= 0 && ((*r).visible as i32) != 0 {
                    (*d).rows[(*r).parent as usize].visible = true;
                }
            }
            i += 1;
        }
    }
    let mut first: i32 = -1i32;
    let mut best: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                if !(*r).visible {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut text0: [u16; 256] = [0; 256];
                write_wide(&mut text0, PlanRef::from_raw((*r).item).text(c"label"));
                let parent: *mut c_void = if (*r).parent >= 0 {
                    (*d).rows[(*r).parent as usize].node
                } else {
                    ((-65536i32 as u64) as *mut c_void)
                };
                let mut insert: tagTVINSERTSTRUCTW = tagTVINSERTSTRUCTW {
                    hParent: parent,
                    hInsertAfter: (-65534i32 as u64) as *mut c_void,
                    ..zeroed()
                };
                insert.anon.item = tagTVITEMW {
                    mask: (1 | 4) as u32,
                    pszText: &raw mut text0 as *mut u16,
                    lParam: i as i64,
                    ..Default::default()
                };
                (*r).node =
                    SendMessageW((*d).tree, (4352 + 50) as u32, 0u64, &raw mut insert as i64)
                        as *mut c_void;
                if (((*r).parent < 0 || ((*d).search as i32) != 0)
                    && (!(*d).search || (*id((*r).item) as i32) != 0))
                {
                    let mut score: i32 = 0;
                    if ((*d).search as i32) != 0
                        && (*r).parent >= 0
                        && (contains_words(
                            (*d).rows[(*r).parent as usize].item,
                            &raw mut words as *mut *mut u16,
                            n,
                        ) as i32)
                            != 0
                    {
                        score = 1;
                    }
                    if ((*d).search as i32) != 0
                        && n == 1
                        && _wcsicmp(words[0], &raw mut text0 as *mut u16) == 0
                    {
                        score = 2;
                    }
                    if score > best {
                        first = i;
                        best = score;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*d).n {
            {
                let r: *mut TreeRow = (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                if (!(*r).node.is_null()
                    && (*r).parent < 0
                    && (((*r).expanded as i32) != 0 || ((*d).search as i32) != 0))
                {
                    (SendMessageW((*d).tree, (4352 + 2) as u32, 2u64, (*r).node as i64) as i32);
                }
            }
            i += 1;
        }
    }
    (*d).anchor = -1i32;
    (*d).updating = false;
    tree_select(h, d, first, false, false);
    SendMessageW((*d).tree, 11u32, 1u64, 0i64);
    tree_detail(h, d);
}

unsafe fn edit_selected(h: *mut c_void, d: *mut DefaultTree) {
    let mut wanted: [*mut Json; 128] = [null_mut::<Json>(); 128];
    let n: i32 = selected_entries(d, &raw mut wanted as *mut *mut Json);
    if n == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            if strcmp(id(wanted[i as usize]), c"layers".as_ptr().cast_mut()) == 0 {
                EndDialog(h, 1i64);
                panel(P_LAYERS);
                return;
            }
            i += 1;
        }
    }
    let choices: Vec<_> = wanted
        .iter()
        .take(n as usize)
        .map(|&item| DefaultChoice::from_entry(PlanRef::from_raw(item)))
        .collect();
    if let [choice] = choices.as_slice() {
        edit_default_section(&choice.id);
    } else {
        batch_defaults(h, &choices);
    }
    SetFocus((*d).tree);
}

unsafe extern "C" fn defaults_tree_input(
    tree: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let d: *mut DefaultTree = data as *mut DefaultTree;
    if msg == 130u32 {
        RemoveWindowSubclass(tree, defaults_tree_input, sid);
    }
    if msg == 513u32 {
        let mut ht: tagTVHITTESTINFO = tagTVHITTESTINFO {
            pt: tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
            ..Default::default()
        };
        (SendMessageW(tree, (4352 + 17) as u32, 0u64, &raw mut ht as i64) as *mut c_void);
        if !ht.hItem.is_null() && (ht.flags & (((4 | 2) | 32) as u32)) != 0 {
            SetFocus(tree);
            tree_select(
                GetParent(tree),
                d,
                row_index(d, ht.hItem),
                (wp & 8u64) != 0u64,
                (wp & 4u64) != 0u64,
            );
            return 0i64;
        }
    }
    if msg == 256u32 {
        if (wp == 70u64 && (GetKeyState(17) as i32) < 0) {
            SetFocus(GetDlgItem(GetParent(tree), 11));
            SendDlgItemMessageW(GetParent(tree), 11, 177u32, 0u64, -1i32 as i64);
            return 0i64;
        }
        if wp == 32u64 {
            tree_select(GetParent(tree), d, tree_cursor(d), true, false);
            return 0i64;
        }
    }
    return DefSubclassProc(tree, msg, wp, lp);
}

unsafe extern "C" fn defaults_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut DefaultTree = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut DefaultTree);
    if msg == 272u32 {
        static anchors: [DialogAnchor; 6] = [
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
                flags: GROW_X | MOVE_Y,
            },
            DialogAnchor {
                id: 13,
                flags: MOVE_Y,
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
        d = lp as *mut DefaultTree;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).layout = dialog_layout(h, &anchors);
        SendDlgItemMessageW(h, 11, 197u32, 255u64, 0i64);
        SendDlgItemMessageW(
            h,
            11,
            (5376 + 1) as u32,
            1u64,
            wide_ptr!("Search default settings") as i64,
        );
        (*d).tree = GetDlgItem(h, 10);
        (SendMessageW((*d).tree, (4352 + 44) as u32, 4u64, 4i64) as u32);
        SetWindowSubclass((*d).tree, defaults_tree_input, 1u64, d as u64);
        let items: *mut Json = get(scene_library().data, c"defaultSections".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(items) {
                {
                    let parent: i32 = (*d).n;
                    if parent == 128 {
                        break 'cycle1;
                    }
                    let entry: *mut Json = at(items, i);
                    let children: *mut Json = get(entry, c"children".as_ptr().cast_mut());
                    (*d).rows[{
                        let old = (*d).n;
                        (*d).n += 1;
                        old
                    } as usize] = TreeRow {
                        item: entry,
                        parent: -1i32,
                        ..Default::default()
                    };
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(children) {
                            {
                                if (*d).n == 128 {
                                    break 'cycle2;
                                }
                                (*d).rows[{
                                    let old = (*d).n;
                                    (*d).n += 1;
                                    old
                                } as usize] = TreeRow {
                                    item: at(children, j),
                                    parent: parent,
                                    ..Default::default()
                                };
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        tree_filter(h, d);
        if !(*d).first.is_null() {
            {
                let mut i: i32 = 0;
                'cycle3: while i < (*d).n {
                    {
                        let row: *mut TreeRow =
                            (&raw mut (*d).rows as *mut TreeRow).offset(i as isize);
                        if !is((*row).item, c"id".as_ptr().cast_mut(), (*d).first) {
                            {
                                i += 1;
                                continue 'cycle3;
                            }
                        }
                        if (*row).parent >= 0 {
                            (SendMessageW(
                                (*d).tree,
                                (4352 + 2) as u32,
                                2u64,
                                (*d).rows[(*row).parent as usize].node as i64,
                            ) as i32);
                        }
                        tree_select(h, d, i, false, false);
                        (SendMessageW((*d).tree, (4352 + 20) as u32, 0u64, (*row).node as i64)
                            as i32);
                        break 'cycle3;
                    }
                    i += 1;
                }
            }
        }
        SetFocus(GetDlgItem(h, 11));
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).updating {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).code == (-451i32 as u32) {
            tree_select(
                h,
                d,
                tree_cursor(d),
                ((GetKeyState(17) as i32) < 0),
                ((GetKeyState(16) as i32) < 0),
            );
        } else if (*n).code == (-455i32 as u32) {
            let ev: *mut tagNMTREEVIEWW = n as *mut tagNMTREEVIEWW;
            let i: i32 = row_index(d, (*ev).itemNew.hItem);
            if i >= 0 && !(*d).search {
                (*d).rows[i as usize].expanded = (*ev).action == 2u32;
            }
            tree_detail(h, d);
        } else if (*n).code == (-12i32 as u32) {
            let ev: *mut tagNMTVCUSTOMDRAW = n as *mut tagNMTVCUSTOMDRAW;
            let mut result: i64 = 0i64;
            if (*ev).nmcd.dwDrawStage == 1u32 {
                result = 32i64;
            } else if (*ev).nmcd.dwDrawStage == ((65536 | 1) as u32) {
                let i: i32 = (*ev).nmcd.lItemlParam as i32;
                if i >= 0 && i < (*d).n {
                    (*ev).nmcd.uItemState &= !1 as u32;
                    (*ev).clrText = ui_colors().text;
                    (*ev).clrTextBk = if ((*d).rows[i as usize].chosen as i32) != 0 {
                        ui_colors().pressed
                    } else {
                        ui_colors().field
                    };
                    result = 2i64;
                }
            }
            SetWindowLongPtrW(h, 0, result);
            return 1i64;
        } else if (*n).code == (-3i32 as u32) || (*n).code == (-4i32 as u32) {
            let i: i32 = tree_cursor(d);
            if (i < 0 || ((*n).code == (-3i32 as u32) && (*id((*d).rows[i as usize].item)) == 0)) {
                return 0i64;
            }
            if (*n).code == (-3i32 as u32) {
                tree_select(h, d, i, false, false);
            }
            edit_selected(h, d);
            SetWindowLongPtrW(h, 0, 1i64);
        } else {
            return 0i64;
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
        tree_filter(h, d);
    } else if cmd == 1 {
        edit_selected(h, d);
    } else if cmd == 2 {
        EndDialog(h, 2i64);
    } else if cmd == 13 {
        native_prompt(h, wide_ptr!("Search by category, setting or field name. Select a category to edit its sections together, or hold Ctrl or Shift to select several sections. Use OK in the editor to save changes in the plan. Manage room types, text styles and note types individually."), wide_ptr!("Default Settings"),  (0 | 64) as u32 );
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn default_settings(first: *mut i8) {
    let mut d: DefaultTree = DefaultTree {
        first: first,
        ..Default::default()
    };
    native_dialog(
        app().instance.get(),
        (222u16 as u64) as *mut u16,
        app().main.get(),
        defaults_proc,
        &raw mut d as i64,
    );
}
