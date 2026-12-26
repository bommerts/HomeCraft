use crate::*;
use std::ffi::CStr;

/// The fallback is a catalog name, a saved item property, a static layer
/// name, or part of the group name. Each is borrowed for this lookup.
pub(crate) fn group_layer_name<'a>(
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    group: &'a CStr,
    o: PlanRef<'a>,
) -> &'a CStr {
    match group.to_bytes() {
        b"cadImports" => return c"cad-import",
        b"framingLines" => return framing_layer_for(o),
        b"walls" if o.is(c"kind", c"slab-footing") => return c"foundation",
        b"walls" if o.is(c"kind", c"deck-railing") => return c"decks",
        _ => {}
    }
    if o.has(c"section") && o.has(c"position") {
        return c"section-markers";
    }
    if o.has(c"dxfLayer") && o.text(c"layer").is_empty() {
        return c"cad-import";
    }
    if !o.is_null() {
        if group == c"dimensions" {
            return dimension_layer(drawing, o);
        }
        if group == c"annotations" {
            return annotation_layer(lib, o);
        }
    }
    let group = group
        .to_bytes_with_nul()
        .strip_prefix(b"terrain.")
        .and_then(|s| CStr::from_bytes_with_nul(s).ok())
        .unwrap_or(group);
    match group.to_bytes() {
        b"objects" => {
            let layer = catalog_definition(lib, o).text(c"layer");
            if layer.is_empty() {
                c"objects"
            } else {
                layer
            }
        }
        b"openings" => {
            if o.is(c"kind", c"window") {
                c"windows"
            } else {
                c"doors"
            }
        }
        b"mepRuns" => {
            if o.text(c"kind").to_bytes().windows(4).any(|s| s == b"duct") {
                c"hvac"
            } else {
                c"plumbing"
            }
        }
        b"annotations" | b"dimensions" | b"cadShapes" | b"cadBlocks" => {
            let name = o.text(c"layer");
            if !name.is_empty() {
                name
            } else if group == c"annotations" {
                c"text"
            } else if group == c"dimensions" {
                c"dimensions"
            } else if o.flag(c"construction") {
                c"cad-construction"
            } else {
                c"cad"
            }
        }
        b"roomTags" => c"room-labels",
        b"livingAreaLabels" => c"living-area",
        b"planSchedules" => c"schedules",
        b"countertops" | b"backsplashes" => c"cabinets",
        b"roofPlanes" | b"dormers" | b"skylights" => c"roof",
        b"gableLines" => c"roof-gable-lines",
        b"paved" | b"fences" | b"propertyLines" | b"terrainWalls" => c"site",
        b"terrain" | b"points" | b"lines" | b"breaks" | b"modifiers" => c"terrain",
        b"wires" => c"electrical-wiring",
        b"walkPaths" => c"walk-paths",
        b"sunAngles" | b"sunShadows" => c"sun-angles",
        b"framingMembers" => c"framing",
        b"wallRegions" => c"wall-regions",
        b"moldingPolylines" => c"moldings",
        b"cornerTrims" => c"corner-trim",
        b"ceilingPlanes" => c"ceiling-planes",
        b"piers" => c"footings",
        b"slabs" => c"slabs",
        _ => group,
    }
}

pub(crate) fn group_locked(
    lib: PlanRef<'_>,
    drawing: PlanRef<'_>,
    group: &CStr,
    item: PlanRef<'_>,
) -> bool {
    let locks = drawing.field(c"layerLocks");
    if item.is_null() || locks.count() == 0 {
        return false;
    }
    let fallback = group_layer_name(lib, drawing, group, item);
    let name = assigned_layer(drawing, group, item, Some(fallback)).unwrap_or(fallback);
    !name.is_empty() && locks.flag(name)
}

