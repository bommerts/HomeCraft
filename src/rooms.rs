use crate::*;
#[no_mangle]
pub unsafe extern "C" fn room_dimensions(room: *mut Room) -> V {
    let mut u: V = v(1.0f64, 0.0f64);
    let mut longest: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*room).n {
            {
                let e: V = sub(
                    *(*room).p.offset(((i + 1) % (*room).n) as isize),
                    *(*room).p.offset(i as isize),
                );
                if length(e) > longest + 1e-06f64 {
                    longest = length(e);
                    u = unit(e);
                }
            }
            i += 1;
        }
    }
    if fabs(u.x) < fabs(u.y) - 1e-09f64 {
        u = perp(u);
    }
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < (*room).n {
            include(
                &raw mut b,
                v(
                    dot(*(*room).p.offset(i as isize), u),
                    dot(*(*room).p.offset(i as isize), perp(u)),
                ),
            );
            i += 1;
        }
    }
    return sub(b.hi, b.lo);
}

#[no_mangle]
pub unsafe extern "C" fn room_bounds(r: *mut Room) -> Bounds {
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < (*r).n {
            include(&raw mut b, *(*r).p.offset(i as isize));
            i += 1;
        }
    }
    return b;
}

unsafe fn room_choice(values: *mut i8, name: *mut i8) -> bool {
    if (*name) == 0 || !strchr(name, 124).is_null() {
        return false;
    }
    let n: usize = strlen(name);
    {
        let mut p: *mut i8 = values;
        while !p.is_null() && (*p as i32) != 0 {
            if strncmp(p, name, n) == 0
                && ((*p.offset(n as isize)) == 0 || (*p.offset(n as isize) as i32) == 124)
            {
                return true;
            }
            p = strchr(p, 124);
            if !p.is_null() {
                p = p.add(1);
            }
        }
    }
    return false;
}

