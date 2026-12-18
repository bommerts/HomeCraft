use crate::*;
unsafe fn rail_style(owner: *mut Json) -> *mut i8 {
    let mut s: *mut i8 = text(owner, c"railStyle".as_ptr().cast_mut());
    if (*s) == 0 {
        s = text(
            get(owner, c"railing".as_ptr().cast_mut()),
            c"style".as_ptr().cast_mut(),
        );
    }
    if (*s) == 0 {
        s = text(owner, c"railingStyle".as_ptr().cast_mut());
    }
    return if (*s as i32) != 0 {
        s
    } else {
        c"balusters".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn rail_post_width(o: *mut Json) -> f64 {
    let base: f64 = if (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        clamp(
            number(o, c"thickness".as_ptr().cast_mut(), 3.5f64),
            2.5f64,
            5.5f64,
        )
    } else {
        (if (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            2.0f64
        } else {
            3.5f64
        })
    };
    return clamp(
        number(o, c"newelWidth".as_ptr().cast_mut(), base),
        0.5f64,
        24.0f64,
    );
}

unsafe extern "C" fn run_order(lhs: *mut c_void, rhs: *mut c_void) -> i32 {
    let a: f64 = (*(lhs as *mut Range1)).lo;
    let b: f64 = (*(rhs as *mut Range1)).lo;
    return (((a > b) as i32) - ((a < b) as i32));
}

unsafe fn merge_spans(q: *mut Range1, n: i32) -> i32 {
    qsort(
        q as *mut c_void,
        n as usize,
        size_of::<Range1>(),
        run_order as *mut c_void,
    );
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                if (m != 0
                    && (*q.offset(i as isize)).lo <= (*q.offset((m - 1) as isize)).hi + 0.5f64)
                {
                    (*q.offset((m - 1) as isize)).hi =
                        fmax((*q.offset((m - 1) as isize)).hi, (*q.offset(i as isize)).hi);
                } else {
                    (*q.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *q.offset(i as isize);
                }
            }
            i += 1;
        }
    }
    return m;
}

unsafe fn covers(a: V, b: V, x: V, y: V, reach: f64, padding: f64, out: *mut Range1) -> bool {
    let u: V = unit(sub(b, a));
    if fabs(cross(unit(sub(y, x)), u)) > 0.05f64
        || fabs(cross(sub(x, a), u)) > reach
        || fabs(cross(sub(y, a), u)) > reach
    {
        return false;
    }
    let s: f64 = dot(sub(x, a), u);
    let t: f64 = dot(sub(y, a), u);
    (*out) = Range1 {
        lo: fmax(0.0f64, fmin(s, t) - padding),
        hi: fmin(dist(a, b), fmax(s, t) + padding),
    };
    return (*out).hi - (*out).lo > 0.01f64;
}

unsafe fn guarding_wall(w: *mut Json, level: *mut i8) -> bool {
    return (is(w, c"levelId".as_ptr().cast_mut(), level) as i32) != 0
        && num(w, c"thickness".as_ptr().cast_mut()) >= 2.5f64
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"divider".as_ptr().cast_mut(),
        )
        && !is(
            w,
            c"kind".as_ptr().cast_mut(),
            c"slab-footing".as_ptr().cast_mut(),
        );
}