/// # Safety
/// The group is terminated and the item is readable. Any source tree or
/// string that supplies the returned name must outlive use of the name.
#[no_mangle]
pub unsafe extern "C" fn group_layer(group: *mut i8, o: *mut Json) -> *mut i8 {
    if group.is_null() {
        return c"".as_ptr().cast_mut();
    }
    let lib = if rendering_copy() || editor_available() {
        scene_library().data
    } else {
        null_mut()
    };
    unsafe {
        group_layer_name(
            PlanRef::from_raw(lib),
            PlanRef::from_raw(plan()),
            CStr::from_ptr(group),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

#[no_mangle]
pub unsafe extern "C" fn default_layer(o: *mut Json) -> *mut i8 {
    if !o.is_null() && o == app().preview_member.get() {
        return c"framing".as_ptr().cast_mut();
    }
    return group_layer(entity_group(plan(), o), o);
}

/// # Safety
/// Any non-null name is terminated. The drawing stays readable.
#[no_mangle]
pub unsafe extern "C" fn layer_locked(key: *mut i8) -> bool {
    if key.is_null() {
        return false;
    }
    let key = unsafe { CStr::from_ptr(key) };
    !key.is_empty()
        && unsafe { PlanRef::from_raw(plan()) }
            .field(c"layerLocks")
            .flag(key)
}

/// # Safety
/// Called with a live item or null on the editor thread. The drawing,
/// preview and catalog remain readable throughout the lookup.
#[no_mangle]
pub unsafe extern "C" fn item_locked(o: *mut Json) -> bool {
    if !editor_available() || o.is_null() {
        return false;
    }
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing.field(c"layerLocks").count() == 0 {
        return false;
    }
    let item = unsafe { PlanRef::from_raw(o) };
    let group = unsafe { CStr::from_ptr(entity_group(plan(), o)) };
    if o == app().preview_member.get() {
        let layer = assigned_layer(drawing, group, item, Some(c"framing")).unwrap_or(c"framing");
        return drawing.field(c"layerLocks").flag(layer);
    }
    group_locked(
        unsafe { PlanRef::from_raw(scene_library().data) },
        drawing,
        group,
        item,
    )
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn terrain_and_named_layer_fallbacks_borrow_the_right_source() {
        let empty = PlanRef::empty();
        let lib = json::Owned::from_bytes(br#"{"items":{"lamp":{"layer":"lights"}}}"#).unwrap();
        let item =
            json::Owned::from_bytes(br#"{"id":"abc","catalogId":"lamp","kind":"window"}"#).unwrap();
        let drawing=json::Owned::from_bytes(br#"{"layerLocks":{"windows":true,"lights":true,"override":true},"objectLayers":{"wall:abc":"override"}}"#).unwrap();
        let layer = |g: &'static CStr| group_layer_name(lib.view(), drawing.view(), g, item.view());
        assert_eq!(layer(c"terrain.fences"), c"site");
        assert_eq!(layer(c"terrain.test"), c"test");
        assert_eq!(layer(c"objects"), c"lights");
        assert_eq!(layer(c"openings"), c"windows");
        assert_eq!(layer(c"annotations"), c"text");
        assert_eq!(
            group_layer_name(empty, empty, c"dimensions", empty),
            c"dimensions"
        );
        for g in [c"objects", c"openings", c"walls"] {
            assert!(group_locked(lib.view(), drawing.view(), g, item.view()));
        }
        assert!(!group_locked(
            lib.view(),
            drawing.view(),
            c"roofPlanes",
            item.view()
        ));
    }
}

fn on_secondary_layer(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    selected: SelectedRow<'_>,
    key: &CStr,
) -> bool {
    let (item, group) = (selected.row, selected.group);
    let matches = |name: &CStr| display_layer(drawing, group, item, name) == key;
    if layer_for_label(library, drawing, group, item).is_some_and(matches) {
        return true;
    }
    if group == c"roomTags" {
        return matches(c"rooms")
            || matches(c"room-dims")
            || (room_platform_kind(library, drawing, item).is_some() && matches(c"decks"));
    }
    group == c"cadImports"
        && display_layer(drawing, group, item, c"").is_empty()
        && item
            .field(c"layerMap")
            .children()
            .any(|entry| entry.as_text() == key)
}

/// # Safety
/// The current drawing, library and temporary selection stores remain
/// readable. No UI messages are sent while selection slots are removed.
unsafe fn deselect_locked(secondary: Option<&CStr>) {
    if !editor_available() {
        return;
    }
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing.field(c"layerLocks").count() == 0 {
        return;
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let rows = unsafe { selection_slots(drawing, &editor) };
    for (i, row) in rows.into_iter().enumerate().rev() {
        let discard = row.is_none_or(|row| match secondary {
            None => locked_row(library, drawing, row),
            Some(key) => on_secondary_layer(library, drawing, row, key),
        });
        if discard {
            let item = editor.selection_at(i as i32);
            editor.context_selection.set(false);
            editor.dim_extensions.set(false);
            editor.toggle_item(item);
        }
    }
}

/// # Safety
/// The current drawing and selection stores must remain live.
#[no_mangle]
pub unsafe extern "C" fn clear_locked_selection() {
    unsafe { deselect_locked(None) };
}

fn update_layer_lock(mut drawing: PlanEdit<'_>, key: &CStr, on: bool) {
    if key.is_empty() {
        return;
    }
    if on {
        drawing.ensure_object(c"layerLocks").set_flag(key, true);
    } else if drawing.view().has(c"layerLocks") {
        let mut locks = drawing.field(c"layerLocks");
        locks.unset(key);
        if locks.view().count() == 0 {
            drawing.unset(c"layerLocks");
        }
    }
}

/// # Safety
/// The editor owns an editable drawing. Lend a name independent of
/// the drawing for the entire update.
pub(crate) unsafe fn change_layer_lock(key: &CStr, on: bool) {
    if !editor_available() || key.is_empty() {
        return;
    }
    update_layer_lock(unsafe { PlanEdit::from_raw(plan()) }, key, on);
    if on {
        // A primary match may promote a secondary match. Check the
        // surviving order again for labels and imported layer mappings.
        unsafe {
            deselect_locked(None);
            deselect_locked(Some(key));
        }
    }
}

/// # Safety
/// The live editor owns the drawing and selection. The key is terminated
/// and copied before the map holding any previous lock is edited.
#[no_mangle]
pub unsafe extern "C" fn set_layer_locked(key: *mut i8, on: bool) {
    if key.is_null() || !editor_available() {
        return;
    }
    let name = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { change_layer_lock(&name, on) };
}

fn layer_definition<'a>(library: PlanRef<'a>, drawing: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
    if let Some(id) = key
        .to_bytes_with_nul()
        .strip_prefix(b"user:")
        .and_then(|s| CStr::from_bytes_with_nul(s).ok())
    {
        drawing.field(c"userLayers").find_id(id)
    } else {
        library.field(c"layers").find_id(key)
    }
}

pub(crate) fn layer_caption<'a>(
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    key: &'a CStr,
) -> &'a CStr {
    let name = key
        .to_bytes_with_nul()
        .strip_prefix(b"cad:")
        .and_then(|s| CStr::from_bytes_with_nul(s).ok())
        .unwrap_or_else(|| layer_definition(library, drawing, key).text(c"name"));
    if name.is_empty() {
        key
    } else {
        name
    }
}

/// # Safety
/// The key must be terminated. The result is read-only and may borrow
/// text from the key, the current drawing or the catalog.
#[no_mangle]
pub unsafe extern "C" fn layer_display_name(key: *mut i8) -> *mut i8 {
    if key.is_null() {
        return c"".as_ptr().cast_mut();
    }
    unsafe {
        layer_caption(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            CStr::from_ptr(key),
        )
    }
    .as_ptr()
    .cast_mut()
}

#[test]
fn layer_captions_resolve_custom_names_and_keep_empty_suffixes() {
    let library =
        json::Owned::from_bytes(br#"{"layers":[{"id":"walls","name":"Walls"}]}"#).unwrap();
    let plan = json::Owned::from_bytes(br#"{"userLayers":[{"id":"notes","name":"Annotations"}]}"#)
        .unwrap();
    for (key, want) in [
        (c"walls", c"Walls"),
        (c"user:notes", c"Annotations"),
        (c"cad:Lot 1", c"Lot 1"),
        (c"cad:", c"cad:"),
        (c"user:", c"user:"),
        (c"unknown", c"unknown"),
    ] {
        assert_eq!(layer_caption(library.view(), plan.view(), key), want);
    }
}

/// The temporary room store and the preview are separate from the
/// drawing. Only an actual override needs to materialize a room tag.
enum LayerTarget {
    Stored(&'static CStr, i32),
    Automatic { tag: i32, room: i32 },
    Preview,
}

impl LayerTarget {
    fn locate(item: SelectedRow<'_>, temporary: PlanRef<'_>, faces: FaceView<'_>) -> Option<Self> {
        match item.source {
            SelectionOrigin::Stored => Some(Self::Stored(item.group, item.index)),
            SelectionOrigin::TemporaryRoom => Some(Self::Automatic {
                tag: temporary
                    .field(c"roomTags")
                    .child_index(item.row.as_ptr().cast_mut())?,
                room: faces.room_at(item.row.point(c"at")),
            }),
            SelectionOrigin::FramingPreview => Some(Self::Preview),
        }
    }

    fn assign(
        self,
        library: PlanRef<'_>,
        drawing: &mut PlanEdit<'_>,
        temporary: PlanRef<'_>,
        layer: &CStr,
        bind: impl FnOnce(&mut PlanEdit<'_>, i32) -> Option<i32>,
    ) -> bool {
        let (group, index) = match self {
            Self::Stored(group, index) => (group, index),
            Self::Preview => return true,
            Self::Automatic { tag, room } => {
                let item = temporary.field(c"roomTags").at(tag);
                if item.is_null() {
                    return false;
                }
                if layer.is_empty()
                    || layer == group_layer_name(library, drawing.view(), c"roomTags", item)
                {
                    clear_room_layer(drawing, item);
                    return true;
                }
                let Some(i) = bind(drawing, room) else {
                    return false;
                };
                (c"roomTags", i)
            }
        };
        let item = layer_row(drawing.view(), group, index);
        if item.is_null() {
            return false;
        }
        let fallback = group_layer_name(library, drawing.view(), group, item);
        let name = (!layer.is_empty() && layer != fallback).then_some(layer);
        set_row_layer(drawing, group, index, name);
        true
    }
}

fn selected_layer<'a>(
    lib: PlanRef<'a>,
    drawing: PlanRef<'a>,
    item: SelectedRow<'a>,
) -> (&'a CStr, &'a CStr) {
    if item.source == SelectionOrigin::FramingPreview {
        return (c"framing", c"framing");
    }
    let fallback = group_layer_name(lib, drawing, item.group, item.row);
    (
        display_layer(drawing, item.group, item.row, fallback),
        fallback,
    )
}

/// # Safety
/// The active editor owns the drawing, preview and temporary tags. Lend
/// an independent layer name. Binding an automatic room may append a tag
/// and update selection identities, so resolve the whole batch first.
unsafe fn assign_targets(single: Option<*mut Json>, layer: &CStr) -> bool {
    if !editor_available() {
        return false;
    }
    let editor = app();
    let (library, temporary) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(editor.room_refs.get()),
        )
    };
    let Some(targets) = ({
        let (drawing, faces) = unsafe {
            (
                PlanRef::from_raw(plan()),
                FaceView::from_raw(editor.faces.as_ptr()),
            )
        };
        if let Some(identity) = single {
            let preview = unsafe { PlanRef::from_raw(editor.preview_member.get()) };
            SelectedRow::resolve(drawing, temporary, preview, identity)
                .and_then(|item| LayerTarget::locate(item, temporary, faces))
                .map(|t| vec![t])
        } else {
            unsafe { selection_slots(drawing, &editor) }
                .into_iter()
                .map(|item| LayerTarget::locate(item?, temporary, faces))
                .collect::<Option<Vec<_>>>()
        }
    }) else {
        return false;
    };
    let mut drawing = unsafe { PlanEdit::from_raw(plan()) };
    let level = drawing
        .view()
        .field(c"levels")
        .at(editor.level.get())
        .id()
        .to_owned();
    for target in targets {
        if !target.assign(library, &mut drawing, temporary, layer, |drawing, index| {
            // SAFETY: the read-only graph view ended above. Only this
            // checked room slot can be changed during the append.
            unsafe { bind_room(editor.faces.as_ptr(), index, &level, drawing) }
        }) {
            return false;
        }
    }
    true
}

/// # Safety
/// The editor keeps its current selection and plan exclusively available.
/// Use a layer name independent of the drawing.
pub(crate) unsafe fn assign_selection_layer(layer: &CStr) -> bool {
    unsafe { assign_targets(None, layer) }
}

/// # Safety
/// The editor owns the plan and selection stores. A non-null layer
/// name must be terminated and readable until copied.
#[no_mangle]
pub unsafe extern "C" fn assign_layer(o: *mut Json, layer: *mut i8) {
    if o.is_null() || !editor_available() {
        return;
    }
    let name = if layer.is_null() {
        CString::default()
    } else {
        unsafe { CStr::from_ptr(layer) }.to_owned()
    };
    unsafe { assign_targets(Some(o), &name) };
}

/// # Safety
/// Use an active editor and its current picked identity. Finish the
/// lookup before dispatching a tool change or updating the selection.
pub(crate) unsafe fn pick_or_paint_layer(key: *mut Json, picking: bool) {
    if key.is_null() || !on_editor_thread() {
        return;
    }
    let editor = app();
    let (lib, drawing, temporary, preview) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(editor.room_refs.get()),
            PlanRef::from_raw(editor.preview_member.get()),
        )
    };
    let Some(item) = SelectedRow::resolve(drawing, temporary, preview, key) else {
        return;
    };
    let (current, default) = selected_layer(lib, drawing, item);
    if picking {
        editor.picked_layer.set(fixed_text(current));
        unsafe { edit_mode(LAYER_PAINT) };
        return;
    }
    let stored = editor.picked_layer.get();
    let layer = fixed_cstr(&stored);
    if locked_row(lib, drawing, item) || current == if layer.is_empty() { default } else { layer } {
        return;
    }
    if unsafe { assign_targets(Some(key), layer) } {
        unsafe {
            clear_locked_selection();
            changed(true);
        }
    }
}

#[test]
fn layer_assignments_materialize_rooms_only_for_real_overrides() {
    let mut plan = json::Owned::from_bytes(br#"{"roomTags":[{"id":"saved"}]}"#).unwrap();
    let refs = json::Owned::from_bytes(br#"{"roomTags":[{"id":"temporary"}]}"#).unwrap();
    let target = || LayerTarget::Automatic { room: 3, tag: 0 };
    assert!(target().assign(
        PlanRef::empty(),
        &mut plan.edit(),
        refs.view(),
        c"",
        |_, _| panic!("unexpected room edit")
    ));
    assert!(target().assign(
        PlanRef::empty(),
        &mut plan.edit(),
        refs.view(),
        c"user:one",
        |_, i| {
            assert_eq!(i, 3);
            Some(0)
        }
    ));
    assert!(plan
        .view()
        .field(c"objectLayers")
        .is(c"room:saved", c"user:one"));
    assert!(!plan.view().field(c"objectLayers").has(c"room:temporary"));
}

#[test]
fn layer_edits_handle_single_owners_and_reject_missing_slots() {
    let mut plan = json::Owned::from_bytes(br#"{"terrain":{"points":[{"id":"x"}]}}"#).unwrap();
    let mut set = |group, index| {
        LayerTarget::Stored(group, index).assign(
            PlanRef::empty(),
            &mut plan.edit(),
            PlanRef::empty(),
            c"user:one",
            |_, _| None,
        )
    };
    assert!(set(c"terrain", -1));
    assert!(set(c"points", 0));
    assert!(!set(c"points", 1));
    assert!(!set(c"points", -1));
    let layers = plan.view().field(c"objectLayers");
    assert_eq!(layers.count(), 2);
    assert!(layers.is(c"terrain:terrain", c"user:one"));
    assert!(layers.is(c"elev-point:x", c"user:one"));
}

fn remove_layer_values(mut table: PlanEdit<'_>, key: &CStr) {
    for i in (0..table.view().count()).rev() {
        if table.view().at(i).as_text() == key {
            table.remove(i);
        }
    }
}

fn clear_layer_names(mut rows: PlanEdit<'_>, key: &CStr) {
    for i in 0..rows.view().count() {
        let mut row = rows.at(i);
        if row.view().is(c"layer", key) {
            row.unset(c"layer");
        }
    }
}

fn remove_user_layer(mut drawing: PlanEdit<'_>, key: &CStr) -> bool {
    let Some(id) = key
        .to_bytes_with_nul()
        .strip_prefix(b"user:")
        .and_then(|b| CStr::from_bytes_with_nul(b).ok())
    else {
        return false;
    };
    let definitions = drawing.view().field(c"userLayers");
    let Some(index) = (0..definitions.count()).find(|&i| definitions.at(i).is(c"id", id)) else {
        return false;
    };
    remove_layer_values(drawing.field(c"objectLayers"), key);
    let mut sets = drawing.field(c"layerSets");
    for i in 0..sets.view().count() {
        sets.at(i).field(c"overrides").unset(key);
    }
    drawing.field(c"layers3d").unset(key);
    update_layer_lock(drawing.reborrow(), key, false);
    let mut imports = drawing.field(c"cadImports");
    for i in 0..imports.view().count() {
        let mut item = imports.at(i);
        remove_layer_values(item.field(c"layerMap"), key);
        if item.view().field(c"layerMap").count() == 0 {
            item.unset(c"layerMap");
        }
    }
    for group in [c"cadShapes", c"cadBlocks", c"annotations"] {
        clear_layer_names(drawing.field(group), key);
    }
    let mut blocks = drawing.field(c"cadBlockDefs");
    for i in 0..blocks.view().count() {
        let mut block = blocks.at(i);
        for group in [c"shapes", c"texts"] {
            clear_layer_names(block.field(group), key);
        }
    }
    let mut defaults = drawing.field(c"settings").into_field(c"cadDefaults");
    if defaults.view().is(c"layer", key) {
        defaults.unset(c"layer");
    }
    drawing.field(c"userLayers").remove(index);
    true
}

/// # Safety
/// The drawing is exclusively editable on its owning thread. The name
/// belongs to the caller and is independent of the layer assignments.
unsafe fn forget_layer(key: &CStr) -> bool {
    if !editor_available() || !remove_user_layer(unsafe { PlanEdit::from_raw(plan()) }, key) {
        return false;
    }
    let editor = app();
    if key == fixed_cstr(&editor.picked_layer.get()) {
        editor.picked_layer.set([0; 512]);
        if editor.edit_mode.get() == LAYER_PAINT {
            editor.edit_mode.set(0);
        }
    }
    true
}

/// # Safety
/// The editor owns the drawing. A supplied name must be terminated.
/// It can belong to an override which is itself being removed.
#[no_mangle]
pub unsafe extern "C" fn remove_layer(key: *mut i8) -> bool {
    if key.is_null() || !editor_available() {
        return false;
    }
    let name = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { forget_layer(&name) }
}

#[test]
fn removing_a_layer_keeps_other_cad_bindings_and_clears_the_final_lock() {
    let mut plan = json::Owned::from_bytes(
        br#"{
        "userLayers":[{"id":"a"},{"id":"b"}],
        "layerLocks":{"user:a":true},
        "layerSets":[{"overrides":{"user:a":true,"user:b":false}}],
        "cadImports":[{"layerMap":{"aa":"user:a","bb":"user:b"}},{"layerMap":{"cc":"user:a"}}],
        "cadBlockDefs":[{"shapes":[{"layer":"user:a"}],"texts":[{"layer":"user:b"}]}],
        "settings":{"cadDefaults":{"layer":"user:a"}},
        "objectLayers":{"wall:w":"user:a","wire:x":"user:b"}
    }"#,
    )
    .unwrap();
    let before = plan.view().stamp(0);
    assert!(!remove_user_layer(plan.edit(), c"walls"));
    assert!(!remove_user_layer(plan.edit(), c"user:absent"));
    assert_eq!(plan.view().stamp(0), before);
    assert!(remove_user_layer(plan.edit(), c"user:a"));
    let drawing = plan.view();
    assert_eq!(drawing.field(c"userLayers").at(0).id(), c"b");
    assert!(!drawing.has(c"layerLocks"));
    assert_eq!(
        drawing
            .field(c"layerSets")
            .at(0)
            .field(c"overrides")
            .count(),
        1
    );
    let imports = drawing.field(c"cadImports");
    assert!(imports.at(0).field(c"layerMap").is(c"bb", c"user:b"));
    assert!(!imports.at(1).has(c"layerMap"));
    let block = drawing.field(c"cadBlockDefs").at(0);
    assert!(!block.field(c"shapes").at(0).has(c"layer"));
    assert!(block.field(c"texts").at(0).is(c"layer", c"user:b"));
    assert!(!drawing.property(c"settings.cadDefaults").has(c"layer"));
    assert_eq!(drawing.field(c"objectLayers").count(), 1);
}

fn layer_name(item: PlanRef<'_>, custom: bool, capacity: usize) -> std::ffi::CString {
    let prefix = if custom { c"user:" } else { c"" };
    bounded_label(&[prefix, item.id()], capacity.saturating_sub(1))
}

/// Preserve catalog, user, then imported layer order. The destination is
/// independent of the sources and may already contain a default option.
pub(crate) fn append_layer_choices(
    mut items: PlanEdit<'_>,
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    grouped: bool,
) {
    let imported = imported_layer_rows(drawing);
    for (index, group) in [
        library.field(c"layers"),
        drawing.field(c"userLayers"),
        imported.view(),
    ]
    .into_iter()
    .enumerate()
    {
        let custom = index == 1;
        for item in group.children() {
            if index == 0 && item.is(c"id", c"overlay") {
                continue;
            }
            let key = layer_name(item, custom, 512);
            let mut row = items.append_object();
            let name = item.text(c"name");
            if grouped {
                let section = if custom {
                    c"User Defined"
                } else {
                    item.text(c"group")
                };
                row.set_text(c"label", &bounded_label(&[section, c"  /  ", name], 1023));
                row.set_text(
                    c"hint",
                    if layer_visible(drawing, &key, false) {
                        c"Visible in the active plan view"
                    } else {
                        c"Hidden in the active plan view"
                    },
                );
            } else {
                row.set_text(c"label", name);
            }
            row.set_text(c"id", &key);
        }
    }
}

/// # Safety
/// Supply an exclusive list independent of the editor's plan and catalog.
#[no_mangle]
pub unsafe extern "C" fn layer_choices(items: *mut Json, grouped: bool) {
    if !editor_available() || items.is_null() {
        return;
    }
    // SAFETY: synchronous read of both live roots. Only the output changes.
    unsafe {
        append_layer_choices(
            PlanEdit::from_raw(items),
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            grouped,
        )
    }
}

fn valid_layer_name(entry: PlanRef<'_>) -> CString {
    let name = trimmed_name(entry.text(c"name"));
    if name.is_empty() {
        c"New Layer".to_owned()
    } else {
        name
    }
}

fn new_layer_fields(assign: bool) -> InspectorFields {
    let mut fields = InspectorFields::default();
    let page = wide_str!("Layer");
    fields.add(page, c"name", wide_str!("Name"), LABEL);
    fields
        .add(page, c"visible", wide_str!("Show in plan"), CHECK_BOX)
        .initial(1.);
    fields
        .add(page, c"visible3d", wide_str!("Show in 3D"), CHECK_BOX)
        .initial(1.);
    if assign {
        fields
            .add(
                page,
                c"assign",
                wide_str!("Move selection to layer"),
                CHECK_BOX,
            )
            .initial(1.);
    }
    fields
}

fn add_user_layer(mut drawing: PlanEdit<'_>, values: PlanRef<'_>) -> Option<CString> {
    if drawing.view().field(c"userLayers").count() >= 256 {
        return None;
    }
    let mut entry = drawing.append_entity(c"userLayers", None);
    if entry.view().is_null() {
        return None;
    }
    entry.set_text(c"name", &valid_layer_name(values));
    for key in [c"visible", c"visible3d"] {
        entry.set_flag(key, values.option(key, true));
    }
    Some(layer_name(entry.view(), true, 256))
}

/// # Safety
/// Use the current editor. The inspector edits a private draft. Check
/// both the selection and plan again after its nested message loop.
unsafe fn new_layer(paint: bool) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let assign = !paint && selection_count() != 0;
    let mut values = json::Owned::empty_object();
    values.edit().set_text(c"name", c"New Layer");
    if !unsafe { new_layer_fields(assign).edit(wide_str!("New Layer"), &mut values) }
        || !unsafe { mark.current() }
    {
        return;
    }
    if unsafe { PlanRef::from_raw(plan()) }
        .field(c"userLayers")
        .count()
        >= 256
    {
        unsafe { notice(wide_ptr!("Each plan supports 256 custom layers.")) };
        return;
    }
    let Some(drawing) = DrawingMark::capture() else {
        return;
    };
    let Some(key) = add_user_layer(unsafe { PlanEdit::from_raw(plan()) }, values.view()) else {
        return;
    };
    let ok = !assign
        || !values.view().option(c"assign", true)
        || unsafe { assign_selection_layer(&key) };
    unsafe { changed(ok) };
    // A refresh can load a different document or undo an invalid edit.
    if ok
        && paint
        && drawing.same_drawing()
        && !layer_definition(PlanRef::empty(), unsafe { PlanRef::from_raw(plan()) }, &key).is_null()
    {
        app().picked_layer.set(fixed_text(&key));
        unsafe { edit_mode(LAYER_PAINT) };
    }
}

fn layer_fields(custom: bool) -> InspectorFields {
    let page = wide_str!("Display");
    let mut fields = InspectorFields::default();
    fields.add(page, c"plan", wide_str!("Active plan view"), CHECK_BOX);
    fields.add(page, c"3d", wide_str!("3D views"), CHECK_BOX);
    fields.add(page, c"locked", wide_str!("Lock selection"), CHECK_BOX);
    fields.add(
        page,
        c"name",
        wide_str!("Layer name"),
        if custom { LABEL } else { READ_FIELD },
    );
    if custom {
        fields.add(page, c"delete", wide_str!("Delete user layer"), CHECK_BOX);
    }
    fields
}

fn custom_layer_index(drawing: PlanRef<'_>, key: &CStr) -> Option<i32> {
    let id = CStr::from_bytes_with_nul(key.to_bytes_with_nul().strip_prefix(b"user:")?).ok()?;
    drawing.field(c"userLayers").id_index(id)
}

fn layer_draft(library: PlanRef<'_>, drawing: PlanRef<'_>, key: &CStr) -> json::Owned {
    let mut values = json::Owned::empty_object();
    values.edit().set_flag(
        c"locked",
        !key.is_empty() && drawing.field(c"layerLocks").flag(key),
    );
    values
        .edit()
        .set_text(c"name", layer_caption(library, drawing, key));
    values
        .edit()
        .set_flag(c"plan", layer_visible(drawing, key, false));
    values
        .edit()
        .set_flag(c"3d", layer_visible(drawing, key, true));
    values
}

fn save_layer(mut drawing: PlanEdit<'_>, key: &CStr, values: PlanRef<'_>, custom: bool) -> bool {
    if custom {
        let Some(index) = custom_layer_index(drawing.view(), key) else {
            return false;
        };
        drawing
            .field(c"userLayers")
            .at(index)
            .set_text(c"name", &valid_layer_name(values));
    }
    set_layer_visibility(drawing.reborrow(), key, false, values.flag(c"plan"));
    set_layer_visibility(drawing, key, true, values.flag(c"3d"));
    true
}

/// # Safety
/// Use the current editor. The key is copied before opening any window.
/// Retain no editable layer or drawing references across either prompt.
pub(crate) unsafe fn edit_layer(source: &CStr) {
    let key = bounded_label(&[source], 511);
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let owner = if let Some(i) = custom_layer_index(drawing, &key) {
        let item = drawing.field(c"userLayers").at(i);
        let Some(row) = DrawingRow::capture(drawing, c"userLayers", item.as_ptr().cast_mut())
        else {
            return;
        };
        Some(row)
    } else {
        None
    };
    let custom = owner.is_some();
    let current=|| unsafe{mark.current()} && owner.is_none_or(|row|row.locate(unsafe{PlanRef::from_raw(plan())}).is_some());
    let mut values = layer_draft(library, drawing, &key);
    if !unsafe { layer_fields(custom).edit(wide_str!("Layer Properties"), &mut values) }
        || !current()
    {
        return;
    }
    if custom && values.view().flag(c"delete") {
        let answer = unsafe {
            native_prompt(
                app().main.get(),
                wide_ptr!("Delete this layer and move its items to their default layers?"),
                wide_ptr!("Delete Layer"),
                4 | 32,
            )
        };
        if answer == 6 && current() && unsafe { forget_layer(&key) } {
            unsafe { changed(true) };
        }
        return;
    }
    if save_layer(
        unsafe { PlanEdit::from_raw(plan()) },
        &key,
        values.view(),
        custom,
    ) {
        unsafe {
            change_layer_lock(&key, values.view().flag(c"locked"));
            changed(true);
        }
    }
}

/// # Safety
/// The supplied key must be terminated until copied. The editor owns
/// the drawing and the dialog's parent on this thread.
#[no_mangle]
pub unsafe extern "C" fn layer_properties(source: *mut i8) {
    if source.is_null() || !on_editor_thread() {
        return;
    }
    let key = unsafe { CStr::from_ptr(source) }.to_owned();
    unsafe { edit_layer(&key) };
}

fn layer_options(library: PlanRef<'_>, drawing: PlanRef<'_>, manage: bool) -> json::Owned {
    let mut rows = json::Owned::empty_array();
    let mut choices = rows.edit();
    let mut first = choices.append_object();
    first.set_text(c"label", c"New Layer...");
    first.set_text(c"hint", c"Create a layer for this plan.");
    if !manage {
        let mut default = choices.append_object();
        default.set_text(c"label", c"Use default layer");
        default.set_text(c"hint", c"Restore items to their usual layers.");
        default.set_text(c"id", c"");
    }
    append_layer_choices(rows.edit(), library, drawing, true);
    rows
}

fn layer_option(
    rows: PlanRef<'_>,
    drawing: PlanRef<'_>,
    picked: &CStr,
    first: &CStr,
    paint: bool,
) -> i32 {
    let custom;
    let active = if !paint {
        first
    } else if !picked.is_empty() && rows.id_index(picked).is_some() {
        picked
    } else if drawing.field(c"userLayers").count() > 0 {
        custom = layer_name(drawing.field(c"userLayers").at(0), true, 512);
        &custom
    } else {
        c"cad"
    };
    (1..rows.count())
        .find(|&i| rows.at(i).id() == active)
        .unwrap_or(0)
}

/// # Safety
/// Supply the current editor. Only the detached choice list remains
/// in use while Windows displays the layer picker.
unsafe fn layer_props(mode: i32) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let (lib, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let rows = layer_options(lib, drawing, mode == MANAGE_LAYERS);
    let editor = app();
    let current = {
        let picked = editor.picked_layer.get();
        let first = unsafe {
            SelectedRow::resolve(
                drawing,
                PlanRef::from_raw(editor.room_refs.get()),
                PlanRef::from_raw(editor.preview_member.get()),
                editor.sel.get(),
            )
        }
        .map_or(c"", |row| selected_layer(lib, drawing, row).0);
        layer_option(
            rows.view(),
            drawing,
            fixed_cstr(&picked),
            first,
            mode == LAYER_PAINT,
        )
    };
    let choice = if mode == LAYER_PAINT && panel_visible(P_PROPERTIES) && current > 0 {
        current
    } else {
        let title: &[u16] = if mode == LAYER_PAINT {
            wide_str!("Paint Layer")
        } else {
            wide_str!("Layer Display Options")
        };
        let button: &[u16] = if mode == ENTITY_LAYER {
            wide_str!("Assign")
        } else {
            wide_str!("Select")
        };
        unsafe { ChoicePrompt::read(title, rows.view(), current, button).show(null_mut()) }
    };
    if choice < 0 || !unsafe { mark.current() } {
        return;
    }
    if choice == 0 {
        unsafe { new_layer(mode == LAYER_PAINT) };
        return;
    }
    let option = rows.view().at(choice);
    if option.is_null() {
        return;
    }
    let key = option.id();
    match mode {
        LAYER_PAINT => {
            editor.picked_layer.set(fixed_text(key));
            unsafe { edit_mode(LAYER_PAINT) };
        }
        ENTITY_LAYER => {
            if selection_count() != 0 {
                let ok = unsafe { assign_selection_layer(key) };
                unsafe { changed(ok) };
            }
        }
        _ => unsafe { edit_layer(key) },
    }
}

#[test]
fn default_layer_never_uses_an_empty_lock_key() {
    let plan = json::Owned::from_bytes(br#"{"layerLocks":{"":true,"walls":true}}"#).unwrap();
    let draft = |key| layer_draft(PlanRef::empty(), plan.view(), key);
    assert!(!draft(c"").view().flag(c"locked"));
    assert!(draft(c"walls").view().flag(c"locked"));
}

#[test]
fn layer_editor_keeps_control_order_and_custom_display_defaults() {
    let mut values = json::Owned::empty_object();
    let mut plan = json::Owned::from_bytes(
        br#"{"activeLayerSet":"a","layerSets":[{"id":"a","overrides":{}}],"layers3d":{}}"#,
    )
    .unwrap();
    assert_eq!(
        new_layer_fields(false).paths().collect::<Vec<_>>(),
        [c"name", c"visible", c"visible3d"]
    );
    assert_eq!(new_layer_fields(true).paths().last(), Some(c"assign"));
    assert_eq!(layer_fields(false).entry(3).unwrap().2, READ_FIELD);
    assert_eq!(layer_fields(true).entry(3).unwrap().2, LABEL);
    assert_eq!(layer_fields(true).paths().last(), Some(c"delete"));
    values.edit().set_text(c"name", c"  \t");
    let key = add_user_layer(plan.edit(), values.view()).unwrap();
    let mut draft = layer_draft(PlanRef::empty(), plan.view(), &key);
    assert_eq!(draft.view().text(c"name"), c"New Layer");
    assert!(draft.view().flag(c"plan") && draft.view().flag(c"3d"));
    draft.edit().set_flag(c"3d", false);
    draft.edit().set_text(c"name", c"   Rough-in   ");
    assert!(save_layer(plan.edit(), &key, draft.view(), true));
    assert_eq!(
        layer_caption(PlanRef::empty(), plan.view(), &key),
        c"Rough-in"
    );
    assert!(layer_visible(plan.view(), &key, false));
    assert!(!layer_visible(plan.view(), &key, true));
    assert!(remove_user_layer(plan.edit(), &key));
    assert!(!save_layer(plan.edit(), &key, draft.view(), true));
}

#[derive(Clone, Copy)]
enum PlanViewAction {
    Copy { suggest_name: bool },
    Rename,
    Reset,
    Delete,
    Connect,
    Detach,
    Switch(i32),
}

impl PlanViewAction {
    fn choice(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Copy { suggest_name: true }),
            1 => Some(Self::Rename),
            2 => Some(Self::Reset),
            3 => Some(Self::Delete),
            4 => Some(Self::Connect),
            5 => Some(Self::Detach),
            6.. => Some(Self::Switch(index - 6)),
            _ => None,
        }
    }

    fn initial_name(self, current: &CStr) -> CString {
        match self {
            Self::Copy {
                suggest_name: false,
            } => c"New Layer Set".to_owned(),
            Self::Copy { suggest_name: true } => {
                let bytes = current.to_bytes();
                let mut name = String::new();
                for chunk in bytes[..bytes.len().min(490)].utf8_chunks() {
                    name.push_str(chunk.valid());
                }
                name.push_str(" Copy");
                CString::new(name).expect("parts of a terminated string")
            }
            _ => current.to_owned(),
        }
    }

    /// Return the undo description and whether this changes the selection.
    /// Only a new or connected view stores the position.
    fn apply(
        self,
        mut drawing: PlanEdit<'_>,
        index: i32,
        name: &CStr,
        position: Option<&PlanPosition>,
    ) -> Option<(&'static CStr, bool)> {
        let sets = drawing.view().field(c"layerSets");
        let row = sets.at(index);
        if row.is_null() {
            return None;
        }
        let action = match self {
            Self::Copy { .. } => {
                if sets.count() >= MAX_LAYER_SETS || name.is_empty() {
                    return None;
                }
                let layers = if row.has(c"overrides") {
                    row.field(c"overrides").duplicate()?
                } else {
                    json::Owned::empty_object()
                };
                let mut fresh = drawing.append_entity(c"layerSets", None);
                if fresh.view().is_null() {
                    return None;
                }
                fresh.replace(c"overrides", layers);
                let key = fresh.view().id().to_owned();
                fresh.set_text(c"name", name);
                if let Some(position) = position {
                    position.store(fresh);
                }
                drawing.set_text(c"activeLayerSet", &key);
                (c"New plan view", false)
            }
            Self::Rename => {
                if name.is_empty() || row.is(c"name", name) {
                    return None;
                }
                drawing
                    .field(c"layerSets")
                    .at(index)
                    .set_text(c"name", name);
                (c"Rename plan view", false)
            }
            Self::Reset => {
                drawing
                    .field(c"layerSets")
                    .at(index)
                    .replace_object(c"overrides");
                (c"Reset layer visibility", false)
            }
            Self::Delete => {
                if sets.count() < 2
                    || linked_plan_frames(drawing.view(), row.id()) != 0
                    || linked_plan_callouts(drawing.view(), row.id()) != 0
                {
                    return None;
                }
                let current = drawing.view().is(c"activeLayerSet", row.id());
                drawing.field(c"layerSets").remove(index);
                if current {
                    let first = drawing.view().field(c"layerSets").at(0).id().to_owned();
                    drawing.set_text(c"activeLayerSet", &first);
                }
                (c"Delete plan view", current)
            }
            Self::Connect => {
                position?.store(drawing.field(c"layerSets").at(index));
                (c"Save plan view position", false)
            }
            Self::Detach => {
                // A linked frame would fall back to its own older position.
                if !row.has(c"planPosition") || linked_plan_frames(drawing.view(), row.id()) != 0 {
                    return None;
                }
                drawing.field(c"layerSets").at(index).unset(c"planPosition");
                (c"Detach plan view position", false)
            }
            Self::Switch(i) => {
                let target = sets.at(i);
                if target.is_null() {
                    return None;
                }
                let id = target.id().to_owned();
                drawing.set_text(c"activeLayerSet", &id);
                (c"Switch plan view", true)
            }
        };
        Some(action)
    }
}

/// Count the layout frames that follow a saved plan view, on every page
/// and on the master page.
fn linked_plan_frames(drawing: PlanRef<'_>, key: &CStr) -> usize {
    let layout = drawing.field(c"layout");
    layout
        .field(c"sheets")
        .children()
        .map(|sheet| sheet.field(c"items"))
        .chain([layout.field(c"master")])
        .flat_map(|items| items.children())
        .filter(|item| {
            item.is(c"kind", c"plan") && item.flag(c"followView") && item.is(c"layerSetId", key)
        })
        .count()
}

/// Count the callouts in the plan that open a saved plan view.
fn linked_plan_callouts(drawing: PlanRef<'_>, key: &CStr) -> usize {
    drawing
        .field(c"annotations")
        .children()
        .filter(|note| !key.is_empty() && note.is(c"linkView", key))
        .count()
}

fn view_choices(drawing: PlanRef<'_>) -> ChoicePrompt {
    let sets = drawing.field(c"layerSets");
    let connected = sets
        .find_id(drawing.text(c"activeLayerSet"))
        .has(c"planPosition");
    let mut choices = Vec::new();
    let mut add_if = |name: &CStr, hint: &CStr, enabled: bool| {
        choices.push(ListChoice::new(name, hint, choices.len() as i32, enabled));
    };
    let mut add = |name: &CStr, hint: &CStr| add_if(name, hint, true);
    add(
        c"Copy the active layer set...",
        c"Start a new saved plan view with the current visibility.",
    );
    add(
        c"Rename the active layer set...",
        c"Change its display name.",
    );
    add(
        c"Reset visibility",
        c"Clear visibility choices for the active plan view.",
    );
    add(
        c"Delete the active layer set...",
        c"Keep at least one saved plan view.",
    );
    if connected {
        add(
            c"Update floor, pan and zoom",
            c"Replace the saved position with the current floor, pan and zoom.",
        );
    } else {
        add(
            c"Save floor, pan and zoom",
            c"Return to the current floor, pan and zoom when switching to the active plan view.",
        );
    }
    add_if(
        c"Detach floor, pan and zoom",
        c"Keep the active plan view, but stop moving to its saved position.",
        connected,
    );
    for set in sets.children() {
        let hint = if set.has(c"planPosition") {
            c"Switch to this saved plan view and its floor, pan and zoom."
        } else {
            c"Switch to this saved plan view."
        };
        add_if(set.text(c"name"), hint, true);
    }
    ChoicePrompt::new(
        wide_str!("Saved Plan Views"),
        choices,
        0,
        wide_str!("Continue"),
    )
}

/// # Safety
/// The editor owns the active drawing. Discard a stale choice if
/// another command edits or replaces the drawing during the picker.
unsafe fn layer_presets() {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let prompt = view_choices(unsafe { PlanRef::from_raw(plan()) });
    let choice = unsafe { prompt.show(null_mut()) };
    if let Some(action) = PlanViewAction::choice(choice) {
        if unsafe { mark.current() } {
            unsafe { layer_set_action(action) };
        }
    }
}

/// # Safety
/// Use the current editor and an independently owned key. Each modal
/// step receives only an owned name, never the original model row.
unsafe fn change_set(action: PlanViewAction, key: &CStr) {
    let Some(mark) = (unsafe { PropertyMark::capture() }) else {
        return;
    };
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let sets = drawing.field(c"layerSets");
    let active = sets.find_id(key);
    let Some(owner) = DrawingRow::capture(drawing, c"layerSets", active.as_ptr().cast_mut()) else {
        return;
    };
    let name = active.text(c"name").to_owned();
    let count = sets.count();
    let mut draft = json::Owned::empty_object();
    match action {
        PlanViewAction::Copy { .. } if count >= MAX_LAYER_SETS => {
            unsafe {
                notice(wide_ptr!(
                    "This plan has reached the limit of 999 saved views."
                ))
            };
            return;
        }
        PlanViewAction::Copy { .. } | PlanViewAction::Rename => {
            draft.edit().set_text(c"name", &action.initial_name(&name));
            let mut fields = InspectorFields::default();
            fields.add(wide_str!("View"), c"name", wide_str!("Name"), LABEL);
            if matches!(action, PlanViewAction::Copy { .. }) {
                fields.add(
                    wide_str!("View"),
                    c"connect",
                    wide_str!("Save floor, pan and zoom"),
                    CHECK_BOX,
                );
            }
            if !unsafe { fields.edit(wide_str!("Saved Plan View"), &mut draft) } {
                return;
            }
        }
        PlanViewAction::Detach if linked_plan_frames(drawing, key) != 0 => {
            // SAFETY: the text is static. Nothing read from the drawing
            // is used after the message.
            unsafe {
                notice(wide_ptr!(
                    "Linked layout frames follow this saved position. Unlink those frames first so each one keeps its latest position, then detach the view."
                ))
            };
            return;
        }
        PlanViewAction::Delete => {
            if count < 2 {
                unsafe { notice(wide_ptr!("Keep at least one plan view.")) };
                return;
            }
            let link = if linked_plan_frames(drawing, key) != 0 {
                Some(wide_ptr!(
                    "Linked layout frames use this saved plan view. Unlink or delete those frames before deleting the view."
                ))
            } else if linked_plan_callouts(drawing, key) != 0 {
                Some(wide_ptr!(
                    "Callouts in the plan link to this saved plan view. Change or remove those links before deleting the view."
                ))
            } else {
                None
            };
            if let Some(message) = link {
                // SAFETY: the text is static. Nothing read from the
                // drawing is used after the message.
                unsafe { notice(message) };
                return;
            }
            let mut title = [0; 320];
            write_wide(&mut title, &name);
            let mut message: Vec<_> = "Delete the saved plan view \""
                .encode_utf16()
                .chain(wide_content(&title).iter().copied())
                .chain("\"?".encode_utf16())
                .chain([0])
                .collect();
            if unsafe {
                native_prompt(
                    app().main.get(),
                    message.as_mut_ptr(),
                    wide_ptr!("Delete View"),
                    4 | 256 | 32,
                )
            } != 6
            {
                return;
            }
        }
        _ => {}
    }
    if !unsafe { mark.current() } {
        return;
    }
    let Some(index) = owner.locate(unsafe { PlanRef::from_raw(plan()) }) else {
        return;
    };
    let wanted = matches!(action, PlanViewAction::Connect) || draft.view().flag(c"connect");
    let position = if wanted {
        let position = PlanPosition::capture(&app(), unsafe { PlanRef::from_raw(plan()) });
        if position.is_none() {
            unsafe {
                notice(wide_ptr!(
                    "The current floor, pan and zoom could not be saved."
                ))
            };
            return;
        }
        position
    } else {
        None
    };
    let Some((label, clear)) = action.apply(
        unsafe { PlanEdit::from_raw(plan()) },
        index,
        draft.view().text(c"name"),
        position.as_ref(),
    ) else {
        return;
    };
    let switched = matches!(action, PlanViewAction::Switch(_))
        .then(|| PlanViewSwitch::capture(unsafe { PlanRef::from_raw(plan()) }));
    if clear {
        app().clear_selection();
    }
    app().action.set(fixed_text(label));
    unsafe { changed(true) };
    if let Some(switched) = switched {
        // SAFETY: the edit is published and nothing is borrowed.
        unsafe { switched.finish() };
    }
}

/// # Safety
/// Use the active drawing and window on the UI thread.
unsafe fn layer_set_action(action: PlanViewAction) {
    let active = unsafe { PlanRef::from_raw(plan()) }
        .text(c"activeLayerSet")
        .to_owned();
    unsafe { change_set(action, &active) };
}

/// # Safety
/// The active plan and parent window must be available for the command.
pub(crate) unsafe fn edit_view_layer_set(key: &CStr, remove: bool) {
    let action = if remove {
        PlanViewAction::Delete
    } else {
        PlanViewAction::Rename
    };
    unsafe { change_set(action, &key.to_owned()) };
}

/// # Safety
/// A non-null key is terminated until it is copied. Later messages
/// may replace the drawing that supplied it.
#[no_mangle]
pub unsafe extern "C" fn edit_saved_plan_view(key: *mut i8, remove: bool) {
    if key.is_null() || !on_editor_thread() {
        return;
    }
    let key = unsafe { CStr::from_ptr(key) }.to_owned();
    unsafe { edit_view_layer_set(&key, remove) };
}

#[test]
fn saved_view_copies_own_their_overrides_and_deleting_the_last_view_is_rejected() {
    let mut plan=json::Owned::from_bytes(br#"{"activeLayerSet":"a","layerSets":[{"id":"a","name":"Main","overrides":{"walls":true}}]}"#).unwrap();
    let copy = PlanViewAction::Copy { suggest_name: true };
    assert_eq!(copy.initial_name(c"Main").as_c_str(), c"Main Copy");
    assert_eq!(
        copy.apply(plan.edit(), 0, c"Another", None),
        Some((c"New plan view", false))
    );
    assert!(PlanViewAction::Reset
        .apply(plan.edit(), 1, c"", None)
        .is_some());
    let sets = plan.view().field(c"layerSets");
    assert!(sets.at(0).field(c"overrides").flag(c"walls"));
    assert_eq!(sets.at(1).field(c"overrides").count(), 0);
    assert_eq!(plan.view().text(c"activeLayerSet"), sets.at(1).id());
    assert!(PlanViewAction::Switch(2)
        .apply(plan.edit(), 1, c"", None)
        .is_none());
    assert_eq!(
        PlanViewAction::Delete.apply(plan.edit(), 1, c"", None),
        Some((c"Delete plan view", true))
    );
    assert!(plan.view().is(c"activeLayerSet", c"a"));
    assert!(PlanViewAction::Delete
        .apply(plan.edit(), 0, c"", None)
        .is_none());
}

#[test]
fn a_saved_position_is_stored_only_when_asked_and_can_be_detached() {
    let mut plan = json::Owned::from_bytes(
        br#"{"activeLayerSet":"a","layerSets":[{"id":"a","name":"Main","overrides":{}}]}"#,
    )
    .unwrap();
    let position = |floor: &CStr, x| PlanPosition {
        level: floor.to_owned(),
        center: [x, -2.5],
        zoom: 3.,
    };
    let copy = PlanViewAction::Copy { suggest_name: true };
    let before = plan.view().field(c"layerSets").at(0).stamp(0);
    assert!(copy.apply(plan.edit(), 0, c"Plain", None).is_some());
    assert!(copy
        .apply(plan.edit(), 0, c"Placed", Some(&position(c"L1", 1.)))
        .is_some());
    let sets = plan.view().field(c"layerSets");
    assert_eq!(sets.at(0).stamp(0), before);
    assert!(!sets.at(1).has(c"planPosition"));
    let saved = sets.at(2).field(c"planPosition");
    assert_eq!((saved.count(), saved.text(c"levelId")), (4, c"L1"));
    assert_eq!(
        [c"cx", c"cy", c"zoom"].map(|key| saved.num(key)),
        [1., -2.5, 3.]
    );
    // A copy of a connected view starts out unconnected.
    assert!(copy.apply(plan.edit(), 2, c"Again", None).is_some());
    let sets = plan.view().field(c"layerSets");
    assert!(!sets.at(3).has(c"planPosition"));

    let connect = PlanViewAction::Connect;
    assert!(connect.apply(plan.edit(), 2, c"", None).is_none());
    assert_eq!(
        connect.apply(plan.edit(), 2, c"", Some(&position(c"L2", 9.))),
        Some((c"Save plan view position", false))
    );
    let row = plan.view().field(c"layerSets").at(2);
    assert_eq!(PlanPosition::read(row), Some(position(c"L2", 9.)));
    let detach = PlanViewAction::Detach;
    assert!(detach.apply(plan.edit(), 2, c"", None).is_some());
    assert!(detach.apply(plan.edit(), 2, c"", None).is_none());
    let row = plan.view().field(c"layerSets").at(2);
    assert!(!row.has(c"planPosition") && row.is(c"name", c"Placed"));
    assert!(matches!(
        PlanViewAction::choice(6),
        Some(PlanViewAction::Switch(0))
    ));
}

#[test]
fn a_saved_view_opened_by_a_callout_cannot_be_deleted() {
    let mut plan = json::Owned::from_bytes(
        br#"{"activeLayerSet":"a","layerSets":[{"id":"a"},{"id":"b"},{"id":"c"}],
        "annotations":[{"id":"n","linkView":"b"},{"id":"m","linkPage":"c"},{"id":"o"}]}"#,
    )
    .unwrap();
    let used = [c"a", c"b", c"c", c""].map(|key| linked_plan_callouts(plan.view(), key));
    assert_eq!(used, [0, 1, 0, 0]);
    let delete = PlanViewAction::Delete;
    assert!(delete.apply(plan.edit(), 1, c"", None).is_none());
    assert_eq!(plan.view().field(c"layerSets").count(), 3);
    assert!(delete.apply(plan.edit(), 2, c"", None).is_some());
    plan.edit().field(c"annotations").at(0).unset(c"linkView");
    assert!(delete.apply(plan.edit(), 1, c"", None).is_some());
}

#[test]
fn a_position_followed_by_a_linked_frame_cannot_be_detached() {
    let mut plan = json::Owned::from_bytes(
        br#"{"activeLayerSet":"a","layerSets":[
        {"id":"a","planPosition":{"levelId":"L1","cx":1,"cy":2,"zoom":3}}],
        "annotations":[{"id":"n","linkView":"a"}],
        "layout":{"sheets":[{"items":[{"kind":"plan","followView":true,"layerSetId":"a"}]}]}}"#,
    )
    .unwrap();
    let detach = PlanViewAction::Detach;
    let before = plan.view().stamp(0);
    assert!(detach.apply(plan.edit(), 0, c"", None).is_none());
    assert_eq!(plan.view().stamp(0), before);
    // A callout only opens the view, so it does not hold the position.
    plan.edit()
        .field(c"layout")
        .field(c"sheets")
        .at(0)
        .field(c"items")
        .at(0)
        .set_flag(c"followView", false);
    assert!(detach.apply(plan.edit(), 0, c"", None).is_some());
    assert!(!plan.view().field(c"layerSets").at(0).has(c"planPosition"));
}

#[test]
fn a_saved_view_used_by_a_linked_frame_cannot_be_deleted() {
    let mut plan = json::Owned::from_bytes(
        br#"{"activeLayerSet":"a","layerSets":[{"id":"a"},{"id":"b"},{"id":"c"},{"id":"d"}],
        "layout":{"master":[{"kind":"plan","followView":true,"layerSetId":"c"}],
        "sheets":[{"items":[]},{"items":[
            {"kind":"plan","layerSetId":"a"},
            {"kind":"plan","followView":false,"layerSetId":"a"},
            {"kind":"view3d","followView":true,"layerSetId":"a"},
            {"kind":"plan","followView":true,"layerSetId":"b"},
            {"kind":"plan","followView":true,"layerSetId":"b"}]}]}}"#,
    )
    .unwrap();
    let used = [c"a", c"b", c"c", c"d"].map(|key| linked_plan_frames(plan.view(), key));
    assert_eq!(used, [0, 2, 1, 0]);
    let delete = PlanViewAction::Delete;
    let before = plan.view().stamp(0);
    assert!(delete.apply(plan.edit(), 1, c"", None).is_none());
    assert!(delete.apply(plan.edit(), 2, c"", None).is_none());
    assert_eq!(plan.view().stamp(0), before);
    assert!(delete.apply(plan.edit(), 0, c"", None).is_some());
    plan.edit()
        .field(c"layout")
        .field(c"master")
        .at(0)
        .set_flag(c"followView", false);
    assert!(delete.apply(plan.edit(), 1, c"", None).is_some());
}

