use crate::*;
use std::cell::Cell;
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

const TREE_ID: i32 = 10;
const SEARCH_ID: i32 = 11;

struct TreeRow {
    choice: DefaultChoice,
    title: Vec<u16>,
    keywords: Vec<u16>,
    parent: Option<usize>,
    visible: Cell<bool>,
    chosen: Cell<bool>,
    expanded: Cell<bool>,
    node: Cell<Option<TreeNode>>,
}

fn search_text<const N: usize>(text: &CStr) -> Vec<u16> {
    let mut buf = [0; N];
    write_wide(&mut buf, text);
    wide_content(&buf).to_vec()
}

impl TreeRow {
    fn new(item: PlanRef<'_>, parent: Option<usize>) -> Self {
        Self {
            choice: DefaultChoice::from_entry(item),
            title: search_text::<256>(item.text(c"label")),
            keywords: search_text::<4096>(item.text(c"keywords")),
            parent,
            visible: Cell::new(false),
            chosen: Cell::new(false),
            expanded: Cell::new(false),
            node: Cell::new(None),
        }
    }

    fn matches(&self, words: &[&[u16]]) -> bool {
        words.iter().all(|word| {
            SearchLocale::User.contains(&self.title, word)
                || SearchLocale::User.contains(&self.keywords, word)
        })
    }
}

#[derive(Default)]
struct DefaultRows {
    items: Vec<TreeRow>,
    anchor: Cell<Option<usize>>,
    searching: Cell<bool>,
}

impl DefaultRows {
    fn read(sections: PlanRef<'_>) -> Self {
        let mut rows = Self::default();
        for group in sections.children() {
            let parent = rows.items.len();
            rows.items.push(TreeRow::new(group, None));
            rows.items.extend(
                group
                    .field(c"children")
                    .children()
                    .map(|item| TreeRow::new(item, Some(parent))),
            );
        }
        rows
    }

    fn parent(&self, row: &TreeRow) -> Option<&TreeRow> {
        self.items.get(row.parent?)
    }

    fn filter(&self, query: &[u16]) -> Option<usize> {
        let words: Vec<_> = query
            .split(|ch| matches!(*ch, 9 | 10 | 13 | 32))
            .filter(|word| !word.is_empty())
            .collect();
        let searching = !words.is_empty();
        self.searching.set(searching);
        self.anchor.set(None);
        let mut group_match = false;
        let mut first = None;
        let mut best = None;
        for (i, row) in self.items.iter().enumerate() {
            row.chosen.set(false);
            row.node.set(None);
            if row.parent.is_none() {
                group_match = row.matches(&words);
            }
            let show = group_match || (row.parent.is_some() && row.matches(&words));
            row.visible.set(show);
            if !show {
                continue;
            }
            if let Some(parent) = self.parent(row) {
                parent.visible.set(true);
            }
            if (!searching && row.parent.is_some()) || (searching && row.choice.id.is_empty()) {
                continue;
            }
            let exact = words.len() == 1
                && words[0].len() == row.title.len()
                && SearchLocale::User.contains(&row.title, words[0]);
            let score = if exact {
                2
            } else if searching && row.parent.is_some() && group_match {
                1
            } else {
                0
            };
            if best.is_none_or(|prior| score > prior) {
                first = Some(i);
                best = Some(score);
            }
        }
        first
    }

    fn locate(&self, node: TreeNode) -> Option<usize> {
        self.items.iter().position(|r| r.node.get() == Some(node))
    }

    fn choose(&self, index: usize, ctrl: bool, shift: bool, unfolded: impl Fn(&TreeRow) -> bool) {
        let Some(row) = self.items.get(index).filter(|row| row.visible.get()) else {
            return;
        };
        if !ctrl {
            for entry in &self.items {
                entry.chosen.set(false);
            }
        }
        if let Some(anchor) = self
            .anchor
            .get()
            .filter(|&i| shift && self.items.get(i).is_some_and(&unfolded))
        {
            for entry in &self.items[anchor.min(index)..=anchor.max(index)] {
                if unfolded(entry) {
                    entry.chosen.set(true);
                }
            }
        } else {
            row.chosen.set(!ctrl || !row.chosen.get());
            self.anchor.set(Some(index));
        }
    }

