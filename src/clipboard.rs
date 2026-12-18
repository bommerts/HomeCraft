use crate::*;
static mut groups: [*mut i8; 40] = unsafe {
    [
        c"walls".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
        c"roomTags".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"planSchedules".as_ptr().cast_mut(),
        c"cadShapes".as_ptr().cast_mut(),
        c"cadBlocks".as_ptr().cast_mut(),
        c"cadImports".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"paved".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"walkPaths".as_ptr().cast_mut(),
        c"sunAngles".as_ptr().cast_mut(),
        c"cameras".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"piers".as_ptr().cast_mut(),
        c"ceilingPlanes".as_ptr().cast_mut(),
        c"framingLines".as_ptr().cast_mut(),
        c"framingMembers".as_ptr().cast_mut(),
        c"moldingPolylines".as_ptr().cast_mut(),
        c"cornerTrims".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"wallRegions".as_ptr().cast_mut(),
        c"gableLines".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"openings".as_ptr().cast_mut(),
        c"wires".as_ptr().cast_mut(),
        c"terrain.lines".as_ptr().cast_mut(),
        c"terrain.points".as_ptr().cast_mut(),
        c"terrain.modifiers".as_ptr().cast_mut(),
        c"terrain.breaks".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn drawing_entity(p: *mut Json, identifier: *mut i8) -> *mut Json {
    if identifier.is_null() || (*identifier) == 0 {
        return null_mut::<Json>();
    }
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            {
                let o: *mut Json = find_id(
                    property(p, *(&raw mut groups as *mut *mut i8).offset(k as isize)),
                    identifier,
                );
                if !o.is_null() {
                    return o;
                }
            }
            k += 1;
        }
    }
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if (flag(f, c"built".as_ptr().cast_mut()) as i32) != 0
        && (is(f, c"id".as_ptr().cast_mut(), identifier) as i32) != 0
    {
        return f;
    }
    let terrain: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    return (if strcmp(identifier, c"terrain".as_ptr().cast_mut()) == 0
        || (is(terrain, c"id".as_ptr().cast_mut(), identifier) as i32) != 0
    {
        terrain
    } else {
        null_mut::<Json>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn clip_appearance(
    clip: *mut Json,
    group: *mut i8,
    source: *mut Json,
    target: *mut Json,
) {
    let p: *mut Json = plan();
    let src: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let materials: *mut Json = get(clip, c"materials".as_ptr().cast_mut());
    let layer: *mut i8 = object_layer(p, source, null_mut::<i8>());
    if !layer.is_null() {
        setstr(
            ensure(
                ensure(clip, c"objectLayers".as_ptr().cast_mut(), OBJECT),
                group,
                OBJECT,
            ),
            id(target),
            layer,
        );
    }
    let n: usize = strlen(id(source));
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(src) {
            {
                let m: *mut Json = at(src, j);
                if n == 0
                    || (*m).key.is_null()
                    || strncmp((*m).key, id(source), n) != 0
                    || (*(*m).key.offset(n as isize) as i32) != 58
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let slot: *mut i8 = (*m).key.offset(n as isize).offset(1isize);
                if strcmp(group, c"walls".as_ptr().cast_mut()) == 0
                    && (strncmp(slot, c"left@".as_ptr().cast_mut(), 5usize) == 0
                        || strncmp(slot, c"right@".as_ptr().cast_mut(), 6usize) == 0)
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if strcmp(id(source), id(target)) == 0 {
                    put(materials, (*m).key, copy(m));
                } else {
                    let size: usize = strlen(id(target)) + strlen(slot) + 2usize;
                    let key: *mut i8 = (resize(null_mut::<c_void>(), size) as *mut i8);
                    snprintf(key, size, c"%s:%s".as_ptr().cast_mut(), id(target), slot);
                    put(materials, key, copy(m));
                    free(key as *mut c_void);
                }
            }
            j += 1;
        }
    }
}

unsafe fn endpoints_selected(p: *mut Json, wire: *mut Json) -> bool {
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    return (selected(find_id(items, text(wire, c"from".as_ptr().cast_mut()))) as i32) != 0
        && (selected(find_id(items, text(wire, c"to".as_ptr().cast_mut()))) as i32) != 0;
}

// A connection cannot be re-created without both ends. A finish belongs
// to the wall it covers. Never cut an item that would be lost on paste.

#[no_mangle]
pub unsafe extern "C" fn can_copy_items(command: i32) -> bool {
    let p: *mut Json = plan();
    let label: *mut Json = living_label();
    let terrain: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                if command == COPY_IN_PLACE
                    && ((!get(o, c"thickness".as_ptr().cast_mut()).is_null()
                        && !get(o, c"a".as_ptr().cast_mut()).is_null()
                        && find_id(get(p, c"walls".as_ptr().cast_mut()), id(o)) == o)
                        || (!get(o, c"pts".as_ptr().cast_mut()).is_null()
                            && !get(o, c"style".as_ptr().cast_mut()).is_null()
                            && find_id(get(p, c"fences".as_ptr().cast_mut()), id(o)) == o))
                {
                    return false;
                }
                let mut can: bool = !o.is_null()
                    && (*o).kind == OBJECT
                    && o != terrain
                    && o != label
                    && o != get(p, c"foundation".as_ptr().cast_mut())
                    && get(o, c"dormerId".as_ptr().cast_mut()).is_null();
                if (can as i32) != 0
                    && !get(o, c"s0".as_ptr().cast_mut()).is_null()
                    && !get(o, c"wallId".as_ptr().cast_mut()).is_null()
                {
                    can = selected(host(p, o));
                }
                if (can as i32) != 0
                    && (*text(o, c"from".as_ptr().cast_mut()) as i32) != 0
                    && (*text(o, c"to".as_ptr().cast_mut()) as i32) != 0
                {
                    can = endpoints_selected(p, o);
                }
                if !can && command == CUT {
                    return false;
                }
                {
                    let place = &raw mut any;
                    *place = ((*place as i32) | (can as i32)) != 0;
                    *place
                };
                if (any as i32) != 0 && command == COPY_ITEM {
                    return true;
                }
            }
            i += 1;
        }
    }
    return any;
}

