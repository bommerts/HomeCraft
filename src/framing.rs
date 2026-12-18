use crate::*;
static mut sizes: [Lumber; 10] = unsafe {
    [
        Lumber {
            size: c"2x3".as_ptr().cast_mut(),
            depth: 2.5f64,
            width: 1.5f64,
            floor_span: 0.0f64,
            ceiling_span: 0.0f64,
            nominal: 3,
        },
        Lumber {
            size: c"2x4".as_ptr().cast_mut(),
            depth: 3.5f64,
            width: 1.5f64,
            floor_span: 0.0f64,
            ceiling_span: 138.0f64,
            nominal: 4,
        },
        Lumber {
            size: c"2x6".as_ptr().cast_mut(),
            depth: 5.5f64,
            width: 1.5f64,
            floor_span: 129.0f64,
            ceiling_span: 217.0f64,
            nominal: 6,
        },
        Lumber {
            size: c"2x8".as_ptr().cast_mut(),
            depth: 7.25f64,
            width: 1.5f64,
            floor_span: 170.0f64,
            ceiling_span: 286.0f64,
            nominal: 8,
        },
        Lumber {
            size: c"2x10".as_ptr().cast_mut(),
            depth: 9.25f64,
            width: 1.5f64,
            floor_span: 216.0f64,
            ceiling_span: 360.0f64,
            nominal: 10,
        },
        Lumber {
            size: c"2x12".as_ptr().cast_mut(),
            depth: 11.25f64,
            width: 1.5f64,
            floor_span: 263.0f64,
            ceiling_span: 420.0f64,
            nominal: 12,
        },
        Lumber {
            size: c"I-9.5".as_ptr().cast_mut(),
            depth: 9.5f64,
            width: 2.5f64,
            floor_span: 192.0f64,
            ceiling_span: 300.0f64,
            nominal: 0,
        },
        Lumber {
            size: c"I-11.875".as_ptr().cast_mut(),
            depth: 11.875f64,
            width: 2.5f64,
            floor_span: 234.0f64,
            ceiling_span: 360.0f64,
            nominal: 0,
        },
        Lumber {
            size: c"I-14".as_ptr().cast_mut(),
            depth: 14.0f64,
            width: 2.5f64,
            floor_span: 264.0f64,
            ceiling_span: 400.0f64,
            nominal: 0,
        },
        Lumber {
            size: c"I-16".as_ptr().cast_mut(),
            depth: 16.0f64,
            width: 2.5f64,
            floor_span: 288.0f64,
            ceiling_span: 440.0f64,
            nominal: 0,
        },
    ]
};
#[no_mangle]
pub unsafe extern "C" fn lumber(name: *mut i8) -> *mut Lumber {
    if !name.is_null() {
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[Lumber; 10]>() / size_of::<Lumber>()) as i32)) {
                if strcmp(
                    name,
                    (*(&raw mut sizes as *mut Lumber).offset(i as isize)).size,
                ) == 0
                {
                    return (&raw mut sizes as *mut Lumber).offset(i as isize);
                }
                i += 1;
            }
        }
    }
    return (&raw mut sizes as *mut Lumber).offset(1isize);
}

#[no_mangle]
pub unsafe extern "C" fn stock_label(stock: *mut Lumber) -> *mut i8 {
    if (*stock).nominal != 0 {
        return (*stock).size;
    }
    if (*stock).depth == 11.875f64 {
        return c"11 7/8\" I-joist".as_ptr().cast_mut();
    }
    if (*stock).depth == 9.5f64 {
        return c"9 1/2\" I-joist".as_ptr().cast_mut();
    }
    return if (*stock).depth == 14.0f64 {
        c"14\" I-joist".as_ptr().cast_mut()
    } else {
        c"16\" I-joist".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn stock_depth(depth: f64) -> *mut Lumber {
    let mut best: i32 = 0;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Lumber; 10]>() / size_of::<Lumber>()) as i32)) {
            {
                if (fabs((*(&raw mut sizes as *mut Lumber).offset(i as isize)).depth - depth)
                    < 0.06f64)
                {
                    return (&raw mut sizes as *mut Lumber).offset(i as isize);
                }
                if (i < 6
                    && fabs((*(&raw mut sizes as *mut Lumber).offset(i as isize)).depth - depth)
                        < fabs(
                            (*(&raw mut sizes as *mut Lumber).offset(best as isize)).depth - depth,
                        ))
                {
                    best = i;
                }
            }
            i += 1;
        }
    }
    return (&raw mut sizes as *mut Lumber).offset(best as isize);
}

