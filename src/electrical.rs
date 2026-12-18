use crate::*;
unsafe fn electrical(p: *mut Json) -> *mut Json {
    return get(settings(p), c"electrical".as_ptr().cast_mut());
}

unsafe fn devices() -> *mut Json {
    return get(scene_library().data, c"items".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn device_meta(o: *mut Json) -> *mut Json {
    return get(
        definition(scene_library(), o),
        c"electrical".as_ptr().cast_mut(),
    );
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
                    scene_library().data,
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
                    let name: *mut i8 = names[j as usize];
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
    let it: *mut Json = definition(scene_library(), o);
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
        definition(scene_library(), o),
        get(o, c"props".as_ptr().cast_mut()),
    );
}

unsafe fn exterior_device(o: *mut Json) -> bool {
    let index: i32 = room_at(app().faces.as_ptr(), device_anchor(o));
    if index < 0 {
        return true;
    }
    let kind: *mut i8 = room_kind(
        scene_library(),
        plan(),
        (*app().faces.get().room.offset(index as isize)).tag,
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

fn front(o: PlanRef<'_>) -> V {
    return rotate(v(0.0f64, 1.0f64), o.num(c"rotation"));
}

unsafe fn back(o: *mut Json) -> V {
    return sub(
        xy(o),
        mul(
            front(PlanRef::from_raw(o)),
            num(o, c"depth".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn device_anchor(o: *mut Json) -> V {
    return if (is(
        definition(scene_library(), o),
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        add(back(o), mul(front(PlanRef::from_raw(o)), 5.8f64))
    } else {
        xy(o)
    };
}

fn wall_device_host(w: PlanRef<'_>) -> bool {
    return !w.is_null()
        && length(w.direction()) >= 1.0f64
        && !w.is(c"kind", c"divider")
        && !w.is(c"kind", c"slab-footing")
        && !w.is(c"kind", c"railing")
        && !w.is(c"kind", c"deck-railing");
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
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
        cross(u, front(PlanRef::from_raw(o)))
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
        || cross(u, front(PlanRef::from_raw(o))) * side < 0.9f64
        || x < (-0.5f64)
        || x > length(vec(w)) + 0.5f64
    {
        return Socket::default();
    }
    return Socket {
        wall: w,
        side: side,
        x: x,
        distance: gap,
    };
}

unsafe fn find_face(p: *mut Json, o: *mut Json, tolerance: f64) -> Socket {
    let mut best: Socket = Socket::default();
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
                ) || !wall_device_host(PlanRef::from_raw(w))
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
    if (attached as i32) != 0 && (wall_device_host(PlanRef::from_raw(w)) as i32) != 0 {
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
    } else if (attached as i32) != 0 && (wall_device_host(PlanRef::from_raw(w)) as i32) != 0 {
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
        if app().wire.get() == o || app().wire_press.get() == o || app().wire_first.get() == o {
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
    let d: *mut Json = property(
        scene_library().data,
        c"electrical.defaults".as_ptr().cast_mut(),
    );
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
                let key: *mut i8 = ranges[i as usize].key;
                setnum(
                    cfg,
                    key,
                    clamp(
                        number(cfg, key, num(d, key)),
                        ranges[i as usize].lo,
                        ranges[i as usize].hi,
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
    let color = PlanRef::from_raw(cfg).text(c"lineColor").to_bytes();
    if !matches!(color,[b'#',digits @ ..] if (3..=8).contains(&digits.len()) && digits.iter().all(u8::is_ascii_hexdigit))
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
            at(
                get(scene_library().data, c"templates".as_ptr().cast_mut()),
                0,
            ),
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

use std::ffi::CStr;

struct DeviceIndex<'a>(Vec<(&'a CStr, usize)>);

impl<'a> DeviceIndex<'a> {
    fn new(ids: impl Iterator<Item = &'a CStr>, skip_empty: bool) -> Self {
        let mut index: Vec<_> = ids
            .enumerate()
            .filter_map(|(i, key)| (!skip_empty || !key.is_empty()).then_some((key, i)))
            .collect();
        crt_sort(&mut index, |a, b| a.0.cmp(b.0));
        Self(index)
    }

    fn find(&self, key: &CStr) -> Option<usize> {
        // The original search picks the lower midpoint on even-length ranges.
        let mut entries = &self.0[..];
        while !entries.is_empty() {
            let mid = (entries.len() - 1) / 2;
            match key.cmp(entries[mid].0) {
                std::cmp::Ordering::Equal => return Some(entries[mid].1),
                std::cmp::Ordering::Less => entries = &entries[..mid],
                std::cmp::Ordering::Greater => entries = &entries[mid + 1..],
            }
        }
        None
    }

    fn endpoints(&self, wire: PlanRef<'_>) -> Option<(usize, usize)> {
        let a = self.find(wire.text(c"from"))?;
        let b = self.find(wire.text(c"to"))?;
        (a != b).then_some((a, b))
    }
}

#[no_mangle]
pub unsafe extern "C" fn clip_devices(clip: *mut Json, p: *mut Json, cutting: bool) {
    let items: *mut Json = get(clip, c"objects".as_ptr().cast_mut());
    if count(items) == 0 {
        return;
    }
    let index = DeviceIndex::new(PlanRef::from_raw(items).children().map(PlanRef::id), true);
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    let out: *mut Json = get(clip, c"wires".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(wires) {
            {
                let wire: *mut Json = at(wires, i);
                let a: bool = index.find(PlanRef::from_raw(wire).text(c"from")).is_some();
                let b: bool = index.find(PlanRef::from_raw(wire).text(c"to")).is_some();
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
                                            || index.find(CStr::from_ptr((*state).key)).is_none()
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

unsafe fn compact_connections(p: *mut Json, wires: *mut Json, keep: &[bool], removed: bool) {
    if keep.is_empty() || keep.len() != count(wires) as usize {
        return;
    }
    let clear = removed || count(get(p, c"objectLayers".as_ptr().cast_mut())) != 0;
    for (i, &retain) in keep.iter().enumerate() {
        if retain {
            continue;
        }
        let wire = at(wires, i as i32);
        if clear && !PlanRef::from_raw(wire).id().is_empty() {
            if removed {
                clear_entity_bindings(p, wire);
            } else {
                clear_layer(p, wire);
            }
        }
    }
    for (i, &retain) in keep.iter().enumerate() {
        if !retain && p == plan() {
            let wire = at(wires, i as i32);
            if selected(wire) {
                toggle_selection(wire);
            }
        }
    }
    PlanEdit::from_raw(wires).retain_slots(keep);
}

fn unique_wires(
    wires: PlanRef<'_>,
    items: PlanRef<'_>,
    index: &DeviceIndex<'_>,
) -> Vec<(usize, usize, usize)> {
    let mut pairs: Vec<_> = wires
        .children()
        .enumerate()
        .filter_map(|(i, w)| {
            let (a, b) = index.endpoints(w)?;
            items
                .at(a as i32)
                .is(c"levelId", items.at(b as i32).text(c"levelId"))
                .then_some((a.min(b), a.max(b), i))
        })
        .collect();
    pairs.sort_unstable();
    pairs.dedup_by_key(|pair| (pair.0, pair.1));
    pairs
}

unsafe fn clean_connections(p: *mut Json, index: &DeviceIndex<'_>) {
    let wires = get(p, c"wires".as_ptr().cast_mut());
    let items = PlanRef::from_raw(p).field(c"objects");
    let mut keep = vec![false; count(wires) as usize];
    for (a, _, i) in unique_wires(PlanRef::from_raw(wires), items, index) {
        keep[i] = true;
        let wire = at(wires, i as i32);
        if PlanRef::from_raw(wire).id().is_empty() {
            assign_entity_id(wire, c"wires".as_ptr().cast_mut());
        }
        let mut edit = PlanEdit::from_raw(wire);
        let level = items.at(a as i32).text(c"levelId");
        if !edit.view().is(c"levelId", level) {
            edit.set_text(c"levelId", level);
        }
        if !edit.view().field(c"bow").is_null() {
            edit.set_number(c"bow", clamp(edit.view().num(c"bow"), -1., 1.));
        }
    }
    compact_connections(p, wires, &keep, false);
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
    if !get(scene_library().data, c"electrical".as_ptr().cast_mut()).is_null() {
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
    let index = DeviceIndex::new(PlanRef::from_raw(items).children().map(PlanRef::id), true);
    clean_connections(p, &index);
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
                                            || index.find(CStr::from_ptr(key)).is_none()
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
    let it: *mut Json = definition(scene_library(), o);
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

fn curve_axis(a: V, b: V) -> V {
    return perp(if a.x < b.x || (a.x == b.x && a.y <= b.y) {
        sub(b, a)
    } else {
        sub(a, b)
    });
}

fn wire_path(a: V, b: V, bow: f64) -> [V; 25] {
    let axis = mul(curve_axis(a, b), clamp(bow, -1.0, 1.0));
    let delta = sub(b, a);
    std::array::from_fn(|i| {
        let t = i as f64 / 24.0;
        add(add(a, mul(delta, t)), mul(axis, 4.0 * t * (1.0 - t)))
    })
}

fn trim_path(q: &mut [V; 25], a: V, b: V, ra: f64, rb: f64) -> usize {
    let mut first = 0;
    let mut last = q.len() - 1;
    while first < q.len() - 1 && dist(q[first], a) < ra {
        first += 1;
    }
    while last > 0 && dist(q[last], b) < rb {
        last -= 1;
    }
    if first >= last {
        return q.len();
    }
    q.copy_within(first..=last, 0);
    last - first + 1
}

#[no_mangle]
pub unsafe extern "C" fn wire_points(a: V, b: V, bow: f64, q: *mut V) {
    // SAFETY: the caller provides space for all 25 samples.
    q.cast::<[V; 25]>().write(wire_path(a, b, bow));
}

unsafe fn sample_wire(p: *mut Json, o: *mut Json, trim: bool) -> Option<([V; 25], usize)> {
    let (mut from, mut to) = (null_mut(), null_mut());
    if !endpoints(p, o, &raw mut from, &raw mut to) {
        return None;
    }
    let default = PlanRef::from_raw(p)
        .settings()
        .field(c"electrical")
        .number(c"curvature", 0.2);
    let bow = PlanRef::from_raw(o).number(c"bow", default);
    let a = device_anchor(from);
    let b = device_anchor(to);
    let mut points = wire_path(a, b, bow);
    let n = if trim {
        trim_path(&mut points, a, b, wire_radius(from), wire_radius(to))
    } else {
        points.len()
    };
    Some((points, n))
}

#[no_mangle]
pub unsafe extern "C" fn wire_curve(p: *mut Json, o: *mut Json, q: *mut V, trim: bool) -> i32 {
    let Some((points, n)) = sample_wire(p, o, trim) else {
        return 0;
    };
    // SAFETY: as for wire_points, the output holds all 25 samples.
    q.cast::<[V; 25]>().write(points);
    n as i32
}

#[no_mangle]
pub unsafe extern "C" fn wire_length(p: *mut Json, o: *mut Json) -> f64 {
    let Some((points, _)) = sample_wire(p, o, false) else {
        return 0.0;
    };
    points
        .windows(2)
        .fold(0.0, |length, pair| length + dist(pair[1], pair[0]))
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
    app().wire.set({
        let value = {
            let value = null_mut::<Json>();
            app().wire_press.set(value);
            value
        };
        app().wire_first.set(value);
        value
    });
    app().wire_chained.set(false);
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
    star = (star as i32) != 0 || (app().wire_star.get() as i32) != 0;
    let first: *mut Json = if (live_device(app().wire_first.get()) as i32) != 0 {
        app().wire_first.get()
    } else {
        app().wire.get()
    };
    let start: *mut Json = if (star as i32) != 0 {
        first
    } else {
        app().wire.get()
    };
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
            app().wire.set(target);
        }
        return;
    }
    let a: *mut Json = string_value(id(first));
    let b: *mut Json = string_value(id(if (star as i32) != 0 {
        app().wire.get()
    } else {
        target
    }));
    let link: *mut Json = string_value(id(wire));
    if keep {
        select_one(wire);
    }
    changed(true);
    reset_wiring();
    if (keep as i32) != 0
        && !find_id(get(plan(), c"wires".as_ptr().cast_mut()), str(link)).is_null()
    {
        app()
            .wire_first
            .set(find_id(get(plan(), c"objects".as_ptr().cast_mut()), str(a)));
        app()
            .wire
            .set(find_id(get(plan(), c"objects".as_ptr().cast_mut()), str(b)));
    }
    drop(a);
    drop(b);
    drop(link);
}

#[no_mangle]
pub unsafe extern "C" fn wire_click(q: V, star: bool) {
    let target: *mut Json = wire_target(q);
    if !live_device(app().wire.get()) {
        reset_wiring();
    }
    if target.is_null() || (layer_locked(c"electrical-wiring".as_ptr().cast_mut()) as i32) != 0 {
        reset_wiring();
        browser_refresh(P_PROPERTIES, false);
        redraw();
        return;
    }
    let chain: bool = (app().wire.get() != (null_mut::<c_void>() as *mut Json));
    if !chain {
        app().wire_first.set({
            let value = target;
            app().wire.set(value);
            value
        });
        select_one(target);
    } else if target != app().wire.get() {
        next_wire(target, star, true);
    }
    if live_device(target) {
        app().wire_press.set(target);
        app().wire_chained.set(chain);
    }
    browser_refresh(P_PROPERTIES, false);
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn wire_release(q: V, star: bool, grip: bool) {
    let press: *mut Json = app().wire_press.get();
    let chain: bool = app().wire_chained.get();
    app().wire_press.set(null_mut::<Json>());
    if (live_device(press) as i32) != 0
        && ((grip as i32) != 0 || dist(q, world(app().press_pixel.get())) * tool_zoom() >= 5.0f64)
    {
        let target: *mut Json = wire_target(q);
        if !target.is_null() && target != press {
            app().wire.set(press);
            if app().wire_first.get().is_null() {
                app().wire_first.set(press);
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

struct Circuit {
    switches: Vec<bool>,
    groups: Vec<usize>,
    loads: Vec<usize>,
    // Each entry is a switch and the load it controls.
    links: Vec<(usize, usize)>,
}

fn root(group: &mut [usize], mut i: usize) -> usize {
    while group[i] != i {
        group[i] = group[group[i]];
        i = group[i];
    }
    i
}

impl Circuit {
    fn build(switches: Vec<bool>, edges: impl Iterator<Item = (usize, usize)>) -> Self {
        let mut groups: Vec<_> = (0..switches.len()).collect();
        let mut loads = groups.clone();
        let mut links = Vec::new();
        for (a, b) in edges {
            let x = root(&mut groups, a);
            let y = root(&mut groups, b);
            groups[y] = x;
            match (switches[a], switches[b]) {
                (false, false) => {
                    let x = root(&mut loads, a);
                    let y = root(&mut loads, b);
                    loads[y] = x;
                }
                (true, false) => links.push((a, b)),
                (false, true) => links.push((b, a)),
                (true, true) => {}
            }
        }
        for i in 0..switches.len() {
            groups[i] = root(&mut groups, i);
            loads[i] = root(&mut loads, i);
        }
        Self {
            switches,
            groups,
            loads,
            links,
        }
    }

    fn targets(&self, k: usize) -> impl Iterator<Item = usize> + '_ {
        let switch = self.switches[k];
        let mut seen = vec![false; self.switches.len()];
        for &(s, load) in &self.links {
            if switch && s == k {
                seen[self.loads[load]] = true;
            }
            if !switch && self.loads[load] == self.loads[k] {
                seen[s] = true;
            }
        }
        (0..self.switches.len()).filter(move |&i| {
            self.switches[i] != switch && seen[if switch { self.loads[i] } else { i }]
        })
    }

    /// End switches in each connected group are the farthest pair.
    fn ways(&self, positions: &[V]) -> Vec<Option<i32>> {
        #[derive(Clone, Default)]
        struct Pair {
            first: usize,
            last: usize,
            d: f64,
            n: usize,
        }
        let mut pairs = vec![Pair::default(); self.switches.len()];
        for (i, &pos) in positions.iter().enumerate() {
            if !self.switches[i] {
                continue;
            }
            let pair = &mut pairs[self.groups[i]];
            pair.n += 1;
            for (j, &other) in positions[..i].iter().enumerate() {
                if self.switches[j] && self.groups[i] == self.groups[j] {
                    let distance = dist(pos, other);
                    if distance > pair.d + 1e-9 || pair.first == pair.last {
                        pair.d = distance;
                        pair.first = j;
                        pair.last = i;
                    }
                }
            }
        }
        self.groups
            .iter()
            .enumerate()
            .map(|(i, &group)| {
                let pair = &pairs[group];
                (self.switches[i] && pair.n >= 2).then_some(if i == pair.first || i == pair.last {
                    3
                } else {
                    4
                })
            })
            .collect()
    }
}

// Keep the pointers into the editor separate from the connectivity calculation.
unsafe fn circuit(
    p: *mut Json,
    level: *mut i8,
    key: Option<&CStr>,
) -> (Circuit, Vec<*mut Json>, Option<usize>) {
    let items = get(p, c"objects".as_ptr().cast_mut());
    let mut objects = Vec::new();
    let mut switches = Vec::new();
    for i in 0..count(items) {
        let o = at(items, i);
        if !level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level) {
            continue;
        }
        let meta = PlanRef::from_raw(device_meta(o));
        let switch = meta.is(c"kind", c"switch");
        if (!switch && !meta.flag(c"load") && !has_lights(o))
            || PlanRef::from_raw(o).is(c"catalogId", c"el-added-light")
        {
            continue;
        }
        objects.push(o);
        switches.push(switch);
    }
    let index = DeviceIndex::new(objects.iter().map(|&o| PlanRef::from_raw(o).id()), false);
    let wires = PlanRef::from_raw(p).field(c"wires");
    let edges = wires.children().filter_map(|w| index.endpoints(w));
    (
        Circuit::build(switches, edges),
        objects,
        key.and_then(|k| index.find(k)),
    )
}

#[no_mangle]
pub unsafe extern "C" fn switch_labels(p: *mut Json, level: *mut i8) -> *mut Json {
    let (c, objects, _) = circuit(p, level, None);
    let positions: Vec<_> = objects.iter().map(|&o| xy(o)).collect();
    let out = node(OBJECT);
    for (i, auto) in c.ways(&positions).into_iter().enumerate() {
        if !c.switches[i] {
            continue;
        }
        let o = objects[i];
        let meta = PlanRef::from_raw(device_meta(o));
        let obj = PlanRef::from_raw(o);
        let ways = auto
            .filter(|_| obj.field(c"props").option(c"autoType", true))
            .unwrap_or_else(|| meta.number(c"ways", 1.) as i32);
        let code = match ways {
            3 => "S3",
            4 => "S4",
            _ => "S",
        };
        let mut label = [0u8; 16];
        label[..code.len()].copy_from_slice(code.as_bytes());
        let suffix = meta.text(c"mod").to_bytes();
        let n = suffix.len().min(15 - code.len());
        label[code.len()..code.len() + n].copy_from_slice(&suffix[..n]);
        setstr(out, id(o), label.as_mut_ptr().cast());
    }
    out
}

unsafe fn related_devices(p: *mut Json, o: *mut Json) -> Vec<*mut Json> {
    if o.is_null() || count(get(p, c"wires".as_ptr().cast_mut())) == 0 {
        return Vec::new();
    }
    let view = PlanRef::from_raw(o);
    if !view.field(c"from").is_null()
        && !view.field(c"to").is_null()
        && CStr::from_ptr(entity_group(p, o)) == c"wires"
    {
        let (mut a, mut b) = (null_mut(), null_mut());
        return if endpoints(p, o, &mut a, &mut b) {
            vec![a, b]
        } else {
            Vec::new()
        };
    }
    if !device_connectable(o) {
        return Vec::new();
    }
    let (c, objects, k) = circuit(p, text(o, c"levelId".as_ptr().cast_mut()), Some(view.id()));
    let Some(k) = k else {
        return Vec::new();
    };
    c.targets(k).map(|i| objects[i]).collect()
}

#[no_mangle]
pub unsafe extern "C" fn circuit_targets(
    p: *mut Json,
    o: *mut Json,
    targets: *mut *mut *mut Json,
) -> i32 {
    let items = related_devices(p, o);
    if items.is_empty() {
        targets.write(null_mut());
        return 0;
    }
    // SAFETY: callers free this result through the CRT. The new allocation
    // has room for exactly the initialized pointer slots being copied.
    let data = resize(null_mut(), size_of_val(items.as_slice())).cast::<*mut Json>();
    data.copy_from_nonoverlapping(items.as_ptr(), items.len());
    targets.write(data);
    items.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn flip_switch(p: *mut Json, o: *mut Json) -> bool {
    if !PlanRef::from_raw(device_meta(o)).is(c"kind", c"switch") {
        return false;
    }
    let mut targets = related_devices(p, o);
    targets.retain(|&item| has_lights(item));
    let enabled = targets.iter().any(|&item| light_state(p, item, null_mut()));
    for &item in &targets {
        set_light_state(p, item, i32::from(!enabled), -1.);
    }
    !targets.is_empty()
}

fn schedule_device_kind(o: PlanRef<'_>) -> i32 {
    let names = [c"outlet", c"jack", c"switch", c"light", c"fan"];
    let kind = o.text(c"kind");
    names
        .iter()
        .position(|&name| kind == name)
        .unwrap_or(names.len()) as i32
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
                let it: *mut Json = definition(scene_library(), o);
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
                        let ways = match CStr::from_ptr(code).to_bytes().get(1) {
                            Some(b'4') => c"4-way switch",
                            Some(b'3') => c"3-way switch",
                            _ => c"Single-pole switch",
                        }
                        .as_ptr()
                        .cast_mut();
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
    let levels = PlanRef::from_raw(levels);
    let mut schedule = PlanEdit::from_raw(rows);
    for i in 0..schedule.view().count() {
        let mut row = schedule.at(i);
        let hint = schedule_hint(row.view(), levels);
        row.set_text(
            c"hint",
            CStr::from_bytes_until_nul(&hint).expect("reserved terminator"),
        );
    }
    schedule.sort_rows(|a, b| {
        schedule_device_kind(a)
            .cmp(&schedule_device_kind(b))
            .then_with(|| {
                // Preserve the Windows case-insensitive order of device names.
                _stricmp(
                    a.text(c"description").as_ptr().cast_mut(),
                    b.text(c"description").as_ptr().cast_mut(),
                )
                .cmp(&0)
            })
    });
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
    if total == 0 {
        return 0;
    }
    let keep: Vec<_> = (0..total)
        .map(|i| {
            let w = at(wires, i);
            !connection_matches(w, o, level) || !unlocked_connection(p, w)
        })
        .collect();
    let removed = keep.iter().filter(|&&k| !k).count();
    if removed != 0 {
        compact_connections(p, wires, &keep, true);
    }
    removed as i32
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
            mul(
                front(PlanRef::from_raw(o)),
                num(o, c"depth".as_ptr().cast_mut()) * 0.5f64,
            ),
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
    return text(definition(scene_library(), o), c"name".as_ptr().cast_mut());
}

// Keep the dialog's fixed byte limits, including the final zero.
fn append_label(buffer: &mut [i8], part: &[u8]) {
    let Some(terminator) = buffer.iter().position(|&b| b == 0) else {
        return;
    };
    let n = part.len().min(buffer.len() - terminator - 1);
    for (to, &from) in buffer[terminator..].iter_mut().zip(&part[..n]) {
        *to = from as i8;
    }
    buffer[terminator + n] = 0;
}

fn schedule_hint(row: PlanRef<'_>, levels: PlanRef<'_>) -> [u8; 640] {
    let mut buf = [0; 640];
    append_label(
        &mut buf,
        format!("Total {:.0}", row.num(c"total")).as_bytes(),
    );
    let counts = row.field(c"levels");
    for level in levels.children() {
        let count = counts.num(level.id());
        if count > 0.0 {
            append_label(&mut buf, b"    ");
            append_label(&mut buf, level.text(c"name").to_bytes());
            append_label(&mut buf, format!(" {count:.0}").as_bytes());
        }
    }
    let lumens = row.num(c"lumens");
    if lumens > 0.0 {
        append_label(&mut buf, format!("    {lumens:.0} lm").as_bytes());
    }
    buf.map(|b| b as u8)
}

unsafe fn describe_circuit(
    o: *mut Json,
    targets: &mut [i8; 512],
    connections: &mut [i8; 32],
    type_: &mut [i8; 96],
) {
    let p = plan();
    let labels = switch_labels(p, text(o, c"levelId".as_ptr().cast_mut()));
    let key = PlanRef::from_raw(o).id();
    let n = PlanRef::from_raw(p)
        .field(c"wires")
        .children()
        .filter(|w| w.is(c"from", key) || w.is(c"to", key))
        .count();
    append_label(connections, n.to_string().as_bytes());
    let code = PlanRef::from_raw(labels).field(key).as_text().to_bytes();
    append_label(type_, code);
    append_label(
        type_,
        match code.get(1) {
            Some(b'3') => b" (3-way)",
            Some(b'4') => b" (4-way)",
            _ => b" (Single-pole)",
        },
    );
    let list = related_devices(p, o);
    if list.is_empty() {
        append_label(targets, b"None");
    } else {
        append_label(targets, format!("{}: ", list.len()).as_bytes());
    }
    for (i, &item) in list.iter().take(6).enumerate() {
        if i > 0 {
            append_label(targets, b", ");
        }
        let mut name = [0i8; 64];
        let label = device_name(item, labels, name.as_mut_ptr(), name.len() as i32);
        append_label(targets, CStr::from_ptr(label).to_bytes());
    }
    if list.len() > 6 {
        append_label(targets, format!(" and {} more", list.len() - 6).as_bytes());
    }
    drop(labels);
}

#[no_mangle]
pub unsafe extern "C" fn electrical_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let p: *mut Json = plan();
    let m: *mut Json = device_meta(o);
    let it: *mut Json = definition(scene_library(), o);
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
                ..Default::default()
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
                ..Default::default()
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
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"label".as_ptr().cast_mut(),
                label: wide_ptr!("Label"),
                type_: LABEL,
                ..Default::default()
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
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"bow".as_ptr().cast_mut(),
                label: wide_ptr!("Curvature (-1 to 1)"),
                type_: REAL_VALUE,
                initial: number(electrical(p), c"curvature".as_ptr().cast_mut(), 0.2f64),
                min: -1i32 as f64,
                max: 1.0f64,
                ..Default::default()
            },
            Setting {
                page: wide_ptr!("Connection"),
                path: c"reset".as_ptr().cast_mut(),
                label: wide_ptr!("Use default curvature"),
                type_: CHECK_BOX,
                ..Default::default()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Electrical Connection"),
            target: draft,
            fields: &raw mut f as *mut Setting,
            count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
            ..Default::default()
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
    describe_circuit(o, &mut targets, &mut connections, &mut type_);
    let mut f: [Setting; 32] = {
        let mut values = [Setting::default(); 32];
        values[0] = Setting {
            page: wide_ptr!("Device"),
            path: c"_device".as_ptr().cast_mut(),
            label: wide_ptr!("Device"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: text(m, c"description".as_ptr().cast_mut()),
            ..Default::default()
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
            ..Default::default()
        };
        values[2] = Setting {
            page: wide_ptr!("Device"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..Default::default()
        };
        values[3] = Setting {
            page: wide_ptr!("Device"),
            path: c"center".as_ptr().cast_mut(),
            label: wide_ptr!("Height to center"),
            type_: DISTANCE,
            initial: center,
            min: -1200i32 as f64,
            max: 2400.0f64,
            ..Default::default()
        };
        values[4] = Setting {
            page: wide_ptr!("Device"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..Default::default()
        };
        values[5] = Setting {
            page: wide_ptr!("Device"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: num(it, c"width".as_ptr().cast_mut()),
            min: 0.01f64,
            max: 600.0f64,
            ..Default::default()
        };
        values[6] = Setting {
            page: wide_ptr!("Device"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: POSITIVE,
            initial: num(it, c"depth".as_ptr().cast_mut()),
            min: 0.01f64,
            max: 600.0f64,
            ..Default::default()
        };
        values[7] = Setting {
            page: wide_ptr!("Device"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: num(it, c"height".as_ptr().cast_mut()),
            min: 0.01f64,
            max: 600.0f64,
            ..Default::default()
        };
        values
    };
    let mut n: i32 = 8;
    if sw {
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"_type".as_ptr().cast_mut(),
            label: wide_ptr!("Switch type"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut type_ as *mut i8,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"_loads".as_ptr().cast_mut(),
            label: wide_ptr!("Controls"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut targets as *mut i8,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"props.autoType".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic switch type"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"toggle".as_ptr().cast_mut(),
            label: wide_ptr!("Toggle connected lights"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    if device_connectable(o) {
        if !sw && ((flag(m, c"load".as_ptr().cast_mut()) as i32) != 0 || (light as i32) != 0) {
            f[{
                let old = n;
                n += 1;
                old
            } as usize] = Setting {
                page: wide_ptr!("Connection"),
                path: c"_switches".as_ptr().cast_mut(),
                label: wide_ptr!("Switched by"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut targets as *mut i8,
                ..Default::default()
            };
        }
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"_links".as_ptr().cast_mut(),
            label: wide_ptr!("Connections"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut connections as *mut i8,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"wire".as_ptr().cast_mut(),
            label: wide_ptr!("Start wiring from device"),
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"remove".as_ptr().cast_mut(),
            label: if count(get(p, c"layerLocks".as_ptr().cast_mut())) != 0 {
                wide_ptr!("Remove unlocked connections")
            } else {
                wide_ptr!("Remove connections")
            },
            type_: CHECK_BOX,
            ..Default::default()
        };
        f[{
            let old = n;
            n += 1;
            old
        } as usize] = Setting {
            page: wide_ptr!("Connection"),
            path: c"saveDefault".as_ptr().cast_mut(),
            label: wide_ptr!("Set as default"),
            type_: CHECK_BOX,
            ..Default::default()
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Electrical Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..Default::default()
    };
    let mut panel: LightPanel = LightPanel::default();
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
                if !get(draft, fields[j as usize]).is_null() {
                    put(o, fields[j as usize], copy(get(draft, fields[j as usize])));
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
                app().wire_first.set({
                    let value = start;
                    app().wire.set(value);
                    value
                });
                select_one(start);
            }
        }
    }
    drop(draft);
    return true;
}

fn device_tool(cmd: i32) -> bool {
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
    let key: *mut i8 = keys[(cmd - EL_OUTLET) as usize];
    return if !key.is_null() {
        electrical_slot(plan(), key)
    } else {
        get(devices(), c"el-added-light".as_ptr().cast_mut())
    };
}

#[no_mangle]
pub unsafe extern "C" fn sync_device_placement() {
    if app().tool.get() == PLACE && (device_tool(app().variant.get()) as i32) != 0 {
        choose_placement_item(device_for_tool(app().variant.get()));
    }
}

#[no_mangle]
pub unsafe extern "C" fn electrical_place(pos: V) -> bool {
    if !device_tool(app().variant.get())
        && get(app().item.get(), c"electrical".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    if layer_locked(text(app().item.get(), c"layer".as_ptr().cast_mut())) {
        status();
        return true;
    }
    let o: *mut Json = device_at(
        plan(),
        floor_data(),
        app().faces.as_ptr(),
        pos,
        app().variant.get(),
        app().item.get(),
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
    if app().variant.get() != EL_AUTO_OUTLET {
        return false;
    }
    if layer_locked(c"electrical".as_ptr().cast_mut()) {
        status();
        return true;
    }
    let index: i32 = room_at(app().faces.as_ptr(), q);
    if index < 0 {
        notice(wide_ptr!(
            "Click inside a room. Use the Outlet tool to place outlets outside."
        ));
        return true;
    }
    if auto_devices(
        plan(),
        floor_data(),
        app().faces.as_ptr(),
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
        app().item.set(device_for_tool(cmd));
        start_variant(PLACE, cmd, null_mut::<Json>());
        return true;
    }
    if cmd == EL_AUTO_OUTLET {
        if app().view.get() != PLAN_VIEW {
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
            'cycle1: while j < app().faces.get().n {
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
            app().faces.as_ptr(),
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
            app().main.get(),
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

#[cfg(test)]
mod circuit_tests {
    use super::*;
    #[test]
    fn loads_share_switches_without_bridging_other_loads() {
        let c = Circuit::build(
            vec![true, false, false, true, false],
            [(0, 1), (1, 2), (2, 3), (3, 4), (1, 0)].into_iter(),
        );
        assert_eq!(c.targets(0).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(c.targets(2).collect::<Vec<_>>(), [0, 3]);
        assert_eq!(c.targets(3).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(c.targets(4).collect::<Vec<_>>(), [3]);
    }
    #[test]
    fn three_way_switches_are_the_distant_pair() {
        let c = Circuit::build(
            vec![true, true, false, true, true],
            [(1, 2), (2, 0), (0, 3)].into_iter(),
        );
        let positions = [0., 4., 3., 1., 9.].map(|x| v(x, 0.));
        assert_eq!(c.ways(&positions), [Some(3), Some(3), None, Some(4), None]);
        assert_eq!(c.targets(4).count(), 0);
    }
    #[test]
    fn keep_first_wire_on_the_same_level() {
        let src = br#"{
            "objects":[{"id":"b"},{"id":"a"},{"id":"c","levelId":"up"}],
            "wires":[{"id":"wire1","from":"a","to":"b"},{"from":"b","to":"a"},
                     {"from":"a","to":"a"},{"from":"a","to":"c"},{"from":"a","to":"missing"}]
        }"#;
        // SAFETY: all views borrow this private tree until the explicit drop.
        unsafe {
            let p = parse(src.as_ptr().cast_mut().cast(), src.len());
            let items = PlanRef::from_raw(p).field(c"objects");
            let index = DeviceIndex::new(items.children().map(PlanRef::id), true);
            assert_eq!(
                unique_wires(PlanRef::from_raw(p).field(c"wires"), items, &index),
                [(0, 1, 0)]
            );
            clean_connections(p, &index);
            let wires = PlanRef::from_raw(p).field(c"wires");
            assert_eq!(wires.count(), 1);
            assert!(wires.at(0).is(c"from", c"a"));
            drop(p);
        }
    }

    #[test]
    fn wire_trimming_keeps_endpoints_when_symbols_overlap() {
        let (a, b) = (v(0.0, 0.0), v(24.0, 0.0));
        let mut line = wire_path(a, b, 0.0);
        assert_eq!(trim_path(&mut line, a, b, 2.0, 3.0), 20);
        assert_eq!((line[0].x, line[19].x), (2.0, 21.0));
        let mut curve = wire_path(a, b, 2.0);
        assert_eq!(curve[12].y, 24.0);
        assert_eq!(trim_path(&mut curve, a, b, 100.0, 100.0), 25);
        assert_eq!((curve[0].x, curve[24].x), (0.0, 24.0));
    }

    #[test]
    fn full_circuit_label_stays_terminated() {
        let mut label = [0; 6];
        append_label(&mut label, b"1: ");
        append_label(&mut label, b"Light");
        append_label(&mut label, b" more");
        assert_eq!(label, [49, 58, 32, 76, 105, 0]);
    }
}
