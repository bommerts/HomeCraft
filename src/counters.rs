use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Unit {
    pub c: Cabinet,
    pub fp: Footprint,
    pub box_: Bounds,
    pub root: i32,
    pub shared: u32,
    pub bridge: bool,
    pub filler: bool,
    pub bottom: f64,
    pub thickness: f64,
    pub material: *mut i8,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Edge {
    pub a: V,
    pub b: V,
    pub u: V,
    pub n: V,
    pub owner: *mut Json,
    pub wall: *mut Json,
    pub offset: f64,
    pub splash: bool,
    pub exposed: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Run {
    pub plan: *mut Json,
    pub level: *mut Json,
    pub k: *mut Kitchen,
    pub parts: *mut Unit,
    pub n: i32,
    pub root: i32,
}
unsafe fn center_of(pts: *mut Json) -> V {
    let mut mid: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            mid = add(mid, xy(at(pts, i)));
            i += 1;
        }
    }
    return mul(mid, 1.0f64 / fmax(1.0f64, count(pts) as f64));
}

unsafe fn centroid_of(mut fp: Footprint) -> V {
    let mut mean: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i < fp.n {
            mean = add(mean, *(&raw mut fp.pt as *mut V).offset(i as isize));
            i += 1;
        }
    }
    return mul(mean, 1.0f64 / (fp.n as f64));
}

unsafe fn loop_of(mut fp: Footprint) -> *mut Json {
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < fp.n {
            push(ring, point(*(&raw mut fp.pt as *mut V).offset(i as isize)));
            i += 1;
        }
    }
    return ring;
}

unsafe fn same_level(a: *mut Json, b: *mut Json) -> bool {
    return is(
        a,
        c"levelId".as_ptr().cast_mut(),
        text(b, c"levelId".as_ptr().cast_mut()),
    );
}

unsafe fn bridge_item(o: *mut Json) -> bool {
    let key: *mut i8 = text(o, c"catalogId".as_ptr().cast_mut());
    if !cabinet_type(o).is_null() || num(o, c"height".as_ptr().cast_mut()) > 36.0f64 {
        return false;
    }
    let mut ids: [*mut i8; 7] = [
        c"dishwasher".as_ptr().cast_mut(),
        c"under-counter".as_ptr().cast_mut(),
        c"undercounter".as_ptr().cast_mut(),
        c"wine".as_ptr().cast_mut(),
        c"beverage".as_ptr().cast_mut(),
        c"compactor".as_ptr().cast_mut(),
        c"ice-maker".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            if !strstr(key, *(&raw mut ids as *mut *mut i8).offset(j as isize)).is_null() {
                return true;
            }
            j += 1;
        }
    }
    return false;
}

unsafe fn custom_above(p: *mut Json, c: Cabinet) -> bool {
    let list: *mut Json = get(p, c"countertops".as_ptr().cast_mut());
    let center: V = centroid_of(cabinet_outline(c, false));
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let o: *mut Json = at(list, i);
                if !flag(o, c"hole".as_ptr().cast_mut())
                    && (same_level(o, c.owner) as i32) != 0
                    && (in_outline(get(o, c"pts".as_ptr().cast_mut()), center) as i32) != 0
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn add_unit(r: *mut Run, c: Cabinet, mut fp: Footprint, bridge: bool, filler: bool) {
    if (*r).n >= 4096 {
        (*(*r).k).limited = true;
        return;
    }
    if ((*r).n % 16) == 0 {
        (*r).parts = (resize(
            (*r).parts as *mut c_void,
            (size_of::<Unit>() * (((*r).n as usize) + 16usize)),
        ) as *mut Unit);
    }
    let u: *mut Unit = (*r).parts.offset((*r).n as isize);
    (*u) = Unit {
        c: c,
        fp: fp,
        root: (*r).n,
        bridge: bridge,
        filler: filler,
        bottom: c.z + c.height,
        thickness: c.thick,
        material: if (bridge as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            cabinet_material((*r).plan, c.owner, c"countertop".as_ptr().cast_mut())
        },
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < fp.n {
            include(
                &raw mut (*u).box_,
                *(&raw mut fp.pt as *mut V).offset(i as isize),
            );
            i += 1;
        }
    }
    (*r).n += 1;
}

unsafe fn local_box(a: Cabinet, pts: *mut V, n: i32) -> Bounds {
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let offset: V = sub(*pts.offset(j as isize), a.center);
                include(&raw mut box_, v(dot(offset, a.u), dot(offset, a.d)));
            }
            j += 1;
        }
    }
    return box_;
}

#[no_mangle]
pub unsafe extern "C" fn filler_box(c: Cabinet) -> bool {
    return !c.kind.is_null()
        && !c.island
        && !(strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"shelf-end".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0)
        && !flag(c.props, c"noAutoFillers".as_ptr().cast_mut());
}

unsafe fn fits_gap(
    r: *mut Run,
    a: Cabinet,
    other: *mut Json,
    left: f64,
    right: f64,
    back: f64,
    front: f64,
) -> bool {
    if right - left < 0.01f64 || right - left > 3.001f64 || front - back <= 1.0f64 {
        return false;
    }
    let list: *mut Json = get((*r).plan, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let o: *mut Json = at(list, i);
                if o == a.owner || o == other || !same_level(o, a.owner) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let low: f64 = num(o, c"elevation".as_ptr().cast_mut());
                let high: f64 = low + num(o, c"height".as_ptr().cast_mut());
                if fmin(high, a.z + a.height) - fmax(low, a.z) <= 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut fp: Footprint = cabinet_outline(cabinet((*r).plan, o), false);
                let b: Bounds = local_box(a, &raw mut fp.pt as *mut V, fp.n);
                if fmin(right, b.hi.x) - fmax(left, b.lo.x) > 0.05f64
                    && fmin(front, b.hi.y) - fmax(back, b.lo.y) > 0.05f64
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn filler_between(
    r: *mut Run,
    c: Cabinet,
    other: *mut Json,
    l: f64,
    h: f64,
    y0: f64,
    y1: f64,
) {
    let k: *mut Kitchen = (*r).k;
    if (*k).nf >= 4096 {
        (*k).limited = true;
        return;
    }
    if !fits_gap(r, c, other, l, h, y0, y1) {
        return;
    }
    let mut fp: Footprint = Footprint {
        edge: {
            let mut values = [0; 16];
            values[0] = CAB_BACK;
            values[1] = CAB_SIDE;
            values[2] = CAB_FRONT;
            values[3] = CAB_SIDE;
            values
        },
        n: 4,
        ..zeroed()
    };
    let mut pts: [V; 4] = [
        cabinet_xy(c, l, y0),
        cabinet_xy(c, h, y0),
        cabinet_xy(c, h, y1),
        cabinet_xy(c, l, y1),
    ];
    let mid: V = mul(
        add(
            *(&raw mut pts as *mut V).offset(0isize),
            *(&raw mut pts as *mut V).offset(2isize),
        ),
        0.5f64,
    );
    {
        let mut i: i32 = 0;
        while i < (*k).nf {
            {
                let mut f: Filler = *(*k).fill.offset(i as isize);
                if (dist(
                    mid,
                    mul(
                        add(
                            *(&raw mut f.pts as *mut V).offset(0isize),
                            *(&raw mut f.pts as *mut V).offset(2isize),
                        ),
                        0.5f64,
                    ),
                ) < 0.05f64
                    && fabs(num(f.owner, c"elevation".as_ptr().cast_mut()) - c.z) < 0.1f64)
                {
                    return;
                }
            }
            i += 1;
        }
    }
    if ((*k).nf % 16) == 0 {
        (*k).fill = (resize(
            (*k).fill as *mut c_void,
            (size_of::<Filler>() * (((*k).nf as usize) + 16usize)),
        ) as *mut Filler);
    }
    let fill: *mut Filler = (*k).fill.offset({
        let place = &raw mut (*k).nf;
        let old = *place;
        *place += 1;
        old
    } as isize);
    (*fill) = Filler {
        owner: c.owner,
        other: other,
        width: h - l,
        depth: y1 - y0,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                (*(&raw mut (*fill).pts as *mut V).offset(i as isize)) =
                    *(&raw mut pts as *mut V).offset(i as isize);
                (*(&raw mut fp.pt as *mut V).offset(i as isize)) = (*(&raw mut pts as *mut V)
                    .offset((if cross(c.u, c.d) < 0.0f64 { (i ^ 1) } else { i }) as isize));
            }
            i += 1;
        }
    }
    if (c.top as i32) != 0 && !custom_above((*r).plan, c) {
        add_unit(r, c, fp, false, true);
    }
}

