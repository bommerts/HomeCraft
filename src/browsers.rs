use crate::*;
const ROOT_IDS: [*mut i8; 2] = [c"core".as_ptr().cast_mut(), c"user".as_ptr().cast_mut()];
const root_names: &[*mut i8; 2] = &[
    c"Core Catalogs".as_ptr().cast_mut(),
    c"User Catalog".as_ptr().cast_mut(),
];
const SOURCE_PREFIX: [*mut i8; 5] = [
    c"obj".as_ptr().cast_mut(),
    c"open".as_ptr().cast_mut(),
    c"mat".as_ptr().cast_mut(),
    c"mat".as_ptr().cast_mut(),
    c"mat".as_ptr().cast_mut(),
];
unsafe fn asset_name(item: *mut Json, source: i32) -> *mut i8 {
    return text(
        item,
        if source == LIB_STYLE {
            c"label".as_ptr().cast_mut()
        } else {
            c"name".as_ptr().cast_mut()
        },
    );
}

fn asset_kind(item: PlanRef<'_>, source: i32) -> *mut i8 {
    if source == LIB_OBJECT {
        return c"object".as_ptr().cast_mut();
    }
    if source >= LIB_MATERIAL {
        return c"material".as_ptr().cast_mut();
    }
    return if (item.is(c"kind", c"door") as i32) != 0 {
        c"door".as_ptr().cast_mut()
    } else {
        (if (item.is(c"kind", c"window") as i32) != 0 {
            c"window".as_ptr().cast_mut()
        } else {
            c"doorway opening".as_ptr().cast_mut()
        })
    };
}

// Paths are stored as stable keys. Keep presentation labels out of preferences.

unsafe fn clean_category(mut raw: *mut i8, out: *mut i8) {
    let mut n: usize = 0usize;
    while ((*raw as i32) != 0 && n < 766usize) {
        if (*raw as i32) == 47 {
            while n != 0 && (*out.offset((n - 1usize) as isize) as i32) == 32 {
                n -= 1;
            }
            if n != 0 && (*out.offset((n - 1usize) as isize) as i32) != 47 {
                (*out.offset({
                    let old = n;
                    n += 1;
                    old
                } as isize)) = 47 as i8;
            }
        } else if (*raw as i32) != 32
            || (n != 0 && (*out.offset((n - 1usize) as isize) as i32) != 47)
        {
            (*out.offset({
                let old = n;
                n += 1;
                old
            } as isize)) = *raw;
        }
        raw = raw.add(1);
    }
    while n != 0
        && ((*out.offset((n - 1usize) as isize) as i32) == 32
            || (*out.offset((n - 1usize) as isize) as i32) == 47)
    {
        n -= 1;
    }
    (*out.offset(n as isize)) = 0 as i8;
}

#[no_mangle]
pub unsafe extern "C" fn library_path(item: *mut Json, mut source: i32, path: *mut i8) -> bool {
    if item.is_null() || source < 0 || source > LIB_USER {
        return false;
    }
    let mut cat: [i8; 768] = [0; 768];
    let mut head: [i8; 768] = [0; 768];
    clean_category(
        text(item, c"category".as_ptr().cast_mut()),
        &raw mut cat as *mut i8,
    );
    snprintf(
        &raw mut head as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s".as_ptr().cast_mut(),
        &raw mut cat as *mut i8,
    );
    let slash: *mut i8 = strchr(&raw mut head as *mut i8, 47);
    if !slash.is_null() {
        (*slash) = 0 as i8;
    }
    let tail: *mut i8 = (&raw mut cat as *mut i8).offset(strlen(&raw mut head as *mut i8) as isize);
    let mut part: *mut i8 = null_mut::<i8>();
    let mut rest: *mut i8 = &raw mut cat as *mut i8;
    if source == LIB_OBJECT {
        let mut architectural: [*mut i8; 6] = [
            c"Cabinets".as_ptr().cast_mut(),
            c"Electrical".as_ptr().cast_mut(),
            c"Fireplaces".as_ptr().cast_mut(),
            c"Structure".as_ptr().cast_mut(),
            c"Mechanical".as_ptr().cast_mut(),
            c"Stairs".as_ptr().cast_mut(),
        ];
        let mut interior: [*mut i8; 4] = [
            c"Appliances".as_ptr().cast_mut(),
            c"Furniture".as_ptr().cast_mut(),
            c"Lighting".as_ptr().cast_mut(),
            c"Decor".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                if strcmp(&raw mut head as *mut i8, architectural[i as usize]) == 0 {
                    part = c"Architectural".as_ptr().cast_mut();
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                if strcmp(&raw mut head as *mut i8, interior[i as usize]) == 0 {
                    part = c"Interiors".as_ptr().cast_mut();
                }
                i += 1;
            }
        }
        if strcmp(&raw mut head as *mut i8, c"Plumbing".as_ptr().cast_mut()) == 0 {
            part = c"Interiors/Bath and Kitchen Fixtures".as_ptr().cast_mut();
            rest = tail;
        }
        if strcmp(&raw mut head as *mut i8, c"Plants".as_ptr().cast_mut()) == 0
            || strcmp(&raw mut head as *mut i8, c"Outdoor".as_ptr().cast_mut()) == 0
        {
            part = c"Exteriors".as_ptr().cast_mut();
        }
        if strcmp(&raw mut head as *mut i8, c"Shapes".as_ptr().cast_mut()) == 0 {
            part = c"Shapes".as_ptr().cast_mut();
            rest = tail;
        }
        if part.is_null() {
            part = c"Other".as_ptr().cast_mut();
            if (*rest) == 0 {
                rest = c"Other".as_ptr().cast_mut();
            }
        }
    } else if source == LIB_STYLE {
        if strcmp(&raw mut head as *mut i8, c"Windows".as_ptr().cast_mut()) == 0
            || strcmp(&raw mut head as *mut i8, c"Doors".as_ptr().cast_mut()) == 0
        {
            part = c"Architectural".as_ptr().cast_mut();
        } else if strcmp(&raw mut head as *mut i8, c"Openings".as_ptr().cast_mut()) == 0
            || (is(
                item,
                c"kind".as_ptr().cast_mut(),
                c"opening".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            part = c"Architectural/Doorways".as_ptr().cast_mut();
            rest = tail;
        } else {
            part = if (is(
                item,
                c"kind".as_ptr().cast_mut(),
                c"window".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Architectural/Windows".as_ptr().cast_mut()
            } else {
                c"Architectural/Doors".as_ptr().cast_mut()
            };
        }
    } else {
        part = c"Materials".as_ptr().cast_mut();
        if strcmp(
            &raw mut head as *mut i8,
            c"My Materials".as_ptr().cast_mut(),
        ) == 0
        {
            source = LIB_USER;
            rest = tail;
        } else if source >= LIB_CUSTOM && (*text(item, c"folder".as_ptr().cast_mut()) as i32) != 0 {
            clean_category(
                text(item, c"folder".as_ptr().cast_mut()),
                &raw mut cat as *mut i8,
            );
            rest = &raw mut cat as *mut i8;
        } else if source >= LIB_CUSTOM && (*rest) == 0 {
            rest = c"".as_ptr().cast_mut();
        } else if (*rest) == 0 {
            rest = c"Other".as_ptr().cast_mut();
        }
    }
    let n: i32 = snprintf(
        path,
        1024usize,
        c"%s/%s%s%s".as_ptr().cast_mut(),
        ROOT_IDS[((source >= LIB_CUSTOM) as i32) as usize],
        part,
        if (*rest as i32) != 0 && (*rest as i32) != 47 {
            c"/".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        rest,
    );
    return n > 0 && n < 1024;
}

unsafe fn contains(s: *mut u16, word: *mut u16) -> bool {
    return ((*word) == 0
        || ((*s as i32) != 0
            && FindNLSStringEx(
                wide_ptr!(""),
                (4194304 | 1) as u32,
                s,
                -1i32,
                word,
                -1i32,
                null_mut::<i32>(),
                null_mut::<_nlsversioninfo>(),
                null_mut::<c_void>(),
                0i64,
            ) >= 0));
}

unsafe fn clean_path_term(term: *mut u16) {
    let mut n: usize = 0usize;
    {
        let mut i: i32 = 0;
        while (*term.offset(i as isize)) != 0 {
            {
                if (*term.offset(i as isize) as i32) == (47u16 as i32) {
                    while n != 0 && iswctype(*term.offset((n - 1usize) as isize), 8u16) != 0 {
                        n -= 1;
                    }
                    (*term.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = 47u16;
                } else if iswctype(*term.offset(i as isize), 8u16) == 0
                    || (n != 0 && (*term.offset((n - 1usize) as isize) as i32) != (47u16 as i32))
                {
                    (*term.offset({
                        let old = n;
                        n += 1;
                        old
                    } as isize)) = *term.offset(i as isize);
                }
            }
            i += 1;
        }
    }
    while n != 0 && iswctype(*term.offset((n - 1usize) as isize), 8u16) != 0 {
        n -= 1;
    }
    (*term.offset(n as isize)) = 0u16;
}

#[no_mangle]
pub unsafe extern "C" fn library_match(
    item: *mut Json,
    source: i32,
    path: *mut i8,
    mut query: *mut u16,
) -> bool {
    if query.is_null() || (*query) == 0 {
        return true;
    }
    if item.is_null() || path.is_null() || source < 0 || source > LIB_USER {
        return false;
    }
    let mut hay: [u16; 4096] = [0; 4096];
    let mut folder: [u16; 1536] = [0; 1536];
    let mut term: [u16; 512] = [0; 512];
    let mut data: [i8; 4096] = [0; 4096];
    let sub: *mut i8 = strchr(path, 47);
    snprintf(
        &raw mut data as *mut i8,
        size_of::<[i8; 4096]>(),
        c"%s%s".as_ptr().cast_mut(),
        root_names[((strncmp(path, c"user".as_ptr().cast_mut(), 4usize) == 0) as i32) as usize],
        if !sub.is_null() {
            sub
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    wide(
        &raw mut folder as *mut u16,
        ((size_of::<[u16; 1536]>() / size_of::<u16>()) as i32),
        &raw mut data as *mut i8,
    );
    let mut code: [i8; 80] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if source == LIB_STYLE {
        opening_size(
            plan(),
            get(item, c"defaults".as_ptr().cast_mut()),
            &raw mut code as *mut i8,
        );
    }
    snprintf(
        &raw mut data as *mut i8,
        size_of::<[i8; 4096]>(),
        c"%s %s %s %s %s %s %s".as_ptr().cast_mut(),
        asset_name(item, source),
        if !sub.is_null() {
            sub.offset(1isize)
        } else {
            path
        },
        asset_kind(PlanRef::from_raw(item), source),
        id(item),
        &raw mut code as *mut i8,
        text(item, c"collection".as_ptr().cast_mut()),
        text(item, c"creator".as_ptr().cast_mut()),
    );
    let keywords: *mut Json = get(item, c"keywords".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(keywords) {
            {
                let n: usize = strlen(&raw mut data as *mut i8);
                if n + 2usize >= size_of::<[i8; 4096]>() {
                    break 'cycle1;
                }
                snprintf(
                    (&raw mut data as *mut i8).offset(n as isize),
                    size_of::<[i8; 4096]>() - n,
                    c" %s".as_ptr().cast_mut(),
                    str(at(keywords, i)),
                );
            }
            i += 1;
        }
    }
    wide(
        &raw mut hay as *mut u16,
        ((size_of::<[u16; 4096]>() / size_of::<u16>()) as i32),
        &raw mut data as *mut i8,
    );
    {
        let mut i: i32 = 0;
        while hay[i as usize] != 0 {
            if (hay[i as usize] as i32) == (47u16 as i32) {
                hay[i as usize] = 32u16;
            }
            i += 1;
        }
    }
    'cycle3: while (*query) != 0 {
        while iswctype(*query, 8u16) != 0 || (*query as i32) == (59u16 as i32) {
            query = query.add(1);
        }
        if (*query) == 0 {
            break 'cycle3;
        }
        let mut folder_term: bool = false;
        if _wcsnicmp(query, wide_ptr!("path"), 4usize) == 0 {
            let mut q: *mut u16 = query.offset(4isize);
            while iswctype(*q, 8u16) != 0 {
                q = q.add(1);
            }
            if (*q as i32) == (58u16 as i32) {
                folder_term = true;
                query = q.offset(1isize);
                while iswctype(*query, 8u16) != 0 {
                    query = query.add(1);
                }
            }
        }
        let phrase: bool = (*query as i32) == (34u16 as i32);
        if phrase {
            query = query.add(1);
        }
        let mut n: i32 = 0;
        while (*query as i32) != 0
            && (if (phrase as i32) != 0 {
                (((*query as i32) != (34u16 as i32)) as i32)
            } else {
                (((*query as i32) != (59u16 as i32)
                    && ((folder_term as i32) != 0 || iswctype(*query, 8u16) == 0))
                    as i32)
            }) != 0
        {
            if (n >= ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) - 1) {
                return false;
            }
            term[{
                let old = n;
                n += 1;
                old
            } as usize] = *{
                let place = &raw mut query;
                let old = *place;
                *place = (*place).add(1);
                old
            };
        }
        if (phrase as i32) != 0 && (*query as i32) == (34u16 as i32) {
            query = query.add(1);
        }
        term[n as usize] = 0u16;
        if folder_term {
            clean_path_term(&raw mut term as *mut u16);
        }
        if !contains(
            if (folder_term as i32) != 0 {
                (&raw mut folder as *mut u16)
            } else {
                (&raw mut hay as *mut u16)
            },
            &raw mut term as *mut u16,
        ) {
            return false;
        }
    }
    return true;
}

unsafe fn replaceable(source: i32) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let kind: *mut i8 = entity_group(plan(), o);
                if (source < 0 || source == LIB_OBJECT)
                    && strcmp(kind, c"objects".as_ptr().cast_mut()) == 0
                {
                    n += 1;
                }
                if (source < 0 || source == LIB_STYLE)
                    && strcmp(kind, c"openings".as_ptr().cast_mut()) == 0
                {
                    n += 1;
                }
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn assign_object(o: *mut Json, item: *mut Json, level: *mut Json) {
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(item));
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        num(item, c"width".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(item, c"height".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(item, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        if (is(
            item,
            c"mount".as_ptr().cast_mut(),
            c"ceiling".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !level.is_null()
        {
            fmax(
                0.0f64,
                num(level, c"height".as_ptr().cast_mut())
                    - num(item, c"height".as_ptr().cast_mut()),
            )
        } else {
            num(item, c"elevation".as_ptr().cast_mut())
        },
    );
    if !get(item, c"defaultProps".as_ptr().cast_mut()).is_null() {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(item, c"defaultProps".as_ptr().cast_mut())),
        );
    } else {
        unset(o, c"props".as_ptr().cast_mut());
    }
    unset(o, c"label".as_ptr().cast_mut());
}

unsafe fn assign_opening(o: *mut Json, style: *mut Json) {
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        text(style, c"kind".as_ptr().cast_mut()),
    ) {
        let d: *mut Json = get(style, c"defaults".as_ptr().cast_mut());
        setnum(
            o,
            c"height".as_ptr().cast_mut(),
            num(d, c"height".as_ptr().cast_mut()),
        );
        setnum(
            o,
            c"sill".as_ptr().cast_mut(),
            if (is(
                style,
                c"kind".as_ptr().cast_mut(),
                c"door".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                0.0f64
            } else {
                num(d, c"sill".as_ptr().cast_mut())
            },
        );
    }
    setstr(o, c"style".as_ptr().cast_mut(), id(style));
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        text(style, c"kind".as_ptr().cast_mut()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn replace_from_library(item: *mut Json, source: i32) -> i32 {
    if item.is_null() || (*id(item)) == 0 || (source != LIB_STYLE && source != LIB_OBJECT) {
        return 0;
    }
    let p: *mut Json = plan();
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut total: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let group: *mut i8 = entity_group(p, o);
                if source == LIB_STYLE {
                    if !(strcmp(group, c"openings".as_ptr().cast_mut()) == 0) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    assign_opening(o, item);
                } else {
                    if !(strcmp(group, c"objects".as_ptr().cast_mut()) == 0) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let level: *mut Json = find_id(levels, text(o, c"levelId".as_ptr().cast_mut()));
                    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
                    let normal: V = v(-sin(angle), cos(angle));
                    let back: V = sub(
                        xy(o),
                        mul(normal, num(o, c"depth".as_ptr().cast_mut()) * 0.5f64),
                    );
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(walls) {
                            {
                                let w: *mut Json = at(walls, j);
                                if !is(
                                    w,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(o, c"levelId".as_ptr().cast_mut()),
                                ) {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let a: V = pt(w, c"a".as_ptr().cast_mut());
                                let d: V = vec(w);
                                let along: f64 = dot(sub(back, a), d);
                                if along <= 0.0f64 || along >= dot(d, d) {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                if fabs(
                                    dist(back, closest(back, a, pt(w, c"b".as_ptr().cast_mut())))
                                        - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                                ) <= 1.5f64
                                {
                                    let next: V = add(
                                        back,
                                        mul(
                                            normal,
                                            num(item, c"depth".as_ptr().cast_mut()) * 0.5f64,
                                        ),
                                    );
                                    setxy(
                                        o,
                                        v(
                                            round(next.x * 100.0f64) / 100.0f64,
                                            round(next.y * 100.0f64) / 100.0f64,
                                        ),
                                    );
                                    break 'cycle2;
                                }
                            }
                            j += 1;
                        }
                    }
                    assign_object(o, item, level);
                }
                total += 1;
            }
            i += 1;
        }
    }
    return total;
}

unsafe fn asset_model(
    preview: *mut SpecPreview,
    item: *mut Json,
    source: i32,
    elevation: bool,
    placement: bool,
) -> bool {
    if item.is_null() || (source != LIB_OBJECT && source != LIB_STYLE) {
        return false;
    }
    preview_dispose(preview);
    let p: *mut Json = copy(get(
        at(
            get(scene_library().data, c"templates".as_ptr().cast_mut()),
            0,
        ),
        c"plan".as_ptr().cast_mut(),
    ));
    let level: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), 0);
    if p.is_null() || level.is_null() {
        drop(p);
        return false;
    }
    let hosts: *mut Json = node(OBJECT);
    if source == LIB_STYLE {
        let draft: *mut Json = (if (placement as i32) != 0 {
            opening_preset()
        } else {
            null_mut::<Json>()
        });
        let w0: f64 = number(
            draft,
            c"width".as_ptr().cast_mut(),
            number(
                get(item, c"defaults".as_ptr().cast_mut()),
                c"width".as_ptr().cast_mut(),
                32.0f64,
            ),
        );
        let wall: *mut Json = wall_add(
            p,
            id(level),
            v(0.0f64, 0.0f64),
            v(w0 + 24.0f64, 0.0f64),
            5.0f64,
            c"interior".as_ptr().cast_mut(),
        );
        let o: *mut Json = create(p, c"openings".as_ptr().cast_mut(), null_mut::<i8>());
        assign_opening(o, item);
        if !draft.is_null() {
            setnum(
                o,
                c"height".as_ptr().cast_mut(),
                num(draft, c"height".as_ptr().cast_mut()),
            );
            setnum(
                o,
                c"sill".as_ptr().cast_mut(),
                num(draft, c"sill".as_ptr().cast_mut()),
            );
            drop(draft);
        }
        setnum(o, c"width".as_ptr().cast_mut(), w0);
        if elevation {
            setbool(o, c"showOpen3d".as_ptr().cast_mut(), false);
        }
        if !wall.is_null() {
            setnum(
                wall,
                c"height".as_ptr().cast_mut(),
                fmax(
                    num(wall, c"height".as_ptr().cast_mut()),
                    num(o, c"height".as_ptr().cast_mut())
                        + num(o, c"sill".as_ptr().cast_mut())
                        + 8.0f64,
                ),
            );
        }
        if wall.is_null() || !place_opening(p, wall, o, (w0 + 24.0f64) * 0.5f64) {
            drop(p);
            drop(hosts);
            return false;
        }
        setbool(hosts, id(wall), true);
    } else {
        let o: *mut Json = create(p, c"objects".as_ptr().cast_mut(), id(level));
        setxy(o, v(0.0f64, 0.0f64));
        assign_object(o, item, level);
        if (placement as i32) != 0 && !cabinet_type(item).is_null() {
            cabinet_size(plan(), o);
            if !get(app().tool_options.get(), c"width".as_ptr().cast_mut()).is_null() {
                setnum(
                    o,
                    c"width".as_ptr().cast_mut(),
                    num(app().tool_options.get(), c"width".as_ptr().cast_mut()),
                );
            }
        }
    }
    let ready: bool = preview_scene(preview, p, hosts);
    if (ready as i32) != 0 && (elevation as i32) != 0 {
        (*preview).yaw = {
            let value = 0.0f64;
            (*preview).pitch = value;
            value
        };
        let extent: f64 = fmax(
            (*preview).high - (*preview).low,
            (*preview).ground.hi.x - (*preview).ground.lo.x,
        );
        if extent > 0.0f64 {
            (*preview).scale = hypot(
                dist((*preview).ground.hi, (*preview).ground.lo),
                (*preview).high - (*preview).low,
            ) / extent;
        }
    }
    return ready;
}

#[no_mangle]
pub unsafe extern "C" fn preview_asset(
    preview: *mut SpecPreview,
    item: *mut Json,
    source: i32,
) -> bool {
    return asset_model(preview, item, source, false, false);
}

const NODE_FOLDER: i32 = 0;
const NODE_COMMAND: i32 = 1;
const NODE_ASSET: i32 = 2;
const NODE_FLOOR: i32 = 3;
const NODE_CAMERA: i32 = 4;
const NODE_PATH: i32 = 5;
const NODE_LAYER: i32 = 6;
const NODE_STEP: i32 = 7;
const NODE_SHEET: i32 = 8;
const NODE_LIST: i32 = 9;
const NODE_LAYER_SET: i32 = 10;
const NODE_ENTITY: i32 = 11;
const NODE_SCHEDULE: i32 = 12;
const NODE_FIELD: i32 = 13;
const NODE_COST: i32 = 14;
const NODE_INFO: i32 = 15;
const B_SEARCH: i32 = 1;
const B_TREE: i32 = 2;
const B_PREVIEW: i32 = 3;
const B_INFO: i32 = 4;
const B_HOME: i32 = 5;
const B_FILTER: i32 = 6;
const B_USE: i32 = 7;
const B_MORE: i32 = 8;
const B_FAV: i32 = 9;
const B_STATUS: i32 = 10;
const B_SLIDER: i32 = 11;
const B_ACTIVE: i32 = 12;
const B_PAINT: i32 = 13;
const B_PICK: i32 = 14;
const B_COPY: i32 = 15;
const B_SCOPE: i32 = 16;
const B_ONLY: i32 = 17;
const B_MATCH: i32 = 18;
const B_BLEND: i32 = 19;
const B_NEW: i32 = 20;
const B_IMPORT: i32 = 21;
const B_PLAN: i32 = 22;
const B_DEFAULT: i32 = 23;
const B_RECENT: i32 = 24;
const SWATCH_PIXELS: i32 = 26;
const SWATCHES: i32 = 256;
const RECENT_SWATCHES: i32 = 9;
#[repr(C)]
#[derive(Copy, Clone)]
struct FinishStrip {
    pub active: *mut c_void,
    pub paint: *mut c_void,
    pub pick: *mut c_void,
    pub edit: *mut c_void,
    pub scope: *mut c_void,
    pub only: *mut c_void,
    pub match_: *mut c_void,
    pub blend: *mut c_void,
    pub make: *mut c_void,
    pub load: *mut c_void,
    pub plan0: *mut c_void,
    pub restore: *mut c_void,
    pub recent: [*mut c_void; 9],
    pub count: i32,
    pub icons: *mut c_void,
    pub hashes: [u64; 256],
    pub stamp: u64,
    pub next: u32,
    pub used: bool,
    pub uses: *mut Json,
    pub revision: u64,
}
const B_PREV_KEY: i32 = 40;
const B_BACK: i32 = 41;
const B_AHEAD: i32 = 42;
const B_NEXT_KEY: i32 = 43;
const B_RESTART: i32 = 44;
const B_PLAY: i32 = 45;
const B_DEFINE: i32 = 46;
const B_CAMERA: i32 = 47;
const B_RECORD: i32 = 48;
const B_EDIT_KEY: i32 = 49;
const B_KEY_LIST: i32 = 50;
const B_RESULTS: i32 = 60;
const B_PREVIOUS: i32 = 61;
const B_FORWARD: i32 = 62;
const B_STARRED: i32 = 63;
const B_MODE: i32 = 64;
const B_SUBFOLDERS: i32 = 65;
const B_PLANTS: i32 = 66;
const B_PARAMETER: i32 = 67;
const B_TERMS: i32 = 68;
const B_SPLIT0: i32 = 69;
const B_SPLIT1: i32 = 70;
const B_FOLDERS_TITLE: i32 = 71;
const B_RESULTS_TITLE: i32 = 72;
const CATALOG_ICONS: i32 = 256;
const CATALOG_TILE: i32 = 56;
const CATALOG_SMALL: i32 = 18;
const CATALOG_TREE: i32 = 36;
const CATALOG_HISTORY: i32 = 50;
const CATALOG_TERMS: i32 = 16;
#[repr(C)]
#[derive(Copy, Clone)]
struct CatalogPane {
    pub list: *mut c_void,
    pub previous: *mut c_void,
    pub forward: *mut c_void,
    pub starred: *mut c_void,
    pub mode: *mut c_void,
    pub subfolders: *mut c_void,
    pub plants: *mut c_void,
    pub parameter: *mut c_void,
    pub terms: *mut c_void,
    pub split: [*mut c_void; 2],
    pub folders_title: *mut c_void,
    pub results_title: *mut c_void,
    pub items: *mut Json,
    pub terms_list: *mut Json,
    pub history: *mut Json,
    pub cursor: i32,
    pub folders: bool,
    pub results: bool,
    pub tiles: bool,
    pub forced: bool,
    pub size: [f64; 3],
    pub start_size: [f64; 3],
    pub sizes: [i32; 3],
    pub first: i32,
    pub second: i32,
    pub drag_start: i32,
    pub drag_size: [i32; 2],
}
#[repr(C)]
#[derive(Copy, Clone)]
struct CatalogImages {
    pub images: [*mut c_void; 2],
    pub hashes: [u64; 256],
    pub next: u32,
    pub queue: [i32; 256],
    pub pending: i32,
}
impl Default for CatalogImages {
    fn default() -> Self {
        Self {
            images: Default::default(),
            hashes: [0; 256],
            next: Default::default(),
            queue: [0; 256],
            pending: Default::default(),
        }
    }
}

struct Browser {
    pub host: *mut c_void,
    pub search: *mut c_void,
    pub tree: *mut c_void,
    pub preview: *mut c_void,
    pub info: *mut c_void,
    pub home: *mut c_void,
    pub filter: *mut c_void,
    pub use_: *mut c_void,
    pub more: *mut c_void,
    pub favorite: *mut c_void,
    pub status: *mut c_void,
    pub slider: *mut c_void,
    pub layer_grid: *mut c_void,
    pub dpi: i32,
    pub index: i32,
    pub level: i32,
    pub view: i32,
    pub tool: i32,
    pub variant: i32,
    pub open_views: i32,
    pub open_page: i32,
    pub file_stamp: u32,
    pub revision: u64,
    pub catalog_stamp: u64,
    pub selection_stamp: u64,
    pub generation: u32,
    pub filling: bool,
    pub visible: bool,
    pub favorites: bool,
    pub deep: bool,
    pub show_preview: bool,
    pub show_details: bool,
    pub selected: [i8; 1024],
    pub filter_path: [i8; 1024],
    pub active_item: [i8; 512],
    pub query: [u16; 512],
    pub rows: *mut Json,
    pub handles: Vec<*mut c_void>,
    pub ticket: u64,
    pub model: SpecPreview,
    pub map: MaterialMap,
    pub strip: *mut FinishStrip,
    pub catalog: *mut CatalogPane,
    pub pictures: CatalogImages,
    pub child_list: *mut c_void,
    pub value: *mut c_void,
    pub option: *mut c_void,
    pub placement: i32,
    pub defaults_key: [i8; 64],
    pub tool_stamp: u64,
    pub fields: *mut Json,
    pub child_family: *mut Json,
    pub child_icons: *mut c_void,
    pub child_dark: bool,
    pub child_tiles: bool,
    pub child_dpi: i32,
    pub key_list: *mut c_void,
    pub route: Route,
    pub walk: *mut Json,
    pub frame: *mut Json,
    pub ticks: i32,
    pub playing: bool,
    pub preview_shown: bool,
    pub elapsed: f64,
    pub offset: f64,
    pub start: u64,
    pub route_id: [i8; 256],
    pub preview_mode: i32,
    pub moved: bool,
    pub tracking: bool,
    pub previous: tagPOINT,
}
impl Default for Browser {
    fn default() -> Self {
        Self {
            host: Default::default(),
            search: Default::default(),
            tree: Default::default(),
            preview: Default::default(),
            info: Default::default(),
            home: Default::default(),
            filter: Default::default(),
            use_: Default::default(),
            more: Default::default(),
            favorite: Default::default(),
            status: Default::default(),
            slider: Default::default(),
            layer_grid: Default::default(),
            dpi: Default::default(),
            index: Default::default(),
            level: Default::default(),
            view: Default::default(),
            tool: Default::default(),
            variant: Default::default(),
            open_views: Default::default(),
            open_page: Default::default(),
            file_stamp: Default::default(),
            revision: Default::default(),
            catalog_stamp: Default::default(),
            selection_stamp: Default::default(),
            generation: Default::default(),
            filling: Default::default(),
            visible: Default::default(),
            favorites: Default::default(),
            deep: Default::default(),
            show_preview: Default::default(),
            show_details: Default::default(),
            selected: [0; 1024],
            filter_path: [0; 1024],
            active_item: [0; 512],
            query: [0; 512],
            rows: Default::default(),
            handles: Default::default(),
            ticket: Default::default(),
            model: Default::default(),
            map: Default::default(),
            strip: Default::default(),
            catalog: Default::default(),
            pictures: Default::default(),
            child_list: Default::default(),
            value: Default::default(),
            option: Default::default(),
            placement: Default::default(),
            defaults_key: [0; 64],
            tool_stamp: Default::default(),
            fields: Default::default(),
            child_family: Default::default(),
            child_icons: Default::default(),
            child_dark: Default::default(),
            child_tiles: Default::default(),
            child_dpi: Default::default(),
            key_list: Default::default(),
            route: Default::default(),
            walk: Default::default(),
            frame: Default::default(),
            ticks: Default::default(),
            playing: Default::default(),
            preview_shown: Default::default(),
            elapsed: Default::default(),
            offset: Default::default(),
            start: Default::default(),
            route_id: [0; 256],
            preview_mode: Default::default(),
            moved: Default::default(),
            tracking: Default::default(),
            previous: Default::default(),
        }
    }
}

impl Browser {
    fn handle(&self, index: i32) -> *mut c_void {
        self.handles
            .get(index as usize)
            .copied()
            .unwrap_or(null_mut())
    }

    fn store_handle(&mut self, index: usize, handle: *mut c_void) {
        if index >= 4096 {
            return;
        }
        if index == 0 {
            self.handles.clear();
        }
        if index >= self.handles.len() {
            self.handles.resize(index + 1, null_mut());
        }
        self.handles[index] = handle;
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // SAFETY: the browser is detached from the UI registry, and only
        // the last callback drops its state. Each resource belongs to this
        // browser. Normal preview resets already clear their owned fields.
        unsafe {
            release_route(&mut self.route);
            drop(self.frame);
            drop(self.walk);
            preview_dispose(&mut self.model);
            free_material_map(&mut self.map);
            drop(self.rows);
            drop(self.fields);
            catalog_dispose(self);
            for images in self.pictures.images.into_iter().chain([self.child_icons]) {
                if !images.is_null() {
                    ImageList_Destroy(images);
                }
            }
            if !self.strip.is_null() {
                drop((*self.strip).uses);
                if !(*self.strip).icons.is_null() {
                    ImageList_Destroy((*self.strip).icons);
                }
                free(self.strip.cast());
            }
        }
    }
}

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
struct Panel {
    ticket: u64,
    state: Cell<Browser>,
}

type Panels = [Option<Rc<Panel>>; PANEL_COUNT as usize];
thread_local! {
    static PANELS:RefCell<Panels>=const {RefCell::new([const {None};PANEL_COUNT as usize])};
    static NEXT_TICKET:Cell<u64>=const {Cell::new(1)};
    static CLOSING_PANELS:Cell<bool>=const {Cell::new(false)};
}

fn panel(index: i32) -> Option<Rc<Panel>> {
    PANELS.with_borrow(|panels| panels.get(index as usize)?.clone())
}

// A ticket identifies one registration, even after the panel is reopened
// in the same slot. Windows never retains the address of a Rust record.
fn registered_panel(ticket: u64) -> Option<Rc<Panel>> {
    PANELS.with_borrow(|panels| {
        panels
            .iter()
            .flatten()
            .find(|p| p.ticket == ticket)
            .cloned()
    })
}

fn register_panel(index: i32) -> Option<Rc<Panel>> {
    if CLOSING_PANELS.get() {
        return None;
    }
    PANELS.with_borrow_mut(|panels| {
        let slot = panels.get_mut(index as usize)?;
        if slot.is_some() {
            return None;
        }
        let ticket = NEXT_TICKET.get();
        NEXT_TICKET.set(ticket.checked_add(1)?);
        let mut browser = Browser::default();
        browser.ticket = ticket;
        browser.index = index;
        browser.filling = true;
        let owner = Rc::new(Panel {
            ticket,
            state: Cell::new(browser),
        });
        *slot = Some(Rc::clone(&owner));
        Some(owner)
    })
}

fn unregister_panel(index: i32, ticket: u64) {
    let previous = PANELS.with_borrow_mut(|panels| {
        let slot = panels.get_mut(index as usize)?;
        if slot.as_ref()?.ticket != ticket {
            return None;
        }
        slot.take()
    });
    std::mem::drop(previous);
}

#[test]
fn browser_registration_expires_before_callback_storage() {
    assert!(register_panel(-1).is_none());
    assert!(register_panel(PANEL_COUNT).is_none());
    let owner = register_panel(0).unwrap();
    let callback = registered_panel(owner.ticket).unwrap();
    assert!(register_panel(0).is_none());
    unregister_panel(0, owner.ticket);
    let replacement = register_panel(0).unwrap();
    assert!(registered_panel(owner.ticket).is_none());
    assert!(Rc::ptr_eq(&owner, &callback));
    unregister_panel(0, owner.ticket);
    assert!(Rc::ptr_eq(&panel(0).unwrap(), &replacement));
    unregister_panel(0, replacement.ticket);
}

#[test]
fn browser_rows_have_a_hard_limit_and_restart_without_stale_handles() {
    let mut browser = Browser::default();
    let marker = std::ptr::dangling_mut();
    browser.store_handle(4095, marker);
    browser.store_handle(4096, marker);
    assert!(browser.handle(-1).is_null());
    assert_eq!(browser.handle(4095), marker);
    assert!(browser.handle(4096).is_null());
    browser.store_handle(0, marker);
    assert!(browser.handle(4095).is_null());
}

fn asset_panel(p: i32) -> bool {
    return p == P_BROWSER || p == P_MATERIALS || p == P_LIBRARY || p == P_OPENINGS;
}

fn doc_panel(p: i32) -> bool {
    return p == P_PROJECT || p == P_WALK || p == P_CAMERAS;
}

fn has_preview(p: i32) -> bool {
    return (asset_panel(p) as i32) != 0 || (doc_panel(p) as i32) != 0 || p == P_PROPERTIES;
}

unsafe fn asset_collection(source: i32) -> *mut Json {
    'cases1: {
        match source {
            LIB_OBJECT => {
                return get(scene_library().data, c"items".as_ptr().cast_mut());
            }
            LIB_STYLE => {
                return get(scene_library().data, c"styles".as_ptr().cast_mut());
            }
            LIB_MATERIAL => {
                return get(scene_library().data, c"materials".as_ptr().cast_mut());
            }
            LIB_CUSTOM => {
                return get(plan(), c"customMaterials".as_ptr().cast_mut());
            }
            LIB_USER => {
                return get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut());
            }
            _ => {}
        }
    }
    return null_mut::<Json>();
}

unsafe fn asset_of(row: *mut Json) -> *mut Json {
    let source: i32 = num(row, c"source".as_ptr().cast_mut()) as i32;
    let a: *mut Json = asset_collection(source);
    let key: *mut i8 = text(row, c"ref".as_ptr().cast_mut());
    if source == LIB_OBJECT && !get(row, c"objectIndex".as_ptr().cast_mut()).is_null() {
        let item: *mut Json = at(a, num(row, c"objectIndex".as_ptr().cast_mut()) as i32);
        if is(item, c"id".as_ptr().cast_mut(), key) {
            return item;
        }
    }
    return if !a.is_null() && (*a).kind == OBJECT {
        get(a, key)
    } else {
        find_id(a, key)
    };
}

unsafe fn recent_finish(mut index: i32) -> *mut Json {
    let current: *mut Json = paint_current();
    let recent: *mut Json = property(app().prefs.get(), c"materials.recent".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(recent) {
            {
                let m: *mut Json = catalog_material(plan(), str(at(recent, i)));
                if !m.is_null() && m != current && {
                    let old = index;
                    index -= 1;
                    old
                } == 0
                {
                    return m;
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

// Limit each 256-entry thumbnail cache to about 13 MiB, even at the
// largest Windows text and icon scales.

unsafe fn thumbnail_px(size: i32) -> i32 {
    return fmin(112.0f64, ui_px(size) as f64) as i32;
}

unsafe fn clear_swatches(m: *mut FinishStrip) {
    if m.is_null() {
        return;
    }
    (*m).next = 0u32;
    if !(*m).icons.is_null() {
        ImageList_Remove((*m).icons, -1i32);
    }
    memset(
        (&raw mut (*m).hashes as *mut u64) as *mut c_void,
        0,
        size_of::<[u64; 256]>(),
    );
}

unsafe fn swatch_bitmap(m: *mut Json, size: i32) -> *mut c_void {
    let mut map: MaterialMap = MaterialMap::default();
    let p: *mut Json = if find_id(
        get(app().catalog.get(), c"customMaterials".as_ptr().cast_mut()),
        id(m),
    ) == m
    {
        app().catalog.get()
    } else {
        plan()
    };
    material_properties(&raw mut map, p, m);
    material_pixels(&raw mut map, p, size, false);
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: size,
            biHeight: -size,
            biPlanes: 1u16,
            biBitCount: 32u16,
            biCompression: 0u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels: *mut c_void = null_mut::<c_void>();
    let bitmap: *mut c_void = CreateDIBSection(
        null_mut::<c_void>(),
        &raw mut bi,
        0u32,
        &raw mut pixels,
        null_mut::<c_void>(),
        0u32,
    );
    if !bitmap.is_null() && !pixels.is_null() {
        let px: *mut u32 = pixels as *mut u32;
        {
            let mut y: i32 = 0;
            while y < size {
                {
                    let mut x: i32 = 0;
                    while x < size {
                        {
                            let c: u32 = texture_color(
                                &raw mut map,
                                v(
                                    ((x as f64) + 0.5f64) / (size as f64),
                                    ((y as f64) + 0.5f64) / (size as f64),
                                ),
                            );
                            let opacity: f64 = (map.opacity * ((c >> 24) as f64)) / 255.0f64;
                            let base: u32 = (if ((x / 5 + y / 5) & 1) != 0 {
                                12632256
                            } else {
                                16053492
                            }) as u32;
                            (*px.offset((y * size + x) as isize)) =
                                4278190080u32 | blend_color(base, c & 16777215u32, opacity);
                        }
                        x += 1;
                    }
                }
                y += 1;
            }
        }
    }
    free_material_map(&raw mut map);
    return bitmap;
}

unsafe fn swatch_index(f: *mut FinishStrip, m: *mut Json) -> i32 {
    if f.is_null() || (*f).icons.is_null() || m.is_null() {
        return -2i32;
    }
    let stamp: u64 = json_stamp(0u64, m);
    let n: i32 = ImageList_GetImageCount((*f).icons);
    {
        let mut i: i32 = 0;
        while i < n {
            if (*f).hashes[i as usize] == stamp {
                return i;
            }
            i += 1;
        }
    }
    let bitmap: *mut c_void = swatch_bitmap(m, thumbnail_px(SWATCH_PIXELS));
    let mut index: i32 = -2i32;
    if !bitmap.is_null() {
        if n < SWATCHES {
            index = ImageList_Add((*f).icons, bitmap, null_mut::<c_void>());
        } else {
            let i: i32 = ({
                let old = (*f).next;
                (*f).next += 1;
                old
            } % (SWATCHES as u32)) as i32;
            if ImageList_Replace((*f).icons, i, bitmap, null_mut::<c_void>()) != 0 {
                index = i;
            }
        }
        if index >= 0 {
            (*f).hashes[index as usize] = stamp;
        }
        DeleteObject(bitmap);
    }
    return index;
}

unsafe fn update_strip(b: *mut Browser, force: bool) {
    let f: *mut FinishStrip = (*b).strip;
    if f.is_null() || app().prefs.get().is_null() {
        return;
    }
    let prefs: *mut Json = get(app().prefs.get(), c"materials".as_ptr().cast_mut());
    let stamp: u64 = json_stamp(0u64, prefs);
    if !force && stamp == (*f).stamp {
        return;
    }
    (*f).stamp = stamp;
    let m: *mut Json = paint_current();
    let mut name: [u16; 512] = [0; 512];
    wide(
        &raw mut name as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
        if !m.is_null() {
            text(m, c"name".as_ptr().cast_mut())
        } else {
            c"Default finish".as_ptr().cast_mut()
        },
    );
    SetWindowTextW((*f).active, &raw mut name as *mut u16);
    SetWindowTextW(
        (*f).paint,
        if app().tool.get() == PAINT_TOOL && app().variant.get() == 0 {
            wide_ptr!("Stop")
        } else {
            wide_ptr!("Paint")
        },
    );
    SetWindowTextW(
        (*f).pick,
        if app().tool.get() == PAINT_TOOL && app().variant.get() == PAINT_PICK {
            wide_ptr!("Picking")
        } else {
            wide_ptr!("Pick")
        },
    );
    SetWindowTextW(
        (*f).edit,
        if !find_id(get(plan(), c"customMaterials".as_ptr().cast_mut()), id(m)).is_null() {
            wide_ptr!("Edit...")
        } else {
            wide_ptr!("Copy...")
        },
    );
    EnableWindow(
        (*f).edit,
        ((m != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    SetWindowTextW(
        (*f).restore,
        if !m.is_null() {
            wide_ptr!("Default")
        } else {
            wide_ptr!("Previous")
        },
    );
    const SCOPES: [*mut i8; 5] = [
        c"component".as_ptr().cast_mut(),
        c"object".as_ptr().cast_mut(),
        c"room".as_ptr().cast_mut(),
        c"floor".as_ptr().cast_mut(),
        c"plan".as_ptr().cast_mut(),
    ];
    let edit: bool = app().tool.get() == PAINT_TOOL && app().variant.get() == PAINT_EDIT;
    let scope: *mut i8 = text(
        prefs,
        if (edit as i32) != 0 {
            c"adjustScope".as_ptr().cast_mut()
        } else {
            c"scope".as_ptr().cast_mut()
        },
    );
    let mut current: i32 = if (edit as i32) != 0 { 4 } else { 0 };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(scope, SCOPES[i as usize]) == 0 {
                current = i;
            }
            i += 1;
        }
    }
    SendMessageW((*f).scope, 334u32, current as u64, 0i64);
    CheckDlgButton(
        (*b).host,
        B_MATCH,
        (if (option(prefs, c"match".as_ptr().cast_mut(), true) as i32) != 0 {
            1
        } else {
            0
        }) as u32,
    );
    CheckDlgButton(
        (*b).host,
        B_BLEND,
        (if (flag(prefs, c"blend".as_ptr().cast_mut()) as i32) != 0 {
            1
        } else {
            0
        }) as u32,
    );
    CheckDlgButton(
        (*b).host,
        B_ONLY,
        (if ((*f).used as i32) != 0 { 1 } else { 0 }) as u32,
    );
    EnableWindow(
        (*f).match_,
        (!edit && (current == 1 || current == 2)) as i32,
    );
    EnableWindow(
        (*f).blend,
        (!edit && !m.is_null() && (*text(m, c"texture".as_ptr().cast_mut())) == 0) as i32,
    );
    let old: i32 = (*f).count;
    (*f).count = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < RECENT_SWATCHES {
            {
                let item: *mut Json = recent_finish(i);
                if item.is_null() {
                    break 'cycle2;
                }
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(item, c"name".as_ptr().cast_mut()),
                );
                SetWindowTextW((*f).recent[i as usize], &raw mut name as *mut u16);
                InvalidateRect((*f).recent[i as usize], null_mut::<tagRECT>(), 1);
                (*f).count += 1;
            }
            i += 1;
        }
    }
    if old != (*f).count {
        size_browser(b);
    }
}

unsafe fn row_of(b: *mut Browser, h: *mut c_void) -> *mut Json {
    if h.is_null() {
        return null_mut::<Json>();
    }
    let mut tv: tagTVITEMW = tagTVITEMW {
        mask: 4u32,
        hItem: h,
        ..Default::default()
    };
    return (if (SendMessageW((*b).tree, (4352 + 62) as u32, 0u64, &raw mut tv as i64) as i32) != 0 {
        at((*b).rows, (tv.lParam as i32) - 1)
    } else {
        null_mut::<Json>()
    });
}

unsafe fn current_row(b: *mut Browser) -> *mut Json {
    if !(*b).catalog.is_null() {
        let list: *mut c_void = (*(*b).catalog).list;
        let index: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        let mut item: tagLVITEMW = tagLVITEMW {
            mask: 4u32,
            iItem: index,
            ..Default::default()
        };
        if index >= 0
            && (SendMessageW(list, (4096 + 75) as u32, 0u64, &raw mut item as i64) as i32) != 0
        {
            return at((*(*b).catalog).items, (item.lParam as i32) - 1);
        }
    }
    return row_of(
        b,
        (SendMessageW(
            (*b).tree,
            (4352 + 10) as u32,
            9u64,
            (null_mut::<c_void>() as i64),
        ) as *mut c_void),
    );
}

unsafe fn handle_of(b: *mut Browser, row: *mut Json) -> *mut c_void {
    let n: i32 = num(row, c"index".as_ptr().cast_mut()) as i32;
    if row.is_null() {
        null_mut()
    } else {
        (*b).handle(n)
    }
}

unsafe fn new_row(
    b: *mut Browser,
    parent: *mut Json,
    type_: i32,
    key: *mut i8,
    label: *mut i8,
) -> *mut Json {
    let n: i32 = count((*b).rows);
    if !(0..4096).contains(&n) {
        return null_mut();
    }
    let r: *mut Json = push((*b).rows, node(OBJECT));
    setnum(r, c"index".as_ptr().cast_mut(), n as f64);
    setnum(r, c"type".as_ptr().cast_mut(), type_ as f64);
    setstr(r, c"id".as_ptr().cast_mut(), key);
    setstr(r, c"label".as_ptr().cast_mut(), label);
    let mut title: [u16; 1024] = [0; 1024];
    wide(
        &raw mut title as *mut u16,
        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        label,
    );
    let mut t: tagTVINSERTSTRUCTW = zeroed::<tagTVINSERTSTRUCTW>();
    t.hParent = if !parent.is_null() {
        handle_of(b, parent)
    } else {
        ((-65536i32 as u64) as *mut c_void)
    };
    t.hInsertAfter = (-65534i32 as u64) as *mut c_void;
    t.anon.item.mask = (1 | 4) as u32;
    if !(*b).strip.is_null() || ((*b).catalog.is_null() && !(*b).pictures.images[0].is_null()) {
        t.anon.item.mask |= (2 | 32) as u32;
        t.anon.item.iImage = {
            let value = if type_ == NODE_ASSET {
                (-1i32)
            } else {
                (-2i32)
            };
            t.anon.item.iSelectedImage = value;
            value
        };
    }
    t.anon.item.pszText = &raw mut title as *mut u16;
    t.anon.item.lParam = (n + 1) as i64;
    let handle = SendMessageW((*b).tree, 4352 + 50, 0, &raw mut t as i64) as *mut c_void;
    (*b).store_handle(n as usize, handle);
    return r;
}

unsafe fn match_label(b: *mut Browser, label: *mut i8, extra: *mut i8) -> bool {
    if (*(&raw mut (*b).query as *mut u16)) == 0 {
        return true;
    }
    let mut buf: [u16; 1400] = [0; 1400];
    wide(
        &raw mut buf as *mut u16,
        ((size_of::<[u16; 1400]>() / size_of::<u16>()) as i32),
        label,
    );
    if contains(&raw mut buf as *mut u16, &raw mut (*b).query as *mut u16) {
        return true;
    }
    wide(
        &raw mut buf as *mut u16,
        ((size_of::<[u16; 1400]>() / size_of::<u16>()) as i32),
        if !extra.is_null() {
            extra
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    return contains(&raw mut buf as *mut u16, &raw mut (*b).query as *mut u16);
}

unsafe fn group_row(
    b: *mut Browser,
    parent: *mut Json,
    key: *mut i8,
    label: *mut i8,
    expanded: bool,
) -> *mut Json {
    let mut row: *mut Json = find_id((*b).rows, key);
    if !row.is_null() {
        return row;
    }
    row = new_row(b, parent, NODE_FOLDER, key, label);
    if !row.is_null() {
        setbool(row, c"expanded".as_ptr().cast_mut(), expanded);
    }
    return row;
}

unsafe fn command_row(
    b: *mut Browser,
    parent: *mut Json,
    cmd: i32,
    mut name: *mut i8,
    hint: *mut i8,
) -> *mut Json {
    if name.is_null() || (*name) == 0 {
        name = action_name(cmd);
    }
    if !match_label(b, name, hint) {
        return null_mut::<Json>();
    }
    let mut key: [i8; 128] = [0; 128];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 128]>(),
        c"cmd:%d".as_ptr().cast_mut(),
        cmd,
    );
    let r: *mut Json = new_row(b, parent, NODE_COMMAND, &raw mut key as *mut i8, name);
    if !r.is_null() {
        setnum(r, c"command".as_ptr().cast_mut(), cmd as f64);
        if !hint.is_null() {
            setstr(r, c"hint".as_ptr().cast_mut(), hint);
        }
    }
    return r;
}

unsafe fn member(a: *mut Json, key: *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(a) {
            if strcmp(str(at(a, i)), key) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn fav_items() -> *mut Json {
    return property(
        app().prefs.get(),
        c"libraryBrowser.favorites".as_ptr().cast_mut(),
    );
}

unsafe fn favorite(b: *mut Browser, r: *mut Json) {
    if r.is_null() || num(r, c"type".as_ptr().cast_mut()) != (NODE_ASSET as f64) {
        return;
    }
    let prefs: *mut Json = ensure(
        app().prefs.get(),
        c"libraryBrowser".as_ptr().cast_mut(),
        OBJECT,
    );
    let fav: *mut Json = ensure(prefs, c"favorites".as_ptr().cast_mut(), ARRAY);
    if fav.is_null() {
        return;
    }
    if member(fav, id(r)) {
        {
            let mut i: i32 = count(fav) - 1;
            while i >= 0 {
                if strcmp(str(at(fav, i)), id(r)) == 0 {
                    remove_at(fav, i);
                }
                i -= 1;
            }
        }
    } else {
        while count(fav) >= 512 {
            remove_at(fav, 0);
        }
        push(fav, string_value(id(r)));
    }
    SetTimer(app().main.get(), 8u64, 300u32, None);
    populate(b);
}

unsafe fn asset_folder(b: *mut Browser, path: *mut i8) -> *mut Json {
    let mut part: [i8; 1024] = [0; 1024];
    let len: usize = strlen(path);
    if len == 0 || len >= size_of::<[i8; 1024]>() {
        return null_mut::<Json>();
    }
    let mut g: *mut Json = null_mut::<Json>();
    let mut offset: usize = 0usize;
    {
        let mut i: usize = 0usize;
        'cycle1: while i <= len {
            if (*path.offset(i as isize)) == 0 || (*path.offset(i as isize) as i32) == 47 {
                memcpy(
                    (&raw mut part as *mut i8) as *mut c_void,
                    path as *mut c_void,
                    i,
                );
                part[i as usize] = 0 as i8;
                if ((*b).index == P_LIBRARY || (*b).index == P_OPENINGS)
                    && (offset == 0 || (offset == 5usize && (*path.offset(i as isize) as i32) != 0))
                {
                    offset = i + 1usize;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let name: *mut i8 = if offset != 0 {
                    (&raw mut part as *mut i8).offset(offset as isize)
                } else {
                    root_names[((strcmp(&raw mut part as *mut i8, c"user".as_ptr().cast_mut()) == 0)
                        as i32) as usize]
                };
                let doors: bool = (*b).index == P_OPENINGS
                    && (strcmp(name, c"Doors".as_ptr().cast_mut()) == 0
                        || strcmp(name, c"Windows".as_ptr().cast_mut()) == 0
                        || strcmp(name, c"Hinged".as_ptr().cast_mut()) == 0
                        || strcmp(name, c"Hung & Fixed".as_ptr().cast_mut()) == 0);
                g = group_row(
                    b,
                    g,
                    &raw mut part as *mut i8,
                    name,
                    offset == 0
                        || (*(&raw mut (*b).query as *mut u16) as i32) != 0
                        || ((*b).favorites as i32) != 0
                        || (doors as i32) != 0
                        || ((*(&raw mut (*b).filter_path as *mut i8) as i32) != 0
                            && strncmp(
                                &raw mut (*b).filter_path as *mut i8,
                                &raw mut part as *mut i8,
                                i,
                            ) == 0),
                );
                if g.is_null() {
                    return null_mut::<Json>();
                }
                offset = i + 1usize;
            }
            i += 1;
        }
    }
    return g;
}

unsafe fn folder_order(key: *mut i8) -> i32 {
    let mut order: [*mut i8; 10] = [
        c"core".as_ptr().cast_mut(),
        c"user".as_ptr().cast_mut(),
        c"core/Architectural".as_ptr().cast_mut(),
        c"core/Interiors".as_ptr().cast_mut(),
        c"core/Exteriors".as_ptr().cast_mut(),
        c"core/Materials".as_ptr().cast_mut(),
        c"core/Shapes".as_ptr().cast_mut(),
        c"core/Architectural/Doors".as_ptr().cast_mut(),
        c"core/Architectural/Windows".as_ptr().cast_mut(),
        c"core/Architectural/Doorways".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(order[i as usize], key) == 0 {
                return i;
            }
            i += 1;
        }
    }
    return ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32);
}

unsafe extern "C" fn compare_assets(left: i64, right: i64, data: i64) -> i32 {
    let Some(owner) = registered_panel(data as u64) else {
        return 0;
    };
    let b = owner.state.as_ptr();
    let a: *mut Json = at((*b).rows, (left as i32) - 1);
    let c: *mut Json = at((*b).rows, (right as i32) - 1);
    let ta: i32 = num(a, c"type".as_ptr().cast_mut()) as i32;
    let tc: i32 = num(c, c"type".as_ptr().cast_mut()) as i32;
    if ta != tc {
        return ta - tc;
    }
    if ta == NODE_FOLDER {
        let order: i32 = folder_order(id(a)) - folder_order(id(c));
        if order != 0 {
            return order;
        }
    }
    if (*b).index == P_OPENINGS && ta == NODE_ASSET {
        let delta: f64 = num(asset_of(a), c"order".as_ptr().cast_mut())
            - num(asset_of(c), c"order".as_ptr().cast_mut());
        if delta != 0.0 {
            return if delta < 0.0f64 { (-1i32) } else { 1 };
        }
    }
    return _stricmp(
        text(a, c"label".as_ptr().cast_mut()),
        text(c, c"label".as_ptr().cast_mut()),
    );
}

unsafe fn catalog_stamp(b: *mut Browser) -> u64 {
    let mut stamp: u64 = json_stamp(0u64, fav_items());
    if (*b).index == P_BROWSER || (*b).index == P_MATERIALS {
        stamp = json_stamp(stamp, asset_collection(LIB_CUSTOM));
        stamp = json_stamp(stamp, asset_collection(LIB_USER));
    }
    return stamp;
}

unsafe fn catalog_rows(b: *mut Browser) {
    (*b).catalog_stamp = catalog_stamp(b);
    if !(*b).catalog.is_null() {
        catalog_collect(b);
        return;
    }
    let p: i32 = (*b).index;
    let f: *mut FinishStrip = (*b).strip;
    if !f.is_null()
        && ((*f).used as i32) != 0
        && ((*f).uses.is_null() || (*f).revision != (*b).revision)
    {
        drop((*f).uses);
        (*f).uses = used_materials(plan());
        (*f).revision = (*b).revision;
    }
    let compact: bool = p == P_OPENINGS || p == P_LIBRARY;
    if (*(&raw mut (*b).filter_path as *mut i8)) == 0 && !compact {
        asset_folder(b, c"core".as_ptr().cast_mut());
        if p == P_BROWSER || p == P_MATERIALS {
            asset_folder(b, c"user".as_ptr().cast_mut());
        }
    }
    let fav: *mut Json = fav_items();
    {
        let mut source: i32 = 0;
        'cycle1: while source <= LIB_USER {
            {
                if (p == P_MATERIALS && source < LIB_MATERIAL)
                    || (p == P_LIBRARY && source != LIB_OBJECT)
                    || (p == P_OPENINGS && source != LIB_STYLE)
                {
                    {
                        source += 1;
                        continue 'cycle1;
                    }
                }
                let a: *mut Json = asset_collection(source);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let item: *mut Json = at(a, i);
                            let mut path: [i8; 1024] = [0; 1024];
                            let mut key: [i8; 1024] = [0; 1024];
                            if !f.is_null() && ((*f).used as i32) != 0 {
                                let entry: *mut Json = find_id((*f).uses, id(item));
                                if num(entry, c"uses".as_ptr().cast_mut()) == 0.0
                                    && !flag(entry, c"assigned".as_ptr().cast_mut())
                                    && !flag(entry, c"linked".as_ptr().cast_mut())
                                {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            if (*id(item)) == 0
                                || !library_path(item, source, &raw mut path as *mut i8)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (source == LIB_MATERIAL || source == LIB_USER)
                                && !find_id(asset_collection(LIB_CUSTOM), id(item)).is_null()
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (*(&raw mut (*b).filter_path as *mut i8)) != 0 {
                                let n: usize = strlen(&raw mut (*b).filter_path as *mut i8);
                                if strncmp(
                                    &raw mut path as *mut i8,
                                    &raw mut (*b).filter_path as *mut i8,
                                    n,
                                ) != 0
                                    || ((path[n as usize] as i32) != 0
                                        && ((path[n as usize] as i32) != 47
                                            || (!(*b).deep
                                                && (*(&raw mut (*b).query as *mut u16)) == 0)))
                                {
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 1024]>(),
                                c"%s:%s".as_ptr().cast_mut(),
                                SOURCE_PREFIX[source as usize],
                                id(item),
                            );
                            let starred: bool = member(fav, &raw mut key as *mut i8);
                            if (((*b).favorites as i32) != 0 && !starred)
                                || !library_match(
                                    item,
                                    source,
                                    &raw mut path as *mut i8,
                                    &raw mut (*b).query as *mut u16,
                                )
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let g: *mut Json = (if (compact as i32) != 0
                                && (*(&raw mut (*b).query as *mut u16) as i32) != 0
                            {
                                null_mut::<Json>()
                            } else {
                                asset_folder(b, &raw mut path as *mut i8)
                            });
                            let mut label: [i8; 1024] = [0; 1024];
                            snprintf(
                                &raw mut label as *mut i8,
                                size_of::<[i8; 1024]>(),
                                c"%s%s".as_ptr().cast_mut(),
                                if (starred as i32) != 0 {
                                    c"* ".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                asset_name(item, source),
                            );
                            let r: *mut Json = new_row(
                                b,
                                g,
                                NODE_ASSET,
                                &raw mut key as *mut i8,
                                &raw mut label as *mut i8,
                            );
                            if r.is_null() {
                                break 'cycle2;
                            }
                            setnum(r, c"source".as_ptr().cast_mut(), source as f64);
                            setstr(r, c"ref".as_ptr().cast_mut(), id(item));
                            setstr(r, c"path".as_ptr().cast_mut(), &raw mut path as *mut i8);
                            if (*text(item, c"note".as_ptr().cast_mut())) != 0 {
                                setstr(
                                    r,
                                    c"hint".as_ptr().cast_mut(),
                                    text(item, c"note".as_ptr().cast_mut()),
                                );
                            }
                        }
                        i += 1;
                    }
                }
            }
            source += 1;
        }
    }
    if compact {
        let mut roots: tagTVSORTCB = tagTVSORTCB {
            hParent: (-65536i32 as u64) as *mut c_void,
            lpfnCompare: Some(compare_assets),
            lParam: (*b).ticket as i64,
        };
        (SendMessageW((*b).tree, (4352 + 21) as u32, 0u64, &raw mut roots as i64) as i32);
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count((*b).rows) {
            {
                let r: *mut Json = at((*b).rows, i);
                if num(r, c"type".as_ptr().cast_mut()) != (NODE_FOLDER as f64) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut sort: tagTVSORTCB = tagTVSORTCB {
                    hParent: handle_of(b, r),
                    lpfnCompare: Some(compare_assets),
                    lParam: (*b).ticket as i64,
                };
                (SendMessageW((*b).tree, (4352 + 21) as u32, 0u64, &raw mut sort as i64) as i32);
            }
            i += 1;
        }
    }
}

unsafe fn project_row(
    b: *mut Browser,
    g: *mut Json,
    o: *mut Json,
    type_: i32,
    name: *mut i8,
    hint: *mut i8,
) -> *mut Json {
    if !match_label(b, name, hint) {
        return null_mut::<Json>();
    }
    let mut key: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s/%s".as_ptr().cast_mut(),
        id(g),
        id(o),
    );
    let r: *mut Json = new_row(b, g, type_, &raw mut key as *mut i8, name);
    if !r.is_null() {
        setstr(r, c"ref".as_ptr().cast_mut(), id(o));
        if !hint.is_null() {
            setstr(r, c"hint".as_ptr().cast_mut(), hint);
        }
    }
    return r;
}

unsafe fn mark_open(b: *mut Browser, r: *mut Json, open: bool) {
    if !r.is_null() && (open as i32) != 0 {
        {
            let mut _ms_TVi: tagTVITEMW = tagTVITEMW::default();
            _ms_TVi.mask = 8u32;
            _ms_TVi.hItem = handle_of(b, r);
            _ms_TVi.stateMask = 16u32;
            _ms_TVi.state = 16u32;
            SendMessageW((*b).tree, (4352 + 63) as u32, 0u64, &raw mut _ms_TVi as i64);
        }
        setbool(r, c"open".as_ptr().cast_mut(), true);
    }
}

unsafe fn open_page() -> i32 {
    let h: *mut c_void = workspace_find(SHEETS);
    return if !h.is_null() {
        (((SendMessageW(GetDlgItem(h, 10), 392u32, 0u64, 0i64) as u32) as i32) - 1)
    } else {
        (-2i32)
    };
}

unsafe fn project_rows(b: *mut Browser) {
    let p: i32 = (*b).index;
    let mut doc: *mut Json = null_mut::<Json>();
    let mut document: [i8; 1024] = [
        85i8, 110, 116, 105, 116, 108, 101, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if (*(app().path.as_ptr().cast::<u16>())) != 0 {
        let file: *mut u16 = wcsrchr(app().path.as_ptr().cast::<u16>(), 92u16);
        if (WideCharToMultiByte(
            65001u32,
            0u32,
            if !file.is_null() {
                file.offset(1isize)
            } else {
                (app().path.as_ptr().cast::<u16>())
            },
            -1i32,
            &raw mut document as *mut i8,
            ((size_of::<[i8; 1024]>() / size_of::<i8>()) as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            strcpy(
                &raw mut document as *mut i8,
                c"Current plan".as_ptr().cast_mut(),
            );
        }
    }
    let mut label: [i8; 1280] = [0; 1280];
    let mut hint: [i8; 1536] = [0; 1536];
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    if p == P_PROJECT {
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 1280]>(),
            c"%s (plan)".as_ptr().cast_mut(),
            &raw mut document as *mut i8,
        );
        doc = group_row(
            b,
            null_mut::<Json>(),
            c"doc".as_ptr().cast_mut(),
            &raw mut label as *mut i8,
            true,
        );
        mark_open(b, doc, true);
        let mut path: [i8; 1280] = [0; 1280];
        if (*(app().path.as_ptr().cast::<u16>())) == 0 {
            strcpy(
                &raw mut path as *mut i8,
                c"Not saved to a file yet".as_ptr().cast_mut(),
            );
        } else if (WideCharToMultiByte(
            65001u32,
            0u32,
            app().path.as_ptr().cast::<u16>(),
            -1i32,
            &raw mut path as *mut i8,
            ((size_of::<[i8; 1280]>() / size_of::<i8>()) as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0)
        {
            strcpy(&raw mut path as *mut i8, &raw mut document as *mut i8);
        }
        snprintf(
            &raw mut hint as *mut i8,
            size_of::<[i8; 1536]>(),
            c"Floors  %d\r\n%s".as_ptr().cast_mut(),
            count(levels),
            &raw mut path as *mut i8,
        );
        setstr(doc, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
    }
    if p != P_WALK {
        let cams: *mut Json = get(plan(), c"cameras".as_ptr().cast_mut());
        let normal: *mut Json = group_row(
            b,
            doc,
            c"doc/cameras".as_ptr().cast_mut(),
            c"Cameras".as_ptr().cast_mut(),
            true,
        );
        let sections: *mut Json = group_row(
            b,
            doc,
            c"doc/sections".as_ptr().cast_mut(),
            c"Cross Sections".as_ptr().cast_mut(),
            true,
        );
        {
            let mut i: i32 = 0;
            while i < count(cams) {
                {
                    let c: *mut Json = at(cams, i);
                    let section: bool = (get(c, c"section".as_ptr().cast_mut())
                        != (null_mut::<c_void>() as *mut Json));
                    let floor0: *mut Json =
                        find_id(levels, text(c, c"levelId".as_ptr().cast_mut()));
                    let mut projection: [i8; 128] = [0; 128];
                    if is(
                        c,
                        c"kind".as_ptr().cast_mut(),
                        c"orthographic".as_ptr().cast_mut(),
                    ) {
                        strcpy(
                            &raw mut projection as *mut i8,
                            c"Orthographic".as_ptr().cast_mut(),
                        );
                    } else {
                        snprintf(
                            &raw mut projection as *mut i8,
                            size_of::<[i8; 128]>(),
                            c"Perspective, %.0f\xc2\xb0 field of view"
                                .as_ptr()
                                .cast_mut(),
                            number(c, c"fov".as_ptr().cast_mut(), 60.0f64),
                        );
                    }
                    snprintf(
                        &raw mut hint as *mut i8,
                        size_of::<[i8; 1536]>(),
                        c"%s  %s%s%s\r\n%s".as_ptr().cast_mut(),
                        camera_type_name(c),
                        text(c, c"label".as_ptr().cast_mut()),
                        if !floor0.is_null() {
                            c"\r\n".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        text(floor0, c"name".as_ptr().cast_mut()),
                        &raw mut projection as *mut i8,
                    );
                    let row: *mut Json = project_row(
                        b,
                        if (section as i32) != 0 {
                            sections
                        } else {
                            normal
                        },
                        c,
                        NODE_CAMERA,
                        if (*text(c, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(c, c"name".as_ptr().cast_mut())
                        } else {
                            c"Camera".as_ptr().cast_mut()
                        },
                        &raw mut hint as *mut i8,
                    );
                    mark_open(b, row, saved_camera_slot(id(c)) > 0);
                }
                i += 1;
            }
        }
        (SendMessageW(
            (*b).tree,
            (4352 + 19) as u32,
            0u64,
            handle_of(b, normal) as i64,
        ) as i32);
        (SendMessageW(
            (*b).tree,
            (4352 + 19) as u32,
            0u64,
            handle_of(b, sections) as i64,
        ) as i32);
        if p == P_CAMERAS {
            command_row(
                b,
                null_mut::<Json>(),
                CAM_PLACE,
                c"Place a camera".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                CAM_SECTION,
                c"Draw a cross section".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                CAM_SAVE,
                c"Save the current view".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
    }
    let walks: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    if count(walks) != 0 || p != P_PROJECT {
        let paths: *mut Json = group_row(
            b,
            doc,
            c"doc/walks".as_ptr().cast_mut(),
            c"Walkthroughs".as_ptr().cast_mut(),
            true,
        );
        {
            let mut i: i32 = 0;
            while i < count(walks) {
                {
                    let path: *mut Json = at(walks, i);
                    project_row(
                        b,
                        paths,
                        path,
                        NODE_PATH,
                        if (*text(path, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(path, c"name".as_ptr().cast_mut())
                        } else {
                            c"Walkthrough".as_ptr().cast_mut()
                        },
                        c"Open this path and preview the walkthrough."
                            .as_ptr()
                            .cast_mut(),
                    );
                }
                i += 1;
            }
        }
        if p == P_WALK {
            command_row(
                b,
                null_mut::<Json>(),
                WALK_PATH,
                c"Draw a walkthrough path".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                CAM_PATH,
                c"Create an orbital path".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_PLAY,
                c"Play".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_STOP,
                c"Stop".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_KEY_ADD,
                c"Add a key frame".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_KEY_DELETE,
                c"Remove a key frame".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                null_mut::<Json>(),
                WALK_FILE,
                c"Export movie...".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
    }
    if p != P_PROJECT {
        return;
    }
    let floors: *mut Json = group_row(
        b,
        doc,
        c"doc/floors".as_ptr().cast_mut(),
        c"Floor Levels".as_ptr().cast_mut(),
        true,
    );
    let mut first: i32 = 0;
    while first < count(levels)
        && !is(
            at(levels, first),
            c"kind".as_ptr().cast_mut(),
            c"floor".as_ptr().cast_mut(),
        )
    {
        first += 1;
    }
    if first >= count(levels) {
        first = 0;
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                let mut a: [i8; 64] = [0; 64];
                let mut h: [i8; 64] = [0; 64];
                plan_length(
                    &raw mut a as *mut i8,
                    num(level, c"elevation".as_ptr().cast_mut()),
                    plan(),
                );
                plan_length(
                    &raw mut h as *mut i8,
                    num(level, c"height".as_ptr().cast_mut()),
                    plan(),
                );
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 1536]>(),
                    c"Floor %d\r\nElevation %s, wall height %s"
                        .as_ptr()
                        .cast_mut(),
                    (i - first) + 1,
                    &raw mut a as *mut i8,
                    &raw mut h as *mut i8,
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s%s".as_ptr().cast_mut(),
                    text(level, c"name".as_ptr().cast_mut()),
                    if i == app().level.get() {
                        c" (current)".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                mark_open(
                    b,
                    project_row(
                        b,
                        floors,
                        level,
                        NODE_FLOOR,
                        &raw mut label as *mut i8,
                        &raw mut hint as *mut i8,
                    ),
                    i == app().level.get(),
                );
            }
            i += 1;
        }
    }
    let lists: *mut Json = group_row(
        b,
        doc,
        c"doc/mlists".as_ptr().cast_mut(),
        c"Materials Lists".as_ptr().cast_mut(),
        false,
    );
    mark_open(
        b,
        command_row(
            b,
            lists,
            ESTIMATE,
            c"Materials List".as_ptr().cast_mut(),
            c"Calculate the materials for this plan."
                .as_ptr()
                .cast_mut(),
        ),
        workspace_find(ESTIMATE) != null_mut::<c_void>(),
    );
    let saved: *mut Json = get(plan(), c"materialsLists".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(saved) {
            {
                let o: *mut Json = at(saved, i);
                project_row(
                    b,
                    lists,
                    o,
                    NODE_LIST,
                    text(o, c"name".as_ptr().cast_mut()),
                    if (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"report".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"Saved report".as_ptr().cast_mut()
                    } else {
                        c"Live list".as_ptr().cast_mut()
                    },
                );
            }
            i += 1;
        }
    }
    let views: *mut Json = group_row(
        b,
        doc,
        c"doc/planviews".as_ptr().cast_mut(),
        c"Plan Views".as_ptr().cast_mut(),
        false,
    );
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let o: *mut Json = at(sets, i);
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s View%s".as_ptr().cast_mut(),
                    text(o, c"name".as_ptr().cast_mut()),
                    if (is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(o)) as i32) != 0 {
                        c" (current)".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 1536]>(),
                    c"Saved Plan View\r\nLayer set  %s".as_ptr().cast_mut(),
                    text(o, c"name".as_ptr().cast_mut()),
                );
                mark_open(
                    b,
                    project_row(
                        b,
                        views,
                        o,
                        NODE_LAYER_SET,
                        &raw mut label as *mut i8,
                        &raw mut hint as *mut i8,
                    ),
                    is(plan(), c"activeLayerSet".as_ptr().cast_mut(), id(o)),
                );
            }
            i += 1;
        }
    }
    let schedules: *mut Json = group_row(
        b,
        doc,
        c"doc/schedules".as_ptr().cast_mut(),
        c"Schedules".as_ptr().cast_mut(),
        false,
    );
    let defs: *mut Json = get(scene_library().data, c"schedules".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defs) {
            {
                let o: *mut Json = at(defs, i);
                let cols: *mut Json = get(o, c"columns".as_ptr().cast_mut());
                strcpy(
                    &raw mut hint as *mut i8,
                    c"Schedule\r\n".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    while j < count(cols) {
                        {
                            let used: usize = strlen(&raw mut hint as *mut i8);
                            snprintf(
                                (&raw mut hint as *mut i8).offset(used as isize),
                                size_of::<[i8; 1536]>() - used,
                                c"%s%s".as_ptr().cast_mut(),
                                if j != 0 {
                                    c", ".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                text(at(cols, j), c"label".as_ptr().cast_mut()),
                            );
                        }
                        j += 1;
                    }
                }
                project_row(
                    b,
                    schedules,
                    o,
                    NODE_SCHEDULE,
                    text(o, c"title".as_ptr().cast_mut()),
                    &raw mut hint as *mut i8,
                );
            }
            i += 1;
        }
    }
    (SendMessageW(
        (*b).tree,
        (4352 + 19) as u32,
        0u64,
        handle_of(b, schedules) as i64,
    ) as i32);
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 1280]>(),
        c"%s (layout)".as_ptr().cast_mut(),
        &raw mut document as *mut i8,
    );
    let layout: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"layout".as_ptr().cast_mut(),
        &raw mut label as *mut i8,
        true,
    );
    let pages: *mut Json = group_row(
        b,
        layout,
        c"layout/pages".as_ptr().cast_mut(),
        c"Pages".as_ptr().cast_mut(),
        true,
    );
    let current: i32 = open_page();
    mark_open(b, layout, current >= (-1i32));
    mark_open(
        b,
        command_row(
            b,
            pages,
            SHEETS,
            c"Open Layout".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        current >= (-1i32),
    );
    let sheets: *mut Json = property(plan(), c"layout.sheets".as_ptr().cast_mut());
    snprintf(
        &raw mut hint as *mut i8,
        size_of::<[i8; 1536]>(),
        c"Pages  %d".as_ptr().cast_mut(),
        count(sheets),
    );
    setstr(
        layout,
        c"hint".as_ptr().cast_mut(),
        &raw mut hint as *mut i8,
    );
    {
        let mut i: i32 = 0;
        while i < count(sheets) {
            {
                let s: *mut Json = at(sheets, i);
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 1280]>(),
                    c"%s   %s".as_ptr().cast_mut(),
                    text(s, c"number".as_ptr().cast_mut()),
                    text(s, c"name".as_ptr().cast_mut()),
                );
                let items: i32 = count(get(s, c"items".as_ptr().cast_mut()));
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 1536]>(),
                    c"%s page    %s %s\r\nItems  %d%s%s".as_ptr().cast_mut(),
                    if items != 0 {
                        c"Used".as_ptr().cast_mut()
                    } else {
                        c"Blank".as_ptr().cast_mut()
                    },
                    text(s, c"paper".as_ptr().cast_mut()),
                    text(s, c"orientation".as_ptr().cast_mut()),
                    items,
                    if (*text(s, c"description".as_ptr().cast_mut()) as i32) != 0 {
                        c"\r\n".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    text(s, c"description".as_ptr().cast_mut()),
                );
                mark_open(
                    b,
                    project_row(
                        b,
                        pages,
                        s,
                        NODE_SHEET,
                        &raw mut label as *mut i8,
                        &raw mut hint as *mut i8,
                    ),
                    current == i,
                );
            }
            i += 1;
        }
    }
}

unsafe fn layer_rows(b: *mut Browser) {
    let stats: *mut Json = layer_inventory();
    let dim: bool = app().view.get() != PLAN_VIEW;
    let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
    if count(sets) != 0 {
        let group: *mut Json = group_row(
            b,
            null_mut::<Json>(),
            c"sets".as_ptr().cast_mut(),
            c"Saved Plan Views".as_ptr().cast_mut(),
            false,
        );
        {
            let mut i: i32 = 0;
            while i < count(sets) {
                {
                    let s: *mut Json = at(sets, i);
                    project_row(
                        b,
                        group,
                        s,
                        NODE_LAYER_SET,
                        text(s, c"name".as_ptr().cast_mut()),
                        c"Change the active layer set.".as_ptr().cast_mut(),
                    );
                }
                i += 1;
            }
        }
    }
    let created: *mut Json = import_layers(plan());
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                let items: *mut Json = if k == 2 {
                    created
                } else {
                    (if k != 0 {
                        get(plan(), c"userLayers".as_ptr().cast_mut())
                    } else {
                        get(scene_library().data, c"layers".as_ptr().cast_mut())
                    })
                };
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            let category: *mut i8 = if k == 1 {
                                c"User Defined".as_ptr().cast_mut()
                            } else {
                                text(o, c"group".as_ptr().cast_mut())
                            };
                            if !match_label(b, text(o, c"name".as_ptr().cast_mut()), category) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let mut key: [i8; 512] = [0; 512];
                            let mut label: [i8; 1024] = [0; 1024];
                            let mut gid: [i8; 512] = [0; 512];
                            snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"%s%s".as_ptr().cast_mut(),
                                if k == 1 {
                                    c"user:".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                id(o),
                            );
                            snprintf(
                                &raw mut gid as *mut i8,
                                size_of::<[i8; 512]>(),
                                c"layers/%s".as_ptr().cast_mut(),
                                category,
                            );
                            let stat: *mut Json = get(stats, &raw mut key as *mut i8);
                            let selected0: bool =
                                num(stat, c"selected".as_ptr().cast_mut()) > 0.0f64;
                            if (flag(app().prefs.get(), c"layersUsedOnly".as_ptr().cast_mut())
                                as i32)
                                != 0
                                && num(stat, c"total".as_ptr().cast_mut()) == 0.0
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (flag(app().prefs.get(), c"layersSelectedOnly".as_ptr().cast_mut())
                                as i32)
                                != 0
                                && selection_count() != 0
                                && !selected0
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let shown: bool = visible(plan(), &raw mut key as *mut i8, dim);
                            let locked: bool = layer_locked(&raw mut key as *mut i8);
                            let g: *mut Json = group_row(
                                b,
                                null_mut::<Json>(),
                                &raw mut gid as *mut i8,
                                if (*category as i32) != 0 {
                                    category
                                } else {
                                    c"Other".as_ptr().cast_mut()
                                },
                                true,
                            );
                            snprintf(
                                &raw mut label as *mut i8,
                                size_of::<[i8; 1024]>(),
                                c"[%c] %s%s%s".as_ptr().cast_mut(),
                                if (shown as i32) != 0 { 120 } else { 32 },
                                text(o, c"name".as_ptr().cast_mut()),
                                if (locked as i32) != 0 {
                                    c" (locked)".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                                if (selected0 as i32) != 0 {
                                    c" (selected)".as_ptr().cast_mut()
                                } else {
                                    c"".as_ptr().cast_mut()
                                },
                            );
                            let row: *mut Json = new_row(
                                b,
                                g,
                                NODE_LAYER,
                                &raw mut key as *mut i8,
                                &raw mut label as *mut i8,
                            );
                            if !row.is_null() {
                                let mut hint: [i8; 280] = [0; 280];
                                snprintf(
                                    &raw mut hint as *mut i8,
                                    size_of::<[i8; 280]>(),
                                    c"%d objects, %d selected. Plan %s, 3D %s. %s"
                                        .as_ptr()
                                        .cast_mut(),
                                    num(stat, c"total".as_ptr().cast_mut()) as i32,
                                    num(stat, c"selected".as_ptr().cast_mut()) as i32,
                                    if (visible(plan(), &raw mut key as *mut i8, false) as i32) != 0
                                    {
                                        c"on".as_ptr().cast_mut()
                                    } else {
                                        c"off".as_ptr().cast_mut()
                                    },
                                    if (visible(plan(), &raw mut key as *mut i8, true) as i32) != 0
                                    {
                                        c"on".as_ptr().cast_mut()
                                    } else {
                                        c"off".as_ptr().cast_mut()
                                    },
                                    if (locked as i32) != 0 {
                                        c"Locked. Right-click to unlock.".as_ptr().cast_mut()
                                    } else {
                                        c"Right-click for layer options.".as_ptr().cast_mut()
                                    },
                                );
                                setstr(row, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    drop(created);
    drop(stats);
    command_row(
        b,
        null_mut::<Json>(),
        MANAGE_LAYERS,
        c"Layer Display Options...".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    command_row(
        b,
        null_mut::<Json>(),
        NEW_LAYER,
        c"New Layer...".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
}

unsafe fn history_rows(b: *mut Browser) {
    EnableWindow((*b).home, (app().doc.get().current > 0) as i32);
    EnableWindow(
        (*b).favorite,
        ((app().doc.get().current < app().doc.get().last) as i32),
    );
    if app().doc.get().max_undos == 0 {
        command_row(
            b,
            null_mut::<Json>(),
            PREFERENCES,
            c"Undo is turned off".as_ptr().cast_mut(),
            c"Open Preferences and choose General to enable Undo."
                .as_ptr()
                .cast_mut(),
        );
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i <= app().doc.get().last {
            {
                let s: *mut Snapshot =
                    (&raw mut (*app().doc.as_ptr()).history as *mut Snapshot).offset(i as isize);
                let mut label: [i8; 260] = [0; 260];
                let mut key: [i8; 48] = [0; 48];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 48]>(),
                    c"step:%d".as_ptr().cast_mut(),
                    i,
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 260]>(),
                    c"%s%d. %s  %s%s".as_ptr().cast_mut(),
                    if i == app().doc.get().current {
                        c"Current: ".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    i,
                    &raw mut (*s).time_label as *mut i8,
                    &raw mut (*s).label as *mut i8,
                    if (*s).revision == app().doc.get().saved {
                        c" (saved)".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                );
                if !match_label(b, &raw mut label as *mut i8, null_mut::<i8>()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let r: *mut Json = new_row(
                    b,
                    null_mut::<Json>(),
                    NODE_STEP,
                    &raw mut key as *mut i8,
                    &raw mut label as *mut i8,
                );
                setnum(r, c"step".as_ptr().cast_mut(), i as f64);
                setstr(
                    r,
                    c"hint".as_ptr().cast_mut(),
                    if i <= app().doc.get().current {
                        c"Return to this step. You can redo later steps until the next edit."
                            .as_ptr()
                            .cast_mut()
                    } else {
                        c"Redo through this step.".as_ptr().cast_mut()
                    },
                );
                if i == app().doc.get().current {
                    mark_open(b, r, true);
                    snprintf(
                        &raw mut (*b).selected as *mut i8,
                        size_of::<[i8; 1024]>(),
                        c"%s".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn info_row(b: *mut Browser, g: *mut Json, key: *mut i8, label: *mut i8, value: *mut i8) {
    if (*value) == 0 {
        return;
    }
    let mut line: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut line as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s   %s".as_ptr().cast_mut(),
        label,
        value,
    );
    if match_label(b, &raw mut line as *mut i8, null_mut::<i8>()) {
        new_row(b, g, NODE_INFO, key, &raw mut line as *mut i8);
    }
}

const B_VALUE: i32 = 76;
const B_OPTION: i32 = 77;
unsafe fn property_units(kind: i32) -> i32 {
    return if kind == ROOF_PITCH
        && (flag(settings(plan()), c"roofPitchDegrees".as_ptr().cast_mut()) as i32) != 0
    {
        PITCH_ANGLE
    } else {
        kind
    };
}

unsafe fn property_value(m: *mut Json, value: *mut i8) {
    let v0: *mut Json = get(m, c"value".as_ptr().cast_mut());
    let kind: i32 = property_units(num(m, c"type".as_ptr().cast_mut()) as i32);
    let n: f64 = num(m, c"value".as_ptr().cast_mut());
    if flag(m, c"mixed".as_ptr().cast_mut()) {
        strcpy(value, c"Multiple values".as_ptr().cast_mut());
        return;
    }
    if kind == CHECK_BOX {
        strcpy(
            value,
            if (flag(m, c"value".as_ptr().cast_mut()) as i32) != 0 {
                c"Yes".as_ptr().cast_mut()
            } else {
                c"No".as_ptr().cast_mut()
            },
        );
    } else if kind == CHOICE {
        let item: *mut Json = find_id(get(m, c"items".as_ptr().cast_mut()), str(v0));
        snprintf(
            value,
            4096usize,
            c"%s".as_ptr().cast_mut(),
            if !item.is_null() {
                text(item, c"label".as_ptr().cast_mut())
            } else {
                str(v0)
            },
        );
    } else if kind == LABEL || kind == HEX_COLOR {
        snprintf(value, 4096usize, c"%s".as_ptr().cast_mut(), str(v0));
    } else if kind == DISTANCE || kind == POSITIVE {
        plan_length(value, n, plan());
    } else if kind == PAPER_LENGTH || kind == PAPER_HEIGHT {
        format_measurement(
            value,
            if kind == PAPER_HEIGHT {
                ((n * 0.718f64) / 72.0f64)
            } else {
                n
            },
            if units(plan()) >= MM { MM } else { INCHES },
            64,
            1,
        );
    } else {
        snprintf(
            value,
            4096usize,
            c"%.10g".as_ptr().cast_mut(),
            if kind == DEGREES {
                ((n * 180.0f64) / 3.141592653589793f64)
            } else {
                (if kind == PITCH_ANGLE {
                    ((atan(n / 12.0f64) * 180.0f64) / 3.141592653589793f64)
                } else {
                    n
                })
            },
        );
    }
}

unsafe fn property_field_rows(b: *mut Browser) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*b).fields) {
            {
                let m: *mut Json = at((*b).fields, i);
                let kind: i32 = num(m, c"type".as_ptr().cast_mut()) as i32;
                if kind == ACTION_FIELD || kind == READ_FIELD {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let section: *mut i8 = text(m, c"page".as_ptr().cast_mut());
                let mut value: [i8; 4096] = [0; 4096];
                let mut line: [i8; 1024] = [0; 1024];
                let mut page: [i8; 1100] = [0; 1100];
                let mut key: [i8; 1100] = [0; 1100];
                property_value(m, &raw mut value as *mut i8);
                let suffix: *mut i8 = if kind == ROOF_PITCH {
                    (if property_units(kind) == PITCH_ANGLE {
                        c" (degrees)".as_ptr().cast_mut()
                    } else {
                        c" (in 12)".as_ptr().cast_mut()
                    })
                } else {
                    c"".as_ptr().cast_mut()
                };
                format_utf8!(
                    ((&raw mut line) as *mut i8),
                    size_of::<[i8; 1024]>(),
                    c"%s%s   %.800s".as_ptr().cast_mut(),
                    text(m, c"label".as_ptr().cast_mut()),
                    suffix,
                    ((&raw mut value) as *mut i8)
                );
                if !match_label(b, &raw mut line as *mut i8, section) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                snprintf(
                    &raw mut page as *mut i8,
                    size_of::<[i8; 1100]>(),
                    c"page:%s".as_ptr().cast_mut(),
                    section,
                );
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 1100]>(),
                    c"prop:%s".as_ptr().cast_mut(),
                    (*m).key,
                );
                let g: *mut Json = group_row(
                    b,
                    null_mut::<Json>(),
                    &raw mut page as *mut i8,
                    section,
                    true,
                );
                let r: *mut Json = new_row(
                    b,
                    g,
                    NODE_FIELD,
                    &raw mut key as *mut i8,
                    &raw mut line as *mut i8,
                );
                if !r.is_null() {
                    setstr(r, c"field".as_ptr().cast_mut(), (*m).key);
                }
            }
            i += 1;
        }
    }
}

unsafe fn floor_property_rows(b: *mut Browser) {
    let level: *mut Json = floor_data();
    let mut f: [Setting; 3] = [
        Setting {
            page: wide_ptr!("Floor"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Floor name"),
            type_: LABEL,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Ceiling height"),
            type_: POSITIVE,
            initial: 96.0f64,
            min: (if (is(
                level,
                c"kind".as_ptr().cast_mut(),
                c"floor".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                24
            } else {
                1
            }) as f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Floor"),
            path: c"floorThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Floor thickness"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..Default::default()
        },
    ];
    (*b).fields = node(OBJECT);
    let mut g: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"page:Floor".as_ptr().cast_mut(),
        text(level, c"name".as_ptr().cast_mut()),
        true,
    );
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32)) {
            {
                let m: *mut Json = put((*b).fields, f[i as usize].path, node(OBJECT));
                let mut label: [i8; 128] = [0; 128];
                WideCharToMultiByte(
                    65001u32,
                    0u32,
                    f[i as usize].label,
                    -1i32,
                    &raw mut label as *mut i8,
                    (size_of::<[i8; 128]>() as i32),
                    null_mut::<i8>(),
                    null_mut::<i32>(),
                );
                setstr(m, c"page".as_ptr().cast_mut(), c"Floor".as_ptr().cast_mut());
                setstr(m, c"label".as_ptr().cast_mut(), &raw mut label as *mut i8);
                setnum(m, c"type".as_ptr().cast_mut(), f[i as usize].type_ as f64);
                setnum(m, c"min".as_ptr().cast_mut(), f[i as usize].min);
                setnum(m, c"max".as_ptr().cast_mut(), f[i as usize].max);
                put(
                    m,
                    c"value".as_ptr().cast_mut(),
                    copy(get(level, f[i as usize].path)),
                );
            }
            i += 1;
        }
    }
    property_field_rows(b);
    let mut value: [i8; 64] = [0; 64];
    plan_length(
        &raw mut value as *mut i8,
        num(level, c"elevation".as_ptr().cast_mut()),
        plan(),
    );
    info_row(
        b,
        g,
        c"elevation".as_ptr().cast_mut(),
        c"Floor elevation".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut all: f64 = 0.0f64;
    let mut current: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let mut rooms: Faces = if app().level.get() == i {
                    app().faces.get()
                } else {
                    detect(plan(), id(at(levels, i)))
                };
                let mut area: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    while j < rooms.n {
                        area += (*rooms.room.offset(j as isize)).area;
                        j += 1;
                    }
                }
                all += area;
                if app().level.get() == i {
                    current = area;
                } else {
                    free_faces(&raw mut rooms);
                }
            }
            i += 1;
        }
    }
    g = group_row(
        b,
        null_mut::<Json>(),
        c"totals".as_ptr().cast_mut(),
        c"Plan totals".as_ptr().cast_mut(),
        true,
    );
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 64]>(),
        c"%d".as_ptr().cast_mut(),
        app().faces.get().n,
    );
    info_row(
        b,
        g,
        c"roomCount".as_ptr().cast_mut(),
        c"Rooms on this floor".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    format_area(&raw mut value as *mut i8, current, units(plan()));
    info_row(
        b,
        g,
        c"floorArea".as_ptr().cast_mut(),
        c"Area on this floor".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 64]>(),
        c"%d".as_ptr().cast_mut(),
        count(levels),
    );
    info_row(
        b,
        g,
        c"floorCount".as_ptr().cast_mut(),
        c"Floors".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    format_area(&raw mut value as *mut i8, all, units(plan()));
    info_row(
        b,
        g,
        c"planArea".as_ptr().cast_mut(),
        c"Total interior area".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
}

unsafe fn selection_actions(b: *mut Browser, g: *mut Json) {
    let n: i32 = selection_count();
    if n < 2 {
        return;
    }
    let counts: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut kind: *mut i8 = entity_group(plan(), selected_at(i));
                if (*kind) == 0 {
                    kind = c"items".as_ptr().cast_mut();
                }
                setnum(counts, kind, num(counts, kind) + 1.0f64);
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < count(counts) {
            {
                let o: *mut Json = at(counts, j);
                let mut label: [i8; 160] = [0; 160];
                let mut key: [i8; 160] = [0; 160];
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"%d %s".as_ptr().cast_mut(),
                    (*o).number as i32,
                    (*o).key,
                );
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"summary:%s".as_ptr().cast_mut(),
                    (*o).key,
                );
                if match_label(b, &raw mut label as *mut i8, null_mut::<i8>()) {
                    new_row(
                        b,
                        g,
                        NODE_INFO,
                        &raw mut key as *mut i8,
                        &raw mut label as *mut i8,
                    );
                }
            }
            j += 1;
        }
    }
    drop(counts);
    command_row(
        b,
        g,
        ROTATE_ITEM,
        c"Rotate 90 degrees".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    command_row(
        b,
        g,
        DELETE_ITEM,
        c"Delete selected objects".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
}

unsafe fn property_item(b: *mut Browser, row: *mut Json) -> *mut Json {
    return (if num(row, c"type".as_ptr().cast_mut()) == (NODE_FIELD as f64) {
        get((*b).fields, text(row, c"field".as_ptr().cast_mut()))
    } else {
        null_mut::<Json>()
    });
}

unsafe fn property_input(b: *mut Browser, m: *mut Json) -> *mut c_void {
    let kind: i32 = num(m, c"type".as_ptr().cast_mut()) as i32;
    return if kind == CHECK_BOX || kind == CHOICE {
        (*b).option
    } else {
        (*b).value
    };
}

unsafe fn property_load(b: *mut Browser, m: *mut Json) {
    if (*b).value.is_null() {
        return;
    }
    if m.is_null() {
        ShowWindow((*b).value, 0);
        ShowWindow((*b).option, 0);
        return;
    }
    let mixed: bool = flag(m, c"mixed".as_ptr().cast_mut());
    let input: *mut c_void = property_input(b, m);
    if input == (*b).option {
        ((SendMessageW(input, 331u32, 0u64, 0i64) as u32) as i32);
        let mut cur: i32 = -1i32;
        if (num(m, c"type".as_ptr().cast_mut()) as i32) == CHECK_BOX {
            ((SendMessageW(input, 323u32, 0u64, wide_ptr!("No") as i64) as u32) as i32);
            ((SendMessageW(input, 323u32, 0u64, wide_ptr!("Yes") as i64) as u32) as i32);
            cur = flag(m, c"value".as_ptr().cast_mut()) as i32;
        } else {
            let list: *mut Json = get(m, c"items".as_ptr().cast_mut());
            {
                let mut i: i32 = 0;
                while i < count(list) {
                    {
                        let item: *mut Json = at(list, i);
                        let mut label: [u16; 512] = [0; 512];
                        wide(
                            &raw mut label as *mut u16,
                            ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                            text(item, c"label".as_ptr().cast_mut()),
                        );
                        let index: i32 =
                            (SendMessageW(input, 323u32, 0u64, (&raw mut label as *mut u16) as i64)
                                as u32) as i32;
                        if index >= 0 {
                            ((SendMessageW(input, 337u32, index as u64, i as i64) as u32) as i32);
                        }
                        if is(m, c"value".as_ptr().cast_mut(), id(item)) {
                            cur = index;
                        }
                    }
                    i += 1;
                }
            }
        }
        ((SendMessageW(
            input,
            334u32,
            (if (mixed as i32) != 0 { (-1i32) } else { cur }) as u64,
            0i64,
        ) as u32) as i32);
    } else {
        let mut raw: [i8; 4096] = [0; 4096];
        let mut label: [u16; 1024] = [0; 1024];
        property_value(m, &raw mut raw as *mut i8);
        wide(
            &raw mut label as *mut u16,
            ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
            &raw mut raw as *mut i8,
        );
        SetWindowTextW(
            input,
            if (mixed as i32) != 0 {
                wide_ptr!("")
            } else {
                (&raw mut label as *mut u16)
            },
        );
        SendMessageW(input, 185u32, 0u64, 0i64);
        SendMessageW(
            input,
            (5376 + 1) as u32,
            1u64,
            (if (mixed as i32) != 0 {
                wide_ptr!("Multiple values")
            } else {
                wide_ptr!("")
            }) as i64,
        );
    }
    EnableWindow((*b).use_, 0);
}

unsafe fn property_focus(b: *mut Browser, m: *mut Json) {
    let input: *mut c_void = property_input(b, m);
    SetFocus(input);
    if input == (*b).value {
        SendMessageW(input, 177u32, 0u64, -1i32 as i64);
    }
}

// Placement choices affect the live tool. They never become plan settings.

unsafe fn tool_choice_field(
    b: *mut Browser,
    key: *mut i8,
    label: *mut i8,
    value: *mut i8,
) -> *mut Json {
    let m: *mut Json = put((*b).fields, key, node(OBJECT));
    setstr(
        m,
        c"page".as_ptr().cast_mut(),
        c"Placement".as_ptr().cast_mut(),
    );
    setstr(m, c"label".as_ptr().cast_mut(), label);
    setnum(m, c"type".as_ptr().cast_mut(), CHOICE as f64);
    setstr(m, c"value".as_ptr().cast_mut(), value);
    setbool(m, c"tool".as_ptr().cast_mut(), true);
    return put(m, c"items".as_ptr().cast_mut(), node(ARRAY));
}

unsafe fn tool_option(choices: *mut Json, key: *mut i8, label: *mut i8) {
    let item: *mut Json = push(choices, node(OBJECT));
    setstr(item, c"id".as_ptr().cast_mut(), key);
    setstr(item, c"label".as_ptr().cast_mut(), label);
}

unsafe fn in_cabinet_family(cmd: i32, k: *mut Json) -> bool {
    if cmd == CAB_BASE || cmd == CAB_WALL {
        return !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"filler".as_ptr().cast_mut(),
        ) && (is(
            k,
            c"family".as_ptr().cast_mut(),
            if cmd == CAB_BASE {
                c"base".as_ptr().cast_mut()
            } else {
                c"wall".as_ptr().cast_mut()
            },
        ) as i32)
            != 0;
    }
    if cmd == CAB_TALL {
        return (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"tall".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !is(
                k,
                c"type".as_ptr().cast_mut(),
                c"filler".as_ptr().cast_mut(),
            );
    }
    if cmd == CAB_VANITY {
        return (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"vanity".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(k, c"type".as_ptr().cast_mut(), c"linen".as_ptr().cast_mut()) as i32) != 0;
    }
    return k == cabinet_type(app().item.get());
}

unsafe fn placement_size() -> *mut Json {
    let size: *mut Json = node(OBJECT);
    setstr(size, c"catalogId".as_ptr().cast_mut(), id(app().item.get()));
    cabinet_size(plan(), size);
    return size;
}

unsafe fn width_option(options: *mut Json, width: f64) {
    let mut key: [i8; 48] = [0; 48];
    let mut label: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 48]>(),
        c"%.12g".as_ptr().cast_mut(),
        width,
    );
    if find_id(options, &raw mut key as *mut i8).is_null() {
        plan_length(&raw mut label as *mut i8, width, plan());
        tool_option(options, &raw mut key as *mut i8, &raw mut label as *mut i8);
    }
}

unsafe fn placement_choices(b: *mut Browser, g: *mut Json) {
    if app().tool.get() == WIRE {
        let choices: *mut Json = tool_choice_field(
            b,
            c"$from".as_ptr().cast_mut(),
            c"Connect each device from".as_ptr().cast_mut(),
            if (app().wire_star.get() as i32) != 0 {
                c"star".as_ptr().cast_mut()
            } else {
                c"chain".as_ptr().cast_mut()
            },
        );
        tool_option(
            choices,
            c"chain".as_ptr().cast_mut(),
            c"Previous device (daisy chain)".as_ptr().cast_mut(),
        );
        tool_option(
            choices,
            c"star".as_ptr().cast_mut(),
            c"First device (home run)".as_ptr().cast_mut(),
        );
        if !app().wire_first.get().is_null() {
            command_row(
                b,
                g,
                SELECT_TOOL,
                c"Finish Wiring".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
    }
    if (*mep_tool_kind(app().variant.get())) != 0 {
        let kinds: *mut Json = property(scene_library().data, c"mep.kinds".as_ptr().cast_mut());
        let kind: *mut Json = find_id(kinds, mep_tool_kind(app().variant.get()));
        let choices: *mut Json = tool_choice_field(
            b,
            c"$system".as_ptr().cast_mut(),
            c"System".as_ptr().cast_mut(),
            id(kind),
        );
        {
            let mut i: i32 = 0;
            while i < count(kinds) {
                {
                    let k: *mut Json = at(kinds, i);
                    if is(
                        k,
                        c"family".as_ptr().cast_mut(),
                        text(kind, c"family".as_ptr().cast_mut()),
                    ) {
                        tool_option(choices, id(k), text(k, c"title".as_ptr().cast_mut()));
                    }
                }
                i += 1;
            }
        }
    }
    if app().tool.get() != PLACE || app().item.get().is_null() {
        return;
    }
    if app().variant.get() == EL_OUTLET {
        command_row(
            b,
            g,
            EL_AUTO_OUTLET,
            c"Auto Place Outlets".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
    }
    let mut size: *mut Json = null_mut::<Json>();
    let type_: *mut Json = cabinet_type(app().item.get());
    if !type_.is_null() {
        let types: *mut Json =
            property(scene_library().data, c"cabinets.types".as_ptr().cast_mut());
        let choices: *mut Json = tool_choice_field(
            b,
            c"$item".as_ptr().cast_mut(),
            c"Type".as_ptr().cast_mut(),
            id(app().item.get()),
        );
        {
            let mut i: i32 = 0;
            while i < count(types) {
                {
                    let item: *mut Json = at(types, i);
                    if in_cabinet_family(app().variant.get(), item) {
                        tool_option(choices, id(item), text(item, c"name".as_ptr().cast_mut()));
                    }
                }
                i += 1;
            }
        }
        size = placement_size();
        let def: f64 = num(size, c"width".as_ptr().cast_mut());
        let current: f64 = number(app().tool_options.get(), c"width".as_ptr().cast_mut(), def);
        setnum(size, c"width".as_ptr().cast_mut(), current);
        let mut key: [i8; 48] = [0; 48];
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 48]>(),
            c"%.12g".as_ptr().cast_mut(),
            current,
        );
        let widths: *mut Json = get(type_, c"widths".as_ptr().cast_mut());
        let options: *mut Json = tool_choice_field(
            b,
            c"$width".as_ptr().cast_mut(),
            c"Width".as_ptr().cast_mut(),
            &raw mut key as *mut i8,
        );
        {
            let mut i: i32 = 0;
            while i < count(widths) {
                width_option(options, (*at(widths, i)).number);
                i += 1;
            }
        }
        width_option(options, def);
        width_option(options, current);
    } else if app().variant.get() == STRUCT_COLUMN || app().variant.get() == STRUCT_SOFFIT {
        let items: *mut Json = get(scene_library().data, c"items".as_ptr().cast_mut());
        let choices: *mut Json = tool_choice_field(
            b,
            c"$item".as_ptr().cast_mut(),
            c"Style".as_ptr().cast_mut(),
            id(app().item.get()),
        );
        {
            let mut i: i32 = 0;
            while i < count(items) {
                {
                    let item: *mut Json = at(items, i);
                    if is(
                        item,
                        c"category".as_ptr().cast_mut(),
                        text(app().item.get(), c"category".as_ptr().cast_mut()),
                    ) {
                        tool_option(choices, id(item), text(item, c"name".as_ptr().cast_mut()));
                    }
                }
                i += 1;
            }
        }
    }
    let mut w: [i8; 64] = [0; 64];
    let mut d: [i8; 64] = [0; 64];
    let mut h: [i8; 64] = [0; 64];
    let mut label: [i8; 224] = [0; 224];
    let item: *mut Json = if !size.is_null() {
        size
    } else {
        app().item.get()
    };
    plan_length(
        &raw mut w as *mut i8,
        num(item, c"width".as_ptr().cast_mut()),
        plan(),
    );
    plan_length(
        &raw mut d as *mut i8,
        num(item, c"depth".as_ptr().cast_mut()),
        plan(),
    );
    if app().variant.get() == STRUCT_COLUMN || app().variant.get() == STRUCT_SOFFIT {
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 224]>(),
            c"%s x %s".as_ptr().cast_mut(),
            &raw mut w as *mut i8,
            &raw mut d as *mut i8,
        );
        info_row(
            b,
            g,
            c"size".as_ptr().cast_mut(),
            c"Size".as_ptr().cast_mut(),
            &raw mut label as *mut i8,
        );
        if app().variant.get() == STRUCT_COLUMN {
            info_row(
                b,
                g,
                c"height".as_ptr().cast_mut(),
                c"Height".as_ptr().cast_mut(),
                c"Floor to ceiling".as_ptr().cast_mut(),
            );
        } else {
            plan_length(
                &raw mut h as *mut i8,
                num(item, c"elevation".as_ptr().cast_mut()),
                plan(),
            );
            snprintf(
                &raw mut label as *mut i8,
                size_of::<[i8; 224]>(),
                c"Bottom at %s, up to the ceiling".as_ptr().cast_mut(),
                &raw mut h as *mut i8,
            );
            info_row(
                b,
                g,
                c"height".as_ptr().cast_mut(),
                c"Height".as_ptr().cast_mut(),
                &raw mut label as *mut i8,
            );
        }
    } else {
        plan_length(
            &raw mut h as *mut i8,
            num(item, c"height".as_ptr().cast_mut()),
            plan(),
        );
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 224]>(),
            c"%s x %s x %s".as_ptr().cast_mut(),
            &raw mut w as *mut i8,
            &raw mut d as *mut i8,
            &raw mut h as *mut i8,
        );
        info_row(
            b,
            g,
            c"size".as_ptr().cast_mut(),
            c"Size".as_ptr().cast_mut(),
            &raw mut label as *mut i8,
        );
    }
    drop(size);
    command_row(
        b,
        g,
        ROTATE_ITEM,
        c"Rotate 90 degrees".as_ptr().cast_mut(),
        c"Rotate the next placement.".as_ptr().cast_mut(),
    );
    command_row(
        b,
        g,
        SELECT_TOOL,
        c"Done".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    command_row(
        b,
        g,
        LIBRARY_PANEL,
        c"Open Library Browser".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
}

unsafe fn apply_tool_choice(key: *mut i8, value: *mut i8) -> bool {
    if strcmp(key, c"$paintLayer".as_ptr().cast_mut()) == 0 && app().edit_mode.get() == LAYER_PAINT
    {
        if strlen(value) >= size_of::<[i8; 512]>() {
            return false;
        }
        snprintf(
            app().picked_layer.as_ptr().cast::<i8>(),
            size_of::<[i8; 512]>(),
            c"%s".as_ptr().cast_mut(),
            value,
        );
    } else if strcmp(key, c"$from".as_ptr().cast_mut()) == 0 && app().tool.get() == WIRE {
        app()
            .wire_star
            .set(strcmp(value, c"star".as_ptr().cast_mut()) == 0);
    } else if strcmp(key, c"$system".as_ptr().cast_mut()) == 0 {
        let mut commands: [i32; 8] = [
            COLD,
            HOT,
            DRAIN,
            PIPE_VENT,
            PIPE_GAS,
            DUCT,
            DUCT_RETURN,
            DUCT_FLEX,
        ];
        let mut cmd: i32 = 0;
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[i32; 8]>() / size_of::<i32>()) as i32)) {
                if strcmp(mep_tool_kind(commands[i as usize]), value) == 0 {
                    cmd = commands[i as usize];
                }
                i += 1;
            }
        }
        if cmd == 0 || (*mep_tool_kind(app().variant.get())) == 0 {
            return false;
        }
        app().variant.set(cmd);
        app().tool.set(if cmd == DUCT_RETURN || cmd == DUCT_FLEX {
            DUCT
        } else {
            (if cmd == PIPE_VENT || cmd == PIPE_GAS {
                COLD
            } else {
                cmd
            })
        });
        snprintf(
            app().action.as_ptr().cast::<i8>(),
            size_of::<[i8; 128]>(),
            c"%s".as_ptr().cast_mut(),
            action_name(cmd),
        );
    } else if strcmp(key, c"$item".as_ptr().cast_mut()) == 0 && app().tool.get() == PLACE {
        let item: *mut Json = get(
            get(scene_library().data, c"items".as_ptr().cast_mut()),
            value,
        );
        if item.is_null() {
            return false;
        }
        choose_placement_item(item);
    } else if strcmp(key, c"$width".as_ptr().cast_mut()) == 0
        && app().tool.get() == PLACE
        && !cabinet_type(app().item.get()).is_null()
    {
        let width: f64 = strtod(value, null_mut::<*mut i8>());
        if (!(fpclassify(2, 1, -1i32, -2i32, 0, width as f64) <= 0)
            || width < 0.25f64
            || width > 600.0f64)
        {
            return false;
        }
        let size: *mut Json = placement_size();
        if fabs(num(size, c"width".as_ptr().cast_mut()) - width) < 0.0001f64 {
            unset(app().tool_options.get(), c"width".as_ptr().cast_mut());
        } else {
            if app().tool_options.get().is_null() {
                app().tool_options.set(node(OBJECT));
            }
            setnum(
                app().tool_options.get(),
                c"width".as_ptr().cast_mut(),
                width,
            );
        }
        drop(size);
    } else {
        return false;
    }
    return true;
}

unsafe fn property_apply(b: *mut Browser) {
    let m: *mut Json = property_item(b, current_row(b));
    if m.is_null() || ((*b).filling as i32) != 0 || IsWindowEnabled((*b).use_) == 0 {
        return;
    }
    let kind: i32 = num(m, c"type".as_ptr().cast_mut()) as i32;
    let mut value: *mut Json = null_mut::<Json>();
    if property_input(b, m) == (*b).option {
        let pos: i32 = (SendMessageW((*b).option, 327u32, 0u64, 0i64) as u32) as i32;
        if pos < 0 {
            return;
        }
        if kind == CHECK_BOX {
            value = node(J_BOOL);
            (*value).number = ((pos != 0) as i32) as f64;
        } else {
            let item: *mut Json = at(
                get(m, c"items".as_ptr().cast_mut()),
                ((SendMessageW((*b).option, 336u32, pos as u64, 0i64) as u64) as i64) as i32,
            );
            if item.is_null() {
                return;
            }
            value = string_value(id(item));
        }
    } else {
        let mut buf: [u16; 1024] = [0; 1024];
        let mut input: [i8; 4096] = [0; 4096];
        GetWindowTextW(
            (*b).value,
            &raw mut buf as *mut u16,
            ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
        );
        if (flag(m, c"mixed".as_ptr().cast_mut()) as i32) != 0
            && (no_change_text(&raw mut buf as *mut u16) as i32) != 0
        {
            property_load(b, m);
            SetFocus((*b).tree);
            return;
        }
        let mut f: Setting = Setting {
            type_: property_units(kind),
            min: num(m, c"min".as_ptr().cast_mut()),
            max: num(m, c"max".as_ptr().cast_mut()),
            ..Default::default()
        };
        if (WideCharToMultiByte(
            65001u32,
            128u32,
            &raw mut buf as *mut u16,
            -1i32,
            &raw mut input as *mut i8,
            (size_of::<[i8; 4096]>() as i32),
            null_mut::<i8>(),
            null_mut::<i32>(),
        ) == 0
            || !parse_setting(
                &raw mut f,
                &raw mut input as *mut i8,
                units(plan()),
                &raw mut value,
            ))
        {
            SetWindowTextW(
                (*b).info,
                wide_ptr!("Enter a valid value within the allowed range."),
            );
            property_focus(b, m);
            return;
        }
    }
    let changes: *mut Json = node(OBJECT);
    put(changes, (*m).key, value);
    let local: bool = flag(m, c"tool".as_ptr().cast_mut());
    if (*b).placement == 0 && !local {
        format_utf8!(
            ((app().action.as_ptr()) as *mut i8),
            size_of::<[i8; 128]>(),
            c"Change %.80s".as_ptr().cast_mut(),
            text(m, c"label".as_ptr().cast_mut())
        );
    }
    let mut ok: bool = false;
    if !app().sel.get().is_null() && app().tool.get() != WIRE && !local {
        ok = apply_selection_fields(changes);
    } else if (*b).placement != 0 || (local as i32) != 0 {
        ok = (if (local as i32) != 0 {
            (apply_tool_choice((*m).key, str(value)) as i32)
        } else {
            (visit_placement((*b).placement, (*b).fields, changes) as i32)
        }) != 0;
        if ok {
            browser_refresh(P_PROPERTIES, true);
            update_ui();
            redraw();
        }
    } else if (*(&raw mut (*b).defaults_key as *mut i8)) != 0 {
        ok = visit_defaults(&raw mut (*b).defaults_key as *mut i8, (*b).fields, changes);
        changed(ok);
    } else {
        ok = floor_settings(plan(), app().level.get(), changes);
        if ok {
            changed(true);
        }
    }
    drop(changes);
    if !ok {
        SetWindowTextW(
            (*b).info,
            wide_ptr!("This setting does not fit. Check the dimensions and try again."),
        );
        property_focus(b, property_item(b, current_row(b)));
    } else {
        SetFocus((*b).tree);
    }
}

unsafe fn placement_command() -> i32 {
    if app().tool.get() == PAINT_TOOL {
        return MAT_OPTIONS;
    }
    if opening_tool() {
        return NEW_OPENING_OPTIONS;
    }
    if app().tool.get() == STAIR {
        return NEW_STAIR_OPTIONS;
    }
    if site_placement(app().variant.get()) {
        return NEW_SITE_OPTIONS;
    }
    if app().tool.get() == BEAM && app().variant.get() == 0 {
        return NEW_BEAM_OPTIONS;
    }
    if app().variant.get() == DECK
        || app().variant.get() == PATIO
        || app().variant.get() == DRAW_PORCH
    {
        return NEW_DECK_OPTIONS;
    }
    if (roof_placement() as i32) != 0
        && app().variant.get() != DORMER
        && app().variant.get() != FLOAT_DORMER
    {
        return NEW_ROOF_OPTIONS;
    }
    if !wall_preset(app().tool.get(), app().variant.get()).is_null() {
        return NEW_WALL_OPTIONS;
    }
    return 0;
}

unsafe fn next_placement(b: *mut Browser) {
    let cmd: i32 = (*b).placement;
    let mut heading: *mut i8 = action_name(if app().variant.get() != 0 {
        app().variant.get()
    } else {
        app().tool.get()
    });
    if (*heading) == 0 {
        heading = c"New placement".as_ptr().cast_mut();
    }
    let g: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"placement".as_ptr().cast_mut(),
        heading,
        true,
    );
    (*b).fields = node(OBJECT);
    if !visit_placement(cmd, (*b).fields, null_mut::<Json>()) {
        drop((*b).fields);
        (*b).fields = null_mut::<Json>();
    }
    'cases1: {
        match cmd {
            MAT_OPTIONS => {
                info_row(
                    b,
                    g,
                    c"material".as_ptr().cast_mut(),
                    c"Material".as_ptr().cast_mut(),
                    if !paint_current().is_null() {
                        text(paint_current(), c"name".as_ptr().cast_mut())
                    } else {
                        c"Default".as_ptr().cast_mut()
                    },
                );
                command_row(
                    b,
                    g,
                    cmd,
                    c"Material Painter Settings...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                command_row(
                    b,
                    g,
                    MATERIAL_PANEL,
                    c"Open Materials Library".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                command_row(
                    b,
                    g,
                    PAINT_PICK,
                    c"Pick a Material".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                command_row(
                    b,
                    g,
                    MAT_RESTORE,
                    c"Use Default Material".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
            }
            NEW_WALL_OPTIONS => {
                let rail: bool = app().variant.get() == DRAW_RAILING;
                let foundation: bool =
                    app().tool.get() == FOUNDATION || app().variant.get() == SLAB_FOOTING;
                let preset: *mut WallPreset = wall_preset(app().tool.get(), app().variant.get());
                command_row(
                    b,
                    g,
                    cmd,
                    if (rail as i32) != 0 {
                        c"New Railing Settings...".as_ptr().cast_mut()
                    } else {
                        c"New Wall Settings...".as_ptr().cast_mut()
                    },
                    null_mut::<i8>(),
                );
                if (rail as i32) != 0
                    || (!preset.is_null()
                        && ((*preset).width != 0.0
                            || (*preset).height != 0.0
                            || (*preset).kind != 0))
                {
                    command_row(
                        b,
                        g,
                        RESET_WALL_OPTIONS,
                        c"Use Plan Defaults".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                }
                if foundation {
                    command_row(
                        b,
                        g,
                        FOUNDATION_DEFAULTS,
                        c"Foundation Defaults...".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                } else if rail {
                    command_row(
                        b,
                        g,
                        STAIR_DEFAULTS,
                        c"Stair and Ramp Defaults...".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                } else {
                    command_row(
                        b,
                        g,
                        WALL_DEFAULTS,
                        c"Wall Defaults...".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                }
                break 'cases1;
            }
            NEW_OPENING_OPTIONS => {
                let opening: *mut Json = opening_preset();
                if get((*b).fields, c"style".as_ptr().cast_mut()).is_null() {
                    info_row(
                        b,
                        g,
                        c"style".as_ptr().cast_mut(),
                        c"Style".as_ptr().cast_mut(),
                        text(
                            definition(scene_library(), opening),
                            c"label".as_ptr().cast_mut(),
                        ),
                    );
                }
                drop(opening);
                command_row(
                    b,
                    g,
                    cmd,
                    c"New Opening Settings...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                if !get(app().tool_options.get(), c"width".as_ptr().cast_mut()).is_null()
                    || !get(app().tool_options.get(), c"height".as_ptr().cast_mut()).is_null()
                    || !get(app().tool_options.get(), c"sill".as_ptr().cast_mut()).is_null()
                {
                    command_row(
                        b,
                        g,
                        RESET_OPENING_OPTIONS,
                        c"Use Plan Defaults".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                }
                command_row(
                    b,
                    g,
                    OPENING_DEFAULTS,
                    c"Door and Window Defaults...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                break 'cases1;
            }
            NEW_BEAM_OPTIONS => {
                let beam: *mut Json = node(OBJECT);
                beam_settings(beam, app().mouse.get(), app().mouse.get());
                let mut label: [i8; 256] = [0; 256];
                beam_label(beam, false, &raw mut label as *mut i8);
                info_row(
                    b,
                    g,
                    c"new-stock".as_ptr().cast_mut(),
                    c"Size".as_ptr().cast_mut(),
                    &raw mut label as *mut i8,
                );
                drop(beam);
                command_row(
                    b,
                    g,
                    cmd,
                    c"New Beam Settings...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                if app().beam_preset.get().plies != 0 {
                    command_row(
                        b,
                        g,
                        RESET_BEAM_OPTIONS,
                        c"Restore Beam Defaults".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                }
                break 'cases1;
            }
            NEW_DECK_OPTIONS => {
                command_row(
                    b,
                    g,
                    cmd,
                    c"New Platform Settings...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                command_row(
                    b,
                    g,
                    RESET_DECK_OPTIONS,
                    c"Restore Defaults".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
            }
            NEW_SITE_OPTIONS => {
                let v0: i32 = app().variant.get();
                let fence: bool = v0 == SITE_FENCE;
                let drive: bool = v0 == DRIVE || v0 == SITE_DRIVE_CURVE || v0 == SITE_DRIVE_LINE;
                let walk: bool = v0 == SIDEWALK || v0 == SITE_WALK_CURVE || v0 == SITE_WALK_LINE;
                command_row(
                    b,
                    g,
                    cmd,
                    if (fence as i32) != 0 {
                        c"New Fence Settings...".as_ptr().cast_mut()
                    } else {
                        c"New Paving Settings...".as_ptr().cast_mut()
                    },
                    null_mut::<i8>(),
                );
                if !drive && !walk {
                    command_row(
                        b,
                        g,
                        RESET_SITE_OPTIONS,
                        if (fence as i32) != 0 {
                            c"Use Plan Defaults".as_ptr().cast_mut()
                        } else {
                            c"Restore Default Material".as_ptr().cast_mut()
                        },
                        null_mut::<i8>(),
                    );
                }
                let row: *mut Json = command_row(
                    b,
                    g,
                    DEFAULTS,
                    c"Edit Tool Defaults...".as_ptr().cast_mut(),
                    c"These settings are saved in the plan.".as_ptr().cast_mut(),
                );
                if !row.is_null() {
                    setstr(
                        row,
                        c"section".as_ptr().cast_mut(),
                        if (fence as i32) != 0 {
                            c"site-fencing".as_ptr().cast_mut()
                        } else {
                            (if (drive as i32) != 0 {
                                c"site-driveways".as_ptr().cast_mut()
                            } else {
                                (if (walk as i32) != 0 || v0 == SITE_PATH {
                                    c"site-sidewalks".as_ptr().cast_mut()
                                } else {
                                    c"site".as_ptr().cast_mut()
                                })
                            })
                        },
                    );
                }
                break 'cases1;
            }
            NEW_ROOF_OPTIONS => {
                command_row(
                    b,
                    g,
                    cmd,
                    c"New Placement Settings...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                command_row(
                    b,
                    g,
                    RESET_ROOF_OPTIONS,
                    if app().variant.get() == ROOF_PLANE || app().variant.get() == CEILING_PLANE {
                        c"Use Build Roof Defaults".as_ptr().cast_mut()
                    } else {
                        c"Restore Defaults".as_ptr().cast_mut()
                    },
                    null_mut::<i8>(),
                );
            }
            NEW_STAIR_OPTIONS => {
                let st: *mut Json = stair_draft(app().mouse.get(), app().mouse.get(), true, false);
                let mut summary: [i8; 256] = [0; 256];
                stair_summary(st, &raw mut summary as *mut i8);
                info_row(
                    b,
                    g,
                    c"st-info".as_ptr().cast_mut(),
                    c"From this floor".as_ptr().cast_mut(),
                    &raw mut summary as *mut i8,
                );
                drop(st);
                if app().stair_kind.get() == 1 || app().stair_kind.get() == 2 {
                    command_row(
                        b,
                        g,
                        NEW_SHAPED_STAIR,
                        c"New Shaped Staircase...".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    );
                }
                command_row(
                    b,
                    g,
                    cmd,
                    c"New Placement Settings...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                if (app().stair_kind.get() == 0 || app().stair_kind.get() == 6)
                    && app().variant.get() != STAIR_KIND
                {
                    command_row(
                        b,
                        g,
                        STAIR_DOWN,
                        if (app().stair_down.get() as i32) != 0 {
                            c"Draw Up".as_ptr().cast_mut()
                        } else {
                            c"Draw Down".as_ptr().cast_mut()
                        },
                        null_mut::<i8>(),
                    );
                }
                command_row(
                    b,
                    g,
                    RESET_STAIR_OPTIONS,
                    c"Use Plan Defaults".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                command_row(
                    b,
                    g,
                    STAIR_DEFAULTS,
                    c"Stair and Ramp Defaults...".as_ptr().cast_mut(),
                    null_mut::<i8>(),
                );
                break 'cases1;
            }
            _ => {}
        }
    }
    property_field_rows(b);
}

fn terrain_tool_setting(cmd: i32) -> *mut i8 {
    'cases1: {
        match cmd {
            SITE_HILL => {
                return c"site.hillHeight".as_ptr().cast_mut();
            }
            SITE_VALLEY => {
                return c"site.valleyDepth".as_ptr().cast_mut();
            }
            SITE_RAISED => {
                return c"site.raisedHeight".as_ptr().cast_mut();
            }
            SITE_LOWERED => {
                return c"site.loweredDepth".as_ptr().cast_mut();
            }
            SITE_WALL | SITE_WALL_CURVE | SITE_RETAIN | SITE_RETAIN_CURVE => {
                return c"site.terrainWallHeight".as_ptr().cast_mut();
            }
            SITE_CURB | SITE_CURB_CURVE => {
                return c"site.curbHeight".as_ptr().cast_mut();
            }
            _ => {
                return null_mut::<i8>();
            }
        }
    }
}

unsafe fn tool_defaults(buffer: *mut i8) -> *mut i8 {
    let v0: i32 = app().variant.get();
    if frame_tool() {
        return c"framing".as_ptr().cast_mut();
    }
    if v0 == DORMER || v0 == FLOAT_DORMER {
        return c"dormers".as_ptr().cast_mut();
    }
    if v0 >= CAM_PLACE && v0 <= CAM_WALL {
        let mut keys: [*mut i8; 4] = [
            c"cameras.fullCamera".as_ptr().cast_mut(),
            c"cameras.section".as_ptr().cast_mut(),
            c"cameras.backClipped".as_ptr().cast_mut(),
            c"cameras.wallElevation".as_ptr().cast_mut(),
        ];
        return keys[(v0 - CAM_PLACE) as usize];
    }
    if app().tool.get() == WALK_PATH {
        return c"cameras.walkPath".as_ptr().cast_mut();
    }
    if app().tool.get() == WIRE {
        return c"electrical-connection".as_ptr().cast_mut();
    }
    if v0 == SITE_PROPERTY {
        return c"location".as_ptr().cast_mut();
    }
    if (app().tool.get() >= SITE_BOUNDARY && app().tool.get() <= SITE_VALLEY)
        || (v0 >= SITE_BOUNDARY && v0 <= SITE_VALLEY)
        || (v0 >= SITE_SPLINE && v0 <= SITE_CURB_CURVE)
    {
        return c"site".as_ptr().cast_mut();
    }
    if v0 == TRIM_BOARD {
        return c"corner-boards".as_ptr().cast_mut();
    }
    if v0 == TRIM_QUOIN {
        return c"quoins".as_ptr().cast_mut();
    }
    if v0 == MOLD_LINE || v0 == MOLD_PATH {
        return c"moldings".as_ptr().cast_mut();
    }
    if v0 == NOTE_RICH {
        return c"rich-text".as_ptr().cast_mut();
    }
    if v0 == NOTE_CALLOUT {
        return c"callouts".as_ptr().cast_mut();
    }
    if v0 == NOTE_MARK
        || v0 == NOTE_POINT
        || v0 == NOTE_FLAG
        || v0 == NOTE_CLOUD
        || v0 == NOTE_NORTH
    {
        return c"markers".as_ptr().cast_mut();
    }
    if app().tool.get() == TEXT_TOOL {
        return c"text".as_ptr().cast_mut();
    }
    if app().tool.get() == DIMENSION {
        return c"dimensions".as_ptr().cast_mut();
    }
    if app().tool.get() == PLACE && !app().item.get().is_null() {
        if (v0 >= EL_OUTLET && v0 <= EL_LIGHT)
            || !get(app().item.get(), c"electrical".as_ptr().cast_mut()).is_null()
        {
            return c"electrical".as_ptr().cast_mut();
        }
        if strncmp(
            text(app().item.get(), c"category".as_ptr().cast_mut()),
            c"Plants/".as_ptr().cast_mut(),
            7usize,
        ) == 0
        {
            return c"site-plants".as_ptr().cast_mut();
        }
        if strncmp(
            text(app().item.get(), c"category".as_ptr().cast_mut()),
            c"Cabinets".as_ptr().cast_mut(),
            8usize,
        ) == 0
        {
            return if v0 == CAB_WALL || v0 == CAB_WALL_FILLER {
                c"cabinets-wall".as_ptr().cast_mut()
            } else {
                (if v0 == CAB_TALL || v0 == CAB_TALL_FILLER {
                    c"cabinets-tall".as_ptr().cast_mut()
                } else {
                    c"cabinets-base".as_ptr().cast_mut()
                })
            };
        }
    }
    let kind: *mut i8 = mep_tool_kind(if v0 != 0 { v0 } else { app().tool.get() });
    if (*kind) != 0 {
        snprintf(
            buffer,
            64usize,
            c"mep-defaults-%s".as_ptr().cast_mut(),
            kind,
        );
        return buffer;
    }
    return null_mut::<i8>();
}

unsafe fn device_field(key: *mut i8) -> bool {
    let prefix: *mut i8 = c"electrical.library.".as_ptr().cast_mut();
    let v0: i32 = app().variant.get();
    if strncmp(key, prefix, strlen(prefix)) != 0 {
        if v0 == EL_LIGHT || (*key.offset(0isize) as i32) == 95 {
            return false;
        }
        if strcmp(key, c"electrical.useDefaultHeights".as_ptr().cast_mut()) == 0
            || strcmp(key, c"electrical.cabinetSide".as_ptr().cast_mut()) == 0
        {
            return true;
        }
        if v0 == EL_SWITCH {
            return strcmp(key, c"electrical.switchHeight".as_ptr().cast_mut()) == 0
                || strcmp(key, c"electrical.autoSwitches".as_ptr().cast_mut()) == 0;
        }
        return strcmp(key, c"electrical.outletHeight".as_ptr().cast_mut()) == 0
            || strcmp(key, c"electrical.aboveCabinet".as_ptr().cast_mut()) == 0
            || strcmp(key, c"electrical.garageHeight".as_ptr().cast_mut()) == 0;
    }
    let slot: *mut i8 = key.offset(strlen(prefix) as isize);
    'cases1: {
        match v0 {
            EL_OUTLET => {
                return strncmp(slot, c"outlet".as_ptr().cast_mut(), 6usize) == 0
                    && !(strcmp(slot, c"outlet220".as_ptr().cast_mut()) == 0);
            }
            EL_GFCI => {
                return strcmp(slot, c"outletGfci".as_ptr().cast_mut()) == 0
                    || strcmp(slot, c"outletExterior".as_ptr().cast_mut()) == 0;
            }
            EL_220 => {
                return strcmp(slot, c"outlet220".as_ptr().cast_mut()) == 0;
            }
            EL_SWITCH => {
                return strncmp(slot, c"switch".as_ptr().cast_mut(), 6usize) == 0;
            }
            EL_LIGHT => {
                return strncmp(slot, c"light".as_ptr().cast_mut(), 5usize) == 0
                    && !(strcmp(slot, c"lightSink".as_ptr().cast_mut()) == 0);
            }
            _ => {}
        }
    }
    return false;
}

unsafe fn tool_property_rows(b: *mut Browser) {
    (*b).placement = placement_command();
    (*b).defaults_key[0] = 0 as i8;
    if (*b).placement != 0 {
        next_placement(b);
        return;
    }
    let mut key: [i8; 64] = [0; 64];
    let section: *mut i8 = tool_defaults(&raw mut key as *mut i8);
    let tool: i32 = if app().variant.get() != 0 {
        app().variant.get()
    } else {
        app().tool.get()
    };
    if section.is_null() && (app().tool.get() != PLACE || app().item.get().is_null()) {
        floor_property_rows(b);
        return;
    }
    let g: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"tool".as_ptr().cast_mut(),
        if app().tool.get() == PLACE {
            text(app().item.get(), c"name".as_ptr().cast_mut())
        } else {
            action_name(tool)
        },
        true,
    );
    (*b).fields = node(OBJECT);
    placement_choices(b, g);
    if !section.is_null() {
        snprintf(
            &raw mut (*b).defaults_key as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s".as_ptr().cast_mut(),
            section,
        );
        let row: *mut Json = command_row(
            b,
            g,
            DEFAULTS,
            c"Edit Tool Defaults...".as_ptr().cast_mut(),
            c"These settings are saved in the plan.".as_ptr().cast_mut(),
        );
        if !row.is_null() {
            setstr(
                row,
                c"id".as_ptr().cast_mut(),
                c"tool:defaults".as_ptr().cast_mut(),
            );
            setstr(row, c"section".as_ptr().cast_mut(), section);
        }
        if frame_tool() {
            command_row(
                b,
                g,
                FRAME_LEVEL,
                c"Framing on This Floor...".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
            command_row(
                b,
                g,
                FRAME_HEADERS,
                c"Header Sizes...".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
        if app().variant.get() == SITE_PROPERTY {
            info_row(
                b,
                g,
                c"parcel".as_ptr().cast_mut(),
                c"Draw".as_ptr().cast_mut(),
                c"Click each corner. Click the first corner again to close the parcel."
                    .as_ptr()
                    .cast_mut(),
            );
            command_row(
                b,
                g,
                SITE_BEARINGS,
                c"Enter Bearings and Distances...".as_ptr().cast_mut(),
                null_mut::<i8>(),
            );
        }
        if app().tool.get() == WIRE {
            info_row(
                b,
                g,
                c"start".as_ptr().cast_mut(),
                c"Started at".as_ptr().cast_mut(),
                if !app().wire_first.get().is_null() {
                    text(
                        get(
                            get(scene_library().data, c"items".as_ptr().cast_mut()),
                            text(app().wire_first.get(), c"catalogId".as_ptr().cast_mut()),
                        ),
                        c"name".as_ptr().cast_mut(),
                    )
                } else {
                    c"Click a device".as_ptr().cast_mut()
                },
            );
        }
        let defs: *mut Json = default_fields_for(section);
        let terrain: *mut i8 = terrain_tool_setting(tool);
        if !terrain.is_null() {
            {
                let mut i: i32 = count(defs) - 1;
                while i >= 0 {
                    if !(strcmp((*at(defs, i)).key, terrain) == 0) {
                        remove_at(defs, i);
                    }
                    i -= 1;
                }
            }
        }
        if app().variant.get() >= EL_OUTLET && app().variant.get() <= EL_LIGHT {
            {
                let mut i: i32 = count(defs) - 1;
                while i >= 0 {
                    if !device_field((*at(defs, i)).key) {
                        remove_at(defs, i);
                    }
                    i -= 1;
                }
            }
        }
        if app().variant.get() == DIM_POINTS {
            {
                let mut i: i32 = count(defs) - 1;
                while i >= 0 {
                    if !(strcmp((*at(defs, i)).key, c"p2pOrientation".as_ptr().cast_mut()) == 0) {
                        remove_at(defs, i);
                    }
                    i -= 1;
                }
            }
        }
        if app().variant.get() == NOTE_CLOUD || app().variant.get() == NOTE_NORTH {
            {
                let mut i: i32 = count(defs) - 1;
                while i >= 0 {
                    {
                        let field: *mut i8 = (*at(defs, i)).key;
                        if (if app().variant.get() == NOTE_CLOUD {
                            (!(strcmp(field, c"cloudArc".as_ptr().cast_mut()) == 0) as i32)
                        } else {
                            ((strncmp(field, c"north".as_ptr().cast_mut(), 5usize) != 0) as i32)
                        }) != 0
                        {
                            remove_at(defs, i);
                        }
                    }
                    i -= 1;
                }
            }
        }
        merge_fields((*b).fields, defs);
        drop(defs);
    }
    property_field_rows(b);
}

unsafe fn property_rows(b: *mut Browser) {
    drop((*b).fields);
    (*b).fields = null_mut::<Json>();
    (*b).placement = 0;
    (*b).defaults_key[0] = 0 as i8;
    let o: *mut Json = app().sel.get();
    if app().edit_mode.get() == LAYER_PAINT {
        (*b).fields = node(OBJECT);
        let choices: *mut Json = tool_choice_field(
            b,
            c"$paintLayer".as_ptr().cast_mut(),
            c"Layer".as_ptr().cast_mut(),
            app().picked_layer.as_ptr().cast::<i8>(),
        );
        setstr(
            get((*b).fields, c"$paintLayer".as_ptr().cast_mut()),
            c"page".as_ptr().cast_mut(),
            c"Layer Painter".as_ptr().cast_mut(),
        );
        tool_option(
            choices,
            c"".as_ptr().cast_mut(),
            c"Use default layer".as_ptr().cast_mut(),
        );
        layer_choices(choices, false);
        property_field_rows(b);
        command_row(
            b,
            null_mut::<Json>(),
            NEW_LAYER,
            c"New Layer...".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        command_row(
            b,
            null_mut::<Json>(),
            SELECT_TOOL,
            c"Finish Painting".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        return;
    }
    if o.is_null() || app().tool.get() == WIRE {
        tool_property_rows(b);
        command_row(
            b,
            null_mut::<Json>(),
            DEFAULTS,
            c"Default Settings...".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        command_row(
            b,
            null_mut::<Json>(),
            FLOOR_SPEC,
            c"Floor Defaults...".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        command_row(
            b,
            null_mut::<Json>(),
            PLAN_INFO,
            c"Plan Information...".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        return;
    }
    let kind: *mut i8 = entity_group(plan(), o);
    let mut label: [i8; 1024] = [0; 1024];
    if selection_count() > 1 {
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 1024]>(),
            c"%d objects selected".as_ptr().cast_mut(),
            selection_count(),
        );
    } else {
        snprintf(
            &raw mut label as *mut i8,
            size_of::<[i8; 1024]>(),
            c"Selected   %s".as_ptr().cast_mut(),
            kind,
        );
    }
    let mut g: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"main".as_ptr().cast_mut(),
        &raw mut label as *mut i8,
        true,
    );
    command_row(
        b,
        g,
        SPEC,
        c"Open Object...".as_ptr().cast_mut(),
        c"Edit the selected objects.".as_ptr().cast_mut(),
    );
    if strcmp(kind, c"decks".as_ptr().cast_mut()) == 0
        && !is(o, c"kind".as_ptr().cast_mut(), c"patio".as_ptr().cast_mut())
    {
        command_row(
            b,
            g,
            DECK_TO_ROOM,
            c"Convert to Room...".as_ptr().cast_mut(),
            c"Create a deck or porch room bounded by editable railing walls."
                .as_ptr()
                .cast_mut(),
        );
    }
    selection_actions(b, g);
    (*b).fields = selection_fields();
    property_field_rows(b);
    if !get((*b).fields, c"$layer".as_ptr().cast_mut()).is_null() {
        command_row(
            b,
            null_mut::<Json>(),
            NEW_LAYER,
            c"New Layer...".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
    }
    if selection_count() > 1 {
        command_row(
            b,
            null_mut::<Json>(),
            MANAGE_LAYERS,
            c"Active Layer Display Options...".as_ptr().cast_mut(),
            null_mut::<i8>(),
        );
        return;
    }
    g = group_row(
        b,
        null_mut::<Json>(),
        c"details".as_ptr().cast_mut(),
        c"Object details".as_ptr().cast_mut(),
        false,
    );
    info_row(
        b,
        g,
        c"identifier".as_ptr().cast_mut(),
        c"ID".as_ptr().cast_mut(),
        id(o),
    );
    info_row(
        b,
        g,
        c"name".as_ptr().cast_mut(),
        c"Name".as_ptr().cast_mut(),
        text(o, c"name".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"label".as_ptr().cast_mut(),
        c"Label".as_ptr().cast_mut(),
        text(o, c"label".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"type".as_ptr().cast_mut(),
        c"Type".as_ptr().cast_mut(),
        text(o, c"kind".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"catalog".as_ptr().cast_mut(),
        c"Library item".as_ptr().cast_mut(),
        text(o, c"catalogId".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"style".as_ptr().cast_mut(),
        c"Style".as_ptr().cast_mut(),
        text(o, c"style".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"floor".as_ptr().cast_mut(),
        c"Floor".as_ptr().cast_mut(),
        text(
            find_id(
                get(plan(), c"levels".as_ptr().cast_mut()),
                text(o, c"levelId".as_ptr().cast_mut()),
            ),
            c"name".as_ptr().cast_mut(),
        ),
    );
    info_row(
        b,
        g,
        c"layer".as_ptr().cast_mut(),
        c"Layer".as_ptr().cast_mut(),
        object_layer(plan(), o, default_layer(o)),
    );
    let mut keys: [*mut i8; 10] = [
        c"x".as_ptr().cast_mut(),
        c"y".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
        c"sill".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"offset".as_ptr().cast_mut(),
        c"radius".as_ptr().cast_mut(),
    ];
    let mut labels: [*mut i8; 10] = [
        c"X".as_ptr().cast_mut(),
        c"Y".as_ptr().cast_mut(),
        c"Elevation".as_ptr().cast_mut(),
        c"Width".as_ptr().cast_mut(),
        c"Depth".as_ptr().cast_mut(),
        c"Height".as_ptr().cast_mut(),
        c"Sill".as_ptr().cast_mut(),
        c"Thickness".as_ptr().cast_mut(),
        c"Offset".as_ptr().cast_mut(),
        c"Radius".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 10]>() / size_of::<*mut i8>()) as i32)) {
            if !get(o, keys[j as usize]).is_null() && (*get(o, keys[j as usize])).kind == NUMBER {
                let mut value: [i8; 64] = [0; 64];
                plan_length(&raw mut value as *mut i8, num(o, keys[j as usize]), plan());
                info_row(
                    b,
                    g,
                    keys[j as usize],
                    labels[j as usize],
                    &raw mut value as *mut i8,
                );
            }
            j += 1;
        }
    }
    if strcmp(kind, c"walls".as_ptr().cast_mut()) == 0 {
        let mut value: [i8; 64] = [0; 64];
        plan_length(&raw mut value as *mut i8, length(vec(o)), plan());
        info_row(
            b,
            g,
            c"length".as_ptr().cast_mut(),
            c"Length".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    if !get(o, c"rotation".as_ptr().cast_mut()).is_null() {
        let mut value: [i8; 64] = [0; 64];
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 64]>(),
            c"%.2f degrees".as_ptr().cast_mut(),
            (num(o, c"rotation".as_ptr().cast_mut()) * 180.0f64) / 3.141592653589793f64,
        );
        info_row(
            b,
            g,
            c"rotation".as_ptr().cast_mut(),
            c"Rotation".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    command_row(
        b,
        null_mut::<Json>(),
        MANAGE_LAYERS,
        c"Active Layer Display Options...".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
}

const B_PLAN_TOTAL: i32 = 78;
const B_FLOOR_TOTAL: i32 = 79;
unsafe fn panel_floor_scope() -> bool {
    return is(
        get(app().prefs.get(), c"estimatingList".as_ptr().cast_mut()),
        c"panelScope".as_ptr().cast_mut(),
        c"level".as_ptr().cast_mut(),
    );
}

unsafe fn cost_area(floor_only: bool) -> f64 {
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                if (floor_only as i32) != 0 && i != app().level.get() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut rooms: Faces = if app().level.get() == i {
                    app().faces.get()
                } else {
                    detect(plan(), id(at(levels, i)))
                };
                {
                    let mut j: i32 = 0;
                    while j < rooms.n {
                        if strcmp(
                            room_kind(
                                scene_library(),
                                plan(),
                                (*rooms.room.offset(j as isize)).tag,
                            ),
                            c"interior".as_ptr().cast_mut(),
                        ) == 0
                        {
                            area += (*rooms.room.offset(j as isize)).area;
                        }
                        j += 1;
                    }
                }
                if app().level.get() != i {
                    free_faces(&raw mut rooms);
                }
            }
            i += 1;
        }
    }
    return area;
}

unsafe fn category_rows(b: *mut Browser, report: *mut Json) {
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let cats: *mut Json = node(ARRAY);
    let mut money: [*mut i8; 5] = [
        c"material".as_ptr().cast_mut(),
        c"markupAmount".as_ptr().cast_mut(),
        c"laborAmount".as_ptr().cast_mut(),
        c"equipmentAmount".as_ptr().cast_mut(),
        c"subtotal".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let row: *mut Json = at(rows, i);
                let mut category: *mut i8 = text(row, c"category".as_ptr().cast_mut());
                if (*category) == 0 {
                    category = c"General".as_ptr().cast_mut();
                }
                let mut group: *mut Json = find_id(cats, category);
                if group.is_null() {
                    group = push(cats, node(OBJECT));
                    setstr(group, c"id".as_ptr().cast_mut(), category);
                }
                setnum(
                    group,
                    c"items".as_ptr().cast_mut(),
                    num(group, c"items".as_ptr().cast_mut()) + 1.0f64,
                );
                {
                    let mut k: i32 = 0;
                    while (k < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                        setnum(
                            group,
                            money[k as usize],
                            num(group, money[k as usize]) + num(row, money[k as usize]),
                        );
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if count(cats) > 1 {
        PlanEdit::from_raw(cats).sort_rows(|x, y| {
            compare_measure(y.num(c"subtotal"), x.num(c"subtotal"))
                .then_with(|| compare_names(x.id(), y.id()))
        });
    }
    let max_cost: f64 = fmax(1.0f64, num(at(cats, 0), c"subtotal".as_ptr().cast_mut()));
    let folder: *mut Json = if count(cats) != 0 {
        group_row(
            b,
            null_mut::<Json>(),
            c"categories".as_ptr().cast_mut(),
            c"Cost by category".as_ptr().cast_mut(),
            true,
        )
    } else {
        null_mut::<Json>()
    };
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(cats) {
            {
                let c: *mut Json = at(cats, i);
                let cost: f64 = num(c, c"subtotal".as_ptr().cast_mut());
                let base: f64 = num(report, c"subtotal".as_ptr().cast_mut());
                let mut key: [i8; 1024] = [0; 1024];
                let mut title: [i8; 1024] = [0; 1024];
                let mut hint: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut title as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s    $%.2f".as_ptr().cast_mut(),
                    id(c),
                    cost,
                );
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"category:%s".as_ptr().cast_mut(),
                    id(c),
                );
                snprintf(  &raw mut hint  as *mut i8 , size_of::<[i8; 512]>(), c"%d items, %.1f%% of subtotal. Materials $%.2f, markup $%.2f, labor $%.2f, equipment $%.2f.".as_ptr().cast_mut(),  num(c, c"items".as_ptr().cast_mut()) as i32 ,  if  base > 0.0f64  { ((100.0f64 * cost) / base) } else { 0.0f64 } , num(c, c"material".as_ptr().cast_mut()), num(c, c"markupAmount".as_ptr().cast_mut()), num(c, c"laborAmount".as_ptr().cast_mut()), num(c, c"equipmentAmount".as_ptr().cast_mut()));
                if !match_label(b, &raw mut title as *mut i8, &raw mut hint as *mut i8) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let item: *mut Json = new_row(
                    b,
                    folder,
                    NODE_COST,
                    &raw mut key as *mut i8,
                    &raw mut title as *mut i8,
                );
                if item.is_null() {
                    break 'cycle3;
                }
                setstr(item, c"category".as_ptr().cast_mut(), id(c));
                setstr(item, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
                setnum(
                    item,
                    c"share".as_ptr().cast_mut(),
                    if cost > 0.0f64 {
                        clamp(cost / max_cost, 0.015f64, 1.0f64)
                    } else {
                        0.0f64
                    },
                );
            }
            i += 1;
        }
    }
    drop(cats);
}

unsafe fn estimate_rows(b: *mut Browser) {
    let floor_only: bool = panel_floor_scope();
    CheckDlgButton(
        (*b).host,
        B_PLAN_TOTAL,
        (if (floor_only as i32) != 0 { 0 } else { 1 }) as u32,
    );
    CheckDlgButton(
        (*b).host,
        B_FLOOR_TOTAL,
        (if (floor_only as i32) != 0 { 1 } else { 0 }) as u32,
    );
    let command: i32 = if (floor_only as i32) != 0 {
        COST_FLOOR
    } else {
        ESTIMATE
    };
    let scope: *mut Json = list_source(command);
    let report: *mut Json = materials_list(plan(), scope, true);
    drop(scope);
    let mut label: [i8; 1024] = [0; 1024];
    let mut value: [i8; 180] = [0; 180];
    let total: f64 = num(report, c"total".as_ptr().cast_mut());
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s    $%.2f".as_ptr().cast_mut(),
        if (floor_only as i32) != 0 {
            text(floor_data(), c"name".as_ptr().cast_mut())
        } else {
            c"All floors".as_ptr().cast_mut()
        },
        total,
    );
    let g: *mut Json = group_row(
        b,
        null_mut::<Json>(),
        c"summary".as_ptr().cast_mut(),
        &raw mut label as *mut i8,
        true,
    );
    if flag(report, c"limited".as_ptr().cast_mut()) {
        new_row(
            b,
            g,
            NODE_INFO,
            c"limited".as_ptr().cast_mut(),
            c"Incomplete estimate. Reduce the scope."
                .as_ptr()
                .cast_mut(),
        );
    }
    let area: f64 = cost_area(floor_only);
    if area > 0.0f64 {
        let mut size: [i8; 64] = [0; 64];
        format_area(&raw mut size as *mut i8, area, units(plan()));
        let metric: bool = units(plan()) >= MM;
        let rate: f64 = total
            / (area
                * (if (metric as i32) != 0 {
                    (0.0254f64 * 0.0254f64)
                } else {
                    (1.0f64 / 144.0f64)
                }));
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 180]>(),
            c"$%.2f per %s (%s)".as_ptr().cast_mut(),
            rate,
            if (metric as i32) != 0 {
                c"m\xc2\xb2".as_ptr().cast_mut()
            } else {
                c"sq ft".as_ptr().cast_mut()
            },
            &raw mut size as *mut i8,
        );
        info_row(
            b,
            g,
            c"rate".as_ptr().cast_mut(),
            c"Living area".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 180]>(),
        c"$%.2f".as_ptr().cast_mut(),
        num(report, c"material".as_ptr().cast_mut())
            + num(report, c"markupAmount".as_ptr().cast_mut())
            + num(report, c"tax".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"material".as_ptr().cast_mut(),
        c"Materials".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    snprintf(
        &raw mut value as *mut i8,
        size_of::<[i8; 180]>(),
        c"$%.2f".as_ptr().cast_mut(),
        num(report, c"laborAmount".as_ptr().cast_mut()),
    );
    info_row(
        b,
        g,
        c"labor".as_ptr().cast_mut(),
        c"Labor".as_ptr().cast_mut(),
        &raw mut value as *mut i8,
    );
    if num(report, c"equipmentAmount".as_ptr().cast_mut()) != 0.0 {
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 180]>(),
            c"$%.2f".as_ptr().cast_mut(),
            num(report, c"equipmentAmount".as_ptr().cast_mut()),
        );
        info_row(
            b,
            g,
            c"equipment".as_ptr().cast_mut(),
            c"Equipment".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    if num(report, c"missing".as_ptr().cast_mut()) != 0.0 {
        snprintf(
            &raw mut value as *mut i8,
            size_of::<[i8; 180]>(),
            c"%d".as_ptr().cast_mut(),
            num(report, c"missing".as_ptr().cast_mut()) as i32,
        );
        info_row(
            b,
            g,
            c"missing".as_ptr().cast_mut(),
            c"Items missing prices".as_ptr().cast_mut(),
            &raw mut value as *mut i8,
        );
    }
    category_rows(b, report);
    if count(get(report, c"rows".as_ptr().cast_mut())) == 0 {
        new_row(
            b,
            null_mut::<Json>(),
            NODE_INFO,
            c"empty".as_ptr().cast_mut(),
            c"Nothing to estimate yet.".as_ptr().cast_mut(),
        );
    }
    command_row(
        b,
        null_mut::<Json>(),
        command,
        c"Open Materials List".as_ptr().cast_mut(),
        c"Show the complete list for this scope."
            .as_ptr()
            .cast_mut(),
    );
    command_row(
        b,
        null_mut::<Json>(),
        COST_MASTER,
        c"Master Price List".as_ptr().cast_mut(),
        c"Prices shared by every plan.".as_ptr().cast_mut(),
    );
    if match_label(
        b,
        c"Estimate Settings".as_ptr().cast_mut(),
        c"tax markup labor".as_ptr().cast_mut(),
    ) {
        new_row(
            b,
            null_mut::<Json>(),
            NODE_COST,
            c"estimateSettings".as_ptr().cast_mut(),
            c"Estimate Settings...".as_ptr().cast_mut(),
        );
    }
    drop(report);
}

unsafe fn cost_action(row: *mut Json) {
    if strcmp(id(row), c"estimateSettings".as_ptr().cast_mut()) == 0 {
        estimate_defaults();
        return;
    }
    let mut category: [u16; 256] = [0; 256];
    wide(
        &raw mut category as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(row, c"category".as_ptr().cast_mut()),
    );
    dispatch_browser(if (panel_floor_scope() as i32) != 0 {
        COST_FLOOR
    } else {
        ESTIMATE
    });
    let editor: *mut c_void = workspace_find(ESTIMATE);
    if !editor.is_null() && (*(&raw mut category as *mut u16) as i32) != 0 {
        SetDlgItemTextW(editor, 22, &raw mut category as *mut u16);
    }
}

unsafe fn draw_cost(b: *mut Browser, draw: *mut tagNMTVCUSTOMDRAW) -> i64 {
    let d: *mut tagNMCUSTOMDRAWINFO = &raw mut (*draw).nmcd;
    if (*d).dwDrawStage == 1u32 {
        return 32i64;
    }
    let row: *mut Json = at((*b).rows, ((*d).lItemlParam as i32) - 1);
    if get(row, c"share".as_ptr().cast_mut()).is_null() {
        return 0i64;
    }
    if (*d).dwDrawStage == ((65536 | 1) as u32) {
        return 16i64;
    }
    if (*d).dwDrawStage == ((65536 | 2) as u32) {
        let mut line: tagRECT = tagRECT::default();
        let mut client: tagRECT = tagRECT::default();
        GetClientRect((*b).tree, &raw mut client);
        if {
            (*(&raw mut line as *mut *mut c_void)) = (*d).dwItemSpec as *mut c_void;
            (SendMessageW((*b).tree, (4352 + 4) as u32, 1u64, &raw mut line as i64) as i32)
        } != 0
        {
            line.top = line.bottom - 3;
            line.right = client.right - 9;
            if line.right <= line.left {
                return 0i64;
            }
            theme_fill((*d).hdc, &raw mut line, ui_colors().border);
            line.right = line.left
                + (round(((line.right - line.left) as f64) * num(row, c"share".as_ptr().cast_mut()))
                    as i32);
            theme_fill((*d).hdc, &raw mut line, ui_colors().accent);
        }
    }
    return 0i64;
}

unsafe fn family_list() -> *mut Json {
    return property(
        scene_library().data,
        c"toolbars.families".as_ptr().cast_mut(),
    );
}

unsafe fn family_at(key: *mut i8) -> *mut Json {
    let families: *mut Json = family_list();
    {
        let mut i: i32 = 0;
        while i < count(families) {
            if is(at(families, i), c"family".as_ptr().cast_mut(), key) {
                return at(families, i);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn family_child(family: *mut Json, cmd: i32) -> i32 {
    let children: *mut Json = get(family, c"children".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(children) {
            if command_id(str(at(children, i))) == cmd {
                return i;
            }
            i += 1;
        }
    }
    return -1i32;
}

const B_CHILD_LIST: i32 = 74;
const FIT_TOOLS: i32 = 40;
const GRID_TOOLS: i32 = 41;
const LIST_TOOLS: i32 = 42;
const KEEP_TOOLS: i32 = 43;
const DEFAULT_TOOLS: i32 = 44;
unsafe fn palette_current() -> *mut Json {
    if !workspace_active().is_null() {
        return if workspace_active() == workspace_find(SHEETS) {
            family_at(c"family.layoutPage".as_ptr().cast_mut())
        } else {
            null_mut::<Json>()
        };
    }
    let mut current: *mut Json = family_at(text(
        app().prefs.get(),
        c"paletteFamily".as_ptr().cast_mut(),
    ));
    if current.is_null() {
        let mut family: [i8; 128] = [0; 128];
        snprintf(
            &raw mut family as *mut i8,
            size_of::<[i8; 128]>(),
            c"family.%s".as_ptr().cast_mut(),
            text(
                get(app().prefs.get(), c"toolPalette".as_ptr().cast_mut()),
                c"family".as_ptr().cast_mut(),
            ),
        );
        current = family_at(&raw mut family as *mut i8);
    }
    if current.is_null()
        || (is(
            current,
            c"family".as_ptr().cast_mut(),
            c"family.layoutPage".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        current = family_at(c"family.wall".as_ptr().cast_mut());
    }
    return current;
}

unsafe fn palette_grid() -> bool {
    return !is(
        get(app().prefs.get(), c"toolPalette".as_ptr().cast_mut()),
        c"view".as_ptr().cast_mut(),
        c"list".as_ptr().cast_mut(),
    );
}

unsafe fn palette_fit() {
    let n: i32 = count(get(palette_current(), c"children".as_ptr().cast_mut()));
    let width: i32 = if (palette_grid() as i32) != 0 {
        (clamp(12.0f64 + ceil(sqrt(n as f64)) * 34.0f64, 170.0f64, 260.0f64) as i32)
    } else {
        230
    };
    panel_width(P_PALETTE, width);
}

#[no_mangle]
pub unsafe extern "C" fn palette_family(f: *mut Json) {
    if f.is_null()
        || (is(
            f,
            c"family".as_ptr().cast_mut(),
            c"family.layoutPage".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            app().prefs.get(),
            c"paletteFamily".as_ptr().cast_mut(),
            text(f, c"family".as_ptr().cast_mut()),
        ) as i32)
            != 0
    {
        return;
    }
    let name: *mut i8 = text(f, c"family".as_ptr().cast_mut());
    setstr(
        app().prefs.get(),
        c"paletteFamily".as_ptr().cast_mut(),
        name,
    );
    let prefs: *mut Json = ensure(
        app().prefs.get(),
        c"toolPalette".as_ptr().cast_mut(),
        OBJECT,
    );
    setstr(
        prefs,
        c"family".as_ptr().cast_mut(),
        if strncmp(name, c"family.".as_ptr().cast_mut(), 7usize) == 0 {
            name.offset(7isize)
        } else {
            name
        },
    );
    if !option(prefs, c"keepWidth".as_ptr().cast_mut(), true) {
        palette_fit();
    }
    if !app().main.get().is_null() {
        SetTimer(app().main.get(), 8u64, 300u32, None);
    }
}

unsafe fn palette_init(b: *mut Browser) {
    (*b).child_list = part(
        b,
        wide_ptr!("SysListView32"),
        wide_ptr!("Child Tool Palette"),
        (((((((65536 | 8388608) | 256) | 16384) | 4) | 64) | 8) | 0) as u32,
        B_CHILD_LIST,
    );
    (SendMessageW(
        (*b).child_list,
        (4096 + 54) as u32,
        0u64,
        (((65536 | 32) | 16384) | 1024) as i64,
    ) as u32);
    let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
        mask: (4 | 2) as u32,
        cx: 195,
        pszText: wide_ptr!("Tool"),
        ..Default::default()
    };
    (SendMessageW(
        (*b).child_list,
        (4096 + 97) as u32,
        0u64,
        &raw mut col as i64,
    ) as i32);
}

unsafe fn palette_width(b: *mut Browser) {
    let list: *mut c_void = (*b).child_list;
    if !palette_grid() {
        let mut r: tagRECT = tagRECT::default();
        GetClientRect(list, &raw mut r);
        (SendMessageW(
            list,
            (4096 + 30) as u32,
            0u64,
            (((((((((fmax(1.0f64, r.right as f64) as i32) as u64) & 65535u64) as u16) as u32)
                | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
        ) as i32);
    }
}

unsafe fn palette_key(b: *mut Browser, index: i32) -> *mut i8 {
    return str(at(
        get((*b).child_family, c"children".as_ptr().cast_mut()),
        index,
    ));
}

unsafe fn palette_detail(b: *mut Browser, index: i32) {
    let key: *mut i8 = palette_key(b, index);
    let a: *mut Json = find_id(
        get(scene_library().data, c"actions".as_ptr().cast_mut()),
        key,
    );
    let mut label: [u16; 512] = [0; 512];
    let mut hint: [u16; 768] = [0; 768];
    let mut detail: [u16; 1400] = [0; 1400];
    toolbar_child_info(key, &raw mut label as *mut u16, true, null_mut::<bool>());
    wide(
        &raw mut hint as *mut u16,
        ((size_of::<[u16; 768]>() / size_of::<u16>()) as i32),
        text(a, c"hint".as_ptr().cast_mut()),
    );
    swprintf(
        &raw mut detail as *mut u16,
        (((size_of::<[u16; 1400]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls\r\n%ls"),
        &raw mut label as *mut u16,
        &raw mut hint as *mut u16,
    );
    SetWindowTextW((*b).info, &raw mut detail as *mut u16);
}

/* A family contains at most a few dozen tools. Only keep its images,
independent of the main rebar's lifetime, size and current view. */

unsafe fn palette_update(b: *mut Browser) {
    let list: *mut c_void = (*b).child_list;
    let family: *mut Json = palette_current();
    let kids: *mut Json = get(family, c"children".as_ptr().cast_mut());
    let tiles: bool = palette_grid();
    let rebuild: bool = (*b).child_family != family
        || ((*b).child_dark as i32) != (ui_colors().dark as i32)
        || ((*b).child_tiles as i32) != (tiles as i32)
        || (*b).child_dpi != ui_dpi()
        || (SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32) != count(kids);
    if rebuild {
        (*b).child_family = family;
        (*b).child_dark = ui_colors().dark;
        (*b).child_tiles = tiles;
        (*b).child_dpi = ui_dpi();
        SendMessageW(list, 11u32, 0u64, 0i64);
        (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
        (SendMessageW(list, (4096 + 3) as u32, 0u64, (null_mut::<c_void>() as i64)) as *mut c_void);
        (SendMessageW(list, (4096 + 3) as u32, 1u64, (null_mut::<c_void>() as i64)) as *mut c_void);
        if !(*b).child_icons.is_null() {
            ImageList_Destroy((*b).child_icons);
        }
        (*b).child_icons = null_mut::<c_void>();
        let style: i64 = GetWindowLongPtrW(list, -16i32);
        SetWindowLongPtrW(
            list,
            -16i32,
            (style & (!3i64)) | ((if (tiles as i32) != 0 { 0 } else { 1 }) as i64),
        );
        if !family.is_null() {
            let px: i32 = fmin(
                96.0f64,
                ui_px(if (tiles as i32) != 0 { 24 } else { 18 }) as f64,
            ) as i32;
            (*b).child_icons = ImageList_Create(px, px, 32u32, count(kids), 1);
            (SendMessageW(
                list,
                (4096 + 3) as u32,
                (if (tiles as i32) != 0 { 0 } else { 1 }) as u64,
                (*b).child_icons as i64,
            ) as *mut c_void);
            if tiles {
                (SendMessageW(
                    list,
                    (4096 + 53) as u32,
                    0u64,
                    (((((((ui_px(34) as u64) & 65535u64) as u16) as u32)
                        | (((((ui_px(36) as u64) & 65535u64) as u16) as u32) << 16))
                        as i32) as i64),
                ) as u32);
            }
            {
                let mut i: i32 = 0;
                while i < count(kids) {
                    {
                        let key: *mut i8 = str(at(kids, i));
                        let icon: *mut c_void = action_bitmap(key, px, (*b).child_dark);
                        let img: i32 = if !icon.is_null() && !(*b).child_icons.is_null() {
                            ImageList_Add((*b).child_icons, icon, null_mut::<c_void>())
                        } else {
                            (-1i32)
                        };
                        if !icon.is_null() {
                            DeleteObject(icon);
                        }
                        let mut label: [u16; 512] = [0; 512];
                        toolbar_child_info(
                            key,
                            &raw mut label as *mut u16,
                            false,
                            null_mut::<bool>(),
                        );
                        let mut item: tagLVITEMW = tagLVITEMW {
                            mask: (1 | 2) as u32,
                            iItem: i,
                            pszText: if (tiles as i32) != 0 && img >= 0 {
                                wide_ptr!("")
                            } else {
                                (&raw mut label as *mut u16)
                            },
                            iImage: img,
                            ..Default::default()
                        };
                        (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32);
                    }
                    i += 1;
                }
            }
        }
        SendMessageW(list, 11u32, 1u64, 0i64);
        InvalidateRect(list, null_mut::<tagRECT>(), 1);
        palette_width(b);
    }
    let mut label: [u16; 256] = [0; 256];
    wide(
        &raw mut label as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        if !family.is_null() {
            text(family, c"label".as_ptr().cast_mut())
        } else {
            c"Materials List".as_ptr().cast_mut()
        },
    );
    SetWindowTextW((*b).status, &raw mut label as *mut u16);
    if family.is_null() {
        SetWindowTextW((*b).info, wide_ptr!("The Materials List has no child tools. Use the Materials List toolbar for its commands."));
        return;
    }
    let mut selected0: i32 = -1i32;
    let mut last: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < count(kids) {
            {
                let key: *mut i8 = str(at(kids, i));
                let mut active: bool = false;
                let cmd: i32 = toolbar_child_info(key, null_mut::<u16>(), false, &raw mut active);
                if (active as i32) != 0 && cmd != 0 {
                    selected0 = i;
                }
                if cmd != 0
                    && (is(
                        get(app().prefs.get(), c"lastChildTools".as_ptr().cast_mut()),
                        text(family, c"family".as_ptr().cast_mut()),
                        key,
                    ) as i32)
                        != 0
                {
                    last = i;
                }
                let state: u32 = (if cmd != 0 { 0 } else { 4 }) as u32;
                if (SendMessageW(list, (4096 + 44) as u32, i as u64, 4i64) as u32) != state {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = 4u32;
                    _macro_lvi.state = state;
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
            }
            i += 1;
        }
    }
    if selected0 < 0 {
        selected0 = last;
    }
    if (rebuild as i32) != 0 || GetFocus() != list {
        let old: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        if old != selected0 {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = 0u32;
                SendMessageW(
                    list,
                    (4096 + 43) as u32,
                    -1i32 as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            if selected0 >= 0 {
                {
                    let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                    _macro_lvi.stateMask = (2 | 1) as u32;
                    _macro_lvi.state = (2 | 1) as u32;
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        selected0 as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                (SendMessageW(
                    list,
                    (4096 + 19) as u32,
                    selected0 as u64,
                    (((((((0u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
            }
        }
    }
    let pos: i32 = (SendMessageW(
        list,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    palette_detail(b, if pos < 0 { 0 } else { pos });
}

unsafe fn palette_activate(b: *mut Browser, index: i32, defaults: bool) {
    let f: *mut Json = (*b).child_family;
    if f.is_null()
        || f != palette_current()
        || index < 0
        || index >= count(get(f, c"children".as_ptr().cast_mut()))
    {
        return;
    }
    let key: *mut i8 = palette_key(b, index);
    let cmd: i32 = toolbar_child_info(key, null_mut::<u16>(), false, null_mut::<bool>());
    if cmd == 0 {
        return;
    }
    if defaults {
        toolbar_defaults(f, key);
        return;
    }
    setstr(
        ensure(
            app().prefs.get(),
            c"lastChildTools".as_ptr().cast_mut(),
            OBJECT,
        ),
        text(f, c"family".as_ptr().cast_mut()),
        key,
    );
    SetTimer(app().main.get(), 8u64, 300u32, None);
    PostMessageW(app().main.get(), 273u32, cmd as u64, 0i64);
}

unsafe fn palette_notify(b: *mut Browser, n: *mut tagNMHDR) {
    if (*n).code == (-158i32 as u32) {
        let tip: *mut tagNMLVGETINFOTIPW = n as *mut tagNMLVGETINFOTIPW;
        let mut label: [u16; 512] = [0; 512];
        toolbar_child_info(
            palette_key(b, (*tip).iItem),
            &raw mut label as *mut u16,
            true,
            null_mut::<bool>(),
        );
        if !(*tip).pszText.is_null() && (*tip).cchTextMax > 0 {
            wcsncpy_s(
                (*tip).pszText,
                (*tip).cchTextMax as usize,
                &raw mut label as *mut u16,
                -1i32 as usize,
            );
        }
    } else if (*n).code == (-101i32 as u32) {
        let item: *mut tagNMLISTVIEW = n as *mut tagNMLISTVIEW;
        if (*item).iItem >= 0 && ((*item).uNewState & 2u32) != 0 {
            palette_detail(b, (*item).iItem);
        }
    } else if (*n).code == (-2i32 as u32) || (*n).code == (-3i32 as u32) {
        palette_activate(
            b,
            (*(n as *mut tagNMITEMACTIVATE)).iItem,
            (*n).code == (-3i32 as u32),
        );
    } else if (*n).code == (-4i32 as u32) {
        palette_activate(
            b,
            (SendMessageW(
                (*n).hwndFrom,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((1u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32),
            false,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn panel_toolbar(command: i32) {
    if app().prefs.get().is_null() || command == SELECT_TOOL {
        return;
    }
    let mut current: *mut Json = family_at(text(
        app().prefs.get(),
        c"paletteFamily".as_ptr().cast_mut(),
    ));
    let families: *mut Json = family_list();
    let mut child: i32 = family_child(current, command);
    if child < 0 {
        let cfg: *mut i8 = text(app().prefs.get(), c"toolbarConfig".as_ptr().cast_mut());
        let mut key: [i8; 96] = [0; 96];
        snprintf(
            &raw mut key as *mut i8,
            size_of::<[i8; 96]>(),
            c"%s-plan".as_ptr().cast_mut(),
            if (*cfg as i32) != 0 {
                cfg
            } else {
                c"default".as_ptr().cast_mut()
            },
        );
        let rows: *mut Json = get(
            property(
                scene_library().data,
                c"toolbars.layouts".as_ptr().cast_mut(),
            ),
            &raw mut key as *mut i8,
        );
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(families) {
                {
                    let f: *mut Json = at(families, i);
                    let pos: i32 = family_child(f, command);
                    if pos < 0 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut used: bool = false;
                    {
                        let mut j: i32 = 0;
                        while j < count(rows) {
                            {
                                let row: *mut Json = at(rows, j);
                                {
                                    let mut k: i32 = 0;
                                    while k < count(row) {
                                        {
                                            let buttons: *mut Json =
                                                get(at(row, k), c"items".as_ptr().cast_mut());
                                            {
                                                let mut m: i32 = 0;
                                                while m < count(buttons) {
                                                    if is(
                                                        at(buttons, m),
                                                        c"family".as_ptr().cast_mut(),
                                                        text(f, c"family".as_ptr().cast_mut()),
                                                    ) {
                                                        used = true;
                                                    }
                                                    m += 1;
                                                }
                                            }
                                        }
                                        k += 1;
                                    }
                                }
                            }
                            j += 1;
                        }
                    }
                    if (child < 0 || (used as i32) != 0) {
                        current = f;
                        child = pos;
                    }
                    if used {
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
    }
    if child < 0 {
        return;
    }
    let key: *mut i8 = text(current, c"family".as_ptr().cast_mut());
    let value: *mut i8 = str(at(get(current, c"children".as_ptr().cast_mut()), child));
    setstr(
        ensure(
            app().prefs.get(),
            c"lastChildTools".as_ptr().cast_mut(),
            OBJECT,
        ),
        key,
        value,
    );
    palette_family(current);
    if !app().main.get().is_null() {
        SetTimer(app().main.get(), 8u64, 300u32, None);
    }
    if panel_visible(P_PALETTE) {
        browser_refresh(P_PALETTE, true);
    }
}

unsafe fn palette_rows(b: *mut Browser) {
    let key: *mut i8 = text(palette_current(), c"family".as_ptr().cast_mut());
    let families: *mut Json = family_list();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(families) {
            {
                let f: *mut Json = at(families, i);
                if (*(&raw mut (*b).query as *mut u16)) == 0
                    && !is(f, c"family".as_ptr().cast_mut(), key)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut g: *mut Json = null_mut::<Json>();
                let kids: *mut Json = get(f, c"children".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(kids) {
                        {
                            let name: *mut i8 = str(at(kids, j));
                            let a: *mut Json = find_id(
                                get(scene_library().data, c"actions".as_ptr().cast_mut()),
                                name,
                            );
                            let label: *mut i8 =
                                if (*text(a, c"toolbar".as_ptr().cast_mut()) as i32) != 0 {
                                    text(a, c"toolbar".as_ptr().cast_mut())
                                } else {
                                    text(a, c"label".as_ptr().cast_mut())
                                };
                            if a.is_null()
                                || !match_label(b, label, text(a, c"hint".as_ptr().cast_mut()))
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if g.is_null() {
                                g = group_row(
                                    b,
                                    null_mut::<Json>(),
                                    text(f, c"family".as_ptr().cast_mut()),
                                    text(f, c"label".as_ptr().cast_mut()),
                                    true,
                                );
                            }
                            let r: *mut Json = command_row(
                                b,
                                g,
                                command_id(name),
                                label,
                                text(a, c"hint".as_ptr().cast_mut()),
                            );
                            if !r.is_null() {
                                setstr(r, c"childKey".as_ptr().cast_mut(), name);
                            }
                            if !r.is_null()
                                && (is(
                                    get(app().prefs.get(), c"lastChildTools".as_ptr().cast_mut()),
                                    text(f, c"family".as_ptr().cast_mut()),
                                    name,
                                ) as i32)
                                    != 0
                            {
                                snprintf(
                                    &raw mut (*b).selected as *mut i8,
                                    size_of::<[i8; 1024]>(),
                                    c"%s".as_ptr().cast_mut(),
                                    id(r),
                                );
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn stop_route(b: *mut Browser) {
    if (*b).playing {
        KillTimer((*b).host, 2u64);
        (*b).playing = false;
        SetDlgItemTextW((*b).host, B_PLAY, wide_ptr!("Play"));
    }
}

#[no_mangle]
pub unsafe extern "C" fn walk_panel_path() -> *mut Json {
    let Some(owner) = panel(P_WALK) else {
        return null_mut();
    };
    let b = owner.state.as_ptr();
    return (if ((*b).visible as i32) != 0
        && !(*b).walk.is_null()
        && (panel_visible(P_WALK) as i32) != 0
    {
        find_id(get(plan(), c"walkPaths".as_ptr().cast_mut()), id((*b).walk))
    } else {
        null_mut::<Json>()
    });
}

#[no_mangle]
pub unsafe extern "C" fn walk_panel_camera() -> *mut Json {
    let Some(owner) = panel(P_WALK) else {
        return null_mut();
    };
    let b = owner.state.as_ptr();
    return (if ((*b).preview_shown as i32) != 0 && !walk_panel_path().is_null() {
        (*b).frame
    } else {
        null_mut::<Json>()
    });
}

unsafe fn show_frame(b: *mut Browser, time: f64) {
    if (*b).walk.is_null() {
        return;
    }
    let r: *mut Route = &raw mut (*b).route;
    (*b).elapsed = clamp(time, 0.0f64, (*r).duration);
    drop((*b).frame);
    (*b).frame = walk_camera((*b).walk, r, (*b).elapsed);
    SendMessageW(
        (*b).slider,
        (1024 + 5) as u32,
        1u64,
        round(((*b).elapsed * ((*b).ticks as f64)) / (*r).duration) as i64,
    );
    if (*b).index == P_WALK {
        let closest0: i32 = nearest_walk_key(r, (*b).elapsed);
        if SendMessageW((*b).key_list, 327u32, 0u64, 0i64) != (closest0 as i64) {
            SendMessageW((*b).key_list, 334u32, closest0 as u64, 0i64);
        }
        if !app().sel.get().is_null()
            && (is(app().sel.get(), c"id".as_ptr().cast_mut(), id((*b).walk)) as i32) != 0
        {
            app().picked_frame.set(closest0);
        }
        if !app().canvas.get().is_null() {
            InvalidateRect(app().canvas.get(), null_mut::<tagRECT>(), 0);
        }
    }
    let mut msg: [u16; 256] = [0; 256];
    let mut length_text: [i8; 64] = [0; 64];
    let mut distance_text: [u16; 128] = [0; 128];
    plan_length(&raw mut length_text as *mut i8, (*r).length, plan());
    wide(
        &raw mut distance_text as *mut u16,
        ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
        &raw mut length_text as *mut i8,
    );
    swprintf(
        &raw mut msg as *mut u16,
        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%.1f s of %.1f s     %ls"),
        (*b).elapsed,
        (*r).duration,
        &raw mut distance_text as *mut u16,
    );
    SetWindowTextW((*b).info, &raw mut msg as *mut u16);
    InvalidateRect((*b).preview, null_mut::<tagRECT>(), 0);
}

unsafe fn show_route(b: *mut Browser, walk: *mut Json) -> bool {
    if walk.is_null() || (*b).slider.is_null() {
        return false;
    }
    let o: *mut Json = copy(walk);
    let r: *mut Route = &raw mut (*b).route;
    if !path_curve(o, r) {
        drop(o);
        release_route(r);
        return false;
    }
    (*b).walk = o;
    route_heights(plan(), o, r);
    if !(strcmp(id(o), &raw mut (*b).route_id as *mut i8) == 0) {
        snprintf(
            &raw mut (*b).route_id as *mut i8,
            size_of::<[i8; 256]>(),
            c"%s".as_ptr().cast_mut(),
            id(o),
        );
        (*b).elapsed = 0.0f64;
    }
    (*b).ticks = fmax(1000.0f64, ceil((*r).duration * 100.0f64)) as i32;
    SendMessageW((*b).slider, (1024 + 8) as u32, 0u64, (*b).ticks as i64);
    if !(*b).key_list.is_null() {
        let editable: bool = !item_locked(walk);
        EnableWindow(GetDlgItem((*b).host, B_DEFINE), editable as i32);
        EnableWindow(GetDlgItem((*b).host, B_EDIT_KEY), editable as i32);
        SendMessageW((*b).key_list, 331u32, 0u64, 0i64);
        SendMessageW((*b).slider, (1024 + 9) as u32, 0u64, 0i64);
        {
            let mut i: i32 = 0;
            while (i < (*r).controls && !(*(*r).keys.offset(i as isize)).point.is_null()) {
                {
                    let k: Key = *(*r).keys.offset(i as isize);
                    let key: bool = count(get(k.point, c"key".as_ptr().cast_mut())) > 0;
                    let mut desc: [u16; 128] = [0; 128];
                    swprintf(
                        &raw mut desc as *mut u16,
                        (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d%ls  %.2f s"),
                        i + 1,
                        if (key as i32) != 0 {
                            wide_ptr!(" *")
                        } else {
                            wide_ptr!("")
                        },
                        k.arrival,
                    );
                    SendMessageW(
                        (*b).key_list,
                        323u32,
                        0u64,
                        (&raw mut desc as *mut u16) as i64,
                    );
                    if key {
                        SendMessageW(
                            (*b).slider,
                            (1024 + 4) as u32,
                            0u64,
                            round((k.arrival * ((*b).ticks as f64)) / (*r).duration) as i64,
                        );
                    }
                }
                i += 1;
            }
        }
    }
    show_frame(b, (*b).elapsed);
    return true;
}

unsafe fn route_button(b: *mut Browser, cmd: i32) {
    let walk: *mut Json = walk_panel_path();
    if walk.is_null() {
        return;
    }
    let r: *mut Route = &raw mut (*b).route;
    let playing: bool = (*b).playing;
    stop_route(b);
    let mut t: f64 = (*b).elapsed;
    'cases1: {
        match cmd {
            B_RESTART | B_PLAY => {
                if cmd == B_PLAY && (playing as i32) != 0 {
                    return;
                }
                if cmd == B_RESTART || t >= (*r).duration {
                    t = 0.0f64;
                    show_frame(b, 0.0f64);
                }
                (*b).start = GetTickCount64();
                (*b).offset = t;
                if SetTimer((*b).host, 2u64, 33u32, None) != 0 {
                    (*b).playing = true;
                    SetDlgItemTextW((*b).host, B_PLAY, wide_ptr!("Pause"));
                }
                return;
            }
            B_BACK | B_AHEAD => {
                show_frame(
                    b,
                    t + ((if cmd == B_BACK { (-1i32) } else { 1 }) as f64) / 30.0f64,
                );
                return;
            }
            B_PREV_KEY | B_NEXT_KEY => {
                show_frame(b, adjacent_walk_key(r, t, cmd == B_PREV_KEY));
                return;
            }
            B_KEY_LIST | B_EDIT_KEY => {
                let i: i32 = SendMessageW((*b).key_list, 327u32, 0u64, 0i64) as i32;
                if (i < 0 || i >= (*r).controls || (*(*r).keys.offset(i as isize)).point.is_null())
                {
                    return;
                }
                show_frame(b, (*(*r).keys.offset(i as isize)).arrival);
                if cmd == B_EDIT_KEY && !item_locked(walk) {
                    let draft: *mut Json = copy(walk);
                    let mut edit: Route = Route::default();
                    if (path_curve(draft, &raw mut edit) as i32) != 0
                        && (walk_frame_editor(app().main.get(), draft, &raw mut edit, i) as i32)
                            != 0
                        && find_id(get(plan(), c"walkPaths".as_ptr().cast_mut()), id(draft)) == walk
                    {
                        put(
                            walk,
                            c"points".as_ptr().cast_mut(),
                            copy(get(draft, c"points".as_ptr().cast_mut())),
                        );
                        changed(true);
                    }
                    release_route(&raw mut edit);
                    drop(draft);
                }
                return;
            }
            B_CAMERA => {
                if !save_walk_camera((*b).frame) {
                    notice(wide_ptr!(
                        "Could not open a camera at this frame. Check the position and target."
                    ));
                }
                return;
            }
            B_DEFINE => {
                walk_specification(walk);
                return;
            }
            B_RECORD => {
                select_one(walk);
                dispatch_browser(WALK_FILE);
                return;
            }
            _ => {}
        }
    }
}

unsafe fn free_preview(b: *mut Browser) {
    stop_route(b);
    if !(*b).walk.is_null() && (*b).index == P_WALK && !app().canvas.get().is_null() {
        InvalidateRect(app().canvas.get(), null_mut::<tagRECT>(), 0);
    }
    release_route(&raw mut (*b).route);
    drop((*b).frame);
    drop((*b).walk);
    (*b).walk = {
        let value = null_mut::<Json>();
        (*b).frame = value;
        value
    };
    preview_dispose(&raw mut (*b).model);
    free_material_map(&raw mut (*b).map);
    (*b).model = SpecPreview::default();
    (*b).preview_mode = 0;
}

/* The main Library Browser keeps the folder tree in place while the
result list changes. Only small identifiers and presentation state
are retained here. The catalog and the plan still own the objects. */

unsafe fn catalog_prefs() -> *mut Json {
    let prefs: *mut Json = ensure(
        app().prefs.get(),
        c"libraryBrowser".as_ptr().cast_mut(),
        OBJECT,
    );
    return if !prefs.is_null() {
        prefs
    } else {
        put(
            app().prefs.get(),
            c"libraryBrowser".as_ptr().cast_mut(),
            node(OBJECT),
        )
    };
}

unsafe fn catalog_save_view(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    let prefs: *mut Json = catalog_prefs();
    let panes: *mut Json = put(prefs, c"panels".as_ptr().cast_mut(), node(OBJECT));
    setstr(
        prefs,
        c"mode".as_ptr().cast_mut(),
        if ((*c).tiles as i32) != 0 {
            c"tiles".as_ptr().cast_mut()
        } else {
            c"list".as_ptr().cast_mut()
        },
    );
    setbool(prefs, c"subfolders".as_ptr().cast_mut(), (*b).deep);
    setstr(
        prefs,
        c"folder".as_ptr().cast_mut(),
        &raw mut (*b).filter_path as *mut i8,
    );
    setbool(panes, c"folders".as_ptr().cast_mut(), (*c).folders);
    setbool(panes, c"results".as_ptr().cast_mut(), (*c).results);
    setbool(panes, c"preview".as_ptr().cast_mut(), (*b).show_preview);
    setbool(panes, c"details".as_ptr().cast_mut(), (*b).show_details);
    let sizes: *mut Json = put(prefs, c"sizes".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < 3 {
            push_number(sizes, (*c).size[i as usize]);
            i += 1;
        }
    }
    SetTimer(app().main.get(), 8u64, 300u32, None);
}

unsafe fn catalog_save_expansion(b: *mut Browser) {
    let expanded: *mut Json = put(
        catalog_prefs(),
        c"expanded".as_ptr().cast_mut(),
        node(ARRAY),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*b).rows) {
            {
                let folder: *mut Json = at((*b).rows, i);
                if count(expanded) >= 256 {
                    break 'cycle1;
                }
                if ((SendMessageW((*b).tree, (4352 + 39) as u32, (*b).handle(i) as u64, 32i64)
                    as u32)
                    & 32u32)
                    != 0
                {
                    push(expanded, string_value(id(folder)));
                }
            }
            i += 1;
        }
    }
    SetTimer(app().main.get(), 8u64, 300u32, None);
}

unsafe fn catalog_remember(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    let h: *mut Json = (*c).history;
    while count(h) > (*c).cursor + 1 {
        remove_at(h, count(h) - 1);
    }
    if count(h) >= CATALOG_HISTORY {
        remove_at(h, 0);
    }
    let state: *mut Json = push(h, node(OBJECT));
    setstr(
        state,
        c"folder".as_ptr().cast_mut(),
        &raw mut (*b).filter_path as *mut i8,
    );
    setbool(state, c"favorites".as_ptr().cast_mut(), (*b).favorites);
    put(state, c"terms".as_ptr().cast_mut(), copy((*c).terms_list));
    (*c).cursor = count(h) - 1;
}

unsafe fn catalog_navigate(b: *mut Browser) {
    catalog_remember(b);
    catalog_save_view(b);
    catalog_results(b);
}

unsafe fn catalog_go(b: *mut Browser, delta: i32) {
    let c: *mut CatalogPane = (*b).catalog;
    let state: *mut Json = at((*c).history, (*c).cursor + delta);
    if state.is_null() {
        return;
    }
    (*c).cursor += delta;
    (*c).forced = false;
    snprintf(
        &raw mut (*b).filter_path as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        text(state, c"folder".as_ptr().cast_mut()),
    );
    (*b).favorites = flag(state, c"favorites".as_ptr().cast_mut());
    drop((*c).terms_list);
    (*c).terms_list = copy(get(state, c"terms".as_ptr().cast_mut()));
    (*b).selected[0] = 0 as i8;
    catalog_save_view(b);
    catalog_results(b);
}

fn catalog_order(a: PlanRef<'_>, b: PlanRef<'_>) -> std::cmp::Ordering {
    let mut x = [0u16; 1024];
    let mut y = [0u16; 1024];
    // SAFETY: wide writes at most the supplied capacity, ending with zero.
    // CompareStringEx borrows the two completed labels for this call.
    let n = unsafe {
        wide(
            x.as_mut_ptr(),
            x.len() as i32,
            a.text(c"label").as_ptr().cast_mut(),
        );
        wide(
            y.as_mut_ptr(),
            y.len() as i32,
            b.text(c"label").as_ptr().cast_mut(),
        );
        CompareStringEx(
            null_mut(),
            1,
            x.as_mut_ptr(),
            -1,
            y.as_mut_ptr(),
            -1,
            null_mut(),
            null_mut(),
            0,
        )
    };
    match n {
        0 | 2 => a.id().cmp(b.id()),
        _ => n.cmp(&2),
    }
}

unsafe fn catalog_collect(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    (*b).pictures.pending = 0;
    KillTimer((*b).host, 3u64);
    (SendMessageW((*c).list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    drop((*c).items);
    (*c).items = node(ARRAY);
    asset_folder(b, c"core".as_ptr().cast_mut());
    asset_folder(b, c"user".as_ptr().cast_mut());
    let saved: *mut Json = get(catalog_prefs(), c"expanded".as_ptr().cast_mut());
    {
        let mut source: i32 = 0;
        while source <= LIB_USER {
            {
                let items: *mut Json = asset_collection(source);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            let mut path: [i8; 1024] = [0; 1024];
                            let mut key: [i8; 1024] = [0; 1024];
                            if (*id(o)) == 0 || !library_path(o, source, &raw mut path as *mut i8) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (source == LIB_MATERIAL || source == LIB_USER)
                                && !find_id(asset_collection(LIB_CUSTOM), id(o)).is_null()
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if count((*c).items) >= 4096 {
                                break 'cycle2;
                            }
                            if (snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 1024]>(),
                                c"%s:%s".as_ptr().cast_mut(),
                                SOURCE_PREFIX[source as usize],
                                id(o),
                            ) >= (size_of::<[i8; 1024]>() as i32))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let g: *mut Json = asset_folder(b, &raw mut path as *mut i8);
                            if g.is_null() {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let r: *mut Json = push((*c).items, node(OBJECT));
                            setstr(r, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                            setnum(r, c"type".as_ptr().cast_mut(), NODE_ASSET as f64);
                            setnum(r, c"source".as_ptr().cast_mut(), source as f64);
                            setstr(r, c"ref".as_ptr().cast_mut(), id(o));
                            if source == LIB_OBJECT {
                                setnum(r, c"objectIndex".as_ptr().cast_mut(), i as f64);
                            }
                            setstr(r, c"path".as_ptr().cast_mut(), &raw mut path as *mut i8);
                            setstr(r, c"label".as_ptr().cast_mut(), asset_name(o, source));
                            {
                                let mut item: *mut c_void = handle_of(b, g);
                                while !item.is_null() {
                                    {
                                        let folder: *mut Json = row_of(b, item);
                                        if !folder.is_null() {
                                            setnum(
                                                folder,
                                                c"count".as_ptr().cast_mut(),
                                                num(folder, c"count".as_ptr().cast_mut()) + 1.0f64,
                                            );
                                        }
                                    }
                                    item = SendMessageW(
                                        (*b).tree,
                                        (4352 + 10) as u32,
                                        3u64,
                                        item as i64,
                                    ) as *mut c_void;
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            source += 1;
        }
    }
    if count((*c).items) > 1 {
        PlanEdit::from_raw((*c).items).sort_rows(catalog_order);
    }
    {
        let mut i: i32 = 0;
        while i < count((*b).rows) {
            {
                let r: *mut Json = at((*b).rows, i);
                let path: *mut i8 = id(r);
                let open: bool = (if !saved.is_null() {
                    (member(saved, path) as i32)
                } else {
                    ((strcmp(path, c"core".as_ptr().cast_mut()) == 0
                        || strcmp(path, c"core/Architectural".as_ptr().cast_mut()) == 0
                        || strcmp(path, c"core/Interiors".as_ptr().cast_mut()) == 0)
                        as i32)
                }) != 0;
                setbool(r, c"expanded".as_ptr().cast_mut(), open);
                let mut sort: tagTVSORTCB = tagTVSORTCB {
                    hParent: (*b).handle(i),
                    lpfnCompare: Some(compare_assets),
                    lParam: (*b).ticket as i64,
                };
                (SendMessageW((*b).tree, (4352 + 21) as u32, 0u64, &raw mut sort as i64) as i32);
                let mut title: [u16; 1024] = [0; 1024];
                let mut line: [u16; 1100] = [0; 1100];
                wide(
                    &raw mut title as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    text(r, c"label".as_ptr().cast_mut()),
                );
                swprintf(
                    &raw mut line as *mut u16,
                    (((size_of::<[u16; 1100]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%ls (%d)"),
                    &raw mut title as *mut u16,
                    num(r, c"count".as_ptr().cast_mut()) as i32,
                );
                let mut item: tagTVITEMW = tagTVITEMW {
                    mask: 1u32,
                    hItem: (*b).handle(i),
                    pszText: &raw mut line as *mut u16,
                    ..Default::default()
                };
                (SendMessageW((*b).tree, (4352 + 63) as u32, 0u64, &raw mut item as i64) as i32);
            }
            i += 1;
        }
    }
    if (*(&raw mut (*b).filter_path as *mut i8) as i32) != 0
        && find_id((*b).rows, &raw mut (*b).filter_path as *mut i8).is_null()
    {
        (*b).filter_path[0] = 0 as i8;
        (*c).forced = false;
    }
    if count((*c).history) == 0 {
        catalog_remember(b);
    }
}

fn asset_type_text(o: PlanRef<'_>, source: i32) -> *mut i8 {
    return if source == LIB_OBJECT {
        c"Library Object".as_ptr().cast_mut()
    } else {
        (if source >= LIB_MATERIAL {
            c"Material".as_ptr().cast_mut()
        } else {
            (if (o.is(c"kind", c"door") as i32) != 0 {
                c"Door".as_ptr().cast_mut()
            } else {
                (if (o.is(c"kind", c"window") as i32) != 0 {
                    c"Window".as_ptr().cast_mut()
                } else {
                    c"Doorway".as_ptr().cast_mut()
                })
            })
        })
    };
}

unsafe fn asset_size(out: *mut i8, item: *mut Json, source: i32) {
    if source >= LIB_MATERIAL {
        snprintf(
            out,
            256usize,
            c"%s".as_ptr().cast_mut(),
            if (*text(item, c"texture".as_ptr().cast_mut()) as i32) != 0 {
                text(item, c"texture".as_ptr().cast_mut())
            } else {
                text(item, c"color".as_ptr().cast_mut())
            },
        );
        return;
    }
    let d: *mut Json = if source == LIB_STYLE {
        get(item, c"defaults".as_ptr().cast_mut())
    } else {
        item
    };
    let mut w: [i8; 64] = [0; 64];
    let mut h: [i8; 64] = [0; 64];
    let mut depth: [i8; 64] = [0; 64];
    plan_length(
        &raw mut w as *mut i8,
        num(d, c"width".as_ptr().cast_mut()),
        plan(),
    );
    plan_length(
        &raw mut h as *mut i8,
        num(d, c"height".as_ptr().cast_mut()),
        plan(),
    );
    plan_length(
        &raw mut depth as *mut i8,
        num(d, c"depth".as_ptr().cast_mut()),
        plan(),
    );
    snprintf(
        out,
        256usize,
        c"%s x %s%s%s".as_ptr().cast_mut(),
        &raw mut w as *mut i8,
        if source == LIB_OBJECT {
            (&raw mut depth as *mut i8)
        } else {
            c"".as_ptr().cast_mut()
        },
        if source == LIB_OBJECT {
            c" x ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        &raw mut h as *mut i8,
    );
}

unsafe fn catalog_result_details(out: *mut i8, r: *mut Json, item: *mut Json, source: i32, n: i32) {
    let mut size: [i8; 256] = [0; 256];
    let mut info: [i8; 320] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    asset_size(&raw mut size as *mut i8, item, source);
    if source == LIB_OBJECT {
        let mut elev: [i8; 64] = [0; 64];
        plan_length(
            &raw mut elev as *mut i8,
            num(item, c"elevation".as_ptr().cast_mut()),
            plan(),
        );
        snprintf(
            &raw mut info as *mut i8,
            size_of::<[i8; 320]>(),
            c"%s%s%s".as_ptr().cast_mut(),
            if (is(
                item,
                c"mount".as_ptr().cast_mut(),
                c"wall".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Wall mounted".as_ptr().cast_mut()
            } else {
                (if (is(
                    item,
                    c"mount".as_ptr().cast_mut(),
                    c"ceiling".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"Ceiling mounted".as_ptr().cast_mut()
                } else {
                    c"On the floor".as_ptr().cast_mut()
                })
            },
            if num(item, c"elevation".as_ptr().cast_mut()) != 0.0 {
                c"    Elevation ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            if num(item, c"elevation".as_ptr().cast_mut()) != 0.0 {
                (&raw mut elev as *mut i8)
            } else {
                c"".as_ptr().cast_mut()
            },
        );
    } else if source == LIB_STYLE {
        let mut sill: [i8; 64] = [0; 64];
        plan_length(
            &raw mut sill as *mut i8,
            num(
                get(item, c"defaults".as_ptr().cast_mut()),
                c"sill".as_ptr().cast_mut(),
            ),
            plan(),
        );
        let height: bool = num(
            get(item, c"defaults".as_ptr().cast_mut()),
            c"sill".as_ptr().cast_mut(),
        ) != 0.0f64;
        snprintf(
            &raw mut info as *mut i8,
            size_of::<[i8; 320]>(),
            c"%s%s%s%s".as_ptr().cast_mut(),
            if (height as i32) != 0 {
                c"Floor to bottom ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            if (height as i32) != 0 {
                (&raw mut sill as *mut i8)
            } else {
                c"".as_ptr().cast_mut()
            },
            if (height as i32) != 0 && (*text(item, c"note".as_ptr().cast_mut()) as i32) != 0 {
                c"    ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            text(item, c"note".as_ptr().cast_mut()),
        );
    } else {
        snprintf(
            &raw mut info as *mut i8,
            size_of::<[i8; 320]>(),
            c"%s".as_ptr().cast_mut(),
            text(item, c"color".as_ptr().cast_mut()),
        );
    }
    let path: *mut i8 = text(r, c"path".as_ptr().cast_mut());
    let sub: *mut i8 = strchr(path, 47);
    format_utf8!(
        out,
        (2048usize),
        c"%s%s\r\n%s    %.236s%s%s\r\n%s%s%s".as_ptr().cast_mut(),
        asset_name(item, source),
        (if (n != 0) {
            c"    Replace selection".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        }),
        asset_type_text(PlanRef::from_raw(item), source),
        ((&raw mut size) as *mut i8),
        (if (((*((&raw mut info) as *mut i8)) as i32) != 0) {
            c"    ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        }),
        ((&raw mut info) as *mut i8),
        root_names[(strncmp(path, c"user".as_ptr().cast_mut(), 4) == 0) as usize],
        (if !(sub).is_null() {
            c" / ".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        }),
        (if !(sub).is_null() {
            (sub).offset((1isize))
        } else {
            c"".as_ptr().cast_mut()
        })
    );
}

unsafe fn catalog_width(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    if (*c).tiles {
        return;
    }
    let mut box_: tagRECT = tagRECT::default();
    GetClientRect((*c).list, &raw mut box_);
    let each: i32 = if box_.right > ui_px(345) {
        ui_px(145)
    } else {
        0
    };
    (SendMessageW(
        (*c).list,
        (4096 + 30) as u32,
        0u64,
        (((((((((fmax(ui_px(52) as f64, (box_.right - each - ui_px(2)) as f64) as i32) as u64)
            & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
    (SendMessageW(
        (*c).list,
        (4096 + 30) as u32,
        1u64,
        ((((((((each as u64) & 65535u64) as u16) as u32)
            | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32) as i64),
    ) as i32);
}

unsafe fn catalog_buttons(b: *mut Browser, count0: i32) {
    let c: *mut CatalogPane = (*b).catalog;
    let mut title: [u16; 512] = [0; 512];
    EnableWindow((*c).previous, ((*c).cursor > 0) as i32);
    EnableWindow(
        (*c).forward,
        (((*c).cursor < count((*c).history) - 1) as i32),
    );
    SendMessageW(
        (*c).starred,
        241u32,
        (if ((*b).favorites as i32) != 0 { 1 } else { 0 }) as u64,
        0i64,
    );
    SendMessageW(
        (*c).subfolders,
        241u32,
        (if ((*b).deep as i32) != 0 { 1 } else { 0 }) as u64,
        0i64,
    );
    SetWindowTextW(
        (*c).mode,
        if ((*c).tiles as i32) != 0 {
            wide_ptr!("List")
        } else {
            wide_ptr!("Tiles")
        },
    );
    SetWindowTextW(
        (*c).starred,
        if ((*b).favorites as i32) != 0 {
            wide_ptr!("★")
        } else {
            wide_ptr!("☆")
        },
    );
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Filter Results (%d)"),
        count0,
    );
    SetWindowTextW((*c).results_title, &raw mut title as *mut u16);
    let path: *mut i8 = &raw mut (*b).filter_path as *mut i8;
    let n: i32 = count((*c).terms_list);
    let mut chip: [i8; 2048] = [0; 2048];
    let folder: *mut Json = find_id((*b).rows, path);
    snprintf(
        &raw mut chip as *mut i8,
        size_of::<[i8; 2048]>(),
        c"%s".as_ptr().cast_mut(),
        if n != 0 {
            str(at((*c).terms_list, n - 1))
        } else {
            text(folder, c"label".as_ptr().cast_mut())
        },
    );
    let mut text0: [u16; 2048] = [0; 2048];
    wide(
        &raw mut text0 as *mut u16,
        ((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32),
        &raw mut chip as *mut i8,
    );
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%.128ls  ×"),
        &raw mut text0 as *mut u16,
    );
    SetWindowTextW((*c).parameter, &raw mut title as *mut u16);
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Filters (%d)"),
        n + (if (*path as i32) != 0 { 1 } else { 0 })
            + (if ((*b).favorites as i32) != 0 { 1 } else { 0 }),
    );
    SetWindowTextW((*c).terms, &raw mut title as *mut u16);
    let replace: i32 = replaceable(-1i32);
    if count0 == 0 {
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            if ((*b).favorites as i32) != 0 {
                wide_ptr!("No favorites here")
            } else {
                wide_ptr!("No items match")
            },
        );
    } else if replace != 0 {
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d selected for replacement"),
            replace,
        );
    } else if app().tool.get() == PLACE
        || app().tool.get() == PAINT_TOOL
        || app().tool.get() == DOOR
        || app().tool.get() == WINDOW_TOOL
    {
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Esc ends placing"),
        );
    } else {
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d items%ls"),
            count0,
            if count((*c).items) >= 4096 {
                wide_ptr!(" (limit reached)")
            } else {
                wide_ptr!("")
            },
        );
    }
    SetWindowTextW((*b).status, &raw mut title as *mut u16);
}

unsafe fn catalog_results(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    if ((*b).filling as i32) != 0 || c.is_null() || (*c).items.is_null() {
        return;
    }
    (*b).filling = true;
    (*b).generation += 1;
    KillTimer((*b).host, 1u64);
    KillTimer((*b).host, 3u64);
    (*b).pictures.pending = 0;
    GetWindowTextW(
        (*b).search,
        &raw mut (*b).query as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
    );
    let mut terms: [[u16; 512]; 16] = [[0; 512]; 16];
    let nt: i32 = count((*c).terms_list);
    {
        let mut i: i32 = 0;
        while i < count((*c).terms_list) {
            wide(
                (&raw mut terms as *mut [u16; 512]).offset(i as isize) as *mut u16,
                512,
                str(at((*c).terms_list, i)),
            );
            i += 1;
        }
    }
    let folder: *mut Json = find_id((*b).rows, &raw mut (*b).filter_path as *mut i8);
    if folder.is_null() {
        (*b).filter_path[0] = 0 as i8;
    }
    let node0: *mut c_void = handle_of(b, folder);
    (SendMessageW((*b).tree, (4352 + 11) as u32, 9u64, node0 as i64) as i32);
    if !node0.is_null() {
        (SendMessageW((*b).tree, (4352 + 20) as u32, 0u64, node0 as i64) as i32);
    }
    let list: *mut c_void = (*c).list;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let mut n: i32 = 0;
    let mut chosen: i32 = -1i32;
    let favorites: *mut Json = fav_items();
    let len: usize = strlen(&raw mut (*b).filter_path as *mut i8);
    {
        let mut i: i32 = 0;
        'cycle2: while i < count((*c).items) {
            {
                let r: *mut Json = at((*c).items, i);
                let path: *mut i8 = text(r, c"path".as_ptr().cast_mut());
                if len != 0
                    && (strncmp(path, &raw mut (*b).filter_path as *mut i8, len) != 0
                        || ((*path.offset(len as isize) as i32) != 0
                            && ((*path.offset(len as isize) as i32) != 47
                                || (!(*b).deep
                                    && !(*c).forced
                                    && nt == 0
                                    && (*(&raw mut (*b).query as *mut u16)) == 0))))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let starred: bool = member(favorites, id(r));
                if ((*b).favorites as i32) != 0 && !starred {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let item: *mut Json = asset_of(r);
                let source: i32 = num(r, c"source".as_ptr().cast_mut()) as i32;
                if item.is_null()
                    || !library_match(item, source, path, &raw mut (*b).query as *mut u16)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut j: i32 = 0;
                while (j < nt
                    && (library_match(
                        item,
                        source,
                        path,
                        (&raw mut terms as *mut [u16; 512]).offset(j as isize) as *mut u16,
                    ) as i32)
                        != 0)
                {
                    j += 1;
                }
                if j != nt {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut label: [u16; 1024] = [0; 1024];
                let mut name: [u16; 1032] = [0; 1032];
                wide(
                    &raw mut label as *mut u16,
                    ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                    text(r, c"label".as_ptr().cast_mut()),
                );
                swprintf(
                    &raw mut name as *mut u16,
                    (((size_of::<[u16; 1032]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%ls%ls"),
                    if (starred as i32) != 0 {
                        wide_ptr!("★ ")
                    } else {
                        wide_ptr!("")
                    },
                    &raw mut label as *mut u16,
                );
                let mut entry: tagLVITEMW = tagLVITEMW {
                    mask: ((1 | 4) | 2) as u32,
                    iItem: n,
                    pszText: &raw mut name as *mut u16,
                    iImage: -1i32,
                    lParam: (i + 1) as i64,
                    ..Default::default()
                };
                let index: i32 =
                    SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut entry as i64) as i32;
                if index < 0 {
                    break 'cycle2;
                }
                n += 1;
                if !(*c).tiles {
                    let mut size: [i8; 256] = [0; 256];
                    asset_size(&raw mut size as *mut i8, item, source);
                    wide(
                        &raw mut label as *mut u16,
                        ((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32),
                        &raw mut size as *mut i8,
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                        _macro_lvi.iSubItem = 1;
                        _macro_lvi.pszText = &raw mut label as *mut u16;
                        SendMessageW(
                            list,
                            (4096 + 116) as u32,
                            index as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                if is(
                    r,
                    c"id".as_ptr().cast_mut(),
                    &raw mut (*b).selected as *mut i8,
                ) {
                    chosen = index;
                }
            }
            i += 1;
        }
    }
    catalog_buttons(b, n);
    if chosen >= 0 {
        {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                chosen as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            chosen as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    } else {
        (*b).selected[0] = 0 as i8;
    }
    (*b).filling = false;
    SendMessageW(list, 11u32, 1u64, 0i64);
    size_browser(b);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    preview_selection(b);
}

unsafe fn catalog_picture(
    item: *mut Json,
    source: i32,
    size: i32,
    large: *mut c_void,
) -> *mut c_void {
    if large.is_null() && source >= LIB_MATERIAL {
        return swatch_bitmap(item, size);
    }
    let mut bi: tagBITMAPINFO = tagBITMAPINFO {
        bmiHeader: tagBITMAPINFOHEADER {
            biSize: (size_of::<tagBITMAPINFOHEADER>() as u32),
            biWidth: size,
            biHeight: -size,
            biPlanes: 1u16,
            biBitCount: 32u16,
            biCompression: 0u32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = null_mut::<c_void>();
    let bmp: *mut c_void = CreateDIBSection(
        null_mut::<c_void>(),
        &raw mut bi,
        0u32,
        &raw mut bits,
        null_mut::<c_void>(),
        0u32,
    );
    let dc: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
    let old: *mut c_void = if !dc.is_null() && !bmp.is_null() && !bits.is_null() {
        SelectObject(dc, bmp)
    } else {
        null_mut::<c_void>()
    };
    if old.is_null() {
        if !dc.is_null() {
            DeleteDC(dc);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        return null_mut::<c_void>();
    }
    let mut r: tagRECT = tagRECT {
        left: 0,
        top: 0,
        right: size,
        bottom: size,
    };
    FillRect(dc, &raw mut r, GetStockObject(0));
    if !large.is_null() {
        let src: *mut c_void = CreateCompatibleDC(null_mut::<c_void>());
        let previous: *mut c_void = if !src.is_null() {
            SelectObject(src, large)
        } else {
            null_mut::<c_void>()
        };
        SetStretchBltMode(dc, 4);
        SetBrushOrgEx(dc, 0, 0, null_mut::<tagPOINT>());
        let mut image: tagBITMAP = tagBITMAP::default();
        let drawn: bool = (!previous.is_null()
            && GetObjectW(
                large,
                (size_of::<tagBITMAP>() as i32),
                &raw mut image as *mut c_void,
            ) != 0
            && StretchBlt(
                dc,
                0,
                0,
                size,
                size,
                src,
                0,
                0,
                image.bmWidth,
                image.bmHeight,
                13369376u32,
            ) != 0);
        if !previous.is_null() {
            SelectObject(src, previous);
        }
        if !src.is_null() {
            DeleteDC(src);
        }
        if !drawn {
            SelectObject(dc, old);
            DeleteDC(dc);
            DeleteObject(bmp);
            return null_mut::<c_void>();
        }
    } else {
        let mut preview: SpecPreview = SpecPreview::default();
        if asset_model(&raw mut preview, item, source, source == LIB_STYLE, false) {
            preview_paint(&raw mut preview, dc, r);
        }
        preview_dispose(&raw mut preview);
    }
    GdiFlush();
    {
        let mut i: i32 = 0;
        while i < size * size {
            *(bits as *mut u32).offset(i as isize) |= 4278190080u32;
            i += 1;
        }
    }
    SelectObject(dc, old);
    DeleteDC(dc);
    return bmp;
}

unsafe fn catalog_row(c: *mut CatalogPane, index: i32) -> *mut Json {
    let mut lvi: tagLVITEMW = tagLVITEMW {
        mask: 4u32,
        iItem: index,
        ..Default::default()
    };
    if (index < 0
        || (SendMessageW((*c).list, (4096 + 75) as u32, 0u64, &raw mut lvi as i64) as i32) == 0)
    {
        return null_mut::<Json>();
    }
    return at((*c).items, (lvi.lParam as i32) - 1);
}

unsafe fn catalog_image(b: *mut Browser, index: i32, render: bool) -> i32 {
    let c: *mut CatalogImages = &raw mut (*b).pictures;
    let row: *mut Json = if !(*b).catalog.is_null() {
        catalog_row((*b).catalog, index)
    } else {
        at((*b).rows, index)
    };
    if row.is_null()
        || (*c).images[0].is_null()
        || (!(*b).catalog.is_null() && (*c).images[1].is_null())
        || ((*b).catalog.is_null() && num(row, c"type".as_ptr().cast_mut()) != (NODE_ASSET as f64))
    {
        return -2i32;
    }
    let source: i32 = num(row, c"source".as_ptr().cast_mut()) as i32;
    let mut stamp: u64 = json_stamp(0u64, get(row, c"id".as_ptr().cast_mut()));
    if source >= LIB_CUSTOM {
        stamp = json_stamp(stamp, asset_of(row));
    }
    {
        let mut i: i32 = 0;
        while i < CATALOG_ICONS {
            if (*c).hashes[i as usize] == stamp {
                return i;
            }
            i += 1;
        }
    }
    if !render {
        {
            let mut i: i32 = 0;
            while i < (*c).pending {
                if (*c).queue[i as usize] == index {
                    return -2i32;
                }
                i += 1;
            }
        }
        if (*c).pending < CATALOG_ICONS {
            (*c).queue[{
                let old = (*c).pending;
                (*c).pending += 1;
                old
            } as usize] = index;
            if (*c).pending == 1 {
                SetTimer((*b).host, 3u64, 10u32, None);
            }
        }
        return -2i32;
    }
    let item: *mut Json = asset_of(row);
    if item.is_null() {
        return -2i32;
    }
    let big: *mut c_void = catalog_picture(
        item,
        source,
        thumbnail_px(if !(*b).catalog.is_null() {
            CATALOG_TILE
        } else {
            CATALOG_TREE
        }),
        null_mut::<c_void>(),
    );
    let small: *mut c_void = if !big.is_null() && !(*b).catalog.is_null() {
        catalog_picture(item, source, thumbnail_px(CATALOG_SMALL), big)
    } else {
        null_mut::<c_void>()
    };
    let mut slot: i32 = ({
        let old = (*c).next;
        (*c).next += 1;
        old
    } % (CATALOG_ICONS as u32)) as i32;
    (*c).hashes[slot as usize] = 0u64;
    if (!big.is_null()
        && ImageList_Replace((*c).images[0], slot, big, null_mut::<c_void>()) != 0
        && ((*b).catalog.is_null()
            || (!small.is_null()
                && ImageList_Replace((*c).images[1], slot, small, null_mut::<c_void>()) != 0)))
    {
        (*c).hashes[slot as usize] = stamp;
    } else {
        slot = -2i32;
    }
    if !small.is_null() {
        DeleteObject(small);
    }
    if !big.is_null() {
        DeleteObject(big);
    }
    return slot;
}

/* Run expensive rendering only between input messages. Scrolling past a
requested item removes it from the queue without creating a preview. */

unsafe fn catalog_load_visible(b: *mut Browser) {
    let c: *mut CatalogImages = &raw mut (*b).pictures;
    let control: *mut c_void = if !(*b).catalog.is_null() {
        (*(*b).catalog).list
    } else {
        (*b).tree
    };
    let mut client: tagRECT = tagRECT::default();
    GetClientRect(control, &raw mut client);
    'cycle1: while (*c).pending > 0 {
        let index: i32 = (*c).queue[0];
        memmove(
            (&raw mut (*c).queue as *mut i32) as *mut c_void,
            (&raw mut (*c).queue as *mut i32).offset(1isize) as *mut c_void,
            (({
                (*c).pending -= 1;
                (*c).pending
            } as usize)
                * size_of::<i32>()),
        );
        let mut item: tagRECT = tagRECT::default();
        let mut clip: tagRECT = tagRECT::default();
        if !(*b).visible {
            {
                continue 'cycle1;
            }
        }
        if !(*b).catalog.is_null() {
            if (!(*(*b).catalog).results
                || (SendMessageW(
                    control,
                    (4096 + 14) as u32,
                    index as u64,
                    (if !(&raw mut item).is_null() {
                        {
                            (*(&raw mut item)).left = 0;
                            (&raw mut item as i64)
                        }
                    } else {
                        ((null_mut::<c_void>() as *mut tagRECT) as i64)
                    }),
                ) as i32)
                    == 0)
            {
                {
                    continue 'cycle1;
                }
            }
        } else if (index < 0 || index >= count((*b).rows) || {
            (*(&raw mut item as *mut *mut c_void)) = (*b).handle(index);
            (SendMessageW(control, (4352 + 4) as u32, 0u64, &raw mut item as i64) as i32)
        } == 0)
        {
            {
                continue 'cycle1;
            }
        }
        if IntersectRect(&raw mut clip, &raw mut client, &raw mut item) == 0 {
            {
                continue 'cycle1;
            }
        }
        if catalog_image(b, index, true) >= 0 {
            InvalidateRect(control, &raw mut clip, 0);
        }
        break 'cycle1;
    }
    if (*c).pending == 0 {
        KillTimer((*b).host, 3u64);
    }
}

unsafe fn catalog_mode(b: *mut Browser, tiles: bool) {
    let c: *mut CatalogPane = (*b).catalog;
    if (tiles as i32) == ((*c).tiles as i32) {
        return;
    }
    (*c).tiles = tiles;
    let style: i64 = GetWindowLongPtrW((*c).list, -16i32);
    SetWindowLongPtrW(
        (*c).list,
        -16i32,
        (style & (!3i64)) | ((if (tiles as i32) != 0 { 0 } else { 1 }) as i64),
    );
    SetWindowPos(
        (*c).list,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        ((((32 | 2) | 1) | 4) | 16) as u32,
    );
    if tiles {
        (SendMessageW(
            (*c).list,
            (4096 + 53) as u32,
            0u64,
            (((((((ui_px(90) as u64) & 65535u64) as u16) as u32)
                | (((((ui_px(97) as u64) & 65535u64) as u16) as u32) << 16)) as i32)
                as i64),
        ) as u32);
    }
    catalog_save_view(b);
    catalog_results(b);
}

unsafe extern "C" fn results_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    if msg == 522u32 && ((((wp & 65535u64) as u16) as i32) & 8) != 0 {
        catalog_mode(b, (((((wp >> 16) & 65535u64) as u16) as i16) as i32) > 0);
        return 0i64;
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn populate(b: *mut Browser) {
    if ((*b).filling as i32) != 0 || (*b).tree.is_null() || plan().is_null() {
        return;
    }
    (*b).filling = true;
    (*b).generation += 1;
    (*b).pictures.pending = 0;
    KillTimer((*b).host, 3u64);
    if !(*b).strip.is_null() {
        update_strip(b, true);
    }
    let expanded: *mut Json = node(OBJECT);
    let mut first: i32 = 0;
    let top: *mut c_void = (SendMessageW(
        (*b).tree,
        (4352 + 10) as u32,
        5u64,
        (null_mut::<c_void>() as i64),
    ) as *mut c_void);
    {
        let mut i: i32 = 0;
        while i < count((*b).rows) {
            {
                let row: *mut Json = at((*b).rows, i);
                if top == ((*b).handle(i)) {
                    first = i;
                }
                if num(row, c"type".as_ptr().cast_mut()) == (NODE_FOLDER as f64) {
                    setbool(
                        expanded,
                        id(row),
                        ((SendMessageW((*b).tree, (4352 + 39) as u32, (*b).handle(i) as u64, 32i64)
                            as u32)
                            & 32u32)
                            != 0u32,
                    );
                }
            }
            i += 1;
        }
    }
    GetWindowTextW(
        (*b).search,
        &raw mut (*b).query as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
    );
    SendMessageW((*b).tree, 11u32, 0u64, 0i64);
    (SendMessageW(
        (*b).tree,
        (4352 + 1) as u32,
        0u64,
        ((-65536i32 as u64) as *mut c_void) as i64,
    ) as i32);
    free_preview(b);
    drop((*b).rows);
    (*b).rows = node(ARRAY);
    if asset_panel((*b).index) {
        catalog_rows(b);
    } else if doc_panel((*b).index) {
        project_rows(b);
    } else {
        'cases2: {
            match (*b).index {
                P_LAYERS => {
                    layer_rows(b);
                }
                P_HISTORY => {
                    history_rows(b);
                }
                P_PALETTE => {
                    palette_rows(b);
                }
                P_PROPERTIES => {
                    property_rows(b);
                }
                P_ESTIMATE => {
                    estimate_rows(b);
                }
                _ => {}
            }
        }
    }
    let mut results: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count((*b).rows) {
            {
                let row: *mut Json = at((*b).rows, i);
                if num(row, c"type".as_ptr().cast_mut()) == (NODE_FOLDER as f64) {
                    if ((*b).catalog.is_null()
                        && ((*(&raw mut (*b).query as *mut u16) as i32) != 0
                            || ((*b).favorites as i32) != 0))
                        || (option(
                            expanded,
                            id(row),
                            flag(row, c"expanded".as_ptr().cast_mut()),
                        ) as i32)
                            != 0
                    {
                        (SendMessageW((*b).tree, (4352 + 2) as u32, 2u64, (*b).handle(i) as i64)
                            as i32);
                    }
                } else {
                    results += 1;
                }
            }
            i += 1;
        }
    }
    drop(expanded);
    if !(*b).catalog.is_null() {
        SendMessageW((*b).tree, 11u32, 1u64, 0i64);
        InvalidateRect((*b).tree, null_mut::<tagRECT>(), 1);
        (*b).filling = false;
        catalog_results(b);
        return;
    }
    let mut choice: *mut Json = find_id((*b).rows, &raw mut (*b).selected as *mut i8);
    if ((*(&raw mut (*b).query as *mut u16)) == 0 && first > 0 && first < count((*b).rows)) {
        (SendMessageW(
            (*b).tree,
            (4352 + 11) as u32,
            5u64,
            (*b).handle(first) as i64,
        ) as i32);
    }
    if (*b).index == P_WALK && choice.is_null() && (*(&raw mut (*b).query as *mut u16)) == 0 {
        {
            let mut k: i32 = 0;
            'cycle4: while k < count((*b).rows) {
                if num(at((*b).rows, k), c"type".as_ptr().cast_mut()) == (NODE_PATH as f64) {
                    choice = at((*b).rows, k);
                    break 'cycle4;
                }
                k += 1;
            }
        }
    }
    if !choice.is_null() {
        (SendMessageW(
            (*b).tree,
            (4352 + 11) as u32,
            9u64,
            handle_of(b, choice) as i64,
        ) as i32);
    }
    SendMessageW((*b).tree, 11u32, 1u64, 0i64);
    InvalidateRect((*b).tree, null_mut::<tagRECT>(), 1);
    let mut status: [u16; 260] = [0; 260];
    swprintf(
        &raw mut status as *mut u16,
        (((size_of::<[u16; 260]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d %ls%ls%ls"),
        results,
        if results == 1 {
            wide_ptr!("item")
        } else {
            wide_ptr!("items")
        },
        if ((*b).favorites as i32) != 0 {
            wide_ptr!("   Favorites")
        } else {
            wide_ptr!("")
        },
        if count((*b).rows) >= 4096 {
            wide_ptr!("   Refine search to see more")
        } else {
            wide_ptr!("")
        },
    );
    SetWindowTextW((*b).status, &raw mut status as *mut u16);
    (*b).filling = false;
    preview_selection(b);
    if !(*b).child_list.is_null() {
        size_browser(b);
        if (*(&raw mut (*b).query as *mut u16)) == 0 {
            palette_update(b);
        }
    }
}

unsafe fn dispatch_browser(cmd: i32) {
    if cmd > 0 {
        SendMessageW(app().main.get(), 273u32, cmd as u64, 0i64);
    }
}

unsafe fn activate_asset(r: *mut Json, place: bool) {
    let item: *mut Json = asset_of(r);
    if item.is_null() {
        return;
    }
    let source: i32 = num(r, c"source".as_ptr().cast_mut()) as i32;
    if source >= LIB_MATERIAL {
        paint_activate(item);
        return;
    }
    if !place && replaceable(source) != 0 {
        let n: i32 = replace_from_library(item, source);
        if n != 0 {
            snprintf(
                app().action.as_ptr().cast::<i8>(),
                size_of::<[i8; 128]>(),
                c"Replace from library".as_ptr().cast_mut(),
            );
            changed(true);
        }
        return;
    }
    if source == LIB_OBJECT {
        app().item.set(item);
        set_tool(PLACE);
    } else {
        let styles: *mut Json = asset_collection(LIB_STYLE);
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(styles) {
                if at(styles, i) == item {
                    dispatch_browser(STYLES + i);
                    if app().style.get() == item {
                        if app().tool_options.get().is_null() {
                            app().tool_options.set(node(OBJECT));
                        }
                        setnum(
                            app().tool_options.get(),
                            c"library".as_ptr().cast_mut(),
                            1.0f64,
                        );
                        update_ui();
                    }
                    break 'cycle1;
                }
                i += 1;
            }
        }
    }
}

unsafe fn activate(b: *mut Browser, r: *mut Json) {
    if r.is_null() || ((*b).filling as i32) != 0 {
        return;
    }
    let ref_: *mut i8 = text(r, c"ref".as_ptr().cast_mut());
    'cases1: {
        match num(r, c"type".as_ptr().cast_mut()) as i32 {
            NODE_FOLDER => {
                (SendMessageW((*b).tree, (4352 + 2) as u32, 3u64, handle_of(b, r) as i64) as i32);
            }
            NODE_COMMAND => {
                if (*b).index == P_PROPERTIES
                    && app().tool.get() == PLACE
                    && app().sel.get().is_null()
                    && (num(r, c"command".as_ptr().cast_mut()) as i32) == ROTATE_ITEM
                {
                    rotate_placement(false);
                    break 'cases1;
                }
                if (*text(r, c"section".as_ptr().cast_mut())) != 0 {
                    let mut section: [i8; 64] = [0; 64];
                    snprintf(
                        &raw mut section as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"%s".as_ptr().cast_mut(),
                        text(r, c"section".as_ptr().cast_mut()),
                    );
                    default_editor(&raw mut section as *mut i8);
                    break 'cases1;
                }
                dispatch_browser(
                    (if !(*b).child_list.is_null() {
                        toolbar_child_info(
                            text(r, c"childKey".as_ptr().cast_mut()),
                            null_mut::<u16>(),
                            false,
                            null_mut::<bool>(),
                        )
                    } else {
                        (num(r, c"command".as_ptr().cast_mut()) as i32)
                    }),
                );
            }
            NODE_FLOOR => {
                let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(levels) {
                        if is(at(levels, i), c"id".as_ptr().cast_mut(), ref_) {
                            show_view(PLAN_VIEW);
                            change_floor(i);
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
                break 'cases1;
            }
            NODE_ASSET => {
                activate_asset(r, false);
            }
            NODE_CAMERA => {
                let cam: *mut Json = find_id(get(plan(), c"cameras".as_ptr().cast_mut()), ref_);
                if !cam.is_null() && !open_camera(cam) {
                    notice(wide_ptr!("This camera's position is invalid."));
                }
                break 'cases1;
            }
            NODE_PATH => {
                let path: *mut Json = find_id(get(plan(), c"walkPaths".as_ptr().cast_mut()), ref_);
                if !path.is_null() {
                    select_one(path);
                    if (*b).index == P_WALK {
                        walk_play(path, false, 1.0f64);
                    } else {
                        panel_reveal(P_WALK, id(r));
                    }
                }
                break 'cases1;
            }
            NODE_LAYER => {
                let dim: bool = app().view.get() != PLAN_VIEW;
                let key: *mut i8 = id(r);
                let value: bool = !visible(plan(), key, dim);
                setbool(visibility(plan(), dim), key, value);
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"Change layer visibility".as_ptr().cast_mut(),
                );
                changed(true);
                break 'cases1;
            }
            NODE_STEP => {
                let pos: i32 = num(r, c"step".as_ptr().cast_mut()) as i32;
                if pos != app().doc.get().current {
                    cancel_drag();
                    if travel(app().doc.as_ptr(), pos - app().doc.get().current) {
                        select_one(null_mut::<Json>());
                        refresh();
                    }
                }
                break 'cases1;
            }
            NODE_SHEET => {
                show_layout_page(ref_);
            }
            NODE_SCHEDULE => {
                open_schedule_key(ref_);
            }
            NODE_LIST => {
                show_materials_list(ref_);
            }
            NODE_LAYER_SET => {
                let sets: *mut Json = get(plan(), c"layerSets".as_ptr().cast_mut());
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(sets) {
                        if (i < 1000
                            && (is(at(sets, i), c"id".as_ptr().cast_mut(), ref_) as i32) != 0)
                        {
                            show_view(PLAN_VIEW);
                            dispatch_browser(LAYER_SETS + i);
                            break 'cycle3;
                        }
                        i += 1;
                    }
                }
                break 'cases1;
            }
            NODE_COST => {
                cost_action(r);
            }
            NODE_FIELD => {
                property_focus(b, property_item(b, r));
            }
            NODE_INFO => {
                if (*b).index == P_ESTIMATE {
                    cost_action(r);
                } else if (*b).index == P_PROPERTIES {
                    if (*(&raw mut (*b).defaults_key as *mut i8)) != 0 {
                        let mut section: [i8; 64] = [0; 64];
                        snprintf(
                            &raw mut section as *mut i8,
                            size_of::<[i8; 64]>(),
                            c"%s".as_ptr().cast_mut(),
                            &raw mut (*b).defaults_key as *mut i8,
                        );
                        default_editor(&raw mut section as *mut i8);
                    } else {
                        dispatch_browser(if !app().sel.get().is_null() {
                            SPEC
                        } else {
                            (if (*b).placement != 0 {
                                (*b).placement
                            } else {
                                (if app().tool.get() == PLACE {
                                    LIBRARY_PANEL
                                } else {
                                    FLOOR_SPEC
                                })
                            })
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

const SHOW_EMPTY: i32 = 0;
const SHOW_MODEL: i32 = 1;
const SHOW_TEXTURE: i32 = 2;
const SHOW_VIEW: i32 = 3;
const SHOW_PAGE: i32 = 4;
const SHOW_ROUTE: i32 = 5;
unsafe fn preview_selection(b: *mut Browser) {
    if (*b).filling {
        return;
    }
    let mut row: *mut Json = current_row(b);
    if !(*b).catalog.is_null() {
        catalog_buttons(
            b,
            SendMessageW((*(*b).catalog).list, (4096 + 4) as u32, 0u64, 0i64) as i32,
        );
        if num(row, c"type".as_ptr().cast_mut()) != (NODE_ASSET as f64) {
            row = null_mut::<Json>();
        }
    }
    let t: i32 = if !row.is_null() {
        (num(row, c"type".as_ptr().cast_mut()) as i32)
    } else {
        (-1i32)
    };
    if !row.is_null() {
        snprintf(
            &raw mut (*b).selected as *mut i8,
            size_of::<[i8; 1024]>(),
            c"%s".as_ptr().cast_mut(),
            id(row),
        );
    }
    if (*b).index != P_PROPERTIES || !(*b).show_preview {
        free_preview(b);
    }
    let mut detail: [i8; 2048] = [0; 2048];
    let mut label: [u16; 2048] = [0; 2048];
    let hint: *mut i8 = text(row, c"hint".as_ptr().cast_mut());
    snprintf(
        &raw mut detail as *mut i8,
        size_of::<[i8; 2048]>(),
        c"%s%s%s".as_ptr().cast_mut(),
        text(row, c"label".as_ptr().cast_mut()),
        if (*hint as i32) != 0 {
            c"\r\n".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        hint,
    );
    if t == NODE_FLOOR && ((*b).show_details as i32) != 0 {
        let level: *mut i8 = text(row, c"ref".as_ptr().cast_mut());
        let here0: bool = strcmp(level, level_id()) == 0;
        let mut rooms: Faces = if (here0 as i32) != 0 {
            app().faces.get()
        } else {
            detect(plan(), level)
        };
        let used: usize = strlen(&raw mut detail as *mut i8);
        snprintf(
            (&raw mut detail as *mut i8).offset(used as isize),
            size_of::<[i8; 2048]>() - used,
            c"\r\nRooms  %d%s".as_ptr().cast_mut(),
            rooms.n,
            if (rooms.limited as i32) != 0 {
                c"+".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
        );
        if !here0 {
            free_faces(&raw mut rooms);
        }
    }
    EnableWindow(
        (*b).use_,
        ((row != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    SetWindowTextW(
        (*b).use_,
        if t == NODE_FOLDER {
            wide_ptr!("Expand")
        } else {
            (if t == NODE_ASSET {
                wide_ptr!("Place")
            } else {
                (if t == NODE_LAYER {
                    wide_ptr!("Toggle")
                } else {
                    (if t == NODE_STEP {
                        wide_ptr!("Go to Step")
                    } else {
                        (if t == NODE_FIELD {
                            wide_ptr!("Apply")
                        } else {
                            wide_ptr!("Open")
                        })
                    })
                })
            })
        },
    );
    if asset_panel((*b).index) {
        SetWindowTextW(
            (*b).favorite,
            if (member(fav_items(), id(row)) as i32) != 0 {
                wide_ptr!("★")
            } else {
                wide_ptr!("☆")
            },
        );
        EnableWindow((*b).favorite, (t == NODE_ASSET) as i32);
    }
    if t == NODE_ASSET {
        let item: *mut Json = asset_of(row);
        let source: i32 = num(row, c"source".as_ptr().cast_mut()) as i32;
        if source >= LIB_MATERIAL {
            SetWindowTextW((*b).use_, wide_ptr!("Paint"));
            snprintf(
                &raw mut detail as *mut i8,
                size_of::<[i8; 2048]>(),
                c"%s   %s\r\n%s".as_ptr().cast_mut(),
                asset_name(item, source),
                text(item, c"color".as_ptr().cast_mut()),
                text(row, c"path".as_ptr().cast_mut()),
            );
            if !item.is_null() && ((*b).show_preview as i32) != 0 {
                let p: *mut Json = if source == LIB_USER {
                    app().catalog.get()
                } else {
                    plan()
                };
                material_properties(&raw mut (*b).map, p, item);
                material_pixels(&raw mut (*b).map, p, 192, false);
                (*b).preview_mode = SHOW_TEXTURE;
            }
        } else {
            let n: i32 = replaceable(source);
            if n != 0 {
                SetWindowTextW((*b).use_, wide_ptr!("Replace"));
            }
            let d: *mut Json = if source == LIB_STYLE {
                get(item, c"defaults".as_ptr().cast_mut())
            } else {
                item
            };
            let mut w: [i8; 64] = [0; 64];
            let mut h: [i8; 64] = [0; 64];
            let mut depth: [i8; 64] = [0; 64];
            plan_length(
                &raw mut w as *mut i8,
                num(d, c"width".as_ptr().cast_mut()),
                plan(),
            );
            plan_length(
                &raw mut h as *mut i8,
                num(d, c"height".as_ptr().cast_mut()),
                plan(),
            );
            plan_length(
                &raw mut depth as *mut i8,
                num(d, c"depth".as_ptr().cast_mut()),
                plan(),
            );
            snprintf(
                &raw mut detail as *mut i8,
                size_of::<[i8; 2048]>(),
                c"%s\r\n%s%s%s x %s%s".as_ptr().cast_mut(),
                asset_name(item, source),
                &raw mut w as *mut i8,
                if source == LIB_OBJECT {
                    c" x ".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
                if source == LIB_OBJECT {
                    (&raw mut depth as *mut i8)
                } else {
                    c"".as_ptr().cast_mut()
                },
                &raw mut h as *mut i8,
                if n != 0 {
                    c"    Replace selection".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                },
            );
            if ((*b).show_preview as i32) != 0
                && (preview_asset(&raw mut (*b).model, item, source) as i32) != 0
            {
                (*b).preview_mode = SHOW_MODEL;
            }
        }
        if !(*b).catalog.is_null() {
            catalog_result_details(
                &raw mut detail as *mut i8,
                row,
                item,
                source,
                replaceable(source),
            );
        }
    } else if (*b).index == P_PROPERTIES
        && !app().sel.get().is_null()
        && ((*b).show_preview as i32) != 0
    {
        if !(*b).model.plan.is_null()
            || (preview_model(&raw mut (*b).model, copy(plan())) as i32) != 0
        {
            (*b).preview_mode = SHOW_MODEL;
        }
    } else if (*b).index == P_PROPERTIES
        && ((*b).show_preview as i32) != 0
        && ((app().tool.get() == PLACE && !app().item.get().is_null())
            || ((opening_tool() as i32) != 0 && !app().style.get().is_null()))
    {
        if !(*b).model.plan.is_null()
            || (asset_model(
                &raw mut (*b).model,
                if app().tool.get() == PLACE {
                    app().item.get()
                } else {
                    app().style.get()
                },
                if app().tool.get() == PLACE {
                    LIB_OBJECT
                } else {
                    LIB_STYLE
                },
                false,
                true,
            ) as i32)
                != 0
        {
            (*b).preview_mode = SHOW_MODEL;
        }
    } else if (*b).show_preview {
        if t == NODE_CAMERA {
            (*b).preview_mode = SHOW_VIEW;
        }
        if t == NODE_FLOOR || t == NODE_SHEET || t == NODE_LAYER_SET {
            (*b).preview_mode = SHOW_PAGE;
        }
        if t == NODE_PATH
            && (show_route(
                b,
                find_id(
                    get(plan(), c"walkPaths".as_ptr().cast_mut()),
                    text(row, c"ref".as_ptr().cast_mut()),
                ),
            ) as i32)
                != 0
        {
            (*b).preview_mode = SHOW_ROUTE;
        }
    }
    if (*b).walk.is_null() {
        wide(
            &raw mut label as *mut u16,
            ((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32),
            &raw mut detail as *mut i8,
        );
        SetWindowTextW((*b).info, &raw mut label as *mut u16);
    }
    if !(*b).value.is_null() {
        property_load(b, property_item(b, row));
    }
    if !(*b).slider.is_null() || !(*b).value.is_null() {
        size_browser(b);
    }
    if !(*b).preview.is_null() {
        InvalidateRect((*b).preview, null_mut::<tagRECT>(), 0);
    }
}

unsafe fn draw_page_thumb(dc: *mut c_void, r: tagRECT, row: *mut Json) -> bool {
    let type_: i32 = num(row, c"type".as_ptr().cast_mut()) as i32;
    let mut page: *mut Json = null_mut::<Json>();
    let mut layout: *mut Json = null_mut::<Json>();
    if type_ == NODE_SHEET {
        layout = get(plan(), c"layout".as_ptr().cast_mut());
        page = find_id(
            get(layout, c"sheets".as_ptr().cast_mut()),
            text(row, c"ref".as_ptr().cast_mut()),
        );
    } else {
        let setup: *mut Json = drawing_setup(plan());
        setstr(
            setup,
            if type_ == NODE_FLOOR {
                c"levelId".as_ptr().cast_mut()
            } else {
                c"layerSetId".as_ptr().cast_mut()
            },
            text(row, c"ref".as_ptr().cast_mut()),
        );
        layout = quick_page(plan(), setup, true);
        drop(setup);
        page = at(get(layout, c"sheets".as_ptr().cast_mut()), 0);
    }
    if !page.is_null() {
        let frame0: PaperFrame = sheet_frame(layout, page);
        let factor: f64 = fmin(
            ((r.right - r.left) as f64) / frame0.w,
            ((r.bottom - r.top) as f64) / frame0.h,
        );
        let w: i32 = round(frame0.w * factor) as i32;
        let h: i32 = round(frame0.h * factor) as i32;
        let x: i32 = ((r.left + r.right) - w) / 2;
        let y: i32 = ((r.top + r.bottom) - h) / 2;
        draw_layout_page(
            dc,
            layout,
            page,
            tagRECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
        );
    }
    if type_ != NODE_SHEET {
        drop(layout);
    }
    return (page != (null_mut::<c_void>() as *mut Json));
}

unsafe fn draw_browser_preview(b: *mut Browser, dc: *mut c_void, mut r: tagRECT) {
    let prev: i32 = SaveDC(dc);
    SetDCBrushColor(dc, ui_colors().field);
    FillRect(dc, &raw mut r, GetStockObject(18));
    let row: *mut Json = current_row(b);
    let mut painted: bool = false;
    if !(*b).filling && r.right - r.left > 5 && r.bottom - r.top > 5 {
        'cases1: {
            match (*b).preview_mode {
                SHOW_MODEL => {
                    painted = preview_paint(&raw mut (*b).model, dc, r);
                }
                SHOW_TEXTURE => {
                    let map: *mut MaterialMap = &raw mut (*b).map;
                    if !(*map).pixels.is_null() {
                        let mut info: tagBITMAPINFO = tagBITMAPINFO::default();
                        info.bmiHeader.biSize = (size_of::<tagBITMAPINFOHEADER>() as u32);
                        info.bmiHeader.biWidth = (*map).width;
                        info.bmiHeader.biHeight = -(*map).height;
                        info.bmiHeader.biPlanes = 1u16;
                        info.bmiHeader.biBitCount = 32u16;
                        SetStretchBltMode(dc, 4);
                        let w: i32 = r.right - r.left;
                        let h: i32 = r.bottom - r.top;
                        StretchDIBits(
                            dc,
                            r.left,
                            r.top,
                            w,
                            h,
                            0,
                            0,
                            (*map).width,
                            (*map).height,
                            (*map).pixels as *mut c_void,
                            &raw mut info,
                            0u32,
                            13369376u32,
                        );
                    } else {
                        SetDCBrushColor(
                            dc,
                            ((((((((*map).color >> 16) & 255u32) as u8) as i32)
                                | (((((((*map).color >> 8) & 255u32) as u8) as u16) as i32) << 8))
                                as u32)
                                | (((((*map).color & 255u32) as u8) as u32) << 16)),
                        );
                        FillRect(dc, &raw mut r, GetStockObject(18));
                    }
                    painted = true;
                    break 'cases1;
                }
                SHOW_VIEW => {
                    let cam: *mut Json = find_id(
                        get(plan(), c"cameras".as_ptr().cast_mut()),
                        text(row, c"ref".as_ptr().cast_mut()),
                    );
                    painted = !cam.is_null() && (draw_camera(dc, r, cam) as i32) != 0;
                    break 'cases1;
                }
                SHOW_PAGE => {
                    painted = draw_page_thumb(dc, r, row);
                }
                SHOW_ROUTE => {
                    painted = !(*b).frame.is_null() && (draw_camera(dc, r, (*b).frame) as i32) != 0;
                }
                _ => {}
            }
        }
    }
    if !painted {
        SetBkMode(dc, 1);
        SetTextColor(dc, ui_colors().muted);
        SelectObject(dc, app().font.get());
        DrawTextW(
            dc,
            if (*b).preview_mode != 0 {
                wide_ptr!("Preview unavailable")
            } else {
                wide_ptr!("Preview")
            },
            -1i32,
            &raw mut r,
            (((1 | 4) | 32) | 32768) as u32,
        );
    }
    RestoreDC(dc, prev);
}

unsafe extern "C" fn preview_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    let q: tagPOINT = tagPOINT {
        x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
        y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
    };
    if msg == 20u32 {
        return 1i64;
    }
    if msg == 515u32 {
        if (*b).preview_mode == SHOW_MODEL {
            preview_reset(&raw mut (*b).model);
            InvalidateRect(h, null_mut::<tagRECT>(), 0);
        } else {
            PostMessageW((*b).host, (32768 + 67) as u32, (*b).generation as u64, 0i64);
        }
        return 0i64;
    }
    if (*b).preview_mode == SHOW_MODEL {
        if msg == 513u32 {
            (*b).tracking = true;
            (*b).previous = q;
            SetCapture(h);
            return 0i64;
        }
        if msg == 512u32 && ((*b).tracking as i32) != 0 && GetCapture() == h {
            (*b).model.yaw -= ((q.x - (*b).previous.x) as f64) * 0.014f64;
            (*b).model.pitch = clamp(
                (*b).model.pitch + ((q.y - (*b).previous.y) as f64) * 0.014f64,
                -1.5f64,
                1.5f64,
            );
            (*b).previous = q;
            InvalidateRect(h, null_mut::<tagRECT>(), 0);
            return 0i64;
        }
        if msg == 522u32 {
            (*b).model.scale = clamp(
                (*b).model.scale
                    * pow(
                        1.15f64,
                        ((((((wp >> 16) & 65535u64) as u16) as i16) as i32) as f64) / 120.0f64,
                    ),
                0.1f64,
                20.0f64,
            );
            InvalidateRect(h, null_mut::<tagRECT>(), 0);
            return 0i64;
        }
    }
    if msg == 514u32 || msg == 533u32 || msg == 31u32 {
        (*b).tracking = false;
        if GetCapture() == h {
            ReleaseCapture();
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

const PB_RENAME: i32 = 33;
const PB_DELETE: i32 = 34;
const PB_FIND: i32 = 35;
const PB_CLOSE: i32 = 36;
unsafe fn project_can_delete(r: *mut Json) -> bool {
    let key: *mut i8 = text(r, c"ref".as_ptr().cast_mut());
    'cases1: {
        match num(r, c"type".as_ptr().cast_mut()) as i32 {
            NODE_CAMERA => {
                let cam: *mut Json = find_id(get(plan(), c"cameras".as_ptr().cast_mut()), key);
                return !cam.is_null() && !item_locked(cam);
            }
            NODE_LAYER_SET => {
                return count(get(plan(), c"layerSets".as_ptr().cast_mut())) > 1;
            }
            NODE_FLOOR => {
                return can_delete_level(
                    plan(),
                    find_id(get(plan(), c"levels".as_ptr().cast_mut()), key),
                );
            }
            NODE_SHEET => {
                return (find_id(property(plan(), c"layout.sheets".as_ptr().cast_mut()), key)
                    != (null_mut::<c_void>() as *mut Json));
            }
            _ => {
                return false;
            }
        }
    }
}

unsafe fn project_options(m: *mut c_void, r: *mut Json) {
    let type_: i32 = num(r, c"type".as_ptr().cast_mut()) as i32;
    let ws: i32 = num(r, c"command".as_ptr().cast_mut()) as i32;
    let camera: bool = type_ == NODE_CAMERA;
    let saved: bool = type_ == NODE_LAYER_SET;
    let floor0: bool = type_ == NODE_FLOOR;
    let close: bool = type_ == NODE_SHEET
        || type_ == NODE_LIST
        || (type_ == NODE_COMMAND && (ws == SHEETS || ws == ESTIMATE));
    let editable: bool = !camera
        || !item_locked(find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            text(r, c"ref".as_ptr().cast_mut()),
        ));
    if camera {
        AppendMenuW(
            m,
            (0 | (if (editable as i32) != 0 { 0 } else { 1 })) as u32,
            5u64,
            wide_ptr!("Edit View..."),
        );
    }
    if (close as i32) != 0 || (camera as i32) != 0 {
        let open: bool = ((if (camera as i32) != 0 {
            ((saved_camera_slot(text(r, c"ref".as_ptr().cast_mut())) > 0) as i32)
        } else {
            ((workspace_find(if type_ == NODE_LIST || ws == ESTIMATE {
                ESTIMATE
            } else {
                SHEETS
            }) != null_mut::<c_void>()) as i32)
        }) != 0);
        AppendMenuW(
            m,
            (0 | (if (open as i32) != 0 { 0 } else { 1 })) as u32,
            PB_CLOSE as u64,
            wide_ptr!("Close View"),
        );
    }
    if (camera as i32) != 0 || (saved as i32) != 0 || (floor0 as i32) != 0 || type_ == NODE_SHEET {
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
        if (camera as i32) != 0 || (saved as i32) != 0 {
            AppendMenuW(
                m,
                (0 | (if (editable as i32) != 0 { 0 } else { 1 })) as u32,
                PB_RENAME as u64,
                wide_ptr!("Rename..."),
            );
        }
        if floor0 {
            AppendMenuW(m, 0u32, 5u64, wide_ptr!("Floor Defaults..."));
        }
        AppendMenuW(
            m,
            (0 | (if (project_can_delete(r) as i32) != 0 {
                0
            } else {
                1
            })) as u32,
            PB_DELETE as u64,
            if (floor0 as i32) != 0 {
                wide_ptr!("Delete Floor")
            } else {
                wide_ptr!("Delete")
            },
        );
        if camera {
            AppendMenuW(
                m,
                (0 | (if (editable as i32) != 0 { 0 } else { 1 })) as u32,
                PB_FIND as u64,
                wide_ptr!("Find in Plan"),
            );
        }
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    }
}

unsafe fn project_action(b: *mut Browser, r: *mut Json, cmd: i32) {
    if r.is_null() || (cmd == PB_DELETE && !project_can_delete(r)) {
        return;
    }
    let type_: i32 = num(r, c"type".as_ptr().cast_mut()) as i32;
    let mut key: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        text(r, c"ref".as_ptr().cast_mut()),
    );
    if cmd == PB_CLOSE {
        if type_ == NODE_CAMERA {
            close_saved_camera(&raw mut key as *mut i8);
        } else {
            workspace_close(workspace_find(
                if type_ == NODE_LIST || num(r, c"command".as_ptr().cast_mut()) == (ESTIMATE as f64)
                {
                    ESTIMATE
                } else {
                    SHEETS
                },
            ));
        }
    } else if type_ == NODE_LAYER_SET && (cmd == PB_RENAME || cmd == PB_DELETE) {
        edit_saved_plan_view(&raw mut key as *mut i8, cmd == PB_DELETE);
    } else if type_ == NODE_FLOOR && cmd == PB_DELETE {
        activate(b, r);
        if strcmp(level_id(), &raw mut key as *mut i8) == 0 {
            dispatch_browser(REMOVE_LEVEL);
        }
    } else if type_ == NODE_SHEET && cmd == PB_DELETE {
        if show_layout_page(&raw mut key as *mut i8) {
            dispatch_browser(LY_DELETE);
        }
    } else if type_ == NODE_CAMERA {
        let mut cam: *mut Json = find_id(
            get(plan(), c"cameras".as_ptr().cast_mut()),
            &raw mut key as *mut i8,
        );
        if cam.is_null() || (item_locked(cam) as i32) != 0 {
            return;
        }
        if cmd == PB_FIND {
            show_view(PLAN_VIEW);
            set_tool(SELECT_TOOL);
            let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
            cam = find_id(
                get(plan(), c"cameras".as_ptr().cast_mut()),
                &raw mut key as *mut i8,
            );
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(levels) {
                    if (is(cam, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32) != 0
                        && app().level.get() != i
                    {
                        change_floor(i);
                        break 'cycle1;
                    }
                    i += 1;
                }
            }
            select_one(find_id(
                get(plan(), c"cameras".as_ptr().cast_mut()),
                &raw mut key as *mut i8,
            ));
            update_ui();
            redraw();
        } else if cmd == PB_RENAME {
            let draft: *mut Json = node(OBJECT);
            setstr(
                draft,
                c"name".as_ptr().cast_mut(),
                text(cam, c"name".as_ptr().cast_mut()),
            );
            let mut f: [Setting; 1] = [Setting {
                page: wide_ptr!("View"),
                path: c"name".as_ptr().cast_mut(),
                label: wide_ptr!("View name"),
                type_: LABEL,
                ..Default::default()
            }];
            let mut ui: Inspector = Inspector {
                title: wide_ptr!("Rename View"),
                target: draft,
                fields: &raw mut f as *mut Setting,
                count: ((size_of::<[Setting; 1]>() / size_of::<Setting>()) as i32),
                ..Default::default()
            };
            if (inspect_settings(&raw mut ui) as i32) != 0
                && (*text(draft, c"name".as_ptr().cast_mut()) as i32) != 0
                && !is(
                    cam,
                    c"name".as_ptr().cast_mut(),
                    text(draft, c"name".as_ptr().cast_mut()),
                )
            {
                setstr(
                    cam,
                    c"name".as_ptr().cast_mut(),
                    text(draft, c"name".as_ptr().cast_mut()),
                );
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"Rename saved camera".as_ptr().cast_mut(),
                );
                changed(true);
            }
            drop(draft);
        } else if cmd == PB_DELETE {
            let mut name: [u16; 320] = [0; 320];
            let mut question: [u16; 512] = [0; 512];
            wide(
                &raw mut name as *mut u16,
                ((size_of::<[u16; 320]>() / size_of::<u16>()) as i32),
                text(cam, c"name".as_ptr().cast_mut()),
            );
            swprintf(
                &raw mut question as *mut u16,
                (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                wide_ptr!("Delete the saved view \"%ls\"?"),
                &raw mut name as *mut u16,
            );
            if native_prompt(
                app().main.get(),
                &raw mut question as *mut u16,
                wide_ptr!("Delete View"),
                ((4 | 32) | 256) as u32,
            ) != 6
            {
                return;
            }
            if selected(cam) {
                toggle_selection(cam);
            }
            erase(plan(), cam);
            snprintf(
                app().action.as_ptr().cast::<i8>(),
                size_of::<[i8; 128]>(),
                c"Delete saved camera".as_ptr().cast_mut(),
            );
            changed(true);
            if find_id(
                get(plan(), c"cameras".as_ptr().cast_mut()),
                &raw mut key as *mut i8,
            )
            .is_null()
            {
                close_saved_camera(&raw mut key as *mut i8);
            }
        }
    }
}

const OBJECT_CREDITS: i32 = 37;
unsafe fn object_credits(item: *mut Json) {
    let pack: *mut i8 = text(item, c"collection".as_ptr().cast_mut());
    let url: *mut i8 = text(item, c"origin".as_ptr().cast_mut());
    let source: *mut Json = get(
        get(scene_library().data, c"collections".as_ptr().cast_mut()),
        pack,
    );
    if source.is_null() {
        return;
    }
    let mut info: [i8; 2048] = [0; 2048];
    let mut message: [u16; 2048] = [0; 2048];
    format_utf8!(((&raw mut info) as *mut i8), size_of::<[i8; 2048]>(), c"%s\n%s by %s%s%s\n\nSweet Home 3D / %s 1.9.3\n%s\n%s\n\n%s\n%s\n\nOpen Architect contributors adapted the geometry, finishes and plan symbol. The model keeps its original license.".as_ptr().cast_mut(), text(item, c"name".as_ptr().cast_mut()), text(item, c"original".as_ptr().cast_mut()), text(item, c"creator".as_ptr().cast_mut()), (if (((*url) as i32) != 0) { c"\n".as_ptr().cast_mut() } else { c"".as_ptr().cast_mut() }), url, pack, text(source, c"credit".as_ptr().cast_mut()), text(source, c"url".as_ptr().cast_mut()), text(source, c"license".as_ptr().cast_mut()), text(source, c"terms".as_ptr().cast_mut()));
    wide(
        &raw mut message as *mut u16,
        ((size_of::<[u16; 2048]>() / size_of::<u16>()) as i32),
        &raw mut info as *mut i8,
    );
    native_prompt(
        app().main.get(),
        &raw mut message as *mut u16,
        wide_ptr!("Object Credits"),
        (0 | 64) as u32,
    );
}

unsafe fn menu(b: *mut Browser, pt: tagPOINT, context: bool) {
    let r: *mut Json = current_row(b);
    let t: i32 = if !r.is_null() {
        (num(r, c"type".as_ptr().cast_mut()) as i32)
    } else {
        (-1i32)
    };
    let generation: u32 = (*b).generation;
    let m: *mut c_void = CreatePopupMenu();
    if (context as i32) != 0 && !r.is_null() {
        let project: bool = (doc_panel((*b).index) as i32) != 0 || t == NODE_LAYER_SET;
        AppendMenuW(
            m,
            0u32,
            1u64,
            if t == NODE_ASSET {
                (if num(r, c"source".as_ptr().cast_mut()) >= (LIB_MATERIAL as f64) {
                    wide_ptr!("Paint With This Material")
                } else {
                    (if replaceable(num(r, c"source".as_ptr().cast_mut()) as i32) != 0 {
                        wide_ptr!("Replace Selected With This")
                    } else {
                        wide_ptr!("Place in Plan")
                    })
                })
            } else {
                (if t == NODE_LAYER {
                    wide_ptr!("Toggle Visibility")
                } else {
                    (if t == NODE_FOLDER {
                        wide_ptr!("Expand or Collapse")
                    } else {
                        (if t == NODE_SHEET {
                            wide_ptr!("Show Page")
                        } else {
                            (if (project as i32) != 0 && t != NODE_PATH {
                                wide_ptr!("Open View")
                            } else {
                                wide_ptr!("Open")
                            })
                        })
                    })
                })
            },
        );
        if project {
            project_options(m, r);
        }
        if t == NODE_ASSET {
            if replaceable(num(r, c"source".as_ptr().cast_mut()) as i32) != 0 {
                AppendMenuW(m, 0u32, 2u64, wide_ptr!("Place a New Object"));
            }
            AppendMenuW(
                m,
                0u32,
                3u64,
                if (member(fav_items(), id(r)) as i32) != 0 {
                    wide_ptr!("Remove from Favorites")
                } else {
                    wide_ptr!("Add to Favorites")
                },
            );
            AppendMenuW(m, 0u32, 4u64, wide_ptr!("Show in Folder"));
            if num(r, c"source".as_ptr().cast_mut()) == (LIB_OBJECT as f64)
                && !get(asset_of(r), c"collection".as_ptr().cast_mut()).is_null()
            {
                AppendMenuW(
                    m,
                    0u32,
                    OBJECT_CREDITS as u64,
                    wide_ptr!("Object Credits..."),
                );
            }
            if num(r, c"source".as_ptr().cast_mut()) >= (LIB_MATERIAL as f64)
                && !find_id(
                    asset_collection(LIB_USER),
                    text(r, c"ref".as_ptr().cast_mut()),
                )
                .is_null()
            {
                AppendMenuW(m, 0u32, 31u64, wide_ptr!("Open Object..."));
                AppendMenuW(m, 0u32, 32u64, wide_ptr!("Delete from User Catalog..."));
            }
        }
        if t == NODE_FOLDER && (asset_panel((*b).index) as i32) != 0 {
            AppendMenuW(m, 0u32, 4u64, wide_ptr!("Search This Folder"));
        }
        if t == NODE_PATH || t == NODE_LAYER {
            AppendMenuW(m, 0u32, 5u64, wide_ptr!("Properties..."));
        }
        if t == NODE_LAYER {
            let key: *mut i8 = id(r);
            let locked: bool = layer_locked(key);
            AppendMenuW(
                m,
                (0 | (if (visible(plan(), key, false) as i32) != 0 {
                    8
                } else {
                    0
                })) as u32,
                18u64,
                wide_ptr!("Display in Plan"),
            );
            AppendMenuW(
                m,
                (0 | (if (visible(plan(), key, true) as i32) != 0 {
                    8
                } else {
                    0
                })) as u32,
                19u64,
                wide_ptr!("Display in 3D"),
            );
            AppendMenuW(
                m,
                (0 | (if (locked as i32) != 0 { 8 } else { 0 })) as u32,
                20u64,
                wide_ptr!("Lock Layer"),
            );
            AppendMenuW(
                m,
                (0 | (if (locked as i32) != 0 { 1 } else { 0 })) as u32,
                21u64,
                wide_ptr!("Find Objects on This Layer"),
            );
            if !app().sel.get().is_null() {
                AppendMenuW(m, 0u32, 6u64, wide_ptr!("Move Selection to This Layer"));
            }
        }
        AppendMenuW(m, 0u32, 7u64, wide_ptr!("Copy Item Name"));
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    }
    if asset_panel((*b).index) {
        AppendMenuW(
            m,
            (0 | (if ((*b).favorites as i32) != 0 { 8 } else { 0 })) as u32,
            10u64,
            wide_ptr!("Favorites Only"),
        );
        AppendMenuW(
            m,
            (0 | (if ((*b).deep as i32) != 0 { 8 } else { 0 })) as u32,
            11u64,
            wide_ptr!("Include Subfolders"),
        );
        AppendMenuW(m, 0u32, 12u64, wide_ptr!("Show All Folders"));
        if !(*b).catalog.is_null() {
            let c: *mut CatalogPane = (*b).catalog;
            AppendMenuW(
                m,
                (0 | (if ((*c).folders as i32) != 0 { 8 } else { 0 })) as u32,
                26u64,
                wide_ptr!("Show Folders"),
            );
            AppendMenuW(
                m,
                (0 | (if ((*c).results as i32) != 0 { 8 } else { 0 })) as u32,
                27u64,
                wide_ptr!("Show Filter Results"),
            );
            AppendMenuW(
                m,
                (0 | (if ((*c).tiles as i32) != 0 { 0 } else { 8 })) as u32,
                28u64,
                wide_ptr!("List Mode"),
            );
            AppendMenuW(
                m,
                (0 | (if ((*c).tiles as i32) != 0 { 8 } else { 0 })) as u32,
                29u64,
                wide_ptr!("Tile Mode"),
            );
            AppendMenuW(m, 0u32, 30u64, wide_ptr!("Plant Chooser..."));
        }
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    }
    if (*b).index == P_PALETTE {
        AppendMenuW(m, 0u32, FIT_TOOLS as u64, wide_ptr!("Fit Palette"));
        AppendMenuW(
            m,
            (0 | (if (palette_grid() as i32) != 0 { 8 } else { 0 })) as u32,
            GRID_TOOLS as u64,
            wide_ptr!("Grid View"),
        );
        AppendMenuW(
            m,
            (0 | (if (palette_grid() as i32) != 0 { 0 } else { 8 })) as u32,
            LIST_TOOLS as u64,
            wide_ptr!("List View"),
        );
        AppendMenuW(
            m,
            (0 | (if (option(
                get(app().prefs.get(), c"toolPalette".as_ptr().cast_mut()),
                c"keepWidth".as_ptr().cast_mut(),
                true,
            ) as i32)
                != 0
            {
                8
            } else {
                0
            })) as u32,
            KEEP_TOOLS as u64,
            wide_ptr!("Maintain Width"),
        );
        AppendMenuW(
            m,
            (0 | (if !palette_current().is_null() { 0 } else { 1 })) as u32,
            DEFAULT_TOOLS as u64,
            wide_ptr!("Default Settings..."),
        );
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
        let families: *mut Json = family_list();
        let families_menu: *mut c_void = CreatePopupMenu();
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(families) {
                {
                    let f: *mut Json = at(families, i);
                    if is(
                        f,
                        c"family".as_ptr().cast_mut(),
                        c"family.layoutPage".as_ptr().cast_mut(),
                    ) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut label: [u16; 256] = [0; 256];
                    wide(
                        &raw mut label as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        text(f, c"label".as_ptr().cast_mut()),
                    );
                    AppendMenuW(
                        families_menu,
                        (0 | (if palette_current() == f { 8 } else { 0 })) as u32,
                        (100 + i) as u64,
                        &raw mut label as *mut u16,
                    );
                }
                i += 1;
            }
        }
        AppendMenuW(
            m,
            (16 | (if !workspace_active().is_null() { 1 } else { 0 })) as u32,
            families_menu as u64,
            wide_ptr!("Tool Family"),
        );
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    }
    if (*b).index == P_LAYERS {
        AppendMenuW(
            m,
            (0 | (if (flag(app().prefs.get(), c"layersUsedOnly".as_ptr().cast_mut()) as i32) != 0 {
                8
            } else {
                0
            })) as u32,
            22u64,
            wide_ptr!("Only Layers in Use"),
        );
        AppendMenuW(
            m,
            (0 | (if (flag(app().prefs.get(), c"layersSelectedOnly".as_ptr().cast_mut()) as i32)
                != 0
            {
                8
            } else {
                0
            })) as u32,
            23u64,
            wide_ptr!("Follow Selection"),
        );
        AppendMenuW(m, 0u32, 24u64, wide_ptr!("Manage Layer Sets..."));
        if !(*b).layer_grid.is_null() {
            AppendMenuW(m, 0u32, 25u64, wide_ptr!("Show Layer Table"));
        }
        AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    }
    if has_preview((*b).index) {
        AppendMenuW(
            m,
            (0 | (if ((*b).show_preview as i32) != 0 {
                8
            } else {
                0
            })) as u32,
            13u64,
            wide_ptr!("Show Preview"),
        );
    }
    AppendMenuW(
        m,
        (0 | (if ((*b).show_details as i32) != 0 {
            8
        } else {
            0
        })) as u32,
        14u64,
        wide_ptr!("Show Details"),
    );
    if (*b).child_list.is_null() || (*(&raw mut (*b).query as *mut u16) as i32) != 0 {
        AppendMenuW(m, 0u32, 15u64, wide_ptr!("Expand All"));
        AppendMenuW(m, 0u32, 16u64, wide_ptr!("Collapse All"));
    }
    AppendMenuW(m, 0u32, 17u64, wide_ptr!("Refresh"));
    let cmd: i32 = native_popup(m, (256 | 2) as u32, pt.x, pt.y, app().main.get());
    DestroyMenu(m);
    if cmd == 0 || (*b).host.is_null() || generation != (*b).generation {
        return;
    }
    if cmd >= PB_RENAME && cmd <= PB_CLOSE {
        project_action(b, r, cmd);
        return;
    }
    if cmd >= 100 {
        let f: *mut Json = at(family_list(), cmd - 100);
        if !f.is_null() && workspace_active().is_null() {
            palette_family(f);
        }
        SetTimer(app().main.get(), 8u64, 300u32, None);
        SetWindowTextW((*b).search, wide_ptr!(""));
        KillTimer((*b).host, 1u64);
        populate(b);
        return;
    }
    'cases2: {
        match cmd {
            OBJECT_CREDITS => {
                object_credits(asset_of(r));
                return;
            }
            FIT_TOOLS => {
                palette_fit();
                return;
            }
            DEFAULT_TOOLS => {
                if !palette_current().is_null() {
                    toolbar_defaults(palette_current(), null_mut::<i8>());
                }
                return;
            }
            LIST_TOOLS | GRID_TOOLS | KEEP_TOOLS => {
                let prefs: *mut Json = ensure(
                    app().prefs.get(),
                    c"toolPalette".as_ptr().cast_mut(),
                    OBJECT,
                );
                if cmd == KEEP_TOOLS {
                    setbool(
                        prefs,
                        c"keepWidth".as_ptr().cast_mut(),
                        !option(prefs, c"keepWidth".as_ptr().cast_mut(), true),
                    );
                } else {
                    setstr(
                        prefs,
                        c"view".as_ptr().cast_mut(),
                        if cmd == LIST_TOOLS {
                            c"list".as_ptr().cast_mut()
                        } else {
                            c"grid".as_ptr().cast_mut()
                        },
                    );
                }
                if !option(prefs, c"keepWidth".as_ptr().cast_mut(), true) {
                    palette_fit();
                }
                SetTimer(app().main.get(), 8u64, 300u32, None);
                populate(b);
                return;
            }
            31 | 32 => {
                let mut key: [i8; 1024] = [0; 1024];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(r, c"ref".as_ptr().cast_mut()),
                );
                catalog_item_action(&raw mut key as *mut i8, cmd == 32);
                return;
            }
            1 => {
                activate(b, r);
                return;
            }
            2 => {
                activate_asset(r, true);
                return;
            }
            3 => {
                favorite(b, r);
                return;
            }
            4 => {
                browser_reveal(
                    (*b).index,
                    if t == NODE_ASSET {
                        text(r, c"path".as_ptr().cast_mut())
                    } else {
                        id(r)
                    },
                );
                return;
            }
            5 => {
                if t == NODE_CAMERA {
                    camera_specification(find_id(
                        get(plan(), c"cameras".as_ptr().cast_mut()),
                        text(r, c"ref".as_ptr().cast_mut()),
                    ));
                }
                if t == NODE_PATH {
                    walk_specification(find_id(
                        get(plan(), c"walkPaths".as_ptr().cast_mut()),
                        text(r, c"ref".as_ptr().cast_mut()),
                    ));
                }
                if t == NODE_FLOOR {
                    activate(b, r);
                    dispatch_browser(FLOOR_SPEC);
                }
                if t == NODE_LAYER {
                    layer_properties(id(r));
                }
                return;
            }
            6 => {
                if !app().sel.get().is_null() {
                    {
                        let mut i: i32 = 0;
                        while i < selection_count() {
                            assign_layer(selected_at(i), id(r));
                            i += 1;
                        }
                    }
                    snprintf(
                        app().action.as_ptr().cast::<i8>(),
                        size_of::<[i8; 128]>(),
                        c"Assign layer".as_ptr().cast_mut(),
                    );
                    changed(true);
                }
                return;
            }
            7 => {
                copy_text(
                    (*b).host,
                    if t == NODE_ASSET {
                        asset_name(asset_of(r), num(r, c"source".as_ptr().cast_mut()) as i32)
                    } else {
                        text(r, c"label".as_ptr().cast_mut())
                    },
                );
                return;
            }
            18 | 19 => {
                let dim: bool = cmd == 19;
                setbool(visibility(plan(), dim), id(r), !visible(plan(), id(r), dim));
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"Change layer visibility".as_ptr().cast_mut(),
                );
                changed(true);
                return;
            }
            20 => {
                set_layer_locked(id(r), !layer_locked(id(r)));
                snprintf(
                    app().action.as_ptr().cast::<i8>(),
                    size_of::<[i8; 128]>(),
                    c"Change layer lock".as_ptr().cast_mut(),
                );
                changed(true);
                return;
            }
            21 => {
                let n: i32 = find_layer_objects(id(r));
                if n <= 0 {
                    notice(if n != 0 {
                        wide_ptr!("More than 4,096 objects are on that layer.")
                    } else {
                        wide_ptr!("No objects are on that layer.")
                    });
                }
                return;
            }
            22 | 23 => {
                let name: *mut i8 = if cmd == 22 {
                    c"layersUsedOnly".as_ptr().cast_mut()
                } else {
                    c"layersSelectedOnly".as_ptr().cast_mut()
                };
                setbool(app().prefs.get(), name, !flag(app().prefs.get(), name));
                SetTimer(app().main.get(), 8u64, 300u32, None);
                break 'cases2;
            }
            25 => {
                SendMessageW((*b).host, (32768 + 55) as u32, 0u64, 0i64);
                return;
            }
            24 => {
                dispatch_browser(LAYER_PRESETS);
                return;
            }
            10 => {
                (*b).favorites = !(*b).favorites;
                if !(*b).catalog.is_null() {
                    catalog_navigate(b);
                    return;
                }
            }
            26 => {
                (*(*b).catalog).folders = !(*(*b).catalog).folders;
            }
            27 => {
                (*(*b).catalog).results = !(*(*b).catalog).results;
            }
            28 | 29 => {
                catalog_mode(b, cmd == 29);
                return;
            }
            30 => {
                dispatch_browser(PLANT_CHOOSE);
                return;
            }
            11 => {
                (*b).deep = !(*b).deep;
            }
            12 => {
                browser_reveal((*b).index, c"".as_ptr().cast_mut());
                return;
            }
            13 => {
                (*b).show_preview = !(*b).show_preview;
            }
            14 => {
                (*b).show_details = !(*b).show_details;
            }
            15 | 16 => {
                (*b).filling = true;
                {
                    let mut i: i32 = 0;
                    while i < count((*b).rows) {
                        if num(at((*b).rows, i), c"type".as_ptr().cast_mut())
                            == (NODE_FOLDER as f64)
                        {
                            (SendMessageW(
                                (*b).tree,
                                (4352 + 2) as u32,
                                (if cmd == 15 { 2 } else { 1 }) as u64,
                                (*b).handle(i) as i64,
                            ) as i32);
                        }
                        i += 1;
                    }
                }
                (*b).filling = false;
                if !(*b).catalog.is_null() {
                    catalog_save_expansion(b);
                }
                return;
            }
            _ => {}
        }
    }
    if !(*b).catalog.is_null() && cmd != 17 {
        if !(*(*b).catalog).folders && !(*(*b).catalog).results && !(*b).show_preview {
            (*(*b).catalog).results = true;
        }
        catalog_save_view(b);
        catalog_results(b);
        return;
    }
    if cmd == 11 || cmd == 13 || cmd == 14 {
        let prefs: *mut Json = ensure(
            ensure(
                app().prefs.get(),
                c"panelDisplay".as_ptr().cast_mut(),
                OBJECT,
            ),
            panel_id((*b).index),
            OBJECT,
        );
        setbool(prefs, c"details".as_ptr().cast_mut(), (*b).show_details);
        setbool(prefs, c"preview".as_ptr().cast_mut(), (*b).show_preview);
        setbool(prefs, c"subfolders".as_ptr().cast_mut(), (*b).deep);
        SetTimer(app().main.get(), 8u64, 300u32, None);
    }
    size_browser(b);
    populate(b);
}

unsafe fn place_pixels(h: *mut c_void, x: i32, y: i32, w: i32, cy: i32, show: bool) {
    if h.is_null() {
        return;
    }
    if show {
        MoveWindow(
            h,
            x,
            y,
            fmax(1.0f64, w as f64) as i32,
            fmax(1.0f64, cy as f64) as i32,
            1,
        );
    }
    ShowWindow(h, if (show as i32) != 0 { 8 } else { 0 });
}

unsafe fn place_control(h: *mut c_void, x: i32, y: i32, w: i32, cy: i32, show: bool) {
    if h.is_null() {
        return;
    }
    let left: i32 = ui_px(x);
    let top: i32 = ui_px(y);
    place_pixels(h, left, top, ui_px(x + w) - left, ui_px(y + cy) - top, show);
}

unsafe fn init_strip(b: *mut Browser) {
    let f: *mut FinishStrip = {
        let value = (resize(null_mut::<c_void>(), size_of::<FinishStrip>()) as *mut FinishStrip);
        (*b).strip = value;
        value
    };
    (*f) = zeroed::<FinishStrip>();
    (*f).active = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((12 | 512) | 128) | 16384) as u32,
        B_ACTIVE,
    );
    (*f).paint = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Paint"),
        (0 | 65536) as u32,
        B_PAINT,
    );
    (*f).pick = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Pick"),
        (0 | 65536) as u32,
        B_PICK,
    );
    (*f).edit = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Copy..."),
        (0 | 65536) as u32,
        B_COPY,
    );
    (*f).restore = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Default"),
        (0 | 65536) as u32,
        B_DEFAULT,
    );
    (*f).scope = part(
        b,
        wide_ptr!("COMBOBOX"),
        wide_ptr!(""),
        ((3 | 2097152) | 65536) as u32,
        B_SCOPE,
    );
    let mut scopes: [*mut u16; 5] = [
        wide_ptr!("Component"),
        wide_ptr!("Object"),
        wide_ptr!("Room"),
        wide_ptr!("Floor"),
        wide_ptr!("Plan"),
    ];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32)) {
            SendMessageW((*f).scope, 323u32, 0u64, scopes[k as usize] as i64);
            k += 1;
        }
    }
    (*f).only = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("In plan"),
        (3 | 65536) as u32,
        B_ONLY,
    );
    (*f).match_ = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Match only"),
        (3 | 65536) as u32,
        B_MATCH,
    );
    (*f).blend = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Blend"),
        (3 | 65536) as u32,
        B_BLEND,
    );
    {
        let mut i: i32 = 0;
        while i < RECENT_SWATCHES {
            (*f).recent[i as usize] = part(
                b,
                wide_ptr!("BUTTON"),
                wide_ptr!(""),
                (11 | 65536) as u32,
                B_RECENT + i,
            );
            i += 1;
        }
    }
    (*f).make = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("New..."),
        (0 | 65536) as u32,
        B_NEW,
    );
    (*f).load = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Import..."),
        (0 | 65536) as u32,
        B_IMPORT,
    );
    (*f).plan0 = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Plan..."),
        (0 | 65536) as u32,
        B_PLAN,
    );
    update_strip(b, true);
}

unsafe fn size_strip(f: *mut FinishStrip, w: i32, top: *mut i32, bottom: *mut i32) {
    let h: i32 = (*bottom) - (*top);
    let room: bool = h >= 235 && w >= 160;
    let active: bool = (room as i32) != 0 && h >= 270;
    let wide0: bool = w >= 240;
    let mut y: i32 = *top;
    let j: i32 = (w - 6) / 3;
    place_control((*f).active, 4, y, w - 71, 23, active);
    place_control((*f).restore, w - 64, y, 68, 23, active);
    if active {
        y += 26;
    }
    place_control((*f).paint, 4, y, j, 25, room);
    place_control((*f).pick, 7 + j, y, j, 25, room);
    place_control((*f).edit, 10 + j * 2, y, w - 2 * j - 6, 25, room);
    if room {
        y += 28;
    }
    place_control((*f).scope, 4, y, w - 72, 174, room);
    place_control((*f).only, w - 64, y, 68, 24, room);
    if room {
        y += 27;
    }
    place_control((*f).match_, 4, y, w - 72, 23, room);
    place_control((*f).blend, w - 64, y, 68, 23, room);
    if room {
        y += 26;
    }
    let n: i32 = if (active as i32) != 0 && h >= 325 {
        (fmin((*f).count as f64, (w / 30) as f64) as i32)
    } else {
        0
    };
    {
        let mut i: i32 = 0;
        while i < RECENT_SWATCHES {
            place_control((*f).recent[i as usize], 4 + 30 * i, y, 29, 29, i < n);
            i += 1;
        }
    }
    if n != 0 {
        y += 32;
    }
    (*top) = y;
    let foot: bool = h >= 185 && w >= 160;
    if foot {
        *bottom -= 28;
    }
    place_control((*f).make, 4, *bottom, j, 25, foot);
    place_control((*f).load, 7 + j, *bottom, j, 25, foot);
    place_control((*f).plan0, 10 + j * 2, *bottom, w - 2 * j - 6, 25, foot);
    if room {
        SetWindowTextW(
            (*f).pick,
            if app().variant.get() == PAINT_PICK && app().tool.get() == PAINT_TOOL {
                wide_ptr!("Picking")
            } else {
                (if (wide0 as i32) != 0 {
                    wide_ptr!("Pick up")
                } else {
                    wide_ptr!("Pick")
                })
            },
        );
        SetWindowTextW(
            (*f).match_,
            if (wide0 as i32) != 0 {
                wide_ptr!("Match clicked material")
            } else {
                wide_ptr!("Match only")
            },
        );
    }
}

unsafe fn strip_command(b: *mut Browser, wp: u64) -> bool {
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd < B_PAINT || cmd >= B_RECENT + RECENT_SWATCHES {
        return false;
    }
    if cmd == B_SCOPE && ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
        return true;
    }
    if cmd != B_SCOPE && ((((wp >> 16) & 65535u64) as u16) as i32) != 0 {
        return true;
    }
    let f: *mut FinishStrip = (*b).strip;
    'cases1: {
        match cmd {
            B_SCOPE => {
                let i: i32 = SendMessageW((*f).scope, 327u32, 0u64, 0i64) as i32;
                if i >= 0 && i < 5 {
                    painter_command(MAT_COMPONENT + i);
                }
                break 'cases1;
            }
            B_ONLY => {
                (*f).used = IsDlgButtonChecked((*b).host, B_ONLY) == 1u32;
                populate(b);
            }
            B_MATCH => {
                painter_command(MAT_MATCH);
            }
            B_BLEND => {
                painter_command(MAT_BLEND);
            }
            B_PICK => {
                painter_command(PAINT_PICK);
            }
            B_DEFAULT => {
                painter_command(MAT_RESTORE);
            }
            B_PAINT => {
                set_tool(
                    if app().tool.get() == PAINT_TOOL && app().variant.get() == 0 {
                        SELECT_TOOL
                    } else {
                        PAINT_TOOL
                    },
                );
            }
            B_COPY => {
                edit_paint_material();
            }
            B_NEW => {
                dispatch_browser(MAT_NEW);
            }
            B_IMPORT => {
                dispatch_browser(MAT_IMPORT);
            }
            B_PLAN => {
                dispatch_browser(MAT_PLAN);
            }
            _ => {
                let m: *mut Json = recent_finish(cmd - B_RECENT);
                if !m.is_null() {
                    paint_activate(m);
                }
                break 'cases1;
            }
        }
    }
    update_strip(b, true);
    return true;
}

unsafe fn draw_swatch(b: *mut Browser, di: *mut tagDRAWITEMSTRUCT, i: i32) {
    let mut rect: tagRECT = (*di).rcItem;
    let index: i32 = swatch_index((*b).strip, recent_finish(i));
    if index >= 0 {
        ImageList_Draw(
            (*(*b).strip).icons,
            index,
            (*di).hDC,
            rect.left + ui_px(1),
            rect.top + ui_px(1),
            0u32,
        );
    }
    SetDCBrushColor(
        (*di).hDC,
        if ((*di).itemState & 1u32) != 0 {
            ui_colors().accent
        } else {
            ui_colors().border
        },
    );
    FrameRect((*di).hDC, &raw mut rect, GetStockObject(18));
    if ((*di).itemState & 16u32) != 0 {
        DrawFocusRect((*di).hDC, &raw mut rect);
    }
}

unsafe fn catalog_position(b: *mut Browser, w: i32, h: i32) {
    let c: *mut CatalogPane = (*b).catalog;
    let search: bool = h >= 88;
    let nav: bool = (search as i32) != 0 && w >= 164;
    let full: bool = (search as i32) != 0 && w >= 211;
    let bar: bool = h >= 157;
    let mut top: i32 = if (search as i32) != 0 { 33 } else { 2 };
    let mut bottom: i32 = h - 4;
    place_control((*c).previous, 4, 4, 25, 25, nav);
    place_control((*c).forward, 31, 4, 25, 25, nav);
    place_control((*b).home, 58, 4, 25, 25, full);
    let mut left: i32 = if (full as i32) != 0 {
        85
    } else {
        (if (nav as i32) != 0 { 58 } else { 4 })
    };
    place_control(
        (*b).search,
        left,
        4,
        (w + 4) - left - (if (full as i32) != 0 { 54 } else { 27 }),
        25,
        search,
    );
    place_control((*c).starred, w - 48, 4, 25, 25, full);
    place_control((*b).more, w - 21, 4, 25, 25, search);
    let filters: bool = (bar as i32) != 0
        && (count((*c).terms_list) != 0
            || (*(&raw mut (*b).filter_path as *mut i8) as i32) != 0
            || ((*b).favorites as i32) != 0);
    let term: bool = (filters as i32) != 0
        && (count((*c).terms_list) != 0 || (*(&raw mut (*b).filter_path as *mut i8) as i32) != 0)
        && w > 168;
    place_control((*c).parameter, 4, top, w - 88, 24, term);
    place_control(
        (*c).terms,
        if (term as i32) != 0 { (w - 81) } else { 4 },
        top,
        if (term as i32) != 0 { 85 } else { w },
        24,
        filters,
    );
    if filters {
        top += 28;
    }
    if bar {
        bottom -= 26;
    }
    let trees: bool = (bar as i32) != 0 && w >= 232;
    place_control((*c).plants, 4, bottom, 52, 25, trees);
    left = if (trees as i32) != 0 { 59 } else { 4 };
    place_control(
        (*b).status,
        left,
        bottom,
        w - left - 94,
        25,
        (bar as i32) != 0 && w > left + 100,
    );
    place_control((*b).favorite, w - 93, bottom, 27, 25, bar);
    place_control((*b).use_, w - 63, bottom, 67, 25, bar);
    if bar {
        bottom -= 4;
    }
    let space: i32 = fmax(1.0f64, (bottom - top) as f64) as i32;
    let mut enabled: [bool; 3] = [(*c).folders, (*c).results, (*b).show_preview];
    let mut n: i32 = (enabled[0] as i32) + (enabled[1] as i32) + (enabled[2] as i32);
    if (space < n * 72 && (enabled[2] as i32) != 0 && n > 1) {
        enabled[2] = false;
        n -= 1;
    }
    if (space < n * 65 && (enabled[0] as i32) != 0 && n > 1) {
        enabled[0] = false;
        n -= 1;
    }
    if n == 0 {
        enabled[1] = true;
        n = 1;
    }
    let gap: i32 = 5;
    let available: i32 = space - (n - 1) * gap;
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < 3 {
            if enabled[i as usize] {
                total += (*c).size[i as usize];
            }
            i += 1;
        }
    }
    let mut offset: [i32; 3] = [0; 3];
    let mut splits: i32 = 0;
    let mut remaining: i32 = available;
    let mut parts: i32 = n;
    {
        let mut i: i32 = 0;
        'cycle2: while i < 3 {
            {
                if !enabled[i as usize] {
                    (*c).sizes[i as usize] = 0;
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if parts != n {
                    place_control(
                        (*c).split[{
                            let old = splits;
                            splits += 1;
                            old
                        } as usize],
                        4,
                        top,
                        w,
                        gap,
                        true,
                    );
                    top += gap;
                }
                offset[i as usize] = top;
                let size: i32 = if parts == 1 {
                    remaining
                } else {
                    (clamp(
                        round(((remaining as f64) * (*c).size[i as usize]) / total),
                        60.0f64,
                        (remaining - 60 * (parts - 1)) as f64,
                    ) as i32)
                };
                (*c).sizes[i as usize] = size;
                remaining -= size;
                parts -= 1;
                total -= (*c).size[i as usize];
                top += size;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = splits;
        while i < 2 {
            ShowWindow((*c).split[i as usize], 0);
            i += 1;
        }
    }
    let mut title: i32 = if (*c).sizes[0] >= 92 { 22 } else { 0 };
    place_control((*c).folders_title, 4, offset[0], w, title, title > 0);
    place_control(
        (*b).tree,
        4,
        offset[0] + title,
        w,
        (*c).sizes[0] - title,
        enabled[0],
    );
    title = if (*c).sizes[1] >= 75 { 27 } else { 0 };
    let buttons: i32 = if w > 256 { 140 } else { 54 };
    place_control(
        (*c).results_title,
        4,
        offset[1],
        w - buttons,
        title,
        title > 0,
    );
    place_control(
        (*c).subfolders,
        w - 134,
        offset[1],
        83,
        24,
        title > 0 && w > 256,
    );
    place_control((*c).mode, w - 48, offset[1], 52, 24, title > 0);
    place_control(
        (*c).list,
        4,
        offset[1] + title,
        w,
        (*c).sizes[1] - title,
        enabled[1],
    );
    if enabled[1] {
        catalog_width(b);
    }
    let preview: i32 = (*c).sizes[2];
    let side: bool = w >= 335 && preview >= 85;
    let info: i32 = if ((*b).show_details as i32) != 0 && preview >= 100 {
        (clamp((preview as f64) * 0.39f64, 45.0f64, 72.0f64) as i32)
    } else {
        0
    };
    if (side as i32) != 0 && ((*b).show_details as i32) != 0 {
        let image: i32 = fmin(preview as f64, (w as f64) * 0.48f64) as i32;
        place_control((*b).preview, 4, offset[2], image, preview, true);
        place_control(
            (*b).info,
            8 + image,
            offset[2],
            w - image - 4,
            preview,
            true,
        );
    } else {
        place_control((*b).preview, 4, offset[2], w, preview - info, enabled[2]);
        place_control(
            (*b).info,
            4,
            ((offset[2] + preview) - info) + 1,
            w,
            info - 1,
            info > 0,
        );
    }
    (*b).preview_shown = enabled[2];
}

unsafe extern "C" fn catalog_sash(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    let c: *mut CatalogPane = (*b).catalog;
    if msg == 513u32 {
        let mut visible: [i32; 3] = [0; 3];
        let mut n: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < 3 {
                if (*c).sizes[i as usize] > 0 {
                    visible[{
                        let old = n;
                        n += 1;
                        old
                    } as usize] = i;
                }
                i += 1;
            }
        }
        if sid + 1u64 >= (n as u64) {
            return 0i64;
        }
        (*c).first = visible[sid as usize];
        (*c).second = visible[(sid + 1u64) as usize];
        (*c).drag_size[0] = (*c).sizes[(*c).first as usize];
        (*c).drag_size[1] = (*c).sizes[(*c).second as usize];
        memcpy(
            (&raw mut (*c).start_size as *mut f64) as *mut c_void,
            (&raw mut (*c).size as *mut f64) as *mut c_void,
            size_of::<[f64; 3]>(),
        );
        let mut p: tagPOINT = tagPOINT {
            x: 0,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        MapWindowPoints(h, (*b).host, &raw mut p, 1u32);
        (*c).drag_start = p.y;
        SetCapture(h);
        return 0i64;
    }
    if msg == 512u32 && GetCapture() == h {
        let mut p: tagPOINT = tagPOINT {
            x: 0,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        MapWindowPoints(h, (*b).host, &raw mut p, 1u32);
        let first: i32 = (*c).first;
        let second: i32 = (*c).second;
        let span: f64 = ((*c).drag_size[0] + (*c).drag_size[1]) as f64;
        let share: f64 = clamp(
            ((*c).drag_size[0] + ui_units(p.y - (*c).drag_start)) as f64,
            60.0f64,
            span - 60.0f64,
        ) / span;
        let total: f64 = (*c).start_size[first as usize] + (*c).start_size[second as usize];
        (*c).size[first as usize] = share * total;
        (*c).size[second as usize] = (1.0f64 - share) * total;
        size_browser(b);
        return 0i64;
    }
    if msg == 31u32 && GetCapture() == h {
        memcpy(
            (&raw mut (*c).size as *mut f64) as *mut c_void,
            (&raw mut (*c).start_size as *mut f64) as *mut c_void,
            size_of::<[f64; 3]>(),
        );
        size_browser(b);
        ReleaseCapture();
        return 0i64;
    }
    if msg == 514u32 && GetCapture() == h {
        ReleaseCapture();
        return 0i64;
    }
    if msg == 533u32 {
        catalog_save_view(b);
    }
    return sash_default(h, msg, wp, lp, false);
}

unsafe fn thumbnail_list(size: i32) -> *mut c_void {
    let mut images: *mut c_void = ImageList_Create(size, size, 32u32, CATALOG_ICONS, 1);
    if !images.is_null() && ImageList_SetImageCount(images, CATALOG_ICONS as u32) == 0 {
        ImageList_Destroy(images);
        images = null_mut::<c_void>();
    }
    return images;
}

unsafe fn browser_scale(b: *mut Browser) {
    if (*b).tree.is_null() || (*b).dpi == ui_dpi() {
        return;
    }
    (*b).dpi = ui_dpi();
    let mut height: i32 = if (*b).index == P_ESTIMATE { 26 } else { 22 };
    if !(*b).strip.is_null() {
        let f: *mut FinishStrip = (*b).strip;
        let side: i32 = thumbnail_px(SWATCH_PIXELS);
        let old: *mut c_void = (*f).icons;
        (*f).icons = ImageList_Create(side, side, 32u32, 16, 16);
        (SendMessageW((*b).tree, (4352 + 9) as u32, 0u64, (*f).icons as i64) as *mut c_void);
        if !old.is_null() {
            ImageList_Destroy(old);
        }
        clear_swatches(f);
        height = SWATCH_PIXELS + 4;
    }
    if !(*b).catalog.is_null() || (*b).index == P_LIBRARY || (*b).index == P_OPENINGS {
        let c: *mut CatalogImages = &raw mut (*b).pictures;
        (*c).pending = 0;
        (*c).next = 0u32;
        memset(
            (&raw mut (*c).hashes as *mut u64) as *mut c_void,
            0,
            size_of::<[u64; 256]>(),
        );
        {
            let mut i: i32 = 0;
            while i < (if !(*b).catalog.is_null() { 2 } else { 1 }) {
                {
                    let size: i32 = if !(*b).catalog.is_null() {
                        (if i != 0 { CATALOG_SMALL } else { CATALOG_TILE })
                    } else {
                        CATALOG_TREE
                    };
                    let old: *mut c_void = (*c).images[i as usize];
                    (*c).images[i as usize] = thumbnail_list(thumbnail_px(size));
                    if !(*b).catalog.is_null() {
                        (SendMessageW(
                            (*(*b).catalog).list,
                            (4096 + 3) as u32,
                            (if i != 0 { 1 } else { 0 }) as u64,
                            (*c).images[i as usize] as i64,
                        ) as *mut c_void);
                    } else {
                        (SendMessageW(
                            (*b).tree,
                            (4352 + 9) as u32,
                            0u64,
                            (*c).images[i as usize] as i64,
                        ) as *mut c_void);
                    }
                    if !old.is_null() {
                        ImageList_Destroy(old);
                    }
                }
                i += 1;
            }
        }
        if !(*b).catalog.is_null() {
            (SendMessageW(
                (*(*b).catalog).list,
                (4096 + 53) as u32,
                0u64,
                (((((((ui_px(90) as u64) & 65535u64) as u16) as u32)
                    | (((((ui_px(97) as u64) & 65535u64) as u16) as u32) << 16))
                    as i32) as i64),
            ) as u32);
        } else {
            height = CATALOG_TREE + 4;
            (SendMessageW((*b).tree, (4352 + 7) as u32, ui_px(12) as u64, 0i64) as i32);
        }
    }
    (SendMessageW((*b).tree, (4352 + 27) as u32, ui_px(height) as u64, 0i64) as i32);
}

unsafe fn catalog_init(b: *mut Browser) {
    let c: *mut CatalogPane = (calloc(1usize, size_of::<CatalogPane>()) as *mut CatalogPane);
    if c.is_null() {
        return;
    }
    (*b).catalog = c;
    let pref: *mut Json = catalog_prefs();
    let panels: *mut Json = get(pref, c"panels".as_ptr().cast_mut());
    let sizes: *mut Json = get(pref, c"sizes".as_ptr().cast_mut());
    (*b).deep = option(pref, c"subfolders".as_ptr().cast_mut(), (*b).deep);
    (*b).show_preview = option(panels, c"preview".as_ptr().cast_mut(), (*b).show_preview);
    (*b).show_details = option(panels, c"details".as_ptr().cast_mut(), (*b).show_details);
    (*c).folders = option(panels, c"folders".as_ptr().cast_mut(), true);
    (*c).results = option(panels, c"results".as_ptr().cast_mut(), true);
    if !(*b).show_preview && !(*c).folders && !(*c).results {
        (*c).results = true;
    }
    snprintf(
        &raw mut (*b).filter_path as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        text(pref, c"folder".as_ptr().cast_mut()),
    );
    let mut defaults: [f64; 3] = [1.0f64, 1.6f64, 0.9f64];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let v0: *mut Json = at(sizes, i);
                (*c).size[i as usize] = (if !v0.is_null()
                    && (*v0).kind == NUMBER
                    && (*v0).number > 0.05f64
                    && (*v0).number < 100.0f64
                {
                    (*v0).number
                } else {
                    defaults[i as usize]
                });
            }
            i += 1;
        }
    }
    (*c).terms_list = node(ARRAY);
    (*c).history = node(ARRAY);
    (*c).cursor = -1i32;
    (*c).tiles = !is(
        pref,
        c"mode".as_ptr().cast_mut(),
        c"list".as_ptr().cast_mut(),
    );
    (*c).list = part(
        b,
        wide_ptr!("SysListView32"),
        wide_ptr!(""),
        (((((((8388608 | 65536) | 256) | 64) | 4) | 8) | 16384)
            | (if ((*c).tiles as i32) != 0 { 0 } else { 1 })) as u32,
        B_RESULTS,
    );
    SetWindowSubclass((*c).list, results_proc, 1u64, (*b).ticket);
    (SendMessageW(
        (*c).list,
        (4096 + 54) as u32,
        0u64,
        (((65536 | 32) | 16384) | 1024) as i64,
    ) as u32);
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let mut col: tagLVCOLUMNW = tagLVCOLUMNW {
                    mask: (4 | 2) as u32,
                    cx: if i != 0 { 0 } else { 200 },
                    pszText: if i != 0 {
                        wide_ptr!("Size")
                    } else {
                        wide_ptr!("Name")
                    },
                    ..Default::default()
                };
                (SendMessageW((*c).list, (4096 + 97) as u32, i as u64, &raw mut col as i64) as i32);
                (*c).split[i as usize] =
                    part(b, wide_ptr!("STATIC"), wide_ptr!(""), 256u32, B_SPLIT0 + i);
                SetWindowSubclass((*c).split[i as usize], catalog_sash, i as u64, (*b).ticket);
            }
            i += 1;
        }
    }
    let pushstyle: u32 = (0 | 65536) as u32;
    let checkstyle: u32 = ((2 | 4096) | 65536) as u32;
    (*c).previous = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("←"),
        pushstyle,
        B_PREVIOUS,
    );
    (*c).forward = part(b, wide_ptr!("BUTTON"), wide_ptr!("→"), pushstyle, B_FORWARD);
    (*c).starred = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("☆"),
        checkstyle,
        B_STARRED,
    );
    (*c).mode = part(b, wide_ptr!("BUTTON"), wide_ptr!("List"), pushstyle, B_MODE);
    (*c).subfolders = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Subfolders"),
        checkstyle,
        B_SUBFOLDERS,
    );
    (*c).plants = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Plants"),
        pushstyle,
        B_PLANTS,
    );
    (*c).parameter = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!(""),
        pushstyle,
        B_PARAMETER,
    );
    (*c).terms = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Filters"),
        pushstyle,
        B_TERMS,
    );
    (*c).folders_title = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!("Folders"),
        (12 | 512) as u32,
        B_FOLDERS_TITLE,
    );
    (*c).results_title = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!("Filter Results"),
        ((12 | 512) | 16384) as u32,
        B_RESULTS_TITLE,
    );
    let tips: *mut c_void = CreateWindowExW(
        0u32,
        wide_ptr!("tooltips_class32"),
        null_mut::<u16>(),
        (2147483648u32 | 1u32) | 2u32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        2147483648u32 as i32,
        (*b).host,
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    control_tip(tips, (*b).host, (*c).previous, wide_ptr!("Back"));
    control_tip(tips, (*b).host, (*c).forward, wide_ptr!("Forward"));
    control_tip(
        tips,
        (*b).host,
        (*b).home,
        wide_ptr!("Show all folders and clear filters"),
    );
    control_tip(
        tips,
        (*b).host,
        (*c).starred,
        wide_ptr!("Show favorites only"),
    );
    control_tip(
        tips,
        (*b).host,
        (*b).favorite,
        wide_ptr!("Add or remove the selected favorite"),
    );
    control_tip(
        tips,
        (*b).host,
        (*c).terms,
        wide_ptr!("Remove search filters"),
    );
    control_tip(
        tips,
        (*b).host,
        (*c).subfolders,
        wide_ptr!("Search subfolders"),
    );
    control_tip(tips, (*b).host, (*c).plants, wide_ptr!("Plant Chooser"));
    control_tip(
        tips,
        (*b).host,
        (*b).more,
        wide_ptr!("Library Browser settings"),
    );
}

unsafe fn catalog_dispose(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    if c.is_null() {
        return;
    }
    drop((*c).items);
    drop((*c).terms_list);
    drop((*c).history);
    free(c as *mut c_void);
    (*b).catalog = null_mut::<CatalogPane>();
}

unsafe fn size_browser(b: *mut Browser) {
    if (*b).tree.is_null() {
        return;
    }
    let mut r: tagRECT = tagRECT::default();
    GetClientRect((*b).host, &raw mut r);
    let w: i32 = fmax(1.0f64, (ui_units(r.right) - 8) as f64) as i32;
    let h: i32 = ui_units(r.bottom);
    if !(*b).catalog.is_null() {
        catalog_position(b, w, h);
        return;
    }
    if !(*b).layer_grid.is_null() {
        let table: bool = !flag(app().prefs.get(), c"layersTree".as_ptr().cast_mut());
        place_pixels((*b).layer_grid, 0, 0, r.right, r.bottom, table);
        if table {
            let mut controls: [*mut c_void; 6] = [
                (*b).tree,
                (*b).search,
                (*b).more,
                (*b).use_,
                (*b).status,
                (*b).info,
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut c_void; 6]>() / size_of::<*mut c_void>()) as i32)) {
                    ShowWindow(controls[i as usize], 0);
                    i += 1;
                }
            }
            return;
        }
    }
    let mut bottom: i32 = h - 4;
    let asset: bool = asset_panel((*b).index);
    let search: bool = h >= (if !(*b).value.is_null() { 98 } else { 88 });
    let mut top: i32 = if (search as i32) != 0 { 33 } else { 2 };
    place_control(
        (*b).home,
        4,
        4,
        25,
        25,
        (search as i32) != 0 && (asset as i32) != 0,
    );
    place_control(
        (*b).search,
        if (asset as i32) != 0 { 32 } else { 4 },
        4,
        w - (if (asset as i32) != 0 { 57 } else { 29 }),
        25,
        search,
    );
    place_control((*b).more, w - 21, 4, 25, 25, search);
    if !(*b).child_list.is_null() {
        let tools: bool = (*(&raw mut (*b).query as *mut u16)) == 0;
        if tools {
            ShowWindow((*b).tree, 0);
            ShowWindow((*b).use_, 0);
            let family: bool = (palette_current() != (null_mut::<c_void>() as *mut Json));
            let title: i32 = if h > 115 { 24 } else { 0 };
            place_control((*b).status, 4, top, w, title, title != 0);
            top += title;
            let info: i32 = if (family as i32) != 0 {
                (if ((*b).show_details as i32) != 0 && h - top > 145 {
                    64
                } else {
                    0
                })
            } else {
                (bottom - top)
            };
            place_control((*b).info, 4, bottom - info, w, info, info > 0);
            place_control((*b).child_list, 4, top, w, bottom - top - info - 3, family);
            palette_width(b);
            return;
        }
        ShowWindow((*b).child_list, 0);
    }
    let field0: *mut Json = if !(*b).value.is_null() {
        property_item(b, current_row(b))
    } else {
        null_mut::<Json>()
    };
    let input: *mut c_void = if !field0.is_null() {
        property_input(b, field0)
    } else {
        null_mut::<c_void>()
    };
    if (*b).index == P_ESTIMATE {
        let scope: bool = h >= 115;
        let half: i32 = (w - 3) / 2;
        place_control(GetDlgItem((*b).host, B_PLAN_TOTAL), 4, top, half, 25, scope);
        place_control(
            GetDlgItem((*b).host, B_FLOOR_TOTAL),
            7 + half,
            top,
            w - half - 3,
            25,
            scope,
        );
        if scope {
            top += 29;
        }
    }
    if h >= 136 || (!input.is_null() && h >= 42) {
        bottom -= 27;
        let controls: i32 = if (asset as i32) != 0 { 96 } else { 70 };
        place_control((*b).status, 4, bottom, w - controls, 25, input.is_null());
        if !(*b).value.is_null() {
            place_control((*b).value, 4, bottom, w - controls, 25, input == (*b).value);
            place_control(
                (*b).option,
                4,
                bottom,
                w - controls,
                240,
                input == (*b).option,
            );
        }
        place_control((*b).use_, w - 60, bottom, 64, 25, true);
        place_control((*b).favorite, w - 89, bottom, 26, 25, asset);
        bottom -= 4;
    } else {
        ShowWindow((*b).use_, 0);
        ShowWindow((*b).status, 0);
        if !(*b).value.is_null() {
            ShowWindow((*b).value, 0);
            ShowWindow((*b).option, 0);
        }
        if !(*b).favorite.is_null() {
            ShowWindow((*b).favorite, 0);
        }
    }
    if (*b).index == P_HISTORY && h >= 112 {
        let half: i32 = (w - 3) / 2;
        place_control((*b).home, 4, top, half, 25, true);
        place_control((*b).favorite, 7 + half, top, w - half - 3, 25, true);
        top += 29;
    }
    if !(*b).strip.is_null() {
        size_strip((*b).strip, w, &raw mut top, &raw mut bottom);
    }
    let route: bool =
        ((*b).walk != (null_mut::<c_void>() as *mut Json) && (*b).preview_mode == SHOW_ROUTE);
    let controls: bool = (route as i32) != 0 && (*b).index == P_WALK;
    let available: i32 = bottom - top;
    let info: i32 = if ((*b).show_details as i32) != 0 && available > 118 {
        (if (route as i32) != 0 { 23 } else { 46 })
    } else {
        0
    };
    let show: bool = ((*b).show_preview as i32) != 0
        && ((*b).index != P_PROPERTIES || (*b).preview_mode == SHOW_MODEL)
        && available - info > (if (controls as i32) != 0 { 172 } else { 195 });
    let rows: i32 = if (show as i32) != 0 && (controls as i32) != 0 {
        (if available - info > 234 { 3 } else { 1 })
    } else {
        0
    };
    let slider: i32 = if (show as i32) != 0 && (route as i32) != 0 {
        (if (controls as i32) != 0 { 30 } else { 24 })
    } else {
        0
    };
    let space: i32 = available - info - rows * 29 - slider;
    let preview: i32 = if (show as i32) != 0 {
        ((if (controls as i32) != 0 {
            fmin((space - 50) as f64, fmax((space as f64) * 0.72f64, 60.0f64))
        } else {
            fmin(245.0f64, (space as f64) * 0.37f64)
        }) as i32)
    } else {
        0
    };
    if ((*b).preview_shown as i32) != ((preview > 0) as i32) {
        (*b).preview_shown = preview > 0;
        if !(*b).preview_shown {
            stop_route(b);
        }
        if (*b).index == P_WALK && !app().canvas.get().is_null() {
            InvalidateRect(app().canvas.get(), null_mut::<tagRECT>(), 0);
        }
    }
    bottom -= info;
    place_control((*b).info, 4, bottom, w, info, info > 0);
    if !(*b).key_list.is_null() {
        let full: bool = rows == 3;
        if full {
            bottom -= 29;
        }
        let button: i32 = fmin(77.0f64, (w as f64) * 0.35f64) as i32;
        place_control((*b).key_list, 4, bottom, w - button - 3, 200, full);
        place_control(
            GetDlgItem((*b).host, B_EDIT_KEY),
            (4 + w) - button,
            bottom,
            button,
            25,
            full,
        );
        if full {
            bottom -= 29;
        }
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    let x: i32 = (w * i) / 3;
                    place_control(
                        GetDlgItem((*b).host, B_DEFINE + i),
                        4 + x,
                        bottom,
                        (w * (i + 1)) / 3 - x - 2,
                        25,
                        full,
                    );
                }
                i += 1;
            }
        }
        if rows != 0 {
            bottom -= 29;
        }
        let small: i32 = fmax(16.0f64, fmin(44.0f64, ((w - 58) as f64) / 5.0f64)) as i32;
        {
            let mut i: i32 = 0;
            while i < 6 {
                place_control(
                    GetDlgItem((*b).host, B_PREV_KEY + i),
                    4 + i * small,
                    bottom,
                    if i == 5 { (w - small * 5) } else { (small - 1) },
                    25,
                    rows > 0,
                );
                i += 1;
            }
        }
    }
    bottom -= slider;
    place_control((*b).slider, 4, bottom, w, slider, slider > 0);
    bottom -= preview;
    place_control((*b).preview, 4, bottom, w, preview, preview > 0);
    place_control((*b).tree, 4, top, w, bottom - top - 3, true);
}

unsafe fn catalog_pop(b: *mut Browser, index: i32) {
    let c: *mut CatalogPane = (*b).catalog;
    if index >= 0 {
        remove_at((*c).terms_list, index);
    } else {
        (*b).filter_path[0] = 0 as i8;
        (*c).forced = false;
    }
    catalog_navigate(b);
}

unsafe fn catalog_filters(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    let m: *mut c_void = CreatePopupMenu();
    if (*(&raw mut (*b).filter_path as *mut i8)) != 0 {
        AppendMenuW(m, 0u32, 50u64, wide_ptr!("Remove folder filter"));
    }
    if (*b).favorites {
        AppendMenuW(m, 0u32, 51u64, wide_ptr!("Remove favorites filter"));
    }
    {
        let mut i: i32 = 0;
        while i < count((*c).terms_list) {
            {
                let mut term: [u16; 512] = [0; 512];
                let mut entry: [u16; 528] = [0; 528];
                wide(
                    &raw mut term as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    str(at((*c).terms_list, i)),
                );
                swprintf(
                    &raw mut entry as *mut u16,
                    (((size_of::<[u16; 528]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Remove %ls"),
                    &raw mut term as *mut u16,
                );
                AppendMenuW(m, 0u32, (i + 1) as u64, &raw mut entry as *mut u16);
            }
            i += 1;
        }
    }
    AppendMenuW(m, 2048u32, 0u64, null_mut::<u16>());
    AppendMenuW(m, 0u32, 52u64, wide_ptr!("Clear All Filters"));
    let mut rect: tagRECT = tagRECT::default();
    GetWindowRect((*c).terms, &raw mut rect);
    let cmd: i32 = native_popup(
        m,
        (256 | 2) as u32,
        rect.left,
        rect.bottom,
        app().main.get(),
    );
    DestroyMenu(m);
    if cmd == 50 {
        catalog_pop(b, -1i32);
    } else if cmd == 51 {
        (*b).favorites = false;
        catalog_navigate(b);
    } else if cmd == 52 {
        browser_reveal((*b).index, c"".as_ptr().cast_mut());
    } else if cmd > 0 && cmd <= count((*c).terms_list) {
        catalog_pop(b, cmd - 1);
    }
}

unsafe fn catalog_widen(b: *mut Browser) {
    if (*(*b).catalog).forced {
        (*b).filter_path[0] = 0 as i8;
        (*(*b).catalog).forced = false;
    }
}

unsafe fn catalog_commit(b: *mut Browser) {
    let c: *mut CatalogPane = (*b).catalog;
    let mut query: [u16; 512] = [0; 512];
    GetWindowTextW(
        (*b).search,
        &raw mut query as *mut u16,
        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
    );
    let mut begin: *mut u16 = &raw mut query as *mut u16;
    while iswctype(*begin, 8u16) != 0 {
        begin = begin.add(1);
    }
    let mut n: i32 = wcslen(begin) as i32;
    while n > 0 && iswctype(*begin.offset((n - 1) as isize), 8u16) != 0 {
        (*begin.offset({
            n -= 1;
            n
        } as isize)) = 0u16;
    }
    if n == 0 {
        return;
    }
    if count((*c).terms_list) >= CATALOG_TERMS {
        SetWindowTextW((*b).status, wide_ptr!("Remove a filter first"));
        return;
    }
    catalog_widen(b);
    let mut term: [i8; 2048] = [0; 2048];
    if (WideCharToMultiByte(
        65001u32,
        0u32,
        begin,
        -1i32,
        &raw mut term as *mut i8,
        (size_of::<[i8; 2048]>() as i32),
        null_mut::<i8>(),
        null_mut::<i32>(),
    ) == 0)
    {
        return;
    }
    if !member((*c).terms_list, &raw mut term as *mut i8) {
        push((*c).terms_list, string_value(&raw mut term as *mut i8));
    }
    SetWindowTextW((*b).search, wide_ptr!(""));
    catalog_navigate(b);
}

unsafe fn catalog_key(b: *mut Browser, m: *mut tagMSG, ctrl: bool, shift: bool) -> bool {
    let c: *mut CatalogPane = (*b).catalog;
    let key: i32 = (*m).wParam as i32;
    if (*m).hwnd == (*b).search {
        if key == 13 {
            if shift {
                SetFocus(if ((*c).results as i32) != 0 {
                    (*c).list
                } else {
                    (*b).tree
                });
            } else {
                catalog_commit(b);
            }
            return true;
        }
        if key == 8 && GetWindowTextLengthW((*b).search) == 0 && count((*c).terms_list) != 0 {
            catalog_pop(b, count((*c).terms_list) - 1);
            return true;
        }
        if key == 40
            && ((*c).results as i32) != 0
            && (SendMessageW((*c).list, (4096 + 4) as u32, 0u64, 0i64) as i32) != 0
        {
            SetFocus((*c).list);
            if ((SendMessageW(
                (*c).list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32)
                < 0)
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = (2 | 1) as u32;
                SendMessageW(
                    (*c).list,
                    (4096 + 43) as u32,
                    0u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            return true;
        }
    }
    if (*m).hwnd == (*c).list {
        if key == 13 {
            let row: *mut Json = current_row(b);
            if num(row, c"type".as_ptr().cast_mut()) == (NODE_ASSET as f64) {
                activate(b, row);
            }
            return true;
        }
        if (ctrl as i32) != 0 && key == 68 {
            favorite(b, current_row(b));
            return true;
        }
        if key == 8 {
            catalog_go(b, -1i32);
            return true;
        }
    }
    if (ctrl as i32) != 0 && (key == 219 || key == 221) {
        catalog_go(b, if key == 219 { (-1i32) } else { 1 });
        return true;
    }
    if key == 13 && (*m).hwnd != (*b).tree && (*m).hwnd != (*b).info {
        SendMessageW((*m).hwnd, 245u32, 0u64, 0i64);
        return true;
    }
    return false;
}

unsafe fn catalog_popup(b: *mut Browser, mut p: tagPOINT) {
    let list: *mut c_void = (*(*b).catalog).list;
    if p.x == (-1i32) && p.y == (-1i32) {
        let index: i32 = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
        let mut box_: tagRECT = tagRECT::default();
        p = (if (index >= 0
            && (SendMessageW(
                list,
                (4096 + 14) as u32,
                index as u64,
                (if !(&raw mut box_).is_null() {
                    {
                        (*(&raw mut box_)).left = 0;
                        (&raw mut box_ as i64)
                    }
                } else {
                    ((null_mut::<c_void>() as *mut tagRECT) as i64)
                }),
            ) as i32)
                != 0)
        {
            tagPOINT {
                x: box_.left,
                y: box_.bottom,
            }
        } else {
            tagPOINT { x: 4, y: 4 }
        });
        ClientToScreen(list, &raw mut p);
    } else {
        let mut hit: tagLVHITTESTINFO = tagLVHITTESTINFO {
            pt: p,
            ..Default::default()
        };
        ScreenToClient(list, &raw mut hit.pt);
        let index: i32 = SendMessageW(list, (4096 + 18) as u32, 0u64, &raw mut hit as i64) as i32;
        if index >= 0 {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = (2 | 1) as u32;
                SendMessageW(
                    list,
                    (4096 + 43) as u32,
                    index as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
        } else {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = 2u32;
                _macro_lvi.state = 0u32;
                SendMessageW(
                    list,
                    (4096 + 43) as u32,
                    -1i32 as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
        }
    }
    menu(
        b,
        p,
        (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) > 0u32,
    );
}

unsafe fn catalog_message(b: *mut Browser, msg: u32, wp: u64, lp: i64, reply: *mut i64) -> bool {
    let c: *mut CatalogPane = (*b).catalog;
    if msg == ((32768 + 68) as u32) {
        let index: i32 = lp as i32;
        if (wp == ((*b).generation as u64)
            && index
                == (SendMessageW(
                    (*c).list,
                    (4096 + 12) as u32,
                    -1i32 as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32))
        {
            activate(b, catalog_row(c, index));
        }
        return true;
    }
    if msg == 275u32 {
        if wp == 1u64 {
            if GetWindowTextLengthW((*b).search) != 0 {
                catalog_widen(b);
            }
            catalog_results(b);
            return true;
        }
    }
    if msg == 123u32 {
        if (wp as *mut c_void) == (*c).list {
            catalog_popup(
                b,
                tagPOINT {
                    x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                    y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
                },
            );
            return true;
        }
        if (wp as *mut c_void) == (*b).tree {
            let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 0u32;
            SendMessageW(
                (*c).list,
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
    }
    if msg == 524u32 {
        catalog_go(
            b,
            if ((((wp >> 16) & 65535u64) as u16) as i32) == 1 {
                (-1i32)
            } else {
                1
            },
        );
        (*reply) = 1i64;
        return true;
    }
    if msg == 273u32 && ((((wp >> 16) & 65535u64) as u16) as i32) == 0 {
        'cases1: {
            match ((wp & 65535u64) as u16) as i32 {
                B_PREVIOUS => {
                    catalog_go(b, -1i32);
                    return true;
                }
                B_FORWARD => {
                    catalog_go(b, 1);
                    return true;
                }
                B_STARRED => {
                    (*b).favorites = !(*b).favorites;
                    catalog_navigate(b);
                    return true;
                }
                B_MODE => {
                    catalog_mode(b, !(*c).tiles);
                    return true;
                }
                B_SUBFOLDERS => {
                    (*c).forced = false;
                    (*b).deep = !(*b).deep;
                    catalog_save_view(b);
                    catalog_results(b);
                    return true;
                }
                B_PLANTS => {
                    dispatch_browser(PLANT_CHOOSE);
                    return true;
                }
                B_PARAMETER => {
                    catalog_pop(b, count((*c).terms_list) - 1);
                    return true;
                }
                B_TERMS => {
                    catalog_filters(b);
                    return true;
                }
                _ => {}
            }
        }
    }
    if msg != 78u32 {
        return false;
    }
    let n: *mut tagNMHDR = lp as *mut tagNMHDR;
    if (*n).hwndFrom == (*b).tree {
        if (*n).code == (-451i32 as u32) {
            let folder: *mut Json = row_of(
                b,
                (SendMessageW(
                    (*b).tree,
                    (4352 + 10) as u32,
                    9u64,
                    (null_mut::<c_void>() as i64),
                ) as *mut c_void),
            );
            (*c).forced = false;
            if !folder.is_null() && !(strcmp(id(folder), &raw mut (*b).filter_path as *mut i8) == 0)
            {
                snprintf(
                    &raw mut (*b).filter_path as *mut i8,
                    size_of::<[i8; 1024]>(),
                    c"%s".as_ptr().cast_mut(),
                    id(folder),
                );
                (*b).selected[0] = 0 as i8;
                catalog_navigate(b);
            }
            return true;
        }
        if (*n).code == (-455i32 as u32) {
            catalog_save_expansion(b);
            return true;
        }
        return false;
    }
    if (*n).hwndFrom != (*c).list {
        return false;
    }
    if (*n).code == (-177i32 as u32) {
        let item: *mut tagLVITEMW = &raw mut (*(lp as *mut tagLVDISPINFOW)).item;
        if ((*item).mask & 2u32) != 0 {
            (*item).iImage = catalog_image(b, (*item).iItem, false);
        }
        return true;
    }
    if (*n).code == (-158i32 as u32) {
        let tip: *mut tagNMLVGETINFOTIPW = lp as *mut tagNMLVGETINFOTIPW;
        let r: *mut Json = catalog_row(c, (*tip).iItem);
        if !r.is_null() {
            let mut details: [i8; 2048] = [0; 2048];
            catalog_result_details(
                &raw mut details as *mut i8,
                r,
                asset_of(r),
                num(r, c"source".as_ptr().cast_mut()) as i32,
                0,
            );
            wide(
                (*tip).pszText,
                (*tip).cchTextMax,
                &raw mut details as *mut i8,
            );
        }
        return true;
    }
    if (*n).code == (-101i32 as u32) {
        let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
        if ((*lv).uChanged & 8u32) != 0 && (((*lv).uNewState ^ (*lv).uOldState) & 2u32) != 0 {
            if (SendMessageW((*c).list, (4096 + 50) as u32, 0u64, 0i64) as u32) == 0 {
                (*b).selected[0] = 0 as i8;
            }
            preview_selection(b);
        }
        return true;
    }
    if (*n).code == (-2i32 as u32) || (*n).code == (-4i32 as u32) {
        let i: i32 = (if (*n).code == (-4i32 as u32) {
            (SendMessageW(
                (*c).list,
                (4096 + 12) as u32,
                -1i32 as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32)
        } else {
            (*(lp as *mut tagNMITEMACTIVATE)).iItem
        });
        if i >= 0 {
            {
                let mut _macro_lvi: tagLVITEMW = tagLVITEMW::default();
                _macro_lvi.stateMask = (2 | 1) as u32;
                _macro_lvi.state = (2 | 1) as u32;
                SendMessageW(
                    (*c).list,
                    (4096 + 43) as u32,
                    i as u64,
                    &raw mut _macro_lvi as i64,
                );
            }
            PostMessageW(
                (*b).host,
                (32768 + 68) as u32,
                (*b).generation as u64,
                i as i64,
            );
        }
        return true;
    }
    return false;
}

unsafe fn tree_menu(b: *mut Browser, mut point0: tagPOINT) {
    if point0.x == (-1i32) && point0.y == (-1i32) {
        let mut r: tagRECT = tagRECT::default();
        let h: *mut c_void = (SendMessageW(
            (*b).tree,
            (4352 + 10) as u32,
            9u64,
            (null_mut::<c_void>() as i64),
        ) as *mut c_void);
        if !h.is_null() && {
            (*(&raw mut r as *mut *mut c_void)) = h;
            (SendMessageW((*b).tree, (4352 + 4) as u32, 1u64, &raw mut r as i64) as i32)
        } != 0
        {
            point0 = tagPOINT {
                x: r.left,
                y: r.bottom,
            };
            ClientToScreen((*b).tree, &raw mut point0);
        } else {
            GetCursorPos(&raw mut point0);
        }
    } else {
        let mut hit: tagTVHITTESTINFO = tagTVHITTESTINFO {
            pt: point0,
            ..Default::default()
        };
        ScreenToClient((*b).tree, &raw mut hit.pt);
        let item: *mut c_void =
            SendMessageW((*b).tree, (4352 + 17) as u32, 0u64, &raw mut hit as i64) as *mut c_void;
        if item.is_null() || (hit.flags & ((((2 | 4) | 64) | 32) as u32)) == 0 {
            menu(b, point0, false);
            return;
        }
        (SendMessageW((*b).tree, (4352 + 11) as u32, 9u64, item as i64) as i32);
    }
    menu(b, point0, true);
}

unsafe extern "C" fn browser_proc(
    h: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    sid;
    let Some(owner) = registered_panel(data) else {
        return DefSubclassProc(h, msg, wp, lp);
    };
    let b = owner.state.as_ptr();
    if msg == ((32768 + 55) as u32) && !(*b).layer_grid.is_null() {
        setbool(
            app().prefs.get(),
            c"layersTree".as_ptr().cast_mut(),
            wp != 0u64,
        );
        preferences_save();
        KillTimer(h, 1u64);
        size_browser(b);
        browser_refresh(P_LAYERS, true);
        SetFocus(if wp != 0 {
            (*b).tree
        } else {
            GetDlgItem((*b).layer_grid, 10)
        });
        return 0i64;
    }
    if msg == 5u32 {
        size_browser(b);
        return 0i64;
    }
    if (msg == 43u32
        && !(*b).strip.is_null()
        && wp >= (B_RECENT as u64)
        && wp < ((B_RECENT + RECENT_SWATCHES) as u64))
    {
        draw_swatch(b, lp as *mut tagDRAWITEMSTRUCT, (wp as i32) - B_RECENT);
        return 1i64;
    }
    if msg == 43u32 && wp == (B_PREVIEW as u64) {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        draw_browser_preview(b, (*di).hDC, (*di).rcItem);
        return 1i64;
    }
    if msg == 275u32 && wp == 3u64 {
        catalog_load_visible(b);
        return 0i64;
    }
    if msg == 275u32 && wp == 2u64 && ((*b).playing as i32) != 0 && !(*b).walk.is_null() {
        let t: f64 = (*b).offset + ((GetTickCount64() - (*b).start) as f64) / 1000.0f64;
        if t >= (*b).route.duration {
            stop_route(b);
        }
        show_frame(b, t);
        return 0i64;
    }
    if msg == 276u32
        && !(*b).slider.is_null()
        && !(*b).walk.is_null()
        && (lp as *mut c_void) == (*b).slider
    {
        stop_route(b);
        let t: f64 = (SendMessageW((*b).slider, 1024u32, 0u64, 0i64) as f64) / ((*b).ticks as f64);
        show_frame(b, t * (*b).route.duration);
        return 0i64;
    }
    if (*b).filling {
        return DefSubclassProc(h, msg, wp, lp);
    }
    if !(*b).child_list.is_null() && msg == 123u32 && (wp as *mut c_void) == (*b).child_list {
        let mut pt: tagPOINT = tagPOINT {
            x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
            y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
        };
        if pt.x == (-1i32) && pt.y == (-1i32) {
            pt = tagPOINT { x: 12, y: 12 };
            ClientToScreen((*b).child_list, &raw mut pt);
        }
        menu(b, pt, false);
        return 0i64;
    }
    if !(*b).child_list.is_null()
        && msg == 78u32
        && (*(lp as *mut tagNMHDR)).hwndFrom == (*b).child_list
    {
        palette_notify(b, lp as *mut tagNMHDR);
        return 0i64;
    }
    if !(*b).catalog.is_null() {
        let mut reply: i64 = 0i64;
        if catalog_message(b, msg, wp, lp, &raw mut reply) {
            return reply;
        }
    }
    if msg == ((32768 + 67) as u32) {
        if wp == ((*b).generation as u64) {
            let row: *mut Json = current_row(b);
            if lp == 0 || lp == (handle_of(b, row) as i64) {
                activate(b, row);
            }
        }
        return 0i64;
    }
    if msg == 273u32 {
        if ((*b).index == P_WALK
            && (((wp & 65535u64) as u16) as i32) >= B_PREV_KEY
            && (((wp & 65535u64) as u16) as i32) <= B_KEY_LIST)
        {
            if ((((wp >> 16) & 65535u64) as u16) as i32)
                == (if (((wp & 65535u64) as u16) as i32) == B_KEY_LIST {
                    1
                } else {
                    0
                })
            {
                route_button(b, ((wp & 65535u64) as u16) as i32);
            }
            return 0i64;
        }
        if !(*b).strip.is_null() && (strip_command(b, wp) as i32) != 0 {
            return 0i64;
        }
        'cases1: {
            match ((wp & 65535u64) as u16) as i32 {
                B_SEARCH => {
                    if ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
                        SetTimer(h, 1u64, 135u32, None);
                    }
                    return 0i64;
                }
                B_PLAN_TOTAL | B_FLOOR_TOTAL => {
                    if (*b).index == P_ESTIMATE && ((((wp >> 16) & 65535u64) as u16) as i32) == 0 {
                        setstr(
                            ensure(
                                app().prefs.get(),
                                c"estimatingList".as_ptr().cast_mut(),
                                OBJECT,
                            ),
                            c"panelScope".as_ptr().cast_mut(),
                            if (((wp & 65535u64) as u16) as i32) == B_PLAN_TOTAL {
                                c"all".as_ptr().cast_mut()
                            } else {
                                c"level".as_ptr().cast_mut()
                            },
                        );
                        populate(b);
                        SetTimer(app().main.get(), 8u64, 300u32, None);
                    }
                    return 0i64;
                }
                B_VALUE | B_OPTION => {
                    if ((((wp & 65535u64) as u16) as i32) == B_VALUE
                        && ((((wp >> 16) & 65535u64) as u16) as i32) == 768)
                        || ((((wp & 65535u64) as u16) as i32) == B_OPTION
                            && ((((wp >> 16) & 65535u64) as u16) as i32) == 1)
                    {
                        EnableWindow((*b).use_, 1);
                    }
                    return 0i64;
                }
                B_USE => {
                    if !(*b).value.is_null() && !property_item(b, current_row(b)).is_null() {
                        property_apply(b);
                    } else {
                        activate(b, current_row(b));
                    }
                    return 0i64;
                }
                B_FAV => {
                    if (*b).index == P_HISTORY {
                        dispatch_browser(REDO);
                    } else {
                        favorite(b, current_row(b));
                    }
                    return 0i64;
                }
                B_HOME => {
                    if (*b).index == P_HISTORY {
                        dispatch_browser(UNDO);
                    } else {
                        browser_reveal((*b).index, c"".as_ptr().cast_mut());
                    }
                    return 0i64;
                }
                B_MORE => {
                    let mut r: tagRECT = tagRECT::default();
                    GetWindowRect((*b).more, &raw mut r);
                    menu(
                        b,
                        tagPOINT {
                            x: r.left,
                            y: r.bottom,
                        },
                        false,
                    );
                    return 0i64;
                }
                _ => {}
            }
        }
    }
    if msg == 275u32 && wp == 1u64 {
        KillTimer(h, 1u64);
        populate(b);
        return 0i64;
    }
    if msg == 123u32 && (wp as *mut c_void) == (*b).tree {
        tree_menu(
            b,
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        return 0i64;
    }
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).hwndFrom != (*b).tree {
            return DefSubclassProc(h, msg, wp, lp);
        }
        if (*b).index == P_ESTIMATE && (*n).code == (-12i32 as u32) {
            return draw_cost(b, lp as *mut tagNMTVCUSTOMDRAW);
        }
        if (*n).code == (-414i32 as u32) {
            let tip: *mut tagNMTVGETINFOTIPW = lp as *mut tagNMTVGETINFOTIPW;
            let row: *mut Json = row_of(b, (*tip).hItem);
            if (*text(row, c"hint".as_ptr().cast_mut())) != 0 {
                wide(
                    (*tip).pszText,
                    (*tip).cchTextMax,
                    text(row, c"hint".as_ptr().cast_mut()),
                );
            }
            return 0i64;
        }
        if (!(*b).strip.is_null() || ((*b).catalog.is_null() && !(*b).pictures.images[0].is_null()))
            && (*n).code == (-452i32 as u32)
        {
            let item: *mut tagTVITEMW = &raw mut (*(lp as *mut tagTVDISPINFOW)).item;
            let row: *mut Json = at((*b).rows, ((*item).lParam as i32) - 1);
            let i: i32 = if !(*b).strip.is_null() {
                swatch_index((*b).strip, asset_of(row))
            } else {
                catalog_image(b, ((*item).lParam as i32) - 1, false)
            };
            if ((*item).mask & 2u32) != 0 {
                (*item).iImage = i;
            }
            if ((*item).mask & 32u32) != 0 {
                (*item).iSelectedImage = i;
            }
            return 0i64;
        }
        if (*n).code == (-451i32 as u32) {
            preview_selection(b);
            return 0i64;
        }
        if (*n).code == (-4i32 as u32) {
            PostMessageW(h, (32768 + 67) as u32, (*b).generation as u64, 0i64);
            return 0i64;
        }
        if (*n).code == (-2i32 as u32) || (*n).code == (-3i32 as u32) {
            let mut hit: tagTVHITTESTINFO = tagTVHITTESTINFO::default();
            GetCursorPos(&raw mut hit.pt);
            ScreenToClient((*b).tree, &raw mut hit.pt);
            let item: *mut c_void =
                SendMessageW((*b).tree, (4352 + 17) as u32, 0u64, &raw mut hit as i64)
                    as *mut c_void;
            if item.is_null() || (hit.flags & (((2 | 4) | 64) as u32)) == 0 {
                return 0i64;
            }
            (SendMessageW((*b).tree, (4352 + 11) as u32, 9u64, item as i64) as i32);
            let r: *mut Json = row_of(b, item);
            let type_: i32 = num(r, c"type".as_ptr().cast_mut()) as i32;
            let single: bool = type_ == NODE_COST
                || type_ == NODE_ASSET
                || type_ == NODE_LAYER
                || type_ == NODE_STEP
                || type_ == NODE_COMMAND;
            if type_ != NODE_FOLDER && (single as i32) == (((*n).code == (-2i32 as u32)) as i32) {
                PostMessageW(h, (32768 + 67) as u32, (*b).generation as u64, item as i64);
                return 1i64;
            }
        }
    }
    return DefSubclassProc(h, msg, wp, lp);
}

unsafe fn part(
    b: *mut Browser,
    cls: *mut u16,
    label: *mut u16,
    style: u32,
    control: i32,
) -> *mut c_void {
    let h: *mut c_void = CreateWindowExW(
        0u32,
        cls,
        label,
        ((1073741824 | 67108864) as u32) | style,
        0,
        0,
        1,
        1,
        (*b).host,
        (control as i64) as *mut c_void,
        app().instance.get(),
        null_mut::<c_void>(),
    );
    SendMessageW(h, 48u32, app().font.get() as u64, 0i64);
    return h;
}

#[no_mangle]
pub unsafe extern "C" fn browser_init(index: i32, parent: *mut c_void) {
    let Some(owner) = register_panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    let prefs: *mut Json = get(
        get(app().prefs.get(), c"panelDisplay".as_ptr().cast_mut()),
        panel_id(index),
    );
    (*b).show_preview = (has_preview(index) as i32) != 0
        && (option(prefs, c"preview".as_ptr().cast_mut(), true) as i32) != 0;
    (*b).show_details = option(prefs, c"details".as_ptr().cast_mut(), true);
    (*b).deep = option(prefs, c"subfolders".as_ptr().cast_mut(), true);
    (*b).host = CreateWindowExW(
        65536u32,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((1073741824 | 67108864) | 33554432) | 256) as u32,
        0,
        0,
        1,
        1,
        parent,
        null_mut::<c_void>(),
        app().instance.get(),
        null_mut::<c_void>(),
    );
    if (*b).host.is_null() {
        unregister_panel(index, owner.ticket);
        return;
    }
    if SetWindowSubclass((*b).host, browser_proc, 1, owner.ticket) == 0 {
        unregister_panel(index, owner.ticket);
        DestroyWindow((*b).host);
        return;
    }
    (*b).search = part(
        b,
        wide_ptr!("EDIT"),
        wide_ptr!(""),
        ((128 | 8388608) | 65536) as u32,
        B_SEARCH,
    );
    SendMessageW((*b).search, 197u32, (512 - 1) as u64, 0i64);
    SendMessageW(
        (*b).search,
        (5376 + 1) as u32,
        1u64,
        (if (asset_panel(index) as i32) != 0 {
            wide_ptr!("Search items or path:")
        } else {
            wide_ptr!("Search")
        }) as i64,
    );
    (*b).more = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("..."),
        (0 | 65536) as u32,
        B_MORE,
    );
    if index == P_HISTORY {
        (*b).home = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("Undo"),
            (0 | 65536) as u32,
            B_HOME,
        );
        (*b).favorite = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("Redo"),
            (0 | 65536) as u32,
            B_FAV,
        );
    }
    if asset_panel(index) {
        (*b).home = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("↑"),
            (0 | 65536) as u32,
            B_HOME,
        );
        (*b).favorite = part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("☆"),
            (0 | 65536) as u32,
            B_FAV,
        );
    }
    (*b).tree = part(
        b,
        wide_ptr!("SysTreeView32"),
        wide_ptr!(""),
        ((((((1 | 4) | 2) | 32) | 2048) | 8388608) | 65536) as u32,
        B_TREE,
    );
    if has_preview(index) {
        (*b).preview = part(
            b,
            wide_ptr!("STATIC"),
            wide_ptr!(""),
            ((13 | 256) | 8388608) as u32,
            B_PREVIEW,
        );
        SetWindowSubclass((*b).preview, preview_proc, 1u64, (*b).ticket);
    }
    if doc_panel(index) {
        (*b).slider = part(
            b,
            wide_ptr!("msctls_trackbar32"),
            wide_ptr!(""),
            ((0 | (if index == P_WALK { 0 } else { 16 })) | 65536) as u32,
            B_SLIDER,
        );
        SendMessageW(
            (*b).slider,
            (1024 + 6) as u32,
            1u64,
            (((((((0u64 & 65535u64) as u16) as u32)
                | ((((1000u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                as i64),
        );
    }
    if index == P_WALK {
        const LABELS: [*mut u16; 10] = [
            wide_ptr!("|<"),
            wide_ptr!("<"),
            wide_ptr!(">"),
            wide_ptr!(">|"),
            wide_ptr!("|▶"),
            wide_ptr!("Play"),
            wide_ptr!("Define..."),
            wide_ptr!("Camera"),
            wide_ptr!("Record..."),
            wide_ptr!("Edit key..."),
        ];
        const HINTS: [*mut u16; 10] = [
            wide_ptr!("Previous key frame"),
            wide_ptr!("Previous frame"),
            wide_ptr!("Next frame"),
            wide_ptr!("Next key frame"),
            wide_ptr!("Play from the beginning"),
            wide_ptr!("Play or pause the preview"),
            wide_ptr!("Walkthrough Path Specification"),
            wide_ptr!("Create Camera View from this frame"),
            wide_ptr!("Record a walkthrough along this path"),
            wide_ptr!("Edit or clear this key frame"),
        ];
        let tips: *mut c_void = CreateWindowExW(
            0u32,
            wide_ptr!("tooltips_class32"),
            null_mut::<u16>(),
            (2147483648u32 | 1u32) | 2u32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            2147483648u32 as i32,
            (*b).host,
            null_mut::<c_void>(),
            app().instance.get(),
            null_mut::<c_void>(),
        );
        {
            let mut k: i32 = 0;
            while (k < ((size_of::<[*mut u16; 10]>() / size_of::<*mut u16>()) as i32)) {
                {
                    let button: *mut c_void = part(
                        b,
                        wide_ptr!("BUTTON"),
                        LABELS[k as usize],
                        (0 | 65536) as u32,
                        B_PREV_KEY + k,
                    );
                    control_tip(tips, (*b).host, button, HINTS[k as usize]);
                }
                k += 1;
            }
        }
        (*b).key_list = part(
            b,
            wide_ptr!("COMBOBOX"),
            wide_ptr!(""),
            ((3 | 2097152) | 65536) as u32,
            B_KEY_LIST,
        );
    }
    (*b).info = if index == P_BROWSER || (doc_panel(index) as i32) != 0 {
        part(
            b,
            wide_ptr!("EDIT"),
            wide_ptr!(""),
            (((4 | 2048) | 64) | 2097152) as u32,
            B_INFO,
        )
    } else {
        part(
            b,
            wide_ptr!("STATIC"),
            wide_ptr!(""),
            ((0 | 128) | 16384) as u32,
            B_INFO,
        )
    };
    (*b).status = part(
        b,
        wide_ptr!("STATIC"),
        wide_ptr!(""),
        (((12 | 512) | 128) | 16384) as u32,
        B_STATUS,
    );
    (*b).use_ = part(
        b,
        wide_ptr!("BUTTON"),
        wide_ptr!("Open"),
        (0 | 65536) as u32,
        B_USE,
    );
    if index == P_ESTIMATE {
        part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("All floors"),
            (((4 | 4096) | 65536) | 131072) as u32,
            B_PLAN_TOTAL,
        );
        part(
            b,
            wide_ptr!("BUTTON"),
            wide_ptr!("This floor"),
            ((4 | 4096) | 65536) as u32,
            B_FLOOR_TOTAL,
        );
    }
    if index == P_PROPERTIES {
        (*b).value = part(
            b,
            wide_ptr!("EDIT"),
            wide_ptr!(""),
            ((65536 | 8388608) | 128) as u32,
            B_VALUE,
        );
        SendMessageW((*b).value, 197u32, 1023u64, 0i64);
        (*b).option = part(
            b,
            wide_ptr!("COMBOBOX"),
            wide_ptr!(""),
            ((3 | 2097152) | 65536) as u32,
            B_OPTION,
        );
    }
    if index == P_MATERIALS {
        init_strip(b);
    }
    if index == P_BROWSER {
        catalog_init(b);
    }
    if index == P_PALETTE {
        palette_init(b);
    }
    if index == P_LAYERS {
        (*b).layer_grid = create_layer_panel((*b).host);
    }
    browser_scale(b);
    theme_apply((*b).host);
    (*b).filling = false;
}

#[no_mangle]
pub unsafe extern "C" fn browser_control(index: i32, id0: i32) -> *mut c_void {
    if index < 0 || index >= PANEL_COUNT {
        return null_mut::<c_void>();
    }
    let Some(owner) = panel(index) else {
        return null_mut();
    };
    let b = owner.state.as_ptr();
    return if id0 != 0 {
        GetDlgItem((*b).host, id0)
    } else {
        (*b).host
    };
}

#[no_mangle]
pub unsafe extern "C" fn browser_position(index: i32, r: tagRECT, show: bool) {
    if index < 0 || index >= PANEL_COUNT {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    (*b).visible = show;
    let rescale: bool = (show as i32) != 0 && (*b).dpi != ui_dpi();
    if rescale {
        browser_scale(b);
    }
    place_pixels(
        (*b).host,
        r.left,
        r.top,
        r.right - r.left,
        r.bottom - r.top,
        show,
    );
    if rescale {
        size_browser(b);
    }
    if !show {
        free_preview(b);
    }
}

#[no_mangle]
pub unsafe extern "C" fn browser_refresh(index: i32, model: bool) {
    if index < 0 || index >= PANEL_COUNT {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    if !(*b).visible || (*b).host.is_null() || ((*b).filling as i32) != 0 {
        return;
    }
    let rev: u64 = app().current_snapshot().map_or(0, |s| s.revision);
    let view: i32 = view_active();
    let mut changed0: bool =
        (*b).revision != rev || (*b).level != app().level.get() || (*b).view != view;
    if index == P_PROJECT || index == P_CAMERAS {
        let mut stamp: u32 = 0u32;
        {
            let mut s: *mut u16 = app().path.as_ptr().cast::<u16>();
            while (*s) != 0 {
                stamp = stamp * 31u32 + (*s as u32);
                s = s.add(1);
            }
        }
        let page: i32 = open_page();
        let n: i32 = view_count();
        {
            let place = &raw mut changed0;
            *place = ((*place as i32)
                | (((*b).open_views != n || (*b).open_page != page || (*b).file_stamp != stamp)
                    as i32))
                != 0;
            *place
        };
        (*b).open_views = n;
        (*b).open_page = page;
        (*b).file_stamp = stamp;
    }
    let mut selected_keys: u64 = 0u64;
    if index == P_LAYERS || index == P_PROPERTIES || (asset_panel(index) as i32) != 0 {
        {
            let mut j: i32 = 0;
            while j < selection_count() {
                {
                    let o: *mut Json = selected_at(j);
                    selected_keys = json_stamp(selected_keys, get(o, c"id".as_ptr().cast_mut()));
                    if (*id(o)) == 0 {
                        selected_keys ^= (o as usize) as u64;
                    }
                }
                j += 1;
            }
        }
    }
    let selection: bool = !(strcmp(&raw mut (*b).active_item as *mut i8, id(app().sel.get())) == 0)
        || selected_keys != (*b).selection_stamp;
    (*b).selection_stamp = selected_keys;
    let mut tools: bool = app().tool.get() != (*b).tool || app().variant.get() != (*b).variant;
    if index == P_PROPERTIES {
        let mut stamp: u64 = json_stamp(0u64, app().tool_options.get());
        if app().edit_mode.get() == LAYER_PAINT {
            stamp ^= LAYER_PAINT as u64;
            {
                let mut c: *mut u8 = (app().picked_layer.as_ptr().cast::<i8>()) as *mut u8;
                while (*c) != 0 {
                    stamp = stamp * (31u32 as u64) + (*c as u64);
                    c = c.add(1);
                }
            }
        }
        if app().tool.get() == PLACE {
            stamp = json_stamp(stamp, get(app().item.get(), c"id".as_ptr().cast_mut()));
        }
        if opening_tool() {
            stamp = json_stamp(stamp, get(app().style.get(), c"id".as_ptr().cast_mut()));
        }
        if app().tool.get() == STAIR {
            stamp ^= (app().stair_kind.get() * 2 + (app().stair_down.get() as i32)) as u64;
        }
        if app().tool.get() == WIRE {
            stamp ^= ((app().wire_first.get() as usize) ^ ((app().wire_star.get() as u64) as usize))
                as u64;
        }
        if app().tool.get() == PAINT_TOOL {
            stamp = json_stamp(
                stamp,
                get(app().prefs.get(), c"materials".as_ptr().cast_mut()),
            );
        }
        {
            let place = &raw mut tools;
            *place = ((*place as i32) | ((stamp != (*b).tool_stamp) as i32)) != 0;
            *place
        };
        (*b).tool_stamp = stamp;
    }
    (*b).revision = rev;
    (*b).level = app().level.get();
    (*b).view = view;
    (*b).tool = app().tool.get();
    (*b).variant = app().variant.get();
    snprintf(
        &raw mut (*b).active_item as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s".as_ptr().cast_mut(),
        id(app().sel.get()),
    );
    if !(*b).child_list.is_null()
        && (*(&raw mut (*b).query as *mut u16)) == 0
        && !model
        && !(*b).rows.is_null()
        && !changed0
        && !tools
        && palette_current() == (*b).child_family
    {
        palette_update(b);
        return;
    }
    if !(*b).strip.is_null() {
        let f: *mut FinishStrip = (*b).strip;
        if model {
            clear_swatches(f);
            drop((*f).uses);
            (*f).uses = null_mut::<Json>();
        }
        update_strip(
            b,
            (model as i32) != 0 || (changed0 as i32) != 0 || (tools as i32) != 0,
        );
        if ((*f).used as i32) != 0 && ((model as i32) != 0 || (changed0 as i32) != 0) {
            populate(b);
            return;
        }
        if model {
            InvalidateRect((*b).tree, null_mut::<tagRECT>(), 0);
        }
    }
    if !model
        && !changed0
        && !((selection as i32) != 0
            && (index == P_PROPERTIES || index == P_LAYERS || (asset_panel(index) as i32) != 0))
        && !((tools as i32) != 0
            && (index == P_PALETTE || index == P_PROPERTIES || index == P_BROWSER))
    {
        return;
    }
    if !(*b).layer_grid.is_null() && !flag(app().prefs.get(), c"layersTree".as_ptr().cast_mut()) {
        refresh_layer_panel((*b).layer_grid);
        return;
    }
    if (asset_panel(index) as i32) != 0
        && !(*b).rows.is_null()
        && catalog_stamp(b) == (*b).catalog_stamp
    {
        if (selection as i32) != 0 || (changed0 as i32) != 0 || (model as i32) != 0 {
            preview_selection(b);
        } else if !(*b).catalog.is_null() && (tools as i32) != 0 {
            catalog_buttons(
                b,
                SendMessageW((*(*b).catalog).list, (4096 + 4) as u32, 0u64, 0i64) as i32,
            );
        }
        return;
    }
    populate(b);
}

#[no_mangle]
pub unsafe extern "C" fn browser_reveal(index: i32, key: *mut i8) {
    if index < 0 || index >= PANEL_COUNT {
        return;
    }
    let Some(owner) = panel(index) else {
        return;
    };
    let b = owner.state.as_ptr();
    if (*b).host.is_null() {
        return;
    }
    let mut path: [i8; 1024] = [0; 1024];
    snprintf(
        &raw mut path as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        if !key.is_null() {
            key
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    (*b).filling = true;
    KillTimer((*b).host, 1u64);
    SetWindowTextW((*b).search, wide_ptr!(""));
    (*b).favorites = false;
    if index == P_WALK {
        (*b).show_preview = true;
    }
    if asset_panel(index) {
        snprintf(
            &raw mut (*b).filter_path as *mut i8,
            size_of::<[i8; 1024]>(),
            c"%s".as_ptr().cast_mut(),
            &raw mut path as *mut i8,
        );
    }
    if !(*b).catalog.is_null() {
        let c: *mut CatalogPane = (*b).catalog;
        drop((*c).terms_list);
        (*c).terms_list = node(ARRAY);
        (*c).forced = (*(&raw mut path as *mut i8) as i32) != 0;
        (*c).results = true;
        (*b).selected[0] = 0 as i8;
        (*b).filling = false;
        if (*c).items.is_null() {
            populate(b);
        } else {
            catalog_navigate(b);
        }
        catalog_save_expansion(b);
        return;
    }
    snprintf(
        &raw mut (*b).selected as *mut i8,
        size_of::<[i8; 1024]>(),
        c"%s".as_ptr().cast_mut(),
        &raw mut path as *mut i8,
    );
    (*b).filling = false;
    populate(b);
    if (*(&raw mut path as *mut i8)) != 0 {
        let r: *mut Json = find_id((*b).rows, &raw mut path as *mut i8);
        if !r.is_null() {
            let h: *mut c_void = handle_of(b, r);
            (SendMessageW((*b).tree, (4352 + 2) as u32, 2u64, h as i64) as i32);
            (SendMessageW((*b).tree, (4352 + 20) as u32, 0u64, h as i64) as i32);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn browser_input(m: *mut tagMSG) -> bool {
    if (*m).hwnd.is_null() || (*m).message != 256u32 {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < PANEL_COUNT {
            {
                let Some(owner) = panel(i) else {
                    i += 1;
                    continue 'cycle1;
                };
                let b = owner.state.as_ptr();
                if (*b).host.is_null() || !(*b).visible || IsChild((*b).host, (*m).hwnd) == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ctrl: bool = ((GetKeyState(17) as i32) < 0);
                let shift: bool = ((GetKeyState(16) as i32) < 0);
                if view_shortcut(
                    (*m).wParam as i32,
                    ctrl,
                    shift,
                    ((GetKeyState(18) as i32) < 0),
                ) {
                    return true;
                }
                if !(*b).value.is_null() && ((*m).hwnd == (*b).value || (*m).hwnd == (*b).option) {
                    if (*m).hwnd == (*b).option
                        && ((SendMessageW((*b).option, 343u32, 0u64, 0i64) as u32) as i32) != 0
                    {
                        TranslateMessage(m);
                        DispatchMessageW(m);
                        return true;
                    }
                    if (*m).wParam == 27u64 {
                        property_load(b, property_item(b, current_row(b)));
                        SetFocus((*b).tree);
                        return true;
                    }
                    if (*m).wParam == 13u64 {
                        property_apply(b);
                        return true;
                    }
                    if (*m).hwnd == (*b).value && (ctrl as i32) != 0 && (*m).wParam == 65u64 {
                        SendMessageW((*m).hwnd, 177u32, 0u64, -1i32 as i64);
                        return true;
                    }
                }
                if !(*b).layer_grid.is_null() && (layer_panel_key((*b).layer_grid, m) as i32) != 0 {
                    return true;
                }
                if i == P_HISTORY
                    && (*m).hwnd == (*b).tree
                    && ((*m).wParam == 38u64 || (*m).wParam == 40u64)
                {
                    dispatch_browser(if (*m).wParam == 38u64 { UNDO } else { REDO });
                    return true;
                }
                if !(*b).catalog.is_null() && (catalog_key(b, m, ctrl, shift) as i32) != 0 {
                    return true;
                }
                if !(*b).child_list.is_null()
                    && (*m).hwnd == (*b).child_list
                    && ((*m).wParam == 13u64 || (*m).wParam == 32u64)
                {
                    if (((*m).lParam & ((1 << 30) as i64)) == 0) {
                        palette_activate(
                            b,
                            (SendMessageW(
                                (*m).hwnd,
                                (4096 + 12) as u32,
                                -1i32 as u64,
                                (((((((1u64 & 65535u64) as u16) as u32)
                                    | ((((0u64 & 65535u64) as u16) as u32) << 16))
                                    as i32) as u32) as i64),
                            ) as i32),
                            (ctrl as i32) != 0 || (shift as i32) != 0,
                        );
                    }
                    return true;
                }
                if (*m).wParam == 27u64 {
                    if (*m).hwnd == (*b).search && GetWindowTextLengthW((*b).search) != 0 {
                        SetWindowTextW((*b).search, wide_ptr!(""));
                    } else {
                        SetFocus(if !workspace_active().is_null() {
                            workspace_active()
                        } else {
                            (if app().view.get() == PLAN_VIEW {
                                app().canvas.get()
                            } else {
                                app().gl.get()
                            })
                        });
                    }
                    return true;
                }
                if (*m).wParam == 13u64 && (*m).hwnd == (*b).search {
                    KillTimer((*b).host, 1u64);
                    if ((asset_panel(i) as i32) != 0
                        && GetWindowTextLengthW((*b).search) < 512 - 3
                        && !shift)
                    {
                        SendMessageW((*b).search, 177u32, -1i32 as u64, -1i32 as i64);
                        SendMessageW((*b).search, 194u32, 1u64, wide_ptr!("; ") as i64);
                    } else {
                        SetFocus(
                            if !(*b).child_list.is_null() && GetWindowTextLengthW((*b).search) == 0
                            {
                                (*b).child_list
                            } else {
                                (*b).tree
                            },
                        );
                    }
                    populate(b);
                    return true;
                }
                if (*m).wParam == 9u64 && !ctrl {
                    SetFocus(GetNextDlgTabItem((*b).host, (*m).hwnd, shift as i32));
                    return true;
                }
                if (*m).wParam == 116u64 {
                    populate(b);
                    return true;
                }
                if (ctrl as i32) != 0 && (*m).wParam == 70u64 {
                    SetFocus((*b).search);
                    SendMessageW((*b).search, 177u32, 0u64, -1i32 as i64);
                    return true;
                }
                if (ctrl as i32) != 0 && (*m).wParam == 83u64 {
                    dispatch_browser(if (shift as i32) != 0 {
                        SAVE_AS
                    } else {
                        SAVE_PLAN
                    });
                    return true;
                }
                if (*m).hwnd == (*b).tree && (*m).wParam == 13u64 {
                    activate(
                        b,
                        row_of(
                            b,
                            (SendMessageW(
                                (*b).tree,
                                (4352 + 10) as u32,
                                9u64,
                                (null_mut::<c_void>() as i64),
                            ) as *mut c_void),
                        ),
                    );
                    return true;
                }
                if (*m).hwnd == (*b).tree
                    && !ctrl
                    && !shift
                    && (i == P_PROJECT || i == P_CAMERAS)
                    && ((*m).wParam == 113u64 || (*m).wParam == 46u64)
                {
                    project_action(
                        b,
                        current_row(b),
                        if (*m).wParam == 113u64 {
                            PB_RENAME
                        } else {
                            PB_DELETE
                        },
                    );
                    return true;
                }
                if (*m).hwnd == (*b).search && (ctrl as i32) != 0 && (*m).wParam == 65u64 {
                    SendMessageW((*b).search, 177u32, 0u64, -1i32 as i64);
                    return true;
                }
                TranslateMessage(m);
                DispatchMessageW(m);
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn browser_dispose() {
    if CLOSING_PANELS.get() {
        return;
    }
    scoped_value(&CLOSING_PANELS, true, || {
        // Remove every callback registration before DestroyWindow can
        // reenter another panel. Outstanding callbacks retain their Rc.
        let panels = PANELS.take();
        for owner in panels.into_iter().flatten() {
            let b = owner.state.as_ptr();
            (*b).filling = true;
            (*b).visible = false;
            let host = (*b).host;
            if !host.is_null() {
                KillTimer(host, 1);
                KillTimer(host, 2);
                (*b).playing = false;
                DestroyWindow(host);
                (*b).host = null_mut();
            }
        }
    });
}
