use crate::*;
fn vertex(o: PlanRef<'_>, i: i32) -> V {
    return o.field(c"pts").at(i).xy();
}

fn open_line(o: PlanRef<'_>) -> bool {
    return ((o.is(c"kind", c"line") as i32) != 0 || (o.is(c"kind", c"polyline") as i32) != 0)
        && !o.flag(c"closed")
        && o.field(c"pts").count() >= 2;
}

#[no_mangle]
pub unsafe extern "C" fn cad_selected(o: *mut Json) -> bool {
    return !o.is_null()
        && (here(o) as i32) != 0
        && find_id(get(plan(), c"cadShapes".as_ptr().cast_mut()), id(o)) == o;
}

unsafe fn intersect(a: V, u: V, b: V, w: V, ta: *mut f64, tb: *mut f64) -> bool {
    let det: f64 = cross(u, w);
    if fabs(det) < 1e-10f64 {
        return false;
    }
    let diff: V = sub(b, a);
    (*ta) = cross(diff, w) / det;
    (*tb) = cross(diff, u) / det;
    return (fpclassify(2, 1, -1i32, -2i32, 0, *ta as f64) <= 0
        && fpclassify(2, 1, -1i32, -2i32, 0, *tb as f64) <= 0);
}

unsafe fn closest_edge(pts: *mut Json, close: bool, p: V, q: *mut V) -> i32 {
    let mut best: f64 = 1e+30f64;
    let n: i32 = count(pts);
    let mut edge: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while (i < (if (close as i32) != 0 { n } else { (n - 1) })) {
            {
                let a: V = xy(at(pts, i));
                let b: V = xy(at(pts, (i + 1) % n));
                let hit: V = closest(p, a, b);
                let dst: f64 = dist(p, hit);
                if dst < best && dist(a, b) > 0.05f64 {
                    best = dst;
                    (*q) = hit;
                    edge = i;
                }
            }
            i += 1;
        }
    }
    return edge;
}

unsafe fn clear_shape(o: *mut Json) {
    let mut keys: [*mut i8; 12] = [
        c"r".as_ptr().cast_mut(),
        c"rx".as_ptr().cast_mut(),
        c"ry".as_ptr().cast_mut(),
        c"rot".as_ptr().cast_mut(),
        c"rect".as_ptr().cast_mut(),
        c"box".as_ptr().cast_mut(),
        c"oval".as_ptr().cast_mut(),
        c"closed".as_ptr().cast_mut(),
        c"fill".as_ptr().cast_mut(),
        c"infinite".as_ptr().cast_mut(),
        c"arrowStart".as_ptr().cast_mut(),
        c"arrowEnd".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 12]>() / size_of::<*mut i8>()) as i32)) {
            unset(o, keys[i as usize]);
            i += 1;
        }
    }
}

unsafe fn piece(
    src: *mut Json,
    kind: *mut i8,
    pts: *mut Json,
    first: bool,
    last: bool,
) -> *mut Json {
    let o: *mut Json = create(
        plan(),
        c"cadShapes".as_ptr().cast_mut(),
        text(src, c"levelId".as_ptr().cast_mut()),
    );
    let mut keys: [*mut i8; 8] = [
        c"color".as_ptr().cast_mut(),
        c"weight".as_ptr().cast_mut(),
        c"dash".as_ptr().cast_mut(),
        c"layer".as_ptr().cast_mut(),
        c"construction".as_ptr().cast_mut(),
        c"label".as_ptr().cast_mut(),
        c"arrowStart".as_ptr().cast_mut(),
        c"arrowEnd".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
            {
                if (!first && strcmp(keys[i as usize], c"arrowStart".as_ptr().cast_mut()) == 0)
                    || (!last && strcmp(keys[i as usize], c"arrowEnd".as_ptr().cast_mut()) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !get(src, keys[i as usize]).is_null() {
                    put(o, keys[i as usize], copy(get(src, keys[i as usize])));
                }
            }
            i += 1;
        }
    }
    let layer: *mut i8 = object_layer(plan(), src, text(src, c"layer".as_ptr().cast_mut()));
    if (*layer) != 0 {
        setstr(o, c"layer".as_ptr().cast_mut(), layer);
    }
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if !kind.is_null() {
            kind
        } else {
            (if count(pts) == 2 {
                c"line".as_ptr().cast_mut()
            } else {
                c"polyline".as_ptr().cast_mut()
            })
        },
    );
    put(o, c"pts".as_ptr().cast_mut(), pts);
    return o;
}

unsafe fn segment_pts(a: V, b: V) -> *mut Json {
    let r: *mut Json = node(ARRAY);
    push(r, point(a));
    push(r, point(b));
    return r;
}

unsafe fn arc_pts(first: V, middle: V, last: V) -> *mut Json {
    let r: *mut Json = segment_pts(first, middle);
    push(r, point(last));
    return r;
}

fn arc_position(start: V, center: V, sweep: f64, q: V) -> f64 {
    let u: V = sub(start, center);
    let v0: V = sub(q, center);
    let mut a: f64 = atan2(cross(u, v0), dot(u, v0));
    if a * sweep < 0.0f64 && fabs(a) > 1e-09f64 {
        a += if sweep > 0.0f64 {
            (2.0f64 * 3.141592653589793f64)
        } else {
            ((-2i32 as f64) * 3.141592653589793f64)
        };
    }
    return a / sweep;
}

unsafe fn replace_segments(o: *mut Json, i: i32, keep_a: bool, a: V, keep_b: bool, b: V) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let mut one: *mut Json = null_mut::<Json>();
    let mut two: *mut Json = null_mut::<Json>();
    if keep_a {
        let q: *mut Json = node(ARRAY);
        {
            let mut j: i32 = 0;
            while j <= i {
                push(q, copy(at(pts, j)));
                j += 1;
            }
        }
        if dist(xy(at(pts, i)), a) > 0.001f64 {
            push(q, point(a));
        }
        if count(q) >= 2 {
            one = piece(o, null_mut::<i8>(), q, true, false);
        } else {
            drop(q);
        }
    }
    if keep_b {
        let q: *mut Json = node(ARRAY);
        if dist(xy(at(pts, i + 1)), b) > 0.001f64 {
            push(q, point(b));
        }
        {
            let mut j: i32 = i + 1;
            while j < count(pts) {
                push(q, copy(at(pts, j)));
                j += 1;
            }
        }
        if count(q) >= 2 {
            two = piece(o, null_mut::<i8>(), q, false, true);
        } else {
            drop(q);
        }
    }
    if one.is_null() && two.is_null() {
        return false;
    }
    select_one(if !one.is_null() { one } else { two });
    if !one.is_null() && !two.is_null() {
        toggle_selection(two);
    }
    erase(plan(), o);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_split(o: *mut Json, q: V) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n == 0 {
        return false;
    }
    let a: V = vertex(PlanRef::from_raw(o), 0);
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        let r: f64 = num(o, c"r".as_ptr().cast_mut());
        if r <= 0.05f64 || dist(q, a) < 1e-08f64 {
            return false;
        }
        let u: V = mul(unit(sub(q, a)), r);
        clear_shape(o);
        setstr(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
        put(
            o,
            c"pts".as_ptr().cast_mut(),
            arc_pts(
                add(a, rotate(u, 0.001f64)),
                sub(a, u),
                add(a, rotate(u, -0.001f64)),
            ),
        );
        select_one(o);
        return true;
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0 && n == 3 {
        let mut c: V = V::default();
        let b: V = vertex(PlanRef::from_raw(o), 2);
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            a,
            vertex(PlanRef::from_raw(o), 1),
            b,
            &raw mut c,
            &raw mut sweep,
        ) || dist(q, c) < 1e-06f64
        {
            return false;
        }
        let t: f64 = arc_position(a, c, sweep, q);
        let radial: V = sub(a, c);
        let x: V = add(c, rotate(radial, t * sweep));
        if t <= 0.0f64 || t >= 1.0f64 || dist(x, a) < 0.05f64 || dist(x, b) < 0.05f64 {
            return false;
        }
        let one: *mut Json = piece(
            o,
            c"arc".as_ptr().cast_mut(),
            arc_pts(a, add(c, rotate(radial, t * sweep * 0.5f64)), x),
            true,
            false,
        );
        let two: *mut Json = piece(
            o,
            c"arc".as_ptr().cast_mut(),
            arc_pts(x, add(c, rotate(radial, (1.0f64 + t) * sweep * 0.5f64)), b),
            false,
            true,
        );
        select_one(one);
        toggle_selection(two);
        erase(plan(), o);
        return true;
    }
    if !is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut())
        && !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        )
    {
        return false;
    }
    let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
    let mut split0: V = V::default();
    let k: i32 = closest_edge(pts, closed, q, &raw mut split0);
    if k < 0 {
        return false;
    }
    if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
        let fraction: f64 = dist(a, split0) / dist(a, vertex(PlanRef::from_raw(o), 1));
        if fraction < 0.01f64 || fraction > 0.99f64 {
            return false;
        }
    }
    if closed {
        let ring: *mut Json = node(ARRAY);
        push(ring, point(split0));
        {
            let mut j: i32 = 1;
            while j <= n {
                {
                    let v0: V = xy(at(pts, (k + j) % n));
                    if dist(v0, split0) > 0.001f64 {
                        push(ring, point(v0));
                    }
                }
                j += 1;
            }
        }
        push(ring, point(split0));
        clear_shape(o);
        put(o, c"pts".as_ptr().cast_mut(), ring);
        select_one(o);
        return true;
    }
    if (k == 0 && dist(split0, a) < 0.05f64)
        || (k == n - 2 && dist(split0, vertex(PlanRef::from_raw(o), n - 1)) < 0.05f64)
    {
        return false;
    }
    return replace_segments(o, k, true, split0, true, split0);
}

