use crate::*;
#[no_mangle]
pub static mut stair_types: [*mut i8; 8] = unsafe {
    [
        c"straight".as_ptr().cast_mut(),
        c"l".as_ptr().cast_mut(),
        c"u".as_ptr().cast_mut(),
        c"winder".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
        c"curved".as_ptr().cast_mut(),
        c"ramp".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    ]
};
#[repr(C)]
#[derive(Copy, Clone)]
struct Flight {
    pub layout: StairLayout,
    pub origin: V,
    pub turn: f64,
    pub rotation: f64,
    pub width: f64,
    pub tread: f64,
    pub step: f64,
    pub index: i32,
    pub flight: i32,
    pub step_index: i32,
    pub count: i32,
    pub runs: i32,
    pub stair: *mut Json,
    pub spiral: bool,
    pub visitor: *mut c_void,
    pub context: *mut c_void,
}
/* Work in inches across and up the flight. Every view consumes the same
transformed tread polygons, including the wedges through a turn. */

unsafe fn to_plan(f: *mut Flight, q: V) -> V {
    return add((*f).origin, rotate(v((*f).turn * q.x, -q.y), (*f).rotation));
}

unsafe fn emit(
    f: *mut Flight,
    q: *mut V,
    n: i32,
    a: V,
    b: V,
    c: V,
    d: V,
    landing: bool,
    ramp: bool,
) {
    let layout: *mut StairLayout = &raw mut (*f).layout;
    let mut area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            area += cross(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize));
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                include(
                    &raw mut (*layout).local,
                    v(
                        (*f).turn * (*q.offset(i as isize)).x,
                        -(*q.offset(i as isize)).y,
                    ),
                );
                (*q.offset(i as isize)) = to_plan(f, *q.offset(i as isize));
                include(&raw mut (*layout).box_, *q.offset(i as isize));
            }
            i += 1;
        }
    }
    if landing {
        (*layout).landing_area += fabs(area) / 2.0f64;
    } else if ramp {
        (*layout).ramp_area += fabs(area) / 2.0f64;
    } else {
        (*layout).treads += 1;
    }
    (*f).index += 1;
    let mut slab0: Tread = Tread {
        points: q,
        count: n,
        top: (*layout).base + (*f).step * ((*f).index as f64),
        step: (*f).step,
        ramp: ramp,
        landing: landing,
        front: [to_plan(f, a), to_plan(f, b)],
        back: [to_plan(f, c), to_plan(f, d)],
        ..zeroed()
    };
    if (*f).turn < 0.0f64 {
        let mut p: V = *(&raw mut slab0.front as *mut V).offset(0isize);
        (*(&raw mut slab0.front as *mut V).offset(0isize)) =
            *(&raw mut slab0.front as *mut V).offset(1isize);
        (*(&raw mut slab0.front as *mut V).offset(1isize)) = p;
        p = *(&raw mut slab0.back as *mut V).offset(0isize);
        (*(&raw mut slab0.back as *mut V).offset(0isize)) =
            *(&raw mut slab0.back as *mut V).offset(1isize);
        (*(&raw mut slab0.back as *mut V).offset(1isize)) = p;
    }
    let index: i32 = (*f).index - 1;
    slab0.index = index;
    slab0.flight = (*f).flight;
    slab0.last = !landing && (*f).index == (*layout).risers - 1;
    if index == 0 {
        (*(&raw mut (*layout).bottom as *mut V).offset(0isize)) =
            *(&raw mut slab0.front as *mut V).offset(0isize);
        (*(&raw mut (*layout).bottom as *mut V).offset(1isize)) =
            *(&raw mut slab0.front as *mut V).offset(1isize);
    }
    if !(*f).spiral || !landing {
        (*(&raw mut (*layout).top as *mut V).offset(0isize)) =
            *(&raw mut slab0.back as *mut V).offset(0isize);
        (*(&raw mut (*layout).top as *mut V).offset(1isize)) =
            *(&raw mut slab0.back as *mut V).offset(1isize);
    }
    let begin: V = mul(
        add(
            *(&raw mut slab0.front as *mut V).offset(0isize),
            *(&raw mut slab0.front as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let end: V = mul(
        add(
            *(&raw mut slab0.back as *mut V).offset(0isize),
            *(&raw mut slab0.back as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let len: f64 = dist(begin, end);
    slab0.start = (*layout).path;
    if (*f).flight != 0 {
        slab0.first_step = (*f).step_index == 0;
        slab0.last_step = (*f).step_index + 1 == (*f).count;
    }
    if !(*layout).has_break
        && (*layout).risers > 1
        && (option((*f).stair, c"breakline".as_ptr().cast_mut(), true) as i32) != 0
    {
        let fixed: bool = (get((*f).stair, c"breakAt".as_ptr().cast_mut())
            != (null_mut::<c_void>() as *mut Json));
        let x: f64 = num((*f).stair, c"breakAt".as_ptr().cast_mut()) - (*layout).path;
        let cut: bool = ((if (fixed as i32) != 0 {
            ((x >= (-0.0001f64) && x <= len + 0.0001f64) as i32)
        } else {
            (((index as f64) == ceil(48.0f64 / (*f).step - 1e-09f64) - 1.0f64
                && index < (*layout).risers - 2) as i32)
        }) != 0);
        if cut {
            (*layout).has_break = true;
            (*layout).break_index = index;
            (*layout).break_flight = (*f).flight;
            if (*f).flight != 0 {
                let start0: f64 = ((*f).step_index as f64) * (*f).tread;
                let total: f64 = ((*f).count as f64) * (*f).tread;
                let mut sl: f64 = (((*f).width + 4.0f64) * 0.5f64) / sqrt(3.0f64);
                if total < 2.0f64 * sl + 1.0f64 {
                    sl = 0.0f64;
                }
                let s: f64 = clamp(
                    start0
                        + (if (fixed as i32) != 0 {
                            x
                        } else {
                            ((*f).tread * 0.5f64)
                        }),
                    sl,
                    total - sl,
                ) - start0;
                let travel0: V = unit(sub(end, begin));
                let across: V = unit(sub(
                    *(&raw mut slab0.front as *mut V).offset(1isize),
                    *(&raw mut slab0.front as *mut V).offset(0isize),
                ));
                (*layout).break_a = add(
                    sub(
                        *(&raw mut slab0.front as *mut V).offset(0isize),
                        mul(across, 2.0f64),
                    ),
                    mul(travel0, s - sl),
                );
                (*layout).break_b = add(
                    add(
                        *(&raw mut slab0.front as *mut V).offset(1isize),
                        mul(across, 2.0f64),
                    ),
                    mul(travel0, s + sl),
                );
                (*layout).break_at = (*layout).path + s;
            } else {
                (*layout).break_a = *(&raw mut slab0.front as *mut V).offset(0isize);
                (*layout).break_b = *(&raw mut slab0.front as *mut V).offset(1isize);
                (*layout).break_at = (*layout).path;
            }
        }
    }
    (*layout).path += len;
    slab0.end = (*layout).path;
    if (*f).index == 1 || (*f).index == (*layout).risers / 2 {
        (*layout).label = mul(
            add(
                add(
                    *(&raw mut slab0.front as *mut V).offset(0isize),
                    *(&raw mut slab0.front as *mut V).offset(1isize),
                ),
                add(
                    *(&raw mut slab0.back as *mut V).offset(0isize),
                    *(&raw mut slab0.back as *mut V).offset(1isize),
                ),
            ),
            0.25f64,
        );
    }
    if !(*f).visitor.is_null() {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *mut Tread)>((*f).visitor)(
            (*f).context,
            &raw mut slab0,
        );
    }
}

unsafe fn section(f: *mut Flight, start: V, across: V, up: V, landing: bool, ramp: bool) {
    let mut q: [V; 4] = [
        start,
        add(start, across),
        add(add(start, across), up),
        add(start, up),
    ];
    emit(
        f,
        &raw mut q as *mut V,
        4,
        *(&raw mut q as *mut V).offset(0isize),
        *(&raw mut q as *mut V).offset(1isize),
        *(&raw mut q as *mut V).offset(3isize),
        *(&raw mut q as *mut V).offset(2isize),
        landing,
        ramp,
    );
}

unsafe fn run(f: *mut Flight, a: V, axis: V, count0: i32) {
    let across: V = mul(perp(axis), -(*f).width);
    let up: V = mul(axis, (*f).tread);
    (*f).flight = {
        let place = &raw mut (*f).runs;
        *place += 1;
        *place
    };
    if ((*f).flight <= ((size_of::<[i32; 2]>() / size_of::<i32>()) as i32)) {
        (*(&raw mut (*f).layout.flights as *mut i32).offset(((*f).flight - 1) as isize)) = count0;
    }
    (*f).count = count0;
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                (*f).step_index = i;
                section(f, add(a, mul(up, i as f64)), across, up, false, false);
            }
            i += 1;
        }
    }
    (*f).flight = 0;
}

unsafe fn best_risers(rise: f64, target: f64, maximum: f64) -> i32 {
    let mut n: i32 = clamp(ceil(rise / maximum - 1e-09f64), 1.0f64, 512.0f64) as i32;
    while (n < 512
        && fabs(rise / ((n + 1) as f64) - target) < fabs(rise / (n as f64) - target) - 1e-09f64)
    {
        n += 1;
    }
    return n;
}

unsafe fn stair_count(cfg: *mut Json, o: *mut Json, rise: f64) -> i32 {
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let automatic: i32 = best_risers(
        rise,
        if (spiral as i32) != 0 {
            8.25f64
        } else {
            clamp(
                number(cfg, c"targetRiser".as_ptr().cast_mut(), 6.75f64),
                1.0f64,
                30.0f64,
            )
        },
        if (spiral as i32) != 0 {
            9.5f64
        } else {
            clamp(
                number(cfg, c"maxRiser".as_ptr().cast_mut(), 7.75f64),
                1.0f64,
                30.0f64,
            )
        },
    );
    return clamp(
        round(number(o, c"risers".as_ptr().cast_mut(), automatic as f64)),
        1.0f64,
        512.0f64,
    ) as i32;
}

unsafe fn landing_rise(cfg: *mut Json, o: *mut Json, height: f64) -> f64 {
    let n: i32 = stair_count(cfg, null_mut::<Json>(), height);
    return number(
        o,
        c"rise".as_ptr().cast_mut(),
        (ceil((n as f64) * 0.5f64) * height) / (n as f64),
    );
}

unsafe fn entry_distance(l: *mut Json, origin: V, forward: V) -> f64 {
    let angle: f64 = -num(l, c"rotation".as_ptr().cast_mut());
    let pos: V = rotate(sub(origin, xy(l)), angle);
    let d: V = rotate(forward, angle);
    let w: f64 = num(l, c"width".as_ptr().cast_mut()) * 0.5f64;
    let h: f64 = number(l, c"length".as_ptr().cast_mut(), 2.0f64 * w) * 0.5f64;
    let mut first: f64 = -(1e+300f64 as f32) as f64;
    let mut last: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < 2 {
            {
                let x: f64 = if i != 0 { pos.y } else { pos.x };
                let u: f64 = if i != 0 { d.y } else { d.x };
                let span: f64 = if i != 0 { h } else { w };
                if fabs(u) < 1e-09f64 {
                    if fabs(x) > span {
                        return f64::INFINITY;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = ((-span) - x) / u;
                let b: f64 = (span - x) / u;
                first = fmax(first, fmin(a, b));
                last = fmin(last, fmax(a, b));
            }
            i += 1;
        }
    }
    return if last >= first && last >= 0.0f64 {
        first
    } else {
        f64::INFINITY
    };
}

#[no_mangle]
pub unsafe extern "C" fn down_drop(p: *mut Json, l: *mut Json) -> f64 {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let z: f64 = num(l, c"elevation".as_ptr().cast_mut());
    {
        let mut i: i32 = 1;
        while i < count(levels) {
            if at(levels, i) == l {
                let below: *mut Json = at(levels, i - 1);
                let h: f64 = z - num(below, c"elevation".as_ptr().cast_mut());
                if ((is(
                    below,
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || num(below, c"height".as_ptr().cast_mut()) >= 72.0f64)
                    && h >= 6.0f64
                {
                    return h;
                }
            }
            i += 1;
        }
    }
    let drop0: f64 = z - number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p));
    return if drop0 >= 6.0f64 { drop0 } else { 30.0f64 };
}

unsafe fn resolve_heights(p: *mut Json, o: *mut Json) -> StairLayout {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let all: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let cfg: *mut Json = get(settings(p), c"stairs".as_ptr().cast_mut());
    let l: *mut Json = find_id(levels, text(o, c"levelId".as_ptr().cast_mut()));
    let mut above: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if l == at(levels, i) {
                above = at(levels, i + 1);
            }
            i += 1;
        }
    }
    let floor0: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let mut height: f64 = if !above.is_null() {
        (num(above, c"elevation".as_ptr().cast_mut()) - floor0)
    } else {
        (number(l, c"height".as_ptr().cast_mut(), 96.0f64)
            + number(settings(p), c"floorThickness".as_ptr().cast_mut(), 12.0f64))
    };
    height = clamp(height, 1.0f64, 100000.0f64);
    let len: f64 = clamp(
        number(o, c"length".as_ptr().cast_mut(), 360.0f64),
        1.0f64,
        100000.0f64,
    );
    let ramp: bool = is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut());
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let mut result: StairLayout = StairLayout {
        base: floor0,
        upper: above,
        floor: floor0,
        floor_height: height,
        ..zeroed()
    };
    if is(
        o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    ) {
        result.rise = landing_rise(cfg, o, height);
        return result;
    }
    if !get(o, c"bottom".as_ptr().cast_mut()).is_null() {
        result.base = num(o, c"bottom".as_ptr().cast_mut());
        result.rise = fmax(1.0f64, number(o, c"rise".as_ptr().cast_mut(), height));
    } else if flag(o, c"down".as_ptr().cast_mut()) {
        result.rise = fmax(
            1.0f64,
            number(
                o,
                c"rise".as_ptr().cast_mut(),
                if (ramp as i32) != 0 {
                    fmin(30.0f64, len / 12.0f64)
                } else {
                    down_drop(p, l)
                },
            ),
        );
        result.base = floor0 - result.rise;
        result.down = true;
        return result;
    } else {
        let mut start: V = xy(o);
        let direction: V = rotate(
            v(0.0f64, -1i32 as f64),
            num(o, c"rotation".as_ptr().cast_mut()),
        );
        if (spiral as i32) != 0
            || (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"curved".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            let w: f64 = num(o, c"width".as_ptr().cast_mut());
            let r: f64 = number(
                o,
                c"innerRadius".as_ptr().cast_mut(),
                if (spiral as i32) != 0 {
                    2.25f64
                } else {
                    48.0f64
                },
            ) + (if (spiral as i32) != 0 {
                (w / 2.0f64)
            } else {
                clamp(
                    number(o, c"walkline".as_ptr().cast_mut(), 12.0f64),
                    1.0f64,
                    w,
                )
            });
            start = add(
                start,
                mul(
                    perp(direction),
                    if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0
                    {
                        r
                    } else {
                        (-r)
                    },
                ),
            );
        }
        let mut base: f64 = 0.0f64;
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(all) {
                {
                    let other: *mut Json = at(all, i);
                    if other == o
                        || !is(
                            other,
                            c"type".as_ptr().cast_mut(),
                            c"landing".as_ptr().cast_mut(),
                        )
                        || !is(other, c"levelId".as_ptr().cast_mut(), id(l))
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let c: V = rotate(
                        sub(start, xy(other)),
                        -num(other, c"rotation".as_ptr().cast_mut()),
                    );
                    if fabs(c.x) > num(other, c"width".as_ptr().cast_mut()) / 2.0f64 + 2.0f64
                        || fabs(c.y)
                            > number(
                                other,
                                c"length".as_ptr().cast_mut(),
                                num(other, c"width".as_ptr().cast_mut()),
                            ) / 2.0f64
                                + 2.0f64
                    {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let h: f64 = landing_rise(cfg, other, height);
                    if h > base {
                        base = h;
                        result.bottom_landing = other;
                    }
                }
                i += 1;
            }
        }
        result.base = floor0 + base;
        result.rise = number(
            o,
            c"rise".as_ptr().cast_mut(),
            if (ramp as i32) != 0 {
                fmin(30.0f64, len / 12.0f64)
            } else {
                (height - base)
            },
        );
        if get(o, c"rise".as_ptr().cast_mut()).is_null()
            && ((ramp as i32) != 0
                || (is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    c"straight".as_ptr().cast_mut(),
                ) as i32)
                    != 0)
        {
            let n: i32 = stair_count(cfg, o, fmax(1.0f64, height - base));
            let run0: f64 = if (ramp as i32) != 0 {
                len
            } else {
                (fmax((n - 1) as f64, 1.0f64) * number(o, c"tread".as_ptr().cast_mut(), 10.5f64))
            };
            {
                let mut j: i32 = 0;
                'cycle3: while j < count(all) {
                    {
                        let other: *mut Json = at(all, j);
                        if other == result.bottom_landing
                            || !is(
                                other,
                                c"type".as_ptr().cast_mut(),
                                c"landing".as_ptr().cast_mut(),
                            )
                            || !is(other, c"levelId".as_ptr().cast_mut(), id(l))
                        {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        let d: f64 = entry_distance(other, start, direction);
                        if d < 6.0f64
                            || d > run0 + 24.0f64
                            || (result.run_lock > 0.0f64 && d >= result.run_lock)
                        {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        let h: f64 = landing_rise(cfg, other, height);
                        if h <= base + 3.0f64 {
                            {
                                j += 1;
                                continue 'cycle3;
                            }
                        }
                        result.rise = h - base;
                        result.run_lock = d;
                        result.top_landing = other;
                    }
                    j += 1;
                }
            }
        }
        result.rise = fmax(1.0f64, result.rise);
    }
    result.reaches_above = !above.is_null()
        && fabs((result.base + result.rise) - num(above, c"elevation".as_ptr().cast_mut()))
            < 1.0f64;
    return result;
}

