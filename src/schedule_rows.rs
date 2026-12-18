use crate::*;
#[no_mangle]
pub unsafe extern "C" fn schedule_definition(key: *mut i8) -> *mut Json {
    return find_id(get(app.lib.data, c"schedules".as_ptr().cast_mut()), key);
}

unsafe fn value(o: *mut Json, key: *mut i8, fallback: *mut i8) -> *mut i8 {
    let s: *mut i8 = text(o, key);
    return if (*s as i32) != 0 { s } else { fallback };
}

unsafe fn append_unique(r: *mut Json, key: *mut i8, s: *mut i8, sep: *mut i8) {
    if (*s) == 0 {
        return;
    }
    let mut part_key: [i8; 80] = [0; 80];
    snprintf(
        &raw mut part_key as *mut i8,
        size_of::<[i8; 80]>(),
        c"_values_%s".as_ptr().cast_mut(),
        key,
    );
    let values: *mut Json = ensure(r, &raw mut part_key as *mut i8, ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(values) {
            if strcmp(str(at(values, i)), s) == 0 {
                return;
            }
            i += 1;
        }
    }
    let prev: *mut i8 = text(r, key);
    if strlen(prev) + strlen(s) + strlen(sep) >= 4096usize {
        return;
    }
    push(values, string_value(s));
    let mut out: [i8; 4096] = [0; 4096];
    snprintf(
        &raw mut out as *mut i8,
        size_of::<[i8; 4096]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        prev,
        if (*prev as i32) != 0 {
            sep
        } else {
            c"".as_ptr().cast_mut()
        },
        s,
    );
    setstr(r, key, &raw mut out as *mut i8);
}

unsafe fn dimension_text(p: *mut Json, row: *mut Json, key: *mut i8, x: f64) {
    let mut buf: [i8; 64] = [0; 64];
    plan_length(&raw mut buf as *mut i8, x, p);
    setstr(row, key, &raw mut buf as *mut i8);
}

unsafe fn size_text(p: *mut Json, r: *mut Json, key: *mut i8, a: f64, b: f64, c: f64) {
    let mut w: [i8; 64] = [0; 64];
    let mut d: [i8; 64] = [0; 64];
    let mut h: [i8; 64] = [0; 64];
    let mut size: [i8; 208] = [0; 208];
    plan_length(&raw mut w as *mut i8, a, p);
    plan_length(&raw mut d as *mut i8, b, p);
    plan_length(&raw mut h as *mut i8, c, p);
    if c > 0.0f64 {
        snprintf(
            &raw mut size as *mut i8,
            size_of::<[i8; 208]>(),
            c"%s \xc3\x97 %s \xc3\x97 %s".as_ptr().cast_mut(),
            &raw mut w as *mut i8,
            &raw mut d as *mut i8,
            &raw mut h as *mut i8,
        );
    } else {
        snprintf(
            &raw mut size as *mut i8,
            size_of::<[i8; 208]>(),
            c"%s \xc3\x97 %s".as_ptr().cast_mut(),
            &raw mut w as *mut i8,
            &raw mut d as *mut i8,
        );
    }
    setstr(r, key, &raw mut size as *mut i8);
}

unsafe extern "C" fn sort_location(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Room = *(x as *mut *mut Room);
    let b: *mut Room = *(y as *mut *mut Room);
    let mut diff: f64 = (*a).label.y - (*b).label.y;
    if fabs(diff) < 0.0001f64 {
        diff = (*a).label.x - (*b).label.x;
    }
    return (((diff > 0.0f64) as i32) - ((diff < 0.0f64) as i32));
}

unsafe fn finish_label(p: *mut Json, o: *mut Json, key: *mut i8, fallback: *mut i8) -> *mut i8 {
    let mut mat: *mut i8 = surface_override(p, o, key);
    if mat.is_null() || (*mat) == 0 {
        mat = fallback;
    }
    return value(
        material_def(app.lib, p, mat),
        c"name".as_ptr().cast_mut(),
        mat,
    );
}