    fn selected(
        &self,
        unfolded: impl Fn(&TreeRow) -> bool,
    ) -> impl Iterator<Item = &DefaultChoice> {
        self.items
            .iter()
            .filter(move |row| {
                row.visible.get()
                    && !row.choice.id.is_empty()
                    && ((row.chosen.get() && unfolded(row))
                        || self.parent(row).is_some_and(|p| p.chosen.get()))
            })
            .map(|row| &row.choice)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct TreeNode(i64);

/// The only native tree used here is the SysTreeView32 child of dialog
/// 222. Its subclass retires the handle before destruction. Keep both the
/// dialog registration and the child identity in every control operation.
struct DefaultControl {
    owner: DialogLink,
    handle: Cell<*mut c_void>,
}

impl DefaultControl {
    fn live(&self) -> Option<*mut c_void> {
        let window = self.owner.window()?;
        let h = self.handle.get();
        // SAFETY: the live modal registration owns the tree control.
        (!h.is_null() && unsafe { GetDlgItem(window.handle, TREE_ID) } == h).then_some(h)
    }

    fn selected(&self) -> Option<TreeNode> {
        let tree = self.live()?;
        // SAFETY: TVM_GETNEXTITEM with TVGN_CARET needs no input item.
        let node = unsafe { SendMessageW(tree, 4352 + 10, 9, 0) };
        (node != 0 && self.live().is_some()).then_some(TreeNode(node))
    }

    fn expanded(&self, node: TreeNode) -> bool {
        let Some(tree) = self.live() else {
            return false;
        };
        // SAFETY: TVM_GETITEMSTATE uses the current population's item token.
        unsafe { SendMessageW(tree, 4352 + 39, node.0 as u64, 32) & 32 != 0 }
    }

    fn select(&self, node: TreeNode) {
        if let Some(tree) = self.live() {
            // SAFETY: select and scroll use only an opaque HTREEITEM.
            unsafe { SendMessageW(tree, 4352 + 11, 9, node.0) };
            if self.live() == Some(tree) {
                unsafe { SendMessageW(tree, 4352 + 20, 0, node.0) };
            }
        }
    }

    fn expand(&self, node: TreeNode) {
        if let Some(tree) = self.live() {
            // SAFETY: TVM_EXPAND on a row of the active tree.
            unsafe { SendMessageW(tree, 4352 + 2, 2, node.0) };
        }
    }

    fn clear(&self) {
        if let Some(tree) = self.live() {
            // SAFETY: TVI_ROOT removes all rows, without an item pointer.
            unsafe { SendMessageW(tree, 4352 + 1, 0, -65536) };
        }
    }

    fn insert(&self, parent: Option<TreeNode>, text: &[u16], tag: i64) -> Option<TreeNode> {
        let tree = self.live()?;
        let mut title: Vec<_> = text.iter().copied().chain([0]).collect();
        let mut insert = tagTVINSERTSTRUCTW {
            hParent: parent.map_or(-65536, |node| node.0) as *mut c_void,
            hInsertAfter: -65534i64 as *mut c_void,
            anon: tagTVINSERTSTRUCTWPart0 {
                item: tagTVITEMW {
                    mask: 1 | 4,
                    pszText: title.as_mut_ptr(),
                    lParam: tag,
                    ..Default::default()
                },
            },
        };
        // SAFETY: TVM_INSERTITEMW copies the terminated title synchronously.
        // Its user data is a checked generation and row, never an address.
        let node = unsafe { SendMessageW(tree, 4352 + 50, 0, &raw mut insert as i64) };
        (node != 0 && self.live() == Some(tree)).then_some(TreeNode(node))
    }

    fn hit(&self, position: i64) -> Option<TreeNode> {
        let tree = self.live()?;
        let mut hit = tagTVHITTESTINFO {
            pt: tagPOINT {
                x: position as i16 as i32,
                y: (position >> 16) as i16 as i32,
            },
            ..Default::default()
        };
        // SAFETY: the hit test writes one complete, local TVHITTESTINFO.
        unsafe { SendMessageW(tree, 4352 + 17, 0, &raw mut hit as i64) };
        (!hit.hItem.is_null() && hit.flags & (4 | 2 | 32) != 0 && self.live() == Some(tree))
            .then_some(TreeNode(hit.hItem as i64))
    }

    fn redraw(&self, enabled: bool) {
        if let Some(tree) = self.live() {
            // SAFETY: WM_SETREDRAW takes only a boolean.
            unsafe { SendMessageW(tree, 11, u64::from(enabled), 0) };
        }
    }
}

struct RedrawTree<'a>(&'a DefaultControl);
impl Drop for RedrawTree<'_> {
    fn drop(&mut self) {
        self.0.redraw(true);
    }
}