unsafe fn wall_covers(
    p: *mut Json,
    level: *mut i8,
    a: V,
    b: V,
    cuts: *mut Range1,
    cap: i32,
    outward: V,
) -> i32 {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut n: i32 = 0;
    let dir: V = unit(sub(b, a));
    let well: bool = length(outward) < 1e-06f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !guarding_wall(w, level) || n >= cap {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let h: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                if well {
                    if covers(
                        a,
                        b,
                        pt(w, c"a".as_ptr().cast_mut()),
                        pt(w, c"b".as_ptr().cast_mut()),
                        h + 2.0f64,
                        h,
                        cuts.offset(n as isize),
                    ) {
                        n += 1;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = pt(w, c"a".as_ptr().cast_mut());
                let y: V = pt(w, c"b".as_ptr().cast_mut());
                if dist(x, y) < 1e-06f64
                    || fabs(cross(unit(sub(y, x)), dir)) > 0.02f64
                    || fabs(dot(sub(x, a), outward) - h) > 2.0f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: f64 = dot(sub(x, a), dir);
                let v0: f64 = dot(sub(y, a), dir);
                let r: Range1 = Range1 {
                    lo: fmax(0.0f64, fmin(u, v0)),
                    hi: fmin(dist(a, b), fmax(u, v0)),
                };
                if r.hi - r.lo > 0.5f64 {
                    (*cuts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = r;
                }
            }
            i += 1;
        }
    }
    return n;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Arrival {
    pub a: V,
    pub b: V,
    pub height: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Doors {
    pub e: [Arrival; 12],
    pub n: i32,
    pub center: V,
    pub size: f64,
    pub rotation: f64,
}
unsafe extern "C" fn spiral_exits(ctx: *mut c_void, t: *mut Tread) {
    let doors: *mut Doors = ctx as *mut Doors;
    if !(*t).landing {
        return;
    }
    {
        let mut i: i32 = 0;
        while (i < (*t).count
            && (*doors).n < ((size_of::<[Arrival; 12]>() / size_of::<Arrival>()) as i32) - 1)
        {
            {
                let a: V = *(*t).points.offset(i as isize);
                let b: V = *(*t).points.offset(((i + 1) % (*t).count) as isize);
                let u: V = rotate(sub(a, (*doors).center), -(*doors).rotation);
                let v0: V = rotate(sub(b, (*doors).center), -(*doors).rotation);
                if (fabs(u.x - v0.x) < 1e-06f64 && fabs(fabs(u.x) - (*doors).size) < 1e-06f64)
                    || (fabs(u.y - v0.y) < 1e-06f64 && fabs(fabs(u.y) - (*doors).size) < 1e-06f64)
                {
                    (*(&raw mut (*doors).e as *mut Arrival).offset({
                        let place = &raw mut (*doors).n;
                        let old = *place;
                        *place += 1;
                        old
                    }
                        as isize)) = Arrival {
                        a: a,
                        b: b,
                        height: (*t).top,
                    };
                }
            }
            i += 1;
        }
    }
}

unsafe fn passages(p: *mut Json, o: *mut Json) -> Doors {
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let mut d: Doors = Doors {
        center: xy(o),
        size: spiral_well_half(o),
        rotation: num(o, c"rotation".as_ptr().cast_mut()),
        ..zeroed()
    };
    let mut l: StairLayout = stair_layout(
        p,
        o,
        (if (spiral as i32) != 0 {
            (spiral_exits as *mut c_void)
        } else {
            null_mut::<c_void>()
        }),
        &raw mut d as *mut c_void,
    );
    if !spiral {
        (*(&raw mut d.e as *mut Arrival).offset({
            let place = &raw mut d.n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Arrival {
            a: *(&raw mut l.top as *mut V).offset(0isize),
            b: *(&raw mut l.top as *mut V).offset(1isize),
            height: l.base + l.rise,
        };
    }
    (*(&raw mut d.e as *mut Arrival).offset({
        let place = &raw mut d.n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Arrival {
        a: *(&raw mut l.bottom as *mut V).offset(0isize),
        b: *(&raw mut l.bottom as *mut V).offset(1isize),
        height: l.base,
    };
    return d;
}

unsafe fn arrival_cuts(
    p: *mut Json,
    a: V,
    b: V,
    z: f64,
    reach: f64,
    pad: f64,
    cuts: *mut Range1,
    cap: i32,
    guards: bool,
) -> i32 {
    let mut n: i32 = 0;
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(stairs) {
            {
                let o: *mut Json = at(stairs, i);
                if (is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    c"landing".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (!guards && !option(o, c"railOpenings".as_ptr().cast_mut(), true))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut d: Doors = passages(p, o);
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < d.n && n < cap {
                        {
                            let door: Arrival = *(&raw mut d.e as *mut Arrival).offset(k as isize);
                            if fabs(door.height - z) > 1.5f64 {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            if (covers(a, b, door.a, door.b, reach, pad, cuts.offset(n as isize))
                                as i32)
                                != 0
                                && ((guards as i32) != 0
                                    || (*cuts.offset(n as isize)).hi
                                        - (*cuts.offset(n as isize)).lo
                                        >= 6.0f64)
                            {
                                n += 1;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn rail_gaps(p: *mut Json, w: *mut Json, out: *mut Range1, cap: i32) -> i32 {
    let level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(w, c"levelId".as_ptr().cast_mut()),
    );
    if level.is_null() || out.is_null() || cap <= 0 || length(vec(w)) < 6.0f64 {
        return 0;
    }
    let n: i32 = arrival_cuts(
        p,
        pt(w, c"a".as_ptr().cast_mut()),
        pt(w, c"b".as_ptr().cast_mut()),
        num(level, c"elevation".as_ptr().cast_mut()),
        num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 3.0f64,
        0.0f64,
        out,
        cap,
        false,
    );
    return merge_spans(out, n);
}

#[no_mangle]
pub unsafe extern "C" fn rail_add(list: *mut RailList, mut r: RailRun) {
    let len: f64 = dist(r.a, r.b);
    if len < 0.05f64 || (*list).n >= 8192 {
        return;
    }
    if (*list).n == (*list).cap {
        (*list).cap = if (*list).cap != 0 {
            ((*list).cap * 2)
        } else {
            16
        };
        (*list).runs = (resize(
            (*list).runs as *mut c_void,
            (size_of::<RailRun>() * ((*list).cap as usize)),
        ) as *mut RailRun);
    }
    if r.style.is_null() {
        r.style = rail_style(r.owner);
    }
    let spacing: f64 = number(r.owner, c"newelSpacing".as_ptr().cast_mut(), 72.0f64);
    let pitch: f64 = clamp(
        number(r.owner, c"balusterSpacing".as_ptr().cast_mut(), 4.0f64),
        1.0f64,
        72.0f64,
    );
    if (r.wall as i32) != 0 || !option(r.owner, c"newels".as_ptr().cast_mut(), true) {
        r.start = {
            let value = false;
            r.end = value;
            value
        };
    }
    if (r.start as i32) != 0 || (r.end as i32) != 0 {
        if r.start {
            {
                let mut i: i32 = (*list).n - 1;
                'cycle1: while i >= 0 {
                    {
                        let t: RailRun = *(*list).runs.offset(i as isize);
                        if t.owner != r.owner {
                            break 'cycle1;
                        }
                        if (((t.end as i32) != 0
                            && dist(t.b, r.a) < 0.01f64
                            && fabs(t.zb - r.za) < 0.01f64)
                            || ((t.start as i32) != 0
                                && dist(t.a, r.a) < 0.01f64
                                && fabs(t.za - r.za) < 0.01f64))
                        {
                            r.start = false;
                            break 'cycle1;
                        }
                    }
                    i -= 1;
                }
            }
        }
        r.posts = (if spacing > 0.0f64 && r.step < 0.001f64 {
            (clamp(ceil(len / spacing - 1e-09f64) - 1.0f64, 0.0f64, 1024.0f64) as i32)
        } else {
            0
        });
    }
    if !r.wall
        && (strcmp(r.style, c"balusters".as_ptr().cast_mut()) == 0
            || strcmp(r.style, c"metal".as_ptr().cast_mut()) == 0)
    {
        if r.step > 0.001f64 {
            r.pickets = clamp(
                round(
                    (fabs(r.zb - r.za) / r.step)
                        * number(r.owner, c"balustersPerTread".as_ptr().cast_mut(), 2.0f64),
                ),
                1.0f64,
                4096.0f64,
            ) as i32;
        } else {
            r.pickets = clamp(ceil(len / pitch - 1e-09f64) - 1.0f64, 0.0f64, 4096.0f64) as i32;
        }
    }
    (*(*list).runs.offset({
        let place = &raw mut (*list).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = r;
}

unsafe fn rails_below(p: *mut Json, index: i32, openings: bool, rails: *mut RailList) {
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let lower: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index - 1);
    if lower.is_null() {
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(stairs) {
            {
                let s: *mut Json = at(stairs, i);
                if is(
                    s,
                    c"type".as_ptr().cast_mut(),
                    c"landing".as_ptr().cast_mut(),
                ) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (if (openings as i32) != 0 {
                    (through_floor(p, s, index) as i32)
                } else {
                    (is(s, c"levelId".as_ptr().cast_mut(), id(lower)) as i32)
                }) != 0
                {
                    stair_rails(p, s, rails);
                }
            }
            i += 1;
        }
    }
}

unsafe fn rail_top_at(r: RailRun, q: V) -> f64 {
    let d: V = sub(r.b, r.a);
    let t: f64 = clamp(
        dot(sub(q, r.a), d) / fmax(1e-06f64, dot(d, d)),
        0.0f64,
        1.0f64,
    );
    return r.za + (r.zb - r.za) * t + r.height;
}

/* A loft guard above a stair follows the handrail. Keep the upper rail level
and shorten the infill where the flight rises above the loft floor. */

unsafe fn follow_flight(r: *mut RailRun, lower: *mut RailList, offset: f64) {
    let len: f64 = dist((*r).a, (*r).b);
    let mut best: f64 = 1.0f64;
    let u: V = unit(sub((*r).b, (*r).a));
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*lower).n {
            {
                let f: RailRun = *(*lower).runs.offset(i as isize);
                if (f.wall as i32) != 0 || fabs(cross(unit(sub(f.b, f.a)), u)) > 0.02f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let distance: f64 = fabs(cross(sub(f.a, (*r).a), u));
                if fabs(distance - offset)
                    > 0.8f64 + fabs(num(f.owner, c"railOffset".as_ptr().cast_mut()))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: f64 = dot(sub(f.a, (*r).a), u);
                let y: f64 = dot(sub(f.b, (*r).a), u);
                let span: f64 = fmin(len, fmax(x, y)) - fmax(0.0f64, fmin(x, y));
                if span <= best || span < len * 0.45f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                best = span;
                (*r).lower_a = rail_top_at(f, (*r).a);
                (*r).lower_b = rail_top_at(f, (*r).b);
                (*r).follows = fmax((*r).lower_a, (*r).lower_b) > (*r).za;
            }
            i += 1;
        }
    }
    if (*r).follows {
        if (*r).lower_a >= (*r).za + 1.0f64 {
            (*r).start = false;
        }
        if (*r).lower_b >= (*r).zb + 1.0f64 {
            (*r).end = false;
        }
    }
}

unsafe fn owns_newel(walls: *mut Json, w: *mut Json, q: V) -> bool {
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let o: *mut Json = at(walls, i);
                if o == w
                    || !is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    )
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                    || strcmp(id(o), id(w)) >= 0
                    || !option(o, c"newels".as_ptr().cast_mut(), true)
                    || strcmp(rail_style(o), c"solid".as_ptr().cast_mut()) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if dist(
                    q,
                    closest(
                        q,
                        pt(o, c"a".as_ptr().cast_mut()),
                        pt(o, c"b".as_ptr().cast_mut()),
                    ),
                ) < 0.05f64
                {
                    return false;
                }
            }
            i += 1;
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn railing_runs(p: *mut Json, w: *mut Json, out: *mut RailList) {
    let level: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(w, c"levelId".as_ptr().cast_mut()),
    );
    let mut lower: RailList = zeroed::<RailList>();
    {
        let mut i: i32 = 0;
        while i < count(get(p, c"levels".as_ptr().cast_mut())) {
            if level == at(get(p, c"levels".as_ptr().cast_mut()), i) {
                rails_below(p, i, false, &raw mut lower);
            }
            i += 1;
        }
    }
    let z: f64 = num(level, c"elevation".as_ptr().cast_mut());
    let mut gaps: [Range1; 256] = [zeroed::<Range1>(); 256];
    let n: i32 = rail_gaps(
        p,
        w,
        &raw mut gaps as *mut Range1,
        ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
    );
    let len: f64 = length(vec(w));
    let mut lo: f64 = 0.0f64;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut cuts: [f64; 514] = [0.0; 514];
    let mut k: i32 = 0;
    (*(&raw mut cuts as *mut f64).offset({
        let place = &raw mut k;
        let old = *place;
        *place += 1;
        old
    } as isize)) = 0.0f64;
    (*(&raw mut cuts as *mut f64).offset({
        let place = &raw mut k;
        let old = *place;
        *place += 1;
        old
    } as isize)) = len;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if other == w || !is(other, c"levelId".as_ptr().cast_mut(), id(level)) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let point0: V = pt(
                                other,
                                if j != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            let x: f64 =
                                dot(sub(point0, pt(w, c"a".as_ptr().cast_mut())), unit(vec(w)));
                            if (x > 1.0f64
                                && x < len - 1.0f64
                                && dist(point0, along(w, x)) < 0.05f64
                                && k < ((size_of::<[f64; 514]>() / size_of::<f64>()) as i32))
                            {
                                (*(&raw mut cuts as *mut f64).offset({
                                    let place = &raw mut k;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = x;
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
        let mut i: i32 = 1;
        while i < k {
            {
                let x: f64 = *(&raw mut cuts as *mut f64).offset(i as isize);
                let mut j: i32 = i;
                while (j > 0 && x < (*(&raw mut cuts as *mut f64).offset((j - 1) as isize))) {
                    (*(&raw mut cuts as *mut f64).offset(j as isize)) =
                        *(&raw mut cuts as *mut f64).offset((j - 1) as isize);
                    j -= 1;
                }
                (*(&raw mut cuts as *mut f64).offset(j as isize)) = x;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                let hi: f64 = (if i < n {
                    (*(&raw mut gaps as *mut Range1).offset(i as isize)).lo
                } else {
                    len
                });
                {
                    let mut t: i32 = 1;
                    'cycle7: while t < k {
                        {
                            let a: f64 =
                                fmax(lo, *(&raw mut cuts as *mut f64).offset((t - 1) as isize));
                            let b: f64 = fmin(hi, *(&raw mut cuts as *mut f64).offset(t as isize));
                            if b - a < 0.01f64 {
                                {
                                    t += 1;
                                    continue 'cycle7;
                                }
                            }
                            let run0: RailRun = RailRun {
                                a: along(w, a),
                                b: along(w, b),
                                za: z,
                                zb: z,
                                height: number(w, c"height".as_ptr().cast_mut(), 36.0f64),
                                owner: w,
                                start: true,
                                end: true,
                                ..zeroed()
                            };
                            let prev: i32 = (*out).n;
                            rail_add(out, run0);
                            if prev < (*out).n {
                                let part: *mut RailRun = (*out).runs.offset(prev as isize);
                                if ((*part).start as i32) != 0 && !owns_newel(walls, w, (*part).a) {
                                    (*part).start = false;
                                }
                                if ((*part).end as i32) != 0 && !owns_newel(walls, w, (*part).b) {
                                    (*part).end = false;
                                }
                                follow_flight(
                                    part,
                                    &raw mut lower,
                                    num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.75f64,
                                );
                            }
                        }
                        t += 1;
                    }
                }
                if i < n {
                    lo = (*(&raw mut gaps as *mut Range1).offset(i as isize)).hi;
                }
            }
            i += 1;
        }
    }
    free(lower.runs as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairSides {
    pub p: *mut Json,
    pub o: *mut Json,
    pub out: *mut RailList,
    pub landings: i32,
    pub start: [V; 2],
    pub z0: f64,
}
unsafe fn rail_section(
    sides: *mut StairSides,
    a: V,
    b: V,
    inward: V,
    za: f64,
    zb: f64,
    step: f64,
    side: i32,
    section: *mut i8,
    first: bool,
    last: bool,
) {
    let len: f64 = dist(a, b);
    if len < 0.1f64 {
        return;
    }
    let o: *mut Json = (*sides).o;
    let p: *mut Json = (*sides).p;
    let landing: bool = side < 0;
    let mut key: [i8; 64] = [0; 64];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 64]>(),
        c"%s%s".as_ptr().cast_mut(),
        if (landing as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            (if side != 0 {
                c"right:".as_ptr().cast_mut()
            } else {
                c"left:".as_ptr().cast_mut()
            })
        },
        section,
    );
    let mode: *mut i8 = text(
        get(o, c"railEdges".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    );
    let force: bool = strcmp(mode, c"on".as_ptr().cast_mut()) == 0;
    let wall: bool = !landing
        && fabs(zb - za) > 0.01f64
        && (flag(
            o,
            if side != 0 {
                c"wallRailRight".as_ptr().cast_mut()
            } else {
                c"wallRailLeft".as_ptr().cast_mut()
            },
        ) as i32)
            != 0;
    let mut enabled: bool = (if (landing as i32) != 0 {
        (((flag(o, c"railLeft".as_ptr().cast_mut()) as i32) != 0
            || (flag(o, c"railRight".as_ptr().cast_mut()) as i32) != 0) as i32)
    } else {
        (option(
            o,
            if side != 0 {
                c"railRight".as_ptr().cast_mut()
            } else {
                c"railLeft".as_ptr().cast_mut()
            },
            true,
        ) as i32)
    }) != 0;
    if strcmp(mode, c"off".as_ptr().cast_mut()) == 0 {
        enabled = false;
    }
    if !force && !enabled && !wall {
        return;
    }
    let mut cuts: [Range1; 256] = [zeroed::<Range1>(); 256];
    let mut n: i32 = 0;
    if !force {
        n = wall_covers(
            p,
            text(o, c"levelId".as_ptr().cast_mut()),
            a,
            b,
            &raw mut cuts as *mut Range1,
            ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
            mul(unit(inward), -1i32 as f64),
        );
        if landing {
            n += arrival_cuts(
                p,
                a,
                b,
                za,
                3.0f64,
                0.0f64,
                (&raw mut cuts as *mut Range1).offset(n as isize),
                (((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32) - n),
                true,
            );
        }
        n = merge_spans(&raw mut cuts as *mut Range1, n);
    }
    let dir: V = unit(sub(b, a));
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                {
                    let mut cover: i32 = 0;
                    'cycle2: while cover < 2 {
                        {
                            if (if cover != 0 {
                                ((!wall || i == n) as i32)
                            } else {
                                ((!enabled && !force) as i32)
                            }) != 0
                            {
                                {
                                    cover += 1;
                                    continue 'cycle2;
                                }
                            }
                            let lo: f64 = if cover != 0 {
                                (*(&raw mut cuts as *mut Range1).offset(i as isize)).lo
                            } else {
                                (if i != 0 {
                                    (*(&raw mut cuts as *mut Range1).offset((i - 1) as isize)).hi
                                } else {
                                    0.0f64
                                })
                            };
                            let hi: f64 = (if cover != 0 {
                                (*(&raw mut cuts as *mut Range1).offset(i as isize)).hi
                            } else {
                                (if i < n {
                                    (*(&raw mut cuts as *mut Range1).offset(i as isize)).lo
                                } else {
                                    len
                                })
                            });
                            if hi - lo < 0.1f64
                                || (!force && (cover != 0 || n != 0) && hi - lo < 6.0f64)
                            {
                                {
                                    cover += 1;
                                    continue 'cycle2;
                                }
                            }
                            let offset: f64 = if cover != 0 {
                                2.75f64
                            } else {
                                (1.75f64 + num(o, c"railOffset".as_ptr().cast_mut()))
                            };
                            let origin: V = add(a, mul(unit(inward), offset));
                            let part: RailRun = RailRun {
                                a: add(origin, mul(dir, lo)),
                                b: add(origin, mul(dir, hi)),
                                za: za + ((zb - za) * lo) / len,
                                zb: za + ((zb - za) * hi) / len,
                                height: number(
                                    o,
                                    if fabs(za - zb) < 0.01f64 {
                                        c"landingRailHeight".as_ptr().cast_mut()
                                    } else {
                                        c"railHeight".as_ptr().cast_mut()
                                    },
                                    36.0f64,
                                ),
                                step: step,
                                owner: o,
                                start: (first as i32) != 0 || lo > 0.01f64,
                                end: ((last as i32) != 0 || hi < len - 0.01f64),
                                wall: cover != 0,
                                ..zeroed()
                            };
                            rail_add((*sides).out, part);
                        }
                        cover += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn stair_sides(ctx: *mut c_void, t: *mut Tread) {
    let st: *mut StairSides = ctx as *mut StairSides;
    let o: *mut Json = (*st).o;
    let left: bool = is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut());
    let q: *mut V = (*t).points;
    if (*t).landing {
        if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ) {
            return;
        }
        if is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) {
            {
                let mut i: i32 = 0;
                while i < 4 {
                    {
                        let a: V = *q.offset(i as isize);
                        let b: V = *q.offset(((i + 1) % 4) as isize);
                        let mut name: [i8; 32] = [0; 32];
                        snprintf(
                            &raw mut name as *mut i8,
                            size_of::<[i8; 32]>(),
                            c"edge:%d".as_ptr().cast_mut(),
                            i,
                        );
                        rail_section(
                            st,
                            a,
                            b,
                            sub(xy(o), mul(add(a, b), 0.5f64)),
                            (*t).top,
                            (*t).top,
                            0.0f64,
                            -1i32,
                            &raw mut name as *mut i8,
                            true,
                            true,
                        );
                    }
                    i += 1;
                }
            }
            return;
        }
        let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
        let split: bool =
            (u as i32) != 0 && (flag(o, c"splitLanding".as_ptr().cast_mut()) as i32) != 0;
        let second: bool = {
            let place = &raw mut (*st).landings;
            let old = *place;
            *place += 1;
            old
        } > 0;
        let across: V = unit(sub(*q.offset(1isize), *q.offset(0isize)));
        let up: V = unit(sub(*q.offset(3isize), *q.offset(0isize)));
        let z: f64 = (*t).top;
        let gap: f64 = number(o, c"gap".as_ptr().cast_mut(), 4.0f64);
        let width: f64 = num(o, c"width".as_ptr().cast_mut());
        let side: i32 = if (left as i32) != 0 { 1 } else { 0 };
        if !second {
            rail_section(
                st,
                *q.offset(0isize),
                *q.offset(3isize),
                across,
                z,
                z,
                0.0f64,
                side,
                c"land-side".as_ptr().cast_mut(),
                true,
                true,
            );
        }
        rail_section(
            st,
            *q.offset(3isize),
            *q.offset(2isize),
            mul(up, -1i32 as f64),
            z,
            z,
            0.0f64,
            side,
            c"land-back".as_ptr().cast_mut(),
            true,
            true,
        );
        if !u {
            return;
        }
        if !split || (second as i32) != 0 {
            rail_section(
                st,
                *q.offset(2isize),
                *q.offset(1isize),
                mul(across, -1i32 as f64),
                z,
                z,
                0.0f64,
                side,
                c"land-far".as_ptr().cast_mut(),
                true,
                true,
            );
        }
        if gap > 0.5f64 {
            let start: V = if (second as i32) != 0 {
                (*q.offset(0isize))
            } else {
                add(*q.offset(0isize), mul(across, width))
            };
            rail_section(
                st,
                start,
                add(
                    start,
                    mul(
                        across,
                        if (split as i32) != 0 {
                            (gap * 0.5f64)
                        } else {
                            gap
                        },
                    ),
                ),
                up,
                z,
                z,
                0.0f64,
                1 - side,
                c"gap".as_ptr().cast_mut(),
                true,
                true,
            );
        }
        return;
    }
    if (*t).flight != 0 || ((*t).ramp as i32) != 0 {
        if ((*t).first_step as i32) != 0 || ((*t).ramp as i32) != 0 {
            (*(&raw mut (*st).start as *mut V).offset(0isize)) =
                *(&raw mut (*t).front as *mut V).offset(0isize);
            (*(&raw mut (*st).start as *mut V).offset(1isize)) =
                *(&raw mut (*t).front as *mut V).offset(1isize);
            (*st).z0 = (*t).top
                - (if ((*t).ramp as i32) != 0 {
                    (*t).step
                } else {
                    0.0f64
                });
        }
        if !(*t).last_step && !(*t).ramp {
            return;
        }
        {
            let mut side: i32 = 0;
            while side < 2 {
                rail_section(
                    st,
                    *(&raw mut (*st).start as *mut V).offset(side as isize),
                    *(&raw mut (*t).back as *mut V).offset(side as isize),
                    sub(
                        *(&raw mut (*t).front as *mut V).offset((1 - side) as isize),
                        *(&raw mut (*t).front as *mut V).offset(side as isize),
                    ),
                    (*st).z0,
                    (*t).top
                        + (if ((*t).ramp as i32) != 0 {
                            0.0f64
                        } else {
                            (*t).step
                        }),
                    if ((*t).ramp as i32) != 0 {
                        0.0f64
                    } else {
                        (*t).step
                    },
                    side,
                    if (*t).flight == 2 {
                        c"f2".as_ptr().cast_mut()
                    } else {
                        c"f1".as_ptr().cast_mut()
                    },
                    true,
                    true,
                );
                side += 1;
            }
        }
        return;
    }
    if is(
        o,
        c"type".as_ptr().cast_mut(),
        c"winder".as_ptr().cast_mut(),
    ) {
        let pivot: V = *q.offset(0isize);
        let step: f64 = (*t).step / (((*t).count - 2) as f64);
        {
            let mut i: i32 = 1;
            while i < (*t).count - 1 {
                {
                    let a: V = *q.offset(i as isize);
                    let b: V = *q.offset((i + 1) as isize);
                    let mut inward: V = perp(unit(sub(b, a)));
                    if dot(inward, sub(pivot, a)) < 0.0f64 {
                        inward = mul(inward, -1i32 as f64);
                    }
                    rail_section(
                        st,
                        a,
                        b,
                        inward,
                        (*t).top + ((i - 1) as f64) * step,
                        (*t).top + (i as f64) * step,
                        (*t).step,
                        if (left as i32) != 0 { 1 } else { 0 },
                        c"winders".as_ptr().cast_mut(),
                        i == 1,
                        i == (*t).count - 2,
                    );
                }
                i += 1;
            }
        }
        return;
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < 2 {
            {
                if (is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    c"spiral".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && i != (if (left as i32) != 0 { 1 } else { 0 })
                {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let a: V = *(&raw mut (*t).front as *mut V).offset(i as isize);
                let b: V = *(&raw mut (*t).back as *mut V).offset(i as isize);
                let mid: V = mul(add(a, b), 0.5f64);
                let mut inside0: V = sub(xy(o), mid);
                if i != (if (left as i32) != 0 { 1 } else { 0 }) {
                    inside0 = mul(inside0, -1i32 as f64);
                }
                rail_section(
                    st,
                    a,
                    b,
                    inside0,
                    (*t).top,
                    (*t).top + (*t).step,
                    (*t).step,
                    i,
                    c"arc".as_ptr().cast_mut(),
                    (*t).index == 0,
                    (*t).last,
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn stair_rails(p: *mut Json, o: *mut Json, out: *mut RailList) {
    let mut sides: StairSides = StairSides {
        p: p,
        o: o,
        out: out,
        ..zeroed()
    };
    stair_layout(
        p,
        o,
        stair_sides as *mut c_void,
        &raw mut sides as *mut c_void,
    );
}

unsafe fn floor_there(p: *mut Json, f: *mut Faces, test: V) -> bool {
    if f.is_null() {
        return true;
    }
    let i: i32 = room_at(f, test);
    return i >= 0
        && !(strcmp(
            room_kind(app.lib, p, (*(*f).room.offset(i as isize)).tag),
            c"open-below".as_ptr().cast_mut(),
        ) == 0);
}

unsafe fn guard_owner(p: *mut Json, sources: *mut Json, ring: *mut Json) -> *mut Json {
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let mut owner: *mut Json = null_mut::<Json>();
    let mut best: f64 = 0.0f64;
    let mut area: f64 = 0.0f64;
    let mut nearest: f64 = f64::INFINITY;
    let mut previous: i32 = -1i32;
    let q: V = xy(at(ring, 0));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(sources) {
            {
                let item: *mut Json = at(sources, i);
                let k: i32 = num(item, c"index".as_ptr().cast_mut()) as i32;
                if previous != k {
                    area = 0.0f64;
                }
                previous = k;
                let d: f64 = dist(q, xy(item));
                if best == 0.0 && d < nearest {
                    nearest = d;
                    owner = at(stairs, k);
                }
                if !in_outline(ring, xy(item)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                area += num(item, c"area".as_ptr().cast_mut());
                if area > best {
                    best = area;
                    owner = at(stairs, k);
                }
            }
            i += 1;
        }
    }
    return owner;
}

unsafe fn floor_limit(
    p: *mut Json,
    f: *mut Faces,
    start: V,
    axis: V,
    mut yes: f64,
    mut no: f64,
) -> f64 {
    {
        let mut i: i32 = 0;
        while i < 28 {
            {
                let mid: f64 = (yes + no) * 0.5f64;
                if floor_there(p, f, add(start, mul(axis, mid))) {
                    yes = mid;
                } else {
                    no = mid;
                }
            }
            i += 1;
        }
    }
    return yes;
}

unsafe fn guard_spans(
    p: *mut Json,
    o: *mut Json,
    floor0: *mut Faces,
    lower: *mut RailList,
    out: *mut RailList,
    a: V,
    axis: V,
    normal: V,
    len: f64,
    lo: f64,
    hi: f64,
    start: V,
    end: V,
    z: f64,
) {
    if hi - lo < 2.0f64 {
        return;
    }
    let steps: i32 = if !floor0.is_null() {
        (clamp(ceil((hi - lo) / 2.0f64), 1.0f64, 8192.0f64) as i32)
    } else {
        1
    };
    let mut first: i32 = -1i32;
    {
        let mut i: i32 = 0;
        'cycle1: while i <= steps {
            {
                let mid: V = add(
                    a,
                    mul(
                        axis,
                        lo + ((hi - lo) * ((i as f64) + 0.5f64)) / (steps as f64),
                    ),
                );
                if (i < steps
                    && (floor_there(p, floor0, sub(mid, mul(normal, 4.0f64))) as i32) != 0)
                {
                    if first < 0 {
                        first = i;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if first < 0 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut left: f64 = lo + ((hi - lo) * (first as f64)) / (steps as f64);
                let mut right: f64 = lo + ((hi - lo) * (i as f64)) / (steps as f64);
                let radius: f64 = ((hi - lo) / (steps as f64)) * 0.5f64;
                let outside: V = sub(a, mul(normal, 4.0f64));
                if first != 0 {
                    left = floor_limit(p, floor0, outside, axis, left + radius, left - radius);
                }
                if i < steps {
                    right = floor_limit(p, floor0, outside, axis, right - radius, right + radius);
                }
                first = -1i32;
                if right - left < 2.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = if left < 0.01f64 {
                    start
                } else {
                    add(add(a, mul(axis, left)), mul(normal, 1.75f64))
                };
                let y: V = if right > len - 0.01f64 {
                    end
                } else {
                    add(add(a, mul(axis, right)), mul(normal, 1.75f64))
                };
                let mut r: RailRun = RailRun {
                    a: x,
                    b: y,
                    za: z,
                    zb: z,
                    height: number(
                        o,
                        c"landingRailHeight".as_ptr().cast_mut(),
                        number(o, c"railHeight".as_ptr().cast_mut(), 36.0f64),
                    ),
                    owner: o,
                    start: true,
                    end: true,
                    guard: true,
                    ..zeroed()
                };
                follow_flight(&raw mut r, lower, 0.0f64);
                rail_add(out, r);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn well_guards(
    p: *mut Json,
    index: i32,
    floor0: *mut Faces,
    out: *mut RailList,
) {
    let level: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    let sources: *mut Json = node(ARRAY);
    let open: *mut Json = stair_outlines(p, index, sources);
    let z: f64 = num(level, c"elevation".as_ptr().cast_mut());
    let mut lower: RailList = zeroed::<RailList>();
    if count(open) != 0 {
        rails_below(p, index, true, &raw mut lower);
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(open) {
            {
                let ring: *mut Json = at(open, i);
                let m: i32 = count(ring);
                if m < 3 || m > 4096 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let o: *mut Json = guard_owner(p, sources, ring);
                if o.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let sign: f64 = ((if polygon_signed_area(ring) < 0.0f64 {
                    (-1i32)
                } else {
                    1
                }) as f64);
                let q: *mut V =
                    (resize(null_mut::<c_void>(), (size_of::<V>() * (m as usize))) as *mut V);
                let inner: *mut V =
                    (resize(null_mut::<c_void>(), (size_of::<V>() * (m as usize))) as *mut V);
                {
                    let mut j: i32 = 0;
                    while j < count(ring) {
                        (*q.offset(j as isize)) = xy(at(ring, j));
                        j += 1;
                    }
                }
                let inset: bool = offset_ring(q, m, 1.75f64, inner);
                let first: i32 = (*out).n;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(ring) {
                        {
                            let next: i32 = (j + 1) % m;
                            let a: V = *q.offset(j as isize);
                            let b: V = *q.offset(next as isize);
                            let axis: V = unit(sub(b, a));
                            let normal: V = mul(perp(axis), sign);
                            let len: f64 = dist(a, b);
                            if len < 2.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let mut cuts: [Range1; 256] = [zeroed::<Range1>(); 256];
                            let mut n: i32 = wall_covers(
                                p,
                                id(level),
                                a,
                                b,
                                &raw mut cuts as *mut Range1,
                                ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
                                v(0.0f64, 0.0f64),
                            );
                            n += arrival_cuts(
                                p,
                                a,
                                b,
                                z,
                                1.0f64,
                                0.5f64,
                                (&raw mut cuts as *mut Range1).offset(n as isize),
                                (((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32) - n),
                                true,
                            );
                            n = merge_spans(&raw mut cuts as *mut Range1, n);
                            let x: V = (if ((inset as i32) != 0
                                && dist(*inner.offset(j as isize), a) < 6.0f64)
                            {
                                (*inner.offset(j as isize))
                            } else {
                                add(a, mul(normal, 1.75f64))
                            });
                            let y: V = (if ((inset as i32) != 0
                                && dist(*inner.offset(next as isize), b) < 6.0f64)
                            {
                                (*inner.offset(next as isize))
                            } else {
                                add(b, mul(normal, 1.75f64))
                            });
                            {
                                let mut k: i32 = 0;
                                while k <= n {
                                    {
                                        let lo: f64 = if k != 0 {
                                            (*(&raw mut cuts as *mut Range1)
                                                .offset((k - 1) as isize))
                                            .hi
                                        } else {
                                            0.0f64
                                        };
                                        let hi: f64 = (if k < n {
                                            (*(&raw mut cuts as *mut Range1).offset(k as isize)).lo
                                        } else {
                                            len
                                        });
                                        guard_spans(
                                            p,
                                            o,
                                            floor0,
                                            &raw mut lower,
                                            out,
                                            a,
                                            axis,
                                            normal,
                                            len,
                                            lo,
                                            hi,
                                            x,
                                            y,
                                            z,
                                        );
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                if ((*out).n > first + 1
                    && ((*(*out).runs.offset(first as isize)).start as i32) != 0
                    && dist(
                        (*(*out).runs.offset(first as isize)).a,
                        (*(*out).runs.offset(((*out).n - 1) as isize)).b,
                    ) < 0.01f64)
                {
                    (*(*out).runs.offset(((*out).n - 1) as isize)).end = false;
                }
                free(inner as *mut c_void);
                free(q as *mut c_void);
            }
            i += 1;
        }
    }
    free(lower.runs as *mut c_void);
    drop(sources);
    drop(open);
}

#[no_mangle]
pub unsafe extern "C" fn railing_options() -> *mut Json {
    let preset: *mut WallPreset = wall_preset(HALF_WALL, DRAW_RAILING);
    let cfg: *mut Json = get(settings(plan()), c"stairs".as_ptr().cast_mut());
    let o: *mut Json = node(OBJECT);
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        drawing_height(HALF_WALL, DRAW_RAILING),
    );
    setnum(
        o,
        c"thickness".as_ptr().cast_mut(),
        drawing_width(HALF_WALL, DRAW_RAILING),
    );
    setstr(
        o,
        c"railStyle".as_ptr().cast_mut(),
        if (*(&raw mut (*preset).style as *mut i8) as i32) != 0 {
            (&raw mut (*preset).style as *mut i8)
        } else {
            rail_style(cfg)
        },
    );
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn edit_railing_preset(reset: bool) {
    let preset: *mut WallPreset = wall_preset(HALF_WALL, DRAW_RAILING);
    if reset {
        (*preset) = zeroed::<WallPreset>();
    } else {
        let o: *mut Json = railing_options();
        let mut f: [Setting; 3] = [Setting { page: wide_ptr!("New railing"), path: c"railStyle".as_ptr().cast_mut(), label: wide_ptr!("Style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("New railing"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 36.0f64, min: 24.0f64, max: 72.0f64, ..zeroed() }, Setting { page: wide_ptr!("New railing"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Thickness"), type_: POSITIVE, initial: 3.5f64, min: 1.5f64, max: 8.0f64, ..zeroed() }];
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("New Railings"),
            target: o,
            fields: &raw mut f as *mut Setting,
            count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
            ..zeroed()
        };
        if inspect_settings(&raw mut ui) {
            (*preset).width = num(o, c"thickness".as_ptr().cast_mut());
            (*preset).height = num(o, c"height".as_ptr().cast_mut());
            snprintf(
                &raw mut (*preset).style as *mut i8,
                size_of::<[i8; 32]>(),
                c"%s".as_ptr().cast_mut(),
                text(o, c"railStyle".as_ptr().cast_mut()),
            );
        }
        drop(o);
    }
    update_ui();
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn draw_railing(
    p: *mut Json,
    level: *mut Json,
    a: V,
    b: V,
    deck: bool,
) -> *mut Json {
    let s: *mut Json = get(settings(p), c"stairs".as_ptr().cast_mut());
    let opts: *mut Json = node(OBJECT);
    setnum(
        opts,
        c"height".as_ptr().cast_mut(),
        number(s, c"railHeight".as_ptr().cast_mut(), 36.0f64),
    );
    setstr(
        opts,
        c"railStyle".as_ptr().cast_mut(),
        if (*text(s, c"railStyle".as_ptr().cast_mut()) as i32) != 0 {
            text(s, c"railStyle".as_ptr().cast_mut())
        } else {
            c"balusters".as_ptr().cast_mut()
        },
    );
    if deck {
        unset(opts, c"railStyle".as_ptr().cast_mut());
        setnum(opts, c"height".as_ptr().cast_mut(), 36.0f64);
        ensure(opts, c"deckRail".as_ptr().cast_mut(), OBJECT);
    }
    let drawing: bool = p == plan()
        && app.variant
            == (if (deck as i32) != 0 {
                DECK_RAIL
            } else {
                DRAW_RAILING
            });
    if drawing {
        setnum(
            opts,
            c"height".as_ptr().cast_mut(),
            drawing_height(app.tool, app.variant),
        );
    }
    if (drawing as i32) != 0 && !deck {
        let preset: *mut WallPreset = wall_preset(app.tool, app.variant);
        if !preset.is_null() && (*(&raw mut (*preset).style as *mut i8) as i32) != 0 {
            setstr(
                opts,
                c"railStyle".as_ptr().cast_mut(),
                &raw mut (*preset).style as *mut i8,
            );
        }
    }
    let o: *mut Json = wall_with(
        p,
        id(level),
        a,
        b,
        if (drawing as i32) != 0 {
            drawing_width(app.tool, app.variant)
        } else {
            3.5f64
        },
        if (deck as i32) != 0 {
            c"deck-railing".as_ptr().cast_mut()
        } else {
            c"railing".as_ptr().cast_mut()
        },
        opts,
    );
    drop(opts);
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn stair_draw(a: V, b: V) -> bool {
    if app.variant != DRAW_RAILING {
        return false;
    }
    let w: *mut Json = draw_railing(plan(), floor_data(), a, b, false);
    if !w.is_null() {
        select_one(w);
        changed(true);
    }
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WellEdge {
    pub p: V,
    pub dir: V,
    pub kind: i32,
}
unsafe fn outline_stairwell(
    p: *mut Json,
    o: *mut Json,
    level: *mut Json,
    ring: *mut Json,
    layout: StairLayout,
) -> bool {
    let n: i32 = count(ring);
    if n < 3 || n > 512 {
        return false;
    }
    let q: *mut V = (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
    let edges: *mut WellEdge =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<WellEdge>())) as *mut WellEdge);
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let tags: *mut Json = get(p, c"roomTags".as_ptr().cast_mut());
    let wall_count: i32 = count(walls);
    let mut attached: bool = false;
    let area: f64 = polygon_signed_area(ring);
    {
        let mut i: i32 = 0;
        while i < n {
            (*q.offset(i as isize)) = xy(at(ring, if area < 0.0f64 { (n - 1 - i) } else { i }));
            i += 1;
        }
    }
    let mut doors: Doors = passages(p, o);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = *q.offset(i as isize);
                let b: V = *q.offset(((i + 1) % n) as isize);
                let u: V = unit(sub(b, a));
                let out: V = mul(perp(u), -1i32 as f64);
                let len: f64 = dist(a, b);
                (*edges.offset(i as isize)) = WellEdge {
                    p: add(a, mul(out, 1.75f64)),
                    dir: u,
                    kind: 1,
                };
                let mut span: Range1 = zeroed::<Range1>();
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(walls) {
                        {
                            let w: *mut Json = at(walls, j);
                            if !is(w, c"levelId".as_ptr().cast_mut(), id(level))
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"slab-footing".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || (is(
                                    w,
                                    c"kind".as_ptr().cast_mut(),
                                    c"divider".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                || (flag(w, c"noRoomDef".as_ptr().cast_mut()) as i32) != 0
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (covers(
                                a,
                                b,
                                pt(w, c"a".as_ptr().cast_mut()),
                                pt(w, c"b".as_ptr().cast_mut()),
                                num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 2.0f64,
                                1.0f64,
                                &raw mut span,
                            ) as i32)
                                != 0
                                && span.hi - span.lo > len * 0.8f64
                            {
                                (*edges.offset(i as isize)).p = add(
                                    a,
                                    mul(out, dot(sub(pt(w, c"a".as_ptr().cast_mut()), a), out)),
                                );
                                (*edges.offset(i as isize)).kind = 0;
                                attached = true;
                                break 'cycle3;
                            }
                        }
                        j += 1;
                    }
                }
                if (*edges.offset(i as isize)).kind != 0 && (layout.reaches_above as i32) != 0 {
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < doors.n - 1 {
                            {
                                let door: Arrival =
                                    *(&raw mut doors.e as *mut Arrival).offset(j as isize);
                                if (covers(a, b, door.a, door.b, 1.0f64, 0.5f64, &raw mut span)
                                    as i32)
                                    != 0
                                    && span.hi - span.lo >= len * 0.49f64
                                {
                                    (*edges.offset(i as isize)).kind = 2;
                                    (*edges.offset(i as isize)).p = a;
                                    break 'cycle4;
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
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let prev: WellEdge = *edges.offset((((i + n) - 1) % n) as isize);
                let cur: WellEdge = *edges.offset(i as isize);
                let det: f64 = cross(prev.dir, cur.dir);
                let mut corner: V = if fabs(det) < 1e-09f64 {
                    cur.p
                } else {
                    add(
                        prev.p,
                        mul(prev.dir, cross(sub(cur.p, prev.p), cur.dir) / det),
                    )
                };
                if dist(corner, *q.offset(i as isize)) > 48.0f64 {
                    corner = cur.p;
                }
                (*q.offset(i as isize)) = corner;
            }
            i += 1;
        }
    }
    let mut before: Faces = detect(p, id(level));
    {
        let mut i: i32 = 0;
        'cycle6: while i < n {
            {
                let a: V = *q.offset(i as isize);
                let b: V = *q.offset(((i + 1) % n) as isize);
                if ((*edges.offset(i as isize)).kind == 0 || dist(a, b) < 1.0f64) {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let mut w: *mut Json = null_mut::<Json>();
                if (*edges.offset(i as isize)).kind == 2 {
                    w = wall_add(p, id(level), a, b, 2.0f64, c"divider".as_ptr().cast_mut());
                } else {
                    w = draw_railing(p, level, a, b, false);
                    if !w.is_null() {
                        setstr(w, c"railStyle".as_ptr().cast_mut(), rail_style(o));
                        setnum(
                            w,
                            c"height".as_ptr().cast_mut(),
                            number(o, c"landingRailHeight".as_ptr().cast_mut(), 36.0f64),
                        );
                    }
                }
                if !w.is_null() {
                    setstr(w, c"stairwellOf".as_ptr().cast_mut(), id(o));
                }
            }
            i += 1;
        }
    }
    if !attached {
        let mut from: V = zeroed::<V>();
        let mut to: V = zeroed::<V>();
        let mut nearest: f64 = f64::INFINITY;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    {
                        let mut j: i32 = 0;
                        'cycle8: while j < wall_count && j < count(walls) {
                            {
                                let w: *mut Json = at(walls, j);
                                if !is(w, c"levelId".as_ptr().cast_mut(), id(level))
                                    || (flag(w, c"noRoomDef".as_ptr().cast_mut()) as i32) != 0
                                    || !get(w, c"stairwellOf".as_ptr().cast_mut()).is_null()
                                {
                                    {
                                        j += 1;
                                        continue 'cycle8;
                                    }
                                }
                                let a: V = *q.offset(i as isize);
                                let b: V = closest(
                                    a,
                                    pt(w, c"a".as_ptr().cast_mut()),
                                    pt(w, c"b".as_ptr().cast_mut()),
                                );
                                let d: f64 = dist(a, b);
                                if d < 0.5f64 {
                                    attached = true;
                                } else if d < nearest
                                    && d >= 1.0f64
                                    && !inside(add(a, unit(sub(b, a))), q, n)
                                {
                                    nearest = d;
                                    from = a;
                                    to = b;
                                }
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        if (!attached && fpclassify(2, 1, -1i32, -2i32, 0, nearest as f64) <= 0) {
            let w: *mut Json = wall_add(
                p,
                id(level),
                from,
                to,
                2.0f64,
                c"divider".as_ptr().cast_mut(),
            );
            if !w.is_null() {
                setstr(w, c"stairwellOf".as_ptr().cast_mut(), id(o));
            }
        }
    }
    let mut after: Faces = detect(p, id(level));
    let mut target: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < after.n {
            {
                let r: Room = *after.room.offset(i as isize);
                if ((inside(r.label, q, n) as i32) != 0
                    && r.area < fabs(area) * 1.5f64
                    && (target < 0 || (*after.room.offset(target as isize)).area < r.area))
                {
                    target = i;
                }
            }
            i += 1;
        }
    }
    if target >= 0 {
        let mut tag: *mut Json = null_mut::<Json>();
        {
            let mut i: i32 = 0;
            'cycle10: while i < count(tags) {
                {
                    let t: *mut Json = at(tags, i);
                    let point0: V = pt(t, c"at".as_ptr().cast_mut());
                    if !is(t, c"levelId".as_ptr().cast_mut(), id(level)) || !inside(point0, q, n) {
                        {
                            i += 1;
                            continue 'cycle10;
                        }
                    }
                    let old: i32 = room_at(&raw mut before, point0);
                    if (tag.is_null()
                        && (old < 0
                            || (*before.room.offset(old as isize)).area <= fabs(area) * 1.5f64))
                    {
                        tag = t;
                        {
                            i += 1;
                            continue 'cycle10;
                        }
                    }
                    let mut dest: i32 = -1i32;
                    if old >= 0 {
                        {
                            let mut j: i32 = 0;
                            while j < after.n {
                                {
                                    let c: V = (*after.room.offset(j as isize)).label;
                                    if (!inside(c, q, n)
                                        && (inside(
                                            c,
                                            (*before.room.offset(old as isize)).p,
                                            (*before.room.offset(old as isize)).n,
                                        ) as i32)
                                            != 0
                                        && (dest < 0
                                            || (*after.room.offset(j as isize)).area
                                                > (*after.room.offset(dest as isize)).area))
                                    {
                                        dest = j;
                                    }
                                }
                                j += 1;
                            }
                        }
                    }
                    if dest >= 0 {
                        setpt(
                            t,
                            c"at".as_ptr().cast_mut(),
                            (*after.room.offset(dest as isize)).label,
                        );
                    }
                }
                i += 1;
            }
        }
        if tag.is_null() {
            tag = create(p, c"roomTags".as_ptr().cast_mut(), id(level));
        }
        setpt(
            tag,
            c"at".as_ptr().cast_mut(),
            (*after.room.offset(target as isize)).label,
        );
        setstr(
            tag,
            c"name".as_ptr().cast_mut(),
            c"Stairwell".as_ptr().cast_mut(),
        );
        setstr(
            tag,
            c"type".as_ptr().cast_mut(),
            c"open-below".as_ptr().cast_mut(),
        );
        setstr(tag, c"stairwellOf".as_ptr().cast_mut(), id(o));
        setbool(o, c"autoStairwell".as_ptr().cast_mut(), false);
        if !layout.bottom_landing.is_null() {
            setbool(
                layout.bottom_landing,
                c"autoStairwell".as_ptr().cast_mut(),
                false,
            );
        }
        if !layout.top_landing.is_null() {
            setbool(
                layout.top_landing,
                c"autoStairwell".as_ptr().cast_mut(),
                false,
            );
        }
    }
    free_faces(&raw mut before);
    free_faces(&raw mut after);
    free(q as *mut c_void);
    free(edges as *mut c_void);
    return target >= 0;
}

#[no_mangle]
pub unsafe extern "C" fn needs_stairwell(p: *mut Json, o: *mut Json, l: StairLayout) -> bool {
    if o.is_null()
        || l.upper.is_null()
        || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
        || !option(o, c"autoStairwell".as_ptr().cast_mut(), true)
        || (item_locked(o) as i32) != 0
    {
        return false;
    }
    let rings: *mut Json = stair_well(p, o, l.upper);
    let needed: bool = count(rings) > 0;
    drop(rings);
    return needed;
}

#[no_mangle]
pub unsafe extern "C" fn create_stairwell(p: *mut Json, o: *mut Json) -> bool {
    if o.is_null()
        || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
    {
        return false;
    }
    let l: StairLayout = stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
    if l.upper.is_null() {
        return false;
    }
    let rings: *mut Json = stair_well(p, o, l.upper);
    let mut land: [*mut Json; 2] = [l.bottom_landing, l.top_landing];
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                if (*(&raw mut land as *mut *mut Json).offset(i as isize)).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let other: *mut Json = stair_well(
                    p,
                    *(&raw mut land as *mut *mut Json).offset(i as isize),
                    l.upper,
                );
                {
                    let mut j: i32 = 0;
                    while j < count(other) {
                        push(rings, copy(at(other, j)));
                        j += 1;
                    }
                }
                drop(other);
            }
            i += 1;
        }
    }
    let merged: *mut Json = shape_boolean(rings, null_mut::<Json>(), SHAPE_UNION);
    let mut big: *mut Json = null_mut::<Json>();
    let mut area: f64 = 0.0f64;
    {
        let mut k: i32 = 0;
        while k < count(merged) {
            {
                let ring: *mut Json = at(merged, k);
                let size: f64 = polygon_signed_area(ring);
                if size > area {
                    area = size;
                    big = ring;
                }
            }
            k += 1;
        }
    }
    let ok: bool = !big.is_null() && (outline_stairwell(p, o, l.upper, big, l) as i32) != 0;
    drop(rings);
    drop(merged);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct NearbyFace {
    pub toward: V,
    pub d: f64,
}
unsafe fn flight_angle(d: V) -> f64 {
    return remainder(
        atan2(d.y, d.x) + 3.141592653589793f64 / 2.0f64,
        2.0f64 * 3.141592653589793f64,
    );
}

unsafe fn set_stair_position(o: *mut Json, q: V) {
    setxy(
        o,
        v(
            round(q.x * 1000.0f64) / 1000.0f64,
            round(q.y * 1000.0f64) / 1000.0f64,
        ),
    );
}

unsafe fn align_corner(o: *mut Json, q: V) -> bool {
    let mut faces: [NearbyFace; 64] = [zeroed::<NearbyFace>(); 64];
    let mut n: i32 = 0;
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let range: f64 = fmax(24.0f64, num(o, c"width".as_ptr().cast_mut()));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !guarding_wall(w, level_id()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: V = pt(w, c"a".as_ptr().cast_mut());
                let u: V = unit(vec(w));
                let normal: V = perp(u);
                let len: f64 = dist(a, pt(w, c"b".as_ptr().cast_mut()));
                let t: f64 = dot(sub(q, a), u);
                let sd: f64 = dot(sub(q, a), normal);
                let d: f64 = fabs(sd) - num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                if (len < 1.0f64
                    || t < (-6i32 as f64)
                    || t > len + 6.0f64
                    || d < 0.0f64
                    || d > range)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = n;
                if (k == ((size_of::<[NearbyFace; 64]>() / size_of::<NearbyFace>()) as i32)) {
                    k = 0;
                    {
                        let mut j: i32 = 1;
                        while j < n {
                            if (*(&raw mut faces as *mut NearbyFace).offset(j as isize)).d
                                > (*(&raw mut faces as *mut NearbyFace).offset(k as isize)).d
                            {
                                k = j;
                            }
                            j += 1;
                        }
                    }
                    if ((*(&raw mut faces as *mut NearbyFace).offset(k as isize)).d <= d) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                } else {
                    n += 1;
                }
                (*(&raw mut faces as *mut NearbyFace).offset(k as isize)) = NearbyFace {
                    toward: mul(normal, (if sd >= 0.0f64 { (-1i32) } else { 1 }) as f64),
                    d: d,
                };
            }
            i += 1;
        }
    }
    let mut side: NearbyFace = zeroed::<NearbyFace>();
    let mut ahead: NearbyFace = zeroed::<NearbyFace>();
    let mut best: f64 = f64::INFINITY;
    let left: bool = is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut j: i32 = i + 1;
                'cycle4: while j < n {
                    {
                        let x: NearbyFace = *(&raw mut faces as *mut NearbyFace).offset(i as isize);
                        let y: NearbyFace = *(&raw mut faces as *mut NearbyFace).offset(j as isize);
                        if fabs(dot(x.toward, y.toward)) > 0.02f64 || x.d + y.d >= best {
                            {
                                j += 1;
                                continue 'cycle4;
                            }
                        }
                        best = x.d + y.d;
                        let swap: bool =
                            ((dot(perp(y.toward), x.toward) > 0.0f64) as i32) != (left as i32);
                        side = if (swap as i32) != 0 { y } else { x };
                        ahead = if (swap as i32) != 0 { x } else { y };
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    if !(fpclassify(2, 1, -1i32, -2i32, 0, best as f64) <= 0) {
        return false;
    }
    let corner: V = add(q, add(mul(side.toward, side.d), mul(ahead.toward, ahead.d)));
    let rotation: f64 = flight_angle(ahead.toward);
    setxy(o, v(0.0f64, 0.0f64));
    setnum(o, c"rotation".as_ptr().cast_mut(), 0.0f64);
    let box_: Bounds = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>()).box_;
    setnum(o, c"rotation".as_ptr().cast_mut(), rotation);
    set_stair_position(
        o,
        sub(
            corner,
            rotate(
                v(
                    if (left as i32) != 0 {
                        box_.hi.x
                    } else {
                        box_.lo.x
                    },
                    box_.lo.y,
                ),
                rotation,
            ),
        ),
    );
    return true;
}

unsafe fn follow_landing(o: *mut Json, q: V) -> bool {
    let all: *mut Json = get(plan(), c"stairs".as_ptr().cast_mut());
    let mut landing: *mut Json = null_mut::<Json>();
    let mut best: f64 = f64::INFINITY;
    let mut top: V = zeroed::<V>();
    let mut inward: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(all) {
            {
                let l: *mut Json = at(all, i);
                if !is(l, c"levelId".as_ptr().cast_mut(), level_id())
                    || !is(
                        l,
                        c"type".as_ptr().cast_mut(),
                        c"landing".as_ptr().cast_mut(),
                    )
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let angle: f64 = num(l, c"rotation".as_ptr().cast_mut());
                let w: f64 = num(l, c"width".as_ptr().cast_mut()) * 0.5f64;
                let h: f64 = number(l, c"length".as_ptr().cast_mut(), w * 2.0f64) * 0.5f64;
                let local: V = rotate(sub(q, xy(l)), -angle);
                if fabs(local.x) <= w && fabs(local.y) <= h {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < 2 {
                        {
                            let u: f64 = if k != 0 { local.x } else { local.y };
                            let mut along: f64 = if k != 0 { local.y } else { local.x };
                            let half: f64 = if k != 0 { h } else { w };
                            let d: f64 = fabs(u) - (if k != 0 { w } else { h });
                            if d < 0.0f64 || d > 60.0f64 || d >= best || fabs(along) > half {
                                {
                                    k += 1;
                                    continue 'cycle2;
                                }
                            }
                            best = d;
                            landing = l;
                            let room: f64 =
                                fmax(0.0f64, half - num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
                            along = clamp(along, -room, room);
                            let normal: V = if k != 0 {
                                v(copysign(1.0f64, u), 0.0f64)
                            } else {
                                v(0.0f64, copysign(1.0f64, u))
                            };
                            top = add(
                                xy(l),
                                rotate(
                                    add(
                                        mul(normal, if k != 0 { w } else { h }),
                                        if k != 0 {
                                            v(0.0f64, along)
                                        } else {
                                            v(along, 0.0f64)
                                        },
                                    ),
                                    angle,
                                ),
                            );
                            inward = rotate(mul(normal, -1i32 as f64), angle);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if landing.is_null() {
        return false;
    }
    setnum(o, c"rotation".as_ptr().cast_mut(), flight_angle(inward));
    setnum(
        o,
        c"rise".as_ptr().cast_mut(),
        stair_layout(plan(), landing, null_mut::<c_void>(), null_mut::<c_void>()).rise,
    );
    let l: StairLayout = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
    unset(o, c"rise".as_ptr().cast_mut());
    set_stair_position(o, sub(top, mul(inward, (l.treads as f64) * l.tread)));
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairSnap {
    pub layout: StairLayout,
    pub axis: [V; 2],
    pub center: V,
    pub start: [V; 2],
    pub best: [f64; 2],
    pub reach: f64,
    pub both: bool,
    pub spiral: bool,
}
unsafe fn on_cap(a: V, b: V, cap: *mut V) -> bool {
    let u: V = unit(sub(*cap.offset(1isize), *cap.offset(0isize)));
    return fabs(cross(u, sub(a, *cap.offset(0isize)))) < 0.5f64
        && fabs(cross(u, sub(b, *cap.offset(0isize)))) < 0.5f64;
}

unsafe fn align_stair_edge(s: *mut StairSnap, a: V, b: V) {
    if (dist(a, b) < 6.0f64
        || (!(*s).spiral
            && ((on_cap(a, b, &raw mut (*s).layout.bottom as *mut V) as i32) != 0
                || (on_cap(a, b, &raw mut (*s).layout.top as *mut V) as i32) != 0)))
    {
        return;
    }
    let u: V = unit(sub(b, a));
    let j: i32 = if fabs(dot(*(&raw mut (*s).axis as *mut V).offset(0isize), perp(u))) > 0.98f64 {
        0
    } else {
        1
    };
    if j != 0 && !(*s).both {
        return;
    }
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !guarding_wall(w, level_id()) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = pt(w, c"a".as_ptr().cast_mut());
                let dir: V = unit(vec(w));
                let normal: V = perp(dir);
                let local: f64 = dot(normal, *(&raw mut (*s).axis as *mut V).offset(j as isize));
                if fabs(cross(dir, u)) > 0.01f64 || fabs(local) <= 0.99f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let target: f64 = (if dot(sub((*s).center, x), normal) >= 0.0f64 {
                    0.5f64
                } else {
                    (-0.5f64)
                }) * num(w, c"thickness".as_ptr().cast_mut());
                let off: f64 = target - dot(sub(a, x), normal);
                if fabs(off) > (*s).reach
                    || fabs(off * local)
                        >= fabs(*(&raw mut (*s).best as *mut f64).offset(j as isize))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let start: f64 = dot(sub(a, x), dir);
                let end: f64 = dot(sub(b, x), dir);
                if fmin(dist(x, pt(w, c"b".as_ptr().cast_mut())), fmax(start, end))
                    - fmax(0.0f64, fmin(start, end))
                    >= 6.0f64
                {
                    (*(&raw mut (*s).best as *mut f64).offset(j as isize)) = off * local;
                }
            }
            i += 1;
        }
    }
}

unsafe extern "C" fn align_piece(ctx: *mut c_void, t: *mut Tread) {
    let s: *mut StairSnap = ctx as *mut StairSnap;
    if (*t).flight != 0 {
        if (*t).first_step {
            memcpy(
                (&raw mut (*s).start as *mut V) as *mut c_void,
                (&raw mut (*t).front as *mut V) as *mut c_void,
                size_of::<[V; 2]>(),
            );
        }
        if (*t).last_step {
            align_stair_edge(
                s,
                *(&raw mut (*s).start as *mut V).offset(0isize),
                *(&raw mut (*s).start as *mut V).offset(1isize),
            );
            {
                let mut i: i32 = 0;
                while i < 2 {
                    align_stair_edge(
                        s,
                        *(&raw mut (*s).start as *mut V).offset(i as isize),
                        *(&raw mut (*t).back as *mut V).offset(i as isize),
                    );
                    i += 1;
                }
            }
            align_stair_edge(
                s,
                *(&raw mut (*t).back as *mut V).offset(0isize),
                *(&raw mut (*t).back as *mut V).offset(1isize),
            );
        }
    } else {
        {
            let mut i: i32 = 0;
            while i < (*t).count {
                align_stair_edge(
                    s,
                    *(*t).points.offset(i as isize),
                    *(*t).points.offset(((i + 1) % (*t).count) as isize),
                );
                i += 1;
            }
        }
    }
}

unsafe fn align_stair_walls(o: *mut Json) {
    if count(get(plan(), c"walls".as_ptr().cast_mut())) == 0 {
        return;
    }
    let angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let mut snap0: StairSnap = StairSnap {
        layout: stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>()),
        axis: [
            rotate(v(1.0f64, 0.0f64), angle),
            rotate(v(0.0f64, -1i32 as f64), angle),
        ],
        best: [f64::INFINITY, f64::INFINITY],
        reach: clamp(14.0f64 / fmax(tool_zoom(), 0.01f64), 2.0f64, 18.0f64),
        both: !is(
            o,
            c"type".as_ptr().cast_mut(),
            c"straight".as_ptr().cast_mut(),
        ) && !is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()),
        spiral: is(
            o,
            c"type".as_ptr().cast_mut(),
            c"spiral".as_ptr().cast_mut(),
        ),
        ..zeroed()
    };
    snap0.center = mul(add(snap0.layout.box_.lo, snap0.layout.box_.hi), 0.5f64);
    stair_layout(
        plan(),
        o,
        align_piece as *mut c_void,
        &raw mut snap0 as *mut c_void,
    );
    let mut q: V = xy(o);
    {
        let mut j: i32 = 0;
        while j < 2 {
            if (fpclassify(
                2,
                1,
                -1i32,
                -2i32,
                0,
                *(&raw mut snap0.best as *mut f64).offset(j as isize) as f64,
            ) <= 0)
            {
                q = add(
                    q,
                    mul(
                        *(&raw mut snap0.axis as *mut V).offset(j as isize),
                        *(&raw mut snap0.best as *mut f64).offset(j as isize),
                    ),
                );
            }
            j += 1;
        }
    }
    set_stair_position(o, q);
}

unsafe fn stair_index() -> i32 {
    return if app.variant == STAIR_KIND {
        8
    } else {
        app.stair_kind
    };
}

#[no_mangle]
pub unsafe extern "C" fn rotate_stair_tool(back: bool) -> bool {
    if app.tool != STAIR || app.drag != 0 || app.view != PLAN_VIEW {
        return false;
    }
    let a: *mut f64 =
        (&raw mut app.stair_preset.rotation as *mut f64).offset(stair_index() as isize);
    (*a) = remainder(
        (*a) + (if (back as i32) != 0 {
            ((-3.141592653589793f64) / 2.0f64)
        } else {
            (3.141592653589793f64 / 2.0f64)
        }),
        2.0f64 * 3.141592653589793f64,
    );
    redraw();
    return true;
}

unsafe fn active_stair_kind() -> i32 {
    return if app.stair_kind == 1
        && (flag(
            get(app.prefs, c"stairs.newShaped".as_ptr().cast_mut()),
            c"winders".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        3
    } else {
        app.stair_kind
    };
}

unsafe fn stair_template(k: i32, shape: *mut Json) -> *mut Json {
    let preset: *mut StairPreset = &raw mut app.stair_preset;
    let o: *mut Json = stair_seed(plan(), floor_data(), k);
    if o.is_null() {
        return null_mut::<Json>();
    }
    if (*(&raw mut (*preset).width as *mut f64).offset(k as isize)) > 0.0f64 {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            *(&raw mut (*preset).width as *mut f64).offset(k as isize),
        );
    }
    if k == 7 {
        setnum(
            o,
            c"length".as_ptr().cast_mut(),
            num(o, c"width".as_ptr().cast_mut()),
        );
    }
    if k < 6 && k != 4 && (*preset).tread > 0.0f64 {
        setnum(o, c"tread".as_ptr().cast_mut(), (*preset).tread);
    }
    if (*(&raw mut (*preset).style as *mut i8)) != 0 {
        setstr(
            o,
            c"railStyle".as_ptr().cast_mut(),
            &raw mut (*preset).style as *mut i8,
        );
    }
    if (k >= 1
        && k <= 3
        && (is(
            shape,
            c"turn".as_ptr().cast_mut(),
            c"left".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        setstr(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut());
    }
    if k == 2 {
        setnum(
            o,
            c"gap".as_ptr().cast_mut(),
            clamp(
                number(shape, c"gap".as_ptr().cast_mut(), 4.0f64),
                0.0f64,
                120.0f64,
            ),
        );
        if flag(shape, c"splitLanding".as_ptr().cast_mut()) {
            setbool(o, c"splitLanding".as_ptr().cast_mut(), true);
        }
    }
    if k != 7 && k != 4 && (*(&raw mut (*preset).rails as *mut i8) as i32) != 0 {
        setbool(
            o,
            c"railLeft".as_ptr().cast_mut(),
            !(strcmp(
                &raw mut (*preset).rails as *mut i8,
                c"none".as_ptr().cast_mut(),
            ) == 0)
                && !(strcmp(
                    &raw mut (*preset).rails as *mut i8,
                    c"right".as_ptr().cast_mut(),
                ) == 0),
        );
        setbool(
            o,
            c"railRight".as_ptr().cast_mut(),
            !(strcmp(
                &raw mut (*preset).rails as *mut i8,
                c"none".as_ptr().cast_mut(),
            ) == 0)
                && !(strcmp(
                    &raw mut (*preset).rails as *mut i8,
                    c"left".as_ptr().cast_mut(),
                ) == 0),
        );
    }
    return o;
}

unsafe fn stair_sample() -> *mut Json {
    return stair_template(
        active_stair_kind(),
        get(app.prefs, c"stairs.newShaped".as_ptr().cast_mut()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn stair_draft(a: V, b: V, freehand: bool, down: bool) -> *mut Json {
    let k: i32 = active_stair_kind();
    let o: *mut Json = stair_sample();
    if o.is_null() {
        return null_mut::<Json>();
    }
    let mut angle: f64 =
        *(&raw mut app.stair_preset.rotation as *mut f64).offset(stair_index() as isize);
    let dragged: bool = dist(a, b) >= 12.0f64;
    let follow: bool = app.variant == STAIR_KIND;
    let run: bool = !follow && (k == 0 || k == 6);
    let descending: bool =
        (run as i32) != 0 && ((down as i32) != 0 || (app.stair_down as i32) != 0);
    if ((dragged as i32) != 0 && ((run as i32) != 0 || (k >= 1 && k <= 5))) {
        angle = flight_angle(if (descending as i32) != 0 {
            sub(a, b)
        } else {
            sub(b, a)
        });
    }
    setnum(o, c"rotation".as_ptr().cast_mut(), angle);
    let right: V = rotate(v(1.0f64, 0.0f64), angle);
    let forward: V = rotate(v(0.0f64, -1i32 as f64), angle);
    let mut origin: V = if k >= 1 && k <= 5 { a } else { b };
    if k == 7 && (dragged as i32) != 0 {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            clamp(round(fabs(dot(sub(b, a), right))), 12.0f64, 240.0f64),
        );
        setnum(
            o,
            c"length".as_ptr().cast_mut(),
            clamp(round(fabs(dot(sub(b, a), forward))), 12.0f64, 1200.0f64),
        );
        origin = mul(add(a, b), 0.5f64);
    } else if k == 5 {
        let r: f64 = num(o, c"innerRadius".as_ptr().cast_mut())
            + clamp(
                number(o, c"walkline".as_ptr().cast_mut(), 12.0f64),
                1.0f64,
                num(o, c"width".as_ptr().cast_mut()),
            );
        origin = add(
            origin,
            mul(
                right,
                if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0 {
                    (-r)
                } else {
                    r
                },
            ),
        );
    } else if (run as i32) != 0 && (dragged as i32) != 0 && !descending {
        origin = a;
    }
    set_stair_position(o, origin);
    if descending {
        setbool(o, c"down".as_ptr().cast_mut(), true);
    }
    if (run as i32) != 0 && (dragged as i32) != 0 {
        if k == 6 {
            setnum(
                o,
                c"length".as_ptr().cast_mut(),
                clamp(round(dist(a, b)), 12.0f64, 1200.0f64),
            );
        } else {
            fit_stair_run(plan(), o, round(dist(a, b)), true);
        }
    }
    if descending {
        let l: StairLayout = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
        set_stair_position(
            o,
            sub(
                if (dragged as i32) != 0 { a } else { b },
                mul(
                    forward,
                    if k == 6 {
                        l.tread
                    } else {
                        (l.tread * (l.treads as f64))
                    },
                ),
            ),
        );
    }
    if (freehand as i32) != 0 || k == 7 {
        return o;
    }
    if (follow as i32) != 0 && (follow_landing(o, b) as i32) != 0 {
        return o;
    }
    if (!dragged && k >= 1 && k <= 3 && (align_corner(o, a) as i32) != 0) {
        return o;
    }
    align_stair_walls(o);
    return o;
}

unsafe fn describe_stair(o: *mut Json, l: StairLayout, summary: *mut i8) {
    let mut rise: [i8; 64] = [0; 64];
    let mut tread: [i8; 64] = [0; 64];
    let mut width: [i8; 64] = [0; 64];
    plan_length(
        &raw mut rise as *mut i8,
        if l.risers != 0 { l.riser } else { l.rise },
        plan(),
    );
    plan_length(&raw mut tread as *mut i8, l.tread, plan());
    plan_length(
        &raw mut width as *mut i8,
        num(o, c"width".as_ptr().cast_mut()),
        plan(),
    );
    if l.risers != 0 {
        snprintf(
            summary,
            256usize,
            c"%s%d risers at %s, tread %s%s".as_ptr().cast_mut(),
            if (l.down as i32) != 0 {
                c"Down, ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            l.risers,
            &raw mut rise as *mut i8,
            &raw mut tread as *mut i8,
            if (l.high_riser as i32) != 0 {
                c" (high risers)".as_ptr().cast_mut()
            } else {
                (if (l.short_tread as i32) != 0 {
                    c" (short treads)".as_ptr().cast_mut()
                } else {
                    c"".as_ptr().cast_mut()
                })
            },
        );
    } else if is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) {
        snprintf(
            summary,
            256usize,
            c"%sRise %s, run %s (1 in %.1f)".as_ptr().cast_mut(),
            if (l.down as i32) != 0 {
                c"Down, ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            &raw mut rise as *mut i8,
            &raw mut tread as *mut i8,
            l.tread / fmax(l.rise, 0.001f64),
        );
    } else {
        snprintf(
            summary,
            256usize,
            c"%s x %s, height %s".as_ptr().cast_mut(),
            &raw mut width as *mut i8,
            &raw mut tread as *mut i8,
            &raw mut rise as *mut i8,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn stair_summary(o: *mut Json, summary: *mut i8) {
    describe_stair(
        o,
        stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>()),
        summary,
    );
}

unsafe extern "C" fn stair_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    draft: *mut Json,
    context: *mut c_void,
) {
    let tool: i32 = *(context as *mut i32);
    let sample: *mut Json = node(OBJECT);
    let levels: *mut Json = put(sample, c"levels".as_ptr().cast_mut(), node(ARRAY));
    let cfg: *mut Json = put(sample, c"settings".as_ptr().cast_mut(), node(OBJECT));
    put(
        cfg,
        c"stairs".as_ptr().cast_mut(),
        copy(get(settings(plan()), c"stairs".as_ptr().cast_mut())),
    );
    setnum(
        cfg,
        c"floorThickness".as_ptr().cast_mut(),
        number(
            settings(plan()),
            c"floorThickness".as_ptr().cast_mut(),
            12.0f64,
        ),
    );
    setnum(
        cfg,
        c"grade".as_ptr().cast_mut(),
        number(
            settings(plan()),
            c"grade".as_ptr().cast_mut(),
            grade_height(plan()),
        ),
    );
    let all: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(all) {
            {
                let level: *mut Json = at(all, i);
                let l: *mut Json = push(levels, node(OBJECT));
                setstr(l, c"id".as_ptr().cast_mut(), id(level));
                setstr(
                    l,
                    c"kind".as_ptr().cast_mut(),
                    text(level, c"kind".as_ptr().cast_mut()),
                );
                setnum(
                    l,
                    c"elevation".as_ptr().cast_mut(),
                    num(level, c"elevation".as_ptr().cast_mut()),
                );
                setnum(
                    l,
                    c"height".as_ptr().cast_mut(),
                    number(level, c"height".as_ptr().cast_mut(), 96.0f64),
                );
            }
            i += 1;
        }
    }
    if tool == 1 {
        setstr(
            draft,
            c"type".as_ptr().cast_mut(),
            if (flag(draft, c"winders".as_ptr().cast_mut()) as i32) != 0 {
                c"winder".as_ptr().cast_mut()
            } else {
                c"l".as_ptr().cast_mut()
            },
        );
    }
    if tool == 7 {
        setnum(
            draft,
            c"length".as_ptr().cast_mut(),
            num(draft, c"width".as_ptr().cast_mut()),
        );
    }
    if tool != 4 && tool != 7 {
        setbool(
            draft,
            c"railLeft".as_ptr().cast_mut(),
            !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) && !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"right".as_ptr().cast_mut(),
            ),
        );
        setbool(
            draft,
            c"railRight".as_ptr().cast_mut(),
            !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) && !is(
                draft,
                c"rails".as_ptr().cast_mut(),
                c"left".as_ptr().cast_mut(),
            ),
        );
    }
    if ((tool == 0 && app.variant != STAIR_KIND) || tool == 6) && (app.stair_down as i32) != 0 {
        setbool(draft, c"down".as_ptr().cast_mut(), true);
    }
    let layout: StairLayout =
        stair_layout(sample, draft, null_mut::<c_void>(), null_mut::<c_void>());
    theme_fill(dc, &raw mut r, ui_palette.field);
    let state: i32 = SaveDC(dc);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_palette.text);
    let mut buf: [i8; 256] = [0; 256];
    let mut line: [u16; 256] = [0; 256];
    describe_stair(draft, layout, &raw mut buf as *mut i8);
    wide(
        &raw mut line as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        &raw mut buf as *mut i8,
    );
    let mut text0: tagRECT = r;
    InflateRect(&raw mut text0, -8i32, -8i32);
    let h: i32 = DrawTextW(
        dc,
        &raw mut line as *mut u16,
        -1i32,
        &raw mut text0,
        (((1024 | 16) | 1) | 2048) as u32,
    );
    text0.bottom = r.bottom - 8;
    text0.top = text0.bottom - h;
    text0.right = r.right - 8;
    DrawTextW(
        dc,
        &raw mut line as *mut u16,
        -1i32,
        &raw mut text0,
        ((16 | 1) | 2048) as u32,
    );
    r.bottom = text0.top - 8;
    draw_stair_example(dc, r, sample, draft, layout);
    RestoreDC(dc, state);
    drop(sample);
}

unsafe fn stair_options_for(
    owner: *mut c_void,
    mut tool: i32,
    shape_only: bool,
    staged: *mut Json,
) -> bool {
    let preset: *mut StairPreset = &raw mut app.stair_preset;
    let shape: *mut Json = if !staged.is_null() {
        staged
    } else {
        get(app.prefs, c"stairs.newShaped".as_ptr().cast_mut())
    };
    let k: i32 = if tool == 1 && (flag(shape, c"winders".as_ptr().cast_mut()) as i32) != 0 {
        3
    } else {
        tool
    };
    let o: *mut Json = stair_template(k, shape);
    if o.is_null() {
        return false;
    }
    setstr(
        o,
        c"rails".as_ptr().cast_mut(),
        if (*(&raw mut (*preset).rails as *mut i8) as i32) != 0 {
            (&raw mut (*preset).rails as *mut i8)
        } else {
            c"both".as_ptr().cast_mut()
        },
    );
    setbool(
        o,
        c"onlyOnDoubleClick".as_ptr().cast_mut(),
        flag(shape, c"onlyOnDoubleClick".as_ptr().cast_mut()),
    );
    setbool(
        o,
        c"winders".as_ptr().cast_mut(),
        flag(shape, c"winders".as_ptr().cast_mut()),
    );
    let mut f: [Setting; 12] = [zeroed::<Setting>(); 12];
    let mut n: i32 = 0;
    if k >= 1 && k <= 3 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Shape"),
            path: c"turn".as_ptr().cast_mut(),
            label: wide_ptr!("Default direction"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"right=Clockwise|left=Counterclockwise".as_ptr().cast_mut(),
            ..zeroed()
        };
        if tool == 1 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Shape"),
                path: c"winders".as_ptr().cast_mut(),
                label: wide_ptr!("Make winders"),
                type_: CHECK_BOX,
                ..zeroed()
            };
        }
        if k == 2 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Shape"),
                path: c"gap".as_ptr().cast_mut(),
                label: wide_ptr!("Gap"),
                type_: DISTANCE,
                initial: 4.0f64,
                min: 0.0f64,
                max: 120.0f64,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Shape"),
                path: c"splitLanding".as_ptr().cast_mut(),
                label: wide_ptr!("Split landing"),
                type_: CHECK_BOX,
                ..zeroed()
            };
        }
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Shape"),
            path: c"onlyOnDoubleClick".as_ptr().cast_mut(),
            label: wide_ptr!("Show only on double-click"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    if !shape_only {
        if k != 4 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Size"),
                path: c"width".as_ptr().cast_mut(),
                label: if k == 7 {
                    wide_ptr!("Size on click")
                } else {
                    wide_ptr!("Width")
                },
                type_: POSITIVE,
                initial: 36.0f64,
                min: 12.0f64,
                max: 240.0f64,
                ..zeroed()
            };
        }
        if k < 6 && k != 4 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Size"),
                path: c"tread".as_ptr().cast_mut(),
                label: wide_ptr!("Tread depth"),
                type_: POSITIVE,
                initial: 10.5f64,
                min: 6.0f64,
                max: 20.0f64,
                ..zeroed()
            };
        }
        if k != 7 && k != 4 {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Size"),
                path: c"rails".as_ptr().cast_mut(),
                label: wide_ptr!("Railings"),
                type_: CHOICE,
                initial: 0.0f64,
                min: 0.0f64,
                max: 0.0f64,
                options: c"both=Both sides|left=Left|right=Right|none=None"
                    .as_ptr()
                    .cast_mut(),
                ..zeroed()
            };
        }
        if k != 7 {
            (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("Size"), path: c"railStyle".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable".as_ptr().cast_mut(), ..zeroed() };
        }
    }
    let before: *mut Json = copy(o);
    let mut ui: Inspector = Inspector {
        title: if (shape_only as i32) != 0 {
            wide_ptr!("New Shaped Staircase")
        } else {
            (if k == 7 {
                wide_ptr!("New Landing")
            } else {
                (if k == 6 {
                    wide_ptr!("New Ramp")
                } else {
                    wide_ptr!("New Staircase")
                })
            })
        },
        target: o,
        fields: &raw mut f as *mut Setting,
        count: n,
        owner: owner,
        diagram: stair_diagram as *mut c_void,
        context: &raw mut tool as *mut c_void,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if k >= 1 && k <= 3 {
            let changed_shape: *mut Json = if !shape.is_null() && (*shape).kind == OBJECT {
                copy(shape)
            } else {
                node(OBJECT)
            };
            setstr(
                changed_shape,
                c"turn".as_ptr().cast_mut(),
                text(o, c"turn".as_ptr().cast_mut()),
            );
            setbool(
                changed_shape,
                c"winders".as_ptr().cast_mut(),
                flag(o, c"winders".as_ptr().cast_mut()),
            );
            setbool(
                changed_shape,
                c"onlyOnDoubleClick".as_ptr().cast_mut(),
                flag(o, c"onlyOnDoubleClick".as_ptr().cast_mut()),
            );
            if k == 2 {
                setnum(
                    changed_shape,
                    c"gap".as_ptr().cast_mut(),
                    num(o, c"gap".as_ptr().cast_mut()),
                );
                setbool(
                    changed_shape,
                    c"splitLanding".as_ptr().cast_mut(),
                    flag(o, c"splitLanding".as_ptr().cast_mut()),
                );
            }
            if !staged.is_null() {
                merge_fields(staged, changed_shape);
                drop(changed_shape);
            } else if json_stamp(0u64, shape) != json_stamp(0u64, changed_shape) {
                put(
                    app.prefs,
                    c"stairs.newShaped".as_ptr().cast_mut(),
                    changed_shape,
                );
                preferences_save();
            } else {
                drop(changed_shape);
            }
        }
        if !shape_only {
            if k != 4
                && num(o, c"width".as_ptr().cast_mut()) != num(before, c"width".as_ptr().cast_mut())
            {
                (*(&raw mut (*preset).width as *mut f64).offset(active_stair_kind() as isize)) =
                    num(o, c"width".as_ptr().cast_mut());
            }
            if k != 4
                && k < 6
                && num(o, c"tread".as_ptr().cast_mut()) != num(before, c"tread".as_ptr().cast_mut())
            {
                (*preset).tread = num(o, c"tread".as_ptr().cast_mut());
            }
            if k != 7
                && k != 4
                && !is(
                    before,
                    c"rails".as_ptr().cast_mut(),
                    text(o, c"rails".as_ptr().cast_mut()),
                )
            {
                snprintf(
                    &raw mut (*preset).rails as *mut i8,
                    size_of::<[i8; 8]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(o, c"rails".as_ptr().cast_mut()),
                );
            }
            if k != 7
                && !is(
                    before,
                    c"railStyle".as_ptr().cast_mut(),
                    text(o, c"railStyle".as_ptr().cast_mut()),
                )
            {
                snprintf(
                    &raw mut (*preset).style as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%s".as_ptr().cast_mut(),
                    text(o, c"railStyle".as_ptr().cast_mut()),
                );
            }
        }
        if staged.is_null() {
            update_ui();
            redraw();
        }
    }
    drop(before);
    drop(o);
    return ok;
}

unsafe fn stair_options(shape_only: bool) -> bool {
    return stair_options_for(
        null_mut::<c_void>(),
        app.stair_kind,
        shape_only,
        null_mut::<Json>(),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairDefaults {
    pub shape: *mut Json,
    pub edited: bool,
    pub reset: bool,
}
static mut stair_fields: [Setting; 12] = unsafe {
    [Setting { page: wide_ptr!("Stairs"), path: c"stairs.width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 36.0f64, min: 12.0f64, max: 240.0f64, ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"stairs.tread".as_ptr().cast_mut(), label: wide_ptr!("Tread depth"), type_: POSITIVE, initial: 10.5f64, min: 4.0f64, max: 30.0f64, ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"stairs.nosing".as_ptr().cast_mut(), label: wide_ptr!("Nosing"), type_: DISTANCE, initial: 1.0f64, min: 0.0f64, max: 3.0f64, ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"stairs.stringers".as_ptr().cast_mut(), label: wide_ptr!("Stringers"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"closed=Closed|open=Open|center=Center".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"stairs.railHeight".as_ptr().cast_mut(), label: wide_ptr!("Railing height"), type_: POSITIVE, initial: 36.0f64, min: 24.0f64, max: 60.0f64, ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"stairs.railStyle".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"_shape".as_ptr().cast_mut(), label: wide_ptr!("Direction and landing"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"New Shaped Staircase...".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Stairs"), path: c"_resetStairs".as_ptr().cast_mut(), label: wide_ptr!("Stairs and ramps"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Reset Stair Defaults".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Fit"), path: c"stairs.targetRiser".as_ptr().cast_mut(), label: wide_ptr!("Preferred riser"), type_: POSITIVE, initial: 6.75f64, min: 1.0f64, max: 30.0f64, ..zeroed() }, Setting { page: wide_ptr!("Fit"), path: c"stairs.maxRiser".as_ptr().cast_mut(), label: wide_ptr!("Maximum riser"), type_: POSITIVE, initial: 7.75f64, min: 1.0f64, max: 30.0f64, ..zeroed() }, Setting { page: wide_ptr!("Fit"), path: c"stairs.minTread".as_ptr().cast_mut(), label: wide_ptr!("Minimum tread"), type_: POSITIVE, initial: 10.0f64, min: 4.0f64, max: 30.0f64, ..zeroed() }, Setting { page: wide_ptr!("Fit"), path: c"stairs.headroom".as_ptr().cast_mut(), label: wide_ptr!("Headroom"), type_: POSITIVE, initial: 80.0f64, min: 1.0f64, max: 300.0f64, ..zeroed() }]
};
unsafe fn stair_choice(field0: *mut Setting) -> *mut i8 {
    return if strcmp((*field0).path, c"stairs.stringers".as_ptr().cast_mut()) == 0 {
        c"closed".as_ptr().cast_mut()
    } else {
        c"balusters".as_ptr().cast_mut()
    };
}

unsafe extern "C" fn edit_stair_defaults(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut StairDefaults = context as *mut StairDefaults;
    if (flag(changes, c"_shape".as_ptr().cast_mut()) as i32) != 0
        && (stair_options_for(h, 2, true, (*d).shape) as i32) != 0
    {
        (*d).edited = true;
    }
    if !flag(changes, c"_resetStairs".as_ptr().cast_mut()) {
        return;
    }
    (*d).reset = true;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
            {
                let f: *mut Setting = (&raw mut stair_fields as *mut Setting).offset(i as isize);
                if (*f).type_ == ACTION_FIELD {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (*f).type_ == CHOICE {
                    setstr(changes, (*f).path, stair_choice(f));
                } else {
                    setnum(changes, (*f).path, (*f).initial);
                }
                refresh_inspector_field(h, (*f).path);
            }
            i += 1;
        }
    }
}

unsafe fn stair_defaults() {
    let settings0: *mut Json = settings(plan());
    let draft: *mut Json = node(OBJECT);
    let shape: *mut Json = get(app.prefs, c"stairs.newShaped".as_ptr().cast_mut());
    put(
        draft,
        c"stairs".as_ptr().cast_mut(),
        copy(get(settings0, c"stairs".as_ptr().cast_mut())),
    );
    let mut context: StairDefaults = StairDefaults {
        shape: if !shape.is_null() && (*shape).kind == OBJECT {
            copy(shape)
        } else {
            node(OBJECT)
        },
        ..zeroed()
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Stair and Ramp Defaults"),
        target: draft,
        fields: &raw mut stair_fields as *mut Setting,
        count: ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32),
        context: &raw mut context as *mut c_void,
        on_edit: edit_stair_defaults as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let stairs: *mut Json = get(draft, c"stairs".as_ptr().cast_mut());
        if context.reset {
            {
                let mut i: i32 = 0;
                'cycle1: while (i < ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32)) {
                    {
                        let f: *mut Setting =
                            (&raw mut stair_fields as *mut Setting).offset(i as isize);
                        let value: *mut Json = property(draft, (*f).path);
                        if value.is_null() || (*f).type_ == ACTION_FIELD {
                            {
                                i += 1;
                                continue 'cycle1;
                            }
                        }
                        if (if (*f).type_ == CHOICE {
                            ((strcmp(str(value), stair_choice(f)) == 0) as i32)
                        } else {
                            (((*value).number == (*f).initial) as i32)
                        }) != 0
                        {
                            unset(stairs, (*value).key);
                        }
                    }
                    i += 1;
                }
            }
        }
        if count(stairs) != 0 {
            put(settings0, c"stairs".as_ptr().cast_mut(), copy(stairs));
        } else {
            unset(settings0, c"stairs".as_ptr().cast_mut());
        }
        if context.edited {
            put(
                app.prefs,
                c"stairs.newShaped".as_ptr().cast_mut(),
                copy(context.shape),
            );
            preferences_save();
        }
        changed(true);
    }
    drop(context.shape);
    drop(draft);
}

#[no_mangle]
pub unsafe extern "C" fn stair_command(cmd: i32) -> bool {
    if (cmd >= STAIR_KIND
        && cmd < STAIR_KIND + ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32))
    {
        start_variant(STAIR, cmd, null_mut::<Json>());
        app.stair_kind = cmd - STAIR_KIND;
        if (app.stair_kind == 1 || app.stair_kind == 2)
            && !flag(
                get(app.prefs, c"stairs.newShaped".as_ptr().cast_mut()),
                c"onlyOnDoubleClick".as_ptr().cast_mut(),
            )
            && !app.main.is_null()
            && !stair_options(true)
        {
            set_tool(SELECT_TOOL);
        }
        update_ui();
        redraw();
        return true;
    }
    if cmd == NEW_SHAPED_STAIR {
        if app.tool == STAIR && (app.stair_kind == 1 || app.stair_kind == 2) {
            stair_options(true);
        }
        return true;
    }
    if cmd == NEW_STAIR_OPTIONS || cmd == RESET_STAIR_OPTIONS {
        if app.tool == STAIR {
            if cmd == NEW_STAIR_OPTIONS {
                stair_options(false);
            } else {
                let mut defaults: StairPreset = zeroed::<StairPreset>();
                memcpy(
                    (&raw mut defaults.rotation as *mut f64) as *mut c_void,
                    (&raw mut app.stair_preset.rotation as *mut f64) as *mut c_void,
                    size_of::<[f64; 9]>(),
                );
                app.stair_preset = defaults;
                update_ui();
                redraw();
            }
        }
        return true;
    }
    if cmd == STAIR_DEFAULTS {
        stair_defaults();
        return true;
    }
    if cmd == DRAW_RAILING {
        start_variant(HALF_WALL, DRAW_RAILING, null_mut::<Json>());
        return true;
    }
    if cmd == STAIR_DOWN {
        app.stair_down = !app.stair_down;
        update_ui();
        redraw();
        return true;
    }
    if cmd != MAKE_WELL && cmd != ADD_STAIR_BREAK && cmd != REMOVE_STAIR_BREAK {
        return false;
    }
    let p: *mut Json = plan();
    let o: *mut Json = app.sel;
    if o.is_null()
        || find_id(get(p, c"stairs".as_ptr().cast_mut()), id(o)) != o
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32) != 0
    {
        notice(wide_ptr!("Select a flight of stairs first."));
        return true;
    }
    if cmd == MAKE_WELL {
        let layout: StairLayout = stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
        if layout.upper.is_null() || (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0 {
            notice(wide_ptr!("Choose stairs that rise toward an upper floor."));
            return true;
        }
        if !option(o, c"autoStairwell".as_ptr().cast_mut(), true) {
            notice(wide_ptr!("This stair already has a manual stairwell."));
            return true;
        }
        if !needs_stairwell(p, o, layout) {
            if !item_locked(o) {
                notice(wide_ptr!(
                    "This stair does not need an opening in the floor above."
                ));
            }
            return true;
        }
        changed(create_stairwell(p, o));
        return true;
    }
    let mut edited: bool = false;
    {
        let mut i: i32 = 0;
        'cycle1: while i < selection_count() {
            {
                let st: *mut Json = selected_at(i);
                if (item_locked(st) as i32) != 0
                    || !(strcmp(entity_group(p, st), c"stairs".as_ptr().cast_mut()) == 0)
                    || (is(
                        st,
                        c"type".as_ptr().cast_mut(),
                        c"landing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(st, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut()) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if cmd == REMOVE_STAIR_BREAK {
                    setbool(st, c"breakline".as_ptr().cast_mut(), false);
                } else {
                    unset(st, c"breakline".as_ptr().cast_mut());
                }
                edited = true;
            }
            i += 1;
        }
    }
    if edited {
        changed(true);
    }
    return true;
}

static mut rail_finishes: [Setting; 5] = unsafe {
    [
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.rail".as_ptr().cast_mut(),
            label: wide_ptr!("Handrail"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.baluster".as_ptr().cast_mut(),
            label: wide_ptr!("Balusters or cables"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.newel".as_ptr().cast_mut(),
            label: wide_ptr!("Newel posts"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.panel".as_ptr().cast_mut(),
            label: wide_ptr!("Panels or half-wall"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"_clear".as_ptr().cast_mut(),
            label: wide_ptr!("Restore original materials"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ]
};
unsafe fn railing_dialog(o: *mut Json) {
    let mut f: [Setting; 12] = [Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial: 36.0f64, min: 1.0f64, max: 300.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"thickness".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial: 3.5f64, min: 0.5f64, max: 48.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"railStyle".as_ptr().cast_mut(), label: wide_ptr!("Railing style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"newelSpacing".as_ptr().cast_mut(), label: wide_ptr!("Post spacing (0 for ends)"), type_: DISTANCE, initial: 72.0f64, min: 0.0f64, max: 480.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"balusterSpacing".as_ptr().cast_mut(), label: wide_ptr!("Baluster spacing"), type_: POSITIVE, initial: 4.0f64, min: 1.0f64, max: 72.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"noRoomDef".as_ptr().cast_mut(), label: wide_ptr!("Ignore for room detection"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Label"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"newels".as_ptr().cast_mut(), label: wide_ptr!("Newel posts"), type_: CHECK_BOX, initial: 1.0f64, ..zeroed() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"newelWidth".as_ptr().cast_mut(), label: wide_ptr!("Newel width"), type_: POSITIVE, initial: rail_post_width(o), min: 1.0f64, max: 12.0f64, ..zeroed() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"balusterWidth".as_ptr().cast_mut(), label: wide_ptr!("Baluster width"), type_: POSITIVE, initial: 1.25f64, min: 0.5f64, max: 6.0f64, ..zeroed() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"handrailWidth".as_ptr().cast_mut(), label: wide_ptr!("Handrail width"), type_: POSITIVE, initial: 2.5f64, min: 1.0f64, max: 8.0f64, ..zeroed() }, Setting { page: wide_ptr!("Posts and Rails"), path: c"handrailHeight".as_ptr().cast_mut(), label: wide_ptr!("Handrail height"), type_: POSITIVE, initial: 1.75f64, min: 0.75f64, max: 8.0f64, ..zeroed() }];
    let t: *mut Json = copy(o);
    setstr(t, c"railStyle".as_ptr().cast_mut(), rail_style(o));
    let mut fields: [Setting; 18] = [zeroed::<Setting>(); 18];
    memcpy(
        (&raw mut fields as *mut Setting) as *mut c_void,
        (&raw mut f as *mut Setting) as *mut c_void,
        size_of::<[Setting; 12]>(),
    );
    let mut n: i32 = ((size_of::<[Setting; 12]>() / size_of::<Setting>()) as i32);
    let mut gaps: [Range1; 256] = [zeroed::<Range1>(); 256];
    let total: i32 = rail_gaps(
        plan(),
        o,
        &raw mut gaps as *mut Range1,
        ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
    );
    let mut info: [i8; 512] = [0; 512];
    if total != 0 {
        {
            let mut j: i32 = 0;
            'cycle1: while j < total {
                {
                    let used: usize = strlen(&raw mut info as *mut i8);
                    if used + 70usize > size_of::<[i8; 512]>() {
                        strcat(&raw mut info as *mut i8, c", ...".as_ptr().cast_mut());
                        break 'cycle1;
                    }
                    let mut length0: [i8; 64] = [0; 64];
                    plan_length(
                        &raw mut length0 as *mut i8,
                        (*(&raw mut gaps as *mut Range1).offset(j as isize)).hi
                            - (*(&raw mut gaps as *mut Range1).offset(j as isize)).lo,
                        plan(),
                    );
                    snprintf(
                        (&raw mut info as *mut i8).offset(used as isize),
                        size_of::<[i8; 512]>() - used,
                        c"%s%s".as_ptr().cast_mut(),
                        if j != 0 {
                            c", ".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                        &raw mut length0 as *mut i8,
                    );
                }
                j += 1;
            }
        }
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Posts and Rails"),
            path: c"_railGaps".as_ptr().cast_mut(),
            label: wide_ptr!("Stair openings"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..zeroed()
        };
    }
    memcpy(
        (&raw mut fields as *mut Setting).offset(n as isize) as *mut c_void,
        (&raw mut rail_finishes as *mut Setting) as *mut c_void,
        size_of::<[Setting; 5]>(),
    );
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Railing Specification"),
        target: t,
        fields: &raw mut fields as *mut Setting,
        count: (n + ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32)),
        ..zeroed()
    };
    if inspect_finishes(&raw mut ui, o) {
        merge_fields(o, t);
        changed(true);
    }
    drop(t);
}

#[no_mangle]
pub unsafe extern "C" fn stair_specification(o: *mut Json) -> bool {
    if o.is_null() {
        return false;
    }
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"railing".as_ptr().cast_mut(),
    ) {
        railing_dialog(o);
        return true;
    }
    if find_id(get(plan(), c"stairs".as_ptr().cast_mut()), id(o)) != o {
        return false;
    }
    let mut l: StairLayout = stair_layout(plan(), o, null_mut::<c_void>(), null_mut::<c_void>());
    let ramp: bool = is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut());
    let platform: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    );
    let regular: bool = !ramp && !platform;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let arc: bool = (spiral as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"curved".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
    let winder: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"winder".as_ptr().cast_mut(),
    );
    let split: bool = (u as i32) != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut()) as i32) != 0
        || (winder as i32) != 0;
    let t: *mut Json = copy(o);
    let mut key: [*mut i8; 5] = [
        c"bottom".as_ptr().cast_mut(),
        c"rise".as_ptr().cast_mut(),
        c"risers".as_ptr().cast_mut(),
        c"split".as_ptr().cast_mut(),
        c"breakAt".as_ptr().cast_mut(),
    ];
    let mut automatic: [*mut i8; 5] = [
        c"autoBottom".as_ptr().cast_mut(),
        c"autoRise".as_ptr().cast_mut(),
        c"autoCount".as_ptr().cast_mut(),
        c"autoSplit".as_ptr().cast_mut(),
        c"autoBreak".as_ptr().cast_mut(),
    ];
    let mut initial: [f64; 5] = [
        l.base,
        l.rise,
        l.risers as f64,
        fmax(1.0f64, floor((l.risers as f64) * 0.5f64)),
        if (l.has_break as i32) != 0 {
            l.break_at
        } else {
            (l.path * 0.5f64)
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            {
                let missing: bool =
                    get(o, *(&raw mut key as *mut *mut i8).offset(i as isize)).is_null();
                setbool(
                    t,
                    *(&raw mut automatic as *mut *mut i8).offset(i as isize),
                    missing,
                );
                if missing {
                    setnum(
                        t,
                        *(&raw mut key as *mut *mut i8).offset(i as isize),
                        *(&raw mut initial as *mut f64).offset(i as isize),
                    );
                }
            }
            i += 1;
        }
    }
    setstr(
        t,
        c"above".as_ptr().cast_mut(),
        if (is(
            o,
            c"displayAbove".as_ptr().cast_mut(),
            c"always".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"always".as_ptr().cast_mut()
        } else {
            (if (option(o, c"displayAbove".as_ptr().cast_mut(), true) as i32) != 0 {
                c"auto".as_ptr().cast_mut()
            } else {
                c"never".as_ptr().cast_mut()
            })
        },
    );
    let mut f: [Setting; 101] = [zeroed::<Setting>(); 101];
    let mut n: i32 = 0;
    if regular {
        setstr(
            t,
            c"_shape".as_ptr().cast_mut(),
            text(o, c"type".as_ptr().cast_mut()),
        );
        (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("General"), path: c"_shape".as_ptr().cast_mut(), label: wide_ptr!("Shape"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"straight=Straight|l=L-shaped (landing)|winder=L-shaped (winders)|u=U-shaped|spiral=Spiral|curved=Curved".as_ptr().cast_mut(), ..zeroed() };
    }
    if !platform {
        setbool(t, c"_lock".as_ptr().cast_mut(), app.stair_lock_top);
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"_lock".as_ptr().cast_mut(),
            label: wide_ptr!("Lock top position"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"_reverse".as_ptr().cast_mut(),
            label: wide_ptr!("Reverse direction"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"width".as_ptr().cast_mut(),
        label: wide_ptr!("Width"),
        type_: POSITIVE,
        initial: 36.0f64,
        min: 12.0f64,
        max: 240.0f64,
        ..zeroed()
    };
    if !regular {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"length".as_ptr().cast_mut(),
            label: wide_ptr!("Length"),
            type_: POSITIVE,
            initial: (if (platform as i32) != 0 { 39 } else { 360 }) as f64,
            min: 12.0f64,
            max: 1200.0f64,
            ..zeroed()
        };
    }
    if !platform {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"down".as_ptr().cast_mut(),
            label: wide_ptr!("Down from this floor"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    if (split as i32) != 0 || (arc as i32) != 0 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("General"),
            path: c"turn".as_ptr().cast_mut(),
            label: wide_ptr!("Turn"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"right=Right|left=Left".as_ptr().cast_mut(),
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"x".as_ptr().cast_mut(),
        label: wide_ptr!("X"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -1000000.0f64,
        max: 1000000.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"y".as_ptr().cast_mut(),
        label: wide_ptr!("Y"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -1000000.0f64,
        max: 1000000.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"rotation".as_ptr().cast_mut(),
        label: wide_ptr!("Rotation (degrees)"),
        type_: DEGREES,
        initial: 0.0f64,
        min: -360i32 as f64,
        max: 360.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("General"),
        path: c"label".as_ptr().cast_mut(),
        label: wide_ptr!("Label"),
        type_: LABEL,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Heights"),
        path: c"autoBottom".as_ptr().cast_mut(),
        label: wide_ptr!("Automatic bottom"),
        type_: CHECK_BOX,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Heights"),
        path: c"bottom".as_ptr().cast_mut(),
        label: wide_ptr!("Bottom elevation"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -1000000.0f64,
        max: 1000000.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Heights"),
        path: c"autoRise".as_ptr().cast_mut(),
        label: wide_ptr!("Automatic rise"),
        type_: CHECK_BOX,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Heights"),
        path: c"rise".as_ptr().cast_mut(),
        label: wide_ptr!("Total rise"),
        type_: POSITIVE,
        initial: 0.0f64,
        min: 1.0f64,
        max: 600.0f64,
        ..zeroed()
    };
    if regular {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Heights"),
            path: c"autoCount".as_ptr().cast_mut(),
            label: wide_ptr!("Best fit"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Heights"),
            path: c"risers".as_ptr().cast_mut(),
            label: wide_ptr!("Number of risers"),
            type_: INTEGER,
            initial: 0.0f64,
            min: (if (winder as i32) != 0 {
                5
            } else {
                (if (split as i32) != 0 { 3 } else { 2 })
            }) as f64,
            max: 80.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Heights"),
            path: c"treadLock".as_ptr().cast_mut(),
            label: wide_ptr!("When resizing"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic treads|depth=Keep tread depth|count=Keep tread count"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Treads"),
            path: c"tread".as_ptr().cast_mut(),
            label: wide_ptr!("Tread depth"),
            type_: POSITIVE,
            initial: 10.5f64,
            min: 4.0f64,
            max: 30.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Treads"),
            path: c"nosing".as_ptr().cast_mut(),
            label: wide_ptr!("Nosing"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 3.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Treads"),
            path: c"treadThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Tread thickness"),
            type_: POSITIVE,
            initial: 1.0f64,
            min: 0.5f64,
            max: 4.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Treads"),
            path: c"nosingAtTop".as_ptr().cast_mut(),
            label: wide_ptr!("Nosing at top"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Treads"),
            path: c"riserAtTop".as_ptr().cast_mut(),
            label: wide_ptr!("Riser at top"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Treads"),
            path: c"openRisers".as_ptr().cast_mut(),
            label: wide_ptr!("Open risers"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        if arc {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Treads"),
                path: c"innerRadius".as_ptr().cast_mut(),
                label: wide_ptr!("Inner radius"),
                type_: POSITIVE,
                initial: if (spiral as i32) != 0 {
                    2.25f64
                } else {
                    48.0f64
                },
                min: (if (spiral as i32) != 0 { 1 } else { 6 }) as f64,
                max: 600.0f64,
                ..zeroed()
            };
        }
        if spiral {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Treads"),
                path: c"treadAngle".as_ptr().cast_mut(),
                label: wide_ptr!("Degrees per tread"),
                type_: REAL_VALUE,
                initial: 30.0f64,
                min: 10.0f64,
                max: 60.0f64,
                ..zeroed()
            };
        }
        if split {
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Landing"),
                path: c"autoSplit".as_ptr().cast_mut(),
                label: wide_ptr!("Balance flights"),
                type_: CHECK_BOX,
                ..zeroed()
            };
            (*(&raw mut f as *mut Setting).offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = Setting {
                page: wide_ptr!("Landing"),
                path: c"split".as_ptr().cast_mut(),
                label: wide_ptr!("First flight risers"),
                type_: INTEGER,
                initial: 0.0f64,
                min: 1.0f64,
                max: 80.0f64,
                ..zeroed()
            };
            if u {
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Landing"),
                    path: c"gap".as_ptr().cast_mut(),
                    label: wide_ptr!("Gap"),
                    type_: DISTANCE,
                    initial: 4.0f64,
                    min: 0.0f64,
                    max: 120.0f64,
                    ..zeroed()
                };
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Landing"),
                    path: c"splitLanding".as_ptr().cast_mut(),
                    label: wide_ptr!("Split landing"),
                    type_: CHECK_BOX,
                    ..zeroed()
                };
            }
        }
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Style"),
            path: c"stringers".as_ptr().cast_mut(),
            label: wide_ptr!("Stringers"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"closed=Closed|open=Open|center=Center".as_ptr().cast_mut(),
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Style"),
            path: c"stringerAbove".as_ptr().cast_mut(),
            label: wide_ptr!("Above nosing"),
            type_: DISTANCE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 12.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Style"),
            path: c"stringerBelow".as_ptr().cast_mut(),
            label: wide_ptr!("Below tread"),
            type_: POSITIVE,
            initial: 11.0f64,
            min: 1.0f64,
            max: 24.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Style"),
            path: c"runnerWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Runner width (0 for none)"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 240.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Style"),
            path: c"runnerTucked".as_ptr().cast_mut(),
            label: wide_ptr!("Tuck runner"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Style"),
        path: c"openUnderneath".as_ptr().cast_mut(),
        label: wide_ptr!("Open underneath"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Style"),
        path: c"skirtInset".as_ptr().cast_mut(),
        label: wide_ptr!("Skirt inset"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -6i32 as f64,
        max: 119.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Railing"),
        path: c"railLeft".as_ptr().cast_mut(),
        label: if (platform as i32) != 0 {
            wide_ptr!("Rail open edges")
        } else {
            wide_ptr!("Left railing")
        },
        type_: CHECK_BOX,
        initial: (!platform as i32) as f64,
        ..zeroed()
    };
    if !platform {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Railing"),
            path: c"railRight".as_ptr().cast_mut(),
            label: wide_ptr!("Right railing"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Railing"),
            path: c"wallRailLeft".as_ptr().cast_mut(),
            label: wide_ptr!("Left wall handrail"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Railing"),
            path: c"wallRailRight".as_ptr().cast_mut(),
            label: wide_ptr!("Right wall handrail"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Railing"),
            path: c"railHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Rail height"),
            type_: POSITIVE,
            initial: 36.0f64,
            min: 24.0f64,
            max: 60.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Railing"),
            path: c"railOpenings".as_ptr().cast_mut(),
            label: wide_ptr!("Open intersecting rails"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Railing"),
        path: c"railStyle".as_ptr().cast_mut(),
        label: wide_ptr!("Infill"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options:
            c"balusters=Balusters|open=Open|middle=Middle rail|solid=Solid|glass=Glass|cable=Cable"
                .as_ptr()
                .cast_mut(),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Railing"),
        path: c"landingRailHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Landing rail height"),
        type_: POSITIVE,
        initial: 36.0f64,
        min: 24.0f64,
        max: 60.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Railing"),
        path: c"railOffset".as_ptr().cast_mut(),
        label: wide_ptr!("Rail offset"),
        type_: DISTANCE,
        initial: 0.0f64,
        min: -6i32 as f64,
        max: 12.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"newels".as_ptr().cast_mut(),
        label: wide_ptr!("Newels"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"newelWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Newel width"),
        type_: POSITIVE,
        initial: 3.5f64,
        min: 1.0f64,
        max: 12.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"balusterWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Baluster width"),
        type_: POSITIVE,
        initial: 1.25f64,
        min: 0.5f64,
        max: 6.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"balustersPerTread".as_ptr().cast_mut(),
        label: wide_ptr!("Balusters per tread"),
        type_: INTEGER,
        initial: 2.0f64,
        min: 1.0f64,
        max: 4.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"handrailWidth".as_ptr().cast_mut(),
        label: wide_ptr!("Handrail width"),
        type_: POSITIVE,
        initial: 2.5f64,
        min: 1.0f64,
        max: 8.0f64,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Posts and Rails"),
        path: c"handrailHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Handrail height"),
        type_: POSITIVE,
        initial: 1.75f64,
        min: 0.75f64,
        max: 8.0f64,
        ..zeroed()
    };
    if platform {
        let mut edges: [*mut i8; 4] = [
            c"railEdges.edge:0".as_ptr().cast_mut(),
            c"railEdges.edge:1".as_ptr().cast_mut(),
            c"railEdges.edge:2".as_ptr().cast_mut(),
            c"railEdges.edge:3".as_ptr().cast_mut(),
        ];
        let mut names: [*mut u16; 4] = [
            wide_ptr!("Front"),
            wide_ptr!("Right"),
            wide_ptr!("Back"),
            wide_ptr!("Left"),
        ];
        {
            let mut i: i32 = 0;
            while i < 4 {
                (*(&raw mut f as *mut Setting).offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Setting {
                    page: wide_ptr!("Edges"),
                    path: *(&raw mut edges as *mut *mut i8).offset(i as isize),
                    label: *(&raw mut names as *mut *mut u16).offset(i as isize),
                    type_: CHOICE,
                    initial: 0.0f64,
                    min: 0.0f64,
                    max: 0.0f64,
                    options: c"auto=Automatic|on=On|off=Off".as_ptr().cast_mut(),
                    ..zeroed()
                };
                i += 1;
            }
        }
    } else {
        let mut keys: [[*mut i8; 2]; 8] = [
            [
                c"railEdges.left:f1".as_ptr().cast_mut(),
                c"railEdges.right:f1".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:f2".as_ptr().cast_mut(),
                c"railEdges.right:f2".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:land-side".as_ptr().cast_mut(),
                c"railEdges.right:land-side".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:land-back".as_ptr().cast_mut(),
                c"railEdges.right:land-back".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:land-far".as_ptr().cast_mut(),
                c"railEdges.right:land-far".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:gap".as_ptr().cast_mut(),
                c"railEdges.right:gap".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:winders".as_ptr().cast_mut(),
                c"railEdges.right:winders".as_ptr().cast_mut(),
            ],
            [
                c"railEdges.left:arc".as_ptr().cast_mut(),
                c"railEdges.right:arc".as_ptr().cast_mut(),
            ],
        ];
        let mut names: [*mut u16; 8] = [
            wide_ptr!("First flight"),
            wide_ptr!("Second flight"),
            wide_ptr!("Landing side"),
            wide_ptr!("Landing back"),
            wide_ptr!("Landing far side"),
            wide_ptr!("Gap"),
            wide_ptr!("Winders"),
            wide_ptr!("Arc"),
        ];
        let mut shown: [bool; 8] = [
            !arc,
            split,
            (split as i32) != 0 && !winder,
            (split as i32) != 0 && !winder,
            u,
            u,
            winder,
            arc,
        ];
        {
            let mut j: i32 = 0;
            while j < 2 {
                {
                    let mut i: i32 = 0;
                    while (i
                        < ((size_of::<[[*mut i8; 2]; 8]>() / size_of::<[*mut i8; 2]>()) as i32))
                    {
                        if *(&raw mut shown as *mut bool).offset(i as isize) {
                            (*(&raw mut f as *mut Setting).offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = Setting {
                                page: if j != 0 {
                                    wide_ptr!("Right Edges")
                                } else {
                                    wide_ptr!("Left Edges")
                                },
                                path: *((&raw mut keys as *mut [*mut i8; 2]).offset(i as isize)
                                    as *mut *mut i8)
                                    .offset(j as isize),
                                label: *(&raw mut names as *mut *mut u16).offset(i as isize),
                                type_: CHOICE,
                                initial: 0.0f64,
                                min: 0.0f64,
                                max: 0.0f64,
                                options: c"auto=Automatic|on=On|off=Off".as_ptr().cast_mut(),
                                ..zeroed()
                            };
                        }
                        i += 1;
                    }
                }
                j += 1;
            }
        }
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Plan Display"),
        path: c"above".as_ptr().cast_mut(),
        label: wide_ptr!("Floor above"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: c"auto=Automatic|always=Always|never=Never"
            .as_ptr()
            .cast_mut(),
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Plan Display"),
        path: c"autoStairwell".as_ptr().cast_mut(),
        label: wide_ptr!("Cut stairwell"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    if regular {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"showWalkline".as_ptr().cast_mut(),
            label: wide_ptr!("Show walkline"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"walkline".as_ptr().cast_mut(),
            label: wide_ptr!("Walkline inset"),
            type_: POSITIVE,
            initial: 12.0f64,
            min: 1.0f64,
            max: 240.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakline".as_ptr().cast_mut(),
            label: wide_ptr!("Breakline"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"autoBreak".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic break"),
            type_: CHECK_BOX,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakAt".as_ptr().cast_mut(),
            label: wide_ptr!("Distance from start"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 1200.0f64,
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakAfter".as_ptr().cast_mut(),
            label: wide_ptr!("After break"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"normal=Normal|outline=Outline|nothing=Nothing"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Plan Display"),
            path: c"breakBefore".as_ptr().cast_mut(),
            label: wide_ptr!("Before on floor above"),
            type_: CHOICE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"normal=Normal|outline=Outline|nothing=Nothing"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Materials"),
        path: c"_finish.tread".as_ptr().cast_mut(),
        label: if (ramp as i32) != 0 {
            wide_ptr!("Ramp surface")
        } else {
            (if (platform as i32) != 0 {
                wide_ptr!("Landing surface")
            } else {
                wide_ptr!("Treads")
            })
        },
        type_: CHOICE,
        ..zeroed()
    };
    if !ramp {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.riser".as_ptr().cast_mut(),
            label: wide_ptr!("Risers"),
            type_: CHOICE,
            ..zeroed()
        };
    }
    if !platform && !spiral {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.stringer".as_ptr().cast_mut(),
            label: wide_ptr!("Stringers and skirts"),
            type_: CHOICE,
            ..zeroed()
        };
    }
    if regular {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Materials"),
            path: c"_finish.runner".as_ptr().cast_mut(),
            label: wide_ptr!("Runner"),
            type_: CHOICE,
            ..zeroed()
        };
    }
    memcpy(
        (&raw mut f as *mut Setting).offset(n as isize) as *mut c_void,
        (&raw mut rail_finishes as *mut Setting) as *mut c_void,
        size_of::<[Setting; 5]>(),
    );
    n += ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32);
    let mut title: [u16; 180] = [0; 180];
    if regular {
        swprintf(
            &raw mut title as *mut u16,
            (((size_of::<[u16; 180]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("Stair Specification (%d risers, %.2f in each)%ls"),
            l.risers,
            l.riser,
            if (l.high_riser as i32) != 0 {
                wide_ptr!(" - High risers")
            } else {
                (if (l.short_tread as i32) != 0 {
                    wide_ptr!(" - Short treads")
                } else {
                    wide_ptr!("")
                })
            },
        );
    } else {
        wcscpy(
            &raw mut title as *mut u16,
            if (platform as i32) != 0 {
                wide_ptr!("Landing Specification")
            } else {
                wide_ptr!("Ramp Specification")
            },
        );
    }
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: t,
        fields: &raw mut f as *mut Setting,
        count: n,
        ..zeroed()
    };
    if inspect_finishes(&raw mut ui, o) {
        if platform {
            setbool(
                t,
                c"railRight".as_ptr().cast_mut(),
                flag(t, c"railLeft".as_ptr().cast_mut()),
            );
        }
        if is(
            t,
            c"above".as_ptr().cast_mut(),
            c"always".as_ptr().cast_mut(),
        ) {
            setstr(
                t,
                c"displayAbove".as_ptr().cast_mut(),
                c"always".as_ptr().cast_mut(),
            );
        } else if is(
            t,
            c"above".as_ptr().cast_mut(),
            c"never".as_ptr().cast_mut(),
        ) {
            setbool(t, c"displayAbove".as_ptr().cast_mut(), false);
        } else {
            unset(t, c"displayAbove".as_ptr().cast_mut());
            unset(o, c"displayAbove".as_ptr().cast_mut());
        }
        unset(t, c"above".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                {
                    if ((flag(t, *(&raw mut automatic as *mut *mut i8).offset(i as isize)) as i32)
                        != 0
                        && fabs(
                            num(t, *(&raw mut key as *mut *mut i8).offset(i as isize))
                                - number(
                                    o,
                                    *(&raw mut key as *mut *mut i8).offset(i as isize),
                                    *(&raw mut initial as *mut f64).offset(i as isize),
                                ),
                        ) < 0.0001f64)
                    {
                        unset(t, *(&raw mut key as *mut *mut i8).offset(i as isize));
                        unset(o, *(&raw mut key as *mut *mut i8).offset(i as isize));
                    }
                    unset(t, *(&raw mut automatic as *mut *mut i8).offset(i as isize));
                }
                i += 1;
            }
        }
        if is(
            t,
            c"treadLock".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        ) {
            unset(t, c"treadLock".as_ptr().cast_mut());
            unset(o, c"treadLock".as_ptr().cast_mut());
        }
        let edges: *mut Json = get(t, c"railEdges".as_ptr().cast_mut());
        {
            let mut i: i32 = count(edges) - 1;
            while i >= 0 {
                if strcmp(str(at(edges, i)), c"auto".as_ptr().cast_mut()) == 0 {
                    remove_at(edges, i);
                }
                i -= 1;
            }
        }
        if count(edges) == 0 {
            unset(o, c"railEdges".as_ptr().cast_mut());
            unset(t, c"railEdges".as_ptr().cast_mut());
        }
        if num(t, c"runnerWidth".as_ptr().cast_mut()) > num(t, c"width".as_ptr().cast_mut()) {
            setnum(
                t,
                c"runnerWidth".as_ptr().cast_mut(),
                num(t, c"width".as_ptr().cast_mut()),
            );
        }
        if num(t, c"skirtInset".as_ptr().cast_mut())
            > num(t, c"width".as_ptr().cast_mut()) * 0.5f64 - 1.0f64
        {
            setnum(
                t,
                c"skirtInset".as_ptr().cast_mut(),
                num(t, c"width".as_ptr().cast_mut()) * 0.5f64 - 1.0f64,
            );
        }
        let lock_top: bool = !platform && (flag(t, c"_lock".as_ptr().cast_mut()) as i32) != 0;
        if !platform {
            app.stair_lock_top = lock_top;
        }
        let moved: bool = dist(xy(t), xy(o)) > 0.0001f64;
        if regular {
            convert_stair(plan(), t, text(t, c"_shape".as_ptr().cast_mut()));
        }
        if flag(t, c"_reverse".as_ptr().cast_mut()) {
            reverse_stair(plan(), t);
        }
        if (lock_top as i32) != 0 && !moved {
            let mut after: StairLayout =
                stair_layout(plan(), t, null_mut::<c_void>(), null_mut::<c_void>());
            let delta: V = mul(
                sub(
                    add(
                        *(&raw mut l.top as *mut V).offset(0isize),
                        *(&raw mut l.top as *mut V).offset(1isize),
                    ),
                    add(
                        *(&raw mut after.top as *mut V).offset(0isize),
                        *(&raw mut after.top as *mut V).offset(1isize),
                    ),
                ),
                0.5f64,
            );
            set_stair_position(t, add(xy(t), delta));
        }
        unset(t, c"_reverse".as_ptr().cast_mut());
        unset(t, c"_shape".as_ptr().cast_mut());
        unset(t, c"_lock".as_ptr().cast_mut());
        let old: Json = *o;
        (*o) = *t;
        (*t) = old;
        changed(true);
    }
    drop(t);
    return true;
}
