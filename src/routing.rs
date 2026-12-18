use crate::*;
/* Ports use object-local coordinates. A double vanity has two distinct drain
keys, so changing its size or rotation keeps both connections attached. */

unsafe fn quarter(x: f64) -> f64 {
    return floor(x * 4.0f64 + 0.5f64) * 0.25f64;
}

unsafe fn local_point(o: *mut Json, x: f64, y: f64) -> V {
    let p: V = add(
        xy(o),
        rotate(
            v(
                if (flag(o, c"mirrored".as_ptr().cast_mut()) as i32) != 0 {
                    (-x)
                } else {
                    x
                },
                y,
            ),
            num(o, c"rotation".as_ptr().cast_mut()),
        ),
    );
    return v(quarter(p.x), quarter(p.y));
}

unsafe fn add_port(
    ports: *mut Json,
    key: *mut i8,
    type_: *mut i8,
    system: *mut i8,
    q: V,
    size: f64,
    rise: f64,
) -> *mut Json {
    let mut name: [i8; 256] = [0; 256];
    format_utf8!(
        ((&raw mut name) as *mut i8),
        size_of::<[i8; 256]>(),
        c"%.210s|%.32s".as_ptr().cast_mut(),
        key,
        type_
    );
    let a: *mut Json = push(ports, point(q));
    setstr(a, c"id".as_ptr().cast_mut(), &raw mut name as *mut i8);
    setstr(a, c"key".as_ptr().cast_mut(), key);
    setstr(a, c"type".as_ptr().cast_mut(), type_);
    setstr(a, c"system".as_ptr().cast_mut(), system);
    setnum(a, c"size".as_ptr().cast_mut(), size);
    setnum(a, c"rise".as_ptr().cast_mut(), rise);
    return a;
}

unsafe fn gas_fuel(fuel: *mut i8) -> bool {
    let mut low: [i8; 96] = [0; 96];
    snprintf(
        &raw mut low as *mut i8,
        size_of::<[i8; 96]>(),
        c"%s".as_ptr().cast_mut(),
        fuel,
    );
    CharLowerBuffA(
        &raw mut low as *mut i8,
        strlen(&raw mut low as *mut i8) as u32,
    );
    return !strstr(&raw mut low as *mut i8, c"gas".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut low as *mut i8, c"propane".as_ptr().cast_mut()).is_null()
        || !strstr(&raw mut low as *mut i8, c"lp".as_ptr().cast_mut()).is_null();
}

unsafe fn mech(o: *mut Json) -> *mut Json {
    return get(definition(app.lib, o), c"mep".as_ptr().cast_mut());
}

unsafe fn handler(o: *mut Json) -> bool {
    return (is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"mep-gas-furnace".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            o,
            c"catalogId".as_ptr().cast_mut(),
            c"mep-air-handler".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

#[no_mangle]
pub unsafe extern "C" fn mep_ports(p: *mut Json, o: *mut Json) -> *mut Json {
    let it: *mut Json = definition(app.lib, o);
    let ports: *mut Json = node(ARRAY);
    if it.is_null() {
        return ports;
    }
    let mut prof: *mut Json = get(it, c"fixtureProfile".as_ptr().cast_mut());
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let gas: *mut Json = get(it, c"gasProfile".as_ptr().cast_mut());
    let meta: *mut Json = get(it, c"mep".as_ptr().cast_mut());
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let d: f64 = num(o, c"depth".as_ptr().cast_mut()) * 0.5f64;
    let mut back: f64 = (-d) + fmin(2.0f64, d);
    let z: f64 = num(o, c"elevation".as_ptr().cast_mut());
    let off: f64 = fmin(4.0f64, w / 3.0f64);
    let mut units0: i32 = if !prof.is_null() { 1 } else { 0 };
    let mut center: [f64; 2] = [0.0; 2];
    let mut drainY: f64 = (-d) + fmin(num(prof, c"drainFromBack".as_ptr().cast_mut()), d);
    let mut ventY: f64 = (-d) - 2.0f64;
    if !cabinet_type(o).is_null() {
        let c: Cabinet = cabinet(p, o);
        let mut b: [Basin; 2] = [zeroed::<Basin>(); 2];
        let n: i32 = cabinet_basins(c, &raw mut b as *mut Basin);
        units0 = 0;
        if n != 0 && !(*(&raw mut b as *mut Basin).offset(0isize)).cooktop {
            prof = property(
                app.lib.data,
                if (c.vanity as i32) != 0 {
                    c"items.cab-vanity.fixtureProfile".as_ptr().cast_mut()
                } else {
                    c"items.cab-sink-base.fixtureProfile".as_ptr().cast_mut()
                },
            );
            units0 = if (c.vanity as i32) != 0 { n } else { 1 };
            let mut rear: f64 = (*(&raw mut b as *mut Basin).offset(0isize)).center.y
                - (*(&raw mut b as *mut Basin).offset(0isize)).d * 0.5f64;
            {
                let mut i: i32 = 0;
                while i < n {
                    {
                        rear = fmin(
                            rear,
                            (*(&raw mut b as *mut Basin).offset(i as isize)).center.y
                                - (*(&raw mut b as *mut Basin).offset(i as isize)).d * 0.5f64,
                        );
                        (*(&raw mut center as *mut f64).offset(i as isize)) =
                            if (c.vanity as i32) != 0 {
                                (*(&raw mut b as *mut Basin).offset(i as isize)).center.x
                            } else {
                                (*(&raw mut b as *mut Basin).offset(0isize)).faucet.x
                            };
                    }
                    i += 1;
                }
            }
            back = fmax((-d) + 2.0f64, rear - 4.0f64);
            drainY = back + 1.0f64;
            ventY = back - 2.0f64;
        }
    }
    {
        let mut k: i32 = 0;
        while k < units0 {
            {
                let mut key: [i8; 224] = [0; 224];
                if units0 > 1 {
                    format_utf8!(
                        ((&raw mut key) as *mut i8),
                        size_of::<[i8; 224]>(),
                        c"%.210s#%d".as_ptr().cast_mut(),
                        id(o),
                        (k + 1)
                    );
                } else {
                    format_utf8!(
                        ((&raw mut key) as *mut i8),
                        size_of::<[i8; 224]>(),
                        c"%.210s".as_ptr().cast_mut(),
                        id(o)
                    );
                }
                let x: f64 = *(&raw mut center as *mut f64).offset(k as isize);
                let rise: f64 = num(prof, c"supplyHeight".as_ptr().cast_mut());
                let size: f64 = num(prof, c"supplySize".as_ptr().cast_mut());
                if flag(prof, c"hot".as_ptr().cast_mut()) {
                    add_port(
                        ports,
                        &raw mut key as *mut i8,
                        c"hot".as_ptr().cast_mut(),
                        c"hot".as_ptr().cast_mut(),
                        local_point(
                            o,
                            x - (if (flag(prof, c"cold".as_ptr().cast_mut()) as i32) != 0 {
                                off
                            } else {
                                0.0f64
                            }),
                            back,
                        ),
                        size,
                        rise,
                    );
                }
                if flag(prof, c"cold".as_ptr().cast_mut()) {
                    add_port(
                        ports,
                        &raw mut key as *mut i8,
                        c"cold".as_ptr().cast_mut(),
                        c"cold".as_ptr().cast_mut(),
                        local_point(
                            o,
                            x + (if (flag(prof, c"hot".as_ptr().cast_mut()) as i32) != 0 {
                                off
                            } else {
                                0.0f64
                            }),
                            back,
                        ),
                        size,
                        rise,
                    );
                }
                if flag(prof, c"drain".as_ptr().cast_mut()) {
                    let vent: V = local_point(o, x, ventY);
                    let drain: *mut Json = add_port(
                        ports,
                        &raw mut key as *mut i8,
                        c"drain".as_ptr().cast_mut(),
                        c"dwv".as_ptr().cast_mut(),
                        local_point(o, x, drainY),
                        num(prof, c"drainSize".as_ptr().cast_mut()),
                        num(prof, c"drainHeight".as_ptr().cast_mut()),
                    );
                    setpt(drain, c"vent".as_ptr().cast_mut(), vent);
                    if flag(prof, c"vented".as_ptr().cast_mut()) {
                        add_port(
                            ports,
                            &raw mut key as *mut i8,
                            c"vent".as_ptr().cast_mut(),
                            c"dwv".as_ptr().cast_mut(),
                            vent,
                            if num(prof, c"drainSize".as_ptr().cast_mut()) >= 3.0f64 {
                                2.0f64
                            } else {
                                1.5f64
                            },
                            num(prof, c"drainHeight".as_ptr().cast_mut()),
                        );
                    }
                }
            }
            k += 1;
        }
    }
    let mut fuel: *mut Json = get(props, c"fuel".as_ptr().cast_mut());
    if fuel.is_null() {
        fuel = property(it, c"defaultProps.fuel".as_ptr().cast_mut());
    }
    if ((if !fuel.is_null() && (*fuel).kind == STRING {
        (gas_fuel(str(fuel)) as i32)
    } else {
        ((gas != (null_mut::<c_void>() as *mut Json)) as i32)
    }) != 0)
    {
        let h: f64 = if !fuel.is_null() {
            ((if (is(
                o,
                c"catalogId".as_ptr().cast_mut(),
                c"mep-tankless-water-heater".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                0
            } else {
                12
            }) as f64)
        } else {
            num(gas, c"height".as_ptr().cast_mut())
        };
        let tap: *mut Json = add_port(
            ports,
            id(o),
            c"gas".as_ptr().cast_mut(),
            c"gas".as_ptr().cast_mut(),
            local_point(o, fmin(w * 0.25f64, 6.0f64), (-d) + fmin(2.0f64, d)),
            0.5f64,
            fmax(h, z),
        );
        if !meta.is_null() {
            setbool(tap, c"equipment".as_ptr().cast_mut(), true);
        }
    }
    if is(
        meta,
        c"role".as_ptr().cast_mut(),
        c"water-heater".as_ptr().cast_mut(),
    ) {
        let r: f64 = fmin(w * 0.5f64, d);
        let top: f64 = z + num(o, c"height".as_ptr().cast_mut()) * 0.9f64;
        add_port(
            ports,
            id(o),
            c"wh-hot".as_ptr().cast_mut(),
            c"hot".as_ptr().cast_mut(),
            local_point(o, r * 0.62f64, (-r) * 0.2f64),
            0.75f64,
            top,
        );
        add_port(
            ports,
            id(o),
            c"wh-cold".as_ptr().cast_mut(),
            c"cold".as_ptr().cast_mut(),
            local_point(o, (-r) * 0.62f64, (-r) * 0.2f64),
            0.75f64,
            top,
        );
    }
    if (is(
        meta,
        c"role".as_ptr().cast_mut(),
        c"supply-register".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            meta,
            c"role".as_ptr().cast_mut(),
            c"return-grille".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let supply: bool = is(
            meta,
            c"role".as_ptr().cast_mut(),
            c"supply-register".as_ptr().cast_mut(),
        );
        let wall: bool = is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"wall".as_ptr().cast_mut(),
        );
        let high: bool = is(
            it,
            c"mount".as_ptr().cast_mut(),
            c"ceiling".as_ptr().cast_mut(),
        );
        let l: *mut Json = find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        );
        let mut cfm: f64 = number(
            props,
            c"cfm".as_ptr().cast_mut(),
            num(
                get(it, c"defaultProps".as_ptr().cast_mut()),
                c"cfm".as_ptr().cast_mut(),
            ),
        );
        if cfm <= 0.0f64 {
            cfm = (if (supply as i32) != 0 { 100 } else { 400 }) as f64;
        }
        let size: f64 = ((if cfm <= 60.0f64 {
            5
        } else {
            (if cfm <= 110.0f64 {
                6
            } else {
                (if cfm <= 160.0f64 {
                    7
                } else {
                    (if cfm <= 220.0f64 {
                        8
                    } else {
                        (if cfm <= 350.0f64 { 10 } else { 12 })
                    })
                })
            })
        }) as f64);
        let h: f64 = if (wall as i32) != 0 {
            (z + num(o, c"height".as_ptr().cast_mut()) * 0.5f64)
        } else {
            (if (high as i32) != 0 {
                num(l, c"height".as_ptr().cast_mut())
            } else {
                z
            })
        };
        let port: *mut Json = add_port(
            ports,
            id(o),
            if (supply as i32) != 0 {
                c"supply-duct".as_ptr().cast_mut()
            } else {
                c"return-duct".as_ptr().cast_mut()
            },
            c"air".as_ptr().cast_mut(),
            if (wall as i32) != 0 {
                local_point(o, 0.0f64, -d)
            } else {
                xy(o)
            },
            size,
            h,
        );
        setnum(port, c"cfm".as_ptr().cast_mut(), cfm);
        setbool(
            port,
            c"ceiling".as_ptr().cast_mut(),
            (high as i32) != 0 || ((wall as i32) != 0 && h > 48.0f64),
        );
    }
    return ports;
}

unsafe fn level_ports(p: *mut Json, level: *mut i8) -> *mut Json {
    let objs: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let ports: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objs) {
            {
                let o: *mut Json = at(objs, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), level) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let a: *mut Json = mep_ports(p, o);
                {
                    let mut j: i32 = 0;
                    while j < count(a) {
                        push(ports, at(a, j));
                        j += 1;
                    }
                }
                (*a).n = 0;
                drop(a);
            }
            i += 1;
        }
    }
    return ports;
}

