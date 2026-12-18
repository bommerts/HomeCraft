use crate::*;
unsafe fn active_set(p: *mut Json) -> *mut Json {
    return find_id(
        get(p, c"lightSets".as_ptr().cast_mut()),
        text(
            get(settings(p), c"electrical".as_ptr().cast_mut()),
            c"lightSet".as_ptr().cast_mut(),
        ),
    );
}

#[no_mangle]
pub unsafe extern "C" fn has_lights(o: *mut Json) -> bool {
    return count(get(definition(app.lib, o), c"lights".as_ptr().cast_mut())) > 0
        || count(get(
            get(o, c"props".as_ptr().cast_mut()),
            c"lightSources".as_ptr().cast_mut(),
        )) > 0;
}

#[no_mangle]
pub unsafe extern "C" fn light_state(p: *mut Json, o: *mut Json, brightness: *mut f64) -> bool {
    let set: *mut Json = active_set(p);
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    if !brightness.is_null() {
        (*brightness) = clamp(
            if !set.is_null() {
                number(get(set, c"brightness".as_ptr().cast_mut()), id(o), 100.0f64)
            } else {
                number(props, c"brightness".as_ptr().cast_mut(), 100.0f64)
            },
            0.0f64,
            1000.0f64,
        ) * 0.01f64;
    }
    if !set.is_null() {
        return flag(get(set, c"on".as_ptr().cast_mut()), id(o));
    }
    if (is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-wood-stove".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || !strstr(
            text(o, c"catalogId".as_ptr().cast_mut()),
            c"fx-fireplace-".as_ptr().cast_mut(),
        )
        .is_null()
    {
        return (option(props, c"fire".as_ptr().cast_mut(), true) as i32) != 0
            && (option(props, c"on".as_ptr().cast_mut(), true) as i32) != 0;
    }
    return option(props, c"on".as_ptr().cast_mut(), true);
}

#[no_mangle]
pub unsafe extern "C" fn set_light_state(p: *mut Json, o: *mut Json, on: i32, percent: f64) {
    let set: *mut Json = active_set(p);
    let props: *mut Json = if !set.is_null() {
        null_mut::<Json>()
    } else {
        ensure(o, c"props".as_ptr().cast_mut(), OBJECT)
    };
    if on >= 0 {
        setbool(
            if !set.is_null() {
                ensure(set, c"on".as_ptr().cast_mut(), OBJECT)
            } else {
                props
            },
            if !set.is_null() {
                id(o)
            } else {
                c"on".as_ptr().cast_mut()
            },
            on != 0,
        );
    }
    if percent >= 0.0f64 {
        setnum(
            if !set.is_null() {
                ensure(set, c"brightness".as_ptr().cast_mut(), OBJECT)
            } else {
                props
            },
            if !set.is_null() {
                id(o)
            } else {
                c"brightness".as_ptr().cast_mut()
            },
            round(clamp(percent, 0.0f64, 1000.0f64)),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn create_light_set(
    p: *mut Json,
    name: *mut i8,
    from: *mut Json,
    selection: bool,
) -> *mut Json {
    if count(get(p, c"lightSets".as_ptr().cast_mut())) >= 128 {
        return null_mut::<Json>();
    }
    let set: *mut Json = create(p, c"lightSets".as_ptr().cast_mut(), null_mut::<i8>());
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    setstr(
        set,
        c"name".as_ptr().cast_mut(),
        if !name.is_null() && (*name as i32) != 0 {
            name
        } else {
            c"Light Set".as_ptr().cast_mut()
        },
    );
    let on: *mut Json = ensure(set, c"on".as_ptr().cast_mut(), OBJECT);
    let brightness: *mut Json = ensure(set, c"brightness".as_ptr().cast_mut(), OBJECT);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !has_lights(o) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut value: f64 = 1.0f64;
                let mut enabled: bool = (if !from.is_null() {
                    (flag(get(from, c"on".as_ptr().cast_mut()), id(o)) as i32)
                } else {
                    (light_state(p, o, &raw mut value) as i32)
                }) != 0;
                if !from.is_null() {
                    value = number(
                        get(from, c"brightness".as_ptr().cast_mut()),
                        id(o),
                        100.0f64,
                    ) * 0.01f64;
                }
                if selection {
                    enabled = selected(o);
                }
                if enabled {
                    setbool(on, id(o), true);
                }
                if fabs(value - 1.0f64) > 1e-06f64 {
                    setnum(brightness, id(o), round(value * 100.0f64));
                }
            }
            i += 1;
        }
    }
    setstr(
        ensure(settings(p), c"electrical".as_ptr().cast_mut(), OBJECT),
        c"lightSet".as_ptr().cast_mut(),
        id(set),
    );
    return set;
}

unsafe fn source_total(list: *mut Json) -> f64 {
    let mut sum: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count(list) {
            sum += clamp(
                number(at(list, i), c"lumens".as_ptr().cast_mut(), 800.0f64),
                0.0f64,
                100000.0f64,
            );
            i += 1;
        }
    }
    return sum;
}

unsafe fn scaled(value: f64, now: f64, before: f64) -> f64 {
    return if before > 1e-06f64 {
        ((value * now) / before)
    } else {
        value
    };
}

// Allocate the rounded fixture total once. Cap outliers first, then carry
// the rounding remainder forward so three 500 lm lamps can total 1000 lm.