unsafe fn keep_end(line: *mut Json, x: V, click: V) -> V {
    let a: V = vertex(PlanRef::from_raw(line), 0);
    let b: V = vertex(PlanRef::from_raw(line), 1);
    let d: V = unit(sub(b, a));
    let p: f64 = dot(sub(a, x), d);
    let q: f64 = dot(sub(b, x), d);
    let side: f64 = dot(sub(click, x), d);
    if fabs(side) < 1e-06f64 || p * q >= 0.0f64 {
        return if fabs(p) >= fabs(q) { a } else { b };
    }
    return if p * side > 0.0f64 { a } else { b };
}

unsafe fn same_pen(a: *mut Json, b: *mut Json) -> bool {
    return strcmp(
        text(a, c"color".as_ptr().cast_mut()),
        text(b, c"color".as_ptr().cast_mut()),
    ) == 0
        && strcmp(
            text(a, c"dash".as_ptr().cast_mut()),
            text(b, c"dash".as_ptr().cast_mut()),
        ) == 0
        && strcmp(
            object_layer(plan(), a, text(a, c"layer".as_ptr().cast_mut())),
            object_layer(plan(), b, text(b, c"layer".as_ptr().cast_mut())),
        ) == 0
        && number(a, c"weight".as_ptr().cast_mut(), 1.0f64)
            == number(b, c"weight".as_ptr().cast_mut(), 1.0f64)
        && (flag(a, c"construction".as_ptr().cast_mut()) as i32)
            == (flag(b, c"construction".as_ptr().cast_mut()) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit(
    a: *mut Json,
    pick_a: V,
    b: *mut Json,
    pick_b: V,
    op: i32,
    amount: f64,
) -> bool {
    if a.is_null()
        || b.is_null()
        || a == b
        || !open_line(PlanRef::from_raw(a))
        || !open_line(PlanRef::from_raw(b))
        || count(get(a, c"pts".as_ptr().cast_mut())) != 2
        || count(get(b, c"pts".as_ptr().cast_mut())) != 2
        || amount < 0.0f64
    {
        return false;
    }
    let p: V = vertex(PlanRef::from_raw(a), 0);
    let q: V = vertex(PlanRef::from_raw(b), 0);
    let u: V = sub(vertex(PlanRef::from_raw(a), 1), p);
    let v0: V = sub(vertex(PlanRef::from_raw(b), 1), q);
    let mut t: f64 = 0.0;
    let mut s: f64 = 0.0;
    if !intersect(p, u, q, v0, &raw mut t, &raw mut s) {
        return false;
    }
    let x: V = add(p, mul(u, t));
    let k1: V = keep_end(a, x, pick_a);
    let k2: V = keep_end(b, x, pick_b);
    if dist(k1, x) <= 0.05f64 || dist(k2, x) <= 0.05f64 {
        return false;
    }
    let d1: V = unit(sub(k1, x));
    let d2: V = unit(sub(k2, x));
    let theta: f64 = acos(clamp(dot(d1, d2), -1i32 as f64, 1.0f64));
    if theta < 1e-06f64 || theta > 3.141592653589793f64 - 1e-06f64 {
        return false;
    }
    let cut: f64 = if op == CAD_JOIN {
        0.0f64
    } else {
        (if op == CAD_FILLET {
            (amount / tan(theta * 0.5f64))
        } else {
            amount
        })
    };
    if cut > dist(k1, x) - 0.05f64 || cut > dist(k2, x) - 0.05f64 {
        return false;
    }
    let l: V = add(x, mul(d1, cut));
    let r: V = add(x, mul(d2, cut));
    let curved: bool = op == CAD_FILLET && cut > 1e-06f64;
    if (same_pen(a, b) as i32) != 0 && !curved {
        let points: *mut Json = segment_pts(k1, l);
        if cut > 1e-06f64 {
            push(points, point(r));
        }
        push(points, point(k2));
        select_one(piece(
            a,
            c"polyline".as_ptr().cast_mut(),
            points,
            false,
            false,
        ));
    } else {
        select_one(piece(
            a,
            c"line".as_ptr().cast_mut(),
            segment_pts(k1, l),
            false,
            false,
        ));
        if curved {
            let mid: V = add(
                x,
                mul(unit(add(d1, d2)), amount / sin(theta * 0.5f64) - amount),
            );
            toggle_selection(piece(
                a,
                c"arc".as_ptr().cast_mut(),
                arc_pts(l, mid, r),
                false,
                false,
            ));
        } else if cut > 1e-06f64 {
            toggle_selection(piece(
                a,
                c"line".as_ptr().cast_mut(),
                segment_pts(l, r),
                false,
                false,
            ));
        }
        toggle_selection(piece(
            b,
            c"line".as_ptr().cast_mut(),
            segment_pts(k2, r),
            false,
            false,
        ));
    }
    erase(plan(), a);
    erase(plan(), b);
    return true;
}

/* Analytic intersections keep the trim ends of curved boundaries on the curve. */

#[no_mangle]
pub unsafe extern "C" fn cad_line_hits(
    boundary: *mut Json,
    a: V,
    b: V,
    ray: bool,
    hits: *mut V,
    cap: i32,
) -> i32 {
    let mut count0: i32 = 0;
    let u: V = sub(b, a);
    let len: f64 = length(u);
    if len < 1e-09f64 || cap <= 0 {
        return 0;
    }
    let arc: bool = is(
        boundary,
        c"kind".as_ptr().cast_mut(),
        c"arc".as_ptr().cast_mut(),
    );
    let ellipse: bool = (is(
        boundary,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !flag(boundary, c"oval".as_ptr().cast_mut());
    let mut center: V = vertex(PlanRef::from_raw(boundary), 0);
    let start: V = center;
    let mut sweep: f64 = 0.0f64;
    if ((arc as i32) != 0
        && (arc_geometry(
            start,
            vertex(PlanRef::from_raw(boundary), 1),
            vertex(PlanRef::from_raw(boundary), 2),
            &raw mut center,
            &raw mut sweep,
        ) as i32)
            != 0)
        || (ellipse as i32) != 0
        || (is(
            boundary,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let rx: f64 = if (arc as i32) != 0 {
            dist(start, center)
        } else {
            number(
                boundary,
                c"rx".as_ptr().cast_mut(),
                num(boundary, c"r".as_ptr().cast_mut()),
            )
        };
        let ry: f64 = number(boundary, c"ry".as_ptr().cast_mut(), rx);
        if rx <= 1e-12f64 || ry <= 1e-12f64 {
            return 0;
        }
        let mut x: V = rotate(sub(a, center), -num(boundary, c"rot".as_ptr().cast_mut()));
        let mut d: V = rotate(u, -num(boundary, c"rot".as_ptr().cast_mut()));
        x = v(x.x / rx, x.y / ry);
        d = v(d.x / rx, d.y / ry);
        let A: f64 = dot(d, d);
        let B: f64 = dot(x, d);
        let C: f64 = dot(x, x) - 1.0f64;
        let disc: f64 = B * B - A * C;
        if disc < (-1e-10f64) || A <= 0.0f64 {
            return 0;
        }
        {
            let mut i: i32 = -1i32;
            'cycle1: while i <= 1 && count0 < cap {
                {
                    let t: f64 = ((-B) + (i as f64) * sqrt(fmax(0.0f64, disc))) / A;
                    if (t >= (-1e-08f64) && ((ray as i32) != 0 || t <= 1.0f64 + 1e-08f64)) {
                        let hit: V = add(a, mul(u, t));
                        let at0: f64 = if (arc as i32) != 0 {
                            arc_position(start, center, sweep, hit)
                        } else {
                            0.0f64
                        };
                        if at0 >= (-1e-07f64) && at0 <= 1.0f64 + 1e-07f64 {
                            (*hits.offset({
                                let old = count0;
                                count0 += 1;
                                old
                            } as isize)) = hit;
                        }
                    }
                    if disc <= 1e-12f64 {
                        break 'cycle1;
                    }
                }
                i += 2;
            }
        }
        return count0;
    }
    let p: CadPath = cad_path(boundary, 96);
    {
        let mut i: i32 = if (p.closed as i32) != 0 { 0 } else { 1 };
        while i < p.n && count0 < cap {
            {
                let c: V = *p.p.offset((((i + p.n) - 1) % p.n) as isize);
                let mut t: f64 = 0.0;
                let mut s: f64 = 0.0;
                if ((intersect(
                    a,
                    u,
                    c,
                    sub(*p.p.offset(i as isize), c),
                    &raw mut t,
                    &raw mut s,
                ) as i32)
                    != 0
                    && t >= (-1e-08f64)
                    && ((ray as i32) != 0 || t <= 1.0f64 + 1e-08f64)
                    && ((s >= (-1e-08f64) && s <= 1.0f64 + 1e-08f64)
                        || (flag(boundary, c"infinite".as_ptr().cast_mut()) as i32) != 0))
                {
                    (*hits.offset({
                        let old = count0;
                        count0 += 1;
                        old
                    } as isize)) = add(a, mul(u, t));
                }
            }
            i += 1;
        }
    }
    free(p.p as *mut c_void);
    return count0;
}

#[no_mangle]
pub unsafe extern "C" fn cad_trim(
    o: *mut Json,
    pick0: V,
    boundaries: *mut Json,
    extend: bool,
) -> bool {
    if !open_line(PlanRef::from_raw(o)) || count(boundaries) == 0 {
        return false;
    }
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    let last: bool = dist(pick0, vertex(PlanRef::from_raw(o), n - 1))
        <= dist(pick0, vertex(PlanRef::from_raw(o), 0));
    let mut q: V = V::default();
    let k: i32 = if (extend as i32) != 0 {
        (if (last as i32) != 0 { (n - 2) } else { 0 })
    } else {
        closest_edge(pts, false, pick0, &raw mut q)
    };
    if k < 0 {
        return false;
    }
    let mut a: V = vertex(PlanRef::from_raw(o), k);
    let mut b: V = vertex(PlanRef::from_raw(o), k + 1);
    if (extend as i32) != 0 && !last {
        let tmp: V = a;
        a = b;
        b = tmp;
    }
    let u: V = sub(b, a);
    let len2: f64 = dot(u, u);
    if len2 < 1e-08f64 {
        return false;
    }
    let tp: f64 = dot(sub(pick0, a), u) / len2;
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = if (extend as i32) != 0 {
        1e+30f64
    } else {
        1.0f64
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(boundaries) {
            {
                let mut bound: *mut Json = at(boundaries, i);
                if get(bound, c"pts".as_ptr().cast_mut()).is_null() {
                    bound = find_id(get(plan(), c"cadShapes".as_ptr().cast_mut()), id(bound));
                }
                if bound.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if bound == o || ((*id(o) as i32) != 0 && strcmp(id(o), id(bound)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let cap: i32 = clamp(
                    (count(get(bound, c"pts".as_ptr().cast_mut())) as f64) * 12.0f64,
                    128.0f64,
                    65536.0f64,
                ) as i32;
                let hits: *mut V =
                    (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<V>())) as *mut V);
                let m: i32 = cad_line_hits(bound, a, b, extend, hits, cap);
                {
                    let mut j: i32 = 0;
                    while j < m {
                        {
                            let t: f64 = dot(sub(*hits.offset(j as isize), a), u) / len2;
                            if extend {
                                if t > 1.0f64 + 1e-06f64 && t < hi {
                                    hi = t;
                                }
                            } else if t > 1e-06f64 && t < 1.0f64 - 1e-06f64 {
                                if t <= tp {
                                    lo = fmax(lo, t);
                                } else {
                                    hi = fmin(hi, t);
                                }
                            }
                        }
                        j += 1;
                    }
                }
                free(hits as *mut c_void);
            }
            i += 1;
        }
    }
    if extend {
        if hi > 1e+29f64 {
            return false;
        }
        setxy(
            at(pts, if (last as i32) != 0 { (n - 1) } else { 0 }),
            add(a, mul(u, hi)),
        );
        return true;
    }
    if lo == 0.0 && hi == 1.0f64 {
        return false;
    }
    return replace_segments(
        o,
        k,
        lo > 0.0f64,
        add(a, mul(u, lo)),
        hi < 1.0f64,
        add(a, mul(u, hi)),
    );
}

unsafe fn offset_copy(o: *mut Json, mut amount: f64) -> *mut Json {
    let points: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(points);
    if (n == 0
        || fabs(amount) < 1e-06f64
        || !(fpclassify(2, 1, -1i32, -2i32, 0, amount as f64) <= 0))
    {
        return null_mut::<Json>();
    }
    let mut new_pts: *mut Json = null_mut::<Json>();
    if (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
        if n < 2 {
            return null_mut::<Json>();
        }
        if (closed as i32) != 0 && polygon_signed_area(points) > 0.0f64 {
            amount = -amount;
        }
        new_pts = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let p: V = vertex(PlanRef::from_raw(o), i);
                    let u: V = unit(sub(p, vertex(PlanRef::from_raw(o), ((i + n) - 1) % n)));
                    let w: V = unit(sub(vertex(PlanRef::from_raw(o), (i + 1) % n), p));
                    let x: V = add(p, mul(perp(u), amount));
                    let y: V = add(p, mul(perp(w), amount));
                    let mut result: V = y;
                    let mut t: f64 = 0.0;
                    let mut s: f64 = 0.0;
                    if !closed && i == n - 1 {
                        result = x;
                    } else if ((closed as i32) != 0 || i != 0)
                        && (intersect(x, u, y, w, &raw mut t, &raw mut s) as i32) != 0
                    {
                        if fabs(t) > 1000000.0f64 {
                            drop(new_pts);
                            return null_mut::<Json>();
                        }
                        result = add(x, mul(u, t));
                    }
                    push(new_pts, point(result));
                }
                i += 1;
            }
        }
        if closed {
            let before: f64 = polygon_signed_area(points);
            let after: f64 = polygon_signed_area(new_pts);
            if before * after <= 0.0f64 {
                drop(new_pts);
                return null_mut::<Json>();
            }
            {
                let mut j: i32 = 0;
                while j < n {
                    {
                        let old: V = sub(
                            vertex(PlanRef::from_raw(o), (j + 1) % n),
                            vertex(PlanRef::from_raw(o), j),
                        );
                        let new0: V = sub(xy(at(new_pts, (j + 1) % n)), xy(at(new_pts, j)));
                        if dot(old, new0) <= 0.0f64 {
                            drop(new_pts);
                            return null_mut::<Json>();
                        }
                    }
                    j += 1;
                }
            }
        }
    } else if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
        let mut c: V = V::default();
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            vertex(PlanRef::from_raw(o), 0),
            vertex(PlanRef::from_raw(o), 1),
            vertex(PlanRef::from_raw(o), 2),
            &raw mut c,
            &raw mut sweep,
        ) {
            return null_mut::<Json>();
        }
        let r: f64 = dist(c, vertex(PlanRef::from_raw(o), 0)) + amount;
        if r < 0.1f64 {
            return null_mut::<Json>();
        }
        new_pts = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < 3 {
                push(
                    new_pts,
                    point(add(
                        c,
                        mul(unit(sub(vertex(PlanRef::from_raw(o), i), c)), r),
                    )),
                );
                i += 1;
            }
        }
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        if num(o, c"r".as_ptr().cast_mut()) + amount < 0.1f64 {
            return null_mut::<Json>();
        }
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) {
        if fmin(
            num(o, c"rx".as_ptr().cast_mut()),
            num(o, c"ry".as_ptr().cast_mut()),
        ) + amount
            < 0.1f64
        {
            return null_mut::<Json>();
        }
    } else {
        return null_mut::<Json>();
    }
    let r: *mut Json = node(OBJECT);
    {
        let mut i: i32 = 0;
        while i < count(o) {
            if !(strcmp((*at(o, i)).key, c"id".as_ptr().cast_mut()) == 0) {
                put(r, (*at(o, i)).key, copy(at(o, i)));
            }
            i += 1;
        }
    }
    if !new_pts.is_null() {
        put(r, c"pts".as_ptr().cast_mut(), new_pts);
    } else if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        setnum(
            r,
            c"r".as_ptr().cast_mut(),
            num(o, c"r".as_ptr().cast_mut()) + amount,
        );
    } else {
        setnum(
            r,
            c"rx".as_ptr().cast_mut(),
            num(o, c"rx".as_ptr().cast_mut()) + amount,
        );
        setnum(
            r,
            c"ry".as_ptr().cast_mut(),
            num(o, c"ry".as_ptr().cast_mut()) + amount,
        );
    }
    let layer: *mut i8 = object_layer(plan(), o, text(o, c"layer".as_ptr().cast_mut()));
    if (*layer) != 0 {
        setstr(r, c"layer".as_ptr().cast_mut(), layer);
    }
    return r;
}

