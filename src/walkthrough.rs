use crate::*;
unsafe fn blend(a: V, b: V, ta: f64, tb: f64, t: f64) -> V {
    return add(a, mul(sub(b, a), (t - ta) / (tb - ta)));
}

unsafe fn spline(a: V, b: V, c: V, d: V, frac: f64) -> V {
    let t1: f64 = sqrt(dist(a, b));
    let t2: f64 = t1 + sqrt(dist(b, c));
    let t3: f64 = t2 + sqrt(dist(c, d));
    let t: f64 = t1 + frac * (t2 - t1);
    let ab: V = blend(a, b, 0.0f64, t1, t);
    let bc: V = blend(b, c, t1, t2, t);
    let cd: V = blend(c, d, t2, t3, t);
    return blend(
        blend(ab, bc, 0.0f64, t2, t),
        blend(bc, cd, t1, t3, t),
        t1,
        t2,
        t,
    );
}

#[no_mangle]
pub unsafe extern "C" fn release_route(r: *mut Route) {
    free((*r).pts as *mut c_void);
    free((*r).cum as *mut c_void);
    free((*r).feet as *mut c_void);
    free((*r).keys as *mut c_void);
    (*r) = zeroed::<Route>();
}

unsafe fn set_timing(walk: *mut Json, r: *mut Route) -> bool {
    let mut speed: f64 = number(walk, c"speed".as_ptr().cast_mut(), 36.0f64);
    let mut angle: f64 = 0.0f64;
    let mut defaults: [f64; 3] = [
        number(walk, c"eyeHeight".as_ptr().cast_mut(), 60.0f64),
        num(walk, c"pitch".as_ptr().cast_mut()),
        0.0f64,
    ];
    let mut names: [*mut i8; 3] = [
        c"eyeHeight".as_ptr().cast_mut(),
        c"pitch".as_ptr().cast_mut(),
        c"angle".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < (*r).controls {
            {
                let k: *mut Key = (*r).keys.offset(i as isize);
                let key: *mut Json = get((*k).point, c"key".as_ptr().cast_mut());
                let pause: f64 = num(key, c"pause".as_ptr().cast_mut());
                if i != 0 {
                    if speed <= 0.0f64 || speed > 100000.0f64 {
                        return false;
                    }
                    (*r).duration += ((*k).distance - (*k.offset(-1i32 as isize)).distance) / speed;
                }
                (*k).arrival = (*r).duration;
                (*r).duration += clamp(pause, 0.0f64, 86400.0f64);
                (*k).departure = (*r).duration;
                if num(key, c"speed".as_ptr().cast_mut()) > 0.0f64 {
                    speed = num(key, c"speed".as_ptr().cast_mut());
                }
                (*k).speed = speed;
                {
                    let mut h: i32 = 0;
                    while h < 3 {
                        {
                            let mut val: f64 = number(
                                key,
                                *(&raw mut names as *mut *mut i8).offset(h as isize),
                                f32::NAN as f64,
                            );
                            if (fpclassify(2, 1, -1i32, -2i32, 0, val as f64) <= 0 && h == HEADING)
                            {
                                let d: f64 = fmod(val - angle, 360.0f64);
                                angle += (if d > 180.0f64 {
                                    (d - 360.0f64)
                                } else {
                                    (if (d < (-180i32 as f64)) {
                                        (d + 360.0f64)
                                    } else {
                                        d
                                    })
                                });
                                val = angle;
                            }
                            if (!(fpclassify(2, 1, -1i32, -2i32, 0, val as f64) <= 0) && i == 0) {
                                val = *(&raw mut defaults as *mut f64).offset(h as isize);
                            }
                            if (!(fpclassify(2, 1, -1i32, -2i32, 0, val as f64) <= 0)
                                && i == (*r).controls - 1)
                            {
                                val = if ((*r).closed as i32) != 0 {
                                    (*(&raw mut (*(*r).keys.offset(0isize)).value as *mut f64)
                                        .offset(h as isize))
                                } else {
                                    (*(&raw mut defaults as *mut f64).offset(h as isize))
                                };
                            }
                            (*(&raw mut (*k).value as *mut f64).offset(h as isize)) = val;
                        }
                        h += 1;
                    }
                }
            }
            i += 1;
        }
    }
    {
        let mut h: i32 = 0;
        while h < 3 {
            {
                let mut prev: i32 = 0;
                {
                    let mut i: i32 = 1;
                    'cycle4: while i < (*r).controls {
                        {
                            let a: *mut Key = (*r).keys.offset(prev as isize);
                            let b: *mut Key = (*r).keys.offset(i as isize);
                            if !(fpclassify(
                                2,
                                1,
                                -1i32,
                                -2i32,
                                0,
                                *(&raw mut (*b).value as *mut f64).offset(h as isize) as f64,
                            ) <= 0)
                            {
                                {
                                    i += 1;
                                    continue 'cycle4;
                                }
                            }
                            {
                                let mut k: i32 = prev + 1;
                                while k < i {
                                    {
                                        let t: f64 = ((*(*r).keys.offset(k as isize)).distance
                                            - (*a).distance)
                                            / ((*b).distance - (*a).distance);
                                        (*(&raw mut (*(*r).keys.offset(k as isize)).value
                                            as *mut f64)
                                            .offset(h as isize)) =
                                            (*(&raw mut (*a).value as *mut f64).offset(h as isize))
                                                + t * ((*(&raw mut (*b).value as *mut f64)
                                                    .offset(h as isize))
                                                    - (*(&raw mut (*a).value as *mut f64)
                                                        .offset(h as isize)));
                                    }
                                    k += 1;
                                }
                            }
                            prev = i;
                        }
                        i += 1;
                    }
                }
            }
            h += 1;
        }
    }
    return (*r).duration > 0.0f64 && (*r).duration < 10000000.0f64;
}

