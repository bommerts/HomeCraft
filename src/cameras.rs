use crate::*;
/* Plan coordinates are (x,z) in the model. Elevation is always y. */

#[no_mangle]
pub unsafe extern "C" fn camera_xz(o: *mut Json, key: *mut i8) -> V {
    let q: *mut Json = get(o, key);
    return v(
        num(q, c"x".as_ptr().cast_mut()),
        num(q, c"z".as_ptr().cast_mut()),
    );
}

#[no_mangle]
pub unsafe extern "C" fn camera_point(o: *mut Json, key: *mut i8, q: V, height: f64) {
    let point0: *mut Json = put(o, key, node(OBJECT));
    setnum(point0, c"x".as_ptr().cast_mut(), q.x);
    setnum(point0, c"y".as_ptr().cast_mut(), height);
    setnum(point0, c"z".as_ptr().cast_mut(), q.y);
}

#[no_mangle]
pub unsafe extern "C" fn camera_defaults(p: *mut Json) -> *mut Json {
    return get(settings(p), c"cameraDefaults".as_ptr().cast_mut());
}

#[no_mangle]
pub unsafe extern "C" fn isometric_corner(cam: *mut Json) -> i32 {
    return clamp(num(cam, c"iso".as_ptr().cast_mut()), 0.0f64, 3.0f64) as i32;
}

#[no_mangle]
pub unsafe extern "C" fn camera_type_name(cam: *mut Json) -> *mut i8 {
    let ortho: bool = is(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"wall-elevation".as_ptr().cast_mut(),
    ) {
        return c"Wall Elevation".as_ptr().cast_mut();
    }
    if (is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"section".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && (flag(cam, c"backClipped".as_ptr().cast_mut()) as i32) != 0
    {
        return c"Back Clipped Cross Section".as_ptr().cast_mut();
    }
    if !get(cam, c"section".as_ptr().cast_mut()).is_null()
        || (is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"section".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return c"Cross Section/Elevation".as_ptr().cast_mut();
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) {
        return if (ortho as i32) != 0 {
            c"Orthographic Floor Overview".as_ptr().cast_mut()
        } else {
            c"Perspective Floor Overview".as_ptr().cast_mut()
        };
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"isometric".as_ptr().cast_mut(),
    ) {
        static mut corners: [*mut i8; 4] = unsafe {
            [
                c"Isometric - Front Left".as_ptr().cast_mut(),
                c"Isometric - Front Right".as_ptr().cast_mut(),
                c"Isometric - Back Right".as_ptr().cast_mut(),
                c"Isometric - Back Left".as_ptr().cast_mut(),
            ]
        };
        return if (*id(cam) as i32) != 0 {
            c"Isometric Overview".as_ptr().cast_mut()
        } else {
            (*(&raw mut corners as *mut *mut i8).offset(isometric_corner(cam) as isize))
        };
    }
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"framing".as_ptr().cast_mut(),
    ) {
        return if (ortho as i32) != 0 {
            c"Orthographic Framing Overview".as_ptr().cast_mut()
        } else {
            c"Perspective Framing Overview".as_ptr().cast_mut()
        };
    }
    if (is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"ortho-overview".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (ortho as i32) != 0
    {
        return c"Orthographic Full Overview".as_ptr().cast_mut();
    }
    return if (is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"overview".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"Perspective Full Overview".as_ptr().cast_mut()
    } else {
        c"Full Camera".as_ptr().cast_mut()
    };
}

#[no_mangle]
pub unsafe extern "C" fn camera_all_floors(cam: *mut Json) -> bool {
    let all: bool = !is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) && !is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"floor-overview".as_ptr().cast_mut(),
    ) && !is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"wall-elevation".as_ptr().cast_mut(),
    );
    return option(cam, c"allFloors".as_ptr().cast_mut(), all);
}

#[no_mangle]
pub unsafe extern "C" fn camera_on_floor(cam: *mut Json) -> bool {
    return (camera_all_floors(cam) as i32) != 0
        || (*text(cam, c"levelId".as_ptr().cast_mut())) == 0
        || (here(cam) as i32) != 0;
}

