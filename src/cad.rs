use crate::*;
unsafe fn control(pts: *mut Json, i: i32, closed: bool) -> V {
    let n: i32 = count(pts);
    return xy(at(
        pts,
        (if (closed as i32) != 0 {
            ((i + n) % n)
        } else {
            (if i < 0 {
                0
            } else {
                (if i >= n { (n - 1) } else { i })
            })
        }),
    ));
}

unsafe fn spline_at(a: V, b: V, c: V, d: V, t: f64) -> V {
    let u: V = mul(sub(c, a), 0.5f64);
    let w: V = mul(sub(d, b), 0.5f64);
    return add(
        add(
            mul(b, (1.0f64 + 2.0f64 * t) * (1.0f64 - t) * (1.0f64 - t)),
            mul(c, t * t * (3.0f64 - 2.0f64 * t)),
        ),
        add(
            mul(u, t * (1.0f64 - t) * (1.0f64 - t)),
            mul(w, t * t * (t - 1.0f64)),
        ),
    );
}

// Include extrema between control points without depending on display tessellation.

unsafe fn spline_extrema(box_: *mut Bounds, a: V, b: V, c: V, d: V, u: f64, w: f64, delta: f64) {
    let qa: f64 = 3.0f64 * ((u + w) - 2.0f64 * delta);
    let qb: f64 = 2.0f64 * (3.0f64 * delta - 2.0f64 * u - w);
    let mut roots: [f64; 2] = [0.0; 2];
    let mut n: i32 = 0;
    if fabs(qa) < 1e-12f64 {
        if fabs(qb) > 1e-12f64 {
            (*(&raw mut roots as *mut f64).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = (-u) / qb;
        }
    } else {
        let disc: f64 = qb * qb - 4.0f64 * qa * u;
        if disc >= 0.0f64 {
            let q: f64 = (-0.5f64) * (qb + copysign(sqrt(disc), qb));
            (*(&raw mut roots as *mut f64).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = q / qa;
            if q != 0.0f64 {
                (*(&raw mut roots as *mut f64).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = u / q;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            if ((*(&raw mut roots as *mut f64).offset(i as isize)) > 0.0f64
                && (*(&raw mut roots as *mut f64).offset(i as isize)) < 1.0f64)
            {
                include(
                    box_,
                    spline_at(a, b, c, d, *(&raw mut roots as *mut f64).offset(i as isize)),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn include_cad(box_: *mut Bounds, shape: *mut Json) {
    let pts: *mut Json = get(shape, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n == 0 || n > 65536 {
        return;
    }
    let a: V = xy(at(pts, 0));
    if (is(
        shape,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            shape,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let rx: f64 = number(
            shape,
            c"rx".as_ptr().cast_mut(),
            num(shape, c"r".as_ptr().cast_mut()),
        );
        let ry: f64 = number(shape, c"ry".as_ptr().cast_mut(), rx);
        let rot: f64 = num(shape, c"rot".as_ptr().cast_mut());
        let co: f64 = cos(rot);
        let si: f64 = sin(rot);
        if rx <= 0.0f64 || ry <= 0.0f64 {
            return;
        }
        let mut radius: V = zeroed::<V>();
        if flag(shape, c"oval".as_ptr().cast_mut()) {
            let r: f64 = fmin(rx, ry);
            let arm: V = rotate(v(rx - r, ry - r), rot);
            radius = v(fabs(arm.x) + r, fabs(arm.y) + r);
        } else {
            radius = v(hypot(rx * co, ry * si), hypot(rx * si, ry * co));
        }
        include(box_, sub(a, radius));
        include(box_, add(a, radius));
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            include(box_, xy(at(pts, i)));
            i += 1;
        }
    }
    if n == 3
        && (is(
            shape,
            c"kind".as_ptr().cast_mut(),
            c"arc".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let mut center: V = zeroed::<V>();
        let mut sweep: f64 = 0.0;
        if !arc_geometry(
            a,
            xy(at(pts, 1)),
            xy(at(pts, 2)),
            &raw mut center,
            &raw mut sweep,
        ) {
            return;
        }
        let arm: V = sub(a, center);
        let r: f64 = length(arm);
        let mut axes: [V; 4] = [v(r, 0.0f64), v(0.0f64, r), v(-r, 0.0f64), v(0.0f64, -r)];
        {
            let mut j: i32 = 0;
            while j < 4 {
                {
                    let mut angle: f64 = atan2(
                        cross(arm, *(&raw mut axes as *mut V).offset(j as isize)),
                        dot(arm, *(&raw mut axes as *mut V).offset(j as isize)),
                    );
                    if angle * sweep < 0.0f64 {
                        angle += if sweep > 0.0f64 {
                            (2.0f64 * 3.141592653589793f64)
                        } else {
                            ((-2i32 as f64) * 3.141592653589793f64)
                        };
                    }
                    if fabs(angle) <= fabs(sweep) {
                        include(
                            box_,
                            add(center, *(&raw mut axes as *mut V).offset(j as isize)),
                        );
                    }
                }
                j += 1;
            }
        }
    } else if (n >= 3
        && n < 65536
        && (is(
            shape,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        let closed: bool = flag(shape, c"closed".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            while (j < (if (closed as i32) != 0 { n } else { (n - 1) })) {
                {
                    let p: V = control(pts, j - 1, closed);
                    let q: V = control(pts, j, closed);
                    let r: V = control(pts, j + 1, closed);
                    let s: V = control(pts, j + 2, closed);
                    let u: V = mul(sub(r, p), 0.5f64);
                    let w: V = mul(sub(s, q), 0.5f64);
                    let diff: V = sub(r, q);
                    spline_extrema(box_, p, q, r, s, u.x, w.x, diff.x);
                    spline_extrema(box_, p, q, r, s, u.y, w.y, diff.y);
                }
                j += 1;
            }
        }
    }
}

/* Returns a ring without a repeated closing vertex. The caller frees the vertices. */

#[no_mangle]
pub unsafe extern "C" fn cad_path(o: *mut Json, detail: i32) -> CadPath {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if n == 0 || n > 65536 {
        return zeroed::<CadPath>();
    }
    let mut path0: CadPath = CadPath {
        closed: flag(o, c"closed".as_ptr().cast_mut()),
        ..zeroed()
    };
    let a: V = xy(at(pts, 0));
    let mut center: V = zeroed::<V>();
    let mut sweep: f64 = 0.0;
    let sides: i32 = clamp(
        (if detail != 0 { detail } else { 96 }) as f64,
        4.0f64,
        1024.0f64,
    ) as i32;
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
    {
        let rx: f64 = number(
            o,
            c"rx".as_ptr().cast_mut(),
            num(o, c"r".as_ptr().cast_mut()),
        );
        let ry: f64 = number(o, c"ry".as_ptr().cast_mut(), rx);
        let rot: f64 = num(o, c"rot".as_ptr().cast_mut());
        if rx <= 0.0f64 || ry <= 0.0f64 {
            return path0;
        }
        path0.closed = true;
        path0.p = (resize(
            null_mut::<c_void>(),
            (((sides + 4) as usize) * size_of::<V>()),
        ) as *mut V);
        if flag(o, c"oval".as_ptr().cast_mut()) {
            let r: f64 = fmin(rx, ry);
            {
                let mut j: i32 = 0;
                while j < 4 {
                    {
                        let corner: V = v(
                            ((if j == 0 || j == 3 { 1 } else { (-1i32) }) as f64) * (rx - r),
                            (((if j < 2 { 1 } else { (-1i32) }) as f64) * (ry - r)),
                        );
                        {
                            let mut i: i32 = 0;
                            while i <= sides / 4 {
                                {
                                    let q: V = add(
                                        a,
                                        rotate(
                                            add(
                                                corner,
                                                rotate(
                                                    v(r, 0.0f64),
                                                    (((j as f64)
                                                        + (i as f64) / ((sides / 4) as f64))
                                                        * 3.141592653589793f64)
                                                        / 2.0f64,
                                                ),
                                            ),
                                            rot,
                                        ),
                                    );
                                    if path0.n == 0
                                        || dist(*path0.p.offset((path0.n - 1) as isize), q)
                                            > 1e-06f64
                                    {
                                        (*path0.p.offset({
                                            let place = &raw mut path0.n;
                                            let old = *place;
                                            *place += 1;
                                            old
                                        }
                                            as isize)) = q;
                                    }
                                }
                                i += 1;
                            }
                        }
                    }
                    j += 1;
                }
            }
            if (path0.n > 1
                && dist(
                    *path0.p.offset(0isize),
                    *path0.p.offset((path0.n - 1) as isize),
                ) < 1e-06f64)
            {
                path0.n -= 1;
            }
        } else {
            {
                let mut i: i32 = 0;
                while i < sides {
                    {
                        let t: f64 = (2.0f64 * 3.141592653589793f64 * (i as f64)) / (sides as f64);
                        (*path0.p.offset({
                            let place = &raw mut path0.n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = add(a, rotate(v(rx * cos(t), ry * sin(t)), rot));
                    }
                    i += 1;
                }
            }
        }
    } else if n == 3
        && (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        && (arc_geometry(
            a,
            xy(at(pts, 1)),
            xy(at(pts, 2)),
            &raw mut center,
            &raw mut sweep,
        ) as i32)
            != 0
    {
        let parts: i32 = fmax(
            2.0f64,
            ceil(((sides as f64) * fabs(sweep)) / (2.0f64 * 3.141592653589793f64)),
        ) as i32;
        path0.p = (resize(
            null_mut::<c_void>(),
            (((parts + 1) as usize) * size_of::<V>()),
        ) as *mut V);
        {
            let mut i: i32 = 0;
            while i <= parts {
                (*path0.p.offset({
                    let place = &raw mut path0.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = add(
                    center,
                    rotate(sub(a, center), (sweep * (i as f64)) / (parts as f64)),
                );
                i += 1;
            }
        }
    } else if (n >= 3
        && (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && n < 65536)
    {
        let spans: i32 = if (path0.closed as i32) != 0 {
            n
        } else {
            (n - 1)
        };
        let per: i32 = clamp((sides / 8) as f64, 1.0f64, (65535 / spans) as f64) as i32;
        path0.p = (resize(
            null_mut::<c_void>(),
            (((spans as usize) * (per as usize) + 1usize) * size_of::<V>()),
        ) as *mut V);
        {
            let mut i: i32 = 0;
            while i < spans {
                {
                    let p0: V = control(pts, i - 1, path0.closed);
                    let p1: V = control(pts, i, path0.closed);
                    let p2: V = control(pts, i + 1, path0.closed);
                    let p3: V = control(pts, i + 2, path0.closed);
                    {
                        let mut k: i32 = 0;
                        while k < per {
                            (*path0.p.offset({
                                let place = &raw mut path0.n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = spline_at(p0, p1, p2, p3, (k as f64) / (per as f64));
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        if !path0.closed {
            (*path0.p.offset({
                let place = &raw mut path0.n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = xy(at(pts, n - 1));
        }
    } else {
        path0.p = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
        {
            let mut i: i32 = 0;
            while i < count(pts) {
                (*path0.p.offset({
                    let place = &raw mut path0.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = xy(at(pts, i));
                i += 1;
            }
        }
    }
    return path0;
}

#[no_mangle]
pub unsafe extern "C" fn cad_length(o: *mut Json) -> f64 {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let mut center: V = zeroed::<V>();
    let mut sweep: f64 = 0.0;
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        return 2.0f64 * 3.141592653589793f64 * num(o, c"r".as_ptr().cast_mut());
    }
    if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
        && count(pts) == 3
        && (arc_geometry(
            xy(at(pts, 0)),
            xy(at(pts, 1)),
            xy(at(pts, 2)),
            &raw mut center,
            &raw mut sweep,
        ) as i32)
            != 0
    {
        return fabs(sweep) * dist(xy(at(pts, 0)), center);
    }
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (flag(o, c"oval".as_ptr().cast_mut()) as i32) != 0
    {
        return 2.0f64
            * 3.141592653589793f64
            * fmin(
                num(o, c"rx".as_ptr().cast_mut()),
                num(o, c"ry".as_ptr().cast_mut()),
            )
            + 4.0f64 * fabs(num(o, c"rx".as_ptr().cast_mut()) - num(o, c"ry".as_ptr().cast_mut()));
    }
    let path0: CadPath = cad_path(o, 256);
    let mut len: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while i < path0.n {
            len += dist(
                *path0.p.offset((i - 1) as isize),
                *path0.p.offset(i as isize),
            );
            i += 1;
        }
    }
    if (path0.closed as i32) != 0 && path0.n > 1 {
        len += dist(
            *path0.p.offset(0isize),
            *path0.p.offset((path0.n - 1) as isize),
        );
    }
    free(path0.p as *mut c_void);
    return len;
}

#[no_mangle]
pub unsafe extern "C" fn cad_area(o: *mut Json) -> f64 {
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) {
        return 3.141592653589793f64
            * num(o, c"r".as_ptr().cast_mut())
            * num(o, c"r".as_ptr().cast_mut());
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) {
        let x: f64 = num(o, c"rx".as_ptr().cast_mut());
        let y: f64 = num(o, c"ry".as_ptr().cast_mut());
        let r: f64 = fmin(x, y);
        return if (flag(o, c"oval".as_ptr().cast_mut()) as i32) != 0 {
            (3.141592653589793f64 * r * r + 4.0f64 * r * fabs(x - y))
        } else {
            (3.141592653589793f64 * x * y)
        };
    }
    if !flag(o, c"closed".as_ptr().cast_mut()) {
        return 0.0f64;
    }
    let path0: CadPath = cad_path(o, 128);
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < path0.n {
            area += cross(
                *path0.p.offset(i as isize),
                *path0.p.offset(((i + 1) % path0.n) as isize),
            );
            i += 1;
        }
    }
    free(path0.p as *mut c_void);
    return fabs(area) * 0.5f64;
}

#[no_mangle]
pub unsafe extern "C" fn normalize_cad(p: *mut Json) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let defs: *mut Json = get(p, c"cadBlockDefs".as_ptr().cast_mut());
    let blocks: *mut Json = get(p, c"cadBlocks".as_ptr().cast_mut());
    let shapes: *mut Json = get(p, c"cadShapes".as_ptr().cast_mut());
    {
        let mut i: i32 = count(blocks) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(blocks, i);
                if find_id(defs, text(o, c"def".as_ptr().cast_mut())).is_null()
                    || find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                {
                    remove_at(blocks, i);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(defs) - 1;
        while i >= 0 {
            {
                let def: *mut Json = at(defs, i);
                let mut used: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(blocks) {
                        if is(at(blocks, j), c"def".as_ptr().cast_mut(), id(def)) {
                            used = true;
                            break 'cycle3;
                        }
                        j += 1;
                    }
                }
                if !used {
                    remove_at(defs, i);
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(shapes) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(shapes, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if (*text(o, c"levelId".as_ptr().cast_mut())) == 0 && count(levels) != 0 {
                    setstr(o, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                }
                let mut valid: bool = (count(pts) >= 1
                    && find_id(levels, text(o, c"levelId".as_ptr().cast_mut()))
                        != (null_mut::<c_void>() as *mut Json));
                if is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"circle".as_ptr().cast_mut(),
                ) {
                    valid = (valid as i32) != 0 && num(o, c"r".as_ptr().cast_mut()) > 0.05f64;
                } else if is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"ellipse".as_ptr().cast_mut(),
                ) {
                    valid = (valid as i32) != 0
                        && num(o, c"rx".as_ptr().cast_mut()) > 0.05f64
                        && num(o, c"ry".as_ptr().cast_mut()) > 0.05f64;
                } else if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
                    valid = (valid as i32) != 0 && count(pts) == 3;
                } else if (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32)
                    != 0
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"polyline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"spline".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    let mut length0: bool = false;
                    {
                        let mut j: i32 = 1;
                        while j < count(pts) && !length0 {
                            length0 = dist(xy(at(pts, j)), xy(at(pts, 0))) > 0.05f64;
                            j += 1;
                        }
                    }
                    valid = (valid as i32) != 0 && (length0 as i32) != 0;
                }
                if !valid {
                    remove_at(shapes, i);
                }
            }
            i -= 1;
        }
    }
}

static mut arc_mode: [*mut i8; 5] = unsafe {
    [
        c"free".as_ptr().cast_mut(),
        c"center".as_ptr().cast_mut(),
        c"startEndOn".as_ptr().cast_mut(),
        c"tangent".as_ptr().cast_mut(),
        c"about".as_ptr().cast_mut(),
    ]
};
#[no_mangle]
pub unsafe extern "C" fn cad_arc_mode() -> i32 {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            if is(
                app.prefs,
                c"arcCreationMode".as_ptr().cast_mut(),
                *(&raw mut arc_mode as *mut *mut i8).offset(i as isize),
            ) {
                return CAD_ARC_FREE + i;
            }
            i += 1;
        }
    }
    return CAD_ARC_FREE;
}

unsafe fn triplet(a: V, mid: V, b: V) -> *mut Json {
    let pts: *mut Json = node(ARRAY);
    push(pts, point(a));
    push(pts, point(mid));
    push(pts, point(b));
    return pts;
}

#[no_mangle]
pub unsafe extern "C" fn cad_arc_points(mode: i32, a: V, b: V, c: V, mut sweep: f64) -> *mut Json {
    let mut center: V = zeroed::<V>();
    let mut delta: f64 = 0.0;
    if mode == CAD_ARC_FREE || mode == CAD_ARC_THIRD {
        if dist(a, b) < 0.05f64 || !arc_geometry(a, c, b, &raw mut center, &raw mut delta) {
            return null_mut::<Json>();
        }
        return triplet(a, c, b);
    }
    if mode == CAD_ARC_TANGENT {
        let t: V = sub(b, a);
        if length(t) < 1e-06f64 {
            return null_mut::<Json>();
        }
        let n: V = perp(unit(t));
        let d: V = sub(c, a);
        let den: f64 = 2.0f64 * dot(d, n);
        if fabs(den) < 1e-06f64 || length(d) < 0.25f64 {
            return null_mut::<Json>();
        }
        let k: f64 = dot(d, d) / den;
        center = add(a, mul(n, k));
        let u: V = sub(a, center);
        let w: V = sub(c, center);
        delta = atan2(cross(u, w), dot(u, w));
        if k * delta < 0.0f64 {
            delta += if k > 0.0f64 {
                (2.0f64 * 3.141592653589793f64)
            } else {
                ((-2i32 as f64) * 3.141592653589793f64)
            };
        }
        return triplet(a, add(center, rotate(u, delta * 0.5f64)), c);
    }
    let radial: V = sub(b, a);
    if length(radial) < 0.25f64 || fabs(sweep) < 1e-06f64 {
        return null_mut::<Json>();
    }
    sweep = clamp(
        sweep,
        0.002f64 - 2.0f64 * 3.141592653589793f64,
        2.0f64 * 3.141592653589793f64 - 0.002f64,
    );
    return triplet(
        b,
        add(a, rotate(radial, sweep * 0.5f64)),
        add(a, rotate(radial, sweep)),
    );
}

unsafe fn cad_round(p: V) -> V {
    return v(
        floor(p.x * 1000.0f64 + 0.5f64) * 0.001f64,
        floor(p.y * 1000.0f64 + 0.5f64) * 0.001f64,
    );
}

/* Drag the real outline in previews and on release. A box retains its local axes. */

#[no_mangle]
pub unsafe extern "C" fn cad_drag_shape(o: *mut Json, handle: i32, start: V, end: V) -> bool {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let n: i32 = count(pts);
    if (n == 0 || !(fpclassify(2, 1, -1i32, -2i32, 0, (end.x + end.y) as f64) <= 0)) {
        return false;
    }
    let a: V = xy(at(pts, 0));
    if handle == 0 || handle == GRIP_MOVE {
        translate_body(o, sub(end, start));
        return true;
    }
    if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && handle == GRIP_EDGE
    {
        setnum(
            o,
            c"r".as_ptr().cast_mut(),
            clamp(
                round(1000.0f64 * dist(a, end)) * 0.001f64,
                0.5f64,
                1000000.0f64,
            ),
        );
        return true;
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    ) {
        if handle == GRIP_ROTATE {
            let delta: f64 = grip_angle(a, start, end, app.drag_ctrl, app.drag_shift);
            setnum(
                o,
                c"rot".as_ptr().cast_mut(),
                remainder(
                    num(o, c"rot".as_ptr().cast_mut()) + delta,
                    2.0f64 * 3.141592653589793f64,
                ),
            );
            return true;
        }
        if handle != GRIP_EDGE && handle != GRIP_EDGE + 1 {
            return false;
        }
        let vertical: bool = handle == GRIP_EDGE + 1;
        let u: V = rotate(
            v(1.0f64, 0.0f64),
            num(o, c"rot".as_ptr().cast_mut())
                + (if (vertical as i32) != 0 {
                    (3.141592653589793f64 * 0.5f64)
                } else {
                    0.0f64
                }),
        );
        let size: f64 = round(fabs(dot(u, sub(end, a))) * 1000.0f64) * 0.001f64;
        setnum(
            o,
            if (vertical as i32) != 0 {
                c"ry".as_ptr().cast_mut()
            } else {
                c"rx".as_ptr().cast_mut()
            },
            clamp(size, 0.5f64, 1000000.0f64),
        );
        return true;
    }
    if handle < 100 {
        return false;
    }
    let index: i32 = (handle - 100) / 2;
    if index >= n {
        return false;
    }
    let dest: V = cad_round(end);
    let p: V = xy(at(pts, index));
    let next: i32 = (index + 1) % n;
    let prev: i32 = ((index + n) - 1) % n;
    if (handle % 2) != 0 {
        if !is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"polyline".as_ptr().cast_mut(),
        ) || (next == 0 && !flag(o, c"closed".as_ptr().cast_mut()))
        {
            return false;
        }
        let b: V = xy(at(pts, next));
        if dist(p, b) < 1e-07f64 {
            return false;
        }
        let normal: V = perp(unit(sub(b, p)));
        let mut move_: f64 = dot(sub(end, start), normal);
        if !app.drag_ctrl && (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0
        {
            let grid: f64 = clamp(
                number(
                    app.prefs,
                    c"grid".as_ptr().cast_mut(),
                    if units(plan()) >= MM {
                        (10.0f64 / 25.4f64)
                    } else {
                        1.0f64
                    },
                ),
                0.001f64,
                12000.0f64,
            );
            move_ = round(move_ / grid) * grid;
        }
        let delta: V = mul(normal, move_);
        let q: V = cad_round(add(p, delta));
        let r: V = cad_round(add(b, delta));
        if (n > 2
            && (((index != 0 || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0)
                && dist(q, xy(at(pts, prev))) < 0.05f64)
                || ((next + 1 < n || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0)
                    && dist(r, xy(at(pts, (next + 1) % n))) < 0.05f64)))
        {
            return false;
        }
        setxy(at(pts, index), q);
        setxy(at(pts, next), r);
    } else if n == 4
        && (flag(o, c"box".as_ptr().cast_mut()) as i32) != 0
        && (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
    {
        let opposite: V = xy(at(pts, (index + 2) % 4));
        let d: V = sub(dest, opposite);
        let ux: V = unit(sub(xy(at(pts, next)), opposite));
        let uy: V = perp(ux);
        if fabs(dot(d, ux)) < 0.05f64 || fabs(dot(d, uy)) < 0.05f64 {
            return false;
        }
        setxy(at(pts, index), dest);
        setxy(at(pts, next), cad_round(add(opposite, mul(ux, dot(ux, d)))));
        setxy(at(pts, prev), cad_round(add(opposite, mul(uy, dot(uy, d)))));
    } else {
        if (n > 1
            && (((index != 0 || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0)
                && dist(dest, xy(at(pts, prev))) < 0.05f64)
                || ((next != 0 || (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0)
                    && dist(dest, xy(at(pts, next))) < 0.05f64)))
        {
            return false;
        }
        if is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) {
            let mut center: V = zeroed::<V>();
            let mut sweep: f64 = 0.0;
            if n != 3
                || !arc_geometry(
                    if index == 0 { dest } else { a },
                    if index == 1 { dest } else { xy(at(pts, 1)) },
                    if index == 2 { dest } else { xy(at(pts, 2)) },
                    &raw mut center,
                    &raw mut sweep,
                )
            {
                return false;
            }
        }
        setxy(at(pts, index), dest);
        unset(o, c"rect".as_ptr().cast_mut());
    }
    return true;
}

unsafe fn use_defaults(p: *mut Json, o: *mut Json) {
    let cfg: *mut Json = get(settings(p), c"cadDefaults".as_ptr().cast_mut());
    let closed: bool = (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"ellipse".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"circle".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let mut keys: [*mut i8; 7] = [
        c"color".as_ptr().cast_mut(),
        c"weight".as_ptr().cast_mut(),
        c"layer".as_ptr().cast_mut(),
        c"dash".as_ptr().cast_mut(),
        c"fill".as_ptr().cast_mut(),
        c"arrowStart".as_ptr().cast_mut(),
        c"arrowEnd".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            {
                let val: *mut Json = get(cfg, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                if val.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if i == 4 && (!closed || (*str(val)) == 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if i >= 5
                    && ((closed as i32) != 0
                        || (is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut())
                            as i32)
                            != 0
                        || strcmp(str(val), c"none".as_ptr().cast_mut()) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                put(
                    o,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    copy(val),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_create(
    p: *mut Json,
    level: *mut i8,
    kind: *mut i8,
    pts: *mut Json,
    closed: bool,
) -> *mut Json {
    if p.is_null() || level.is_null() || count(pts) == 0 {
        return null_mut::<Json>();
    }
    let o: *mut Json = create(p, c"cadShapes".as_ptr().cast_mut(), level);
    setstr(o, c"kind".as_ptr().cast_mut(), kind);
    put(o, c"pts".as_ptr().cast_mut(), copy(pts));
    if closed {
        setbool(o, c"closed".as_ptr().cast_mut(), true);
    }
    use_defaults(p, o);
    return o;
}

unsafe fn add_draft(shape: *mut Json) -> *mut Json {
    if shape.is_null() {
        return null_mut::<Json>();
    }
    let o: *mut Json = create(plan(), c"cadShapes".as_ptr().cast_mut(), level_id());
    merge_fields(o, shape);
    drop(shape);
    return o;
}

unsafe fn box_shape(cmd: i32, a: V, b: V) -> *mut Json {
    let x: f64 = fabs(a.x - b.x);
    let y: f64 = fabs(a.y - b.y);
    let circle: bool = cmd == CIRCLE_TOOL || cmd == CAD_CIRCLE_RAD;
    let ellipse: bool = cmd == CAD_ELLIPSE || cmd == CAD_OVAL;
    let radius: f64 = dist(a, b)
        * (if cmd == CAD_CIRCLE_RAD {
            1.0f64
        } else {
            0.5f64
        });
    if ((if (circle as i32) != 0 {
        ((radius < 0.25f64) as i32)
    } else {
        ((x < 1.0f64 || y < 1.0f64) as i32)
    }) != 0)
    {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    let pts: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if (circle as i32) != 0 {
            c"circle".as_ptr().cast_mut()
        } else {
            (if (ellipse as i32) != 0 {
                c"ellipse".as_ptr().cast_mut()
            } else {
                c"polyline".as_ptr().cast_mut()
            })
        },
    );
    if (circle as i32) != 0 || (ellipse as i32) != 0 {
        push(
            pts,
            point(cad_round(if cmd == CAD_CIRCLE_RAD {
                a
            } else {
                mul(add(a, b), 0.5f64)
            })),
        );
    } else {
        let x0: f64 = fmin(a.x, b.x);
        let x1: f64 = fmax(a.x, b.x);
        let y0: f64 = fmin(a.y, b.y);
        let y1: f64 = fmax(a.y, b.y);
        push(pts, point(cad_round(v(x0, y0))));
        push(pts, point(cad_round(v(x1, y0))));
        push(pts, point(cad_round(v(x1, y1))));
        push(pts, point(cad_round(v(x0, y1))));
        setbool(o, c"closed".as_ptr().cast_mut(), true);
        setbool(
            o,
            if cmd == CAD_BOX {
                c"box".as_ptr().cast_mut()
            } else {
                c"rect".as_ptr().cast_mut()
            },
            true,
        );
    }
    if circle {
        setnum(
            o,
            c"r".as_ptr().cast_mut(),
            round(radius * 1000.0f64) * 0.001f64,
        );
    }
    if ellipse {
        setnum(o, c"rx".as_ptr().cast_mut(), x * 0.5f64);
        setnum(o, c"ry".as_ptr().cast_mut(), y * 0.5f64);
        if cmd == CAD_OVAL {
            setbool(o, c"oval".as_ptr().cast_mut(), true);
        }
    }
    use_defaults(plan(), o);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn cad_box(cmd: i32, a: V, b: V) -> *mut Json {
    return add_draft(box_shape(cmd, a, b));
}

unsafe fn line_shape(mut a: V, mut b: V, cmd: i32) -> *mut Json {
    a = cad_round(a);
    b = cad_round(b);
    if dist(a, b) <= 0.05f64 {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    let pts: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    setstr(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut());
    push(pts, point(a));
    push(pts, point(b));
    if cmd == CAD_GUIDE {
        setstr(
            o,
            c"layer".as_ptr().cast_mut(),
            c"cad-construction".as_ptr().cast_mut(),
        );
        setbool(o, c"construction".as_ptr().cast_mut(), true);
        if flag(
            get(settings(plan()), c"cadDefaults".as_ptr().cast_mut()),
            c"constructionInfinite".as_ptr().cast_mut(),
        ) {
            setbool(o, c"infinite".as_ptr().cast_mut(), true);
        }
        setstr(
            o,
            c"dash".as_ptr().cast_mut(),
            c"dashed".as_ptr().cast_mut(),
        );
    } else {
        use_defaults(plan(), o);
        if cmd == CAD_ARROW {
            setstr(
                o,
                c"arrowEnd".as_ptr().cast_mut(),
                c"arrow".as_ptr().cast_mut(),
            );
        }
    }
    return o;
}

unsafe fn cad_line(a: V, b: V, cmd: i32) -> *mut Json {
    return add_draft(line_shape(a, b, cmd));
}

unsafe fn chain_shape(pts: *mut Json, mut closed: bool) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    let clean: *mut Json = put(o, c"pts".as_ptr().cast_mut(), node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < count(pts) {
            {
                let q: V = cad_round(xy(at(pts, i)));
                if count(clean) == 0 || dist(q, xy(at(clean, count(clean) - 1))) > 0.05f64 {
                    push(clean, point(q));
                }
            }
            i += 1;
        }
    }
    if count(clean) > 3 && dist(xy(at(clean, 0)), xy(at(clean, count(clean) - 1))) < 0.5f64 {
        remove_at(clean, count(clean) - 1);
        closed = true;
    }
    if count(clean) < 2 {
        drop(o);
        return null_mut::<Json>();
    }
    if (closed as i32) != 0 && count(clean) >= 3 {
        setbool(o, c"closed".as_ptr().cast_mut(), true);
    }
    setstr(
        o,
        c"kind".as_ptr().cast_mut(),
        if app.variant == CAD_SPLINE {
            (if count(clean) < 3 {
                c"line".as_ptr().cast_mut()
            } else {
                c"spline".as_ptr().cast_mut()
            })
        } else {
            c"polyline".as_ptr().cast_mut()
        },
    );
    use_defaults(plan(), o);
    return o;
}

unsafe extern "C" fn finish_poly(pts: *mut Json) {
    if !add_draft(chain_shape(pts, false)).is_null() {
        changed(true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_add_point(q: V) {
    if app.cad_points.is_null() {
        app.cad_points = node(ARRAY);
    }
    if count(app.cad_points) >= 4096 {
        remove_at(app.cad_points, 0);
    }
    let item: *mut Json = push(app.cad_points, point(cad_round(q)));
    setstr(item, c"levelId".as_ptr().cast_mut(), level_id());
    update_ui();
    redraw();
}

unsafe fn current_point() -> V {
    {
        let mut i: i32 = count(app.cad_points) - 1;
        while i >= 0 {
            if here(at(app.cad_points, i)) {
                return xy(at(app.cad_points, i));
            }
            i -= 1;
        }
    }
    return v(0.0f64, 0.0f64);
}

unsafe fn typed_arc(values: *mut Json) -> *mut Json {
    let c: V = v(
        num(values, c"cx".as_ptr().cast_mut()),
        num(values, c"cy".as_ptr().cast_mut()),
    );
    let r: f64 = num(values, c"r".as_ptr().cast_mut());
    let from: f64 = num(values, c"from".as_ptr().cast_mut());
    let mut delta: f64 = fmod(
        num(values, c"to".as_ptr().cast_mut()) - from,
        2.0f64 * 3.141592653589793f64,
    );
    if delta < 0.0f64 {
        delta += 2.0f64 * 3.141592653589793f64;
    }
    if delta < (1e-06f64 * 3.141592653589793f64) / 180.0f64 || r < 0.1f64 {
        return null_mut::<Json>();
    }
    delta = fmin(delta, (359.9f64 * 3.141592653589793f64) / 180.0f64);
    let mut a: [V; 3] = [zeroed::<V>(); 3];
    {
        let mut i: i32 = 0;
        while i < 3 {
            (*(&raw mut a as *mut V).offset(i as isize)) = cad_round(add(
                c,
                rotate(v(r, 0.0f64), (-from) - (i as f64) * delta * 0.5f64),
            ));
            i += 1;
        }
    }
    let mut actual: f64 = 0.0;
    let mut center: V = zeroed::<V>();
    if !arc_geometry(
        *(&raw mut a as *mut V).offset(0isize),
        *(&raw mut a as *mut V).offset(1isize),
        *(&raw mut a as *mut V).offset(2isize),
        &raw mut center,
        &raw mut actual,
    ) {
        return null_mut::<Json>();
    }
    return triplet(
        *(&raw mut a as *mut V).offset(0isize),
        *(&raw mut a as *mut V).offset(1isize),
        *(&raw mut a as *mut V).offset(2isize),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct ArcInput {
    pub ui: *mut Inspector,
    pub points: *mut Json,
    pub arc: [i8; 80],
}
unsafe extern "C" fn typed_arc_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let dialog: *mut ArcInput = context as *mut ArcInput;
    let draft: *mut Json = copy((*(*dialog).ui).target);
    merge_fields(draft, edits);
    drop((*dialog).points);
    (*dialog).points = typed_arc(draft);
    (*(*dialog).ui).validation_error = if !(*dialog).points.is_null() {
        null_mut::<u16>()
    } else {
        wide_ptr!("Enter a positive radius and different start and end angles.")
    };
    if !(*dialog).points.is_null() {
        let mut sweep: f64 = fmod(
            num(draft, c"to".as_ptr().cast_mut()) - num(draft, c"from".as_ptr().cast_mut()),
            2.0f64 * 3.141592653589793f64,
        );
        if sweep < 0.0f64 {
            sweep += 2.0f64 * 3.141592653589793f64;
        }
        snprintf(
            &raw mut (*dialog).arc as *mut i8,
            size_of::<[i8; 80]>(),
            c"%.6g degrees".as_ptr().cast_mut(),
            fmin(359.9f64, (sweep * 180.0f64) / 3.141592653589793f64),
        );
    } else {
        strcpy(
            &raw mut (*dialog).arc as *mut i8,
            c"No arc".as_ptr().cast_mut(),
        );
    }
    refresh_inspector_field(h, c"_sweep".as_ptr().cast_mut());
    drop(draft);
}

unsafe fn typed_cad(cmd: i32) {
    let mut base: V = current_point();
    if cmd == CAD_INPUT_POINT || cmd == CAD_INPUT_LINE {
        let mut q: V = if cmd == CAD_INPUT_POINT {
            base
        } else {
            add(base, v(120.0f64, 0.0f64))
        };
        if enter_location(cmd, &raw mut base, &raw mut q) {
            if cmd == CAD_INPUT_POINT {
                cad_add_point(q);
            } else if !cad_line(base, q, LINE_TOOL).is_null() {
                cad_add_point(q);
                changed(true);
            } else {
                notice(wide_ptr!("Enter a line with distinct endpoints."));
            }
        }
        return;
    }
    let draft: *mut Json = node(OBJECT);
    setnum(draft, c"cx".as_ptr().cast_mut(), base.x);
    setnum(draft, c"cy".as_ptr().cast_mut(), base.y);
    setnum(draft, c"r".as_ptr().cast_mut(), 36.0f64);
    setnum(
        draft,
        c"to".as_ptr().cast_mut(),
        3.141592653589793f64 / 2.0f64,
    );
    let mut arc: ArcInput = zeroed::<ArcInput>();
    let mut f: [Setting; 6] = [
        Setting {
            page: wide_ptr!("Arc"),
            path: c"cx".as_ptr().cast_mut(),
            label: wide_ptr!("Center X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Arc"),
            path: c"cy".as_ptr().cast_mut(),
            label: wide_ptr!("Center Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Arc"),
            path: c"r".as_ptr().cast_mut(),
            label: wide_ptr!("Radius"),
            type_: POSITIVE,
            initial: 36.0f64,
            min: 0.1f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Arc"),
            path: c"from".as_ptr().cast_mut(),
            label: wide_ptr!("Start angle (degrees)"),
            type_: DEGREES,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Arc"),
            path: c"to".as_ptr().cast_mut(),
            label: wide_ptr!("End angle (degrees)"),
            type_: DEGREES,
            initial: 3.141592653589793f64 / 2.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Arc"),
            path: c"_sweep".as_ptr().cast_mut(),
            label: wide_ptr!("Counterclockwise sweep"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut arc.arc as *mut i8,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("New CAD Arc"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32),
        context: &raw mut arc as *mut c_void,
        on_edit: typed_arc_changed as *mut c_void,
        ..zeroed()
    };
    arc.ui = &raw mut ui;
    if (inspect_settings(&raw mut ui) as i32) != 0
        && !arc.points.is_null()
        && !cad_create(
            plan(),
            level_id(),
            c"arc".as_ptr().cast_mut(),
            arc.points,
            false,
        )
        .is_null()
    {
        cad_add_point(xy(at(arc.points, 2)));
        changed(true);
    }
    drop(arc.points);
    drop(draft);
}

static mut stroke_styles: [i8; 72] = unsafe {
    [
        115i8, 111, 108, 105, 100, 61, 83, 111, 108, 105, 100, 124, 100, 97, 115, 104, 101, 100,
        61, 68, 97, 115, 104, 101, 100, 124, 100, 111, 116, 116, 101, 100, 61, 68, 111, 116, 116,
        101, 100, 124, 99, 101, 110, 116, 101, 114, 61, 67, 101, 110, 116, 101, 114, 108, 105, 110,
        101, 124, 104, 105, 100, 100, 101, 110, 61, 72, 105, 100, 100, 101, 110, 0,
    ]
};
static mut arrow_styles: [i8; 63] = unsafe {
    [
        110i8, 111, 110, 101, 61, 78, 111, 110, 101, 124, 97, 114, 114, 111, 119, 61, 70, 105, 108,
        108, 101, 100, 32, 97, 114, 114, 111, 119, 124, 111, 112, 101, 110, 61, 79, 112, 101, 110,
        32, 97, 114, 114, 111, 119, 124, 100, 111, 116, 61, 68, 111, 116, 124, 116, 105, 99, 107,
        61, 84, 105, 99, 107, 0,
    ]
};
#[no_mangle]
pub unsafe extern "C" fn cad_layer_choices(current: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let built: *mut Json = get(app.lib.data, c"layers".as_ptr().cast_mut());
    let custom: *mut Json = get(plan(), c"userLayers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(built) {
            {
                let entry: *mut Json = at(built, i);
                if (is(
                    entry,
                    c"group".as_ptr().cast_mut(),
                    c"Annotation".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || strncmp(id(entry), c"cad".as_ptr().cast_mut(), 3usize) == 0
                    || strcmp(id(entry), current) == 0
                {
                    setstr(
                        list_row(
                            rows,
                            text(entry, c"name".as_ptr().cast_mut()),
                            null_mut::<i8>(),
                        ),
                        c"id".as_ptr().cast_mut(),
                        id(entry),
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(custom) {
            {
                let entry: *mut Json = at(custom, i);
                let mut key: [i8; 512] = [0; 512];
                snprintf(
                    &raw mut key as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"user:%s".as_ptr().cast_mut(),
                    id(entry),
                );
                setstr(
                    list_row(
                        rows,
                        text(entry, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    &raw mut key as *mut i8,
                );
            }
            i += 1;
        }
    }
    if (*current as i32) != 0 && find_id(rows, current).is_null() {
        setstr(
            list_row(rows, current, null_mut::<i8>()),
            c"id".as_ptr().cast_mut(),
            current,
        );
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn cad_default_fields(out: *mut Setting, layers: *mut Json) -> i32 {
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("CAD"),
            path: c"cadDefaults.layer".as_ptr().cast_mut(),
            label: wide_ptr!("Layer"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"cad".as_ptr().cast_mut(),
            items: layers,
        },
        Setting {
            page: wide_ptr!("CAD"),
            path: c"cadDefaults.color".as_ptr().cast_mut(),
            label: wide_ptr!("Line color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#2b2a26".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD"),
            path: c"cadDefaults.weight".as_ptr().cast_mut(),
            label: wide_ptr!("Line weight"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.25f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD"),
            path: c"cadDefaults.dash".as_ptr().cast_mut(),
            label: wide_ptr!("Line style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut stroke_styles as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD"),
            path: c"cadDefaults.fill".as_ptr().cast_mut(),
            label: wide_ptr!("Fill color (blank for none)"),
            type_: HEX_COLOR,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD"),
            path: c"cadDefaults.constructionInfinite".as_ptr().cast_mut(),
            label: wide_ptr!("Infinite construction lines"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD arrows"),
            path: c"cadDefaults.arrowStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut arrow_styles as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD arrows"),
            path: c"cadDefaults.arrowEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut arrow_styles as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD arrows"),
            path: c"cadDefaults.arrowSize".as_ptr().cast_mut(),
            label: wide_ptr!("Arrow size"),
            type_: POSITIVE,
            initial: 9.0f64,
            min: 1.0f64,
            max: 96.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD editing"),
            path: c"cadDefaults.filletRadius".as_ptr().cast_mut(),
            label: wide_ptr!("Fillet radius"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD editing"),
            path: c"cadDefaults.chamfer".as_ptr().cast_mut(),
            label: wide_ptr!("Chamfer distance"),
            type_: DISTANCE,
            initial: 6.0f64,
            min: 0.0f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("CAD editing"),
            path: c"cadDefaults.offset".as_ptr().cast_mut(),
            label: wide_ptr!("Offset distance"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 0.1f64,
            max: 12000.0f64,
            ..zeroed()
        },
    ];
    memcpy(
        out as *mut c_void,
        (&raw mut f as *mut Setting) as *mut c_void,
        size_of::<[Setting; 12]>(),
    );
    return ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32);
}

unsafe fn cad_heading(d: V) -> f64 {
    let a: f64 = atan2(-d.y, d.x);
    return if a < 0.0f64 {
        (a + 2.0f64 * 3.141592653589793f64)
    } else {
        a
    };
}

unsafe fn cad_dialog(o: *mut Json) {
    let draft: *mut Json = copy(o);
    let pts: *mut Json = get(draft, c"pts".as_ptr().cast_mut());
    let count0: i32 = count(pts);
    let mut n: i32 = 0;
    let line: bool = (is(o, c"kind".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
        && count0 == 2;
    let circle: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"circle".as_ptr().cast_mut(),
    );
    let ellipse: bool = is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"ellipse".as_ptr().cast_mut(),
    );
    let arc: bool = is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
    let poly: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"polyline".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"spline".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let box_: bool = (poly as i32) != 0
        && count0 == 4
        && (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0
        && ((flag(o, c"box".as_ptr().cast_mut()) as i32) != 0
            || (flag(o, c"rect".as_ptr().cast_mut()) as i32) != 0);
    let guide: bool = flag(o, c"construction".as_ptr().cast_mut());
    let current: *mut i8 = object_layer(plan(), o, default_layer(o));
    let layers: *mut Json = cad_layer_choices(current);
    let a: V = xy(at(pts, 0));
    let mut b: V = xy(at(pts, 1));
    let ab: V = sub(b, a);
    let ad: V = sub(xy(at(pts, 3)), a);
    let center: V = if (box_ as i32) != 0 {
        mul(add(a, xy(at(pts, 2))), 0.5f64)
    } else {
        a
    };
    let len: f64 = cad_length(o);
    let area: f64 = cad_area(o);
    let heading: f64 = cad_heading(ab);
    let h: f64 = length(ad);
    let w: f64 = length(ab);
    let mut size: [i8; 64] = [0; 64];
    let mut surface: [i8; 96] = [0; 96];
    let mut radius: [i8; 64] = [0; 64];
    let mut angle: [i8; 64] = [0; 64];
    let mut vertices: [i8; 32] = [0; 32];
    let mut f: [Setting; 30] = [zeroed::<Setting>(); 30];
    if line {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: len,
            min: 0.1f64,
            max: 2000000.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_angle".as_ptr().cast_mut(),
            label: wide_ptr!("Angle (degrees)"),
            type_: DEGREES,
            initial: heading,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.x".as_ptr().cast_mut(),
            label: wide_ptr!("Start X"),
            type_: DISTANCE,
            initial: a.x,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.y".as_ptr().cast_mut(),
            label: wide_ptr!("Start Y"),
            type_: DISTANCE,
            initial: a.y,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"last.x".as_ptr().cast_mut(),
            label: wide_ptr!("End X"),
            type_: DISTANCE,
            initial: b.x,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"last.y".as_ptr().cast_mut(),
            label: wide_ptr!("End Y"),
            type_: DISTANCE,
            initial: b.y,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"construction".as_ptr().cast_mut(),
            label: wide_ptr!("Construction line"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"infinite".as_ptr().cast_mut(),
            label: wide_ptr!("Infinite length"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    } else if (circle as i32) != 0 || (ellipse as i32) != 0 || (box_ as i32) != 0 || count0 == 1 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.x".as_ptr().cast_mut(),
            label: if (circle as i32) != 0 || (ellipse as i32) != 0 || (box_ as i32) != 0 {
                wide_ptr!("Center X")
            } else {
                wide_ptr!("X")
            },
            type_: DISTANCE,
            initial: center.x,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"first.y".as_ptr().cast_mut(),
            label: if (circle as i32) != 0 || (ellipse as i32) != 0 || (box_ as i32) != 0 {
                wide_ptr!("Center Y")
            } else {
                wide_ptr!("Y")
            },
            type_: DISTANCE,
            initial: center.y,
            ..zeroed()
        };
        if circle {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"r".as_ptr().cast_mut(),
                label: wide_ptr!("Radius"),
                type_: POSITIVE,
                initial: 12.0f64,
                min: 0.1f64,
                max: 1000000.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_diameter".as_ptr().cast_mut(),
                label: wide_ptr!("Diameter"),
                type_: POSITIVE,
                initial: 2.0f64 * num(o, c"r".as_ptr().cast_mut()),
                min: 0.2f64,
                max: 2000000.0f64,
                ..zeroed()
            };
        }
        if (ellipse as i32) != 0 || (box_ as i32) != 0 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_width".as_ptr().cast_mut(),
                label: wide_ptr!("Width"),
                type_: POSITIVE,
                initial: if (ellipse as i32) != 0 {
                    (2.0f64 * num(o, c"rx".as_ptr().cast_mut()))
                } else {
                    w
                },
                min: 0.2f64,
                max: 2000000.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_height".as_ptr().cast_mut(),
                label: wide_ptr!("Height"),
                type_: POSITIVE,
                initial: if (ellipse as i32) != 0 {
                    (2.0f64 * num(o, c"ry".as_ptr().cast_mut()))
                } else {
                    h
                },
                min: 0.2f64,
                max: 2000000.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_angle".as_ptr().cast_mut(),
                label: wide_ptr!("Angle (degrees)"),
                type_: DEGREES,
                initial: if (ellipse as i32) != 0 {
                    (-num(o, c"rot".as_ptr().cast_mut()))
                } else {
                    heading
                },
                ..zeroed()
            };
            if ellipse {
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Geometry"),
                    path: c"oval".as_ptr().cast_mut(),
                    label: wide_ptr!("Straight sides and round ends"),
                    type_: CHECK_BOX,
                    ..zeroed()
                };
            }
        }
    } else if (arc as i32) != 0 && count0 == 3 {
        let mut c: V = zeroed::<V>();
        let mut sweep: f64 = 0.0;
        if arc_geometry(a, b, xy(at(pts, 2)), &raw mut c, &raw mut sweep) {
            plan_length(&raw mut radius as *mut i8, dist(c, a), plan());
            snprintf(
                &raw mut angle as *mut i8,
                size_of::<[i8; 64]>(),
                c"%.2f degrees".as_ptr().cast_mut(),
                (fabs(sweep) * 180.0f64) / 3.141592653589793f64,
            );
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_radius".as_ptr().cast_mut(),
                label: wide_ptr!("Radius"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut radius as *mut i8,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"_sweep".as_ptr().cast_mut(),
                label: wide_ptr!("Sweep"),
                type_: READ_FIELD,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: &raw mut angle as *mut i8,
                ..zeroed()
            };
        }
    }
    if poly {
        snprintf(
            &raw mut vertices as *mut i8,
            size_of::<[i8; 32]>(),
            c"%d".as_ptr().cast_mut(),
            count0,
        );
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_count".as_ptr().cast_mut(),
            label: wide_ptr!("Vertices"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut vertices as *mut i8,
            ..zeroed()
        };
        if count0 >= 3 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Geometry"),
                path: c"closed".as_ptr().cast_mut(),
                label: wide_ptr!("Closed shape"),
                type_: CHECK_BOX,
                ..zeroed()
            };
        }
    }
    if !line && len > 0.05f64 {
        plan_length(&raw mut size as *mut i8, len, plan());
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_len".as_ptr().cast_mut(),
            label: if (circle as i32) != 0 {
                wide_ptr!("Circumference")
            } else {
                (if (arc as i32) != 0 {
                    wide_ptr!("Arc length")
                } else {
                    (if area > 0.0f64 {
                        wide_ptr!("Perimeter")
                    } else {
                        wide_ptr!("Length")
                    })
                })
            },
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut size as *mut i8,
            ..zeroed()
        };
    }
    if area > 0.0f64 {
        snprintf(
            &raw mut surface as *mut i8,
            size_of::<[i8; 96]>(),
            c"%.3f sq ft (%.3f sq m)".as_ptr().cast_mut(),
            area / 144.0f64,
            area * 0.0254f64 * 0.0254f64,
        );
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Geometry"),
            path: c"_area".as_ptr().cast_mut(),
            label: wide_ptr!("Area"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut surface as *mut i8,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"color".as_ptr().cast_mut(),
        label: wide_ptr!("Line color"),
        type_: HEX_COLOR,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: if (guide as i32) != 0 {
            c"#6f8fb3".as_ptr().cast_mut()
        } else {
            c"#2b2a26".as_ptr().cast_mut()
        },
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"weight".as_ptr().cast_mut(),
        label: wide_ptr!("Line weight"),
        type_: REAL_VALUE,
        initial: if (guide as i32) != 0 { 0.75f64 } else { 1.0f64 },
        min: 0.25f64,
        max: 24.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"dash".as_ptr().cast_mut(),
        label: wide_ptr!("Line style"),
        type_: CHOICE,
        initial: (if (guide as i32) != 0 { 1 } else { 0 }) as f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut stroke_styles as *mut i8,
        ..zeroed()
    };
    if (circle as i32) != 0 || (ellipse as i32) != 0 || (poly as i32) != 0 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"fill".as_ptr().cast_mut(),
            label: wide_ptr!("Fill color (blank for none)"),
            type_: HEX_COLOR,
            ..zeroed()
        };
    }
    if !circle && !ellipse && !is(o, c"kind".as_ptr().cast_mut(), c"point".as_ptr().cast_mut()) {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"arrowStart".as_ptr().cast_mut(),
            label: wide_ptr!("Start arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut arrow_styles as *mut i8,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"arrowEnd".as_ptr().cast_mut(),
            label: wide_ptr!("End arrowhead"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut arrow_styles as *mut i8,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Line and fill"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Label"),
        type_: LABEL,
        ..zeroed()
    };
    if !visiting_specs() {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Line and fill"),
            path: c"_displayLayer".as_ptr().cast_mut(),
            label: wide_ptr!("Layer"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: current,
            items: layers,
        };
    }
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("CAD Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let first: *mut Json = get(draft, c"first".as_ptr().cast_mut());
        let last: *mut Json = get(draft, c"last".as_ptr().cast_mut());
        let q: V = v(
            number(first, c"x".as_ptr().cast_mut(), center.x),
            number(first, c"y".as_ptr().cast_mut(), center.y),
        );
        if line {
            if !get(draft, c"_angle".as_ptr().cast_mut()).is_null()
                || !get(draft, c"_length".as_ptr().cast_mut()).is_null()
            {
                b = cad_round(add(
                    q,
                    rotate(
                        v(number(draft, c"_length".as_ptr().cast_mut(), len), 0.0f64),
                        -number(draft, c"_angle".as_ptr().cast_mut(), heading),
                    ),
                ));
            }
            setxy(at(pts, 0), q);
            setxy(
                at(pts, 1),
                v(
                    number(last, c"x".as_ptr().cast_mut(), b.x),
                    number(last, c"y".as_ptr().cast_mut(), b.y),
                ),
            );
            if (flag(draft, c"construction".as_ptr().cast_mut()) as i32) != (guide as i32)
                && get(draft, c"_displayLayer".as_ptr().cast_mut()).is_null()
            {
                setstr(
                    draft,
                    c"layer".as_ptr().cast_mut(),
                    if (flag(draft, c"construction".as_ptr().cast_mut()) as i32) != 0 {
                        c"cad-construction".as_ptr().cast_mut()
                    } else {
                        c"cad".as_ptr().cast_mut()
                    },
                );
            }
        } else if (box_ as i32) != 0
            && (!first.is_null()
                || !get(draft, c"_angle".as_ptr().cast_mut()).is_null()
                || !get(draft, c"_width".as_ptr().cast_mut()).is_null()
                || !get(draft, c"_height".as_ptr().cast_mut()).is_null())
        {
            let x: V = rotate(
                v(
                    number(draft, c"_width".as_ptr().cast_mut(), w) * 0.5f64,
                    0.0f64,
                ),
                -number(draft, c"_angle".as_ptr().cast_mut(), heading),
            );
            let y: V = mul(
                perp(unit(x)),
                (if cross(ab, ad) < 0.0f64 {
                    (-0.5f64)
                } else {
                    0.5f64
                }) * number(draft, c"_height".as_ptr().cast_mut(), h),
            );
            {
                let mut i: i32 = 0;
                while i < 4 {
                    setxy(
                        at(pts, i),
                        cad_round(add(
                            add(
                                q,
                                mul(x, (if i == 1 || i == 2 { 1 } else { (-1i32) }) as f64),
                            ),
                            mul(y, (if i > 1 { 1 } else { (-1i32) }) as f64),
                        )),
                    );
                    i += 1;
                }
            }
        } else if count0 == 1 {
            setxy(at(pts, 0), q);
            if (circle as i32) != 0 && !get(draft, c"_diameter".as_ptr().cast_mut()).is_null() {
                setnum(
                    draft,
                    c"r".as_ptr().cast_mut(),
                    num(draft, c"_diameter".as_ptr().cast_mut()) * 0.5f64,
                );
            }
            if ellipse {
                if !get(draft, c"_width".as_ptr().cast_mut()).is_null() {
                    setnum(
                        draft,
                        c"rx".as_ptr().cast_mut(),
                        num(draft, c"_width".as_ptr().cast_mut()) * 0.5f64,
                    );
                }
                if !get(draft, c"_height".as_ptr().cast_mut()).is_null() {
                    setnum(
                        draft,
                        c"ry".as_ptr().cast_mut(),
                        num(draft, c"_height".as_ptr().cast_mut()) * 0.5f64,
                    );
                }
                if !get(draft, c"_angle".as_ptr().cast_mut()).is_null() {
                    setnum(
                        draft,
                        c"rot".as_ptr().cast_mut(),
                        -num(draft, c"_angle".as_ptr().cast_mut()),
                    );
                }
            }
        }
        if ((line as i32) != 0 && cad_length(draft) < 0.06f64) {
            notice(wide_ptr!("The CAD line must have a measurable length."));
        } else {
            if !get(draft, c"_displayLayer".as_ptr().cast_mut()).is_null() {
                clear_layer(plan(), o);
                setstr(
                    draft,
                    c"layer".as_ptr().cast_mut(),
                    text(draft, c"_displayLayer".as_ptr().cast_mut()),
                );
            }
            let mut keys: [*mut i8; 8] = [
                c"first".as_ptr().cast_mut(),
                c"last".as_ptr().cast_mut(),
                c"_length".as_ptr().cast_mut(),
                c"_angle".as_ptr().cast_mut(),
                c"_width".as_ptr().cast_mut(),
                c"_height".as_ptr().cast_mut(),
                c"_diameter".as_ptr().cast_mut(),
                c"_displayLayer".as_ptr().cast_mut(),
            ];
            {
                let mut i: i32 = 0;
                while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                    unset(draft, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                    i += 1;
                }
            }
            merge_fields(o, draft);
            if (poly as i32) != 0 && !flag(o, c"closed".as_ptr().cast_mut()) {
                unset(o, c"rect".as_ptr().cast_mut());
                unset(o, c"box".as_ptr().cast_mut());
                unset(o, c"fill".as_ptr().cast_mut());
            }
            if (*text(o, c"fill".as_ptr().cast_mut())) == 0 {
                unset(o, c"fill".as_ptr().cast_mut());
            }
            if !flag(o, c"construction".as_ptr().cast_mut()) {
                unset(o, c"infinite".as_ptr().cast_mut());
            }
            if (is(o, c"dash".as_ptr().cast_mut(), c"solid".as_ptr().cast_mut()) as i32) != 0
                && !flag(o, c"construction".as_ptr().cast_mut())
            {
                unset(o, c"dash".as_ptr().cast_mut());
            }
            if is(
                o,
                c"arrowStart".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) {
                unset(o, c"arrowStart".as_ptr().cast_mut());
            }
            if is(
                o,
                c"arrowEnd".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) {
                unset(o, c"arrowEnd".as_ptr().cast_mut());
            }
            changed(true);
        }
    }
    drop(layers);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn cad_specification(o: *mut Json) -> bool {
    if (import_specification(o) as i32) != 0 || (cad_block_spec(o) as i32) != 0 {
        return true;
    }
    if o.is_null() || !(strcmp(entity_group(plan(), o), c"cadShapes".as_ptr().cast_mut()) == 0) {
        return false;
    }
    cad_dialog(o);
    return true;
}

unsafe fn chain_tool(cmd: i32) -> bool {
    return cmd == LINE_TOOL || cmd == CAD_ARROW || cmd == CAD_GUIDE;
}

unsafe fn base_shape(cmd: i32) -> bool {
    return (chain_tool(cmd) as i32) != 0
        || cmd == CIRCLE_TOOL
        || cmd == RECT_TOOL
        || cmd == ARC_TOOL
        || cmd == CAD_BOX
        || cmd == CAD_OVAL
        || cmd == CAD_ELLIPSE
        || cmd == CAD_CIRCLE_RAD;
}

#[no_mangle]
pub unsafe extern "C" fn cad_hint() -> *mut u16 {
    let cmd: i32 = app.variant;
    if cmd == ARC_TOOL {
        let mode: i32 = cad_arc_mode();
        let n: i32 = count(app.arc_track);
        if mode == CAD_ARC_FREE {
            return if n == 2 && !get(app.tool_options, c"clicks".as_ptr().cast_mut()).is_null() {
                wide_ptr!("Click a point on the arc")
            } else {
                wide_ptr!("Drag a curved path or click start, end, then a point on the arc")
            };
        }
        if mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT {
            return if n >= 2 {
                wide_ptr!("Sweep the arc and click its end")
            } else {
                (if n != 0 {
                    (if mode == CAD_ARC_ABOUT {
                        wide_ptr!("Drag from the start to the end of the arc or click the start")
                    } else {
                        wide_ptr!("Click the start of the arc")
                    })
                } else {
                    wide_ptr!("Click the center of the arc")
                })
            };
        }
        return if n >= 2 {
            (if mode == CAD_ARC_TANGENT {
                wide_ptr!("Click the end of the tangent arc")
            } else {
                wide_ptr!("Click a point on the arc")
            })
        } else {
            (if n != 0 {
                (if mode == CAD_ARC_TANGENT {
                    wide_ptr!("Click in the starting tangent direction")
                } else {
                    wide_ptr!("Click the end of the arc")
                })
            } else {
                wide_ptr!("Click the start of the arc")
            })
        };
    }
    if cmd == CAD_POINT {
        return wide_ptr!("Click to place temporary snap points");
    }
    if cmd == CAD_CIRCLE_RAD {
        return if !app.arc_track.is_null() {
            wide_ptr!("Click on the circle or enter a radius and press Enter")
        } else {
            wide_ptr!("Click the center or drag out the radius")
        };
    }
    if cmd == CIRCLE_TOOL {
        return if !app.arc_track.is_null() {
            wide_ptr!("Click the other end of the diameter")
        } else {
            wide_ptr!("Click or drag across the diameter")
        };
    }
    if cmd == CAD_BOX || cmd == CAD_ELLIPSE || cmd == CAD_OVAL {
        return if !app.arc_track.is_null() {
            wide_ptr!("Click the opposite corner or press Esc to cancel")
        } else {
            wide_ptr!("Click or drag from corner to corner")
        };
    }
    if cmd == RECT_TOOL {
        return wide_ptr!("Click for a 24-inch square or drag from corner to corner");
    }
    if (cmd == CAD_SPLINE || cmd == CAD_POLY) && !app.sketch.is_null() {
        return wide_ptr!("Click the next point or enter a length. Click the first point to close, Enter to finish");
    }
    if cmd == CAD_INSERT_BLOCK {
        return wide_ptr!("Click the insertion point for the selected CAD block");
    }
    if cmd == CAD_BREAK {
        return wide_ptr!("Click where the selected shape should break");
    }
    if cmd == CAD_TRIM || cmd == CAD_EXTEND {
        return if count(get(app.tool_options, c"boundaries".as_ptr().cast_mut())) != 0 {
            wide_ptr!("Click each part to trim or extend, then press Esc to finish")
        } else {
            wide_ptr!("Click the cutting boundary")
        };
    }
    if cmd == CAD_JOIN || cmd == CAD_FILLET || cmd == CAD_CHAMFER {
        return if !get(app.tool_options, c"first".as_ptr().cast_mut()).is_null() {
            wide_ptr!("Click the second line on the side to keep")
        } else {
            wide_ptr!("Click the first line on the side to keep")
        };
    }
    if cmd == CAD_STRETCH {
        return if !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null() {
            wide_ptr!(
                "Drag inside the box to stretch, outside for a new box, or press Esc to clear it"
            )
        } else {
            wide_ptr!("Drag a box around the points to stretch")
        };
    }
    if chain_tool(cmd) {
        return wide_ptr!(
            "Drag or click successive endpoints. Type a length and press Enter. Esc finishes"
        );
    }
    return null_mut::<u16>();
}

unsafe fn arc_reset() {
    drop(app.arc_track);
    app.arc_track = null_mut::<Json>();
    unset(app.tool_options, c"clicks".as_ptr().cast_mut());
    unset(app.tool_options, c"sweep".as_ptr().cast_mut());
    unset(app.tool_options, c"previous".as_ptr().cast_mut());
}

unsafe fn arc_mark(q: V) {
    if app.arc_track.is_null() {
        app.arc_track = node(ARRAY);
    }
    push(app.arc_track, point(q));
    if count(app.arc_track) == 2 {
        let d: V = sub(q, xy(at(app.arc_track, 0)));
        setnum(
            app.tool_options,
            c"previous".as_ptr().cast_mut(),
            atan2(d.y, d.x),
        );
        setnum(app.tool_options, c"sweep".as_ptr().cast_mut(), 0.0f64);
    }
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn cad_motion(q: V) {
    if app.tool != ARC_TOOL || app.variant != ARC_TOOL {
        return;
    }
    let mode: i32 = cad_arc_mode();
    let track: *mut Json = app.arc_track;
    if mode == CAD_ARC_FREE
        && (app.drag == 1 || app.drag == DRAG_CAD)
        && get(app.tool_options, c"clicks".as_ptr().cast_mut()).is_null()
    {
        if track.is_null() {
            arc_mark(app.start);
        }
        let n: i32 = count(app.arc_track);
        if n < 1024 && dist(q, xy(at(app.arc_track, n - 1))) * tool_zoom() > 2.0f64 {
            arc_mark(q);
        }
    } else if (mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT) && count(track) == 2 {
        let d: V = sub(q, xy(at(track, 0)));
        if length(d) > 0.01f64 {
            let ang: f64 = atan2(d.y, d.x);
            let last: f64 = num(app.tool_options, c"previous".as_ptr().cast_mut());
            setnum(app.tool_options, c"previous".as_ptr().cast_mut(), ang);
            let turn: f64 = remainder(ang - last, 2.0f64 * 3.141592653589793f64);
            setnum(
                app.tool_options,
                c"sweep".as_ptr().cast_mut(),
                num(app.tool_options, c"sweep".as_ptr().cast_mut())
                    + (if turn <= (-3.141592653589793f64) {
                        (turn + 2.0f64 * 3.141592653589793f64)
                    } else {
                        turn
                    }),
            );
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_preview(q: V) -> *mut Json {
    let a: *mut Json = app.arc_track;
    if count(a) == 0 {
        return null_mut::<Json>();
    }
    let start: V = xy(at(a, 0));
    if (chain_tool(app.variant) as i32) != 0 || count(a) == 1 {
        let pts: *mut Json = node(ARRAY);
        push(pts, point(start));
        push(pts, point(q));
        return pts;
    }
    let mode: i32 = cad_arc_mode();
    if mode == CAD_ARC_FREE && get(app.tool_options, c"clicks".as_ptr().cast_mut()).is_null() {
        let normal: V = perp(unit(sub(q, start)));
        let mut mid: V = v(0.0f64, 0.0f64);
        let mut max0: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            while i < count(a) {
                {
                    let p: V = xy(at(a, i));
                    let d: f64 = fabs(dot(normal, sub(p, start)));
                    if d > max0 {
                        max0 = d;
                        mid = p;
                    }
                }
                i += 1;
            }
        }
        return if dist(start, q) >= 0.5f64 && max0 >= fmax(0.5f64, 0.02f64 * dist(start, q)) {
            cad_arc_points(mode, start, q, mid, 0.0f64)
        } else {
            null_mut::<Json>()
        };
    }
    let sweep: f64 = num(app.tool_options, c"sweep".as_ptr().cast_mut());
    if (mode == CAD_ARC_CENTER || mode == CAD_ARC_ABOUT) && fabs(sweep) < 0.01f64 {
        return null_mut::<Json>();
    }
    return cad_arc_points(mode, start, xy(at(a, 1)), q, sweep);
}

unsafe fn cad_poly() -> bool {
    return app.variant == CAD_POLY || app.variant == CAD_SPLINE;
}

#[no_mangle]
pub unsafe extern "C" fn cad_drawing() -> bool {
    return app.view == PLAN_VIEW
        && app.edit_mode == 0
        && ((cad_poly() as i32) != 0
            || (base_shape(app.variant) as i32) != 0
            || app.variant == CAD_STRETCH);
}

unsafe fn drawing_points() -> *mut Json {
    return if (cad_poly() as i32) != 0 {
        app.sketch
    } else {
        app.arc_track
    };
}

#[no_mangle]
pub unsafe extern "C" fn cad_length_entry() -> bool {
    return (cad_drawing() as i32) != 0
        && count(drawing_points()) > 0
        && ((cad_poly() as i32) != 0
            || (chain_tool(app.variant) as i32) != 0
            || app.variant == CAD_CIRCLE_RAD);
}

#[no_mangle]
pub unsafe extern "C" fn cad_hover(q: V, keys: u64) {
    let track: *mut Json = drawing_points();
    let n: i32 = count(track);
    if n != 0 {
        app.start = xy(at(track, n - 1));
    }
    let ctrl: bool = (keys & 8u64) != 0 || (keydown(17) as i32) != 0;
    let shift: bool = (keys & 4u64) != 0 || (keydown(16) as i32) != 0;
    if app.variant == CAD_STRETCH {
        let moving: bool =
            app.drag == DRAG_CAD && !get(app.tool_options, c"a".as_ptr().cast_mut()).is_null();
        app.end = snap_position(q, moving, ctrl, keydown(83), shift);
        return;
    }
    let mut angle: bool = n > 0;
    if app.variant == ARC_TOOL {
        let mode: i32 = cad_arc_mode();
        angle = n == 1
            && !(mode == CAD_ARC_FREE
                && get(app.tool_options, c"clicks".as_ptr().cast_mut()).is_null());
        cad_motion(q);
    }
    app.end = snap_position(q, angle, ctrl, keydown(83), shift);
    if ((cad_poly() as i32) != 0
        && n >= 3
        && !ctrl
        && dist(q, xy(at(track, 0))) * tool_zoom() <= 8.0f64)
    {
        app.end = {
            let value = xy(at(track, 0));
            app.snapped = value;
            value
        };
        app.snap_kind = SNAP_END;
        app.snap_active = option(app.prefs, c"showSnap".as_ptr().cast_mut(), true);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_finish() -> bool {
    if app.variant == CAD_STRETCH
        && (!get(app.tool_options, c"a".as_ptr().cast_mut()).is_null() || app.drag == DRAG_CAD)
    {
        cancel_drag();
        status();
        return true;
    }
    if !cad_drawing() || count(drawing_points()) == 0 {
        return false;
    }
    if (cad_poly() as i32) != 0 && count(app.sketch) >= 2 {
        sketch_key(13);
    } else {
        cancel_drag();
    }
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    app.snap_active = false;
    status();
    redraw();
    return true;
}

unsafe fn cad_vertex(q: V) {
    let cmd: i32 = app.variant;
    let mut track: *mut Json = drawing_points();
    let n: i32 = count(track);
    (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
    if cad_poly() {
        if n >= 3 && dist(xy(at(track, 0)), q) < 0.5f64 {
            let draft: *mut Json = chain_shape(track, true);
            drop(app.sketch);
            app.sketch = null_mut::<Json>();
            if !add_draft(draft).is_null() {
                changed(true);
            }
            return;
        }
        if n == 0 || dist(xy(at(track, n - 1)), q) > 0.05f64 {
            sketch_point(q);
        }
    } else if n == 0 {
        arc_mark(q);
    } else if chain_tool(cmd) {
        if !cad_line(xy(at(track, 0)), q, cmd).is_null() {
            setxy(at(track, 0), q);
            changed(true);
        }
    } else {
        let first: V = xy(at(track, 0));
        arc_reset();
        if !cad_box(cmd, first, q).is_null() {
            changed(true);
        }
    }
    track = drawing_points();
    if count(track) != 0 {
        app.start = {
            let value = xy(at(track, count(track) - 1));
            app.end = value;
            value
        };
    }
}

unsafe fn arc_end(pts: *mut Json) {
    arc_reset();
    if count(pts) == 3 {
        cad_create(plan(), level_id(), c"arc".as_ptr().cast_mut(), pts, false);
        changed(true);
    }
    drop(pts);
}

unsafe fn arc_press(q: V) -> bool {
    let n: i32 = count(app.arc_track);
    let mode: i32 = cad_arc_mode();
    if n == 0 {
        arc_mark(q);
        app.start = {
            let value = q;
            app.end = value;
            value
        };
        return true;
    }
    if n == 1 {
        if dist(xy(at(app.arc_track, 0)), q) < 0.25f64 {
            return false;
        }
        arc_mark(q);
        return mode == CAD_ARC_ABOUT;
    }
    arc_end(cad_preview(q));
    return false;
}

unsafe fn arc_release(q: V, keys: u64, moved: bool) {
    let mode: i32 = cad_arc_mode();
    if !moved {
        if mode == CAD_ARC_FREE {
            while count(app.arc_track) > 1 {
                remove_at(app.arc_track, count(app.arc_track) - 1);
            }
            setbool(app.tool_options, c"clicks".as_ptr().cast_mut(), true);
        }
        return;
    }
    cad_hover(q, keys);
    if mode == CAD_ARC_FREE || (mode == CAD_ARC_ABOUT && count(app.arc_track) == 2) {
        arc_end(cad_preview(app.end));
    } else if count(app.arc_track) == 1 && dist(app.start, app.end) >= 0.25f64 {
        arc_mark(app.end);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cad_press(q: V, keys: u64) {
    cad_hover(q, keys);
    let mut capture: bool = false;
    if app.variant == CAD_STRETCH {
        cad_stretch_start(q);
        app.start = app.end;
        capture = true;
    } else if app.variant == ARC_TOOL {
        capture = arc_press(app.end);
    } else {
        cad_vertex(app.end);
        capture = count(drawing_points()) > 0;
    }
    if capture {
        app.drag = DRAG_CAD;
        if !app.canvas.is_null() {
            SetCapture(app.canvas);
        }
    }
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn cad_release(q: V, keys: u64, moved: bool) {
    if app.variant == CAD_STRETCH {
        let moving: bool = (get(app.tool_options, c"a".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        app.end = snap_position(
            q,
            moving,
            (keys & 8u64) != 0 || (keydown(17) as i32) != 0,
            keydown(83),
            (keys & 4u64) != 0 || (keydown(16) as i32) != 0,
        );
        cad_stretch_release(app.start, app.end);
        status();
        redraw();
        return;
    }
    if count(drawing_points()) == 0 {
        return;
    }
    if app.variant == ARC_TOOL {
        arc_release(q, keys, moved);
    } else if moved {
        cad_hover(q, keys);
        if dist(app.start, app.end) > 0.05f64 {
            cad_vertex(app.end);
            if chain_tool(app.variant) {
                arc_reset();
            }
        }
    } else if app.variant == RECT_TOOL {
        cad_vertex(add(app.start, v(24.0f64, 24.0f64)));
    }
    status();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn cad_draft() -> *mut Json {
    let track: *mut Json = drawing_points();
    if !cad_drawing() || count(track) == 0 {
        return null_mut::<Json>();
    }
    if app.variant == ARC_TOOL {
        let pts: *mut Json = cad_preview(app.end);
        if count(pts) != 3 {
            drop(pts);
            return null_mut::<Json>();
        }
        let o: *mut Json = node(OBJECT);
        setstr(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut());
        put(o, c"pts".as_ptr().cast_mut(), pts);
        use_defaults(plan(), o);
        return o;
    }
    let a: V = xy(at(track, count(track) - 1));
    let b: V = app.end;
    if cad_poly() {
        let pts: *mut Json = copy(track);
        if dist(a, b) > 0.05f64 {
            push(pts, point(b));
        }
        let o: *mut Json = chain_shape(pts, false);
        drop(pts);
        return o;
    }
    return if (chain_tool(app.variant) as i32) != 0 {
        line_shape(a, b, app.variant)
    } else {
        box_shape(app.variant, a, b)
    };
}

#[no_mangle]
pub unsafe extern "C" fn cad_key(key: i32) -> bool {
    if (cad_length_entry() as i32) != 0 && (*(&raw mut app.typed as *mut i8) as i32) != 0 {
        if key == 8 || key == 46 {
            (*(&raw mut app.typed as *mut i8)
                .offset((strlen(&raw mut app.typed as *mut i8) - 1usize) as isize)) = 0 as i8;
            status();
            return true;
        }
        if key == 13 {
            let mut len: f64 = 0.0;
            let valid: bool = (read_field_number(
                &raw mut app.typed as *mut i8,
                DISTANCE,
                units(plan()),
                &raw mut len,
            ) as i32)
                != 0
                && len > 0.0f64;
            (*(&raw mut app.typed as *mut i8).offset(0isize)) = 0 as i8;
            if valid {
                if app.drag == DRAG_CAD {
                    app.drag = 0;
                    if GetCapture() == app.canvas {
                        ReleaseCapture();
                    }
                }
                let dir: V = if dist(app.start, app.end) > 0.001f64 {
                    unit(sub(app.end, app.start))
                } else {
                    v(1.0f64, 0.0f64)
                };
                cad_vertex(add(app.start, mul(dir, len)));
            }
            status();
            redraw();
            return true;
        }
    }
    if app.variant == ARC_TOOL
        && (key == 27 || key == 8)
        && count(app.arc_track) == 2
        && (cad_arc_mode() != CAD_ARC_FREE
            || !get(app.tool_options, c"clicks".as_ptr().cast_mut()).is_null())
    {
        remove_at(app.arc_track, 1);
        app.start = xy(at(app.arc_track, 0));
        app.drag = 0;
        if GetCapture() == app.canvas {
            ReleaseCapture();
        }
        redraw();
        status();
        return true;
    }
    if (cad_drawing() as i32) != 0 && (key == 13 || key == 27) && (cad_finish() as i32) != 0 {
        return true;
    }
    if (key != 27 && key != 8 && key != 13) || app.arc_track.is_null() {
        return false;
    }
    if key == 8 && count(app.arc_track) > 1 {
        remove_at(app.arc_track, count(app.arc_track) - 1);
    } else {
        arc_reset();
        unset(app.tool_options, c"clicks".as_ptr().cast_mut());
        cancel_drag();
    }
    redraw();
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_click(p: V) -> bool {
    let cmd: i32 = app.variant;
    if cmd == CAD_POINT {
        cad_add_point(snap_position(
            p,
            false,
            keydown(17),
            keydown(83),
            keydown(16),
        ));
        return true;
    }
    if cmd == ARC_TOOL {
        cad_hover(p, 0u64);
        arc_press(app.end);
        if cad_arc_mode() == CAD_ARC_FREE && count(app.arc_track) != 0 {
            setbool(app.tool_options, c"clicks".as_ptr().cast_mut(), true);
        }
        return true;
    }
    if (chain_tool(cmd) as i32) != 0 && count(app.arc_track) != 0 {
        let a: V = xy(at(app.arc_track, 0));
        app.start = a;
        let q: V = snap_position(p, true, keydown(17), keydown(83), keydown(16));
        if !cad_line(a, q, cmd).is_null() {
            setxy(at(app.arc_track, 0), q);
            changed(true);
        }
        return true;
    }
    if (cad_block_click(p) as i32) != 0 || (cad_edit_click(p) as i32) != 0 {
        return true;
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn cad_draw(a: V, b: V) -> bool {
    let cmd: i32 = if app.variant != 0 {
        app.variant
    } else {
        app.tool
    };
    if cmd == CAD_STRETCH {
        cad_stretch_release(a, b);
        redraw();
        return true;
    }
    if !base_shape(cmd) {
        return false;
    }
    if cmd == ARC_TOOL {
        let pts: *mut Json = cad_preview(b);
        if !pts.is_null() && count(pts) == 3 {
            arc_end(pts);
        } else {
            drop(pts);
            arc_reset();
            if app.tool_options.is_null() {
                app.tool_options = node(OBJECT);
            }
            setbool(app.tool_options, c"clicks".as_ptr().cast_mut(), true);
            arc_mark(a);
            if dist(a, b) > 0.5f64 {
                arc_mark(b);
            }
        }
    } else if chain_tool(cmd) {
        if dist(a, b) < 0.06f64 {
            arc_mark(a);
        } else if !cad_line(a, b, cmd).is_null() {
            changed(true);
        }
    } else if !cad_box(cmd, a, b).is_null() {
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cad_command(cmd: i32) -> bool {
    if cmd == CAD_CLEAR_POINTS {
        drop(app.cad_points);
        app.cad_points = null_mut::<Json>();
        update_ui();
        redraw();
    } else if cmd == CAD_INPUT_LINE || cmd == CAD_INPUT_POINT || cmd == CAD_INPUT_ARC {
        typed_cad(cmd);
    } else if cmd >= CAD_ARC_FREE && cmd <= CAD_ARC_ABOUT {
        setstr(
            app.prefs,
            c"arcCreationMode".as_ptr().cast_mut(),
            *(&raw mut arc_mode as *mut *mut i8).offset((cmd - CAD_ARC_FREE) as isize),
        );
        preferences_save();
        start_variant(ARC_TOOL, ARC_TOOL, node(OBJECT));
    } else if cmd == CAD_DEFAULTS {
        plan_defaults(wide_ptr!("CAD"));
    } else if cmd == CAD_POLY || cmd == CAD_SPLINE {
        start_sketch(
            LINE_TOOL,
            cmd,
            false,
            finish_poly as *mut c_void,
            null_mut::<Json>(),
        );
    } else if (base_shape(cmd) as i32) != 0 || cmd == CAD_POINT {
        let base: i32 = if (chain_tool(cmd) as i32) != 0 || cmd == CAD_POINT {
            LINE_TOOL
        } else {
            (if cmd == CAD_BOX {
                RECT_TOOL
            } else {
                (if cmd == CAD_CIRCLE_RAD || cmd == CAD_OVAL || cmd == CAD_ELLIPSE {
                    CIRCLE_TOOL
                } else {
                    cmd
                })
            })
        };
        start_variant(base, cmd, node(OBJECT));
    } else if !cad_block_command(cmd) && !cad_edit_command(cmd) {
        return false;
    }
    return true;
}