struct DefaultTree {
    initial: Option<CString>,
    rows: DefaultRows,
    control: std::cell::OnceCell<DefaultControl>,
    layout: Cell<DialogFrame>,
    generation: Cell<u32>,
    busy: Cell<bool>,
    pending_filter: Cell<bool>,
}

impl DefaultTree {
    fn new(items: PlanRef<'_>, initial: Option<CString>) -> Self {
        Self {
            initial,
            rows: DefaultRows::read(items),
            control: Default::default(),
            layout: Default::default(),
            generation: Cell::new(0),
            busy: Cell::new(false),
            pending_filter: Cell::new(false),
        }
    }

    fn unfolded(&self, row: &TreeRow) -> bool {
        if !row.visible.get() {
            return false;
        }
        let Some(parent) = self.rows.parent(row) else {
            return true;
        };
        self.control
            .get()
            .zip(parent.node.get())
            .is_some_and(|(tree, node)| tree.expanded(node))
    }

    fn detail(&self, window: DialogWindow<'_>) {
        let count = self.rows.selected(|row| self.unfolded(row)).count();
        window.enable_child(1, count > 0);
        if !self.rows.items.iter().any(|row| row.node.get().is_some()) {
            window.child_text(12, wide_str!("No default settings match your search."));
        } else if count > 1 {
            let text: Vec<_> = format!("{count} sections selected")
                .encode_utf16()
                .chain([0])
                .collect();
            window.child_text(12, &text);
        } else {
            window.child_text(
                12,
                wide_str!("Use Ctrl or Shift to select multiple sections."),
            );
        }
        window.invalidate_child(TREE_ID);
    }

    fn select(&self, window: DialogWindow<'_>, index: usize, ctrl: bool, shift: bool) {
        let Some(tree) = self.control.get() else {
            return;
        };
        let Some(node) = self.rows.items.get(index).and_then(|r| r.node.get()) else {
            return;
        };
        self.rows
            .choose(index, ctrl, shift, |row| self.unfolded(row));
        tree.select(node);
        self.detail(window);
    }

    fn filter(&self, window: DialogWindow<'_>, query: &[u16]) {
        let Some(tree) = self.control.get() else {
            return;
        };
        let Some(generation) = self.generation.get().checked_add(1) else {
            return;
        };
        self.generation.set(generation);
        let first = self.rows.filter(query);
        tree.redraw(false);
        {
            let _redraw = RedrawTree(tree);
            tree.clear();
            for (index, row) in self.rows.items.iter().enumerate() {
                if !row.visible.get() {
                    continue;
                }
                if tree.live().is_none() {
                    return;
                }
                let parent = self.rows.parent(row).and_then(|p| p.node.get());
                if row.parent.is_some() && parent.is_none() {
                    continue;
                }
                let Some(tag) = control_tag(generation, index) else {
                    break;
                };
                row.node.set(tree.insert(parent, &row.title, tag));
            }
            for row in &self.rows.items {
                if row.parent.is_none() && (row.expanded.get() || self.rows.searching.get()) {
                    if let Some(node) = row.node.get() {
                        tree.expand(node);
                    }
                }
            }
            if let Some(first) = first {
                self.select(window, first, false, false);
            }
        }
        self.detail(window);
    }

    // A synchronous control message can trigger another search. Finish
    // the current dispatch before reading the latest requested text.
    fn dispatch(&self, window: DialogWindow<'_>, action: impl FnOnce() -> i64) -> i64 {
        if self.busy.get() || !window.is_live() {
            return 0;
        }
        let _busy = TemporaryCell::new(&self.busy, true);
        let result = action();
        let mut previous: Option<Vec<u16>> = None;
        while self.pending_filter.replace(false) && window.is_live() {
            let mut buf = [0; 256];
            let Some(text) = window.read_child(SEARCH_ID, &mut buf) else {
                break;
            };
            if previous.as_deref() == Some(text) {
                break;
            }
            previous = Some(text.to_vec());
            self.filter(window, text);
        }
        result
    }