unsafe fn sample_key(r: *mut Route, t: f64) -> Key {
    let mut a: i32 = 0;
    let mut b: i32 = (*r).controls - 1;
    while b - a > 1 {
        let mid: i32 = (a + b) / 2;
        if ((*(*r).keys.offset(mid as isize)).arrival <= t) {
            a = mid;
        } else {
            b = mid;
        }
    }
    let mut k: Key = *(*r).keys.offset(a as isize);
    let mut next: Key = *(*r).keys.offset(b as isize);
    if t <= k.departure {
        return k;
    }
    if t >= next.arrival {
        return next;
    }
    let f: f64 = (t - k.departure) / (next.arrival - k.departure);
    k.distance += f * (next.distance - k.distance);
    {
        let mut i: i32 = 0;
        while i < 3 {
            *(&raw mut k.value as *mut f64).offset(i as isize) += f
                * ((*(&raw mut next.value as *mut f64).offset(i as isize))
                    - (*(&raw mut k.value as *mut f64).offset(i as isize)));
            i += 1;
        }
    }
    return k;
}

#[no_mangle]
pub unsafe extern "C" fn path_curve(walk: *mut Json, r: *mut Route) -> bool {
    let list: *mut Json = get(walk, c"points".as_ptr().cast_mut());
    if count(list) < 2 || count(list) > 4096 {
        return false;
    }
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        ((count(list) as usize) * size_of::<V>()),
    ) as *mut V);
    (*r).keys = (calloc((count(list) as usize) + 1usize, size_of::<Key>()) as *mut Key);
    if (*r).keys.is_null() {
        free(q as *mut c_void);
        return false;
    }
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(list) {
            {
                let pt0: V = xy(at(list, i));
                if fabs(pt0.x) > 10000000.0f64 || fabs(pt0.y) > 10000000.0f64 {
                    free(q as *mut c_void);
                    return false;
                }
                if n == 0 || dist(pt0, *q.offset((n - 1) as isize)) > 0.5f64 {
                    (*(*r).keys.offset(n as isize)).point = at(list, i);
                    (*q.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = pt0;
                }
            }
            i += 1;
        }
    }
    if n < 2 {
        free(q as *mut c_void);
        return false;
    }
    if ((flag(walk, c"closed".as_ptr().cast_mut()) as i32) != 0
        && n > 2
        && dist(*q.offset(0isize), *q.offset((n - 1) as isize)) <= 0.5f64)
    {
        n -= 1;
    }
    (*r).closed = (flag(walk, c"closed".as_ptr().cast_mut()) as i32) != 0 && n > 2;
    (*r).controls = n + ((*r).closed as i32);
    if (*r).closed {
        (*(*r).keys.offset(n as isize)).point = null_mut::<Json>();
    }
    let mut capacity: i32 = 1;
    {
        let mut i: i32 = 0;
        while i < (*r).controls - 1 {
            {
                let steps: i32 =
                    ceil(dist(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize)) / 3.0f64)
                        as i32;
                if steps > 65536 - capacity {
                    free(q as *mut c_void);
                    return false;
                }
                capacity += steps;
            }
            i += 1;
        }
    }
    (*r).pts = (resize(null_mut::<c_void>(), ((capacity as usize) * size_of::<V>())) as *mut V);
    (*r).cum = (resize(
        null_mut::<c_void>(),
        ((capacity as usize) * size_of::<f64>()),
    ) as *mut f64);
    (*(*r).pts.offset(0isize)) = *q.offset(0isize);
    (*(*r).cum.offset(0isize)) = 0.0f64;
    (*r).n = 1;
    {
        let mut i: i32 = 0;
        while (i
            < (if ((*r).closed as i32) != 0 {
                n
            } else {
                (n - 1)
            }))
        {
            {
                let b: V = *q.offset(i as isize);
                let c: V = *q.offset(((i + 1) % n) as isize);
                let a: V = if i != 0 {
                    (*q.offset((i - 1) as isize))
                } else {
                    (if ((*r).closed as i32) != 0 {
                        (*q.offset((n - 1) as isize))
                    } else {
                        sub(mul(b, 2.0f64), c)
                    })
                };
                let d: V = (if i + 2 < n {
                    (*q.offset((i + 2) as isize))
                } else {
                    (if ((*r).closed as i32) != 0 {
                        (*q.offset(((i + 2) % n) as isize))
                    } else {
                        sub(mul(c, 2.0f64), b)
                    })
                });
                let steps: i32 = ceil(dist(b, c) / 3.0f64) as i32;
                {
                    let mut k: i32 = 1;
                    'cycle4: while k <= steps {
                        {
                            let p: V = if k == steps {
                                c
                            } else {
                                spline(a, b, c, d, (k as f64) / (steps as f64))
                            };
                            let len: f64 = dist(*(*r).pts.offset(((*r).n - 1) as isize), p);
                            if len < 0.0001f64 {
                                {
                                    k += 1;
                                    continue 'cycle4;
                                }
                            }
                            (*r).length += len;
                            (*(*r).cum.offset((*r).n as isize)) = (*r).length;
                            (*(*r).pts.offset({
                                let place = &raw mut (*r).n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = p;
                        }
                        k += 1;
                    }
                }
                (*(*r).keys.offset((i + 1) as isize)).distance = (*r).length;
            }
            i += 1;
        }
    }
    free(q as *mut c_void);
    return (*r).length >= 1.0f64 && (set_timing(walk, r) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn walk_curve(walk: *mut Json, points: *mut *mut V, n: *mut i32) -> f64 {
    let mut r: Route = zeroed::<Route>();
    let duration: f64 = if (path_curve(walk, &raw mut r) as i32) != 0 {
        r.duration
    } else {
        0.0f64
    };
    if !points.is_null() && !n.is_null() {
        (*points) = r.pts;
        (*n) = if duration > 0.0f64 { r.n } else { 0 };
        r.pts = null_mut::<V>();
    }
    release_route(&raw mut r);
    return duration;
}

#[no_mangle]
pub unsafe extern "C" fn route_position(r: *mut Route, mut d: f64, tangent: *mut V) -> V {
    if r.is_null() || (*r).n < 2 || !((*r).length > 0.0f64) {
        if !tangent.is_null() {
            (*tangent) = v(1.0f64, 0.0f64);
        }
        return v(0.0f64, 0.0f64);
    }
    if (*r).closed {
        d = fmod(d, (*r).length);
    }
    d = clamp(d, 0.0f64, (*r).length);
    let mut a: i32 = 0;
    let mut b: i32 = (*r).n - 1;
    while b - a > 1 {
        let k: i32 = (a + b) / 2;
        if (*(*r).cum.offset(k as isize)) > d {
            b = k;
        } else {
            a = k;
        }
    }
    if !tangent.is_null() {
        (*tangent) = unit(sub(
            *(*r).pts.offset(b as isize),
            *(*r).pts.offset(a as isize),
        ));
    }
    return blend(
        *(*r).pts.offset(a as isize),
        *(*r).pts.offset(b as isize),
        *(*r).cum.offset(a as isize),
        *(*r).cum.offset(b as isize),
        d,
    );
}

/* Sample floor heights once per run, including the walking surfaces of
platform steps. Camera turns and pauses never change the ground level. */

#[no_mangle]
pub unsafe extern "C" fn route_heights(p: *mut Json, walk: *mut Json, r: *mut Route) {
    if r.is_null()
        || (*r).n < 2
        || !(*r).feet.is_null()
        || !get(walk, c"focus".as_ptr().cast_mut()).is_null()
    {
        return;
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let base: *mut Json = find_id(levels, text(walk, c"levelId".as_ptr().cast_mut()));
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let decks: *mut Json = get(p, c"decks".as_ptr().cast_mut());
    if base.is_null() || count(levels) > 256 {
        return;
    }
    let rooms: *mut Faces = (calloc(count(levels) as usize, size_of::<Faces>()) as *mut Faces);
    if rooms.is_null() {
        return;
    }
    let boxes: *mut Bounds = (resize(
        null_mut::<c_void>(),
        (((count(stairs) as usize) + 1usize) * size_of::<Bounds>()),
    ) as *mut Bounds);
    {
        let mut i: i32 = 0;
        while i < count(stairs) {
            (*boxes.offset(i as isize)) =
                stair_layout(p, at(stairs, i), null_mut::<c_void>(), null_mut::<c_void>()).box_;
            i += 1;
        }
    }
    let mut platforms: *mut Deck = null_mut::<Deck>();
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                (*rooms.offset(i as isize)) = detect(p, id(l));
                {
                    let mut j: i32 = -count(decks);
                    'cycle3: while (j < (*rooms.offset(i as isize)).n && used < 1024) {
                        {
                            let o: *mut Json = (if j < 0 {
                                at(decks, (-1i32) - j)
                            } else {
                                (*(*rooms.offset(i as isize)).room.offset(j as isize)).tag
                            });
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                                || (j >= 0 && !is_platform(p, o))
                            {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let mut deck: Deck = walking_deck(p, o, rooms.offset(i as isize), j);
                            if deck.n != 0 {
                                if (used % 16) == 0 {
                                    platforms = (resize(
                                        platforms as *mut c_void,
                                        (((used as usize) + 16usize) * size_of::<Deck>()),
                                    )
                                        as *mut Deck);
                                }
                                (*platforms.offset({
                                    let place = &raw mut used;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = deck;
                            } else {
                                free_deck(&raw mut deck);
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut feet: f64 = num(base, c"elevation".as_ptr().cast_mut());
    let grade: f64 = number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    let site: *mut WalkSite = walk_site(p);
    (*r).feet = (resize(null_mut::<c_void>(), (((*r).n as usize) * size_of::<f64>())) as *mut f64);
    {
        let mut k: i32 = 0;
        while k < (*r).n {
            {
                let q: V = *(*r).pts.offset(k as isize);
                let mut best: f64 = -(1e+300f64 as f32) as f64;
                let limit: f64 = feet + 14.0001f64;
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < count(levels) {
                        {
                            let level: *mut Json = at(levels, i);
                            let room: i32 = room_at(rooms.offset(i as isize), q);
                            if room < 0 {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            let tag: *mut Json =
                                (*(*rooms.offset(i as isize)).room.offset(room as isize)).tag;
                            if (is_platform(p, tag) as i32) != 0
                                || (is(
                                    tag,
                                    c"type".as_ptr().cast_mut(),
                                    c"open-below".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            let h: f64 = num(level, c"elevation".as_ptr().cast_mut())
                                + room_offset(p, level, rooms.offset(i as isize), q);
                            if h <= limit && h > best {
                                best = h;
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < used {
                        {
                            let h: f64 = deck_at(platforms.offset(i as isize), q);
                            if h <= limit && h > best {
                                best = h;
                            }
                        }
                        i += 1;
                    }
                }
                let mut step: f64 = -(1e+300f64 as f32) as f64;
                {
                    let mut i: i32 = 0;
                    'cycle7: while i < count(stairs) {
                        {
                            let b: Bounds = *boxes.offset(i as isize);
                            if !b.valid
                                || q.x < b.lo.x - 0.01f64
                                || q.x > b.hi.x + 0.01f64
                                || q.y < b.lo.y - 0.01f64
                                || q.y > b.hi.y + 0.01f64
                            {
                                {
                                    i += 1;
                                    continue 'cycle7;
                                }
                            }
                            let h: f64 = stair_surface(p, at(stairs, i), q, feet);
                            if h <= limit && h >= feet - 14.0001f64 && h > step {
                                step = h;
                            }
                        }
                        i += 1;
                    }
                }
                if (fpclassify(2, 1, -1i32, -2i32, 0, step as f64) <= 0) {
                    best = step;
                }
                if (fpclassify(2, 1, -1i32, -2i32, 0, best as f64) <= 0) {
                    feet = best;
                } else if !site.is_null() {
                    let surface: f64 =
                        walk_site_height(site, q, if k != 0 { limit } else { f64::INFINITY });
                    if (fpclassify(2, 1, -1i32, -2i32, 0, surface as f64) <= 0) {
                        feet = surface;
                    } else if grade <= limit {
                        feet = grade;
                    }
                } else if grade <= limit {
                    feet = grade;
                }
                (*(*r).feet.offset(k as isize)) = feet;
            }
            k += 1;
        }
    }
    walk_site_free(site);
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            free_faces(rooms.offset(i as isize));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < used {
            free_deck(platforms.offset(i as isize));
            i += 1;
        }
    }
    free(platforms as *mut c_void);
    free(rooms as *mut c_void);
    free(boxes as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn route_pose(
    p: *mut Json,
    walk: *mut Json,
    r: *mut Route,
    time: f64,
    dt: f64,
    position: *mut V3,
    target: *mut V3,
) {
    let mut key: Key = sample_key(r, clamp(time, 0.0f64, (*r).duration));
    let s: f64 = key.distance;
    let mut tangent: V = zeroed::<V>();
    let here0: V = route_position(r, s, &raw mut tangent);
    let l: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(walk, c"levelId".as_ptr().cast_mut()),
    );
    let mut feet: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let eye: f64 = *(&raw mut key.value as *mut f64).offset(EYE as isize);
    if !(*r).feet.is_null() {
        let mut a: i32 = 0;
        let mut b: i32 = (*r).n - 1;
        let along0: f64 = if ((*r).closed as i32) != 0 {
            fmod(s, (*r).length)
        } else {
            s
        };
        while b - a > 1 {
            let m: i32 = (a + b) / 2;
            if (*(*r).cum.offset(m as isize)) > along0 {
                b = m;
            } else {
                a = m;
            }
        }
        let fraction: f64 = clamp(
            (along0 - (*(*r).cum.offset(a as isize)))
                / fmax(
                    1e-08f64,
                    (*(*r).cum.offset(b as isize)) - (*(*r).cum.offset(a as isize)),
                ),
            0.0f64,
            1.0f64,
        );
        feet = (*(*r).feet.offset(a as isize))
            + ((*(*r).feet.offset(b as isize)) - (*(*r).feet.offset(a as isize))) * fraction;
    }
    (*position) = V3 {
        x: here0.x,
        y: feet + eye,
        z: here0.y,
    };
    if !get(walk, c"focus".as_ptr().cast_mut()).is_null() {
        let focus: V = pt(walk, c"focus".as_ptr().cast_mut());
        (*target) = V3 {
            x: focus.x,
            y: feet
                + number(
                    walk,
                    c"focusHeight".as_ptr().cast_mut(),
                    number(walk, c"eyeHeight".as_ptr().cast_mut(), 60.0f64),
                ),
            z: focus.y,
        };
        return;
    }
    let mut dir: V = (if (((*r).closed as i32) != 0 || s + 54.0f64 <= (*r).length) {
        sub(route_position(r, s + 54.0f64, null_mut::<V>()), here0)
    } else {
        tangent
    });
    if length(dir) < 0.0001f64 {
        dir = tangent;
    }
    let yaw: f64 = atan2(dir.y, dir.x);
    let delta: f64 = remainder(yaw - (*r).yaw, 2.0f64 * 3.141592653589793f64);
    if !(*r).started || s <= 0.0f64 || dt <= 0.0f64 {
        (*r).yaw = yaw;
    } else {
        (*r).yaw += delta * (1.0f64 - exp((-7i32 as f64) * dt));
    }
    (*r).started = true;
    let angle: f64 = (*r).yaw
        - ((*(&raw mut key.value as *mut f64).offset(HEADING as isize)) * 3.141592653589793f64)
            / 180.0f64;
    (*target) = plus(
        *position,
        V3 {
            x: 100.0f64 * cos(angle),
            y: 100.0f64
                * tan((clamp(
                    *(&raw mut key.value as *mut f64).offset(PITCH as isize),
                    -80i32 as f64,
                    80.0f64,
                ) * 3.141592653589793f64)
                    / 180.0f64),
            z: 100.0f64 * sin(angle),
        },
    );
}

/* Rebuild the camera turn for an arbitrary slider position. Only the last
few seconds contribute appreciably to the exponential smoothing. */

#[no_mangle]
pub unsafe extern "C" fn route_seek(
    p: *mut Json,
    walk: *mut Json,
    r: *mut Route,
    mut time: f64,
    fps: i32,
    eye: *mut V3,
    target: *mut V3,
) {
    let rate: f64 = clamp(fps as f64, 1.0f64, 120.0f64);
    time = clamp(time, 0.0f64, (*r).duration);
    let last: f64 = ceil(time * rate - 1e-08f64);
    (*r).started = false;
    if get(walk, c"focus".as_ptr().cast_mut()).is_null() {
        {
            let mut k: f64 = fmax(0.0f64, last - 4.0f64 * rate);
            while k < last {
                route_pose(p, walk, r, k / rate, 1.0f64 / rate, eye, target);
                k += 1.0;
            }
        }
    }
    route_pose(p, walk, r, time, 1.0f64 / rate, eye, target);
}

unsafe fn fill_frame(key: *mut Json, r: *mut Route, at0: f64) {
    let mut k: i32 = 0;
    while (k + 1 < (*r).controls
        && (*(*r).keys.offset((k + 1) as isize)).distance <= at0 + 1e-09f64)
    {
        k += 1;
    }
    let mut a: Key = *(*r).keys.offset(k as isize);
    let mut b: Key = (if k + 1 < (*r).controls {
        (*(*r).keys.offset((k + 1) as isize))
    } else {
        a
    });
    let t: f64 = clamp(
        (at0 - a.distance) / fmax(1e-08f64, b.distance - a.distance),
        0.0f64,
        1.0f64,
    );
    let mut names: [*mut i8; 3] = [
        c"eyeHeight".as_ptr().cast_mut(),
        c"pitch".as_ptr().cast_mut(),
        c"angle".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        'cycle2: while j < 3 {
            {
                if !get(key, *(&raw mut names as *mut *mut i8).offset(j as isize)).is_null() {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                let v0: f64 = (*(&raw mut a.value as *mut f64).offset(j as isize))
                    + ((*(&raw mut b.value as *mut f64).offset(j as isize))
                        - (*(&raw mut a.value as *mut f64).offset(j as isize)))
                        * t;
                let unit0: f64 = (if j == EYE { 100 } else { 10 }) as f64;
                setnum(
                    key,
                    *(&raw mut names as *mut *mut i8).offset(j as isize),
                    floor(v0 * unit0 + 0.5f64) / unit0,
                );
            }
            j += 1;
        }
    }
    if get(key, c"speed".as_ptr().cast_mut()).is_null() {
        setnum(
            key,
            c"speed".as_ptr().cast_mut(),
            floor(a.speed * 100.0f64 + 0.5f64) / 100.0f64,
        );
    }
}

unsafe fn nearest_path_point(r: *mut Route, pos: V, hit: *mut V, along: *mut f64) -> f64 {
    let mut best: f64 = f64::INFINITY;
    {
        let mut k: i32 = 1;
        while k < (*r).n {
            {
                let p: V = closest(
                    pos,
                    *(*r).pts.offset((k - 1) as isize),
                    *(*r).pts.offset(k as isize),
                );
                let d: f64 = dist(p, pos);
                if d < best {
                    best = d;
                    (*hit) = p;
                    if !along.is_null() {
                        (*along) = (*(*r).cum.offset((k - 1) as isize))
                            + dist(*(*r).pts.offset((k - 1) as isize), p);
                    }
                }
            }
            k += 1;
        }
    }
    return best;
}

unsafe fn key_tolerance() -> f64 {
    return 12.0f64 / fmax(0.01f64, tool_zoom());
}

#[no_mangle]
pub unsafe extern "C" fn walk_key_preview(r: *mut Route, hit: *mut V) -> bool {
    return app.variant == WALK_KEY_ADD
        && nearest_path_point(r, app.mouse, hit, null_mut::<f64>()) <= key_tolerance();
}

#[no_mangle]
pub unsafe extern "C" fn walk_key_at(
    walk: *mut Json,
    pos: V,
    erase0: bool,
    values: *mut Json,
    tolerance: f64,
) -> i32 {
    let mut r: Route = zeroed::<Route>();
    let mut s: f64 = 0.0f64;
    let mut best: f64 = 0.0;
    let mut hit: V = pos;
    if !path_curve(walk, &raw mut r)
        || nearest_path_point(&raw mut r, pos, &raw mut hit, &raw mut s) > tolerance
    {
        release_route(&raw mut r);
        return -1i32;
    }
    let pts: *mut Json = get(walk, c"points".as_ptr().cast_mut());
    let mut index: i32 = -1i32;
    let mut insert: i32 = 0;
    best = if (erase0 as i32) != 0 {
        tolerance
    } else {
        6.00001f64
    };
    {
        let mut k: i32 = 0;
        'cycle1: while k < r.controls {
            {
                let p: *mut Json = (*r.keys.offset(k as isize)).point;
                if p.is_null() {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                let gap: f64 = if (erase0 as i32) != 0 {
                    dist(xy(p), pos)
                } else {
                    fabs((*r.keys.offset(k as isize)).distance - s)
                };
                if gap <= best && (!erase0 || !get(p, c"key".as_ptr().cast_mut()).is_null()) {
                    best = gap;
                    index = k;
                }
            }
            k += 1;
        }
    }
    if index >= 0 {
        let point0: *mut Json = (*r.keys.offset(index as isize)).point;
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(pts) {
                if at(pts, i) == point0 {
                    index = i;
                    break 'cycle2;
                }
                i += 1;
            }
        }
    }
    if !erase0 && index < 0 {
        if count(pts) >= 4096 {
            release_route(&raw mut r);
            return -1i32;
        }
        while (insert < r.controls && (*r.keys.offset(insert as isize)).distance < s) {
            insert += 1;
        }
        index = count(pts);
        if (insert < r.controls && !(*r.keys.offset(insert as isize)).point.is_null()) {
            {
                let mut i: i32 = 0;
                'cycle4: while i < count(pts) {
                    if at(pts, i) == (*r.keys.offset(insert as isize)).point {
                        index = i;
                        break 'cycle4;
                    }
                    i += 1;
                }
            }
        }
        hit = v(
            floor(hit.x * 1000.0f64 + 0.5f64) / 1000.0f64,
            floor(hit.y * 1000.0f64 + 0.5f64) / 1000.0f64,
        );
        let new_point: *mut Json = push(pts, point(hit));
        memmove(
            (*pts).child.offset(index as isize).offset(1isize) as *mut c_void,
            (*pts).child.offset(index as isize) as *mut c_void,
            (((count(pts) - index - 1) as usize) * size_of::<*mut Json>()),
        );
        (*(*pts).child.offset(index as isize)) = new_point;
    }
    if index >= 0 {
        let q: *mut Json = at(pts, index);
        if erase0 {
            unset(q, c"key".as_ptr().cast_mut());
        } else {
            let mut key: *mut Json = ensure(q, c"key".as_ptr().cast_mut(), OBJECT);
            if key.is_null() {
                key = put(q, c"key".as_ptr().cast_mut(), node(OBJECT));
            }
            fill_frame(key, &raw mut r, s);
            if count(values) != 0 {
                merge_fields(key, values);
            }
        }
    }
    release_route(&raw mut r);
    return index;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Playback {
    pub path: *mut Json,
    pub route: Route,
    pub elapsed: f64,
    pub speed: f64,
    pub now: u64,
    pub loop_: bool,
}
static mut current: Playback = unsafe { zeroed::<Playback>() };
#[no_mangle]
pub unsafe extern "C" fn walk_playing() -> bool {
    return (current.path != (null_mut::<c_void>() as *mut Json));
}

#[no_mangle]
pub unsafe extern "C" fn walk_stop() {
    if current.path.is_null() {
        return;
    }
    if !app.main.is_null() {
        KillTimer(app.main, 3u64);
    }
    release_route(&raw mut current.route);
    drop(current.path);
    current = zeroed::<Playback>();
    if !app.printing && !app.lens.is_null() {
        unset(app.lens, c"playback".as_ptr().cast_mut());
    }
    update_ui();
}

#[no_mangle]
pub unsafe extern "C" fn walk_tick(now: u64) {
    if current.path.is_null() {
        return;
    }
    if app.view != WALK_VIEW {
        walk_stop();
        return;
    }
    let dt: f64 = if now > current.now {
        (((now - current.now) as f64) * 0.001f64)
    } else {
        0.0f64
    };
    current.now = now;
    current.elapsed += dt * current.speed;
    let end: bool = current.elapsed >= current.route.duration;
    if (end as i32) != 0 && (current.loop_ as i32) != 0 {
        current.elapsed = fmod(current.elapsed, current.route.duration);
    }
    let mut eye: V3 = zeroed::<V3>();
    let mut target: V3 = zeroed::<V3>();
    route_pose(
        plan(),
        current.path,
        &raw mut current.route,
        current.elapsed,
        dt,
        &raw mut eye,
        &raw mut target,
    );
    let delta: V = v(eye.x - target.x, eye.z - target.z);
    app.target = v(eye.x, eye.z);
    app.eye = eye.y;
    app.yaw = atan2(delta.x, delta.y);
    app.pitch = clamp(atan2(eye.y - target.y, length(delta)), -1.57f64, 1.57f64);
    app.focus_length = fmax(1.0f64, hypot(length(delta), eye.y - target.y));
    if (end as i32) != 0 && !current.loop_ {
        walk_stop();
    }
    redraw();
}

#[no_mangle]
pub unsafe extern "C" fn walk_play(walk: *mut Json, loop_: bool, speed: f64) -> bool {
    let mut play: Playback = Playback {
        path: copy(walk),
        speed: clamp(speed, 0.1f64, 16.0f64),
        loop_: loop_,
        ..zeroed()
    };
    if !path_curve(play.path, &raw mut play.route) {
        release_route(&raw mut play.route);
        drop(play.path);
        return false;
    }
    route_heights(plan(), play.path, &raw mut play.route);
    walk_stop();
    set_tool(SELECT_TOOL);
    let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if (is(play.path, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32) != 0
                && i != app.level
            {
                change_floor(i);
            }
            i += 1;
        }
    }
    show_view(WALK_VIEW);
    frame_view();
    app.fov = clamp(
        number(
            play.path,
            c"fov".as_ptr().cast_mut(),
            number(camera_defaults(plan()), c"fov".as_ptr().cast_mut(), 55.0f64),
        ),
        10.0f64,
        120.0f64,
    );
    setstr(
        app.lens,
        c"name".as_ptr().cast_mut(),
        text(play.path, c"name".as_ptr().cast_mut()),
    );
    setbool(app.lens, c"playback".as_ptr().cast_mut(), true);
    play.now = GetTickCount64();
    current = play;
    walk_tick(play.now);
    if !app.main.is_null() && SetTimer(app.main, 3u64, 16u32, null_mut::<c_void>()) == 0 {
        walk_stop();
        return false;
    }
    update_ui();
    return true;
}

unsafe fn edit_key_values(
    owner: *mut c_void,
    point0: *mut Json,
    fixed: bool,
    last: bool,
    mut k: Key,
    title: *mut u16,
    can_clear: bool,
) -> bool {
    let old: *mut Json = get(point0, c"key".as_ptr().cast_mut());
    let mut key: *mut Json = if !old.is_null() && (*old).kind == OBJECT {
        copy(old)
    } else {
        node(OBJECT)
    };
    let mut fields: [Setting; 7] = [zeroed::<Setting>(); 7];
    let mut n: i32 = 0;
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Frame"),
        path: c"eyeHeight".as_ptr().cast_mut(),
        label: wide_ptr!("Eye height"),
        type_: DISTANCE,
        initial: *(&raw mut k.value as *mut f64).offset(EYE as isize),
        min: -12000i32 as f64,
        max: 12000.0f64,
        ..zeroed()
    };
    if !fixed {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Frame"),
            path: c"angle".as_ptr().cast_mut(),
            label: wide_ptr!("Turn (degrees)"),
            type_: ANGLE_VALUE,
            initial: remainder(
                *(&raw mut k.value as *mut f64).offset(HEADING as isize),
                360.0f64,
            ),
            min: -3600i32 as f64,
            max: 3600.0f64,
            ..zeroed()
        };
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Frame"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Tilt (degrees)"),
            type_: ANGLE_VALUE,
            initial: *(&raw mut k.value as *mut f64).offset(PITCH as isize),
            min: -80i32 as f64,
            max: 80.0f64,
            ..zeroed()
        };
    }
    if !last {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Frame"),
            path: c"speed".as_ptr().cast_mut(),
            label: wide_ptr!("Speed after (in/s, 0 to inherit)"),
            type_: REAL_VALUE,
            initial: k.speed,
            min: 0.0f64,
            max: 100000.0f64,
            ..zeroed()
        };
    }
    (*(&raw mut fields as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Frame"),
        path: c"pause".as_ptr().cast_mut(),
        label: wide_ptr!("Pause (seconds)"),
        type_: REAL_VALUE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 600.0f64,
        ..zeroed()
    };
    if (can_clear as i32) != 0 && count(key) != 0 {
        (*(&raw mut fields as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Frame"),
            path: c"_clear".as_ptr().cast_mut(),
            label: wide_ptr!("Clear key frame"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    let mut ui: Inspector = Inspector {
        title: title,
        target: key,
        fields: &raw mut fields as *mut Setting,
        count: n,
        owner: owner,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        if num(key, c"pause".as_ptr().cast_mut()) <= 0.0f64 {
            unset(key, c"pause".as_ptr().cast_mut());
        }
        if num(key, c"speed".as_ptr().cast_mut()) <= 0.0f64 {
            unset(key, c"speed".as_ptr().cast_mut());
        }
        if (flag(key, c"_clear".as_ptr().cast_mut()) as i32) != 0 || count(key) == 0 {
            unset(point0, c"key".as_ptr().cast_mut());
        } else {
            unset(key, c"_clear".as_ptr().cast_mut());
            put(point0, c"key".as_ptr().cast_mut(), key);
            key = null_mut::<Json>();
        }
    }
    drop(key);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn nearest_walk_key(r: *mut Route, time: f64) -> i32 {
    let mut nearest: i32 = 0;
    let mut distance: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < (*r).controls {
            {
                let k: Key = *(*r).keys.offset(i as isize);
                let delta: f64 = fabs(clamp(time, k.arrival, k.departure) - time);
                if delta < distance {
                    distance = delta;
                    nearest = if !k.point.is_null() { i } else { 0 };
                }
            }
            i += 1;
        }
    }
    return nearest;
}

#[no_mangle]
pub unsafe extern "C" fn adjacent_walk_key(r: *mut Route, time: f64, previous: bool) -> f64 {
    let mut dest: f64 = if (previous as i32) != 0 {
        0.0f64
    } else {
        (*r).duration
    };
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*r).controls {
            {
                let k: Key = *(*r).keys.offset(i as isize);
                if i != 0
                    && i + 1 < (*r).controls
                    && count(get(k.point, c"key".as_ptr().cast_mut())) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((if (previous as i32) != 0 {
                    ((k.arrival < time - 0.001f64 && k.arrival > dest) as i32)
                } else {
                    ((k.arrival > time + 0.001f64 && k.arrival < dest) as i32)
                }) != 0)
                {
                    dest = k.arrival;
                }
            }
            i += 1;
        }
    }
    return dest;
}

#[no_mangle]
pub unsafe extern "C" fn walk_frame_editor(
    owner: *mut c_void,
    walk: *mut Json,
    route: *mut Route,
    index: i32,
) -> bool {
    if (walk.is_null()
        || route.is_null()
        || index < 0
        || index >= (*route).controls
        || (*(*route).keys.offset(index as isize)).point.is_null())
    {
        return false;
    }
    let k: Key = *(*route).keys.offset(index as isize);
    let mut title: [u16; 128] = [0; 128];
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("Key Frame at Point %d (%.1f seconds)"),
        index + 1,
        k.arrival,
    );
    return edit_key_values(
        owner,
        k.point,
        (get(walk, c"focus".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
        index == (*route).controls - 1,
        k,
        &raw mut title as *mut u16,
        true,
    );
}

#[no_mangle]
pub unsafe extern "C" fn path_spec(owner: *mut c_void, o: *mut Json) -> bool {
    let draft: *mut Json = copy(o);
    let list: *mut Json = node(ARRAY);
    let mut r: Route = zeroed::<Route>();
    let frames: bool = !visiting_specs() && (path_curve(draft, &raw mut r) as i32) != 0;
    let mut info: [i8; 128] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let mut selected: i32 = 0;
    if frames {
        let mut best: f64 = f64::INFINITY;
        {
            let mut i: i32 = 0;
            while (i < r.controls && !(*r.keys.offset(i as isize)).point.is_null()) {
                {
                    let k: Key = *r.keys.offset(i as isize);
                    let mut key: [i8; 32] = [0; 32];
                    let mut label: [i8; 100] = [0; 100];
                    snprintf(
                        &raw mut key as *mut i8,
                        size_of::<[i8; 32]>(),
                        c"%d".as_ptr().cast_mut(),
                        i,
                    );
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 100]>(),
                        c"%d    %.2f s%s".as_ptr().cast_mut(),
                        i + 1,
                        k.arrival,
                        if count(get(k.point, c"key".as_ptr().cast_mut())) != 0 {
                            c"    Key frame".as_ptr().cast_mut()
                        } else {
                            c"".as_ptr().cast_mut()
                        },
                    );
                    setstr(
                        list_row(list, &raw mut label as *mut i8, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        &raw mut key as *mut i8,
                    );
                    let mut d: f64 = dist(xy(k.point), app.mouse);
                    if app.sel == o
                        && !at(get(o, c"points".as_ptr().cast_mut()), app.picked_frame).is_null()
                    {
                        d = dist(
                            xy(k.point),
                            xy(at(get(o, c"points".as_ptr().cast_mut()), app.picked_frame)),
                        );
                    }
                    if d < best {
                        best = d;
                        selected = i;
                    }
                }
                i += 1;
            }
        }
        let mut len: [i8; 64] = [0; 64];
        plan_length(&raw mut len as *mut i8, r.length, plan());
        snprintf(
            &raw mut info as *mut i8,
            size_of::<[i8; 128]>(),
            c"%s    %.1f s".as_ptr().cast_mut(),
            &raw mut len as *mut i8,
            r.duration,
        );
    }
    release_route(&raw mut r);
    let mut f: [Setting; 13] = [
        Setting {
            page: wide_ptr!("Path"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"eyeHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Eye height"),
            type_: DISTANCE,
            initial: 60.0f64,
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"speed".as_ptr().cast_mut(),
            label: wide_ptr!("Inches per second"),
            type_: REAL_VALUE,
            initial: 36.0f64,
            min: 1.0f64,
            max: 100000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"fov".as_ptr().cast_mut(),
            label: wide_ptr!("Field of view (degrees)"),
            type_: REAL_VALUE,
            initial: number(camera_defaults(plan()), c"fov".as_ptr().cast_mut(), 55.0f64),
            min: 10.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"pitch".as_ptr().cast_mut(),
            label: wide_ptr!("Tilt (degrees)"),
            type_: ANGLE_VALUE,
            initial: 0.0f64,
            min: -80i32 as f64,
            max: 80.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Path"),
            path: c"closed".as_ptr().cast_mut(),
            label: wide_ptr!("Close path"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Focus"),
            path: c"_look".as_ptr().cast_mut(),
            label: wide_ptr!("Look at fixed point"),
            type_: CHECK_BOX,
            initial: (((get(o, c"focus".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json))
                as i32) as f64),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Focus"),
            path: c"focus.x".as_ptr().cast_mut(),
            label: wide_ptr!("Focus X"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Focus"),
            path: c"focus.y".as_ptr().cast_mut(),
            label: wide_ptr!("Focus Y"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -10000000.0f64,
            max: 10000000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Focus"),
            path: c"focusHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Focus height"),
            type_: DISTANCE,
            initial: number(o, c"eyeHeight".as_ptr().cast_mut(), 60.0f64),
            min: -12000i32 as f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Key Frames"),
            path: c"_duration".as_ptr().cast_mut(),
            label: wide_ptr!("Length and time"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut info as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Key Frames"),
            path: c"_frame".as_ptr().cast_mut(),
            label: wide_ptr!("Point and time"),
            type_: CHOICE,
            initial: selected as f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: list,
        },
        Setting {
            page: wide_ptr!("Key Frames"),
            path: c"_edit".as_ptr().cast_mut(),
            label: wide_ptr!("Edit this frame after OK"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Walkthrough Path"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (((size_of::<[Setting; 13]>() / size_of::<Setting>()) as i32)
            - (if (frames as i32) != 0 { 0 } else { 3 })),
        owner: owner,
        ..zeroed()
    };
    let mut ok: bool = inspect_settings(&raw mut ui);
    if ok {
        let focus: bool = option(
            draft,
            c"_look".as_ptr().cast_mut(),
            (get(o, c"focus".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json)),
        );
        unset(draft, c"_look".as_ptr().cast_mut());
        let edit: bool =
            (frames as i32) != 0 && (flag(draft, c"_edit".as_ptr().cast_mut()) as i32) != 0;
        if (frames as i32) != 0 && !get(draft, c"_frame".as_ptr().cast_mut()).is_null() {
            selected = atoi(text(draft, c"_frame".as_ptr().cast_mut()));
        }
        unset(draft, c"_edit".as_ptr().cast_mut());
        unset(draft, c"_frame".as_ptr().cast_mut());
        if (focus as i32) != 0 && get(draft, c"focus".as_ptr().cast_mut()).is_null() {
            setpt(draft, c"focus".as_ptr().cast_mut(), v(0.0f64, 0.0f64));
        }
        if !focus {
            unset(draft, c"focus".as_ptr().cast_mut());
            unset(draft, c"focusHeight".as_ptr().cast_mut());
        }
        if get(draft, c"fov".as_ptr().cast_mut()).is_null() {
            setnum(
                draft,
                c"fov".as_ptr().cast_mut(),
                number(camera_defaults(plan()), c"fov".as_ptr().cast_mut(), 55.0f64),
            );
        }
        if (*text(draft, c"name".as_ptr().cast_mut())) == 0 || !path_curve(draft, &raw mut r) {
            if !visiting_specs() {
                notice(wide_ptr!("Check the name and path length."));
            }
            ok = false;
        } else if edit {
            ok = walk_frame_editor(owner, draft, &raw mut r, selected);
        }
        if ok {
            merge_fields(o, draft);
            if !focus {
                unset(o, c"focus".as_ptr().cast_mut());
                unset(o, c"focusHeight".as_ptr().cast_mut());
            }
        }
    }
    release_route(&raw mut r);
    drop(list);
    drop(draft);
    return ok;
}

#[no_mangle]
pub unsafe extern "C" fn walk_specification(o: *mut Json) -> bool {
    if get(o, c"points".as_ptr().cast_mut()).is_null()
        || get(o, c"speed".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    if !item_locked(o) && (path_spec(app.main, o) as i32) != 0 {
        changed(true);
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn walk_key_click(q: V) -> bool {
    if app.variant != WALK_KEY_ADD && app.variant != WALK_KEY_DELETE {
        return false;
    }
    let walk: *mut Json = find_id(
        get(plan(), c"walkPaths".as_ptr().cast_mut()),
        id(app.tool_options),
    );
    let eligible: bool =
        !walk.is_null() && app.sel == walk && selection_count() == 1 && !item_locked(walk);
    let remove: bool = app.variant == WALK_KEY_DELETE;
    let index: i32 = (if (eligible as i32) != 0 {
        walk_key_at(walk, q, remove, null_mut::<Json>(), key_tolerance())
    } else {
        (-1i32)
    });
    if index >= 0 {
        app.picked_frame = index;
        changed(true);
    }
    set_tool(SELECT_TOOL);
    return index >= 0 || (remove as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn walk_command(cmd: i32) -> bool {
    if cmd >= WALK_RECORD && cmd <= WALK_FRAME {
        return record_command(cmd);
    }
    if cmd == WALK_STOP {
        walk_stop();
        return true;
    }
    if cmd == WALK_PREVIEW {
        let paths: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
        let mut walk: *mut Json = find_id(paths, id(app.sel));
        if !walk.is_null() && walk_panel_path() == walk {
            panel_close(P_WALK);
            return true;
        }
        if walk.is_null() {
            walk = at(paths, 0);
        }
        let mut path: [i8; 1024] = [
            0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        if !walk.is_null() {
            snprintf(
                &raw mut path as *mut i8,
                size_of::<[i8; 1024]>(),
                c"doc/walks/%s".as_ptr().cast_mut(),
                id(walk),
            );
        }
        panel_reveal(P_WALK, &raw mut path as *mut i8);
        return true;
    }
    if cmd != WALK_KEY_ADD && cmd != WALK_KEY_DELETE {
        return false;
    }
    let paths: *mut Json = get(plan(), c"walkPaths".as_ptr().cast_mut());
    let mut walk: *mut Json = null_mut::<Json>();
    if count(paths) == 0 {
        notice(wide_ptr!("Draw a walkthrough path first."));
        return true;
    }
    if !app.sel.is_null() && !get(app.sel, c"points".as_ptr().cast_mut()).is_null() {
        walk = find_id(paths, id(app.sel));
    }
    if walk.is_null() {
        walk = walk_panel_path();
    }
    if walk.is_null() {
        let rows: *mut Json = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < count(paths) {
                {
                    let mut hint: [i8; 100] = [0; 100];
                    snprintf(
                        &raw mut hint as *mut i8,
                        size_of::<[i8; 100]>(),
                        c"%d points, %.1f seconds".as_ptr().cast_mut(),
                        count(get(at(paths, i), c"points".as_ptr().cast_mut())),
                        walk_curve(at(paths, i), null_mut::<*mut V>(), null_mut::<i32>()),
                    );
                    list_row(
                        rows,
                        text(at(paths, i), c"name".as_ptr().cast_mut()),
                        &raw mut hint as *mut i8,
                    );
                }
                i += 1;
            }
        }
        let index: i32 = choose_item(
            null_mut::<c_void>(),
            wide_ptr!("Walkthrough Paths"),
            rows,
            0,
            wide_ptr!("Choose"),
        );
        drop(rows);
        walk = at(paths, index);
    }
    if walk.is_null() || (item_locked(walk) as i32) != 0 {
        return true;
    }
    if cmd == app.variant && (is(app.tool_options, c"id".as_ptr().cast_mut(), id(walk)) as i32) != 0
    {
        set_tool(SELECT_TOOL);
        return true;
    }
    if cmd == WALK_KEY_DELETE && app.sel == walk && selection_count() == 1 && app.picked_frame >= 0
    {
        let pt0: *mut Json = at(get(walk, c"points".as_ptr().cast_mut()), app.picked_frame);
        if !get(pt0, c"key".as_ptr().cast_mut()).is_null() {
            unset(pt0, c"key".as_ptr().cast_mut());
            changed(true);
            set_tool(SELECT_TOOL);
        }
        return true;
    }
    {
        let data: *mut Json = node(OBJECT);
        setstr(data, c"id".as_ptr().cast_mut(), id(walk));
        let levels: *mut Json = get(plan(), c"levels".as_ptr().cast_mut());
        {
            let mut i: i32 = 0;
            while i < count(levels) {
                if (is(walk, c"levelId".as_ptr().cast_mut(), id(at(levels, i))) as i32) != 0
                    && i != app.level
                {
                    change_floor(i);
                }
                i += 1;
            }
        }
        show_view(PLAN_VIEW);
        select_one(find_id(
            get(plan(), c"walkPaths".as_ptr().cast_mut()),
            id(data),
        ));
        start_variant(SELECT_TOOL, cmd, data);
    }
    return true;
}