#[test]
fn saved_view_copy_never_splits_unicode_in_the_suggested_name() {
    let copy = PlanViewAction::Copy { suggest_name: true };
    let text = CString::new(format!("{}é", "x".repeat(489))).unwrap();
    assert_eq!(
        copy.initial_name(&text).to_str().unwrap(),
        format!("{} Copy", "x".repeat(489))
    );
}

pub(crate) fn owner_group(group: &CStr) -> &CStr {
    group
        .to_bytes_with_nul()
        .strip_prefix(b"terrain.")
        .and_then(|s| CStr::from_bytes_with_nul(s).ok())
        .unwrap_or(group)
}

fn display_layer<'a>(
    drawing: PlanRef<'a>,
    group: &CStr,
    item: PlanRef<'_>,
    default: &'a CStr,
) -> &'a CStr {
    assigned_layer(drawing, owner_group(group), item, Some(default)).unwrap_or(default)
}

fn layer_floor<'a>(
    drawing: PlanRef<'a>,
    current: i32,
    group: &CStr,
    item: PlanRef<'a>,
) -> &'a CStr {
    let level = item.text(c"levelId");
    if !level.is_empty() {
        return level;
    }
    for (key, collection) in [(c"wallId", c"walls"), (c"planeId", c"roofPlanes")] {
        let id = item.text(key);
        if !id.is_empty() {
            return drawing.field(collection).find_id(id).text(c"levelId");
        }
    }
    if group == c"wires" {
        return drawing
            .field(c"objects")
            .find_id(item.text(c"from"))
            .text(c"levelId");
    }
    if matches!(
        group.to_bytes(),
        b"paved" | b"fences" | b"terrainWalls" | b"propertyLines"
    ) || group.to_bytes().starts_with(b"terrain.")
    {
        return first_site_floor(drawing).id();
    }
    drawing.field(c"levels").at(current).id()
}

