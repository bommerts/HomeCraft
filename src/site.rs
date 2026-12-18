use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
pub struct TerrainCache {
    pub field: *mut TerrainField,
    pub perimeter: *mut Json,
    pub stamp: u64,
    pub last_z: f64,
    pub frozen: bool,
    pub has_z: bool,
}
#[no_mangle]
pub unsafe extern "C" fn terrain_forget(d: *mut Document) {
    if (*d).terrain_cache.is_null() {
        return;
    }
    terrain_free((*(*d).terrain_cache).field);
    drop((*(*d).terrain_cache).perimeter);
    free((*d).terrain_cache as *mut c_void);
    (*d).terrain_cache = null_mut::<TerrainCache>();
}

#[no_mangle]
pub unsafe extern "C" fn terrain_reset(d: *mut Document) {
    terrain_forget(d);
    (*d).terrain_cache =
        (resize(null_mut::<c_void>(), size_of::<TerrainCache>()) as *mut TerrainCache);
    (*(*d).terrain_cache) = zeroed::<TerrainCache>();
    if !option(
        get((*d).plan, c"terrain".as_ptr().cast_mut()),
        c"autoRebuild".as_ptr().cast_mut(),
        true,
    ) {
        terrain_rebuild(d);
    }
}

unsafe fn surface_stamp(p: *mut Json) -> u64 {
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let mut keys: [*mut i8; 15] = [
        c"perimeter".as_ptr().cast_mut(),
        c"points".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"modifiers".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
        c"smoothing".as_ptr().cast_mut(),
        c"pad".as_ptr().cast_mut(),
        c"padMargin".as_ptr().cast_mut(),
        c"datum".as_ptr().cast_mut(),
        c"elevationMode".as_ptr().cast_mut(),
        c"surfaceAt".as_ptr().cast_mut(),
        c"refPoint".as_ptr().cast_mut(),
        c"quality".as_ptr().cast_mut(),
        c"triangles".as_ptr().cast_mut(),
        c"clipBuilding".as_ptr().cast_mut(),
    ];
    let mut stamp: u64 = json_stamp(0u64, get(settings(p), c"grade".as_ptr().cast_mut()));
    stamp = json_stamp(stamp, property(p, c"foundation.grade".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 15]>() / size_of::<*mut i8>()) as i32)) {
            stamp = json_stamp(
                stamp,
                get(t, *(&raw mut keys as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    let mut sets: [*mut i8; 6] = [
        c"walls".as_ptr().cast_mut(),
        c"wallTypes".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"paved".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
    ];
    stamp = json_stamp(stamp, get(site_floor(p), c"id".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            stamp = json_stamp(
                stamp,
                get(p, *(&raw mut sets as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    return stamp;
}

unsafe fn clear_field(cache: *mut TerrainCache) {
    if cache.is_null() {
        return;
    }
    terrain_free((*cache).field);
    (*cache).field = null_mut::<TerrainField>();
    (*cache).frozen = false;
}

unsafe fn cached_field(d: *mut Document) -> *mut TerrainField {
    let p: *mut Json = (*d).plan;
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    let cache: *mut TerrainCache = (*d).terrain_cache;
    if cache.is_null() || t.is_null() || (flag(t, c"cleared".as_ptr().cast_mut()) as i32) != 0 {
        clear_field(cache);
        return null_mut::<TerrainField>();
    }
    let freeze: bool = !option(t, c"autoRebuild".as_ptr().cast_mut(), true);
    if (freeze as i32) != 0 && ((*cache).frozen as i32) != 0 && !(*cache).field.is_null() {
        return (*cache).field;
    }
    let stamp: u64 = surface_stamp(p);
    if (*cache).field.is_null() || (*cache).stamp != stamp {
        clear_field(cache);
        (*cache).field = terrain_compute(p);
        (*cache).stamp = stamp;
    }
    (*cache).frozen = freeze;
    return (*cache).field;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_rebuild(d: *mut Document) {
    clear_field((*d).terrain_cache);
    cached_field(d);
}

#[no_mangle]
pub unsafe extern "C" fn terrain_commit(d: *mut Document) {
    let cache: *mut TerrainCache = (*d).terrain_cache;
    if cache.is_null() {
        return;
    }
    let t: *mut Json = get((*d).plan, c"terrain".as_ptr().cast_mut());
    if t.is_null() || (flag(t, c"cleared".as_ptr().cast_mut()) as i32) != 0 {
        clear_field(cache);
    } else if !option(t, c"autoRebuild".as_ptr().cast_mut(), true) {
        cached_field(d);
    } else {
        (*cache).frozen = false;
    }
}

#[no_mangle]
pub unsafe extern "C" fn terrain_outdated(d: *mut Document) -> bool {
    let c: *mut TerrainCache = (*d).terrain_cache;
    let t: *mut Json = get((*d).plan, c"terrain".as_ptr().cast_mut());
    return !t.is_null()
        && !flag(t, c"cleared".as_ptr().cast_mut())
        && !option(t, c"autoRebuild".as_ptr().cast_mut(), true)
        && !c.is_null()
        && !(*c).field.is_null()
        && ((*c).frozen as i32) != 0
        && (*c).stamp != surface_stamp((*d).plan);
}

// Editing an automatic boundary fixes it in place. Reading its handles must
// leave it automatic so later additions can still expand the site.

#[no_mangle]
pub unsafe extern "C" fn site_perimeter(t: *mut Json) -> *mut Json {
    let pts: *mut Json = get(t, c"perimeter".as_ptr().cast_mut());
    let c: *mut TerrainCache = app.doc.terrain_cache;
    if c.is_null()
        || t.is_null()
        || t != get(plan(), c"terrain".as_ptr().cast_mut())
        || count(pts) >= 3
    {
        return pts;
    }
    let b: Bounds = site_perimeter_bounds(plan());
    if !b.valid {
        return null_mut::<Json>();
    }
    let mut q: [V; 4] = [b.lo, v(b.hi.x, b.lo.y), b.hi, v(b.lo.x, b.hi.y)];
    if (*c).perimeter.is_null() {
        (*c).perimeter = node(ARRAY);
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V; 4]>() / size_of::<V>()) as i32)) {
            if i < count((*c).perimeter) {
                setxy(
                    at((*c).perimeter, i),
                    *(&raw mut q as *mut V).offset(i as isize),
                );
            } else {
                push(
                    (*c).perimeter,
                    point(*(&raw mut q as *mut V).offset(i as isize)),
                );
            }
            i += 1;
        }
    }
    return (*c).perimeter;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_field(p: *mut Json) -> *mut TerrainField {
    if p != app.doc.plan || app.doc.terrain_cache.is_null() {
        return terrain_compute(p);
    }
    let f: *mut TerrainField = cached_field(&raw mut app.doc);
    if !f.is_null() {
        (*f).refs += 1;
    }
    return f;
}

#[no_mangle]
pub unsafe extern "C" fn site_default_elevation(q: V) -> f64 {
    let cache: *mut TerrainCache = app.doc.terrain_cache;
    if !cache.is_null() && ((*cache).has_z as i32) != 0 {
        return (*cache).last_z;
    }
    let f: *mut TerrainField = terrain_field(plan());
    let z: f64 = terrain_value(f, q);
    terrain_free(f);
    return if units(plan()) >= MM {
        (round(z * 2.54f64) / 2.54f64)
    } else {
        round(z)
    };
}

#[no_mangle]
pub unsafe extern "C" fn site_last_elevation(z: f64) {
    let cache: *mut TerrainCache = app.doc.terrain_cache;
    if !cache.is_null() {
        (*cache).last_z = z;
        (*cache).has_z = true;
    }
}

#[no_mangle]
pub unsafe extern "C" fn site_prefs(p: *mut Json) -> *mut Json {
    let mut def: *mut Json = copy(property(app.lib.data, c"site.defaults".as_ptr().cast_mut()));
    if def.is_null() {
        def = node(OBJECT);
    }
    merge_fields(def, get(settings(p), c"site".as_ptr().cast_mut()));
    return def;
}

unsafe fn initial_terrain(p: *mut Json) -> *mut Json {
    let cfg: *mut Json = site_prefs(p);
    let mut t: *mut Json = copy(property(app.lib.data, c"site.terrain".as_ptr().cast_mut()));
    if t.is_null() {
        t = node(OBJECT);
    }
    setstr(t, c"id".as_ptr().cast_mut(), c"terrain".as_ptr().cast_mut());
    setbool(
        t,
        c"pad".as_ptr().cast_mut(),
        option(cfg, c"pad".as_ptr().cast_mut(), true),
    );
    setnum(
        t,
        c"padMargin".as_ptr().cast_mut(),
        number(cfg, c"padMargin".as_ptr().cast_mut(), 60.0f64),
    );
    setstr(
        t,
        c"material".as_ptr().cast_mut(),
        text(cfg, c"terrainMaterial".as_ptr().cast_mut()),
    );
    setstr(
        t,
        c"skirtMaterial".as_ptr().cast_mut(),
        text(cfg, c"skirtMaterial".as_ptr().cast_mut()),
    );
    setnum(
        t,
        c"skirt".as_ptr().cast_mut(),
        number(cfg, c"skirt".as_ptr().cast_mut(), 24.0f64),
    );
    setbool(t, c"showContours".as_ptr().cast_mut(), true);
    put(t, c"contourInterval".as_ptr().cast_mut(), node(NIL));
    put(t, c"primaryEvery".as_ptr().cast_mut(), node(NIL));
    drop(cfg);
    return t;
}

#[no_mangle]
pub unsafe extern "C" fn terrain_edit() -> *mut Json {
    let mut t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
    if t.is_null() || (*t).kind != OBJECT {
        t = put(
            plan(),
            c"terrain".as_ptr().cast_mut(),
            initial_terrain(plan()),
        );
    }
    let mut groups: [*mut i8; 5] = [
        c"perimeter".as_ptr().cast_mut(),
        c"points".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"modifiers".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            ensure(
                t,
                *(&raw mut groups as *mut *mut i8).offset(i as isize),
                ARRAY,
            );
            i += 1;
        }
    }
    setbool(t, c"cleared".as_ptr().cast_mut(), false);
    return t;
}

unsafe fn bound_value(o: *mut Json, key: *mut i8, def: f64, lo: f64, hi: f64) {
    let x: f64 = number(o, key, f32::NAN as f64);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0) || x < lo || x > hi) {
        setnum(
            o,
            key,
            clamp(
                (if (fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0) {
                    x
                } else {
                    def
                }),
                lo,
                hi,
            ),
        );
    }
}

unsafe fn site_coord(q: *mut Json) -> bool {
    if q.is_null() || (*q).kind != OBJECT {
        return false;
    }
    bound_value(
        q,
        c"x".as_ptr().cast_mut(),
        0.0f64,
        -10000000.0f64,
        10000000.0f64,
    );
    bound_value(
        q,
        c"y".as_ptr().cast_mut(),
        0.0f64,
        -10000000.0f64,
        10000000.0f64,
    );
    return true;
}

// Consecutive clicks closer than half an inch do not form a segment.
// Compact in place, keeping surviving points and their references stable.

unsafe fn clean_route(a: *mut Json, closed: bool) -> i32 {
    if a.is_null() || (*a).kind != ARRAY {
        return 0;
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let q: *mut Json = at(a, i);
                if (site_coord(q) as i32) != 0 && (n == 0 || dist(xy(q), xy(at(a, n - 1))) > 0.5f64)
                {
                    (*(*a).child.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = q;
                } else {
                    drop(q);
                }
            }
            i += 1;
        }
    }
    if ((closed as i32) != 0 && n > 2 && dist(xy(at(a, 0)), xy(at(a, n - 1))) <= 0.5f64) {
        drop(at(a, {
            let place = &raw mut n;
            *place -= 1;
            *place
        }));
    }
    (*a).n = n;
    return n;
}

unsafe fn bound_gates(f: *mut Json) {
    let gates: *mut Json = get(f, c"gates".as_ptr().cast_mut());
    if gates.is_null() {
        return;
    }
    if (*gates).kind != ARRAY {
        unset(f, c"gates".as_ptr().cast_mut());
        return;
    }
    let total: f64 = site_path_length(
        get(f, c"pts".as_ptr().cast_mut()),
        flag(f, c"closed".as_ptr().cast_mut()),
    );
    {
        let mut i: i32 = count(gates) - 1;
        'cycle1: while i >= 0 {
            {
                let g: *mut Json = at(gates, i);
                if (*g).kind != OBJECT || total < 12.0f64 {
                    remove_at(gates, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                bound_value(
                    g,
                    c"width".as_ptr().cast_mut(),
                    42.0f64,
                    12.0f64,
                    if num(g, c"width".as_ptr().cast_mut()) > total {
                        fmax(12.0f64, total - 12.0f64)
                    } else {
                        total
                    },
                );
                let r: f64 = num(g, c"width".as_ptr().cast_mut()) / 2.0f64;
                bound_value(g, c"s".as_ptr().cast_mut(), 0.0f64, r, total - r);
            }
            i -= 1;
        }
    }
    if count(gates) == 0 {
        unset(f, c"gates".as_ptr().cast_mut());
    }
}

unsafe fn clean_site_item(o: *mut Json, group: *mut i8, loading: bool) -> bool {
    if (*o).kind != OBJECT {
        return false;
    }
    if (*id(o)) == 0 {
        assign_entity_id(o, group);
    }
    if strcmp(group, c"points".as_ptr().cast_mut()) == 0 {
        if !site_coord(get(o, c"p".as_ptr().cast_mut())) {
            return false;
        }
        bound_value(
            o,
            c"z".as_ptr().cast_mut(),
            0.0f64,
            -10000000.0f64,
            10000000.0f64,
        );
        return true;
    }
    let mut closed: bool = flag(o, c"closed".as_ptr().cast_mut());
    if strcmp(group, c"modifiers".as_ptr().cast_mut()) == 0 {
        if !is(o, c"kind".as_ptr().cast_mut(), c"hill".as_ptr().cast_mut())
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"valley".as_ptr().cast_mut(),
            )
            && !is(o, c"kind".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut())
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"raised".as_ptr().cast_mut(),
            )
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"lowered".as_ptr().cast_mut(),
            )
            && !is(o, c"kind".as_ptr().cast_mut(), c"hole".as_ptr().cast_mut())
        {
            return false;
        }
        bound_value(
            o,
            c"height".as_ptr().cast_mut(),
            48.0f64,
            -1000000.0f64,
            1000000.0f64,
        );
        if site_coord(get(o, c"c".as_ptr().cast_mut())) {
            bound_value(o, c"r".as_ptr().cast_mut(), 60.0f64, 0.0f64, 1000000.0f64);
            return num(o, c"r".as_ptr().cast_mut()) >= 6.0f64;
        }
        unset(o, c"c".as_ptr().cast_mut());
        closed = true;
    } else if strcmp(group, c"lines".as_ptr().cast_mut()) == 0 {
        bound_value(
            o,
            c"z".as_ptr().cast_mut(),
            0.0f64,
            -10000000.0f64,
            10000000.0f64,
        );
    } else if strcmp(group, c"paved".as_ptr().cast_mut()) == 0 {
        if is(
            o,
            c"shape".as_ptr().cast_mut(),
            c"polygon".as_ptr().cast_mut(),
        ) {
            setstr(o, c"shape".as_ptr().cast_mut(), c"area".as_ptr().cast_mut());
        }
        closed = is(o, c"shape".as_ptr().cast_mut(), c"area".as_ptr().cast_mut());
        if !closed && !is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
            setstr(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
        }
        if (loading as i32) != 0
            && get(
                property(app.lib.data, c"site.paved".as_ptr().cast_mut()),
                text(o, c"kind".as_ptr().cast_mut()),
            )
            .is_null()
        {
            setstr(o, c"kind".as_ptr().cast_mut(), c"path".as_ptr().cast_mut());
        }
        if (*text(o, c"material".as_ptr().cast_mut())) == 0 {
            setstr(
                o,
                c"material".as_ptr().cast_mut(),
                c"concrete".as_ptr().cast_mut(),
            );
        }
        bound_value(
            o,
            c"width".as_ptr().cast_mut(),
            48.0f64,
            1.0f64,
            100000.0f64,
        );
        bound_value(
            o,
            c"thickness".as_ptr().cast_mut(),
            4.0f64,
            0.01f64,
            240.0f64,
        );
        if !get(o, c"raise".as_ptr().cast_mut()).is_null() {
            bound_value(
                o,
                c"raise".as_ptr().cast_mut(),
                1.0f64,
                -10000.0f64,
                10000.0f64,
            );
        } else if loading {
            setnum(
                o,
                c"raise".as_ptr().cast_mut(),
                number(
                    get(
                        property(app.lib.data, c"site.paved".as_ptr().cast_mut()),
                        text(o, c"kind".as_ptr().cast_mut()),
                    ),
                    c"raise".as_ptr().cast_mut(),
                    1.0f64,
                ),
            );
        }
    } else if strcmp(group, c"terrainWalls".as_ptr().cast_mut()) == 0 {
        if (loading as i32) != 0
            && get(
                property(app.lib.data, c"site.walls".as_ptr().cast_mut()),
                text(o, c"kind".as_ptr().cast_mut()),
            )
            .is_null()
        {
            setstr(o, c"kind".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut());
        }
        if (*text(o, c"material".as_ptr().cast_mut())) == 0 {
            setstr(
                o,
                c"material".as_ptr().cast_mut(),
                c"concrete".as_ptr().cast_mut(),
            );
        }
        bound_value(o, c"height".as_ptr().cast_mut(), 24.0f64, 0.0f64, 2400.0f64);
        bound_value(
            o,
            c"thickness".as_ptr().cast_mut(),
            8.0f64,
            0.01f64,
            240.0f64,
        );
        closed = false;
    } else if strcmp(group, c"fences".as_ptr().cast_mut()) == 0 {
        if (loading as i32) != 0
            && get(
                property(app.lib.data, c"site.styles".as_ptr().cast_mut()),
                text(o, c"style".as_ptr().cast_mut()),
            )
            .is_null()
        {
            setstr(
                o,
                c"style".as_ptr().cast_mut(),
                c"privacy".as_ptr().cast_mut(),
            );
        }
        bound_value(o, c"height".as_ptr().cast_mut(), 72.0f64, 1.0f64, 600.0f64);
        bound_value(
            o,
            c"postSpacing".as_ptr().cast_mut(),
            96.0f64,
            12.0f64,
            1200.0f64,
        );
    } else if strcmp(group, c"breaks".as_ptr().cast_mut()) == 0 {
        closed = false;
    }
    let n: i32 = clean_route(get(o, c"pts".as_ptr().cast_mut()), closed);
    if (n < (if (closed as i32) != 0 { 3 } else { 2 })) {
        return false;
    }
    if strcmp(group, c"fences".as_ptr().cast_mut()) == 0 {
        bound_gates(o);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn site_normalize(p: *mut Json, loading: bool) {
    let mut t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if !t.is_null() && (*t).kind != OBJECT {
        unset(p, c"terrain".as_ptr().cast_mut());
        t = null_mut::<Json>();
    }
    if !t.is_null() {
        if (*id(t)) == 0 {
            setstr(t, c"id".as_ptr().cast_mut(), c"terrain".as_ptr().cast_mut());
        }
        let per: *mut Json = get(t, c"perimeter".as_ptr().cast_mut());
        if per.is_null() || (*per).kind != ARRAY || (count(per) != 0 && clean_route(per, true) < 3)
        {
            put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
        }
        if loading {
            let legacy: bool = num(t, c"contourInterval".as_ptr().cast_mut()) == 12.0f64
                && number(t, c"primaryEvery".as_ptr().cast_mut(), 5.0f64) == 5.0f64
                && !flag(t, c"customContours".as_ptr().cast_mut());
            if legacy {
                put(t, c"contourInterval".as_ptr().cast_mut(), node(NIL));
                put(t, c"primaryEvery".as_ptr().cast_mut(), node(NIL));
            }
            if !is(
                t,
                c"elevationMode".as_ptr().cast_mut(),
                c"auto".as_ptr().cast_mut(),
            ) && !is(
                t,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            ) && !is(
                t,
                c"elevationMode".as_ptr().cast_mut(),
                c"contour0".as_ptr().cast_mut(),
            ) && !is(
                t,
                c"elevationMode".as_ptr().cast_mut(),
                c"pad".as_ptr().cast_mut(),
            ) {
                setstr(
                    t,
                    c"elevationMode".as_ptr().cast_mut(),
                    (if (fpclassify(
                        2,
                        1,
                        -1i32,
                        -2i32,
                        0,
                        number(t, c"datum".as_ptr().cast_mut(), f32::NAN as f64) as f64,
                    ) <= 0)
                    {
                        c"pad".as_ptr().cast_mut()
                    } else {
                        c"auto".as_ptr().cast_mut()
                    }),
                );
            }
            let base: *mut Json = initial_terrain(p);
            {
                let mut i: i32 = 0;
                while i < count(base) {
                    {
                        let item: *mut Json = at(base, i);
                        if get(t, (*item).key).is_null() {
                            put(t, (*item).key, copy(item));
                        }
                    }
                    i += 1;
                }
            }
            drop(base);
        }
        if !get(t, c"refPoint".as_ptr().cast_mut()).is_null()
            && !site_coord(get(t, c"refPoint".as_ptr().cast_mut()))
        {
            unset(t, c"refPoint".as_ptr().cast_mut());
        }
        if (fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            number(t, c"contourInterval".as_ptr().cast_mut(), f32::NAN as f64) as f64,
        ) <= 0)
        {
            bound_value(
                t,
                c"contourInterval".as_ptr().cast_mut(),
                12.0f64,
                0.1f64,
                1000000.0f64,
            );
        }
        if (fpclassify(
            2,
            1,
            -1i32,
            -2i32,
            0,
            number(t, c"primaryEvery".as_ptr().cast_mut(), f32::NAN as f64) as f64,
        ) <= 0)
        {
            bound_value(
                t,
                c"primaryEvery".as_ptr().cast_mut(),
                5.0f64,
                1.0f64,
                1000.0f64,
            );
        }
        if !get(t, c"contourSmoothing".as_ptr().cast_mut()).is_null() {
            bound_value(
                t,
                c"contourSmoothing".as_ptr().cast_mut(),
                1.0f64,
                0.0f64,
                6.0f64,
            );
        }
        if !get(t, c"triangles".as_ptr().cast_mut()).is_null() {
            bound_value(
                t,
                c"triangles".as_ptr().cast_mut(),
                32000.0f64,
                200.0f64,
                124000.0f64,
            );
        }
        if !get(t, c"padMargin".as_ptr().cast_mut()).is_null() {
            bound_value(
                t,
                c"padMargin".as_ptr().cast_mut(),
                60.0f64,
                0.0f64,
                100000.0f64,
            );
        }
        if !get(t, c"skirt".as_ptr().cast_mut()).is_null() {
            bound_value(
                t,
                c"skirt".as_ptr().cast_mut(),
                24.0f64,
                0.0f64,
                1000000.0f64,
            );
        }
    }
    let mut groups: [*mut i8; 8] = [
        c"points".as_ptr().cast_mut(),
        c"lines".as_ptr().cast_mut(),
        c"modifiers".as_ptr().cast_mut(),
        c"breaks".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"paved".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        'cycle2: while (k < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            {
                let parent: *mut Json = if k < 4 { t } else { p };
                let list: *mut Json = get(
                    parent,
                    *(&raw mut groups as *mut *mut i8).offset(k as isize),
                );
                if list.is_null() {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                if (*list).kind != ARRAY {
                    put(
                        parent,
                        *(&raw mut groups as *mut *mut i8).offset(k as isize),
                        node(ARRAY),
                    );
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let mut n: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < count(list) {
                        {
                            let o: *mut Json = at(list, i);
                            if clean_site_item(
                                o,
                                *(&raw mut groups as *mut *mut i8).offset(k as isize),
                                loading,
                            ) {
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
                (*list).n = n;
            }
            k += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn site_is_open(o: *mut Json) -> bool {
    let g: *mut i8 = entity_group(plan(), o);
    if strcmp(g, c"paved".as_ptr().cast_mut()) == 0 {
        return is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
    }
    if strcmp(g, c"terrainWalls".as_ptr().cast_mut()) == 0
        || strcmp(g, c"breaks".as_ptr().cast_mut()) == 0
    {
        return true;
    }
    return !flag(o, c"closed".as_ptr().cast_mut())
        && (strcmp(g, c"propertyLines".as_ptr().cast_mut()) == 0
            || strcmp(g, c"lines".as_ptr().cast_mut()) == 0
            || strcmp(g, c"fences".as_ptr().cast_mut()) == 0);
}

#[no_mangle]
pub unsafe extern "C" fn site_is_path(o: *mut Json) -> bool {
    let g: *mut i8 = entity_group(plan(), o);
    return strcmp(g, c"paved".as_ptr().cast_mut()) == 0
        || strcmp(g, c"fences".as_ptr().cast_mut()) == 0
        || strcmp(g, c"terrainWalls".as_ptr().cast_mut()) == 0
        || strcmp(g, c"propertyLines".as_ptr().cast_mut()) == 0
        || strcmp(g, c"lines".as_ptr().cast_mut()) == 0
        || strcmp(g, c"modifiers".as_ptr().cast_mut()) == 0
        || strcmp(g, c"breaks".as_ptr().cast_mut()) == 0
        || strcmp(g, c"terrain".as_ptr().cast_mut()) == 0;
}

#[no_mangle]
pub unsafe extern "C" fn site_offset(path: *mut Json, width: f64, closed: bool) -> *mut Json {
    let result: *mut Json = node(ARRAY);
    let n: i32 = count(path);
    if n < 2 {
        return result;
    }
    {
        let mut i: i32 = 0;
        while i < count(path) {
            {
                let p: V = xy(at(path, i));
                let a: V = xy(at(path, ((i + n) - 1) % n));
                let b: V = xy(at(path, (i + 1) % n));
                let mut n1: V = perp(unit(sub(p, a)));
                let mut n2: V = perp(unit(sub(b, p)));
                if i == 0 && !closed {
                    n1 = n2;
                }
                if i == n - 1 && !closed {
                    n2 = n1;
                }
                let normal: V = add(n1, n2);
                let denom: f64 = dot(normal, n2);
                if denom < 0.125f64 {
                    push(result, point(add(p, mul(n1, width))));
                    push(result, point(add(p, mul(n2, width))));
                } else {
                    push(result, point(add(p, mul(normal, width / denom))));
                }
            }
            i += 1;
        }
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn site_polygon(o: *mut Json) -> *mut Json {
    if !is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
        return site_path(o, true);
    }
    let line: *mut Json = site_path(o, false);
    let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
    let ring: *mut Json = site_offset(line, r, false);
    let other: *mut Json = site_offset(line, -r, false);
    {
        let mut i: i32 = count(other) - 1;
        while i >= 0 {
            push(ring, copy(at(other, i)));
            i -= 1;
        }
    }
    drop(line);
    drop(other);
    return ring;
}

unsafe fn curved_shape(cmd: i32) -> bool {
    return cmd == SITE_ROUND
        || cmd == SITE_KIDNEY
        || cmd == SITE_BED_ROUND
        || cmd == SITE_BED_KIDNEY
        || cmd == SITE_GRASS_ROUND
        || cmd == SITE_POND_ROUND
        || cmd == SITE_POND_KIDNEY
        || cmd == SITE_STEP_ROUND;
}

#[no_mangle]
pub unsafe extern "C" fn site_shape_tool(cmd: i32) -> bool {
    return cmd == SITE_HILL
        || cmd == SITE_VALLEY
        || cmd == SITE_ELEVATION
        || (cmd >= SITE_FLAT && cmd <= SITE_HOLE)
        || cmd == SITE_DRIVE_LINE
        || cmd == SITE_WALK_LINE
        || cmd == SITE_POLYGON
        || (cmd >= SITE_ROUND && cmd <= SITE_STEP_ROUND);
}

#[no_mangle]
pub unsafe extern "C" fn site_spline(cmd: i32) -> bool {
    return (curved_shape(cmd) as i32) != 0
        || cmd == SITE_HILL
        || cmd == SITE_VALLEY
        || cmd == SITE_SPLINE
        || cmd == SITE_WALK_CURVE
        || cmd == SITE_DRIVE_CURVE
        || cmd == SITE_WALL_CURVE
        || cmd == SITE_RETAIN_CURVE
        || cmd == SITE_CURB_CURVE;
}

#[no_mangle]
pub unsafe extern "C" fn site_shape(cmd: i32, a: V, b: V) -> *mut Json {
    let kidney: bool = cmd == SITE_KIDNEY || cmd == SITE_BED_KIDNEY || cmd == SITE_POND_KIDNEY;
    let metric: bool = units(plan()) >= MM;
    let size: f64 = if cmd == SITE_ELEVATION {
        (if (metric as i32) != 0 {
            (600.0f64 / 25.4f64)
        } else {
            96.0f64
        })
    } else {
        (if cmd == SITE_DRIVE_LINE {
            144.0f64
        } else {
            (if cmd == SITE_WALK_LINE {
                48.0f64
            } else {
                (if cmd == SITE_STEP {
                    24.0f64
                } else {
                    (if (metric as i32) != 0 {
                        (4000.0f64 / 25.4f64)
                    } else {
                        120.0f64
                    })
                })
            })
        })
    };
    let mut center: V = mul(add(a, b), 0.5f64);
    let mut r: V = v(fabs(b.x - a.x) / 2.0f64, fabs(b.y - a.y) / 2.0f64);
    if r.x < 3.0f64 || r.y < 3.0f64 || dist(a, b) * fmax(0.002f64, tool_zoom()) < 6.0f64 {
        let area: f64 = if (metric as i32) != 0 {
            ((if (kidney as i32) != 0 {
                6.0f64
            } else {
                13.6f64
            }) / 0.00064516f64)
        } else {
            (((if (kidney as i32) != 0 { 67 } else { 150 }) * 144) as f64)
        };
        let h: f64 = if (curved_shape(cmd) as i32) != 0 {
            sqrt(
                area / (if (kidney as i32) != 0 {
                    2.6f64
                } else {
                    3.141592653589793f64
                }),
            )
        } else {
            (size / 2.0f64)
        };
        r = v(h, h);
        center = a;
    }
    if !curved_shape(cmd) {
        let box_: *mut Json = node(ARRAY);
        push(box_, point(sub(center, r)));
        push(box_, point(add(center, v(r.x, -r.y))));
        push(box_, point(add(center, r)));
        push(box_, point(add(center, v(-r.x, r.y))));
        return box_;
    }
    let mut curve: [V; 9] = [
        V {
            x: -1i32 as f64,
            y: -1i32 as f64,
        },
        V {
            x: 0.1f64,
            y: -1i32 as f64,
        },
        V {
            x: 1.0f64,
            y: -0.85f64,
        },
        V {
            x: 1.0f64,
            y: 0.35f64,
        },
        V {
            x: 0.55f64,
            y: 1.0f64,
        },
        V {
            x: -0.15f64,
            y: 0.9f64,
        },
        V {
            x: -0.2f64,
            y: 0.15f64,
        },
        V {
            x: -0.75f64,
            y: 0.1f64,
        },
        V {
            x: -1i32 as f64,
            y: -0.3f64,
        },
    ];
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while (i
            < (if (kidney as i32) != 0 {
                ((size_of::<[V; 9]>() / size_of::<V>()) as i32)
            } else {
                8
            }))
        {
            {
                let dir: V = if (kidney as i32) != 0 {
                    (*(&raw mut curve as *mut V).offset(i as isize))
                } else {
                    rotate(
                        v(1.0f64, 0.0f64),
                        (3.141592653589793f64 * (i as f64)) / 4.0f64,
                    )
                };
                let q: V = add(center, v(dir.x * r.x * 1.1f64, dir.y * r.y * 1.1f64));
                push(
                    ring,
                    point(v(
                        floor(q.x * 100.0f64 + 0.5f64) / 100.0f64,
                        floor(q.y * 100.0f64 + 0.5f64) / 100.0f64,
                    )),
                );
            }
            i += 1;
        }
    }
    return ring;
}

#[no_mangle]
pub unsafe extern "C" fn site_surface(p: *mut Json, o: *mut Json) -> *mut i8 {
    let paint: *mut i8 = surface_override(p, o, c"surface".as_ptr().cast_mut());
    return if (*paint as i32) != 0 {
        paint
    } else {
        (if (*text(o, c"material".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"material".as_ptr().cast_mut())
        } else {
            c"concrete".as_ptr().cast_mut()
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn site_run_length(o: *mut Json) -> f64 {
    if !flag(o, c"spline".as_ptr().cast_mut()) {
        return site_path_length(get(o, c"pts".as_ptr().cast_mut()), false);
    }
    let line: *mut Json = site_path(o, false);
    let result: f64 = site_path_length(line, false);
    drop(line);
    return result;
}

unsafe fn join_section(p: *mut Json, o: *mut Json) -> *mut Json {
    let list: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if (!is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut())
        || (flag(o, c"spline".as_ptr().cast_mut()) as i32) != 0
        || count(pts) < 2)
    {
        return o;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let other: *mut Json = at(list, i);
                let q: *mut Json = get(other, c"pts".as_ptr().cast_mut());
                if (other == o
                    || !is(
                        other,
                        c"shape".as_ptr().cast_mut(),
                        c"line".as_ptr().cast_mut(),
                    )
                    || !is(
                        other,
                        c"kind".as_ptr().cast_mut(),
                        text(o, c"kind".as_ptr().cast_mut()),
                    )
                    || (flag(other, c"spline".as_ptr().cast_mut()) as i32) != 0
                    || !(strcmp(site_surface(p, other), site_surface(p, o)) == 0)
                    || fabs(
                        num(o, c"width".as_ptr().cast_mut())
                            - num(other, c"width".as_ptr().cast_mut()),
                    ) > 0.5f64
                    || (flag(other, c"curb".as_ptr().cast_mut()) as i32)
                        != (flag(o, c"curb".as_ptr().cast_mut()) as i32)
                    || count(q) < 2
                    || count(q) + count(pts) > 4096)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut a: i32 = 0;
                    while a < 2 {
                        {
                            let mut b: i32 = 0;
                            'cycle3: while b < 2 {
                                {
                                    let end: V = xy(at(q, if a != 0 { 0 } else { (count(q) - 1) }));
                                    let start: V =
                                        xy(at(pts, if b != 0 { (count(pts) - 1) } else { 0 }));
                                    if dist(end, start) >= 1.0f64 {
                                        {
                                            b += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let joined: *mut Json = node(ARRAY);
                                    if a == 0 {
                                        {
                                            let mut j: i32 = 0;
                                            while j < count(q) {
                                                push(joined, copy(at(q, j)));
                                                j += 1;
                                            }
                                        }
                                    }
                                    {
                                        let mut j: i32 = 1;
                                        while j < count(pts) {
                                            {
                                                let k: i32 =
                                                    if a != 0 { (count(pts) - j) } else { j };
                                                push(
                                                    joined,
                                                    copy(at(
                                                        pts,
                                                        if b != 0 {
                                                            (count(pts) - k - 1)
                                                        } else {
                                                            k
                                                        },
                                                    )),
                                                );
                                            }
                                            j += 1;
                                        }
                                    }
                                    if a != 0 {
                                        {
                                            let mut j: i32 = 0;
                                            while j < count(q) {
                                                push(joined, copy(at(q, j)));
                                                j += 1;
                                            }
                                        }
                                    }
                                    put(other, c"pts".as_ptr().cast_mut(), joined);
                                    remove_at(list, count(list) - 1);
                                    return other;
                                }
                                b += 1;
                            }
                        }
                        a += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return o;
}

unsafe fn paved_kind(cmd: i32) -> *mut i8 {
    if cmd == DRIVE || cmd == SITE_DRIVE_CURVE || cmd == SITE_DRIVE_LINE {
        return c"driveway".as_ptr().cast_mut();
    }
    if cmd == SIDEWALK || cmd == SITE_WALK_CURVE || cmd == SITE_WALK_LINE {
        return c"sidewalk".as_ptr().cast_mut();
    }
    if cmd == SITE_PATH {
        return c"path".as_ptr().cast_mut();
    }
    if cmd >= SITE_BED && cmd <= SITE_BED_KIDNEY {
        return c"garden-bed".as_ptr().cast_mut();
    }
    if cmd == SITE_GRASS || cmd == SITE_GRASS_ROUND {
        return c"grass".as_ptr().cast_mut();
    }
    if cmd >= SITE_POND && cmd <= SITE_POND_KIDNEY {
        return c"pond".as_ptr().cast_mut();
    }
    if cmd == SITE_STEP || cmd == SITE_STEP_ROUND {
        return c"stepping".as_ptr().cast_mut();
    }
    return c"patio".as_ptr().cast_mut();
}

unsafe fn path_tool(cmd: i32) -> bool {
    return cmd == DRIVE
        || cmd == SIDEWALK
        || cmd == SITE_DRIVE_CURVE
        || cmd == SITE_WALK_CURVE
        || cmd == SITE_PATH;
}

#[no_mangle]
pub unsafe extern "C" fn site_placement(cmd: i32) -> bool {
    return cmd == DRIVE
        || cmd == SIDEWALK
        || cmd == SITE_POLYGON
        || (cmd >= SITE_DRIVE_CURVE && cmd <= SITE_FENCE);
}

unsafe fn paving_override(kind: *mut i8) -> *mut i8 {
    let mut names: [*mut i8; 6] = [
        c"path".as_ptr().cast_mut(),
        c"patio".as_ptr().cast_mut(),
        c"garden-bed".as_ptr().cast_mut(),
        c"pond".as_ptr().cast_mut(),
        c"grass".as_ptr().cast_mut(),
        c"stepping".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(kind, *(&raw mut names as *mut *mut i8).offset(i as isize)) == 0 {
                return (&raw mut app.site_preset.material as *mut [i8; 64]).offset(i as isize)
                    as *mut i8;
            }
            i += 1;
        }
    }
    return null_mut::<i8>();
}

unsafe fn new_paving_material(cfg: *mut Json, kind: *mut i8) -> *mut i8 {
    let custom: *mut i8 = paving_override(kind);
    if !custom.is_null() && (*custom as i32) != 0 {
        return custom;
    }
    if strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0 {
        return text(cfg, c"drivewayMaterial".as_ptr().cast_mut());
    }
    if strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0 {
        return text(cfg, c"sidewalkMaterial".as_ptr().cast_mut());
    }
    return text(
        get(
            property(app.lib.data, c"site.paved".as_ptr().cast_mut()),
            kind,
        ),
        c"material".as_ptr().cast_mut(),
    );
}

unsafe fn new_fence_style(cfg: *mut Json) -> *mut i8 {
    return if (*(&raw mut app.site_preset.style as *mut i8) as i32) != 0 {
        (&raw mut app.site_preset.style as *mut i8)
    } else {
        text(cfg, c"fenceStyle".as_ptr().cast_mut())
    };
}

unsafe fn default_fence_height(cfg: *mut Json, style: *mut i8) -> f64 {
    let type_: *mut Json = get(
        property(app.lib.data, c"site.styles".as_ptr().cast_mut()),
        style,
    );
    let height: f64 = number(type_, c"height".as_ptr().cast_mut(), 72.0f64);
    return if (is(cfg, c"fenceStyle".as_ptr().cast_mut(), style) as i32) != 0 {
        number(cfg, c"fenceHeight".as_ptr().cast_mut(), height)
    } else {
        height
    };
}

unsafe fn new_fence_height(cfg: *mut Json) -> f64 {
    if app.site_preset.height > 0.0f64 {
        return app.site_preset.height;
    }
    return default_fence_height(cfg, new_fence_style(cfg));
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NewFence {
    pub cfg: *mut Json,
    pub height: *mut Setting,
    pub previous: f64,
    pub style: [i8; 32],
}
unsafe extern "C" fn new_fence_changed(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut NewFence = context as *mut NewFence;
    let style: *mut i8 = text(changes, c"style".as_ptr().cast_mut());
    if (*style as i32) != 0 && !(strcmp(style, &raw mut (*d).style as *mut i8) == 0) {
        snprintf(
            &raw mut (*d).style as *mut i8,
            size_of::<[i8; 32]>(),
            c"%s".as_ptr().cast_mut(),
            style,
        );
        (*(*d).height).initial = default_fence_height((*d).cfg, style);
        if get(changes, c"height".as_ptr().cast_mut()).is_null()
            || num(changes, c"height".as_ptr().cast_mut()) == (*d).previous
        {
            unset(changes, c"height".as_ptr().cast_mut());
            refresh_inspector_field(h, c"height".as_ptr().cast_mut());
        }
    }
    (*d).previous = number(
        changes,
        c"height".as_ptr().cast_mut(),
        (*(*d).height).initial,
    );
}

unsafe fn new_site_options(cmd: i32, reset: bool) {
    if !site_placement(cmd) {
        return;
    }
    let fence: bool = cmd == SITE_FENCE;
    let kind: *mut i8 = paved_kind(cmd);
    let custom: *mut i8 = (if (fence as i32) != 0 {
        null_mut::<i8>()
    } else {
        paving_override(kind)
    });
    if reset {
        if fence {
            (*(&raw mut app.site_preset.style as *mut i8).offset(0isize)) = 0 as i8;
            app.site_preset.height = 0.0f64;
        } else if !custom.is_null() {
            (*custom) = 0 as i8;
        }
        return;
    }
    let cfg: *mut Json = site_prefs(plan());
    let draft: *mut Json = node(OBJECT);
    let style: *mut i8 = new_fence_style(cfg);
    let height: f64 = new_fence_height(cfg);
    let drive: bool = strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0;
    let walk: bool = strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0;
    let width_key: *mut i8 = if (drive as i32) != 0 {
        c"drivewayWidth".as_ptr().cast_mut()
    } else {
        (if (walk as i32) != 0 {
            c"sidewalkWidth".as_ptr().cast_mut()
        } else {
            c"pathWidth".as_ptr().cast_mut()
        })
    };
    let material_key: *mut i8 = if (drive as i32) != 0 {
        c"drivewayMaterial".as_ptr().cast_mut()
    } else {
        c"sidewalkMaterial".as_ptr().cast_mut()
    };
    let mut f: [Setting; 4] = [zeroed::<Setting>(); 4];
    let mut n: i32 = 0;
    if fence {
        setstr(draft, c"style".as_ptr().cast_mut(), style);
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("New fences"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut fence_styles as *mut i8,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("New fences"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: height,
            min: 12.0f64,
            max: 144.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("New fences"),
            path: c"_scope".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"New fences this session".as_ptr().cast_mut(),
            ..zeroed()
        };
    } else {
        if path_tool(cmd) {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("New paving"),
                path: c"width".as_ptr().cast_mut(),
                label: wide_ptr!("Width"),
                type_: POSITIVE,
                initial: num(cfg, width_key),
                min: (if (drive as i32) != 0 { 24 } else { 12 }) as f64,
                max: (if (drive as i32) != 0 { 600 } else { 240 }) as f64,
                ..zeroed()
            };
        }
        setstr(
            draft,
            c"material".as_ptr().cast_mut(),
            new_paving_material(cfg, kind),
        );
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("New paving"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: property(app.lib.data, c"site.materials".as_ptr().cast_mut()),
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("New paving"),
            path: c"_scope".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if custom.is_null() {
                c"Plan defaults".as_ptr().cast_mut()
            } else {
                (if (path_tool(cmd) as i32) != 0 {
                    c"Plan width, session material".as_ptr().cast_mut()
                } else {
                    c"New objects this session".as_ptr().cast_mut()
                })
            },
            ..zeroed()
        };
    }
    let mut ui: Inspector = Inspector {
        title: if (fence as i32) != 0 {
            wide_ptr!("New Fence Settings")
        } else {
            wide_ptr!("New Paving Settings")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..zeroed()
    };
    let mut d: NewFence = NewFence {
        cfg: cfg,
        height: (&raw mut f as *mut Setting).offset(1isize),
        previous: height,
        ..zeroed()
    };
    if fence {
        snprintf(
            &raw mut d.style as *mut i8,
            size_of::<[i8; 32]>(),
            c"%s".as_ptr().cast_mut(),
            style,
        );
        ui.on_edit = new_fence_changed as *mut c_void;
        ui.context = &raw mut d as *mut c_void;
    }
    if inspect_settings(&raw mut ui) {
        if fence {
            if !is(draft, c"style".as_ptr().cast_mut(), style) {
                snprintf(
                    &raw mut app.site_preset.style as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(draft, c"style".as_ptr().cast_mut()),
                );
                app.site_preset.height = 0.0f64;
            }
            if !get(draft, c"height".as_ptr().cast_mut()).is_null() {
                app.site_preset.height = num(draft, c"height".as_ptr().cast_mut());
            }
        } else {
            let width: bool = !get(draft, c"width".as_ptr().cast_mut()).is_null()
                && fabs(num(cfg, width_key) - num(draft, c"width".as_ptr().cast_mut())) > 1e-06f64;
            let material: bool = !is(
                draft,
                c"material".as_ptr().cast_mut(),
                new_paving_material(cfg, kind),
            );
            if !custom.is_null() && (material as i32) != 0 {
                snprintf(
                    custom,
                    size_of::<[i8; 64]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(draft, c"material".as_ptr().cast_mut()),
                );
            }
            if (width as i32) != 0 || (custom.is_null() && (material as i32) != 0) {
                let site: *mut Json = ensure(settings(plan()), c"site".as_ptr().cast_mut(), OBJECT);
                if width {
                    setnum(site, width_key, num(draft, c"width".as_ptr().cast_mut()));
                }
                if custom.is_null() && (material as i32) != 0 {
                    setstr(
                        site,
                        material_key,
                        text(draft, c"material".as_ptr().cast_mut()),
                    );
                }
                changed(true);
            }
        }
    }
    drop(cfg);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn site_create(p: *mut Json, cmd: i32, pts: *mut Json) -> *mut Json {
    let line: bool = path_tool(cmd);
    let open: bool = ((line as i32) != 0
        || cmd == SITE_LINE
        || cmd == SITE_SPLINE
        || cmd == SITE_BREAK
        || cmd == SITE_FENCE
        || cmd == SITE_PROPERTY
        || (cmd >= SITE_WALL && cmd <= SITE_CURB_CURVE));
    if (count(pts) < (if (open as i32) != 0 { 2 } else { 3 })) {
        return null_mut::<Json>();
    }
    let cfg: *mut Json = site_prefs(p);
    let mut o: *mut Json = null_mut::<Json>();
    let mut t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if cmd == SITE_BOUNDARY
        || cmd == SITE_LINE
        || cmd == SITE_HILL
        || cmd == SITE_VALLEY
        || (cmd >= SITE_SPLINE && cmd <= SITE_HOLE)
    {
        if t.is_null() || (*t).kind != OBJECT {
            t = put(p, c"terrain".as_ptr().cast_mut(), initial_terrain(p));
        }
        setbool(t, c"cleared".as_ptr().cast_mut(), false);
        if cmd == SITE_BOUNDARY {
            put(t, c"perimeter".as_ptr().cast_mut(), copy(pts));
            drop(cfg);
            return t;
        }
        if cmd == SITE_BREAK {
            o = create(t, c"breaks".as_ptr().cast_mut(), null_mut::<i8>());
        } else if cmd == SITE_SPLINE || cmd == SITE_LINE || cmd == SITE_ELEVATION {
            o = create(t, c"lines".as_ptr().cast_mut(), null_mut::<i8>());
            setnum(o, c"z".as_ptr().cast_mut(), 0.0f64);
            setbool(o, c"closed".as_ptr().cast_mut(), cmd == SITE_ELEVATION);
            setbool(o, c"spline".as_ptr().cast_mut(), cmd == SITE_SPLINE);
        } else {
            o = create(t, c"modifiers".as_ptr().cast_mut(), null_mut::<i8>());
            let k: *mut i8 = if cmd == SITE_HILL {
                c"hill".as_ptr().cast_mut()
            } else {
                (if cmd == SITE_VALLEY {
                    c"valley".as_ptr().cast_mut()
                } else {
                    (if cmd == SITE_FLAT {
                        c"flat".as_ptr().cast_mut()
                    } else {
                        (if cmd == SITE_RAISED {
                            c"raised".as_ptr().cast_mut()
                        } else {
                            (if cmd == SITE_LOWERED {
                                c"lowered".as_ptr().cast_mut()
                            } else {
                                c"hole".as_ptr().cast_mut()
                            })
                        })
                    })
                })
            };
            setstr(o, c"kind".as_ptr().cast_mut(), k);
            let attr: *mut i8 = if cmd == SITE_HILL {
                c"hillHeight".as_ptr().cast_mut()
            } else {
                (if cmd == SITE_VALLEY {
                    c"valleyDepth".as_ptr().cast_mut()
                } else {
                    (if cmd == SITE_RAISED {
                        c"raisedHeight".as_ptr().cast_mut()
                    } else {
                        (if cmd == SITE_LOWERED {
                            c"loweredDepth".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    })
                })
            };
            setnum(o, c"height".as_ptr().cast_mut(), num(cfg, attr));
            if site_spline(cmd) {
                setbool(o, c"spline".as_ptr().cast_mut(), true);
            }
        }
    } else if cmd == SITE_PROPERTY {
        o = create(p, c"propertyLines".as_ptr().cast_mut(), null_mut::<i8>());
        setbool(o, c"closed".as_ptr().cast_mut(), count(pts) > 2);
        setbool(o, c"showBearings".as_ptr().cast_mut(), true);
    } else if cmd == SITE_FENCE {
        o = create(p, c"fences".as_ptr().cast_mut(), null_mut::<i8>());
        setstr(o, c"style".as_ptr().cast_mut(), new_fence_style(cfg));
        setnum(o, c"height".as_ptr().cast_mut(), new_fence_height(cfg));
        setnum(
            o,
            c"postSpacing".as_ptr().cast_mut(),
            number(cfg, c"postSpacing".as_ptr().cast_mut(), 96.0f64),
        );
    } else if cmd >= SITE_WALL && cmd <= SITE_CURB_CURVE {
        let curb: bool = cmd >= SITE_CURB;
        let kind: *mut i8 = if (curb as i32) != 0 {
            c"curb".as_ptr().cast_mut()
        } else {
            (if cmd >= SITE_RETAIN {
                c"retaining".as_ptr().cast_mut()
            } else {
                c"wall".as_ptr().cast_mut()
            })
        };
        o = create(p, c"terrainWalls".as_ptr().cast_mut(), null_mut::<i8>());
        let type_: *mut Json = get(
            property(app.lib.data, c"site.walls".as_ptr().cast_mut()),
            kind,
        );
        setstr(o, c"kind".as_ptr().cast_mut(), kind);
        setnum(
            o,
            c"height".as_ptr().cast_mut(),
            num(
                cfg,
                if (curb as i32) != 0 {
                    c"curbHeight".as_ptr().cast_mut()
                } else {
                    c"terrainWallHeight".as_ptr().cast_mut()
                },
            ),
        );
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            num(type_, c"thickness".as_ptr().cast_mut()),
        );
        setstr(
            o,
            c"material".as_ptr().cast_mut(),
            text(type_, c"material".as_ptr().cast_mut()),
        );
        setbool(
            o,
            c"spline".as_ptr().cast_mut(),
            cmd == SITE_WALL_CURVE || cmd == SITE_RETAIN_CURVE || cmd == SITE_CURB_CURVE,
        );
    } else {
        o = create(p, c"paved".as_ptr().cast_mut(), null_mut::<i8>());
        let kind: *mut i8 = paved_kind(cmd);
        let type_: *mut Json = get(
            property(app.lib.data, c"site.paved".as_ptr().cast_mut()),
            kind,
        );
        let drive: bool = strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0;
        let walk: bool = strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0;
        setstr(o, c"kind".as_ptr().cast_mut(), kind);
        setstr(
            o,
            c"shape".as_ptr().cast_mut(),
            if (line as i32) != 0 {
                c"line".as_ptr().cast_mut()
            } else {
                c"area".as_ptr().cast_mut()
            },
        );
        setstr(
            o,
            c"material".as_ptr().cast_mut(),
            new_paving_material(cfg, kind),
        );
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            num(
                cfg,
                if (drive as i32) != 0 {
                    c"drivewayWidth".as_ptr().cast_mut()
                } else {
                    (if (walk as i32) != 0 {
                        c"sidewalkWidth".as_ptr().cast_mut()
                    } else {
                        c"pathWidth".as_ptr().cast_mut()
                    })
                },
            ),
        );
        setnum(
            o,
            c"raise".as_ptr().cast_mut(),
            num(type_, c"raise".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            if (drive as i32) != 0 || (walk as i32) != 0 || (line as i32) != 0 {
                num(
                    cfg,
                    if (drive as i32) != 0 {
                        c"drivewayThickness".as_ptr().cast_mut()
                    } else {
                        (if (walk as i32) != 0 {
                            c"sidewalkThickness".as_ptr().cast_mut()
                        } else {
                            c"pavingThickness".as_ptr().cast_mut()
                        })
                    },
                )
            } else {
                num(type_, c"thickness".as_ptr().cast_mut())
            },
        );
        setbool(
            o,
            c"curb".as_ptr().cast_mut(),
            (drive as i32) != 0 && (flag(cfg, c"drivewayCurb".as_ptr().cast_mut()) as i32) != 0,
        );
        setnum(
            o,
            c"curbHeight".as_ptr().cast_mut(),
            num(cfg, c"curbHeight".as_ptr().cast_mut()),
        );
        setbool(o, c"spline".as_ptr().cast_mut(), site_spline(cmd));
    }
    put(o, c"pts".as_ptr().cast_mut(), copy(pts));
    drop(cfg);
    if (cmd == SITE_FENCE || cmd == SITE_PROPERTY || cmd == SITE_LINE || cmd == SITE_SPLINE)
        && count(pts) >= 4
        && dist(xy(at(pts, 0)), xy(at(pts, count(pts) - 1))) < 0.5f64
    {
        setbool(o, c"closed".as_ptr().cast_mut(), true);
        remove_at(get(o, c"pts".as_ptr().cast_mut()), count(pts) - 1);
    }
    return if cmd == DRIVE || cmd == SIDEWALK {
        join_section(p, o)
    } else {
        o
    };
}

unsafe extern "C" fn finish_site(pts: *mut Json) {
    let cmd: i32 = app.variant;
    let edit: *mut Json = node(OBJECT);
    let height: bool = cmd == SITE_LINE || cmd == SITE_SPLINE || cmd == SITE_ELEVATION;
    if height {
        let mut q: V = xy(at(pts, 0));
        if cmd == SITE_ELEVATION && count(pts) == 4 {
            q = mul(add(q, xy(at(pts, 2))), 0.5f64);
        }
        setnum(edit, c"z".as_ptr().cast_mut(), site_default_elevation(q));
        let mut form: Form = Form {
            title: wide_ptr!("Elevation"),
            ..zeroed()
        };
        field(
            &raw mut form,
            edit,
            c"z".as_ptr().cast_mut(),
            wide_ptr!("Elevation"),
            DISTANCE,
        );
        if !ask(&raw mut form) {
            drop(edit);
            return;
        }
    }
    let o: *mut Json = site_create(plan(), cmd, pts);
    if !o.is_null() {
        if cmd == SITE_PROPERTY {
            setbool(
                o,
                c"closed".as_ptr().cast_mut(),
                count(pts) > count(get(o, c"pts".as_ptr().cast_mut())),
            );
        }
        if cmd == SITE_BOUNDARY {
            set_tool(SELECT_TOOL);
        }
        if height {
            site_last_elevation(num(edit, c"z".as_ptr().cast_mut()));
        }
        merge_fields(o, edit);
        select_one(o);
        changed(true);
    }
    drop(edit);
}

#[no_mangle]
pub unsafe extern "C" fn site_sketch() -> bool {
    return app.view == PLAN_VIEW
        && app.sketch_done == (finish_site as *mut c_void)
        && app.edit_mode == 0;
}

#[no_mangle]
pub unsafe extern "C" fn site_closes() -> bool {
    return (app.sketch_closed as i32) != 0
        || app.variant == SITE_PROPERTY
        || app.variant == SITE_FENCE
        || app.variant == SITE_LINE
        || app.variant == SITE_SPLINE;
}

#[no_mangle]
pub unsafe extern "C" fn site_motion(raw: V, keys: u64) {
    let ctrl: bool = (keys & 8u64) != 0u64 || (keydown(17) as i32) != 0;
    let shift: bool = (keys & 4u64) != 0u64 || (keydown(16) as i32) != 0;
    app.end = snap_position(
        raw,
        (app.sketch != (null_mut::<c_void>() as *mut Json)),
        ctrl,
        keydown(83),
        shift,
    );
    if (count(app.sketch) >= 3
        && (site_closes() as i32) != 0
        && dist(xy(at(app.sketch, 0)), raw) * tool_zoom() < 10.0f64)
    {
        app.end = {
            let value = xy(at(app.sketch, 0));
            app.snapped = value;
            value
        };
        app.snap_active = true;
        app.snap_kind = SNAP_END;
    }
}

#[no_mangle]
pub unsafe extern "C" fn site_vertex(raw: V, keys: u64) {
    site_motion(raw, keys);
    let n: i32 = count(app.sketch);
    let pos: V = app.end;
    if (n >= 3
        && (site_closes() as i32) != 0
        && dist(pos, xy(at(app.sketch, 0))) * tool_zoom() < 10.0f64)
    {
        if !app.sketch_closed {
            push(app.sketch, copy(at(app.sketch, 0)));
        }
        sketch_key(13);
        return;
    }
    if n != 0 && (dist(app.start, pos) < 0.5f64 || n >= 1024) {
        return;
    }
    if n == 0 {
        select_one(null_mut::<Json>());
    }
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    sketch_point(v(
        round(pos.x * 1000.0f64) / 1000.0f64,
        round(pos.y * 1000.0f64) / 1000.0f64,
    ));
}

#[no_mangle]
pub unsafe extern "C" fn site_key(key: i32) -> bool {
    if !site_sketch() || app.sketch.is_null() {
        return false;
    }
    let n: i32 = count(app.sketch);
    if key == 8 || key == 46 {
        if (*(&raw mut app.typed as *mut i8)) != 0 {
            (*(&raw mut app.typed as *mut i8)
                .offset((strlen(&raw mut app.typed as *mut i8) - 1usize) as isize)) = 0 as i8;
        } else if n > 1 {
            remove_at(app.sketch, n - 1);
            app.start = xy(at(app.sketch, n - 2));
            site_motion(app.mouse, 0u64);
        } else {
            cancel_drag();
        }
    } else if key == 27 {
        if (*(&raw mut app.typed as *mut i8)) != 0 {
            (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
        } else if n
            >= (if (app.sketch_closed as i32) != 0 {
                3
            } else {
                2
            })
        {
            sketch_key(13);
        } else {
            cancel_drag();
        }
    } else if key == 13 && (*(&raw mut app.typed as *mut i8) as i32) != 0 {
        let mut len: f64 = 0.0f64;
        let ok: bool = read_field_number(
            &raw mut app.typed as *mut i8,
            DISTANCE,
            units(plan()),
            &raw mut len,
        );
        (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
        if ((ok as i32) != 0 && len >= 0.5f64 && len < 100000000.0f64) {
            let u: V = if dist(app.end, app.start) > 0.001f64 {
                unit(sub(app.end, app.start))
            } else {
                v(1.0f64, 0.0f64)
            };
            let p: V = add(app.start, mul(u, len));
            sketch_point(v(
                round(p.x * 1000.0f64) / 1000.0f64,
                round(p.y * 1000.0f64) / 1000.0f64,
            ));
            if !app.sketch.is_null() {
                app.end = app.start;
            }
        }
    } else if (key == 13
        && n < (if (app.sketch_closed as i32) != 0 {
            3
        } else {
            2
        }))
    {
        cancel_drag();
    } else {
        return false;
    }
    redraw();
    status();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn site_preview(pts: *mut Json) -> *mut Json {
    let cmd: i32 = app.variant;
    let o: *mut Json = node(OBJECT);
    let mut result: *mut Json = null_mut::<Json>();
    put(o, c"pts".as_ptr().cast_mut(), copy(pts));
    setbool(o, c"spline".as_ptr().cast_mut(), site_spline(cmd));
    if path_tool(cmd) {
        let cfg: *mut Json = site_prefs(plan());
        let kind: *mut i8 = paved_kind(cmd);
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            num(
                cfg,
                if strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0 {
                    c"drivewayWidth".as_ptr().cast_mut()
                } else {
                    (if strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0 {
                        c"sidewalkWidth".as_ptr().cast_mut()
                    } else {
                        c"pathWidth".as_ptr().cast_mut()
                    })
                },
            ),
        );
        setstr(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
        result = site_polygon(o);
        drop(cfg);
    } else {
        result = site_path(o, site_shape_tool(cmd));
    }
    drop(o);
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn site_draw(a: V, b: V) -> bool {
    if !site_shape_tool(app.variant) {
        return false;
    }
    let pts: *mut Json = site_shape(app.variant, a, b);
    finish_site(pts);
    drop(pts);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn site_click(p: V) -> bool {
    if app.variant != SITE_SET_REF {
        return false;
    }
    let t: *mut Json = terrain_edit();
    let q: V = snap_position(p, false, false, false, false);
    let f: *mut TerrainField = terrain_field(plan());
    let height: f64 = site_height(f, q, grade_height(plan()));
    terrain_free(f);
    setpt(t, c"refPoint".as_ptr().cast_mut(), q);
    setnum(
        t,
        c"surfaceAt".as_ptr().cast_mut(),
        round(height * 100.0f64) / 100.0f64,
    );
    setstr(
        t,
        c"elevationMode".as_ptr().cast_mut(),
        c"reference".as_ptr().cast_mut(),
    );
    set_tool(SELECT_TOOL);
    select_one(t);
    changed(true);
    return true;
}

unsafe fn cut_buildings() {
    let loops: *mut Json = site_footprints(plan());
    if count(loops) == 0 {
        drop(loops);
        notice(wide_ptr!(
            "No closed building footprint was found on the site floor."
        ));
        return;
    }
    let t: *mut Json = terrain_edit();
    let mods: *mut Json = ensure(t, c"modifiers".as_ptr().cast_mut(), ARRAY);
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(loops) {
            {
                let ring: *mut Json = at(loops, i);
                let mut exists: bool = false;
                {
                    let mut j: i32 = 0;
                    while j < count(mods) {
                        if is(
                            at(mods, j),
                            c"kind".as_ptr().cast_mut(),
                            c"hole".as_ptr().cast_mut(),
                        ) {
                            let q: *mut Json = get(at(mods, j), c"pts".as_ptr().cast_mut());
                            let mut same: bool = count(q) == count(ring);
                            {
                                let mut h: i32 = 0;
                                while h < count(ring) {
                                    if dist(xy(at(q, h)), xy(at(ring, h))) > 0.001f64 {
                                        same = false;
                                    }
                                    h += 1;
                                }
                            }
                            if same {
                                exists = true;
                            }
                        }
                        j += 1;
                    }
                }
                if exists {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let o: *mut Json = create(t, c"modifiers".as_ptr().cast_mut(), null_mut::<i8>());
                setstr(o, c"kind".as_ptr().cast_mut(), c"hole".as_ptr().cast_mut());
                setnum(o, c"height".as_ptr().cast_mut(), 0.0f64);
                put(o, c"pts".as_ptr().cast_mut(), copy(ring));
                any = true;
            }
            i += 1;
        }
    }
    drop(loops);
    if any {
        changed(true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn site_command(cmd: i32) -> bool {
    if cmd == NEW_SITE_OPTIONS || cmd == RESET_SITE_OPTIONS {
        new_site_options(app.variant, cmd == RESET_SITE_OPTIONS);
        if !visiting_specs() {
            redraw();
        }
        return true;
    }
    if cmd == SITE_DELETE {
        edit_command(SITE_CLEAR);
        return true;
    }
    if cmd == SITE_CONTOURS {
        let t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
        if t.is_null() || (item_locked(t) as i32) != 0 {
            return true;
        }
        setbool(
            t,
            c"showContours".as_ptr().cast_mut(),
            !option(t, c"showContours".as_ptr().cast_mut(), true),
        );
        changed(true);
        return true;
    }
    if cmd == SITE_DEL_REF {
        let t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
        if !get(t, c"refPoint".as_ptr().cast_mut()).is_null() {
            unset(t, c"refPoint".as_ptr().cast_mut());
            if is(
                t,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            ) {
                setstr(
                    t,
                    c"elevationMode".as_ptr().cast_mut(),
                    c"auto".as_ptr().cast_mut(),
                );
            }
            changed(true);
        }
        return true;
    }
    if cmd == SITE_CUT_HOUSE {
        cut_buildings();
        return true;
    }
    if cmd == SITE_SET_REF {
        show_site();
        start_variant(SITE_POINT, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == SITE_POINT {
        show_site();
        set_tool(cmd);
        return true;
    }
    if cmd != DRIVE
        && cmd != SIDEWALK
        && cmd != SITE_POLYGON
        && cmd != SITE_BOUNDARY
        && cmd != SITE_LINE
        && cmd != SITE_HILL
        && cmd != SITE_VALLEY
        && (cmd < SITE_SPLINE || cmd > SITE_CURB_CURVE)
    {
        return false;
    }
    show_site();
    if cmd == SITE_BOUNDARY && get(plan(), c"terrain".as_ptr().cast_mut()).is_null() {
        let t: *mut Json = terrain_edit();
        set_tool(SELECT_TOOL);
        select_one(t);
        changed(true);
        return true;
    }
    if site_shape_tool(cmd) {
        start_variant(RECT_TOOL, cmd, null_mut::<Json>());
    } else {
        let open: bool = ((path_tool(cmd) as i32) != 0
            || cmd == SITE_LINE
            || cmd == SITE_SPLINE
            || cmd == SITE_BREAK
            || cmd == SITE_PROPERTY
            || (cmd >= SITE_FENCE && cmd <= SITE_CURB_CURVE));
        let mut base: i32 = (if cmd >= SITE_BOUNDARY && cmd <= SITE_VALLEY {
            cmd
        } else {
            (if (open as i32) != 0 {
                LINE_TOOL
            } else {
                RECT_TOOL
            })
        });
        if cmd == DRIVE || cmd == SIDEWALK {
            base = cmd;
        }
        start_sketch(
            base,
            cmd,
            !open,
            finish_site as *mut c_void,
            null_mut::<Json>(),
        );
    }
    return true;
}

#[no_mangle]
pub static mut fence_styles: [i8; 133] = unsafe {
    [
        112i8, 105, 99, 107, 101, 116, 61, 80, 105, 99, 107, 101, 116, 124, 112, 114, 105, 118, 97,
        99, 121, 61, 80, 114, 105, 118, 97, 99, 121, 32, 98, 111, 97, 114, 100, 124, 115, 112, 108,
        105, 116, 45, 114, 97, 105, 108, 61, 83, 112, 108, 105, 116, 32, 114, 97, 105, 108, 124,
        99, 104, 97, 105, 110, 45, 108, 105, 110, 107, 61, 67, 104, 97, 105, 110, 32, 108, 105,
        110, 107, 124, 119, 114, 111, 117, 103, 104, 116, 45, 105, 114, 111, 110, 61, 87, 114, 111,
        117, 103, 104, 116, 32, 105, 114, 111, 110, 124, 104, 111, 114, 105, 122, 111, 110, 116,
        97, 108, 61, 72, 111, 114, 105, 122, 111, 110, 116, 97, 108, 32, 115, 108, 97, 116, 0,
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct GroundMeasure {
    pub f: *mut TerrainField,
    pub depth: f64,
    pub volume: f64,
    pub follow: bool,
    pub triangles: i32,
}
unsafe extern "C" fn ground_measure(data: *mut c_void, a: V, b: V, c: V) {
    let m: *mut GroundMeasure = data as *mut GroundMeasure;
    let area: f64 = fabs(cross(sub(b, a), sub(c, a))) * 0.5f64;
    let mean: f64 =
        (terrain_value((*m).f, a) + terrain_value((*m).f, b) + terrain_value((*m).f, c)) / 3.0f64;
    (*m).volume += area
        * ((*m).depth
            + (if ((*m).follow as i32) != 0 {
                0.0f64
            } else {
                (mean - (*(*m).f).low)
            }));
    (*m).triangles += 1;
}

unsafe fn describe_terrain(draft: *mut Json, t: *mut Json, f: *mut TerrainField) {
    let state: *mut i8 = if (flag(t, c"cleared".as_ptr().cast_mut()) as i32) != 0 {
        c"Cleared. Use Build Terrain to restore the surface."
            .as_ptr()
            .cast_mut()
    } else {
        (if f.is_null() {
            c"No surface".as_ptr().cast_mut()
        } else {
            (if (terrain_outdated(&raw mut app.doc) as i32) != 0 {
                c"Changed. Use Build Terrain to update the surface."
                    .as_ptr()
                    .cast_mut()
            } else {
                (if (option(t, c"autoRebuild".as_ptr().cast_mut(), true) as i32) != 0 {
                    c"Up to date".as_ptr().cast_mut()
                } else {
                    c"Up to date. Manual rebuild is on.".as_ptr().cast_mut()
                })
            })
        })
    };
    setstr(draft, c"_status".as_ptr().cast_mut(), state);
    let u: i32 = units(plan());
    let mut lo: [i8; 64] = [0; 64];
    let mut hi: [i8; 64] = [0; 64];
    let mut s: [i8; 200] = [0; 200];
    if !f.is_null() {
        plan_length(&raw mut lo as *mut i8, (*f).low, plan());
        plan_length(&raw mut hi as *mut i8, (*f).high, plan());
        snprintf(
            &raw mut s as *mut i8,
            size_of::<[i8; 200]>(),
            c"%s to %s".as_ptr().cast_mut(),
            &raw mut lo as *mut i8,
            &raw mut hi as *mut i8,
        );
        setstr(draft, c"_range".as_ptr().cast_mut(), &raw mut s as *mut i8);
        let mut m: GroundMeasure = GroundMeasure {
            f: f,
            depth: number(t, c"skirt".as_ptr().cast_mut(), 24.0f64),
            follow: is(
                t,
                c"skirtMode".as_ptr().cast_mut(),
                c"follow".as_ptr().cast_mut(),
            ),
            ..zeroed()
        };
        terrain_triangles(
            f,
            (*f).rings,
            ground_measure as *mut c_void,
            &raw mut m as *mut c_void,
        );
        snprintf(
            &raw mut s as *mut i8,
            size_of::<[i8; 200]>(),
            c"%d".as_ptr().cast_mut(),
            m.triangles,
        );
        setstr(
            draft,
            c"_triangles".as_ptr().cast_mut(),
            &raw mut s as *mut i8,
        );
        plan_length(&raw mut lo as *mut i8, (*f).dx, plan());
        setstr(draft, c"_size".as_ptr().cast_mut(), &raw mut lo as *mut i8);
        snprintf(
            &raw mut s as *mut i8,
            size_of::<[i8; 200]>(),
            if u >= MM {
                c"%.1f m\xc2\xb3".as_ptr().cast_mut()
            } else {
                c"%.1f cu yd".as_ptr().cast_mut()
            },
            if u >= MM {
                (m.volume * 0.0254f64 * 0.0254f64 * 0.0254f64)
            } else {
                (m.volume / 46656.0f64)
            },
        );
        setstr(draft, c"_volume".as_ptr().cast_mut(), &raw mut s as *mut i8);
        plan_length(&raw mut lo as *mut i8, (*f).datum, plan());
        setstr(draft, c"_datum".as_ptr().cast_mut(), &raw mut lo as *mut i8);
    }
    let per: *mut Json = if count(get(t, c"perimeter".as_ptr().cast_mut())) >= 3 {
        get(t, c"perimeter".as_ptr().cast_mut())
    } else {
        (if !f.is_null() {
            (*f).perimeter
        } else {
            null_mut::<Json>()
        })
    };
    if !per.is_null() {
        plan_length(&raw mut lo as *mut i8, site_path_length(per, true), plan());
        setstr(
            draft,
            c"_length".as_ptr().cast_mut(),
            &raw mut lo as *mut i8,
        );
        format_area(&raw mut lo as *mut i8, fabs(polygon_signed_area(per)), u);
        setstr(draft, c"_area".as_ptr().cast_mut(), &raw mut lo as *mut i8);
        setnum(draft, c"_edges".as_ptr().cast_mut(), count(per) as f64);
        let mut outside: i32 = 0;
        let mut groups: [*mut i8; 4] = [
            c"paved".as_ptr().cast_mut(),
            c"propertyLines".as_ptr().cast_mut(),
            c"fences".as_ptr().cast_mut(),
            c"terrainWalls".as_ptr().cast_mut(),
        ];
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let list: *mut Json = get(
                        plan(),
                        *(&raw mut groups as *mut *mut i8).offset(k as isize),
                    );
                    {
                        let mut i: i32 = 0;
                        while i < count(list) {
                            {
                                let a: *mut Json = get(at(list, i), c"pts".as_ptr().cast_mut());
                                {
                                    let mut j: i32 = 0;
                                    'cycle3: while j < count(a) {
                                        if !in_outline(per, xy(at(a, j)))
                                            && site_project(
                                                per,
                                                true,
                                                xy(at(a, j)),
                                                null_mut::<f64>(),
                                                null_mut::<V>(),
                                                null_mut::<i32>(),
                                            ) > 0.0001f64
                                        {
                                            outside += 1;
                                            break 'cycle3;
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
        setnum(draft, c"_outside".as_ptr().cast_mut(), outside as f64);
    }
    setnum(
        draft,
        c"_points".as_ptr().cast_mut(),
        count(get(t, c"points".as_ptr().cast_mut())) as f64,
    );
    setnum(
        draft,
        c"_lines".as_ptr().cast_mut(),
        count(get(t, c"lines".as_ptr().cast_mut())) as f64,
    );
    setnum(
        draft,
        c"_breaks".as_ptr().cast_mut(),
        count(get(t, c"breaks".as_ptr().cast_mut())) as f64,
    );
    setnum(
        draft,
        c"_mods".as_ptr().cast_mut(),
        count(get(t, c"modifiers".as_ptr().cast_mut())) as f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn terrain_settings() -> bool {
    let mut t: *mut Json = get(plan(), c"terrain".as_ptr().cast_mut());
    let draft: *mut Json = initial_terrain(plan());
    if !t.is_null() && (*t).kind == OBJECT {
        {
            let mut i: i32 = 0;
            while i < count(t) {
                {
                    let item: *mut Json = at(t, i);
                    if (*item).kind != ARRAY && (*item).kind != OBJECT && (*item).kind != NIL {
                        put(draft, (*item).key, copy(item));
                    }
                }
                i += 1;
            }
        }
    }
    let grade: f64 = number(
        settings(plan()),
        c"grade".as_ptr().cast_mut(),
        number(
            get(plan(), c"foundation".as_ptr().cast_mut()),
            c"grade".as_ptr().cast_mut(),
            -12i32 as f64,
        ),
    );
    setnum(draft, c"grade".as_ptr().cast_mut(), grade);
    let metric: bool = units(plan()) >= MM;
    let cleared: bool = flag(t, c"cleared".as_ptr().cast_mut());
    let field: *mut TerrainField = terrain_field(plan());
    describe_terrain(draft, t, field);
    let ref_: V = if !get(t, c"refPoint".as_ptr().cast_mut()).is_null() {
        pt(t, c"refPoint".as_ptr().cast_mut())
    } else {
        (if !field.is_null() {
            (*field).reference
        } else {
            v(0.0f64, 0.0f64)
        })
    };
    let z: f64 = if !field.is_null() {
        (*field).datum
    } else {
        0.0f64
    };
    let here: f64 = site_height(field, ref_, num(draft, c"grade".as_ptr().cast_mut()));
    terrain_free(field);
    let mats: *mut Json = property(app.lib.data, c"site.materials".as_ptr().cast_mut());
    let mut fields: [Setting; 54] = [Setting { page: wide_ptr!("Terrain"), path: c"grade".as_ptr().cast_mut(), label: wide_ptr!("Finished grade"), type_: DISTANCE, initial:   -12i32  as f64 , min:   -120000i32  as f64 , max: 120000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"elevationMode".as_ptr().cast_mut(), label: wide_ptr!("Elevation reference"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|reference=Reference point|contour0=Zero contour|pad=Building pad elevation".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"datum".as_ptr().cast_mut(), label: wide_ptr!("Building pad elevation"), type_: DISTANCE, initial: z, min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"surfaceAt".as_ptr().cast_mut(), label: wide_ptr!("Reference height"), type_: DISTANCE, initial: num(draft, c"grade".as_ptr().cast_mut()), min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"pad".as_ptr().cast_mut(), label: wide_ptr!("Flatten under building"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"padMargin".as_ptr().cast_mut(), label: wide_ptr!("Pad margin"), type_: DISTANCE, initial: 60.0f64, min: 0.0f64, max: 100000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"clipBuilding".as_ptr().cast_mut(), label: wide_ptr!("Cut around buildings"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"automaticBounds".as_ptr().cast_mut(), label: wide_ptr!("Automatic perimeter"), type_: CHECK_BOX, initial: (((count(get(t, c"perimeter".as_ptr().cast_mut())) < 3) as i32) as f64), ..zeroed() }, Setting { page: wide_ptr!("Terrain"), path: c"autoRebuild".as_ptr().cast_mut(), label: wide_ptr!("Auto rebuild terrain"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_status".as_ptr().cast_mut(), label: wide_ptr!("Status"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_range".as_ptr().cast_mut(), label: wide_ptr!("Elevation range"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_datum".as_ptr().cast_mut(), label: wide_ptr!("Current pad elevation"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_x".as_ptr().cast_mut(), label: wide_ptr!("Reference X"), type_: DISTANCE, initial:  ref_ .x, min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_y".as_ptr().cast_mut(), label: wide_ptr!("Reference Y"), type_: DISTANCE, initial:  ref_ .y, min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_outside".as_ptr().cast_mut(), label: wide_ptr!("Items outside perimeter"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_fit".as_ptr().cast_mut(), label: wide_ptr!("Fit perimeter to building"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Reference"), path: c"_rebuild".as_ptr().cast_mut(), label: wide_ptr!("Rebuild on OK"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Surface"), path: c"quality".as_ptr().cast_mut(), label: wide_ptr!("Mesh quality"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"low=Low|medium=Medium|high=High|custom=Custom".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Surface"), path: c"triangles".as_ptr().cast_mut(), label: wide_ptr!("Custom triangle target"), type_: INTEGER, initial: 32000.0f64, min: 200.0f64, max: 124000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Surface"), path: c"smoothing".as_ptr().cast_mut(), label: wide_ptr!("Surface smoothing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"linear=Linear|low=Low|medium=Medium|high=High".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Surface"), path: c"material".as_ptr().cast_mut(), label: wide_ptr!("Material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Surface"), path: c"skirtMaterial".as_ptr().cast_mut(), label: wide_ptr!("Skirt material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Surface"), path: c"skirt".as_ptr().cast_mut(), label: wide_ptr!("Skirt depth"), type_: DISTANCE, initial: 24.0f64, min: 0.0f64, max: 1000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Surface"), path: c"skirtMode".as_ptr().cast_mut(), label: wide_ptr!("Skirt bottom"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|follow=Follow terrain".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"showContours".as_ptr().cast_mut(), label: wide_ptr!("Show contours"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"contourInterval".as_ptr().cast_mut(), label: wide_ptr!("Contour interval"), type_: POSITIVE, initial:  if  (metric as i32) != 0  { (250.0f64 / 25.4f64) } else { 12.0f64 } , min: 0.1f64, max: 1000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"primaryEvery".as_ptr().cast_mut(), label: wide_ptr!("Primary every"), type_: INTEGER, initial:  (if  (metric as i32) != 0  { 4 } else { 5 }) as f64 , min: 1.0f64, max: 1000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"contourOffset".as_ptr().cast_mut(), label: wide_ptr!("Contour offset"), type_: DISTANCE, initial: 0.0f64, min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"labelContours".as_ptr().cast_mut(), label: wide_ptr!("Label contours"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"labelSecondary".as_ptr().cast_mut(), label: wide_ptr!("Label secondary"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"highlightNegative".as_ptr().cast_mut(), label: wide_ptr!("Highlight negative"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"labelUnits".as_ptr().cast_mut(), label: wide_ptr!("Label units"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Plan units|ft=Decimal feet|in=Feet and inches|m=Meters|mm=Millimeters".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Contours"), path: c"contourSmoothing".as_ptr().cast_mut(), label: wide_ptr!("Smoothing passes"), type_: INTEGER, initial: 1.0f64, min: 0.0f64, max: 6.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"lineColor".as_ptr().cast_mut(), label: wide_ptr!("Perimeter color"), type_: HEX_COLOR, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"lineWeight".as_ptr().cast_mut(), label: wide_ptr!("Line weight"), type_: INTEGER, initial: 2.0f64, min: 1.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"linePattern".as_ptr().cast_mut(), label: wide_ptr!("Line pattern"), type_: CHOICE, initial: 2.0f64, min: 0.0f64, max: 0.0f64, options: c"solid=Solid|dashed=Dashed|dash-dot=Dash-dot".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"fill".as_ptr().cast_mut(), label: wide_ptr!("Fill terrain"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"fillColor".as_ptr().cast_mut(), label: wide_ptr!("Fill color"), type_: HEX_COLOR, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"showLabel".as_ptr().cast_mut(), label: wide_ptr!("Show label"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"labelText".as_ptr().cast_mut(), label: wide_ptr!("Label"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"description".as_ptr().cast_mut(), label: wide_ptr!("Description"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Plan"), path: c"comments".as_ptr().cast_mut(), label: wide_ptr!("Comments"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Measurements"), path: c"_length".as_ptr().cast_mut(), label: wide_ptr!("Perimeter"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Measurements"), path: c"_area".as_ptr().cast_mut(), label: wide_ptr!("Area"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Measurements"), path: c"_volume".as_ptr().cast_mut(), label: wide_ptr!("Volume"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Measurements"), path: c"_edges".as_ptr().cast_mut(), label: wide_ptr!("Perimeter edges"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Measurements"), path: c"_triangles".as_ptr().cast_mut(), label: wide_ptr!("Surface triangles"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Measurements"), path: c"_size".as_ptr().cast_mut(), label: wide_ptr!("Triangle size"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Elevation data"), path: c"_points".as_ptr().cast_mut(), label: wide_ptr!("Elevation points"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Elevation data"), path: c"_lines".as_ptr().cast_mut(), label: wide_ptr!("Lines and regions"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Elevation data"), path: c"_breaks".as_ptr().cast_mut(), label: wide_ptr!("Terrain breaks"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Elevation data"), path: c"_mods".as_ptr().cast_mut(), label: wide_ptr!("Modifiers and holes"), type_: READ_FIELD, ..zeroed() }, Setting { page: wide_ptr!("Elevation data"), path: c"_defaultContours".as_ptr().cast_mut(), label: wide_ptr!("Reset contour spacing"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Elevation data"), path: c"_remove".as_ptr().cast_mut(), label: wide_ptr!("Remove elevation data"), type_: CHECK_BOX, ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Terrain Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 54]>() / size_of::<Setting>()) as i32),
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if fabs(num(draft, c"grade".as_ptr().cast_mut()) - grade) > 0.0001f64 {
            let foundation: *mut Json = get(plan(), c"foundation".as_ptr().cast_mut());
            let manual: f64 = num(draft, c"grade".as_ptr().cast_mut());
            setnum(settings(plan()), c"grade".as_ptr().cast_mut(), manual);
            setbool(foundation, c"gradeAuto".as_ptr().cast_mut(), false);
            setnum(foundation, c"grade".as_ptr().cast_mut(), manual);
        }
        t = terrain_edit();
        if !is(
            t,
            c"material".as_ptr().cast_mut(),
            text(draft, c"material".as_ptr().cast_mut()),
        ) {
            unset(
                get(plan(), c"materials".as_ptr().cast_mut()),
                c"terrain:surface".as_ptr().cast_mut(),
            );
        }
        if !is(
            t,
            c"skirtMaterial".as_ptr().cast_mut(),
            text(draft, c"skirtMaterial".as_ptr().cast_mut()),
        ) {
            unset(
                get(plan(), c"materials".as_ptr().cast_mut()),
                c"terrain:skirt".as_ptr().cast_mut(),
            );
        }
        if !get(draft, c"_x".as_ptr().cast_mut()).is_null()
            || !get(draft, c"_y".as_ptr().cast_mut()).is_null()
        {
            setpt(
                t,
                c"refPoint".as_ptr().cast_mut(),
                v(
                    number(draft, c"_x".as_ptr().cast_mut(), ref_.x),
                    number(draft, c"_y".as_ptr().cast_mut(), ref_.y),
                ),
            );
            if !is(
                draft,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            ) && get(draft, c"surfaceAt".as_ptr().cast_mut()).is_null()
            {
                setnum(
                    draft,
                    c"surfaceAt".as_ptr().cast_mut(),
                    round(here * 100.0f64) / 100.0f64,
                );
            }
            setstr(
                draft,
                c"elevationMode".as_ptr().cast_mut(),
                c"reference".as_ptr().cast_mut(),
            );
        }
        if !get(draft, c"automaticBounds".as_ptr().cast_mut()).is_null() {
            if flag(draft, c"automaticBounds".as_ptr().cast_mut()) {
                put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
            } else if count(get(t, c"perimeter".as_ptr().cast_mut())) < 3 {
                let b: Bounds = site_bounds(plan());
                let a: *mut Json = put(t, c"perimeter".as_ptr().cast_mut(), node(ARRAY));
                push(a, point(b.lo));
                push(a, point(v(b.hi.x, b.lo.y)));
                push(a, point(b.hi));
                push(a, point(v(b.lo.x, b.hi.y)));
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(draft) {
                {
                    let item: *mut Json = at(draft, i);
                    if (*(*item).key.offset(0isize) as i32) != 95
                        && (*item).kind != ARRAY
                        && (*item).kind != OBJECT
                        && !(strcmp((*item).key, c"automaticBounds".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*item).key, c"grade".as_ptr().cast_mut()) == 0)
                        && !(strcmp((*item).key, c"cleared".as_ptr().cast_mut()) == 0)
                    {
                        put(t, (*item).key, copy(item));
                    }
                }
                i += 1;
            }
        }
        if flag(draft, c"_defaultContours".as_ptr().cast_mut()) {
            put(t, c"contourInterval".as_ptr().cast_mut(), node(NIL));
            put(t, c"primaryEvery".as_ptr().cast_mut(), node(NIL));
            unset(t, c"customContours".as_ptr().cast_mut());
        } else if num(t, c"contourInterval".as_ptr().cast_mut()) == 12.0f64
            && number(t, c"primaryEvery".as_ptr().cast_mut(), 5.0f64) == 5.0f64
        {
            setbool(t, c"customContours".as_ptr().cast_mut(), true);
        }
        if flag(draft, c"_remove".as_ptr().cast_mut()) {
            put(t, c"points".as_ptr().cast_mut(), node(ARRAY));
            put(t, c"lines".as_ptr().cast_mut(), node(ARRAY));
            put(t, c"breaks".as_ptr().cast_mut(), node(ARRAY));
            put(t, c"modifiers".as_ptr().cast_mut(), node(ARRAY));
        }
        if flag(draft, c"_fit".as_ptr().cast_mut()) {
            fit_terrain(plan());
        }
        if (flag(draft, c"_rebuild".as_ptr().cast_mut()) as i32) != 0
            || (flag(draft, c"_fit".as_ptr().cast_mut()) as i32) != 0
        {
            terrain_rebuild(&raw mut app.doc);
        } else if cleared {
            setbool(t, c"cleared".as_ptr().cast_mut(), true);
        }
    }
    drop(draft);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn gate_position(fence: *mut Json, i: i32) -> V {
    return site_path_at(
        get(fence, c"pts".as_ptr().cast_mut()),
        flag(fence, c"closed".as_ptr().cast_mut()),
        num(
            at(get(fence, c"gates".as_ptr().cast_mut()), i),
            c"s".as_ptr().cast_mut(),
        ),
        null_mut::<V>(),
    );
}

#[no_mangle]
pub unsafe extern "C" fn gate_hit(fence: *mut Json, q: V) -> i32 {
    let gates: *mut Json = get(fence, c"gates".as_ptr().cast_mut());
    let mut index: i32 = -1i32;
    let mut best: f64 = ((handle_radius() as f64) + 3.5f64) / fmax(0.002f64, tool_zoom());
    {
        let mut i: i32 = 0;
        while i < count(gates) {
            {
                let distance: f64 = dist(q, gate_position(fence, i));
                if distance <= best {
                    best = distance;
                    index = i;
                }
            }
            i += 1;
        }
    }
    return index;
}

#[no_mangle]
pub unsafe extern "C" fn drag_gate(fence: *mut Json, start: V, end: V) -> bool {
    let gates: *mut Json = get(fence, c"gates".as_ptr().cast_mut());
    let pts: *mut Json = get(fence, c"pts".as_ptr().cast_mut());
    let index: i32 = gate_hit(fence, start);
    if index < 0 {
        return false;
    }
    let closed: bool = flag(fence, c"closed".as_ptr().cast_mut());
    let gate: *mut Json = at(gates, index);
    let mut s: f64 = 0.0;
    let initial: f64 = num(gate, c"s".as_ptr().cast_mut());
    let r: f64 = num(gate, c"width".as_ptr().cast_mut()) / 2.0f64;
    let mut lo: f64 = r;
    let mut hi: f64 = site_path_length(pts, closed) - r;
    site_project(
        pts,
        closed,
        end,
        &raw mut s,
        null_mut::<V>(),
        null_mut::<i32>(),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(gates) {
            {
                if i == index {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let other: *mut Json = at(gates, i);
                let x: f64 = num(other, c"s".as_ptr().cast_mut());
                let gap: f64 = r + num(other, c"width".as_ptr().cast_mut()) / 2.0f64;
                if x < initial {
                    lo = fmax(lo, x + gap);
                } else {
                    hi = fmin(hi, x - gap);
                }
            }
            i += 1;
        }
    }
    if hi < lo {
        return false;
    }
    setnum(gate, c"s".as_ptr().cast_mut(), clamp(round(s), lo, hi));
    return true;
}

const FENCE_GATE_LIMIT: i32 = 250;
#[repr(C)]
#[derive(Copy, Clone)]
struct GateSpan {
    pub lo: f64,
    pub hi: f64,
}
unsafe extern "C" fn gate_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = (*(a as *mut GateSpan)).lo;
    let y: f64 = (*(b as *mut GateSpan)).lo;
    return (((x > y) as i32) - ((x < y) as i32));
}

// Search the open parts of each straight run. A gate cannot occupy a corner.

unsafe fn free_run(pts: *mut Json, closed: bool, gates: *mut Json) -> GateSpan {
    let mut used: [GateSpan; 250] = [zeroed::<GateSpan>(); 250];
    let mut best: GateSpan = zeroed::<GateSpan>();
    if count(gates) >= FENCE_GATE_LIMIT {
        return best;
    }
    {
        let mut i: i32 = 0;
        while i < count(gates) {
            {
                let g: *mut Json = at(gates, i);
                let s: f64 = num(g, c"s".as_ptr().cast_mut());
                let half: f64 = 0.5f64 * num(g, c"width".as_ptr().cast_mut());
                (*(&raw mut used as *mut GateSpan).offset(i as isize)) = GateSpan {
                    lo: s - half,
                    hi: s + half,
                };
            }
            i += 1;
        }
    }
    qsort(
        (&raw mut used as *mut GateSpan) as *mut c_void,
        count(gates) as usize,
        size_of::<GateSpan>(),
        gate_order as *mut c_void,
    );
    let n: i32 = count(pts);
    let mut k: i32 = 0;
    let mut start: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while (i < n + (((closed as i32) != 0 && n >= 3) as i32)) {
            {
                let end: f64 = start + dist(xy(at(pts, i - 1)), xy(at(pts, i % n)));
                while (k < count(gates)
                    && (*(&raw mut used as *mut GateSpan).offset(k as isize)).hi <= start)
                {
                    k += 1;
                }
                let mut lo: f64 = start;
                {
                    let mut j: i32 = k;
                    while (j < count(gates)
                        && (*(&raw mut used as *mut GateSpan).offset(j as isize)).lo < end)
                    {
                        {
                            if (*(&raw mut used as *mut GateSpan).offset(j as isize)).lo - lo
                                > best.hi - best.lo
                            {
                                best = GateSpan {
                                    lo: lo,
                                    hi: (*(&raw mut used as *mut GateSpan).offset(j as isize)).lo,
                                };
                            }
                            lo = fmax(
                                lo,
                                (*(&raw mut used as *mut GateSpan).offset(j as isize)).hi,
                            );
                        }
                        j += 1;
                    }
                }
                if end - lo > best.hi - best.lo {
                    best = GateSpan { lo: lo, hi: end };
                }
                start = end;
            }
            i += 1;
        }
    }
    return best;
}

unsafe fn next_gate(span: GateSpan) -> *mut Json {
    let available: f64 = span.hi - span.lo;
    if available < 12.0f64 {
        return null_mut::<Json>();
    }
    let gate: *mut Json = node(OBJECT);
    let width: f64 = clamp(available - 12.0f64, 12.0f64, 42.0f64);
    setnum(
        gate,
        c"s".as_ptr().cast_mut(),
        clamp(
            round((span.hi + span.lo) * 0.5f64),
            span.lo + 0.5f64 * width,
            span.hi - 0.5f64 * width,
        ),
    );
    setnum(gate, c"width".as_ptr().cast_mut(), width);
    return gate;
}

unsafe fn valid_gates(fence: *mut Json) -> bool {
    let total: f64 = site_path_length(
        get(fence, c"pts".as_ptr().cast_mut()),
        flag(fence, c"closed".as_ptr().cast_mut()),
    );
    let gates: *mut Json = get(fence, c"gates".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(gates) {
            {
                let gate: *mut Json = at(gates, i);
                let s: f64 = num(gate, c"s".as_ptr().cast_mut());
                let r: f64 = num(gate, c"width".as_ptr().cast_mut()) * 0.5f64;
                if r < 6.0f64 || s < r - 1e-06f64 || s + r > total + 1e-06f64 {
                    return false;
                }
                {
                    let mut j: i32 = 0;
                    while j < i {
                        {
                            let other: *mut Json = at(gates, j);
                            if fabs(num(other, c"s".as_ptr().cast_mut()) - s)
                                < (r + 0.5f64 * num(other, c"width".as_ptr().cast_mut())) - 1e-06f64
                            {
                                return false;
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

unsafe fn fence_style(o: *mut Json) -> *mut Json {
    return get(
        property(app.lib.data, c"site.styles".as_ptr().cast_mut()),
        text(o, c"style".as_ptr().cast_mut()),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FenceEdit {
    pub draft: *mut Json,
    pub style: *mut Json,
    pub names: *mut Json,
    pub current: i32,
    pub length0: [i8; 64],
    pub posts: [i8; 64],
    pub gates: [i8; 64],
}
unsafe fn gate_selection(
    e: *mut FenceEdit,
    h: *mut c_void,
    changes: *mut Json,
    gates: *mut Json,
    index: i32,
) {
    (*e).current = if (if index > 0 { index } else { 0 }) < count(gates) - 1 {
        (if index > 0 { index } else { 0 })
    } else {
        (count(gates) - 1)
    };
    let gate: *mut Json = at(gates, (*e).current);
    let mut key: [i8; 32] = [0; 32];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 32]>(),
        c"%d".as_ptr().cast_mut(),
        (*e).current + 1,
    );
    setstr(
        changes,
        c"_gate".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    setnum(
        changes,
        c"_center".as_ptr().cast_mut(),
        num(gate, c"s".as_ptr().cast_mut()),
    );
    setnum(
        changes,
        c"_width".as_ptr().cast_mut(),
        number(gate, c"width".as_ptr().cast_mut(), 42.0f64),
    );
    if (*(*e).names).n != count(gates)
        || gate.is_null()
        || (is(
            at((*e).names, 0),
            c"id".as_ptr().cast_mut(),
            c"0".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        while count((*e).names) != 0 {
            remove_at((*e).names, count((*e).names) - 1);
        }
        if gate.is_null() {
            setstr(
                list_row(
                    (*e).names,
                    c"No gates".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                ),
                c"id".as_ptr().cast_mut(),
                c"0".as_ptr().cast_mut(),
            );
        }
        {
            let mut i: i32 = 0;
            while i < count(gates) {
                {
                    let mut label: [i8; 40] = [0; 40];
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 32]>(),
                        c"%d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 40]>(),
                        c"Gate %d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    setstr(
                        list_row((*e).names, &raw mut label as *mut i8, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                    );
                }
                i += 1;
            }
        }
    }
    if !h.is_null() {
        refresh_inspector_field(h, c"_gate".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_center".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_width".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn fence_edited(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut FenceEdit = context as *mut FenceEdit;
    let draft: *mut Json = (*e).draft;
    let style: *mut Json = fence_style(changes);
    if !style.is_null() && style != (*e).style {
        if number(
            changes,
            c"height".as_ptr().cast_mut(),
            num(draft, c"height".as_ptr().cast_mut()),
        ) == num((*e).style, c"height".as_ptr().cast_mut())
        {
            setnum(
                changes,
                c"height".as_ptr().cast_mut(),
                num(style, c"height".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"height".as_ptr().cast_mut());
        }
        (*e).style = style;
    }
    let closed: bool = option(
        changes,
        c"closed".as_ptr().cast_mut(),
        flag(draft, c"closed".as_ptr().cast_mut()),
    );
    let mut gates: *mut Json = get(changes, c"gates".as_ptr().cast_mut());
    if gates.is_null() {
        gates = put(
            changes,
            c"gates".as_ptr().cast_mut(),
            copy(get(draft, c"gates".as_ptr().cast_mut())),
        );
    }
    if gates.is_null() {
        gates = put(changes, c"gates".as_ptr().cast_mut(), node(ARRAY));
    }
    let gate: *mut Json = at(gates, (*e).current);
    if !gate.is_null() {
        if !get(changes, c"_center".as_ptr().cast_mut()).is_null() {
            setnum(
                gate,
                c"s".as_ptr().cast_mut(),
                num(changes, c"_center".as_ptr().cast_mut()),
            );
        }
        if !get(changes, c"_width".as_ptr().cast_mut()).is_null() {
            setnum(
                gate,
                c"width".as_ptr().cast_mut(),
                num(changes, c"_width".as_ptr().cast_mut()),
            );
        }
    }
    let mut selected: i32 = if !get(changes, c"_gate".as_ptr().cast_mut()).is_null() {
        (atoi(text(changes, c"_gate".as_ptr().cast_mut())) - 1)
    } else {
        (*e).current
    };
    if (flag(changes, c"_addGate".as_ptr().cast_mut()) as i32) != 0
        || (flag(changes, c"_newGate".as_ptr().cast_mut()) as i32) != 0
    {
        let item: *mut Json = next_gate(free_run(
            get(draft, c"pts".as_ptr().cast_mut()),
            closed,
            gates,
        ));
        if !item.is_null() {
            push(gates, item);
            selected = count(gates) - 1;
        }
    }
    let removed: bool =
        !gate.is_null() && (flag(changes, c"_removeGate".as_ptr().cast_mut()) as i32) != 0;
    if removed {
        remove_at(gates, (*e).current);
    }
    if (removed as i32) != 0 || selected != (*e).current {
        gate_selection(e, h, changes, gates, selected);
    }
    let preview: *mut Json = copy(draft);
    put(preview, c"gates".as_ptr().cast_mut(), copy(gates));
    setnum(
        preview,
        c"postSpacing".as_ptr().cast_mut(),
        number(
            changes,
            c"postSpacing".as_ptr().cast_mut(),
            number(draft, c"postSpacing".as_ptr().cast_mut(), 96.0f64),
        ),
    );
    setbool(preview, c"closed".as_ptr().cast_mut(), closed);
    let mut layout: FenceLayout = fence_layout(preview);
    plan_length(&raw mut (*e).length0 as *mut i8, layout.length, plan());
    if layout.limited {
        strcpy(
            &raw mut (*e).posts as *mut i8,
            c"Too many posts".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut (*e).posts as *mut i8,
            size_of::<[i8; 64]>(),
            c"%d".as_ptr().cast_mut(),
            layout.n,
        );
    }
    if !valid_gates(preview) {
        strcpy(
            &raw mut (*e).gates as *mut i8,
            c"Check gate positions".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut (*e).gates as *mut i8,
            size_of::<[i8; 64]>(),
            c"%d".as_ptr().cast_mut(),
            count(gates),
        );
    }
    free_fence(&raw mut layout);
    drop(preview);
    refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_posts".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_count".as_ptr().cast_mut());
    let span: GateSpan = free_run(get(draft, c"pts".as_ptr().cast_mut()), closed, gates);
    enable_inspector_field(
        h,
        c"_newGate".as_ptr().cast_mut(),
        span.hi - span.lo >= 12.0f64,
    );
    enable_inspector_field(
        h,
        c"_addGate".as_ptr().cast_mut(),
        span.hi - span.lo >= 12.0f64,
    );
    let mut keys: [*mut i8; 4] = [
        c"_gate".as_ptr().cast_mut(),
        c"_center".as_ptr().cast_mut(),
        c"_width".as_ptr().cast_mut(),
        c"_removeGate".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            enable_inspector_field(
                h,
                *(&raw mut keys as *mut *mut i8).offset(i as isize),
                count(gates) > 0,
            );
            i += 1;
        }
    }
}

unsafe fn fence_properties(draft: *mut Json, common: *mut Setting, mut n: i32) -> bool {
    let gates: *mut Json = ensure(draft, c"gates".as_ptr().cast_mut(), ARRAY);
    let style: *mut Json = fence_style(draft);
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct GateEntry {
        pub key: [[i8; 32]; 3],
        pub label: [[u16; 48]; 3],
    }
    let existing: i32 = count(gates);
    let added: *mut Json = next_gate(free_run(
        get(draft, c"pts".as_ptr().cast_mut()),
        flag(draft, c"closed".as_ptr().cast_mut()),
        gates,
    ));
    let ng: i32 = (existing + ((added != (null_mut::<c_void>() as *mut Json)) as i32));
    let entry: *mut GateEntry = ((if ng != 0 {
        resize(
            null_mut::<c_void>(),
            ((ng as usize) * size_of::<GateEntry>()),
        )
    } else {
        null_mut::<c_void>()
    }) as *mut GateEntry);
    let f: *mut Setting = (resize(
        null_mut::<c_void>(),
        (((n as usize) + ((3 * ng) as usize)) * size_of::<Setting>()),
    ) as *mut Setting);
    memcpy(
        f as *mut c_void,
        common as *mut c_void,
        ((n as usize) * size_of::<Setting>()),
    );
    let mut names: [*mut u16; 3] = [
        wide_ptr!("Include gate"),
        wide_ptr!("Center from start"),
        wide_ptr!("Gate width"),
    ];
    {
        let mut i: i32 = 0;
        while i < ng {
            {
                let g: *mut GateEntry = entry.offset(i as isize);
                let gate: *mut Json = if i == existing { added } else { at(gates, i) };
                {
                    let mut k: i32 = 0;
                    while k < 3 {
                        {
                            snprintf(
                                (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize) as *mut i8,
                                size_of::<[i8; 32]>(),
                                c"gate%d_%d".as_ptr().cast_mut(),
                                i,
                                k,
                            );
                            swprintf(
                                (&raw mut (*g).label as *mut [u16; 48]).offset(k as isize)
                                    as *mut u16,
                                (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                                wide_ptr!("%d. %ls"),
                                i + 1,
                                *(&raw mut names as *mut *mut u16).offset(k as isize),
                            );
                            if k == 0 {
                                setbool(
                                    draft,
                                    (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize)
                                        as *mut i8,
                                    i < existing,
                                );
                            } else {
                                setnum(
                                    draft,
                                    (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize)
                                        as *mut i8,
                                    num(
                                        gate,
                                        if k == 1 {
                                            c"s".as_ptr().cast_mut()
                                        } else {
                                            c"width".as_ptr().cast_mut()
                                        },
                                    ),
                                );
                            }
                            (*f.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Setting {
                                page: wide_ptr!("Gates"),
                                path: (&raw mut (*g).key as *mut [i8; 32]).offset(k as isize)
                                    as *mut i8,
                                label: (&raw mut (*g).label as *mut [u16; 48]).offset(k as isize)
                                    as *mut u16,
                                type_: if k == 0 {
                                    CHECK_BOX
                                } else {
                                    (if k == 1 { DISTANCE } else { POSITIVE })
                                },
                                initial: 0.0f64,
                                min: (if k == 2 { 12 } else { 0 }) as f64,
                                max: if k == 2 { 240.0f64 } else { 10000000.0f64 },
                                ..zeroed()
                            };
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Fence Specification"),
        target: draft,
        fields: f,
        count: n,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if style != fence_style(draft)
            && num(draft, c"height".as_ptr().cast_mut())
                == num(style, c"height".as_ptr().cast_mut())
        {
            setnum(
                draft,
                c"height".as_ptr().cast_mut(),
                num(fence_style(draft), c"height".as_ptr().cast_mut()),
            );
        }
        {
            let mut i: i32 = ng - 1;
            'cycle3: while i >= 0 {
                {
                    let g: *mut GateEntry = entry.offset(i as isize);
                    if !flag(
                        draft,
                        (&raw mut (*g).key as *mut [i8; 32]).offset(0isize) as *mut i8,
                    ) {
                        if i < existing {
                            remove_at(gates, i);
                        }
                        {
                            i -= 1;
                            continue 'cycle3;
                        }
                    }
                    let gate: *mut Json = if i == existing {
                        push(gates, node(OBJECT))
                    } else {
                        at(gates, i)
                    };
                    setnum(
                        gate,
                        c"s".as_ptr().cast_mut(),
                        num(
                            draft,
                            (&raw mut (*g).key as *mut [i8; 32]).offset(1isize) as *mut i8,
                        ),
                    );
                    setnum(
                        gate,
                        c"width".as_ptr().cast_mut(),
                        num(
                            draft,
                            (&raw mut (*g).key as *mut [i8; 32]).offset(2isize) as *mut i8,
                        ),
                    );
                }
                i -= 1;
            }
        }
    }
    drop(added);
    free(entry as *mut c_void);
    free(f as *mut c_void);
    return ok;
}

unsafe fn edit_fence(o: *mut Json) {
    if count(get(o, c"gates".as_ptr().cast_mut())) > FENCE_GATE_LIMIT {
        notice(wide_ptr!("This fence has too many gates for the editor."));
        return;
    }
    let draft: *mut Json = copy(o);
    let mut e: FenceEdit = FenceEdit {
        draft: draft,
        names: node(ARRAY),
        ..zeroed()
    };
    let mut f: [Setting; 16] = {
        let mut values = [zeroed::<Setting>(); 16];
        values[0] = Setting {
            page: wide_ptr!("Fence"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut fence_styles as *mut i8,
            ..zeroed()
        };
        values[1] = Setting {
            page: wide_ptr!("Fence"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 72.0f64,
            min: 1.0f64,
            max: 600.0f64,
            ..zeroed()
        };
        values[2] = Setting {
            page: wide_ptr!("Fence"),
            path: c"postSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Maximum post spacing"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 12.0f64,
            max: 1200.0f64,
            ..zeroed()
        };
        values
    };
    let mut n: i32 = 3;
    if count(get(draft, c"pts".as_ptr().cast_mut())) >= 3 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Fence"),
            path: c"closed".as_ptr().cast_mut(),
            label: wide_ptr!("Closed fence"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    let common: i32 = n;
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Fence"),
        path: c"_length".as_ptr().cast_mut(),
        label: wide_ptr!("Length"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.length0 as *mut i8,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Fence"),
        path: c"_posts".as_ptr().cast_mut(),
        label: wide_ptr!("Posts"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.posts as *mut i8,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Fence"),
        path: c"_count".as_ptr().cast_mut(),
        label: wide_ptr!("Gates"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.gates as *mut i8,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Fence"),
        path: c"_addGate".as_ptr().cast_mut(),
        label: wide_ptr!("Longest open run"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Add Gate".as_ptr().cast_mut(),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Gates"),
        path: c"_gate".as_ptr().cast_mut(),
        label: wide_ptr!("Gate"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: e.names,
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Gates"),
        path: c"_center".as_ptr().cast_mut(),
        label: wide_ptr!("Center from start"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Gates"),
        path: c"_width".as_ptr().cast_mut(),
        label: wide_ptr!("Gate width"),
        type_: POSITIVE,
        initial: 42.0f64,
        min: 12.0f64,
        max: 240.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Gates"),
        path: c"_newGate".as_ptr().cast_mut(),
        label: wide_ptr!("Longest open run"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Add Gate".as_ptr().cast_mut(),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Gates"),
        path: c"_removeGate".as_ptr().cast_mut(),
        label: wide_ptr!("Selected gate"),
        type_: ACTION_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"Remove Gate".as_ptr().cast_mut(),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Gates"),
        path: c"_count".as_ptr().cast_mut(),
        label: wide_ptr!("Gates"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut e.gates as *mut i8,
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Fence Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        context: &raw mut e as *mut c_void,
        on_edit: fence_edited as *mut c_void,
        ..zeroed()
    };
    'cycle1: loop {
        e.style = fence_style(draft);
        if !visiting_specs() {
            gate_selection(
                &raw mut e,
                null_mut::<c_void>(),
                draft,
                get(draft, c"gates".as_ptr().cast_mut()),
                e.current,
            );
        }
        if (if (visiting_specs() as i32) != 0 {
            (fence_properties(draft, &raw mut f as *mut Setting, common) as i32)
        } else {
            (inspect_settings(&raw mut ui) as i32)
        }) == 0
        {
            break 'cycle1;
        }
        if !valid_gates(draft) {
            notice(wide_ptr!(
                "Keep each gate on the fence and leave space between gates."
            ));
            if visiting_specs() {
                break 'cycle1;
            }
            ui.initial_page = wide_ptr!("Gates");
            {
                continue 'cycle1;
            }
        }
        if count(get(draft, c"gates".as_ptr().cast_mut())) != 0 {
            put(
                o,
                c"gates".as_ptr().cast_mut(),
                copy(get(draft, c"gates".as_ptr().cast_mut())),
            );
        } else {
            unset(o, c"gates".as_ptr().cast_mut());
        }
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            text(draft, c"style".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"height".as_ptr().cast_mut(),
            num(draft, c"height".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"postSpacing".as_ptr().cast_mut(),
            num(draft, c"postSpacing".as_ptr().cast_mut()),
        );
        setbool(
            o,
            c"closed".as_ptr().cast_mut(),
            flag(draft, c"closed".as_ptr().cast_mut()),
        );
        changed(true);
        break 'cycle1;
    }
    drop(e.names);
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SiteFeature {
    pub item: *mut Json,
    pub cfg: *mut Json,
    pub vertical: *mut Setting,
    pub wall: bool,
    pub line: bool,
    pub kind: [i8; 64],
    pub area: [i8; 64],
    pub length0: [i8; 64],
    pub grade: [i8; 128],
    pub last: f64,
}
unsafe fn feature_level(e: *mut SiteFeature, kind: *mut i8) -> f64 {
    if (*e).wall {
        return num(
            (*e).cfg,
            if strcmp(kind, c"curb".as_ptr().cast_mut()) == 0 {
                c"curbHeight".as_ptr().cast_mut()
            } else {
                c"terrainWallHeight".as_ptr().cast_mut()
            },
        );
    }
    let def: *mut Json = get(
        property(app.lib.data, c"site.paved".as_ptr().cast_mut()),
        kind,
    );
    return fabs(num(def, c"raise".as_ptr().cast_mut()));
}

unsafe extern "C" fn site_feature_changed(
    h: *mut c_void,
    changes: *mut Json,
    context: *mut c_void,
) {
    let e: *mut SiteFeature = context as *mut SiteFeature;
    let kind: *mut i8 = if !get(changes, c"kind".as_ptr().cast_mut()).is_null() {
        text(changes, c"kind".as_ptr().cast_mut())
    } else {
        text((*e).item, c"kind".as_ptr().cast_mut())
    };
    let pond: bool = strcmp(kind, c"pond".as_ptr().cast_mut()) == 0;
    let drive: bool = strcmp(kind, c"driveway".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"sidewalk".as_ptr().cast_mut()) == 0;
    let key: *mut i8 = (*(*e).vertical).path;
    if !(strcmp(kind, &raw mut (*e).kind as *mut i8) == 0) {
        snprintf(
            &raw mut (*e).kind as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s".as_ptr().cast_mut(),
            kind,
        );
        let level: f64 = feature_level(e, kind);
        if get(changes, key).is_null() || num(changes, key) == (*e).last {
            setnum(changes, key, level);
            refresh_inspector_field(h, key);
        }
    }
    (*e).last = number(changes, key, (*e).last);
    (*(*e).vertical).min = (if (pond as i32) != 0 { 6 } else { 0 }) as f64;
    let curb: bool = option(
        changes,
        c"curb".as_ptr().cast_mut(),
        flag((*e).item, c"curb".as_ptr().cast_mut()),
    );
    enable_inspector_field(h, c"curb".as_ptr().cast_mut(), drive);
    enable_inspector_field(
        h,
        c"curbHeight".as_ptr().cast_mut(),
        (drive as i32) != 0 && (curb as i32) != 0,
    );
    let feature: *mut Json = copy((*e).item);
    merge_fields(feature, changes);
    if ((*e).line as i32) != 0 || ((*e).wall as i32) != 0 {
        plan_length(
            &raw mut (*e).length0 as *mut i8,
            site_run_length(feature),
            plan(),
        );
        refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    }
    if !(*e).wall {
        let ring: *mut Json = site_polygon(feature);
        format_area(
            &raw mut (*e).area as *mut i8,
            fabs(polygon_signed_area(ring)),
            units(plan()),
        );
        refresh_inspector_field(h, c"_area".as_ptr().cast_mut());
        drop(ring);
    }
    strcpy(
        &raw mut (*e).grade as *mut i8,
        if ((*e).wall as i32) != 0 {
            (if strcmp(kind, c"retaining".as_ptr().cast_mut()) == 0 {
                c"Height above the high side".as_ptr().cast_mut()
            } else {
                c"Height above terrain".as_ptr().cast_mut()
            })
        } else {
            (if (pond as i32) != 0 {
                c"Depth below water".as_ptr().cast_mut()
            } else {
                (if (drive as i32) != 0 && ((*e).line as i32) != 0 {
                    c"Level across its width".as_ptr().cast_mut()
                } else {
                    c"Height above terrain".as_ptr().cast_mut()
                })
            })
        },
    );
    refresh_inspector_field(h, c"_grade".as_ptr().cast_mut());
    drop(feature);
}

unsafe fn site_feature_editor(o: *mut Json, wall: bool) {
    let defs: *mut Json = property(app.lib.data, c"site.paved".as_ptr().cast_mut());
    let def: *mut Json = get(defs, text(o, c"kind".as_ptr().cast_mut()));
    let feature: bool = flag(def, c"feature".as_ptr().cast_mut());
    let line: bool =
        !wall && (is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0;
    let options: *mut Json = node(ARRAY);
    let materials: *mut Json = copy(property(
        app.lib.data,
        c"site.materials".as_ptr().cast_mut(),
    ));
    if !wall {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(defs) {
                {
                    let type_: *mut Json = at(defs, i);
                    if (if (feature as i32) != 0 {
                        (!flag(type_, c"feature".as_ptr().cast_mut()) as i32)
                    } else {
                        (if (line as i32) != 0 {
                            (flag(type_, c"feature".as_ptr().cast_mut()) as i32)
                        } else {
                            ((strcmp((*type_).key, c"path".as_ptr().cast_mut()) == 0) as i32)
                        })
                    }) != 0
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    setstr(
                        list_row(
                            options,
                            text(type_, c"label".as_ptr().cast_mut()),
                            null_mut::<i8>(),
                        ),
                        c"id".as_ptr().cast_mut(),
                        (*type_).key,
                    );
                }
                i += 1;
            }
        }
    }
    let mat: *mut i8 = site_surface(plan(), o);
    if find_id(materials, mat).is_null() {
        let m: *mut Json = material_def(app.lib, plan(), mat);
        setstr(
            list_row(
                materials,
                if (*text(m, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(m, c"name".as_ptr().cast_mut())
                } else {
                    mat
                },
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            mat,
        );
    }
    let initial: *mut Json = copy(o);
    let draft: *mut Json = node(OBJECT);
    let cfg: *mut Json = site_prefs(plan());
    setstr(initial, c"material".as_ptr().cast_mut(), mat);
    let pond: bool = is(o, c"kind".as_ptr().cast_mut(), c"pond".as_ptr().cast_mut());
    let mut level: f64 = if (wall as i32) != 0 {
        num(o, c"height".as_ptr().cast_mut())
    } else {
        number(
            o,
            c"raise".as_ptr().cast_mut(),
            num(def, c"raise".as_ptr().cast_mut()),
        )
    };
    if pond {
        level = fabs(level);
    }
    if !wall {
        setnum(initial, c"_height".as_ptr().cast_mut(), level);
    }
    let mut f: [Setting; 13] = [zeroed::<Setting>(); 13];
    let mut n: i32 = 0;
    if wall {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"kind".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"wall=Wall|curb=Curb|retaining=Retaining wall"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
    } else {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"kind".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: options,
        };
    }
    let mut edit: SiteFeature = SiteFeature {
        item: o,
        cfg: cfg,
        vertical: (&raw mut f as *mut Setting).offset(n as isize),
        wall: wall,
        line: line,
        last: level,
        ..zeroed()
    };
    snprintf(
        &raw mut edit.kind as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s".as_ptr().cast_mut(),
        text(o, c"kind".as_ptr().cast_mut()),
    );
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: if (wall as i32) != 0 {
            c"height".as_ptr().cast_mut()
        } else {
            c"_height".as_ptr().cast_mut()
        },
        label: if (wall as i32) != 0 {
            wide_ptr!("Height")
        } else {
            wide_ptr!("Height or pond depth")
        },
        type_: DISTANCE,
        initial: level,
        min: (if (pond as i32) != 0 { 6 } else { 0 }) as f64,
        max: (if (wall as i32) != 0 { 2400 } else { 120 }) as f64,
        ..zeroed()
    };
    if line {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 48.0f64,
            min: 6.0f64,
            max: 1200.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"thickness".as_ptr().cast_mut(),
        label: wide_ptr!("Thickness"),
        type_: POSITIVE,
        initial: 4.0f64,
        min: if (wall as i32) != 0 { 2.0f64 } else { 0.5f64 },
        max: (if (wall as i32) != 0 { 48 } else { 24 }) as f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"material".as_ptr().cast_mut(),
        label: wide_ptr!("Material"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: materials,
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"spline".as_ptr().cast_mut(),
        label: if (line as i32) != 0 {
            wide_ptr!("Smooth centerline")
        } else {
            (if (wall as i32) != 0 {
                wide_ptr!("Smooth curve")
            } else {
                wide_ptr!("Smooth outline")
            })
        },
        type_: CHECK_BOX,
        ..zeroed()
    };
    if !wall {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..zeroed()
        };
    }
    if line {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"curb".as_ptr().cast_mut(),
            label: wide_ptr!("Curbs"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"curbHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Curb height"),
            type_: POSITIVE,
            initial: 6.0f64,
            min: 1.0f64,
            max: 24.0f64,
            ..zeroed()
        };
    }
    if !wall {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Measurements"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.area as *mut i8,
            ..zeroed()
        };
    }
    if (wall as i32) != 0 || (line as i32) != 0 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Measurements"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.length0 as *mut i8,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Measurements"),
        path: c"_grade".as_ptr().cast_mut(),
        label: wide_ptr!("Elevation"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut edit.grade as *mut i8,
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: if (wall as i32) != 0 {
            wide_ptr!("Terrain Wall Specification")
        } else {
            wide_ptr!("Terrain Feature Specification")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        defaults: initial,
        context: &raw mut edit as *mut c_void,
        on_edit: site_feature_changed as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let kind: *mut i8 = if !get(draft, c"kind".as_ptr().cast_mut()).is_null() {
            text(draft, c"kind".as_ptr().cast_mut())
        } else {
            text(o, c"kind".as_ptr().cast_mut())
        };
        if !is(o, c"kind".as_ptr().cast_mut(), kind)
            && get(
                draft,
                if (wall as i32) != 0 {
                    c"height".as_ptr().cast_mut()
                } else {
                    c"_height".as_ptr().cast_mut()
                },
            )
            .is_null()
        {
            setnum(
                draft,
                if (wall as i32) != 0 {
                    c"height".as_ptr().cast_mut()
                } else {
                    c"_height".as_ptr().cast_mut()
                },
                feature_level(&raw mut edit, kind),
            );
        }
        if !wall && !get(draft, c"_height".as_ptr().cast_mut()).is_null() {
            let x: f64 = num(draft, c"_height".as_ptr().cast_mut());
            setnum(
                draft,
                c"raise".as_ptr().cast_mut(),
                if strcmp(kind, c"pond".as_ptr().cast_mut()) == 0 {
                    (-fabs(x))
                } else {
                    x
                },
            );
            unset(draft, c"_height".as_ptr().cast_mut());
        }
        if !get(draft, c"material".as_ptr().cast_mut()).is_null()
            && !is(draft, c"material".as_ptr().cast_mut(), mat)
        {
            let mut key: [i8; 768] = [0; 768];
            let written: i32 = snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 768]>(),
                c"%s:surface".as_ptr().cast_mut(),
                id(o),
            );
            if (written > 0 && written < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
                unset(
                    get(plan(), c"materials".as_ptr().cast_mut()),
                    &raw mut key as *mut i8,
                );
            }
        }
        merge_fields(o, draft);
        if (line as i32) != 0
            && (is(o, c"kind".as_ptr().cast_mut(), c"path".as_ptr().cast_mut()) as i32) != 0
        {
            unset(o, c"curb".as_ptr().cast_mut());
        }
        changed(true);
    }
    drop(options);
    drop(materials);
    drop(initial);
    drop(draft);
    drop(cfg);
}

#[no_mangle]
pub unsafe extern "C" fn site_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let group: *mut i8 = entity_group(plan(), o);
    if strcmp(group, c"terrain".as_ptr().cast_mut()) == 0 {
        if terrain_settings() {
            changed(true);
        }
        return true;
    }
    if strcmp(group, c"fences".as_ptr().cast_mut()) == 0 {
        edit_fence(o);
        return true;
    }
    if strcmp(group, c"paved".as_ptr().cast_mut()) == 0
        || strcmp(group, c"terrainWalls".as_ptr().cast_mut()) == 0
    {
        site_feature_editor(o, strcmp(group, c"terrainWalls".as_ptr().cast_mut()) == 0);
        return true;
    }
    let mut f: [Setting; 12] = [zeroed::<Setting>(); 12];
    let mut n: i32 = 0;
    let mut title: *mut u16 = wide_ptr!("Site Specification");
    if strcmp(group, c"propertyLines".as_ptr().cast_mut()) == 0 {
        if !visiting_specs() && count(get(o, c"pts".as_ptr().cast_mut())) <= 1024 {
            survey_parcel(o);
            return true;
        }
        title = wide_ptr!("Property Line Specification");
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Property"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..zeroed()
        };
        if count(get(o, c"pts".as_ptr().cast_mut())) >= 3 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Property"),
                path: c"closed".as_ptr().cast_mut(),
                label: wide_ptr!("Closed parcel"),
                type_: CHECK_BOX,
                initial: 1.0f64,
                ..zeroed()
            };
        }
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Property"),
            path: c"showBearings".as_ptr().cast_mut(),
            label: wide_ptr!("Show bearings"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Property"),
            path: c"setback".as_ptr().cast_mut(),
            label: wide_ptr!("Setback"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 2400.0f64,
            ..zeroed()
        };
    } else if strcmp(group, c"points".as_ptr().cast_mut()) == 0
        || strcmp(group, c"lines".as_ptr().cast_mut()) == 0
    {
        title = wide_ptr!("Elevation Specification");
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Elevation"),
            path: c"z".as_ptr().cast_mut(),
            label: wide_ptr!("Elevation"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
        if strcmp(group, c"lines".as_ptr().cast_mut()) == 0 {
            if count(get(o, c"pts".as_ptr().cast_mut())) >= 3 {
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Elevation"),
                    path: c"closed".as_ptr().cast_mut(),
                    label: wide_ptr!("Level region"),
                    type_: CHECK_BOX,
                    ..zeroed()
                };
            }
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Elevation"),
                path: c"spline".as_ptr().cast_mut(),
                label: wide_ptr!("Smooth curve"),
                type_: CHECK_BOX,
                ..zeroed()
            };
        } else {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Elevation"),
                path: c"p.x".as_ptr().cast_mut(),
                label: wide_ptr!("X"),
                type_: DISTANCE,
                initial: 0.0f64,
                min: -10000000.0f64,
                max: 10000000.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Elevation"),
                path: c"p.y".as_ptr().cast_mut(),
                label: wide_ptr!("Y"),
                type_: DISTANCE,
                initial: 0.0f64,
                min: -10000000.0f64,
                max: 10000000.0f64,
                ..zeroed()
            };
        }
    } else if strcmp(group, c"modifiers".as_ptr().cast_mut()) == 0 {
        title = wide_ptr!("Terrain Region Specification");
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Region"),
            path: c"kind".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"hill=Hill|valley=Valley|flat=Flat|raised=Raised|lowered=Lowered|hole=Hole"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Region"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height or depth"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1000000.0f64,
            ..zeroed()
        };
        if !get(o, c"c".as_ptr().cast_mut()).is_null() {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Region"),
                path: c"r".as_ptr().cast_mut(),
                label: wide_ptr!("Radius"),
                type_: POSITIVE,
                initial: 12.0f64,
                min: 0.1f64,
                max: 1000000.0f64,
                ..zeroed()
            };
        } else {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Region"),
                path: c"spline".as_ptr().cast_mut(),
                label: wide_ptr!("Smooth curve"),
                type_: CHECK_BOX,
                ..zeroed()
            };
        }
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Region"),
            path: c"autoLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Use average when flat"),
            type_: CHECK_BOX,
            initial: ((get(o, c"elevation".as_ptr().cast_mut()).is_null()
                || (*get(o, c"elevation".as_ptr().cast_mut())).kind == NIL)
                as i32) as f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Region"),
            path: c"elevation".as_ptr().cast_mut(),
            label: wide_ptr!("Flat elevation"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
    } else if strcmp(group, c"breaks".as_ptr().cast_mut()) == 0 {
        title = wide_ptr!("Terrain Break Specification");
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Break"),
            path: c"spline".as_ptr().cast_mut(),
            label: wide_ptr!("Smooth curve"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    } else {
        return false;
    }
    let mut ui: Inspector = Inspector {
        title: title,
        target: o,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        if !get(o, c"autoLevel".as_ptr().cast_mut()).is_null() {
            if flag(o, c"autoLevel".as_ptr().cast_mut()) {
                unset(o, c"elevation".as_ptr().cast_mut());
            } else if !(fpclassify(
                2,
                1,
                -1i32,
                -2i32,
                0,
                number(o, c"elevation".as_ptr().cast_mut(), f32::NAN as f64) as f64,
            ) <= 0)
            {
                setnum(o, c"elevation".as_ptr().cast_mut(), 0.0f64);
            }
            unset(o, c"autoLevel".as_ptr().cast_mut());
        }
        changed(true);
    }
    return true;
}
