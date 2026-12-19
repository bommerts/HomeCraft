use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Corner {
    pub joint: V,
    pub p: V,
    pub a: V,
    pub b: V,
    pub na: V,
    pub nb: V,
    pub w1: *mut Json,
    pub w2: *mut Json,
    pub outside: bool,
    pub exterior: bool,
}
#[repr(C)]
#[derive(Copy, Clone, Default)]
struct Corners {
    pub a: *mut Corner,
    pub n: i32,
    pub cap: i32,
}
unsafe fn eligible(w: *mut Json) -> bool {
    return !w.is_null()
        && ((*text(w, c"kind".as_ptr().cast_mut())) == 0
            || (is(w, c"kind".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()) as i32) != 0
            || (is(
                w,
                c"kind".as_ptr().cast_mut(),
                c"foundation".as_ptr().cast_mut(),
            ) as i32)
                != 0);
}

unsafe fn intersect(a: V, u: V, b: V, v0: V, point0: *mut V) -> bool {
    let c: f64 = cross(u, v0);
    if fabs(c) < 1e-05f64 {
        return false;
    }
    (*point0) = add(a, mul(u, cross(sub(b, a), v0) / c));
    return true;
}

/* Each directed wall stretch starts a turn. Its next counterclockwise
neighbour gives one distinct corner, including joints within a whole wall. */