unsafe fn profile(lib: Library, p: *mut Json, key: *mut i8) -> *mut Json {
    let types: *mut Json = get(lib.data, c"rooms".as_ptr().cast_mut());
    let base: *mut Json = find_id(
        types,
        if (*key as i32) != 0 {
            key
        } else {
            c"unspecified".as_ptr().cast_mut()
        },
    );
    if !base.is_null() {
        return base;
    }
    let from: *mut i8 = text(
        get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), key),
        c"from".as_ptr().cast_mut(),
    );
    return (if (*from as i32) != 0 {
        find_id(types, from)
    } else {
        null_mut::<Json>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn room_function(mut lib: Library, p: *mut Json, tag: *mut Json) -> *mut i8 {
    if lib.data.is_null() {
        lib = app.lib;
    }
    let key: *mut i8 = if (*text(tag, c"type".as_ptr().cast_mut()) as i32) != 0 {
        text(tag, c"type".as_ptr().cast_mut())
    } else {
        c"unspecified".as_ptr().cast_mut()
    };
    let mut fn_: *mut i8 = text(
        get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), key),
        c"fn".as_ptr().cast_mut(),
    );
    if (*fn_) == 0 {
        fn_ = text(profile(lib, p, key), c"fn".as_ptr().cast_mut());
    }
    if (*fn_) == 0
        && (room_choice(
            c"garage|deck|porch|court|attic|slab|open-below|balcony"
                .as_ptr()
                .cast_mut(),
            key,
        ) as i32)
            != 0
    {
        fn_ = key;
    }
    return if (*fn_ as i32) != 0 {
        fn_
    } else {
        c"interior".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn room_kind(lib: Library, p: *mut Json, tag: *mut Json) -> *mut i8 {
    let fn_: *mut i8 = room_function(lib, p, tag);
    if strcmp(fn_, c"deck".as_ptr().cast_mut()) == 0
        || strcmp(fn_, c"court".as_ptr().cast_mut()) == 0
        || strcmp(fn_, c"balcony".as_ptr().cast_mut()) == 0
    {
        return c"exterior".as_ptr().cast_mut();
    }
    return fn_;
}

unsafe fn type_name(lib: Library, p: *mut Json, key: *mut i8) -> *mut i8 {
    let mut label: *mut i8 = text(
        get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), key),
        c"label".as_ptr().cast_mut(),
    );
    if (*label) != 0 {
        return label;
    }
    label = text(profile(lib, p, key), c"label".as_ptr().cast_mut());
    return if (*label as i32) != 0 {
        label
    } else {
        c"Room".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn room_name(lib: Library, p: *mut Json, tag: *mut Json) -> *mut i8 {
    if (*text(tag, c"name".as_ptr().cast_mut())) != 0 {
        return text(tag, c"name".as_ptr().cast_mut());
    }
    let type_: *mut i8 = text(tag, c"type".as_ptr().cast_mut());
    return if (*type_ as i32) != 0 && !(strcmp(type_, c"unspecified".as_ptr().cast_mut()) == 0) {
        type_name(lib, p, type_)
    } else {
        c"Room".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn room_counts(
    lib: Library,
    p: *mut Json,
    tag: *mut Json,
    conditioned: bool,
) -> bool {
    let key: *mut i8 = text(tag, c"type".as_ptr().cast_mut());
    let field0: *mut i8 = if (conditioned as i32) != 0 {
        c"conditioned".as_ptr().cast_mut()
    } else {
        c"living".as_ptr().cast_mut()
    };
    let edit: *mut Json = get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), key);
    let type_: *mut Json = profile(lib, p, key);
    let kind: *mut i8 = room_kind(lib, p, tag);
    let mut value: bool = strcmp(kind, c"interior".as_ptr().cast_mut()) == 0
        || ((conditioned as i32) != 0 && strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0);
    if get(edit, c"fn".as_ptr().cast_mut()).is_null() {
        value = option(type_, field0, value);
    }
    return option(
        tag,
        if (conditioned as i32) != 0 {
            c"conditioned".as_ptr().cast_mut()
        } else {
            c"livingArea".as_ptr().cast_mut()
        },
        option(edit, field0, value),
    );
}

#[no_mangle]
pub unsafe extern "C" fn format_room_size(out: *mut i8, size: V, u: i32) {
    if u == FEET {
        let w: f64 = round(size.x);
        let h: f64 = round(size.y);
        snprintf(
            out,
            160usize,
            c"%.0f'-%.0f\" x %.0f'-%.0f\"".as_ptr().cast_mut(),
            floor(w / 12.0f64),
            fmod(w, 12.0f64),
            floor(h / 12.0f64),
            fmod(h, 12.0f64),
        );
    } else if u == INCHES {
        snprintf(
            out,
            160usize,
            c"%.0f\" x %.0f\"".as_ptr().cast_mut(),
            round(size.x),
            round(size.y),
        );
    } else if u == METERS {
        snprintf(
            out,
            160usize,
            c"%.2f x %.2f m".as_ptr().cast_mut(),
            size.x * 0.0254f64,
            size.y * 0.0254f64,
        );
    } else {
        let scale: f64 = if u == MM { 25.4f64 } else { 2.54f64 };
        snprintf(
            out,
            160usize,
            c"%.0f x %.0f %s".as_ptr().cast_mut(),
            round(size.x * scale),
            round(size.y * scale),
            if u == MM {
                c"mm".as_ptr().cast_mut()
            } else {
                c"cm".as_ptr().cast_mut()
            },
        );
    }
}

unsafe fn show_part(
    options: *mut Json,
    type_: *mut Json,
    defaults: *mut Json,
    part: *mut i8,
) -> bool {
    return option(
        options,
        part,
        option(
            get(type_, c"labelParts".as_ptr().cast_mut()),
            part,
            option(defaults, part, true),
        ),
    );
}

/* Keep the line storage in the caller's buffer. The same label may be used
to draw a plan or a camera-facing card on another floor. */

#[no_mangle]
pub unsafe extern "C" fn room_caption_lines(r: *mut Room, three: bool, out: *mut RoomCaption) {
    (*out) = zeroed::<RoomCaption>();
    let p: *mut Json = plan();
    let tag: *mut Json = (*r).tag;
    let spec: *mut Json = get(tag, c"labelSpec".as_ptr().cast_mut());
    let options: *mut Json = get(tag, c"labelOptions".as_ptr().cast_mut());
    let type_: *mut Json = get(
        get(p, c"roomTypeEdits".as_ptr().cast_mut()),
        text(tag, c"type".as_ptr().cast_mut()),
    );
    let defaults: *mut Json = get(settings(p), c"roomLabels".as_ptr().cast_mut());
    let labels: bool = (three as i32) != 0
        || (object_visible(p, tag, c"room-labels".as_ptr().cast_mut(), false) as i32) != 0;
    let dims: bool = (three as i32) != 0
        || (object_visible(p, tag, c"room-dims".as_ptr().cast_mut(), false) as i32) != 0;
    if !option(options, c"show".as_ptr().cast_mut(), true) || (!labels && !dims) {
        return;
    }
    let unnamed: bool = ((*text(tag, c"type".as_ptr().cast_mut())) == 0
        || (is(
            tag,
            c"type".as_ptr().cast_mut(),
            c"unspecified".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        && (*text(tag, c"name".as_ptr().cast_mut())) == 0;
    let mut custom: *mut i8 = text(spec, c"text".as_ptr().cast_mut());
    {
        let place = &raw mut custom;
        *place = (*place).offset(strspn(custom, c" \t\r\n".as_ptr().cast_mut()) as isize);
        *place
    };
    if (unnamed as i32) != 0
        && (*custom) == 0
        && !is(
            defaults,
            c"unspecified".as_ptr().cast_mut(),
            c"size".as_ptr().cast_mut(),
        )
    {
        return;
    }
    (*out).anchor = xy(spec);
    if !flag(spec, c"absolute".as_ptr().cast_mut())
        || get(spec, c"x".as_ptr().cast_mut()).is_null()
        || get(spec, c"y".as_ptr().cast_mut()).is_null()
    {
        (*out).anchor = add((*r).label, (*out).anchor);
    }
    (*out).height = clamp(
        number(
            spec,
            c"size".as_ptr().cast_mut(),
            number(defaults, c"size".as_ptr().cast_mut(), 9.0f64),
        ),
        0.1f64,
        120.0f64,
    );
    if (labels as i32) != 0
        && ((*custom as i32) != 0
            || (!unnamed
                && (show_part(options, type_, defaults, c"name".as_ptr().cast_mut()) as i32) != 0))
    {
        let label: *mut i8 = if (*custom as i32) != 0 {
            custom
        } else {
            room_name(app.lib, p, tag)
        };
        snprintf(
            &raw mut (*out).name as *mut i8,
            size_of::<[i8; 1024]>(),
            c"%s".as_ptr().cast_mut(),
            label,
        );
        if (*custom) == 0 && (flag(defaults, c"uppercase".as_ptr().cast_mut()) as i32) != 0 {
            let mut unicode: [u16; 1024] = [0; 1024];
            wide(
                &raw mut unicode as *mut u16,
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                &raw mut (*out).name as *mut i8,
            );
            CharUpperBuffW(
                &raw mut unicode as *mut u16,
                wcslen(&raw mut unicode as *mut u16) as u32,
            );
            WideCharToMultiByte(
                65001u32,
                0u32,
                &raw mut unicode as *mut u16,
                -1i32,
                &raw mut (*out).name as *mut i8,
                ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
                null_mut::<i8>(),
                null_mut::<i32>(),
            );
        }
        let mut save: *mut i8 = null_mut::<i8>();
        {
            let mut row: *mut i8 = strtok_s(
                &raw mut (*out).name as *mut i8,
                c"\r\n".as_ptr().cast_mut(),
                &raw mut save,
            );
            while !row.is_null() && (*out).n < 10 {
                {
                    if (*row.offset(strspn(row, c" \t".as_ptr().cast_mut()) as isize)) != 0 {
                        (*(&raw mut (*out).lines as *mut *mut i8).offset({
                            let place = &raw mut (*out).n;
                            let old = *place;
                            *place += 1;
                            old
                        }
                            as isize)) = row;
                    }
                }
                row = strtok_s(null_mut::<i8>(), c"\r\n".as_ptr().cast_mut(), &raw mut save);
            }
        }
    }
    (*out).names = (*out).n;
    if (dims as i32) != 0
        && (show_part(options, type_, defaults, c"dims".as_ptr().cast_mut()) as i32) != 0
    {
        format_room_size(
            &raw mut (*out).measure as *mut i8,
            room_dimensions(r),
            units(p),
        );
        (*(&raw mut (*out).lines as *mut *mut i8).offset({
            let place = &raw mut (*out).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = &raw mut (*out).measure as *mut i8;
    }
    if (labels as i32) != 0
        && (show_part(options, type_, defaults, c"area".as_ptr().cast_mut()) as i32) != 0
    {
        format_area(
            &raw mut (*out).area as *mut i8,
            if (is(
                defaults,
                c"areaKind".as_ptr().cast_mut(),
                c"standard".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                (*r).standard_area
            } else {
                (*r).area
            },
            units(p),
        );
        (*(&raw mut (*out).lines as *mut *mut i8).offset({
            let place = &raw mut (*out).n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = &raw mut (*out).area as *mut i8;
    }
}

unsafe extern "C" fn compare_types(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Json = *(a as *mut *mut Json);
    let y: *mut Json = *(b as *mut *mut Json);
    let d: f64 = number(x, c"order".as_ptr().cast_mut(), 500.0f64)
        - number(y, c"order".as_ptr().cast_mut(), 500.0f64);
    return if d < 0.0f64 {
        (-1i32)
    } else {
        (if d > 0.0f64 {
            1
        } else {
            _stricmp(
                text(x, c"label".as_ptr().cast_mut()),
                text(y, c"label".as_ptr().cast_mut()),
            )
        })
    };
}

unsafe fn resolved_type(
    rows: *mut Json,
    key: *mut i8,
    base: *mut Json,
    edit: *mut Json,
    custom: bool,
) {
    if flag(edit, c"deleted".as_ptr().cast_mut()) {
        return;
    }
    let r: *mut Json = push(
        rows,
        if !base.is_null() {
            copy(base)
        } else {
            node(OBJECT)
        },
    );
    if custom {
        setbool(r, c"builtin".as_ptr().cast_mut(), false);
        setbool(r, c"custom".as_ptr().cast_mut(), true);
        setnum(r, c"order".as_ptr().cast_mut(), 500.0f64);
    }
    merge_fields(r, edit);
    setstr(r, c"id".as_ptr().cast_mut(), key);
    if (*text(r, c"label".as_ptr().cast_mut())) == 0 {
        setstr(r, c"label".as_ptr().cast_mut(), key);
    }
    if (*text(r, c"fn".as_ptr().cast_mut())) == 0 {
        setstr(
            r,
            c"fn".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        );
    }
    let fn_: *mut i8 = text(r, c"fn".as_ptr().cast_mut());
    setstr(
        r,
        c"kind".as_ptr().cast_mut(),
        if (room_choice(c"deck|court|balcony".as_ptr().cast_mut(), fn_) as i32) != 0 {
            c"exterior".as_ptr().cast_mut()
        } else {
            fn_
        },
    );
    if get(edit, c"living".as_ptr().cast_mut()).is_null() {
        setbool(
            r,
            c"living".as_ptr().cast_mut(),
            strcmp(fn_, c"interior".as_ptr().cast_mut()) == 0,
        );
    }
    if get(edit, c"conditioned".as_ptr().cast_mut()).is_null() {
        setbool(
            r,
            c"conditioned".as_ptr().cast_mut(),
            strcmp(fn_, c"interior".as_ptr().cast_mut()) == 0
                || strcmp(fn_, c"open-below".as_ptr().cast_mut()) == 0,
        );
    }
}

unsafe fn plan_room_types(p: *mut Json) -> *mut Json {
    let result: *mut Json = node(ARRAY);
    let types: *mut Json = get(app.lib.data, c"rooms".as_ptr().cast_mut());
    let edits: *mut Json = get(p, c"roomTypeEdits".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(types) {
            {
                let t: *mut Json = at(types, i);
                resolved_type(result, id(t), t, get(edits, id(t)), false);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(edits) {
            {
                let o: *mut Json = at(edits, i);
                if (*o).key.is_null() || !find_id(types, (*o).key).is_null() || (*o).kind != OBJECT
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                resolved_type(result, (*o).key, profile(app.lib, p, (*o).key), o, true);
            }
            i += 1;
        }
    }
    if count(result) > 1 {
        qsort(
            (*result).child as *mut c_void,
            count(result) as usize,
            size_of::<*mut Json>(),
            compare_types as *mut c_void,
        );
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn room_types() -> *mut Json {
    return plan_room_types(plan());
}

unsafe fn reset_type_moldings(tag: *mut Json) {
    unset(tag, c"moldingList".as_ptr().cast_mut());
    unset(tag, c"moldings".as_ptr().cast_mut());
}

unsafe fn sync_type(p: *mut Json, tag: *mut Json, key: *mut i8) {
    let type_: *mut Json = profile(app.lib, p, key);
    let edit: *mut Json = get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), key);
    if type_.is_null() && edit.is_null() && !(strcmp(key, c"unspecified".as_ptr().cast_mut()) == 0)
    {
        return;
    }
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let prior: *mut Json = get(tag, c"typeApplied".as_ptr().cast_mut());
    let same: bool = is(prior, c"type".as_ptr().cast_mut(), key);
    if prior.is_null() && strcmp(key, c"unspecified".as_ptr().cast_mut()) == 0 {
        return;
    }
    if (same as i32) != 0 && (flag(type_, c"foreign".as_ptr().cast_mut()) as i32) != 0 {
        return;
    }
    let applied: *mut Json = if (same as i32) != 0 {
        prior
    } else {
        node(OBJECT)
    };
    if !same {
        setstr(applied, c"type".as_ptr().cast_mut(), key);
    }
    let mut slots: [*mut i8; 2] = [c"floor".as_ptr().cast_mut(), c"ceiling".as_ptr().cast_mut()];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let slot: *mut i8 = *(&raw mut slots as *mut *mut i8).offset(i as isize);
                let mut name: [i8; 768] = [0; 768];
                let len: i32 = snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 768]>(),
                    c"%s:%s".as_ptr().cast_mut(),
                    id(tag),
                    slot,
                );
                if (len >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32) || len < 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let current: *mut i8 = text(mats, &raw mut name as *mut i8);
                let prev: *mut i8 = text(prior, slot);
                if ((same as i32) != 0 || !get(mats, &raw mut name as *mut i8).is_null())
                    && !(strcmp(current, prev) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut want: *mut i8 = text(
                    if !get(edit, slot).is_null() {
                        edit
                    } else {
                        type_
                    },
                    slot,
                );
                if (flag(type_, c"foreign".as_ptr().cast_mut()) as i32) != 0
                    && get(edit, slot).is_null()
                    && !(strcmp(key, c"unspecified".as_ptr().cast_mut()) == 0)
                {
                    want = current;
                }
                if (same as i32) != 0 && strcmp(prev, want) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*want) != 0 {
                    if !(strcmp(current, want) == 0) {
                        setstr(mats, &raw mut name as *mut i8, want);
                    }
                    setstr(applied, slot, want);
                } else {
                    unset(mats, &raw mut name as *mut i8);
                    unset(applied, slot);
                }
            }
            i += 1;
        }
    }
    if !same {
        if !prior.is_null() {
            reset_type_moldings(tag);
        }
        put(tag, c"typeApplied".as_ptr().cast_mut(), applied);
    }
}

#[no_mangle]
pub unsafe extern "C" fn assign_room_type(tag: *mut Json, key: *mut i8) {
    if tag.is_null() || (*key) == 0 {
        return;
    }
    let p: *mut Json = plan();
    let automatic: bool = (*text(tag, c"name".as_ptr().cast_mut())) == 0
        || (is(
            tag,
            c"name".as_ptr().cast_mut(),
            c"Room".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            tag,
            c"name".as_ptr().cast_mut(),
            type_name(app.lib, p, text(tag, c"type".as_ptr().cast_mut())),
        ) as i32)
            != 0;
    if automatic {
        unset(tag, c"name".as_ptr().cast_mut());
    }
    if !is(tag, c"type".as_ptr().cast_mut(), key) {
        reset_type_moldings(tag);
    }
    setstr(tag, c"type".as_ptr().cast_mut(), key);
    sync_type(p, tag, text(tag, c"type".as_ptr().cast_mut()));
    if !is(
        tag,
        c"type".as_ptr().cast_mut(),
        c"unspecified".as_ptr().cast_mut(),
    ) {
        let options: *mut Json = get(tag, c"labelOptions".as_ptr().cast_mut());
        if !option(options, c"show".as_ptr().cast_mut(), true) {
            unset(options, c"show".as_ptr().cast_mut());
        }
        if count(options) == 0 {
            unset(tag, c"labelOptions".as_ptr().cast_mut());
        }
    }
}

unsafe fn numeric_room_option(o: *mut Json, key: *mut i8, lo: f64, hi: f64) {
    let x: *mut Json = get(o, key);
    if x.is_null() {
        return;
    }
    if ((*x).kind != NUMBER || !(fpclassify(2, 1, -1i32, -2i32, 0, (*x).number as f64) <= 0)) {
        unset(o, key);
    } else if (*x).number < lo || (*x).number > hi {
        setnum(o, key, clamp((*x).number, lo, hi));
    }
}

unsafe fn clean_room_options(tag: *mut Json) {
    let mut fields: [*mut i8; 5] = [
        c"structure".as_ptr().cast_mut(),
        c"ceiling".as_ptr().cast_mut(),
        c"labelOptions".as_ptr().cast_mut(),
        c"labelSpec".as_ptr().cast_mut(),
        c"typeApplied".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let x: *mut Json = get(tag, *(&raw mut fields as *mut *mut i8).offset(i as isize));
                if !x.is_null() && (*x).kind != OBJECT {
                    unset(tag, *(&raw mut fields as *mut *mut i8).offset(i as isize));
                }
            }
            i += 1;
        }
    }
    let old: *mut Json = get(tag, c"floorOffset".as_ptr().cast_mut());
    if !old.is_null() {
        if (*old).kind == NUMBER {
            setnum(
                ensure(tag, c"structure".as_ptr().cast_mut(), OBJECT),
                c"floorOffset".as_ptr().cast_mut(),
                (*old).number,
            );
        }
        unset(tag, c"floorOffset".as_ptr().cast_mut());
    }
    let s: *mut Json = get(tag, c"structure".as_ptr().cast_mut());
    let c: *mut Json = get(tag, c"ceiling".as_ptr().cast_mut());
    numeric_room_option(
        s,
        c"floorOffset".as_ptr().cast_mut(),
        -120i32 as f64,
        120.0f64,
    );
    numeric_room_option(s, c"floorFinish".as_ptr().cast_mut(), 0.0f64, 12.0f64);
    if fabs(num(s, c"floorOffset".as_ptr().cast_mut())) < 1e-06f64 {
        unset(s, c"floorOffset".as_ptr().cast_mut());
    }
    if !s.is_null() && count(s) == 0 {
        unset(tag, c"structure".as_ptr().cast_mut());
    }
    let mut bools: [*mut i8; 3] = [
        c"roofOver".as_ptr().cast_mut(),
        c"conditioned".as_ptr().cast_mut(),
        c"livingArea".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let x: *mut Json = get(tag, *(&raw mut bools as *mut *mut i8).offset(i as isize));
                if !x.is_null() && (*x).kind != J_BOOL {
                    unset(tag, *(&raw mut bools as *mut *mut i8).offset(i as isize));
                }
            }
            i += 1;
        }
    }
    let mut parts: [*mut i8; 4] = [
        c"show".as_ptr().cast_mut(),
        c"name".as_ptr().cast_mut(),
        c"dims".as_ptr().cast_mut(),
        c"area".as_ptr().cast_mut(),
    ];
    let options: *mut Json = get(tag, c"labelOptions".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let x: *mut Json = get(
                    options,
                    *(&raw mut parts as *mut *mut i8).offset(i as isize),
                );
                if !x.is_null() && (*x).kind != J_BOOL {
                    unset(
                        options,
                        *(&raw mut parts as *mut *mut i8).offset(i as isize),
                    );
                }
            }
            i += 1;
        }
    }
    if count(options) == 0 {
        unset(tag, c"labelOptions".as_ptr().cast_mut());
    }
    let label: *mut Json = get(tag, c"labelSpec".as_ptr().cast_mut());
    numeric_room_option(
        label,
        c"x".as_ptr().cast_mut(),
        -10000000.0f64,
        10000000.0f64,
    );
    numeric_room_option(
        label,
        c"y".as_ptr().cast_mut(),
        -10000000.0f64,
        10000000.0f64,
    );
    numeric_room_option(
        label,
        c"angle".as_ptr().cast_mut(),
        -360i32 as f64,
        360.0f64,
    );
    numeric_room_option(label, c"size".as_ptr().cast_mut(), 0.1f64, 120.0f64);
    if (flag(label, c"absolute".as_ptr().cast_mut()) as i32) != 0
        && (get(label, c"x".as_ptr().cast_mut()).is_null()
            || get(label, c"y".as_ptr().cast_mut()).is_null())
    {
        unset(label, c"absolute".as_ptr().cast_mut());
    }
    if c.is_null() {
        return;
    }
    if !room_choice(
        c"flat|vaulted|cathedral|tray|coffered|none"
            .as_ptr()
            .cast_mut(),
        text(c, c"type".as_ptr().cast_mut()),
    ) {
        setstr(c, c"type".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut());
    }
    if !get(c, c"direction".as_ptr().cast_mut()).is_null()
        && !room_choice(
            c"auto|x|y".as_ptr().cast_mut(),
            text(c, c"direction".as_ptr().cast_mut()),
        )
    {
        unset(c, c"direction".as_ptr().cast_mut());
    }
    if !get(c, c"traySides".as_ptr().cast_mut()).is_null()
        && !room_choice(
            c"vertical|sloped".as_ptr().cast_mut(),
            text(c, c"traySides".as_ptr().cast_mut()),
        )
    {
        unset(c, c"traySides".as_ptr().cast_mut());
    }
    numeric_room_option(c, c"height".as_ptr().cast_mut(), 24.0f64, 600.0f64);
    numeric_room_option(c, c"finish".as_ptr().cast_mut(), 0.0f64, 48.0f64);
    numeric_room_option(c, c"pitch".as_ptr().cast_mut(), 0.0f64, 24.0f64);
    numeric_room_option(c, c"trayInset".as_ptr().cast_mut(), 1.0f64, 240.0f64);
    numeric_room_option(c, c"trayRise".as_ptr().cast_mut(), 1.0f64, 72.0f64);
    numeric_room_option(c, c"cofferSpacing".as_ptr().cast_mut(), 12.0f64, 240.0f64);
    numeric_room_option(c, c"beamWidth".as_ptr().cast_mut(), 1.0f64, 24.0f64);
    numeric_room_option(c, c"beamDepth".as_ptr().cast_mut(), 1.0f64, 36.0f64);
    let mut flags: [*mut i8; 5] = [
        c"flip".as_ptr().cast_mut(),
        c"trayCrown".as_ptr().cast_mut(),
        c"followRoof".as_ptr().cast_mut(),
        c"trayRecess".as_ptr().cast_mut(),
        c"adjustWalls".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let x: *mut Json = get(c, *(&raw mut flags as *mut *mut i8).offset(i as isize));
                if !x.is_null() && (*x).kind != J_BOOL {
                    unset(c, *(&raw mut flags as *mut *mut i8).offset(i as isize));
                }
            }
            i += 1;
        }
    }
}

unsafe fn plane_point(p: *mut Json) -> bool {
    return fabs(number(p, c"x".as_ptr().cast_mut(), 100000000.0f64)) < 10000000.0f64
        && fabs(number(p, c"y".as_ptr().cast_mut(), 100000000.0f64)) < 10000000.0f64;
}

unsafe fn normalize_ceiling_planes(p: *mut Json) {
    let planes: *mut Json = get(p, c"ceilingPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = count(planes) - 1;
        'cycle1: while i >= 0 {
            {
                let o: *mut Json = at(planes, i);
                if (*id(o)) == 0
                    || find_id(
                        get(p, c"levels".as_ptr().cast_mut()),
                        text(o, c"levelId".as_ptr().cast_mut()),
                    )
                    .is_null()
                    || !plane_point(get(o, c"a".as_ptr().cast_mut()))
                    || !plane_point(get(o, c"b".as_ptr().cast_mut()))
                    || !plane_point(get(o, c"up".as_ptr().cast_mut()))
                    || length(vec(o)) < 1.0f64
                {
                    remove_at(planes, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let u: V = pt(o, c"up".as_ptr().cast_mut());
                if fabs(length(u) - 1.0f64) > 1e-07f64 {
                    setpt(
                        o,
                        c"up".as_ptr().cast_mut(),
                        if length(u) < 1e-07f64 {
                            perp(unit(vec(o)))
                        } else {
                            unit(u)
                        },
                    );
                }
                setnum(
                    o,
                    c"depth".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"depth".as_ptr().cast_mut(), 120.0f64),
                        1.0f64,
                        10000000.0f64,
                    ),
                );
                setnum(
                    o,
                    c"height".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"height".as_ptr().cast_mut(), 96.0f64),
                        12.0f64,
                        1200.0f64,
                    ),
                );
                setnum(
                    o,
                    c"pitch".as_ptr().cast_mut(),
                    clamp(
                        number(o, c"pitch".as_ptr().cast_mut(), 4.0f64),
                        0.0f64,
                        24.0f64,
                    ),
                );
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_room_tags(p: *mut Json) {
    normalize_ceiling_planes(p);
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let mut edits: *mut Json = get(p, c"roomTypeEdits".as_ptr().cast_mut());
    if !edits.is_null() && (*edits).kind != OBJECT {
        unset(p, c"roomTypeEdits".as_ptr().cast_mut());
        edits = null_mut::<Json>();
    }
    {
        let mut i: i32 = 0;
        while i < count(edits) {
            {
                let e: *mut Json = at(edits, i);
                if !get(e, c"fn".as_ptr().cast_mut()).is_null()
                    && !room_choice(
                        c"interior|garage|porch|slab|deck|balcony|court|attic|open-below"
                            .as_ptr()
                            .cast_mut(),
                        text(e, c"fn".as_ptr().cast_mut()),
                    )
                {
                    unset(e, c"fn".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            {
                let tag: *mut Json = at(tags, i);
                clean_room_options(tag);
                let mut key: *mut i8 = text(tag, c"type".as_ptr().cast_mut());
                if (*key as i32) != 0
                    && (flag(get(edits, key), c"deleted".as_ptr().cast_mut()) as i32) != 0
                {
                    unset(tag, c"type".as_ptr().cast_mut());
                    key = c"unspecified".as_ptr().cast_mut();
                }
                if (*id(tag) as i32) != 0 && !app.lib.data.is_null() {
                    sync_type(
                        p,
                        tag,
                        if (*key as i32) != 0 {
                            key
                        } else {
                            c"unspecified".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn room_floor_offset(tag: *mut Json) -> f64 {
    return number(
        tag,
        c"floorOffset".as_ptr().cast_mut(),
        num(
            get(tag, c"structure".as_ptr().cast_mut()),
            c"floorOffset".as_ptr().cast_mut(),
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn room_wall_height(f: *mut Faces, index: i32, fallback: f64) -> f64 {
    if index < 0 || index >= (*f).n {
        return fallback;
    }
    let r: *mut Room = (*f).room.offset(index as isize);
    let mut result: f64 = 10000000000.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while !(*r).edges.is_null() && i < (*r).n {
            {
                let e: Stretch = *(*f)
                    .edge
                    .offset(((*(*r).edges.offset(i as isize)) / 2) as isize);
                let w: *mut Json = e.wall;
                if (is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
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
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let d: f64 = dist(pt(w, c"a".as_ptr().cast_mut()), e.a);
                result = fmin(result, wall_top(w, d));
            }
            i += 1;
        }
    }
    return if result < 10000000000.0f64 {
        result
    } else {
        fallback
    };
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_base(f: *mut Faces, index: i32, fallback: f64) -> f64 {
    if index < 0 || index >= (*f).n {
        return fallback;
    }
    let height: f64 = num(
        get(
            (*(*f).room.offset(index as isize)).tag,
            c"ceiling".as_ptr().cast_mut(),
        ),
        c"height".as_ptr().cast_mut(),
    );
    return if height > 0.0f64 {
        height
    } else {
        room_wall_height(f, index, fallback)
    };
}

#[no_mangle]
pub unsafe extern "C" fn living_room_area(f: *mut Faces, index: i32, level: *mut Json) -> bool {
    return room_living(plan(), f, index, level);
}

#[no_mangle]
pub unsafe extern "C" fn room_living(
    p: *mut Json,
    f: *mut Faces,
    index: i32,
    level: *mut Json,
) -> bool {
    if index < 0 || index >= (*f).n {
        return false;
    }
    let tag: *mut Json = (*(*f).room.offset(index as isize)).tag;
    return option(
        tag,
        c"livingArea".as_ptr().cast_mut(),
        (room_counts(app.lib, p, tag, false) as i32) != 0
            && room_wall_height(
                f,
                index,
                number(level, c"height".as_ptr().cast_mut(), 96.0f64),
            ) >= 48.0f64,
    );
}

unsafe fn has_words(value: *mut i8, words: *mut i8) -> bool {
    let mut word: *mut i8 = words;
    while (*word) != 0 {
        let len: usize = strcspn(word, c"|".as_ptr().cast_mut());
        let mut p: *mut i8 = value;
        while (*p) != 0 {
            if (p == value || (*p.offset(-1i32 as isize) as i32) == 32)
                && strncmp(p, word, len) == 0
                && ((*p.offset(len as isize)) == 0 || (*p.offset(len as isize) as i32) == 32)
            {
                return true;
            }
            p = p.add(1);
        }
        {
            let place = &raw mut word;
            *place = (*place).offset(len as isize);
            *place
        };
        if (*word) != 0 {
            word = word.add(1);
        }
    }
    return false;
}

unsafe fn evidence_words(out: *mut i8, cap: usize, n: *mut usize, mut part: *mut i8) {
    while ((*part as i32) != 0 && (*n) + 2usize < cap) {
        {
            let ch: u8 = *part as u8;
            if ((ch as i32) < 128 && isalnum(ch as i32) != 0) {
                (*out.offset({
                    let place = n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = tolower(ch as i32) as i8;
            } else if (*n) != 0 && (*out.offset(((*n) - 1usize) as isize) as i32) != 32 {
                (*out.offset({
                    let place = n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = 32 as i8;
            }
        }
        part = part.add(1);
    }
    if ((*n) != 0 && (*out.offset(((*n) - 1usize) as isize) as i32) != 32 && (*n) + 1usize < cap) {
        (*out.offset({
            let place = n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = 32 as i8;
    }
    (*out.offset(*n as isize)) = 0 as i8;
}

unsafe fn room_suggestion(
    faces: *mut Faces,
    index: i32,
    level: *mut i8,
    reason: *mut i8,
) -> *mut i8 {
    if index < 0 || index >= (*faces).n {
        return null_mut::<i8>();
    }
    let mut r: Room = *(*faces).room.offset(index as isize);
    let items: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    let mut count0: i32 = 0;
    let mut cabinets: i32 = 0;
    let mut sinks: i32 = 0;
    let mut doors: i32 = 0;
    let mut external: i32 = 0;
    let area: f64 = r.area / 144.0f64;
    let d: V = room_dimensions(&raw mut r);
    let small: f64 = fmin(d.x, d.y);
    const CAR: i32 = 0;
    const TOILET: i32 = 1;
    const BATH: i32 = 2;
    const BED: i32 = 3;
    const COOK: i32 = 4;
    const LAUNDRY: i32 = 5;
    const ROD: i32 = 6;
    const SHELF: i32 = 7;
    const DINING: i32 = 8;
    const LIVING: i32 = 9;
    const OFFICE: i32 = 10;
    const GYM: i32 = 11;
    const MECH: i32 = 12;
    static mut patterns: [*mut i8; 13] = unsafe {
        [c"car|cars|truck|suv|vehicle|automobile|sedan|minivan|pickup".as_ptr().cast_mut(), c"toilet|toilets|wc|water closet|bidet".as_ptr().cast_mut(), c"tub|bathtub|bath tub|shower|showers|soaking".as_ptr().cast_mut(), c"bed|beds|bunk|daybed|crib|headboard".as_ptr().cast_mut(), c"range|stove|cooktop|oven|ovens|refrigerator|fridge|dishwasher|microwave|kitchen".as_ptr().cast_mut(), c"washer|dryer|washing machine|laundry".as_ptr().cast_mut(), c"closet|hanging rod|clothes rod|wardrobe".as_ptr().cast_mut(), c"shelving|shelf|shelves".as_ptr().cast_mut(), c"dining|dinette|buffet|sideboard|china cabinet".as_ptr().cast_mut(), c"sofa|couch|sectional|loveseat|love seat|recliner|armchair|television|tv|fireplace|piano".as_ptr().cast_mut(), c"desk|office|bookcase|bookshelf|filing|file cabinet|workstation".as_ptr().cast_mut(), c"treadmill|elliptical|exercise|weight|weights|rowing|gym|bench press".as_ptr().cast_mut(), c"furnace|water heater|boiler|air handler|hvac|electrical panel|breaker panel".as_ptr().cast_mut()]
    };
    static mut exclude: [*mut i8; 8] = unsafe {
        [
            null_mut::<i8>(),
            null_mut::<i8>(),
            c"tub chair|shower curtain rod".as_ptr().cast_mut(),
            c"bedside|bed bench|flower bed|bedding|truck bed"
                .as_ptr()
                .cast_mut(),
            c"toy".as_ptr().cast_mut(),
            c"dishwasher".as_ptr().cast_mut(),
            null_mut::<i8>(),
            c"bookshelf|bookshelves|bookcase|wall shelf|floating shelf"
                .as_ptr()
                .cast_mut(),
        ]
    };
    let mut found: [*mut i8; 13] = [null_mut::<i8>(); 13];
    let mut primary: bool = false;
    let mut tub: bool = false;
    let mut shower: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), level) || !inside(xy(o), r.p, r.n) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let def: *mut Json = definition(app.lib, o);
                let keywords: *mut Json = get(def, c"keywords".as_ptr().cast_mut());
                let name: *mut i8 = if (*text(def, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(def, c"name".as_ptr().cast_mut())
                } else {
                    text(o, c"catalogId".as_ptr().cast_mut())
                };
                let label: *mut i8 = text(o, c"label".as_ptr().cast_mut());
                let category: *mut i8 = text(def, c"category".as_ptr().cast_mut());
                let last: *mut i8 = strrchr(category, 47);
                let mut words: [i8; 8192] = [0; 8192];
                let mut used: usize = 0usize;
                evidence_words(
                    &raw mut words as *mut i8,
                    size_of::<[i8; 8192]>(),
                    &raw mut used,
                    label,
                );
                evidence_words(
                    &raw mut words as *mut i8,
                    size_of::<[i8; 8192]>(),
                    &raw mut used,
                    name,
                );
                evidence_words(
                    &raw mut words as *mut i8,
                    size_of::<[i8; 8192]>(),
                    &raw mut used,
                    if !last.is_null() {
                        last.offset(1isize)
                    } else {
                        category
                    },
                );
                {
                    let mut k: i32 = 0;
                    while k < count(keywords) {
                        evidence_words(
                            &raw mut words as *mut i8,
                            size_of::<[i8; 8192]>(),
                            &raw mut used,
                            str(at(keywords, k)),
                        );
                        k += 1;
                    }
                }
                count0 += 1;
                {
                    let mut j: i32 = 0;
                    'cycle3: while (j
                        < ((size_of::<[*mut i8; 13]>() / size_of::<*mut i8>()) as i32))
                    {
                        {
                            if (!(*(&raw mut found as *mut *mut i8).offset(j as isize)).is_null()
                                || !has_words(
                                    &raw mut words as *mut i8,
                                    *(&raw mut patterns as *mut *mut i8).offset(j as isize),
                                )
                                || (j
                                    < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)
                                    && !(*(&raw mut exclude as *mut *mut i8).offset(j as isize))
                                        .is_null()
                                    && (has_words(
                                        &raw mut words as *mut i8,
                                        *(&raw mut exclude as *mut *mut i8).offset(j as isize),
                                    ) as i32)
                                        != 0))
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            (*(&raw mut found as *mut *mut i8).offset(j as isize)) =
                                if (*label as i32) != 0 { label } else { name };
                            if j == BED {
                                primary = (has_words(
                                    &raw mut words as *mut i8,
                                    c"king".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                    || (area >= 200.0f64
                                        && (has_words(
                                            &raw mut words as *mut i8,
                                            c"queen".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0);
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let place = &raw mut tub;
                    *place = ((*place as i32)
                        | (has_words(
                            &raw mut words as *mut i8,
                            c"tub|bathtub".as_ptr().cast_mut(),
                        ) as i32))
                        != 0;
                    *place
                };
                {
                    let place = &raw mut shower;
                    *place = ((*place as i32)
                        | (has_words(&raw mut words as *mut i8, c"shower".as_ptr().cast_mut())
                            as i32))
                        != 0;
                    *place
                };
                if has_words(
                    &raw mut words as *mut i8,
                    c"sink|vanity|lavatory|basin".as_ptr().cast_mut(),
                ) {
                    sinks += 1;
                }
                if _strnicmp(category, c"Cabinets".as_ptr().cast_mut(), 8usize) == 0
                    && ((*category.offset(8isize)) == 0 || (*category.offset(8isize) as i32) == 47)
                    && !has_words(&raw mut words as *mut i8, c"vanity".as_ptr().cast_mut())
                    && _stricmp(category, c"Cabinets/Bath".as_ptr().cast_mut()) != 0
                {
                    cabinets += 1;
                }
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        'cycle4: while k < count(ops) {
            {
                let o: *mut Json = at(ops, k);
                if is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"window".as_ptr().cast_mut(),
                ) {
                    {
                        k += 1;
                        continue 'cycle4;
                    }
                }
                let w: *mut Json = host(plan(), o);
                if w.is_null() {
                    {
                        k += 1;
                        continue 'cycle4;
                    }
                }
                let pos: V = along(w, num(o, c"offset".as_ptr().cast_mut()));
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < r.n {
                        {
                            let e: Stretch = *(*faces)
                                .edge
                                .offset(((*r.edges.offset(j as isize)) / 2) as isize);
                            if w != e.wall || dist(pos, closest(pos, e.a, e.b)) > 1e-06f64 {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            doors += 1;
                            if ((is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut())
                                as i32)
                                != 0
                                && (e.left < 0 || e.right < 0))
                            {
                                external += 1;
                            }
                            break 'cycle5;
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    let mut source: i32 = -1i32;
    let mut type_: *mut i8 = null_mut::<i8>();
    if !(*(&raw mut found as *mut *mut i8).offset(CAR as isize)).is_null() {
        source = CAR;
        type_ = c"garage".as_ptr().cast_mut();
    } else if !(*(&raw mut found as *mut *mut i8).offset(TOILET as isize)).is_null()
        || !(*(&raw mut found as *mut *mut i8).offset(BATH as isize)).is_null()
    {
        if (*(&raw mut found as *mut *mut i8).offset(BATH as isize)).is_null() {
            source = TOILET;
            type_ = c"half-bath".as_ptr().cast_mut();
        } else {
            snprintf(
                reason,
                512usize,
                c"%s%s%s".as_ptr().cast_mut(),
                if !(*(&raw mut found as *mut *mut i8).offset(TOILET as isize)).is_null() {
                    (*(&raw mut found as *mut *mut i8).offset(TOILET as isize))
                } else {
                    c"".as_ptr().cast_mut()
                },
                if !(*(&raw mut found as *mut *mut i8).offset(TOILET as isize)).is_null() {
                    c" + ".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                *(&raw mut found as *mut *mut i8).offset(BATH as isize),
            );
            return if ((tub as i32) != 0 && (shower as i32) != 0)
                || sinks >= 2
                || (area >= 100.0f64
                    && !(*(&raw mut found as *mut *mut i8).offset(TOILET as isize)).is_null())
            {
                c"primary-bath".as_ptr().cast_mut()
            } else {
                c"bath".as_ptr().cast_mut()
            };
        }
    } else if !(*(&raw mut found as *mut *mut i8).offset(BED as isize)).is_null() {
        source = BED;
        type_ = if (primary as i32) != 0 {
            c"primary-bedroom".as_ptr().cast_mut()
        } else {
            c"bedroom".as_ptr().cast_mut()
        };
    } else if !(*(&raw mut found as *mut *mut i8).offset(COOK as isize)).is_null() || cabinets >= 3
    {
        if (*(&raw mut found as *mut *mut i8).offset(COOK as isize)).is_null() {
            snprintf(
                reason,
                512usize,
                c"%d cabinets".as_ptr().cast_mut(),
                cabinets,
            );
            return c"kitchen".as_ptr().cast_mut();
        }
        source = COOK;
        type_ = c"kitchen".as_ptr().cast_mut();
    } else if !(*(&raw mut found as *mut *mut i8).offset(LAUNDRY as isize)).is_null() {
        source = LAUNDRY;
        type_ = c"laundry".as_ptr().cast_mut();
    } else if ((!(*(&raw mut found as *mut *mut i8).offset(ROD as isize)).is_null()
        && area <= 150.0f64)
        || (!(*(&raw mut found as *mut *mut i8).offset(SHELF as isize)).is_null()
            && area < 50.0f64))
    {
        source = if !(*(&raw mut found as *mut *mut i8).offset(ROD as isize)).is_null() {
            ROD
        } else {
            SHELF
        };
        type_ = if area >= 36.0f64 && small >= 60.0f64 {
            c"walk-in-closet".as_ptr().cast_mut()
        } else {
            c"closet".as_ptr().cast_mut()
        };
    } else {
        static mut names: [*mut i8; 5] = unsafe {
            [
                c"dining".as_ptr().cast_mut(),
                c"living".as_ptr().cast_mut(),
                c"office".as_ptr().cast_mut(),
                c"gym".as_ptr().cast_mut(),
                c"mechanical".as_ptr().cast_mut(),
            ]
        };
        {
            let mut j: i32 = DINING;
            'cycle6: while j <= MECH {
                if !(*(&raw mut found as *mut *mut i8).offset(j as isize)).is_null() {
                    source = j;
                    type_ = *(&raw mut names as *mut *mut i8).offset((j - DINING) as isize);
                    break 'cycle6;
                }
                j += 1;
            }
        }
    }
    if !type_.is_null() {
        snprintf(
            reason,
            512usize,
            c"%s".as_ptr().cast_mut(),
            *(&raw mut found as *mut *mut i8).offset(source as isize),
        );
        return type_;
    }
    if small > 0.0f64 && small <= 78.0f64 && fmax(d.x, d.y) / small >= 2.2f64 && doors >= 2 {
        snprintf(
            reason,
            512usize,
            c"Long and narrow, %d doors".as_ptr().cast_mut(),
            doors,
        );
        return c"hall".as_ptr().cast_mut();
    }
    if area > 0.0f64 && area < 36.0f64 && doors <= 1 && small >= 18.0f64 {
        strcpy(reason, c"Small room".as_ptr().cast_mut());
        return c"closet".as_ptr().cast_mut();
    }
    if external != 0 && area <= 100.0f64 && count0 == 0 {
        strcpy(reason, c"Exterior door in a small room".as_ptr().cast_mut());
        return c"entry".as_ptr().cast_mut();
    }
    return null_mut::<i8>();
}

#[no_mangle]
pub unsafe extern "C" fn infer_room(faces: *mut Faces, index: i32, level: *mut i8) -> *mut i8 {
    let mut reason: [i8; 512] = [0; 512];
    return room_suggestion(faces, index, level, &raw mut reason as *mut i8);
}

/* Selection must not dirty the plan. An unnamed room needs a real tag only
when the user edits it. Its temporary identity lasts until the next
rebuild of the floor's room graph. */

#[no_mangle]
pub unsafe extern "C" fn automatic_room(o: *mut Json) -> bool {
    let refs: *mut Json = get(app.room_refs, c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(refs) {
            if at(refs, i) == o {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn clear_room_references() {
    if app.room_refs.is_null() {
        return;
    }
    {
        let mut i: i32 = selection_count() - 1;
        while i >= 0 {
            if automatic_room(selected_at(i)) {
                toggle_selection(selected_at(i));
            }
            i -= 1;
        }
    }
    if automatic_room(app.picked_owner) {
        app.picked_owner = null_mut::<Json>();
    }
    drop(app.room_refs);
    app.room_refs = null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn room_index(tag: *mut Json) -> i32 {
    if tag.is_null() {
        return room_at(&raw mut app.faces, app.mouse);
    }
    if automatic_room(tag) {
        return room_at(&raw mut app.faces, pt(tag, c"at".as_ptr().cast_mut()));
    }
    {
        let mut i: i32 = 0;
        while i < app.faces.n {
            if (*app.faces.room.offset(i as isize)).tag == tag {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn temporary_tag(r: *mut Room) -> *mut Json {
    let tags: *mut Json = get(app.room_refs, c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            {
                let t: *mut Json = at(tags, i);
                if ((here(t) as i32) != 0
                    && dist(pt(t, c"at".as_ptr().cast_mut()), (*r).label) < 1e-06f64)
                {
                    return t;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn room_at_point(pos: V) -> *mut Json {
    let index: i32 = room_at(&raw mut app.faces, pos);
    if index < 0 {
        return null_mut::<Json>();
    }
    let tag: *mut Json = (*app.faces.room.offset(index as isize)).tag;
    if !object_visible(plan(), tag, c"rooms".as_ptr().cast_mut(), false)
        || (layer_locked(object_layer(plan(), tag, c"rooms".as_ptr().cast_mut())) as i32) != 0
        || (item_locked(tag) as i32) != 0
    {
        return null_mut::<Json>();
    }
    return room_reference(index);
}

#[no_mangle]
pub unsafe extern "C" fn room_reference(index: i32) -> *mut Json {
    if index < 0 || index >= app.faces.n {
        return null_mut::<Json>();
    }
    let r: *mut Room = app.faces.room.offset(index as isize);
    if !(*r).tag.is_null() {
        return (*r).tag;
    }
    let mut tag: *mut Json = temporary_tag(r);
    if tag.is_null() {
        if app.room_refs.is_null() {
            app.room_refs = node(OBJECT);
        }
        tag = create(app.room_refs, c"roomTags".as_ptr().cast_mut(), level_id());
        setpt(tag, c"at".as_ptr().cast_mut(), (*r).label);
    }
    return tag;
}

#[no_mangle]
pub unsafe extern "C" fn stored_room(index: i32) -> *mut Json {
    if index < 0 || index >= app.faces.n {
        return null_mut::<Json>();
    }
    let r: *mut Room = app.faces.room.offset(index as isize);
    if !(*r).tag.is_null() {
        return (*r).tag;
    }
    let temp: *mut Json = temporary_tag(r);
    let tag: *mut Json = if !temp.is_null() {
        push(get(plan(), c"roomTags".as_ptr().cast_mut()), copy(temp))
    } else {
        create(plan(), c"roomTags".as_ptr().cast_mut(), level_id())
    };
    setpt(tag, c"at".as_ptr().cast_mut(), (*r).label);
    if !temp.is_null() {
        if app.sel == temp {
            app.sel = tag;
        }
        {
            let mut i: i32 = 0;
            while i < app.others_count {
                if (*(&raw mut app.others as *mut *mut Json).offset(i as isize)) == temp {
                    (*(&raw mut app.others as *mut *mut Json).offset(i as isize)) = tag;
                }
                i += 1;
            }
        }
    }
    return {
        let value = tag;
        (*r).tag = value;
        value
    };
}

unsafe fn room_paint(faces: *mut Faces, e: Stretch, right: bool) -> *mut i8 {
    let room: i32 = if (right as i32) != 0 { e.right } else { e.left };
    let ref_: *mut i8 = (if room < 0 {
        c"outside".as_ptr().cast_mut()
    } else {
        id((*(*faces).room.offset(room as isize)).tag)
    });
    let mut slot: [i8; 512] = [0; 512];
    snprintf(
        &raw mut slot as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s@%s".as_ptr().cast_mut(),
        if (right as i32) != 0 {
            c"right".as_ptr().cast_mut()
        } else {
            c"left".as_ptr().cast_mut()
        },
        ref_,
    );
    return surface_override(plan(), e.wall, &raw mut slot as *mut i8);
}

unsafe fn copy_side(clip: *mut Json, w: *mut Json, right: bool, material0: *mut i8) {
    let mut key: [i8; 768] = [0; 768];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(w),
        if (right as i32) != 0 {
            c"right".as_ptr().cast_mut()
        } else {
            c"left".as_ptr().cast_mut()
        },
    );
    let m: *mut Json = get(clip, c"materials".as_ptr().cast_mut());
    if (*material0) != 0 {
        setstr(m, &raw mut key as *mut i8, material0);
    } else {
        unset(m, &raw mut key as *mut i8);
    }
}

unsafe fn room_picked(f: *mut Faces, index: i32) -> bool {
    return index >= 0
        && (selected(if !(*(*f).room.offset(index as isize)).tag.is_null() {
            (*(*f).room.offset(index as isize)).tag
        } else {
            temporary_tag((*f).room.offset(index as isize))
        }) as i32)
            != 0;
}

unsafe fn room_edge(f: *mut Faces, e: Stretch) -> bool {
    return (room_picked(f, e.left) as i32) != 0 || (room_picked(f, e.right) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn room_selected(index: i32) -> bool {
    return (index < app.faces.n && (room_picked(&raw mut app.faces, index) as i32) != 0);
}

unsafe fn clip_stretch(clip: *mut Json, w: *mut Json, a: V, b: V, left: *mut i8, right: *mut i8) {
    let u: V = unit(vec(w));
    let start: f64 = clamp(
        dot(sub(a, pt(w, c"a".as_ptr().cast_mut())), u),
        0.0f64,
        length(vec(w)),
    );
    let end: f64 = clamp(
        dot(sub(b, pt(w, c"a".as_ptr().cast_mut())), u),
        0.0f64,
        length(vec(w)),
    );
    if end - start < 0.5f64 {
        return;
    }
    let piece: *mut Json = create(
        clip,
        c"walls".as_ptr().cast_mut(),
        text(w, c"levelId".as_ptr().cast_mut()),
    );
    {
        let mut i: i32 = 0;
        while i < count(w) {
            {
                let prop: *mut Json = at(w, i);
                if !(strcmp((*prop).key, c"id".as_ptr().cast_mut()) == 0) {
                    put(piece, (*prop).key, copy(prop));
                }
            }
            i += 1;
        }
    }
    setpt(piece, c"a".as_ptr().cast_mut(), along(w, start));
    setpt(piece, c"b".as_ptr().cast_mut(), along(w, end));
    if !get(w, c"heightB".as_ptr().cast_mut()).is_null() {
        setnum(piece, c"height".as_ptr().cast_mut(), wall_top(w, start));
        setnum(piece, c"heightB".as_ptr().cast_mut(), wall_top(w, end));
    }
    if start > 1e-05f64 || end < length(vec(w)) - 1e-05f64 {
        unset(piece, c"curve".as_ptr().cast_mut());
    }
    clip_appearance(clip, c"walls".as_ptr().cast_mut(), w, piece);
    copy_side(clip, piece, false, left);
    copy_side(clip, piece, true, right);
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    let dest: *mut Json = get(clip, c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let offset: f64 = num(o, c"offset".as_ptr().cast_mut());
                if !is(o, c"wallId".as_ptr().cast_mut(), id(w))
                    || offset < start - 1e-06f64
                    || offset > end + 1e-06f64
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut opening: *mut Json = find_id(dest, id(o));
                if opening.is_null() {
                    opening = push(dest, copy(o));
                    clip_appearance(clip, c"openings".as_ptr().cast_mut(), o, opening);
                } else if !is(opening, c"wallId".as_ptr().cast_mut(), id(w)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                setstr(opening, c"wallId".as_ptr().cast_mut(), id(piece));
                setnum(opening, c"offset".as_ptr().cast_mut(), offset - start);
            }
            i += 1;
        }
    }
}

unsafe fn enclosed_by_selection(f: *mut Faces, r: *mut Room) -> bool {
    if (*r).edges.is_null() || (*r).n < 3 {
        return false;
    }
    {
        let mut j: i32 = 0;
        while j < (*r).n {
            if !selected(
                (*(*f)
                    .edge
                    .offset(((*(*r).edges.offset(j as isize)) / 2) as isize))
                .wall,
            ) {
                return false;
            }
            j += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn follow_room_walls(t: Transform) {
    {
        let mut i: i32 = 0;
        while i < app.faces.n {
            {
                let r: *mut Room = app.faces.room.offset(i as isize);
                if !(*r).tag.is_null()
                    && !selected((*r).tag)
                    && (enclosed_by_selection(&raw mut app.faces, r) as i32) != 0
                {
                    transform_item((*r).tag, t);
                }
            }
            i += 1;
        }
    }
}

/* A shared wall may border several rooms. Copy only the runs bordering
selected rooms and separate adjoining runs where a finish changes. */

#[no_mangle]
pub unsafe extern "C" fn copy_room_walls(clip: *mut Json) {
    let f: *mut Faces = &raw mut app.faces;
    let walls: *mut Json = get(clip, c"walls".as_ptr().cast_mut());
    let tags: *mut Json = get(clip, c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            if automatic_room(selected_at(i)) {
                push(tags, copy(selected_at(i)));
            }
            i += 1;
        }
    }
    if count(walls) == 0 && count(tags) == 0 {
        return;
    }
    if count(tags) == selection_count() && count(tags) != 0 {
        setbool(clip, c"roomOnly".as_ptr().cast_mut(), true);
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*f).n {
            {
                let r: *mut Room = (*f).room.offset(i as isize);
                if (*r).tag.is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut tag: *mut Json = find_id(tags, id((*r).tag));
                if tag.is_null() && count(walls) != 0 && (enclosed_by_selection(f, r) as i32) != 0 {
                    tag = push(tags, copy((*r).tag));
                    clip_appearance(clip, c"roomTags".as_ptr().cast_mut(), (*r).tag, tag);
                }
                if !tag.is_null() {
                    setpt(tag, c"at".as_ptr().cast_mut(), (*r).label);
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < (*f).edges {
            let w: *mut Json = (*(*f).edge.offset(i as isize)).wall;
            let mut end: i32 = i + 1;
            while (end < (*f).edges && (*(*f).edge.offset(end as isize)).wall == w) {
                end += 1;
            }
            if selected(w) {
                let mut best: i32 = i;
                {
                    let mut k: i32 = i + 1;
                    while k < end {
                        if dist(
                            (*(*f).edge.offset(k as isize)).a,
                            (*(*f).edge.offset(k as isize)).b,
                        ) > dist(
                            (*(*f).edge.offset(best as isize)).a,
                            (*(*f).edge.offset(best as isize)).b,
                        ) {
                            best = k;
                        }
                        k += 1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        copy_side(
                            clip,
                            w,
                            k != 0,
                            room_paint(f, *(*f).edge.offset(best as isize), k != 0),
                        );
                        k += 1;
                    }
                }
                i = end;
                {
                    continue 'cycle3;
                }
            }
            'cycle7: while i < end {
                let mut e: Stretch = *(*f).edge.offset({
                    let place = &raw mut i;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                if !room_edge(f, e) {
                    {
                        continue 'cycle7;
                    }
                }
                let left: *mut i8 = room_paint(f, e, false);
                let right: *mut i8 = room_paint(f, e, true);
                'cycle8: while i < end {
                    let next: Stretch = *(*f).edge.offset(i as isize);
                    if dist(e.b, next.a) > 0.001f64
                        || !room_edge(f, next)
                        || !(strcmp(left, room_paint(f, next, false)) == 0)
                        || !(strcmp(right, room_paint(f, next, true)) == 0)
                    {
                        break 'cycle8;
                    }
                    e.b = next.b;
                    i += 1;
                }
                clip_stretch(clip, w, e.a, e.b, left, right);
            }
        }
    }
}

unsafe fn ensure_tag(r: *mut Room, level: *mut i8) -> *mut Json {
    if (*r).tag.is_null() {
        if !app.room_refs.is_null() && strcmp(level_id(), level) == 0 {
            {
                let mut i: i32 = 0;
                while i < app.faces.n {
                    if app.faces.room.offset(i as isize) == r {
                        return stored_room(i);
                    }
                    i += 1;
                }
            }
        }
        (*r).tag = create(plan(), c"roomTags".as_ptr().cast_mut(), level);
        setpt((*r).tag, c"at".as_ptr().cast_mut(), (*r).label);
    }
    return (*r).tag;
}

unsafe fn auto_rooms() {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let mut f: Faces = detect(plan(), id(l));
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < f.n {
                        {
                            let r: *mut Room = f.room.offset(j as isize);
                            if (*text((*r).tag, c"type".as_ptr().cast_mut()) as i32) != 0
                                && !is(
                                    (*r).tag,
                                    c"type".as_ptr().cast_mut(),
                                    c"unspecified".as_ptr().cast_mut(),
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut reason: [i8; 512] = [0; 512];
                            let key: *mut i8 =
                                room_suggestion(&raw mut f, j, id(l), &raw mut reason as *mut i8);
                            if key.is_null() {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut caption: [i8; 1024] = [0; 1024];
                            let mut size: [i8; 160] = [0; 160];
                            format_room_size(
                                &raw mut size as *mut i8,
                                room_dimensions(r),
                                units(plan()),
                            );
                            snprintf(
                                &raw mut caption as *mut i8,
                                size_of::<[i8; 1024]>(),
                                c"%s   /   %s   (%s)".as_ptr().cast_mut(),
                                text(l, c"name".as_ptr().cast_mut()),
                                type_name(app.lib, plan(), key),
                                &raw mut size as *mut i8,
                            );
                            let row: *mut Json = list_row(
                                rows,
                                &raw mut caption as *mut i8,
                                &raw mut reason as *mut i8,
                            );
                            setstr(row, c"type".as_ptr().cast_mut(), key);
                            setstr(row, c"levelId".as_ptr().cast_mut(), id(l));
                            setstr(row, c"tag".as_ptr().cast_mut(), id((*r).tag));
                            setpt(row, c"at".as_ptr().cast_mut(), (*r).label);
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
    if count(rows) == 0 {
        drop(rows);
        notice(wide_ptr!(
            "No unnamed rooms matched the available furniture, fixtures or room shapes."
        ));
        return;
    }
    list_row(
        rows,
        c"Apply all suggestions".as_ptr().cast_mut(),
        c"Apply all the suggestions above as one undo step."
            .as_ptr()
            .cast_mut(),
    );
    let index: i32 = choose_item(
        null_mut::<c_void>(),
        wide_ptr!("Auto-Name Rooms"),
        rows,
        count(rows) - 1,
        wide_ptr!("Apply"),
    );
    if index >= 0 {
        {
            let mut i: i32 = 0;
            'cycle3: while i < count(rows) - 1 {
                {
                    if index != count(rows) - 1 && i != index {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let r: *mut Json = at(rows, i);
                    let mut tag: *mut Json = find_id(
                        get(plan(), c"roomTags".as_ptr().cast_mut()),
                        text(r, c"tag".as_ptr().cast_mut()),
                    );
                    if tag.is_null() {
                        tag = create(
                            plan(),
                            c"roomTags".as_ptr().cast_mut(),
                            text(r, c"levelId".as_ptr().cast_mut()),
                        );
                        setpt(
                            tag,
                            c"at".as_ptr().cast_mut(),
                            pt(r, c"at".as_ptr().cast_mut()),
                        );
                    }
                    assign_room_type(tag, text(r, c"type".as_ptr().cast_mut()));
                }
                i += 1;
            }
        }
        changed(true);
    }
    drop(rows);
}

unsafe fn accumulate(row: *mut Json, field0: *mut i8, amount: f64) {
    setnum(row, field0, num(row, field0) + amount);
}

#[no_mangle]
pub unsafe extern "C" fn room_summary() -> *mut Json {
    let result: *mut Json = node(OBJECT);
    let floors: *mut Json = put(result, c"floors".as_ptr().cast_mut(), node(ARRAY));
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let floor0: *mut Json = push(floors, node(OBJECT));
                let rooms: *mut Json = put(floor0, c"rooms".as_ptr().cast_mut(), node(ARRAY));
                setstr(floor0, c"id".as_ptr().cast_mut(), id(l));
                setstr(
                    floor0,
                    c"name".as_ptr().cast_mut(),
                    text(l, c"name".as_ptr().cast_mut()),
                );
                let mut f: Faces = detect(plan(), id(l));
                {
                    let mut j: i32 = 0;
                    while j < f.n {
                        {
                            let r: *mut Room = f.room.offset(j as isize);
                            let tag: *mut Json = (*r).tag;
                            let row: *mut Json = push(rooms, node(OBJECT));
                            setstr(
                                row,
                                c"name".as_ptr().cast_mut(),
                                room_name(app.lib, plan(), tag),
                            );
                            let kind: *mut i8 = room_kind(app.lib, plan(), tag);
                            let mut dims: [i8; 160] = [0; 160];
                            format_room_size(
                                &raw mut dims as *mut i8,
                                room_dimensions(r),
                                units(plan()),
                            );
                            setstr(row, c"dims".as_ptr().cast_mut(), &raw mut dims as *mut i8);
                            setstr(row, c"kind".as_ptr().cast_mut(), kind);
                            setstr(
                                row,
                                c"type".as_ptr().cast_mut(),
                                text(tag, c"type".as_ptr().cast_mut()),
                            );
                            setstr(row, c"id".as_ptr().cast_mut(), id(tag));
                            setpt(row, c"at".as_ptr().cast_mut(), (*r).label);
                            let living: bool = living_room_area(&raw mut f, j, l);
                            let conditioned: bool = room_counts(app.lib, plan(), tag, true);
                            let opening: bool =
                                strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0;
                            let area: f64 = (*r).standard_area;
                            setnum(row, c"interior".as_ptr().cast_mut(), (*r).area);
                            setnum(row, c"standard".as_ptr().cast_mut(), area);
                            setnum(
                                row,
                                c"living".as_ptr().cast_mut(),
                                if (living as i32) != 0 { area } else { 0.0f64 },
                            );
                            setnum(
                                row,
                                c"conditioned".as_ptr().cast_mut(),
                                if (conditioned as i32) != 0 {
                                    area
                                } else {
                                    0.0f64
                                },
                            );
                            let group: *mut i8 = if (living as i32) != 0 {
                                c"living".as_ptr().cast_mut()
                            } else {
                                (if strcmp(kind, c"garage".as_ptr().cast_mut()) == 0
                                    || strcmp(kind, c"porch".as_ptr().cast_mut()) == 0
                                    || strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
                                {
                                    kind
                                } else {
                                    c"other".as_ptr().cast_mut()
                                })
                            };
                            let mut totals: [*mut Json; 2] = [floor0, result];
                            {
                                let mut k: i32 = 0;
                                while (k
                                    < ((size_of::<[*mut Json; 2]>() / size_of::<*mut Json>())
                                        as i32))
                                {
                                    {
                                        if conditioned {
                                            accumulate(
                                                *(&raw mut totals as *mut *mut Json)
                                                    .offset(k as isize),
                                                c"conditioned".as_ptr().cast_mut(),
                                                area,
                                            );
                                        }
                                        if !opening {
                                            accumulate(
                                                *(&raw mut totals as *mut *mut Json)
                                                    .offset(k as isize),
                                                c"interior".as_ptr().cast_mut(),
                                                (*r).area,
                                            );
                                            accumulate(
                                                *(&raw mut totals as *mut *mut Json)
                                                    .offset(k as isize),
                                                c"standard".as_ptr().cast_mut(),
                                                area,
                                            );
                                            accumulate(
                                                *(&raw mut totals as *mut *mut Json)
                                                    .offset(k as isize),
                                                group,
                                                area,
                                            );
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
    return result;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct AreaReport {
    pub layout: DialogLayout,
    pub summary: *mut Json,
    pub floors: *mut Json,
    pub choice: *mut Json,
    pub level: i32,
    pub filling: bool,
}
static mut floor_titles: [*mut i8; 8] = unsafe {
    [
        c"Floor".as_ptr().cast_mut(),
        c"Living Area".as_ptr().cast_mut(),
        c"Garage".as_ptr().cast_mut(),
        c"Porches".as_ptr().cast_mut(),
        c"Decks & Patios".as_ptr().cast_mut(),
        c"Other".as_ptr().cast_mut(),
        c"Conditioned".as_ptr().cast_mut(),
        c"Interior (all rooms)".as_ptr().cast_mut(),
    ]
};
static mut room_titles: [*mut i8; 7] = unsafe {
    [
        c"Room".as_ptr().cast_mut(),
        c"Type".as_ptr().cast_mut(),
        c"Interior Size".as_ptr().cast_mut(),
        c"Interior Area".as_ptr().cast_mut(),
        c"Standard Area".as_ptr().cast_mut(),
        c"Living".as_ptr().cast_mut(),
        c"Conditioned".as_ptr().cast_mut(),
    ]
};
unsafe extern "C" fn by_area(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Json = *(a as *mut *mut Json);
    let y: *mut Json = *(b as *mut *mut Json);
    let d: f64 = num(y, c"standard".as_ptr().cast_mut()) - num(x, c"standard".as_ptr().cast_mut());
    return if d < 0.0f64 {
        (-1i32)
    } else {
        (if d > 0.0f64 {
            1
        } else {
            _stricmp(
                text(x, c"name".as_ptr().cast_mut()),
                text(y, c"name".as_ptr().cast_mut()),
            )
        })
    };
}

unsafe fn summary_columns(h: *mut c_void) {
    let mut floor_sizes: [i32; 8] = [15, 11, 10, 10, 14, 10, 13, 17];
    let mut room_sizes: [i32; 7] = [20, 16, 16, 13, 13, 10, 12];
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let n: i32 = (if k != 0 {
                    ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)
                } else {
                    ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)
                });
                let headers: *mut *mut i8 = if k != 0 {
                    (&raw mut room_titles as *mut *mut i8)
                } else {
                    (&raw mut floor_titles as *mut *mut i8)
                };
                let mut labels: [*mut u16; 8] = [null_mut::<u16>(); 8];
                let mut words: [[u16; 64]; 8] = [[0; 64]; 8];
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            wide(
                                (&raw mut words as *mut [u16; 64]).offset(j as isize) as *mut u16,
                                ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                                *headers.offset(j as isize),
                            );
                            (*(&raw mut labels as *mut *mut u16).offset(j as isize)) =
                                (&raw mut words as *mut [u16; 64]).offset(j as isize) as *mut u16;
                        }
                        j += 1;
                    }
                }
                let grid: *mut c_void = GetDlgItem(h, 10 + k);
                fit_report_columns(
                    grid,
                    &raw mut labels as *mut *mut u16,
                    if k != 0 {
                        (&raw mut room_sizes as *mut i32)
                    } else {
                        (&raw mut floor_sizes as *mut i32)
                    },
                    n,
                );
                let mut fmt: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: 1u32,
                    fmt: 1,
                    ..zeroed()
                };
                {
                    let mut j: i32 = if k != 0 { 3 } else { 1 };
                    while j < (if k != 0 { 5 } else { n }) {
                        (SendMessageW(grid, (4096 + 96) as u32, j as u64, &raw mut fmt as i64)
                            as i32);
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn summary_row(grid: *mut c_void, out: *mut ReportText, cells: *mut *mut i8, n: i32) {
    if !out.is_null() {
        append_report_row(out, cells, n);
        return;
    }
    let mut words: [[u16; 512]; 8] = [[0; 512]; 8];
    let mut labels: [*mut u16; 8] = [null_mut::<u16>(); 8];
    {
        let mut i: i32 = 0;
        while i < n {
            {
                wide(
                    (&raw mut words as *mut [u16; 512]).offset(i as isize) as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    *cells.offset(i as isize),
                );
                (*(&raw mut labels as *mut *mut u16).offset(i as isize)) =
                    (&raw mut words as *mut [u16; 512]).offset(i as isize) as *mut u16;
            }
            i += 1;
        }
    }
    report_row(grid, &raw mut labels as *mut *mut u16, n);
}

unsafe fn floor_summary_rows(d: *mut AreaReport, grid: *mut c_void, out: *mut ReportText) {
    static mut keys: [*mut i8; 7] = unsafe {
        [
            c"living".as_ptr().cast_mut(),
            c"garage".as_ptr().cast_mut(),
            c"porch".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
            c"other".as_ptr().cast_mut(),
            c"conditioned".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        ]
    };
    if !out.is_null() {
        append_report_row(
            out,
            &raw mut floor_titles as *mut *mut i8,
            ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32),
        );
    }
    {
        let mut i: i32 = 0;
        while i <= count((*d).floors) {
            {
                let total: bool = i == count((*d).floors);
                let entry: *mut Json = if (total as i32) != 0 {
                    (*d).summary
                } else {
                    at((*d).floors, i)
                };
                let mut values: [[i8; 64]; 7] = [[0; 64]; 7];
                let mut cells: [*mut i8; 8] = {
                    let mut values = [null_mut::<i8>(); 8];
                    values[0] = if (total as i32) != 0 {
                        c"Total".as_ptr().cast_mut()
                    } else {
                        text(entry, c"name".as_ptr().cast_mut())
                    };
                    values
                };
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
                        {
                            let area: f64 =
                                num(entry, *(&raw mut keys as *mut *mut i8).offset(j as isize));
                            if area > 0.0f64 {
                                format_area(
                                    (&raw mut values as *mut [i8; 64]).offset(j as isize)
                                        as *mut i8,
                                    area,
                                    units(plan()),
                                );
                            }
                            (*(&raw mut cells as *mut *mut i8).offset((j + 1) as isize)) = if area
                                > 0.0f64
                            {
                                ((&raw mut values as *mut [i8; 64]).offset(j as isize) as *mut i8)
                            } else {
                                c"".as_ptr().cast_mut()
                            };
                        }
                        j += 1;
                    }
                }
                summary_row(
                    grid,
                    out,
                    &raw mut cells as *mut *mut i8,
                    ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32),
                );
            }
            i += 1;
        }
    }
}

unsafe fn room_summary_rows(floor0: *mut Json, grid: *mut c_void, out: *mut ReportText) {
    let rooms: *mut Json = get(floor0, c"rooms".as_ptr().cast_mut());
    if !out.is_null() && count(rooms) != 0 {
        let mut title: [*mut i8; 1] = [text(floor0, c"name".as_ptr().cast_mut())];
        let mut blank: [*mut i8; 1] = [c"".as_ptr().cast_mut()];
        append_report_row(out, &raw mut blank as *mut *mut i8, 1);
        append_report_row(out, &raw mut title as *mut *mut i8, 1);
        append_report_row(
            out,
            &raw mut room_titles as *mut *mut i8,
            ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32),
        );
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rooms) {
            {
                let r: *mut Json = at(rooms, i);
                let type_: *mut i8 = text(r, c"type".as_ptr().cast_mut());
                let name: *mut i8 =
                    if (*type_) == 0 || strcmp(type_, c"unspecified".as_ptr().cast_mut()) == 0 {
                        c"Unspecified".as_ptr().cast_mut()
                    } else {
                        type_name(app.lib, plan(), type_)
                    };
                let mut interior: [i8; 64] = [0; 64];
                let mut standard: [i8; 64] = [0; 64];
                format_area(
                    &raw mut interior as *mut i8,
                    num(r, c"interior".as_ptr().cast_mut()),
                    units(plan()),
                );
                format_area(
                    &raw mut standard as *mut i8,
                    num(r, c"standard".as_ptr().cast_mut()),
                    units(plan()),
                );
                let mut cells: [*mut i8; 7] = [
                    text(r, c"name".as_ptr().cast_mut()),
                    name,
                    text(r, c"dims".as_ptr().cast_mut()),
                    &raw mut interior as *mut i8,
                    if out.is_null()
                        && (is(
                            r,
                            c"kind".as_ptr().cast_mut(),
                            c"open-below".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        c"".as_ptr().cast_mut()
                    } else {
                        (&raw mut standard as *mut i8)
                    },
                    if num(r, c"living".as_ptr().cast_mut()) > 0.0f64 {
                        c"Yes".as_ptr().cast_mut()
                    } else {
                        (if !out.is_null() {
                            c"No".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    },
                    if num(r, c"conditioned".as_ptr().cast_mut()) > 0.0f64 {
                        c"Yes".as_ptr().cast_mut()
                    } else {
                        (if !out.is_null() {
                            c"No".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        })
                    },
                ];
                summary_row(
                    grid,
                    out,
                    &raw mut cells as *mut *mut i8,
                    ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32),
                );
                if !out.is_null() && ((*out).failed as i32) != 0 {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
}

unsafe fn show_floor_areas(h: *mut c_void, d: *mut AreaReport, i: i32) {
    if (*d).filling {
        return;
    }
    (*d).filling = true;
    (*d).level = i;
    let grid: *mut c_void = GetDlgItem(h, 11);
    SendMessageW(grid, 11u32, 0u64, 0i64);
    (SendMessageW(grid, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let floor0: *mut Json = at((*d).floors, i);
    let n: i32 = count(get(floor0, c"rooms".as_ptr().cast_mut()));
    if !floor0.is_null() {
        let mut name: [u16; 512] = [0; 512];
        let mut title: [u16; 640] = [0; 640];
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
            text(floor0, c"name".as_ptr().cast_mut()),
        );
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 640]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls   (%d room%ls)"),
            &raw mut name as *mut u16,
            n,
            if n == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
        SetDlgItemTextW(h, 15, &raw mut title as *mut u16);
        room_summary_rows(floor0, grid, null_mut::<ReportText>());
    } else {
        SetDlgItemTextW(h, 15, wide_ptr!("Select a floor to see individual rooms."));
    }
    if n != 0 {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(grid, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
    }
    EnableWindow(GetDlgItem(h, 1), (n > 0) as i32);
    SendMessageW(grid, 11u32, 1u64, 0i64);
    InvalidateRect(grid, null_mut::<tagRECT>(), 1);
    (*d).filling = false;
}

unsafe extern "C" fn area_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut AreaReport = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut AreaReport);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 8] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 11,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 15,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 16,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X | MOVE_Y,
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
        d = lp as *mut AreaReport;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 8]>() / size_of::<DialogAnchor>()) as i32),
        );
        (*d).filling = true;
        {
            let mut j: i32 = 10;
            while j <= 11 {
                (SendMessageW(
                    GetDlgItem(h, j),
                    (4096 + 54) as u32,
                    0u64,
                    (((32 | 65536) | 16384) | 1) as i64,
                ) as u32);
                j += 1;
            }
        }
        summary_columns(h);
        let list: *mut c_void = GetDlgItem(h, 10);
        floor_summary_rows(d, list, null_mut::<ReportText>());
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                app.level as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            app.level as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        (*d).filling = false;
        show_floor_areas(h, d, app.level);
        SetFocus(list);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            summary_columns(h);
        }
        return 1i64;
    }
    let rooms: *mut c_void = GetDlgItem(h, 11);
    if msg == 78u32 && !(*d).filling {
        let header: *mut tagNMHDR = lp as *mut tagNMHDR;
        if wp == 10u64 && (*header).code == (-101i32 as u32) {
            let e: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            if ((*e).uNewState & 2u32) != 0 && ((*e).uOldState & 2u32) == 0 {
                show_floor_areas(h, d, (*e).iItem);
            }
        } else if wp == 11u64 && (*header).code == (-101i32 as u32) {
            EnableWindow(
                GetDlgItem(h, 1),
                ((SendMessageW(rooms, (4096 + 50) as u32, 0u64, 0i64) as u32) > 0u32) as i32,
            );
        } else if wp == 11u64
            && ((*header).code == (-4i32 as u32)
                || ((*header).code == (-3i32 as u32)
                    && (*(lp as *mut tagNMITEMACTIVATE)).iItem >= 0))
        {
            SendMessageW(h, 273u32, 1u64, 0i64);
        }
    }
    if msg == 273u32 {
        'cases2: {
            match ((wp & 65535u64) as u16) as i32 {
                12 => {
                    let mut out: ReportText = zeroed::<ReportText>();
                    floor_summary_rows(d, null_mut::<c_void>(), &raw mut out);
                    {
                        let mut i: i32 = 0;
                        while i < count((*d).floors) {
                            room_summary_rows(
                                at((*d).floors, i),
                                null_mut::<c_void>(),
                                &raw mut out,
                            );
                            i += 1;
                        }
                    }
                    let ok: bool = !out.data.is_null() && (copy_text(h, out.data) as i32) != 0;
                    free(out.data as *mut c_void);
                    SetDlgItemTextW(
                        h,
                        16,
                        if (ok as i32) != 0 {
                            wide_ptr!("Copied the area summary for all floors.")
                        } else {
                            wide_ptr!("Could not copy the area summary.")
                        },
                    );
                    return 1i64;
                }
                1 => {
                    (*d).choice = at(
                        get(at((*d).floors, (*d).level), c"rooms".as_ptr().cast_mut()),
                        (SendMessageW(
                            rooms,
                            (4096 + 12) as u32,
                            -1i32 as u64,
                            (((((((2u64 & 65535u64) as u16) as u32)
                                | ((((0u64 & 65535u64) as u16) as u32) << 16))
                                as i32) as u32) as i64),
                        ) as i32),
                    );
                    if !(*d).choice.is_null() {
                        EndDialog(h, 1i64);
                    }
                    return 1i64;
                }
                2 => {
                    EndDialog(h, 2i64);
                    return 1i64;
                }
                _ => {}
            }
        }
    }
    return 0i64;
}

#[no_mangle]
pub unsafe extern "C" fn show_area_summary() {
    let summary: *mut Json = room_summary();
    let floors: *mut Json = get(summary, c"floors".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(floors) {
            {
                let rooms: *mut Json = get(at(floors, i), c"rooms".as_ptr().cast_mut());
                if count(rooms) > 1 {
                    qsort(
                        (*rooms).child as *mut c_void,
                        count(rooms) as usize,
                        size_of::<*mut Json>(),
                        by_area as *mut c_void,
                    );
                }
            }
            i += 1;
        }
    }
    let mut d: AreaReport = AreaReport {
        summary: summary,
        floors: floors,
        ..zeroed()
    };
    if native_dialog(
        app.instance,
        (235u16 as u64) as *mut u16,
        app.main,
        area_dialog as *mut c_void,
        &raw mut d as i64,
    ) == 1i64
        && !d.choice.is_null()
    {
        let q: V = pt(d.choice, c"at".as_ptr().cast_mut());
        show_view(PLAN_VIEW);
        if d.level != app.level {
            change_floor(d.level);
        }
        let index: i32 = if app.level == d.level {
            room_at(&raw mut app.faces, q)
        } else {
            (-1i32)
        };
        if index >= 0 {
            set_tool(SELECT_TOOL);
            remember_zoom();
            let b: Bounds = room_bounds(app.faces.room.offset(index as isize));
            app.center = mul(add(b.lo, b.hi), 0.5f64);
            app.zoom = clamp(
                0.8f64
                    * fmin(
                        (app.width as f64) / fmax(1.0f64, b.hi.x - b.lo.x),
                        (app.height as f64) / fmax(1.0f64, b.hi.y - b.lo.y),
                    ),
                0.002f64,
                80.0f64,
            );
            select_one(room_at_point(q));
            redraw();
            update_ui();
        }
    }
    drop(summary);
}

unsafe fn has_ceiling(tag: *mut Json) -> bool {
    let kind: *mut i8 = room_kind(app.lib, plan(), tag);
    return !is(
        get(tag, c"ceiling".as_ptr().cast_mut()),
        c"type".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    ) && !(strcmp(kind, c"attic".as_ptr().cast_mut()) == 0)
        && !(strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0);
}

unsafe fn ceiling_limit(room: *mut Room, level: *mut Json) -> f64 {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut k: i32 = 1;
        'cycle1: while k < count(levels) {
            {
                if at(levels, k - 1) != level {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let above: *mut Json = at(levels, k);
                let top: f64 = num(above, c"elevation".as_ptr().cast_mut())
                    - num(level, c"elevation".as_ptr().cast_mut())
                    - num(above, c"floorThickness".as_ptr().cast_mut());
                let mut limit: f64 = f64::INFINITY;
                let mut upper: Faces = detect(plan(), id(above));
                {
                    let mut i: i32 = 0;
                    while i < upper.n {
                        {
                            let r: *mut Room = upper.room.offset(i as isize);
                            if !(strcmp(
                                room_kind(app.lib, plan(), (*r).tag),
                                c"open-below".as_ptr().cast_mut(),
                            ) == 0)
                                && (overlaps_room(room, (*r).p, (*r).n) as i32) != 0
                            {
                                limit =
                                    fmin(limit, top + fmin(0.0f64, room_floor_offset((*r).tag)));
                            }
                        }
                        i += 1;
                    }
                }
                free_faces(&raw mut upper);
                return limit;
            }
            k += 1;
        }
    }
    return f64::INFINITY;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Plate {
    pub wall: *mut Json,
    pub a: f64,
    pub b: f64,
}
unsafe fn round_height(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

// Pivot about the high end until the whole stretch alongside this room clears the ceiling.

unsafe fn raise_rake(plate: *mut Plate, lo: f64, hi: f64, target: f64) {
    let a: f64 = (*plate).a;
    let b: f64 = (*plate).b;
    let L: f64 = length(vec((*plate).wall));
    if L < 0.001f64 {
        return;
    }
    let s: f64 = clamp((if b > a { lo } else { hi }) / L, 0.0f64, 1.0f64);
    if a + (b - a) * s >= target - 0.001f64 {
        return;
    }
    if target >= fmax(a, b) - 0.001f64 {
        (*plate).a = {
            let value = round_height(target);
            (*plate).b = value;
            value
        };
    } else if b > a {
        (*plate).a = round_height((target - b * s) / (1.0f64 - s));
    } else {
        (*plate).b = round_height((target - a * (1.0f64 - s)) / s);
    }
}

unsafe fn adjust_ceiling_walls(
    faces: *mut Faces,
    index: i32,
    level: *mut Json,
    height: f64,
) -> bool {
    let room: *mut Room = (*faces).room.offset(index as isize);
    let fallback: f64 = number(level, c"height".as_ptr().cast_mut(), 96.0f64);
    let prior: *mut f64 = (resize(
        null_mut::<c_void>(),
        (size_of::<f64>() * ((*faces).n as usize)),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < (*faces).n {
            (*prior.offset(i as isize)) =
                if i == index || !has_ceiling((*(*faces).room.offset(i as isize)).tag) {
                    0.0f64
                } else {
                    ceiling_base(faces, i, fallback)
                };
            i += 1;
        }
    }
    let plates: *mut Plate = (resize(
        null_mut::<c_void>(),
        (size_of::<Plate>() * ((*room).n as usize)),
    ) as *mut Plate);
    let mut n: i32 = 0;
    let mut ok: bool = true;
    let ops: *mut Json = get(plan(), c"openings".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle2: while (i < (*room).n && (ok as i32) != 0) {
            {
                let w: *mut Json = (*(*faces)
                    .edge
                    .offset(((*(*room).edges.offset(i as isize)) / 2) as isize))
                .wall;
                if (is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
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
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut k: i32 = 0;
                while (k < n && (*plates.offset(k as isize)).wall != w) {
                    k += 1;
                }
                if k != n {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let a: f64 = num(w, c"height".as_ptr().cast_mut());
                let b: f64 = number(w, c"heightB".as_ptr().cast_mut(), a);
                let plate: *mut Plate = plates.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                (*plate) = Plate {
                    wall: w,
                    a: a,
                    b: b,
                };
                let mut h: f64 = height;
                let mut lo: f64 = f64::INFINITY;
                let mut hi: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < (*faces).edges {
                        {
                            let e: Stretch = *(*faces).edge.offset(j as isize);
                            if e.wall != w {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if e.left == index || e.right == index {
                                let x: f64 = dist(pt(w, c"a".as_ptr().cast_mut()), e.a);
                                let y: f64 = dist(pt(w, c"a".as_ptr().cast_mut()), e.b);
                                lo = fmin(lo, fmin(x, y));
                                hi = fmax(hi, fmax(x, y));
                            }
                            if e.left >= 0 {
                                h = fmax(h, *prior.offset(e.left as isize));
                            }
                            if e.right >= 0 {
                                h = fmax(h, *prior.offset(e.right as isize));
                            }
                        }
                        j += 1;
                    }
                }
                if fabs(a - b) > 0.001f64 {
                    raise_rake(plate, lo, hi, height);
                } else {
                    (*plate).a = {
                        let value = round_height(h);
                        (*plate).b = value;
                        value
                    };
                }
                if fabs((*plate).a - a) < 0.0001f64 && fabs((*plate).b - b) < 0.0001f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if item_locked(w) {
                    ok = false;
                }
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < count(ops) {
                        {
                            let o: *mut Json = at(ops, j);
                            if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            let x: f64 = (num(o, c"offset".as_ptr().cast_mut())
                                + (((if (*plate).a < (*plate).b { (-1i32) } else { 1 }) as f64)
                                    * num(o, c"width".as_ptr().cast_mut()))
                                    / 2.0f64);
                            let top: f64 = (*plate).a
                                + ((*plate).b - (*plate).a)
                                    * clamp(x / fmax(0.001f64, length(vec(w))), 0.0f64, 1.0f64);
                            if num(o, c"sill".as_ptr().cast_mut())
                                + num(o, c"height".as_ptr().cast_mut())
                                > top + 0.01f64
                            {
                                ok = false;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if ok {
        {
            let mut i: i32 = 0;
            'cycle6: while i < n {
                {
                    let t: Plate = *plates.offset(i as isize);
                    if item_locked(t.wall) {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    setnum(t.wall, c"height".as_ptr().cast_mut(), t.a);
                    if t.a != t.b {
                        setnum(t.wall, c"heightB".as_ptr().cast_mut(), t.b);
                    } else {
                        unset(t.wall, c"heightB".as_ptr().cast_mut());
                    }
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            'cycle7: while i < (*faces).n {
                {
                    if ((*prior.offset(i as isize)) <= 0.0f64
                        || !get(
                            get(
                                (*(*faces).room.offset(i as isize)).tag,
                                c"ceiling".as_ptr().cast_mut(),
                            ),
                            c"height".as_ptr().cast_mut(),
                        )
                        .is_null())
                    {
                        {
                            i += 1;
                            continue 'cycle7;
                        }
                    }
                    if fabs(ceiling_base(faces, i, fallback) - (*prior.offset(i as isize)))
                        > 0.001f64
                    {
                        let other: *mut Json =
                            ensure_tag((*faces).room.offset(i as isize), id(level));
                        let spec: *mut Json = ensure(other, c"ceiling".as_ptr().cast_mut(), OBJECT);
                        if get(spec, c"type".as_ptr().cast_mut()).is_null() {
                            setstr(
                                spec,
                                c"type".as_ptr().cast_mut(),
                                c"flat".as_ptr().cast_mut(),
                            );
                        }
                        setnum(
                            spec,
                            c"height".as_ptr().cast_mut(),
                            *prior.offset(i as isize),
                        );
                    }
                }
                i += 1;
            }
        }
    }
    free(plates as *mut c_void);
    free(prior as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn set_room_ceiling(
    faces: *mut Faces,
    index: i32,
    type_: *mut i8,
    mut height: f64,
) -> bool {
    if (index < 0
        || index >= (*faces).n
        || !(fpclassify(2, 1, -1i32, -2i32, 0, height as f64) <= 0)
        || height < 0.0f64
        || height > 600.0f64
        || (height > 0.0f64 && height < 24.0f64))
    {
        return false;
    }
    let room: *mut Room = (*faces).room.offset(index as isize);
    if (*room).n == 0 || (*room).edges.is_null() {
        return false;
    }
    let level: *mut Json = find_id(
        get(plan(), c"levels".as_ptr().cast_mut()),
        text(
            (*(*faces)
                .edge
                .offset(((*(*room).edges.offset(0isize)) / 2) as isize))
            .wall,
            c"levelId".as_ptr().cast_mut(),
        ),
    );
    let mut c: *mut Json = get((*room).tag, c"ceiling".as_ptr().cast_mut());
    let kind: *mut i8 = room_kind(app.lib, plan(), (*room).tag);
    if height != 0.0
        && !(strcmp(
            if (*type_ as i32) != 0 {
                type_
            } else {
                text(c, c"type".as_ptr().cast_mut())
            },
            c"none".as_ptr().cast_mut(),
        ) == 0)
        && !(strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0)
        && !(strcmp(kind, c"attic".as_ptr().cast_mut()) == 0)
    {
        let cap: f64 = ceiling_limit(room, level);
        if cap < 24.0f64 {
            return false;
        }
        if height > cap {
            height = cap;
            if !app.main.is_null() && !visiting_specs() {
                notice(wide_ptr!(
                    "The ceiling stops at the underside of the floor above."
                ));
            }
        }
        if (option(c, c"adjustWalls".as_ptr().cast_mut(), true) as i32) != 0
            && !adjust_ceiling_walls(faces, index, level, height)
        {
            return false;
        }
    }
    c = ensure(
        ensure_tag(room, id(level)),
        c"ceiling".as_ptr().cast_mut(),
        OBJECT,
    );
    if (*type_) != 0 {
        setstr(c, c"type".as_ptr().cast_mut(), type_);
    }
    if height != 0.0 {
        setnum(c, c"height".as_ptr().cast_mut(), height);
    }
    return true;
}

static mut ceiling_types: [*mut i8; 6] = unsafe {
    [
        c"flat".as_ptr().cast_mut(),
        c"vaulted".as_ptr().cast_mut(),
        c"cathedral".as_ptr().cast_mut(),
        c"tray".as_ptr().cast_mut(),
        c"coffered".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    ]
};
unsafe fn ceiling_editable(tag: *mut Json) -> bool {
    return !layer_locked(object_layer(plan(), tag, c"rooms".as_ptr().cast_mut()))
        && !item_locked(tag);
}

unsafe fn ceiling_kind(tag: *mut Json) -> i32 {
    let spec: *mut Json = get(tag, c"ceiling".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                spec,
                c"type".as_ptr().cast_mut(),
                *(&raw mut ceiling_types as *mut *mut i8).offset(i as isize),
            ) {
                return FLAT_CEILING + i;
            }
            i += 1;
        }
    }
    return FLAT_CEILING;
}

// Return zero for an empty selection and -1 when the rooms have different ceilings.

#[no_mangle]
pub unsafe extern "C" fn selected_ceiling() -> i32 {
    let mut value: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let tag: *mut Json = selected_at(i);
                if get(tag, c"at".as_ptr().cast_mut()).is_null()
                    || room_index(tag) < 0
                    || !ceiling_editable(tag)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let kind: i32 = ceiling_kind(tag);
                if value != 0 && value != kind {
                    return -1i32;
                }
                value = kind;
            }
            i += 1;
        }
    }
    return value;
}

#[no_mangle]
pub unsafe extern "C" fn can_delete_ceilings() -> bool {
    let planes: *mut Json = get(plan(), c"ceilingPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            if !item_locked(at(planes, i)) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn ceiling_corners(plane: *mut Json, q: *mut V) {
    (*q.offset(0isize)) = pt(plane, c"a".as_ptr().cast_mut());
    (*q.offset(1isize)) = pt(plane, c"b".as_ptr().cast_mut());
    let depth: V = mul(
        unit(pt(plane, c"up".as_ptr().cast_mut())),
        num(plane, c"depth".as_ptr().cast_mut()),
    );
    (*q.offset(2isize)) = add(*q.offset(1isize), depth);
    (*q.offset(3isize)) = add(*q.offset(0isize), depth);
}

unsafe fn rooms_under_plane(plane: *mut Json, apply: bool) -> i32 {
    let mut q: [V; 4] = [zeroed::<V>(); 4];
    ceiling_corners(plane, &raw mut q as *mut V);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < app.faces.n {
            {
                let r: *mut Room = app.faces.room.offset(i as isize);
                if !inside((*r).label, &raw mut q as *mut V, 4)
                    || !has_ceiling((*r).tag)
                    || (is(
                        get((*r).tag, c"ceiling".as_ptr().cast_mut()),
                        c"type".as_ptr().cast_mut(),
                        c"cathedral".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !ceiling_editable((*r).tag)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if apply {
                    let c: *mut Json = ensure(
                        ensure_tag(r, level_id()),
                        c"ceiling".as_ptr().cast_mut(),
                        OBJECT,
                    );
                    setstr(
                        c,
                        c"type".as_ptr().cast_mut(),
                        c"cathedral".as_ptr().cast_mut(),
                    );
                    unset(c, c"followRoof".as_ptr().cast_mut());
                }
                n += 1;
            }
            i += 1;
        }
    }
    return n;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct CeilingEdit {
    pub plane: *mut Json,
    pub inside: f64,
    pub angle: [i8; 64],
    pub ridge: [i8; 64],
    pub rooms: [i8; 96],
}
unsafe extern "C" fn ceiling_edit_values(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut CeilingEdit = context as *mut CeilingEdit;
    let o: *mut Json = copy((*d).plane);
    merge_fields(o, changes);
    if flag(changes, c"reverse".as_ptr().cast_mut()) {
        setpt(
            o,
            c"up".as_ptr().cast_mut(),
            mul(pt(o, c"up".as_ptr().cast_mut()), -1i32 as f64),
        );
    }
    let height: f64 = number(changes, c"_inside".as_ptr().cast_mut(), (*d).inside);
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    snprintf(
        &raw mut (*d).angle as *mut i8,
        size_of::<[i8; 64]>(),
        c"%.1f degrees".as_ptr().cast_mut(),
        (atan(pitch / 12.0f64) * 180.0f64) / 3.141592653589793f64,
    );
    plan_length(
        &raw mut (*d).ridge as *mut i8,
        height + (pitch * num(o, c"depth".as_ptr().cast_mut())) / 12.0f64,
        plan(),
    );
    let n: i32 = rooms_under_plane(o, false);
    snprintf(
        &raw mut (*d).rooms as *mut i8,
        size_of::<[i8; 96]>(),
        c"%d room%s with a flat ceiling".as_ptr().cast_mut(),
        n,
        if n == 1 {
            c"".as_ptr().cast_mut()
        } else {
            c"s".as_ptr().cast_mut()
        },
    );
    drop(o);
    refresh_inspector_field(h, c"_angle".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_ridge".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_flat".as_ptr().cast_mut());
    enable_inspector_field(h, c"_switch".as_ptr().cast_mut(), n > 0);
}

unsafe fn plane_settings(plane: *mut Json) -> bool {
    let elev: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut());
    let h: f64 = elev + num(plane, c"height".as_ptr().cast_mut());
    let mut baseline: [i8; 64] = [0; 64];
    let mut edit: CeilingEdit = CeilingEdit {
        plane: plane,
        inside: h,
        ..zeroed()
    };
    plan_length(&raw mut baseline as *mut i8, length(vec(plane)), plan());
    let mut f: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Plane"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: 6.0f64,
            min: 0.0f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.angle as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"_inside".as_ptr().cast_mut(),
            label: wide_ptr!("Height inside wall"),
            type_: DISTANCE,
            initial: h,
            min: elev + 12.0f64,
            max: elev + 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"_ridge".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge height"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.ridge as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Horizontal depth"),
            type_: POSITIVE,
            initial: 120.0f64,
            min: 6.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"_baseline".as_ptr().cast_mut(),
            label: wide_ptr!("Baseline length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut baseline as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"reverse".as_ptr().cast_mut(),
            label: wide_ptr!("Reverse direction"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"_flat".as_ptr().cast_mut(),
            label: wide_ptr!("Rooms below"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut edit.rooms as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Plane"),
            path: c"_switch".as_ptr().cast_mut(),
            label: wide_ptr!("Turn off flat ceilings below"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Ceiling Plane Specification"),
        target: plane,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32),
        context: &raw mut edit as *mut c_void,
        on_edit: ceiling_edit_values as *mut c_void,
        ..zeroed()
    };
    if !inspect_settings(&raw mut ui) {
        return false;
    }
    if flag(plane, c"reverse".as_ptr().cast_mut()) {
        setpt(
            plane,
            c"up".as_ptr().cast_mut(),
            mul(pt(plane, c"up".as_ptr().cast_mut()), -1i32 as f64),
        );
    }
    unset(plane, c"reverse".as_ptr().cast_mut());
    if !get(plane, c"_inside".as_ptr().cast_mut()).is_null() {
        setnum(
            plane,
            c"height".as_ptr().cast_mut(),
            num(plane, c"_inside".as_ptr().cast_mut()) - elev,
        );
    }
    unset(plane, c"_inside".as_ptr().cast_mut());
    if flag(plane, c"_switch".as_ptr().cast_mut()) {
        rooms_under_plane(plane, true);
    }
    unset(plane, c"_switch".as_ptr().cast_mut());
    return true;
}

unsafe fn room_wall_material(room: *mut Room, index: i32) -> *mut i8 {
    let mut common: *mut i8 = null_mut::<i8>();
    {
        let mut j: i32 = 0;
        'cycle1: while !(*room).edges.is_null() && j < (*room).n {
            {
                let edge: Stretch = *app
                    .faces
                    .edge
                    .offset(((*(*room).edges.offset(j as isize)) / 2) as isize);
                if is(
                    edge.wall,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let paint: *mut i8 = room_paint(&raw mut app.faces, edge, edge.right == index);
                if !common.is_null() && !(strcmp(common, paint) == 0) {
                    return c"_mixed".as_ptr().cast_mut();
                }
                common = paint;
            }
            j += 1;
        }
    }
    return if !common.is_null() {
        common
    } else {
        c"".as_ptr().cast_mut()
    };
}

unsafe fn room_finishes(room: *mut Room, index: i32, defaults: *mut Json) -> *mut Json {
    let mats: *mut Json = material_list();
    setstr(
        list_row(
            mats,
            c"Use default material".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    setstr(
        list_row(
            mats,
            c"Multiple materials (no change)".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        ),
        c"id".as_ptr().cast_mut(),
        c"_mixed".as_ptr().cast_mut(),
    );
    let wall: *mut i8 = room_wall_material(room, index);
    setstr(defaults, c"_wallMaterial".as_ptr().cast_mut(), wall);
    setstr(
        defaults,
        c"_floorMaterial".as_ptr().cast_mut(),
        surface_override(plan(), (*room).tag, c"floor".as_ptr().cast_mut()),
    );
    setstr(
        defaults,
        c"_ceilingMaterial".as_ptr().cast_mut(),
        surface_override(plan(), (*room).tag, c"ceiling".as_ptr().cast_mut()),
    );
    return mats;
}

unsafe fn room_paint_changes(edits: *mut Json, room: *mut Room, index: i32) -> bool {
    let p: *mut Json = plan();
    let mats: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let tag: *mut Json = (*room).tag;
    let mut keys: [*mut i8; 3] = [
        c"_floorMaterial".as_ptr().cast_mut(),
        c"_ceilingMaterial".as_ptr().cast_mut(),
        c"_wallMaterial".as_ptr().cast_mut(),
    ];
    let mut slots: [*mut i8; 2] = [c"floor".as_ptr().cast_mut(), c"ceiling".as_ptr().cast_mut()];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                if get(edits, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut choice: *mut i8 =
                    text(edits, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                if !(strcmp(choice, c"_mixed".as_ptr().cast_mut()) == 0) {
                    if (*choice as i32) != 0 && !catalog_install(p, catalog_material(p, choice)) {
                        return false;
                    }
                    if i == 2 {
                        {
                            let mut j: i32 = 0;
                            'cycle2: while !(*room).edges.is_null() && j < (*room).n {
                                {
                                    let edge: Stretch = *app
                                        .faces
                                        .edge
                                        .offset(((*(*room).edges.offset(j as isize)) / 2) as isize);
                                    let w: *mut Json = edge.wall;
                                    if (is(
                                        w,
                                        c"kind".as_ptr().cast_mut(),
                                        c"divider".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                        || (item_locked(w) as i32) != 0
                                    {
                                        {
                                            j += 1;
                                            continue 'cycle2;
                                        }
                                    }
                                    let mut slot: [i8; 128] = [0; 128];
                                    let mut key: [i8; 768] = [0; 768];
                                    if !face_slot(
                                        &raw mut app.faces,
                                        w,
                                        edge.left == index,
                                        index,
                                        &raw mut slot as *mut i8,
                                    ) {
                                        return false;
                                    }
                                    if (snprintf(
                                        &raw mut key as *mut i8,
                                        size_of::<[i8; 768]>(),
                                        c"%s:%s".as_ptr().cast_mut(),
                                        id(w),
                                        &raw mut slot as *mut i8,
                                    ) >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32))
                                    {
                                        return false;
                                    }
                                    if (*choice) != 0 {
                                        setstr(mats, &raw mut key as *mut i8, choice);
                                    } else {
                                        unset(mats, &raw mut key as *mut i8);
                                    }
                                }
                                j += 1;
                            }
                        }
                    } else {
                        let slot: *mut i8 = *(&raw mut slots as *mut *mut i8).offset(i as isize);
                        let mut key: [i8; 768] = [0; 768];
                        if (snprintf(
                            &raw mut key as *mut i8,
                            size_of::<[i8; 768]>(),
                            c"%s:%s".as_ptr().cast_mut(),
                            id(tag),
                            slot,
                        ) >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32))
                        {
                            return false;
                        }
                        if (*choice) == 0 {
                            let type_: *mut i8 = text(tag, c"type".as_ptr().cast_mut());
                            let base: *mut Json = profile(app.lib, p, type_);
                            let override_: *mut Json =
                                get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), type_);
                            choice = text(
                                if !get(override_, slot).is_null() {
                                    override_
                                } else {
                                    base
                                },
                                slot,
                            );
                            let applied: *mut Json =
                                ensure(tag, c"typeApplied".as_ptr().cast_mut(), OBJECT);
                            setstr(
                                applied,
                                c"type".as_ptr().cast_mut(),
                                if (*type_ as i32) != 0 {
                                    type_
                                } else {
                                    c"unspecified".as_ptr().cast_mut()
                                },
                            );
                            if (*choice) != 0 {
                                setstr(applied, slot, choice);
                            } else {
                                unset(applied, slot);
                            }
                        }
                        if (*choice) != 0 {
                            setstr(mats, &raw mut key as *mut i8, choice);
                        } else {
                            unset(mats, &raw mut key as *mut i8);
                        }
                    }
                }
                unset(edits, *(&raw mut keys as *mut *mut i8).offset(i as isize));
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn room_dimensions_edit(
    temp: *mut Json,
    tag: *mut Json,
    room: *mut Room,
    height: f64,
) -> bool {
    let base: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut());
    if !get(temp, c"_floorElevation".as_ptr().cast_mut()).is_null() {
        setnum(
            ensure(temp, c"structure".as_ptr().cast_mut(), OBJECT),
            c"floorOffset".as_ptr().cast_mut(),
            round((num(temp, c"_floorElevation".as_ptr().cast_mut()) - base) * 1000.0f64)
                / 1000.0f64,
        );
        unset(temp, c"_floorElevation".as_ptr().cast_mut());
    }
    let st: *mut Json = get(temp, c"structure".as_ptr().cast_mut());
    if flag(temp, c"_resetFinish".as_ptr().cast_mut()) {
        unset(st, c"floorFinish".as_ptr().cast_mut());
    }
    let off: f64 = room_floor_offset(temp);
    let floor_finish: f64 = number(st, c"floorFinish".as_ptr().cast_mut(), 0.75f64);
    let mut c: *mut Json = get(temp, c"ceiling".as_ptr().cast_mut());
    if flag(temp, c"_resetCeilingFinish".as_ptr().cast_mut()) {
        unset(c, c"finish".as_ptr().cast_mut());
    } else if !get(temp, c"_resetCeilingFinish".as_ptr().cast_mut()).is_null()
        && get(c, c"finish".as_ptr().cast_mut()).is_null()
    {
        c = ensure(temp, c"ceiling".as_ptr().cast_mut(), OBJECT);
        setnum(c, c"finish".as_ptr().cast_mut(), 0.5f64);
    }
    let mut h: f64 = number(c, c"height".as_ptr().cast_mut(), height);
    let finish: f64 = number(c, c"finish".as_ptr().cast_mut(), 0.5f64);
    if !get(temp, c"_ceilingElevation".as_ptr().cast_mut()).is_null() {
        h = num(temp, c"_ceilingElevation".as_ptr().cast_mut()) - base;
    }
    if !get(temp, c"_rough".as_ptr().cast_mut()).is_null() {
        h = (num(temp, c"_rough".as_ptr().cast_mut()) + off) - floor_finish;
    }
    if !get(temp, c"_finished".as_ptr().cast_mut()).is_null() {
        h = num(temp, c"_finished".as_ptr().cast_mut()) + off + finish;
    }
    if !get(temp, c"_flat".as_ptr().cast_mut()).is_null() {
        c = ensure(temp, c"ceiling".as_ptr().cast_mut(), OBJECT);
        setstr(
            c,
            c"type".as_ptr().cast_mut(),
            if (flag(temp, c"_flat".as_ptr().cast_mut()) as i32) != 0 {
                c"flat".as_ptr().cast_mut()
            } else {
                c"cathedral".as_ptr().cast_mut()
            },
        );
        if !flag(temp, c"_flat".as_ptr().cast_mut()) {
            setbool(c, c"followRoof".as_ptr().cast_mut(), true);
        }
    }
    if !get(temp, c"_ceilingElevation".as_ptr().cast_mut()).is_null()
        || !get(temp, c"_rough".as_ptr().cast_mut()).is_null()
        || !get(temp, c"_finished".as_ptr().cast_mut()).is_null()
        || (!get(temp, c"followHeight".as_ptr().cast_mut()).is_null()
            && !flag(temp, c"followHeight".as_ptr().cast_mut()))
    {
        if h < 24.0f64 || h > 600.0f64 {
            return false;
        }
        setnum(
            ensure(temp, c"ceiling".as_ptr().cast_mut(), OBJECT),
            c"height".as_ptr().cast_mut(),
            h,
        );
    }
    let mut fields: [*mut i8; 4] = [
        c"_rough".as_ptr().cast_mut(),
        c"_finished".as_ptr().cast_mut(),
        c"_ceilingElevation".as_ptr().cast_mut(),
        c"_flat".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            unset(temp, *(&raw mut fields as *mut *mut i8).offset(i as isize));
            i += 1;
        }
    }
    let spec: *mut Json = get(temp, c"labelSpec".as_ptr().cast_mut());
    let old: *mut Json = get(tag, c"labelSpec".as_ptr().cast_mut());
    if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32)
        != (flag(old, c"absolute".as_ptr().cast_mut()) as i32)
    {
        let mut pos: V = xy(spec);
        if num(spec, c"x".as_ptr().cast_mut()) == num(old, c"x".as_ptr().cast_mut()) {
            pos.x += if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32) != 0 {
                (*room).label.x
            } else {
                (-(*room).label.x)
            };
        }
        if num(spec, c"y".as_ptr().cast_mut()) == num(old, c"y".as_ptr().cast_mut()) {
            pos.y += if (flag(spec, c"absolute".as_ptr().cast_mut()) as i32) != 0 {
                (*room).label.y
            } else {
                (-(*room).label.y)
            };
        }
        setxy(spec, pos);
    }
    return true;
}

unsafe fn room_finish_edit(temp: *mut Json, tag: *mut Json) -> bool {
    let old: *mut i8 = if (*text(tag, c"type".as_ptr().cast_mut()) as i32) != 0 {
        text(tag, c"type".as_ptr().cast_mut())
    } else {
        c"unspecified".as_ptr().cast_mut()
    };
    if !is(temp, c"type".as_ptr().cast_mut(), old)
        || (is(
            temp,
            c"_roomMoldings".as_ptr().cast_mut(),
            c"default".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        reset_type_moldings(temp);
    }
    if is(
        temp,
        c"_roomMoldings".as_ptr().cast_mut(),
        c"edit".as_ptr().cast_mut(),
    ) {
        let items: *mut Json = room_moldings(app.lib, plan(), temp);
        if !edit_molding_list(items, false) {
            drop(items);
            return false;
        }
        put(temp, c"moldingList".as_ptr().cast_mut(), items);
        unset(temp, c"moldings".as_ptr().cast_mut());
    }
    if is(
        temp,
        c"_roomCovers".as_ptr().cast_mut(),
        c"edit".as_ptr().cast_mut(),
    ) {
        let mut items: *mut Json = get(temp, c"wallCoverings".as_ptr().cast_mut());
        if items.is_null() || (*items).kind != ARRAY {
            items = put(temp, c"wallCoverings".as_ptr().cast_mut(), node(ARRAY));
        }
        if !edit_molding_list(items, true) {
            return false;
        }
    } else if is(
        temp,
        c"_roomCovers".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    ) {
        unset(temp, c"wallCoverings".as_ptr().cast_mut());
    }
    return true;
}

unsafe fn apply_room_label(t: *mut Json, temp: *mut Json) {
    let options: *mut Json = get(temp, c"labelOptions".as_ptr().cast_mut());
    let spec: *mut Json = get(temp, c"labelSpec".as_ptr().cast_mut());
    let old: *mut Json = get(t, c"labelSpec".as_ptr().cast_mut());
    if flag(temp, c"_labelPosition".as_ptr().cast_mut()) {
        let mut keys: [*mut i8; 4] = [
            c"x".as_ptr().cast_mut(),
            c"y".as_ptr().cast_mut(),
            c"angle".as_ptr().cast_mut(),
            c"absolute".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    unset(spec, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                    unset(old, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                }
                i += 1;
            }
        }
    }
    if flag(temp, c"_labelSize".as_ptr().cast_mut()) {
        unset(spec, c"size".as_ptr().cast_mut());
        unset(old, c"size".as_ptr().cast_mut());
    }
    if flag(temp, c"_labelParts".as_ptr().cast_mut()) {
        unset(temp, c"labelOptions".as_ptr().cast_mut());
        unset(t, c"labelOptions".as_ptr().cast_mut());
    } else if !options.is_null() {
        let type_: *mut Json = get(
            get(plan(), c"roomTypeEdits".as_ptr().cast_mut()),
            text(temp, c"type".as_ptr().cast_mut()),
        );
        let defaults: *mut Json = get(settings(plan()), c"roomLabels".as_ptr().cast_mut());
        let mut parts: [*mut i8; 4] = [
            c"name".as_ptr().cast_mut(),
            c"area".as_ptr().cast_mut(),
            c"dims".as_ptr().cast_mut(),
            c"show".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let key: *mut i8 = *(&raw mut parts as *mut *mut i8).offset(i as isize);
                    let def: bool = (i == 3
                        || (show_part(null_mut::<Json>(), type_, defaults, key) as i32) != 0);
                    if !get(options, key).is_null()
                        && (flag(options, key) as i32) == (def as i32)
                        && (get(get(t, c"labelOptions".as_ptr().cast_mut()), key).is_null()
                            || (flag(get(t, c"labelOptions".as_ptr().cast_mut()), key) as i32)
                                != (def as i32))
                    {
                        unset(options, key);
                        unset(get(t, c"labelOptions".as_ptr().cast_mut()), key);
                    }
                }
                i += 1;
            }
        }
    }
    unset(temp, c"_labelSize".as_ptr().cast_mut());
    unset(temp, c"_labelPosition".as_ptr().cast_mut());
    unset(temp, c"_labelParts".as_ptr().cast_mut());
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoomOptions {
    pub types: *mut Json,
    pub model: *mut Json,
    pub temp: *mut Json,
    pub full_height: bool,
    pub living: [i8; 160],
    pub conditioned: [i8; 160],
    pub platform: PlatformEdit,
}
unsafe fn area_choices(o: *mut RoomOptions, t: *mut Json) {
    snprintf(
        &raw mut (*o).living as *mut i8,
        size_of::<[i8; 160]>(),
        c"default=Room type default (%s)|yes=Include in living area|no=Exclude from living area"
            .as_ptr()
            .cast_mut(),
        if ((*o).full_height as i32) != 0 && (flag(t, c"living".as_ptr().cast_mut()) as i32) != 0 {
            c"included".as_ptr().cast_mut()
        } else {
            c"excluded".as_ptr().cast_mut()
        },
    );
    snprintf(
        &raw mut (*o).conditioned as *mut i8,
        size_of::<[i8; 160]>(),
        c"default=Room type default (%s)|yes=Conditioned|no=Unconditioned"
            .as_ptr()
            .cast_mut(),
        if (flag(t, c"conditioned".as_ptr().cast_mut()) as i32) != 0 {
            c"conditioned".as_ptr().cast_mut()
        } else {
            c"unconditioned".as_ptr().cast_mut()
        },
    );
}

unsafe fn area_rule(t: *mut Json, key: *mut i8) -> *mut i8 {
    return if get(t, key).is_null() {
        c"default".as_ptr().cast_mut()
    } else {
        (if (flag(t, key) as i32) != 0 {
            c"yes".as_ptr().cast_mut()
        } else {
            c"no".as_ptr().cast_mut()
        })
    };
}

unsafe fn apply_area_rule(temp: *mut Json, tag: *mut Json, rule: *mut i8, key: *mut i8) {
    if is(temp, rule, c"default".as_ptr().cast_mut()) {
        unset(temp, key);
        unset(tag, key);
    } else if !get(temp, rule).is_null() {
        setbool(temp, key, is(temp, rule, c"yes".as_ptr().cast_mut()));
    }
    unset(temp, rule);
}

unsafe extern "C" fn room_options(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let o: *mut RoomOptions = context as *mut RoomOptions;
    platform_changed(h, edits, &raw mut (*o).platform as *mut c_void);
    let mut type_: *mut i8 = text(
        if !get(edits, c"type".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            (*o).temp
        },
        c"type".as_ptr().cast_mut(),
    );
    let manage: bool = flag(edits, c"_types".as_ptr().cast_mut());
    if manage {
        unset(edits, c"_types".as_ptr().cast_mut());
        if (*o).model.is_null() {
            (*o).model = node(OBJECT);
            let mut keys: [*mut i8; 6] = [
                c"settings".as_ptr().cast_mut(),
                c"roomTypeEdits".as_ptr().cast_mut(),
                c"roomTags".as_ptr().cast_mut(),
                c"materials".as_ptr().cast_mut(),
                c"customMaterials".as_ptr().cast_mut(),
                c"textures".as_ptr().cast_mut(),
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                    if !get(plan(), *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                        put(
                            (*o).model,
                            *(&raw mut keys as *mut *mut i8).offset(i as isize),
                            copy(get(
                                plan(),
                                *(&raw mut keys as *mut *mut i8).offset(i as isize),
                            )),
                        );
                    }
                    i += 1;
                }
            }
        }
        let mut choice: [i8; 512] = [0; 512];
        type_editor(h, (*o).model, type_, &raw mut choice as *mut i8);
        let fresh: *mut Json = plan_room_types((*o).model);
        let old: Json = *(*o).types;
        (*(*o).types) = *fresh;
        (*fresh) = old;
        drop(fresh);
        if (*(&raw mut choice as *mut i8) as i32) != 0 || find_id((*o).types, type_).is_null() {
            setstr(
                edits,
                c"type".as_ptr().cast_mut(),
                if (*(&raw mut choice as *mut i8) as i32) != 0 {
                    (&raw mut choice as *mut i8)
                } else {
                    c"unspecified".as_ptr().cast_mut()
                },
            );
            type_ = text(edits, c"type".as_ptr().cast_mut());
        }
        refresh_inspector_field(h, c"type".as_ptr().cast_mut());
    }
    if (manage as i32) != 0 || !get(edits, c"type".as_ptr().cast_mut()).is_null() {
        area_choices(o, find_id((*o).types, type_));
        refresh_inspector_field(h, c"_living".as_ptr().cast_mut());
        refresh_inspector_field(h, c"_conditioned".as_ptr().cast_mut());
    }
}

unsafe fn adopt_room_types(draft: *mut Json) {
    if draft.is_null() {
        return;
    }
    let mut keys: [*mut i8; 4] = [
        c"roomTypeEdits".as_ptr().cast_mut(),
        c"materials".as_ptr().cast_mut(),
        c"customMaterials".as_ptr().cast_mut(),
        c"textures".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut keys as *mut *mut i8).offset(i as isize);
                let value: *mut Json = get(draft, key);
                if json_stamp(0u64, value) == json_stamp(0u64, get(plan(), key)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !value.is_null() {
                    put(plan(), key, copy(value));
                } else {
                    unset(plan(), key);
                }
            }
            i += 1;
        }
    }
    let live: *mut Json = get(plan(), c"roomTags".as_ptr().cast_mut());
    let tags: *mut Json = get(draft, c"roomTags".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(tags) {
            {
                let dst: *mut Json = at(live, i);
                let src: *mut Json = at(tags, i);
                if !dst.is_null()
                    && (is(src, c"id".as_ptr().cast_mut(), id(dst)) as i32) != 0
                    && json_stamp(0u64, dst) != json_stamp(0u64, src)
                {
                    let mut keys0: [*mut i8; 4] = [
                        c"type".as_ptr().cast_mut(),
                        c"moldingList".as_ptr().cast_mut(),
                        c"moldings".as_ptr().cast_mut(),
                        c"typeApplied".as_ptr().cast_mut(),
                    ];
                    {
                        let mut k: i32 = 0;
                        while (k < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                            {
                                let key: *mut i8 =
                                    *(&raw mut keys0 as *mut *mut i8).offset(k as isize);
                                if !get(src, key).is_null() {
                                    put(dst, key, copy(get(src, key)));
                                } else {
                                    unset(dst, key);
                                }
                            }
                            k += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn room_specification(mut tag: *mut Json, mut index: i32) -> bool {
    if !tag.is_null() && find_id(get(plan(), c"ceilingPlanes".as_ptr().cast_mut()), id(tag)) == tag
    {
        if plane_settings(tag) {
            changed(true);
        }
        return true;
    }
    if index < 0 {
        index = room_index(tag);
    }
    if automatic_room(tag) {
        tag = null_mut::<Json>();
    }
    if (index < 0
        || index >= app.faces.n
        || (!tag.is_null() && (*app.faces.room.offset(index as isize)).tag != tag))
    {
        return false;
    }
    let room: *mut Room = app.faces.room.offset(index as isize);
    if tag.is_null() {
        tag = (*room).tag;
    }
    let temp: *mut Json = if !tag.is_null() {
        copy(tag)
    } else {
        node(OBJECT)
    };
    let types: *mut Json = room_types();
    if get(temp, c"type".as_ptr().cast_mut()).is_null() {
        setstr(
            temp,
            c"type".as_ptr().cast_mut(),
            c"unspecified".as_ptr().cast_mut(),
        );
    }
    let h: f64 = ceiling_base(
        &raw mut app.faces,
        index,
        num(floor_data(), c"height".as_ptr().cast_mut()),
    );
    let elev: f64 = num(floor_data(), c"elevation".as_ptr().cast_mut());
    let off: f64 = room_floor_offset(tag);
    let floor_finish: f64 = number(
        get(tag, c"structure".as_ptr().cast_mut()),
        c"floorFinish".as_ptr().cast_mut(),
        0.75f64,
    );
    let ceil0: *mut Json = get(tag, c"ceiling".as_ptr().cast_mut());
    let defaults: *mut Json = node(OBJECT);
    let mats: *mut Json = room_finishes(room, index, defaults);
    let label_type: *mut Json = get(
        get(plan(), c"roomTypeEdits".as_ptr().cast_mut()),
        text(temp, c"type".as_ptr().cast_mut()),
    );
    let label_defaults: *mut Json = get(settings(plan()), c"roomLabels".as_ptr().cast_mut());
    let mut area: [i8; 64] = [0; 64];
    let mut perimeter: [i8; 64] = [0; 64];
    let mut size: [i8; 160] = [0; 160];
    let mut above: [i8; 64] = [
        78i8, 111, 110, 101, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0,
    ];
    let mut below: [i8; 64] = [
        78i8, 111, 110, 101, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0,
    ];
    let mut length0: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*room).n {
            length0 += dist(
                *(*room).p.offset(i as isize),
                *(*room).p.offset(((i + 1) % (*room).n) as isize),
            );
            i += 1;
        }
    }
    format_area(&raw mut area as *mut i8, (*room).area, units(plan()));
    format_room_size(
        &raw mut size as *mut i8,
        room_dimensions(room),
        units(plan()),
    );
    plan_length(&raw mut perimeter as *mut i8, length0, plan());
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    if app.level > 0 {
        plan_length(
            &raw mut below as *mut i8,
            num(at(levels, app.level - 1), c"elevation".as_ptr().cast_mut()),
            plan(),
        );
    }
    if app.level + 1 < count(levels) {
        plan_length(
            &raw mut above as *mut i8,
            num(at(levels, app.level + 1), c"elevation".as_ptr().cast_mut()),
            plan(),
        );
    }
    let mut options: RoomOptions = RoomOptions {
        types: types,
        temp: temp,
        full_height: room_wall_height(
            &raw mut app.faces,
            index,
            num(floor_data(), c"height".as_ptr().cast_mut()),
        ) >= 48.0f64,
        ..zeroed()
    };
    area_choices(
        &raw mut options,
        find_id(types, text(temp, c"type".as_ptr().cast_mut())),
    );
    setstr(
        defaults,
        c"_living".as_ptr().cast_mut(),
        area_rule(tag, c"livingArea".as_ptr().cast_mut()),
    );
    setstr(
        defaults,
        c"_conditioned".as_ptr().cast_mut(),
        area_rule(tag, c"conditioned".as_ptr().cast_mut()),
    );
    let mut fields: [Setting; 62] = [Setting { page: wide_ptr!("Room"), path: c"type".as_ptr().cast_mut(), label: wide_ptr!("Room type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: types }, Setting { page: wide_ptr!("Room"), path: c"name".as_ptr().cast_mut(), label: wide_ptr!("Name (blank uses type)"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"_living".as_ptr().cast_mut(), label: wide_ptr!("Living area"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut  options .living  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"_conditioned".as_ptr().cast_mut(), label: wide_ptr!("Conditioned space"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut  options .conditioned  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"roofOver".as_ptr().cast_mut(), label: wide_ptr!("Roof over this room"), type_: CHECK_BOX, initial:  (!(strcmp(room_kind( app .lib, plan(), tag), c"exterior".as_ptr().cast_mut()) == 0) as i32) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"_size".as_ptr().cast_mut(), label: wide_ptr!("Interior dimensions"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut size  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"_area".as_ptr().cast_mut(), label: wide_ptr!("Interior area"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut area  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"_perimeter".as_ptr().cast_mut(), label: wide_ptr!("Perimeter"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut perimeter  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Room"), path: c"_types".as_ptr().cast_mut(), label: wide_ptr!("Room types"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Define Room Types...".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_above".as_ptr().cast_mut(), label: wide_ptr!("Floor above"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut above  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_ceilingElevation".as_ptr().cast_mut(), label: wide_ptr!("Ceiling elevation"), type_: DISTANCE, initial:  elev + h , min:  elev + 24.0f64 , max:  elev + 600.0f64 , ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_floorElevation".as_ptr().cast_mut(), label: wide_ptr!("Floor elevation"), type_: DISTANCE, initial:  elev + off , min:  elev - 120.0f64 , max:  elev + 120.0f64 , ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_below".as_ptr().cast_mut(), label: wide_ptr!("Floor below"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut below  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_rough".as_ptr().cast_mut(), label: wide_ptr!("Rough ceiling (R)"), type_: DISTANCE, initial:  (h - off) + floor_finish , min: 24.0f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_finished".as_ptr().cast_mut(), label: wide_ptr!("Finished ceiling (F)"), type_: DISTANCE, initial:   h - number(ceil0, c"finish".as_ptr().cast_mut(), 0.5f64)  - off , min: 24.0f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"structure.floorOffset".as_ptr().cast_mut(), label: wide_ptr!("Relative floor height"), type_: DISTANCE, initial: off, min:   -120i32  as f64 , max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"structure.floorFinish".as_ptr().cast_mut(), label: wide_ptr!("Floor finish thickness"), type_: DISTANCE, initial: 0.75f64, min: 0.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_resetFinish".as_ptr().cast_mut(), label: wide_ptr!("Use default finish thickness"), type_: CHECK_BOX, initial:  ( get(get(tag, c"structure".as_ptr().cast_mut()), c"floorFinish".as_ptr().cast_mut()) .is_null() as i32) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"_floorMaterial".as_ptr().cast_mut(), label: wide_ptr!("Floor"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Materials"), path: c"_wallMaterial".as_ptr().cast_mut(), label: wide_ptr!("Walls facing this room"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Materials"), path: c"_ceilingMaterial".as_ptr().cast_mut(), label: wide_ptr!("Ceiling"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Materials"), path: c"_fillMode".as_ptr().cast_mut(), label: wide_ptr!("Plan fill"), type_: CHOICE, initial:  (if  get(tag, c"fill".as_ptr().cast_mut()) .is_null() { 0 } else { (if  ( *text(tag, c"fill".as_ptr().cast_mut())  as i32) != 0  { 2 } else { 1 }) }) as f64 , min: 0.0f64, max: 0.0f64, options: c"auto=Room type default|none=No fill|color=Solid color".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"fill".as_ptr().cast_mut(), label: wide_ptr!("Fill color (#RRGGBB)"), type_: HEX_COLOR, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.type".as_ptr().cast_mut(), label: wide_ptr!("Type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"flat=Flat|vaulted=Vaulted (shed)|cathedral=Cathedral|tray=Tray|coffered=Coffered|none=No ceiling".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.height".as_ptr().cast_mut(), label: wide_ptr!("Height above level"), type_: POSITIVE, initial: h, min: 24.0f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.finish".as_ptr().cast_mut(), label: wide_ptr!("Finish thickness"), type_: DISTANCE, initial: 0.5f64, min: 0.0f64, max: 48.0f64, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"_resetCeilingFinish".as_ptr().cast_mut(), label: wide_ptr!("Use default ceiling finish"), type_: CHECK_BOX, initial:  ( get(ceil0, c"finish".as_ptr().cast_mut()) .is_null() as i32) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.adjustWalls".as_ptr().cast_mut(), label: wide_ptr!("Move walls with ceiling"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.pitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: 6.0f64, min: 0.0f64, max: 24.0f64, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.direction".as_ptr().cast_mut(), label: wide_ptr!("Ridge or low side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|x=Horizontal|y=Vertical".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.flip".as_ptr().cast_mut(), label: wide_ptr!("Reverse slope"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"ceiling.followRoof".as_ptr().cast_mut(), label: wide_ptr!("Follow roof above"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"followHeight".as_ptr().cast_mut(), label: wide_ptr!("Height from walls"), type_: CHECK_BOX, initial:  ( get(ceil0, c"height".as_ptr().cast_mut()) .is_null() as i32) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Ceiling"), path: c"_flat".as_ptr().cast_mut(), label: wide_ptr!("Flat ceiling over this room"), type_: CHECK_BOX, initial:  (( !is(ceil0, c"type".as_ptr().cast_mut(), c"vaulted".as_ptr().cast_mut()) && !is(ceil0, c"type".as_ptr().cast_mut(), c"cathedral".as_ptr().cast_mut())  && !is(ceil0, c"type".as_ptr().cast_mut(), c"none".as_ptr().cast_mut())) as i32) as f64 , ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.trayInset".as_ptr().cast_mut(), label: wide_ptr!("Tray inset"), type_: POSITIVE, initial: 18.0f64, min: 1.0f64, max: 240.0f64, ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.trayRise".as_ptr().cast_mut(), label: wide_ptr!("Tray rise"), type_: POSITIVE, initial: 12.0f64, min: 1.0f64, max: 72.0f64, ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.traySides".as_ptr().cast_mut(), label: wide_ptr!("Tray sides"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"vertical=Vertical|sloped=Sloped".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.trayRecess".as_ptr().cast_mut(), label: wide_ptr!("Raise center"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.trayCrown".as_ptr().cast_mut(), label: wide_ptr!("Crown molding"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.cofferSpacing".as_ptr().cast_mut(), label: wide_ptr!("Coffer spacing"), type_: POSITIVE, initial: 48.0f64, min: 12.0f64, max: 240.0f64, ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.beamWidth".as_ptr().cast_mut(), label: wide_ptr!("Beam width"), type_: POSITIVE, initial: 6.0f64, min: 1.0f64, max: 24.0f64, ..zeroed() }, Setting { page: wide_ptr!("Tray and coffers"), path: c"ceiling.beamDepth".as_ptr().cast_mut(), label: wide_ptr!("Beam depth"), type_: POSITIVE, initial: 6.0f64, min: 1.0f64, max: 36.0f64, ..zeroed() }, Setting { page: wide_ptr!("Framing"), path: c"_retainFloor".as_ptr().cast_mut(), label: wide_ptr!("Retain floor framing"), type_: CHECK_BOX, initial:  frame_retained(plan(), FRAME_FLOOR, floor_data()) as i32 as f64 , ..zeroed() }, Setting { page: wide_ptr!("Framing"), path: c"_retainCeiling".as_ptr().cast_mut(), label: wide_ptr!("Retain ceiling framing"), type_: CHECK_BOX, initial:  frame_retained(plan(), FRAME_CEILING, floor_data()) as i32 as f64 , ..zeroed() }, Setting { page: wide_ptr!("Framing"), path: c"_scope".as_ptr().cast_mut(), label: wide_ptr!("Applies to"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"The entire platform on this floor".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Moldings"), path: c"_roomMoldings".as_ptr().cast_mut(), label: wide_ptr!("Moldings"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"keep=No change|default=Use room type defaults|edit=Edit individual moldings...".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Moldings"), path: c"_roomCovers".as_ptr().cast_mut(), label: wide_ptr!("Wall coverings"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"keep=No change|none=None|edit=Edit wall coverings...".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelOptions.show".as_ptr().cast_mut(), label: wide_ptr!("Show label"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelOptions.name".as_ptr().cast_mut(), label: wide_ptr!("Show name"), type_: CHECK_BOX, initial: (show_part(null_mut::<Json>(), label_type, label_defaults, c"name".as_ptr().cast_mut()) as i32 as f64), ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelOptions.dims".as_ptr().cast_mut(), label: wide_ptr!("Show dimensions"), type_: CHECK_BOX, initial: (show_part(null_mut::<Json>(), label_type, label_defaults, c"dims".as_ptr().cast_mut()) as i32 as f64), ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelOptions.area".as_ptr().cast_mut(), label: wide_ptr!("Show area"), type_: CHECK_BOX, initial: (show_part(null_mut::<Json>(), label_type, label_defaults, c"area".as_ptr().cast_mut()) as i32 as f64), ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.text".as_ptr().cast_mut(), label: wide_ptr!("Custom label"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.size".as_ptr().cast_mut(), label: wide_ptr!("Name text height"), type_: POSITIVE, initial: number(get(settings(plan()), c"roomLabels".as_ptr().cast_mut()), c"size".as_ptr().cast_mut(), 9.0f64), min: 0.1f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.angle".as_ptr().cast_mut(), label: wide_ptr!("Clockwise angle"), type_: REAL_VALUE, initial: 0.0f64, min:   -360i32  as f64 , max: 360.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.absolute".as_ptr().cast_mut(), label: wide_ptr!("Absolute position"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.x".as_ptr().cast_mut(), label: wide_ptr!("Horizontal position"), type_: DISTANCE, initial: 0.0f64, min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.y".as_ptr().cast_mut(), label: wide_ptr!("Vertical position"), type_: DISTANCE, initial: 0.0f64, min:  -10000000.0f64 , max: 10000000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.border".as_ptr().cast_mut(), label: wide_ptr!("Display border"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelSpec.fill".as_ptr().cast_mut(), label: wide_ptr!("Background (#RRGGBB)"), type_: HEX_COLOR, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"_labelParts".as_ptr().cast_mut(), label: wide_ptr!("Use default label content"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"_labelSize".as_ptr().cast_mut(), label: wide_ptr!("Use default text height"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"_labelPosition".as_ptr().cast_mut(), label: wide_ptr!("Center label automatically"), type_: CHECK_BOX, ..zeroed() }];
    let mut combined: [Setting; 94] = [zeroed::<Setting>(); 94];
    memcpy(
        (&raw mut combined as *mut Setting) as *mut c_void,
        (&raw mut fields as *mut Setting) as *mut c_void,
        size_of::<[Setting; 62]>(),
    );
    let mut n: i32 = ((size_of::<[Setting; 62]>() / size_of::<Setting>()) as i32);
    if is_platform(plan(), tag) {
        let mut d: Deck = if (visiting_specs() as i32) != 0 {
            walking_deck(plan(), tag, &raw mut app.faces, index)
        } else {
            deck_layout(plan(), tag, &raw mut app.faces, index)
        };
        n += platform_settings(
            (&raw mut combined as *mut Setting).offset(n as isize),
            (((size_of::<[Setting; 94]>() / size_of::<Setting>()) as i32) - n),
            &raw mut options.platform,
            defaults,
            &raw mut d,
        );
        free_deck(&raw mut d);
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Room Specification"),
        target: temp,
        fields: &raw mut combined as *mut Setting,
        count: n,
        owner: null_mut::<c_void>(),
        initial_page: null_mut::<u16>(),
        defaults: defaults,
        context: &raw mut options as *mut c_void,
        on_edit: room_options as *mut c_void,
        ..zeroed()
    };
    if (inspect_settings(&raw mut ui) as i32) != 0 && (room_finish_edit(temp, tag) as i32) != 0 {
        adopt_room_types(options.model);
        let mut ok: bool = room_dimensions_edit(temp, tag, room, h);
        let mut retain: [*mut i8; 2] = [
            c"_retainFloor".as_ptr().cast_mut(),
            c"_retainCeiling".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let group: i32 = if i != 0 { FRAME_CEILING } else { FRAME_FLOOR };
                    if !get(temp, *(&raw mut retain as *mut *mut i8).offset(i as isize)).is_null()
                        && (flag(temp, *(&raw mut retain as *mut *mut i8).offset(i as isize))
                            as i32)
                            != (frame_retained(plan(), group, floor_data()) as i32)
                    {
                        {
                            let place = &raw mut ok;
                            *place = ((*place as i32)
                                & (retain_frame(
                                    plan(),
                                    group,
                                    floor_data(),
                                    flag(
                                        temp,
                                        *(&raw mut retain as *mut *mut i8).offset(i as isize),
                                    ),
                                ) as i32))
                                != 0;
                            *place
                        };
                    }
                    unset(temp, *(&raw mut retain as *mut *mut i8).offset(i as isize));
                }
                i += 1;
            }
        }
        let next: *mut Json = get(temp, c"ceiling".as_ptr().cast_mut());
        let adjust: bool = !get(next, c"height".as_ptr().cast_mut()).is_null()
            && (num(next, c"height".as_ptr().cast_mut())
                != num(ceil0, c"height".as_ptr().cast_mut())
                || (!option(ceil0, c"adjustWalls".as_ptr().cast_mut(), true)
                    && (option(next, c"adjustWalls".as_ptr().cast_mut(), true) as i32) != 0)
                || ((is(
                    ceil0,
                    c"type".as_ptr().cast_mut(),
                    c"none".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && !is(
                        next,
                        c"type".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    )));
        let reset: bool = flag(temp, c"followHeight".as_ptr().cast_mut());
        unset(temp, c"followHeight".as_ptr().cast_mut());
        let t: *mut Json = ensure_tag(room, level_id());
        apply_area_rule(
            temp,
            t,
            c"_living".as_ptr().cast_mut(),
            c"livingArea".as_ptr().cast_mut(),
        );
        apply_area_rule(
            temp,
            t,
            c"_conditioned".as_ptr().cast_mut(),
            c"conditioned".as_ptr().cast_mut(),
        );
        if flag(temp, c"_resetCeilingFinish".as_ptr().cast_mut()) {
            unset(
                get(t, c"ceiling".as_ptr().cast_mut()),
                c"finish".as_ptr().cast_mut(),
            );
        }
        unset(temp, c"_resetCeilingFinish".as_ptr().cast_mut());
        finish_platform_settings(
            &raw mut options.platform,
            get(t, c"deck".as_ptr().cast_mut()),
            temp,
        );
        let different: bool = !is(
            temp,
            c"type".as_ptr().cast_mut(),
            if (*text(t, c"type".as_ptr().cast_mut()) as i32) != 0 {
                text(t, c"type".as_ptr().cast_mut())
            } else {
                c"unspecified".as_ptr().cast_mut()
            },
        );
        if different {
            if (is(
                temp,
                c"name".as_ptr().cast_mut(),
                text(t, c"name".as_ptr().cast_mut()),
            ) as i32)
                != 0
                && ((is(t, c"name".as_ptr().cast_mut(), c"Room".as_ptr().cast_mut()) as i32) != 0
                    || (is(
                        t,
                        c"name".as_ptr().cast_mut(),
                        type_name(app.lib, plan(), text(t, c"type".as_ptr().cast_mut())),
                    ) as i32)
                        != 0)
            {
                unset(temp, c"name".as_ptr().cast_mut());
            }
            if !is(
                temp,
                c"type".as_ptr().cast_mut(),
                c"unspecified".as_ptr().cast_mut(),
            ) && (option(
                get(temp, c"labelOptions".as_ptr().cast_mut()),
                c"show".as_ptr().cast_mut(),
                true,
            ) as i32)
                == (option(
                    get(t, c"labelOptions".as_ptr().cast_mut()),
                    c"show".as_ptr().cast_mut(),
                    true,
                ) as i32)
            {
                unset(
                    get(temp, c"labelOptions".as_ptr().cast_mut()),
                    c"show".as_ptr().cast_mut(),
                );
            }
            assign_room_type(t, text(temp, c"type".as_ptr().cast_mut()));
        }
        if (is(
            temp,
            c"_roomMoldings".as_ptr().cast_mut(),
            c"default".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                temp,
                c"_roomMoldings".as_ptr().cast_mut(),
                c"edit".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            reset_type_moldings(t);
        }
        if (is(
            temp,
            c"_roomCovers".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || ((is(
                temp,
                c"_roomCovers".as_ptr().cast_mut(),
                c"edit".as_ptr().cast_mut(),
            ) as i32)
                != 0
                && count(get(temp, c"wallCoverings".as_ptr().cast_mut())) == 0)
        {
            unset(t, c"wallCoverings".as_ptr().cast_mut());
            unset(temp, c"wallCoverings".as_ptr().cast_mut());
        }
        unset(temp, c"_roomMoldings".as_ptr().cast_mut());
        unset(temp, c"_roomCovers".as_ptr().cast_mut());
        apply_room_label(t, temp);
        if is(
            temp,
            c"_fillMode".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        ) {
            unset(t, c"fill".as_ptr().cast_mut());
            unset(temp, c"fill".as_ptr().cast_mut());
        } else if is(
            temp,
            c"_fillMode".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
            setstr(temp, c"fill".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
        } else if (is(
            temp,
            c"_fillMode".as_ptr().cast_mut(),
            c"color".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (*text(temp, c"fill".as_ptr().cast_mut())) == 0
        {
            setstr(
                temp,
                c"fill".as_ptr().cast_mut(),
                c"#FBFAF7".as_ptr().cast_mut(),
            );
        }
        unset(temp, c"_fillMode".as_ptr().cast_mut());
        if flag(temp, c"_resetFinish".as_ptr().cast_mut()) {
            unset(
                get(t, c"structure".as_ptr().cast_mut()),
                c"floorFinish".as_ptr().cast_mut(),
            );
        } else if !get(temp, c"_resetFinish".as_ptr().cast_mut()).is_null()
            && property(temp, c"structure.floorFinish".as_ptr().cast_mut()).is_null()
        {
            setnum(
                ensure(temp, c"structure".as_ptr().cast_mut(), OBJECT),
                c"floorFinish".as_ptr().cast_mut(),
                floor_finish,
            );
        }
        unset(temp, c"_resetFinish".as_ptr().cast_mut());
        ok = (ok as i32) != 0 && (room_paint_changes(temp, room, index) as i32) != 0;
        unset(temp, c"typeApplied".as_ptr().cast_mut());
        unset(temp, c"id".as_ptr().cast_mut());
        unset(temp, c"levelId".as_ptr().cast_mut());
        merge_fields(t, temp);
        if (flag(t, c"roofOver".as_ptr().cast_mut()) as i32)
            == (!(strcmp(
                room_kind(app.lib, plan(), t),
                c"exterior".as_ptr().cast_mut(),
            ) == 0) as i32)
        {
            unset(t, c"roofOver".as_ptr().cast_mut());
        }
        let ceiling: *mut Json = get(t, c"ceiling".as_ptr().cast_mut());
        if reset {
            unset(ceiling, c"height".as_ptr().cast_mut());
        } else if (ok as i32) != 0 && (adjust as i32) != 0 {
            ok = set_room_ceiling(
                &raw mut app.faces,
                index,
                text(ceiling, c"type".as_ptr().cast_mut()),
                num(ceiling, c"height".as_ptr().cast_mut()),
            );
        }
        select_one(t);
        changed(ok);
    }
    drop(options.model);
    drop(defaults);
    drop(mats);
    drop(types);
    drop(temp);
    return true;
}

unsafe fn change_label_parts(dst: *mut Json, values: *mut Json) {
    let defaults: *mut Json = get(settings(plan()), c"roomLabels".as_ptr().cast_mut());
    let mut keys: [*mut i8; 3] = [
        c"name".as_ptr().cast_mut(),
        c"dims".as_ptr().cast_mut(),
        c"area".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut keys as *mut *mut i8).offset(i as isize);
                if get(values, key).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (flag(values, key) as i32) == (option(defaults, key, true) as i32) {
                    unset(get(dst, c"labelParts".as_ptr().cast_mut()), key);
                } else {
                    setbool(
                        ensure(dst, c"labelParts".as_ptr().cast_mut(), OBJECT),
                        key,
                        flag(values, key),
                    );
                }
            }
            i += 1;
        }
    }
    if count(get(dst, c"labelParts".as_ptr().cast_mut())) == 0 {
        unset(dst, c"labelParts".as_ptr().cast_mut());
    }
}

unsafe fn copy_type(e: *mut Json, t: *mut Json) {
    setstr(
        e,
        c"from".as_ptr().cast_mut(),
        if (*text(t, c"from".as_ptr().cast_mut()) as i32) != 0 {
            text(t, c"from".as_ptr().cast_mut())
        } else {
            id(t)
        },
    );
    let mut keys: [*mut i8; 7] = [
        c"label".as_ptr().cast_mut(),
        c"fn".as_ptr().cast_mut(),
        c"living".as_ptr().cast_mut(),
        c"conditioned".as_ptr().cast_mut(),
        c"fill".as_ptr().cast_mut(),
        c"moldings".as_ptr().cast_mut(),
        c"labelParts".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            if !get(t, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                put(
                    e,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    copy(get(t, *(&raw mut keys as *mut *mut i8).offset(i as isize))),
                );
            }
            i += 1;
        }
    }
    let mut slots: [*mut i8; 2] = [c"floor".as_ptr().cast_mut(), c"ceiling".as_ptr().cast_mut()];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut slots as *mut *mut i8).offset(i as isize);
                put(
                    e,
                    key,
                    if !get(t, key).is_null() {
                        copy(get(t, key))
                    } else {
                        node(NIL)
                    },
                );
            }
            i += 1;
        }
    }
    setnum(
        e,
        c"order".as_ptr().cast_mut(),
        number(t, c"order".as_ptr().cast_mut(), 500.0f64) + 0.5f64,
    );
}

unsafe fn edit_room_types(
    p: *mut Json,
    types: *mut Json,
    changes: *mut Json,
    duplicate: bool,
) -> bool {
    let mut edits: *mut Json = get(p, c"roomTypeEdits".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    if flag(changes, c"_restoreDeleted".as_ptr().cast_mut()) {
        let mut any: bool = false;
        {
            let mut i: i32 = count(edits) - 1;
            'cycle1: while i >= 0 {
                {
                    let e: *mut Json = at(edits, i);
                    if !flag(e, c"deleted".as_ptr().cast_mut()) {
                        {
                            i -= 1;
                            continue 'cycle1;
                        }
                    }
                    unset(e, c"deleted".as_ptr().cast_mut());
                    if count(e) == 0 {
                        remove_at(edits, i);
                    }
                    any = true;
                }
                i -= 1;
            }
        }
        if count(edits) == 0 {
            unset(p, c"roomTypeEdits".as_ptr().cast_mut());
        }
        return any;
    }
    let new_type: bool = count(types) == 0 || (duplicate as i32) != 0;
    if count(changes) == 0
        || ((new_type as i32) != 0 && (*text(changes, c"label".as_ptr().cast_mut())) == 0)
        || ((duplicate as i32) != 0 && count(types) != 1)
    {
        return false;
    }
    let mut slots: [*mut i8; 2] = [c"floor".as_ptr().cast_mut(), c"ceiling".as_ptr().cast_mut()];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let name: *mut i8 = text(
                    changes,
                    *(&raw mut slots as *mut *mut i8).offset(i as isize),
                );
                if (*name as i32) != 0 && !catalog_install(p, catalog_material(p, name)) {
                    return false;
                }
            }
            i += 1;
        }
    }
    edits = ensure(p, c"roomTypeEdits".as_ptr().cast_mut(), OBJECT);
    let mut any: bool = false;
    {
        let mut j: i32 = 0;
        'cycle3: while (j
            < (if (new_type as i32) != 0 {
                1
            } else {
                count(types)
            }))
        {
            {
                let t: *mut Json = at(types, j);
                let mut custom: [i8; 64] = [0; 64];
                let mut key: *mut i8 = id(t);
                if new_type {
                    let mut serial: i32 = 1;
                    loop {
                        {
                            snprintf(
                                &raw mut custom as *mut i8,
                                size_of::<[i8; 64]>(),
                                c"room-type-%d".as_ptr().cast_mut(),
                                {
                                    let place = &raw mut serial;
                                    let old = *place;
                                    *place += 1;
                                    old
                                },
                            );
                        }
                        if get(edits, &raw mut custom as *mut i8).is_null() {
                            break;
                        }
                    }
                    key = &raw mut custom as *mut i8;
                }
                let fixed: bool = strcmp(key, c"unspecified".as_ptr().cast_mut()) == 0;
                if flag(changes, c"_delete".as_ptr().cast_mut()) {
                    if (new_type as i32) != 0 || (fixed as i32) != 0 {
                        {
                            j += 1;
                            continue 'cycle3;
                        }
                    }
                    if flag(t, c"custom".as_ptr().cast_mut()) {
                        unset(edits, key);
                    } else {
                        setbool(
                            ensure(edits, key, OBJECT),
                            c"deleted".as_ptr().cast_mut(),
                            true,
                        );
                    }
                    {
                        let mut k: i32 = 0;
                        'cycle5: while k < count(tags) {
                            {
                                let tag: *mut Json = at(tags, k);
                                if !is(tag, c"type".as_ptr().cast_mut(), key) {
                                    {
                                        k += 1;
                                        continue 'cycle5;
                                    }
                                }
                                unset(tag, c"type".as_ptr().cast_mut());
                                reset_type_moldings(tag);
                                sync_type(p, tag, c"unspecified".as_ptr().cast_mut());
                            }
                            k += 1;
                        }
                    }
                    any = true;
                    {
                        j += 1;
                        continue 'cycle3;
                    }
                }
                if (flag(changes, c"_restore".as_ptr().cast_mut()) as i32) != 0 && !new_type {
                    if get(edits, key).is_null() {
                        any = true;
                        {
                            j += 1;
                            continue 'cycle3;
                        }
                    }
                    if flag(t, c"custom".as_ptr().cast_mut()) {
                        let e: *mut Json = put(edits, key, node(OBJECT));
                        setstr(
                            e,
                            c"label".as_ptr().cast_mut(),
                            text(t, c"label".as_ptr().cast_mut()),
                        );
                        if (*text(t, c"from".as_ptr().cast_mut())) != 0 {
                            setstr(
                                e,
                                c"from".as_ptr().cast_mut(),
                                text(t, c"from".as_ptr().cast_mut()),
                            );
                        }
                        if !get(t, c"order".as_ptr().cast_mut()).is_null() {
                            setnum(
                                e,
                                c"order".as_ptr().cast_mut(),
                                num(t, c"order".as_ptr().cast_mut()),
                            );
                        }
                    } else {
                        unset(edits, key);
                    }
                } else {
                    let e: *mut Json = ensure(edits, key, OBJECT);
                    if duplicate {
                        copy_type(e, t);
                    }
                    if (!fixed
                        && (*text(changes, c"label".as_ptr().cast_mut()) as i32) != 0
                        && count(types) <= 1)
                    {
                        setstr(
                            e,
                            c"label".as_ptr().cast_mut(),
                            text(changes, c"label".as_ptr().cast_mut()),
                        );
                    }
                    if !fixed
                        && (*text(changes, c"fn".as_ptr().cast_mut()) as i32) != 0
                        && !is(
                            t,
                            c"fn".as_ptr().cast_mut(),
                            text(changes, c"fn".as_ptr().cast_mut()),
                        )
                    {
                        setstr(
                            e,
                            c"fn".as_ptr().cast_mut(),
                            text(changes, c"fn".as_ptr().cast_mut()),
                        );
                        unset(e, c"living".as_ptr().cast_mut());
                        unset(e, c"conditioned".as_ptr().cast_mut());
                    }
                    let mut keys: [*mut i8; 3] = [
                        c"living".as_ptr().cast_mut(),
                        c"conditioned".as_ptr().cast_mut(),
                        c"moldings".as_ptr().cast_mut(),
                    ];
                    {
                        let mut i: i32 = 0;
                        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                            if !get(changes, *(&raw mut keys as *mut *mut i8).offset(i as isize))
                                .is_null()
                            {
                                put(
                                    e,
                                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                                    copy(get(
                                        changes,
                                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                                    )),
                                );
                            }
                            i += 1;
                        }
                    }
                    {
                        let mut i: i32 = 0;
                        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
                            {
                                let slot: *mut i8 =
                                    *(&raw mut slots as *mut *mut i8).offset(i as isize);
                                if !get(changes, slot).is_null() {
                                    put(
                                        e,
                                        slot,
                                        if (*text(changes, slot) as i32) != 0 {
                                            copy(get(changes, slot))
                                        } else {
                                            node(NIL)
                                        },
                                    );
                                }
                            }
                            i += 1;
                        }
                    }
                    if is(
                        changes,
                        c"_fillMode".as_ptr().cast_mut(),
                        c"auto".as_ptr().cast_mut(),
                    ) {
                        unset(e, c"fill".as_ptr().cast_mut());
                    } else if is(
                        changes,
                        c"_fillMode".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) {
                        setstr(e, c"fill".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
                    } else if (*text(changes, c"fill".as_ptr().cast_mut())) != 0 {
                        setstr(
                            e,
                            c"fill".as_ptr().cast_mut(),
                            text(changes, c"fill".as_ptr().cast_mut()),
                        );
                    } else if (is(
                        changes,
                        c"_fillMode".as_ptr().cast_mut(),
                        c"color".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        && (*text(e, c"fill".as_ptr().cast_mut())) == 0
                    {
                        setstr(
                            e,
                            c"fill".as_ptr().cast_mut(),
                            c"#E9DFC9".as_ptr().cast_mut(),
                        );
                    }
                    if is(
                        changes,
                        c"_moldingMode".as_ptr().cast_mut(),
                        c"floor".as_ptr().cast_mut(),
                    ) {
                        unset(e, c"moldings".as_ptr().cast_mut());
                    }
                    if is(
                        changes,
                        c"_moldingMode".as_ptr().cast_mut(),
                        c"freeze".as_ptr().cast_mut(),
                    ) {
                        let room: *mut Json = node(OBJECT);
                        setstr(room, c"type".as_ptr().cast_mut(), key);
                        put(
                            e,
                            c"moldings".as_ptr().cast_mut(),
                            room_moldings(app.lib, p, room),
                        );
                        drop(room);
                    }
                    change_label_parts(e, get(changes, c"labelParts".as_ptr().cast_mut()));
                    if count(e) == 0 {
                        unset(edits, key);
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < count(tags) {
                        {
                            let tag: *mut Json = at(tags, k);
                            if (is(tag, c"type".as_ptr().cast_mut(), key) as i32) != 0
                                || ((fixed as i32) != 0
                                    && (*text(tag, c"type".as_ptr().cast_mut())) == 0)
                            {
                                sync_type(p, tag, key);
                            }
                        }
                        k += 1;
                    }
                }
                any = true;
            }
            j += 1;
        }
    }
    if count(edits) == 0 {
        unset(p, c"roomTypeEdits".as_ptr().cast_mut());
    }
    return any;
}

#[no_mangle]
pub unsafe extern "C" fn change_room_types(
    types: *mut Json,
    changes: *mut Json,
    duplicate: bool,
) -> bool {
    return edit_room_types(plan(), types, changes, duplicate);
}

unsafe fn type_form(t: *mut Json) -> *mut Json {
    let form: *mut Json = if !t.is_null() { copy(t) } else { node(OBJECT) };
    if t.is_null() {
        setstr(
            form,
            c"label".as_ptr().cast_mut(),
            c"New Room Type".as_ptr().cast_mut(),
        );
        setstr(
            form,
            c"fn".as_ptr().cast_mut(),
            c"interior".as_ptr().cast_mut(),
        );
    }
    let mut slots: [*mut i8; 2] = [c"floor".as_ptr().cast_mut(), c"ceiling".as_ptr().cast_mut()];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            if (*text(form, *(&raw mut slots as *mut *mut i8).offset(i as isize))) == 0 {
                setstr(
                    form,
                    *(&raw mut slots as *mut *mut i8).offset(i as isize),
                    c"".as_ptr().cast_mut(),
                );
            }
            i += 1;
        }
    }
    setstr(
        form,
        c"_fillMode".as_ptr().cast_mut(),
        if get(form, c"fill".as_ptr().cast_mut()).is_null() {
            c"auto".as_ptr().cast_mut()
        } else {
            (if (*text(form, c"fill".as_ptr().cast_mut()) as i32) != 0 {
                c"color".as_ptr().cast_mut()
            } else {
                c"none".as_ptr().cast_mut()
            })
        },
    );
    setstr(
        form,
        c"_moldingMode".as_ptr().cast_mut(),
        c"keep".as_ptr().cast_mut(),
    );
    let parts: *mut Json = ensure(form, c"labelParts".as_ptr().cast_mut(), OBJECT);
    let labels: *mut Json = get(settings(plan()), c"roomLabels".as_ptr().cast_mut());
    let mut keys: [*mut i8; 3] = [
        c"name".as_ptr().cast_mut(),
        c"dims".as_ptr().cast_mut(),
        c"area".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            if get(parts, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                setbool(
                    parts,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    option(
                        labels,
                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                        true,
                    ),
                );
            }
            i += 1;
        }
    }
    return form;
}

static mut type_help: [u16; 222] = unsafe {
    [
        65u16, 32, 114, 111, 111, 109, 32, 116, 121, 112, 101, 32, 115, 101, 116, 115, 32, 116,
        104, 101, 32, 102, 117, 110, 99, 116, 105, 111, 110, 44, 32, 97, 114, 101, 97, 32, 99, 97,
        108, 99, 117, 108, 97, 116, 105, 111, 110, 115, 44, 32, 109, 111, 108, 100, 105, 110, 103,
        115, 44, 32, 112, 108, 97, 110, 32, 102, 105, 108, 108, 44, 32, 108, 97, 98, 101, 108, 115,
        32, 97, 110, 100, 32, 102, 105, 110, 105, 115, 104, 101, 115, 32, 102, 111, 114, 32, 114,
        111, 111, 109, 115, 32, 111, 102, 32, 116, 104, 97, 116, 32, 116, 121, 112, 101, 46, 32,
        82, 111, 111, 109, 115, 32, 116, 104, 97, 116, 32, 117, 115, 101, 32, 116, 104, 101, 32,
        100, 101, 102, 97, 117, 108, 116, 32, 102, 105, 110, 105, 115, 104, 32, 102, 111, 108, 108,
        111, 119, 32, 99, 104, 97, 110, 103, 101, 115, 32, 104, 101, 114, 101, 46, 32, 70, 105,
        110, 105, 115, 104, 101, 115, 32, 112, 97, 105, 110, 116, 101, 100, 32, 111, 110, 32, 105,
        110, 100, 105, 118, 105, 100, 117, 97, 108, 32, 114, 111, 111, 109, 115, 32, 115, 116, 97,
        121, 32, 105, 110, 32, 112, 108, 97, 99, 101, 46, 0,
    ]
};
unsafe fn type_fields(
    owner: *mut c_void,
    model: *mut Json,
    types: *mut Json,
    duplicate: bool,
    rename_only: bool,
) -> *mut Json {
    let t: *mut Json = at(types, 0);
    let mats: *mut Json = material_list();
    let mut values: *mut Json = node(OBJECT);
    let form: *mut Json = type_form(t);
    let many: bool = count(types) > 1;
    let fixed: bool = !t.is_null()
        && !duplicate
        && !many
        && strcmp(id(t), c"unspecified".as_ptr().cast_mut()) == 0;
    setstr(
        list_row(
            mats,
            c"Use default material".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        ),
        c"id".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    if duplicate {
        let mut name: [i8; 512] = [0; 512];
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 512]>(),
            c"%s 2".as_ptr().cast_mut(),
            text(t, c"label".as_ptr().cast_mut()),
        );
        setstr(form, c"label".as_ptr().cast_mut(), &raw mut name as *mut i8);
    }
    let mut fields: [Setting; 14] = [Setting { page: wide_ptr!("Type"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Type name"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Type"), path: c"fn".as_ptr().cast_mut(), label: wide_ptr!("Function"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"interior=Interior|garage=Garage|porch=Porch|slab=Slab|deck=Deck|balcony=Balcony|court=Court|attic=Attic|open-below=Open below".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Type"), path: c"living".as_ptr().cast_mut(), label: wide_ptr!("Include in living area"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Type"), path: c"conditioned".as_ptr().cast_mut(), label: wide_ptr!("Conditioned"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Type"), path: c"_areaNote".as_ptr().cast_mut(), label: wide_ptr!("After changing function"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Area follows the new function unless changed here.".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Finishes"), path: c"floor".as_ptr().cast_mut(), label: wide_ptr!("Floor material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Finishes"), path: c"ceiling".as_ptr().cast_mut(), label: wide_ptr!("Ceiling material"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: null_mut::<i8>(), items: mats }, Setting { page: wide_ptr!("Finishes"), path: c"_moldingMode".as_ptr().cast_mut(), label: wide_ptr!("Moldings"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:  if  (many as i32) != 0  { c"keep=No change|floor=Use floor defaults|freeze=Keep current profiles".as_ptr().cast_mut() } else { c"keep=No change|floor=Use floor defaults|edit=Edit individual moldings...".as_ptr().cast_mut() } , ..zeroed() }, Setting { page: wide_ptr!("Finishes"), path: c"_fillMode".as_ptr().cast_mut(), label: wide_ptr!("Plan fill"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Default tint|none=No fill|color=Solid color".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Finishes"), path: c"fill".as_ptr().cast_mut(), label: wide_ptr!("Fill color (#RRGGBB)"), type_: HEX_COLOR, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelParts.name".as_ptr().cast_mut(), label: wide_ptr!("Show name"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelParts.dims".as_ptr().cast_mut(), label: wide_ptr!("Show dimensions"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Label"), path: c"labelParts.area".as_ptr().cast_mut(), label: wide_ptr!("Show area"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Defaults"), path: c"_restore".as_ptr().cast_mut(), label: wide_ptr!("Reset to original defaults"), type_: CHECK_BOX, ..zeroed() }];
    let start: i32 = if (fixed as i32) != 0 {
        2
    } else {
        (if (many as i32) != 0 { 1 } else { 0 })
    };
    let end: i32 = (if (rename_only as i32) != 0 {
        1
    } else {
        (((size_of::<[Setting; 14]>() / size_of::<Setting>()) as i32)
            - ((t.is_null() || (duplicate as i32) != 0) as i32))
    });
    let mixed: *mut Json = (if (many as i32) != 0 {
        node(OBJECT)
    } else {
        null_mut::<Json>()
    });
    {
        let mut i: i32 = 1;
        while i < count(types) {
            {
                let b: *mut Json = type_form(at(types, i));
                {
                    let mut j: i32 = start;
                    while j < end {
                        {
                            let key: *mut i8 =
                                (*(&raw mut fields as *mut Setting).offset(j as isize)).path;
                            if json_stamp(0u64, property(form, key))
                                != json_stamp(0u64, property(b, key))
                            {
                                setbool(mixed, key, true);
                            }
                        }
                        j += 1;
                    }
                }
                drop(b);
            }
            i += 1;
        }
    }
    let mut ui: Inspector = Inspector {
        title: if (rename_only as i32) != 0 {
            wide_ptr!("Rename Room Type")
        } else {
            (if (many as i32) != 0 {
                wide_ptr!("Multiple Room Type Defaults")
            } else {
                wide_ptr!("Room Type")
            })
        },
        target: values,
        fields: (&raw mut fields as *mut Setting).offset(start as isize),
        count: end - start,
        owner: owner,
        initial_page: null_mut::<u16>(),
        defaults: form,
        mixed: mixed,
        help: &raw mut type_help as *mut u16,
        ..zeroed()
    };
    let mut ok: bool = inspect_settings(&raw mut ui);
    if many {
        let nested: *mut Json = node(OBJECT);
        {
            let mut i: i32 = 0;
            while i < count(values) {
                assign_property(nested, (*at(values, i)).key, copy(at(values, i)));
                i += 1;
            }
        }
        drop(values);
        values = nested;
    }
    if (ok as i32) != 0
        && (t.is_null() || (duplicate as i32) != 0)
        && get(values, c"label".as_ptr().cast_mut()).is_null()
    {
        setstr(
            values,
            c"label".as_ptr().cast_mut(),
            text(form, c"label".as_ptr().cast_mut()),
        );
    }
    if (ok as i32) != 0
        && !get(values, c"label".as_ptr().cast_mut()).is_null()
        && (*text(values, c"label".as_ptr().cast_mut())) == 0
    {
        native_prompt(
            owner,
            wide_ptr!("Enter a name for this room type."),
            wide_ptr!("Room Type"),
            64u32,
        );
        ok = false;
    }
    if (ok as i32) != 0
        && !flag(values, c"_restore".as_ptr().cast_mut())
        && (is(
            values,
            c"_moldingMode".as_ptr().cast_mut(),
            c"edit".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let tag: *mut Json = node(OBJECT);
        setstr(tag, c"type".as_ptr().cast_mut(), id(t));
        let list: *mut Json = room_moldings(app.lib, model, tag);
        drop(tag);
        ok = edit_molding_list(list, false);
        if ok {
            put(values, c"moldings".as_ptr().cast_mut(), list);
        } else {
            drop(list);
        }
    }
    drop(mats);
    drop(mixed);
    drop(form);
    if (ok as i32) != 0 && count(values) != 0 {
        return values;
    }
    drop(values);
    return null_mut::<Json>();
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoomTypePanel {
    pub layout: DialogLayout,
    pub model: *mut Json,
    pub types: *mut Json,
    pub initial: *mut i8,
    pub choice: [i8; 512],
    pub filling: bool,
}
unsafe fn type_table(list: *mut c_void) {
    let mut columns: [*mut u16; 5] = [
        wide_ptr!("Name"),
        wide_ptr!("Function"),
        wide_ptr!("Living"),
        wide_ptr!("Conditioned"),
        wide_ptr!("Source"),
    ];
    let mut widths: [i32; 5] = [31, 22, 12, 19, 16];
    fit_report_columns(
        list,
        &raw mut columns as *mut *mut u16,
        &raw mut widths as *mut i32,
        ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32),
    );
}

unsafe fn update_type_list(h: *mut c_void, d: *mut RoomTypePanel) {
    if (*d).filling {
        return;
    }
    let list: *mut c_void = GetDlgItem(h, 10);
    let n: i32 = (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) as i32;
    let first: *mut Json = at(
        (*d).types,
        (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32),
    );
    let can: bool = n > 1
        || (!first.is_null()
            && !is(
                first,
                c"id".as_ptr().cast_mut(),
                c"unspecified".as_ptr().cast_mut(),
            ));
    EnableWindow(GetDlgItem(h, 1), (n > 0) as i32);
    EnableWindow(GetDlgItem(h, 13), (n == 1) as i32);
    EnableWindow(GetDlgItem(h, 14), can as i32);
    EnableWindow(GetDlgItem(h, 18), (n == 1 && (can as i32) != 0) as i32);
    EnableWindow(GetDlgItem(h, 19), (n > 0) as i32);
    EnableWindow(GetDlgItem(h, 20), (n == 1) as i32);
    let mut msg: [u16; 128] = [0; 128];
    swprintf(
        &raw mut msg as *mut u16,
        (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d of %d room types selected"),
        n,
        count((*d).types),
    );
    SetDlgItemTextW(h, 17, &raw mut msg as *mut u16);
}

unsafe fn fill_type_list(h: *mut c_void, d: *mut RoomTypePanel, keep: *mut Json, added: bool) {
    let list: *mut c_void = GetDlgItem(h, 10);
    (*d).filling = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let old: *mut Json = (*d).types;
    let types: *mut Json = {
        let value = plan_room_types((*d).model);
        (*d).types = value;
        value
    };
    let edits: *mut Json = get((*d).model, c"roomTypeEdits".as_ptr().cast_mut());
    let mut first: i32 = -1i32;
    let mut functions: Setting = Setting { options: c"interior=Interior|garage=Garage|porch=Porch|slab=Slab|deck=Deck|balcony=Balcony|court=Court|attic=Attic|open-below=Open below".as_ptr().cast_mut(), ..zeroed() };
    {
        let mut i: i32 = 0;
        while i < count(types) {
            {
                let t: *mut Json = at(types, i);
                let mut name: [u16; 1024] = [0; 1024];
                let mut fn_: [u16; 256] = [0; 256];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    text(t, c"label".as_ptr().cast_mut()),
                );
                let mut value: [i8; 512] = [0; 512];
                {
                    let mut k: i32 = 0;
                    'cycle2: while field_choice(
                        &raw mut functions,
                        k,
                        &raw mut value as *mut i8,
                        size_of::<[i8; 512]>(),
                        &raw mut fn_ as *mut u16,
                    ) {
                        if is(t, c"fn".as_ptr().cast_mut(), &raw mut value as *mut i8) {
                            break 'cycle2;
                        }
                        k += 1;
                    }
                }
                let mut cells: [*mut u16; 5] = [
                    &raw mut name as *mut u16,
                    &raw mut fn_ as *mut u16,
                    if (flag(t, c"living".as_ptr().cast_mut()) as i32) != 0 {
                        wide_ptr!("Yes")
                    } else {
                        wide_ptr!("No")
                    },
                    if (flag(t, c"conditioned".as_ptr().cast_mut()) as i32) != 0 {
                        wide_ptr!("Yes")
                    } else {
                        wide_ptr!("No")
                    },
                    if (flag(t, c"custom".as_ptr().cast_mut()) as i32) != 0 {
                        wide_ptr!("Plan")
                    } else {
                        (if !get(edits, id(t)).is_null() {
                            wide_ptr!("Edited")
                        } else {
                            wide_ptr!("Built in")
                        })
                    },
                ];
                let row: i32 = report_row(
                    list,
                    &raw mut cells as *mut *mut u16,
                    ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32),
                );
                let pick: bool = ((if (added as i32) != 0 {
                    (find_id(old, id(t)).is_null() as i32)
                } else {
                    (if !keep.is_null() {
                        ((find_id(keep, id(t)) != (null_mut::<c_void>() as *mut Json)) as i32)
                    } else {
                        ((!(*d).initial.is_null()
                            && (is(t, c"id".as_ptr().cast_mut(), (*d).initial) as i32) != 0)
                            as i32)
                    })
                }) != 0);
                if row >= 0 && (pick as i32) != 0 {
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.stateMask = 2u32;
                        _macro_lvi.state = 2u32;
                        SendMessageW(
                            list,
                            (4096 + 43) as u32,
                            row as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    if first < 0 {
                        first = row;
                    }
                }
            }
            i += 1;
        }
    }
    drop(old);
    if first < 0 && count(types) != 0 {
        first = 0;
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 2u32;
            SendMessageW(list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
        }
    }
    if first >= 0 {
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = 1u32;
            _macro_lvi.state = 1u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                first as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(list, (4096 + 67) as u32, 0u64, first as i64) as i32);
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            first as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    let mut deleted: bool = false;
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(edits) {
            if flag(at(edits, i), c"deleted".as_ptr().cast_mut()) {
                deleted = true;
                break 'cycle3;
            }
            i += 1;
        }
    }
    EnableWindow(GetDlgItem(h, 15), deleted as i32);
    (*d).filling = false;
    update_type_list(h, d);
}

unsafe extern "C" fn type_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut RoomTypePanel = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut RoomTypePanel);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 13] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X,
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
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 17,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 9,
                    flags: MOVE_X,
                },
            ]
        };
        d = lp as *mut RoomTypePanel;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 13]>() / size_of::<DialogAnchor>()) as i32),
        );
        let list: *mut c_void = GetDlgItem(h, 10);
        ShowWindow(GetDlgItem(h, 20), if (*d).model != plan() { 5 } else { 0 });
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 65536) | 16384) | 1) as i64,
        ) as u32);
        type_table(list);
        fill_type_list(h, d, null_mut::<Json>(), false);
        SetFocus(list);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            type_table(GetDlgItem(h, 10));
        }
        return 1i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 9 {
        native_prompt(
            h,
            &raw mut type_help as *mut u16,
            wide_ptr!("Help for Room Type Defaults"),
            (0 | 64) as u32,
        );
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).filling {
        let header: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*header).code == (-101i32 as u32) {
            update_type_list(h, d);
        }
        if (*header).code == (-3i32 as u32) && (*(header as *mut tagNMITEMACTIVATE)).iItem >= 0 {
            SendMessageW(h, 273u32, 1u64, 0i64);
        }
        if (*header).code == (-155i32 as u32) {
            let vk: u16 = (*(lp as *mut tagLVKEYDOWN)).wVKey;
            let cmd: i32 = (if (vk as i32) == 46 {
                14
            } else {
                (if (vk as i32) == 113 {
                    18
                } else {
                    (if ((vk as i32) == 65 && (GetKeyState(17) as i32) < 0) {
                        16
                    } else {
                        0
                    })
                })
            });
            if cmd != 0 && IsWindowEnabled(GetDlgItem(h, cmd)) != 0 {
                SendMessageW(h, 273u32, cmd as u64, 0i64);
            }
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let list: *mut c_void = GetDlgItem(h, 10);
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 2 {
        EndDialog(h, 0i64);
        return 1i64;
    }
    if cmd == 16 || cmd == 19 {
        (*d).filling = true;
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = (if cmd == 16 { 2 } else { 0 }) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (*d).filling = false;
        update_type_list(h, d);
        return 1i64;
    }
    if cmd == 20 {
        let k: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        if k >= 0 && (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) == 1u32 {
            snprintf(
                &raw mut (*d).choice as *mut i8,
                size_of::<[i8; 512]>(),
                c"%s".as_ptr().cast_mut(),
                id(at((*d).types, k)),
            );
            EndDialog(h, 1i64);
        }
        return 1i64;
    }
    if cmd != 1 && cmd != 18 && (cmd < 12 || cmd > 15) {
        return 0i64;
    }
    if IsWindowEnabled(GetDlgItem(h, cmd)) == 0 {
        return 1i64;
    }
    let chosen: *mut Json = node(ARRAY);
    if cmd != 12 {
        {
            let mut i: i32 = (SendMessageW(
                list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            while i >= 0 {
                push(chosen, copy(at((*d).types, i)));
                i = (SendMessageW(
                    list,
                    (4096 + 12) as u32,
                    i as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
            }
        }
    }
    let mut request: *mut Json = null_mut::<Json>();
    if cmd == 14 || cmd == 15 {
        let mut n: i32 = 0;
        let tags: *mut Json = get((*d).model, c"roomTags".as_ptr().cast_mut());
        {
            let mut k: i32 = 0;
            while k < count(tags) {
                if !is(
                    at(tags, k),
                    c"type".as_ptr().cast_mut(),
                    c"unspecified".as_ptr().cast_mut(),
                ) && !find_id(chosen, text(at(tags, k), c"type".as_ptr().cast_mut())).is_null()
                {
                    n += 1;
                }
                k += 1;
            }
        }
        let mut confirm: [u16; 256] = [0; 256];
        swprintf(
            &raw mut confirm as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!(
                "Remove the selected room types from this plan? %d rooms will become Unspecified."
            ),
            n,
        );
        if cmd == 15
            || native_prompt(
                h,
                &raw mut confirm as *mut u16,
                wide_ptr!("Room Types"),
                ((32 | 4) | 256) as u32,
            ) == 6
        {
            request = node(OBJECT);
            setbool(
                request,
                if cmd == 15 {
                    c"_restoreDeleted".as_ptr().cast_mut()
                } else {
                    c"_delete".as_ptr().cast_mut()
                },
                true,
            );
        }
    } else if cmd == 12 || count(chosen) != 0 {
        request = type_fields(h, (*d).model, chosen, cmd == 13, cmd == 18);
    }
    if !request.is_null() {
        let ok: bool = edit_room_types((*d).model, chosen, request, cmd == 13);
        if (*d).model == plan() {
            if ok {
                changed(true);
            }
            (*d).model = plan();
        } else if !ok {
            native_prompt(
                h,
                wide_ptr!("The room type could not be saved. Check the selected materials."),
                wide_ptr!("Room Types"),
                64u32,
            );
        }
        fill_type_list(h, d, chosen, (ok as i32) != 0 && (cmd == 12 || cmd == 13));
    }
    drop(request);
    drop(chosen);
    return 1i64;
}

unsafe fn type_editor(owner: *mut c_void, model: *mut Json, initial: *mut i8, choice: *mut i8) {
    let mut d: RoomTypePanel = RoomTypePanel {
        model: model,
        initial: initial,
        ..zeroed()
    };
    if native_dialog(
        app.instance,
        (213u16 as u64) as *mut u16,
        owner,
        type_dialog as *mut c_void,
        &raw mut d as i64,
    ) == 1i64
        && !choice.is_null()
    {
        strcpy(choice, &raw mut d.choice as *mut i8);
    }
    drop(d.types);
}

#[no_mangle]
pub unsafe extern "C" fn room_command(mut cmd: i32) -> bool {
    if cmd == ROOM_DEFINITIONS {
        type_editor(app.main, plan(), null_mut::<i8>(), null_mut::<i8>());
        return true;
    }
    if cmd == AUTO_ROOM_NAMES {
        auto_rooms();
        return true;
    }
    if cmd == CEILING_PLANE {
        start_variant(LINE_TOOL, cmd, node(OBJECT));
        return true;
    }
    if cmd == DELETE_CEILINGS {
        let planes: *mut Json = get(plan(), c"ceilingPlanes".as_ptr().cast_mut());
        if (can_delete_ceilings() as i32) != 0
            && native_prompt(
                app.main,
                wide_ptr!("Delete ceiling planes on all floors? Locked planes will stay."),
                wide_ptr!("Ceiling Planes"),
                (4 | 32) as u32,
            ) == 6
        {
            select_one(null_mut::<Json>());
            {
                let mut i: i32 = count(planes) - 1;
                while i >= 0 {
                    if !item_locked(at(planes, i)) {
                        erase(plan(), at(planes, i));
                    }
                    i -= 1;
                }
            }
            changed(true);
        }
        return true;
    }
    if cmd >= CEILING_MENU && cmd <= NO_CEILING {
        let current: i32 = selected_ceiling();
        if current == 0 {
            if !app.status.is_null() {
                SetWindowTextW(
                    app.status,
                    wide_ptr!("Select one or more unlocked rooms first."),
                );
            }
            return true;
        }
        if cmd == CEILING_MENU {
            let rows: *mut Json = node(ARRAY);
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                    list_row(rows, action_name(FLAT_CEILING + i), c"".as_ptr().cast_mut());
                    i += 1;
                }
            }
            let n: i32 = choose_item(
                null_mut::<c_void>(),
                wide_ptr!("Ceiling Type"),
                rows,
                if current > 0 {
                    (current - FLAT_CEILING)
                } else {
                    0
                },
                wide_ptr!("Apply"),
            );
            drop(rows);
            if n < 0 {
                return true;
            }
            cmd = FLAT_CEILING + n;
        }
        let mut n: i32 = 0;
        let tags: *mut *mut Json = (resize(
            null_mut::<c_void>(),
            ((selection_count() as usize) * size_of::<*mut Json>()),
        ) as *mut *mut Json);
        {
            let mut i: i32 = 0;
            while i < selection_count() {
                {
                    let k: i32 = room_index(selected_at(i));
                    if k >= 0
                        && (ceiling_editable(selected_at(i)) as i32) != 0
                        && (set_room_ceiling(
                            &raw mut app.faces,
                            k,
                            *(&raw mut ceiling_types as *mut *mut i8)
                                .offset((cmd - FLAT_CEILING) as isize),
                            0.0f64,
                        ) as i32)
                            != 0
                    {
                        (*tags.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = (*app.faces.room.offset(k as isize)).tag;
                    }
                }
                i += 1;
            }
        }
        if n != 0 {
            select_one(*tags.offset(0isize));
            {
                let mut i: i32 = 1;
                while i < n {
                    toggle_selection(*tags.offset(i as isize));
                    i += 1;
                }
            }
            changed(true);
        }
        free(tags as *mut c_void);
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn place_ceiling_plane(at0: V) -> bool {
    let d: *mut Json = app.tool_options;
    if app.variant != CEILING_PLANE || get(d, c"a".as_ptr().cast_mut()).is_null() {
        return false;
    }
    if layer_locked(c"ceiling-planes".as_ptr().cast_mut()) {
        if !app.status.is_null() {
            SetWindowTextW(
                app.status,
                wide_ptr!("Unlock the Ceiling Planes layer first."),
            );
        }
        return true;
    }
    let a: V = pt(d, c"a".as_ptr().cast_mut());
    let b: V = pt(d, c"b".as_ptr().cast_mut());
    let mut up: V = perp(unit(sub(b, a)));
    let depth: f64 = dot(sub(at0, a), up);
    if fabs(depth) < 6.0f64 || dist(a, b) < 6.0f64 {
        return true;
    }
    if depth < 0.0f64 {
        up = mul(up, -1i32 as f64);
    }
    let probe: V = add(mul(add(a, b), 0.5f64), mul(up, 4.0f64));
    let index: i32 = room_at(&raw mut app.faces, probe);
    let h: f64 = ceiling_base(
        &raw mut app.faces,
        index,
        num(floor_data(), c"height".as_ptr().cast_mut()),
    );
    let o: *mut Json = create(plan(), c"ceilingPlanes".as_ptr().cast_mut(), level_id());
    setpt(o, c"a".as_ptr().cast_mut(), a);
    setpt(o, c"b".as_ptr().cast_mut(), b);
    setpt(o, c"up".as_ptr().cast_mut(), up);
    setnum(o, c"depth".as_ptr().cast_mut(), round_height(fabs(depth)));
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        clamp(h, 12.0f64, 1200.0f64),
    );
    setnum(
        o,
        c"pitch".as_ptr().cast_mut(),
        clamp(
            number(d, c"pitch".as_ptr().cast_mut(), plane_pitch()),
            0.0f64,
            24.0f64,
        ),
    );
    rooms_under_plane(o, true);
    unset(d, c"a".as_ptr().cast_mut());
    unset(d, c"b".as_ptr().cast_mut());
    select_one(o);
    changed(true);
    return true;
}