unsafe fn locked_tread(run0: f64, n: i32, nominal: f64) -> f64 {
    let t: f64 = if n > 0 { (run0 / (n as f64)) } else { 0.0f64 };
    return if t >= 6.0f64 && t <= 20.0f64 {
        t
    } else {
        nominal
    };
}

#[no_mangle]
pub unsafe extern "C" fn fit_stair_run(p: *mut Json, o: *mut Json, run0: f64, minimum: bool) {
    let cfg: *mut Json = get(settings(p), c"stairs".as_ptr().cast_mut());
    if is(
        o,
        c"treadLock".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
    ) {
        setnum(
            o,
            c"risers".as_ptr().cast_mut(),
            clamp(
                round(run0 / fmax(1.0f64, num(o, c"tread".as_ptr().cast_mut()))) + 1.0f64,
                2.0f64,
                80.0f64,
            ),
        );
        return;
    }
    let h: StairLayout = resolve_heights(p, o);
    let n: i32 = stair_count(cfg, o, h.rise);
    let mut t: f64 = round(
        locked_tread(
            run0,
            n - 1,
            number(o, c"tread".as_ptr().cast_mut(), 10.5f64),
        ) * 16.0f64,
    ) / 16.0f64;
    if (minimum as i32) != 0 && (*text(o, c"treadLock".as_ptr().cast_mut())) == 0 {
        t = fmax(t, number(cfg, c"minTread".as_ptr().cast_mut(), 10.0f64));
    }
    setnum(o, c"tread".as_ptr().cast_mut(), t);
}