#[no_mangle]
pub unsafe extern "C" fn camera_look(p: *mut Json, cam: *mut Json) {
    let d: *mut Json = camera_defaults(p);
    let ortho: bool = is(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    if is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) {
        setbool(
            cam,
            c"shadows".as_ptr().cast_mut(),
            option(d, c"cameraShadows".as_ptr().cast_mut(), true),
        );
    } else if !get(cam, c"section".as_ptr().cast_mut()).is_null() {
        let wall: bool = is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"wall-elevation".as_ptr().cast_mut(),
        );
        setbool(
            cam,
            c"poche".as_ptr().cast_mut(),
            option(
                d,
                if (wall as i32) != 0 {
                    c"wallPoche".as_ptr().cast_mut()
                } else {
                    (if (flag(cam, c"backClipped".as_ptr().cast_mut()) as i32) != 0 {
                        c"backClippedPoche".as_ptr().cast_mut()
                    } else {
                        c"sectionPoche".as_ptr().cast_mut()
                    })
                },
                true,
            ),
        );
        setstr(
            cam,
            c"backdrop".as_ptr().cast_mut(),
            if (is(
                d,
                if (wall as i32) != 0 {
                    c"wallBackdrop".as_ptr().cast_mut()
                } else {
                    c"sectionBackdrop".as_ptr().cast_mut()
                },
                c"custom".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"custom".as_ptr().cast_mut()
            } else {
                c"plan".as_ptr().cast_mut()
            },
        );
        let color: *mut i8 = text(
            d,
            if (wall as i32) != 0 {
                c"wallBackdropColor".as_ptr().cast_mut()
            } else {
                c"sectionBackdropColor".as_ptr().cast_mut()
            },
        );
        setstr(
            cam,
            c"backdropColor".as_ptr().cast_mut(),
            if (*color as i32) != 0 {
                color
            } else {
                c"#ffffff".as_ptr().cast_mut()
            },
        );
    } else {
        if ortho {
            setbool(
                cam,
                c"shadows".as_ptr().cast_mut(),
                option(d, c"orthoShadows".as_ptr().cast_mut(), true),
            );
        }
        if is(
            cam,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) {
            setbool(
                cam,
                c"poche".as_ptr().cast_mut(),
                option(
                    d,
                    if (ortho as i32) != 0 {
                        c"orthoFloorPoche".as_ptr().cast_mut()
                    } else {
                        c"floorPoche".as_ptr().cast_mut()
                    },
                    true,
                ),
            );
            setbool(
                cam,
                c"showLowerFloors".as_ptr().cast_mut(),
                option(
                    d,
                    if (ortho as i32) != 0 {
                        c"orthoFloorLower".as_ptr().cast_mut()
                    } else {
                        c"floorLower".as_ptr().cast_mut()
                    },
                    true,
                ),
            );
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn model_box(p: *mut Json, lo: *mut f64, hi: *mut f64) -> Bounds {
    let mut box_: Bounds = zeroed::<Bounds>();
    let mut z0: f64 = grade_height(p) - 30.0f64;
    let mut z1: f64 = 0.0f64;
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let roofs: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(levels) {
            {
                let l: *mut Json = at(levels, i);
                z0 = fmin(
                    z0,
                    num(l, c"elevation".as_ptr().cast_mut())
                        - num(l, c"floorThickness".as_ptr().cast_mut()),
                );
                z1 = fmax(
                    z1,
                    num(l, c"elevation".as_ptr().cast_mut())
                        + num(l, c"height".as_ptr().cast_mut()),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                let l: *mut Json = find_id(levels, text(w, c"levelId".as_ptr().cast_mut()));
                let t: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                let d: V = mul(perp(unit(vec(w))), t);
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            let a: V = pt(
                                w,
                                if k != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            include(&raw mut box_, add(a, d));
                            include(&raw mut box_, sub(a, d));
                        }
                        k += 1;
                    }
                }
                z1 = fmax(
                    z1,
                    num(l, c"elevation".as_ptr().cast_mut())
                        + fmax(
                            num(w, c"height".as_ptr().cast_mut()),
                            num(w, c"heightB".as_ptr().cast_mut()),
                        ),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < count(roofs) {
            {
                let r: *mut Json = at(roofs, i);
                let ring: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                {
                    let mut k: i32 = 0;
                    while k < count(ring) {
                        {
                            let q: V = xy(at(ring, k));
                            include(&raw mut box_, q);
                            z1 = fmax(z1, roof_z(r, q));
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !box_.valid {
        box_ = bounds(p, null_mut::<i8>());
    }
    if !lo.is_null() {
        (*lo) = z0;
    }
    if !hi.is_null() {
        (*hi) = z1;
    }
    return box_;
}

unsafe fn section_plane(cam: *mut Json) {
    let sec: *mut Json = get(cam, c"section".as_ptr().cast_mut());
    let d: V = mul(
        perp(unit(vec(sec))),
        (if num(sec, c"look".as_ptr().cast_mut()) == (-1i32 as f64) {
            (-1i32)
        } else {
            1
        }) as f64,
    );
    let clip: *mut Json = put(cam, c"clip".as_ptr().cast_mut(), node(OBJECT));
    camera_point(clip, c"normal".as_ptr().cast_mut(), d, 0.0f64);
    setnum(
        clip,
        c"constant".as_ptr().cast_mut(),
        -dot(pt(sec, c"a".as_ptr().cast_mut()), d),
    );
}

#[no_mangle]
pub unsafe extern "C" fn fit_section(p: *mut Json, cam: *mut Json, aspect: f64) {
    let s: *mut Json = get(cam, c"section".as_ptr().cast_mut());
    let clip: *mut Json = get(s, c"clipY".as_ptr().cast_mut());
    if s.is_null() {
        return;
    }
    let a: V = pt(s, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(s));
    let d: V = mul(
        perp(u),
        (if num(s, c"look".as_ptr().cast_mut()) == (-1i32 as f64) {
            (-1i32)
        } else {
            1
        }) as f64,
    );
    let mut lo: f64 = 0.0;
    let mut hi: f64 = 0.0;
    let mut t0: f64 = 10000000000.0f64;
    let mut t1: f64 = -10000000000.0f64;
    let box_: Bounds = model_box(p, &raw mut lo, &raw mut hi);
    let wall: bool = is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"wall-elevation".as_ptr().cast_mut(),
    );
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let q: V = v(
                    if (i & 1) != 0 { box_.lo.x } else { box_.hi.x },
                    if (i & 2) != 0 { box_.lo.y } else { box_.hi.y },
                );
                let t: f64 = dot(sub(q, a), u);
                t0 = fmin(t, t0);
                t1 = fmax(t, t1);
            }
            i += 1;
        }
    }
    if (wall as i32) != 0 || (flag(s, c"clipSides".as_ptr().cast_mut()) as i32) != 0 {
        t0 = 0.0f64;
        t1 = length(vec(s));
    }
    if count(clip) == 2 {
        lo = (*at(clip, 0)).number;
        hi = (*at(clip, 1)).number;
    }
    let h: f64 = fmax(24.0f64, hi - lo);
    let w: f64 = fmax(24.0f64, t1 - t0);
    let height: f64 =
        fmax(h, w / fmax(aspect, 0.1f64)) * (if (wall as i32) != 0 { 1.08f64 } else { 1.12f64 });
    let y: f64 = if count(clip) == 2 {
        ((lo + hi) * 0.5f64)
    } else {
        ((lo - (height - h) * 0.3f64) + height * 0.5f64)
    };
    let base: V = add(a, mul(u, (t0 + t1) / 2.0f64));
    camera_point(
        cam,
        c"position".as_ptr().cast_mut(),
        sub(base, mul(d, 24.0f64)),
        y,
    );
    camera_point(
        cam,
        c"target".as_ptr().cast_mut(),
        add(base, mul(d, 100.0f64)),
        y,
    );
    setnum(cam, c"fov".as_ptr().cast_mut(), height);
    setbool(cam, c"fit".as_ptr().cast_mut(), true);
    section_plane(cam);
}

/* A manually framed section keeps its local pan and zoom when its cut
line moves. Apply the same rigid motion to the eye and the target. */

#[no_mangle]
pub unsafe extern "C" fn reshape_section(
    cam: *mut Json,
    mid: V,
    axis: V,
    width: f64,
    aspect: f64,
    preview: bool,
) {
    let s: *mut Json = get(cam, c"section".as_ptr().cast_mut());
    let old: V = mul(
        add(
            pt(s, c"a".as_ptr().cast_mut()),
            pt(s, c"b".as_ptr().cast_mut()),
        ),
        0.5f64,
    );
    let before: V = unit(vec(s));
    let half: V = mul(unit(axis), width * 0.5f64);
    let turn: f64 = atan2(cross(before, axis), dot(before, axis));
    setpt(s, c"a".as_ptr().cast_mut(), sub(mid, half));
    setpt(s, c"b".as_ptr().cast_mut(), add(mid, half));
    unset(cam, c"auto".as_ptr().cast_mut());
    if (option(cam, c"fit".as_ptr().cast_mut(), true) as i32) != 0 && !preview {
        fit_section(plan(), cam, aspect);
        return;
    }
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let field0: *mut i8 = if i != 0 {
                    c"target".as_ptr().cast_mut()
                } else {
                    c"position".as_ptr().cast_mut()
                };
                let p: V = camera_xz(cam, field0);
                let y: f64 = num(get(cam, field0), c"y".as_ptr().cast_mut());
                camera_point(cam, field0, add(mid, rotate(sub(p, old), turn)), y);
            }
            i += 1;
        }
    }
    section_plane(cam);
}

unsafe fn same_line(a: V, b: V, c: V) -> bool {
    let u: V = unit(sub(b, a));
    let d: V = unit(sub(c, b));
    return dot(u, d) > 0.99995f64;
}

unsafe fn wall_section(
    p: *mut Json,
    level: *mut Json,
    q: V,
    towards: V,
    f: *mut Faces,
    edge: *mut V,
) -> *mut Json {
    let room: i32 = if !f.is_null() { room_at(f, q) } else { (-1i32) };
    if room < 0 {
        return null_mut::<Json>();
    }
    let r: Room = *(*f).room.offset(room as isize);
    let mut best: i32 = -1i32;
    let mut nearest: i32 = -1i32;
    let mut first: f64 = 1000000000000.0f64;
    let mut minimum: f64 = 1000000000000.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < r.n {
            {
                let a: V = *r.p.offset(i as isize);
                let b: V = *r.p.offset(((i + 1) % r.n) as isize);
                let u: V = sub(b, a);
                let den: f64 = cross(towards, u);
                let dist0: f64 = dist(q, closest(q, a, b));
                if dist0 < minimum {
                    minimum = dist0;
                    nearest = i;
                }
                if fabs(den) < 1e-08f64 || length(towards) < 12.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(sub(a, q), u) / den;
                let s: f64 = cross(sub(a, q), towards) / den;
                if t > 1e-07f64 && t < first && s >= (-1e-05f64) && s <= 1.00001f64 {
                    first = t;
                    best = i;
                }
            }
            i += 1;
        }
    }
    if best < 0 {
        best = nearest;
    }
    if best < 0 {
        return null_mut::<Json>();
    }
    let mut i0: i32 = best;
    let mut i1: i32 = (best + 1) % r.n;
    {
        let mut k: i32 = 0;
        while (k < r.n
            && (same_line(
                *r.p.offset((((i0 + r.n) - 1) % r.n) as isize),
                *r.p.offset(i0 as isize),
                *r.p.offset(i1 as isize),
            ) as i32)
                != 0)
        {
            i0 = ((i0 + r.n) - 1) % r.n;
            k += 1;
        }
    }
    {
        let mut k: i32 = 0;
        while (k < r.n
            && (same_line(
                *r.p.offset(i0 as isize),
                *r.p.offset(i1 as isize),
                *r.p.offset(((i1 + 1) % r.n) as isize),
            ) as i32)
                != 0)
        {
            i1 = (i1 + 1) % r.n;
            k += 1;
        }
    }
    let a: V = *r.p.offset(i0 as isize);
    let b: V = *r.p.offset(i1 as isize);
    let u: V = unit(sub(b, a));
    let n: V = perp(u);
    let mid: V = mul(add(a, b), 0.5f64);
    if dist(a, b) < 6.0f64 {
        return null_mut::<Json>();
    }
    if !edge.is_null() {
        (*edge.offset(0isize)) = a;
        (*edge.offset(1isize)) = b;
    }
    let look: i32 = if dot(sub(q, a), n) < 0.0f64 {
        1
    } else {
        (-1i32)
    };
    let depth: f64 = fmax(6.0f64, fabs(dot(sub(q, a), n)));
    let mut thick: f64 = number(
        settings(p),
        c"interiorWallThickness".as_ptr().cast_mut(),
        4.5f64,
    );
    let mut err: f64 = 2.0f64;
    {
        let mut i: i32 = 0;
        while i < (*f).edges {
            {
                let e: Stretch = *(*f).edge.offset(i as isize);
                let w: f64 = num(e.wall, c"thickness".as_ptr().cast_mut());
                let delta: f64 = fabs(dist(closest(mid, e.a, e.b), mid) - w / 2.0f64);
                if delta < err {
                    thick = w;
                    err = delta;
                }
            }
            i += 1;
        }
    }
    let offset: V = mul(n, (-look as f64) * depth);
    let s: *mut Json = node(OBJECT);
    setpt(
        s,
        c"a".as_ptr().cast_mut(),
        sub(add(a, offset), mul(u, 0.25f64)),
    );
    setpt(
        s,
        c"b".as_ptr().cast_mut(),
        add(add(b, offset), mul(u, 0.25f64)),
    );
    setnum(s, c"look".as_ptr().cast_mut(), look as f64);
    setnum(s, c"backClip".as_ptr().cast_mut(), depth + thick + 2.0f64);
    setbool(s, c"clipSides".as_ptr().cast_mut(), true);
    let clip: *mut Json = put(s, c"clipY".as_ptr().cast_mut(), node(ARRAY));
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    push_number(clip, base - 0.5f64);
    push_number(
        clip,
        base + ceiling_base(f, room, num(level, c"height".as_ptr().cast_mut())) + 0.5f64,
    );
    if (*id(r.tag)) != 0 {
        setstr(s, c"roomId".as_ptr().cast_mut(), id(r.tag));
    }
    return s;
}

unsafe fn letter_label(label: *mut i8, mut index: i32) {
    let mut k: i32 = 23;
    (*label.offset(k as isize)) = 0 as i8;
    while index > 0 {
        index -= 1;
        (*label.offset({
            let place = &raw mut k;
            *place -= 1;
            *place
        } as isize)) = (65 + (index % 26)) as i8;
        index /= 26;
    }
    memmove(
        label as *mut c_void,
        label.offset(k as isize) as *mut c_void,
        (24u32 as usize) - (k as usize),
    );
}

unsafe fn used_camera_value(
    cams: *mut Json,
    exclude: *mut Json,
    key: *mut i8,
    value: *mut i8,
) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(cams) {
            {
                let c: *mut Json = at(cams, i);
                if c != exclude && _stricmp(text(c, key), value) == 0 {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn unique_camera(p: *mut Json, cam: *mut Json, base: *mut i8) {
    let section: bool = is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"section".as_ptr().cast_mut(),
    );
    let wall: bool = is(
        cam,
        c"view".as_ptr().cast_mut(),
        c"wall-elevation".as_ptr().cast_mut(),
    );
    let cams: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let mut name: [i8; 256] = [0; 256];
    let mut label: [i8; 24] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    {
        let mut i: i32 = 1;
        'cycle1: while i <= count(cams) + 1 {
            {
                if section {
                    letter_label(&raw mut label as *mut i8, i);
                    snprintf(
                        &raw mut name as *mut i8,
                        size_of::<[i8; 256]>(),
                        c"Section %s".as_ptr().cast_mut(),
                        &raw mut label as *mut i8,
                    );
                } else {
                    if wall {
                        snprintf(
                            &raw mut label as *mut i8,
                            size_of::<[i8; 24]>(),
                            c"%d".as_ptr().cast_mut(),
                            i,
                        );
                    }
                    format_utf8!(
                        ((&raw mut name) as *mut i8),
                        size_of::<[i8; 256]>(),
                        c"%.220s %d".as_ptr().cast_mut(),
                        base,
                        i
                    );
                }
                if !used_camera_value(
                    cams,
                    cam,
                    c"name".as_ptr().cast_mut(),
                    &raw mut name as *mut i8,
                ) && ((*(&raw mut label as *mut i8)) == 0
                    || !used_camera_value(
                        cams,
                        cam,
                        c"label".as_ptr().cast_mut(),
                        &raw mut label as *mut i8,
                    ))
                {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if (*(&raw mut label as *mut i8)) != 0 {
        setstr(cam, c"label".as_ptr().cast_mut(), &raw mut label as *mut i8);
    }
    setstr(cam, c"name".as_ptr().cast_mut(), &raw mut name as *mut i8);
}

#[no_mangle]
pub unsafe extern "C" fn name_camera_copy(p: *mut Json, camera: *mut Json) {
    let cams: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let base: *mut i8 = if (is(
        camera,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        c"Camera".as_ptr().cast_mut()
    } else {
        (if (is(
            camera,
            c"view".as_ptr().cast_mut(),
            c"floor-overview".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            c"Floor Overview".as_ptr().cast_mut()
        } else {
            (if (is(
                camera,
                c"view".as_ptr().cast_mut(),
                c"isometric".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                c"Isometric".as_ptr().cast_mut()
            } else {
                (if (is(
                    camera,
                    c"view".as_ptr().cast_mut(),
                    c"wall-elevation".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                {
                    c"Wall Elevation".as_ptr().cast_mut()
                } else {
                    (if (is(
                        camera,
                        c"view".as_ptr().cast_mut(),
                        c"elevation".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    {
                        c"Elevation".as_ptr().cast_mut()
                    } else {
                        (if (is(
                            camera,
                            c"view".as_ptr().cast_mut(),
                            c"section".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        {
                            c"Section".as_ptr().cast_mut()
                        } else {
                            (if (is(
                                camera,
                                c"view".as_ptr().cast_mut(),
                                c"framing".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                            {
                                c"Framing Overview".as_ptr().cast_mut()
                            } else {
                                (if (is(
                                    camera,
                                    c"kind".as_ptr().cast_mut(),
                                    c"orthographic".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                                {
                                    c"Orthographic Overview".as_ptr().cast_mut()
                                } else {
                                    c"Overview".as_ptr().cast_mut()
                                })
                            })
                        })
                    })
                })
            })
        })
    };
    let mut name: [i8; 96] = [0; 96];
    {
        let mut i: i32 = 1;
        'cycle1: while i <= count(cams) + 1 {
            {
                snprintf(
                    &raw mut name as *mut i8,
                    size_of::<[i8; 96]>(),
                    c"%s %d".as_ptr().cast_mut(),
                    base,
                    i,
                );
                if !used_camera_value(
                    cams,
                    camera,
                    c"name".as_ptr().cast_mut(),
                    &raw mut name as *mut i8,
                ) {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    setstr(
        camera,
        c"name".as_ptr().cast_mut(),
        &raw mut name as *mut i8,
    );
    if !get(camera, c"section".as_ptr().cast_mut()).is_null() {
        setbool(camera, c"fit".as_ptr().cast_mut(), false);
        if (*text(camera, c"label".as_ptr().cast_mut())) != 0 {
            let mut label: [i8; 24] = [0; 24];
            {
                let mut i: i32 = 1;
                'cycle2: while i <= count(cams) + 1 {
                    {
                        letter_label(&raw mut label as *mut i8, i);
                        if !used_camera_value(
                            cams,
                            camera,
                            c"label".as_ptr().cast_mut(),
                            &raw mut label as *mut i8,
                        ) {
                            break 'cycle2;
                        }
                    }
                    i += 1;
                }
            }
            setstr(
                camera,
                c"label".as_ptr().cast_mut(),
                &raw mut label as *mut i8,
            );
        }
    }
}

unsafe fn section_data(a: V, b: V, center: V) -> *mut Json {
    let sec: *mut Json = node(OBJECT);
    setpt(sec, c"a".as_ptr().cast_mut(), a);
    setpt(sec, c"b".as_ptr().cast_mut(), b);
    setnum(
        sec,
        c"look".as_ptr().cast_mut(),
        ((if dot(perp(unit(sub(b, a))), sub(center, a)) < (-1e-06f64) {
            (-1i32)
        } else {
            1
        }) as f64),
    );
    return sec;
}

unsafe fn make_camera(
    p: *mut Json,
    level: *mut Json,
    cmd: i32,
    a: V,
    b: V,
    faces: *mut Faces,
    aspect: f64,
    preview: bool,
    edge: *mut V,
) -> *mut Json {
    if (cmd != CAM_WALL && dist(a, b) < ((if (preview as i32) != 0 { 1 } else { 12 }) as f64)) {
        return null_mut::<Json>();
    }
    let defs: *mut Json = camera_defaults(p);
    if cmd == CAM_PLACE {
        let cam: *mut Json = if (preview as i32) != 0 {
            node(OBJECT)
        } else {
            create(p, c"cameras".as_ptr().cast_mut(), id(level))
        };
        let mut eye: f64 = number(defs, c"eyeHeight".as_ptr().cast_mut(), 60.0f64);
        let pitch: f64 = clamp(
            (number(defs, c"pitch".as_ptr().cast_mut(), 0.0f64) * 3.141592653589793f64) / 180.0f64,
            -1.45f64,
            1.45f64,
        );
        if !preview {
            let surface0: f64 = walk_base_at(p, level, a);
            eye += surface0 - num(level, c"elevation".as_ptr().cast_mut());
        }
        let h: f64 = num(level, c"elevation".as_ptr().cast_mut()) + eye;
        setstr(
            cam,
            c"view".as_ptr().cast_mut(),
            c"camera".as_ptr().cast_mut(),
        );
        setstr(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"perspective".as_ptr().cast_mut(),
        );
        camera_point(cam, c"position".as_ptr().cast_mut(), a, h);
        camera_point(
            cam,
            c"target".as_ptr().cast_mut(),
            b,
            h + dist(a, b) * tan(pitch),
        );
        setnum(
            cam,
            c"fov".as_ptr().cast_mut(),
            number(defs, c"fov".as_ptr().cast_mut(), 55.0f64),
        );
        setnum(cam, c"eyeHeight".as_ptr().cast_mut(), eye);
        if preview {
            setbool(cam, c"noLabel".as_ptr().cast_mut(), true);
            return cam;
        }
        camera_look(p, cam);
        unique_camera(p, cam, c"Camera".as_ptr().cast_mut());
        return cam;
    }
    let wall: bool = cmd == CAM_WALL;
    let mut s: *mut Json = null_mut::<Json>();
    if wall {
        s = wall_section(p, level, a, sub(b, a), faces, edge);
        if s.is_null() {
            return null_mut::<Json>();
        }
    } else {
        let box_: Bounds = model_box(p, null_mut::<f64>(), null_mut::<f64>());
        if cmd == CAM_BACK_CLIP {
            let axis: V = mul(perp(unit(sub(b, a))), -1i32 as f64);
            let mut half: f64 = 120.0f64;
            {
                let mut i: i32 = 0;
                while i < 4 {
                    {
                        let q: V = v(
                            if (i & 1) != 0 { box_.lo.x } else { box_.hi.x },
                            if (i & 2) != 0 { box_.lo.y } else { box_.hi.y },
                        );
                        half = fmax(half, fabs(dot(sub(q, a), axis)) + 24.0f64);
                    }
                    i += 1;
                }
            }
            s = section_data(
                sub(a, mul(axis, round(half))),
                add(a, mul(axis, round(half))),
                b,
            );
            setnum(
                s,
                c"backClip".as_ptr().cast_mut(),
                round(dist(a, b) * 100.0f64) / 100.0f64,
            );
        } else {
            s = section_data(a, b, mul(add(box_.lo, box_.hi), 0.5f64));
            if num(defs, c"sectionBackClip".as_ptr().cast_mut()) > 0.0f64 {
                setnum(
                    s,
                    c"backClip".as_ptr().cast_mut(),
                    num(defs, c"sectionBackClip".as_ptr().cast_mut()),
                );
            }
        }
        if flag(defs, c"sectionClipSides".as_ptr().cast_mut()) {
            setbool(s, c"clipSides".as_ptr().cast_mut(), true);
        }
    }
    let cam: *mut Json = (if (preview as i32) != 0 {
        node(OBJECT)
    } else {
        create(
            p,
            c"cameras".as_ptr().cast_mut(),
            (if (wall as i32) != 0 {
                id(level)
            } else {
                null_mut::<i8>()
            }),
        )
    });
    setstr(
        cam,
        c"view".as_ptr().cast_mut(),
        if (wall as i32) != 0 {
            c"wall-elevation".as_ptr().cast_mut()
        } else {
            c"section".as_ptr().cast_mut()
        },
    );
    setstr(
        cam,
        c"kind".as_ptr().cast_mut(),
        c"orthographic".as_ptr().cast_mut(),
    );
    put(cam, c"section".as_ptr().cast_mut(), s);
    if cmd == CAM_BACK_CLIP {
        setbool(cam, c"backClipped".as_ptr().cast_mut(), true);
    }
    if preview {
        setbool(cam, c"noLabel".as_ptr().cast_mut(), true);
        return cam;
    }
    camera_look(p, cam);
    unique_camera(p, cam, c"Wall Elevation".as_ptr().cast_mut());
    fit_section(p, cam, aspect);
    return cam;
}

#[no_mangle]
pub unsafe extern "C" fn new_camera(
    p: *mut Json,
    level: *mut Json,
    cmd: i32,
    a: V,
    b: V,
    faces: *mut Faces,
    aspect: f64,
) -> *mut Json {
    return make_camera(p, level, cmd, a, b, faces, aspect, false, null_mut::<V>());
}

#[no_mangle]
pub unsafe extern "C" fn walk_camera(walk: *mut Json, r: *mut Route, time: f64) -> *mut Json {
    if walk.is_null() || r.is_null() || (*r).controls < 2 || (*r).duration <= 0.0f64 {
        return null_mut::<Json>();
    }
    let mut eye: V3 = zeroed::<V3>();
    let mut target: V3 = zeroed::<V3>();
    route_seek(plan(), walk, r, time, 30, &raw mut eye, &raw mut target);
    let frame: *mut Json = node(OBJECT);
    let l: *mut Json = find_id(
        get(plan(), c"levels".as_ptr().cast_mut()),
        text(walk, c"levelId".as_ptr().cast_mut()),
    );
    setstr(
        frame,
        c"view".as_ptr().cast_mut(),
        c"camera".as_ptr().cast_mut(),
    );
    setstr(
        frame,
        c"kind".as_ptr().cast_mut(),
        c"perspective".as_ptr().cast_mut(),
    );
    setstr(frame, c"levelId".as_ptr().cast_mut(), id(l));
    camera_point(
        frame,
        c"position".as_ptr().cast_mut(),
        v(eye.x, eye.z),
        eye.y,
    );
    camera_point(
        frame,
        c"target".as_ptr().cast_mut(),
        v(target.x, target.z),
        target.y,
    );
    setnum(
        frame,
        c"eyeHeight".as_ptr().cast_mut(),
        round((eye.y - num(l, c"elevation".as_ptr().cast_mut())) * 100.0f64) / 100.0f64,
    );
    setnum(
        frame,
        c"fov".as_ptr().cast_mut(),
        number(walk, c"fov".as_ptr().cast_mut(), 55.0f64),
    );
    return frame;
}

#[no_mangle]
pub unsafe extern "C" fn save_walk_camera(frame: *mut Json) -> bool {
    if frame.is_null()
        || !camera_usable(frame)
        || find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(frame, c"levelId".as_ptr().cast_mut()),
        )
        .is_null()
    {
        return false;
    }
    let cam: *mut Json = create(
        plan(),
        c"cameras".as_ptr().cast_mut(),
        text(frame, c"levelId".as_ptr().cast_mut()),
    );
    if cam.is_null() {
        return false;
    }
    merge_fields(cam, frame);
    unique_camera(plan(), cam, c"Camera".as_ptr().cast_mut());
    camera_look(plan(), cam);
    let mut key: [i8; 256] = [0; 256];
    snprintf(
        &raw mut key as *mut i8,
        size_of::<[i8; 256]>(),
        c"%s".as_ptr().cast_mut(),
        id(cam),
    );
    changed(true);
    return open_camera(find_id(
        get(plan(), c"cameras".as_ptr().cast_mut()),
        &raw mut key as *mut i8,
    ));
}

#[no_mangle]
pub unsafe extern "C" fn camera_preview(cmd: i32, a: V, b: V, edge: *mut V) -> *mut Json {
    return make_camera(
        plan(),
        floor_data(),
        cmd,
        a,
        b,
        &raw mut app.faces,
        1.0f64,
        true,
        edge,
    );
}

#[no_mangle]
pub unsafe extern "C" fn camera_scale() -> f64 {
    return fmax(1.2f64, 22.0f64 / (18.0f64 * fmax(0.01f64, tool_zoom())));
}

#[no_mangle]
pub unsafe extern "C" fn auto_elevation(p: *mut Json, side: i32, aspect: f64) -> *mut Json {
    static mut sides: [*mut i8; 4] = unsafe {
        [
            c"front".as_ptr().cast_mut(),
            c"right".as_ptr().cast_mut(),
            c"back".as_ptr().cast_mut(),
            c"left".as_ptr().cast_mut(),
        ]
    };
    static mut labels: [*mut i8; 4] = unsafe {
        [
            c"F".as_ptr().cast_mut(),
            c"R".as_ptr().cast_mut(),
            c"B".as_ptr().cast_mut(),
            c"L".as_ptr().cast_mut(),
        ]
    };
    static mut names: [*mut i8; 4] = unsafe {
        [
            c"Front Elevation".as_ptr().cast_mut(),
            c"Right Elevation".as_ptr().cast_mut(),
            c"Back Elevation".as_ptr().cast_mut(),
            c"Left Elevation".as_ptr().cast_mut(),
        ]
    };
    if side < 0 || side >= 4 || count(get(p, c"walls".as_ptr().cast_mut())) == 0 {
        return null_mut::<Json>();
    }
    let box_: Bounds = model_box(p, null_mut::<f64>(), null_mut::<f64>());
    let center: V = mul(add(box_.lo, box_.hi), 0.5f64);
    let u: V = rotate(
        v(1.0f64, 0.0f64),
        ((-side as f64) * 3.141592653589793f64) / 2.0f64,
    );
    let n: V = perp(u);
    let span: V = mul(sub(box_.hi, box_.lo), 0.5f64);
    let mid: V = add(center, mul(n, 120.0f64 + fabs(dot(n, span))));
    let half: V = mul(u, 24.0f64 + fabs(dot(u, span)));
    let mut a: V = sub(mid, half);
    let mut b: V = add(mid, half);
    a = v(round(a.x), round(a.y));
    b = v(round(b.x), round(b.y));
    let list: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let mut cam: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(list) {
            if (is(
                at(list, i),
                c"auto".as_ptr().cast_mut(),
                *(&raw mut sides as *mut *mut i8).offset(side as isize),
            ) as i32)
                != 0
                && (is(
                    at(list, i),
                    c"view".as_ptr().cast_mut(),
                    c"elevation".as_ptr().cast_mut(),
                ) as i32)
                    != 0
            {
                cam = at(list, i);
                break 'cycle1;
            }
            i += 1;
        }
    }
    let s: *mut Json = get(cam, c"section".as_ptr().cast_mut());
    if !s.is_null()
        && dist(a, pt(s, c"a".as_ptr().cast_mut())) < 0.01f64
        && dist(b, pt(s, c"b".as_ptr().cast_mut())) < 0.01f64
    {
        return cam;
    }
    if cam.is_null() {
        cam = create(p, c"cameras".as_ptr().cast_mut(), null_mut::<i8>());
        setstr(
            cam,
            c"kind".as_ptr().cast_mut(),
            c"orthographic".as_ptr().cast_mut(),
        );
        setstr(
            cam,
            c"view".as_ptr().cast_mut(),
            c"elevation".as_ptr().cast_mut(),
        );
        setstr(
            cam,
            c"name".as_ptr().cast_mut(),
            *(&raw mut names as *mut *mut i8).offset(side as isize),
        );
        setstr(
            cam,
            c"label".as_ptr().cast_mut(),
            *(&raw mut labels as *mut *mut i8).offset(side as isize),
        );
        setstr(
            cam,
            c"auto".as_ptr().cast_mut(),
            *(&raw mut sides as *mut *mut i8).offset(side as isize),
        );
    }
    put(
        cam,
        c"section".as_ptr().cast_mut(),
        section_data(a, b, center),
    );
    if s.is_null() {
        camera_look(p, cam);
    }
    fit_section(p, cam, aspect);
    return cam;
}

#[no_mangle]
pub unsafe extern "C" fn camera_paste(p: *mut Json, o: *mut Json, src: *mut Json) {
    render_copy_camera(p, o, src);
    unset(o, c"auto".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let from: *mut Json = find_id(levels, text(src, c"levelId".as_ptr().cast_mut()));
    let to: *mut Json = find_id(levels, text(o, c"levelId".as_ptr().cast_mut()));
    let dy: f64 = if !from.is_null() && !to.is_null() {
        (num(to, c"elevation".as_ptr().cast_mut()) - num(from, c"elevation".as_ptr().cast_mut()))
    } else {
        0.0f64
    };
    let a: *mut Json = get(o, c"position".as_ptr().cast_mut());
    let b: *mut Json = get(o, c"target".as_ptr().cast_mut());
    let clip: *mut Json = property(o, c"section.clipY".as_ptr().cast_mut());
    setnum(
        a,
        c"y".as_ptr().cast_mut(),
        num(a, c"y".as_ptr().cast_mut()) + dy,
    );
    setnum(
        b,
        c"y".as_ptr().cast_mut(),
        num(b, c"y".as_ptr().cast_mut()) + dy,
    );
    {
        let mut i: i32 = 0;
        while i < count(clip) {
            update_number(at(clip, i), (*at(clip, i)).number + dy);
            i += 1;
        }
    }
    let notes: *mut Json = get(o, c"notes".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(notes) {
            {
                let n: *mut Json = at(notes, i);
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let q: *mut Json = get(
                                n,
                                if j != 0 {
                                    c"b".as_ptr().cast_mut()
                                } else {
                                    c"a".as_ptr().cast_mut()
                                },
                            );
                            if !q.is_null() {
                                setnum(
                                    q,
                                    c"y".as_ptr().cast_mut(),
                                    num(q, c"y".as_ptr().cast_mut()) + dy,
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
    let mut base: [i8; 240] = [0; 240];
    format_utf8!(
        ((&raw mut base) as *mut i8),
        size_of::<[i8; 240]>(),
        c"%.218s".as_ptr().cast_mut(),
        text(src, c"name".as_ptr().cast_mut())
    );
    let space: *mut i8 = strrchr(&raw mut base as *mut i8, 32);
    if !space.is_null()
        && (*space.offset(1isize) as i32) != 0
        && strspn(space.offset(1isize), c"0123456789".as_ptr().cast_mut())
            == strlen(space.offset(1isize))
    {
        (*space) = 0 as i8;
    }
    unique_camera(
        p,
        o,
        if (*(&raw mut base as *mut i8) as i32) != 0 {
            (&raw mut base as *mut i8)
        } else {
            c"Camera".as_ptr().cast_mut()
        },
    );
}

unsafe fn default_id(o: *mut Json, prefix: *mut i8, base: *mut i8, n: i32) {
    let mut tmp: [i8; 64] = [0; 64];
    if (*id(o)) == 0 {
        snprintf(
            &raw mut tmp as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s%d".as_ptr().cast_mut(),
            prefix,
            n,
        );
        setstr(o, c"id".as_ptr().cast_mut(), &raw mut tmp as *mut i8);
    }
    if (*text(o, c"name".as_ptr().cast_mut())) == 0 {
        snprintf(
            &raw mut tmp as *mut i8,
            size_of::<[i8; 64]>(),
            c"%s %d".as_ptr().cast_mut(),
            base,
            n,
        );
        setstr(o, c"name".as_ptr().cast_mut(), &raw mut tmp as *mut i8);
    }
}

unsafe fn camera_number(v0: *mut Json, fallback: f64) -> f64 {
    if v0.is_null() {
        return fallback;
    }
    if (*v0).kind == NUMBER {
        return (*v0).number;
    }
    let s: *mut i8 = str(v0);
    let mut end: *mut i8 = null_mut::<i8>();
    let x: f64 = strtod(s, &raw mut end);
    if (end == s || !(fpclassify(2, 1, -1i32, -2i32, 0, x as f64) <= 0)) {
        return fallback;
    }
    return if (*end.offset(strspn(end, c" \t\n\r".as_ptr().cast_mut()) as isize) as i32) != 0 {
        fallback
    } else {
        x
    };
}

unsafe fn camera_coords(q: *mut Json, x: f64, y: f64, z: f64) {
    if q.is_null() || (*q).kind != OBJECT {
        return;
    }
    setnum(
        q,
        c"x".as_ptr().cast_mut(),
        camera_number(get(q, c"x".as_ptr().cast_mut()), x),
    );
    setnum(
        q,
        c"y".as_ptr().cast_mut(),
        camera_number(get(q, c"y".as_ptr().cast_mut()), y),
    );
    if (fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
        setnum(
            q,
            c"z".as_ptr().cast_mut(),
            camera_number(get(q, c"z".as_ptr().cast_mut()), z),
        );
    }
}

unsafe fn camera_optional(o: *mut Json, key: *mut i8) {
    let value: *mut Json = get(o, key);
    if value.is_null() || (*value).kind == NUMBER {
        return;
    }
    let v0: f64 = camera_number(value, f32::NAN as f64);
    if (fpclassify(2, 1, -1i32, -2i32, 0, v0 as f64) <= 0) {
        setnum(o, key, v0);
    } else {
        unset(o, key);
    }
}

unsafe fn clean_walk_point(q: *mut Json) {
    camera_coords(q, 0.0f64, 0.0f64, f32::NAN as f64);
    let key: *mut Json = get(q, c"key".as_ptr().cast_mut());
    if key.is_null() {
        return;
    }
    if (*key).kind == OBJECT {
        {
            let mut i: i32 = count(key) - 1;
            while i >= 0 {
                {
                    let field0: *mut Json = at(key, i);
                    let name: *mut i8 = (*field0).key;
                    let positive: bool = strcmp(name, c"pause".as_ptr().cast_mut()) == 0
                        || strcmp(name, c"speed".as_ptr().cast_mut()) == 0;
                    let value: f64 = camera_number(field0, f32::NAN as f64);
                    if (!(fpclassify(2, 1, -1i32, -2i32, 0, value as f64) <= 0)
                        || (if (positive as i32) != 0 {
                            ((value <= 0.0f64) as i32)
                        } else {
                            ((!(strcmp(name, c"eyeHeight".as_ptr().cast_mut()) == 0)
                                && !(strcmp(name, c"pitch".as_ptr().cast_mut()) == 0)
                                && !(strcmp(name, c"angle".as_ptr().cast_mut()) == 0))
                                as i32)
                        }) != 0)
                    {
                        remove_at(key, i);
                    } else if (*field0).kind != NUMBER {
                        setnum(key, name, value);
                    }
                }
                i -= 1;
            }
        }
    }
    if (*key).kind != OBJECT || count(key) == 0 {
        unset(q, c"key".as_ptr().cast_mut());
    }
}

#[no_mangle]
pub unsafe extern "C" fn normalize_cameras(p: *mut Json, loading: bool) {
    let cams: *mut Json = get(p, c"cameras".as_ptr().cast_mut());
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let paths: *mut Json = get(p, c"walkPaths".as_ptr().cast_mut());
    {
        let mut i: i32 = count(cams) - 1;
        'cycle1: while i >= 0 {
            {
                let c: *mut Json = at(cams, i);
                let l: *mut Json = find_id(levels, text(c, c"levelId".as_ptr().cast_mut()));
                if (*c).kind != OBJECT
                    || ((*text(c, c"levelId".as_ptr().cast_mut()) as i32) != 0 && l.is_null())
                {
                    remove_at(cams, i);
                    {
                        i -= 1;
                        continue 'cycle1;
                    }
                }
                let mut a: *mut Json = get(c, c"position".as_ptr().cast_mut());
                let mut b: *mut Json = get(c, c"target".as_ptr().cast_mut());
                let s: *mut Json = get(c, c"section".as_ptr().cast_mut());
                let ortho: bool = is(
                    c,
                    c"kind".as_ptr().cast_mut(),
                    c"orthographic".as_ptr().cast_mut(),
                );
                if loading {
                    default_id(
                        c,
                        c"cam".as_ptr().cast_mut(),
                        c"Camera".as_ptr().cast_mut(),
                        i + 1,
                    );
                    if !ortho {
                        setstr(
                            c,
                            c"kind".as_ptr().cast_mut(),
                            c"perspective".as_ptr().cast_mut(),
                        );
                    }
                    if a.is_null() || (*a).kind != OBJECT {
                        camera_point(
                            c,
                            c"position".as_ptr().cast_mut(),
                            v(0.0f64, 0.0f64),
                            60.0f64,
                        );
                        a = get(c, c"position".as_ptr().cast_mut());
                    }
                    camera_coords(a, 0.0f64, 60.0f64, 0.0f64);
                    if b.is_null() || (*b).kind != OBJECT {
                        camera_point(
                            c,
                            c"target".as_ptr().cast_mut(),
                            add(
                                camera_xz(c, c"position".as_ptr().cast_mut()),
                                v(100.0f64, 0.0f64),
                            ),
                            num(a, c"y".as_ptr().cast_mut()),
                        );
                        b = get(c, c"target".as_ptr().cast_mut());
                    }
                    camera_coords(
                        b,
                        num(a, c"x".as_ptr().cast_mut()) + 100.0f64,
                        num(a, c"y".as_ptr().cast_mut()),
                        num(a, c"z".as_ptr().cast_mut()),
                    );
                    camera_optional(c, c"fov".as_ptr().cast_mut());
                    camera_optional(c, c"eyeHeight".as_ptr().cast_mut());
                    camera_optional(c, c"clipWithin".as_ptr().cast_mut());
                    if !s.is_null() && (*s).kind == OBJECT {
                        camera_coords(
                            get(s, c"a".as_ptr().cast_mut()),
                            0.0f64,
                            0.0f64,
                            f32::NAN as f64,
                        );
                        camera_coords(
                            get(s, c"b".as_ptr().cast_mut()),
                            0.0f64,
                            0.0f64,
                            f32::NAN as f64,
                        );
                        camera_optional(s, c"look".as_ptr().cast_mut());
                        camera_optional(s, c"backClip".as_ptr().cast_mut());
                    }
                    if num(c, c"fov".as_ptr().cast_mut()) <= 0.0f64 {
                        setnum(
                            c,
                            c"fov".as_ptr().cast_mut(),
                            (if (ortho as i32) != 0 { 480 } else { 55 }) as f64,
                        );
                    }
                    if (*text(c, c"view".as_ptr().cast_mut())) == 0 {
                        let range: f64 = hypot(
                            dist(
                                camera_xz(c, c"position".as_ptr().cast_mut()),
                                camera_xz(c, c"target".as_ptr().cast_mut()),
                            ),
                            num(a, c"y".as_ptr().cast_mut()) - num(b, c"y".as_ptr().cast_mut()),
                        );
                        setstr(
                            c,
                            c"view".as_ptr().cast_mut(),
                            (if (ortho as i32) != 0 {
                                (if !s.is_null() {
                                    c"section".as_ptr().cast_mut()
                                } else {
                                    c"ortho-overview".as_ptr().cast_mut()
                                })
                            } else {
                                (if !l.is_null() || range <= 1.01f64 {
                                    c"camera".as_ptr().cast_mut()
                                } else {
                                    c"overview".as_ptr().cast_mut()
                                })
                            }),
                        );
                    }
                }
                if (is(
                    c,
                    c"view".as_ptr().cast_mut(),
                    c"camera".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    && !l.is_null()
                    && !get(c, c"eyeHeight".as_ptr().cast_mut()).is_null()
                {
                    let y: f64 = num(l, c"elevation".as_ptr().cast_mut())
                        + num(c, c"eyeHeight".as_ptr().cast_mut());
                    if fabs(num(a, c"y".as_ptr().cast_mut()) - y) > 1e-06f64 {
                        setnum(
                            b,
                            c"y".as_ptr().cast_mut(),
                            (y + num(b, c"y".as_ptr().cast_mut()))
                                - num(a, c"y".as_ptr().cast_mut()),
                        );
                        setnum(a, c"y".as_ptr().cast_mut(), y);
                    }
                }
                if !s.is_null() && (*s).kind == OBJECT && length(vec(s)) > 0.0001f64 {
                    if num(s, c"look".as_ptr().cast_mut()) != (-1i32 as f64) {
                        setnum(s, c"look".as_ptr().cast_mut(), 1.0f64);
                    }
                    let clip: *mut Json = get(s, c"clipY".as_ptr().cast_mut());
                    if !clip.is_null()
                        && (count(clip) != 2
                            || (*at(clip, 0)).kind != NUMBER
                            || (*at(clip, 1)).kind != NUMBER
                            || (*at(clip, 0)).number >= (*at(clip, 1)).number)
                    {
                        unset(s, c"clipY".as_ptr().cast_mut());
                    }
                    section_plane(c);
                } else if !s.is_null() {
                    unset(c, c"section".as_ptr().cast_mut());
                }
            }
            i -= 1;
        }
    }
    {
        let mut i: i32 = count(paths) - 1;
        'cycle2: while i >= 0 {
            {
                let path0: *mut Json = at(paths, i);
                let points: *mut Json = get(path0, c"points".as_ptr().cast_mut());
                if (*path0).kind != OBJECT || points.is_null() || (*points).kind != ARRAY {
                    remove_at(paths, i);
                    {
                        i -= 1;
                        continue 'cycle2;
                    }
                }
                if loading {
                    default_id(
                        path0,
                        c"wp".as_ptr().cast_mut(),
                        c"Path".as_ptr().cast_mut(),
                        i + 1,
                    );
                    if (*text(path0, c"levelId".as_ptr().cast_mut())) == 0 {
                        setstr(path0, c"levelId".as_ptr().cast_mut(), id(at(levels, 0)));
                    }
                    setnum(
                        path0,
                        c"eyeHeight".as_ptr().cast_mut(),
                        camera_number(get(path0, c"eyeHeight".as_ptr().cast_mut()), 60.0f64),
                    );
                    setnum(
                        path0,
                        c"speed".as_ptr().cast_mut(),
                        fmax(
                            1.0f64,
                            camera_number(get(path0, c"speed".as_ptr().cast_mut()), 36.0f64),
                        ),
                    );
                    camera_optional(path0, c"pitch".as_ptr().cast_mut());
                    camera_optional(path0, c"fov".as_ptr().cast_mut());
                    camera_optional(path0, c"focusHeight".as_ptr().cast_mut());
                    if !get(path0, c"focus".as_ptr().cast_mut()).is_null()
                        && (*get(path0, c"focus".as_ptr().cast_mut())).kind != OBJECT
                    {
                        unset(path0, c"focus".as_ptr().cast_mut());
                    }
                    camera_coords(
                        get(path0, c"focus".as_ptr().cast_mut()),
                        0.0f64,
                        0.0f64,
                        f32::NAN as f64,
                    );
                    {
                        let mut j: i32 = count(points) - 1;
                        'cycle3: while j >= 0 {
                            {
                                let q: *mut Json = at(points, j);
                                if (*q).kind == OBJECT {
                                    clean_walk_point(q);
                                }
                                if (*q).kind != OBJECT
                                    || fabs(num(q, c"x".as_ptr().cast_mut())) >= 10000000.0f64
                                    || fabs(num(q, c"y".as_ptr().cast_mut())) >= 10000000.0f64
                                {
                                    remove_at(points, j);
                                    {
                                        j -= 1;
                                        continue 'cycle3;
                                    }
                                }
                            }
                            j -= 1;
                        }
                    }
                }
                if count(points) < 2
                    || (*points).kind != ARRAY
                    || find_id(levels, text(path0, c"levelId".as_ptr().cast_mut())).is_null()
                {
                    remove_at(paths, i);
                }
            }
            i -= 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn facing_span(e: Stretch, eye: V) -> bool {
    let side: i32 = outside_span(e);
    if side == 0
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
        || (is(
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
    {
        return false;
    }
    let n: V = mul(perp(unit(sub(e.b, e.a))), side as f64);
    return dot(n, sub(eye, e.a)) > num(e.wall, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 1.0f64;
}

#[no_mangle]
pub unsafe extern "C" fn behind_wall(o: *mut Json, w: *mut Json) -> bool {
    if num(o, c"elevation".as_ptr().cast_mut()) < 30.0f64
        && num(o, c"height".as_ptr().cast_mut()) < 80.0f64
    {
        return false;
    }
    let d: V = vec(w);
    let v0: V = sub(xy(o), pt(w, c"a".as_ptr().cast_mut()));
    let square: f64 = dot(d, d);
    if square < 1e-06f64 {
        return false;
    }
    let t: f64 = dot(v0, d) / square;
    if t < (-0.05f64) || t > 1.05f64 {
        return false;
    }
    let reach: f64 = (num(w, c"thickness".as_ptr().cast_mut())
        + fmin(
            num(o, c"width".as_ptr().cast_mut()),
            num(o, c"depth".as_ptr().cast_mut()),
        ))
        * 0.5f64
        + 2.0f64;
    return length(sub(v0, mul(d, t))) <= reach;
}

#[no_mangle]
pub unsafe extern "C" fn near_plane(walk: bool, distance: f64, camera: *mut Json) -> f64 {
    if num(camera, c"clipWithin".as_ptr().cast_mut()) > 0.0f64 {
        return clamp(
            num(camera, c"clipWithin".as_ptr().cast_mut()),
            0.1f64,
            1000000.0f64,
        );
    }
    return if (walk as i32) != 0 {
        2.0f64
    } else {
        fmax(1.0f64, distance * 0.08f64)
    };
}

#[no_mangle]
pub unsafe extern "C" fn camera_drag(
    o: *mut Json,
    handle: i32,
    start: V,
    dest: V,
    shift: bool,
    preview: bool,
) -> bool {
    if get(o, c"position".as_ptr().cast_mut()).is_null()
        || get(o, c"target".as_ptr().cast_mut()).is_null()
    {
        return false;
    }
    let mut a: V = camera_xz(o, c"position".as_ptr().cast_mut());
    let mut b: V = camera_xz(o, c"target".as_ptr().cast_mut());
    let mut y0: f64 = num(
        get(o, c"position".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    let mut y1: f64 = num(
        get(o, c"target".as_ptr().cast_mut()),
        c"y".as_ptr().cast_mut(),
    );
    let s: *mut Json = get(o, c"section".as_ptr().cast_mut());
    let delta: V = sub(dest, start);
    if !s.is_null() {
        let mut first: V = pt(s, c"a".as_ptr().cast_mut());
        let mut last: V = pt(s, c"b".as_ptr().cast_mut());
        if handle == 1 || handle == 2 {
            if !is(
                o,
                c"view".as_ptr().cast_mut(),
                c"section".as_ptr().cast_mut(),
            ) || dist(
                dest,
                pt(
                    s,
                    if handle == 1 {
                        c"b".as_ptr().cast_mut()
                    } else {
                        c"a".as_ptr().cast_mut()
                    },
                ),
            ) < 12.0f64
            {
                return false;
            }
            if handle == 1 {
                first = dest;
            } else {
                last = dest;
            }
        } else if handle == 0 || handle == GRIP_MOVE {
            first = add(first, delta);
            last = add(last, delta);
        } else {
            return false;
        }
        reshape_section(
            o,
            mul(add(first, last), 0.5f64),
            sub(last, first),
            dist(first, last),
            if app.height != 0 {
                ((app.width as f64) / (app.height as f64))
            } else {
                1.5f64
            },
            preview,
        );
        return true;
    }
    if handle == GRIP_ROTATE {
        let d: V = sub(dest, a);
        if length(d) < 0.01f64 {
            return false;
        }
        let mut angle: f64 = atan2(d.y, d.x);
        if !shift {
            angle = (floor((angle * 12.0f64) / 3.141592653589793f64 + 0.5f64)
                * 3.141592653589793f64)
                / 12.0f64;
        }
        b = add(a, rotate(v(dist(a, b), 0.0f64), angle));
    } else if handle == 1 || handle == 2 {
        let range: f64 = fmax(1.0f64, dist(a, b));
        if handle == 1 {
            a = dest;
        } else {
            b = dest;
        }
        if dist(a, b) < 12.0f64 {
            return false;
        }
        y1 = y0 + ((y1 - y0) * dist(a, b)) / range;
    } else if handle == 0 || handle == GRIP_MOVE {
        a = add(a, delta);
        b = add(b, delta);
    } else {
        return false;
    }
    if !preview
        && (is(
            o,
            c"view".as_ptr().cast_mut(),
            c"camera".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && dist(a, camera_xz(o, c"position".as_ptr().cast_mut())) > 1e-05f64
    {
        let l: *mut Json = find_id(
            get(plan(), c"levels".as_ptr().cast_mut()),
            text(o, c"levelId".as_ptr().cast_mut()),
        );
        if !l.is_null() {
            let change: f64 = walk_base_at(plan(), l, a)
                - walk_base_at(plan(), l, camera_xz(o, c"position".as_ptr().cast_mut()));
            y0 += change;
            y1 += change;
            setnum(
                o,
                c"eyeHeight".as_ptr().cast_mut(),
                y0 - num(l, c"elevation".as_ptr().cast_mut()),
            );
        }
    }
    camera_point(o, c"position".as_ptr().cast_mut(), a, y0);
    camera_point(o, c"target".as_ptr().cast_mut(), b, y1);
    return true;
}
