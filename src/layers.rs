use crate::*;
#[no_mangle]
pub unsafe extern "C" fn group_layer(mut group: *mut i8, o: *mut Json) -> *mut i8 {
    if strcmp(group, c"cadImports".as_ptr().cast_mut()) == 0 {
        return c"cad-import".as_ptr().cast_mut();
    }
    if strcmp(group, c"framingLines".as_ptr().cast_mut()) == 0 {
        return framing_line_layer(o);
    }
    if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) {
            return c"foundation".as_ptr().cast_mut();
        }
        if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) {
            return c"decks".as_ptr().cast_mut();
        }
    }
    if !get(o, c"section".as_ptr().cast_mut()).is_null()
        && !get(o, c"position".as_ptr().cast_mut()).is_null()
    {
        return c"section-markers".as_ptr().cast_mut();
    }
    if !get(o, c"dxfLayer".as_ptr().cast_mut()).is_null()
        && (*text(o, c"layer".as_ptr().cast_mut())) == 0
    {
        return c"cad-import".as_ptr().cast_mut();
    }
    if !o.is_null() && strcmp(group, c"dimensions".as_ptr().cast_mut()) == 0 {
        return dim_layer(plan(), o);
    }
    if !o.is_null() && strcmp(group, c"annotations".as_ptr().cast_mut()) == 0 {
        return note_layer(o);
    }
    if strncmp(group, c"terrain.".as_ptr().cast_mut(), 8usize) == 0 {
        {
            let place = &raw mut group;
            *place = (*place).offset(8isize);
            *place
        };
    }
    if strcmp(group, c"objects".as_ptr().cast_mut()) == 0 {
        let layer: *mut i8 = text(definition(app.lib, o), c"layer".as_ptr().cast_mut());
        return if (*layer as i32) != 0 {
            layer
        } else {
            c"objects".as_ptr().cast_mut()
        };
    }
    if strcmp(group, c"openings".as_ptr().cast_mut()) == 0 {
        return if (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"windows".as_ptr().cast_mut()
        } else {
            c"doors".as_ptr().cast_mut()
        };
    }
    if strcmp(group, c"mepRuns".as_ptr().cast_mut()) == 0 {
        return if !strstr(
            text(o, c"kind".as_ptr().cast_mut()),
            c"duct".as_ptr().cast_mut(),
        )
        .is_null()
        {
            c"hvac".as_ptr().cast_mut()
        } else {
            c"plumbing".as_ptr().cast_mut()
        };
    }
    if strcmp(group, c"annotations".as_ptr().cast_mut()) == 0
        || strcmp(group, c"cadShapes".as_ptr().cast_mut()) == 0
        || strcmp(group, c"dimensions".as_ptr().cast_mut()) == 0
        || strcmp(group, c"cadBlocks".as_ptr().cast_mut()) == 0
    {
        if (*text(o, c"layer".as_ptr().cast_mut())) != 0 {
            return text(o, c"layer".as_ptr().cast_mut());
        }
        return if strcmp(group, c"annotations".as_ptr().cast_mut()) == 0 {
            c"text".as_ptr().cast_mut()
        } else {
            (if strcmp(group, c"dimensions".as_ptr().cast_mut()) == 0 {
                c"dimensions".as_ptr().cast_mut()
            } else {
                (if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                    c"cad-construction".as_ptr().cast_mut()
                } else {
                    c"cad".as_ptr().cast_mut()
                })
            })
        };
    }
    static mut layers: [[*mut i8; 2]; 29] = unsafe {
        [
            [
                c"roomTags".as_ptr().cast_mut(),
                c"room-labels".as_ptr().cast_mut(),
            ],
            [
                c"livingAreaLabels".as_ptr().cast_mut(),
                c"living-area".as_ptr().cast_mut(),
            ],
            [
                c"planSchedules".as_ptr().cast_mut(),
                c"schedules".as_ptr().cast_mut(),
            ],
            [
                c"countertops".as_ptr().cast_mut(),
                c"cabinets".as_ptr().cast_mut(),
            ],
            [
                c"backsplashes".as_ptr().cast_mut(),
                c"cabinets".as_ptr().cast_mut(),
            ],
            [
                c"roofPlanes".as_ptr().cast_mut(),
                c"roof".as_ptr().cast_mut(),
            ],
            [c"dormers".as_ptr().cast_mut(), c"roof".as_ptr().cast_mut()],
            [
                c"skylights".as_ptr().cast_mut(),
                c"roof".as_ptr().cast_mut(),
            ],
            [
                c"gableLines".as_ptr().cast_mut(),
                c"roof-gable-lines".as_ptr().cast_mut(),
            ],
            [c"paved".as_ptr().cast_mut(), c"site".as_ptr().cast_mut()],
            [c"fences".as_ptr().cast_mut(), c"site".as_ptr().cast_mut()],
            [
                c"propertyLines".as_ptr().cast_mut(),
                c"site".as_ptr().cast_mut(),
            ],
            [
                c"terrainWalls".as_ptr().cast_mut(),
                c"site".as_ptr().cast_mut(),
            ],
            [
                c"terrain".as_ptr().cast_mut(),
                c"terrain".as_ptr().cast_mut(),
            ],
            [
                c"points".as_ptr().cast_mut(),
                c"terrain".as_ptr().cast_mut(),
            ],
            [c"lines".as_ptr().cast_mut(), c"terrain".as_ptr().cast_mut()],
            [
                c"breaks".as_ptr().cast_mut(),
                c"terrain".as_ptr().cast_mut(),
            ],
            [
                c"modifiers".as_ptr().cast_mut(),
                c"terrain".as_ptr().cast_mut(),
            ],
            [
                c"wires".as_ptr().cast_mut(),
                c"electrical-wiring".as_ptr().cast_mut(),
            ],
            [
                c"walkPaths".as_ptr().cast_mut(),
                c"walk-paths".as_ptr().cast_mut(),
            ],
            [
                c"sunAngles".as_ptr().cast_mut(),
                c"sun-angles".as_ptr().cast_mut(),
            ],
            [
                c"sunShadows".as_ptr().cast_mut(),
                c"sun-angles".as_ptr().cast_mut(),
            ],
            [
                c"framingMembers".as_ptr().cast_mut(),
                c"framing".as_ptr().cast_mut(),
            ],
            [
                c"wallRegions".as_ptr().cast_mut(),
                c"wall-regions".as_ptr().cast_mut(),
            ],
            [
                c"moldingPolylines".as_ptr().cast_mut(),
                c"moldings".as_ptr().cast_mut(),
            ],
            [
                c"cornerTrims".as_ptr().cast_mut(),
                c"corner-trim".as_ptr().cast_mut(),
            ],
            [
                c"ceilingPlanes".as_ptr().cast_mut(),
                c"ceiling-planes".as_ptr().cast_mut(),
            ],
            [
                c"piers".as_ptr().cast_mut(),
                c"footings".as_ptr().cast_mut(),
            ],
            [c"slabs".as_ptr().cast_mut(), c"slabs".as_ptr().cast_mut()],
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 29]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if strcmp(
                group,
                *((&raw mut layers as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize),
            ) == 0
            {
                return *((&raw mut layers as *mut [*mut i8; 2]).offset(i as isize)
                    as *mut *mut i8)
                    .offset(1isize);
            }
            i += 1;
        }
    }
    return group;
}

#[no_mangle]
pub unsafe extern "C" fn default_layer(o: *mut Json) -> *mut i8 {
    if !o.is_null() && o == app.preview_member {
        return c"framing".as_ptr().cast_mut();
    }
    return group_layer(entity_group(plan(), o), o);
}