#[no_mangle]
pub unsafe extern "C" fn stair_seed(p: *mut Json, level: *mut Json, kind: i32) -> *mut Json {
    if (kind < 0 || kind >= ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
        return null_mut::<Json>();
    }
    let o: *mut Json = node(OBJECT);
    let cfg: *mut Json = get(settings(p), c"stairs".as_ptr().cast_mut());
    setstr(o, c"levelId".as_ptr().cast_mut(), id(level));
    setstr(
        o,
        c"type".as_ptr().cast_mut(),
        *(&raw mut stair_types as *mut *mut i8).offset(kind as isize),
    );
    let platform: bool = kind == 7;
    let spiral: bool = kind == 4;
    let ramp: bool = kind == 6;
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        if (spiral as i32) != 0 {
            27.75f64
        } else {
            (if (ramp as i32) != 0 {
                42.0f64
            } else {
                (if (platform as i32) != 0 {
                    39.0f64
                } else {
                    number(cfg, c"width".as_ptr().cast_mut(), 36.0f64)
                })
            })
        },
    );
    setnum(
        o,
        c"tread".as_ptr().cast_mut(),
        if kind >= 6 {
            0.0f64
        } else {
            number(cfg, c"tread".as_ptr().cast_mut(), 10.5f64)
        },
    );
    setnum(
        o,
        c"nosing".as_ptr().cast_mut(),
        if kind >= 6 || (spiral as i32) != 0 {
            0.0f64
        } else {
            number(cfg, c"nosing".as_ptr().cast_mut(), 1.0f64)
        },
    );
    setbool(o, c"railLeft".as_ptr().cast_mut(), !platform);
    setbool(o, c"railRight".as_ptr().cast_mut(), !platform);
    setnum(
        o,
        c"railHeight".as_ptr().cast_mut(),
        number(cfg, c"railHeight".as_ptr().cast_mut(), 36.0f64),
    );
    setstr(
        o,
        c"railStyle".as_ptr().cast_mut(),
        if (*text(cfg, c"railStyle".as_ptr().cast_mut()) as i32) != 0 {
            text(cfg, c"railStyle".as_ptr().cast_mut())
        } else {
            c"balusters".as_ptr().cast_mut()
        },
    );
    setstr(
        o,
        c"stringers".as_ptr().cast_mut(),
        if (*text(cfg, c"stringers".as_ptr().cast_mut()) as i32) != 0 {
            text(cfg, c"stringers".as_ptr().cast_mut())
        } else {
            c"closed".as_ptr().cast_mut()
        },
    );
    if kind >= 1 && kind <= 5 {
        setstr(o, c"turn".as_ptr().cast_mut(), c"right".as_ptr().cast_mut());
    }
    if kind == 2 {
        setnum(o, c"gap".as_ptr().cast_mut(), 4.0f64);
    }
    if spiral {
        setnum(o, c"innerRadius".as_ptr().cast_mut(), 2.25f64);
        setnum(o, c"treadAngle".as_ptr().cast_mut(), 30.0f64);
        setbool(o, c"openRisers".as_ptr().cast_mut(), true);
    }
    if kind == 5 {
        setnum(o, c"innerRadius".as_ptr().cast_mut(), 48.0f64);
    }
    if (ramp as i32) != 0 || (platform as i32) != 0 {
        setnum(
            o,
            c"length".as_ptr().cast_mut(),
            if (ramp as i32) != 0 {
                360.0f64
            } else {
                num(o, c"width".as_ptr().cast_mut())
            },
        );
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn new_stair(
    p: *mut Json,
    level: *mut Json,
    kind: i32,
    mut a: V,
    mut b: V,
    down: bool,
) -> *mut Json {
    let draft: *mut Json = stair_seed(p, level, kind);
    if draft.is_null() {
        return null_mut::<Json>();
    }
    let o: *mut Json = create(p, c"stairs".as_ptr().cast_mut(), id(level));
    merge_fields(o, draft);
    drop(draft);
    let ramp: bool = kind == 6;
    let platform: bool = kind == 7;
    let mut angle: f64 = atan2(b.y - a.y, b.x - a.x) + 3.141592653589793f64 / 2.0f64;
    if (down as i32) != 0 && !platform {
        let temp: V = a;
        a = b;
        b = temp;
        angle += 3.141592653589793f64;
        setbool(o, c"down".as_ptr().cast_mut(), true);
    }
    setxy(
        o,
        if (platform as i32) != 0 {
            mul(add(a, b), 0.5f64)
        } else {
            a
        },
    );
    setnum(
        o,
        c"rotation".as_ptr().cast_mut(),
        remainder(angle, 2.0f64 * 3.141592653589793f64),
    );
    if (ramp as i32) != 0 || (platform as i32) != 0 {
        setnum(
            o,
            c"length".as_ptr().cast_mut(),
            clamp(dist(a, b), 12.0f64, 1200.0f64),
        );
    }
    if kind == 0 {
        fit_stair_run(p, o, dist(a, b), true);
    }
    if (down as i32) != 0 && kind == 0 {
        let layout: StairLayout = stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
        setxy(
            o,
            sub(
                b,
                mul(
                    rotate(v(0.0f64, -1i32 as f64), angle),
                    layout.tread * (layout.treads as f64),
                ),
            ),
        );
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn spiral_well_half(o: *mut Json) -> f64 {
    return clamp(
        number(o, c"innerRadius".as_ptr().cast_mut(), 2.25f64),
        0.5f64,
        10000.0f64,
    ) + clamp(
        number(o, c"width".as_ptr().cast_mut(), 36.0f64),
        1.0f64,
        10000.0f64,
    ) + 1.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn stair_layout(
    p: *mut Json,
    o: *mut Json,
    visitor: *mut c_void,
    context: *mut c_void,
) -> StairLayout {
    let defaults: *mut Json = get(settings(p), c"stairs".as_ptr().cast_mut());
    let mut h: StairLayout = resolve_heights(p, o);
    let ramp: bool = is(o, c"type".as_ptr().cast_mut(), c"ramp".as_ptr().cast_mut());
    let landing: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"landing".as_ptr().cast_mut(),
    );
    let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
    let angle: bool = is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut());
    let winder: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"winder".as_ptr().cast_mut(),
    );
    let split_landing: bool =
        (u as i32) != 0 && (flag(o, c"splitLanding".as_ptr().cast_mut()) as i32) != 0;
    let spiral: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    );
    let curved: bool = is(
        o,
        c"type".as_ptr().cast_mut(),
        c"curved".as_ptr().cast_mut(),
    );
    let w: f64 = clamp(
        number(o, c"width".as_ptr().cast_mut(), 36.0f64),
        1.0f64,
        10000.0f64,
    );
    let half: f64 = w * 0.5f64;
    let mut t: f64 = clamp(
        number(o, c"tread".as_ptr().cast_mut(), 10.5f64),
        0.1f64,
        1000.0f64,
    );
    let rise: f64 = clamp(h.rise, 1.0f64, 100000.0f64);
    let mut len: f64 = clamp(
        number(
            o,
            c"length".as_ptr().cast_mut(),
            if (landing as i32) != 0 { w } else { 360.0f64 },
        ),
        1.0f64,
        100000.0f64,
    );
    let minimum: i32 = if (winder as i32) != 0 {
        5
    } else {
        (if (split_landing as i32) != 0 {
            4
        } else {
            (if (angle as i32) != 0 || (u as i32) != 0 {
                3
            } else {
                2
            })
        })
    };
    let n: i32 = if (landing as i32) != 0 || (ramp as i32) != 0 {
        1
    } else {
        (clamp(
            stair_count(defaults, o, rise) as f64,
            minimum as f64,
            512.0f64,
        ) as i32)
    };
    if h.run_lock > 0.0f64 {
        if ramp {
            len = h.run_lock;
        } else {
            t = locked_tread(h.run_lock, n - 1, t);
        }
    }
    h.tread = if (ramp as i32) != 0 || (landing as i32) != 0 {
        len
    } else {
        t
    };
    h.riser = if (landing as i32) != 0 || (ramp as i32) != 0 {
        0.0f64
    } else {
        (rise / (n as f64))
    };
    if !landing && !ramp && !spiral {
        h.high_riser =
            h.riser > number(defaults, c"maxRiser".as_ptr().cast_mut(), 7.75f64) + 1e-06f64;
        h.short_tread = t < number(defaults, c"minTread".as_ptr().cast_mut(), 10.0f64) - 1e-06f64;
    }
    let mut f: Flight = Flight {
        layout: h,
        origin: xy(o),
        turn: (if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        }) as f64,
        rotation: num(o, c"rotation".as_ptr().cast_mut()),
        width: w,
        tread: t,
        step: rise / (n as f64),
        stair: o,
        spiral: spiral,
        visitor: visitor,
        context: context,
        ..zeroed()
    };
    f.layout.rise = rise;
    f.layout.risers = if (ramp as i32) != 0 || (landing as i32) != 0 {
        0
    } else {
        n
    };
    if (ramp as i32) != 0 || (landing as i32) != 0 {
        section(
            &raw mut f,
            v(
                -half,
                if (landing as i32) != 0 {
                    ((-len) / 2.0f64)
                } else {
                    0.0f64
                },
            ),
            v(w, 0.0f64),
            v(0.0f64, len),
            landing,
            ramp,
        );
    } else if (spiral as i32) != 0 || (curved as i32) != 0 {
        let inner: f64 = clamp(
            number(
                o,
                c"innerRadius".as_ptr().cast_mut(),
                if (spiral as i32) != 0 {
                    2.25f64
                } else {
                    48.0f64
                },
            ),
            0.5f64,
            10000.0f64,
        );
        let outer: f64 = inner + w;
        let radius: f64 = inner
            + clamp(
                number(o, c"walkline".as_ptr().cast_mut(), 12.0f64),
                1.0f64,
                w,
            );
        let da: f64 = clamp(
            if (spiral as i32) != 0 {
                ((number(o, c"treadAngle".as_ptr().cast_mut(), 30.0f64) * 3.141592653589793f64)
                    / 180.0f64)
            } else {
                (t / radius)
            },
            0.001f64,
            3.141592653589793f64 / 2.0f64,
        );
        let mut segments: i32 = ceil((da * 30.0f64) / 3.141592653589793f64) as i32;
        if segments < 2 {
            segments = 2;
        }
        if segments > 15 {
            segments = 15;
        }
        {
            let mut i: i32 = 0;
            while i < n - 1 {
                {
                    let mut q: [V; 32] = [zeroed::<V>(); 32];
                    {
                        let mut j: i32 = 0;
                        while j <= segments {
                            {
                                let phi: f64 = ((i as f64) + (j as f64) / (segments as f64)) * da;
                                let p0: V = v(-cos(phi), sin(phi));
                                (*(&raw mut q as *mut V).offset(j as isize)) = mul(p0, inner);
                                (*(&raw mut q as *mut V)
                                    .offset(((segments * 2 + 1) - j) as isize)) = mul(p0, outer);
                            }
                            j += 1;
                        }
                    }
                    emit(
                        &raw mut f,
                        &raw mut q as *mut V,
                        2 * segments + 2,
                        *(&raw mut q as *mut V).offset((segments * 2 + 1) as isize),
                        *(&raw mut q as *mut V).offset(0isize),
                        *(&raw mut q as *mut V).offset((segments + 1) as isize),
                        *(&raw mut q as *mut V).offset(segments as isize),
                        false,
                        false,
                    );
                }
                i += 1;
            }
        }
        if spiral {
            let r: f64 = spiral_well_half(o);
            let phi: f64 = ((n - 1) as f64) * da;
            let radial: V = v(-cos(phi), sin(phi));
            let axis: V = mul(perp(radial), -1i32 as f64);
            let mut q: [V; 8] = {
                let mut values = [zeroed::<V>(); 8];
                values[0] = v(-r, -r);
                values[1] = v(r, -r);
                values[2] = v(r, r);
                values[3] = v(-r, r);
                values
            };
            let mut temp: [V; 8] = [zeroed::<V>(); 8];
            let mut count0: i32 = clip_polygon(
                &raw mut q as *mut V,
                4,
                radial,
                0.0f64,
                &raw mut temp as *mut V,
                8,
            );
            count0 = clip_polygon(
                &raw mut temp as *mut V,
                count0,
                axis,
                0.0f64,
                &raw mut q as *mut V,
                8,
            );
            emit(
                &raw mut f,
                &raw mut q as *mut V,
                count0,
                mul(radial, outer),
                mul(radial, inner),
                mul(axis, r),
                v(0.0f64, 0.0f64),
                true,
                false,
            );
        }
    } else if (angle as i32) != 0 || (u as i32) != 0 || (winder as i32) != 0 {
        let extra: i32 = if (winder as i32) != 0 {
            2
        } else {
            (if (split_landing as i32) != 0 { 1 } else { 0 })
        };
        let split: i32 = clamp(
            round(number(
                o,
                c"split".as_ptr().cast_mut(),
                ceil(((n - extra) as f64) / 2.0f64),
            )),
            1.0f64,
            (n - 1 - extra) as f64,
        ) as i32;
        let y: f64 = ((split - 1) as f64) * t;
        let gap: f64 = clamp(
            number(o, c"gap".as_ptr().cast_mut(), 4.0f64),
            0.0f64,
            10000.0f64,
        );
        run(&raw mut f, v(-half, 0.0f64), v(0.0f64, 1.0f64), split - 1);
        if winder {
            let k: f64 = w / sqrt(3.0f64);
            let p0: V = v(half, y);
            let mut corner: [V; 5] = [
                v(-half, y),
                v(-half, y + k),
                v(-half, y + w),
                v(half - k, y + w),
                v(half, y + w),
            ];
            let mut first: [V; 3] = [
                p0,
                *(&raw mut corner as *mut V).offset(0isize),
                *(&raw mut corner as *mut V).offset(1isize),
            ];
            let mut second: [V; 4] = [
                p0,
                *(&raw mut corner as *mut V).offset(1isize),
                *(&raw mut corner as *mut V).offset(2isize),
                *(&raw mut corner as *mut V).offset(3isize),
            ];
            let mut third: [V; 3] = [
                p0,
                *(&raw mut corner as *mut V).offset(3isize),
                *(&raw mut corner as *mut V).offset(4isize),
            ];
            emit(
                &raw mut f,
                &raw mut first as *mut V,
                3,
                *(&raw mut corner as *mut V).offset(0isize),
                p0,
                *(&raw mut corner as *mut V).offset(1isize),
                p0,
                false,
                false,
            );
            emit(
                &raw mut f,
                &raw mut second as *mut V,
                4,
                *(&raw mut corner as *mut V).offset(1isize),
                p0,
                *(&raw mut corner as *mut V).offset(3isize),
                p0,
                false,
                false,
            );
            emit(
                &raw mut f,
                &raw mut third as *mut V,
                3,
                *(&raw mut corner as *mut V).offset(3isize),
                p0,
                *(&raw mut corner as *mut V).offset(4isize),
                p0,
                false,
                false,
            );
        } else {
            let across: f64 = if (u as i32) != 0 {
                (if (split_landing as i32) != 0 {
                    (w + gap / 2.0f64)
                } else {
                    (2.0f64 * w + gap)
                })
            } else {
                w
            };
            section(
                &raw mut f,
                v(-half, y),
                v(across, 0.0f64),
                v(0.0f64, w),
                true,
                false,
            );
            if split_landing {
                section(
                    &raw mut f,
                    v((-half) + across, y),
                    v(across, 0.0f64),
                    v(0.0f64, w),
                    true,
                    false,
                );
            }
        }
        if u {
            run(
                &raw mut f,
                v(half + w + gap, y),
                v(0.0f64, -1i32 as f64),
                n - split - extra - 1,
            );
        } else {
            run(
                &raw mut f,
                v(half, y + w),
                v(1.0f64, 0.0f64),
                n - split - extra - 1,
            );
        }
    } else {
        run(&raw mut f, v(-half, 0.0f64), v(0.0f64, 1.0f64), n - 1);
    }
    return f.layout;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StairCuts {
    pub o: *mut Json,
    pub rings: *mut Json,
    pub last: *mut Json,
    pub threshold: f64,
    pub lo: [f64; 2],
    pub hi: [f64; 2],
    pub vertices: i32,
}
unsafe fn poly_vertices(q: *mut V, n: i32) -> *mut Json {
    let r: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            push(r, point(*q.offset(i as isize)));
            i += 1;
        }
    }
    return r;
}

