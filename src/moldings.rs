use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Piece {
    pub a: V,
    pub b: V,
    pub n: V,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Runs {
    pub piece: *mut Piece,
    pub count: i32,
    pub capacity: i32,
    pub gap: *mut Range1,
    pub ng: i32,
    pub cap: i32,
    pub length: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Section {
    pub outline: [V; 64],
    pub n: i32,
    pub bottom: f64,
    pub top: f64,
    pub z: f64,
    pub profile: *mut Json,
}
static mut types: [*mut i8; 3] = unsafe {
    [
        c"base".as_ptr().cast_mut(),
        c"chair".as_ptr().cast_mut(),
        c"crown".as_ptr().cast_mut(),
    ]
};
static mut slots: [*mut i8; 3] = unsafe {
    [
        c"base-molding".as_ptr().cast_mut(),
        c"chair-rail".as_ptr().cast_mut(),
        c"crown-molding".as_ptr().cast_mut(),
    ]
};
static mut names: [*mut i8; 3] = unsafe {
    [
        c"Base Molding".as_ptr().cast_mut(),
        c"Chair Rail".as_ptr().cast_mut(),
        c"Crown Molding".as_ptr().cast_mut(),
    ]
};
unsafe fn kind_index(item: *mut Json) -> i32 {
    return if (is(
        item,
        c"type".as_ptr().cast_mut(),
        c"crown".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        2
    } else {
        (if (is(
            item,
            c"type".as_ptr().cast_mut(),
            c"chair".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            1
        } else {
            0
        })
    };
}

unsafe fn trim_data(lib: Library) -> *mut Json {
    return get(lib.data, c"trim".as_ptr().cast_mut());
}

unsafe fn profile_by_id(lib: Library, key: *mut i8) -> *mut Json {
    return find_id(get(trim_data(lib), c"profiles".as_ptr().cast_mut()), key);
}

unsafe fn preferences(lib: Library, p: *mut Json) -> *mut Json {
    let mut d: *mut Json = copy(get(trim_data(lib), c"defaults".as_ptr().cast_mut()));
    if d.is_null() {
        d = node(OBJECT);
    }
    merge_fields(d, get(settings(p), c"moldings".as_ptr().cast_mut()));
    return d;
}

unsafe fn profile_item(pr: *mut Json, kind: i32, height: f64, offset: f64) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    setstr(o, c"profile".as_ptr().cast_mut(), id(pr));
    setstr(
        o,
        c"type".as_ptr().cast_mut(),
        *(&raw mut types as *mut *mut i8).offset(kind as isize),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        if height > 0.0f64 {
            height
        } else {
            num(pr, c"size".as_ptr().cast_mut())
        },
    );
    setnum(o, c"vOffset".as_ptr().cast_mut(), offset);
    return o;
}

unsafe fn valid_moldings(lib: Library, p: *mut Json, items: *mut Json) -> *mut Json {
    let out: *mut Json = node(ARRAY);
    let mut fallback: [*mut i8; 3] = [
        c"base-colonial".as_ptr().cast_mut(),
        c"chair-rail".as_ptr().cast_mut(),
        c"crown-classic".as_ptr().cast_mut(),
    ];
    let chair: f64 = number(
        get(settings(p), c"moldings".as_ptr().cast_mut()),
        c"chairRailHeight".as_ptr().cast_mut(),
        34.0f64,
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let item: *mut Json = at(items, i);
                if (*item).kind != OBJECT {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let k: i32 = kind_index(item);
                let mut pr: *mut Json =
                    profile_by_id(lib, text(item, c"profile".as_ptr().cast_mut()));
                if pr.is_null() {
                    pr =
                        profile_by_id(lib, *(&raw mut fallback as *mut *mut i8).offset(k as isize));
                }
                if pr.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let row: *mut Json = profile_item(
                    pr,
                    k,
                    num(item, c"height".as_ptr().cast_mut()),
                    number(
                        item,
                        c"vOffset".as_ptr().cast_mut(),
                        if k == 1 { chair } else { 0.0f64 },
                    ),
                );
                if num(item, c"width".as_ptr().cast_mut()) > 0.0f64 {
                    setnum(
                        row,
                        c"width".as_ptr().cast_mut(),
                        num(item, c"width".as_ptr().cast_mut()),
                    );
                }
                if num(item, c"hOffset".as_ptr().cast_mut()) != 0.0f64 {
                    setnum(
                        row,
                        c"hOffset".as_ptr().cast_mut(),
                        num(item, c"hOffset".as_ptr().cast_mut()),
                    );
                }
                push(out, row);
            }
            i += 1;
        }
    }
    return out;
}

unsafe fn type_moldings(lib: Library, p: *mut Json, room: *mut Json) -> *mut Json {
    let mut key: *mut i8 = text(room, c"type".as_ptr().cast_mut());
    if (*key) == 0 {
        key = c"unspecified".as_ptr().cast_mut();
    }
    let mut type_: *mut Json = find_id(get(lib.data, c"rooms".as_ptr().cast_mut()), key);
    let edit: *mut Json = get(get(p, c"roomTypeEdits".as_ptr().cast_mut()), key);
    if type_.is_null() && (*text(edit, c"from".as_ptr().cast_mut()) as i32) != 0 {
        type_ = find_id(
            get(lib.data, c"rooms".as_ptr().cast_mut()),
            text(edit, c"from".as_ptr().cast_mut()),
        );
    }
    let custom: *mut Json = get(edit, c"moldings".as_ptr().cast_mut());
    if !custom.is_null() && (*custom).kind == ARRAY {
        return valid_moldings(lib, p, custom);
    }
    let kind: *mut i8 = room_kind(lib, p, room);
    let mut trim: *mut i8 = text(edit, c"trim".as_ptr().cast_mut());
    if (*trim) == 0 {
        trim = text(type_, c"trim".as_ptr().cast_mut());
    }
    if strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0 {
        trim = c"none".as_ptr().cast_mut();
    } else if strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0 {
        trim = c"crown-only".as_ptr().cast_mut();
    } else if type_.is_null() || !is(type_, c"kind".as_ptr().cast_mut(), kind) {
        if !(strcmp(kind, c"interior".as_ptr().cast_mut()) == 0) {
            trim = c"none".as_ptr().cast_mut();
        } else if (*trim) == 0 || strcmp(trim, c"none".as_ptr().cast_mut()) == 0 {
            trim = c"standard".as_ptr().cast_mut();
        }
    } else if (*trim) == 0 {
        trim = if strcmp(kind, c"interior".as_ptr().cast_mut()) == 0 {
            c"standard".as_ptr().cast_mut()
        } else {
            c"none".as_ptr().cast_mut()
        };
    }
    let formal: bool = strcmp(trim, c"formal".as_ptr().cast_mut()) == 0;
    let standard: bool = strcmp(trim, c"standard".as_ptr().cast_mut()) == 0;
    let dining: bool = option(
        edit,
        c"chairRail".as_ptr().cast_mut(),
        flag(type_, c"chairRail".as_ptr().cast_mut()),
    );
    let d: *mut Json = preferences(lib, p);
    let out: *mut Json = node(ARRAY);
    let mut active: [bool; 3] = [
        (formal as i32) != 0
            || (standard as i32) != 0
            || strcmp(trim, c"utility".as_ptr().cast_mut()) == 0,
        (formal as i32) != 0
            && ((is(
                d,
                c"chairRailIn".as_ptr().cast_mut(),
                c"formal".as_ptr().cast_mut(),
            ) as i32)
                != 0
                || ((is(
                    d,
                    c"chairRailIn".as_ptr().cast_mut(),
                    c"dining".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (dining as i32) != 0)),
        (((formal as i32) != 0 || strcmp(trim, c"crown-only".as_ptr().cast_mut()) == 0)
            && !is(
                d,
                c"crownIn".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ))
            || ((standard as i32) != 0
                && (is(
                    d,
                    c"crownIn".as_ptr().cast_mut(),
                    c"all".as_ptr().cast_mut(),
                ) as i32)
                    != 0),
    ];
    let mut keys: [*mut i8; 3] = [
        c"baseProfile".as_ptr().cast_mut(),
        c"chairRailProfile".as_ptr().cast_mut(),
        c"crownProfile".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        'cycle1: while k < 3 {
            {
                if !(*(&raw mut active as *mut bool).offset(k as isize)) {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let pr: *mut Json = profile_by_id(
                    lib,
                    text(d, *(&raw mut keys as *mut *mut i8).offset(k as isize)),
                );
                if pr.is_null() {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let h: f64 = if k == 1 {
                    num(pr, c"size".as_ptr().cast_mut())
                } else {
                    num(
                        d,
                        if k == 2 {
                            c"crownHeight".as_ptr().cast_mut()
                        } else {
                            c"baseHeight".as_ptr().cast_mut()
                        },
                    )
                };
                let item: *mut Json = profile_item(
                    pr,
                    k,
                    h,
                    if k == 1 {
                        num(d, c"chairRailHeight".as_ptr().cast_mut())
                    } else {
                        0.0f64
                    },
                );
                if k == 0 && num(d, c"baseWidth".as_ptr().cast_mut()) > 0.0f64 {
                    setnum(
                        item,
                        c"width".as_ptr().cast_mut(),
                        num(d, c"baseWidth".as_ptr().cast_mut()),
                    );
                }
                push(out, item);
            }
            k += 1;
        }
    }
    drop(d);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn room_moldings(lib: Library, p: *mut Json, room: *mut Json) -> *mut Json {
    let own: *mut Json = get(room, c"moldingList".as_ptr().cast_mut());
    if !own.is_null() && (*own).kind == ARRAY {
        return valid_moldings(lib, p, own);
    }
    if (flag(room, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
        && (is(
            room,
            c"name".as_ptr().cast_mut(),
            c"Garage Slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && get(room, c"moldings".as_ptr().cast_mut()).is_null()
    {
        return node(ARRAY);
    }
    let defaults: *mut Json = type_moldings(lib, p, room);
    let old: *mut Json = get(room, c"moldings".as_ptr().cast_mut());
    if old.is_null() || (*old).kind != OBJECT {
        return defaults;
    }
    let mut legacy: [*mut i8; 3] = [
        c"base".as_ptr().cast_mut(),
        c"chairRail".as_ptr().cast_mut(),
        c"crown".as_ptr().cast_mut(),
    ];
    let out: *mut Json = node(ARRAY);
    {
        let mut k: i32 = 0;
        'cycle1: while k < 3 {
            {
                let spec: *mut Json =
                    get(old, *(&raw mut legacy as *mut *mut i8).offset(k as isize));
                if spec.is_null() {
                    {
                        let mut i: i32 = 0;
                        while i < count(defaults) {
                            if kind_index(at(defaults, i)) == k {
                                push(out, copy(at(defaults, i)));
                            }
                            i += 1;
                        }
                    }
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let pr: *mut Json = profile_by_id(lib, text(spec, c"profile".as_ptr().cast_mut()));
                if pr.is_null() {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let mut h: f64 = num(spec, c"height".as_ptr().cast_mut());
                if k == 1 && h == 0.0f64 {
                    h = number(
                        get(settings(p), c"moldings".as_ptr().cast_mut()),
                        c"chairRailHeight".as_ptr().cast_mut(),
                        34.0f64,
                    );
                }
                push(
                    out,
                    profile_item(
                        pr,
                        k,
                        if k == 1 {
                            num(pr, c"size".as_ptr().cast_mut())
                        } else {
                            h
                        },
                        if k == 1 { h } else { 0.0f64 },
                    ),
                );
            }
            k += 1;
        }
    }
    drop(defaults);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn migrate_molding_lists(p: *mut Json) {
    let rooms: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let lines: *mut Json = get(p, c"moldingPolylines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(rooms) {
            {
                let tag: *mut Json = at(rooms, i);
                if !get(tag, c"moldings".as_ptr().cast_mut()).is_null()
                    && get(tag, c"moldingList".as_ptr().cast_mut()).is_null()
                {
                    put(
                        tag,
                        c"moldingList".as_ptr().cast_mut(),
                        room_moldings(app.lib, p, tag),
                    );
                }
                unset(tag, c"moldings".as_ptr().cast_mut());
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                if !get(o, c"items".as_ptr().cast_mut()).is_null() {
                    put(
                        o,
                        c"items".as_ptr().cast_mut(),
                        valid_moldings(app.lib, p, get(o, c"items".as_ptr().cast_mut())),
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn trim_wall(w: *mut Json) -> bool {
    return !w.is_null()
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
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
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        );
}

unsafe fn add_piece(r: *mut Runs, a: V, b: V, n: V) {
    let len: f64 = dist(a, b);
    if len < 0.001f64 || (*r).count >= 65536 {
        return;
    }
    if (*r).count >= (*r).capacity {
        (*r).capacity = if (*r).capacity != 0 {
            (2 * (*r).capacity)
        } else {
            16
        };
        (*r).piece = (resize(
            (*r).piece as *mut c_void,
            (((*r).capacity as usize) * size_of::<Piece>()),
        ) as *mut Piece);
    }
    (*(*r).piece.offset({
        let place = &raw mut (*r).count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Piece { a: a, b: b, n: n };
    (*r).length += len;
}

unsafe fn gap(r: *mut Runs, mut a: f64, mut b: f64, len: f64) {
    a = fmax(0.0f64, a);
    b = fmin(len, b);
    if b <= a || (*r).ng >= 65536 {
        return;
    }
    if (*r).ng >= (*r).cap {
        (*r).cap = if (*r).cap != 0 { (2 * (*r).cap) } else { 8 };
        (*r).gap = (resize(
            (*r).gap as *mut c_void,
            (((*r).cap as usize) * size_of::<Range1>()),
        ) as *mut Range1);
    }
    (*(*r).gap.offset({
        let place = &raw mut (*r).ng;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Range1 { lo: a, hi: b };
}

unsafe extern "C" fn gap_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let d: f64 = (*(a as *mut Range1)).lo - (*(b as *mut Range1)).lo;
    return (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32));
}

unsafe fn blocks_trim(s: *mut Scene, o: *mut Json) -> bool {
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    if !get(props, c"suppressRoomMoldings".as_ptr().cast_mut()).is_null() {
        return flag(props, c"suppressRoomMoldings".as_ptr().cast_mut());
    }
    let def: *mut Json = definition((*s).lib, o);
    let c: *mut i8 = text(def, c"category".as_ptr().cast_mut());
    if _strnicmp(c, c"cabinets".as_ptr().cast_mut(), 8usize) != 0
        || !strstr(c, c"Wall".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Upper".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    return !strstr(c, c"Base".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Full".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Tall".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Pantry".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Vanit".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Bath".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Island".as_ptr().cast_mut()).is_null()
        || !strstr(c, c"Utility".as_ptr().cast_mut()).is_null();
}

unsafe fn wall_piece(
    s: *mut Scene,
    r: *mut Runs,
    a: V,
    b: V,
    e: Stretch,
    bottom: f64,
    top: f64,
    end: bool,
) {
    let w: *mut Json = e.wall;
    let len: f64 = dist(a, b);
    let s0: f64 = dist(pt(w, c"a".as_ptr().cast_mut()), e.a);
    let s1: f64 = dist(pt(w, c"a".as_ptr().cast_mut()), e.b);
    if len < 0.75f64 || !trim_wall(w) || fmin(wall_top(w, s0), wall_top(w, s1)) < top - 0.01f64 {
        return;
    }
    let u: V = unit(sub(b, a));
    let n: V = perp(u);
    (*r).ng = 0;
    if !end {
        let ops: *mut Json = get((*s).plan, c"openings".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(ops) {
                {
                    let o: *mut Json = at(ops, i);
                    if !is(o, c"wallId".as_ptr().cast_mut(), id(w)) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let off: f64 = num(o, c"offset".as_ptr().cast_mut());
                    let sill: f64 = num(o, c"sill".as_ptr().cast_mut());
                    if off < s0 - 0.5f64 || off > s1 + 0.5f64 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let case0: *mut Json = get(o, c"casing".as_ptr().cast_mut());
                    let casing: f64 = if (option(case0, c"interior".as_ptr().cast_mut(), true)
                        as i32)
                        != 0
                        && !is(
                            case0,
                            c"style".as_ptr().cast_mut(),
                            c"none".as_ptr().cast_mut(),
                        ) {
                        number(case0, c"width".as_ptr().cast_mut(), 3.5f64)
                    } else {
                        0.0f64
                    };
                    if (sill + num(o, c"height".as_ptr().cast_mut()) + casing <= bottom + 1e-06f64
                        || (if (is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"window".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            (sill - casing)
                        } else {
                            0.0f64
                        }) >= top - 1e-06f64)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let x: f64 = dot(sub(along(w, off), a), u);
                    let h: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64 + casing;
                    gap(r, x - h, x + h, len);
                }
                i += 1;
            }
        }
        let objects: *mut Json = get((*s).plan, c"objects".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(objects) {
                {
                    let o: *mut Json = at(objects, i);
                    let elev: f64 = num(o, c"elevation".as_ptr().cast_mut());
                    if !is(o, c"levelId".as_ptr().cast_mut(), id((*s).level))
                        || elev >= top - 1e-06f64
                        || elev + num(o, c"height".as_ptr().cast_mut()) <= bottom + 1e-06f64
                        || !blocks_trim(s, o)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let mut q: [V; 4] = [zeroed::<V>(); 4];
                    footprint(
                        xy(o),
                        num(o, c"rotation".as_ptr().cast_mut()),
                        num(o, c"width".as_ptr().cast_mut()),
                        num(o, c"depth".as_ptr().cast_mut()),
                        &raw mut q as *mut V,
                    );
                    let mut local: Bounds = zeroed::<Bounds>();
                    {
                        let mut j: i32 = 0;
                        while j < 4 {
                            include(
                                &raw mut local,
                                v(
                                    dot(sub(*(&raw mut q as *mut V).offset(j as isize), a), u),
                                    dot(sub(*(&raw mut q as *mut V).offset(j as isize), a), n),
                                ),
                            );
                            j += 1;
                        }
                    }
                    if local.lo.y <= 3.0f64 && local.hi.y >= 0.5f64 {
                        gap(r, local.lo.x, local.hi.x, len);
                    }
                }
                i += 1;
            }
        }
    }
    if (*r).ng > 1 {
        qsort(
            (*r).gap as *mut c_void,
            (*r).ng as usize,
            size_of::<Range1>(),
            gap_order as *mut c_void,
        );
    }
    let mut from: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i <= (*r).ng {
            {
                let to: f64 = if i == (*r).ng {
                    len
                } else {
                    (*(*r).gap.offset(i as isize)).lo
                };
                if to - from >= 0.75f64 {
                    add_piece(r, add(a, mul(u, from)), add(a, mul(u, to)), n);
                }
                if i < (*r).ng {
                    from = fmax(from, (*(*r).gap.offset(i as isize)).hi);
                }
            }
            i += 1;
        }
    }
}

unsafe fn release_runs(runs: *mut Runs) {
    free((*runs).piece as *mut c_void);
    free((*runs).gap as *mut c_void);
}

unsafe fn joined(f: *mut Faces, except: i32, p: V) -> bool {
    {
        let mut k: i32 = 0;
        while k < (*f).edges {
            if k != except {
                let other: Stretch = *(*f).edge.offset(k as isize);
                if dist(p, other.a) < 0.05f64 || dist(p, other.b) < 0.05f64 {
                    return true;
                }
            }
            k += 1;
        }
    }
    return false;
}

/* Offset the two faces independently at a T in a free-standing partition. */

unsafe fn inner_end(f: *mut Faces, index: i32, point0: V, inward: V, h: f64) -> V {
    let q: V = add(point0, mul(perp(inward), h));
    let mut end: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            if i != index {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let mut d: V = zeroed::<V>();
                if dist(point0, e.a) < 0.05f64 {
                    d = unit(sub(e.b, e.a));
                } else if dist(point0, e.b) < 0.05f64 {
                    d = unit(sub(e.a, e.b));
                } else {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let across: f64 =
                    (cross(inward, d) * ((if h < 0.0f64 { (-1i32) } else { 1 }) as f64));
                if !trim_wall(e.wall) || across < 0.0001f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let stop: f64 = (dot(inward, d) * fabs(h)
                    + num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64)
                    / across;
                if stop > 0.0f64
                    && stop < 12.0f64 * fmax(h, num(e.wall, c"thickness".as_ptr().cast_mut()))
                {
                    end = fmax(end, stop);
                }
            }
            i += 1;
        }
    }
    return add(q, mul(inward, end));
}

// A free-standing partition can have trim on both sides and on its ends.
// Group its wall stretches once per floor. Prepending in reverse preserves
// the drawing order for joined profiles, nested rooms and angled partitions.

unsafe fn interior_edges(f: *mut Faces) -> *mut i32 {
    if (*f).n < 2 || (*f).edges == 0 {
        return null_mut::<i32>();
    }
    let heads: *mut i32 = (resize(
        null_mut::<c_void>(),
        ((((*f).n as usize) + ((*f).edges as usize)) * size_of::<i32>()),
    ) as *mut i32);
    {
        let mut i: i32 = 0;
        while i < (*f).n {
            (*heads.offset(i as isize)) = -1i32;
            i += 1;
        }
    }
    {
        let mut i: i32 = (*f).edges - 1;
        'cycle2: while i >= 0 {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                if !trim_wall(e.wall) {
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                let room: i32 = room_at(f, mul(add(e.a, e.b), 0.5f64));
                if room < 0 {
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                (*heads.offset(((*f).n + i) as isize)) = *heads.offset(room as isize);
                (*heads.offset(room as isize)) = i;
            }
            i -= 1;
        }
    }
    return heads;
}

unsafe fn room_runs(s: *mut Scene, bottom: f64, top: f64, interior: *mut i32) -> Runs {
    let mut r: Runs = zeroed::<Runs>();
    let f: *mut Faces = (*s).faces;
    if f.is_null() || (*s).room < 0 || (*s).room >= (*f).n {
        return r;
    }
    let face: Room = *(*f).room.offset((*s).room as isize);
    if face.edges.is_null() || face.n < 3 {
        return r;
    }
    let bounded: *mut bool = (calloc((*f).edges as usize, size_of::<bool>()) as *mut bool);
    if bounded.is_null() {
        return r;
    }
    {
        let mut i: i32 = 0;
        while i < face.n {
            {
                let j: i32 = (i + 1) % face.n;
                let half: i32 = *face.edges.offset(i as isize);
                let idx: i32 = half / 2;
                let e: Stretch = *(*f).edge.offset(idx as isize);
                (*bounded.offset(idx as isize)) = true;
                let free_start: bool =
                    (*face.edges.offset((((i + face.n) - 1) % face.n) as isize)) == (half ^ 1);
                let mut a: V = *face.p.offset(i as isize);
                let b: V = *face.p.offset(j as isize);
                let u: V = unit(if (half & 1) != 0 {
                    sub(e.a, e.b)
                } else {
                    sub(e.b, e.a)
                });
                if free_start {
                    a = add(
                        if (half & 1) != 0 { e.b } else { e.a },
                        mul(
                            perp(u),
                            num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                        ),
                    );
                }
                wall_piece(s, &raw mut r, a, b, e, bottom, top, false);
                if (*face.edges.offset(j as isize)) == (half ^ 1) {
                    wall_piece(
                        s,
                        &raw mut r,
                        b,
                        sub(
                            b,
                            mul(perp(u), num(e.wall, c"thickness".as_ptr().cast_mut())),
                        ),
                        e,
                        bottom,
                        top,
                        true,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = if !interior.is_null() {
            (*interior.offset((*s).room as isize))
        } else {
            0
        };
        'cycle2: while i >= 0 && i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                if (*bounded.offset(i as isize) as i32) != 0
                    || (interior.is_null()
                        && (!trim_wall(e.wall)
                            || room_at(f, mul(add(e.a, e.b), 0.5f64)) != (*s).room))
                {
                    {
                        i = if !interior.is_null() {
                            (*interior.offset(((*f).n + i) as isize))
                        } else {
                            (i + 1)
                        };
                        continue 'cycle2;
                    }
                }
                let u: V = unit(sub(e.b, e.a));
                let back: V = mul(u, -1i32 as f64);
                let h: f64 = num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                let mut q: [V; 4] = [
                    inner_end(f, i, e.a, u, h),
                    inner_end(f, i, e.b, back, -h),
                    inner_end(f, i, e.b, back, h),
                    inner_end(f, i, e.a, u, -h),
                ];
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < 4 {
                        {
                            let cap: bool = (k & 1) != 0;
                            if (cap as i32) != 0
                                && (joined(f, i, if k == 1 { e.b } else { e.a }) as i32) != 0
                            {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = *(&raw mut q as *mut V).offset(k as isize);
                            let b: V = *(&raw mut q as *mut V).offset(((k + 1) % 4) as isize);
                            let probe: V =
                                add(mul(add(a, b), 0.5f64), mul(perp(unit(sub(b, a))), 2.0f64));
                            if room_at(f, probe) == (*s).room {
                                wall_piece(s, &raw mut r, a, b, e, bottom, top, cap);
                            }
                        }
                        k += 1;
                    }
                }
            }
            i = if !interior.is_null() {
                (*interior.offset(((*f).n + i) as isize))
            } else {
                (i + 1)
            };
        }
    }
    free(bounded as *mut c_void);
    return r;
}

unsafe fn custom_runs(o: *mut Json) -> Runs {
    let mut r: Runs = zeroed::<Runs>();
    let q: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
    let side: f64 = ((if ((((closed as i32) != 0 && polygon_signed_area(q) < 0.0f64) as i32)
        != (flag(o, c"flip".as_ptr().cast_mut()) as i32))
    {
        (-1i32)
    } else {
        1
    }) as f64);
    let n: i32 = count(q);
    let skip: *mut Json = get(o, c"skip".as_ptr().cast_mut());
    let hidden: *mut bool = if count(skip) != 0 {
        edge_flags(skip, n)
    } else {
        null_mut::<bool>()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while (i < n - (if (closed as i32) != 0 { 0 } else { 1 })) {
            {
                if !hidden.is_null() && (*hidden.offset(i as isize) as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = xy(at(q, i));
                let b: V = xy(at(q, (i + 1) % n));
                add_piece(&raw mut r, a, b, mul(perp(unit(sub(b, a))), side));
            }
            i += 1;
        }
    }
    free(hidden as *mut c_void);
    return r;
}

unsafe fn band(c: *mut Json, floor_z: f64, ceiling: f64) -> Range1 {
    let a: f64 = floor_z + fmax(0.0f64, num(c, c"bottom".as_ptr().cast_mut()));
    let b: f64 = if num(c, c"height".as_ptr().cast_mut()) > 0.0f64 {
        fmin(ceiling, a + num(c, c"height".as_ptr().cast_mut()))
    } else {
        (ceiling - fmax(0.0f64, num(c, c"toCeiling".as_ptr().cast_mut())))
    };
    return Range1 { lo: a, hi: b };
}

/* A crown must fit below both ends of a sloped top. Joist layout
separately uses the height at the start of each wall stretch. */

#[no_mangle]
pub unsafe extern "C" fn room_low_ceiling(f: *mut Faces, index: i32, fallback: f64) -> f64 {
    let r: Room = *(*f).room.offset(index as isize);
    let top: f64 = num(
        get(r.tag, c"ceiling".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
    );
    if top > 12.0f64 {
        return top;
    }
    let mut height: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while !r.edges.is_null() && i < r.n {
            {
                let e: Stretch = *(*f)
                    .edge
                    .offset(((*r.edges.offset(i as isize)) / 2) as isize);
                let w: *mut Json = e.wall;
                height = fmin(
                    height,
                    fmin(
                        wall_top(w, dist(pt(w, c"a".as_ptr().cast_mut()), e.a)),
                        wall_top(w, dist(pt(w, c"a".as_ptr().cast_mut()), e.b)),
                    ),
                );
            }
            i += 1;
        }
    }
    return (if (fpclassify(2, 1, -1i32, -2i32, 0, height as f64) <= 0) {
        height
    } else {
        fallback
    });
}

unsafe fn section(s: *mut Scene, o: *mut Json, pl: *mut Json) -> Section {
    let mut x: Section = zeroed::<Section>();
    let pr: *mut Json = profile_by_id((*s).lib, text(o, c"profile".as_ptr().cast_mut()));
    let q: *mut Json = get(pr, c"pts".as_ptr().cast_mut());
    if (pr.is_null()
        || count(q) < 3
        || count(q) > ((size_of::<[V; 64]>() / size_of::<V>()) as i32)
        || num(pr, c"size".as_ptr().cast_mut()) <= 0.0f64)
    {
        return x;
    }
    let tag: *mut Json = (if !pl.is_null() {
        null_mut::<Json>()
    } else {
        (*(*(*s).faces).room.offset((*s).room as isize)).tag
    });
    let cover: *mut Json = get(tag, c"wallCoverings".as_ptr().cast_mut());
    let floor_z: f64 = if !pl.is_null() {
        num(pl, c"height".as_ptr().cast_mut())
    } else {
        room_floor_offset(tag)
    };
    let ceiling: f64 = if !pl.is_null() {
        floor_z
    } else {
        room_low_ceiling(
            (*s).faces,
            (*s).room,
            num((*s).level, c"height".as_ptr().cast_mut()),
        )
    };
    let crown: bool = is(o, c"type".as_ptr().cast_mut(), c"crown".as_ptr().cast_mut());
    let offset: f64 = number(
        o,
        c"vOffset".as_ptr().cast_mut(),
        if (is(o, c"type".as_ptr().cast_mut(), c"chair".as_ptr().cast_mut()) as i32) != 0 {
            number(
                get(settings((*s).plan), c"moldings".as_ptr().cast_mut()),
                c"chairRailHeight".as_ptr().cast_mut(),
                34.0f64,
            )
        } else {
            0.0f64
        },
    );
    x.z = if (crown as i32) != 0 {
        (ceiling - offset)
    } else {
        (floor_z + offset)
    };
    let h: f64 = number(
        o,
        c"height".as_ptr().cast_mut(),
        num(pr, c"size".as_ptr().cast_mut()),
    );
    let sy: f64 = h / num(pr, c"size".as_ptr().cast_mut());
    if h <= 0.0f64 || h > 1200.0f64 {
        return x;
    }
    let sx: f64 = if num(o, c"width".as_ptr().cast_mut()) > 0.0f64
        && num(pr, c"depth".as_ptr().cast_mut()) > 0.0f64
    {
        (num(o, c"width".as_ptr().cast_mut()) / num(pr, c"depth".as_ptr().cast_mut()))
    } else {
        (if (is(
            pr,
            c"kind".as_ptr().cast_mut(),
            c"crown".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            sy
        } else {
            1.0f64
        })
    };
    let mut lo: f64 = f64::INFINITY;
    let mut hi: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while i < count(q) {
            {
                let a: V = xy(at(q, i));
                (*(&raw mut x.outline as *mut V).offset(i as isize)) = v(a.x * sx, a.y * sy);
                lo = fmin(lo, a.y * sy);
                hi = fmax(hi, a.y * sy);
            }
            i += 1;
        }
    }
    x.bottom = x.z
        + (if (crown as i32) != 0 {
            (lo - hi)
        } else {
            0.0f64
        });
    x.top = x.z
        + (if (crown as i32) != 0 {
            0.0f64
        } else {
            (hi - lo)
        });
    if pl.is_null() && (x.bottom < floor_z - 0.01f64 || x.top > ceiling + 0.01f64) {
        return x;
    }
    let mut projection: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(cover) {
            {
                let c: *mut Json = at(cover, i);
                let y: Range1 = band(c, floor_z, ceiling);
                if y.hi > x.bottom + 0.01f64 && y.lo < x.top - 0.01f64 {
                    projection = fmax(
                        projection,
                        number(c, c"thickness".as_ptr().cast_mut(), 0.375f64),
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(q) {
            {
                (*(&raw mut x.outline as *mut V).offset(i as isize)).x +=
                    projection + num(o, c"hOffset".as_ptr().cast_mut());
                (*(&raw mut x.outline as *mut V).offset(i as isize)).y +=
                    x.z - (if (crown as i32) != 0 { hi } else { lo });
            }
            i += 1;
        }
    }
    x.n = count(q);
    x.profile = pr;
    return x;
}

#[no_mangle]
pub unsafe extern "C" fn molding_depth(path: *mut Json) -> f64 {
    let mut s: Scene = Scene {
        lib: app.lib,
        plan: plan(),
        ..zeroed()
    };
    let mut depth: f64 = 0.5f64;
    let items: *mut Json = get(path, c"items".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(items) {
            {
                let mut x: Section = section(&raw mut s, at(items, i), path);
                {
                    let mut j: i32 = 0;
                    while j < x.n {
                        depth = fmax(
                            depth,
                            (*(&raw mut x.outline as *mut V).offset(j as isize)).x,
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return clamp(depth, 0.5f64, 1200.0f64);
}

unsafe fn miter(a: V, b: V) -> V {
    let d: f64 = 1.0f64 + dot(a, b);
    return if d > 0.03f64 {
        mul(add(a, b), 1.0f64 / d)
    } else {
        b
    };
}

unsafe fn section_point(p: V, m: V, profile: V, z: f64) -> V3 {
    let q: V = add(p, mul(m, profile.x));
    return V3 {
        x: q.x,
        y: z + profile.y,
        z: q.y,
    };
}

/* Clip ears of the profile to close concave trim at a cut. The profile's
horizontal axis points away from the wall and its vertical axis points up. */

unsafe fn cap_section(s: *mut Scene, x: *mut Section, p: V, normal: V, reverse: bool, rgb: u32) {
    let mut ring: [i32; 64] = [0; 64];
    let mut n: i32 = (*x).n;
    {
        let mut i: i32 = 0;
        while i < n {
            (*(&raw mut ring as *mut i32).offset(i as isize)) = i;
            i += 1;
        }
    }
    let z: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
    'cycle2: while n > 2 {
        let mut i: i32 = 0;
        {
            i = 0;
            'cycle3: while i < n {
                {
                    let a: V = *(&raw mut (*x).outline as *mut V).offset(
                        *(&raw mut ring as *mut i32).offset((((i + n) - 1) % n) as isize) as isize,
                    );
                    let b: V = *(&raw mut (*x).outline as *mut V)
                        .offset(*(&raw mut ring as *mut i32).offset(i as isize) as isize);
                    let c: V =
                        *(&raw mut (*x).outline as *mut V)
                            .offset(*(&raw mut ring as *mut i32).offset(((i + 1) % n) as isize)
                                as isize);
                    if cross(sub(b, a), sub(c, a)) < 1e-10f64 {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let mut ear: bool = true;
                    {
                        let mut j: i32 = 2;
                        'cycle4: while j < n - 1 {
                            {
                                let q: V = *(&raw mut (*x).outline as *mut V).offset(
                                    *(&raw mut ring as *mut i32).offset(((i + j) % n) as isize)
                                        as isize,
                                );
                                if cross(sub(b, a), sub(q, a)) >= (-1e-09f64)
                                    && cross(sub(c, b), sub(q, b)) >= (-1e-09f64)
                                    && cross(sub(a, c), sub(q, c)) >= (-1e-09f64)
                                {
                                    ear = false;
                                    break 'cycle4;
                                }
                            }
                            j += 1;
                        }
                    }
                    if !ear {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let first: V3 = section_point(p, normal, a, z);
                    let mid: V3 = section_point(p, normal, b, z);
                    let last: V3 = section_point(p, normal, c, z);
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                        (*s).triangle,
                    )(
                        (*s).user,
                        first,
                        if (reverse as i32) != 0 { last } else { mid },
                        if (reverse as i32) != 0 { mid } else { last },
                        rgb,
                    );
                    memmove(
                        (&raw mut ring as *mut i32).offset(i as isize) as *mut c_void,
                        (&raw mut ring as *mut i32).offset((i + 1) as isize) as *mut c_void,
                        (((n - i - 1) as usize) * size_of::<i32>()),
                    );
                    break 'cycle3;
                }
                i += 1;
            }
        }
        if i >= n {
            break 'cycle2;
        }
        n -= 1;
    }
}

unsafe fn sweep_molding(s: *mut Scene, x: *mut Section, r: *mut Runs, rgb: u32) {
    let z: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < (*r).count {
            {
                let a: Piece = *(*r).piece.offset(i as isize);
                let prev: Piece = *(*r)
                    .piece
                    .offset((((i + (*r).count) - 1) % (*r).count) as isize);
                let next: Piece = *(*r).piece.offset(((i + 1) % (*r).count) as isize);
                let start: bool = dist(a.a, prev.b) > 0.001f64;
                let end: bool = dist(a.b, next.a) > 0.001f64;
                let ma: V = if (start as i32) != 0 {
                    a.n
                } else {
                    miter(a.n, prev.n)
                };
                let mb: V = if (end as i32) != 0 {
                    a.n
                } else {
                    miter(a.n, next.n)
                };
                let flip: bool = cross(sub(a.b, a.a), a.n) < 0.0f64;
                if start {
                    cap_section(s, x, a.a, ma, flip, rgb);
                }
                if end {
                    cap_section(s, x, a.b, mb, !flip, rgb);
                }
                {
                    let mut j: i32 = 0;
                    while j < (*x).n {
                        {
                            let b: V = *(&raw mut (*x).outline as *mut V).offset(j as isize);
                            let c: V = *(&raw mut (*x).outline as *mut V)
                                .offset(((j + 1) % (*x).n) as isize);
                            let q: V3 = section_point(a.a, ma, b, z);
                            let w: V3 = section_point(a.b, mb, b, z);
                            let e: V3 = section_point(a.b, mb, c, z);
                            let t: V3 = section_point(a.a, ma, c, z);
                            if flip {
                                model_quad(s, q, t, e, w, rgb);
                            } else {
                                model_quad(s, q, w, e, t, rgb);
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

unsafe fn trim_material(p: *mut Json, pl: *mut Json) -> *mut i8 {
    let mut m: *mut i8 = text(pl, c"material".as_ptr().cast_mut());
    if (*m) == 0 {
        m = text(
            get(settings(p), c"moldings".as_ptr().cast_mut()),
            c"material".as_ptr().cast_mut(),
        );
    }
    return if (*m as i32) != 0 {
        m
    } else {
        c"trim-white".as_ptr().cast_mut()
    };
}

unsafe fn run_with_edges(
    s: *mut Scene,
    item: *mut Json,
    index: i32,
    pl: *mut Json,
    interior: *mut i32,
) -> f64 {
    let mut x: Section = section(s, item, pl);
    if x.n == 0 {
        return 0.0f64;
    }
    let mut r: Runs = if !pl.is_null() {
        custom_runs(pl)
    } else {
        room_runs(s, x.bottom, x.top, interior)
    };
    if r.count != 0 && !(*s).triangle.is_null() {
        let owner: *mut Json = if !pl.is_null() {
            pl
        } else {
            (*(*(*s).faces).room.offset((*s).room as isize)).tag
        };
        let mut key: [i8; 48] = [
            109i8, 111, 108, 100, 105, 110, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        if !pl.is_null() && index > 0 {
            snprintf(
                &raw mut key as *mut i8,
                size_of::<[i8; 48]>(),
                c"molding-%d".as_ptr().cast_mut(),
                index,
            );
        }
        let prior: i32 = (*s).molding;
        (*s).molding = index + 1;
        let rgb: u32 = surface_finish(
            s,
            owner,
            if !pl.is_null() {
                (&raw mut key as *mut i8)
            } else {
                (*(&raw mut slots as *mut *mut i8).offset(kind_index(item) as isize))
            },
            trim_material((*s).plan, pl),
            16184297u32,
        );
        (*s).molding = prior;
        sweep_molding(s, &raw mut x, &raw mut r, rgb);
    }
    release_runs(&raw mut r);
    return r.length;
}

#[no_mangle]
pub unsafe extern "C" fn molding_run(
    s: *mut Scene,
    item: *mut Json,
    index: i32,
    pl: *mut Json,
) -> f64 {
    return run_with_edges(s, item, index, pl, null_mut::<i32>());
}

#[no_mangle]
pub unsafe extern "C" fn molding_model(s: *mut Scene) {
    let f: *mut Faces = (*s).faces;
    if f.is_null() || trim_data((*s).lib).is_null() {
        return;
    }
    let show: bool = visible((*s).plan, c"moldings".as_ptr().cast_mut(), true);
    let interior: *mut i32 = (if (show as i32) != 0 {
        interior_edges(f)
    } else {
        null_mut::<i32>()
    });
    {
        let mut i: i32 = 0;
        while ((show as i32) != 0 && i < (*f).n) {
            {
                let tag: *mut Json = (*(*f).room.offset(i as isize)).tag;
                (*s).room = i;
                let cover: *mut Json = get(tag, c"wallCoverings".as_ptr().cast_mut());
                let fz: f64 = room_floor_offset(tag);
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(cover) {
                        {
                            let c: *mut Json = at(cover, j);
                            let y: Range1 = band(
                                c,
                                fz,
                                room_low_ceiling(
                                    f,
                                    i,
                                    num((*s).level, c"height".as_ptr().cast_mut()),
                                ),
                            );
                            if y.hi - y.lo <= 0.05f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let t: f64 = clamp(
                                number(c, c"thickness".as_ptr().cast_mut(), 0.375f64),
                                0.01f64,
                                36.0f64,
                            );
                            let mut x: Section = Section {
                                outline: {
                                    let mut values = [zeroed::<V>(); 64];
                                    values[0] = V { x: 0.0f64, y: y.lo };
                                    values[1] = V { x: t, y: y.lo };
                                    values[2] = V { x: t, y: y.hi };
                                    values[3] = V { x: 0.0f64, y: y.hi };
                                    values
                                },
                                n: 4,
                                ..zeroed()
                            };
                            let mut runs: Runs = room_runs(s, y.lo, y.hi, interior);
                            let mut key: [i8; 48] = [
                                119i8, 97, 108, 108, 45, 99, 111, 118, 101, 114, 105, 110, 103, 0,
                                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                            ];
                            if j != 0 {
                                snprintf(
                                    &raw mut key as *mut i8,
                                    size_of::<[i8; 48]>(),
                                    c"wall-covering-%d".as_ptr().cast_mut(),
                                    j,
                                );
                            }
                            sweep_molding(
                                s,
                                &raw mut x,
                                &raw mut runs,
                                surface_finish(
                                    s,
                                    tag,
                                    &raw mut key as *mut i8,
                                    text(c, c"material".as_ptr().cast_mut()),
                                    14932937u32,
                                ),
                            );
                            release_runs(&raw mut runs);
                        }
                        j += 1;
                    }
                }
                let list: *mut Json = room_moldings((*s).lib, (*s).plan, tag);
                {
                    let mut j: i32 = 0;
                    while j < count(list) {
                        run_with_edges(s, at(list, j), j, null_mut::<Json>(), interior);
                        j += 1;
                    }
                }
                drop(list);
            }
            i += 1;
        }
    }
    free(interior as *mut c_void);
    (*s).room = -1i32;
    let lines: *mut Json = get((*s).plan, c"moldingPolylines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(lines) {
            {
                let pl: *mut Json = at(lines, i);
                if !is(pl, c"levelId".as_ptr().cast_mut(), id((*s).level))
                    || !object_visible((*s).plan, pl, c"moldings".as_ptr().cast_mut(), true)
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let items: *mut Json = get(pl, c"items".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(items) {
                        molding_run(s, at(items, j), j, pl);
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn tally(
    s: *mut Scene,
    rows: *mut Json,
    list: *mut Json,
    pl: *mut Json,
    interior: *mut i32,
) {
    let seen: *mut Json = node(OBJECT);
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(list) {
            {
                let item: *mut Json = at(list, j);
                let pr: *mut Json =
                    profile_by_id((*s).lib, text(item, c"profile".as_ptr().cast_mut()));
                if pr.is_null() {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let len: f64 = run_with_edges(s, item, j, pl, interior);
                if len <= 0.0f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let k: i32 = kind_index(item);
                let h: f64 = round(
                    number(
                        item,
                        c"height".as_ptr().cast_mut(),
                        num(pr, c"size".as_ptr().cast_mut()),
                    ) * 8.0f64,
                ) / 8.0f64;
                let mut key: [i8; 160] = [0; 160];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 160]>(),
                    c"%s|%s|%.3f".as_ptr().cast_mut(),
                    *(&raw mut types as *mut *mut i8).offset(k as isize),
                    id(pr),
                    h,
                );
                let mut row: *mut Json = find_id(rows, &raw mut key as *mut i8);
                if row.is_null() {
                    let mut label: [i8; 256] = [0; 256];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"%s   %s   %.3g in".as_ptr().cast_mut(),
                        *(&raw mut names as *mut *mut i8).offset(k as isize),
                        text(pr, c"label".as_ptr().cast_mut()),
                        h,
                    );
                    row = list_row(rows, &raw mut label as *mut i8, null_mut::<i8>());
                    setstr(row, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                    setstr(row, c"profile".as_ptr().cast_mut(), id(pr));
                    let mut code: [i8; 256] = [0; 256];
                    if fabs(h - num(pr, c"size".as_ptr().cast_mut())) > 1e-06f64 {
                        snprintf(
                            &raw mut code as *mut i8,
                            size_of::<[i8; 256]>(),
                            c"trim-%s-%.8g".as_ptr().cast_mut(),
                            id(pr),
                            h,
                        );
                    } else {
                        snprintf(
                            &raw mut code as *mut i8,
                            size_of::<[i8; 256]>(),
                            c"trim-%s".as_ptr().cast_mut(),
                            id(pr),
                        );
                    }
                    setstr(row, c"code".as_ptr().cast_mut(), &raw mut code as *mut i8);
                    setstr(
                        row,
                        c"type".as_ptr().cast_mut(),
                        *(&raw mut types as *mut *mut i8).offset(k as isize),
                    );
                    setnum(row, c"height".as_ptr().cast_mut(), h);
                    setnum(
                        row,
                        c"unitCost".as_ptr().cast_mut(),
                        num(pr, c"unitCost".as_ptr().cast_mut()),
                    );
                }
                setnum(
                    row,
                    c"length".as_ptr().cast_mut(),
                    num(row, c"length".as_ptr().cast_mut()) + len,
                );
                if get(seen, &raw mut key as *mut i8).is_null() {
                    setbool(seen, &raw mut key as *mut i8, true);
                    setnum(
                        row,
                        c"rooms".as_ptr().cast_mut(),
                        num(row, c"rooms".as_ptr().cast_mut()) + 1.0f64,
                    );
                }
            }
            j += 1;
        }
    }
    drop(seen);
}

unsafe extern "C" fn total_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Json = *(a as *mut *mut Json);
    let y: *mut Json = *(b as *mut *mut Json);
    let mut diff: i32 = kind_index(x) - kind_index(y);
    if diff == 0 {
        diff = strcmp(
            text(x, c"profile".as_ptr().cast_mut()),
            text(y, c"profile".as_ptr().cast_mut()),
        );
    }
    let d: f64 = num(x, c"height".as_ptr().cast_mut()) - num(y, c"height".as_ptr().cast_mut());
    return (if diff != 0 {
        diff
    } else {
        (((d > 0.0f64) as i32) - ((d < 0.0f64) as i32))
    });
}

#[no_mangle]
pub unsafe extern "C" fn molding_report(p: *mut Json) -> *mut Json {
    return molding_totals(p, null_mut::<i8>(), null_mut::<Json>());
}

#[no_mangle]
pub unsafe extern "C" fn molding_table(p: *mut Json) -> *mut Json {
    let rows: *mut Json = molding_report(p);
    let mut headers: [*mut i8; 7] = [
        c"Molding".as_ptr().cast_mut(),
        c"Profile".as_ptr().cast_mut(),
        c"Rooms".as_ptr().cast_mut(),
        c"Length".as_ptr().cast_mut(),
        c"Order (+10%)".as_ptr().cast_mut(),
        c"16 ft pieces".as_ptr().cast_mut(),
        c"Cost".as_ptr().cast_mut(),
    ];
    let table: *mut Json = report_table(
        c"Molding Report".as_ptr().cast_mut(),
        &raw mut headers as *mut *mut i8,
        ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32),
        2,
    );
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let o: *mut Json = at(rows, i);
                let pr: *mut Json = profile_by_id(app.lib, text(o, c"profile".as_ptr().cast_mut()));
                let line: *mut Json = push(get(table, c"rows".as_ptr().cast_mut()), node(ARRAY));
                push(
                    line,
                    string_value(*(&raw mut names as *mut *mut i8).offset(kind_index(o) as isize)),
                );
                let mut tmp: [i8; 256] = [0; 256];
                let mut size: [i8; 64] = [0; 64];
                if fabs(
                    num(o, c"height".as_ptr().cast_mut()) - num(pr, c"size".as_ptr().cast_mut()),
                ) > 1e-06f64
                {
                    plan_length(
                        &raw mut size as *mut i8,
                        num(o, c"height".as_ptr().cast_mut()),
                        p,
                    );
                    snprintf(
                        &raw mut tmp as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"%s at %s".as_ptr().cast_mut(),
                        text(pr, c"label".as_ptr().cast_mut()),
                        &raw mut size as *mut i8,
                    );
                } else {
                    snprintf(
                        &raw mut tmp as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"%s".as_ptr().cast_mut(),
                        text(pr, c"label".as_ptr().cast_mut()),
                    );
                }
                push(line, string_value(&raw mut tmp as *mut i8));
                snprintf(
                    &raw mut tmp as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%.0f".as_ptr().cast_mut(),
                    num(o, c"rooms".as_ptr().cast_mut()),
                );
                push(line, string_value(&raw mut tmp as *mut i8));
                plan_length(
                    &raw mut size as *mut i8,
                    round(num(o, c"length".as_ptr().cast_mut())),
                    p,
                );
                push(line, string_value(&raw mut size as *mut i8));
                snprintf(
                    &raw mut tmp as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%.0f lf".as_ptr().cast_mut(),
                    num(o, c"order".as_ptr().cast_mut()),
                );
                push(line, string_value(&raw mut tmp as *mut i8));
                snprintf(
                    &raw mut tmp as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%.0f".as_ptr().cast_mut(),
                    num(o, c"sticks".as_ptr().cast_mut()),
                );
                push(line, string_value(&raw mut tmp as *mut i8));
                snprintf(
                    &raw mut tmp as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"$%.2f".as_ptr().cast_mut(),
                    num(o, c"cost".as_ptr().cast_mut()),
                );
                push(line, string_value(&raw mut tmp as *mut i8));
            }
            i += 1;
        }
    }
    drop(rows);
    return table;
}

#[no_mangle]
pub unsafe extern "C" fn molding_totals(
    p: *mut Json,
    level: *mut i8,
    scope: *mut Json,
) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let rows: *mut Json = node(ARRAY);
    let lines: *mut Json = get(p, c"moldingPolylines".as_ptr().cast_mut());
    let mut s: Scene = Scene {
        lib: app.lib,
        plan: p,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            {
                s.level = at(levels, i);
                if !level.is_null() && !(strcmp(id(s.level), level) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut faces: Faces = detect(p, id(s.level));
                s.faces = &raw mut faces;
                let interior: *mut i32 = interior_edges(&raw mut faces);
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < faces.n {
                        {
                            s.room = j;
                            let tag: *mut i8 = id((*faces.room.offset(j as isize)).tag);
                            if !scope.is_null()
                                && ((*tag) == 0
                                    || (!is(scope, c"roomId".as_ptr().cast_mut(), tag)
                                        && find_id(get(scope, c"refs".as_ptr().cast_mut()), tag)
                                            .is_null()))
                                && !selected_room_walls(scope, &raw mut faces, j)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let list: *mut Json =
                                room_moldings(s.lib, p, (*faces.room.offset(j as isize)).tag);
                            tally(&raw mut s, rows, list, null_mut::<Json>(), interior);
                            drop(list);
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < count(lines) {
                        if (is(at(lines, j), c"levelId".as_ptr().cast_mut(), id(s.level)) as i32)
                            != 0
                            && (scope.is_null()
                                || !find_id(
                                    get(scope, c"refs".as_ptr().cast_mut()),
                                    id(at(lines, j)),
                                )
                                .is_null())
                        {
                            tally(
                                &raw mut s,
                                rows,
                                get(at(lines, j), c"items".as_ptr().cast_mut()),
                                at(lines, j),
                                null_mut::<i32>(),
                            );
                        }
                        j += 1;
                    }
                }
                free(interior as *mut c_void);
                free_faces(&raw mut faces);
            }
            i += 1;
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            total_order as *mut c_void,
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            {
                let row: *mut Json = at(rows, i);
                let feet: f64 = num(row, c"length".as_ptr().cast_mut()) / 12.0f64;
                let order: f64 = ceil(feet * 1.1f64 - 1e-06f64);
                let sticks: f64 = ceil(order / 16.0f64);
                setnum(row, c"order".as_ptr().cast_mut(), order);
                setnum(row, c"sticks".as_ptr().cast_mut(), sticks);
                setnum(
                    row,
                    c"cost".as_ptr().cast_mut(),
                    order * num(row, c"unitCost".as_ptr().cast_mut()),
                );
                let mut hint: [i8; 200] = [0; 200];
                snprintf(  &raw mut hint  as *mut i8 , size_of::<[i8; 200]>(), c"%.1f ft in %.0f rooms or paths. Order %.0f ft (%.0f x 16 ft) with 10%% waste. $%.2f".as_ptr().cast_mut(), feet, num(row, c"rooms".as_ptr().cast_mut()), order, sticks, num(row, c"cost".as_ptr().cast_mut()));
                setstr(row, c"hint".as_ptr().cast_mut(), &raw mut hint as *mut i8);
            }
            i += 1;
        }
    }
    return rows;
}

unsafe fn make_path(
    p: *mut Json,
    l: *mut Json,
    q: *mut Json,
    closed: bool,
    height: f64,
    item: *mut Json,
) -> *mut Json {
    let o: *mut Json = create(p, c"moldingPolylines".as_ptr().cast_mut(), id(l));
    setnum(o, c"height".as_ptr().cast_mut(), height);
    put(o, c"pts".as_ptr().cast_mut(), q);
    setbool(o, c"closed".as_ptr().cast_mut(), closed);
    let items: *mut Json = ensure(o, c"items".as_ptr().cast_mut(), ARRAY);
    if !item.is_null() {
        push(items, copy(item));
    }
    return o;
}

unsafe fn tag_of(p: *mut Json, l: *mut Json, r: *mut Room) -> *mut Json {
    if (*r).tag.is_null() && p == plan() && l == floor_data() {
        {
            let mut i: i32 = 0;
            while i < app.faces.n {
                if r == app.faces.room.offset(i as isize) {
                    return stored_room(i);
                }
                i += 1;
            }
        }
    }
    if (*r).tag.is_null() {
        (*r).tag = create(p, c"roomTags".as_ptr().cast_mut(), id(l));
        setpt((*r).tag, c"at".as_ptr().cast_mut(), (*r).label);
    }
    return (*r).tag;
}

#[no_mangle]
pub unsafe extern "C" fn molding_room_path(
    p: *mut Json,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
    height: f64,
    choice: i32,
) -> *mut Json {
    if index < 0 || index >= (*faces).n {
        return null_mut::<Json>();
    }
    let room: *mut Room = (*faces).room.offset(index as isize);
    let list: *mut Json = room_moldings(app.lib, p, (*room).tag);
    let item: *mut Json = at(list, choice);
    let mut s: Scene = Scene {
        lib: app.lib,
        plan: p,
        level: l,
        faces: faces,
        room: index,
        ..zeroed()
    };
    let z: f64 = room_floor_offset((*room).tag) + height;
    let x: Section = section(&raw mut s, item, null_mut::<Json>());
    let mut r: Runs = room_runs(
        &raw mut s,
        if !item.is_null() { x.bottom } else { z },
        if !item.is_null() { x.top } else { (z + 1.0f64) },
        null_mut::<i32>(),
    );
    if r.count == 0 || (choice >= 0 && (item.is_null() || x.n == 0)) {
        release_runs(&raw mut r);
        drop(list);
        return null_mut::<Json>();
    }
    if !item.is_null() {
        setnum(item, c"vOffset".as_ptr().cast_mut(), 0.0f64);
    }
    let mut first: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < r.count {
            if dist(
                (*r.piece.offset(i as isize)).b,
                (*r.piece.offset(((i + 1) % r.count) as isize)).a,
            ) > 0.001f64
            {
                first = (i + 1) % r.count;
                break 'cycle1;
            }
            i += 1;
        }
    }
    let mut result: *mut Json = null_mut::<Json>();
    let mut q: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while i < r.count {
            {
                let a: Piece = *r.piece.offset(((i + first) % r.count) as isize);
                let b: Piece = *r.piece.offset(((i + first + 1) % r.count) as isize);
                if q.is_null() {
                    q = node(ARRAY);
                    push(q, point(a.a));
                }
                if i + 1 == r.count || dist(a.b, b.a) > 0.001f64 {
                    let closed: bool = count(q) >= 3 && dist(a.b, xy(at(q, 0))) < 0.001f64;
                    if !closed {
                        push(q, point(a.b));
                    }
                    let line: *mut Json = make_path(p, l, q, closed, z, item);
                    if ((closed as i32) != 0 && polygon_signed_area(q) < 0.0f64) {
                        setbool(line, c"flip".as_ptr().cast_mut(), true);
                    }
                    if result.is_null() {
                        result = line;
                    }
                    q = null_mut::<Json>();
                } else {
                    push(q, point(a.b));
                }
            }
            i += 1;
        }
    }
    if !item.is_null() && !result.is_null() {
        let tag: *mut Json = tag_of(p, l, room);
        remove_at(list, choice);
        put(tag, c"moldingList".as_ptr().cast_mut(), list);
        unset(tag, c"moldings".as_ptr().cast_mut());
    } else {
        drop(list);
    }
    release_runs(&raw mut r);
    return result;
}

unsafe fn profile_kind(pr: *mut Json) -> i32 {
    return if (is(
        pr,
        c"kind".as_ptr().cast_mut(),
        c"crown".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        2
    } else {
        (if (is(
            pr,
            c"kind".as_ptr().cast_mut(),
            c"chair".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            1
        } else {
            0
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn replace_moldings(
    p: *mut Json,
    o: *mut Json,
    index: i32,
    pr: *mut Json,
    all: bool,
) -> i32 {
    if o.is_null() || pr.is_null() {
        return 0;
    }
    let path: bool = (get(o, c"pts".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    let list: *mut Json = if (path as i32) != 0 {
        copy(get(o, c"items".as_ptr().cast_mut()))
    } else {
        room_moldings(app.lib, p, o)
    };
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let item: *mut Json = at(list, i);
                if (if (all as i32) != 0 {
                    ((kind_index(item) != profile_kind(pr)) as i32)
                } else {
                    ((i != index) as i32)
                }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((is(item, c"profile".as_ptr().cast_mut(), id(pr)) as i32) != 0
                    && fabs(
                        num(item, c"height".as_ptr().cast_mut())
                            - num(pr, c"size".as_ptr().cast_mut()),
                    ) < 1e-09f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setstr(item, c"profile".as_ptr().cast_mut(), id(pr));
                setnum(
                    item,
                    c"height".as_ptr().cast_mut(),
                    num(pr, c"size".as_ptr().cast_mut()),
                );
                unset(item, c"width".as_ptr().cast_mut());
                n += 1;
            }
            i += 1;
        }
    }
    if n != 0 {
        put(
            o,
            if (path as i32) != 0 {
                c"items".as_ptr().cast_mut()
            } else {
                c"moldingList".as_ptr().cast_mut()
            },
            list,
        );
        unset(o, c"moldings".as_ptr().cast_mut());
    } else {
        drop(list);
    }
    return n;
}

unsafe fn profile_rows(none: bool) -> *mut Json {
    let out: *mut Json = node(ARRAY);
    let profiles: *mut Json = get(trim_data(app.lib), c"profiles".as_ptr().cast_mut());
    if none {
        setstr(
            list_row(out, c"None".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(profiles) {
            {
                let pr: *mut Json = at(profiles, i);
                let row: *mut Json = list_row(
                    out,
                    text(pr, c"label".as_ptr().cast_mut()),
                    text(pr, c"folder".as_ptr().cast_mut()),
                );
                setstr(row, c"id".as_ptr().cast_mut(), id(pr));
            }
            i += 1;
        }
    }
    return out;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ProfilePicker {
    pub layout: DialogLayout,
    pub profiles: *mut Json,
    pub choice: *mut Json,
    pub grid: *mut c_void,
    pub filling: bool,
}
static mut last_profile: [i8; 128] = unsafe { [0; 128] };
unsafe fn trim_section(item: *mut Json, covering: bool) -> Section {
    if !covering {
        let mut pl: Json = Json {
            kind: OBJECT,
            ..zeroed()
        };
        let mut s: Scene = Scene {
            lib: app.lib,
            plan: plan(),
            ..zeroed()
        };
        return section(&raw mut s, item, &raw mut pl);
    }
    let y: Range1 = band(
        item,
        0.0f64,
        fmax(
            12.0f64,
            number(floor_data(), c"height".as_ptr().cast_mut(), 96.0f64),
        ),
    );
    let t: f64 = clamp(
        number(item, c"thickness".as_ptr().cast_mut(), 0.375f64),
        0.01f64,
        120.0f64,
    );
    if (y.hi <= y.lo || !(fpclassify(2, 1, -1i32, -2i32, 0, (y.hi + y.lo) as f64) <= 0)) {
        return zeroed::<Section>();
    }
    return Section {
        outline: {
            let mut values = [zeroed::<V>(); 64];
            values[0] = V { x: 0.0f64, y: y.lo };
            values[1] = V { x: t, y: y.lo };
            values[2] = V { x: t, y: y.hi };
            values[3] = V { x: 0.0f64, y: y.hi };
            values
        },
        n: 4,
        bottom: y.lo,
        top: y.hi,
        ..zeroed()
    };
}

unsafe fn profile_shape(
    dc: *mut c_void,
    mut r: tagRECT,
    list: *mut Json,
    index: i32,
    item: *mut Json,
    covering: bool,
) {
    theme_fill(dc, &raw mut r, ui_palette.field);
    if item.is_null() {
        return;
    }
    let selected0: Section = trim_section(item, covering);
    if selected0.n < 3 {
        return;
    }
    let state: i32 = SaveDC(dc);
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    let mut b: Bounds = zeroed::<Bounds>();
    let n: i32 = count(list);
    let crown: bool = is(
        item,
        c"type".as_ptr().cast_mut(),
        c"crown".as_ptr().cast_mut(),
    );
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut origin: V = v(0.0f64, 0.0f64);
                let mut scale: f64 = 1.0f64;
                if pass != 0 {
                    let margin: f64 = fmax(
                        4.0f64,
                        fmin((r.right - r.left) as f64, (r.bottom - r.top) as f64) * 0.09f64,
                    );
                    let sw: f64 = (((r.right - r.left) as f64) - 2.0f64 * margin)
                        / fmax(0.01f64, b.hi.x - b.lo.x);
                    let sh: f64 = (((r.bottom - r.top) as f64) - 2.0f64 * margin)
                        / fmax(0.01f64, b.hi.y - b.lo.y);
                    scale = fmax(0.01f64, fmin(sw, sh));
                    origin = v(
                        (((r.left + r.right) as f64) - scale * (b.lo.x + b.hi.x)) * 0.5f64,
                        (((r.top + r.bottom) as f64) + scale * (b.lo.y + b.hi.y)) * 0.5f64,
                    );
                    SelectObject(dc, GetStockObject(19));
                    SelectObject(dc, GetStockObject(18));
                    SetDCPenColor(dc, ui_palette.border);
                    let x: i32 = round(clamp(origin.x, -1000000.0f64, 1000000.0f64)) as i32;
                    MoveToEx(dc, x, r.top, null_mut::<tagPOINT>());
                    LineTo(dc, x, r.bottom);
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while i <= n {
                        {
                            let active: bool = i == n;
                            let m: *mut Json = if (active as i32) != 0 {
                                item
                            } else {
                                at(list, i)
                            };
                            if !active
                                && (i == index
                                    || (!covering
                                        && (is(
                                            m,
                                            c"type".as_ptr().cast_mut(),
                                            c"crown".as_ptr().cast_mut(),
                                        ) as i32)
                                            != (crown as i32)))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut s: Section = if (active as i32) != 0 {
                                selected0
                            } else {
                                trim_section(m, covering)
                            };
                            if s.n < 3 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !covering
                                && !active
                                && (s.bottom > selected0.top + 6.0f64
                                    || s.top < selected0.bottom - 6.0f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if pass == 0 {
                                {
                                    let mut j: i32 = 0;
                                    while j < s.n {
                                        include(
                                            &raw mut b,
                                            *(&raw mut s.outline as *mut V).offset(j as isize),
                                        );
                                        j += 1;
                                    }
                                }
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut q: [tagPOINT; 64] = [zeroed::<tagPOINT>(); 64];
                            {
                                let mut j: i32 = 0;
                                while j < s.n {
                                    {
                                        (*(&raw mut q as *mut tagPOINT).offset(j as isize)).x =
                                            round(
                                                origin.x
                                                    + scale
                                                        * (*(&raw mut s.outline as *mut V)
                                                            .offset(j as isize))
                                                        .x,
                                            ) as i32;
                                        (*(&raw mut q as *mut tagPOINT).offset(j as isize)).y =
                                            round(
                                                origin.y
                                                    - scale
                                                        * (*(&raw mut s.outline as *mut V)
                                                            .offset(j as isize))
                                                        .y,
                                            ) as i32;
                                    }
                                    j += 1;
                                }
                            }
                            SetDCPenColor(
                                dc,
                                if (active as i32) != 0 {
                                    ui_palette.accent
                                } else {
                                    ui_palette.muted
                                },
                            );
                            SetDCBrushColor(
                                dc,
                                if (active as i32) != 0 {
                                    ui_palette.pressed
                                } else {
                                    ui_palette.raised
                                },
                            );
                            Polygon(dc, &raw mut q as *mut tagPOINT, s.n);
                        }
                        i += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    RestoreDC(dc, state);
}

unsafe fn trim_length(out: *mut u16, x: f64) {
    let mut value: [i8; 64] = [0; 64];
    plan_length(&raw mut value as *mut i8, x, plan());
    wide(out, 96, &raw mut value as *mut i8);
}

unsafe fn select_profile(h: *mut c_void, d: *mut ProfilePicker) {
    let row: i32 = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let mut item: tagLVITEMW = tagLVITEMW {
        mask: 4u32,
        iItem: row,
        ..zeroed()
    };
    (*d).choice = (if row >= 0
        && (SendMessageW((*d).grid, (4096 + 75) as u32, 0u64, &raw mut item as i64) as i32) != 0
    {
        at((*d).profiles, item.lParam as i32)
    } else {
        null_mut::<Json>()
    });
    EnableWindow(
        GetDlgItem(h, 1),
        (((*d).choice != (null_mut::<c_void>() as *mut Json)) as i32),
    );
    let mut message: [u16; 520] = [
        83u16, 101, 108, 101, 99, 116, 32, 97, 32, 112, 114, 111, 102, 105, 108, 101, 46, 0, 0, 0,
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
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if !(*d).choice.is_null() {
        let mut height: [u16; 96] = [0; 96];
        let mut width: [u16; 96] = [0; 96];
        let mut name: [u16; 256] = [0; 256];
        trim_length(
            &raw mut height as *mut u16,
            num((*d).choice, c"size".as_ptr().cast_mut()),
        );
        trim_length(
            &raw mut width as *mut u16,
            num((*d).choice, c"depth".as_ptr().cast_mut()),
        );
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
            text((*d).choice, c"label".as_ptr().cast_mut()),
        );
        swprintf(
            &raw mut message as *mut u16,
            (((size_of::<[u16; 520]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\r\n%ls high, %ls deep"),
            &raw mut name as *mut u16,
            &raw mut height as *mut u16,
            &raw mut width as *mut u16,
        );
    }
    SetDlgItemTextW(h, 12, &raw mut message as *mut u16);
}

unsafe fn profile_folder(h: *mut c_void, d: *mut ProfilePicker) {
    let folders: *mut c_void = GetDlgItem(h, 11);
    let list: *mut c_void = (*d).grid;
    let group: i32 = (SendMessageW(folders, 392u32, 0u64, 0i64) as u32) as i32;
    let first: *mut Json = (if group > 0 {
        at(
            (*d).profiles,
            ((SendMessageW(folders, 409u32, group as u64, 0i64) as u64) as i64) as i32,
        )
    } else {
        null_mut::<Json>()
    });
    (*d).filling = true;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let mut current: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*d).profiles) {
            {
                let pr: *mut Json = at((*d).profiles, i);
                if !first.is_null()
                    && !is(
                        pr,
                        c"folder".as_ptr().cast_mut(),
                        text(first, c"folder".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut name: [u16; 256] = [0; 256];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(pr, c"label".as_ptr().cast_mut()),
                );
                let mut item: tagLVITEMW = tagLVITEMW {
                    mask: ((1 | 2) | 4) as u32,
                    iItem: SendMessageW(list, (4096 + 4) as u32, 0u64, 0i64) as i32,
                    pszText: &raw mut name as *mut u16,
                    iImage: i,
                    lParam: i as i64,
                    ..zeroed()
                };
                let pos: i32 =
                    SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut item as i64) as i32;
                if pr == (*d).choice && pos >= 0 {
                    current = pos;
                }
            }
            i += 1;
        }
    }
    {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.stateMask = (2 | 1) as u32;
        _macro_lvi.state = (2 | 1) as u32;
        SendMessageW(
            list,
            (4096 + 43) as u32,
            current as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (SendMessageW(
        list,
        (4096 + 19) as u32,
        current as u64,
        (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    SendMessageW(list, 11u32, 1u64, 0i64);
    (*d).filling = false;
    select_profile(h, d);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
}

unsafe fn profile_tiles(h: *mut c_void, d: *mut ProfilePicker) {
    let folders: *mut c_void = GetDlgItem(h, 11);
    let list: *mut c_void = (*d).grid;
    let dc: *mut c_void = GetDC(h);
    let back: *mut c_void = CreateCompatibleDC(dc);
    let size: i32 = MulDiv(72, GetDeviceCaps(dc, 90), 96);
    let bitmap: *mut c_void = CreateCompatibleBitmap(dc, size, size);
    let old: *mut c_void = SelectObject(back, bitmap);
    let images: *mut c_void = ImageList_Create(size, size, 24u32, count((*d).profiles), 1);
    ((SendMessageW(folders, 384u32, 0u64, wide_ptr!("All profiles") as i64) as u32) as i32);
    let mut current: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count((*d).profiles) {
            {
                let pr: *mut Json = at((*d).profiles, i);
                let mut folder: [u16; 128] = [0; 128];
                wide(
                    &raw mut folder as *mut u16,
                    ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
                    text(pr, c"folder".as_ptr().cast_mut()),
                );
                let mut pos: i32 = (SendMessageW(
                    folders,
                    418u32,
                    -1i32 as u64,
                    (&raw mut folder as *mut u16) as i64,
                ) as u32) as i32;
                if pos < 0 {
                    pos = (SendMessageW(folders, 384u32, 0u64, (&raw mut folder as *mut u16) as i64)
                        as u32) as i32;
                    ((SendMessageW(folders, 410u32, pos as u64, i as i64) as u32) as i32);
                }
                if pr == (*d).choice {
                    current = pos;
                }
                let m: *mut Json = profile_item(
                    pr,
                    profile_kind(pr),
                    num(pr, c"size".as_ptr().cast_mut()),
                    0.0f64,
                );
                profile_shape(
                    back,
                    tagRECT {
                        left: 0,
                        top: 0,
                        right: size,
                        bottom: size,
                    },
                    null_mut::<Json>(),
                    -1i32,
                    m,
                    false,
                );
                drop(m);
                if !images.is_null() {
                    ImageList_Add(images, bitmap, null_mut::<c_void>());
                }
            }
            i += 1;
        }
    }
    SelectObject(back, old);
    DeleteObject(bitmap);
    DeleteDC(back);
    ReleaseDC(h, dc);
    (SendMessageW(list, (4096 + 54) as u32, 0u64, (65536 | 16384) as i64) as u32);
    (SendMessageW(list, (4096 + 3) as u32, 0u64, images as i64) as *mut c_void);
    (SendMessageW(
        list,
        (4096 + 53) as u32,
        0u64,
        (((((((((size * 17) / 10) as u64) & 65535u64) as u16) as u32)
            | (((((((size * 16) / 10) as u64) & 65535u64) as u16) as u32) << 16)) as i32)
            as i64),
    ) as u32);
    ((SendMessageW(folders, 390u32, current as u64, 0i64) as u32) as i32);
    profile_folder(h, d);
}

unsafe extern "C" fn profile_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut ProfilePicker = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut ProfilePicker);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 5] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 11,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 12,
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
        d = lp as *mut ProfilePicker;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).grid = GetDlgItem(h, 10);
        (*d).filling = true;
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 5]>() / size_of::<DialogAnchor>()) as i32),
        );
        profile_tiles(h, d);
        SetFocus((*d).grid);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).filling {
        let header: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*header).code == (-101i32 as u32) {
            select_profile(h, d);
        }
        if (*header).code == (-3i32 as u32)
            && (*(header as *mut tagNMITEMACTIVATE)).iItem >= 0
            && !(*d).choice.is_null()
        {
            EndDialog(h, 1i64);
        }
    }
    if msg == 273u32 {
        if (((wp & 65535u64) as u16) as i32) == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 1
        {
            profile_folder(h, d);
            return 1i64;
        }
        if (((wp & 65535u64) as u16) as i32) == 2
            || ((((wp & 65535u64) as u16) as i32) == 1 && !(*d).choice.is_null())
        {
            EndDialog(h, (((((wp & 65535u64) as u16) as i32) == 1) as i32) as i64);
            return 1i64;
        }
    }
    return 0i64;
}

unsafe fn pick_profile(owner: *mut c_void, key: *mut i8) -> *mut Json {
    let mut d: ProfilePicker = ProfilePicker {
        profiles: get(trim_data(app.lib), c"profiles".as_ptr().cast_mut()),
        choice: profile_by_id(
            app.lib,
            if !key.is_null() {
                key
            } else {
                (&raw mut last_profile as *mut i8)
            },
        ),
        ..zeroed()
    };
    if native_dialog(
        app.instance,
        (225u16 as u64) as *mut u16,
        owner,
        profile_dialog as *mut c_void,
        &raw mut d as i64,
    ) != 1i64
        || d.choice.is_null()
    {
        return null_mut::<Json>();
    }
    snprintf(
        &raw mut last_profile as *mut i8,
        size_of::<[i8; 128]>(),
        c"%s".as_ptr().cast_mut(),
        id(d.choice),
    );
    return d.choice;
}

unsafe fn choose_profile() -> *mut Json {
    return pick_profile(app.main, null_mut::<i8>());
}

#[no_mangle]
pub unsafe extern "C" fn molding_default_page(page: *mut u16) {
    let p: *mut Json = plan();
    let draft: *mut Json = preferences(app.lib, p);
    let profiles: *mut Json = profile_rows(true);
    let materials: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let base: *mut Json = get(settings(p), c"cornerBoards".as_ptr().cast_mut());
    let quoins: *mut Json = get(settings(p), c"quoins".as_ptr().cast_mut());
    put(
        draft,
        c"boards".as_ptr().cast_mut(),
        copy(get(trim_data(app.lib), c"board".as_ptr().cast_mut())),
    );
    put(
        draft,
        c"quoins".as_ptr().cast_mut(),
        copy(get(trim_data(app.lib), c"quoin".as_ptr().cast_mut())),
    );
    merge_fields(get(draft, c"boards".as_ptr().cast_mut()), base);
    merge_fields(get(draft, c"quoins".as_ptr().cast_mut()), quoins);
    let mut f: [Setting; 20] = [
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"baseProfile".as_ptr().cast_mut(),
            label: wide_ptr!("Base profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: profiles,
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"baseHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Base height"),
            type_: POSITIVE,
            initial: 5.25f64,
            min: 0.01f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"baseWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Base projection (0 = profile)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"crownProfile".as_ptr().cast_mut(),
            label: wide_ptr!("Crown profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: profiles,
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"crownHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Crown height"),
            type_: POSITIVE,
            initial: 5.25f64,
            min: 0.01f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"crownIn".as_ptr().cast_mut(),
            label: wide_ptr!("Crown in"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|formal=Formal rooms|all=All finished rooms"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"chairRailProfile".as_ptr().cast_mut(),
            label: wide_ptr!("Chair rail profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: profiles,
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"chairRailHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Chair rail above floor"),
            type_: DISTANCE,
            initial: 34.0f64,
            min: 0.0f64,
            max: 200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Moldings"),
            path: c"chairRailIn".as_ptr().cast_mut(),
            label: wide_ptr!("Chair rails in"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|dining=Dining rooms|formal=Formal rooms"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Finish"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Default material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
        Setting {
            page: wide_ptr!("Corner boards"),
            path: c"boards.width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 3.5f64,
            min: 0.5f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Corner boards"),
            path: c"boards.thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 0.75f64,
            min: 0.05f64,
            max: 12.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Corner boards"),
            path: c"boards.insideCorners".as_ptr().cast_mut(),
            label: wide_ptr!("Include inside corners"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 1.0f64,
            max: 96.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 1.0f64,
            min: 0.05f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.blockHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Block height"),
            type_: POSITIVE,
            initial: 8.0f64,
            min: 0.5f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.gap".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"uniform=Uniform|staggered=Staggered|mirrored=Mirrored"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.swap".as_ptr().cast_mut(),
            label: wide_ptr!("Swap sides"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"quoins.insideCorners".as_ptr().cast_mut(),
            label: wide_ptr!("Include inside corners"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Molding Defaults"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 20]>() / size_of::<Setting>()) as i32),
        owner: null_mut::<c_void>(),
        initial_page: page,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        put(
            settings(p),
            c"cornerBoards".as_ptr().cast_mut(),
            copy(get(draft, c"boards".as_ptr().cast_mut())),
        );
        put(
            settings(p),
            c"quoins".as_ptr().cast_mut(),
            copy(get(draft, c"quoins".as_ptr().cast_mut())),
        );
        unset(draft, c"boards".as_ptr().cast_mut());
        unset(draft, c"quoins".as_ptr().cast_mut());
        put(settings(p), c"moldings".as_ptr().cast_mut(), copy(draft));
        let m: *mut i8 = text(draft, c"material".as_ptr().cast_mut());
        changed(
            strncmp(m, c"user:".as_ptr().cast_mut(), 5usize) != 0
                || (catalog_install(p, catalog_material(p, m)) as i32) != 0,
        );
    }
    drop(draft);
    drop(profiles);
    release_finish_choices(materials);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TrimEditor {
    pub layout: DialogLayout,
    pub h: *mut c_void,
    pub grid: *mut c_void,
    pub items: *mut Json,
    pub index: i32,
    pub covering: bool,
    pub path: bool,
    pub loading: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct TrimItem {
    pub editor: *mut TrimEditor,
    pub item: *mut Json,
    pub type_: i32,
}
unsafe extern "C" fn preview_trim(
    dc: *mut c_void,
    r: tagRECT,
    item: *mut Json,
    context: *mut c_void,
) {
    let d: *mut TrimEditor = (*(context as *mut TrimItem)).editor;
    profile_shape(dc, r, (*d).items, (*d).index, item, (*d).covering);
}

unsafe extern "C" fn adjust_trim(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let t: *mut TrimItem = context as *mut TrimItem;
    if (*(*t).editor).covering {
        enable_inspector_field(
            h,
            c"toCeiling".as_ptr().cast_mut(),
            number(
                edits,
                c"height".as_ptr().cast_mut(),
                num((*t).item, c"height".as_ptr().cast_mut()),
            ) == 0.0f64,
        );
        return;
    }
    if flag(edits, c"_library".as_ptr().cast_mut()) {
        unset(edits, c"_library".as_ptr().cast_mut());
        let pr: *mut Json = pick_profile(
            h,
            text(
                if !get(edits, c"profile".as_ptr().cast_mut()).is_null() {
                    edits
                } else {
                    (*t).item
                },
                c"profile".as_ptr().cast_mut(),
            ),
        );
        if !pr.is_null() {
            setstr(edits, c"profile".as_ptr().cast_mut(), id(pr));
            setnum(edits, c"width".as_ptr().cast_mut(), 0.0f64);
            setnum(
                edits,
                c"height".as_ptr().cast_mut(),
                num(pr, c"size".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"profile".as_ptr().cast_mut());
            refresh_inspector_field(h, c"height".as_ptr().cast_mut());
            refresh_inspector_field(h, c"width".as_ptr().cast_mut());
        }
    }
    let k: i32 = kind_index(if !get(edits, c"type".as_ptr().cast_mut()).is_null() {
        edits
    } else {
        (*t).item
    });
    if k != (*t).type_ {
        setnum(
            edits,
            c"vOffset".as_ptr().cast_mut(),
            if k == 1 && !(*(*t).editor).path {
                number(
                    get(settings(plan()), c"moldings".as_ptr().cast_mut()),
                    c"chairRailHeight".as_ptr().cast_mut(),
                    34.0f64,
                )
            } else {
                0.0f64
            },
        );
        (*t).type_ = k;
        refresh_inspector_field(h, c"vOffset".as_ptr().cast_mut());
    }
}

unsafe fn trim_options(d: *mut TrimEditor, item: *mut Json) -> bool {
    let rows: *mut Json = if ((*d).covering as i32) != 0 {
        material_list()
    } else {
        profile_rows(false)
    };
    let mut profile: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Molding"),
            path: c"profile".as_ptr().cast_mut(),
            label: wide_ptr!("Profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"base=Base molding|chair=Chair rail|crown=Crown molding"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 3.5f64,
            min: 0.01f64,
            max: 600.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Projection (0 = profile)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 96.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"vOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical offset"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -600i32 as f64,
            max: 600.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"hOffset".as_ptr().cast_mut(),
            label: wide_ptr!("Horizontal offset"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -120i32 as f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Molding"),
            path: c"_library".as_ptr().cast_mut(),
            label: wide_ptr!("Profile library"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Browse...".as_ptr().cast_mut(),
            ..zeroed()
        },
    ];
    let mut wall: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height (0 = to ceiling)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"toCeiling".as_ptr().cast_mut(),
            label: wide_ptr!("Gap below ceiling"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Wall covering"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 0.375f64,
            min: 0.01f64,
            max: 36.0f64,
            ..zeroed()
        },
    ];
    let mut t: TrimItem = TrimItem {
        editor: d,
        item: item,
        type_: kind_index(item),
    };
    let mut ui: Inspector = Inspector {
        title: if ((*d).covering as i32) != 0 {
            wide_ptr!("Wall Covering")
        } else {
            wide_ptr!("Molding")
        },
        target: item,
        fields: if ((*d).covering as i32) != 0 {
            (&raw mut wall as *mut Setting)
        } else {
            (&raw mut profile as *mut Setting)
        },
        count: (if ((*d).covering as i32) != 0 {
            ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32)
        }),
        owner: (*d).h,
        diagram: preview_trim as *mut c_void,
        context: &raw mut t as *mut c_void,
        on_edit: adjust_trim as *mut c_void,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    drop(rows);
    if ok {
        if ((*d).covering as i32) != 0 && num(item, c"height".as_ptr().cast_mut()) == 0.0f64 {
            unset(item, c"height".as_ptr().cast_mut());
        }
        if !(*d).covering && num(item, c"width".as_ptr().cast_mut()) == 0.0f64 {
            unset(item, c"width".as_ptr().cast_mut());
        }
        if !(*d).covering && num(item, c"hOffset".as_ptr().cast_mut()) == 0.0f64 {
            unset(item, c"hOffset".as_ptr().cast_mut());
        }
    }
    return ok;
}

unsafe fn item_rows(rows: *mut Json, list: *mut Json) {
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let item: *mut Json = at(list, i);
                let pr: *mut Json =
                    profile_by_id(app.lib, text(item, c"profile".as_ptr().cast_mut()));
                let mut hint: [i8; 220] = [0; 220];
                let mut height: [i8; 64] = [0; 64];
                let mut offset: [i8; 64] = [0; 64];
                plan_length(
                    &raw mut height as *mut i8,
                    num(item, c"height".as_ptr().cast_mut()),
                    plan(),
                );
                plan_length(
                    &raw mut offset as *mut i8,
                    num(item, c"vOffset".as_ptr().cast_mut()),
                    plan(),
                );
                snprintf(
                    &raw mut hint as *mut i8,
                    size_of::<[i8; 220]>(),
                    c"%s, height %s, offset %s".as_ptr().cast_mut(),
                    *(&raw mut names as *mut *mut i8).offset(kind_index(item) as isize),
                    &raw mut height as *mut i8,
                    &raw mut offset as *mut i8,
                );
                list_row(
                    rows,
                    text(pr, c"label".as_ptr().cast_mut()),
                    &raw mut hint as *mut i8,
                );
            }
            i += 1;
        }
    }
}

unsafe fn trim_columns(d: *mut TrimEditor) {
    let mut molding: [*mut u16; 5] = [
        wide_ptr!("Type"),
        wide_ptr!("Profile"),
        wide_ptr!("Height"),
        wide_ptr!("V. offset"),
        wide_ptr!("H. offset"),
    ];
    let mut wall: [*mut u16; 5] = [
        wide_ptr!("Covering"),
        wide_ptr!("Material"),
        wide_ptr!("Bottom"),
        wide_ptr!("Height"),
        wide_ptr!("Thickness"),
    ];
    let mut widths: [i32; 5] = [21, 31, 15, 16, 17];
    fit_report_columns(
        (*d).grid,
        if ((*d).covering as i32) != 0 {
            (&raw mut wall as *mut *mut u16)
        } else {
            (&raw mut molding as *mut *mut u16)
        },
        &raw mut widths as *mut i32,
        ((size_of::<[i32; 5]>() / size_of::<i32>()) as i32),
    );
}

unsafe fn trim_update(d: *mut TrimEditor) {
    if (*d).loading {
        return;
    }
    let n: i32 = count((*d).items);
    (*d).index = (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let item: *mut Json = at((*d).items, (*d).index);
    let can: bool = (item != (null_mut::<c_void>() as *mut Json));
    let add: bool = n < 128;
    let mut state: [bool; 7] = [
        add,
        can,
        (can as i32) != 0 && (add as i32) != 0,
        can,
        can,
        (can as i32) != 0 && (*d).index > 0,
        ((can as i32) != 0 && (*d).index + 1 < n),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[bool; 7]>() / size_of::<bool>()) as i32)) {
            EnableWindow(
                GetDlgItem((*d).h, 12 + i),
                *(&raw mut state as *mut bool).offset(i as isize) as i32,
            );
            i += 1;
        }
    }
    let mut details: [u16; 1024] = [
        83u16, 101, 108, 101, 99, 116, 32, 97, 110, 32, 105, 116, 101, 109, 32, 111, 114, 32, 99,
        104, 111, 111, 115, 101, 32, 65, 100, 100, 32, 78, 101, 119, 46, 0, 0, 0, 0, 0, 0, 0, 0, 0,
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
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if !item.is_null() {
        let mut name: [u16; 256] = [0; 256];
        let mut size: [u16; 96] = [0; 96];
        let mut width: [u16; 96] = [0; 96];
        let mut offset: [u16; 96] = [0; 96];
        let mut base: [u16; 96] = [0; 96];
        let mut section0: Section = trim_section(item, (*d).covering);
        let mut depth: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < section0.n {
                depth = fmax(
                    depth,
                    (*(&raw mut section0.outline as *mut V).offset(i as isize)).x
                        - num(item, c"hOffset".as_ptr().cast_mut()),
                );
                i += 1;
            }
        }
        trim_length(&raw mut width as *mut u16, depth);
        trim_length(&raw mut size as *mut u16, section0.top - section0.bottom);
        if (*d).covering {
            wide(
                &raw mut name as *mut u16,
                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                text(item, c"name".as_ptr().cast_mut()),
            );
            trim_length(
                &raw mut base as *mut u16,
                num(item, c"bottom".as_ptr().cast_mut()),
            );
            trim_length(
                &raw mut offset as *mut u16,
                number(item, c"toCeiling".as_ptr().cast_mut(), 0.0f64),
            );
            swprintf(  &raw mut details  as *mut u16 , (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls\r\nBottom above floor    %ls\r\nHeight    %ls\r\n%ls    %ls\r\nThickness    %ls"),   &raw mut name  as *mut u16 ,   &raw mut base  as *mut u16 ,   &raw mut size  as *mut u16 ,  if  num(item, c"height".as_ptr().cast_mut()) > 0.0f64  { wide_ptr!("Fixed height") } else { wide_ptr!("Gap below ceiling") } ,  if  num(item, c"height".as_ptr().cast_mut()) > 0.0f64  { wide_ptr!("") } else { ( &raw mut offset  as *mut u16) } ,   &raw mut width  as *mut u16 );
        } else {
            wide(
                &raw mut name as *mut u16,
                ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                text(
                    profile_by_id(app.lib, text(item, c"profile".as_ptr().cast_mut())),
                    c"label".as_ptr().cast_mut(),
                ),
            );
            trim_length(
                &raw mut offset as *mut u16,
                num(item, c"vOffset".as_ptr().cast_mut()),
            );
            trim_length(
                &raw mut base as *mut u16,
                num(item, c"hOffset".as_ptr().cast_mut()),
            );
            swprintf(  &raw mut details  as *mut u16 , (((size_of::<[u16; 1024]>() / size_of::<u16>()) as i32) as usize), wide_ptr!("%ls\r\nHeight    %ls\r\nProjection    %ls\r\n%ls    %ls\r\nHorizontal offset    %ls"),   &raw mut name  as *mut u16 ,   &raw mut size  as *mut u16 ,   &raw mut width  as *mut u16 ,  if  ((*d).path as i32) != 0  { wide_ptr!("Offset from path") } else { (if  (is(item, c"type".as_ptr().cast_mut(), c"crown".as_ptr().cast_mut()) as i32) != 0  { wide_ptr!("Offset from ceiling") } else { wide_ptr!("Offset from floor") }) } ,   &raw mut offset  as *mut u16 ,   &raw mut base  as *mut u16 );
        }
    }
    SetDlgItemTextW((*d).h, 20, &raw mut details as *mut u16);
    let mut status: [u16; 96] = [0; 96];
    swprintf(
        &raw mut status as *mut u16,
        (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d %ls%ls"),
        n,
        if ((*d).covering as i32) != 0 {
            wide_ptr!("wall covering")
        } else {
            wide_ptr!("molding")
        },
        if n == 1 {
            wide_ptr!("")
        } else {
            wide_ptr!("s")
        },
    );
    SetDlgItemTextW((*d).h, 21, &raw mut status as *mut u16);
    InvalidateRect(GetDlgItem((*d).h, 19), null_mut::<tagRECT>(), 0);
}

unsafe fn trim_reload(d: *mut TrimEditor, mut focus: i32) {
    (*d).loading = true;
    let list: *mut c_void = (*d).grid;
    SendMessageW(list, 11u32, 0u64, 0i64);
    (SendMessageW(list, (4096 + 9) as u32, 0u64, 0i64) as i32);
    {
        let mut i: i32 = 0;
        while i < count((*d).items) {
            {
                let item: *mut Json = at((*d).items, i);
                let mut type_: [u16; 256] = [0; 256];
                let mut name: [u16; 256] = [0; 256];
                let mut a: [u16; 96] = [0; 96];
                let mut b: [u16; 96] = [0; 96];
                let mut c: [u16; 96] = [0; 96];
                if (*d).covering {
                    let material0: *mut Json =
                        catalog_material(plan(), text(item, c"material".as_ptr().cast_mut()));
                    wide(
                        &raw mut type_ as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        text(item, c"name".as_ptr().cast_mut()),
                    );
                    wide(
                        &raw mut name as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        if (*text(material0, c"name".as_ptr().cast_mut()) as i32) != 0 {
                            text(material0, c"name".as_ptr().cast_mut())
                        } else {
                            text(item, c"material".as_ptr().cast_mut())
                        },
                    );
                    trim_length(
                        &raw mut a as *mut u16,
                        num(item, c"bottom".as_ptr().cast_mut()),
                    );
                    if num(item, c"height".as_ptr().cast_mut()) > 0.0f64 {
                        trim_length(
                            &raw mut b as *mut u16,
                            num(item, c"height".as_ptr().cast_mut()),
                        );
                    } else {
                        wcscpy(&raw mut b as *mut u16, wide_ptr!("To ceiling"));
                    }
                    trim_length(
                        &raw mut c as *mut u16,
                        number(item, c"thickness".as_ptr().cast_mut(), 0.375f64),
                    );
                } else {
                    let pr: *mut Json =
                        profile_by_id(app.lib, text(item, c"profile".as_ptr().cast_mut()));
                    wide(
                        &raw mut type_ as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        *(&raw mut names as *mut *mut i8).offset(kind_index(item) as isize),
                    );
                    wide(
                        &raw mut name as *mut u16,
                        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                        if !pr.is_null() {
                            text(pr, c"label".as_ptr().cast_mut())
                        } else {
                            text(item, c"profile".as_ptr().cast_mut())
                        },
                    );
                    trim_length(
                        &raw mut a as *mut u16,
                        num(item, c"height".as_ptr().cast_mut()),
                    );
                    trim_length(
                        &raw mut b as *mut u16,
                        num(item, c"vOffset".as_ptr().cast_mut()),
                    );
                    trim_length(
                        &raw mut c as *mut u16,
                        num(item, c"hOffset".as_ptr().cast_mut()),
                    );
                }
                let mut cells: [*mut u16; 5] = [
                    &raw mut type_ as *mut u16,
                    &raw mut name as *mut u16,
                    &raw mut a as *mut u16,
                    &raw mut b as *mut u16,
                    &raw mut c as *mut u16,
                ];
                report_row(
                    list,
                    &raw mut cells as *mut *mut u16,
                    ((size_of::<[*mut u16; 5]>() / size_of::<*mut u16>()) as i32),
                );
            }
            i += 1;
        }
    }
    if count((*d).items) != 0 {
        focus = clamp(focus as f64, 0.0f64, (count((*d).items) - 1) as f64) as i32;
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                focus as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(list, (4096 + 67) as u32, 0u64, focus as i64) as i32);
        (SendMessageW(
            list,
            (4096 + 19) as u32,
            focus as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    SendMessageW(list, 11u32, 1u64, 0i64);
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    (*d).loading = false;
    trim_update(d);
}

unsafe fn choose_covering(owner: *mut c_void) -> *mut Json {
    let rows: *mut Json = get(trim_data(app.lib), c"coverings".as_ptr().cast_mut());
    let k: i32 = choose_item(
        owner,
        wide_ptr!("Wall Coverings"),
        rows,
        0,
        wide_ptr!("Use"),
    );
    return copy(get(at(rows, k), c"covering".as_ptr().cast_mut()));
}

unsafe fn trim_action(d: *mut TrimEditor, cmd: i32) {
    let h: *mut c_void = (*d).h;
    if cmd < 12 || cmd > 18 || IsWindowEnabled(GetDlgItem(h, cmd)) == 0 {
        return;
    }
    let mut k: i32 = (*d).index;
    let list: *mut Json = (*d).items;
    let item: *mut Json = at(list, k);
    if cmd != 12 && item.is_null() {
        return;
    }
    if cmd == 12 {
        let mut course: *mut Json = null_mut::<Json>();
        if (*d).covering {
            course = choose_covering(h);
        } else {
            let pr: *mut Json = pick_profile(h, null_mut::<i8>());
            if !pr.is_null() {
                let kind: i32 = profile_kind(pr);
                let offset: f64 = if kind == 1 && !(*d).path {
                    number(
                        get(settings(plan()), c"moldings".as_ptr().cast_mut()),
                        c"chairRailHeight".as_ptr().cast_mut(),
                        34.0f64,
                    )
                } else {
                    0.0f64
                };
                course = profile_item(pr, kind, num(pr, c"size".as_ptr().cast_mut()), offset);
            }
        }
        if course.is_null() {
            return;
        }
        k = count(list);
        push(list, course);
    } else if cmd == 13 {
        if !trim_options(d, item) {
            return;
        }
    } else if cmd == 14 {
        k = count(list);
        push(list, copy(item));
    } else if cmd == 15 {
        if (*d).covering {
            let next: *mut Json = choose_covering(h);
            if next.is_null() {
                return;
            }
            drop(item);
            (*(*list).child.offset(k as isize)) = next;
        } else {
            let pr: *mut Json = pick_profile(h, text(item, c"profile".as_ptr().cast_mut()));
            if pr.is_null() {
                return;
            }
            setstr(item, c"profile".as_ptr().cast_mut(), id(pr));
            setnum(
                item,
                c"height".as_ptr().cast_mut(),
                num(pr, c"size".as_ptr().cast_mut()),
            );
            unset(item, c"width".as_ptr().cast_mut());
        }
    } else if cmd == 16 {
        remove_at(list, k);
        if k != 0 {
            k -= 1;
        }
    } else {
        let dest: i32 = k + (if cmd == 17 { (-1i32) } else { 1 });
        if at(list, dest).is_null() {
            return;
        }
        (*(*list).child.offset(k as isize)) = *(*list).child.offset(dest as isize);
        (*(*list).child.offset(dest as isize)) = item;
        k = dest;
    }
    trim_reload(d, k);
}

unsafe extern "C" fn trim_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut TrimEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut TrimEditor);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 13] = unsafe {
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
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 17,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 21,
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
        d = lp as *mut TrimEditor;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).h = h;
        (*d).grid = GetDlgItem(h, 10);
        (*d).loading = true;
        if (*d).covering {
            SetWindowTextW(h, wide_ptr!("Wall Coverings"));
        }
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 13]>() / size_of::<DialogAnchor>()) as i32),
        );
        (SendMessageW(
            (*d).grid,
            (4096 + 54) as u32,
            0u64,
            (((1 | 32) | 16384) | 65536) as i64,
        ) as u32);
        trim_columns(d);
        trim_reload(d, 0);
        SetFocus((*d).grid);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            trim_columns(d);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 19u64 {
        let item: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        profile_shape(
            (*item).hDC,
            (*item).rcItem,
            (*d).items,
            (*d).index,
            at((*d).items, (*d).index),
            (*d).covering,
        );
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).loading {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).code == (-101i32 as u32) {
            trim_update(d);
        }
        if (*n).code == (-3i32 as u32) && (*(n as *mut tagNMITEMACTIVATE)).iItem >= 0 {
            trim_action(d, 13);
        }
        if (*n).code == (-155i32 as u32) {
            let key: u16 = (*(n as *mut tagLVKEYDOWN)).wVKey;
            if (key as i32) == 46 {
                trim_action(d, 16);
            }
            if (key as i32) == 45 {
                trim_action(d, 12);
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
        return 1i64;
    }
    trim_action(d, cmd);
    return 1i64;
}

unsafe fn trim_list(owner: *mut c_void, list: *mut Json, covering: bool, path: bool) -> bool {
    if list.is_null() || (*list).kind != ARRAY {
        return false;
    }
    let mut d: TrimEditor = TrimEditor {
        items: copy(list),
        covering: covering,
        path: path,
        ..zeroed()
    };
    let ok: bool = native_dialog(
        app.instance,
        (226u16 as u64) as *mut u16,
        owner,
        trim_dialog as *mut c_void,
        &raw mut d as i64,
    ) == 1i64;
    if ok {
        let temp: Json = *list;
        (*list) = *d.items;
        (*d.items) = temp;
    }
    drop(d.items);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn edit_molding_list(list: *mut Json, covering: bool) -> bool {
    return trim_list(app.main, list, covering, false);
}

unsafe fn selected_room() -> i32 {
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            {
                let index: i32 = room_index(selected_at(i));
                if can_trim(index) {
                    return index;
                }
            }
            i += 1;
        }
    }
    return if selection_count() != 0 {
        (-1i32)
    } else {
        room_at(&raw mut app.faces, app.mouse)
    };
}

unsafe fn can_trim(index: i32) -> bool {
    return (index >= 0
        && index < app.faces.n
        && !layer_locked(c"rooms".as_ptr().cast_mut())
        && !layer_locked(c"moldings".as_ptr().cast_mut())
        && !item_locked((*app.faces.room.offset(index as isize)).tag));
}

unsafe fn changed_profiles(tag: *mut Json, choices: *mut Json) -> *mut Json {
    let defaults: *mut Json = type_moldings(app.lib, plan(), tag);
    let old: *mut Json = room_moldings(app.lib, plan(), tag);
    let out: *mut Json = node(ARRAY);
    {
        let mut k: i32 = 0;
        'cycle1: while k < 3 {
            {
                let key: *mut i8 = text(
                    choices,
                    *(&raw mut types as *mut *mut i8).offset(k as isize),
                );
                if strcmp(key, c"none".as_ptr().cast_mut()) == 0 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let pr: *mut Json = profile_by_id(app.lib, key);
                if !pr.is_null() && profile_kind(pr) == k {
                    let mut y: f64 = if k == 1 {
                        number(
                            get(settings(plan()), c"moldings".as_ptr().cast_mut()),
                            c"chairRailHeight".as_ptr().cast_mut(),
                            34.0f64,
                        )
                    } else {
                        0.0f64
                    };
                    {
                        let mut i: i32 = 0;
                        'cycle2: while i < count(old) {
                            if kind_index(at(old, i)) == k {
                                y = number(at(old, i), c"vOffset".as_ptr().cast_mut(), y);
                                break 'cycle2;
                            }
                            i += 1;
                        }
                    }
                    push(
                        out,
                        profile_item(pr, k, num(pr, c"size".as_ptr().cast_mut()), y),
                    );
                } else {
                    let items: *mut Json = if strcmp(key, c"default".as_ptr().cast_mut()) == 0 {
                        defaults
                    } else {
                        old
                    };
                    {
                        let mut i: i32 = 0;
                        while i < count(items) {
                            if kind_index(at(items, i)) == k {
                                push(out, copy(at(items, i)));
                            }
                            i += 1;
                        }
                    }
                }
            }
            k += 1;
        }
    }
    drop(defaults);
    drop(old);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn can_trim_rooms() -> bool {
    return selection_count() != 0 && selected_room() >= 0;
}

#[no_mangle]
pub unsafe extern "C" fn apply_room_moldings(choices: *mut Json) -> bool {
    let mut edit: bool = false;
    let mut any: bool = false;
    {
        let mut k: i32 = 0;
        'cycle1: while k < 3 {
            {
                let key: *mut i8 = text(
                    choices,
                    *(&raw mut types as *mut *mut i8).offset(k as isize),
                );
                if (*key) == 0 || strcmp(key, c"keep".as_ptr().cast_mut()) == 0 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let pr: *mut Json = profile_by_id(app.lib, key);
                if !(strcmp(key, c"none".as_ptr().cast_mut()) == 0)
                    && !(strcmp(key, c"default".as_ptr().cast_mut()) == 0)
                    && (pr.is_null() || profile_kind(pr) != k)
                {
                    return false;
                }
                edit = true;
            }
            k += 1;
        }
    }
    if !choices.is_null() && !edit && !flag(choices, c"_individual".as_ptr().cast_mut()) {
        return false;
    }
    let n: i32 = selection_count();
    {
        let mut i: i32 = 0;
        'cycle2: while i < (if n != 0 { n } else { 1 }) {
            {
                let index: i32 = room_index(if n != 0 {
                    selected_at(i)
                } else {
                    null_mut::<Json>()
                });
                if !can_trim(index) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut tag: *mut Json = (*app.faces.room.offset(index as isize)).tag;
                if choices.is_null() {
                    if get(tag, c"moldingList".as_ptr().cast_mut()).is_null()
                        && get(tag, c"moldings".as_ptr().cast_mut()).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    unset(tag, c"moldingList".as_ptr().cast_mut());
                } else {
                    let list: *mut Json = changed_profiles(tag, choices);
                    if (flag(choices, c"_individual".as_ptr().cast_mut()) as i32) != 0
                        && !edit_molding_list(list, false)
                    {
                        drop(list);
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    tag = stored_room(index);
                    put(tag, c"moldingList".as_ptr().cast_mut(), list);
                }
                unset(tag, c"moldings".as_ptr().cast_mut());
                any = true;
            }
            i += 1;
        }
    }
    return any;
}

unsafe fn rooms_dialog(index: i32, covers: bool, reset: bool) {
    if !can_trim(index) {
        notice(wide_ptr!("Select an unlocked room first."));
        return;
    }
    if reset {
        if apply_room_moldings(null_mut::<Json>()) {
            changed(true);
        }
        return;
    }
    let n: i32 = selection_count();
    let mut rooms: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if can_trim(room_index(selected_at(i))) {
                rooms += 1;
            }
            i += 1;
        }
    }
    if covers {
        let mut list: *mut Json = copy(get(
            (*app.faces.room.offset(index as isize)).tag,
            c"wallCoverings".as_ptr().cast_mut(),
        ));
        if list.is_null() {
            list = node(ARRAY);
        }
        if edit_molding_list(list, true) {
            {
                let mut i: i32 = 0;
                while i < (if n != 0 { n } else { 1 }) {
                    {
                        let r: i32 = if n != 0 {
                            room_index(selected_at(i))
                        } else {
                            index
                        };
                        if can_trim(r) {
                            let tag: *mut Json = stored_room(r);
                            if count(list) != 0 {
                                put(tag, c"wallCoverings".as_ptr().cast_mut(), copy(list));
                            } else {
                                unset(tag, c"wallCoverings".as_ptr().cast_mut());
                            }
                        }
                    }
                    i += 1;
                }
            }
            changed(true);
        }
        drop(list);
        return;
    }
    let form: *mut Json = node(OBJECT);
    let profiles: *mut Json = get(trim_data(app.lib), c"profiles".as_ptr().cast_mut());
    let mut labels: [*mut u16; 3] = [
        wide_ptr!("Base molding"),
        wide_ptr!("Chair rail"),
        wide_ptr!("Crown molding"),
    ];
    let mut f: [Setting; 4] = [zeroed::<Setting>(); 4];
    let mut rows: [*mut Json; 3] = [null_mut::<Json>(); 3];
    {
        let mut k: i32 = 0;
        while k < 3 {
            {
                (*(&raw mut rows as *mut *mut Json).offset(k as isize)) = node(ARRAY);
                setstr(
                    list_row(
                        *(&raw mut rows as *mut *mut Json).offset(k as isize),
                        c"No change".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    c"keep".as_ptr().cast_mut(),
                );
                setstr(
                    list_row(
                        *(&raw mut rows as *mut *mut Json).offset(k as isize),
                        c"Room type default".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    c"default".as_ptr().cast_mut(),
                );
                setstr(
                    list_row(
                        *(&raw mut rows as *mut *mut Json).offset(k as isize),
                        c"None".as_ptr().cast_mut(),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    c"none".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    while j < count(profiles) {
                        {
                            let pr: *mut Json = at(profiles, j);
                            if profile_kind(pr) == k {
                                setstr(
                                    list_row(
                                        *(&raw mut rows as *mut *mut Json).offset(k as isize),
                                        text(pr, c"label".as_ptr().cast_mut()),
                                        null_mut::<i8>(),
                                    ),
                                    c"id".as_ptr().cast_mut(),
                                    id(pr),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                setstr(
                    form,
                    *(&raw mut types as *mut *mut i8).offset(k as isize),
                    c"keep".as_ptr().cast_mut(),
                );
                (*(&raw mut f as *mut Setting).offset(k as isize)) = Setting {
                    page: wide_ptr!("Moldings"),
                    path: *(&raw mut types as *mut *mut i8).offset(k as isize),
                    label: *(&raw mut labels as *mut *mut u16).offset(k as isize),
                    type_: CHOICE,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: 0.0f64,
                    options: null_mut::<i8>(),
                    items: *(&raw mut rows as *mut *mut Json).offset(k as isize),
                };
            }
            k += 1;
        }
    }
    (*(&raw mut f as *mut Setting).offset(3isize)) = Setting {
        page: wide_ptr!("Moldings"),
        path: c"_individual".as_ptr().cast_mut(),
        label: wide_ptr!("Edit individual moldings"),
        type_: CHECK_BOX,
        ..zeroed()
    };
    let mut title: [u16; 96] = [
        82u16, 111, 111, 109, 32, 77, 111, 108, 100, 105, 110, 103, 115, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    if rooms > 1 {
        swprintf_s(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 96]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Moldings of %d Rooms"),
            rooms,
        );
    }
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: form,
        fields: &raw mut f as *mut Setting,
        count: if rooms > 1 { 3 } else { 4 },
        ..zeroed()
    };
    if (inspect_settings(&raw mut ui) as i32) != 0 && (apply_room_moldings(form) as i32) != 0 {
        changed(true);
    }
    {
        let mut k: i32 = 0;
        while k < 3 {
            drop(*(&raw mut rows as *mut *mut Json).offset(k as isize));
            k += 1;
        }
    }
    drop(form);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct EdgeSelection {
    pub layout: DialogLayout,
    pub points: *mut Json,
    pub grid: *mut c_void,
    pub n: i32,
    pub hidden: *mut bool,
    pub busy: bool,
}
unsafe fn edge_length(points: *mut Json, k: i32) -> f64 {
    if k < 0 || k >= count(points) {
        return 0.0f64;
    }
    let a: V = xy(at(points, k));
    let b: V = xy(at(points, (k + 1) % count(points)));
    return dist(a, b);
}

unsafe fn edge_count(points: *mut Json, closed: bool) -> i32 {
    let n: i32 = count(points);
    return (if n < 2 {
        0
    } else {
        (if (closed as i32) != 0 && n >= 3 {
            n
        } else {
            (n - 1)
        })
    });
}

unsafe fn edge_text(points: *mut Json, hidden: *mut bool, n: i32, out: *mut i8) {
    let mut shown: i32 = 0;
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            if !(*hidden.offset(i as isize)) {
                shown += 1;
                total += edge_length(points, i);
            }
            i += 1;
        }
    }
    let mut length0: [i8; 64] = [0; 64];
    plan_length(&raw mut length0 as *mut i8, total, plan());
    snprintf(
        out,
        128usize,
        c"%d of %d edges, %s".as_ptr().cast_mut(),
        shown,
        n,
        &raw mut length0 as *mut i8,
    );
}

unsafe fn draw_edges(e: *mut EdgeSelection, dc: *mut c_void, mut r: tagRECT) {
    theme_fill(dc, &raw mut r, ui_palette.field);
    let mut b: Bounds = zeroed::<Bounds>();
    let points: *mut Json = (*e).points;
    {
        let mut i: i32 = 0;
        while i < count(points) {
            include(&raw mut b, xy(at(points, i)));
            i += 1;
        }
    }
    if !b.valid {
        return;
    }
    let saved: i32 = SaveDC(dc);
    let selected0: i32 = (SendMessageW(
        (*e).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
    let scale: f64 = fmin(
        (((r.right - r.left) as f64) - 44.0f64) / fmax(1.0f64, b.hi.x - b.lo.x),
        (((r.bottom - r.top) as f64) - 44.0f64) / fmax(1.0f64, b.hi.y - b.lo.y),
    );
    let mid: V = mul(add(b.lo, b.hi), 0.5f64);
    let center: V = v(
        ((r.left + r.right) as f64) * 0.5f64,
        ((r.bottom + r.top) as f64) * 0.5f64,
    );
    IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
    let hidden: *mut c_void = CreatePen(2, 1, ui_palette.muted);
    let normal: *mut c_void = CreatePen(0, 2, ui_palette.text);
    let active: *mut c_void = CreatePen(0, 4, ui_palette.accent);
    SelectObject(
        dc,
        SendMessageW((*e).grid, 49u32, 0u64, 0i64) as *mut c_void,
    );
    SetBkMode(dc, 1);
    {
        let mut k: i32 = 0;
        'cycle2: while k <= (*e).n {
            {
                let last: bool = k == (*e).n;
                let i: i32 = if (last as i32) != 0 { selected0 } else { k };
                if i < 0 || i >= (*e).n || (!last && i == selected0) {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let a: V = add(center, mul(sub(xy(at(points, i)), mid), scale));
                let b0: V = add(
                    center,
                    mul(sub(xy(at(points, (i + 1) % count(points))), mid), scale),
                );
                SelectObject(
                    dc,
                    if (last as i32) != 0 {
                        active
                    } else {
                        (if (*(*e).hidden.offset(i as isize) as i32) != 0 {
                            hidden
                        } else {
                            normal
                        })
                    },
                );
                MoveToEx(
                    dc,
                    round(a.x) as i32,
                    round(a.y) as i32,
                    null_mut::<tagPOINT>(),
                );
                LineTo(dc, round(b0.x) as i32, round(b0.y) as i32);
                if ((last as i32) != 0 || ((*e).n <= 40 && dist(a, b0) > 34.0f64)) {
                    SetTextColor(
                        dc,
                        if (last as i32) != 0 {
                            ui_palette.accent
                        } else {
                            ui_palette.muted
                        },
                    );
                    let mut name: [u16; 32] = [0; 32];
                    swprintf(
                        &raw mut name as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d"),
                        i + 1,
                    );
                    let pos: V = add(
                        mul(add(a, b0), 0.5f64),
                        mul(perp(unit(sub(b0, a))), 13.0f64),
                    );
                    let mut box_: tagRECT = tagRECT {
                        left: (pos.x as i32) - 34,
                        top: (pos.y as i32) - 10,
                        right: (pos.x as i32) + 34,
                        bottom: (pos.y as i32) + 10,
                    };
                    DrawTextW(
                        dc,
                        &raw mut name as *mut u16,
                        -1i32,
                        &raw mut box_,
                        (((1 | 32) | 4) | 2048) as u32,
                    );
                }
            }
            k += 1;
        }
    }
    RestoreDC(dc, saved);
    DeleteObject(active);
    DeleteObject(normal);
    DeleteObject(hidden);
}

unsafe fn edge_update(h: *mut c_void, e: *mut EdgeSelection) {
    let mut text0: [i8; 128] = [0; 128];
    let mut label: [u16; 128] = [0; 128];
    edge_text((*e).points, (*e).hidden, (*e).n, &raw mut text0 as *mut i8);
    wide(
        &raw mut label as *mut u16,
        ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32),
        &raw mut text0 as *mut i8,
    );
    SetDlgItemTextW(h, 14, &raw mut label as *mut u16);
    InvalidateRect(GetDlgItem(h, 11), null_mut::<tagRECT>(), 0);
}

unsafe fn edge_columns(list: *mut c_void) {
    let mut columns: [*mut u16; 2] = [wide_ptr!("Edge"), wide_ptr!("Length")];
    let mut widths: [i32; 2] = [44, 56];
    fit_report_columns(
        list,
        &raw mut columns as *mut *mut u16,
        &raw mut widths as *mut i32,
        2,
    );
}

unsafe extern "C" fn edge_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut EdgeSelection = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut EdgeSelection);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 7] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 11,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_Y | GROW_X,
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
        e = lp as *mut EdgeSelection;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        let list: *mut c_void = {
            let value = GetDlgItem(h, 10);
            (*e).grid = value;
            value
        };
        (*e).busy = true;
        init_dialog_layout(
            h,
            &raw mut (*e).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 7]>() / size_of::<DialogAnchor>()) as i32),
        );
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            (((32 | 4) | 16384) | 65536) as i64,
        ) as u32);
        edge_columns(list);
        SendMessageW(list, (4096 + 47) as u32, (*e).n as u64, 0i64);
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                {
                    let mut name: [u16; 24] = [0; 24];
                    let mut length0: [u16; 96] = [0; 96];
                    swprintf(
                        &raw mut name as *mut u16,
                        (((size_of::<[u16; 24]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d"),
                        i + 1,
                    );
                    trim_length(&raw mut length0 as *mut u16, edge_length((*e).points, i));
                    let mut cells: [*mut u16; 2] =
                        [&raw mut name as *mut u16, &raw mut length0 as *mut u16];
                    report_row(list, &raw mut cells as *mut *mut u16, 2);
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.stateMask = 61440u32;
                        _macro_lvi.state = (((if !(*(*e).hidden.offset(i as isize)) {
                            2
                        } else {
                            1
                        }) << 12) as u32);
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
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(list, (4096 + 43) as u32, 0u64, &raw mut _macro_lvi as i64);
        }
        (*e).busy = false;
        edge_update(h, e);
        return 1i64;
    }
    if e.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*e).layout, msg, wp, lp) {
        if msg == 5u32 {
            edge_columns((*e).grid);
        }
        return 1i64;
    }
    if msg == 43u32 && wp == 11u64 {
        let di: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        draw_edges(e, (*di).hDC, (*di).rcItem);
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*e).busy {
        let v0: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
        if ((*v0).hdr.code == (-101i32 as u32)
            && ((*v0).uChanged & 8u32) != 0
            && (*v0).iItem >= 0
            && (*v0).iItem < (*e).n)
        {
            (*(*e).hidden.offset((*v0).iItem as isize)) =
                ((SendMessageW((*e).grid, (4096 + 44) as u32, (*v0).iItem as u64, 61440i64)
                    as u32)
                    >> 12)
                    - 1u32
                    == 0u32;
            edge_update(h, e);
        }
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, ((cmd == 1) as i32) as i64);
        return 1i64;
    }
    if cmd == 12 || cmd == 13 {
        (*e).busy = true;
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                {
                    (*(*e).hidden.offset(i as isize)) = cmd == 13;
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.stateMask = 61440u32;
                        _macro_lvi.state = (((if cmd == 12 { 2 } else { 1 }) << 12) as u32);
                        SendMessageW(
                            (*e).grid,
                            (4096 + 43) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                i += 1;
            }
        }
        (*e).busy = false;
        edge_update(h, e);
        return 1i64;
    }
    return 0i64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PathOptions {
    pub draft: *mut Json,
    pub summary: [i8; 128],
    pub courses: [i8; 96],
}
unsafe fn path_summary(p: *mut PathOptions, changes: *mut Json) {
    let pts: *mut Json = get((*p).draft, c"pts".as_ptr().cast_mut());
    let skip: *mut Json = get(
        if !get(changes, c"skip".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*p).draft
        },
        c"skip".as_ptr().cast_mut(),
    );
    let n: i32 = edge_count(
        pts,
        option(
            changes,
            c"closed".as_ptr().cast_mut(),
            flag((*p).draft, c"closed".as_ptr().cast_mut()),
        ),
    );
    let hidden: *mut bool = edge_flags(skip, n);
    edge_text(pts, hidden, n, &raw mut (*p).summary as *mut i8);
    free(hidden as *mut c_void);
    let size: i32 = count(get(
        if !get(changes, c"items".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*p).draft
        },
        c"items".as_ptr().cast_mut(),
    ));
    snprintf(
        &raw mut (*p).courses as *mut i8,
        size_of::<[i8; 96]>(),
        c"%d molding%s".as_ptr().cast_mut(),
        size,
        if size == 1 {
            c"".as_ptr().cast_mut()
        } else {
            c"s".as_ptr().cast_mut()
        },
    );
}

unsafe extern "C" fn path_edited(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let p: *mut PathOptions = context as *mut PathOptions;
    let draft: *mut Json = (*p).draft;
    if flag(edits, c"_profiles".as_ptr().cast_mut()) {
        unset(edits, c"_profiles".as_ptr().cast_mut());
        let mut items: *mut Json = copy(get(
            if !get(edits, c"items".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                draft
            },
            c"items".as_ptr().cast_mut(),
        ));
        if items.is_null() {
            items = node(ARRAY);
        }
        if trim_list(h, items, false, true) {
            put(edits, c"items".as_ptr().cast_mut(), items);
        } else {
            drop(items);
        }
    }
    if flag(edits, c"_edges".as_ptr().cast_mut()) {
        unset(edits, c"_edges".as_ptr().cast_mut());
        let pts: *mut Json = get(draft, c"pts".as_ptr().cast_mut());
        let n: i32 = edge_count(
            pts,
            option(
                edits,
                c"closed".as_ptr().cast_mut(),
                flag(draft, c"closed".as_ptr().cast_mut()),
            ),
        );
        let mut e: EdgeSelection = EdgeSelection {
            points: pts,
            n: n,
            hidden: edge_flags(
                get(
                    if !get(edits, c"skip".as_ptr().cast_mut()).is_null() {
                        edits
                    } else {
                        draft
                    },
                    c"skip".as_ptr().cast_mut(),
                ),
                n,
            ),
            ..zeroed()
        };
        if native_dialog(
            app.instance,
            (227u16 as u64) as *mut u16,
            h,
            edge_dialog as *mut c_void,
            &raw mut e as i64,
        ) == 1i64
        {
            let skip: *mut Json = put(edits, c"skip".as_ptr().cast_mut(), node(ARRAY));
            {
                let mut i: i32 = 0;
                while i < n {
                    if *e.hidden.offset(i as isize) {
                        push_number(skip, i as f64);
                    }
                    i += 1;
                }
            }
        }
        free(e.hidden as *mut c_void);
    }
    if flag(edits, c"_allEdges".as_ptr().cast_mut()) {
        unset(edits, c"_allEdges".as_ptr().cast_mut());
        put(edits, c"skip".as_ptr().cast_mut(), node(ARRAY));
    }
    path_summary(p, edits);
    refresh_inspector_field(h, c"_length".as_ptr().cast_mut());
    refresh_inspector_field(h, c"_courses".as_ptr().cast_mut());
    enable_inspector_field(
        h,
        c"_allEdges".as_ptr().cast_mut(),
        count(get(
            if !get(edits, c"skip".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                draft
            },
            c"skip".as_ptr().cast_mut(),
        )) > 0,
    );
}

#[no_mangle]
pub unsafe extern "C" fn trim_specification(o: *mut Json) -> bool {
    if o.is_null()
        || !(strcmp(
            entity_group(plan(), o),
            c"moldingPolylines".as_ptr().cast_mut(),
        ) == 0)
    {
        return false;
    }
    let draft: *mut Json = copy(o);
    let materials: *mut Json = finish_choices(
        c"Use molding default".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
    );
    if get(draft, c"material".as_ptr().cast_mut()).is_null() {
        setstr(
            draft,
            c"material".as_ptr().cast_mut(),
            c"".as_ptr().cast_mut(),
        );
    }
    let mut context: PathOptions = PathOptions {
        draft: draft,
        ..zeroed()
    };
    path_summary(&raw mut context, null_mut::<Json>());
    let mut f: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Path"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1200i32 as f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"flip".as_ptr().cast_mut(),
            label: wide_ptr!("Reverse profile side"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Molding length"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut context.summary as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_edges".as_ptr().cast_mut(),
            label: wide_ptr!("Edges"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Choose Edges...".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_allEdges".as_ptr().cast_mut(),
            label: wide_ptr!("Visibility"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Molding on Every Edge".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_courses".as_ptr().cast_mut(),
            label: wide_ptr!("Profiles"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut context.courses as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"_profiles".as_ptr().cast_mut(),
            label: wide_ptr!("Moldings"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Edit Moldings...".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"closed".as_ptr().cast_mut(),
            label: wide_ptr!("Closed path"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Molding Polyline"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32)
            - ((count(get(o, c"pts".as_ptr().cast_mut())) < 3) as i32)),
        context: &raw mut context as *mut c_void,
        on_edit: path_edited as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        merge_fields(o, draft);
        if count(get(o, c"skip".as_ptr().cast_mut())) == 0 {
            unset(o, c"skip".as_ptr().cast_mut());
        }
        let m: *mut i8 = text(draft, c"material".as_ptr().cast_mut());
        if (*m) == 0 {
            unset(o, c"material".as_ptr().cast_mut());
        }
        changed(
            strncmp(m, c"user:".as_ptr().cast_mut(), 5usize) != 0
                || (catalog_install(plan(), catalog_material(plan(), m)) as i32) != 0,
        );
    }
    drop(draft);
    release_finish_choices(materials);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MoldingChoice {
    pub options: *mut Json,
    pub current: *mut Json,
}
unsafe extern "C" fn conversion_height(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let d: *mut MoldingChoice = context as *mut MoldingChoice;
    if get(edits, c"source".as_ptr().cast_mut()).is_null() {
        return;
    }
    let option0: *mut Json = find_id((*d).options, text(edits, c"source".as_ptr().cast_mut()));
    if option0.is_null() || option0 == (*d).current {
        return;
    }
    (*d).current = option0;
    if !get(option0, c"height".as_ptr().cast_mut()).is_null() {
        setnum(
            edits,
            c"height".as_ptr().cast_mut(),
            num(option0, c"height".as_ptr().cast_mut()),
        );
        refresh_inspector_field(h, c"height".as_ptr().cast_mut());
    }
}

unsafe fn convert_room(idx: i32) {
    if !can_trim(idx) {
        notice(wide_ptr!(
            "Select an unlocked room and check the Rooms and Moldings layers."
        ));
        return;
    }
    let p: *mut Json = plan();
    let tag: *mut Json = (*app.faces.room.offset(idx as isize)).tag;
    let list: *mut Json = room_moldings(app.lib, p, tag);
    let rows: *mut Json = node(ARRAY);
    let mut s: Scene = Scene {
        lib: app.lib,
        plan: p,
        level: floor_data(),
        faces: &raw mut app.faces,
        room: idx,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let item: *mut Json = at(list, i);
                let x: Section = section(&raw mut s, item, null_mut::<Json>());
                if x.n == 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut runs: Runs = room_runs(&raw mut s, x.bottom, x.top, null_mut::<i32>());
                let placed: bool = runs.count > 0;
                release_runs(&raw mut runs);
                if !placed {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut key: [i8; 32] = [0; 32];
                let mut label: [i8; 256] = [0; 256];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%d".as_ptr().cast_mut(),
                    i,
                );
                snprintf(
                    &raw mut label as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%s - %s".as_ptr().cast_mut(),
                    *(&raw mut names as *mut *mut i8).offset(kind_index(item) as isize),
                    text(x.profile, c"label".as_ptr().cast_mut()),
                );
                let row: *mut Json = list_row(rows, &raw mut label as *mut i8, null_mut::<i8>());
                setstr(row, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                setnum(
                    row,
                    c"height".as_ptr().cast_mut(),
                    x.z - room_floor_offset(tag),
                );
                setnum(row, c"source".as_ptr().cast_mut(), i as f64);
            }
            i += 1;
        }
    }
    setstr(
        list_row(rows, c"Blank molding".as_ptr().cast_mut(), null_mut::<i8>()),
        c"id".as_ptr().cast_mut(),
        c"blank".as_ptr().cast_mut(),
    );
    let opt: *mut Json = node(OBJECT);
    setstr(opt, c"source".as_ptr().cast_mut(), id(at(rows, 0)));
    setnum(
        opt,
        c"height".as_ptr().cast_mut(),
        num(at(rows, 0), c"height".as_ptr().cast_mut()),
    );
    let mut ctx: MoldingChoice = MoldingChoice {
        options: rows,
        current: at(rows, 0),
    };
    let mut fields: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Convert Molding"),
            path: c"source".as_ptr().cast_mut(),
            label: wide_ptr!("Convert molding"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Convert Molding"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height above room floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -600i32 as f64,
            max: 1200.0f64,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Make Room Molding Polyline"),
        target: opt,
        fields: &raw mut fields as *mut Setting,
        count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
        context: &raw mut ctx as *mut c_void,
        on_edit: conversion_height as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let start: i32 = count(get(p, c"moldingPolylines".as_ptr().cast_mut()));
        let choice: *mut Json = find_id(rows, text(opt, c"source".as_ptr().cast_mut()));
        let item: i32 = number(choice, c"source".as_ptr().cast_mut(), -1i32 as f64) as i32;
        let path: *mut Json = molding_room_path(
            p,
            floor_data(),
            &raw mut app.faces,
            idx,
            num(opt, c"height".as_ptr().cast_mut()),
            item,
        );
        if !path.is_null() {
            select_one(path);
            let paths: *mut Json = get(p, c"moldingPolylines".as_ptr().cast_mut());
            {
                let mut j: i32 = start + 1;
                while j < count(paths) {
                    toggle_selection(at(paths, j));
                    j += 1;
                }
            }
            changed(true);
        } else {
            notice(wide_ptr!("No visible molding runs at this height."));
        }
    }
    drop(opt);
    drop(rows);
    drop(list);
}

unsafe fn line_profile() -> *mut Json {
    let mut name: *mut i8 = text(app.tool_options, c"profile".as_ptr().cast_mut());
    if (*name) == 0 {
        name = c"board-1x4".as_ptr().cast_mut();
    }
    let pr: *mut Json = profile_by_id(app.lib, name);
    return profile_item(
        pr,
        profile_kind(pr),
        num(pr, c"size".as_ptr().cast_mut()),
        0.0f64,
    );
}

unsafe fn create_molding(q: *mut Json, closed: bool) {
    let item: *mut Json = line_profile();
    let o: *mut Json = make_path(plan(), floor_data(), copy(q), closed, 0.0f64, item);
    drop(item);
    select_one(o);
    changed(true);
}

#[no_mangle]
pub unsafe extern "C" fn molding_draw(a: V, b: V) -> bool {
    let closed: bool = app.variant == MOLD_PATH;
    if !closed && app.variant != MOLD_LINE {
        return false;
    }
    if ((layer_locked(c"moldings".as_ptr().cast_mut()) as i32) != 0
        || (if (closed as i32) != 0 {
            ((fabs(a.x - b.x) < 1.0f64 || fabs(a.y - b.y) < 1.0f64) as i32)
        } else {
            ((dist(a, b) < 1.0f64) as i32)
        }) != 0)
    {
        return true;
    }
    let q: *mut Json = node(ARRAY);
    if closed {
        let x0: f64 = fmin(a.x, b.x);
        let y0: f64 = fmin(a.y, b.y);
        let x1: f64 = fmax(a.x, b.x);
        let y1: f64 = fmax(a.y, b.y);
        push(q, point(v(x0, y0)));
        push(q, point(v(x1, y0)));
        push(q, point(v(x1, y1)));
        push(q, point(v(x0, y1)));
    } else {
        push(q, point(a));
        push(q, point(b));
    }
    create_molding(q, closed);
    drop(q);
    return true;
}

unsafe fn change_profile(
    level: *mut Json,
    room: *mut Room,
    mut o: *mut Json,
    index: i32,
    pr: *mut Json,
    all: bool,
) -> bool {
    if o.is_null() && !room.is_null() {
        o = (*room).tag;
    }
    if (layer_locked(c"moldings".as_ptr().cast_mut()) as i32) != 0
        || (item_locked(o) as i32) != 0
        || ((o.is_null() || get(o, c"pts".as_ptr().cast_mut()).is_null())
            && (layer_locked(c"rooms".as_ptr().cast_mut()) as i32) != 0)
    {
        return false;
    }
    let draft: *mut Json = if !o.is_null() {
        null_mut::<Json>()
    } else {
        node(OBJECT)
    };
    let ok: bool =
        replace_moldings(plan(), if !o.is_null() { o } else { draft }, index, pr, all) > 0;
    if (ok as i32) != 0 && !draft.is_null() && !room.is_null() {
        o = tag_of(plan(), level, room);
        put(
            o,
            c"moldingList".as_ptr().cast_mut(),
            copy(get(draft, c"moldingList".as_ptr().cast_mut())),
        );
    }
    drop(draft);
    if !ok || o.is_null() {
        return false;
    }
    select_one(o);
    changed(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn molding_hit(hit: PaintHit) -> bool {
    if hit.molding < 1 || hit.level.is_null() {
        return false;
    }
    let pr: *mut Json = profile_by_id(
        app.lib,
        text(app.tool_options, c"profile".as_ptr().cast_mut()),
    );
    if pr.is_null() {
        return false;
    }
    if !hit.owner.is_null() {
        return change_profile(
            hit.level,
            null_mut::<Room>(),
            hit.owner,
            hit.molding - 1,
            pr,
            false,
        );
    }
    if hit.room < 0 {
        return false;
    }
    let mut f: Faces = detect(plan(), id(hit.level));
    let ok: bool = (hit.room < f.n
        && (change_profile(
            hit.level,
            f.room.offset(hit.room as isize),
            null_mut::<Json>(),
            hit.molding - 1,
            pr,
            false,
        ) as i32)
            != 0);
    free_faces(&raw mut f);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn molding_click(mut pos: V) -> bool {
    if corner_tool() {
        if layer_locked(c"corner-trim".as_ptr().cast_mut()) {
            status();
            return true;
        }
        let mut last: *mut Json = null_mut::<Json>();
        if place_corner_trims(
            plan(),
            floor_data(),
            &raw mut app.faces,
            app.variant == TRIM_QUOIN,
            &raw mut pos,
            &raw mut last,
        ) > 0
        {
            select_one(last);
            changed(true);
        } else if !last.is_null() {
            select_one(last);
            redraw();
        } else {
            notice(wide_ptr!("Click near the intersection of two walls."));
        }
        return true;
    }
    if app.variant != MOLD_REPLACE {
        return false;
    }
    let pr: *mut Json = profile_by_id(
        app.lib,
        text(app.tool_options, c"profile".as_ptr().cast_mut()),
    );
    let mut o: *mut Json = pick_molding(pos);
    let path: bool = (o != (null_mut::<c_void>() as *mut Json));
    let r: i32 = if (path as i32) != 0 {
        (-1i32)
    } else {
        room_at(&raw mut app.faces, pos)
    };
    if pr.is_null() || (!path && r < 0) {
        if !app.status.is_null() {
            SetWindowTextW(
                app.status,
                wide_ptr!("Click inside a room or on a molding path."),
            );
        }
        return true;
    }
    let room: *mut Room = (if (path as i32) != 0 {
        null_mut::<Room>()
    } else {
        app.faces.room.offset(r as isize)
    });
    if !room.is_null() {
        o = (*room).tag;
    }
    if (!room.is_null()
        && (!object_visible(plan(), o, c"rooms".as_ptr().cast_mut(), false)
            || (layer_locked(c"rooms".as_ptr().cast_mut()) as i32) != 0))
        || (item_locked(o) as i32) != 0
        || (layer_locked(c"moldings".as_ptr().cast_mut()) as i32) != 0
    {
        if !app.status.is_null() {
            SetWindowTextW(
                app.status,
                wide_ptr!("Choose a visible, unlocked room or molding."),
            );
        }
        return true;
    }
    let mut k: i32 = if (path as i32) != 0 && count(get(o, c"items".as_ptr().cast_mut())) == 1 {
        1
    } else {
        0
    };
    if keydown(16) {
        let list: *mut Json = if (path as i32) != 0 {
            copy(get(o, c"items".as_ptr().cast_mut()))
        } else {
            room_moldings(app.lib, plan(), o)
        };
        if count(list) == 0 {
            drop(list);
            if !app.status.is_null() {
                SetWindowTextW(app.status, wide_ptr!("This room or path has no moldings."));
            }
            return true;
        }
        let rows: *mut Json = node(ARRAY);
        list_row(
            rows,
            c"All profiles of the same type".as_ptr().cast_mut(),
            *(&raw mut names as *mut *mut i8).offset(profile_kind(pr) as isize),
        );
        item_rows(rows, list);
        k = choose_item(
            null_mut::<c_void>(),
            wide_ptr!("Replace Moldings"),
            rows,
            k,
            wide_ptr!("Replace"),
        );
        drop(list);
        drop(rows);
    }
    if k >= 0 && !change_profile(floor_data(), room, o, k - 1, pr, k == 0) && !app.status.is_null()
    {
        SetWindowTextW(
            app.status,
            wide_ptr!("No matching moldings need replacement. Shift-click to choose a profile."),
        );
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn molding_command(cmd: i32) -> bool {
    if cmd < TRIM_BOARDS || cmd > MOLD_COVERINGS {
        return false;
    }
    if cmd == MOLD_DEFAULTS {
        molding_default_page(null_mut::<u16>());
    } else if cmd == MOLD_ROOMS || cmd == MOLD_RESET || cmd == MOLD_COVERINGS {
        rooms_dialog(selected_room(), cmd == MOLD_COVERINGS, cmd == MOLD_RESET);
    } else if cmd == MOLD_ROOM_PATH {
        convert_room(selected_room());
    } else if cmd == MOLD_REPORT {
        let rows: *mut Json = molding_table(plan());
        if count(get(rows, c"rows".as_ptr().cast_mut())) != 0 {
            show_report(rows);
        } else {
            notice(wide_ptr!("No moldings on this plan."));
        }
        drop(rows);
    } else if cmd == TRIM_BOARDS || cmd == TRIM_QUOINS {
        if layer_locked(c"corner-trim".as_ptr().cast_mut()) {
            return true;
        }
        if place_corner_trims(
            plan(),
            floor_data(),
            &raw mut app.faces,
            cmd == TRIM_QUOINS,
            null_mut::<V>(),
            null_mut::<*mut Json>(),
        ) != 0
        {
            changed(true);
        } else {
            notice(wide_ptr!("No untrimmed exterior corners found."));
        }
    } else if cmd == TRIM_BOARD || cmd == TRIM_QUOIN {
        if app.view != PLAN_VIEW {
            show_view(PLAN_VIEW);
        }
        start_variant(SELECT_TOOL, cmd, null_mut::<Json>());
    } else if cmd == MOLD_REPLACE || cmd == MOLD_LINE || cmd == MOLD_PATH {
        let pr: *mut Json = choose_profile();
        if !pr.is_null() {
            let options: *mut Json = node(OBJECT);
            setstr(options, c"profile".as_ptr().cast_mut(), id(pr));
            if cmd == MOLD_PATH {
                start_variant(RECT_TOOL, cmd, options);
            } else {
                start_variant(
                    if cmd == MOLD_LINE {
                        LINE_TOOL
                    } else {
                        SELECT_TOOL
                    },
                    cmd,
                    options,
                );
            }
        }
    }
    return true;
}