unsafe fn room_rows(p: *mut Json, l: *mut Json, f: *mut Faces, floor: i32, rows: *mut Json) {
    let ordered: *mut *mut Room = (resize(
        null_mut::<c_void>(),
        (size_of::<*mut Room>() * (((*f).n + 1) as usize)),
    ) as *mut *mut Room);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*f).n {
            if (*(*f).room.offset(i as isize)).area >= 144.0f64 {
                (*ordered.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = (*f).room.offset(i as isize);
            }
            i += 1;
        }
    }
    qsort(
        ordered as *mut c_void,
        n as usize,
        size_of::<*mut Room>(),
        sort_location as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        while i < n && count(rows) < 8192 {
            {
                let room: *mut Room = *ordered.offset(i as isize);
                let index: i32 = room.offset_from((*f).room) as i32;
                let r: *mut Json = push(rows, node(OBJECT));
                let tag: *mut Json = (*room).tag;
                let kind: *mut i8 = room_kind(app.lib, p, tag);
                let type_: *mut i8 = text(tag, c"type".as_ptr().cast_mut());
                let exterior: bool = strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0;
                let open: bool = strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0;
                let mut number0: [i8; 40] = [0; 40];
                snprintf(
                    &raw mut number0 as *mut i8,
                    size_of::<[i8; 40]>(),
                    c"%d%02d".as_ptr().cast_mut(),
                    floor,
                    i + 1,
                );
                setstr(r, c"no".as_ptr().cast_mut(), &raw mut number0 as *mut i8);
                setstr(r, c"name".as_ptr().cast_mut(), room_name(app.lib, p, tag));
                setstr(
                    r,
                    c"floor".as_ptr().cast_mut(),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                if !(strcmp(type_, c"unspecified".as_ptr().cast_mut()) == 0) {
                    let label: *mut i8 = text(
                        find_id(get(app.lib.data, c"rooms".as_ptr().cast_mut()), type_),
                        c"label".as_ptr().cast_mut(),
                    );
                    setstr(
                        r,
                        c"type".as_ptr().cast_mut(),
                        value(
                            get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), type_),
                            c"label".as_ptr().cast_mut(),
                            label,
                        ),
                    );
                }
                setnum(r, c"area".as_ptr().cast_mut(), (*room).area);
                let mut len: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < (*room).n {
                        {
                            len += dist(
                                *(*room).p.offset(j as isize),
                                *(*room).p.offset(((j + 1) % (*room).n) as isize),
                            );
                            if exterior {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let e: Stretch = *(*f)
                                .edge
                                .offset(((*(*room).edges.offset(j as isize)) / 2) as isize);
                            let left: bool = e.left == index;
                            let side: *mut i8 = if (left as i32) != 0 {
                                c"left".as_ptr().cast_mut()
                            } else {
                                c"right".as_ptr().cast_mut()
                            };
                            let mut slot: [i8; 128] = [0; 128];
                            let mut mat: *mut i8 = surface_override(p, e.wall, side);
                            if mat.is_null() || (*mat) == 0 {
                                mat = surface_default(app.lib, p, e.wall, side);
                            }
                            if mat.is_null() || (*mat) == 0 {
                                mat = c"paint-white".as_ptr().cast_mut();
                            }
                            if face_slot(f, e.wall, left, index, &raw mut slot as *mut i8) {
                                let override_: *mut i8 =
                                    surface_override(p, e.wall, &raw mut slot as *mut i8);
                                if !override_.is_null() && (*override_ as i32) != 0 {
                                    mat = override_;
                                }
                            }
                            append_unique(
                                r,
                                c"wallFinish".as_ptr().cast_mut(),
                                value(
                                    material_def(app.lib, p, mat),
                                    c"name".as_ptr().cast_mut(),
                                    mat,
                                ),
                                c", ".as_ptr().cast_mut(),
                            );
                        }
                        j += 1;
                    }
                }
                setnum(r, c"perimeter".as_ptr().cast_mut(), len);
                setstr(
                    r,
                    c"finish".as_ptr().cast_mut(),
                    if (open as i32) != 0 {
                        c"-".as_ptr().cast_mut()
                    } else {
                        finish_label(
                            p,
                            tag,
                            c"floor".as_ptr().cast_mut(),
                            value(
                                get(tag, c"typeApplied".as_ptr().cast_mut()),
                                c"floor".as_ptr().cast_mut(),
                                c"floor-oak".as_ptr().cast_mut(),
                            ),
                        )
                    },
                );
                if !exterior && !(strcmp(kind, c"attic".as_ptr().cast_mut()) == 0) {
                    let h: f64 = ceiling_base(f, index, num(l, c"height".as_ptr().cast_mut()));
                    setnum(r, c"ceiling".as_ptr().cast_mut(), h);
                    setnum(
                        r,
                        c"volume".as_ptr().cast_mut(),
                        if units(p) >= MM {
                            (round(((*room).area * h) / 6102.374409473228f64) / 10.0f64)
                        } else {
                            round(((*room).area * h) / 1728.0f64)
                        },
                    );
                    if !open {
                        setstr(
                            r,
                            c"ceilingFinish".as_ptr().cast_mut(),
                            finish_label(
                                p,
                                tag,
                                c"ceiling".as_ptr().cast_mut(),
                                c"paint-ceiling".as_ptr().cast_mut(),
                            ),
                        );
                    }
                }
                let mold: *mut Json = room_moldings(app.lib, p, tag);
                {
                    let mut k: i32 = 0;
                    while k < count(mold) {
                        {
                            let m: *mut Json = at(mold, k);
                            let key: *mut i8 = text(m, c"type".as_ptr().cast_mut());
                            let profile: *mut i8 = text(m, c"profile".as_ptr().cast_mut());
                            if strcmp(key, c"base".as_ptr().cast_mut()) == 0
                                || strcmp(key, c"crown".as_ptr().cast_mut()) == 0
                            {
                                let def: *mut Json = find_id(
                                    property(app.lib.data, c"trim.profiles".as_ptr().cast_mut()),
                                    profile,
                                );
                                append_unique(
                                    r,
                                    key,
                                    value(def, c"label".as_ptr().cast_mut(), profile),
                                    c", ".as_ptr().cast_mut(),
                                );
                            }
                        }
                        k += 1;
                    }
                }
                drop(mold);
                let mut fallbacks: [*mut i8; 6] = [
                    c"base".as_ptr().cast_mut(),
                    c"crown".as_ptr().cast_mut(),
                    c"ceiling".as_ptr().cast_mut(),
                    c"ceilingFinish".as_ptr().cast_mut(),
                    c"wallFinish".as_ptr().cast_mut(),
                    c"volume".as_ptr().cast_mut(),
                ];
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                        if get(r, *(&raw mut fallbacks as *mut *mut i8).offset(k as isize))
                            .is_null()
                        {
                            setstr(
                                r,
                                *(&raw mut fallbacks as *mut *mut i8).offset(k as isize),
                                c"-".as_ptr().cast_mut(),
                            );
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(ordered as *mut c_void);
}

unsafe extern "C" fn by_type(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Json = *(x as *mut *mut Json);
    let b: *mut Json = *(y as *mut *mut Json);
    let diff: i32 = _stricmp(
        text(a, c"type".as_ptr().cast_mut()),
        text(b, c"type".as_ptr().cast_mut()),
    );
    if diff != 0 {
        return diff;
    }
    let mut delta: f64 =
        num(b, c"_thick".as_ptr().cast_mut()) - num(a, c"_thick".as_ptr().cast_mut());
    if delta == 0.0 {
        delta = num(a, c"_index".as_ptr().cast_mut()) - num(b, c"_index".as_ptr().cast_mut());
    }
    return (((delta > 0.0f64) as i32) - ((delta < 0.0f64) as i32));
}

unsafe extern "C" fn by_name(x: *mut c_void, y: *mut c_void) -> i32 {
    return _stricmp(
        text(*(x as *mut *mut Json), c"name".as_ptr().cast_mut()),
        text(*(y as *mut *mut Json), c"name".as_ptr().cast_mut()),
    );
}

unsafe fn wall_rows(p: *mut Json, l: *mut Json, f: *mut Faces, rows: *mut Json) {
    let start: i32 = count(rows);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(rows) >= 8192 {
                    break 'cycle1;
                }
                let r: *mut Json = push(rows, node(OBJECT));
                let type_: *mut Json = find_id(
                    get(p, c"wallTypes".as_ptr().cast_mut()),
                    text(w, c"typeId".as_ptr().cast_mut()),
                );
                let kind: *mut i8 = value(
                    get(app.lib.data, c"wallKinds".as_ptr().cast_mut()),
                    text(w, c"kind".as_ptr().cast_mut()),
                    if (is(w, c"kind".as_ptr().cast_mut(), c"half".as_ptr().cast_mut()) as i32) != 0
                    {
                        c"Half Wall".as_ptr().cast_mut()
                    } else {
                        c"Wall".as_ptr().cast_mut()
                    },
                );
                setstr(r, c"kind".as_ptr().cast_mut(), kind);
                setstr(
                    r,
                    c"type".as_ptr().cast_mut(),
                    value(type_, c"name".as_ptr().cast_mut(), kind),
                );
                setstr(
                    r,
                    c"floor".as_ptr().cast_mut(),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                setnum(r, c"_index".as_ptr().cast_mut(), i as f64);
                setnum(
                    r,
                    c"_thick".as_ptr().cast_mut(),
                    num(w, c"thickness".as_ptr().cast_mut()),
                );
                dimension_text(
                    p,
                    r,
                    c"thickness".as_ptr().cast_mut(),
                    num(w, c"thickness".as_ptr().cast_mut()),
                );
                dimension_text(
                    p,
                    r,
                    c"height".as_ptr().cast_mut(),
                    num(w, c"height".as_ptr().cast_mut()),
                );
                let len: f64 = length(vec(w));
                setnum(r, c"length".as_ptr().cast_mut(), len);
                setnum(
                    r,
                    c"area".as_ptr().cast_mut(),
                    len * (wall_top(w, 0.0f64) + wall_top(w, len)) * 0.5f64,
                );
                let mut ext: bool = (*text(w, c"extSide".as_ptr().cast_mut()) as i32) != 0;
                {
                    let mut j: i32 = 0;
                    while !ext && j < (*f).edges {
                        {
                            let e: Stretch = *(*f).edge.offset(j as isize);
                            if e.wall == w
                                && (dim_exterior(e) != 0
                                    || ((is(
                                        w,
                                        c"kind".as_ptr().cast_mut(),
                                        c"deck-railing".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                        && ((e.left >= 0) as i32) != ((e.right >= 0) as i32)))
                            {
                                ext = true;
                            }
                        }
                        j += 1;
                    }
                }
                setstr(
                    r,
                    c"location".as_ptr().cast_mut(),
                    if (ext as i32) != 0 {
                        c"Exterior".as_ptr().cast_mut()
                    } else {
                        c"Interior".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
    if count(rows) > start {
        qsort(
            (*rows).child.offset(start as isize) as *mut c_void,
            (count(rows) - start) as usize,
            size_of::<*mut Json>(),
            by_type as *mut c_void,
        );
    }
    {
        let mut i: i32 = start;
        while i < count(rows) {
            {
                let mut mark: [i8; 32] = [0; 32];
                snprintf(
                    &raw mut mark as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"W%02d".as_ptr().cast_mut(),
                    i + 1,
                );
                setstr(
                    at(rows, i),
                    c"no".as_ptr().cast_mut(),
                    &raw mut mark as *mut i8,
                );
            }
            i += 1;
        }
    }
}

unsafe fn room_at_label(p: *mut Json, f: *mut Faces, pos: V) -> *mut i8 {
    let room: i32 = room_at(f, pos);
    return if room >= 0 {
        room_name(app.lib, p, (*(*f).room.offset(room as isize)).tag)
    } else {
        c"".as_ptr().cast_mut()
    };
}

unsafe fn furniture_rows(p: *mut Json, l: *mut Json, f: *mut Faces, rows: *mut Json) {
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let first: i32 = count(rows);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let item: *mut Json = definition(app.lib, o);
                let category: *mut i8 = text(item, c"category".as_ptr().cast_mut());
                if strncmp(category, c"Furniture".as_ptr().cast_mut(), 9usize) != 0
                    && strncmp(category, c"Decor".as_ptr().cast_mut(), 5usize) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(rows) >= 8192 {
                    break 'cycle1;
                }
                let subcat: *mut i8 = strchr(category, 47);
                let r: *mut Json = push(rows, node(OBJECT));
                setstr(
                    r,
                    c"name".as_ptr().cast_mut(),
                    value(
                        o,
                        c"label".as_ptr().cast_mut(),
                        text(item, c"name".as_ptr().cast_mut()),
                    ),
                );
                setstr(
                    r,
                    c"category".as_ptr().cast_mut(),
                    if !subcat.is_null() {
                        subcat.offset(1isize)
                    } else {
                        category
                    },
                );
                size_text(
                    p,
                    r,
                    c"size".as_ptr().cast_mut(),
                    num(o, c"width".as_ptr().cast_mut()),
                    num(o, c"depth".as_ptr().cast_mut()),
                    num(o, c"height".as_ptr().cast_mut()),
                );
                setstr(
                    r,
                    c"floor".as_ptr().cast_mut(),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                setstr(r, c"room".as_ptr().cast_mut(), room_at_label(p, f, xy(o)));
            }
            i += 1;
        }
    }
    if count(rows) > first {
        qsort(
            (*rows).child.offset(first as isize) as *mut c_void,
            (count(rows) - first) as usize,
            size_of::<*mut Json>(),
            by_name as *mut c_void,
        );
    }
    {
        let mut i: i32 = first;
        while i < count(rows) {
            {
                let mut mark: [i8; 32] = [0; 32];
                snprintf(
                    &raw mut mark as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"F%02d".as_ptr().cast_mut(),
                    i + 1,
                );
                setstr(
                    at(rows, i),
                    c"no".as_ptr().cast_mut(),
                    &raw mut mark as *mut i8,
                );
            }
            i += 1;
        }
    }
}

unsafe fn notes_for_level(
    p: *mut Json,
    l: *mut Json,
    f: *mut Faces,
    rows: *mut Json,
    numbers: *mut Json,
) {
    let items: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                    || !is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        if count(numbers) != 0 {
                            c"note".as_ptr().cast_mut()
                        } else {
                            c"callout".as_ptr().cast_mut()
                        },
                    )
                    || get(o, c"at".as_ptr().cast_mut()).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(rows) >= 8192 {
                    break 'cycle1;
                }
                let r: *mut Json = push(rows, node(OBJECT));
                setnum(
                    r,
                    c"no".as_ptr().cast_mut(),
                    number(numbers, id(o), count(rows) as f64),
                );
                let s: *mut i8 = expand_text(p, id(l), text(o, c"text".as_ptr().cast_mut()));
                {
                    let mut c: *mut i8 = s;
                    while (*c) != 0 {
                        if (*c as i32) == 10 || (*c as i32) == 13 {
                            (*c) = 32 as i8;
                        }
                        c = c.add(1);
                    }
                }
                setstr(r, c"note".as_ptr().cast_mut(), s);
                free(s as *mut c_void);
                setstr(
                    r,
                    c"floor".as_ptr().cast_mut(),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                setstr(
                    r,
                    c"room".as_ptr().cast_mut(),
                    room_at_label(p, f, pt(o, c"at".as_ptr().cast_mut())),
                );
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn by_number(x: *mut c_void, y: *mut c_void) -> i32 {
    let d: f64 = num(*(x as *mut *mut Json), c"no".as_ptr().cast_mut())
        - num(*(y as *mut *mut Json), c"no".as_ptr().cast_mut());
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn opening_size(p: *mut Json, o: *mut Json, size: *mut i8) {
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let h: f64 = num(o, c"height".as_ptr().cast_mut());
    if units(p) >= MM {
        snprintf(
            size,
            80usize,
            c"%.0fx%.0f".as_ptr().cast_mut(),
            round(w * 25.4f64),
            round(h * 25.4f64),
        );
    } else {
        let a: i32 = clamp(round(w), 0.0f64, 10000000.0f64) as i32;
        let b: i32 = clamp(round(h), 0.0f64, 10000000.0f64) as i32;
        snprintf(
            size,
            80usize,
            c"%d%d%d%d".as_ptr().cast_mut(),
            a / 12,
            a % 12,
            b / 12,
            b % 12,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn bay_components(o: *mut Json) -> *mut Json {
    let spec: *mut Json = definition(app.lib, o);
    if !is(
        spec,
        c"family".as_ptr().cast_mut(),
        c"bow".as_ptr().cast_mut(),
    ) && !is(
        spec,
        c"family".as_ptr().cast_mut(),
        c"bay".as_ptr().cast_mut(),
    ) && !is(
        spec,
        c"family".as_ptr().cast_mut(),
        c"box".as_ptr().cast_mut(),
    ) {
        return null_mut::<Json>();
    }
    let r: *mut Json = opening_details(o);
    if is(
        r,
        c"bayLabel".as_ptr().cast_mut(),
        c"single".as_ptr().cast_mut(),
    ) {
        drop(r);
        return null_mut::<Json>();
    }
    let mut points: [V; 13] = [zeroed::<V>(); 13];
    let n: i32 = bay_profile(o, r, &raw mut points as *mut V);
    let parts: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let width: f64 = dist(
                    *(&raw mut points as *mut V).offset(i as isize),
                    *(&raw mut points as *mut V).offset((i + 1) as isize),
                ) - (if i != 0 { 1.75f64 } else { 0.5f64 })
                    - (if i + 1 == n { 0.5f64 } else { 1.75f64 });
                if width < 6.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let style: *mut i8 = bay_style(r, i, n);
                let part: *mut Json = push(parts, node(OBJECT));
                let mut buf: [i8; 640] = [0; 640];
                snprintf(
                    &raw mut buf as *mut i8,
                    size_of::<[i8; 640]>(),
                    c"%s#%d".as_ptr().cast_mut(),
                    id(o),
                    i,
                );
                setstr(part, c"id".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                setstr(
                    part,
                    c"wallId".as_ptr().cast_mut(),
                    text(o, c"wallId".as_ptr().cast_mut()),
                );
                setstr(
                    part,
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                );
                setstr(part, c"style".as_ptr().cast_mut(), style);
                setstr(
                    part,
                    c"partOf".as_ptr().cast_mut(),
                    text(spec, c"label".as_ptr().cast_mut()),
                );
                setnum(part, c"width".as_ptr().cast_mut(), round(width));
                setnum(
                    part,
                    c"height".as_ptr().cast_mut(),
                    num(o, c"height".as_ptr().cast_mut()),
                );
                setnum(
                    part,
                    c"sill".as_ptr().cast_mut(),
                    num(o, c"sill".as_ptr().cast_mut()),
                );
                setnum(
                    part,
                    c"offset".as_ptr().cast_mut(),
                    num(o, c"offset".as_ptr().cast_mut()),
                );
                setstr(
                    part,
                    c"glass".as_ptr().cast_mut(),
                    value(
                        o,
                        c"glass".as_ptr().cast_mut(),
                        text(r, c"glass".as_ptr().cast_mut()),
                    ),
                );
                setstr(
                    part,
                    c"lites".as_ptr().cast_mut(),
                    value(
                        o,
                        c"lites".as_ptr().cast_mut(),
                        text(r, c"lites".as_ptr().cast_mut()),
                    ),
                );
                setpt(
                    part,
                    c"a".as_ptr().cast_mut(),
                    *(&raw mut points as *mut V).offset(i as isize),
                );
                setpt(
                    part,
                    c"b".as_ptr().cast_mut(),
                    *(&raw mut points as *mut V).offset((i + 1) as isize),
                );
            }
            i += 1;
        }
    }
    drop(r);
    return parts;
}

unsafe fn handing(o: *mut Json, r: *mut Json, spec: *mut Json) -> *mut i8 {
    let right: bool = flag(o, c"hingeAtB".as_ptr().cast_mut());
    let pair: bool = flag(r, c"pair".as_ptr().cast_mut());
    let n: i32 = number(spec, c"panels".as_ptr().cast_mut(), 1.0f64) as i32;
    if (is(
        r,
        c"family".as_ptr().cast_mut(),
        c"hinged".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"entry".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"shower".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return if (pair as i32) != 0 {
            c"Pair".as_ptr().cast_mut()
        } else {
            (if (right as i32) == (flag(o, c"swingRight".as_ptr().cast_mut()) as i32) {
                c"RH".as_ptr().cast_mut()
            } else {
                c"LH".as_ptr().cast_mut()
            })
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"double".as_ptr().cast_mut(),
    ) {
        return c"Pair".as_ptr().cast_mut();
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    ) {
        return if n == 3 {
            c"OXO".as_ptr().cast_mut()
        } else {
            (if (right as i32) != 0 {
                c"OX".as_ptr().cast_mut()
            } else {
                c"XO".as_ptr().cast_mut()
            })
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"bypass".as_ptr().cast_mut(),
    ) {
        return c"Bypass".as_ptr().cast_mut();
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"pocket".as_ptr().cast_mut(),
    ) {
        return if (pair as i32) != 0 {
            c"Pair".as_ptr().cast_mut()
        } else {
            (if (right as i32) != 0 {
                c"Pocket right".as_ptr().cast_mut()
            } else {
                c"Pocket left".as_ptr().cast_mut()
            })
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"bifold".as_ptr().cast_mut(),
    ) {
        return if num(r, c"bifoldPanels".as_ptr().cast_mut()) == 4.0f64 {
            c"Pair".as_ptr().cast_mut()
        } else {
            (if (right as i32) != 0 {
                c"RH".as_ptr().cast_mut()
            } else {
                c"LH".as_ptr().cast_mut()
            })
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"barn".as_ptr().cast_mut(),
    ) {
        return if (right as i32) != 0 {
            c"Slides right".as_ptr().cast_mut()
        } else {
            c"Slides left".as_ptr().cast_mut()
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"garage".as_ptr().cast_mut(),
    ) {
        return c"Overhead".as_ptr().cast_mut();
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"casement".as_ptr().cast_mut(),
    ) {
        return if n == 1 {
            (if (right as i32) != 0 {
                c"RH".as_ptr().cast_mut()
            } else {
                c"LH".as_ptr().cast_mut()
            })
        } else {
            (if n == 2 {
                c"LH/RH".as_ptr().cast_mut()
            } else {
                c"LH/F/RH".as_ptr().cast_mut()
            })
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"win-sliding".as_ptr().cast_mut(),
    ) {
        return if n == 3 {
            c"XOX".as_ptr().cast_mut()
        } else {
            c"XO".as_ptr().cast_mut()
        };
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"awning".as_ptr().cast_mut(),
    ) {
        return c"Top hinged".as_ptr().cast_mut();
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"hopper".as_ptr().cast_mut(),
    ) {
        return c"Bottom hinged".as_ptr().cast_mut();
    }
    if (is(
        r,
        c"family".as_ptr().cast_mut(),
        c"single-hung".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"double-hung".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return c"Hung".as_ptr().cast_mut();
    }
    return c"-".as_ptr().cast_mut();
}

unsafe fn opening_name(row: *mut Json, o: *mut Json, r: *mut Json, spec: *mut Json) {
    let parts: *mut Json = opening_parts(o);
    let mut label: [i8; 2048] = [0; 2048];
    if !parts.is_null() {
        strcpy(
            &raw mut label as *mut i8,
            c"Mulled Unit (".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(parts) {
                {
                    let name: *mut i8 = text(
                        definition(app.lib, at(parts, i)),
                        c"label".as_ptr().cast_mut(),
                    );
                    let n: usize = strlen(&raw mut label as *mut i8);
                    if (n + strlen(name) + (6u64 as usize) >= size_of::<[i8; 2048]>()) {
                        break 'cycle1;
                    }
                    snprintf(
                        (&raw mut label as *mut i8).offset(n as isize),
                        size_of::<[i8; 2048]>() - n,
                        c"%s%s".as_ptr().cast_mut(),
                        if i != 0 {
                            c" + ".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        name,
                    );
                }
                i += 1;
            }
        }
        strcat(&raw mut label as *mut i8, c")".as_ptr().cast_mut());
        drop(parts);
    } else {
        let title: *mut i8 = text(spec, c"label".as_ptr().cast_mut());
        let mut pair: bool = (flag(r, c"pair".as_ptr().cast_mut()) as i32) != 0
            && ((is(
                r,
                c"family".as_ptr().cast_mut(),
                c"hinged".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || (is(
                    r,
                    c"family".as_ptr().cast_mut(),
                    c"pocket".as_ptr().cast_mut(),
                ) as i32)
                    != 0);
        {
            let place = &raw mut pair;
            *place = ((*place as i32)
                | ((num(r, c"bifoldPanels".as_ptr().cast_mut()) == 4.0f64
                    && strstr(title, c"Double".as_ptr().cast_mut()).is_null())
                    as i32))
                != 0;
            *place
        };
        let arch: bool = num(r, c"rise".as_ptr().cast_mut()) > 0.0f64
            && strstr(title, c"Arch".as_ptr().cast_mut()).is_null()
            && strstr(title, c"Round".as_ptr().cast_mut()).is_null()
            && strstr(title, c"Eyebrow".as_ptr().cast_mut()).is_null();
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 2048]>(),
            c"%s%s%s%s%s".as_ptr().cast_mut(),
            if (pair as i32) != 0 {
                c"Double ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            title,
            if (arch as i32) != 0 {
                c" (".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            if (arch as i32) != 0 {
                text(r, c"arch".as_ptr().cast_mut())
            } else {
                c"".as_ptr().cast_mut()
            },
            if (arch as i32) != 0 {
                c" top)".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
        if (*text(o, c"partOf".as_ptr().cast_mut())) != 0 {
            snprintf(
                &raw mut label as *mut i8,
                size_of::<[i8; 2048]>(),
                c"%s (%s component)".as_ptr().cast_mut(),
                title,
                text(o, c"partOf".as_ptr().cast_mut()),
            );
        }
    }
    setstr(row, c"style".as_ptr().cast_mut(), &raw mut label as *mut i8);
}

unsafe fn opening_row(
    p: *mut Json,
    l: *mut Json,
    floor: i32,
    w: *mut Json,
    o: *mut Json,
    faces: *mut Faces,
    rows: *mut Json,
    sum: bool,
) {
    if count(rows) >= 8192 {
        return;
    }
    let mut a: *mut Json = node(OBJECT);
    let r: *mut Json = opening_details(o);
    let spec: *mut Json = definition(app.lib, o);
    let window: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    );
    let mut sides: [i32; 2] = [0; 2];
    let exterior: bool = opening_rooms(faces, w, o, &raw mut sides as *mut i32);
    let mut size: [i8; 80] = [0; 80];
    opening_size(p, o, &raw mut size as *mut i8);
    setstr(
        a,
        c"size".as_ptr().cast_mut(),
        value(
            o,
            c"labelText".as_ptr().cast_mut(),
            &raw mut size as *mut i8,
        ),
    );
    dimension_text(
        p,
        a,
        c"width".as_ptr().cast_mut(),
        num(o, c"width".as_ptr().cast_mut()),
    );
    dimension_text(
        p,
        a,
        c"height".as_ptr().cast_mut(),
        num(o, c"height".as_ptr().cast_mut()),
    );
    opening_name(a, o, r, spec);
    setstr(a, c"swing".as_ptr().cast_mut(), handing(o, r, spec));
    let glazed: bool = (flag(spec, c"glazed".as_ptr().cast_mut()) as i32) != 0
        || ((is(
            r,
            c"family".as_ptr().cast_mut(),
            c"garage".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (flag(r, c"garageWindows".as_ptr().cast_mut()) as i32) != 0);
    let mut glass: [i8; 128] = [
        45i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if glazed {
        let lites: bool = !is(r, c"lites".as_ptr().cast_mut(), c"none".as_ptr().cast_mut())
            && (*text(r, c"lites".as_ptr().cast_mut()) as i32) != 0;
        snprintf(
            &raw mut glass as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s%s%s%s".as_ptr().cast_mut(),
            if (is(
                r,
                c"glass".as_ptr().cast_mut(),
                c"frosted".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Frosted".as_ptr().cast_mut()
            } else {
                (if (is(
                    r,
                    c"glass".as_ptr().cast_mut(),
                    c"tinted".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"Tinted".as_ptr().cast_mut()
                } else {
                    c"Clear".as_ptr().cast_mut()
                })
            },
            if (lites as i32) != 0 {
                c", ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            if (lites as i32) != 0 {
                text(r, c"lites".as_ptr().cast_mut())
            } else {
                c"".as_ptr().cast_mut()
            },
            if (lites as i32) != 0 {
                c" lites".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    }
    setstr(a, c"glass".as_ptr().cast_mut(), &raw mut glass as *mut i8);
    if (flag(r, c"tempered".as_ptr().cast_mut()) as i32) != 0
        && ((glazed as i32) != 0 || (window as i32) != 0)
    {
        append_unique(
            a,
            c"notes".as_ptr().cast_mut(),
            c"Tempered".as_ptr().cast_mut(),
            c", ".as_ptr().cast_mut(),
        );
    }
    if (window as i32) != 0 && (flag(r, c"egress".as_ptr().cast_mut()) as i32) != 0 {
        append_unique(
            a,
            c"notes".as_ptr().cast_mut(),
            c"Egress".as_ptr().cast_mut(),
            c", ".as_ptr().cast_mut(),
        );
    }
    if !window && (flag(r, c"fireDoor".as_ptr().cast_mut()) as i32) != 0 {
        append_unique(
            a,
            c"notes".as_ptr().cast_mut(),
            c"Fire door".as_ptr().cast_mut(),
            c", ".as_ptr().cast_mut(),
        );
    }
    if get(a, c"notes".as_ptr().cast_mut()).is_null() {
        setstr(a, c"notes".as_ptr().cast_mut(), c"-".as_ptr().cast_mut());
    }
    if window {
        dimension_text(
            p,
            a,
            c"sill".as_ptr().cast_mut(),
            num(o, c"sill".as_ptr().cast_mut()),
        );
        dimension_text(
            p,
            a,
            c"top".as_ptr().cast_mut(),
            num(o, c"height".as_ptr().cast_mut()) + num(o, c"sill".as_ptr().cast_mut()),
        );
        let mut u: [i8; 32] = [
            45i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0,
        ];
        if !get(r, c"uFactor".as_ptr().cast_mut()).is_null()
            && (*get(r, c"uFactor".as_ptr().cast_mut())).kind == NUMBER
        {
            snprintf(
                &raw mut u as *mut i8,
                size_of::<[i8; 32]>(),
                c"%.2f".as_ptr().cast_mut(),
                num(r, c"uFactor".as_ptr().cast_mut()),
            );
        }
        setstr(a, c"ufactor".as_ptr().cast_mut(), &raw mut u as *mut i8);
    }
    setstr(
        a,
        c"location".as_ptr().cast_mut(),
        if (exterior as i32) != 0 {
            c"Exterior".as_ptr().cast_mut()
        } else {
            c"Interior".as_ptr().cast_mut()
        },
    );
    setnum(
        a,
        c"_width".as_ptr().cast_mut(),
        num(o, c"width".as_ptr().cast_mut()),
    );
    setnum(
        a,
        c"_height".as_ptr().cast_mut(),
        num(o, c"height".as_ptr().cast_mut()),
    );
    let mut hit: *mut Json = null_mut::<Json>();
    if sum {
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(rows) {
                {
                    let b: *mut Json = at(rows, i);
                    let mut same: bool = true;
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(a) {
                            {
                                let field: *mut Json = at(a, j);
                                let other: *mut Json = get(b, (*field).key);
                                if other.is_null()
                                    || (*other).number != (*field).number
                                    || !(strcmp(str(other), str(field)) == 0)
                                {
                                    same = false;
                                    break 'cycle2;
                                }
                            }
                            j += 1;
                        }
                    }
                    if same {
                        hit = b;
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
    }
    if !hit.is_null() {
        drop(a);
        a = hit;
    } else {
        push(rows, a);
        setnum(a, c"_floor".as_ptr().cast_mut(), floor as f64);
        setbool(
            a,
            c"_door".as_ptr().cast_mut(),
            is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()),
        );
        setnum(a, c"_index".as_ptr().cast_mut(), count(rows) as f64);
    }
    setnum(
        a,
        c"qty".as_ptr().cast_mut(),
        num(a, c"qty".as_ptr().cast_mut()) + 1.0f64,
    );
    append_unique(
        a,
        c"level".as_ptr().cast_mut(),
        text(l, c"name".as_ptr().cast_mut()),
        c", ".as_ptr().cast_mut(),
    );
    {
        let mut k: i32 = 0;
        while k < 2 {
            if (*(&raw mut sides as *mut i32).offset(k as isize)) >= 0 {
                append_unique(
                    a,
                    c"room".as_ptr().cast_mut(),
                    room_name(
                        app.lib,
                        p,
                        (*(*faces)
                            .room
                            .offset(*(&raw mut sides as *mut i32).offset(k as isize) as isize))
                        .tag,
                    ),
                    c" / ".as_ptr().cast_mut(),
                );
            }
            k += 1;
        }
    }
    push(
        ensure(a, c"refs".as_ptr().cast_mut(), ARRAY),
        string_value(id(o)),
    );
    drop(r);
}

unsafe extern "C" fn opening_order(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Json = *(x as *mut *mut Json);
    let b: *mut Json = *(y as *mut *mut Json);
    let mut d: f64 = num(a, c"_floor".as_ptr().cast_mut()) - num(b, c"_floor".as_ptr().cast_mut());
    if d == 0.0 {
        d = ((flag(b, c"_door".as_ptr().cast_mut()) as i32)
            - (flag(a, c"_door".as_ptr().cast_mut()) as i32)) as f64;
    }
    if d == 0.0 {
        d = num(b, c"_width".as_ptr().cast_mut()) - num(a, c"_width".as_ptr().cast_mut());
    }
    if d == 0.0 {
        d = num(a, c"_index".as_ptr().cast_mut()) - num(b, c"_index".as_ptr().cast_mut());
    }
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn opening_rows(p: *mut Json, window: bool, limited: *mut bool) -> *mut Json {
    let a: *mut Json = node(ARRAY);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let openings: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let sum: bool = option(
        get(app.prefs, c"doorWindowLibrary".as_ptr().cast_mut()),
        c"sumSimilar".as_ptr().cast_mut(),
        option(
            app.prefs,
            c"doorWindowLibrary.sumSimilar".as_ptr().cast_mut(),
            true,
        ),
    );
    {
        let mut k: i32 = 0;
        while k < count(levels) {
            {
                let l: *mut Json = at(levels, k);
                let mut f: Faces = zeroed::<Faces>();
                let mut ready: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(openings) {
                        {
                            let o: *mut Json = at(openings, i);
                            let w: *mut Json = host(p, o);
                            if (is(
                                o,
                                c"kind".as_ptr().cast_mut(),
                                c"window".as_ptr().cast_mut(),
                            ) as i32)
                                != (window as i32)
                                || !is(w, c"levelId".as_ptr().cast_mut(), id(l))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !ready {
                                ready = true;
                                f = detect(p, id(l));
                            }
                            let parts: *mut Json = bay_components(o);
                            if count(parts) != 0 {
                                {
                                    let mut j: i32 = 0;
                                    while j < count(parts) {
                                        opening_row(p, l, k, w, at(parts, j), &raw mut f, a, sum);
                                        j += 1;
                                    }
                                }
                            } else {
                                opening_row(p, l, k, w, o, &raw mut f, a, sum);
                            }
                            drop(parts);
                        }
                        i += 1;
                    }
                }
                if (f.limited as i32) != 0 || count(a) >= 8192 {
                    (*limited) = true;
                }
                free_faces(&raw mut f);
            }
            k += 1;
        }
    }
    if count(a) > 1 {
        qsort(
            (*a).child as *mut c_void,
            count(a) as usize,
            size_of::<*mut Json>(),
            opening_order as *mut c_void,
        );
    }
    let labels: *mut Json = get(
        get(settings(p), c"scheduleLabels".as_ptr().cast_mut()),
        if (window as i32) != 0 {
            c"window".as_ptr().cast_mut()
        } else {
            c"door".as_ptr().cast_mut()
        },
    );
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let r: *mut Json = at(a, i);
                let mut mark: [i8; 96] = [0; 96];
                format_utf8!(
                    ((&raw mut mark) as *mut i8),
                    size_of::<[i8; 96]>(),
                    c"%.64s%.0f".as_ptr().cast_mut(),
                    (if !(get(labels, c"prefix".as_ptr().cast_mut())).is_null() {
                        text(labels, c"prefix".as_ptr().cast_mut())
                    } else {
                        (if ((window as i32) != 0) {
                            c"W".as_ptr().cast_mut()
                        } else {
                            c"D".as_ptr().cast_mut()
                        })
                    }),
                    (clamp(
                        round(number(labels, c"start".as_ptr().cast_mut(), 1.0f64)),
                        0.0f64,
                        10000000.0f64
                    ) + (i as f64))
                );
                setstr(r, c"mark".as_ptr().cast_mut(), &raw mut mark as *mut i8);
                if get(r, c"room".as_ptr().cast_mut()).is_null() {
                    setstr(r, c"room".as_ptr().cast_mut(), c"-".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn opening_marks(p: *mut Json) -> *mut Json {
    let marks: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let mut limited: bool = false;
                let rows: *mut Json = opening_rows(p, i != 0, &raw mut limited);
                {
                    let mut k: i32 = 0;
                    while k < count(rows) {
                        {
                            let r: *mut Json = at(rows, k);
                            let ids: *mut Json = get(r, c"refs".as_ptr().cast_mut());
                            {
                                let mut j: i32 = 0;
                                while j < count(ids) {
                                    setstr(
                                        marks,
                                        str(at(ids, j)),
                                        text(r, c"mark".as_ptr().cast_mut()),
                                    );
                                    j += 1;
                                }
                            }
                        }
                        k += 1;
                    }
                }
                drop(rows);
            }
            i += 1;
        }
    }
    return marks;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Cut {
    pub floor: i32,
    pub order: i32,
    pub role: *mut i8,
    pub member: *mut i8,
    pub size: *mut i8,
    pub length: f64,
}
unsafe extern "C" fn cut_order(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Cut = x as *mut Cut;
    let b: *mut Cut = y as *mut Cut;
    let mut d: i32 = (*a).floor - (*b).floor;
    if d == 0 {
        d = (*a).order - (*b).order;
    }
    if d == 0 {
        d = strcmp((*a).role, (*b).role);
    }
    if d == 0 {
        d = strcmp((*a).size, (*b).size);
    }
    if d == 0 {
        d = ((((*a).length > (*b).length) as i32) - (((*a).length < (*b).length) as i32));
    }
    return d;
}

unsafe fn level_position(p: *mut Json, key: *mut i8) -> i32 {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if is(at(levels, i), c"id".as_ptr().cast_mut(), key) {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn frame_rows(p: *mut Json, limited: *mut bool) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut f: HouseFrame = build_frame(p, FRAME_EVERY as u32, false, null_mut::<i8>());
    let cuts: *mut Cut = (resize(
        null_mut::<c_void>(),
        (((f.n as usize) + 1usize) * size_of::<Cut>()),
    ) as *mut Cut);
    {
        let mut i: i32 = 0;
        while i < f.n {
            {
                let m: *mut Timber = f.items.offset(i as isize);
                let roles: *mut Json = get(app.lib.data, c"timberRoles".as_ptr().cast_mut());
                let mut order: i32 = 0;
                while order < count(roles) && !(strcmp((*at(roles, order)).key, (*m).role) == 0) {
                    order += 1;
                }
                let stock: *mut Lumber = lumber((*m).size);
                (*cuts.offset(i as isize)) = Cut {
                    floor: level_position(p, id((*m).level)),
                    order: order,
                    role: (*m).role,
                    member: value(roles, (*m).role, (*m).role),
                    size: if strcmp((*stock).size, (*m).size) == 0 {
                        stock_label(stock)
                    } else {
                        (*m).size
                    },
                    length: round(timber_length(m) * 8.0f64 + 1e-08f64) / 8.0f64,
                };
            }
            i += 1;
        }
    }
    qsort(
        cuts as *mut c_void,
        f.n as usize,
        size_of::<Cut>(),
        cut_order as *mut c_void,
    );
    {
        let mut i: i32 = 0;
        'cycle3: while i < f.n {
            let mut j: i32 = i + 1;
            while (j < f.n
                && cut_order(
                    cuts.offset(i as isize) as *mut c_void,
                    cuts.offset(j as isize) as *mut c_void,
                ) == 0)
            {
                j += 1;
            }
            if count(rows) >= 8192 {
                (*limited) = true;
                break 'cycle3;
            }
            let r: *mut Json = push(rows, node(OBJECT));
            setstr(
                r,
                c"floor".as_ptr().cast_mut(),
                text(
                    at(levels, (*cuts.offset(i as isize)).floor),
                    c"name".as_ptr().cast_mut(),
                ),
            );
            setstr(
                r,
                c"member".as_ptr().cast_mut(),
                (*cuts.offset(i as isize)).member,
            );
            setstr(
                r,
                c"size".as_ptr().cast_mut(),
                (*cuts.offset(i as isize)).size,
            );
            dimension_text(
                p,
                r,
                c"length".as_ptr().cast_mut(),
                (*cuts.offset(i as isize)).length,
            );
            setnum(r, c"count".as_ptr().cast_mut(), (j - i) as f64);
            i = j;
        }
    }
    {
        let place = limited;
        *place = ((*place as i32) | (f.limited as i32)) != 0;
        *place
    };
    free(cuts as *mut c_void);
    free_frame(&raw mut f);
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn mep_capacity(r: *mut Json, o: *mut Json, it: *mut Json) {
    static mut keys: [*mut i8; 10] = unsafe {
        [
            c"gallons".as_ptr().cast_mut(),
            c"fuel".as_ptr().cast_mut(),
            c"btu".as_ptr().cast_mut(),
            c"afue".as_ptr().cast_mut(),
            c"tons".as_ptr().cast_mut(),
            c"seer".as_ptr().cast_mut(),
            c"watts".as_ptr().cast_mut(),
            c"cfm".as_ptr().cast_mut(),
            c"face".as_ptr().cast_mut(),
            c"pints".as_ptr().cast_mut(),
        ]
    };
    static mut suffix: [*mut i8; 10] = unsafe {
        [
            c" gal".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
            c" BTU/h".as_ptr().cast_mut(),
            c"% AFUE".as_ptr().cast_mut(),
            c" ton".as_ptr().cast_mut(),
            c" SEER2".as_ptr().cast_mut(),
            c" W".as_ptr().cast_mut(),
            c" CFM".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
            c" pints/day".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut field: *mut Json = get(
                    get(o, c"props".as_ptr().cast_mut()),
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                );
                if field.is_null() {
                    field = get(
                        get(it, c"defaultProps".as_ptr().cast_mut()),
                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    );
                }
                if field.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut s: [i8; 128] = [0; 128];
                if i == 1 || i == 8 {
                    let raw: *mut i8 = str(field);
                    snprintf(
                        &raw mut s as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"%s".as_ptr().cast_mut(),
                        if strcmp(raw, c"gas".as_ptr().cast_mut()) == 0 {
                            c"Gas".as_ptr().cast_mut()
                        } else {
                            (if strcmp(raw, c"electric".as_ptr().cast_mut()) == 0 {
                                c"Electric".as_ptr().cast_mut()
                            } else {
                                raw
                            })
                        },
                    );
                } else if i == 2
                    && (*field).kind == NUMBER
                    && (*field).number >= 1000.0f64
                    && (*field).number < 1000000000.0f64
                    && floor((*field).number) == (*field).number
                {
                    let n: i32 = (*field).number as i32;
                    if n < 1000000 {
                        snprintf(
                            &raw mut s as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"%d,%03d BTU/h".as_ptr().cast_mut(),
                            n / 1000,
                            n % 1000,
                        );
                    } else {
                        snprintf(
                            &raw mut s as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"%d,%03d,%03d BTU/h".as_ptr().cast_mut(),
                            n / 1000000,
                            (n / 1000) % 1000,
                            n % 1000,
                        );
                    }
                } else if (*field).kind == NUMBER {
                    snprintf(
                        &raw mut s as *mut i8,
                        size_of::<[i8; 128]>(),
                        c"%.8g%s".as_ptr().cast_mut(),
                        (*field).number,
                        *(&raw mut suffix as *mut *mut i8).offset(i as isize),
                    );
                } else {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                append_unique(
                    r,
                    c"rating".as_ptr().cast_mut(),
                    &raw mut s as *mut i8,
                    c", ".as_ptr().cast_mut(),
                );
            }
            i += 1;
        }
    }
    if get(r, c"rating".as_ptr().cast_mut()).is_null() {
        setstr(r, c"rating".as_ptr().cast_mut(), c"-".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn equipment_order(x: *mut c_void, y: *mut c_void) -> i32 {
    let a: *mut Json = *(x as *mut *mut Json);
    let b: *mut Json = *(y as *mut *mut Json);
    let mut d: f64 = num(a, c"_rank".as_ptr().cast_mut()) - num(b, c"_rank".as_ptr().cast_mut());
    if d == 0.0 {
        d = num(a, c"_level".as_ptr().cast_mut()) - num(b, c"_level".as_ptr().cast_mut());
    }
    if d == 0.0 {
        d = num(a, c"_kind".as_ptr().cast_mut()) - num(b, c"_kind".as_ptr().cast_mut());
    }
    if d == 0.0 {
        d = num(b, c"_width".as_ptr().cast_mut()) - num(a, c"_width".as_ptr().cast_mut());
    }
    if d != 0.0 {
        return if d > 0.0f64 { 1 } else { (-1i32) };
    }
    let mut cmp: i32 = _stricmp(
        text(a, c"category".as_ptr().cast_mut()),
        text(b, c"category".as_ptr().cast_mut()),
    );
    if cmp == 0 {
        cmp = _stricmp(
            text(a, c"name".as_ptr().cast_mut()),
            text(b, c"name".as_ptr().cast_mut()),
        );
    }
    if cmp == 0 {
        cmp =
            (num(a, c"_order".as_ptr().cast_mut()) - num(b, c"_order".as_ptr().cast_mut())) as i32;
    }
    return cmp;
}

unsafe fn connection_text(r: *mut Json, ports: *mut Json) {
    let mut types: [*mut i8; 5] = [
        c"wh-cold".as_ptr().cast_mut(),
        c"hot".as_ptr().cast_mut(),
        c"cold".as_ptr().cast_mut(),
        c"drain".as_ptr().cast_mut(),
        c"gas".as_ptr().cast_mut(),
    ];
    let mut labels: [*mut i8; 5] = [
        c"".as_ptr().cast_mut(),
        c"HW".as_ptr().cast_mut(),
        c"CW".as_ptr().cast_mut(),
        c"DR".as_ptr().cast_mut(),
        c"G".as_ptr().cast_mut(),
    ];
    let mut drains: i32 = 0;
    let parts: *mut Json = node(OBJECT);
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let mut i: i32 = 0;
                'cycle2: while i < count(ports) {
                    {
                        let port: *mut Json = at(ports, i);
                        if !is(
                            port,
                            c"type".as_ptr().cast_mut(),
                            *(&raw mut types as *mut *mut i8).offset(k as isize),
                        ) {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if k == 0 {
                            append_unique(
                                r,
                                c"connections".as_ptr().cast_mut(),
                                c"CW in, HW out".as_ptr().cast_mut(),
                                c", ".as_ptr().cast_mut(),
                            );
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if k == 3 {
                            drains += 1;
                        }
                        let mut size: [i8; 80] = [0; 80];
                        let mut buf: [i8; 96] = [0; 96];
                        run_size(port, false, &raw mut size as *mut i8);
                        snprintf(
                            &raw mut buf as *mut i8,
                            size_of::<[i8; 96]>(),
                            c"%s %s".as_ptr().cast_mut(),
                            *(&raw mut labels as *mut *mut i8).offset(k as isize),
                            &raw mut size as *mut i8,
                        );
                        append_unique(
                            parts,
                            if k == 4 {
                                c"gas".as_ptr().cast_mut()
                            } else {
                                c"water".as_ptr().cast_mut()
                            },
                            &raw mut buf as *mut i8,
                            c", ".as_ptr().cast_mut(),
                        );
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    let water: *mut i8 = text(parts, c"water".as_ptr().cast_mut());
    if drains > 1 {
        let mut buf: [i8; 512] = [0; 512];
        snprintf(
            &raw mut buf as *mut i8,
            size_of::<[i8; 512]>(),
            c"%d \xc3\x97 (%s)".as_ptr().cast_mut(),
            drains,
            water,
        );
        append_unique(
            r,
            c"connections".as_ptr().cast_mut(),
            &raw mut buf as *mut i8,
            c", ".as_ptr().cast_mut(),
        );
    } else {
        append_unique(
            r,
            c"connections".as_ptr().cast_mut(),
            water,
            c", ".as_ptr().cast_mut(),
        );
    }
    append_unique(
        r,
        c"connections".as_ptr().cast_mut(),
        text(parts, c"gas".as_ptr().cast_mut()),
        c", ".as_ptr().cast_mut(),
    );
    drop(parts);
    if get(r, c"connections".as_ptr().cast_mut()).is_null() {
        setstr(
            r,
            c"connections".as_ptr().cast_mut(),
            c"-".as_ptr().cast_mut(),
        );
    }
}

unsafe fn add_equipment(rows: *mut Json, r: *mut Json) {
    let mut match_: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rows) {
            {
                let z: *mut Json = at(rows, i);
                if num(z, c"_level".as_ptr().cast_mut()) == num(r, c"_level".as_ptr().cast_mut())
                    && (is(
                        z,
                        c"_catalog".as_ptr().cast_mut(),
                        text(r, c"_catalog".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (is(
                        z,
                        c"size".as_ptr().cast_mut(),
                        text(r, c"size".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (is(
                        z,
                        c"description".as_ptr().cast_mut(),
                        text(r, c"description".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (is(
                        z,
                        c"mounting".as_ptr().cast_mut(),
                        text(r, c"mounting".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (is(
                        z,
                        c"connections".as_ptr().cast_mut(),
                        text(r, c"connections".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && (is(
                        z,
                        c"rating".as_ptr().cast_mut(),
                        text(r, c"rating".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                {
                    match_ = z;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if !match_.is_null() {
        setnum(
            match_,
            c"qty".as_ptr().cast_mut(),
            num(match_, c"qty".as_ptr().cast_mut()) + 1.0f64,
        );
        if !get(r, c"_length".as_ptr().cast_mut()).is_null() {
            setnum(
                match_,
                c"_length".as_ptr().cast_mut(),
                num(match_, c"_length".as_ptr().cast_mut())
                    + num(r, c"_length".as_ptr().cast_mut()),
            );
        }
        drop(r);
    } else {
        setnum(r, c"qty".as_ptr().cast_mut(), 1.0f64);
        setnum(r, c"_order".as_ptr().cast_mut(), count(rows) as f64);
        push(rows, r);
    }
}

unsafe fn duct_row(p: *mut Json, rows: *mut Json, o: *mut Json) {
    let flex: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"flex-duct".as_ptr().cast_mut(),
    );
    let rect: bool =
        !flex && (is(o, c"shape".as_ptr().cast_mut(), c"rect".as_ptr().cast_mut()) as i32) != 0;
    let supply: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"supply-duct".as_ptr().cast_mut(),
    );
    let r: *mut Json = node(OBJECT);
    let mut buf: [i8; 240] = [0; 240];
    let mut len: [i8; 64] = [0; 64];
    let level: i32 = level_position(p, text(o, c"levelId".as_ptr().cast_mut()));
    setnum(r, c"_rank".as_ptr().cast_mut(), 4.0f64);
    setnum(
        r,
        c"_kind".as_ptr().cast_mut(),
        (if (flex as i32) != 0 {
            2
        } else {
            (if (supply as i32) != 0 { 0 } else { 1 })
        }) as f64,
    );
    setnum(r, c"_level".as_ptr().cast_mut(), level as f64);
    setstr(
        r,
        c"floor".as_ptr().cast_mut(),
        text(
            at(get(p, c"levels".as_ptr().cast_mut()), level),
            c"name".as_ptr().cast_mut(),
        ),
    );
    setstr(
        r,
        c"_catalog".as_ptr().cast_mut(),
        text(o, c"kind".as_ptr().cast_mut()),
    );
    setnum(r, c"_width".as_ptr().cast_mut(), run_width(o));
    setnum(r, c"_length".as_ptr().cast_mut(), run_length(p, o));
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 240]>(),
        c"%s, %s".as_ptr().cast_mut(),
        text(run_info(o), c"title".as_ptr().cast_mut()),
        if (flex as i32) != 0 {
            c"flex".as_ptr().cast_mut()
        } else {
            (if (rect as i32) != 0 {
                c"rectangular".as_ptr().cast_mut()
            } else {
                c"round".as_ptr().cast_mut()
            })
        },
    );
    setstr(
        r,
        c"description".as_ptr().cast_mut(),
        &raw mut buf as *mut i8,
    );
    setstr(
        r,
        c"type".as_ptr().cast_mut(),
        if (flex as i32) != 0 {
            c"Flex duct".as_ptr().cast_mut()
        } else {
            (if (supply as i32) != 0 {
                c"Supply duct".as_ptr().cast_mut()
            } else {
                c"Return duct".as_ptr().cast_mut()
            })
        },
    );
    let mut size: [i8; 80] = [0; 80];
    run_size(o, units(p) >= MM, &raw mut size as *mut i8);
    setstr(r, c"size".as_ptr().cast_mut(), &raw mut size as *mut i8);
    plan_length(&raw mut len as *mut i8, num(o, c"z".as_ptr().cast_mut()), p);
    snprintf(
        &raw mut buf as *mut i8,
        size_of::<[i8; 240]>(),
        c"%s AFF".as_ptr().cast_mut(),
        &raw mut len as *mut i8,
    );
    setstr(
        r,
        c"mounting".as_ptr().cast_mut(),
        if (is(
            o,
            c"elevation".as_ptr().cast_mut(),
            c"ceiling".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"In ceiling".as_ptr().cast_mut()
        } else {
            (if (is(
                o,
                c"elevation".as_ptr().cast_mut(),
                c"joists".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"In floor joists".as_ptr().cast_mut()
            } else {
                (&raw mut buf as *mut i8)
            })
        },
    );
    add_equipment(rows, r);
}

unsafe fn equipment_rows(p: *mut Json, hvac: bool, limited: *mut bool) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let it: *mut Json = definition(app.lib, o);
                let meta: *mut Json = get(it, c"mep".as_ptr().cast_mut());
                if it.is_null()
                    || ((_strnicmp(
                        text(it, c"category".as_ptr().cast_mut()),
                        c"Mechanical/HVAC".as_ptr().cast_mut(),
                        15usize,
                    ) == 0) as i32)
                        != (hvac as i32)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ports: *mut Json = (if (hvac as i32) != 0 {
                    null_mut::<Json>()
                } else {
                    mep_ports(p, o)
                });
                if !hvac
                    && !is(
                        meta,
                        c"role".as_ptr().cast_mut(),
                        c"water-heater".as_ptr().cast_mut(),
                    )
                    && !is(
                        meta,
                        c"role".as_ptr().cast_mut(),
                        c"plumbing-equipment".as_ptr().cast_mut(),
                    )
                    && !is(
                        meta,
                        c"role".as_ptr().cast_mut(),
                        c"plumbing-fixture".as_ptr().cast_mut(),
                    )
                    && count(ports) == 0
                {
                    drop(ports);
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(rows) >= 8192 {
                    drop(ports);
                    (*limited) = true;
                    break 'cycle1;
                }
                let r: *mut Json = node(OBJECT);
                let level: i32 = level_position(p, text(o, c"levelId".as_ptr().cast_mut()));
                let rank: i32 = if (is(
                    meta,
                    c"role".as_ptr().cast_mut(),
                    c"supply-register".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    2
                } else {
                    (if (is(
                        meta,
                        c"role".as_ptr().cast_mut(),
                        c"return-grille".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        3
                    } else {
                        (if (is(
                            meta,
                            c"role".as_ptr().cast_mut(),
                            c"terminal".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            1
                        } else {
                            0
                        })
                    })
                };
                setnum(r, c"_rank".as_ptr().cast_mut(), rank as f64);
                setnum(r, c"_level".as_ptr().cast_mut(), level as f64);
                setstr(r, c"_catalog".as_ptr().cast_mut(), id(it));
                setstr(
                    r,
                    c"floor".as_ptr().cast_mut(),
                    text(at(levels, level), c"name".as_ptr().cast_mut()),
                );
                setstr(
                    r,
                    c"category".as_ptr().cast_mut(),
                    text(it, c"category".as_ptr().cast_mut()),
                );
                setstr(
                    r,
                    c"name".as_ptr().cast_mut(),
                    text(it, c"name".as_ptr().cast_mut()),
                );
                let mut name: *mut i8 = value(
                    o,
                    c"label".as_ptr().cast_mut(),
                    text(it, c"name".as_ptr().cast_mut()),
                );
                let mut label: [i8; 1024] = [0; 1024];
                if !hvac && !cabinet_type(o).is_null() {
                    let c: Cabinet = cabinet(p, o);
                    let mut b: [Basin; 2] = [zeroed::<Basin>(); 2];
                    let n: i32 = cabinet_basins(c, &raw mut b as *mut Basin);
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"%s - %s".as_ptr().cast_mut(),
                        name,
                        if (c.vanity as i32) != 0 {
                            (if n > 1 {
                                c"2 lavatories".as_ptr().cast_mut()
                            } else {
                                c"lavatory".as_ptr().cast_mut()
                            })
                        } else {
                            c"kitchen sink".as_ptr().cast_mut()
                        },
                    );
                    name = &raw mut label as *mut i8;
                }
                setstr(r, c"description".as_ptr().cast_mut(), name);
                size_text(
                    p,
                    r,
                    c"size".as_ptr().cast_mut(),
                    num(o, c"width".as_ptr().cast_mut()),
                    num(o, c"depth".as_ptr().cast_mut()),
                    num(o, c"height".as_ptr().cast_mut()),
                );
                mep_capacity(r, o, it);
                if hvac {
                    let mut types: [*mut i8; 4] = [
                        c"Equipment".as_ptr().cast_mut(),
                        c"Heating terminal".as_ptr().cast_mut(),
                        c"Supply".as_ptr().cast_mut(),
                        c"Return".as_ptr().cast_mut(),
                    ];
                    setstr(
                        r,
                        c"type".as_ptr().cast_mut(),
                        *(&raw mut types as *mut *mut i8).offset(rank as isize),
                    );
                    let mut len: [i8; 64] = [0; 64];
                    let mut pos: [i8; 96] = [0; 96];
                    plan_length(
                        &raw mut len as *mut i8,
                        num(o, c"elevation".as_ptr().cast_mut()),
                        p,
                    );
                    let wall: bool = is(
                        it,
                        c"mount".as_ptr().cast_mut(),
                        c"wall".as_ptr().cast_mut(),
                    );
                    snprintf(
                        &raw mut pos as *mut i8,
                        size_of::<[i8; 96]>(),
                        c"%s%s AFF".as_ptr().cast_mut(),
                        if (wall as i32) != 0 {
                            c"Wall, ".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        &raw mut len as *mut i8,
                    );
                    setstr(
                        r,
                        c"mounting".as_ptr().cast_mut(),
                        if (is(
                            it,
                            c"mount".as_ptr().cast_mut(),
                            c"ceiling".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"Ceiling".as_ptr().cast_mut()
                        } else {
                            (if (wall as i32) != 0
                                || num(o, c"elevation".as_ptr().cast_mut()) > 0.0f64
                            {
                                (&raw mut pos as *mut i8)
                            } else {
                                c"Floor".as_ptr().cast_mut()
                            })
                        },
                    );
                } else {
                    connection_text(r, ports);
                }
                drop(ports);
                add_equipment(rows, r);
            }
            i += 1;
        }
    }
    if hvac {
        let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(runs) {
                if is(
                    run_info(at(runs, i)),
                    c"family".as_ptr().cast_mut(),
                    c"duct".as_ptr().cast_mut(),
                ) {
                    if count(rows) >= 8192 {
                        (*limited) = true;
                        break 'cycle2;
                    }
                    duct_row(p, rows, at(runs, i));
                }
                i += 1;
            }
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            equipment_order as *mut c_void,
        );
    }
    let mut codes: [i32; 3] = [0; 3];
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let r: *mut Json = at(rows, i);
                let rank: i32 = num(r, c"_rank".as_ptr().cast_mut()) as i32;
                let k: i32 = if rank < 2 {
                    0
                } else {
                    (if rank < 4 { 1 } else { 2 })
                };
                let mut buf: [i8; 96] = [0; 96];
                snprintf(
                    &raw mut buf as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%c%d".as_ptr().cast_mut(),
                    if (hvac as i32) != 0 {
                        (*c"MGD".as_ptr().cast_mut().offset(k as isize) as i32)
                    } else {
                        80
                    },
                    {
                        let place = (&raw mut codes as *mut i32).offset(k as isize);
                        *place += 1;
                        *place
                    },
                );
                setstr(r, c"mark".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                if k == 2 {
                    let mut len: [i8; 64] = [0; 64];
                    plan_length(
                        &raw mut len as *mut i8,
                        num(r, c"_length".as_ptr().cast_mut()),
                        p,
                    );
                    snprintf(
                        &raw mut buf as *mut i8,
                        size_of::<[i8; 96]>(),
                        c"%s total".as_ptr().cast_mut(),
                        &raw mut len as *mut i8,
                    );
                    setstr(r, c"rating".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                }
            }
            i += 1;
        }
    }
    return rows;
}

unsafe fn plant_dimensions(p: *mut Json, r: *mut Json, key: *mut i8, height: f64, spread: f64) {
    let mut h: [i8; 64] = [0; 64];
    let mut w: [i8; 64] = [0; 64];
    let mut size: [i8; 144] = [0; 144];
    format_plant_size(&raw mut h as *mut i8, height, units(p));
    format_plant_size(&raw mut w as *mut i8, spread, units(p));
    snprintf(
        &raw mut size as *mut i8,
        size_of::<[i8; 144]>(),
        c"%s \xc3\x97 %s".as_ptr().cast_mut(),
        &raw mut h as *mut i8,
        &raw mut w as *mut i8,
    );
    setstr(r, key, &raw mut size as *mut i8);
}

unsafe fn plant_rows(p: *mut Json, limited: *mut bool) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let data: *mut Json = plant_schedule(p, null_mut::<i8>(), false);
    let items: *mut Json = get(app.lib.data, c"items".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let it: *mut Json = at(items, i);
                let sp: *mut Json = get(it, c"plant".as_ptr().cast_mut());
                if sp.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(data) {
                        {
                            let g: *mut Json = at(data, k);
                            if !is(g, c"id".as_ptr().cast_mut(), id(it)) {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if count(rows) >= 8192 {
                                (*limited) = true;
                                break 'cycle2;
                            }
                            let r: *mut Json = push(rows, node(OBJECT));
                            let zones: *mut Json = get(sp, c"zones".as_ptr().cast_mut());
                            let sun: *mut Json = get(sp, c"sun".as_ptr().cast_mut());
                            setnum(
                                r,
                                c"qty".as_ptr().cast_mut(),
                                num(g, c"qty".as_ptr().cast_mut()),
                            );
                            setstr(
                                r,
                                c"name".as_ptr().cast_mut(),
                                text(sp, c"name".as_ptr().cast_mut()),
                            );
                            setstr(
                                r,
                                c"botanical".as_ptr().cast_mut(),
                                text(sp, c"botanical".as_ptr().cast_mut()),
                            );
                            setstr(
                                r,
                                c"type".as_ptr().cast_mut(),
                                text(
                                    get(app.lib.data, c"plantTypes".as_ptr().cast_mut()),
                                    text(sp, c"type".as_ptr().cast_mut()),
                                ),
                            );
                            plant_dimensions(
                                p,
                                r,
                                c"size".as_ptr().cast_mut(),
                                num(g, c"height".as_ptr().cast_mut()),
                                num(g, c"spread".as_ptr().cast_mut()),
                            );
                            plant_dimensions(
                                p,
                                r,
                                c"mature".as_ptr().cast_mut(),
                                num(sp, c"height".as_ptr().cast_mut()),
                                num(sp, c"spread".as_ptr().cast_mut()),
                            );
                            let mut buf: [i8; 512] = [0; 512];
                            if count(zones) == 2 {
                                snprintf(
                                    &raw mut buf as *mut i8,
                                    size_of::<[i8; 512]>(),
                                    c"%g\xe2\x80\x93%g".as_ptr().cast_mut(),
                                    (*at(zones, 0)).number,
                                    (*at(zones, 1)).number,
                                );
                                setstr(r, c"zones".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                            }
                            {
                                let mut j: i32 = 0;
                                while j < count(sun) {
                                    {
                                        let s: *mut i8 = str(at(sun, j));
                                        append_unique(
                                            r,
                                            c"_sun".as_ptr().cast_mut(),
                                            if strcmp(s, c"full".as_ptr().cast_mut()) == 0 {
                                                c"Full sun".as_ptr().cast_mut()
                                            } else {
                                                (if strcmp(s, c"part".as_ptr().cast_mut()) == 0 {
                                                    c"Part shade".as_ptr().cast_mut()
                                                } else {
                                                    c"Shade".as_ptr().cast_mut()
                                                })
                                            },
                                            c", ".as_ptr().cast_mut(),
                                        );
                                    }
                                    j += 1;
                                }
                            }
                            snprintf(
                                &raw mut buf as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"%s / %s".as_ptr().cast_mut(),
                                text(r, c"_sun".as_ptr().cast_mut()),
                                if (is(
                                    sp,
                                    c"water".as_ptr().cast_mut(),
                                    c"medium".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    c"Medium".as_ptr().cast_mut()
                                } else {
                                    (if (is(
                                        sp,
                                        c"water".as_ptr().cast_mut(),
                                        c"low".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    {
                                        c"Low".as_ptr().cast_mut()
                                    } else {
                                        c"High".as_ptr().cast_mut()
                                    })
                                },
                            );
                            setstr(r, c"needs".as_ptr().cast_mut(), &raw mut buf as *mut i8);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(data);
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn schedule_data(
    p: *mut Json,
    key: *mut i8,
    mut limited: *mut bool,
) -> *mut Json {
    let mut capped: bool = false;
    if limited.is_null() {
        limited = &raw mut capped;
    }
    (*limited) = false;
    if strcmp(key, c"window-schedule".as_ptr().cast_mut()) == 0
        || strcmp(key, c"door-schedule".as_ptr().cast_mut()) == 0
    {
        return opening_rows(
            p,
            strcmp(key, c"window-schedule".as_ptr().cast_mut()) == 0,
            limited,
        );
    }
    if strcmp(key, c"plants".as_ptr().cast_mut()) == 0 {
        return plant_rows(p, limited);
    }
    if strcmp(key, c"framing".as_ptr().cast_mut()) == 0 {
        return frame_rows(p, limited);
    }
    if strcmp(key, c"plumbing-fixture-schedule".as_ptr().cast_mut()) == 0
        || strcmp(key, c"hvac-schedule".as_ptr().cast_mut()) == 0
    {
        return equipment_rows(
            p,
            strcmp(key, c"hvac-schedule".as_ptr().cast_mut()) == 0,
            limited,
        );
    }
    let mut rows: *mut Json = null_mut::<Json>();
    if strcmp(key, c"cabinet-schedule".as_ptr().cast_mut()) == 0 {
        rows = cabinet_schedule(p, null_mut::<i8>());
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                {
                    let r: *mut Json = at(rows, i);
                    setstr(
                        r,
                        c"label".as_ptr().cast_mut(),
                        text(r, c"code".as_ptr().cast_mut()),
                    );
                }
                i += 1;
            }
        }
    } else if strcmp(key, c"fixtures".as_ptr().cast_mut()) == 0 {
        rows = fixture_schedule(p, null_mut::<i8>());
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                {
                    let r: *mut Json = at(rows, i);
                    let o: *mut Json = find_id(get(p, c"objects".as_ptr().cast_mut()), id(r));
                    setstr(
                        r,
                        c"item".as_ptr().cast_mut(),
                        value(
                            o,
                            c"label".as_ptr().cast_mut(),
                            text(r, c"name".as_ptr().cast_mut()),
                        ),
                    );
                    setnum(
                        r,
                        c"_rank".as_ptr().cast_mut(),
                        (if (is(
                            r,
                            c"kind".as_ptr().cast_mut(),
                            c"Appliance".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            0
                        } else {
                            (if (is(
                                r,
                                c"kind".as_ptr().cast_mut(),
                                c"Plumbing".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                1
                            } else {
                                2
                            })
                        }) as f64,
                    );
                    setnum(r, c"_order".as_ptr().cast_mut(), i as f64);
                }
                i += 1;
            }
        }
        if count(rows) > 1 {
            qsort(
                (*rows).child as *mut c_void,
                count(rows) as usize,
                size_of::<*mut Json>(),
                equipment_order as *mut c_void,
            );
        }
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                setnum(at(rows, i), c"no".as_ptr().cast_mut(), (i + 1) as f64);
                i += 1;
            }
        }
    } else if strcmp(key, c"electrical-schedule".as_ptr().cast_mut()) == 0 {
        rows = electrical_schedule(p, null_mut::<i8>());
        {
            let mut i: i32 = 0;
            while i < count(rows) {
                {
                    let r: *mut Json = at(rows, i);
                    let levels: *mut Json = get(r, c"levels".as_ptr().cast_mut());
                    {
                        let mut j: i32 = 0;
                        while j < count(levels) {
                            {
                                let field: *mut Json = at(levels, j);
                                let mut path: [i8; 320] = [0; 320];
                                snprintf(
                                    &raw mut path as *mut i8,
                                    size_of::<[i8; 320]>(),
                                    c"level:%s".as_ptr().cast_mut(),
                                    (*field).key,
                                );
                                setnum(r, &raw mut path as *mut i8, (*field).number);
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    } else {
        rows = node(ARRAY);
        if schedule_definition(key).is_null() {
            return rows;
        }
        let notes: bool = strcmp(key, c"note-schedule".as_ptr().cast_mut()) == 0;
        let numbers: *mut Json = (if (notes as i32) != 0 {
            note_numbers(p)
        } else {
            null_mut::<Json>()
        });
        let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
        let mut floor: i32 = 0;
        {
            let mut i: i32 = 0;
            'cycle6: while i < count(levels) {
                {
                    let l: *mut Json = at(levels, i);
                    let number0: i32 = if (is(
                        l,
                        c"kind".as_ptr().cast_mut(),
                        c"floor".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        {
                            let place = &raw mut floor;
                            *place += 1;
                            *place
                        }
                    } else {
                        0
                    };
                    let mut f: Faces = detect(p, id(l));
                    if notes {
                        notes_for_level(p, l, &raw mut f, rows, numbers);
                    } else if strcmp(key, c"furniture-schedule".as_ptr().cast_mut()) == 0 {
                        furniture_rows(p, l, &raw mut f, rows);
                    } else if strcmp(key, c"wall-schedule".as_ptr().cast_mut()) == 0 {
                        wall_rows(p, l, &raw mut f, rows);
                    } else {
                        room_rows(p, l, &raw mut f, number0, rows);
                    }
                    {
                        let place = limited;
                        *place = ((*place as i32) | (f.limited as i32)) != 0;
                        *place
                    };
                    free_faces(&raw mut f);
                    if count(rows) >= 8192 {
                        (*limited) = true;
                        break 'cycle6;
                    }
                }
                i += 1;
            }
        }
        drop(numbers);
        if (notes as i32) != 0 && count(rows) > 1 {
            qsort(
                (*rows).child as *mut c_void,
                count(rows) as usize,
                size_of::<*mut Json>(),
                by_number as *mut c_void,
            );
        }
    }
    if count(rows) > 8192 {
        (*limited) = true;
        while count(rows) > 8192 {
            remove_at(rows, count(rows) - 1);
        }
    }
    return rows;
}
