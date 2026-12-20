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

#[no_mangle]
pub unsafe extern "C" fn clear_locked_selection() {
    if count(get(plan(), c"layerLocks".as_ptr().cast_mut())) == 0 {
        return;
    }
    {
        let mut i: i32 = selection_count() - 1;
        while i >= 0 {
            {
                let o: *mut Json = selected_at(i);
                if item_locked(o) {
                    toggle_selection(o);
                }
            }
            i -= 1;
        }
    }
}

unsafe fn on_secondary_layer(o: *mut Json, key: *mut i8) -> bool {
    let group: *mut i8 = entity_group(plan(), o);
    let label: *mut i8 = symbol_label(group, o);
    if !label.is_null() && strcmp(key, object_layer(plan(), o, label)) == 0 {
        return true;
    }
    if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0 {
        if strcmp(key, object_layer(plan(), o, c"rooms".as_ptr().cast_mut())) == 0
            || strcmp(
                key,
                object_layer(plan(), o, c"room-dims".as_ptr().cast_mut()),
            ) == 0
        {
            return true;
        }
        if (is_platform(plan(), o) as i32) != 0
            && strcmp(key, object_layer(plan(), o, c"decks".as_ptr().cast_mut())) == 0
        {
            return true;
        }
    }
    if strcmp(group, c"cadImports".as_ptr().cast_mut()) == 0
        && (*object_layer(plan(), o, c"".as_ptr().cast_mut())) == 0
    {
        let map: *mut Json = get(o, c"layerMap".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(map) {
                if strcmp(str(at(map, i)), key) == 0 {
                    return true;
                }
                i += 1;
            }
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn set_layer_locked(key: *mut i8, on: bool) {
    if key.is_null() || (*key) == 0 {
        return;
    }
    let locks: *mut Json = get(plan(), c"layerLocks".as_ptr().cast_mut());
    if on {
        setbool(
            ensure(plan(), c"layerLocks".as_ptr().cast_mut(), OBJECT),
            key,
            true,
        );
        clear_locked_selection();
        {
            let mut i: i32 = selection_count() - 1;
            while i >= 0 {
                if on_secondary_layer(selected_at(i), key) {
                    toggle_selection(selected_at(i));
                }
                i -= 1;
            }
        }
    } else if !locks.is_null() {
        unset(locks, key);
        if count(locks) == 0 {
            unset(plan(), c"layerLocks".as_ptr().cast_mut());
        }
    }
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
/// Keep the drawing, catalog and key alive for lookup and the selected
/// tree alive for the caller. The result may point into either tree.
unsafe fn layer_entry(key: *mut i8) -> *mut Json {
    if key.is_null() {
        return null_mut();
    }
    unsafe {
        layer_definition(
            PlanRef::from_raw(scene_library().data),
            PlanRef::from_raw(plan()),
            CStr::from_ptr(key),
        )
    }
    .as_ptr()
    .cast_mut()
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

#[no_mangle]
pub unsafe extern "C" fn assign_layer(mut o: *mut Json, layer: *mut i8) {
    if (automatic_room(o) as i32) != 0
        && !layer.is_null()
        && (*layer as i32) != 0
        && !(strcmp(layer, default_layer(o)) == 0)
    {
        o = stored_room(room_index(o));
    }
    set_object_layer(
        plan(),
        o,
        if !layer.is_null() && !(strcmp(layer, default_layer(o)) == 0) {
            layer
        } else {
            null_mut::<i8>()
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn remove_layer(mut key: *mut i8) -> bool {
    if strncmp(key, c"user:".as_ptr().cast_mut(), 5usize) != 0 {
        return false;
    }
    let a: *mut Json = get(plan(), c"userLayers".as_ptr().cast_mut());
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if is(at(a, i), c"id".as_ptr().cast_mut(), key.offset(5isize)) {
                let owned: *mut i8 = _strdup(key);
                if owned.is_null() {
                    return false;
                }
                key = owned;
                let over: *mut Json = get(plan(), c"objectLayers".as_ptr().cast_mut());
                {
                    let mut j: i32 = count(over) - 1;
                    while j >= 0 {
                        if strcmp(str(at(over, j)), key) == 0 {
                            remove_at(over, j);
                        }
                        j -= 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < count(sets) {
                        unset(get(at(sets, j), c"overrides".as_ptr().cast_mut()), key);
                        j += 1;
                    }
                }
                unset(get(plan(), c"layers3d".as_ptr().cast_mut()), key);
                set_layer_locked(key, false);
                let imports: *mut Json = get(plan(), c"cadImports".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(imports) {
                        {
                            let item: *mut Json = at(imports, k);
                            let map: *mut Json = get(item, c"layerMap".as_ptr().cast_mut());
                            {
                                let mut j: i32 = count(map) - 1;
                                while j >= 0 {
                                    if strcmp(str(at(map, j)), key) == 0 {
                                        remove_at(map, j);
                                    }
                                    j -= 1;
                                }
                            }
                            if !map.is_null() && count(map) == 0 {
                                unset(item, c"layerMap".as_ptr().cast_mut());
                            }
                        }
                        k += 1;
                    }
                }
                let defs: *mut Json = get(plan(), c"cadBlockDefs".as_ptr().cast_mut());
                {
                    let mut g: i32 = -3i32;
                    while g < count(defs) {
                        {
                            let items: *mut Json = if g == (-3i32) {
                                get(plan(), c"cadShapes".as_ptr().cast_mut())
                            } else {
                                (if g == (-2i32) {
                                    get(plan(), c"cadBlocks".as_ptr().cast_mut())
                                } else {
                                    (if g == (-1i32) {
                                        get(plan(), c"annotations".as_ptr().cast_mut())
                                    } else {
                                        get(at(defs, g), c"shapes".as_ptr().cast_mut())
                                    })
                                })
                            };
                            {
                                let mut j: i32 = 0;
                                while j < count(items) {
                                    if is(at(items, j), c"layer".as_ptr().cast_mut(), key) {
                                        unset(at(items, j), c"layer".as_ptr().cast_mut());
                                    }
                                    j += 1;
                                }
                            }
                            if g >= 0 {
                                let notes: *mut Json =
                                    get(at(defs, g), c"texts".as_ptr().cast_mut());
                                {
                                    let mut j: i32 = 0;
                                    while j < count(notes) {
                                        if is(at(notes, j), c"layer".as_ptr().cast_mut(), key) {
                                            unset(at(notes, j), c"layer".as_ptr().cast_mut());
                                        }
                                        j += 1;
                                    }
                                }
                            }
                        }
                        g += 1;
                    }
                }
                let defaults: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
                if is(defaults, c"layer".as_ptr().cast_mut(), key) {
                    unset(defaults, c"layer".as_ptr().cast_mut());
                }
                if strcmp(key, app().picked_layer.as_ptr().cast::<i8>()) == 0 {
                    app().picked_layer.as_array_of_cells()[0].set(0 as i8);
                    if app().edit_mode.get() == LAYER_PAINT {
                        app().edit_mode.set(0);
                    }
                }
                remove_at(a, i);
                free(owned as *mut c_void);
                return true;
            }
            i += 1;
        }
    }
    return false;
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

unsafe fn valid_layer_name(entry: *mut Json) -> *mut i8 {
    let name: *mut i8 = trim_field(entry, c"name".as_ptr().cast_mut());
    return if (*name as i32) != 0 {
        name
    } else {
        c"New Layer".as_ptr().cast_mut()
    };
}

unsafe fn new_layer(paint: bool) {
    let values: *mut Json = node(OBJECT);
    setstr(
        values,
        c"name".as_ptr().cast_mut(),
        c"New Layer".as_ptr().cast_mut(),
    );
    let mut f: [Setting; 4] = [
        Setting {
            page: wide_ptr!("Layer"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"visible".as_ptr().cast_mut(),
            label: wide_ptr!("Show in plan"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"visible3d".as_ptr().cast_mut(),
            label: wide_ptr!("Show in 3D"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"assign".as_ptr().cast_mut(),
            label: wide_ptr!("Move selection to layer"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("New Layer"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: (if (paint as i32) != 0 || app().sel.get().is_null() {
            3
        } else {
            ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32)
        }),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        if count(get(plan(), c"userLayers".as_ptr().cast_mut())) >= 256 {
            notice(wide_ptr!("Each plan supports 256 custom layers."));
        } else {
            let entry: *mut Json =
                create(plan(), c"userLayers".as_ptr().cast_mut(), null_mut::<i8>());
            setstr(entry, c"name".as_ptr().cast_mut(), valid_layer_name(values));
            setbool(
                entry,
                c"visible".as_ptr().cast_mut(),
                option(values, c"visible".as_ptr().cast_mut(), true),
            );
            setbool(
                entry,
                c"visible3d".as_ptr().cast_mut(),
                option(values, c"visible3d".as_ptr().cast_mut(), true),
            );
            let mut key = fixed_text::<256>(&layer_name(PlanRef::from_raw(entry), true, 256));
            if !paint && (option(values, c"assign".as_ptr().cast_mut(), true) as i32) != 0 {
                {
                    let mut j: i32 = 0;
                    while j < selection_count() {
                        assign_layer(selected_at(j), &raw mut key as *mut i8);
                        j += 1;
                    }
                }
            }
            changed((entry != (null_mut::<c_void>() as *mut Json)));
            if (paint as i32) != 0 && !layer_entry(&raw mut key as *mut i8).is_null() {
                snprintf(
                    app().picked_layer.as_ptr().cast::<i8>(),
                    size_of::<[i8; 512]>(),
                    c"%s".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                );
                edit_mode(LAYER_PAINT);
            }
        }
    }
    drop(values);
}

#[no_mangle]
pub unsafe extern "C" fn layer_properties(source: *mut i8) {
    let mut key: [i8; 512] = [0; 512];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s".as_ptr().cast_mut(),
        source,
    );
    let values: *mut Json = node(OBJECT);
    let entry: *mut Json = (if strncmp(
        &raw mut key as *mut i8,
        c"user:".as_ptr().cast_mut(),
        5usize,
    ) == 0
    {
        layer_entry(&raw mut key as *mut i8)
    } else {
        null_mut::<Json>()
    });
    setbool(
        values,
        c"locked".as_ptr().cast_mut(),
        layer_locked(&raw mut key as *mut i8),
    );
    setstr(
        values,
        c"name".as_ptr().cast_mut(),
        layer_display_name(&raw mut key as *mut i8),
    );
    setbool(
        values,
        c"plan".as_ptr().cast_mut(),
        visible(plan(), &raw mut key as *mut i8, false),
    );
    setbool(
        values,
        c"3d".as_ptr().cast_mut(),
        visible(plan(), &raw mut key as *mut i8, true),
    );
    let mut f: [Setting; 5] = [
        Setting {
            page: wide_ptr!("Display"),
            path: c"plan".as_ptr().cast_mut(),
            label: wide_ptr!("Active plan view"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"3d".as_ptr().cast_mut(),
            label: wide_ptr!("3D views"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"locked".as_ptr().cast_mut(),
            label: wide_ptr!("Lock selection"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Layer name"),
            type_: if !entry.is_null() { LABEL } else { READ_FIELD },
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"delete".as_ptr().cast_mut(),
            label: wide_ptr!("Delete user layer"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Layer Properties"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: if !entry.is_null() { 5 } else { 4 },
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        if !entry.is_null() && (flag(values, c"delete".as_ptr().cast_mut()) as i32) != 0 {
            if native_prompt(
                app().main.get(),
                wide_ptr!("Delete this layer and move its items to their default layers?"),
                wide_ptr!("Delete Layer"),
                (4 | 32) as u32,
            ) == 6
            {
                remove_layer(&raw mut key as *mut i8);
                changed(true);
            }
        } else {
            if !entry.is_null() {
                setstr(entry, c"name".as_ptr().cast_mut(), valid_layer_name(values));
            }
            setbool(
                visibility(plan(), false),
                &raw mut key as *mut i8,
                flag(values, c"plan".as_ptr().cast_mut()),
            );
            setbool(
                visibility(plan(), true),
                &raw mut key as *mut i8,
                flag(values, c"3d".as_ptr().cast_mut()),
            );
            set_layer_locked(
                &raw mut key as *mut i8,
                flag(values, c"locked".as_ptr().cast_mut()),
            );
            changed(true);
        }
    }
    drop(values);
}

unsafe fn layer_props(mode: i32) {
    let rows: *mut Json = node(ARRAY);
    list_row(
        rows,
        c"New Layer...".as_ptr().cast_mut(),
        c"Create a layer for this plan.".as_ptr().cast_mut(),
    );
    if mode != MANAGE_LAYERS {
        setstr(
            list_row(
                rows,
                c"Use default layer".as_ptr().cast_mut(),
                c"Restore items to their usual layers.".as_ptr().cast_mut(),
            ),
            c"id".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        );
    }
    append_layer_choices(
        PlanEdit::from_raw(rows),
        PlanRef::from_raw(scene_library().data),
        PlanRef::from_raw(plan()),
        true,
    );
    let mut current: i32 = 0;
    let mut active: *mut i8 = if !app().sel.get().is_null() {
        object_layer(plan(), app().sel.get(), default_layer(app().sel.get()))
    } else {
        c"".as_ptr().cast_mut()
    };
    let mut first: [i8; 512] = [0; 512];
    if mode == LAYER_PAINT {
        let custom: *mut Json = at(get(plan(), c"userLayers".as_ptr().cast_mut()), 0);
        if !custom.is_null() {
            first = fixed_text(&layer_name(PlanRef::from_raw(custom), true, 512));
        }
        active = if (*(app().picked_layer.as_ptr().cast::<i8>()) as i32) != 0
            && !find_id(rows, app().picked_layer.as_ptr().cast::<i8>()).is_null()
        {
            (app().picked_layer.as_ptr().cast::<i8>())
        } else {
            (if !custom.is_null() {
                (&raw mut first as *mut i8)
            } else {
                c"cad".as_ptr().cast_mut()
            })
        };
    }
    {
        let mut k: i32 = 1;
        'cycle1: while k < count(rows) {
            if strcmp(id(at(rows, k)), active) == 0 {
                current = k;
                break 'cycle1;
            }
            k += 1;
        }
    }
    let choice: i32 =
        (if mode == LAYER_PAINT && (panel_visible(P_PROPERTIES) as i32) != 0 && current > 0 {
            current
        } else {
            ChoicePrompt::read(
                if mode == LAYER_PAINT {
                    wide_str!("Paint Layer")
                } else {
                    wide_str!("Layer Display Options")
                },
                PlanRef::from_raw(rows),
                current,
                if mode == ENTITY_LAYER {
                    wide_str!("Assign")
                } else {
                    wide_str!("Select")
                },
            )
            .show(null_mut::<c_void>())
        });
    if choice == 0 {
        new_layer(mode == LAYER_PAINT);
    } else if choice > 0 {
        let key: *mut i8 = id(at(rows, choice));
        if mode == LAYER_PAINT {
            snprintf(
                app().picked_layer.as_ptr().cast::<i8>(),
                size_of::<[i8; 512]>(),
                c"%s".as_ptr().cast_mut(),
                key,
            );
            edit_mode(LAYER_PAINT);
        } else if mode == ENTITY_LAYER {
            if !app().sel.get().is_null() {
                {
                    let mut i: i32 = 0;
                    while i < selection_count() {
                        assign_layer(selected_at(i), key);
                        i += 1;
                    }
                }
                changed(true);
            }
        } else {
            layer_properties(key);
        }
    }
    drop(rows);
}

unsafe fn layer_presets() {
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    list_row(
        rows,
        c"Copy the active layer set...".as_ptr().cast_mut(),
        c"Start a new saved plan view with the current visibility."
            .as_ptr()
            .cast_mut(),
    );
    list_row(
        rows,
        c"Rename the active layer set...".as_ptr().cast_mut(),
        c"Change its display name.".as_ptr().cast_mut(),
    );
    list_row(
        rows,
        c"Reset visibility".as_ptr().cast_mut(),
        c"Clear visibility choices for the active plan view."
            .as_ptr()
            .cast_mut(),
    );
    list_row(
        rows,
        c"Delete the active layer set...".as_ptr().cast_mut(),
        c"Keep at least one saved plan view.".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            list_row(
                rows,
                text(at(sets, i), c"name".as_ptr().cast_mut()),
                c"Switch to this saved plan view.".as_ptr().cast_mut(),
            );
            i += 1;
        }
    }
    let which: i32 = ChoicePrompt::read(
        wide_str!("Saved Plan Views"),
        PlanRef::from_raw(rows),
        0,
        wide_str!("Continue"),
    )
    .show(null_mut::<c_void>());
    drop(rows);
    layer_set_action(which, true);
}

unsafe fn change_set(which: i32, copy_name: bool, key: *mut i8) {
    let p: *mut Json = plan();
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    let mut active: *mut Json = find_id(sets, key);
    if which < 0 || active.is_null() || (which >= 4 && at(sets, which - 4).is_null()) {
        return;
    }
    if which < 2 {
        if which == 0 && count(sets) >= MAX_LAYER_SETS {
            notice(wide_ptr!(
                "This plan has reached the limit of 999 saved views."
            ));
            return;
        }
        let values: *mut Json = node(OBJECT);
        let mut copied: [i8; 512] = [0; 512];
        format_utf8!(
            ((&raw mut copied) as *mut i8),
            size_of::<[i8; 512]>(),
            c"%.490s Copy".as_ptr().cast_mut(),
            text(active, c"name".as_ptr().cast_mut())
        );
        setstr(
            values,
            c"name".as_ptr().cast_mut(),
            if which != 0 {
                text(active, c"name".as_ptr().cast_mut())
            } else {
                (if (copy_name as i32) != 0 {
                    (&raw mut copied as *mut i8)
                } else {
                    c"New Layer Set".as_ptr().cast_mut()
                })
            },
        );
        let mut fields: [Setting; 1] = [Setting {
            page: wide_ptr!("View"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..Default::default()
        }];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Saved Plan View"),
            target: values,
            fields: &raw mut fields as *mut Setting,
            count: 1,
            ..Default::default()
        };
        if (inspect_settings(&raw mut ui) as i32) != 0
            && (*text(values, c"name".as_ptr().cast_mut()) as i32) != 0
            && (which == 0
                || !is(
                    active,
                    c"name".as_ptr().cast_mut(),
                    text(values, c"name".as_ptr().cast_mut()),
                ))
        {
            if which == 0 {
                let fresh: *mut Json =
                    create(p, c"layerSets".as_ptr().cast_mut(), null_mut::<i8>());
                put(
                    fresh,
                    c"overrides".as_ptr().cast_mut(),
                    if !get(active, c"overrides".as_ptr().cast_mut()).is_null() {
                        copy(get(active, c"overrides".as_ptr().cast_mut()))
                    } else {
                        node(OBJECT)
                    },
                );
                setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(fresh));
                active = fresh;
            }
            setstr(
                active,
                c"name".as_ptr().cast_mut(),
                text(values, c"name".as_ptr().cast_mut()),
            );
            snprintf(
                app().action.as_ptr().cast::<i8>(),
                size_of::<[i8; 128]>(),
                c"%s".as_ptr().cast_mut(),
                if which != 0 {
                    c"Rename plan view".as_ptr().cast_mut()
                } else {
                    c"New plan view".as_ptr().cast_mut()
                },
            );
            changed(true);
        }
        drop(values);
    } else if which == 2 {
        put(active, c"overrides".as_ptr().cast_mut(), node(OBJECT));
        snprintf(
            app().action.as_ptr().cast::<i8>(),
            size_of::<[i8; 128]>(),
            c"Reset layer visibility".as_ptr().cast_mut(),
        );
        changed(true);
    } else if which == 3 {
        if count(sets) < 2 {
            notice(wide_ptr!("Keep at least one plan view."));
            return;
        }
        let mut name: [u16; 320] = [0; 320];
        let mut message: [u16; 512] = [0; 512];
        write_wide(&mut name, PlanRef::from_raw(active).text(c"name"));
        swprintf(
            &raw mut message as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Delete the saved plan view \"%ls\"?"),
            &raw mut name as *mut u16,
        );
        if native_prompt(
            app().main.get(),
            &raw mut message as *mut u16,
            wide_ptr!("Delete View"),
            ((4 | 256) | 32) as u32,
        ) != 6
        {
            return;
        }
        let current: bool = is(p, c"activeLayerSet".as_ptr().cast_mut(), id(active));
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(sets) {
                if at(sets, i) == active {
                    remove_at(sets, i);
                    break 'cycle1;
                }
                i += 1;
            }
        }
        if current {
            setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(at(sets, 0)));
            select_one(null_mut::<Json>());
        }
        snprintf(
            app().action.as_ptr().cast::<i8>(),
            size_of::<[i8; 128]>(),
            c"Delete plan view".as_ptr().cast_mut(),
        );
        changed(true);
    } else {
        setstr(
            p,
            c"activeLayerSet".as_ptr().cast_mut(),
            id(at(sets, which - 4)),
        );
        select_one(null_mut::<Json>());
        snprintf(
            app().action.as_ptr().cast::<i8>(),
            size_of::<[i8; 128]>(),
            c"Switch plan view".as_ptr().cast_mut(),
        );
        changed(true);
    }
}

unsafe fn layer_set_action(which: i32, copy_name: bool) {
    change_set(
        which,
        copy_name,
        text(plan(), c"activeLayerSet".as_ptr().cast_mut()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn edit_saved_plan_view(key: *mut i8, remove: bool) {
    change_set(if (remove as i32) != 0 { 3 } else { 1 }, false, key);
}

unsafe fn layer_of(group: *mut i8, o: *mut Json) -> *mut i8 {
    return object_layer(plan(), o, group_layer(group, o));
}

unsafe fn floor_of(group: *mut i8, o: *mut Json) -> *mut i8 {
    let level: *mut i8 = text(o, c"levelId".as_ptr().cast_mut());
    if (*level) != 0 {
        return level;
    }
    if (*text(o, c"wallId".as_ptr().cast_mut())) != 0 {
        return text(host(plan(), o), c"levelId".as_ptr().cast_mut());
    }
    if (*text(o, c"planeId".as_ptr().cast_mut())) != 0 {
        return text(
            find_id(
                get(plan(), c"roofPlanes".as_ptr().cast_mut()),
                text(o, c"planeId".as_ptr().cast_mut()),
            ),
            c"levelId".as_ptr().cast_mut(),
        );
    }
    if strcmp(group, c"wires".as_ptr().cast_mut()) == 0 {
        return text(
            find_id(
                get(plan(), c"objects".as_ptr().cast_mut()),
                text(o, c"from".as_ptr().cast_mut()),
            ),
            c"levelId".as_ptr().cast_mut(),
        );
    }
    if strcmp(group, c"paved".as_ptr().cast_mut()) == 0
        || strcmp(group, c"fences".as_ptr().cast_mut()) == 0
        || strcmp(group, c"terrainWalls".as_ptr().cast_mut()) == 0
        || strcmp(group, c"propertyLines".as_ptr().cast_mut()) == 0
        || strncmp(group, c"terrain.".as_ptr().cast_mut(), 8usize) == 0
    {
        return id(site_floor(plan()));
    }
    return level_id();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LayerHit {
    pub object: *mut Json,
    pub room: i32,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct LayerQuery {
    pub stats: *mut Json,
    pub keys: *mut Json,
    pub matches: *mut LayerHit,
    pub n: i32,
    pub best: i32,
}
unsafe fn wanted_layer(keys: *mut Json, key: *mut i8) -> bool {
    return !key.is_null() && !get(keys, key).is_null() && !layer_locked(key);
}

unsafe fn inventory_use(q: *mut LayerQuery, key: *mut i8, here0: bool, picked: bool) -> bool {
    if key.is_null() || (*key) == 0 {
        return false;
    }
    if !(*q).stats.is_null() {
        let stat: *mut Json = ensure((*q).stats, key, OBJECT);
        setnum(
            stat,
            c"total".as_ptr().cast_mut(),
            num(stat, c"total".as_ptr().cast_mut()) + 1.0f64,
        );
        if here0 {
            setnum(
                stat,
                c"here".as_ptr().cast_mut(),
                num(stat, c"here".as_ptr().cast_mut()) + 1.0f64,
            );
        }
        if picked {
            setnum(
                stat,
                c"selected".as_ptr().cast_mut(),
                num(stat, c"selected".as_ptr().cast_mut()) + 1.0f64,
            );
        }
    }
    return wanted_layer((*q).keys, key);
}

unsafe fn inventory_item(
    q: *mut LayerQuery,
    floor: i32,
    o: *mut Json,
    room: i32,
    keys: *mut *mut i8,
    size: i32,
    map: *mut Json,
) {
    let current: bool = floor == app().level.get();
    if (*q).stats.is_null() && !current && ((*q).best == app().level.get() || floor > (*q).best) {
        return;
    }
    let picked: bool = (current as i32) != 0
        && !(*q).stats.is_null()
        && (if room >= 0 {
            (room_selected(room) as i32)
        } else {
            (selected(o) as i32)
        }) != 0;
    let mut match_: bool = false;
    {
        let mut j: i32 = 0;
        'cycle1: while j < size {
            {
                let key: *mut i8 = *keys.offset(j as isize);
                if key.is_null() || (*key) == 0 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                while (k < j
                    && ((*keys.offset(k as isize)).is_null()
                        || !(strcmp(*keys.offset(k as isize), key) == 0)))
                {
                    k += 1;
                }
                if k == j {
                    {
                        let place = &raw mut match_;
                        *place = ((*place as i32)
                            | (inventory_use(q, key, current, picked) as i32))
                            != 0;
                        *place
                    };
                }
            }
            j += 1;
        }
    }
    if count(map) != 0 {
        let seen: *mut Json = node(OBJECT);
        {
            let mut j: i32 = 0;
            while j < count(map) {
                {
                    let dest: *mut i8 = str(at(map, j));
                    if (*dest as i32) != 0
                        && !(strcmp(dest, *keys.offset(0isize)) == 0)
                        && get(seen, dest).is_null()
                    {
                        {
                            let place = &raw mut match_;
                            *place = ((*place as i32)
                                | (inventory_use(q, dest, current, picked) as i32))
                                != 0;
                            *place
                        };
                        setbool(seen, dest, true);
                    }
                }
                j += 1;
            }
        }
        drop(seen);
    }
    if (!match_
        || floor < 0
        || (item_locked(o) as i32) != 0
        || (room >= 0 && (layer_locked(*keys.offset(0isize)) as i32) != 0))
    {
        return;
    }
    if floor != (*q).best {
        (*q).best = floor;
        (*q).n = 0;
    }
    if ((*q).n < ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1) {
        (*(*q).matches.offset({
            let old = (*q).n;
            (*q).n += 1;
            old
        } as isize)) = LayerHit {
            object: o,
            room: room,
        };
    } else {
        (*q).n = (((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 2);
    }
}

unsafe fn inventory_floor(level: *mut i8) -> i32 {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if is(at(levels, i), c"id".as_ptr().cast_mut(), level) {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

#[no_mangle]
pub unsafe extern "C" fn opening_label_layer(o: *mut Json) -> *mut i8 {
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) {
        return c"door-labels".as_ptr().cast_mut();
    }
    return if (is(
        definition(scene_library(), o),
        c"family".as_ptr().cast_mut(),
        c"niche".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"niche-labels".as_ptr().cast_mut()
    } else {
        c"window-labels".as_ptr().cast_mut()
    };
}

unsafe fn symbol_label(group: *mut i8, o: *mut Json) -> *mut i8 {
    if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
        let spec: *mut Json = definition(scene_library(), o);
        if (is(
            spec,
            c"family".as_ptr().cast_mut(),
            c"bay".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                spec,
                c"family".as_ptr().cast_mut(),
                c"bow".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                spec,
                c"family".as_ptr().cast_mut(),
                c"box".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            let details = resolved_opening(
                PlanRef::from_raw(plan()).settings(),
                PlanRef::from_raw(spec),
                PlanRef::from_raw(o),
            );
            if details.view().is(c"bayLabel", c"none") {
                return null_mut::<i8>();
            }
        }
        return opening_label_layer(o);
    }
    if strcmp(group, c"objects".as_ptr().cast_mut()) == 0 {
        if !cabinet_type(o).is_null() {
            return c"cabinet-labels".as_ptr().cast_mut();
        }
        if (flag(
            get(o, c"props".as_ptr().cast_mut()),
            c"label".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !get(definition(scene_library(), o), c"plant".as_ptr().cast_mut()).is_null()
        {
            return c"plant-labels".as_ptr().cast_mut();
        }
    }
    return null_mut::<i8>();
}

/* Automatic rooms have no persistent identity until an edit. Store the
floor and face index while searching, and resolve them after switching
floors, when the new room graph is available. */

unsafe fn inventory_rooms(q: *mut LayerQuery, index: i32, faces: *mut Faces) {
    let p: *mut Json = plan();
    let level: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    let mut living: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*faces).n {
            {
                let r: *mut Room = (*faces).room.offset(i as isize);
                let tag: *mut Json = (*r).tag;
                let mut keys: [*mut i8; 4] = {
                    let mut values = [null_mut::<i8>(); 4];
                    values[0] = object_layer(p, tag, c"rooms".as_ptr().cast_mut());
                    values
                };
                let mut n: i32 = 1;
                if is_platform(p, tag) {
                    keys[{
                        let old = n;
                        n += 1;
                        old
                    } as usize] = object_layer(p, tag, c"decks".as_ptr().cast_mut());
                }
                if (*r).area >= 288.0f64 {
                    let caption = caption_text(&*r, room_corners(&*r), true);
                    if caption.has_label() {
                        keys[{
                            let old = n;
                            n += 1;
                            old
                        } as usize] = object_layer(p, tag, c"room-labels".as_ptr().cast_mut());
                    }
                    if caption.has_dimensions() {
                        keys[{
                            let old = n;
                            n += 1;
                            old
                        } as usize] = object_layer(p, tag, c"room-dims".as_ptr().cast_mut());
                    }
                }
                inventory_item(
                    q,
                    index,
                    tag,
                    i,
                    &raw mut keys as *mut *mut i8,
                    n,
                    null_mut::<Json>(),
                );
                if !living && (living_room_area(faces, i, level) as i32) != 0 {
                    living = true;
                }
            }
            i += 1;
        }
    }
    let label: *mut Json = get(get(p, c"livingAreaLabels".as_ptr().cast_mut()), id(level));
    if (living as i32) != 0 && !label.is_null() && !flag(label, c"hidden".as_ptr().cast_mut()) {
        let mut key: *mut i8 = object_layer(p, label, c"living-area".as_ptr().cast_mut());
        inventory_item(q, index, label, -1i32, &raw mut key, 1, null_mut::<Json>());
    }
}

/// # Safety
/// Sample the current floor on the UI thread while its face cache is live.
pub(crate) unsafe fn floor_layer_stats() -> json::Owned {
    let mut stats = json::Owned::empty_object();
    let mut query = LayerQuery {
        stats: stats.as_mut_ptr(),
        ..Default::default()
    };
    unsafe {
        inventory_rooms(&mut query, app().level.get(), app().faces.as_ptr());
    }
    stats
}

/// # Safety
/// The editor thread lends a live floor and face cache. The caller owns the result.
#[no_mangle]
pub unsafe extern "C" fn floor_room_layers() -> *mut Json {
    unsafe { floor_layer_stats() }.into_raw()
}

unsafe fn inventory_plan(q: *mut LayerQuery, other_floors: *mut Json) {
    let p: *mut Json = plan();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut group: *mut i8 = null_mut::<i8>();
    {
        let mut k: i32 = 0;
        'cycle1: while ({
            let value = object_group_name(k);
            group = value;
            value
        } != (null_mut::<c_void>() as *mut i8))
        {
            {
                if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let items: *mut Json = property(p, group);
                {
                    let mut i: i32 = 0;
                    while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            let floor: i32 = inventory_floor(floor_of(group, o));
                            let mut keys: [*mut i8; 2] = {
                                let mut values = [null_mut::<i8>(); 2];
                                values[0] = layer_of(group, o);
                                values
                            };
                            let mut map: *mut Json = null_mut::<Json>();
                            let label: *mut i8 = symbol_label(group, o);
                            if !label.is_null() {
                                keys[1] = object_layer(p, o, label);
                            }
                            if strcmp(group, c"cadImports".as_ptr().cast_mut()) == 0
                                && (*object_layer(p, o, c"".as_ptr().cast_mut())) == 0
                            {
                                map = get(o, c"layerMap".as_ptr().cast_mut());
                            }
                            inventory_item(
                                q,
                                floor,
                                o,
                                -1i32,
                                &raw mut keys as *mut *mut i8,
                                ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32),
                                map,
                            );
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    let shadows: *mut Json = get(p, c"sunShadows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(shadows) {
            {
                let r: *mut Json = at(shadows, i);
                let sun: *mut Json = solar_source(r);
                if !sun.is_null() && count(r) != 0 {
                    let mut key: *mut i8 = object_layer(p, r, c"sun-angles".as_ptr().cast_mut());
                    inventory_item(
                        q,
                        inventory_floor(text(sun, c"levelId".as_ptr().cast_mut())),
                        r,
                        -1i32,
                        &raw mut key,
                        1,
                        null_mut::<Json>(),
                    );
                }
            }
            i += 1;
        }
    }
    let base: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if (flag(base, c"built".as_ptr().cast_mut()) as i32) != 0
        && ((is(
            base,
            c"type".as_ptr().cast_mut(),
            c"slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                base,
                c"type".as_ptr().cast_mut(),
                c"piers".as_ptr().cast_mut(),
            ) as i32)
                != 0)
        && count(get(p, c"walls".as_ptr().cast_mut())) != 0
    {
        let mut key: *mut i8 = object_layer(p, base, c"foundation".as_ptr().cast_mut());
        inventory_item(
            q,
            inventory_floor(id(foundation_level(p))),
            base,
            -1i32,
            &raw mut key,
            1,
            null_mut::<Json>(),
        );
    }
    let terrain: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if !terrain.is_null()
        && (*terrain).kind == OBJECT
        && (site_perimeter_bounds(p).valid as i32) != 0
    {
        let mut key: *mut i8 = object_layer(p, terrain, c"terrain".as_ptr().cast_mut());
        inventory_item(
            q,
            inventory_floor(id(site_floor(p))),
            terrain,
            -1i32,
            &raw mut key,
            1,
            null_mut::<Json>(),
        );
    }
    if (*q).stats.is_null()
        && count(get(p, c"objectLayers".as_ptr().cast_mut())) == 0
        && get((*q).keys, c"rooms".as_ptr().cast_mut()).is_null()
        && get((*q).keys, c"room-labels".as_ptr().cast_mut()).is_null()
        && get((*q).keys, c"room-dims".as_ptr().cast_mut()).is_null()
        && get((*q).keys, c"decks".as_ptr().cast_mut()).is_null()
        && get((*q).keys, c"living-area".as_ptr().cast_mut()).is_null()
    {
        return;
    }
    inventory_rooms(q, app().level.get(), app().faces.as_ptr());
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(levels) {
            {
                if i == app().level.get() {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                if (*q).stats.is_null() && ((*q).best == app().level.get() || i > (*q).best) {
                    break 'cycle4;
                }
                let cached: *mut Json = get(other_floors, id(at(levels, i)));
                if !(*q).stats.is_null() && !cached.is_null() {
                    {
                        let mut j: i32 = 0;
                        while j < count(cached) {
                            {
                                let s: *mut Json = at(cached, j);
                                let total: *mut Json = ensure((*q).stats, (*s).key, OBJECT);
                                setnum(
                                    total,
                                    c"total".as_ptr().cast_mut(),
                                    num(total, c"total".as_ptr().cast_mut())
                                        + num(s, c"total".as_ptr().cast_mut()),
                                );
                            }
                            j += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let mut f: Faces = detect(p, id(at(levels, i)));
                inventory_rooms(q, i, &raw mut f);
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
}

unsafe fn layer_counts(room_uses: *mut Json) -> *mut Json {
    let mut q: LayerQuery = LayerQuery {
        stats: node(OBJECT),
        ..Default::default()
    };
    inventory_plan(&raw mut q, room_uses);
    return q.stats;
}

#[no_mangle]
pub unsafe extern "C" fn layer_inventory() -> *mut Json {
    return layer_counts(null_mut::<Json>());
}

unsafe fn find_layers(keys: *mut Json) -> i32 {
    let capacity: i32 = (((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1);
    let matches: *mut LayerHit = (resize(
        null_mut::<c_void>(),
        (size_of::<LayerHit>() * (capacity as usize)),
    ) as *mut LayerHit);
    let mut q: LayerQuery = LayerQuery {
        keys: keys,
        matches: matches,
        best: count(get(plan(), c"levels".as_ptr().cast_mut())),
        ..Default::default()
    };
    inventory_plan(&raw mut q, null_mut::<Json>());
    if q.n == 0 || q.n > capacity {
        free(matches as *mut c_void);
        return if q.n != 0 { (-1i32) } else { 0 };
    }
    if app().view.get() != PLAN_VIEW || !workspace_active().is_null() {
        show_view(PLAN_VIEW);
    }
    if app().level.get() != q.best {
        change_floor(q.best);
    }
    set_tool(SELECT_TOOL);
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        'cycle1: while i < q.n {
            {
                let o: *mut Json = if (*matches.offset(i as isize)).room >= 0 {
                    room_reference((*matches.offset(i as isize)).room)
                } else {
                    (*matches.offset(i as isize)).object
                };
                if o.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if app().sel.get().is_null() {
                    select_one(o);
                } else {
                    app().add_secondary(o);
                }
            }
            i += 1;
        }
    }
    free(matches as *mut c_void);
    update_ui();
    redraw();
    return selection_count();
}

#[no_mangle]
pub unsafe extern "C" fn find_layer_objects(key: *mut i8) -> i32 {
    if key.is_null() || (*key) == 0 {
        return 0;
    }
    let keys: *mut Json = node(OBJECT);
    setbool(keys, key, true);
    let n: i32 = find_layers(keys);
    drop(keys);
    return n;
}

unsafe fn have_room() -> bool {
    {
        let mut i: i32 = 0;
        while i < app().faces.get().n {
            if room_selected(i) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn within_room(o: *mut Json) -> bool {
    let b: Bounds = item_bounds(o);
    if !b.valid {
        return false;
    }
    let q: V = mul(add(b.lo, b.hi), 0.5f64);
    return room_selected(room_at(app().faces.as_ptr(), q));
}

/* A wall carrying a locked window cannot be removed without removing the
window too. Protect the owner of a locked attachment along with it. */

#[no_mangle]
pub unsafe extern "C" fn protected_hosts() -> *mut Json {
    let keep: *mut Json = node(OBJECT);
    if count(get(plan(), c"layerLocks".as_ptr().cast_mut())) == 0 {
        return keep;
    }
    let shadows: *mut Json = get(plan(), c"sunShadows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(shadows) {
            if item_locked(at(shadows, i)) {
                setbool(keep, (*at(shadows, i)).key, true);
            }
            i += 1;
        }
    }
    let mut groups: [*mut i8; 6] = [
        c"openings".as_ptr().cast_mut(),
        c"wallRegions".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"wires".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            {
                let items: *mut Json = get(plan(), groups[k as usize]);
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            if !layer_locked(layer_of(groups[k as usize], o)) && !flag(keep, id(o))
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let mut ids: [*mut i8; 6] = [
                                text(o, c"wallId".as_ptr().cast_mut()),
                                text(o, c"planeId".as_ptr().cast_mut()),
                                text(o, c"from".as_ptr().cast_mut()),
                                text(o, c"to".as_ptr().cast_mut()),
                                text(
                                    get(o, c"host".as_ptr().cast_mut()),
                                    c"id".as_ptr().cast_mut(),
                                ),
                                text(
                                    get(o, c"elecWall".as_ptr().cast_mut()),
                                    c"wall".as_ptr().cast_mut(),
                                ),
                            ];
                            {
                                let mut j: i32 = 0;
                                while (j
                                    < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32))
                                {
                                    if (*ids[j as usize]) != 0 {
                                        setbool(keep, ids[j as usize], true);
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    return keep;
}

unsafe fn deletable(group: *mut i8, o: *mut Json, scope: i32, keep: *mut Json) -> *mut i8 {
    if o.is_null()
        || strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0
        || (flag(keep, id(o)) as i32) != 0
    {
        return null_mut::<i8>();
    }
    if scope != SCOPE_PLAN && !(strcmp(floor_of(group, o), level_id()) == 0) {
        return null_mut::<i8>();
    }
    let key: *mut i8 = layer_of(group, o);
    if (*key) == 0 || (layer_locked(key) as i32) != 0 || (scope == SCOPE_ROOMS && !within_room(o)) {
        return null_mut::<i8>();
    }
    return key;
}

#[no_mangle]
pub unsafe extern "C" fn delete_categories(scope: i32) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let keep: *mut Json = protected_hosts();
    let mut group: *mut i8 = null_mut::<i8>();
    {
        let mut k: i32 = 0;
        while ({
            let value = object_group_name(k);
            group = value;
            value
        } != (null_mut::<c_void>() as *mut i8))
        {
            {
                let items: *mut Json = property(plan(), group);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(items) {
                        {
                            let key: *mut i8 = deletable(group, at(items, i), scope, keep);
                            if key.is_null() {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut row: *mut Json = find_id(rows, key);
                            if row.is_null() {
                                let entry: *mut Json = layer_entry(key);
                                row = push(rows, node(OBJECT));
                                setstr(row, c"id".as_ptr().cast_mut(), key);
                                setstr(
                                    row,
                                    c"group".as_ptr().cast_mut(),
                                    if strncmp(key, c"user:".as_ptr().cast_mut(), 5usize) == 0 {
                                        c"User Defined".as_ptr().cast_mut()
                                    } else {
                                        (if (*text(entry, c"group".as_ptr().cast_mut()) as i32) != 0
                                        {
                                            text(entry, c"group".as_ptr().cast_mut())
                                        } else {
                                            c"Other".as_ptr().cast_mut()
                                        })
                                    },
                                );
                                setstr(
                                    row,
                                    c"name".as_ptr().cast_mut(),
                                    if (*text(entry, c"name".as_ptr().cast_mut()) as i32) != 0 {
                                        text(entry, c"name".as_ptr().cast_mut())
                                    } else {
                                        key
                                    },
                                );
                            }
                            setnum(
                                row,
                                c"total".as_ptr().cast_mut(),
                                num(row, c"total".as_ptr().cast_mut()) + 1.0f64,
                            );
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    if count(rows) > 1 {
        PlanEdit::from_raw(rows).sort_rows(|x, y| {
            compare_names(x.text(c"group"), y.text(c"group"))
                .then_with(|| compare_names(x.text(c"name"), y.text(c"name")))
        });
    }
    drop(keep);
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn delete_categories_apply(scope: i32, keys: *mut Json) -> i32 {
    if scope < SCOPE_ROOMS || scope > SCOPE_PLAN || count(keys) == 0 {
        return 0;
    }
    let keep: *mut Json = protected_hosts();
    let mut total: i32 = 0;
    let mut n: i32 = 0;
    while !object_group_name(n).is_null() {
        n += 1;
    }
    while {
        let old = n;
        n -= 1;
        old
    } > 0
    {
        let group: *mut i8 = object_group_name(n);
        let items: *mut Json = property(plan(), group);
        {
            let mut i: i32 = count(items) - 1;
            'cycle3: while i >= 0 {
                {
                    let o: *mut Json = at(items, i);
                    let key: *mut i8 = deletable(group, o, scope, keep);
                    if key.is_null() || !flag(keys, key) {
                        {
                            i -= 1;
                            continue 'cycle3;
                        }
                    }
                    if selected(o) {
                        toggle_selection(o);
                    }
                    erase_group_item(group, o);
                    total += 1;
                }
                i -= 1;
            }
        }
    }
    {
        let mut i: i32 = selection_count() - 1;
        while i >= 0 {
            {
                let o: *mut Json = selected_at(i);
                if (*entity_group(plan(), o)) == 0 {
                    toggle_selection(o);
                }
            }
            i -= 1;
        }
    }
    drop(keep);
    return total;
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct DeleteDialog {
    pub scope: i32,
    pub rows: *mut Json,
    pub keys: *mut Json,
    pub updating: bool,
    pub layout: DialogFrame,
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
unsafe fn delete_columns(h: *mut c_void, d: *mut DeleteDialog) {
    let mut r: tagRECT = tagRECT::default();
    let list: *mut c_void = GetDlgItem(h, 15);
    GetClientRect(list, &raw mut r);
    let col: i32 = fmax(60.0f64, ((*d).layout.size.cx / 5) as f64) as i32;
    (SendMessageW(
        list,
        (4096 + 30) as u32,
        0u64,
        (((((((((fmax(100.0f64, (r.right - col - 3) as f64) as i32) as u64) & 65535u64) as u16)
            as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
    (SendMessageW(
        list,
        (4096 + 30) as u32,
        1u64,
        ((((((((col as u64) & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
}

unsafe fn delete_totals(h: *mut c_void, d: *mut DeleteDialog) {
    (*d).updating = true;
    let list: *mut c_void = GetDlgItem(h, 15);
    let mut n: i32 = 0;
    let mut checked: i32 = 0;
    let mut all: i32 = 0;
    let mut group: i32 = -1i32;
    {
        let mut i: i32 = count((*d).rows) - 1;
        while i >= 0 {
            {
                let r: *mut Json = at((*d).rows, i);
                let selected0: bool = flag((*d).keys, id(r));
                if selected0 {
                    n += num(r, c"total".as_ptr().cast_mut()) as i32;
                    checked += 1;
                }
                all += 1;
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state =
                        (((if (selected0 as i32) != 0 { 2 } else { 1 }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        (num(r, c"index".as_ptr().cast_mut()) as i32) as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                group = num(r, c"header".as_ptr().cast_mut()) as i32;
                if i == 0
                    || num(at((*d).rows, i - 1), c"header".as_ptr().cast_mut()) != (group as f64)
                {
                    let mut title: [u16; 256] = [0; 256];
                    let mut label: [u16; 320] = [0; 320];
                    write_wide(&mut title, PlanRef::from_raw(r).text(c"group"));
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 320]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls  (%d/%d)"),
                        &raw mut title as *mut u16,
                        checked,
                        all,
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.iSubItem = 0;
                        _macro_lvi.pszText = &raw mut label as *mut u16;
                        SendMessageW(
                            list,
                            (4096 + 116) as u32,
                            group as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.stateMask = 61440u32;
                        _macro_lvi.state = (((if checked == all { 2 } else { 1 }) << 12) as u32);
                        SendMessageW(
                            list,
                            (4096 + 43) as u32,
                            group as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    all = {
                        let value = 0;
                        checked = value;
                        value
                    };
                }
            }
            i -= 1;
        }
    }
    let mut text0: [u16; 220] = [0; 220];
    if n != 0 {
        swprintf(
            &raw mut text0 as *mut u16,
            (((size_of::<[u16; 220]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d object%ls will be deleted. Use Edit > Undo to restore them."),
            n,
            if n == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
    } else {
        wcscpy(
            &raw mut text0 as *mut u16,
            if count((*d).rows) != 0 {
                wide_ptr!("Check the categories of objects to delete. Locked layers are excluded.")
            } else {
                wide_ptr!("There are no objects to delete in this scope.")
            },
        );
    }
    SetDlgItemTextW(h, 16, &raw mut text0 as *mut u16);
    EnableWindow(GetDlgItem(h, 1), (n > 0) as i32);
    (*d).updating = false;
}

unsafe fn delete_fill(h: *mut c_void, d: *mut DeleteDialog) {
    (*d).updating = true;
    drop((*d).rows);
    (*d).rows = delete_categories((*d).scope);
    {
        let mut i: i32 = count((*d).keys) - 1;
        while i >= 0 {
            if find_id((*d).rows, (*at((*d).keys, i)).key).is_null() {
                remove_at((*d).keys, i);
            }
            i -= 1;
        }
    }
    let list: *mut c_void = GetDlgItem(h, 15);
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let mut last: *mut i8 = null_mut::<i8>();
    let mut group: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < count((*d).rows) {
            {
                let row: *mut Json = at((*d).rows, i);
                let mut label: [u16; 350] = [0; 350];
                let mut name: [u16; 325] = [0; 325];
                let mut qty: [u16; 32] = [0; 32];
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: (1 | 4) as u32,
                    pszText: &raw mut label as *mut u16,
                    ..Default::default()
                };
                if last.is_null() || !(strcmp(last, text(row, c"group".as_ptr().cast_mut())) == 0) {
                    last = text(row, c"group".as_ptr().cast_mut());
                    wide_source(&mut label, last);
                    item.iItem = SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32;
                    item.lParam = -1i32 as i64;
                    group =
                        SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                }
                write_wide(&mut name, PlanRef::from_raw(row).text(c"name"));
                swprintf(
                    &raw mut label as *mut u16,
                    (((size_of::<[u16; 350]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("      %ls"),
                    &raw mut name as *mut u16,
                );
                item.iItem = SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32;
                item.lParam = i as i64;
                let n: i32 =
                    SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                swprintf(
                    &raw mut qty as *mut u16,
                    (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    num(row, c"total".as_ptr().cast_mut()) as i32,
                );
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut qty as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        n as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                setnum(row, c"index".as_ptr().cast_mut(), n as f64);
                setnum(row, c"header".as_ptr().cast_mut(), group as f64);
            }
            i += 1;
        }
    }
    delete_totals(h, d);
    delete_columns(h, d);
    SendMessageW(list, 11u32, 1u64, 0i64);
    RedrawWindow(
        list,
        null_mut::<tagRECT>(),
        null_mut::<c_void>(),
        ((1 | 128) | 4) as u32,
    );
}

unsafe extern "C" fn delete_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut DeleteDialog = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut DeleteDialog);
    if msg == 272u32 {
        d = lp as *mut DeleteDialog;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).scope = if (have_room() as i32) != 0 {
            SCOPE_ROOMS
        } else {
            SCOPE_FLOOR
        };
        EnableWindow(GetDlgItem(h, 10), ((*d).scope == SCOPE_ROOMS) as i32);
        CheckRadioButton(h, 10, 12, 10 + (*d).scope);
        let list: *mut c_void = GetDlgItem(h, 15);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 4) | 65536) | 16384) as i64,
        ) as u32);
        let mut c: tagLVCOLUMNW = tagLVCOLUMNW {
            mask: ((4 | 2) | 1) as u32,
            cx: 200,
            pszText: wide_ptr!("Category"),
            ..Default::default()
        };
        (SendMessageW(list, (4096 + 97) as u32, 0u64, &raw mut c as i64) as i32);
        c.pszText = wide_ptr!("Objects");
        c.fmt = 1;
        (SendMessageW(list, (4096 + 97) as u32, 1u64, &raw mut c as i64) as i32);
        (*d).layout = dialog_layout(h, &delete_controls);
        delete_fill(h, d);
        return 1i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if resize_dialog(h, (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            delete_columns(h, d);
        }
        return 1i64;
    }
    if (*d).updating {
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom == 15u64 && (*n).code == (-101i32 as u32) {
            let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            if (*lv).iItem < 0 || (((*lv).uOldState ^ (*lv).uNewState) & 61440u32) == 0 {
                return 0i64;
            }
            let on: bool = ((SendMessageW(
                (*n).hwndFrom,
                (4096 + 44) as u32,
                (*lv).iItem as u64,
                61440i64,
            ) as u32)
                >> 12)
                - 1u32
                != 0u32;
            {
                let mut i: i32 = 0;
                while i < count((*d).rows) {
                    {
                        let r: *mut Json = at((*d).rows, i);
                        if num(r, c"index".as_ptr().cast_mut()) == ((*lv).iItem as f64)
                            || num(r, c"header".as_ptr().cast_mut()) == ((*lv).iItem as f64)
                        {
                            setbool((*d).keys, id(r), on);
                        }
                    }
                    i += 1;
                }
            }
            delete_totals(h, d);
            return 1i64;
        }
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        if cmd != 1 || IsWindowEnabled(GetDlgItem(h, 1)) != 0 {
            EndDialog(h, cmd as i64);
        }
        return 1i64;
    }
    if (cmd >= 10 && cmd <= 12 && ((((wp >> 16) & 65535u64) as u16) as i32) == 0) {
        (*d).scope = cmd - 10;
        delete_fill(h, d);
        return 1i64;
    }
    if cmd == 13 || cmd == 14 {
        {
            let mut i: i32 = 0;
            while i < count((*d).rows) {
                setbool((*d).keys, id(at((*d).rows, i)), cmd == 13);
                i += 1;
            }
        }
        delete_totals(h, d);
        return 1i64;
    }
    return 0i64;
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
                let mut d: DeleteDialog = DeleteDialog {
                    keys: node(OBJECT),
                    ..Default::default()
                };
                if native_dialog(
                    app().instance.get(),
                    (212u16 as u64) as *mut u16,
                    app().main.get(),
                    delete_dialog,
                    &raw mut d as i64,
                ) == 1i64
                {
                    cancel_drag();
                    if delete_categories_apply(d.scope, d.keys) > 0 {
                        changed(true);
                    }
                }
                drop(d.keys);
                drop(d.rows);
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
        let sampling = self.sampling.as_mut()?;
        let stats =
            unsafe { json::Owned::take_root(layer_counts(sampling.room_uses.as_mut_ptr())) }?;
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
            place(11, 4, y, w - row - 3, row * 10);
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
        let mut wanted = self.selection(list);
        if !self.current() || !list.live() {
            return;
        }
        let keys = wanted.view();
        let off = keys.count() == 1
            && keys.at(0).key().is_some_and(|key| {
                !layer_visible(unsafe { PlanRef::from_raw(plan()) }, key, false)
            });
        let n = unsafe { find_layers(wanted.as_mut_ptr()) };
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
                    set_layer_locked(key.as_ptr().cast_mut(), on);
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
            let active = drawing
                .field(c"layerSets")
                .id_index(drawing.text(c"activeLayerSet"));
            let edit = unsafe { PlanEdit::from_raw(plan()) };
            if three {
                edit.into_field(c"layers3d").set_flag(key, on);
            } else if column == LC_PLAN {
                if let Some(index) = active {
                    edit.into_field(c"layerSets")
                        .into_at(index)
                        .into_field(c"overrides")
                        .set_flag(key, on);
                }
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
                        layer_properties(key.as_ptr().cast_mut());
                    }
                }
            }
            9 => {
                if let Some(key) = single_key.filter(|_| selection_count() != 0) {
                    for index in 0..selection_count() {
                        unsafe {
                            assign_layer(selected_at(index), key.as_ptr().cast_mut());
                        }
                    }
                    unsafe {
                        changed(true);
                    }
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
                layer_properties(row.id().as_ptr().cast_mut());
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
                    layer_set_action(i + 4, false);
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
                    layer_set_action(
                        match cmd {
                            16 | 17 => 0,
                            18 => 1,
                            _ => 3,
                        },
                        cmd == 17,
                    );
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
/// Supply a writable live Windows message on the editor thread. Windows
/// may process and modify it during dialog keyboard navigation.
#[no_mangle]
pub unsafe extern "C" fn layer_panel_key(h: *mut c_void, m: *mut tagMSG) -> bool {
    let Some(host) = LayerHost::lookup(h) else {
        return false;
    };
    let Some(window) = host.dialog.window() else {
        return false;
    };
    let Some(msg) = (unsafe { m.as_ref() }) else {
        return false;
    };
    if msg.message != 256 || unsafe { IsChild(h, msg.hwnd) } == 0 {
        return false;
    }
    let action = unsafe { host.session.update(window, |table| table.key(window, msg)) };
    match action {
        Some(PanelKey::Forward) | None => false,
        Some(PanelKey::Handled) => true,
        Some(PanelKey::Dialog) => {
            // Release the table borrow before dispatching a key. Editing
            // the filter emits synchronous EN_CHANGE notifications.
            if window.is_live() && unsafe { IsDialogMessageW(h, m) } == 0 && window.is_live() {
                unsafe {
                    TranslateMessage(m);
                    DispatchMessageW(m);
                }
            }
            true
        }
    }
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
