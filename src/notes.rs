use crate::*;
#[no_mangle]
pub unsafe extern "C" fn note_styles(p: *mut Json) -> *mut Json {
    let list: *mut Json = get(settings(p), c"textStyles".as_ptr().cast_mut());
    return (if (count(list) != 0) {
        list
    } else {
        property(((app).lib).data, c"annotation.styles".as_ptr().cast_mut())
    });
}

#[no_mangle]
pub unsafe extern "C" fn note_types(p: *mut Json) -> *mut Json {
    let list: *mut Json = get(settings(p), c"noteTypes".as_ptr().cast_mut());
    return (if (count(list) != 0) {
        list
    } else {
        property(((app).lib).data, c"annotation.notes".as_ptr().cast_mut())
    });
}

#[no_mangle]
pub unsafe extern "C" fn note_style(p: *mut Json, o: *mut Json) -> *mut Json {
    let list: *mut Json = note_styles(p);
    let mut name: *mut i8 = text(o, c"style".as_ptr().cast_mut());
    if ((*name) == 0) {
        name = text(
            get(settings(p), c"textDefaults".as_ptr().cast_mut()),
            c"style".as_ptr().cast_mut(),
        );
    }
    let st: *mut Json = find_id(
        list,
        (if (((*name) as i32) != 0) {
            name
        } else {
            c"default".as_ptr().cast_mut()
        }),
    );
    return (if !(st).is_null() { st } else { at(list, 0) });
}

#[no_mangle]
pub unsafe extern "C" fn note_layer(o: *mut Json) -> *mut i8 {
    if ((*text(o, c"layer".as_ptr().cast_mut())) != 0) {
        return text(o, c"layer".as_ptr().cast_mut());
    }
    let k: *mut i8 = text(
        property(((app).lib).data, c"annotation.layers".as_ptr().cast_mut()),
        text(o, c"kind".as_ptr().cast_mut()),
    );
    return (if (((*k) as i32) != 0) {
        k
    } else {
        c"text".as_ptr().cast_mut()
    });
}

#[no_mangle]
pub unsafe extern "C" fn note_numbers(p: *mut Json) -> *mut Json {
    let list: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    let result: *mut Json = node(OBJECT);
    let n: i32 = count(list);
    if (n == 0) {
        return result;
    }
    let used: *mut bool = (calloc(((n as usize) + (2usize)), size_of::<bool>()) as *mut bool);
    if (used).is_null() {
        return result;
    }
    {
        let mut i: i32 = 0;
        while (i < count(list)) {
            {
                let o: *mut Json = at(list, i);
                let num0: f64 = num(o, c"num".as_ptr().cast_mut());
                if (((((is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut()) as i32)
                    != 0)
                    && (num0 > 0.0f64))
                    && (num0 <= (n as f64)))
                    && (floor(num0) == num0))
                {
                    (*(used).offset((num0 as i32) as isize)) = true;
                }
            }
            i += 1;
        }
    }
    let mut current: i32 = 1;
    {
        let mut i: i32 = 0;
        'cycle2: while (i < count(list)) {
            {
                let o: *mut Json = at(list, i);
                if !is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut num0: f64 = num(o, c"num".as_ptr().cast_mut());
                if ((num0 <= 0.0f64) || (floor(num0) != num0)) {
                    while ((current <= n) && (((*(used).offset(current as isize)) as i32) != 0)) {
                        current += 1;
                    }
                    num0 = ({
                        let place = (&raw mut current);
                        let old = *place;
                        *place += 1;
                        old
                    } as f64);
                }
                setnum(result, id(o), num0);
            }
            i += 1;
        }
    }
    free((used as *mut c_void));
    return result;
}

unsafe extern "C" fn by_note(left: *mut c_void, right: *mut c_void) -> i32 {
    let a: *mut Json = (*(left as *mut *mut Json));
    let b: *mut Json = (*(right as *mut *mut Json));
    let d: f64 = (num(a, c"num".as_ptr().cast_mut()) - num(b, c"num".as_ptr().cast_mut()));
    return (if (d < 0.0f64) {
        (-1i32)
    } else {
        (if (d > 0.0f64) {
            1
        } else {
            ((num(a, c"index".as_ptr().cast_mut()) - num(b, c"index".as_ptr().cast_mut())) as i32)
        })
    });
}

#[no_mangle]
pub unsafe extern "C" fn note_rows(
    p: *mut Json,
    schedule: *mut Json,
    mut numbers: *mut Json,
) -> *mut Json {
    let own: *mut Json = (if !(numbers).is_null() {
        null_mut::<Json>()
    } else {
        note_numbers(p)
    });
    if (numbers).is_null() {
        numbers = own;
    }
    let list: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    let mut budget: usize = (((32u32 * 1024u32) * 1024u32) as usize);
    {
        let mut i: i32 = 0;
        'cycle1: while (i < count(list)) {
            {
                let o: *mut Json = at(list, i);
                if ((!is(o, c"kind".as_ptr().cast_mut(), c"note".as_ptr().cast_mut())
                    || ((!flag(schedule, c"allFloors".as_ptr().cast_mut())
                        && (((*text(schedule, c"levelId".as_ptr().cast_mut())) as i32) != 0))
                        && !is(
                            o,
                            c"levelId".as_ptr().cast_mut(),
                            text(schedule, c"levelId".as_ptr().cast_mut()),
                        )))
                    || (((((*text(schedule, c"type".as_ptr().cast_mut())) as i32) != 0)
                        && !is(
                            schedule,
                            c"type".as_ptr().cast_mut(),
                            c"all".as_ptr().cast_mut(),
                        ))
                        && !is(
                            o,
                            c"type".as_ptr().cast_mut(),
                            text(schedule, c"type".as_ptr().cast_mut()),
                        )))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let expanded: *mut i8 = expand_text(
                    p,
                    text(o, c"levelId".as_ptr().cast_mut()),
                    text(o, c"text".as_ptr().cast_mut()),
                );
                let bytes: usize = (strlen(expanded) + (128usize));
                if (bytes > budget) {
                    free((expanded as *mut c_void));
                    break 'cycle1;
                }
                budget -= bytes;
                let row: *mut Json = push(rows, node(OBJECT));
                setnum(row, c"num".as_ptr().cast_mut(), num(numbers, id(o)));
                setnum(row, c"index".as_ptr().cast_mut(), (i as f64));
                setstr(row, c"id".as_ptr().cast_mut(), id(o));
                setstr(
                    row,
                    c"type".as_ptr().cast_mut(),
                    text(o, c"type".as_ptr().cast_mut()),
                );
                setstr(row, c"text".as_ptr().cast_mut(), expanded);
                free((expanded as *mut c_void));
            }
            i += 1;
        }
    }
    if (count(rows) > 1) {
        qsort(
            ((*rows).child as *mut c_void),
            (count(rows) as usize),
            size_of::<*mut Json>(),
            (by_note as *mut c_void),
        );
    }
    drop(own);
    return rows;
}

