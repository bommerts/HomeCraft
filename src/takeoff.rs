use crate::*;
#[no_mangle]
pub unsafe extern "C" fn opening_rooms(
    f: *mut Faces,
    w: *mut Json,
    o: *mut Json,
    sides: *mut i32,
) -> bool {
    let mut exterior: bool = false;
    opening_side(app.lib, plan(), f, w, o, sides, &raw mut exterior);
    return (if (*text(o, c"location".as_ptr().cast_mut()) as i32) != 0 {
        (is(
            o,
            c"location".as_ptr().cast_mut(),
            c"exterior".as_ptr().cast_mut(),
        ) as i32)
    } else {
        (exterior as i32)
    }) != 0;
}

unsafe fn priced(
    rows: *mut Json,
    category: *mut i8,
    code: *mut i8,
    item: *mut i8,
    unit: *mut i8,
    n: f64,
    price: f64,
) -> *mut Json {
    let r: *mut Json = quantity(rows, category, code, item, unit, n);
    if !r.is_null() {
        setnum(r, c"unitCost".as_ptr().cast_mut(), price);
    }
    return r;
}

unsafe fn casing_length(o: *mut Json, r: *mut Json, trim: f64, bottom: bool) -> f64 {
    let width: f64 = num(o, c"width".as_ptr().cast_mut()) + trim * 2.0f64;
    let h: f64 = num(o, c"height".as_ptr().cast_mut());
    let rise: f64 = num(r, c"rise".as_ptr().cast_mut());
    let base: f64 = if (bottom as i32) != 0 { width } else { 0.0f64 };
    if rise <= 0.0f64 || width <= 0.0f64 {
        return base + 2.0f64 * (h + trim) + width;
    }
    let half: f64 = width * 0.5f64;
    let z: f64 = rise + trim;
    let mut total: f64 = 0.0f64;
    let circular: bool = (is(r, c"arch".as_ptr().cast_mut(), c"round".as_ptr().cast_mut()) as i32)
        != 0
        || (is(
            r,
            c"arch".as_ptr().cast_mut(),
            c"segment".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let gothic: bool = (is(
        r,
        c"arch".as_ptr().cast_mut(),
        c"gothic".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && z > half;
    let mut last: V = v(0.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        while i <= 16 {
            {
                let t: f64 = (i as f64) / 16.0f64;
                let mut a: V = zeroed::<V>();
                if circular {
                    let radius: f64 = (half * half + z * z) / (2.0f64 * z);
                    let cy: f64 = z - radius;
                    let angle: f64 =
                        3.141592653589793f64 / 2.0f64 + (1.0f64 - t) * atan2(half, -cy);
                    a = v(radius * cos(angle), cy + radius * sin(angle));
                } else if gothic {
                    let cx: f64 = (z * z - half * half) / width;
                    let angle: f64 =
                        3.141592653589793f64 + (atan2(z, -cx) - 3.141592653589793f64) * t;
                    a = v(cx + (cx + half) * cos(angle), (cx + half) * sin(angle));
                } else if (is(r, c"arch".as_ptr().cast_mut(), c"tudor".as_ptr().cast_mut()) as i32)
                    != 0
                    || (is(
                        r,
                        c"arch".as_ptr().cast_mut(),
                        c"gothic".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    a = v((-half) * (1.0f64 - t * t), z * t);
                } else {
                    a = v(
                        (-half) * cos(3.141592653589793f64 * t * 0.5f64),
                        z * sin(3.141592653589793f64 * t * 0.5f64),
                    );
                }
                if i != 0 {
                    total += dist(a, last);
                }
                last = a;
            }
            i += 1;
        }
    }
    return base + 2.0f64 * ((h - rise) + total);
}

unsafe fn opening_part(rows: *mut Json, w: *mut Json, o: *mut Json, f: *mut Faces) {
    let mut sides: [i32; 2] = [0; 2];
    let ext: bool = opening_rooms(f, w, o, &raw mut sides as *mut i32);
    let mut privacy: bool = false;
    {
        let mut i: i32 = 0;
        while i < 2 {
            if (*(&raw mut sides as *mut i32).offset(i as isize)) >= 0 {
                let tag: *mut Json = (*(*f)
                    .room
                    .offset(*(&raw mut sides as *mut i32).offset(i as isize) as isize))
                .tag;
                {
                    let place = &raw mut privacy;
                    *place = ((*place as i32)
                        | (((is(
                            tag,
                            c"type".as_ptr().cast_mut(),
                            c"bath".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                            || (is(
                                tag,
                                c"type".as_ptr().cast_mut(),
                                c"bedroom".as_ptr().cast_mut(),
                            ) as i32)
                                != 0) as i32))
                        != 0;
                    *place
                };
            }
            i += 1;
        }
    }
    let spec: *mut Json = definition(app.lib, o);
    let r: *mut Json = opening_details(o);
    let def: *mut Json = get(spec, c"defaults".as_ptr().cast_mut());
    let family: *mut i8 = text(r, c"family".as_ptr().cast_mut());
    let arch: *mut i8 = if num(r, c"rise".as_ptr().cast_mut()) > 0.0f64 {
        text(r, c"arch".as_ptr().cast_mut())
    } else {
        c"".as_ptr().cast_mut()
    };
    let win: bool = (is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"window".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && !(strcmp(family, c"niche".as_ptr().cast_mut()) == 0);
    let door: bool = is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut());
    let pair: bool = flag(r, c"pair".as_ptr().cast_mut());
    let jamb: bool = strcmp(family, c"cased".as_ptr().cast_mut()) == 0
        || strcmp(family, c"wrapped".as_ptr().cast_mut()) == 0
        || strcmp(family, c"pass-through".as_ptr().cast_mut()) == 0;
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    let factor: f64 = clamp(
        (width * height)
            / fmax(
                1.0f64,
                num(def, c"width".as_ptr().cast_mut()) * num(def, c"height".as_ptr().cast_mut()),
            ),
        0.6f64,
        2.5f64,
    );
    let cost: f64 = num(spec, c"cost".as_ptr().cast_mut())
        * (if (jamb as i32) != 0 {
            1.0f64
        } else {
            ((0.55f64 + 0.45f64 * factor)
                * (if (pair as i32) != 0 && strcmp(family, c"hinged".as_ptr().cast_mut()) == 0 {
                    1.9f64
                } else {
                    1.0f64
                }))
        });
    let mut code: [i8; 256] = [0; 256];
    let mut item: [i8; 384] = [0; 384];
    let mut legacy: [i8; 256] = [0; 256];
    if jamb {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"dwl-jamb-%s-%.0fx%.0f".as_ptr().cast_mut(),
            family,
            round(width),
            round(height),
        );
    } else {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"dwl-%s-%.0fx%.0f%s%s".as_ptr().cast_mut(),
            id(spec),
            round(width),
            round(height),
            if (*arch as i32) != 0 {
                c"-".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            arch,
        );
    }
    snprintf(
        &raw mut item as *mut i8,
        size_of::<[i8; 384]>(),
        c"%s%s %.4g x %.4g in".as_ptr().cast_mut(),
        text(spec, c"label".as_ptr().cast_mut()),
        if (jamb as i32) != 0 {
            c" jamb set".as_ptr().cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
        width,
        height,
    );
    let line: *mut Json = priced(
        rows,
        if (win as i32) != 0 {
            c"Windows".as_ptr().cast_mut()
        } else {
            (if (door as i32) != 0 {
                c"Doors".as_ptr().cast_mut()
            } else {
                c"Interior Trim".as_ptr().cast_mut()
            })
        },
        &raw mut code as *mut i8,
        &raw mut item as *mut i8,
        c"ea".as_ptr().cast_mut(),
        1.0f64,
        round(cost),
    );
    snprintf(
        &raw mut legacy as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s/%s/%.4gx%.4g".as_ptr().cast_mut(),
        if (win as i32) != 0 {
            c"window".as_ptr().cast_mut()
        } else {
            (if (ext as i32) != 0 {
                c"door-exterior".as_ptr().cast_mut()
            } else {
                c"door-interior".as_ptr().cast_mut()
            })
        },
        if (*text(o, c"style".as_ptr().cast_mut()) as i32) != 0 {
            text(o, c"style".as_ptr().cast_mut())
        } else {
            c"standard".as_ptr().cast_mut()
        },
        width,
        height,
    );
    cost_ref(line, o);
    if !line.is_null() {
        setstr(
            line,
            c"legacyCode".as_ptr().cast_mut(),
            &raw mut legacy as *mut i8,
        );
    }
    if strcmp(family, c"double".as_ptr().cast_mut()) == 0
        || strcmp(family, c"hinged".as_ptr().cast_mut()) == 0
        || strcmp(family, c"entry".as_ptr().cast_mut()) == 0
    {
        if ext {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-entry".as_ptr().cast_mut(),
                c"Entry handleset with deadbolt".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                185.0f64,
            );
        } else if privacy {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-privacy".as_ptr().cast_mut(),
                c"Privacy lever set".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                38.0f64,
            );
        } else {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-passage".as_ptr().cast_mut(),
                c"Passage lever set".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                32.0f64,
            );
        }
        if pair {
            priced(
                rows,
                c"Doors".as_ptr().cast_mut(),
                c"dwl-hw-dummy".as_ptr().cast_mut(),
                c"Dummy lever and flush bolts".as_ptr().cast_mut(),
                c"ea".as_ptr().cast_mut(),
                1.0f64,
                45.0f64,
            );
        }
        priced(
            rows,
            c"Doors".as_ptr().cast_mut(),
            c"dwl-hw-hinge".as_ptr().cast_mut(),
            c"3-1/2 in butt hinge".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            (if (pair as i32) != 0 { 6 } else { 3 }) as f64,
            6.0f64,
        );
    } else {
        #[repr(C)]
        #[derive(Copy, Clone)]
        struct TakeoffRecord93 {
            pub family: *mut i8,
            pub suffix: *mut i8,
            pub name: *mut i8,
            pub cost: i32,
        }
        static mut kits: [TakeoffRecord93; 7] = unsafe {
            [
                TakeoffRecord93 {
                    family: c"pocket".as_ptr().cast_mut(),
                    suffix: c"pocket".as_ptr().cast_mut(),
                    name: c"Pocket door frame kit and pulls".as_ptr().cast_mut(),
                    cost: 120,
                },
                TakeoffRecord93 {
                    family: c"bifold".as_ptr().cast_mut(),
                    suffix: c"bifold".as_ptr().cast_mut(),
                    name: c"Bifold track and pivot hardware".as_ptr().cast_mut(),
                    cost: 28,
                },
                TakeoffRecord93 {
                    family: c"barn".as_ptr().cast_mut(),
                    suffix: c"barn".as_ptr().cast_mut(),
                    name: c"Barn door track kit".as_ptr().cast_mut(),
                    cost: 165,
                },
                TakeoffRecord93 {
                    family: c"bypass".as_ptr().cast_mut(),
                    suffix: c"bypass".as_ptr().cast_mut(),
                    name: c"Bypass track and pulls".as_ptr().cast_mut(),
                    cost: 45,
                },
                TakeoffRecord93 {
                    family: c"sliding".as_ptr().cast_mut(),
                    suffix: c"patio".as_ptr().cast_mut(),
                    name: c"Patio door handle set".as_ptr().cast_mut(),
                    cost: 60,
                },
                TakeoffRecord93 {
                    family: c"garage".as_ptr().cast_mut(),
                    suffix: c"opener".as_ptr().cast_mut(),
                    name: c"Garage door opener".as_ptr().cast_mut(),
                    cost: 320,
                },
                TakeoffRecord93 {
                    family: c"shower".as_ptr().cast_mut(),
                    suffix: c"shower".as_ptr().cast_mut(),
                    name: c"Shower door hinges and pull".as_ptr().cast_mut(),
                    cost: 95,
                },
            ]
        };
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[TakeoffRecord93; 7]>() / size_of::<TakeoffRecord93>()) as i32))
            {
                if strcmp(
                    family,
                    (*(&raw mut kits as *mut TakeoffRecord93).offset(i as isize)).family,
                ) == 0
                {
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"dwl-hw-%s".as_ptr().cast_mut(),
                        (*(&raw mut kits as *mut TakeoffRecord93).offset(i as isize)).suffix,
                    );
                    let count0: i32 = if (strcmp(family, c"pocket".as_ptr().cast_mut()) == 0
                        && (pair as i32) != 0)
                        || num(r, c"bifoldPanels".as_ptr().cast_mut()) == 4.0f64
                    {
                        2
                    } else {
                        1
                    };
                    priced(
                        rows,
                        c"Doors".as_ptr().cast_mut(),
                        &raw mut code as *mut i8,
                        (*(&raw mut kits as *mut TakeoffRecord93).offset(i as isize)).name,
                        c"ea".as_ptr().cast_mut(),
                        count0 as f64,
                        (*(&raw mut kits as *mut TakeoffRecord93).offset(i as isize)).cost as f64,
                    );
                }
                i += 1;
            }
        }
    }
    let cs: *mut Json = get(r, c"casing".as_ptr().cast_mut());
    let auto0: bool = is(
        r,
        c"sillTrim".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    );
    let stool: bool = (win as i32) != 0
        && ((auto0 as i32) != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"stool-apron".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"both".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    let outside: bool = (ext as i32) != 0
        && ((auto0 as i32) != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"exterior".as_ptr().cast_mut(),
            ) as i32)
                != 0
            || (is(
                r,
                c"sillTrim".as_ptr().cast_mut(),
                c"both".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    let mut inner: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle3: while i < 2 {
            {
                let style: *mut i8 = text(
                    cs,
                    if i != 0 {
                        c"extStyle".as_ptr().cast_mut()
                    } else {
                        c"style".as_ptr().cast_mut()
                    },
                );
                if !option(
                    cs,
                    if i != 0 {
                        c"exterior".as_ptr().cast_mut()
                    } else {
                        c"interior".as_ptr().cast_mut()
                    },
                    true,
                ) || strcmp(style, c"none".as_ptr().cast_mut()) == 0
                    || (if i != 0 {
                        (!ext as i32)
                    } else {
                        ((strcmp(family, c"shower".as_ptr().cast_mut()) == 0) as i32)
                    }) != 0
                {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let size: f64 = number(
                    cs,
                    if i != 0 {
                        c"extWidth".as_ptr().cast_mut()
                    } else {
                        c"width".as_ptr().cast_mut()
                    },
                    if strcmp(style, c"brickmould".as_ptr().cast_mut()) == 0 {
                        2.0f64
                    } else {
                        3.5f64
                    },
                );
                if i == 0 {
                    inner = size;
                }
                let lf: f64 = (casing_length(o, r, size, (win as i32) != 0 && !stool)
                    * ((if i != 0 || (ext as i32) != 0 { 1 } else { 2 }) as f64))
                    / 12.0f64;
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 256]>(),
                    c"dwl-casing-%s-%s-%.6g".as_ptr().cast_mut(),
                    if i != 0 {
                        c"ext".as_ptr().cast_mut()
                    } else {
                        c"int".as_ptr().cast_mut()
                    },
                    style,
                    size,
                );
                snprintf(
                    &raw mut item as *mut i8,
                    size_of::<[i8; 384]>(),
                    c"%s casing, %s %.6g in".as_ptr().cast_mut(),
                    if i != 0 {
                        c"Exterior".as_ptr().cast_mut()
                    } else {
                        c"Interior".as_ptr().cast_mut()
                    },
                    style,
                    size,
                );
                priced(
                    rows,
                    if i != 0 {
                        c"Exterior Trim".as_ptr().cast_mut()
                    } else {
                        c"Interior Trim".as_ptr().cast_mut()
                    },
                    &raw mut code as *mut i8,
                    &raw mut item as *mut i8,
                    c"lf".as_ptr().cast_mut(),
                    round(lf * 10.0f64) / 10.0f64,
                    if i != 0 {
                        (if strcmp(style, c"brickmould".as_ptr().cast_mut()) == 0 {
                            2.4f64
                        } else {
                            3.1f64
                        })
                    } else {
                        (if strcmp(style, c"craftsman".as_ptr().cast_mut()) == 0 {
                            4.2f64
                        } else {
                            (if strcmp(style, c"colonial".as_ptr().cast_mut()) == 0 {
                                2.6f64
                            } else {
                                2.1f64
                            })
                        })
                    },
                );
            }
            i += 1;
        }
    }
    if stool {
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-stool".as_ptr().cast_mut(),
            c"Window stool".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * inner + 1.5f64) / 1.2f64) / 10.0f64,
            4.5f64,
        );
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-apron".as_ptr().cast_mut(),
            c"Window apron".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * inner) / 1.2f64) / 10.0f64,
            2.2f64,
        );
    }
    if (win as i32) != 0 && (outside as i32) != 0 {
        priced(
            rows,
            c"Exterior Trim".as_ptr().cast_mut(),
            c"dwl-ext-sill".as_ptr().cast_mut(),
            c"Exterior window sill".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * num(cs, c"extWidth".as_ptr().cast_mut()) + 2.0f64) / 1.2f64)
                / 10.0f64,
            6.5f64,
        );
    }
    if (door as i32) != 0
        && (outside as i32) != 0
        && !(strcmp(family, c"garage".as_ptr().cast_mut()) == 0)
    {
        snprintf(
            &raw mut code as *mut i8,
            size_of::<[i8; 256]>(),
            c"dwl-threshold-%.0f".as_ptr().cast_mut(),
            round(width),
        );
        priced(
            rows,
            c"Exterior Trim".as_ptr().cast_mut(),
            &raw mut code as *mut i8,
            c"Threshold".as_ptr().cast_mut(),
            c"ea".as_ptr().cast_mut(),
            1.0f64,
            38.0f64,
        );
    }
    if strcmp(family, c"pass-through".as_ptr().cast_mut()) == 0 {
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-shelf".as_ptr().cast_mut(),
            c"Pass-through shelf".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 2.0f64 * num(cs, c"width".as_ptr().cast_mut()) + 3.0f64) / 1.2f64)
                / 10.0f64,
            9.0f64,
        );
    }
    if strcmp(family, c"bay".as_ptr().cast_mut()) == 0
        || strcmp(family, c"box".as_ptr().cast_mut()) == 0
        || strcmp(family, c"bow".as_ptr().cast_mut()) == 0
    {
        priced(
            rows,
            c"Interior Trim".as_ptr().cast_mut(),
            c"dwl-seat".as_ptr().cast_mut(),
            c"Window seat board".as_ptr().cast_mut(),
            c"lf".as_ptr().cast_mut(),
            round((width + 3.0f64) / 1.2f64) / 10.0f64,
            14.0f64,
        );
    }
    drop(r);
}