/* Keep direction changes, including retraced edges. A distance-only test
can remove real corners from short segments and retain straight long ones. */

unsafe fn simplify(o: *mut Json, duplicates: bool) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let closed: bool = flag(o, c"closed".as_ptr().cast_mut());
    let n: i32 = count(pts);
    let minimum: i32 = if (closed as i32) != 0 { 3 } else { 2 };
    if n <= minimum {
        return;
    }
    let kept: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if !duplicates
                || i == 0
                || dist(
                    vertex(PlanRef::from_raw(o), i),
                    vertex(PlanRef::from_raw(o), i - 1),
                ) > 0.05f64
            {
                (*kept.offset({
                    let old = m;
                    m += 1;
                    old
                } as isize)) = i;
            }
            i += 1;
        }
    }
    if ((duplicates as i32) != 0
        && (closed as i32) != 0
        && m > minimum
        && dist(
            vertex(PlanRef::from_raw(o), *kept.offset(0isize)),
            vertex(PlanRef::from_raw(o), *kept.offset((m - 1) as isize)),
        ) <= 0.05f64)
    {
        m -= 1;
    }
    let mut left: i32 = 0;
    if m >= minimum {
        let first: V = vertex(PlanRef::from_raw(o), *kept.offset(0isize));
        let mut prev: V = vertex(PlanRef::from_raw(o), *kept.offset((m - 1) as isize));
        {
            let mut i: i32 = 0;
            while i < m {
                {
                    let p: V = vertex(PlanRef::from_raw(o), *kept.offset(i as isize));
                    let next: V = if i + 1 == m {
                        first
                    } else {
                        vertex(PlanRef::from_raw(o), *kept.offset((i + 1) as isize))
                    };
                    let u: V = unit(sub(p, prev));
                    let v0: V = unit(sub(next, p));
                    if (!closed && (i == 0 || i + 1 == m))
                        || fabs(cross(u, v0)) >= 1e-06f64
                        || dot(u, v0) <= 0.0f64
                    {
                        (*kept.offset({
                            let old = left;
                            left += 1;
                            old
                        } as isize)) = *kept.offset(i as isize);
                    }
                    prev = p;
                }
                i += 1;
            }
        }
    }
    if left >= minimum && left < n {
        let mut to: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    if (to < left && (*kept.offset(to as isize)) == i) {
                        (*(*pts).child.offset({
                            let old = to;
                            to += 1;
                            old
                        } as isize)) = *(*pts).child.offset(i as isize);
                    } else {
                        drop(*(*pts).child.offset(i as isize));
                    }
                }
                i += 1;
            }
        }
        (*pts).n = left;
    }
    free(kept as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct JoinPart {
    pub pts: *mut Json,
    pub start: V,
    pub end: V,
    pub used: bool,
}
#[no_mangle]
pub unsafe extern "C" fn cad_join_selection() -> *mut Json {
    let n: i32 = selection_count();
    if (n < 2
        || !open_line(PlanRef::from_raw(app().sel.get()))
        || !cad_selected(app().sel.get())
        || (item_locked(app().sel.get()) as i32) != 0)
    {
        return null_mut::<Json>();
    }
    let parts: *mut JoinPart =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<JoinPart>())) as *mut JoinPart);
    let order: *mut i32 = (resize(
        null_mut::<c_void>(),
        (((2 * n - 1) as usize) * size_of::<i32>()),
    ) as *mut i32);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let o: *mut Json = selected_at(i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                (*parts.offset(i as isize)) = JoinPart::default();
                if (cad_selected(o) as i32) != 0
                    && (open_line(PlanRef::from_raw(o)) as i32) != 0
                    && !item_locked(o)
                {
                    (*parts.offset(i as isize)) = JoinPart {
                        pts: pts,
                        start: vertex(PlanRef::from_raw(o), 0),
                        end: vertex(PlanRef::from_raw(o), count(pts) - 1),
                        used: i == 0,
                    };
                }
            }
            i += 1;
        }
    }
    let mut head: i32 = n - 1;
    let mut tail: i32 = n;
    let mut total: i32 = count((*parts.offset(0isize)).pts);
    (*order.offset(head as isize)) = 1;
    let mut a: V = (*parts.offset(0isize)).start;
    let mut b: V = (*parts.offset(0isize)).end;
    'cycle2: loop {
        let before: i32 = tail - head;
        {
            let mut j: i32 = 1;
            'cycle3: while j < n {
                {
                    let part: *mut JoinPart = parts.offset(j as isize);
                    let len: i32 = count((*part).pts);
                    if ((*part).used as i32) != 0 || len == 0 || len - 1 > 65536 - total {
                        {
                            j += 1;
                            continue 'cycle3;
                        }
                    }
                    if dist((*part).start, b) <= 0.5f64 {
                        (*order.offset({
                            let old = tail;
                            tail += 1;
                            old
                        } as isize)) = j + 1;
                        b = (*part).end;
                    } else if dist((*part).end, b) <= 0.5f64 {
                        (*order.offset({
                            let old = tail;
                            tail += 1;
                            old
                        } as isize)) = -(j + 1);
                        b = (*part).start;
                    } else if dist((*part).end, a) <= 0.5f64 {
                        (*order.offset({
                            head -= 1;
                            head
                        } as isize)) = j + 1;
                        a = (*part).start;
                    } else if dist((*part).start, a) <= 0.5f64 {
                        (*order.offset({
                            head -= 1;
                            head
                        } as isize)) = -(j + 1);
                        a = (*part).end;
                    } else {
                        {
                            j += 1;
                            continue 'cycle3;
                        }
                    }
                    (*part).used = true;
                    total += len - 1;
                }
                j += 1;
            }
        }
        if tail - head == before {
            break 'cycle2;
        }
    }
    let mut out: *mut Json = null_mut::<Json>();
    if tail - head > 1 {
        let chain: *mut Json = node(ARRAY);
        {
            let mut i: i32 = head;
            while i < tail {
                {
                    let pts: *mut Json =
                        (*parts.offset((abs(*order.offset(i as isize)) - 1) as isize)).pts;
                    {
                        let mut k: i32 = if i == head { 0 } else { 1 };
                        while k < count(pts) {
                            push(
                                chain,
                                copy(at(
                                    pts,
                                    (if ((*order.offset(i as isize)) < 0) {
                                        (count(pts) - 1 - k)
                                    } else {
                                        k
                                    }),
                                )),
                            );
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        let closed: bool = total > 3 && dist(a, b) < 0.5f64;
        if closed {
            remove_at(chain, count(chain) - 1);
        }
        out = piece(
            app().sel.get(),
            c"polyline".as_ptr().cast_mut(),
            chain,
            false,
            false,
        );
        if closed {
            setbool(out, c"closed".as_ptr().cast_mut(), true);
        }
        simplify(out, false);
        {
            let mut i: i32 = n - 1;
            while i >= 0 {
                if (*parts.offset(i as isize)).used {
                    erase(plan(), selected_at(i));
                }
                i -= 1;
            }
        }
        select_one(out);
    }
    free(parts as *mut c_void);
    free(order as *mut c_void);
    return out;
}

#[no_mangle]
pub unsafe extern "C" fn cad_offset(o: *mut Json, amount: f64) -> *mut Json {
    let r: *mut Json = offset_copy(o, amount);
    if r.is_null() {
        return null_mut::<Json>();
    }
    assign_entity_id(r, c"cadShapes".as_ptr().cast_mut());
    return push(get(plan(), c"cadShapes".as_ptr().cast_mut()), r);
}

unsafe fn conversion_path(o: *mut Json, detail: i32) -> CadPath {
    if detail < 3
        || (!is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut())
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"circle".as_ptr().cast_mut(),
            )
            && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"ellipse".as_ptr().cast_mut(),
            ))
    {
        return cad_path(o, detail);
    }
    let segments: i32 = if detail > 1024 { 1024 } else { detail };
    if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
        let a: V = vertex(PlanRef::from_raw(o), 0);
        let mut center: V = V::default();
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            a,
            vertex(PlanRef::from_raw(o), 1),
            vertex(PlanRef::from_raw(o), 2),
            &raw mut center,
            &raw mut sweep,
        ) {
            return CadPath::default();
        }
        let mut out: CadPath = CadPath {
            n: segments + 1,
            ..Default::default()
        };
        out.p = (resize(null_mut::<c_void>(), ((out.n as usize) * size_of::<V>())) as *mut V);
        {
            let mut i: i32 = 0;
            while i < out.n {
                (*out.p.offset(i as isize)) = add(
                    center,
                    rotate(sub(a, center), (sweep * (i as f64)) / (segments as f64)),
                );
                i += 1;
            }
        }
        (*out.p.offset(0isize)) = a;
        (*out.p.offset(segments as isize)) = vertex(PlanRef::from_raw(o), 2);
        return out;
    }
    if flag(o, c"oval".as_ptr().cast_mut()) {
        let outline: CadPath = cad_path(o, 1024);
        if outline.n < 3 {
            return outline;
        }
        let mut length0: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < outline.n {
                length0 += dist(
                    *outline.p.offset(i as isize),
                    *outline.p.offset(((i + 1) % outline.n) as isize),
                );
                i += 1;
            }
        }
        let mut out: CadPath = CadPath {
            n: segments,
            closed: true,
            ..Default::default()
        };
        out.p = (resize(null_mut::<c_void>(), ((out.n as usize) * size_of::<V>())) as *mut V);
        let mut start: f64 = 0.0f64;
        let mut edge: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < out.n {
                {
                    let t: f64 = (length0 * (i as f64)) / (segments as f64);
                    let mut a: V = V::default();
                    let mut b: V = V::default();
                    let mut len: f64 = 0.0;
                    'cycle4: loop {
                        a = *outline.p.offset(edge as isize);
                        b = *outline.p.offset(((edge + 1) % outline.n) as isize);
                        len = dist(a, b);
                        if start + len >= t || edge == outline.n - 1 {
                            break 'cycle4;
                        }
                        start += len;
                        edge += 1;
                    }
                    (*out.p.offset(i as isize)) = add(
                        a,
                        mul(
                            sub(b, a),
                            clamp((t - start) / fmax(1e-10f64, len), 0.0f64, 1.0f64),
                        ),
                    );
                }
                i += 1;
            }
        }
        free(outline.p as *mut c_void);
        return out;
    }
    if segments == 3 {
        let mut out: CadPath = cad_path(o, 6);
        if out.n == 6 {
            out.n = 3;
            (*out.p.offset(1isize)) = *out.p.offset(2isize);
            (*out.p.offset(2isize)) = *out.p.offset(4isize);
        }
        return out;
    }
    return cad_path(o, segments);
}