unsafe fn follow_ends(p: *mut Json) {
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    let objs: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut index: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while i < count(runs) {
            {
                let r: *mut Json = at(runs, i);
                {
                    let mut end: i32 = 0;
                    'cycle2: while end < 2 {
                        {
                            let field: *mut i8 = if end != 0 {
                                c"endAt".as_ptr().cast_mut()
                            } else {
                                c"startAt".as_ptr().cast_mut()
                            };
                            let key: *mut i8 = text(r, field);
                            if (*key) == 0 {
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            if index.is_null() {
                                index = node(OBJECT);
                                {
                                    let mut j: i32 = 0;
                                    while j < count(objs) {
                                        {
                                            let o: *mut Json = at(objs, j);
                                            let a: *mut Json = mep_ports(p, o);
                                            {
                                                let mut k: i32 = 0;
                                                while k < count(a) {
                                                    {
                                                        let port: *mut Json = at(a, k);
                                                        setstr(
                                                            port,
                                                            c"levelId".as_ptr().cast_mut(),
                                                            text(o, c"levelId".as_ptr().cast_mut()),
                                                        );
                                                        put(index, id(port), port);
                                                    }
                                                    k += 1;
                                                }
                                            }
                                            (*a).n = 0;
                                            drop(a);
                                        }
                                        j += 1;
                                    }
                                }
                            }
                            let port: *mut Json = get(index, key);
                            let pts: *mut Json = get(r, c"pts".as_ptr().cast_mut());
                            if port.is_null()
                                || !is(
                                    port,
                                    c"levelId".as_ptr().cast_mut(),
                                    text(r, c"levelId".as_ptr().cast_mut()),
                                )
                                || !is(
                                    port,
                                    c"system".as_ptr().cast_mut(),
                                    text(run_info(r), c"system".as_ptr().cast_mut()),
                                )
                            {
                                unset(r, field);
                                {
                                    end += 1;
                                    continue 'cycle2;
                                }
                            }
                            if dist(
                                xy(port),
                                xy(at(pts, if end != 0 { (count(pts) - 1) } else { 0 })),
                            ) > 0.01f64
                            {
                                run_move_end(r, end == 0, xy(port));
                            }
                        }
                        end += 1;
                    }
                }
            }
            i += 1;
        }
    }
    drop(index);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RouteWall {
    pub a: V,
    pub b: V,
    pub out: V,
    pub half: f64,
    pub exterior: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct WallLine {
    pub base: f64,
    pub half: f64,
    pub ext: f64,
    pub in_: f64,
    pub side: i32,
    pub n: i32,
    pub segments: *mut Range1,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Trunk {
    pub vertical: bool,
    pub side: i32,
    pub base: f64,
    pub half: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Network {
    pub walls: *mut RouteWall,
    pub n: i32,
    pub ng: [i32; 2],
    pub groups: [*mut WallLine; 2],
    pub p: *mut Json,
    pub level: *mut Json,
    pub runs: *mut Json,
    pub ports: *mut Json,
    pub opts: *mut Json,
    pub budget: u64,
    pub limit: bool,
}
unsafe fn axis(a: V, vertical: bool) -> f64 {
    return if (vertical as i32) != 0 { a.y } else { a.x };
}

unsafe fn coord(s: f64, c: f64, vertical: bool) -> V {
    return if (vertical as i32) != 0 {
        v(c, s)
    } else {
        v(s, c)
    };
}

unsafe extern "C" fn compare_range(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = (*(a as *mut Range1)).lo;
    let y: f64 = (*(b as *mut Range1)).lo;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe extern "C" fn compare_number(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn group_lines(net: *mut Network, vertical: bool) {
    let groups: *mut WallLine = (resize(
        null_mut::<c_void>(),
        ((((*net).n as usize) + 1usize) * size_of::<WallLine>()),
    ) as *mut WallLine);
    let mut n: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*net).n {
            {
                let w: RouteWall = *(*net).walls.offset(j as isize);
                let len: f64 = dist(w.a, w.b);
                if len < 12.0f64 || fabs(axis(sub(w.b, w.a), !vertical)) > len * 0.02f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let base: f64 = floor(axis(add(w.a, w.b), !vertical) + 0.5f64) * 0.5f64;
                let mut i: i32 = 0;
                while (i < n && (*groups.offset(i as isize)).base != base) {
                    i += 1;
                }
                if i == n {
                    (*groups.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = WallLine {
                        base: base,
                        ..zeroed()
                    };
                }
                let g: *mut WallLine = groups.offset(i as isize);
                (*g).half = fmax((*g).half, w.half);
                if w.exterior {
                    (*g).ext += len;
                    let out: f64 = axis(w.out, !vertical);
                    if fabs(out) > 0.5f64 {
                        (*g).side = if out > 0.0f64 { 1 } else { (-1i32) };
                    }
                } else {
                    (*g).in_ += len;
                }
                let a: f64 = axis(w.a, vertical);
                let b: f64 = axis(w.b, vertical);
                (*g).segments = (resize(
                    (*g).segments as *mut c_void,
                    ((((*g).n as usize) + 1usize) * size_of::<Range1>()),
                ) as *mut Range1);
                (*(*g).segments.offset({
                    let place = &raw mut (*g).n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = Range1 {
                    lo: fmin(a, b),
                    hi: fmax(a, b),
                };
            }
            j += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            qsort(
                (*groups.offset(i as isize)).segments as *mut c_void,
                (*groups.offset(i as isize)).n as usize,
                size_of::<Range1>(),
                compare_range as *mut c_void,
            );
            i += 1;
        }
    }
    (*(&raw mut (*net).groups as *mut *mut WallLine).offset(vertical as isize)) = groups;
    (*(&raw mut (*net).ng as *mut i32).offset(vertical as isize)) = n;
}

unsafe fn read_walls(net: *mut Network) {
    let mut f: Faces = detect((*net).p, id((*net).level));
    if (f.limited as i32) != 0 || f.edges > 8192 {
        (*net).limit = true;
        free_faces(&raw mut f);
        return;
    }
    (*net).walls = (resize(
        null_mut::<c_void>(),
        (((f.edges as usize) + 1usize) * size_of::<RouteWall>()),
    ) as *mut RouteWall);
    {
        let mut i: i32 = 0;
        'cycle1: while i < f.edges {
            {
                let e: Stretch = *f.edge.offset(i as isize);
                let wall: *mut Json = e.wall;
                if (is(
                    wall,
                    c"kind".as_ptr().cast_mut(),
                    c"invisible".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"divider".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"railing".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (is(
                        wall,
                        c"kind".as_ptr().cast_mut(),
                        c"fence".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let n: V = perp(unit(sub(e.b, e.a)));
                let ext: bool = ((e.left >= 0) as i32) != ((e.right >= 0) as i32);
                (*(*net).walls.offset({
                    let place = &raw mut (*net).n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = RouteWall {
                    a: e.a,
                    b: e.b,
                    out: if e.left >= 0 { mul(n, -1i32 as f64) } else { n },
                    half: num(wall, c"thickness".as_ptr().cast_mut()) * 0.5f64,
                    exterior: ext,
                };
            }
            i += 1;
        }
    }
    free_faces(&raw mut f);
    group_lines(net, false);
    group_lines(net, true);
}

unsafe fn free_network(net: *mut Network) {
    {
        let mut k: i32 = 0;
        while k < 2 {
            {
                {
                    let mut i: i32 = 0;
                    while (i < (*(&raw mut (*net).ng as *mut i32).offset(k as isize))) {
                        free(
                            (*(*(&raw mut (*net).groups as *mut *mut WallLine).offset(k as isize))
                                .offset(i as isize))
                            .segments as *mut c_void,
                        );
                        i += 1;
                    }
                }
                free(
                    *(&raw mut (*net).groups as *mut *mut WallLine).offset(k as isize)
                        as *mut c_void,
                );
            }
            k += 1;
        }
    }
    free((*net).walls as *mut c_void);
    drop((*net).ports);
    drop((*net).runs);
}

unsafe fn coverage(g: *mut WallLine, mut lo: f64, hi: f64) -> f64 {
    let mut total: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < (*g).n && lo < hi {
            {
                let s: Range1 = *(*g).segments.offset(i as isize);
                let a: f64 = fmax(lo, s.lo);
                let b: f64 = fmin(hi, s.hi);
                if b > a {
                    total += b - a;
                    lo = b;
                }
            }
            i += 1;
        }
    }
    return total;
}

unsafe fn crossings(net: *mut Network, a: V, b: V) -> i32 {
    let r: V = sub(b, a);
    let len: f64 = length(r);
    if len < 0.5f64 {
        return 0;
    }
    if ((*net).budget < (((*net).n as u32) as u64)) {
        (*net).limit = true;
        return 0;
    }
    (*net).budget -= ((*net).n as u32) as u64;
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*net).n {
            {
                let w: RouteWall = *(*net).walls.offset(i as isize);
                let d: V = sub(w.a, a);
                let s: V = sub(w.b, w.a);
                let det: f64 = cross(r, s);
                if fabs(det) < 1e-09f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(d, s) / det;
                let u: f64 = cross(d, r) / det;
                let et: f64 = 0.5f64 / len;
                let eu: f64 = 0.5f64 / length(s);
                if t > et && t < 1.0f64 - et && u > (-eu) && u < 1.0f64 + eu {
                    n += 1;
                }
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn trunk_at(t: Trunk, gap: f64, shift: f64) -> f64 {
    return t.base
        + (if t.side != 0 {
            ((t.side as f64) * (t.half + gap))
        } else {
            shift
        });
}

unsafe fn choose_trunk(
    net: *mut Network,
    source: V,
    ports: *mut *mut Json,
    n: i32,
    gap: f64,
) -> Trunk {
    let mut best: f64 = f64::INFINITY;
    let mut line: Trunk = zeroed::<Trunk>();
    let values: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((n as usize) + 1usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut k: i32 = 0;
        while k < 2 && !(*net).limit {
            {
                let vert: bool = k != 0;
                let mut lo: f64 = axis(source, vert);
                let mut hi: f64 = lo;
                (*values.offset(0isize)) = axis(source, !vert);
                {
                    let mut j: i32 = 0;
                    while j < n {
                        {
                            let q: V = xy(*ports.offset(j as isize));
                            (*values.offset((j + 1) as isize)) = axis(q, !vert);
                            lo = fmin(lo, axis(q, vert));
                            hi = fmax(hi, axis(q, vert));
                        }
                        j += 1;
                    }
                }
                qsort(
                    values as *mut c_void,
                    (n as usize) + 1usize,
                    size_of::<f64>(),
                    compare_number as *mut c_void,
                );
                let median: f64 = ((*values.offset((n / 2) as isize))
                    + (*values.offset(((n + 1) / 2) as isize)))
                    * 0.5f64;
                {
                    let mut i: i32 = -1i32;
                    'cycle3: while (i < (*(&raw mut (*net).ng as *mut i32).offset(k as isize))
                        && !(*net).limit)
                    {
                        {
                            let g: *mut WallLine = (if i < 0 {
                                null_mut::<WallLine>()
                            } else {
                                (*(&raw mut (*net).groups as *mut *mut WallLine).offset(k as isize))
                                    .offset(i as isize)
                            });
                            let covered: f64 = if !g.is_null() {
                                coverage(g, lo, hi)
                            } else {
                                0.0f64
                            };
                            if !g.is_null() && covered < fmin((hi - lo) * 0.3f64, 36.0f64) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let ext: bool = !g.is_null() && (*g).ext > (*g).in_;
                            {
                                let mut side: i32 = if !g.is_null() { (-1i32) } else { 0 };
                                'cycle4: while side <= 1 {
                                    {
                                        if (ext as i32) != 0 && side == (*g).side {
                                            {
                                                side += 2;
                                                continue 'cycle4;
                                            }
                                        }
                                        let t: Trunk = Trunk {
                                            vertical: vert,
                                            side: side,
                                            base: if !g.is_null() { (*g).base } else { median },
                                            half: if !g.is_null() { (*g).half } else { 0.0f64 },
                                        };
                                        let c: f64 = trunk_at(t, gap, 0.0f64);
                                        let mut cost: f64 = (hi - lo)
                                            + 0.6f64 * fmax(0.0f64, hi - lo - covered)
                                            + (if (ext as i32) != 0 {
                                                (0.15f64 * covered)
                                            } else {
                                                0.0f64
                                            });
                                        cost +=
                                            (24 * crossings(
                                                net,
                                                coord(lo, c, vert),
                                                coord(hi, c, vert),
                                            )) as f64;
                                        {
                                            let mut j: i32 = -1i32;
                                            while j < n && cost < best {
                                                {
                                                    let q: V = (if j < 0 {
                                                        source
                                                    } else {
                                                        xy(*ports.offset(j as isize))
                                                    });
                                                    cost += fabs(axis(q, !vert) - c)
                                                        + ((24
                                                            * crossings(
                                                                net,
                                                                q,
                                                                coord(axis(q, vert), c, vert),
                                                            ))
                                                            as f64);
                                                }
                                                j += 1;
                                            }
                                        }
                                        if cost < best - 1e-06f64 {
                                            best = cost;
                                            line = t;
                                        }
                                    }
                                    side += 2;
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    free(values as *mut c_void);
    return line;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct LegSet {
    pub leg: *mut f64,
    pub avoid: *mut f64,
    pub n: i32,
    pub m: i32,
    pub index: i32,
}
unsafe fn occupied(used: LegSet, c: f64, eps: f64, only_avoid: bool) -> bool {
    {
        let mut i: i32 = 0;
        while i < used.m {
            if (fabs((*used.avoid.offset(i as isize)) - c) < eps) {
                return true;
            }
            i += 1;
        }
    }
    if !only_avoid {
        {
            let mut i: i32 = 0;
            while i < used.n {
                if (i != used.index && fabs((*used.leg.offset(i as isize)) - c) < eps) {
                    return true;
                }
                i += 1;
            }
        }
    }
    return false;
}

unsafe fn wall_leg(net: *mut Network, a: V, b: V, vert: bool, gap: f64, used: LegSet) -> f64 {
    let start: f64 = axis(a, vert);
    let end: f64 = axis(b, vert);
    let lo: f64 = fmin(start, end);
    let hi: f64 = fmax(start, end);
    let span: f64 = hi - lo;
    let original: f64 = axis(a, !vert);
    let mut choice: f64 = original;
    if span < 96.0f64 {
        return original;
    }
    let mut best: f64 = 0.6f64 * span + ((24 * crossings(net, a, b)) as f64);
    {
        let mut j: i32 = 0;
        'cycle1: while (j < (*(&raw mut (*net).ng as *mut i32).offset(vert as isize))
            && !(*net).limit)
        {
            {
                let g: *mut WallLine = (*(&raw mut (*net).groups as *mut *mut WallLine)
                    .offset(vert as isize))
                .offset(j as isize);
                let covered: f64 = coverage(g, lo, hi);
                if covered < span * 0.5f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let ext: bool = (*g).ext > (*g).in_;
                {
                    let mut side: i32 = -1i32;
                    'cycle2: while side <= 1 {
                        {
                            if (ext as i32) != 0 && side == (*g).side {
                                {
                                    side += 2;
                                    continue 'cycle2;
                                }
                            }
                            let mut c: f64 = quarter((*g).base + (side as f64) * ((*g).half + gap));
                            {
                                let mut i: i32 = 0;
                                while (i < 3 && (occupied(used, c, 2.5f64, false) as i32) != 0) {
                                    c += (side * 3) as f64;
                                    i += 1;
                                }
                            }
                            if occupied(used, c, 2.5f64, false) {
                                {
                                    side += 2;
                                    continue 'cycle2;
                                }
                            }
                            let jog: f64 = fabs(c - original);
                            if jog < 0.5f64 || jog > fmax(48.0f64, span * 0.25f64) {
                                {
                                    side += 2;
                                    continue 'cycle2;
                                }
                            }
                            let u: V = coord(start, c, vert);
                            let v0: V = coord(end, c, vert);
                            let cost: f64 = 2.0f64 * jog
                                + 0.6f64 * (span - covered)
                                + (if (ext as i32) != 0 {
                                    (0.15f64 * covered)
                                } else {
                                    0.0f64
                                })
                                + ((24
                                    * (crossings(net, a, u)
                                        + crossings(net, u, v0)
                                        + crossings(net, v0, b)))
                                    as f64);
                            if cost < best - 1e-06f64 {
                                best = cost;
                                choice = c;
                            }
                        }
                        side += 2;
                    }
                }
            }
            j += 1;
        }
    }
    return choice;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Service {
    pub kind: *mut i8,
    pub route: *mut i8,
    pub gap: f64,
    pub shift: f64,
    pub size: f64,
    pub rise: f64,
    pub width: f64,
    pub drain: bool,
    pub avoid_inlet: bool,
    pub inlet: V,
}
unsafe fn lay(net: *mut Network, spec: Service, q: *mut V, n: i32, branch: *mut Json, feed: bool) {
    let pts: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            push(
                pts,
                point(*q.offset(
                    (if (spec.drain as i32) != 0 {
                        (n - i - 1)
                    } else {
                        i
                    }) as isize,
                )),
            );
            i += 1;
        }
    }
    let r: *mut Json = new_run((*net).runs, id((*net).level), spec.kind, pts, true);
    drop(pts);
    if r.is_null() {
        return;
    }
    setstr(r, c"elevation".as_ptr().cast_mut(), spec.route);
    setnum(
        r,
        c"size".as_ptr().cast_mut(),
        if !branch.is_null() {
            num(branch, c"size".as_ptr().cast_mut())
        } else {
            spec.size
        },
    );
    if spec.drain {
        setnum(r, c"slope".as_ptr().cast_mut(), 0.25f64);
    }
    if spec.width > 0.0f64 {
        setstr(
            r,
            c"shape".as_ptr().cast_mut(),
            if !branch.is_null() {
                c"round".as_ptr().cast_mut()
            } else {
                c"rect".as_ptr().cast_mut()
            },
        );
        if branch.is_null() {
            setnum(r, c"ductWidth".as_ptr().cast_mut(), spec.width);
            setnum(r, c"ductHeight".as_ptr().cast_mut(), 8.0f64);
        } else {
            unset(r, c"ductWidth".as_ptr().cast_mut());
            unset(r, c"ductHeight".as_ptr().cast_mut());
        }
    }
    let h: f64 = if !branch.is_null() {
        num(branch, c"rise".as_ptr().cast_mut())
    } else {
        spec.rise
    };
    if ((!branch.is_null() || (feed as i32) != 0)
        && fpclassify(2, 1, -1i32, -2i32, 0, h as f64) <= 0)
    {
        setnum(
            r,
            (if (((branch != (null_mut::<c_void>() as *mut Json)) as i32) != (spec.drain as i32)) {
                c"riseEnd".as_ptr().cast_mut()
            } else {
                c"riseStart".as_ptr().cast_mut()
            }),
            h,
        );
    }
}

unsafe fn clear_header(ports: *mut *mut Json, n: i32, vert: bool, at0: f64) -> bool {
    {
        let mut i: i32 = 0;
        while i < n {
            if (fabs(axis(xy(*ports.offset(i as isize)), !vert) - at0) < 1.0f64) {
                return false;
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn crosses_inlet(q: *mut V, n: i32, inlet: V) -> bool {
    {
        let mut i: i32 = 1;
        while i < n {
            {
                let near0: V = closest(inlet, *q.offset((i - 1) as isize), *q.offset(i as isize));
                if dist(near0, *q.offset(0isize)) > 0.01f64 && dist(near0, inlet) < 0.75f64 {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn route_lines(
    net: *mut Network,
    spec: Service,
    source: V,
    ports: *mut *mut Json,
    n: i32,
    line: Trunk,
    output: *mut f64,
    avoid: *mut f64,
    other: i32,
) {
    if n == 0 || ((*net).limit as i32) != 0 {
        return;
    }
    let vert: bool = line.vertical;
    let mut c: f64 = quarter(trunk_at(line, spec.gap, spec.shift));
    let away: i32 = if line.side != 0 {
        line.side
    } else {
        (if spec.shift < 0.0f64 { (-1i32) } else { 1 })
    };
    {
        let mut step: i32 = 0;
        'cycle1: while step < 400 {
            if clear_header(ports, n, vert, c + ((step * away) as f64)) {
                c += (step * away) as f64;
                break 'cycle1;
            }
            step += 1;
        }
    }
    let legs: *mut f64 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<f64>())) as *mut f64);
    let mut low: f64 = f64::INFINITY;
    let mut high: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*legs.offset(i as isize)) = axis(xy(*ports.offset(i as isize)), vert);
                low = fmin(low, *legs.offset(i as isize));
                high = fmax(high, *legs.offset(i as isize));
            }
            i += 1;
        }
    }
    let mut start: V = source;
    let mut entry: f64 = 0.0f64;
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = 0.0f64;
    let mut main_path: [V; 5] = [zeroed::<V>(); 5];
    let mut m: i32 = 0;
    {
        let mut attempt: i32 = 0;
        'cycle3: while attempt < 2 {
            {
                entry = wall_leg(
                    net,
                    start,
                    coord(axis(start, vert), c, vert),
                    !vert,
                    spec.gap,
                    zeroed::<LegSet>(),
                );
                hi = fmax(high, entry);
                lo = fmin(low, entry);
                let to_high: bool = hi - entry >= entry - lo;
                m = 0;
                if attempt != 0 {
                    (*(&raw mut main_path as *mut V).offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = source;
                }
                (*(&raw mut main_path as *mut V).offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = start;
                (*(&raw mut main_path as *mut V).offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = coord(entry, axis(start, !vert), vert);
                (*(&raw mut main_path as *mut V).offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = coord(entry, c, vert);
                (*(&raw mut main_path as *mut V).offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = coord(if (to_high as i32) != 0 { hi } else { lo }, c, vert);
                if !spec.avoid_inlet || !crosses_inlet(&raw mut main_path as *mut V, m, spec.inlet)
                {
                    break 'cycle3;
                }
                start = coord(
                    axis(source, vert),
                    (axis(source, !vert)
                        + ((if axis(source, !vert) - c < 0.0f64 {
                            (-4i32)
                        } else {
                            4
                        }) as f64)),
                    vert,
                );
            }
            attempt += 1;
        }
    }
    lay(
        net,
        spec,
        &raw mut main_path as *mut V,
        m,
        null_mut::<Json>(),
        true,
    );
    let second: f64 = if hi - entry >= entry - lo { lo } else { hi };
    if fabs(second - entry) > 0.5f64 {
        let mut path: [V; 2] = [coord(entry, c, vert), coord(second, c, vert)];
        lay(
            net,
            spec,
            &raw mut path as *mut V,
            2,
            null_mut::<Json>(),
            false,
        );
    }
    {
        let mut i: i32 = 0;
        while i < n && !(*net).limit {
            {
                let target: V = xy(*ports.offset(i as isize));
                let s: f64 = *legs.offset(i as isize);
                let used: LegSet = LegSet {
                    leg: legs,
                    avoid: avoid,
                    n: n,
                    m: other,
                    index: i,
                };
                let mut k: f64 = wall_leg(net, coord(s, c, vert), target, !vert, spec.gap, used);
                if k == s && (occupied(used, s, 1.0f64, true) as i32) != 0 {
                    let mut offsets: [f64; 4] = [3.0f64, -3i32 as f64, 6.0f64, -6i32 as f64];
                    {
                        let mut j: i32 = 0;
                        'cycle5: while (j < ((size_of::<[f64; 4]>() / size_of::<f64>()) as i32)) {
                            if !occupied(
                                used,
                                s + (*(&raw mut offsets as *mut f64).offset(j as isize)),
                                1.5f64,
                                false,
                            ) {
                                k = s + (*(&raw mut offsets as *mut f64).offset(j as isize));
                                break 'cycle5;
                            }
                            j += 1;
                        }
                    }
                }
                let mut path: [V; 4] = [
                    coord(clamp(k, lo, hi), c, vert),
                    coord(k, c, vert),
                    coord(k, axis(target, !vert), vert),
                    target,
                ];
                lay(
                    net,
                    spec,
                    &raw mut path as *mut V,
                    4,
                    *ports.offset(i as isize),
                    false,
                );
                (*legs.offset(i as isize)) = k;
                if !output.is_null() {
                    (*output.offset(i as isize)) = k;
                }
            }
            i += 1;
        }
    }
    free(legs as *mut c_void);
}

unsafe fn near_unit(net: *mut Network, kind: *mut i8) -> *mut Json {
    let levels: *mut Json = get((*net).p, c"levels".as_ptr().cast_mut());
    let objs: *mut Json = get((*net).p, c"objects".as_ptr().cast_mut());
    let mut floor0: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if at(levels, i) == (*net).level {
                floor0 = i;
            }
            i += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while k < count(levels) {
            {
                let l: *mut Json = at(levels, if k <= floor0 { (floor0 - k) } else { k });
                {
                    let mut i: i32 = 0;
                    'cycle3: while i < count(objs) {
                        {
                            let o: *mut Json = at(objs, i);
                            if !is(o, c"levelId".as_ptr().cast_mut(), id(l)) {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            if (if strcmp(kind, c"air".as_ptr().cast_mut()) == 0 {
                                (handler(o) as i32)
                            } else {
                                (if strcmp(kind, c"heater".as_ptr().cast_mut()) == 0 {
                                    (is(
                                        mech(o),
                                        c"role".as_ptr().cast_mut(),
                                        c"water-heater".as_ptr().cast_mut(),
                                    ) as i32)
                                } else {
                                    (is(o, c"catalogId".as_ptr().cast_mut(), kind) as i32)
                                })
                            }) != 0
                            {
                                return o;
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn height_at(net: *mut Network, o: *mut Json, h: f64) -> f64 {
    let l: *mut Json = find_id(
        get((*net).p, c"levels".as_ptr().cast_mut()),
        text(o, c"levelId".as_ptr().cast_mut()),
    );
    return (num(l, c"elevation".as_ptr().cast_mut())
        - num((*net).level, c"elevation".as_ptr().cast_mut()))
        + num(o, c"elevation".as_ptr().cast_mut())
        + h;
}

unsafe fn select_ports(net: *mut Network, kind: *mut i8, out: *mut *mut Json) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count((*net).ports) {
            if is(at((*net).ports, i), c"type".as_ptr().cast_mut(), kind) {
                (*out.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = at((*net).ports, i);
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn water_supply(net: *mut Network, route: *mut i8, ports: *mut *mut Json) {
    let heater: *mut Json = near_unit(net, c"heater".as_ptr().cast_mut());
    let valve: *mut Json = near_unit(net, c"mep-main-shutoff".as_ptr().cast_mut());
    if heater.is_null() && valve.is_null() {
        return;
    }
    let nh: i32 = if !heater.is_null() {
        select_ports(net, c"hot".as_ptr().cast_mut(), ports)
    } else {
        0
    };
    let mut nc: i32 = select_ports(net, c"cold".as_ptr().cast_mut(), ports.offset(nh as isize));
    let radius: f64 = fmin(
        num(heater, c"width".as_ptr().cast_mut()),
        num(heater, c"depth".as_ptr().cast_mut()),
    ) * 0.5f64;
    let hot: V = local_point(heater, radius * 0.62f64, (-radius) * 0.2f64);
    let cold: V = local_point(heater, (-radius) * 0.62f64, (-radius) * 0.2f64);
    let top: f64 = height_at(
        net,
        heater,
        num(heater, c"height".as_ptr().cast_mut()) * 0.9f64,
    );
    let mut inlet: *mut Json = null_mut::<Json>();
    if !heater.is_null() && !valve.is_null() {
        inlet = point(cold);
        setnum(inlet, c"rise".as_ptr().cast_mut(), top);
        setnum(inlet, c"size".as_ptr().cast_mut(), 0.75f64);
        (*ports.offset(
            (nh + {
                let place = &raw mut nc;
                let old = *place;
                *place += 1;
                old
            }) as isize,
        )) = inlet;
    }
    if nh + nc != 0 {
        let t: Trunk = choose_trunk(
            net,
            xy(if !heater.is_null() { heater } else { valve }),
            ports,
            nh + nc,
            6.0f64,
        );
        let legs: *mut f64 = ((if nh != 0 {
            resize(null_mut::<c_void>(), ((nh as usize) * size_of::<f64>()))
        } else {
            null_mut::<c_void>()
        }) as *mut f64);
        let warm: Service = Service {
            kind: c"hot".as_ptr().cast_mut(),
            route: route,
            gap: 3.0f64,
            shift: -3i32 as f64,
            size: 0.75f64,
            rise: top,
            width: 0.0f64,
            drain: false,
            avoid_inlet: true,
            inlet: cold,
        };
        route_lines(net, warm, hot, ports, nh, t, legs, null_mut::<f64>(), 0);
        let h: f64 = if !valve.is_null() {
            height_at(
                net,
                valve,
                num(valve, c"height".as_ptr().cast_mut()) * 0.5f64,
            )
        } else {
            top
        };
        let cool: Service = Service {
            kind: c"cold".as_ptr().cast_mut(),
            route: route,
            gap: 6.0f64,
            shift: 3.0f64,
            size: 0.75f64,
            rise: h,
            ..zeroed()
        };
        route_lines(
            net,
            cool,
            if !valve.is_null() { xy(valve) } else { cold },
            ports.offset(nh as isize),
            nc,
            t,
            null_mut::<f64>(),
            legs,
            nh,
        );
        free(legs as *mut c_void);
    }
    drop(inlet);
}

unsafe fn drainage(net: *mut Network, ports: *mut *mut Json) {
    let mut n: i32 = select_ports(net, c"drain".as_ptr().cast_mut(), ports);
    if n == 0 {
        return;
    }
    let mut main_size: f64 = 2.0f64;
    let mut center: V = zeroed::<V>();
    {
        let mut i: i32 = 0;
        while i < n {
            {
                center = add(center, xy(*ports.offset(i as isize)));
                main_size = fmax(
                    main_size,
                    num(*ports.offset(i as isize), c"size".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    center = mul(center, 1.0f64 / (n as f64));
    let mut unit0: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let q: *mut Json = *ports.offset(i as isize);
                if is(
                    q,
                    c"key".as_ptr().cast_mut(),
                    text((*net).opts, c"stack".as_ptr().cast_mut()),
                ) {
                    unit0 = q;
                    break 'cycle2;
                }
                if unit0.is_null()
                    || num(q, c"size".as_ptr().cast_mut()) > num(unit0, c"size".as_ptr().cast_mut())
                    || (num(q, c"size".as_ptr().cast_mut())
                        == num(unit0, c"size".as_ptr().cast_mut())
                        && dist(xy(q), center) < dist(xy(unit0), center))
                {
                    unit0 = q;
                }
            }
            i += 1;
        }
    }
    let stack: V = pt(unit0, c"vent".as_ptr().cast_mut());
    let mut t: Trunk = choose_trunk(net, stack, ports, n, 13.0f64);
    let drain: Service = Service {
        kind: c"drain".as_ptr().cast_mut(),
        route: c"joists".as_ptr().cast_mut(),
        gap: 13.0f64,
        shift: -9i32 as f64,
        size: main_size,
        rise: (-num((*net).level, c"floorThickness".as_ptr().cast_mut())) - 12.0f64,
        width: 0.0f64,
        drain: true,
        ..zeroed()
    };
    route_lines(
        net,
        drain,
        stack,
        ports,
        n,
        t,
        null_mut::<f64>(),
        null_mut::<f64>(),
        0,
    );
    if !option((*net).opts, c"vents".as_ptr().cast_mut(), true) {
        return;
    }
    let nv: i32 = select_ports(net, c"vent".as_ptr().cast_mut(), ports);
    n = 0;
    {
        let mut i: i32 = 0;
        'cycle3: while i < nv {
            {
                let q: V = xy(*ports.offset(i as isize));
                if dist(q, stack) < 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut j: i32 = 0;
                while (j < n && dist(q, xy(*ports.offset(j as isize))) > 0.01f64) {
                    j += 1;
                }
                if j == n {
                    (*ports.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *ports.offset(i as isize);
                }
            }
            i += 1;
        }
    }
    if n == 0 {
        return;
    }
    let levels: *mut Json = get((*net).p, c"levels".as_ptr().cast_mut());
    let mut above: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            if at(levels, i) == (*net).level {
                above = at(levels, i + 1);
            }
            i += 1;
        }
    }
    let h: f64 = if !above.is_null() {
        ((num(above, c"elevation".as_ptr().cast_mut())
            - num((*net).level, c"elevation".as_ptr().cast_mut()))
            + num(above, c"height".as_ptr().cast_mut()))
    } else {
        (num((*net).level, c"height".as_ptr().cast_mut()) + 48.0f64)
    };
    let vent: Service = Service {
        kind: c"vent".as_ptr().cast_mut(),
        route: c"ceiling".as_ptr().cast_mut(),
        gap: 17.0f64,
        shift: -14i32 as f64,
        size: 2.0f64,
        rise: h,
        ..zeroed()
    };
    t = choose_trunk(net, stack, ports, n, 17.0f64);
    route_lines(
        net,
        vent,
        stack,
        ports,
        n,
        t,
        null_mut::<f64>(),
        null_mut::<f64>(),
        0,
    );
}

unsafe fn gas_supply(net: *mut Network, route: *mut i8, ports: *mut *mut Json) {
    let n: i32 = select_ports(net, c"gas".as_ptr().cast_mut(), ports);
    if n == 0 {
        return;
    }
    let meter: *mut Json = near_unit(net, c"mep-gas-meter".as_ptr().cast_mut());
    let mut source: V = xy(meter);
    let mut rise: f64 = f32::NAN as f64;
    if !meter.is_null() {
        rise = height_at(
            net,
            meter,
            num(meter, c"height".as_ptr().cast_mut()) * 0.5f64,
        );
    } else {
        let mut port: V = xy(*ports.offset(0isize));
        {
            let mut i: i32 = 0;
            'cycle1: while i < n {
                if flag(*ports.offset(i as isize), c"equipment".as_ptr().cast_mut()) {
                    port = xy(*ports.offset(i as isize));
                    break 'cycle1;
                }
                i += 1;
            }
        }
        source = port;
        let mut best: f64 = f64::INFINITY;
        {
            let mut j: i32 = 0;
            'cycle2: while j < (*net).n {
                {
                    let w: RouteWall = *(*net).walls.offset(j as isize);
                    if !w.exterior {
                        {
                            j += 1;
                            continue 'cycle2;
                        }
                    }
                    let ab: V = sub(w.b, w.a);
                    let t: f64 = clamp(
                        dot(sub(port, w.a), ab) / fmax(dot(ab, ab), 1e-09f64),
                        0.1f64,
                        0.9f64,
                    );
                    let q: V = sub(add(w.a, mul(ab, t)), mul(w.out, w.half + 2.0f64));
                    if dist(q, port) < best {
                        best = dist(q, port);
                        source = v(quarter(q.x), quarter(q.y));
                    }
                }
                j += 1;
            }
        }
    }
    let t: Trunk = choose_trunk(net, source, ports, n, 9.0f64);
    let gas: Service = Service {
        kind: c"gas".as_ptr().cast_mut(),
        route: route,
        gap: 9.0f64,
        shift: 8.0f64,
        size: if n > 4 { 1.0f64 } else { 0.75f64 },
        rise: rise,
        ..zeroed()
    };
    route_lines(
        net,
        gas,
        source,
        ports,
        n,
        t,
        null_mut::<f64>(),
        null_mut::<f64>(),
        0,
    );
}

unsafe fn ventilation(net: *mut Network, ports: *mut *mut Json) {
    let unit0: *mut Json = near_unit(net, c"air".as_ptr().cast_mut());
    if unit0.is_null() {
        return;
    }
    let supply: i32 = if (option((*net).opts, c"supply".as_ptr().cast_mut(), true) as i32) != 0 {
        select_ports(net, c"supply-duct".as_ptr().cast_mut(), ports)
    } else {
        0
    };
    let returns: i32 = if (option((*net).opts, c"returns".as_ptr().cast_mut(), true) as i32) != 0 {
        select_ports(
            net,
            c"return-duct".as_ptr().cast_mut(),
            ports.offset(supply as isize),
        )
    } else {
        0
    };
    let mut high: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < supply + returns {
            if flag(*ports.offset(i as isize), c"ceiling".as_ptr().cast_mut()) {
                high += 1;
            }
            i += 1;
        }
    }
    let mut route: *mut i8 = text((*net).opts, c"route".as_ptr().cast_mut());
    if !(strcmp(route, c"joists".as_ptr().cast_mut()) == 0)
        && !(strcmp(route, c"ceiling".as_ptr().cast_mut()) == 0)
    {
        route = if high * 2 >= supply + returns {
            c"ceiling".as_ptr().cast_mut()
        } else {
            c"joists".as_ptr().cast_mut()
        };
    }
    {
        let mut k: i32 = 0;
        'cycle2: while k < 2 {
            {
                let all: *mut *mut Json = if k != 0 {
                    ports.offset(supply as isize)
                } else {
                    ports
                };
                let n: i32 = if k != 0 { returns } else { supply };
                if n == 0 {
                    {
                        k += 1;
                        continue 'cycle2;
                    }
                }
                let side: i32 = if k != 0 { 1 } else { (-1i32) };
                let mut total: f64 = 0.0f64;
                {
                    let mut i: i32 = 0;
                    while i < n {
                        total += num(*all.offset(i as isize), c"cfm".as_ptr().cast_mut());
                        i += 1;
                    }
                }
                let w: f64 = clamp(
                    ceil((8.0f64 + total / 60.0f64) * 0.5f64) * 2.0f64,
                    10.0f64,
                    30.0f64,
                );
                let h: f64 = num(unit0, c"height".as_ptr().cast_mut());
                let source: V = local_point(
                    unit0,
                    0.0f64,
                    (side as f64) * num(unit0, c"depth".as_ptr().cast_mut()) * 0.25f64,
                );
                let rise: f64 = height_at(
                    net,
                    unit0,
                    if k != 0 {
                        fmin(12.0f64, h * 0.25f64)
                    } else {
                        h
                    },
                );
                let spec: Service = Service {
                    kind: if k != 0 {
                        c"return-duct".as_ptr().cast_mut()
                    } else {
                        c"supply-duct".as_ptr().cast_mut()
                    },
                    route: route,
                    gap: w * 0.5f64 + 3.0f64,
                    shift: (side as f64) * (w * 0.5f64 + 6.0f64),
                    size: 8.0f64,
                    rise: rise,
                    width: w,
                    ..zeroed()
                };
                let t: Trunk = choose_trunk(net, source, all, n, spec.gap);
                route_lines(
                    net,
                    spec,
                    source,
                    all,
                    n,
                    t,
                    null_mut::<f64>(),
                    null_mut::<f64>(),
                    0,
                );
            }
            k += 1;
        }
    }
}

unsafe fn signature(p: *mut Json, level: *mut i8, hvac: bool, out: *mut i8) {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let objects: *mut Json = get(p, c"objects".as_ptr().cast_mut());
    let mut h: u64 = 0u64;
    let mut dims: [*mut i8; 4] = [
        c"id".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
        c"floorThickness".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let mut j: i32 = 0;
                while (j < ((size_of::<[*mut i8; 4]>() / size_of::<*mut i8>()) as i32)) {
                    h = json_stamp(
                        h,
                        get(
                            at(levels, i),
                            *(&raw mut dims as *mut *mut i8).offset(j as isize),
                        ),
                    );
                    j += 1;
                }
            }
            i += 1;
        }
    }
    let mut wall_fields: [*mut i8; 5] = [
        c"id".as_ptr().cast_mut(),
        c"a".as_ptr().cast_mut(),
        c"b".as_ptr().cast_mut(),
        c"thickness".as_ptr().cast_mut(),
        c"kind".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            if is(at(walls, i), c"levelId".as_ptr().cast_mut(), level) {
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 5]>() / size_of::<*mut i8>()) as i32)) {
                        h = json_stamp(
                            h,
                            get(
                                at(walls, i),
                                *(&raw mut wall_fields as *mut *mut i8).offset(j as isize),
                            ),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut fields: [*mut i8; 12] = [
        c"id".as_ptr().cast_mut(),
        c"catalogId".as_ptr().cast_mut(),
        c"levelId".as_ptr().cast_mut(),
        c"x".as_ptr().cast_mut(),
        c"y".as_ptr().cast_mut(),
        c"rotation".as_ptr().cast_mut(),
        c"width".as_ptr().cast_mut(),
        c"depth".as_ptr().cast_mut(),
        c"height".as_ptr().cast_mut(),
        c"elevation".as_ptr().cast_mut(),
        c"mirrored".as_ptr().cast_mut(),
        c"props".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        'cycle5: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                let meta: *mut Json = mech(o);
                let local: bool = is(o, c"levelId".as_ptr().cast_mut(), level);
                if hvac {
                    if !handler(o)
                        && (!local
                            || (!is(
                                meta,
                                c"role".as_ptr().cast_mut(),
                                c"supply-register".as_ptr().cast_mut(),
                            ) && !is(
                                meta,
                                c"role".as_ptr().cast_mut(),
                                c"return-grille".as_ptr().cast_mut(),
                            )))
                    {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                } else if !is(
                    meta,
                    c"role".as_ptr().cast_mut(),
                    c"water-heater".as_ptr().cast_mut(),
                ) && !is(
                    o,
                    c"catalogId".as_ptr().cast_mut(),
                    c"mep-main-shutoff".as_ptr().cast_mut(),
                ) && !is(
                    o,
                    c"catalogId".as_ptr().cast_mut(),
                    c"mep-gas-meter".as_ptr().cast_mut(),
                ) {
                    if !local {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                    let it: *mut Json = definition(app.lib, o);
                    if get(it, c"fixtureProfile".as_ptr().cast_mut()).is_null()
                        && get(it, c"gasProfile".as_ptr().cast_mut()).is_null()
                        && get(
                            get(it, c"defaultProps".as_ptr().cast_mut()),
                            c"fuel".as_ptr().cast_mut(),
                        )
                        .is_null()
                        && get(
                            get(o, c"props".as_ptr().cast_mut()),
                            c"fuel".as_ptr().cast_mut(),
                        )
                        .is_null()
                        && cabinet_type(o).is_null()
                    {
                        {
                            i += 1;
                            continue 'cycle5;
                        }
                    }
                }
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[*mut i8; 12]>() / size_of::<*mut i8>()) as i32)) {
                        h = json_stamp(
                            h,
                            get(o, *(&raw mut fields as *mut *mut i8).offset(j as isize)),
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    snprintf(out, 32usize, c"c-%016llx".as_ptr().cast_mut(), h);
}

unsafe fn generate(p: *mut Json, level: *mut i8, hvac: bool, opts: *mut Json) -> *mut Json {
    let l: *mut Json = find_id(get(p, c"levels".as_ptr().cast_mut()), level);
    if l.is_null() {
        return null_mut::<Json>();
    }
    let mut net: Network = Network {
        p: p,
        level: l,
        runs: node(OBJECT),
        ports: level_ports(p, level),
        opts: opts,
        budget: 30000000u64,
        ..zeroed()
    };
    if count(net.ports) > 4096 {
        free_network(&raw mut net);
        return null_mut::<Json>();
    }
    push(
        put(net.runs, c"levels".as_ptr().cast_mut(), node(ARRAY)),
        copy(l),
    );
    let a: *mut Json = put(net.runs, c"mepRuns".as_ptr().cast_mut(), node(ARRAY));
    let ports: *mut *mut Json = (resize(
        null_mut::<c_void>(),
        (((count(net.ports) as usize) + 1usize) * size_of::<*mut Json>()),
    ) as *mut *mut Json);
    read_walls(&raw mut net);
    if !net.limit {
        if hvac {
            ventilation(&raw mut net, ports);
        } else {
            let route: *mut i8 = if (is(
                opts,
                c"route".as_ptr().cast_mut(),
                c"ceiling".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"ceiling".as_ptr().cast_mut()
            } else {
                c"joists".as_ptr().cast_mut()
            };
            if option(opts, c"supply".as_ptr().cast_mut(), true) {
                water_supply(&raw mut net, route, ports);
            }
            if option(opts, c"drains".as_ptr().cast_mut(), true) {
                drainage(&raw mut net, ports);
            }
            if option(opts, c"gas".as_ptr().cast_mut(), true) {
                gas_supply(&raw mut net, route, ports);
            }
        }
    }
    let mut out: *mut Json = null_mut::<Json>();
    if !net.limit {
        out = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < count(a) {
                push(out, at(a, i));
                i += 1;
            }
        }
        (*a).n = 0;
    }
    free(ports as *mut c_void);
    free_network(&raw mut net);
    return out;
}

unsafe fn mine(r: *mut Json, level: *mut i8, hvac: bool) -> bool {
    return (flag(r, c"auto".as_ptr().cast_mut()) as i32) != 0
        && (is(r, c"levelId".as_ptr().cast_mut(), level) as i32) != 0
        && (is(
            run_info(r),
            c"family".as_ptr().cast_mut(),
            if (hvac as i32) != 0 {
                c"duct".as_ptr().cast_mut()
            } else {
                c"pipe".as_ptr().cast_mut()
            },
        ) as i32)
            != 0;
}

unsafe fn install_runs(p: *mut Json, level: *mut i8, hvac: bool, runs: *mut Json, replace: bool) {
    let list: *mut Json = ensure(p, c"mepRuns".as_ptr().cast_mut(), ARRAY);
    if replace {
        {
            let mut i: i32 = count(list) - 1;
            while i >= 0 {
                if mine(at(list, i), level, hvac) {
                    clear_entity_bindings(p, at(list, i));
                    remove_at(list, i);
                }
                i -= 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(runs) {
            push(list, at(runs, i));
            i += 1;
        }
    }
    (*runs).n = 0;
    drop(runs);
}

unsafe fn accept_routes(
    p: *mut Json,
    level: *mut i8,
    hvac: bool,
    opts: *mut Json,
    runs: *mut Json,
) {
    let mut config: *mut Json = copy(opts);
    if config.is_null() {
        config = node(OBJECT);
    }
    install_runs(
        p,
        level,
        hvac,
        runs,
        option(config, c"replace".as_ptr().cast_mut(), true),
    );
    let all: *mut Json = ensure(p, c"mepAuto".as_ptr().cast_mut(), OBJECT);
    let state: *mut Json = ensure(all, level, OBJECT);
    let entry: *mut Json = put(
        state,
        if (hvac as i32) != 0 {
            c"hvac".as_ptr().cast_mut()
        } else {
            c"plumbing".as_ptr().cast_mut()
        },
        node(OBJECT),
    );
    let mut sig: [i8; 32] = [0; 32];
    signature(p, level, hvac, &raw mut sig as *mut i8);
    put(entry, c"opts".as_ptr().cast_mut(), config);
    setstr(entry, c"sig".as_ptr().cast_mut(), &raw mut sig as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn connect_system(
    p: *mut Json,
    level: *mut i8,
    hvac: bool,
    opts: *mut Json,
) -> bool {
    let runs: *mut Json = generate(p, level, hvac, opts);
    if count(runs) == 0 {
        drop(runs);
        return false;
    }
    accept_routes(p, level, hvac, opts, runs);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn follow_systems(p: *mut Json, migration: bool) {
    let mut all: *mut Json = get(p, c"mepAuto".as_ptr().cast_mut());
    let runs: *mut Json = get(p, c"mepRuns".as_ptr().cast_mut());
    if !all.is_null() && (*all).kind != OBJECT {
        unset(p, c"mepAuto".as_ptr().cast_mut());
        all = null_mut::<Json>();
    }
    {
        let mut i: i32 = count(all) - 1;
        'cycle1: while i >= 0 {
            {
                let state: *mut Json = at(all, i);
                let level: *mut i8 = (*state).key;
                if (*state).kind != OBJECT
                    || find_id(get(p, c"levels".as_ptr().cast_mut()), level).is_null()
                {
                    remove_at(all, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < 2 {
                        {
                            let hvac: bool = j != 0;
                            let family: *mut i8 = if (hvac as i32) != 0 {
                                c"hvac".as_ptr().cast_mut()
                            } else {
                                c"plumbing".as_ptr().cast_mut()
                            };
                            let entry: *mut Json = get(state, family);
                            if entry.is_null() {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut has: bool = false;
                            {
                                let mut k: i32 = 0;
                                'cycle3: while k < count(runs) {
                                    if mine(at(runs, k), level, hvac) {
                                        has = true;
                                        break 'cycle3;
                                    }
                                    k += 1;
                                }
                            }
                            if !has || (*entry).kind != OBJECT {
                                unset(state, family);
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut sig: [i8; 32] = [0; 32];
                            signature(p, level, hvac, &raw mut sig as *mut i8);
                            if is(entry, c"sig".as_ptr().cast_mut(), &raw mut sig as *mut i8) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if !migration {
                                let fresh: *mut Json = generate(
                                    p,
                                    level,
                                    hvac,
                                    get(entry, c"opts".as_ptr().cast_mut()),
                                );
                                if fresh.is_null() {
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                                let clear: bool = count(fresh) == 0;
                                install_runs(p, level, hvac, fresh, true);
                                if clear {
                                    unset(state, family);
                                    {
                                        j += 1;
                                        continue 'cycle2;
                                    }
                                }
                            }
                            setstr(entry, c"sig".as_ptr().cast_mut(), &raw mut sig as *mut i8);
                        }
                        j += 1;
                    }
                }
                if count(state) == 0 {
                    remove_at(all, i);
                }
            }
            i -= 1;
        }
    }
    if !all.is_null() && count(all) == 0 {
        unset(p, c"mepAuto".as_ptr().cast_mut());
    }
    follow_ends(p);
    {
        let mut i: i32 = count(runs) - 1;
        while i >= 0 {
            if count(get(at(runs, i), c"pts".as_ptr().cast_mut())) < 2 {
                clear_entity_bindings(p, at(runs, i));
                remove_at(runs, i);
            }
            i -= 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RouteDialog {
    pub options: *mut Json,
    pub runs: *mut Json,
    pub stamp: u64,
    pub supply: i32,
    pub returns: i32,
    pub drains: i32,
    pub gas: i32,
    pub existing: i32,
    pub hvac: bool,
    pub equipment: bool,
    pub valve: bool,
    pub meter: bool,
    pub ready: bool,
}
unsafe fn update_route(d: *mut RouteDialog, opts: *mut Json) {
    let mut stamp: u64 = 0u64;
    let mut keys: [*mut i8; 7] = [
        c"supply".as_ptr().cast_mut(),
        c"returns".as_ptr().cast_mut(),
        c"drains".as_ptr().cast_mut(),
        c"vents".as_ptr().cast_mut(),
        c"gas".as_ptr().cast_mut(),
        c"stack".as_ptr().cast_mut(),
        c"route".as_ptr().cast_mut(),
    ];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
            stamp = json_stamp(
                stamp,
                get(opts, *(&raw mut keys as *mut *mut i8).offset(i as isize)),
            );
            i += 1;
        }
    }
    if !(*d).ready || stamp != (*d).stamp {
        (*d).ready = true;
        (*d).stamp = stamp;
        drop((*d).runs);
        (*d).runs = generate(plan(), level_id(), (*d).hvac, opts);
    }
}

unsafe extern "C" fn route_fields(h: *mut c_void, changes: *mut Json, context: *mut c_void) {
    let d: *mut RouteDialog = context as *mut RouteDialog;
    let supply: bool = option(
        changes,
        c"supply".as_ptr().cast_mut(),
        flag((*d).options, c"supply".as_ptr().cast_mut()),
    );
    let returns: bool = option(
        changes,
        c"returns".as_ptr().cast_mut(),
        flag((*d).options, c"returns".as_ptr().cast_mut()),
    );
    let drains: bool = option(
        changes,
        c"drains".as_ptr().cast_mut(),
        flag((*d).options, c"drains".as_ptr().cast_mut()),
    );
    let gas: bool = option(
        changes,
        c"gas".as_ptr().cast_mut(),
        flag((*d).options, c"gas".as_ptr().cast_mut()),
    );
    enable_inspector_field(h, c"supply".as_ptr().cast_mut(), (*d).supply > 0);
    enable_inspector_field(h, c"returns".as_ptr().cast_mut(), (*d).returns > 0);
    enable_inspector_field(h, c"drains".as_ptr().cast_mut(), (*d).drains > 0);
    enable_inspector_field(
        h,
        c"stack".as_ptr().cast_mut(),
        (*d).drains > 0 && (drains as i32) != 0,
    );
    enable_inspector_field(
        h,
        c"vents".as_ptr().cast_mut(),
        (*d).drains > 0 && (drains as i32) != 0,
    );
    enable_inspector_field(h, c"gas".as_ptr().cast_mut(), (*d).gas > 0);
    enable_inspector_field(
        h,
        c"route".as_ptr().cast_mut(),
        ((supply as i32) != 0 && (*d).supply != 0)
            || ((returns as i32) != 0 && (*d).returns != 0)
            || ((gas as i32) != 0 && (*d).gas != 0),
    );
    enable_inspector_field(h, c"replace".as_ptr().cast_mut(), (*d).existing > 0);
}

unsafe fn route_issue(d: *mut RouteDialog, options: *mut Json) -> *mut u16 {
    if (*d).runs.is_null() {
        return wide_ptr!("This floor is too complex for automatic routing. Try a smaller floor or draw the runs manually.");
    }
    if ((*d).hvac as i32) != 0 && !(*d).equipment {
        return wide_ptr!("Place a furnace or air handler from Mechanical > HVAC before connecting the registers.");
    }
    if count((*d).runs) == 0 {
        if !(*d).hvac
            && (*d).supply != 0
            && (flag(options, c"supply".as_ptr().cast_mut()) as i32) != 0
            && !(*d).equipment
            && !(*d).valve
        {
            return wide_ptr!("Place a water heater or main shutoff valve for the supply lines.");
        }
        return wide_ptr!("No routes to draw. Choose a system that has fixtures on this floor.");
    }
    return null_mut::<u16>();
}

unsafe extern "C" fn route_diagram(
    dc: *mut c_void,
    mut r: tagRECT,
    opts: *mut Json,
    context: *mut c_void,
) {
    let d: *mut RouteDialog = context as *mut RouteDialog;
    update_route(d, opts);
    let save: i32 = SaveDC(dc);
    theme_fill(dc, &raw mut r, ui_palette.field);
    SetBkMode(dc, 1);
    SetTextColor(dc, ui_palette.text);
    let error: *mut u16 = route_issue(d, opts);
    if !error.is_null() {
        InflateRect(&raw mut r, -10i32, -10i32);
        DrawTextW(dc, error, -1i32, &raw mut r, ((1 | 2048) | 16) as u32);
    } else {
        let mut kinds: [*mut i8; 7] = [
            c"hot".as_ptr().cast_mut(),
            c"cold".as_ptr().cast_mut(),
            c"drain".as_ptr().cast_mut(),
            c"vent".as_ptr().cast_mut(),
            c"gas".as_ptr().cast_mut(),
            c"supply-duct".as_ptr().cast_mut(),
            c"return-duct".as_ptr().cast_mut(),
        ];
        let mut labels: [*mut u16; 7] = [
            wide_ptr!("Hot water"),
            wide_ptr!("Cold water"),
            wide_ptr!("Drains"),
            wide_ptr!("Vents"),
            wide_ptr!("Gas"),
            wide_ptr!("Supply"),
            wide_ptr!("Return"),
        ];
        let mut length0: [f64; 7] = [0.0; 7];
        {
            let mut i: i32 = 0;
            while i < count((*d).runs) {
                {
                    let run: *mut Json = at((*d).runs, i);
                    {
                        let mut j: i32 = 0;
                        'cycle2: while (j
                            < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32))
                        {
                            if is(
                                run,
                                c"kind".as_ptr().cast_mut(),
                                *(&raw mut kinds as *mut *mut i8).offset(j as isize),
                            ) {
                                *(&raw mut length0 as *mut f64).offset(j as isize) +=
                                    site_path_length(get(run, c"pts".as_ptr().cast_mut()), false);
                                break 'cycle2;
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        let mut lines: [u16; 768] = [0; 768];
        swprintf(
            &raw mut lines as *mut u16,
            (((size_of::<[u16; 768]>() / size_of::<u16>()) as i32) as usize),
            wide_ptr!("%d proposed runs"),
            count((*d).runs),
        );
        if (*d).existing != 0 {
            let n: usize = wcslen(&raw mut lines as *mut u16);
            swprintf(
                (&raw mut lines as *mut u16).offset(n as isize),
                ((((size_of::<[u16; 768]>() / size_of::<u16>()) as i32) as usize) - n),
                wide_ptr!(" (%ls %d existing)"),
                if (flag(opts, c"replace".as_ptr().cast_mut()) as i32) != 0 {
                    wide_ptr!("replace")
                } else {
                    wide_ptr!("keep")
                },
                (*d).existing,
            );
        }
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[*mut i8; 7]>() / size_of::<*mut i8>()) as i32)) {
                if (*(&raw mut length0 as *mut f64).offset(i as isize)) > 0.0f64 {
                    let mut size: [i8; 64] = [0; 64];
                    let mut text0: [u16; 64] = [0; 64];
                    plan_length(
                        &raw mut size as *mut i8,
                        *(&raw mut length0 as *mut f64).offset(i as isize),
                        plan(),
                    );
                    wide(
                        &raw mut text0 as *mut u16,
                        ((size_of::<[u16; 64]>() / size_of::<u16>()) as i32),
                        &raw mut size as *mut i8,
                    );
                    let n: usize = wcslen(&raw mut lines as *mut u16);
                    swprintf(
                        (&raw mut lines as *mut u16).offset(n as isize),
                        ((((size_of::<[u16; 768]>() / size_of::<u16>()) as i32) as usize) - n),
                        wide_ptr!("\n%ls   %ls"),
                        *(&raw mut labels as *mut *mut u16).offset(i as isize),
                        &raw mut text0 as *mut u16,
                    );
                }
                i += 1;
            }
        }
        if !(*d).hvac
            && (*d).supply != 0
            && (flag(opts, c"supply".as_ptr().cast_mut()) as i32) != 0
            && !(*d).equipment
        {
            wcscat(
                &raw mut lines as *mut u16,
                if ((*d).valve as i32) != 0 {
                    wide_ptr!("\nNo heater. Cold water only.")
                } else {
                    wide_ptr!("\nNo heater or valve. Supply omitted.")
                },
            );
        }
        if (*d).gas != 0 && (flag(opts, c"gas".as_ptr().cast_mut()) as i32) != 0 && !(*d).meter {
            wcscat(
                &raw mut lines as *mut u16,
                wide_ptr!("\nGas enters at the nearest outside wall."),
            );
        }
        let mut note: tagRECT = r;
        InflateRect(&raw mut note, -6i32, -6i32);
        let h: i32 = DrawTextW(
            dc,
            &raw mut lines as *mut u16,
            -1i32,
            &raw mut note,
            ((1024 | 16) | 2048) as u32,
        );
        note.top = if r.top + 3 > r.bottom - 6 - h {
            (r.top + 3)
        } else {
            (r.bottom - 6 - h)
        };
        note.right = r.right - 6;
        note.bottom = r.bottom - 6;
        DrawTextW(
            dc,
            &raw mut lines as *mut u16,
            -1i32,
            &raw mut note,
            ((1 | 16) | 2048) as u32,
        );
        r.bottom = note.top - 6;
        draw_run_example(dc, r, (*d).runs);
    }
    RestoreDC(dc, save);
}

unsafe fn route_unit_name(out: *mut i8, unit: *mut Json, fallback: *mut i8) {
    if unit.is_null() {
        snprintf(out, 240usize, c"%s".as_ptr().cast_mut(), fallback);
    } else {
        let floor0: *mut Json = find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(unit, c"levelId".as_ptr().cast_mut()),
        );
        format_utf8!(
            out,
            (240usize),
            c"%.145s (%.80s)".as_ptr().cast_mut(),
            text(definition((app).lib, unit), c"name".as_ptr().cast_mut()),
            text(floor0, c"name".as_ptr().cast_mut())
        );
    }
}

unsafe fn route_port_info(d: *mut RouteDialog, stacks: *mut Json) {
    let objects: *mut Json = get(plan(), c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !here(o) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ports: *mut Json = mep_ports(plan(), o);
                let mut previous: *mut i8 = null_mut::<i8>();
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(ports) {
                        {
                            let tap: *mut Json = at(ports, j);
                            if (*d).hvac {
                                if is(
                                    tap,
                                    c"type".as_ptr().cast_mut(),
                                    c"supply-duct".as_ptr().cast_mut(),
                                ) {
                                    (*d).supply += 1;
                                }
                                if is(
                                    tap,
                                    c"type".as_ptr().cast_mut(),
                                    c"return-duct".as_ptr().cast_mut(),
                                ) {
                                    (*d).returns += 1;
                                }
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            if is(tap, c"type".as_ptr().cast_mut(), c"gas".as_ptr().cast_mut()) {
                                (*d).gas += 1;
                            }
                            if (is(
                                tap,
                                c"type".as_ptr().cast_mut(),
                                c"cold".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(tap, c"type".as_ptr().cast_mut(), c"hot".as_ptr().cast_mut())
                                    as i32)
                                    != 0
                            {
                                let key: *mut i8 = text(tap, c"key".as_ptr().cast_mut());
                                if previous.is_null() || !(strcmp(previous, key) == 0) {
                                    (*d).supply += 1;
                                }
                                previous = key;
                            }
                            if !is(
                                tap,
                                c"type".as_ptr().cast_mut(),
                                c"drain".as_ptr().cast_mut(),
                            ) {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            let mut title: [i8; 360] = [0; 360];
                            let mut x: [i8; 64] = [0; 64];
                            let mut y: [i8; 64] = [0; 64];
                            plan_length(
                                &raw mut x as *mut i8,
                                num(tap, c"x".as_ptr().cast_mut()),
                                plan(),
                            );
                            plan_length(
                                &raw mut y as *mut i8,
                                num(tap, c"y".as_ptr().cast_mut()),
                                plan(),
                            );
                            format_utf8!(
                                ((&raw mut title) as *mut i8),
                                size_of::<[i8; 360]>(),
                                c"%.180s #%d (%s, %s)".as_ptr().cast_mut(),
                                text(definition((app).lib, o), c"name".as_ptr().cast_mut()),
                                {
                                    let place = (&raw mut (*d).drains);
                                    *place += 1;
                                    *place
                                },
                                ((&raw mut x) as *mut i8),
                                ((&raw mut y) as *mut i8)
                            );
                            setstr(
                                list_row(stacks, &raw mut title as *mut i8, null_mut::<i8>()),
                                c"id".as_ptr().cast_mut(),
                                text(tap, c"key".as_ptr().cast_mut()),
                            );
                        }
                        j += 1;
                    }
                }
                drop(ports);
            }
            i += 1;
        }
    }
    let runs: *mut Json = get(plan(), c"mepRuns".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(runs) {
            if mine(at(runs, i), level_id(), (*d).hvac) {
                (*d).existing += 1;
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn connect_dialog(hvac: bool) {
    let p: *mut Json = plan();
    let last: *mut Json = property(
        get(get(p, c"mepAuto".as_ptr().cast_mut()), level_id()),
        if (hvac as i32) != 0 {
            c"hvac".as_ptr().cast_mut()
        } else {
            c"plumbing".as_ptr().cast_mut()
        },
    );
    let opts: *mut Json = node(OBJECT);
    let stacks: *mut Json = node(ARRAY);
    setstr(
        list_row(
            stacks,
            c"Automatic (largest drain)".as_ptr().cast_mut(),
            null_mut::<i8>(),
        ),
        c"id".as_ptr().cast_mut(),
        c"auto".as_ptr().cast_mut(),
    );
    let mut d: RouteDialog = RouteDialog {
        options: opts,
        hvac: hvac,
        ..zeroed()
    };
    route_port_info(&raw mut d, stacks);
    if d.supply == 0 && d.returns == 0 && d.drains == 0 && d.gas == 0 {
        native_prompt(
            app.main,
            if (hvac as i32) != 0 {
                wide_ptr!("No registers on this floor. Place a supply register or return grille and a furnace or air handler first.")
            } else {
                wide_ptr!(
                    "No fixtures on this floor. Place plumbing fixtures or gas appliances first."
                )
            },
            if (hvac as i32) != 0 {
                wide_ptr!("Connect Registers")
            } else {
                wide_ptr!("Connect Fixtures")
            },
            (0 | 64) as u32,
        );
        drop(stacks);
        drop(opts);
        return;
    }
    let mut net: Network = Network {
        p: p,
        level: floor_data(),
        ..zeroed()
    };
    let unit: *mut Json = near_unit(
        &raw mut net,
        if (hvac as i32) != 0 {
            c"air".as_ptr().cast_mut()
        } else {
            c"heater".as_ptr().cast_mut()
        },
    );
    d.equipment = (unit != (null_mut::<c_void>() as *mut Json));
    d.valve = !hvac && !near_unit(&raw mut net, c"mep-main-shutoff".as_ptr().cast_mut()).is_null();
    d.meter = !hvac && !near_unit(&raw mut net, c"mep-gas-meter".as_ptr().cast_mut()).is_null();
    let mut equipment: [i8; 240] = [0; 240];
    let mut devices: [i8; 112] = [0; 112];
    route_unit_name(
        &raw mut equipment as *mut i8,
        unit,
        if (hvac as i32) != 0 {
            c"No furnace or air handler".as_ptr().cast_mut()
        } else {
            (if (d.valve as i32) != 0 {
                c"Main shutoff only".as_ptr().cast_mut()
            } else {
                c"No water heater".as_ptr().cast_mut()
            })
        },
    );
    if hvac {
        snprintf(
            &raw mut devices as *mut i8,
            size_of::<[i8; 112]>(),
            c"%d supply, %d return".as_ptr().cast_mut(),
            d.supply,
            d.returns,
        );
    } else {
        snprintf(
            &raw mut devices as *mut i8,
            size_of::<[i8; 112]>(),
            c"%d supply, %d drain, %d gas".as_ptr().cast_mut(),
            d.supply,
            d.drains,
            d.gas,
        );
    }
    setbool(opts, c"supply".as_ptr().cast_mut(), true);
    setbool(opts, c"replace".as_ptr().cast_mut(), true);
    setstr(
        opts,
        c"route".as_ptr().cast_mut(),
        if (hvac as i32) != 0 {
            c"auto".as_ptr().cast_mut()
        } else {
            c"joists".as_ptr().cast_mut()
        },
    );
    if hvac {
        setbool(opts, c"returns".as_ptr().cast_mut(), true);
    } else {
        setbool(opts, c"drains".as_ptr().cast_mut(), true);
        setbool(opts, c"gas".as_ptr().cast_mut(), d.gas > 0);
        setbool(opts, c"vents".as_ptr().cast_mut(), true);
        setstr(
            opts,
            c"stack".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        );
    }
    merge_fields(opts, get(last, c"opts".as_ptr().cast_mut()));
    if !hvac && find_id(stacks, text(opts, c"stack".as_ptr().cast_mut())).is_null() {
        setstr(
            opts,
            c"stack".as_ptr().cast_mut(),
            c"auto".as_ptr().cast_mut(),
        );
    }
    if d.existing == 0 {
        setbool(opts, c"replace".as_ptr().cast_mut(), true);
    }
    let mut f: [Setting; 9] = [zeroed::<Setting>(); 9];
    let mut n: i32 = 0;
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Connections"),
        path: c"_devices".as_ptr().cast_mut(),
        label: if (hvac as i32) != 0 {
            wide_ptr!("Registers")
        } else {
            wide_ptr!("Connections")
        },
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut devices as *mut i8,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Connections"),
        path: c"_equipment".as_ptr().cast_mut(),
        label: if (hvac as i32) != 0 {
            wide_ptr!("Equipment")
        } else {
            wide_ptr!("Water heater")
        },
        type_: READ_FIELD,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: &raw mut equipment as *mut i8,
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Connections"),
        path: c"supply".as_ptr().cast_mut(),
        label: if (hvac as i32) != 0 {
            wide_ptr!("Supply ducts")
        } else {
            wide_ptr!("Hot and cold water")
        },
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    if hvac {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"returns".as_ptr().cast_mut(),
            label: wide_ptr!("Return ducts"),
            type_: CHECK_BOX,
            initial: 1.0f64,
            ..zeroed()
        };
    } else {
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"drains".as_ptr().cast_mut(),
            label: wide_ptr!("Drain and waste lines"),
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
            page: wide_ptr!("Connections"),
            path: c"vents".as_ptr().cast_mut(),
            label: wide_ptr!("Vents to main stack"),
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
            page: wide_ptr!("Connections"),
            path: c"stack".as_ptr().cast_mut(),
            label: wide_ptr!("Main stack"),
            type_: CHOICE,
            initial: 0.0f64,
            min: 0.0f64,
            max: 0.0f64,
            options: null_mut::<i8>(),
            items: stacks,
        };
        (*(&raw mut f as *mut Setting).offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Setting {
            page: wide_ptr!("Connections"),
            path: c"gas".as_ptr().cast_mut(),
            label: if (d.meter as i32) != 0 {
                wide_ptr!("Gas from the meter")
            } else {
                wide_ptr!("Gas from outside wall")
            },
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
        page: wide_ptr!("Connections"),
        path: c"route".as_ptr().cast_mut(),
        label: if (hvac as i32) != 0 {
            wide_ptr!("Trunks")
        } else {
            wide_ptr!("Supply and gas runs")
        },
        type_: CHOICE,
        initial: 0.0f64,
        min: 0.0f64,
        max: 0.0f64,
        options: if (hvac as i32) != 0 {
            c"auto=Automatic|joists=Floor joists|ceiling=Ceiling"
                .as_ptr()
                .cast_mut()
        } else {
            c"joists=Floor joists|ceiling=Ceiling".as_ptr().cast_mut()
        },
        ..zeroed()
    };
    (*(&raw mut f as *mut Setting).offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Setting {
        page: wide_ptr!("Connections"),
        path: c"replace".as_ptr().cast_mut(),
        label: wide_ptr!("Replace automatic runs"),
        type_: CHECK_BOX,
        initial: 1.0f64,
        ..zeroed()
    };
    let mut title: [u16; 384] = [0; 384];
    let mut floor_name: [u16; 256] = [0; 256];
    wide(
        &raw mut floor_name as *mut u16,
        ((size_of::<[u16; 256]>() / size_of::<u16>()) as i32),
        text(floor_data(), c"name".as_ptr().cast_mut()),
    );
    swprintf(
        &raw mut title as *mut u16,
        (((size_of::<[u16; 384]>() / size_of::<u16>()) as i32) as usize),
        wide_ptr!("%ls (%ls)"),
        if (hvac as i32) != 0 {
            wide_ptr!("Connect Registers")
        } else {
            wide_ptr!("Connect Fixtures")
        },
        &raw mut floor_name as *mut u16,
    );
    let mut ui: Inspector = Inspector {
        title: &raw mut title as *mut u16,
        target: opts,
        fields: &raw mut f as *mut Setting,
        count: n,
        diagram: route_diagram as *mut c_void,
        context: &raw mut d as *mut c_void,
        on_edit: route_fields as *mut c_void,
        ..zeroed()
    };
    if inspect_settings(&raw mut ui) {
        update_route(&raw mut d, opts);
        let issue: *mut u16 = route_issue(&raw mut d, opts);
        if !issue.is_null() {
            notice(issue);
        } else {
            let built: i32 = count(d.runs);
            select_one(null_mut::<Json>());
            accept_routes(p, level_id(), hvac, opts, d.runs);
            d.runs = null_mut::<Json>();
            changed(true);
            if !app.status.is_null() {
                let mut status0: [u16; 128] = [0; 128];
                swprintf(
                    &raw mut status0 as *mut u16,
                    (((size_of::<[u16; 128]>() / size_of::<u16>()) as i32) as usize),
                    wide_ptr!("Added %d %ls runs on this floor."),
                    built,
                    if (hvac as i32) != 0 {
                        wide_ptr!("duct")
                    } else {
                        wide_ptr!("pipe")
                    },
                );
                SetWindowTextW(app.status, &raw mut status0 as *mut u16);
            }
        }
    }
    drop(d.runs);
    drop(stacks);
    drop(opts);
}