pub(crate) fn opening_label_key(library: PlanRef<'_>, item: PlanRef<'_>) -> &'static CStr {
    if !item.is(c"kind", c"window") {
        c"door-labels"
    } else if catalog_definition(library, item).is(c"family", c"niche") {
        c"niche-labels"
    } else {
        c"window-labels"
    }
}

/// # Safety
/// The item and scene catalog must be readable. The result is static
/// and read-only, including when called by a rendering worker.
#[no_mangle]
pub unsafe extern "C" fn opening_label_layer(o: *mut Json) -> *mut i8 {
    unsafe {
        opening_label_key(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(o),
        )
    }
    .as_ptr()
    .cast_mut()
}

fn layer_for_label(
    library: PlanRef<'_>,
    drawing: PlanRef<'_>,
    group: &CStr,
    item: PlanRef<'_>,
) -> Option<&'static CStr> {
    if group == c"openings" {
        let spec = catalog_definition(library, item);
        if matches!(spec.text(c"family").to_bytes(), b"bay" | b"bow" | b"box")
            && resolved_opening(drawing.settings(), spec, item)
                .view()
                .is(c"bayLabel", c"none")
        {
            return None;
        }
        return Some(opening_label_key(library, item));
    }
    if group == c"objects" {
        if !cabinet_spec(library, item).is_null() {
            return Some(c"cabinet-labels");
        }
        if item.field(c"props").flag(c"label") && catalog_definition(library, item).has(c"plant") {
            return Some(c"plant-labels");
        }
    }
    None
}

// Values kept across a view or floor change must never borrow the old
// graph, a drawing node or an allocation of child slots.
#[derive(Clone, Copy)]
enum LayerHit {
    Row(&'static CStr, i32),
    Root(&'static CStr),
    Room { index: i32, center: V },
}

impl LayerHit {
    fn resolve<'a>(self, drawing: PlanRef<'a>, faces: FaceView<'_>) -> Option<PlanRef<'a>> {
        let item = match self {
            Self::Root(key) => drawing.field(key),
            Self::Row(collection, index) => drawing.property(collection).at(index),
            Self::Room { index, center } => {
                let room = faces.room(index)?;
                if dist(room.label, center) > 1e-6 {
                    return None;
                }
                return Some(drawing.field(c"roomTags").resolve_child(room.tag));
            }
        };
        (!item.is_null()).then_some(item)
    }
}

const MAX_LAYER_HITS: usize = 4096;

#[derive(Default)]
struct LayerMatches {
    floor: Option<i32>,
    hits: Vec<LayerHit>,
    overflow: bool,
}

impl LayerMatches {
    fn skip(&self, current: i32, floor: i32) -> bool {
        floor != current
            && self
                .floor
                .is_some_and(|best| best == current || floor > best)
    }

    fn add(&mut self, floor: i32, hit: LayerHit) {
        if self.floor != Some(floor) {
            self.hits.clear();
            self.overflow = false;
            self.floor = Some(floor);
        }
        if self.hits.len() < MAX_LAYER_HITS {
            self.hits.push(hit);
        } else {
            self.overflow = true;
        }
    }
}

enum LayerQuery<'a> {
    Count(PlanEdit<'a>),
    Find {
        keys: PlanRef<'a>,
        matches: &'a mut LayerMatches,
    },
}

fn add_count(mut row: PlanEdit<'_>, key: &CStr, count: f64) {
    let n = row.view().num(key) + count;
    row.set_number(key, n);
}

impl LayerQuery<'_> {
    fn skip(&self, active: i32, floor: i32) -> bool {
        matches!(self,Self::Find{matches,..} if matches.skip(active,floor))
    }

    fn record(&mut self, key: &CStr, current: bool, picked: bool, locks: PlanRef<'_>) -> bool {
        if key.is_empty() {
            return false;
        }
        match self {
            Self::Count(stats) => {
                let mut row = stats.ensure_object(key);
                add_count(row.reborrow(), c"total", 1.);
                if current {
                    add_count(row.reborrow(), c"here", 1.);
                }
                if picked {
                    add_count(row, c"selected", 1.);
                }
                false
            }
            Self::Find { keys, .. } => keys.has(key) && !locks.flag(key),
        }
    }

    fn use_cached(&mut self, cached: PlanRef<'_>) -> bool {
        if cached.is_null() {
            return false;
        }
        let Self::Count(stats) = self else {
            return false;
        };
        for row in cached.children() {
            if let Some(key) = row.key() {
                add_count(stats.ensure_object(key), c"total", row.num(c"total"));
            }
        }
        true
    }
}

struct LayerInventory<'a> {
    library: PlanRef<'a>,
    drawing: PlanRef<'a>,
    active: i32,
    temporary: PlanRef<'a>,
    faces: FaceView<'a>,
    editor: &'a App,
}

impl LayerInventory<'_> {
    fn item(
        &self,
        query: &mut LayerQuery<'_>,
        floor: i32,
        group: &CStr,
        item: PlanRef<'_>,
        hit: LayerHit,
        names: &[&CStr],
        map: PlanRef<'_>,
    ) {
        if query.skip(self.active, floor) {
            return;
        }
        let here = floor == self.active;
        let picked = here && matches!(query, LayerQuery::Count(_)) && {
            let tag = match hit {
                LayerHit::Room { center, .. } if item.is_null() => temporary_at(
                    self.temporary,
                    self.drawing.field(c"levels").at(self.active).id(),
                    center,
                ),
                _ => item,
            };
            self.editor.contains_item(tag.as_ptr().cast_mut())
        };
        let locks = self.drawing.field(c"layerLocks");
        let mut found = false;
        for (i, &key) in names.iter().enumerate() {
            if !names[..i].contains(&key) {
                found |= query.record(key, here, picked, locks);
            }
        }
        if map.count() > 0 {
            let mut seen = std::collections::HashSet::new();
            for entry in map.children() {
                let name = entry.as_text();
                if !name.is_empty() && names.first() != Some(&name) && seen.insert(name) {
                    found |= query.record(name, here, picked, locks);
                }
            }
        }
        if !found || floor < 0 || group_locked(self.library, self.drawing, owner_group(group), item)
        {
            return;
        }
        if matches!(hit, LayerHit::Room { .. }) && names.first().is_some_and(|key| locks.flag(key))
        {
            return;
        }
        if let LayerQuery::Find { matches, .. } = query {
            matches.add(floor, hit);
        }
    }

    fn rooms(&self, query: &mut LayerQuery<'_>, floor: i32, faces: FaceView<'_>) {
        let level = self.drawing.field(c"levels").at(floor);
        let profiles = RoomProfiles::new(self.library, self.library, self.drawing);
        let tags = self.drawing.field(c"roomTags");
        let mut living = false;
        for (i, room) in faces.rooms().iter().enumerate() {
            let index = i as i32;
            let tag = tags.resolve_child(room.tag);
            let layer =
                |default: &'static CStr| display_layer(self.drawing, c"roomTags", tag, default);
            let mut keys = vec![layer(c"rooms")];
            if room_platform_kind(self.library, self.drawing, tag).is_some() {
                keys.push(layer(c"decks"));
            }
            if room.area >= 288. {
                let caption = room_caption_text(
                    self.library,
                    self.drawing,
                    tag,
                    room,
                    faces.corners(index),
                    true,
                );
                if caption.has_label() {
                    keys.push(layer(c"room-labels"));
                }
                if caption.has_dimensions() {
                    keys.push(layer(c"room-dims"));
                }
            }
            let hit = LayerHit::Room {
                index,
                center: room.label,
            };
            self.item(query, floor, c"roomTags", tag, hit, &keys, PlanRef::empty());
            living = living || profiles.living(self.drawing, faces, index, level);
        }
        let labels = self.drawing.field(c"livingAreaLabels");
        let label = labels.field(level.id());
        if living && !label.is_null() && !label.flag(c"hidden") {
            if let Some(index) = labels.child_index(label.as_ptr().cast_mut()) {
                let key = display_layer(self.drawing, c"livingAreaLabels", label, c"living-area");
                self.item(
                    query,
                    floor,
                    c"livingAreaLabels",
                    label,
                    LayerHit::Row(c"livingAreaLabels", index),
                    &[key],
                    PlanRef::empty(),
                );
            }
        }
    }

    fn visit(&self, query: &mut LayerQuery<'_>, other_floors: PlanRef<'_>) {
        let drawing = self.drawing;
        let levels = drawing.field(c"levels");
        let floor_of = |id: &CStr| levels.id_index(id).unwrap_or(-1);
        for group in DRAWING_GROUPS {
            if group == c"roomTags" {
                continue;
            }
            for (i, item) in drawing.property(group).children().enumerate() {
                let floor = floor_of(layer_floor(drawing, self.active, group, item));
                let base = group_layer_name(self.library, drawing, group, item);
                let name = display_layer(drawing, group, item, base);
                let label = layer_for_label(self.library, drawing, group, item)
                    .map_or(c"", |key| display_layer(drawing, group, item, key));
                let map = if group == c"cadImports"
                    && display_layer(drawing, group, item, c"").is_empty()
                {
                    item.field(c"layerMap")
                } else {
                    PlanRef::empty()
                };
                self.item(
                    query,
                    floor,
                    group,
                    item,
                    LayerHit::Row(group, i as i32),
                    &[name, label],
                    map,
                );
            }
        }
        for (i, shadow) in drawing.field(c"sunShadows").children().enumerate() {
            let sun = source_angle(drawing, shadow.as_ptr().cast_mut());
            if !sun.is_null() && shadow.count() != 0 {
                let key = display_layer(drawing, c"sunShadows", shadow, c"sun-angles");
                self.item(
                    query,
                    floor_of(sun.text(c"levelId")),
                    c"sunShadows",
                    shadow,
                    LayerHit::Row(c"sunShadows", i as i32),
                    &[key],
                    PlanRef::empty(),
                );
            }
        }
        let base = drawing.field(c"foundation");
        if base.flag(c"built")
            && matches!(base.text(c"type").to_bytes(), b"slab" | b"piers")
            && drawing.field(c"walls").count() != 0
        {
            let key = display_layer(drawing, c"foundation", base, c"foundation");
            self.item(
                query,
                floor_of(support_level(drawing).id()),
                c"foundation",
                base,
                LayerHit::Root(c"foundation"),
                &[key],
                PlanRef::empty(),
            );
        }
        let terrain = drawing.field(c"terrain");
        if terrain.kind() == OBJECT && site_extent(self.library, drawing, true).valid {
            let key = display_layer(drawing, c"terrain", terrain, c"terrain");
            self.item(
                query,
                floor_of(first_site_floor(drawing).id()),
                c"terrain",
                terrain,
                LayerHit::Root(c"terrain"),
                &[key],
                PlanRef::empty(),
            );
        }
        if let LayerQuery::Find { keys, .. } = query {
            if drawing.field(c"objectLayers").count() == 0
                && ![
                    c"rooms",
                    c"room-labels",
                    c"room-dims",
                    c"decks",
                    c"living-area",
                ]
                .iter()
                .any(|key| keys.has(key))
            {
                return;
            }
        }
        self.rooms(query, self.active, self.faces);
        for (i, level) in levels.children().enumerate() {
            let floor = i as i32;
            if floor == self.active {
                continue;
            }
            if query.skip(self.active, floor) {
                break;
            }
            if query.use_cached(other_floors.field(level.id())) {
                continue;
            }
            let graph = DetectedFaces::new(drawing, level.id());
            self.rooms(query, floor, FaceView::detected(&graph));
        }
    }
}

/// # Safety
/// The editor owns the current graph, catalog, drawing and temporary
/// selections. No messages or mutations may run during this visit.
unsafe fn visit_layers(query: &mut LayerQuery<'_>, other_floors: PlanRef<'_>, floor_only: bool) {
    let editor = app();
    let inventory = unsafe {
        LayerInventory {
            library: PlanRef::from_raw(scene_library().data),
            drawing: PlanRef::from_raw(plan()),
            active: editor.level.get(),
            temporary: PlanRef::from_raw(editor.room_refs.get()),
            faces: FaceView::from_raw(editor.faces.as_ptr()),
            editor: &editor,
        }
    };
    if floor_only {
        inventory.rooms(query, inventory.active, inventory.faces);
    } else {
        inventory.visit(query, other_floors);
    }
}

/// # Safety
/// The active floor, catalog and drawing must be live on the editor thread.
unsafe fn layer_counts(other_floors: PlanRef<'_>, floor_only: bool) -> json::Owned {
    let mut stats = json::Owned::empty_object();
    unsafe {
        visit_layers(
            &mut LayerQuery::Count(stats.edit()),
            other_floors,
            floor_only,
        );
    }
    stats
}

/// # Safety
/// Sample the current floor on the UI thread while its face cache is live.
pub(crate) unsafe fn floor_layer_stats() -> json::Owned {
    unsafe { layer_counts(PlanRef::empty(), true) }
}

/// # Safety
/// The editor thread lends a live floor and face cache. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn floor_room_layers() -> *mut Json {
    unsafe { floor_layer_stats() }.into_raw()
}

/// # Safety
/// Sample the current editor drawing and its owned face cache on the UI thread.
pub(crate) unsafe fn drawing_layer_stats() -> json::Owned {
    unsafe { layer_counts(PlanRef::empty(), false) }
}

/// # Safety
/// Count layers in the live editor drawing. The caller owns the returned tree.
#[no_mangle]
pub unsafe extern "C" fn layer_inventory() -> *mut Json {
    unsafe { drawing_layer_stats() }.into_raw()
}

/// # Safety
/// The keys are independent of the drawing. The UI thread must own the
/// current graph and document, including after a nested view switch.
unsafe fn find_layers(keys: PlanRef<'_>) -> i32 {
    let Some(mark) = DrawingMark::capture() else {
        return 0;
    };
    let mut matches = LayerMatches::default();
    unsafe {
        visit_layers(
            &mut LayerQuery::Find {
                keys,
                matches: &mut matches,
            },
            PlanRef::empty(),
            false,
        );
    }
    if matches.overflow {
        return -1;
    }
    let Some(floor) = matches.floor else {
        return 0;
    };
    let stamp = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
    if app().view.get() != PLAN_VIEW || !workspace_active().is_null() {
        unsafe {
            show_view(PLAN_VIEW);
        }
        if !mark.current() {
            return 0;
        }
    }
    let target = mark.on_floor(floor);
    if app().level.get() != floor {
        unsafe {
            change_floor(floor);
        }
        if !target.current() {
            return 0;
        }
    }
    unsafe {
        set_tool(SELECT_TOOL);
    }
    if !target.current() || app().view.get() != PLAN_VIEW || !workspace_active().is_null() {
        return 0;
    }
    // Reacquire everything after the last dispatch. Reject even an edit
    // that did not advance history. Room references live in a separate
    // temporary store and are created only for the current graph.
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    if drawing.stamp(0) != stamp {
        return 0;
    }
    let graph = unsafe { FaceView::from_raw(app().faces.as_ptr()) };
    let mut items = Vec::with_capacity(matches.hits.len());
    for hit in matches.hits {
        let Some(row) = hit.resolve(drawing, graph) else {
            return 0;
        };
        let item = match hit {
            LayerHit::Room { index, .. } => unsafe { room_reference(index) },
            _ => row.as_ptr().cast_mut(),
        };
        if !item.is_null() {
            items.push(item);
        }
    }
    let Some((&first, rest)) = items.split_first() else {
        return 0;
    };
    unsafe {
        select_one(first);
    }
    for &item in rest {
        app().add_secondary(item);
    }
    unsafe {
        update_ui();
        redraw();
    }
    selection_count()
}