unsafe extern "C" fn open_tread(ctx: *mut c_void, step: *mut Tread) {
    let cuts: *mut StairCuts = ctx as *mut StairCuts;
    let n: i32 = (*step).count;
    if n < 3 || n > 32 || (*cuts).vertices + n > 4096 {
        return;
    }
    let mut q: *mut V = (*step).points;
    let mut trimmed: [V; 4] = [zeroed::<V>(); 4];
    if ((*step).flight != 0 || ((*step).ramp as i32) != 0) && n == 4 {
        let rise: f64 = fmax((*step).step, 1e-09f64);
        let base: f64 = (*step).top
            - (if ((*step).ramp as i32) != 0 {
                rise
            } else {
                0.0f64
            });
        let fraction: f64 = ((*cuts).threshold - base) / rise;
        if fraction >= 1.0f64 - 1e-08f64 {
            return;
        }
        if fraction > 0.0f64 {
            (*(&raw mut trimmed as *mut V).offset(0isize)) = add(
                *q.offset(0isize),
                mul(sub(*q.offset(3isize), *q.offset(0isize)), fraction),
            );
            (*(&raw mut trimmed as *mut V).offset(1isize)) = add(
                *q.offset(1isize),
                mul(sub(*q.offset(2isize), *q.offset(1isize)), fraction),
            );
            (*(&raw mut trimmed as *mut V).offset(2isize)) = *q.offset(2isize);
            (*(&raw mut trimmed as *mut V).offset(3isize)) = *q.offset(3isize);
            q = &raw mut trimmed as *mut V;
        }
        if (*step).flight > 0 && (*step).flight <= 2 {
            let u: V = rotate(
                v(0.0f64, -1i32 as f64),
                num((*cuts).o, c"rotation".as_ptr().cast_mut()),
            );
            let a: f64 = dot(sub(*q.offset(0isize), xy((*cuts).o)), u);
            let b: f64 = dot(sub(*q.offset(3isize), xy((*cuts).o)), u);
            let j: i32 = (*step).flight - 1;
            (*(&raw mut (*cuts).lo as *mut f64).offset(j as isize)) = fmin(
                *(&raw mut (*cuts).lo as *mut f64).offset(j as isize),
                fmin(a, b),
            );
            (*(&raw mut (*cuts).hi as *mut f64).offset(j as isize)) = fmax(
                *(&raw mut (*cuts).hi as *mut f64).offset(j as isize),
                fmax(a, b),
            );
        }
    } else if (*step).top <= (*cuts).threshold {
        return;
    }
    if (*step).flight != 0
        && n == 4
        && count((*cuts).last) == 4
        && dist(*q.offset(0isize), xy(at((*cuts).last, 3))) < 1e-05f64
        && dist(*q.offset(1isize), xy(at((*cuts).last, 2))) < 1e-05f64
    {
        setxy(at((*cuts).last, 2), *q.offset(2isize));
        setxy(at((*cuts).last, 3), *q.offset(3isize));
        return;
    }
    let r: *mut Json = push((*cuts).rings, poly_vertices(q, n));
    (*cuts).last = if (*step).flight != 0 {
        r
    } else {
        null_mut::<Json>()
    };
    (*cuts).vertices += n;
}