unsafe fn corners_in_range(f: *mut Faces, nearby: *mut V, radius: f64) -> Corners {
    let mut list: Corners = Corners::default();
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                if !eligible(e.wall) || dist(e.a, e.b) < 0.01f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut end: i32 = 0;
                    'cycle2: while end < 2 {
                        {
                            let p: V = if end != 0 { e.b } else { e.a };
                            if !nearby.is_null() && dist(*nearby, p) > radius {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            let u: V = unit(sub(if end != 0 { e.a } else { e.b }, p));
                            let mut v0: V = V::default();
                            let mut w: *mut Json = null_mut::<Json>();
                            let mut angle: f64 = 2.0f64 * 3.141592653589793f64;
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < (*f).edges {
                                    {
                                        if j == i {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let t: Stretch = *(*f).edge.offset(j as isize);
                                        let mut d: V = V::default();
                                        if dist(t.a, p) < 0.05f64 {
                                            d = unit(sub(t.b, p));
                                        } else if dist(t.b, p) < 0.05f64 {
                                            d = unit(sub(t.a, p));
                                        } else {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        if !eligible(t.wall) {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let mut a: f64 = atan2(cross(u, d), dot(u, d));
                                        if a <= 1e-07f64 {
                                            a += 2.0f64 * 3.141592653589793f64;
                                        }
                                        if a < angle {
                                            angle = a;
                                            v0 = d;
                                            w = t.wall;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            if w.is_null()
                                || w == e.wall
                                || angle < 3.141592653589793f64 / 18.0f64
                                || fabs(3.141592653589793f64 - angle)
                                    < 3.141592653589793f64 / 18.0f64
                            {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            let n1: V = perp(u);
                            let n2: V = mul(perp(v0), -1i32 as f64);
                            let mut pos: V = V::default();
                            let t1: f64 = num(e.wall, c"thickness".as_ptr().cast_mut());
                            let t2: f64 = num(w, c"thickness".as_ptr().cast_mut());
                            if !intersect(
                                add(p, mul(n1, t1 * 0.5f64)),
                                u,
                                add(p, mul(n2, t2 * 0.5f64)),
                                v0,
                                &raw mut pos,
                            ) || dist(pos, p) > 4.0f64 * fmax(t1, t2) + 1.0f64
                            {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            let exterior: bool =
                                room_at(f, add(pos, mul(unit(add(n1, n2)), 2.0f64))) < 0;
                            if list.n == list.cap {
                                list.cap = if list.cap != 0 { (list.cap * 2) } else { 16 };
                                list.a = (resize(
                                    list.a as *mut c_void,
                                    ((list.cap as usize) * size_of::<Corner>()),
                                ) as *mut Corner);
                            }
                            (*list.a.offset({
                                let old = list.n;
                                list.n += 1;
                                old
                            } as isize)) = Corner {
                                joint: p,
                                p: pos,
                                a: u,
                                b: v0,
                                na: n1,
                                nb: n2,
                                w1: e.wall,
                                w2: w,
                                outside: angle > 3.141592653589793f64,
                                exterior: exterior,
                            };
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return list;
}

unsafe fn corners(f: *mut Faces, joint: *mut V) -> Corners {
    return corners_in_range(f, joint, 1.0f64);
}

fn click_range() -> f64 {
    return fmax(18.0f64, 24.0f64 / fmax(1e-06f64, tool_zoom()));
}

unsafe fn corner_candidates(faces: *mut Faces, mut pos: V) -> Corners {
    let mut width: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*faces).edges {
            width = fmax(
                width,
                num(
                    (*(*faces).edge.offset(i as isize)).wall,
                    c"thickness".as_ptr().cast_mut(),
                ),
            );
            i += 1;
        }
    }
    return corners_in_range(faces, &raw mut pos, click_range() + 4.0f64 * width + 1.0f64);
}

unsafe fn side(w: *mut Json, normal: V) -> *mut i8 {
    return if dot(perp(vec(w)), normal) >= 0.0f64 {
        c"left".as_ptr().cast_mut()
    } else {
        c"right".as_ptr().cast_mut()
    };
}

fn is_end(w: PlanRef<'_>, q: V) -> bool {
    return fmin(dist(q, w.point(c"a")), dist(q, w.point(c"b"))) <= 1.0f64;
}

unsafe fn attach(o: *mut Json, c: Corner) {
    let first: bool = (is_end(PlanRef::from_raw(c.w1), c.joint) as i32) != 0
        || !is_end(PlanRef::from_raw(c.w2), c.joint);
    let w: *mut Json = if (first as i32) != 0 { c.w1 } else { c.w2 };
    setpt(
        o,
        c"at".as_ptr().cast_mut(),
        v(
            round(c.p.x * 1000.0f64) * 0.001f64,
            round(c.p.y * 1000.0f64) * 0.001f64,
        ),
    );
    setbool(o, c"exterior".as_ptr().cast_mut(), c.exterior);
    setstr(o, c"wallId".as_ptr().cast_mut(), id(w));
    setstr(
        o,
        c"end".as_ptr().cast_mut(),
        if dist(c.joint, pt(w, c"a".as_ptr().cast_mut()))
            <= dist(c.joint, pt(w, c"b".as_ptr().cast_mut()))
        {
            c"a".as_ptr().cast_mut()
        } else {
            c"b".as_ptr().cast_mut()
        },
    );
    setstr(
        o,
        c"side".as_ptr().cast_mut(),
        side(w, if (first as i32) != 0 { c.na } else { c.nb }),
    );
}

unsafe fn nearest(list: Corners, p: V, mut tolerance: f64) -> *mut Corner {
    let mut best: *mut Corner = null_mut::<Corner>();
    {
        let mut j: i32 = 0;
        'cycle1: while j < list.n {
            {
                let d: f64 = dist((*list.a.offset(j as isize)).p, p);
                if d > tolerance {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                best = list.a.offset(j as isize);
                tolerance = d;
            }
            j += 1;
        }
    }
    return best;
}

unsafe fn resolve(p: *mut Json, o: *mut Json, list: Corners) -> *mut Corner {
    let w: *mut Json = host(p, o);
    if !w.is_null()
        && (is(
            w,
            c"levelId".as_ptr().cast_mut(),
            text(o, c"levelId".as_ptr().cast_mut()),
        ) as i32)
            != 0
        && !get(o, c"end".as_ptr().cast_mut()).is_null()
        && !get(o, c"side".as_ptr().cast_mut()).is_null()
    {
        let joint: V = pt(w, text(o, c"end".as_ptr().cast_mut()));
        {
            let mut i: i32 = 0;
            'cycle1: while i < list.n {
                {
                    let c: *mut Corner = list.a.offset(i as isize);
                    if dist((*c).joint, joint) > 1.0f64 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (w == (*c).w1
                        && (is(o, c"side".as_ptr().cast_mut(), side(w, (*c).na)) as i32) != 0)
                        || (w == (*c).w2
                            && (is(o, c"side".as_ptr().cast_mut(), side(w, (*c).nb)) as i32) != 0)
                    {
                        return c;
                    }
                }
                i += 1;
            }
        }
    }
    return nearest(
        list,
        pt(o, c"at".as_ptr().cast_mut()),
        (if !w.is_null() { 6 } else { 24 }) as f64,
    );
}

unsafe fn defaults(p: *mut Json, quoin: bool) -> *mut Json {
    return get(
        settings(p),
        if (quoin as i32) != 0 {
            c"quoins".as_ptr().cast_mut()
        } else {
            c"cornerBoards".as_ptr().cast_mut()
        },
    );
}

unsafe fn measure(p: *mut Json, o: *mut Json, key: *mut i8, fallback: f64) -> f64 {
    return number(
        o,
        key,
        number(
            defaults(
                p,
                is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut()),
            ),
            key,
            fallback,
        ),
    );
}

unsafe fn section_points(c: Corner, a: f64, b: f64, t: f64, q: *mut V) -> bool {
    if a <= 0.0f64 || b <= 0.0f64 || t <= 0.0f64 {
        return false;
    }
    let mut miter: V = V::default();
    if !intersect(
        add(c.p, mul(c.na, t)),
        c.a,
        add(c.p, mul(c.nb, t)),
        c.b,
        &raw mut miter,
    ) || dist(c.p, miter) > t * 20.0f64
    {
        return false;
    }
    (*q.offset(0isize)) = add(c.p, mul(c.a, a));
    (*q.offset(1isize)) = c.p;
    (*q.offset(2isize)) = add(c.p, mul(c.b, b));
    (*q.offset(3isize)) = add(*q.offset(2isize), mul(c.nb, t));
    (*q.offset(4isize)) = miter;
    (*q.offset(5isize)) = add(*q.offset(0isize), mul(c.na, t));
    return true;
}

unsafe fn extents(
    p: *mut Json,
    level: *mut Json,
    o: *mut Json,
    c: Corner,
    lo: *mut f64,
    hi: *mut f64,
) {
    let a: f64 = wall_top(c.w1, dist(pt(c.w1, c"a".as_ptr().cast_mut()), c.joint));
    let b: f64 = wall_top(c.w2, dist(pt(c.w2, c"a".as_ptr().cast_mut()), c.joint));
    let platform: bool =
        (c.exterior as i32) != 0 && at(get(p, c"levels".as_ptr().cast_mut()), 0) != level;
    (*lo) = number(
        o,
        c"bottom".as_ptr().cast_mut(),
        if (platform as i32) != 0 {
            (-num(level, c"floorThickness".as_ptr().cast_mut()))
        } else {
            0.0f64
        },
    );
    (*hi) = number(o, c"top".as_ptr().cast_mut(), fmin(a, b));
}

unsafe fn remove_trim(p: *mut Json, o: *mut Json) {
    if p == plan() && (selected(o) as i32) != 0 {
        toggle_selection(o);
    }
    erase(p, o);
}

#[no_mangle]
pub unsafe extern "C" fn normalize_trim(p: *mut Json, migration: bool) {
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if (migration as i32) != 0 && !get(scene_library().data, c"trim".as_ptr().cast_mut()).is_null()
    {
        migrate_trim(
            PlanRef::from_raw(scene_library().data),
            PlanEdit::from_raw(p),
        );
    }
    if count(trim) == 0 {
        return;
    }
    {
        let mut j: i32 = count(trim) - 1;
        while j >= 0 {
            {
                let o: *mut Json = at(trim, j);
                if o.is_null()
                    || (*id(o)) == 0
                    || get(o, c"at".as_ptr().cast_mut()).is_null()
                    || find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null()
                {
                    if (*id(o)) != 0 {
                        remove_trim(p, o);
                    } else {
                        remove_at(trim, j);
                    }
                }
            }
            j -= 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let mut f: Faces = Faces::default();
                let mut list: Corners = Corners::default();
                let mut ready: bool = false;
                {
                    let mut j: i32 = count(trim) - 1;
                    'cycle3: while j >= 0 {
                        {
                            let o: *mut Json = at(trim, j);
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    j -= 1;
                                    continue 'cycle3;
                                }
                            }
                            if !ready {
                                f = detect(p, id(l));
                                list = corners(&raw mut f, null_mut::<V>());
                                ready = true;
                            }
                            if f.limited {
                                break 'cycle3;
                            }
                            let c: *mut Corner = resolve(p, o, list);
                            if !c.is_null() {
                                if !is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut())
                                {
                                    setstr(
                                        o,
                                        c"kind".as_ptr().cast_mut(),
                                        c"board".as_ptr().cast_mut(),
                                    );
                                }
                                attach(o, *c);
                            } else if !migration {
                                remove_trim(p, o);
                            }
                        }
                        j -= 1;
                    }
                }
                free(list.a as *mut c_void);
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn place_corner_trims(
    p: *mut Json,
    level: *mut Json,
    faces: *mut Faces,
    quoin: bool,
    pos: *mut V,
    last: *mut *mut Json,
) -> i32 {
    if !last.is_null() {
        (*last) = null_mut::<Json>();
    }
    let list: Corners = if !pos.is_null() {
        corner_candidates(faces, *pos)
    } else {
        corners(faces, null_mut::<V>())
    };
    let mut n: i32 = 0;
    let include_inner: bool = flag(defaults(p, quoin), c"insideCorners".as_ptr().cast_mut());
    let kind: *mut i8 = if (quoin as i32) != 0 {
        c"quoin".as_ptr().cast_mut()
    } else {
        c"board".as_ptr().cast_mut()
    };
    let target: *mut Corner = if !pos.is_null() {
        nearest(list, *pos, click_range())
    } else {
        null_mut::<Corner>()
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < list.n {
            {
                let c: *mut Corner = list.a.offset(i as isize);
                if (if !pos.is_null() {
                    ((target != c) as i32)
                } else {
                    ((!(*c).exterior || (!(*c).outside && !include_inner)) as i32)
                }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
                let mut found: *mut Json = null_mut::<Json>();
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(trim) {
                        {
                            let o: *mut Json = at(trim, j);
                            if ((is(o, c"levelId".as_ptr().cast_mut(), id(level)) as i32) != 0
                                && (is(o, c"kind".as_ptr().cast_mut(), kind) as i32) != 0
                                && dist(pt(o, c"at".as_ptr().cast_mut()), (*c).p) < 1.0f64)
                            {
                                found = o;
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                if found.is_null() {
                    found = create(p, c"cornerTrims".as_ptr().cast_mut(), id(level));
                    setstr(found, c"kind".as_ptr().cast_mut(), kind);
                    attach(found, *c);
                    n += 1;
                }
                if !last.is_null() {
                    (*last) = found;
                }
            }
            i += 1;
        }
    }
    free(list.a as *mut c_void);
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn corner_preview(pos: V, q: *mut V) -> bool {
    if !corner_tool() || (layer_locked(c"corner-trim".as_ptr().cast_mut()) as i32) != 0 {
        return false;
    }
    let list: Corners = corner_candidates(app().faces.as_ptr(), pos);
    let c: *mut Corner = nearest(list, pos, click_range());
    let quoin: bool = app().variant.get() == TRIM_QUOIN;
    let def: *mut Json = defaults(plan(), quoin);
    let width: f64 = number(
        def,
        c"width".as_ptr().cast_mut(),
        if (quoin as i32) != 0 { 12.0f64 } else { 3.5f64 },
    );
    let ok: bool = !c.is_null()
        && (section_points(
            *c,
            width,
            width,
            number(
                def,
                c"thickness".as_ptr().cast_mut(),
                if (quoin as i32) != 0 { 1.0f64 } else { 0.75f64 },
            ),
            q,
        ) as i32)
            != 0;
    free(list.a as *mut c_void);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn corner_outline(
    p: *mut Json,
    o: *mut Json,
    f: *mut Faces,
    q: *mut V,
) -> bool {
    let w: *mut Json = host(p, o);
    let mut joint: V = pt(w, text(o, c"end".as_ptr().cast_mut()));
    let list: Corners = corners(
        f,
        if !w.is_null() {
            (&raw mut joint)
        } else {
            null_mut::<V>()
        },
    );
    let c: *mut Corner = resolve(p, o, list);
    let width: f64 = measure(
        p,
        o,
        c"width".as_ptr().cast_mut(),
        if (is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut()) as i32) != 0 {
            12.0f64
        } else {
            3.5f64
        },
    );
    let ok: bool = !c.is_null()
        && (section_points(
            *c,
            width,
            width,
            measure(
                p,
                o,
                c"thickness".as_ptr().cast_mut(),
                if (is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut()) as i32) != 0 {
                    1.0f64
                } else {
                    0.75f64
                },
            ),
            q,
        ) as i32)
            != 0;
    free(list.a as *mut c_void);
    return ok;
}

unsafe fn board_model(
    s: *mut Scene,
    c: Corner,
    a: f64,
    b: f64,
    t: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    let mut q: [V; 6] = [V::default(); 6];
    if !section_points(c, a, b, t, &raw mut q as *mut V) {
        return;
    }
    let pts: *mut Json = node(ARRAY);
    {
        let mut k: i32 = 0;
        while k < 6 {
            push(pts, point(q[k as usize]));
            k += 1;
        }
    }
    solid_loop(s, pts, lo, hi, rgb, null_mut::<Json>());
    drop(pts);
}

#[no_mangle]
pub unsafe extern "C" fn corner_costs(
    p: *mut Json,
    level: *mut Json,
    f: *mut Faces,
    rows: *mut Json,
    scope: *mut Json,
) {
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    if count(trim) == 0 {
        return;
    }
    let list: Corners = corners(f, null_mut::<V>());
    let mut board: f64 = 0.0f64;
    let mut blocks: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(trim) {
            {
                let o: *mut Json = at(trim, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(level))
                    || (!scope.is_null()
                        && find_id(get(scope, c"refs".as_ptr().cast_mut()), id(o)).is_null())
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: *mut Corner = resolve(p, o, list);
                if c.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut lo: f64 = 0.0;
                let mut hi: f64 = 0.0;
                extents(p, level, o, *c, &raw mut lo, &raw mut hi);
                if hi - lo <= 0.25f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut()) {
                    let h: f64 = measure(p, o, c"blockHeight".as_ptr().cast_mut(), 8.0f64);
                    let gap: f64 = fmax(0.0f64, measure(p, o, c"gap".as_ptr().cast_mut(), 1.0f64));
                    if h > 0.01f64 {
                        blocks += clamp(
                            floor(((hi - lo) + gap + 1e-06f64) / (h + gap)),
                            0.0f64,
                            500.0f64,
                        );
                    }
                } else {
                    board += (hi - lo) / 6.0f64;
                }
            }
            i += 1;
        }
    }
    free(list.a as *mut c_void);
    let mut r: *mut Json = quantity(
        rows,
        c"Exterior Trim".as_ptr().cast_mut(),
        c"trim-corner-board".as_ptr().cast_mut(),
        c"Corner boards".as_ptr().cast_mut(),
        c"lf".as_ptr().cast_mut(),
        board * 1.1f64,
    );
    if !r.is_null() {
        setnum(r, c"unitCost".as_ptr().cast_mut(), 2.4f64);
    }
    r = quantity(
        rows,
        c"Exterior Trim".as_ptr().cast_mut(),
        c"trim-quoin".as_ptr().cast_mut(),
        c"Quoin blocks".as_ptr().cast_mut(),
        c"ea".as_ptr().cast_mut(),
        blocks,
    );
    if !r.is_null() {
        setnum(r, c"unitCost".as_ptr().cast_mut(), 18.0f64);
    }
}

#[no_mangle]
pub unsafe extern "C" fn corner_model(s: *mut Scene) {
    let p: *mut Json = (*s).plan;
    let l: *mut Json = (*s).level;
    let trim: *mut Json = get(p, c"cornerTrims".as_ptr().cast_mut());
    if count(trim) == 0 {
        return;
    }
    let list: Corners = corners((*s).faces, null_mut::<V>());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(trim) {
            {
                let o: *mut Json = at(trim, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                    || !object_visible(p, o, c"corner-trim".as_ptr().cast_mut(), true)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: *mut Corner = resolve(p, o, list);
                if c.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut lo: f64 = 0.0;
                let mut hi: f64 = 0.0;
                let z: f64 = num(l, c"elevation".as_ptr().cast_mut());
                extents(p, l, o, *c, &raw mut lo, &raw mut hi);
                if hi - lo <= 0.25f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let quoin: bool = is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut());
                let width: f64 = measure(
                    p,
                    o,
                    c"width".as_ptr().cast_mut(),
                    if (quoin as i32) != 0 { 12.0f64 } else { 3.5f64 },
                );
                let t: f64 = measure(
                    p,
                    o,
                    c"thickness".as_ptr().cast_mut(),
                    if (quoin as i32) != 0 { 1.0f64 } else { 0.75f64 },
                );
                let mut mat: *mut i8 = text(o, c"material".as_ptr().cast_mut());
                if (*mat) == 0 {
                    mat = if (quoin as i32) != 0 {
                        surface_default((*s).lib, p, (*c).w1, side((*c).w1, (*c).na))
                    } else {
                        c"trim-white".as_ptr().cast_mut()
                    };
                }
                let rgb: u32 = surface_finish(
                    s,
                    o,
                    c"trim".as_ptr().cast_mut(),
                    mat,
                    (if (quoin as i32) != 0 {
                        11971225
                    } else {
                        16381679
                    }) as u32,
                );
                if !quoin {
                    board_model(s, *c, width, width, t, z + lo, z + hi, rgb);
                } else {
                    let d: *mut Json = defaults(p, true);
                    let h: f64 = measure(p, o, c"blockHeight".as_ptr().cast_mut(), 8.0f64);
                    let gap: f64 = fmax(0.0f64, measure(p, o, c"gap".as_ptr().cast_mut(), 1.0f64));
                    let mut style: *mut i8 = text(o, c"style".as_ptr().cast_mut());
                    if (*style) == 0 {
                        style = text(d, c"style".as_ptr().cast_mut());
                    }
                    if (*style) == 0 {
                        style = c"staggered".as_ptr().cast_mut();
                    }
                    if h <= 0.01f64 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    {
                        let mut j: i32 = 0;
                        'cycle2: while j < 500 {
                            {
                                let y: f64 = lo + (j as f64) * (h + gap);
                                if y + h > hi + 1e-06f64 {
                                    break 'cycle2;
                                }
                                let odd: bool = (((j & 1) != 0) as i32)
                                    != (option(
                                        o,
                                        c"swap".as_ptr().cast_mut(),
                                        flag(d, c"swap".as_ptr().cast_mut()),
                                    ) as i32);
                                let mut a: f64 = width;
                                let mut b: f64 = width;
                                if strcmp(style, c"staggered".as_ptr().cast_mut()) == 0 {
                                    if odd {
                                        a *= 0.5f64;
                                    } else {
                                        b *= 0.5f64;
                                    }
                                } else if strcmp(style, c"mirrored".as_ptr().cast_mut()) == 0
                                    && (odd as i32) != 0
                                {
                                    a = {
                                        let value = width * 0.5f64;
                                        b = value;
                                        value
                                    };
                                }
                                board_model(s, *c, a, b, t, z + y, z + y + h, rgb);
                            }
                            j += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
    free(list.a as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn corner_specification(o: *mut Json) -> bool {
    if o.is_null() || !(strcmp(entity_group(plan(), o), c"cornerTrims".as_ptr().cast_mut()) == 0) {
        return false;
    }
    let quoin: bool = is(o, c"kind".as_ptr().cast_mut(), c"quoin".as_ptr().cast_mut());
    let p: *mut Json = plan();
    let l: *mut Json = floor_data();
    let materials: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let draft: *mut Json = copy(o);
    let def: *mut Json = copy(get(
        get(scene_library().data, c"trim".as_ptr().cast_mut()),
        if (quoin as i32) != 0 {
            c"quoin".as_ptr().cast_mut()
        } else {
            c"board".as_ptr().cast_mut()
        },
    ));
    merge_fields(def, defaults(p, quoin));
    let list: Corners = corners(app().faces.as_ptr(), null_mut::<V>());
    let c: *mut Corner = resolve(p, o, list);
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = num(l, c"height".as_ptr().cast_mut());
    if !c.is_null() {
        extents(p, l, o, *c, &raw mut lo, &raw mut hi);
    }
    free(list.a as *mut c_void);
    setbool(
        draft,
        c"autoTop".as_ptr().cast_mut(),
        get(o, c"top".as_ptr().cast_mut()).is_null(),
    );
    setbool(
        draft,
        c"autoBottom".as_ptr().cast_mut(),
        get(o, c"bottom".as_ptr().cast_mut()).is_null(),
    );
    let mut f: [Setting; 12] = [
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: if (quoin as i32) != 0 { 12.0f64 } else { 3.5f64 },
            min: 0.5f64,
            max: 96.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"thickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: if (quoin as i32) != 0 { 1.0f64 } else { 0.75f64 },
            min: 0.01f64,
            max: 24.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"autoTop".as_ptr().cast_mut(),
            label: wide_ptr!("Follow wall height"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"top".as_ptr().cast_mut(),
            label: wide_ptr!("Top"),
            type_: DISTANCE,
            initial: hi,
            min: -1200i32 as f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"autoBottom".as_ptr().cast_mut(),
            label: wide_ptr!("Follow floor"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom"),
            type_: DISTANCE,
            initial: lo,
            min: -1200i32 as f64,
            max: 2400.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Size and position"),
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
            page: wide_ptr!("Size and position"),
            path: c"reset".as_ptr().cast_mut(),
            label: wide_ptr!("Use plan defaults"),
            type_: CHECK_BOX,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"blockHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Block height"),
            type_: POSITIVE,
            initial: 8.0f64,
            min: 0.5f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"gap".as_ptr().cast_mut(),
            label: wide_ptr!("Spacing"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"style".as_ptr().cast_mut(),
            label: wide_ptr!("Style"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"uniform=Uniform|staggered=Staggered|mirrored=Mirrored"
                .as_ptr()
                .cast_mut(),
            ..Default::default()
        },
        Setting {
            page: wide_ptr!("Quoins"),
            path: c"swap".as_ptr().cast_mut(),
            label: wide_ptr!("Swap sides"),
            type_: CHECK_BOX,
            ..Default::default()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: if (quoin as i32) != 0 {
            wide_ptr!("Quoin Specification")
        } else {
            wide_ptr!("Corner Board Specification")
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (if (quoin as i32) != 0 {
            ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)
        } else {
            8
        }),
        defaults: def,
        ..Default::default()
    };
    if inspect_settings(&raw mut ui) {
        let reset: bool = flag(draft, c"reset".as_ptr().cast_mut());
        let top: bool = flag(draft, c"autoTop".as_ptr().cast_mut());
        let bottom: bool = flag(draft, c"autoBottom".as_ptr().cast_mut());
        unset(draft, c"reset".as_ptr().cast_mut());
        unset(draft, c"autoTop".as_ptr().cast_mut());
        unset(draft, c"autoBottom".as_ptr().cast_mut());
        if !top && get(draft, c"top".as_ptr().cast_mut()).is_null() {
            setnum(draft, c"top".as_ptr().cast_mut(), hi);
        }
        if !bottom && get(draft, c"bottom".as_ptr().cast_mut()).is_null() {
            setnum(draft, c"bottom".as_ptr().cast_mut(), lo);
        }
        if !reset
            && !top
            && !bottom
            && num(draft, c"top".as_ptr().cast_mut())
                <= num(draft, c"bottom".as_ptr().cast_mut()) + 0.25f64
        {
            notice(wide_ptr!("The top must be above the bottom."));
        } else {
            merge_fields(o, draft);
            if reset {
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
                        unset(o, f[i as usize].path);
                        i += 1;
                    }
                }
            }
            if top {
                unset(o, c"top".as_ptr().cast_mut());
            }
            if bottom {
                unset(o, c"bottom".as_ptr().cast_mut());
            }
            changed(true);
        }
    }
    drop(draft);
    release_finish_choices(materials);
    drop(def);
    return true;
}
