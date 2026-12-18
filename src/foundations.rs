use crate::*;
const BASE_SEGMENTS: i32 = 8192;
const BASE_PIERS: i32 = 8192;
#[repr(C)]
#[derive(Copy, Clone)]
struct Support {
    pub a: V,
    pub b: V,
    pub dir: V,
    pub shift: V,
    pub ends: [V; 2],
    pub group: i32,
    pub exterior: bool,
    pub garage: bool,
    pub used: bool,
    pub through: [bool; 2],
}
unsafe fn rounded(x: f64) -> f64 {
    return round(x * 1000.0f64) / 1000.0f64;
}

unsafe fn precise(p: V) -> V {
    return v(rounded(p.x), rounded(p.y));
}

unsafe fn side_kind(p: *mut Json, f: *mut Faces, i: i32) -> i32 {
    if (i < 0 || !building_room(p, (*f).room.offset(i as isize))) {
        return 0;
    }
    let t: *mut Json = (*(*f).room.offset(i as isize)).tag;
    return if strcmp(room_kind(app.lib, p, t), c"garage".as_ptr().cast_mut()) == 0 {
        2
    } else {
        1
    };
}

unsafe fn root_segment(lines: *mut Support, mut i: i32) -> i32 {
    while (*lines.offset(i as isize)).group != i {
        (*lines.offset(i as isize)).group =
            (*lines.offset((*lines.offset(i as isize)).group as isize)).group;
        i = (*lines.offset(i as isize)).group;
    }
    return i;
}

unsafe fn touch(a: V, b: V) -> bool {
    return dist(a, b) < 0.05f64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Endpoints {
    pub heads: *mut i32,
    pub next: *mut i32,
    pub items: *mut i32,
    pub seen: *mut bool,
    pub mask: i32,
    pub count: i32,
}
unsafe fn endpoint_cell(value: f64) -> i32 {
    return floor(clamp(value, -1000000000.0f64, 1000000000.0f64)) as i32;
}

unsafe fn endpoint_bin(e: *mut Endpoints, x: i32, y: i32) -> i32 {
    return ((((x as u32) * 73856093u32) ^ ((y as u32) * 19349663u32)) & ((*e).mask as u32)) as i32;
}

unsafe fn link_endpoint(e: *mut Endpoints, slot: i32, q: V) {
    let key: i32 = endpoint_bin(e, endpoint_cell(q.x), endpoint_cell(q.y));
    (*(*e).next.offset(slot as isize)) = *(*e).heads.offset(key as isize);
    (*(*e).heads.offset(key as isize)) = slot;
}

unsafe fn move_endpoint(e: *mut Endpoints, slot: i32, old: V, q: V) {
    if (*e).heads.is_null() {
        return;
    }
    let key: i32 = endpoint_bin(e, endpoint_cell(old.x), endpoint_cell(old.y));
    let mut link: *mut i32 = (*e).heads.offset(key as isize);
    while (*link) >= 0 && (*link) != slot {
        link = (*e).next.offset(*link as isize);
    }
    if (*link) >= 0 {
        (*link) = *(*e).next.offset(slot as isize);
    }
    link_endpoint(e, slot, q);
}

unsafe fn index_ends(lines: *mut Support, n: i32) -> Endpoints {
    if n <= 0 {
        return zeroed::<Endpoints>();
    }
    let mut e: Endpoints = Endpoints {
        items: (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32),
        ..zeroed()
    };
    if n < 32 {
        {
            let mut i: i32 = 0;
            while i < n {
                (*e.items.offset(i as isize)) = i;
                i += 1;
            }
        }
        e.count = n;
        return e;
    }
    let mut bins: i32 = 64;
    while bins < 4 * n {
        bins *= 2;
    }
    e.mask = bins - 1;
    e.heads = (resize(null_mut::<c_void>(), ((bins as usize) * size_of::<i32>())) as *mut i32);
    e.next = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<i32>()),
    ) as *mut i32);
    e.seen = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<bool>())) as *mut bool);
    {
        let mut i: i32 = 0;
        while i < bins {
            (*e.heads.offset(i as isize)) = -1i32;
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                link_endpoint(&raw mut e, i * 2, (*lines.offset(i as isize)).a);
                link_endpoint(&raw mut e, i * 2 + 1, (*lines.offset(i as isize)).b);
                (*e.seen.offset(i as isize)) = false;
            }
            i += 1;
        }
    }
    return e;
}

unsafe fn release_ends(e: *mut Endpoints) {
    free((*e).heads as *mut c_void);
    free((*e).next as *mut c_void);
    free((*e).items as *mut c_void);
    free((*e).seen as *mut c_void);
}

unsafe extern "C" fn endpoint_order(a: *mut c_void, b: *mut c_void) -> i32 {
    return (*(a as *mut i32)) - (*(b as *mut i32));
}

unsafe fn near_end(e: *mut Endpoints, p: V, other: *mut V) {
    if (*e).heads.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < (*e).count {
            (*(*e).seen.offset(*(*e).items.offset(i as isize) as isize)) = false;
            i += 1;
        }
    }
    (*e).count = 0;
    {
        let mut pass: i32 = 0;
        while (pass <= ((other != (null_mut::<c_void>() as *mut V)) as i32)) {
            {
                let q: V = if pass != 0 { (*other) } else { p };
                let x0: i32 = endpoint_cell(q.x - 0.051f64);
                let x1: i32 = endpoint_cell(q.x + 0.051f64);
                let y0: i32 = endpoint_cell(q.y - 0.051f64);
                let y1: i32 = endpoint_cell(q.y + 0.051f64);
                {
                    let mut x: i32 = x0;
                    while x <= x1 {
                        {
                            let mut y: i32 = y0;
                            while y <= y1 {
                                {
                                    let mut k: i32 =
                                        *(*e).heads.offset(endpoint_bin(e, x, y) as isize);
                                    while k >= 0 {
                                        {
                                            let i: i32 = k / 2;
                                            if !(*(*e).seen.offset(i as isize)) {
                                                (*(*e).seen.offset(i as isize)) = true;
                                                (*(*e).items.offset({
                                                    let place = &raw mut (*e).count;
                                                    let old = *place;
                                                    *place += 1;
                                                    old
                                                }
                                                    as isize)) = i;
                                            }
                                        }
                                        k = *(*e).next.offset(k as isize);
                                    }
                                }
                                y += 1;
                            }
                        }
                        x += 1;
                    }
                }
            }
            pass += 1;
        }
    }
    if (*e).count > 1 {
        qsort(
            (*e).items as *mut c_void,
            (*e).count as usize,
            size_of::<i32>(),
            endpoint_order as *mut c_void,
        );
    }
}

unsafe fn connect(s: *mut Support, t: *mut Support) -> bool {
    return (touch((*s).a, (*t).a) as i32) != 0
        || (touch((*s).a, (*t).b) as i32) != 0
        || (touch((*s).b, (*t).a) as i32) != 0
        || (touch((*s).b, (*t).b) as i32) != 0;
}

unsafe fn compact_lines(lines: *mut Support, n: i32) -> i32 {
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if !(*lines.offset(i as isize)).used
                && dist((*lines.offset(i as isize)).a, (*lines.offset(i as isize)).b) >= 1.0f64
            {
                (*lines.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *lines.offset(i as isize);
            }
            i += 1;
        }
    }
    return m;
}