#[no_mangle]
pub unsafe extern "C" fn cad_convert(o: *mut Json, target: *mut i8, detail: i32) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if o.is_null() || count(pts) == 0 || (item_locked(o) as i32) != 0 {
        return false;
    }
    if strcmp(target, c"flip".as_ptr().cast_mut()) == 0 {
        let a: V = vertex(PlanRef::from_raw(o), 0);
        let b: V = vertex(PlanRef::from_raw(o), count(pts) - 1);
        if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
            let mut mid: V = sub(mul(add(a, b), 0.5f64), mul(perp(sub(b, a)), 0.2f64));
            mid = v(
                floor(mid.x * 1000.0f64 + 0.5f64) / 1000.0f64,
                floor(mid.y * 1000.0f64 + 0.5f64) / 1000.0f64,
            );
            setstr(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
            put(o, c"pts".as_ptr().cast_mut(), arc_pts(a, mid, b));
        } else if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
            setstr(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
            put(o, c"pts".as_ptr().cast_mut(), segment_pts(a, b));
        } else {
            return false;
        }
    } else if strcmp(target, c"close".as_ptr().cast_mut()) == 0 {
        if count(pts) < 3
            || (!is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"polyline".as_ptr().cast_mut(),
            ) && !is(
                o,
                c"kind".as_ptr().cast_mut(),
                c"spline".as_ptr().cast_mut(),
            ))
        {
            return false;
        }
        if flag(o, c"closed".as_ptr().cast_mut()) {
            unset(o, c"closed".as_ptr().cast_mut());
            unset(o, c"rect".as_ptr().cast_mut());
            unset(o, c"box".as_ptr().cast_mut());
            unset(o, c"fill".as_ptr().cast_mut());
        } else {
            setbool(o, c"closed".as_ptr().cast_mut(), true);
        }
    } else if strcmp(target, c"simplify".as_ptr().cast_mut()) == 0
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        simplify(o, true);
    } else if strcmp(target, c"spline".as_ptr().cast_mut()) == 0
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && count(pts) > 2
    {
        unset(o, c"rect".as_ptr().cast_mut());
        unset(o, c"box".as_ptr().cast_mut());
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        );
    } else if strcmp(target, c"unspline".as_ptr().cast_mut()) == 0
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        );
    } else if (strcmp(target, c"construction".as_ptr().cast_mut()) == 0
        || strcmp(target, c"line".as_ptr().cast_mut()) == 0)
        && (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
    {
        let guide: bool = strcmp(target, c"construction".as_ptr().cast_mut()) == 0;
        setbool(o, c"construction".as_ptr().cast_mut(), guide);
        unset(o, c"infinite".as_ptr().cast_mut());
        setstr(
            o,
            c"layer".as_ptr().cast_mut(),
            if (guide as i32) != 0 {
                c"cad-construction".as_ptr().cast_mut()
            } else {
                c"cad".as_ptr().cast_mut()
            },
        );
    } else if strcmp(target, c"polyline".as_ptr().cast_mut()) == 0
        || strcmp(target, c"cloud".as_ptr().cast_mut()) == 0
        || strcmp(target, c"segments".as_ptr().cast_mut()) == 0
    {
        let path0: CadPath = conversion_path(o, detail);
        let cloud: bool = strcmp(target, c"cloud".as_ptr().cast_mut()) == 0;
        let split: bool = strcmp(target, c"segments".as_ptr().cast_mut()) == 0;
        if (path0.n < 2
            || ((cloud as i32) != 0 && !path0.closed)
            || ((split as i32) != 0 && path0.n > 4096))
        {
            free(path0.p as *mut c_void);
            return false;
        }
        if split {
            select_one(null_mut::<Json>());
            {
                let mut i: i32 = if (path0.closed as i32) != 0 { 0 } else { 1 };
                while i < path0.n {
                    {
                        let a: V = *path0.p.offset((((i + path0.n) - 1) % path0.n) as isize);
                        let b: V = *path0.p.offset(i as isize);
                        if dist(a, b) > 0.05f64 {
                            toggle_selection(piece(
                                o,
                                c"line".as_ptr().cast_mut(),
                                segment_pts(a, b),
                                i == 1,
                                i == path0.n - 1,
                            ));
                        }
                    }
                    i += 1;
                }
            }
            free(path0.p as *mut c_void);
            if selection_count() == 0 {
                return false;
            }
            erase(plan(), o);
            return true;
        }
        let points: *mut Json = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < path0.n {
                push(points, point(*path0.p.offset(i as isize)));
                i += 1;
            }
        }
        free(path0.p as *mut c_void);
        if cloud {
            let mark: *mut Json = create(
                plan(),
                c"annotations".as_ptr().cast_mut(),
                text(o, c"levelId".as_ptr().cast_mut()),
            );
            setstr(
                mark,
                c"kind".as_ptr().cast_mut(),
                c"cloud".as_ptr().cast_mut(),
            );
            setnum(mark, c"arc".as_ptr().cast_mut(), 15.0f64);
            put(mark, c"pts".as_ptr().cast_mut(), points);
            select_one(mark);
            erase(plan(), o);
            return true;
        }
        unset(o, c"r".as_ptr().cast_mut());
        unset(o, c"rx".as_ptr().cast_mut());
        unset(o, c"ry".as_ptr().cast_mut());
        unset(o, c"rot".as_ptr().cast_mut());
        unset(o, c"oval".as_ptr().cast_mut());
        setstr(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        );
        put(o, c"pts".as_ptr().cast_mut(), points);
        if path0.closed {
            setbool(o, c"closed".as_ptr().cast_mut(), true);
        }
    } else {
        return false;
    }
    return true;
}