unsafe fn automatic_joist(level: *mut Json) -> *mut Lumber {
    let depth: f64 = number(level, c"floorThickness".as_ptr().cast_mut(), 12.0f64);
    {
        let mut i: i32 = (((size_of::<[Lumber; 10]>() / size_of::<Lumber>()) as i32) - 1);
        while i >= 7 {
            if ((*(&raw mut sizes as *mut Lumber).offset(i as isize)).depth <= depth + 1e-06f64) {
                return (&raw mut sizes as *mut Lumber).offset(i as isize);
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 5;
        while i >= 0 {
            if ((*(&raw mut sizes as *mut Lumber).offset(i as isize)).depth
                <= (depth - 0.75f64) + 1e-06f64)
            {
                return (&raw mut sizes as *mut Lumber).offset(i as isize);
            }
            i -= 1;
        }
    }
    return lumber(c"2x4".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn joist_stock(p: *mut Json, level: *mut Json, ceiling: bool) -> *mut Lumber {
    let cfg: *mut Json = get(level, c"framing".as_ptr().cast_mut());
    let mut size: *mut i8 = text(
        cfg,
        if (ceiling as i32) != 0 {
            c"ceilingSize".as_ptr().cast_mut()
        } else {
            c"floorSize".as_ptr().cast_mut()
        },
    );
    if (*size) == 0 {
        size = text(
            settings(p),
            if (ceiling as i32) != 0 {
                c"ceilingJoistSize".as_ptr().cast_mut()
            } else {
                c"joistSize".as_ptr().cast_mut()
            },
        );
    }
    if (*size as i32) != 0
        && !(strcmp(size, c"auto".as_ptr().cast_mut()) == 0)
        && strcmp((*lumber(size)).size, size) == 0
    {
        return lumber(size);
    }
    if ceiling {
        return lumber(c"2x6".as_ptr().cast_mut());
    }
    return automatic_joist(level);
}

#[no_mangle]
pub unsafe extern "C" fn header_stock(p: *mut Json, width: f64) -> *mut Lumber {
    let table: *mut Json = get(settings(p), c"headerTable".as_ptr().cast_mut());
    let mut best: *mut Json = null_mut::<Json>();
    let mut largest: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(table) {
            {
                let r: *mut Json = at(table, i);
                if (*text(r, c"size".as_ptr().cast_mut())) == 0
                    || num(r, c"upTo".as_ptr().cast_mut()) <= 0.0f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if largest.is_null()
                    || num(r, c"upTo".as_ptr().cast_mut())
                        > num(largest, c"upTo".as_ptr().cast_mut())
                {
                    largest = r;
                }
                if num(r, c"upTo".as_ptr().cast_mut()) >= width - 1e-06f64
                    && (best.is_null()
                        || num(r, c"upTo".as_ptr().cast_mut())
                            < num(best, c"upTo".as_ptr().cast_mut()))
                {
                    best = r;
                }
            }
            i += 1;
        }
    }
    if best.is_null() {
        best = largest;
    }
    if !best.is_null() {
        let stock: *mut Lumber = lumber(text(best, c"size".as_ptr().cast_mut()));
        return if (is(best, c"size".as_ptr().cast_mut(), (*stock).size) as i32) != 0 {
            stock
        } else {
            lumber(c"2x12".as_ptr().cast_mut())
        };
    }
    return (&raw mut sizes as *mut Lumber).offset(
        ((if width <= 36.000001f64 {
            2
        } else {
            (if width <= 48.000001f64 {
                3
            } else {
                (if width <= 72.000001f64 { 4 } else { 5 })
            })
        }) as isize),
    );
}

#[no_mangle]
pub unsafe extern "C" fn frame_group(group: i32) -> *mut i8 {
    'cases1: {
        match group {
            FRAME_FLOOR => {
                return c"floor".as_ptr().cast_mut();
            }
            FRAME_CEILING => {
                return c"ceiling".as_ptr().cast_mut();
            }
            FRAME_ROOF => {
                return c"roof".as_ptr().cast_mut();
            }
            FRAME_WALL => {
                return c"wall".as_ptr().cast_mut();
            }
            _ => {
                return c"general".as_ptr().cast_mut();
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn group_id(name: *mut i8) -> i32 {
    {
        let mut group: i32 = 1;
        while group < FRAME_OTHER {
            {
                let key: *mut i8 = frame_group(group);
                let len: usize = strlen(key);
                if strncmp(name, key, len) == 0
                    && ((*name.offset(len as isize)) == 0
                        || (*name.offset(len as isize) as i32) == 58)
                {
                    return group;
                }
            }
            group *= 2;
        }
    }
    return FRAME_OTHER;
}

unsafe fn owner_key(key: *mut i8, group: i32, parent: *mut Json) {
    if !parent.is_null() {
        snprintf(
            key,
            512usize,
            c"%s:%s".as_ptr().cast_mut(),
            frame_group(group),
            id(parent),
        );
    } else {
        (*key.offset(0isize)) = 0 as i8;
    }
}

unsafe fn parent_object(p: *mut Json, key: *mut i8) -> *mut Json {
    let colon: *mut i8 = strchr(key, 58);
    if colon.is_null() || (*colon.offset(1isize)) == 0 {
        return null_mut::<Json>();
    }
    let group: i32 = group_id(key);
    if group == FRAME_OTHER {
        return null_mut::<Json>();
    }
    return find_id(
        get(
            p,
            if group == FRAME_ROOF {
                c"roofPlanes".as_ptr().cast_mut()
            } else {
                (if group == FRAME_WALL {
                    c"walls".as_ptr().cast_mut()
                } else {
                    c"levels".as_ptr().cast_mut()
                })
            },
        ),
        colon.offset(1isize),
    );
}

#[no_mangle]
pub unsafe extern "C" fn frame_auto(p: *mut Json, group: i32) -> bool {
    return option(
        get(settings(p), c"framingAuto".as_ptr().cast_mut()),
        frame_group(group),
        true,
    );
}

#[no_mangle]
pub unsafe extern "C" fn frame_retained(p: *mut Json, group: i32, parent: *mut Json) -> bool {
    if parent.is_null() {
        return false;
    }
    if group == FRAME_WALL {
        return flag(parent, c"retainFraming".as_ptr().cast_mut());
    }
    let held: *mut Json = get(p, c"framingRetained".as_ptr().cast_mut());
    if count(held) == 0 {
        return false;
    }
    let mut key: [i8; 512] = [0; 512];
    owner_key(&raw mut key as *mut i8, group, parent);
    {
        let mut i: i32 = 0;
        while i < count(held) {
            if strcmp(str(at(held, i)), &raw mut key as *mut i8) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn live_member(p: *mut Json, group: i32, parent: *mut Json) -> bool {
    return parent.is_null()
        || ((frame_auto(p, group) as i32) != 0 && !frame_retained(p, group, parent));
}

#[no_mangle]
pub unsafe extern "C" fn timber_length(m: *mut Timber) -> f64 {
    let d: V3 = plus((*m).b, times((*m).a, -1i32 as f64));
    return sqrt(dot3(d, d));
}

#[no_mangle]
pub unsafe extern "C" fn frame_add(f: *mut HouseFrame, mut m: Timber) -> bool {
    if ((*f).limited as i32) != 0 || (*f).n >= 65536 {
        (*f).limited = true;
        return false;
    }
    let length0: f64 = timber_length(&raw mut m);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, (length0 + m.width + m.depth) as f64) <= 0)
        || length0 < 0.01f64
        || m.depth <= 0.0f64
        || m.width <= 0.0f64
        || m.level.is_null())
    {
        return false;
    }
    if (*f).cap == (*f).n {
        (*f).cap = if (*f).cap != 0 { (2 * (*f).cap) } else { 256 };
        (*f).items = (resize(
            (*f).items as *mut c_void,
            (size_of::<Timber>() * ((*f).cap as usize)),
        ) as *mut Timber);
    }
    if dot3(m.axis, m.axis) < 0.01f64 {
        m.axis = V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        };
    }
    (*(*f).items.offset({
        let place = &raw mut (*f).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = m;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn frame_note(f: *mut HouseFrame, mut note: FrameNote, region: *mut Json) {
    if (*f).count >= 4096 {
        (*f).limited = true;
        return;
    }
    if (*f).count == (*f).capacity {
        (*f).capacity = if (*f).capacity != 0 {
            (2 * (*f).capacity)
        } else {
            16
        };
        (*f).notes = (resize(
            (*f).notes as *mut c_void,
            (size_of::<FrameNote>() * ((*f).capacity as usize)),
        ) as *mut FrameNote);
    }
    if count(region) >= 3 && count(region) <= 2048 && (*f).note_points + count(region) <= 65536 {
        note.points = count(region);
        note.region = (resize(
            null_mut::<c_void>(),
            ((note.points as usize) * size_of::<V>()),
        ) as *mut V);
        {
            let mut i: i32 = 0;
            while i < count(region) {
                (*note.region.offset(i as isize)) = xy(at(region, i));
                i += 1;
            }
        }
        (*f).note_points += note.points;
    }
    (*(*f).notes.offset({
        let place = &raw mut (*f).count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = note;
}

#[no_mangle]
pub unsafe extern "C" fn free_frame(f: *mut HouseFrame) {
    free((*f).items as *mut c_void);
    {
        let mut i: i32 = 0;
        while i < (*f).count {
            free((*(*f).notes.offset(i as isize)).region as *mut c_void);
            i += 1;
        }
    }
    free((*f).notes as *mut c_void);
    (*f) = zeroed::<HouseFrame>();
}

unsafe fn geometry_value(g: *mut Json, index: i32, fallback: f64) -> f64 {
    let n: *mut Json = at(g, index);
    return if !n.is_null() && (*n).kind == NUMBER {
        (*n).number
    } else {
        fallback
    };
}

unsafe fn geometry_point(g: *mut Json, index: i32) -> V3 {
    return V3 {
        x: geometry_value(g, index, 0.0f64),
        y: geometry_value(g, index + 1, 0.0f64),
        z: geometry_value(g, index + 2, 0.0f64),
    };
}

unsafe fn write_coordinate(g: *mut Json, i: i32, val: f64) {
    let o: *mut Json = at(g, i);
    if !o.is_null() && (*o).kind == NUMBER {
        update_number(o, round(val * 1000.0f64) / 1000.0f64);
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_endpoints(o: *mut Json, a: *mut V, b: *mut V) -> bool {
    let g: *mut Json = get(o, c"g".as_ptr().cast_mut());
    if count(g) < 8 || get(o, c"role".as_ptr().cast_mut()).is_null() {
        return false;
    }
    (*a) = v(geometry_value(g, 0, 0.0f64), geometry_value(g, 2, 0.0f64));
    (*b) = v(geometry_value(g, 3, 0.0f64), geometry_value(g, 5, 0.0f64));
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn frame_set_ends(o: *mut Json, a: V, b: V) {
    let g: *mut Json = get(o, c"g".as_ptr().cast_mut());
    if count(g) < 8 {
        return;
    }
    write_coordinate(g, 0, a.x);
    write_coordinate(g, 2, a.y);
    write_coordinate(g, 3, b.x);
    write_coordinate(g, 5, b.y);
}

#[no_mangle]
pub unsafe extern "C" fn read_timber(p: *mut Json, o: *mut Json, m: *mut Timber) -> bool {
    let g: *mut Json = get(o, c"g".as_ptr().cast_mut());
    let level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(o, c"levelId".as_ptr().cast_mut()),
    );
    if level.is_null()
        || g.is_null()
        || (*g).kind != ARRAY
        || count(g) < 8
        || (*text(o, c"role".as_ptr().cast_mut())) == 0
    {
        return false;
    }
    let stock: *mut Lumber = lumber(text(o, c"size".as_ptr().cast_mut()));
    let draw: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(o, c"planLevelId".as_ptr().cast_mut()),
    );
    (*m) = Timber {
        a: geometry_point(g, 0),
        b: geometry_point(g, 3),
        axis: geometry_point(g, 8),
        width: geometry_value(g, 6, (*stock).width),
        depth: geometry_value(g, 7, (*stock).depth),
        precut: num(o, c"studFor".as_ptr().cast_mut()),
        span: num(
            get(o, c"truss".as_ptr().cast_mut()),
            c"span".as_ptr().cast_mut(),
        ),
        level: if !draw.is_null() { draw } else { level },
        parent: parent_object(p, text(o, c"owner".as_ptr().cast_mut())),
        source: o,
        role: text(o, c"role".as_ptr().cast_mut()),
        size: (*stock).size,
        chord: text(o, c"chord".as_ptr().cast_mut()),
        group: group_id(text(o, c"group".as_ptr().cast_mut())),
        plies: clamp(num(o, c"plies".as_ptr().cast_mut()), 0.0f64, 16.0f64) as i32,
        plumb: flag(o, c"plumb".as_ptr().cast_mut()),
        ..zeroed()
    };
    if dot3((*m).axis, (*m).axis) < 0.25f64 {
        (*m).axis = V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        };
    }
    snprintf(
        &raw mut (*m).label as *mut i8,
        size_of::<[i8; 80]>(),
        c"%s".as_ptr().cast_mut(),
        if (*text(o, c"label".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"label".as_ptr().cast_mut())
        } else {
            text(
                get(o, c"truss".as_ptr().cast_mut()),
                c"label".as_ptr().cast_mut(),
            )
        },
    );
    return (fpclassify(2, 1, -1i32, -2i32, 0, timber_length(m) as f64) <= 0
        && timber_length(m) > 0.01f64
        && (*m).width > 0.0f64
        && (*m).depth > 0.0f64);
}

#[no_mangle]
pub unsafe extern "C" fn write_timber(
    p: *mut Json,
    m: *mut Timber,
    mut target: *mut Json,
) -> *mut Json {
    if target.is_null() && count(get(p, c"framingMembers".as_ptr().cast_mut())) >= 24000 {
        return null_mut::<Json>();
    }
    if target.is_null() {
        target = create(p, c"framingMembers".as_ptr().cast_mut(), id((*m).level));
    }
    let mut key: [i8; 512] = [0; 512];
    owner_key(&raw mut key as *mut i8, (*m).group, (*m).parent);
    if (*(&raw mut key as *mut i8)) != 0 {
        setstr(
            target,
            c"owner".as_ptr().cast_mut(),
            &raw mut key as *mut i8,
        );
    } else {
        unset(target, c"owner".as_ptr().cast_mut());
    }
    let mut values: [f64; 11] = [
        (*m).a.x,
        (*m).a.y,
        (*m).a.z,
        (*m).b.x,
        (*m).b.y,
        (*m).b.z,
        (*m).width,
        (*m).depth,
        (*m).axis.x,
        (*m).axis.y,
        (*m).axis.z,
    ];
    let g: *mut Json = put(target, c"g".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[f64; 11]>() / size_of::<f64>()) as i32)) {
            push_number(
                g,
                round((*(&raw mut values as *mut f64).offset(i as isize)) * 1000.0f64) / 1000.0f64,
            );
            i += 1;
        }
    }
    setstr(
        target,
        c"group".as_ptr().cast_mut(),
        frame_group((*m).group),
    );
    setstr(target, c"role".as_ptr().cast_mut(), (*m).role);
    setstr(target, c"size".as_ptr().cast_mut(), (*m).size);
    if (*m).plumb {
        setbool(target, c"plumb".as_ptr().cast_mut(), true);
    } else {
        unset(target, c"plumb".as_ptr().cast_mut());
    }
    if !(*m).chord.is_null() && (*(*m).chord as i32) != 0 {
        setstr(target, c"chord".as_ptr().cast_mut(), (*m).chord);
    } else {
        unset(target, c"chord".as_ptr().cast_mut());
    }
    if (*(&raw mut (*m).label as *mut i8).offset(0isize)) != 0 {
        setstr(
            target,
            c"label".as_ptr().cast_mut(),
            &raw mut (*m).label as *mut i8,
        );
    } else {
        unset(target, c"label".as_ptr().cast_mut());
    }
    if (*m).span > 0.0f64 {
        let t: *mut Json = ensure(target, c"truss".as_ptr().cast_mut(), OBJECT);
        setstr(
            t,
            c"label".as_ptr().cast_mut(),
            &raw mut (*m).label as *mut i8,
        );
        setnum(t, c"span".as_ptr().cast_mut(), (*m).span);
    } else {
        unset(target, c"truss".as_ptr().cast_mut());
    }
    if (*m).plies != 0 {
        setnum(target, c"plies".as_ptr().cast_mut(), (*m).plies as f64);
    } else {
        unset(target, c"plies".as_ptr().cast_mut());
    }
    if (*m).precut != 0.0 {
        setnum(target, c"studFor".as_ptr().cast_mut(), (*m).precut);
    } else {
        unset(target, c"studFor".as_ptr().cast_mut());
    }
    return target;
}

unsafe fn set_range(s: *mut Json, key: *mut i8, fallback: f64, lo: f64, hi: f64, integer: bool) {
    if get(s, key).is_null() {
        return;
    }
    let x: f64 = clamp(number(s, key, fallback), lo, hi);
    setnum(s, key, if (integer as i32) != 0 { round(x) } else { x });
}

unsafe fn ensure_framing_plan(p: *mut Json) {
    let sets: *mut Json = ensure(p, c"layerSets".as_ptr().cast_mut(), ARRAY);
    let mut set: *mut Json = find_id(sets, c"framing-plan".as_ptr().cast_mut());
    if set.is_null() {
        set = push(sets, node(OBJECT));
        setstr(
            set,
            c"id".as_ptr().cast_mut(),
            c"framing-plan".as_ptr().cast_mut(),
        );
        setstr(
            set,
            c"name".as_ptr().cast_mut(),
            c"Framing Plan".as_ptr().cast_mut(),
        );
        let layers: *mut Json = ensure(set, c"overrides".as_ptr().cast_mut(), OBJECT);
        setbool(layers, c"framing".as_ptr().cast_mut(), true);
        setbool(layers, c"framing-labels".as_ptr().cast_mut(), true);
        setbool(layers, c"rooms".as_ptr().cast_mut(), false);
        setbool(layers, c"room-labels".as_ptr().cast_mut(), false);
        setbool(layers, c"objects".as_ptr().cast_mut(), false);
    }
    let layers: *mut Json = ensure(set, c"overrides".as_ptr().cast_mut(), OBJECT);
    if get(layers, c"framing-lines".as_ptr().cast_mut()).is_null() {
        setbool(layers, c"framing-lines".as_ptr().cast_mut(), true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_frames(p: *mut Json, loading: bool) {
    let s: *mut Json = settings(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let mut held: *mut Json = get(p, c"framingRetained".as_ptr().cast_mut());
    if loading {
        ensure_framing_plan(p);
        set_range(
            s,
            c"studSpacing".as_ptr().cast_mut(),
            16.0f64,
            8.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"joistSpacing".as_ptr().cast_mut(),
            16.0f64,
            8.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"rafterSpacing".as_ptr().cast_mut(),
            24.0f64,
            8.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"lookoutSpacing".as_ptr().cast_mut(),
            24.0f64,
            12.0f64,
            48.0f64,
            false,
        );
        set_range(
            s,
            c"topPlates".as_ptr().cast_mut(),
            2.0f64,
            1.0f64,
            3.0f64,
            true,
        );
        set_range(
            s,
            c"bottomPlates".as_ptr().cast_mut(),
            1.0f64,
            1.0f64,
            2.0f64,
            true,
        );
        set_range(
            s,
            c"headerPlies".as_ptr().cast_mut(),
            2.0f64,
            1.0f64,
            4.0f64,
            true,
        );
        set_range(
            s,
            c"roofBeamPlies".as_ptr().cast_mut(),
            2.0f64,
            1.0f64,
            4.0f64,
            true,
        );
        if !held.is_null() && (*held).kind != ARRAY {
            unset(p, c"framingRetained".as_ptr().cast_mut());
            held = null_mut::<Json>();
        }
    }
    {
        let mut i: i32 = count(lines) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(lines, i);
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                    || get(o, c"a".as_ptr().cast_mut()).is_null()
                    || get(o, c"b".as_ptr().cast_mut()).is_null()
                {
                    erase(p, o);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(members) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(members, i);
                let mut m: Timber = zeroed::<Timber>();
                if !read_timber(p, o, &raw mut m)
                    || ((*text(o, c"owner".as_ptr().cast_mut()) as i32) != 0 && m.parent.is_null())
                {
                    erase(p, o);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(held) - 1;
        while i >= 0 {
            if parent_object(p, str(at(held, i))).is_null() {
                remove_at(held, i);
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_transfer(p: *mut Json, from: *mut Json, to: *mut Json, split: bool) {
    if from.is_null() || to.is_null() || from == to {
        return;
    }
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let mut old: [i8; 512] = [0; 512];
    let mut key: [i8; 512] = [0; 512];
    owner_key(&raw mut old as *mut i8, FRAME_WALL, from);
    owner_key(&raw mut key as *mut i8, FRAME_WALL, to);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(members) {
            {
                let o: *mut Json = at(members, i);
                if !is(o, c"owner".as_ptr().cast_mut(), &raw mut old as *mut i8) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if split {
                    let mut a: V = zeroed::<V>();
                    let mut b: V = zeroed::<V>();
                    if !frame_endpoints(o, &raw mut a, &raw mut b) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let center: V = mul(add(a, b), 0.5f64);
                    if dot(
                        sub(center, pt(from, c"b".as_ptr().cast_mut())),
                        unit(vec(from)),
                    ) <= 0.0001f64
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                setstr(o, c"owner".as_ptr().cast_mut(), &raw mut key as *mut i8);
            }
            i += 1;
        }
    }
    if flag(from, c"retainFraming".as_ptr().cast_mut()) {
        setbool(to, c"retainFraming".as_ptr().cast_mut(), true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn build_frame(
    p: *mut Json,
    mask: u32,
    derived: bool,
    level: *mut i8,
) -> HouseFrame {
    let mut f: HouseFrame = zeroed::<HouseFrame>();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let below: *mut Json = at(levels, i - 1);
                if !level.is_null()
                    && !(strcmp(id(l), level) == 0)
                    && (below.is_null() || !(strcmp(id(below), level) == 0))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut faces: Faces = detect(p, id(l));
                if faces.limited {
                    f.limited = true;
                } else {
                    let top: f64 = f.sheathing;
                    let base: f64 = f.subfloor;
                    auto_frame(&raw mut f, p, l, &raw mut faces, i, mask);
                    if (i
                        < ((size_of::<[HouseFramePart0; 256]>() / size_of::<HouseFramePart0>())
                            as i32))
                    {
                        (*(&raw mut f.areas as *mut HouseFramePart0).offset(i as isize)).subfloor =
                            f.subfloor - base;
                        (*(&raw mut f.areas as *mut HouseFramePart0).offset(i as isize))
                            .sheathing = f.sheathing - top;
                    }
                }
                free_faces(&raw mut faces);
                if f.limited {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if !derived {
        let mut n: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < f.n {
                {
                    let m: Timber = *f.items.offset(i as isize);
                    if live_member(p, m.group, m.parent) {
                        (*f.items.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = m;
                    }
                }
                i += 1;
            }
        }
        f.n = n;
        let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle3: while i < count(members) {
                {
                    let o: *mut Json = at(members, i);
                    let mut m: Timber = zeroed::<Timber>();
                    if !read_timber(p, o, &raw mut m) || (mask & (m.group as u32)) == 0 {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    if !m.parent.is_null() && (live_member(p, m.group, m.parent) as i32) != 0 {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    if m.parent.is_null() {
                        drawn_timber(p, &raw mut m, o);
                    }
                    frame_add(&raw mut f, m);
                }
                i += 1;
            }
        }
        {
            let mut j: i32 = 0;
            while j < count(levels) {
                {
                    let l: *mut Json = at(levels, j);
                    if level.is_null() || strcmp(level, id(l)) == 0 {
                        manual_frame(&raw mut f, p, l);
                    }
                }
                j += 1;
            }
        }
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < f.n {
            {
                let m: Timber = *f.items.offset(i as isize);
                if (mask & (m.group as u32)) != 0
                    && (level.is_null() || strcmp(level, id(m.level)) == 0)
                {
                    (*f.items.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = m;
                }
            }
            i += 1;
        }
    }
    f.n = n;
    n = 0;
    {
        let mut i: i32 = 0;
        while i < f.count {
            {
                let t: FrameNote = *f.notes.offset(i as isize);
                if (mask & (t.group as u32)) != 0
                    && (level.is_null() || strcmp(level, id(t.level)) == 0)
                {
                    (*f.notes.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = t;
                } else {
                    free(t.region as *mut c_void);
                }
            }
            i += 1;
        }
    }
    f.count = n;
    return f;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FrameTarget {
    pub parent: *mut Json,
    pub mask: u32,
    pub have: u32,
    pub build: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct FrameSelection {
    pub items: *mut FrameTarget,
    pub n: i32,
}
unsafe extern "C" fn compare_targets(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: usize = (*(a as *mut FrameTarget)).parent as usize;
    let y: usize = (*(b as *mut FrameTarget)).parent as usize;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn find_target(selection: *mut FrameSelection, parent: *mut Json) -> *mut FrameTarget {
    if selection.is_null() || parent.is_null() {
        return null_mut::<FrameTarget>();
    }
    let mut key: FrameTarget = FrameTarget {
        parent: parent,
        ..zeroed()
    };
    return (bsearch(
        &raw mut key as *mut c_void,
        (*selection).items as *mut c_void,
        (*selection).n as usize,
        size_of::<FrameTarget>(),
        compare_targets as *mut c_void,
    ) as *mut FrameTarget);
}

unsafe fn replace_member(
    p: *mut Json,
    group: i32,
    owner: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
    selection: *mut FrameSelection,
) -> bool {
    if ((group as u32) & mask) == 0 || owner.is_null() || (!parent.is_null() && parent != owner) {
        return false;
    }
    if !selection.is_null() {
        let t: *mut FrameTarget = find_target(selection, owner);
        return !t.is_null() && ((*t).build & (group as u32)) != 0;
    }
    return (force as i32) != 0 || !frame_retained(p, group, owner);
}

// Stored members have no dependent geometry. Remove their bindings before
// compacting the array so large rebuilds need only one pass over the members.

unsafe fn discard_members(p: *mut Json, removed: *mut bool) {
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    if members.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(members) {
            if *removed.offset(i as isize) {
                clear_entity_bindings(p, at(members, i));
            }
            i += 1;
        }
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(members) {
            {
                let item: *mut Json = at(members, i);
                if *removed.offset(i as isize) {
                    drop(item);
                } else {
                    (*(*members).child.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = item;
                }
            }
            i += 1;
        }
    }
    (*members).n = n;
}

unsafe fn store_targets(
    p: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
    selection: *mut FrameSelection,
    built: *mut i32,
) -> bool {
    let mut f: HouseFrame = build_frame(p, mask, true, null_mut::<i8>());
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let member_count: i32 = count(members);
    let remove: *mut bool = ((if member_count != 0 {
        resize(
            null_mut::<c_void>(),
            ((member_count as usize) * size_of::<bool>()),
        )
    } else {
        null_mut::<c_void>()
    }) as *mut bool);
    let mut fresh: i32 = 0;
    let mut keep: i32 = 0;
    {
        let mut j: i32 = 0;
        while j < f.n {
            {
                let m: Timber = *f.items.offset(j as isize);
                if replace_member(p, m.group, m.parent, mask, parent, force, selection) {
                    (*f.items.offset({
                        let place = &raw mut fresh;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = m;
                }
            }
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < member_count {
            {
                let key: *mut i8 = text(at(members, i), c"owner".as_ptr().cast_mut());
                let group: i32 = group_id(key);
                (*remove.offset(i as isize)) = ((group as u32) & mask) != 0
                    && (replace_member(
                        p,
                        group,
                        parent_object(p, key),
                        mask,
                        parent,
                        force,
                        selection,
                    ) as i32)
                        != 0;
                if !(*remove.offset(i as isize)) {
                    keep += 1;
                }
            }
            i += 1;
        }
    }
    let mut ok: bool = !f.limited && fresh + keep <= 24000;
    if ok {
        discard_members(p, remove);
        {
            let mut j: i32 = 0;
            while (j < fresh && (ok as i32) != 0) {
                ok = (write_timber(p, f.items.offset(j as isize), null_mut::<Json>())
                    != (null_mut::<c_void>() as *mut Json));
                j += 1;
            }
        }
    }
    if !built.is_null() {
        (*built) = if (ok as i32) != 0 { fresh } else { 0 };
    }
    free(remove as *mut c_void);
    free_frame(&raw mut f);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn store_frame(
    p: *mut Json,
    mask: u32,
    parent: *mut Json,
    force: bool,
) -> bool {
    return store_targets(
        p,
        mask,
        parent,
        force,
        null_mut::<FrameSelection>(),
        null_mut::<i32>(),
    );
}

unsafe fn remove_auto_copies(p: *mut Json, group: i32, parent: *mut Json) {
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    if count(members) == 0 {
        return;
    }
    let remove: *mut bool = (resize(
        null_mut::<c_void>(),
        ((count(members) as usize) * size_of::<bool>()),
    ) as *mut bool);
    {
        let mut j: i32 = 0;
        while j < count(members) {
            {
                let key: *mut i8 = text(at(members, j), c"owner".as_ptr().cast_mut());
                let obj: *mut Json = if group_id(key) == group {
                    parent_object(p, key)
                } else {
                    null_mut::<Json>()
                };
                (*remove.offset(j as isize)) = !obj.is_null()
                    && (parent.is_null() || parent == obj)
                    && !frame_retained(p, group, obj);
            }
            j += 1;
        }
    }
    discard_members(p, remove);
    free(remove as *mut c_void);
}

unsafe fn set_retained(p: *mut Json, group: i32, parent: *mut Json, retain: bool) -> bool {
    let mut key: [i8; 512] = [0; 512];
    owner_key(&raw mut key as *mut i8, group, parent);
    if group == FRAME_WALL {
        if retain {
            setbool(parent, c"retainFraming".as_ptr().cast_mut(), true);
        } else {
            unset(parent, c"retainFraming".as_ptr().cast_mut());
        }
    } else {
        let a: *mut Json = ensure(p, c"framingRetained".as_ptr().cast_mut(), ARRAY);
        if a.is_null() {
            return false;
        }
        {
            let mut i: i32 = count(a) - 1;
            while i >= 0 {
                if strcmp(str(at(a, i)), &raw mut key as *mut i8) == 0 {
                    remove_at(a, i);
                }
                i -= 1;
            }
        }
        if retain {
            push(a, string_value(&raw mut key as *mut i8));
        } else if count(a) == 0 {
            unset(p, c"framingRetained".as_ptr().cast_mut());
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn retain_frame(
    p: *mut Json,
    group: i32,
    parent: *mut Json,
    retain: bool,
) -> bool {
    if parent.is_null() || group == FRAME_OTHER {
        return false;
    }
    let mut key: [i8; 512] = [0; 512];
    owner_key(&raw mut key as *mut i8, group, parent);
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    let mut found: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(members) {
            if is(
                at(members, i),
                c"owner".as_ptr().cast_mut(),
                &raw mut key as *mut i8,
            ) {
                found = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if (retain as i32) != 0 && !found && !store_frame(p, group as u32, parent, true) {
        return false;
    }
    if !set_retained(p, group, parent, retain) {
        return false;
    }
    if !retain && (frame_auto(p, group) as i32) != 0 {
        remove_auto_copies(p, group, parent);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn retain_timber(p: *mut Json, m: *mut Timber) -> *mut Json {
    if !(*m).source.is_null() {
        return (*m).source;
    }
    if (*m).parent.is_null() || !retain_frame(p, (*m).group, (*m).parent, true) {
        return null_mut::<Json>();
    }
    let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(members) {
            {
                let o: *mut Json = at(members, i);
                let mut t: Timber = zeroed::<Timber>();
                if !is(o, c"role".as_ptr().cast_mut(), (*m).role)
                    || !read_timber(p, o, &raw mut t)
                    || t.parent != (*m).parent
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V3 = plus(t.a, times((*m).a, -1i32 as f64));
                let b: V3 = plus(t.b, times((*m).b, -1i32 as f64));
                if dot3(a, a) + dot3(b, b) < 1e-05f64 {
                    return o;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn timber_corners(m: *mut Timber, q: *mut V3) {
    let axis: V3 = normalized(plus((*m).b, times((*m).a, -1i32 as f64)));
    let mut depth: V3 = normalized((*m).axis);
    let mut w: V3 = normalized(normal3(axis, depth));
    if dot3(w, w) < 0.25f64 {
        let ref_: V3 = if fabs(axis.y) < 0.9f64 {
            V3 {
                x: 0.0f64,
                y: 1.0f64,
                z: 0.0f64,
            }
        } else {
            V3 {
                x: 1.0f64,
                y: 0.0f64,
                z: 0.0f64,
            }
        };
        w = normalized(normal3(axis, ref_));
        depth = normalized(normal3(w, axis));
    }
    let h: V3 = normalized(V3 {
        x: axis.x,
        y: 0.0f64,
        z: axis.z,
    });
    let c: f64 = dot3(h, axis);
    {
        let mut i: i32 = 0;
        while i < 8 {
            {
                let mut delta: V3 = plus(
                    times(
                        w,
                        (if (i & 2) != 0 { 0.5f64 } else { (-0.5f64) }) * (*m).width,
                    ),
                    times(
                        depth,
                        (if (i & 1) != 0 { 0.5f64 } else { (-0.5f64) }) * (*m).depth,
                    ),
                );
                if ((*m).plumb as i32) != 0 && c > 0.05f64 {
                    delta = plus(delta, times(axis, (-dot3(delta, h)) / c));
                }
                (*q.offset(i as isize)) = plus(if (i & 4) != 0 { (*m).b } else { (*m).a }, delta);
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn compare_vec(lhs: *mut c_void, rhs: *mut c_void) -> i32 {
    let a: V = *(lhs as *mut V);
    let b: V = *(rhs as *mut V);
    if a.x != b.x {
        return if a.x > b.x { 1 } else { (-1i32) };
    }
    return (((a.y > b.y) as i32) - ((a.y < b.y) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn timber_outline(m: *mut Timber, q: *mut V) -> i32 {
    let mut corners: [V3; 8] = [zeroed::<V3>(); 8];
    let mut pts: [V; 8] = [zeroed::<V>(); 8];
    let mut hull: [V; 18] = [zeroed::<V>(); 18];
    timber_corners(m, &raw mut corners as *mut V3);
    {
        let mut i: i32 = 0;
        while i < 8 {
            (*(&raw mut pts as *mut V).offset(i as isize)) = v(
                (*(&raw mut corners as *mut V3).offset(i as isize)).x,
                (*(&raw mut corners as *mut V3).offset(i as isize)).z,
            );
            i += 1;
        }
    }
    qsort(
        (&raw mut pts as *mut V) as *mut c_void,
        8usize,
        size_of::<V>(),
        compare_vec as *mut c_void,
    );
    let mut n: i32 = 0;
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let start: i32 = n;
                {
                    let mut j: i32 = 0;
                    while j < 8 {
                        {
                            let x: V = *(&raw mut pts as *mut V)
                                .offset((if k != 0 { (7 - j) } else { j }) as isize);
                            while (n >= start + 2
                                && cross(
                                    sub(
                                        *(&raw mut hull as *mut V).offset((n - 1) as isize),
                                        *(&raw mut hull as *mut V).offset((n - 2) as isize),
                                    ),
                                    sub(x, *(&raw mut hull as *mut V).offset((n - 2) as isize)),
                                ) < 1e-09f64)
                            {
                                n -= 1;
                            }
                            (*(&raw mut hull as *mut V).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = x;
                        }
                        j += 1;
                    }
                }
                n -= 1;
            }
            k += 1;
        }
    }
    if n > 8 {
        return 0;
    }
    memcpy(
        q as *mut c_void,
        (&raw mut hull as *mut V) as *mut c_void,
        (size_of::<V>() * (n as usize)),
    );
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn frame_plan_member(m: *mut Timber) -> bool {
    if !(*m).source.is_null() && !get((*m).source, c"g".as_ptr().cast_mut()).is_null() {
        return true;
    }
    if strcmp((*m).role, c"truss-web".as_ptr().cast_mut()) == 0
        || (!(*m).chord.is_null()
            && strcmp((*m).chord, c"bottom".as_ptr().cast_mut()) == 0
            && (*m).group == FRAME_ROOF)
    {
        return false;
    }
    return (*m).group != FRAME_WALL
        || strcmp((*m).role, c"stud".as_ptr().cast_mut()) == 0
        || strcmp((*m).role, c"end-stud".as_ptr().cast_mut()) == 0
        || strcmp((*m).role, c"corner-stud".as_ptr().cast_mut()) == 0
        || strcmp((*m).role, c"king".as_ptr().cast_mut()) == 0
        || strcmp((*m).role, c"jack".as_ptr().cast_mut()) == 0
        || strcmp((*m).role, c"header".as_ptr().cast_mut()) == 0;
}

#[no_mangle]
pub unsafe extern "C" fn frame_visible(p: *mut Json, m: *mut Timber, plan_view: bool) -> bool {
    if !(*m).source.is_null() && !object_layer(p, (*m).source, null_mut::<i8>()).is_null() {
        return object_visible(p, (*m).source, c"framing".as_ptr().cast_mut(), !plan_view);
    }
    return !plan_view || (visible(p, c"framing".as_ptr().cast_mut(), false) as i32) != 0;
}

unsafe fn wood_block(s: *mut Scene, m: *mut Timber, color0: u32) {
    (*s).cut_index += 1;
    static mut faces: [[i32; 4]; 6] = unsafe {
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [1, 3, 7, 5],
            [0, 4, 6, 2],
        ]
    };
    let mut q: [V3; 8] = [zeroed::<V3>(); 8];
    timber_corners(m, &raw mut q as *mut V3);
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[i32; 4]; 6]>() / size_of::<[i32; 4]>()) as i32)) {
            {
                let r: *mut i32 = (&raw mut faces as *mut [i32; 4]).offset(i as isize) as *mut i32;
                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                    (*s).triangle,
                )(
                    (*s).user,
                    *(&raw mut q as *mut V3).offset(*r.offset(0isize) as isize),
                    *(&raw mut q as *mut V3).offset(*r.offset(1isize) as isize),
                    *(&raw mut q as *mut V3).offset(*r.offset(2isize) as isize),
                    color0,
                );
                transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                    (*s).triangle,
                )(
                    (*s).user,
                    *(&raw mut q as *mut V3).offset(*r.offset(2isize) as isize),
                    *(&raw mut q as *mut V3).offset(*r.offset(3isize) as isize),
                    *(&raw mut q as *mut V3).offset(*r.offset(0isize) as isize),
                    color0,
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn framing_model(s: *mut Scene) {
    let before: bool = (*s).section_solid;
    (*s).section_solid = true;
    let mut f: HouseFrame = build_frame(
        (*s).plan,
        (if ((*s).omit_roofs as i32) != 0 {
            (FRAME_EVERY & (!FRAME_ROOF))
        } else {
            FRAME_EVERY
        }) as u32,
        false,
        (*s).only_level,
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < f.n {
            {
                let mut m: Timber = *f.items.offset(i as isize);
                if !(*s).top_level.is_null()
                    && num(m.level, c"elevation".as_ptr().cast_mut())
                        > num((*s).top_level, c"elevation".as_ptr().cast_mut())
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !frame_visible((*s).plan, &raw mut m, false) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !(*s).part.is_null() {
                    transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(*mut c_void, *mut Json, *mut Json, *mut i8),
                    >((*s).part)(
                        (*s).user,
                        m.level,
                        null_mut::<Json>(),
                        if m.group == FRAME_ROOF {
                            c"roof-framing".as_ptr().cast_mut()
                        } else {
                            c"framing".as_ptr().cast_mut()
                        },
                    );
                }
                if !(*s).drawing_member.is_null() {
                    (*(*s).drawing_member) = &raw mut m;
                }
                let color0: u32 = (if m.group == FRAME_FLOOR {
                    13609598
                } else {
                    (if m.group == FRAME_CEILING {
                        14860694
                    } else {
                        (if m.group == FRAME_ROOF {
                            13673846
                        } else {
                            (if m.group == FRAME_WALL {
                                14727047
                            } else {
                                13079650
                            })
                        })
                    })
                }) as u32;
                if !m.size.is_null() && (*m.size.offset(0isize) as i32) == 73 && m.depth > 4.0f64 {
                    let mut part: Timber = m;
                    part.width = 0.375f64;
                    part.depth = m.depth - 3.0f64;
                    wood_block(s, &raw mut part, 11635298u32);
                    {
                        let mut j: i32 = -1i32;
                        while j <= 1 {
                            {
                                let shift: V3 = times(
                                    normalized(m.axis),
                                    (j as f64) * (m.depth * 0.5f64 - 0.75f64),
                                );
                                part.a = plus(m.a, shift);
                                part.b = plus(m.b, shift);
                                part.width = m.width;
                                part.depth = 1.5f64;
                                wood_block(s, &raw mut part, color0);
                            }
                            j += 2;
                        }
                    }
                } else {
                    wood_block(s, &raw mut m, color0);
                }
                if !(*s).drawing_member.is_null() {
                    (*(*s).drawing_member) = null_mut::<Timber>();
                }
            }
            i += 1;
        }
    }
    free_frame(&raw mut f);
    (*s).section_solid = before;
}

#[no_mangle]
pub unsafe extern "C" fn frame_overlay(enable: bool) {
    static mut previous: [i8; 512] = unsafe { [0; 512] };
    let p: *mut Json = plan();
    if (enable as i32)
        == (is(
            p,
            c"activeLayerSet".as_ptr().cast_mut(),
            c"framing-plan".as_ptr().cast_mut(),
        ) as i32)
    {
        return;
    }
    if enable {
        ensure_framing_plan(p);
        snprintf(
            &raw mut previous as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s".as_ptr().cast_mut(),
            text(p, c"activeLayerSet".as_ptr().cast_mut()),
        );
        setstr(
            p,
            c"activeLayerSet".as_ptr().cast_mut(),
            c"framing-plan".as_ptr().cast_mut(),
        );
    } else {
        let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
        let mut old: *mut Json = find_id(sets, &raw mut previous as *mut i8);
        {
            let mut i: i32 = 0;
            while i < count(sets) {
                if old.is_null()
                    && !is(
                        at(sets, i),
                        c"id".as_ptr().cast_mut(),
                        c"framing-plan".as_ptr().cast_mut(),
                    )
                {
                    old = at(sets, i);
                }
                i += 1;
            }
        }
        if !old.is_null() {
            setstr(p, c"activeLayerSet".as_ptr().cast_mut(), id(old));
        }
    }
}

unsafe fn show_framing_layer() {
    let over: *mut Json = visibility(plan(), false);
    setbool(over, c"framing".as_ptr().cast_mut(), true);
    setbool(over, c"framing-lines".as_ptr().cast_mut(), true);
}

#[no_mangle]
pub unsafe extern "C" fn frame_line_kind(cmd: i32) -> *mut i8 {
    'cases1: {
        match cmd {
            FRAME_BLOCK => {
                return c"blocking".as_ptr().cast_mut();
            }
            FRAME_BEARING => {
                return c"bearing-line".as_ptr().cast_mut();
            }
            FRAME_DIRECTION => {
                return c"joist-direction".as_ptr().cast_mut();
            }
            FRAME_TRUSS => {
                return c"roof-truss".as_ptr().cast_mut();
            }
            FRAME_FLOOR_TRUSS => {
                return c"floor-truss".as_ptr().cast_mut();
            }
            FRAME_GIRDER => {
                return c"girder-truss".as_ptr().cast_mut();
            }
            FRAME_REF => {
                return c"reference-marker".as_ptr().cast_mut();
            }
            _ => {
                return null_mut::<i8>();
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn framing_line_layer(line: *mut Json) -> *mut i8 {
    return if (is(
        line,
        c"kind".as_ptr().cast_mut(),
        c"bearing-line".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            line,
            c"kind".as_ptr().cast_mut(),
            c"joist-direction".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            line,
            c"kind".as_ptr().cast_mut(),
            c"reference-marker".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        c"framing-lines".as_ptr().cast_mut()
    } else {
        c"framing".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn frame_draw(a: V, b: V) -> bool {
    let kind: i32 = app.variant;
    if kind < FRAME_JOIST || kind > FRAME_REF {
        return false;
    }
    if kind != FRAME_REF && dist(a, b) < 6.0f64 {
        return true;
    }
    let p: *mut Json = plan();
    let name: *mut i8 = frame_line_kind(kind);
    if !name.is_null() {
        let mut line: *mut Json = null_mut::<Json>();
        let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
        if kind == FRAME_REF {
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(lines) {
                    if (is(at(lines, i), c"kind".as_ptr().cast_mut(), name) as i32) != 0
                        && (is(at(lines, i), c"levelId".as_ptr().cast_mut(), level_id()) as i32)
                            != 0
                    {
                        line = at(lines, i);
                        break 'cycle1;
                    }
                    i += 1;
                }
            }
        }
        if line.is_null() {
            line = create(p, c"framingLines".as_ptr().cast_mut(), level_id());
        }
        setstr(line, c"kind".as_ptr().cast_mut(), name);
        setpt(line, c"a".as_ptr().cast_mut(), a);
        setpt(line, c"b".as_ptr().cast_mut(), b);
        if kind == FRAME_GIRDER {
            setnum(line, c"plies".as_ptr().cast_mut(), 2.0f64);
        }
        setbool(
            visibility(p, false),
            c"framing-lines".as_ptr().cast_mut(),
            true,
        );
    } else if draw_member(p, floor_data(), kind, a, b).is_null() {
        notice(if kind == FRAME_BEAM || kind == FRAME_RAFTER {
            wide_ptr!("Draw the member within a roof plane.")
        } else {
            wide_ptr!("The plan cannot store another framing member.")
        });
        return true;
    }
    if kind != FRAME_REF && kind != FRAME_DIRECTION && kind != FRAME_BEARING {
        show_framing_layer();
    }
    changed(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn frame_click(pos: V) -> bool {
    return app.variant == FRAME_REF && (frame_draw(pos, pos) as i32) != 0;
}

/* Turning off auto rebuild captures the current model for every owner.
Subsequent one-time builds may target just one floor or ceiling. */

#[no_mangle]
pub unsafe extern "C" fn configure_framing(
    p: *mut Json,
    changes: *mut Json,
    once: *mut Json,
) -> bool {
    let mut was: u32 = 0u32;
    let mut all: u32 = 0u32;
    {
        let mut group: i32 = 1;
        while group <= FRAME_ROOF {
            if frame_auto(p, group) {
                was |= group as u32;
            }
            group *= 2;
        }
    }
    if !changes.is_null() {
        merge_fields(settings(p), changes);
    }
    {
        let mut group: i32 = 1;
        'cycle2: while group <= FRAME_ROOF {
            {
                if frame_auto(p, group) {
                    if (was & (group as u32)) == 0 {
                        remove_auto_copies(p, group, null_mut::<Json>());
                    }
                    {
                        group *= 2;
                        continue 'cycle2;
                    }
                }
                let name: *mut i8 = frame_group(group);
                if (was & (group as u32)) != 0 {
                    all |= group as u32;
                    {
                        group *= 2;
                        continue 'cycle2;
                    }
                }
                if !flag(once, name) {
                    {
                        group *= 2;
                        continue 'cycle2;
                    }
                }
                let where_: *mut i8 = if group == FRAME_FLOOR {
                    text(once, c"floorLevel".as_ptr().cast_mut())
                } else {
                    (if group == FRAME_CEILING {
                        text(once, c"ceilingLevel".as_ptr().cast_mut())
                    } else {
                        c"".as_ptr().cast_mut()
                    })
                };
                if (*where_) == 0 || strcmp(where_, c"all".as_ptr().cast_mut()) == 0 {
                    all |= group as u32;
                } else {
                    let l: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), where_);
                    if l.is_null() || !store_frame(p, group as u32, l, false) {
                        return false;
                    }
                }
            }
            group *= 2;
        }
    }
    return (all == 0 || (store_frame(p, all, null_mut::<Json>(), false) as i32) != 0);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FrameEdit {
    pub levels: *mut Json,
    pub member_count: [i8; 96],
    pub stored: [i8; 112],
}
unsafe extern "C" fn edit_framing(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut FrameEdit = context as *mut FrameEdit;
    let s: *mut Json = settings(plan());
    let mut groups: [*mut i8; 4] = [
        c"wall".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
        c"roof".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut automatic: [i8; 64] = [0; 64];
                let mut once: [i8; 64] = [0; 64];
                let mut level: [i8; 64] = [0; 64];
                snprintf(
                    &raw mut automatic as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"framingAuto.%s".as_ptr().cast_mut(),
                    *(&raw mut groups as *mut *mut i8).offset(i as isize),
                );
                snprintf(
                    &raw mut once as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"_once.%s".as_ptr().cast_mut(),
                    *(&raw mut groups as *mut *mut i8).offset(i as isize),
                );
                snprintf(
                    &raw mut level as *mut i8,
                    size_of::<[i8; 64]>(),
                    c"_once.%sLevel".as_ptr().cast_mut(),
                    *(&raw mut groups as *mut *mut i8).offset(i as isize),
                );
                let enabled: bool = !option(
                    changes,
                    &raw mut automatic as *mut i8,
                    option(
                        get(s, c"framingAuto".as_ptr().cast_mut()),
                        *(&raw mut groups as *mut *mut i8).offset(i as isize),
                        true,
                    ),
                );
                enable_inspector_field(h, &raw mut once as *mut i8, enabled);
                if i == 1 || i == 2 {
                    enable_inspector_field(
                        h,
                        &raw mut level as *mut i8,
                        (enabled as i32) != 0
                            && (flag(changes, &raw mut once as *mut i8) as i32) != 0,
                    );
                }
            }
            i += 1;
        }
    }
    enable_inspector_field(
        h,
        c"lookoutSpacing".as_ptr().cast_mut(),
        option(
            changes,
            c"lookouts".as_ptr().cast_mut(),
            option(s, c"lookouts".as_ptr().cast_mut(), true),
        ),
    );
    if flag(changes, c"_headers".as_ptr().cast_mut()) {
        let mut table: *mut Json = get(changes, c"headerTable".as_ptr().cast_mut());
        table = header_table(
            h,
            if !table.is_null() {
                table
            } else {
                get(s, c"headerTable".as_ptr().cast_mut())
            },
        );
        if !table.is_null() {
            put(changes, c"headerTable".as_ptr().cast_mut(), table);
        }
    }
    if flag(changes, c"_editLevel".as_ptr().cast_mut()) {
        let l: *mut Json = if !get(changes, c"_floor".as_ptr().cast_mut()).is_null() {
            find_id(
                get(plan(), c"levels".as_ptr().cast_mut()),
                text(changes, c"_floor".as_ptr().cast_mut()),
            )
        } else {
            floor_data()
        };
        if l.is_null() {
            return;
        }
        let prior: *mut Json = get((*d).levels, id(l));
        let temp: *mut Json = copy(s);
        {
            let mut i: i32 = 0;
            while i < count(changes) {
                {
                    let v0: *mut Json = at(changes, i);
                    if (*(*v0).key as i32) != 95 {
                        assign_property(temp, (*v0).key, copy(v0));
                    }
                }
                i += 1;
            }
        }
        let result: *mut Json = level_settings(
            h,
            l,
            temp,
            if !prior.is_null() {
                prior
            } else {
                get(l, c"framing".as_ptr().cast_mut())
            },
        );
        if !result.is_null() {
            put((*d).levels, id(l), result);
        }
        drop(temp);
    }
}

unsafe fn apply_level_framing(l: *mut Json, result: *mut Json) {
    if count(result) != 0 {
        put(l, c"framing".as_ptr().cast_mut(), copy(result));
    } else {
        unset(l, c"framing".as_ptr().cast_mut());
    }
}

unsafe fn framing_defaults() {
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let draft: *mut Json = copy(s);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let choices: *mut Json = node(ARRAY);
    let floors: *mut Json = node(ARRAY);
    let mut d: FrameEdit = FrameEdit {
        levels: node(OBJECT),
        ..zeroed()
    };
    setstr(
        list_row(choices, c"All floors".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"all".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                setstr(
                    list_row(
                        choices,
                        text(l, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(l),
                );
                setstr(
                    list_row(
                        floors,
                        text(l, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(l),
                );
            }
            i += 1;
        }
    }
    setstr(draft, c"_floor".as_ptr().cast_mut(), level_id());
    if !visiting_specs() {
        let mut frame: HouseFrame = build_frame(p, FRAME_EVERY as u32, false, null_mut::<i8>());
        let mut frozen: i32 = 0;
        let mut drawn: i32 = 0;
        let stored: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(stored) {
                {
                    if (*text(at(stored, i), c"owner".as_ptr().cast_mut())) != 0 {
                        frozen += 1;
                    } else {
                        drawn += 1;
                    }
                }
                i += 1;
            }
        }
        snprintf(
            &raw mut d.member_count as *mut i8,
            size_of::<[i8; 96]>(),
            c"%d%s".as_ptr().cast_mut(),
            frame.n,
            if (frame.limited as i32) != 0 {
                c" (partial)".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
        snprintf(
            &raw mut d.stored as *mut i8,
            size_of::<[i8; 112]>(),
            c"%d built or retained, %d drawn".as_ptr().cast_mut(),
            frozen,
            drawn,
        );
        free_frame(&raw mut frame);
    }
    let mut fields: [Setting; 46] = [
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.wall".as_ptr().cast_mut(),
            label: wide_ptr!("Wall framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"framingAuto.roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof framing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Current members"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut d.member_count as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_stored".as_ptr().cast_mut(),
            label: wide_ptr!("Stored members"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut d.stored as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: floors,
        },
        Setting {
            page: wide_ptr!("Automatic rebuild"),
            path: c"_editLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Floor and ceiling"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Edit Framing...".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.info".as_ptr().cast_mut(),
            label: wide_ptr!("Applies to"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Framing with automatic rebuild off".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.wall".as_ptr().cast_mut(),
            label: wide_ptr!("Wall framing"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.floor".as_ptr().cast_mut(),
            label: wide_ptr!("Floor framing"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.floorLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.ceiling".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling framing"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.ceilingLevel".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Build framing once"),
            path: c"_once.roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof framing"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"studSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Stud spacing"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 8.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"exteriorStudSize".as_ptr().cast_mut(),
            label: wide_ptr!("Exterior studs"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"interiorStudSize".as_ptr().cast_mut(),
            label: wide_ptr!("Interior studs"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"topPlates".as_ptr().cast_mut(),
            label: wide_ptr!("Top plates"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 3.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"bottomPlates".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom plates"),
            type_: INTEGER,
            initial: 1.0f64,
            min: 1.0f64,
            max: 2.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"headerPlies".as_ptr().cast_mut(),
            label: wide_ptr!("Header plies"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Walls"),
            path: c"_headers".as_ptr().cast_mut(),
            label: wide_ptr!("Opening widths"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Header Sizes...".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallCorners".as_ptr().cast_mut(),
            label: wide_ptr!("Corners"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"standard=Standard (3 studs)|reduced=Reduced (2 studs)"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallIntersections".as_ptr().cast_mut(),
            label: wide_ptr!("Intersections"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"standard=Standard (3 studs)|reduced=Reduced (2 studs)"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallBlockingExt".as_ptr().cast_mut(),
            label: wide_ptr!("Exterior blocking"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Connections"),
            path: c"wallBlockingInt".as_ptr().cast_mut(),
            label: wide_ptr!("Interior blocking"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"frameFirstFloor".as_ptr().cast_mut(),
            label: wide_ptr!("Frame first floor"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|yes=Yes|no=No".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"joistSize".as_ptr().cast_mut(),
            label: wide_ptr!("Floor joists"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"ceilingJoistSize".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling joists"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"joistSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Joist spacing"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 8.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"bearJoists".as_ptr().cast_mut(),
            label: wide_ptr!("At supports"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lap=Lap 8 inches|butt=Butt ends".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"floorFramingRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"rimJoists".as_ptr().cast_mut(),
            label: wide_ptr!("Rim joists"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floors and ceilings"),
            path: c"midspanBlocking".as_ptr().cast_mut(),
            label: wide_ptr!("Midspan blocking"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"rafterSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter spacing"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 8.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"trussChord".as_ptr().cast_mut(),
            label: wide_ptr!("Truss chords"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"roofFramingRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"collarTies".as_ptr().cast_mut(),
            label: wide_ptr!("Collar ties"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"ridgeBoard".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge board"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"subfascia".as_ptr().cast_mut(),
            label: wide_ptr!("Subfascia"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"lookouts".as_ptr().cast_mut(),
            label: wide_ptr!("Lookouts"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Roof"),
            path: c"lookoutSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Lookout spacing"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 12.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"generalFramingSize".as_ptr().cast_mut(),
            label: wide_ptr!("General framing"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"roofBeamSize".as_ptr().cast_mut(),
            label: wide_ptr!("Roof beam"),
            type_: CHOICE,
            initial: 4.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"roofBeamPlies".as_ptr().cast_mut(),
            label: wide_ptr!("Roof beam plies"),
            type_: INTEGER,
            initial: 2.0f64,
            min: 1.0f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Drawn members"),
            path: c"blockingStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Blocking pattern"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"inline=In line|stagger=Staggered".as_ptr().cast_mut(),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector { title: wide_ptr!("Build Framing"), target: draft, fields:   &raw mut fields  as *mut Setting , count: ((size_of::<[Setting; 46]>() / size_of::<Setting>()) as i32), context:   &raw mut d  as *mut c_void , on_edit:  edit_framing as *mut c_void , help: wide_ptr!("Choose which parts to rebuild automatically as you work. Use a one-time build to replace framing on demand. Retain Framing protects edited assemblies.\n\nJoists normally span the shorter distance between supports. Draw a Joist Direction line to set their direction."), ..zeroed() };
    if inspect_settings(&raw mut ui) {
        let once: *mut Json = copy(get(draft, c"_once".as_ptr().cast_mut()));
        unset(draft, c"_once".as_ptr().cast_mut());
        unset(draft, c"_floor".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(d.levels) {
                {
                    let result: *mut Json = at(d.levels, i);
                    apply_level_framing(find_id(levels, (*result).key), result);
                }
                i += 1;
            }
        }
        select_one(null_mut::<Json>());
        let ok: bool = configure_framing(p, draft, once);
        if (ok as i32) != 0 && count(once) != 0 && !visiting_specs() {
            let mut built: bool = false;
            let stored: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                'cycle4: while i < count(stored) {
                    {
                        let owner: *mut i8 = text(at(stored, i), c"owner".as_ptr().cast_mut());
                        let group: i32 = group_id(owner);
                        if group >= FRAME_OTHER
                            || !flag(once, frame_group(group))
                            || (frame_auto(p, group) as i32) != 0
                        {
                            {
                                i += 1;
                                continue 'cycle4;
                            }
                        }
                        let parent: *mut Json = parent_object(p, owner);
                        if !parent.is_null() && !frame_retained(p, group, parent) {
                            let which: *mut i8 = if group == FRAME_FLOOR {
                                text(once, c"floorLevel".as_ptr().cast_mut())
                            } else {
                                (if group == FRAME_CEILING {
                                    text(once, c"ceilingLevel".as_ptr().cast_mut())
                                } else {
                                    c"".as_ptr().cast_mut()
                                })
                            };
                            if (*which) == 0
                                || strcmp(which, c"all".as_ptr().cast_mut()) == 0
                                || strcmp(which, id(parent)) == 0
                            {
                                built = true;
                                break 'cycle4;
                            }
                        }
                    }
                    i += 1;
                }
            }
            let three: bool = app.view != PLAN_VIEW;
            if (built as i32) != 0
                && !visible(p, c"framing".as_ptr().cast_mut(), three)
                && native_prompt(
                    app.main,
                    wide_ptr!("Framing is hidden in this view. Turn on the framing layers?"),
                    wide_ptr!("Build Framing"),
                    (4 | 32) as u32,
                ) == 6
            {
                if three {
                    setbool(
                        ensure(p, c"layers3d".as_ptr().cast_mut(), OBJECT),
                        c"framing".as_ptr().cast_mut(),
                        true,
                    );
                } else {
                    frame_overlay(true);
                }
            }
        }
        changed(ok);
        drop(once);
    }
    drop(d.levels);
    drop(draft);
    drop(floors);
    drop(choices);
}

unsafe fn level_settings(
    owner: *mut c_void,
    l: *mut Json,
    s: *mut Json,
    prior: *mut Json,
) -> *mut Json {
    let mut draft: *mut Json = if !prior.is_null() && (*prior).kind == OBJECT {
        copy(prior)
    } else {
        node(OBJECT)
    };
    let defaults: *mut Json = node(OBJECT);
    let mut source: [*mut i8; 4] = [
        c"joistSize".as_ptr().cast_mut(),
        c"ceilingJoistSize".as_ptr().cast_mut(),
        c"bearJoists".as_ptr().cast_mut(),
        c"bearJoists".as_ptr().cast_mut(),
    ];
    let mut keys: [*mut i8; 4] = [
        c"floorSize".as_ptr().cast_mut(),
        c"ceilingSize".as_ptr().cast_mut(),
        c"floorBear".as_ptr().cast_mut(),
        c"ceilingBear".as_ptr().cast_mut(),
    ];
    let mut fallback: [*mut i8; 4] = [
        c"auto".as_ptr().cast_mut(),
        c"2x6".as_ptr().cast_mut(),
        c"lap".as_ptr().cast_mut(),
        c"lap".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            setstr(
                defaults,
                *(&raw mut keys as *mut *mut i8).offset(i as isize),
                if (*text(s, *(&raw mut source as *mut *mut i8).offset(i as isize)) as i32) != 0 {
                    text(s, *(&raw mut source as *mut *mut i8).offset(i as isize))
                } else {
                    (*(&raw mut fallback as *mut *mut i8).offset(i as isize))
                },
            );
            i += 1;
        }
    }
    let mut description: [i8; 128] = [0; 128];
    let mut depth: [i8; 64] = [0; 64];
    plan_length(
        &raw mut depth as *mut i8,
        number(l, c"floorThickness".as_ptr().cast_mut(), 12.0f64),
        plan(),
    );
    let auto_size: *mut Lumber = automatic_joist(l);
    snprintf(
        &raw mut description as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s, automatic %s".as_ptr().cast_mut(),
        &raw mut depth as *mut i8,
        stock_label(auto_size),
    );
    let mut fields: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorSize".as_ptr().cast_mut(),
            label: wide_ptr!("Joists"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: POSITIVE,
            initial: number(s, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
            min: 8.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorBear".as_ptr().cast_mut(),
            label: wide_ptr!("At supports"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lap=Lap 8 inches|butt=Butt ends".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            initial: flag(s, c"floorFramingRef".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"rims".as_ptr().cast_mut(),
            label: wide_ptr!("Rim joists"),
            type_: CHECK_BOX,
            initial: option(s, c"rimJoists".as_ptr().cast_mut(), true) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"blocking".as_ptr().cast_mut(),
            label: wide_ptr!("Midspan blocking"),
            type_: CHECK_BOX,
            initial: option(s, c"midspanBlocking".as_ptr().cast_mut(), true) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"_structure".as_ptr().cast_mut(),
            label: wide_ptr!("Floor structure"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut description as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingSize".as_ptr().cast_mut(),
            label: wide_ptr!("Joists"),
            type_: CHOICE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingSpacing".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: POSITIVE,
            initial: number(s, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
            min: 8.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingBear".as_ptr().cast_mut(),
            label: wide_ptr!("At supports"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lap=Lap 8 inches|butt=Butt ends".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Ceiling"),
            path: c"ceilingRef".as_ptr().cast_mut(),
            label: wide_ptr!("Use reference marker"),
            type_: CHECK_BOX,
            initial: flag(s, c"floorFramingRef".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Reset"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Use plan defaults"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut caption: [u16; 256] = [0; 256];
    let mut name: [u16; 160] = [0; 160];
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
        text(l, c"name".as_ptr().cast_mut()),
    );
    swprintf(
        &raw mut caption as *mut u16,
        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Framing on This Floor (%ls)"),
        &raw mut name as *mut u16,
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut caption as *mut u16,
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        owner: owner,
        defaults: defaults,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if !ok || (flag(draft, c"reset".as_ptr().cast_mut()) as i32) != 0 {
        drop(draft);
        draft = (if (ok as i32) != 0 {
            node(OBJECT)
        } else {
            null_mut::<Json>()
        });
    } else {
        unset(draft, c"reset".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
                {
                    let f: *mut Setting = (&raw mut fields as *mut Setting).offset(i as isize);
                    let v0: *mut Json = get(draft, (*f).path);
                    if v0.is_null() || (*f).type_ == READ_FIELD {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let inherited: bool = (if (*f).type_ == CHOICE {
                        (is(defaults, (*f).path, str(v0)) as i32)
                    } else {
                        (((*v0).number == (*f).initial) as i32)
                    }) != 0;
                    if inherited {
                        unset(draft, (*f).path);
                    }
                }
                i += 1;
            }
        }
    }
    drop(defaults);
    return draft;
}

unsafe fn level_framing() {
    let l: *mut Json = floor_data();
    let result: *mut Json = level_settings(
        app.main,
        l,
        settings(plan()),
        get(l, c"framing".as_ptr().cast_mut()),
    );
    if !result.is_null() {
        apply_level_framing(l, result);
        drop(result);
        changed(true);
    }
}

unsafe fn default_headers() -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let mut limits: [i32; 4] = [36, 48, 72, 9999];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[i32; 4]>() / size_of::<i32>()) as i32)) {
            {
                let r: *mut Json = push(rows, node(OBJECT));
                setnum(
                    r,
                    c"upTo".as_ptr().cast_mut(),
                    *(&raw mut limits as *mut i32).offset(i as isize) as f64,
                );
                setstr(
                    r,
                    c"size".as_ptr().cast_mut(),
                    (*(&raw mut sizes as *mut Lumber).offset((i + 2) as isize)).size,
                );
            }
            i += 1;
        }
    }
    return rows;
}

const HEADER_ROWS: i32 = 512;
#[repr(C)]
#[derive(Copy, Clone)]
struct HeaderEdit {
    pub table: *mut Json,
    pub h: *mut c_void,
    pub grid: *mut c_void,
    pub layout: DialogLayout,
    pub loading: bool,
}
unsafe fn header_columns(grid: *mut c_void) {
    let mut titles: [*mut u16; 3] = [
        wide_ptr!("Opening width"),
        wide_ptr!("Header"),
        wide_ptr!("Openings"),
    ];
    let mut widths: [i32; 3] = [47, 31, 22];
    fit_report_columns(
        grid,
        &raw mut titles as *mut *mut u16,
        &raw mut widths as *mut i32,
        ((size_of::<[i32; 3]>() / size_of::<i32>()) as i32),
    );
}

unsafe fn header_select(d: *mut HeaderEdit) {
    let k: i32 = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    EnableWindow(
        GetDlgItem((*d).h, 12),
        ((count((*d).table) < HEADER_ROWS) as i32),
    );
    EnableWindow(GetDlgItem((*d).h, 13), (k >= 0) as i32);
    EnableWindow(
        GetDlgItem((*d).h, 14),
        ((k >= 0 && k + 1 < count((*d).table)) as i32),
    );
}

unsafe fn header_fill(d: *mut HeaderEdit, focus: i32) {
    (*d).loading = true;
    let grid: *mut c_void = (*d).grid;
    SendMessageW(grid, 11u32, 0u64, 0i64);
    (SendMessageW(grid, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let mut totals: [i32; 512] = [0; 512];
    let mut manual: i32 = 0;
    let openings: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(openings) {
            {
                let o: *mut Json = at(openings, i);
                if (*text(o, c"headerSize".as_ptr().cast_mut())) != 0 {
                    manual += 1;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let w: f64 = num(o, c"width".as_ptr().cast_mut());
                let mut lo: i32 = 0;
                let mut hi: i32 = count((*d).table) - 1;
                while lo < hi {
                    let mid: i32 = (lo + hi) / 2;
                    if num(at((*d).table, mid), c"upTo".as_ptr().cast_mut()) >= w - 1e-06f64 {
                        hi = mid;
                    } else {
                        lo = mid + 1;
                    }
                }
                *(&raw mut totals as *mut i32).offset(lo as isize) += 1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count((*d).table) {
            {
                let row: *mut Json = at((*d).table, i);
                let mut span: [u16; 128] = [0; 128];
                let mut size: [u16; 96] = [0; 96];
                let mut qty: [u16; 32] = [0; 32];
                if i + 1 == count((*d).table) {
                    wcscpy(
                        &raw mut span as *mut u16,
                        if i != 0 {
                            wide_ptr!("Wider openings")
                        } else {
                            wide_ptr!("All openings")
                        },
                    );
                } else {
                    let mut width: [i8; 64] = [0; 64];
                    let mut formatted: [u16; 64] = [0; 64];
                    plan_length(
                        &raw mut width as *mut i8,
                        num(row, c"upTo".as_ptr().cast_mut()),
                        plan(),
                    );
                    wide(
                        &raw mut formatted as *mut u16,
                        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                        &raw mut width as *mut i8,
                    );
                    swprintf(
                        &raw mut span as *mut u16,
                        (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("Up to %ls"),
                        &raw mut formatted as *mut u16,
                    );
                }
                wide(
                    &raw mut size as *mut u16,
                    ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
                    stock_label(lumber(text(row, c"size".as_ptr().cast_mut()))),
                );
                swprintf(
                    &raw mut qty as *mut u16,
                    (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    *(&raw mut totals as *mut i32).offset(i as isize),
                );
                let mut cells: [*mut u16; 3] = [
                    &raw mut span as *mut u16,
                    &raw mut size as *mut u16,
                    &raw mut qty as *mut u16,
                ];
                report_row(
                    grid,
                    &raw mut cells as *mut *mut u16,
                    ((size_of::<[*mut u16; 3]>() / size_of::<*mut u16>()) as i32),
                );
            }
            i += 1;
        }
    }
    let mut info: [u16; 192] = [0; 192];
    swprintf(
        &raw mut info as *mut u16,
        (((size_of::<[u16; 192]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d openings use this table. %d have a custom size."),
        count(openings) - manual,
        manual,
    );
    SetDlgItemTextW((*d).h, 16, &raw mut info as *mut u16);
    {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(
            grid,
            (4096 + 43) as u32,
            focus as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (SendMessageW(grid, (4096 + 67) as u32, 0u64, focus as i64) as i32);
    (SendMessageW(
        grid,
        (4096 + 19) as u32,
        focus as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    SendMessageW(grid, 11u32, 1u64, 0i64);
    InvalidateRect(grid, null_mut::<tagRECT>(), 1);
    (*d).loading = false;
    header_select(d);
}

unsafe fn insert_limit(rows: *mut Json, row: *mut Json) -> i32 {
    let mut k: i32 = count(rows);
    push(rows, row);
    while k > 0
        && num(at(rows, k - 1), c"upTo".as_ptr().cast_mut()) > num(row, c"upTo".as_ptr().cast_mut())
    {
        (*(*rows).child.offset(k as isize)) = *(*rows).child.offset((k - 1) as isize);
        k -= 1;
    }
    (*(*rows).child.offset(k as isize)) = row;
    return k;
}

unsafe fn header_action(d: *mut HeaderEdit, cmd: i32) {
    let rows: *mut Json = (*d).table;
    let mut k: i32 = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    if cmd == 15 {
        drop(rows);
        (*d).table = default_headers();
        header_fill(d, 0);
        return;
    }
    if cmd == 14 {
        if k < 0 || k + 1 >= count(rows) {
            return;
        }
        remove_at(rows, k);
        header_fill(d, k);
        return;
    }
    let add: bool = cmd == 12;
    let wide_row: bool = !add && k == count(rows) - 1;
    if ((if (add as i32) != 0 {
        ((count(rows) >= HEADER_ROWS) as i32)
    } else {
        ((cmd != 13 || k < 0) as i32)
    }) != 0)
    {
        return;
    }
    let mut row: *mut Json = if (add as i32) != 0 {
        node(OBJECT)
    } else {
        copy(at(rows, k))
    };
    if add {
        setnum(
            row,
            c"upTo".as_ptr().cast_mut(),
            clamp(
                num(at(rows, count(rows) - 2), c"upTo".as_ptr().cast_mut()) + 24.0f64,
                1.0f64,
                9998.0f64,
            ),
        );
        setstr(
            row,
            c"size".as_ptr().cast_mut(),
            c"2x10".as_ptr().cast_mut(),
        );
    }
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Header"),
            path: c"upTo".as_ptr().cast_mut(),
            label: wide_ptr!("Opening width up to"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: 1.0f64,
            max: 9998.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Header"),
            path: c"size".as_ptr().cast_mut(),
            label: if (wide_row as i32) != 0 {
                wide_ptr!("Wider openings")
            } else {
                wide_ptr!("Header size")
            },
            type_: CHOICE,
            initial: 4.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Header Specification"),
        target: row,
        fields: (&raw mut f as *mut Setting).offset((wide_row as i32) as isize),
        count: (((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32) - (wide_row as i32)),
        owner: (*d).h,
        ..zeroed()
    };
    'cycle1: while inspect_settings(&raw mut ui) {
        let mut conflict: bool = false;
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                if (((add as i32) != 0 || i != k)
                    && fabs(
                        num(at(rows, i), c"upTo".as_ptr().cast_mut())
                            - num(row, c"upTo".as_ptr().cast_mut()),
                    ) <= 1e-06f64)
                {
                    conflict = true;
                }
                i += 1;
            }
        }
        if conflict {
            native_prompt(
                (*d).h,
                wide_ptr!("This width is already in the table. Choose a different width."),
                wide_ptr!("Header Sizes"),
                (0 | 64) as u32,
            );
            {
                continue 'cycle1;
            }
        }
        if !add {
            remove_at(rows, k);
        }
        k = insert_limit(rows, row);
        row = null_mut::<Json>();
        header_fill(d, k);
        break 'cycle1;
    }
    drop(row);
}

unsafe extern "C" fn header_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut HeaderEdit = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut HeaderEdit);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 8] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X,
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
                    flags: MOVE_X,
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
        d = lp as *mut HeaderEdit;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).h = h;
        (*d).grid = GetDlgItem(h, 10);
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 8]>() / size_of::<DialogAnchor>()) as i32),
        );
        (SendMessageW(
            (*d).grid,
            (4096 + 54) as u32,
            0u64,
            (((1 | 32) | 65536) | 16384) as i64,
        ) as u32);
        header_columns((*d).grid);
        header_fill(d, 0);
        SetFocus((*d).grid);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            header_columns((*d).grid);
        }
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).loading {
        let event: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*event).code == (-101i32 as u32) {
            header_select(d);
        }
        if (*event).code == (-3i32 as u32) && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0 {
            header_action(d, 13);
        }
        if (*event).code == (-155i32 as u32) {
            let key: u16 = (*(event as *mut tagLVKEYDOWN)).wVKey;
            if (key as i32) == 113 {
                header_action(d, 13);
            }
            if (key as i32) == 45 {
                header_action(d, 12);
            }
            if (key as i32) == 46 {
                header_action(d, 14);
            }
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, ((cmd == 1) as i32) as i64);
    } else if cmd >= 12 && cmd <= 15 {
        header_action(d, cmd);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn header_table(h: *mut c_void, initial: *mut Json) -> *mut Json {
    if count(initial) > HEADER_ROWS {
        native_prompt(
            h,
            wide_ptr!("This table has too many width limits to edit."),
            wide_ptr!("Header Sizes"),
            (0 | 64) as u32,
        );
        return null_mut::<Json>();
    }
    let mut d: HeaderEdit = zeroed::<HeaderEdit>();
    if count(initial) == 0 || (*initial).kind != ARRAY {
        d.table = default_headers();
    } else {
        d.table = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < count(initial) {
                {
                    let item: *mut Json = at(initial, i);
                    let r: *mut Json = if (*item).kind == OBJECT {
                        copy(item)
                    } else {
                        node(OBJECT)
                    };
                    setnum(
                        r,
                        c"upTo".as_ptr().cast_mut(),
                        clamp(
                            number(item, c"upTo".as_ptr().cast_mut(), 9999.0f64),
                            1.0f64,
                            9999.0f64,
                        ),
                    );
                    if !is(
                        r,
                        c"size".as_ptr().cast_mut(),
                        (*lumber(text(r, c"size".as_ptr().cast_mut()))).size,
                    ) {
                        setstr(r, c"size".as_ptr().cast_mut(), c"2x12".as_ptr().cast_mut());
                    }
                    insert_limit(d.table, r);
                }
                i += 1;
            }
        }
        setnum(
            at(d.table, count(d.table) - 1),
            c"upTo".as_ptr().cast_mut(),
            9999.0f64,
        );
    }
    if native_dialog(
        app.instance,
        (228u16 as u64) as *mut u16,
        h,
        header_dialog as *mut c_void,
        &raw mut d as i64,
    ) == 1i64
    {
        return d.table;
    }
    drop(d.table);
    return null_mut::<Json>();
}

unsafe fn edit_headers() {
    let s: *mut Json = settings(plan());
    let table: *mut Json = header_table(app.main, get(s, c"headerTable".as_ptr().cast_mut()));
    if !table.is_null() {
        put(s, c"headerTable".as_ptr().cast_mut(), table);
        changed(true);
    }
}

unsafe fn manual_assembly(
    p: *mut Json,
    o: *mut Json,
    mask: *mut i32,
    parent: *mut *mut Json,
) -> bool {
    (*parent) = o;
    (*mask) = 0;
    let group: *mut i8 = entity_group(p, o);
    if strcmp(group, c"walls".as_ptr().cast_mut()) == 0 {
        (*mask) = FRAME_WALL;
    } else if strcmp(group, c"roofPlanes".as_ptr().cast_mut()) == 0 {
        (*mask) = FRAME_ROOF;
    } else if strcmp(group, c"roomTags".as_ptr().cast_mut()) == 0 {
        (*parent) = find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        );
        (*mask) = FRAME_FLOOR | FRAME_CEILING;
    } else if o == app.preview_member || strcmp(group, c"framingMembers".as_ptr().cast_mut()) == 0 {
        (*parent) = parent_object(p, text(o, c"owner".as_ptr().cast_mut()));
        (*mask) = group_id(text(o, c"owner".as_ptr().cast_mut()));
    }
    return (*mask) != 0 && !(*parent).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn rebuildable_parent(p: *mut Json, member: *mut Json) -> bool {
    let owner: *mut i8 = text(member, c"owner".as_ptr().cast_mut());
    let parent: *mut Json = parent_object(p, owner);
    return !parent.is_null() && !frame_retained(p, group_id(owner), parent);
}

unsafe fn selected_frame(cmd: i32) {
    let p: *mut Json = plan();
    let n: i32 = selection_count();
    let mut selection: FrameSelection = FrameSelection {
        items: ((if n != 0 {
            resize(
                null_mut::<c_void>(),
                ((n as usize) * size_of::<FrameTarget>()),
            )
        } else {
            null_mut::<c_void>()
        }) as *mut FrameTarget),
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let o: *mut Json = selected_at(i);
                let mut parent: *mut Json = null_mut::<Json>();
                let mut mask: i32 = 0;
                if cmd == FRAME_PARENT && !rebuildable_parent(p, o) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !manual_assembly(p, o, &raw mut mask, &raw mut parent) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*selection.items.offset({
                    let place = &raw mut selection.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = FrameTarget {
                    parent: parent,
                    mask: mask as u32,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    if selection.n == 0 {
        free(selection.items as *mut c_void);
        notice(if cmd == FRAME_PARENT {
            wide_ptr!("Select stored framing whose parent is not retained.")
        } else {
            wide_ptr!("Select a wall, room, roof plane or stored framing member first.")
        });
        return;
    }
    qsort(
        selection.items as *mut c_void,
        selection.n as usize,
        size_of::<FrameTarget>(),
        compare_targets as *mut c_void,
    );
    let mut unique: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < selection.n {
            {
                let t: FrameTarget = *selection.items.offset(i as isize);
                if unique != 0
                    && (*selection.items.offset((unique - 1) as isize)).parent == t.parent
                {
                    (*selection.items.offset((unique - 1) as isize)).mask |= t.mask;
                } else {
                    (*selection.items.offset({
                        let place = &raw mut unique;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = t;
                }
            }
            i += 1;
        }
    }
    selection.n = unique;
    if cmd == FRAME_KEEP {
        let members: *mut Json = get(p, c"framingMembers".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(members) {
                {
                    let key: *mut i8 = text(at(members, i), c"owner".as_ptr().cast_mut());
                    let t: *mut FrameTarget =
                        find_target(&raw mut selection, parent_object(p, key));
                    if !t.is_null() {
                        (*t).have |= group_id(key) as u32;
                    }
                }
                i += 1;
            }
        }
    }
    let mut build: u32 = 0u32;
    let mut released: u32 = 0u32;
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        while (i < selection.n && (ok as i32) != 0) {
            {
                let t: *mut FrameTarget = selection.items.offset(i as isize);
                {
                    let mut group: i32 = 1;
                    'cycle5: while (group <= FRAME_ROOF && (ok as i32) != 0) {
                        {
                            if ((*t).mask & (group as u32)) == 0 {
                                {
                                    group *= 2;
                                    continue 'cycle5;
                                }
                            }
                            let retained: bool = frame_retained(p, group, (*t).parent);
                            if cmd == FRAME_KEEP {
                                if !retained && ((*t).have & (group as u32)) == 0 {
                                    (*t).build |= group as u32;
                                }
                                if (retained as i32) != 0 && (frame_auto(p, group) as i32) != 0 {
                                    released |= group as u32;
                                }
                                ok = set_retained(p, group, (*t).parent, !retained);
                            } else if !retained && (cmd == FRAME_PARENT || !frame_auto(p, group)) {
                                (*t).build |= group as u32;
                            }
                        }
                        group *= 2;
                    }
                }
                build |= (*t).build;
            }
            i += 1;
        }
    }
    if build == 0 && cmd != FRAME_KEEP {
        free(selection.items as *mut c_void);
        if !app.status.is_null() {
            SetWindowTextW(
                app.status,
                wide_ptr!("Selected framing is automatic or retained. No rebuild is needed."),
            );
        }
        return;
    }
    select_one(null_mut::<Json>());
    {
        let mut group: i32 = 1;
        while (group <= FRAME_ROOF && (ok as i32) != 0) {
            if (released & (group as u32)) != 0 {
                remove_auto_copies(p, group, null_mut::<Json>());
            }
            group *= 2;
        }
    }
    let mut built: i32 = 0;
    if (ok as i32) != 0 && build != 0 {
        ok = store_targets(
            p,
            build,
            null_mut::<Json>(),
            false,
            &raw mut selection,
            &raw mut built,
        );
    }
    free(selection.items as *mut c_void);
    changed(ok);
    if (ok as i32) != 0 && !app.status.is_null() && cmd != FRAME_KEEP {
        let mut label: [u16; 128] = [0; 128];
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Rebuilt %d framing member%ls."),
            built,
            if built == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
        SetWindowTextW(app.status, &raw mut label as *mut u16);
    }
}

// Earlier plans temporarily hid the building's 3D layers in a framing
// overview. Restore the recorded overrides without hiding layers the user
// has turned back on since. New views isolate framing inside their own tab.

unsafe fn restore_overview(p: *mut Json, show: bool) -> bool {
    let stash: *mut Json = get(p, c"framingOverview".as_ptr().cast_mut());
    let old: *mut Json = get(stash, c"layers".as_ptr().cast_mut());
    let layers: *mut Json = visibility(p, true);
    if old.is_null() || (*old).kind != OBJECT || layers.is_null() || (*layers).kind != OBJECT {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(old) {
            {
                let prior: *mut Json = at(old, i);
                let live: *mut Json = get(layers, (*prior).key);
                if live.is_null() || (*live).kind != J_BOOL || (*live).number != 0.0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*prior).kind == NIL {
                    unset(layers, (*prior).key);
                } else if (*prior).kind == J_BOOL {
                    setbool(layers, (*prior).key, (*prior).number != 0.0f64);
                }
            }
            i += 1;
        }
    }
    let before: *mut Json = get(stash, c"framing".as_ptr().cast_mut());
    if !show {
        setbool(layers, c"framing".as_ptr().cast_mut(), false);
    } else if !before.is_null() && (*before).kind == J_BOOL {
        setbool(
            layers,
            c"framing".as_ptr().cast_mut(),
            (*before).number != 0.0f64,
        );
    } else {
        unset(layers, c"framing".as_ptr().cast_mut());
    }
    unset(p, c"framingOverview".as_ptr().cast_mut());
    return true;
}

unsafe fn framing_overview(ortho: bool) {
    if restore_overview(plan(), true) {
        changed(true);
        if app.view == PLAN_VIEW || app.view == FRAME_VIEW {
            show_view(ORBIT_VIEW);
        }
        return;
    }
    if app.view == FRAME_VIEW
        && (orthographic_view() as i32) == (ortho as i32)
        && current_camera().is_null()
    {
        view_command(VIEW_CLOSE);
        return;
    }
    if !open_overview(FRAME_VIEW, ortho) {
        return;
    }
    if !app.fit_box.has_frame
        && !app.main.is_null()
        && native_prompt(
            app.main,
            wide_ptr!("No framing members are visible. Open Build Framing?"),
            wide_ptr!("Build Framing"),
            (32 | 4) as u32,
        ) == 6
    {
        framing_defaults();
        fit_overview();
        redraw();
    }
}

#[no_mangle]
pub unsafe extern "C" fn frame_command(cmd: i32) -> bool {
    if cmd >= FRAME_JOIST && cmd <= FRAME_REF {
        start_variant(LINE_TOOL, cmd, null_mut::<Json>());
        return true;
    }
    let p: *mut Json = plan();
    'cases1: {
        match cmd {
            FRAMING_DEFAULTS => {
                framing_defaults();
            }
            FRAME_LEVEL => {
                level_framing();
            }
            FRAME_HEADERS => {
                edit_headers();
            }
            FRAME_SELECTED | FRAME_PARENT | FRAME_KEEP => {
                selected_frame(cmd);
            }
            FRAME_ALL => {
                let mut mask: u32 = 0u32;
                {
                    let mut i: i32 = 1;
                    while i <= FRAME_ROOF {
                        if !frame_auto(p, i) {
                            mask |= i as u32;
                        }
                        i *= 2;
                    }
                }
                select_one(null_mut::<Json>());
                changed(
                    (mask == 0 || (store_frame(p, mask, null_mut::<Json>(), false) as i32) != 0),
                );
                break 'cases1;
            }
            FRAME_PLAN => {
                frame_overlay(!is(
                    p,
                    c"activeLayerSet".as_ptr().cast_mut(),
                    c"framing-plan".as_ptr().cast_mut(),
                ));
                select_one(null_mut::<Json>());
                changed(true);
                show_view(PLAN_VIEW);
            }
            FRAME_VIEW | FRAME_ORTHO => {
                framing_overview(cmd == FRAME_ORTHO);
            }
            SHOW_FRAME => {
                let on: bool =
                    app.view != FRAME_VIEW && !visible(p, c"framing".as_ptr().cast_mut(), true);
                if (on as i32) != 0 || !restore_overview(p, false) {
                    setbool(
                        ensure(p, c"layers3d".as_ptr().cast_mut(), OBJECT),
                        c"framing".as_ptr().cast_mut(),
                        on,
                    );
                }
                changed(true);
                if app.view == PLAN_VIEW || app.view == FRAME_VIEW {
                    show_view(ORBIT_VIEW);
                }
                break 'cases1;
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn timber_matches(a: *mut Timber, b: *mut Timber) -> bool {
    if (*a).parent != (*b).parent
        || !(strcmp((*a).role, (*b).role) == 0)
        || (*a).group != (*b).group
    {
        return false;
    }
    let u: V3 = plus((*a).a, times((*b).a, -1i32 as f64));
    let v0: V3 = plus((*a).b, times((*b).b, -1i32 as f64));
    return dot3(u, u) + dot3(v0, v0) < 1e-05f64;
}

/* A hit on a live assembly is transient. Its first edit makes a retained copy. */

#[no_mangle]
pub unsafe extern "C" fn timber_pick(m: *mut Timber) -> *mut Json {
    if m.is_null() {
        return null_mut::<Json>();
    }
    if !(*m).source.is_null() {
        return (if (item_locked((*m).source) as i32) != 0 {
            null_mut::<Json>()
        } else {
            (*m).source
        });
    }
    if (*m).parent.is_null() || (layer_locked(c"framing".as_ptr().cast_mut()) as i32) != 0 {
        return null_mut::<Json>();
    }
    let proxy: *mut Json = write_timber(plan(), m, node(OBJECT));
    if proxy.is_null() {
        return null_mut::<Json>();
    }
    setstr(
        proxy,
        c"id".as_ptr().cast_mut(),
        c"auto:member".as_ptr().cast_mut(),
    );
    setstr(proxy, c"levelId".as_ptr().cast_mut(), id((*m).level));
    if !app.preview_member.is_null() && (selected(app.preview_member) as i32) != 0 {
        toggle_selection(app.preview_member);
    }
    drop(app.preview_member);
    app.preview_member = proxy;
    return proxy;
}

#[no_mangle]
pub unsafe extern "C" fn pick_frame_member(pos: V, mut fallback: *mut Json) -> *mut Json {
    let p: *mut Json = plan();
    if (layer_locked(c"framing".as_ptr().cast_mut()) as i32) != 0
        || !visible(p, c"framing".as_ptr().cast_mut(), false)
        || !get(fallback, c"g".as_ptr().cast_mut()).is_null()
        || strcmp(
            entity_group(p, fallback),
            c"framingLines".as_ptr().cast_mut(),
        ) == 0
    {
        return fallback;
    }
    let mut f: HouseFrame = build_frame(p, FRAME_EVERY as u32, false, level_id());
    let mut best: *mut Timber = null_mut::<Timber>();
    let mut score: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < f.n {
            {
                let m: *mut Timber = f.items.offset(i as isize);
                if !(*m).source.is_null()
                    || (*m).parent.is_null()
                    || !frame_plan_member(m)
                    || !frame_visible(p, m, true)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = v((*m).a.x, (*m).a.z);
                let b: V = v((*m).b.x, (*m).b.z);
                let distance: f64 = dist(pos, closest(pos, a, b));
                if distance > fmax((*m).width, (*m).depth) * 0.5f64 + 3.0f64 / tool_zoom() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut q: [V; 8] = [zeroed::<V>(); 8];
                let n: i32 = timber_outline(m, &raw mut q as *mut V);
                let within: bool = inside(pos, &raw mut q as *mut V, n);
                if !within && distance * tool_zoom() > 3.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut value: f64 = ((if (within as i32) != 0 { 0 } else { 10 }) as f64)
                    + distance * tool_zoom()
                    + ((if dist(a, b) > 0.1f64 { 1 } else { 0 }) as f64);
                if strcmp((*m).role, c"top-plate".as_ptr().cast_mut()) == 0
                    || strcmp((*m).role, c"bottom-plate".as_ptr().cast_mut()) == 0
                {
                    value += 20.0f64;
                }
                if value < score {
                    best = m;
                    score = value;
                }
            }
            i += 1;
        }
    }
    if !best.is_null() {
        fallback = timber_pick(best);
    }
    free_frame(&raw mut f);
    return fallback;
}

#[no_mangle]
pub unsafe extern "C" fn resolve_frame_edit() -> bool {
    let o: *mut Json = app.preview_member;
    if o.is_null() || !selected(o) {
        return true;
    }
    let mut m: Timber = zeroed::<Timber>();
    if !read_timber(plan(), o, &raw mut m) || m.parent.is_null() {
        return false;
    }
    m.source = null_mut::<Json>();
    let stored: *mut Json = retain_timber(plan(), &raw mut m);
    if stored.is_null() {
        return false;
    }
    if app.sel == o {
        app.sel = stored;
    }
    {
        let mut i: i32 = 0;
        while i < app.others_count {
            if (*(&raw mut app.others as *mut *mut Json).offset(i as isize)) == o {
                (*(&raw mut app.others as *mut *mut Json).offset(i as isize)) = stored;
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn change_member_axis(m: *mut Timber) {
    let d: V3 = normalized(plus((*m).b, times((*m).a, -1i32 as f64)));
    if strcmp((*m).role, c"roof-beam".as_ptr().cast_mut()) == 0 {
        (*m).axis = V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        };
    } else if hypot(d.x, d.z) > 1e-08f64 {
        (*m).axis = normalized(plus(
            V3 {
                x: 0.0f64,
                y: 1.0f64,
                z: 0.0f64,
            },
            times(d, -d.y),
        ));
    }
}

unsafe fn line_spacing(line: *mut Json) -> f64 {
    let above: *mut Json = at(get(plan(), c"levels".as_ptr().cast_mut()), app.level + 1);
    let l: *mut Json = if !above.is_null() {
        above
    } else {
        floor_data()
    };
    let spacing: f64 = number(
        get(l, c"framing".as_ptr().cast_mut()),
        if !above.is_null() {
            c"floorSpacing".as_ptr().cast_mut()
        } else {
            c"ceilingSpacing".as_ptr().cast_mut()
        },
        number(
            settings(plan()),
            c"joistSpacing".as_ptr().cast_mut(),
            16.0f64,
        ),
    );
    return if num(line, c"spacing".as_ptr().cast_mut()) >= 4.0f64 {
        clamp(num(line, c"spacing".as_ptr().cast_mut()), 4.0f64, 96.0f64)
    } else {
        clamp(spacing, 8.0f64, 48.0f64)
    };
}

#[no_mangle]
pub unsafe extern "C" fn joist_line_label(line: *mut Json, label: *mut i8) {
    let above: *mut Json = at(get(plan(), c"levels".as_ptr().cast_mut()), app.level + 1);
    let mut size: *mut i8 = text(line, c"size".as_ptr().cast_mut());
    if (*size) == 0 || strcmp(size, c"auto".as_ptr().cast_mut()) == 0 {
        size = (*joist_stock(
            plan(),
            if !above.is_null() {
                above
            } else {
                floor_data()
            },
            above.is_null(),
        ))
        .size;
    }
    snprintf(
        label,
        88usize,
        c"%s @ %g\" O.C.".as_ptr().cast_mut(),
        size,
        line_spacing(line),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FrameLineEdit {
    pub ui: *mut Inspector,
    pub previous: *mut Json,
    pub model: *mut Json,
    pub line: *mut Json,
    pub stamp: u64,
    pub info: [i8; 160],
}
unsafe fn frame_line_values(t: *mut Json, previous: *mut Json) {
    if is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    ) {
        setpt(t, c"b".as_ptr().cast_mut(), pt(t, c"a".as_ptr().cast_mut()));
        return;
    }
    if fabs(num(previous, c"_length".as_ptr().cast_mut()) - num(t, c"_length".as_ptr().cast_mut()))
        > 1e-07f64
        || fabs(
            num(previous, c"_angle".as_ptr().cast_mut()) - num(t, c"_angle".as_ptr().cast_mut()),
        ) > 1e-07f64
    {
        setpt(
            t,
            c"b".as_ptr().cast_mut(),
            add(
                pt(t, c"a".as_ptr().cast_mut()),
                rotate(
                    v(num(t, c"_length".as_ptr().cast_mut()), 0.0f64),
                    -num(t, c"_angle".as_ptr().cast_mut()),
                ),
            ),
        );
    } else {
        setnum(t, c"_length".as_ptr().cast_mut(), length(vec(t)));
        setnum(t, c"_angle".as_ptr().cast_mut(), -atan2(vec(t).y, vec(t).x));
    }
    if (is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !flag(t, c"_custom".as_ptr().cast_mut())
    {
        if !flag(previous, c"_custom".as_ptr().cast_mut())
            && fabs(
                num(t, c"spacing".as_ptr().cast_mut())
                    - num(previous, c"spacing".as_ptr().cast_mut()),
            ) > 1e-07f64
        {
            setbool(t, c"_custom".as_ptr().cast_mut(), true);
        } else {
            setnum(
                t,
                c"spacing".as_ptr().cast_mut(),
                line_spacing(null_mut::<Json>()),
            );
        }
    }
}

unsafe fn apply_frame_line(o: *mut Json, draft: *mut Json) {
    unset(draft, c"_length".as_ptr().cast_mut());
    unset(draft, c"_angle".as_ptr().cast_mut());
    let defaults: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !flag(draft, c"_custom".as_ptr().cast_mut());
    unset(draft, c"_custom".as_ptr().cast_mut());
    merge_fields(o, draft);
    if defaults {
        unset(o, c"spacing".as_ptr().cast_mut());
    }
    if (*text(o, c"size".as_ptr().cast_mut())) == 0 {
        unset(o, c"size".as_ptr().cast_mut());
    }
    if (*text(o, c"style".as_ptr().cast_mut())) == 0 {
        unset(o, c"style".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn framing_example(
    dc: *mut c_void,
    r: tagRECT,
    draft: *mut Json,
    ctx: *mut c_void,
) {
    let e: *mut FrameLineEdit = ctx as *mut FrameLineEdit;
    let mut pv: SpecPreview = SpecPreview {
        plan: (*e).model,
        scale: 1.0f64,
        technique: 3,
        ..zeroed()
    };
    pv.flat = bounds((*e).model, level_id());
    include(&raw mut pv.flat, pt(draft, c"a".as_ptr().cast_mut()));
    include(&raw mut pv.flat, pt(draft, c"b".as_ptr().cast_mut()));
    preview_paint(&raw mut pv, dc, r);
}

unsafe fn line_feedback(e: *mut FrameLineEdit, t: *mut Json) {
    let draft: *mut Json = copy(t);
    apply_frame_line((*e).line, draft);
    drop(draft);
    if is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    ) {
        joist_line_label(t, &raw mut (*e).info as *mut i8);
        return;
    }
    if (is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            t,
            c"kind".as_ptr().cast_mut(),
            c"bearing-line".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    let mut f: HouseFrame = build_frame((*e).model, FRAME_EVERY as u32, false, level_id());
    let mut count0: i32 = 0;
    let mut label: *mut i8 = c"".as_ptr().cast_mut();
    {
        let mut i: i32 = 0;
        'cycle1: while i < f.n {
            {
                let m: *mut Timber = f.items.offset(i as isize);
                if (*m).source != (*e).line {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*(&raw mut (*m).label as *mut i8)) != 0 {
                    label = &raw mut (*m).label as *mut i8;
                }
                count0 += 1;
            }
            i += 1;
        }
    }
    if f.limited {
        strcpy(
            &raw mut (*e).info as *mut i8,
            c"Framing limit reached.".as_ptr().cast_mut(),
        );
    } else if is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"blocking".as_ptr().cast_mut(),
    ) {
        snprintf(
            &raw mut (*e).info as *mut i8,
            size_of::<[i8; 160]>(),
            c"%d".as_ptr().cast_mut(),
            count0,
        );
    } else {
        snprintf(
            &raw mut (*e).info as *mut i8,
            size_of::<[i8; 160]>(),
            c"%s".as_ptr().cast_mut(),
            (if (*label as i32) != 0 {
                label
            } else {
                (if length(vec(t)) < 24.0f64 {
                    c"Trusses need at least 24 inches.".as_ptr().cast_mut()
                } else {
                    (if (is(
                        t,
                        c"kind".as_ptr().cast_mut(),
                        c"floor-truss".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"Place inside a floor or ceiling.".as_ptr().cast_mut()
                    } else {
                        c"Draw across roof planes.".as_ptr().cast_mut()
                    })
                })
            }),
        );
    }
    free_frame(&raw mut f);
}

unsafe extern "C" fn framing_line_edits(h: *mut c_void, edits: *mut Json, ctx: *mut c_void) {
    let e: *mut FrameLineEdit = ctx as *mut FrameLineEdit;
    let t: *mut Json = inspector_draft((*(*e).ui).target, edits);
    frame_line_values(t, (*e).previous);
    let marker: bool = is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    );
    (*(*e).ui).validation_error = null_mut::<u16>();
    if !marker && length(vec(t)) < 1.0f64 - 1e-07f64 {
        (*(*e).ui).validation_error = wide_ptr!("The endpoints must be at least one inch apart.");
        drop(t);
        return;
    }
    if !marker {
        let mut keys: [*mut i8; 6] = [
            c"b.x".as_ptr().cast_mut(),
            c"b.y".as_ptr().cast_mut(),
            c"_length".as_ptr().cast_mut(),
            c"_angle".as_ptr().cast_mut(),
            c"_custom".as_ptr().cast_mut(),
            c"spacing".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                sync_inspector_field(
                    h,
                    (*(*e).ui).target,
                    edits,
                    t,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                );
                i += 1;
            }
        }
        enable_inspector_field(
            h,
            c"spacing".as_ptr().cast_mut(),
            flag(t, c"_custom".as_ptr().cast_mut()),
        );
    }
    let stamp: u64 = json_stamp(0u64, t);
    if (*e).stamp != stamp {
        line_feedback(e, t);
        (*e).stamp = stamp;
        refresh_inspector_field(h, c"_info".as_ptr().cast_mut());
    }
    drop((*e).previous);
    (*e).previous = t;
}

unsafe fn line_specification(o: *mut Json) -> bool {
    let marker: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"reference-marker".as_ptr().cast_mut(),
    );
    let bearing: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"bearing-line".as_ptr().cast_mut(),
    );
    let joist: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"joist-direction".as_ptr().cast_mut(),
    );
    let block: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"blocking".as_ptr().cast_mut(),
    );
    let draft: *mut Json = copy(o);
    let mut e: FrameLineEdit = zeroed::<FrameLineEdit>();
    let mut n: i32 = 0;
    let mut fields: [Setting; 14] = [zeroed::<Setting>(); 14];
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Line"),
        path: c"a.x".as_ptr().cast_mut(),
        label: if (marker as i32) != 0 {
            wide_ptr!("X")
        } else {
            wide_ptr!("Start X")
        },
        type_: DISTANCE,
        initial: 0.0f64,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Line"),
        path: c"a.y".as_ptr().cast_mut(),
        label: if (marker as i32) != 0 {
            wide_ptr!("Y")
        } else {
            wide_ptr!("Start Y")
        },
        type_: DISTANCE,
        initial: 0.0f64,
        min: -10000000.0f64,
        max: 10000000.0f64,
        ..zeroed()
    };
    if !marker {
        setnum(draft, c"_length".as_ptr().cast_mut(), length(vec(o)));
        setnum(
            draft,
            c"_angle".as_ptr().cast_mut(),
            -atan2(vec(o).y, vec(o).x),
        );
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line"),
            path: c"b.x".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line"),
            path: c"b.y".as_ptr().cast_mut(),
            label: wide_ptr!("End Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 1.0f64,
            max: 10000000.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..zeroed()
        };
    }
    if (marker as i32) != 0 || (bearing as i32) != 0 {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line"),
            path: c"_guide".as_ptr().cast_mut(),
            label: wide_ptr!("Effect"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (marker as i32) != 0 {
                c"Reference for joists and rafters.".as_ptr().cast_mut()
            } else {
                c"Joists lap or butt at this line.".as_ptr().cast_mut()
            },
            ..zeroed()
        };
    } else {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Framing"),
            path: c"size".as_ptr().cast_mut(),
            label: if (joist as i32) != 0 {
                wide_ptr!("Joists")
            } else {
                (if (block as i32) != 0 {
                    wide_ptr!("Block size")
                } else {
                    wide_ptr!("Chords")
                })
            },
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if (joist as i32) != 0 {
                c"=Use defaults|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                    .as_ptr()
                    .cast_mut()
            } else {
                (if (block as i32) != 0 {
                    c"=Use defaults|2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                        .as_ptr()
                        .cast_mut()
                } else {
                    c"=Use defaults|2x4|2x6".as_ptr().cast_mut()
                })
            },
            ..zeroed()
        };
        if joist {
            setbool(
                draft,
                c"_custom".as_ptr().cast_mut(),
                (get(o, c"spacing".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
            );
            setnum(draft, c"spacing".as_ptr().cast_mut(), line_spacing(o));
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Framing"),
                path: c"_custom".as_ptr().cast_mut(),
                label: wide_ptr!("Custom spacing"),
                type_: CHECK_BOX,
                ..zeroed()
            };
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Framing"),
                path: c"spacing".as_ptr().cast_mut(),
                label: wide_ptr!("Spacing on center"),
                type_: POSITIVE,
                initial: 0.0f64,
                min: 8.0f64,
                max: 48.0f64,
                ..zeroed()
            };
        }
        if is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"girder-truss".as_ptr().cast_mut(),
        ) {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Framing"),
                path: c"plies".as_ptr().cast_mut(),
                label: wide_ptr!("Plies"),
                type_: INTEGER,
                initial: 2.0f64,
                min: 1.0f64,
                max: 4.0f64,
                ..zeroed()
            };
        }
        if block {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Framing"),
                path: c"style".as_ptr().cast_mut(),
                label: wide_ptr!("Pattern"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"=Use defaults|inline=In line|stagger=Staggered"
                    .as_ptr()
                    .cast_mut(),
                ..zeroed()
            };
        }
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Framing"),
            path: c"_info".as_ptr().cast_mut(),
            label: if (joist as i32) != 0 {
                wide_ptr!("Label")
            } else {
                (if (block as i32) != 0 {
                    wide_ptr!("Blocks")
                } else {
                    wide_ptr!("Truss")
                })
            },
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.info as *mut i8,
            ..zeroed()
        };
        if joist {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Framing"),
                path: c"_effect".as_ptr().cast_mut(),
                label: wide_ptr!("Effect"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"Joists run parallel to the line.".as_ptr().cast_mut(),
                ..zeroed()
            };
        }
    }
    e.previous = copy(draft);
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Framing Line Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        diagram: framing_example as *mut c_void,
        context: &raw mut e as *mut c_void,
        on_edit: framing_line_edits as *mut c_void,
        ..zeroed()
    };
    e.ui = &raw mut ui;
    if !visiting_specs() {
        let mut groups: [*mut i8; 21] = [
            c"levels".as_ptr().cast_mut(),
            c"layerSets".as_ptr().cast_mut(),
            c"activeLayerSet".as_ptr().cast_mut(),
            c"framingMembers".as_ptr().cast_mut(),
            c"framingLines".as_ptr().cast_mut(),
            c"framingRetained".as_ptr().cast_mut(),
            c"walls".as_ptr().cast_mut(),
            c"openings".as_ptr().cast_mut(),
            c"wallTypes".as_ptr().cast_mut(),
            c"beams".as_ptr().cast_mut(),
            c"roofPlanes".as_ptr().cast_mut(),
            c"skylights".as_ptr().cast_mut(),
            c"dormers".as_ptr().cast_mut(),
            c"roomTags".as_ptr().cast_mut(),
            c"stairs".as_ptr().cast_mut(),
            c"ceilingPlanes".as_ptr().cast_mut(),
            c"settings".as_ptr().cast_mut(),
            c"decks".as_ptr().cast_mut(),
            c"roomTypes".as_ptr().cast_mut(),
            c"roomTypeEdits".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        ];
        e.model = node(OBJECT);
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 21]>() / size_of::<*mut i8>()) as i32)) {
                if !get(
                    plan(),
                    *(&raw mut groups as *mut *mut i8).offset(i as isize),
                )
                .is_null()
                {
                    put(
                        e.model,
                        *(&raw mut groups as *mut *mut i8).offset(i as isize),
                        copy(get(
                            plan(),
                            *(&raw mut groups as *mut *mut i8).offset(i as isize),
                        )),
                    );
                }
                i += 1;
            }
        }
        e.line = find_id(get(e.model, c"framingLines".as_ptr().cast_mut()), id(o));
        setbool(
            visibility(e.model, false),
            c"framing".as_ptr().cast_mut(),
            true,
        );
        setbool(
            visibility(e.model, false),
            c"framing-lines".as_ptr().cast_mut(),
            true,
        );
        setbool(
            visibility(e.model, false),
            c"framing-labels".as_ptr().cast_mut(),
            false,
        );
    }
    if inspect_settings(&raw mut ui) {
        if (visiting_specs() as i32) != 0 || (marker as i32) != 0 {
            frame_line_values(draft, e.previous);
        }
        if !marker && length(vec(draft)) < 1.0f64 - 1e-07f64 {
            changed(false);
        } else {
            apply_frame_line(o, draft);
            changed(true);
        }
    }
    drop(e.previous);
    drop(e.model);
    drop(draft);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MemberEdit {
    pub ui: *mut Inspector,
    pub original: Timber,
    pub previous: *mut Json,
    pub vertical: bool,
}
unsafe fn top_offset(m: *mut Timber) -> f64 {
    return ((*m).depth * 0.5f64) / fmax(0.2f64, fabs((*m).axis.y));
}

unsafe fn moved_field(o: *mut Json, prev: *mut Json, key: *mut i8) -> bool {
    return fabs(num(o, key) - num(prev, key)) > 1e-07f64;
}

/* Synchronize the span and its endpoints. Heights refer to the upper edge,
while the stored timber runs along its centerline. */

unsafe fn member_values(
    edit: *mut MemberEdit,
    draft: *mut Json,
    previous: *mut Json,
    out: *mut Timber,
) -> bool {
    let mut m: Timber = (*edit).original;
    let base: f64 = num(m.level, c"elevation".as_ptr().cast_mut());
    let stock: *mut Lumber = lumber(text(draft, c"size".as_ptr().cast_mut()));
    m.role = text(draft, c"role".as_ptr().cast_mut());
    m.size = (*stock).size;
    m.plies = clamp(num(draft, c"plies".as_ptr().cast_mut()), 1.0f64, 12.0f64) as i32;
    let beam: bool = strcmp(m.role, c"roof-beam".as_ptr().cast_mut()) == 0;
    let stock_change: bool = !is(previous, c"size".as_ptr().cast_mut(), m.size);
    if ((stock_change as i32) != 0
        || (beam as i32)
            != (is(
                previous,
                c"role".as_ptr().cast_mut(),
                c"roof-beam".as_ptr().cast_mut(),
            ) as i32)
        || ((beam as i32) != 0
            && (moved_field(draft, previous, c"plies".as_ptr().cast_mut()) as i32) != 0))
        && !moved_field(draft, previous, c"width".as_ptr().cast_mut())
    {
        setnum(
            draft,
            c"width".as_ptr().cast_mut(),
            (*stock).width * ((if (beam as i32) != 0 { m.plies } else { 1 }) as f64),
        );
    }
    if (stock_change as i32) != 0 && !moved_field(draft, previous, c"depth".as_ptr().cast_mut()) {
        setnum(draft, c"depth".as_ptr().cast_mut(), (*stock).depth);
    }
    m.width = num(draft, c"width".as_ptr().cast_mut());
    m.depth = num(draft, c"depth".as_ptr().cast_mut());
    m.plumb = flag(draft, c"plumb".as_ptr().cast_mut());
    snprintf(
        &raw mut m.label as *mut i8,
        size_of::<[i8; 80]>(),
        c"%s".as_ptr().cast_mut(),
        text(draft, c"label".as_ptr().cast_mut()),
    );
    let a: V = v(
        num(draft, c"ax".as_ptr().cast_mut()),
        num(draft, c"az".as_ptr().cast_mut()),
    );
    let mut b: V = v(
        num(draft, c"bx".as_ptr().cast_mut()),
        num(draft, c"bz".as_ptr().cast_mut()),
    );
    if (*edit).vertical {
        let bottom: f64 = base + num(draft, c"bottom".as_ptr().cast_mut());
        let height: f64 = num(draft, c"_height".as_ptr().cast_mut());
        if height < 0.1f64 {
            return false;
        }
        if fabs(height - fabs(m.b.y - m.a.y)) > 1e-07f64 {
            m.precut = 0.0f64;
        }
        let up: bool = m.a.y <= m.b.y;
        m.a = V3 {
            x: a.x,
            y: bottom + (if (up as i32) != 0 { 0.0f64 } else { height }),
            z: a.y,
        };
        m.b = V3 {
            x: (a.x + b.x) - (*edit).original.a.x,
            y: bottom + (if (up as i32) != 0 { height } else { 0.0f64 }),
            z: (a.y + b.y) - (*edit).original.a.z,
        };
    } else {
        if moved_field(draft, previous, c"_length".as_ptr().cast_mut()) {
            let mut u: V = unit(sub(b, a));
            if length(u) < 0.5f64 {
                u = v(1.0f64, 0.0f64);
            }
            b = add(a, mul(u, num(draft, c"_length".as_ptr().cast_mut())));
            setnum(draft, c"bx".as_ptr().cast_mut(), b.x);
            setnum(draft, c"bz".as_ptr().cast_mut(), b.y);
        }
        let run0: f64 = dist(a, b);
        if run0 < 1.0f64 - 1e-07f64 {
            return false;
        }
        setnum(draft, c"_length".as_ptr().cast_mut(), run0);
        let height: bool = (moved_field(draft, previous, c"ay".as_ptr().cast_mut()) as i32) != 0
            || (moved_field(draft, previous, c"by".as_ptr().cast_mut()) as i32) != 0;
        if (height as i32) != 0
            && (is(
                previous,
                c"follow".as_ptr().cast_mut(),
                text(draft, c"follow".as_ptr().cast_mut()),
            ) as i32)
                != 0
        {
            setstr(
                draft,
                c"follow".as_ptr().cast_mut(),
                c"".as_ptr().cast_mut(),
            );
        }
        m.a = V3 {
            x: a.x,
            y: base + num(draft, c"ay".as_ptr().cast_mut()),
            z: a.y,
        };
        m.b = V3 {
            x: b.x,
            y: base + num(draft, c"by".as_ptr().cast_mut()),
            z: b.y,
        };
        if fabs(m.b.y - m.a.y - ((*edit).original.b.y - (*edit).original.a.y)) > 1e-07f64
            || dist(a, v((*edit).original.a.x, (*edit).original.a.z)) > 1e-05f64
            || dist(b, v((*edit).original.b.x, (*edit).original.b.z)) > 1e-05f64
            || (beam as i32)
                != ((strcmp((*edit).original.role, c"roof-beam".as_ptr().cast_mut()) == 0) as i32)
        {
            change_member_axis(&raw mut m);
        }
        let offset: f64 = top_offset(&raw mut m);
        m.a.y -= offset;
        m.b.y -= offset;
        if m.parent.is_null() && (*text(draft, c"follow".as_ptr().cast_mut()) as i32) != 0 {
            drawn_timber(plan(), &raw mut m, draft);
            setnum(
                draft,
                c"ay".as_ptr().cast_mut(),
                (m.a.y + top_offset(&raw mut m)) - base,
            );
            setnum(
                draft,
                c"by".as_ptr().cast_mut(),
                (m.b.y + top_offset(&raw mut m)) - base,
            );
            setbool(draft, c"plumb".as_ptr().cast_mut(), m.plumb);
        }
    }
    if timber_length(&raw mut m) < 0.1f64 {
        return false;
    }
    (*out) = m;
    return true;
}

unsafe extern "C" fn member_edited(h: *mut c_void, changes: *mut Json, ctx: *mut c_void) {
    let edit: *mut MemberEdit = ctx as *mut MemberEdit;
    let t: *mut Json = inspector_draft((*(*edit).ui).target, changes);
    let mut m: Timber = zeroed::<Timber>();
    if !member_values(edit, t, (*edit).previous, &raw mut m) {
        (*(*edit).ui).validation_error = wide_ptr!(
            "The member must have a positive length and a horizontal span of at least one inch."
        );
        drop(t);
        return;
    }
    (*(*edit).ui).validation_error = null_mut::<u16>();
    let mut keys: [*mut i8; 9] = [
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"_length".as_ptr().cast_mut(),
        c"bx".as_ptr().cast_mut(),
        c"bz".as_ptr().cast_mut(),
        c"ay".as_ptr().cast_mut(),
        c"by".as_ptr().cast_mut(),
        c"follow".as_ptr().cast_mut(),
        c"plumb".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
            sync_inspector_field(
                h,
                (*(*edit).ui).target,
                changes,
                t,
                *(&raw mut keys as *mut *mut i8).offset(i as isize),
            );
            i += 1;
        }
    }
    drop((*edit).previous);
    (*edit).previous = t;
}

#[no_mangle]
pub unsafe extern "C" fn frame_specification(mut o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    if strcmp(entity_group(plan(), o), c"framingLines".as_ptr().cast_mut()) == 0 {
        return line_specification(o);
    }
    let mut m: Timber = zeroed::<Timber>();
    if !read_timber(plan(), o, &raw mut m) {
        return false;
    }
    if m.parent.is_null() {
        drawn_timber(plan(), &raw mut m, o);
    }
    let draft: *mut Json = node(OBJECT);
    let roles: *mut Json = node(ARRAY);
    let names: *mut Json = get(app.lib.data, c"timberRoles".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(names) {
            {
                let name: *mut Json = at(names, i);
                setstr(
                    list_row(roles, str(name), null_mut::<i8>()),
                    c"id".as_ptr().cast_mut(),
                    (*name).key,
                );
            }
            i += 1;
        }
    }
    if get(names, m.role).is_null() {
        setstr(
            list_row(roles, m.role, null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            m.role,
        );
    }
    setstr(draft, c"role".as_ptr().cast_mut(), m.role);
    setstr(draft, c"size".as_ptr().cast_mut(), m.size);
    setstr(
        draft,
        c"label".as_ptr().cast_mut(),
        &raw mut m.label as *mut i8,
    );
    setstr(
        draft,
        c"follow".as_ptr().cast_mut(),
        text(o, c"follow".as_ptr().cast_mut()),
    );
    setbool(draft, c"plumb".as_ptr().cast_mut(), m.plumb);
    setnum(
        draft,
        c"plies".as_ptr().cast_mut(),
        fmax(1.0f64, m.plies as f64),
    );
    let base: f64 = num(m.level, c"elevation".as_ptr().cast_mut());
    let run0: f64 = hypot(m.b.x - m.a.x, m.b.z - m.a.z);
    let vertical: bool = run0 < 1.0f64 && fabs(m.a.y - m.b.y) >= 0.1f64;
    let mut values: [f64; 8] = [
        m.a.x,
        m.a.z,
        (m.a.y + top_offset(&raw mut m)) - base,
        m.b.x,
        m.b.z,
        (m.b.y + top_offset(&raw mut m)) - base,
        m.width,
        m.depth,
    ];
    let mut keys: [*mut i8; 8] = [
        c"ax".as_ptr().cast_mut(),
        c"az".as_ptr().cast_mut(),
        c"ay".as_ptr().cast_mut(),
        c"bx".as_ptr().cast_mut(),
        c"bz".as_ptr().cast_mut(),
        c"by".as_ptr().cast_mut(),
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            setnum(
                draft,
                *(&raw mut keys as *mut *mut i8).offset(i as isize),
                *(&raw mut values as *mut f64).offset(i as isize),
            );
            i += 1;
        }
    }
    let mut fields: [Setting; 18] = {
        let mut values = [zeroed::<Setting>(); 18];
        values[0] = Setting {
            page: wide_ptr!("Member"),
            path: c"role".as_ptr().cast_mut(),
            label: wide_ptr!("Role"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: roles,
        };
        values[1] = Setting {
            page: wide_ptr!("Member"),
            path: c"size".as_ptr().cast_mut(),
            label: wide_ptr!("Stock"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"2x3|2x4|2x6|2x8|2x10|2x12|I-9.5|I-11.875|I-14|I-16"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
        values[2] = Setting {
            page: wide_ptr!("Member"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Actual width"),
            type_: POSITIVE,
            initial: m.width,
            min: 0.01f64,
            max: 1200.0f64,
            ..zeroed()
        };
        values[3] = Setting {
            page: wide_ptr!("Member"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Actual depth"),
            type_: POSITIVE,
            initial: m.depth,
            min: 0.01f64,
            max: 1200.0f64,
            ..zeroed()
        };
        values[4] = Setting {
            page: wide_ptr!("Member"),
            path: c"plies".as_ptr().cast_mut(),
            label: wide_ptr!("Plies"),
            type_: INTEGER,
            initial: fmax(1.0f64, m.plies as f64),
            min: 1.0f64,
            max: 12.0f64,
            ..zeroed()
        };
        values[5] = Setting {
            page: wide_ptr!("Member"),
            path: c"plumb".as_ptr().cast_mut(),
            label: wide_ptr!("Plumb cuts"),
            type_: CHECK_BOX,
            initial: m.plumb as i32 as f64,
            ..zeroed()
        };
        values[6] = Setting {
            page: wide_ptr!("Member"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Plan label"),
            type_: LABEL,
            ..zeroed()
        };
        values
    };
    let mut n: i32 = 7;
    let keep: bool = !m.parent.is_null() && (frame_retained(plan(), m.group, m.parent) as i32) != 0;
    let mut owner: [i8; 512] = [0; 512];
    if !m.parent.is_null() {
        if m.group == FRAME_FLOOR || m.group == FRAME_CEILING {
            format_utf8!(
                ((&raw mut owner) as *mut i8),
                size_of::<[i8; 512]>(),
                c"%s platform of %.400s".as_ptr().cast_mut(),
                (if ((m).group == FRAME_FLOOR) {
                    c"Floor".as_ptr().cast_mut()
                } else {
                    c"Ceiling".as_ptr().cast_mut()
                }),
                text((m).parent, c"name".as_ptr().cast_mut())
            );
        } else {
            strcpy(
                &raw mut owner as *mut i8,
                if m.group == FRAME_WALL {
                    c"Wall framing".as_ptr().cast_mut()
                } else {
                    c"Roof plane framing".as_ptr().cast_mut()
                },
            );
        }
        setbool(draft, c"_retainAssembly".as_ptr().cast_mut(), keep);
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Member"),
            path: c"_source".as_ptr().cast_mut(),
            label: wide_ptr!("Built from"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut owner as *mut i8,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Member"),
            path: c"_retainAssembly".as_ptr().cast_mut(),
            label: wide_ptr!("Retain Framing"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Position"),
        path: c"ax".as_ptr().cast_mut(),
        label: if (vertical as i32) != 0 {
            wide_ptr!("X")
        } else {
            wide_ptr!("Start X")
        },
        type_: DISTANCE,
        ..zeroed()
    };
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Position"),
        path: c"az".as_ptr().cast_mut(),
        label: if (vertical as i32) != 0 {
            wide_ptr!("Y")
        } else {
            wide_ptr!("Start Y")
        },
        type_: DISTANCE,
        ..zeroed()
    };
    if vertical {
        setnum(
            draft,
            c"bottom".as_ptr().cast_mut(),
            fmin(m.a.y, m.b.y) - base,
        );
        setnum(draft, c"_height".as_ptr().cast_mut(), fabs(m.b.y - m.a.y));
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"_height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 0.1f64,
            max: 1000000.0f64,
            ..zeroed()
        };
    } else {
        setnum(draft, c"_length".as_ptr().cast_mut(), run0);
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"ay".as_ptr().cast_mut(),
            label: wide_ptr!("Start top above floor"),
            type_: DISTANCE,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"bx".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"bz".as_ptr().cast_mut(),
            label: wide_ptr!("End Y"),
            type_: DISTANCE,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"by".as_ptr().cast_mut(),
            label: wide_ptr!("End top above floor"),
            type_: DISTANCE,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Plan length"),
            type_: POSITIVE,
            initial: 0.0f64,
            min: 1.0f64,
            max: 1000000.0f64,
            ..zeroed()
        };
        if m.parent.is_null() {
            (*(&raw mut fields as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Position"),
                path: c"follow".as_ptr().cast_mut(),
                label: wide_ptr!("Follow"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"=Fixed|platform=Floor or ceiling|roof=Roof"
                    .as_ptr()
                    .cast_mut(),
                ..zeroed()
            };
        }
    }
    if !m.parent.is_null() {
        let note: *mut i8 = if (keep as i32) != 0 && (frame_auto(plan(), m.group) as i32) != 0 {
            c"Uncheck Retain Framing to restore automatic framing."
                .as_ptr()
                .cast_mut()
        } else {
            (if (keep as i32) != 0 {
                c"Kept during rebuilds".as_ptr().cast_mut()
            } else {
                (if o == app.preview_member {
                    c"Editing retains the assembly".as_ptr().cast_mut()
                } else {
                    c"Rebuilding replaces this member unless retained."
                        .as_ptr()
                        .cast_mut()
                })
            })
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Position"),
            path: c"_state".as_ptr().cast_mut(),
            label: wide_ptr!("Framing"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: note,
            ..zeroed()
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Framing Member Specification"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: n,
        on_edit: member_edited as *mut c_void,
        ..zeroed()
    };
    let mut edit: MemberEdit = MemberEdit {
        ui: &raw mut ui,
        original: m,
        previous: copy(draft),
        vertical: vertical,
    };
    ui.context = &raw mut edit as *mut c_void;
    let initial: u64 = json_stamp(0u64, draft);
    if inspect_settings(&raw mut ui) {
        let mut result: Timber = zeroed::<Timber>();
        if !member_values(&raw mut edit, draft, edit.previous, &raw mut result) {
            changed(false);
        } else if json_stamp(0u64, draft) != initial {
            let live: bool = o == app.preview_member;
            let retain: bool = flag(draft, c"_retainAssembly".as_ptr().cast_mut());
            if (keep as i32) != 0 && !retain && (frame_auto(plan(), m.group) as i32) != 0 {
                select_one(null_mut::<Json>());
                changed(retain_frame(plan(), m.group, m.parent, false));
            } else if (live as i32) != 0 && (!selected(o) || !resolve_frame_edit()) {
                changed(false);
            } else if !live
                && !m.parent.is_null()
                && (keep as i32) != (retain as i32)
                && !set_retained(plan(), m.group, m.parent, retain)
            {
                changed(false);
            } else {
                if live {
                    o = app.sel;
                }
                if m.parent.is_null() {
                    if (*text(draft, c"follow".as_ptr().cast_mut())) != 0 {
                        setstr(
                            o,
                            c"follow".as_ptr().cast_mut(),
                            text(draft, c"follow".as_ptr().cast_mut()),
                        );
                    } else {
                        unset(o, c"follow".as_ptr().cast_mut());
                    }
                }
                changed(
                    (write_timber(plan(), &raw mut result, o)
                        != (null_mut::<c_void>() as *mut Json)),
                );
            }
        } else if visiting_specs() {
            changed(true);
        }
    }
    drop(edit.previous);
    drop(roles);
    drop(draft);
    return true;
}