#[no_mangle]
pub unsafe extern "C" fn opening_costs(rows: *mut Json, w: *mut Json, o: *mut Json, f: *mut Faces) {
    let parts: *mut Json = opening_parts(o);
    if !parts.is_null() {
        {
            let mut i: i32 = 0;
            while i < count(parts) {
                opening_part(rows, w, at(parts, i), f);
                i += 1;
            }
        }
        drop(parts);
    } else {
        opening_part(rows, w, o, f);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Outlet {
    pub pos: V3,
    pub level: *mut Json,
    pub group: i32,
    pub placed: bool,
}
unsafe fn terminal(l: *mut Json, o: *mut Json) -> V3 {
    let p: V = device_anchor(o);
    return V3 {
        x: p.x,
        y: p.y,
        z: num(l, c"elevation".as_ptr().cast_mut())
            + num(o, c"elevation".as_ptr().cast_mut())
            + num(o, c"height".as_ptr().cast_mut()) * 0.5f64,
    };
}

unsafe fn panel_point(p: *mut Json) -> V3 {
    let a: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let l: *mut Json = site_floor(p);
    {
        let mut i: i32 = 0;
        while i < count(a) {
            {
                let o: *mut Json = at(a, i);
                if is(
                    o,
                    c"catalogId".as_ptr().cast_mut(),
                    c"el-panel".as_ptr().cast_mut(),
                ) {
                    return terminal(
                        find_id(
                            get(p, c"levels".as_ptr().cast_mut()),
                            text(o, c"levelId".as_ptr().cast_mut()),
                        ),
                        o,
                    );
                }
            }
            i += 1;
        }
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let mut b: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            if is(at(walls, i), c"levelId".as_ptr().cast_mut(), id(l)) {
                include(&raw mut b, pt(at(walls, i), c"a".as_ptr().cast_mut()));
                include(&raw mut b, pt(at(walls, i), c"b".as_ptr().cast_mut()));
            }
            i += 1;
        }
    }
    return (if (b.valid as i32) != 0 {
        V3 {
            x: b.lo.x,
            y: b.lo.y,
            z: num(l, c"elevation".as_ptr().cast_mut()) + 48.0f64,
        }
    } else {
        zeroed::<V3>()
    });
}

unsafe fn cable_run(a: V3, b: V3) -> f64 {
    return fabs(a.x - b.x) + fabs(a.y - b.y) + fabs(a.z - b.z) + 24.0f64;
}

unsafe fn cable_chain(panel: V3, points: *mut Outlet, n: i32) -> f64 {
    let mut sum: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n {
            {
                if (*points.offset(i as isize)).placed {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut last: V3 = panel;
                {
                    let mut first: bool = true;
                    'cycle2: loop {
                        {
                            let mut next: i32 = -1i32;
                            let mut min: f64 = f64::INFINITY;
                            {
                                let mut j: i32 = i;
                                'cycle3: while j < n {
                                    {
                                        if ((*points.offset(j as isize)).placed as i32) != 0
                                            || (*points.offset(j as isize)).level
                                                != (*points.offset(i as isize)).level
                                            || (*points.offset(j as isize)).group
                                                != (*points.offset(i as isize)).group
                                        {
                                            {
                                                j += 1;
                                                continue 'cycle3;
                                            }
                                        }
                                        let d: f64 = hypot(
                                            (*points.offset(j as isize)).pos.x - last.x,
                                            (*points.offset(j as isize)).pos.y - last.y,
                                        );
                                        if d < min {
                                            min = d;
                                            next = j;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                            if next < 0 {
                                break 'cycle2;
                            }
                            (*points.offset(next as isize)).placed = true;
                            if !first {
                                sum += cable_run(last, (*points.offset(next as isize)).pos);
                            }
                            last = (*points.offset(next as isize)).pos;
                        }
                        first = false;
                    }
                }
            }
            i += 1;
        }
    }
    return sum * 1.2f64;
}

#[no_mangle]
pub unsafe extern "C" fn electrical_costs(p: *mut Json, level: *mut i8, report: *mut Json) {
    let rows: *mut Json = get(report, c"rows".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    if count(objects) == 0 {
        return;
    }
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: p,
        ..zeroed()
    };
    chimney_list(&raw mut scene);
    let mut pipe: f64 = 0.0f64;
    let mut brick: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < scene.nstacks {
            {
                let c: Chimney = *scene.stacks.offset(i as isize);
                if !level.is_null() && !is(c.owner, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if c.pipe {
                    pipe += (c.top - c.base) / 12.0f64;
                } else {
                    brick += (c.top - c.base) / 12.0f64;
                }
            }
            i += 1;
        }
    }
    free(scene.stacks as *mut c_void);
    priced(
        rows,
        c"Fireplaces".as_ptr().cast_mut(),
        c"chimney-masonry".as_ptr().cast_mut(),
        c"Masonry chimney with crown and flue liner"
            .as_ptr()
            .cast_mut(),
        c"lf".as_ptr().cast_mut(),
        round(brick * 10.0f64) / 10.0f64,
        260.0f64,
    );
    priced(
        rows,
        c"Fireplaces".as_ptr().cast_mut(),
        c"chimney-pipe".as_ptr().cast_mut(),
        c"Stovepipe / class-A chimney".as_ptr().cast_mut(),
        c"lf".as_ptr().cast_mut(),
        round(pipe * 10.0f64) / 10.0f64,
        85.0f64,
    );
    let labels: *mut Json = switch_labels(p, level);
    const LIGHT: i32 = 0;
    const GENERAL: i32 = 1;
    const COUNTER: i32 = 2;
    const RANGE: i32 = 3;
    const DRYER: i32 = 4;
    const NONE_GROUP: i32 = 5;
    let mut group: [i32; 5] = [0; 5];
    let mut boxes: [i32; 4] = [0; 4];
    let mut additional: i32 = 0;
    let mut n: i32 = 0;
    let mut center: [V3; 3] = [zeroed::<V3>(); 3];
    let panel: V3 = panel_point(p);
    let mut cable: [f64; 4] = [0.0; 4];
    let points: *mut Outlet = (resize(
        null_mut::<c_void>(),
        (size_of::<Outlet>() * (fmin(4096.0f64, count(objects) as f64) as usize)),
    ) as *mut Outlet);
    let cat: *mut i8 = c"Electrical".as_ptr().cast_mut();
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if (!level.is_null() && !is(o, c"levelId".as_ptr().cast_mut(), level))
                    || !device_connectable(o)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let l: *mut Json = find_id(levels, text(o, c"levelId".as_ptr().cast_mut()));
                let m: *mut Json = device_meta(o);
                if m.is_null() {
                    additional += 1;
                    if is(
                        definition(app.lib, o),
                        c"mount".as_ptr().cast_mut(),
                        c"ceiling".as_ptr().cast_mut(),
                    ) {
                        *(&raw mut boxes as *mut i32).offset(1isize) += 1;
                    }
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let pos: V3 = terminal(l, o);
                let mut code: [i8; 192] = [0; 192];
                snprintf(
                    &raw mut code as *mut i8,
                    size_of::<[i8; 192]>(),
                    c"elec-%s".as_ptr().cast_mut(),
                    id(m),
                );
                let mut name: *mut i8 = text(m, c"description".as_ptr().cast_mut());
                let mut cost: f64 = num(m, c"cost".as_ptr().cast_mut());
                if (is(
                    m,
                    c"kind".as_ptr().cast_mut(),
                    c"switch".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (*text(m, c"mod".as_ptr().cast_mut())) == 0
                    && !is(
                        m,
                        c"id".as_ptr().cast_mut(),
                        c"el-switch-wp".as_ptr().cast_mut(),
                    )
                {
                    let type_: *mut i8 = text(labels, id(o));
                    let three: bool = strcmp(type_, c"S3".as_ptr().cast_mut()) == 0;
                    let four: bool = strcmp(type_, c"S4".as_ptr().cast_mut()) == 0;
                    snprintf(
                        &raw mut code as *mut i8,
                        size_of::<[i8; 192]>(),
                        c"elec-switch-s%s".as_ptr().cast_mut(),
                        if (three as i32) != 0 {
                            c"3".as_ptr().cast_mut()
                        } else {
                            (if (four as i32) != 0 {
                                c"4".as_ptr().cast_mut()
                            } else {
                                c"".as_ptr().cast_mut()
                            })
                        },
                    );
                    name = if (three as i32) != 0 {
                        c"3-way switch, 15 A".as_ptr().cast_mut()
                    } else {
                        (if (four as i32) != 0 {
                            c"4-way switch, 15 A".as_ptr().cast_mut()
                        } else {
                            c"Single-pole switch, 15 A".as_ptr().cast_mut()
                        })
                    };
                    cost = (if (three as i32) != 0 {
                        6
                    } else {
                        (if (four as i32) != 0 { 14 } else { 3 })
                    }) as f64;
                }
                cost_ref(
                    priced(
                        rows,
                        cat,
                        &raw mut code as *mut i8,
                        name,
                        c"ea".as_ptr().cast_mut(),
                        1.0f64,
                        cost,
                    ),
                    o,
                );
                *(&raw mut boxes as *mut i32).offset(0isize) +=
                    is(m, c"box".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut()) as i32;
                *(&raw mut boxes as *mut i32).offset(1isize) += is(
                    m,
                    c"box".as_ptr().cast_mut(),
                    c"ceiling".as_ptr().cast_mut(),
                ) as i32;
                *(&raw mut boxes as *mut i32).offset(2isize) +=
                    is(m, c"box".as_ptr().cast_mut(), c"fan".as_ptr().cast_mut()) as i32;
                *(&raw mut boxes as *mut i32).offset(3isize) +=
                    flag(m, c"plate".as_ptr().cast_mut()) as i32;
                let mut g: i32 = NONE_GROUP;
                if (is(m, c"kind".as_ptr().cast_mut(), c"light".as_ptr().cast_mut()) as i32) != 0
                    || (is(m, c"kind".as_ptr().cast_mut(), c"fan".as_ptr().cast_mut()) as i32) != 0
                {
                    g = LIGHT;
                } else if is(
                    m,
                    c"circuit".as_ptr().cast_mut(),
                    c"range".as_ptr().cast_mut(),
                ) {
                    g = RANGE;
                } else if is(
                    m,
                    c"circuit".as_ptr().cast_mut(),
                    c"dryer".as_ptr().cast_mut(),
                ) {
                    g = DRYER;
                } else if (is(
                    m,
                    c"kind".as_ptr().cast_mut(),
                    c"outlet".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && (*text(m, c"circuit".as_ptr().cast_mut())) == 0
                {
                    g = if (is(
                        m,
                        c"id".as_ptr().cast_mut(),
                        c"el-outlet-gfci".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                        && pos.z - num(l, c"elevation".as_ptr().cast_mut()) >= 36.0f64
                    {
                        COUNTER
                    } else {
                        GENERAL
                    };
                }
                if g == NONE_GROUP {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                *(&raw mut group as *mut i32).offset(g as isize) += 1;
                if g == RANGE || g == DRYER {
                    *(&raw mut cable as *mut f64)
                        .offset((if g == RANGE { 2 } else { 3 }) as isize) +=
                        cable_run(panel, pos) * 1.1f64;
                } else {
                    (*(&raw mut center as *mut V3).offset(g as isize)) =
                        plus(*(&raw mut center as *mut V3).offset(g as isize), pos);
                    if g != LIGHT {
                        if n < 4096 {
                            (*points.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Outlet {
                                pos: pos,
                                level: l,
                                group: g,
                                ..zeroed()
                            };
                        } else {
                            setbool(report, c"limited".as_ptr().cast_mut(), true);
                        }
                    }
                }
            }
            i += 1;
        }
    }
    drop(labels);
    let mut breakers: [i32; 5] = [
        ((*(&raw mut group as *mut i32).offset(LIGHT as isize)) + additional + 11) / 12,
        ((*(&raw mut group as *mut i32).offset(GENERAL as isize)) + 7) / 8,
        if (*(&raw mut group as *mut i32).offset(COUNTER as isize)) != 0 {
            (fmax(
                2.0f64,
                (((*(&raw mut group as *mut i32).offset(COUNTER as isize)) + 5) / 6) as f64,
            ) as i32)
        } else {
            0
        },
        *(&raw mut group as *mut i32).offset(RANGE as isize),
        *(&raw mut group as *mut i32).offset(DRYER as isize),
    ];
    {
        let mut i: i32 = 0;
        while i < 3 {
            if (*(&raw mut group as *mut i32).offset(i as isize)) != 0 {
                *(&raw mut cable as *mut f64).offset((if i == LIGHT { 0 } else { 1 }) as isize) +=
                    (*(&raw mut breakers as *mut i32).offset(i as isize) as f64)
                        * cable_run(
                            panel,
                            times(
                                *(&raw mut center as *mut V3).offset(i as isize),
                                1.0f64 / (*(&raw mut group as *mut i32).offset(i as isize) as f64),
                            ),
                        );
            }
            i += 1;
        }
    }
    *(&raw mut cable as *mut f64).offset(1isize) += cable_chain(panel, points, n);
    free(points as *mut c_void);
    let wires: *mut Json = get(p, c"wires".as_ptr().cast_mut());
    if count(wires) != 0 {
        {
            let mut k: i32 = 0;
            'cycle4: while k < count(levels) {
                {
                    let l: *mut Json = at(levels, k);
                    if !level.is_null() && !(strcmp(level, id(l)) == 0) {
                        {
                            k += 1;
                            continue 'cycle4;
                        }
                    }
                    let mut rooms: Faces = zeroed::<Faces>();
                    let mut detected: bool = false;
                    {
                        let mut j: i32 = 0;
                        'cycle5: while j < count(wires) {
                            {
                                let wire: *mut Json = at(wires, j);
                                if !is(wire, c"levelId".as_ptr().cast_mut(), id(l)) {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                let mut pair: [*mut Json; 2] = [
                                    find_id(objects, text(wire, c"from".as_ptr().cast_mut())),
                                    find_id(objects, text(wire, c"to".as_ptr().cast_mut())),
                                ];
                                if (*(&raw mut pair as *mut *mut Json).offset(0isize)).is_null()
                                    || (*(&raw mut pair as *mut *mut Json).offset(1isize)).is_null()
                                {
                                    {
                                        j += 1;
                                        continue 'cycle5;
                                    }
                                }
                                if !detected {
                                    rooms = detect(p, id(l));
                                    detected = true;
                                }
                                let mut length0: f64 = wire_length(p, wire);
                                {
                                    let mut side: i32 = 0;
                                    while side < 2 {
                                        {
                                            let o: *mut Json = *(&raw mut pair as *mut *mut Json)
                                                .offset(side as isize);
                                            let room: i32 = room_at(&raw mut rooms, xy(o));
                                            let h: f64 = if room >= 0 {
                                                ceiling_base(
                                                    &raw mut rooms,
                                                    room,
                                                    num(l, c"height".as_ptr().cast_mut()),
                                                )
                                            } else {
                                                num(l, c"height".as_ptr().cast_mut())
                                            };
                                            length0 += fmax(
                                                0.0f64,
                                                h - num(o, c"elevation".as_ptr().cast_mut())
                                                    - num(o, c"height".as_ptr().cast_mut())
                                                        * 0.5f64,
                                            );
                                        }
                                        side += 1;
                                    }
                                }
                                *(&raw mut cable as *mut f64).offset(0isize) += length0 * 1.2f64;
                            }
                            j += 1;
                        }
                    }
                    free_faces(&raw mut rooms);
                }
                k += 1;
            }
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct TakeoffRecord338 {
        pub code: *mut i8,
        pub label: *mut i8,
        pub cost: f64,
    }
    static mut stock: [TakeoffRecord338; 12] = unsafe {
        [
            TakeoffRecord338 {
                code: c"elec-box-1g".as_ptr().cast_mut(),
                label: c"Device box, 1-gang (new work)".as_ptr().cast_mut(),
                cost: 1.2f64,
            },
            TakeoffRecord338 {
                code: c"elec-box-ceiling".as_ptr().cast_mut(),
                label: c"Ceiling box, round".as_ptr().cast_mut(),
                cost: 3.0f64,
            },
            TakeoffRecord338 {
                code: c"elec-box-fan".as_ptr().cast_mut(),
                label: c"Fan-rated ceiling box".as_ptr().cast_mut(),
                cost: 12.0f64,
            },
            TakeoffRecord338 {
                code: c"elec-plate-1g".as_ptr().cast_mut(),
                label: c"Cover plate, 1-gang".as_ptr().cast_mut(),
                cost: 1.5f64,
            },
            TakeoffRecord338 {
                code: c"elec-nm-14-2".as_ptr().cast_mut(),
                label: c"NM-B cable 14/2 with ground (lighting)"
                    .as_ptr()
                    .cast_mut(),
                cost: 0.65f64,
            },
            TakeoffRecord338 {
                code: c"elec-nm-12-2".as_ptr().cast_mut(),
                label: c"NM-B cable 12/2 with ground (receptacles)"
                    .as_ptr()
                    .cast_mut(),
                cost: 0.95f64,
            },
            TakeoffRecord338 {
                code: c"elec-nm-6-3".as_ptr().cast_mut(),
                label: c"NM-B cable 6/3 with ground (range)".as_ptr().cast_mut(),
                cost: 4.6f64,
            },
            TakeoffRecord338 {
                code: c"elec-nm-10-3".as_ptr().cast_mut(),
                label: c"NM-B cable 10/3 with ground (dryer)".as_ptr().cast_mut(),
                cost: 1.9f64,
            },
            TakeoffRecord338 {
                code: c"elec-brk-15".as_ptr().cast_mut(),
                label: c"Breaker 15 A single-pole AFCI (lighting)"
                    .as_ptr()
                    .cast_mut(),
                cost: 45.0f64,
            },
            TakeoffRecord338 {
                code: c"elec-brk-20".as_ptr().cast_mut(),
                label: c"Breaker 20 A single-pole AFCI/GFCI (receptacles)"
                    .as_ptr()
                    .cast_mut(),
                cost: 48.0f64,
            },
            TakeoffRecord338 {
                code: c"elec-brk-50-2p".as_ptr().cast_mut(),
                label: c"Breaker 50 A 2-pole (range)".as_ptr().cast_mut(),
                cost: 22.0f64,
            },
            TakeoffRecord338 {
                code: c"elec-brk-30-2p".as_ptr().cast_mut(),
                label: c"Breaker 30 A 2-pole (dryer)".as_ptr().cast_mut(),
                cost: 18.0f64,
            },
        ]
    };
    let mut circuits: [i32; 4] = [
        *(&raw mut breakers as *mut i32).offset(LIGHT as isize),
        (*(&raw mut breakers as *mut i32).offset(GENERAL as isize))
            + (*(&raw mut breakers as *mut i32).offset(COUNTER as isize)),
        *(&raw mut breakers as *mut i32).offset(RANGE as isize),
        *(&raw mut breakers as *mut i32).offset(DRYER as isize),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[TakeoffRecord338; 12]>() / size_of::<TakeoffRecord338>()) as i32)) {
            {
                let wire: bool = i >= 4 && i < 8;
                let q: f64 = (if (wire as i32) != 0 {
                    ceil((*(&raw mut cable as *mut f64).offset((i % 4) as isize)) / 12.0f64)
                } else {
                    ((if i < 4 {
                        (*(&raw mut boxes as *mut i32).offset(i as isize))
                    } else {
                        (*(&raw mut circuits as *mut i32).offset((i % 4) as isize))
                    }) as f64)
                });
                let r: *mut Json = priced(
                    rows,
                    cat,
                    (*(&raw mut stock as *mut TakeoffRecord338).offset(i as isize)).code,
                    (*(&raw mut stock as *mut TakeoffRecord338).offset(i as isize)).label,
                    if (wire as i32) != 0 {
                        c"lf".as_ptr().cast_mut()
                    } else {
                        c"ea".as_ptr().cast_mut()
                    },
                    q,
                    (*(&raw mut stock as *mut TakeoffRecord338).offset(i as isize)).cost,
                );
                if (wire as i32) != 0 && !r.is_null() {
                    setstr(
                        r,
                        c"notes".as_ptr().cast_mut(),
                        c"Drawn connections x 1.2 plus home runs to the panel"
                            .as_ptr()
                            .cast_mut(),
                    );
                }
            }
            i += 1;
        }
    }
}