fn in_box(p: V, a: V, b: V) -> bool {
    return p.x >= fmin(a.x, b.x) - 1e-06f64
        && p.x <= fmax(a.x, b.x) + 1e-06f64
        && p.y >= fmin(a.y, b.y) - 1e-06f64
        && p.y <= fmax(a.y, b.y) + 1e-06f64;
}

unsafe fn stretchable(o: *mut Json, a: V, b: V) -> bool {
    if !here(o) {
        return false;
    }
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let mut included: bool = count(pts) == 0
        && !get(o, c"at".as_ptr().cast_mut()).is_null()
        && (in_box(pt(o, c"at".as_ptr().cast_mut()), a, b) as i32) != 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(pts) {
            if in_box(xy(at(pts, i)), a, b) {
                included = true;
                break 'cycle1;
            }
            i += 1;
        }
    }
    if !included {
        return false;
    }
    let layer: *mut i8 = object_layer(plan(), o, default_layer(o));
    return (visible(plan(), layer, false) as i32) != 0 && !layer_locked(layer);
}

fn shifted(p: V, delta: V) -> V {
    let q: V = add(p, delta);
    return v(
        floor(q.x * 1000.0f64 + 0.5f64) * 0.001f64,
        floor(q.y * 1000.0f64 + 0.5f64) * 0.001f64,
    );
}

