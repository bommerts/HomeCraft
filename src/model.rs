use crate::*;
static mut collections: [*mut i8; 40] = unsafe {
    [
        c"levels".as_ptr().cast_mut(),
        c"walls".as_ptr().cast_mut(),
        c"openings".as_ptr().cast_mut(),
        c"roomTags".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
        c"cadShapes".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"cameras".as_ptr().cast_mut(),
        c"paved".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"wires".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"walkPaths".as_ptr().cast_mut(),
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
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
        c"cadBlocks".as_ptr().cast_mut(),
        c"cadBlockDefs".as_ptr().cast_mut(),
        c"sunAngles".as_ptr().cast_mut(),
        c"planSchedules".as_ptr().cast_mut(),
        c"cadImports".as_ptr().cast_mut(),
        c"layerSets".as_ptr().cast_mut(),
        c"textures".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn isolate_entities(p: *mut Json, ids: *mut Json) {
    {
        let mut k: i32 = 0;
        'cycle1: while (k < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            {
                let group: *mut i8 = *(&raw mut collections as *mut *mut i8).offset(k as isize);
                if strcmp(group, c"levels".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"cadBlockDefs".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"layerSets".as_ptr().cast_mut()) == 0
                    || strcmp(group, c"textures".as_ptr().cast_mut()) == 0
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let list: *mut Json = get(p, group);
                let mut n: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < count(list) {
                        {
                            let o: *mut Json = at(list, i);
                            if !get(ids, id(o)).is_null()
                                || (strcmp(group, c"openings".as_ptr().cast_mut()) == 0
                                    && (flag(ids, text(o, c"wallId".as_ptr().cast_mut())) as i32)
                                        != 0)
                                || (strcmp(group, c"roofPlanes".as_ptr().cast_mut()) == 0
                                    && !get(ids, text(o, c"dormerId".as_ptr().cast_mut()))
                                        .is_null())
                            {
                                (*(*list).child.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = o;
                            } else {
                                drop(o);
                            }
                        }
                        i += 1;
                    }
                }
                if !list.is_null() {
                    (*list).n = n;
                }
            }
            k += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn settings(p: *mut Json) -> *mut Json {
    return get(p, c"settings".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn host(p: *mut Json, o: *mut Json) -> *mut Json {
    return find_id(
        get(p, c"walls".as_ptr().cast_mut()),
        text(o, c"wallId".as_ptr().cast_mut()),
    );
}

unsafe fn defaults(obj: *mut Json, key: *mut i8, x: f64) {
    if get(obj, key).is_null() {
        setnum(obj, key, x);
    }
}

unsafe fn valid_point(j: *mut Json) -> bool {
    return !j.is_null()
        && (*j).kind == OBJECT
        && fabs(number(j, c"x".as_ptr().cast_mut(), 100000000.0f64)) < 10000000.0f64
        && fabs(number(j, c"y".as_ptr().cast_mut(), 100000000.0f64)) < 10000000.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn restack(p: *mut Json) {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut base: i32 = 0;
    while (base + 1 < count(a)
        && (is(
            at(a, base),
            c"kind".as_ptr().cast_mut(),
            c"basement".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        base += 1;
    }
    let floor: *mut Json = at(a, base);
    if !is(
        floor,
        c"kind".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
    ) {
        setstr(
            floor,
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        );
    }
    setnum(floor, c"elevation".as_ptr().cast_mut(), 0.0f64);
    {
        let mut i: i32 = base + 1;
        while i < count(a) {
            {
                let prev: *mut Json = at(a, i - 1);
                let l: *mut Json = at(a, i);
                setnum(
                    l,
                    c"elevation".as_ptr().cast_mut(),
                    num(prev, c"elevation".as_ptr().cast_mut())
                        + num(prev, c"height".as_ptr().cast_mut())
                        + num(l, c"floorThickness".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = base - 1;
        while i >= 0 {
            {
                let above: *mut Json = at(a, i + 1);
                let l: *mut Json = at(a, i);
                setnum(
                    l,
                    c"elevation".as_ptr().cast_mut(),
                    num(above, c"elevation".as_ptr().cast_mut())
                        - num(above, c"floorThickness".as_ptr().cast_mut())
                        - num(l, c"height".as_ptr().cast_mut()),
                );
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn assign_entity_id(obj: *mut Json, collection: *mut i8) {
    static mut serial: u32 = unsafe { 0 };
    let mut name: [i8; 64] = [0; 64];
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 64]>(),
        c"%c%llx-%x-%x".as_ptr().cast_mut(),
        *collection as i32,
        (time(null_mut::<i64>()) as u64),
        clock() as u32,
        {
            let place = &raw mut serial;
            *place += 1;
            *place
        },
    );
    setstr(obj, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn create(p: *mut Json, collection: *mut i8, level: *mut i8) -> *mut Json {
    let mut a: *mut Json = get(p, collection);
    if a.is_null() {
        a = put(p, collection, node(ARRAY));
    }
    let obj: *mut Json = push(a, node(OBJECT));
    assign_entity_id(obj, collection);
    if !level.is_null() {
        setstr(obj, c"levelId".as_ptr().cast_mut(), level);
    }
    return obj;
}

unsafe fn fill(obj: *mut Json, key: *mut i8, kind: i32) {
    if get(obj, key).is_null() {
        put(obj, key, node(kind));
    }
}

unsafe fn normalize_schedules(p: *mut Json) {
    let a: *mut Json = get(p, c"planSchedules".as_ptr().cast_mut());
    if !a.is_null() && (*a).kind != ARRAY {
        unset(p, c"planSchedules".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: i32 = count(a) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(a, i);
                if (*id(r)) == 0
                    || (*text(r, c"scheduleId".as_ptr().cast_mut())) == 0
                    || !valid_point(get(r, c"at".as_ptr().cast_mut()))
                    || find_id(
                        get(p, c"levels".as_ptr().cast_mut()),
                        text(r, c"levelId".as_ptr().cast_mut()),
                    )
                    .is_null()
                {
                    remove_at(a, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if num(r, c"size".as_ptr().cast_mut()) <= 0.0f64 {
                    setnum(r, c"size".as_ptr().cast_mut(), 6.0f64);
                }
            }
            i -= 1;
        }
    }
}

/* Keep the editable per-floor label independent of any particular room.
The position itself follows the footprint and need not be saved. */

unsafe fn normalize_living_labels(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if get(p, c"livingAreaLabels".as_ptr().cast_mut()).is_null()
        || (*get(p, c"livingAreaLabels".as_ptr().cast_mut())).kind != OBJECT
    {
        put(p, c"livingAreaLabels".as_ptr().cast_mut(), node(OBJECT));
    }
    let labels: *mut Json = get(p, c"livingAreaLabels".as_ptr().cast_mut());
    {
        let mut i: i32 = count(labels) - 1;
        while i >= 0 {
            if (*at(labels, i)).kind != OBJECT || find_id(levels, (*at(labels, i)).key).is_null() {
                remove_at(labels, i);
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            fill(labels, id(at(levels, i)), OBJECT);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn gable_covers(line: *mut Json, opening: *mut i8) -> bool {
    if opening.is_null() || (*opening) == 0 {
        return false;
    }
    if is(line, c"openingId".as_ptr().cast_mut(), opening) {
        return true;
    }
    let links: *mut Json = get(line, c"otherOpeningIds".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < count(links) {
            if strcmp(str(at(links, k)), opening) == 0 {
                return true;
            }
            k += 1;
        }
    }
    return false;
}

// An opening can belong to a shared gable. Promote a surviving member when
// the original opening disappears, including when pasting a partial group.

#[no_mangle]
pub unsafe extern "C" fn relink_gable(line: *mut Json, openings: *mut Json) -> bool {
    let more: *mut Json = get(line, c"otherOpeningIds".as_ptr().cast_mut());
    if more.is_null() && get(line, c"openingId".as_ptr().cast_mut()).is_null() {
        return true;
    }
    let paste: bool = !openings.is_null() && (*openings).kind == OBJECT;
    let old: *mut i8 = text(line, c"openingId".as_ptr().cast_mut());
    if more.is_null() && !paste {
        return (find_id(openings, old) != (null_mut::<c_void>() as *mut Json));
    }
    let mut first: *mut i8 = if (paste as i32) != 0 {
        text(openings, old)
    } else {
        id(find_id(openings, old))
    };
    let mut links: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(more) {
            {
                let key: *mut i8 = str(at(more, i));
                let next: *mut i8 = if (paste as i32) != 0 {
                    text(openings, key)
                } else {
                    id(find_id(openings, key))
                };
                if (*next) == 0 || strcmp(first, next) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*first) == 0 {
                    first = next;
                } else {
                    if links.is_null() {
                        links = node(ARRAY);
                    }
                    push(links, string_value(next));
                }
            }
            i += 1;
        }
    }
    if (*first) != 0 {
        setstr(line, c"openingId".as_ptr().cast_mut(), first);
    } else {
        unset(line, c"openingId".as_ptr().cast_mut());
    }
    if !links.is_null() {
        put(line, c"otherOpeningIds".as_ptr().cast_mut(), links);
    } else {
        unset(line, c"otherOpeningIds".as_ptr().cast_mut());
    }
    return (*first as i32) != 0;
}

unsafe fn prune_roof_links(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let openings: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut sets: [*mut i8; 4] = [
        c"gableLines".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let list: *mut Json = get(p, *(&raw mut sets as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = count(list) - 1;
                    while i >= 0 {
                        {
                            let o: *mut Json = at(list, i);
                            if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                                || (k == 0 && !relink_gable(o, openings))
                                || (k == 3 && count(get(o, c"outline".as_ptr().cast_mut())) < 3)
                            {
                                erase(p, o);
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn migrate(p: *mut Json) -> bool {
    if (num(p, c"version".as_ptr().cast_mut()) != 1.0f64
        && num(p, c"version".as_ptr().cast_mut()) != 2.0f64)
        || get(p, c"walls".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let old: bool = num(p, c"version".as_ptr().cast_mut()) == 1.0f64;
    let had_roof: bool =
        (get(p, c"roofPlanes".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    normalize_schedules(p);
    setnum(p, c"version".as_ptr().cast_mut(), 2.0f64);
    if (*text(p, c"ifcProjectId".as_ptr().cast_mut())) == 0 {
        assign_project_id(p);
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            {
                fill(
                    p,
                    *(&raw mut collections as *mut *mut i8).offset(i as isize),
                    ARRAY,
                );
                let a: *mut Json = get(
                    p,
                    *(&raw mut collections as *mut *mut i8).offset(i as isize),
                );
                if (*a).kind != ARRAY {
                    return false;
                }
                {
                    let mut k: i32 = 0;
                    while k < count(a) {
                        if (*at(a, k)).kind != OBJECT {
                            return false;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    fill(p, c"settings".as_ptr().cast_mut(), OBJECT);
    fill(p, c"materials".as_ptr().cast_mut(), OBJECT);
    fill(p, c"layers3d".as_ptr().cast_mut(), OBJECT);
    let s: *mut Json = settings(p);
    if (*s).kind != OBJECT {
        return false;
    }
    if get(s, c"autoRoof".as_ptr().cast_mut()).is_null() {
        setbool(s, c"autoRoof".as_ptr().cast_mut(), !old && !had_roof);
    }
    defaults(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64);
    defaults(s, c"roofThickness".as_ptr().cast_mut(), 8.75f64);
    defaults(s, c"eaveOverhang".as_ptr().cast_mut(), 18.0f64);
    defaults(s, c"gableOverhang".as_ptr().cast_mut(), 12.0f64);
    defaults(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64);
    defaults(s, c"fasciaHeight".as_ptr().cast_mut(), 7.25f64);
    if get(s, c"roofFraming".as_ptr().cast_mut()).is_null() {
        setstr(
            s,
            c"roofFraming".as_ptr().cast_mut(),
            c"rafters".as_ptr().cast_mut(),
        );
    }
    if get(s, c"roofMaterial".as_ptr().cast_mut()).is_null() {
        setstr(
            s,
            c"roofMaterial".as_ptr().cast_mut(),
            c"roof-shingle-charcoal".as_ptr().cast_mut(),
        );
    }
    if get(s, c"soffit".as_ptr().cast_mut()).is_null() {
        setstr(
            s,
            c"soffit".as_ptr().cast_mut(),
            c"boxed".as_ptr().cast_mut(),
        );
    }
    if get(s, c"gutters".as_ptr().cast_mut()).is_null() {
        setbool(s, c"gutters".as_ptr().cast_mut(), true);
    }
    defaults(s, c"exteriorWallThickness".as_ptr().cast_mut(), 6.0f64);
    defaults(s, c"interiorWallThickness".as_ptr().cast_mut(), 4.5f64);
    defaults(s, c"ceilingHeight".as_ptr().cast_mut(), 96.0f64);
    defaults(s, c"floorThickness".as_ptr().cast_mut(), 12.0f64);
    if !get(s, c"roomLabels".as_ptr().cast_mut()).is_null() {
        let labels: *mut Json = get(s, c"roomLabels".as_ptr().cast_mut());
        if num(labels, c"rev".as_ptr().cast_mut()) < 2.0f64 {
            unset(labels, c"unspecified".as_ptr().cast_mut());
        }
        setnum(labels, c"rev".as_ptr().cast_mut(), 2.0f64);
    }
    defaults(s, c"northAngle".as_ptr().cast_mut(), 0.0f64);
    defaults(s, c"latitude".as_ptr().cast_mut(), 39.1f64);
    defaults(s, c"longitude".as_ptr().cast_mut(), -94.6f64);
    fill(s, c"door".as_ptr().cast_mut(), OBJECT);
    fill(s, c"window".as_ptr().cast_mut(), OBJECT);
    normalize_plan_units(p);
    defaults(
        get(s, c"door".as_ptr().cast_mut()),
        c"width".as_ptr().cast_mut(),
        36.0f64,
    );
    defaults(
        get(s, c"door".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
        80.0f64,
    );
    defaults(
        get(s, c"window".as_ptr().cast_mut()),
        c"width".as_ptr().cast_mut(),
        36.0f64,
    );
    defaults(
        get(s, c"window".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
        48.0f64,
    );
    defaults(
        get(s, c"window".as_ptr().cast_mut()),
        c"sill".as_ptr().cast_mut(),
        32.0f64,
    );
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(levels) == 0 {
        push(levels, node(OBJECT));
    }
    if count(levels) > 256 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let mut buf: [i8; 48] = [0; 48];
                if (*id(l)) == 0 {
                    snprintf(
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 48]>(),
                        c"L%d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    setstr(l, c"id".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                }
                if find_id(levels, id(l)) != l {
                    return false;
                }
                if (*text(l, c"name".as_ptr().cast_mut())) == 0 {
                    snprintf(
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 48]>(),
                        c"Floor %d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    setstr(l, c"name".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                }
                defaults(
                    l,
                    c"height".as_ptr().cast_mut(),
                    num(s, c"ceilingHeight".as_ptr().cast_mut()),
                );
                defaults(
                    l,
                    c"floorThickness".as_ptr().cast_mut(),
                    num(s, c"floorThickness".as_ptr().cast_mut()),
                );
                if !is(
                    l,
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) {
                    setstr(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut());
                }
                if num(l, c"height".as_ptr().cast_mut()) <= 0.0f64
                    || num(l, c"height".as_ptr().cast_mut()) > 100000.0f64
                    || fabs(num(l, c"floorThickness".as_ptr().cast_mut())) > 100000.0f64
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    restack(p);
    let mut first: *mut i8 = id(at(levels, 0));
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(levels) {
            if is(
                at(levels, i),
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) {
                first = id(at(levels, i));
                break 'cycle4;
            }
            i += 1;
        }
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !valid_point(get(w, c"a".as_ptr().cast_mut()))
                    || !valid_point(get(w, c"b".as_ptr().cast_mut()))
                    || (*id(w)) == 0
                {
                    return false;
                }
                defaults(
                    w,
                    c"height".as_ptr().cast_mut(),
                    num(s, c"ceilingHeight".as_ptr().cast_mut()),
                );
                defaults(
                    w,
                    c"thickness".as_ptr().cast_mut(),
                    num(s, c"exteriorWallThickness".as_ptr().cast_mut()),
                );
                if num(w, c"height".as_ptr().cast_mut()) < 0.0f64
                    || num(w, c"height".as_ptr().cast_mut()) > 100000.0f64
                    || fabs(num(w, c"thickness".as_ptr().cast_mut())) > 100000.0f64
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 1;
        while i <= 4 {
            if i != 2 {
                let a: *mut Json = get(
                    p,
                    *(&raw mut collections as *mut *mut i8).offset(i as isize),
                );
                {
                    let mut j: i32 = 0;
                    while j < count(a) {
                        if (*text(at(a, j), c"levelId".as_ptr().cast_mut())) == 0 {
                            setstr(at(a, j), c"levelId".as_ptr().cast_mut(), first);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                defaults(o, c"sill".as_ptr().cast_mut(), 0.0f64);
                defaults(o, c"width".as_ptr().cast_mut(), 36.0f64);
                defaults(o, c"height".as_ptr().cast_mut(), 80.0f64);
                if (*text(o, c"kind".as_ptr().cast_mut())) == 0 {
                    setstr(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    if count(sets) == 0 {
        let l: *mut Json = push(sets, node(OBJECT));
        setstr(l, c"id".as_ptr().cast_mut(), c"working".as_ptr().cast_mut());
        setstr(
            l,
            c"name".as_ptr().cast_mut(),
            c"Working Plan".as_ptr().cast_mut(),
        );
    }
    if find_id(sets, text(p, c"activeLayerSet".as_ptr().cast_mut())).is_null() {
        setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(at(sets, 0)));
    }
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            fill(at(sets, i), c"overrides".as_ptr().cast_mut(), OBJECT);
            i += 1;
        }
    }
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                if !valid_point(get(r, c"baseB".as_ptr().cast_mut()))
                    && (valid_point(get(r, c"baseA".as_ptr().cast_mut())) as i32) != 0
                {
                    setpt(
                        r,
                        c"baseB".as_ptr().cast_mut(),
                        sub(
                            pt(r, c"baseA".as_ptr().cast_mut()),
                            perp(pt(r, c"up".as_ptr().cast_mut())),
                        ),
                    );
                }
                defaults(r, c"thickness".as_ptr().cast_mut(), 9.0f64);
                if (*text(r, c"levelId".as_ptr().cast_mut())) == 0 {
                    setstr(r, c"levelId".as_ptr().cast_mut(), first);
                }
            }
            i += 1;
        }
    }
    remove_duplicate_walls(p);
    normalize_wall_types(p, true, old);
    normalize_openings(p, true);
    prune_roof_links(p);
    normalize_decks(p, true);
    normalize_room_tags(p);
    normalize_foundation(p, old);
    if !sync_foundation(p, false) {
        return false;
    }
    if ((flag(s, c"autoRoof".as_ptr().cast_mut()) as i32) != 0
        && !rebuild_roofs(p, null_mut::<i8>(), null_mut::<bool>()))
    {
        setbool(s, c"autoRoof".as_ptr().cast_mut(), false);
    }
    if !refresh_children(p) {
        return false;
    }
    normalize_structure(p, true);
    normalize_stairs(p, true);
    normalize_frames(p, true);
    normalize_materials(p);
    normalize_cabinets(p);
    normalize_fixtures(p, true);
    normalize_plants(p);
    normalize_cad(p);
    normalize_imports(p, true);
    normalize_trim(p, true);
    normalize_electrical(p, true);
    normalize_mep(p, true);
    normalize_layout(p, true);
    normalize_dimensions(p, true);
    normalize_cameras(p, true);
    normalize_solar(p, true);
    normalize_render(p, true);
    site_normalize(p, true);
    normalize_living_labels(p);
    normalize_regions(p);
    prune_layers(p);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn entity_collection(group: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(
                *(&raw mut collections as *mut *mut i8).offset(i as isize),
                group,
            ) == 0
            {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn entity_group(p: *mut Json, item: *mut Json) -> *mut i8 {
    let mut position: i32 = 0;
    return entity_position(p, item, &raw mut position);
}

#[no_mangle]
pub unsafe extern "C" fn entity_position(
    p: *mut Json,
    item: *mut Json,
    index: *mut i32,
) -> *mut i8 {
    (*index) = -1i32;
    if item.is_null() {
        return c"".as_ptr().cast_mut();
    }
    if item == get(p, c"foundation".as_ptr().cast_mut())
        && (flag(item, c"built".as_ptr().cast_mut()) as i32) != 0
    {
        return c"foundation".as_ptr().cast_mut();
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(
                    p,
                    *(&raw mut collections as *mut *mut i8).offset(i as isize),
                );
                {
                    let mut j: i32 = 0;
                    while j < count(a) {
                        if at(a, j) == item {
                            (*index) = j;
                            return *(&raw mut collections as *mut *mut i8).offset(i as isize);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if t == item {
        return c"terrain".as_ptr().cast_mut();
    }
    let labels: *mut Json = get(p, c"livingAreaLabels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(labels) {
            if at(labels, i) == item {
                (*index) = i;
                return c"livingAreaLabels".as_ptr().cast_mut();
            }
            i += 1;
        }
    }
    let shadows: *mut Json = get(p, c"sunShadows".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(shadows) {
            if at(shadows, i) == item {
                (*index) = i;
                return c"sunShadows".as_ptr().cast_mut();
            }
            i += 1;
        }
    }
    let mut groups: [*mut i8; 4] = [
        c"points".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"modifiers".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(t, *(&raw mut groups as *mut *mut i8).offset(i as isize));
                {
                    let mut j: i32 = 0;
                    while j < count(a) {
                        if at(a, j) == item {
                            (*index) = j;
                            return *(&raw mut groups as *mut *mut i8).offset(i as isize);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return if (automatic_room(item) as i32) != 0 {
        c"roomTags".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn entity_type(group: *mut i8) -> *mut i8 {
    static mut names: [[*mut i8; 2]; 43] = unsafe {
        [
            [c"walls".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()],
            [
                c"livingAreaLabels".as_ptr().cast_mut(),
                c"living-area".as_ptr().cast_mut(),
            ],
            [
                c"openings".as_ptr().cast_mut(),
                c"opening".as_ptr().cast_mut(),
            ],
            [c"roomTags".as_ptr().cast_mut(), c"room".as_ptr().cast_mut()],
            [
                c"objects".as_ptr().cast_mut(),
                c"object".as_ptr().cast_mut(),
            ],
            [c"cadShapes".as_ptr().cast_mut(), c"cad".as_ptr().cast_mut()],
            [
                c"cadBlocks".as_ptr().cast_mut(),
                c"cad-block".as_ptr().cast_mut(),
            ],
            [
                c"cadImports".as_ptr().cast_mut(),
                c"cad-import".as_ptr().cast_mut(),
            ],
            [
                c"dimensions".as_ptr().cast_mut(),
                c"dimension".as_ptr().cast_mut(),
            ],
            [
                c"planSchedules".as_ptr().cast_mut(),
                c"plan-schedule".as_ptr().cast_mut(),
            ],
            [
                c"annotations".as_ptr().cast_mut(),
                c"annotation".as_ptr().cast_mut(),
            ],
            [c"stairs".as_ptr().cast_mut(), c"stair".as_ptr().cast_mut()],
            [
                c"roofPlanes".as_ptr().cast_mut(),
                c"roofPlane".as_ptr().cast_mut(),
            ],
            [
                c"skylights".as_ptr().cast_mut(),
                c"skylight".as_ptr().cast_mut(),
            ],
            [
                c"dormers".as_ptr().cast_mut(),
                c"dormer".as_ptr().cast_mut(),
            ],
            [
                c"gableLines".as_ptr().cast_mut(),
                c"gableLine".as_ptr().cast_mut(),
            ],
            [
                c"cameras".as_ptr().cast_mut(),
                c"camera".as_ptr().cast_mut(),
            ],
            [c"decks".as_ptr().cast_mut(), c"deck".as_ptr().cast_mut()],
            [
                c"countertops".as_ptr().cast_mut(),
                c"countertop".as_ptr().cast_mut(),
            ],
            [
                c"backsplashes".as_ptr().cast_mut(),
                c"backsplash".as_ptr().cast_mut(),
            ],
            [c"wires".as_ptr().cast_mut(), c"wire".as_ptr().cast_mut()],
            [c"beams".as_ptr().cast_mut(), c"beam".as_ptr().cast_mut()],
            [c"mepRuns".as_ptr().cast_mut(), c"run".as_ptr().cast_mut()],
            [
                c"walkPaths".as_ptr().cast_mut(),
                c"walkpath".as_ptr().cast_mut(),
            ],
            [
                c"wallRegions".as_ptr().cast_mut(),
                c"wall-region".as_ptr().cast_mut(),
            ],
            [
                c"framingLines".as_ptr().cast_mut(),
                c"framing-line".as_ptr().cast_mut(),
            ],
            [
                c"framingMembers".as_ptr().cast_mut(),
                c"framing-member".as_ptr().cast_mut(),
            ],
            [
                c"moldingPolylines".as_ptr().cast_mut(),
                c"molding-polyline".as_ptr().cast_mut(),
            ],
            [
                c"cornerTrims".as_ptr().cast_mut(),
                c"corner-trim".as_ptr().cast_mut(),
            ],
            [
                c"propertyLines".as_ptr().cast_mut(),
                c"property-line".as_ptr().cast_mut(),
            ],
            [
                c"terrainWalls".as_ptr().cast_mut(),
                c"terrain-wall".as_ptr().cast_mut(),
            ],
            [c"fences".as_ptr().cast_mut(), c"fence".as_ptr().cast_mut()],
            [
                c"points".as_ptr().cast_mut(),
                c"elev-point".as_ptr().cast_mut(),
            ],
            [
                c"lines".as_ptr().cast_mut(),
                c"elev-line".as_ptr().cast_mut(),
            ],
            [
                c"modifiers".as_ptr().cast_mut(),
                c"terrain-mod".as_ptr().cast_mut(),
            ],
            [
                c"breaks".as_ptr().cast_mut(),
                c"terrain-break".as_ptr().cast_mut(),
            ],
            [
                c"sunAngles".as_ptr().cast_mut(),
                c"sunangle".as_ptr().cast_mut(),
            ],
            [
                c"sunShadows".as_ptr().cast_mut(),
                c"sunshadow".as_ptr().cast_mut(),
            ],
            [c"slabs".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()],
            [c"piers".as_ptr().cast_mut(), c"pier".as_ptr().cast_mut()],
            [
                c"ceilingPlanes".as_ptr().cast_mut(),
                c"ceilingPlane".as_ptr().cast_mut(),
            ],
            [
                c"siteFeatures".as_ptr().cast_mut(),
                c"siteFeature".as_ptr().cast_mut(),
            ],
            [
                c"moldings".as_ptr().cast_mut(),
                c"molding".as_ptr().cast_mut(),
            ],
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[*mut i8; 2]; 43]>() / size_of::<[*mut i8; 2]>()) as i32)) {
            if strcmp(
                group,
                *((&raw mut names as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(0isize),
            ) == 0
            {
                return *((&raw mut names as *mut [*mut i8; 2]).offset(i as isize) as *mut *mut i8)
                    .offset(1isize);
            }
            i += 1;
        }
    }
    return group;
}

#[no_mangle]
pub unsafe extern "C" fn entity_kind(group: *mut i8, o: *mut Json) -> *mut i8 {
    if strcmp(group, c"annotations".as_ptr().cast_mut()) == 0 {
        if is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut()) {
            return c"north-arrow".as_ptr().cast_mut();
        }
        if is(o, c"kind".as_ptr().cast_mut(), c"cloud".as_ptr().cast_mut()) {
            return c"revision-cloud".as_ptr().cast_mut();
        }
        if (*text(o, c"kind".as_ptr().cast_mut())) != 0 {
            return text(o, c"kind".as_ptr().cast_mut());
        }
    }
    return entity_type(group);
}

/* Layer references are typed. A wall and a fixture imported with the same
identifier can still have separate layers. The identifier may contain ':'. */

unsafe fn type_prefix(key: *mut i8, type_: *mut i8) -> bool {
    let n: usize = strlen(type_);
    return strncmp(key, type_, n) == 0 && (*key.offset(n as isize) as i32) == 58;
}

unsafe fn layer_ref(p: *mut Json, entry: *mut Json, o: *mut Json, fallback: *mut i8) -> bool {
    let key: *mut i8 = (*entry).key;
    let sep: *mut i8 = if !key.is_null() {
        strchr(key, 58)
    } else {
        null_mut::<i8>()
    };
    if sep.is_null() || o.is_null() {
        return false;
    }
    let identifier: *mut i8 = if (*id(o) as i32) != 0 {
        id(o)
    } else {
        (*o).key
    };
    if identifier.is_null() || (*identifier) == 0 || !(strcmp(sep.offset(1isize), identifier) == 0)
    {
        return false;
    }
    let group: *mut i8 = entity_group(p, o);
    if (*group) == 0 {
        return false;
    }
    if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0
        && (type_prefix(key, c"room-label".as_ptr().cast_mut()) as i32) != 0
    {
        return fallback.is_null()
            || strcmp(fallback, c"room-labels".as_ptr().cast_mut()) == 0
            || strcmp(fallback, c"room-dims".as_ptr().cast_mut()) == 0;
    }
    return (type_prefix(key, entity_kind(group, o)) as i32) != 0
        || (type_prefix(key, group) as i32) != 0
        || (strcmp(group, c"mepRuns".as_ptr().cast_mut()) == 0
            && (type_prefix(key, c"mepRun".as_ptr().cast_mut()) as i32) != 0)
        || (strcmp(group, c"walkPaths".as_ptr().cast_mut()) == 0
            && (type_prefix(key, c"walkPath".as_ptr().cast_mut()) as i32) != 0)
        || (strcmp(group, c"annotations".as_ptr().cast_mut()) == 0
            && (type_prefix(key, c"annotation".as_ptr().cast_mut()) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn clear_layer(p: *mut Json, o: *mut Json) {
    let over: *mut Json = get(p, c"objectLayers".as_ptr().cast_mut());
    {
        let mut i: i32 = count(over) - 1;
        while i >= 0 {
            if layer_ref(p, at(over, i), o, null_mut::<i8>()) {
                remove_at(over, i);
            }
            i -= 1;
        }
    }
    if !over.is_null() && count(over) == 0 {
        unset(p, c"objectLayers".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn set_object_layer(p: *mut Json, o: *mut Json, layer: *mut i8) {
    if o.is_null() {
        return;
    }
    let group: *mut i8 = entity_group(p, o);
    let kind: *mut i8 = entity_kind(group, o);
    let identifier: *mut i8 = if strcmp(group, c"livingAreaLabels".as_ptr().cast_mut()) == 0
        || strcmp(group, c"sunShadows".as_ptr().cast_mut()) == 0
        || strcmp(group, c"terrain".as_ptr().cast_mut()) == 0
    {
        (*o).key
    } else {
        id(o)
    };
    if (*kind) == 0 || identifier.is_null() || (*identifier) == 0 {
        return;
    }
    let value: *mut i8 = (if !layer.is_null() && (*layer as i32) != 0 {
        _strdup(layer)
    } else {
        null_mut::<i8>()
    });
    clear_layer(p, o);
    if !value.is_null() {
        let n: usize = strlen(kind) + strlen(identifier) + 2usize;
        let key: *mut i8 = (resize(null_mut::<c_void>(), n) as *mut i8);
        snprintf(key, n, c"%s:%s".as_ptr().cast_mut(), kind, identifier);
        setstr(
            ensure(p, c"objectLayers".as_ptr().cast_mut(), OBJECT),
            key,
            value,
        );
        free(key as *mut c_void);
        free(value as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn object_layer(p: *mut Json, o: *mut Json, fallback: *mut i8) -> *mut i8 {
    let over: *mut Json = get(p, c"objectLayers".as_ptr().cast_mut());
    if !o.is_null() && count(over) != 0 {
        {
            let mut i: i32 = 0;
            while i < count(over) {
                {
                    let entry: *mut Json = at(over, i);
                    if (*str(entry) as i32) != 0 && (layer_ref(p, entry, o, fallback) as i32) != 0 {
                        return str(entry);
                    }
                }
                i += 1;
            }
        }
    }
    return fallback;
}

unsafe fn prune_layers(p: *mut Json) {
    let mut users: *mut Json = get(p, c"userLayers".as_ptr().cast_mut());
    let over: *mut Json = get(p, c"objectLayers".as_ptr().cast_mut());
    if !users.is_null() && ((*users).kind != ARRAY || count(users) == 0) {
        unset(p, c"userLayers".as_ptr().cast_mut());
        users = null_mut::<Json>();
    }
    if over.is_null() {
        return;
    }
    if (*over).kind != OBJECT {
        unset(p, c"objectLayers".as_ptr().cast_mut());
        return;
    }
    {
        let mut i: i32 = count(over) - 1;
        while i >= 0 {
            {
                let e: *mut Json = at(over, i);
                let layer: *mut i8 = str(e);
                let key: *mut i8 = (*e).key;
                let sep: *mut i8 = if !key.is_null() {
                    strchr(key, 58)
                } else {
                    null_mut::<i8>()
                };
                let mut gone: bool = (*layer) == 0
                    || sep.is_null()
                    || (*sep.offset(1isize)) == 0
                    || (strncmp(layer, c"user:".as_ptr().cast_mut(), 5usize) == 0
                        && find_id(users, layer.offset(5isize)).is_null());
                if !gone {
                    let id0: *mut i8 = sep.offset(1isize);
                    if (type_prefix(key, c"room".as_ptr().cast_mut()) as i32) != 0
                        || (type_prefix(key, c"room-label".as_ptr().cast_mut()) as i32) != 0
                    {
                        gone = strncmp(id0, c"auto:".as_ptr().cast_mut(), 5usize) != 0
                            && find_id(get(p, c"roomTags".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"wall".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"walls".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"opening".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"openings".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"object".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"objects".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"living-area".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"levels".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"sunshadow".as_ptr().cast_mut()) {
                        gone = get(get(p, c"sunShadows".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"sunangle".as_ptr().cast_mut()) {
                        gone = find_id(get(p, c"sunAngles".as_ptr().cast_mut()), id0).is_null();
                    } else if type_prefix(key, c"terrain".as_ptr().cast_mut()) {
                        gone = get(p, c"terrain".as_ptr().cast_mut()).is_null();
                    } else if type_prefix(key, c"foundation".as_ptr().cast_mut()) {
                        gone = !flag(
                            get(p, c"foundation".as_ptr().cast_mut()),
                            c"built".as_ptr().cast_mut(),
                        );
                    }
                }
                if gone {
                    remove_at(over, i);
                }
            }
            i -= 1;
        }
    }
    if count(over) == 0 {
        unset(p, c"objectLayers".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn object_visible(
    p: *mut Json,
    o: *mut Json,
    fallback: *mut i8,
    three: bool,
) -> bool {
    return visible(p, object_layer(p, o, fallback), three);
}

#[no_mangle]
pub unsafe extern "C" fn visibility(p: *mut Json, three: bool) -> *mut Json {
    return if (three as i32) != 0 {
        get(p, c"layers3d".as_ptr().cast_mut())
    } else {
        get(
            find_id(
                get(p, c"layerSets".as_ptr().cast_mut()),
                text(p, c"activeLayerSet".as_ptr().cast_mut()),
            ),
            c"overrides".as_ptr().cast_mut(),
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn visible(p: *mut Json, layer: *mut i8, three: bool) -> bool {
    if layer.is_null() || (*layer) == 0 {
        return true;
    }
    let over: *mut Json = visibility(p, three);
    if !get(over, layer).is_null() {
        return flag(over, layer);
    }
    if ((three as i32) != 0
        && (strcmp(layer, c"plumbing".as_ptr().cast_mut()) == 0
            || strcmp(layer, c"hvac".as_ptr().cast_mut()) == 0
            || strcmp(layer, c"room-labels-3d".as_ptr().cast_mut()) == 0))
        || (!three && strcmp(layer, c"opening-headers".as_ptr().cast_mut()) == 0)
        || strcmp(layer, c"framing".as_ptr().cast_mut()) == 0
        || strcmp(layer, c"framing-labels".as_ptr().cast_mut()) == 0
    {
        return false;
    }
    if strncmp(layer, c"user:".as_ptr().cast_mut(), 5usize) == 0 {
        return option(
            find_id(
                get(p, c"userLayers".as_ptr().cast_mut()),
                layer.offset(5isize),
            ),
            if (three as i32) != 0 {
                c"visible3d".as_ptr().cast_mut()
            } else {
                c"visible".as_ptr().cast_mut()
            },
            true,
        );
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct HistoryField {
    pub len: usize,
    pub refs: i32,
    pub data: *mut i8,
    pub drawing_stamp: u64,
}
/* A sheet edit changes the document revision, but it leaves the drawing
intact. Hash each retained model field once, then combine those stamps
to identify the same model across sheet edits, undo, and redo. */

unsafe fn drawing_fields(d: *mut Document, display: bool) -> u64 {
    let mut hash: u64 = 14695981039346656037u64;
    let mut sets: [*mut HistoryFields; 2] = [
        &raw mut (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).data,
        &raw mut (*d).display,
    ];
    {
        let mut k: i32 = 0;
        while (k
            < (if (display as i32) != 0 {
                ((size_of::<[*mut HistoryFields; 2]>() / size_of::<*mut HistoryFields>()) as i32)
            } else {
                1
            }))
        {
            {
                let mut i: i32 = 0;
                while (i < (*(*(&raw mut sets as *mut *mut HistoryFields).offset(k as isize))).n) {
                    {
                        let h: u64 = (*(*(*(*(&raw mut sets as *mut *mut HistoryFields)
                            .offset(k as isize)))
                        .fields
                        .offset(i as isize)))
                        .drawing_stamp;
                        if h != 0 {
                            hash = (hash ^ h) * 1099511628211u64;
                        }
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    return hash;
}

#[no_mangle]
pub unsafe extern "C" fn drawing_revision(d: *mut Document) -> u64 {
    return drawing_fields(d, true);
}

/* The inventory deliberately measures every layer. A checkbox change
alone should not regenerate and measure all floors of the building. */

#[no_mangle]
pub unsafe extern "C" fn layer_style_revision(d: *mut Document) -> u64 {
    return drawing_fields(d, false);
}

#[no_mangle]
pub unsafe extern "C" fn saved_walls(d: *mut Document) -> *mut Json {
    let data: *mut HistoryFields =
        &raw mut (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).data;
    let mut name: [i8; 9] = [34i8, 119, 97, 108, 108, 115, 34, 58, 0];
    let n: usize = size_of::<[i8; 9]>() - 1usize;
    {
        let mut i: i32 = 0;
        while i < (*data).n {
            {
                let f: *mut HistoryField = *(*data).fields.offset(i as isize);
                if (*f).len > n
                    && memcmp(
                        (*f).data as *mut c_void,
                        (&raw mut name as *mut i8) as *mut c_void,
                        n,
                    ) == 0
                {
                    return parse((*f).data.offset(n as isize), (*f).len - n);
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn display_field(key: *mut i8) -> bool {
    static mut names: [*mut i8; 8] = unsafe {
        [
            c"layerSets".as_ptr().cast_mut(),
            c"activeLayerSet".as_ptr().cast_mut(),
            c"layers3d".as_ptr().cast_mut(),
            c"layerLocks".as_ptr().cast_mut(),
            c"framingOverview".as_ptr().cast_mut(),
            c"rendering".as_ptr().cast_mut(),
            c"renderBackdrops".as_ptr().cast_mut(),
            c"renderViews".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(key, *(&raw mut names as *mut *mut i8).offset(i as isize)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn free_fields(d: *mut Document, a: *mut HistoryFields) {
    {
        let mut i: i32 = 0;
        while i < (*a).n {
            {
                let f: *mut HistoryField = *(*a).fields.offset(i as isize);
                if {
                    let place = &raw mut (*f).refs;
                    *place -= 1;
                    *place
                } == 0
                {
                    (*d).bytes -= size_of::<HistoryField>() + (*f).len;
                    free(f as *mut c_void);
                }
            }
            i += 1;
        }
    }
    (*d).bytes -= (size_of::<*mut HistoryField>() * ((*a).n as usize));
    free((*a).fields as *mut c_void);
    (*a) = zeroed::<HistoryFields>();
}

unsafe fn free_step(d: *mut Document, s: *mut Snapshot) {
    free_fields(d, &raw mut (*s).data);
    free((*s).json as *mut c_void);
    (*s) = zeroed::<Snapshot>();
}

unsafe fn same_fields(a: HistoryFields, b: HistoryFields) -> bool {
    if a.n != b.n {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < a.n {
            if (*a.fields.offset(i as isize)) != (*b.fields.offset(i as isize)) {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn retain_field(
    d: *mut Document,
    s: *mut i8,
    n: usize,
    old: HistoryFields,
    index: i32,
) -> *mut HistoryField {
    let mut offsets: [i32; 5] = [0, 1, -1i32, 2, -2i32];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[i32; 5]>() / size_of::<i32>()) as i32)) {
            {
                let k: i32 = index + (*(&raw mut offsets as *mut i32).offset(i as isize));
                if k < 0 || k >= old.n {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let f: *mut HistoryField = *old.fields.offset(k as isize);
                if (*f).len == n && memcmp((*f).data as *mut c_void, s as *mut c_void, n) == 0 {
                    (*f).refs += 1;
                    return f;
                }
            }
            i += 1;
        }
    }
    let f: *mut HistoryField =
        (resize(null_mut::<c_void>(), size_of::<HistoryField>() + n) as *mut HistoryField);
    (*f).data = f.offset(1isize) as *mut i8;
    (*d).bytes += size_of::<HistoryField>() + n;
    (*f).refs = 1;
    (*f).drawing_stamp = 0u64;
    (*f).len = n;
    memcpy((*f).data as *mut c_void, s as *mut c_void, n);
    return f;
}

unsafe fn capture_fields(
    d: *mut Document,
    s: *mut Snapshot,
    display: *mut HistoryFields,
    starts: *mut usize,
) {
    let p: *mut Json = (*d).plan;
    let before: HistoryFields =
        (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).data;
    let mut count_view: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(p) {
            if display_field((*at(p, i)).key) {
                count_view += 1;
            }
            i += 1;
        }
    }
    (*d).bytes += ((count(p) as usize) * size_of::<*mut HistoryField>());
    if count_view != 0 {
        (*display).fields = (resize(
            null_mut::<c_void>(),
            (size_of::<*mut HistoryField>() * (count_view as usize)),
        ) as *mut *mut HistoryField);
    }
    if count_view < count(p) {
        (*s).data.fields = (resize(
            null_mut::<c_void>(),
            (size_of::<*mut HistoryField>() * ((count(p) - count_view) as usize)),
        ) as *mut *mut HistoryField);
    }
    {
        let mut i: i32 = 0;
        while i < count(p) {
            {
                let view: bool = display_field((*at(p, i)).key);
                let dst: *mut HistoryFields = if (view as i32) != 0 {
                    display
                } else {
                    (&raw mut (*s).data)
                };
                let len: usize =
                    (*starts.offset((i + 1) as isize)) - (*starts.offset(i as isize)) - 1usize;
                (*(*dst).fields.offset((*dst).n as isize)) = retain_field(
                    d,
                    (*s).json.offset(*starts.offset(i as isize) as isize),
                    len,
                    if (view as i32) != 0 {
                        (*d).display
                    } else {
                        before
                    },
                    (*dst).n,
                );
                let item: *mut HistoryField = *(*dst).fields.offset((*dst).n as isize);
                let field0: *mut Json = at(p, i);
                if (*item).refs == 1
                    && !(strcmp((*field0).key, c"layout".as_ptr().cast_mut()) == 0)
                    && !(strcmp((*field0).key, c"layoutImages".as_ptr().cast_mut()) == 0)
                    && !(strcmp((*field0).key, c"drawingSheet".as_ptr().cast_mut()) == 0)
                {
                    (*item).drawing_stamp = json_stamp(0u64, field0);
                }
                (*dst).n += 1;
            }
            i += 1;
        }
    }
}

unsafe fn assemble_fields(data: HistoryFields, display: HistoryFields) -> *mut i8 {
    let mut groups: [HistoryFields; 2] = [data, display];
    let mut size: usize = 2usize;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[HistoryFields; 2]>() / size_of::<HistoryFields>()) as i32)) {
            {
                let mut j: i32 = 0;
                while (j < (*(&raw mut groups as *mut HistoryFields).offset(i as isize)).n) {
                    {
                        size += (*(*(*(&raw mut groups as *mut HistoryFields).offset(i as isize))
                            .fields
                            .offset(j as isize)))
                        .len + ((if size > 2usize { 1 } else { 0 }) as usize);
                        if size > ((32u32 * 1024u32 * 1024u32) as usize) {
                            return null_mut::<i8>();
                        }
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    let s: *mut i8 = (resize(null_mut::<c_void>(), size + 1usize) as *mut i8);
    let mut pos: usize = 0usize;
    (*s.offset({
        let place = &raw mut pos;
        let old = *place;
        *place += 1;
        old
    } as isize)) = 123 as i8;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[HistoryFields; 2]>() / size_of::<HistoryFields>()) as i32)) {
            {
                let mut j: i32 = 0;
                while (j < (*(&raw mut groups as *mut HistoryFields).offset(i as isize)).n) {
                    {
                        let f: *mut HistoryField = *(*(&raw mut groups as *mut HistoryFields)
                            .offset(i as isize))
                        .fields
                        .offset(j as isize);
                        if pos > 1usize {
                            (*s.offset({
                                let place = &raw mut pos;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = 44 as i8;
                        }
                        memcpy(
                            s.offset(pos as isize) as *mut c_void,
                            (*f).data as *mut c_void,
                            (*f).len,
                        );
                        pos += (*f).len;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    (*s.offset({
        let place = &raw mut pos;
        let old = *place;
        *place += 1;
        old
    } as isize)) = 125 as i8;
    (*s.offset(pos as isize)) = 0 as i8;
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn release_doc(d: *mut Document) {
    terrain_forget(d);
    drop((*d).schedule_cache);
    drop((*d).plan);
    {
        let mut i: i32 = 0;
        while i <= (*d).last {
            free_step(
                d,
                (&raw mut (*d).history as *mut Snapshot).offset(i as isize),
            );
            i += 1;
        }
    }
    free_fields(d, &raw mut (*d).display);
    memset(d as *mut c_void, 0, size_of::<Document>());
}

unsafe fn room_stamp(p: *mut Json) -> u64 {
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    if count(tags) == 0 {
        return 0u64;
    }
    let mut stamp: u64 = json_stamp(0u64, get(p, c"walls".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            {
                let t: *mut Json = at(tags, i);
                stamp = json_stamp(stamp, get(t, c"id".as_ptr().cast_mut()));
                stamp = json_stamp(stamp, get(t, c"levelId".as_ptr().cast_mut()));
                stamp = json_stamp(stamp, get(t, c"at".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    return stamp;
}

unsafe fn center_room_tags(p: *mut Json) {
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(tags) == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let level: *mut i8 = id(at(levels, i));
                let mut k: i32 = 0;
                while k < count(tags) && !is(at(tags, k), c"levelId".as_ptr().cast_mut(), level) {
                    k += 1;
                }
                if k == count(tags) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut rooms: Faces = detect(p, level);
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < rooms.n {
                        {
                            let r: *mut Room = rooms.room.offset(j as isize);
                            if (*r).tag.is_null() {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let pos: V = v(
                                round((*r).label.x * 100.0f64) / 100.0f64,
                                round((*r).label.y * 100.0f64) / 100.0f64,
                            );
                            if dist(pt((*r).tag, c"at".as_ptr().cast_mut()), pos) > 1e-05f64
                                && room_at(&raw mut rooms, pos) == j
                            {
                                setpt((*r).tag, c"at".as_ptr().cast_mut(), pos);
                            }
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut rooms);
            }
            i += 1;
        }
    }
}

unsafe fn roof_stamp(p: *mut Json) -> u64 {
    let s: *mut Json = settings(p);
    let auto0: bool = flag(s, c"autoRoof".as_ptr().cast_mut());
    let mut sets: [*mut i8; 8] = [
        c"roofPlanes".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"levels".as_ptr().cast_mut(),
        c"gableLines".as_ptr().cast_mut(),
        c"walls".as_ptr().cast_mut(),
        c"roomTags".as_ptr().cast_mut(),
        c"roomTypeEdits".as_ptr().cast_mut(),
    ];
    let mut h: u64 = json_stamp(0u64, get(s, c"autoRoof".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while (i
            < (if (auto0 as i32) != 0 {
                ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)
            } else {
                3
            }))
        {
            h = json_stamp(
                h,
                get(p, *(&raw mut sets as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(s) {
            {
                let field: *mut Json = at(s, i);
                let k: *mut i8 = (*field).key;
                if strncmp(k, c"roof".as_ptr().cast_mut(), 4usize) == 0
                    || strcmp(k, c"eaveOverhang".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"gableOverhang".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"rafterDepth".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"fasciaHeight".as_ptr().cast_mut()) == 0
                {
                    h = json_stamp(h, field);
                }
            }
            i += 1;
        }
    }
    return h;
}

#[no_mangle]
pub unsafe extern "C" fn load_doc(d: *mut Document, p: *mut Json) -> bool {
    if !migrate(p) {
        drop(p);
        return false;
    }
    center_room_tags(p);
    let starts: *mut usize = (resize(
        null_mut::<c_void>(),
        (size_of::<usize>() * ((count(p) as usize) + 1usize)),
    ) as *mut usize);
    let mut initial: Snapshot = Snapshot {
        json: encode_fields(p, starts),
        ..zeroed()
    };
    if initial.json.is_null() {
        free(starts as *mut c_void);
        drop(p);
        return false;
    }
    release_doc(d);
    static mut next_instance: u32 = unsafe { 0 };
    (*d).instance = {
        let place = &raw mut next_instance;
        *place += 1;
        *place
    };
    (*d).plan = p;
    terrain_reset(d);
    (*d).room_stamp = room_stamp(p);
    (*d).roof_stamp = roof_stamp(p);
    (*d).shadow_stamp = shadow_revision(p);
    let mut display: HistoryFields = zeroed::<HistoryFields>();
    capture_fields(d, &raw mut initial, &raw mut display, starts);
    free(starts as *mut c_void);
    (*d).display = display;
    strcpy(
        &raw mut initial.label as *mut i8,
        c"Initial plan".as_ptr().cast_mut(),
    );
    (*(&raw mut (*d).history as *mut Snapshot).offset(0isize)) = initial;
    (*d).max_undos = 50;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn travel(d: *mut Document, delta: i32) -> bool {
    if delta < (-(*d).current) || delta > (*d).last - (*d).current {
        return false;
    }
    let next: i32 = (*d).current + delta;
    let step: *mut Snapshot = (&raw mut (*d).history as *mut Snapshot).offset(next as isize);
    let s: *mut i8 = if delta != 0 {
        assemble_fields((*step).data, (*d).display)
    } else {
        (*step).json
    };
    if s.is_null() {
        return false;
    }
    let p: *mut Json = parse(s, strlen(s));
    if p.is_null() {
        if delta != 0 {
            free(s as *mut c_void);
        }
        return false;
    }
    if delta != 0 {
        free(
            (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).json
                as *mut c_void,
        );
        (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).json =
            null_mut::<i8>();
        (*step).json = s;
    }
    drop((*d).schedule_cache);
    (*d).schedule_cache = null_mut::<Json>();
    drop((*d).plan);
    (*d).plan = p;
    terrain_reset(d);
    (*d).room_stamp = room_stamp(p);
    (*d).roof_stamp = roof_stamp(p);
    (*d).shadow_stamp = shadow_revision(p);
    (*d).current = next;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn dirty(d: *mut Document) -> bool {
    return (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).revision
        != (*d).saved;
}

#[no_mangle]
pub unsafe extern "C" fn mark_saved(d: *mut Document) {
    (*d).saved = (*(&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize)).revision;
}

unsafe fn discard_oldest(d: *mut Document) {
    free_step(d, &raw mut (*d).history as *mut Snapshot);
    memmove(
        (&raw mut (*d).history as *mut Snapshot) as *mut c_void,
        (&raw mut (*d).history as *mut Snapshot).offset(1isize) as *mut c_void,
        (((*d).last as usize) * size_of::<Snapshot>()),
    );
    (*(&raw mut (*d).history as *mut Snapshot).offset({
        let place = &raw mut (*d).last;
        let old = *place;
        *place -= 1;
        old
    } as isize)) = zeroed::<Snapshot>();
    (*d).current -= 1;
}

#[no_mangle]
pub unsafe extern "C" fn history_limit(d: *mut Document, steps: i32) {
    (*d).max_undos = clamp(steps as f64, 0.0f64, 100.0f64) as i32;
    while (*d).last > 0
        && ((*d).last > (*d).max_undos || (*d).bytes > ((64u32 * 1024u32 * 1024u32) as usize))
    {
        if (*d).current > 0 {
            discard_oldest(d);
        } else {
            free_step(
                d,
                (&raw mut (*d).history as *mut Snapshot).offset({
                    let place = &raw mut (*d).last;
                    let old = *place;
                    *place -= 1;
                    old
                } as isize),
            );
        }
    }
}

unsafe fn save_step(d: *mut Document, label: *mut i8) -> bool {
    if ((*d).current < 0
        || (*d).last < (*d).current
        || (*d).last >= ((size_of::<[Snapshot; 101]>() / size_of::<Snapshot>()) as i32))
    {
        return false;
    }
    let starts: *mut usize = (resize(
        null_mut::<c_void>(),
        (size_of::<usize>() * ((count((*d).plan) as usize) + 1usize)),
    ) as *mut usize);
    let mut step: Snapshot = Snapshot {
        json: encode_fields((*d).plan, starts),
        ..zeroed()
    };
    if step.json.is_null() {
        free(starts as *mut c_void);
        travel(d, 0);
        return false;
    }
    let mut display: HistoryFields = zeroed::<HistoryFields>();
    capture_fields(d, &raw mut step, &raw mut display, starts);
    free(starts as *mut c_void);
    let current: *mut Snapshot =
        (&raw mut (*d).history as *mut Snapshot).offset((*d).current as isize);
    let edit: bool = !same_fields(step.data, (*current).data);
    let view: bool = !same_fields(display, (*d).display);
    if !edit && !view {
        free_step(d, &raw mut step);
        free_fields(d, &raw mut display);
        return true;
    }
    free_fields(d, &raw mut (*d).display);
    (*d).display = display;
    if view {
        {
            let mut i: i32 = 0;
            while i <= (*d).last {
                (*(&raw mut (*d).history as *mut Snapshot).offset(i as isize)).revision = {
                    let place = &raw mut (*d).revision;
                    *place += 1;
                    *place
                };
                i += 1;
            }
        }
    }
    free((*current).json as *mut c_void);
    (*current).json = null_mut::<i8>();
    if !edit {
        free_fields(d, &raw mut step.data);
        (*current).json = step.json;
    } else {
        while (*d).last > (*d).current {
            free_step(
                d,
                (&raw mut (*d).history as *mut Snapshot).offset({
                    let place = &raw mut (*d).last;
                    let old = *place;
                    *place -= 1;
                    old
                } as isize),
            );
        }
        let mut next: i32 = (*d).current + 1;
        if (next == ((size_of::<[Snapshot; 101]>() / size_of::<Snapshot>()) as i32)) {
            discard_oldest(d);
            next = (((size_of::<[Snapshot; 101]>() / size_of::<Snapshot>()) as i32) - 1);
        }
        step.revision = {
            let place = &raw mut (*d).revision;
            *place += 1;
            *place
        };
        snprintf(
            &raw mut step.label as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            if !label.is_null() && (*label as i32) != 0 {
                label
            } else {
                c"Edit plan".as_ptr().cast_mut()
            },
        );
        let mut now: i64 = time(null_mut::<i64>());
        let local: *mut tm = localtime(&raw mut now);
        if !local.is_null() {
            strftime(
                &raw mut step.time_label as *mut i8,
                size_of::<[i8; 12]>(),
                c"%H:%M:%S".as_ptr().cast_mut(),
                local,
            );
        }
        (*(&raw mut (*d).history as *mut Snapshot).offset(next as isize)) = step;
        (*d).current = {
            let value = next;
            (*d).last = value;
            value
        };
    }
    history_limit(d, (*d).max_undos);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn commit_action(d: *mut Document, label: *mut i8) -> bool {
    (*d).edit_error = null_mut::<u16>();
    drop((*d).schedule_cache);
    (*d).schedule_cache = null_mut::<Json>();
    restack((*d).plan);
    remove_duplicate_walls((*d).plan);
    normalize_wall_types((*d).plan, false, false);
    normalize_openings((*d).plan, false);
    prune_roof_links((*d).plan);
    normalize_decks((*d).plan, false);
    if room_stamp((*d).plan) != (*d).room_stamp {
        center_room_tags((*d).plan);
        (*d).room_stamp = room_stamp((*d).plan);
    }
    normalize_room_tags((*d).plan);
    normalize_cabinets((*d).plan);
    normalize_fixtures((*d).plan, false);
    normalize_plants((*d).plan);
    normalize_cad((*d).plan);
    normalize_imports((*d).plan, false);
    normalize_trim((*d).plan, false);
    normalize_electrical((*d).plan, false);
    normalize_mep((*d).plan, false);
    if !sync_foundation((*d).plan, false) {
        (*d).edit_error = wide_ptr!("The foundation could not be rebuilt. Check the first-floor walls. The previous plan was restored.");
    } else if roof_stamp((*d).plan) != (*d).roof_stamp && !roof_update((*d).plan) {
        (*d).edit_error = wide_ptr!("The roof could not be rebuilt. Check the roof outlines and openings. The previous plan was restored.");
    }
    if !(*d).edit_error.is_null() {
        travel(d, 0);
        return false;
    }
    (*d).roof_stamp = roof_stamp((*d).plan);
    normalize_structure((*d).plan, false);
    normalize_stairs((*d).plan, false);
    normalize_frames((*d).plan, false);
    normalize_schedules((*d).plan);
    normalize_layout((*d).plan, false);
    normalize_dimensions((*d).plan, false);
    normalize_cameras((*d).plan, false);
    normalize_solar((*d).plan, false);
    normalize_render((*d).plan, false);
    site_normalize((*d).plan, false);
    terrain_commit(d);
    normalize_living_labels((*d).plan);
    normalize_regions((*d).plan);
    if !adopt_finishes((*d).plan) {
        (*d).edit_error = wide_ptr!(
            "The plan could not include the selected materials. The previous plan was restored."
        );
        travel(d, 0);
        return false;
    }
    prune_layers((*d).plan);
    update_shadows(d);
    if save_step(d, label) {
        return true;
    }
    (*d).edit_error =
        wide_ptr!("The edit exceeds the plan size limit. The previous plan was restored.");
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn commit(d: *mut Document) -> bool {
    return commit_action(d, c"Edit plan".as_ptr().cast_mut());
}

unsafe fn remove_from(a: *mut Json, obj: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if at(a, i) == obj {
                remove_at(a, i);
                return;
            }
            i += 1;
        }
    }
}

unsafe fn owner_slot(binding: *mut Json, o: *mut Json) -> *mut i8 {
    let key: *mut i8 = (*binding).key;
    let n: usize = strlen(id(o));
    if key.is_null()
        || n == 0
        || strncmp(key, id(o), n) != 0
        || (*key.offset(n as isize) as i32) != 58
    {
        return null_mut::<i8>();
    }
    let slot: *mut i8 = key.offset(n as isize).offset(1isize);
    return if !strchr(slot, 58).is_null()
        && (strchr(slot, 64).is_null() || strchr(slot, 58) < strchr(slot, 64))
    {
        null_mut::<i8>()
    } else {
        slot
    };
}

#[no_mangle]
pub unsafe extern "C" fn has_paint(p: *mut Json, w: *mut Json) -> bool {
    let materials: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(materials) {
            if !owner_slot(at(materials, i), w).is_null() {
                return true;
            }
            i += 1;
        }
    }
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(regions) {
            if is(at(regions, i), c"wallId".as_ptr().cast_mut(), id(w)) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn copy_finishes(p: *mut Json, o: *mut Json, to: *mut Json) {
    let list: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let entry: *mut Json = at(list, i);
                let slot: *mut i8 = owner_slot(entry, o);
                if slot.is_null() {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut key: [i8; 768] = [0; 768];
                let n: i32 = snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 768]>(),
                    c"%s:%s".as_ptr().cast_mut(),
                    id(to),
                    slot,
                );
                if (n > 0 && n < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                    setstr(list, &raw mut key as *mut i8, str(entry));
                }
            }
            i -= 1;
        }
    }
}

unsafe fn split_finishes(p: *mut Json, w: *mut Json, r: *mut Json, at0: f64, length0: f64) {
    if !has_paint(p, w) {
        return;
    }
    copy_finishes(p, w, r);
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    {
        let mut i: i32 = count(regions) - 1;
        'cycle1: while i >= 0 {
            {
                let o: *mut Json = at(regions, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let from: f64 = if (flag(o, c"full".as_ptr().cast_mut()) as i32) != 0
                    && get(o, c"from".as_ptr().cast_mut()).is_null()
                {
                    0.0f64
                } else {
                    num(o, c"s0".as_ptr().cast_mut())
                };
                let to: f64 = if (flag(o, c"full".as_ptr().cast_mut()) as i32) != 0
                    && get(o, c"to".as_ptr().cast_mut()).is_null()
                {
                    length0
                } else {
                    num(o, c"s1".as_ptr().cast_mut())
                };
                if to <= at0 {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut next: *mut Json = o;
                if from < at0 {
                    next = create(p, c"wallRegions".as_ptr().cast_mut(), null_mut::<i8>());
                    copy_fields(next, o);
                    let layer: *mut i8 = object_layer(p, o, null_mut::<i8>());
                    if !layer.is_null() {
                        set_object_layer(p, next, layer);
                    }
                    setnum(o, c"s1".as_ptr().cast_mut(), at0);
                    unset(o, c"to".as_ptr().cast_mut());
                    unset(next, c"from".as_ptr().cast_mut());
                    copy_finishes(p, o, next);
                }
                setnum(next, c"s0".as_ptr().cast_mut(), fmax(0.0f64, from - at0));
                setnum(next, c"s1".as_ptr().cast_mut(), to - at0);
                setstr(next, c"wallId".as_ptr().cast_mut(), id(r));
            }
            i -= 1;
        }
    }
    let mut f: Faces = detect(p, text(w, c"levelId".as_ptr().cast_mut()));
    let list: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let mut sides: [*mut Json; 2] = [w, r];
    if !f.limited {
        {
            let mut k: i32 = 0;
            while k < 2 {
                {
                    let wall0: *mut Json = *(&raw mut sides as *mut *mut Json).offset(k as isize);
                    {
                        let mut i: i32 = count(list) - 1;
                        'cycle3: while i >= 0 {
                            {
                                let entry: *mut Json = at(list, i);
                                let slot: *mut i8 = owner_slot(entry, wall0);
                                if slot.is_null()
                                    || (strncmp(slot, c"left@".as_ptr().cast_mut(), 5usize) != 0
                                        && strncmp(slot, c"right@".as_ptr().cast_mut(), 6usize)
                                            != 0)
                                {
                                    {
                                        i -= 1;
                                        continue 'cycle3;
                                    }
                                }
                                let left: bool = (*slot.offset(0isize) as i32) == 108;
                                let mut present: bool = false;
                                let room: *mut i8 = strchr(slot, 64).offset(1isize);
                                {
                                    let mut j: i32 = 0;
                                    'cycle4: while j < f.edges {
                                        {
                                            let e: Stretch = *f.edge.offset(j as isize);
                                            if e.wall != wall0 {
                                                {
                                                    j += 1;
                                                    continue 'cycle4;
                                                }
                                            }
                                            let n: i32 =
                                                if (left as i32) != 0 { e.left } else { e.right };
                                            if (strcmp(
                                                room,
                                                (if n < 0 {
                                                    c"outside".as_ptr().cast_mut()
                                                } else {
                                                    id((*f.room.offset(n as isize)).tag)
                                                }),
                                            ) == 0)
                                            {
                                                present = true;
                                                break 'cycle4;
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                                if (present as i32) != 0
                                    && (shared_side(&raw mut f, wall0, left) as i32) != 0
                                {
                                    {
                                        i -= 1;
                                        continue 'cycle3;
                                    }
                                }
                                if present {
                                    let mut key: [i8; 768] = [0; 768];
                                    snprintf(
                                        &raw mut key as *mut i8,
                                        size_of::<[i8; 768]>(),
                                        c"%s:%s".as_ptr().cast_mut(),
                                        id(wall0),
                                        if (left as i32) != 0 {
                                            c"left".as_ptr().cast_mut()
                                        } else {
                                            c"right".as_ptr().cast_mut()
                                        },
                                    );
                                    setstr(list, &raw mut key as *mut i8, str(entry));
                                }
                                remove_at(list, i);
                            }
                            i -= 1;
                        }
                    }
                }
                k += 1;
            }
        }
    }
    free_faces(&raw mut f);
}

unsafe fn turn_finish_keys(p: *mut Json, w: *mut Json) {
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let writes: *mut Json = node(OBJECT);
    {
        let mut i: i32 = count(mats) - 1;
        'cycle1: while i >= 0 {
            {
                let entry: *mut Json = at(mats, i);
                let slot: *mut i8 = owner_slot(entry, w);
                if slot.is_null() {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let other: *mut i8 = if strncmp(slot, c"left".as_ptr().cast_mut(), 4usize) == 0 {
                    c"right".as_ptr().cast_mut()
                } else {
                    (if strncmp(slot, c"right".as_ptr().cast_mut(), 5usize) == 0 {
                        c"left".as_ptr().cast_mut()
                    } else {
                        (if strcmp(slot, c"lower-left".as_ptr().cast_mut()) == 0 {
                            c"lower-right".as_ptr().cast_mut()
                        } else {
                            (if strcmp(slot, c"lower-right".as_ptr().cast_mut()) == 0 {
                                c"lower-left".as_ptr().cast_mut()
                            } else {
                                null_mut::<i8>()
                            })
                        })
                    })
                };
                if other.is_null() {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let suffix: *mut i8 = strchr(slot, 64);
                let mut key: [i8; 768] = [0; 768];
                let n: i32 = snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 768]>(),
                    c"%s:%s%s".as_ptr().cast_mut(),
                    id(w),
                    other,
                    if !suffix.is_null() {
                        suffix
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                if (n < 0 || n >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                setstr(writes, &raw mut key as *mut i8, str(entry));
                remove_at(mats, i);
            }
            i -= 1;
        }
    }
    merge_fields(mats, writes);
    drop(writes);
}

#[no_mangle]
pub unsafe extern "C" fn reflect_finishes(p: *mut Json, w: *mut Json) {
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    turn_finish_keys(p, w);
    {
        let mut i: i32 = 0;
        while i < count(regions) {
            {
                let region: *mut Json = at(regions, i);
                if is(region, c"wallId".as_ptr().cast_mut(), id(w)) {
                    setstr(
                        region,
                        c"side".as_ptr().cast_mut(),
                        if (is(
                            region,
                            c"side".as_ptr().cast_mut(),
                            c"left".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"right".as_ptr().cast_mut()
                        } else {
                            c"left".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn erase_materials(p: *mut Json, item: *mut Json) {
    let materials: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let n: usize = strlen(id(item));
    if n == 0 {
        return;
    }
    {
        let mut i: i32 = count(materials) - 1;
        while i >= 0 {
            {
                let key: *mut i8 = (*at(materials, i)).key;
                let section: *mut i8 = if !key.is_null() {
                    strchr(key, 64)
                } else {
                    null_mut::<i8>()
                };
                if !owner_slot(at(materials, i), item).is_null()
                    || (!section.is_null() && strcmp(section.offset(1isize), id(item)) == 0)
                {
                    remove_at(materials, i);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn clear_entity_bindings(p: *mut Json, item: *mut Json) {
    clear_layer(p, item);
    erase_materials(p, item);
}

#[no_mangle]
pub unsafe extern "C" fn erase(p: *mut Json, item: *mut Json) {
    if item.is_null() {
        return;
    }
    clear_entity_bindings(p, item);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    if find_id(get(p, c"walls".as_ptr().cast_mut()), id(item)) == item {
        let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
        {
            let mut j: i32 = count(regions) - 1;
            while j >= 0 {
                if is(at(regions, j), c"wallId".as_ptr().cast_mut(), id(item)) {
                    erase(p, at(regions, j));
                }
                j -= 1;
            }
        }
        {
            let mut i: i32 = count(ops) - 1;
            while i >= 0 {
                if is(at(ops, i), c"wallId".as_ptr().cast_mut(), id(item)) {
                    clear_layer(p, at(ops, i));
                    erase_materials(p, at(ops, i));
                    remove_at(ops, i);
                }
                i -= 1;
            }
        }
    }
    if !get(item, c"catalogId".as_ptr().cast_mut()).is_null() {
        if !cabinet_type(item).is_null() {
            let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
            {
                let mut i: i32 = count(objects) - 1;
                while i >= 0 {
                    if carries_object(item, at(objects, i)) {
                        erase(p, at(objects, i));
                    }
                    i -= 1;
                }
            }
        }
        let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
        {
            let mut i: i32 = count(wires) - 1;
            while i >= 0 {
                {
                    let wire: *mut Json = at(wires, i);
                    if (is(wire, c"from".as_ptr().cast_mut(), id(item)) as i32) != 0
                        || (is(wire, c"to".as_ptr().cast_mut(), id(item)) as i32) != 0
                    {
                        clear_layer(p, wire);
                        remove_at(wires, i);
                    }
                }
                i -= 1;
            }
        }
    }
    let mut site: [*mut i8; 4] = [
        c"points".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"modifiers".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(
                    get(p, c"terrain".as_ptr().cast_mut()),
                    *(&raw mut site as *mut *mut i8).offset(j as isize),
                );
                {
                    let mut i: i32 = 0;
                    while i < count(a) {
                        if at(a, i) == item {
                            remove_at(a, i);
                            return;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    {
        let mut j: i32 = 1;
        while (j < ((size_of::<[*mut i8; 40]>() / size_of::<*mut i8>()) as i32) - 2) {
            {
                let a: *mut Json = get(
                    p,
                    *(&raw mut collections as *mut *mut i8).offset(j as isize),
                );
                {
                    let mut k: i32 = 0;
                    while k < count(a) {
                        if at(a, k) == item {
                            remove_at(a, k);
                            return;
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn copy_fields(dest: *mut Json, source: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < count(source) {
            {
                let field: *mut Json = at(source, i);
                if !(strcmp((*field).key, c"id".as_ptr().cast_mut()) == 0) {
                    put(dest, (*field).key, copy(field));
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn split_wall(p: *mut Json, w: *mut Json, mut pos: V) -> bool {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    pos = closest(pos, a, b);
    let s: f64 = dist(a, pos);
    if s < 1.0f64 || dist(b, pos) < 1.0f64 {
        return false;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if ((is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && fabs(num(o, c"offset".as_ptr().cast_mut()) - s)
                        < num(o, c"width".as_ptr().cast_mut()) / 2.0f64 + 1.0f64)
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    let r: *mut Json = create(p, c"walls".as_ptr().cast_mut(), null_mut::<i8>());
    copy_fields(r, w);
    unset(r, c"ifcGuid".as_ptr().cast_mut());
    let layer: *mut i8 = object_layer(p, w, null_mut::<i8>());
    if !layer.is_null() {
        set_object_layer(p, r, layer);
    }
    if !get(w, c"heightB".as_ptr().cast_mut()).is_null() {
        let top: f64 = wall_top(w, s);
        setnum(w, c"heightB".as_ptr().cast_mut(), top);
        setnum(r, c"height".as_ptr().cast_mut(), top);
    }
    setpt(w, c"b".as_ptr().cast_mut(), pos);
    setpt(r, c"a".as_ptr().cast_mut(), pos);
    split_finishes(p, w, r, s, dist(a, b));
    dim_split(p, w, r, s);
    frame_transfer(p, w, r, true);
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(trim) {
            {
                let t: *mut Json = at(trim, i);
                if (is(t, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && (is(t, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut()) as i32) != 0
                {
                    setstr(t, c"wallId".as_ptr().cast_mut(), id(r));
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if (is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                    && num(o, c"offset".as_ptr().cast_mut()) > s
                {
                    setstr(o, c"wallId".as_ptr().cast_mut(), id(r));
                    setnum(
                        o,
                        c"offset".as_ptr().cast_mut(),
                        num(o, c"offset".as_ptr().cast_mut()) - s,
                    );
                }
            }
            i += 1;
        }
    }
    return true;
}

/* Move all references before disposing of a duplicate or joining two runs.
Distances are measured from the new first endpoint, even on a reversed wall. */

unsafe fn switch_flag(o: *mut Json, key: *mut i8) {
    if flag(o, key) {
        unset(o, key);
    } else {
        setbool(o, key, true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn turn_opening(p: *mut Json, o: *mut Json) {
    switch_flag(o, c"hingeAtB".as_ptr().cast_mut());
    switch_flag(o, c"swingRight".as_ptr().cast_mut());
    let parts: *mut Json = get(
        get(o, c"mulled".as_ptr().cast_mut()),
        c"components".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(parts) {
            {
                let c: *mut Json = at(parts, i);
                setnum(
                    c,
                    c"x".as_ptr().cast_mut(),
                    num(o, c"width".as_ptr().cast_mut())
                        - num(c, c"x".as_ptr().cast_mut())
                        - num(c, c"width".as_ptr().cast_mut()),
                );
                switch_flag(c, c"hingeAtB".as_ptr().cast_mut());
                switch_flag(c, c"swingRight".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    if count(parts) == 0 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(parts) / 2 {
            {
                let j: i32 = count(parts) - i - 1;
                let tmp: *mut Json = at(parts, i);
                (*(*parts).child.offset(i as isize)) = *(*parts).child.offset(j as isize);
                (*(*parts).child.offset(j as isize)) = tmp;
            }
            i += 1;
        }
    }
    let mat: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let writes: *mut Json = node(OBJECT);
    let n: usize = strlen(id(o));
    {
        let mut i: i32 = count(mat) - 1;
        'cycle3: while i >= 0 {
            {
                let m: *mut Json = at(mat, i);
                let key: *mut i8 = (*m).key;
                if key.is_null()
                    || strncmp(key, id(o), n) != 0
                    || strncmp(key.offset(n as isize), c":c".as_ptr().cast_mut(), 2usize) != 0
                {
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                let mut end: *mut i8 = null_mut::<i8>();
                let k: i32 = strtol(key.offset(n as isize).offset(2isize), &raw mut end, 10);
                if ((*end as i32) != 58
                    || end == key.offset(n as isize).offset(2isize)
                    || k < 0
                    || k >= count(parts))
                {
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                let mut name: [i8; 768] = [0; 768];
                let size: i32 = snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 768]>(),
                    c"%s:c%ld%s".as_ptr().cast_mut(),
                    id(o),
                    count(parts) - 1 - k,
                    end,
                );
                if (size > 0 && size < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                    setstr(writes, &raw mut name as *mut i8, str(m));
                    remove_at(mat, i);
                }
            }
            i -= 1;
        }
    }
    merge_fields(mat, writes);
    drop(writes);
}

unsafe fn transfer(p: *mut Json, from: *mut Json, to: *mut Json, origin: V, axis: V) {
    let reverse: bool = dot(vec(from), axis) < 0.0f64;
    frame_transfer(p, from, to, false);
    dim_transfer(p, from, to, origin, axis);
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(from)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setnum(
                    o,
                    c"offset".as_ptr().cast_mut(),
                    dot(
                        sub(along(from, num(o, c"offset".as_ptr().cast_mut())), origin),
                        axis,
                    ),
                );
                if reverse {
                    turn_opening(p, o);
                }
                if from != to {
                    setstr(o, c"wallId".as_ptr().cast_mut(), id(to));
                }
            }
            i += 1;
        }
    }
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(trim) {
            {
                let t: *mut Json = at(trim, i);
                if !is(t, c"wallId".as_ptr().cast_mut(), id(from)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if reverse {
                    if !get(t, c"end".as_ptr().cast_mut()).is_null() {
                        setstr(
                            t,
                            c"end".as_ptr().cast_mut(),
                            if (is(t, c"end".as_ptr().cast_mut(), c"a".as_ptr().cast_mut()) as i32)
                                != 0
                            {
                                c"b".as_ptr().cast_mut()
                            } else {
                                c"a".as_ptr().cast_mut()
                            },
                        );
                    }
                    if !get(t, c"side".as_ptr().cast_mut()).is_null() {
                        setstr(
                            t,
                            c"side".as_ptr().cast_mut(),
                            if (is(t, c"side".as_ptr().cast_mut(), c"left".as_ptr().cast_mut())
                                as i32)
                                != 0
                            {
                                c"right".as_ptr().cast_mut()
                            } else {
                                c"left".as_ptr().cast_mut()
                            },
                        );
                    }
                }
                if from != to {
                    setstr(t, c"wallId".as_ptr().cast_mut(), id(to));
                }
            }
            i += 1;
        }
    }
    if from == to {
        return;
    }
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                let clips: *mut Json = get(r, c"clipWalls".as_ptr().cast_mut());
                if is(r, c"returnOf".as_ptr().cast_mut(), id(from)) {
                    setstr(r, c"returnOf".as_ptr().cast_mut(), id(to));
                }
                let mut seen: bool = false;
                {
                    let mut j: i32 = count(clips) - 1;
                    'cycle4: while j >= 0 {
                        {
                            let s: *mut i8 = str(at(clips, j));
                            if !(strcmp(s, id(from)) == 0) && !(strcmp(s, id(to)) == 0) {
                                {
                                    j -= 1;
                                    continue 'cycle4;
                                }
                            }
                            if seen {
                                remove_at(clips, j);
                            } else if strcmp(s, id(from)) == 0 {
                                drop(*(*clips).child.offset(j as isize));
                                (*(*clips).child.offset(j as isize)) = string_value(id(to));
                            }
                            seen = true;
                        }
                        j -= 1;
                    }
                }
            }
            i += 1;
        }
    }
}

/* When a wall extends, a full-height face still stops at the former joint.
When a stem slides, only explicitly positioned stops stay fixed in space. */

unsafe fn shift_regions(
    p: *mut Json,
    from: *mut Json,
    to: *mut Json,
    origin: V,
    axis: V,
    length0: f64,
    joining: bool,
) {
    let regions: *mut Json = get(p, c"wallRegions".as_ptr().cast_mut());
    let reverse: bool = dot(vec(from), axis) < 0.0f64;
    let len: f64 = length(vec(from));
    let base: f64 = dot(
        sub(
            pt(
                from,
                if (reverse as i32) != 0 {
                    c"b".as_ptr().cast_mut()
                } else {
                    c"a".as_ptr().cast_mut()
                },
            ),
            origin,
        ),
        axis,
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(regions) {
            {
                let o: *mut Json = at(regions, i);
                if !is(o, c"wallId".as_ptr().cast_mut(), id(from)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let full: bool = flag(o, c"full".as_ptr().cast_mut());
                let mut low: f64 =
                    if (full as i32) != 0 && get(o, c"from".as_ptr().cast_mut()).is_null() {
                        0.0f64
                    } else {
                        num(o, c"s0".as_ptr().cast_mut())
                    };
                let mut high: f64 =
                    if (full as i32) != 0 && get(o, c"to".as_ptr().cast_mut()).is_null() {
                        len
                    } else {
                        num(o, c"s1".as_ptr().cast_mut())
                    };
                if reverse {
                    let tmp: f64 = low;
                    low = len - high;
                    high = len - tmp;
                    setstr(
                        o,
                        c"side".as_ptr().cast_mut(),
                        if (is(o, c"side".as_ptr().cast_mut(), c"right".as_ptr().cast_mut()) as i32)
                            != 0
                        {
                            c"left".as_ptr().cast_mut()
                        } else {
                            c"right".as_ptr().cast_mut()
                        },
                    );
                    let first: *mut Json = copy(get(o, c"from".as_ptr().cast_mut()));
                    let last: *mut Json = copy(get(o, c"to".as_ptr().cast_mut()));
                    unset(o, c"from".as_ptr().cast_mut());
                    unset(o, c"to".as_ptr().cast_mut());
                    if !first.is_null() {
                        put(o, c"to".as_ptr().cast_mut(), first);
                    }
                    if !last.is_null() {
                        put(o, c"from".as_ptr().cast_mut(), last);
                    }
                }
                if (joining as i32) != 0 && (full as i32) != 0 {
                    if base > 0.01f64 {
                        ensure(o, c"from".as_ptr().cast_mut(), OBJECT);
                    }
                    if base + len < length0 - 0.01f64 {
                        ensure(o, c"to".as_ptr().cast_mut(), OBJECT);
                    }
                }
                if !full || !get(o, c"from".as_ptr().cast_mut()).is_null() {
                    setnum(o, c"s0".as_ptr().cast_mut(), low + base);
                }
                if !full || !get(o, c"to".as_ptr().cast_mut()).is_null() {
                    setnum(o, c"s1".as_ptr().cast_mut(), high + base);
                }
                if from != to {
                    setstr(o, c"wallId".as_ptr().cast_mut(), id(to));
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn slide_wall_references(p: *mut Json, w: *mut Json, start: V, end: V) {
    let axis: V = unit(sub(end, start));
    dim_transfer(p, w, w, start, axis);
    shift_regions(p, w, w, start, axis, dist(start, end), false);
}

unsafe fn wall_end_height(w: *mut Json, end: bool) -> f64 {
    return if (end as i32) != 0 {
        number(
            w,
            c"heightB".as_ptr().cast_mut(),
            num(w, c"height".as_ptr().cast_mut()),
        )
    } else {
        num(w, c"height".as_ptr().cast_mut())
    };
}

unsafe fn same_data(a: *mut Json, b: *mut Json) -> bool {
    if a == b {
        return true;
    }
    if a.is_null() || b.is_null() || (*a).kind != (*b).kind || count(a) != count(b) {
        return false;
    }
    if (*a).kind == STRING {
        return strcmp(str(a), str(b)) == 0;
    }
    if (*a).kind == NUMBER || (*a).kind == J_BOOL {
        return (*a).number == (*b).number;
    }
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let x: *mut Json = at(a, i);
                if !same_data(
                    x,
                    if (*a).kind == OBJECT {
                        get(b, (*x).key)
                    } else {
                        at(b, i)
                    },
                ) {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn reverse_wall(p: *mut Json, w: *mut Json) {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    let dir: V = unit(sub(a, b));
    transfer(p, w, w, b, dir);
    turn_finish_keys(p, w);
    shift_regions(p, w, w, b, dir, dist(a, b), false);
    if !get(w, c"heightB".as_ptr().cast_mut()).is_null() {
        let h: f64 = num(w, c"height".as_ptr().cast_mut());
        setnum(
            w,
            c"height".as_ptr().cast_mut(),
            num(w, c"heightB".as_ptr().cast_mut()),
        );
        setnum(w, c"heightB".as_ptr().cast_mut(), h);
    }
    if !get(w, c"typeId".as_ptr().cast_mut()).is_null() {
        switch_flag(w, c"reverseLayers".as_ptr().cast_mut());
    }
    if !get(w, c"extSide".as_ptr().cast_mut()).is_null() {
        setstr(
            w,
            c"extSide".as_ptr().cast_mut(),
            if (is(
                w,
                c"extSide".as_ptr().cast_mut(),
                c"left".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"right".as_ptr().cast_mut()
            } else {
                c"left".as_ptr().cast_mut()
            },
        );
    }
    if is(w, c"lock".as_ptr().cast_mut(), c"end".as_ptr().cast_mut()) {
        unset(w, c"lock".as_ptr().cast_mut());
    } else if !is(
        w,
        c"lock".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
    ) {
        setstr(w, c"lock".as_ptr().cast_mut(), c"end".as_ptr().cast_mut());
    }
    setpt(w, c"a".as_ptr().cast_mut(), b);
    setpt(w, c"b".as_ptr().cast_mut(), a);
}

/* Coincident walls in imported plans and copies pasted in place must share
one host. The midpoint index works for either endpoint order. */

unsafe fn cell_key(x: i32, y: i32, mask: usize) -> usize {
    return ((((x as u32) * 73856093u32) ^ ((y as u32) * 19349663u32)) as usize) & mask;
}

unsafe fn remove_duplicate_walls(p: *mut Json) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let n: i32 = count(walls);
    if n < 2 {
        return;
    }
    let mut cap: usize = 16usize;
    while (cap < (n as usize) * 2usize) {
        cap *= 2usize;
    }
    let slot: *mut i32 = (resize(null_mut::<c_void>(), cap * size_of::<i32>()) as *mut i32);
    let next: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    memset(slot as *mut c_void, 0, cap * size_of::<i32>());
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                let mut same: *mut Json = null_mut::<Json>();
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let b: V = pt(w, c"b".as_ptr().cast_mut());
                let x: i32 = floor(clamp(a.x + b.x, -100000000.0f64, 100000000.0f64)) as i32;
                let y: i32 = floor(clamp(a.y + b.y, -100000000.0f64, 100000000.0f64)) as i32;
                {
                    let mut dx: i32 = -1i32;
                    while dx <= 1 && same.is_null() {
                        {
                            let mut dy: i32 = -1i32;
                            while dy <= 1 && same.is_null() {
                                {
                                    let mut index: i32 = *slot.offset(cell_key(
                                        x + dx,
                                        y + dy,
                                        cap - 1usize,
                                    )
                                        as isize);
                                    'cycle5: while index != 0 {
                                        {
                                            let t: *mut Json = at(walls, index - 1);
                                            if !is(
                                                t,
                                                c"levelId".as_ptr().cast_mut(),
                                                text(w, c"levelId".as_ptr().cast_mut()),
                                            ) {
                                                {
                                                    index = *next.offset((index - 1) as isize);
                                                    continue 'cycle5;
                                                }
                                            }
                                            let u: V = pt(t, c"a".as_ptr().cast_mut());
                                            let v0: V = pt(t, c"b".as_ptr().cast_mut());
                                            if (dist(a, u) < 0.5f64 && dist(b, v0) < 0.5f64)
                                                || (dist(a, v0) < 0.5f64 && dist(b, u) < 0.5f64)
                                            {
                                                same = t;
                                                break 'cycle5;
                                            }
                                        }
                                        index = *next.offset((index - 1) as isize);
                                    }
                                }
                                dy += 1;
                            }
                        }
                        dx += 1;
                    }
                }
                if same.is_null() {
                    let bucket: usize = cell_key(x, y, cap - 1usize);
                    (*next.offset(i as isize)) = *slot.offset(bucket as isize);
                    (*slot.offset(bucket as isize)) = i + 1;
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                any = true;
                if !(strcmp(id(w), id(same)) == 0) {
                    let origin: V = pt(same, c"a".as_ptr().cast_mut());
                    let axis: V = unit(vec(same));
                    if dot(axis, vec(w)) < 0.0f64 {
                        turn_finish_keys(p, w);
                    }
                    shift_regions(p, w, same, origin, axis, length(vec(same)), false);
                    transfer(p, w, same, origin, axis);
                    let layer: *mut i8 = object_layer(p, w, null_mut::<i8>());
                    if !layer.is_null() && object_layer(p, same, null_mut::<i8>()).is_null() {
                        set_object_layer(p, same, layer);
                    }
                    clear_layer(p, w);
                    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
                    {
                        let mut j: i32 = count(mats) - 1;
                        'cycle6: while j >= 0 {
                            {
                                let entry: *mut Json = at(mats, j);
                                let k: *mut i8 = owner_slot(entry, w);
                                if k.is_null() {
                                    {
                                        j -= 1;
                                        continue 'cycle6;
                                    }
                                }
                                let mut key: [i8; 768] = [0; 768];
                                let len: i32 = snprintf(
                                    &raw mut key as *mut i8,
                                    size_of::<[i8; 768]>(),
                                    c"%s:%s".as_ptr().cast_mut(),
                                    id(same),
                                    k,
                                );
                                if (len > 0
                                    && len < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)
                                    && get(mats, &raw mut key as *mut i8).is_null())
                                {
                                    setstr(mats, &raw mut key as *mut i8, str(entry));
                                }
                                remove_at(mats, j);
                            }
                            j -= 1;
                        }
                    }
                }
                (*next.offset(i as isize)) = -1i32;
            }
            i += 1;
        }
    }
    if any {
        let mut k: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    if ((*next.offset(i as isize)) < 0) {
                        drop(at(walls, i));
                    } else {
                        (*(*walls).child.offset({
                            let place = &raw mut k;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = at(walls, i);
                    }
                }
                i += 1;
            }
        }
        (*walls).n = k;
    }
    free(next as *mut c_void);
    free(slot as *mut c_void);
}

unsafe fn merge_field(key: *mut i8) -> bool {
    static mut skip: [*mut i8; 13] = unsafe {
        [
            c"id".as_ptr().cast_mut(),
            c"a".as_ptr().cast_mut(),
            c"b".as_ptr().cast_mut(),
            c"height".as_ptr().cast_mut(),
            c"heightB".as_ptr().cast_mut(),
            c"kind".as_ptr().cast_mut(),
            c"lock".as_ptr().cast_mut(),
            c"ifcGuid".as_ptr().cast_mut(),
            c"extSide".as_ptr().cast_mut(),
            c"reverseLayers".as_ptr().cast_mut(),
            c"typeAuto".as_ptr().cast_mut(),
            c"thickness".as_ptr().cast_mut(),
            c"typeId".as_ptr().cast_mut(),
        ]
    };
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(key, *(&raw mut skip as *mut *mut i8).offset(k as isize)) == 0 {
                return false;
            }
            k += 1;
        }
    }
    return true;
}

unsafe fn wall_compatible(p: *mut Json, a: *mut Json, b: *mut Json) -> bool {
    let kind: *mut i8 = if (*text(a, c"kind".as_ptr().cast_mut()) as i32) != 0 {
        text(a, c"kind".as_ptr().cast_mut())
    } else {
        c"wall".as_ptr().cast_mut()
    };
    if !(strcmp(
        kind,
        if (*text(b, c"kind".as_ptr().cast_mut()) as i32) != 0 {
            text(b, c"kind".as_ptr().cast_mut())
        } else {
            c"wall".as_ptr().cast_mut()
        },
    ) == 0)
        || !get(a, c"curve".as_ptr().cast_mut()).is_null()
        || !get(b, c"curve".as_ptr().cast_mut()).is_null()
        || (flag(a, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
        || (flag(b, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let auto_type: bool = (is(
        a,
        c"typeAuto".as_ptr().cast_mut(),
        c"position".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (is(
            b,
            c"typeAuto".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if !auto_type
        && (fabs(
            num(a, c"thickness".as_ptr().cast_mut()) - num(b, c"thickness".as_ptr().cast_mut()),
        ) > 0.01f64
            || !is(
                a,
                c"typeId".as_ptr().cast_mut(),
                text(b, c"typeId".as_ptr().cast_mut()),
            ))
    {
        return false;
    }
    if ((!get(a, c"extSide".as_ptr().cast_mut()).is_null()
        && (flag(a, c"reverseLayers".as_ptr().cast_mut()) as i32)
            != (is(
                a,
                c"extSide".as_ptr().cast_mut(),
                c"right".as_ptr().cast_mut(),
            ) as i32)) as i32)
        != ((!get(b, c"extSide".as_ptr().cast_mut()).is_null()
            && (flag(b, c"reverseLayers".as_ptr().cast_mut()) as i32)
                != (is(
                    b,
                    c"extSide".as_ptr().cast_mut(),
                    c"right".as_ptr().cast_mut(),
                ) as i32)) as i32)
    {
        return false;
    }
    if get(a, c"extSide".as_ptr().cast_mut()).is_null()
        && get(b, c"extSide".as_ptr().cast_mut()).is_null()
        && (flag(a, c"reverseLayers".as_ptr().cast_mut()) as i32)
            != (flag(b, c"reverseLayers".as_ptr().cast_mut()) as i32)
    {
        return false;
    }
    let la: *mut i8 = object_layer(p, a, null_mut::<i8>());
    let lb: *mut i8 = object_layer(p, b, null_mut::<i8>());
    if !(strcmp(
        if !la.is_null() {
            la
        } else {
            c"".as_ptr().cast_mut()
        },
        if !lb.is_null() {
            lb
        } else {
            c"".as_ptr().cast_mut()
        },
    ) == 0)
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let entry: *mut Json = at(a, i);
                if (merge_field((*entry).key) as i32) != 0
                    && !same_data(entry, get(b, (*entry).key))
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(b) {
            {
                let key: *mut i8 = (*at(b, i)).key;
                if (merge_field(key) as i32) != 0 && get(a, key).is_null() {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn wall_paint_slot(key: *mut i8) -> bool {
    return !key.is_null()
        && (strcmp(key, c"left".as_ptr().cast_mut()) == 0
            || strcmp(key, c"right".as_ptr().cast_mut()) == 0
            || strncmp(key, c"left@".as_ptr().cast_mut(), 5usize) == 0
            || strncmp(key, c"right@".as_ptr().cast_mut(), 6usize) == 0);
}

/* A room-specific finish can survive a merge. Two different finishes facing
the same room need a break. Unlabelled rooms share the plain side. */

unsafe fn merge_finishes(p: *mut Json, a: *mut Json, b: *mut Json, turn: bool) -> bool {
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let mut painted: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(mats) {
            {
                let entry: *mut Json = at(mats, i);
                let mut slot: *mut i8 = owner_slot(entry, a);
                let mut other: *mut Json = b;
                if slot.is_null() {
                    slot = owner_slot(entry, b);
                    other = a;
                }
                if slot.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if wall_paint_slot(slot) {
                    painted = true;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (turn as i32) != 0 && strcmp(slot, c"lower-left".as_ptr().cast_mut()) == 0 {
                    slot = c"lower-right".as_ptr().cast_mut();
                } else if (turn as i32) != 0
                    && strcmp(slot, c"lower-right".as_ptr().cast_mut()) == 0
                {
                    slot = c"lower-left".as_ptr().cast_mut();
                }
                if !(strcmp(str(entry), surface_override(p, other, slot)) == 0) {
                    return false;
                }
            }
            i += 1;
        }
    }
    if !painted {
        return true;
    }
    let mut f: Faces = detect(p, text(a, c"levelId".as_ptr().cast_mut()));
    let mut ok: bool = !f.limited;
    let out: *mut Json = node(OBJECT);
    {
        let mut side: i32 = 0;
        while (side < 2 && (ok as i32) != 0) {
            {
                let name: *mut i8 = if side != 0 {
                    c"right".as_ptr().cast_mut()
                } else {
                    c"left".as_ptr().cast_mut()
                };
                let rooms: *mut Json = node(OBJECT);
                {
                    let mut k: i32 = 0;
                    while (k < 2 && (ok as i32) != 0) {
                        {
                            let w: *mut Json = if k != 0 { b } else { a };
                            let left: bool =
                                ((side == 0) as i32) != ((k != 0 && (turn as i32) != 0) as i32);
                            let own: *mut i8 = if (left as i32) != 0 {
                                c"left".as_ptr().cast_mut()
                            } else {
                                c"right".as_ptr().cast_mut()
                            };
                            let mut found: bool = false;
                            {
                                let mut i: i32 = 0;
                                'cycle4: while i < f.edges {
                                    {
                                        let e: Stretch = *f.edge.offset(i as isize);
                                        if e.wall != w {
                                            {
                                                i += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let room: i32 =
                                            if (left as i32) != 0 { e.left } else { e.right };
                                        let tag: *mut i8 = (if room < 0 {
                                            c"outside".as_ptr().cast_mut()
                                        } else {
                                            id((*f.room.offset(room as isize)).tag)
                                        });
                                        if strlen(tag) > 118usize {
                                            ok = false;
                                            break 'cycle4;
                                        }
                                        let mut slot: [i8; 128] = [0; 128];
                                        snprintf(
                                            &raw mut slot as *mut i8,
                                            size_of::<[i8; 128]>(),
                                            c"%s@%s".as_ptr().cast_mut(),
                                            own,
                                            tag,
                                        );
                                        let mat: *mut i8 =
                                            surface_override(p, w, &raw mut slot as *mut i8);
                                        if !get(rooms, tag).is_null() && !is(rooms, tag, mat) {
                                            ok = false;
                                            break 'cycle4;
                                        }
                                        setstr(rooms, tag, mat);
                                        found = true;
                                    }
                                    i += 1;
                                }
                            }
                            if !found {
                                let mat: *mut i8 = surface_override(p, w, own);
                                if !get(rooms, c"outside".as_ptr().cast_mut()).is_null()
                                    && !is(rooms, c"outside".as_ptr().cast_mut(), mat)
                                {
                                    ok = false;
                                }
                                setstr(rooms, c"outside".as_ptr().cast_mut(), mat);
                            }
                        }
                        k += 1;
                    }
                }
                let mut key: [i8; 768] = [0; 768];
                let mut base: *mut i8 = str(at(rooms, 0));
                {
                    let mut j: i32 = 0;
                    while j < count(rooms) {
                        if !(strcmp(str(at(rooms, j)), base) == 0) {
                            base = c"".as_ptr().cast_mut();
                        }
                        j += 1;
                    }
                }
                if (*base) == 0 && (*text(rooms, c"".as_ptr().cast_mut()) as i32) != 0 {
                    base = text(rooms, c"".as_ptr().cast_mut());
                }
                if (*base) != 0 {
                    let n: i32 = snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 768]>(),
                        c"%s:%s".as_ptr().cast_mut(),
                        id(a),
                        name,
                    );
                    if (n < 0 || n >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                        ok = false;
                    } else {
                        setstr(out, &raw mut key as *mut i8, base);
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle6: while j < count(rooms) {
                        {
                            let e: *mut Json = at(rooms, j);
                            if strcmp(str(e), base) == 0 {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            if (*(*e).key) == 0 || (*str(e)) == 0 {
                                ok = false;
                                break 'cycle6;
                            }
                            let n: i32 = snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 768]>(),
                                c"%s:%s@%s".as_ptr().cast_mut(),
                                id(a),
                                name,
                                (*e).key,
                            );
                            if (n < 0 || n >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                                ok = false;
                                break 'cycle6;
                            }
                            setstr(out, &raw mut key as *mut i8, str(e));
                        }
                        j += 1;
                    }
                }
                drop(rooms);
            }
            side += 1;
        }
    }
    if ok {
        {
            let mut i: i32 = count(mats) - 1;
            while i >= 0 {
                if wall_paint_slot(owner_slot(at(mats, i), a)) {
                    remove_at(mats, i);
                }
                i -= 1;
            }
        }
        merge_fields(mats, out);
    }
    free_faces(&raw mut f);
    drop(out);
    return ok;
}

unsafe fn joint_references(p: *mut Json, a: *mut Json, b: *mut Json, q: V) {
    let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(dims) {
            {
                let d: *mut Json = at(dims, i);
                let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(anchors) {
                        {
                            let an: *mut Json = at(anchors, k);
                            if !is(an, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let w: *mut Json =
                                (if (is(an, c"w".as_ptr().cast_mut(), id(a)) as i32) != 0 {
                                    a
                                } else {
                                    (if (is(an, c"w".as_ptr().cast_mut(), id(b)) as i32) != 0 {
                                        b
                                    } else {
                                        null_mut::<Json>()
                                    })
                                });
                            if w.is_null()
                                || dist(pt(w, text(an, c"end".as_ptr().cast_mut())), q) >= 0.5f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut old: V = dim_point(d, k);
                            if !get(an, c"off".as_ptr().cast_mut()).is_null() {
                                old = sub(old, pt(an, c"off".as_ptr().cast_mut()));
                            }
                            let s: f64 =
                                dot(sub(old, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
                            setstr(an, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut());
                            setnum(an, c"s".as_ptr().cast_mut(), s);
                            unset(an, c"end".as_ptr().cast_mut());
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let trims: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(trims) {
            {
                let t: *mut Json = at(trims, i);
                let w: *mut Json = (if (is(t, c"wallId".as_ptr().cast_mut(), id(a)) as i32) != 0 {
                    a
                } else {
                    (if (is(t, c"wallId".as_ptr().cast_mut(), id(b)) as i32) != 0 {
                        b
                    } else {
                        null_mut::<Json>()
                    })
                });
                if w.is_null()
                    || get(t, c"end".as_ptr().cast_mut()).is_null()
                    || dist(pt(w, text(t, c"end".as_ptr().cast_mut())), q) >= 0.5f64
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let pos: V = sub(pt(t, c"at".as_ptr().cast_mut()), q);
                unset(t, c"end".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count(walls) {
                        {
                            let stem: *mut Json = at(walls, j);
                            if stem == a
                                || stem == b
                                || !is(
                                    stem,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let at_a: bool = dist(pt(stem, c"a".as_ptr().cast_mut()), q) < 0.5f64;
                            if !at_a && dist(pt(stem, c"b".as_ptr().cast_mut()), q) >= 0.5f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            let other_end: V = sub(
                                pt(
                                    stem,
                                    if (at_a as i32) != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                                q,
                            );
                            if cross(vec(a), other_end) * cross(vec(a), pos) <= 0.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            setstr(t, c"wallId".as_ptr().cast_mut(), id(stem));
                            setstr(
                                t,
                                c"end".as_ptr().cast_mut(),
                                if (at_a as i32) != 0 {
                                    c"a".as_ptr().cast_mut()
                                } else {
                                    c"b".as_ptr().cast_mut()
                                },
                            );
                            setstr(
                                t,
                                c"side".as_ptr().cast_mut(),
                                if cross(vec(stem), pos) > 0.0f64 {
                                    c"left".as_ptr().cast_mut()
                                } else {
                                    c"right".as_ptr().cast_mut()
                                },
                            );
                            break 'cycle4;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn clear_joint(walls: *mut Json, a: *mut Json, b: *mut Json, p: V, dir: V) -> bool {
    let mut side: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if o == a
                    || o == b
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(a, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = pt(o, c"a".as_ptr().cast_mut());
                let y: V = pt(o, c"b".as_ptr().cast_mut());
                let start: bool = dist(p, x) < 0.5f64;
                if !start && dist(p, y) >= 0.5f64 {
                    if dist(p, closest(p, x, y)) < 0.5f64 {
                        return false;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: f64 = cross(dir, sub(if (start as i32) != 0 { y } else { x }, p));
                let next: i32 = if n > 0.0f64 { 1 } else { (-1i32) };
                if fabs(n) < 0.5f64 || (side != 0 && next != side) {
                    return false;
                }
                side = next;
            }
            i += 1;
        }
    }
    return true;
}

/* The kept wall keeps its direction, identity and exterior side. Requests
are local to a single endpoint, so a manual break elsewhere stays put. */

#[no_mangle]
pub unsafe extern "C" fn join_wall(p: *mut Json, keep: *mut Json, other: *mut Json) -> bool {
    if keep.is_null()
        || other.is_null()
        || keep == other
        || !is(
            keep,
            c"levelId".as_ptr().cast_mut(),
            text(other, c"levelId".as_ptr().cast_mut()),
        )
    {
        return false;
    }
    let ka: V = pt(keep, c"a".as_ptr().cast_mut());
    let kb: V = pt(keep, c"b".as_ptr().cast_mut());
    let oa: V = pt(other, c"a".as_ptr().cast_mut());
    let ob: V = pt(other, c"b".as_ptr().cast_mut());
    let head: bool = dist(ka, oa) < 0.5f64 || dist(ka, ob) < 0.5f64;
    let q: V = if (head as i32) != 0 { ka } else { kb };
    let from_a: bool = dist(q, oa) < 0.5f64;
    if !from_a && dist(q, ob) >= 0.5f64 {
        return false;
    }
    let other_end: V = if (from_a as i32) != 0 { ob } else { oa };
    let out: V = unit(sub(q, if (head as i32) != 0 { kb } else { ka }));
    let l1: f64 = dist(ka, kb);
    let l2: f64 = dist(oa, ob);
    if l1 < 1.0f64
        || l2 < 1.0f64
        || dot(out, unit(sub(other_end, q))) < 1.0f64 - 1e-06f64
        || fabs(cross(out, sub(other_end, q))) > 0.25f64
    {
        return false;
    }
    let left: f64 = wall_end_height(keep, head);
    let right: f64 = wall_end_height(other, from_a);
    let mid: f64 = wall_end_height(keep, !head);
    if fabs(mid - wall_end_height(other, !from_a)) > 0.01f64
        || fabs((left + ((right - left) * l1) / (l1 + l2)) - mid) > 0.01f64
    {
        return false;
    }
    let a: V = if (head as i32) != 0 { other_end } else { ka };
    let b: V = if (head as i32) != 0 { kb } else { other_end };
    let axis: V = unit(sub(b, a));
    let turn: bool = dot(vec(other), axis) < 0.0f64;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    if !wall_compatible(p, keep, other)
        || !clear_joint(walls, keep, other, q, out)
        || !merge_finishes(p, keep, other, turn)
    {
        return false;
    }
    joint_references(p, keep, other, q);
    shift_regions(p, keep, keep, a, axis, dist(a, b), true);
    shift_regions(p, other, keep, a, axis, dist(a, b), true);
    transfer(p, keep, keep, a, axis);
    transfer(p, other, keep, a, axis);
    setpt(keep, c"a".as_ptr().cast_mut(), a);
    setpt(keep, c"b".as_ptr().cast_mut(), b);
    setnum(
        keep,
        c"height".as_ptr().cast_mut(),
        if (head as i32) != 0 { right } else { left },
    );
    if fabs(right - left) > 0.01f64 {
        setnum(
            keep,
            c"heightB".as_ptr().cast_mut(),
            if (head as i32) != 0 { left } else { right },
        );
    } else {
        unset(keep, c"heightB".as_ptr().cast_mut());
    }
    if get(other, c"typeAuto".as_ptr().cast_mut()).is_null() {
        unset(keep, c"typeAuto".as_ptr().cast_mut());
    } else if (is(
        keep,
        c"typeAuto".as_ptr().cast_mut(),
        c"position".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !is(
            other,
            c"typeAuto".as_ptr().cast_mut(),
            c"position".as_ptr().cast_mut(),
        )
    {
        setstr(
            keep,
            c"typeAuto".as_ptr().cast_mut(),
            text(other, c"typeAuto".as_ptr().cast_mut()),
        );
    }
    if get(keep, c"ifcGuid".as_ptr().cast_mut()).is_null()
        && !get(other, c"ifcGuid".as_ptr().cast_mut()).is_null()
    {
        setstr(
            keep,
            c"ifcGuid".as_ptr().cast_mut(),
            text(other, c"ifcGuid".as_ptr().cast_mut()),
        );
    }
    clear_layer(p, other);
    erase_materials(p, other);
    remove_from(walls, other);
    return true;
}

unsafe fn join_end(
    p: *mut Json,
    w: *mut Json,
    q: V,
    keep_new: bool,
    merged: *mut bool,
) -> *mut Json {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if w == other
                    || !is(
                        w,
                        c"levelId".as_ptr().cast_mut(),
                        text(other, c"levelId".as_ptr().cast_mut()),
                    )
                    || (dist(pt(other, c"a".as_ptr().cast_mut()), q) >= 0.5f64
                        && dist(pt(other, c"b".as_ptr().cast_mut()), q) >= 0.5f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let keep: *mut Json = if (keep_new as i32) != 0 { w } else { other };
                if join_wall(p, keep, if (keep_new as i32) != 0 { other } else { w }) {
                    if !merged.is_null() {
                        (*merged) = true;
                    }
                    return keep;
                }
            }
            i += 1;
        }
    }
    return w;
}

#[no_mangle]
pub unsafe extern "C" fn wall_add(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    kind: *mut i8,
) -> *mut Json {
    return wall_with(p, level, a, b, thickness, kind, null_mut::<Json>());
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallCut {
    pub pos: f64,
    pub change: i32,
    pub side: i32,
}
unsafe extern "C" fn by_position(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut WallCut)).pos - (*(b as *mut WallCut)).pos;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn replace_dividers(p: *mut Json, level: *mut i8, a: V, b: V, axis: V) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let cut: V = if k != 0 { a } else { b };
                {
                    let mut i: i32 = count(walls) - 1;
                    'cycle2: while i >= 0 {
                        {
                            let w: *mut Json = at(walls, i);
                            if !is(
                                w,
                                c"kind".as_ptr().cast_mut(),
                                c"divider".as_ptr().cast_mut(),
                            ) || !is(w, c"levelId".as_ptr().cast_mut(), level)
                            {
                                {
                                    i -= 1;
                                    continue 'cycle2;
                                }
                            }
                            let x: V = pt(w, c"a".as_ptr().cast_mut());
                            let y: V = pt(w, c"b".as_ptr().cast_mut());
                            if fabs(cross(axis, sub(x, a))) >= 0.5f64
                                || fabs(cross(axis, sub(y, a))) >= 0.5f64
                            {
                                {
                                    i -= 1;
                                    continue 'cycle2;
                                }
                            }
                            if dist(cut, closest(cut, x, y)) < 0.5f64 {
                                split_wall(p, w, cut);
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
    {
        let mut i: i32 = count(walls) - 1;
        while i >= 0 {
            {
                let w: *mut Json = at(walls, i);
                if ((is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (is(w, c"levelId".as_ptr().cast_mut(), level) as i32) != 0
                    && dist(
                        pt(w, c"a".as_ptr().cast_mut()),
                        closest(pt(w, c"a".as_ptr().cast_mut()), a, b),
                    ) < 0.5f64
                    && dist(
                        pt(w, c"b".as_ptr().cast_mut()),
                        closest(pt(w, c"b".as_ptr().cast_mut()), a, b),
                    ) < 0.5f64)
                {
                    erase(p, w);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wall_spans(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    skip_auto: bool,
    cover: *mut *mut Json,
    size: *mut i32,
) -> *mut FreeWallInterval {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let len: f64 = dist(a, b);
    let axis: V = unit(sub(b, a));
    let existing: i32 = count(walls);
    let cuts: *mut WallCut = (resize(
        null_mut::<c_void>(),
        (((existing as usize) * 2usize + 2usize) * size_of::<WallCut>()),
    ) as *mut WallCut);
    let mut n: i32 = 0;
    (*cuts.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = zeroed::<WallCut>();
    (*cuts.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = WallCut {
        pos: len,
        change: 0,
        ..zeroed()
    };
    let mut covered: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < existing {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || ((skip_auto as i32) != 0
                        && (flag(w, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = sub(pt(w, c"a".as_ptr().cast_mut()), a);
                let y: V = sub(pt(w, c"b".as_ptr().cast_mut()), a);
                let dx: f64 = cross(axis, x);
                let dy: f64 = cross(axis, y);
                if fabs(dx) < 0.5f64 && fabs(dy) < 0.5f64 {
                    let s: f64 = dot(x, axis);
                    let t: f64 = dot(y, axis);
                    let lo: f64 = fmax(0.0f64, fmin(s, t));
                    let hi: f64 = fmin(len, fmax(s, t));
                    if hi - lo >= 0.5f64 {
                        if covered.is_null() || (lo <= len * 0.5f64 && hi >= len * 0.5f64) {
                            covered = w;
                        }
                        (*cuts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = WallCut {
                            pos: lo,
                            change: 1,
                            ..zeroed()
                        };
                        (*cuts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = WallCut {
                            pos: hi,
                            change: -1i32,
                            ..zeroed()
                        };
                    }
                } else if (dx > 0.5f64 && dy < (-0.5f64)) || (dx < (-0.5f64) && dy > 0.5f64) {
                    let t: f64 = dot(axis, add(x, mul(sub(y, x), dx / (dx - dy))));
                    if (t >= 1.0f64
                        && t <= len - 1.0f64
                        && (split_wall(p, w, add(a, mul(axis, t))) as i32) != 0)
                    {
                        (*cuts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = WallCut {
                            pos: t,
                            change: 0,
                            ..zeroed()
                        };
                    }
                } else if ((skip_auto as i32) != 0 && (fabs(dx) < 0.05f64 || fabs(dy) < 0.05f64)) {
                    let first: bool = fabs(dx) < 0.05f64;
                    let t: f64 = dot(axis, if (first as i32) != 0 { x } else { y });
                    if t >= 1.0f64 && t <= len - 1.0f64 {
                        (*cuts.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = WallCut {
                            pos: t,
                            change: 0,
                            side: if (if (first as i32) != 0 { dy } else { dx }) > 0.0f64 {
                                1
                            } else {
                                (-1i32)
                            },
                        };
                    }
                }
            }
            i += 1;
        }
    }
    qsort(
        cuts as *mut c_void,
        n as usize,
        size_of::<WallCut>(),
        by_position as *mut c_void,
    );
    let mut depth: i32 = 0;
    let mut kept: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                if (*cuts.offset(i as isize)).side != 0 {
                    let mut j: i32 = i + 1;
                    let mut opposite: bool = false;
                    while (j < n
                        && (*cuts.offset(j as isize)).pos - (*cuts.offset(i as isize)).pos
                            < 0.05f64)
                    {
                        if (*cuts.offset(j as isize)).side == (-(*cuts.offset(i as isize)).side) {
                            opposite = true;
                        }
                        j += 1;
                    }
                    if !opposite {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                }
                (*cuts.offset({
                    let place = &raw mut kept;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *cuts.offset(i as isize);
            }
            i += 1;
        }
    }
    let spans: *mut FreeWallInterval = (resize(
        null_mut::<c_void>(),
        ((kept as usize) * size_of::<FreeWallInterval>()),
    ) as *mut FreeWallInterval);
    let mut count0: i32 = 0;
    {
        let mut i: i32 = 0;
        while i + 1 < kept {
            {
                depth += (*cuts.offset(i as isize)).change;
                if depth == 0
                    && (*cuts.offset((i + 1) as isize)).pos - (*cuts.offset(i as isize)).pos
                        >= 1.0f64 - 1e-07f64
                {
                    (*spans.offset({
                        let place = &raw mut count0;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = FreeWallInterval {
                        start: (*cuts.offset(i as isize)).pos,
                        end: (*cuts.offset((i + 1) as isize)).pos,
                    };
                }
            }
            i += 1;
        }
    }
    free(cuts as *mut c_void);
    if !cover.is_null() {
        (*cover) = covered;
    }
    (*size) = count0;
    return spans;
}

#[no_mangle]
pub unsafe extern "C" fn wall_with(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    kind: *mut i8,
    attributes: *mut Json,
) -> *mut Json {
    return wall_insert(p, level, a, b, thickness, kind, attributes, true);
}

/* Importers must keep adjoining walls distinct and detect fully overlapped records. */

#[no_mangle]
pub unsafe extern "C" fn wall_insert(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    thickness: f64,
    mut kind: *mut i8,
    attributes: *mut Json,
    interactive: bool,
) -> *mut Json {
    let l: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), level);
    let len: f64 = dist(a, b);
    if (l.is_null()
        || len < 1.0f64
        || thickness <= 0.0f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, (len + thickness) as f64) <= 0))
    {
        return null_mut::<Json>();
    }
    let height: f64 = number(
        attributes,
        c"height".as_ptr().cast_mut(),
        if strcmp(kind, c"half".as_ptr().cast_mut()) == 0 {
            42.0f64
        } else {
            num(l, c"height".as_ptr().cast_mut())
        },
    );
    let finish: f64 = number(attributes, c"heightB".as_ptr().cast_mut(), height);
    if strcmp(kind, c"half".as_ptr().cast_mut()) == 0 {
        kind = c"wall".as_ptr().cast_mut();
    }
    let axis: V = unit(sub(b, a));
    if !(strcmp(kind, c"divider".as_ptr().cast_mut()) == 0) {
        replace_dividers(p, level, a, b, axis);
    }
    let mut covered: *mut Json = null_mut::<Json>();
    let mut first: *mut Json = null_mut::<Json>();
    let mut n: i32 = 0;
    let spans: *mut FreeWallInterval =
        wall_spans(p, level, a, b, false, &raw mut covered, &raw mut n);
    let merge: bool = (interactive as i32) != 0
        && (option(
            settings(p),
            c"autoMergeCollinearWalls".as_ptr().cast_mut(),
            true,
        ) as i32)
            != 0
        && get(attributes, c"curve".as_ptr().cast_mut()).is_null();
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let x: f64 = (*spans.offset(i as isize)).start;
                let y: f64 = (*spans.offset(i as isize)).end;
                let start: V = if x <= 0.0f64 { a } else { add(a, mul(axis, x)) };
                let end: V = if y >= len { b } else { add(a, mul(axis, y)) };
                let mut w: *mut Json = create(p, c"walls".as_ptr().cast_mut(), level);
                if !attributes.is_null() {
                    copy_fields(w, attributes);
                }
                setpt(w, c"a".as_ptr().cast_mut(), start);
                setpt(w, c"b".as_ptr().cast_mut(), end);
                setnum(
                    w,
                    c"height".as_ptr().cast_mut(),
                    height + ((finish - height) * x) / len,
                );
                setnum(w, c"thickness".as_ptr().cast_mut(), thickness);
                if fabs(((finish - height) * (y - x)) / len) > 0.01f64 {
                    setnum(
                        w,
                        c"heightB".as_ptr().cast_mut(),
                        height + ((finish - height) * y) / len,
                    );
                } else {
                    unset(w, c"heightB".as_ptr().cast_mut());
                }
                if !(strcmp(kind, c"wall".as_ptr().cast_mut()) == 0) {
                    setstr(w, c"kind".as_ptr().cast_mut(), kind);
                }
                if merge {
                    let mut joined: bool = false;
                    w = join_end(p, w, start, false, &raw mut joined);
                    w = join_end(p, w, end, joined, null_mut::<bool>());
                }
                if first.is_null() {
                    first = w;
                }
            }
            i += 1;
        }
    }
    free(spans as *mut c_void);
    return if !first.is_null() || !interactive {
        first
    } else {
        covered
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Interval {
    pub lo: f64,
    pub hi: f64,
}
unsafe extern "C" fn cmp_interval(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Interval)).lo - (*(b as *mut Interval)).lo;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn wall_stretch(
    p: *mut Json,
    w: *mut Json,
    want: f64,
    lo: *mut f64,
    hi: *mut f64,
) {
    let a: V = pt(w, c"a".as_ptr().cast_mut());
    let b: V = pt(w, c"b".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let len: f64 = dist(a, b);
    let mut s0: f64 = 0.0f64;
    let mut s1: f64 = len;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let t: *mut Json = at(walls, i);
                if t == w
                    || !is(
                        t,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < 2 {
                        {
                            let q: V = pt(
                                t,
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            if dist(q, closest(q, a, b)) >= 0.5f64 {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            let s: f64 = dot(sub(q, a), unit(sub(b, a)));
                            if s <= 0.5f64 || s >= len - 0.5f64 {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if s < want {
                                s0 = fmax(s0, s);
                            } else {
                                s1 = fmin(s1, s);
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    (*lo) = s0;
    (*hi) = s1;
}

#[no_mangle]
pub unsafe extern "C" fn opening_span(
    p: *mut Json,
    w: *mut Json,
    want: f64,
    lo: *mut f64,
    hi: *mut f64,
) {
    let mut s0: f64 = 0.0;
    let mut s1: f64 = 0.0;
    wall_stretch(p, w, want, &raw mut s0, &raw mut s1);
    let margin: f64 = fmin(
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
        (s1 - s0) / 4.0f64,
    );
    (*lo) = s0 + margin;
    (*hi) = s1 - margin;
}

#[no_mangle]
pub unsafe extern "C" fn place_opening(
    p: *mut Json,
    w: *mut Json,
    o: *mut Json,
    want: f64,
) -> bool {
    if w.is_null()
        || o.is_null()
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let sill: f64 = num(o, c"sill".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    if width <= 0.0f64
        || height <= 0.0f64
        || sill < 0.0f64
        || sill + height
            > fmax(
                num(w, c"height".as_ptr().cast_mut()),
                num(w, c"heightB".as_ptr().cast_mut()),
            ) + 0.01f64
    {
        return false;
    }
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut start: f64 = 0.0;
    let mut end: f64 = 0.0;
    let mut best: f64 = f64::INFINITY;
    opening_span(p, w, want, &raw mut start, &raw mut end);
    start += width / 2.0f64;
    end -= width / 2.0f64;
    let h0: f64 = num(w, c"height".as_ptr().cast_mut());
    let h1: f64 = number(w, c"heightB".as_ptr().cast_mut(), h0);
    if fabs(h1 - h0) > 1e-05f64 {
        let threshold: f64 = (((sill + height) - h0) * length(vec(w))) / (h1 - h0);
        if h1 > h0 {
            start = fmax(start, threshold + width / 2.0f64);
        } else {
            end = fmin(end, threshold - width / 2.0f64);
        }
    }
    if start > end + 1e-06f64 {
        return false;
    }
    let blocked: *mut Interval = (resize(
        null_mut::<c_void>(),
        (((count(ops) as usize) + 1usize) * size_of::<Interval>()),
    ) as *mut Interval);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ops) {
            {
                let t: *mut Json = at(ops, i);
                if t == o
                    || ((*id(o) as i32) != 0
                        && (is(t, c"id".as_ptr().cast_mut(), id(o)) as i32) != 0)
                    || !is(t, c"wallId".as_ptr().cast_mut(), id(w))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let center: f64 = num(t, c"offset".as_ptr().cast_mut());
                let r: f64 = (num(t, c"width".as_ptr().cast_mut()) + width) / 2.0f64 + 2.0f64;
                (*blocked.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Interval {
                    lo: center - r,
                    hi: center + r,
                };
            }
            i += 1;
        }
    }
    qsort(
        blocked as *mut c_void,
        n as usize,
        size_of::<Interval>(),
        cmp_interval as *mut c_void,
    );
    (*blocked.offset(n as isize)) = Interval { lo: end, hi: end };
    {
        let mut i: i32 = 0;
        while i <= n && start <= end + 1e-06f64 {
            {
                let hi: f64 = fmin(end, (*blocked.offset(i as isize)).lo);
                if hi >= start - 1e-06f64 {
                    let candidate: f64 = clamp(want, start, hi);
                    if fabs(candidate - want) < fabs(best - want) {
                        best = candidate;
                    }
                }
                start = fmax(start, (*blocked.offset(i as isize)).hi);
            }
            i += 1;
        }
    }
    free(blocked as *mut c_void);
    if !(fpclassify(2, 1, -1i32, -2i32, 0, best as f64) <= 0) {
        return false;
    }
    setstr(o, c"wallId".as_ptr().cast_mut(), id(w));
    setnum(o, c"offset".as_ptr().cast_mut(), best);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn add_level(p: *mut Json, from: *mut Json, basement: bool) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(levels) >= 256 {
        return null_mut::<Json>();
    }
    let l: *mut Json = create(p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
    let mut name: [i8; 48] = [0; 48];
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 48]>(),
        c"Floor %d".as_ptr().cast_mut(),
        count(levels)
            - (if (is(
                at(levels, 0),
                c"kind".as_ptr().cast_mut(),
                c"basement".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                0
            }),
    );
    setstr(
        l,
        c"name".as_ptr().cast_mut(),
        if (basement as i32) != 0 {
            c"Basement".as_ptr().cast_mut()
        } else {
            (&raw mut name as *mut i8)
        },
    );
    setstr(
        l,
        c"kind".as_ptr().cast_mut(),
        if (basement as i32) != 0 {
            c"basement".as_ptr().cast_mut()
        } else {
            c"floor".as_ptr().cast_mut()
        },
    );
    setnum(
        l,
        c"height".as_ptr().cast_mut(),
        num(settings(p), c"ceilingHeight".as_ptr().cast_mut()),
    );
    setnum(
        l,
        c"floorThickness".as_ptr().cast_mut(),
        num(settings(p), c"floorThickness".as_ptr().cast_mut()),
    );
    if basement {
        memmove(
            (*levels).child.offset(1isize) as *mut c_void,
            (*levels).child as *mut c_void,
            (((count(levels) - 1) as usize) * size_of::<*mut Json>()),
        );
        (*(*levels).child.offset(0isize)) = l;
        let foundation: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
        setstr(
            foundation,
            c"type".as_ptr().cast_mut(),
            c"basement".as_ptr().cast_mut(),
        );
        setstr(foundation, c"levelId".as_ptr().cast_mut(), id(l));
        setbool(foundation, c"built".as_ptr().cast_mut(), true);
        setbool(foundation, c"auto".as_ptr().cast_mut(), false);
        setnum(
            foundation,
            c"basementHeight".as_ptr().cast_mut(),
            num(l, c"height".as_ptr().cast_mut()),
        );
    }
    restack(p);
    if !from.is_null() {
        derive_walls(p, from, l, basement);
    }
    return l;
}

#[no_mangle]
pub unsafe extern "C" fn ring_area(q: *mut V, n: i32) -> f64 {
    let mut a: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            a += cross(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize));
            i += 1;
        }
    }
    return a * 0.5f64;
}

/* One flag per outline edge. Ignore duplicate, fractional and stale indices. */

#[no_mangle]
pub unsafe extern "C" fn edge_flags(indices: *mut Json, n: i32) -> *mut bool {
    if n <= 0 {
        return null_mut::<bool>();
    }
    let flags: *mut bool =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<bool>())) as *mut bool);
    memset(flags as *mut c_void, 0, ((n as usize) * size_of::<bool>()));
    if !indices.is_null() && (*indices).kind == ARRAY {
        {
            let mut i: i32 = 0;
            while i < count(indices) {
                {
                    let value: *mut Json = at(indices, i);
                    if ((*value).kind == NUMBER
                        && (*value).number >= 0.0f64
                        && (*value).number < (n as f64)
                        && floor((*value).number) == (*value).number)
                    {
                        (*flags.offset(((*value).number as i32) as isize)) = true;
                    }
                }
                i += 1;
            }
        }
    }
    return flags;
}

#[no_mangle]
pub unsafe extern "C" fn normalize_outline(pts: *mut Json) -> bool {
    let n: i32 = count(pts);
    if pts.is_null() || (*pts).kind != ARRAY || n < 3 || n > 2048 {
        return false;
    }
    let q: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    {
        let mut i: i32 = 0;
        while i < n {
            (*q.offset(i as isize)) = xy(at(pts, i));
            i += 1;
        }
    }
    let reverse: bool = ring_area(q, n) < 0.0f64;
    if reverse {
        {
            let mut i: i32 = 0;
            while i < n / 2 {
                {
                    let t: V = *q.offset(i as isize);
                    (*q.offset(i as isize)) = *q.offset((n - i - 1) as isize);
                    (*q.offset((n - i - 1) as isize)) = t;
                }
                i += 1;
            }
        }
    }
    let ok: bool = simple_outline(q, n);
    if (reverse as i32) != 0 && (ok as i32) != 0 {
        {
            let mut i: i32 = 0;
            while i < n / 2 {
                {
                    let t: *mut Json = *(*pts).child.offset(i as isize);
                    (*(*pts).child.offset(i as isize)) = *(*pts).child.offset((n - i - 1) as isize);
                    (*(*pts).child.offset((n - i - 1) as isize)) = t;
                }
                i += 1;
            }
        }
    }
    free(q as *mut c_void);
    return ok;
}

unsafe fn simple_outline(q: *mut V, n: i32) -> bool {
    if n < 3 || ring_area(q, n) < 1.0f64 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = *q.offset(i as isize);
                let b: V = *q.offset(((i + 1) % n) as isize);
                let u: V = sub(b, a);
                if length(u) < 0.01f64 {
                    return false;
                }
                {
                    let mut j: i32 = i + 2;
                    'cycle2: while j < n {
                        {
                            if i == 0 && j == n - 1 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let c: V = *q.offset(j as isize);
                            let d: V = *q.offset(((j + 1) % n) as isize);
                            let v0: V = sub(d, c);
                            let den: f64 = cross(u, v0);
                            if fabs(den) < 1e-08f64 {
                                if dist(c, closest(c, a, b)) < 0.001f64
                                    || dist(d, closest(d, a, b)) < 0.001f64
                                    || dist(a, closest(a, c, d)) < 0.001f64
                                    || dist(b, closest(b, c, d)) < 0.001f64
                                {
                                    return false;
                                }
                            } else {
                                let s: f64 = cross(sub(c, a), v0) / den;
                                let t: f64 = cross(sub(c, a), u) / den;
                                if s >= 0.0f64 && s <= 1.0f64 && t >= 0.0f64 && t <= 1.0f64 {
                                    return false;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn renumber(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut value: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                if !is(
                    level,
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                value += 1;
                let name: *mut i8 = text(level, c"name".as_ptr().cast_mut());
                if strncmp(name, c"Floor ".as_ptr().cast_mut(), 6usize) != 0
                    || (*name.offset(6isize)) == 0
                    || (*name.offset(
                        (6usize + strspn(name.offset(6isize), c"0123456789".as_ptr().cast_mut()))
                            as isize,
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut buf: [i8; 40] = [0; 40];
                snprintf(
                    &raw mut buf as *mut i8,
                    size_of::<[i8; 40]>(),
                    c"Floor %d".as_ptr().cast_mut(),
                    value,
                );
                setstr(level, c"name".as_ptr().cast_mut(), &raw mut buf as *mut i8);
            }
            i += 1;
        }
    }
    restack(p);
}

#[no_mangle]
pub unsafe extern "C" fn can_exchange_levels(p: *mut Json, first: i32, second: i32) -> bool {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    return first != second
        && (is(
            at(levels, first),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && (is(
            at(levels, second),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn exchange_levels(p: *mut Json, first: i32, second: i32) -> bool {
    if !can_exchange_levels(p, first, second) {
        return false;
    }
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(a, first);
    let r: *mut Json = at(a, second);
    (*(*a).child.offset(first as isize)) = r;
    (*(*a).child.offset(second as isize)) = l;
    renumber(p);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn new_floor(
    p: *mut Json,
    index: i32,
    from: *mut Json,
    options: *mut Json,
) -> *mut Json {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let current: *mut Json = at(a, index);
    if index < 0
        || index > count(a)
        || (!current.is_null()
            && !is(
                current,
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ))
    {
        return null_mut::<Json>();
    }
    let l: *mut Json = add_level(p, null_mut::<Json>(), false);
    if l.is_null() {
        return null_mut::<Json>();
    }
    if !current.is_null() {
        memmove(
            (*a).child.offset(index as isize).offset(1isize) as *mut c_void,
            (*a).child.offset(index as isize) as *mut c_void,
            ((((*a).n - index - 1) as usize) * size_of::<*mut Json>()),
        );
        (*(*a).child.offset(index as isize)) = l;
    }
    if (*text(options, c"name".as_ptr().cast_mut())) != 0 {
        setstr(
            l,
            c"name".as_ptr().cast_mut(),
            text(options, c"name".as_ptr().cast_mut()),
        );
    }
    if num(options, c"height".as_ptr().cast_mut()) > 0.0f64 {
        setnum(
            l,
            c"height".as_ptr().cast_mut(),
            num(options, c"height".as_ptr().cast_mut()),
        );
    }
    if num(options, c"floorThickness".as_ptr().cast_mut()) > 0.0f64 {
        setnum(
            l,
            c"floorThickness".as_ptr().cast_mut(),
            num(options, c"floorThickness".as_ptr().cast_mut()),
        );
    }
    renumber(p);
    if !from.is_null() {
        derive_walls(p, from, l, false);
    }
    return l;
}

#[no_mangle]
pub unsafe extern "C" fn insert_level(p: *mut Json, index: i32) -> bool {
    let l: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    return !l.is_null() && !new_floor(p, index, l, null_mut::<Json>()).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn can_delete_level(p: *mut Json, l: *mut Json) -> bool {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if l.is_null() || count(a) < 2 {
        return false;
    }
    let mut floors: i32 = 0;
    let mut present: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                {
                    let place = &raw mut present;
                    *place = ((*place as i32) | ((at(a, i) == l) as i32)) != 0;
                    *place
                };
                if is(
                    at(a, i),
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) {
                    floors += 1;
                }
            }
            i += 1;
        }
    }
    return (present as i32) != 0
        && (!is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) || floors > 1);
}

#[no_mangle]
pub unsafe extern "C" fn delete_level(p: *mut Json, index: i32) -> bool {
    let a: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(a, index);
    if !can_delete_level(p, l) {
        return false;
    }
    let level: *mut i8 = id(l);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(p) {
            {
                let arr: *mut Json = at(p, i);
                if arr == a || (*arr).kind != ARRAY {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = count(arr) - 1;
                    'cycle2: while j >= 0 {
                        {
                            let o: *mut Json = at(arr, j);
                            if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                                {
                                    j -= 1;
                                    continue 'cycle2;
                                }
                            }
                            clear_layer(p, o);
                            erase_materials(p, o);
                            if strcmp((*arr).key, c"walls".as_ptr().cast_mut()) == 0
                                || strcmp((*arr).key, c"objects".as_ptr().cast_mut()) == 0
                            {
                                erase(p, o);
                            } else {
                                remove_at(arr, j);
                            }
                        }
                        j -= 1;
                    }
                }
            }
            i += 1;
        }
    }
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if is(f, c"levelId".as_ptr().cast_mut(), level) {
        setbool(f, c"built".as_ptr().cast_mut(), false);
        setbool(f, c"auto".as_ptr().cast_mut(), false);
        unset(f, c"levelId".as_ptr().cast_mut());
        if option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
            unset(settings(p), c"grade".as_ptr().cast_mut());
        }
    }
    remove_at(a, index);
    renumber(p);
    return true;
}

unsafe fn main_layer(type_: *mut Json) -> *mut Json {
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    return at(
        layers,
        clamp(
            num(type_, c"main".as_ptr().cast_mut()),
            0.0f64,
            (count(layers) - 1) as f64,
        ) as i32,
    );
}

unsafe fn wall_type_named(types: *mut Json, want: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(types) {
            if _stricmp(text(at(types, i), c"name".as_ptr().cast_mut()), want) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn sized_wall_type(p: *mut Json, type_: *mut Json, width: f64) -> *mut Json {
    let now: f64 = type_width(type_);
    if (type_.is_null()
        || !(fpclassify(2, 1, -1i32, -2i32, 0, width as f64) <= 0)
        || width <= 0.0f64
        || width > 1200.0f64
        || fabs(width - now) <= 0.001f64)
    {
        return type_;
    }
    let types: *mut Json = get(p, c"wallTypes".as_ptr().cast_mut());
    let base: *mut Json = main_layer(type_);
    if base.is_null() {
        return type_;
    }
    let adjusted: f64 = fmax(
        0.0625f64,
        round(((num(base, c"thickness".as_ptr().cast_mut()) + width) - now) * 10000.0f64)
            / 10000.0f64,
    );
    if fabs(adjusted - num(base, c"thickness".as_ptr().cast_mut())) < 1e-05f64 {
        return type_;
    }
    let candidate: *mut Json = copy(type_);
    setnum(
        main_layer(candidate),
        c"thickness".as_ptr().cast_mut(),
        adjusted,
    );
    {
        let mut i: i32 = 0;
        while i < count(types) {
            {
                let t: *mut Json = at(types, i);
                if num(t, c"main".as_ptr().cast_mut())
                    == num(candidate, c"main".as_ptr().cast_mut())
                    && (is(
                        t,
                        c"use".as_ptr().cast_mut(),
                        text(candidate, c"use".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (same_data(
                        get(t, c"layers".as_ptr().cast_mut()),
                        get(candidate, c"layers".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                {
                    drop(candidate);
                    return t;
                }
            }
            i += 1;
        }
    }
    if count(types) >= MAX_WALL_TYPES {
        drop(candidate);
        return null_mut::<Json>();
    }
    let mut root: [i8; 256] = [0; 256];
    let mut measure: [i8; 64] = [0; 64];
    let mut title: [i8; 384] = [0; 384];
    snprintf(
        &raw mut root as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s".as_ptr().cast_mut(),
        text(type_, c"name".as_ptr().cast_mut()),
    );
    let size: *mut i8 = strrchr(&raw mut root as *mut i8, 40);
    if !size.is_null()
        && size > (&raw mut root as *mut i8)
        && (*size.offset(-1i32 as isize) as i32) == 32
        && (*(&raw mut root as *mut i8).offset((strlen(&raw mut root as *mut i8) - 1usize) as isize)
            as i32)
            == 41
    {
        (*size.offset(-1i32 as isize)) = 0 as i8;
    }
    plan_length(&raw mut measure as *mut i8, type_width(candidate), p);
    snprintf(
        &raw mut title as *mut i8,
        size_of::<[i8; 384]>(),
        c"%s (%s)".as_ptr().cast_mut(),
        &raw mut root as *mut i8,
        &raw mut measure as *mut i8,
    );
    {
        let mut k: i32 = 2;
        while wall_type_named(types, &raw mut title as *mut i8) {
            snprintf(
                &raw mut title as *mut i8,
                size_of::<[i8; 384]>(),
                c"%s (%s) %d".as_ptr().cast_mut(),
                &raw mut root as *mut i8,
                &raw mut measure as *mut i8,
                k,
            );
            k += 1;
        }
    }
    let out: *mut Json = create(p, c"wallTypes".as_ptr().cast_mut(), null_mut::<i8>());
    copy_fields(out, candidate);
    setstr(out, c"name".as_ptr().cast_mut(), &raw mut title as *mut i8);
    drop(candidate);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn apply_wall_type(p: *mut Json, w: *mut Json, type_: *mut Json) -> bool {
    if w.is_null()
        || get(w, c"a".as_ptr().cast_mut()).is_null()
        || get(w, c"thickness".as_ptr().cast_mut()).is_null()
        || type_.is_null()
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let mut width: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            width += num(at(layers, i), c"thickness".as_ptr().cast_mut());
            i += 1;
        }
    }
    if width <= 0.0f64 || width > 1000.0f64 {
        return false;
    }
    setnum(w, c"thickness".as_ptr().cast_mut(), width);
    setstr(w, c"typeId".as_ptr().cast_mut(), id(type_));
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(w) {
            if strcmp((*at(w, i)).key, c"typeAuto".as_ptr().cast_mut()) == 0 {
                remove_at(w, i);
                break 'cycle2;
            }
            i += 1;
        }
    }
    let mut faces: Faces = detect(p, text(w, c"levelId".as_ptr().cast_mut()));
    orient_wall_layers(p, w, &raw mut faces);
    free_faces(&raw mut faces);
    return true;
}