#[no_mangle]
pub unsafe extern "C" fn layer_locked(key: *mut i8) -> bool {
    return !key.is_null()
        && (*key as i32) != 0
        && (flag(get(plan(), c"layerLocks".as_ptr().cast_mut()), key) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn item_locked(o: *mut Json) -> bool {
    if o.is_null() || count(get(plan(), c"layerLocks".as_ptr().cast_mut())) == 0 {
        return false;
    }
    return layer_locked(object_layer(plan(), o, default_layer(o)));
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

unsafe fn layer_entry(key: *mut i8) -> *mut Json {
    return if strncmp(key, c"user:".as_ptr().cast_mut(), 5usize) == 0 {
        find_id(
            get(plan(), c"userLayers".as_ptr().cast_mut()),
            key.offset(5isize),
        )
    } else {
        find_id(get(app.lib.data, c"layers".as_ptr().cast_mut()), key)
    };
}

#[no_mangle]
pub unsafe extern "C" fn layer_display_name(key: *mut i8) -> *mut i8 {
    let name: *mut i8 = if strncmp(key, c"cad:".as_ptr().cast_mut(), 4usize) == 0 {
        key.offset(4isize)
    } else {
        text(layer_entry(key), c"name".as_ptr().cast_mut())
    };
    return if (*name as i32) != 0 { name } else { key };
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
                if strcmp(key, &raw mut app.picked_layer as *mut i8) == 0 {
                    (*(&raw mut app.picked_layer as *mut i8).offset(0isize)) = 0 as i8;
                    if app.edit_mode == LAYER_PAINT {
                        app.edit_mode = 0;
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

unsafe fn layer_name(key: *mut i8, len: usize, item: *mut Json, custom: bool) {
    snprintf(
        key,
        len,
        c"%s%s".as_ptr().cast_mut(),
        if (custom as i32) != 0 {
            c"user:".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        id(item),
    );
}

#[no_mangle]
pub unsafe extern "C" fn layer_choices(items: *mut Json, grouped: bool) {
    let created: *mut Json = import_layers(plan());
    let mut groups: [*mut Json; 3] = [
        get(app.lib.data, c"layers".as_ptr().cast_mut()),
        get(plan(), c"userLayers".as_ptr().cast_mut()),
        created,
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32)) {
            {
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < count(
                        *(&raw mut groups as *mut *mut Json).offset(k as isize),
                    )) {
                        {
                            let o: *mut Json =
                                at(*(&raw mut groups as *mut *mut Json).offset(k as isize), j);
                            if (is(o, c"id".as_ptr().cast_mut(), c"overlay".as_ptr().cast_mut())
                                as i32)
                                != 0
                                && k == 0
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut key: [i8; 512] = [0; 512];
                            let mut label: [i8; 1024] = [0; 1024];
                            layer_name(&raw mut key as *mut i8, size_of::<[i8; 512]>(), o, k == 1);
                            snprintf(
                                &raw mut label as *mut i8,
                                size_of::<[i8; 1024]>(),
                                c"%s  /  %s".as_ptr().cast_mut(),
                                if k == 1 {
                                    c"User Defined".as_ptr().cast_mut()
                                } else {
                                    text(o, c"group".as_ptr().cast_mut())
                                },
                                text(o, c"name".as_ptr().cast_mut()),
                            );
                            let hint: *mut i8 = (if (grouped as i32) != 0 {
                                (if (visible(plan(), &raw mut key as *mut i8, false) as i32) != 0 {
                                    c"Visible in the active plan view".as_ptr().cast_mut()
                                } else {
                                    c"Hidden in the active plan view".as_ptr().cast_mut()
                                })
                            } else {
                                null_mut::<i8>()
                            });
                            setstr(
                                list_row(
                                    items,
                                    if (grouped as i32) != 0 {
                                        (&raw mut label as *mut i8)
                                    } else {
                                        text(o, c"name".as_ptr().cast_mut())
                                    },
                                    hint,
                                ),
                                c"id".as_ptr().cast_mut(),
                                &raw mut key as *mut i8,
                            );
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    drop(created);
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
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"visible".as_ptr().cast_mut(),
            label: wide_ptr!("Show in plan"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"visible3d".as_ptr().cast_mut(),
            label: wide_ptr!("Show in 3D"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Layer"),
            path: c"assign".as_ptr().cast_mut(),
            label: wide_ptr!("Move selection to layer"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("New Layer"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: (if (paint as i32) != 0 || app.sel.is_null() {
            3
        } else {
            ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32)
        }),
        ..zeroed()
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
            let mut key: [i8; 256] = [0; 256];
            layer_name(&raw mut key as *mut i8, size_of::<[i8; 256]>(), entry, true);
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
                    &raw mut app.picked_layer as *mut i8,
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
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"3d".as_ptr().cast_mut(),
            label: wide_ptr!("3D views"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"locked".as_ptr().cast_mut(),
            label: wide_ptr!("Lock selection"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Layer name"),
            type_: if !entry.is_null() { LABEL } else { READ_FIELD },
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Display"),
            path: c"delete".as_ptr().cast_mut(),
            label: wide_ptr!("Delete user layer"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Layer Properties"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: if !entry.is_null() { 5 } else { 4 },
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        if !entry.is_null() && (flag(values, c"delete".as_ptr().cast_mut()) as i32) != 0 {
            if native_prompt(
                app.main,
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
    layer_choices(rows, true);
    let mut current: i32 = 0;
    let mut active: *mut i8 = if !app.sel.is_null() {
        object_layer(plan(), app.sel, default_layer(app.sel))
    } else {
        c"".as_ptr().cast_mut()
    };
    let mut first: [i8; 512] = [0; 512];
    if mode == LAYER_PAINT {
        let custom: *mut Json = at(get(plan(), c"userLayers".as_ptr().cast_mut()), 0);
        if !custom.is_null() {
            layer_name(
                &raw mut first as *mut i8,
                size_of::<[i8; 512]>(),
                custom,
                true,
            );
        }
        active = if (*(&raw mut app.picked_layer as *mut i8) as i32) != 0
            && !find_id(rows, &raw mut app.picked_layer as *mut i8).is_null()
        {
            (&raw mut app.picked_layer as *mut i8)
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
            choose_item(
                null_mut::<c_void>(),
                if mode == LAYER_PAINT {
                    wide_ptr!("Paint Layer")
                } else {
                    wide_ptr!("Layer Display Options")
                },
                rows,
                current,
                if mode == ENTITY_LAYER {
                    wide_ptr!("Assign")
                } else {
                    wide_ptr!("Select")
                },
            )
        });
    if choice == 0 {
        new_layer(mode == LAYER_PAINT);
    } else if choice > 0 {
        let key: *mut i8 = id(at(rows, choice));
        if mode == LAYER_PAINT {
            snprintf(
                &raw mut app.picked_layer as *mut i8,
                size_of::<[i8; 512]>(),
                c"%s".as_ptr().cast_mut(),
                key,
            );
            edit_mode(LAYER_PAINT);
        } else if mode == ENTITY_LAYER {
            if !app.sel.is_null() {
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
    let which: i32 = choose_item(
        null_mut::<c_void>(),
        wide_ptr!("Saved Plan Views"),
        rows,
        0,
        wide_ptr!("Continue"),
    );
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
            ..zeroed()
        }];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Saved Plan View"),
            target: values,
            fields: &raw mut fields as *mut Setting,
            count: 1,
            ..zeroed()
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
                &raw mut app.action as *mut i8,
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
            &raw mut app.action as *mut i8,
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
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 320]>() / size_of::<u16>()) as i32),
            text(active, c"name".as_ptr().cast_mut()),
        );
        swprintf(
            &raw mut message as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Delete the saved plan view \"%ls\"?"),
            &raw mut name as *mut u16,
        );
        if native_prompt(
            app.main,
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
            &raw mut app.action as *mut i8,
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
            &raw mut app.action as *mut i8,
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
#[derive(Copy, Clone)]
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
    let current: bool = floor == app.level;
    if (*q).stats.is_null() && !current && ((*q).best == app.level || floor > (*q).best) {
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
            let place = &raw mut (*q).n;
            let old = *place;
            *place += 1;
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
        definition(app.lib, o),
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
        let spec: *mut Json = definition(app.lib, o);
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
            let r: *mut Json = opening_details(o);
            let hide: bool = is(
                r,
                c"bayLabel".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            );
            drop(r);
            if hide {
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
            && !get(definition(app.lib, o), c"plant".as_ptr().cast_mut()).is_null()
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
                    (*(&raw mut keys as *mut *mut i8).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = object_layer(p, tag, c"decks".as_ptr().cast_mut());
                }
                if (*r).area >= 288.0f64 {
                    let mut caption: RoomCaption = zeroed::<RoomCaption>();
                    room_caption_lines(r, true, &raw mut caption);
                    if (*(&raw mut caption.name as *mut i8) as i32) != 0
                        || (*(&raw mut caption.area as *mut i8) as i32) != 0
                    {
                        (*(&raw mut keys as *mut *mut i8).offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize)) = object_layer(p, tag, c"room-labels".as_ptr().cast_mut());
                    }
                    if (*(&raw mut caption.measure as *mut i8)) != 0 {
                        (*(&raw mut keys as *mut *mut i8).offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize)) = object_layer(p, tag, c"room-dims".as_ptr().cast_mut());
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

#[no_mangle]
pub unsafe extern "C" fn floor_room_layers() -> *mut Json {
    let mut q: LayerQuery = LayerQuery {
        stats: node(OBJECT),
        ..zeroed()
    };
    inventory_rooms(&raw mut q, app.level, &raw mut app.faces);
    return q.stats;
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
                                (*(&raw mut keys as *mut *mut i8).offset(1isize)) =
                                    object_layer(p, o, label);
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
    inventory_rooms(q, app.level, &raw mut app.faces);
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(levels) {
            {
                if i == app.level {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                if (*q).stats.is_null() && ((*q).best == app.level || i > (*q).best) {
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
        ..zeroed()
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
        ..zeroed()
    };
    inventory_plan(&raw mut q, null_mut::<Json>());
    if q.n == 0 || q.n > capacity {
        free(matches as *mut c_void);
        return if q.n != 0 { (-1i32) } else { 0 };
    }
    if app.view != PLAN_VIEW || !workspace_active().is_null() {
        show_view(PLAN_VIEW);
    }
    if app.level != q.best {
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
                if app.sel.is_null() {
                    select_one(o);
                } else {
                    (*(&raw mut app.others as *mut *mut Json).offset({
                        let place = &raw mut app.others_count;
                        let old = *place;
                        *place += 1;
                        old
                    }
                        as isize)) = o;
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
        while i < app.faces.n {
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
    return room_selected(room_at(&raw mut app.faces, q));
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
                let items: *mut Json = get(
                    plan(),
                    *(&raw mut groups as *mut *mut i8).offset(k as isize),
                );
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            if !layer_locked(layer_of(
                                *(&raw mut groups as *mut *mut i8).offset(k as isize),
                                o,
                            )) && !flag(keep, id(o))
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
                                    if (*(*(&raw mut ids as *mut *mut i8).offset(j as isize))) != 0
                                    {
                                        setbool(
                                            keep,
                                            *(&raw mut ids as *mut *mut i8).offset(j as isize),
                                            true,
                                        );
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

unsafe extern "C" fn by_layer_name(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Json = *(x as *mut *mut Json);
    let b: *mut Json = *(y as *mut *mut Json);
    let n: i32 = _stricmp(
        text(a, c"group".as_ptr().cast_mut()),
        text(b, c"group".as_ptr().cast_mut()),
    );
    return if n != 0 {
        n
    } else {
        _stricmp(
            text(a, c"name".as_ptr().cast_mut()),
            text(b, c"name".as_ptr().cast_mut()),
        )
    };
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
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            by_layer_name as *mut c_void,
        );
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
        let place = &raw mut n;
        let old = *place;
        *place -= 1;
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
#[derive(Copy, Clone)]
struct DeleteDialog {
    pub scope: i32,
    pub rows: *mut Json,
    pub keys: *mut Json,
    pub updating: bool,
    pub layout: DialogLayout,
}
static mut delete_controls: [DialogAnchor; 7] = unsafe {
    [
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
    ]
};
unsafe fn delete_columns(h: *mut c_void, d: *mut DeleteDialog) {
    let mut r: tagRECT = zeroed::<tagRECT>();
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
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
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
                    wide(
                        &raw mut title as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        text(r, c"group".as_ptr().cast_mut()),
                    );
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 320]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%ls  (%d/%d)"),
                        &raw mut title as *mut u16,
                        checked,
                        all,
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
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
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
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
                    ..zeroed()
                };
                if last.is_null() || !(strcmp(last, text(row, c"group".as_ptr().cast_mut())) == 0) {
                    last = text(row, c"group".as_ptr().cast_mut());
                    wide(
                        &raw mut label as *mut u16,
                        ((size_of::<[u16; 350]>() / size_of::<u16>()) as i32),
                        last,
                    );
                    item.iItem = SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32;
                    item.lParam = -1i32 as i64;
                    group =
                        SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                }
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 325]>() / size_of::<u16>()) as i32),
                    text(row, c"name".as_ptr().cast_mut()),
                );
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
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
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
            ..zeroed()
        };
        (SendMessageW(list, (4096 + 97) as u32, 0u64, &raw mut c as i64) as i32);
        c.pszText = wide_ptr!("Objects");
        c.fmt = 1;
        (SendMessageW(list, (4096 + 97) as u32, 1u64, &raw mut c as i64) as i32);
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut delete_controls as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 7]>() / size_of::<DialogAnchor>()) as i32),
        );
        delete_fill(h, d);
        return 1i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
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
                new_layer(app.edit_mode == LAYER_PAINT);
            }
            DELETE_OBJECTS => {
                if !workspace_active().is_null() {
                    break 'cases1;
                }
                let mut d: DeleteDialog = DeleteDialog {
                    keys: node(OBJECT),
                    ..zeroed()
                };
                if native_dialog(
                    app.instance,
                    (212u16 as u64) as *mut u16,
                    app.main,
                    delete_dialog as *mut c_void,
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
#[repr(C)]
#[derive(Copy, Clone)]
struct LayersRecord1003 {
    pub key: *mut i8,
    pub label: *mut u16,
    pub width: i32,
}
static mut layer_fields: [LayersRecord1003; 12] = unsafe {
    [
        LayersRecord1003 {
            key: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            width: 170,
        },
        LayersRecord1003 {
            key: c"used".as_ptr().cast_mut(),
            label: wide_ptr!("Used"),
            width: 52,
        },
        LayersRecord1003 {
            key: c"plan".as_ptr().cast_mut(),
            label: wide_ptr!("Plan"),
            width: 49,
        },
        LayersRecord1003 {
            key: c"locked".as_ptr().cast_mut(),
            label: wide_ptr!("Lock"),
            width: 49,
        },
        LayersRecord1003 {
            key: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Color"),
            width: 112,
        },
        LayersRecord1003 {
            key: c"fill".as_ptr().cast_mut(),
            label: wide_ptr!("Fill"),
            width: 138,
        },
        LayersRecord1003 {
            key: c"lineStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Line Style"),
            width: 82,
        },
        LayersRecord1003 {
            key: c"weight".as_ptr().cast_mut(),
            label: wide_ptr!("Line Wt"),
            width: 72,
        },
        LayersRecord1003 {
            key: c"textSize".as_ptr().cast_mut(),
            label: wide_ptr!("Text Style"),
            width: 91,
        },
        LayersRecord1003 {
            key: c"d3".as_ptr().cast_mut(),
            label: wide_ptr!("3D"),
            width: 48,
        },
        LayersRecord1003 {
            key: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            width: 100,
        },
        LayersRecord1003 {
            key: c"set".as_ptr().cast_mut(),
            label: wide_ptr!("Layer Set"),
            width: 156,
        },
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct LayerPanel {
    pub rows: *mut Json,
    pub styles: *mut Json,
    pub doc: *mut Json,
    pub room_uses: *mut Json,
    pub stamp: u64,
    pub columns: [i32; 12],
    pub n: i32,
    pub key: i32,
    pub updating: bool,
    pub layout: bool,
    pub reverse: bool,
}
unsafe fn layer_column(k: i32) -> bool {
    let hidden: *mut Json = get(app.prefs, c"layerColumns".as_ptr().cast_mut());
    if k < LC_COLOR || k > LC_3D {
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < count(hidden) {
            if strcmp(
                str(at(hidden, i)),
                if k == LC_TEXT {
                    c"textStyle".as_ptr().cast_mut()
                } else {
                    (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key
                },
            ) == 0
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn toggle_column(k: i32) {
    let hidden: *mut Json = ensure(app.prefs, c"layerColumns".as_ptr().cast_mut(), ARRAY);
    let key: *mut i8 = if k == LC_TEXT {
        c"textStyle".as_ptr().cast_mut()
    } else {
        (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key
    };
    {
        let mut i: i32 = 0;
        while i < count(hidden) {
            if strcmp(str(at(hidden, i)), key) == 0 {
                remove_at(hidden, i);
                return;
            }
            i += 1;
        }
    }
    push(hidden, string_value(key));
}

unsafe fn layer_columns(list: *mut c_void, p: *mut LayerPanel) {
    let mut cols: [i32; 12] = [0; 12];
    let mut n: i32 = 0;
    if (*p).layout {
        (*(&raw mut cols as *mut i32).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = LC_NAME;
        (*(&raw mut cols as *mut i32).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = LC_TYPE;
        (*(&raw mut cols as *mut i32).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = LC_SET;
    } else {
        {
            let mut i: i32 = 0;
            while i <= LC_3D {
                if layer_column(i) {
                    (*(&raw mut cols as *mut i32).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = i;
                }
                i += 1;
            }
        }
    }
    let header: *mut c_void = SendMessageW(list, (4096 + 31) as u32, 0u64, 0i64) as *mut c_void;
    let rebuild: bool = ((*p).n != n
        || memcmp(
            (&raw mut cols as *mut i32) as *mut c_void,
            (&raw mut (*p).columns as *mut i32) as *mut c_void,
            ((n as usize) * size_of::<i32>()),
        ) != 0);
    if rebuild {
        'cycle2: while (SendMessageW(header, (4608 + 0) as u32, 0u64, 0i64) as i32) > 0 {
            if (SendMessageW(list, (4096 + 28) as u32, 0u64, 0i64) as i32) == 0 {
                break 'cycle2;
            }
        }
        memcpy(
            (&raw mut (*p).columns as *mut i32) as *mut c_void,
            (&raw mut cols as *mut i32) as *mut c_void,
            ((n as usize) * size_of::<i32>()),
        );
        (*p).n = n;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let k: i32 = *(&raw mut cols as *mut i32).offset(i as isize);
                if rebuild {
                    let mut c: tagLVCOLUMNW = tagLVCOLUMNW {
                        mask: ((2 | 4) | 1) as u32,
                        fmt: if i == 0 || k >= LC_TYPE { 0 } else { 2 },
                        cx: MulDiv(
                            (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize))
                                .width,
                            GetDpiForWindow(list) as i32,
                            96,
                        ),
                        pszText: if ((*p).layout as i32) != 0 && i == 0 {
                            wide_ptr!("Layout View")
                        } else {
                            (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize))
                                .label
                        },
                        ..zeroed()
                    };
                    (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut c as i64) as i32);
                }
                let mut f: _HD_ITEMW = _HD_ITEMW {
                    mask: 4u32,
                    ..zeroed()
                };
                if (SendMessageW(header, (4608 + 11) as u32, i as u64, &raw mut f as i64) as i32)
                    != 0
                {
                    f.fmt &= !(1024 | 512);
                    if !(*p).layout && (*p).key == k {
                        f.fmt |= if ((*p).reverse as i32) != 0 {
                            512
                        } else {
                            1024
                        };
                    }
                    (SendMessageW(header, (4608 + 12) as u32, i as u64, &raw mut f as i64) as i32);
                }
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn layer_compare(ctx: *mut c_void, a: *mut c_void, b: *mut c_void) -> i32 {
    let p: *mut LayerPanel = ctx as *mut LayerPanel;
    let x: *mut Json = *(a as *mut *mut Json);
    let y: *mut Json = *(b as *mut *mut Json);
    let k: i32 = (*p).key;
    let key: *mut i8 = (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key;
    let mut delta: f64 = 0.0;
    if k == LC_USED || k == LC_PLAN || k == LC_LOCK || k == LC_3D {
        delta = number(y, key, -1i32 as f64) - number(x, key, -1i32 as f64);
    } else if k == LC_WEIGHT || k == LC_TEXT {
        delta = number(x, key, 1000000000.0f64) - number(y, key, 1000000000.0f64);
    } else {
        delta = _stricmp(text(x, key), text(y, key)) as f64;
    }
    if delta == 0.0 {
        delta = _stricmp(
            text(x, c"name".as_ptr().cast_mut()),
            text(y, c"name".as_ptr().cast_mut()),
        ) as f64;
    }
    return ((if ((*p).reverse as i32) != 0 {
        (-1i32)
    } else {
        1
    }) * (if delta < 0.0f64 {
        (-1i32)
    } else {
        (if delta > 0.0f64 { 1 } else { 0 })
    }));
}

unsafe fn layer_selection(h: *mut c_void, p: *mut LayerPanel) -> *mut Json {
    let list: *mut c_void = GetDlgItem(h, 10);
    let keys: *mut Json = node(OBJECT);
    {
        let mut i: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        while i >= 0 {
            {
                let r: *mut Json = at((*p).rows, i);
                if (*id(r)) != 0 {
                    setbool(keys, id(r), true);
                }
            }
            i = (SendMessageW(
                list,
                (4096 + 12) as u32,
                i as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
        }
    }
    return keys;
}

unsafe fn layer_value(row: *mut Json, k: i32, buf: *mut i8) -> *mut i8 {
    let key: *mut i8 = (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key;
    if get(row, key).is_null() {
        return c"".as_ptr().cast_mut();
    }
    'cases1: {
        match k {
            LC_USED => {
                if num(row, key) == 0.0 {
                    return c"".as_ptr().cast_mut();
                }
                snprintf(
                    buf,
                    128usize,
                    c"%d".as_ptr().cast_mut(),
                    num(row, key) as i32,
                );
                return buf;
            }
            LC_PLAN | LC_LOCK | LC_3D => {
                return if num(row, key) != 0.0 {
                    c"On".as_ptr().cast_mut()
                } else {
                    c"Off".as_ptr().cast_mut()
                };
            }
            LC_WEIGHT => {
                snprintf(
                    buf,
                    128usize,
                    c"%.0f".as_ptr().cast_mut(),
                    num(row, key) * 10.0f64,
                );
                return buf;
            }
            LC_TEXT => {
                plan_length(buf, num(row, key), plan());
                return buf;
            }
            _ => {
                return text(row, key);
            }
        }
    }
}

unsafe fn layer_match(query: *mut u16, name: *mut i8) -> bool {
    let mut s: [u16; 1024] = [0; 1024];
    wide(
        &raw mut s as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        name,
    );
    return ((*query) == 0
        || FindNLSStringEx(
            null_mut::<u16>(),
            (4194304 | 1) as u32,
            &raw mut s as *mut u16,
            -1i32,
            query,
            -1i32,
            null_mut::<i32>(),
            null_mut::<_nlsversioninfo>(),
            null_mut::<c_void>(),
            0i64,
        ) >= 0);
}

unsafe fn layer_grid_data(h: *mut c_void, p: *mut LayerPanel, query: *mut u16) {
    let created: *mut Json = import_layers(plan());
    let selected0: bool = selection_count() != 0 && IsDlgButtonChecked(h, 14) != 1u32;
    let stamp: u64 = layer_style_revision(&raw mut app.doc);
    if (*p).styles.is_null() || (*p).doc != plan() || (*p).stamp != stamp {
        drop((*p).styles);
        drop((*p).room_uses);
        (*p).room_uses = node(OBJECT);
        (*p).styles = plan_layer_styles((*p).room_uses);
        (*p).doc = plan();
        (*p).stamp = stamp;
    }
    let stats: *mut Json = layer_counts((*p).room_uses);
    {
        let mut pass: i32 = 0;
        while pass < 3 {
            {
                let items: *mut Json = if pass == 2 {
                    created
                } else {
                    (if pass != 0 {
                        get(plan(), c"userLayers".as_ptr().cast_mut())
                    } else {
                        get(app.lib.data, c"layers".as_ptr().cast_mut())
                    })
                };
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            let mut key: [i8; 512] = [0; 512];
                            layer_name(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 512]>(),
                                o,
                                pass == 1,
                            );
                            let name: *mut i8 = text(o, c"name".as_ptr().cast_mut());
                            let group: *mut i8 = if pass == 1 {
                                c"User Defined".as_ptr().cast_mut()
                            } else {
                                text(o, c"group".as_ptr().cast_mut())
                            };
                            let use_: *mut Json = get(stats, &raw mut key as *mut i8);
                            let style: *mut Json = get((*p).styles, &raw mut key as *mut i8);
                            if !layer_match(query, name)
                                || ((selected0 as i32) != 0
                                    && num(use_, c"selected".as_ptr().cast_mut()) == 0.0)
                                || ((flag(app.prefs, c"layersUsedOnly".as_ptr().cast_mut()) as i32)
                                    != 0
                                    && num(use_, c"total".as_ptr().cast_mut()) == 0.0
                                    && count(style) == 0)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let r: *mut Json = push((*p).rows, node(OBJECT));
                            setstr(r, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                            setstr(
                                r,
                                c"name".as_ptr().cast_mut(),
                                if (*name as i32) != 0 {
                                    name
                                } else {
                                    (&raw mut key as *mut i8)
                                },
                            );
                            setstr(
                                r,
                                c"group".as_ptr().cast_mut(),
                                if (*group as i32) != 0 {
                                    group
                                } else {
                                    c"Other".as_ptr().cast_mut()
                                },
                            );
                            setnum(
                                r,
                                c"used".as_ptr().cast_mut(),
                                num(use_, c"total".as_ptr().cast_mut()),
                            );
                            setnum(
                                r,
                                c"here".as_ptr().cast_mut(),
                                num(use_, c"here".as_ptr().cast_mut()),
                            );
                            setnum(
                                r,
                                c"plan".as_ptr().cast_mut(),
                                visible(plan(), &raw mut key as *mut i8, false) as i32 as f64,
                            );
                            setnum(
                                r,
                                c"locked".as_ptr().cast_mut(),
                                layer_locked(&raw mut key as *mut i8) as i32 as f64,
                            );
                            if pass == 1 || (flag(o, c"has3d".as_ptr().cast_mut()) as i32) != 0 {
                                setnum(
                                    r,
                                    c"d3".as_ptr().cast_mut(),
                                    visible(plan(), &raw mut key as *mut i8, true) as i32 as f64,
                                );
                            }
                            if !style.is_null() {
                                merge_fields(r, style);
                                if (*text(style, c"fill".as_ptr().cast_mut())) != 0 {
                                    setstr(
                                        r,
                                        c"fillColor".as_ptr().cast_mut(),
                                        text(style, c"fill".as_ptr().cast_mut()),
                                    );
                                }
                                setstr(
                                    r,
                                    c"fill".as_ptr().cast_mut(),
                                    if (flag(style, c"hatch".as_ptr().cast_mut()) as i32) != 0 {
                                        (if (*text(style, c"fill".as_ptr().cast_mut()) as i32) != 0
                                        {
                                            c"Pattern + solid".as_ptr().cast_mut()
                                        } else {
                                            c"Pattern".as_ptr().cast_mut()
                                        })
                                    } else {
                                        (if (*text(style, c"fill".as_ptr().cast_mut()) as i32) != 0
                                        {
                                            c"Solid".as_ptr().cast_mut()
                                        } else {
                                            c"".as_ptr().cast_mut()
                                        })
                                    },
                                );
                            }
                        }
                        i += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    drop(created);
    drop(stats);
    if count((*p).rows) > 1 {
        qsort_s(
            (*(*p).rows).child as *mut c_void,
            count((*p).rows) as usize,
            size_of::<*mut Json>(),
            layer_compare as *mut c_void,
            p as *mut c_void,
        );
    }
}

unsafe fn sheet_grid_data(p: *mut LayerPanel, selection: *mut Json, query: *mut u16) {
    let mut active: i32 = -1i32;
    let items: *mut Json = sheet_layer_items(&raw mut active);
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                let mut name: *mut i8 = text(o, c"title".as_ptr().cast_mut());
                if (*name) == 0 {
                    name = text(o, c"text".as_ptr().cast_mut());
                }
                if (*name) == 0 {
                    name = sheet_item_name(o);
                }
                if !layer_match(query, name) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let r: *mut Json = push((*p).rows, node(OBJECT));
                setnum(r, c"index".as_ptr().cast_mut(), i as f64);
                setstr(r, c"id".as_ptr().cast_mut(), id(o));
                setstr(r, c"name".as_ptr().cast_mut(), name);
                setstr(r, c"type".as_ptr().cast_mut(), sheet_item_name(o));
                if i == active {
                    setbool(selection, id(o), true);
                }
                if is(o, c"kind".as_ptr().cast_mut(), c"plan".as_ptr().cast_mut()) {
                    let set: *mut Json = find_id(sets, text(o, c"layerSetId".as_ptr().cast_mut()));
                    setstr(
                        r,
                        c"set".as_ptr().cast_mut(),
                        if !set.is_null() {
                            text(set, c"name".as_ptr().cast_mut())
                        } else {
                            c"Active layer set".as_ptr().cast_mut()
                        },
                    );
                    setstr(r, c"setId".as_ptr().cast_mut(), id(set));
                }
            }
            i += 1;
        }
    }
}

unsafe fn selected_layer_row(h: *mut c_void, p: *mut LayerPanel) -> *mut Json {
    let list: *mut c_void = GetDlgItem(h, 10);
    return (if (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) == 1u32 {
        at(
            (*p).rows,
            (SendMessageW(
                list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32),
        )
    } else {
        null_mut::<Json>()
    });
}

unsafe fn layer_grid_status(h: *mut c_void, p: *mut LayerPanel) {
    let list: *mut c_void = GetDlgItem(h, 10);
    let sets: *mut c_void = GetDlgItem(h, 11);
    let r: *mut Json = selected_layer_row(h, p);
    let all: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    let n: i32 = (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) as i32;
    EnableWindow(GetDlgItem(h, 20), (n > 0) as i32);
    EnableWindow(GetDlgItem(h, 19), (count(all) > 1) as i32);
    let mut message: [i8; 1100] = [0; 1100];
    if (*p).layout {
        let mut selected_set: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < count(all) {
                if is(r, c"setId".as_ptr().cast_mut(), id(at(all, i))) {
                    selected_set = i + 1;
                }
                i += 1;
            }
        }
        SendMessageW(sets, 334u32, selected_set as u64, 0i64);
        EnableWindow(
            sets,
            (!r.is_null() && !get(r, c"set".as_ptr().cast_mut()).is_null()) as i32,
        );
        snprintf(
            &raw mut message as *mut i8,
            size_of::<[i8; 1100]>(),
            c"%s".as_ptr().cast_mut(),
            if count((*p).rows) == 0 {
                c"No layout views to show.".as_ptr().cast_mut()
            } else {
                (if !r.is_null() && !get(r, c"set".as_ptr().cast_mut()).is_null() {
                    c"Choose a layer set for the selected plan view."
                        .as_ptr()
                        .cast_mut()
                } else {
                    c"Select a floor plan view on this page to change its layer set."
                        .as_ptr()
                        .cast_mut()
                })
            },
        );
    } else if !r.is_null() {
        let mut a: [i8; 128] = [0; 128];
        let mut b: [i8; 128] = [0; 128];
        snprintf(
            &raw mut message as *mut i8,
            size_of::<[i8; 1100]>(),
            c"%s / %s\n%d objects, %d here. %s. %s.\n%s  %s  %s  %s  %s"
                .as_ptr()
                .cast_mut(),
            text(r, c"group".as_ptr().cast_mut()),
            text(r, c"name".as_ptr().cast_mut()),
            num(r, c"used".as_ptr().cast_mut()) as i32,
            num(r, c"here".as_ptr().cast_mut()) as i32,
            if num(r, c"plan".as_ptr().cast_mut()) != 0.0 {
                c"Shown".as_ptr().cast_mut()
            } else {
                c"Hidden".as_ptr().cast_mut()
            },
            if num(r, c"locked".as_ptr().cast_mut()) != 0.0 {
                c"Locked".as_ptr().cast_mut()
            } else {
                c"Unlocked".as_ptr().cast_mut()
            },
            text(r, c"color".as_ptr().cast_mut()),
            text(r, c"fill".as_ptr().cast_mut()),
            text(r, c"lineStyle".as_ptr().cast_mut()),
            layer_value(r, LC_WEIGHT, &raw mut a as *mut i8),
            layer_value(r, LC_TEXT, &raw mut b as *mut i8),
        );
    } else if n != 0 {
        snprintf(
            &raw mut message as *mut i8,
            size_of::<[i8; 1100]>(),
            c"%d layers selected.".as_ptr().cast_mut(),
            n,
        );
    } else if count((*p).rows) == 0 {
        strcpy(
            &raw mut message as *mut i8,
            c"No layers match.".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut message as *mut i8,
            size_of::<[i8; 1100]>(),
            c"%d layers. Double-click a layer name to find its objects."
                .as_ptr()
                .cast_mut(),
            count((*p).rows),
        );
    }
    let mut label: [u16; 1100] = [0; 1100];
    wide(
        &raw mut label as *mut u16,
        ((size_of::<[u16; 1100]>() / size_of::<u16>()) as i32),
        &raw mut message as *mut i8,
    );
    SetDlgItemTextW(h, 21, &raw mut label as *mut u16);
}

unsafe fn grid_size(h: *mut c_void, p: *mut LayerPanel) {
    let mut r: tagRECT = zeroed::<tagRECT>();
    GetClientRect(h, &raw mut r);
    let w: i32 = fmax(40.0f64, (r.right - 8) as f64) as i32;
    let mut bottom: i32 = r.bottom - 4;
    let row: i32 = MulDiv(25, GetDpiForWindow(h) as i32, 96);
    let mut y: i32 = 4;
    let controls: bool = bottom >= 3 * row;
    let follow: bool =
        (controls as i32) != 0 && !(*p).layout && selection_count() != 0 && bottom >= row * 5;
    let details: bool = bottom >= row * 8;
    let buttons: bool = !(*p).layout && bottom >= row * 6;
    let button_rows: i32 = if w >= row * 13 { 1 } else { 2 };
    {
        let mut i: i32 = 11;
        while i <= 21 {
            {
                let show: bool = (if i == 14 {
                    (follow as i32)
                } else {
                    (if i == 21 {
                        (details as i32)
                    } else {
                        (if i >= 15 {
                            (buttons as i32)
                        } else {
                            (controls as i32)
                        })
                    })
                }) != 0;
                ShowWindow(GetDlgItem(h, i), if (show as i32) != 0 { 8 } else { 0 });
            }
            i += 1;
        }
    }
    if controls {
        MoveWindow(GetDlgItem(h, 11), 4, y, w - row - 3, row * 10, 1);
        MoveWindow(GetDlgItem(h, 12), (4 + w) - row, y, row, row, 1);
        y += row + 3;
        MoveWindow(GetDlgItem(h, 13), 4, y, w, row, 1);
        y += row + 3;
    }
    if follow {
        MoveWindow(GetDlgItem(h, 14), 4, y, w, row, 1);
        y += row + 2;
    }
    if details {
        let height: i32 = fmin((row * 3) as f64, (bottom / 4) as f64) as i32;
        bottom -= height;
        MoveWindow(GetDlgItem(h, 21), 4, bottom, w, height, 1);
        bottom -= 3;
    }
    if buttons {
        let n: i32 = 6 / button_rows;
        bottom -= (row + 3) * button_rows;
        {
            let mut i: i32 = 0;
            while i < 6 {
                {
                    let left: i32 = (w * (i % n)) / n;
                    MoveWindow(
                        GetDlgItem(h, 15 + i),
                        4 + left,
                        bottom + (row + 3) * (i / n),
                        (w * ((i % n) + 1)) / n - left - 2,
                        row,
                        1,
                    );
                }
                i += 1;
            }
        }
    }
    MoveWindow(
        GetDlgItem(h, 10),
        4,
        y,
        w,
        fmax(15.0f64, (bottom - y) as f64) as i32,
        1,
    );
}

#[no_mangle]
pub unsafe extern "C" fn refresh_layer_panel(h: *mut c_void) {
    let p: *mut LayerPanel = (if !h.is_null() {
        (GetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
        ) as *mut LayerPanel)
    } else {
        null_mut::<LayerPanel>()
    });
    if p.is_null() || ((*p).updating as i32) != 0 || plan().is_null() || (app.printing as i32) != 0
    {
        return;
    }
    (*p).updating = true;
    let list: *mut c_void = GetDlgItem(h, 10);
    let combo: *mut c_void = GetDlgItem(h, 11);
    let layout: bool =
        !workspace_active().is_null() && workspace_find(SHEETS) == workspace_active();
    let keep: *mut Json = if (layout as i32) != 0 || ((*p).layout as i32) != 0 || (*p).doc != plan()
    {
        node(OBJECT)
    } else {
        layer_selection(h, p)
    };
    (*p).layout = layout;
    let top: i32 = SendMessageW(list, (4096 + 39) as u32, 0u64, 0i64) as i32;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let style: i64 = GetWindowLongPtrW(list, -16i32);
    SetWindowLongPtrW(
        list,
        -16i32,
        if (layout as i32) != 0 {
            (style | 4i64)
        } else {
            (style & (!4 as i64))
        },
    );
    layer_columns(list, p);
    SendMessageW(combo, 331u32, 0u64, 0i64);
    let all: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    if layout {
        SendMessageW(combo, 323u32, 0u64, wide_ptr!("Active layer set") as i64);
    }
    {
        let mut i: i32 = 0;
        while i < count(all) {
            {
                let mut name: [u16; 512] = [0; 512];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(at(all, i), c"name".as_ptr().cast_mut()),
                );
                SendMessageW(combo, 323u32, 0u64, (&raw mut name as *mut u16) as i64);
                if !layout
                    && (is(
                        plan(),
                        c"activeLayerSet".as_ptr().cast_mut(),
                        id(at(all, i)),
                    ) as i32)
                        != 0
                {
                    SendMessageW(combo, 334u32, i as u64, 0i64);
                }
            }
            i += 1;
        }
    }
    EnableWindow(combo, 1);
    let mut query: [u16; 256] = [0; 256];
    GetDlgItemTextW(
        h,
        13,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
    );
    drop((*p).rows);
    (*p).rows = node(ARRAY);
    if layout {
        sheet_grid_data(p, keep, &raw mut query as *mut u16);
    } else {
        layer_grid_data(h, p, &raw mut query as *mut u16);
    }
    let mut selected0: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < count((*p).rows) {
            {
                let row: *mut Json = at((*p).rows, i);
                {
                    let mut j: i32 = 0;
                    while j < (*p).n {
                        {
                            let mut value: [u16; 1024] = [0; 1024];
                            let mut buf: [i8; 128] = [0; 128];
                            let field: i32 =
                                *(&raw mut (*p).columns as *mut i32).offset(j as isize);
                            let check: bool =
                                field == LC_PLAN || field == LC_3D || field == LC_LOCK;
                            wide(
                                &raw mut value as *mut u16,
                                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                                if (check as i32) != 0 {
                                    c"".as_ptr().cast_mut()
                                } else {
                                    layer_value(row, field, &raw mut buf as *mut i8)
                                },
                            );
                            if j == 0 {
                                let mut entry: tagLVITEMW = tagLVITEMW {
                                    mask: 1u32,
                                    iItem: i,
                                    pszText: &raw mut value as *mut u16,
                                    ..zeroed()
                                };
                                (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut entry as i64)
                                    as i32);
                            } else {
                                let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                                _macro_lvi.iSubItem = j;
                                _macro_lvi.pszText = &raw mut value as *mut u16;
                                SendMessageW(
                                    list,
                                    (4096 + 116) as u32,
                                    i as u64,
                                    &raw mut _macro_lvi as i64,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                if !get(keep, id(row)).is_null() {
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.stateMask = (2 | 1) as u32;
                        _macro_lvi.state = ((2 | (if selected0 < 0 { 1 } else { 0 })) as u32);
                        SendMessageW(
                            list,
                            (4096 + 43) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    if selected0 < 0 {
                        selected0 = i;
                    }
                }
            }
            i += 1;
        }
    }
    drop(keep);
    layer_grid_status(h, p);
    grid_size(h, p);
    if top > 0 && top < count((*p).rows) {
        let mut row: tagRECT = zeroed::<tagRECT>();
        if ((SendMessageW(
            list,
            (4096 + 14) as u32,
            0u64,
            (if !(&raw mut row).is_null() {
                {
                    (*(&raw mut row)).left = 0;
                    (&raw mut row as i64)
                }
            } else {
                ((null_mut::<c_void>() as *mut tagRECT) as i64)
            }),
        ) as i32)
            != 0)
        {
            (SendMessageW(
                list,
                (4096 + 20) as u32,
                0u64,
                ((row.bottom - row.top) * top) as i64,
            ) as i32);
        }
    }
    if selected0 >= 0 && (layout as i32) != 0 {
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            selected0 as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    (*p).updating = false;
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
}

unsafe fn find_grid_rows(h: *mut c_void, p: *mut LayerPanel) {
    let wanted: *mut Json = layer_selection(h, p);
    let off: bool = count(wanted) == 1 && !visible(plan(), (*at(wanted, 0)).key, false);
    let n: i32 = find_layers(wanted);
    drop(wanted);
    if n <= 0 {
        notice(if n != 0 {
            wide_ptr!("More than 4,096 objects are on these layers.")
        } else {
            wide_ptr!("No unlocked objects were found on these layers.")
        });
    } else {
        zoom_to_selection();
        if off {
            SetWindowTextW(
                app.status,
                wide_ptr!("The selected layer is hidden in plan view."),
            );
        }
    }
}

unsafe fn grid_toggle(keys: *mut Json, k: i32, on: bool) {
    {
        let mut i: i32 = 0;
        while i < count(keys) {
            {
                let key: *mut i8 = (*at(keys, i)).key;
                if k == LC_LOCK {
                    set_layer_locked(key, on);
                } else if k == LC_3D {
                    if (flag(layer_entry(key), c"has3d".as_ptr().cast_mut()) as i32) != 0
                        || strncmp(key, c"user:".as_ptr().cast_mut(), 5usize) == 0
                    {
                        setbool(visibility(plan(), true), key, on);
                    }
                } else if k == LC_PLAN {
                    setbool(visibility(plan(), false), key, on);
                }
            }
            i += 1;
        }
    }
    if count(keys) != 0 {
        snprintf(
            &raw mut app.action as *mut i8,
            size_of::<[i8; 128]>(),
            c"Change layer %s".as_ptr().cast_mut(),
            if k == LC_LOCK {
                c"lock".as_ptr().cast_mut()
            } else {
                c"visibility".as_ptr().cast_mut()
            },
        );
        changed(true);
    }
}

unsafe fn grid_popup(h: *mut c_void, p: *mut LayerPanel, mut at0: tagPOINT) {
    let list: *mut c_void = GetDlgItem(h, 10);
    if at0.x == (-1i32) && at0.y == (-1i32) {
        let row: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        let mut cell: tagRECT = zeroed::<tagRECT>();
        if (row >= 0
            && (SendMessageW(
                list,
                (4096 + 14) as u32,
                row as u64,
                (if !(&raw mut cell).is_null() {
                    {
                        (*(&raw mut cell)).left = 2;
                        (&raw mut cell as i64)
                    }
                } else {
                    ((null_mut::<c_void>() as *mut tagRECT) as i64)
                }),
            ) as i32)
                != 0)
        {
            at0.x = cell.left;
            at0.y = cell.bottom;
            ClientToScreen(list, &raw mut at0);
        } else {
            GetWindowRect(GetDlgItem(h, 12), &raw mut cell);
            at0.x = cell.left;
            at0.y = cell.bottom;
        }
    }
    let menu: *mut c_void = CreatePopupMenu();
    let r: *mut Json = selected_layer_row(h, p);
    let keys: *mut Json = layer_selection(h, p);
    if !(*p).layout {
        if count(keys) != 0 {
            AppendMenuW(
                menu,
                0u32,
                1u64,
                wide_ptr!("Find Objects on Selected Layers"),
            );
            AppendMenuW(menu, 0u32, 2u64, wide_ptr!("Show in Plan"));
            AppendMenuW(menu, 0u32, 3u64, wide_ptr!("Hide in Plan"));
            AppendMenuW(menu, 0u32, 4u64, wide_ptr!("Show in 3D"));
            AppendMenuW(menu, 0u32, 5u64, wide_ptr!("Hide in 3D"));
            AppendMenuW(menu, 0u32, 6u64, wide_ptr!("Lock Selected Layers"));
            AppendMenuW(menu, 0u32, 7u64, wide_ptr!("Unlock Selected Layers"));
            if !r.is_null() {
                AppendMenuW(menu, 0u32, 8u64, wide_ptr!("Layer Properties..."));
                if !app.sel.is_null() {
                    AppendMenuW(menu, 0u32, 9u64, wide_ptr!("Move Selection to This Layer"));
                }
            }
            AppendMenuW(menu, 2048u32, 0u64, null_mut::<u16>());
        }
        AppendMenuW(menu, 0u32, 10u64, wide_ptr!("New Layer..."));
        AppendMenuW(menu, 0u32, 11u64, wide_ptr!("Manage Layer Sets..."));
        AppendMenuW(
            menu,
            (0 | (if (flag(app.prefs, c"layersUsedOnly".as_ptr().cast_mut()) as i32) != 0 {
                8
            } else {
                0
            })) as u32,
            12u64,
            wide_ptr!("Only Layers in Use"),
        );
        AppendMenuW(
            menu,
            (0 | (if IsDlgButtonChecked(h, 14) != 1u32 {
                8
            } else {
                0
            })) as u32,
            13u64,
            wide_ptr!("Follow Selection"),
        );
        let cols: *mut c_void = CreatePopupMenu();
        {
            let mut i: i32 = LC_COLOR;
            while i <= LC_3D {
                AppendMenuW(
                    cols,
                    (0 | (if (layer_column(i) as i32) != 0 { 8 } else { 0 })) as u32,
                    (100 + i) as u64,
                    (*(&raw mut layer_fields as *mut LayersRecord1003).offset(i as isize)).label,
                );
                i += 1;
            }
        }
        AppendMenuW(menu, 16u32, cols as u64, wide_ptr!("Columns"));
    }
    AppendMenuW(menu, 0u32, 14u64, wide_ptr!("Group Layers in a Tree"));
    let cmd: i32 = native_popup(menu, (256 | 2) as u32, at0.x, at0.y, h);
    DestroyMenu(menu);
    'cases2: {
        match cmd {
            1 => {
                find_grid_rows(h, p);
            }
            2 | 3 | 4 | 5 | 6 | 7 => {
                grid_toggle(
                    keys,
                    if cmd <= 3 {
                        LC_PLAN
                    } else {
                        (if cmd <= 5 { LC_3D } else { LC_LOCK })
                    },
                    (cmd & 1) == 0,
                );
            }
            8 => {
                if count(keys) == 1 {
                    layer_properties((*at(keys, 0)).key);
                }
            }
            9 => {
                if count(keys) == 1 && !app.sel.is_null() {
                    {
                        let mut i: i32 = 0;
                        while i < selection_count() {
                            assign_layer(selected_at(i), (*at(keys, 0)).key);
                            i += 1;
                        }
                    }
                    changed(true);
                }
            }
            10 => {
                new_layer(false);
            }
            11 => {
                layer_presets();
            }
            12 => {
                setbool(
                    app.prefs,
                    c"layersUsedOnly".as_ptr().cast_mut(),
                    !flag(app.prefs, c"layersUsedOnly".as_ptr().cast_mut()),
                );
            }
            13 => {
                CheckDlgButton(
                    h,
                    14,
                    (if IsDlgButtonChecked(h, 14) == 1u32 {
                        0
                    } else {
                        1
                    }) as u32,
                );
                setbool(
                    app.prefs,
                    c"layersSelectedOnly".as_ptr().cast_mut(),
                    IsDlgButtonChecked(h, 14) != 1u32,
                );
            }
            14 => {
                SendMessageW(GetParent(h), (32768 + 55) as u32, 1u64, 0i64);
            }
            _ => {
                if cmd >= 100 + LC_COLOR && cmd <= 100 + LC_3D {
                    toggle_column(cmd - 100);
                }
            }
        }
    }
    drop(keys);
    if cmd == 12 || cmd == 13 || cmd >= 100 {
        preferences_save();
        refresh_layer_panel(h);
    }
}

unsafe fn draw_layer_cells(
    h: *mut c_void,
    p: *mut LayerPanel,
    draw: *mut tagNMLVCUSTOMDRAW,
) -> i64 {
    let mut result: i64 = 0i64;
    if (*draw).nmcd.dwDrawStage == 1u32 {
        result = 32i64;
    } else if (*draw).nmcd.dwDrawStage == ((65536 | 1) as u32) {
        result = 16i64;
    } else if (*draw).nmcd.dwDrawStage == ((65536 | 2) as u32) {
        let list: *mut c_void = (*draw).nmcd.hdr.hwndFrom;
        let dc: *mut c_void = (*draw).nmcd.hdc;
        let i: i32 = (*draw).nmcd.dwItemSpec as i32;
        let r: *mut Json = at((*p).rows, i);
        let side: i32 = MulDiv(13, GetDpiForWindow(h) as i32, 96);
        let theme: *mut c_void = OpenThemeData(list, wide_ptr!("Button"));
        {
            let mut j: i32 = 1;
            'cycle1: while j < (*p).n {
                {
                    let k: i32 = *(&raw mut (*p).columns as *mut i32).offset(j as isize);
                    let field: *mut i8 =
                        (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key;
                    let mut rect: tagRECT = zeroed::<tagRECT>();
                    if (get(r, field).is_null()
                        || (SendMessageW(
                            list,
                            (4096 + 56) as u32,
                            i as u64,
                            (if !(&raw mut rect).is_null() {
                                {
                                    {
                                        (*(&raw mut rect)).top = j;
                                        (*(&raw mut rect)).left = 0
                                    };
                                    (&raw mut rect as i64)
                                }
                            } else {
                                ((null_mut::<c_void>() as *mut tagRECT) as i64)
                            }),
                        ) as i32)
                            == 0)
                    {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut size: i32 = fmin(
                        side as f64,
                        fmin(
                            (rect.bottom - rect.top - 2) as f64,
                            (rect.right - rect.left - 2) as f64,
                        ),
                    ) as i32;
                    if size <= 0 {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    let left: i32 = ((rect.left + rect.right) - size) / 2;
                    let top: i32 = ((rect.top + rect.bottom) - size) / 2;
                    let mut box_: tagRECT = tagRECT {
                        left: left,
                        top: top,
                        right: left + size,
                        bottom: top + size,
                    };
                    if k == LC_PLAN || k == LC_LOCK || k == LC_3D {
                        let checked: bool = num(r, field) != 0.0f64;
                        if (theme.is_null()
                            || DrawThemeBackground(
                                theme,
                                dc,
                                3,
                                if (checked as i32) != 0 { 5 } else { 1 },
                                &raw mut box_,
                                null_mut::<tagRECT>(),
                            ) < 0)
                        {
                            DrawFrameControl(
                                dc,
                                &raw mut box_,
                                4u32,
                                (0 | (if (checked as i32) != 0 { 1024 } else { 0 })) as u32,
                            );
                        }
                    } else if k == LC_COLOR || k == LC_FILL {
                        let hex: *mut i8 = text(
                            r,
                            if k == LC_COLOR {
                                c"color".as_ptr().cast_mut()
                            } else {
                                c"fillColor".as_ptr().cast_mut()
                            },
                        );
                        if (*hex) == 0 && !flag(r, c"hatch".as_ptr().cast_mut()) {
                            {
                                j += 1;
                                continue 'cycle1;
                            }
                        }
                        size = fmin(size as f64, (rect.right - rect.left - 4) as f64) as i32;
                        if size < 2 {
                            {
                                j += 1;
                                continue 'cycle1;
                            }
                        }
                        box_.left = rect.left + 2;
                        box_.right = box_.left + size;
                        let rgb0: u32 = color(hex, 13684944u32);
                        let ink: u32 = ((((((rgb0 >> 16) as u8) as i32)
                            | (((((rgb0 >> 8) as u8) as u16) as i32) << 8))
                            as u32)
                            | (((rgb0 as u8) as u32) << 16));
                        let brush: *mut c_void = if k == LC_FILL
                            && (flag(r, c"hatch".as_ptr().cast_mut()) as i32) != 0
                        {
                            CreateHatchBrush(2, ink)
                        } else {
                            CreateSolidBrush(ink)
                        };
                        FillRect(dc, &raw mut box_, brush);
                        FrameRect(dc, &raw mut box_, GetSysColorBrush(6));
                        DeleteObject(brush);
                    }
                }
                j += 1;
            }
        }
        if !theme.is_null() {
            CloseThemeData(theme);
        }
    }
    SetWindowLongPtrW(h, 0, result);
    return 1i64;
}

unsafe fn layer_cell(h: *mut c_void, p: *mut LayerPanel, e: *mut tagNMITEMACTIVATE) {
    let r: *mut Json = at((*p).rows, (*e).iItem);
    if r.is_null() || (*e).iSubItem < 0 || (*e).iSubItem >= (*p).n {
        return;
    }
    let k: i32 = *(&raw mut (*p).columns as *mut i32).offset((*e).iSubItem as isize);
    let twice: bool = (*e).hdr.code == (-3i32 as u32);
    if (*p).layout {
        let index: i32 = num(r, c"index".as_ptr().cast_mut()) as i32;
        if ((choose_sheet_layer(index, null_mut::<i8>()) as i32) != 0
            && k == LC_SET
            && IsWindowEnabled(GetDlgItem(h, 11)) != 0)
        {
            SetFocus(GetDlgItem(h, 11));
        }
    } else if k == LC_PLAN || k == LC_LOCK || k == LC_3D {
        if !twice
            && !get(
                r,
                (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key,
            )
            .is_null()
        {
            let keys: *mut Json = node(OBJECT);
            setbool(keys, id(r), true);
            grid_toggle(
                keys,
                k,
                num(
                    r,
                    (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key,
                ) == 0.0,
            );
            drop(keys);
        }
    } else if (twice as i32) != 0 && (k == LC_NAME || k == LC_USED) {
        find_grid_rows(h, p);
    } else if twice {
        layer_properties(id(r));
    }
}

unsafe extern "C" fn layer_grid_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut p: *mut LayerPanel = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut LayerPanel);
    if msg == 272u32 {
        p = lp as *mut LayerPanel;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*p).updating = true;
        SendDlgItemMessageW(h, 13, 197u32, 255u64, 0i64);
        SendDlgItemMessageW(
            h,
            13,
            (5376 + 1) as u32,
            1u64,
            wide_ptr!("Filter by name") as i64,
        );
        (SendMessageW(
            GetDlgItem(h, 10),
            (4096 + 54) as u32,
            0u64,
            ((32 | 16384) | 65536) as i64,
        ) as u32);
        CheckDlgButton(
            h,
            14,
            (if (option(app.prefs, c"layersSelectedOnly".as_ptr().cast_mut(), true) as i32) != 0 {
                0
            } else {
                1
            }) as u32,
        );
        (*p).updating = false;
        return 1i64;
    }
    if p.is_null() {
        return 0i64;
    }
    if msg == 2u32 {
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            0i64,
        );
        drop((*p).styles);
        drop((*p).room_uses);
        drop((*p).rows);
        free(p as *mut c_void);
        return 1i64;
    }
    if (*p).updating {
        return 0i64;
    }
    if msg == 5u32 {
        grid_size(h, p);
        return 1i64;
    }
    if msg == 123u32 {
        if (wp as *mut c_void) == GetDlgItem(h, 13) || (wp as *mut c_void) == GetDlgItem(h, 11) {
            return 0i64;
        }
        grid_popup(
            h,
            p,
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        return 1i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom != 10u64 {
            return 0i64;
        }
        if (*n).code == (-12i32 as u32) && !(*p).layout {
            return draw_layer_cells(h, p, lp as *mut tagNMLVCUSTOMDRAW);
        }
        if (*n).code == (-101i32 as u32) {
            layer_grid_status(h, p);
        } else if (*n).code == (-108i32 as u32) && !(*p).layout {
            let col: i32 = (*(lp as *mut tagNMLISTVIEW)).iSubItem;
            if col >= 0 && col < (*p).n {
                (*p).reverse = (*p).key
                    == (*(&raw mut (*p).columns as *mut i32).offset(col as isize))
                    && !(*p).reverse;
                (*p).key = *(&raw mut (*p).columns as *mut i32).offset(col as isize);
                refresh_layer_panel(h);
            }
        } else if (*n).code == (-2i32 as u32) || (*n).code == (-3i32 as u32) {
            layer_cell(h, p, lp as *mut tagNMITEMACTIVATE);
        } else {
            return 0i64;
        }
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 13 && event == 768 {
        refresh_layer_panel(h);
    } else if cmd == 11 && event == 1 {
        let i: i32 = SendDlgItemMessageW(h, 11, 327u32, 0u64, 0i64) as i32;
        let all: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
        if (*p).layout {
            let r: *mut Json = selected_layer_row(h, p);
            if !r.is_null()
                && !get(r, c"set".as_ptr().cast_mut()).is_null()
                && i >= 0
                && i <= count(all)
            {
                choose_sheet_layer(
                    num(r, c"index".as_ptr().cast_mut()) as i32,
                    if i != 0 {
                        id(at(all, i - 1))
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
            }
        } else if !at(all, i).is_null() {
            layer_set_action(i + 4, false);
        }
    } else if cmd == 12 && event == 0 {
        let mut button: tagRECT = zeroed::<tagRECT>();
        GetWindowRect(GetDlgItem(h, 12), &raw mut button);
        grid_popup(
            h,
            p,
            tagPOINT {
                x: button.left,
                y: button.bottom,
            },
        );
    } else if cmd == 14 && event == 0 {
        setbool(
            app.prefs,
            c"layersSelectedOnly".as_ptr().cast_mut(),
            IsDlgButtonChecked(h, 14) != 1u32,
        );
        preferences_save();
        refresh_layer_panel(h);
    } else if cmd >= 15 && cmd <= 20 && !(*p).layout && event == 0 {
        if cmd == 15 {
            (*p).updating = true;
            {
                let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                _macro_lvi.stateMask = 2u32;
                _macro_lvi.state = 2u32;
                SendMessageW(
                    GetDlgItem(h, 10),
                    (4096 + 43) as u32,
                    -1i32 as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            (*p).updating = false;
            layer_grid_status(h, p);
        } else if cmd == 20 {
            find_grid_rows(h, p);
        } else {
            layer_set_action(
                if cmd <= 17 {
                    0
                } else {
                    (if cmd == 18 { 1 } else { 3 })
                },
                cmd == 17,
            );
        }
    } else {
        return 0i64;
    }
    return 1i64;
}

#[no_mangle]
pub unsafe extern "C" fn create_layer_panel(host: *mut c_void) -> *mut c_void {
    let p: *mut LayerPanel = (calloc(1usize, size_of::<LayerPanel>()) as *mut LayerPanel);
    if p.is_null() {
        return null_mut::<c_void>();
    }
    let h: *mut c_void = CreateDialogParamW(
        app.instance,
        (220u16 as u64) as *mut u16,
        host,
        layer_grid_proc as *mut c_void,
        p as i64,
    );
    if h.is_null() {
        free(p as *mut c_void);
    } else {
        SetWindowLongPtrW(h, -12i32, 220i64);
        theme_apply(h);
    }
    return h;
}

#[no_mangle]
pub unsafe extern "C" fn layer_panel_key(h: *mut c_void, m: *mut tagMSG) -> bool {
    let p: *mut LayerPanel = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut LayerPanel);
    if p.is_null() || (*m).message != 256u32 || IsChild(h, (*m).hwnd) == 0 {
        return false;
    }
    let ctrl: bool = ((GetKeyState(17) as i32) < 0);
    let shift: bool = ((GetKeyState(16) as i32) < 0);
    let search: *mut c_void = GetDlgItem(h, 13);
    let list: *mut c_void = GetDlgItem(h, 10);
    let key: i32 = (*m).wParam as i32;
    if key == 27 {
        if (*m).hwnd == search && GetWindowTextLengthW(search) != 0 {
            SetWindowTextW(search, wide_ptr!(""));
        } else {
            SetFocus(if !workspace_active().is_null() {
                workspace_active()
            } else {
                (if app.view == PLAN_VIEW {
                    app.canvas
                } else {
                    app.gl
                })
            });
        }
    } else if key == 116 {
        drop((*p).styles);
        (*p).styles = null_mut::<Json>();
        refresh_layer_panel(h);
    } else if (ctrl as i32) != 0 && key == 70 {
        SetFocus(search);
        SendMessageW(search, 177u32, 0u64, -1i32 as i64);
    } else if (ctrl as i32) != 0 && key == 65 && (*m).hwnd == search {
        SendMessageW(search, 177u32, 0u64, -1i32 as i64);
    } else if (ctrl as i32) != 0 && key == 65 && !(*p).layout && (*m).hwnd == list {
        SendMessageW(h, 273u32, 15u64, 0i64);
    } else if key == 13 && (*m).hwnd == search {
        SetFocus(list);
    } else if key == 13 && (*m).hwnd == list {
        if (*p).layout {
            let r: *mut Json = selected_layer_row(h, p);
            if !r.is_null() {
                choose_sheet_layer(
                    num(r, c"index".as_ptr().cast_mut()) as i32,
                    null_mut::<i8>(),
                );
            }
        } else if (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) != 0 {
            find_grid_rows(h, p);
        }
    } else if (*m).hwnd == list && !(*p).layout && key == 32 {
        let k: i32 = if (ctrl as i32) != 0 {
            LC_LOCK
        } else {
            (if (shift as i32) != 0 { LC_3D } else { LC_PLAN })
        };
        let r: *mut Json = at(
            (*p).rows,
            (SendMessageW(
                list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32),
        );
        let keys: *mut Json = layer_selection(h, p);
        if (!r.is_null() && ((*m).lParam & ((1 << 30) as i64)) == 0) {
            grid_toggle(
                keys,
                k,
                num(
                    r,
                    (*(&raw mut layer_fields as *mut LayersRecord1003).offset(k as isize)).key,
                ) == 0.0,
            );
        }
        drop(keys);
    } else if (ctrl as i32) != 0 && key == 83 {
        return false;
    } else if IsDialogMessageW(h, m) == 0 {
        TranslateMessage(m);
        DispatchMessageW(m);
    }
    return true;
}