unsafe fn stretch_body(o: *mut Json, a: V, b: V, delta: V) {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    if count(pts) == 0 {
        let tip: V = pt(o, c"tip".as_ptr().cast_mut());
        translate_body(
            o,
            sub(
                shifted(pt(o, c"at".as_ptr().cast_mut()), delta),
                pt(o, c"at".as_ptr().cast_mut()),
            ),
        );
        if (is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) as i32) != 0
            && !get(o, c"tip".as_ptr().cast_mut()).is_null()
        {
            setpt(o, c"tip".as_ptr().cast_mut(), tip);
        }
        return;
    }
    let mut moved: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            {
                let p: V = xy(at(pts, i));
                if in_box(p, a, b) {
                    setxy(at(pts, i), shifted(p, delta));
                    moved += 1;
                }
            }
            i += 1;
        }
    }
    if (moved < count(pts)
        && ((flag(o, c"box".as_ptr().cast_mut()) as i32) != 0
            || (flag(o, c"rect".as_ptr().cast_mut()) as i32) != 0))
    {
        let u: V = sub(
            vertex(PlanRef::from_raw(o), 1),
            vertex(PlanRef::from_raw(o), 0),
        );
        let w: V = sub(
            vertex(PlanRef::from_raw(o), 3),
            vertex(PlanRef::from_raw(o), 0),
        );
        if count(pts) != 4
            || length(u) < 0.05f64
            || length(w) < 0.05f64
            || fabs(dot(unit(u), unit(w))) > 0.0001f64
            || dist(
                vertex(PlanRef::from_raw(o), 2),
                add(vertex(PlanRef::from_raw(o), 1), w),
            ) > 0.002f64
        {
            unset(o, c"rect".as_ptr().cast_mut());
            unset(o, c"box".as_ptr().cast_mut());
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_stretch(a: V, b: V, delta: V) -> bool {
    if length(delta) < 0.0005f64 {
        return false;
    }
    let mut groups: [*mut i8; 3] = [
        c"cadShapes".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"cadBlocks".as_ptr().cast_mut(),
    ];
    let mut ok: bool = false;
    {
        let mut k: i32 = 0;
        while (k < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let items: *mut Json = get(plan(), groups[k as usize]);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(items) {
                        {
                            let o: *mut Json = at(items, i);
                            if !stretchable(o, a, b) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            stretch_body(o, a, b, delta);
                            ok = true;
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn cad_stretch_preview(o: *mut Json) -> *mut Json {
    if app().variant.get() != CAD_STRETCH
        || app().drag.get() != DRAG_CAD
        || (app().printing.get() as i32) != 0
        || get(app().tool_options.get(), c"a".as_ptr().cast_mut()).is_null()
    {
        return null_mut::<Json>();
    }
    let a: V = pt(app().tool_options.get(), c"a".as_ptr().cast_mut());
    let b: V = pt(app().tool_options.get(), c"b".as_ptr().cast_mut());
    if !stretchable(o, a, b) {
        return null_mut::<Json>();
    }
    let preview: *mut Json = copy(o);
    stretch_body(preview, a, b, sub(app().end.get(), app().start.get()));
    return preview;
}

#[no_mangle]
pub unsafe extern "C" fn cad_stretch_start(q: V) {
    let ops: *mut Json = app().tool_options.get();
    if get(ops, c"a".as_ptr().cast_mut()).is_null()
        || !in_box(
            q,
            pt(ops, c"a".as_ptr().cast_mut()),
            pt(ops, c"b".as_ptr().cast_mut()),
        )
    {
        unset(ops, c"a".as_ptr().cast_mut());
        unset(ops, c"b".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_stretch_release(start: V, end: V) {
    let ops: *mut Json = app().tool_options.get();
    if get(ops, c"a".as_ptr().cast_mut()).is_null() {
        if fabs(start.x - end.x) >= 1.0f64 && fabs(start.y - end.y) >= 1.0f64 {
            setpt(ops, c"a".as_ptr().cast_mut(), start);
            setpt(ops, c"b".as_ptr().cast_mut(), end);
        }
        return;
    }
    let a: V = pt(ops, c"a".as_ptr().cast_mut());
    let b: V = pt(ops, c"b".as_ptr().cast_mut());
    let delta: V = sub(end, start);
    if cad_stretch(a, b, delta) {
        setpt(ops, c"a".as_ptr().cast_mut(), add(a, delta));
        setpt(ops, c"b".as_ptr().cast_mut(), add(b, delta));
        changed(true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_picking() -> bool {
    let cmd: i32 = app().variant.get();
    return cmd == CAD_PICK
        || cmd == CAD_BREAK
        || cmd == CAD_JOIN
        || cmd == CAD_FILLET
        || cmd == CAD_CHAMFER
        || cmd == CAD_TRIM
        || cmd == CAD_EXTEND;
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit_motion(p: V, keys: u64) {
    app().snap_active.set(false);
    if app().variant.get() == CAD_BREAK {
        snap_position(
            p,
            false,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            false,
        );
    } else {
        let hit: *mut Json = cad_target(p);
        if !hit.is_null() {
            setstr(
                app().tool_options.get(),
                c"hover".as_ptr().cast_mut(),
                id(hit),
            );
        } else {
            unset(app().tool_options.get(), c"hover".as_ptr().cast_mut());
        }
    }
    redraw();
}

unsafe fn restore_boundaries(ids: *mut Json) {
    let shapes: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    select_one(null_mut::<Json>());
    {
        let mut i: i32 = 0;
        while i < count(ids) {
            {
                let target: *mut Json = find_id(shapes, id(at(ids, i)));
                if (cad_selected(target) as i32) != 0 && !item_locked(target) {
                    toggle_selection(target);
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit_click(p: V) -> bool {
    let cmd: i32 = app().variant.get();
    if !cad_picking() {
        return false;
    }
    let ops: *mut Json = app().tool_options.get();
    let o: *mut Json = cad_target(p);
    let shapes: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
    if cmd == CAD_PICK {
        select_one(o);
        set_tool(SELECT_TOOL);
        return true;
    }
    let mut ok: bool = false;
    if cmd == CAD_BREAK {
        let mut src: *mut Json = find_id(shapes, text(ops, c"target".as_ptr().cast_mut()));
        if src.is_null() {
            src = o;
        }
        if !src.is_null() && !item_locked(src) {
            ok = cad_split(
                src,
                snap_position(p, false, keydown(17), keydown(83), false),
            );
        }
    } else if cmd == CAD_TRIM || cmd == CAD_EXTEND {
        let boundaries: *mut Json = get(ops, c"boundaries".as_ptr().cast_mut());
        if count(boundaries) == 0 && !o.is_null() {
            setstr(
                push(
                    ensure(ops, c"boundaries".as_ptr().cast_mut(), ARRAY),
                    node(OBJECT),
                ),
                c"id".as_ptr().cast_mut(),
                id(o),
            );
            select_one(o);
            redraw();
            return true;
        }
        if o.is_null() {
            return true;
        }
        if cad_trim(o, p, boundaries, cmd == CAD_EXTEND) {
            restore_boundaries(boundaries);
            unset(ops, c"hover".as_ptr().cast_mut());
            changed(true);
            return true;
        }
    } else if !o.is_null() {
        let first: *mut Json = find_id(shapes, text(ops, c"first".as_ptr().cast_mut()));
        if first.is_null() {
            if !open_line(PlanRef::from_raw(o)) || count(get(o, c"pts".as_ptr().cast_mut())) != 2 {
                notice(wide_ptr!("Choose a straight CAD line."));
                return true;
            }
            setstr(ops, c"first".as_ptr().cast_mut(), id(o));
            setpt(ops, c"pick".as_ptr().cast_mut(), p);
            select_one(o);
            redraw();
            return true;
        }
        let cfg: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
        let amount: f64 = if cmd == CAD_CHAMFER {
            number(cfg, c"chamfer".as_ptr().cast_mut(), 6.0f64)
        } else {
            number(cfg, c"filletRadius".as_ptr().cast_mut(), 12.0f64)
        };
        ok = cad_edit(
            first,
            pt(ops, c"pick".as_ptr().cast_mut()),
            o,
            p,
            cmd,
            amount,
        );
    }
    if !ok {
        notice(if cmd == CAD_BREAK {
            wide_ptr!("Click between the endpoints of a CAD line, arc, circle or polyline.")
        } else {
            (if cmd == CAD_TRIM || cmd == CAD_EXTEND {
                wide_ptr!("Select a line or open polyline that can meet the cutting boundary.")
            } else {
                wide_ptr!(
                    "Choose two intersecting line directions with enough room for the corner."
                )
            })
        });
        return true;
    }
    set_tool(SELECT_TOOL);
    changed(true);
    return true;
}

unsafe fn set_radius() {
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Corner"),
            path: c"filletRadius".as_ptr().cast_mut(),
            label: wide_ptr!("Fillet radius"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 12000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Corner"),
            path: c"chamfer".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer distance"),
            type_: DISTANCE,
            initial: 6.0f64,
            min: 0.0f64,
            max: 12000.0f64,
            ..Default::default()
        },
    ];
    let cfg: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
    let draft: *mut Json = if !cfg.is_null() {
        copy(cfg)
    } else {
        node(OBJECT)
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Fillet and Chamfer"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 2]>() / size_of::<Setting>()) as i32),
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        put(
            settings(plan()),
            c"cadDefaults".as_ptr().cast_mut(),
            copy(draft),
        );
        changed(true);
    }
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OffsetEdit {
    pub ui: *mut Inspector,
    pub copies: *mut Json,
    pub distance: f64,
    pub side: i32,
    pub count: [i8; 80],
}
impl Default for OffsetEdit {
    fn default() -> Self {
        Self {
            ui: null_mut(),
            copies: null_mut(),
            distance: 0.0,
            side: 0,
            count: [0; 80],
        }
    }
}

unsafe extern "C" fn offset_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let state: *mut OffsetEdit = context as *mut OffsetEdit;
    let side: i32 = if (is(
        edits,
        c"side".as_ptr().cast_mut(),
        c"both".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        2
    } else {
        (if (is(
            edits,
            c"side".as_ptr().cast_mut(),
            c"in".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (-1i32)
        } else {
            1
        })
    };
    let distance: f64 = number(
        edits,
        c"distance".as_ptr().cast_mut(),
        (*(*(*state).ui).fields.offset(0isize)).initial,
    );
    if !(*state).copies.is_null() && distance == (*state).distance && side == (*state).side {
        return;
    }
    (*state).distance = distance;
    (*state).side = side;
    drop((*state).copies);
    (*state).copies = node(ARRAY);
    (*(*state).ui).validation_error = null_mut::<u16>();
    if side == 2 && selection_count() > 2048 {
        (*(*state).ui).validation_error =
            wide_ptr!("Select up to 2,048 shapes for a two-sided offset.");
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() && (*(*state).ui).validation_error.is_null() {
            {
                let o: *mut Json = selected_at(i);
                if !cad_selected(o) {
                    (*(*state).ui).validation_error =
                        wide_ptr!("Select CAD lines, polylines, arcs, circles or ellipses.");
                    break 'cycle1;
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < (if side == 2 { 2 } else { 1 }) {
                        {
                            let r: *mut Json = offset_copy(
                                o,
                                if side < 0 || k != 0 {
                                    (-distance)
                                } else {
                                    distance
                                },
                            );
                            if r.is_null() {
                                (*(*state).ui).validation_error = wide_ptr!("Cannot offset every selected shape. Choose a smaller distance or a different side.");
                                break 'cycle2;
                            }
                            push((*state).copies, r);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !(*(*state).ui).validation_error.is_null() {
        strcpy(
            &raw mut (*state).count as *mut i8,
            c"No copies".as_ptr().cast_mut(),
        );
    } else {
        snprintf(
            &raw mut (*state).count as *mut i8,
            size_of::<[i8; 80]>(),
            if count((*state).copies) == 1 {
                c"%d selected, %d copy".as_ptr().cast_mut()
            } else {
                c"%d selected, %d copies".as_ptr().cast_mut()
            },
            selection_count(),
            count((*state).copies),
        );
    }
    refresh_inspector_field(h, c"_count".as_ptr().cast_mut());
}

unsafe fn make_offset() {
    let opts: *mut Json = node(OBJECT);
    let cfg: *mut Json = get(settings(plan()), c"cadDefaults".as_ptr().cast_mut());
    let mut state: OffsetEdit = OffsetEdit::default();
    let mut f: [Setting; 3] = [
        Setting {
            page: wide_ptr!("Offset"),
            path: c"distance".as_ptr().cast_mut(),
            label: wide_ptr!("Distance"),
            type_: POSITIVE,
            initial: number(cfg, c"offset".as_ptr().cast_mut(), 12.0f64),
            min: 0.1f64,
            max: 100000.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Offset"),
            path: c"side".as_ptr().cast_mut(),
            label: wide_ptr!("Side"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"out=Outside or left|in=Inside or right|both=Both sides"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Offset"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Result"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut state.count as *mut i8,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Offset"),
        target: opts,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
        context: &raw mut state as *mut c_void,
        on_edit: Some(offset_changed),
        ..Default::default()
    };
    state.ui = &raw mut ui;
    if (inspect_settings(&raw mut ui) as i32) != 0 && count(state.copies) != 0 {
        setnum(
            ensure(settings(plan()), c"cadDefaults".as_ptr().cast_mut(), OBJECT),
            c"offset".as_ptr().cast_mut(),
            state.distance,
        );
        select_one(null_mut::<Json>());
        let list: *mut Json = get(plan(), c"cadShapes".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(state.copies) {
                {
                    let o: *mut Json = at(state.copies, i);
                    assign_entity_id(o, c"cadShapes".as_ptr().cast_mut());
                    push(list, o);
                    toggle_selection(o);
                }
                i += 1;
            }
        }
        (*state.copies).n = 0;
        changed(true);
    }
    drop(state.copies);
    drop(opts);
}

unsafe fn convert_dialog(o: *mut Json) -> bool {
    let rows: *mut Json = node(ARRAY);
    if !is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    ) {
        setstr(
            list_row(rows, c"Polyline".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        );
    }
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && count(get(o, c"pts".as_ptr().cast_mut())) > 2
    {
        setstr(
            list_row(rows, c"Spline".as_ptr().cast_mut(), null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        );
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"spline".as_ptr().cast_mut(),
    ) {
        setstr(
            list_row(
                rows,
                c"Polyline through control points".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            c"unspline".as_ptr().cast_mut(),
        );
    }
    if is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) {
        setstr(
            list_row(
                rows,
                if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                    c"Plain line".as_ptr().cast_mut()
                } else {
                    c"Construction line".as_ptr().cast_mut()
                },
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            if (flag(o, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                c"line".as_ptr().cast_mut()
            } else {
                c"construction".as_ptr().cast_mut()
            },
        );
    }
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
    {
        setstr(
            list_row(
                rows,
                c"Revision cloud".as_ptr().cast_mut(),
                null_mut::<i8>(),
            ),
            c"id".as_ptr().cast_mut(),
            c"cloud".as_ptr().cast_mut(),
        );
    }
    setstr(
        list_row(
            rows,
            c"Separate line segments".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"segments".as_ptr().cast_mut(),
    );
    let curve: bool = (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let draft: *mut Json = node(OBJECT);
    setstr(draft, c"target".as_ptr().cast_mut(), id(at(rows, 0)));
    let mut f: [Setting; 2] = [
        Setting {
            page: wide_ptr!("Polyline"),
            path: c"target".as_ptr().cast_mut(),
            label: wide_ptr!("Convert to"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: rows,
        },
        Setting {
            page: wide_ptr!("Polyline"),
            path: c"sides".as_ptr().cast_mut(),
            label: if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Number of segments")
            } else {
                wide_ptr!("Number of sides")
            },
            type_: INTEGER,
            initial: 24.0f64,
            min: 3.0f64,
            max: 1024.0f64,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Convert Polyline"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: if (curve as i32) != 0 { 2 } else { 1 },
        ..Default::default()
    };
    let mut ok: bool = false;
    if inspect_settings(&raw mut ui) {
        ok = cad_convert(
            o,
            text(draft, c"target".as_ptr().cast_mut()),
            if (curve as i32) != 0 {
                (number(draft, c"sides".as_ptr().cast_mut(), 24.0f64) as i32)
            } else {
                96
            },
        );
        if !ok {
            notice(wide_ptr!("This shape cannot be converted. Check the shape and the requested number of segments."));
        }
    }
    drop(draft);
    drop(rows);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn cad_edit_command(cmd: i32) -> bool {
    if cmd == CAD_SET_RADIUS {
        set_radius();
        return true;
    }
    if cmd == CAD_STRETCH {
        start_variant(RECT_TOOL, cmd, node(OBJECT));
        return true;
    }
    if cmd == CAD_PICK
        || cmd == CAD_BREAK
        || cmd == CAD_TRIM
        || cmd == CAD_EXTEND
        || cmd == CAD_JOIN
        || cmd == CAD_FILLET
        || cmd == CAD_CHAMFER
    {
        let opts: *mut Json = node(OBJECT);
        if cmd == CAD_BREAK && (cad_selected(app().sel.get()) as i32) != 0 {
            setstr(opts, c"target".as_ptr().cast_mut(), id(app().sel.get()));
        }
        if (cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER)
            && (cad_selected(app().sel.get()) as i32) != 0
            && (open_line(PlanRef::from_raw(app().sel.get())) as i32) != 0
            && count(get(app().sel.get(), c"pts".as_ptr().cast_mut())) == 2
        {
            let a: V = vertex(PlanRef::from_raw(app().sel.get()), 0);
            let b: V = vertex(PlanRef::from_raw(app().sel.get()), 1);
            let q: V = (if ((app().have_click.get() as i32) != 0
                && dist(
                    closest(app().last_click.get(), a, b),
                    app().last_click.get(),
                ) * tool_zoom()
                    < 12.0f64)
            {
                app().last_click.get()
            } else {
                mul(add(a, b), 0.5f64)
            });
            setstr(opts, c"first".as_ptr().cast_mut(), id(app().sel.get()));
            setpt(opts, c"pick".as_ptr().cast_mut(), q);
        }
        if cmd == CAD_TRIM || cmd == CAD_EXTEND {
            let a: *mut Json = put(opts, c"boundaries".as_ptr().cast_mut(), node(ARRAY));
            {
                let mut i: i32 = 0;
                while i < selection_count() {
                    if cad_selected(selected_at(i)) {
                        setstr(
                            push(a, node(OBJECT)),
                            c"id".as_ptr().cast_mut(),
                            id(selected_at(i)),
                        );
                    }
                    i += 1;
                }
            }
        }
        start_variant(SELECT_TOOL, cmd, opts);
        return true;
    }
    if cmd != CAD_LINE_ARC
        && cmd != CAD_CLOSE
        && cmd != CAD_SIMPLIFY
        && cmd != CAD_CONVERT
        && cmd != CAD_OFFSET
        && cmd != CAD_JOIN_CHAINS
        && cmd != CAD_SPLIT_LINES
    {
        return false;
    }
    if !cad_selected(app().sel.get()) {
        notice(wide_ptr!("Select a CAD object first."));
        return true;
    }
    {
        let mut i: i32 = 0;
        while i < selection_count() {
            if item_locked(selected_at(i)) {
                return true;
            }
            i += 1;
        }
    }
    if cmd == CAD_OFFSET {
        make_offset();
        return true;
    }
    if cmd == CAD_CONVERT {
        if convert_dialog(app().sel.get()) {
            changed(true);
        }
        return true;
    }
    let mut ok: bool = false;
    if cmd == CAD_JOIN_CHAINS {
        ok = (cad_join_selection() != (null_mut::<c_void>() as *mut Json));
    } else if cmd == CAD_SPLIT_LINES {
        ok = cad_convert(app().sel.get(), c"segments".as_ptr().cast_mut(), 96);
    } else {
        {
            let mut i: i32 = 0;
            while i < selection_count() {
                {
                    let o: *mut Json = selected_at(i);
                    if (cad_selected(o) as i32) != 0
                        && (cad_convert(
                            o,
                            if cmd == CAD_LINE_ARC {
                                c"flip".as_ptr().cast_mut()
                            } else {
                                (if cmd == CAD_CLOSE {
                                    c"close".as_ptr().cast_mut()
                                } else {
                                    c"simplify".as_ptr().cast_mut()
                                })
                            },
                            0,
                        ) as i32)
                            != 0
                    {
                        ok = true;
                    }
                }
                i += 1;
            }
        }
    }
    if ok {
        changed(true);
    } else {
        notice(wide_ptr!("Select a compatible CAD shape. Joining needs open lines or polylines with matching endpoints."));
    }
    return true;
}