unsafe fn weld_outlines(rings: *mut Json) -> *mut Json {
    if count(rings) <= 1 {
        return rings;
    }
    let union0: *mut Json = shape_boolean(rings, null_mut::<Json>(), SHAPE_UNION);
    if union0.is_null() {
        return rings;
    }
    {
        let mut i: i32 = 0;
        while i < count(union0) {
            if polygon_signed_area(at(union0, i)) < 0.0f64 {
                drop(union0);
                return rings;
            }
            i += 1;
        }
    }
    drop(rings);
    return union0;
}

#[no_mangle]
pub unsafe extern "C" fn stair_well(p: *mut Json, o: *mut Json, upper: *mut Json) -> *mut Json {
    let clearance: f64 = clamp(
        number(
            get(settings(p), c"stairs".as_ptr().cast_mut()),
            c"headroom".as_ptr().cast_mut(),
            80.0f64,
        ),
        1.0f64,
        600.0f64,
    );
    let mut cuts: StairCuts = StairCuts {
        o: o,
        rings: node(ARRAY),
        threshold: num(upper, c"elevation".as_ptr().cast_mut())
            - num(upper, c"floorThickness".as_ptr().cast_mut())
            - clearance,
        lo: [f64::INFINITY, f64::INFINITY],
        hi: [-(1e+300f64 as f32) as f64, -(1e+300f64 as f32) as f64],
        ..zeroed()
    };
    if is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    ) {
        let l: StairLayout = stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
        if l.base + l.rise > cuts.threshold {
            let side: f64 = 2.0f64 * spiral_well_half(o);
            let mut q: [V; 4] = [zeroed::<V>(); 4];
            footprint(
                xy(o),
                num(o, c"rotation".as_ptr().cast_mut()),
                side,
                side,
                &raw mut q as *mut V,
            );
            push(cuts.rings, poly_vertices(&raw mut q as *mut V, 4));
        }
        return cuts.rings;
    }
    stair_layout(
        p,
        o,
        open_tread as *mut c_void,
        &raw mut cuts as *mut c_void,
    );
    if is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) {
        let lo: f64 = fmax(
            *(&raw mut cuts.lo as *mut f64).offset(0isize),
            *(&raw mut cuts.lo as *mut f64).offset(1isize),
        );
        let hi: f64 = fmin(
            *(&raw mut cuts.hi as *mut f64).offset(0isize),
            *(&raw mut cuts.hi as *mut f64).offset(1isize),
        );
        let gap: f64 = number(o, c"gap".as_ptr().cast_mut(), 4.0f64);
        if hi > lo && gap > 0.0f64 {
            let mut q: [V; 4] = [zeroed::<V>(); 4];
            let center: V = v(
                (num(o, c"width".as_ptr().cast_mut()) + gap)
                    * 0.5f64
                    * ((if (is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32)
                        != 0
                    {
                        (-1i32)
                    } else {
                        1
                    }) as f64),
                (-(lo + hi)) * 0.5f64,
            );
            footprint(
                add(
                    xy(o),
                    rotate(center, num(o, c"rotation".as_ptr().cast_mut())),
                ),
                num(o, c"rotation".as_ptr().cast_mut()),
                gap,
                hi - lo,
                &raw mut q as *mut V,
            );
            push(cuts.rings, poly_vertices(&raw mut q as *mut V, 4));
        }
    }
    return weld_outlines(cuts.rings);
}