unsafe fn has_break(p: *mut Json, level: *mut Json, q: V, axis: V) -> bool {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if ((is(w, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                    && (flag(w, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
                    && fabs(cross(unit(vec(w)), axis)) < 0.001f64
                    && ((touch(pt(w, c"a".as_ptr().cast_mut()), q) as i32) != 0
                        || (touch(pt(w, c"b".as_ptr().cast_mut()), q) as i32) != 0))
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

// Plain joints are removed from the calculation itself. For generated walls
// only, a straight line may also continue past branches on one side.

unsafe fn join_lines(p: *mut Json, level: *mut Json, lines: *mut Support, n: i32) -> i32 {
    let mut ends: Endpoints = index_ends(lines, n);
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let s: *mut Support = lines.offset(i as isize);
                if (*s).used {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    while end < 2 {
                        'cycle3: loop {
                            let q: V = if end != 0 { (*s).b } else { (*s).a };
                            let mut other_end: V = zeroed::<V>();
                            let mut continuation: i32 = -1i32;
                            let mut sides: i32 = 0;
                            near_end(&raw mut ends, q, null_mut::<V>());
                            {
                                let mut k: i32 = 0;
                                'cycle4: while k < ends.count {
                                    {
                                        let j: i32 = *ends.items.offset(k as isize);
                                        let t: *mut Support = lines.offset(j as isize);
                                        if j == i
                                            || ((*t).used as i32) != 0
                                            || (!touch((*t).a, q) && !touch((*t).b, q))
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        let other: V = if (touch((*t).a, q) as i32) != 0 {
                                            (*t).b
                                        } else {
                                            (*t).a
                                        };
                                        let side: f64 = cross((*s).dir, sub(other, q));
                                        if fabs(cross((*s).dir, (*t).dir)) < 0.001f64
                                            && fabs(side) < 0.01f64
                                        {
                                            if (continuation >= 0
                                                || dot(sub(other, q), (*s).dir)
                                                    * ((if end != 0 { 1 } else { (-1i32) }) as f64)
                                                    <= 0.0f64)
                                            {
                                                continuation = -1i32;
                                                break 'cycle4;
                                            }
                                            other_end = other;
                                            continuation = j;
                                        } else {
                                            sides |= if side > 0.0f64 { 1 } else { 2 };
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if (continuation < 0
                                || sides == 3
                                || (if !level.is_null() {
                                    ((sides == 0) as i32)
                                } else {
                                    sides
                                }) != 0)
                            {
                                break 'cycle3;
                            }
                            let t: *mut Support = lines.offset(continuation as isize);
                            if level.is_null() && ((*t).exterior as i32) != ((*s).exterior as i32) {
                                break 'cycle3;
                            }
                            if !level.is_null() && (has_break(p, level, q, (*s).dir) as i32) != 0 {
                                break 'cycle3;
                            }
                            move_endpoint(&raw mut ends, i * 2 + end, q, other_end);
                            if end != 0 {
                                (*s).b = other_end;
                            } else {
                                (*s).a = other_end;
                            }
                            {
                                let place = &raw mut (*s).garage;
                                *place = ((*place as i32) | ((*t).garage as i32)) != 0;
                                *place
                            };
                            {
                                let place = &raw mut (*s).exterior;
                                *place = ((*place as i32) | ((*t).exterior as i32)) != 0;
                                *place
                            };
                            (*t).used = true;
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    release_ends(&raw mut ends);
    return compact_lines(lines, n);
}

unsafe fn support_lines(
    p: *mut Json,
    f: *mut Faces,
    width: f64,
    lines: *mut Support,
    perimeter: bool,
) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let left: i32 = side_kind(p, f, e.left);
                let right: i32 = side_kind(p, f, e.right);
                if left == right
                    && !(left == 1
                        && (flag(e.wall, c"bearingFooting".as_ptr().cast_mut()) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if left != 0 && right != 0 && (perimeter as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let outside: bool = left == 0 || right == 0;
                let mut a: V = e.a;
                let mut b: V = e.b;
                if left == 0 {
                    a = e.b;
                    b = e.a;
                }
                let d: V = unit(sub(b, a));
                (*lines.offset(n as isize)) = Support {
                    a: a,
                    b: b,
                    dir: d,
                    shift: if (outside as i32) != 0 {
                        mul(
                            perp(d),
                            (width - num(e.wall, c"thickness".as_ptr().cast_mut())) * 0.5f64,
                        )
                    } else {
                        v(0.0f64, 0.0f64)
                    },
                    group: n,
                    exterior: outside,
                    garage: left == 2 || right == 2,
                    ..zeroed()
                };
                n += 1;
            }
            i += 1;
        }
    }
    let mut ends: Endpoints = index_ends(lines, n);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                near_end(
                    &raw mut ends,
                    (*lines.offset(i as isize)).a,
                    &raw mut (*lines.offset(i as isize)).b,
                );
                {
                    let mut k: i32 = 0;
                    'cycle3: while (k < ends.count && (*ends.items.offset(k as isize)) < i) {
                        {
                            let j: i32 = *ends.items.offset(k as isize);
                            let s: *mut Support = lines.offset(i as isize);
                            let t: *mut Support = lines.offset(j as isize);
                            if fabs(cross((*s).dir, (*t).dir)) > 0.001f64
                                || !connect(s, t)
                                || fabs(cross((*s).dir, sub((*t).a, (*s).a))) > 0.5f64
                                || fabs(cross((*s).dir, sub((*t).b, (*s).a))) > 0.5f64
                            {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            (*(&raw mut (*s).through as *mut bool).offset(
                                (((touch((*s).b, (*t).a) as i32) != 0
                                    || (touch((*s).b, (*t).b) as i32) != 0)
                                    as i32) as isize,
                            )) = true;
                            (*(&raw mut (*t).through as *mut bool).offset(
                                (((touch((*t).b, (*s).a) as i32) != 0
                                    || (touch((*t).b, (*s).b) as i32) != 0)
                                    as i32) as isize,
                            )) = true;
                            let a: i32 = root_segment(lines, i);
                            let b: i32 = root_segment(lines, j);
                            if a == b {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            let first: bool = (if ((*lines.offset(a as isize)).exterior as i32)
                                != ((*lines.offset(b as isize)).exterior as i32)
                            {
                                ((*lines.offset(a as isize)).exterior as i32)
                            } else {
                                ((dist(
                                    (*lines.offset(a as isize)).a,
                                    (*lines.offset(a as isize)).b,
                                ) > dist(
                                    (*lines.offset(b as isize)).a,
                                    (*lines.offset(b as isize)).b,
                                )) as i32)
                            }) != 0;
                            (*lines.offset((if (first as i32) != 0 { b } else { a }) as isize))
                                .group = if (first as i32) != 0 { a } else { b };
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let ref_: *mut Support = lines.offset(root_segment(lines, i) as isize);
                let normal: V = perp((*lines.offset(i as isize)).dir);
                (*lines.offset(i as isize)).shift = mul(
                    normal,
                    dot(
                        normal,
                        sub(add((*ref_).a, (*ref_).shift), (*lines.offset(i as isize)).a),
                    ),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let s: *mut Support = lines.offset(i as isize);
                {
                    let mut end: i32 = 0;
                    while end < 2 {
                        {
                            let q: V = if end != 0 { (*s).b } else { (*s).a };
                            let origin: V = add(q, (*s).shift);
                            let mut best: V = origin;
                            let mut confidence: f64 = 0.0f64;
                            near_end(&raw mut ends, q, null_mut::<V>());
                            {
                                let mut k: i32 = 0;
                                'cycle7: while k < ends.count {
                                    {
                                        let j: i32 = *ends.items.offset(k as isize);
                                        let t: *mut Support = lines.offset(j as isize);
                                        if i == j || (!touch(q, (*t).a) && !touch(q, (*t).b)) {
                                            {
                                                k += 1;
                                                continue 'cycle7;
                                            }
                                        }
                                        let det: f64 = cross((*s).dir, (*t).dir);
                                        if fabs(det) < 0.001f64 {
                                            {
                                                k += 1;
                                                continue 'cycle7;
                                            }
                                        }
                                        let d: f64 =
                                            cross(sub(add(q, (*t).shift), origin), (*t).dir) / det;
                                        let score: f64 = fabs(det)
                                            + ((if !(*(&raw mut (*s).through as *mut bool)
                                                .offset(end as isize))
                                                && (*(&raw mut (*t).through as *mut bool)
                                                    .offset(touch(q, (*t).b) as isize)
                                                    as i32)
                                                    != 0
                                            {
                                                2
                                            } else {
                                                0
                                            })
                                                as f64);
                                        let limit: f64 = 4.0f64
                                            * fmax(
                                                width,
                                                fmax(length((*s).shift), length((*t).shift)),
                                            )
                                            + 2.0f64;
                                        if score > confidence
                                            && hypot(d, length((*s).shift)) <= limit
                                        {
                                            best = add(origin, mul((*s).dir, d));
                                            confidence = score;
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            (*(&raw mut (*s).ends as *mut V).offset(end as isize)) = precise(best);
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    release_ends(&raw mut ends);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*lines.offset(i as isize)).a =
                    *(&raw mut (*lines.offset(i as isize)).ends as *mut V).offset(0isize);
                (*lines.offset(i as isize)).b =
                    *(&raw mut (*lines.offset(i as isize)).ends as *mut V).offset(1isize);
            }
            i += 1;
        }
    }
    return join_lines(p, null_mut::<Json>(), lines, n);
}

unsafe fn loops_from_lines(lines: *mut Support, n: i32) -> *mut Json {
    let mut ends: Endpoints = index_ends(lines, n);
    let rings: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                if ((*lines.offset(i as isize)).used as i32) != 0
                    || !(*lines.offset(i as isize)).exterior
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = i;
                let ring: *mut Json = node(ARRAY);
                let mut closed: bool = false;
                'cycle2: while k >= 0 && !(*lines.offset(k as isize)).used {
                    let s: *mut Support = lines.offset(k as isize);
                    (*s).used = true;
                    push(ring, point((*s).a));
                    if touch((*s).b, (*lines.offset(i as isize)).a) {
                        closed = true;
                        break 'cycle2;
                    }
                    k = -1i32;
                    let mut best: f64 = -1000000000.0f64;
                    near_end(&raw mut ends, (*s).b, null_mut::<V>());
                    {
                        let mut z: i32 = 0;
                        'cycle3: while z < ends.count {
                            {
                                let j: i32 = *ends.items.offset(z as isize);
                                if ((*lines.offset(j as isize)).used as i32) != 0
                                    || !(*lines.offset(j as isize)).exterior
                                    || !touch((*s).b, (*lines.offset(j as isize)).a)
                                {
                                    {
                                        z += 1;
                                        continue 'cycle3;
                                    }
                                }
                                let angle: f64 = atan2(
                                    cross((*s).dir, (*lines.offset(j as isize)).dir),
                                    dot((*s).dir, (*lines.offset(j as isize)).dir),
                                );
                                if angle > best {
                                    best = angle;
                                    k = j;
                                }
                            }
                            z += 1;
                        }
                    }
                }
                if (closed as i32) != 0 && (normalize_outline(ring) as i32) != 0 {
                    push(rings, ring);
                } else {
                    drop(ring);
                }
            }
            i += 1;
        }
    }
    release_ends(&raw mut ends);
    return rings;
}

unsafe extern "C" fn order_span(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn add_girder(beams: *mut Json, a: V, b: V) {
    if dist(a, b) < 1.0f64 || count(beams) >= BASE_SEGMENTS {
        return;
    }
    let item: *mut Json = push(beams, node(OBJECT));
    setpt(item, c"a".as_ptr().cast_mut(), precise(a));
    setpt(item, c"b".as_ptr().cast_mut(), precise(b));
}

unsafe fn pier_girders(
    beams: *mut Json,
    piers: *mut Json,
    rings: *mut Json,
    axis: V,
    spacing: f64,
) {
    let normal: V = perp(axis);
    {
        let mut k: i32 = 0;
        while k < count(rings) {
            {
                let ring: *mut Json = at(rings, k);
                let mut lo: f64 = 1e+20f64;
                let mut hi: f64 = -1e+20f64;
                {
                    let mut i: i32 = 0;
                    while i < count(ring) {
                        {
                            let d: f64 = dot(normal, xy(at(ring, i)));
                            lo = fmin(d, lo);
                            hi = fmax(d, hi);
                        }
                        i += 1;
                    }
                }
                lo += 2.25f64;
                hi -= 2.25f64;
                let spans: i32 = clamp(
                    ceil((hi - lo) / spacing - 1e-09f64),
                    1.0f64,
                    BASE_SEGMENTS as f64,
                ) as i32;
                let cuts: *mut f64 = (resize(
                    null_mut::<c_void>(),
                    ((count(ring) as usize) * size_of::<f64>()),
                ) as *mut f64);
                {
                    let mut j: i32 = 1;
                    while j < spans && count(beams) < BASE_SEGMENTS {
                        {
                            let d: f64 = lo + ((hi - lo) * (j as f64)) / (spans as f64);
                            let mut m: i32 = 0;
                            {
                                let mut i: i32 = 0;
                                'cycle4: while i < count(ring) {
                                    {
                                        let a: V = xy(at(ring, i));
                                        let b: V = xy(at(ring, (i + 1) % count(ring)));
                                        let h: f64 = dot(normal, a);
                                        let h1: f64 = dot(normal, b);
                                        if ((h > d) as i32) == ((h1 > d) as i32) {
                                            {
                                                i += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        (*cuts.offset({
                                            let place = &raw mut m;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) =
                                            dot(axis, add(a, mul(sub(b, a), (d - h) / (h1 - h))));
                                    }
                                    i += 1;
                                }
                            }
                            qsort(
                                cuts as *mut c_void,
                                m as usize,
                                size_of::<f64>(),
                                order_span as *mut c_void,
                            );
                            {
                                let mut i: i32 = 0;
                                'cycle5: while i + 1 < m {
                                    {
                                        let a: f64 = (*cuts.offset(i as isize)) + 2.25f64;
                                        let b: f64 = (*cuts.offset((i + 1) as isize)) - 2.25f64;
                                        if b - a <= 12.0f64 {
                                            {
                                                i += 2;
                                                continue 'cycle5;
                                            }
                                        }
                                        add_girder(
                                            beams,
                                            add(mul(axis, a), mul(normal, d)),
                                            add(mul(axis, b), mul(normal, d)),
                                        );
                                    }
                                    i += 2;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free(cuts as *mut c_void);
            }
            k += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < count(beams) {
            {
                let beam: *mut Json = at(beams, k);
                let a: V = pt(beam, c"a".as_ptr().cast_mut());
                let b: V = pt(beam, c"b".as_ptr().cast_mut());
                let n: i32 = clamp(
                    ceil(dist(a, b) / spacing - 1e-09f64),
                    1.0f64,
                    BASE_PIERS as f64,
                ) as i32;
                {
                    let mut j: i32 = 0;
                    while j <= n {
                        {
                            if count(piers) >= BASE_PIERS {
                                return;
                            }
                            let q: V = precise(add(a, mul(sub(b, a), (j as f64) / (n as f64))));
                            let mut found: bool = false;
                            {
                                let mut i: i32 = 0;
                                'cycle8: while i < count(piers) {
                                    if dist(q, xy(at(piers, i))) < 12.0f64 {
                                        found = true;
                                        break 'cycle8;
                                    }
                                    i += 1;
                                }
                            }
                            if !found {
                                push(piers, point(q));
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn level_footprints(p: *mut Json, faces: *mut Faces) -> *mut Json {
    if (*faces).limited {
        return null_mut::<Json>();
    }
    let lines: *mut Support = (resize(
        null_mut::<c_void>(),
        (size_of::<Support>() * ((*faces).edges as usize)),
    ) as *mut Support);
    let n: i32 = support_lines(p, faces, 0.0f64, lines, true);
    let rings: *mut Json = loops_from_lines(lines, n);
    free(lines as *mut c_void);
    return rings;
}

#[no_mangle]
pub unsafe extern "C" fn site_footprints(p: *mut Json) -> *mut Json {
    let l: *mut Json = site_floor(p);
    if l.is_null() {
        return node(ARRAY);
    }
    let mut f: Faces = detect(p, id(l));
    let rings: *mut Json = level_footprints(p, &raw mut f);
    free_faces(&raw mut f);
    return if !rings.is_null() { rings } else { node(ARRAY) };
}

#[no_mangle]
pub unsafe extern "C" fn foundation_layout(p: *mut Json) -> *mut Json {
    let result: *mut Json = node(OBJECT);
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    if l.is_null() || !flag(f, c"built".as_ptr().cast_mut()) {
        return result;
    }
    let piers: bool = is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut());
    let mut faces: Faces = detect(p, id(l));
    let lines: *mut Support = (resize(
        null_mut::<c_void>(),
        (size_of::<Support>() * (faces.edges as usize)),
    ) as *mut Support);
    let mut n: i32 = support_lines(p, &raw mut faces, 0.0f64, lines, true);
    let rings: *mut Json = put(
        result,
        c"loops".as_ptr().cast_mut(),
        loops_from_lines(lines, n),
    );
    if is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) {
        let bearing: *mut Json = put(result, c"bearing".as_ptr().cast_mut(), node(ARRAY));
        n = support_lines(
            p,
            &raw mut faces,
            number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
            lines,
            false,
        );
        {
            let mut i: i32 = 0;
            while i < n {
                if !(*lines.offset(i as isize)).exterior && !(*lines.offset(i as isize)).garage {
                    add_girder(
                        bearing,
                        (*lines.offset(i as isize)).a,
                        (*lines.offset(i as isize)).b,
                    );
                }
                i += 1;
            }
        }
    }
    if piers {
        let beams: *mut Json = put(result, c"beams".as_ptr().cast_mut(), node(ARRAY));
        let posts: *mut Json = put(result, c"piers".as_ptr().cast_mut(), node(ARRAY));
        n = support_lines(p, &raw mut faces, 4.5f64, lines, false);
        let mut axis: V = v(1.0f64, 0.0f64);
        let mut longest: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let s: Support = *lines.offset(i as isize);
                    add_girder(beams, s.a, s.b);
                    if dist(s.a, s.b) > longest {
                        longest = dist(s.a, s.b);
                        axis = s.dir;
                    }
                }
                i += 1;
            }
        }
        pier_girders(
            beams,
            posts,
            rings,
            axis,
            clamp(
                number(f, c"pierSpacing".as_ptr().cast_mut(), 96.0f64),
                24.0f64,
                12000.0f64,
            ),
        );
    }
    free(lines as *mut c_void);
    free_faces(&raw mut faces);
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn grade_height(p: *mut Json) -> f64 {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let floor1: *mut Json = site_floor(p);
    if !option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
        return number(f, c"grade".as_ptr().cast_mut(), -19.5f64);
    }
    if is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) {
        return -8i32 as f64;
    }
    if is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) {
        return ((-num(floor1, c"floorThickness".as_ptr().cast_mut()))
            - number(f, c"pierHeight".as_ptr().cast_mut(), 36.0f64))
            + 12.0f64;
    }
    return (-num(floor1, c"floorThickness".as_ptr().cast_mut()))
        - (if (option(f, c"sillPlate".as_ptr().cast_mut(), true) as i32) != 0 {
            1.5f64
        } else {
            0.0f64
        })
        - 6.0f64;
}

unsafe fn height_key(f: *mut Json) -> *mut i8 {
    return if (is(
        f,
        c"type".as_ptr().cast_mut(),
        c"basement".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"basementHeight".as_ptr().cast_mut()
    } else {
        (if (is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) as i32) != 0 {
            c"pierHeight".as_ptr().cast_mut()
        } else {
            c"stemHeight".as_ptr().cast_mut()
        })
    };
}

unsafe fn foundation_height(f: *mut Json) -> f64 {
    return number(
        f,
        height_key(f),
        if (is(
            f,
            c"type".as_ptr().cast_mut(),
            c"basement".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            97.125f64
        } else {
            ((if (is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) as i32) != 0 {
                36
            } else {
                30
            }) as f64)
        },
    );
}

unsafe fn foundation_tags(p: *mut Json, level: *mut Json, above: *mut Faces) -> bool {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let m: *mut Json = get(p, c"materials".as_ptr().cast_mut());
    let mut rooms: Faces = detect(p, id(level));
    if rooms.limited {
        free_faces(&raw mut rooms);
        return false;
    }
    {
        let mut i: i32 = count(tags) - 1;
        'cycle1: while i >= 0 {
            {
                let tag: *mut Json = at(tags, i);
                if !is(tag, c"levelId".as_ptr().cast_mut(), id(level))
                    || !flag(tag, c"foundationAuto".as_ptr().cast_mut())
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                while (k < rooms.n && (*rooms.room.offset(k as isize)).tag != tag) {
                    k += 1;
                }
                if k == rooms.n {
                    erase(p, tag);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < rooms.n {
            {
                let r: *mut Room = rooms.room.offset(i as isize);
                let mut tag: *mut Json = (*r).tag;
                if !tag.is_null() && !flag(tag, c"foundationAuto".as_ptr().cast_mut()) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if tag.is_null() {
                    tag = create(p, c"roomTags".as_ptr().cast_mut(), id(level));
                    setbool(tag, c"foundationAuto".as_ptr().cast_mut(), true);
                }
                setpt(
                    tag,
                    c"at".as_ptr().cast_mut(),
                    v(
                        round((*r).label.x * 100.0f64) / 100.0f64,
                        round((*r).label.y * 100.0f64) / 100.0f64,
                    ),
                );
                let garage: bool = side_kind(p, above, room_at(above, (*r).label)) == 2;
                if (garage as i32) != 0
                    || (is(
                        f,
                        c"type".as_ptr().cast_mut(),
                        c"basement".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    setstr(
                        tag,
                        c"name".as_ptr().cast_mut(),
                        if (garage as i32) != 0 {
                            c"Garage Slab".as_ptr().cast_mut()
                        } else {
                            c"Basement".as_ptr().cast_mut()
                        },
                    );
                    unset(tag, c"type".as_ptr().cast_mut());
                } else {
                    unset(tag, c"name".as_ptr().cast_mut());
                    setstr(
                        tag,
                        c"type".as_ptr().cast_mut(),
                        c"crawlspace".as_ptr().cast_mut(),
                    );
                }
                let mut slot: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut slot as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"%s:floor".as_ptr().cast_mut(),
                    id(tag),
                );
                let prior: *mut i8 = text(m, &raw mut slot as *mut i8);
                if (*prior) == 0
                    || strcmp(prior, c"gravel".as_ptr().cast_mut()) == 0
                    || strcmp(prior, c"concrete".as_ptr().cast_mut()) == 0
                {
                    setstr(
                        m,
                        &raw mut slot as *mut i8,
                        if !garage
                            && (is(
                                f,
                                c"type".as_ptr().cast_mut(),
                                c"basement".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                        {
                            c"concrete".as_ptr().cast_mut()
                        } else {
                            c"gravel".as_ptr().cast_mut()
                        },
                    );
                }
            }
            i += 1;
        }
    }
    free_faces(&raw mut rooms);
    return true;
}

unsafe fn layout_supports(p: *mut Json, level: *mut Json, lines: *mut Support, mut n: i32) -> i32 {
    n = join_lines(p, level, lines, n);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut manual: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            if (is(at(walls, i), c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                && !flag(at(walls, i), c"foundationAuto".as_ptr().cast_mut())
            {
                manual = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if !manual {
        return n;
    }
    let pieces: *mut Support = (resize(
        null_mut::<c_void>(),
        ((BASE_SEGMENTS as usize) * size_of::<Support>()),
    ) as *mut Support);
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let s: Support = *lines.offset(i as isize);
                let mut size: i32 = 0;
                let spans: *mut FreeWallInterval = wall_spans(
                    p,
                    id(level),
                    s.a,
                    s.b,
                    true,
                    null_mut::<*mut Json>(),
                    &raw mut size,
                );
                if size > BASE_SEGMENTS - m {
                    free(spans as *mut c_void);
                    free(pieces as *mut c_void);
                    return -1i32;
                }
                let axis: V = unit(sub(s.b, s.a));
                {
                    let mut j: i32 = 0;
                    while j < size {
                        {
                            (*pieces.offset(m as isize)) = s;
                            (*pieces.offset(m as isize)).a =
                                precise(add(s.a, mul(axis, (*spans.offset(j as isize)).start)));
                            (*pieces.offset(m as isize)).b =
                                precise(add(s.a, mul(axis, (*spans.offset(j as isize)).end)));
                            m += 1;
                        }
                        j += 1;
                    }
                }
                free(spans as *mut c_void);
            }
            i += 1;
        }
    }
    memcpy(
        lines as *mut c_void,
        pieces as *mut c_void,
        ((m as usize) * size_of::<Support>()),
    );
    free(pieces as *mut c_void);
    return m;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OldSupport {
    pub wall: *mut Json,
    pub a: V,
    pub b: V,
    pub axis: V,
    pub used: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SupportedOpening {
    pub opening: *mut Json,
    pub center: V,
    pub axis: V,
}
unsafe fn inherit_footing(w: *mut Json, old: *mut OldSupport, n: i32, axis: V, mid: V) {
    static mut keys: [*mut i8; 9] = unsafe {
        [
            c"footing".as_ptr().cast_mut(),
            c"footingWidth".as_ptr().cast_mut(),
            c"footingDepth".as_ptr().cast_mut(),
            c"footingOffset".as_ptr().cast_mut(),
            c"footingAlign".as_ptr().cast_mut(),
            c"sillPlate".as_ptr().cast_mut(),
            c"sillWidth".as_ptr().cast_mut(),
            c"sillHeight".as_ptr().cast_mut(),
            c"sillCount".as_ptr().cast_mut(),
        ]
    };
    let mut best: f64 = 60.0f64;
    let mut src: *mut Json = null_mut::<Json>();
    {
        let mut j: i32 = 0;
        'cycle1: while j < n {
            {
                let x: OldSupport = *old.offset(j as isize);
                if fabs(cross(axis, x.axis)) > 0.001f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = dot(sub(mid, x.a), x.axis);
                let off: f64 = fabs(cross(sub(mid, x.a), x.axis));
                if t < (-0.5f64) || t > dist(x.a, x.b) + 0.5f64 || off >= best {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                best = off;
                src = x.wall;
            }
            j += 1;
        }
    }
    if !src.is_null() {
        {
            let mut j: i32 = 0;
            while (j < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let value: *mut Json =
                        get(src, *(&raw mut keys as *mut *mut i8).offset(j as isize));
                    if !value.is_null() {
                        put(
                            w,
                            *(&raw mut keys as *mut *mut i8).offset(j as isize),
                            copy(value),
                        );
                    }
                }
                j += 1;
            }
        }
    }
}

unsafe fn support_match(old: *mut OldSupport, count0: i32, s: *mut Support, exact: bool) -> i32 {
    let mut match_: i32 = -1i32;
    let mut best: f64 = 1.0f64;
    {
        let mut j: i32 = 0;
        'cycle1: while j < count0 {
            {
                let x: OldSupport = *old.offset(j as isize);
                if x.used {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if ((touch(x.a, (*s).a) as i32) != 0 && (touch(x.b, (*s).b) as i32) != 0)
                    || ((touch(x.a, (*s).b) as i32) != 0 && (touch(x.b, (*s).a) as i32) != 0)
                {
                    return j;
                }
                if (exact as i32) != 0 || fabs(cross((*s).dir, x.axis)) > 0.001f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let off: f64 = fabs(cross((*s).dir, sub(x.a, (*s).a)));
                if off > 0.05f64 || fabs(cross((*s).dir, sub(x.b, (*s).a))) > 0.05f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = dot((*s).dir, sub(x.a, (*s).a));
                let b: f64 = dot((*s).dir, sub(x.b, (*s).a));
                let common: f64 = fmin(fmax(a, b), dist((*s).a, (*s).b)) - fmax(0.0f64, fmin(a, b));
                if common > best {
                    best = common;
                    match_ = j;
                }
            }
            j += 1;
        }
    }
    return match_;
}

unsafe fn restore_openings(p: *mut Json, level: *mut Json, open: *mut SupportedOpening, n: i32) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut k: i32 = 0;
        'cycle1: while k < n {
            {
                let op: *mut Json = (*open.offset(k as isize)).opening;
                let mut to: *mut Json = null_mut::<Json>();
                let mut offset: f64 = 0.0f64;
                let mut best: f64 = 12.0f64;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if !is(w, c"levelId".as_ptr().cast_mut(), id(level))
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"divider".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let u: V = unit(vec(w));
                            let rel: V = sub(
                                (*open.offset(k as isize)).center,
                                pt(w, c"a".as_ptr().cast_mut()),
                            );
                            let x: f64 = dot(rel, u);
                            let off: f64 = fabs(cross(rel, u));
                            if x < 0.0f64 || x > length(vec(w)) || off >= best {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            to = w;
                            best = off;
                            offset = x;
                        }
                        j += 1;
                    }
                }
                if to.is_null() {
                    erase(p, op);
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                if (dot((*open.offset(k as isize)).axis, vec(to)) < 0.0f64) {
                    turn_opening(p, op);
                }
                if !is(op, c"wallId".as_ptr().cast_mut(), id(to)) {
                    setstr(op, c"wallId".as_ptr().cast_mut(), id(to));
                }
                if fabs(num(op, c"offset".as_ptr().cast_mut()) - offset) > 1e-06f64 {
                    setnum(op, c"offset".as_ptr().cast_mut(), offset);
                }
            }
            k += 1;
        }
    }
    if n != 0 {
        refit_openings(p);
    }
}

unsafe fn match_supports(p: *mut Json, level: *mut Json, lines: *mut Support, mut n: i32) -> bool {
    n = layout_supports(p, level, lines, n);
    if n < 0 {
        return false;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let mut old_count: i32 = 0;
    let mut op_count: i32 = 0;
    let old: *mut OldSupport = (resize(
        null_mut::<c_void>(),
        (((count(walls) as usize) + 1usize) * size_of::<OldSupport>()),
    ) as *mut OldSupport);
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (is(w, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                    && (flag(w, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
                {
                    (*old.offset({
                        let place = &raw mut old_count;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = OldSupport {
                        wall: w,
                        a: pt(w, c"a".as_ptr().cast_mut()),
                        b: pt(w, c"b".as_ptr().cast_mut()),
                        axis: unit(vec(w)),
                        used: false,
                    };
                }
            }
            i += 1;
        }
    }
    let matches: *mut i32 = (resize(
        null_mut::<c_void>(),
        (((n as usize) + 1usize) * size_of::<i32>()),
    ) as *mut i32);
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut i: i32 = 0;
                'cycle3: while i < n {
                    {
                        if pass != 0 && (*matches.offset(i as isize)) >= 0 {
                            {
                                i += 1;
                                continue 'cycle3;
                            }
                        }
                        let j: i32 = {
                            let value =
                                support_match(old, old_count, lines.offset(i as isize), pass == 0);
                            (*matches.offset(i as isize)) = value;
                            value
                        };
                        if j >= 0 {
                            (*old.offset(j as isize)).used = true;
                        }
                    }
                    i += 1;
                }
            }
            pass += 1;
        }
    }
    let pending: *mut SupportedOpening = (resize(
        null_mut::<c_void>(),
        (((count(ops) as usize) + 1usize) * size_of::<SupportedOpening>()),
    ) as *mut SupportedOpening);
    if old_count != 0 {
        {
            let mut k: i32 = 0;
            while k < count(ops) {
                {
                    let o: *mut Json = at(ops, k);
                    let w: *mut Json = host(p, o);
                    if (is(w, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                        && (flag(w, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
                    {
                        (*pending.offset({
                            let place = &raw mut op_count;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = SupportedOpening {
                            opening: o,
                            center: along(w, num(o, c"offset".as_ptr().cast_mut())),
                            axis: unit(vec(w)),
                        };
                    }
                }
                k += 1;
            }
        }
    }
    let width: f64 = number(f, c"wallThickness".as_ptr().cast_mut(), 8.0f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let s: *mut Support = lines.offset(i as isize);
                let j: i32 = *matches.offset(i as isize);
                let mut w: *mut Json = null_mut::<Json>();
                if j >= 0 {
                    w = (*old.offset(j as isize)).wall;
                } else {
                    w = create(p, c"walls".as_ptr().cast_mut(), id(level));
                    setbool(w, c"foundationAuto".as_ptr().cast_mut(), true);
                    inherit_footing(
                        w,
                        old,
                        old_count,
                        (*s).dir,
                        mul(add((*s).a, (*s).b), 0.5f64),
                    );
                }
                let rev: bool = (j >= 0 && dot((*old.offset(j as isize)).axis, (*s).dir) < 0.0f64);
                let a: V = if (rev as i32) != 0 { (*s).b } else { (*s).a };
                let b: V = if (rev as i32) != 0 { (*s).a } else { (*s).b };
                if j >= 0 && dist((*old.offset(j as isize)).a, a) > 1e-05f64 {
                    slide_wall_references(p, w, a, b);
                }
                if !is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"foundation".as_ptr().cast_mut(),
                ) {
                    setstr(
                        w,
                        c"kind".as_ptr().cast_mut(),
                        c"foundation".as_ptr().cast_mut(),
                    );
                }
                if (j < 0 || dist((*old.offset(j as isize)).a, a) > 1e-05f64) {
                    setpt(w, c"a".as_ptr().cast_mut(), a);
                }
                if (j < 0 || dist((*old.offset(j as isize)).b, b) > 1e-05f64) {
                    setpt(w, c"b".as_ptr().cast_mut(), b);
                }
                if num(w, c"height".as_ptr().cast_mut())
                    != num(level, c"height".as_ptr().cast_mut())
                {
                    setnum(
                        w,
                        c"height".as_ptr().cast_mut(),
                        num(level, c"height".as_ptr().cast_mut()),
                    );
                }
                if num(w, c"thickness".as_ptr().cast_mut()) != width {
                    setnum(w, c"thickness".as_ptr().cast_mut(), width);
                }
                if ((*s).exterior as i32) != 0 && (rev as i32) != 0 {
                    setbool(w, c"reverseLayers".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < old_count {
            if !(*old.offset(j as isize)).used {
                unset(
                    (*old.offset(j as isize)).wall,
                    c"levelId".as_ptr().cast_mut(),
                );
            }
            j += 1;
        }
    }
    restore_openings(p, level, pending, op_count);
    {
        let mut j: i32 = 0;
        while j < old_count {
            if !(*old.offset(j as isize)).used {
                erase(p, (*old.offset(j as isize)).wall);
            }
            j += 1;
        }
    }
    free(pending as *mut c_void);
    free(matches as *mut c_void);
    free(old as *mut c_void);
    return true;
}

unsafe fn foundation_defaults(f: *mut Json) {
    if (*id(f)) == 0 {
        setstr(
            f,
            c"id".as_ptr().cast_mut(),
            c"foundation".as_ptr().cast_mut(),
        );
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct FoundationsRecord687 {
        pub name: *mut i8,
        pub def: f64,
        pub lo: f64,
        pub hi: f64,
    }
    static mut values: [FoundationsRecord687; 14] = unsafe {
        [
            FoundationsRecord687 {
                name: c"stemHeight".as_ptr().cast_mut(),
                def: 30.0f64,
                lo: 6.0f64,
                hi: 12000.0f64,
            },
            FoundationsRecord687 {
                name: c"basementHeight".as_ptr().cast_mut(),
                def: 97.125f64,
                lo: 24.0f64,
                hi: 12000.0f64,
            },
            FoundationsRecord687 {
                name: c"pierHeight".as_ptr().cast_mut(),
                def: 36.0f64,
                lo: 12.0f64,
                hi: 12000.0f64,
            },
            FoundationsRecord687 {
                name: c"wallThickness".as_ptr().cast_mut(),
                def: 8.0f64,
                lo: 2.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"footingWidth".as_ptr().cast_mut(),
                def: 16.0f64,
                lo: 2.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"footingDepth".as_ptr().cast_mut(),
                def: 8.0f64,
                lo: 1.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"slabThickness".as_ptr().cast_mut(),
                def: 4.0f64,
                lo: 1.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"slabEdgeDepth".as_ptr().cast_mut(),
                def: 20.0f64,
                lo: 2.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"chamferWidth".as_ptr().cast_mut(),
                def: 8.0f64,
                lo: 0.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"chamferHeight".as_ptr().cast_mut(),
                def: 8.0f64,
                lo: 0.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"garageDrop".as_ptr().cast_mut(),
                def: 4.0f64,
                lo: 0.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"pierSpacing".as_ptr().cast_mut(),
                def: 96.0f64,
                lo: 24.0f64,
                hi: 12000.0f64,
            },
            FoundationsRecord687 {
                name: c"pierDiameter".as_ptr().cast_mut(),
                def: 12.0f64,
                lo: 4.0f64,
                hi: 1200.0f64,
            },
            FoundationsRecord687 {
                name: c"grade".as_ptr().cast_mut(),
                def: -19.5f64,
                lo: -120000i32 as f64,
                hi: 120000.0f64,
            },
        ]
    };
    let mut flags: [*mut i8; 6] = [
        c"auto".as_ptr().cast_mut(),
        c"built".as_ptr().cast_mut(),
        c"sillPlate".as_ptr().cast_mut(),
        c"vents".as_ptr().cast_mut(),
        c"gradeAuto".as_ptr().cast_mut(),
        c"slabChamfer".as_ptr().cast_mut(),
    ];
    if !is(
        f,
        c"type".as_ptr().cast_mut(),
        c"basement".as_ptr().cast_mut(),
    ) && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && !is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut())
        && !is(
            f,
            c"type".as_ptr().cast_mut(),
            c"crawlspace".as_ptr().cast_mut(),
        )
    {
        setstr(
            f,
            c"type".as_ptr().cast_mut(),
            c"crawlspace".as_ptr().cast_mut(),
        );
    }
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[FoundationsRecord687; 14]>() / size_of::<FoundationsRecord687>())
                as i32))
        {
            {
                let x: f64 = number(
                    f,
                    (*(&raw mut values as *mut FoundationsRecord687).offset(i as isize)).name,
                    (*(&raw mut values as *mut FoundationsRecord687).offset(i as isize)).def,
                );
                setnum(
                    f,
                    (*(&raw mut values as *mut FoundationsRecord687).offset(i as isize)).name,
                    clamp(
                        x,
                        (*(&raw mut values as *mut FoundationsRecord687).offset(i as isize)).lo,
                        (*(&raw mut values as *mut FoundationsRecord687).offset(i as isize)).hi,
                    ),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            setbool(
                f,
                *(&raw mut flags as *mut *mut i8).offset(i as isize),
                option(
                    f,
                    *(&raw mut flags as *mut *mut i8).offset(i as isize),
                    true,
                ),
            );
            i += 1;
        }
    }
    if (*text(f, c"levelId".as_ptr().cast_mut())) == 0 {
        unset(f, c"levelId".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_foundation(p: *mut Json, old: bool) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    let mut f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if f.is_null() || (*f).kind != OBJECT {
        f = put(p, c"foundation".as_ptr().cast_mut(), node(OBJECT));
        let automatic: bool = !old && l == at(levels, 0);
        setbool(f, c"built".as_ptr().cast_mut(), automatic);
        setbool(f, c"auto".as_ptr().cast_mut(), automatic);
    }
    foundation_defaults(f);
    let mut keys: [*mut i8; 2] = [c"slabs".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()];
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                let items: *mut Json = get(p, *(&raw mut keys as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = 0;
                    while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            if (*id(o)) == 0 {
                                assign_entity_id(
                                    o,
                                    *(&raw mut keys as *mut *mut i8).offset(k as isize),
                                );
                            }
                            if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                                setstr(o, c"levelId".as_ptr().cast_mut(), id(l));
                            }
                            if k != 0
                                && !is(
                                    o,
                                    c"shape".as_ptr().cast_mut(),
                                    c"square".as_ptr().cast_mut(),
                                )
                                && !is(
                                    o,
                                    c"shape".as_ptr().cast_mut(),
                                    c"round".as_ptr().cast_mut(),
                                )
                            {
                                setstr(
                                    o,
                                    c"shape".as_ptr().cast_mut(),
                                    c"round".as_ptr().cast_mut(),
                                );
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn normalize_slabs(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let piers: *mut Json = get(p, c"piers".as_ptr().cast_mut());
    {
        let mut j: i32 = count(piers) - 1;
        while j >= 0 {
            {
                let o: *mut Json = at(piers, j);
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                    erase(p, o);
                }
            }
            j -= 1;
        }
    }
    {
        let mut j: i32 = count(slabs) - 1;
        'cycle2: while j >= 0 {
            {
                let o: *mut Json = at(slabs, j);
                let a: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                    || a.is_null()
                    || (*a).kind != ARRAY
                    || count(a) > 2048
                {
                    erase(p, o);
                    {
                        j -= 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut i: i32 = count(a) - 1;
                    while i > 0 {
                        if dist(xy(at(a, i)), xy(at(a, i - 1))) <= 0.25f64 {
                            remove_at(a, i);
                        }
                        i -= 1;
                    }
                }
                while count(a) > 1 && dist(xy(at(a, 0)), xy(at(a, count(a) - 1))) <= 0.25f64 {
                    remove_at(a, count(a) - 1);
                }
                if !normalize_outline(a) {
                    erase(p, o);
                }
            }
            j -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sync_foundation(p: *mut Json, mut force: bool) -> bool {
    normalize_slabs(p);
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    if f.is_null() || l.is_null() {
        return true;
    }
    if !force && !flag(f, c"auto".as_ptr().cast_mut()) {
        if (flag(f, c"built".as_ptr().cast_mut()) as i32) != 0
            && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
            && (*text(f, c"levelId".as_ptr().cast_mut()) as i32) != 0
            && find_id(levels, text(f, c"levelId".as_ptr().cast_mut())).is_null()
        {
            setbool(f, c"built".as_ptr().cast_mut(), false);
            unset(f, c"levelId".as_ptr().cast_mut());
            if option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
                unset(settings(p), c"grade".as_ptr().cast_mut());
            }
        }
        return true;
    }
    if !force
        && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && find_id(levels, text(f, c"levelId".as_ptr().cast_mut())).is_null()
        && ((*text(f, c"levelId".as_ptr().cast_mut()) as i32) != 0 || l != at(levels, 0))
    {
        unset(f, c"levelId".as_ptr().cast_mut());
        setbool(f, c"built".as_ptr().cast_mut(), false);
    }
    if !flag(f, c"built".as_ptr().cast_mut()) {
        if !option(f, c"gradeAuto".as_ptr().cast_mut(), true) {
            setnum(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
        } else {
            unset(settings(p), c"grade".as_ptr().cast_mut());
        }
        return true;
    }
    let mut faces: Faces = detect(p, id(l));
    if faces.limited {
        free_faces(&raw mut faces);
        return false;
    }
    let mut occupied: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < faces.n {
            if building_room(p, faces.room.offset(i as isize)) {
                occupied = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    let mut level: *mut Json = find_id(levels, text(f, c"levelId".as_ptr().cast_mut()));
    if !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut())
        && (!level.is_null() || (occupied as i32) != 0)
    {
        if level.is_null() {
            if count(levels) >= 256 {
                free_faces(&raw mut faces);
                return false;
            }
            level = create(p, c"levels".as_ptr().cast_mut(), null_mut::<i8>());
            memmove(
                (*levels).child.offset(1isize) as *mut c_void,
                (*levels).child as *mut c_void,
                (((count(levels) - 1) as usize) * size_of::<*mut Json>()),
            );
            (*(*levels).child.offset(0isize)) = level;
            setstr(
                level,
                c"name".as_ptr().cast_mut(),
                c"Foundation".as_ptr().cast_mut(),
            );
            setstr(
                level,
                c"kind".as_ptr().cast_mut(),
                c"basement".as_ptr().cast_mut(),
            );
            setstr(f, c"levelId".as_ptr().cast_mut(), id(level));
            force = true;
        }
        if !force && num(level, c"height".as_ptr().cast_mut()) > 0.0f64 {
            setnum(f, height_key(f), num(level, c"height".as_ptr().cast_mut()));
        }
        setnum(level, c"height".as_ptr().cast_mut(), foundation_height(f));
        setnum(
            level,
            c"floorThickness".as_ptr().cast_mut(),
            number(f, c"slabThickness".as_ptr().cast_mut(), 4.0f64),
        );
        restack(p);
        let capacity: usize = (if faces.edges > BASE_SEGMENTS {
            faces.edges
        } else {
            BASE_SEGMENTS
        }) as usize;
        let lines: *mut Support =
            (resize(null_mut::<c_void>(), size_of::<Support>() * capacity) as *mut Support);
        let n: i32 =
            if (is(f, c"type".as_ptr().cast_mut(), c"piers".as_ptr().cast_mut()) as i32) != 0 {
                0
            } else {
                support_lines(
                    p,
                    &raw mut faces,
                    number(f, c"wallThickness".as_ptr().cast_mut(), 8.0f64),
                    lines,
                    false,
                )
            };
        let ok: bool = (n <= BASE_SEGMENTS && (match_supports(p, level, lines, n) as i32) != 0);
        free(lines as *mut c_void);
        if !ok || !foundation_tags(p, level, &raw mut faces) {
            free_faces(&raw mut faces);
            return false;
        }
    }
    if (occupied as i32) != 0
        || !level.is_null()
        || !option(f, c"gradeAuto".as_ptr().cast_mut(), true)
    {
        setnum(
            settings(p),
            c"grade".as_ptr().cast_mut(),
            rounded(grade_height(p)),
        );
    } else {
        unset(settings(p), c"grade".as_ptr().cast_mut());
    }
    free_faces(&raw mut faces);
    return true;
}

unsafe fn unclaimed_basement(p: *mut Json) -> *mut Json {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let first: *mut Json = site_floor(p);
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if i != 0
                && at(levels, i) == first
                && (is(
                    at(levels, i - 1),
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                return at(levels, i - 1);
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn apply_foundation(p: *mut Json, options: *mut Json) -> bool {
    let next: *mut Json = copy(options);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let prior: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if next.is_null() || (*next).kind != OBJECT {
        drop(next);
        return false;
    }
    foundation_defaults(next);
    let mut level: *mut Json = find_id(levels, text(prior, c"levelId".as_ptr().cast_mut()));
    if !flag(next, c"built".as_ptr().cast_mut())
        || (is(
            next,
            c"type".as_ptr().cast_mut(),
            c"slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if !level.is_null()
            && (is(
                level,
                c"kind".as_ptr().cast_mut(),
                c"basement".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(levels) {
                    if at(levels, i) == level {
                        if !delete_level(p, i) {
                            drop(next);
                            return false;
                        }
                        break 'cycle1;
                    }
                    i += 1;
                }
            }
        }
        unset(next, c"levelId".as_ptr().cast_mut());
    } else {
        if level.is_null() {
            level = unclaimed_basement(p);
        }
        if !level.is_null() {
            setstr(next, c"levelId".as_ptr().cast_mut(), id(level));
        } else {
            unset(next, c"levelId".as_ptr().cast_mut());
        }
    }
    put(p, c"foundation".as_ptr().cast_mut(), next);
    return sync_foundation(p, true);
}

#[no_mangle]
pub unsafe extern "C" fn sill_depth(p: *mut Json, w: *mut Json) -> f64 {
    if !is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"foundation".as_ptr().cast_mut(),
    ) || !option(
        w,
        c"sillPlate".as_ptr().cast_mut(),
        option(
            get(p, c"foundation".as_ptr().cast_mut()),
            c"sillPlate".as_ptr().cast_mut(),
            true,
        ),
    ) {
        return 0.0f64;
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = find_id(levels, text(w, c"levelId".as_ptr().cast_mut()));
    if l.is_null()
        || l == at(levels, count(levels) - 1)
        || num(w, c"height".as_ptr().cast_mut()) < num(l, c"height".as_ptr().cast_mut()) - 0.01f64
    {
        return 0.0f64;
    }
    return clamp(
        clamp(
            number(w, c"sillHeight".as_ptr().cast_mut(), 1.5f64),
            0.0f64,
            12.0f64,
        ) * clamp(
            round(number(w, c"sillCount".as_ptr().cast_mut(), 1.0f64)),
            1.0f64,
            4.0f64,
        ),
        0.0f64,
        fmax(num(w, c"height".as_ptr().cast_mut()) - 1.0f64, 0.0f64),
    );
}

#[no_mangle]
pub unsafe extern "C" fn footing_offset(p: *mut Json, w: *mut Json) -> f64 {
    let mut offset: f64 = num(w, c"footingOffset".as_ptr().cast_mut());
    if is(
        w,
        c"footingAlign".as_ptr().cast_mut(),
        c"outside".as_ptr().cast_mut(),
    ) {
        offset = (number(
            w,
            c"footingWidth".as_ptr().cast_mut(),
            number(
                get(p, c"foundation".as_ptr().cast_mut()),
                c"footingWidth".as_ptr().cast_mut(),
                16.0f64,
            ),
        ) - num(w, c"thickness".as_ptr().cast_mut()))
            * 0.5f64;
    } else if is(
        w,
        c"footingAlign".as_ptr().cast_mut(),
        c"main".as_ptr().cast_mut(),
    ) {
        let type_: *mut Json = find_id(
            get(p, c"wallTypes".as_ptr().cast_mut()),
            text(w, c"typeId".as_ptr().cast_mut()),
        );
        let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
        let main: i32 = clamp(
            number(type_, c"main".as_ptr().cast_mut(), -1i32 as f64),
            -1i32 as f64,
            count(layers) as f64,
        ) as i32;
        offset = 0.0f64;
        if main >= 0 && main < count(layers) {
            {
                let mut i: i32 = 0;
                while i < count(layers) {
                    {
                        let t: f64 =
                            fmax(0.0f64, num(at(layers, i), c"thickness".as_ptr().cast_mut()));
                        if i != main {
                            offset += (((if i < main { 1 } else { (-1i32) }) as f64) * t * 0.5f64);
                        }
                    }
                    i += 1;
                }
            }
        }
    }
    return offset;
}

#[no_mangle]
pub unsafe extern "C" fn has_footing(p: *mut Json, w: *mut Json) -> bool {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    return (is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"foundation".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (option(w, c"footing".as_ptr().cast_mut(), true) as i32) != 0
        && number(
            w,
            c"footingWidth".as_ptr().cast_mut(),
            number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
        ) > 0.0f64
        && number(
            w,
            c"footingDepth".as_ptr().cast_mut(),
            number(f, c"footingDepth".as_ptr().cast_mut(), 8.0f64),
        ) > 0.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn outside_span(e: Stretch) -> i32 {
    return (if (((e.left < 0) as i32) == ((e.right < 0) as i32)) {
        0
    } else {
        (if e.left < 0 { 1 } else { (-1i32) })
    });
}

#[no_mangle]
pub unsafe extern "C" fn footing_corners(p: *mut Json, w: *mut Json, faces: *mut Faces, q: *mut V) {
    section_corners(p, w, WALL_FOOTING, 0.0f64, length(vec(w)), q);
    let amount: f64 = footing_offset(p, w);
    if fabs(amount) < 1e-05f64 {
        return;
    }
    let mut side: i32 = 1;
    let mut best: f64 = 0.0f64;
    {
        let mut j: i32 = 0;
        while !faces.is_null() && j < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(j as isize);
                if e.wall == w && outside_span(e) != 0 && dist(e.a, e.b) > best {
                    best = dist(e.a, e.b);
                    side = outside_span(e);
                }
            }
            j += 1;
        }
    }
    let shift: V = mul(perp(unit(vec(w))), (-amount) * (side as f64));
    {
        let mut i: i32 = 0;
        while i < 4 {
            (*q.offset(i as isize)) = add(*q.offset(i as isize), shift);
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn foundation_vents(
    p: *mut Json,
    w: *mut Json,
    faces: *mut Faces,
    build: *mut c_void,
    ctx: *mut c_void,
) -> i32 {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    if faces.is_null()
        || !flag(w, c"foundationAuto".as_ptr().cast_mut())
        || !flag(f, c"built".as_ptr().cast_mut())
        || !is(
            f,
            c"type".as_ptr().cast_mut(),
            c"crawlspace".as_ptr().cast_mut(),
        )
        || !option(f, c"vents".as_ptr().cast_mut(), true)
    {
        return 0;
    }
    let level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(w, c"levelId".as_ptr().cast_mut()),
    );
    let concrete: f64 = (num(level, c"elevation".as_ptr().cast_mut())
        + num(w, c"height".as_ptr().cast_mut()))
        - sill_depth(p, w);
    let exposure: f64 =
        concrete - number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    if exposure < 3.5f64 {
        return 0;
    }
    let axis: V = unit(vec(w));
    let mut total: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*faces).edges {
            {
                let e: Stretch = *(*faces).edge.offset(j as isize);
                if e.wall != w || outside_span(e) == 0 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let len: f64 = dist(e.a, e.b);
                if len < 60.0f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let n: i32 = clamp(floor(len / 120.0f64), 1.0f64, 512.0f64) as i32;
                let normal: V = mul(perp(axis), outside_span(e) as f64);
                let s0: f64 = dot(sub(e.a, pt(w, c"a".as_ptr().cast_mut())), axis);
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < n {
                        {
                            let pos: f64 = s0 + (len * ((k as f64) + 0.5f64)) / (n as f64);
                            let mut clear: bool = true;
                            {
                                let mut i: i32 = 0;
                                'cycle3: while i < count(ops) {
                                    {
                                        let op: *mut Json = at(ops, i);
                                        if ((is(op, c"wallId".as_ptr().cast_mut(), id(w)) as i32)
                                            != 0
                                            && fabs(num(op, c"offset".as_ptr().cast_mut()) - pos)
                                                < num(op, c"width".as_ptr().cast_mut()) * 0.5f64
                                                    + 20.0f64)
                                        {
                                            clear = false;
                                            break 'cycle3;
                                        }
                                    }
                                    i += 1;
                                }
                            }
                            if !clear {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            total += 1;
                            let c: V = add(
                                along(w, pos),
                                mul(normal, num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64),
                            );
                            if !build.is_null() {
                                transmute::<
                                    *mut c_void,
                                    unsafe extern "C" fn(*mut c_void, V, V, V, f64, f64),
                                >(build)(
                                    ctx,
                                    c,
                                    axis,
                                    normal,
                                    concrete - 0.75f64,
                                    fmin(6.0f64, exposure - 1.5f64),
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
    return total;
}

#[no_mangle]
pub unsafe extern "C" fn pier_pad(f: *mut Json) -> f64 {
    return fmax(
        24.0f64,
        round(number(f, c"pierDiameter".as_ptr().cast_mut(), 12.0f64) * 2.0f64),
    );
}

#[no_mangle]
pub unsafe extern "C" fn pier_outline(pier: *mut Json, q: *mut V) -> i32 {
    let square: bool = is(
        pier,
        c"shape".as_ptr().cast_mut(),
        c"square".as_ptr().cast_mut(),
    );
    let width: f64 = clamp(
        number(
            pier,
            c"width".as_ptr().cast_mut(),
            (if (square as i32) != 0 { 24 } else { 12 }) as f64,
        ),
        0.1f64,
        12000.0f64,
    );
    if square {
        footprint(
            xy(pier),
            num(pier, c"rotation".as_ptr().cast_mut()),
            width,
            width,
            q,
        );
        return 4;
    }
    {
        let mut i: i32 = 0;
        while i < 32 {
            (*q.offset(i as isize)) = add(
                xy(pier),
                rotate(
                    v(width / 2.0f64, 0.0f64),
                    (2.0f64 * 3.141592653589793f64 * (i as f64)) / 32.0f64,
                ),
            );
            i += 1;
        }
    }
    return 32;
}

unsafe fn slab_anchor(pts: *mut Json) -> V {
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        ((count(pts) as usize) * size_of::<V>()),
    ) as *mut V);
    {
        let mut j: i32 = 0;
        while j < count(pts) {
            (*q.offset(j as isize)) = xy(at(pts, j));
            j += 1;
        }
    }
    let center: V = polygon_label(q, count(pts), ring_area(q, count(pts)));
    free(q as *mut c_void);
    return center;
}

unsafe fn slab_target(pts: *mut Json, exclude: *mut Json) -> bool {
    let p: *mut Json = plan();
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if count(pts) < 3 || count(pts) > 2048 {
        return false;
    }
    let center: V = slab_anchor(pts);
    {
        let mut i: i32 = 0;
        while i < count(slabs) {
            {
                let o: *mut Json = at(slabs, i);
                if o != exclude
                    && (is(o, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0
                    && !flag(o, c"hole".as_ptr().cast_mut())
                    && (in_outline(get(o, c"pts".as_ptr().cast_mut()), center) as i32) != 0
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    if (flag(f, c"built".as_ptr().cast_mut()) as i32) != 0
        && (is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) as i32) != 0
        && floor_data() == site_floor(p)
    {
        let rings: *mut Json = site_footprints(p);
        let mut hit: bool = false;
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(rings) {
                if in_outline(at(rings, i), center) {
                    hit = true;
                    break 'cycle2;
                }
                i += 1;
            }
        }
        drop(rings);
        return hit;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn slab_cuts(p: *mut Json, slab: *mut Json) -> *mut Json {
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    let rings: *mut Json = node(ARRAY);
    let poly: *mut Json = get(slab, c"pts".as_ptr().cast_mut());
    if ((flag(slab, c"hole".as_ptr().cast_mut()) as i32) != 0
        || count(poly) < 3
        || count(poly) > 2048)
    {
        return rings;
    }
    let mut vertices: i32 = count(poly);
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        ((count(poly) as usize) * size_of::<V>()),
    ) as *mut V);
    {
        let mut i: i32 = 0;
        while i < count(poly) {
            (*q.offset(i as isize)) = xy(at(poly, i));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(slabs) {
            {
                let h: *mut Json = at(slabs, i);
                let pts: *mut Json = get(h, c"pts".as_ptr().cast_mut());
                if !flag(h, c"hole".as_ptr().cast_mut())
                    || !is(
                        h,
                        c"levelId".as_ptr().cast_mut(),
                        text(slab, c"levelId".as_ptr().cast_mut()),
                    )
                    || count(pts) < 3
                    || count(pts) + vertices > 2048
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if inside(slab_anchor(pts), q, count(poly)) {
                    push(rings, copy(pts));
                    vertices += count(pts);
                }
            }
            i += 1;
        }
    }
    free(q as *mut c_void);
    return rings;
}

#[no_mangle]
pub unsafe extern "C" fn monolithic_slab(p: *mut Json, ring: *mut Json) -> *mut Json {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let s: *mut Json = node(OBJECT);
    let foot: *mut Json = put(s, c"footing".as_ptr().cast_mut(), node(OBJECT));
    setstr(s, c"levelId".as_ptr().cast_mut(), id(site_floor(p)));
    put(s, c"pts".as_ptr().cast_mut(), copy(ring));
    setnum(
        s,
        c"thickness".as_ptr().cast_mut(),
        number(f, c"slabThickness".as_ptr().cast_mut(), 4.0f64),
    );
    setnum(
        foot,
        c"width".as_ptr().cast_mut(),
        number(f, c"footingWidth".as_ptr().cast_mut(), 16.0f64),
    );
    setnum(
        foot,
        c"depth".as_ptr().cast_mut(),
        number(f, c"slabEdgeDepth".as_ptr().cast_mut(), 20.0f64),
    );
    if option(f, c"slabChamfer".as_ptr().cast_mut(), true) {
        setnum(
            foot,
            c"chamferWidth".as_ptr().cast_mut(),
            number(f, c"chamferWidth".as_ptr().cast_mut(), 8.0f64),
        );
        setnum(
            foot,
            c"chamferHeight".as_ptr().cast_mut(),
            number(f, c"chamferHeight".as_ptr().cast_mut(), 8.0f64),
        );
    }
    return s;
}

#[no_mangle]
pub unsafe extern "C" fn slab_volume(p: *mut Json, slab: *mut Json) -> f64 {
    let pts: *mut Json = get(slab, c"pts".as_ptr().cast_mut());
    let f: *mut Json = get(slab, c"footing".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if ((flag(slab, c"hole".as_ptr().cast_mut()) as i32) != 0 || n < 3 || n > 2048) {
        return 0.0f64;
    }
    let t: f64 = number(slab, c"thickness".as_ptr().cast_mut(), 4.0f64);
    let depth: f64 = num(f, c"depth".as_ptr().cast_mut()) - t;
    let holes: *mut Json = slab_cuts(p, slab);
    let mut volume: f64 = t * sheet_area(pts, holes);
    drop(holes);
    if depth <= 0.0f64 || num(f, c"width".as_ptr().cast_mut()) <= 0.0f64 {
        return volume;
    }
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 3usize * size_of::<V>()),
    ) as *mut V);
    let outer: *mut V = q.offset(n as isize);
    let inner: *mut V = outer.offset(n as isize);
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            (*q.offset(i as isize)) = xy(at(pts, i));
            i += 1;
        }
    }
    if !offset_ring(q, n, -num(f, c"offset".as_ptr().cast_mut()), outer) {
        memcpy(
            outer as *mut c_void,
            q as *mut c_void,
            (size_of::<V>() * (n as usize)),
        );
    }
    let hollow: bool = offset_ring(
        q,
        n,
        num(f, c"width".as_ptr().cast_mut()) - num(f, c"offset".as_ptr().cast_mut()),
        inner,
    );
    let inside_area: f64 = if (hollow as i32) != 0 {
        fabs(ring_area(inner, n))
    } else {
        0.0f64
    };
    volume += fmax(0.0f64, fabs(ring_area(outer, n)) - inside_area) * depth;
    if hollow {
        {
            let mut i: i32 = 0;
            while i < n {
                volume += dist(
                    *inner.offset(i as isize),
                    *inner.offset(((i + 1) % n) as isize),
                ) * fmax(0.0f64, num(f, c"chamferWidth".as_ptr().cast_mut()))
                    * clamp(num(f, c"chamferHeight".as_ptr().cast_mut()), 0.0f64, depth)
                    * 0.5f64;
                i += 1;
            }
        }
    }
    free(q as *mut c_void);
    return volume;
}

unsafe extern "C" fn place_slab(points: *mut Json) {
    if app.variant == SLAB_CUT && !slab_target(points, null_mut::<Json>()) {
        notice(wide_ptr!("Draw the hole inside a slab on this floor."));
        return;
    }
    let o: *mut Json = create(plan(), c"slabs".as_ptr().cast_mut(), level_id());
    put(o, c"pts".as_ptr().cast_mut(), copy(points));
    if app.variant == SLAB_CUT {
        setbool(o, c"hole".as_ptr().cast_mut(), true);
    } else {
        setnum(o, c"top".as_ptr().cast_mut(), 0.0f64);
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            number(
                get(plan(), c"foundation".as_ptr().cast_mut()),
                c"slabThickness".as_ptr().cast_mut(),
                4.0f64,
            ),
        );
        if app.variant == SLAB_EDGE {
            let edge: *mut Json = put(o, c"footing".as_ptr().cast_mut(), node(OBJECT));
            setnum(edge, c"width".as_ptr().cast_mut(), 12.0f64);
            setnum(edge, c"depth".as_ptr().cast_mut(), 16.0f64);
        }
    }
    select_one(o);
    changed(true);
}

#[no_mangle]
pub unsafe extern "C" fn foundation_click(pos: V) -> bool {
    if app.variant != ROUND_PIER && app.variant != SQUARE_PAD {
        return false;
    }
    let round0: bool = app.variant == ROUND_PIER;
    let o: *mut Json = create(plan(), c"piers".as_ptr().cast_mut(), level_id());
    setxy(
        o,
        snap_position(pos, false, keydown(17), keydown(83), false),
    );
    setstr(
        o,
        c"shape".as_ptr().cast_mut(),
        if (round0 as i32) != 0 {
            c"round".as_ptr().cast_mut()
        } else {
            c"square".as_ptr().cast_mut()
        },
    );
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        (if (round0 as i32) != 0 { 12 } else { 24 }) as f64,
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        (if (round0 as i32) != 0 { 24 } else { 8 }) as f64,
    );
    setnum(o, c"top".as_ptr().cast_mut(), 0.0f64);
    select_one(o);
    changed(true);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn foundation_level(p: *mut Json) -> *mut Json {
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let l: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(f, c"levelId".as_ptr().cast_mut()),
    );
    return if !l.is_null() && !is(f, c"type".as_ptr().cast_mut(), c"slab".as_ptr().cast_mut()) {
        l
    } else {
        site_floor(p)
    };
}

#[no_mangle]
pub unsafe extern "C" fn foundation_switch_allowed(p: *mut Json, next: *mut Json) -> bool {
    let prior: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let has_level: bool = (find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(prior, c"levelId".as_ptr().cast_mut()),
    ) != (null_mut::<c_void>() as *mut Json));
    if !is(
        next,
        c"type".as_ptr().cast_mut(),
        c"slab".as_ptr().cast_mut(),
    ) {
        if !has_level
            && (*text(next, c"type".as_ptr().cast_mut()) as i32) != 0
            && (option(
                next,
                c"built".as_ptr().cast_mut(),
                flag(prior, c"built".as_ptr().cast_mut()),
            ) as i32)
                != 0
            && !unclaimed_basement(p).is_null()
        {
            return  native_prompt( app .main, wide_ptr!("Build on the existing floor below the first floor? Its height will change. Items on it will stay."), wide_ptr!("Build Foundation"),  ((4 | 48) | 256) as u32 ) == 6 ;
        }
        return true;
    }
    if !has_level {
        return true;
    }
    return native_prompt(
        app.main,
        wide_ptr!("Switching to a slab removes the foundation floor and its contents. Continue?"),
        wide_ptr!("Build Foundation"),
        ((4 | 48) | 256) as u32,
    ) == 6;
}

#[no_mangle]
pub unsafe extern "C" fn foundation_specification(o: *mut Json) -> bool {
    if !o.is_null()
        && o == get(plan(), c"foundation".as_ptr().cast_mut())
        && (flag(o, c"built".as_ptr().cast_mut()) as i32) != 0
    {
        foundation_options(true);
        return true;
    }
    let slab: bool = find_id(get(plan(), c"slabs".as_ptr().cast_mut()), id(o)) == o;
    if o.is_null() || (!slab && find_id(get(plan(), c"piers".as_ptr().cast_mut()), id(o)) != o) {
        return false;
    }
    let temp: *mut Json = copy(o);
    let materials: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let m: *mut Json = get(plan(), c"materials".as_ptr().cast_mut());
    let mut slot: [i8; 512] = [0; 512];
    snprintf(
        &raw mut slot as *mut i8,
        size_of::<[i8; 512]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(o),
        if (slab as i32) != 0 {
            c"surface".as_ptr().cast_mut()
        } else {
            c"body".as_ptr().cast_mut()
        },
    );
    setstr(
        temp,
        c"material".as_ptr().cast_mut(),
        if !get(m, &raw mut slot as *mut i8).is_null() {
            text(m, &raw mut slot as *mut i8)
        } else {
            c"concrete".as_ptr().cast_mut()
        },
    );
    setbool(
        temp,
        c"edge".as_ptr().cast_mut(),
        (get(o, c"footing".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
    );
    let mut f: [Setting; 10] = [
        Setting {
            page: wide_ptr!("Slab"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 4.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Slab"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Slab"),
            path: c"hole".as_ptr().cast_mut(),
            label: wide_ptr!("Cut a hole in slabs"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Slab"),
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
            page: wide_ptr!("Footing"),
            path: c"edge".as_ptr().cast_mut(),
            label: wide_ptr!("Thickened edge"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth below top"),
            type_: POSITIVE,
            initial: 16.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.width".as_ptr().cast_mut(),
            label: wide_ptr!("Footing width"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.offset".as_ptr().cast_mut(),
            label: wide_ptr!("Extension past edge"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1200i32 as f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.chamferWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer width"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Footing"),
            path: c"footing.chamferHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
    ];
    let mut g: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Pier"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"round=Round pier|square=Square pad".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Diameter or width"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top above floor"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"rotation".as_ptr().cast_mut(),
            label: wide_ptr!("Rotation (degrees)"),
            type_: DEGREES,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Pier"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: materials,
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (slab as i32) != 0 {
            wide_ptr!("Slab Specification")
        } else {
            wide_ptr!("Pier Specification")
        },
        target: temp,
        fields: if (slab as i32) != 0 {
            (&raw mut f as *mut Setting)
        } else {
            (&raw mut g as *mut Setting)
        },
        count: (if (slab as i32) != 0 {
            ((size_of::<[Setting; 10]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32)
        }),
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        if (slab as i32) != 0
            && (flag(temp, c"hole".as_ptr().cast_mut()) as i32) != 0
            && !flag(o, c"hole".as_ptr().cast_mut())
            && !slab_target(get(o, c"pts".as_ptr().cast_mut()), o)
        {
            drop(temp);
            release_finish_choices(materials);
            notice(wide_ptr!("A slab hole needs another slab on this floor."));
            return true;
        }
        if (*text(temp, c"material".as_ptr().cast_mut())) != 0 {
            setstr(
                m,
                &raw mut slot as *mut i8,
                text(temp, c"material".as_ptr().cast_mut()),
            );
        }
        if slab {
            if (flag(temp, c"edge".as_ptr().cast_mut()) as i32) != 0
                && !flag(temp, c"hole".as_ptr().cast_mut())
            {
                let foot: *mut Json = ensure(temp, c"footing".as_ptr().cast_mut(), OBJECT);
                if get(foot, c"depth".as_ptr().cast_mut()).is_null() {
                    setnum(foot, c"depth".as_ptr().cast_mut(), 16.0f64);
                }
                if get(foot, c"width".as_ptr().cast_mut()).is_null() {
                    setnum(foot, c"width".as_ptr().cast_mut(), 12.0f64);
                }
            } else {
                unset(temp, c"footing".as_ptr().cast_mut());
                unset(o, c"footing".as_ptr().cast_mut());
            }
        }
        unset(temp, c"edge".as_ptr().cast_mut());
        unset(temp, c"material".as_ptr().cast_mut());
        merge_fields(o, temp);
        changed(true);
    }
    drop(temp);
    release_finish_choices(materials);
    return true;
}

unsafe fn foundation_options(build: bool) {
    let p: *mut Json = plan();
    let prior: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    let temp: *mut Json = copy(prior);
    if option(prior, c"gradeAuto".as_ptr().cast_mut(), true) {
        setnum(temp, c"grade".as_ptr().cast_mut(), grade_height(p));
    }
    let mut f: [Setting; 20] = [Setting { page: wide_ptr!("Foundation"), path: c"type".as_ptr().cast_mut(), label: wide_ptr!("Type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"crawlspace=Crawlspace|basement=Basement|slab=Monolithic slab|piers=Piers and beams".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"auto".as_ptr().cast_mut(), label: wide_ptr!("Rebuild with first floor"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"stemHeight".as_ptr().cast_mut(), label: wide_ptr!("Crawlspace height"), type_: POSITIVE, initial: 30.0f64, min: 6.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"basementHeight".as_ptr().cast_mut(), label: wide_ptr!("Basement height"), type_: POSITIVE, initial: 97.125f64, min: 24.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"wallThickness".as_ptr().cast_mut(), label: wide_ptr!("Wall thickness"), type_: POSITIVE, initial: 8.0f64, min: 2.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"sillPlate".as_ptr().cast_mut(), label: wide_ptr!("Treated sill plate"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"vents".as_ptr().cast_mut(), label: wide_ptr!("Crawlspace vents"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"garageDrop".as_ptr().cast_mut(), label: wide_ptr!("Garage floor drop"), type_: DISTANCE, initial: 4.0f64, min: 0.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"gradeAuto".as_ptr().cast_mut(), label: wide_ptr!("Automatic finished grade"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Foundation"), path: c"grade".as_ptr().cast_mut(), label: wide_ptr!("Finished grade"), type_: DISTANCE, initial:  -19.5f64 , min:   -12000i32  as f64 , max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"footingWidth".as_ptr().cast_mut(), label: wide_ptr!("Footing width"), type_: POSITIVE, initial: 16.0f64, min: 2.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"footingDepth".as_ptr().cast_mut(), label: wide_ptr!("Footing depth"), type_: POSITIVE, initial: 8.0f64, min: 1.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"slabThickness".as_ptr().cast_mut(), label: wide_ptr!("Slab thickness"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"slabEdgeDepth".as_ptr().cast_mut(), label: wide_ptr!("Slab edge depth"), type_: POSITIVE, initial: 20.0f64, min: 2.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"slabChamfer".as_ptr().cast_mut(), label: wide_ptr!("Chamfer slab edge"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"chamferWidth".as_ptr().cast_mut(), label: wide_ptr!("Chamfer width"), type_: DISTANCE, initial: 8.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Footings and slab"), path: c"chamferHeight".as_ptr().cast_mut(), label: wide_ptr!("Chamfer height"), type_: DISTANCE, initial: 8.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Piers"), path: c"pierHeight".as_ptr().cast_mut(), label: wide_ptr!("Height to floor"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Piers"), path: c"pierSpacing".as_ptr().cast_mut(), label: wide_ptr!("Maximum spacing"), type_: POSITIVE, initial: 96.0f64, min: 24.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Piers"), path: c"pierDiameter".as_ptr().cast_mut(), label: wide_ptr!("Diameter"), type_: POSITIVE, initial: 12.0f64, min: 4.0f64, max: 1200.0f64, ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: if (build as i32) != 0 {
            wide_ptr!("Build Foundation")
        } else {
            wide_ptr!("Foundation Defaults")
        },
        target: temp,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 20]>() / size_of::<Setting>()) as i32),
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        if build {
            setbool(temp, c"built".as_ptr().cast_mut(), true);
        }
        let remove: bool = (is(
            temp,
            c"type".as_ptr().cast_mut(),
            c"slab".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && !find_id(
                get(p, c"levels".as_ptr().cast_mut()),
                text(prior, c"levelId".as_ptr().cast_mut()),
            )
            .is_null();
        let keep: bool = (build as i32) != 0 && (selected(prior) as i32) != 0;
        if (visiting_specs() as i32) != 0 || (foundation_switch_allowed(p, temp) as i32) != 0 {
            select_one(null_mut::<Json>());
            let ok: bool = apply_foundation(p, temp);
            if (ok as i32) != 0 && ((build as i32) != 0 || (remove as i32) != 0) {
                let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
                let l: *mut Json = foundation_level(p);
                {
                    let mut i: i32 = 0;
                    while i < count(levels) {
                        if at(levels, i) == l {
                            app.level = i;
                        }
                        i += 1;
                    }
                }
                if keep {
                    select_one(get(p, c"foundation".as_ptr().cast_mut()));
                }
            }
            changed(ok);
        }
    }
    drop(temp);
}

#[no_mangle]
pub unsafe extern "C" fn delete_foundation(erase_selected: bool) {
    let p: *mut Json = plan();
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if !flag(f, c"built".as_ptr().cast_mut()) || (item_locked(f) as i32) != 0 {
        return;
    }
    let has_floor: bool = (find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(f, c"levelId".as_ptr().cast_mut()),
    ) != (null_mut::<c_void>() as *mut Json));
    let mixed: bool = (erase_selected as i32) != 0 && selection_count() > 1;
    let message: *mut u16 = if (has_floor as i32) != 0 {
        (if (mixed as i32) != 0 {
            wide_ptr!("Remove the selected items, the foundation and all items on its floor?")
        } else {
            wide_ptr!("Remove the foundation and all items on its floor?")
        })
    } else {
        (if (mixed as i32) != 0 {
            wide_ptr!("Remove the selected items and the foundation?")
        } else {
            wide_ptr!("Remove the foundation?")
        })
    };
    if native_prompt(
        app.main,
        message,
        wide_ptr!("Delete Foundation"),
        ((4 | 48) | 256) as u32,
    ) != 6
    {
        return;
    }
    let opts: *mut Json = copy(f);
    setbool(opts, c"auto".as_ptr().cast_mut(), false);
    setbool(opts, c"built".as_ptr().cast_mut(), false);
    if mixed {
        erase_selection();
    } else {
        select_one(null_mut::<Json>());
    }
    clear_entity_bindings(p, f);
    let ok: bool = apply_foundation(p, opts);
    drop(opts);
    if (ok as i32) != 0 && (has_floor as i32) != 0 && app.level > 0 {
        app.level -= 1;
    }
    changed(ok);
}

#[no_mangle]
pub unsafe extern "C" fn foundation_command(cmd: i32) -> bool {
    let p: *mut Json = plan();
    let f: *mut Json = get(p, c"foundation".as_ptr().cast_mut());
    if (cmd == FOUNDATION_AUTO || cmd == FOUNDATION_SELECT || cmd == FOUNDATION_REMOVE)
        && (!flag(f, c"built".as_ptr().cast_mut()) || (item_locked(f) as i32) != 0)
    {
        return true;
    }
    'cases1: {
        match cmd {
            BASEMENT | FOUNDATION_DEFAULTS => {
                foundation_options(cmd == BASEMENT);
            }
            FOUNDATION_AUTO => {
                let keep: bool = selected(f);
                let opts: *mut Json = copy(f);
                setbool(
                    opts,
                    c"auto".as_ptr().cast_mut(),
                    !flag(f, c"auto".as_ptr().cast_mut()),
                );
                select_one(null_mut::<Json>());
                let ok: bool = apply_foundation(p, opts);
                drop(opts);
                if (ok as i32) != 0 && (keep as i32) != 0 {
                    select_one(get(p, c"foundation".as_ptr().cast_mut()));
                }
                changed(ok);
                break 'cases1;
            }
            FOUNDATION_SELECT => {
                let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
                let l: *mut Json = foundation_level(p);
                set_tool(SELECT_TOOL);
                {
                    let mut i: i32 = 0;
                    while i < count(levels) {
                        if at(levels, i) == l && app.level != i {
                            change_floor(i);
                        }
                        i += 1;
                    }
                }
                select_one(f);
                panel(P_PROPERTIES);
                update_ui();
                redraw();
                break 'cases1;
            }
            FOUNDATION_REMOVE => {
                delete_foundation(false);
            }
            SLAB_DRAW | SLAB_EDGE | SLAB_CUT => {
                start_sketch(
                    RECT_TOOL,
                    cmd,
                    true,
                    place_slab as *mut c_void,
                    null_mut::<Json>(),
                );
            }
            ROUND_PIER | SQUARE_PAD => {
                start_variant(RECT_TOOL, cmd, null_mut::<Json>());
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}