    /// # Safety
    /// Use the defaults dialog template on the editor thread. The ticket
    /// is registered until the native modal dispatch has returned.
    unsafe fn initialize(&self, window: DialogWindow<'_>, ticket: u64) {
        static ANCHORS: [DialogAnchor; 6] = [
            DialogAnchor {
                id: TREE_ID,
                flags: GROW_X | GROW_Y,
            },
            DialogAnchor {
                id: SEARCH_ID,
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
        self.layout
            .set(unsafe { dialog_layout(window.handle, &ANCHORS) });
        if !window.is_live() {
            return;
        }
        window.edit_limit(SEARCH_ID, 255);
        // SAFETY: the edit control displays this static cue even on focus.
        if !window.is_live() {
            return;
        }
        unsafe {
            SendDlgItemMessageW(
                window.handle,
                SEARCH_ID,
                5376 + 1,
                1,
                wide_ptr!("Search default settings") as i64,
            )
        };
        if !window.is_live() {
            return;
        }
        let handle = unsafe { GetDlgItem(window.handle, TREE_ID) };
        if handle.is_null()
            || self
                .control
                .set(DefaultControl {
                    owner: window.link(),
                    handle: Cell::new(handle),
                })
                .is_err()
        {
            window.end(false);
            return;
        }
        // SAFETY: no Rust address is stored on the tree. The subclass
        // uses this thread's registration and retires it on WM_NCDESTROY.
        if unsafe { SetWindowSubclass(handle, defaults_tree_input, 1, ticket) } == 0 {
            window.end(false);
            return;
        }
        let Some(tree) = self.control.get() else {
            return;
        };
        if tree.live().is_none() {
            return;
        }
        unsafe { SendMessageW(handle, 4352 + 44, 4, 4) };
        let mut query = [0; 256];
        let Some(text) = window.read_child(SEARCH_ID, &mut query) else {
            return;
        };
        self.filter(window, text);
        if let Some(key) = &self.initial {
            if let Some((index, row)) = self
                .rows
                .items
                .iter()
                .enumerate()
                .find(|(_, r)| &r.choice.id == key)
            {
                if let Some(parent) = self.rows.parent(row) {
                    parent.expanded.set(true);
                    if let Some(node) = parent.node.get() {
                        tree.expand(node);
                    }
                }
                self.select(window, index, false, false);
            }
        }
        window.focus_child(SEARCH_ID);
    }

    /// # Safety
    /// Called by the registered modal dispatcher on the editor thread.
    unsafe fn edit(&self, window: DialogWindow<'_>) {
        let wanted: Vec<_> = self
            .rows
            .selected(|row| self.unfolded(row))
            .cloned()
            .collect();
        if wanted.is_empty() || !window.is_live() || self.pending_filter.get() {
            return;
        }
        if wanted.iter().any(|entry| entry.id.as_c_str() == c"layers") {
            window.end(true);
            unsafe { panel(P_LAYERS) };
            return;
        }
        if let [choice] = wanted.as_slice() {
            unsafe { edit_default_section(&choice.id) };
        } else {
            unsafe { batch_defaults(window.handle, &wanted) };
        }
        if self.control.get().and_then(DefaultControl::live).is_some() {
            window.focus_child(TREE_ID);
        }
    }

    fn input(&self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> bool {
        let Some(tree) = self.control.get() else {
            return false;
        };
        if self.busy.get() {
            return false;
        }
        if msg == 513 {
            return self.dispatch(window, || {
                let Some(index) = tree.hit(lp).and_then(|node| self.rows.locate(node)) else {
                    return 0;
                };
                window.focus_child(TREE_ID);
                self.select(window, index, wp & 8 != 0, wp & 4 != 0);
                1
            }) != 0;
        }
        if msg == 256 && wp == 70 && unsafe { GetKeyState(17) } < 0 {
            window.focus_edit(SEARCH_ID, true);
            return true;
        }
        if msg == 256 && wp == 32 {
            self.dispatch(window, || {
                if let Some(index) = tree.selected().and_then(|node| self.rows.locate(node)) {
                    self.select(window, index, true, false);
                }
                0
            });
            return true;
        }
        false
    }

    fn notification_result(&self, window: DialogWindow<'_>, result: i64) -> i64 {
        if window.is_live() {
            // SAFETY: offset zero is DWLP_MSGRESULT for this modal dialog.
            unsafe { SetWindowLongPtrW(window.handle, 0, result) };
        }
        1
    }

    fn event_row(&self, node: *mut c_void, tag: i64) -> Option<usize> {
        let index = control_index(tag, self.generation.get(), self.rows.items.len())?;
        (self.rows.items[index].node.get() == Some(TreeNode(node as i64))).then_some(index)
    }

    /// # Safety
    /// lp is the current WM_NOTIFY payload. The sending tree supplies
    /// TVN notifications as NMTREEVIEWW and NM_CUSTOMDRAW as writable
    /// NMTVCUSTOMDRAW. Do not retain these addresses across messages.
    unsafe fn notify(&self, window: DialogWindow<'_>, lp: i64) -> i64 {
        if lp == 0 {
            return 0;
        }
        let Some(tree) = self.control.get() else {
            return 0;
        };
        let Some(handle) = tree.live() else {
            return 0;
        };
        let header = unsafe { (lp as *const tagNMHDR).read() };
        if header.hwndFrom != handle || header.idFrom != TREE_ID as u64 {
            return 0;
        }
        match header.code as i32 {
            -451 | -455 => {
                let event = lp as *const tagNMTREEVIEWW;
                let (node, tag) = unsafe { ((*event).itemNew.hItem, (*event).itemNew.lParam) };
                let Some(index) = self.event_row(node, tag) else {
                    return 0;
                };
                if header.code as i32 == -451 {
                    if tree.selected() == Some(TreeNode(node as i64)) {
                        // SAFETY: read the command's current keyboard modifiers.
                        let (ctrl, shift) = unsafe { (GetKeyState(17) < 0, GetKeyState(16) < 0) };
                        self.select(window, index, ctrl, shift);
                    }
                } else {
                    if !self.rows.searching.get() {
                        self.rows.items[index]
                            .expanded
                            .set(unsafe { (*event).action } == 2);
                    }
                    self.detail(window);
                }
                1
            }
            -12 => {
                let event = lp as *mut tagNMTVCUSTOMDRAW;
                let result = match unsafe { (*event).nmcd.dwDrawStage } {
                    1 => 32,
                    65537 => {
                        let (node, tag) = unsafe {
                            (
                                (*event).nmcd.dwItemSpec as *mut c_void,
                                (*event).nmcd.lItemlParam,
                            )
                        };
                        let Some(index) = self.event_row(node, tag) else {
                            return self.notification_result(window, 0);
                        };
                        let chosen = self.rows.items[index].chosen.get();
                        let colors = ui_colors();
                        // SAFETY: only update the colors and selection flag
                        // for the validated item in this drawing notification.
                        unsafe {
                            (*event).nmcd.uItemState &= !1;
                            (*event).clrText = colors.text;
                            (*event).clrTextBk = if chosen { colors.pressed } else { colors.field };
                        }
                        2
                    }
                    _ => 0,
                };
                self.notification_result(window, result)
            }
            -3 | -4 => {
                let Some(index) = tree.selected().and_then(|node| self.rows.locate(node)) else {
                    return 0;
                };
                if header.code as i32 == -3 {
                    if self.rows.items[index].choice.id.is_empty() {
                        return 0;
                    }
                    self.select(window, index, false, false);
                }
                unsafe { self.edit(window) };
                self.notification_result(window, 1)
            }
            _ => 0,
        }
    }

    /// # Safety
    /// The registered Windows dialog dispatcher lends native payloads
    /// for this message only.
    unsafe fn message(
        &self,
        window: DialogWindow<'_>,
        ticket: u64,
        msg: u32,
        wp: u64,
        lp: i64,
    ) -> i64 {
        if msg == 273 && wp as u16 == 2 {
            window.end(false);
            return 1;
        }
        if msg == 273 && wp as u16 == SEARCH_ID as u16 && (wp >> 16) as u16 == 768 {
            self.pending_filter.set(true);
            self.dispatch(window, || 0);
            return 1;
        }
        self.dispatch(window,||{
            if msg==272 {
                unsafe{self.initialize(window,ticket)};
                return 0;
            }
            if unsafe{resize_dialog(window.handle,self.layout.get(),msg,wp,lp)} {return 1;}
            if msg==78 && wp==TREE_ID as u64 {
                return unsafe{self.notify(window,lp)};
            }
            if msg!=273 {return 0;}
            match wp as u16 {
                1=>unsafe{self.edit(window)},
                13=>{
                    unsafe{native_prompt(window.handle,wide_ptr!("Search by category, setting or field name. Select a category to edit its sections together, or hold Ctrl or Shift to select several sections. Use OK in the editor to save changes in the plan. Manage room types, text styles and note types individually."),wide_ptr!("Default Settings"),64)};
                }
                _=>return 0,
            }
            1
        })
    }
}

/// # Safety
/// Windows invokes this subclass on the creating thread. A retired or
/// foreign ticket can only continue with the original control procedure.
unsafe extern "C" fn defaults_tree_input(
    tree: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    ticket: u64,
) -> i64 {
    let state =
        InspectorContext::<DefaultTree>::lookup(std::ptr::without_provenance_mut(ticket as usize));
    let control = state.as_ref().and_then(|d| d.control.get());
    if msg == 130 {
        if let Some(control) = control.filter(|c| c.handle.get() == tree) {
            control.handle.set(null_mut());
        }
        unsafe { RemoveWindowSubclass(tree, defaults_tree_input, sid) };
    } else if matches!(msg, 513 | 256) {
        if let (Some(state), Some(control)) = (&state, control.filter(|c| c.live() == Some(tree))) {
            if let Some(window) = control.owner.window() {
                if state.input(window, msg, wp, lp) || control.live() != Some(tree) {
                    return 0;
                }
            }
        }
    }
    unsafe { DefSubclassProc(tree, msg, wp, lp) }
}

/// # Safety
/// Run with the editor UI and its scene library on the editor thread.
/// An optional initial section must be a readable terminated key.
#[no_mangle]
pub unsafe extern "C" fn default_settings(first: *mut i8) {
    if !on_editor_thread() {
        return;
    }
    let initial = (!first.is_null()).then(|| unsafe { CStr::from_ptr(first) }.to_owned());
    let items = unsafe { PlanRef::from_raw(scene_library().data) }.field(c"defaultSections");
    let state = std::rc::Rc::new(DefaultTree::new(items, initial));
    let Some(callback) = InspectorContext::register(state.clone()) else {
        return;
    };
    let ticket = callback.token().addr() as u64;
    // SAFETY: the ticket stays registered until the modal call returns.
    // Nested calls pin the Rust state independently of window destruction.
    unsafe {
        run_dialog(app().main.get(), 222, move |window, msg, wp, lp| {
            state.message(window, ticket, msg, wp, lp)
        })
    };
}

#[test]
fn default_search_preserves_ranking_group_visibility_and_ranges() {
    let items=json::Owned::from_bytes(br#"[
        {"label":"Doors","children":[{"id":"a","label":"Interior door","keywords":"room"},{"id":"b","label":"Doorway"}]},
        {"label":"Floors","children":[{"id":"c","label":"Height","keywords":"ceiling bedroom"}]},
        {"id":"d","label":"Doors"}
    ]"#).unwrap();
    let rows = DefaultRows::read(items.view());
    std::mem::drop(items);
    let query = |s: &str| rows.filter(&s.encode_utf16().collect::<Vec<_>>());
    assert_eq!(query("DoOrS"), Some(5));
    assert!(rows.items[2].visible.get());
    assert_eq!(query(" \t ceiLING   bedRoom"), Some(4));
    assert!(rows.items[3].visible.get());
    assert!(!rows.items[0].visible.get());
    assert_eq!(query("unknown"), None);
    assert_eq!(query(""), Some(0));
    rows.choose(1, false, false, |_| true);
    rows.choose(4, false, true, |_| true);
    let selected = |row: &TreeRow| row.parent != Some(0);
    assert_eq!(
        rows.selected(selected)
            .map(|r| r.id.as_c_str())
            .collect::<Vec<_>>(),
        [c"c"]
    );
    rows.choose(0, true, false, selected);
    assert_eq!(
        rows.selected(selected)
            .map(|r| r.id.as_c_str())
            .collect::<Vec<_>>(),
        [c"a", c"b", c"c"]
    );
}

#[test]
fn stale_tree_tags_cannot_target_a_reused_tree_handle() {
    let sections = json::Owned::from_bytes(br#"[{"id":"first"},{"id":"second"}]"#).unwrap();
    let tree = DefaultTree::new(sections.view(), None);
    tree.generation.set(2);
    let handle = std::ptr::without_provenance_mut(40);
    tree.rows.items[1].node.set(Some(TreeNode(40)));
    assert_eq!(tree.event_row(handle, control_tag(1, 1).unwrap()), None);
    assert_eq!(tree.event_row(handle, control_tag(2, 0).unwrap()), None);
    assert_eq!(tree.event_row(handle, control_tag(2, 1).unwrap()), Some(1));
}