#[no_mangle]
pub unsafe extern "C" fn through_floor(p: *mut Json, o: *mut Json, index: i32) -> bool {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let upper: *mut Json = at(levels, index);
    let lower: *mut Json = at(levels, index - 1);
    let down: bool = (flag(o, c"down".as_ptr().cast_mut()) as i32) != 0
        && get(o, c"bottom".as_ptr().cast_mut()).is_null()
        && !is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        );
    return !upper.is_null()
        && (is(
            o,
            c"levelId".as_ptr().cast_mut(),
            id(if (down as i32) != 0 { upper } else { lower }),
        ) as i32)
            != 0
        && (option(o, c"autoStairwell".as_ptr().cast_mut(), true) as i32) != 0
        && (!down
            || (!lower.is_null()
                && ((is(
                    lower,
                    c"kind".as_ptr().cast_mut(),
                    c"floor".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || num(lower, c"height".as_ptr().cast_mut()) >= 72.0f64)));
}

#[no_mangle]
pub unsafe extern "C" fn stair_outlines(p: *mut Json, index: i32, sources: *mut Json) -> *mut Json {
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let upper: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), index);
    if upper.is_null() || count(stairs) == 0 {
        return null_mut::<Json>();
    }
    let rings: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(stairs) {
            {
                let o: *mut Json = at(stairs, i);
                if !through_floor(p, o, index) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let well: *mut Json = stair_well(p, o, upper);
                {
                    let mut j: i32 = 0;
                    while j < count(well) {
                        {
                            push(rings, copy(at(well, j)));
                            if !sources.is_null() {
                                let poly: *mut Json = at(well, j);
                                let a: V = xy(at(poly, 0));
                                let b: V = xy(at(poly, 1));
                                let area: f64 = polygon_signed_area(poly);
                                let q: V = add(
                                    mul(add(a, b), 0.5f64),
                                    mul(perp(unit(sub(b, a))), copysign(0.01f64, area)),
                                );
                                let sample: *mut Json = push(sources, point(q));
                                setnum(sample, c"index".as_ptr().cast_mut(), i as f64);
                                setnum(sample, c"area".as_ptr().cast_mut(), fabs(area));
                            }
                        }
                        j += 1;
                    }
                }
                drop(well);
            }
            i += 1;
        }
    }
    return weld_outlines(rings);
}

#[no_mangle]
pub unsafe extern "C" fn stair_openings(p: *mut Json, index: i32) -> *mut Json {
    return stair_outlines(p, index, null_mut::<Json>());
}

#[no_mangle]
pub unsafe extern "C" fn stair_center(p: *mut Json, o: *mut Json) -> V {
    let b: Bounds = stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>()).local;
    return add(
        xy(o),
        rotate(
            mul(add(b.lo, b.hi), 0.5f64),
            num(o, c"rotation".as_ptr().cast_mut()),
        ),
    );
}

unsafe fn swap_stair_sides(o: *mut Json, left: *mut i8, right: *mut i8) {
    let a: *mut Json = copy(get(o, left));
    let b: *mut Json = copy(get(o, right));
    if !a.is_null() {
        put(o, right, a);
    } else {
        unset(o, right);
    }
    if !b.is_null() {
        put(o, left, b);
    } else {
        unset(o, left);
    }
}

unsafe fn reverse_sections(o: *mut Json) {
    let edges: *mut Json = get(o, c"railEdges".as_ptr().cast_mut());
    if edges.is_null() {
        return;
    }
    let reversed: *mut Json = node(OBJECT);
    let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
    let l: bool = is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut());
    let turning: bool = (u as i32) != 0
        || (l as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"winder".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(edges) {
            {
                let e: *mut Json = at(edges, i);
                let key: *mut i8 = (*e).key;
                let mut sec: *mut i8 = strchr(key, 58);
                if sec.is_null()
                    || (strncmp(key, c"left:".as_ptr().cast_mut(), 5usize) != 0
                        && strncmp(key, c"right:".as_ptr().cast_mut(), 6usize) != 0)
                {
                    put(reversed, key, copy(e));
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                sec = sec.add(1);
                if turning {
                    if strcmp(sec, c"f1".as_ptr().cast_mut()) == 0 {
                        sec = c"f2".as_ptr().cast_mut();
                    } else if strcmp(sec, c"f2".as_ptr().cast_mut()) == 0 {
                        sec = c"f1".as_ptr().cast_mut();
                    } else if strcmp(sec, c"land-side".as_ptr().cast_mut()) == 0
                        && ((l as i32) != 0 || (u as i32) != 0)
                    {
                        sec = if (u as i32) != 0 {
                            c"land-far".as_ptr().cast_mut()
                        } else {
                            c"land-back".as_ptr().cast_mut()
                        };
                    } else if ((l as i32) != 0
                        && strcmp(sec, c"land-back".as_ptr().cast_mut()) == 0)
                        || ((u as i32) != 0 && strcmp(sec, c"land-far".as_ptr().cast_mut()) == 0)
                    {
                        sec = c"land-side".as_ptr().cast_mut();
                    }
                }
                let mut name: [i8; 96] = [0; 96];
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%s:%s".as_ptr().cast_mut(),
                    if (*key as i32) == 108 {
                        c"right".as_ptr().cast_mut()
                    } else {
                        c"left".as_ptr().cast_mut()
                    },
                    sec,
                );
                put(reversed, &raw mut name as *mut i8, copy(e));
            }
            i += 1;
        }
    }
    put(o, c"railEdges".as_ptr().cast_mut(), reversed);
}