/// # Safety
/// Supply a terminated key and live editor state on this thread. The
/// command may show another floor and invalidate the original key.
#[no_mangle]
pub unsafe extern "C" fn find_layer_objects(key: *mut i8) -> i32 {
    if key.is_null() || !editor_available() {
        return 0;
    }
    let key = unsafe { CStr::from_ptr(key) };
    if key.is_empty() {
        return 0;
    }
    let mut keys = json::Owned::empty_object();
    keys.edit().set_flag(key, true);
    unsafe { find_layers(keys.view()) }
}

#[test]
fn layer_hits_stop_at_the_selection_limit_and_prefer_the_current_floor() {
    let mut found = LayerMatches::default();
    let hit = LayerHit::Root(c"terrain");
    for _ in 0..MAX_LAYER_HITS {
        found.add(3, hit);
    }
    assert!(!found.overflow);
    found.add(3, hit);
    assert!(found.overflow);
    assert_eq!(found.hits.len(), MAX_LAYER_HITS);
    assert!(!found.skip(5, 1));
    assert!(found.skip(5, 4));
    assert!(!found.skip(5, 5));
    found.add(5, hit);
    assert!(!found.overflow);
    assert_eq!(found.hits.len(), 1);
    assert!(found.skip(5, 1));
}

#[test]
fn layer_locations_do_not_read_detached_or_missing_objects() {
    let drawing = json::Owned::from_bytes(br#"{"terrain":{"lines":[{"id":"line"}]}}"#).unwrap();
    let graph = DetectedFaces::new(drawing.view(), c"L1");
    let faces = FaceView::detected(&graph);
    let line = LayerHit::Row(c"terrain.lines", 0);
    assert_eq!(line.resolve(drawing.view(), faces).unwrap().id(), c"line");
    assert!(line.resolve(PlanRef::empty(), faces).is_none());
    assert!(LayerHit::Row(c"terrain.lines", -1)
        .resolve(drawing.view(), faces)
        .is_none());
    assert!(LayerHit::Room {
        index: 0,
        center: v(0., 0.)
    }
    .resolve(drawing.view(), faces)
    .is_none());
}

/// Locked attachments protect their hosts too. Visit wires before
/// devices so that a locked connection can protect its supporting wall.
fn locked_hosts(library: PlanRef<'_>, drawing: PlanRef<'_>) -> json::Owned {
    let mut keep = json::Owned::empty_object();
    if drawing.field(c"layerLocks").count() == 0 {
        return keep;
    }
    for shadow in drawing.field(c"sunShadows").children() {
        if let Some(key) = shadow.key() {
            if group_locked(library, drawing, c"sunShadows", shadow) {
                keep.edit().set_flag(key, true);
            }
        }
    }
    for group in [
        c"openings",
        c"wallRegions",
        c"dormers",
        c"skylights",
        c"wires",
        c"objects",
    ] {
        for item in drawing.field(group).children() {
            if !group_locked(library, drawing, group, item) && !keep.view().flag(item.id()) {
                continue;
            }
            let hosts = [
                item.text(c"wallId"),
                item.text(c"planeId"),
                item.text(c"from"),
                item.text(c"to"),
                item.field(c"host").id(),
                item.field(c"elecWall").text(c"wall"),
            ];
            for id in hosts.into_iter().filter(|id| !id.is_empty()) {
                keep.edit().set_flag(id, true);
            }
        }
    }
    keep
}

fn locked_row(library: PlanRef<'_>, drawing: PlanRef<'_>, selected: SelectedRow<'_>) -> bool {
    if selected.source == SelectionOrigin::FramingPreview {
        let layer =
            assigned_layer(drawing, c"", selected.row, Some(c"framing")).unwrap_or(c"framing");
        drawing.field(c"layerLocks").flag(layer)
    } else {
        group_locked(library, drawing, selected.group, selected.row)
    }
}

/// # Safety
/// Keep the drawing, selection stores and layer catalog readable throughout
/// this query. No reference or address is handed back to the command.
pub(crate) unsafe fn removal_blocked() -> bool {
    if !on_editor_thread() {
        return true;
    }
    let editor = app();
    let drawing = unsafe { PlanRef::from_raw(plan()) };
    let Some(rows) = (unsafe { selected_items(drawing, &editor) }) else {
        return true;
    };
    if drawing.field(c"layerLocks").count() == 0 {
        return false;
    }
    let library = unsafe { PlanRef::from_raw(scene_library().data) };
    let hosts = locked_hosts(library, drawing);
    rows.into_iter()
        .any(|item| locked_row(library, drawing, item) || hosts.view().flag(item.row.id()))
}

/// # Safety
/// The drawing and library must be readable. Ownership of the returned
/// table transfers to the caller.
#[no_mangle]
pub unsafe extern "C" fn protected_hosts() -> *mut Json {
    if !on_editor_thread() {
        return null_mut();
    }
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    locked_hosts(library, drawing).into_raw()
}

#[test]
fn locked_attachments_keep_their_hosts_and_electrical_supports() {
    let plan=json::Owned::from_bytes(br#"{
        "layerLocks":{"locked":true},
        "objectLayers":{"wire:t":"locked","dormer:d":"locked","opening:o":"locked"},
        "openings":[{"id":"o","wallId":"w"}],
        "dormers":[{"id":"d","planeId":"p"}],
        "wires":[{"id":"t","from":"a","to":"b"}],
        "objects":[{"id":"a","host":{"id":"s"}},{"id":"b","elecWall":{"wall":"q"}},{"id":"z","wallId":"u"}]
    }"#).unwrap();
    let keep = locked_hosts(PlanRef::empty(), plan.view());
    std::mem::drop(plan);
    for key in [c"w", c"p", c"a", c"b", c"s", c"q"] {
        assert!(keep.view().flag(key), "{key:?}");
    }
    assert!(!keep.view().flag(c"u"));
}

#[test]
fn a_retired_selection_prevents_an_edit_even_when_the_plan_has_no_locks() {
    with_test_editor(|| {
        let editor = app();
        let _saved = TemporaryCell::new(&editor.sel, std::ptr::without_provenance_mut(1));
        let _rest = TemporaryCell::new(&editor.others_count, 0);
        // SAFETY: the test editor owns empty stores. No selected address
        // may be read before it resolves in one of those stores.
        assert!(unsafe { removal_blocked() });
    });
}

/// Only the room filter needs to measure scene geometry. The layer
/// name always belongs to a still-readable drawing or catalog.
struct Deletion<'a> {
    library: PlanRef<'a>,
    level: i32,
    scope: i32,
    protected: json::Owned,
    within: &'a dyn Fn(PlanRef<'_>, PlanRef<'_>) -> bool,
}

impl Deletion<'_> {
    fn eligible<'a>(
        &'a self,
        drawing: PlanRef<'a>,
        group: &'static CStr,
        item: PlanRef<'a>,
    ) -> Option<&'a CStr> {
        if item.is_null() || group == c"roomTags" || self.protected.view().flag(item.id()) {
            return None;
        }
        if self.scope != SCOPE_PLAN
            && layer_floor(drawing, self.level, group, item)
                != drawing.field(c"levels").at(self.level).id()
        {
            return None;
        }
        let base = group_layer_name(self.library, drawing, group, item);
        let key = display_layer(drawing, group, item, base);
        if key.is_empty()
            || drawing.field(c"layerLocks").flag(key)
            || (self.scope == SCOPE_ROOMS && !(self.within)(drawing, item))
        {
            return None;
        }
        Some(key)
    }

    fn categories(&self, drawing: PlanRef<'_>) -> json::Owned {
        let mut rows = json::Owned::empty_array();
        for group in DRAWING_GROUPS {
            for item in drawing.property(group).children() {
                let Some(key) = self.eligible(drawing, group, item) else {
                    continue;
                };
                let index = match rows.view().id_index(key) {
                    Some(i) => i,
                    None => {
                        let entry = layer_definition(self.library, drawing, key);
                        let category = if key.to_bytes().starts_with(b"user:") {
                            c"User Defined"
                        } else if !entry.text(c"group").is_empty() {
                            entry.text(c"group")
                        } else {
                            c"Other"
                        };
                        let name = entry.text(c"name");
                        let mut row = json::Owned::empty_object();
                        row.edit().set_text(c"id", key);
                        row.edit().set_text(c"group", category);
                        row.edit()
                            .set_text(c"name", if name.is_empty() { key } else { name });
                        let i = rows.view().count();
                        if !rows.edit().append_owned(row) {
                            return json::Owned::empty_array();
                        }
                        i
                    }
                };
                add_count(rows.edit().at(index), c"total", 1.);
            }
        }
        rows.edit().sort_rows(|a, b| {
            compare_names(a.text(c"group"), b.text(c"group"))
                .then_with(|| compare_names(a.text(c"name"), b.text(c"name")))
        });
        rows
    }

    fn remove(
        &self,
        mut drawing: PlanEdit<'_>,
        keys: PlanRef<'_>,
        mut retiring: impl FnMut(PlanRef<'_>),
    ) -> i32 {
        let mut count: i32 = 0;
        for group in DRAWING_GROUPS.into_iter().rev() {
            for index in (0..drawing.view().property(group).count()).rev() {
                let row = drawing.view().property(group).at(index);
                if self
                    .eligible(drawing.view(), group, row)
                    .is_some_and(|key| keys.flag(key))
                {
                    retiring(row);
                    if erase_group_row(self.library, &mut drawing, group, index) {
                        count = count.saturating_add(1);
                    }
                }
            }
        }
        count
    }
}

