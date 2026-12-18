use crate::*;
#[no_mangle]
pub unsafe extern "C" fn dim_wall_end(w: *mut Json, end: i32, side: i32) -> *mut Json {
    let a: *mut Json = node(OBJECT);
    setstr(a, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut());
    setstr(a, c"w".as_ptr().cast_mut(), id(w));
    setstr(
        a,
        c"end".as_ptr().cast_mut(),
        if end != 0 {
            c"b".as_ptr().cast_mut()
        } else {
            c"a".as_ptr().cast_mut()
        },
    );
    setnum(a, c"side".as_ptr().cast_mut(), side as f64);
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn dim_wall_face(w: *mut Json, q: V, side: i32) -> *mut Json {
    let a: *mut Json = node(OBJECT);
    setstr(a, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut());
    setstr(a, c"w".as_ptr().cast_mut(), id(w));
    setnum(
        a,
        c"s".as_ptr().cast_mut(),
        dot(sub(q, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w))),
    );
    setnum(a, c"side".as_ptr().cast_mut(), side as f64);
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn dim_open(o: *mut Json, side: i32, mark: i32, allowance: f64) -> *mut Json {
    let a: *mut Json = node(OBJECT);
    setstr(a, c"k".as_ptr().cast_mut(), c"open".as_ptr().cast_mut());
    setstr(a, c"o".as_ptr().cast_mut(), id(o));
    setstr(
        a,
        c"at".as_ptr().cast_mut(),
        if mark < 0 {
            c"s0".as_ptr().cast_mut()
        } else {
            (if mark > 0 {
                c"s1".as_ptr().cast_mut()
            } else {
                c"c".as_ptr().cast_mut()
            })
        },
    );
    setnum(a, c"side".as_ptr().cast_mut(), side as f64);
    if allowance != 0.0 {
        setnum(a, c"d".as_ptr().cast_mut(), allowance);
    }
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn dim_object(o: *mut Json, lx: f64, ly: f64) -> *mut Json {
    let a: *mut Json = node(OBJECT);
    setstr(a, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut());
    setstr(a, c"o".as_ptr().cast_mut(), id(o));
    setnum(a, c"lx".as_ptr().cast_mut(), lx);
    setnum(a, c"ly".as_ptr().cast_mut(), ly);
    return a;
}

#[no_mangle]
pub unsafe extern "C" fn dim_cad(o: *mut Json, index: i32) -> *mut Json {
    let a: *mut Json = node(OBJECT);
    setstr(a, c"k".as_ptr().cast_mut(), c"cad".as_ptr().cast_mut());
    setstr(a, c"id".as_ptr().cast_mut(), id(o));
    setnum(a, c"i".as_ptr().cast_mut(), index as f64);
    return a;
}

unsafe fn end_point(walls: *mut Json, w: *mut Json, end: i32, side: i32) -> V {
    if side == 0 {
        return pt(
            w,
            if end != 0 {
                c"b".as_ptr().cast_mut()
            } else {
                c"a".as_ptr().cast_mut()
            },
        );
    }
    let mut c: [V; 4] = [zeroed::<V>(); 4];
    outline(walls, w, &raw mut c as *mut V);
    return *(&raw mut c as *mut V).offset((if side > 0 { end } else { (3 - end) }) as isize);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WallEnd {
    pub w: *mut Json,
    pub end: i32,
    pub side: i32,
    pub q: V,
}
/* Find a terminating branch that actually crosses the measured face of a through wall. */

unsafe fn tee_bound(walls: *mut Json, w: *mut Json, end: i32, side: i32, position: f64) -> WallEnd {
    let mut out: WallEnd = zeroed::<WallEnd>();
    let origin: V = pt(w, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    let span: f64 = length(vec(w));
    let mut best: f64 = 1e+16f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let t: *mut Json = at(walls, i);
                if t == w
                    || !is(
                        t,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || (is(
                        t,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 2 {
                        {
                            let q: V = pt(
                                t,
                                if j != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let d: V = sub(q, origin);
                            let x: f64 = dot(d, u);
                            let approach: f64 = cross(
                                u,
                                sub(
                                    pt(
                                        t,
                                        if j != 0 {
                                            c"a".as_ptr().cast_mut()
                                        } else {
                                            c"b".as_ptr().cast_mut()
                                        },
                                    ),
                                    q,
                                ),
                            );
                            if (x <= 0.5f64
                                || x >= span - 0.5f64
                                || fabs(cross(u, d)) > 0.5f64
                                || fabs(approach) < 1e-06f64
                                || (side as f64) * approach < 0.0f64)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (((if end != 0 { 1 } else { (-1i32) }) as f64) * (x - position)
                                < (-0.01f64))
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let face: i32 = if side != 0 {
                                ((if end != 0 { 1 } else { (-1i32) })
                                    * (if approach < 0.0f64 { (-1i32) } else { 1 })
                                    * (if j != 0 { (-1i32) } else { 1 }))
                            } else {
                                0
                            };
                            let corner: V = if side != 0 {
                                end_point(walls, t, j, face)
                            } else {
                                q
                            };
                            let distance: f64 = ((if end != 0 { 1 } else { (-1i32) }) as f64)
                                * (dot(sub(corner, origin), u) - position);
                            if distance >= (-0.01f64) && distance < best {
                                best = distance;
                                out = WallEnd {
                                    w: t,
                                    end: j,
                                    side: face,
                                    q: corner,
                                };
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return out;
}

/* A continuous run may pass a joint only on the unobstructed side. */

unsafe fn run_end(walls: *mut Json, mut w: *mut Json, mut end: i32, mut side: i32) -> WallEnd {
    let limit: i32 = if count(walls) < 500 {
        count(walls)
    } else {
        500
    };
    {
        let mut pass: i32 = 0;
        'cycle1: while pass < limit {
            {
                let q: V = pt(
                    w,
                    if end != 0 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                );
                let u: V = mul(unit(vec(w)), (if end != 0 { 1 } else { (-1i32) }) as f64);
                let toward: i32 = side * (if end != 0 { 1 } else { (-1i32) });
                let mut next_end: i32 = 0;
                let mut next: *mut Json = null_mut::<Json>();
                let mut blocked: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(walls) {
                        {
                            let t: *mut Json = at(walls, i);
                            if t == w
                                || !is(
                                    t,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(w, c"levelId".as_ptr().cast_mut()),
                                )
                                || (is(
                                    t,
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
                            let a: V = pt(t, c"a".as_ptr().cast_mut());
                            let b: V = pt(t, c"b".as_ptr().cast_mut());
                            if dist(q, closest(q, a, b)) > 0.5f64 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < 2 {
                                    {
                                        let arm: V = sub(if j != 0 { b } else { a }, q);
                                        if length(arm) < 0.5f64 {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let away: V = unit(arm);
                                        if dot(u, away) > 0.9999f64
                                            && next.is_null()
                                            && dist(q, if j != 0 { a } else { b }) < 0.5f64
                                        {
                                            next = t;
                                            next_end = j;
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        if toward == 0
                                            || cross(u, away) * (toward as f64) > 1e-06f64
                                        {
                                            blocked = true;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
                if (blocked as i32) != 0
                    || next.is_null()
                    || (side != 0
                        && fabs(
                            num(w, c"thickness".as_ptr().cast_mut())
                                - num(next, c"thickness".as_ptr().cast_mut()),
                        ) > 0.01f64)
                {
                    break 'cycle1;
                }
                w = next;
                end = next_end;
                side = toward * (if end != 0 { 1 } else { (-1i32) });
                let tee: WallEnd = tee_bound(
                    walls,
                    w,
                    end,
                    side,
                    if end != 0 { 0.0f64 } else { length(vec(w)) },
                );
                if !tee.w.is_null() {
                    return tee;
                }
            }
            pass += 1;
        }
    }
    return WallEnd {
        w: w,
        end: end,
        side: side,
        q: end_point(walls, w, end, side),
    };
}

unsafe fn face_point(w: *mut Json, s: f64, side: i32) -> V {
    return add(
        along(w, s),
        mul(
            perp(unit(vec(w))),
            (side as f64) * num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
        ),
    );
}

unsafe fn object_point(o: *mut Json, lx: f64, ly: f64) -> V {
    return add(
        xy(o),
        rotate(
            v(
                (if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                    (-lx)
                } else {
                    lx
                }) * num(o, c"width".as_ptr().cast_mut())
                    * 0.5f64,
                ly * num(o, c"depth".as_ptr().cast_mut()) * 0.5f64,
            ),
            num(o, c"rotation".as_ptr().cast_mut()),
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn dim_resolve(
    p: *mut Json,
    level: *mut i8,
    a: *mut Json,
    previous: *mut V,
    result: *mut V,
) -> bool {
    if a.is_null() || (*a).kind != OBJECT {
        return false;
    }
    let side: i32 = clamp(num(a, c"side".as_ptr().cast_mut()), -1i32 as f64, 1.0f64) as i32;
    if (is(a, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) as i32) != 0
        || (is(a, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) as i32) != 0
    {
        let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
        let w: *mut Json = find_id(walls, text(a, c"w".as_ptr().cast_mut()));
        if w.is_null() || !is(w, c"levelId".as_ptr().cast_mut(), level) {
            return false;
        }
        if is(a, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) {
            let e: WallEnd = run_end(
                walls,
                w,
                is(a, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut()) as i32,
                side,
            );
            (*result) = add(e.q, pt(a, c"off".as_ptr().cast_mut()));
        } else {
            let along0: f64 = if !previous.is_null() {
                dot(
                    sub(*previous, pt(w, c"a".as_ptr().cast_mut())),
                    unit(vec(w)),
                )
            } else {
                num(a, c"s".as_ptr().cast_mut())
            };
            (*result) = face_point(w, along0, side);
        }
    } else if is(a, c"k".as_ptr().cast_mut(), c"open".as_ptr().cast_mut()) {
        let o: *mut Json = find_id(
            get(p, c"openings".as_ptr().cast_mut()),
            text(a, c"o".as_ptr().cast_mut()),
        );
        let w: *mut Json = host(p, o);
        if w.is_null() || !is(w, c"levelId".as_ptr().cast_mut(), level) {
            return false;
        }
        let mark: f64 =
            (if (is(a, c"at".as_ptr().cast_mut(), c"s0".as_ptr().cast_mut()) as i32) != 0 {
                (-1i32)
            } else {
                (if (is(a, c"at".as_ptr().cast_mut(), c"s1".as_ptr().cast_mut()) as i32) != 0 {
                    1
                } else {
                    0
                })
            }) as f64;
        (*result) = face_point(
            w,
            num(o, c"offset".as_ptr().cast_mut())
                + mark
                    * (num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                        + num(a, c"d".as_ptr().cast_mut())),
            side,
        );
    } else if is(a, c"k".as_ptr().cast_mut(), c"obj".as_ptr().cast_mut()) {
        let o: *mut Json = find_id(
            get(p, c"objects".as_ptr().cast_mut()),
            text(a, c"o".as_ptr().cast_mut()),
        );
        if o.is_null() || !is(o, c"levelId".as_ptr().cast_mut(), level) {
            return false;
        }
        (*result) = object_point(
            o,
            num(a, c"lx".as_ptr().cast_mut()),
            num(a, c"ly".as_ptr().cast_mut()),
        );
    } else if is(a, c"k".as_ptr().cast_mut(), c"cad".as_ptr().cast_mut()) {
        let o: *mut Json = find_id(get(p, c"cadShapes".as_ptr().cast_mut()), id(a));
        let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
        if o.is_null() || !is(o, c"levelId".as_ptr().cast_mut(), level) {
            return false;
        }
        let index: i32 = clamp(
            num(a, c"i".as_ptr().cast_mut()),
            -1i32 as f64,
            10000000.0f64,
        ) as i32;
        if index == 3
            && (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
            && count(pts) == 3
        {
            let mut sweep: f64 = 0.0;
            if !arc_geometry(
                xy(at(pts, 0)),
                xy(at(pts, 1)),
                xy(at(pts, 2)),
                result,
                &raw mut sweep,
            ) {
                return false;
            }
        } else if !at(pts, index).is_null() {
            (*result) = xy(at(pts, index));
        } else {
            return false;
        }
    } else {
        return false;
    }
    return fabs((*result).x) < 10000000.0f64 && fabs((*result).y) < 10000000.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn dim_split(p: *mut Json, left: *mut Json, right: *mut Json, cut: f64) {
    let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let notes: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(dims) {
            {
                let a: *mut Json = get(at(dims, i), c"anchors".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(a) {
                        {
                            let x: *mut Json = at(a, j);
                            if !is(x, c"w".as_ptr().cast_mut(), id(left)) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (is(x, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut()) as i32)
                                != 0
                                && (is(x, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                            {
                                setstr(x, c"w".as_ptr().cast_mut(), id(right));
                            }
                            if (is(x, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) as i32)
                                != 0
                                && num(x, c"s".as_ptr().cast_mut()) > cut
                            {
                                setstr(x, c"w".as_ptr().cast_mut(), id(right));
                                setnum(
                                    x,
                                    c"s".as_ptr().cast_mut(),
                                    num(x, c"s".as_ptr().cast_mut()) - cut,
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
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(notes) {
            {
                let o: *mut Json = at(notes, i);
                let target: *mut Json = get(o, c"target".as_ptr().cast_mut());
                if !is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut())
                    || !is(
                        target,
                        c"type".as_ptr().cast_mut(),
                        c"wall".as_ptr().cast_mut(),
                    )
                    || !is(target, c"id".as_ptr().cast_mut(), id(left))
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                if dot(
                    sub(
                        pt(o, c"tip".as_ptr().cast_mut()),
                        pt(left, c"a".as_ptr().cast_mut()),
                    ),
                    unit(vec(left)),
                ) > cut
                {
                    setstr(target, c"id".as_ptr().cast_mut(), id(right));
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_transfer(
    p: *mut Json,
    from: *mut Json,
    to: *mut Json,
    origin: V,
    axis: V,
) {
    let dims: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let notes: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    let reverse: bool = dot(vec(from), axis) < 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(dims) {
            {
                let a: *mut Json = get(at(dims, i), c"anchors".as_ptr().cast_mut());
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(a) {
                        {
                            let x: *mut Json = at(a, j);
                            if (is(x, c"k".as_ptr().cast_mut(), c"open".as_ptr().cast_mut()) as i32)
                                != 0
                                && (reverse as i32) != 0
                            {
                                let o: *mut Json = find_id(
                                    get(p, c"openings".as_ptr().cast_mut()),
                                    text(x, c"o".as_ptr().cast_mut()),
                                );
                                if !is(o, c"wallId".as_ptr().cast_mut(), id(from)) {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                if !is(x, c"at".as_ptr().cast_mut(), c"c".as_ptr().cast_mut()) {
                                    setstr(
                                        x,
                                        c"at".as_ptr().cast_mut(),
                                        if (is(
                                            x,
                                            c"at".as_ptr().cast_mut(),
                                            c"s0".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0
                                        {
                                            c"s1".as_ptr().cast_mut()
                                        } else {
                                            c"s0".as_ptr().cast_mut()
                                        },
                                    );
                                }
                            } else if ((is(x, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut())
                                as i32)
                                != 0
                                || (is(x, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut())
                                    as i32)
                                    != 0)
                                && (is(x, c"w".as_ptr().cast_mut(), id(from)) as i32) != 0
                            {
                                if is(x, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) {
                                    setnum(
                                        x,
                                        c"s".as_ptr().cast_mut(),
                                        dot(
                                            sub(
                                                along(from, num(x, c"s".as_ptr().cast_mut())),
                                                origin,
                                            ),
                                            axis,
                                        ),
                                    );
                                } else if reverse {
                                    setstr(
                                        x,
                                        c"end".as_ptr().cast_mut(),
                                        if (is(
                                            x,
                                            c"end".as_ptr().cast_mut(),
                                            c"a".as_ptr().cast_mut(),
                                        ) as i32)
                                            != 0
                                        {
                                            c"b".as_ptr().cast_mut()
                                        } else {
                                            c"a".as_ptr().cast_mut()
                                        },
                                    );
                                }
                                if from != to {
                                    setstr(x, c"w".as_ptr().cast_mut(), id(to));
                                }
                            } else {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if reverse {
                                setnum(
                                    x,
                                    c"side".as_ptr().cast_mut(),
                                    -num(x, c"side".as_ptr().cast_mut()),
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
    if from != to {
        {
            let mut i: i32 = 0;
            while i < count(notes) {
                {
                    let ref_: *mut Json = get(at(notes, i), c"target".as_ptr().cast_mut());
                    if (is(
                        ref_,
                        c"type".as_ptr().cast_mut(),
                        c"wall".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        && (is(ref_, c"id".as_ptr().cast_mut(), id(from)) as i32) != 0
                    {
                        setstr(ref_, c"id".as_ptr().cast_mut(), id(to));
                    }
                }
                i += 1;
            }
        }
    }
}

unsafe fn note_layers(p: *mut Json) {
    let sets: *mut Json = get(p, c"layerSets".as_ptr().cast_mut());
    if !find_id(sets, c"dimensioned".as_ptr().cast_mut()).is_null() {
        return;
    }
    let o: *mut Json = push(sets, node(OBJECT));
    let values: *mut Json = put(o, c"overrides".as_ptr().cast_mut(), node(OBJECT));
    setstr(
        o,
        c"id".as_ptr().cast_mut(),
        c"dimensioned".as_ptr().cast_mut(),
    );
    setstr(
        o,
        c"name".as_ptr().cast_mut(),
        c"Dimensioned Plan".as_ptr().cast_mut(),
    );
    let mut names: [*mut i8; 7] = [
        c"dimensions".as_ptr().cast_mut(),
        c"dimensions-auto".as_ptr().cast_mut(),
        c"text".as_ptr().cast_mut(),
        c"annotations".as_ptr().cast_mut(),
        c"cad".as_ptr().cast_mut(),
        c"rooms".as_ptr().cast_mut(),
        c"objects".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            setbool(
                values,
                *(&raw mut names as *mut *mut i8).offset(i as isize),
                i < 5,
            );
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_dimensions(p: *mut Json, migration: bool) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let list: *mut Json = get(p, c"dimensions".as_ptr().cast_mut());
    let notes: *mut Json = get(p, c"annotations".as_ptr().cast_mut());
    if migration {
        note_layers(p);
    } else {
        refresh_dimensions(p);
    }
    {
        let mut i: i32 = count(list) - 1;
        'cycle1: while i >= 0 {
            {
                let d: *mut Json = at(list, i);
                if (*text(d, c"levelId".as_ptr().cast_mut())) == 0 {
                    setstr(d, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                }
                let level: *mut i8 = text(d, c"levelId".as_ptr().cast_mut());
                if find_id(levels, level).is_null() {
                    clear_layer(p, d);
                    remove_at(list, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                if (*text(d, c"kind".as_ptr().cast_mut())) == 0 {
                    setstr(
                        d,
                        c"kind".as_ptr().cast_mut(),
                        c"aligned".as_ptr().cast_mut(),
                    );
                }
                if get(d, c"offset".as_ptr().cast_mut()).is_null() {
                    setnum(d, c"offset".as_ptr().cast_mut(), 0.0f64);
                }
                if get(d, c"anchors".as_ptr().cast_mut()).is_null() || dim_count(d) > DIM_MAX_POINTS
                {
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut live: bool = false;
                let mut had: bool = false;
                {
                    let mut j: i32 = dim_count(d) - 1;
                    'cycle2: while j >= 0 {
                        {
                            let a: *mut Json = at(get(d, c"anchors".as_ptr().cast_mut()), j);
                            if a.is_null() || (*a).kind != OBJECT {
                                {
                                    j -= 1;
                                    continue 'cycle2;
                                }
                            }
                            had = true;
                            let mut prev: V = dim_point(d, j);
                            let mut q: V = zeroed::<V>();
                            if dim_resolve(p, level, a, &raw mut prev, &raw mut q) {
                                live = true;
                                if dist(q, prev) > 1e-08f64 {
                                    dim_set_point(d, j, q);
                                }
                                if is(a, c"k".as_ptr().cast_mut(), c"wpt".as_ptr().cast_mut()) {
                                    let w: *mut Json = find_id(
                                        get(p, c"walls".as_ptr().cast_mut()),
                                        text(a, c"w".as_ptr().cast_mut()),
                                    );
                                    setnum(
                                        a,
                                        c"s".as_ptr().cast_mut(),
                                        dot(sub(q, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w))),
                                    );
                                }
                            } else if !dim_remove(d, j) {
                                dim_set_option(
                                    d,
                                    c"anchors".as_ptr().cast_mut(),
                                    j,
                                    null_mut::<Json>(),
                                );
                            }
                        }
                        j -= 1;
                    }
                }
                if !live {
                    unset(d, c"anchors".as_ptr().cast_mut());
                    if (had as i32) != 0 && (flag(d, c"auto".as_ptr().cast_mut()) as i32) != 0 {
                        clear_layer(p, d);
                        remove_at(list, i);
                    }
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(notes) - 1;
        while i >= 0 {
            {
                let o: *mut Json = at(notes, i);
                let ref_: *mut Json = get(o, c"target".as_ptr().cast_mut());
                if (*text(o, c"levelId".as_ptr().cast_mut())) == 0 {
                    setstr(o, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                }
                let mut orphan: bool =
                    !is(o, c"kind".as_ptr().cast_mut(), c"north".as_ptr().cast_mut())
                        && find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null();
                if (is(o, c"kind".as_ptr().cast_mut(), c"label".as_ptr().cast_mut()) as i32) != 0
                    && ((is(
                        ref_,
                        c"type".as_ptr().cast_mut(),
                        c"wall".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"opening".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"object".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"cad".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"dimension".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || ((is(
                            ref_,
                            c"type".as_ptr().cast_mut(),
                            c"room".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                            && strncmp(id(ref_), c"auto:".as_ptr().cast_mut(), 5usize) != 0))
                {
                    if label_target(p, o).is_null() {
                        orphan = true;
                    }
                }
                if orphan {
                    clear_layer(p, o);
                    remove_at(notes, i);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dim_exterior(e: Stretch) -> i32 {
    if (is(
        e.wall,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"deck-railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            e.wall,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return 0;
    }
    return ((e.right >= 0) as i32) - ((e.left >= 0) as i32);
}

#[no_mangle]
pub unsafe extern "C" fn dim_outside(f: *mut Faces, w: *mut Json, q: V) -> i32 {
    if !f.is_null() {
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*f).edges {
                {
                    let st: Stretch = *(*f).edge.offset(i as isize);
                    if st.wall != w || dist(q, closest(q, st.a, st.b)) > 0.01f64 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (((st.left < 0) as i32) == ((st.right < 0) as i32)) {
                        return 0;
                    }
                    return (if st.left < 0 { 1 } else { (-1i32) })
                        * (if dot(vec(w), sub(st.b, st.a)) >= 0.0f64 {
                            1
                        } else {
                            (-1i32)
                        });
                }
                i += 1;
            }
        }
    }
    return 0;
}

#[no_mangle]
pub unsafe extern "C" fn dim_hit(list: *mut DimHits, q: V, owned: *mut Json, center: bool) {
    if (*list).n >= DIM_MAX_POINTS {
        drop(owned);
        (*list).limited = true;
        return;
    }
    if (*list).n == (*list).cap {
        (*list).cap = if (*list).cap != 0 {
            (2 * (*list).cap)
        } else {
            16
        };
        (*list).hits = (resize(
            (*list).hits as *mut c_void,
            (((*list).cap as usize) * size_of::<DimHit>()),
        ) as *mut DimHit);
    }
    (*(*list).hits.offset({
        let place = &raw mut (*list).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = DimHit {
        p: q,
        anchor: owned,
        center: center,
        ..zeroed()
    };
}

#[no_mangle]
pub unsafe extern "C" fn free_dim_hits(list: *mut DimHits) {
    {
        let mut i: i32 = 0;
        while i < (*list).n {
            drop((*(*list).hits.offset(i as isize)).anchor);
            i += 1;
        }
    }
    free((*list).hits as *mut c_void);
    (*list) = zeroed::<DimHits>();
}

unsafe extern "C" fn hit_position(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut DimHit = a as *mut DimHit;
    let y: *mut DimHit = b as *mut DimHit;
    return if (*x).along < (*y).along {
        (-1i32)
    } else {
        (if (*x).along > (*y).along {
            1
        } else {
            ((*x).order - (*y).order)
        })
    };
}

unsafe fn sort_hits(list: *mut DimHits, start: V, axis: V, nearest: bool) {
    {
        let mut i: i32 = 0;
        while i < (*list).n {
            {
                let h: *mut DimHit = (*list).hits.offset(i as isize);
                (*h).along = dot(sub((*h).p, start), axis);
                (*h).away = fabs(cross(axis, sub((*h).p, start)));
                (*h).order = i;
            }
            i += 1;
        }
    }
    if (*list).n < 2 {
        return;
    }
    qsort(
        (*list).hits as *mut c_void,
        (*list).n as usize,
        size_of::<DimHit>(),
        hit_position as *mut c_void,
    );
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*list).n {
            {
                let x: DimHit = *(*list).hits.offset(i as isize);
                if (n != 0
                    && fabs((*(*list).hits.offset((n - 1) as isize)).along - x.along) < 0.25f64)
                {
                    let old: *mut DimHit = (*list).hits.offset(n as isize).offset(-1isize);
                    if (((*old).anchor.is_null() && !x.anchor.is_null())
                        || ((nearest as i32) != 0
                            && (is(
                                x.anchor,
                                c"k".as_ptr().cast_mut(),
                                text((*old).anchor, c"k".as_ptr().cast_mut()),
                            ) as i32)
                                != 0
                            && x.away < (*old).away - 0.01f64))
                    {
                        drop((*old).anchor);
                        (*old) = x;
                    } else {
                        drop(x.anchor);
                    }
                } else {
                    (*(*list).hits.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = x;
                }
            }
            i += 1;
        }
    }
    (*list).n = n;
}

#[no_mangle]
pub unsafe extern "C" fn dim_sort(list: *mut DimHits, start: V, axis: V) {
    sort_hits(list, start, axis, true);
}

#[no_mangle]
pub unsafe extern "C" fn dim_sort_auto(list: *mut DimHits, start: V, axis: V) {
    sort_hits(list, start, axis, false);
}

#[no_mangle]
pub unsafe extern "C" fn dim_from_hits(
    level: *mut i8,
    hits: *mut DimHit,
    n: i32,
    mut axis: V,
    line: V,
    tool: *mut i8,
    centers: bool,
    widths: bool,
) -> *mut Json {
    if n < 2 || n > DIM_MAX_POINTS {
        return null_mut::<Json>();
    }
    let d: *mut Json = node(OBJECT);
    setstr(d, c"levelId".as_ptr().cast_mut(), level);
    setstr(d, c"tool".as_ptr().cast_mut(), tool);
    if fabs(axis.y) < 1e-06f64 {
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"horizontal".as_ptr().cast_mut(),
        );
    } else if fabs(axis.x) < 1e-06f64 {
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"vertical".as_ptr().cast_mut(),
        );
    } else {
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"linear".as_ptr().cast_mut(),
        );
        if axis.x < 0.0f64 {
            axis = mul(axis, -1i32 as f64);
        }
        setnum(d, c"dir".as_ptr().cast_mut(), atan2(axis.y, axis.x));
    }
    setpt(d, c"a".as_ptr().cast_mut(), (*hits.offset(0isize)).p);
    setpt(
        d,
        c"b".as_ptr().cast_mut(),
        (*hits.offset((n - 1) as isize)).p,
    );
    setnum(
        d,
        c"offset".as_ptr().cast_mut(),
        floor(dot(sub(line, (*hits.offset(0isize)).p), perp(dim_axis(d))) * 1000.0f64 + 0.5f64)
            / 1000.0f64,
    );
    if !widths {
        setbool(d, c"wallWidths".as_ptr().cast_mut(), false);
    }
    if strcmp(tool, c"running".as_ptr().cast_mut()) == 0 {
        setbool(d, c"running".as_ptr().cast_mut(), true);
    }
    {
        let mut i: i32 = 1;
        while i < n - 1 {
            push(
                ensure(d, c"mid".as_ptr().cast_mut(), ARRAY),
                point((*hits.offset(i as isize)).p),
            );
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                if !(*hits.offset(i as isize)).anchor.is_null() {
                    dim_set_option(
                        d,
                        c"anchors".as_ptr().cast_mut(),
                        i,
                        copy((*hits.offset(i as isize)).anchor),
                    );
                }
                if (centers as i32) != 0 && ((*hits.offset(i as isize)).center as i32) != 0 {
                    setbool(dim_extension(d, i), c"center".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    return d;
}

#[no_mangle]
pub unsafe extern "C" fn dim_end_to_end(
    p: *mut Json,
    faces: *mut Faces,
    w: *mut Json,
    q: V,
) -> *mut Json {
    if w.is_null() {
        return null_mut::<Json>();
    }
    let u: V = unit(vec(w));
    let projection: V = closest(
        q,
        pt(w, c"a".as_ptr().cast_mut()),
        pt(w, c"b".as_ptr().cast_mut()),
    );
    let s: f64 = dot(sub(projection, pt(w, c"a".as_ptr().cast_mut())), u);
    let mut side: i32 = dim_outside(faces, w, projection);
    if side == 0 {
        side = if cross(u, sub(q, projection)) < 0.0f64 {
            (-1i32)
        } else {
            1
        };
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut hits: [DimHit; 2] = [zeroed::<DimHit>(); 2];
    {
        let mut j: i32 = 0;
        while j < 2 {
            {
                let mut e: WallEnd = tee_bound(walls, w, j, side, s);
                if e.w.is_null() {
                    e = run_end(walls, w, j, side);
                }
                (*(&raw mut hits as *mut DimHit).offset(j as isize)) = DimHit {
                    p: e.q,
                    anchor: dim_wall_end(e.w, e.end, e.side),
                    ..zeroed()
                };
            }
            j += 1;
        }
    }
    let mut d: *mut Json = null_mut::<Json>();
    if dist(
        (*(&raw mut hits as *mut DimHit).offset(0isize)).p,
        (*(&raw mut hits as *mut DimHit).offset(1isize)).p,
    ) >= 1.0f64
    {
        d = dim_from_hits(
            text(w, c"levelId".as_ptr().cast_mut()),
            &raw mut hits as *mut DimHit,
            2,
            u,
            add(
                (*(&raw mut hits as *mut DimHit).offset(0isize)).p,
                mul(perp(u), (side * 30) as f64),
            ),
            c"end".as_ptr().cast_mut(),
            false,
            true,
        );
        setstr(
            d,
            c"kind".as_ptr().cast_mut(),
            c"aligned".as_ptr().cast_mut(),
        );
        unset(d, c"dir".as_ptr().cast_mut());
        setnum(
            d,
            c"offset".as_ptr().cast_mut(),
            floor(((side * 30) as f64) * dot(unit(vec(d)), u) + 0.5f64),
        );
    }
    drop((*(&raw mut hits as *mut DimHit).offset(0isize)).anchor);
    drop((*(&raw mut hits as *mut DimHit).offset(1isize)).anchor);
    return d;
}

unsafe fn closer(at0: V, q: V, best: *mut f64, result: *mut V) -> bool {
    let d: f64 = dist(at0, q);
    if d > (*best) || (*best) < 0.0f64 {
        return false;
    }
    (*result) = q;
    (*best) = d - 1e-08f64;
    return true;
}

unsafe fn swap_handle(old: *mut Json, next: *mut Json) -> *mut Json {
    drop(old);
    return next;
}

#[no_mangle]
pub unsafe extern "C" fn dim_snap(
    p: *mut Json,
    level: *mut i8,
    at0: V,
    radius: f64,
    q: *mut V,
) -> *mut Json {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let shapes: *mut Json = get(p, c"cadShapes".as_ptr().cast_mut());
    let mut best: *mut Json = null_mut::<Json>();
    let mut r: f64 = radius;
    (*q) = at0;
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
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 2 {
                        {
                            if dist(
                                at0,
                                pt(
                                    w,
                                    if j != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                            ) > radius + num(w, c"thickness".as_ptr().cast_mut()) * 8.0f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut side: i32 = -1i32;
                                while side <= 1 {
                                    {
                                        let e: WallEnd = run_end(walls, w, j, side);
                                        if e.w == w && (closer(at0, e.q, &raw mut r, q) as i32) != 0
                                        {
                                            best = swap_handle(best, dim_wall_end(w, j, side));
                                        }
                                    }
                                    side += 1;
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
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(ops) {
            {
                let o: *mut Json = at(ops, i);
                let w: *mut Json = host(p, o);
                if !is(w, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                {
                    let mut side: i32 = -1i32;
                    while side <= 1 {
                        {
                            let mut k: i32 = -1i32;
                            while k <= 1 {
                                {
                                    let x: V = face_point(
                                        w,
                                        num(o, c"offset".as_ptr().cast_mut())
                                            + (k as f64)
                                                * num(o, c"width".as_ptr().cast_mut())
                                                * 0.5f64,
                                        side,
                                    );
                                    if closer(at0, x, &raw mut r, q) {
                                        best = swap_handle(best, dim_open(o, side, k, 0.0f64));
                                    }
                                }
                                k += 1;
                            }
                        }
                        side += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle7: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle7;
                    }
                }
                {
                    let mut x: i32 = -1i32;
                    while x <= 1 {
                        {
                            let mut y: i32 = -1i32;
                            while y <= 1 {
                                if closer(at0, object_point(o, x as f64, y as f64), &raw mut r, q) {
                                    best = swap_handle(best, dim_object(o, x as f64, y as f64));
                                }
                                y += 1;
                            }
                        }
                        x += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle10: while i < count(shapes) {
            {
                let o: *mut Json = at(shapes, i);
                let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle10;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < count(pts) {
                        if closer(at0, xy(at(pts, j)), &raw mut r, q) {
                            best = swap_handle(best, dim_cad(o, j));
                        }
                        j += 1;
                    }
                }
                if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut()) as i32) != 0
                    && count(pts) == 3
                {
                    let mut c: V = zeroed::<V>();
                    let mut sweep: f64 = 0.0;
                    if (arc_geometry(
                        xy(at(pts, 0)),
                        xy(at(pts, 1)),
                        xy(at(pts, 2)),
                        &raw mut c,
                        &raw mut sweep,
                    ) as i32)
                        != 0
                        && (closer(at0, c, &raw mut r, q) as i32) != 0
                    {
                        best = swap_handle(best, dim_cad(o, 3));
                    }
                }
            }
            i += 1;
        }
    }
    if !best.is_null() {
        return best;
    }
    {
        let mut i: i32 = 0;
        'cycle12: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle12;
                    }
                }
                let c: V = closest(
                    at0,
                    pt(w, c"a".as_ptr().cast_mut()),
                    pt(w, c"b".as_ptr().cast_mut()),
                );
                if dist(c, at0) > radius + num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle12;
                    }
                }
                {
                    let mut side: i32 = -1i32;
                    while side <= 1 {
                        {
                            let x: V = add(
                                c,
                                mul(
                                    perp(unit(vec(w))),
                                    (side as f64)
                                        * num(w, c"thickness".as_ptr().cast_mut())
                                        * 0.5f64,
                                ),
                            );
                            if closer(at0, x, &raw mut r, q) {
                                best = swap_handle(best, dim_wall_face(w, x, side));
                            }
                        }
                        side += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return best;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct MeasureLine {
    pub a: V,
    pub u: V,
    pub len: f64,
    pub reach: f64,
    pub hits: DimHits,
}
unsafe fn within(line: *mut MeasureLine, q: V) -> bool {
    let t: f64 = dot(sub(q, (*line).a), (*line).u);
    return t >= (-0.5f64) && t <= (*line).len + 0.5f64;
}

unsafe fn across(line: *mut MeasureLine, q: V) -> f64 {
    return cross((*line).u, sub(q, (*line).a));
}

unsafe fn reaches(line: *mut MeasureLine, a: V, b: V) -> bool {
    let ta: f64 = across(line, a);
    let tb: f64 = across(line, b);
    return fmin(ta, tb) <= (*line).reach && fmax(ta, tb) >= (-(*line).reach);
}

unsafe fn locate_wall(
    line: *mut MeasureLine,
    w: *mut Json,
    opts: *mut Json,
    a: V,
    b: V,
    exterior: i32,
) {
    if !reaches(line, a, b) {
        return;
    }
    let wu: V = unit(vec(w));
    let normal: V = perp(wu);
    let da: f64 = dot(sub(a, pt(w, c"a".as_ptr().cast_mut())), wu);
    let db: f64 = dot(sub(b, pt(w, c"a".as_ptr().cast_mut())), wu);
    let from: f64 = fmin(da, db);
    let to: f64 = fmax(da, db);
    {
        let mut side: i32 = -1i32;
        'cycle1: while side <= 1 {
            {
                if side == 0 {
                    if exterior != 0 || !flag(opts, c"intCenters".as_ptr().cast_mut()) {
                        {
                            side += 1;
                            continue 'cycle1;
                        }
                    }
                } else {
                    let face: V = mul(normal, side as f64);
                    let primary: bool =
                        face.x < (-0.5f64) || (fabs(face.x) <= 0.5f64 && face.y > 0.0f64);
                    let key: *mut i8 = if exterior != 0 {
                        (if side == exterior {
                            c"extPrimary".as_ptr().cast_mut()
                        } else {
                            c"extSecondary".as_ptr().cast_mut()
                        })
                    } else {
                        (if (primary as i32) != 0 {
                            c"intPrimary".as_ptr().cast_mut()
                        } else {
                            c"intSecondary".as_ptr().cast_mut()
                        })
                    };
                    if !option(opts, key, true) {
                        {
                            side += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let base: V = face_point(w, 0.0f64, side);
                let t: f64 = clamp((-across(line, base)) / cross((*line).u, wu), from, to);
                let q: V = add(base, mul(wu, t));
                if within(line, q) {
                    dim_hit(
                        &raw mut (*line).hits,
                        q,
                        dim_wall_face(w, q, side),
                        side == 0,
                    );
                }
            }
            side += 1;
        }
    }
}

unsafe fn joint(walls: *mut Json, w: *mut Json, q: V) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let t: *mut Json = at(walls, i);
                if (w != t
                    && (is(
                        w,
                        c"levelId".as_ptr().cast_mut(),
                        text(t, c"levelId".as_ptr().cast_mut()),
                    ) as i32)
                        != 0
                    && dist(
                        q,
                        closest(
                            q,
                            pt(t, c"a".as_ptr().cast_mut()),
                            pt(t, c"b".as_ptr().cast_mut()),
                        ),
                    ) < 0.5f64)
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn locate_dims(
    p: *mut Json,
    level: *mut i8,
    faces: *mut Faces,
    a: V,
    b: V,
    opts: *mut Json,
    reach: f64,
) -> DimHits {
    let mut m: MeasureLine = MeasureLine {
        a: a,
        u: unit(sub(b, a)),
        len: dist(a, b),
        reach: reach,
        ..zeroed()
    };
    if m.len < 0.5f64 {
        return m.hits;
    }
    let tol: f64 = 0.035f64;
    let parallel: f64 = 1.0f64 - 0.035f64 * 0.035f64;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let objs: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let shapes: *mut Json = get(p, c"cadShapes".as_ptr().cast_mut());
    if !is(
        opts,
        c"walls".as_ptr().cast_mut(),
        c"none".as_ptr().cast_mut(),
    ) {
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
                    let wu: V = unit(vec(w));
                    let cos0: f64 = fabs(dot(wu, m.u));
                    if cos0 < tol {
                        let mut found: bool = false;
                        if !faces.is_null() {
                            {
                                let mut j: i32 = 0;
                                'cycle2: while j < (*faces).edges {
                                    {
                                        let st: Stretch = *(*faces).edge.offset(j as isize);
                                        if st.wall != w {
                                            {
                                                j += 1;
                                                continue 'cycle2;
                                            }
                                        }
                                        found = true;
                                        locate_wall(
                                            &raw mut m,
                                            w,
                                            opts,
                                            st.a,
                                            st.b,
                                            dim_exterior(st),
                                        );
                                    }
                                    j += 1;
                                }
                            }
                        }
                        if !found {
                            locate_wall(
                                &raw mut m,
                                w,
                                opts,
                                pt(w, c"a".as_ptr().cast_mut()),
                                pt(w, c"b".as_ptr().cast_mut()),
                                0,
                            );
                        }
                    } else if cos0 > parallel
                        && fabs(across(&raw mut m, pt(w, c"a".as_ptr().cast_mut())))
                            - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64
                            <= reach
                    {
                        let side: i32 =
                            if cross(wu, sub(a, pt(w, c"a".as_ptr().cast_mut()))) >= 0.0f64 {
                                1
                            } else {
                                (-1i32)
                            };
                        {
                            let mut j: i32 = 0;
                            'cycle3: while j < 2 {
                                {
                                    if joint(
                                        walls,
                                        w,
                                        pt(
                                            w,
                                            if j != 0 {
                                                c"b".as_ptr().cast_mut()
                                            } else {
                                                c"a".as_ptr().cast_mut()
                                            },
                                        ),
                                    ) {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    let q: V = end_point(walls, w, j, side);
                                    if within(&raw mut m, q) {
                                        dim_hit(
                                            &raw mut m.hits,
                                            q,
                                            dim_wall_end(w, j, side),
                                            false,
                                        );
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
    }
    if flag(opts, c"openings".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            'cycle4: while i < count(ops) {
                {
                    let o: *mut Json = at(ops, i);
                    let w: *mut Json = host(p, o);
                    if w.is_null()
                        || !is(w, c"levelId".as_ptr().cast_mut(), level)
                        || fabs(dot(unit(vec(w)), m.u)) < parallel
                    {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let h: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                    let sc: f64 = cross(unit(vec(w)), sub(a, pt(w, c"a".as_ptr().cast_mut())));
                    if fabs(across(&raw mut m, pt(w, c"a".as_ptr().cast_mut()))) - h > reach {
                        {
                            i += 1;
                            continue 'cycle4;
                        }
                    }
                    let side: i32 = if fabs(sc) <= h {
                        0
                    } else {
                        (if sc < 0.0f64 { (-1i32) } else { 1 })
                    };
                    {
                        let mut j: i32 = -2i32;
                        'cycle5: while j <= 2 {
                            {
                                let extra: f64 = (if abs(j) == 2 { 1 } else { 0 }) as f64;
                                let mark: i32 = (((j > 0) as i32) - ((j < 0) as i32));
                                if !flag(
                                    opts,
                                    if extra != 0.0 {
                                        c"openRough".as_ptr().cast_mut()
                                    } else {
                                        (if j != 0 {
                                            c"openSides".as_ptr().cast_mut()
                                        } else {
                                            c"openCenters".as_ptr().cast_mut()
                                        })
                                    },
                                ) {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                let q: V = face_point(
                                    w,
                                    num(o, c"offset".as_ptr().cast_mut())
                                        + (mark as f64)
                                            * (num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                                                + extra),
                                    side,
                                );
                                if within(&raw mut m, q) {
                                    dim_hit(
                                        &raw mut m.hits,
                                        q,
                                        dim_open(o, side, mark, extra),
                                        j == 0,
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
    if flag(opts, c"objects".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            'cycle6: while i < count(objs) {
                {
                    let o: *mut Json = at(objs, i);
                    if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    let x: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
                    let y: V = perp(x);
                    let c: V = xy(o);
                    let along_x: bool = fabs(dot(x, m.u)) > parallel;
                    let along_y: bool = fabs(dot(y, m.u)) > parallel;
                    let off: f64 = across(&raw mut m, c);
                    let hx: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                    let hy: f64 = num(o, c"depth".as_ptr().cast_mut()) * 0.5f64;
                    if fabs(off) - fabs(cross(m.u, x)) * hx - fabs(cross(m.u, y)) * hy > reach {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    if (flag(opts, c"objCenters".as_ptr().cast_mut()) as i32) != 0
                        && (within(&raw mut m, c) as i32) != 0
                    {
                        dim_hit(&raw mut m.hits, c, dim_object(o, 0.0f64, 0.0f64), true);
                    }
                    if !flag(opts, c"objSides".as_ptr().cast_mut()) || (!along_x && !along_y) {
                        {
                            i += 1;
                            continue 'cycle6;
                        }
                    }
                    let side: i32 = (if off > 0.0f64 { (-1i32) } else { 1 })
                        * (if cross(m.u, if (along_x as i32) != 0 { y } else { x }) >= 0.0f64 {
                            1
                        } else {
                            (-1i32)
                        });
                    {
                        let mut j: i32 = -1i32;
                        while j <= 1 {
                            {
                                let lx: i32 = (if (along_x as i32) != 0 { j } else { side })
                                    * (if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                                        (-1i32)
                                    } else {
                                        1
                                    });
                                let ly: i32 = if (along_x as i32) != 0 { side } else { j };
                                let q: V = object_point(o, lx as f64, ly as f64);
                                if within(&raw mut m, q) {
                                    dim_hit(
                                        &raw mut m.hits,
                                        q,
                                        dim_object(o, lx as f64, ly as f64),
                                        false,
                                    );
                                }
                            }
                            j += 2;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    if flag(opts, c"cad".as_ptr().cast_mut()) {
        {
            let mut i: i32 = 0;
            'cycle8: while i < count(shapes) {
                {
                    let o: *mut Json = at(shapes, i);
                    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
                    if !is(o, c"levelId".as_ptr().cast_mut(), level)
                        || (is(
                            o,
                            c"kind".as_ptr().cast_mut(),
                            c"circle".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        {
                            i += 1;
                            continue 'cycle8;
                        }
                    }
                    {
                        let mut k: i32 = 0;
                        'cycle9: while k < count(pts) {
                            {
                                let q: V = xy(at(pts, k));
                                if (is(o, c"kind".as_ptr().cast_mut(), c"arc".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                                    && k == 1
                                {
                                    {
                                        k += 1;
                                        continue 'cycle9;
                                    }
                                }
                                if ((flag(opts, c"cadEnds".as_ptr().cast_mut()) as i32) != 0
                                    && fabs(across(&raw mut m, q)) <= reach
                                    && (within(&raw mut m, q) as i32) != 0)
                                {
                                    dim_hit(&raw mut m.hits, q, dim_cad(o, k), false);
                                }
                                if !flag(opts, c"cadLines".as_ptr().cast_mut())
                                    || (is(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"arc".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0
                                    || (k == count(pts) - 1
                                        && !flag(o, c"closed".as_ptr().cast_mut()))
                                {
                                    {
                                        k += 1;
                                        continue 'cycle9;
                                    }
                                }
                                let j: i32 = (k + 1) % count(pts);
                                let r: V = xy(at(pts, j));
                                if dist(q, r) < 0.25f64
                                    || fabs(dot(m.u, unit(sub(r, q)))) > tol
                                    || !reaches(&raw mut m, q, r)
                                {
                                    {
                                        k += 1;
                                        continue 'cycle9;
                                    }
                                }
                                let first: bool =
                                    fabs(across(&raw mut m, q)) <= fabs(across(&raw mut m, r));
                                if within(&raw mut m, if (first as i32) != 0 { q } else { r }) {
                                    dim_hit(
                                        &raw mut m.hits,
                                        if (first as i32) != 0 { q } else { r },
                                        dim_cad(o, if (first as i32) != 0 { k } else { j }),
                                        false,
                                    );
                                }
                            }
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    dim_sort(&raw mut m.hits, a, m.u);
    return m.hits;
}

/* Resizing a measured run translates the far wall as a unit. Resolve all contacts
against the old positions, so shared corners are moved exactly once. */

#[no_mangle]
pub unsafe extern "C" fn resize_dimension(
    p: *mut Json,
    d: *mut Json,
    target: f64,
    apply: bool,
) -> bool {
    let anchors: *mut Json = get(d, c"anchors".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let level: *mut i8 = text(d, c"levelId".as_ptr().cast_mut());
    if dim_count(d) != 2 || count(anchors) != 2 || count(walls) > 8192 {
        return false;
    }
    let mut ends: [V; 2] = [zeroed::<V>(); 2];
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let a: *mut Json = at(anchors, k);
                let w: *mut Json = find_id(walls, text(a, c"w".as_ptr().cast_mut()));
                if w.is_null()
                    || !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || !is(a, c"k".as_ptr().cast_mut(), c"wend".as_ptr().cast_mut())
                {
                    return false;
                }
                let e: WallEnd = run_end(
                    walls,
                    w,
                    is(a, c"end".as_ptr().cast_mut(), c"b".as_ptr().cast_mut()) as i32,
                    clamp(num(a, c"side".as_ptr().cast_mut()), -1i32 as f64, 1.0f64) as i32,
                );
                (*(&raw mut ends as *mut V).offset(k as isize)) = pt(
                    e.w,
                    if e.end != 0 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                );
            }
            k += 1;
        }
    }
    let t: V = unit(sub(
        *(&raw mut ends as *mut V).offset(1isize),
        *(&raw mut ends as *mut V).offset(0isize),
    ));
    let u: V = dim_axis(d);
    let cosine: f64 = fabs(dot(t, u));
    let span: f64 = dist(
        *(&raw mut ends as *mut V).offset(0isize),
        *(&raw mut ends as *mut V).offset(1isize),
    );
    let value: f64 = fabs(dot(vec(d), u));
    if cosine < 0.99f64 || span < 1.0f64 || value < 1.0f64 {
        return false;
    }
    let side: f64 = cross(
        t,
        sub(
            pt(d, c"a".as_ptr().cast_mut()),
            *(&raw mut ends as *mut V).offset(0isize),
        ),
    );
    let mut covered: f64 = 0.0f64;
    {
        let mut pass: i32 = 0;
        while pass < count(walls) && covered < span - 0.5f64 {
            {
                let mut limit: f64 = covered;
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(walls) {
                        {
                            let w: *mut Json = at(walls, i);
                            if !is(w, c"levelId".as_ptr().cast_mut(), level)
                                || fabs(dot(unit(vec(w)), t)) < 0.9999f64
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = sub(
                                pt(w, c"a".as_ptr().cast_mut()),
                                *(&raw mut ends as *mut V).offset(0isize),
                            );
                            let b: V = sub(
                                pt(w, c"b".as_ptr().cast_mut()),
                                *(&raw mut ends as *mut V).offset(0isize),
                            );
                            if fabs(cross(a, t)) > 0.5f64 || fabs(cross(b, t)) > 0.5f64 {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if fmin(dot(a, t), dot(b, t)) <= covered + 0.5f64 {
                                limit = fmax(limit, fmax(dot(a, t), dot(b, t)));
                            }
                        }
                        i += 1;
                    }
                }
                if limit <= covered {
                    return false;
                }
                covered = limit;
            }
            pass += 1;
        }
    }
    if covered < span - 0.5f64 {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || fabs(dot(unit(vec(w)), t)) > 0.9999f64
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle5: while j < 2 {
                        {
                            let q: V = sub(
                                pt(
                                    w,
                                    if j != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                                *(&raw mut ends as *mut V).offset(0isize),
                            );
                            if fabs(cross(t, q)) > 0.5f64
                                || dot(t, q) <= 0.5f64
                                || dot(t, q) >= span - 0.5f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            if (fabs(side) < 0.01f64
                                || side
                                    * cross(
                                        t,
                                        sub(
                                            pt(
                                                w,
                                                if j != 0 {
                                                    c"a".as_ptr().cast_mut()
                                                } else {
                                                    c"b".as_ptr().cast_mut()
                                                },
                                            ),
                                            *(&raw mut ends as *mut V).offset(0isize),
                                        ),
                                    )
                                    > 0.0f64)
                            {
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
    if !apply {
        return true;
    }
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, target as f64) <= 0)
        || target <= 1.0f64
        || target > 1000000.0f64
        || span + (target - value) / cosine < 1.0f64)
    {
        return false;
    }
    let move_: V = mul(t, (target - value) / cosine);
    if length(move_) < 1e-07f64 {
        return true;
    }
    let moved: *mut i32 = (calloc(count(walls) as usize, size_of::<i32>()) as *mut i32);
    if moved.is_null() {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle6: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), level)
                    || fabs(dot(unit(vec(w)), t)) > 0.9999f64
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                if (dist(
                    *(&raw mut ends as *mut V).offset(1isize),
                    closest(
                        *(&raw mut ends as *mut V).offset(1isize),
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                    ),
                ) < 0.5f64)
                {
                    (*moved.offset(i as isize)) = 3;
                }
            }
            i += 1;
        }
    }
    {
        let mut pass: i32 = 0;
        'cycle7: while pass < count(walls) {
            {
                let mut more: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle8: while i < count(walls) {
                        {
                            let w: *mut Json = at(walls, i);
                            if (*moved.offset(i as isize)) != 0
                                || !is(w, c"levelId".as_ptr().cast_mut(), level)
                            {
                                {
                                    i += 1;
                                    continue 'cycle8;
                                }
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle9: while j < count(walls) {
                                    {
                                        let z: *mut Json = at(walls, j);
                                        if ((*moved.offset(j as isize)) != 3
                                            || fabs(dot(unit(vec(w)), unit(vec(z)))) < 0.9999f64)
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle9;
                                            }
                                        }
                                        if dist(
                                            pt(w, c"a".as_ptr().cast_mut()),
                                            closest(
                                                pt(w, c"a".as_ptr().cast_mut()),
                                                pt(z, c"a".as_ptr().cast_mut()),
                                                pt(z, c"b".as_ptr().cast_mut()),
                                            ),
                                        ) < 0.5f64
                                            || dist(
                                                pt(w, c"b".as_ptr().cast_mut()),
                                                closest(
                                                    pt(w, c"b".as_ptr().cast_mut()),
                                                    pt(z, c"a".as_ptr().cast_mut()),
                                                    pt(z, c"b".as_ptr().cast_mut()),
                                                ),
                                            ) < 0.5f64
                                        {
                                            (*moved.offset(i as isize)) = 3;
                                            more = true;
                                            break 'cycle9;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
                if !more {
                    break 'cycle7;
                }
            }
            pass += 1;
        }
    }
    let mut ok: bool = true;
    {
        let mut i: i32 = 0;
        'cycle10: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if (*moved.offset(i as isize)) == 3 || !is(w, c"levelId".as_ptr().cast_mut(), level)
                {
                    {
                        i += 1;
                        continue 'cycle10;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let q: V = pt(
                                w,
                                if j != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let mut join: bool =
                                (dist(q, *(&raw mut ends as *mut V).offset(1isize)) < 0.5f64);
                            if !join {
                                {
                                    let mut k: i32 = 0;
                                    'cycle12: while k < count(walls) {
                                        {
                                            if (*moved.offset(k as isize)) != 3 {
                                                {
                                                    k += 1;
                                                    continue 'cycle12;
                                                }
                                            }
                                            let z: *mut Json = at(walls, k);
                                            if dist(
                                                q,
                                                closest(
                                                    q,
                                                    pt(z, c"a".as_ptr().cast_mut()),
                                                    pt(z, c"b".as_ptr().cast_mut()),
                                                ),
                                            ) < 0.5f64
                                            {
                                                join = true;
                                                break 'cycle12;
                                            }
                                        }
                                        k += 1;
                                    }
                                }
                            }
                            if join {
                                *moved.offset(i as isize) |= 1 << j;
                            }
                        }
                        j += 1;
                    }
                }
                if (*moved.offset(i as isize)) == 0 || (*moved.offset(i as isize)) == 3 {
                    {
                        i += 1;
                        continue 'cycle10;
                    }
                }
                let after: V = add(
                    vec(w),
                    mul(
                        move_,
                        (if (*moved.offset(i as isize)) == 1 {
                            (-1i32)
                        } else {
                            1
                        }) as f64,
                    ),
                );
                if dot(after, unit(vec(w))) < 1.0f64 {
                    ok = false;
                }
                let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(ops) {
                        {
                            let o: *mut Json = at(ops, k);
                            if (is(o, c"wallId".as_ptr().cast_mut(), id(w)) as i32) != 0
                                && num(o, c"offset".as_ptr().cast_mut())
                                    + num(o, c"width".as_ptr().cast_mut()) * 0.5f64
                                    > length(after) + 0.01f64
                            {
                                ok = false;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if ok {
        {
            let mut i: i32 = 0;
            while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if ((*moved.offset(i as isize)) & 1) != 0 {
                        setpt(
                            w,
                            c"a".as_ptr().cast_mut(),
                            add(pt(w, c"a".as_ptr().cast_mut()), move_),
                        );
                    }
                    if ((*moved.offset(i as isize)) & 2) != 0 {
                        setpt(
                            w,
                            c"b".as_ptr().cast_mut(),
                            add(pt(w, c"b".as_ptr().cast_mut()), move_),
                        );
                    }
                }
                i += 1;
            }
        }
    }
    free(moved as *mut c_void);
    return ok;
}