unsafe fn macro_char(c: i8, first: bool) -> bool {
    return (((((c as i32) == 95) || (((c as i32) >= 65) && ((c as i32) <= 90)))
        || (((c as i32) >= 97) && ((c as i32) <= 122)))
        || (!first && ((((c as i32) >= 48) && ((c as i32) <= 57)) || ((c as i32) == 46))));
}

#[no_mangle]
pub unsafe extern "C" fn valid_macro(name: *mut i8) -> bool {
    if ((name).is_null() || ((*name) == 0)) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while ((*(name).offset(i as isize)) != 0) {
            if ((i >= 255) || !macro_char((*(name).offset(i as isize)), (i == 0))) {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn builtin_macro(p: *mut Json, level: *mut i8, name: *mut i8, buf: *mut i8) -> *mut i8 {
    if (strcmp(name, c"degree".as_ptr().cast_mut()) == 0) {
        return c"\xc2\xb0".as_ptr().cast_mut();
    }
    if (strcmp(name, c"plus_minus".as_ptr().cast_mut()) == 0) {
        return c"\xc2\xb1".as_ptr().cast_mut();
    }
    if (strcmp(name, c"diameter".as_ptr().cast_mut()) == 0) {
        return c"\xe2\x8c\x80".as_ptr().cast_mut();
    }
    if (strcmp(name, c"centerline".as_ptr().cast_mut()) == 0) {
        return c"\xe2\x84\x84".as_ptr().cast_mut();
    }
    if (strcmp(name, c"squared".as_ptr().cast_mut()) == 0) {
        return c"\xc2\xb2".as_ptr().cast_mut();
    }
    if (strcmp(name, c"floor_name".as_ptr().cast_mut()) == 0) {
        return text(
            find_id(
                get(p, c"levels".as_ptr().cast_mut()),
                (if !(level).is_null() {
                    level
                } else {
                    c"".as_ptr().cast_mut()
                }),
            ),
            c"name".as_ptr().cast_mut(),
        );
    }
    let mut w: [u16; 1024] = [0; 1024];
    if (strcmp(name, c"file".as_ptr().cast_mut()) == 0) {
        let mut file: *mut u16 = wcsrchr(((&raw mut (app).path) as *mut u16), 92u16);
        file = (if !(file).is_null() {
            (file).offset((1isize))
        } else {
            ((&raw mut (app).path) as *mut u16)
        });
        if (WideCharToMultiByte(
            (65001u32),
            (0u32),
            file,
            (-1i32),
            buf,
            4096,
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            (*(buf).offset(0isize)) = (0 as i8);
        }
        return buf;
    }
    if (strcmp(name, c"time".as_ptr().cast_mut()) == 0) {
        GetTimeFormatEx(
            null_mut::<u16>(),
            (2u32),
            null_mut::<_SYSTEMTIME>(),
            null_mut::<u16>(),
            ((&raw mut w) as *mut u16),
            ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        );
    } else if (((strcmp(name, c"date".as_ptr().cast_mut()) == 0)
        || (strcmp(name, c"date.long".as_ptr().cast_mut()) == 0))
        || (strcmp(name, c"date.short".as_ptr().cast_mut()) == 0))
    {
        let flags: u32 = ((if (strcmp(name, c"date.long".as_ptr().cast_mut()) == 0) {
            2
        } else {
            1
        }) as u32);
        if (strcmp(name, c"date.short".as_ptr().cast_mut()) == 0) {
            GetDateFormatEx(
                null_mut::<u16>(),
                (0u32),
                null_mut::<_SYSTEMTIME>(),
                wide_ptr!("M/d/yy"),
                ((&raw mut w) as *mut u16),
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                null_mut::<u16>(),
            );
        } else {
            GetDateFormatEx(
                null_mut::<u16>(),
                flags,
                null_mut::<_SYSTEMTIME>(),
                null_mut::<u16>(),
                ((&raw mut w) as *mut u16),
                ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                null_mut::<u16>(),
            );
        }
    } else {
        return null_mut::<i8>();
    }
    if (WideCharToMultiByte(
        (65001u32),
        (0u32),
        ((&raw mut w) as *mut u16),
        (-1i32),
        buf,
        4096,
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        (*(buf).offset(0isize)) = (0 as i8);
    }
    return buf;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Expansion {
    pub s: *mut i8,
    pub n: usize,
    pub cap: usize,
    pub tokens: i32,
    pub macros: *mut Json,
}
unsafe fn append_text(out: *mut Expansion, s: *mut i8, mut n: usize) {
    let limit: usize = ((4u32 * (NOTE_MAX_TEXT as u32)) as usize);
    if (n > (limit - (*out).n)) {
        n = (limit - (*out).n);
        while ((n != 0) && (((((*(s).offset(n as isize)) as u8) as i32) & 192) == 128)) {
            n -= 1;
        }
    }
    let total: usize = ((n + (*out).n) + (1usize));
    if (total > (*out).cap) {
        let mut cap: usize = (if ((*out).cap != 0) {
            (*out).cap
        } else {
            (64usize)
        });
        while (cap < total) {
            cap *= (2usize);
        }
        (*out).s = (resize(((*out).s as *mut c_void), cap) as *mut i8);
        (*out).cap = cap;
    }
    memcpy(
        (((*out).s).offset(((*out).n as isize)) as *mut c_void),
        (s as *mut c_void),
        n,
    );
    (*out).n += n;
    (*((*out).s).offset((*out).n as isize)) = (0 as i8);
}

unsafe fn expand_part(
    out: *mut Expansion,
    p: *mut Json,
    level: *mut i8,
    mut s: *mut i8,
    depth: i32,
) {
    let macros: *mut Json = (*out).macros;
    'cycle1: while ((((*s) as i32) != 0) && ((*out).n < ((4u32 * (NOTE_MAX_TEXT as u32)) as usize)))
    {
        let from: *mut i8 = strchr(s, 37);
        if ((from).is_null() || ((*out).tokens >= 4096)) {
            append_text(out, s, strlen(s));
            return;
        }
        append_text(out, s, ((from).offset_from(s) as usize));
        let mut end: *mut i8 = (from).offset((1isize));
        while (((end).offset_from(from) <= (255isize))
            && ((macro_char((*end), (end == (from).offset((1isize)))) as i32) != 0))
        {
            end = (end).add(1);
        }
        if ((end == (from).offset((1isize))) || (((*end) as i32) != 37)) {
            append_text(out, c"%".as_ptr().cast_mut(), (1usize));
            s = (from).offset((1isize));
            {
                continue 'cycle1;
            }
        }
        (*out).tokens += 1;
        let mut name: [i8; 256] = [0; 256];
        let mut buf: [i8; 4096] = [0; 4096];
        let n: usize = (((end).offset_from(from) - (1isize)) as usize);
        memcpy(
            (((&raw mut name) as *mut i8) as *mut c_void),
            ((from).offset((1isize)) as *mut c_void),
            n,
        );
        (*((&raw mut name) as *mut i8).offset(n as isize)) = (0 as i8);
        let mut custom: *mut Json = null_mut::<Json>();
        {
            let mut i: i32 = 0;
            'cycle3: while (i < count(macros)) {
                if is(
                    at(macros, i),
                    c"name".as_ptr().cast_mut(),
                    ((&raw mut name) as *mut i8),
                ) {
                    custom = at(macros, i);
                    break 'cycle3;
                }
                i += 1;
            }
        }
        if (!(custom).is_null() && (depth < 4)) {
            expand_part(
                out,
                p,
                level,
                text(custom, c"value".as_ptr().cast_mut()),
                (depth + 1),
            );
        } else {
            let value: *mut i8 = (if !(custom).is_null() {
                text(custom, c"value".as_ptr().cast_mut())
            } else {
                builtin_macro(
                    p,
                    level,
                    ((&raw mut name) as *mut i8),
                    ((&raw mut buf) as *mut i8),
                )
            });
            if !(value).is_null() {
                append_text(out, value, strlen(value));
            } else {
                append_text(out, from, (((end).offset_from(from) + (1isize)) as usize));
            }
        }
        s = (end).offset((1isize));
    }
}

#[no_mangle]
pub unsafe extern "C" fn expand_with_macros(
    p: *mut Json,
    level: *mut i8,
    s: *mut i8,
    macros: *mut Json,
) -> *mut i8 {
    let mut out: Expansion = Expansion {
        macros: macros,
        ..zeroed()
    };
    expand_part(
        (&raw mut out),
        p,
        level,
        (if !(s).is_null() {
            s
        } else {
            c"".as_ptr().cast_mut()
        }),
        0,
    );
    if ((out).s).is_null() {
        append_text((&raw mut out), c"".as_ptr().cast_mut(), (0usize));
    }
    return (out).s;
}

#[no_mangle]
pub unsafe extern "C" fn expand_text(p: *mut Json, level: *mut i8, s: *mut i8) -> *mut i8 {
    return expand_with_macros(
        p,
        level,
        s,
        get(settings(p), c"textMacros".as_ptr().cast_mut()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn label_target(p: *mut Json, o: *mut Json) -> *mut Json {
    let ref_: *mut Json = get(o, c"target".as_ptr().cast_mut());
    let mut sets: [*mut i8; 29] = [
        c"walls".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
        c"openings".as_ptr().cast_mut(),
        c"roomTags".as_ptr().cast_mut(),
        c"cadShapes".as_ptr().cast_mut(),
        c"cadBlocks".as_ptr().cast_mut(),
        c"mepRuns".as_ptr().cast_mut(),
        c"stairs".as_ptr().cast_mut(),
        c"beams".as_ptr().cast_mut(),
        c"decks".as_ptr().cast_mut(),
        c"roofPlanes".as_ptr().cast_mut(),
        c"slabs".as_ptr().cast_mut(),
        c"piers".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
        c"cameras".as_ptr().cast_mut(),
        c"ceilingPlanes".as_ptr().cast_mut(),
        c"moldingPolylines".as_ptr().cast_mut(),
        c"dimensions".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"siteFeatures".as_ptr().cast_mut(),
        c"gableLines".as_ptr().cast_mut(),
        c"propertyLines".as_ptr().cast_mut(),
        c"framingMembers".as_ptr().cast_mut(),
        c"framingLines".as_ptr().cast_mut(),
        c"skylights".as_ptr().cast_mut(),
        c"dormers".as_ptr().cast_mut(),
        c"cornerTrims".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 29]>() / size_of::<*mut i8>()) as i32)) {
            {
                if ((((((*text(ref_, c"type".as_ptr().cast_mut())) as i32) != 0)
                    && !is(
                        ref_,
                        c"type".as_ptr().cast_mut(),
                        entity_type((*((&raw mut sets) as *mut *mut i8).offset(i as isize))),
                    ))
                    && !is(
                        ref_,
                        c"type".as_ptr().cast_mut(),
                        (*((&raw mut sets) as *mut *mut i8).offset(i as isize)),
                    ))
                    && !((strcmp(
                        (*((&raw mut sets) as *mut *mut i8).offset(i as isize)),
                        c"mepRuns".as_ptr().cast_mut(),
                    ) == 0)
                        && ((is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"mepRun".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let item: *mut Json = find_id(
                    get(p, (*((&raw mut sets) as *mut *mut i8).offset(i as isize))),
                    id(ref_),
                );
                if !(item).is_null() {
                    return item;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn label_tip(p: *mut Json, o: *mut Json) -> V {
    let item: *mut Json = label_target(p, o);
    let w: *mut Json = host(p, item);
    if !(w).is_null() {
        return along(w, num(item, c"offset".as_ptr().cast_mut()));
    }
    if (!(get(item, c"a".as_ptr().cast_mut())).is_null()
        && !(get(item, c"b".as_ptr().cast_mut())).is_null())
    {
        return mul(
            add(
                pt(item, c"a".as_ptr().cast_mut()),
                pt(item, c"b".as_ptr().cast_mut()),
            ),
            0.5f64,
        );
    }
    if (!(get(item, c"x".as_ptr().cast_mut())).is_null()
        && !(get(item, c"y".as_ptr().cast_mut())).is_null())
    {
        return xy(item);
    }
    if !(get(item, c"at".as_ptr().cast_mut())).is_null() {
        if (p == plan()) {
            {
                let mut i: i32 = 0;
                while (i < ((app).faces).n) {
                    if ((*(((app).faces).room).offset(i as isize)).tag == item) {
                        return (*(((app).faces).room).offset(i as isize)).label;
                    }
                    i += 1;
                }
            }
        }
        return pt(item, c"at".as_ptr().cast_mut());
    }
    return pt(o, c"tip".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn note_text(p: *mut Json, o: *mut Json) -> *mut i8 {
    let mut src: *mut i8 = text(o, c"text".as_ptr().cast_mut());
    let mut label: [i8; 128] = [0; 128];
    if (((*src) == 0)
        && ((is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) as i32) != 0))
    {
        let item: *mut Json = label_target(p, o);
        let ref_: *mut Json = get(o, c"target".as_ptr().cast_mut());
        if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"opening".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            let width: i32 = (clamp(
                round(num(item, c"width".as_ptr().cast_mut())),
                0.0f64,
                100000.0f64,
            ) as i32);
            let height: i32 = (clamp(
                round(num(item, c"height".as_ptr().cast_mut())),
                0.0f64,
                100000.0f64,
            ) as i32);
            snprintf(
                ((&raw mut label) as *mut i8),
                size_of::<[i8; 128]>(),
                c"%d%d%d%d".as_ptr().cast_mut(),
                (width / 12),
                (width % 12),
                (height / 12),
                (height % 12),
            );
            src = ((&raw mut label) as *mut i8);
        } else if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"object".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            src = text(item, c"label".as_ptr().cast_mut());
            if ((*src) == 0) {
                src = text(definition((app).lib, item), c"name".as_ptr().cast_mut());
            }
            if ((*src) == 0) {
                src = c"Object".as_ptr().cast_mut();
            }
        } else if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"room".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            src = room_name((app).lib, p, item);
        } else if (!(item).is_null()
            && ((is(
                ref_,
                c"type".as_ptr().cast_mut(),
                c"wall".as_ptr().cast_mut(),
            ) as i32)
                != 0))
        {
            src = (if (((*text(item, c"name".as_ptr().cast_mut())) as i32) != 0) {
                text(item, c"name".as_ptr().cast_mut())
            } else {
                c"Wall".as_ptr().cast_mut()
            });
        } else {
            src = (if (((*text(item, c"name".as_ptr().cast_mut())) as i32) != 0) {
                text(item, c"name".as_ptr().cast_mut())
            } else {
                text(ref_, c"type".as_ptr().cast_mut())
            });
        }
    }
    return expand_text(p, text(o, c"levelId".as_ptr().cast_mut()), src);
}

unsafe fn wide_note(s: *mut i8) -> *mut u16 {
    let mut n: i32 = MultiByteToWideChar((65001u32), (0u32), s, (-1i32), null_mut::<u16>(), 0);
    if ((n <= 0) || (n > ((4 * NOTE_MAX_TEXT) + 1))) {
        n = 1;
    }
    let buf: *mut u16 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<u16>())) as *mut u16);
    wide(buf, n, s);
    return buf;
}

unsafe fn note_wrap(b: *mut NoteBox, text0: *mut u16, limit: i32) {
    let len: usize = wcslen(text0);
    let capacity: usize = (if ((len + (2usize)) < (NOTE_MAX_LINES as usize)) {
        (len + (2usize))
    } else {
        (NOTE_MAX_LINES as usize)
    });
    (*b).lines =
        (resize(null_mut::<c_void>(), (capacity * size_of::<*mut u16>())) as *mut *mut u16);
    (*b).content = (resize(
        null_mut::<c_void>(),
        (((len + capacity) + (2usize)) * size_of::<u16>()),
    ) as *mut u16);
    let mut out: *mut u16 = (*b).content;
    let mut s: *mut u16 = text0;
    loop {
        let mut end: *mut u16 = wcspbrk(s, wide_ptr!("\r\n"));
        if (end).is_null() {
            end = (text0).offset((len as isize));
        }
        loop {
            {
                let mut n: usize = ((end).offset_from(s) as usize);
                let mut next: usize = n;
                if ((limit > 0) && (n > (limit as usize))) {
                    let mut k: usize = (limit as usize);
                    while ((k > (0usize)) && (iswctype((*(s).offset(k as isize)), (8u16)) == 0)) {
                        k -= 1;
                    }
                    if (k == 0) {
                        k = (limit as usize);
                    }
                    if (((k != 0)
                        && ((((*(s).offset((k - (1usize)) as isize)) as i32) >= 55296)
                            && (((*(s).offset((k - (1usize)) as isize)) as i32) <= 56319)))
                        && ((((*(s).offset(k as isize)) as i32) >= 56320)
                            && (((*(s).offset(k as isize)) as i32) <= 57343)))
                    {
                        k = (if (k > (1usize)) {
                            (k - (1usize))
                        } else {
                            (k + (1usize))
                        });
                    }
                    n = {
                        let value = k;
                        next = value;
                        value
                    };
                    while ((n != 0)
                        && (iswctype((*(s).offset((n - (1usize)) as isize)), (8u16)) != 0))
                    {
                        n -= 1;
                    }
                    while (((s).offset((next as isize)) < end)
                        && (iswctype((*(s).offset(next as isize)), (8u16)) != 0))
                    {
                        next += 1;
                    }
                }
                (*((*b).lines).offset({
                    let place = (&raw mut (*b).n);
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = out;
                memcpy(
                    (out as *mut c_void),
                    (s as *mut c_void),
                    (n * size_of::<u16>()),
                );
                (*(out).offset(n as isize)) = (0u16);
                {
                    let place = (&raw mut out);
                    *place = (*place).offset(((n + (1usize)) as isize));
                    *place
                };
                if (limit == 0) {
                    (*b).width = fmax(
                        (*b).width,
                        (((((if (n != 0) { n } else { (1usize) }) as f64) * (*b).size) * 0.6f64)
                            * (if (((*b).bold as i32) != 0) {
                                1.05f64
                            } else {
                                1.0f64
                            })),
                    );
                }
                if ((*b).n >= NOTE_MAX_LINES) {
                    return;
                }
                {
                    let place = (&raw mut s);
                    *place = (*place).offset((next as isize));
                    *place
                };
            }
            if !(s < end) {
                break;
            }
        }
        if ((*end) == 0) {
            return;
        }
        s = (end).offset((1isize));
        if ((((*end) as i32) == (13u16 as i32)) && (((*s) as i32) == (10u16 as i32))) {
            s = (s).add(1);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn note_box(p: *mut Json, o: *mut Json) -> NoteBox {
    let style: *mut Json = note_style(p, o);
    let mut b: NoteBox = NoteBox {
        size: clamp(
            number(
                o,
                c"size".as_ptr().cast_mut(),
                number(style, c"size".as_ptr().cast_mut(), 6.0f64),
            ),
            0.01f64,
            10000.0f64,
        ),
        angle: num(o, c"angle".as_ptr().cast_mut()),
        at: pt(o, c"at".as_ptr().cast_mut()),
        bold: option(
            o,
            c"bold".as_ptr().cast_mut(),
            flag(style, c"bold".as_ptr().cast_mut()),
        ),
        italic: option(
            o,
            c"italic".as_ptr().cast_mut(),
            flag(style, c"italic".as_ptr().cast_mut()),
        ),
        underline: option(
            o,
            c"underline".as_ptr().cast_mut(),
            flag(style, c"underline".as_ptr().cast_mut()),
        ),
        ink: (if !(get(o, c"color".as_ptr().cast_mut())).is_null() {
            text(o, c"color".as_ptr().cast_mut())
        } else {
            text(style, c"color".as_ptr().cast_mut())
        }),
        fill: (if !(get(o, c"fill".as_ptr().cast_mut())).is_null() {
            text(o, c"fill".as_ptr().cast_mut())
        } else {
            text(style, c"fill".as_ptr().cast_mut())
        }),
        ..zeroed()
    };
    if flag(o, c"rich".as_ptr().cast_mut()) {
        (b).width = fmax(0.0f64, num(o, c"width".as_ptr().cast_mut()));
    }
    let limit: i32 = (if ((b).width > 0.0f64) {
        (clamp(
            floor(((b).width / (0.6f64 * (b).size))),
            1.0f64,
            ((4 * NOTE_MAX_TEXT) as f64),
        ) as i32)
    } else {
        0
    });
    let src: *mut i8 = note_text(p, o);
    let w: *mut u16 = wide_note(src);
    free((src as *mut c_void));
    note_wrap((&raw mut b), w, limit);
    free((w as *mut c_void));
    (b).height = ((((b).n as f64) * (b).size) * 1.2f64);
    (b).left = (if ((is(
        o,
        c"align".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
    ) as i32)
        != 0)
    {
        ((-(b).width) * 0.5f64)
    } else {
        (if ((is(
            o,
            c"align".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        {
            (-(b).width)
        } else {
            0.0f64
        })
    });
    return b;
}

#[no_mangle]
pub unsafe extern "C" fn free_note_box(b: *mut NoteBox) {
    free(((*b).content as *mut c_void));
    free(((*b).lines as *mut c_void));
    (*b) = zeroed::<NoteBox>();
}

#[no_mangle]
pub unsafe extern "C" fn note_location(b: *mut NoteBox, x: f64, y: f64) -> V {
    return add((*b).at, rotate(v(x, y), (*b).angle));
}

#[no_mangle]
pub unsafe extern "C" fn note_leader(b: *mut NoteBox, toward: V) -> V {
    let l: V = note_location(b, ((*b).left - ((*b).size * 0.3f64)), ((*b).size * 0.6f64));
    let r: V = note_location(
        b,
        (((*b).left + (*b).width) + ((*b).size * 0.3f64)),
        ((*b).size * 0.6f64),
    );
    return (if (dist(l, toward) <= dist(r, toward)) {
        l
    } else {
        r
    });
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TextChange {
    pub o: *mut Json,
    pub key: *mut i8,
    pub text0: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct NoteSearch {
    pub query: *mut u16,
    pub replacement: *mut u16,
    pub qn: i32,
    pub rn: i32,
    pub match_case: bool,
    pub whole: bool,
    pub replace: bool,
    pub items: *mut TextChange,
    pub budget: usize,
    pub count: i32,
    pub capacity: i32,
    pub found: i32,
    pub failed: bool,
    pub results: *mut PlanTextResults,
    pub owner: *mut Json,
    pub group: *mut i8,
}
unsafe fn word(mut c: u16) -> bool {
    let mut type_: u16 = (0u16);
    return (((c as i32) == (95u16 as i32))
        || ((GetStringTypeW((1u32), (&raw mut c), 1, (&raw mut type_)) != 0)
            && (((type_ as i32) & (256 | 4)) != 0)));
}

unsafe fn replace_field(f: *mut NoteSearch, o: *mut Json, key: *mut i8) -> bool {
    let original: *mut i8 = text(o, key);
    if (((*original) == 0) || (((*f).failed as i32) != 0)) {
        return false;
    }
    let src: *mut u16 = wide_note(original);
    let n: usize = wcslen(src);
    let mut pos: usize = (0usize);
    let mut taken: usize = (0usize);
    let mut len: usize = (0usize);
    if (((n == 0) && (((*original) as i32) != 0)) && (((*f).replace as i32) != 0)) {
        (*f).failed = true;
        free((src as *mut c_void));
        return false;
    }
    let mut out: *mut u16 = null_mut::<u16>();
    let mut hit: bool = false;
    let before: i32 = (*f).found;
    let matched: usize = ((*f).qn as usize);
    'cycle1: while ((pos + matched) <= n) {
        let k: i32 = FindStringOrdinal(
            (4194304u32),
            (src).offset((pos as isize)),
            ((n - pos) as i32),
            (*f).query,
            (*f).qn,
            (!(*f).match_case as i32),
        );
        if (k < 0) {
            break 'cycle1;
        }
        pos += (k as usize);
        if ((((*f).whole as i32) != 0)
            && (((pos != 0) && ((word((*(src).offset((pos - (1usize)) as isize))) as i32) != 0))
                || ((word((*(src).offset((pos + matched) as isize))) as i32) != 0)))
        {
            pos += 1;
            {
                continue 'cycle1;
            }
        }
        hit = true;
        (*f).found += 1;
        if (*f).replace {
            if ((((len + pos) - taken) + ((*f).rn as usize)) > (NOTE_MAX_TEXT as usize)) {
                (*f).failed = true;
                break 'cycle1;
            }
            if (out).is_null() {
                out = (resize(
                    null_mut::<c_void>(),
                    (((NOTE_MAX_TEXT as usize) + (1usize)) * size_of::<u16>()),
                ) as *mut u16);
            }
            memcpy(
                ((out).offset((len as isize)) as *mut c_void),
                ((src).offset((taken as isize)) as *mut c_void),
                ((pos - taken) * size_of::<u16>()),
            );
            len += (pos - taken);
            memcpy(
                ((out).offset((len as isize)) as *mut c_void),
                ((*f).replacement as *mut c_void),
                (((*f).rn as usize) * size_of::<u16>()),
            );
            len += ((*f).rn as usize);
        }
        pos += matched;
        taken = pos;
    }
    if (!(out).is_null() && !(*f).failed) {
        if (((len + n) - taken) > (NOTE_MAX_TEXT as usize)) {
            (*f).failed = true;
        } else {
            memcpy(
                ((out).offset((len as isize)) as *mut c_void),
                ((src).offset((taken as isize)) as *mut c_void),
                (((n - taken) + (1usize)) * size_of::<u16>()),
            );
            let bytes: i32 = WideCharToMultiByte(
                (65001u32),
                (128u32),
                out,
                (-1i32),
                null_mut::<i8>(),
                0,
                null_mut::<i8>(),
                null_mut::<i32>(),
            );
            if ((bytes == 0) || ((*f).budget < ((bytes as usize) + size_of::<TextChange>()))) {
                (*f).failed = true;
            } else {
                (*f).budget -= ((bytes as usize) + size_of::<TextChange>());
                let value: *mut i8 = (resize(null_mut::<c_void>(), (bytes as usize)) as *mut i8);
                WideCharToMultiByte(
                    (65001u32),
                    (128u32),
                    out,
                    (-1i32),
                    value,
                    bytes,
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                );
                if ((*f).count >= (*f).capacity) {
                    (*f).capacity = (if ((*f).capacity != 0) {
                        ((*f).capacity * 2)
                    } else {
                        64
                    });
                    (*f).items = (resize(
                        ((*f).items as *mut c_void),
                        (((*f).capacity as usize) * size_of::<TextChange>()),
                    ) as *mut TextChange);
                }
                (*((*f).items).offset({
                    let place = (&raw mut (*f).count);
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = TextChange {
                    o: o,
                    key: key,
                    text0: value,
                };
            }
        }
    }
    free((out as *mut c_void));
    free((src as *mut c_void));
    if (((hit as i32) != 0) && !((*f).results).is_null()) {
        let index: i32 = {
            let place = (&raw mut (*(*f).results).fields);
            let old = *place;
            *place += 1;
            old
        };
        if (index < ((size_of::<[PlanTextMatch; 200]>() / size_of::<PlanTextMatch>()) as i32)) {
            (*((&raw mut (*(*f).results).entries) as *mut PlanTextMatch).offset(index as isize)) =
                PlanTextMatch {
                    item: (*f).owner,
                    group: (*f).group,
                    field: key,
                    value: original,
                    occurrences: ((*f).found - before),
                };
        }
    }
    return hit;
}

unsafe fn finish_replacements(f: *mut NoteSearch) -> i32 {
    {
        let mut i: i32 = 0;
        while (i < (*f).count) {
            {
                let t: *mut TextChange = ((*f).items).offset((i as isize));
                if !(*f).failed {
                    setstr((*t).o, (*t).key, (*t).text0);
                }
                free(((*t).text0 as *mut c_void));
            }
            i += 1;
        }
    }
    free(((*f).query as *mut c_void));
    free(((*f).replacement as *mut c_void));
    free(((*f).items as *mut c_void));
    return (if (((*f).failed as i32) != 0) {
        (-1i32)
    } else {
        (*f).found
    });
}

#[no_mangle]
pub unsafe extern "C" fn rename_macro(
    annotations: *mut Json,
    macros: *mut Json,
    old_name: *mut i8,
    new_name: *mut i8,
) -> bool {
    if (!valid_macro(old_name) || !valid_macro(new_name)) {
        return false;
    }
    if (strcmp(old_name, new_name) == 0) {
        return true;
    }
    let mut from: [i8; 260] = [0; 260];
    let mut to: [i8; 260] = [0; 260];
    snprintf(
        ((&raw mut from) as *mut i8),
        size_of::<[i8; 260]>(),
        c"%%%s%%".as_ptr().cast_mut(),
        old_name,
    );
    snprintf(
        ((&raw mut to) as *mut i8),
        size_of::<[i8; 260]>(),
        c"%%%s%%".as_ptr().cast_mut(),
        new_name,
    );
    let mut f: NoteSearch = NoteSearch {
        query: wide_note(((&raw mut from) as *mut i8)),
        replacement: wide_note(((&raw mut to) as *mut i8)),
        match_case: true,
        replace: true,
        budget: (((32u32 * 1024u32) * 1024u32) as usize),
        ..zeroed()
    };
    (f).qn = (wcslen((f).query) as i32);
    (f).rn = (wcslen((f).replacement) as i32);
    let mut keys: [*mut i8; 4] = [
        c"text".as_ptr().cast_mut(),
        c"lower".as_ptr().cast_mut(),
        c"tag".as_ptr().cast_mut(),
        c"title".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < count(annotations)) {
            {
                let o: *mut Json = at(annotations, i);
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                        if !(strstr(
                            text(o, (*((&raw mut keys) as *mut *mut i8).offset(j as isize))),
                            ((&raw mut from) as *mut i8),
                        ))
                        .is_null()
                        {
                            replace_field(
                                (&raw mut f),
                                o,
                                (*((&raw mut keys) as *mut *mut i8).offset(j as isize)),
                            );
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
        while (i < count(macros)) {
            if !(strstr(
                text(at(macros, i), c"value".as_ptr().cast_mut()),
                ((&raw mut from) as *mut i8),
            ))
            .is_null()
            {
                replace_field((&raw mut f), at(macros, i), c"value".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    return (finish_replacements((&raw mut f)) >= 0);
}

unsafe fn searched_object_group(group: *mut i8) -> bool {
    static mut skip: [*mut i8; 15] = unsafe {
        [
            c"levels".as_ptr().cast_mut(),
            c"layerSets".as_ptr().cast_mut(),
            c"userLayers".as_ptr().cast_mut(),
            c"textures".as_ptr().cast_mut(),
            c"wallTypes".as_ptr().cast_mut(),
            c"roomTypes".as_ptr().cast_mut(),
            c"renderBackdrops".as_ptr().cast_mut(),
            c"layoutImages".as_ptr().cast_mut(),
            c"cadImports".as_ptr().cast_mut(),
            c"cadData".as_ptr().cast_mut(),
            c"framingOverview".as_ptr().cast_mut(),
            c"layerLocks".as_ptr().cast_mut(),
            c"rendering".as_ptr().cast_mut(),
            c"renderViews".as_ptr().cast_mut(),
            c"layers3d".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 15]>() / size_of::<*mut i8>()) as i32)) {
            if (strcmp(
                group,
                (*((&raw mut skip) as *mut *mut i8).offset(i as isize)),
            ) == 0)
            {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn scan_plan_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    replace: bool,
    select_hits: bool,
    results: *mut PlanTextResults,
) -> i32 {
    if ((*text(params, c"find".as_ptr().cast_mut())) == 0) {
        return 0;
    }
    let mut f: NoteSearch = NoteSearch {
        query: wide_note(text(params, c"find".as_ptr().cast_mut())),
        replacement: wide_note(text(params, c"repl".as_ptr().cast_mut())),
        match_case: flag(params, c"matchCase".as_ptr().cast_mut()),
        whole: flag(params, c"whole".as_ptr().cast_mut()),
        replace: replace,
        budget: (((32u32 * 1024u32) * 1024u32) as usize),
        results: results,
        ..zeroed()
    };
    (f).qn = (wcslen((f).query) as i32);
    (f).rn = (wcslen((f).replacement) as i32);
    if (((f).qn == 0)
        || ((((replace as i32) != 0) && ((f).rn == 0))
            && (((*text(params, c"repl".as_ptr().cast_mut())) as i32) != 0)))
    {
        free(((f).query as *mut c_void));
        free(((f).replacement as *mut c_void));
        return (if ((f).qn == 0) { 0 } else { (-1i32) });
    }
    if select_hits {
        select_one(null_mut::<Json>());
    }
    let names: bool = flag(params, c"names".as_ptr().cast_mut());
    let mut fields: [*mut i8; 9] = [
        c"text".as_ptr().cast_mut(),
        c"label".as_ptr().cast_mut(),
        c"name".as_ptr().cast_mut(),
        c"title".as_ptr().cast_mut(),
        c"note".as_ptr().cast_mut(),
        c"notes".as_ptr().cast_mut(),
        c"caption".as_ptr().cast_mut(),
        c"description".as_ptr().cast_mut(),
        c"comment".as_ptr().cast_mut(),
    ];
    {
        let mut index: i32 = 0;
        'cycle1: while (index < count(p)) {
            {
                let list: *mut Json = at(p, index);
                if (((*list).kind != ARRAY) || ((*list).key).is_null()) {
                    {
                        index += 1;
                        continue 'cycle1;
                    }
                }
                let group: *mut i8 = (*list).key;
                let dims: bool = (strcmp(group, c"dimensions".as_ptr().cast_mut()) == 0);
                let notes: bool = (strcmp(group, c"annotations".as_ptr().cast_mut()) == 0);
                if ((!dims && !notes) && (!names || !searched_object_group(group))) {
                    {
                        index += 1;
                        continue 'cycle1;
                    }
                }
                let drawn: bool = ((((select_hits as i32) != 0)
                    && ((entity_collection(group) as i32) != 0))
                    && !(strcmp(group, c"cadBlockDefs".as_ptr().cast_mut()) == 0));
                (f).group = group;
                {
                    let mut i: i32 = 0;
                    'cycle2: while (i < count(list)) {
                        {
                            let o: *mut Json = at(list, i);
                            if (((o).is_null() || ((*o).kind != OBJECT))
                                || ((!notes && !dims) && ((*id(o)) == 0)))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let global: bool = (((*text(o, c"levelId".as_ptr().cast_mut())) == 0)
                                || ((is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"north".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0));
                            if ((!(level).is_null() && !global)
                                && !is(o, c"levelId".as_ptr().cast_mut(), level))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            (f).owner = o;
                            let mut hit: bool = false;
                            if names {
                                {
                                    let mut j: i32 = 0;
                                    while (j
                                        < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>())
                                            as i32))
                                    {
                                        {
                                            let place = (&raw mut hit);
                                            *place = ((((*place) as i32)
                                                | (replace_field(
                                                    (&raw mut f),
                                                    o,
                                                    (*((&raw mut fields) as *mut *mut i8)
                                                        .offset(j as isize)),
                                                )
                                                    as i32))
                                                != 0);
                                            *place
                                        };
                                        j += 1;
                                    }
                                }
                            } else if notes {
                                hit = replace_field((&raw mut f), o, c"text".as_ptr().cast_mut());
                                if is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"note-schedule".as_ptr().cast_mut(),
                                ) {
                                    {
                                        let place = (&raw mut hit);
                                        *place = ((((*place) as i32)
                                            | (replace_field(
                                                (&raw mut f),
                                                o,
                                                c"title".as_ptr().cast_mut(),
                                            )
                                                as i32))
                                            != 0);
                                        *place
                                    };
                                }
                            }
                            if dims {
                                {
                                    let place = (&raw mut hit);
                                    *place = ((((*place) as i32)
                                        | (replace_field(
                                            (&raw mut f),
                                            o,
                                            c"textOverride".as_ptr().cast_mut(),
                                        ) as i32))
                                        != 0);
                                    *place
                                };
                                let exts: *mut Json = get(o, c"exts".as_ptr().cast_mut());
                                {
                                    let mut j: i32 = 0;
                                    while (j < count(exts)) {
                                        {
                                            let seg: *mut Json =
                                                get(at(exts, j), c"seg".as_ptr().cast_mut());
                                            {
                                                let place = (&raw mut hit);
                                                *place = ((((*place) as i32)
                                                    | (replace_field(
                                                        (&raw mut f),
                                                        seg,
                                                        c"lead".as_ptr().cast_mut(),
                                                    )
                                                        as i32))
                                                    != 0);
                                                *place
                                            };
                                            {
                                                let place = (&raw mut hit);
                                                *place = ((((*place) as i32)
                                                    | (replace_field(
                                                        (&raw mut f),
                                                        seg,
                                                        c"trail".as_ptr().cast_mut(),
                                                    )
                                                        as i32))
                                                    != 0);
                                                *place
                                            };
                                        }
                                        j += 1;
                                    }
                                }
                            } else if notes {
                                if (((is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"callout".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0)
                                    || ((is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"marker".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0))
                                {
                                    {
                                        let place = (&raw mut hit);
                                        *place = ((((*place) as i32)
                                            | (replace_field(
                                                (&raw mut f),
                                                o,
                                                c"lower".as_ptr().cast_mut(),
                                            )
                                                as i32))
                                            != 0);
                                        *place
                                    };
                                } else if is(
                                    o,
                                    c"kind".as_ptr().cast_mut(),
                                    c"cloud".as_ptr().cast_mut(),
                                ) {
                                    {
                                        let place = (&raw mut hit);
                                        *place = ((((*place) as i32)
                                            | (replace_field(
                                                (&raw mut f),
                                                o,
                                                c"tag".as_ptr().cast_mut(),
                                            )
                                                as i32))
                                            != 0);
                                        *place
                                    };
                                }
                            }
                            if ((((((hit as i32) != 0) && ((drawn as i32) != 0))
                                && (((global as i32) != 0) || ((here(o) as i32) != 0)))
                                && ((app).others_count
                                    < ((size_of::<[*mut Json; 4095]>() / size_of::<*mut Json>())
                                        as i32)))
                                && !item_locked(o))
                            {
                                if ((app).sel).is_null() {
                                    select_one(o);
                                } else {
                                    (*((&raw mut (app).others) as *mut *mut Json).offset({
                                        let place = (&raw mut (app).others_count);
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = o;
                                }
                            }
                            if (f).failed {
                                break 'cycle2;
                            }
                        }
                        i += 1;
                    }
                }
                if (f).failed {
                    break 'cycle1;
                }
            }
            index += 1;
        }
    }
    return finish_replacements((&raw mut f));
}

#[no_mangle]
pub unsafe extern "C" fn find_plan_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    results: *mut PlanTextResults,
) -> i32 {
    (*results).fields = 0;
    return scan_plan_text(p, params, level, false, false, results);
}

#[no_mangle]
pub unsafe extern "C" fn replace_text(
    p: *mut Json,
    params: *mut Json,
    level: *mut i8,
    replace: bool,
    select_hits: bool,
) -> i32 {
    return scan_plan_text(
        p,
        params,
        level,
        replace,
        select_hits,
        null_mut::<PlanTextResults>(),
    );
}

unsafe fn use_(s: *mut i8, fallback: *mut i8) -> *mut i8 {
    return (if (((*s) as i32) != 0) { s } else { fallback });
}

unsafe fn make_annotation(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
    draft: bool,
) -> *mut Json {
    let p: *mut Json = plan();
    let cfg: *mut Json = get(settings(p), c"textDefaults".as_ptr().cast_mut());
    let st: *mut Json = note_style(p, null_mut::<Json>());
    let size: f64 = number(
        st,
        c"size".as_ptr().cast_mut(),
        number(cfg, c"size".as_ptr().cast_mut(), 6.0f64),
    );
    let kind: *mut i8 = (if (cmd == NOTE_LABEL) {
        c"label".as_ptr().cast_mut()
    } else {
        (if (cmd == NOTE_NORTH) {
            c"north".as_ptr().cast_mut()
        } else {
            (if (cmd == NOTE_CLOUD) {
                c"cloud".as_ptr().cast_mut()
            } else {
                (if (cmd == ARROW) {
                    c"arrow".as_ptr().cast_mut()
                } else {
                    (if ((cmd == NOTE_MARK) || (cmd == NOTE_POINT)) {
                        c"marker".as_ptr().cast_mut()
                    } else {
                        (if (cmd == NOTE_LIST) {
                            c"note-schedule".as_ptr().cast_mut()
                        } else {
                            (if (cmd == NOTE_FLAG) {
                                c"note".as_ptr().cast_mut()
                            } else {
                                (if (cmd == NOTE_CALLOUT) {
                                    c"callout".as_ptr().cast_mut()
                                } else {
                                    c"text".as_ptr().cast_mut()
                                })
                            })
                        })
                    })
                })
            })
        })
    });
    let mut o: *mut Json = null_mut::<Json>();
    if ((cmd == NOTE_LABEL) && ((target).is_null() || ((*id(target)) == 0))) {
        return null_mut::<Json>();
    }
    if (!draft && (cmd == NOTE_NORTH)) {
        let list: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while (i < count(list)) {
                if is(
                    at(list, i),
                    c"kind".as_ptr().cast_mut(),
                    c"north".as_ptr().cast_mut(),
                ) {
                    o = at(list, i);
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
    if (((cmd == NOTE_CLOUD) && (count(pts) < 3)) || ((cmd == ARROW) && (count(pts) < 2))) {
        return null_mut::<Json>();
    }
    if draft {
        o = node(OBJECT);
        setstr(o, c"id".as_ptr().cast_mut(), c"preview".as_ptr().cast_mut());
        setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    } else if (o).is_null() {
        o = create(p, c"annotations".as_ptr().cast_mut(), level_id());
    }
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    if ((cmd == NOTE_CLOUD) || (cmd == ARROW)) {
        put(o, c"pts".as_ptr().cast_mut(), copy(pts));
        if (cmd == NOTE_CLOUD) {
            setnum(
                o,
                c"arc".as_ptr().cast_mut(),
                number(cfg, c"cloudArc".as_ptr().cast_mut(), 15.0f64),
            );
        } else {
            setstr(
                o,
                c"head".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"arrow".as_ptr().cast_mut()),
                    c"arrow".as_ptr().cast_mut(),
                ),
            );
            setnum(
                o,
                c"size".as_ptr().cast_mut(),
                fmax(6.0f64, (size * 1.4f64)),
            );
        }
        return o;
    }
    setpt(o, c"at".as_ptr().cast_mut(), a);
    setnum(o, c"size".as_ptr().cast_mut(), size);
    if (cmd == NOTE_NORTH) {
        setnum(
            o,
            c"size".as_ptr().cast_mut(),
            number(cfg, c"northSize".as_ptr().cast_mut(), 48.0f64),
        );
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            use_(
                text(cfg, c"northStyle".as_ptr().cast_mut()),
                c"classic".as_ptr().cast_mut(),
            ),
        );
        if ((dist(a, b) * fmax(0.05f64, tool_zoom())) > 6.0f64) {
            let step: f64 = ((if ((((app).drag_shift as i32) != 0) || ((keydown(16) as i32) != 0)) {
                1
            } else {
                5
            }) as f64);
            let angle: f64 =
                ((atan2(((b).x - (a).x), ((a).y - (b).y)) * 180.0f64) / 3.141592653589793f64);
            setnum(
                (if ((draft as i32) != 0) {
                    o
                } else {
                    settings(p)
                }),
                (if ((draft as i32) != 0) {
                    c"_north".as_ptr().cast_mut()
                } else {
                    c"northAngle".as_ptr().cast_mut()
                }),
                fmod(
                    (360.0f64 + (floor(((angle / step) + 0.5f64)) * step)),
                    360.0f64,
                ),
            );
        }
    } else if ((cmd == NOTE_MARK) || (cmd == NOTE_POINT)) {
        setstr(
            o,
            c"style".as_ptr().cast_mut(),
            (if (cmd == NOTE_POINT) {
                c"point".as_ptr().cast_mut()
            } else {
                use_(
                    text(cfg, c"markerStyle".as_ptr().cast_mut()),
                    c"point".as_ptr().cast_mut(),
                )
            }),
        );
        setnum(
            o,
            c"size".as_ptr().cast_mut(),
            ((if (cmd == NOTE_POINT) { 8 } else { 12 }) as f64),
        );
    } else if (cmd == NOTE_LIST) {
        setstr(
            o,
            c"title".as_ptr().cast_mut(),
            c"Notes".as_ptr().cast_mut(),
        );
    } else if (((cmd == NOTE_CALLOUT) || (cmd == NOTE_FLAG)) || (cmd == NOTE_LABEL)) {
        setpt(o, c"at".as_ptr().cast_mut(), b);
        setpt(o, c"tip".as_ptr().cast_mut(), a);
        if (cmd == NOTE_CALLOUT) {
            setstr(
                o,
                c"shape".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"calloutShape".as_ptr().cast_mut()),
                    c"circle".as_ptr().cast_mut(),
                ),
            );
            setstr(
                o,
                c"arrow".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"arrow".as_ptr().cast_mut()),
                    c"arrow".as_ptr().cast_mut(),
                ),
            );
        } else if (cmd == NOTE_FLAG) {
            setstr(o, c"type".as_ptr().cast_mut(), id(at(note_types(p), 0)));
        } else {
            let ref_: *mut Json = put(o, c"target".as_ptr().cast_mut(), node(OBJECT));
            setstr(
                ref_,
                c"type".as_ptr().cast_mut(),
                entity_type(
                    (if ((automatic_room(target) as i32) != 0) {
                        c"roomTags".as_ptr().cast_mut()
                    } else {
                        entity_group(p, target)
                    }),
                ),
            );
            setstr(ref_, c"id".as_ptr().cast_mut(), id(target));
            setstr(
                o,
                c"arrow".as_ptr().cast_mut(),
                use_(
                    text(cfg, c"arrow".as_ptr().cast_mut()),
                    c"arrow".as_ptr().cast_mut(),
                ),
            );
        }
    } else {
        setstr(o, c"style".as_ptr().cast_mut(), id(st));
        setstr(
            o,
            c"align".as_ptr().cast_mut(),
            use_(
                text(cfg, c"align".as_ptr().cast_mut()),
                c"left".as_ptr().cast_mut(),
            ),
        );
        setstr(o, c"text".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
        if (cmd == NOTE_RICH) {
            setbool(o, c"rich".as_ptr().cast_mut(), true);
            setnum(
                o,
                c"width".as_ptr().cast_mut(),
                (if (fabs(((a).x - (b).x)) > 2.0f64) {
                    fabs(((a).x - (b).x))
                } else {
                    number(cfg, c"richWidth".as_ptr().cast_mut(), 96.0f64)
                }),
            );
            setpt(
                o,
                c"at".as_ptr().cast_mut(),
                v(fmin((a).x, (b).x), fmin((a).y, (b).y)),
            );
        } else if ((cmd == NOTE_LEADER) && (count(pts) > 1)) {
            setbool(o, c"rich".as_ptr().cast_mut(), true);
            let tip: V = xy(at(pts, 0));
            let end: V = xy(at(pts, (count(pts) - 1)));
            setpt(
                o,
                c"at".as_ptr().cast_mut(),
                sub(end, v(0.0f64, (size * 0.6f64))),
            );
            setstr(
                o,
                c"align".as_ptr().cast_mut(),
                (if (fabs(((end).x - (tip).x)) < (0.3f64 * fabs(((end).y - (tip).y)))) {
                    c"center".as_ptr().cast_mut()
                } else {
                    (if ((end).x >= (tip).x) {
                        c"left".as_ptr().cast_mut()
                    } else {
                        c"right".as_ptr().cast_mut()
                    })
                }),
            );
            let path0: *mut Json = node(ARRAY);
            {
                let mut i: i32 = (count(pts) - 2);
                while (i >= 0) {
                    if (dist(xy(at(pts, i)), end) > 0.5f64) {
                        push(path0, copy(at(pts, i)));
                    }
                    i -= 1;
                }
            }
            if (count(path0) != 0) {
                let leader: *mut Json = push(
                    ensure(o, c"leaders".as_ptr().cast_mut(), ARRAY),
                    node(OBJECT),
                );
                put(leader, c"pts".as_ptr().cast_mut(), path0);
                setstr(
                    leader,
                    c"head".as_ptr().cast_mut(),
                    use_(
                        text(cfg, c"arrow".as_ptr().cast_mut()),
                        c"arrow".as_ptr().cast_mut(),
                    ),
                );
            } else {
                drop(path0);
            }
        }
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn new_annotation(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
) -> *mut Json {
    return make_annotation(cmd, a, b, pts, target, false);
}

#[no_mangle]
pub unsafe extern "C" fn note_example(
    cmd: i32,
    a: V,
    b: V,
    pts: *mut Json,
    target: *mut Json,
) -> *mut Json {
    return make_annotation(cmd, a, b, pts, target, true);
}