/// # Safety
/// The editor owns the active room graph, schedule cache, catalog and
/// drawing. The operation may remove drawing rows, but must not replace
/// any of these owners or dispatch UI messages while they are borrowed.
unsafe fn with_deletion<R>(scope: i32, run: impl FnOnce(Deletion<'_>) -> R) -> R {
    let editor = app();
    let level = editor.level.get();
    let (library, drawing) = unsafe {
        (
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
        )
    };
    let protected = locked_hosts(library, drawing);
    if scope != SCOPE_ROOMS {
        return run(Deletion {
            level,
            scope,
            library,
            protected,
            within: &|_, _| false,
        });
    }
    // The room tags survive deletion. Capture which rooms are selected
    // before detaching any of the other selection entries.
    let faces = unsafe { FaceView::from_raw(editor.faces.as_ptr()) };
    let rooms = RoomSelection {
        faces,
        temporary: unsafe { PlanRef::from_raw(editor.room_refs.get()) },
        level: drawing.field(c"levels").at(level).id(),
    };
    let picked: Vec<_> = (0..faces.rooms().len())
        .map(|i| rooms.picked(i as i32))
        .collect();
    let within = |drawing: PlanRef<'_>, item: PlanRef<'_>| {
        let bounds = unsafe { active_extent(library, drawing, item) };
        if !bounds.valid {
            return false;
        }
        let index = faces.room_at(mul(add(bounds.lo, bounds.hi), 0.5));
        picked.get(index as usize).copied().unwrap_or(false)
    };
    run(Deletion {
        level,
        scope,
        library,
        protected,
        within: &within,
    })
}

/// # Safety
/// The editor's plan, caches and layer definitions remain readable.
unsafe fn category_list(scope: i32) -> json::Owned {
    if !on_editor_thread() || !(SCOPE_ROOMS..=SCOPE_PLAN).contains(&scope) {
        return json::Owned::empty_array();
    }
    unsafe { with_deletion(scope, |op| op.categories(PlanRef::from_raw(plan()))) }
}

/// # Safety
/// The active scene is readable. The caller owns the returned array.
#[no_mangle]
pub unsafe extern "C" fn delete_categories(scope: i32) -> *mut Json {
    unsafe { category_list(scope) }.into_raw()
}

/// # Safety
/// Only the editor may change the drawing and selection. The keys are
/// separate from the drawing and remain readable during removal.
unsafe fn apply_categories(scope: i32, keys: PlanRef<'_>) -> i32 {
    if !on_editor_thread() || !(SCOPE_ROOMS..=SCOPE_PLAN).contains(&scope) || keys.count() == 0 {
        return 0;
    }
    let editor = app();
    let mut order: Vec<_> = (0..editor.selection_len())
        .map(|i| editor.selection_at(i as i32))
        .collect();
    let before = order.len();
    let total = unsafe {
        with_deletion(scope, |op| {
            // Keep only detached identities during the cascade. Restore the
            // same order as toggle_selection, which promotes the last slot.
            editor.sel.set(null_mut());
            editor.others_count.set(0);
            for slot in editor
                .others
                .as_array_of_cells()
                .iter()
                .take(before.saturating_sub(1))
            {
                slot.set(null_mut());
            }
            op.remove(PlanEdit::from_raw(plan()), keys, |row| {
                if let Some(i) = order.iter().position(|&p| p == row.as_ptr().cast_mut()) {
                    order.swap_remove(i);
                }
            })
        })
    };
    // A parent may also have retired an opening, light, wire or roof
    // attachment. Resolve survivors through their current owners.
    let (drawing, temporary) = unsafe {
        (
            PlanRef::from_raw(plan()),
            PlanRef::from_raw(editor.room_refs.get()),
        )
    };
    let mut survivors = resolve_selection(drawing, temporary, PlanRef::empty(), &order);
    for i in (0..survivors.len()).rev() {
        if survivors[i].is_none() {
            survivors.swap_remove(i);
        }
    }
    if survivors.len() != before {
        editor.context_selection.set(false);
        editor.dim_extensions.set(false);
    }
    for item in survivors.into_iter().flatten() {
        let key = item.row.as_ptr().cast_mut();
        if editor.sel.get().is_null() {
            editor.sel.set(key);
        } else {
            editor.add_secondary(key);
        }
    }
    total
}

/// # Safety
/// Lend a readable key table. It may be a child of the active drawing,
/// so detach it before removing any of the requested rows.
#[no_mangle]
pub unsafe extern "C" fn delete_categories_apply(scope: i32, keys: *mut Json) -> i32 {
    if !on_editor_thread() {
        return 0;
    }
    let Some(keys) = unsafe { PlanRef::from_raw(keys) }.duplicate() else {
        return 0;
    };
    unsafe { apply_categories(scope, keys.view()) }
}

#[test]
fn category_preview_and_deletion_agree_on_rooms_floors_and_protected_hosts() {
    let mut plan=json::Owned::from_bytes(br#"{
        "levels":[{"id":"f"},{"id":"u"}],
        "walls":[{"id":"a","levelId":"f"},{"id":"b","levelId":"f","chosen":true},{"id":"c","levelId":"u","chosen":true},{"id":"d","levelId":"f"}],
        "openings":[{"id":"o","wallId":"a","kind":"window"}],
        "layerLocks":{"windows":true},"roomTags":[{"id":"tag","levelId":"f","chosen":true}]
    }"#).unwrap();
    let mut rule = Deletion {
        library: PlanRef::empty(),
        level: 0,
        scope: SCOPE_PLAN,
        protected: locked_hosts(PlanRef::empty(), plan.view()),
        within: &|_, item| item.flag(c"chosen"),
    };
    for (scope, expected) in [(SCOPE_PLAN, 3.), (SCOPE_FLOOR, 2.), (SCOPE_ROOMS, 1.)] {
        rule.scope = scope;
        let rows = rule.categories(plan.view());
        assert_eq!(rows.view().count(), 1);
        assert_eq!(rows.view().find_id(c"walls").num(c"total"), expected);
    }
    let keys = json::Owned::from_bytes(br#"{"walls":true}"#).unwrap();
    assert_eq!(
        rule.remove(plan.edit(), keys.view(), |row| assert_eq!(row.id(), c"b")),
        1
    );
    assert_eq!(plan.view().field(c"walls").count(), 3);
    assert_eq!(plan.view().field(c"openings").count(), 1);
    assert_eq!(plan.view().field(c"roomTags").count(), 1);
}

static delete_controls: [DialogAnchor; 7] = [
    DialogAnchor {
        id: 19,
        flags: GROW_X,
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
        flags: GROW_X | GROW_Y,
    },
    DialogAnchor {
        id: 16,
        flags: GROW_X | MOVE_Y,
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

struct DeleteCategory {
    key: CString,
    group: CString,
    total: i32,
    index: i32,
    header: i32,
    checked: bool,
}

struct DeleteDialog {
    mark: DrawingMark,
    stamp: u64,
    rooms: Vec<i32>,
    scope: i32,
    rows: Vec<DeleteCategory>,
    layout: DialogFrame,
}

impl DeleteDialog {
    /// # Safety
    /// Capture the selection while the drawing and graph are still live.
    unsafe fn selected_rooms() -> Vec<i32> {
        let editor = app();
        let (drawing, temporary, faces) = unsafe {
            (
                PlanRef::from_raw(plan()),
                PlanRef::from_raw(editor.room_refs.get()),
                FaceView::from_raw(editor.faces.as_ptr()),
            )
        };
        let rooms = RoomSelection {
            faces,
            temporary,
            level: drawing.field(c"levels").at(editor.level.get()).id(),
        };
        (0..faces.rooms().len() as i32)
            .filter(|&i| rooms.picked(i))
            .collect()
    }

    fn columns(&self, list: ReportList<'_>) {
        if let Some(width) = list.client_width() {
            let qty = (self.layout.size.cx / 5).max(60);
            list.column_width(0, (width - qty - 3).max(100));
            list.column_width(1, qty);
        }
    }

    fn totals(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        let (mut total, mut checked, mut all) = (0_i64, 0, 0);
        for (i, row) in self.rows.iter().enumerate().rev() {
            if row.checked {
                total += i64::from(row.total);
                checked += 1;
            }
            all += 1;
            list.check_row(row.index, row.checked);
            if i == 0 || self.rows[i - 1].header != row.header {
                let mut title = [0; 320];
                write_wide(&mut title[..256], &row.group);
                append_wide(&mut title, &format!(" ({checked}/{all})"));
                list.set_cell(row.header, 0, &title);
                list.check_row(row.header, checked == all);
                checked = 0;
                all = 0;
            }
        }
        if total > 0 {
            let plural = if total == 1 { "" } else { "s" };
            let text: Vec<_> =
                format!("{total} object{plural} will be deleted. Use Edit > Undo to restore them.")
                    .encode_utf16()
                    .chain([0])
                    .collect();
            window.child_text(16, &text);
        } else if self.rows.is_empty() {
            window.child_text(
                16,
                wide_str!("There are no objects to delete in this scope."),
            );
        } else {
            window.child_text(
                16,
                wide_str!("Check the categories of objects to delete. Locked layers are excluded."),
            );
        }
        window.enable_child(1, total > 0);
    }

    fn fill(
        &mut self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        values: PlanRef<'_>,
    ) -> Option<()> {
        let checked: std::collections::HashSet<_> = self
            .rows
            .drain(..)
            .filter(|r| r.checked)
            .map(|r| r.key)
            .collect();
        let _redraw = list.refill()?;
        let mut header = None;
        for (i, row) in values.children().enumerate() {
            let group = row.text(c"group");
            if self
                .rows
                .last()
                .is_none_or(|previous| previous.group.as_c_str() != group)
            {
                let mut title = [0; 350];
                write_wide(&mut title, group);
                header = Some(list.insert([&title], -1)?);
            }
            let mut label = [0; 326];
            label[0] = b' ' as u16;
            write_wide(&mut label[1..], row.text(c"name"));
            let total = row.num(c"total") as i32;
            let qty: Vec<_> = total.to_string().encode_utf16().chain([0]).collect();
            let index = list.insert([&label, &qty], i as i64)?;
            self.rows.push(DeleteCategory {
                key: row.id().to_owned(),
                group: group.to_owned(),
                total,
                index,
                header: header?,
                checked: checked.contains(row.id()),
            });
        }
        self.totals(window, list);
        self.columns(list);
        Some(())
    }

    fn set_checks(&mut self, changed: Option<i32>, on: bool) {
        for row in &mut self.rows {
            if changed.is_none_or(|index| index == row.header || index == row.index) {
                row.checked = on;
            }
        }
    }

    fn keys(&self) -> json::Owned {
        let mut keys = json::Owned::empty_object();
        for row in self.rows.iter().filter(|r| r.checked) {
            keys.edit().set_flag(&row.key, true);
        }
        keys
    }

    /// # Safety
    /// The form owns a live editor dialog. The list is a native Unicode
    /// report control, and the notification belongs to this message.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !matches!(msg, 5 | 36 | 78 | 272 | 273) {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(window, 15) }) else {
            if msg == 272 {
                window.end(false);
            }
            return 0;
        };
        if matches!(msg, 5 | 36) {
            let resized = unsafe { resize_dialog(window.handle, self.layout, msg, wp, lp) };
            if resized && msg == 5 {
                self.columns(list);
            }
            return i64::from(resized);
        }
        if msg == 78 {
            if let Some(ReportEvent::Changed) = unsafe { list.event(wp, lp) } {
                // SAFETY: the sender and LVN_ITEMCHANGED code matched.
                if let Some((row, _, Some(on))) = unsafe { list.state_change(lp) } {
                    self.set_checks(Some(row), on);
                    self.totals(window, list);
                    return 1;
                }
            }
            return 0;
        }
        if msg == 272 {
            window.enable_child(10, !self.rooms.is_empty());
            for id in 10..=12 {
                window.check(id, id == 10 + self.scope);
            }
            list.configure_checks(false);
            if !list.fixed_columns(
                [wide_str!("Category"), wide_str!("Objects")],
                [200, 200],
                &[1],
            ) {
                window.end(false);
                return 1;
            }
            self.layout = unsafe { dialog_layout(window.handle, &delete_controls) };
        } else {
            let command = i32::from(wp as u16);
            match command {
                1 | 2 => {
                    if command == 2 || window.child_enabled(1) {
                        window.end_with(i64::from(command));
                    }
                    return 1;
                }
                10..=12 if (wp >> 16) as u16 == 0 => self.scope = command - 10,
                13 | 14 => {
                    self.set_checks(None, command == 13);
                    self.totals(window, list);
                    return 1;
                }
                _ => return 0,
            }
        }
        if !self.mark.current() {
            window.end(false);
            return 1;
        }
        // Collect all data before sending any list view messages.
        let values = unsafe { category_list(self.scope) };
        if self.fill(window, list, values.view()).is_none() {
            window.end(false);
        }
        1
    }

    /// # Safety
    /// Start with the current editor and owner window. The form owns
    /// its data while nested notifications may change the document.
    unsafe fn show() {
        let Some(mark) = DrawingMark::capture() else {
            return;
        };
        let stamp = unsafe { PlanRef::from_raw(plan()) }.stamp(0);
        let rooms = unsafe { Self::selected_rooms() };
        let scope = if rooms.is_empty() {
            SCOPE_FLOOR
        } else {
            SCOPE_ROOMS
        };
        let form = Self {
            mark,
            stamp,
            rooms,
            scope,
            rows: Vec::new(),
            layout: DialogFrame::default(),
        };
        let (result, form) = unsafe { run_form(app().main.get(), 212, form, Self::message) };
        if result != 1 || !mark.current() {
            return;
        }
        let keys = form.keys();
        if keys.view().count() == 0 {
            return;
        }
        unsafe { cancel_drag() };
        // Recheck after cancellation too. Only apply the choice to the
        // same drawing, floor, contents and (for room scope) room set.
        if !mark.current()
            || unsafe { PlanRef::from_raw(plan()) }.stamp(0) != form.stamp
            || (form.scope == SCOPE_ROOMS && unsafe { Self::selected_rooms() } != form.rooms)
        {
            return;
        }
        if unsafe { apply_categories(form.scope, keys.view()) } > 0 {
            unsafe { changed(true) };
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn layer_command(cmd: i32) -> bool {
    'cases1: {
        match cmd {
            ENTITY_LAYER | MANAGE_LAYERS | LAYER_PAINT => {
                layer_props(cmd);
            }
            LAYER_PRESETS => {
                layer_presets();
            }
            NEW_LAYER => {
                new_layer(app().edit_mode.get() == LAYER_PAINT);
            }
            DELETE_OBJECTS => {
                if !workspace_active().is_null() {
                    break 'cases1;
                }
                unsafe { DeleteDialog::show() };
                break 'cases1;
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

const LC_NAME: i32 = 0;
const LC_USED: i32 = 1;
const LC_PLAN: i32 = 2;
const LC_LOCK: i32 = 3;
const LC_COLOR: i32 = 4;
const LC_FILL: i32 = 5;
const LC_LINE: i32 = 6;
const LC_WEIGHT: i32 = 7;
const LC_TEXT: i32 = 8;
const LC_3D: i32 = 9;
const LC_TYPE: i32 = 10;
const LC_SET: i32 = 11;
#[derive(Copy, Clone)]
struct LayerField {
    key: &'static CStr,
    label: &'static CStr,
    width: i32,
}
const LAYER_FIELDS: [LayerField; 12] = [
    LayerField {
        key: c"name",
        label: c"Name",
        width: 170,
    },
    LayerField {
        key: c"used",
        label: c"Used",
        width: 52,
    },
    LayerField {
        key: c"plan",
        label: c"Plan",
        width: 49,
    },
    LayerField {
        key: c"locked",
        label: c"Lock",
        width: 49,
    },
    LayerField {
        key: c"color",
        label: c"Color",
        width: 112,
    },
    LayerField {
        key: c"fill",
        label: c"Fill",
        width: 138,
    },
    LayerField {
        key: c"lineStyle",
        label: c"Line Style",
        width: 82,
    },
    LayerField {
        key: c"weight",
        label: c"Line Wt",
        width: 72,
    },
    LayerField {
        key: c"textSize",
        label: c"Text Style",
        width: 91,
    },
    LayerField {
        key: c"d3",
        label: c"3D",
        width: 48,
    },
    LayerField {
        key: c"type",
        label: c"Type",
        width: 100,
    },
    LayerField {
        key: c"set",
        label: c"Layer Set",
        width: 156,
    },
];
fn layer_match(query: &[u16], name: &std::ffi::CStr) -> bool {
    let mut label = [0; 1024];
    write_wide(&mut label, name);
    SearchLocale::User.contains(&label, query)
}

fn layer_compare(
    k: i32,
    key: &std::ffi::CStr,
    x: PlanRef<'_>,
    y: PlanRef<'_>,
) -> std::cmp::Ordering {
    let primary = match k {
        LC_USED | LC_PLAN | LC_LOCK | LC_3D => {
            compare_measure(y.number(key, -1.), x.number(key, -1.))
        }
        LC_WEIGHT | LC_TEXT => compare_measure(x.number(key, 1e9), y.number(key, 1e9)),
        _ => compare_names(x.text(key), y.text(key)),
    };
    primary.then_with(|| compare_names(x.text(c"name"), y.text(c"name")))
}

fn sheet_layer_rows(
    mut rows: PlanEdit<'_>,
    mut selection: PlanEdit<'_>,
    query: &[u16],
    items: PlanRef<'_>,
    active: i32,
    sets: PlanRef<'_>,
) {
    for (i, item) in items.children().enumerate() {
        let kind = sheet_item_label(item);
        let name = [item.text(c"title"), item.text(c"text")]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or(kind);
        if !layer_match(query, name) {
            continue;
        }
        let mut row = rows.append_object();
        row.set_number(c"index", i as f64);
        row.set_text(c"id", item.id());
        row.set_text(c"name", name);
        row.set_text(c"type", kind);
        if i as i32 == active {
            selection.set_flag(item.id(), true)
        }
        if item.is(c"kind", c"plan") {
            let set = sets.find_id(item.text(c"layerSetId"));
            row.set_text(
                c"set",
                if set.is_null() {
                    c"Active layer set"
                } else {
                    set.text(c"name")
                },
            );
            row.set_text(c"setId", set.id())
        }
    }
}

use std::{
    cell::{Cell, RefCell},
    ffi::CString,
    rc::Rc,
};

impl LayerField {
    fn column(&self, index: usize, layout: bool) -> ReportColumn<'_> {
        ReportColumn {
            title: if layout && index == 0 {
                c"Layout View"
            } else {
                self.label
            },
            width: self.width,
            align: if layout || index == 0 {
                ColumnAlign::Left
            } else {
                ColumnAlign::Center
            },
        }
    }
}

fn column_key(column: i32) -> Option<&'static CStr> {
    if !(LC_COLOR..=LC_3D).contains(&column) {
        return None;
    }
    Some(if column == LC_TEXT {
        c"textStyle"
    } else {
        LAYER_FIELDS.get(column as usize)?.key
    })
}
fn layer_column(prefs: PlanRef<'_>, column: i32) -> bool {
    let Some(key) = column_key(column) else {
        return true;
    };
    !prefs
        .field(c"layerColumns")
        .children()
        .any(|item| item.as_text() == key)
}

fn toggle_column(mut prefs: PlanEdit<'_>, column: i32) {
    let Some(key) = column_key(column) else {
        return;
    };
    let mut hidden = prefs.ensure_array(c"layerColumns");
    let index = hidden
        .view()
        .children()
        .position(|item| item.as_text() == key);
    if let Some(i) = index {
        hidden.take_slot(i as i32);
    } else {
        hidden.append_owned(json::Owned::text(key));
    }
}

fn layer_value(row: PlanRef<'_>, column: i32, units: LengthFormat) -> CString {
    let Some(field) = LAYER_FIELDS.get(column as usize) else {
        return CString::default();
    };
    let key = field.key;
    if !row.has(key) {
        return CString::default();
    }
    match column {
        LC_USED if row.num(key) == 0. => CString::default(),
        LC_USED => CString::new((row.num(key) as i32).to_string()).unwrap_or_default(),
        LC_PLAN | LC_LOCK | LC_3D => if row.num(key) != 0. { c"On" } else { c"Off" }.to_owned(),
        LC_WEIGHT => CString::new(format!("{:.0}", row.num(key) * 10.)).unwrap_or_default(),
        LC_TEXT => CString::new(units.text(row.num(key)).as_bytes()).unwrap_or_default(),
        _ => row.text(key).to_owned(),
    }
}

#[derive(Default)]
struct LayerTable {
    rows: Option<json::Owned>,
    sampling: Option<LayerSampling>,
    drawing: Option<DrawingMark>,
    columns: Vec<i32>,
    set_ids: Vec<CString>,
    lengths: Option<LengthFormat>,
    sort: i32,
    reverse: bool,
    layout: bool,
}

struct LayerSampling {
    drawing: DrawingMark,
    stamp: u64,
    styles: json::Owned,
    room_uses: json::Owned,
}

struct LayerRows<'a> {
    drawing: PlanRef<'a>,
    library: PlanRef<'a>,
    stats: PlanRef<'a>,
    styles: PlanRef<'a>,
    only_selected: bool,
    only_used: bool,
    query: &'a [u16],
}

impl LayerRows<'_> {
    fn collect(&self, sort: i32, reverse: bool) -> json::Owned {
        let imported = imported_layer_rows(self.drawing);
        let mut rows = json::Owned::empty_array();
        let mut out = rows.edit();
        for (items, custom) in [
            (self.library.field(c"layers"), false),
            (self.drawing.field(c"userLayers"), true),
            (imported.view(), false),
        ] {
            for entry in items.children() {
                let key = layer_name(entry, custom, 512);
                let name = entry.text(c"name");
                let group = if custom {
                    c"User Defined"
                } else {
                    entry.text(c"group")
                };
                let usage = self.stats.field(&key);
                let style = self.styles.field(&key);
                if !layer_match(self.query, name)
                    || (self.only_selected && usage.num(c"selected") == 0.)
                    || (self.only_used && usage.num(c"total") == 0. && style.count() == 0)
                {
                    continue;
                }
                let mut row = out.append_object();
                row.set_text(c"id", &key);
                row.set_text(c"name", if name.is_empty() { &key } else { name });
                row.set_text(c"group", if group.is_empty() { c"Other" } else { group });
                row.set_number(c"used", usage.num(c"total"));
                row.set_number(c"here", usage.num(c"here"));
                row.set_number(c"plan", f64::from(layer_visible(self.drawing, &key, false)));
                row.set_number(
                    c"locked",
                    f64::from(!key.is_empty() && self.drawing.field(c"layerLocks").flag(&key)),
                );
                if custom || entry.flag(c"has3d") {
                    row.set_number(c"d3", f64::from(layer_visible(self.drawing, &key, true)));
                }
                if !style.is_null() {
                    row.merge_from(style);
                    let solid = style.text(c"fill");
                    if !solid.is_empty() {
                        row.set_text(c"fillColor", solid);
                    }
                    let fill = match (style.flag(c"hatch"), !solid.is_empty()) {
                        (true, true) => c"Pattern + solid",
                        (true, false) => c"Pattern",
                        (false, true) => c"Solid",
                        _ => c"",
                    };
                    row.set_text(c"fill", fill);
                }
            }
        }
        if let Some(field) = LAYER_FIELDS.get(sort as usize) {
            out.sort_rows(|x, y| {
                let order = layer_compare(sort, field.key, x, y);
                if reverse {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        rows
    }
}

fn layer_details(row: PlanRef<'_>, units: LengthFormat) -> CString {
    let summary = CString::new(format!(
        "{} objects, {} here. {}. {}.",
        row.num(c"used") as i32,
        row.num(c"here") as i32,
        if row.num(c"plan") != 0. {
            "Shown"
        } else {
            "Hidden"
        },
        if row.num(c"locked") != 0. {
            "Locked"
        } else {
            "Unlocked"
        }
    ))
    .unwrap_or_default();
    bounded_label(
        &[
            row.text(c"group"),
            c" / ",
            row.text(c"name"),
            c"\n",
            &summary,
            c"\n",
            row.text(c"color"),
            c"  ",
            row.text(c"fill"),
            c"  ",
            row.text(c"lineStyle"),
            c"  ",
            &layer_value(row, LC_WEIGHT, units),
            c"  ",
            &layer_value(row, LC_TEXT, units),
        ],
        1099,
    )
}

impl LayerTable {
    fn data(&self) -> PlanRef<'_> {
        self.rows
            .as_ref()
            .map_or(PlanRef::empty(), json::Owned::view)
    }

    fn selection(&self, list: ReportList<'_>) -> json::Owned {
        let mut keys = json::Owned::empty_object();
        let rows = self.data();
        let mut selected = keys.edit();
        for index in list.selections().take(rows.count() as usize) {
            let id = rows.at(index).id();
            if !id.is_empty() {
                selected.set_flag(id, true);
            }
        }
        keys
    }

    fn single(&self, list: ReportList<'_>) -> PlanRef<'_> {
        let mut selection = list.selections();
        match (selection.next(), selection.next()) {
            (Some(index), None) => self.data().at(index),
            _ => PlanRef::empty(),
        }
    }

    fn configure(&mut self, list: ReportList<'_>, cols: Vec<i32>) -> bool {
        if self.columns != cols {
            let titles: Vec<_> = cols
                .iter()
                .enumerate()
                .map(|(i, &column)| LAYER_FIELDS[column as usize].column(i, self.layout))
                .collect();
            if !list.replace_columns(&titles) {
                self.columns.clear();
                return false;
            }
            self.columns = cols;
        }
        for (i, &column) in self.columns.iter().enumerate() {
            list.sort_indicator(
                i,
                (!self.layout && self.sort == column).then_some(self.reverse),
            );
        }
        list.live()
    }

    /// # Safety
    /// Collect counts and styles while the editor has a live drawing.
    /// No borrowed live rows are kept in the table or across control calls.
    unsafe fn plan_data(
        &mut self,
        mark: DrawingMark,
        follow: bool,
        query: &[u16],
    ) -> Option<json::Owned> {
        let stamp = unsafe { layer_style_revision(app().doc.as_ptr()) };
        if !self
            .sampling
            .as_ref()
            .is_some_and(|s| s.drawing.same_drawing() && s.stamp == stamp)
        {
            let mut room_uses = json::Owned::empty_object();
            let styles = unsafe { sample_layer_styles(room_uses.edit()) };
            if !mark.current() {
                return None;
            }
            self.sampling = Some(LayerSampling {
                drawing: mark,
                stamp,
                styles,
                room_uses,
            });
        }
        let sampling = self.sampling.as_ref()?;
        let stats = unsafe { layer_counts(sampling.room_uses.view(), false) };
        if !mark.current() {
            return None;
        }
        let data = LayerRows {
            drawing: unsafe { PlanRef::from_raw(plan()) },
            library: unsafe { PlanRef::from_raw(scene_library().data) },
            stats: stats.view(),
            styles: sampling.styles.view(),
            query,
            only_selected: follow && selection_count() != 0,
            only_used: unsafe { PlanRef::from_raw(app().prefs.get()) }.flag(c"layersUsedOnly"),
        };
        Some(data.collect(self.sort, self.reverse))
    }

    fn details(&self, list: ReportList<'_>, window: DialogWindow<'_>) {
        let Some(units) = self.lengths else {
            return;
        };
        let mut selected = list.selections().take(self.data().count() as usize);
        let first = selected.next();
        let n = usize::from(first.is_some()) + selected.count();
        let row = if n == 1 {
            self.data().at(first.unwrap_or(-1))
        } else {
            PlanRef::empty()
        };
        window.enable_child(20, n > 0);
        window.enable_child(19, self.set_ids.len() > 1);
        let label = if self.layout {
            let selected = self
                .set_ids
                .iter()
                .rposition(|id| id.as_c_str() == row.text(c"setId"))
                .map_or(0, |index| index as i32 + 1);
            window.select_combo(11, selected);
            window.enable_child(11, row.has(c"set"));
            if self.data().count() == 0 {
                c"No layout views to show."
            } else if row.has(c"set") {
                c"Choose a layer set for the selected plan view."
            } else {
                c"Select a floor plan view on this page to change its layer set."
            }
            .to_owned()
        } else if !row.is_null() {
            layer_details(row, units)
        } else if n != 0 {
            CString::new(format!("{n} layers selected.")).unwrap_or_default()
        } else if self.data().count() == 0 {
            c"No layers match.".to_owned()
        } else {
            CString::new(format!(
                "{} layers. Double-click a layer name to find its objects.",
                self.data().count()
            ))
            .unwrap_or_default()
        };
        let mut text = [0; 1100];
        write_wide(&mut text, &label);
        window.child_text(21, &text);
    }

    fn showing_layout() -> bool {
        let workspace = workspace_active();
        !workspace.is_null() && workspace == workspace_find(SHEETS)
    }

    fn current(&self) -> bool {
        self.drawing.is_some_and(DrawingMark::current) && self.layout == Self::showing_layout()
    }

    /// # Safety
    /// The active document and resource 220 are owned by this thread.
    /// This is the only update of this table until the method returns.
    unsafe fn rebuild(&mut self, window: DialogWindow<'_>) -> Option<()> {
        let list = unsafe { ReportList::attach(window, 10) }?;
        let mark = DrawingMark::capture()?;
        let layout = Self::showing_layout();
        let keep_selection =
            !layout && !self.layout && self.drawing.is_some_and(DrawingMark::same_drawing);
        self.drawing = None;
        let mut keep = if keep_selection {
            self.selection(list)
        } else {
            json::Owned::empty_object()
        };
        let top = list.top_index().unwrap_or(0);
        let mut input = [0; 256];
        let query = window.read_child(13, &mut input)?;
        let follow = !window.checked(14);
        if !window.is_live() || !mark.current() {
            return None;
        }
        let next = if layout {
            let mut rows = json::Owned::empty_array();
            unsafe {
                with_sheet_layers(|items, active| {
                    let sets = PlanRef::from_raw(plan()).field(c"layerSets");
                    sheet_layer_rows(rows.edit(), keep.edit(), query, items, active, sets)
                })
            }?;
            rows
        } else {
            unsafe { self.plan_data(mark, follow, query) }?
        };
        if !window.is_live() || !mark.current() || layout != Self::showing_layout() {
            return None;
        }
        let drawing = unsafe { PlanRef::from_raw(plan()) };
        let prefs = unsafe { PlanRef::from_raw(app().prefs.get()) };
        let cols = if layout {
            vec![LC_NAME, LC_TYPE, LC_SET]
        } else {
            (LC_NAME..=LC_3D)
                .filter(|&k| layer_column(prefs, k))
                .collect()
        };
        let lengths = LengthFormat::of(drawing);
        let mut set_names = Vec::new();
        let mut set_ids = Vec::new();
        let mut selected_set = -1;
        if layout {
            set_names.push(utf16::<512>("Active layer set"));
        }
        for set in drawing.field(c"layerSets").children() {
            let mut label = [0; 512];
            write_wide(&mut label, set.text(c"name"));
            if !layout && drawing.is(c"activeLayerSet", set.id()) {
                selected_set = set_ids.len() as i32;
            }
            set_ids.push(set.id().to_owned());
            set_names.push(label);
        }
        // The remaining rows and labels belong to this update. Deleting
        // the previous list can close this dialog and replace the drawing.
        let _redraw = list.refill()?;
        self.layout = layout;
        list.single_selection(layout);
        if !self.configure(list, cols) {
            return None;
        }
        window.combo(11, set_names.iter().map(|s| s.as_slice()), selected_set)?;
        window.enable_child(11, true);
        let mut selected = None;
        for (i, row) in next.view().children().enumerate() {
            let index = i as i32;
            for (j, &column) in self.columns.iter().enumerate() {
                let mut label = [0; 1024];
                if !matches!(column, LC_PLAN | LC_LOCK | LC_3D) {
                    write_wide(&mut label, &layer_value(row, column, lengths));
                }
                if j == 0 {
                    if list.insert_row(index, &label, None) != Some(index) {
                        return None;
                    }
                } else {
                    list.set_cell(index, j as i32, &label);
                }
            }
            if !list.live() {
                return None;
            }
            if keep.view().has(row.id()) {
                list.mark(index);
                if selected.is_none() {
                    list.focus_row(index);
                    selected = Some(index);
                }
            }
        }
        if !mark.current() || !window.is_live() || layout != Self::showing_layout() {
            return None;
        }
        self.rows = Some(next);
        self.lengths = Some(lengths);
        self.set_ids = set_ids;
        self.drawing = Some(mark);
        self.details(list, window);
        self.size(window);
        if top > 0 && top < self.data().count() {
            list.scroll_rows(top);
        }
        if let Some(index) = selected.filter(|_| layout) {
            list.ensure_visible(index);
        }
        Some(())
    }

    fn size(&self, window: DialogWindow<'_>) {
        if !window.is_live() {
            return;
        }
        let mut r = tagRECT::default();
        // SAFETY: dialog coordinates and DPI are copied before resizing.
        if unsafe { GetClientRect(window.handle, &mut r) } == 0 {
            return;
        }
        let row = MulDiv(25, unsafe { GetDpiForWindow(window.handle) } as i32, 96).max(1);
        let w = (r.right - 8).max(40);
        let mut bottom = r.bottom - 4;
        let mut y = 4;
        let controls = bottom >= 3 * row;
        let follow = controls && !self.layout && selection_count() != 0 && bottom >= 5 * row;
        let details = bottom >= 8 * row;
        let buttons = !self.layout && bottom >= 6 * row;
        let button_rows = if w >= 13 * row { 1 } else { 2 };
        for id in 11..=21 {
            let show = match id {
                14 => follow,
                21 => details,
                15..=20 => buttons,
                _ => controls,
            };
            if show {
                window.show_child(id);
            } else {
                window.hide_child(id);
            }
        }
        let place = |id, x, y, width, height| {
            if window.is_live() {
                // SAFETY: the child is looked up again after every move.
                unsafe {
                    MoveWindow(GetDlgItem(window.handle, id), x, y, width, height, 1);
                }
            }
        };
        if controls {
            let mut combo_y = y;
            let combo = unsafe { GetDlgItem(window.handle, 11) };
            let mut actual = tagRECT::default();
            if !combo.is_null() && unsafe { GetWindowRect(combo, &mut actual) } != 0 {
                let combo_h = actual.bottom.saturating_sub(actual.top);
                combo_y = y + (row - combo_h) / 2;
            }
            place(11, 4, combo_y, w - row - 3, row * 10);
            place(12, 4 + w - row, y, row, row);
            y += row + 3;
            place(13, 4, y, w, row);
            y += row + 3;
        }
        if follow {
            place(14, 4, y, w, row);
            y += row + 2;
        }
        if details {
            let height = (row * 3).min(bottom / 4);
            bottom -= height;
            place(21, 4, bottom, w, height);
            bottom -= 3;
        }
        if buttons {
            let n = 6 / button_rows;
            bottom -= (row + 3) * button_rows;
            for i in 0..6 {
                let left = w * (i % n) / n;
                place(
                    15 + i,
                    4 + left,
                    bottom + (row + 3) * (i / n),
                    w * ((i % n) + 1) / n - left - 2,
                    row,
                );
            }
        }
        place(10, 4, y, w, (bottom - y).max(15));
    }

    /// # Safety
    /// The drawing must be readable on the editor thread. The key object
    /// is a separate copy and remains live throughout selection.
    unsafe fn find(&self, list: ReportList<'_>) {
        let wanted = self.selection(list);
        if !self.current() || !list.live() {
            return;
        }
        let keys = wanted.view();
        let off = keys.count() == 1
            && keys.at(0).key().is_some_and(|key| {
                !layer_visible(unsafe { PlanRef::from_raw(plan()) }, key, false)
            });
        let n = unsafe { find_layers(wanted.view()) };
        if n <= 0 {
            unsafe {
                notice(if n != 0 {
                    wide_ptr!("More than 4,096 objects are on these layers.")
                } else {
                    wide_ptr!("No unlocked objects were found on these layers.")
                });
            }
        } else {
            unsafe {
                zoom_to_selection();
            }
            if off && list.live() {
                unsafe {
                    SetWindowTextW(
                        app().status.get(),
                        wide_ptr!("The selected layer is hidden in plan view."),
                    );
                }
            }
        }
    }

    /// # Safety
    /// Supply independent keys and the live editor thread's active plan.
    unsafe fn toggle(keys: PlanRef<'_>, column: i32, on: bool) {
        if keys.count() == 0 {
            return;
        }
        for key in keys.children().filter_map(PlanRef::key) {
            if column == LC_LOCK {
                unsafe {
                    change_layer_lock(key, on);
                }
                continue;
            }
            let three = column == LC_3D;
            let drawing = unsafe { PlanRef::from_raw(plan()) };
            if three
                && !key.to_bytes().starts_with(b"user:")
                && !layer_definition(
                    unsafe { PlanRef::from_raw(scene_library().data) },
                    drawing,
                    key,
                )
                .flag(c"has3d")
            {
                continue;
            }
            if three || column == LC_PLAN {
                set_layer_visibility(unsafe { PlanEdit::from_raw(plan()) }, key, three, on);
            }
        }
        app().action.set(fixed_text(if column == LC_LOCK {
            c"Change layer lock"
        } else {
            c"Change layer visibility"
        }));
        unsafe {
            changed(true);
        }
    }

    fn context_menu(
        &self,
        keys: PlanRef<'_>,
        single: bool,
        follow: bool,
        prefs: PlanRef<'_>,
    ) -> Option<ToolMenu> {
        let menu = ToolMenu::new()?;
        if !self.layout {
            if keys.count() != 0 {
                menu.command(1, wide_str!("Find Objects on Selected Layers"), true);
                menu.command(2, wide_str!("Show in Plan"), true);
                menu.command(3, wide_str!("Hide in Plan"), true);
                menu.command(4, wide_str!("Show in 3D"), true);
                menu.command(5, wide_str!("Hide in 3D"), true);
                menu.command(6, wide_str!("Lock Selected Layers"), true);
                menu.command(7, wide_str!("Unlock Selected Layers"), true);
                if single {
                    menu.command(8, wide_str!("Layer Properties..."), true);
                    if !app().sel.get().is_null() {
                        menu.command(9, wide_str!("Move Selection to This Layer"), true);
                    }
                }
                menu.separator();
            }
            menu.command(10, wide_str!("New Layer..."), true);
            menu.command(11, wide_str!("Manage Layer Sets..."), true);
            menu.checked_command(
                12,
                wide_str!("Only Layers in Use"),
                true,
                prefs.flag(c"layersUsedOnly"),
            );
            menu.checked_command(13, wide_str!("Follow Selection"), true, follow);
            if let Some(cols) = ToolMenu::new() {
                for column in LC_COLOR..=LC_3D {
                    let mut label = [0; 64];
                    write_wide(&mut label, LAYER_FIELDS[column as usize].label);
                    cols.checked_command(100 + column, &label, true, layer_column(prefs, column));
                }
                menu.submenu(cols, wide_str!("Columns"));
            }
        }
        menu.command(14, wide_str!("Group Layers in a Tree"), true);
        Some(menu)
    }

    /// # Safety
    /// The modal menu uses the current live dialog and editor. Selection
    /// keys are private copies and no original JSON borrow crosses it.
    unsafe fn popup(&self, window: DialogWindow<'_>, list: ReportList<'_>, mut point: tagPOINT) {
        if point.x == -1 && point.y == -1 {
            let anchor = list
                .selected()
                .and_then(|index| list.row_menu_point(index))
                .or_else(|| {
                    window.child_screen_rect(12).map(|r| tagPOINT {
                        x: r.left,
                        y: r.bottom,
                    })
                });
            let Some(position) = anchor else {
                return;
            };
            point = position;
        }
        let keys = self.selection(list);
        let single = !self.single(list).is_null();
        let follow = !window.checked(14);
        let Some(target) = (unsafe { PropertyMark::capture() }) else {
            return;
        };
        let Some(menu) = self.context_menu(keys.view(), single, follow, unsafe {
            PlanRef::from_raw(app().prefs.get())
        }) else {
            return;
        };
        if !self.current() || !list.live() {
            return;
        }
        let cmd = unsafe { menu.choose(window.handle, point) };
        if cmd == 0 || !list.live() || !self.current() || !unsafe { target.current() } {
            return;
        }
        let now = self.selection(list);
        if !list.live() || !keys.view().same_value(now.view()) || !unsafe { target.current() } {
            return;
        }
        let single_key = (keys.view().count() == 1)
            .then(|| keys.view().at(0).key())
            .flatten();
        match cmd {
            1 => unsafe { self.find(list) },
            2..=7 => {
                let column = match cmd {
                    2 | 3 => LC_PLAN,
                    4 | 5 => LC_3D,
                    _ => LC_LOCK,
                };
                unsafe {
                    Self::toggle(keys.view(), column, cmd & 1 == 0);
                }
            }
            8 => {
                if let Some(key) = single_key {
                    unsafe {
                        edit_layer(&key);
                    }
                }
            }
            9 => {
                if let Some(key) = single_key.filter(|_| selection_count() != 0) {
                    let applied = unsafe { assign_selection_layer(&key) };
                    unsafe { changed(applied) };
                }
            }
            10 => unsafe {
                new_layer(false);
            },
            11 => unsafe {
                layer_presets();
            },
            12 => {
                let mut prefs = unsafe { PlanEdit::from_raw(app().prefs.get()) };
                let used = prefs.view().flag(c"layersUsedOnly");
                prefs.set_flag(c"layersUsedOnly", !used);
            }
            13 => {
                if window.checked(14) == follow {
                    return;
                }
                window.check(14, follow);
                if !window.is_live() {
                    return;
                }
                unsafe { PlanEdit::from_raw(app().prefs.get()) }
                    .set_flag(c"layersSelectedOnly", !follow);
            }
            14 => unsafe {
                SendMessageW(GetParent(window.handle), 32768 + 55, 1, 0);
            },
            _ if (100 + LC_COLOR..=100 + LC_3D).contains(&cmd) => {
                toggle_column(unsafe { PlanEdit::from_raw(app().prefs.get()) }, cmd - 100)
            }
            _ => return,
        }
        if (matches!(cmd, 12 | 13) || cmd >= 100) && window.is_live() {
            unsafe {
                preferences_save();
                refresh_layer_panel(window.handle);
            }
        }
    }

    /// # Safety
    /// Verify the row still names this specific sheet item. A page change
    /// can reuse the same list index without changing the drawing history.
    unsafe fn sheet_choice(&self, row: PlanRef<'_>, set: Option<&CStr>) -> bool {
        if !self.layout || !self.current() || row.is_null() {
            return false;
        }
        let index = row.num(c"index") as i32;
        let found = unsafe {
            with_sheet_layers(|items, _| {
                let item = items.at(index);
                !item.is_null()
                    && item.id() == row.id()
                    && sheet_item_label(item) == row.text(c"type")
            })
        };
        found == Some(true) && self.current() && unsafe { select_sheet_layer(index, set) }
    }

    unsafe fn click(
        &self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        index: i32,
        column: i32,
        twice: bool,
    ) {
        let Some(&k) = self.columns.get(column as usize) else {
            return;
        };
        let row = self.data().at(index);
        if row.is_null() || !self.current() {
            return;
        }
        if self.layout {
            if unsafe { self.sheet_choice(row, None) } && k == LC_SET && window.child_enabled(11) {
                window.focus_child(11);
            }
        } else if matches!(k, LC_PLAN | LC_LOCK | LC_3D) {
            let field = LAYER_FIELDS[k as usize].key;
            if !twice && row.has(field) {
                let mut keys = json::Owned::empty_object();
                keys.edit().set_flag(row.id(), true);
                unsafe {
                    Self::toggle(keys.view(), k, row.num(field) == 0.);
                }
            }
        } else if twice && matches!(k, LC_NAME | LC_USED) {
            unsafe {
                self.find(list);
            }
        } else if twice {
            unsafe {
                edit_layer(row.id());
            }
        }
    }

    unsafe fn choose_set(&self, window: DialogWindow<'_>, list: ReportList<'_>) {
        let Some(i) = window.combo_index(11) else {
            return;
        };
        if !self.current() {
            return;
        }
        if self.layout {
            let row = self.single(list);
            if !list.live() || !row.has(c"set") {
                return;
            }
            let name = if i == 0 {
                c""
            } else if let Some(set) = self.set_ids.get((i - 1) as usize) {
                set.as_c_str()
            } else {
                return;
            };
            unsafe {
                self.sheet_choice(row, Some(name));
            }
        } else if let Some(id) = self.set_ids.get(i as usize) {
            let sets = unsafe { PlanRef::from_raw(plan()) }.field(c"layerSets");
            if sets.at(i).id() == id.as_c_str() && !sets.at(i).is_null() {
                unsafe {
                    layer_set_action(PlanViewAction::Switch(i));
                }
            }
        }
    }

    /// # Safety
    /// Only dispatch verified messages for the layer grid resource.
    unsafe fn command(&mut self, window: DialogWindow<'_>, list: ReportList<'_>, wp: u64) -> i64 {
        let cmd = wp as u16 as i32;
        let event = (wp >> 16) as u16;
        match (cmd, event) {
            (13, 768) => unsafe {
                refresh_layer_panel(window.handle);
            },
            (11, 1) => unsafe {
                self.choose_set(window, list);
            },
            (12, 0) => {
                if let Some(r) = window.child_screen_rect(12) {
                    unsafe {
                        self.popup(
                            window,
                            list,
                            tagPOINT {
                                x: r.left,
                                y: r.bottom,
                            },
                        );
                    }
                }
            }
            (14, 0) => {
                let follow = !window.checked(14);
                if window.is_live() {
                    unsafe { PlanEdit::from_raw(app().prefs.get()) }
                        .set_flag(c"layersSelectedOnly", follow);
                    unsafe {
                        preferences_save();
                        refresh_layer_panel(window.handle);
                    }
                }
            }
            (15..=20, 0) if !self.layout && self.current() => match cmd {
                15 => {
                    list.mark_all(true);
                    self.details(list, window);
                }
                20 => unsafe {
                    self.find(list);
                },
                _ => unsafe {
                    layer_set_action(match cmd {
                        16 | 17 => PlanViewAction::Copy {
                            suggest_name: cmd == 17,
                        },
                        18 => PlanViewAction::Rename,
                        _ => PlanViewAction::Delete,
                    });
                },
            },
            _ => return 0,
        }
        1
    }

    /// # Safety
    /// Copy the header and the fields specific to the reported code while
    /// the control owns the notification. Never retain the message pointer.
    unsafe fn notify(
        &mut self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        wp: u64,
        lp: i64,
    ) -> i64 {
        if wp != 10 || lp == 0 {
            return 0;
        }
        let hdr = unsafe { (lp as *const tagNMHDR).read_unaligned() };
        if hdr.idFrom != 10 || !list.from_grid(hdr.hwndFrom) {
            return 0;
        }
        match hdr.code as i32 {
            -12 if !self.layout => {
                let draw = lp as *const tagNMLVCUSTOMDRAW;
                // dwItemSpec is defined only for an item notification.
                let stage = unsafe { (&raw const (*draw).nmcd.dwDrawStage).read_unaligned() };
                let result = match stage {
                    1 => 32,
                    65537 => 16,
                    65538 => {
                        let (dc, index) = unsafe {
                            (
                                (&raw const (*draw).nmcd.hdc).read_unaligned(),
                                (&raw const (*draw).nmcd.dwItemSpec).read_unaligned(),
                            )
                        };
                        if let Ok(index) = i32::try_from(index) {
                            if !dc.is_null() {
                                unsafe {
                                    self.paint_cells(window, list, hdr.hwndFrom, index, dc);
                                }
                            }
                        }
                        0
                    }
                    _ => 0,
                };
                if window.is_live() {
                    unsafe {
                        SetWindowLongPtrW(window.handle, 0, result);
                    }
                }
            }
            -108 if !self.layout => {
                let column = unsafe {
                    (&raw const (*(lp as *const tagNMLISTVIEW)).iSubItem).read_unaligned()
                };
                if let Some(&index) = self.columns.get(column as usize) {
                    self.reverse = self.sort == index && !self.reverse;
                    self.sort = index;
                    unsafe {
                        refresh_layer_panel(window.handle);
                    }
                }
            }
            _ => match unsafe { list.event(wp, lp) } {
                Some(ReportEvent::Changed) => self.details(list, window),
                Some(ReportEvent::Click { row, column, twice }) => unsafe {
                    self.click(window, list, row, column, twice);
                },
                _ => return 0,
            },
        }
        1
    }

    /// # Safety
    /// The list owns this custom-draw DC through the post-paint call.
    /// Do not retain it between messages or select the temporary brushes.
    unsafe fn paint_cells(
        &self,
        window: DialogWindow<'_>,
        list: ReportList<'_>,
        handle: *mut c_void,
        index: i32,
        dc: *mut c_void,
    ) {
        let row = self.data().at(index);
        if row.is_null() || !list.live() {
            return;
        }
        let side = MulDiv(13, unsafe { GetDpiForWindow(window.handle) } as i32, 96);
        let theme = ButtonTheme(std::ptr::NonNull::new(unsafe {
            OpenThemeData(handle, wide_ptr!("Button"))
        }));
        for (i, &column) in self.columns.iter().enumerate().skip(1) {
            let Some(field) = LAYER_FIELDS.get(column as usize) else {
                continue;
            };
            if !row.has(field.key) {
                continue;
            }
            let Some(rect) = list.cell_rect(index, i as i32) else {
                continue;
            };
            let size = side
                .min(rect.bottom - rect.top - 2)
                .min(rect.right - rect.left - 2);
            if size <= 0 {
                continue;
            }
            let left = (rect.left + rect.right - size) / 2;
            let top = (rect.top + rect.bottom - size) / 2;
            let mut area = tagRECT {
                left,
                top,
                right: left + size,
                bottom: top + size,
            };
            if matches!(column, LC_PLAN | LC_LOCK | LC_3D) {
                let checked = row.num(field.key) != 0.;
                let drawn = theme.0.is_some_and(|t| unsafe {
                    DrawThemeBackground(
                        t.as_ptr(),
                        dc,
                        3,
                        if checked { 5 } else { 1 },
                        &mut area,
                        null_mut(),
                    ) >= 0
                });
                if !drawn && list.live() {
                    unsafe {
                        DrawFrameControl(dc, &mut area, 4, if checked { 1024 } else { 0 });
                    }
                }
            } else if matches!(column, LC_COLOR | LC_FILL) {
                let hex = row.text(if column == LC_COLOR {
                    c"color"
                } else {
                    c"fillColor"
                });
                let hatch = row.flag(c"hatch");
                let width = size.min(rect.right - rect.left - 4);
                if width < 2 || hex.is_empty() && !hatch {
                    continue;
                }
                area.left = rect.left + 2;
                area.right = area.left + width;
                let rgb = parse_color(hex.to_bytes(), true).unwrap_or(13684944);
                let ink = rgb.swap_bytes() >> 8;
                let brush = if column == LC_FILL && hatch {
                    DrawingObject::hatch_brush(2, ink)
                } else {
                    DrawingObject::solid_brush(ink)
                };
                if let Some(brush) = brush {
                    unsafe {
                        FillRect(dc, &mut area, brush.raw());
                    }
                }
                unsafe {
                    FrameRect(dc, &mut area, GetSysColorBrush(6));
                }
            }
        }
    }

    /// # Safety
    /// Only the registered dialog procedure may supply notification data.
    unsafe fn message(&mut self, window: DialogWindow<'_>, msg: u32, wp: u64, lp: i64) -> i64 {
        if !window.is_live() {
            return 0;
        }
        if msg == 5 {
            self.size(window);
            return 1;
        }
        if !matches!(msg, 272 | 123 | 78 | 273) {
            return 0;
        }
        let Some(list) = (unsafe { ReportList::attach(window, 10) }) else {
            return 0;
        };
        match msg {
            272 => {
                window.edit_limit(13, 255);
                if window.is_live() {
                    unsafe {
                        SendDlgItemMessageW(
                            window.handle,
                            13,
                            5377,
                            1,
                            wide_ptr!("Filter by name") as i64,
                        );
                    }
                }
                list.configure_grid(false);
                let follow = unsafe { PlanRef::from_raw(app().prefs.get()) }
                    .option(c"layersSelectedOnly", true);
                window.check(14, !follow);
                1
            }
            123 => {
                if [11, 13]
                    .into_iter()
                    .any(|id| unsafe { GetDlgItem(window.handle, id) } == wp as *mut c_void)
                {
                    return 0;
                }
                let point = tagPOINT {
                    x: lp as i16 as i32,
                    y: (lp >> 16) as i16 as i32,
                };
                unsafe {
                    self.popup(window, list, point);
                }
                1
            }
            78 => unsafe { self.notify(window, list, wp, lp) },
            273 => unsafe { self.command(window, list, wp) },
            _ => 0,
        }
    }

    unsafe fn key(&mut self, window: DialogWindow<'_>, msg: &tagMSG) -> PanelKey {
        let Some(list) = (unsafe { ReportList::attach(window, 10) }) else {
            return PanelKey::Forward;
        };
        let ctrl = GetKeyState(17) < 0;
        let shift = GetKeyState(16) < 0;
        let search = unsafe { GetDlgItem(window.handle, 13) } == msg.hwnd;
        let in_list = list.from_grid(msg.hwnd);
        match msg.wParam as i32 {
            27 => {
                let mut query = [0; 256];
                if search
                    && window
                        .read_child(13, &mut query)
                        .is_some_and(|s| !s.is_empty())
                {
                    window.child_text(13, wide_str!(""));
                    unsafe {
                        refresh_layer_panel(window.handle);
                    }
                } else if window.is_live() {
                    let active = workspace_active();
                    let target = if !active.is_null() {
                        active
                    } else if app().view.get() == PLAN_VIEW {
                        app().canvas.get()
                    } else {
                        app().gl.get()
                    };
                    unsafe {
                        SetFocus(target);
                    }
                }
            }
            116 => {
                self.sampling = None;
                unsafe {
                    refresh_layer_panel(window.handle);
                }
            }
            70 if ctrl => window.focus_edit(13, true),
            65 if ctrl && search => window.focus_edit(13, true),
            65 if ctrl && !self.layout && in_list => {
                list.mark_all(true);
                self.details(list, window);
            }
            13 if search => list.focus(),
            13 if in_list => {
                if self.layout {
                    let row = self.single(list);
                    if list.live() {
                        unsafe {
                            self.sheet_choice(row, None);
                        }
                    }
                } else if list.selected().is_some() {
                    unsafe {
                        self.find(list);
                    }
                }
            }
            32 if in_list && !self.layout => {
                let column = if ctrl {
                    LC_LOCK
                } else if shift {
                    LC_3D
                } else {
                    LC_PLAN
                };
                let row = self.data().at(list.selected().unwrap_or(-1));
                let keys = self.selection(list);
                if !row.is_null() && msg.lParam & (1 << 30) == 0 && list.live() && self.current() {
                    unsafe {
                        Self::toggle(
                            keys.view(),
                            column,
                            row.num(LAYER_FIELDS[column as usize].key) == 0.,
                        );
                    }
                }
            }
            83 if ctrl => return PanelKey::Forward,
            _ => return PanelKey::Dialog,
        }
        PanelKey::Handled
    }
}

struct ButtonTheme(Option<std::ptr::NonNull<c_void>>);

impl Drop for ButtonTheme {
    fn drop(&mut self) {
        if let Some(theme) = self.0.take() {
            // SAFETY: every successful OpenThemeData call transfers one handle.
            unsafe {
                CloseThemeData(theme.as_ptr());
            }
        }
    }
}

enum PanelKey {
    Handled,
    Dialog,
    Forward,
}

#[derive(Default)]
struct LayerSession {
    table: RefCell<LayerTable>,
    pending: Cell<bool>,
}

struct LayerHost {
    dialog: ModelessDialog,
    session: Rc<LayerSession>,
}

thread_local! {
    static PANELS:RefCell<Vec<Rc<LayerHost>>>=const{RefCell::new(Vec::new())};
}

impl LayerHost {
    fn lookup(h: *mut c_void) -> Option<Rc<Self>> {
        if !on_editor_thread() || h.is_null() {
            return None;
        }
        PANELS.with_borrow(|panels| {
            panels
                .iter()
                .find(|p| p.dialog.window().is_some_and(|w| w.handle == h))
                .cloned()
        })
    }

    fn retire(session: &Rc<LayerSession>) {
        let retired = PANELS.with_borrow_mut(|panels| {
            let i = panels
                .iter()
                .position(|p| Rc::ptr_eq(&p.session, session))?;
            Some(panels.swap_remove(i))
        });
        std::mem::drop(retired);
    }
}

impl LayerSession {
    /// # Safety
    /// This registered panel and the editor are live on the same thread.
    /// Callers may retire the registration while running a nested callback.
    unsafe fn update<T>(
        &self,
        window: DialogWindow<'_>,
        run: impl FnOnce(&mut LayerTable) -> T,
    ) -> Option<T> {
        let mut table = self.table.try_borrow_mut().ok()?;
        let answer = run(&mut table);
        // Nested refreshes are coalesced. A notification during list
        // replacement cannot borrow the table or free its active rows.
        for _ in 0..2 {
            if !window.is_live()
                || !self.pending.replace(false)
                || plan().is_null()
                || app().printing.get()
            {
                break;
            }
            unsafe { table.rebuild(window) };
        }
        Some(answer)
    }
}

/// # Safety
/// The drawing and catalog must be readable by the registered editor.
/// Stale handles and calls from other threads are ignored.
#[no_mangle]
pub unsafe extern "C" fn refresh_layer_panel(h: *mut c_void) {
    let Some(host) = LayerHost::lookup(h) else {
        return;
    };
    let Some(window) = host.dialog.window() else {
        return;
    };
    host.session.pending.set(true);
    unsafe {
        host.session.update(window, |_| ());
    }
}

/// # Safety
/// The owning editor supplies a live parent for the modeless layer panel.
#[no_mangle]
pub unsafe extern "C" fn create_layer_panel(parent: *mut c_void) -> *mut c_void {
    if parent.is_null() || !on_editor_thread() {
        return null_mut();
    }
    let session = Rc::new(LayerSession::default());
    let listener = Rc::clone(&session);
    let Some(dialog) = ModelessDialog::new(220, move |window, msg, wp, lp| {
        if msg == 130 {
            LayerHost::retire(&listener);
            return 0;
        }
        // SAFETY: registration 220 routes only its own window messages.
        unsafe { listener.update(window, |table| table.message(window, msg, wp, lp)) }.unwrap_or(0)
    }) else {
        return null_mut();
    };
    let host = Rc::new(LayerHost { dialog, session });
    if !unsafe { host.dialog.open(parent) } {
        return null_mut();
    }
    let Some(window) = host.dialog.window() else {
        return null_mut();
    };
    PANELS.with_borrow_mut(|panels| panels.push(Rc::clone(&host)));
    unsafe {
        SetWindowLongPtrW(window.handle, -12, 220);
    }
    if window.is_live() {
        unsafe {
            theme_apply(window.handle);
        }
    }
    host.dialog.window().map_or(null_mut(), |w| w.handle)
}

/// # Safety
/// The active layer panel and message belong to the editor thread.
/// Windows may change its local message during dialog navigation.
pub(crate) unsafe fn route_layer_key(h: *mut c_void, mut msg: tagMSG) -> bool {
    if msg.message != 256 || msg.hwnd.is_null() {
        return false;
    }
    let Some(host) = LayerHost::lookup(h) else {
        return false;
    };
    let Some(window) = host.dialog.window() else {
        return false;
    };
    if unsafe { IsChild(h, msg.hwnd) } == 0 {
        return false;
    }
    let action = unsafe { host.session.update(window, |table| table.key(window, &msg)) };
    match action {
        Some(PanelKey::Forward) | None => false,
        Some(PanelKey::Handled) => true,
        Some(PanelKey::Dialog) => {
            // The table borrow ends before an EN_CHANGE can reach it.
            if window.is_live()
                && unsafe { IsDialogMessageW(h, &raw mut msg) } == 0
                && window.is_live()
            {
                unsafe { TranslateMessage(&raw mut msg) };
                if window.is_live() {
                    unsafe { DispatchMessageW(&raw mut msg) };
                }
            }
            true
        }
    }
}

/// # Safety
/// Supply a readable native message from the editor's message loop.
#[no_mangle]
pub unsafe extern "C" fn layer_panel_key(h: *mut c_void, m: *mut tagMSG) -> bool {
    if m.is_null() || !on_editor_thread() {
        return false;
    }
    unsafe { route_layer_key(h, m.read_unaligned()) }
}

#[test]
fn layer_grid_rows_keep_custom_style_text_and_checked_indices() {
    let mut prefs = json::Owned::empty_object();
    toggle_column(prefs.edit(), LC_TEXT);
    assert!(!layer_column(prefs.view(), LC_TEXT));
    assert_eq!(
        prefs.view().field(c"layerColumns").at(0).as_text(),
        c"textStyle"
    );
    toggle_column(prefs.edit(), LC_TEXT);
    toggle_column(prefs.edit(), -1);
    toggle_column(prefs.edit(), i32::MAX);
    assert_eq!(prefs.view().field(c"layerColumns").count(), 0);
    let rows = {
        let plan =
            json::Owned::from_bytes(br#"{"userLayers":[{"name":"Deck","id":"a"}]}"#).unwrap();
        let stats =
            json::Owned::from_bytes(br#"{"user:a":{"selected":1,"total":4,"here":2}}"#).unwrap();
        let styles = json::Owned::from_bytes(
            br##"{"user:a":{"weight":1.5,"fill":"#11ffaf","hatch":true}}"##,
        )
        .unwrap();
        LayerRows {
            library: PlanRef::empty(),
            drawing: plan.view(),
            stats: stats.view(),
            styles: styles.view(),
            only_selected: true,
            only_used: true,
            query: &[],
        }
        .collect(LC_NAME, false)
    };
    let row = rows.view().at(0);
    let units = LengthFormat::of(PlanRef::empty());
    assert_eq!(row.id(), c"user:a");
    assert_eq!(row.text(c"fillColor"), c"#11ffaf");
    assert_eq!(
        layer_value(row, LC_FILL, units).as_c_str(),
        c"Pattern + solid"
    );
    assert_eq!(layer_value(row, LC_WEIGHT, units).as_c_str(), c"15");
    assert!(layer_value(row, -1, units).is_empty());
    assert!(layer_value(row, i32::MAX, units).is_empty());
}

#[test]
fn layer_picker_owns_names_preserves_prefixes_and_orders_sources() {
    let library = json::Owned::from_bytes(br#"{"layers":[{"id":"walls","name":"Walls","group":"Plan"},{"id":"overlay","name":"Overlay"}]}"#).unwrap();
    let drawing = json::Owned::from_bytes(br#"{"userLayers":[{"id":"red","name":"Red","visible":false}],"cadImports":[{"layerMap":{"a":"cad:Blue","b":"cad:Blue","c":"walls"}}]}"#).unwrap();
    let mut rows = json::Owned::from_bytes(br#"[{"id":"first"}]"#).unwrap();
    let mut plain = json::Owned::empty_array();
    append_layer_choices(rows.edit(), library.view(), drawing.view(), true);
    append_layer_choices(plain.edit(), library.view(), drawing.view(), false);
    std::mem::drop((library, drawing));
    let list = rows.view();
    assert_eq!(list.count(), 4);
    assert_eq!(list.at(0).id(), c"first");
    assert_eq!(list.at(1).text(c"label"), c"Plan  /  Walls");
    assert_eq!(list.at(2).id(), c"user:red");
    assert_eq!(list.at(2).text(c"label"), c"User Defined  /  Red");
    assert_eq!(list.at(2).text(c"hint"), c"Hidden in the active plan view");
    assert_eq!(list.at(3).text(c"label"), c"Imported CAD  /  Blue");
    assert_eq!(plain.view().at(2).text(c"label"), c"Blue");
    assert!(!plain.view().at(2).has(c"hint"));
    assert_eq!(layer_name(list.at(3), true, 0).as_c_str(), c"");
    assert_eq!(layer_name(list.at(3), true, 8).as_c_str(), c"user:ca");
}