#[no_mangle]
pub unsafe extern "C" fn reverse_stair(p: *mut Json, o: *mut Json) -> bool {
    if o.is_null()
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"landing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let mut h: StairLayout = stair_layout(p, o, null_mut::<c_void>(), null_mut::<c_void>());
    let end: V = mul(
        add(
            *(&raw mut h.top as *mut V).offset(0isize),
            *(&raw mut h.top as *mut V).offset(1isize),
        ),
        0.5f64,
    );
    let mut angle: f64 = num(o, c"rotation".as_ptr().cast_mut());
    let left: bool = is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut());
    let arc: bool = (is(
        o,
        c"type".as_ptr().cast_mut(),
        c"spiral".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"curved".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if arc {
        let mut radial: V = unit(sub(end, xy(o)));
        if left {
            radial = mul(radial, -1i32 as f64);
        }
        angle = atan2(radial.y, radial.x);
    } else {
        let u: bool = is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut());
        let el: bool = (is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut()) as i32) != 0
            || (is(
                o,
                c"type".as_ptr().cast_mut(),
                c"winder".as_ptr().cast_mut(),
            ) as i32)
                != 0;
        if (u as i32) != 0 || (el as i32) != 0 {
            setnum(
                o,
                c"split".as_ptr().cast_mut(),
                ((*(&raw mut h.flights as *mut i32).offset(1isize)) + 1) as f64,
            );
        }
        if el {
            angle += if (left as i32) != 0 {
                (3.141592653589793f64 / 2.0f64)
            } else {
                ((-3.141592653589793f64) / 2.0f64)
            };
        } else if !u {
            angle += 3.141592653589793f64;
        }
        setxy(o, end);
    }
    if (arc as i32) != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"u".as_ptr().cast_mut()) as i32) != 0
        || (is(o, c"type".as_ptr().cast_mut(), c"l".as_ptr().cast_mut()) as i32) != 0
        || (is(
            o,
            c"type".as_ptr().cast_mut(),
            c"winder".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            o,
            c"turn".as_ptr().cast_mut(),
            if (left as i32) != 0 {
                c"right".as_ptr().cast_mut()
            } else {
                c"left".as_ptr().cast_mut()
            },
        );
    }
    setnum(
        o,
        c"rotation".as_ptr().cast_mut(),
        remainder(angle, 2.0f64 * 3.141592653589793f64),
    );
    swap_stair_sides(
        o,
        c"railLeft".as_ptr().cast_mut(),
        c"railRight".as_ptr().cast_mut(),
    );
    swap_stair_sides(
        o,
        c"wallRailLeft".as_ptr().cast_mut(),
        c"wallRailRight".as_ptr().cast_mut(),
    );
    reverse_sections(o);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn convert_stair(p: *mut Json, o: *mut Json, type_: *mut i8) -> bool {
    if o.is_null()
        || type_.is_null()
        || (is(o, c"type".as_ptr().cast_mut(), type_) as i32) != 0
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
    let mut k: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while i < 6 {
            if strcmp(
                type_,
                *(&raw mut stair_types as *mut *mut i8).offset(i as isize),
            ) == 0
            {
                k = i;
            }
            i += 1;
        }
    }
    if k < 0 {
        return false;
    }
    let center: V = stair_center(p, o);
    setstr(
        o,
        c"type".as_ptr().cast_mut(),
        *(&raw mut stair_types as *mut *mut i8).offset(k as isize),
    );
    if k == 4 {
        setnum(o, c"innerRadius".as_ptr().cast_mut(), 2.25f64);
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            fmin(30.0f64, num(o, c"width".as_ptr().cast_mut())),
        );
        if get(o, c"treadAngle".as_ptr().cast_mut()).is_null() {
            setnum(o, c"treadAngle".as_ptr().cast_mut(), 30.0f64);
        }
        setnum(o, c"nosing".as_ptr().cast_mut(), 0.0f64);
    } else if k == 5 && num(o, c"innerRadius".as_ptr().cast_mut()) < 12.0f64 {
        setnum(o, c"innerRadius".as_ptr().cast_mut(), 48.0f64);
    }
    if k != 0 && get(o, c"turn".as_ptr().cast_mut()).is_null() {
        setstr(o, c"turn".as_ptr().cast_mut(), c"right".as_ptr().cast_mut());
    }
    if k == 2 {
        if get(o, c"gap".as_ptr().cast_mut()).is_null() {
            setnum(o, c"gap".as_ptr().cast_mut(), 4.0f64);
        }
    } else {
        unset(o, c"splitLanding".as_ptr().cast_mut());
    }
    let minimum: i32 = if k == 3 {
        5
    } else {
        (if k == 2 && (flag(o, c"splitLanding".as_ptr().cast_mut()) as i32) != 0 {
            4
        } else {
            (if k == 1 || k == 2 { 3 } else { 1 })
        })
    };
    if (num(o, c"risers".as_ptr().cast_mut()) < (minimum as f64)) {
        unset(o, c"risers".as_ptr().cast_mut());
    }
    unset(o, c"split".as_ptr().cast_mut());
    unset(o, c"railEdges".as_ptr().cast_mut());
    setxy(o, add(xy(o), sub(center, stair_center(p, o))));
    return true;
}

unsafe fn stair_range(s: *mut Json, key: *mut i8, lo: f64, hi: f64, integer: bool) {
    let a: *mut Json = get(s, key);
    if a.is_null() {
        return;
    }
    if (*a).kind != NUMBER {
        unset(s, key);
        return;
    }
    let x: f64 = clamp(
        if (integer as i32) != 0 {
            round((*a).number)
        } else {
            (*a).number
        },
        lo,
        hi,
    );
    if x != (*a).number {
        setnum(s, key, x);
    }
}

