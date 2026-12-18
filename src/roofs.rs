use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Border {
    pub a: V,
    pub b: V,
    pub wall: *mut Json,
    pub line: *mut Json,
    pub upper: bool,
    pub gable: bool,
    pub used: bool,
    pub line_depth: f64,
    pub bearing: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Boundary {
    pub edge: [Border; 1024],
    pub n: i32,
    pub overflow: bool,
}
unsafe fn rounded_point(p: V) -> V {
    return v(
        round(p.x * 10000.0f64) / 10000.0f64,
        round(p.y * 10000.0f64) / 10000.0f64,
    );
}

unsafe fn center_of(a: V, b: V) -> V {
    return mul(add(a, b), 0.5f64);
}

unsafe fn edge_dir(e: Border) -> V {
    return unit(sub(e.b, e.a));
}

unsafe fn line_cross(p: V, u: V, q: V, d: V, result: *mut V) -> bool {
    let det: f64 = cross(u, d);
    if fabs(det) < 1e-09f64 {
        return false;
    }
    (*result) = add(p, mul(u, cross(sub(q, p), d) / det));
    return (fpclassify(2, 1, -1i32, -2i32, 0, ((*result).x + (*result).y) as f64) <= 0);
}

unsafe fn add_edge(set: *mut Boundary, edge: Border) {
    if dist(edge.a, edge.b) < 0.001f64 {
        return;
    }
    if ((*set).n >= ((size_of::<[Border; 1024]>() / size_of::<Border>()) as i32)) {
        (*set).overflow = true;
        return;
    }
    (*(&raw mut (*set).edge as *mut Border).offset({
        let place = &raw mut (*set).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = edge;
}

unsafe fn next_loop(set: *mut Boundary, start: i32, out: *mut Border) -> i32 {
    let mut current: i32 = start;
    let mut n: i32 = 0;
    loop {
        if current < 0 || n >= ROOF_EDGES {
            return -1i32;
        }
        let e: *mut Border = (&raw mut (*set).edge as *mut Border).offset(current as isize);
        (*out.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = *e;
        (*e).used = true;
        if dist((*e).b, (*out.offset(0isize)).a) < 0.02f64 {
            return n;
        }
        current = -1i32;
        let mut best: f64 = -10i32 as f64;
        {
            let mut j: i32 = 0;
            'cycle2: while j < (*set).n {
                {
                    let t: Border = *(&raw mut (*set).edge as *mut Border).offset(j as isize);
                    if (t.used as i32) != 0 || dist((*e).b, t.a) > 0.02f64 {
                        {
                            j += 1;
                            continue 'cycle2;
                        }
                    }
                    let d: V = edge_dir(*e);
                    let v0: V = edge_dir(t);
                    let angle: f64 = atan2(cross(d, v0), dot(d, v0));
                    if angle > best {
                        best = angle;
                        current = j;
                    }
                }
                j += 1;
            }
        }
    }
}

unsafe fn covered_room(p: *mut Json, f: *mut Faces, i: i32, upper: bool) -> bool {
    if i < 0 {
        return false;
    }
    let tag: *mut Json = (*(*f).room.offset(i as isize)).tag;
    return (upper as i32) != 0
        || (option(
            tag,
            c"roofOver".as_ptr().cast_mut(),
            !(strcmp(room_kind(app.lib, p, tag), c"exterior".as_ptr().cast_mut()) == 0),
        ) as i32)
            != 0;
}

unsafe fn border_corner(prev: Border, cur: Border) -> V {
    let d: V = edge_dir(prev);
    let e: V = edge_dir(cur);
    let a: V = sub(
        prev.b,
        mul(
            perp(d),
            num(prev.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
    let b: V = sub(
        cur.a,
        mul(
            perp(e),
            num(cur.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
    let mut out: V = zeroed::<V>();
    return (if ((line_cross(a, d, b, e, &raw mut out) as i32) != 0 && dist(out, b) < 1200.0f64) {
        out
    } else {
        b
    });
}

unsafe fn footprint_borders(
    p: *mut Json,
    level: *mut Json,
    upper: bool,
    all: *mut Boundary,
) -> bool {
    if level.is_null() {
        return true;
    }
    let mut f: Faces = detect(p, id(level));
    if f.limited {
        free_faces(&raw mut f);
        return false;
    }
    let raw: *mut Boundary = (calloc(1usize, size_of::<Boundary>()) as *mut Boundary);
    if raw.is_null() {
        free_faces(&raw mut f);
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < f.edges {
            {
                let e: Stretch = *f.edge.offset(i as isize);
                let l: bool = covered_room(p, &raw mut f, e.left, upper);
                let r: bool = covered_room(p, &raw mut f, e.right, upper);
                if (l as i32) != (r as i32) {
                    let h: f64 = wall_top(e.wall, dist(pt(e.wall, c"a".as_ptr().cast_mut()), e.a));
                    add_edge(
                        raw,
                        Border {
                            a: if (l as i32) != 0 { e.a } else { e.b },
                            b: if (l as i32) != 0 { e.b } else { e.a },
                            wall: e.wall,
                            upper: upper,
                            bearing: round(h * 1000.0f64) / 1000.0f64,
                            ..zeroed()
                        },
                    );
                }
            }
            i += 1;
        }
    }
    free_faces(&raw mut f);
    let loop_: *mut Border = (resize(
        null_mut::<c_void>(),
        (size_of::<Border>() * (ROOF_EDGES as usize)),
    ) as *mut Border);
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*raw).n {
            {
                if (*(&raw mut (*raw).edge as *mut Border).offset(i as isize)).used {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let n: i32 = next_loop(raw, i, loop_);
                if n < 3 {
                    (*raw).overflow = true;
                    break 'cycle2;
                }
                let first: i32 = if dot(
                    edge_dir(*loop_.offset(0isize)),
                    vec((*loop_.offset(0isize)).wall),
                ) > 0.0f64
                {
                    1
                } else {
                    0
                };
                {
                    let mut k: i32 = 0;
                    while k < n {
                        {
                            let j: i32 = (k + first) % n;
                            let mut e: Border = *loop_.offset(j as isize);
                            e.a = border_corner(
                                *loop_.offset((((j + n) - 1) % n) as isize),
                                *loop_.offset(j as isize),
                            );
                            e.b = border_corner(
                                *loop_.offset(j as isize),
                                *loop_.offset(((j + 1) % n) as isize),
                            );
                            add_edge(all, e);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let ok: bool = !(*raw).overflow && !(*all).overflow;
    free(loop_ as *mut c_void);
    free(raw as *mut c_void);
    return ok;
}

unsafe fn gable_bumps(p: *mut Json, level: *mut Json, all: *mut Boundary) {
    let lines: *mut Json = get(p, c"gableLines".as_ptr().cast_mut());
    let original: i32 = (*all).n;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(lines) {
            {
                let line: *mut Json = at(lines, i);
                if !is(line, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(line, c"a".as_ptr().cast_mut());
                let b: V = pt(line, c"b".as_ptr().cast_mut());
                let center: V = center_of(a, b);
                let u: V = unit(sub(b, a));
                let mut hit: *mut Border = null_mut::<Border>();
                let mut best: f64 = 120.01f64;
                let mut alcove: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < original {
                        {
                            let e: *mut Border =
                                (&raw mut (*all).edge as *mut Border).offset(j as isize);
                            let d: V = edge_dir(*e);
                            if ((*e).upper as i32) != 0 || fabs(cross(d, u)) > 0.02f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let x: f64 = dot(sub(a, (*e).a), d);
                            let y: f64 = dot(sub(b, (*e).a), d);
                            let height: f64 = -dot(sub(center, (*e).a), perp(d));
                            let overlap: f64 =
                                fmin(dist((*e).a, (*e).b), fmax(x, y)) - fmax(0.0f64, fmin(x, y));
                            if (fabs(height) <= 0.5f64 && overlap > (-1i32 as f64)) {
                                alcove = true;
                            }
                            if overlap < 6.0f64
                                || height <= 0.5f64
                                || height > 120.0f64
                                || height >= best
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            best = height;
                            hit = e;
                        }
                        j += 1;
                    }
                }
                if hit.is_null() || dist(a, b) < 12.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let d: V = edge_dir(*hit);
                let up: V = perp(d);
                let left: V = if dot(d, u) > 0.0f64 { a } else { b };
                let right: V = if dot(d, u) > 0.0f64 { b } else { a };
                let mut q: [V; 4] = [
                    add(left, mul(up, best)),
                    left,
                    right,
                    add(right, mul(up, best)),
                ];
                let h: f64 = if (*hit).bearing > 0.0f64 {
                    (*hit).bearing
                } else {
                    num(level, c"height".as_ptr().cast_mut())
                };
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        add_edge(
                            all,
                            Border {
                                a: *(&raw mut q as *mut V).offset(k as isize),
                                b: *(&raw mut q as *mut V).offset(((k + 1) % 4) as isize),
                                line: if k == 3 { null_mut::<Json>() } else { line },
                                gable: k == 1 && !alcove,
                                line_depth: best,
                                bearing: h,
                                ..zeroed()
                            },
                        );
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn region_inside(all: *mut Boundary, q: V) -> bool {
    let mut winding: [i32; 2] = [0; 2];
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*all).n {
            {
                let e: Border = *(&raw mut (*all).edge as *mut Border).offset(i as isize);
                if ((e.a.y > q.y) as i32) == ((e.b.y > q.y) as i32) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if e.a.x + ((q.y - e.a.y) * (e.b.x - e.a.x)) / (e.b.y - e.a.y) > q.x {
                    *(&raw mut winding as *mut i32)
                        .offset((if (e.upper as i32) != 0 { 1 } else { 0 }) as isize) +=
                        if e.b.y > e.a.y { 1 } else { (-1i32) };
                }
            }
            i += 1;
        }
    }
    return (*(&raw mut winding as *mut i32).offset(0isize)) > 0
        && (*(&raw mut winding as *mut i32).offset(1isize)) == 0;
}

unsafe extern "C" fn sort_number(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

// Split a lower footprint at every contact with the story above. Only
// intervals with room for a roof on exactly one side remain.

unsafe fn difference(all: *mut Boundary, result: *mut Boundary) -> bool {
    if (*all).overflow {
        return false;
    }
    let cuts: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((2 + 2 * (*all).n) as usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < (*all).n {
            {
                let e: Border = *(&raw mut (*all).edge as *mut Border).offset(i as isize);
                let axis: V = edge_dir(e);
                let len: f64 = dist(e.a, e.b);
                (*cuts.offset(0isize)) = 0.0f64;
                (*cuts.offset(1isize)) = len;
                let mut n: i32 = 2;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*all).n {
                        {
                            if i == j {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let t: Border =
                                *(&raw mut (*all).edge as *mut Border).offset(j as isize);
                            let u: V = sub(t.b, t.a);
                            let delta: V = sub(t.a, e.a);
                            let det: f64 = cross(axis, u);
                            if fabs(det) < 1e-08f64 {
                                if fabs(cross(delta, axis)) > 0.01f64 {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                (*cuts.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = clamp(dot(delta, axis), 0.0f64, len);
                                (*cuts.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = clamp(dot(sub(t.b, e.a), axis), 0.0f64, len);
                            } else {
                                let x: f64 = cross(delta, u) / det;
                                let y: f64 = cross(delta, axis) / det;
                                if y >= (-1e-05f64) && y <= 1.00001f64 && x > 0.0f64 && x < len {
                                    (*cuts.offset({
                                        let place = &raw mut n;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = x;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                qsort(
                    cuts as *mut c_void,
                    n as usize,
                    size_of::<f64>(),
                    sort_number as *mut c_void,
                );
                {
                    let mut j: i32 = 1;
                    'cycle3: while j < n {
                        {
                            if ((*cuts.offset(j as isize)) - (*cuts.offset((j - 1) as isize))
                                < 0.005f64)
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = add(e.a, mul(axis, *cuts.offset((j - 1) as isize)));
                            let b: V = add(e.a, mul(axis, *cuts.offset(j as isize)));
                            let mid: V = center_of(a, b);
                            let shift: V = mul(perp(axis), 0.01f64);
                            let left: bool = region_inside(all, add(mid, shift));
                            let right: bool = region_inside(all, sub(mid, shift));
                            if (left as i32) == (right as i32) {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let mut item: Border = e;
                            item.a = if (left as i32) != 0 { a } else { b };
                            item.b = if (left as i32) != 0 { b } else { a };
                            let mut duplicate: bool = false;
                            {
                                let mut k: i32 = 0;
                                'cycle4: while k < (*result).n {
                                    {
                                        let prev: *mut Border = (&raw mut (*result).edge
                                            as *mut Border)
                                            .offset(k as isize);
                                        if dist((*prev).a, item.a) < 0.01f64
                                            && dist((*prev).b, item.b) < 0.01f64
                                        {
                                            duplicate = true;
                                            if item.upper {
                                                (*prev) = item;
                                            }
                                            break 'cycle4;
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if !duplicate {
                                add_edge(result, item);
                            }
                            if (*result).overflow {
                                free(cuts as *mut c_void);
                                return false;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(cuts as *mut c_void);
    return true;
}

unsafe fn clean_loop(loop_: *mut Border, mut n: i32, s: *mut Json) -> i32 {
    let alcove: f64 = number(s, c"roofMinAlcove".as_ptr().cast_mut(), 24.0f64);
    {
        let mut i: i32 = 0;
        while i < n && n > 3 {
            let j: i32 = (i + 1) % n;
            let a: Border = *loop_.offset(i as isize);
            let b: Border = *loop_.offset(j as isize);
            if dot(edge_dir(a), edge_dir(b)) > 0.999999f64
                && (a.upper as i32) == (b.upper as i32)
                && (a.gable as i32) == (b.gable as i32)
            {
                let mut joined: Border = if dist(a.a, a.b) >= dist(b.a, b.b) {
                    a
                } else {
                    b
                };
                joined.a = a.a;
                joined.b = b.b;
                (*loop_.offset(i as isize)) = joined;
                memmove(
                    loop_.offset(j as isize) as *mut c_void,
                    loop_.offset(j as isize).offset(1isize) as *mut c_void,
                    (((n - j - 1) as usize) * size_of::<Border>()),
                );
                n -= 1;
                i = 0;
            } else {
                i += 1;
            }
        }
    }
    if !s.is_null() && n >= 8 {
        {
            let mut i: i32 = 0;
            'cycle2: while i < n {
                {
                    let a: Border = *loop_.offset(i as isize);
                    let b: Border = *loop_.offset(((i + 1) % n) as isize);
                    let c: Border = *loop_.offset(((i + 2) % n) as isize);
                    let d: Border = *loop_.offset(((i + 3) % n) as isize);
                    let e: Border = *loop_.offset(((i + 4) % n) as isize);
                    if ((a.upper as i32) != 0
                        || (b.upper as i32) != 0
                        || (c.upper as i32) != 0
                        || (d.upper as i32) != 0
                        || (e.upper as i32) != 0
                        || !b.line.is_null()
                        || !c.line.is_null()
                        || !d.line.is_null()
                        || cross(edge_dir(a), edge_dir(b)) < 0.99f64
                        || dot(edge_dir(a), edge_dir(c)) < 0.99999f64
                        || dot(edge_dir(b), edge_dir(d)) > (-0.99999f64)
                        || dot(edge_dir(a), edge_dir(e)) < 0.99999f64
                        || fabs(cross(edge_dir(a), sub(e.a, a.a))) > 0.5f64)
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let width: f64 = dist(c.a, c.b);
                    let small: bool =
                        width < alcove && fmax(dist(b.a, b.b), dist(d.a, d.b)) < alcove;
                    if !small
                        && width
                            >= build_edge(b, null_mut::<Json>(), s, false).overhang
                                + build_edge(d, null_mut::<Json>(), s, false).overhang
                                + 1.0f64
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let tmp: *mut Border =
                        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Border>()))
                            as *mut Border);
                    (*tmp.offset(0isize)) = if dist(a.a, a.b) >= dist(e.a, e.b) {
                        a
                    } else {
                        e
                    };
                    (*tmp.offset(0isize)).a = a.a;
                    (*tmp.offset(0isize)).b = e.b;
                    {
                        let mut j: i32 = 1;
                        while j < n - 4 {
                            (*tmp.offset(j as isize)) = *loop_.offset(((i + 4 + j) % n) as isize);
                            j += 1;
                        }
                    }
                    n -= 4;
                    memcpy(
                        loop_ as *mut c_void,
                        tmp as *mut c_void,
                        (size_of::<Border>() * (n as usize)),
                    );
                    free(tmp as *mut c_void);
                    i = -1i32;
                    if n < 8 {
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
    }
    return n;
}

unsafe fn rise_allowance(s: *mut Json) -> f64 {
    return num(s, c"roofRaiseLower".as_ptr().cast_mut())
        + (if (is(
            s,
            c"roofFraming".as_ptr().cast_mut(),
            c"trusses".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            num(s, c"roofHeelHeight".as_ptr().cast_mut())
        } else {
            num(s, c"roofRaiseOffPlate".as_ptr().cast_mut())
        });
}

unsafe fn square_depth(s: *mut Json, pitch: f64) -> f64 {
    return clamp(
        number(s, c"roofThickness".as_ptr().cast_mut(), 8.75f64),
        0.01f64,
        1200.0f64,
    ) * hypot(1.0f64, pitch / 12.0f64);
}

unsafe fn roof_cover(s: *mut Json, pitch: f64) -> *mut i8 {
    let key: *mut i8 = if pitch < 2.0f64 {
        c"roofLowSlopeMaterial".as_ptr().cast_mut()
    } else {
        c"roofMaterial".as_ptr().cast_mut()
    };
    let cover: *mut i8 = text(s, key);
    return (if (*cover as i32) != 0 {
        cover
    } else {
        (if pitch < 2.0f64 {
            c"roof-membrane-white".as_ptr().cast_mut()
        } else {
            c"roof-shingle-charcoal".as_ptr().cast_mut()
        })
    });
}

unsafe fn set_style(
    loop_: *mut Border,
    n: i32,
    style: *mut i8,
    s: *mut Json,
    source: *mut Boundary,
) {
    if style.is_null() || strcmp(style, c"keep".as_ptr().cast_mut()) == 0 {
        return;
    }
    let mut high: i32 = 0;
    let mut max: f64 = 0.0f64;
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let e: Border = *loop_.offset(i as isize);
                include(&raw mut b, e.a);
                if (e.upper as i32) != 0 || e.wall.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let v0: f64 =
                    dist(e.a, e.b) * ((if edge_dir(e).x > 0.7f64 { 2 } else { 1 }) as f64);
                if v0 > max {
                    max = v0;
                    high = i;
                }
            }
            i += 1;
        }
    }
    let half: f64 = fmin(b.hi.x - b.lo.x, b.hi.y - b.lo.y) * 0.5f64;
    let pitch: f64 = number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64);
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let a: Border = *loop_.offset((((i + n) - 1) % n) as isize);
                let e: Border = *loop_.offset(i as isize);
                let next: Border = *loop_.offset(((i + 1) % n) as isize);
                let wall: *mut Json = e.wall;
                if wall.is_null() || (e.upper as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let d: V = edge_dir(e);
                let before: V = edge_dir(a);
                let after: V = edge_dir(next);
                let length0: f64 = dist(e.a, e.b);
                let other: f64 = fmax(dist(a.a, a.b), dist(next.a, next.b));
                let end: bool = cross(before, d) > 0.5f64
                    && cross(d, after) > 0.5f64
                    && dot(before, after) < (-0.95f64)
                    && (length0 < other - 0.5f64
                        || (fabs(length0 - other) <= 0.5f64 && fabs(d.y) > fabs(d.x)));
                let r: *mut Json = node(OBJECT);
                let h: f64 = (if e.bearing > 0.0f64 {
                    e.bearing
                } else {
                    num(wall, c"height".as_ptr().cast_mut())
                }) + square_depth(s, pitch);
                if strcmp(style, c"flat".as_ptr().cast_mut()) == 0 {
                    setnum(r, c"pitch".as_ptr().cast_mut(), 0.0f64);
                } else if strcmp(style, c"shed".as_ptr().cast_mut()) == 0 {
                    let highdir: V = edge_dir(*loop_.offset(high as isize));
                    if fabs(cross(d, highdir)) >= 0.1f64 {
                        setbool(r, c"gable".as_ptr().cast_mut(), true);
                    } else if dot(d, highdir) > 0.9f64 {
                        setbool(r, c"shedHigh".as_ptr().cast_mut(), true);
                    } else {
                        setnum(r, c"pitch".as_ptr().cast_mut(), pitch);
                    }
                } else if strcmp(style, c"dutch".as_ptr().cast_mut()) == 0 && (end as i32) != 0 {
                    setbool(r, c"dutch".as_ptr().cast_mut(), true);
                    setnum(
                        r,
                        c"upperStart".as_ptr().cast_mut(),
                        round(h + (fmin(half * 0.4f64, 72.0f64) * pitch) / 12.0f64),
                    );
                } else if (end as i32) != 0
                    && (strcmp(style, c"gable".as_ptr().cast_mut()) == 0
                        || strcmp(style, c"saltbox".as_ptr().cast_mut()) == 0
                        || strcmp(style, c"gambrel".as_ptr().cast_mut()) == 0)
                {
                    setbool(r, c"gable".as_ptr().cast_mut(), true);
                } else if strcmp(style, c"gambrel".as_ptr().cast_mut()) == 0
                    || strcmp(style, c"mansard".as_ptr().cast_mut()) == 0
                {
                    let mansard: bool = strcmp(style, c"mansard".as_ptr().cast_mut()) == 0;
                    let lower: f64 = if (mansard as i32) != 0 {
                        24.0f64
                    } else {
                        clamp(pitch * 3.0f64, 16.0f64, 24.0f64)
                    };
                    setnum(r, c"pitch".as_ptr().cast_mut(), lower);
                    setnum(
                        r,
                        c"upperPitch".as_ptr().cast_mut(),
                        if (mansard as i32) != 0 {
                            fmin(4.0f64, pitch)
                        } else {
                            pitch
                        },
                    );
                    setnum(
                        r,
                        c"upperStart".as_ptr().cast_mut(),
                        round(
                            h + ((if (mansard as i32) != 0 {
                                clamp(half * 0.2f64, 18.0f64, 48.0f64)
                            } else {
                                fmax(24.0f64, half * 0.3f64)
                            }) * lower)
                                / 12.0f64,
                        ),
                    );
                } else if strcmp(style, c"saltbox".as_ptr().cast_mut()) == 0 {
                    setnum(
                        r,
                        c"pitch".as_ptr().cast_mut(),
                        if d.x < (-0.5f64) {
                            fmin(24.0f64, pitch * 2.0f64)
                        } else {
                            pitch
                        },
                    );
                }
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < (*source).n {
                        {
                            let part: Border =
                                *(&raw mut (*source).edge as *mut Border).offset(j as isize);
                            if part.wall.is_null()
                                || (part.upper as i32) != 0
                                || fabs(cross(edge_dir(part), d)) > 0.002f64
                                || fabs(cross(d, sub(part.a, e.a))) > 0.5f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a0: f64 = dot(d, sub(part.a, e.a));
                            let b0: f64 = dot(d, sub(part.b, e.a));
                            if fmin(length0, fmax(a0, b0)) - fmax(0.0f64, fmin(a0, b0)) < 0.01f64 {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let knee: bool = flag(
                                get(part.wall, c"roof".as_ptr().cast_mut()),
                                c"knee".as_ptr().cast_mut(),
                            );
                            if count(r) != 0 || (knee as i32) != 0 {
                                let item: *mut Json =
                                    put(part.wall, c"roof".as_ptr().cast_mut(), copy(r));
                                if knee {
                                    setbool(item, c"knee".as_ptr().cast_mut(), true);
                                }
                            } else {
                                unset(part.wall, c"roof".as_ptr().cast_mut());
                            }
                        }
                        j += 1;
                    }
                }
                drop(r);
            }
            i += 1;
        }
    }
}

unsafe fn build_edge(edge: Border, level: *mut Json, s: *mut Json, plain: bool) -> RoofEdge {
    let w: *mut Json = edge.wall;
    let r: *mut Json = (if (plain as i32) != 0 {
        null_mut::<Json>()
    } else {
        (if !edge.line.is_null() {
            edge.line
        } else {
            get(w, c"roof".as_ptr().cast_mut())
        })
    });
    let pitch: f64 = clamp(
        number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
        0.0f64,
        120.0f64,
    );
    let rail: bool = (is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"deck-railing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let mut h: f64 = if (rail as i32) != 0 {
        num(level, c"height".as_ptr().cast_mut())
    } else {
        number(
            w,
            c"height".as_ptr().cast_mut(),
            num(level, c"height".as_ptr().cast_mut()),
        )
    };
    if !rail && edge.bearing > 0.0f64 {
        h = edge.bearing;
    }
    if edge.upper {
        h = num(level, c"height".as_ptr().cast_mut());
    }
    let gable: bool =
        !plain && ((flag(r, c"gable".as_ptr().cast_mut()) as i32) != 0 || (edge.gable as i32) != 0);
    let mut result: RoofEdge = RoofEdge {
        a: edge.a,
        b: edge.b,
        wall: if !w.is_null() { w } else { edge.line },
        base: num(level, c"elevation".as_ptr().cast_mut())
            + h
            + square_depth(s, pitch)
            + rise_allowance(s),
        pitch: clamp(
            number(r, c"pitch".as_ptr().cast_mut(), pitch),
            0.0f64,
            120.0f64,
        ),
        fixed: (edge.upper as i32) != 0
            || (gable as i32) != 0
            || (flag(r, c"shedHigh".as_ptr().cast_mut()) as i32) != 0,
        abut: edge.upper,
        ..zeroed()
    };
    let eave: f64 = number(s, c"eaveOverhang".as_ptr().cast_mut(), 18.0f64);
    if result.fixed {
        result.overhang = if (edge.upper as i32) != 0 {
            0.0f64
        } else {
            number(
                r,
                c"overhang".as_ptr().cast_mut(),
                if (gable as i32) != 0 {
                    number(s, c"gableOverhang".as_ptr().cast_mut(), 12.0f64)
                } else {
                    eave
                },
            )
        };
    } else if !flag(s, c"roofSameEaves".as_ptr().cast_mut())
        && (option(s, c"roofSameHeight".as_ptr().cast_mut(), true) as i32) != 0
    {
        let factor: f64 = if result.pitch > 0.01f64 && pitch > 0.01f64 {
            clamp(pitch / result.pitch, 0.25f64, 2.0f64)
        } else {
            1.0f64
        };
        result.overhang = if !edge.line.is_null() {
            (eave * factor)
        } else {
            number(r, c"overhang".as_ptr().cast_mut(), eave * factor)
        };
    } else {
        result.overhang = if !edge.line.is_null() {
            eave
        } else {
            number(r, c"overhang".as_ptr().cast_mut(), eave)
        };
        result.base += (result.pitch * result.overhang - pitch * eave) / 12.0f64;
    }
    if !plain && !edge.line.is_null() && (edge.gable as i32) != 0 {
        result.overhang = number(
            edge.line,
            c"overhang".as_ptr().cast_mut(),
            fmax(
                number(s, c"gableOverhang".as_ptr().cast_mut(), 12.0f64),
                eave - edge.line_depth,
            ),
        );
    }
    if !edge.upper
        && ((flag(r, c"dutch".as_ptr().cast_mut()) as i32) != 0
            || num(r, c"upperPitch".as_ptr().cast_mut()) > 0.0f64)
    {
        result.change = num(level, c"elevation".as_ptr().cast_mut())
            + number(r, c"upperStart".as_ptr().cast_mut(), h + 36.0f64);
        result.upper = if (flag(r, c"dutch".as_ptr().cast_mut()) as i32) != 0 {
            0.0f64
        } else {
            clamp(num(r, c"upperPitch".as_ptr().cast_mut()), 0.0f64, 120.0f64)
        };
    }
    return result;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Draft {
    pub level: *mut Json,
    pub s: *mut Json,
    pub out: *mut Json,
    pub edges: *mut RoofEdge,
    pub n: i32,
}
unsafe fn plane_id(out: *mut Json, plane: *mut Json, level: *mut Json, e: RoofEdge, stage: i32) {
    let mut key: [i8; 512] = [0; 512];
    let mut name: [i8; 560] = [0; 560];
    if !e.wall.is_null() && (*id(e.wall) as i32) != 0 {
        format_utf8!(
            ((&raw mut key) as *mut i8),
            size_of::<[i8; 512]>(),
            c"rf_%.460s%s".as_ptr().cast_mut(),
            id((e).wall),
            (if (stage != 0) {
                c"_u1".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            })
        );
    } else {
        format_utf8!(
            ((&raw mut key) as *mut i8),
            size_of::<[i8; 512]>(),
            c"rf_%.400s_%.0f_%.0f%s".as_ptr().cast_mut(),
            id(level),
            ((((e).a).x + ((e).b).x) * 0.5f64),
            ((((e).a).y + ((e).b).y) * 0.5f64),
            (if (stage != 0) {
                c"_u1".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            })
        );
    }
    snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 560]>(),
        c"%s".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    {
        let mut k: i32 = 2;
        while !find_id(out, &raw mut name as *mut i8).is_null() {
            snprintf(
                &raw mut name as *mut i8,
                size_of::<[i8; 560]>(),
                c"%s_%d".as_ptr().cast_mut(),
                &raw mut key as *mut i8,
                k,
            );
            k += 1;
        }
    }
    setstr(plane, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
}

unsafe fn roof_data(
    s: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    normal: V,
    base: f64,
    pitch: f64,
    outline: *mut Json,
) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), level);
    setpt(o, c"baseA".as_ptr().cast_mut(), rounded_point(a));
    setpt(o, c"baseB".as_ptr().cast_mut(), rounded_point(b));
    setpt(o, c"up".as_ptr().cast_mut(), normal);
    setnum(
        o,
        c"baseHeight".as_ptr().cast_mut(),
        round(base * 10000.0f64) / 10000.0f64,
    );
    setnum(
        o,
        c"pitch".as_ptr().cast_mut(),
        round(pitch * 1000000.0f64) / 1000000.0f64,
    );
    setnum(
        o,
        c"thickness".as_ptr().cast_mut(),
        round(square_depth(s, pitch) * 10000.0f64) / 10000.0f64,
    );
    setnum(
        o,
        c"rafterDepth".as_ptr().cast_mut(),
        number(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64),
    );
    setstr(
        o,
        c"framing".as_ptr().cast_mut(),
        if (is(
            s,
            c"roofFraming".as_ptr().cast_mut(),
            c"trusses".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"trusses".as_ptr().cast_mut()
        } else {
            c"rafters".as_ptr().cast_mut()
        },
    );
    setstr(o, c"material".as_ptr().cast_mut(), roof_cover(s, pitch));
    put(o, c"outline".as_ptr().cast_mut(), outline);
    return o;
}

unsafe fn on_line(a: V, b: V, normal: V, c: f64) -> bool {
    return fabs(dot(a, normal) - c) < 0.01f64 && fabs(dot(b, normal) - c) < 0.01f64;
}

unsafe fn simplify(q: *mut V, mut n: i32) -> i32 {
    {
        let mut i: i32 = 0;
        while i < n && n >= 3 {
            let a: V = *q.offset((((i + n) - 1) % n) as isize);
            let b: V = *q.offset(i as isize);
            let c: V = *q.offset(((i + 1) % n) as isize);
            if dist(a, b) < 0.0001f64 || dist(closest(b, a, c), b) < 0.0001f64 {
                memmove(
                    q.offset(i as isize) as *mut c_void,
                    q.offset(i as isize).offset(1isize) as *mut c_void,
                    (((n - i - 1) as usize) * size_of::<V>()),
                );
                n -= 1;
                i = 0;
            } else {
                i += 1;
            }
        }
    }
    return n;
}

unsafe fn edge_offset(q: *mut V, n: i32, shift: *mut f64) -> *mut Json {
    let poly: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let j: i32 = ((i + n) - 1) % n;
                let a: V = unit(sub(*q.offset(i as isize), *q.offset(j as isize)));
                let b: V = unit(sub(
                    *q.offset(((i + 1) % n) as isize),
                    *q.offset(i as isize),
                ));
                let first: V = add(
                    *q.offset(i as isize),
                    mul(perp(a), *shift.offset(j as isize)),
                );
                let second: V = add(
                    *q.offset(i as isize),
                    mul(perp(b), *shift.offset(i as isize)),
                );
                let mut result: V = zeroed::<V>();
                if !line_cross(first, a, second, b, &raw mut result)
                    || dist(result, *q.offset(i as isize)) > 100000.0f64
                {
                    result = second;
                }
                result = rounded_point(result);
                if count(poly) == 0 || dist(xy(at(poly, count(poly) - 1)), result) >= 0.01f64 {
                    push(poly, point(result));
                }
            }
            i += 1;
        }
    }
    if count(poly) > 1 && dist(xy(at(poly, 0)), xy(at(poly, count(poly) - 1))) < 0.01f64 {
        remove_at(poly, count(poly) - 1);
    }
    return poly;
}

unsafe extern "C" fn make_face(
    context: *mut c_void,
    face: RoofFace,
    q: *mut V,
    mut n: i32,
) -> bool {
    let draft: *mut Draft = context as *mut Draft;
    if n > 2048 || count((*draft).out) >= 4096 {
        return false;
    }
    n = simplify(q, n);
    if n < 3 || fabs(ring_area(q, n)) < 1.0f64 {
        return true;
    }
    let e: RoofEdge = *(*draft).edges.offset(face.edge as isize);
    let shift: *mut f64 = (calloc(n as usize, size_of::<f64>()) as *mut f64);
    if shift.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let a: V = *q.offset(i as isize);
                let b: V = *q.offset(((i + 1) % n) as isize);
                if face.stage == 0 && (on_line(a, b, face.normal, face.offset) as i32) != 0 {
                    (*shift.offset(i as isize)) =
                        (dot(e.a, face.normal) - e.overhang - face.offset)
                            * dot(face.normal, perp(unit(sub(b, a))));
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < (*draft).n {
                        {
                            let t: RoofEdge = *(*draft).edges.offset(j as isize);
                            if !t.fixed || t.overhang <= 0.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let dir: V = unit(sub(t.b, t.a));
                            let normal: V = perp(dir);
                            let d: f64 = dot(sub(center_of(a, b), t.a), dir);
                            if (d < (-1i32 as f64)
                                || d > dist(t.a, t.b) + 1.0f64
                                || !on_line(a, b, normal, dot(t.a, normal)))
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*shift.offset(i as isize)) = (-t.overhang) * dot(dir, unit(sub(b, a)));
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let ring: *mut Json = edge_offset(q, n, shift);
    free(shift as *mut c_void);
    if !normalize_outline(ring) {
        drop(ring);
        return false;
    }
    let mut a: V = e.a;
    let mut b: V = e.b;
    let mut base: f64 = e.base;
    if face.stage != 0 {
        a = add(a, mul(face.normal, face.offset - dot(a, face.normal)));
        b = add(b, mul(face.normal, face.offset - dot(b, face.normal)));
        base = face.start;
    }
    let o: *mut Json = roof_data(
        (*draft).s,
        id((*draft).level),
        a,
        b,
        face.normal,
        base,
        face.pitch,
        ring,
    );
    plane_id((*draft).out, o, (*draft).level, e, face.stage);
    setbool(o, c"auto".as_ptr().cast_mut(), true);
    push((*draft).out, o);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RegionRing {
    pub start: i32,
    pub n: i32,
    pub parent: i32,
    pub area: f64,
}
unsafe fn flat_region(draft: *mut Draft) -> bool {
    let e: RoofEdge = *(*draft).edges.offset(0isize);
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (((*draft).n as usize) * size_of::<V>()),
    ) as *mut V);
    let shift: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((*draft).n as usize) * size_of::<f64>()),
    ) as *mut f64);
    let holes: *mut Json = node(ARRAY);
    let mut outline: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while i < (*draft).n {
            let mut n: i32 = 0;
            let start: i32 = i;
            'cycle2: loop {
                {
                    let edge: RoofEdge = *(*draft).edges.offset({
                        let place = &raw mut i;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize);
                    (*q.offset(n as isize)) = edge.a;
                    (*shift.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = -edge.overhang;
                    if edge.next == start {
                        break 'cycle2;
                    }
                }
                if !(i < (*draft).n) {
                    break;
                }
            }
            let ring: *mut Json = edge_offset(q, n, shift);
            if !normalize_outline(ring) {
                drop(ring);
                drop(holes);
                drop(outline);
                free(q as *mut c_void);
                free(shift as *mut c_void);
                return false;
            }
            if start == 0 {
                outline = ring;
            } else {
                push(holes, ring);
            }
        }
    }
    free(q as *mut c_void);
    free(shift as *mut c_void);
    let normal: V = perp(unit(sub(e.b, e.a)));
    let o: *mut Json = roof_data(
        (*draft).s,
        id((*draft).level),
        e.a,
        e.b,
        normal,
        (e.base
            - square_depth(
                (*draft).s,
                number((*draft).s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
            ))
            + number((*draft).s, c"roofThickness".as_ptr().cast_mut(), 8.75f64),
        0.0f64,
        outline,
    );
    if count(holes) != 0 {
        put(o, c"cutouts".as_ptr().cast_mut(), holes);
    } else {
        drop(holes);
    }
    plane_id((*draft).out, o, (*draft).level, e, 0);
    setbool(o, c"auto".as_ptr().cast_mut(), true);
    push((*draft).out, o);
    return true;
}

unsafe fn make_returns(d: *mut Draft, n: i32) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let g: RoofEdge = *(*d).edges.offset(i as isize);
                let ret: *mut Json = get(
                    get(g.wall, c"roof".as_ptr().cast_mut()),
                    c"roofReturn".as_ptr().cast_mut(),
                );
                if !g.fixed
                    || ret.is_null()
                    || (is(
                        ret,
                        c"style".as_ptr().cast_mut(),
                        c"none".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || !flag(
                        get(g.wall, c"roof".as_ptr().cast_mut()),
                        c"gable".as_ptr().cast_mut(),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let tangent: V = unit(sub(g.b, g.a));
                let out: V = mul(perp(tangent), -1i32 as f64);
                let length0: f64 = dist(g.a, g.b);
                let depth: f64 = fmax(
                    1.0f64,
                    g.overhang + fmax(0.0f64, num(ret, c"extend".as_ptr().cast_mut())),
                );
                let full: bool = is(
                    ret,
                    c"style".as_ptr().cast_mut(),
                    c"full".as_ptr().cast_mut(),
                );
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < (if (full as i32) != 0 { 1 } else { 2 })) {
                        {
                            let close: RoofEdge = *(*d)
                                .edges
                                .offset(((i + (if j != 0 { 1 } else { (n - 1) })) % n) as isize);
                            let next: RoofEdge = *(*d).edges.offset(((i + 1) % n) as isize);
                            if ((close.fixed as i32) != 0
                                || close.pitch < 0.5f64
                                || ((full as i32) != 0 && (next.fixed as i32) != 0))
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let corner: V = if j != 0 { g.b } else { g.a };
                            let dir: V = if j != 0 {
                                mul(tangent, -1i32 as f64)
                            } else {
                                tangent
                            };
                            let extent: f64 = if (full as i32) != 0 {
                                (length0 + next.overhang)
                            } else {
                                clamp(
                                    number(ret, c"length".as_ptr().cast_mut(), 24.0f64),
                                    6.0f64,
                                    length0 * 0.5f64,
                                )
                            };
                            let h: f64 = close.base - (close.pitch / 12.0f64) * close.overhang;
                            let pitch: f64 = if (option(ret, c"sloping".as_ptr().cast_mut(), true)
                                as i32)
                                != 0
                            {
                                close.pitch
                            } else {
                                0.0f64
                            };
                            let hip: bool = (get(ret, c"style".as_ptr().cast_mut()).is_null()
                                || (is(
                                    ret,
                                    c"style".as_ptr().cast_mut(),
                                    c"hip".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0)
                                && pitch > 0.0f64
                                && extent - depth > (-close.overhang);
                            let a: V = sub(corner, mul(dir, close.overhang));
                            let b: V = add(corner, mul(dir, extent));
                            let c: V = add(a, mul(out, depth));
                            let e: V = add(b, mul(out, depth));
                            let x: V =
                                sub(b, mul(dir, if (hip as i32) != 0 { depth } else { 0.0f64 }));
                            {
                                let mut k: i32 = 0;
                                'cycle3: while (k < (if (hip as i32) != 0 { 2 } else { 1 })) {
                                    {
                                        let mut corners: [V; 4] = [
                                            if k != 0 { e } else { a },
                                            if k != 0 { b } else { c },
                                            if k != 0 { x } else { e },
                                            x,
                                        ];
                                        let ring: *mut Json = node(ARRAY);
                                        {
                                            let mut t: i32 = 0;
                                            while t < (if k != 0 { 3 } else { 4 }) {
                                                push(
                                                    ring,
                                                    point(rounded_point(
                                                        *(&raw mut corners as *mut V)
                                                            .offset(t as isize),
                                                    )),
                                                );
                                                t += 1;
                                            }
                                        }
                                        if !normalize_outline(ring) || count((*d).out) >= 4096 {
                                            drop(ring);
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let o: *mut Json = roof_data(
                                            (*d).s,
                                            id((*d).level),
                                            if k != 0 { e } else { c },
                                            if k != 0 { b } else { e },
                                            mul(if k != 0 { dir } else { out }, -1i32 as f64),
                                            h,
                                            pitch,
                                            ring,
                                        );
                                        if pitch == 0.0 {
                                            setnum(
                                                o,
                                                c"thickness".as_ptr().cast_mut(),
                                                number(
                                                    (*d).s,
                                                    c"fasciaHeight".as_ptr().cast_mut(),
                                                    7.25f64,
                                                ) + 1.5f64,
                                            );
                                        }
                                        setstr(o, c"returnOf".as_ptr().cast_mut(), id(g.wall));
                                        setbool(o, c"auto".as_ptr().cast_mut(), true);
                                        let mut uid: [i8; 512] = [0; 512];
                                        format_utf8!(
                                            ((&raw mut uid) as *mut i8),
                                            size_of::<[i8; 512]>(),
                                            c"rf_%.450s_ret%s%s".as_ptr().cast_mut(),
                                            id((g).wall),
                                            (if ((full as i32) != 0) {
                                                c"".as_ptr().cast_mut()
                                            } else {
                                                (if (j != 0) {
                                                    c"b".as_ptr().cast_mut()
                                                } else {
                                                    c"a".as_ptr().cast_mut()
                                                })
                                            }),
                                            (if (k != 0) {
                                                c"_h".as_ptr().cast_mut()
                                            } else {
                                                c"".as_ptr().cast_mut()
                                            })
                                        );
                                        if !find_id((*d).out, &raw mut uid as *mut i8).is_null() {
                                            drop(o);
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        setstr(
                                            o,
                                            c"id".as_ptr().cast_mut(),
                                            &raw mut uid as *mut i8,
                                        );
                                        let options: *mut Json =
                                            put(o, c"options".as_ptr().cast_mut(), node(OBJECT));
                                        setbool(
                                            options,
                                            c"gutters".as_ptr().cast_mut(),
                                            flag(ret, c"gutters".as_ptr().cast_mut()),
                                        );
                                        if !get(ret, c"shadowBoards".as_ptr().cast_mut()).is_null()
                                        {
                                            setbool(
                                                options,
                                                c"shadowBoards".as_ptr().cast_mut(),
                                                flag(ret, c"shadowBoards".as_ptr().cast_mut()),
                                            );
                                        }
                                        if !get(ret, c"ridgeCaps".as_ptr().cast_mut()).is_null() {
                                            setbool(
                                                options,
                                                c"ridgeCaps".as_ptr().cast_mut(),
                                                flag(ret, c"ridgeCaps".as_ptr().cast_mut()),
                                            );
                                        }
                                        push((*d).out, o);
                                    }
                                    k += 1;
                                }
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

#[repr(C)]
#[derive(Copy, Clone)]
struct Extension {
    pub run: *mut Border,
    pub n: i32,
    pub keep: bool,
}
unsafe fn bay_mode(e: Border) -> *mut i8 {
    return text(
        get(e.wall, c"roof".as_ptr().cast_mut()),
        c"bayRoof".as_ptr().cast_mut(),
    );
}

unsafe fn collapse_bays(ring: *mut Border, mut n: i32, out: *mut Extension, nr: *mut i32) -> i32 {
    {
        let mut guard: i32 = 0;
        'cycle1: while guard < 24 && n >= 6 {
            {
                let mut found: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < n {
                        {
                            let mode: *mut i8 = bay_mode(*ring.offset(i as isize));
                            let mut cnt: i32 = 0;
                            let before: Border = *ring.offset((((i + n) - 1) % n) as isize);
                            if (*mode as i32) != 0 && (*bay_mode(before)) == 0 {
                                while (cnt < n - 2
                                    && (*bay_mode(*ring.offset(((i + cnt) % n) as isize)) as i32)
                                        != 0)
                                {
                                    cnt += 1;
                                }
                            } else if ((flag(
                                get(
                                    (*ring.offset(((i + 1) % n) as isize)).wall,
                                    c"roof".as_ptr().cast_mut(),
                                ),
                                c"extendDown".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                && cross(edge_dir(before), edge_dir(*ring.offset(i as isize)))
                                    < (-0.99f64)
                                && dot(
                                    edge_dir(before),
                                    edge_dir(*ring.offset(((i + 1) % n) as isize)),
                                ) > 0.99f64)
                            {
                                cnt = 3;
                            }
                            if cnt < 2 || n - cnt < 3 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let after: Border = *ring.offset(((i + cnt) % n) as isize);
                            let dir: V = edge_dir(before);
                            let outward: V = mul(perp(dir), -1i32 as f64);
                            if ((before.upper as i32) != 0
                                || (after.upper as i32) != 0
                                || dot(dir, edge_dir(after)) < 0.999f64
                                || fabs(dot(sub(after.a, before.b), outward)) > 0.5f64
                                || dot(sub(after.a, before.b), dir) < 1.0f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut depth: f64 = 0.0f64;
                            let mut length0: f64 = 0.0f64;
                            let mut front: Border = *ring.offset(i as isize);
                            let mut outside: bool = true;
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < cnt {
                                    {
                                        let e: Border = *ring.offset(((i + j) % n) as isize);
                                        let h: f64 = dot(sub(e.b, before.b), outward);
                                        if ((j < cnt - 1 && h < 0.5f64) || (e.upper as i32) != 0) {
                                            outside = false;
                                            break 'cycle4;
                                        }
                                        if dist(e.a, e.b) > length0 {
                                            front = e;
                                            length0 = dist(e.a, e.b);
                                        }
                                        depth = fmax(depth, h);
                                    }
                                    j += 1;
                                }
                            }
                            if !outside {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let temp: *mut Border = (resize(
                                null_mut::<c_void>(),
                                (((n + 1) as usize) * size_of::<Border>()),
                            ) as *mut Border);
                            let mut m: i32 = 0;
                            if strcmp(mode, c"rect".as_ptr().cast_mut()) == 0 {
                                if cnt < 3 {
                                    free(temp as *mut c_void);
                                    {
                                        i += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let mut q: [V; 4] = [
                                    before.b,
                                    add(before.b, mul(outward, depth)),
                                    add(after.a, mul(outward, depth)),
                                    after.a,
                                ];
                                {
                                    let mut j: i32 = 0;
                                    while j < 3 {
                                        {
                                            (*temp.offset(m as isize)) = front;
                                            (*temp.offset(m as isize)).a =
                                                *(&raw mut q as *mut V).offset(j as isize);
                                            (*temp.offset({
                                                let place = &raw mut m;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize))
                                            .b = *(&raw mut q as *mut V).offset((j + 1) as isize);
                                        }
                                        j += 1;
                                    }
                                }
                            } else {
                                if (*nr) >= 24 {
                                    free(temp as *mut c_void);
                                    return n;
                                }
                                let x: *mut Extension = out.offset({
                                    let place = nr;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize);
                                (*x) = Extension {
                                    run: (resize(
                                        null_mut::<c_void>(),
                                        ((cnt as usize) * size_of::<Border>()),
                                    ) as *mut Border),
                                    n: cnt,
                                    keep: strcmp(mode, c"existing".as_ptr().cast_mut()) == 0,
                                };
                                {
                                    let mut j: i32 = 0;
                                    while j < cnt {
                                        (*(*x).run.offset(j as isize)) =
                                            *ring.offset(((i + j) % n) as isize);
                                        j += 1;
                                    }
                                }
                                (*temp.offset(m as isize)) = before;
                                (*temp.offset(m as isize)).a = before.b;
                                (*temp.offset({
                                    let place = &raw mut m;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize))
                                .b = after.a;
                            }
                            {
                                let mut j: i32 = cnt;
                                while j < n {
                                    (*temp.offset({
                                        let place = &raw mut m;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = *ring.offset(((i + j) % n) as isize);
                                    j += 1;
                                }
                            }
                            memcpy(
                                ring as *mut c_void,
                                temp as *mut c_void,
                                (size_of::<Border>() * (m as usize)),
                            );
                            free(temp as *mut c_void);
                            n = clean_loop(ring, m, null_mut::<Json>());
                            found = true;
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
                if !found {
                    break 'cycle1;
                }
            }
            guard += 1;
        }
    }
    return n;
}

unsafe fn extend_plane(d: *mut Draft, x: Extension, start: i32) -> bool {
    let a: V = (*x.run.offset(0isize)).a;
    let b: V = (*x.run.offset((x.n - 1) as isize)).b;
    let dir: V = unit(sub(b, a));
    let u: V = perp(dir);
    let probe: V = add(center_of(a, b), u);
    let mut target: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = start;
        'cycle1: while i < count((*d).out) {
            {
                let r: *mut Json = at((*d).out, i);
                if dot(pt(r, c"up".as_ptr().cast_mut()), u) > 0.999f64
                    && (in_outline(get(r, c"outline".as_ptr().cast_mut()), probe) as i32) != 0
                {
                    target = r;
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if target.is_null() {
        return false;
    }
    let clip: *mut Json = ensure(target, c"clipWalls".as_ptr().cast_mut(), ARRAY);
    {
        let mut i: i32 = 0;
        while i < x.n {
            {
                let name: *mut i8 = id((*x.run.offset(i as isize)).wall);
                let mut seen: bool = false;
                {
                    let mut j: i32 = 0;
                    while j < count(clip) {
                        if strcmp(str(at(clip, j)), name) == 0 {
                            seen = true;
                        }
                        j += 1;
                    }
                }
                if !seen && (*name as i32) != 0 {
                    push(clip, string_value(name));
                }
            }
            i += 1;
        }
    }
    if x.keep {
        return true;
    }
    let ring: *mut Json = get(target, c"outline".as_ptr().cast_mut());
    let mid: V = center_of(a, b);
    let mut best: f64 = 1e+30f64;
    let mut edge: i32 = -1i32;
    {
        let mut j: i32 = 0;
        'cycle4: while j < count(ring) {
            {
                let p: V = xy(at(ring, j));
                let q: V = xy(at(ring, (j + 1) % count(ring)));
                if dot(unit(sub(q, p)), dir) < 0.9999f64 {
                    {
                        j += 1;
                        continue 'cycle4;
                    }
                }
                let dx: f64 = dist(closest(mid, p, q), mid);
                if dx < best {
                    best = dx;
                    edge = j;
                }
            }
            j += 1;
        }
    }
    if edge < 0 {
        return false;
    }
    let first: V = xy(at(ring, edge));
    let last: V = xy(at(ring, (edge + 1) % count(ring)));
    let mut prev: V = first;
    let mut direction: V = dir;
    let result: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i <= edge {
            push(result, copy(at(ring, i)));
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j <= x.n {
            {
                let mut line: V = first;
                let mut next: V = dir;
                let mut corner: V = zeroed::<V>();
                if j < x.n {
                    let e: Border = *x.run.offset(j as isize);
                    next = edge_dir(e);
                    line = sub(
                        e.a,
                        mul(
                            perp(next),
                            build_edge(e, (*d).level, (*d).s, false).overhang,
                        ),
                    );
                }
                if !line_cross(prev, direction, line, next, &raw mut corner)
                    || dist(corner, a) > 1000000.0f64
                    || (j == 0 && dot(sub(corner, first), dir) < (-0.01f64))
                    || (j == x.n && dot(sub(corner, last), dir) > 0.01f64)
                {
                    drop(result);
                    return false;
                }
                push(result, point(rounded_point(corner)));
                prev = line;
                direction = next;
            }
            j += 1;
        }
    }
    {
        let mut i: i32 = edge + 1;
        while i < count(ring) {
            push(result, copy(at(ring, i)));
            i += 1;
        }
    }
    if !normalize_outline(result) {
        drop(result);
        return false;
    }
    put(target, c"outline".as_ptr().cast_mut(), result);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Seam {
    pub a: V,
    pub b: V,
    pub lo: V,
    pub hi: V,
    pub owner: i32,
    pub group: i32,
    pub reverse: bool,
    pub internal: bool,
}
unsafe fn roof_point_order(a: V, b: V) -> i32 {
    return (if a.x != b.x {
        (((a.x > b.x) as i32) - ((a.x < b.x) as i32))
    } else {
        (((a.y > b.y) as i32) - ((a.y < b.y) as i32))
    });
}

unsafe extern "C" fn by_seam(p: *mut c_void, q: *mut c_void) -> i32 {
    let a: *mut Seam = p as *mut Seam;
    let b: *mut Seam = q as *mut Seam;
    let c: i32 = roof_point_order((*a).lo, (*b).lo);
    return if c != 0 {
        c
    } else {
        roof_point_order((*a).hi, (*b).hi)
    };
}

unsafe extern "C" fn by_group(p: *mut c_void, q: *mut c_void) -> i32 {
    let a: *mut Seam = p as *mut Seam;
    let b: *mut Seam = q as *mut Seam;
    return (*a).group - (*b).group;
}

unsafe fn primary_plane(groups: *mut i32, mut i: i32) -> i32 {
    while i != (*groups.offset(i as isize)) {
        (*groups.offset(i as isize)) = *groups.offset(*groups.offset(i as isize) as isize);
        i = *groups.offset(i as isize);
    }
    return i;
}

unsafe fn same_surface(a: *mut Json, b: *mut Json) -> bool {
    if fabs(num(a, c"pitch".as_ptr().cast_mut()) - num(b, c"pitch".as_ptr().cast_mut())) > 1e-06f64
    {
        return false;
    }
    if num(a, c"pitch".as_ptr().cast_mut()) < 1e-06f64 {
        return fabs(
            num(a, c"baseHeight".as_ptr().cast_mut()) - num(b, c"baseHeight".as_ptr().cast_mut()),
        ) < 0.001f64;
    }
    return dot(
        pt(a, c"up".as_ptr().cast_mut()),
        pt(b, c"up".as_ptr().cast_mut()),
    ) > 1.0f64 - 1e-09f64
        && fabs(
            roof_z(a, pt(b, c"baseA".as_ptr().cast_mut()))
                - num(b, c"baseHeight".as_ptr().cast_mut()),
        ) < 0.001f64;
}

unsafe fn seam_point(p: V) -> V {
    return v(
        floor(p.x * 100.0f64 + 0.5f64),
        floor(p.y * 100.0f64 + 0.5f64),
    );
}

unsafe fn merge_slopes(out: *mut Json, start: i32) {
    let end: i32 = count(out);
    let n: i32 = end - start;
    let mut total: i32 = 0;
    if n < 2 {
        return;
    }
    {
        let mut i: i32 = start;
        while i < end {
            total += count(get(at(out, i), c"outline".as_ptr().cast_mut()));
            i += 1;
        }
    }
    if total <= 0 || total > 65536 {
        return;
    }
    let groups: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    let edges: *mut Seam =
        (resize(null_mut::<c_void>(), ((total as usize) * size_of::<Seam>())) as *mut Seam);
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*groups.offset(i as isize)) = i;
                let ring: *mut Json = get(at(out, start + i), c"outline".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        {
                            let a: V = xy(at(ring, j));
                            let b: V = xy(at(ring, (j + 1) % count(ring)));
                            let x: V = seam_point(a);
                            let y: V = seam_point(b);
                            let reverse: bool = roof_point_order(x, y) > 0;
                            (*edges.offset({
                                let place = &raw mut used;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Seam {
                                a: a,
                                b: b,
                                lo: if (reverse as i32) != 0 { y } else { x },
                                hi: if (reverse as i32) != 0 { x } else { y },
                                owner: i,
                                group: i,
                                reverse: reverse,
                                internal: false,
                            };
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    qsort(
        edges as *mut c_void,
        total as usize,
        size_of::<Seam>(),
        by_seam as *mut c_void,
    );
    let mut joins: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < total {
            let mut j: i32 = i + 1;
            while (j < total
                && by_seam(
                    edges.offset(i as isize) as *mut c_void,
                    edges.offset(j as isize) as *mut c_void,
                ) == 0)
            {
                j += 1;
            }
            if j - i == 2
                && ((*edges.offset(i as isize)).reverse as i32)
                    != ((*edges.offset((i + 1) as isize)).reverse as i32)
            {
                let a: i32 = (*edges.offset(i as isize)).owner;
                let b: i32 = (*edges.offset((i + 1) as isize)).owner;
                if a != b && (same_surface(at(out, start + a), at(out, start + b)) as i32) != 0 {
                    let x: i32 = primary_plane(groups, a);
                    let y: i32 = primary_plane(groups, b);
                    if x != y {
                        if strcmp(id(at(out, start + x)), id(at(out, start + y))) < 0 {
                            (*groups.offset(y as isize)) = x;
                        } else {
                            (*groups.offset(x as isize)) = y;
                        }
                        joins += 1;
                    }
                    (*edges.offset(i as isize)).internal = {
                        let value = true;
                        (*edges.offset((i + 1) as isize)).internal = value;
                        value
                    };
                }
            }
            i = j;
        }
    }
    if joins != 0 {
        {
            let mut i: i32 = 0;
            while i < total {
                (*edges.offset(i as isize)).group =
                    primary_plane(groups, (*edges.offset(i as isize)).owner);
                i += 1;
            }
        }
        qsort(
            edges as *mut c_void,
            total as usize,
            size_of::<Seam>(),
            by_group as *mut c_void,
        );
        let loops: *mut Boundary =
            (resize(null_mut::<c_void>(), size_of::<Boundary>()) as *mut Boundary);
        let chain: *mut Border = (resize(
            null_mut::<c_void>(),
            ((ROOF_EDGES as usize) * size_of::<Border>()),
        ) as *mut Border);
        let points: *mut V = (resize(
            null_mut::<c_void>(),
            ((ROOF_EDGES as usize) * size_of::<V>()),
        ) as *mut V);
        {
            let mut i: i32 = 0;
            while i < total {
                let group: i32 = (*edges.offset(i as isize)).group;
                let mut j: i32 = i;
                (*loops).n = 0;
                (*loops).overflow = false;
                let mut joined: bool = false;
                while (j < total && (*edges.offset(j as isize)).group == group) {
                    let edge: Seam = *edges.offset({
                        let place = &raw mut j;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize);
                    if edge.internal {
                        joined = true;
                    } else {
                        add_edge(
                            loops,
                            Border {
                                a: edge.a,
                                b: edge.b,
                                ..zeroed()
                            },
                        );
                    }
                }
                if ((joined as i32) != 0
                    && !(*loops).overflow
                    && (*loops).n >= 3
                    && (*loops).n <= ROOF_EDGES
                    && next_loop(loops, 0, chain) == (*loops).n)
                {
                    {
                        let mut k: i32 = 0;
                        while k < (*loops).n {
                            (*points.offset(k as isize)) = (*chain.offset(k as isize)).a;
                            k += 1;
                        }
                    }
                    let size: i32 = simplify(points, (*loops).n);
                    if size >= 3 && ring_area(points, size) > 0.0f64 {
                        let ring: *mut Json = node(ARRAY);
                        {
                            let mut k: i32 = 0;
                            while k < size {
                                push(ring, point(*points.offset(k as isize)));
                                k += 1;
                            }
                        }
                        if normalize_outline(ring) {
                            put(at(out, start + group), c"outline".as_ptr().cast_mut(), ring);
                            {
                                let mut k: i32 = i;
                                while k < j {
                                    if (*edges.offset(k as isize)).owner != group {
                                        (*groups
                                            .offset((*edges.offset(k as isize)).owner as isize)) =
                                            -1i32;
                                    }
                                    k += 1;
                                }
                            }
                        } else {
                            drop(ring);
                        }
                    }
                }
                i = j;
            }
        }
        {
            let mut i: i32 = n - 1;
            while i >= 0 {
                if ((*groups.offset(i as isize)) < 0) {
                    remove_at(out, start + i);
                }
                i -= 1;
            }
        }
        free(points as *mut c_void);
        free(chain as *mut c_void);
        free(loops as *mut c_void);
    }
    free(edges as *mut c_void);
    free(groups as *mut c_void);
}

unsafe fn generate_region(
    d: *mut Draft,
    ordered: *mut Border,
    rings: *mut RegionRing,
    nr: i32,
    k: i32,
    plain: bool,
) -> bool {
    (*d).n = 0;
    let mut moving: i32 = 0;
    let mut flat: bool = true;
    {
        let mut j: i32 = 0;
        'cycle1: while j < nr {
            {
                if j != k && (*rings.offset(j as isize)).parent != k {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let start: i32 = (*d).n;
                if start + (*rings.offset(j as isize)).n > ROOF_EDGES {
                    return false;
                }
                {
                    let mut t: i32 = 0;
                    while (t < (*rings.offset(j as isize)).n) {
                        {
                            let mut edge: RoofEdge = build_edge(
                                *ordered.offset(((*rings.offset(j as isize)).start + t) as isize),
                                (*d).level,
                                (*d).s,
                                plain,
                            );
                            edge.next = if t + 1 == (*rings.offset(j as isize)).n {
                                start
                            } else {
                                ((*d).n + 1)
                            };
                            (*(*d).edges.offset({
                                let place = &raw mut (*d).n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = edge;
                            if !edge.fixed {
                                moving += 1;
                                if edge.pitch > 0.01f64 || edge.change > 0.0f64 {
                                    flat = false;
                                }
                            }
                        }
                        t += 1;
                    }
                }
            }
            j += 1;
        }
    }
    if moving == 0 {
        return true;
    }
    let first: i32 = count((*d).out);
    let ok: bool = (if (flat as i32) != 0 {
        (flat_region(d) as i32)
    } else {
        (roof_skeleton(
            (*d).edges,
            (*d).n,
            make_face as *mut c_void,
            d as *mut c_void,
        ) as i32)
    }) != 0;
    if (ok as i32) != 0 && !flat {
        merge_slopes((*d).out, first);
    }
    if (ok as i32) != 0 && !flat && !plain {
        make_returns(d, (*rings.offset(k as isize)).n);
    }
    return ok;
}

unsafe fn build_level_roofs(
    p: *mut Json,
    l: *mut Json,
    above: *mut Json,
    out: *mut Json,
    style: *mut i8,
    fallback: *mut bool,
) -> bool {
    let all: *mut Boundary = (calloc(2usize, size_of::<Boundary>()) as *mut Boundary);
    if all.is_null() {
        return false;
    }
    let result: *mut Boundary = all.offset(1isize);
    let mut ok: bool = footprint_borders(p, l, false, all);
    if ok {
        gable_bumps(p, l, all);
    }
    if !ok || !footprint_borders(p, above, true, all) || !difference(all, result) {
        free(all as *mut c_void);
        return false;
    }
    let s: *mut Json = settings(p);
    let rings: *mut RegionRing = (resize(
        null_mut::<c_void>(),
        (size_of::<RegionRing>() * (ROOF_EDGES as usize)),
    ) as *mut RegionRing);
    let ordered: *mut Border = (resize(
        null_mut::<c_void>(),
        (size_of::<Border>() * (ROOF_EDGES as usize) * 2usize),
    ) as *mut Border);
    let buf: *mut Border = (resize(
        null_mut::<c_void>(),
        (size_of::<Border>() * (ROOF_EDGES as usize)),
    ) as *mut Border);
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (size_of::<V>() * (ROOF_EDGES as usize)),
    ) as *mut V);
    let mut nr: i32 = 0;
    let mut total: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*result).n {
            {
                if (*(&raw mut (*result).edge as *mut Border).offset(i as isize)).used {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut n: i32 = next_loop(result, i, buf);
                if n < 3 || nr >= ROOF_EDGES {
                    ok = false;
                    break 'cycle1;
                }
                n = clean_loop(buf, n, s);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        (*q.offset(j as isize)) = (*buf.offset(j as isize)).a;
                        j += 1;
                    }
                }
                let area: f64 = ring_area(q, n);
                if fabs(area) < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if area > 0.0f64 {
                    set_style(buf, n, style, s, all);
                }
                (*rings.offset({
                    let place = &raw mut nr;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = RegionRing {
                    start: total,
                    n: n,
                    parent: -1i32,
                    area: area,
                };
                memcpy(
                    ordered.offset(total as isize) as *mut c_void,
                    buf as *mut c_void,
                    ((n as usize) * size_of::<Border>()),
                );
                total += n;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < nr {
            {
                if (*rings.offset(i as isize)).area >= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut best: f64 = 1e+30f64;
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < nr {
                        {
                            let o: RegionRing = *rings.offset(j as isize);
                            if o.area <= 0.0f64 || o.area >= best {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            {
                                let mut k: i32 = 0;
                                while k < o.n {
                                    (*q.offset(k as isize)) =
                                        (*ordered.offset((o.start + k) as isize)).a;
                                    k += 1;
                                }
                            }
                            if inside(
                                (*ordered.offset((*rings.offset(i as isize)).start as isize)).a,
                                q,
                                o.n,
                            ) {
                                (*rings.offset(i as isize)).parent = j;
                                best = o.area;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut d: Draft = Draft {
        level: l,
        s: s,
        out: out,
        edges: (resize(
            null_mut::<c_void>(),
            (size_of::<RoofEdge>() * (ROOF_EDGES as usize)),
        ) as *mut RoofEdge),
        n: 0,
    };
    {
        let mut i: i32 = 0;
        'cycle6: while (i < nr && (ok as i32) != 0) {
            {
                if ((*rings.offset(i as isize)).area <= 0.0f64) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let before: i32 = count(out);
                let mut ext: [Extension; 24] = [zeroed::<Extension>(); 24];
                let mut ne: i32 = 0;
                let start: i32 = (*rings.offset(i as isize)).start;
                let n: i32 = (*rings.offset(i as isize)).n;
                memcpy(
                    buf as *mut c_void,
                    ordered.offset(start as isize) as *mut c_void,
                    ((n as usize) * size_of::<Border>()),
                );
                (*rings.offset(i as isize)).n = collapse_bays(
                    ordered.offset(start as isize),
                    n,
                    &raw mut ext as *mut Extension,
                    &raw mut ne,
                );
                ok = generate_region(&raw mut d, ordered, rings, nr, i, false);
                {
                    let mut t: i32 = 0;
                    while t < ne {
                        {
                            if ok {
                                ok = extend_plane(
                                    &raw mut d,
                                    *(&raw mut ext as *mut Extension).offset(t as isize),
                                    before,
                                );
                            }
                            free(
                                (*(&raw mut ext as *mut Extension).offset(t as isize)).run
                                    as *mut c_void,
                            );
                        }
                        t += 1;
                    }
                }
                (*rings.offset(i as isize)).n = n;
                memcpy(
                    ordered.offset(start as isize) as *mut c_void,
                    buf as *mut c_void,
                    ((n as usize) * size_of::<Border>()),
                );
                if !ok {
                    while count(out) > before {
                        remove_at(out, count(out) - 1);
                    }
                    if !fallback.is_null() {
                        (*fallback) = true;
                    }
                    ok = generate_region(&raw mut d, ordered, rings, nr, i, true);
                }
            }
            i += 1;
        }
    }
    free(d.edges as *mut c_void);
    free(q as *mut c_void);
    free(ordered as *mut c_void);
    free(rings as *mut c_void);
    free(buf as *mut c_void);
    free(all as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn roof_at(
    p: *mut Json,
    level: *mut i8,
    at0: V,
    preferred: *mut i8,
) -> *mut Json {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut result: *mut Json = null_mut::<Json>();
    let mut height: f64 = -1e+30f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), level)
                    || !get(o, c"dormerId".as_ptr().cast_mut()).is_null()
                    || !get(o, c"returnOf".as_ptr().cast_mut()).is_null()
                    || !in_outline(get(o, c"outline".as_ptr().cast_mut()), at0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !preferred.is_null() && strcmp(id(o), preferred) == 0 {
                    return o;
                }
                let h: f64 = roof_z(o, at0);
                if h > height {
                    height = h;
                    result = o;
                }
            }
            i += 1;
        }
    }
    return result;
}

unsafe fn same_plane(a: *mut Json, b: *mut Json) -> bool {
    if !is(
        a,
        c"levelId".as_ptr().cast_mut(),
        text(b, c"levelId".as_ptr().cast_mut()),
    ) || fabs(num(a, c"pitch".as_ptr().cast_mut()) - num(b, c"pitch".as_ptr().cast_mut()))
        > 1e-06f64
        || fabs(
            num(a, c"baseHeight".as_ptr().cast_mut()) - num(b, c"baseHeight".as_ptr().cast_mut()),
        ) > 0.01f64
        || dist(
            pt(a, c"up".as_ptr().cast_mut()),
            pt(b, c"up".as_ptr().cast_mut()),
        ) > 1e-06f64
    {
        return false;
    }
    let ring: *mut Json = get(a, c"outline".as_ptr().cast_mut());
    let other: *mut Json = get(b, c"outline".as_ptr().cast_mut());
    let n: i32 = count(ring);
    if n != count(other) {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut j: i32 = 0;
                while j < n && dist(xy(at(ring, j)), xy(at(other, (i + j) % n))) < 0.01f64 {
                    j += 1;
                }
                if j == n {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn retained(s: *mut Json, r: *mut Json) -> bool {
    return !flag(r, c"auto".as_ptr().cast_mut())
        && (!get(r, c"dormerId".as_ptr().cast_mut()).is_null()
            || (option(
                s,
                if (flag(r, c"edited".as_ptr().cast_mut()) as i32) != 0 {
                    c"roofRetainEdited".as_ptr().cast_mut()
                } else {
                    c"roofRetainManual".as_ptr().cast_mut()
                },
                true,
            ) as i32)
                != 0);
}

unsafe fn masked(s: *mut Json, r: *mut Json, planes: *mut Json) -> bool {
    let ring: *mut Json = get(r, c"outline".as_ptr().cast_mut());
    let mut center: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            center = add(center, xy(at(ring, i)));
            i += 1;
        }
    }
    center = mul(center, 1.0f64 / fmax(1.0f64, count(ring) as f64));
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !retained(s, o)
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(r, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if strcmp(id(o), id(r)) == 0 {
                    return true;
                }
                if fabs(num(o, c"pitch".as_ptr().cast_mut()) - num(r, c"pitch".as_ptr().cast_mut()))
                    > 1e-06f64
                    || dist(
                        pt(o, c"up".as_ptr().cast_mut()),
                        pt(r, c"up".as_ptr().cast_mut()),
                    ) > 0.0001f64
                    || fabs(roof_z(o, center) - roof_z(r, center)) > 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if in_outline(get(o, c"outline".as_ptr().cast_mut()), center) {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn rebuild_roofs(p: *mut Json, style: *mut i8, fallback: *mut bool) -> bool {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let out: *mut Json = node(ARRAY);
    let s: *mut Json = settings(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if !fallback.is_null() {
        (*fallback) = false;
    }
    let mut last: i32 = count(levels) - 1;
    if flag(s, c"roofIgnoreTopFloor".as_ptr().cast_mut()) {
        let mut top: i32 = -1i32;
        {
            let mut i: i32 = last;
            'cycle1: while i >= 0 {
                {
                    let l: *mut Json = at(levels, i);
                    if !is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut()) {
                        {
                            i -= 1;
                            continue 'cycle1;
                        }
                    }
                    let mut f: Faces = detect(p, id(l));
                    let built: bool = f.n > 0;
                    free_faces(&raw mut f);
                    if built {
                        if top >= 0 {
                            last = top - 1;
                            break 'cycle1;
                        }
                        top = i;
                    }
                }
                i -= 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i <= last {
            {
                let l: *mut Json = at(levels, i);
                if is(
                    l,
                    c"kind".as_ptr().cast_mut(),
                    c"basement".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if !build_level_roofs(
                    p,
                    l,
                    if i == last {
                        null_mut::<Json>()
                    } else {
                        at(levels, i + 1)
                    },
                    out,
                    style,
                    fallback,
                ) {
                    drop(out);
                    return false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = count(out) - 1;
        'cycle3: while i >= 0 {
            {
                let o: *mut Json = at(out, i);
                if masked(s, o, planes) {
                    remove_at(out, i);
                    {
                        i -= 1;
                        continue 'cycle3;
                    }
                }
                if find_id(planes, id(o)).is_null() {
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < count(planes) {
                            {
                                let r: *mut Json = at(planes, j);
                                if (flag(r, c"auto".as_ptr().cast_mut()) as i32) != 0
                                    && find_id(out, id(r)).is_null()
                                    && (same_plane(o, r) as i32) != 0
                                {
                                    setstr(o, c"id".as_ptr().cast_mut(), id(r));
                                    break 'cycle4;
                                }
                            }
                            j += 1;
                        }
                    }
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(planes) - 1;
        'cycle5: while i >= 0 {
            {
                let r: *mut Json = at(planes, i);
                if retained(s, r) {
                    {
                        i -= 1;
                        continue 'cycle5;
                    }
                }
                let draft: *mut Json = find_id(out, id(r));
                if draft.is_null() {
                    erase(p, r);
                    {
                        i -= 1;
                        continue 'cycle5;
                    }
                }
                let mut generated: [*mut i8; 3] = [
                    c"clipWalls".as_ptr().cast_mut(),
                    c"cutouts".as_ptr().cast_mut(),
                    c"returnOf".as_ptr().cast_mut(),
                ];
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                        if get(
                            draft,
                            *(&raw mut generated as *mut *mut i8).offset(j as isize),
                        )
                        .is_null()
                        {
                            unset(r, *(&raw mut generated as *mut *mut i8).offset(j as isize));
                        }
                        j += 1;
                    }
                }
                merge_fields(r, draft);
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(out) {
            if find_id(planes, id(at(out, i))).is_null() {
                push(planes, copy(at(out, i)));
            }
            i += 1;
        }
    }
    drop(out);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn mark_plane(p: *mut Json, r: *mut Json) {
    if flag(r, c"auto".as_ptr().cast_mut()) {
        setbool(r, c"auto".as_ptr().cast_mut(), false);
        setbool(r, c"edited".as_ptr().cast_mut(), true);
        setbool(settings(p), c"autoRoof".as_ptr().cast_mut(), false);
    }
}

#[no_mangle]
pub unsafe extern "C" fn roof_update(p: *mut Json) -> bool {
    if ((flag(settings(p), c"autoRoof".as_ptr().cast_mut()) as i32) != 0
        && !rebuild_roofs(p, null_mut::<i8>(), null_mut::<bool>()))
    {
        return false;
    }
    return refresh_children(p);
}

unsafe fn plane_runs(o: *mut Json, lo: *mut f64, hi: *mut f64) {
    let ring: *mut Json = get(o, c"outline".as_ptr().cast_mut());
    let u: V = pt(o, c"up".as_ptr().cast_mut());
    let a: V = pt(o, c"baseA".as_ptr().cast_mut());
    (*lo) = f64::INFINITY;
    (*hi) = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let t: f64 = dot(sub(xy(at(ring, i)), a), u);
                (*lo) = fmin(*lo, t);
                (*hi) = fmax(*hi, t);
            }
            i += 1;
        }
    }
    if count(ring) == 0 {
        (*lo) = {
            let value = 0.0f64;
            (*hi) = value;
            value
        };
    }
}

unsafe fn target_run(key: *mut i8, lo: f64, hi: f64) -> f64 {
    return if strcmp(key, c"fascia".as_ptr().cast_mut()) == 0 {
        lo
    } else {
        (if strcmp(key, c"ridge".as_ptr().cast_mut()) == 0 {
            hi
        } else {
            0.0f64
        })
    };
}

#[no_mangle]
pub unsafe extern "C" fn change_plane(
    o: *mut Json,
    key: *mut i8,
    value: f64,
    lock: *mut i8,
) -> bool {
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    plane_runs(o, &raw mut lo, &raw mut hi);
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0)
        || count(get(o, c"outline".as_ptr().cast_mut())) < 3)
    {
        return false;
    }
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    let base: f64 = num(o, c"baseHeight".as_ptr().cast_mut());
    let pivot: f64 = target_run(lock, lo, hi);
    let run: f64 = target_run(key, lo, hi);
    let fixed: f64 = base + (pitch * pivot) / 12.0f64;
    let old: f64 = base + (pitch * run) / 12.0f64;
    if strcmp(key, c"overhang".as_ptr().cast_mut()) == 0 {
        let ring: *mut Json = copy(get(o, c"outline".as_ptr().cast_mut()));
        let u: V = pt(o, c"up".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(ring) {
                {
                    let q: V = xy(at(ring, i));
                    if fabs(dot(sub(q, pt(o, c"baseA".as_ptr().cast_mut())), u) - lo) < 0.05f64 {
                        setxy(
                            at(ring, i),
                            rounded_point(add(q, mul(u, (-fmax(0.0f64, value)) - lo))),
                        );
                    }
                }
                i += 1;
            }
        }
        if !normalize_outline(ring) {
            drop(ring);
            return false;
        }
        put(o, c"outline".as_ptr().cast_mut(), ring);
        return true;
    }
    let mut next: f64 = pitch;
    if strcmp(key, c"pitch".as_ptr().cast_mut()) == 0 {
        next = value;
    } else if strcmp(lock, c"pitch".as_ptr().cast_mut()) == 0
        || strcmp(key, lock) == 0
        || fabs(run - pivot) < 0.5f64
    {
        setnum(o, c"baseHeight".as_ptr().cast_mut(), (base + value) - old);
        return true;
    } else {
        next = (12.0f64 * (value - fixed)) / (run - pivot);
    }
    if (next < 0.0f64 || next > 120.0f64 || !(fpclassify(2, 1, -1i32, -2i32, 0, next as f64) <= 0))
    {
        return false;
    }
    setnum(
        o,
        c"thickness".as_ptr().cast_mut(),
        (num(o, c"thickness".as_ptr().cast_mut()) * hypot(1.0f64, next / 12.0f64))
            / hypot(1.0f64, pitch / 12.0f64),
    );
    setnum(o, c"pitch".as_ptr().cast_mut(), next);
    setnum(
        o,
        c"baseHeight".as_ptr().cast_mut(),
        fixed - (next * pivot) / 12.0f64,
    );
    return true;
}

unsafe fn joined_ring(plane: *mut Json, pos: V, p: V, d: V) -> *mut Json {
    let ring: *mut Json = get(plane, c"outline".as_ptr().cast_mut());
    let n: i32 = count(ring);
    if n < 3 || n > 2048 {
        return null_mut::<Json>();
    }
    let mut best: f64 = f64::INFINITY;
    let mut k: i32 = 0;
    let q: *mut V = (resize(null_mut::<c_void>(), (size_of::<V>() * (n as usize))) as *mut V);
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            (*q.offset(i as isize)) = xy(at(ring, i));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let dx: f64 = dist(
                    pos,
                    closest(
                        pos,
                        *q.offset(i as isize),
                        *q.offset(((i + 1) % n) as isize),
                    ),
                );
                if dx < best {
                    k = i;
                    best = dx;
                }
            }
            i += 1;
        }
    }
    let before: f64 = ring_area(q, n);
    let a: V = *q.offset((((k + n) - 1) % n) as isize);
    let b: V = *q.offset(((k + 2) % n) as isize);
    let mut x: V = zeroed::<V>();
    let mut y: V = zeroed::<V>();
    let mut result: *mut Json = null_mut::<Json>();
    if (line_cross(a, sub(*q.offset(k as isize), a), p, d, &raw mut x) as i32) != 0
        && (line_cross(
            b,
            sub(*q.offset(((k + 1) % n) as isize), b),
            p,
            d,
            &raw mut y,
        ) as i32)
            != 0
        && dist(x, y) >= 1.0f64
    {
        (*q.offset(k as isize)) = rounded_point(x);
        (*q.offset(((k + 1) % n) as isize)) = rounded_point(y);
        let area: f64 = ring_area(q, n);
        if area * before > 0.0f64 && fabs(area) >= 8.0f64 && fabs(area) <= fabs(before) * 50.0f64 {
            result = node(ARRAY);
            {
                let mut i: i32 = 0;
                while i < n {
                    push(result, point(*q.offset(i as isize)));
                    i += 1;
                }
            }
            if !normalize_outline(result) {
                drop(result);
                result = null_mut::<Json>();
            }
        }
    }
    free(q as *mut c_void);
    return result;
}

unsafe fn meet_planes(a: *mut Json, b: *mut Json, first: V, second: *mut V) -> bool {
    if a.is_null()
        || b.is_null()
        || a == b
        || !is(
            b,
            c"levelId".as_ptr().cast_mut(),
            text(a, c"levelId".as_ptr().cast_mut()),
        )
    {
        return false;
    }
    let n: V = sub(
        mul(
            pt(a, c"up".as_ptr().cast_mut()),
            num(a, c"pitch".as_ptr().cast_mut()) / 12.0f64,
        ),
        mul(
            pt(b, c"up".as_ptr().cast_mut()),
            num(b, c"pitch".as_ptr().cast_mut()) / 12.0f64,
        ),
    );
    if dot(n, n) < 1e-10f64 {
        return false;
    }
    let p: V = mul(
        n,
        (roof_z(b, v(0.0f64, 0.0f64)) - roof_z(a, v(0.0f64, 0.0f64))) / dot(n, n),
    );
    let d: V = perp(unit(n));
    let left: *mut Json = joined_ring(a, first, p, d);
    let right: *mut Json = if !second.is_null() {
        joined_ring(b, *second, p, d)
    } else {
        null_mut::<Json>()
    };
    if left.is_null() || (!second.is_null() && right.is_null()) {
        drop(left);
        drop(right);
        return false;
    }
    put(a, c"outline".as_ptr().cast_mut(), left);
    if !right.is_null() {
        put(b, c"outline".as_ptr().cast_mut(), right);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn join_roofs(a: *mut Json, b: *mut Json, first: V, mut second: V) -> bool {
    return meet_planes(a, b, first, &raw mut second);
}

#[no_mangle]
pub unsafe extern "C" fn sky_outline(o: *mut Json, r: *mut Json, q: *mut V) -> i32 {
    let u: V = if !r.is_null() {
        unit(pt(r, c"up".as_ptr().cast_mut()))
    } else {
        v(0.0f64, 1.0f64)
    };
    let center: V = pt(o, c"center".as_ptr().cast_mut());
    let width: f64 = number(o, c"width".as_ptr().cast_mut(), 24.0f64);
    let height: f64 = (if (is(
        o,
        c"shape".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        width
    } else {
        number(o, c"length".as_ptr().cast_mut(), 24.0f64)
    }) / hypot(1.0f64, num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64);
    if (is(
        o,
        c"shape".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(o, c"shape".as_ptr().cast_mut(), c"oval".as_ptr().cast_mut()) as i32) != 0
    {
        {
            let mut i: i32 = 0;
            while i < 24 {
                {
                    let a: f64 = (2.0f64 * 3.141592653589793f64 * (i as f64)) / 24.0f64;
                    (*q.offset(i as isize)) = add(
                        center,
                        sub(
                            mul(u, sin(a) * height * 0.5f64),
                            mul(perp(u), cos(a) * width * 0.5f64),
                        ),
                    );
                }
                i += 1;
            }
        }
        return 24;
    }
    footprint(center, atan2(-u.x, u.y), width, height, q);
    return 4;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct DormerFrame {
    pub origin: V,
    pub axis: V,
    pub up: V,
    pub hw: f64,
    pub settings: *mut Json,
    pub dm: *mut Json,
    pub host: *mut Json,
    pub planes: *mut Json,
}
unsafe fn dormer_point(f: *mut DormerFrame, x: f64, y: f64) -> V {
    return rounded_point(add((*f).origin, add(mul((*f).axis, x), mul((*f).up, y))));
}

unsafe fn dormer_plane(
    f: *mut DormerFrame,
    local: *mut V,
    n: i32,
    baseline: f64,
    h: f64,
    pitch: f64,
    front: bool,
) {
    {
        let mut sign: i32 = 1;
        'cycle1: while sign >= (if (front as i32) != 0 { 1 } else { (-1i32) }) {
            {
                let poly: *mut Json = node(ARRAY);
                {
                    let mut i: i32 = 0;
                    while i < n {
                        push(
                            poly,
                            point(dormer_point(
                                f,
                                (*local.offset(i as isize)).x * (sign as f64),
                                (*local.offset(i as isize)).y,
                            )),
                        );
                        i += 1;
                    }
                }
                if !normalize_outline(poly) {
                    drop(poly);
                    {
                        sign -= 2;
                        continue 'cycle1;
                    }
                }
                let a: V = if (front as i32) != 0 {
                    dormer_point(f, -(*f).hw, baseline)
                } else {
                    dormer_point(f, baseline * (sign as f64), 0.0f64)
                };
                let b: V = if (front as i32) != 0 {
                    dormer_point(f, (*f).hw, baseline)
                } else {
                    dormer_point(f, baseline * (sign as f64), 12.0f64)
                };
                let u: V = if (front as i32) != 0 {
                    (*f).up
                } else {
                    mul((*f).axis, sign as f64)
                };
                let r: *mut Json = roof_data(
                    (*f).settings,
                    text((*f).dm, c"levelId".as_ptr().cast_mut()),
                    a,
                    b,
                    u,
                    h,
                    pitch,
                    poly,
                );
                setstr(
                    r,
                    c"material".as_ptr().cast_mut(),
                    text((*f).host, c"material".as_ptr().cast_mut()),
                );
                setstr(r, c"dormerId".as_ptr().cast_mut(), id((*f).dm));
                let mut key: [i8; 512] = [0; 512];
                format_utf8!(
                    ((&raw mut key) as *mut i8),
                    size_of::<[i8; 512]>(),
                    c"%.450s_r%d".as_ptr().cast_mut(),
                    id((*f).dm),
                    (count((*f).planes) + 1)
                );
                setstr(r, c"id".as_ptr().cast_mut(), &raw mut key as *mut i8);
                push((*f).planes, r);
            }
            sign -= 2;
        }
    }
}

unsafe fn dormer_profile(
    q: *mut V,
    kind: *mut i8,
    hw: f64,
    eave: f64,
    pitch: f64,
    upper: f64,
    inset: f64,
) -> i32 {
    let k: f64 = pitch / 12.0f64;
    let mut n: i32 = 0;
    if eave > 0.0001f64 {
        (*q.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = v((-hw) - eave, (-k) * eave);
    }
    if strcmp(kind, c"barrel".as_ptr().cast_mut()) == 0 {
        let angle: f64 = atan(k);
        let r: f64 = hw / sin(angle);
        (*q.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = v(-hw, 0.0f64);
        {
            let mut i: i32 = 1;
            while i <= 6 {
                {
                    let phi: f64 = angle * (1.0f64 - (i as f64) / 6.0f64);
                    (*q.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = v((-r) * sin(phi), r * (cos(phi) - cos(angle)));
                }
                i += 1;
            }
        }
    } else {
        if n == 0 {
            (*q.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = v(-hw, 0.0f64);
        }
        let two: bool = strcmp(kind, c"mansard".as_ptr().cast_mut()) == 0
            || strcmp(kind, c"gambrel".as_ptr().cast_mut()) == 0;
        if two {
            (*q.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = v((-hw) + inset, k * inset);
        }
        (*q.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = v(
            0.0f64,
            if (two as i32) != 0 {
                (k * inset + (upper / 12.0f64) * (hw - inset))
            } else {
                (k * hw)
            },
        );
    }
    return n;
}

unsafe fn ridge_distance(host: *mut Json, origin: V, up: V) -> f64 {
    let ring: *mut Json = get(host, c"outline".as_ptr().cast_mut());
    let mut span: f64 = 1e+30f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ring) {
            {
                let a: V = xy(at(ring, i));
                let b: V = xy(at(ring, (i + 1) % count(ring)));
                let mut q: V = zeroed::<V>();
                if !line_cross(origin, up, a, sub(b, a), &raw mut q)
                    || dist(closest(q, a, b), q) > 0.01f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = dot(sub(q, origin), up);
                if t > 0.0f64 {
                    span = fmin(span, t);
                }
            }
            i += 1;
        }
    }
    return span;
}

#[no_mangle]
pub unsafe extern "C" fn dormer_model(p: *mut Json, dm: *mut Json, host: *mut Json) -> *mut Json {
    let main_pitch: f64 = num(host, c"pitch".as_ptr().cast_mut());
    let k: f64 = main_pitch / 12.0f64;
    if host.is_null() || main_pitch < 2.0f64 {
        return null_mut::<Json>();
    }
    let u: V = pt(host, c"up".as_ptr().cast_mut());
    let origin: V = pt(dm, c"at".as_ptr().cast_mut());
    let mut q: [V; 8] = [zeroed::<V>(); 8];
    let h: f64 = roof_z(host, origin);
    let mut height: f64 = clamp(
        number(dm, c"wallHeight".as_ptr().cast_mut(), 48.0f64),
        12.0f64,
        1200.0f64,
    );
    let hw: f64 = clamp(
        number(dm, c"width".as_ptr().cast_mut(), 66.0f64),
        12.0f64,
        2400.0f64,
    ) * 0.5f64;
    let eave: f64 = clamp(
        number(dm, c"overhang".as_ptr().cast_mut(), 6.0f64),
        0.0f64,
        240.0f64,
    );
    let mut kind: *mut i8 = if (*text(dm, c"type".as_ptr().cast_mut()) as i32) != 0 {
        text(dm, c"type".as_ptr().cast_mut())
    } else {
        c"gable".as_ptr().cast_mut()
    };
    let shed: bool = strcmp(kind, c"shed".as_ptr().cast_mut()) == 0;
    let mansard: bool = strcmp(kind, c"mansard".as_ptr().cast_mut()) == 0;
    let two: bool = (mansard as i32) != 0 || strcmp(kind, c"gambrel".as_ptr().cast_mut()) == 0;
    let mut pitch: f64 = clamp(
        number(dm, c"pitch".as_ptr().cast_mut(), 8.0f64),
        0.5f64,
        120.0f64,
    );
    let mut upper: f64 = if (two as i32) != 0 {
        clamp(
            number(
                dm,
                c"upperPitch".as_ptr().cast_mut(),
                (if (mansard as i32) != 0 { 4 } else { 5 }) as f64,
            ),
            0.5f64,
            120.0f64,
        )
    } else {
        pitch
    };
    let inset: f64 = clamp(
        number(
            dm,
            c"inFromEave".as_ptr().cast_mut(),
            (if (mansard as i32) != 0 { 14 } else { 18 }) as f64,
        ) - eave,
        1.0f64,
        hw - 2.0f64,
    );
    let s: *mut Json = settings(p);
    let span: f64 = ridge_distance(host, origin, u);
    if shed {
        let fit: f64 =
            12.0f64 * (k - (height + square_depth(s, pitch)) / fmax(1.0f64, 0.9f64 * span));
        pitch = fmax(0.5f64, fmin(fmin(pitch, fit), main_pitch - 1.0f64));
        if k - pitch / 12.0f64 < 0.02f64 {
            return null_mut::<Json>();
        }
    } else {
        pitch = fmax(2.0f64, pitch);
        let mut n: i32 = dormer_profile(&raw mut q as *mut V, kind, hw, eave, pitch, upper, inset);
        let limit: f64 = k * span - 4.0f64 - square_depth(s, pitch);
        if height + (*(&raw mut q as *mut V).offset((n - 1) as isize)).y > limit {
            height = fmax(
                fmin(24.0f64, height),
                limit - (*(&raw mut q as *mut V).offset((n - 1) as isize)).y,
            );
        }
        {
            let mut i: i32 = 0;
            while (i < 60
                && (*(&raw mut q as *mut V).offset((n - 1) as isize)).y > limit - height
                && pitch > 2.0f64)
            {
                {
                    pitch = fmax(2.0f64, pitch * 0.95f64 - 0.05f64);
                    upper = if (two as i32) != 0 {
                        fmax(0.5f64, upper * 0.95f64 - 0.05f64)
                    } else {
                        pitch
                    };
                    n = dormer_profile(&raw mut q as *mut V, kind, hw, eave, pitch, upper, inset);
                }
                i += 1;
            }
        }
    }
    let n: i32 = dormer_profile(&raw mut q as *mut V, kind, hw, eave, pitch, upper, inset);
    let plate: f64 = h + height;
    let base: f64 = plate + square_depth(s, pitch);
    let slope: f64 = pitch / 12.0f64;
    let end: f64 = ((base + (*(&raw mut q as *mut V).offset((n - 1) as isize)).y) - h) / k;
    let edge: f64 = (base - slope * eave - h) / k;
    if end <= hw + 1.0f64 {
        if strcmp(kind, c"hip".as_ptr().cast_mut()) == 0 {
            kind = c"gable".as_ptr().cast_mut();
        }
        if mansard {
            kind = c"gambrel".as_ptr().cast_mut();
        }
    }
    let result: *mut Json = node(OBJECT);
    let planes: *mut Json = put(result, c"planes".as_ptr().cast_mut(), node(ARRAY));
    let hole: *mut Json = put(result, c"hole".as_ptr().cast_mut(), node(ARRAY));
    let mut frame: DormerFrame = DormerFrame {
        origin: origin,
        axis: perp(u),
        up: u,
        hw: hw,
        settings: s,
        dm: dm,
        host: host,
        planes: planes,
    };
    setnum(result, c"wallHeight".as_ptr().cast_mut(), height);
    setnum(result, c"pitch".as_ptr().cast_mut(), pitch);
    setnum(result, c"upperPitch".as_ptr().cast_mut(), upper);
    setnum(result, c"base".as_ptr().cast_mut(), h);
    setnum(result, c"plate".as_ptr().cast_mut(), plate);
    setstr(result, c"type".as_ptr().cast_mut(), kind);
    let cheek: f64 = height / (k - (if (shed as i32) != 0 { slope } else { 0.0f64 }));
    setnum(result, c"cheek".as_ptr().cast_mut(), cheek);
    push(hole, point(dormer_point(&raw mut frame, -hw, 0.0f64)));
    push(hole, point(dormer_point(&raw mut frame, hw, 0.0f64)));
    let hipped: bool = strcmp(kind, c"hip".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"mansard".as_ptr().cast_mut()) == 0;
    if shed {
        let y: f64 = (base - h) / (k - slope);
        let mut poly: [V; 4] = [
            V {
                x: (-hw) - eave,
                y: -eave,
            },
            V {
                x: hw + eave,
                y: -eave,
            },
            V { x: hw + eave, y: y },
            V {
                x: (-hw) - eave,
                y: y,
            },
        ];
        dormer_plane(
            &raw mut frame,
            &raw mut poly as *mut V,
            4,
            0.0f64,
            base,
            pitch,
            true,
        );
        push(hole, point(dormer_point(&raw mut frame, hw, y)));
        push(hole, point(dormer_point(&raw mut frame, -hw, y)));
    } else {
        if hipped {
            let x: f64 = if (mansard as i32) != 0 {
                ((-hw) + inset)
            } else {
                0.0f64
            };
            let y: f64 = if (mansard as i32) != 0 { inset } else { hw };
            let mid: f64 = if (mansard as i32) != 0 {
                (((base + slope * inset) - h) / k)
            } else {
                end
            };
            let mut sides: [V; 4] = [
                V {
                    x: (-hw) - eave,
                    y: -eave,
                },
                V { x: x, y: y },
                V { x: x, y: mid },
                V {
                    x: (-hw) - eave,
                    y: edge,
                },
            ];
            let mut front: [V; 4] = [
                V {
                    x: (-hw) - eave,
                    y: -eave,
                },
                V {
                    x: hw + eave,
                    y: -eave,
                },
                V { x: -x, y: y },
                V { x: x, y: y },
            ];
            dormer_plane(
                &raw mut frame,
                &raw mut sides as *mut V,
                4,
                -hw,
                base,
                pitch,
                false,
            );
            dormer_plane(
                &raw mut frame,
                &raw mut front as *mut V,
                if (mansard as i32) != 0 { 4 } else { 3 },
                0.0f64,
                base,
                pitch,
                true,
            );
            if mansard {
                let mut sides2: [V; 4] = [
                    V { x: x, y: y },
                    V { x: 0.0f64, y: hw },
                    V { x: 0.0f64, y: end },
                    V { x: x, y: mid },
                ];
                let mut front2: [V; 3] =
                    [V { x: x, y: y }, V { x: -x, y: y }, V { x: 0.0f64, y: hw }];
                dormer_plane(
                    &raw mut frame,
                    &raw mut sides2 as *mut V,
                    4,
                    x,
                    base + slope * inset,
                    upper,
                    false,
                );
                dormer_plane(
                    &raw mut frame,
                    &raw mut front2 as *mut V,
                    3,
                    y,
                    base + slope * inset,
                    upper,
                    true,
                );
            }
        } else {
            {
                let mut i: i32 = 1;
                while i < n {
                    {
                        let prev: V = *(&raw mut q as *mut V).offset((i - 1) as isize);
                        let cur: V = *(&raw mut q as *mut V).offset(i as isize);
                        let m: f64 = (cur.y - prev.y) / fmax(1e-06f64, cur.x - prev.x);
                        let bx: f64 = if i == 1 { fmin(-hw, cur.x) } else { prev.x };
                        let mut rect: [V; 4] = [
                            V {
                                x: prev.x,
                                y: -eave,
                            },
                            V { x: cur.x, y: -eave },
                            V {
                                x: cur.x,
                                y: ((base + cur.y) - h) / k,
                            },
                            V {
                                x: prev.x,
                                y: ((base + prev.y) - h) / k,
                            },
                        ];
                        dormer_plane(
                            &raw mut frame,
                            &raw mut rect as *mut V,
                            4,
                            bx,
                            base + prev.y + m * (bx - prev.x),
                            12.0f64 * m,
                            false,
                        );
                    }
                    i += 1;
                }
            }
        }
        push(
            hole,
            point(dormer_point(&raw mut frame, hw, (base - h) / k)),
        );
        {
            let mut i: i32 = 0;
            while i < n - 1 {
                if (*(&raw mut q as *mut V).offset(i as isize)).x > (-hw) + 1e-05f64 {
                    push(
                        hole,
                        point(dormer_point(
                            &raw mut frame,
                            -(*(&raw mut q as *mut V).offset(i as isize)).x,
                            ((base + (*(&raw mut q as *mut V).offset(i as isize)).y) - h) / k,
                        )),
                    );
                }
                i += 1;
            }
        }
        push(hole, point(dormer_point(&raw mut frame, 0.0f64, end)));
        {
            let mut i: i32 = n - 2;
            while i >= 0 {
                if (*(&raw mut q as *mut V).offset(i as isize)).x > (-hw) + 1e-05f64 {
                    push(
                        hole,
                        point(dormer_point(
                            &raw mut frame,
                            (*(&raw mut q as *mut V).offset(i as isize)).x,
                            ((base + (*(&raw mut q as *mut V).offset(i as isize)).y) - h) / k,
                        )),
                    );
                }
                i -= 1;
            }
        }
        push(
            hole,
            point(dormer_point(&raw mut frame, -hw, (base - h) / k)),
        );
    }
    if count(planes) == 0 || !normalize_outline(hole) {
        drop(result);
        return null_mut::<Json>();
    }
    let front: *mut Json = put(result, c"front".as_ptr().cast_mut(), node(ARRAY));
    push(front, point(v(-hw, h - 1.5f64)));
    push(front, point(v(hw, h - 1.5f64)));
    push(front, point(v(hw, plate)));
    if !shed && !hipped {
        {
            let mut i: i32 = 1;
            while i < n {
                if (*(&raw mut q as *mut V).offset(i as isize)).x > (-hw) + 1e-05f64 {
                    let m: f64 = ((*(&raw mut q as *mut V).offset(i as isize)).y
                        - (*(&raw mut q as *mut V).offset((i - 1) as isize)).y)
                        / fmax(
                            1e-06f64,
                            (*(&raw mut q as *mut V).offset(i as isize)).x
                                - (*(&raw mut q as *mut V).offset((i - 1) as isize)).x,
                        );
                    push(
                        front,
                        point(v(
                            -(*(&raw mut q as *mut V).offset(i as isize)).x,
                            (base + (*(&raw mut q as *mut V).offset(i as isize)).y)
                                - square_depth(s, 12.0f64 * m),
                        )),
                    );
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = count(front) - 2;
            while i >= 3 {
                {
                    let pt0: V = xy(at(front, i));
                    push(front, point(v(-pt0.x, pt0.y)));
                }
                i -= 1;
            }
        }
    }
    push(front, point(v(-hw, plate)));
    let ww: f64 = fmin(
        number(dm, c"windowWidth".as_ptr().cast_mut(), 36.0f64),
        hw * 2.0f64 - 11.0f64,
    );
    let wh: f64 = fmin(
        number(dm, c"windowHeight".as_ptr().cast_mut(), 30.0f64),
        height - 8.0f64,
    );
    if ww >= 8.0f64 && wh >= 8.0f64 {
        setnum(result, c"windowWidth".as_ptr().cast_mut(), ww);
        setnum(result, c"windowHeight".as_ptr().cast_mut(), wh);
        setnum(
            result,
            c"sill".as_ptr().cast_mut(),
            h + fmax(4.0f64, (height - wh) / 2.0f64),
        );
    }
    return result;
}

unsafe fn update_cuts(r: *mut Json, hole: *mut Json) {
    if get(r, c"childCuts".as_ptr().cast_mut()).is_null()
        && count(get(r, c"holes".as_ptr().cast_mut())) != 0
        && get(r, c"cutouts".as_ptr().cast_mut()).is_null()
    {
        put(
            r,
            c"cutouts".as_ptr().cast_mut(),
            copy(get(r, c"holes".as_ptr().cast_mut())),
        );
    }
    setbool(r, c"childCuts".as_ptr().cast_mut(), true);
    push(ensure(r, c"holes".as_ptr().cast_mut(), ARRAY), hole);
}

#[no_mangle]
pub unsafe extern "C" fn refresh_children(p: *mut Json) -> bool {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let dm: *mut Json = get(p, c"dormers".as_ptr().cast_mut());
    let sky: *mut Json = get(p, c"skylights".as_ptr().cast_mut());
    if count(dm) > 256 || count(sky) > 1024 {
        return false;
    }
    {
        let mut i: i32 = count(planes) - 1;
        'cycle1: while i >= 0 {
            {
                let r: *mut Json = at(planes, i);
                if !get(r, c"dormerId".as_ptr().cast_mut()).is_null() {
                    remove_at(planes, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut known: bool = flag(r, c"childCuts".as_ptr().cast_mut());
                if !known {
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < count(dm) {
                            if is(at(dm, j), c"planeId".as_ptr().cast_mut(), id(r)) {
                                known = true;
                                break 'cycle2;
                            }
                            j += 1;
                        }
                    }
                }
                if !known {
                    {
                        let mut j: i32 = 0;
                        'cycle3: while j < count(sky) {
                            if is(at(sky, j), c"planeId".as_ptr().cast_mut(), id(r)) {
                                known = true;
                                break 'cycle3;
                            }
                            j += 1;
                        }
                    }
                }
                if (known as i32) != 0 || !get(r, c"cutouts".as_ptr().cast_mut()).is_null() {
                    if count(get(r, c"cutouts".as_ptr().cast_mut())) != 0 {
                        put(
                            r,
                            c"holes".as_ptr().cast_mut(),
                            copy(get(r, c"cutouts".as_ptr().cast_mut())),
                        );
                    } else {
                        unset(r, c"holes".as_ptr().cast_mut());
                    }
                    unset(r, c"childCuts".as_ptr().cast_mut());
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(dm) {
            {
                let d: *mut Json = at(dm, i);
                let r: *mut Json = roof_at(
                    p,
                    text(d, c"levelId".as_ptr().cast_mut()),
                    pt(d, c"at".as_ptr().cast_mut()),
                    text(d, c"planeId".as_ptr().cast_mut()),
                );
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                setstr(d, c"planeId".as_ptr().cast_mut(), id(r));
                let data: *mut Json = dormer_model(p, d, r);
                if data.is_null() {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let roof: *mut Json = get(data, c"planes".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    while j < count(roof) {
                        push(planes, copy(at(roof, j)));
                        j += 1;
                    }
                }
                update_cuts(r, copy(get(data, c"hole".as_ptr().cast_mut())));
                drop(data);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(sky) {
            {
                let o: *mut Json = at(sky, i);
                let r: *mut Json = roof_at(
                    p,
                    text(o, c"levelId".as_ptr().cast_mut()),
                    pt(o, c"center".as_ptr().cast_mut()),
                    text(o, c"planeId".as_ptr().cast_mut()),
                );
                if r.is_null() {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                setstr(o, c"planeId".as_ptr().cast_mut(), id(r));
                let mut q: [V; 24] = [zeroed::<V>(); 24];
                let n: i32 = sky_outline(o, r, &raw mut q as *mut V);
                let ring: *mut Json = node(ARRAY);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        push(
                            ring,
                            point(rounded_point(*(&raw mut q as *mut V).offset(j as isize))),
                        );
                        j += 1;
                    }
                }
                update_cuts(r, ring);
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn generate_now(style: *mut i8) {
    select_one(null_mut::<Json>());
    let mut fallback: bool = false;
    let ok: bool = rebuild_roofs(plan(), style, &raw mut fallback);
    changed(ok);
    if (ok as i32) != 0 && (fallback as i32) != 0 {
        notice(wide_ptr!("Some roof sections needed a regular hip roof. Check the wall pitches and gable settings."));
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct BuildRoof {
    pub draft: *mut Json,
    pub fallback: bool,
    pub valid: bool,
    pub stamp: u64,
    pub depth: [i8; 64],
    pub note: [i8; 160],
}
unsafe extern "C" fn roof_field_state(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut BuildRoof = context as *mut BuildRoof;
    let s: *mut Json = copy(settings(plan()));
    merge_fields(s, changes);
    let truss: bool = is(
        s,
        c"roofFraming".as_ptr().cast_mut(),
        c"trusses".as_ptr().cast_mut(),
    );
    let boxed: bool = !is(
        s,
        c"soffit".as_ptr().cast_mut(),
        c"sloped".as_ptr().cast_mut(),
    );
    enable_inspector_field(h, c"roofHeelHeight".as_ptr().cast_mut(), truss);
    enable_inspector_field(h, c"roofRaiseOffPlate".as_ptr().cast_mut(), !truss);
    enable_inspector_field(h, c"roofFlushEave".as_ptr().cast_mut(), boxed);
    enable_inspector_field(
        h,
        c"roofGutterStyle".as_ptr().cast_mut(),
        option(s, c"gutters".as_ptr().cast_mut(), true),
    );
    enable_inspector_field(
        h,
        c"roofRafterTailLength".as_ptr().cast_mut(),
        flag(s, c"roofRafterTails".as_ptr().cast_mut()),
    );
    enable_inspector_field(
        h,
        c"roofFriezeHeight".as_ptr().cast_mut(),
        flag(s, c"roofFrieze".as_ptr().cast_mut()),
    );
    enable_inspector_field(
        h,
        c"roofShadowBoardHeight".as_ptr().cast_mut(),
        flag(s, c"roofShadowBoards".as_ptr().cast_mut()),
    );
    plan_length(
        &raw mut (*e).depth as *mut i8,
        square_depth(s, number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64)),
        plan(),
    );
    refresh_inspector_field(h, c"_verticalDepth".as_ptr().cast_mut());
    strcpy(
        &raw mut (*e).note as *mut i8,
        if (boxed as i32) != 0 {
            c"Choose sloped soffits to show exposed rafter tails."
                .as_ptr()
                .cast_mut()
        } else {
            c"Tails extend under the open eaves.".as_ptr().cast_mut()
        },
    );
    refresh_inspector_field(h, c"_tailInfo".as_ptr().cast_mut());
    drop(s);
}

unsafe fn apply_roof_height_rule(s: *mut Json) {
    if !get(s, c"_eaveRule".as_ptr().cast_mut()).is_null() {
        setbool(
            s,
            c"roofSameEaves".as_ptr().cast_mut(),
            is(
                s,
                c"_eaveRule".as_ptr().cast_mut(),
                c"eaves".as_ptr().cast_mut(),
            ),
        );
        setbool(
            s,
            c"roofSameHeight".as_ptr().cast_mut(),
            is(
                s,
                c"_eaveRule".as_ptr().cast_mut(),
                c"walls".as_ptr().cast_mut(),
            ),
        );
        unset(s, c"_eaveRule".as_ptr().cast_mut());
    }
}

unsafe extern "C" fn roof_example(
    dc: *mut c_void,
    mut r: tagRECT,
    options: *mut Json,
    context: *mut c_void,
) {
    let e: *mut BuildRoof = context as *mut BuildRoof;
    let build: bool = flag(options, c"_build".as_ptr().cast_mut());
    let style: *mut i8 = if (build as i32) != 0 {
        text(options, c"style".as_ptr().cast_mut())
    } else {
        c"keep".as_ptr().cast_mut()
    };
    let stamp: u64 = json_stamp(0u64, options);
    if (*e).draft.is_null() || stamp != (*e).stamp {
        (*e).stamp = stamp;
        drop((*e).draft);
        let work: *mut Json = {
            let value = node(OBJECT);
            (*e).draft = value;
            value
        };
        let mut sets: [*mut i8; 9] = [
            c"walls".as_ptr().cast_mut(),
            c"wallTypes".as_ptr().cast_mut(),
            c"roomTags".as_ptr().cast_mut(),
            c"roomTypes".as_ptr().cast_mut(),
            c"gableLines".as_ptr().cast_mut(),
            c"roofPlanes".as_ptr().cast_mut(),
            c"levels".as_ptr().cast_mut(),
            c"skylights".as_ptr().cast_mut(),
            c"dormers".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 9]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let items: *mut Json =
                        get(plan(), *(&raw mut sets as *mut *mut i8).offset(i as isize));
                    if !items.is_null() {
                        put(
                            work,
                            *(&raw mut sets as *mut *mut i8).offset(i as isize),
                            copy(items),
                        );
                    }
                }
                i += 1;
            }
        }
        let s: *mut Json = put(work, c"settings".as_ptr().cast_mut(), copy(options));
        apply_roof_height_rule(s);
        if is(s, c"style".as_ptr().cast_mut(), c"flat".as_ptr().cast_mut()) {
            setnum(
                s,
                c"roofPitch".as_ptr().cast_mut(),
                number(settings(plan()), c"roofPitch".as_ptr().cast_mut(), 6.0f64),
            );
        }
        (*e).valid = (rebuild_roofs(work, style, &raw mut (*e).fallback) as i32) != 0
            && (refresh_children(work) as i32) != 0;
    }
    let save: i32 = SaveDC(dc);
    theme_fill(dc, &raw mut r, ui_palette.field);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_palette.text);
    let p: *mut Json = (*e).draft;
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut level: *mut Json = null_mut::<Json>();
    let mut generated: i32 = 0;
    let mut kept: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !get(o, c"dormerId".as_ptr().cast_mut()).is_null() {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if flag(o, c"auto".as_ptr().cast_mut()) {
                    generated += 1;
                } else {
                    kept += 1;
                }
                if level.is_null()
                    || (is(o, c"levelId".as_ptr().cast_mut(), level_id()) as i32) != 0
                {
                    level = find_id(
                        get(p, c"levels".as_ptr().cast_mut()),
                        text(o, c"levelId".as_ptr().cast_mut()),
                    );
                }
            }
            i += 1;
        }
    }
    InflateRect(&raw mut r, -6i32, -6i32);
    if !(*e).valid || level.is_null() {
        DrawTextW(
            dc,
            if ((*e).valid as i32) != 0 {
                wide_ptr!("Close the exterior walls around a room to build a roof.")
            } else {
                wide_ptr!("These settings cannot generate a roof on this plan.")
            },
            -1i32,
            &raw mut r,
            ((1 | 16) | 2048) as u32,
        );
    } else {
        let mut name: [u16; 160] = [0; 160];
        let mut title: [u16; 256] = [0; 256];
        wide(
            &raw mut name as *mut u16,
            ((size_of::<[u16; 160]>() / size_of::<u16>()) as i32),
            text(level, c"name".as_ptr().cast_mut()),
        );
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls\n%d automatic, %d retained"),
            &raw mut name as *mut u16,
            generated,
            kept,
        );
        let mut top: tagRECT = r;
        let lines: i32 = DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut top,
            (((1 | 16) | 2048) | 1024) as u32,
        );
        top = r;
        top.bottom = top.top + lines;
        DrawTextW(
            dc,
            &raw mut title as *mut u16,
            -1i32,
            &raw mut top,
            ((1 | 16) | 2048) as u32,
        );
        r.top = top.bottom + 4;
        let hint: *mut u16 = if ((*e).fallback as i32) != 0 {
            wide_ptr!("Some sections need a regular hip roof.")
        } else {
            (if !build
                && !is(
                    options,
                    c"style".as_ptr().cast_mut(),
                    c"keep".as_ptr().cast_mut(),
                )
            {
                wide_ptr!("Check Build roof planes now to apply this style.")
            } else {
                (if !build && !flag(options, c"autoRoof".as_ptr().cast_mut()) {
                    wide_ptr!("Preview only. Check Build roof planes now to build.")
                } else {
                    (if (is(
                        options,
                        c"style".as_ptr().cast_mut(),
                        c"keep".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        wide_ptr!("Using exterior wall settings.")
                    } else {
                        wide_ptr!("The style will update exterior wall settings.")
                    })
                })
            })
        };
        let mut note: tagRECT = r;
        let height: i32 = DrawTextW(
            dc,
            hint,
            -1i32,
            &raw mut note,
            (((1 | 16) | 2048) | 1024) as u32,
        );
        note = r;
        note.top = note.bottom - height;
        DrawTextW(dc, hint, -1i32, &raw mut note, ((1 | 16) | 2048) as u32);
        r.bottom = note.top - 4;
        draw_roof_example(dc, r, p, id(level));
    }
    RestoreDC(dc, save);
}

unsafe fn build_options() {
    let s: *mut Json = settings(plan());
    let temp: *mut Json = copy(s);
    let m: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let mut e: BuildRoof = zeroed::<BuildRoof>();
    let mut f: [Setting; 44] = [Setting { page: wide_ptr!("Roof"), path: c"_build".as_ptr().cast_mut(), label: wide_ptr!("Build roof planes now"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"autoRoof".as_ptr().cast_mut(), label: wide_ptr!("Auto rebuild roofs"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Roof style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"keep=Use wall settings|hip=Hip|gable=Gable|dutch=Dutch gable|shed=Shed|gambrel=Gambrel|mansard=Mansard|saltbox=Saltbox|flat=Flat".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roofPitch".as_ptr().cast_mut(), label: wide_ptr!("Pitch"), type_: ROOF_PITCH, initial: 6.0f64, min: 0.0f64, max: 48.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roofPitchDegrees".as_ptr().cast_mut(), label: wide_ptr!("Pitch in degrees"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"eaveOverhang".as_ptr().cast_mut(), label: wide_ptr!("Eave overhang"), type_: DISTANCE, initial: 18.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"gableOverhang".as_ptr().cast_mut(), label: wide_ptr!("Gable overhang"), type_: DISTANCE, initial: 12.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roofRetainManual".as_ptr().cast_mut(), label: wide_ptr!("Retain drawn planes"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof"), path: c"roofRetainEdited".as_ptr().cast_mut(), label: wide_ptr!("Retain edited planes"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof height"), path: c"roofIgnoreTopFloor".as_ptr().cast_mut(), label: wide_ptr!("Ignore top floor"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Roof height"), path: c"roofMinAlcove".as_ptr().cast_mut(), label: wide_ptr!("Minimum alcove size"), type_: DISTANCE, initial: 24.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Roof height"), path: c"_eaveRule".as_ptr().cast_mut(), label: wide_ptr!("Match heights at"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"walls=Exterior walls|eaves=Eaves".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"roofThickness".as_ptr().cast_mut(), label: wide_ptr!("Assembly thickness"), type_: POSITIVE, initial: 8.75f64, min: 0.1f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"roofFraming".as_ptr().cast_mut(), label: wide_ptr!("Framing"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"rafters=Rafters|trusses=Trusses".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"rafterDepth".as_ptr().cast_mut(), label: wide_ptr!("Rafter depth"), type_: POSITIVE, initial: 7.25f64, min: 0.1f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"roofRaiseOffPlate".as_ptr().cast_mut(), label: wide_ptr!("Raise off plate"), type_: DISTANCE, initial: 0.0f64, min:   -120i32  as f64 , max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"roofHeelHeight".as_ptr().cast_mut(), label: wide_ptr!("Truss heel height"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"roofRaiseLower".as_ptr().cast_mut(), label: wide_ptr!("Raise or lower all"), type_: DISTANCE, initial: 0.0f64, min:   -1200i32  as f64 , max: 1200.0f64, ..zeroed() }, Setting { page: wide_ptr!("Structure"), path: c"_verticalDepth".as_ptr().cast_mut(), label: wide_ptr!("Vertical structure depth"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut  e .depth  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Fascia"), path: c"fasciaHeight".as_ptr().cast_mut(), label: wide_ptr!("Fascia height"), type_: POSITIVE, initial: 7.25f64, min: 0.1f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Fascia"), path: c"soffit".as_ptr().cast_mut(), label: wide_ptr!("Soffit style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"boxed=Boxed|sloped=Sloped".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Fascia"), path: c"roofCut".as_ptr().cast_mut(), label: wide_ptr!("Rafter cut"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"plumb=Plumb|square=Square".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Fascia"), path: c"roofFlushEave".as_ptr().cast_mut(), label: wide_ptr!("Flush eave"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Fascia"), path: c"gutters".as_ptr().cast_mut(), label: wide_ptr!("Gutters"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Fascia"), path: c"roofGutterStyle".as_ptr().cast_mut(), label: wide_ptr!("Gutter style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"k=K style|half-round=Half round".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofRidgeCaps".as_ptr().cast_mut(), label: wide_ptr!("Ridge caps"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofRafterTails".as_ptr().cast_mut(), label: wide_ptr!("Exposed rafter tails"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofRafterTailLength".as_ptr().cast_mut(), label: wide_ptr!("Tail length"), type_: DISTANCE, initial: 8.0f64, min: 0.0f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofFrieze".as_ptr().cast_mut(), label: wide_ptr!("Frieze board"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofFriezeHeight".as_ptr().cast_mut(), label: wide_ptr!("Frieze height"), type_: POSITIVE, initial: 7.25f64, min: 0.1f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofShadowBoards".as_ptr().cast_mut(), label: wide_ptr!("Shadow boards"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"roofShadowBoardHeight".as_ptr().cast_mut(), label: wide_ptr!("Shadow board height"), type_: POSITIVE, initial: 3.5f64, min: 0.1f64, max: 120.0f64, ..zeroed() }, Setting { page: wide_ptr!("Details"), path: c"_tailInfo".as_ptr().cast_mut(), label: wide_ptr!("Rafter tails"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut  e .note  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Materials"), path: c"roofMaterial".as_ptr().cast_mut(), label: wide_ptr!("Roof surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"roof-shingle-charcoal".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofLowSlopeMaterial".as_ptr().cast_mut(), label: wide_ptr!("Low-slope surface"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"roof-membrane-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofFasciaMaterial".as_ptr().cast_mut(), label: wide_ptr!("Fascia"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"trim-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofSoffitMaterial".as_ptr().cast_mut(), label: wide_ptr!("Soffit"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"trim-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofGutterMaterial".as_ptr().cast_mut(), label: wide_ptr!("Gutter"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"trim-white".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Materials"), path: c"roofCeilingMaterial".as_ptr().cast_mut(), label: wide_ptr!("Ceiling and shafts"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"paint-ceiling".as_ptr().cast_mut(), items: m }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.edgeFlashing".as_ptr().cast_mut(), label: wide_ptr!("Edge flashing"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.ridgeVent".as_ptr().cast_mut(), label: wide_ptr!("Ridge ventilation"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.dripEdgeEave".as_ptr().cast_mut(), label: wide_ptr!("Eave drip edge"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.dripEdgeGable".as_ptr().cast_mut(), label: wide_ptr!("Gable drip edge"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Supply"), path: c"roofSupply.valleyFlashing".as_ptr().cast_mut(), label: wide_ptr!("Valley flashing"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }];
    setstr(
        temp,
        c"style".as_ptr().cast_mut(),
        c"keep".as_ptr().cast_mut(),
    );
    setstr(
        temp,
        c"_eaveRule".as_ptr().cast_mut(),
        if (flag(temp, c"roofSameEaves".as_ptr().cast_mut()) as i32) != 0
            || !option(temp, c"roofSameHeight".as_ptr().cast_mut(), true)
        {
            c"eaves".as_ptr().cast_mut()
        } else {
            c"walls".as_ptr().cast_mut()
        },
    );
    let mut ui: Inspector = Inspector { title: wide_ptr!("Build Roof"), target: temp, fields:   &raw mut f  as *mut Setting , count: ((size_of::<[Setting; 44]>() / size_of::<Setting>()) as i32), diagram:  roof_example as *mut c_void , context:   &raw mut e  as *mut c_void , on_edit:  roof_field_state as *mut c_void , help: wide_ptr!("Build roof planes over a closed exterior wall outline. Choose a roof style here, then use the Roof panel of individual walls to set gables and pitches. Turn on automatic rebuilding to follow wall edits. Use the retain options to keep manual or edited roof planes."), ..zeroed() };
    if inspect_settings(&raw mut ui) {
        let mut style: [i8; 48] = [0; 48];
        snprintf(
            &raw mut style as *mut i8,
            size_of::<[i8; 48]>(),
            c"%s".as_ptr().cast_mut(),
            text(temp, c"style".as_ptr().cast_mut()),
        );
        unset(temp, c"style".as_ptr().cast_mut());
        let build: bool = flag(temp, c"_build".as_ptr().cast_mut());
        if strcmp(&raw mut style as *mut i8, c"flat".as_ptr().cast_mut()) == 0 {
            setnum(
                temp,
                c"roofPitch".as_ptr().cast_mut(),
                number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64),
            );
        }
        unset(temp, c"_build".as_ptr().cast_mut());
        let mut discard: bool = false;
        let planes: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
        if (build as i32) != 0 || (flag(temp, c"autoRoof".as_ptr().cast_mut()) as i32) != 0 {
            {
                let mut i: i32 = 0;
                while i < count(planes) {
                    {
                        let plane: *mut Json = at(planes, i);
                        if !flag(plane, c"auto".as_ptr().cast_mut()) && !retained(temp, plane) {
                            discard = true;
                        }
                    }
                    i += 1;
                }
            }
        }
        if !discard
            || native_prompt(
                app.main,
                wide_ptr!(
                    "Rebuilding will discard the unchecked categories of roof planes. Continue?"
                ),
                wide_ptr!("Build Roof"),
                ((4 | 48) | 256) as u32,
            ) == 6
        {
            apply_roof_height_rule(temp);
            merge_fields(s, temp);
            if build {
                generate_now(&raw mut style as *mut i8);
            } else {
                changed(true);
            }
        }
    }
    drop(e.draft);
    release_finish_choices(m);
    drop(temp);
}

// Project the outline onto the eave side of the baseline. Integrate the
// clipped edges in order so concave planes keep their signed area.

unsafe fn projected_eaves(plane: *mut Json, perimeter: *mut f64) -> f64 {
    let ring: *mut Json = get(plane, c"outline".as_ptr().cast_mut());
    let origin: V = pt(plane, c"baseA".as_ptr().cast_mut());
    let up: V = pt(plane, c"up".as_ptr().cast_mut());
    let mut sum: f64 = 0.0f64;
    let slope: f64 = num(plane, c"pitch".as_ptr().cast_mut()) / 12.0f64;
    (*perimeter) = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(ring) {
            {
                let mut a: V = sub(xy(at(ring, i)), origin);
                let mut b: V = sub(xy(at(ring, (i + 1) % count(ring))), origin);
                let ra: f64 = dot(a, up);
                let rb: f64 = dot(b, up);
                *perimeter += hypot(dist(a, b), slope * (rb - ra));
                if ra >= 0.0f64 && rb >= 0.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ra > 0.0f64 || rb > 0.0f64 {
                    let intersection: V = add(a, mul(sub(b, a), ra / (ra - rb)));
                    if ra > 0.0f64 {
                        a = intersection;
                    } else {
                        b = intersection;
                    }
                }
                sum += cross(a, b);
            }
            i += 1;
        }
    }
    return fabs(sum) * 0.5f64;
}

unsafe fn plate_elevation(plane: *mut Json) -> f64 {
    let a: V = pt(plane, c"baseA".as_ptr().cast_mut());
    let b: V = pt(plane, c"baseB".as_ptr().cast_mut());
    let along: V = unit(sub(b, a));
    let span: f64 = dist(a, b);
    let mut plate: f64 = -(1e+300f64 as f32) as f64;
    if span < 1.0f64 {
        return f32::NAN as f64;
    }
    let level: *mut i8 = text(plane, c"levelId".as_ptr().cast_mut());
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let start: V = sub(pt(w, c"a".as_ptr().cast_mut()), a);
                let end: V = sub(pt(w, c"b".as_ptr().cast_mut()), a);
                let run: V = vec(w);
                let len: f64 = length(run);
                if len < 1.0f64
                    || fabs(cross(along, unit(run))) > 0.03f64
                    || fabs(
                        fabs(cross(along, start))
                            - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                    ) > 1.5f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let s0: f64 = dot(start, along);
                let s1: f64 = dot(end, along);
                let l: f64 = fmin(s0, s1);
                let r: f64 = fmax(s0, s1);
                if (r < (-1i32 as f64) || l > span + 1.0f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let from: f64 = len * clamp((fmax(0.0f64, l) - s0) / (s1 - s0), 0.0f64, 1.0f64);
                let to: f64 = len * clamp((fmin(span, r) - s0) / (s1 - s0), 0.0f64, 1.0f64);
                plate = fmax(plate, fmax(wall_top(w, from), wall_top(w, to)));
            }
            i += 1;
        }
    }
    return num(
        find_id(get(plan(), c"levels".as_ptr().cast_mut()), level),
        c"elevation".as_ptr().cast_mut(),
    ) + plate;
}

static mut roof_dimensions: [*mut i8; 8] = unsafe {
    [
        c"pitch".as_ptr().cast_mut(),
        c"baseHeight".as_ptr().cast_mut(),
        c"ridge".as_ptr().cast_mut(),
        c"fascia".as_ptr().cast_mut(),
        c"overhang".as_ptr().cast_mut(),
        c"raise".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"_squareThickness".as_ptr().cast_mut(),
    ]
};
static mut height_locks: [*mut i8; 4] = unsafe {
    [
        c"baseline".as_ptr().cast_mut(),
        c"ridge".as_ptr().cast_mut(),
        c"fascia".as_ptr().cast_mut(),
        c"pitch".as_ptr().cast_mut(),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct RoofChange {
    pub dimension: i32,
    pub lock: i32,
    pub value: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct RoofEdit {
    pub ui: *mut Inspector,
    pub plane: *mut Json,
    pub values: *mut Json,
    pub steps: *mut RoofChange,
    pub n: i32,
    pub all: bool,
    pub dirty: bool,
    pub raise: f64,
    pub plate: [i8; 64],
    pub angle: [i8; 64],
    pub perimeter: [i8; 64],
    pub area: [i8; 64],
    pub surface: [i8; 64],
    pub eaves: [i8; 64],
    pub eave_surface: [i8; 64],
}
unsafe fn roof_readings(e: *mut RoofEdit, h: *mut c_void) {
    let o: *mut Json = (*e).plane;
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    let sec: f64 = hypot(1.0f64, pitch / 12.0f64);
    let mut perimeter: f64 = 0.0;
    let over: f64 = projected_eaves(o, &raw mut perimeter);
    let u: i32 = units(plan());
    format_area(
        &raw mut (*e).area as *mut i8,
        fabs(polygon_signed_area(get(o, c"outline".as_ptr().cast_mut()))),
        u,
    );
    format_area(
        &raw mut (*e).surface as *mut i8,
        roof_footprint_area(o) * sec,
        u,
    );
    format_area(&raw mut (*e).eaves as *mut i8, over, u);
    format_area(&raw mut (*e).eave_surface as *mut i8, over * sec, u);
    plan_length(&raw mut (*e).perimeter as *mut i8, perimeter, plan());
    snprintf(
        &raw mut (*e).angle as *mut i8,
        size_of::<[i8; 64]>(),
        c"%.2f degrees".as_ptr().cast_mut(),
        (atan(pitch / 12.0f64) * 180.0f64) / 3.141592653589793f64,
    );
    if !h.is_null() {
        let mut names: [*mut i8; 6] = [
            c"_angle".as_ptr().cast_mut(),
            c"_perimeter".as_ptr().cast_mut(),
            c"_area".as_ptr().cast_mut(),
            c"_surface".as_ptr().cast_mut(),
            c"_eaves".as_ptr().cast_mut(),
            c"_eaveSurface".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                refresh_inspector_field(h, *(&raw mut names as *mut *mut i8).offset(i as isize));
                i += 1;
            }
        }
    }
}

unsafe fn slope_values(e: *mut RoofEdit, h: *mut c_void, changes: *mut Json) {
    let o: *mut Json = (*e).plane;
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    plane_runs(o, &raw mut lo, &raw mut hi);
    let base: f64 = num(o, c"baseHeight".as_ptr().cast_mut());
    let pitch: f64 = num(o, c"pitch".as_ptr().cast_mut());
    let t: f64 = num(o, c"thickness".as_ptr().cast_mut());
    let mut values: [f64; 8] = [
        pitch,
        base,
        base + (hi * pitch) / 12.0f64,
        base + (lo * pitch) / 12.0f64,
        fmax(0.0f64, -lo),
        (*e).raise,
        t,
        t / hypot(1.0f64, pitch / 12.0f64),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[f64; 8]>() / size_of::<f64>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut roof_dimensions as *mut *mut i8).offset(i as isize);
                let shown: f64 = number(changes, key, num((*e).values, key));
                setnum(
                    (*e).values,
                    key,
                    *(&raw mut values as *mut f64).offset(i as isize),
                );
                unset(changes, key);
                if !h.is_null()
                    && fabs(shown - (*(&raw mut values as *mut f64).offset(i as isize))) > 1e-07f64
                {
                    refresh_inspector_field(h, key);
                }
            }
            i += 1;
        }
    }
    if !visiting_specs() {
        roof_readings(e, h);
    }
}

unsafe fn slope_change(dim: i32, value: f64, lock: *mut i8) -> RoofChange {
    let mut index: i32 = 0;
    {
        let mut i: i32 = 1;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(
                lock,
                *(&raw mut height_locks as *mut *mut i8).offset(i as isize),
            ) == 0
            {
                index = i;
            }
            i += 1;
        }
    }
    return RoofChange {
        dimension: dim,
        lock: index,
        value: value,
    };
}

unsafe fn apply_slope(o: *mut Json, c: RoofChange) -> bool {
    let key: *mut i8 = *(&raw mut roof_dimensions as *mut *mut i8).offset(c.dimension as isize);
    if strcmp(key, c"raise".as_ptr().cast_mut()) == 0 {
        setnum(
            o,
            c"baseHeight".as_ptr().cast_mut(),
            num(o, c"baseHeight".as_ptr().cast_mut()) + c.value,
        );
    } else if strcmp(key, c"_squareThickness".as_ptr().cast_mut()) == 0 {
        setnum(
            o,
            c"thickness".as_ptr().cast_mut(),
            c.value * hypot(1.0f64, num(o, c"pitch".as_ptr().cast_mut()) / 12.0f64),
        );
    } else if strcmp(key, c"thickness".as_ptr().cast_mut()) == 0 {
        setnum(o, c"thickness".as_ptr().cast_mut(), c.value);
    } else if !change_plane(
        o,
        key,
        c.value,
        *(&raw mut height_locks as *mut *mut i8).offset(c.lock as isize),
    ) {
        return false;
    }
    return (fpclassify(
        2,
        1,
        -1i32,
        -2i32,
        0,
        num(o, c"baseHeight".as_ptr().cast_mut()) as f64,
    ) <= 0
        && fabs(num(o, c"baseHeight".as_ptr().cast_mut())) <= 1000000.0f64
        && num(o, c"thickness".as_ptr().cast_mut()) > 0.0f64
        && num(o, c"thickness".as_ptr().cast_mut()) <= 12000.0f64);
}

unsafe extern "C" fn roof_changed(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let e: *mut RoofEdit = context as *mut RoofEdit;
    (*(*e).ui).validation_error = null_mut::<u16>();
    let lock: *mut i8 = text(
        if !get(changes, c"lock".as_ptr().cast_mut()).is_null() {
            changes
        } else {
            (*e).values
        },
        c"lock".as_ptr().cast_mut(),
    );
    let mut soffit: *mut i8 = if !get(changes, c"options.soffit".as_ptr().cast_mut()).is_null() {
        text(changes, c"options.soffit".as_ptr().cast_mut())
    } else {
        str(property((*e).values, c"options.soffit".as_ptr().cast_mut()))
    };
    if (*soffit) == 0 {
        soffit = text(settings(plan()), c"soffit".as_ptr().cast_mut());
    }
    enable_inspector_field(
        h,
        c"options.flushEave".as_ptr().cast_mut(),
        !(strcmp(soffit, c"sloped".as_ptr().cast_mut()) == 0),
    );
    let mut work: *mut Json = null_mut::<Json>();
    let mut raise: f64 = (*e).raise;
    let mut batch: [RoofChange; 8] = [zeroed::<RoofChange>(); 8];
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            {
                let key: *mut i8 = *(&raw mut roof_dimensions as *mut *mut i8).offset(i as isize);
                if get(changes, key).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut amount: f64 = num(changes, key);
                if fabs(num((*e).values, key) - amount) < 1e-07f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if work.is_null() {
                    work = copy((*e).plane);
                }
                if strcmp(key, c"raise".as_ptr().cast_mut()) == 0 {
                    raise = amount;
                    amount -= (*e).raise;
                }
                let c: RoofChange = slope_change(i, amount, lock);
                if !apply_slope(work, c) {
                    (*(*e).ui).validation_error = wide_ptr!("These heights would turn the roof over or exceed its limits. Check the fixed height and pitch.");
                    drop(work);
                    return;
                }
                (*(&raw mut batch as *mut RoofChange).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = c;
            }
            i += 1;
        }
    }
    if work.is_null() {
        return;
    }
    if (*e).all {
        if (*e).n + n > 512 {
            (*(*e).ui).validation_error =
                wide_ptr!("Apply this set of roof changes before making more edits.");
            drop(work);
            return;
        }
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let c: RoofChange = *(&raw mut batch as *mut RoofChange).offset(i as isize);
                    let last: *mut RoofChange = (if (*e).n != 0 {
                        (*e).steps.offset((*e).n as isize).offset(-1isize)
                    } else {
                        null_mut::<RoofChange>()
                    });
                    if !last.is_null() && (*last).dimension == c.dimension && (*last).lock == c.lock
                    {
                        if strcmp(
                            *(&raw mut roof_dimensions as *mut *mut i8)
                                .offset(c.dimension as isize),
                            c"raise".as_ptr().cast_mut(),
                        ) == 0
                        {
                            (*last).value += c.value;
                        } else {
                            (*last).value = c.value;
                        }
                    } else {
                        (*(*e).steps.offset({
                            let place = &raw mut (*e).n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = c;
                    }
                }
                i += 1;
            }
        }
    }
    drop((*e).plane);
    (*e).plane = work;
    (*e).dirty = true;
    (*e).raise = raise;
    slope_values(e, h, changes);
    let geometry: *mut Json = put(changes, c"_roofGeometry".as_ptr().cast_mut(), node(OBJECT));
    let mut paths: [*mut i8; 4] = [
        c"baseHeight".as_ptr().cast_mut(),
        c"pitch".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"outline".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            put(
                geometry,
                *(&raw mut paths as *mut *mut i8).offset(i as isize),
                copy(get(
                    work,
                    *(&raw mut paths as *mut *mut i8).offset(i as isize),
                )),
            );
            i += 1;
        }
    }
}

unsafe fn apply_roof_options(plane: *mut Json, changes: *mut Json) {
    let s: *mut Json = settings(plan());
    let options: *mut Json = get(changes, c"options".as_ptr().cast_mut());
    if flag(changes, c"reset".as_ptr().cast_mut()) {
        unset(plane, c"options".as_ptr().cast_mut());
    } else if !options.is_null() {
        let mut names: [*mut i8; 8] = [
            c"soffit".as_ptr().cast_mut(),
            c"cut".as_ptr().cast_mut(),
            c"flushEave".as_ptr().cast_mut(),
            c"gutters".as_ptr().cast_mut(),
            c"frieze".as_ptr().cast_mut(),
            c"shadowBoards".as_ptr().cast_mut(),
            c"rafterTails".as_ptr().cast_mut(),
            c"ridgeCaps".as_ptr().cast_mut(),
        ];
        let mut keys: [*mut i8; 8] = [
            c"soffit".as_ptr().cast_mut(),
            c"roofCut".as_ptr().cast_mut(),
            c"roofFlushEave".as_ptr().cast_mut(),
            c"gutters".as_ptr().cast_mut(),
            c"roofFrieze".as_ptr().cast_mut(),
            c"roofShadowBoards".as_ptr().cast_mut(),
            c"roofRafterTails".as_ptr().cast_mut(),
            c"roofRidgeCaps".as_ptr().cast_mut(),
        ];
        let result: *mut Json = ensure(plane, c"options".as_ptr().cast_mut(), OBJECT);
        {
            let mut i: i32 = 0;
            'cycle1: while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let value: *mut Json = get(
                        options,
                        *(&raw mut names as *mut *mut i8).offset(i as isize),
                    );
                    if value.is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let fallback: *mut i8 = if i != 0 {
                        c"plumb".as_ptr().cast_mut()
                    } else {
                        c"boxed".as_ptr().cast_mut()
                    };
                    let base: *mut i8 =
                        if (*text(s, *(&raw mut keys as *mut *mut i8).offset(i as isize)) as i32)
                            != 0
                        {
                            text(s, *(&raw mut keys as *mut *mut i8).offset(i as isize))
                        } else {
                            fallback
                        };
                    let same: bool = ((if i < 2 {
                        ((strcmp(str(value), base) == 0) as i32)
                    } else {
                        (((flag(
                            options,
                            *(&raw mut names as *mut *mut i8).offset(i as isize),
                        ) as i32)
                            == (option(
                                s,
                                *(&raw mut keys as *mut *mut i8).offset(i as isize),
                                i == 3 || i == 7,
                            ) as i32)) as i32)
                    }) != 0);
                    if same {
                        unset(result, *(&raw mut names as *mut *mut i8).offset(i as isize));
                    } else {
                        put(
                            result,
                            *(&raw mut names as *mut *mut i8).offset(i as isize),
                            copy(value),
                        );
                    }
                }
                i += 1;
            }
        }
        if count(result) == 0 {
            unset(plane, c"options".as_ptr().cast_mut());
        }
    }
    if !get(changes, c"material".as_ptr().cast_mut()).is_null() {
        let name: *mut i8 = text(changes, c"material".as_ptr().cast_mut());
        assign_surface(
            plan(),
            plane,
            c"surface".as_ptr().cast_mut(),
            if (is(plane, c"material".as_ptr().cast_mut(), name) as i32) != 0 {
                c"".as_ptr().cast_mut()
            } else {
                name
            },
        );
    }
    if !get(changes, c"framing".as_ptr().cast_mut()).is_null() {
        setstr(
            plane,
            c"framing".as_ptr().cast_mut(),
            text(changes, c"framing".as_ptr().cast_mut()),
        );
    }
    if !get(changes, c"rafterDepth".as_ptr().cast_mut()).is_null() {
        setnum(
            plane,
            c"rafterDepth".as_ptr().cast_mut(),
            num(changes, c"rafterDepth".as_ptr().cast_mut()),
        );
    }
}

unsafe fn plane_property(o: *mut Json, all: bool) -> bool {
    let temp: *mut Json = node(OBJECT);
    let m: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let s: *mut Json = settings(plan());
    let values: *mut Json = copy(o);
    let mut lock: *mut i8 = if (*(&raw mut app.roof_preset.lock as *mut i8) as i32) != 0 {
        (&raw mut app.roof_preset.lock as *mut i8)
    } else {
        c"baseline".as_ptr().cast_mut()
    };
    setstr(values, c"lock".as_ptr().cast_mut(), lock);
    let paint: *mut i8 = surface_override(plan(), o, c"surface".as_ptr().cast_mut());
    if (*paint as i32) != 0 || (*text(o, c"material".as_ptr().cast_mut())) == 0 {
        setstr(
            values,
            c"material".as_ptr().cast_mut(),
            if (*paint as i32) != 0 {
                paint
            } else {
                roof_cover(s, num(o, c"pitch".as_ptr().cast_mut()))
            },
        );
    }
    if get(o, c"framing".as_ptr().cast_mut()).is_null() {
        setstr(
            values,
            c"framing".as_ptr().cast_mut(),
            if (is(
                s,
                c"roofFraming".as_ptr().cast_mut(),
                c"trusses".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"trusses".as_ptr().cast_mut()
            } else {
                c"rafters".as_ptr().cast_mut()
            },
        );
    }
    let mut e: RoofEdit = RoofEdit {
        plane: copy(o),
        values: values,
        all: all,
        ..zeroed()
    };
    if all {
        e.steps =
            (resize(null_mut::<c_void>(), 512usize * size_of::<RoofChange>()) as *mut RoofChange);
    }
    let plate: f64 = if (visiting_specs() as i32) != 0 {
        (f32::NAN as f64)
    } else {
        plate_elevation(o)
    };
    if (fpclassify(2, 1, -1i32, -2i32, 0, plate as f64) <= 0) {
        plan_length(&raw mut e.plate as *mut i8, plate, plan());
    } else {
        strcpy(&raw mut e.plate as *mut i8, c"N/A".as_ptr().cast_mut());
    }
    slope_values(&raw mut e, null_mut::<c_void>(), null_mut::<Json>());
    let mut f: [Setting; 31] = [
        Setting {
            page: wide_ptr!("General"),
            path: c"lock".as_ptr().cast_mut(),
            label: wide_ptr!("Hold fixed"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"baseline=Baseline|ridge=Ridge|fascia=Fascia|pitch=Pitch"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: 6.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"baseHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Baseline height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"ridge".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"fascia".as_ptr().cast_mut(),
            label: wide_ptr!("Fascia height"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -1000000.0f64,
            max: 1000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"overhang".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang from baseline"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"raise".as_ptr().cast_mut(),
            label: wide_ptr!("Raise or lower"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"roofPitchDegrees".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch in degrees"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofPitchDegrees".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("General"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.angle as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Vertical structure depth"),
            type_: POSITIVE,
            initial: 8.75f64,
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"rafterDepth".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter or top chord depth"),
            type_: POSITIVE,
            initial: number(s, c"rafterDepth".as_ptr().cast_mut(), 7.25f64),
            min: 0.1f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"framing".as_ptr().cast_mut(),
            label: wide_ptr!("Framing"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"rafters=Rafters|trusses=Trusses".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"material".as_ptr().cast_mut(),
            label: wide_ptr!("Roof material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_retainRoof".as_ptr().cast_mut(),
            label: wide_ptr!("Retain roof framing"),
            type_: CHECK_BOX,
            initial: frame_retained(plan(), FRAME_ROOF, o) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_squareThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Structure thickness"),
            type_: POSITIVE,
            initial: 8.75f64,
            min: 0.5f64,
            max: 48.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_plate".as_ptr().cast_mut(),
            label: wide_ptr!("Top of plate"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.plate as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Structure"),
            path: c"_edited".as_ptr().cast_mut(),
            label: wide_ptr!("Mark as edited"),
            type_: CHECK_BOX,
            initial: flag(o, c"edited".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.soffit".as_ptr().cast_mut(),
            label: wide_ptr!("Soffit style"),
            type_: CHOICE,
            initial: (if (is(
                s,
                c"soffit".as_ptr().cast_mut(),
                c"sloped".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                0
            }) as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"boxed=Boxed|sloped=Sloped".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.cut".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter cut"),
            type_: CHOICE,
            initial: (if (is(
                s,
                c"roofCut".as_ptr().cast_mut(),
                c"square".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                0
            }) as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"plumb=Plumb|square=Square".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.flushEave".as_ptr().cast_mut(),
            label: wide_ptr!("Flush eave"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofFlushEave".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.gutters".as_ptr().cast_mut(),
            label: wide_ptr!("Gutters"),
            type_: CHECK_BOX,
            initial: option(s, c"gutters".as_ptr().cast_mut(), true) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.frieze".as_ptr().cast_mut(),
            label: wide_ptr!("Frieze"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofFrieze".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.shadowBoards".as_ptr().cast_mut(),
            label: wide_ptr!("Shadow boards"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofShadowBoards".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.rafterTails".as_ptr().cast_mut(),
            label: wide_ptr!("Rafter tails"),
            type_: CHECK_BOX,
            initial: flag(s, c"roofRafterTails".as_ptr().cast_mut()) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"options.ridgeCaps".as_ptr().cast_mut(),
            label: wide_ptr!("Ridge caps"),
            type_: CHECK_BOX,
            initial: option(s, c"roofRidgeCaps".as_ptr().cast_mut(), true) as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Details"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Use Build Roof defaults"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_perimeter".as_ptr().cast_mut(),
            label: wide_ptr!("Perimeter"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.perimeter as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Projected area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.area as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_surface".as_ptr().cast_mut(),
            label: wide_ptr!("Roof surface area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.surface as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_eaves".as_ptr().cast_mut(),
            label: wide_ptr!("Projected overhang area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.eaves as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Measurements"),
            path: c"_eaveSurface".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.eave_surface as *mut i8,
            ..zeroed()
        },
    ];
    if !all && !flag(o, c"auto".as_ptr().cast_mut()) && !flag(o, c"edited".as_ptr().cast_mut()) {
        (*(&raw mut f as *mut Setting).offset(16isize)) = Setting {
            page: wide_ptr!("Structure"),
            path: c"_kind".as_ptr().cast_mut(),
            label: wide_ptr!("Kind"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Manual roof plane".as_ptr().cast_mut(),
            ..zeroed()
        };
    }
    let mut ui: Inspector = Inspector {
        title: if (all as i32) != 0 {
            wide_ptr!("Edit All Roof Planes")
        } else {
            wide_ptr!("Roof Plane Specification")
        },
        target: temp,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32),
        defaults: values,
        context: &raw mut e as *mut c_void,
        on_edit: roof_changed as *mut c_void,
        ..zeroed()
    };
    e.ui = &raw mut ui;
    let apply: bool = inspect_settings(&raw mut ui);
    if apply {
        let mut ok: bool = true;
        if !get(temp, c"lock".as_ptr().cast_mut()).is_null() {
            lock = text(temp, c"lock".as_ptr().cast_mut());
        }
        if !get(temp, c"roofPitchDegrees".as_ptr().cast_mut()).is_null() {
            setbool(
                s,
                c"roofPitchDegrees".as_ptr().cast_mut(),
                flag(temp, c"roofPitchDegrees".as_ptr().cast_mut()),
            );
        }
        let planes: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(planes) {
                {
                    let plane: *mut Json = at(planes, i);
                    if (!all && plane != o)
                        || !get(plane, c"dormerId".as_ptr().cast_mut()).is_null()
                        || ((all as i32) != 0 && (item_locked(plane) as i32) != 0)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    let original: u64 = json_stamp(0u64, plane);
                    if all {
                        {
                            let mut j: i32 = 0;
                            while (j < e.n && (ok as i32) != 0) {
                                ok = apply_slope(plane, *e.steps.offset(j as isize));
                                j += 1;
                            }
                        }
                    } else if e.dirty {
                        merge_fields(plane, get(temp, c"_roofGeometry".as_ptr().cast_mut()));
                    } else if visiting_specs() {
                        {
                            let mut j: i32 = 0;
                            while (j < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)
                                && (ok as i32) != 0)
                            {
                                {
                                    let key: *mut i8 = *(&raw mut roof_dimensions as *mut *mut i8)
                                        .offset(j as isize);
                                    if !get(temp, key).is_null() {
                                        ok = apply_slope(
                                            plane,
                                            slope_change(j, num(temp, key), lock),
                                        );
                                    }
                                }
                                j += 1;
                            }
                        }
                    }
                    if !ok {
                        break 'cycle1;
                    }
                    apply_roof_options(plane, temp);
                    if !get(temp, c"_retainRoof".as_ptr().cast_mut()).is_null()
                        && (frame_retained(plan(), FRAME_ROOF, plane) as i32)
                            != (flag(temp, c"_retainRoof".as_ptr().cast_mut()) as i32)
                    {
                        ok = retain_frame(
                            plan(),
                            FRAME_ROOF,
                            plane,
                            flag(temp, c"_retainRoof".as_ptr().cast_mut()),
                        );
                        if !ok {
                            break 'cycle1;
                        }
                    }
                    if json_stamp(0u64, plane) != original {
                        mark_plane(plan(), plane);
                    }
                    if !get(temp, c"_edited".as_ptr().cast_mut()).is_null()
                        && ((flag(plane, c"auto".as_ptr().cast_mut()) as i32) != 0
                            || (flag(plane, c"edited".as_ptr().cast_mut()) as i32) != 0)
                    {
                        if flag(temp, c"_edited".as_ptr().cast_mut()) {
                            mark_plane(plan(), plane);
                        } else {
                            setbool(plane, c"auto".as_ptr().cast_mut(), true);
                            unset(plane, c"edited".as_ptr().cast_mut());
                        }
                    }
                }
                i += 1;
            }
        }
        if (ok as i32) != 0
            && !visiting_specs()
            && !get(temp, c"lock".as_ptr().cast_mut()).is_null()
        {
            snprintf(
                &raw mut app.roof_preset.lock as *mut i8,
                size_of::<[i8; 16]>(),
                c"%s".as_ptr().cast_mut(),
                lock,
            );
        }
        changed(ok);
    }
    free(e.steps as *mut c_void);
    drop(e.plane);
    drop(values);
    release_finish_choices(m);
    drop(temp);
    return apply;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoofOpening {
    pub item: *mut Json,
    pub roof: *mut Json,
    pub defaults: *mut Json,
    pub dormer: bool,
    pub last_pitch: f64,
    pub roof_text: [i8; 160],
    pub fit: [i8; 256],
}
unsafe fn pitch_summary(out: *mut i8, pitch: f64) {
    if flag(settings(plan()), c"roofPitchDegrees".as_ptr().cast_mut()) {
        snprintf(
            out,
            48usize,
            c"%.2f degrees".as_ptr().cast_mut(),
            (atan(pitch / 12.0f64) * 180.0f64) / 3.141592653589793f64,
        );
    } else {
        snprintf(out, 48usize, c"%.5g in 12".as_ptr().cast_mut(), pitch);
    }
}

unsafe fn dormer_dimensions(
    h: *mut c_void,
    e: *mut RoofOpening,
    draft: *mut Json,
    edits: *mut Json,
) {
    let def: f64 = dormer_pitch(draft);
    let pitch: f64 = number(draft, c"pitch".as_ptr().cast_mut(), (*e).last_pitch);
    if (*e).last_pitch != def && fabs(pitch - (*e).last_pitch) < 1e-07f64 {
        setnum(edits, c"pitch".as_ptr().cast_mut(), def);
        setnum(draft, c"pitch".as_ptr().cast_mut(), def);
        refresh_inspector_field(h, c"pitch".as_ptr().cast_mut());
    }
    if (*e).last_pitch != def {
        let mut keys: [*mut i8; 2] = [
            c"upperPitch".as_ptr().cast_mut(),
            c"inFromEave".as_ptr().cast_mut(),
        ];
        let mansard: bool = is(
            draft,
            c"type".as_ptr().cast_mut(),
            c"mansard".as_ptr().cast_mut(),
        );
        {
            let mut i: i32 = 0;
            while i < 2 {
                if get(draft, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                    setnum(
                        (*e).defaults,
                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                        (if i != 0 {
                            (if (mansard as i32) != 0 { 14 } else { 18 })
                        } else {
                            (if (mansard as i32) != 0 { 4 } else { 5 })
                        }) as f64,
                    );
                    refresh_inspector_field(h, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                }
                i += 1;
            }
        }
    }
    (*e).last_pitch = def;
    let two: bool = (is(
        draft,
        c"type".as_ptr().cast_mut(),
        c"mansard".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            draft,
            c"type".as_ptr().cast_mut(),
            c"gambrel".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    enable_inspector_field(h, c"upperPitch".as_ptr().cast_mut(), two);
    enable_inspector_field(h, c"inFromEave".as_ptr().cast_mut(), two);
    if (*e).roof.is_null() {
        strcpy(
            &raw mut (*e).fit as *mut i8,
            c"Move the dormer onto a roof plane.".as_ptr().cast_mut(),
        );
    } else if num((*e).roof, c"pitch".as_ptr().cast_mut()) < 2.0f64 {
        strcpy(
            &raw mut (*e).fit as *mut i8,
            c"This roof is too flat for a dormer.".as_ptr().cast_mut(),
        );
    } else if (is(
        draft,
        c"type".as_ptr().cast_mut(),
        c"shed".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && num(draft, c"pitch".as_ptr().cast_mut())
            >= num((*e).roof, c"pitch".as_ptr().cast_mut()) - 1.0f64
    {
        strcpy(
            &raw mut (*e).fit as *mut i8,
            c"A shed dormer needs a lower pitch than its roof."
                .as_ptr()
                .cast_mut(),
        );
    } else {
        let d: *mut Json = dormer_model(plan(), draft, (*e).roof);
        if d.is_null() {
            strcpy(
                &raw mut (*e).fit as *mut i8,
                c"The dormer does not fit here.".as_ptr().cast_mut(),
            );
        } else if !is(
            d,
            c"type".as_ptr().cast_mut(),
            text(draft, c"type".as_ptr().cast_mut()),
        ) {
            snprintf(
                &raw mut (*e).fit as *mut i8,
                size_of::<[i8; 256]>(),
                c"Built as a %s dormer. Too short for hips."
                    .as_ptr()
                    .cast_mut(),
                text(d, c"type".as_ptr().cast_mut()),
            );
        } else if num(d, c"wallHeight".as_ptr().cast_mut())
            < num(draft, c"wallHeight".as_ptr().cast_mut()) - 0.05f64
            || num(d, c"pitch".as_ptr().cast_mut())
                < num(draft, c"pitch".as_ptr().cast_mut()) - 0.05f64
        {
            let mut high: [i8; 64] = [0; 64];
            let mut slope: [i8; 48] = [0; 48];
            plan_length(
                &raw mut high as *mut i8,
                num(d, c"wallHeight".as_ptr().cast_mut()),
                plan(),
            );
            pitch_summary(
                &raw mut slope as *mut i8,
                num(d, c"pitch".as_ptr().cast_mut()),
            );
            snprintf(
                &raw mut (*e).fit as *mut i8,
                size_of::<[i8; 256]>(),
                c"Built %s high at %s to stay under the ridge."
                    .as_ptr()
                    .cast_mut(),
                &raw mut high as *mut i8,
                &raw mut slope as *mut i8,
            );
        } else {
            strcpy(
                &raw mut (*e).fit as *mut i8,
                c"Fits at the specified height and pitch."
                    .as_ptr()
                    .cast_mut(),
            );
        }
        drop(d);
    }
    refresh_inspector_field(h, c"_fit".as_ptr().cast_mut());
}

unsafe extern "C" fn roof_opening_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let e: *mut RoofOpening = context as *mut RoofOpening;
    let draft: *mut Json = copy((*e).item);
    merge_fields(draft, edits);
    if (*e).dormer {
        dormer_dimensions(h, e, draft, edits);
    } else {
        let circle: bool = is(
            draft,
            c"shape".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        );
        let hole: bool = flag(draft, c"hole".as_ptr().cast_mut());
        enable_inspector_field(h, c"length".as_ptr().cast_mut(), !circle);
        enable_inspector_field(h, c"curb".as_ptr().cast_mut(), !hole);
        enable_inspector_field(h, c"_frame".as_ptr().cast_mut(), !hole);
        enable_inspector_field(h, c"_glass".as_ptr().cast_mut(), !hole);
        if (circle as i32) != 0
            && num(draft, c"length".as_ptr().cast_mut()) != num(draft, c"width".as_ptr().cast_mut())
        {
            setnum(
                edits,
                c"length".as_ptr().cast_mut(),
                num(draft, c"width".as_ptr().cast_mut()),
            );
            refresh_inspector_field(h, c"length".as_ptr().cast_mut());
        }
    }
    drop(draft);
}

unsafe fn edit_roof_opening(o: *mut Json, dormer: bool) {
    let p: *mut Json = plan();
    let values: *mut Json = copy(o);
    let changes: *mut Json = node(OBJECT);
    let m: *mut Json = finish_choices(
        (if (dormer as i32) != 0 {
            c"Match exterior walls".as_ptr().cast_mut()
        } else {
            null_mut::<i8>()
        }),
        c"".as_ptr().cast_mut(),
    );
    let dp: f64 = dormer_pitch(o);
    let mut e: RoofOpening = RoofOpening {
        item: o,
        defaults: values,
        dormer: dormer,
        last_pitch: dp,
        ..zeroed()
    };
    if !visiting_specs() {
        e.roof = roof_at(
            p,
            text(o, c"levelId".as_ptr().cast_mut()),
            pt(
                o,
                if (dormer as i32) != 0 {
                    c"at".as_ptr().cast_mut()
                } else {
                    c"center".as_ptr().cast_mut()
                },
            ),
            text(o, c"planeId".as_ptr().cast_mut()),
        );
        if !e.roof.is_null() {
            pitch_summary(
                &raw mut e.roof_text as *mut i8,
                num(e.roof, c"pitch".as_ptr().cast_mut()),
            );
        } else {
            strcpy(
                &raw mut e.roof_text as *mut i8,
                c"Move onto a roof plane.".as_ptr().cast_mut(),
            );
        }
    }
    let mut fields: [*mut i8; 3] = [
        c"_walls".as_ptr().cast_mut(),
        c"_frame".as_ptr().cast_mut(),
        c"_glass".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = if (dormer as i32) != 0 { 0 } else { 1 };
        while (j < (if (dormer as i32) != 0 { 1 } else { 3 })) {
            {
                let slot: *mut i8 =
                    (*(&raw mut fields as *mut *mut i8).offset(j as isize)).offset(1isize);
                let mut name: *mut i8 = surface_override(p, o, slot);
                if (*name) == 0 && !dormer {
                    name = surface_default(app.lib, p, o, slot);
                }
                setstr(
                    values,
                    *(&raw mut fields as *mut *mut i8).offset(j as isize),
                    name,
                );
            }
            j += 1;
        }
    }
    let mut f: [Setting; 13] = [
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Roof style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"gable=Gable|hip=Hip|shed=Shed|gambrel=Gambrel|mansard=Mansard|barrel=Barrel"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 66.0f64,
            min: 12.0f64,
            max: 2400.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"wallHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Wall height"),
            type_: POSITIVE,
            initial: 48.0f64,
            min: 12.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: dp,
            min: 0.5f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"overhang".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang"),
            type_: DISTANCE,
            initial: 6.0f64,
            min: 0.0f64,
            max: 240.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"floating".as_ptr().cast_mut(),
            label: wide_ptr!("Floating dormer"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"_roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof pitch"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.roof_text as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"_fit".as_ptr().cast_mut(),
            label: wide_ptr!("Fit"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.fit as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Dormer"),
            path: c"_walls".as_ptr().cast_mut(),
            label: wide_ptr!("Wall material"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
        Setting {
            page: wide_ptr!("Upper pitch"),
            path: c"upperPitch".as_ptr().cast_mut(),
            label: wide_ptr!("Pitch"),
            type_: ROOF_PITCH,
            initial: (if (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"mansard".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                4
            } else {
                5
            }) as f64,
            min: 0.5f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Upper pitch"),
            path: c"inFromEave".as_ptr().cast_mut(),
            label: wide_ptr!("In from eave"),
            type_: POSITIVE,
            initial: (if (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"mansard".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                14
            } else {
                18
            }) as f64,
            min: 1.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Window"),
            path: c"windowWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: DISTANCE,
            initial: 36.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Window"),
            path: c"windowHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: DISTANCE,
            initial: 30.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
    ];
    let mut g: [Setting; 9] = [
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"shape".as_ptr().cast_mut(),
            label: wide_ptr!("Shape"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"rect=Rectangular|circle=Circular|oval=Oval"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width or diameter"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 1.0f64,
            max: 2400.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Length up slope"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 1.0f64,
            max: 2400.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"curb".as_ptr().cast_mut(),
            label: wide_ptr!("Curb height"),
            type_: DISTANCE,
            initial: 5.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"shaft".as_ptr().cast_mut(),
            label: wide_ptr!("Create shaft to room below"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"hole".as_ptr().cast_mut(),
            label: wide_ptr!("Roof hole only"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Skylight"),
            path: c"_roof".as_ptr().cast_mut(),
            label: wide_ptr!("Roof pitch"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut e.roof_text as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_frame".as_ptr().cast_mut(),
            label: wide_ptr!("Frame"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_glass".as_ptr().cast_mut(),
            label: wide_ptr!("Glass"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: m,
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (dormer as i32) != 0 {
            wide_ptr!("Dormer Specification")
        } else {
            wide_ptr!("Skylight Specification")
        },
        target: changes,
        fields: if (dormer as i32) != 0 {
            (&raw mut f as *mut Setting)
        } else {
            (&raw mut g as *mut Setting)
        },
        count: (if (dormer as i32) != 0 {
            ((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32)
        } else {
            ((size_of::<[Setting; 9]>() / size_of::<Setting>()) as i32)
        }),
        defaults: values,
        context: &raw mut e as *mut c_void,
        on_edit: roof_opening_changed as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let mut ok: bool = true;
        {
            let mut i: i32 = 0;
            'cycle2: while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if get(
                        changes,
                        *(&raw mut fields as *mut *mut i8).offset(i as isize),
                    )
                    .is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let slot: *mut i8 =
                        (*(&raw mut fields as *mut *mut i8).offset(i as isize)).offset(1isize);
                    let mut val: *mut i8 = text(
                        changes,
                        *(&raw mut fields as *mut *mut i8).offset(i as isize),
                    );
                    if !dormer && strcmp(val, surface_default(app.lib, p, o, slot)) == 0 {
                        val = c"".as_ptr().cast_mut();
                    }
                    ok = (assign_surface(p, o, slot, val) as i32) != 0 && (ok as i32) != 0;
                    unset(
                        changes,
                        *(&raw mut fields as *mut *mut i8).offset(i as isize),
                    );
                }
                i += 1;
            }
        }
        let old: f64 = number(o, c"pitch".as_ptr().cast_mut(), dp);
        merge_fields(o, changes);
        if (dormer as i32) != 0 && (visiting_specs() as i32) != 0 {
            update_dormer_pitch(o, dp, old);
        }
        if !dormer
            && (is(
                o,
                c"shape".as_ptr().cast_mut(),
                c"circle".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            setnum(
                o,
                c"length".as_ptr().cast_mut(),
                num(o, c"width".as_ptr().cast_mut()),
            );
        }
        changed(ok);
    }
    drop(values);
    drop(changes);
    release_finish_choices(m);
}

#[no_mangle]
pub unsafe extern "C" fn roof_specification(mut o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    let p: *mut Json = plan();
    if find_id(get(p, c"roofPlanes".as_ptr().cast_mut()), id(o)) == o {
        if !get(o, c"dormerId".as_ptr().cast_mut()).is_null() {
            o = find_id(
                get(p, c"dormers".as_ptr().cast_mut()),
                text(o, c"dormerId".as_ptr().cast_mut()),
            );
        } else {
            plane_property(o, false);
            return true;
        }
    }
    if o.is_null() {
        return false;
    }
    let dormer: bool = find_id(get(p, c"dormers".as_ptr().cast_mut()), id(o)) == o;
    let sky: bool = find_id(get(p, c"skylights".as_ptr().cast_mut()), id(o)) == o;
    if !sky && !dormer && find_id(get(p, c"gableLines".as_ptr().cast_mut()), id(o)) != o {
        return false;
    }
    if (dormer as i32) != 0 || (sky as i32) != 0 {
        edit_roof_opening(o, dormer);
    } else {
        let mut h: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Gable"),
                path: c"pitch".as_ptr().cast_mut(),
                label: wide_ptr!("Pitch"),
                type_: ROOF_PITCH,
                initial: number(settings(p), c"roofPitch".as_ptr().cast_mut(), 6.0f64),
                min: 0.5f64,
                max: 120.0f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Gable"),
                path: c"overhang".as_ptr().cast_mut(),
                label: wide_ptr!("Overhang"),
                type_: DISTANCE,
                initial: number(settings(p), c"gableOverhang".as_ptr().cast_mut(), 12.0f64),
                min: 0.0f64,
                max: 1200.0f64,
                ..zeroed()
            },
        ];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Gable Line"),
            target: o,
            fields: &raw mut h as *mut Setting,
            count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
            ..zeroed()
        };
        if inspect_settings(&raw mut ui) {
            changed(true);
        }
    }
    return true;
}

/* Use the same mitered footprint as the roof generator. Ceiling planes
instead start on a room's inside face. */

unsafe fn plan_border(i: i32, e: *mut Border) -> bool {
    let s: Stretch = *app.faces.edge.offset(i as isize);
    let left: bool = covered_room(plan(), &raw mut app.faces, s.left, false);
    let right: bool = covered_room(plan(), &raw mut app.faces, s.right, false);
    if (left as i32) == (right as i32) {
        return false;
    }
    (*e) = Border {
        a: if (left as i32) != 0 { s.a } else { s.b },
        b: if (left as i32) != 0 { s.b } else { s.a },
        wall: s.wall,
        ..zeroed()
    };
    return true;
}

unsafe fn plane_pick(q: V, a: V, b: V, corner: *mut f64, edge: *mut f64, out: *mut V) {
    let d: f64 = dist(q, a);
    if d < (*corner) {
        (*corner) = d;
        (*out) = a;
        (*edge) = 0.0f64;
        return;
    }
    if (*edge) == 0.0 {
        return;
    }
    let t: f64 = dist(q, closest(q, a, b));
    if t < (*edge) {
        let dir: V = unit(sub(b, a));
        (*out) = add(
            a,
            mul(dir, clamp(round(dot(sub(q, a), dir)), 0.0f64, dist(a, b))),
        );
        (*edge) = t;
    }
}

#[no_mangle]
pub unsafe extern "C" fn plane_snap(q: V, ceiling: bool, out: *mut V) -> bool {
    let radius: f64 = 10.0f64 / fmax(0.01f64, tool_zoom());
    let mut corner: f64 = radius;
    let mut edge: f64 = radius * 0.8f64;
    if ceiling {
        {
            let mut i: i32 = 0;
            while i < app.faces.n {
                {
                    let r: *mut Room = app.faces.room.offset(i as isize);
                    {
                        let mut j: i32 = 0;
                        while j < (*r).n {
                            plane_pick(
                                q,
                                *(*r).p.offset(j as isize),
                                *(*r).p.offset(((j + 1) % (*r).n) as isize),
                                &raw mut corner,
                                &raw mut edge,
                                out,
                            );
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    } else {
        {
            let mut i: i32 = 0;
            'cycle3: while i < app.faces.edges {
                {
                    let mut e: Border = zeroed::<Border>();
                    if !plan_border(i, &raw mut e) {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    let offset: V = mul(
                        perp(edge_dir(e)),
                        num(e.wall, c"thickness".as_ptr().cast_mut()) * (-0.5f64),
                    );
                    let mut x: V = add(e.a, offset);
                    let mut y: V = add(e.b, offset);
                    if dist(q, closest(q, x, y))
                        > radius + num(e.wall, c"thickness".as_ptr().cast_mut()) * 3.0f64
                    {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < app.faces.edges {
                            {
                                if j == i {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let t: Stretch = *app.faces.edge.offset(j as isize);
                                if dist(t.a, e.a) > 0.01f64
                                    && dist(t.b, e.a) > 0.01f64
                                    && dist(t.a, e.b) > 0.01f64
                                    && dist(t.b, e.b) > 0.01f64
                                {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let mut other: Border = zeroed::<Border>();
                                if !plan_border(j, &raw mut other) {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                if dist(other.b, e.a) < 0.01f64 {
                                    x = border_corner(other, e);
                                }
                                if dist(other.a, e.b) < 0.01f64 {
                                    y = border_corner(e, other);
                                }
                            }
                            j += 1;
                        }
                    }
                    plane_pick(q, x, y, &raw mut corner, &raw mut edge, out);
                }
                i += 1;
            }
        }
    }
    return corner < radius || edge < radius * 0.8f64;
}

#[no_mangle]
pub unsafe extern "C" fn gable_target(a: V, b: V, freehand: bool) -> V {
    if freehand {
        return b;
    }
    let mut best: f64 = 160.0f64;
    let mut p: V = b;
    {
        let mut i: i32 = 0;
        'cycle1: while i < app.faces.edges {
            {
                let mut e: Border = zeroed::<Border>();
                if !plan_border(i, &raw mut e) || dist(e.a, e.b) < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let dir: V = edge_dir(e);
                let offset: V = mul(
                    perp(dir),
                    (-num(e.wall, c"thickness".as_ptr().cast_mut())) * 0.5f64,
                );
                let d: f64 = dist(a, closest(a, add(e.a, offset), add(e.b, offset)));
                if d >= best {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                best = d;
                p = add(a, mul(dir, dot(sub(b, a), dir)));
            }
            i += 1;
        }
    }
    return rounded_point(p);
}

unsafe fn manual_plane(a: V, b: V, q: V) -> *mut Json {
    let d: f64 = dist(a, b);
    if d < 6.0f64 {
        return null_mut::<Json>();
    }
    let mut u: V = perp(unit(sub(b, a)));
    let mut h: f64 = dot(sub(q, a), u);
    if h < 0.0f64 {
        u = mul(u, -1i32 as f64);
        h = -h;
    }
    if h < 6.0f64 {
        return null_mut::<Json>();
    }
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let ring: *mut Json = node(ARRAY);
    let over: f64 = plane_overhang();
    let pitch: f64 = plane_pitch();
    push(ring, point(sub(a, mul(u, over))));
    push(ring, point(sub(b, mul(u, over))));
    push(ring, point(add(b, mul(u, h))));
    push(ring, point(add(a, mul(u, h))));
    if !normalize_outline(ring) {
        drop(ring);
        return null_mut::<Json>();
    }
    let l: *mut Json = floor_data();
    let mut z: f64 = num(l, c"elevation".as_ptr().cast_mut())
        + num(l, c"height".as_ptr().cast_mut())
        + square_depth(s, number(s, c"roofPitch".as_ptr().cast_mut(), 6.0f64))
        + rise_allowance(s);
    let w: *mut Json = nearest_wall(center_of(a, b), 18.0f64, null_mut::<Json>());
    if !w.is_null() {
        z += wall_top(
            w,
            dist(
                pt(w, c"a".as_ptr().cast_mut()),
                closest(
                    center_of(a, b),
                    pt(w, c"a".as_ptr().cast_mut()),
                    pt(w, c"b".as_ptr().cast_mut()),
                ),
            ),
        ) - num(l, c"height".as_ptr().cast_mut());
    }
    let under: *mut Json = roof_at(p, level_id(), a, null_mut::<i8>());
    if !under.is_null() {
        z = roof_z(under, a);
    }
    let o: *mut Json = roof_data(s, level_id(), a, b, u, z, pitch, ring);
    let r: *mut Json = create(p, c"roofPlanes".as_ptr().cast_mut(), level_id());
    merge_fields(r, o);
    drop(o);
    setbool(r, c"auto".as_ptr().cast_mut(), false);
    return r;
}

#[no_mangle]
pub unsafe extern "C" fn dormer_pitch(o: *mut Json) -> f64 {
    return (if (is(o, c"type".as_ptr().cast_mut(), c"shed".as_ptr().cast_mut()) as i32) != 0 {
        3
    } else {
        (if (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"gambrel".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            16
        } else {
            (if (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"mansard".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                20
            } else {
                (if (is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    c"barrel".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    12
                } else {
                    8
                })
            })
        })
    }) as f64;
}

#[no_mangle]
pub unsafe extern "C" fn update_dormer_pitch(o: *mut Json, old_default: f64, old_pitch: f64) {
    if !o.is_null()
        && old_pitch == old_default
        && dormer_pitch(o) != old_default
        && number(o, c"pitch".as_ptr().cast_mut(), old_pitch) == old_pitch
    {
        setnum(o, c"pitch".as_ptr().cast_mut(), dormer_pitch(o));
    }
}

#[no_mangle]
pub unsafe extern "C" fn plane_pitch() -> f64 {
    if app.variant == CEILING_PLANE {
        return if (app.roof_preset.ceiling_pitch_set as i32) != 0 {
            app.roof_preset.ceiling_pitch
        } else {
            clamp(
                number(settings(plan()), c"roofPitch".as_ptr().cast_mut(), 6.0f64),
                0.0f64,
                24.0f64,
            )
        };
    }
    return if (app.roof_preset.pitch_set as i32) != 0 {
        app.roof_preset.pitch
    } else {
        number(settings(plan()), c"roofPitch".as_ptr().cast_mut(), 6.0f64)
    };
}

#[no_mangle]
pub unsafe extern "C" fn plane_overhang() -> f64 {
    return if (app.roof_preset.overhang_set as i32) != 0 {
        app.roof_preset.overhang
    } else {
        number(
            settings(plan()),
            c"eaveOverhang".as_ptr().cast_mut(),
            18.0f64,
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn roof_placement() -> bool {
    return app.variant == DORMER
        || app.variant == FLOAT_DORMER
        || app.variant == SKY_LIGHT
        || app.variant == ROOF_HOLE
        || app.variant == ROOF_PLANE
        || app.variant == CEILING_PLANE;
}

unsafe fn edit_roof_preset(reset: bool) {
    let plane: bool = app.variant == ROOF_PLANE || app.variant == CEILING_PLANE;
    let dormer: bool = app.variant == DORMER || app.variant == FLOAT_DORMER;
    if dormer {
        if !reset {
            plan_defaults(wide_ptr!("Dormer"));
        }
        return;
    }
    if !roof_placement() {
        return;
    }
    if reset {
        if app.variant == CEILING_PLANE {
            app.roof_preset.ceiling_pitch_set = false;
        } else if plane {
            app.roof_preset.pitch_set = false;
            app.roof_preset.overhang_set = false;
        } else {
            (*(&raw mut app.roof_preset.shape as *mut i8).offset(0isize)) = 0 as i8;
            app.roof_preset.shaft = false;
        }
    } else {
        let o: *mut Json = node(OBJECT);
        let mut pf: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Plane"),
                path: c"pitch".as_ptr().cast_mut(),
                label: wide_ptr!("Pitch"),
                type_: ROOF_PITCH,
                initial: plane_pitch(),
                min: 0.0f64,
                max: (if app.variant == CEILING_PLANE {
                    24
                } else {
                    120
                }) as f64,
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Plane"),
                path: c"overhang".as_ptr().cast_mut(),
                label: wide_ptr!("Eave overhang"),
                type_: DISTANCE,
                initial: plane_overhang(),
                min: 0.0f64,
                max: 1200.0f64,
                ..zeroed()
            },
        ];
        let mut sf: [Setting; 2] = [
            Setting {
                page: wide_ptr!("Opening"),
                path: c"shape".as_ptr().cast_mut(),
                label: wide_ptr!("Shape"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"rect=Rectangular|circle=Circular|oval=Oval"
                    .as_ptr()
                    .cast_mut(),
                ..zeroed()
            },
            Setting {
                page: wide_ptr!("Opening"),
                path: c"shaft".as_ptr().cast_mut(),
                label: wide_ptr!("Create shaft to room below"),
                type_: CHECK_BOX,
                initial: app.roof_preset.shaft as i32 as f64,
                ..zeroed()
            },
        ];
        if !plane && (*(&raw mut app.roof_preset.shape as *mut i8) as i32) != 0 {
            setstr(
                o,
                c"shape".as_ptr().cast_mut(),
                &raw mut app.roof_preset.shape as *mut i8,
            );
        }
        let mut ui: Inspector = Inspector {
            title: if app.variant == ROOF_PLANE {
                wide_ptr!("New Roof Planes")
            } else {
                (if app.variant == CEILING_PLANE {
                    wide_ptr!("New Ceiling Planes")
                } else {
                    (if app.variant == SKY_LIGHT {
                        wide_ptr!("New Skylights")
                    } else {
                        wide_ptr!("New Roof Holes")
                    })
                })
            },
            target: o,
            fields: if (plane as i32) != 0 {
                (&raw mut pf as *mut Setting)
            } else {
                (&raw mut sf as *mut Setting)
            },
            count: (if (plane as i32) != 0 {
                (if app.variant == ROOF_PLANE {
                    ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32)
                } else {
                    1
                })
            } else {
                ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32)
            }),
            ..zeroed()
        };
        if inspect_settings(&raw mut ui) {
            if !get(o, c"pitch".as_ptr().cast_mut()).is_null() && app.variant == CEILING_PLANE {
                app.roof_preset.ceiling_pitch = num(o, c"pitch".as_ptr().cast_mut());
                app.roof_preset.ceiling_pitch_set = true;
            } else if !get(o, c"pitch".as_ptr().cast_mut()).is_null() {
                app.roof_preset.pitch = num(o, c"pitch".as_ptr().cast_mut());
                app.roof_preset.pitch_set = true;
            }
            if !get(o, c"overhang".as_ptr().cast_mut()).is_null() {
                app.roof_preset.overhang = num(o, c"overhang".as_ptr().cast_mut());
                app.roof_preset.overhang_set = true;
            }
            if !get(o, c"shape".as_ptr().cast_mut()).is_null() {
                snprintf(
                    &raw mut app.roof_preset.shape as *mut i8,
                    size_of::<[i8; 12]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(o, c"shape".as_ptr().cast_mut()),
                );
            }
            if !get(o, c"shaft".as_ptr().cast_mut()).is_null() {
                app.roof_preset.shaft = flag(o, c"shaft".as_ptr().cast_mut());
            }
        }
        drop(o);
    }
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn roof_draft(a: V, b: V, plane: *mut *mut Json) -> *mut Json {
    let r: *mut Json = roof_at(plan(), level_id(), a, null_mut::<i8>());
    if !plane.is_null() {
        (*plane) = r;
    }
    let dormer: bool = app.variant == DORMER || app.variant == FLOAT_DORMER;
    if (r.is_null()
        || ((dormer as i32) != 0 && num(r, c"pitch".as_ptr().cast_mut()) < 2.0f64)
        || (!dormer && app.variant != SKY_LIGHT && app.variant != ROOF_HOLE))
    {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(o, c"planeId".as_ptr().cast_mut(), id(r));
    if dormer {
        let defaults: *mut Json = get(settings(plan()), c"roofDormerDefaults".as_ptr().cast_mut());
        let mut kind: *mut i8 = text(defaults, c"type".as_ptr().cast_mut());
        if !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"hip".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"shed".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"mansard".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"barrel".as_ptr().cast_mut(),
        ) && !is(
            defaults,
            c"type".as_ptr().cast_mut(),
            c"gambrel".as_ptr().cast_mut(),
        ) {
            kind = c"gable".as_ptr().cast_mut();
        }
        setpt(o, c"at".as_ptr().cast_mut(), a);
        setstr(o, c"type".as_ptr().cast_mut(), kind);
        setbool(
            o,
            c"floating".as_ptr().cast_mut(),
            app.variant == FLOAT_DORMER,
        );
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct RoofsRecord2531 {
            pub name: *mut i8,
            pub initial: f64,
            pub lo: f64,
            pub hi: f64,
        }
        let mut fields: [RoofsRecord2531; 8] = [
            RoofsRecord2531 {
                name: c"width".as_ptr().cast_mut(),
                initial: 66.0f64,
                lo: 24.0f64,
                hi: 360.0f64,
            },
            RoofsRecord2531 {
                name: c"wallHeight".as_ptr().cast_mut(),
                initial: 48.0f64,
                lo: 18.0f64,
                hi: 144.0f64,
            },
            RoofsRecord2531 {
                name: c"pitch".as_ptr().cast_mut(),
                initial: dormer_pitch(o),
                lo: 0.5f64,
                hi: 24.0f64,
            },
            RoofsRecord2531 {
                name: c"overhang".as_ptr().cast_mut(),
                initial: 6.0f64,
                lo: 0.0f64,
                hi: 36.0f64,
            },
            RoofsRecord2531 {
                name: c"windowWidth".as_ptr().cast_mut(),
                initial: 36.0f64,
                lo: 0.0f64,
                hi: 240.0f64,
            },
            RoofsRecord2531 {
                name: c"windowHeight".as_ptr().cast_mut(),
                initial: 30.0f64,
                lo: 0.0f64,
                hi: 120.0f64,
            },
            RoofsRecord2531 {
                name: c"upperPitch".as_ptr().cast_mut(),
                initial: 5.0f64,
                lo: 0.5f64,
                hi: 24.0f64,
            },
            RoofsRecord2531 {
                name: c"inFromEave".as_ptr().cast_mut(),
                initial: 18.0f64,
                lo: 2.0f64,
                hi: 120.0f64,
            },
        ];
        {
            let mut i: i32 = 0;
            'cycle1: while (i
                < ((size_of::<[RoofsRecord2531; 8]>() / size_of::<RoofsRecord2531>()) as i32))
            {
                {
                    let key: *mut i8 =
                        (*(&raw mut fields as *mut RoofsRecord2531).offset(i as isize)).name;
                    if i >= 6 && get(defaults, key).is_null() {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    setnum(
                        o,
                        key,
                        clamp(
                            number(
                                defaults,
                                key,
                                (*(&raw mut fields as *mut RoofsRecord2531).offset(i as isize))
                                    .initial,
                            ),
                            (*(&raw mut fields as *mut RoofsRecord2531).offset(i as isize)).lo,
                            (*(&raw mut fields as *mut RoofsRecord2531).offset(i as isize)).hi,
                        ),
                    );
                }
                i += 1;
            }
        }
    } else {
        let drag: bool = dist(a, b) >= 6.0f64;
        let hole: bool = app.variant == ROOF_HOLE;
        let d: V = sub(b, a);
        let up: V = pt(r, c"up".as_ptr().cast_mut());
        let w: f64 = if (drag as i32) != 0 {
            fmax(8.0f64, round(fabs(dot(d, perp(up)))))
        } else {
            24.0f64
        };
        let h: f64 = if (drag as i32) != 0 {
            fmax(
                8.0f64,
                round(
                    fabs(dot(d, up))
                        * hypot(1.0f64, num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64),
                ),
            )
        } else {
            24.0f64
        };
        setpt(
            o,
            c"center".as_ptr().cast_mut(),
            if (drag as i32) != 0 {
                center_of(a, b)
            } else {
                a
            },
        );
        setstr(
            o,
            c"shape".as_ptr().cast_mut(),
            if (*(&raw mut app.roof_preset.shape as *mut i8) as i32) != 0 {
                (&raw mut app.roof_preset.shape as *mut i8)
            } else {
                c"rect".as_ptr().cast_mut()
            },
        );
        setnum(o, c"width".as_ptr().cast_mut(), w);
        setnum(
            o,
            c"length".as_ptr().cast_mut(),
            if (is(
                o,
                c"shape".as_ptr().cast_mut(),
                c"circle".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                w
            } else {
                h
            },
        );
        if !hole {
            setnum(o, c"curb".as_ptr().cast_mut(), 5.0f64);
        }
        setbool(o, c"hole".as_ptr().cast_mut(), hole);
        setbool(o, c"shaft".as_ptr().cast_mut(), app.roof_preset.shaft);
    }
    return o;
}

unsafe fn place_roof_opening(a: V, b: V) {
    let dormer: bool = app.variant == DORMER || app.variant == FLOAT_DORMER;
    let draft: *mut Json = roof_draft(a, b, null_mut::<*mut Json>());
    if draft.is_null() {
        notice(if (dormer as i32) != 0 {
            wide_ptr!("Place the dormer on a roof with a pitch of at least 2 in 12.")
        } else {
            wide_ptr!("Draw inside a roof plane.")
        });
        return;
    }
    let o: *mut Json = create(
        plan(),
        if (dormer as i32) != 0 {
            c"dormers".as_ptr().cast_mut()
        } else {
            c"skylights".as_ptr().cast_mut()
        },
        level_id(),
    );
    merge_fields(o, draft);
    drop(draft);
    select_one(o);
    changed(true);
}

#[no_mangle]
pub unsafe extern "C" fn roof_draw(a: V, mut b: V) -> bool {
    let p: *mut Json = plan();
    if app.variant == ROOF_PLANE || app.variant == CEILING_PLANE {
        if dist(a, b) >= 6.0f64 {
            unset(app.tool_options, c"firstPt".as_ptr().cast_mut());
            setpt(app.tool_options, c"a".as_ptr().cast_mut(), a);
            setpt(app.tool_options, c"b".as_ptr().cast_mut(), b);
        } else if !plane_pending() {
            setpt(app.tool_options, c"firstPt".as_ptr().cast_mut(), a);
        }
        redraw();
        status();
        return true;
    }
    if app.variant == GABLE_LINE {
        b = gable_target(
            a,
            b,
            (app.drag_ctrl as i32) != 0 || (keydown(17) as i32) != 0,
        );
        let pending: bool = (get(app.tool_options, c"firstPt".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        unset(app.tool_options, c"firstPt".as_ptr().cast_mut());
        if dist(a, b) < 12.0f64 {
            if !pending {
                setpt(app.tool_options, c"firstPt".as_ptr().cast_mut(), a);
            }
            status();
            redraw();
            return true;
        }
        let g: *mut Json = create(p, c"gableLines".as_ptr().cast_mut(), level_id());
        setpt(g, c"a".as_ptr().cast_mut(), a);
        setpt(g, c"b".as_ptr().cast_mut(), b);
        select_one(g);
        changed(true);
        return true;
    }
    if app.variant == SKY_LIGHT || app.variant == ROOF_HOLE {
        place_roof_opening(a, b);
        return true;
    }
    return false;
}

unsafe fn join_target(p: V, first: *mut Json, reference: bool) -> *mut Json {
    let mut best: f64 = 18.0f64 / fmax(tool_zoom(), 0.01f64);
    let planes: *mut Json = get(plan(), c"roofPlanes".as_ptr().cast_mut());
    let mut result: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                if r == first
                    || !here(r)
                    || !get(r, c"dormerId".as_ptr().cast_mut()).is_null()
                    || !object_visible(plan(), r, c"roof".as_ptr().cast_mut(), false)
                    || (!reference && (item_locked(r) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ring: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                let mut distance: f64 = f64::INFINITY;
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        {
                            let a: V = xy(at(ring, j));
                            let b: V = xy(at(ring, (j + 1) % count(ring)));
                            distance = fmin(distance, dist(closest(p, a, b), p));
                        }
                        j += 1;
                    }
                }
                if reference {
                    if ((distance <= 2.0f64 || (in_outline(ring, p) as i32) != 0)
                        && (result.is_null()
                            || num(r, c"baseHeight".as_ptr().cast_mut())
                                > num(result, c"baseHeight".as_ptr().cast_mut())))
                    {
                        result = r;
                    }
                } else if distance < best {
                    best = distance;
                    result = r;
                }
            }
            i += 1;
        }
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn roof_click(p: V) -> bool {
    let data: *mut Json = app.tool_options;
    if app.variant == ROOF_PLANE && !get(data, c"a".as_ptr().cast_mut()).is_null() {
        let o: *mut Json = manual_plane(
            pt(data, c"a".as_ptr().cast_mut()),
            pt(data, c"b".as_ptr().cast_mut()),
            p,
        );
        if !o.is_null() {
            unset(data, c"a".as_ptr().cast_mut());
            unset(data, c"b".as_ptr().cast_mut());
            select_one(o);
            changed(true);
        }
        return true;
    }
    if app.variant == ROOF_JOIN_TOOL || app.variant == JOIN_ROOFS {
        let first: *mut Json = find_id(
            get(plan(), c"roofPlanes".as_ptr().cast_mut()),
            text(data, c"first".as_ptr().cast_mut()),
        );
        let reference: bool = flag(data, c"selected".as_ptr().cast_mut());
        if !get(data, c"first".as_ptr().cast_mut()).is_null()
            && (first.is_null()
                || !here(first)
                || (item_locked(first) as i32) != 0
                || !object_visible(plan(), first, c"roof".as_ptr().cast_mut(), false))
        {
            set_tool(SELECT_TOOL);
            select_one(null_mut::<Json>());
            status();
            redraw();
            return true;
        }
        let r: *mut Json = join_target(p, first, reference);
        if r.is_null() {
            if !app.status.is_null() && (reference as i32) != 0 {
                SetWindowTextW(
                    app.status,
                    wide_ptr!("Click inside another roof plane on this floor."),
                );
            }
            return true;
        }
        if first.is_null() {
            select_one(r);
            setstr(data, c"first".as_ptr().cast_mut(), id(r));
            setpt(data, c"at".as_ptr().cast_mut(), p);
            status();
            redraw();
            return true;
        }
        if ((if (reference as i32) != 0 {
            (meet_planes(first, r, p, null_mut::<V>()) as i32)
        } else {
            (join_roofs(first, r, pt(data, c"at".as_ptr().cast_mut()), p) as i32)
        }) != 0)
        {
            mark_plane(plan(), first);
            if !reference {
                mark_plane(plan(), r);
            }
            set_tool(SELECT_TOOL);
            select_one(if (reference as i32) != 0 { first } else { r });
            changed(true);
        } else {
            notice(wide_ptr!("Choose two roof planes that can meet at the same height. Parallel planes cannot be joined."));
        }
        return true;
    }
    if app.variant == DORMER || app.variant == FLOAT_DORMER {
        place_roof_opening(p, p);
        return true;
    }
    return false;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GableSpan {
    pub opening: *mut Json,
    pub wall: *mut Json,
    pub outside: V,
    pub lo: f64,
    pub hi: f64,
}
unsafe extern "C" fn by_wall_offset(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut GableSpan = a as *mut GableSpan;
    let y: *mut GableSpan = b as *mut GableSpan;
    let order: i32 = strcmp(id((*x).wall), id((*y).wall));
    if order != 0 {
        return order;
    }
    return ((((*x).lo > (*y).lo) as i32) - (((*x).lo < (*y).lo) as i32));
}

#[no_mangle]
pub unsafe extern "C" fn gable_openings(remove: bool) -> bool {
    if !remove && (layer_locked(c"roof-gable-lines".as_ptr().cast_mut()) as i32) != 0 {
        return false;
    }
    let p: *mut Json = plan();
    let lines: *mut Json = get(p, c"gableLines".as_ptr().cast_mut());
    let covered: *mut Json = node(OBJECT);
    let mut n: i32 = 0;
    let spans: *mut GableSpan = (resize(
        null_mut::<c_void>(),
        (((selection_count() + 1) as usize) * size_of::<GableSpan>()),
    ) as *mut GableSpan);
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let o: *mut Json = selected_at(i);
                let w: *mut Json = host(p, o);
                if w.is_null()
                    || find_id(get(p, c"openings".as_ptr().cast_mut()), id(o)) != o
                    || (item_locked(o) as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut normal: V = zeroed::<V>();
                if (!remove
                    && ((flag(
                        get(w, c"roof".as_ptr().cast_mut()),
                        c"gable".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || length(vec(w)) < 1.0f64
                        || !roof_edge(w, num(o, c"offset".as_ptr().cast_mut()), &raw mut normal)))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: f64 = num(o, c"offset".as_ptr().cast_mut());
                let margin: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64 + 12.0f64;
                (*spans.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = GableSpan {
                    opening: o,
                    wall: w,
                    outside: normal,
                    lo: x - margin,
                    hi: x + margin,
                };
                setbool(covered, id(o), true);
            }
            i += 1;
        }
    }
    let mut edited: bool = false;
    {
        let mut j: i32 = count(lines) - 1;
        'cycle2: while j >= 0 {
            {
                let g: *mut Json = at(lines, j);
                let more: *mut Json = get(g, c"otherOpeningIds".as_ptr().cast_mut());
                let mut hit: bool = flag(covered, text(g, c"openingId".as_ptr().cast_mut()));
                {
                    let mut k: i32 = 0;
                    while k < count(more) {
                        if flag(covered, str(at(more, k))) {
                            hit = true;
                        }
                        k += 1;
                    }
                }
                if !hit {
                    {
                        j -= 1;
                        continue 'cycle2;
                    }
                }
                if item_locked(g) {
                    {
                        let mut i: i32 = 0;
                        while i < n {
                            if gable_covers(g, id((*spans.offset(i as isize)).opening)) {
                                (*spans.offset(i as isize)).opening = null_mut::<Json>();
                            }
                            i += 1;
                        }
                    }
                } else {
                    erase(p, g);
                    edited = true;
                }
            }
            j -= 1;
        }
    }
    if !remove {
        let mut used: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < n {
                if !(*spans.offset(i as isize)).opening.is_null() {
                    (*spans.offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *spans.offset(i as isize);
                }
                i += 1;
            }
        }
        n = used;
        qsort(
            spans as *mut c_void,
            n as usize,
            size_of::<GableSpan>(),
            by_wall_offset as *mut c_void,
        );
        {
            let mut i: i32 = 0;
            while i < n {
                let mut part: GableSpan = *spans.offset({
                    let place = &raw mut i;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                let rest: i32 = i;
                while (i < n
                    && part.wall == (*spans.offset(i as isize)).wall
                    && dot(part.outside, (*spans.offset(i as isize)).outside) > 0.99f64
                    && ((*spans.offset(i as isize)).lo - part.hi) + 24.0f64 <= 30.0f64)
                {
                    part.hi = fmax(part.hi, (*spans.offset(i as isize)).hi);
                    i += 1;
                }
                let shift: V = mul(
                    part.outside,
                    num(part.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64,
                );
                let line: *mut Json = create(
                    p,
                    c"gableLines".as_ptr().cast_mut(),
                    text(part.wall, c"levelId".as_ptr().cast_mut()),
                );
                setstr(line, c"openingId".as_ptr().cast_mut(), id(part.opening));
                if i > rest {
                    let others: *mut Json =
                        put(line, c"otherOpeningIds".as_ptr().cast_mut(), node(ARRAY));
                    {
                        let mut k: i32 = rest;
                        while k < i {
                            push(
                                others,
                                string_value(id((*spans.offset(k as isize)).opening)),
                            );
                            k += 1;
                        }
                    }
                }
                setpt(
                    line,
                    c"a".as_ptr().cast_mut(),
                    rounded_point(add(along(part.wall, part.lo), shift)),
                );
                setpt(
                    line,
                    c"b".as_ptr().cast_mut(),
                    rounded_point(add(along(part.wall, part.hi), shift)),
                );
                edited = true;
            }
        }
    }
    free(spans as *mut c_void);
    drop(covered);
    return edited;
}

/* A wall split for a joint or opening can still carry a single gable. */

unsafe fn set_gable_run(gable: bool) -> bool {
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    if count(walls) == 0 || selection_count() == 0 {
        return false;
    }
    let mut n: i32 = 0;
    let list: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        ((count(walls) as usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    let seen: *mut u8 = (resize(null_mut::<c_void>(), count(walls) as usize) as *mut u8);
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                (*seen.offset(i as isize)) =
                    ((!here(w) || (item_locked(w) as i32) != 0) as i32) as u8;
                if ((*seen.offset(i as isize)) == 0
                    && (selected(w) as i32) != 0
                    && (roof_edge(w, -1i32 as f64, null_mut::<V>()) as i32) != 0)
                {
                    (*list.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = w;
                    (*seen.offset(i as isize)) = 1u8;
                }
            }
            i += 1;
        }
    }
    if n != selection_count() {
        free(list as *mut c_void);
        free(seen as *mut c_void);
        return false;
    }
    {
        let mut j: i32 = 0;
        while j < n {
            {
                let w: *mut Json = *list.offset(j as isize);
                let r: *mut Json = ensure(w, c"roof".as_ptr().cast_mut(), OBJECT);
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let b: V = pt(w, c"b".as_ptr().cast_mut());
                let axis: V = unit(vec(w));
                unset(r, c"dutch".as_ptr().cast_mut());
                unset(r, c"shedHigh".as_ptr().cast_mut());
                unset(r, c"extendDown".as_ptr().cast_mut());
                if gable {
                    setbool(r, c"gable".as_ptr().cast_mut(), true);
                } else {
                    unset(r, c"gable".as_ptr().cast_mut());
                    unset(r, c"roofReturn".as_ptr().cast_mut());
                }
                if count(r) == 0 {
                    unset(w, c"roof".as_ptr().cast_mut());
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(walls) {
                        {
                            if (*seen.offset(i as isize)) != 0 {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let t: *mut Json = at(walls, i);
                            let c: V = pt(t, c"a".as_ptr().cast_mut());
                            let d: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(a, c) >= 0.5f64
                                && dist(a, d) >= 0.5f64
                                && dist(b, c) >= 0.5f64
                                && dist(b, d) >= 0.5f64
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (fabs(cross(axis, unit(vec(t)))) >= 0.01f64
                                || fabs(cross(axis, sub(c, a))) >= 0.5f64
                                || fabs(cross(axis, sub(d, a))) >= 0.5f64
                                || !roof_edge(t, -1i32 as f64, null_mut::<V>()))
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            (*list.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = t;
                            (*seen.offset(i as isize)) = 1u8;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    free(seen as *mut c_void);
    free(list as *mut c_void);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn editable_roof(deleting: bool) -> *mut Json {
    let p: *mut Json = plan();
    let mut first: *mut Json = null_mut::<Json>();
    let mut sets: [*mut Json; 3] = [
        get(p, c"roofPlanes".as_ptr().cast_mut()),
        get(p, c"skylights".as_ptr().cast_mut()),
        get(p, c"dormers".as_ptr().cast_mut()),
    ];
    {
        let mut k: i32 = 0;
        'cycle1: while (k < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32)) {
            {
                if k != 0
                    && (!deleting
                        || first.is_null()
                        || count(get(p, c"layerLocks".as_ptr().cast_mut())) == 0)
                {
                    break 'cycle1;
                }
                {
                    let mut i: i32 = 0;
                    'cycle2: while (i < count(
                        *(&raw mut sets as *mut *mut Json).offset(k as isize),
                    )) {
                        {
                            let o: *mut Json =
                                at(*(&raw mut sets as *mut *mut Json).offset(k as isize), i);
                            if item_locked(o) {
                                if deleting {
                                    return null_mut::<Json>();
                                }
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            if k == 0 && get(o, c"dormerId".as_ptr().cast_mut()).is_null() {
                                if !deleting
                                    || count(get(p, c"layerLocks".as_ptr().cast_mut())) == 0
                                {
                                    return o;
                                }
                                if first.is_null() {
                                    first = o;
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    return first;
}

#[no_mangle]
pub unsafe extern "C" fn roof_command(cmd: i32) -> bool {
    let p: *mut Json = plan();
    let s: *mut Json = settings(p);
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    'cases1: {
        match cmd {
            ROOF => {
                build_options();
            }
            REBUILD_ROOF => {
                generate_now(null_mut::<i8>());
            }
            AUTO_ROOF => {
                setbool(
                    s,
                    c"autoRoof".as_ptr().cast_mut(),
                    !flag(s, c"autoRoof".as_ptr().cast_mut()),
                );
                select_one(null_mut::<Json>());
                changed(true);
            }
            DELETE_ROOF => {
                if editable_roof(true).is_null() {
                    break 'cases1;
                }
                if  native_prompt( app .main, wide_ptr!("Delete automatic and manually drawn roof planes and their dormers and skylights?"), wide_ptr!("Delete Roof Planes"),  ((4 | 48) | 256) as u32 ) == 6  {
select_one(null_mut::<Json>());
setbool(s, c"autoRoof".as_ptr().cast_mut(), false);
let mut sets: [*mut i8; 3] = [c"skylights".as_ptr().cast_mut(), c"dormers".as_ptr().cast_mut(), c"roofPlanes".as_ptr().cast_mut()];
{
let mut j: i32 = 0;
while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
{
let set: *mut Json = get(p,  *(( &raw mut sets  as *mut *mut i8)).offset(j as isize) );
{
let mut i: i32 =  count(set) - 1 ;
while  i >= 0  {
erase(p, at(set, i));
i -= 1;
}
}
}
j += 1;
}
}
changed(true);
}
            }
            EDIT_ROOFS => {
                let r: *mut Json = editable_roof(false);
                if !r.is_null() {
                    plane_property(r, true);
                }
                break 'cases1;
            }
            NEW_ROOF_OPTIONS | RESET_ROOF_OPTIONS => {
                edit_roof_preset(cmd == RESET_ROOF_OPTIONS);
            }
            DORMER_DEFAULTS => {
                plan_defaults(wide_ptr!("Dormer"));
            }
            ROOF_PLANE => {
                if flag(s, c"autoRoof".as_ptr().cast_mut()) {
                    if native_prompt(
                        app.main,
                        wide_ptr!("Turn off automatic rebuilding to draw roof planes manually?"),
                        wide_ptr!("Roof Plane"),
                        (4 | 32) as u32,
                    ) != 6
                    {
                        break 'cases1;
                    }
                    setbool(s, c"autoRoof".as_ptr().cast_mut(), false);
                    changed(true);
                }
                start_variant(LINE_TOOL, cmd, node(OBJECT));
            }
            GABLE_LINE => {
                start_variant(LINE_TOOL, cmd, node(OBJECT));
            }
            ROOF_JOIN_TOOL | JOIN_ROOFS => {
                let first: *mut Json =
                    if selection_count() == 1 && find_id(planes, id(app.sel)) == app.sel {
                        app.sel
                    } else {
                        null_mut::<Json>()
                    };
                if !first.is_null()
                    && (!get(first, c"dormerId".as_ptr().cast_mut()).is_null()
                        || !here(first)
                        || (item_locked(first) as i32) != 0
                        || !object_visible(p, first, c"roof".as_ptr().cast_mut(), false))
                {
                    break 'cases1;
                }
                let options: *mut Json = node(OBJECT);
                if !first.is_null() {
                    setstr(options, c"first".as_ptr().cast_mut(), id(first));
                    setbool(options, c"selected".as_ptr().cast_mut(), true);
                }
                start_variant(LINE_TOOL, cmd, options);
                if !first.is_null() {
                    select_one(first);
                    status();
                    redraw();
                }
                break 'cases1;
            }
            SKY_LIGHT | ROOF_HOLE | DORMER | FLOAT_DORMER => {
                start_variant(RECT_TOOL, cmd, null_mut::<Json>());
            }
            GABLE_WINDOW | REMOVE_GABLE => {
                if gable_openings(cmd == REMOVE_GABLE) {
                    changed(true);
                } else {
                    notice(wide_ptr!("Select a door or window on an exterior wall."));
                }
            }
            GABLE_WALLS | HIP_WALLS => {
                if set_gable_run(cmd == GABLE_WALLS) {
                    changed(true);
                } else {
                    notice(wide_ptr!("Select one or more exterior walls."));
                }
            }
            _ => {
                return false;
            }
        }
    }
    return true;
}

/* Plan, perspective, framing and takeoff must agree about shared roof edges. */

#[no_mangle]
pub unsafe extern "C" fn roof_option(s: *mut Json, r: *mut Json, key: *mut i8) -> bool {
    let mut path: [i8; 64] = [0; 64];
    snprintf(
        &raw mut path as *mut i8,
        size_of::<[i8; 64]>(),
        c"roof%c%s".as_ptr().cast_mut(),
        ((*key.offset(0isize) as i32) - 97) + 65,
        key.offset(1isize),
    );
    let k: *mut i8 = if strcmp(key, c"gutters".as_ptr().cast_mut()) == 0 {
        key
    } else {
        (&raw mut path as *mut i8)
    };
    return option(
        get(r, c"options".as_ptr().cast_mut()),
        key,
        option(
            s,
            k,
            strcmp(key, c"ridgeCaps".as_ptr().cast_mut()) == 0
                || strcmp(key, c"gutters".as_ptr().cast_mut()) == 0,
        ),
    );
}

unsafe extern "C" fn roof_line_order(lhs: *mut c_void, rhs: *mut c_void) -> i32 {
    let a: *mut RoofLine = lhs as *mut RoofLine;
    let b: *mut RoofLine = rhs as *mut RoofLine;
    let dx: f64 = fmin((*a).a.x, (*a).b.x) - fmin((*b).a.x, (*b).b.x);
    if fabs(dx) > 0.0f64 {
        return if dx < 0.0f64 { (-1i32) } else { 1 };
    }
    let dy: f64 = fmin((*a).a.y, (*a).b.y) - fmin((*b).a.y, (*b).b.y);
    if fabs(dy) > 0.0f64 {
        return if dy < 0.0f64 { (-1i32) } else { 1 };
    }
    return strcmp(id((*a).plane), id((*b).plane));
}

unsafe fn partnered(a: RoofLine, b: RoofLine) -> bool {
    if a.plane == b.plane
        || fabs(dot(sub(b.a, a.a), a.out)) > 0.05f64
        || fabs(dot(sub(b.b, a.a), a.out)) > 0.05f64
    {
        return false;
    }
    let d: V = perp(a.out);
    let x: f64 = dot(sub(b.a, a.a), d);
    let y: f64 = dot(sub(b.b, a.a), d);
    let lo: f64 = fmax(0.0f64, fmin(x, y));
    let hi: f64 = fmin(dist(a.a, a.b), fmax(x, y));
    if hi - lo < 0.9f64 * fmax(dist(a.a, a.b), dist(b.a, b.b)) {
        return false;
    }
    let u: V = add(a.a, mul(d, lo));
    let v0: V = add(a.a, mul(d, hi));
    return fabs(roof_z(a.plane, u) - roof_z(b.plane, u)) < 0.5f64
        && fabs(roof_z(a.plane, v0) - roof_z(b.plane, v0)) < 0.5f64;
}

unsafe fn on_another(line: RoofLine, planes: *mut Json) -> bool {
    let m: V = center_of(line.a, line.b);
    let h: f64 = (line.ha + line.hb) * 0.5f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if o == line.plane
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(line.plane, c"levelId".as_ptr().cast_mut()),
                    )
                    || fabs(roof_z(o, m) - h) >= 0.75f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ring: *mut Json = get(o, c"outline".as_ptr().cast_mut());
                if (fabs(roof_z(o, line.a) - line.ha) < 0.75f64
                    && fabs(roof_z(o, line.b) - line.hb) < 0.75f64
                    && (in_outline(ring, m) as i32) != 0
                    && (in_outline(ring, line.a) as i32) != 0
                    && (in_outline(ring, line.b) as i32) != 0)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn wall_at_line(p: *mut Json, level: *mut Json, line: *mut RoofLine) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let l: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let o: *mut Json = (*line).plane;
    let mid: V = center_of((*line).a, (*line).b);
    let mut best: f64 = 1e+30f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (is(
                    w,
                    c"kind".as_ptr().cast_mut(),
                    c"divider".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || fabs(dot(unit(vec(w)), (*line).out)) > 0.05f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                let offset: f64 = dot(sub(mid, pt(w, c"a".as_ptr().cast_mut())), (*line).out);
                let x: f64 = dot(sub(mid, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
                if x < (-t) * 2.0f64 || x > length(vec(w)) + t * 2.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z: f64 = num(
                    find_id(l, text(w, c"levelId".as_ptr().cast_mut())),
                    c"elevation".as_ptr().cast_mut(),
                );
                if fabs(offset) <= t + 1.5f64
                    && (!get(o, c"returnOf".as_ptr().cast_mut()).is_null()
                        || (z < fmax((*line).ha, (*line).hb) - 1.0f64
                            && z + wall_top(w, x) > fmin((*line).ha, (*line).hb) + 1.0f64))
                {
                    (*line).wall = w;
                    (*line).kind = EDGE_WALL;
                    (*line).overhang = 0.0f64;
                    return;
                }
                if ((is(w, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                    && offset >= (-0.1f64)
                    && offset < best
                    && offset < 1200.0f64)
                {
                    best = offset;
                    (*line).wall = w;
                    (*line).overhang = fmax(0.0f64, offset - t);
                }
            }
            i += 1;
        }
    }
    if (*line).wall.is_null() && (*line).kind == EDGE_EAVE {
        (*line).overhang = fmax(
            0.0f64,
            dot(sub(mid, pt(o, c"baseA".as_ptr().cast_mut())), (*line).out),
        );
    }
}

unsafe fn miter_dir(a: V, b: V) -> V {
    let d: f64 = 1.0f64 + dot(a, b);
    return if d < 0.05f64 {
        b
    } else {
        mul(add(a, b), 1.0f64 / d)
    };
}

unsafe fn connect_gutters(edges: *mut RoofLine, n: i32, low: f64) {
    let chain: *mut i32 = (resize(
        null_mut::<c_void>(),
        (size_of::<i32>() * ((2 * n + 1) as usize)),
    ) as *mut i32);
    let used: *mut bool = (calloc(n as usize, size_of::<bool>()) as *mut bool);
    if used.is_null() {
        free(chain as *mut c_void);
        return;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let e: *mut RoofLine = edges.offset(i as isize);
                (*e).ma = {
                    let value = (*e).out;
                    (*e).mb = value;
                    value
                };
                if fmin((*e).ha, (*e).hb) > low {
                    (*e).gutter = false;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                if !(*edges.offset(i as isize)).gutter || (*used.offset(i as isize) as i32) != 0 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                (*used.offset(i as isize)) = true;
                let mut start: i32 = n;
                let mut end: i32 = n;
                (*chain.offset(start as isize)) = i;
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            'cycle4: loop {
                                let cur: RoofLine = *edges.offset(
                                    *chain.offset((if k != 0 { start } else { end }) as isize)
                                        as isize,
                                );
                                let mut match_: i32 = -1i32;
                                {
                                    let mut j: i32 = 0;
                                    'cycle5: while j < n {
                                        {
                                            let c: RoofLine = *edges.offset(j as isize);
                                            if !c.gutter || (*used.offset(j as isize) as i32) != 0 {
                                                {
                                                    j += 1;
                                                    continue 'cycle5;
                                                }
                                            }
                                            if (if k != 0 {
                                                dist(c.b, cur.a)
                                            } else {
                                                dist(c.a, cur.b)
                                            }) < 0.5f64
                                                && fabs((c.ha + c.hb) - cur.ha - cur.hb) < 1.0f64
                                            {
                                                match_ = j;
                                                break 'cycle5;
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                                if match_ < 0 {
                                    break 'cycle4;
                                }
                                (*used.offset(match_ as isize)) = true;
                                if k != 0 {
                                    (*chain.offset({
                                        let place = &raw mut start;
                                        *place -= 1;
                                        *place
                                    }
                                        as isize)) = match_;
                                } else {
                                    (*chain.offset({
                                        let place = &raw mut end;
                                        *place += 1;
                                        *place
                                    }
                                        as isize)) = match_;
                                }
                            }
                        }
                        k += 1;
                    }
                }
                let closed: bool = (end - start >= 2
                    && dist(
                        (*edges.offset(*chain.offset(start as isize) as isize)).a,
                        (*edges.offset(*chain.offset(end as isize) as isize)).b,
                    ) < 0.5f64);
                let mut corners: i32 = 0;
                {
                    let mut j: i32 = start;
                    'cycle6: while j <= end {
                        {
                            let a: *mut RoofLine = edges.offset(*chain.offset(j as isize) as isize);
                            let b: *mut RoofLine = edges.offset(
                                *chain.offset((if j == end { start } else { (j + 1) }) as isize)
                                    as isize,
                            );
                            if j == end && !closed {
                                break 'cycle6;
                            }
                            (*a).mb = {
                                let value = miter_dir((*a).out, (*b).out);
                                (*b).ma = value;
                                value
                            };
                            if cross((*a).out, (*b).out) > 0.5f64 {
                                corners += 1;
                            }
                        }
                        j += 1;
                    }
                }
                if !closed {
                    (*edges.offset(*chain.offset(start as isize) as isize)).down_a = {
                        let value = true;
                        (*edges.offset(*chain.offset(end as isize) as isize)).down_b = value;
                        value
                    };
                } else {
                    let step: i32 = (corners + 3) / 4;
                    let mut index: i32 = 0;
                    {
                        let mut j: i32 = start;
                        while j <= end {
                            {
                                let a: *mut RoofLine =
                                    edges.offset(*chain.offset(j as isize) as isize);
                                let b: *mut RoofLine = edges.offset(
                                    *chain.offset((if j == end { start } else { (j + 1) }) as isize)
                                        as isize,
                                );
                                if cross((*a).out, (*b).out) > 0.5f64
                                    && step != 0
                                    && ({
                                        let place = &raw mut index;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    } % step)
                                        == 0
                                {
                                    (*a).down_b = true;
                                }
                            }
                            j += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    free(chain as *mut c_void);
    free(used as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn roof_lines(
    p: *mut Json,
    level: *mut Json,
    out: *mut *mut RoofLine,
) -> i32 {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    let mut n: i32 = 0;
    let mut cap: i32 = 0;
    (*out) = null_mut::<RoofLine>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let size: i32 = count(get(o, c"outline".as_ptr().cast_mut()));
                if size > 65536 - cap {
                    return 0;
                }
                if size >= 3 {
                    cap += size;
                }
            }
            i += 1;
        }
    }
    if cap == 0 {
        return 0;
    }
    let lines: *mut RoofLine = (calloc(cap as usize, size_of::<RoofLine>()) as *mut RoofLine);
    if lines.is_null() {
        return 0;
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                let ring: *mut Json = get(o, c"outline".as_ptr().cast_mut());
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) || count(ring) < 3 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut area: f64 = 0.0f64;
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        area += cross(xy(at(ring, j)), xy(at(ring, (j + 1) % count(ring))));
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count(ring) {
                        {
                            let mut a: V = xy(at(ring, j));
                            let mut b: V = xy(at(ring, (j + 1) % count(ring)));
                            if dist(a, b) < 0.01f64 {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if area < 0.0f64 {
                                let swap: V = a;
                                a = b;
                                b = swap;
                            }
                            let h: f64 = roof_z(o, a);
                            let z: f64 = roof_z(o, b);
                            (*lines.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = RoofLine {
                                a: a,
                                b: b,
                                out: perp(unit(sub(a, b))),
                                ha: h,
                                hb: z,
                                span: hypot(dist(a, b), h - z),
                                plane: o,
                                ..zeroed()
                            };
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    qsort(
        lines as *mut c_void,
        n as usize,
        size_of::<RoofLine>(),
        roof_line_order as *mut c_void,
    );
    let mut written: i32 = 0;
    let mut lowest: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle5: while i < n {
            {
                let mut a: RoofLine = *lines.offset(i as isize);
                if a.plane.is_null() {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                {
                    let mut j: i32 = i + 1;
                    'cycle6: while j < n {
                        {
                            let b: RoofLine = *lines.offset(j as isize);
                            if fmin(b.a.x, b.b.x) > fmax(a.a.x, a.b.x) + 0.05f64 {
                                break 'cycle6;
                            }
                            if b.plane.is_null() || !partnered(a, b) {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            a.other = b.plane;
                            (*lines.offset(j as isize)).plane = null_mut::<Json>();
                            break 'cycle6;
                        }
                        j += 1;
                    }
                }
                let rise: f64 = (-dot(pt(a.plane, c"up".as_ptr().cast_mut()), a.out))
                    * num(a.plane, c"pitch".as_ptr().cast_mut())
                    * 0.5f64;
                let flat: bool = fabs(a.ha - a.hb) < 0.25f64;
                if !a.other.is_null() {
                    let other: f64 = dot(pt(a.other, c"up".as_ptr().cast_mut()), a.out)
                        * num(a.other, c"pitch".as_ptr().cast_mut())
                        * 0.5f64;
                    if rise < (-0.01f64) && other < (-0.01f64) {
                        a.kind = if (flat as i32) != 0 {
                            EDGE_RIDGE
                        } else {
                            EDGE_HIP
                        };
                    } else if rise > 0.01f64 && other > 0.01f64 {
                        a.kind = EDGE_VALLEY;
                    } else {
                        a.kind = EDGE_BREAK;
                    }
                } else {
                    a.kind = if !flat {
                        EDGE_RAKE
                    } else {
                        (if num(a.plane, c"pitch".as_ptr().cast_mut()) < 0.01f64 || rise > 0.01f64 {
                            EDGE_EAVE
                        } else {
                            EDGE_TOP
                        })
                    };
                    wall_at_line(p, level, &raw mut a);
                    if a.kind != EDGE_WALL && (on_another(a, planes) as i32) != 0 {
                        a.kind = EDGE_VALLEY;
                    }
                    if a.kind == EDGE_EAVE
                        && a.span > 0.5f64
                        && num(a.plane, c"pitch".as_ptr().cast_mut()) >= 1.0f64
                        && get(a.plane, c"dormerId".as_ptr().cast_mut()).is_null()
                        && (roof_option(s, a.plane, c"gutters".as_ptr().cast_mut()) as i32) != 0
                        && (get(a.plane, c"returnOf".as_ptr().cast_mut()).is_null()
                            || (flag(
                                get(a.plane, c"options".as_ptr().cast_mut()),
                                c"gutters".as_ptr().cast_mut(),
                            ) as i32)
                                != 0)
                    {
                        a.gutter = true;
                        lowest = fmin(lowest, fmin(a.ha, a.hb));
                    }
                }
                (*lines.offset({
                    let place = &raw mut written;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = a;
            }
            i += 1;
        }
    }
    if (fpclassify(2, 1, -1i32, -2i32, 0, lowest as f64) <= 0) {
        connect_gutters(
            lines,
            written,
            fmax(
                lowest + 12.0f64,
                num(level, c"elevation".as_ptr().cast_mut())
                    + num(level, c"height".as_ptr().cast_mut())
                    + rise_allowance(s)
                    + 24.0f64,
            ),
        );
    }
    (*out) = lines;
    return written;
}

#[no_mangle]
pub unsafe extern "C" fn roof_covered(p: *mut Json, index: i32) -> f64 {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let l: *mut Json = at(levels, index);
    let mut above: *mut Json = at(levels, index + 1);
    if (flag(settings(p), c"roofIgnoreTopFloor".as_ptr().cast_mut()) as i32) != 0
        && index + 2 == count(levels)
    {
        above = null_mut::<Json>();
    }
    let all: *mut Boundary = (calloc(2usize, size_of::<Boundary>()) as *mut Boundary);
    if all.is_null() {
        return 0.0f64;
    }
    let out: *mut Boundary = all.offset(1isize);
    let mut sum: f64 = 0.0f64;
    if (footprint_borders(p, l, false, all) as i32) != 0
        && (footprint_borders(p, above, true, all) as i32) != 0
        && (difference(all, out) as i32) != 0
    {
        {
            let mut i: i32 = 0;
            while i < (*out).n {
                sum += cross(
                    (*(&raw mut (*out).edge as *mut Border).offset(i as isize)).a,
                    (*(&raw mut (*out).edge as *mut Border).offset(i as isize)).b,
                );
                i += 1;
            }
        }
    }
    free(all as *mut c_void);
    return fabs(sum) * 0.5f64;
}