unsafe fn find_fillers(r: *mut Run, c: Cabinet) {
    if !filler_box(c) {
        return;
    }
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let p: *mut Json = (*r).plan;
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(objects) {
            {
                let o: *mut Json = at(objects, j);
                if o == c.owner || !same_level(o, c.owner) || cabinet_type(o).is_null() {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let b: Cabinet = cabinet(p, o);
                if !filler_box(b)
                    || (b.wall as i32) != (c.wall as i32)
                    || fabs(c.z - b.z) > 0.1f64
                    || fabs(c.height - b.height) > 0.1f64
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let mut fp: Footprint = cabinet_outline(b, false);
                let limits: Bounds = local_box(c, &raw mut fp.pt as *mut V, fp.n);
                let align: f64 = dot(c.d, b.d);
                if align > 0.9999f64 && fabs(limits.hi.y - d) <= 0.5f64 {
                    filler_between(
                        r,
                        c,
                        o,
                        w,
                        limits.lo.x,
                        fmax(-d, limits.lo.y),
                        fmin(d, limits.hi.y),
                    );
                    filler_between(
                        r,
                        c,
                        o,
                        limits.hi.x,
                        -w,
                        fmax(-d, limits.lo.y),
                        fmin(d, limits.hi.y),
                    );
                } else if fabs(align) < 0.0001f64
                    && fmin(d, limits.hi.y) - fmax(-d, limits.lo.y) > 1.0f64
                {
                    if dot(b.d, c.u) > 0.0f64 {
                        filler_between(r, c, o, limits.hi.x, -w, -d, d);
                    } else {
                        filler_between(r, c, o, w, limits.lo.x, -d, d);
                    }
                }
            }
            j += 1;
        }
    }
    let mut gap: [f64; 2] = [f64::INFINITY, f64::INFINITY];
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let wall: *mut Json = at(walls, i);
                if !same_level(wall, c.owner)
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                outline(walls, wall, &raw mut q as *mut V);
                let b: Bounds = local_box(c, &raw mut q as *mut V, 4);
                if fmin(d, b.hi.y) - fmax(-d, b.lo.y) <= 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut x: [f64; 2] = [(-w) - b.hi.x, b.lo.x - w];
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        if ((*(&raw mut x as *mut f64).offset(k as isize)) > 0.001f64
                            && (*(&raw mut x as *mut f64).offset(k as isize)) <= 3.001f64)
                        {
                            (*(&raw mut gap as *mut f64).offset(k as isize)) = fmin(
                                *(&raw mut gap as *mut f64).offset(k as isize),
                                *(&raw mut x as *mut f64).offset(k as isize),
                            );
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if (fpclassify(
        2,
        1,
        -1i32,
        -2i32,
        0,
        *(&raw mut gap as *mut f64).offset(0isize) as f64,
    ) <= 0)
    {
        filler_between(
            r,
            c,
            null_mut::<Json>(),
            (-w) - (*(&raw mut gap as *mut f64).offset(0isize)),
            -w,
            -d,
            d,
        );
    }
    if (fpclassify(
        2,
        1,
        -1i32,
        -2i32,
        0,
        *(&raw mut gap as *mut f64).offset(1isize) as f64,
    ) <= 0)
    {
        filler_between(
            r,
            c,
            null_mut::<Json>(),
            w,
            w + (*(&raw mut gap as *mut f64).offset(1isize)),
            -d,
            d,
        );
    }
}

unsafe fn group_of(parts: *mut Unit, mut index: i32) -> i32 {
    while (*parts.offset(index as isize)).root != index {
        (*parts.offset(index as isize)).root =
            (*parts.offset((*parts.offset(index as isize)).root as isize)).root;
        index = (*parts.offset(index as isize)).root;
    }
    return index;
}

unsafe fn shared_edge(a: *mut Unit, b: *mut Unit) -> bool {
    if (((*a).bridge as i32) != 0 || ((*a).filler as i32) != 0)
        && (((*b).bridge as i32) != 0 || ((*b).filler as i32) != 0)
    {
        return false;
    }
    if ((*a).bridge as i32) != 0 || ((*b).bridge as i32) != 0 {
        if (*(if ((*a).bridge as i32) != 0 { a } else { b })).bottom
            > (*(if ((*a).bridge as i32) != 0 { b } else { a })).bottom + 0.5f64
        {
            return false;
        }
    } else if fabs((*a).bottom - (*b).bottom) >= 0.1f64
        || fabs((*a).thickness - (*b).thickness) >= 0.01f64
        || !(strcmp((*a).material, (*b).material) == 0)
    {
        return false;
    }
    if (*a).box_.hi.x < (*b).box_.lo.x - 0.001f64
        || (*b).box_.hi.x < (*a).box_.lo.x - 0.001f64
        || (*a).box_.hi.y < (*b).box_.lo.y - 0.001f64
        || (*b).box_.hi.y < (*a).box_.lo.y - 0.001f64
    {
        return false;
    }
    let mut match_: bool = false;
    {
        let mut i: i32 = 0;
        while i < (*a).fp.n {
            {
                let x: V = *(&raw mut (*a).fp.pt as *mut V).offset(i as isize);
                let d: V = sub(
                    *(&raw mut (*a).fp.pt as *mut V).offset(((i + 1) % (*a).fp.n) as isize),
                    x,
                );
                let u: V = unit(d);
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*b).fp.n {
                        {
                            let q: V = sub(*(&raw mut (*b).fp.pt as *mut V).offset(j as isize), x);
                            let t: V = sub(
                                *(&raw mut (*b).fp.pt as *mut V)
                                    .offset(((j + 1) % (*b).fp.n) as isize),
                                x,
                            );
                            if fabs(cross(q, u)) > 0.001f64 || fabs(cross(t, u)) > 0.001f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let overlap: f64 = fmin(length(d), dot(q, u)) - fmax(0.0f64, dot(t, u));
                            if overlap >= 0.5f64 {
                                (*a).shared |= 1u32 << i;
                                (*b).shared |= 1u32 << j;
                            }
                            if overlap >= 0.999f64 {
                                match_ = true;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return match_;
}

unsafe extern "C" fn by_position(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn add_splash_piece(k: *mut Kitchen, s: Splash) {
    if (*k).ns >= 16384 {
        (*k).limited = true;
        return;
    }
    if (*k).ns != 0 {
        let last: *mut Splash = (*k).splash.offset((*k).ns as isize).offset(-1isize);
        if (*last).owner == s.owner
            && dist((*last).b, s.a) < 0.001f64
            && dot((*last).n, s.n) > 0.9999f64
            && fabs((*last).top - s.top) < 1e-05f64
            && fabs((*last).bottom - s.bottom) < 1e-05f64
            && strcmp((*last).material, s.material) == 0
        {
            (*last).b = s.b;
            return;
        }
    }
    if ((*k).ns % 16) == 0 {
        (*k).splash = (resize(
            (*k).splash as *mut c_void,
            ((((*k).ns as usize) + 16usize) * size_of::<Splash>()),
        ) as *mut Splash);
    }
    (*(*k).splash.offset({
        let place = &raw mut (*k).ns;
        let old = *place;
        *place += 1;
        old
    } as isize)) = s;
}

unsafe fn split_splash(r: *mut Run, counter: *mut Counter, edge: Edge, a: V, b: V) {
    let p: *mut Json = (*r).plan;
    let o: *mut Json = edge.owner;
    let mut list: [*mut Json; 2] = [
        get(p, c"objects".as_ptr().cast_mut()),
        get(p, c"openings".as_ptr().cast_mut()),
    ];
    let type_: *mut i8 = str(cabinet_setting(p, o, c"backsplash".as_ptr().cast_mut()));
    let len: f64 = dist(a, b);
    let z: f64 = (*counter).bottom + (*counter).thickness;
    if len < 0.5f64 || strcmp(type_, c"none".as_ptr().cast_mut()) == 0 {
        return;
    }
    let full: bool = strcmp(type_, c"full".as_ptr().cast_mut()) == 0;
    let height: *mut Json = cabinet_setting(p, o, c"backsplashHeight".as_ptr().cast_mut());
    let h: f64 = if (full as i32) != 0 {
        18.0f64
    } else {
        clamp(
            if !height.is_null() {
                (*height).number
            } else {
                4.0f64
            },
            0.25f64,
            120.0f64,
        )
    };
    let u: V = unit(sub(b, a));
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Span {
        pub lo: f64,
        pub hi: f64,
        pub height: f64,
        pub replace: bool,
    }
    let capacity: i32 = count(*(&raw mut list as *mut *mut Json).offset(0isize))
        + count(*(&raw mut list as *mut *mut Json).offset(1isize))
        + 1;
    let spans: *mut Span = (resize(
        null_mut::<c_void>(),
        (size_of::<Span>() * (capacity as usize)),
    ) as *mut Span);
    let cuts: *mut f64 = (resize(
        null_mut::<c_void>(),
        (size_of::<f64>() * (capacity as usize) * (2u64 as usize)),
    ) as *mut f64);
    let mut n: i32 = 0;
    (*cuts.offset(0isize)) = 0.0f64;
    (*cuts.offset(1isize)) = len;
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let mut i: i32 = 0;
                'cycle2: while (i < count(*(&raw mut list as *mut *mut Json).offset(k as isize))) {
                    {
                        let obj: *mut Json =
                            at(*(&raw mut list as *mut *mut Json).offset(k as isize), i);
                        let mut low: f64 = 0.0;
                        let mut high: f64 = 0.0;
                        let mut stop: f64 = 0.0;
                        if k == 0 {
                            if !same_level(obj, o)
                                || !is(
                                    cabinet_type(obj),
                                    c"family".as_ptr().cast_mut(),
                                    c"wall".as_ptr().cast_mut(),
                                )
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut fp: Footprint = cabinet_outline(cabinet(p, obj), false);
                            let q: Bounds = local_box(
                                Cabinet {
                                    center: a,
                                    u: u,
                                    d: mul(edge.n, -1i32 as f64),
                                    ..zeroed()
                                },
                                &raw mut fp.pt as *mut V,
                                fp.n,
                            );
                            if (q.lo.y > 3.0f64 || q.hi.y < (-1i32 as f64)) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            low = q.lo.x;
                            high = q.hi.x;
                            stop = num(obj, c"elevation".as_ptr().cast_mut()) - z;
                            if stop <= 0.5f64 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                        } else {
                            if edge.wall.is_null()
                                || !is(obj, c"wallId".as_ptr().cast_mut(), id(edge.wall))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mid: f64 = dot(
                                sub(along(edge.wall, num(obj, c"offset".as_ptr().cast_mut())), a),
                                u,
                            );
                            low = mid - num(obj, c"width".as_ptr().cast_mut()) * 0.5f64;
                            high = mid + num(obj, c"width".as_ptr().cast_mut()) * 0.5f64;
                            if num(obj, c"sill".as_ptr().cast_mut())
                                + num(obj, c"height".as_ptr().cast_mut())
                                < z
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            stop =
                                fmax(0.0f64, num(obj, c"sill".as_ptr().cast_mut()) - z - 0.25f64);
                        }
                        low = fmax(0.0f64, low);
                        high = fmin(len, high);
                        if high - low < 0.5f64 {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        (*spans.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = Span {
                            lo: low,
                            hi: high,
                            height: stop,
                            replace: k == 0 && (full as i32) != 0,
                        };
                        (*cuts.offset((n * 2) as isize)) = low;
                        (*cuts.offset((n * 2 + 1) as isize)) = high;
                    }
                    i += 1;
                }
            }
            k += 1;
        }
    }
    qsort(
        cuts as *mut c_void,
        (n as usize) * 2usize + 2usize,
        size_of::<f64>(),
        by_position as *mut c_void,
    );
    {
        let mut i: i32 = 1;
        'cycle3: while i < 2 * n + 2 {
            {
                let t0: f64 = *cuts.offset((i - 1) as isize);
                let t1: f64 = *cuts.offset(i as isize);
                let mid: f64 = (t0 + t1) * 0.5f64;
                if t1 - t0 < 0.05f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut replacement: f64 = f64::INFINITY;
                let mut cap: f64 = f64::INFINITY;
                {
                    let mut j: i32 = 0;
                    while j < n {
                        if (mid >= (*spans.offset(j as isize)).lo
                            && mid <= (*spans.offset(j as isize)).hi)
                        {
                            if (*spans.offset(j as isize)).replace {
                                replacement = fmin(replacement, (*spans.offset(j as isize)).height);
                            } else {
                                cap = fmin(cap, (*spans.offset(j as isize)).height);
                            }
                        }
                        j += 1;
                    }
                }
                let top: f64 = fmin(
                    (if (fpclassify(2, 1, -1i32, -2i32, 0, replacement as f64) <= 0) {
                        replacement
                    } else {
                        h
                    }),
                    cap,
                );
                if top >= 0.25f64 {
                    add_splash_piece(
                        (*r).k,
                        Splash {
                            a: add(a, mul(u, t0)),
                            b: add(a, mul(u, t1)),
                            n: edge.n,
                            bottom: z,
                            top: z + top,
                            thickness: 0.75f64,
                            owner: (*counter).owner,
                            material: cabinet_material(p, o, c"backsplash".as_ptr().cast_mut()),
                        },
                    );
                }
            }
            i += 1;
        }
    }
    free(cuts as *mut c_void);
    free(spans as *mut c_void);
}

/* Keep the cabinet owning each piece when a polygon union removes collinear points. */

unsafe fn ray_distance(start: V, dir: V, q: *mut V, n: i32) -> f64 {
    let mut nearest: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let a: V = sub(*q.offset(i as isize), start);
                let u: V = sub(*q.offset(((i + 1) % n) as isize), *q.offset(i as isize));
                let den: f64 = cross(dir, u);
                if fabs(den) < 1e-08f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let gap: f64 = cross(a, u) / den;
                let t: f64 = cross(a, dir) / den;
                if t >= (-0.0001f64) && t <= 1.0001f64 && gap >= (-0.05f64) {
                    nearest = fmin(nearest, fmax(0.0f64, gap));
                }
            }
            i += 1;
        }
    }
    return nearest;
}

unsafe fn in_group(r: *mut Run, o: *mut Json) -> bool {
    {
        let mut j: i32 = 0;
        while j < (*r).n {
            if (*(*r).parts.offset(j as isize)).root == (*r).root
                && (*(*r).parts.offset(j as isize)).c.owner == o
            {
                return true;
            }
            j += 1;
        }
    }
    return false;
}

unsafe fn decorate(r: *mut Run, top: *mut Counter, a: V, b: V) -> Edge {
    let u: V = unit(sub(b, a));
    let n: V = mul(perp(u), -1i32 as f64);
    let mid: V = mul(add(a, b), 0.5f64);
    let mut edge: Edge = Edge {
        a: a,
        b: b,
        u: u,
        n: n,
        owner: (*top).owner,
        ..zeroed()
    };
    let mut role: i32 = CAB_SIDE;
    let mut best: f64 = f64::INFINITY;
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*r).n {
            {
                let m: *mut Unit = (*r).parts.offset(j as isize);
                if (*m).root != (*r).root {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < (*m).fp.n {
                        {
                            let x: V = *(&raw mut (*m).fp.pt as *mut V).offset(i as isize);
                            let y: V = *(&raw mut (*m).fp.pt as *mut V)
                                .offset(((i + 1) % (*m).fp.n) as isize);
                            let d: f64 = dist(mid, closest(mid, x, y));
                            if d < best {
                                edge.owner = if ((*m).bridge as i32) != 0 {
                                    (*top).owner
                                } else {
                                    (*m).c.owner
                                };
                                role = *(&raw mut (*m).fp.edge as *mut i32).offset(i as isize);
                                best = d;
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if role == CAB_CUT {
        return edge;
    }
    let c: Cabinet = cabinet((*r).plan, edge.owner);
    let x: f64 = dot(n, c.u);
    let y: f64 = dot(n, c.d);
    let key: *mut i8 = if fabs(y) >= fabs(x) {
        (if y > 0.0f64 {
            c"front".as_ptr().cast_mut()
        } else {
            c"back".as_ptr().cast_mut()
        })
    } else {
        (if x > 0.0f64 {
            c"right".as_ptr().cast_mut()
        } else {
            c"left".as_ptr().cast_mut()
        })
    };
    edge.offset = clamp(
        number(
            get(c.props, c"overhangSides".as_ptr().cast_mut()),
            key,
            c.overhang,
        ),
        0.0f64,
        120.0f64,
    );
    edge.exposed = true;
    let walls: *mut Json = get((*r).plan, c"walls".as_ptr().cast_mut());
    let list: *mut Json = get((*r).plan, c"objects".as_ptr().cast_mut());
    best = 3.0001f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if !same_level(o, edge.owner)
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut pts: [V; 4] = [zeroed::<V>(); 4];
                outline(walls, o, &raw mut pts as *mut V);
                let t: f64 = ray_distance(mid, n, &raw mut pts as *mut V, 4);
                if t >= best {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                best = t;
                edge.wall = o;
                edge.offset = t;
                edge.splash = role != CAB_FRONT;
                edge.exposed = false;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(list) {
            {
                let o: *mut Json = at(list, i);
                if !same_level(o, edge.owner) || (in_group(r, o) as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                if cabinet_type(o).is_null()
                    && !is_appliance(get(
                        get(app.lib.data, c"items".as_ptr().cast_mut()),
                        text(o, c"catalogId".as_ptr().cast_mut()),
                    ))
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let other: Cabinet = cabinet((*r).plan, o);
                if other.z >= (*top).bottom + (*top).thickness
                    || other.z + other.height + other.thick < (*top).bottom - 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let mut f: Footprint = cabinet_outline(other, false);
                let t: f64 = ray_distance(mid, n, &raw mut f.pt as *mut V, f.n);
                if t >= best {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                best = t;
                edge.wall = null_mut::<Json>();
                edge.offset = 0.0f64;
                edge.exposed = false;
                edge.splash = role == CAB_SIDE
                    && !other.kind.is_null()
                    && other.z + other.height > (*top).bottom + (*top).thickness + 0.01f64;
            }
            i += 1;
        }
    }
    return edge;
}

unsafe fn contour_point(pts: *mut Json, q: V) {
    if count(pts) == 0 || dist(xy(at(pts, count(pts) - 1)), q) > 0.0001f64 {
        push(pts, point(q));
    }
}

unsafe fn overhang_loop(r: *mut Run, top: *mut Counter, ring: *mut Json, outer: bool) -> *mut Json {
    let mut edges: *mut Edge = null_mut::<Edge>();
    let mut n: i32 = 0;
    let split: *mut f64 = (resize(
        null_mut::<c_void>(),
        (size_of::<f64>() * (16usize * ((*r).n as usize) + 2usize)),
    ) as *mut f64);
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(ring) {
            {
                let a: V = xy(at(ring, k));
                let b: V = xy(at(ring, (k + 1) % count(ring)));
                let u: V = unit(sub(b, a));
                let len: f64 = dist(a, b);
                if len < 0.001f64 {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                (*split.offset(0isize)) = 0.0f64;
                (*split.offset(1isize)) = len;
                let mut size: i32 = 2;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*r).n {
                        {
                            let m: *mut Unit = (*r).parts.offset(j as isize);
                            if (*m).root != (*r).root {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut i: i32 = 0;
                                while i < (*m).fp.n {
                                    {
                                        let v0: V = sub(
                                            *(&raw mut (*m).fp.pt as *mut V).offset(i as isize),
                                            a,
                                        );
                                        let t: f64 = dot(u, v0);
                                        if fabs(cross(u, v0)) < 0.001f64
                                            && t > 0.001f64
                                            && t < len - 0.001f64
                                        {
                                            (*split.offset({
                                                let place = &raw mut size;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = t;
                                        }
                                    }
                                    i += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                qsort(
                    split as *mut c_void,
                    size as usize,
                    size_of::<f64>(),
                    by_position as *mut c_void,
                );
                {
                    let mut i: i32 = 1;
                    'cycle4: while i < size {
                        {
                            if ((*split.offset(i as isize)) - (*split.offset((i - 1) as isize))
                                < 0.0001f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            if n >= 16384 {
                                (*(*r).k).limited = true;
                                free(edges as *mut c_void);
                                free(split as *mut c_void);
                                return node(ARRAY);
                            }
                            if (n % 32) == 0 {
                                edges = (resize(
                                    edges as *mut c_void,
                                    (size_of::<Edge>() * ((n as usize) + 32usize)),
                                ) as *mut Edge);
                            }
                            (*edges.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = decorate(
                                r,
                                top,
                                add(a, mul(u, *split.offset((i - 1) as isize))),
                                add(a, mul(u, *split.offset(i as isize))),
                            );
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    free(split as *mut c_void);
    let pts: *mut Json = node(ARRAY);
    if n < 3 {
        free(edges as *mut c_void);
        return pts;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let prev: *mut Edge = edges.offset((((i + n) - 1) % n) as isize);
                let cur: *mut Edge = edges.offset(i as isize);
                let mut p0: V = add((*cur).a, mul((*prev).n, (*prev).offset));
                let mut p1: V = add((*cur).a, mul((*cur).n, (*cur).offset));
                let den: f64 = cross((*prev).u, (*cur).u);
                if fabs(den) > 1e-06f64 {
                    let meet: V = add(p0, mul((*prev).u, cross(sub(p1, p0), (*cur).u) / den));
                    if dist(meet, (*cur).a) < 8.0f64 * fmax(1.0f64, (*prev).offset + (*cur).offset)
                    {
                        p0 = {
                            let value = meet;
                            p1 = value;
                            value
                        };
                    }
                }
                (*prev).b = p0;
                (*cur).a = p1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let prev: *mut Edge = edges.offset((((i + n) - 1) % n) as isize);
                let cur: *mut Edge = edges.offset(i as isize);
                let style: *mut i8 = str(cabinet_setting(
                    (*r).plan,
                    (*prev).owner,
                    c"counterCorner".as_ptr().cast_mut(),
                ));
                let round_corner: bool = strcmp(style, c"rounded".as_ptr().cast_mut()) == 0;
                let turn: f64 = atan2(cross((*prev).u, (*cur).u), dot((*prev).u, (*cur).u));
                if ((outer as i32) != 0
                    && ((*prev).exposed as i32) != 0
                    && ((*cur).exposed as i32) != 0
                    && turn > 0.001f64
                    && turn < 3.141592653589793f64 - 0.001f64
                    && dist((*prev).b, (*cur).a) < 0.001f64
                    && ((round_corner as i32) != 0
                        || strcmp(style, c"clipped".as_ptr().cast_mut()) == 0))
                {
                    let width: *mut Json = cabinet_setting(
                        (*r).plan,
                        (*prev).owner,
                        c"counterCornerWidth".as_ptr().cast_mut(),
                    );
                    let trim: f64 = clamp(
                        if !width.is_null() {
                            (*width).number
                        } else {
                            2.0f64
                        },
                        0.0f64,
                        0.49f64 * fmin(dist((*prev).a, (*prev).b), dist((*cur).a, (*cur).b)),
                    );
                    let start: V = sub((*prev).b, mul((*prev).u, trim));
                    let end: V = add((*cur).a, mul((*cur).u, trim));
                    contour_point(pts, start);
                    if round_corner {
                        let radius: f64 = trim / tan(turn * 0.5f64);
                        let center: V = sub(start, mul((*prev).n, radius));
                        {
                            let mut k: i32 = 1;
                            while k < 8 {
                                contour_point(
                                    pts,
                                    add(
                                        center,
                                        mul(
                                            rotate((*prev).n, (turn * (k as f64)) / 8.0f64),
                                            radius,
                                        ),
                                    ),
                                );
                                k += 1;
                            }
                        }
                    }
                    contour_point(pts, end);
                } else {
                    contour_point(pts, (*prev).b);
                    contour_point(pts, (*cur).a);
                }
                if (outer as i32) != 0 && ((*cur).splash as i32) != 0 {
                    split_splash(r, top, *cur, (*cur).a, (*cur).b);
                }
            }
            i += 1;
        }
    }
    free(edges as *mut c_void);
    {
        let mut i: i32 = count(pts) - 1;
        while i >= 0 && count(pts) > 3 {
            {
                let a: V = xy(at(pts, ((i + count(pts)) - 1) % count(pts)));
                let b: V = xy(at(pts, i));
                let c: V = xy(at(pts, (i + 1) % count(pts)));
                if dist(b, closest(b, a, c)) < 0.0001f64 {
                    remove_at(pts, i);
                }
            }
            i -= 1;
        }
    }
    return pts;
}

unsafe fn basin_cuts(t: *mut Counter, c: Cabinet, custom: bool) {
    let mut bowls: [Basin; 2] = [zeroed::<Basin>(); 2];
    let n: i32 = cabinet_basins(c, &raw mut bowls as *mut Basin);
    {
        let mut j: i32 = 0;
        'cycle1: while j < n {
            {
                let b: Basin = *(&raw mut bowls as *mut Basin).offset(j as isize);
                if ((b.apron as i32) != 0 && !custom) || (b.vessel as i32) != 0 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if in_outline((*t).outline, cabinet_xy(c, b.center.x, b.center.y)) {
                    let rim: bool = !c.vanity
                        && !b.apron
                        && (n == 2
                            || (is(
                                c.props,
                                c"sink".as_ptr().cast_mut(),
                                c"single".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            || (is(
                                c.props,
                                c"sink".as_ptr().cast_mut(),
                                c"drop-in".as_ptr().cast_mut(),
                            ) as i32)
                                != 0);
                    push(
                        (*t).holes,
                        basin_outline(
                            c,
                            b,
                            if (b.cooktop as i32) != 0 {
                                (-0.5f64)
                            } else {
                                (if (rim as i32) != 0 { 0.25f64 } else { 0.0f64 })
                            },
                        ),
                    );
                }
            }
            j += 1;
        }
    }
}

unsafe fn release_top(t: *mut Counter) {
    free((*t).waterfall as *mut c_void);
    drop((*t).members);
    drop((*t).outline);
    drop((*t).holes);
}

unsafe fn record_top(r: *mut Run, mut t: Counter) {
    let k: *mut Kitchen = (*r).k;
    if (*k).n >= 4096 {
        (*k).limited = true;
        release_top(&raw mut t);
        return;
    }
    let objects: *mut Json = get((*r).plan, c"objects".as_ptr().cast_mut());
    {
        let mut j: i32 = 0;
        'cycle1: while j < count(objects) {
            {
                let obj: *mut Json = at(objects, j);
                let h: *mut Json = get(obj, c"host".as_ptr().cast_mut());
                if (*id(h)) == 0 || !same_level(obj, t.owner) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(t.members) {
                        if strcmp(str(at(t.members, i)), id(h)) == 0 {
                            let cut: *mut Json = counter_cutout(obj);
                            let mut fits: bool = count(cut) >= 3;
                            {
                                let mut x: i32 = 0;
                                'cycle3: while x < count(cut) {
                                    if !in_outline(t.outline, xy(at(cut, x))) {
                                        fits = false;
                                        break 'cycle3;
                                    }
                                    x += 1;
                                }
                            }
                            if fits {
                                push(t.holes, cut);
                            } else {
                                drop(cut);
                            }
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    t.area = fabs(polygon_signed_area(t.outline));
    if count(t.outline) < 3 || t.area < 0.01f64 {
        release_top(&raw mut t);
        return;
    }
    let tops: *mut Json = get((*r).plan, c"countertops".as_ptr().cast_mut());
    if cabinet_type(t.owner).is_null() {
        {
            let mut i: i32 = 0;
            while i < count(tops) {
                {
                    let o: *mut Json = at(tops, i);
                    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                    if (same_level(t.owner, o) as i32) != 0
                        && (flag(o, c"hole".as_ptr().cast_mut()) as i32) != 0
                        && count(pts) >= 3
                        && (in_outline(t.outline, center_of(pts)) as i32) != 0
                    {
                        push(t.holes, copy(pts));
                    }
                }
                i += 1;
            }
        }
    }
    if count(t.holes) > 0 {
        t.area = sheet_area(t.outline, t.holes);
    }
    t.area = fmax(0.0f64, t.area);
    let edges: *mut Json = get(t.owner, c"waterfall".as_ptr().cast_mut());
    if count(edges) != 0 {
        t.waterfall = edge_flags(edges, count(t.outline));
    }
    if ((*k).n % 16) == 0 {
        (*k).tops = (resize(
            (*k).tops as *mut c_void,
            (size_of::<Counter>() * (((*k).n as usize) + 16usize)),
        ) as *mut Counter);
    }
    (*(*k).tops.offset({
        let place = &raw mut (*k).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = t;
}

unsafe fn grouped_top(r: *mut Run) {
    let raw: *mut Json = node(ARRAY);
    let ids: *mut Json = node(ARRAY);
    let mut first: *mut Unit = null_mut::<Unit>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*r).n {
            {
                let u: *mut Unit = (*r).parts.offset(i as isize);
                if (*u).root != (*r).root {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                push(raw, loop_of((*u).fp));
                if ((*u).bridge as i32) != 0 || ((*u).filler as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if first.is_null() {
                    first = u;
                }
                push(ids, string_value(id((*u).c.owner)));
            }
            i += 1;
        }
    }
    if first.is_null() {
        drop(raw);
        drop(ids);
        return;
    }
    let start: i32 = (*(*r).k).ncells;
    if count(raw) > 1 {
        if (*(*r).k).cells.is_null() {
            (*(*r).k).cells = (resize(
                null_mut::<c_void>(),
                (((*r).n as usize) * size_of::<CounterCell>()),
            ) as *mut CounterCell);
        }
        {
            let mut i: i32 = 0;
            'cycle2: while i < (*r).n {
                {
                    let unit0: *mut Unit = (*r).parts.offset(i as isize);
                    if (*unit0).root != (*r).root || (*unit0).shared == 0 {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let cell: *mut CounterCell = (*(*r).k).cells.offset({
                        let place = &raw mut (*(*r).k).ncells;
                        let old = *place;
                        *place += 1;
                        old
                    }
                        as isize);
                    (*cell).n = 0;
                    (*cell).owner = (*unit0).c.owner;
                    let fp: *mut Footprint = &raw mut (*unit0).fp;
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < (*fp).n {
                            {
                                if ((*unit0).shared & (1u32 << j)) == 0 {
                                    {
                                        j += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let a: V = *(&raw mut (*fp).pt as *mut V).offset(j as isize);
                                let b: V = *(&raw mut (*fp).pt as *mut V)
                                    .offset(((j + 1) % (*fp).n) as isize);
                                let normal: V = perp(unit(sub(b, a)));
                                (*(&raw mut (*cell).normal as *mut V).offset((*cell).n as isize)) =
                                    normal;
                                (*(&raw mut (*cell).plane as *mut f64).offset({
                                    let place = &raw mut (*cell).n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = dot(a, normal);
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    let mut loops: *mut Json = if count(raw) > 1 {
        shape_boolean(raw, null_mut::<Json>(), SHAPE_UNION)
    } else {
        null_mut::<Json>()
    };
    if loops.is_null() {
        if count(raw) > 1 {
            (*(*r).k).limited = true;
        }
        loops = raw;
    } else {
        drop(raw);
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(loops) {
            {
                let ring: *mut Json = at(loops, i);
                if polygon_signed_area(ring) <= 0.01f64 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let mut t: Counter = Counter {
                    owner: (*first).c.owner,
                    holes: node(ARRAY),
                    members: copy(ids),
                    bottom: (*first).bottom,
                    thickness: (*first).thickness,
                    material: (*first).material,
                    edge: str(cabinet_setting(
                        (*r).plan,
                        (*first).c.owner,
                        c"counterEdge".as_ptr().cast_mut(),
                    )),
                    cells: (if !(*(*r).k).cells.is_null() {
                        (*(*r).k).cells.offset(start as isize)
                    } else {
                        null_mut::<CounterCell>()
                    }),
                    ncells: (*(*r).k).ncells - start,
                    ..zeroed()
                };
                t.outline = overhang_loop(r, &raw mut t, ring, true);
                {
                    let mut j: i32 = 0;
                    while j < count(loops) {
                        {
                            let hole: *mut Json = at(loops, j);
                            if (polygon_signed_area(hole) < 0.0f64
                                && (in_outline(t.outline, xy(at(hole, 0))) as i32) != 0)
                            {
                                push(t.holes, overhang_loop(r, &raw mut t, hole, false));
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < (*r).n {
                        {
                            let u: *mut Unit = (*r).parts.offset(j as isize);
                            if (*u).root == (*r).root && !(*u).filler && !(*u).bridge {
                                basin_cuts(&raw mut t, (*u).c, false);
                            }
                        }
                        j += 1;
                    }
                }
                record_top(r, t);
            }
            i += 1;
        }
    }
    drop(loops);
    drop(ids);
}

unsafe fn default_size(p: *mut Json, family: *mut i8, key: *mut i8) -> f64 {
    return number(
        get(get(settings(p), c"cabinets".as_ptr().cast_mut()), family),
        key,
        num(
            get(
                property(app.lib.data, c"cabinets.family".as_ptr().cast_mut()),
                family,
            ),
            key,
        ),
    );
}

unsafe fn manual_tops(r: *mut Run) {
    let p: *mut Json = (*r).plan;
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let tops: *mut Json = get(p, c"countertops".as_ptr().cast_mut());
    let splashes: *mut Json = get(p, c"backsplashes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(tops) {
            {
                let o: *mut Json = at(tops, i);
                if ((flag(o, c"hole".as_ptr().cast_mut()) as i32) != 0
                    || !is(o, c"levelId".as_ptr().cast_mut(), id((*r).level))
                    || count(get(o, c"pts".as_ptr().cast_mut())) < 3)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut t: Counter = Counter {
                    owner: o,
                    outline: copy(get(o, c"pts".as_ptr().cast_mut())),
                    holes: node(ARRAY),
                    members: node(ARRAY),
                    material: text(o, c"material".as_ptr().cast_mut()),
                    edge: text(o, c"edge".as_ptr().cast_mut()),
                    ..zeroed()
                };
                let mut highest: Cabinet = zeroed::<Cabinet>();
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(objects) {
                        {
                            let obj: *mut Json = at(objects, j);
                            if !same_level(obj, o) || cabinet_type(obj).is_null() {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let c: Cabinet = cabinet(p, obj);
                            if !c.top
                                || !in_outline(t.outline, centroid_of(cabinet_outline(c, false)))
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            push(t.members, string_value(id(obj)));
                            if highest.kind.is_null() || c.z + c.height > highest.z + highest.height
                            {
                                highest = c;
                            }
                            basin_cuts(&raw mut t, c, true);
                        }
                        j += 1;
                    }
                }
                t.bottom = number(
                    o,
                    c"bottom".as_ptr().cast_mut(),
                    if !highest.kind.is_null() {
                        (highest.z + highest.height)
                    } else {
                        default_size(
                            p,
                            c"base".as_ptr().cast_mut(),
                            c"height".as_ptr().cast_mut(),
                        )
                    },
                );
                t.thickness = clamp(
                    number(
                        o,
                        c"thickness".as_ptr().cast_mut(),
                        if !highest.kind.is_null() {
                            highest.thick
                        } else {
                            default_size(
                                p,
                                c"base".as_ptr().cast_mut(),
                                c"counterThickness".as_ptr().cast_mut(),
                            )
                        },
                    ),
                    0.25f64,
                    120.0f64,
                );
                if (*t.material) == 0 {
                    t.material = cabinet_material(
                        p,
                        if !highest.kind.is_null() {
                            highest.owner
                        } else {
                            o
                        },
                        c"countertop".as_ptr().cast_mut(),
                    );
                }
                if (*t.edge) == 0 {
                    t.edge = str(cabinet_setting(p, o, c"counterEdge".as_ptr().cast_mut()));
                }
                if (*surface_override(p, o, c"countertop".as_ptr().cast_mut())) != 0 {
                    t.material = surface_override(p, o, c"countertop".as_ptr().cast_mut());
                }
                record_top(r, t);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(splashes) {
            {
                let o: *mut Json = at(splashes, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id((*r).level))
                    || length(vec(o)) < 0.1f64
                    || num(o, c"top".as_ptr().cast_mut()) <= num(o, c"bottom".as_ptr().cast_mut())
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut name: *mut i8 = text(o, c"material".as_ptr().cast_mut());
                if (*name) == 0 {
                    name = cabinet_material(p, o, c"backsplash".as_ptr().cast_mut());
                }
                if (*surface_override(p, o, c"backsplash".as_ptr().cast_mut())) != 0 {
                    name = surface_override(p, o, c"backsplash".as_ptr().cast_mut());
                }
                add_splash_piece(
                    (*r).k,
                    Splash {
                        a: pt(o, c"a".as_ptr().cast_mut()),
                        b: pt(o, c"b".as_ptr().cast_mut()),
                        n: mul(unit(pt(o, c"n".as_ptr().cast_mut())), -1i32 as f64),
                        bottom: num(o, c"bottom".as_ptr().cast_mut()),
                        top: num(o, c"top".as_ptr().cast_mut()),
                        thickness: clamp(
                            number(o, c"thickness".as_ptr().cast_mut(), 0.75f64),
                            0.05f64,
                            24.0f64,
                        ),
                        owner: o,
                        material: name,
                    },
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn counter_runs(p: *mut Json, level: *mut Json) -> Kitchen {
    let mut k: Kitchen = zeroed::<Kitchen>();
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut r: Run = Run {
        plan: p,
        level: level,
        k: &raw mut k,
        ..zeroed()
    };
    let fillers: bool = option(
        get(settings(p), c"cabinets".as_ptr().cast_mut()),
        c"autoFillers".as_ptr().cast_mut(),
        true,
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let bridge: bool = bridge_item(o);
                if !bridge && cabinet_type(o).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: Cabinet = cabinet(p, o);
                if ((c.top as i32) != 0 || (bridge as i32) != 0) && !custom_above(p, c) {
                    add_unit(&raw mut r, c, cabinet_outline(c, true), bridge, false);
                }
                if (fillers as i32) != 0 && !c.kind.is_null() {
                    find_fillers(&raw mut r, c);
                }
                if r.n >= 4096 {
                    k.limited = true;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut i: i32 = 0;
                while i < r.n {
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < i {
                            {
                                let a: *mut Unit = r.parts.offset(i as isize);
                                let b: *mut Unit = r.parts.offset(j as isize);
                                if ((((*a).bridge as i32) != 0 || ((*b).bridge as i32) != 0) as i32)
                                    != pass
                                    || !shared_edge(a, b)
                                {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let x: i32 = group_of(r.parts, i);
                                let y: i32 = group_of(r.parts, j);
                                if x == y {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let left: *mut Unit = r.parts.offset(x as isize);
                                let right: *mut Unit = r.parts.offset(y as isize);
                                if !(*left).bridge
                                    && !(*right).bridge
                                    && (fabs((*left).bottom - (*right).bottom) > 0.1f64
                                        || fabs((*left).thickness - (*right).thickness) > 0.01f64
                                        || !(strcmp((*left).material, (*right).material) == 0))
                                {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                if (*right).bridge {
                                    (*right).root = x;
                                } else {
                                    (*left).root = y;
                                }
                            }
                            j += 1;
                        }
                    }
                    i += 1;
                }
            }
            pass += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < r.n {
            (*r.parts.offset(i as isize)).root = group_of(r.parts, i);
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < r.n {
            if (*r.parts.offset(i as isize)).root == i && !(*r.parts.offset(i as isize)).bridge {
                r.root = i;
                grouped_top(&raw mut r);
            }
            i += 1;
        }
    }
    free(r.parts as *mut c_void);
    manual_tops(&raw mut r);
    return k;
}

#[no_mangle]
pub unsafe extern "C" fn free_kitchen(kit: *mut Kitchen) {
    {
        let mut i: i32 = 0;
        while i < (*kit).n {
            release_top((*kit).tops.offset(i as isize));
            i += 1;
        }
    }
    free((*kit).tops as *mut c_void);
    free((*kit).splash as *mut c_void);
    free((*kit).fill as *mut c_void);
    free((*kit).cells as *mut c_void);
    (*kit) = zeroed::<Kitchen>();
}

#[no_mangle]
pub unsafe extern "C" fn add_counter(
    p: *mut Json,
    level: *mut Json,
    ring: *mut Json,
    hole: bool,
) -> *mut Json {
    if count(ring) < 3 || level.is_null() || fabs(polygon_signed_area(ring)) < 0.5f64 {
        return null_mut::<Json>();
    }
    if hole {
        let mut found: bool = false;
        let a: *mut Json = get(p, c"countertops".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(a) {
                {
                    let o: *mut Json = at(a, i);
                    if (is(o, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                        && !flag(o, c"hole".as_ptr().cast_mut())
                        && (in_outline(get(o, c"pts".as_ptr().cast_mut()), center_of(ring)) as i32)
                            != 0
                    {
                        found = true;
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
        if !found {
            return null_mut::<Json>();
        }
    }
    let pts: *mut Json = copy(ring);
    if !normalize_outline(pts) {
        drop(pts);
        return null_mut::<Json>();
    }
    let o: *mut Json = create(p, c"countertops".as_ptr().cast_mut(), id(level));
    put(o, c"pts".as_ptr().cast_mut(), pts);
    if hole {
        setbool(o, c"hole".as_ptr().cast_mut(), true);
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn add_splash(p: *mut Json, level: *mut Json, a: V, b: V) -> *mut Json {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut best: *mut Json = null_mut::<Json>();
    let mut n: V = zeroed::<V>();
    let mut u: V = zeroed::<V>();
    let mut d: f64 = 30.001f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (!is(w, c"levelId".as_ptr().cast_mut(), id(level))
                    || (is(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || length(vec(w)) < 1.0f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let q: V = sub(
                    a,
                    closest(
                        a,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                    ),
                );
                let gap: f64 = length(q) - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                if gap < d {
                    best = w;
                    u = unit(vec(w));
                    n = mul(
                        perp(u),
                        ((if cross(u, q) < 0.0f64 { (-1i32) } else { 1 }) as f64),
                    );
                    d = gap;
                }
            }
            i += 1;
        }
    }
    if best.is_null() {
        return null_mut::<Json>();
    }
    let start: V = add(
        pt(best, c"a".as_ptr().cast_mut()),
        mul(n, num(best, c"thickness".as_ptr().cast_mut()) * 0.5f64),
    );
    let mut t0: f64 = dot(sub(a, start), u);
    let mut t1: f64 = dot(sub(b, start), u);
    if fabs(t0 - t1) < 1.0f64 {
        t0 -= 12.0f64;
        t1 = t0 + 24.0f64;
    }
    let lo: f64 = fmax(0.0f64, round(fmin(t0, t1)));
    let hi: f64 = fmin(length(vec(best)), round(fmax(t0, t1)));
    if hi - lo < 1.0f64 {
        return null_mut::<Json>();
    }
    let o: *mut Json = create(p, c"backsplashes".as_ptr().cast_mut(), id(level));
    setpt(o, c"a".as_ptr().cast_mut(), add(start, mul(u, lo)));
    setpt(o, c"b".as_ptr().cast_mut(), add(start, mul(u, hi)));
    setpt(o, c"n".as_ptr().cast_mut(), n);
    setstr(o, c"wallId".as_ptr().cast_mut(), id(best));
    let z: f64 = default_size(
        p,
        c"base".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
    ) + default_size(
        p,
        c"base".as_ptr().cast_mut(),
        c"counterThickness".as_ptr().cast_mut(),
    );
    setnum(o, c"bottom".as_ptr().cast_mut(), z);
    setnum(
        o,
        c"top".as_ptr().cast_mut(),
        fmax(
            z + 4.0f64,
            default_size(
                p,
                c"wall".as_ptr().cast_mut(),
                c"bottom".as_ptr().cast_mut(),
            ),
        ),
    );
    setnum(o, c"thickness".as_ptr().cast_mut(), 0.75f64);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn custom_counter_draw(mut a: V, mut b: V) -> bool {
    let cmd: i32 = app.variant;
    let mut o: *mut Json = null_mut::<Json>();
    if cmd == SPLASH_DRAW {
        o = add_splash(plan(), floor_data(), a, b);
    } else if cmd == COUNTER_DRAW || cmd == COUNTER_HOLE {
        if dist(a, b) < 1.0f64 {
            b = add(a, v(12.0f64, 12.0f64));
            a = sub(a, v(12.0f64, 12.0f64));
        }
        if fabs(a.x - b.x) < 1.0f64 || fabs(a.y - b.y) < 1.0f64 {
            return true;
        }
        let ring: *mut Json = node(ARRAY);
        push(ring, point(a));
        push(ring, point(v(b.x, a.y)));
        push(ring, point(b));
        push(ring, point(v(a.x, b.y)));
        o = add_counter(plan(), floor_data(), ring, cmd == COUNTER_HOLE);
        drop(ring);
    } else {
        return false;
    }
    if !o.is_null() {
        select_one(o);
        changed(true);
    } else {
        notice(if cmd == SPLASH_DRAW {
            wide_ptr!("Draw along the face of a wall.")
        } else {
            wide_ptr!("Draw a hole inside a custom countertop.")
        });
    }
    return true;
}

unsafe fn contains_member(t: *mut Counter, o: *mut Json) -> bool {
    {
        let mut i: i32 = 0;
        while i < count((*t).members) {
            if strcmp(str(at((*t).members, i)), id(o)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn convert_floor_counters(level: *mut Json, members: *mut Json) -> i32 {
    let mut k: Kitchen = counter_runs(plan(), level);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < k.n {
            {
                let t: *mut Counter = k.tops.offset(i as isize);
                if cabinet_type((*t).owner).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut match_: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count((*t).members) {
                        if !get(members, str(at((*t).members, j))).is_null() {
                            match_ = true;
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
                if !match_ {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let o: *mut Json = add_counter(plan(), level, (*t).outline, false);
                if o.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setstr(o, c"material".as_ptr().cast_mut(), (*t).material);
                setnum(o, c"bottom".as_ptr().cast_mut(), (*t).bottom);
                setnum(o, c"thickness".as_ptr().cast_mut(), (*t).thickness);
                if (*(*t).edge) != 0 {
                    setstr(o, c"edge".as_ptr().cast_mut(), (*t).edge);
                }
                n += 1;
            }
            i += 1;
        }
    }
    free_kitchen(&raw mut k);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn counter_from_selection() -> i32 {
    let p: *mut Json = plan();
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let floors: *mut Json = node(OBJECT);
    let members: *mut Json = node(OBJECT);
    let mut n: i32 = 0;
    'to_finish: {
        {
            let mut i: i32 = 0;
            while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if !cabinet(p, o).top || (item_locked(o) as i32) != 0 {
                        break 'to_finish;
                    }
                    setbool(floors, text(o, c"levelId".as_ptr().cast_mut()), true);
                    setbool(members, id(o), true);
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                {
                    let level: *mut Json = at(levels, i);
                    if !get(floors, id(level)).is_null() {
                        n += convert_floor_counters(level, members);
                    }
                }
                i += 1;
            }
        }
        if n != 0 {
            let tops: *mut Json = get(p, c"countertops".as_ptr().cast_mut());
            select_one(null_mut::<Json>());
            {
                let mut i: i32 = count(tops) - n;
                'cycle3: while i < count(tops) {
                    if !toggle_selection(at(tops, i)) {
                        break 'cycle3;
                    }
                    i += 1;
                }
            }
        }
    }
    drop(floors);
    drop(members);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn change_counter_finish(
    p: *mut Json,
    o: *mut Json,
    slot: *mut i8,
    name: *mut i8,
) -> bool {
    let level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(o, c"levelId".as_ptr().cast_mut()),
    );
    let mut k: Kitchen = counter_runs(p, level);
    let m: *mut Json = ensure(p, c"materials".as_ptr().cast_mut(), OBJECT);
    let mut changed_any: bool = false;
    {
        let mut j: i32 = 0;
        'cycle1: while j < k.n {
            {
                let t: *mut Counter = k.tops.offset(j as isize);
                if cabinet_type((*t).owner).is_null() || !contains_member(t, o) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count((*t).members) {
                        {
                            let mut key: [i8; 768] = [0; 768];
                            let len: i32 = snprintf(
                                &raw mut key as *mut i8,
                                size_of::<[i8; 768]>(),
                                c"%s:%s".as_ptr().cast_mut(),
                                str(at((*t).members, i)),
                                slot,
                            );
                            if (len < 0
                                || len >= ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32))
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !name.is_null() && !is(m, &raw mut key as *mut i8, name) {
                                setstr(m, &raw mut key as *mut i8, name);
                                changed_any = true;
                            } else if name.is_null() && !get(m, &raw mut key as *mut i8).is_null() {
                                unset(m, &raw mut key as *mut i8);
                                changed_any = true;
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    free_kitchen(&raw mut k);
    return changed_any;
}

#[no_mangle]
pub unsafe extern "C" fn custom_counter_spec(o: *mut Json) -> bool {
    let group: *mut i8 = entity_group(plan(), o);
    let splash: bool = strcmp(group, c"backsplashes".as_ptr().cast_mut()) == 0;
    if !splash && !(strcmp(group, c"countertops".as_ptr().cast_mut()) == 0) {
        return false;
    }
    let mats: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let values: *mut Json = node(OBJECT);
    let defaults: *mut Json = copy(o);
    let fields: *mut Setting = (resize(
        null_mut::<c_void>(),
        (((count(get(o, c"pts".as_ptr().cast_mut())) as usize) + 12usize) * size_of::<Setting>()),
    ) as *mut Setting);
    let mut n: i32 = 0;
    let mut paths: *mut [i8; 32] = null_mut::<[i8; 32]>();
    let mut labels: *mut [u16; 64] = null_mut::<[u16; 64]>();
    let mut waterfall: *mut bool = null_mut::<bool>();
    if !splash {
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Countertop"),
            path: c"label".as_ptr().cast_mut(),
            label: wide_ptr!("Label"),
            type_: LABEL,
            ..zeroed()
        };
        if !flag(o, c"hole".as_ptr().cast_mut()) {
            let mut k: Kitchen = counter_runs(plan(), floor_data());
            {
                let mut i: i32 = 0;
                while i < k.n {
                    if (*k.tops.offset(i as isize)).owner == o {
                        let t: Counter = *k.tops.offset(i as isize);
                        setnum(defaults, c"bottom".as_ptr().cast_mut(), t.bottom);
                        setnum(defaults, c"thickness".as_ptr().cast_mut(), t.thickness);
                        setstr(defaults, c"material".as_ptr().cast_mut(), t.material);
                        setstr(defaults, c"edge".as_ptr().cast_mut(), t.edge);
                    }
                    i += 1;
                }
            }
            free_kitchen(&raw mut k);
            (*fields.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Countertop"),
                path: c"bottom".as_ptr().cast_mut(),
                label: wide_ptr!("Bottom above floor"),
                type_: DISTANCE,
                initial: 34.5f64,
                min: -600i32 as f64,
                max: 6000.0f64,
                ..zeroed()
            };
            (*fields.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Countertop"),
                path: c"thickness".as_ptr().cast_mut(),
                label: wide_ptr!("Thickness"),
                type_: POSITIVE,
                initial: 1.5f64,
                min: 0.25f64,
                max: 120.0f64,
                ..zeroed()
            };
            (*fields.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Countertop"),
                path: c"edge".as_ptr().cast_mut(),
                label: wide_ptr!("Edge profile"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose"
                    .as_ptr()
                    .cast_mut(),
                ..zeroed()
            };
            (*fields.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Countertop"),
                path: c"material".as_ptr().cast_mut(),
                label: wide_ptr!("Material"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: null_mut::<i8>(),
                items: mats,
            };
            (*fields.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Countertop"),
                path: c"inherit".as_ptr().cast_mut(),
                label: wide_ptr!("Use cabinet height and thickness"),
                type_: CHECK_BOX,
                ..zeroed()
            };
            let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
            let wf: *mut Json = get(o, c"waterfall".as_ptr().cast_mut());
            let size: i32 = count(pts);
            if size > 0 && size <= 2048 {
                paths = (resize(
                    null_mut::<c_void>(),
                    ((size as usize) * size_of::<[i8; 32]>()),
                ) as *mut [i8; 32]);
                labels = (resize(
                    null_mut::<c_void>(),
                    ((size as usize) * size_of::<[u16; 64]>()),
                ) as *mut [u16; 64]);
                waterfall = edge_flags(wf, size);
                {
                    let mut i: i32 = 0;
                    while i < count(pts) {
                        {
                            snprintf(
                                paths.offset(i as isize) as *mut i8,
                                32usize,
                                c"edge%d".as_ptr().cast_mut(),
                                i,
                            );
                            let a: V = xy(at(pts, i));
                            let b: V = xy(at(pts, (i + 1) % size));
                            swprintf(
                                labels.offset(i as isize) as *mut u16,
                                64usize,
                                wide_ptr!("Edge %d (%.2f in)"),
                                i + 1,
                                dist(a, b),
                            );
                            (*fields.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Setting {
                                page: wide_ptr!("Waterfall ends"),
                                path: paths.offset(i as isize) as *mut i8,
                                label: labels.offset(i as isize) as *mut u16,
                                type_: CHECK_BOX,
                                initial: *waterfall.offset(i as isize) as i32 as f64,
                                ..zeroed()
                            };
                        }
                        i += 1;
                    }
                }
            }
        }
    } else {
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Backsplash"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            initial: 36.0f64,
            min: -600i32 as f64,
            max: 6000.0f64,
            ..zeroed()
        };
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Backsplash"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top above floor"),
            type_: DISTANCE,
            initial: 54.0f64,
            min: -600i32 as f64,
            max: 6000.0f64,
            ..zeroed()
        };
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Backsplash"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 0.75f64,
            min: 0.05f64,
            max: 24.0f64,
            ..zeroed()
        };
        (*fields.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Backsplash"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: mats,
        };
        if (*text(defaults, c"material".as_ptr().cast_mut())) == 0 {
            setstr(
                defaults,
                c"material".as_ptr().cast_mut(),
                cabinet_material(plan(), o, c"backsplash".as_ptr().cast_mut()),
            );
        }
    }
    let mut ui: Inspector = Inspector {
        title: if (splash as i32) != 0 {
            wide_ptr!("Custom Backsplash")
        } else {
            (if (flag(o, c"hole".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Custom Counter Hole")
            } else {
                wide_ptr!("Custom Countertop")
            })
        },
        target: values,
        fields: fields,
        count: n,
        defaults: defaults,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        if ((splash as i32) != 0
            && number(
                values,
                c"top".as_ptr().cast_mut(),
                num(o, c"top".as_ptr().cast_mut()),
            ) <= number(
                values,
                c"bottom".as_ptr().cast_mut(),
                num(o, c"bottom".as_ptr().cast_mut()),
            ))
        {
            notice(wide_ptr!("The top of the panel must be above its bottom."));
        } else {
            if !paths.is_null() {
                let wf: *mut Json = node(ARRAY);
                {
                    let mut i: i32 = 0;
                    while i < count(get(o, c"pts".as_ptr().cast_mut())) {
                        {
                            if option(
                                values,
                                paths.offset(i as isize) as *mut i8,
                                *waterfall.offset(i as isize),
                            ) {
                                push_number(wf, i as f64);
                            }
                            unset(values, paths.offset(i as isize) as *mut i8);
                        }
                        i += 1;
                    }
                }
                if count(wf) != 0 {
                    put(o, c"waterfall".as_ptr().cast_mut(), wf);
                } else {
                    drop(wf);
                    unset(o, c"waterfall".as_ptr().cast_mut());
                }
            }
            if !get(values, c"material".as_ptr().cast_mut()).is_null() {
                let mut slot: [i8; 768] = [0; 768];
                snprintf(
                    &raw mut slot as *mut i8,
                    size_of::<[i8; 768]>(),
                    c"%s:%s".as_ptr().cast_mut(),
                    id(o),
                    if (splash as i32) != 0 {
                        c"backsplash".as_ptr().cast_mut()
                    } else {
                        c"countertop".as_ptr().cast_mut()
                    },
                );
                unset(
                    get(plan(), c"materials".as_ptr().cast_mut()),
                    &raw mut slot as *mut i8,
                );
            }
            let inherit: bool = flag(values, c"inherit".as_ptr().cast_mut());
            unset(values, c"inherit".as_ptr().cast_mut());
            merge_fields(o, values);
            if inherit {
                unset(o, c"bottom".as_ptr().cast_mut());
                unset(o, c"thickness".as_ptr().cast_mut());
            }
            changed(true);
        }
    }
    free(fields as *mut c_void);
    free(waterfall as *mut c_void);
    free(paths as *mut c_void);
    free(labels as *mut c_void);
    release_finish_choices(mats);
    drop(values);
    drop(defaults);
    return true;
}