unsafe fn distribute_power(list: *mut Json, desired: f64) {
    let mut weights: [f64; 64] = [0.0; 64];
    let mut total: f64 = 0.0f64;
    let mut n: i32 = 0;
    let mut lights: [*mut Json; 64] = [null_mut::<Json>(); 64];
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let s: *mut Json = at(list, i);
                if (*s).kind == OBJECT {
                    (*(&raw mut lights as *mut *mut Json).offset(n as isize)) = s;
                    (*(&raw mut weights as *mut f64).offset(n as isize)) = clamp(
                        number(s, c"lumens".as_ptr().cast_mut(), 800.0f64),
                        0.0f64,
                        100000.0f64,
                    );
                    total += *(&raw mut weights as *mut f64).offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize);
                    if (n == ((size_of::<[*mut Json; 64]>() / size_of::<*mut Json>()) as i32)) {
                        break 'cycle1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut remaining: f64 = round(clamp(desired, 0.0f64, (n as f64) * 100000.0f64));
    let mut open: i32 = n;
    'cycle2: loop {
        let before: i32 = open;
        {
            let mut i: i32 = 0;
            while i < n && total > 1e-08f64 {
                if (*(&raw mut weights as *mut f64).offset(i as isize)) >= 0.0f64
                    && remaining * (*(&raw mut weights as *mut f64).offset(i as isize))
                        >= 100000.0f64 * total
                {
                    setnum(
                        *(&raw mut lights as *mut *mut Json).offset(i as isize),
                        c"lumens".as_ptr().cast_mut(),
                        100000.0f64,
                    );
                    remaining -= 100000.0f64;
                    total -= *(&raw mut weights as *mut f64).offset(i as isize);
                    (*(&raw mut weights as *mut f64).offset(i as isize)) = -1i32 as f64;
                    open -= 1;
                }
                i += 1;
            }
        }
        if open == before {
            break 'cycle2;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < n {
            {
                if ((*(&raw mut weights as *mut f64).offset(i as isize)) < 0.0f64) {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let part: f64 = if total > 1e-08f64 {
                    ((remaining * (*(&raw mut weights as *mut f64).offset(i as isize))) / total)
                } else {
                    (remaining / (open as f64))
                };
                let value: f64 = clamp(
                    round(part),
                    fmax(0.0f64, remaining - ((open - 1) as f64) * 100000.0f64),
                    fmin(100000.0f64, remaining),
                );
                setnum(
                    *(&raw mut lights as *mut *mut Json).offset(i as isize),
                    c"lumens".as_ptr().cast_mut(),
                    value,
                );
                remaining -= value;
                total -= *(&raw mut weights as *mut f64).offset(i as isize);
                open -= 1;
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn light_sources(o: *mut Json) -> *mut Json {
    let it: *mut Json = definition(app.lib, o);
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let own: *mut Json = get(props, c"lightSources".as_ptr().cast_mut());
    let custom: bool = !own.is_null() && (*own).kind == ARRAY && count(own) > 0;
    let src: *mut Json = if (custom as i32) != 0 {
        own
    } else {
        get(it, c"lights".as_ptr().cast_mut())
    };
    let result: *mut Json = node(ARRAY);
    let desired: f64 = number(props, c"lumens".as_ptr().cast_mut(), -1i32 as f64);
    let kelvin: f64 = num(props, c"kelvin".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(src) {
            {
                let source: *mut Json = at(src, i);
                if (*source).kind != OBJECT {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if count(result) >= 64 {
                    break 'cycle1;
                }
                let q: *mut Json = push(result, copy(source));
                let amount: f64 = number(q, c"lumens".as_ptr().cast_mut(), 800.0f64);
                if !custom {
                    if kelvin >= 1000.0f64 {
                        setnum(q, c"kelvin".as_ptr().cast_mut(), kelvin);
                        unset(q, c"color".as_ptr().cast_mut());
                    }
                    let wall: bool = is(
                        it,
                        c"mount".as_ptr().cast_mut(),
                        c"wall".as_ptr().cast_mut(),
                    );
                    setnum(
                        q,
                        c"x".as_ptr().cast_mut(),
                        scaled(
                            num(q, c"x".as_ptr().cast_mut()),
                            num(o, c"width".as_ptr().cast_mut()),
                            num(it, c"width".as_ptr().cast_mut()),
                        ),
                    );
                    let x: *mut i8 = if (wall as i32) != 0 {
                        c"height".as_ptr().cast_mut()
                    } else {
                        c"depth".as_ptr().cast_mut()
                    };
                    let y: *mut i8 = if (wall as i32) != 0 {
                        c"depth".as_ptr().cast_mut()
                    } else {
                        c"height".as_ptr().cast_mut()
                    };
                    setnum(
                        q,
                        c"y".as_ptr().cast_mut(),
                        scaled(num(q, c"y".as_ptr().cast_mut()), num(o, x), num(it, x)),
                    );
                    setnum(
                        q,
                        c"fromBase".as_ptr().cast_mut(),
                        scaled(
                            num(q, c"fromBase".as_ptr().cast_mut()),
                            num(o, y),
                            num(it, y),
                        ),
                    );
                    let mut angle: f64 = (num(q, c"direction".as_ptr().cast_mut())
                        * 3.141592653589793f64)
                        / 180.0f64;
                    if flag(o, c"mirrored".as_ptr().cast_mut()) {
                        angle = 3.141592653589793f64 - angle;
                    }
                    setnum(
                        q,
                        c"direction".as_ptr().cast_mut(),
                        fmod(
                            ((angle - num(o, c"rotation".as_ptr().cast_mut())) * 180.0f64)
                                / 3.141592653589793f64
                                + 720.0f64,
                            360.0f64,
                        ),
                    );
                }
                if (*text(q, c"name".as_ptr().cast_mut())) == 0 {
                    let mut label: [i8; 64] = [0; 64];
                    snprintf(
                        &raw mut label as *mut i8,
                        size_of::<[i8; 64]>(),
                        c"Light %d".as_ptr().cast_mut(),
                        i + 1,
                    );
                    setstr(q, c"name".as_ptr().cast_mut(), &raw mut label as *mut i8);
                }
                if !is(q, c"type".as_ptr().cast_mut(), c"spot".as_ptr().cast_mut()) {
                    setstr(q, c"type".as_ptr().cast_mut(), c"point".as_ptr().cast_mut());
                }
                setnum(
                    q,
                    c"lumens".as_ptr().cast_mut(),
                    clamp(amount, 0.0f64, 100000.0f64),
                );
                let k: *mut Json = get(q, c"kelvin".as_ptr().cast_mut());
                let hex: *mut i8 = text(q, c"color".as_ptr().cast_mut());
                if k.is_null() || (*k).kind != NIL || !valid_color(hex) {
                    setnum(
                        q,
                        c"kelvin".as_ptr().cast_mut(),
                        clamp(
                            number(q, c"kelvin".as_ptr().cast_mut(), 2700.0f64),
                            1000.0f64,
                            12000.0f64,
                        ),
                    );
                }
                setnum(
                    q,
                    c"cutoff".as_ptr().cast_mut(),
                    clamp(
                        number(q, c"cutoff".as_ptr().cast_mut(), 90.0f64),
                        1.0f64,
                        180.0f64,
                    ),
                );
                setnum(
                    q,
                    c"tilt".as_ptr().cast_mut(),
                    clamp(
                        number(q, c"tilt".as_ptr().cast_mut(), -90i32 as f64),
                        -90i32 as f64,
                        90.0f64,
                    ),
                );
                setnum(
                    q,
                    c"direction".as_ptr().cast_mut(),
                    fmod(
                        fmod(num(q, c"direction".as_ptr().cast_mut()), 360.0f64) + 360.0f64,
                        360.0f64,
                    ),
                );
                setnum(
                    q,
                    c"dropoff".as_ptr().cast_mut(),
                    clamp(
                        number(q, c"dropoff".as_ptr().cast_mut(), 0.65f64),
                        0.0f64,
                        1.0f64,
                    ),
                );
                let mut keys: [*mut i8; 3] = [
                    c"x".as_ptr().cast_mut(),
                    c"y".as_ptr().cast_mut(),
                    c"fromBase".as_ptr().cast_mut(),
                ];
                {
                    let mut j: i32 = 0;
                    while j < 3 {
                        setnum(
                            q,
                            *(&raw mut keys as *mut *mut i8).offset(j as isize),
                            clamp(
                                num(q, *(&raw mut keys as *mut *mut i8).offset(j as isize)),
                                -240i32 as f64,
                                240.0f64,
                            ),
                        );
                        j += 1;
                    }
                }
                setbool(
                    q,
                    c"on".as_ptr().cast_mut(),
                    option(q, c"on".as_ptr().cast_mut(), true),
                );
            }
            i += 1;
        }
    }
    if !custom && desired >= 0.0f64 {
        distribute_power(result, desired);
    }
    return result;
}

#[no_mangle]
pub unsafe extern "C" fn fixture_lumens(o: *mut Json) -> f64 {
    if !has_lights(o) {
        return 0.0f64;
    }
    let list: *mut Json = light_sources(o);
    let amount: f64 = source_total(list);
    drop(list);
    return amount;
}

#[no_mangle]
pub unsafe extern "C" fn set_light_power(o: *mut Json, lumens: f64, kelvin: f64) {
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    let own: *mut Json = get(props, c"lightSources".as_ptr().cast_mut());
    if count(own) != 0 {
        if lumens >= 0.0f64 {
            distribute_power(own, lumens);
        }
        {
            let mut i: i32 = 0;
            while i < count(own) {
                {
                    let src: *mut Json = at(own, i);
                    if kelvin >= 1000.0f64 {
                        setnum(
                            src,
                            c"kelvin".as_ptr().cast_mut(),
                            clamp(kelvin, 1000.0f64, 12000.0f64),
                        );
                        unset(src, c"color".as_ptr().cast_mut());
                    }
                }
                i += 1;
            }
        }
        unset(props, c"lumens".as_ptr().cast_mut());
        unset(props, c"kelvin".as_ptr().cast_mut());
    } else {
        if lumens >= 0.0f64 {
            setnum(
                props,
                c"lumens".as_ptr().cast_mut(),
                round(clamp(lumens, 0.0f64, 6400000.0f64)),
            );
        }
        if kelvin >= 1000.0f64 {
            setnum(
                props,
                c"kelvin".as_ptr().cast_mut(),
                clamp(kelvin, 1000.0f64, 12000.0f64),
            );
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn kelvin_rgb(kelvin: f64) -> u32 {
    let t: f64 = clamp(kelvin, 1000.0f64, 40000.0f64) / 100.0f64;
    let r: f64 = if t <= 66.0f64 {
        255.0f64
    } else {
        (329.698727446f64 * pow(t - 60.0f64, -0.1332047592f64))
    };
    let g: f64 = if t <= 66.0f64 {
        (99.4708025861f64 * log(t) - 161.1195681661f64)
    } else {
        (288.1221695283f64 * pow(t - 60.0f64, -0.0755148492f64))
    };
    let b: f64 = if t > 66.0f64 {
        255.0f64
    } else {
        (if t <= 19.0f64 {
            0.0f64
        } else {
            (138.5177312231f64 * log(t - 10.0f64) - 305.0447927307f64)
        })
    };
    return ((((round(clamp(r, 0.0f64, 255.0f64)) as u32) << 16)
        | ((round(clamp(g, 0.0f64, 255.0f64)) as u32) << 8))
        | (round(clamp(b, 0.0f64, 255.0f64)) as u32));
}

unsafe fn linear_channel(code: u32, adapt: bool) -> f64 {
    let mut c: f64 = ((code & 255u32) as f64) / 255.0f64;
    if adapt {
        c += 0.45f64 * (1.0f64 - c);
    }
    return if c <= 0.04045f64 {
        (c / 12.92f64)
    } else {
        pow((c + 0.055f64) / 1.055f64, 2.4f64)
    };
}

unsafe fn light_tint(src: *mut Json) -> V3 {
    let k: bool = num(src, c"kelvin".as_ptr().cast_mut()) >= 1000.0f64;
    let rgb: u32 = if (k as i32) != 0 {
        kelvin_rgb(num(src, c"kelvin".as_ptr().cast_mut()))
    } else {
        color(text(src, c"color".as_ptr().cast_mut()), 16768964u32)
    };
    let c: V3 = V3 {
        x: linear_channel(rgb >> 16, k),
        y: linear_channel(rgb >> 8, k),
        z: linear_channel(rgb, k),
    };
    return if (k as i32) != 0 {
        times(
            c,
            1.0f64
                / fmax(
                    1e-06f64,
                    0.2126f64 * c.x + 0.7152f64 * c.y + 0.0722f64 * c.z,
                ),
        )
    } else {
        c
    };
}

#[no_mangle]
pub unsafe extern "C" fn light_gain(lumens: f64, spot: bool, half_angle: f64) -> f64 {
    let cd: f64 = fmax(0.0f64, lumens)
        / (if (spot as i32) != 0 {
            (2.0f64
                * 3.141592653589793f64
                * (1.0f64
                    - cos((clamp(half_angle, 5.0f64, 89.0f64) * 3.141592653589793f64) / 180.0f64)))
        } else {
            (4.0f64 * 3.141592653589793f64)
        });
    return cd * 39.37f64 * 39.37f64 * 0.035f64;
}

unsafe fn lamp_of(
    o: *mut Json,
    it: *mut Json,
    src: *mut Json,
    z: f64,
    power: f64,
    range: f64,
) -> Lamp {
    let x: f64 = num(src, c"x".as_ptr().cast_mut());
    let y: f64 = num(src, c"y".as_ptr().cast_mut());
    let depth: f64 = num(src, c"fromBase".as_ptr().cast_mut());
    let h: f64 = num(o, c"height".as_ptr().cast_mut());
    let wall: bool = is(
        it,
        c"mount".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    );
    let q: V = add(
        xy(o),
        rotate(
            v(
                if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                    (-x)
                } else {
                    x
                },
                if (wall as i32) != 0 {
                    (depth - num(o, c"depth".as_ptr().cast_mut()) * 0.5f64)
                } else {
                    y
                },
            ),
            num(o, c"rotation".as_ptr().cast_mut()),
        ),
    );
    let up: f64 = if (wall as i32) != 0 {
        (h * 0.5f64 + y)
    } else {
        (if (is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"ceiling".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            (h - depth)
        } else {
            depth
        })
    };
    let tilt: f64 = (num(src, c"tilt".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64;
    let dir: f64 = (num(src, c"direction".as_ptr().cast_mut()) * 3.141592653589793f64) / 180.0f64;
    let half: f64 = clamp(
        num(src, c"cutoff".as_ptr().cast_mut()) * 0.5f64,
        1.0f64,
        89.0f64,
    );
    let spot: bool = is(
        src,
        c"type".as_ptr().cast_mut(),
        c"spot".as_ptr().cast_mut(),
    );
    let l: Lamp = Lamp {
        point: V3 {
            x: q.x,
            y: z + up,
            z: q.y,
        },
        dir: V3 {
            x: cos(tilt) * cos(dir),
            y: sin(tilt),
            z: (-cos(tilt)) * sin(dir),
        },
        rgb: light_tint(src),
        gain: light_gain(num(src, c"lumens".as_ptr().cast_mut()) * power, spot, half),
        range: range,
        cosine: cos((half * 3.141592653589793f64) / 180.0f64),
        dropoff: num(src, c"dropoff".as_ptr().cast_mut()),
        spot: spot,
        shadows: flag(src, c"shadows".as_ptr().cast_mut()),
    };
    return l;
}

unsafe fn rank_lamp(l: Lamp, eye: V3) -> f64 {
    let v0: V3 = plus(l.point, times(eye, -1i32 as f64));
    return l.gain / (dot3(v0, v0) + 144.0f64);
}

unsafe fn insert_lamp(out: *mut Lamps, lamp: Lamp, eye: V3, cap: i32) {
    if cap <= 0 || lamp.gain <= 0.0f64 {
        return;
    }
    let score: f64 = rank_lamp(lamp, eye);
    let mut j: i32 = (*out).count;
    while j > 0
        && score
            > rank_lamp(
                *(&raw mut (*out).lamps as *mut Lamp).offset((j - 1) as isize),
                eye,
            )
    {
        if j < cap {
            (*(&raw mut (*out).lamps as *mut Lamp).offset(j as isize)) =
                *(&raw mut (*out).lamps as *mut Lamp).offset((j - 1) as isize);
        }
        j -= 1;
    }
    if j < cap {
        (*(&raw mut (*out).lamps as *mut Lamp).offset(j as isize)) = lamp;
        if (*out).count < cap {
            (*out).count += 1;
        }
    }
}

unsafe fn choose_lamps(out: *mut Lamps, point: *mut Lamps, spot: *mut Lamps, cap: i32) {
    let p: i32 = (*point).count;
    let s: i32 = (*spot).count;
    let n: i32 = cap / 4;
    let mut a: i32 = if p < n { p } else { n };
    let mut b: i32 = if s < n { s } else { n };
    if p + s <= cap {
        a = p;
        b = s;
    } else {
        let mut left: i32 = cap - a - b;
        let mut extra: i32 =
            round(((left as f64) * ((p - a) as f64)) / fmax(1.0f64, (((p - a) + s) - b) as f64))
                as i32;
        if extra > p - a {
            extra = p - a;
        }
        a += extra;
        left -= extra;
        b += if s - b < left { (s - b) } else { left };
        a += fmin((p - a) as f64, (cap - a - b) as f64) as i32;
    }
    (*out).count = 0;
    {
        let mut i: i32 = 0;
        while i < a {
            (*(&raw mut (*out).lamps as *mut Lamp).offset({
                let place = &raw mut (*out).count;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *(&raw mut (*point).lamps as *mut Lamp).offset(i as isize);
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < b {
            (*(&raw mut (*out).lamps as *mut Lamp).offset({
                let place = &raw mut (*out).count;
                let old = *place;
                *place += 1;
                old
            } as isize)) = *(&raw mut (*spot).lamps as *mut Lamp).offset(i as isize);
            i += 1;
        }
    }
}

unsafe fn light_prefs() -> *mut Json {
    return get(app.prefs, c"lighting".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn interior_lights(p: *mut Json, view: i32) -> bool {
    if app.lights_mode != 0 {
        return app.lights_mode > 0;
    }
    if !option(light_prefs(), c"autoOn".as_ptr().cast_mut(), true) {
        return false;
    }
    if view == WALK_VIEW {
        return true;
    }
    if !option(
        get(p, c"rendering".as_ptr().cast_mut()),
        c"nightLights".as_ptr().cast_mut(),
        option(
            get(settings(p), c"sun".as_ptr().cast_mut()),
            c"nightLights".as_ptr().cast_mut(),
            true,
        ),
    ) {
        return false;
    }
    if p != plan() {
        return solar_angles(settings(p)).y <= 0.0f64;
    }
    let options: *mut Json = render_options(p, app.lens);
    let mut dir: V3 = zeroed::<V3>();
    let mut tint: V3 = zeroed::<V3>();
    let night: bool = render_sun(
        options,
        p,
        V3 {
            x: -sin(app.yaw),
            y: 0.0f64,
            z: -cos(app.yaw),
        },
        &raw mut dir,
        &raw mut tint,
    ) <= 0;
    drop(options);
    return night;
}

#[no_mangle]
pub unsafe extern "C" fn light_limit(p: *mut Json) -> i32 {
    let max0: i32 = clamp(
        number(light_prefs(), c"maxLights".as_ptr().cast_mut(), 12.0f64),
        0.0f64,
        64.0f64,
    ) as i32;
    return if !active_set(p).is_null() && max0 < 32 {
        32
    } else {
        max0
    };
}

unsafe fn collect_emission(
    p: *mut Json,
    eye: V3,
    out: *mut Lamps,
    mut cap: i32,
    marks: *mut V3,
    max_marks: i32,
) -> i32 {
    let mut n: i32 = 0;
    let mut point: Lamps = zeroed::<Lamps>();
    let mut spot: Lamps = zeroed::<Lamps>();
    cap = clamp(cap as f64, 0.0f64, 64.0f64) as i32;
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let brightness: f64 = clamp(
        number(light_prefs(), c"brightness".as_ptr().cast_mut(), 1.0f64),
        0.0f64,
        10.0f64,
    );
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let level: *mut Json = at(levels, i);
                let mut f: Faces = zeroed::<Faces>();
                let mut ready: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(items) {
                        {
                            let o: *mut Json = at(items, j);
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(level)) || !has_lights(o) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if out.is_null()
                                && get(
                                    get(o, c"props".as_ptr().cast_mut()),
                                    c"lightSources".as_ptr().cast_mut(),
                                )
                                .is_null()
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let it: *mut Json = definition(app.lib, o);
                            let mut power: f64 = 0.0f64;
                            if !light_state(p, o, &raw mut power)
                                || power <= 0.0f64
                                || !object_visible(
                                    p,
                                    o,
                                    text(it, c"layer".as_ptr().cast_mut()),
                                    true,
                                )
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !ready {
                                f = detect(p, id(level));
                                ready = true;
                            }
                            let q: V = xy(o);
                            let index: i32 = room_at(&raw mut f, q);
                            let range: f64 = (if index < 0 {
                                360.0f64
                            } else {
                                clamp(
                                    length(room_dimensions(f.room.offset(index as isize))) * 1.3f64,
                                    120.0f64,
                                    480.0f64,
                                )
                            });
                            let base: f64 = num(level, c"elevation".as_ptr().cast_mut())
                                + room_offset(p, level, &raw mut f, q)
                                + num(o, c"elevation".as_ptr().cast_mut());
                            let sources: *mut Json = light_sources(o);
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count(sources) {
                                    {
                                        let src: *mut Json = at(sources, k);
                                        if !flag(src, c"on".as_ptr().cast_mut())
                                            || num(src, c"lumens".as_ptr().cast_mut()) <= 0.0f64
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let lamp: Lamp =
                                            lamp_of(o, it, src, base, power * brightness, range);
                                        if (!marks.is_null()
                                            && n < max_marks
                                            && (flag(src, c"showPosition".as_ptr().cast_mut())
                                                as i32)
                                                != 0)
                                        {
                                            (*marks.offset({
                                                let place = &raw mut n;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = lamp.point;
                                        }
                                        if !out.is_null() {
                                            insert_lamp(
                                                if (lamp.spot as i32) != 0 {
                                                    (&raw mut spot)
                                                } else {
                                                    (&raw mut point)
                                                },
                                                lamp,
                                                eye,
                                                cap,
                                            );
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            drop(sources);
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
    if !out.is_null() {
        choose_lamps(out, &raw mut point, &raw mut spot, cap);
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn collect_lamps(p: *mut Json, eye: V3, out: *mut Lamps, cap: i32) {
    collect_emission(p, eye, out, cap, null_mut::<V3>(), 0);
}

#[no_mangle]
pub unsafe extern "C" fn light_positions(p: *mut Json, out: *mut V3, size: i32) -> i32 {
    if out.is_null() || size <= 0 || !visible(p, c"electrical".as_ptr().cast_mut(), true) {
        return 0;
    }
    return collect_emission(p, zeroed::<V3>(), null_mut::<Lamps>(), 0, out, size);
}

static mut position_marks: [V3; 4096] = unsafe { [zeroed::<V3>(); 4096] };
static mut marks_count: i32 = unsafe { 0 };
#[no_mangle]
pub unsafe extern "C" fn draw_light_positions() {
    if marks_count == 0 {
        return;
    }
    glPushAttrib(((8192 | 1) | 4) as u32);
    glDisable(2896u32);
    glDisable(2929u32);
    glDisable(3553u32);
    glColor3ub(255u8, 140u8, 0u8);
    glLineWidth(1.5f32);
    glBegin(1u32);
    {
        let mut i: i32 = 0;
        while i < marks_count {
            {
                let q: V3 = *(&raw mut position_marks as *mut V3).offset(i as isize);
                glVertex3d(q.x - 3.0f64, q.y, q.z);
                glVertex3d(q.x + 3.0f64, q.y, q.z);
                glVertex3d(q.x, q.y - 3.0f64, q.z);
                glVertex3d(q.x, q.y + 3.0f64, q.z);
                glVertex3d(q.x, q.y, q.z - 3.0f64);
                glVertex3d(q.x, q.y, q.z + 3.0f64);
            }
            i += 1;
        }
    }
    glEnd();
    glPopAttrib();
}

#[no_mangle]
pub unsafe extern "C" fn light_gl(eye: V3) {
    static mut pool: Lamps = unsafe { zeroed::<Lamps>() };
    static mut last: bool = unsafe { false };
    let enabled: bool = (interior_lights(plan(), app.view) as i32) != 0 && app.view != FRAME_VIEW;
    static mut last_eye: V3 = unsafe { zeroed::<V3>() };
    let delta: V3 = plus(last_eye, times(eye, -1i32 as f64));
    if (enabled as i32) != 0
        && ((app.rebuild as i32) != 0
            || !last
            || (pool.count == 64 && dot3(delta, delta) > ((24 * 24) as f64)))
    {
        marks_count = collect_emission(
            plan(),
            eye,
            &raw mut pool,
            64,
            &raw mut position_marks as *mut V3,
            ((size_of::<[V3; 4096]>() / size_of::<V3>()) as i32),
        );
        if !visible(plan(), c"electrical".as_ptr().cast_mut(), true) {
            marks_count = 0;
        }
        last_eye = eye;
    } else if !enabled && (app.rebuild as i32) != 0 {
        marks_count = light_positions(
            plan(),
            &raw mut position_marks as *mut V3,
            ((size_of::<[V3; 4096]>() / size_of::<V3>()) as i32),
        );
    }
    last = enabled;
    let mut point: Lamps = zeroed::<Lamps>();
    let mut spot: Lamps = zeroed::<Lamps>();
    let mut out: Lamps = zeroed::<Lamps>();
    let cap: i32 = clamp(light_limit(plan()) as f64, 0.0f64, 7.0f64) as i32;
    if enabled {
        {
            let mut i: i32 = 0;
            while i < pool.count {
                insert_lamp(
                    if ((*(&raw mut pool.lamps as *mut Lamp).offset(i as isize)).spot as i32) != 0 {
                        (&raw mut spot)
                    } else {
                        (&raw mut point)
                    },
                    *(&raw mut pool.lamps as *mut Lamp).offset(i as isize),
                    eye,
                    cap,
                );
                i += 1;
            }
        }
    }
    choose_lamps(&raw mut out, &raw mut point, &raw mut spot, cap);
    {
        let mut k: i32 = 0;
        'cycle2: while k < 7 {
            {
                let id0: u32 = (16385 + k) as u32;
                if k >= out.count {
                    glDisable(id0);
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let l: Lamp = *(&raw mut out.lamps as *mut Lamp).offset(k as isize);
                let mut pos: [f32; 4] =
                    [l.point.x as f32, l.point.y as f32, l.point.z as f32, 1.0f32];
                let mut dir: [f32; 3] = [l.dir.x as f32, l.dir.y as f32, l.dir.z as f32];
                let mut rgb: [f32; 4] = [l.rgb.x as f32, l.rgb.y as f32, l.rgb.z as f32, 1.0f32];
                glEnable(id0);
                glLightfv(id0, 4611u32, &raw mut pos as *mut f32);
                glLightfv(id0, 4612u32, &raw mut dir as *mut f32);
                glLightf(
                    id0,
                    4614u32,
                    if (l.spot as i32) != 0 {
                        (((acos(l.cosine) * 180.0f64) / 3.141592653589793f64) as f32)
                    } else {
                        180.0f32
                    },
                );
                glLightf(id0, 4613u32, (l.dropoff * 6.0f64) as f32);
                glLightfv(id0, 4609u32, &raw mut rgb as *mut f32);
                glLightfv(id0, 4610u32, &raw mut rgb as *mut f32);
                glLightf(id0, 4615u32, 1.0f32);
                glLightf(id0, 4617u32, (1.0f64 / fmax(l.gain, 0.01f64)) as f32);
            }
            k += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SourceEdit {
    pub item: *mut Json,
    pub lumens: f64,
    pub temp: f64,
    pub custom: bool,
}
static mut bulb_options: [i8; 224] = unsafe {
    [
        111i8, 116, 104, 101, 114, 61, 79, 116, 104, 101, 114, 124, 49, 48, 48, 61, 49, 48, 48, 32,
        108, 109, 32, 40, 97, 99, 99, 101, 110, 116, 41, 124, 51, 48, 48, 61, 51, 48, 48, 32, 108,
        109, 32, 40, 50, 53, 32, 87, 32, 101, 113, 46, 41, 124, 52, 53, 48, 61, 52, 53, 48, 32,
        108, 109, 32, 40, 52, 48, 32, 87, 32, 101, 113, 46, 41, 124, 54, 53, 48, 61, 54, 53, 48,
        32, 108, 109, 32, 40, 76, 69, 68, 32, 100, 111, 119, 110, 108, 105, 103, 104, 116, 41, 124,
        56, 48, 48, 61, 56, 48, 48, 32, 108, 109, 32, 40, 54, 48, 32, 87, 32, 101, 113, 46, 41,
        124, 49, 49, 48, 48, 61, 49, 49, 48, 48, 32, 108, 109, 32, 40, 55, 53, 32, 87, 32, 101,
        113, 46, 41, 124, 49, 54, 48, 48, 61, 49, 54, 48, 48, 32, 108, 109, 32, 40, 49, 48, 48, 32,
        87, 32, 101, 113, 46, 41, 124, 50, 54, 48, 48, 61, 50, 54, 48, 48, 32, 108, 109, 32, 40,
        49, 53, 48, 32, 87, 32, 101, 113, 46, 41, 124, 51, 53, 48, 48, 61, 51, 53, 48, 48, 32, 108,
        109, 32, 40, 76, 69, 68, 32, 112, 97, 110, 101, 108, 41, 0,
    ]
};
static mut temperature_options: [i8; 207] = unsafe {
    [
        111i8, 116, 104, 101, 114, 61, 79, 116, 104, 101, 114, 124, 50, 50, 48, 48, 61, 50, 50, 48,
        48, 32, 75, 32, 40, 99, 97, 110, 100, 108, 101, 41, 124, 50, 55, 48, 48, 61, 50, 55, 48,
        48, 32, 75, 32, 40, 119, 97, 114, 109, 32, 119, 104, 105, 116, 101, 41, 124, 51, 48, 48,
        48, 61, 51, 48, 48, 48, 32, 75, 32, 40, 115, 111, 102, 116, 32, 119, 104, 105, 116, 101,
        41, 124, 51, 53, 48, 48, 61, 51, 53, 48, 48, 32, 75, 32, 40, 110, 101, 117, 116, 114, 97,
        108, 32, 119, 104, 105, 116, 101, 41, 124, 52, 48, 48, 48, 61, 52, 48, 48, 48, 32, 75, 32,
        40, 99, 111, 111, 108, 32, 119, 104, 105, 116, 101, 41, 124, 53, 48, 48, 48, 61, 53, 48,
        48, 48, 32, 75, 32, 40, 100, 97, 121, 108, 105, 103, 104, 116, 41, 124, 54, 53, 48, 48, 61,
        54, 53, 48, 48, 32, 75, 32, 40, 99, 111, 111, 108, 32, 100, 97, 121, 108, 105, 103, 104,
        116, 41, 124, 99, 117, 115, 116, 111, 109, 61, 67, 117, 115, 116, 111, 109, 32, 67, 111,
        108, 111, 114, 0,
    ]
};
unsafe fn select_preset(values: *mut Json, path: *mut i8, choices: *mut i8, value: f64) {
    let mut key: [i8; 32] = [0; 32];
    let mut search: [i8; 36] = [0; 36];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 32]>(),
        c"%.10g".as_ptr().cast_mut(),
        value,
    );
    snprintf(
        &raw mut search as *mut i8,
        size_of::<[i8; 36]>(),
        c"|%s=".as_ptr().cast_mut(),
        &raw mut key as *mut i8,
    );
    setstr(
        values,
        path,
        if !strstr(choices, &raw mut search as *mut i8).is_null() {
            (&raw mut key as *mut i8)
        } else {
            c"other".as_ptr().cast_mut()
        },
    );
}

unsafe fn adjust_preset(
    h: *mut c_void,
    edits: *mut Json,
    preset: *mut i8,
    field0: *mut i8,
    choices: *mut i8,
    previous: *mut f64,
    custom: bool,
) {
    let mut value: f64 = number(edits, field0, *previous);
    if value != (*previous) && !custom {
        select_preset(edits, preset, choices, value);
        refresh_inspector_field(h, preset);
    } else {
        let selected_value: f64 = atof(text(edits, preset));
        if selected_value > 0.0f64 && value != selected_value {
            value = selected_value;
            setnum(edits, field0, value);
            refresh_inspector_field(h, field0);
        }
    }
    (*previous) = value;
}

unsafe extern "C" fn source_changed(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let e: *mut SourceEdit = context as *mut SourceEdit;
    let custom: bool = (if !get(edits, c"_temperature".as_ptr().cast_mut()).is_null() {
        (is(
            edits,
            c"_temperature".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        ) as i32)
    } else {
        ((*e).custom as i32)
    }) != 0;
    let spot: bool = is(
        if !get(edits, c"type".as_ptr().cast_mut()).is_null() {
            edits
        } else {
            (*e).item
        },
        c"type".as_ptr().cast_mut(),
        c"spot".as_ptr().cast_mut(),
    );
    adjust_preset(
        h,
        edits,
        c"_bulb".as_ptr().cast_mut(),
        c"lumens".as_ptr().cast_mut(),
        &raw mut bulb_options as *mut i8,
        &raw mut (*e).lumens,
        false,
    );
    adjust_preset(
        h,
        edits,
        c"_temperature".as_ptr().cast_mut(),
        c"kelvin".as_ptr().cast_mut(),
        &raw mut temperature_options as *mut i8,
        &raw mut (*e).temp,
        custom,
    );
    if (custom as i32) != 0
        && !(*e).custom
        && get(edits, c"color".as_ptr().cast_mut()).is_null()
        && get((*e).item, c"color".as_ptr().cast_mut()).is_null()
    {
        let mut hex: [i8; 16] = [0; 16];
        snprintf(
            &raw mut hex as *mut i8,
            size_of::<[i8; 16]>(),
            c"#%06X".as_ptr().cast_mut(),
            kelvin_rgb((*e).temp),
        );
        setstr(edits, c"color".as_ptr().cast_mut(), &raw mut hex as *mut i8);
        refresh_inspector_field(h, c"color".as_ptr().cast_mut());
    }
    (*e).custom = custom;
    enable_inspector_field(h, c"color".as_ptr().cast_mut(), custom);
    enable_inspector_field(h, c"kelvin".as_ptr().cast_mut(), !custom);
    let mut angles: [*mut i8; 4] = [
        c"tilt".as_ptr().cast_mut(),
        c"direction".as_ptr().cast_mut(),
        c"cutoff".as_ptr().cast_mut(),
        c"_drop".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            enable_inspector_field(
                h,
                *(&raw mut angles as *mut *mut i8).offset(i as isize),
                spot,
            );
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn light_device_defaults(owner: *mut c_void, device: *mut Json) -> bool {
    let it: *mut Json = definition(app.lib, device);
    let list: *mut Json = light_sources(device);
    let output: f64 = source_total(list);
    let temp: f64 = number(at(list, 0), c"kelvin".as_ptr().cast_mut(), 2700.0f64);
    let mut edit: SourceEdit = SourceEdit {
        item: device,
        lumens: output,
        temp: temp,
        custom: false,
    };
    let values: *mut Json = node(OBJECT);
    select_preset(
        values,
        c"_bulb".as_ptr().cast_mut(),
        &raw mut bulb_options as *mut i8,
        output,
    );
    select_preset(
        values,
        c"_temperature".as_ptr().cast_mut(),
        &raw mut temperature_options as *mut i8,
        temp,
    );
    let props: *mut Json = ensure(device, c"props".as_ptr().cast_mut(), OBJECT);
    let mut f: [Setting; 6] = [Setting { page: wide_ptr!("Default device"), path: c"_item".as_ptr().cast_mut(), label: wide_ptr!("Library object"), type_: READ_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: text(it, c"name".as_ptr().cast_mut()), ..zeroed() }, Setting { page: wide_ptr!("Default device"), path: c"_bulb".as_ptr().cast_mut(), label: wide_ptr!("Max intensity"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options:   &raw mut bulb_options  as *mut i8 , ..zeroed() }, Setting { page: wide_ptr!("Default device"), path: c"lumens".as_ptr().cast_mut(), label: wide_ptr!("Intensity (lm)"), type_: REAL_VALUE, initial: output, min: 0.0f64, max:  (count(list) as f64) * 100000.0f64 , ..zeroed() }, Setting { page: wide_ptr!("Default device"), path: c"_temperature".as_ptr().cast_mut(), label: wide_ptr!("Temperature"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"other=Other|2200=2200 K (candle)|2700=2700 K (warm white)|3000=3000 K (soft white)|3500=3500 K (neutral white)|4000=4000 K (cool white)|5000=5000 K (daylight)|6500=6500 K (cool daylight)".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Default device"), path: c"kelvin".as_ptr().cast_mut(), label: wide_ptr!("Color temperature (K)"), type_: REAL_VALUE, initial: temp, min: 1000.0f64, max: 12000.0f64, ..zeroed() }, Setting { page: wide_ptr!("Default device"), path: c"brightness".as_ptr().cast_mut(), label: wide_ptr!("Brightness (%)"), type_: REAL_VALUE, initial: number(props, c"brightness".as_ptr().cast_mut(), 100.0f64), min: 0.0f64, max: 1000.0f64, ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Electrical Device Defaults"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 6]>() / size_of::<Setting>()) as i32),
        owner: owner,
        context: &raw mut edit as *mut c_void,
        on_edit: source_changed as *mut c_void,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        set_light_power(
            device,
            number(values, c"lumens".as_ptr().cast_mut(), -1i32 as f64),
            number(values, c"kelvin".as_ptr().cast_mut(), -1i32 as f64),
        );
        if !get(values, c"brightness".as_ptr().cast_mut()).is_null() {
            setnum(
                props,
                c"brightness".as_ptr().cast_mut(),
                round(num(values, c"brightness".as_ptr().cast_mut())),
            );
        }
    }
    drop(list);
    drop(values);
    return ok;
}

unsafe fn edit_source(owner: *mut c_void, src: *mut Json) -> bool {
    let k: *mut Json = get(src, c"kelvin".as_ptr().cast_mut());
    let mut edit: SourceEdit = SourceEdit {
        item: src,
        lumens: number(src, c"lumens".as_ptr().cast_mut(), 800.0f64),
        temp: number(src, c"kelvin".as_ptr().cast_mut(), 2700.0f64),
        custom: !k.is_null() && (*k).kind == NIL,
    };
    select_preset(
        src,
        c"_bulb".as_ptr().cast_mut(),
        &raw mut bulb_options as *mut i8,
        edit.lumens,
    );
    if edit.custom {
        setstr(
            src,
            c"_temperature".as_ptr().cast_mut(),
            c"custom".as_ptr().cast_mut(),
        );
    } else {
        select_preset(
            src,
            c"_temperature".as_ptr().cast_mut(),
            &raw mut temperature_options as *mut i8,
            edit.temp,
        );
    }
    setnum(
        src,
        c"_drop".as_ptr().cast_mut(),
        number(src, c"dropoff".as_ptr().cast_mut(), 0.65f64) * 100.0f64,
    );
    let mut f: [Setting; 17] = [
        Setting {
            page: wide_ptr!("Source"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"on".as_ptr().cast_mut(),
            label: wide_ptr!("On (this light)"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"type".as_ptr().cast_mut(),
            label: wide_ptr!("Source type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"point=Point Light|spot=Spot Light".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_bulb".as_ptr().cast_mut(),
            label: wide_ptr!("Max intensity"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut bulb_options as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"lumens".as_ptr().cast_mut(),
            label: wide_ptr!("Intensity (lm)"),
            type_: REAL_VALUE,
            initial: 800.0f64,
            min: 0.0f64,
            max: 100000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"_temperature".as_ptr().cast_mut(),
            label: wide_ptr!("Temperature"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut temperature_options as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"kelvin".as_ptr().cast_mut(),
            label: wide_ptr!("Color temperature (K)"),
            type_: REAL_VALUE,
            initial: 2700.0f64,
            min: 1000.0f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"color".as_ptr().cast_mut(),
            label: wide_ptr!("Custom color"),
            type_: HEX_COLOR,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"#FFF1DC".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Source"),
            path: c"shadows".as_ptr().cast_mut(),
            label: wide_ptr!("Cast shadows in renders"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"fromBase".as_ptr().cast_mut(),
            label: wide_ptr!("From base"),
            type_: DISTANCE,
            initial: 2.0f64,
            min: -240i32 as f64,
            max: 240.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"x".as_ptr().cast_mut(),
            label: wide_ptr!("X position"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -240i32 as f64,
            max: 240.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"y".as_ptr().cast_mut(),
            label: wide_ptr!("Y position"),
            type_: DISTANCE,
            initial: 0.0f64,
            min: -240i32 as f64,
            max: 240.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"tilt".as_ptr().cast_mut(),
            label: wide_ptr!("Tilt (degrees)"),
            type_: REAL_VALUE,
            initial: -90i32 as f64,
            min: -90i32 as f64,
            max: 90.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"direction".as_ptr().cast_mut(),
            label: wide_ptr!("Direction (degrees)"),
            type_: REAL_VALUE,
            initial: 0.0f64,
            min: -360i32 as f64,
            max: 360.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"cutoff".as_ptr().cast_mut(),
            label: wide_ptr!("Cut off (degrees)"),
            type_: REAL_VALUE,
            initial: 90.0f64,
            min: 1.0f64,
            max: 180.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"_drop".as_ptr().cast_mut(),
            label: wide_ptr!("Drop off rate (%)"),
            type_: REAL_VALUE,
            initial: 65.0f64,
            min: 0.0f64,
            max: 100.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Position and aim"),
            path: c"showPosition".as_ptr().cast_mut(),
            label: wide_ptr!("Show position in camera view"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Light Source"),
        target: src,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 17]>() / size_of::<Setting>()) as i32),
        owner: owner,
        context: &raw mut edit as *mut c_void,
        on_edit: source_changed as *mut c_void,
        ..zeroed()
    };
    if !inspect_settings(&raw mut ui) {
        return false;
    }
    if edit.custom {
        put(src, c"kelvin".as_ptr().cast_mut(), node(NIL));
        if (*text(src, c"color".as_ptr().cast_mut())) == 0 {
            setstr(
                src,
                c"color".as_ptr().cast_mut(),
                c"#FFF1DC".as_ptr().cast_mut(),
            );
        }
    } else {
        setnum(src, c"kelvin".as_ptr().cast_mut(), edit.temp);
        unset(src, c"color".as_ptr().cast_mut());
    }
    setnum(
        src,
        c"direction".as_ptr().cast_mut(),
        fmod(
            num(src, c"direction".as_ptr().cast_mut()) + 360.0f64,
            360.0f64,
        ),
    );
    setnum(
        src,
        c"dropoff".as_ptr().cast_mut(),
        num(src, c"_drop".as_ptr().cast_mut()) * 0.01f64,
    );
    unset(src, c"_bulb".as_ptr().cast_mut());
    unset(src, c"_temperature".as_ptr().cast_mut());
    unset(src, c"_drop".as_ptr().cast_mut());
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Sources {
    pub h: *mut c_void,
    pub grid: *mut c_void,
    pub list: *mut Json,
    pub catalog: *mut Json,
    pub layout: DialogLayout,
    pub loading: bool,
    pub reset: bool,
    pub modified: bool,
}
unsafe fn source_columns(grid: *mut c_void) {
    let mut names: [*mut u16; 7] = [
        wide_ptr!("Name"),
        wide_ptr!("Type"),
        wide_ptr!("Intensity"),
        wide_ptr!("Color"),
        wide_ptr!("On"),
        wide_ptr!("Shadows"),
        wide_ptr!("Position"),
    ];
    let mut weights: [i32; 7] = [26, 11, 15, 15, 8, 13, 12];
    fit_report_columns(
        grid,
        &raw mut names as *mut *mut u16,
        &raw mut weights as *mut i32,
        ((size_of::<[i32; 7]>() / size_of::<i32>()) as i32),
    );
}

unsafe fn source_selection(d: *mut Sources) -> i32 {
    return (SendMessageW(
        (*d).grid,
        (4096 + 12) as u32,
        -1i32 as u64,
        (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
            as i32) as u32) as i64),
    ) as i32);
}

unsafe fn source_buttons(d: *mut Sources) {
    let selected0: bool = source_selection(d) >= 0;
    let space: bool = count((*d).list) < 64;
    EnableWindow(GetDlgItem((*d).h, 12), space as i32);
    EnableWindow(GetDlgItem((*d).h, 13), selected0 as i32);
    EnableWindow(
        GetDlgItem((*d).h, 14),
        ((space as i32) != 0 && (selected0 as i32) != 0) as i32,
    );
    EnableWindow(
        GetDlgItem((*d).h, 15),
        (count((*d).list) > 1 && (selected0 as i32) != 0) as i32,
    );
    EnableWindow(
        GetDlgItem((*d).h, 16),
        (count((*d).catalog) > 0 && !(*d).reset) as i32,
    );
}

unsafe fn source_fill(d: *mut Sources, mut focus: i32) {
    let grid: *mut c_void = (*d).grid;
    (*d).loading = true;
    SendMessageW(grid, 11u32, 0u64, 0i64);
    (SendMessageW(grid, (4096 + 9) as u32, 0u64, 0i64) as i32);
    let mut lit: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count((*d).list) {
            {
                let s: *mut Json = at((*d).list, i);
                let mut name: [u16; 256] = [0; 256];
                let mut lm: [u16; 48] = [0; 48];
                let mut color: [u16; 32] = [0; 32];
                wide(
                    &raw mut name as *mut u16,
                    ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
                    text(s, c"name".as_ptr().cast_mut()),
                );
                swprintf(
                    &raw mut lm as *mut u16,
                    (((size_of::<[u16; 48]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f lm"),
                    num(s, c"lumens".as_ptr().cast_mut()),
                );
                if num(s, c"kelvin".as_ptr().cast_mut()) > 0.0f64 {
                    swprintf(
                        &raw mut color as *mut u16,
                        (((size_of::<[u16; 32]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%.0f K"),
                        num(s, c"kelvin".as_ptr().cast_mut()),
                    );
                } else {
                    wide(
                        &raw mut color as *mut u16,
                        ((size_of::<[u16; 32]>() / size_of::<u16>()) as i32),
                        text(s, c"color".as_ptr().cast_mut()),
                    );
                }
                let on: bool = option(s, c"on".as_ptr().cast_mut(), true);
                if on {
                    lit += num(s, c"lumens".as_ptr().cast_mut());
                }
                let mut cells: [*mut u16; 7] = [
                    &raw mut name as *mut u16,
                    if (is(s, c"type".as_ptr().cast_mut(), c"spot".as_ptr().cast_mut()) as i32) != 0
                    {
                        wide_ptr!("Spot")
                    } else {
                        wide_ptr!("Point")
                    },
                    &raw mut lm as *mut u16,
                    &raw mut color as *mut u16,
                    if (on as i32) != 0 {
                        wide_ptr!("Yes")
                    } else {
                        wide_ptr!("No")
                    },
                    if (flag(s, c"shadows".as_ptr().cast_mut()) as i32) != 0 {
                        wide_ptr!("Yes")
                    } else {
                        wide_ptr!("No")
                    },
                    if (flag(s, c"showPosition".as_ptr().cast_mut()) as i32) != 0 {
                        wide_ptr!("Show")
                    } else {
                        wide_ptr!("Hide")
                    },
                ];
                report_row(
                    grid,
                    &raw mut cells as *mut *mut u16,
                    ((size_of::<[*mut u16; 7]>() / size_of::<*mut u16>()) as i32),
                );
            }
            i += 1;
        }
    }
    let mut info: [u16; 160] = [0; 160];
    swprintf(
        &raw mut info as *mut u16,
        (((size_of::<[u16; 160]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d of 64 sources. %.0f lm enabled out of %.0f lm."),
        count((*d).list),
        lit,
        source_total((*d).list),
    );
    SetDlgItemTextW((*d).h, 17, &raw mut info as *mut u16);
    if focus >= count((*d).list) {
        focus = count((*d).list) - 1;
    }
    if focus >= 0 {
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                grid,
                (4096 + 43) as u32,
                focus as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        (SendMessageW(grid, (4096 + 67) as u32, 0u64, focus as i64) as i32);
        (SendMessageW(
            grid,
            (4096 + 19) as u32,
            focus as u64,
            (((((((0u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    SendMessageW(grid, 11u32, 1u64, 0i64);
    InvalidateRect(grid, null_mut::<tagRECT>(), 1);
    (*d).loading = false;
    source_buttons(d);
}

unsafe fn source_action(d: *mut Sources, cmd: i32, mut pos: i32) {
    let n: i32 = count((*d).list);
    if cmd == 16 {
        if count((*d).catalog) == 0 {
            return;
        }
        drop((*d).list);
        (*d).list = copy((*d).catalog);
        pos = 0;
    } else if cmd == 12 {
        if n >= 64 {
            return;
        }
        let s: *mut Json = push((*d).list, node(OBJECT));
        let mut name: [i8; 64] = [0; 64];
        snprintf(
            &raw mut name as *mut i8,
            size_of::<[i8; 64]>(),
            c"Light %d".as_ptr().cast_mut(),
            n + 1,
        );
        setstr(s, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
        setstr(s, c"type".as_ptr().cast_mut(), c"point".as_ptr().cast_mut());
        setnum(s, c"lumens".as_ptr().cast_mut(), 800.0f64);
        setnum(s, c"kelvin".as_ptr().cast_mut(), 2700.0f64);
        setnum(s, c"fromBase".as_ptr().cast_mut(), 2.0f64);
        setnum(s, c"tilt".as_ptr().cast_mut(), -90i32 as f64);
        setnum(s, c"direction".as_ptr().cast_mut(), 0.0f64);
        setnum(s, c"cutoff".as_ptr().cast_mut(), 90.0f64);
        setnum(s, c"dropoff".as_ptr().cast_mut(), 0.65f64);
        setnum(s, c"x".as_ptr().cast_mut(), 0.0f64);
        setnum(s, c"y".as_ptr().cast_mut(), 0.0f64);
        setbool(s, c"on".as_ptr().cast_mut(), true);
        setbool(s, c"shadows".as_ptr().cast_mut(), false);
        setbool(s, c"showPosition".as_ptr().cast_mut(), false);
        pos = n;
    } else {
        let s: *mut Json = at((*d).list, pos);
        if s.is_null() {
            return;
        }
        if cmd == 13 {
            let draft: *mut Json = copy(s);
            if !edit_source((*d).h, draft) {
                drop(draft);
                return;
            }
            (*(*(*d).list).child.offset(pos as isize)) = draft;
            drop(s);
        } else if cmd == 14 {
            if n >= 64 {
                return;
            }
            let mut name: [i8; 4200] = [0; 4200];
            snprintf(
                &raw mut name as *mut i8,
                size_of::<[i8; 4200]>(),
                c"%s copy".as_ptr().cast_mut(),
                text(s, c"name".as_ptr().cast_mut()),
            );
            setstr(
                push((*d).list, copy(s)),
                c"name".as_ptr().cast_mut(),
                &raw mut name as *mut i8,
            );
            pos = n;
        } else if cmd == 15 {
            if n <= 1 {
                return;
            }
            remove_at((*d).list, pos);
        } else if cmd >= 18 && cmd <= 20 {
            let key: *mut i8 = if cmd == 18 {
                c"on".as_ptr().cast_mut()
            } else {
                (if cmd == 19 {
                    c"shadows".as_ptr().cast_mut()
                } else {
                    c"showPosition".as_ptr().cast_mut()
                })
            };
            setbool(s, key, !option(s, key, cmd == 18));
        } else {
            return;
        }
    }
    (*d).reset = cmd == 16;
    (*d).modified = true;
    source_fill(d, pos);
}

unsafe extern "C" fn source_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut Sources = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Sources);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 9] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 12,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 13,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 14,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 17,
                    flags: GROW_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
            ]
        };
        d = lp as *mut Sources;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        (*d).h = h;
        (*d).grid = GetDlgItem(h, 10);
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 9]>() / size_of::<DialogAnchor>()) as i32),
        );
        (SendMessageW(
            (*d).grid,
            (4096 + 54) as u32,
            0u64,
            (((1 | 32) | 65536) | 16384) as i64,
        ) as u32);
        source_columns((*d).grid);
        source_fill(d, 0);
        SetFocus((*d).grid);
        return 0i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        if msg == 5u32 {
            source_columns((*d).grid);
        }
        return 1i64;
    }
    if msg == 78u32 && wp == 10u64 && !(*d).loading {
        let event: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*event).code == (-101i32 as u32) {
            source_buttons(d);
        }
        if (*event).code == (-2i32 as u32) || (*event).code == (-3i32 as u32) {
            let a: *mut tagNMITEMACTIVATE = lp as *mut tagNMITEMACTIVATE;
            if (*a).iItem >= 0 {
                if (*a).iSubItem >= 4 && (*a).iSubItem <= 6 {
                    if (*event).code == (-2i32 as u32) {
                        source_action(d, 14 + (*a).iSubItem, (*a).iItem);
                    }
                } else if (*event).code == (-3i32 as u32) {
                    source_action(d, 13, (*a).iItem);
                }
            }
        }
        if (*event).code == (-155i32 as u32) {
            let key: u16 = (*(lp as *mut tagLVKEYDOWN)).wVKey;
            let cmd: i32 = if (key as i32) == 113 {
                13
            } else {
                (if (key as i32) == 45 {
                    12
                } else {
                    (if (key as i32) == 46 {
                        15
                    } else {
                        (if (key as i32) == 32 { 18 } else { 0 })
                    })
                })
            };
            if cmd != 0 {
                source_action(d, cmd, source_selection(d));
            }
        }
        return 0i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, ((cmd == 1) as i32) as i64);
    } else if cmd >= 12 && cmd <= 16 {
        source_action(d, cmd, source_selection(d));
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn edit_sources(h: *mut c_void, o: *mut Json) -> *mut Json {
    let mut d: Sources = zeroed::<Sources>();
    d.list = light_sources(o);
    let base: *mut Json = copy(o);
    unset(base, c"props".as_ptr().cast_mut());
    d.catalog = light_sources(base);
    drop(base);
    let save: bool = native_dialog(
        app.instance,
        (229u16 as u64) as *mut u16,
        h,
        source_dialog as *mut c_void,
        &raw mut d as i64,
    ) == 1i64
        && (d.modified as i32) != 0;
    drop(d.catalog);
    if (save as i32) != 0 && !d.reset {
        return d.list;
    }
    drop(d.list);
    return (if (save as i32) != 0 {
        node(ARRAY)
    } else {
        null_mut::<Json>()
    });
}

// The child table edits only the inspector's pending values. An empty list
// means that the user chose the original catalog lights.

#[no_mangle]
pub unsafe extern "C" fn apply_source_data(o: *mut Json, values: *mut Json) {
    let sources: *mut Json = get(values, c"_fixtureSources".as_ptr().cast_mut());
    if !sources.is_null() && (*sources).kind == ARRAY {
        let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
        if count(sources) != 0 {
            put(props, c"lightSources".as_ptr().cast_mut(), copy(sources));
        } else {
            unset(props, c"lightSources".as_ptr().cast_mut());
        }
        unset(props, c"lumens".as_ptr().cast_mut());
        unset(props, c"kelvin".as_ptr().cast_mut());
    }
    if !get(values, c"_fixtureLumens".as_ptr().cast_mut()).is_null()
        || !get(values, c"_fixtureTemp".as_ptr().cast_mut()).is_null()
    {
        set_light_power(
            o,
            number(values, c"_fixtureLumens".as_ptr().cast_mut(), -1i32 as f64),
            number(values, c"_fixtureTemp".as_ptr().cast_mut(), -1i32 as f64),
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn apply_light_fields(o: *mut Json, values: *mut Json) {
    if !get(values, c"_fixtureOn".as_ptr().cast_mut()).is_null()
        || !get(values, c"_fixturePercent".as_ptr().cast_mut()).is_null()
    {
        set_light_state(
            plan(),
            o,
            if !get(values, c"_fixtureOn".as_ptr().cast_mut()).is_null() {
                (flag(values, c"_fixtureOn".as_ptr().cast_mut()) as i32)
            } else {
                (-1i32)
            },
            number(values, c"_fixturePercent".as_ptr().cast_mut(), -1i32 as f64),
        );
    }
    apply_source_data(o, values);
    let mut keys: [*mut i8; 5] = [
        c"_fixtureOn".as_ptr().cast_mut(),
        c"_fixturePercent".as_ptr().cast_mut(),
        c"_fixtureLumens".as_ptr().cast_mut(),
        c"_fixtureTemp".as_ptr().cast_mut(),
        c"_fixtureSources".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
            unset(values, *(&raw mut keys as *mut *mut i8).offset(i as isize));
            i += 1;
        }
    }
}

unsafe extern "C" fn light_panel_change(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let panel: *mut LightPanel = context as *mut LightPanel;
    let f: *mut Setting = (*panel).fields;
    let preview: *mut Json = copy((*panel).item);
    let mut paths: [*mut i8; 6] = [
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
        c"rotation".as_ptr().cast_mut(),
        c"mirrored".as_ptr().cast_mut(),
        c"catalogId".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if !get(edits, *(&raw mut paths as *mut *mut i8).offset(i as isize)).is_null() {
                put(
                    preview,
                    *(&raw mut paths as *mut *mut i8).offset(i as isize),
                    copy(get(
                        edits,
                        *(&raw mut paths as *mut *mut i8).offset(i as isize),
                    )),
                );
            }
            i += 1;
        }
    }
    apply_source_data(preview, edits);
    if flag(edits, c"_editLights".as_ptr().cast_mut()) {
        let new_list: *mut Json = edit_sources(h, preview);
        if !new_list.is_null() {
            put(edits, c"_fixtureSources".as_ptr().cast_mut(), new_list);
            unset(edits, c"_fixtureLumens".as_ptr().cast_mut());
            unset(edits, c"_fixtureTemp".as_ptr().cast_mut());
            apply_source_data(preview, edits);
            let list: *mut Json = light_sources(preview);
            (*f.offset(2isize)).initial = source_total(list);
            (*f.offset(2isize)).max = (count(list) as f64) * 100000.0f64;
            (*f.offset(3isize)).initial =
                number(at(list, 0), c"kelvin".as_ptr().cast_mut(), 2700.0f64);
            drop(list);
            refresh_inspector_field(h, c"_fixtureLumens".as_ptr().cast_mut());
            refresh_inspector_field(h, c"_fixtureTemp".as_ptr().cast_mut());
        }
    }
    let list: *mut Json = light_sources(preview);
    let mut enabled: f64 = 0.0f64;
    let mut lit: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(list) {
            if option(at(list, i), c"on".as_ptr().cast_mut(), true) {
                enabled += num(at(list, i), c"lumens".as_ptr().cast_mut());
                lit += 1;
            }
            i += 1;
        }
    }
    let power: f64 = if (option(
        edits,
        c"_fixtureOn".as_ptr().cast_mut(),
        (*f.offset(0isize)).initial != 0.0f64,
    ) as i32)
        != 0
    {
        number(
            edits,
            c"_fixturePercent".as_ptr().cast_mut(),
            (*f.offset(1isize)).initial,
        )
    } else {
        0.0f64
    };
    snprintf(
        &raw mut (*panel).output as *mut i8,
        size_of::<[i8; 128]>(),
        c"%.0f lm (%d of %d sources enabled)".as_ptr().cast_mut(),
        enabled * power * 0.01f64,
        lit,
        count(list),
    );
    refresh_inspector_field(h, c"_fixtureOutput".as_ptr().cast_mut());
    drop(list);
    drop(preview);
}

#[no_mangle]
pub unsafe extern "C" fn append_light_fields(
    ui: *mut Inspector,
    fields: *mut Setting,
    panel: *mut LightPanel,
    o: *mut Json,
) {
    let mut power: f64 = 1.0f64;
    let on: bool = light_state(plan(), o, &raw mut power);
    let set: *mut Json = active_set(plan());
    let list: *mut Json = light_sources(o);
    let lumens: f64 = source_total(list);
    let temp: f64 = number(at(list, 0), c"kelvin".as_ptr().cast_mut(), 2700.0f64);
    let capacity: i32 = count(list) * 100000;
    drop(list);
    (*panel) = LightPanel {
        item: o,
        fields: fields.offset((*ui).count as isize),
        ..zeroed()
    };
    let mut f: [Setting; 8] = [
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixtureOn".as_ptr().cast_mut(),
            label: wide_ptr!("Fixture on"),
            type_: CHECK_BOX,
            initial: on as i32 as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixturePercent".as_ptr().cast_mut(),
            label: wide_ptr!("Brightness (%)"),
            type_: REAL_VALUE,
            initial: round(power * 100.0f64),
            min: 0.0f64,
            max: 1000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixtureLumens".as_ptr().cast_mut(),
            label: wide_ptr!("Fixture lumens"),
            type_: REAL_VALUE,
            initial: lumens,
            min: 0.0f64,
            max: capacity as f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixtureTemp".as_ptr().cast_mut(),
            label: wide_ptr!("Set all temperatures (K)"),
            type_: REAL_VALUE,
            initial: temp,
            min: 1000.0f64,
            max: 12000.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_editLights".as_ptr().cast_mut(),
            label: wide_ptr!("Light sources"),
            type_: ACTION_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"Edit Light Sources...".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixtureOutput".as_ptr().cast_mut(),
            label: wide_ptr!("Total output"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut (*panel).output as *mut i8,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixtureSet".as_ptr().cast_mut(),
            label: wide_ptr!("Active light set"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if !set.is_null() {
                text(set, c"name".as_ptr().cast_mut())
            } else {
                c"Default".as_ptr().cast_mut()
            },
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Light Data"),
            path: c"_fixtureMode".as_ptr().cast_mut(),
            label: wide_ptr!("Interior lights in 3D"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: if app.lights_mode > 0 {
                c"On".as_ptr().cast_mut()
            } else {
                (if app.lights_mode < 0 {
                    c"Off".as_ptr().cast_mut()
                } else {
                    c"Automatic".as_ptr().cast_mut()
                })
            },
            ..zeroed()
        },
    ];
    memcpy(
        (*panel).fields as *mut c_void,
        (&raw mut f as *mut Setting) as *mut c_void,
        size_of::<[Setting; 8]>(),
    );
    (*ui).count += ((size_of::<[Setting; 8]>() / size_of::<Setting>()) as i32);
    (*ui).context = panel as *mut c_void;
    (*ui).on_edit = light_panel_change as *mut c_void;
}

unsafe fn inspect_light(owner: *mut c_void, o: *mut Json) -> bool {
    if o.is_null() || !has_lights(o) {
        return false;
    }
    let draft: *mut Json = node(OBJECT);
    let mut fields: [Setting; 8] = [zeroed::<Setting>(); 8];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Light Data"),
        target: draft,
        fields: &raw mut fields as *mut Setting,
        count: 0,
        owner: owner,
        ..zeroed()
    };
    let mut panel: LightPanel = zeroed::<LightPanel>();
    append_light_fields(
        &raw mut ui,
        &raw mut fields as *mut Setting,
        &raw mut panel,
        o,
    );
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        apply_light_fields(o, draft);
    }
    drop(draft);
    return ok;
}

unsafe fn set_name(p: *mut Json, base: *mut i8, out: *mut i8, cap: i32) {
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    {
        let mut suffix: i32 = 1;
        while suffix <= count(sets) + 1 {
            {
                if suffix == 1 {
                    snprintf(out, cap as usize, c"%s".as_ptr().cast_mut(), base);
                } else {
                    format_utf8!(
                        out,
                        (cap as usize),
                        c"%.*s %d".as_ptr().cast_mut(),
                        (cap - 16),
                        base,
                        suffix
                    );
                }
                let mut found: bool = false;
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(sets) {
                        if is(at(sets, i), c"name".as_ptr().cast_mut(), out) {
                            found = true;
                            break 'cycle2;
                        }
                        i += 1;
                    }
                }
                if !found {
                    return;
                }
            }
            suffix += 1;
        }
    }
}

unsafe fn use_set(p: *mut Json, set: *mut Json) {
    let cfg: *mut Json = ensure(settings(p), c"electrical".as_ptr().cast_mut(), OBJECT);
    if !set.is_null() {
        setstr(cfg, c"lightSet".as_ptr().cast_mut(), id(set));
    } else {
        unset(cfg, c"lightSet".as_ptr().cast_mut());
    }
}

unsafe fn blank_set(p: *mut Json, name: *mut i8) -> *mut Json {
    if count(get(p, c"lightSets".as_ptr().cast_mut())) >= 128 {
        return null_mut::<Json>();
    }
    let set: *mut Json = create(p, c"lightSets".as_ptr().cast_mut(), null_mut::<i8>());
    setstr(set, c"name".as_ptr().cast_mut(), name);
    put(set, c"on".as_ptr().cast_mut(), node(OBJECT));
    put(set, c"brightness".as_ptr().cast_mut(), node(OBJECT));
    use_set(p, set);
    return set;
}

unsafe extern "C" fn selection_set_fields(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    context;
    let existing: bool = !get(edits, c"set".as_ptr().cast_mut()).is_null()
        && !is(
            edits,
            c"set".as_ptr().cast_mut(),
            c"new".as_ptr().cast_mut(),
        );
    enable_inspector_field(h, c"name".as_ptr().cast_mut(), !existing);
    enable_inspector_field(h, c"off".as_ptr().cast_mut(), existing);
}

unsafe fn set_from_selection() {
    let p: *mut Json = plan();
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    let draft: *mut Json = node(OBJECT);
    let choices: *mut Json = node(ARRAY);
    let mut r: *mut Json = list_row(
        choices,
        c"New light set".as_ptr().cast_mut(),
        null_mut::<i8>(),
    );
    setstr(r, c"id".as_ptr().cast_mut(), c"new".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let set: *mut Json = at(sets, i);
                r = list_row(
                    choices,
                    text(set, c"name".as_ptr().cast_mut()),
                    null_mut::<i8>(),
                );
                setstr(r, c"id".as_ptr().cast_mut(), id(set));
            }
            i += 1;
        }
    }
    let mut name: [i8; 256] = [0; 256];
    let mut base: [i8; 48] = [0; 48];
    snprintf(
        &raw mut base as *mut i8,
        size_of::<[i8; 48]>(),
        c"Light Set %d".as_ptr().cast_mut(),
        count(sets) + 1,
    );
    set_name(
        p,
        &raw mut base as *mut i8,
        &raw mut name as *mut i8,
        ((size_of::<[i8; 256]>() / size_of::<i8>()) as i32),
    );
    setstr(draft, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
    setstr(
        draft,
        c"set".as_ptr().cast_mut(),
        c"new".as_ptr().cast_mut(),
    );
    let mut f: [Setting; 3] = [
        Setting {
            page: wide_ptr!("Selection"),
            path: c"set".as_ptr().cast_mut(),
            label: wide_ptr!("Light set"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: choices,
        },
        Setting {
            page: wide_ptr!("Selection"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("New set name"),
            type_: LABEL,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Selection"),
            path: c"off".as_ptr().cast_mut(),
            label: wide_ptr!("Turn off in existing set"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Light Set from Selection"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 3]>() / size_of::<Setting>()) as i32),
        on_edit: selection_set_fields as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        let mut set: *mut Json = find_id(sets, text(draft, c"set".as_ptr().cast_mut()));
        let off: bool = !set.is_null() && (flag(draft, c"off".as_ptr().cast_mut()) as i32) != 0;
        if set.is_null() {
            set = blank_set(
                p,
                if (*trim_field(draft, c"name".as_ptr().cast_mut()) as i32) != 0 {
                    text(draft, c"name".as_ptr().cast_mut())
                } else {
                    (&raw mut name as *mut i8)
                },
            );
        }
        if !set.is_null() {
            let on: *mut Json = ensure(set, c"on".as_ptr().cast_mut(), OBJECT);
            {
                let mut i: i32 = 0;
                while i < selection_count() {
                    {
                        let o: *mut Json = selected_at(i);
                        if (has_lights(o) as i32) != 0 && !item_locked(o) {
                            setbool(on, id(o), !off);
                        }
                    }
                    i += 1;
                }
            }
            use_set(p, set);
            changed(true);
        } else {
            notice(wide_ptr!(
                "Remove an unused light set to make room for a new one."
            ));
        }
    }
    drop(choices);
    drop(draft);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Brightness {
    pub percent: i32,
    pub fixtures: i32,
    pub on: bool,
}
unsafe extern "C" fn brightness_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut b: *mut Brightness = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut Brightness);
    if msg == 272u32 {
        b = lp as *mut Brightness;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        let mut label: [u16; 128] = [0; 128];
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("&On (%d fixture%ls)"),
            (*b).fixtures,
            if (*b).fixtures == 1 {
                wide_ptr!("")
            } else {
                wide_ptr!("s")
            },
        );
        SetDlgItemTextW(h, 12, &raw mut label as *mut u16);
        CheckDlgButton(h, 12, (if ((*b).on as i32) != 0 { 1 } else { 0 }) as u32);
        SendDlgItemMessageW(
            h,
            10,
            (1024 + 6) as u32,
            1u64,
            ((((((0u64 & 65535u64) as u16) as u32) | ((((40u64 & 65535u64) as u16) as u32) << 16))
                as i32) as i64),
        );
        SendDlgItemMessageW(h, 10, (1024 + 20) as u32, 5u64, 0i64);
        SendDlgItemMessageW(h, 10, (1024 + 21) as u32, 0u64, 5i64);
        SendDlgItemMessageW(h, 11, 197u32, 4u64, 0i64);
        SetDlgItemInt(h, 11, (*b).percent as u32, 0);
        return 1i64;
    }
    if b.is_null() {
        return 0i64;
    }
    if msg == 276u32 && (lp as *mut c_void) == GetDlgItem(h, 10) {
        SetDlgItemInt(
            h,
            11,
            (SendDlgItemMessageW(h, 10, 1024u32, 0u64, 0i64) as u32) * 5u32,
            0,
        );
        return 1i64;
    }
    if msg != 273u32 {
        return 0i64;
    }
    if (((wp & 65535u64) as u16) as i32) == 11 && ((((wp >> 16) & 65535u64) as u16) as i32) == 768 {
        let mut value: [u16; 16] = [0; 16];
        let n: i32 = (GetDlgItemTextW(
            h,
            11,
            &raw mut value as *mut u16,
            ((size_of::<[u16; 16]>() / size_of::<u16>()) as i32),
        ) as i32);
        let mut ok: i32 = 0;
        let pct: u32 = GetDlgItemInt(h, 11, &raw mut ok, 0);
        let valid: bool = (ok != 0
            && n > 0
            && (n as usize) == wcsspn(&raw mut value as *mut u16, wide_ptr!("0123456789"))
            && pct <= 1000u32);
        if valid {
            (*b).percent = pct as i32;
            SendDlgItemMessageW(
                h,
                10,
                (1024 + 5) as u32,
                1u64,
                (if pct >= 200u32 {
                    40u32
                } else {
                    ((pct + 2u32) / 5u32)
                }) as i64,
            );
        }
        EnableWindow(GetDlgItem(h, 1), valid as i32);
        return 1i64;
    }
    if (((wp & 65535u64) as u16) as i32) == 1 {
        if IsWindowEnabled(GetDlgItem(h, 1)) != 0 {
            (*b).on = IsDlgButtonChecked(h, 12) == 1u32;
            EndDialog(h, 1i64);
        }
        return 1i64;
    }
    if (((wp & 65535u64) as u16) as i32) != 2 {
        return 0i64;
    }
    EndDialog(h, 2i64);
    return 1i64;
}

unsafe fn brightness_dialog(h: *mut c_void, value: *mut f64, on: *mut bool, fixtures: i32) -> bool {
    let mut b: Brightness = Brightness {
        percent: round((*value) * 100.0f64) as i32,
        fixtures: fixtures,
        on: *on,
    };
    if native_dialog(
        app.instance,
        (237u16 as u64) as *mut u16,
        if !h.is_null() { h } else { app.main },
        brightness_proc as *mut c_void,
        &raw mut b as i64,
    ) != 1i64
    {
        return false;
    }
    (*value) = (b.percent as f64) * 0.01f64;
    (*on) = b.on;
    return true;
}

unsafe fn lighting_options(owner: *mut c_void) -> bool {
    let draft: *mut Json = if !light_prefs().is_null() {
        copy(light_prefs())
    } else {
        node(OBJECT)
    };
    setstr(
        draft,
        c"mode".as_ptr().cast_mut(),
        if app.lights_mode == 0 {
            c"auto".as_ptr().cast_mut()
        } else {
            (if app.lights_mode > 0 {
                c"on".as_ptr().cast_mut()
            } else {
                c"off".as_ptr().cast_mut()
            })
        },
    );
    let mut f: [Setting; 4] = [
        Setting {
            page: wide_ptr!("3D lighting"),
            path: c"mode".as_ptr().cast_mut(),
            label: wide_ptr!("Interior lights"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"auto=Automatic|on=On|off=Off".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("3D lighting"),
            path: c"autoOn".as_ptr().cast_mut(),
            label: wide_ptr!("Turn on in walk view and at night"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("3D lighting"),
            path: c"brightness".as_ptr().cast_mut(),
            label: wide_ptr!("Brightness multiplier"),
            type_: REAL_VALUE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 10.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("3D lighting"),
            path: c"maxLights".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic light limit"),
            type_: INTEGER,
            initial: 12.0f64,
            min: 0.0f64,
            max: 64.0f64,
            ..zeroed()
        },
    ];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Interior Lighting"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 4]>() / size_of::<Setting>()) as i32),
        owner: owner,
        ..zeroed()
    };
    let ok: bool = inspect_settings(&raw mut ui);
    if ok {
        app.lights_mode = if (is(
            draft,
            c"mode".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            0
        } else {
            (if (is(
                draft,
                c"mode".as_ptr().cast_mut(),
                c"on".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1
            } else {
                (-1i32)
            })
        };
        unset(draft, c"mode".as_ptr().cast_mut());
        put(app.prefs, c"lighting".as_ptr().cast_mut(), copy(draft));
    }
    drop(draft);
    return ok;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LightRow {
    pub o: *mut Json,
    pub before: *mut Json,
    pub name: *mut i8,
    pub room: *mut i8,
    pub level: i32,
    pub show: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct LightEdit {
    pub sets: *mut Json,
    pub active: *mut Json,
    pub preferences: *mut Json,
    pub mode: i32,
    pub n: i32,
    pub updating: bool,
    pub dirty: bool,
    pub prefs_changed: bool,
    pub rows: *mut LightRow,
    pub edit: *mut c_void,
    pub row: i32,
    pub col: i32,
    pub initial: i32,
    pub maximum: i32,
    pub layout: DialogLayout,
}
unsafe extern "C" fn light_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut LightRow = a as *mut LightRow;
    let y: *mut LightRow = b as *mut LightRow;
    if (*x).level != (*y).level {
        return (*x).level - (*y).level;
    }
    let mut r: i32 = _stricmp((*x).room, (*y).room);
    if r == 0 {
        r = _stricmp((*x).name, (*y).name);
    }
    return if r != 0 {
        r
    } else {
        strcmp(id((*x).o), id((*y).o))
    };
}

// Back up just the editable fields. Rendering can use the live values without a second plan.

unsafe fn start_lights(e: *mut LightEdit) {
    let p: *mut Json = plan();
    let items: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    (*e).sets = copy(get(p, c"lightSets".as_ptr().cast_mut()));
    (*e).preferences = copy(light_prefs());
    (*e).active = copy(get(
        get(settings(p), c"electrical".as_ptr().cast_mut()),
        c"lightSet".as_ptr().cast_mut(),
    ));
    (*e).mode = app.lights_mode;
    {
        let mut i: i32 = 0;
        while i < count(items) {
            if has_lights(at(items, i)) {
                (*e).n += 1;
            }
            i += 1;
        }
    }
    (*e).rows = (resize(
        null_mut::<c_void>(),
        (((*e).n as usize) * size_of::<LightRow>()),
    ) as *mut LightRow);
    let mut k: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(items) {
            {
                let o: *mut Json = at(items, i);
                if !has_lights(o) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut name: *mut i8 = text(o, c"label".as_ptr().cast_mut());
                if (*name) == 0 {
                    name = text(definition(app.lib, o), c"name".as_ptr().cast_mut());
                }
                (*(*e).rows.offset({
                    let place = &raw mut k;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = LightRow {
                    o: o,
                    before: copy(get(o, c"props".as_ptr().cast_mut())),
                    name: if (*name as i32) != 0 {
                        name
                    } else {
                        c"Light".as_ptr().cast_mut()
                    },
                    room: c"Outside".as_ptr().cast_mut(),
                    level: -1i32,
                    show: 0,
                };
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                let mut ready: bool = false;
                let mut f: Faces = zeroed::<Faces>();
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < (*e).n {
                        {
                            let r: *mut LightRow = (*e).rows.offset(j as isize);
                            if (*r).level >= 0 || !is((*r).o, c"levelId".as_ptr().cast_mut(), id(l))
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            if !ready {
                                f = detect(p, id(l));
                                ready = true;
                            }
                            let room: i32 = room_at(&raw mut f, xy((*r).o));
                            if room >= 0 {
                                (*r).room =
                                    room_name(app.lib, p, (*f.room.offset(room as isize)).tag);
                            }
                            (*r).level = i;
                        }
                        j += 1;
                    }
                }
                free_faces(&raw mut f);
            }
            i += 1;
        }
    }
    if (*e).n > 1 {
        qsort(
            (*e).rows as *mut c_void,
            (*e).n as usize,
            size_of::<LightRow>(),
            light_order as *mut c_void,
        );
    }
}

unsafe fn restore_light_field(o: *mut Json, key: *mut i8, before: *mut Json, undo: bool) {
    if !undo {
        drop(before);
    } else if !before.is_null() {
        put(o, key, before);
    } else {
        unset(o, key);
    }
}

unsafe fn finish_lights(e: *mut LightEdit, ok: bool) {
    let p: *mut Json = plan();
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            restore_light_field(
                (*(*e).rows.offset(i as isize)).o,
                c"props".as_ptr().cast_mut(),
                (*(*e).rows.offset(i as isize)).before,
                !ok && ((*e).dirty as i32) != 0,
            );
            i += 1;
        }
    }
    free((*e).rows as *mut c_void);
    restore_light_field(
        p,
        c"lightSets".as_ptr().cast_mut(),
        (*e).sets,
        !ok && ((*e).dirty as i32) != 0,
    );
    restore_light_field(
        get(settings(p), c"electrical".as_ptr().cast_mut()),
        c"lightSet".as_ptr().cast_mut(),
        (*e).active,
        !ok && ((*e).dirty as i32) != 0,
    );
    restore_light_field(
        app.prefs,
        c"lighting".as_ptr().cast_mut(),
        (*e).preferences,
        !ok && ((*e).prefs_changed as i32) != 0,
    );
    if !ok {
        app.lights_mode = (*e).mode;
    }
    if (ok as i32) != 0 && ((*e).prefs_changed as i32) != 0 {
        preferences_save();
    }
    if (ok as i32) != 0 && ((*e).dirty as i32) != 0 {
        changed(true);
    }
    if ((*e).prefs_changed as i32) != 0 || ((*e).dirty as i32) != 0 {
        app.rebuild = true;
        redraw();
        update_ui();
    }
}

unsafe fn changed_lights(e: *mut LightEdit, prefs: bool) {
    if prefs {
        (*e).prefs_changed = true;
    } else {
        (*e).dirty = true;
    }
    app.rebuild = true;
    redraw();
}

unsafe fn light_on(h: *mut c_void, o: *mut Json, on: bool) {
    let p: *mut Json = plan();
    if IsDlgButtonChecked(h, 17) != 1u32 {
        set_light_state(p, o, on as i32, -1i32 as f64);
        return;
    }
    setbool(
        ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
        c"on".as_ptr().cast_mut(),
        on,
    );
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            setbool(
                ensure(at(sets, i), c"on".as_ptr().cast_mut(), OBJECT),
                id(o),
                on,
            );
            i += 1;
        }
    }
}

unsafe fn light_buttons(h: *mut c_void, e: *mut LightEdit) {
    let list: *mut c_void = GetDlgItem(h, 20);
    let n: u32 = SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32;
    EnableWindow(GetDlgItem(h, 23), (n == 1u32) as i32);
    EnableWindow(GetDlgItem(h, 24), (n > 0u32) as i32);
    EnableWindow(GetDlgItem(h, 25), (n > 0u32) as i32);
    let mut shown: bool = n > 0u32;
    {
        let mut i: i32 = -1i32;
        'cycle1: while ({
            let value = (SendMessageW(
                list,
                (4096 + 12) as u32,
                i as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            i = value;
            value
        } >= 0)
        {
            if (i < (*e).n && (*(*e).rows.offset(i as isize)).show != 1) {
                shown = false;
                break 'cycle1;
            }
        }
    }
    SetDlgItemTextW(
        h,
        25,
        if (shown as i32) != 0 {
            wide_ptr!("Hide position")
        } else {
            wide_ptr!("Show position")
        },
    );
}

static mut light_hint: [u16; 97] = unsafe {
    [
        67u16, 108, 105, 99, 107, 32, 105, 110, 116, 101, 110, 115, 105, 116, 121, 44, 32, 99, 111,
        108, 111, 114, 44, 32, 98, 114, 105, 103, 104, 116, 110, 101, 115, 115, 32, 111, 114, 32,
        112, 111, 115, 105, 116, 105, 111, 110, 32, 116, 111, 32, 101, 100, 105, 116, 46, 32, 68,
        111, 117, 98, 108, 101, 45, 99, 108, 105, 99, 107, 32, 97, 32, 110, 97, 109, 101, 32, 116,
        111, 32, 97, 100, 106, 117, 115, 116, 32, 105, 116, 115, 32, 108, 105, 103, 104, 116, 46,
        0,
    ]
};
unsafe fn fill_lights(h: *mut c_void, e: *mut LightEdit, initial: bool) {
    (*e).updating = true;
    let p: *mut Json = plan();
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    let set: *mut Json = active_set(p);
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let list: *mut c_void = GetDlgItem(h, 20);
    let combo: *mut c_void = GetDlgItem(h, 10);
    let mut value: [u16; 512] = [0; 512];
    ((SendMessageW(combo, 331u32, 0u64, 0i64) as u32) as i32);
    ((SendMessageW(
        combo,
        323u32,
        0u64,
        wide_ptr!("Automatic (default set)") as i64,
    ) as u32) as i32);
    let mut active: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(sets) {
            {
                let s: *mut Json = at(sets, i);
                wide(
                    &raw mut value as *mut u16,
                    ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                    text(s, c"name".as_ptr().cast_mut()),
                );
                ((SendMessageW(combo, 323u32, 0u64, (&raw mut value as *mut u16) as i64) as u32)
                    as i32);
                if s == set {
                    active = i + 1;
                }
            }
            i += 1;
        }
    }
    ((SendMessageW(combo, 334u32, active as u64, 0i64) as u32) as i32);
    {
        let mut i: i32 = 11;
        while i <= 14 {
            EnableWindow(
                GetDlgItem(h, i),
                (if i < 13 {
                    ((count(sets) < 128) as i32)
                } else {
                    ((set != (null_mut::<c_void>() as *mut Json)) as i32)
                }),
            );
            i += 1;
        }
    }
    EnableWindow(
        GetDlgItem(h, 16),
        ((set == (null_mut::<c_void>() as *mut Json)) as i32),
    );
    SetDlgItemInt(
        h,
        16,
        clamp(
            number(light_prefs(), c"maxLights".as_ptr().cast_mut(), 12.0f64),
            0.0f64,
            64.0f64,
        ) as u32,
        0,
    );
    EnableWindow(GetDlgItem(h, 18), ((*e).n > 0) as i32);
    EnableWindow(GetDlgItem(h, 21), ((*e).n > 0) as i32);
    EnableWindow(GetDlgItem(h, 22), ((*e).n > 0) as i32);
    SetDlgItemTextW(
        h,
        26,
        if (*e).n != 0 {
            (&raw mut light_hint as *mut u16)
        } else {
            wide_ptr!("Place lights with the Electrical tools to adjust them here.")
        },
    );
    let shown: bool = IsWindowVisible(list) != 0;
    if shown {
        SendMessageW(list, 11u32, 0u64, 0i64);
    }
    let mut sources: i32 = 0;
    let mut lit: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < (*e).n {
            {
                let r: *mut LightRow = (*e).rows.offset(i as isize);
                let o: *mut Json = (*r).o;
                let src: *mut Json = light_sources(o);
                let s: *mut Json = at(src, 0);
                let mut percent: f64 = 0.0f64;
                let on: bool = light_state(p, o, &raw mut percent);
                lit += on as i32;
                sources += count(src);
                if initial {
                    wide(
                        &raw mut value as *mut u16,
                        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                        (*r).name,
                    );
                    let mut entry: tagLVITEMW = tagLVITEMW {
                        mask: 1u32,
                        iItem: i,
                        pszText: &raw mut value as *mut u16,
                        ..zeroed()
                    };
                    (SendMessageW(list, (4096 + 77) as u32, 0u64, &raw mut entry as i64) as i32);
                    wide(
                        &raw mut value as *mut u16,
                        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                        (*r).room,
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.iSubItem = 2;
                        _macro_lvi.pszText = &raw mut value as *mut u16;
                        SendMessageW(
                            list,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    wide(
                        &raw mut value as *mut u16,
                        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                        text(at(levels, (*r).level), c"name".as_ptr().cast_mut()),
                    );
                    {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.iSubItem = 3;
                        _macro_lvi.pszText = &raw mut value as *mut u16;
                        SendMessageW(
                            list,
                            (4096 + 116) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                    if selected(o) {
                        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                        _macro_lvi.stateMask = 2u32;
                        _macro_lvi.state = 2u32;
                        SendMessageW(
                            list,
                            (4096 + 43) as u32,
                            i as u64,
                            &raw mut _macro_lvi as i64,
                        );
                    }
                }
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.stateMask = 61440u32;
                    _macro_lvi.state = (((if (on as i32) != 0 { 2 } else { 1 }) << 12) as u32);
                    SendMessageW(
                        list,
                        (4096 + 43) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%d"),
                    count(src),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 1;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                let mut pos: i32 = 0;
                let mut spot: i32 = 0;
                let mut mixed: bool = false;
                {
                    let mut j: i32 = 0;
                    while j < count(src) {
                        {
                            let q: *mut Json = at(src, j);
                            pos += flag(q, c"showPosition".as_ptr().cast_mut()) as i32;
                            spot += is(q, c"type".as_ptr().cast_mut(), c"spot".as_ptr().cast_mut())
                                as i32;
                            {
                                let place = &raw mut mixed;
                                *place = ((*place as i32)
                                    | ((num(q, c"kelvin".as_ptr().cast_mut())
                                        != num(s, c"kelvin".as_ptr().cast_mut())
                                        || !(strcmp(
                                            text(q, c"color".as_ptr().cast_mut()),
                                            text(s, c"color".as_ptr().cast_mut()),
                                        ) == 0)) as i32))
                                    != 0;
                                *place
                            };
                        }
                        j += 1;
                    }
                }
                (*r).show = if pos == 0 {
                    0
                } else {
                    (if pos == count(src) { 1 } else { 2 })
                };
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 4;
                    _macro_lvi.pszText = if spot == 0 {
                        wide_ptr!("Point")
                    } else {
                        (if spot == count(src) {
                            wide_ptr!("Spot")
                        } else {
                            wide_ptr!("Point, spot")
                        })
                    };
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f lm"),
                    source_total(src),
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 5;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                if mixed {
                    wcscpy(&raw mut value as *mut u16, wide_ptr!("Mixed"));
                } else if num(s, c"kelvin".as_ptr().cast_mut()) >= 1000.0f64 {
                    swprintf(
                        &raw mut value as *mut u16,
                        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%.0f K"),
                        num(s, c"kelvin".as_ptr().cast_mut()),
                    );
                } else {
                    wide(
                        &raw mut value as *mut u16,
                        ((size_of::<[u16; 512]>() / size_of::<u16>()) as i32),
                        text(s, c"color".as_ptr().cast_mut()),
                    );
                }
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 6;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                swprintf(
                    &raw mut value as *mut u16,
                    (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("%.0f%%"),
                    percent * 100.0f64,
                );
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 7;
                    _macro_lvi.pszText = &raw mut value as *mut u16;
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                {
                    let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
                    _macro_lvi.iSubItem = 8;
                    _macro_lvi.pszText = if pos == 0 {
                        wide_ptr!("Off")
                    } else {
                        (if pos == count(src) {
                            wide_ptr!("On")
                        } else {
                            wide_ptr!("Mixed")
                        })
                    };
                    SendMessageW(
                        list,
                        (4096 + 116) as u32,
                        i as u64,
                        &raw mut _macro_lvi as i64,
                    );
                }
                drop(src);
            }
            i += 1;
        }
    }
    if shown {
        SendMessageW(list, 11u32, 1u64, 0i64);
    }
    InvalidateRect(list, null_mut::<tagRECT>(), 1);
    swprintf(
        &raw mut value as *mut u16,
        (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%d fixtures, %d sources, %d on"),
        (*e).n,
        sources,
        lit,
    );
    SetDlgItemTextW(h, 19, &raw mut value as *mut u16);
    light_buttons(h, e);
    (*e).updating = false;
}

unsafe fn light_set_edit(h: *mut c_void, cmd: i32) -> bool {
    let p: *mut Json = plan();
    let sets: *mut Json = get(p, c"lightSets".as_ptr().cast_mut());
    let set: *mut Json = active_set(p);
    if cmd == 10 {
        let i: i32 = (SendMessageW(GetDlgItem(h, 10), 327u32, 0u64, 0i64) as u32) as i32;
        if i < 0 || i > count(sets) || set == at(sets, i - 1) {
            return false;
        }
        use_set(p, at(sets, i - 1));
        return true;
    }
    if cmd == 11 || cmd == 12 {
        let mut base: [i8; 512] = [
            76i8, 105, 103, 104, 116, 32, 83, 101, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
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
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        let mut name: [i8; 544] = [0; 544];
        if cmd == 12 {
            snprintf(
                &raw mut base as *mut i8,
                size_of::<[i8; 512]>(),
                c"%s copy".as_ptr().cast_mut(),
                if !set.is_null() {
                    text(set, c"name".as_ptr().cast_mut())
                } else {
                    c"Default Set".as_ptr().cast_mut()
                },
            );
        }
        set_name(
            p,
            &raw mut base as *mut i8,
            &raw mut name as *mut i8,
            ((size_of::<[i8; 544]>() / size_of::<i8>()) as i32),
        );
        return ((if cmd == 11 {
            blank_set(p, &raw mut name as *mut i8)
        } else {
            create_light_set(p, &raw mut name as *mut i8, set, false)
        }) != (null_mut::<c_void>() as *mut Json));
    }
    if cmd == 13 && !set.is_null() {
        let draft: *mut Json = node(OBJECT);
        setstr(
            draft,
            c"name".as_ptr().cast_mut(),
            text(set, c"name".as_ptr().cast_mut()),
        );
        let mut f: Setting = Setting {
            page: wide_ptr!("Light set"),
            path: c"name".as_ptr().cast_mut(),
            label: wide_ptr!("Set name"),
            type_: LABEL,
            ..zeroed()
        };
        let mut ui: Inspector = Inspector {
            title: wide_ptr!("Rename Light Set"),
            target: draft,
            fields: &raw mut f,
            count: 1,
            owner: h,
            ..zeroed()
        };
        let ok: bool = (inspect_settings(&raw mut ui) as i32) != 0
            && (*trim_field(draft, c"name".as_ptr().cast_mut()) as i32) != 0
            && !is(
                set,
                c"name".as_ptr().cast_mut(),
                text(draft, c"name".as_ptr().cast_mut()),
            );
        if ok {
            setstr(
                set,
                c"name".as_ptr().cast_mut(),
                text(draft, c"name".as_ptr().cast_mut()),
            );
        }
        drop(draft);
        return ok;
    }
    if cmd == 14 && !set.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(sets) {
                if at(sets, i) == set {
                    use_set(p, null_mut::<Json>());
                    remove_at(sets, i);
                    return true;
                }
                i += 1;
            }
        }
    }
    return false;
}

unsafe fn show_sources(o: *mut Json, show: bool) {
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    let sources: *mut Json = light_sources(o);
    {
        let mut j: i32 = 0;
        while j < count(sources) {
            setbool(at(sources, j), c"showPosition".as_ptr().cast_mut(), show);
            j += 1;
        }
    }
    put(props, c"lightSources".as_ptr().cast_mut(), sources);
    unset(props, c"lumens".as_ptr().cast_mut());
    unset(props, c"kelvin".as_ptr().cast_mut());
}

unsafe fn finish_output(h: *mut c_void, e: *mut LightEdit, key: i32) {
    let edit: *mut c_void = (*e).edit;
    if edit.is_null() {
        return;
    }
    (*e).edit = null_mut::<c_void>();
    let mut row: i32 = (*e).row;
    let mut col: i32 = (*e).col;
    let apply: bool = key != 27;
    let mut valid: bool = true;
    let mut modified: bool = false;
    let o: *mut Json = (*(*e).rows.offset(row as isize)).o;
    if (apply as i32) != 0 && col == 6 {
        let i: i32 = (SendMessageW(edit, 327u32, 0u64, 0i64) as u32) as i32;
        if i >= 0 && i != (*e).initial {
            let temp: i64 = (SendMessageW(edit, 336u32, i as u64, 0i64) as u64) as i64;
            if temp >= 1000i64 && temp <= 12000i64 {
                set_light_power(o, -1i32 as f64, temp as f64);
                modified = true;
            }
        }
    } else if apply {
        let mut buf: [u16; 40] = [0; 40];
        let mut end: *mut u16 = null_mut::<u16>();
        GetWindowTextW(
            edit,
            &raw mut buf as *mut u16,
            ((size_of::<[u16; 40]>() / size_of::<u16>()) as i32),
        );
        let value: f64 = wcstod(&raw mut buf as *mut u16, &raw mut end);
        valid = (end != (&raw mut buf as *mut u16)
            && (*end.offset(wcsspn(end, wide_ptr!(" \t")) as isize)) == 0
            && fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0
            && value >= 0.0f64
            && value <= ((*e).maximum as f64));
        if (valid as i32) != 0 && round(value) != ((*e).initial as f64) {
            if col == 5 {
                set_light_power(o, round(value), -1i32 as f64);
            } else {
                set_light_state(plan(), o, -1i32, value);
            }
            modified = true;
        }
    }
    DestroyWindow(edit);
    if modified {
        changed_lights(e, false);
        fill_lights(h, e, false);
    }
    SetDlgItemTextW(
        h,
        26,
        if !valid {
            wide_ptr!("Invalid number. The original value was kept.")
        } else {
            (&raw mut light_hint as *mut u16)
        },
    );
    if key == 0 {
        return;
    }
    let list: *mut c_void = GetDlgItem(h, 20);
    SetFocus(list);
    if !apply || !valid {
        return;
    }
    let direction: i32 = if (keydown(16) as i32) != 0 {
        (-1i32)
    } else {
        1
    };
    if key == 9 {
        col += direction;
        if col < 5 {
            col = 7;
            row -= 1;
        }
        if col > 7 {
            col = 5;
            row += 1;
        }
    } else if key == 13 {
        row += direction;
    }
    if row >= 0 && row < (*e).n {
        edit_output(h, e, row, col);
    }
}

unsafe extern "C" fn light_keys(
    edit: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    sid: u64,
    data: u64,
) -> i64 {
    let e: *mut LightEdit = data as *mut LightEdit;
    if msg == 130u32 {
        RemoveWindowSubclass(edit, light_keys as *mut c_void, sid);
    }
    if (*e).edit == edit && (wp == 27u64 || wp == 13u64 || wp == 9u64) {
        if msg == 135u32 {
            return 4i64;
        }
        if msg == 256u32 {
            if (*e).col == 6
                && wp != 9u64
                && ((SendMessageW(edit, 343u32, 0u64, 0i64) as u32) as i32) != 0
            {
                return DefSubclassProc(edit, msg, wp, lp);
            }
            finish_output(GetParent(edit), e, wp as i32);
            return 0i64;
        }
    }
    return DefSubclassProc(edit, msg, wp, lp);
}

unsafe fn edit_output(h: *mut c_void, e: *mut LightEdit, row: i32, col: i32) -> bool {
    finish_output(h, e, 0);
    if row < 0 || row >= (*e).n || col < 5 || col > 8 {
        return false;
    }
    let r: *mut LightRow = (*e).rows.offset(row as isize);
    if col == 8 {
        show_sources((*r).o, (*r).show != 1);
        changed_lights(e, false);
        fill_lights(h, e, false);
        return true;
    }
    let list: *mut c_void = GetDlgItem(h, 20);
    if (SendMessageW(list, (4096 + 44) as u32, row as u64, 2i64) as u32) == 0 {
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = 2u32;
            _macro_lvi.state = 0u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                -1i32 as u64,
                &raw mut _macro_lvi as i64,
            );
        }
        {
            let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
            _macro_lvi.stateMask = (2 | 1) as u32;
            _macro_lvi.state = (2 | 1) as u32;
            SendMessageW(
                list,
                (4096 + 43) as u32,
                row as u64,
                &raw mut _macro_lvi as i64,
            );
        }
    }
    let edit: *mut c_void = report_editor(list, row, col, col == 6);
    if edit.is_null() {
        return false;
    }
    let mut value: [u16; 256] = [0; 256];
    {
        let mut _macro_lvi: tagLVITEMW = zeroed::<tagLVITEMW>();
        _macro_lvi.iSubItem = col;
        _macro_lvi.cchTextMax = ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32);
        _macro_lvi.pszText = &raw mut value as *mut u16;
        SendMessageW(
            list,
            (4096 + 115) as u32,
            row as u64,
            &raw mut _macro_lvi as i64,
        );
    }
    (*(&raw mut value as *mut u16)
        .offset((((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) - 1) as isize)) = 0u16;
    if col == 6 {
        let mut temps: Setting = Setting { options: c"other=Other|2200=2200 K (candle)|2700=2700 K (warm white)|3000=3000 K (soft white)|3500=3500 K (neutral white)|4000=4000 K (cool white)|5000=5000 K (daylight)|6500=6500 K (cool daylight)".as_ptr().cast_mut(), ..zeroed() };
        let mut title: [u16; 256] = [0; 256];
        let mut raw: [i8; 32] = [0; 32];
        let mut active: i32 = -1i32;
        {
            let mut i: i32 = 1;
            while field_choice(
                &raw mut temps,
                i,
                &raw mut raw as *mut i8,
                (((size_of::<[i8; 32]>() / size_of::<i8>()) as i32) as usize),
                &raw mut title as *mut u16,
            ) {
                {
                    let kelvin: i32 = atoi(&raw mut raw as *mut i8);
                    swprintf(
                        &raw mut title as *mut u16,
                        (((size_of::<[u16; 256]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d K"),
                        kelvin,
                    );
                    let index: i32 =
                        (SendMessageW(edit, 323u32, 0u64, (&raw mut title as *mut u16) as i64)
                            as u32) as i32;
                    ((SendMessageW(edit, 337u32, index as u64, kelvin as i64) as u32) as i32);
                    if wcscmp(&raw mut value as *mut u16, &raw mut title as *mut u16) == 0 {
                        active = index;
                    }
                }
                i += 1;
            }
        }
        if active < 0 {
            active = (SendMessageW(edit, 330u32, 0u64, (&raw mut value as *mut u16) as i64) as u32)
                as i32;
            ((SendMessageW(edit, 337u32, active as u64, 0i64) as u32) as i32);
        }
        ((SendMessageW(edit, 334u32, active as u64, 0i64) as u32) as i32);
        (*e).initial = active;
    } else {
        let sources: *mut Json = if col == 5 {
            light_sources((*r).o)
        } else {
            null_mut::<Json>()
        };
        (*e).maximum = if col == 5 {
            (count(sources) * 100000)
        } else {
            1000
        };
        drop(sources);
        (*e).initial = wcstol(&raw mut value as *mut u16, null_mut::<*mut u16>(), 10);
        SetDlgItemInt(h, 32, (*e).initial as u32, 0);
        SendMessageW(edit, 197u32, 16u64, 0i64);
        SendMessageW(edit, 177u32, 0u64, -1i32 as i64);
    }
    if SetWindowSubclass(edit, light_keys as *mut c_void, 1u64, e as u64) == 0 {
        DestroyWindow(edit);
        return false;
    }
    (*e).edit = edit;
    (*e).row = row;
    (*e).col = col;
    SetWindowPos(
        edit,
        null_mut::<c_void>(),
        0,
        0,
        0,
        0,
        (((2 | 1) | 64) | 16) as u32,
    );
    SetFocus(edit);
    return true;
}

unsafe fn selected_lights(h: *mut c_void, e: *mut LightEdit, cmd: i32, mut index: i32) -> bool {
    let list: *mut c_void = GetDlgItem(h, 20);
    let p: *mut Json = plan();
    let set: *mut Json = active_set(p);
    if cmd == 18 {
        if !set.is_null() {
            put(set, c"brightness".as_ptr().cast_mut(), node(OBJECT));
        } else {
            {
                let mut i: i32 = 0;
                while i < (*e).n {
                    unset(
                        get(
                            (*(*e).rows.offset(i as isize)).o,
                            c"props".as_ptr().cast_mut(),
                        ),
                        c"brightness".as_ptr().cast_mut(),
                    );
                    i += 1;
                }
            }
        }
        return true;
    }
    if cmd == 21 || cmd == 22 {
        {
            let mut i: i32 = 0;
            while i < (*e).n {
                light_on(h, (*(*e).rows.offset(i as isize)).o, cmd == 21);
                i += 1;
            }
        }
        return true;
    }
    if index < 0 {
        index = (SendMessageW(
            list,
            (4096 + 12) as u32,
            -1i32 as u64,
            (((((((2u64 & 65535u64) as u16) as u32) | ((((0u64 & 65535u64) as u16) as u32) << 16))
                as i32) as u32) as i64),
        ) as i32);
    }
    if index < 0 || index >= (*e).n {
        return false;
    }
    let mut o: *mut Json = (*(*e).rows.offset(index as isize)).o;
    if cmd == 23 {
        let on: bool = light_state(p, o, null_mut::<f64>());
        if !inspect_light(h, o) {
            return false;
        }
        let current: bool = light_state(p, o, null_mut::<f64>());
        if (current as i32) != (on as i32) {
            light_on(h, o, current);
        }
        return true;
    }
    if cmd != 24 && cmd != 25 {
        return false;
    }
    let mut power: f64 = 0.0f64;
    let mut on: bool = light_state(p, o, &raw mut power);
    let mut show: bool = false;
    if cmd == 24
        && !brightness_dialog(
            h,
            &raw mut power,
            &raw mut on,
            (SendMessageW(list, (4096 + 50) as u32, 0u64, 0i64) as u32) as i32,
        )
    {
        return false;
    }
    if cmd == 25 {
        {
            let mut i: i32 = -1i32;
            'cycle3: while ({
                let value = (SendMessageW(
                    list,
                    (4096 + 12) as u32,
                    i as u64,
                    (((((((2u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32);
                i = value;
                value
            } >= 0)
            {
                if (i < (*e).n && (*(*e).rows.offset(i as isize)).show != 1) {
                    show = true;
                    break 'cycle3;
                }
            }
        }
    }
    {
        let mut i: i32 = -1i32;
        'cycle4: while ({
            let value = (SendMessageW(
                list,
                (4096 + 12) as u32,
                i as u64,
                (((((((2u64 & 65535u64) as u16) as u32)
                    | ((((0u64 & 65535u64) as u16) as u32) << 16)) as i32) as u32)
                    as i64),
            ) as i32);
            i = value;
            value
        } >= 0)
        {
            if i >= (*e).n {
                {
                    continue 'cycle4;
                }
            }
            o = (*(*e).rows.offset(i as isize)).o;
            if cmd == 24 {
                light_on(h, o, on);
                set_light_state(p, o, -1i32, power * 100.0f64);
            } else {
                show_sources(o, show);
            }
        }
    }
    return true;
}

unsafe extern "C" fn adjust_dialog(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut e: *mut LightEdit = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut LightEdit);
    if msg == 272u32 {
        e = lp as *mut LightEdit;
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        static mut anchors: [DialogAnchor; 12] = unsafe {
            [
                DialogAnchor {
                    id: 15,
                    flags: MOVE_X,
                },
                DialogAnchor {
                    id: 19,
                    flags: GROW_X,
                },
                DialogAnchor {
                    id: 20,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 21,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 22,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 23,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 24,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 25,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 9,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 1,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 2,
                    flags: MOVE_X | MOVE_Y,
                },
                DialogAnchor {
                    id: 26,
                    flags: MOVE_Y | GROW_X,
                },
            ]
        };
        init_dialog_layout(
            h,
            &raw mut (*e).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 12]>() / size_of::<DialogAnchor>()) as i32),
        );
        let list: *mut c_void = GetDlgItem(h, 20);
        (SendMessageW(
            list,
            (4096 + 54) as u32,
            0u64,
            ((((32 | 4) | 65536) | 16384) | 1) as i64,
        ) as u32);
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct LightingRecord1507 {
            pub title: *mut u16,
            pub width: i32,
        }
        static mut cols: [LightingRecord1507; 9] = unsafe {
            [
                LightingRecord1507 {
                    title: wide_ptr!("On / Name"),
                    width: 130,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Count"),
                    width: 40,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Room"),
                    width: 84,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Floor"),
                    width: 65,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Type"),
                    width: 57,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Intensity"),
                    width: 54,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Color"),
                    width: 49,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Brightness"),
                    width: 58,
                },
                LightingRecord1507 {
                    title: wide_ptr!("Position"),
                    width: 49,
                },
            ]
        };
        {
            let mut i: i32 = 0;
            while (i
                < ((size_of::<[LightingRecord1507; 9]>() / size_of::<LightingRecord1507>()) as i32))
            {
                {
                    let mut r: tagRECT = tagRECT {
                        left: 0,
                        top: 0,
                        right: (*(&raw mut cols as *mut LightingRecord1507).offset(i as isize))
                            .width,
                        bottom: 0,
                    };
                    MapDialogRect(h, &raw mut r);
                    let mut c: tagLVCOLUMNW = tagLVCOLUMNW {
                        mask: ((4 | 2) | 1) as u32,
                        fmt: if i == 1 || i == 5 || i == 7 { 1 } else { 0 },
                        cx: r.right,
                        pszText: (*(&raw mut cols as *mut LightingRecord1507).offset(i as isize))
                            .title,
                        ..zeroed()
                    };
                    (SendMessageW(list, (4096 + 97) as u32, i as u64, &raw mut c as i64) as i32);
                }
                i += 1;
            }
        }
        SendDlgItemMessageW(h, 16, 197u32, 2u64, 0i64);
        fill_lights(h, e, true);
        return 1i64;
    }
    if e.is_null() {
        return 0i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 32 {
        if !(*e).edit.is_null()
            && (*e).edit == (lp as *mut c_void)
            && (((((wp >> 16) & 65535u64) as u16) as i32) == 512
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 4
                || ((((wp >> 16) & 65535u64) as u16) as i32) == 9)
        {
            PostMessageW(h, (32768 + 54) as u32, 0u64, lp);
        }
        return 1i64;
    }
    if msg == ((32768 + 54) as u32) {
        if !(*e).edit.is_null() && (*e).edit == (lp as *mut c_void) {
            finish_output(h, e, 0);
        }
        return 1i64;
    }
    if msg == 273u32 && (((wp & 65535u64) as u16) as i32) == 9 {
        native_prompt(h, wide_ptr!("Each fixture has its own intensity and color. The selected light set controls whether each fixture is on and how bright it appears. In Automatic mode, the closest lights that are on in the default set are used up to the maximum. Choose a named set for specific lights."), wide_ptr!("Help for Adjust Lights"),  (0 | 64) as u32 );
        return 1i64;
    }
    if msg == 5u32 && !(*e).edit.is_null() {
        finish_output(h, e, 0);
    }
    if size_dialog(h, &raw mut (*e).layout, msg, wp, lp) {
        return 1i64;
    }
    if (*e).updating {
        return 0i64;
    }
    let mut cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let mut index: i32 = -1i32;
    if msg == 78u32 {
        let n: *mut tagNMHDR = lp as *mut tagNMHDR;
        if (*n).idFrom != 20u64 {
            return 0i64;
        }
        if (*n).code == (-2i32 as u32) || (*n).code == (-3i32 as u32) {
            let cell: *mut tagNMITEMACTIVATE = lp as *mut tagNMITEMACTIVATE;
            if (*n).code == (-2i32 as u32) {
                return edit_output(h, e, (*cell).iItem, (*cell).iSubItem) as i64;
            }
            if (*cell).iSubItem >= 5 {
                return 1i64;
            }
        }
        if (*n).code == (-180i32 as u32) || (*n).code == (-108i32 as u32) {
            finish_output(h, e, 0);
        }
        if (*n).code == (-155i32 as u32) && ((*(lp as *mut tagLVKEYDOWN)).wVKey as i32) == 113 {
            return (edit_output(
                h,
                e,
                (SendMessageW(
                    (*n).hwndFrom,
                    (4096 + 12) as u32,
                    -1i32 as u64,
                    (((((((1u64 & 65535u64) as u16) as u32)
                        | ((((0u64 & 65535u64) as u16) as u32) << 16))
                        as i32) as u32) as i64),
                ) as i32),
                5,
            ) as i64);
        }
        if (*n).code == (-101i32 as u32) {
            let lv: *mut tagNMLISTVIEW = lp as *mut tagNMLISTVIEW;
            if (*lv).iItem < 0 || (*lv).iItem >= (*e).n {
                return 0i64;
            }
            if (((*lv).uNewState ^ (*lv).uOldState) & 61440u32) == 0 {
                if (((*lv).uNewState ^ (*lv).uOldState) & 2u32) != 0 {
                    light_buttons(h, e);
                }
                return 0i64;
            }
            light_on(
                h,
                (*(*e).rows.offset((*lv).iItem as isize)).o,
                ((SendMessageW(
                    (*n).hwndFrom,
                    (4096 + 44) as u32,
                    (*lv).iItem as u64,
                    61440i64,
                ) as u32)
                    >> 12)
                    - 1u32
                    != 0u32,
            );
            changed_lights(e, false);
            fill_lights(h, e, false);
            return 1i64;
        }
        if (*n).code != (-3i32 as u32) {
            return 0i64;
        }
        index = (*(lp as *mut tagNMITEMACTIVATE)).iItem;
        if index < 0 {
            return 0i64;
        }
        cmd = 23;
    } else if msg != 273u32 {
        return 0i64;
    }
    if !(*e).edit.is_null() {
        finish_output(h, e, if cmd == 2 { 27 } else { 0 });
    }
    if cmd == 1 || cmd == 2 {
        EndDialog(h, cmd as i64);
        return 1i64;
    }
    if cmd == 16 {
        if ((((wp >> 16) & 65535u64) as u16) as i32) != 768
            && ((((wp >> 16) & 65535u64) as u16) as i32) != 512
        {
            return 0i64;
        }
        let mut ok: i32 = 0;
        let value: u32 = GetDlgItemInt(h, 16, &raw mut ok, 0);
        if ((((wp >> 16) & 65535u64) as u16) as i32) == 512 && (ok == 0 || value > 64u32) {
            SetDlgItemInt(
                h,
                16,
                (if ok != 0 { 64 } else { light_limit(plan()) }) as u32,
                0,
            );
            return 1i64;
        }
        if (ok != 0
            && value <= 64u32
            && active_set(plan()).is_null()
            && (value as f64) != number(light_prefs(), c"maxLights".as_ptr().cast_mut(), 12.0f64))
        {
            setnum(
                ensure(app.prefs, c"lighting".as_ptr().cast_mut(), OBJECT),
                c"maxLights".as_ptr().cast_mut(),
                value as f64,
            );
            changed_lights(e, true);
        }
        return 1i64;
    }
    if cmd == 10 && ((((wp >> 16) & 65535u64) as u16) as i32) != 1 {
        return 0i64;
    }
    let ok: bool = ((if cmd == 15 {
        (lighting_options(h) as i32)
    } else {
        (if cmd >= 10 && cmd <= 14 {
            (light_set_edit(h, cmd) as i32)
        } else {
            (selected_lights(h, e, cmd, index) as i32)
        })
    }) != 0);
    if ok {
        changed_lights(e, cmd == 15);
        fill_lights(h, e, false);
    }
    return ok as i64;
}

unsafe fn adjust() {
    let mut e: LightEdit = zeroed::<LightEdit>();
    start_lights(&raw mut e);
    let result: i64 = native_dialog(
        app.instance,
        (214u16 as u64) as *mut u16,
        app.main,
        adjust_dialog as *mut c_void,
        &raw mut e as i64,
    );
    finish_lights(&raw mut e, result == 1i64);
}

#[no_mangle]
pub unsafe extern "C" fn lighting_command(cmd: i32) -> bool {
    if cmd == EL_MASTER {
        app.lights_mode = if (interior_lights(plan(), app.view) as i32) != 0 {
            (-1i32)
        } else {
            1
        };
        update_ui();
        app.rebuild = true;
        redraw();
        return true;
    }
    if cmd == EL_ADJUST {
        adjust();
        return true;
    }
    let each: bool = cmd == EL_ON || cmd == EL_OFF;
    if !each
        && cmd != EL_SELECTION_ON
        && cmd != EL_SELECTION_OFF
        && cmd != EL_BRIGHTNESS
        && cmd != EL_LIGHT_SET
    {
        return false;
    }
    let p: *mut Json = plan();
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut first: *mut Json = null_mut::<Json>();
    let mut fixtures: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !has_lights(o)
                    || (item_locked(o) as i32) != 0
                    || (if (each as i32) != 0 {
                        (is(o, c"levelId".as_ptr().cast_mut(), level_id()) as i32)
                    } else {
                        (selected(o) as i32)
                    }) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if first.is_null() {
                    first = o;
                }
                fixtures += 1;
            }
            i += 1;
        }
    }
    if first.is_null() {
        notice(if (each as i32) != 0 {
            wide_ptr!("No unlocked lights on this floor.")
        } else {
            wide_ptr!("Select one or more unlocked lights.")
        });
        return true;
    }
    if cmd == EL_LIGHT_SET {
        set_from_selection();
        return true;
    }
    let mut power: f64 = -1i32 as f64;
    let mut on: bool = cmd == EL_ON || cmd == EL_SELECTION_ON;
    if cmd == EL_BRIGHTNESS {
        on = light_state(p, first, &raw mut power);
        if !brightness_dialog(null_mut::<c_void>(), &raw mut power, &raw mut on, fixtures) {
            return true;
        }
    }
    let mut modified: bool = false;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !has_lights(o)
                    || (item_locked(o) as i32) != 0
                    || (if (each as i32) != 0 {
                        (is(o, c"levelId".as_ptr().cast_mut(), level_id()) as i32)
                    } else {
                        (selected(o) as i32)
                    }) == 0
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                if (power < 0.0f64 && (light_state(p, o, null_mut::<f64>()) as i32) == (on as i32))
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                set_light_state(p, o, on as i32, power * 100.0f64);
                modified = true;
            }
            i += 1;
        }
    }
    if (on as i32) != 0 && cmd != EL_BRIGHTNESS && !interior_lights(p, app.view) {
        app.lights_mode = 1;
        app.rebuild = true;
        redraw();
        update_ui();
    }
    if modified {
        changed(true);
    }
    return true;
}
