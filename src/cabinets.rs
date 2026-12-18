use crate::*;
unsafe fn specs() -> *mut Json {
    return get(app.lib.data, c"cabinets".as_ptr().cast_mut());
}

unsafe fn item_by_id(key: *mut i8) -> *mut Json {
    return get(get(app.lib.data, c"items".as_ptr().cast_mut()), key);
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_type(o: *mut Json) -> *mut Json {
    return get(
        get(specs(), c"types".as_ptr().cast_mut()),
        if !get(o, c"catalogId".as_ptr().cast_mut()).is_null() {
            text(o, c"catalogId".as_ptr().cast_mut())
        } else {
            id(o)
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_has_fronts(o: *mut Json) -> bool {
    let k: *mut Json = cabinet_type(o);
    return !k.is_null()
        && !is(
            k,
            c"family".as_ptr().cast_mut(),
            c"shelf".as_ptr().cast_mut(),
        )
        && !is(
            k,
            c"family".as_ptr().cast_mut(),
            c"partition".as_ptr().cast_mut(),
        )
        && !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"filler".as_ptr().cast_mut(),
        );
}

unsafe fn family_of(k: *mut Json) -> *mut i8 {
    return if (is(
        k,
        c"family".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"wall".as_ptr().cast_mut()
    } else {
        (if (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"tall".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"tall".as_ptr().cast_mut()
        } else {
            c"base".as_ptr().cast_mut()
        })
    };
}

unsafe fn cfg(p: *mut Json) -> *mut Json {
    return get(settings(p), c"cabinets".as_ptr().cast_mut());
}

unsafe fn preset(family: *mut i8) -> *mut Json {
    return get(get(specs(), c"family".as_ptr().cast_mut()), family);
}

unsafe fn family_value(p: *mut Json, family: *mut i8, key: *mut i8) -> *mut Json {
    let mut own: *mut Json = property(get(cfg(p), family), key);
    if own.is_null() || (*own).kind == NIL {
        own = property(cfg(p), key);
    }
    return if !own.is_null() && (*own).kind != NIL {
        own
    } else {
        property(preset(family), key)
    };
}

unsafe fn family_number(p: *mut Json, family: *mut i8, key: *mut i8) -> f64 {
    let value: *mut Json = family_value(p, family, key);
    return if !value.is_null() && (*value).kind == NUMBER {
        (*value).number
    } else {
        num(preset(family), key)
    };
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_setting(p: *mut Json, o: *mut Json, key: *mut i8) -> *mut Json {
    let k: *mut Json = cabinet_type(o);
    let mut value: *mut Json = property(get(o, c"props".as_ptr().cast_mut()), key);
    if value.is_null() || (*value).kind == NIL {
        value = property(get(k, c"defaultProps".as_ptr().cast_mut()), key);
    }
    if value.is_null() || (*value).kind == NIL {
        value = family_value(p, family_of(k), key);
    }
    return value;
}

unsafe fn enabled(p: *mut Json, o: *mut Json, key: *mut i8) -> bool {
    let v0: *mut Json = cabinet_setting(p, o, key);
    return !v0.is_null() && (*v0).kind == J_BOOL && (*v0).number != 0.0f64;
}

unsafe fn cab_num(p: *mut Json, o: *mut Json, key: *mut i8, fallback: f64) -> f64 {
    let v0: *mut Json = cabinet_setting(p, o, key);
    return if !v0.is_null() && (*v0).kind == NUMBER {
        (*v0).number
    } else {
        fallback
    };
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_material(p: *mut Json, o: *mut Json, mut key: *mut i8) -> *mut i8 {
    if strcmp(key, c"countertop-run".as_ptr().cast_mut()) == 0 {
        key = c"countertop".as_ptr().cast_mut();
    }
    if strcmp(key, c"backsplash-run".as_ptr().cast_mut()) == 0 {
        key = c"backsplash".as_ptr().cast_mut();
    }
    let mut name: *mut i8 = surface_override(p, o, key);
    if (*name) != 0 {
        return name;
    }
    let k: *mut Json = cabinet_type(o);
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let family: *mut i8 = family_of(k);
    let mut list: [*mut Json; 3] = [props, get(cfg(p), family), cfg(p)];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut Json; 3]>() / size_of::<*mut Json>()) as i32)) {
            {
                name = text(
                    get(
                        *(&raw mut list as *mut *mut Json).offset(i as isize),
                        c"mat".as_ptr().cast_mut(),
                    ),
                    key,
                );
                if (*name) != 0 {
                    return name;
                }
            }
            i += 1;
        }
    }
    if strcmp(key, c"sink".as_ptr().cast_mut()) == 0
        && ((is(
            k,
            c"family".as_ptr().cast_mut(),
            c"vanity".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                props,
                c"sink".as_ptr().cast_mut(),
                c"farmhouse".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        return c"porcelain-white".as_ptr().cast_mut();
    }
    return text(get(preset(family), c"mat".as_ptr().cast_mut()), key);
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_size(p: *mut Json, o: *mut Json) {
    let k: *mut Json = cabinet_type(o);
    if k.is_null() {
        return;
    }
    let family: *mut i8 = family_of(k);
    let defaults: *mut Json = preset(family);
    setnum(
        o,
        c"width".as_ptr().cast_mut(),
        num(k, c"width".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(k, c"height".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(k, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        num(k, c"elevation".as_ptr().cast_mut()),
    );
    if (is(k, c"type".as_ptr().cast_mut(), c"linen".as_ptr().cast_mut()) as i32) != 0
        || (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"vanity".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"partition".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"shelf".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return;
    }
    if flag(k, c"standard".as_ptr().cast_mut()) {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            clamp(
                family_number(p, family, c"width".as_ptr().cast_mut()),
                0.25f64,
                600.0f64,
            ),
        );
    }
    if !is(
        k,
        c"type".as_ptr().cast_mut(),
        c"corner".as_ptr().cast_mut(),
    ) && !is(
        k,
        c"type".as_ptr().cast_mut(),
        c"wall-corner".as_ptr().cast_mut(),
    ) && !is(
        k,
        c"type".as_ptr().cast_mut(),
        c"island".as_ptr().cast_mut(),
    ) && fabs(num(k, c"depth".as_ptr().cast_mut()) - num(defaults, c"depth".as_ptr().cast_mut()))
        < 0.01f64
    {
        setnum(
            o,
            c"depth".as_ptr().cast_mut(),
            clamp(
                family_number(p, family, c"depth".as_ptr().cast_mut()),
                1.0f64,
                600.0f64,
            ),
        );
    }
    let height: f64 = clamp(
        family_number(p, family, c"height".as_ptr().cast_mut()),
        1.0f64,
        600.0f64,
    );
    let bottom: f64 = clamp(
        family_number(p, family, c"bottom".as_ptr().cast_mut()),
        0.0f64,
        600.0f64,
    );
    if is(
        k,
        c"type".as_ptr().cast_mut(),
        c"wall-microwave".as_ptr().cast_mut(),
    ) {
        setnum(
            o,
            c"elevation".as_ptr().cast_mut(),
            fmax(
                0.0f64,
                (bottom + height) - num(k, c"height".as_ptr().cast_mut()),
            ),
        );
        return;
    }
    if (fabs(num(k, c"height".as_ptr().cast_mut()) - num(defaults, c"height".as_ptr().cast_mut()))
        < 0.01f64
        || (is(
            k,
            c"type".as_ptr().cast_mut(),
            c"filler".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            k,
            c"type".as_ptr().cast_mut(),
            c"wall-glass".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            k,
            c"type".as_ptr().cast_mut(),
            c"wall-corner".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            k,
            c"type".as_ptr().cast_mut(),
            c"wall-open".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        setnum(o, c"height".as_ptr().cast_mut(), height);
    }
    if strcmp(family, c"wall".as_ptr().cast_mut()) == 0 {
        setnum(o, c"elevation".as_ptr().cast_mut(), bottom);
    }
}

#[no_mangle]
pub unsafe extern "C" fn cabinet(p: *mut Json, o: *mut Json) -> Cabinet {
    let k: *mut Json = cabinet_type(o);
    let u: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
    let mut c: Cabinet = Cabinet {
        owner: o,
        kind: k,
        props: get(o, c"props".as_ptr().cast_mut()),
        family: text(k, c"family".as_ptr().cast_mut()),
        type_: text(k, c"type".as_ptr().cast_mut()),
        defaults: family_of(k),
        center: xy(o),
        u: if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
            mul(u, -1i32 as f64)
        } else {
            u
        },
        d: perp(u),
        width: clamp(num(o, c"width".as_ptr().cast_mut()), 0.1f64, 100000.0f64),
        depth: clamp(num(o, c"depth".as_ptr().cast_mut()), 0.1f64, 100000.0f64),
        height: clamp(num(o, c"height".as_ptr().cast_mut()), 0.1f64, 100000.0f64),
        z: num(o, c"elevation".as_ptr().cast_mut()),
        wall: is(
            k,
            c"family".as_ptr().cast_mut(),
            c"wall".as_ptr().cast_mut(),
        ),
        island: is(
            k,
            c"family".as_ptr().cast_mut(),
            c"island".as_ptr().cast_mut(),
        ),
        vanity: is(
            k,
            c"family".as_ptr().cast_mut(),
            c"vanity".as_ptr().cast_mut(),
        ),
        filler: is(
            k,
            c"type".as_ptr().cast_mut(),
            c"filler".as_ptr().cast_mut(),
        ),
        ..zeroed()
    };
    if k.is_null() {
        return c;
    }
    c.top = ((c.island as i32) != 0
        || (c.vanity as i32) != 0
        || (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"base".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        && (option(c.props, c"countertop".as_ptr().cast_mut(), true) as i32) != 0;
    c.thick = if (c.top as i32) != 0 {
        clamp(
            cab_num(p, o, c"counterThickness".as_ptr().cast_mut(), 1.5f64),
            0.25f64,
            24.0f64,
        )
    } else {
        0.0f64
    };
    c.overhang = clamp(
        cab_num(p, o, c"overhang".as_ptr().cast_mut(), 1.0f64),
        0.0f64,
        120.0f64,
    );
    if !c.wall
        && !is(
            k,
            c"family".as_ptr().cast_mut(),
            c"shelf".as_ptr().cast_mut(),
        )
        && !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"fridge".as_ptr().cast_mut(),
        )
        && (enabled(p, o, c"toeKick".as_ptr().cast_mut()) as i32) != 0
    {
        c.toe = clamp(
            cab_num(p, o, c"toeHeight".as_ptr().cast_mut(), 4.0f64),
            0.0f64,
            c.height * 0.5f64,
        );
        c.recess = clamp(
            cab_num(p, o, c"toeDepth".as_ptr().cast_mut(), 3.0f64),
            0.0f64,
            c.depth * 0.5f64,
        );
    }
    if c.island {
        c.seat = clamp(
            number(c.props, c"seating".as_ptr().cast_mut(), 12.0f64),
            0.0f64,
            fmax(0.0f64, c.depth - 12.0f64),
        );
    }
    return c;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_xy(c: Cabinet, x: f64, y: f64) -> V {
    return add(c.center, add(mul(c.u, x), mul(c.d, y)));
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_basins(c: Cabinet, out: *mut Basin) -> i32 {
    if !c.top {
        return 0;
    }
    let w: f64 = c.width;
    let d: f64 = c.depth * 0.5f64;
    let faucet: bool = option(c.props, c"faucet".as_ptr().cast_mut(), true);
    if (c.island as i32) != 0
        && (is(
            c.props,
            c"fixture".as_ptr().cast_mut(),
            c"cooktop".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        (*out.offset(0isize)) = Basin {
            center: V {
                x: 0.0f64,
                y: c.seat * 0.5f64,
            },
            w: fmin(30.0f64, w - 8.0f64),
            d: fmin(21.0f64, c.depth - c.seat - 2.0f64),
            cooktop: true,
            ..zeroed()
        };
        return ((*out.offset(0isize)).w > 1.0f64 && (*out.offset(0isize)).d > 1.0f64) as i32;
    }
    if c.vanity {
        if is(
            c.props,
            c"vanitySink".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) {
            return 0;
        }
        let n: i32 = if strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0 {
            2
        } else {
            1
        };
        let space: f64 = if n == 2 {
            (w * 0.5f64 - 4.0f64)
        } else {
            (w - 6.0f64)
        };
        let vessel: bool = is(
            c.props,
            c"vanitySink".as_ptr().cast_mut(),
            c"vessel".as_ptr().cast_mut(),
        );
        let integrated: bool = is(
            c.props,
            c"vanitySink".as_ptr().cast_mut(),
            c"integrated".as_ptr().cast_mut(),
        );
        if space < 3.0f64 || c.depth < 9.0f64 {
            return 0;
        }
        let width: f64 = if (vessel as i32) != 0 {
            fmin(16.0f64, space)
        } else {
            fmin(
                (if (integrated as i32) != 0 { 18 } else { 17 }) as f64,
                space,
            )
        };
        let depth: f64 = if (vessel as i32) != 0 {
            width
        } else {
            fmin(
                (if (integrated as i32) != 0 { 13 } else { 14 }) as f64,
                c.depth - 7.0f64,
            )
        };
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let x: f64 = if n == 1 {
                        0.0f64
                    } else {
                        (((if i != 0 { 1 } else { (-1i32) }) as f64) * (w * 0.25f64 + 1.0f64))
                    };
                    let y: f64 =
                        d - ((if (vessel as i32) != 0 { 4 } else { 3 }) as f64) - depth * 0.5f64;
                    (*out.offset(i as isize)) = Basin {
                        center: V { x: x, y: y },
                        faucet: V {
                            x: x,
                            y: fmax(
                                (-d) + 1.5f64,
                                y - depth * 0.5f64
                                    - (if (vessel as i32) != 0 {
                                        2.0f64
                                    } else {
                                        2.25f64
                                    }),
                            ),
                        },
                        w: width,
                        d: depth,
                        r: if (vessel as i32) != 0 {
                            (width * 0.5f64)
                        } else {
                            3.0f64
                        },
                        depth: if (vessel as i32) != 0 { 5.5f64 } else { 6.0f64 },
                        oval: !integrated,
                        show_faucet: faucet,
                        vessel: vessel,
                        ..zeroed()
                    };
                }
                i += 1;
            }
        }
        return n;
    }
    if !(strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0)
        && !((c.island as i32) != 0
            && (is(
                c.props,
                c"fixture".as_ptr().cast_mut(),
                c"sink".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        return 0;
    }
    let mut type_: *mut i8 = text(c.props, c"sink".as_ptr().cast_mut());
    if (*type_) == 0 {
        type_ = if (c.island as i32) != 0 {
            c"undermount".as_ptr().cast_mut()
        } else {
            c"double".as_ptr().cast_mut()
        };
    }
    if (c.island as i32) != 0
        && (strcmp(type_, c"none".as_ptr().cast_mut()) == 0
            || strcmp(type_, c"farmhouse".as_ptr().cast_mut()) == 0)
    {
        type_ = c"undermount".as_ptr().cast_mut();
    }
    if strcmp(type_, c"none".as_ptr().cast_mut()) == 0 {
        return 0;
    }
    let apron: bool = strcmp(type_, c"farmhouse".as_ptr().cast_mut()) == 0;
    let n: i32 = if strcmp(type_, c"double".as_ptr().cast_mut()) == 0 {
        2
    } else {
        1
    };
    let mut width: f64 = fmin(
        (if (apron as i32) != 0 || n > 1 { 33 } else { 30 }) as f64,
        w - ((if (apron as i32) != 0 { 4 } else { 6 }) as f64),
    );
    let depth: f64 = fmin(
        (if (apron as i32) != 0 { 19 } else { 16 }) as f64,
        c.depth - c.seat - ((if (apron as i32) != 0 { 4 } else { 8 }) as f64),
    );
    if n == 2 {
        width = (width - 2.0f64) * 0.5f64;
    }
    if width < 1.0f64 || depth < 1.0f64 {
        return 0;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let x: f64 = if n == 1 {
                    0.0f64
                } else {
                    (((if i != 0 { 1 } else { (-1i32) }) as f64) * (width * 0.5f64 + 1.0f64))
                };
                let y: f64 =
                    d - ((if (apron as i32) != 0 { 0 } else { 3 }) as f64) - depth * 0.5f64;
                (*out.offset(i as isize)) = Basin {
                    center: V { x: x, y: y },
                    faucet: V {
                        x: 0.0f64,
                        y: fmax((-d) + c.seat + 1.5f64, y - depth * 0.5f64 - 2.5f64),
                    },
                    w: width,
                    d: depth,
                    r: if (apron as i32) != 0
                        || strcmp(type_, c"undermount".as_ptr().cast_mut()) == 0
                    {
                        1.0f64
                    } else {
                        1.5f64
                    },
                    depth: (if (apron as i32) != 0 { 10 } else { 9 }) as f64,
                    show_faucet: (faucet as i32) != 0 && i == 0,
                    apron: apron,
                    ..zeroed()
                };
            }
            i += 1;
        }
    }
    return n;
}

#[no_mangle]
pub unsafe extern "C" fn basin_outline(c: Cabinet, b: Basin, grow: f64) -> *mut Json {
    let ring: *mut Json = node(ARRAY);
    let hw: f64 = b.w * 0.5f64 + grow;
    let hd: f64 = b.d * 0.5f64 + grow;
    if hw <= 0.0f64 || hd <= 0.0f64 {
        return ring;
    }
    let radius: f64 = clamp(b.r + grow, 0.0f64, fmin(hw, hd) - 0.001f64);
    let steps: i32 = if radius > 0.05f64 { 4 } else { 1 };
    {
        let mut i: i32 = 0;
        while (i
            < (if (b.oval as i32) != 0 {
                24
            } else {
                (4 * steps)
            }))
        {
            {
                let k: i32 = i / steps;
                let a: f64 = if (b.oval as i32) != 0 {
                    (((i as f64) * 3.141592653589793f64) / 12.0f64)
                } else {
                    ((((k as f64) - 1.0f64)
                        + ((i % steps) as f64)
                            / ((if steps > 1 { (steps - 1) } else { 1 }) as f64))
                        * 3.141592653589793f64
                        * 0.5f64)
                };
                let x: f64 = (if (b.oval as i32) != 0 {
                    (hw * cos(a))
                } else {
                    (((if k < 2 { 1 } else { (-1i32) }) as f64) * (hw - radius) + radius * cos(a))
                });
                let y: f64 = if (b.oval as i32) != 0 {
                    (hd * sin(a))
                } else {
                    (((if k == 0 || k == 3 { (-1i32) } else { 1 }) as f64) * (hd - radius)
                        + radius * sin(a))
                };
                push(ring, point(cabinet_xy(c, b.center.x + x, b.center.y + y)));
            }
            i += 1;
        }
    }
    normalize_outline(ring);
    return ring;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_outline(c: Cabinet, counter: bool) -> Footprint {
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let mut f: Footprint = Footprint {
        pt: {
            let mut values = [zeroed::<V>(); 16];
            values[0] = V { x: -w, y: -d };
            values[1] = V { x: w, y: -d };
            values[2] = V { x: w, y: d };
            values[3] = V { x: -w, y: d };
            values
        },
        edge: {
            let mut values = [0; 16];
            values[0] = CAB_BACK;
            values[1] = CAB_SIDE;
            values[2] = CAB_FRONT;
            values[3] = CAB_SIDE;
            values
        },
        n: 4,
    };
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && !is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        )
        && w > 3.0f64
        && d > 3.0f64
    {
        let l: f64 = fmin(24.0f64, fmin(c.width, c.depth) - 6.0f64);
        f = Footprint {
            pt: {
                let mut values = [zeroed::<V>(); 16];
                values[0] = V { x: -w, y: -d };
                values[1] = V { x: w, y: -d };
                values[2] = V { x: w, y: l - d };
                values[3] = V { x: l - w, y: l - d };
                values[4] = V { x: l - w, y: d };
                values[5] = V { x: -w, y: d };
                values
            },
            edge: {
                let mut values = [0; 16];
                values[0] = CAB_BACK;
                values[1] = CAB_SIDE;
                values[2] = CAB_FRONT;
                values[3] = CAB_FRONT;
                values[4] = CAB_SIDE;
                values[5] = CAB_BACK;
                values
            },
            n: 6,
        };
    } else if strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0 {
        let l: f64 = fmin(12.0f64, fmin(w, d));
        f = Footprint {
            pt: {
                let mut values = [zeroed::<V>(); 16];
                values[0] = V { x: -w, y: -d };
                values[1] = V { x: w, y: -d };
                values[2] = V { x: w, y: l - d };
                values[3] = V { x: l - w, y: d };
                values[4] = V { x: -w, y: d };
                values
            },
            edge: {
                let mut values = [0; 16];
                values[0] = CAB_BACK;
                values[1] = CAB_SIDE;
                values[2] = CAB_FRONT;
                values[3] = CAB_SIDE;
                values[4] = CAB_BACK;
                values
            },
            n: 5,
        };
    } else if strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0 {
        let cut: f64 = clamp(c.depth - 3.0f64, 0.1f64, fmin(c.width, c.depth));
        (*(&raw mut f.pt as *mut V).offset(2isize)) = v(w, d - cut);
        (*(&raw mut f.pt as *mut V).offset(3isize)) = v(w - cut, d);
        if c.width > cut + 0.01f64 {
            (*(&raw mut f.pt as *mut V).offset(4isize)) = v(-w, d);
            (*(&raw mut f.edge as *mut i32).offset(3isize)) = CAB_FRONT;
            (*(&raw mut f.edge as *mut i32).offset(4isize)) = CAB_SIDE;
            f.n += 1;
        }
    } else if strcmp(c.type_, c"shelf-end".as_ptr().cast_mut()) == 0 {
        f.n = 12;
        {
            let mut i: i32 = 0;
            while i <= 10 {
                {
                    (*(&raw mut f.pt as *mut V).offset((i + 1) as isize)) = v(
                        (-w) + c.width * cos(((i as f64) * 3.141592653589793f64) / 20.0f64),
                        (-d) + c.depth * sin(((i as f64) * 3.141592653589793f64) / 20.0f64),
                    );
                    (*(&raw mut f.edge as *mut i32).offset((i + 1) as isize)) =
                        if i == 10 { CAB_SIDE } else { CAB_FRONT };
                }
                i += 1;
            }
        }
    } else if counter {
        let mut bowls: [Basin; 2] = [zeroed::<Basin>(); 2];
        if cabinet_basins(c, &raw mut bowls as *mut Basin) != 0
            && ((*(&raw mut bowls as *mut Basin).offset(0isize)).apron as i32) != 0
        {
            let r: f64 = (*(&raw mut bowls as *mut Basin).offset(0isize)).w * 0.5f64;
            let y: f64 = d - (*(&raw mut bowls as *mut Basin).offset(0isize)).d;
            f = Footprint {
                pt: {
                    let mut values = [zeroed::<V>(); 16];
                    values[0] = V { x: -w, y: -d };
                    values[1] = V { x: w, y: -d };
                    values[2] = V { x: w, y: d };
                    values[3] = V { x: r, y: d };
                    values[4] = V { x: r, y: y };
                    values[5] = V { x: -r, y: y };
                    values[6] = V { x: -r, y: d };
                    values[7] = V { x: -w, y: d };
                    values
                },
                edge: {
                    let mut values = [0; 16];
                    values[0] = CAB_BACK;
                    values[1] = CAB_SIDE;
                    values[2] = CAB_FRONT;
                    values[3] = CAB_CUT;
                    values[4] = CAB_CUT;
                    values[5] = CAB_CUT;
                    values[6] = CAB_FRONT;
                    values[7] = CAB_SIDE;
                    values
                },
                n: 8,
            };
        }
    }
    {
        let mut i: i32 = 0;
        while i < f.n {
            (*(&raw mut f.pt as *mut V).offset(i as isize)) = cabinet_xy(
                c,
                (*(&raw mut f.pt as *mut V).offset(i as isize)).x,
                (*(&raw mut f.pt as *mut V).offset(i as isize)).y,
            );
            i += 1;
        }
    }
    if cross(c.u, c.d) < 0.0f64 {
        let mut copy0: Footprint = f;
        {
            let mut i: i32 = 0;
            while i < f.n {
                {
                    (*(&raw mut f.pt as *mut V).offset(i as isize)) =
                        *(&raw mut copy0.pt as *mut V).offset((f.n - 1 - i) as isize);
                    (*(&raw mut f.edge as *mut i32).offset(i as isize)) = *(&raw mut copy0.edge
                        as *mut i32)
                        .offset(((2 * f.n - 2 - i) % f.n) as isize);
                }
                i += 1;
            }
        }
    }
    return f;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Contact {
    pub left: f64,
    pub right: f64,
    pub back: f64,
    pub front: f64,
    pub owner: *mut Json,
    pub wall: bool,
    pub align: bool,
}
unsafe fn extent(c: Cabinet, pts: *mut V, n: i32) -> Contact {
    let mut b: Contact = Contact {
        left: f64::INFINITY,
        right: -(1e+300f64 as f32) as f64,
        back: f64::INFINITY,
        front: -(1e+300f64 as f32) as f64,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let pt0: V = sub(*pts.offset(i as isize), c.center);
                let x: f64 = dot(pt0, c.u);
                let y: f64 = dot(pt0, c.d);
                b.left = fmin(x, b.left);
                b.right = fmax(x, b.right);
                b.back = fmin(y, b.back);
                b.front = fmax(y, b.front);
            }
            i += 1;
        }
    }
    return b;
}

unsafe fn tier_matches(a: Cabinet, b: Cabinet) -> bool {
    return fmin(a.z + a.height + a.thick, b.z + b.height + b.thick) - fmax(a.z, b.z) > 1.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn is_appliance(item: *mut Json) -> bool {
    return _strnicmp(
        text(item, c"category".as_ptr().cast_mut()),
        c"Appliances".as_ptr().cast_mut(),
        10usize,
    ) == 0;
}

#[no_mangle]
pub unsafe extern "C" fn kitchen_item(o: *mut Json) -> bool {
    if !cabinet_type(o).is_null() {
        return true;
    }
    let item: *mut Json = item_by_id(text(o, c"catalogId".as_ptr().cast_mut()));
    return (is_appliance(item) as i32) != 0
        && get(item, c"special".as_ptr().cast_mut()).is_null()
        && get(item, c"mount".as_ptr().cast_mut()).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn drag_kitchen_item(
    draft: *mut Json,
    mut delta: V,
    ctrl: bool,
    shift: bool,
) -> bool {
    if !ctrl && (option(app.prefs, c"gridSnaps".as_ptr().cast_mut(), true) as i32) != 0 {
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
        delta = v(round(delta.x / grid) * grid, round(delta.y / grid) * grid);
    }
    setxy(draft, add(xy(draft), delta));
    return (ctrl as i32) != 0
        || (shift as i32) != 0
        || (cabinet_fit(
            plan(),
            draft,
            xy(draft),
            clamp(10.0f64 / fmax(tool_zoom(), 0.05f64), 2.0f64, 8.0f64),
            false,
        ) as i32)
            != 0;
}

unsafe fn is_fridge(o: *mut Json) -> bool {
    return (strstr(
        text(o, c"catalogId".as_ptr().cast_mut()),
        c"fridge".as_ptr().cast_mut(),
    ) != (null_mut::<c_void>() as *mut i8));
}

unsafe fn contacts(p: *mut Json, c: Cabinet, result: *mut *mut Contact) -> i32 {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let items: *mut Contact = (resize(
        null_mut::<c_void>(),
        (((count(objects) as usize) + (count(walls) as usize) + 1usize) * size_of::<Contact>()),
    ) as *mut Contact);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if o == c.owner
                    || ((*id(o) as i32) != 0 && strcmp(id(o), id(c.owner)) == 0)
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(c.owner, c"levelId".as_ptr().cast_mut()),
                    )
                    || ((*id(c.owner) as i32) != 0
                        && (is(o, c"id".as_ptr().cast_mut(), id(c.owner)) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((is_fridge(c.owner) as i32) != 0
                    && (is(
                        o,
                        c"catalogId".as_ptr().cast_mut(),
                        c"cab-fridge".as_ptr().cast_mut(),
                    ) as i32)
                        != 0)
                    || (strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0
                        && (is_fridge(o) as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: Cabinet = cabinet(p, o);
                if !tier_matches(c, b) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut fp: Footprint = cabinet_outline(b, false);
                (*items.offset(n as isize)) = extent(c, &raw mut fp.pt as *mut V, fp.n);
                (*items.offset(n as isize)).owner = o;
                (*items.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize))
                .align = !b.kind.is_null() && fabs(cross(c.u, b.u)) < 0.01f64;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(
                    w,
                    c"levelId".as_ptr().cast_mut(),
                    text(c.owner, c"levelId".as_ptr().cast_mut()),
                ) || (is(
                    w,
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
                let mut q: [V; 4] = [zeroed::<V>(); 4];
                outline(walls, w, &raw mut q as *mut V);
                (*items.offset(n as isize)) = extent(c, &raw mut q as *mut V, 4);
                (*items.offset(n as isize)).owner = w;
                (*items.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize))
                .wall = true;
            }
            i += 1;
        }
    }
    (*result) = items;
    return n;
}

unsafe fn band(c: Cabinet, b: Contact) -> bool {
    return fmin(c.depth * 0.5f64, b.front) - fmax((-c.depth) * 0.5f64, b.back) > 1.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn exposed_ends(p: *mut Json, c: Cabinet) -> CabinetEnds {
    let mut ends: CabinetEnds = CabinetEnds {
        left: true,
        right: true,
    };
    let mut list: *mut Contact = null_mut::<Contact>();
    let n: i32 = contacts(p, c, &raw mut list);
    let half: f64 = c.width * 0.5f64;
    let fill: bool = (option(cfg(p), c"autoFillers".as_ptr().cast_mut(), true) as i32) != 0
        && (filler_box(c) as i32) != 0;
    {
        let mut i: i32 = 0;
        'cycle1: while (i < n && ((ends.left as i32) != 0 || (ends.right as i32) != 0)) {
            {
                let b: Contact = *list.offset(i as isize);
                if !band(c, b) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let l: f64 = (-half) - b.right;
                let r: f64 = b.left - half;
                if fmin(fabs(l), fabs(r)) > 3.001f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(l) <= 0.3f64 {
                    ends.left = false;
                }
                if fabs(r) <= 0.3f64 {
                    ends.right = false;
                }
                if !fill {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut across: f64 = 0.0f64;
                let mut along: f64 = 0.0f64;
                if !b.wall {
                    let other: Cabinet = cabinet(p, b.owner);
                    if !filler_box(other)
                        || (other.wall as i32) != (c.wall as i32)
                        || fabs(other.z - c.z) > 0.1f64
                        || fabs(other.height - c.height) > 0.1f64
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    along = dot(c.d, other.d);
                    across = dot(c.u, other.d);
                    if fabs(along) >= 0.0001f64
                        && (along < 0.9999f64 || fabs(b.front - c.depth * 0.5f64) > 0.5f64)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                }
                if (l > 0.3f64
                    && l <= 3.001f64
                    && ((b.wall as i32) != 0 || along > 0.9999f64 || across > 0.0f64))
                {
                    ends.left = false;
                }
                if (r > 0.3f64
                    && r <= 3.001f64
                    && ((b.wall as i32) != 0 || along > 0.9999f64 || across < 0.0f64))
                {
                    ends.right = false;
                }
            }
            i += 1;
        }
    }
    free(list as *mut c_void);
    return ends;
}

unsafe fn overlaps(c: Cabinet, b: *mut Contact, n: i32, dx: f64) -> bool {
    {
        let mut i: i32 = 0;
        while i < n {
            if (band(c, *b.offset(i as isize)) as i32) != 0
                && fmin(c.width * 0.5f64 + dx, (*b.offset(i as isize)).right)
                    - fmax((-c.width) * 0.5f64 + dx, (*b.offset(i as isize)).left)
                    > 0.25f64
            {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn rounded_point(pos: V) -> V {
    return v(
        round(pos.x * 1000.0f64) / 1000.0f64,
        round(pos.y * 1000.0f64) / 1000.0f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_fit(
    p: *mut Json,
    o: *mut Json,
    cursor: V,
    tolerance: f64,
    adjust_width: bool,
) -> bool {
    let mut c: Cabinet = cabinet(p, o);
    let mut blocks: *mut Contact = null_mut::<Contact>();
    let n: i32 = contacts(p, c, &raw mut blocks);
    let mut seat: f64 = f64::INFINITY;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let b: Contact = *blocks.offset(i as isize);
                if !b.wall
                    || fmin(c.width * 0.5f64, b.right) - fmax((-c.width) * 0.5f64, b.left) <= 1.0f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let shift: f64 = b.front + c.depth * 0.5f64;
                if fabs(shift) <= tolerance && fabs(shift) < fabs(seat) {
                    seat = shift;
                }
            }
            i += 1;
        }
    }
    if (fpclassify(2, 1, -1i32, -2i32, 0, seat as f64) <= 0) {
        c.center = add(c.center, mul(c.d, seat));
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    (*blocks.offset(i as isize)).front -= seat;
                    (*blocks.offset(i as isize)).back -= seat;
                }
                i += 1;
            }
        }
    }
    let inside0: bool = overlaps(c, blocks, n, 0.0f64);
    let limit: f64 = tolerance
        + (if (inside0 as i32) != 0 {
            c.width
        } else {
            0.0f64
        });
    let mut dx: f64 = 0.0f64;
    let mut dy: f64 = 0.0f64;
    let mut clear: bool = !inside0;
    let mut along_side: bool = false;
    {
        let mut i: i32 = 0;
        'cycle3: while i < n {
            {
                let b: Contact = *blocks.offset(i as isize);
                if !band(c, b) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut shift: [f64; 2] = [b.left - c.width * 0.5f64, b.right + c.width * 0.5f64];
                {
                    let mut k: i32 = 0;
                    'cycle4: while k < 2 {
                        {
                            let x: f64 = *(&raw mut shift as *mut f64).offset(k as isize);
                            if fabs(x) > limit
                                || ((along_side as i32) != 0 && fabs(x) >= fabs(dx))
                                || (overlaps(c, blocks, n, x) as i32) != 0
                            {
                                {
                                    k += 1;
                                    continue 'cycle4;
                                }
                            }
                            dx = x;
                            along_side = true;
                            clear = true;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !clear && (adjust_width as i32) != 0 && !c.kind.is_null() {
        let mut lo: f64 = -(1e+300f64 as f32) as f64;
        let mut hi: f64 = f64::INFINITY;
        let x: f64 = dot(sub(cursor, c.center), c.u);
        {
            let mut i: i32 = 0;
            'cycle5: while i < n {
                {
                    let b: Contact = *blocks.offset(i as isize);
                    if !band(c, b) {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                    if b.right <= x + 1e-06f64 {
                        lo = fmax(lo, b.right);
                    } else if b.left >= x - 1e-06f64 {
                        hi = fmin(hi, b.left);
                    } else {
                        lo = {
                            let value = 0.0f64;
                            hi = value;
                            value
                        };
                        break 'cycle5;
                    }
                }
                i += 1;
            }
        }
        if (fpclassify(2, 1, -1i32, -2i32, 0, (lo + hi) as f64) <= 0) {
            let step: f64 = clamp(
                number(cfg(p), c"resizeIncrement".as_ptr().cast_mut(), 3.0f64),
                0.0625f64,
                120.0f64,
            );
            let width: f64 = fmin(
                c.width,
                if (c.filler as i32) != 0 {
                    (hi - lo)
                } else {
                    (floor(((hi - lo) + 1e-06f64) / step) * step)
                },
            );
            if width
                >= (if (c.filler as i32) != 0 {
                    0.25f64
                } else {
                    fmax(
                        0.25f64,
                        number(cfg(p), c"minWidth".as_ptr().cast_mut(), 9.0f64),
                    )
                })
            {
                dx = if width < c.width {
                    (if x - lo <= hi - x {
                        (lo + width * 0.5f64)
                    } else {
                        (hi - width * 0.5f64)
                    })
                } else {
                    clamp(0.0f64, lo + width * 0.5f64, hi - width * 0.5f64)
                };
                c.width = width;
                clear = !overlaps(c, blocks, n, dx);
                if clear {
                    setnum(o, c"width".as_ptr().cast_mut(), width);
                }
            }
        }
    }
    let mut aligned: bool = false;
    {
        let mut i: i32 = 0;
        'cycle6: while i < n {
            {
                let b: Contact = *blocks.offset(i as isize);
                if !b.wall && !b.align {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let l: f64 = dx - c.width * 0.5f64;
                let r: f64 = dx + c.width * 0.5f64;
                if ((if (b.wall as i32) != 0 {
                    ((fmin(r, b.right) - fmax(l, b.left) <= 1.0f64) as i32)
                } else {
                    ((fabs(b.left - r) > 0.05f64 && fabs(b.right - l) > 0.05f64) as i32)
                }) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                let mut options: [f64; 2] = [
                    if (b.wall as i32) != 0 {
                        (b.front + c.depth * 0.5f64)
                    } else {
                        (b.back + c.depth * 0.5f64)
                    },
                    b.front - c.depth * 0.5f64,
                ];
                {
                    let mut k: i32 = 0;
                    'cycle7: while (k < (if (b.wall as i32) != 0 { 1 } else { 2 })) {
                        {
                            if fabs(*(&raw mut options as *mut f64).offset(k as isize)) > tolerance
                                || ((aligned as i32) != 0
                                    && fabs(*(&raw mut options as *mut f64).offset(k as isize))
                                        >= fabs(dy))
                            {
                                {
                                    k += 1;
                                    continue 'cycle7;
                                }
                            }
                            dy = *(&raw mut options as *mut f64).offset(k as isize);
                            aligned = true;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(blocks as *mut c_void);
    if clear {
        setxy(o, rounded_point(cabinet_xy(c, dx, dy)));
    }
    return clear;
}

#[no_mangle]
pub unsafe extern "C" fn blind_widths(p: *mut Json, c: Cabinet) -> V {
    let mut widths: V = zeroed::<V>();
    if !option(cfg(p), c"autoBlind".as_ptr().cast_mut(), true)
        || c.kind.is_null()
        || (c.island as i32) != 0
        || (c.filler as i32) != 0
        || strcmp(c.type_, c"oven".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
    {
        return widths;
    }
    let list: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let half: f64 = c.width * 0.5f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let o: *mut Json = at(list, i);
                if o == c.owner
                    || ((*id(o) as i32) != 0 && strcmp(id(o), id(c.owner)) == 0)
                    || !is(
                        o,
                        c"levelId".as_ptr().cast_mut(),
                        text(c.owner, c"levelId".as_ptr().cast_mut()),
                    )
                    || cabinet_type(o).is_null()
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: Cabinet = cabinet(p, o);
                if (c.wall as i32) != (b.wall as i32)
                    || !tier_matches(c, b)
                    || fabs(dot(c.u, b.u)) > 0.01f64
                    || (b.island as i32) != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut fp: Footprint = cabinet_outline(b, false);
                let k: Contact = extent(c, &raw mut fp.pt as *mut V, fp.n);
                let gap: f64 = k.back - c.depth * 0.5f64;
                if gap < (-0.25f64)
                    || gap > 3.01f64
                    || fmin(half, k.right) - fmax(-half, k.left) < 1.0f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if k.left <= (-half) + 0.5f64 {
                    widths.x = fmax(widths.x, k.right + half);
                } else if k.right >= half - 0.5f64 {
                    widths.y = fmax(widths.y, half - k.left);
                }
            }
            i += 1;
        }
    }
    widths.x = clamp(widths.x, 0.0f64, c.width);
    widths.y = clamp(widths.y, 0.0f64, c.width - widths.x);
    return widths;
}

unsafe fn preview_at(item: *mut Json, cursor: V, w: *mut Json, ok: *mut bool) -> *mut Json {
    let o: *mut Json = node(OBJECT);
    setstr(o, c"levelId".as_ptr().cast_mut(), level_id());
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(item));
    if !get(item, c"defaultProps".as_ptr().cast_mut()).is_null() {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(item, c"defaultProps".as_ptr().cast_mut())),
        );
    }
    unset(
        get(o, c"props".as_ptr().cast_mut()),
        c"_place".as_ptr().cast_mut(),
    );
    cabinet_size(plan(), o);
    if !get(app.tool_options, c"width".as_ptr().cast_mut()).is_null() {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            clamp(
                num(app.tool_options, c"width".as_ptr().cast_mut()),
                0.25f64,
                600.0f64,
            ),
        );
    }
    let island: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"cab-island".as_ptr().cast_mut(),
    );
    let free0: bool = keydown(17);
    let mut angle: f64 = app.placement_angle;
    let mut q: V = cursor;
    if !w.is_null() && !island && !free0 {
        let mut normal: V = perp(unit(vec(w)));
        let on: V = closest(
            cursor,
            pt(w, c"a".as_ptr().cast_mut()),
            pt(w, c"b".as_ptr().cast_mut()),
        );
        if dot(normal, sub(cursor, on)) < 0.0f64 {
            normal = mul(normal, -1i32 as f64);
        }
        let d: f64 = fabs(cos(angle)) * num(o, c"depth".as_ptr().cast_mut())
            + fabs(sin(angle)) * num(o, c"width".as_ptr().cast_mut());
        q = add(
            on,
            mul(
                normal,
                (num(w, c"thickness".as_ptr().cast_mut()) + d) * 0.5f64,
            ),
        );
        angle += atan2(-normal.x, normal.y);
    } else if !free0 {
        q = v(round(q.x), round(q.y));
    }
    setxy(o, q);
    setnum(o, c"rotation".as_ptr().cast_mut(), angle);
    let tol: f64 = clamp(12.0f64 / fmax(0.05f64, tool_zoom()), 3.0f64, 10.0f64);
    (*ok) = (free0 as i32) != 0 || (cabinet_fit(plan(), o, cursor, tol, true) as i32) != 0;
    if (*ok as i32) != 0
        && ((is(
            o,
            c"catalogId".as_ptr().cast_mut(),
            c"cab-corner-base".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"cab-wall-corner".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"cab-end-base".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"cab-shelf-end".as_ptr().cast_mut(),
            ) as i32)
                != 0)
    {
        let c: Cabinet = cabinet(plan(), o);
        let mut blocks: *mut Contact = null_mut::<Contact>();
        let n: i32 = contacts(plan(), c, &raw mut blocks);
        let corner: bool =
            (strstr(c.type_, c"corner".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut i8));
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                {
                    if !band(c, *blocks.offset(i as isize))
                        || (corner as i32) != ((*blocks.offset(i as isize)).wall as i32)
                    {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (fabs((*blocks.offset(i as isize)).left - c.width * 0.5f64) < 0.5f64) {
                        setbool(o, c"mirrored".as_ptr().cast_mut(), true);
                        break 'cycle1;
                    }
                }
                i += 1;
            }
        }
        free(blocks as *mut c_void);
    }
    return o;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_preview(item: *mut Json, cursor: V, ok: *mut bool) -> *mut Json {
    (*ok) = false;
    if cabinet_type(item).is_null() {
        return null_mut::<Json>();
    }
    let w: *mut Json = nearest_wall(
        cursor,
        fmax(
            num(item, c"depth".as_ptr().cast_mut()) * 0.5f64 + 6.0f64,
            if app.view == PLAN_VIEW {
                (14.0f64 / fmax(tool_zoom(), 0.05f64))
            } else {
                8.0f64
            },
        ),
        null_mut::<Json>(),
    );
    let o: *mut Json = preview_at(item, cursor, w, ok);
    let wall: bool = is(
        item,
        c"id".as_ptr().cast_mut(),
        c"cab-wall".as_ptr().cast_mut(),
    );
    if w.is_null()
        || (!wall
            && !is(
                item,
                c"id".as_ptr().cast_mut(),
                c"cab-base".as_ptr().cast_mut(),
            ))
        || !get(app.tool_options, c"width".as_ptr().cast_mut()).is_null()
        || (keydown(17) as i32) != 0
    {
        return o;
    }
    let walls: *mut Json = get(plan(), c"walls".as_ptr().cast_mut());
    let u: V = unit(vec(w));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let other: *mut Json = at(walls, i);
                if w == other
                    || !here(other)
                    || (is(
                        other,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || fabs(dot(u, unit(vec(other)))) > 0.02f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if dist(
                    cursor,
                    closest(
                        cursor,
                        pt(other, c"a".as_ptr().cast_mut()),
                        pt(other, c"b".as_ptr().cast_mut()),
                    ),
                ) > ((if (wall as i32) != 0 { 16 } else { 23 }) as f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut fits: bool = false;
                let corner: *mut Json = preview_at(
                    item_by_id(if (wall as i32) != 0 {
                        c"cab-wall-corner".as_ptr().cast_mut()
                    } else {
                        c"cab-corner-base".as_ptr().cast_mut()
                    }),
                    cursor,
                    w,
                    &raw mut fits,
                );
                if fits {
                    let c: Cabinet = cabinet(plan(), corner);
                    let mut pts: [V; 4] = [zeroed::<V>(); 4];
                    outline(walls, other, &raw mut pts as *mut V);
                    let edge: Contact = extent(c, &raw mut pts as *mut V, 4);
                    if fabs(edge.left - c.width * 0.5f64) < 0.5f64
                        || fabs(edge.right + c.width * 0.5f64) < 0.5f64
                    {
                        drop(o);
                        (*ok) = true;
                        return corner;
                    }
                }
                drop(corner);
            }
            i += 1;
        }
    }
    return o;
}

unsafe fn migrate_cabinet_settings(p: *mut Json) {
    let options: *mut Json = cfg(p);
    if options.is_null() {
        return;
    }
    if (*options).kind != OBJECT {
        unset(settings(p), c"cabinets".as_ptr().cast_mut());
        return;
    }
    let mut families: [*mut i8; 3] = [
        c"base".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
        c"tall".as_ptr().cast_mut(),
    ];
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct CabinetsRecord615 {
        pub key: *mut i8,
        pub families: u32,
    }
    let mut legacy: [CabinetsRecord615; 8] = [
        CabinetsRecord615 {
            key: c"doorStyle".as_ptr().cast_mut(),
            families: 7u32,
        },
        CabinetsRecord615 {
            key: c"hardware".as_ptr().cast_mut(),
            families: 7u32,
        },
        CabinetsRecord615 {
            key: c"mat".as_ptr().cast_mut(),
            families: 7u32,
        },
        CabinetsRecord615 {
            key: c"toeKick".as_ptr().cast_mut(),
            families: 5u32,
        },
        CabinetsRecord615 {
            key: c"crown".as_ptr().cast_mut(),
            families: 6u32,
        },
        CabinetsRecord615 {
            key: c"backsplash".as_ptr().cast_mut(),
            families: 1u32,
        },
        CabinetsRecord615 {
            key: c"counterThickness".as_ptr().cast_mut(),
            families: 1u32,
        },
        CabinetsRecord615 {
            key: c"overhang".as_ptr().cast_mut(),
            families: 1u32,
        },
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let family: *mut Json = get(
                    options,
                    *(&raw mut families as *mut *mut i8).offset(i as isize),
                );
                if !family.is_null() && (*family).kind != OBJECT {
                    unset(
                        options,
                        *(&raw mut families as *mut *mut i8).offset(i as isize),
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle2: while (j
            < ((size_of::<[CabinetsRecord615; 8]>() / size_of::<CabinetsRecord615>()) as i32))
        {
            {
                let key: *mut i8 =
                    (*(&raw mut legacy as *mut CabinetsRecord615).offset(j as isize)).key;
                let value: *mut Json = get(options, key);
                if value.is_null() {
                    {
                        j += 1;
                        continue 'cycle2;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32))
                    {
                        {
                            if (((*(&raw mut legacy as *mut CabinetsRecord615).offset(j as isize))
                                .families
                                & (1u32 << i))
                                == 0)
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let family: *mut Json = ensure(
                                options,
                                *(&raw mut families as *mut *mut i8).offset(i as isize),
                                OBJECT,
                            );
                            if strcmp(key, c"mat".as_ptr().cast_mut()) == 0
                                && (*value).kind == OBJECT
                            {
                                let combined: *mut Json = copy(value);
                                merge_fields(combined, get(family, key));
                                put(family, key, combined);
                            } else if get(family, key).is_null() && (*value).kind != NIL {
                                put(family, key, copy(value));
                            }
                        }
                        i += 1;
                    }
                }
                unset(options, key);
            }
            j += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_cabinets(p: *mut Json) {
    migrate_cabinet_settings(p);
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if cabinet_type(o).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
                if flag(props, c"_place".as_ptr().cast_mut()) {
                    unset(props, c"_place".as_ptr().cast_mut());
                    cabinet_fit(p, o, xy(o), 4.0f64, true);
                }
                let face: *mut Json = get(props, c"face".as_ptr().cast_mut());
                if !face.is_null() && (*face).kind != ARRAY {
                    unset(props, c"face".as_ptr().cast_mut());
                }
            }
            i += 1;
        }
    }
    let mut groups: [*mut i8; 2] = [
        c"countertops".as_ptr().cast_mut(),
        c"backsplashes".as_ptr().cast_mut(),
    ];
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                let a: *mut Json = get(p, *(&raw mut groups as *mut *mut i8).offset(k as isize));
                {
                    let mut i: i32 = count(a) - 1;
                    while i >= 0 {
                        {
                            let o: *mut Json = at(a, i);
                            if find_id(
                                get(p, c"levels".as_ptr().cast_mut()),
                                text(o, c"levelId".as_ptr().cast_mut()),
                            )
                            .is_null()
                                || (k == 0 && count(get(o, c"pts".as_ptr().cast_mut())) < 3)
                            {
                                remove_at(a, i);
                            }
                        }
                        i -= 1;
                    }
                }
            }
            k += 1;
        }
    }
}

unsafe fn doors_for(p: *mut Json, c: Cabinet, width: f64) -> i32 {
    let n: i32 = clamp(num(c.props, c"doors".as_ptr().cast_mut()), 0.0f64, 2.0f64) as i32;
    return if n != 0 {
        n
    } else {
        (if width - 1.5f64
            <= number(cfg(p), c"autoDoorThreshold".as_ptr().cast_mut(), 24.0f64) + 1e-06f64
        {
            1
        } else {
            2
        })
    };
}

unsafe fn drawers(c: Cabinet) -> i32 {
    let initial: i32 = if strcmp(c.type_, c"drawer".as_ptr().cast_mut()) == 0 {
        3
    } else {
        (if strcmp(c.type_, c"base".as_ptr().cast_mut()) == 0
            || (c.island as i32) != 0
            || strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        {
            1
        } else {
            0
        })
    };
    return clamp(
        round(number(
            c.props,
            c"drawers".as_ptr().cast_mut(),
            initial as f64,
        )),
        0.0f64,
        4.0f64,
    ) as i32;
}

unsafe fn add_row(rows: *mut Json, type_: *mut i8, h: f64, n: i32) {
    let r: *mut Json = push(rows, node(OBJECT));
    setstr(r, c"type".as_ptr().cast_mut(), type_);
    if h > 0.0f64 {
        setnum(r, c"h".as_ptr().cast_mut(), h);
    }
    if n > 1 {
        setnum(r, c"n".as_ptr().cast_mut(), n as f64);
    }
}

unsafe fn editable_front(c: Cabinet) -> bool {
    static mut kinds: [*mut i8; 11] = unsafe {
        [
            c"base".as_ptr().cast_mut(),
            c"drawer".as_ptr().cast_mut(),
            c"sink".as_ptr().cast_mut(),
            c"wall".as_ptr().cast_mut(),
            c"wall-glass".as_ptr().cast_mut(),
            c"pantry".as_ptr().cast_mut(),
            c"linen".as_ptr().cast_mut(),
            c"vanity".as_ptr().cast_mut(),
            c"vanity-double".as_ptr().cast_mut(),
            c"island".as_ptr().cast_mut(),
            c"oven".as_ptr().cast_mut(),
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 11]>() / size_of::<*mut i8>()) as i32)) {
            if strcmp(
                c.type_,
                *(&raw mut kinds as *mut *mut i8).offset(i as isize),
            ) == 0
            {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn drawer_stack(rows: *mut Json, mut n: i32, height: f64) {
    n = if n > 0 { n } else { 1 };
    let top: f64 = fmin(6.5f64, height / (n as f64));
    let rest: f64 = height - top;
    if n == 2 {
        add_row(rows, c"drawer".as_ptr().cast_mut(), height * 0.5f64, 1);
    }
    if n == 3 || n == 4 {
        add_row(rows, c"drawer".as_ptr().cast_mut(), top, 1);
        if n == 3 {
            add_row(
                rows,
                c"drawer".as_ptr().cast_mut(),
                fmin(11.0f64, rest * 0.5f64),
                1,
            );
        } else {
            add_row(rows, c"drawer".as_ptr().cast_mut(), rest * 0.28f64, 1);
            add_row(rows, c"drawer".as_ptr().cast_mut(), rest * 0.33f64, 1);
        }
    }
    add_row(rows, c"drawer".as_ptr().cast_mut(), 0.0f64, 1);
}

unsafe fn default_rows(p: *mut Json, c: Cabinet, w: f64, type_: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let h: f64 = c.height - c.toe;
    if c.filler {
        add_row(rows, c"blank".as_ptr().cast_mut(), 0.0f64, 1);
        return rows;
    }
    if strcmp(type_, c"drawer".as_ptr().cast_mut()) == 0 {
        drawer_stack(
            rows,
            if strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0 || (c.island as i32) != 0
            {
                3
            } else {
                drawers(c)
            },
            h,
        );
        return rows;
    }
    if strcmp(type_, c"wall-open".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"shelf-end".as_ptr().cast_mut()) == 0
        || (!(strcmp(type_, c"oven".as_ptr().cast_mut()) == 0)
            && !is(
                c.props,
                c"sink".as_ptr().cast_mut(),
                c"farmhouse".as_ptr().cast_mut(),
            )
            && strcmp(
                str(cabinet_setting(
                    p,
                    c.owner,
                    c"doorStyle".as_ptr().cast_mut(),
                )),
                c"open".as_ptr().cast_mut(),
            ) == 0)
    {
        return rows;
    }
    if strcmp(type_, c"pantry".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"linen".as_ptr().cast_mut()) == 0
    {
        let linen: bool = strcmp(type_, c"linen".as_ptr().cast_mut()) == 0;
        add_row(
            rows,
            c"door".as_ptr().cast_mut(),
            if (linen as i32) != 0 {
                (h - fmin(h * 0.4f64, 30.0f64) - 6.0f64)
            } else {
                (h - round(h * 0.56f64))
            },
            1,
        );
        if linen {
            add_row(rows, c"drawer".as_ptr().cast_mut(), 6.0f64, 1);
        }
    } else if strcmp(type_, c"oven".as_ptr().cast_mut()) == 0 {
        let drawer: f64 = fmin(10.0f64, h * 0.12f64);
        let oven: f64 = clamp((h - drawer - 12.0f64) / 2.0f64, 12.0f64, 28.5f64);
        if h - drawer - 2.0f64 * oven > 4.0f64 {
            add_row(
                rows,
                c"door".as_ptr().cast_mut(),
                h - drawer - 2.0f64 * oven,
                1,
            );
        }
        add_row(rows, c"appliance".as_ptr().cast_mut(), oven, 1);
        add_row(rows, c"appliance".as_ptr().cast_mut(), oven, 1);
        add_row(rows, c"drawer".as_ptr().cast_mut(), 0.0f64, 1);
        return rows;
    } else if strcmp(type_, c"sink".as_ptr().cast_mut()) == 0 || (c.vanity as i32) != 0 {
        if !is(
            c.props,
            c"sink".as_ptr().cast_mut(),
            c"farmhouse".as_ptr().cast_mut(),
        ) {
            add_row(
                rows,
                c"false-drawer".as_ptr().cast_mut(),
                fmin(6.0f64, h / 3.0f64),
                1,
            );
        }
    } else if strcmp(type_, c"base".as_ptr().cast_mut()) == 0
        || strcmp(type_, c"corner".as_ptr().cast_mut()) == 0
        || (c.island as i32) != 0
    {
        let n: i32 = drawers(c);
        if n == 1 {
            add_row(
                rows,
                c"drawer".as_ptr().cast_mut(),
                fmin(6.0f64, h / 3.0f64),
                if w >= 30.0f64 && doors_for(p, c, w) == 2 {
                    2
                } else {
                    1
                },
            );
        } else if n > 1 {
            if (h - 6.5f64 * (n as f64) < 12.0f64) {
                drawer_stack(rows, n, h);
                return rows;
            }
            {
                let mut i: i32 = 0;
                while i < n {
                    add_row(rows, c"drawer".as_ptr().cast_mut(), 6.5f64, 1);
                    i += 1;
                }
            }
        }
    }
    add_row(rows, c"door".as_ptr().cast_mut(), 0.0f64, 1);
    return rows;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Fronts {
    pub plan: *mut Json,
    pub c: Cabinet,
    pub items: *mut CabinetFace,
    pub n: i32,
    pub cap: i32,
    pub door: *mut i8,
    pub drawer: *mut i8,
}
unsafe fn face_item(
    f: *mut Fronts,
    kind: *mut i8,
    a: V,
    b: V,
    bottom: f64,
    top: f64,
    row: i32,
    left: bool,
    mut style: *mut i8,
) {
    if (*f).n >= (*f).cap || dist(a, b) < 0.01f64 || top <= bottom + 0.01f64 {
        return;
    }
    let drawer: bool = strcmp(kind, c"drawer".as_ptr().cast_mut()) == 0
        || strcmp(kind, c"false-drawer".as_ptr().cast_mut()) == 0;
    if style.is_null() || (*style) == 0 || strcmp(style, c"open".as_ptr().cast_mut()) == 0 {
        style = if (drawer as i32) != 0 {
            (*f).drawer
        } else {
            (*f).door
        };
    }
    (*(*f).items.offset({
        let place = &raw mut (*f).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = CabinetFace {
        kind: kind,
        style: style,
        a: a,
        b: b,
        bottom: bottom,
        top: top,
        row: row,
        left: left,
        low_pull: ((*f).c.wall as i32) != 0 || bottom > 40.0f64,
        ..zeroed()
    };
}

unsafe fn row_heights(rows: *mut Json, span: f64, h: *mut f64) -> i32 {
    let n: i32 = fmin(count(rows) as f64, 32.0f64) as i32;
    if n <= 0 {
        return 0;
    }
    let mut fixed: f64 = 0.0f64;
    let mut flexible: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*h.offset(i as isize)) = clamp(
                    num(at(rows, i), c"h".as_ptr().cast_mut()),
                    0.0f64,
                    10000.0f64,
                );
                if i == n - 1 && flexible == 0 {
                    (*h.offset(i as isize)) = 0.0f64;
                }
                if (*h.offset(i as isize)) != 0.0 {
                    fixed += *h.offset(i as isize);
                } else {
                    flexible += 1;
                }
            }
            i += 1;
        }
    }
    let minimum: f64 = fmin(1.0f64, span / (n as f64));
    let fit: f64 = if fixed > 0.0f64 {
        clamp((span - minimum * (flexible as f64)) / fixed, 0.0f64, 1.0f64)
    } else {
        1.0f64
    };
    let remaining: f64 = (span - fixed * fit) / (flexible as f64);
    {
        let mut i: i32 = 0;
        while i < n {
            (*h.offset(i as isize)) = if (*h.offset(i as isize)) != 0.0 {
                ((*h.offset(i as isize)) * fit)
            } else {
                remaining
            };
            i += 1;
        }
    }
    return n;
}

// A 600 inch island can have 17 sections, each with two top drawers.

unsafe fn face_cells(c: Cabinet, r: *mut Json) -> i32 {
    return clamp(
        round(number(r, c"n".as_ptr().cast_mut(), 1.0f64)),
        1.0f64,
        (if (c.island as i32) != 0 { 36 } else { 6 }) as f64,
    ) as i32;
}

unsafe fn face_rows(f: *mut Fronts, rows: *mut Json, a: V, b: V, bottom: f64, mut top: f64) {
    let mut h: [f64; 32] = [0.0; 32];
    let n: i32 = row_heights(rows, top - bottom, &raw mut h as *mut f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let row: *mut Json = at(rows, i);
                let key: *mut i8 = text(row, c"type".as_ptr().cast_mut());
                let style: *mut i8 = text(row, c"style".as_ptr().cast_mut());
                let cells: i32 = face_cells((*f).c, row);
                let low: f64 = top - (*(&raw mut h as *mut f64).offset(i as isize));
                let step: V = mul(sub(b, a), 1.0f64 / (cells as f64));
                {
                    let mut j: i32 = 0;
                    while j < cells {
                        {
                            let x: V = add(a, mul(step, j as f64));
                            let y: V = add(x, step);
                            let auto0: bool = strcmp(key, c"door".as_ptr().cast_mut()) == 0;
                            let two: bool = strcmp(key, c"double-door".as_ptr().cast_mut()) == 0
                                || ((auto0 as i32) != 0
                                    && doors_for((*f).plan, (*f).c, length(step)) == 2);
                            if two {
                                let mid: V = mul(add(x, y), 0.5f64);
                                face_item(
                                    f,
                                    c"door".as_ptr().cast_mut(),
                                    x,
                                    mid,
                                    low,
                                    top,
                                    i,
                                    true,
                                    style,
                                );
                                face_item(
                                    f,
                                    c"door".as_ptr().cast_mut(),
                                    mid,
                                    y,
                                    low,
                                    top,
                                    i,
                                    false,
                                    style,
                                );
                            } else {
                                let left: bool = strcmp(key, c"door-left".as_ptr().cast_mut()) == 0
                                    || ((auto0 as i32) != 0
                                        && (if cells > 1 && (j == 0 || j == cells - 1) {
                                            ((j == 0) as i32)
                                        } else {
                                            (is(
                                                if !get(row, c"hinge".as_ptr().cast_mut()).is_null()
                                                {
                                                    row
                                                } else {
                                                    (*f).c.props
                                                },
                                                c"hinge".as_ptr().cast_mut(),
                                                c"left".as_ptr().cast_mut(),
                                            ) as i32)
                                        }) != 0);
                                let kind: *mut i8 = if (auto0 as i32) != 0
                                    || strcmp(key, c"door-left".as_ptr().cast_mut()) == 0
                                    || strcmp(key, c"door-right".as_ptr().cast_mut()) == 0
                                {
                                    c"door".as_ptr().cast_mut()
                                } else {
                                    (if strcmp(key, c"drawer".as_ptr().cast_mut()) == 0 {
                                        c"drawer".as_ptr().cast_mut()
                                    } else {
                                        (if strcmp(key, c"false-drawer".as_ptr().cast_mut()) == 0 {
                                            c"false-drawer".as_ptr().cast_mut()
                                        } else {
                                            (if strcmp(key, c"opening".as_ptr().cast_mut()) == 0 {
                                                c"opening".as_ptr().cast_mut()
                                            } else {
                                                (if strcmp(key, c"appliance".as_ptr().cast_mut())
                                                    == 0
                                                {
                                                    c"appliance".as_ptr().cast_mut()
                                                } else {
                                                    c"panel".as_ptr().cast_mut()
                                                })
                                            })
                                        })
                                    })
                                };
                                face_item(f, kind, x, y, low, top, i, left, style);
                            }
                        }
                        j += 1;
                    }
                }
                top = low;
            }
            i += 1;
        }
    }
}

unsafe fn face_span(f: *mut Fronts, start: f64, end: f64, kind: *mut i8) {
    let c: Cabinet = (*f).c;
    if end <= start + 0.1f64 {
        return;
    }
    let rows: *mut Json = default_rows((*f).plan, c, end - start, kind);
    face_rows(
        f,
        rows,
        cabinet_xy(c, start, c.depth * 0.5f64),
        cabinet_xy(c, end, c.depth * 0.5f64),
        c.toe,
        c.height,
    );
    drop(rows);
}

unsafe fn island_modules(f: *mut Fronts, start: f64, end: f64) {
    let n: i32 = clamp(ceil((end - start) / 36.0f64 - 1e-06f64), 1.0f64, 64.0f64) as i32;
    let dx: f64 = (end - start) / (n as f64);
    {
        let mut i: i32 = 0;
        while i < n {
            face_span(
                f,
                start + dx * (i as f64),
                start + dx * ((i + 1) as f64),
                c"base".as_ptr().cast_mut(),
            );
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_faces(
    p: *mut Json,
    c: Cabinet,
    out: *mut CabinetFace,
    cap: i32,
) -> i32 {
    if c.kind.is_null()
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"shelf-end".as_ptr().cast_mut()) == 0
    {
        return 0;
    }
    let door: *mut i8 = str(cabinet_setting(
        p,
        c.owner,
        c"doorStyle".as_ptr().cast_mut(),
    ));
    let mut drawer: *mut i8 = str(cabinet_setting(
        p,
        c.owner,
        c"drawerStyle".as_ptr().cast_mut(),
    ));
    if (*drawer) == 0 || strcmp(drawer, c"open".as_ptr().cast_mut()) == 0 {
        drawer = if strcmp(door, c"open".as_ptr().cast_mut()) == 0
            || strcmp(door, c"glass".as_ptr().cast_mut()) == 0
        {
            c"shaker".as_ptr().cast_mut()
        } else {
            door
        };
    }
    let mut f: Fronts = Fronts {
        plan: p,
        c: c,
        items: out,
        n: 0,
        cap: cap,
        door: door,
        drawer: drawer,
    };
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let mut h: f64 = c.height;
    let mut a: V = cabinet_xy(c, -w, d);
    let mut b: V = cabinet_xy(c, w, d);
    if (strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && !is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        ))
        || strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
    {
        let mut fp: Footprint = cabinet_outline(c, false);
        let mirrored: bool = cross(c.u, c.d) < 0.0f64;
        {
            let mut e: i32 = 0;
            'cycle1: while e < fp.n {
                {
                    let i: i32 = if (mirrored as i32) != 0 {
                        ((2 * fp.n - 2 - e) % fp.n)
                    } else {
                        e
                    };
                    if (*(&raw mut fp.edge as *mut i32).offset(i as isize)) != CAB_FRONT {
                        {
                            e += 1;
                            continue 'cycle1;
                        }
                    }
                    let mut x: V = *(&raw mut fp.pt as *mut V).offset(((i + 1) % fp.n) as isize);
                    let mut y: V = *(&raw mut fp.pt as *mut V).offset(i as isize);
                    let row: i32 = if f.n != 0 { (-1i32) } else { 0 };
                    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
                        let leg: f64 = fmin(24.0f64, fmin(c.width, c.depth) - 6.0f64);
                        let inner: V = cabinet_xy(c, leg - w, leg - d);
                        face_item(
                            &raw mut f,
                            c"door".as_ptr().cast_mut(),
                            x,
                            y,
                            c.toe,
                            h,
                            row,
                            dist(y, inner) < dist(x, inner),
                            null_mut::<i8>(),
                        );
                    } else if !(strcmp(door, c"open".as_ptr().cast_mut()) == 0)
                        && strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
                    {
                        if doors_for(p, c, dist(x, y)) == 2 {
                            let mid: V = mul(add(x, y), 0.5f64);
                            face_item(
                                &raw mut f,
                                c"door".as_ptr().cast_mut(),
                                x,
                                mid,
                                c.toe,
                                h,
                                row,
                                true,
                                null_mut::<i8>(),
                            );
                            face_item(
                                &raw mut f,
                                c"door".as_ptr().cast_mut(),
                                mid,
                                y,
                                c.toe,
                                h,
                                row,
                                false,
                                null_mut::<i8>(),
                            );
                        } else {
                            face_item(
                                &raw mut f,
                                c"door".as_ptr().cast_mut(),
                                x,
                                y,
                                c.toe,
                                h,
                                row,
                                (is(
                                    c.props,
                                    c"hinge".as_ptr().cast_mut(),
                                    c"left".as_ptr().cast_mut(),
                                ) as i32)
                                    != (mirrored as i32),
                                null_mut::<i8>(),
                            );
                        }
                    } else if !(strcmp(door, c"open".as_ptr().cast_mut()) == 0)
                        && dist(x, y) > 0.5f64
                    {
                        let panel: bool = fabs(dot(sub(x, y), c.d)) < 0.01f64;
                        if !panel && fp.n == 4 {
                            if mirrored {
                                y = add(y, mul(unit(sub(x, y)), 0.75f64));
                            } else {
                                x = add(x, mul(unit(sub(y, x)), 0.75f64));
                            }
                        }
                        face_item(
                            &raw mut f,
                            if (panel as i32) != 0 {
                                c"panel".as_ptr().cast_mut()
                            } else {
                                c"door".as_ptr().cast_mut()
                            },
                            x,
                            y,
                            c.toe,
                            h,
                            row,
                            !mirrored,
                            null_mut::<i8>(),
                        );
                    }
                }
                e += 1;
            }
        }
        return f.n;
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
        let leg: f64 = fmin(24.0f64, fmin(c.width, c.depth) - 6.0f64);
        let panel: f64 = clamp(leg, 0.0f64, fmax(0.0f64, c.width - 9.0f64));
        let span: f64 = c.width - panel;
        let split: V = add(a, mul(c.u, panel));
        face_item(
            &raw mut f,
            c"panel".as_ptr().cast_mut(),
            a,
            split,
            c.toe,
            h,
            0,
            false,
            c"slab".as_ptr().cast_mut(),
        );
        let rows: *mut Json = node(ARRAY);
        add_row(
            rows,
            c"drawer".as_ptr().cast_mut(),
            fmin(6.0f64, (h - c.toe) / 3.0f64),
            if span >= 30.0f64 && doors_for(p, c, span) == 2 {
                2
            } else {
                1
            },
        );
        add_row(rows, c"door".as_ptr().cast_mut(), 0.0f64, 1);
        setstr(
            at(rows, 1),
            c"hinge".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        );
        face_rows(&raw mut f, rows, split, b, c.toe, h);
        drop(rows);
        return f.n;
    }
    let custom: *mut Json = (if (editable_front(c) as i32) != 0 {
        get(c.props, c"face".as_ptr().cast_mut())
    } else {
        null_mut::<Json>()
    });
    if ((c.island as i32) != 0 || strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0)
        && count(custom) == 0
        && strcmp(door, c"open".as_ptr().cast_mut()) == 0
    {
    } else if (c.island as i32) != 0 && count(custom) == 0 {
        if (is(
            c.props,
            c"fixture".as_ptr().cast_mut(),
            c"sink".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || (is(
                c.props,
                c"fixture".as_ptr().cast_mut(),
                c"cooktop".as_ptr().cast_mut(),
            ) as i32)
                != 0
        {
            let half: f64 = fmin(18.0f64, w);
            island_modules(&raw mut f, -w, -half);
            face_span(
                &raw mut f,
                -half,
                half,
                if (is(
                    c.props,
                    c"fixture".as_ptr().cast_mut(),
                    c"sink".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"sink".as_ptr().cast_mut()
                } else {
                    c"drawer".as_ptr().cast_mut()
                },
            );
            island_modules(&raw mut f, half, w);
        } else {
            island_modules(&raw mut f, -w, w);
        }
    } else if strcmp(c.type_, c"vanity-double".as_ptr().cast_mut()) == 0 && count(custom) == 0 {
        let bank: f64 = fmin(w, clamp(c.width * 0.22f64, 12.0f64, 18.0f64) * 0.5f64);
        face_span(&raw mut f, -w, -bank, c"vanity".as_ptr().cast_mut());
        face_span(&raw mut f, -bank, bank, c"drawer".as_ptr().cast_mut());
        face_span(&raw mut f, bank, w, c"vanity".as_ptr().cast_mut());
    } else {
        let blind: V = blind_widths(p, c);
        if blind.x > 0.1f64 {
            let x: V = add(a, mul(c.u, blind.x));
            face_item(
                &raw mut f,
                c"panel".as_ptr().cast_mut(),
                a,
                x,
                c.toe,
                h,
                -1i32,
                false,
                c"slab".as_ptr().cast_mut(),
            );
            a = x;
        }
        if blind.y > 0.1f64 {
            let x: V = sub(b, mul(c.u, blind.y));
            face_item(
                &raw mut f,
                c"panel".as_ptr().cast_mut(),
                x,
                b,
                c.toe,
                h,
                -1i32,
                false,
                c"slab".as_ptr().cast_mut(),
            );
            b = x;
        }
        let mut basins: [Basin; 2] = [zeroed::<Basin>(); 2];
        if cabinet_basins(c, &raw mut basins as *mut Basin) != 0
            && ((*(&raw mut basins as *mut Basin).offset(0isize)).apron as i32) != 0
        {
            let half: f64 = (*(&raw mut basins as *mut Basin).offset(0isize)).w * 0.5f64;
            let x: V = cabinet_xy(c, -half, d);
            let y: V = cabinet_xy(c, half, d);
            face_item(
                &raw mut f,
                c"apron".as_ptr().cast_mut(),
                x,
                y,
                h - 9.0f64,
                h,
                -1i32,
                false,
                null_mut::<i8>(),
            );
            face_item(
                &raw mut f,
                c"false-drawer".as_ptr().cast_mut(),
                a,
                x,
                h - 9.0f64,
                h,
                -1i32,
                false,
                null_mut::<i8>(),
            );
            face_item(
                &raw mut f,
                c"false-drawer".as_ptr().cast_mut(),
                y,
                b,
                h - 9.0f64,
                h,
                -1i32,
                false,
                null_mut::<i8>(),
            );
            h -= 9.0f64;
        }
        let mut bottom: f64 = c.toe;
        if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
            let side: f64 = clamp(
                number(c.props, c"panel".as_ptr().cast_mut(), 1.5f64),
                0.5f64,
                fmin(3.0f64, w * 0.5f64),
            );
            bottom = fmax(0.0f64, h - clamp(h - 66.0f64, 12.0f64, 18.0f64));
            a = add(a, mul(c.u, side));
            b = sub(b, mul(c.u, side));
        }
        let rows: *mut Json = if count(custom) != 0 {
            custom
        } else {
            default_rows(p, c, dist(a, b), c.type_)
        };
        face_rows(&raw mut f, rows, a, b, bottom, h);
        if rows != custom {
            drop(rows);
        }
    }
    let sides: *mut Json = get(c.props, c"sides".as_ptr().cast_mut());
    if !sides.is_null() && (editable_front(c) as i32) != 0 {
        let mut keys: [*mut i8; 3] = [
            c"back".as_ptr().cast_mut(),
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
        ];
        let backL: V = cabinet_xy(c, -w, (-d) + c.seat);
        let backR: V = cabinet_xy(c, w, (-d) + c.seat);
        let left: V = cabinet_xy(c, -w, d);
        let right: V = cabinet_xy(c, w, d);
        let mut starts: [V; 3] = [backR, backL, right];
        let mut ends: [V; 3] = [backL, left, backR];
        let front: i32 = f.n;
        let ends_visible: CabinetEnds = exposed_ends(p, c);
        {
            let mut i: i32 = 0;
            'cycle2: while i < 3 {
                {
                    let kind: *mut i8 =
                        text(sides, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                    if strcmp(kind, c"match-front".as_ptr().cast_mut()) == 0 {
                        {
                            let mut j: i32 = 0;
                            while j < front && f.n < cap {
                                {
                                    let mut item: CabinetFace = *out.offset(j as isize);
                                    let step: V = mul(
                                        sub(
                                            *(&raw mut ends as *mut V).offset(i as isize),
                                            *(&raw mut starts as *mut V).offset(i as isize),
                                        ),
                                        1.0f64 / c.width,
                                    );
                                    item.a = add(
                                        *(&raw mut starts as *mut V).offset(i as isize),
                                        mul(step, dot(sub(item.a, left), c.u)),
                                    );
                                    item.b = add(
                                        *(&raw mut starts as *mut V).offset(i as isize),
                                        mul(step, dot(sub(item.b, left), c.u)),
                                    );
                                    (*out.offset({
                                        let place = &raw mut f.n;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    } as isize)) = item;
                                }
                                j += 1;
                            }
                        }
                    } else if strcmp(kind, c"paneled".as_ptr().cast_mut()) == 0
                        || strcmp(kind, c"auto-paneled".as_ptr().cast_mut()) == 0
                    {
                        if strcmp(kind, c"auto-paneled".as_ptr().cast_mut()) == 0
                            && (if i == 0 {
                                (c.island as i32)
                            } else {
                                (if i == 1 {
                                    (ends_visible.left as i32)
                                } else {
                                    (ends_visible.right as i32)
                                })
                            }) == 0
                        {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        face_item(
                            &raw mut f,
                            c"panel".as_ptr().cast_mut(),
                            *(&raw mut starts as *mut V).offset(i as isize),
                            *(&raw mut ends as *mut V).offset(i as isize),
                            c.toe,
                            c.height,
                            -1i32,
                            false,
                            door,
                        );
                    }
                }
                i += 1;
            }
        }
        {
            let mut j: i32 = front;
            while j < f.n {
                (*out.offset(j as isize)).outside = true;
                j += 1;
            }
        }
    }
    return f.n;
}

#[no_mangle]
pub unsafe extern "C" fn all_cabinet_faces(
    p: *mut Json,
    c: Cabinet,
    n: *mut i32,
) -> *mut CabinetFace {
    let face: *mut Json = get(c.props, c"face".as_ptr().cast_mut());
    let rows: i32 = fmin(32.0f64, count(face) as f64) as i32;
    let mut cap: i32 = if (c.island as i32) != 0 {
        (6 * (clamp(ceil(c.width / 36.0f64) + 3.0f64, 4.0f64, 132.0f64) as i32))
    } else {
        16
    };
    if rows != 0 && (editable_front(c) as i32) != 0 {
        cap = 6;
        {
            let mut i: i32 = 0;
            while i < rows {
                cap += 2 * face_cells(c, at(face, i));
                i += 1;
            }
        }
    }
    let sides: *mut Json = get(c.props, c"sides".as_ptr().cast_mut());
    let copies: i32 = 1
        + (is(
            sides,
            c"back".as_ptr().cast_mut(),
            c"match-front".as_ptr().cast_mut(),
        ) as i32)
        + (is(
            sides,
            c"left".as_ptr().cast_mut(),
            c"match-front".as_ptr().cast_mut(),
        ) as i32)
        + (is(
            sides,
            c"right".as_ptr().cast_mut(),
            c"match-front".as_ptr().cast_mut(),
        ) as i32);
    cap = cap * copies + 3;
    let items: *mut CabinetFace = (resize(
        null_mut::<c_void>(),
        ((cap as usize) * size_of::<CabinetFace>()),
    ) as *mut CabinetFace);
    (*n) = cabinet_faces(p, c, items, cap);
    return items;
}

unsafe fn label_num(out: *mut i8, value: f64) {
    snprintf(
        out,
        24usize,
        c"%.12g".as_ptr().cast_mut(),
        round(value * 2.0f64) * 0.5f64,
    );
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_label(p: *mut Json, o: *mut Json, label: *mut i8) {
    let c: Cabinet = cabinet(p, o);
    (*label) = 0 as i8;
    if (*text(o, c"label".as_ptr().cast_mut())) != 0 {
        snprintf(
            label,
            128usize,
            c"%s".as_ptr().cast_mut(),
            text(o, c"label".as_ptr().cast_mut()),
        );
        return;
    }
    if c.kind.is_null()
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
    {
        return;
    }
    let mut width: [i8; 24] = [0; 24];
    let mut depth: [i8; 24] = [0; 24];
    let mut height: [i8; 24] = [0; 24];
    let mut code: [i8; 32] = [0; 32];
    label_num(&raw mut width as *mut i8, c.width);
    label_num(&raw mut depth as *mut i8, c.depth);
    label_num(&raw mut height as *mut i8, c.height);
    let blind: V = blind_widths(p, c);
    let prefix: *mut i8 = if blind.x + blind.y > 0.5f64 {
        c"BC".as_ptr().cast_mut()
    } else {
        c"".as_ptr().cast_mut()
    };
    let mut swing: bool = false;
    let mut suffix: *mut i8 = c"".as_ptr().cast_mut();
    if c.island {
        snprintf(
            label,
            128usize,
            c"ISL%s%s".as_ptr().cast_mut(),
            &raw mut width as *mut i8,
            &raw mut depth as *mut i8,
        );
        return;
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && !is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        )
    {
        snprintf(
            label,
            128usize,
            c"LSB%s".as_ptr().cast_mut(),
            &raw mut width as *mut i8,
        );
        return;
    }
    if c.wall {
        let corner: bool = strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0;
        strcpy(
            &raw mut code as *mut i8,
            if (c.filler as i32) != 0 {
                c"WF".as_ptr().cast_mut()
            } else {
                (if (corner as i32) != 0 {
                    c"DCW".as_ptr().cast_mut()
                } else {
                    (if strcmp(c.type_, c"wall-open".as_ptr().cast_mut()) == 0 {
                        c"OSW".as_ptr().cast_mut()
                    } else {
                        c"W".as_ptr().cast_mut()
                    })
                })
            },
        );
        swing = strcmp(c.type_, c"wall".as_ptr().cast_mut()) == 0
            || strcmp(c.type_, c"wall-glass".as_ptr().cast_mut()) == 0;
        if (fabs(
            c.depth
                - (if (corner as i32) != 0 {
                    c.width
                } else {
                    12.0f64
                }),
        ) < 0.05f64)
        {
            (*(&raw mut depth as *mut i8)) = 0 as i8;
        }
    } else if strcmp(c.family, c"tall".as_ptr().cast_mut()) == 0 {
        strcpy(
            &raw mut code as *mut i8,
            if (c.filler as i32) != 0 {
                c"UF".as_ptr().cast_mut()
            } else {
                (if strcmp(c.type_, c"oven".as_ptr().cast_mut()) == 0 {
                    c"OTC".as_ptr().cast_mut()
                } else {
                    (if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
                        c"RTC".as_ptr().cast_mut()
                    } else {
                        c"U".as_ptr().cast_mut()
                    })
                })
            },
        );
        if fabs(c.depth - 24.0f64) < 0.05f64 {
            (*(&raw mut depth as *mut i8)) = 0 as i8;
        }
    } else {
        let standard_h: bool = (fabs(
            c.height
                - (if (c.vanity as i32) != 0 {
                    32.5f64
                } else {
                    34.5f64
                }),
        ) < 0.05f64);
        if standard_h {
            (*(&raw mut height as *mut i8)) = 0 as i8;
        }
        if ((standard_h as i32) != 0
            && fabs(c.depth - ((if (c.vanity as i32) != 0 { 21 } else { 24 }) as f64)) < 0.05f64)
        {
            (*(&raw mut depth as *mut i8)) = 0 as i8;
        }
        if c.filler {
            strcpy(&raw mut code as *mut i8, c"BF".as_ptr().cast_mut());
        } else if c.vanity {
            strcpy(&raw mut code as *mut i8, c"V".as_ptr().cast_mut());
        } else if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
            strcpy(&raw mut code as *mut i8, c"BCB".as_ptr().cast_mut());
        } else if strcmp(c.type_, c"shelf-end".as_ptr().cast_mut()) == 0
            || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
        {
            strcpy(
                &raw mut code as *mut i8,
                if strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0 {
                    c"EB".as_ptr().cast_mut()
                } else {
                    c"RB".as_ptr().cast_mut()
                },
            );
            suffix = if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                c"L".as_ptr().cast_mut()
            } else {
                c"R".as_ptr().cast_mut()
            };
        } else if strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0 {
            strcpy(&raw mut code as *mut i8, c"SB".as_ptr().cast_mut());
            swing = true;
        } else {
            let custom: *mut Json = get(c.props, c"face".as_ptr().cast_mut());
            let mut bank: i32 = 0;
            {
                let mut i: i32 = 0;
                'cycle1: while i < count(custom) {
                    {
                        let row: *mut Json = at(custom, i);
                        if !is(
                            row,
                            c"type".as_ptr().cast_mut(),
                            c"drawer".as_ptr().cast_mut(),
                        ) {
                            bank = 0;
                            break 'cycle1;
                        }
                        bank += clamp(
                            number(row, c"n".as_ptr().cast_mut(), 1.0f64),
                            1.0f64,
                            6.0f64,
                        ) as i32;
                    }
                    i += 1;
                }
            }
            if count(custom) == 0 && strcmp(c.type_, c"drawer".as_ptr().cast_mut()) == 0 {
                bank = drawers(c);
            }
            if bank > 0 {
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 32]>(),
                    c"%dDB".as_ptr().cast_mut(),
                    bank,
                );
            } else {
                strcpy(&raw mut code as *mut i8, c"B".as_ptr().cast_mut());
                swing = true;
            }
        }
    }
    if swing {
        let mut n: i32 = 0;
        let faces: *mut CabinetFace = all_cabinet_faces(p, c, &raw mut n);
        let mut hinges: u32 = 0u32;
        {
            let mut j: i32 = 0;
            while j < n {
                if strcmp(
                    (*faces.offset(j as isize)).kind,
                    c"door".as_ptr().cast_mut(),
                ) == 0
                    && dot(
                        sub((*faces.offset(j as isize)).b, (*faces.offset(j as isize)).a),
                        c.u,
                    ) > 0.1f64
                {
                    hinges |= (if ((*faces.offset(j as isize)).left as i32) != 0 {
                        1
                    } else {
                        2
                    }) as u32;
                }
                j += 1;
            }
        }
        free(faces as *mut c_void);
        suffix = if hinges == 1u32 {
            c"L".as_ptr().cast_mut()
        } else {
            (if hinges == 2u32 {
                c"R".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            })
        };
        if strcmp(c.type_, c"base".as_ptr().cast_mut()) == 0
            && count(get(c.props, c"face".as_ptr().cast_mut())) == 0
            && drawers(c) == 0
            && (*suffix as i32) != 0
        {
            strcpy(&raw mut code as *mut i8, c"FHB".as_ptr().cast_mut());
        }
    }
    snprintf(
        label,
        128usize,
        c"%s%s%s%s%s%s".as_ptr().cast_mut(),
        prefix,
        &raw mut code as *mut i8,
        &raw mut width as *mut i8,
        if (c.wall as i32) != 0 {
            (&raw mut height as *mut i8)
        } else {
            (&raw mut depth as *mut i8)
        },
        if (c.wall as i32) != 0 {
            (&raw mut depth as *mut i8)
        } else {
            (&raw mut height as *mut i8)
        },
        suffix,
    );
}

static mut common_fields: [Setting; 31] = unsafe {
    [
        Setting {
            page: wide_ptr!("Door and drawer styles"),
            path: c"doorStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Door style"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass|open=Open"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Door and drawer styles"),
            path: c"drawerStyle".as_ptr().cast_mut(),
            label: wide_ptr!("Drawer style"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Door and drawer styles"),
            path: c"hardware".as_ptr().cast_mut(),
            label: wide_ptr!("Hardware"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"bar=Bar pull|knob=Knob|cup=Cup pull|none=None"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Construction"),
            path: c"construction".as_ptr().cast_mut(),
            label: wide_ptr!("Construction"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"framed=Framed|frameless=Frameless".as_ptr().cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Construction"),
            path: c"overlay".as_ptr().cast_mut(),
            label: wide_ptr!("Overlay"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"full=Full|traditional=Traditional|inset=Inset"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Construction"),
            path: c"stile".as_ptr().cast_mut(),
            label: wide_ptr!("Stile width"),
            type_: POSITIVE,
            initial: 1.5f64,
            min: 0.5f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Construction"),
            path: c"reveal".as_ptr().cast_mut(),
            label: wide_ptr!("Reveal"),
            type_: DISTANCE,
            initial: 0.125f64,
            min: 0.0f64,
            max: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Construction"),
            path: c"overlap".as_ptr().cast_mut(),
            label: wide_ptr!("Overlap"),
            type_: DISTANCE,
            initial: 0.5f64,
            min: 0.0f64,
            max: 4.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Toe kick and molding"),
            path: c"toeKick".as_ptr().cast_mut(),
            label: wide_ptr!("Toe kick"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Toe kick and molding"),
            path: c"toeHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Toe kick height"),
            type_: DISTANCE,
            initial: 4.0f64,
            min: 0.0f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Toe kick and molding"),
            path: c"toeDepth".as_ptr().cast_mut(),
            label: wide_ptr!("Toe kick depth"),
            type_: DISTANCE,
            initial: 3.0f64,
            min: 0.0f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Toe kick and molding"),
            path: c"crown".as_ptr().cast_mut(),
            label: wide_ptr!("Crown molding"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Toe kick and molding"),
            path: c"lightRail".as_ptr().cast_mut(),
            label: wide_ptr!("Light rail"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Toe kick and molding"),
            path: c"baseMolding".as_ptr().cast_mut(),
            label: wide_ptr!("Base molding"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"counterThickness".as_ptr().cast_mut(),
            label: wide_ptr!("Thickness"),
            type_: POSITIVE,
            initial: 1.5f64,
            min: 0.25f64,
            max: 24.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"overhang".as_ptr().cast_mut(),
            label: wide_ptr!("Overhang"),
            type_: DISTANCE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"counterEdge".as_ptr().cast_mut(),
            label: wide_ptr!("Edge profile"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"square=Square|eased=Eased|bevel=Beveled|bullnose=Bullnose"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"counterCorner".as_ptr().cast_mut(),
            label: wide_ptr!("Corner treatment"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=Square|clipped=Clipped|rounded=Rounded"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"counterCornerWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Corner width"),
            type_: DISTANCE,
            initial: 2.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"backsplash".as_ptr().cast_mut(),
            label: wide_ptr!("Backsplash"),
            type_: CHOICE,
            initial: 1.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|4in=Standard height|full=Full height"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Countertop"),
            path: c"backsplashHeight".as_ptr().cast_mut(),
            label: wide_ptr!("Backsplash height"),
            type_: POSITIVE,
            initial: 4.0f64,
            min: 0.25f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.box".as_ptr().cast_mut(),
            label: wide_ptr!("Cabinet box"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.door".as_ptr().cast_mut(),
            label: wide_ptr!("Door"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.hardware".as_ptr().cast_mut(),
            label: wide_ptr!("Hardware"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.countertop".as_ptr().cast_mut(),
            label: wide_ptr!("Countertop"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.backsplash".as_ptr().cast_mut(),
            label: wide_ptr!("Backsplash"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.sink".as_ptr().cast_mut(),
            label: wide_ptr!("Sink"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.faucet".as_ptr().cast_mut(),
            label: wide_ptr!("Faucet"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.glass".as_ptr().cast_mut(),
            label: wide_ptr!("Glass"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.appliance".as_ptr().cast_mut(),
            label: wide_ptr!("Appliance"),
            type_: CHOICE,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Materials"),
            path: c"mat.cooktop".as_ptr().cast_mut(),
            label: wide_ptr!("Cooktop"),
            type_: CHOICE,
            ..zeroed()
        },
    ]
};
#[no_mangle]
pub unsafe extern "C" fn set_cabinet_defaults(p: *mut Json, o: *mut Json) -> bool {
    let c: Cabinet = cabinet(p, o);
    if !flag(c.kind, c"standard".as_ptr().cast_mut()) {
        return false;
    }
    let values: *mut Json = ensure(
        ensure(settings(p), c"cabinets".as_ptr().cast_mut(), OBJECT),
        c.defaults,
        OBJECT,
    );
    setnum(values, c"width".as_ptr().cast_mut(), c.width);
    setnum(values, c"height".as_ptr().cast_mut(), c.height);
    setnum(values, c"depth".as_ptr().cast_mut(), c.depth);
    if c.wall {
        setnum(values, c"bottom".as_ptr().cast_mut(), c.z);
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let key: *mut i8 =
                    (*(&raw mut common_fields as *mut Setting).offset(i as isize)).path;
                if strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize) == 0 {
                    let name: *mut i8 = cabinet_material(p, o, key.offset(4isize));
                    if (*name) != 0 {
                        assign_property(values, key, string_value(name));
                    }
                } else {
                    let v0: *mut Json = cabinet_setting(p, o, key);
                    if !v0.is_null() {
                        assign_property(values, key, copy(v0));
                    }
                }
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn general_defaults() {
    let mut f: [Setting; 7] = [
        Setting {
            page: wide_ptr!("Placement"),
            path: c"minWidth".as_ptr().cast_mut(),
            label: wide_ptr!("Minimum cabinet width"),
            type_: POSITIVE,
            initial: 9.0f64,
            min: 0.25f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoDoorThreshold".as_ptr().cast_mut(),
            label: wide_ptr!("Max single door width"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 0.25f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoFillers".as_ptr().cast_mut(),
            label: wide_ptr!("Fill narrow gaps"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"autoBlind".as_ptr().cast_mut(),
            label: wide_ptr!("Automatic blind corners"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"useResizeIncrement".as_ptr().cast_mut(),
            label: wide_ptr!("Resize in steps"),
            type_: CHECK_BOX,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Placement"),
            path: c"resizeIncrement".as_ptr().cast_mut(),
            label: wide_ptr!("Width step"),
            type_: POSITIVE,
            initial: 3.0f64,
            min: 0.0625f64,
            max: 120.0f64,
            ..zeroed()
        },
        Setting {
            page: wide_ptr!("Floor plan"),
            path: c"showClosedFronts".as_ptr().cast_mut(),
            label: wide_ptr!("Show closed fronts"),
            type_: CHECK_BOX,
            ..zeroed()
        },
    ];
    let values: *mut Json = if !cfg(plan()).is_null() {
        copy(cfg(plan()))
    } else {
        node(OBJECT)
    };
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Cabinet Defaults"),
        target: values,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 7]>() / size_of::<Setting>()) as i32),
        defaults: get(specs(), c"general".as_ptr().cast_mut()),
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        put(settings(plan()), c"cabinets".as_ptr().cast_mut(), values);
        changed(true);
    } else {
        drop(values);
    }
}

unsafe fn prepare_options(
    p: *mut Json,
    o: *mut Json,
    family: *mut i8,
    out: *mut Setting,
    paths: *mut [i8; 80],
    mats: *mut Json,
    values: *mut Json,
) {
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let mut f: Setting = *(&raw mut common_fields as *mut Setting).offset(i as isize);
                let key: *mut i8 = f.path;
                let mat: bool = strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize) == 0;
                let val: *mut Json = if (mat as i32) != 0 && !o.is_null() {
                    string_value(cabinet_material(p, o, key.offset(4isize)))
                } else {
                    copy(if !o.is_null() {
                        cabinet_setting(p, o, key)
                    } else {
                        family_value(p, family, key)
                    })
                };
                if mat {
                    f.items = mats;
                }
                snprintf(
                    paths.offset(i as isize) as *mut i8,
                    80usize,
                    c"%s%s".as_ptr().cast_mut(),
                    if !o.is_null() {
                        c"props.".as_ptr().cast_mut()
                    } else {
                        c"".as_ptr().cast_mut()
                    },
                    key,
                );
                f.path = paths.offset(i as isize) as *mut i8;
                if !val.is_null() {
                    assign_property(values, f.path, val);
                }
                (*out.offset(i as isize)) = f;
            }
            i += 1;
        }
    }
}

unsafe fn family_defaults() {
    category_defaults(
        if app.variant == CAB_WALL || app.variant == CAB_WALL_FILLER {
            c"cabinets-wall".as_ptr().cast_mut()
        } else {
            (if app.variant == CAB_TALL || app.variant == CAB_TALL_FILLER {
                c"cabinets-tall".as_ptr().cast_mut()
            } else {
                c"cabinets-base".as_ptr().cast_mut()
            })
        },
    );
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_defaults_for(n: i32) {
    if n < 0 || n > 3 {
        return;
    }
    if n == 0 {
        general_defaults();
        return;
    }
    let family: *mut i8 = if n == 1 {
        c"base".as_ptr().cast_mut()
    } else {
        (if n == 2 {
            c"wall".as_ptr().cast_mut()
        } else {
            c"tall".as_ptr().cast_mut()
        })
    };
    let p: *mut Json = plan();
    let mats: *mut Json = finish_choices(null_mut::<i8>(), null_mut::<i8>());
    let initial: *mut Json = copy(preset(family));
    let draft: *mut Json = node(OBJECT);
    merge_fields(initial, get(cfg(p), family));
    let mut f: [Setting; 35] = {
        let mut values = [zeroed::<Setting>(); 35];
        values[0] = Setting {
            page: wide_ptr!("Size"),
            path: c"width".as_ptr().cast_mut(),
            label: wide_ptr!("Width"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 0.25f64,
            max: 600.0f64,
            ..zeroed()
        };
        values[1] = Setting {
            page: wide_ptr!("Size"),
            path: c"depth".as_ptr().cast_mut(),
            label: wide_ptr!("Depth"),
            type_: POSITIVE,
            initial: 24.0f64,
            min: 1.0f64,
            max: 600.0f64,
            ..zeroed()
        };
        values[2] = Setting {
            page: wide_ptr!("Size"),
            path: c"height".as_ptr().cast_mut(),
            label: wide_ptr!("Height"),
            type_: POSITIVE,
            initial: 34.5f64,
            min: 1.0f64,
            max: 600.0f64,
            ..zeroed()
        };
        values[3] = Setting {
            page: wide_ptr!("Size"),
            path: c"bottom".as_ptr().cast_mut(),
            label: wide_ptr!("Bottom above floor"),
            type_: DISTANCE,
            initial: 54.0f64,
            min: 0.0f64,
            max: 600.0f64,
            ..zeroed()
        };
        values
    };
    let mut paths: [[i8; 80]; 31] = [[0; 80]; 31];
    let start: i32 = if n == 2 { 4 } else { 3 };
    prepare_options(
        p,
        null_mut::<Json>(),
        family,
        (&raw mut f as *mut Setting).offset(start as isize),
        &raw mut paths as *mut [i8; 80],
        mats,
        initial,
    );
    let mut ui: Inspector = Inspector {
        title: if n == 1 {
            wide_ptr!("Base Cabinet Defaults")
        } else {
            (if n == 2 {
                wide_ptr!("Wall Cabinet Defaults")
            } else {
                wide_ptr!("Full Height Cabinet Defaults")
            })
        },
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: (start + ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)),
        defaults: initial,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        merge_fields(
            ensure(
                ensure(settings(p), c"cabinets".as_ptr().cast_mut(), OBJECT),
                family,
                OBJECT,
            ),
            draft,
        );
        changed(true);
    }
    release_finish_choices(mats);
    drop(initial);
    drop(draft);
}

unsafe fn fix_anchor(old: Cabinet, o: *mut Json, changes: *mut Json) {
    if get(changes, c"width".as_ptr().cast_mut()).is_null()
        && get(changes, c"depth".as_ptr().cast_mut()).is_null()
    {
        return;
    }
    let mut items: *mut Contact = null_mut::<Contact>();
    let n: i32 = contacts(plan(), old, &raw mut items);
    let mut edge: f64 = ((if cross(old.u, old.d) < 0.0f64 {
        (-1i32)
    } else {
        1
    }) as f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                if !band(old, *items.offset(i as isize)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if (fabs((*items.offset(i as isize)).right + old.width * 0.5f64) < 0.3f64) {
                    edge = 1.0f64;
                    break 'cycle1;
                }
                if (fabs((*items.offset(i as isize)).left - old.width * 0.5f64) < 0.3f64) {
                    edge = -1i32 as f64;
                }
            }
            i += 1;
        }
    }
    free(items as *mut c_void);
    if strcmp(old.type_, c"corner".as_ptr().cast_mut()) == 0
        || strcmp(old.type_, c"wall-corner".as_ptr().cast_mut()) == 0
        || strcmp(old.type_, c"end".as_ptr().cast_mut()) == 0
        || strcmp(old.type_, c"shelf-end".as_ptr().cast_mut()) == 0
    {
        edge = 1.0f64;
    }
    let center: V = rounded_point(cabinet_xy(
        old,
        (num(o, c"width".as_ptr().cast_mut()) - old.width) * edge * 0.5f64,
        (num(o, c"depth".as_ptr().cast_mut()) - old.depth) * 0.5f64,
    ));
    if get(changes, c"x".as_ptr().cast_mut()).is_null() {
        setnum(o, c"x".as_ptr().cast_mut(), center.x);
    }
    if get(changes, c"y".as_ptr().cast_mut()).is_null() {
        setnum(o, c"y".as_ptr().cast_mut(), center.y);
    }
}

unsafe fn same_value(a: *mut Json, b: *mut Json) -> bool {
    if a.is_null() || b.is_null() || (*a).kind != (*b).kind {
        return false;
    }
    if (*a).kind == NUMBER {
        return fabs((*a).number - (*b).number) < 1e-06f64;
    }
    if (*a).kind == STRING {
        return strcmp(str(a), str(b)) == 0;
    }
    return (*a).kind == J_BOOL && (*a).number == (*b).number;
}

unsafe fn may_fill(k: *mut Json) -> bool {
    return ((is(
        k,
        c"family".as_ptr().cast_mut(),
        c"wall".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"base".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            k,
            c"family".as_ptr().cast_mut(),
            c"tall".as_ptr().cast_mut(),
        ) as i32)
            != 0)
        && !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"corner".as_ptr().cast_mut(),
        )
        && !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"wall-corner".as_ptr().cast_mut(),
        )
        && !is(k, c"type".as_ptr().cast_mut(), c"end".as_ptr().cast_mut())
        && !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"shelf-end".as_ptr().cast_mut(),
        )
        && !is(k, c"type".as_ptr().cast_mut(), c"oven".as_ptr().cast_mut())
        && !is(
            k,
            c"type".as_ptr().cast_mut(),
            c"fridge".as_ptr().cast_mut(),
        )
        && !is(k, c"type".as_ptr().cast_mut(), c"linen".as_ptr().cast_mut());
}

unsafe fn type_choices(c: Cabinet) -> *mut Json {
    let choices: *mut Json = node(ARRAY);
    let types: *mut Json = get(specs(), c"types".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(types) {
            {
                let k: *mut Json = at(types, i);
                if (c.filler as i32) != 0
                    || (is(
                        k,
                        c"type".as_ptr().cast_mut(),
                        c"filler".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if !is(k, c"family".as_ptr().cast_mut(), c.family)
                    && !((c.island as i32) != 0
                        && (is(
                            k,
                            c"family".as_ptr().cast_mut(),
                            c"base".as_ptr().cast_mut(),
                        ) as i32)
                            != 0)
                    && !((c.vanity as i32) != 0
                        && (is(k, c"type".as_ptr().cast_mut(), c"linen".as_ptr().cast_mut())
                            as i32)
                            != 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                setstr(
                    list_row(
                        choices,
                        text(k, c"name".as_ptr().cast_mut()),
                        null_mut::<i8>(),
                    ),
                    c"id".as_ptr().cast_mut(),
                    id(k),
                );
            }
            i += 1;
        }
    }
    return choices;
}

unsafe fn size_choices(
    sizes: *mut Json,
    value: f64,
    initial: *mut Json,
    key: *mut i8,
) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i <= count(sizes) {
            {
                let v0: f64 = if i == count(sizes) {
                    value
                } else {
                    (*at(sizes, i)).number
                };
                let mut name: [i8; 64] = [0; 64];
                let mut id0: [i8; 48] = [0; 48];
                plan_length(&raw mut name as *mut i8, v0, plan());
                snprintf(
                    &raw mut id0 as *mut i8,
                    size_of::<[i8; 48]>(),
                    c"%.10g".as_ptr().cast_mut(),
                    v0,
                );
                if find_id(rows, &raw mut id0 as *mut i8).is_null() {
                    setstr(
                        list_row(rows, &raw mut name as *mut i8, null_mut::<i8>()),
                        c"id".as_ptr().cast_mut(),
                        &raw mut id0 as *mut i8,
                    );
                }
                if i == count(sizes) {
                    setstr(initial, key, &raw mut id0 as *mut i8);
                }
            }
            i += 1;
        }
    }
    return rows;
}

unsafe fn change_type(o: *mut Json, next: *mut Json, keep_size: bool) {
    let old: *mut Json = cabinet_type(o);
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    if old.is_null() || next.is_null() || next == old {
        return;
    }
    let mut defaults: *mut Json = get(old, c"defaultProps".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defaults) {
            {
                let d: *mut Json = at(defaults, i);
                if same_value(d, get(props, (*d).key)) {
                    unset(props, (*d).key);
                }
            }
            i += 1;
        }
    }
    defaults = get(next, c"defaultProps".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(defaults) {
            {
                let d: *mut Json = at(defaults, i);
                if get(props, (*d).key).is_null() {
                    put(props, (*d).key, copy(d));
                }
            }
            i += 1;
        }
    }
    if !is(
        next,
        c"type".as_ptr().cast_mut(),
        text(old, c"type".as_ptr().cast_mut()),
    ) {
        unset(props, c"face".as_ptr().cast_mut());
    }
    setstr(o, c"catalogId".as_ptr().cast_mut(), id(next));
    if keep_size {
        return;
    }
    let widths: *mut Json = get(next, c"widths".as_ptr().cast_mut());
    let corner: bool = (is(
        next,
        c"type".as_ptr().cast_mut(),
        c"corner".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            next,
            c"type".as_ptr().cast_mut(),
            c"wall-corner".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            old,
            c"type".as_ptr().cast_mut(),
            c"corner".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            old,
            c"type".as_ptr().cast_mut(),
            c"wall-corner".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    if ((corner as i32) != 0
        || !is(
            old,
            c"family".as_ptr().cast_mut(),
            text(next, c"family".as_ptr().cast_mut()),
        )
        || count(widths) == 0
        || num(o, c"width".as_ptr().cast_mut()) < (*at(widths, 0)).number
        || num(o, c"width".as_ptr().cast_mut()) > (*at(widths, count(widths) - 1)).number)
    {
        setnum(
            o,
            c"width".as_ptr().cast_mut(),
            num(next, c"width".as_ptr().cast_mut()),
        );
    }
    setnum(
        o,
        c"depth".as_ptr().cast_mut(),
        num(next, c"depth".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"height".as_ptr().cast_mut(),
        num(next, c"height".as_ptr().cast_mut()),
    );
    setnum(
        o,
        c"elevation".as_ptr().cast_mut(),
        num(next, c"elevation".as_ptr().cast_mut()),
    );
}

unsafe fn clear_painted_slot(p: *mut Json, o: *mut Json, slot: *mut i8) {
    let mut name: [i8; 768] = [0; 768];
    let n: i32 = snprintf(
        &raw mut name as *mut i8,
        size_of::<[i8; 768]>(),
        c"%s:%s".as_ptr().cast_mut(),
        id(o),
        slot,
    );
    if (n >= 0 && n < ((size_of::<[i8; 768]>() / size_of::<i8>()) as i32)) {
        unset(
            get(p, c"materials".as_ptr().cast_mut()),
            &raw mut name as *mut i8,
        );
    }
}

unsafe fn set_common_value(p: *mut Json, o: *mut Json, key: *mut i8, value: *mut Json) {
    if value.is_null() {
        return;
    }
    let props: *mut Json = ensure(o, c"props".as_ptr().cast_mut(), OBJECT);
    if strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize) == 0 {
        clear_painted_slot(p, o, key.offset(4isize));
    }
    let mut reset: bool =
        (*value).kind == STRING && strcmp(str(value), c"$default".as_ptr().cast_mut()) == 0;
    if (*value).kind == NUMBER || (*value).kind == J_BOOL {
        unset(props, key);
        reset = same_value(value, cabinet_setting(p, o, key));
    }
    assign_property(
        props,
        key,
        (if (reset as i32) != 0 {
            null_mut::<Json>()
        } else {
            copy(value)
        }),
    );
    if count(get(props, c"mat".as_ptr().cast_mut())) == 0 {
        unset(props, c"mat".as_ptr().cast_mut());
    }
}

unsafe fn copy_cabinet_style(p: *mut Json, src: *mut Json) {
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let style: *mut Json = get(src, c"props".as_ptr().cast_mut());
    let mut keys: [*mut i8; 6] = [
        c"doorStyle".as_ptr().cast_mut(),
        c"drawerStyle".as_ptr().cast_mut(),
        c"hardware".as_ptr().cast_mut(),
        c"mat.door".as_ptr().cast_mut(),
        c"mat.box".as_ptr().cast_mut(),
        c"mat.hardware".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let kind: *mut Json = cabinet_type(o);
                if o == src || kind.is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while (j < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32))
                    {
                        {
                            if j == 0
                                && ((is(
                                    kind,
                                    c"type".as_ptr().cast_mut(),
                                    c"wall-open".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                    || (is(
                                        kind,
                                        c"type".as_ptr().cast_mut(),
                                        c"shelf-end".as_ptr().cast_mut(),
                                    ) as i32)
                                        != 0)
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let value: *mut Json = property(
                                style,
                                *(&raw mut keys as *mut *mut i8).offset(j as isize),
                            );
                            let paint: *mut i8 = if j >= 3 {
                                surface_override(
                                    p,
                                    src,
                                    (*(&raw mut keys as *mut *mut i8).offset(j as isize))
                                        .offset(4isize),
                                )
                            } else {
                                c"".as_ptr().cast_mut()
                            };
                            let setting: *mut Json = if (*paint as i32) != 0 {
                                string_value(paint)
                            } else {
                                (if !value.is_null() {
                                    copy(value)
                                } else {
                                    string_value(c"$default".as_ptr().cast_mut())
                                })
                            };
                            set_common_value(
                                p,
                                o,
                                *(&raw mut keys as *mut *mut i8).offset(j as isize),
                                setting,
                            );
                            drop(setting);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn run_members(p: *mut Json, o: *mut Json) -> *mut Json {
    let mut result: *mut Json = null_mut::<Json>();
    let mut k: Kitchen = counter_runs(
        p,
        find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        ),
    );
    {
        let mut i: i32 = 0;
        'cycle1: while i < k.n && result.is_null() {
            {
                let t: *mut Counter = k.tops.offset(i as isize);
                if cabinet_type((*t).owner).is_null() {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count((*t).members) {
                        if strcmp(str(at((*t).members, j)), id(o)) == 0 {
                            result = copy((*t).members);
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free_kitchen(&raw mut k);
    return result;
}

unsafe fn apply_cabinet_options(p: *mut Json, old: Cabinet, draft: *mut Json) {
    let mut run_keys: [*mut i8; 6] = [
        c"counterThickness".as_ptr().cast_mut(),
        c"counterEdge".as_ptr().cast_mut(),
        c"backsplash".as_ptr().cast_mut(),
        c"backsplashHeight".as_ptr().cast_mut(),
        c"mat.countertop".as_ptr().cast_mut(),
        c"mat.backsplash".as_ptr().cast_mut(),
    ];
    let o: *mut Json = old.owner;
    let props: *mut Json = get(draft, c"props".as_ptr().cast_mut());
    let types: *mut Json = get(specs(), c"types".as_ptr().cast_mut());
    let mut shared: bool = false;
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
            if !property(
                props,
                *(&raw mut run_keys as *mut *mut i8).offset(i as isize),
            )
            .is_null()
            {
                shared = true;
            }
            i += 1;
        }
    }
    let members: *mut Json = (if (shared as i32) != 0 && (old.top as i32) != 0 {
        run_members(p, o)
    } else {
        null_mut::<Json>()
    });
    if !get(draft, c"catalogId".as_ptr().cast_mut()).is_null() {
        change_type(
            o,
            get(types, text(draft, c"catalogId".as_ptr().cast_mut())),
            false,
        );
        unset(draft, c"catalogId".as_ptr().cast_mut());
    }
    if !get(draft, c"_filler".as_ptr().cast_mut()).is_null()
        && (may_fill(cabinet_type(o)) as i32) != 0
    {
        let family: *mut i8 = family_of(cabinet_type(o));
        {
            let mut i: i32 = 0;
            'cycle2: while i < count(types) {
                {
                    let k: *mut Json = at(types, i);
                    if (is(k, c"family".as_ptr().cast_mut(), family) as i32) != 0
                        && (if (flag(draft, c"_filler".as_ptr().cast_mut()) as i32) != 0 {
                            (is(
                                k,
                                c"type".as_ptr().cast_mut(),
                                c"filler".as_ptr().cast_mut(),
                            ) as i32)
                        } else {
                            (flag(k, c"standard".as_ptr().cast_mut()) as i32)
                        }) != 0
                    {
                        change_type(o, k, true);
                        break 'cycle2;
                    }
                }
                i += 1;
            }
        }
    }
    let mut sizes: [*mut i8; 2] = [c"width".as_ptr().cast_mut(), c"height".as_ptr().cast_mut()];
    let mut fields: [*mut i8; 2] = [
        c"_width".as_ptr().cast_mut(),
        c"_height".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 2]>() / size_of::<*mut i8>()) as i32)) {
            {
                if !get(draft, *(&raw mut fields as *mut *mut i8).offset(i as isize)).is_null()
                    && get(draft, *(&raw mut sizes as *mut *mut i8).offset(i as isize)).is_null()
                {
                    let value: f64 = strtod(
                        text(draft, *(&raw mut fields as *mut *mut i8).offset(i as isize)),
                        null_mut::<*mut i8>(),
                    );
                    if value >= 0.25f64 && value <= 600.0f64 {
                        setnum(
                            draft,
                            *(&raw mut sizes as *mut *mut i8).offset(i as isize),
                            value,
                        );
                    }
                }
                unset(draft, *(&raw mut fields as *mut *mut i8).offset(i as isize));
            }
            i += 1;
        }
    }
    if (is(
        cabinet_type(o),
        c"type".as_ptr().cast_mut(),
        c"corner".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !get(props, c"cornerType".as_ptr().cast_mut()).is_null()
        && !is(
            get(o, c"props".as_ptr().cast_mut()),
            c"cornerType".as_ptr().cast_mut(),
            text(props, c"cornerType".as_ptr().cast_mut()),
        )
    {
        let blind: bool = is(
            props,
            c"cornerType".as_ptr().cast_mut(),
            c"blind".as_ptr().cast_mut(),
        );
        if get(draft, c"width".as_ptr().cast_mut()).is_null() {
            setnum(
                draft,
                c"width".as_ptr().cast_mut(),
                if (blind as i32) != 0 {
                    fmax(42.0f64, num(o, c"width".as_ptr().cast_mut()))
                } else {
                    36.0f64
                },
            );
        }
        if get(draft, c"depth".as_ptr().cast_mut()).is_null() {
            setnum(
                draft,
                c"depth".as_ptr().cast_mut(),
                (if (blind as i32) != 0 { 24 } else { 36 }) as f64,
            );
        }
    }
    let uniform: bool = flag(draft, c"uniform".as_ptr().cast_mut());
    let sides: bool = !get(draft, c"uniform".as_ptr().cast_mut()).is_null() && !uniform;
    let all: bool = flag(draft, c"_styleAll".as_ptr().cast_mut());
    unset(draft, c"_styleAll".as_ptr().cast_mut());
    unset(draft, c"uniform".as_ptr().cast_mut());
    unset(draft, c"_filler".as_ptr().cast_mut());
    merge_fields(o, draft);
    let own_props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    if !get(props, c"face".as_ptr().cast_mut()).is_null()
        && count(get(props, c"face".as_ptr().cast_mut())) == 0
    {
        unset(own_props, c"face".as_ptr().cast_mut());
    }
    if !get(props, c"sides".as_ptr().cast_mut()).is_null() {
        let panels: *mut Json = get(own_props, c"sides".as_ptr().cast_mut());
        let mut keys: [*mut i8; 3] = [
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
            c"back".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
                if is(
                    panels,
                    *(&raw mut keys as *mut *mut i8).offset(i as isize),
                    c"default".as_ptr().cast_mut(),
                ) {
                    unset(panels, *(&raw mut keys as *mut *mut i8).offset(i as isize));
                }
                i += 1;
            }
        }
        if count(panels) == 0 {
            unset(own_props, c"sides".as_ptr().cast_mut());
        }
    }
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let key: *mut i8 =
                    (*(&raw mut common_fields as *mut Setting).offset(i as isize)).path;
                set_common_value(p, o, key, property(props, key));
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        'cycle6: while j < count(members) {
            {
                let other: *mut Json =
                    find_id(get(p, c"objects".as_ptr().cast_mut()), str(at(members, j)));
                if other == o || cabinet_type(other).is_null() {
                    {
                        j += 1;
                        continue 'cycle6;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while (i < ((size_of::<[*mut i8; 6]>() / size_of::<*mut i8>()) as i32)) {
                        set_common_value(
                            p,
                            other,
                            *(&raw mut run_keys as *mut *mut i8).offset(i as isize),
                            property(
                                props,
                                *(&raw mut run_keys as *mut *mut i8).offset(i as isize),
                            ),
                        );
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    drop(members);
    if uniform {
        unset(
            get(o, c"props".as_ptr().cast_mut()),
            c"overhangSides".as_ptr().cast_mut(),
        );
    } else if sides {
        let side: *mut Json = ensure(
            ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
            c"overhangSides".as_ptr().cast_mut(),
            OBJECT,
        );
        let mut keys: [*mut i8; 4] = [
            c"left".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
            c"back".as_ptr().cast_mut(),
            c"front".as_ptr().cast_mut(),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                if get(side, *(&raw mut keys as *mut *mut i8).offset(i as isize)).is_null() {
                    setnum(
                        side,
                        *(&raw mut keys as *mut *mut i8).offset(i as isize),
                        cabinet(p, o).overhang,
                    );
                }
                i += 1;
            }
        }
    }
    if all {
        copy_cabinet_style(p, o);
    }
    fix_anchor(old, o, draft);
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_specification(o: *mut Json) -> bool {
    let p: *mut Json = plan();
    if cabinet_type(o).is_null() {
        return false;
    }
    let c: Cabinet = cabinet(p, o);
    let draft: *mut Json = node(OBJECT);
    let initial: *mut Json = copy(o);
    let mats: *mut Json = finish_choices(
        c"Use family default".as_ptr().cast_mut(),
        c"$default".as_ptr().cast_mut(),
    );
    let mut own: [Setting; 22] = [Setting { page: wide_ptr!("General"), path: c"label".as_ptr().cast_mut(), label: wide_ptr!("Label (blank for automatic)"), type_: LABEL, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"width".as_ptr().cast_mut(), label: wide_ptr!("Width"), type_: POSITIVE, initial:  c .width, min: 0.25f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"depth".as_ptr().cast_mut(), label: wide_ptr!("Depth"), type_: POSITIVE, initial:  c .depth, min: 0.25f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"height".as_ptr().cast_mut(), label: wide_ptr!("Height"), type_: POSITIVE, initial:  c .height, min: 0.25f64, max: 600.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"elevation".as_ptr().cast_mut(), label: wide_ptr!("Bottom above floor"), type_: DISTANCE, initial:  c .z, min:   -600i32  as f64 , max: 6000.0f64, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"rotation".as_ptr().cast_mut(), label: wide_ptr!("Rotation in degrees"), type_: DEGREES, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"mirrored".as_ptr().cast_mut(), label: wide_ptr!("Mirror cabinet"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"x".as_ptr().cast_mut(), label: wide_ptr!("Center X"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("General"), path: c"y".as_ptr().cast_mut(), label: wide_ptr!("Center Y"), type_: DISTANCE, ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.doors".as_ptr().cast_mut(), label: wide_ptr!("Doors (0 for automatic)"), type_: INTEGER, initial: 0.0f64, min: 0.0f64, max: 2.0f64, ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.hinge".as_ptr().cast_mut(), label: wide_ptr!("Hinge side"), type_: CHOICE, initial: 1.0f64, min: 0.0f64, max: 0.0f64, options: c"left=Left|right=Right".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.drawers".as_ptr().cast_mut(), label: wide_ptr!("Drawers"), type_: INTEGER, initial:  drawers(c) as f64 , min: 0.0f64, max: 4.0f64, ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.openDoors".as_ptr().cast_mut(), label: wide_ptr!("Open doors"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.openDrawers".as_ptr().cast_mut(), label: wide_ptr!("Open drawers"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.swingAngle".as_ptr().cast_mut(), label: wide_ptr!("Door swing in degrees"), type_: REAL_VALUE, initial: 90.0f64, min: 0.0f64, max: 180.0f64, ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.left".as_ptr().cast_mut(), label: wide_ptr!("Left side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.right".as_ptr().cast_mut(), label: wide_ptr!("Right side"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Front"), path: c"props.sides.back".as_ptr().cast_mut(), label: wide_ptr!("Back"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Face Items"), path: c"_editFace".as_ptr().cast_mut(), label: wide_ptr!("Doors, drawers and sides"), type_: ACTION_FIELD, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"Edit face items...".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Options"), path: c"props.flatSides".as_ptr().cast_mut(), label: wide_ptr!("Flat sides"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Options"), path: c"props.noAutoFillers".as_ptr().cast_mut(), label: wide_ptr!("Disable automatic fillers"), type_: CHECK_BOX, ..zeroed() }, Setting { page: wide_ptr!("Options"), path: c"props.suppressRoomMoldings".as_ptr().cast_mut(), label: wide_ptr!("Stop room molding"), type_: CHECK_BOX, initial:  (! c .wall as i32) as f64 , ..zeroed() }];
    let mut f: [Setting; 77] = [zeroed::<Setting>(); 77];
    let mut n: i32 = ((size_of::<[Setting; 22]>() / size_of::<Setting>()) as i32);
    memcpy(
        (&raw mut f as *mut Setting) as *mut c_void,
        (&raw mut own as *mut Setting) as *mut c_void,
        size_of::<[Setting; 22]>(),
    );
    if strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
    {
        n = 9;
    }
    let types: *mut Json = type_choices(c);
    let widths: *mut Json = size_choices(
        get(c.kind, c"widths".as_ptr().cast_mut()),
        c.width,
        initial,
        c"_width".as_ptr().cast_mut(),
    );
    let heights: *mut Json = size_choices(
        get(c.kind, c"heights".as_ptr().cast_mut()),
        c.height,
        initial,
        c"_height".as_ptr().cast_mut(),
    );
    let mut total: [i8; 64] = [0; 64];
    let mut label: [i8; 128] = [0; 128];
    plan_length(&raw mut total as *mut i8, c.height + c.thick, p);
    let auto_label: *mut Json = copy(o);
    unset(auto_label, c"label".as_ptr().cast_mut());
    cabinet_label(p, auto_label, &raw mut label as *mut i8);
    drop(auto_label);
    if count(types) > 1 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"catalogId".as_ptr().cast_mut(),
            label: wide_ptr!("Cabinet type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: types,
        };
    }
    if may_fill(c.kind) {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_filler".as_ptr().cast_mut(),
            label: wide_ptr!("Filler"),
            type_: CHECK_BOX,
            initial: c.filler as i32 as f64,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Cabinet"),
        path: c"_width".as_ptr().cast_mut(),
        label: wide_ptr!("Standard width"),
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: null_mut::<i8>(),
        items: widths,
    };
    if count(heights) > 1 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_height".as_ptr().cast_mut(),
            label: wide_ptr!("Standard height"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: heights,
        };
    }
    if c.top {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_total".as_ptr().cast_mut(),
            label: wide_ptr!("Height with counter"),
            type_: READ_FIELD,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: &raw mut total as *mut i8,
            ..zeroed()
        };
    }
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Cabinet"),
        path: c"_label".as_ptr().cast_mut(),
        label: wide_ptr!("Automatic label"),
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut label as *mut i8,
        ..zeroed()
    };
    if !(strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0)
    {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Cabinet"),
            path: c"_styleAll".as_ptr().cast_mut(),
            label: wide_ptr!("Apply style and finish to all"),
            type_: CHECK_BOX,
            ..zeroed()
        };
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.cornerType".as_ptr().cast_mut(),
            label: wide_ptr!("Corner type"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"lazy-susan=Lazy Susan|blind=Blind".as_ptr().cast_mut(),
            ..zeroed()
        };
    }
    if c.island {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.fixture".as_ptr().cast_mut(),
            label: wide_ptr!("Fixture"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"none=None|sink=Sink|cooktop=Cooktop".as_ptr().cast_mut(),
            ..zeroed()
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.seating".as_ptr().cast_mut(),
            label: wide_ptr!("Seating overhang"),
            type_: DISTANCE,
            initial: 12.0f64,
            min: 0.0f64,
            max: 120.0f64,
            ..zeroed()
        };
    }
    if strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0 || (c.island as i32) != 0 {
        (*(( &raw mut f  as *mut Setting)).offset({ let place =  &raw mut n ; let old = *place; *place += 1; old } as isize)) = Setting { page: wide_ptr!("Options"), path: c"props.sink".as_ptr().cast_mut(), label: wide_ptr!("Sink"), type_: CHOICE, initial:  (if  ( c .island as i32) != 0  { 2 } else { 1 }) as f64 , min: 0.0f64, max: 0.0f64, options: c"single=Single bowl|double=Double bowl|undermount=Undermount|farmhouse=Farmhouse|none=None".as_ptr().cast_mut(), ..zeroed() };
    }
    if c.vanity {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.vanitySink".as_ptr().cast_mut(),
            label: wide_ptr!("Vanity bowl"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: c"undermount=Undermount|vessel=Vessel|integrated=Integrated|none=None"
                .as_ptr()
                .cast_mut(),
            ..zeroed()
        };
    }
    if (c.vanity as i32) != 0
        || (c.island as i32) != 0
        || strcmp(c.type_, c"sink".as_ptr().cast_mut()) == 0
    {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.faucet".as_ptr().cast_mut(),
            label: wide_ptr!("Include faucet"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
    }
    if strcmp(c.type_, c"wall-microwave".as_ptr().cast_mut()) == 0 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.microwave".as_ptr().cast_mut(),
            label: wide_ptr!("Include microwave"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
    }
    if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Options"),
            path: c"props.panel".as_ptr().cast_mut(),
            label: wide_ptr!("Panel width"),
            type_: POSITIVE,
            initial: 1.5f64,
            min: 0.5f64,
            max: 3.0f64,
            ..zeroed()
        };
    }
    if (c.island as i32) != 0
        || (c.vanity as i32) != 0
        || strcmp(c.family, c"base".as_ptr().cast_mut()) == 0
    {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Overhangs"),
            path: c"props.countertop".as_ptr().cast_mut(),
            label: wide_ptr!("Include countertop"),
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
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.front".as_ptr().cast_mut(),
            label: wide_ptr!("Front"),
            type_: DISTANCE,
            initial: c.overhang,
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
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.back".as_ptr().cast_mut(),
            label: wide_ptr!("Back"),
            type_: DISTANCE,
            initial: c.overhang,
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
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.left".as_ptr().cast_mut(),
            label: wide_ptr!("Left"),
            type_: DISTANCE,
            initial: c.overhang,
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
            page: wide_ptr!("Overhangs"),
            path: c"props.overhangSides.right".as_ptr().cast_mut(),
            label: wide_ptr!("Right"),
            type_: DISTANCE,
            initial: c.overhang,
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
            page: wide_ptr!("Overhangs"),
            path: c"uniform".as_ptr().cast_mut(),
            label: wide_ptr!("Use uniform overhang"),
            type_: CHECK_BOX,
            initial: (get(c.props, c"overhangSides".as_ptr().cast_mut()).is_null() as i32) as f64,
            ..zeroed()
        };
    }
    let mut paths: [[i8; 80]; 31] = [[0; 80]; 31];
    prepare_options(
        p,
        o,
        c.defaults,
        (&raw mut f as *mut Setting).offset(n as isize),
        &raw mut paths as *mut [i8; 80],
        mats,
        initial,
    );
    let mut choices: [[i8; 512]; 31] = [[0; 512]; 31];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32)) {
            {
                let q: *mut Setting = (&raw mut f as *mut Setting).offset((n + i) as isize);
                let key: *mut i8 =
                    (*(&raw mut common_fields as *mut Setting).offset(i as isize)).path;
                if (*q).type_ == CHOICE && !(*q).options.is_null() && (*q).items.is_null() {
                    snprintf(
                        (&raw mut choices as *mut [i8; 512]).offset(i as isize) as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s|$default=Use default".as_ptr().cast_mut(),
                        (*q).options,
                    );
                    (*q).options =
                        (&raw mut choices as *mut [i8; 512]).offset(i as isize) as *mut i8;
                }
                if strcmp(key, c"drawerStyle".as_ptr().cast_mut()) == 0
                    && property(initial, (*q).path).is_null()
                {
                    assign_property(
                        initial,
                        (*q).path,
                        string_value(c"$default".as_ptr().cast_mut()),
                    );
                }
                if c.top {
                    if strcmp(key, c"counterThickness".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Thickness (whole run)");
                    }
                    if strcmp(key, c"counterEdge".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Edge profile (whole run)");
                    }
                    if strcmp(key, c"backsplash".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Backsplash (whole run)");
                    }
                    if strcmp(key, c"backsplashHeight".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Splash height (whole run)");
                    }
                    if strcmp(key, c"mat.countertop".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Countertop (whole run)");
                    }
                    if strcmp(key, c"mat.backsplash".as_ptr().cast_mut()) == 0 {
                        (*q).label = wide_ptr!("Backsplash (whole run)");
                    }
                }
            }
            i += 1;
        }
    }
    n += ((size_of::<[Setting; 31]>() / size_of::<Setting>()) as i32);
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Cabinet Specification"),
        target: draft,
        fields: &raw mut f as *mut Setting,
        count: n,
        defaults: initial,
        context: o as *mut c_void,
        on_edit: cabinet_face_action as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        apply_cabinet_options(p, c, draft);
        changed(true);
    }
    drop(widths);
    drop(heights);
    drop(types);
    drop(draft);
    drop(initial);
    release_finish_choices(mats);
    return true;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FaceBand {
    pub bottom: f64,
    pub top: f64,
    pub width: f64,
    pub cells: i32,
    pub kind: *mut i8,
    pub left: bool,
    pub doors: bool,
}
unsafe fn automatic_bands(faces: *mut CabinetFace, n: i32, bands: *mut FaceBand) -> i32 {
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                let f: CabinetFace = *faces.offset(i as isize);
                if ((f.outside as i32) != 0 || f.row < 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut k: i32 = 0;
                while (k < used
                    && (fabs((*bands.offset(k as isize)).top - f.top) > 0.005f64
                        || fabs((*bands.offset(k as isize)).bottom - f.bottom) > 0.005f64))
                {
                    k += 1;
                }
                if k == used {
                    if used >= 32 {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    (*bands.offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = FaceBand {
                        bottom: f.bottom,
                        top: f.top,
                        kind: f.kind,
                        left: f.left,
                        doors: true,
                        ..zeroed()
                    };
                }
                {
                    let place = &raw mut (*bands.offset(k as isize)).doors;
                    *place = ((*place as i32)
                        & ((strcmp(f.kind, c"door".as_ptr().cast_mut()) == 0) as i32))
                        != 0;
                    *place
                };
                (*bands.offset(k as isize)).width += dist(f.a, f.b);
                (*bands.offset(k as isize)).cells += 1;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 1;
        while i < used {
            {
                let band0: FaceBand = *bands.offset(i as isize);
                let mut k: i32 = i;
                while (k != 0 && (*bands.offset((k - 1) as isize)).top < band0.top) {
                    (*bands.offset(k as isize)) = *bands.offset((k - 1) as isize);
                    k -= 1;
                }
                (*bands.offset(k as isize)) = band0;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle5: while i < n {
            {
                let f: *mut CabinetFace = faces.offset(i as isize);
                if (*f).row < 0 {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle6: while k < used {
                        if (fabs((*bands.offset(k as isize)).top - (*f).top) <= 0.005f64
                            && fabs((*bands.offset(k as isize)).bottom - (*f).bottom) <= 0.005f64)
                        {
                            (*f).row = k;
                            break 'cycle6;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return used;
}

unsafe fn face_layout(p: *mut Json, c: Cabinet, faces: *mut CabinetFace, n: i32) -> *mut Json {
    let custom: *mut Json = get(c.props, c"face".as_ptr().cast_mut());
    if count(custom) != 0 && (*custom).kind == ARRAY {
        return copy(custom);
    }
    let mut bands: [FaceBand; 32] = [zeroed::<FaceBand>(); 32];
    let used: i32 = automatic_bands(faces, n, &raw mut bands as *mut FaceBand);
    let rows: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < used {
            {
                let mut a: FaceBand = *(&raw mut bands as *mut FaceBand).offset(i as isize);
                if cross(c.u, c.d) < 0.0f64
                    && (strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0
                        || (strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
                            && !is(
                                c.props,
                                c"cornerType".as_ptr().cast_mut(),
                                c"blind".as_ptr().cast_mut(),
                            )))
                {
                    a.left = !a.left;
                }
                let h: f64 = if i + 1 < used {
                    (round((a.top - a.bottom) * 16.0f64) / 16.0f64)
                } else {
                    0.0f64
                };
                if a.doors {
                    if a.cells == doors_for(p, c, a.width) {
                        add_row(rows, c"door".as_ptr().cast_mut(), h, 1);
                        if a.cells == 1 {
                            setstr(
                                at(rows, i),
                                c"hinge".as_ptr().cast_mut(),
                                if (a.left as i32) != 0 {
                                    c"left".as_ptr().cast_mut()
                                } else {
                                    c"right".as_ptr().cast_mut()
                                },
                            );
                        }
                    } else if a.cells == 2 {
                        add_row(rows, c"double-door".as_ptr().cast_mut(), h, 1);
                    } else {
                        add_row(rows, c"door".as_ptr().cast_mut(), h, 1);
                        setnum(
                            at(rows, i),
                            c"n".as_ptr().cast_mut(),
                            fmax(1.0f64, round((a.cells as f64) * 0.5f64)),
                        );
                    }
                } else {
                    add_row(
                        rows,
                        if strcmp(a.kind, c"panel".as_ptr().cast_mut()) == 0 {
                            c"blank".as_ptr().cast_mut()
                        } else {
                            a.kind
                        },
                        h,
                        a.cells,
                    );
                }
            }
            i += 1;
        }
    }
    if count(rows) == 0 {
        add_row(rows, c"door".as_ptr().cast_mut(), 0.0f64, 1);
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_rows(p: *mut Json, o: *mut Json) -> *mut Json {
    let c: Cabinet = cabinet(p, o);
    let mut n: i32 = 0;
    let faces: *mut CabinetFace = all_cabinet_faces(p, c, &raw mut n);
    let rows: *mut Json = face_layout(p, c, faces, n);
    free(faces as *mut c_void);
    return rows;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct FaceEditor {
    pub host: *mut c_void,
    pub list: *mut c_void,
    pub layout: DialogLayout,
    pub draft: *mut Json,
    pub rows: *mut Json,
    pub c: Cabinet,
    pub selected: i32,
    pub side: i32,
    pub n: i32,
    pub faces: *mut CabinetFace,
    pub heights: [f64; 32],
    pub span: f64,
    pub filling: bool,
    pub editable: bool,
    pub custom: bool,
}
static mut cabinet_sides: [*mut i8; 4] = unsafe {
    [
        c"front".as_ptr().cast_mut(),
        c"back".as_ptr().cast_mut(),
        c"left".as_ptr().cast_mut(),
        c"right".as_ptr().cast_mut(),
    ]
};
unsafe fn face_door(r: *mut Json) -> bool {
    return (is(r, c"type".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
        || (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"double-door".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"door-left".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"door-right".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

unsafe fn face_option(
    combo: *mut c_void,
    options: *mut i8,
    current: *mut i8,
    label: *mut u16,
) -> bool {
    let mut f: Setting = Setting {
        options: options,
        ..zeroed()
    };
    let mut value: [i8; 512] = [0; 512];
    let mut name: [u16; 256] = [0; 256];
    let mut sel: i32 = -1i32;
    {
        let mut i: i32 = 0;
        while field_choice(
            &raw mut f,
            i,
            &raw mut value as *mut i8,
            size_of::<[i8; 512]>(),
            &raw mut name as *mut u16,
        ) {
            {
                if !combo.is_null() {
                    ((SendMessageW(combo, 323u32, 0u64, (&raw mut name as *mut u16) as i64) as u32)
                        as i32);
                }
                if !current.is_null() && strcmp(&raw mut value as *mut i8, current) == 0 {
                    sel = i;
                    if !label.is_null() {
                        wcscpy(label, &raw mut name as *mut u16);
                    }
                }
            }
            i += 1;
        }
    }
    if !combo.is_null() {
        ((SendMessageW(combo, 334u32, (if sel >= 0 { sel } else { 0 }) as u64, 0i64) as u32)
            as i32);
    }
    return sel >= 0;
}

unsafe fn face_name(r: *mut Json, label: *mut u16) {
    let n: i32 = clamp(
        number(r, c"n".as_ptr().cast_mut(), 1.0f64),
        1.0f64,
        512.0f64,
    ) as i32;
    let mut type_: [u16; 256] = [
        80u16, 97, 110, 101, 108, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    face_option(null_mut::<c_void>(), c"drawer=Drawer|false-drawer=False drawer|door=Door (automatic)|door-left=Left door|door-right=Right door|double-door=Double doors|opening=Opening|blank=Blank panel|appliance=Appliance".as_ptr().cast_mut(), text(r, c"type".as_ptr().cast_mut()),   &raw mut type_  as *mut u16 );
    if n == 2
        && (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"drawer".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        wcscpy(label, wide_ptr!("Double drawer"));
    } else if n == 2
        && (is(
            r,
            c"type".as_ptr().cast_mut(),
            c"false-drawer".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        wcscpy(label, wide_ptr!("False double drawer"));
    } else if n > 1 {
        swprintf(
            label,
            320usize,
            wide_ptr!("%d x %ls"),
            n,
            &raw mut type_ as *mut u16,
        );
    } else if (is(r, c"type".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32) != 0
        && (*text(r, c"hinge".as_ptr().cast_mut()) as i32) != 0
    {
        wcscpy(
            label,
            if (is(r, c"hinge".as_ptr().cast_mut(), c"left".as_ptr().cast_mut()) as i32) != 0 {
                wide_ptr!("Auto left door")
            } else {
                wide_ptr!("Auto right door")
            },
        );
    } else {
        wcscpy(label, &raw mut type_ as *mut u16);
    }
}

unsafe fn face_enable(d: *mut FaceEditor) {
    let k: i32 = (*d).selected;
    let n: i32 = count((*d).rows);
    let can: bool = ((*d).side == 0 && ((*d).editable as i32) != 0 && k >= 0 && k < n && n <= 32);
    let r: *mut Json = at((*d).rows, k);
    let divide: bool = (can as i32) != 0
        && !is(
            r,
            c"type".as_ptr().cast_mut(),
            c"appliance".as_ptr().cast_mut(),
        );
    let cells: f64 = clamp(number(r, c"n".as_ptr().cast_mut(), 1.0f64), 1.0f64, 6.0f64);
    let mut enabled: [bool; 9] = [
        ((can as i32) != 0 && n < 32),
        (can as i32) != 0 && n > 1,
        (can as i32) != 0 && k > 0,
        ((can as i32) != 0 && k + 1 < n),
        ((divide as i32) != 0 && cells < 6.0f64 && (*d).c.width / cells > 3.0f64),
        ((divide as i32) != 0
            && n < 32
            && (*(&raw mut (*d).heights as *mut f64).offset(k as isize)) > 3.0f64),
        (can as i32) != 0 && n > 1,
        can,
        (*d).side == 0 && ((*d).custom as i32) != 0,
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[bool; 9]>() / size_of::<bool>()) as i32)) {
            EnableWindow(
                GetDlgItem((*d).host, 15 + i),
                *(&raw mut enabled as *mut bool).offset(i as isize) as i32,
            );
            i += 1;
        }
    }
    let mut label: [u16; 512] = [
        0u16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0,
    ];
    if can {
        let mut name: [u16; 320] = [0; 320];
        let mut style: [u16; 256] = [
            68u16, 101, 102, 97, 117, 108, 116, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        ];
        face_name(r, &raw mut name as *mut u16);
        face_option(
            null_mut::<c_void>(),
            c"slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass"
                .as_ptr()
                .cast_mut(),
            text(r, c"style".as_ptr().cast_mut()),
            &raw mut style as *mut u16,
        );
        swprintf(
            &raw mut label as *mut u16,
            (((size_of::<[u16; 512]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%ls    /    %ls%ls"),
            &raw mut name as *mut u16,
            &raw mut style as *mut u16,
            if num(r, c"h".as_ptr().cast_mut()) <= 0.0f64 {
                wide_ptr!("    /    Flexible height")
            } else {
                wide_ptr!("")
            },
        );
    }
    SetDlgItemTextW((*d).host, 24, &raw mut label as *mut u16);
    InvalidateRect(GetDlgItem((*d).host, 14), null_mut::<tagRECT>(), 0);
}

unsafe fn face_show(d: *mut FaceEditor) {
    (*d).filling = true;
    let h: *mut c_void = (*d).host;
    (*d).c = cabinet(plan(), (*d).draft);
    (*d).custom = count(get((*d).c.props, c"face".as_ptr().cast_mut())) > 0;
    (*d).editable = editable_front((*d).c);
    (*d).span = (*d).c.height - (*d).c.toe;
    let mut bowls: [Basin; 2] = [zeroed::<Basin>(); 2];
    if cabinet_basins((*d).c, &raw mut bowls as *mut Basin) != 0
        && ((*(&raw mut bowls as *mut Basin).offset(0isize)).apron as i32) != 0
    {
        (*d).span = fmax(0.0f64, (*d).span - 9.0f64);
    }
    free((*d).faces as *mut c_void);
    (*d).faces = all_cabinet_faces(plan(), (*d).c, &raw mut (*d).n);
    drop((*d).rows);
    (*d).rows = face_layout(plan(), (*d).c, (*d).faces, (*d).n);
    let n: i32 = row_heights((*d).rows, (*d).span, &raw mut (*d).heights as *mut f64);
    (*d).selected = clamp((*d).selected as f64, 0.0f64, (n - 1) as f64) as i32;
    let type_: *mut c_void = GetDlgItem(h, 12);
    ((SendMessageW(type_, 331u32, 0u64, 0i64) as u32) as i32);
    face_option(type_, c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), text(get( (*d).c .props, c"sides".as_ptr().cast_mut()),  *(( &raw mut cabinet_sides  as *mut *mut i8)).offset((*d).side as isize) ), null_mut::<u16>());
    EnableWindow(
        type_,
        ((*d).side != 0 && ((*d).editable as i32) != 0) as i32,
    );
    EnableWindow(
        GetDlgItem(h, 27),
        ((*d).side != 0 && ((*d).editable as i32) != 0) as i32,
    );
    let show_rows: bool = (*d).side == 0 && ((*d).editable as i32) != 0;
    EnableWindow((*d).list, show_rows as i32);
    SetDlgItemTextW(
        h,
        13,
        if !(*d).editable {
            wide_ptr!("Layout follows the cabinet type")
        } else {
            (if (*d).side != 0 {
                wide_ptr!("Side finish")
            } else {
                (if ((*d).custom as i32) != 0 {
                    wide_ptr!("Vertical layout (custom)")
                } else {
                    wide_ptr!("Vertical layout (automatic)")
                })
            })
        },
    );
    SendMessageW((*d).list, 11u32, 0u64, 0i64);
    ((SendMessageW((*d).list, 388u32, 0u64, 0i64) as u32) as i32);
    if show_rows {
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let r: *mut Json = at((*d).rows, i);
                    let mut length0: [i8; 64] = [0; 64];
                    plan_length(
                        &raw mut length0 as *mut i8,
                        *(&raw mut (*d).heights as *mut f64).offset(i as isize),
                        plan(),
                    );
                    let mut label: [u16; 520] = [0; 520];
                    let mut name: [u16; 320] = [0; 320];
                    let mut size: [u16; 96] = [0; 96];
                    wide(
                        &raw mut size as *mut u16,
                        ((size_of::<[u16; 96]>() / size_of::<u16>()) as i32),
                        &raw mut length0 as *mut i8,
                    );
                    face_name(r, &raw mut name as *mut u16);
                    swprintf(
                        &raw mut label as *mut u16,
                        (((size_of::<[u16; 520]>() / size_of::<u16>()) as i32) as usize),
                        wide_ptr!("%d.   %ls     %ls%ls"),
                        i + 1,
                        &raw mut name as *mut u16,
                        &raw mut size as *mut u16,
                        if num(r, c"h".as_ptr().cast_mut()) > 0.0f64 {
                            wide_ptr!("")
                        } else {
                            wide_ptr!("   *")
                        },
                    );
                    ((SendMessageW((*d).list, 384u32, 0u64, (&raw mut label as *mut u16) as i64)
                        as u32) as i32);
                }
                i += 1;
            }
        }
    }
    if show_rows {
        ((SendMessageW((*d).list, 390u32, (*d).selected as u64, 0i64) as u32) as i32);
    }
    SendMessageW((*d).list, 11u32, 1u64, 0i64);
    InvalidateRect((*d).list, null_mut::<tagRECT>(), 1);
    SetDlgItemTextW(
        h,
        25,
        if !(*d).editable {
            wide_ptr!(
                "This cabinet follows its shape. Set doors and drawers in Cabinet Specification."
            )
        } else {
            (if count((*d).rows) > 32 {
                wide_ptr!(
                    "This front exceeds 32 rows. Choose Use Automatic to replace this layout."
                )
            } else {
                (if (*d).side != 0 {
                    wide_ptr!("Match front repeats the layout on this side. Auto paneled adds a panel only when the side is exposed.")
                } else {
                    wide_ptr!("Double-click a row or a face to edit it. Rows marked * share the remaining height. Deleting a door leaves an opening.")
                })
            })
        },
    );
    face_enable(d);
    (*d).filling = false;
}

unsafe fn flexible_last(rows: *mut Json, keep: i32) {
    let n: i32 = count(rows);
    if n < 2 {
        return;
    }
    {
        let mut i: i32 = 0;
        while i < count(rows) {
            if num(at(rows, i), c"h".as_ptr().cast_mut()) <= 0.0f64 {
                return;
            }
            i += 1;
        }
    }
    unset(
        at(rows, if keep == n - 1 { (n - 2) } else { (n - 1) }),
        c"h".as_ptr().cast_mut(),
    );
}

unsafe extern "C" fn front_row_controls(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    let r: *mut Json = context as *mut Json;
    let value: *mut Json = if !get(edits, c"type".as_ptr().cast_mut()).is_null() {
        edits
    } else {
        r
    };
    let door: bool = face_door(value);
    let drawer: bool = (is(
        value,
        c"type".as_ptr().cast_mut(),
        c"drawer".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            value,
            c"type".as_ptr().cast_mut(),
            c"false-drawer".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    enable_inspector_field(
        h,
        c"style".as_ptr().cast_mut(),
        (door as i32) != 0 || (drawer as i32) != 0,
    );
    enable_inspector_field(
        h,
        c"hinge".as_ptr().cast_mut(),
        (is(
            value,
            c"type".as_ptr().cast_mut(),
            c"door".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && number(
                edits,
                c"n".as_ptr().cast_mut(),
                number(r, c"n".as_ptr().cast_mut(), 1.0f64),
            ) == 1.0f64,
    );
    if (drawer as i32) != 0
        && (is(
            if !get(edits, c"style".as_ptr().cast_mut()).is_null() {
                edits
            } else {
                r
            },
            c"style".as_ptr().cast_mut(),
            c"glass".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        setstr(
            edits,
            c"style".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        );
        refresh_inspector_field(h, c"style".as_ptr().cast_mut());
    }
}

unsafe fn front_row(d: *mut FaceEditor) -> bool {
    let k: i32 = (*d).selected;
    let r: *mut Json = at((*d).rows, k);
    if r.is_null() {
        return false;
    }
    let mut f: [Setting; 5] = [Setting { page: wide_ptr!("Face item"), path: c"type".as_ptr().cast_mut(), label: wide_ptr!("Item type"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"drawer=Drawer|false-drawer=False drawer|door=Door (automatic)|door-left=Left door|door-right=Right door|double-door=Double doors|opening=Opening|blank=Blank panel|appliance=Appliance".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Face item"), path: c"h".as_ptr().cast_mut(), label: wide_ptr!("Height (0 to fill)"), type_: DISTANCE, initial: 0.0f64, min: 0.0f64, max: fmax(1.0f64, (*d).span), ..zeroed() }, Setting { page: wide_ptr!("Face item"), path: c"n".as_ptr().cast_mut(), label: wide_ptr!("Items across"), type_: INTEGER, initial: 1.0f64, min: 1.0f64, max: fmax(6.0f64,  face_cells((*d).c, r) as f64 ), ..zeroed() }, Setting { page: wide_ptr!("Face item"), path: c"hinge".as_ptr().cast_mut(), label: wide_ptr!("Hinge (single door)"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Automatic|left=Left|right=Right".as_ptr().cast_mut(), ..zeroed() }, Setting { page: wide_ptr!("Face item"), path: c"style".as_ptr().cast_mut(), label: wide_ptr!("Front style"), type_: CHOICE, initial: 0.0f64, min: 0.0f64, max: 0.0f64, options: c"auto=Use cabinet style|slab=Slab|shaker=Shaker|raised=Raised panel|glass=Glass".as_ptr().cast_mut(), ..zeroed() }];
    let mut ui: Inspector = Inspector {
        title: wide_ptr!("Cabinet Face Item"),
        target: r,
        fields: &raw mut f as *mut Setting,
        count: ((size_of::<[Setting; 5]>() / size_of::<Setting>()) as i32),
        owner: (*d).host,
        context: r as *mut c_void,
        on_edit: front_row_controls as *mut c_void,
        ..zeroed()
    };
    let old: f64 = num(r, c"h".as_ptr().cast_mut());
    let stamp: u64 = json_stamp(0u64, (*d).rows);
    if !inspect_settings(&raw mut ui) {
        return false;
    }
    if !is(r, c"type".as_ptr().cast_mut(), c"door".as_ptr().cast_mut())
        || num(r, c"n".as_ptr().cast_mut()) > 1.0f64
        || (is(r, c"hinge".as_ptr().cast_mut(), c"auto".as_ptr().cast_mut()) as i32) != 0
    {
        unset(r, c"hinge".as_ptr().cast_mut());
    }
    if (!face_door(r)
        && !is(
            r,
            c"type".as_ptr().cast_mut(),
            c"drawer".as_ptr().cast_mut(),
        )
        && !is(
            r,
            c"type".as_ptr().cast_mut(),
            c"false-drawer".as_ptr().cast_mut(),
        ))
        || (is(r, c"style".as_ptr().cast_mut(), c"auto".as_ptr().cast_mut()) as i32) != 0
    {
        unset(r, c"style".as_ptr().cast_mut());
    }
    if num(r, c"n".as_ptr().cast_mut()) <= 1.0f64 {
        unset(r, c"n".as_ptr().cast_mut());
    }
    if num(r, c"h".as_ptr().cast_mut()) <= 0.0f64 {
        unset(r, c"h".as_ptr().cast_mut());
    } else if num(r, c"h".as_ptr().cast_mut()) != old {
        flexible_last((*d).rows, k);
    }
    return stamp != json_stamp(0u64, (*d).rows);
}

unsafe fn insert_face_row(rows: *mut Json, at0: i32, item: *mut Json) {
    let n: i32 = count(rows);
    push(rows, item);
    if at0 < n {
        memmove(
            (*rows).child.offset(at0 as isize).offset(1isize) as *mut c_void,
            (*rows).child.offset(at0 as isize) as *mut c_void,
            (((n - at0) as usize) * size_of::<*mut Json>()),
        );
    }
    (*(*rows).child.offset(at0 as isize)) = item;
}

unsafe fn face_action(d: *mut FaceEditor, cmd: i32) {
    if IsWindowEnabled(GetDlgItem((*d).host, cmd)) == 0 {
        return;
    }
    let rows: *mut Json = (*d).rows;
    let props: *mut Json = get((*d).draft, c"props".as_ptr().cast_mut());
    let k: i32 = (*d).selected;
    let n: i32 = count(rows);
    let r: *mut Json = at(rows, k);
    if r.is_null() || (*d).side != 0 || !(*d).editable {
        return;
    }
    'cases1: {
        match cmd {
            15 => {
                let item: *mut Json = node(OBJECT);
                setstr(
                    item,
                    c"type".as_ptr().cast_mut(),
                    c"drawer".as_ptr().cast_mut(),
                );
                setnum(item, c"h".as_ptr().cast_mut(), 6.0f64);
                insert_face_row(rows, k + 1, item);
                flexible_last(rows, -1i32);
                (*d).selected += 1;
                break 'cases1;
            }
            16 => {
                if face_door(r) {
                    setstr(
                        r,
                        c"type".as_ptr().cast_mut(),
                        c"opening".as_ptr().cast_mut(),
                    );
                    unset(r, c"hinge".as_ptr().cast_mut());
                    unset(r, c"style".as_ptr().cast_mut());
                } else {
                    remove_at(rows, k);
                    (*d).selected = if k > 0 { (k - 1) } else { 0 };
                }
            }
            17 | 18 => {
                let dst: i32 = k + (if cmd == 17 { (-1i32) } else { 1 });
                if at(rows, dst).is_null() {
                    return;
                }
                (*(*rows).child.offset(k as isize)) = *(*rows).child.offset(dst as isize);
                (*(*rows).child.offset(dst as isize)) = r;
                (*d).selected = dst;
                break 'cases1;
            }
            19 => {
                setnum(
                    r,
                    c"n".as_ptr().cast_mut(),
                    clamp(
                        number(r, c"n".as_ptr().cast_mut(), 1.0f64) + 1.0f64,
                        2.0f64,
                        6.0f64,
                    ),
                );
                unset(r, c"hinge".as_ptr().cast_mut());
            }
            20 => {
                let item: *mut Json = copy(r);
                let full: f64 = *(&raw mut (*d).heights as *mut f64).offset(k as isize);
                let half: f64 = round(full * 8.0f64) / 16.0f64;
                if num(r, c"h".as_ptr().cast_mut()) > 0.0f64 {
                    setnum(item, c"h".as_ptr().cast_mut(), full - half);
                }
                setnum(r, c"h".as_ptr().cast_mut(), half);
                insert_face_row(rows, k + 1, item);
                break 'cases1;
            }
            21 => {
                let mut i: i32 = 0;
                while i < n {
                    {
                        if i == n - 1 {
                            unset(at(rows, i), c"h".as_ptr().cast_mut());
                        } else {
                            setnum(
                                at(rows, i),
                                c"h".as_ptr().cast_mut(),
                                round(((*d).span * 16.0f64) / (n as f64)) / 16.0f64,
                            );
                        }
                    }
                    i += 1;
                }
            }
            22 => {
                if !front_row(d) {
                    return;
                }
            }
            23 => {
                unset(props, c"face".as_ptr().cast_mut());
                (*d).selected = 0;
                face_show(d);
                return;
            }
            _ => {
                return;
            }
        }
    }
    put(
        ensure((*d).draft, c"props".as_ptr().cast_mut(), OBJECT),
        c"face".as_ptr().cast_mut(),
        rows,
    );
    (*d).rows = null_mut::<Json>();
    face_show(d);
}

unsafe fn face_select(d: *mut FaceEditor, k: i32) {
    if k < 0 || k >= count((*d).rows) || k >= 32 || (*d).side != 0 || !(*d).editable {
        return;
    }
    (*d).selected = k;
    ((SendMessageW((*d).list, 390u32, k as u64, 0i64) as u32) as i32);
    face_enable(d);
}

unsafe fn face_finish(d: *mut FaceEditor) {
    let sel: i32 = (SendMessageW(GetDlgItem((*d).host, 12), 327u32, 0u64, 0i64) as u32) as i32;
    if (*d).side == 0 || !(*d).editable || sel < 0 {
        return;
    }
    let mut f: Setting = Setting { options: c"default=Default|finished=Finished|auto-paneled=Auto paneled|paneled=Paneled|match-front=Match front|none=No panel".as_ptr().cast_mut(), ..zeroed() };
    let mut label: [u16; 256] = [0; 256];
    let mut value: [i8; 512] = [0; 512];
    if !field_choice(
        &raw mut f,
        sel,
        &raw mut value as *mut i8,
        size_of::<[i8; 512]>(),
        &raw mut label as *mut u16,
    ) {
        return;
    }
    let props: *mut Json = ensure((*d).draft, c"props".as_ptr().cast_mut(), OBJECT);
    let sides: *mut Json = ensure(props, c"sides".as_ptr().cast_mut(), OBJECT);
    if sel == 0 {
        unset(
            sides,
            *(&raw mut cabinet_sides as *mut *mut i8).offset((*d).side as isize),
        );
    } else {
        setstr(
            sides,
            *(&raw mut cabinet_sides as *mut *mut i8).offset((*d).side as isize),
            &raw mut value as *mut i8,
        );
    }
    if count(sides) == 0 {
        unset(props, c"sides".as_ptr().cast_mut());
    }
    face_show(d);
}

unsafe fn outline_face(dc: *mut c_void, r: tagRECT, line: u32, fill: u32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    SetDCPenColor(dc, line);
    SetDCBrushColor(dc, fill);
    Rectangle(dc, r.left, r.top, r.right, r.bottom);
}

unsafe fn draw_front(
    d: *mut FaceEditor,
    mut box_: tagRECT,
    dc: *mut c_void,
    click: tagPOINT,
) -> i32 {
    let c: Cabinet = (*d).c;
    let flank: bool = (*d).side >= 2;
    let width: f64 = if (flank as i32) != 0 {
        (c.depth - c.seat)
    } else {
        c.width
    };
    let scale: f64 = fmin(
        (((box_.right - box_.left) as f64) - 24.0f64) / width,
        (((box_.bottom - box_.top) as f64) - 24.0f64) / c.height,
    );
    if (scale <= 0.0f64 || !(fpclassify(2, 1, -1i32, -2i32, 0, scale as f64) <= 0)) {
        return -1i32;
    }
    let x: f64 = (((box_.right + box_.left) as f64) - width * scale) * 0.5f64;
    let y: f64 = (((box_.bottom + box_.top) as f64) + c.height * scale) * 0.5f64;
    let base: tagRECT = tagRECT {
        left: round(x) as i32,
        top: round(y - c.height * scale) as i32,
        right: round(x + width * scale) as i32,
        bottom: round(y) as i32,
    };
    let mut saved: i32 = 0;
    if !dc.is_null() {
        saved = SaveDC(dc);
        theme_fill(dc, &raw mut box_, ui_palette.raised);
        SelectObject(dc, GetStockObject(18));
        SelectObject(dc, GetStockObject(19));
        outline_face(dc, base, ui_palette.muted, ui_palette.field);
        if c.toe > 0.0f64 {
            let mut toe: tagRECT = base;
            toe.top = round(y - c.toe * scale) as i32;
            outline_face(dc, toe, ui_palette.muted, ui_palette.border);
        }
    }
    let start: V = cabinet_xy(
        c,
        if (*d).side == 1 || (*d).side == 3 {
            (c.width * 0.5f64)
        } else {
            ((-c.width) * 0.5f64)
        },
        if (*d).side == 0 || (*d).side == 3 {
            (c.depth * 0.5f64)
        } else {
            ((-c.depth) * 0.5f64 + c.seat)
        },
    );
    let mut u: V = if (flank as i32) != 0 { c.d } else { c.u };
    if (*d).side == 1 || (*d).side == 3 {
        u = mul(u, -1i32 as f64);
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*d).n {
            {
                let f: CabinetFace = *(*d).faces.offset(i as isize);
                if ((f.outside as i32) != (((*d).side != 0) as i32)
                    || dot(unit(sub(f.b, f.a)), u) < 0.999f64)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut r: tagRECT = tagRECT {
                    left: round(x + dot(sub(f.a, start), u) * scale) as i32,
                    top: round(y - f.top * scale) as i32,
                    right: round(x + dot(sub(f.b, start), u) * scale) as i32,
                    bottom: round(y - f.bottom * scale) as i32,
                };
                if dc.is_null() {
                    if PtInRect(&raw mut r, click) != 0 {
                        return f.row;
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pad: i32 = fmax(1.0f64, round(0.2f64 * scale)) as i32;
                if r.right - r.left > 2 * pad + 1 && r.bottom - r.top > 2 * pad + 1 {
                    InflateRect(&raw mut r, -pad, -pad);
                }
                let chosen: bool =
                    (*d).side == 0 && ((*d).editable as i32) != 0 && (*d).selected == f.row;
                let ink: u32 = if (chosen as i32) != 0 {
                    ui_palette.accent
                } else {
                    ui_palette.muted
                };
                let open: bool = strcmp(f.kind, c"opening".as_ptr().cast_mut()) == 0;
                let glass: bool = strcmp(f.style, c"glass".as_ptr().cast_mut()) == 0;
                let mut fill: u32 = if (open as i32) != 0 {
                    ui_palette.field
                } else {
                    (if (glass as i32) != 0 {
                        blend_color(ui_palette.field, ui_palette.accent, 0.2f64)
                    } else {
                        ui_palette.chrome
                    })
                };
                if strcmp(f.kind, c"appliance".as_ptr().cast_mut()) == 0 {
                    fill = ui_palette.border;
                }
                if chosen {
                    fill = blend_color(fill, ui_palette.accent, 0.23f64);
                }
                outline_face(dc, r, ink, fill);
                let cx: i32 = (r.left + r.right) / 2;
                let cy: i32 = (r.top + r.bottom) / 2;
                if !open
                    && (strcmp(f.style, c"shaker".as_ptr().cast_mut()) == 0
                        || strcmp(f.style, c"raised".as_ptr().cast_mut()) == 0
                        || (glass as i32) != 0)
                {
                    let inset: i32 = round(fmin(
                        2.0f64 * scale,
                        0.18f64 * fmin((r.right - r.left) as f64, (r.bottom - r.top) as f64),
                    )) as i32;
                    let mut panel0: tagRECT = r;
                    InflateRect(&raw mut panel0, -inset, -inset);
                    outline_face(dc, panel0, blend_color(fill, ink, 0.5f64), fill);
                }
                SetDCPenColor(dc, ink);
                if strcmp(f.kind, c"door".as_ptr().cast_mut()) == 0 {
                    let hinge: i32 = if (f.left as i32) != 0 {
                        (r.left + 1)
                    } else {
                        (r.right - 2)
                    };
                    let other: i32 = if (f.left as i32) != 0 {
                        (r.right - 2)
                    } else {
                        (r.left + 1)
                    };
                    let mut points: [tagPOINT; 3] = [
                        tagPOINT {
                            x: other,
                            y: r.top + 1,
                        },
                        tagPOINT { x: hinge, y: cy },
                        tagPOINT {
                            x: other,
                            y: r.bottom - 2,
                        },
                    ];
                    Polyline(
                        dc,
                        &raw mut points as *mut tagPOINT,
                        ((size_of::<[tagPOINT; 3]>() / size_of::<tagPOINT>()) as i32),
                    );
                } else if strcmp(f.kind, c"drawer".as_ptr().cast_mut()) == 0 {
                    let reach: i32 =
                        fmin(4.0f64 * scale, ((r.right - r.left) as f64) * 0.2f64) as i32;
                    let mut pull: tagRECT = tagRECT {
                        left: cx - reach,
                        top: cy - 1,
                        right: cx + reach,
                        bottom: cy + 2,
                    };
                    theme_fill(dc, &raw mut pull, ink);
                }
            }
            i += 1;
        }
    }
    if !dc.is_null() {
        RestoreDC(dc, saved);
    }
    return -1i32;
}

unsafe extern "C" fn face_input(
    child: *mut c_void,
    msg: u32,
    wp: u64,
    lp: i64,
    ref_: u64,
    data: u64,
) -> i64 {
    let d: *mut FaceEditor = data as *mut FaceEditor;
    if ref_ == 10u64 && msg == 256u32 && wp == 46u64 {
        face_action(d, 16);
        return 0i64;
    }
    if ref_ == 14u64
        && (*d).side == 0
        && ((*d).editable as i32) != 0
        && (msg == 513u32 || msg == 515u32)
    {
        let mut box_: tagRECT = zeroed::<tagRECT>();
        GetClientRect(child, &raw mut box_);
        let k: i32 = draw_front(
            d,
            box_,
            null_mut::<c_void>(),
            tagPOINT {
                x: ((((lp as u64) & 65535u64) as u16) as i16) as i32,
                y: (((((lp as u64) >> 16) & 65535u64) as u16) as i16) as i32,
            },
        );
        if k >= 0 {
            face_select(d, k);
            SetFocus((*d).list);
            if msg == 515u32 {
                face_action(d, 22);
            }
        }
        return 0i64;
    }
    return DefSubclassProc(child, msg, wp, lp);
}

unsafe extern "C" fn face_proc(h: *mut c_void, msg: u32, wp: u64, lp: i64) -> i64 {
    let mut d: *mut FaceEditor = (GetWindowLongPtrW(
        h,
        ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
    ) as *mut FaceEditor);
    if msg == 272u32 {
        static mut anchors: [DialogAnchor; 15] = unsafe {
            [
                DialogAnchor {
                    id: 10,
                    flags: GROW_Y,
                },
                DialogAnchor {
                    id: 14,
                    flags: GROW_X | GROW_Y,
                },
                DialogAnchor {
                    id: 15,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 16,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 17,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 18,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 19,
                    flags: MOVE_Y,
                },
                DialogAnchor {
                    id: 20,
                    flags: MOVE_Y,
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
        d = lp as *mut FaceEditor;
        (*d).host = h;
        (*d).list = GetDlgItem(h, 10);
        SetWindowLongPtrW(
            h,
            ((0usize + size_of::<i64>() + size_of::<*mut c_void>()) as i32),
            lp,
        );
        init_dialog_layout(
            h,
            &raw mut (*d).layout,
            &raw mut anchors as *mut DialogAnchor,
            ((size_of::<[DialogAnchor; 15]>() / size_of::<DialogAnchor>()) as i32),
        );
        let mut titles: [*mut u16; 4] = [
            wide_ptr!("Front"),
            wide_ptr!("Back"),
            wide_ptr!("Left"),
            wide_ptr!("Right"),
        ];
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut u16; 4]>() / size_of::<*mut u16>()) as i32)) {
                ((SendMessageW(
                    GetDlgItem(h, 11),
                    323u32,
                    0u64,
                    *(&raw mut titles as *mut *mut u16).offset(i as isize) as i64,
                ) as u32) as i32);
                i += 1;
            }
        }
        ((SendMessageW(GetDlgItem(h, 11), 334u32, 0u64, 0i64) as u32) as i32);
        SetWindowSubclass((*d).list, face_input as *mut c_void, 10u64, d as u64);
        SetWindowSubclass(
            GetDlgItem(h, 14),
            face_input as *mut c_void,
            14u64,
            d as u64,
        );
        face_show(d);
        return 1i64;
    }
    if d.is_null() {
        return 0i64;
    }
    if size_dialog(h, &raw mut (*d).layout, msg, wp, lp) {
        return 1i64;
    }
    if msg == 43u32 && wp == 14u64 {
        let item: *mut tagDRAWITEMSTRUCT = lp as *mut tagDRAWITEMSTRUCT;
        draw_front(d, (*item).rcItem, (*item).hDC, zeroed::<tagPOINT>());
        return 1i64;
    }
    if msg != 273u32 || ((*d).filling as i32) != 0 {
        return 0i64;
    }
    let cmd: i32 = ((wp & 65535u64) as u16) as i32;
    let event: i32 = (((wp >> 16) & 65535u64) as u16) as i32;
    if cmd == 1 || cmd == 2 {
        EndDialog(h, cmd as i64);
    } else if cmd == 10 && (event == 1 || event == 2) {
        face_select(
            d,
            (SendMessageW((*d).list, 392u32, 0u64, 0i64) as u32) as i32,
        );
        if event == 2 {
            face_action(d, 22);
        }
    } else if cmd == 11 && event == 1 {
        let i: i32 = (SendMessageW(GetDlgItem(h, 11), 327u32, 0u64, 0i64) as u32) as i32;
        if (i >= 0 && i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
            (*d).side = i;
            face_show(d);
        }
    } else if cmd == 12 && event == 1 {
        face_finish(d);
    } else if cmd >= 15 && cmd <= 23 && event == 0 {
        face_action(d, cmd);
    } else {
        return 0i64;
    }
    return 1i64;
}

unsafe fn edit_faces(owner: *mut c_void, draft: *mut Json) -> bool {
    let mut d: FaceEditor = FaceEditor {
        draft: draft,
        ..zeroed()
    };
    let stamp: u64 = json_stamp(0u64, get(draft, c"props".as_ptr().cast_mut()));
    let ok: bool = native_dialog(
        app.instance,
        (224u16 as u64) as *mut u16,
        owner,
        face_proc as *mut c_void,
        &raw mut d as i64,
    ) == 1i64;
    free(d.faces as *mut c_void);
    drop(d.rows);
    return (ok as i32) != 0 && stamp != json_stamp(0u64, get(draft, c"props".as_ptr().cast_mut()));
}

unsafe fn front_editor(o: *mut Json) {
    if !cabinet_has_fronts(o) || (item_locked(o) as i32) != 0 {
        notice(wide_ptr!("Select an unlocked cabinet with a front first."));
        return;
    }
    let draft: *mut Json = copy(o);
    if edit_faces(app.main, draft) {
        put(
            o,
            c"props".as_ptr().cast_mut(),
            copy(get(draft, c"props".as_ptr().cast_mut())),
        );
        changed(true);
    }
    drop(draft);
}

unsafe extern "C" fn cabinet_face_action(h: *mut c_void, edits: *mut Json, context: *mut c_void) {
    if !flag(edits, c"_editFace".as_ptr().cast_mut()) {
        return;
    }
    let o: *mut Json = context as *mut Json;
    let draft: *mut Json = copy(o);
    if !get(edits, c"catalogId".as_ptr().cast_mut()).is_null() {
        change_type(
            draft,
            get(
                get(specs(), c"types".as_ptr().cast_mut()),
                text(edits, c"catalogId".as_ptr().cast_mut()),
            ),
            false,
        );
    }
    {
        let mut i: i32 = 0;
        while i < count(edits) {
            {
                let v0: *mut Json = at(edits, i);
                if (*(*v0).key as i32) != 95
                    && !(strcmp((*v0).key, c"catalogId".as_ptr().cast_mut()) == 0)
                {
                    assign_property(draft, (*v0).key, copy(v0));
                }
            }
            i += 1;
        }
    }
    if !get(edits, c"_width".as_ptr().cast_mut()).is_null()
        && get(edits, c"width".as_ptr().cast_mut()).is_null()
    {
        setnum(
            draft,
            c"width".as_ptr().cast_mut(),
            strtod(
                text(edits, c"_width".as_ptr().cast_mut()),
                null_mut::<*mut i8>(),
            ),
        );
    }
    if !get(edits, c"_height".as_ptr().cast_mut()).is_null()
        && get(edits, c"height".as_ptr().cast_mut()).is_null()
    {
        setnum(
            draft,
            c"height".as_ptr().cast_mut(),
            strtod(
                text(edits, c"_height".as_ptr().cast_mut()),
                null_mut::<*mut i8>(),
            ),
        );
    }
    let before: *mut Json = copy(get(draft, c"props".as_ptr().cast_mut()));
    if edit_faces(h, draft) {
        let props: *mut Json = get(draft, c"props".as_ptr().cast_mut());
        let face: *mut Json = get(props, c"face".as_ptr().cast_mut());
        let sides: *mut Json = get(props, c"sides".as_ptr().cast_mut());
        if json_stamp(0u64, get(before, c"face".as_ptr().cast_mut())) != json_stamp(0u64, face) {
            put(
                edits,
                c"props.face".as_ptr().cast_mut(),
                if !face.is_null() {
                    copy(face)
                } else {
                    node(ARRAY)
                },
            );
        }
        {
            let mut i: i32 = 1;
            while (i < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                {
                    let side: *mut i8 =
                        *(&raw mut cabinet_sides as *mut *mut i8).offset(i as isize);
                    if !(strcmp(
                        text(get(before, c"sides".as_ptr().cast_mut()), side),
                        text(sides, side),
                    ) == 0)
                    {
                        let mut key: [i8; 32] = [0; 32];
                        snprintf(
                            &raw mut key as *mut i8,
                            size_of::<[i8; 32]>(),
                            c"props.sides.%s".as_ptr().cast_mut(),
                            side,
                        );
                        setstr(
                            edits,
                            &raw mut key as *mut i8,
                            if (*text(sides, side) as i32) != 0 {
                                text(sides, side)
                            } else {
                                c"default".as_ptr().cast_mut()
                            },
                        );
                        refresh_inspector_field(h, &raw mut key as *mut i8);
                    }
                }
                i += 1;
            }
        }
    }
    drop(before);
    drop(draft);
}

unsafe extern "C" fn cabinet_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: *mut Json = *(a as *mut *mut Json);
    let y: *mut Json = *(b as *mut *mut Json);
    let mut l: *mut i8 = text(x, c"code".as_ptr().cast_mut());
    let mut r: *mut i8 = text(y, c"code".as_ptr().cast_mut());
    while (*l as i32) != 0 && (*r as i32) != 0 {
        if ((*l as i32) >= 48 && (*l as i32) <= 57 && (*r as i32) >= 48 && (*r as i32) <= 57) {
            let mut end1: *mut i8 = null_mut::<i8>();
            let mut end2: *mut i8 = null_mut::<i8>();
            let x0: f64 = strtod(l, &raw mut end1);
            let y0: f64 = strtod(r, &raw mut end2);
            if x0 != y0 {
                return if x0 < y0 { (-1i32) } else { 1 };
            }
            l = end1;
            r = end2;
        } else if (*l as i32) != (*r as i32) {
            return ((*l as u8) as i32) - ((*r as u8) as i32);
        } else {
            l = l.add(1);
            r = r.add(1);
        }
    }
    return if (*l as i32) != 0 || (*r as i32) != 0 {
        ((*l as i32) - (*r as i32))
    } else {
        _stricmp(
            text(x, c"type".as_ptr().cast_mut()),
            text(y, c"type".as_ptr().cast_mut()),
        )
    };
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_schedule(p: *mut Json, level: *mut i8) -> *mut Json {
    let rows: *mut Json = node(ARRAY);
    let list: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            {
                let o: *mut Json = at(list, i);
                if cabinet_type(o).is_null()
                    || (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let c: Cabinet = cabinet(p, o);
                let mut label: [i8; 128] = [0; 128];
                let mut size: [i8; 256] = [0; 256];
                let mut width: [i8; 64] = [0; 64];
                let mut height: [i8; 64] = [0; 64];
                let mut depth: [i8; 64] = [0; 64];
                let mut name: [i8; 512] = [0; 512];
                let mut hint: [i8; 512] = [0; 512];
                cabinet_label(p, o, &raw mut label as *mut i8);
                let type_: *mut i8 = text(c.kind, c"typeLabel".as_ptr().cast_mut());
                let mut style: *mut i8 = if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
                    c"Panels".as_ptr().cast_mut()
                } else {
                    (if (c.filler as i32) != 0
                        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
                    {
                        c"".as_ptr().cast_mut()
                    } else {
                        str(cabinet_setting(p, o, c"doorStyle".as_ptr().cast_mut()))
                    })
                };
                let material0: *mut i8 = cabinet_material(
                    p,
                    o,
                    if strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
                        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
                    {
                        c"box".as_ptr().cast_mut()
                    } else {
                        c"door".as_ptr().cast_mut()
                    },
                );
                let mut finish: *mut i8 = text(
                    material_def(app.lib, p, material0),
                    c"name".as_ptr().cast_mut(),
                );
                if (*finish) == 0 {
                    finish = material0;
                }
                let mut door_label: [i8; 96] = [0; 96];
                snprintf(
                    &raw mut door_label as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%s".as_ptr().cast_mut(),
                    if (*style) == 0 {
                        c"-".as_ptr().cast_mut()
                    } else {
                        (if strcmp(style, c"raised".as_ptr().cast_mut()) == 0 {
                            c"Raised panel".as_ptr().cast_mut()
                        } else {
                            style
                        })
                    },
                );
                if ((*(&raw mut door_label as *mut i8).offset(0isize) as i32) >= 97
                    && (*(&raw mut door_label as *mut i8).offset(0isize) as i32) <= 122)
                {
                    {
                        let place = (&raw mut door_label as *mut i8).offset(0isize);
                        *place = ((*place as i32) + (65 - 97)) as i8;
                        *place
                    };
                }
                style = &raw mut door_label as *mut i8;
                plan_length(&raw mut width as *mut i8, c.width, p);
                plan_length(&raw mut depth as *mut i8, c.depth, p);
                plan_length(&raw mut height as *mut i8, c.height, p);
                snprintf(
                    &raw mut size as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"%s \xc3\x97 %s \xc3\x97 %s".as_ptr().cast_mut(),
                    &raw mut width as *mut i8,
                    &raw mut depth as *mut i8,
                    &raw mut height as *mut i8,
                );
                let mut row: *mut Json = null_mut::<Json>();
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(rows) {
                        {
                            let r: *mut Json = at(rows, j);
                            if (is(r, c"code".as_ptr().cast_mut(), &raw mut label as *mut i8)
                                as i32)
                                != 0
                                && (is(r, c"size".as_ptr().cast_mut(), &raw mut size as *mut i8)
                                    as i32)
                                    != 0
                                && (is(r, c"door".as_ptr().cast_mut(), style) as i32) != 0
                                && (is(r, c"type".as_ptr().cast_mut(), type_) as i32) != 0
                                && (is(r, c"finish".as_ptr().cast_mut(), finish) as i32) != 0
                            {
                                row = r;
                                break 'cycle2;
                            }
                        }
                        j += 1;
                    }
                }
                if row.is_null() {
                    snprintf(
                        &raw mut hint as *mut i8,
                        size_of::<[i8; 512]>(),
                        c"%s   %s   %s".as_ptr().cast_mut(),
                        &raw mut size as *mut i8,
                        style,
                        finish,
                    );
                    row = list_row(rows, c"".as_ptr().cast_mut(), &raw mut hint as *mut i8);
                    setstr(row, c"code".as_ptr().cast_mut(), &raw mut label as *mut i8);
                    setstr(row, c"type".as_ptr().cast_mut(), type_);
                    setstr(row, c"size".as_ptr().cast_mut(), &raw mut size as *mut i8);
                    setstr(row, c"door".as_ptr().cast_mut(), style);
                    setstr(row, c"finish".as_ptr().cast_mut(), finish);
                    setstr(row, c"id".as_ptr().cast_mut(), id(o));
                }
                setnum(
                    row,
                    c"qty".as_ptr().cast_mut(),
                    num(row, c"qty".as_ptr().cast_mut()) + 1.0f64,
                );
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 512]>(),
                    c"%.0f    %s   %s".as_ptr().cast_mut(),
                    num(row, c"qty".as_ptr().cast_mut()),
                    &raw mut label as *mut i8,
                    type_,
                );
                setstr(row, c"label".as_ptr().cast_mut(), &raw mut name as *mut i8);
            }
            i += 1;
        }
    }
    if count(rows) > 1 {
        qsort(
            (*rows).child as *mut c_void,
            count(rows) as usize,
            size_of::<*mut Json>(),
            cabinet_order as *mut c_void,
        );
    }
    return rows;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_command(cmd: i32) -> bool {
    if cmd < CAB_DEFAULTS || cmd > CAB_RESET {
        return false;
    }
    if cmd >= CAB_BASE && cmd <= CAB_PARTITION {
        static mut items: [*mut i8; 10] = unsafe {
            [
                c"cab-base".as_ptr().cast_mut(),
                c"cab-wall".as_ptr().cast_mut(),
                c"cab-pantry".as_ptr().cast_mut(),
                c"cab-island".as_ptr().cast_mut(),
                c"cab-vanity".as_ptr().cast_mut(),
                c"cab-filler-base".as_ptr().cast_mut(),
                c"cab-filler-wall".as_ptr().cast_mut(),
                c"cab-filler-tall".as_ptr().cast_mut(),
                c"cab-shelf".as_ptr().cast_mut(),
                c"cab-partition".as_ptr().cast_mut(),
            ]
        };
        app.item = item_by_id(*(&raw mut items as *mut *mut i8).offset((cmd - CAB_BASE) as isize));
        start_variant(PLACE, cmd, null_mut::<Json>());
        return true;
    }
    'cases1: {
        match cmd {
            CAB_DEFAULTS => {
                family_defaults();
            }
            CAB_LIBRARY => {
                panel_reveal(
                    P_BROWSER,
                    c"core/Architectural/Cabinets".as_ptr().cast_mut(),
                );
            }
            CAB_SCHEDULE => {
                object_report(c"cabinet-schedule".as_ptr().cast_mut());
            }
            COUNTER_DRAW | COUNTER_HOLE | SPLASH_DRAW => {
                start_variant(
                    if (camera_placement(PLACE) as i32) != 0 {
                        SELECT_TOOL
                    } else {
                        (if cmd == SPLASH_DRAW {
                            LINE_TOOL
                        } else {
                            RECT_TOOL
                        })
                    },
                    cmd,
                    null_mut::<Json>(),
                );
            }
            CAB_GENERATE => {
                if counter_from_selection() != 0 {
                    changed(true);
                } else {
                    notice(wide_ptr!("Select a cabinet with an automatic countertop."));
                }
            }
            CAB_FRONTS => {
                front_editor(app.sel);
            }
            CAB_SET_DEFAULT => {
                if selection_count() == 1 && (set_cabinet_defaults(plan(), app.sel) as i32) != 0 {
                    changed(true);
                } else {
                    notice(wide_ptr!(
                        "Select a standard base, wall or full height cabinet."
                    ));
                }
            }
            _ => {
                let mut updated: i32 = 0;
                {
                    let mut i: i32 = 0;
                    while i < selection_count() {
                        {
                            let o: *mut Json = selected_at(i);
                            if cabinet_type(o).is_null()
                                || (item_locked(o) as i32) != 0
                                || (cmd != CAB_RESET && !cabinet_has_fronts(o))
                            {
                                return true;
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < selection_count() {
                        {
                            let o: *mut Json = selected_at(i);
                            if cmd == CAB_RESET {
                                let k: *mut Json = cabinet_type(o);
                                {
                                    let mut j: i32 = 0;
                                    while (j
                                        < ((size_of::<[Setting; 31]>() / size_of::<Setting>())
                                            as i32))
                                    {
                                        {
                                            let key: *mut i8 = (*(&raw mut common_fields
                                                as *mut Setting)
                                                .offset(j as isize))
                                            .path;
                                            if strncmp(key, c"mat.".as_ptr().cast_mut(), 4usize)
                                                == 0
                                            {
                                                let mut name: [i8; 768] = [0; 768];
                                                snprintf(
                                                    &raw mut name as *mut i8,
                                                    size_of::<[i8; 768]>(),
                                                    c"%s:%s".as_ptr().cast_mut(),
                                                    id(o),
                                                    key.offset(4isize),
                                                );
                                                unset(
                                                    get(plan(), c"materials".as_ptr().cast_mut()),
                                                    &raw mut name as *mut i8,
                                                );
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                                unset(o, c"props".as_ptr().cast_mut());
                                if !get(k, c"defaultProps".as_ptr().cast_mut()).is_null() {
                                    put(
                                        o,
                                        c"props".as_ptr().cast_mut(),
                                        copy(get(k, c"defaultProps".as_ptr().cast_mut())),
                                    );
                                }
                                cabinet_size(plan(), o);
                            } else {
                                let key: *mut i8 = if cmd <= CAB_CLOSE_DOORS {
                                    c"openDoors".as_ptr().cast_mut()
                                } else {
                                    c"openDrawers".as_ptr().cast_mut()
                                };
                                let opening: bool =
                                    cmd == CAB_OPEN_DOORS || cmd == CAB_OPEN_DRAWERS;
                                if (flag(get(o, c"props".as_ptr().cast_mut()), key) as i32)
                                    == (opening as i32)
                                {
                                    {
                                        i += 1;
                                        continue 'cycle3;
                                    }
                                }
                                if opening {
                                    setbool(
                                        ensure(o, c"props".as_ptr().cast_mut(), OBJECT),
                                        key,
                                        true,
                                    );
                                } else {
                                    unset(get(o, c"props".as_ptr().cast_mut()), key);
                                }
                            }
                            updated += 1;
                        }
                        i += 1;
                    }
                }
                if updated != 0 {
                    changed(true);
                }
                break 'cases1;
            }
        }
    }
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_draw(a: V, b: V) -> bool {
    return custom_counter_draw(a, b);
}