unsafe fn valid_style(o: *mut Json) -> bool {
    return (is(
        o,
        c"railStyle".as_ptr().cast_mut(),
        c"balusters".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"railStyle".as_ptr().cast_mut(),
            c"open".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"railStyle".as_ptr().cast_mut(),
            c"middle".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"railStyle".as_ptr().cast_mut(),
            c"solid".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"railStyle".as_ptr().cast_mut(),
            c"glass".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            o,
            c"railStyle".as_ptr().cast_mut(),
            c"cable".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn normalize_stairs(p: *mut Json, loading: bool) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let stairs: *mut Json = get(p, c"stairs".as_ptr().cast_mut());
    let cfg: *mut Json = get(settings(p), c"stairs".as_ptr().cast_mut());
    if (loading as i32) != 0
        && num(cfg, c"targetRiser".as_ptr().cast_mut()) == 7.0f64
        && get(cfg, c"minTread".as_ptr().cast_mut()).is_null()
    {
        let mut legacy: [*mut i8; 8] = [
            c"width".as_ptr().cast_mut(),
            c"tread".as_ptr().cast_mut(),
            c"nosing".as_ptr().cast_mut(),
            c"railHeight".as_ptr().cast_mut(),
            c"railStyle".as_ptr().cast_mut(),
            c"stringers".as_ptr().cast_mut(),
            c"maxRiser".as_ptr().cast_mut(),
            c"headroom".as_ptr().cast_mut(),
        ];
        let mut all: bool = true;
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                if get(cfg, *(&raw mut legacy as *mut *mut i8).offset(i as isize)).is_null() {
                    all = false;
                }
                i += 1;
            }
        }
        if all {
            unset(cfg, c"targetRiser".as_ptr().cast_mut());
        }
    }
    {
        let mut i: i32 = count(stairs) - 1;
        'cycle2: while i >= 0 {
            {
                let o: *mut Json = at(stairs, i);
                if (*id(o)) == 0 {
                    erase(p, o);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if find_id(levels, text(o, c"levelId".as_ptr().cast_mut())).is_null() {
                    if loading {
                        setstr(o, c"levelId".as_ptr().cast_mut(), id(site_floor(p)));
                    } else {
                        erase(p, o);
                        {
                            i -= 1;
                            continue 'cycle2;
                        }
                    }
                }
                let mut type_: i32 = 0;
                {
                    let mut j: i32 = 1;
                    while (j < ((size_of::<[*mut i8; 8]>() / size_of::<*mut i8>()) as i32)) {
                        if is(
                            o,
                            c"type".as_ptr().cast_mut(),
                            *(&raw mut stair_types as *mut *mut i8).offset(j as isize),
                        ) {
                            type_ = j;
                        }
                        j += 1;
                    }
                }
                if !is(
                    o,
                    c"type".as_ptr().cast_mut(),
                    *(&raw mut stair_types as *mut *mut i8).offset(type_ as isize),
                ) {
                    setstr(
                        o,
                        c"type".as_ptr().cast_mut(),
                        *(&raw mut stair_types as *mut *mut i8).offset(type_ as isize),
                    );
                }
                if loading {
                    setxy(o, xy(o));
                    setnum(
                        o,
                        c"rotation".as_ptr().cast_mut(),
                        num(o, c"rotation".as_ptr().cast_mut()),
                    );
                    setnum(
                        o,
                        c"width".as_ptr().cast_mut(),
                        number(
                            o,
                            c"width".as_ptr().cast_mut(),
                            (if type_ == 7 { 39 } else { 36 }) as f64,
                        ),
                    );
                    setnum(
                        o,
                        c"tread".as_ptr().cast_mut(),
                        number(
                            o,
                            c"tread".as_ptr().cast_mut(),
                            if type_ < 6 { 10.5f64 } else { 0.0f64 },
                        ),
                    );
                    setnum(
                        o,
                        c"nosing".as_ptr().cast_mut(),
                        number(
                            o,
                            c"nosing".as_ptr().cast_mut(),
                            ((if type_ < 6 { 1 } else { 0 }) as f64),
                        ),
                    );
                    if !is(o, c"turn".as_ptr().cast_mut(), c"left".as_ptr().cast_mut())
                        && !is(o, c"turn".as_ptr().cast_mut(), c"right".as_ptr().cast_mut())
                    {
                        unset(o, c"turn".as_ptr().cast_mut());
                    }
                    if !valid_style(o) {
                        unset(o, c"railStyle".as_ptr().cast_mut());
                    }
                    if !is(
                        o,
                        c"stringers".as_ptr().cast_mut(),
                        c"closed".as_ptr().cast_mut(),
                    ) && !is(
                        o,
                        c"stringers".as_ptr().cast_mut(),
                        c"open".as_ptr().cast_mut(),
                    ) && !is(
                        o,
                        c"stringers".as_ptr().cast_mut(),
                        c"center".as_ptr().cast_mut(),
                    ) {
                        unset(o, c"stringers".as_ptr().cast_mut());
                    }
                    if !is(
                        o,
                        c"treadLock".as_ptr().cast_mut(),
                        c"depth".as_ptr().cast_mut(),
                    ) && !is(
                        o,
                        c"treadLock".as_ptr().cast_mut(),
                        c"count".as_ptr().cast_mut(),
                    ) {
                        unset(o, c"treadLock".as_ptr().cast_mut());
                    }
                    if !get(o, c"displayAbove".as_ptr().cast_mut()).is_null()
                        && (*get(o, c"displayAbove".as_ptr().cast_mut())).kind != J_BOOL
                        && !is(
                            o,
                            c"displayAbove".as_ptr().cast_mut(),
                            c"always".as_ptr().cast_mut(),
                        )
                    {
                        unset(o, c"displayAbove".as_ptr().cast_mut());
                    }
                    let mut opts: [*mut i8; 2] = [
                        c"breakBefore".as_ptr().cast_mut(),
                        c"breakAfter".as_ptr().cast_mut(),
                    ];
                    {
                        let mut j: i32 = 0;
                        while j < 2 {
                            if !is(
                                o,
                                *(&raw mut opts as *mut *mut i8).offset(j as isize),
                                c"outline".as_ptr().cast_mut(),
                            ) && !is(
                                o,
                                *(&raw mut opts as *mut *mut i8).offset(j as isize),
                                c"normal".as_ptr().cast_mut(),
                            ) && !is(
                                o,
                                *(&raw mut opts as *mut *mut i8).offset(j as isize),
                                c"nothing".as_ptr().cast_mut(),
                            ) {
                                unset(o, *(&raw mut opts as *mut *mut i8).offset(j as isize));
                            }
                            j += 1;
                        }
                    }
                    let edges: *mut Json = get(o, c"railEdges".as_ptr().cast_mut());
                    if !edges.is_null() && (*edges).kind != OBJECT {
                        unset(o, c"railEdges".as_ptr().cast_mut());
                    } else {
                        {
                            let mut j: i32 = count(edges) - 1;
                            while j >= 0 {
                                {
                                    let mode: *mut i8 = str(at(edges, j));
                                    if !(strcmp(mode, c"on".as_ptr().cast_mut()) == 0)
                                        && !(strcmp(mode, c"off".as_ptr().cast_mut()) == 0)
                                    {
                                        remove_at(edges, j);
                                    }
                                }
                                j -= 1;
                            }
                        }
                    }
                }
                let minimum: f64 = (if type_ == 3 {
                    5
                } else {
                    (if type_ == 2 && (flag(o, c"splitLanding".as_ptr().cast_mut()) as i32) != 0 {
                        4
                    } else {
                        (if type_ == 1 || type_ == 2 { 3 } else { 1 })
                    })
                }) as f64;
                stair_range(o, c"width".as_ptr().cast_mut(), 12.0f64, 240.0f64, false);
                if type_ < 6 {
                    if num(o, c"tread".as_ptr().cast_mut()) <= 0.0f64 {
                        setnum(o, c"tread".as_ptr().cast_mut(), 10.5f64);
                    }
                    stair_range(o, c"tread".as_ptr().cast_mut(), 4.0f64, 30.0f64, false);
                    stair_range(o, c"nosing".as_ptr().cast_mut(), 0.0f64, 3.0f64, false);
                }
                stair_range(o, c"risers".as_ptr().cast_mut(), minimum, 80.0f64, true);
                stair_range(o, c"rise".as_ptr().cast_mut(), 1.0f64, 600.0f64, false);
                stair_range(
                    o,
                    c"bottom".as_ptr().cast_mut(),
                    -1000000.0f64,
                    1000000.0f64,
                    false,
                );
                stair_range(o, c"split".as_ptr().cast_mut(), 1.0f64, 80.0f64, true);
                stair_range(o, c"gap".as_ptr().cast_mut(), 0.0f64, 120.0f64, false);
                stair_range(
                    o,
                    c"innerRadius".as_ptr().cast_mut(),
                    (if type_ == 4 { 1 } else { 6 }) as f64,
                    600.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"treadAngle".as_ptr().cast_mut(),
                    10.0f64,
                    60.0f64,
                    false,
                );
                stair_range(o, c"length".as_ptr().cast_mut(), 12.0f64, 1200.0f64, false);
                stair_range(
                    o,
                    c"railHeight".as_ptr().cast_mut(),
                    24.0f64,
                    60.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"landingRailHeight".as_ptr().cast_mut(),
                    24.0f64,
                    60.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"treadThickness".as_ptr().cast_mut(),
                    0.5f64,
                    4.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"railOffset".as_ptr().cast_mut(),
                    -6i32 as f64,
                    12.0f64,
                    false,
                );
                stair_range(o, c"newelWidth".as_ptr().cast_mut(), 1.0f64, 12.0f64, false);
                stair_range(
                    o,
                    c"balusterWidth".as_ptr().cast_mut(),
                    0.5f64,
                    6.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"balustersPerTread".as_ptr().cast_mut(),
                    1.0f64,
                    4.0f64,
                    true,
                );
                stair_range(
                    o,
                    c"handrailWidth".as_ptr().cast_mut(),
                    1.0f64,
                    8.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"handrailHeight".as_ptr().cast_mut(),
                    0.75f64,
                    8.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"skirtInset".as_ptr().cast_mut(),
                    -6i32 as f64,
                    num(o, c"width".as_ptr().cast_mut()) * 0.5f64 - 1.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"runnerWidth".as_ptr().cast_mut(),
                    0.0f64,
                    num(o, c"width".as_ptr().cast_mut()),
                    false,
                );
                stair_range(
                    o,
                    c"walkline".as_ptr().cast_mut(),
                    1.0f64,
                    num(o, c"width".as_ptr().cast_mut()),
                    false,
                );
                stair_range(
                    o,
                    c"stringerAbove".as_ptr().cast_mut(),
                    0.0f64,
                    12.0f64,
                    false,
                );
                stair_range(
                    o,
                    c"stringerBelow".as_ptr().cast_mut(),
                    1.0f64,
                    24.0f64,
                    false,
                );
                stair_range(o, c"breakAt".as_ptr().cast_mut(), 0.0f64, 1200.0f64, false);
            }
            i -= 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct WalkTest {
    pub pos: V,
    pub last: f64,
    pub best: f64,
    pub delta: f64,
}
unsafe extern "C" fn inspect_step(ctx: *mut c_void, t: *mut Tread) {
    let test: *mut WalkTest = ctx as *mut WalkTest;
    let q: V = (*test).pos;
    if !inside(q, (*t).points, (*t).count) {
        let mut edge: bool = false;
        {
            let mut i: i32 = 0;
            'cycle1: while i < (*t).count {
                if (dist(
                    q,
                    closest(
                        q,
                        *(*t).points.offset(i as isize),
                        *(*t).points.offset(((i + 1) % (*t).count) as isize),
                    ),
                ) < 1e-05f64)
                {
                    edge = true;
                    break 'cycle1;
                }
                i += 1;
            }
        }
        if !edge {
            return;
        }
    }
    let mut z: f64 = (*t).top;
    if (*t).flight != 0 || ((*t).ramp as i32) != 0 {
        let d: V = sub(
            *(&raw mut (*t).back as *mut V).offset(0isize),
            *(&raw mut (*t).front as *mut V).offset(0isize),
        );
        let f: f64 = clamp(
            dot(sub(q, *(&raw mut (*t).front as *mut V).offset(0isize)), d)
                / fmax(1e-09f64, dot(d, d)),
            0.0f64,
            1.0f64,
        );
        z += (*t).step
            * (f - (if ((*t).ramp as i32) != 0 {
                1.0f64
            } else {
                0.5f64
            }));
    }
    let delta: f64 = (if (fpclassify(2, 1, -1i32, -2i32, 0, (*test).last as f64) <= 0) {
        fabs(z - (*test).last)
    } else {
        (-z)
    });
    if delta < (*test).delta {
        (*test).best = z;
        (*test).delta = delta;
    }
}

#[no_mangle]
pub unsafe extern "C" fn stair_surface(p: *mut Json, o: *mut Json, pos: V, near_z: f64) -> f64 {
    let mut test: WalkTest = WalkTest {
        pos: pos,
        last: near_z,
        best: -(1e+300f64 as f32) as f64,
        delta: f64::INFINITY,
    };
    stair_layout(
        p,
        o,
        inspect_step as *mut c_void,
        &raw mut test as *mut c_void,
    );
    return test.best;
}
