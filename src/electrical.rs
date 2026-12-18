use crate::*;
unsafe fn electrical(p: *mut Json) -> *mut Json {
    return get(settings(p), c"electrical".as_ptr().cast_mut());
}

unsafe fn devices() -> *mut Json {
    return get(app.lib.data, c"items".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn device_meta(o: *mut Json) -> *mut Json {
    return get(definition(app.lib, o), c"electrical".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn device_connectable(o: *mut Json) -> bool {
    return !is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"el-added-light".as_ptr().cast_mut(),
    ) && (!device_meta(o).is_null() || (has_lights(o) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn electrical_slot(p: *mut Json, key: *mut i8) -> *mut Json {
    let mut it: *mut Json = get(
        devices(),
        text(get(electrical(p), c"library".as_ptr().cast_mut()), key),
    );
    if it.is_null() {
        it = get(
            devices(),
            text(
                property(
                    app.lib.data,
                    c"electrical.defaults.library".as_ptr().cast_mut(),
                ),
                key,
            ),
        );
    }
    return it;
}

#[no_mangle]
pub unsafe extern "C" fn device_defaults(p: *mut Json, o: *mut Json, key: *mut i8) {
    let props: *mut Json = get(get(electrical(p), c"libraryProps".as_ptr().cast_mut()), key);
    if !props.is_null() && count(props) != 0 {
        merge_fields(ensure(o, c"props".as_ptr().cast_mut(), OBJECT), props);
    }
}

#[no_mangle]
pub unsafe extern "C" fn device_fits_slot(it: *mut Json, slot: *mut i8) -> bool {
    if it.is_null()
        || (*slot) == 0
        || (is(
            it,
            c"id".as_ptr().cast_mut(),
            c"el-added-light".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let m: *mut Json = get(it, c"electrical".as_ptr().cast_mut());
    let wall: bool = is(
        it,
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    );
    let ceiling: bool = is(
        it,
        c"mount".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
    );
    if strncmp(slot, c"light".as_ptr().cast_mut(), 5usize) == 0 {
        if count(get(it, c"lights".as_ptr().cast_mut())) == 0
            || (m.is_null()
                && _strnicmp(
                    text(it, c"category".as_ptr().cast_mut()),
                    c"lighting".as_ptr().cast_mut(),
                    8usize,
                ) != 0)
        {
            return false;
        }
        if strcmp(slot, c"lightCeiling".as_ptr().cast_mut()) == 0
            || strcmp(slot, c"lightSink".as_ptr().cast_mut()) == 0
        {
            return ceiling;
        }
        if strcmp(slot, c"lightWall".as_ptr().cast_mut()) == 0
            || strcmp(slot, c"lightExterior".as_ptr().cast_mut()) == 0
        {
            return wall;
        }
        return strcmp(slot, c"lightPath".as_ptr().cast_mut()) == 0 && !wall && !ceiling;
    }
    if strncmp(slot, c"switch".as_ptr().cast_mut(), 6usize) == 0 {
        return (is(
            m,
            c"kind".as_ptr().cast_mut(),
            c"switch".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || ((wall as i32) != 0
                && (is(
                    m,
                    c"kind".as_ptr().cast_mut(),
                    c"device".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                && ((is(
                    it,
                    c"id".as_ptr().cast_mut(),
                    c"el-thermostat".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        it,
                        c"id".as_ptr().cast_mut(),
                        c"el-doorbell".as_ptr().cast_mut(),
                    ) as i32)
                        != 0));
    }
    if strcmp(slot, c"outletFloor".as_ptr().cast_mut()) == 0 {
        return (is(
            m,
            c"kind".as_ptr().cast_mut(),
            c"outlet".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (is(
                it,
                c"mount".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) as i32)
                != 0;
    }
    return strncmp(slot, c"outlet".as_ptr().cast_mut(), 6usize) == 0
        && (wall as i32) != 0
        && ((is(
            m,
            c"kind".as_ptr().cast_mut(),
            c"outlet".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(m, c"kind".as_ptr().cast_mut(), c"jack".as_ptr().cast_mut()) as i32) != 0);
}

#[no_mangle]
pub unsafe extern "C" fn select_device_default(
    cfg: *mut Json,
    key: *mut i8,
    it: *mut Json,
    props: *mut Json,
) -> bool {
    if cfg.is_null() || !device_fits_slot(it, key) {
        return false;
    }
    let library: *mut Json = ensure(cfg, c"library".as_ptr().cast_mut(), OBJECT);
    let properties: *mut Json = ensure(cfg, c"libraryProps".as_ptr().cast_mut(), OBJECT);
    if library.is_null() || properties.is_null() {
        return false;
    }
    let different: bool = !is(library, key, id(it));
    setstr(library, key, id(it));
    if !props.is_null() {
        let saved: *mut Json = node(OBJECT);
        let mut names: [*mut i8; 5] = [
            c"lumens".as_ptr().cast_mut(),
            c"kelvin".as_ptr().cast_mut(),
            c"autoType".as_ptr().cast_mut(),
            c"lightSources".as_ptr().cast_mut(),
            c"brightness".as_ptr().cast_mut(),
        ];
        {
            let mut j: i32 = 0;
            while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let name: *mut i8 = *(&raw mut names as *mut *mut i8).offset(j as isize);
                    if !get(props, name).is_null() {
                        put(saved, name, copy(get(props, name)));
                    }
                }
                j += 1;
            }
        }
        if count(saved) != 0 {
            put(properties, key, saved);
        } else {
            drop(saved);
            unset(properties, key);
        }
    } else if different {
        unset(properties, key);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn device_slot(o: *mut Json, exterior: bool) -> *mut i8 {
    let m: *mut Json = device_meta(o);
    let it: *mut Json = definition(app.lib, o);
    if it.is_null()
        || (is(
            o,
            c"catalogId".as_ptr().cast_mut(),
            c"el-added-light".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return null_mut::<i8>();
    }
    if is(
        m,
        c"kind".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
    ) {
        return if (exterior as i32) != 0 {
            c"switchExterior".as_ptr().cast_mut()
        } else {
            c"switch".as_ptr().cast_mut()
        };
    }
    if (is(
        m,
        c"kind".as_ptr().cast_mut(),
        c"outlet".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(m, c"kind".as_ptr().cast_mut(), c"jack".as_ptr().cast_mut()) as i32) != 0
    {
        if is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        ) {
            return c"outletFloor".as_ptr().cast_mut();
        }
        if !is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"wall".as_ptr().cast_mut(),
        ) {
            return null_mut::<i8>();
        }
        if !get(m, c"circuit".as_ptr().cast_mut()).is_null() {
            return c"outlet220".as_ptr().cast_mut();
        }
        if exterior {
            return c"outletExterior".as_ptr().cast_mut();
        }
        return if !strstr(id(it), c"gfci".as_ptr().cast_mut()).is_null()
            || !strstr(id(it), c"gfi".as_ptr().cast_mut()).is_null()
        {
            c"outletGfci".as_ptr().cast_mut()
        } else {
            c"outlet110".as_ptr().cast_mut()
        };
    }
    let key: *mut i8 = if (is(
        it,
        c"mount".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"lightCeiling".as_ptr().cast_mut()
    } else {
        (if (is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"wall".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (if (exterior as i32) != 0 {
                c"lightExterior".as_ptr().cast_mut()
            } else {
                c"lightWall".as_ptr().cast_mut()
            })
        } else {
            c"lightPath".as_ptr().cast_mut()
        })
    };
    return (if (device_fits_slot(it, key) as i32) != 0 {
        key
    } else {
        null_mut::<i8>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn electrical_set_default(
    p: *mut Json,
    o: *mut Json,
    exterior: bool,
) -> bool {
    if o.is_null() {
        return false;
    }
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(p, o), c"wires".as_ptr().cast_mut()) == 0
    {
        let cfg: *mut Json = ensure(settings(p), c"electrical".as_ptr().cast_mut(), OBJECT);
        setnum(
            cfg,
            c"curvature".as_ptr().cast_mut(),
            clamp(
                fabs(number(
                    o,
                    c"bow".as_ptr().cast_mut(),
                    number(cfg, c"curvature".as_ptr().cast_mut(), 0.2f64),
                )),
                0.0f64,
                1.0f64,
            ),
        );
        return true;
    }
    let key: *mut i8 = device_slot(o, exterior);
    if key.is_null() {
        return false;
    }
    let cfg: *mut Json = ensure(settings(p), c"electrical".as_ptr().cast_mut(), OBJECT);
    if get(o, c"props".as_ptr().cast_mut()).is_null() {
        unset(get(cfg, c"libraryProps".as_ptr().cast_mut()), key);
    }
    return select_device_default(
        cfg,
        key,
        definition(app.lib, o),
        get(o, c"props".as_ptr().cast_mut()),
    );
}

unsafe fn exterior_device(o: *mut Json) -> bool {
    let index: i32 = room_at(&raw mut app.faces, device_anchor(o));
    if index < 0 {
        return true;
    }
    let kind: *mut i8 = room_kind(
        app.lib,
        plan(),
        (*app.faces.room.offset(index as isize)).tag,
    );
    return strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"porch".as_ptr().cast_mut()) == 0;
}

#[no_mangle]
pub unsafe extern "C" fn convertible_outlet(o: *mut Json, to_gfci: bool) -> bool {
    let m: *mut Json = device_meta(o);
    if !is(
        m,
        c"kind".as_ptr().cast_mut(),
        c"outlet".as_ptr().cast_mut(),
    ) || !is(m, c"mount".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut())
        || !get(m, c"circuit".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let gfci: bool = ((is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"el-outlet-wp".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || strstr(
            text(o, c"catalogId".as_ptr().cast_mut()),
            c"gfci".as_ptr().cast_mut(),
        ) != (null_mut::<c_void>() as *mut i8));
    return (gfci as i32) != (to_gfci as i32);
}

unsafe fn front(o: *mut Json) -> V {
    return rotate(v(0.0f64, 1.0f64), num(o, c"rotation".as_ptr().cast_mut()));
}

unsafe fn back(o: *mut Json) -> V {
    return sub(
        xy(o),
        mul(front(o), num(o, c"depth".as_ptr().cast_mut()) * 0.5f64),
    );
}

#[no_mangle]
pub unsafe extern "C" fn device_anchor(o: *mut Json) -> V {
    return if (is(
        definition(app.lib, o),
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        add(back(o), mul(front(o), 5.8f64))
    } else {
        xy(o)
    };
}

unsafe fn wall_device_host(w: *mut Json) -> bool {
    return !w.is_null()
        && length(vec(w)) >= 1.0f64
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Socket {
    pub wall: *mut Json,
    pub side: f64,
    pub x: f64,
    pub distance: f64,
}
unsafe fn on_face(o: *mut Json, w: *mut Json, thickness: f64, tolerance: f64) -> Socket {
    let u: V = unit(vec(w));
    let delta: V = sub(back(o), pt(w, c"a".as_ptr().cast_mut()));
    let d: f64 = cross(u, delta);
    let side: f64 = (if (if fabs(d) > 1e-06f64 {
        d
    } else {
        cross(u, front(o))
    }) >= 0.0f64
    {
        1
    } else {
        (-1i32)
    }) as f64;
    let gap: f64 = fabs(fabs(d) - thickness * 0.5f64);
    let x: f64 = dot(delta, u);
    if w.is_null()
        || length(vec(w)) < 1.0f64
        || gap > tolerance
        || cross(u, front(o)) * side < 0.9f64
        || x < (-0.5f64)
        || x > length(vec(w)) + 0.5f64
    {
        return zeroed::<Socket>();
    }
    return Socket {
        wall: w,
        side: side,
        x: x,
        distance: gap,
    };
}

unsafe fn find_face(p: *mut Json, o: *mut Json, tolerance: f64) -> Socket {
    let mut best: Socket = zeroed::<Socket>();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(
                    w,
                    c"levelId".as_ptr().cast_mut(),
                    text(o, c"levelId".as_ptr().cast_mut()),
                ) || !wall_device_host(w)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let s: Socket = on_face(o, w, num(w, c"thickness".as_ptr().cast_mut()), tolerance);
                if !s.wall.is_null() && (best.wall.is_null() || s.distance < best.distance) {
                    best = s;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn attach_device(o: *mut Json, w: *mut Json, side: f64, x: f64) {
    let len: f64 = length(vec(w));
    let half: f64 = fmin(
        0.5f64 * num(o, c"width".as_ptr().cast_mut()) + 0.5f64,
        len * 0.5f64,
    );
    let n: V = mul(perp(unit(vec(w))), side);
    let q: V = add(
        along(w, clamp(x, half, len - half)),
        mul(
            n,
            0.5f64
                * (num(w, c"thickness".as_ptr().cast_mut()) + num(o, c"depth".as_ptr().cast_mut())),
        ),
    );
    setxy(
        o,
        v(
            round(q.x * 1000.0f64) / 1000.0f64,
            round(q.y * 1000.0f64) / 1000.0f64,
        ),
    );
    setnum(o, c"rotation".as_ptr().cast_mut(), atan2(-n.x, n.y));
    let ref_: *mut Json = ensure(o, c"elecWall".as_ptr().cast_mut(), OBJECT);
    setstr(ref_, c"wall".as_ptr().cast_mut(), id(w));
    setpt(
        ref_,
        c"a".as_ptr().cast_mut(),
        pt(w, c"a".as_ptr().cast_mut()),
    );
    setpt(
        ref_,
        c"b".as_ptr().cast_mut(),
        pt(w, c"b".as_ptr().cast_mut()),
    );
    setnum(
        ref_,
        c"t".as_ptr().cast_mut(),
        num(w, c"thickness".as_ptr().cast_mut()),
    );
}

unsafe fn follow(p: *mut Json, o: *mut Json, migration: bool) -> bool {
    if !is(
        device_meta(o),
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) {
        unset(o, c"elecWall".as_ptr().cast_mut());
        return true;
    }
    let ref_: *mut Json = get(o, c"elecWall".as_ptr().cast_mut());
    let w: *mut Json = find_id(
        get(p, c"walls".as_ptr().cast_mut()),
        text(ref_, c"wall".as_ptr().cast_mut()),
    );
    let mut placed: Socket = on_face(o, ref_, num(ref_, c"t".as_ptr().cast_mut()), 0.75f64);
    let attached: bool = !placed.wall.is_null()
        && (w.is_null()
            || (is(
                w,
                c"levelId".as_ptr().cast_mut(),
                text(o, c"levelId".as_ptr().cast_mut()),
            ) as i32)
                != 0);
    if (attached as i32) != 0 && (wall_device_host(w) as i32) != 0 {
        let a: V = pt(w, c"a".as_ptr().cast_mut());
        let b: V = pt(w, c"b".as_ptr().cast_mut());
        let old_a: V = pt(ref_, c"a".as_ptr().cast_mut());
        let old_b: V = pt(ref_, c"b".as_ptr().cast_mut());
        let same_a: bool = dist(a, old_a) < 0.01f64;
        let same_b: bool = dist(b, old_b) < 0.01f64;
        if ((same_a as i32) != 0
            && (same_b as i32) != 0
            && fabs(num(ref_, c"t".as_ptr().cast_mut()) - num(w, c"thickness".as_ptr().cast_mut()))
                < 0.01f64)
        {
            return true;
        }
        let len: f64 = dist(a, b);
        let old_len: f64 = dist(old_a, old_b);
        if dist(a, old_b) < 0.01f64 && dist(b, old_a) < 0.01f64 {
            placed.x = len - placed.x;
            placed.side *= -1i32 as f64;
        } else if (same_b as i32) != 0 && !same_a {
            placed.x += len - old_len;
        } else if !same_a && fabs(len - old_len) >= 0.01f64 {
            placed.x = dot(sub(back(o), a), unit(vec(w)));
        }
        if placed.x >= (-0.5f64) && placed.x <= len + 0.5f64 {
            attach_device(o, w, placed.side, placed.x);
            return true;
        }
    }
    let fit: Socket = find_face(
        p,
        o,
        if (attached as i32) != 0 && w.is_null() {
            12.0f64
        } else {
            1.5f64
        },
    );
    if !fit.wall.is_null() {
        attach_device(o, fit.wall, fit.side, fit.x);
    } else if (attached as i32) != 0 && w.is_null() && !migration {
        return false;
    } else if (attached as i32) != 0 && (wall_device_host(w) as i32) != 0 {
        attach_device(o, w, placed.side, placed.x);
    } else {
        unset(o, c"elecWall".as_ptr().cast_mut());
    }
    return true;
}

unsafe fn remove_device(p: *mut Json, o: *mut Json) {
    if p == plan() {
        if selected(o) {
            toggle_selection(o);
        }
        if app.wire == o || app.wire_press == o || app.wire_first == o {
            reset_wiring();
        }
    }
    erase(p, o);
}

unsafe fn unique_pair(wires: *mut Json, count0: i32, a: *mut i8, b: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                let w: *mut Json = at(wires, i);
                if ((is(w, c"from".as_ptr().cast_mut(), a) as i32) != 0
                    && (is(w, c"to".as_ptr().cast_mut(), b) as i32) != 0)
                    || ((is(w, c"from".as_ptr().cast_mut(), b) as i32) != 0
                        && (is(w, c"to".as_ptr().cast_mut(), a) as i32) != 0)
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn migrate_electrical(p: *mut Json) {
    let d: *mut Json = property(app.lib.data, c"electrical.defaults".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    if d.is_null() || s.is_null() {
        return;
    }
    let mut cfg: *mut Json = get(s, c"electrical".as_ptr().cast_mut());
    if cfg.is_null() || (*cfg).kind != OBJECT {
        cfg = put(s, c"electrical".as_ptr().cast_mut(), node(OBJECT));
    }
    if !get(cfg, c"counterHeight".as_ptr().cast_mut()).is_null()
        && get(cfg, c"aboveCabinet".as_ptr().cast_mut()).is_null()
    {
        setnum(
            cfg,
            c"aboveCabinet".as_ptr().cast_mut(),
            clamp(
                number(cfg, c"counterHeight".as_ptr().cast_mut(), 42.0f64) - 36.0f64,
                0.0f64,
                60.0f64,
            ),
        );
    }
    unset(cfg, c"counterHeight".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(d) {
            {
                let v0: *mut Json = at(d, i);
                let value: *mut Json = get(cfg, (*v0).key);
                if value.is_null() || ((*v0).kind != NIL && (*value).kind != (*v0).kind) {
                    put(cfg, (*v0).key, copy(v0));
                }
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct ElectricalRecord245 {
        pub key: *mut i8,
        pub lo: f64,
        pub hi: f64,
    }
    let mut ranges: [ElectricalRecord245; 6] = [
        ElectricalRecord245 {
            key: c"outletHeight".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 120.0f64,
        },
        ElectricalRecord245 {
            key: c"switchHeight".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 120.0f64,
        },
        ElectricalRecord245 {
            key: c"aboveCabinet".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 60.0f64,
        },
        ElectricalRecord245 {
            key: c"cabinetSide".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 96.0f64,
        },
        ElectricalRecord245 {
            key: c"garageHeight".as_ptr().cast_mut(),
            lo: 2.0f64,
            hi: 120.0f64,
        },
        ElectricalRecord245 {
            key: c"curvature".as_ptr().cast_mut(),
            lo: 0.0f64,
            hi: 1.0f64,
        },
    ];
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[ElectricalRecord245; 6]>() / size_of::<ElectricalRecord245>()) as i32))
        {
            {
                let key: *mut i8 =
                    (*(&raw mut ranges as *mut ElectricalRecord245).offset(i as isize)).key;
                setnum(
                    cfg,
                    key,
                    clamp(
                        number(cfg, key, num(d, key)),
                        (*(&raw mut ranges as *mut ElectricalRecord245).offset(i as isize)).lo,
                        (*(&raw mut ranges as *mut ElectricalRecord245).offset(i as isize)).hi,
                    ),
                );
            }
            i += 1;
        }
    }
    if !is(
        cfg,
        c"lineStyle".as_ptr().cast_mut(),
        c"solid".as_ptr().cast_mut(),
    ) && !is(
        cfg,
        c"lineStyle".as_ptr().cast_mut(),
        c"dashed".as_ptr().cast_mut(),
    ) && !is(
        cfg,
        c"lineStyle".as_ptr().cast_mut(),
        c"dotted".as_ptr().cast_mut(),
    ) {
        setstr(
            cfg,
            c"lineStyle".as_ptr().cast_mut(),
            text(d, c"lineStyle".as_ptr().cast_mut()),
        );
    }
    let color0: *mut i8 = text(cfg, c"lineColor".as_ptr().cast_mut());
    let digits: usize = if (*color0.offset(0isize) as i32) == 35 {
        strspn(
            color0.offset(1isize),
            c"0123456789abcdefABCDEF".as_ptr().cast_mut(),
        )
    } else {
        0usize
    };
    if (digits < 3usize
        || digits > 8usize
        || (*color0.offset((digits + 1usize) as isize) as i32) != 0)
    {
        setstr(
            cfg,
            c"lineColor".as_ptr().cast_mut(),
            text(d, c"lineColor".as_ptr().cast_mut()),
        );
    }
    let lib: *mut Json = get(cfg, c"library".as_ptr().cast_mut());
    let props: *mut Json = get(cfg, c"libraryProps".as_ptr().cast_mut());
    let defs: *mut Json = get(d, c"library".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defs) {
            {
                let key: *mut i8 = (*at(defs, i)).key;
                if (*text(lib, key)) == 0 {
                    setstr(lib, key, text(defs, key));
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = count(props) - 1;
        while i >= 0 {
            if (*at(props, i)).kind != OBJECT || get(defs, (*at(props, i)).key).is_null() {
                remove_at(props, i);
            }
            i -= 1;
        }
    }
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    if find_id(sets, c"electrical-plan".as_ptr().cast_mut()).is_null() {
        let template0: *mut Json = get(
            at(get(app.lib.data, c"templates".as_ptr().cast_mut()), 0),
            c"plan".as_ptr().cast_mut(),
        );
        let original: *mut Json = find_id(
            get(template0, c"layerSets".as_ptr().cast_mut()),
            c"electrical-plan".as_ptr().cast_mut(),
        );
        if !original.is_null() {
            push(sets, copy(original));
        }
    }
    let lights: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    if lights.is_null() || (*lights).kind != ARRAY {
        put(p, c"lightSets".as_ptr().cast_mut(), node(ARRAY));
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Device {
    pub object: *mut Json,
    pub group: i32,
    pub load: i32,
    pub is_switch: bool,
    pub source: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Lookup {
    pub id: *mut i8,
    pub i: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Connection {
    pub a: i32,
    pub b: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Circuit {
    pub device: *mut Device,
    pub index: *mut Lookup,
    pub edge: *mut Connection,
    pub n: i32,
    pub m: i32,
}
unsafe extern "C" fn index_order(a: *mut c_void, b: *mut c_void) -> i32 {
    return strcmp((*(a as *mut Lookup)).id, (*(b as *mut Lookup)).id);
}

unsafe fn device_index(c: *mut Circuit, key: *mut i8) -> i32 {
    let mut probe: Lookup = Lookup { id: key, i: 0 };
    let result: *mut Lookup = ((if (*c).n != 0 {
        bsearch(
            &raw mut probe as *mut c_void,
            (*c).index as *mut c_void,
            (*c).n as usize,
            size_of::<Lookup>(),
            index_order as *mut c_void,
        )
    } else {
        null_mut::<c_void>()
    }) as *mut Lookup);
    return if !result.is_null() {
        (*result).i
    } else {
        (-1i32)
    };
}

// The clipboard holds only the selected fixtures' states. A cut also remembers
// wires to stationary devices, which can be restored only in the source plan.

unsafe fn index_devices(items: *mut Json) -> Circuit {
    let mut index: Circuit = zeroed::<Circuit>();
    index.index = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<Lookup>()),
    ) as *mut Lookup);
    {
        let mut i: i32 = 0;
        while i < count(items) {
            {
                let key: *mut i8 = id(at(items, i));
                if (*key) != 0 {
                    (*index.index.offset({
                        let place = &raw mut index.n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Lookup { id: key, i: i };
                }
            }
            i += 1;
        }
    }
    if index.n > 1 {
        qsort(
            index.index as *mut c_void,
            index.n as usize,
            size_of::<Lookup>(),
            index_order as *mut c_void,
        );
    }
    return index;
}

#[no_mangle]
pub unsafe extern "C" fn clip_devices(clip: *mut Json, p: *mut Json, cutting: bool) {
    let items: *mut Json = get(clip, c"objects".as_ptr().cast_mut());
    if count(items) == 0 {
        return;
    }
    let mut index: Circuit = index_devices(items);
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let out: *mut Json = get(clip, c"wires".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(wires) {
            {
                let wire: *mut Json = at(wires, i);
                let a: bool =
                    device_index(&raw mut index, text(wire, c"from".as_ptr().cast_mut())) >= 0;
                let b: bool =
                    device_index(&raw mut index, text(wire, c"to".as_ptr().cast_mut())) >= 0;
                if (if (cutting as i32) != 0 {
                    (((a as i32) != 0 || (b as i32) != 0) as i32)
                } else {
                    (((a as i32) != 0 && (b as i32) != 0) as i32)
                }) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                push(out, copy(wire));
                clip_appearance(clip, c"wires".as_ptr().cast_mut(), wire, wire);
                if !a || !b {
                    setbool(
                        ensure(clip, c"externalDevices".as_ptr().cast_mut(), OBJECT),
                        text(
                            wire,
                            if (a as i32) != 0 {
                                c"to".as_ptr().cast_mut()
                            } else {
                                c"from".as_ptr().cast_mut()
                            },
                        ),
                        true,
                    );
                }
            }
            i += 1;
        }
    }
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let set: *mut Json = at(sets, i);
                let mut saved: *mut Json = null_mut::<Json>();
                {
                    let mut field0: i32 = 0;
                    while field0 < 2 {
                        {
                            let key: *mut i8 = if field0 != 0 {
                                c"brightness".as_ptr().cast_mut()
                            } else {
                                c"on".as_ptr().cast_mut()
                            };
                            let list: *mut Json = get(set, key);
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < count(list) {
                                    {
                                        let state: *mut Json = at(list, j);
                                        if (*state).key.is_null()
                                            || device_index(&raw mut index, (*state).key) < 0
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        if saved.is_null() {
                                            saved = ensure(
                                                ensure(
                                                    clip,
                                                    c"lightStates".as_ptr().cast_mut(),
                                                    OBJECT,
                                                ),
                                                id(set),
                                                OBJECT,
                                            );
                                        }
                                        push(ensure(saved, key, OBJECT), copy(state));
                                    }
                                    j += 1;
                                }
                            }
                        }
                        field0 += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(index.index as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn paste_light_states(p: *mut Json, clip: *mut Json, ids: *mut Json) {
    let states: *mut Json = get(clip, c"lightStates".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(states) {
            {
                let state: *mut Json = at(states, i);
                let set: *mut Json =
                    find_id(get(p, c"lightSets".as_ptr().cast_mut()), (*state).key);
                if set.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut field0: i32 = 0;
                    while field0 < 2 {
                        {
                            let key: *mut i8 = if field0 != 0 {
                                c"brightness".as_ptr().cast_mut()
                            } else {
                                c"on".as_ptr().cast_mut()
                            };
                            let list: *mut Json = get(state, key);
                            {
                                let mut j: i32 = 0;
                                while j < count(list) {
                                    {
                                        let entry: *mut Json = at(list, j);
                                        let to: *mut i8 = text(ids, (*entry).key);
                                        if (*to) != 0 {
                                            put(ensure(set, key, OBJECT), to, copy(entry));
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        field0 += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DevicePair {
    pub a: i32,
    pub b: i32,
    pub order: i32,
}
unsafe extern "C" fn pair_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut DevicePair = a as *mut DevicePair;
    let y: *mut DevicePair = b as *mut DevicePair;
    return if (*x).a != (*y).a {
        ((*x).a - (*y).a)
    } else {
        (if (*x).b != (*y).b {
            ((*x).b - (*y).b)
        } else {
            ((*x).order - (*y).order)
        })
    };
}

unsafe fn compact_connections(p: *mut Json, wires: *mut Json, keep: *mut bool, removed: bool) {
    let n: i32 = count(wires);
    if n == 0 {
        return;
    }
    if (removed as i32) != 0 || count(get(p, c"objectLayers".as_ptr().cast_mut())) != 0 {
        {
            let mut i: i32 = 0;
            while i < count(wires) {
                if !(*keep.offset(i as isize)) && (*id(at(wires, i)) as i32) != 0 {
                    if removed {
                        clear_entity_bindings(p, at(wires, i));
                    } else {
                        clear_layer(p, at(wires, i));
                    }
                }
                i += 1;
            }
        }
    }
    let mut dest: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let w: *mut Json = at(wires, i);
                if *keep.offset(i as isize) {
                    (*(*wires).child.offset({
                        let place = &raw mut dest;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = w;
                } else {
                    if p == plan() && (selected(w) as i32) != 0 {
                        toggle_selection(w);
                    }
                    drop(w);
                }
            }
            i += 1;
        }
    }
    (*wires).n = dest;
}

unsafe fn clean_connections(p: *mut Json, index: *mut Circuit) {
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let n: i32 = count(wires);
    if n == 0 {
        return;
    }
    let pairs: *mut DevicePair = (resize(
        null_mut::<c_void>(),
        ((n as usize) * size_of::<DevicePair>()),
    ) as *mut DevicePair);
    let keep: *mut bool =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<bool>())) as *mut bool);
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(wires) {
            {
                let w: *mut Json = at(wires, i);
                let a: i32 = device_index(index, text(w, c"from".as_ptr().cast_mut()));
                let b: i32 = device_index(index, text(w, c"to".as_ptr().cast_mut()));
                (*keep.offset(i as isize)) = false;
                if a < 0
                    || b < 0
                    || a == b
                    || !is(
                        at(items, a),
                        c"levelId".as_ptr().cast_mut(),
                        text(at(items, b), c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*pairs.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = DevicePair {
                    a: if a < b { a } else { b },
                    b: if a < b { b } else { a },
                    order: i,
                };
            }
            i += 1;
        }
    }
    if m > 1 {
        qsort(
            pairs as *mut c_void,
            m as usize,
            size_of::<DevicePair>(),
            pair_order as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < m {
            {
                let pair: DevicePair = *pairs.offset(i as isize);
                if i != 0
                    && (*pairs.offset((i - 1) as isize)).a == pair.a
                    && (*pairs.offset((i - 1) as isize)).b == pair.b
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                (*keep.offset(pair.order as isize)) = true;
                let w: *mut Json = at(wires, pair.order);
                if (*id(w)) == 0 {
                    assign_entity_id(w, c"wires".as_ptr().cast_mut());
                }
                let level: *mut i8 = text(at(items, pair.a), c"levelId".as_ptr().cast_mut());
                if !is(w, c"levelId".as_ptr().cast_mut(), level) {
                    setstr(w, c"levelId".as_ptr().cast_mut(), level);
                }
                if !get(w, c"bow".as_ptr().cast_mut()).is_null() {
                    setnum(
                        w,
                        c"bow".as_ptr().cast_mut(),
                        clamp(num(w, c"bow".as_ptr().cast_mut()), -1i32 as f64, 1.0f64),
                    );
                }
            }
            i += 1;
        }
    }
    compact_connections(p, wires, keep, false);
    free(keep as *mut c_void);
    free(pairs as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn normalize_electrical(p: *mut Json, migration: bool) {
    if migration {
        migrate_electrical(p);
    }
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let cfg: *mut Json = electrical(p);
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    if !get(app.lib.data, c"electrical".as_ptr().cast_mut()).is_null() {
        {
            let mut i: i32 = count(items) - 1;
            while i >= 0 {
                {
                    let o: *mut Json = at(items, i);
                    if strncmp(
                        text(o, c"catalogId".as_ptr().cast_mut()),
                        c"el-".as_ptr().cast_mut(),
                        3usize,
                    ) == 0
                        || !get(o, c"elecWall".as_ptr().cast_mut()).is_null()
                    {
                        if !follow(p, o, migration) {
                            remove_device(p, o);
                        }
                    }
                }
                i -= 1;
            }
        }
    }
    if count(wires) == 0 && count(sets) == 0 && (*text(cfg, c"lightSet".as_ptr().cast_mut())) == 0 {
        return;
    }
    let mut index: Circuit = index_devices(items);
    clean_connections(p, &raw mut index);
    {
        let mut i: i32 = count(sets) - 1;
        'cycle2: while i >= 0 {
            {
                let set: *mut Json = at(sets, i);
                if (*id(set)) == 0 {
                    remove_at(sets, i);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if (*text(set, c"name".as_ptr().cast_mut())) == 0 {
                    setstr(
                        set,
                        c"name".as_ptr().cast_mut(),
                        c"Light Set".as_ptr().cast_mut(),
                    );
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let field0: *mut i8 = if j != 0 {
                                c"brightness".as_ptr().cast_mut()
                            } else {
                                c"on".as_ptr().cast_mut()
                            };
                            let mut list: *mut Json = get(set, field0);
                            if list.is_null() || (*list).kind != OBJECT {
                                list = put(set, field0, node(OBJECT));
                            }
                            {
                                let mut k: i32 = count(list) - 1;
                                while k >= 0 {
                                    {
                                        let key: *mut i8 = (*at(list, k)).key;
                                        if key.is_null()
                                            || (*at(list, k)).kind
                                                != (if j != 0 { NUMBER } else { J_BOOL })
                                            || device_index(&raw mut index, key) < 0
                                        {
                                            remove_at(list, k);
                                        }
                                    }
                                    k -= 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            i -= 1;
        }
    }
    free(index.index as *mut c_void);
    if (*text(cfg, c"lightSet".as_ptr().cast_mut()) as i32) != 0
        && find_id(sets, text(cfg, c"lightSet".as_ptr().cast_mut())).is_null()
    {
        unset(cfg, c"lightSet".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn connect_wire(p: *mut Json, a: *mut Json, b: *mut Json) -> *mut Json {
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    if (flag(
        get(p, c"layerLocks".as_ptr().cast_mut()),
        c"electrical-wiring".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || a.is_null()
        || b.is_null()
        || a == b
        || !device_connectable(a)
        || !device_connectable(b)
        || !is(
            a,
            c"levelId".as_ptr().cast_mut(),
            text(b, c"levelId".as_ptr().cast_mut()),
        )
        || !unique_pair(wires, count(wires), id(a), id(b))
    {
        return null_mut::<Json>();
    }
    let w: *mut Json = create(
        p,
        c"wires".as_ptr().cast_mut(),
        text(a, c"levelId".as_ptr().cast_mut()),
    );
    setstr(w, c"from".as_ptr().cast_mut(), id(a));
    setstr(w, c"to".as_ptr().cast_mut(), id(b));
    return w;
}

unsafe fn endpoints(p: *mut Json, o: *mut Json, a: *mut *mut Json, b: *mut *mut Json) -> bool {
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    (*a) = find_id(items, text(o, c"from".as_ptr().cast_mut()));
    (*b) = find_id(items, text(o, c"to".as_ptr().cast_mut()));
    return !(*a).is_null() && !(*b).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn wire_radius(o: *mut Json) -> f64 {
    let it: *mut Json = definition(app.lib, o);
    return if (is(
        it,
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        4.4f64
    } else {
        (if (is(
            get(it, c"electrical".as_ptr().cast_mut()),
            c"kind".as_ptr().cast_mut(),
            c"fan".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            5.4f64
        } else {
            (clamp(
                fmin(
                    num(o, c"width".as_ptr().cast_mut()),
                    num(o, c"depth".as_ptr().cast_mut()),
                ) * 0.5f64,
                3.0f64,
                10.0f64,
            ) + 0.8f64)
        })
    };
}

unsafe fn curve_axis(a: V, b: V) -> V {
    return perp(if a.x < b.x || (a.x == b.x && a.y <= b.y) {
        sub(b, a)
    } else {
        sub(a, b)
    });
}

#[no_mangle]
pub unsafe extern "C" fn wire_points(a: V, b: V, bow: f64, q: *mut V) {
    let axis: V = mul(curve_axis(a, b), clamp(bow, -1i32 as f64, 1.0f64));
    {
        let mut i: i32 = 0;
        while i <= 24 {
            {
                let t: f64 = (i as f64) / 24.0f64;
                (*q.offset(i as isize)) = add(
                    add(a, mul(sub(b, a), t)),
                    mul(axis, 4.0f64 * t * (1.0f64 - t)),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn wire_curve(p: *mut Json, o: *mut Json, q: *mut V, trim: bool) -> i32 {
    let mut from: *mut Json = null_mut::<Json>();
    let mut to: *mut Json = null_mut::<Json>();
    if !endpoints(p, o, &raw mut from, &raw mut to) {
        return 0;
    }
    let bow: f64 = clamp(
        number(
            o,
            c"bow".as_ptr().cast_mut(),
            number(electrical(p), c"curvature".as_ptr().cast_mut(), 0.2f64),
        ),
        -1i32 as f64,
        1.0f64,
    );
    let a: V = device_anchor(from);
    let b: V = device_anchor(to);
    wire_points(a, b, bow, q);
    if trim {
        let ra: f64 = wire_radius(from);
        let rb: f64 = wire_radius(to);
        let mut i: i32 = 0;
        let mut j: i32 = 24;
        while (i < 24 && dist(*q.offset(i as isize), a) < ra) {
            i += 1;
        }
        while (j > 0 && dist(*q.offset(j as isize), b) < rb) {
            j -= 1;
        }
        if j > i {
            memmove(
                q as *mut c_void,
                q.offset(i as isize) as *mut c_void,
                ((((j - i) + 1) as usize) * size_of::<V>()),
            );
            return (j - i) + 1;
        }
    }
    return 25;
}

#[no_mangle]
pub unsafe extern "C" fn wire_length(p: *mut Json, o: *mut Json) -> f64 {
    let mut q: [V; 25] = [zeroed::<V>(); 25];
    let n: i32 = wire_curve(p, o, &raw mut q as *mut V, false);
    let mut len: f64 = 0.0f64;
    {
        let mut j: i32 = 1;
        while j < n {
            len += dist(
                *(&raw mut q as *mut V).offset(j as isize),
                *(&raw mut q as *mut V).offset((j - 1) as isize),
            );
            j += 1;
        }
    }
    return len;
}

#[no_mangle]
pub unsafe extern "C" fn wire_bend(p: *mut Json, o: *mut Json, q: V) -> bool {
    let mut from: *mut Json = null_mut::<Json>();
    let mut to: *mut Json = null_mut::<Json>();
    if !endpoints(p, o, &raw mut from, &raw mut to) {
        return false;
    }
    let a: V = device_anchor(from);
    let b: V = device_anchor(to);
    let axis: V = curve_axis(a, b);
    let d: f64 = dot(axis, axis);
    if d < 1e-06f64 {
        return false;
    }
    setnum(
        o,
        c"bow".as_ptr().cast_mut(),
        clamp(
            round((1000.0f64 * dot(sub(q, mul(add(a, b), 0.5f64)), axis)) / d) * 0.001f64,
            -1i32 as f64,
            1.0f64,
        ),
    );
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn reset_wiring() {
    app.wire = {
        let value = {
            let value = null_mut::<Json>();
            app.wire_press = value;
            value
        };
        app.wire_first = value;
        value
    };
    app.wire_chained = false;
}

#[no_mangle]
pub unsafe extern "C" fn wire_target(q: V) -> *mut Json {
    let p: *mut Json = plan();
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut target: *mut Json = null_mut::<Json>();
    let mut best: f64 = fmax(8.0f64, 12.0f64 / fmax(tool_zoom(), 0.05f64));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !here(o)
                    || !device_connectable(o)
                    || !object_visible(p, o, default_layer(o), false)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let d: f64 = fmin(dist(q, device_anchor(o)), dist(q, xy(o)));
                if d <= best {
                    best = d;
                    target = o;
                }
            }
            i += 1;
        }
    }
    return target;
}

unsafe fn live_device(o: *mut Json) -> bool {
    let objects: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(objects) {
            if at(objects, i) == o {
                return here(o);
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn next_wire(target: *mut Json, mut star: bool, keep: bool) {
    star = (star as i32) != 0 || (app.wire_star as i32) != 0;
    let first: *mut Json = if (live_device(app.wire_first) as i32) != 0 {
        app.wire_first
    } else {
        app.wire
    };
    let start: *mut Json = if (star as i32) != 0 { first } else { app.wire };
    if !live_device(start)
        || target.is_null()
        || start == target
        || (layer_locked(c"electrical-wiring".as_ptr().cast_mut()) as i32) != 0
    {
        return;
    }
    let wire: *mut Json = connect_wire(plan(), start, target);
    if wire.is_null() {
        if !star {
            app.wire = target;
        }
        return;
    }
    let a: *mut Json = string_value(id(first));
    let b: *mut Json = string_value(id(if (star as i32) != 0 { app.wire } else { target }));
    let link: *mut Json = string_value(id(wire));
    if keep {
        select_one(wire);
    }
    changed(true);
    reset_wiring();
    if (keep as i32) != 0
        && !find_id(get(plan(), c"wires".as_ptr().cast_mut()), str(link)).is_null()
    {
        app.wire_first = find_id(get(plan(), c"objects".as_ptr().cast_mut()), str(a));
        app.wire = find_id(get(plan(), c"objects".as_ptr().cast_mut()), str(b));
    }
    drop(a);
    drop(b);
    drop(link);
}

#[no_mangle]
pub unsafe extern "C" fn wire_click(q: V, star: bool) {
    let target: *mut Json = wire_target(q);
    if !live_device(app.wire) {
        reset_wiring();
    }
    if target.is_null() || (layer_locked(c"electrical-wiring".as_ptr().cast_mut()) as i32) != 0 {
        reset_wiring();
        browser_refresh(P_PROPERTIES, false);
        redraw();
        return;
    }
    let chain: bool = (app.wire != (null_mut::<c_void>() as *mut Json));
    if !chain {
        app.wire_first = {
            let value = target;
            app.wire = value;
            value
        };
        select_one(target);
    } else if target != app.wire {
        next_wire(target, star, true);
    }
    if live_device(target) {
        app.wire_press = target;
        app.wire_chained = chain;
    }
    browser_refresh(P_PROPERTIES, false);
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn wire_release(q: V, star: bool, grip: bool) {
    let press: *mut Json = app.wire_press;
    let chain: bool = app.wire_chained;
    app.wire_press = null_mut::<Json>();
    if (live_device(press) as i32) != 0
        && ((grip as i32) != 0 || dist(q, world(app.press_pixel)) * tool_zoom() >= 5.0f64)
    {
        let target: *mut Json = wire_target(q);
        if !target.is_null() && target != press {
            app.wire = press;
            if app.wire_first.is_null() {
                app.wire_first = press;
            }
            next_wire(target, star, !grip);
            if !chain {
                reset_wiring();
            }
        }
    }
    if grip {
        reset_wiring();
    }
    browser_refresh(P_PROPERTIES, false);
    redraw();
}

unsafe fn root(d: *mut Device, mut i: i32, loads: bool) -> i32 {
    if loads {
        while i != (*d.offset(i as isize)).load {
            (*d.offset(i as isize)).load = (*d.offset((*d.offset(i as isize)).load as isize)).load;
            i = (*d.offset(i as isize)).load;
        }
    } else {
        while i != (*d.offset(i as isize)).group {
            (*d.offset(i as isize)).group =
                (*d.offset((*d.offset(i as isize)).group as isize)).group;
            i = (*d.offset(i as isize)).group;
        }
    }
    return i;
}

/* Loads can daisy-chain, while a second switch starts a separate control path.
Maintain the group including switches as well for 3-way and 4-way labels. */

unsafe fn circuit(p: *mut Json, level: *mut i8) -> Circuit {
    let mut c: Circuit = zeroed::<Circuit>();
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    c.device = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<Device>()),
    ) as *mut Device);
    c.index = (resize(
        null_mut::<c_void>(),
        ((count(items) as usize) * size_of::<Lookup>()),
    ) as *mut Lookup);
    c.edge = (resize(
        null_mut::<c_void>(),
        ((count(wires) as usize) * size_of::<Connection>()),
    ) as *mut Connection);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let m: *mut Json = device_meta(o);
                let load: bool = (flag(m, c"load".as_ptr().cast_mut()) as i32) != 0
                    || (has_lights(o) as i32) != 0;
                let sw: bool = is(
                    m,
                    c"kind".as_ptr().cast_mut(),
                    c"switch".as_ptr().cast_mut(),
                );
                if (!load && !sw)
                    || (is(
                        o,
                        c"catalogId".as_ptr().cast_mut(),
                        c"el-added-light".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*c.device.offset(c.n as isize)) = Device {
                    object: o,
                    group: c.n,
                    load: c.n,
                    is_switch: sw,
                    source: load,
                };
                (*c.index.offset(c.n as isize)) = Lookup { id: id(o), i: c.n };
                c.n += 1;
            }
            i += 1;
        }
    }
    if c.n > 1 {
        qsort(
            c.index as *mut c_void,
            c.n as usize,
            size_of::<Lookup>(),
            index_order as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(wires) {
            {
                let w: *mut Json = at(wires, i);
                let a: i32 = device_index(&raw mut c, text(w, c"from".as_ptr().cast_mut()));
                let b: i32 = device_index(&raw mut c, text(w, c"to".as_ptr().cast_mut()));
                if a < 0 || b < 0 || a == b {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                (*c.edge.offset({
                    let place = &raw mut c.m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Connection { a: a, b: b };
                let d: *mut Device = c.device;
                let mut x: i32 = root(d, a, false);
                let mut y: i32 = root(d, b, false);
                (*d.offset(y as isize)).group = x;
                if !(*d.offset(a as isize)).is_switch && !(*d.offset(b as isize)).is_switch {
                    x = root(d, a, true);
                    y = root(d, b, true);
                    (*d.offset(y as isize)).load = x;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < c.n {
            {
                (*c.device.offset(i as isize)).load = root(c.device, i, true);
                (*c.device.offset(i as isize)).group = root(c.device, i, false);
            }
            i += 1;
        }
    }
    return c;
}

unsafe fn free_circuit(c: *mut Circuit) {
    free((*c).device as *mut c_void);
    free((*c).index as *mut c_void);
    free((*c).edge as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn switch_labels(p: *mut Json, level: *mut i8) -> *mut Json {
    let mut c: Circuit = circuit(p, level);
    let out: *mut Json = node(OBJECT);
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Pair {
        pub first: i32,
        pub last: i32,
        pub n: i32,
        pub d: f64,
    }
    let groups: *mut Pair = (calloc(c.n as usize, size_of::<Pair>()) as *mut Pair);
    if groups.is_null() {
        free_circuit(&raw mut c);
        return out;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < c.n {
            {
                let a: Device = *c.device.offset(i as isize);
                if !a.is_switch {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let g: *mut Pair = groups.offset(a.group as isize);
                (*g).n += 1;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < i {
                        {
                            let b: Device = *c.device.offset(j as isize);
                            if !b.is_switch || b.group != a.group {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let length0: f64 = dist(xy(a.object), xy(b.object));
                            if length0 > (*g).d + 1e-09f64 || (*g).first == (*g).last {
                                (*g).d = length0;
                                (*g).first = j;
                                (*g).last = i;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < c.n {
            {
                let a: Device = *c.device.offset(i as isize);
                if !a.is_switch {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let g: Pair = *groups.offset(a.group as isize);
                let o: *mut Json = a.object;
                let meta: *mut Json = device_meta(o);
                let mut ways: i32 = number(meta, c"ways".as_ptr().cast_mut(), 1.0f64) as i32;
                if g.n >= 2
                    && (option(
                        get(o, c"props".as_ptr().cast_mut()),
                        c"autoType".as_ptr().cast_mut(),
                        true,
                    ) as i32)
                        != 0
                {
                    ways = if i == g.first || i == g.last { 3 } else { 4 };
                }
                let mut str0: [i8; 16] = [0; 16];
                snprintf(
                    &raw mut str0 as *mut i8,
                    size_of::<[i8; 16]>(),
                    c"S%s%s".as_ptr().cast_mut(),
                    if ways == 3 {
                        c"3".as_ptr().cast_mut()
                    } else {
                        (if ways == 4 {
                            c"4".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    },
                    text(meta, c"mod".as_ptr().cast_mut()),
                );
                setstr(out, id(o), &raw mut str0 as *mut i8);
            }
            i += 1;
        }
    }
    free(groups as *mut c_void);
    free_circuit(&raw mut c);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn circuit_targets(
    p: *mut Json,
    o: *mut Json,
    targets: *mut *mut *mut Json,
) -> i32 {
    (*targets) = null_mut::<*mut Json>();
    if o.is_null() || count(get(p, c"wires".as_ptr().cast_mut())) == 0 {
        return 0;
    }
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(p, o), c"wires".as_ptr().cast_mut()) == 0
    {
        let mut a: *mut Json = null_mut::<Json>();
        let mut b: *mut Json = null_mut::<Json>();
        if !endpoints(p, o, &raw mut a, &raw mut b) {
            return 0;
        }
        (*targets) =
            (resize(null_mut::<c_void>(), 2usize * size_of::<*mut Json>()) as *mut *mut Json);
        (*(*targets).offset(0isize)) = a;
        (*(*targets).offset(1isize)) = b;
        return 2;
    }
    if !device_connectable(o) {
        return 0;
    }
    let mut c: Circuit = circuit(p, text(o, c"levelId".as_ptr().cast_mut()));
    let k: i32 = device_index(&raw mut c, id(o));
    let mut n: i32 = 0;
    if k >= 0 {
        let seen: *mut bool = (calloc(c.n as usize, size_of::<bool>()) as *mut bool);
        let sw: bool = (*c.device.offset(k as isize)).is_switch;
        if !seen.is_null() {
            {
                let mut j: i32 = 0;
                'cycle1: while j < c.m {
                    {
                        let e: Connection = *c.edge.offset(j as isize);
                        if ((*c.device.offset(e.a as isize)).is_switch as i32)
                            == ((*c.device.offset(e.b as isize)).is_switch as i32)
                        {
                            {
                                j += 1;
                                continue 'cycle1;
                            }
                        }
                        let s: i32 = if ((*c.device.offset(e.a as isize)).is_switch as i32) != 0 {
                            e.a
                        } else {
                            e.b
                        };
                        let load: i32 = if ((*c.device.offset(e.a as isize)).is_switch as i32) != 0
                        {
                            e.b
                        } else {
                            e.a
                        };
                        if (sw as i32) != 0 && s == k {
                            (*seen.offset((*c.device.offset(load as isize)).load as isize)) = true;
                        }
                        if !sw
                            && (*c.device.offset(load as isize)).load
                                == (*c.device.offset(k as isize)).load
                        {
                            (*seen.offset(s as isize)) = true;
                        }
                    }
                    j += 1;
                }
            }
            (*targets) = (resize(
                null_mut::<c_void>(),
                ((c.n as usize) * size_of::<*mut Json>()),
            ) as *mut *mut Json);
            {
                let mut j: i32 = 0;
                while j < c.n {
                    {
                        let d: Device = *c.device.offset(j as isize);
                        if (d.is_switch as i32) != (sw as i32)
                            && (*seen.offset((if (sw as i32) != 0 { d.load } else { j }) as isize)
                                as i32)
                                != 0
                        {
                            (*(*targets).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = d.object;
                        }
                    }
                    j += 1;
                }
            }
            free(seen as *mut c_void);
        }
    }
    free_circuit(&raw mut c);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn flip_switch(p: *mut Json, o: *mut Json) -> bool {
    if !is(
        device_meta(o),
        c"kind".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let mut list: *mut *mut Json = null_mut::<*mut Json>();
    let n: i32 = circuit_targets(p, o, &raw mut list);
    let mut enabled: bool = false;
    let mut any: bool = false;
    {
        let mut i: i32 = 0;
        while i < n {
            if has_lights(*list.offset(i as isize)) {
                any = true;
                {
                    let place = &raw mut enabled;
                    *place = (((*place as i32)
                        | (light_state(p, *list.offset(i as isize), null_mut::<f64>()) as i32))
                        != 0);
                    *place
                };
            }
            i += 1;
        }
    }
    if any {
        {
            let mut i: i32 = 0;
            while i < n {
                if has_lights(*list.offset(i as isize)) {
                    set_light_state(p, *list.offset(i as isize), !enabled as i32, -1i32 as f64);
                }
                i += 1;
            }
        }
    }
    free(list as *mut c_void);
    return any;
}

unsafe fn schedule_device_kind(o: *mut Json) -> i32 {
    let mut names: [*mut i8; 5] = [
        c"outlet".as_ptr().cast_mut(),
        c"jack".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
        c"light".as_ptr().cast_mut(),
        c"fan".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                o,
                c"kind".as_ptr().cast_mut(),
                *(&raw mut names as *mut *mut i8).offset(i as isize),
            ) {
                return i;
            }
            i += 1;
        }
    }
    return ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32);
}

unsafe extern "C" fn by_device(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Json = *(a as *mut *mut Json);
    let y: *mut Json = *(b as *mut *mut Json);
    let difference: i32 = schedule_device_kind(x) - schedule_device_kind(y);
    return if difference != 0 {
        difference
    } else {
        _stricmp(
            text(x, c"description".as_ptr().cast_mut()),
            text(y, c"description".as_ptr().cast_mut()),
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn electrical_schedule(p: *mut Json, level: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let labels: *mut Json = switch_labels(p, level);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                let m: *mut Json = device_meta(o);
                let it: *mut Json = definition(app.lib, o);
                if (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                    || !device_connectable(o)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut code: *mut i8 = text(labels, id(o));
                let sw: bool = (*code as i32) != 0;
                let wp: bool = is(
                    it,
                    c"id".as_ptr().cast_mut(),
                    c"el-switch-wp".as_ptr().cast_mut(),
                );
                if !sw {
                    code = if !m.is_null() {
                        text(m, c"code".as_ptr().cast_mut())
                    } else {
                        c"L".as_ptr().cast_mut()
                    };
                }
                let mut key: [i8; 256] = [0; 256];
                if sw {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"switch:%s%s".as_ptr().cast_mut(),
                        code,
                        if (wp as i32) != 0 {
                            c":wp".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                } else {
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"%s".as_ptr().cast_mut(),
                        id(it),
                    );
                }
                let mut row: *mut Json = find_id(rows, &raw mut key as *mut i8);
                if row.is_null() {
                    let mut desc: *mut i8 = if !m.is_null() {
                        text(m, c"description".as_ptr().cast_mut())
                    } else {
                        text(it, c"name".as_ptr().cast_mut())
                    };
                    let mut label: [i8; 512] = [0; 512];
                    let mut symbol: [i8; 128] = [0; 128];
                    let mut detail: [i8; 320] = [0; 320];
                    if sw {
                        let ways: *mut i8 = if (*code.offset(1isize) as i32) == 52 {
                            c"4-way switch".as_ptr().cast_mut()
                        } else {
                            (if (*code.offset(1isize) as i32) == 51 {
                                c"3-way switch".as_ptr().cast_mut()
                            } else {
                                c"Single-pole switch".as_ptr().cast_mut()
                            })
                        };
                        let extra: *mut i8 =
                            if (is(m, c"mod".as_ptr().cast_mut(), c"D".as_ptr().cast_mut()) as i32)
                                != 0
                            {
                                c", dimmer".as_ptr().cast_mut()
                            } else {
                                (if (is(m, c"mod".as_ptr().cast_mut(), c"T".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                                {
                                    c", timer".as_ptr().cast_mut()
                                } else {
                                    (if (wp as i32) != 0 {
                                        c", weatherproof".as_ptr().cast_mut()
                                    } else {
                                        c"".as_ptr().cast_mut()
                                    })
                                })
                            };
                        snprintf(
                            &raw mut detail as *mut i8,
                            size_of::<[i8; 320]>(),
                            c"%s%s".as_ptr().cast_mut(),
                            ways,
                            extra,
                        );
                        desc = &raw mut detail as *mut i8;
                    }
                    snprintf(
                        &raw mut symbol as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"%s%s".as_ptr().cast_mut(),
                        code,
                        if (wp as i32) != 0 {
                            c" WP".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s   %s".as_ptr().cast_mut(),
                        &raw mut symbol as *mut i8,
                        desc,
                    );
                    row = list_row(rows, &raw mut label as *mut i8, null_mut::<i8>());
                    setstr(row, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                    setstr(row, c"catalogId".as_ptr().cast_mut(), id(it));
                    setstr(
                        row,
                        c"symbol".as_ptr().cast_mut(),
                        &raw mut symbol as *mut i8,
                    );
                    setstr(row, c"description".as_ptr().cast_mut(), desc);
                    setstr(
                        row,
                        c"kind".as_ptr().cast_mut(),
                        if !m.is_null() {
                            text(m, c"kind".as_ptr().cast_mut())
                        } else {
                            c"light".as_ptr().cast_mut()
                        },
                    );
                }
                let by_level: *mut Json = ensure(row, c"levels".as_ptr().cast_mut(), OBJECT);
                let name: *mut i8 = text(o, c"levelId".as_ptr().cast_mut());
                setnum(by_level, name, num(by_level, name) + 1.0f64);
                setnum(
                    row,
                    c"total".as_ptr().cast_mut(),
                    num(row, c"total".as_ptr().cast_mut()) + 1.0f64,
                );
                setnum(
                    row,
                    c"lumens".as_ptr().cast_mut(),
                    num(row, c"lumens".as_ptr().cast_mut()) + fixture_lumens(o),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let by_level: *mut Json = get(r, c"levels".as_ptr().cast_mut());
                let mut hint: [i8; 640] = [0; 640];
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 640]>(),
                    c"Total %.0f".as_ptr().cast_mut(),
                    num(r, c"total".as_ptr().cast_mut()),
                );
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < count(levels) {
                        {
                            let l: *mut Json = at(levels, k);
                            if num(by_level, id(l)) <= 0.0f64 {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            let n: usize = strlen(&raw mut hint as *mut i8);
                            snprintf(
                                (&raw mut hint as *mut i8).offset(n as isize),
                                size_of::<[i8; 640]>() - n,
                                c"    %s %.0f".as_ptr().cast_mut(),
                                text(l, c"name".as_ptr().cast_mut()),
                                num(by_level, id(l)),
                            );
                        }
                        k += 1;
                    }
                }
                if num(r, c"lumens".as_ptr().cast_mut()) > 0.0f64 {
                    let n: usize = strlen(&raw mut hint as *mut i8);
                    snprintf(
                        (&raw mut hint as *mut i8).offset(n as isize),
                        size_of::<[i8; 640]>() - n,
                        c"    %.0f lm".as_ptr().cast_mut(),
                        num(r, c"lumens".as_ptr().cast_mut()),
                    );
                }
                setstr(r, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
            }
            i += 1;
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            by_device as *mut c_void,
        );
    }
    drop(labels);
    return rows;
}

unsafe fn unlocked_connection(p: *mut Json, wire: *mut Json) -> bool {
    return count(get(p, c"layerLocks".as_ptr().cast_mut())) == 0
        || !layer_locked(object_layer(
            p,
            wire,
            c"electrical-wiring".as_ptr().cast_mut(),
        ));
}

unsafe fn connection_matches(wire: *mut Json, o: *mut Json, level: *mut i8) -> bool {
    return (if !o.is_null() {
        (((is(wire, c"from".as_ptr().cast_mut(), id(o)) as i32) != 0
            || (is(wire, c"to".as_ptr().cast_mut(), id(o)) as i32) != 0) as i32)
    } else {
        (is(wire, c"levelId".as_ptr().cast_mut(), level) as i32)
    }) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn wiring_available() -> bool {
    let p: *mut Json = plan();
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let level: *mut i8 = level_id();
    {
        let mut i: i32 = 0;
        while i < count(wires) {
            {
                let w: *mut Json = at(wires, i);
                if ((connection_matches(w, null_mut::<Json>(), level) as i32) != 0
                    && (unlocked_connection(p, w) as i32) != 0)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn remove_connections(p: *mut Json, o: *mut Json, level: *mut i8) -> i32 {
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let total: i32 = count(wires);
    let mut removed: i32 = 0;
    if total == 0 {
        return 0;
    }
    let keep: *mut bool =
        (resize(null_mut::<c_void>(), ((total as usize) * size_of::<bool>())) as *mut bool);
    {
        let mut i: i32 = 0;
        while i < count(wires) {
            {
                let w: *mut Json = at(wires, i);
                (*keep.offset(i as isize)) =
                    !connection_matches(w, o, level) || !unlocked_connection(p, w);
                if !(*keep.offset(i as isize)) {
                    removed += 1;
                }
            }
            i += 1;
        }
    }
    if removed != 0 {
        compact_connections(p, wires, keep, true);
    }
    free(keep as *mut c_void);
    return removed;
}

unsafe fn convert_outlet(p: *mut Json, o: *mut Json, gfci: bool) -> bool {
    if !convertible_outlet(o, gfci) {
        return false;
    }
    let slot: *mut i8 = if (gfci as i32) != 0 {
        c"outletGfci".as_ptr().cast_mut()
    } else {
        c"outlet110".as_ptr().cast_mut()
    };
    let it: *mut Json = electrical_slot(p, slot);
    if it.is_null() || (is(o, c"catalogId".as_ptr().cast_mut(), id(it)) as i32) != 0 {
        return false;
    }
    let ref_: V = back(o);
    let center: f64 =
        num(o, c"elevation".as_ptr().cast_mut()) + num(o, c"height".as_ptr().cast_mut()) * 0.5f64;
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(it));
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        num(it, c"width".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(it, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(it, c"height".as_ptr().cast_mut()),
    );
    setxy(
        o,
        add(
            ref_,
            mul(front(o), num(o, c"depth".as_ptr().cast_mut()) * 0.5f64),
        ),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        fmax(
            0.0f64,
            center - num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
    let auto_type: *mut Json = copy(property(o, c"props.autoType".as_ptr().cast_mut()));
    unset(o, c"props".as_ptr().cast_mut());
    if !get(it, c"defaultProps".as_ptr().cast_mut()).is_null() {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(it, c"defaultProps".as_ptr().cast_mut())),
        );
    }
    device_defaults(p, o, slot);
    if !auto_type.is_null() {
        put(
            ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
            c"autoType".as_ptr().cast_mut(),
            auto_type,
        );
    }
    return true;
}

unsafe fn device_name(o: *mut Json, labels: *mut Json, out: *mut i8, cap: i32) -> *mut i8 {
    if (*text(o, c"label".as_ptr().cast_mut())) != 0 {
        return text(o, c"label".as_ptr().cast_mut());
    }
    if (*text(labels, id(o))) != 0 {
        snprintf(
            out,
            cap as usize,
            c"Switch (%s)".as_ptr().cast_mut(),
            text(labels, id(o)),
        );
        return out;
    }
    return text(definition(app.lib, o), c"name".as_ptr().cast_mut());
}

unsafe fn describe_circuit(
    o: *mut Json,
    targets: *mut i8,
    size0: usize,
    connections: *mut i8,
    type_: *mut i8,
) {
    let p: *mut Json = plan();
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let labels: *mut Json = switch_labels(p, text(o, c"levelId".as_ptr().cast_mut()));
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(wires) {
            {
                let w: *mut Json = at(wires, i);
                if (is(w, c"from".as_ptr().cast_mut(), id(o)) as i32) != 0
                    || (is(w, c"to".as_ptr().cast_mut(), id(o)) as i32) != 0
                {
                    n += 1;
                }
            }
            i += 1;
        }
    }
    snprintf(connections, 32usize, c"%d".as_ptr().cast_mut(), n);
    let code: *mut i8 = text(labels, id(o));
    snprintf(
        type_,
        96usize,
        c"%s (%s)".as_ptr().cast_mut(),
        code,
        if (*code.offset(0isize) as i32) != 0 && (*code.offset(1isize) as i32) == 51 {
            c"3-way".as_ptr().cast_mut()
        } else {
            (if (*code.offset(0isize) as i32) != 0 && (*code.offset(1isize) as i32) == 52 {
                c"4-way".as_ptr().cast_mut()
            } else {
                c"Single-pole".as_ptr().cast_mut()
            })
        },
    );
    let mut list: *mut *mut Json = null_mut::<*mut Json>();
    n = circuit_targets(p, o, &raw mut list);
    snprintf(
        targets,
        size0,
        if n != 0 {
            c"%d: ".as_ptr().cast_mut()
        } else {
            c"None".as_ptr().cast_mut()
        },
        n,
    );
    {
        let mut i: i32 = 0;
        while i < n && i < 6 {
            {
                let mut name: [i8; 64] = [0; 64];
                let used: usize = strlen(targets);
                snprintf(
                    targets.offset(used as isize),
                    size0 - used,
                    c"%s%s".as_ptr().cast_mut(),
                    if i != 0 {
                        c", ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    device_name(
                        *list.offset(i as isize),
                        labels,
                        &raw mut name as *mut i8,
                        ((size_of::<[i8; 64]>() / size_of::<i8>()) as i32),
                    ),
                );
            }
            i += 1;
        }
    }
    if n > 6 {
        let used: usize = strlen(targets);
        snprintf(
            targets.offset(used as isize),
            size0 - used,
            c" and %d more".as_ptr().cast_mut(),
            n - 6,
        );
    }
    free(list as *mut c_void);
    drop(labels);
}

#[no_mangle]
pub unsafe extern "C" fn electrical_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let p: *mut Json = plan();
    let m: *mut Json = device_meta(o);
    let it: *mut Json = definition(app.lib, o);
    if !get(o, c"from".as_ptr().cast_mut()).is_null()
        && !get(o, c"to".as_ptr().cast_mut()).is_null()
        && strcmp(entity_group(p, o), c"wires".as_ptr().cast_mut()) == 0
    {
        let draft: *mut Json = copy(o);
        let mut a: *mut Json = null_mut::<Json>();
        let mut b: *mut Json = null_mut::<Json>();
        let labels: *mut Json = switch_labels(p, text(o, c"levelId".as_ptr().cast_mut()));
        endpoints(p, o, &raw mut a, &raw mut b);
        let mut from: [i8; 64] = [0; 64];
        let mut to: [i8; 64] = [0; 64];
        let mut length0: [i8; 64] = [0; 64];
        plan_length(&raw mut length0 as *mut i8, wire_length(p, o), p);
        let mut f: [Setting; 7] = [
            Setting {
                page: wide_ptr!("Connection"),
                path: c"_from".as_ptr().cast_mut(),
                label: wide_ptr!("From"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: device_name(
                    a,
                    labels,
                    &raw mut from as *mut i8,
                    ((size_of::<[i8; 64]>() / size_of::<i8>()) as i32),
                ),
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"_to".as_ptr().cast_mut(),
                label: wide_ptr!("To"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: device_name(
                    b,
                    labels,
                    &raw mut to as *mut i8,
                    ((size_of::<[i8; 64]>() / size_of::<i8>()) as i32),
                ),
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"_length".as_ptr().cast_mut(),
                label: wide_ptr!("Length in plan"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut length0 as *mut i8,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"label".as_ptr().cast_mut(),
                label: wide_ptr!("Label"),
                type_: LABEL,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"_shown".as_ptr().cast_mut(),
                label: wide_ptr!("Label display"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: if (option(electrical(p), c"showLabels".as_ptr().cast_mut(), true) as i32)
                    != 0
                {
                    c"At the midpoint".as_ptr().cast_mut()
                } else {
                    c"Hidden in Electrical Defaults".as_ptr().cast_mut()
                },
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"bow".as_ptr().cast_mut(),
                label: wide_ptr!("Curvature (-1 to 1)"),
                type_: REAL_VALUE,
                initial: number(electrical(p), c"curvature".as_ptr().cast_mut(), 0.2f64),
                min: -1i32 as f64,
                max: 1.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"reset".as_ptr().cast_mut(),
                label: wide_ptr!("Use default curvature"),
                type_: CHECK_BOX,
                ..zeroed()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Electrical Connection"),
            target: draft,
            fields: &raw mut f as *mut Setting,
            count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
            ..zeroed()
        };
        if inspect_settings(&raw mut ui) {
            let reset: bool = flag(draft, c"reset".as_ptr().cast_mut());
            unset(draft, c"reset".as_ptr().cast_mut());
            merge_fields(o, draft);
            if reset {
                unset(o, c"bow".as_ptr().cast_mut());
            }
            changed(true);
        }
        drop(labels);
        drop(draft);
        return true;
    }
    if m.is_null() {
        return false;
    }
    let draft: *mut Json = copy(o);
    let center: f64 =
        num(o, c"elevation".as_ptr().cast_mut()) + num(o, c"height".as_ptr().cast_mut()) * 0.5f64;
    setnum(draft, c"center".as_ptr().cast_mut(), center);
    let sw: bool = is(
        m,
        c"kind".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
    );
    let light: bool = has_lights(o);
    let mut targets: [i8; 512] = [0; 512];
    let mut connections: [i8; 32] = [0; 32];
    let mut type_: [i8; 96] = [0; 96];
    describe_circuit(
        o,
        &raw mut targets as *mut i8,
        size_of::<[i8; 512]>(),
        &raw mut connections as *mut i8,
        &raw mut type_ as *mut i8,
    );
    let mut f: [Setting; 32] = {
        let mut values = [zeroed::<Setting>(); 32];
        values[0] = Setting {
            page: wide_ptr!("Device"),
            path: c"_device".as_ptr().cast_mut(),
            label: wide_ptr!("Device"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(m, c"description".as_ptr().cast_mut()),
            ..zeroed()
        };
        values[1] = Setting {
            page: wide_ptr!("Device"),
            path: c"_mount".as_ptr().cast_mut(),
            label: wide_ptr!("Mounted on"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (is(m, c"mount".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()) as i32)
                != 0
            {
                c"Wall".as_ptr().cast_mut()
            } else {
                (if (is(
                    m,
                    c"mount".as_ptr().cast_mut(),
                    c"ceiling".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"Ceiling".as_ptr().cast_mut()
                } else {
                    c"Floor".as_ptr().cast_mut()
                })
            },
            ..zeroed()
        };
        values[2] = Setting {
            page: wide_ptr!("Device"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..zeroed()
        };
        values[3] = Setting {
            page: wide_ptr!("Device"),
            path: c"center".as_ptr().cast_mut(),
            label: wide_ptr!("Height to center"),
            type_: DISTANCE,
            initial: center,
            min: -1200i32 as f64,
            max: 2400.0f64,
            ..zeroed()
        };
        values[4] = Setting {
            page: wide_ptr!("Device"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..zeroed()
        };
        values[5] = Setting {
            page: wide_ptr!("Device"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: num(it, c"width".as_ptr().cast_mut()),
            min: 0.01f64,
            max: 600.0f64,
            ..zeroed()
        };
        values[6] = Setting {
            page: wide_ptr!("Device"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: POSITIVE,
            initial: num(it, c"depth".as_ptr().cast_mut()),
            min: 0.01f64,
            max: 600.0f64,
            ..zeroed()
        };
        values[7] = Setting {
            page: wide_ptr!("Device"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: num(it, c"height".as_ptr().cast_mut()),
            min: 0.01f64,
            max: 600.0f64,
            ..zeroed()
        };
        values
    };
    let mut n: i32 = 8;
    if sw {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"_type".as_ptr().cast_mut(),
            label: wide_ptr!("Switch type"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut type_ as *mut i8,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"_loads".as_ptr().cast_mut(),
            label: wide_ptr!("Controls"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut targets as *mut i8,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"props.autoType".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic switch type"),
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
            page: wide_ptr!("Connection"),
            path: c"toggle".as_ptr().cast_mut(),
            label: wide_ptr!("Toggle connected lights"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    if device_connectable(o) {
        if !sw && ((flag(m, c"load".as_ptr().cast_mut()) as i32) != 0 || (light as i32) != 0) {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Connection"),
                path: c"_switches".as_ptr().cast_mut(),
                label: wide_ptr!("Switched by"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut targets as *mut i8,
                ..zeroed()
            };
        }
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"_links".as_ptr().cast_mut(),
            label: wide_ptr!("Connections"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut connections as *mut i8,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"wire".as_ptr().cast_mut(),
            label: wide_ptr!("Start wiring from device"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"remove".as_ptr().cast_mut(),
            label: if count(get(p, c"layerLocks".as_ptr().cast_mut())) != 0 {
                wide_ptr!("Remove unlocked connections")
            } else {
                wide_ptr!("Remove connections")
            },
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connection"),
            path: c"saveDefault".as_ptr().cast_mut(),
            label: wide_ptr!("Set as default"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Electrical Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..zeroed()
    };
    let mut panel: LightPanel = zeroed::<LightPanel>();
    if light {
        append_light_fields(&raw mut ui, &raw mut f as *mut Setting, &raw mut panel, o);
    }
    if inspect_settings(&raw mut ui) {
        setnum(
            o,
            c"elevation".as_ptr().cast_mut(),
            num(draft, c"center".as_ptr().cast_mut())
                - num(draft, c"height".as_ptr().cast_mut()) * 0.5f64,
        );
        let mut fields: [*mut i8; 6] = [
            c"label".as_ptr().cast_mut(),
            c"width".as_ptr().cast_mut(),
            c"height".as_ptr().cast_mut(),
            c"depth".as_ptr().cast_mut(),
            c"rotation".as_ptr().cast_mut(),
            c"props".as_ptr().cast_mut(),
        ];
        {
            let mut j: i32 = 0;
            while (j < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                if !get(draft, *(&raw mut fields as *mut *mut i8).offset(j as isize)).is_null() {
                    put(
                        o,
                        *(&raw mut fields as *mut *mut i8).offset(j as isize),
                        copy(get(
                            draft,
                            *(&raw mut fields as *mut *mut i8).offset(j as isize),
                        )),
                    );
                }
                j += 1;
            }
        }
        if flag(draft, c"toggle".as_ptr().cast_mut()) {
            flip_switch(p, o);
        }
        if flag(draft, c"remove".as_ptr().cast_mut()) {
            remove_connections(p, o, null_mut::<i8>());
        }
        if light {
            apply_light_fields(o, draft);
        }
        if flag(draft, c"saveDefault".as_ptr().cast_mut()) {
            electrical_set_default(p, o, exterior_device(o));
        }
        changed(true);
        if (flag(draft, c"wire".as_ptr().cast_mut()) as i32) != 0
            && !visiting_specs()
            && !layer_locked(c"electrical-wiring".as_ptr().cast_mut())
        {
            let start: *mut Json = find_id(get(plan(), c"objects".as_ptr().cast_mut()), id(draft));
            if !start.is_null() && (live_device(start) as i32) != 0 {
                set_tool(WIRE);
                app.wire_first = {
                    let value = start;
                    app.wire = value;
                    value
                };
                select_one(start);
            }
        }
    }
    drop(draft);
    return true;
}

unsafe fn device_tool(cmd: i32) -> bool {
    return cmd >= EL_OUTLET && cmd <= EL_ADD_LIGHT;
}

unsafe fn device_for_tool(cmd: i32) -> *mut Json {
    let mut keys: [*mut i8; 6] = [
        c"outlet110".as_ptr().cast_mut(),
        c"outletGfci".as_ptr().cast_mut(),
        c"outlet220".as_ptr().cast_mut(),
        c"switch".as_ptr().cast_mut(),
        c"lightCeiling".as_ptr().cast_mut(),
        null_mut::<i8>(),
    ];
    let key: *mut i8 = *(&raw mut keys as *mut *mut i8).offset((cmd - EL_OUTLET) as isize);
    return if !key.is_null() {
        electrical_slot(plan(), key)
    } else {
        get(devices(), c"el-added-light".as_ptr().cast_mut())
    };
}

#[no_mangle]
pub unsafe extern "C" fn sync_device_placement() {
    if app.tool == PLACE && (device_tool(app.variant) as i32) != 0 {
        choose_placement_item(device_for_tool(app.variant));
    }
}

#[no_mangle]
pub unsafe extern "C" fn electrical_place(pos: V) -> bool {
    if !device_tool(app.variant) && get(app.item, c"electrical".as_ptr().cast_mut()).is_null() {
        return false;
    }
    if layer_locked(text(app.item, c"layer".as_ptr().cast_mut())) {
        status();
        return true;
    }
    let o: *mut Json = device_at(
        plan(),
        floor_data(),
        &raw mut app.faces,
        pos,
        app.variant,
        app.item,
        false,
    );
    if o.is_null() {
        notice(wide_ptr!("Choose an open wall face or a cabinet side."));
    } else {
        select_one(o);
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn electrical_click(q: V) -> bool {
    if app.variant != EL_AUTO_OUTLET {
        return false;
    }
    if layer_locked(c"electrical".as_ptr().cast_mut()) {
        status();
        return true;
    }
    let index: i32 = room_at(&raw mut app.faces, q);
    if index < 0 {
        notice(wide_ptr!(
            "Click inside a room. Use the Outlet tool to place outlets outside."
        ));
        return true;
    }
    if auto_devices(
        plan(),
        floor_data(),
        &raw mut app.faces,
        index,
        false,
        false,
    ) > 0
    {
        changed(true);
    } else {
        notice(wide_ptr!("No additional outlets fit here."));
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn electrical_command(cmd: i32) -> bool {
    let p: *mut Json = plan();
    if device_tool(cmd) {
        app.item = device_for_tool(cmd);
        start_variant(PLACE, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == EL_AUTO_OUTLET {
        if app.view != PLAN_VIEW {
            show_view(PLAN_VIEW);
        }
        start_variant(SELECT_TOOL, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == EL_AUTO_LIGHT || cmd == EL_FLOOR_OUTLETS {
        if layer_locked(c"electrical".as_ptr().cast_mut()) {
            return true;
        }
        let mut room: i32 = -1i32;
        {
            let mut j: i32 = 0;
            'cycle1: while j < app.faces.n {
                if room_selected(j) {
                    room = -2i32;
                    break 'cycle1;
                }
                j += 1;
            }
        }
        let n: i32 = auto_devices(
            p,
            floor_data(),
            &raw mut app.faces,
            room,
            cmd == EL_AUTO_LIGHT,
            cmd == EL_FLOOR_OUTLETS && room == (-1i32),
        );
        if n != 0 {
            changed(true);
        } else {
            notice(if cmd == EL_AUTO_LIGHT {
                wide_ptr!("No rooms need more lights.")
            } else {
                wide_ptr!("No additional outlets fit on this floor.")
            });
        }
        return true;
    }
    if cmd == EL_DELETE {
        let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
        let mut available: i32 = 0;
        let mut locked: i32 = 0;
        let floor: *mut i8 = level_id();
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(wires) {
                {
                    let w: *mut Json = at(wires, i);
                    if !connection_matches(w, null_mut::<Json>(), floor) {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    if unlocked_connection(p, w) {
                        available += 1;
                    } else {
                        locked += 1;
                    }
                }
                i += 1;
            }
        }
        if available == 0 {
            return true;
        }
        let mut name: [u16; 256] = [0; 256];
        let mut message: [u16; 512] = [0; 512];
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            text(floor_data(), c"name".as_ptr().cast_mut()),
        );
        swprintf(
            &raw mut message as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Delete %d electrical connection%ls on %ls?%ls"),
            available,
            if available == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
            if (*(&raw mut name as *mut u16) as i32) != 0 {
                (&raw mut name as *mut u16)
            } else {
                wide_ptr!("this floor")
            },
            if locked != 0 {
                wide_ptr!(" Connections on locked layers will be kept.")
            } else {
                wide_ptr!("")
            },
        );
        if native_prompt(
            app.main,
            &raw mut message as *mut u16,
            wide_ptr!("Delete Wiring"),
            ((4 | 256) | 32) as u32,
        ) == 6
        {
            reset_wiring();
            if remove_connections(p, null_mut::<Json>(), floor) != 0 {
                changed(true);
            }
        }
        return true;
    }
    if cmd == EL_SCHEDULE {
        return open_schedule_key(c"electrical-schedule".as_ptr().cast_mut());
    }
    if cmd == EL_RESET_BOW || cmd == EL_TO_GFCI || cmd == EL_TO_110 || cmd == EL_SET_DEFAULT {
        let mut ok: bool = false;
        {
            let mut i: i32 = 0;
            'cycle3: while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if item_locked(o) {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    if cmd == EL_RESET_BOW {
                        if !get(o, c"bow".as_ptr().cast_mut()).is_null()
                            && strcmp(entity_group(p, o), c"wires".as_ptr().cast_mut()) == 0
                        {
                            unset(o, c"bow".as_ptr().cast_mut());
                            ok = true;
                        }
                    } else if cmd == EL_SET_DEFAULT {
                        if selection_count() == 1 {
                            ok = electrical_set_default(p, o, exterior_device(o));
                        }
                    } else {
                        {
                            let place = &raw mut ok;
                            *place = ((*place as i32)
                                | (convert_outlet(p, o, cmd == EL_TO_GFCI) as i32))
                                != 0;
                            *place
                        };
                    }
                }
                i += 1;
            }
        }
        if ok {
            changed(true);
        } else {
            notice(wide_ptr!("Select a matching device or connection first."));
        }
        return true;
    }
    return false;
}