const PICTURE: i32 = 0;
const FINISH: i32 = 1;
const ASSEMBLY: i32 = 2;
const LAYER: i32 = 3;
const BLOCK: i32 = 4;
const DRAWING: i32 = 5;
const STYLE: i32 = 6;
const NOTE_TYPE: i32 = 7;
const ASSET_COUNT: i32 = 8;
static mut asset_keys: [*mut i8; 8] = unsafe {
    [
        c"textures".as_ptr().cast_mut(),
        c"customMaterials".as_ptr().cast_mut(),
        c"wallTypes".as_ptr().cast_mut(),
        c"userLayers".as_ptr().cast_mut(),
        c"cadBlockDefs".as_ptr().cast_mut(),
        c"cadData".as_ptr().cast_mut(),
        c"textStyles".as_ptr().cast_mut(),
        c"noteTypes".as_ptr().cast_mut(),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct ClipAssets {
    pub source: *mut Json,
    pub dest: *mut Json,
    pub mapped: [*mut Json; 8],
    pub paste: bool,
    pub external: bool,
    pub depth: i32,
}
unsafe fn asset_list(p: *mut Json, kind: i32) -> *mut Json {
    return get(
        if kind == STYLE || kind == NOTE_TYPE {
            settings(p)
        } else {
            p
        },
        *(&raw mut asset_keys as *mut *mut i8).offset(kind as isize),
    );
}

unsafe fn asset_lookup(list: *mut Json, kind: i32, key: *mut i8) -> *mut Json {
    return if kind == DRAWING {
        get(list, key)
    } else {
        find_id(list, key)
    };
}

unsafe fn same_definition(left: *mut Json, right: *mut Json) -> bool {
    if left.is_null()
        || right.is_null()
        || (*left).kind != OBJECT
        || (*right).kind != OBJECT
        || count(left) != count(right)
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(left) {
            {
                let a: *mut Json = at(left, i);
                if (*a).key.is_null() {
                    return false;
                }
                if strcmp((*a).key, c"id".as_ptr().cast_mut()) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: *mut Json = get(right, (*a).key);
                if b.is_null() || json_stamp(0u64, a) != json_stamp(0u64, b) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn save_definition(assets: *mut ClipAssets, kind: i32, draft: *mut Json) -> *mut Json {
    let dest: *mut Json = (*assets).dest;
    if kind == FINISH {
        return transfer_finish(dest, draft, (*assets).external);
    }
    let key: *mut i8 = *(&raw mut asset_keys as *mut *mut i8).offset(kind as isize);
    let mut parent: *mut Json = dest;
    if kind == STYLE || kind == NOTE_TYPE {
        parent = ensure(dest, c"settings".as_ptr().cast_mut(), OBJECT);
        if ((*assets).paste as i32) != 0 && count(get(parent, key)) == 0 {
            let defaults: *mut Json = if kind == STYLE {
                note_styles(dest)
            } else {
                note_types(dest)
            };
            let fallback: *mut Json = find_id(defaults, id(draft));
            if !fallback.is_null()
                && (!(*assets).external || (same_definition(fallback, draft) as i32) != 0)
            {
                return fallback;
            }
            if count(defaults) != 0 {
                put(parent, key, copy(defaults));
            }
        }
    }
    let list: *mut Json = ensure(parent, key, if kind == DRAWING { OBJECT } else { ARRAY });
    if list.is_null() {
        return null_mut::<Json>();
    }
    let old: *mut Json = asset_lookup(list, kind, id(draft));
    if !old.is_null() {
        if !(*assets).external || (same_definition(old, draft) as i32) != 0 {
            return old;
        }
        {
            let mut i: i32 = 0;
            while i < count(list) {
                {
                    let entry: *mut Json = at(list, i);
                    if (*id(entry) as i32) != 0 && (same_definition(entry, draft) as i32) != 0 {
                        return entry;
                    }
                }
                i += 1;
            }
        }
        loop {
            {
                assign_entity_id(draft, key);
            }
            if asset_lookup(list, kind, id(draft)).is_null() {
                break;
            }
        }
    }
    let limit: i32 = if kind == LAYER {
        256
    } else {
        (if kind == BLOCK { 4096 } else { 1024 })
    };
    if count(list) >= limit {
        return null_mut::<Json>();
    }
    return if kind == DRAWING {
        put(list, id(draft), copy(draft))
    } else {
        push(list, copy(draft))
    };
}

unsafe fn link_asset(
    assets: *mut ClipAssets,
    parent: *mut Json,
    field: *mut i8,
    kind: i32,
    prefix: *mut i8,
) -> bool {
    let original: *mut i8 = text(parent, field);
    let n: usize = strlen(prefix);
    if strncmp(original, prefix, n) != 0 || (*original.offset(n as isize)) == 0 {
        return true;
    }
    let key: *mut i8 = original.offset(n as isize);
    let map: *mut Json = *(&raw mut (*assets).mapped as *mut *mut Json).offset(kind as isize);
    if get(map, key).is_null() {
        if ((*assets).paste as i32) != 0
            && !(*assets).external
            && !asset_lookup(asset_list((*assets).dest, kind), kind, key).is_null()
        {
            setstr(map, key, key);
            return true;
        }
        let mut source: *mut Json = asset_list((*assets).source, kind);
        if !(*assets).paste && kind == STYLE {
            source = note_styles((*assets).source);
        }
        if !(*assets).paste && kind == NOTE_TYPE {
            source = note_types((*assets).source);
        }
        let mut entry: *mut Json = asset_lookup(source, kind, key);
        if entry.is_null() && !(*assets).paste && (kind == FINISH || kind == PICTURE) {
            entry = asset_lookup(asset_list(app.catalog, kind), kind, key);
        }
        if entry.is_null() {
            return kind != BLOCK && kind != DRAWING;
        }
        if (*assets).depth >= 32 {
            return false;
        }
        setstr(map, key, key);
        let mut saved: *mut Json = null_mut::<Json>();
        if kind == PICTURE {
            saved = transfer_texture((*assets).dest, entry, (*assets).external);
        } else {
            let draft: *mut Json = copy(entry);
            if kind == DRAWING && !is(draft, c"id".as_ptr().cast_mut(), key) {
                setstr(draft, c"id".as_ptr().cast_mut(), key);
            }
            (*assets).depth += 1;
            let mut ok: bool =
                kind == DRAWING || (transfer_fields(assets, draft, ASSET_COUNT) as i32) != 0;
            if (ok as i32) != 0 && kind == FINISH {
                ok = link_asset(
                    assets,
                    draft,
                    c"basedOn".as_ptr().cast_mut(),
                    FINISH,
                    c"".as_ptr().cast_mut(),
                );
            }
            (*assets).depth -= 1;
            if ok {
                saved = save_definition(assets, kind, draft);
            }
            drop(draft);
        }
        if saved.is_null() {
            return false;
        }
        setstr(map, key, id(saved));
    }
    let replacement: *mut i8 = text(map, key);
    if ((*assets).external as i32) != 0 && !(strcmp(key, replacement) == 0) {
        let len: usize = n + strlen(replacement) + (1u64 as usize);
        let value: *mut i8 = (resize(null_mut::<c_void>(), len) as *mut i8);
        snprintf(value, len, c"%s%s".as_ptr().cast_mut(), prefix, replacement);
        setstr(parent, field, value);
        free(value as *mut c_void);
    }
    return true;
}

unsafe fn transfer_fields(assets: *mut ClipAssets, parent: *mut Json, group: i32) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(parent) {
            {
                let field: *mut Json = at(parent, i);
                let key: *mut i8 = if !(*field).key.is_null() {
                    (*field).key
                } else {
                    c"".as_ptr().cast_mut()
                };
                if (*field).kind == ARRAY || (*field).kind == OBJECT {
                    let mut next: i32 = group;
                    if strcmp(key, c"mat".as_ptr().cast_mut()) == 0
                        || strcmp(key, c"materials".as_ptr().cast_mut()) == 0
                    {
                        next = FINISH;
                    } else if strcmp(key, c"layerMap".as_ptr().cast_mut()) == 0 {
                        next = LAYER;
                    }
                    if !transfer_fields(assets, field, next) {
                        return false;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*str(field)) == 0 || (*key) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut kind: i32 = group;
                let mut prefix: *mut i8 = c"".as_ptr().cast_mut();
                if group == ASSET_COUNT {
                    if strcmp(key, c"material".as_ptr().cast_mut()) == 0
                        || strcmp(key, c"finish".as_ptr().cast_mut()) == 0
                        || strcmp(key, c"ceiling".as_ptr().cast_mut()) == 0
                        || strcmp(key, c"floor".as_ptr().cast_mut()) == 0
                        || !strstr(key, c"Material".as_ptr().cast_mut()).is_null()
                    {
                        kind = FINISH;
                    } else if strcmp(key, c"imageId".as_ptr().cast_mut()) == 0 {
                        kind = PICTURE;
                    } else if strcmp(key, c"texture".as_ptr().cast_mut()) == 0 {
                        kind = PICTURE;
                        prefix = c"asset:".as_ptr().cast_mut();
                    } else if strcmp(key, c"typeId".as_ptr().cast_mut()) == 0
                        || strcmp(key, c"lowerTypeId".as_ptr().cast_mut()) == 0
                    {
                        kind = ASSEMBLY;
                    } else if strcmp(key, c"layer".as_ptr().cast_mut()) == 0 {
                        kind = LAYER;
                    } else if strcmp(key, c"style".as_ptr().cast_mut()) == 0
                        && (is(
                            parent,
                            c"kind".as_ptr().cast_mut(),
                            c"text".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        kind = STYLE;
                    } else if strcmp(key, c"type".as_ptr().cast_mut()) == 0
                        && ((is(
                            parent,
                            c"kind".as_ptr().cast_mut(),
                            c"note".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                            || (is(
                                parent,
                                c"kind".as_ptr().cast_mut(),
                                c"note-schedule".as_ptr().cast_mut(),
                            ) as i32)
                                != 0)
                    {
                        kind = NOTE_TYPE;
                    } else {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                if kind == LAYER {
                    prefix = c"user:".as_ptr().cast_mut();
                } else if kind == FINISH
                    && strncmp(str(field), c"asset:".as_ptr().cast_mut(), 6usize) == 0
                {
                    kind = PICTURE;
                    prefix = c"asset:".as_ptr().cast_mut();
                }
                if !link_asset(assets, parent, key, kind, prefix) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn transfer_assets(dest: *mut Json, source: *mut Json, paste: bool) -> bool {
    let clip: *mut Json = if (paste as i32) != 0 { source } else { dest };
    let mut assets: ClipAssets = ClipAssets {
        source: source,
        dest: dest,
        paste: paste,
        external: (paste as i32) != 0
            && num(clip, c"instance".as_ptr().cast_mut()) != (app.doc.instance as f64),
        ..zeroed()
    };
    {
        let mut k: i32 = 0;
        while k < ASSET_COUNT {
            (*(&raw mut assets.mapped as *mut *mut Json).offset(k as isize)) = node(OBJECT);
            k += 1;
        }
    }
    let mut ok: bool = (transfer_fields(
        &raw mut assets,
        get(clip, c"materials".as_ptr().cast_mut()),
        FINISH,
    ) as i32)
        != 0
        && (transfer_fields(
            &raw mut assets,
            get(clip, c"objectLayers".as_ptr().cast_mut()),
            LAYER,
        ) as i32)
            != 0;
    {
        let mut g: i32 = 0;
        while ((ok as i32) != 0 && g < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32))
        {
            {
                let items: *mut Json =
                    get(clip, *(&raw mut groups as *mut *mut i8).offset(g as isize));
                ok = transfer_fields(&raw mut assets, items, ASSET_COUNT);
                let block: bool = strcmp(
                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                    c"cadBlocks".as_ptr().cast_mut(),
                ) == 0;
                if (block as i32) != 0
                    || strcmp(
                        *(&raw mut groups as *mut *mut i8).offset(g as isize),
                        c"cadImports".as_ptr().cast_mut(),
                    ) == 0
                {
                    {
                        let mut i: i32 = 0;
                        while ((ok as i32) != 0 && i < count(items)) {
                            ok = link_asset(
                                &raw mut assets,
                                at(items, i),
                                if (block as i32) != 0 {
                                    c"def".as_ptr().cast_mut()
                                } else {
                                    c"src".as_ptr().cast_mut()
                                },
                                if (block as i32) != 0 { BLOCK } else { DRAWING },
                                c"".as_ptr().cast_mut(),
                            );
                            i += 1;
                        }
                    }
                }
            }
            g += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < ASSET_COUNT {
            drop(*(&raw mut assets.mapped as *mut *mut Json).offset(k as isize));
            k += 1;
        }
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn selection_clip(cutting: bool) -> *mut Json {
    let clip: *mut Json = node(OBJECT);
    let p: *mut Json = plan();
    put(clip, c"materials".as_ptr().cast_mut(), node(OBJECT));
    setnum(
        clip,
        c"instance".as_ptr().cast_mut(),
        app.doc.instance as f64,
    );
    {
        let mut g: i32 = 0;
        'cycle1: while (g < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json =
                    property(p, *(&raw mut groups as *mut *mut i8).offset(g as isize));
                let out: *mut Json = put(
                    clip,
                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                    node(ARRAY),
                );
                if strcmp(
                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                    c"wires".as_ptr().cast_mut(),
                ) == 0
                {
                    {
                        g += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            let mut take: bool = (selected(o) as i32) != 0
                                && get(o, c"dormerId".as_ptr().cast_mut()).is_null();
                            if (inserted_item(o) as i32) != 0
                                && (*id(get(o, c"host".as_ptr().cast_mut())) as i32) != 0
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"objects".as_ptr().cast_mut()),
                                            id(get(o, c"host".as_ptr().cast_mut())),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"framingMembers".as_ptr().cast_mut(),
                            ) == 0
                                && strncmp(
                                    text(o, c"owner".as_ptr().cast_mut()),
                                    c"wall:".as_ptr().cast_mut(),
                                    5usize,
                                ) == 0
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"walls".as_ptr().cast_mut()),
                                            text(o, c"owner".as_ptr().cast_mut()).offset(5isize),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"wallRegions".as_ptr().cast_mut(),
                            ) == 0
                            {
                                take = selected(host(p, o));
                            } else if !get(o, c"wallId".as_ptr().cast_mut()).is_null() {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32) | (selected(host(p, o)) as i32)) != 0;
                                    *place
                                };
                            }
                            if (cutting as i32) != 0
                                && !get(o, c"elecWall".as_ptr().cast_mut()).is_null()
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"walls".as_ptr().cast_mut()),
                                            text(
                                                get(o, c"elecWall".as_ptr().cast_mut()),
                                                c"wall".as_ptr().cast_mut(),
                                            ),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if (cutting as i32) != 0
                                && (strcmp(
                                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                    c"dormers".as_ptr().cast_mut(),
                                ) == 0
                                    || strcmp(
                                        *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                        c"skylights".as_ptr().cast_mut(),
                                    ) == 0)
                                && (*text(o, c"planeId".as_ptr().cast_mut()) as i32) != 0
                            {
                                {
                                    let place = &raw mut take;
                                    *place = ((*place as i32)
                                        | (selected(find_id(
                                            get(p, c"roofPlanes".as_ptr().cast_mut()),
                                            text(o, c"planeId".as_ptr().cast_mut()),
                                        )) as i32))
                                        != 0;
                                    *place
                                };
                            }
                            if !take {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            push(out, copy(o));
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"openings".as_ptr().cast_mut(),
                            ) == 0
                                && !host(p, o).is_null()
                            {
                                setpt(
                                    ensure(clip, c"openingCenters".as_ptr().cast_mut(), OBJECT),
                                    id(o),
                                    along(host(p, o), num(o, c"offset".as_ptr().cast_mut())),
                                );
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"roofPlanes".as_ptr().cast_mut(),
                            ) == 0
                            {
                                setnum(
                                    ensure(clip, c"roofElevations".as_ptr().cast_mut(), OBJECT),
                                    id(o),
                                    num(
                                        find_id(
                                            get(p, c"levels".as_ptr().cast_mut()),
                                            text(o, c"levelId".as_ptr().cast_mut()),
                                        ),
                                        c"elevation".as_ptr().cast_mut(),
                                    ),
                                );
                            }
                            clip_appearance(
                                clip,
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                o,
                                o,
                            );
                        }
                        i += 1;
                    }
                }
            }
            g += 1;
        }
    }
    clip_devices(clip, p, cutting);
    copy_room_walls(clip);
    if cutting {
        setbool(clip, c"cut".as_ptr().cast_mut(), true);
    } else {
        prepare_ifc_copies(clip, null_mut::<Json>());
    }
    if !transfer_assets(clip, p, false) {
        drop(clip);
        notice(wide_ptr!(
            "Some definitions are missing or the selection exceeds a plan resource limit."
        ));
        return null_mut::<Json>();
    }
    if !app.preview_member.is_null() && (selected(app.preview_member) as i32) != 0 {
        push(
            ensure(clip, c"framingMembers".as_ptr().cast_mut(), ARRAY),
            copy(app.preview_member),
        );
    }
    let mut total: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            total += count(get(
                clip,
                *(&raw mut groups as *mut *mut i8).offset(i as isize),
            ));
            i += 1;
        }
    }
    if (total > 0
        && total <= ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>()) as i32) + 1)
    {
        let payload: *mut i8 = encode(clip);
        if !payload.is_null() {
            free(payload as *mut c_void);
            return clip;
        }
        notice(wide_ptr!(
            "The selection and its definitions exceed the clipboard limit."
        ));
        drop(clip);
        return null_mut::<Json>();
    }
    if total > 0 {
        notice(wide_ptr!(
            "The selection with its attached items exceeds 4,096 objects."
        ));
    }
    drop(clip);
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn clear_clipboard() {
    drop(app.clipboard);
    app.clipboard = null_mut::<Json>();
    free(app.paste.points as *mut c_void);
    app.paste = zeroed::<PasteOutline>();
}

#[no_mangle]
pub unsafe extern "C" fn copy_selection(cutting: bool) -> bool {
    let clip: *mut Json = selection_clip(cutting);
    if clip.is_null() {
        return false;
    }
    clear_clipboard();
    app.clipboard = clip;
    trace_clipboard(&raw mut app.paste);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn object_group_name(index: i32) -> *mut i8 {
    return (if (index >= 0 && index < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32))
    {
        (*(&raw mut groups as *mut *mut i8).offset(index as isize))
    } else {
        null_mut::<i8>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn erase_group_item(group: *mut i8, o: *mut Json) {
    if strcmp(group, c"roofPlanes".as_ptr().cast_mut()) == 0 {
        if flag(o, c"auto".as_ptr().cast_mut()) {
            setbool(settings(plan()), c"autoRoof".as_ptr().cast_mut(), false);
        }
        let mut keys: [*mut i8; 2] = [
            c"dormers".as_ptr().cast_mut(),
            c"skylights".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let items: *mut Json =
                        get(plan(), *(&raw mut keys as *mut *mut i8).offset(k as isize));
                    {
                        let mut j: i32 = count(items) - 1;
                        while j >= 0 {
                            if is(at(items, j), c"planeId".as_ptr().cast_mut(), id(o)) {
                                erase(plan(), at(items, j));
                            }
                            j -= 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    erase(plan(), o);
}

#[no_mangle]
pub unsafe extern "C" fn erase_selection() {
    let shadows: *mut Json = get(plan(), c"sunShadows".as_ptr().cast_mut());
    {
        let mut i: i32 = count(shadows) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(shadows, i);
                if selected(o) {
                    toggle_selection(o);
                    remove_at(shadows, i);
                }
            }
            i -= 1;
        }
    }
    let label: *mut Json = living_label();
    if (selected(label) as i32) != 0 && !item_locked(label) {
        setbool(label, c"hidden".as_ptr().cast_mut(), true);
    }
    {
        let mut g: i32 = (((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32) - 1);
        while g >= 0 {
            {
                let a: *mut Json = property(
                    plan(),
                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                );
                {
                    let mut i: i32 = count(a) - 1;
                    'cycle3: while i >= 0 {
                        {
                            let o: *mut Json = at(a, i);
                            if o.is_null() || !selected(o) {
                                {
                                    i -= 1;
                                    continue 'cycle3;
                                }
                            }
                            toggle_selection(o);
                            erase_group_item(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                o,
                            );
                        }
                        i -= 1;
                    }
                }
            }
            g -= 1;
        }
    }
    if selected(get(plan(), c"terrain".as_ptr().cast_mut())) {
        unset(
            get(plan(), c"materials".as_ptr().cast_mut()),
            c"terrain:surface".as_ptr().cast_mut(),
        );
        unset(
            get(plan(), c"materials".as_ptr().cast_mut()),
            c"terrain:skirt".as_ptr().cast_mut(),
        );
        unset(plan(), c"terrain".as_ptr().cast_mut());
    }
    select_one(null_mut::<Json>());
}

unsafe fn existing_room(tag: *mut Json, delta: V) -> *mut Json {
    let pos: V = add(pt(tag, c"at".as_ptr().cast_mut()), delta);
    let tags: *mut Json = get(plan(), c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            {
                let o: *mut Json = at(tags, i);
                if ((here(o) as i32) != 0 && dist(pt(o, c"at".as_ptr().cast_mut()), pos) < 0.5f64) {
                    return o;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn paste_selection(delta: V) -> bool {
    if ((flag(app.clipboard, c"roomOnly".as_ptr().cast_mut()) as i32) != 0
        && length(delta) < 0.5f64)
    {
        let tags: *mut Json = get(app.clipboard, c"roomTags".as_ptr().cast_mut());
        let mut same: bool = count(tags) > 0;
        {
            let mut i: i32 = 0;
            while i < count(tags) {
                {
                    let o: *mut Json = at(tags, i);
                    if !here(o) || !is(existing_room(o, delta), c"id".as_ptr().cast_mut(), id(o)) {
                        same = false;
                    }
                }
                i += 1;
            }
        }
        if same {
            select_one(null_mut::<Json>());
            {
                let mut i: i32 = 0;
                while i < count(tags) {
                    toggle_selection(existing_room(at(tags, i), delta));
                    i += 1;
                }
            }
            return true;
        }
    }
    if !paste_entities(delta, true) {
        return false;
    }
    merge_pasted_walls();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn paste_copy(delta: V) -> bool {
    return paste_entities(delta, false);
}

unsafe fn wire_end(clip: *mut Json, items: *mut Json, key: *mut i8) -> *mut i8 {
    let replacement: *mut i8 = text(items, key);
    if (*replacement) != 0 {
        return replacement;
    }
    if num(clip, c"instance".as_ptr().cast_mut()) != (app.doc.instance as f64)
        || !flag(get(clip, c"externalDevices".as_ptr().cast_mut()), key)
    {
        return c"".as_ptr().cast_mut();
    }
    let o: *mut Json = find_id(get(plan(), c"objects".as_ptr().cast_mut()), key);
    return if (here(o) as i32) != 0 && (device_connectable(o) as i32) != 0 {
        key
    } else {
        c"".as_ptr().cast_mut()
    };
}

unsafe fn paste_entities(delta: V, reuse_rooms: bool) -> bool {
    let p: *mut Json = plan();
    let mut clip: *mut Json = app.clipboard;
    let map: *mut Json = node(OBJECT);
    let typed: *mut Json = node(OBJECT);
    let walls: *mut Json = ensure(typed, c"walls".as_ptr().cast_mut(), OBJECT);
    let items: *mut Json = ensure(typed, c"objects".as_ptr().cast_mut(), OBJECT);
    let planes: *mut Json = ensure(typed, c"roofPlanes".as_ptr().cast_mut(), OBJECT);
    let openings: *mut Json = ensure(typed, c"openings".as_ptr().cast_mut(), OBJECT);
    select_one(null_mut::<Json>());
    let same_plan: bool = num(clip, c"instance".as_ptr().cast_mut()) == (app.doc.instance as f64);
    let working: *mut Json = (if (same_plan as i32) != 0 && !flag(clip, c"cut".as_ptr().cast_mut())
    {
        null_mut::<Json>()
    } else {
        copy(clip)
    });
    if !working.is_null() {
        clip = working;
        if flag(clip, c"cut".as_ptr().cast_mut()) {
            prepare_ifc_copies(
                clip,
                (if (same_plan as i32) != 0 {
                    p
                } else {
                    null_mut::<Json>()
                }),
            );
        }
    }
    let mut ok: bool = transfer_assets(p, clip, true);
    {
        let mut g: i32 = 0;
        while (g < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32) && (ok as i32) != 0)
        {
            {
                let src: *mut Json =
                    get(clip, *(&raw mut groups as *mut *mut i8).offset(g as isize));
                let ids: *mut Json = ensure(
                    typed,
                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                    OBJECT,
                );
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(src) {
                        {
                            let o: *mut Json = at(src, i);
                            let mut from: *mut i8 = null_mut::<i8>();
                            let mut to: *mut i8 = null_mut::<i8>();
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"wires".as_ptr().cast_mut(),
                            ) == 0
                            {
                                from = wire_end(clip, items, text(o, c"from".as_ptr().cast_mut()));
                                to = wire_end(clip, items, text(o, c"to".as_ptr().cast_mut()));
                                if (*from) == 0 || (*to) == 0 {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            if (reuse_rooms as i32) != 0
                                && strcmp(
                                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                    c"roomTags".as_ptr().cast_mut(),
                                ) == 0
                            {
                                let existing: *mut Json = existing_room(o, delta);
                                if !existing.is_null() {
                                    setstr(ids, id(o), id(existing));
                                    if !selected(existing) && !toggle_selection(existing) {
                                        ok = false;
                                        break 'cycle2;
                                    }
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            let c: *mut Json = (if strncmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"terrain.".as_ptr().cast_mut(),
                                8usize,
                            ) == 0
                            {
                                create(
                                    terrain_edit(),
                                    (*(&raw mut groups as *mut *mut i8).offset(g as isize))
                                        .offset(8isize),
                                    null_mut::<i8>(),
                                )
                            } else {
                                create(
                                    p,
                                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                    if !get(o, c"levelId".as_ptr().cast_mut()).is_null() {
                                        level_id()
                                    } else {
                                        null_mut::<i8>()
                                    },
                                )
                            });
                            setstr(map, id(o), id(c));
                            setstr(ids, id(o), id(c));
                            {
                                let mut k: i32 = 0;
                                while k < count(o) {
                                    {
                                        let a: *mut Json = at(o, k);
                                        if !(strcmp((*a).key, c"id".as_ptr().cast_mut()) == 0)
                                            && !(strcmp((*a).key, c"levelId".as_ptr().cast_mut())
                                                == 0)
                                        {
                                            put(c, (*a).key, copy(a));
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if !get(c, c"elecWall".as_ptr().cast_mut()).is_null() {
                                let mount: *mut Json = get(c, c"elecWall".as_ptr().cast_mut());
                                let wall: *mut i8 =
                                    text(walls, text(mount, c"wall".as_ptr().cast_mut()));
                                if (*wall) != 0 {
                                    setstr(mount, c"wall".as_ptr().cast_mut(), wall);
                                    setpt(
                                        mount,
                                        c"a".as_ptr().cast_mut(),
                                        add(pt(mount, c"a".as_ptr().cast_mut()), delta),
                                    );
                                    setpt(
                                        mount,
                                        c"b".as_ptr().cast_mut(),
                                        add(pt(mount, c"b".as_ptr().cast_mut()), delta),
                                    );
                                } else {
                                    unset(c, c"elecWall".as_ptr().cast_mut());
                                }
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"cameras".as_ptr().cast_mut(),
                            ) == 0
                            {
                                camera_paste(p, c, o);
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"sunAngles".as_ptr().cast_mut(),
                            ) == 0
                            {
                                setstr(
                                    c,
                                    c"levelId".as_ptr().cast_mut(),
                                    solar_level(p, floor_data()),
                                );
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"framingMembers".as_ptr().cast_mut(),
                            ) == 0
                            {
                                let owner: *mut i8 = text(o, c"owner".as_ptr().cast_mut());
                                let key: *mut i8 = strchr(owner, 58);
                                let owner_kind: i32 = group_id(owner);
                                let parents: *mut Json = if owner_kind == FRAME_WALL {
                                    walls
                                } else {
                                    (if owner_kind == FRAME_ROOF {
                                        planes
                                    } else {
                                        null_mut::<Json>()
                                    })
                                };
                                if !key.is_null() && !get(parents, key.offset(1isize)).is_null() {
                                    let mut buf: [i8; 512] = [0; 512];
                                    snprintf(
                                        &raw mut buf as *mut i8,
                                        size_of::<[i8; 512]>(),
                                        c"%s:%s".as_ptr().cast_mut(),
                                        frame_group(owner_kind),
                                        text(parents, key.offset(1isize)),
                                    );
                                    setstr(
                                        c,
                                        c"owner".as_ptr().cast_mut(),
                                        &raw mut buf as *mut i8,
                                    );
                                } else {
                                    unset(c, c"owner".as_ptr().cast_mut());
                                }
                                unset(c, c"planLevelId".as_ptr().cast_mut());
                                let old: *mut Json = find_id(
                                    get(p, c"levels".as_ptr().cast_mut()),
                                    text(o, c"levelId".as_ptr().cast_mut()),
                                );
                                let geometry: *mut Json = get(c, c"g".as_ptr().cast_mut());
                                let dy: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut())
                                    - num(old, c"elevation".as_ptr().cast_mut());
                                if count(geometry) >= 8 {
                                    update_number(at(geometry, 1), (*at(geometry, 1)).number + dy);
                                    update_number(at(geometry, 4), (*at(geometry, 4)).number + dy);
                                }
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"mepRuns".as_ptr().cast_mut(),
                            ) == 0
                            {
                                unset(c, c"auto".as_ptr().cast_mut());
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"roofPlanes".as_ptr().cast_mut(),
                            ) == 0
                            {
                                setbool(c, c"auto".as_ptr().cast_mut(), false);
                                unset(c, c"edited".as_ptr().cast_mut());
                                unset(c, c"dormerId".as_ptr().cast_mut());
                                unset(c, c"childCuts".as_ptr().cast_mut());
                                if get(o, c"childCuts".as_ptr().cast_mut()).is_null()
                                    && get(o, c"cutouts".as_ptr().cast_mut()).is_null()
                                    && count(get(o, c"holes".as_ptr().cast_mut())) != 0
                                {
                                    put(
                                        c,
                                        c"cutouts".as_ptr().cast_mut(),
                                        copy(get(o, c"holes".as_ptr().cast_mut())),
                                    );
                                }
                                unset(c, c"holes".as_ptr().cast_mut());
                                let old: *mut Json = find_id(
                                    get(p, c"levels".as_ptr().cast_mut()),
                                    text(o, c"levelId".as_ptr().cast_mut()),
                                );
                                setnum(
                                    c,
                                    c"baseHeight".as_ptr().cast_mut(),
                                    (num(c, c"baseHeight".as_ptr().cast_mut())
                                        + num(floor_data(), c"elevation".as_ptr().cast_mut()))
                                        - number(
                                            get(clip, c"roofElevations".as_ptr().cast_mut()),
                                            id(o),
                                            num(old, c"elevation".as_ptr().cast_mut()),
                                        ),
                                );
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"gableLines".as_ptr().cast_mut(),
                            ) == 0
                            {
                                relink_gable(c, openings);
                            }
                            if !get(c, c"planeId".as_ptr().cast_mut()).is_null()
                                && !get(planes, text(c, c"planeId".as_ptr().cast_mut())).is_null()
                            {
                                setstr(
                                    c,
                                    c"planeId".as_ptr().cast_mut(),
                                    text(planes, text(c, c"planeId".as_ptr().cast_mut())),
                                );
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"wallRegions".as_ptr().cast_mut(),
                            ) == 0
                            {
                                {
                                    let mut end: i32 = 0;
                                    while end < 2 {
                                        {
                                            let stop: *mut Json = get(
                                                c,
                                                if end != 0 {
                                                    c"to".as_ptr().cast_mut()
                                                } else {
                                                    c"from".as_ptr().cast_mut()
                                                },
                                            );
                                            let stem: *mut i8 = text(
                                                walls,
                                                text(stop, c"stem".as_ptr().cast_mut()),
                                            );
                                            if (*stem) != 0 {
                                                setstr(stop, c"stem".as_ptr().cast_mut(), stem);
                                            } else {
                                                unset(stop, c"stem".as_ptr().cast_mut());
                                                unset(stop, c"end".as_ptr().cast_mut());
                                            }
                                        }
                                        end += 1;
                                    }
                                }
                            }
                            if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"dimensions".as_ptr().cast_mut(),
                            ) == 0
                            {
                                dim_detach_auto(c);
                                translate_body(c, delta);
                            } else if (!get(c, c"n".as_ptr().cast_mut()).is_null()
                                || !get(c, c"at".as_ptr().cast_mut()).is_null())
                                && !get(c, c"wallId".as_ptr().cast_mut()).is_null()
                            {
                                let new_host: *mut i8 =
                                    text(walls, text(c, c"wallId".as_ptr().cast_mut()));
                                if (*new_host) != 0 {
                                    setstr(c, c"wallId".as_ptr().cast_mut(), new_host);
                                } else {
                                    unset(c, c"wallId".as_ptr().cast_mut());
                                }
                                translate_body(c, delta);
                            } else if !get(c, c"wallId".as_ptr().cast_mut()).is_null() {
                                let new_host: *mut i8 =
                                    text(walls, text(c, c"wallId".as_ptr().cast_mut()));
                                if (*new_host) != 0 {
                                    setstr(c, c"wallId".as_ptr().cast_mut(), new_host);
                                } else if strcmp(
                                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                    c"openings".as_ptr().cast_mut(),
                                ) == 0
                                {
                                    let centers: *mut Json =
                                        get(clip, c"openingCenters".as_ptr().cast_mut());
                                    ok = !get(centers, id(o)).is_null()
                                        && (move_opening(c, add(pt(centers, id(o)), delta), true)
                                            as i32)
                                            != 0;
                                } else {
                                    ok = (here(host(p, c)) as i32) != 0
                                        && (translate(c, delta, 0, v(0.0f64, 0.0f64)) as i32) != 0;
                                }
                            } else if !from.is_null() && !to.is_null() {
                                setstr(c, c"from".as_ptr().cast_mut(), from);
                                setstr(c, c"to".as_ptr().cast_mut(), to);
                            } else if strcmp(
                                *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                c"walls".as_ptr().cast_mut(),
                            ) == 0
                            {
                                setpt(
                                    c,
                                    c"a".as_ptr().cast_mut(),
                                    add(pt(c, c"a".as_ptr().cast_mut()), delta),
                                );
                                setpt(
                                    c,
                                    c"b".as_ptr().cast_mut(),
                                    add(pt(c, c"b".as_ptr().cast_mut()), delta),
                                );
                                let curve: *mut Json = get(c, c"curve".as_ptr().cast_mut());
                                if !curve.is_null() {
                                    let mut key: [i8; 512] = [0; 512];
                                    snprintf(
                                        &raw mut key as *mut i8,
                                        size_of::<[i8; 512]>(),
                                        c"curve:%s".as_ptr().cast_mut(),
                                        id(curve),
                                    );
                                    if get(map, &raw mut key as *mut i8).is_null() {
                                        setstr(map, &raw mut key as *mut i8, id(c));
                                    }
                                    setstr(
                                        curve,
                                        c"id".as_ptr().cast_mut(),
                                        text(map, &raw mut key as *mut i8),
                                    );
                                    setnum(
                                        curve,
                                        c"cx".as_ptr().cast_mut(),
                                        num(curve, c"cx".as_ptr().cast_mut()) + delta.x,
                                    );
                                    setnum(
                                        curve,
                                        c"cy".as_ptr().cast_mut(),
                                        num(curve, c"cy".as_ptr().cast_mut()) + delta.y,
                                    );
                                }
                            } else if find_id(get(p, c"roomTags".as_ptr().cast_mut()), id(c)) == c {
                                translate_body(c, delta);
                            } else {
                                ok = translate(c, delta, 0, v(0.0f64, 0.0f64));
                            }
                            let layer: *mut i8 = text(
                                get(
                                    get(clip, c"objectLayers".as_ptr().cast_mut()),
                                    *(&raw mut groups as *mut *mut i8).offset(g as isize),
                                ),
                                id(o),
                            );
                            if (*layer) != 0 {
                                assign_layer(c, layer);
                            }
                            if !ok || !toggle_selection(c) {
                                ok = false;
                                break 'cycle2;
                            }
                        }
                        i += 1;
                    }
                }
            }
            g += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle5: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let h: *mut Json = get(o, c"host".as_ptr().cast_mut());
                if is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) {
                    let target: *mut Json = get(o, c"target".as_ptr().cast_mut());
                    let type_: *mut i8 = text(target, c"type".as_ptr().cast_mut());
                    let mut links: *mut Json = (if (*type_ as i32) != 0 {
                        null_mut::<Json>()
                    } else {
                        map
                    });
                    {
                        let mut j: i32 = 0;
                        'cycle6: while ((*type_ as i32) != 0
                            && j < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32))
                        {
                            {
                                let group: *mut i8 =
                                    *(&raw mut groups as *mut *mut i8).offset(j as isize);
                                if strcmp(type_, entity_type(group)) == 0
                                    || strcmp(type_, group) == 0
                                    || (strcmp(type_, c"mepRun".as_ptr().cast_mut()) == 0
                                        && strcmp(group, c"mepRuns".as_ptr().cast_mut()) == 0)
                                {
                                    links = get(typed, group);
                                    break 'cycle6;
                                }
                            }
                            j += 1;
                        }
                    }
                    let replacement: *mut i8 = text(links, id(target));
                    if (*replacement) != 0 {
                        setstr(target, c"id".as_ptr().cast_mut(), replacement);
                    }
                }
                if !get(o, c"anchors".as_ptr().cast_mut()).is_null()
                    && strcmp(entity_group(p, o), c"dimensions".as_ptr().cast_mut()) == 0
                {
                    {
                        let mut j: i32 = count(get(o, c"anchors".as_ptr().cast_mut())) - 1;
                        'cycle7: while j >= 0 {
                            {
                                let a: *mut Json = at(get(o, c"anchors".as_ptr().cast_mut()), j);
                                if a.is_null() || (*a).kind != OBJECT {
                                    {
                                        j -= 1;
                                        continue 'cycle7;
                                    }
                                }
                                let key: *mut i8 = if !get(a, c"w".as_ptr().cast_mut()).is_null() {
                                    c"w".as_ptr().cast_mut()
                                } else {
                                    (if !get(a, c"o".as_ptr().cast_mut()).is_null() {
                                        c"o".as_ptr().cast_mut()
                                    } else {
                                        c"id".as_ptr().cast_mut()
                                    })
                                };
                                let links: *mut Json = if !get(a, c"w".as_ptr().cast_mut())
                                    .is_null()
                                {
                                    walls
                                } else {
                                    (if (is(a, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut())
                                        as i32)
                                        != 0
                                    {
                                        items
                                    } else {
                                        (if (is(
                                            a,
                                            c"k".as_ptr().cast_mut(),
                                            c"open".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0
                                        {
                                            openings
                                        } else {
                                            (if (is(
                                                a,
                                                c"k".as_ptr().cast_mut(),
                                                c"cad".as_ptr().cast_mut(),
                                            )
                                                as i32)
                                                != 0
                                            {
                                                get(typed, c"cadShapes".as_ptr().cast_mut())
                                            } else {
                                                map
                                            })
                                        })
                                    })
                                };
                                let replacement: *mut i8 = text(links, text(a, key));
                                if (*replacement) != 0 {
                                    setstr(a, key, replacement);
                                } else {
                                    dim_set_option(
                                        o,
                                        c"anchors".as_ptr().cast_mut(),
                                        j,
                                        null_mut::<Json>(),
                                    );
                                }
                            }
                            j -= 1;
                        }
                    }
                }
                if (*id(h)) == 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                let new_id: *mut i8 = text(items, id(h));
                if (*new_id) != 0 {
                    setstr(h, c"id".as_ptr().cast_mut(), new_id);
                    setxy(h, xy(o));
                } else {
                    unset(o, c"host".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    let materials: *mut Json = get(clip, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle8: while i < count(materials) {
            {
                let m: *mut Json = at(materials, i);
                if (*m).key.is_null() {
                    {
                        i += 1;
                        continue 'cycle8;
                    }
                }
                let mut owners: [*mut i8; 40] = [null_mut::<i8>(); 40];
                let mut n: i32 = 0;
                let mut prefix: usize = 0usize;
                {
                    let mut j: i32 = 0;
                    while j < count(typed) {
                        {
                            let links: *mut Json = at(typed, j);
                            {
                                let mut k: i32 = 0;
                                'cycle10: while k < count(links) {
                                    {
                                        let a: *mut Json = at(links, k);
                                        let len: usize = strlen((*a).key);
                                        if (len == 0
                                            || len < prefix
                                            || strncmp((*a).key, (*m).key, len) != 0
                                            || (*(*m).key.offset(len as isize) as i32) != 58)
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle10;
                                            }
                                        }
                                        if len > prefix {
                                            n = 0;
                                            prefix = len;
                                        }
                                        (*(&raw mut owners as *mut *mut i8).offset({
                                            let place = &raw mut n;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) = str(a);
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                let tail: *mut i8 = (*m).key.offset(prefix as isize);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let size: usize = strlen(tail)
                                + strlen(*(&raw mut owners as *mut *mut i8).offset(j as isize))
                                + 1usize;
                            let key: *mut i8 = (resize(null_mut::<c_void>(), size) as *mut i8);
                            snprintf(
                                key,
                                size,
                                c"%s%s".as_ptr().cast_mut(),
                                *(&raw mut owners as *mut *mut i8).offset(j as isize),
                                tail,
                            );
                            put(get(p, c"materials".as_ptr().cast_mut()), key, copy(m));
                            free(key as *mut c_void);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if (ok as i32) != 0 && num(clip, c"instance".as_ptr().cast_mut()) == (app.doc.instance as f64) {
        paste_light_states(p, clip, items);
    }
    drop(working);
    drop(typed);
    drop(map);
    if !ok {
        select_one(null_mut::<Json>());
    }
    return ok;
}
