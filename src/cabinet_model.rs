use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Casework {
    pub s: *mut Scene,
    pub c: Cabinet,
    pub base: f64,
    pub box_: u32,
    pub door: u32,
    pub pull: u32,
    pub glass: u32,
    pub steel: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Panel {
    pub a: V,
    pub u: V,
    pub n: V,
    pub width: f64,
    pub lo: f64,
    pub hi: f64,
}
unsafe fn lift(v0: V, z: f64) -> V3 {
    return V3 {
        x: v0.x,
        y: z,
        z: v0.y,
    };
}

unsafe fn finish0(s: *mut Scene, o: *mut Json, slot: *mut i8, fallback: u32) -> u32 {
    return surface_finish(s, o, slot, cabinet_material((*s).plan, o, slot), fallback);
}

unsafe fn measure(m: *mut Casework, key: *mut i8, fallback: f64) -> f64 {
    let val: *mut Json = cabinet_setting((*(*m).s).plan, (*m).c.owner, key);
    return if !val.is_null() && (*val).kind == NUMBER {
        (*val).number
    } else {
        fallback
    };
}

unsafe fn feature(m: *mut Casework, key: *mut i8) -> bool {
    let val: *mut Json = cabinet_setting((*(*m).s).plan, (*m).c.owner, key);
    return !val.is_null() && (*val).kind == J_BOOL && (*val).number != 0.0f64;
}

unsafe fn face_xy(p: Panel, x: f64, y: f64) -> V {
    return add(p.a, add(mul(p.u, x), mul(p.n, y)));
}

unsafe fn panel_box(
    s: *mut Scene,
    p: Panel,
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    if x1 - x0 < 0.001f64 || y1 - y0 < 0.001f64 || hi - lo < 0.001f64 {
        return;
    }
    let mut q: [V; 4] = [
        face_xy(p, x0, y0),
        face_xy(p, x1, y0),
        face_xy(p, x1, y1),
        face_xy(p, x0, y1),
    ];
    model_block(s, &raw mut q as *mut V, lo, hi, rgb);
}

unsafe fn surround(s: *mut Scene, p: Panel, rail: f64, back: f64, front: f64, rgb: u32) {
    panel_box(s, p, 0.0f64, rail, back, front, p.lo, p.hi, rgb);
    panel_box(s, p, p.width - rail, p.width, back, front, p.lo, p.hi, rgb);
    panel_box(
        s,
        p,
        rail,
        p.width - rail,
        back,
        front,
        p.lo,
        p.lo + rail,
        rgb,
    );
    panel_box(
        s,
        p,
        rail,
        p.width - rail,
        back,
        front,
        p.hi - rail,
        p.hi,
        rgb,
    );
}

unsafe fn handle(m: *mut Casework, p: Panel, face: CabinetFace, oven: bool) {
    let key: *mut i8 = if (oven as i32) != 0 {
        c"bar".as_ptr().cast_mut()
    } else {
        str(cabinet_setting(
            (*(*m).s).plan,
            (*m).c.owner,
            c"hardware".as_ptr().cast_mut(),
        ))
    };
    if strcmp(key, c"none".as_ptr().cast_mut()) == 0 || p.width < 1.0f64 || p.hi - p.lo < 1.0f64 {
        return;
    }
    let door: bool = strcmp(face.kind, c"door".as_ptr().cast_mut()) == 0;
    let off: f64 = fmin(1.5f64, p.width * 0.25f64);
    let side: f64 = if (door as i32) != 0 {
        (if (face.left as i32) != 0 {
            (p.width - off)
        } else {
            off
        })
    } else {
        (p.width * 0.5f64)
    };
    let t: f64 = fmin(3.75f64, (p.hi - p.lo) * 0.5f64);
    let h: f64 = if (door as i32) != 0 {
        (if (face.low_pull as i32) != 0 {
            (p.lo + t)
        } else {
            (p.hi - t)
        })
    } else {
        (if (oven as i32) != 0 {
            (p.hi - 2.5f64)
        } else {
            ((p.lo + p.hi) * 0.5f64)
        })
    };
    let center: V = face_xy(p, side, 1.25f64);
    if strcmp(key, c"knob".as_ptr().cast_mut()) == 0
        || ((door as i32) != 0 && strcmp(key, c"cup".as_ptr().cast_mut()) == 0)
    {
        cylinder_model(
            (*m).s,
            lift(face_xy(p, side, 0.65f64), h),
            lift(center, h),
            0.2f64,
            0.25f64,
            8,
            (*m).pull,
        );
        cylinder_model(
            (*m).s,
            lift(center, h),
            lift(face_xy(p, side, 1.65f64), h),
            0.6f64,
            0.54f64,
            12,
            (*m).pull,
        );
        return;
    }
    let half: f64 = if (oven as i32) != 0 {
        (p.width * 0.39f64)
    } else {
        fmin(
            2.8f64,
            (if (door as i32) != 0 {
                (p.hi - p.lo)
            } else {
                p.width
            }) * 0.37f64,
        )
    };
    if strcmp(key, c"cup".as_ptr().cast_mut()) == 0 {
        panel_box(
            (*m).s,
            p,
            side - half,
            side + half,
            0.75f64,
            1.85f64,
            h,
            h + 0.8f64,
            (*m).pull,
        );
        return;
    }
    let r: f64 = if (oven as i32) != 0 { 0.45f64 } else { 0.2f64 };
    let space: f64 = if (oven as i32) != 0 { 2.25f64 } else { 1.8f64 };
    let mut ends: [V3; 2] = [zeroed::<V3>(); 2];
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let sign: f64 = (if i != 0 { 1 } else { (-1i32) }) as f64;
                let x: f64 = side
                    + (if (door as i32) != 0 {
                        0.0f64
                    } else {
                        (sign * half)
                    });
                let z: f64 = h
                    + (if (door as i32) != 0 {
                        (sign * half)
                    } else {
                        0.0f64
                    });
                (*(&raw mut ends as *mut V3).offset(i as isize)) = lift(face_xy(p, x, space), z);
                cylinder_model(
                    (*m).s,
                    lift(face_xy(p, x, 0.68f64), z),
                    *(&raw mut ends as *mut V3).offset(i as isize),
                    r,
                    r,
                    8,
                    (*m).pull,
                );
            }
            i += 1;
        }
    }
    cylinder_model(
        (*m).s,
        *(&raw mut ends as *mut V3).offset(0isize),
        *(&raw mut ends as *mut V3).offset(1isize),
        r,
        r,
        10,
        (*m).pull,
    );
}

unsafe fn door_bevel(m: *mut Casework, p: Panel, edge: f64, depth: f64, inner: f64, inset: f64) {
    let width: f64 = p.width;
    let height: f64 = p.hi - p.lo;
    let mut start: [V3; 4] = [zeroed::<V3>(); 4];
    let mut end: [V3; 4] = [zeroed::<V3>(); 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let right: bool = i == 1 || i == 2;
                (*(&raw mut start as *mut V3).offset(i as isize)) = lift(
                    face_xy(
                        p,
                        if (right as i32) != 0 {
                            (width - edge)
                        } else {
                            edge
                        },
                        depth,
                    ),
                    p.lo + (if i >= 2 { (height - edge) } else { edge }),
                );
                (*(&raw mut end as *mut V3).offset(i as isize)) = lift(
                    face_xy(
                        p,
                        if (right as i32) != 0 {
                            (width - inner)
                        } else {
                            inner
                        },
                        inset,
                    ),
                    p.lo + (if i >= 2 { (height - inner) } else { inner }),
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 4 {
            model_quad(
                (*m).s,
                *(&raw mut start as *mut V3).offset(i as isize),
                *(&raw mut start as *mut V3).offset(((i + 1) % 4) as isize),
                *(&raw mut end as *mut V3).offset(((i + 1) % 4) as isize),
                *(&raw mut end as *mut V3).offset(i as isize),
                (*m).door,
            );
            i += 1;
        }
    }
}

unsafe fn front(m: *mut Casework, face: CabinetFace) {
    let c: Cabinet = (*m).c;
    let s: *mut Scene = (*m).s;
    let door: bool = strcmp(face.kind, c"door".as_ptr().cast_mut()) == 0;
    let drawer: bool = strcmp(face.kind, c"drawer".as_ptr().cast_mut()) == 0;
    let oven: bool = strcmp(face.kind, c"appliance".as_ptr().cast_mut()) == 0;
    let panel: bool = strcmp(face.kind, c"panel".as_ptr().cast_mut()) == 0;
    let framed: bool = strcmp(
        str(cabinet_setting(
            (*s).plan,
            c.owner,
            c"construction".as_ptr().cast_mut(),
        )),
        c"framed".as_ptr().cast_mut(),
    ) == 0;
    let overlay: *mut i8 = if (framed as i32) != 0 {
        str(cabinet_setting(
            (*s).plan,
            c.owner,
            c"overlay".as_ptr().cast_mut(),
        ))
    } else {
        c"full".as_ptr().cast_mut()
    };
    let mut w: f64 = dist(face.a, face.b);
    let h: f64 = face.top - face.bottom;
    let stile: f64 = clamp(
        measure(m, c"stile".as_ptr().cast_mut(), 1.5f64),
        0.5f64,
        4.0f64,
    );
    let axis: V = unit(sub(face.b, face.a));
    let mut normal: V = perp(axis);
    if cross(c.u, c.d) < 0.0f64
        && !(strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
            && !is(
                c.props,
                c"cornerType".as_ptr().cast_mut(),
                c"blind".as_ptr().cast_mut(),
            ))
        && !(strcmp(c.type_, c"wall-corner".as_ptr().cast_mut()) == 0)
        && !(strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0)
    {
        normal = mul(normal, -1i32 as f64);
    }
    let mut p: Panel = Panel {
        a: face.a,
        u: axis,
        n: normal,
        width: w,
        lo: face.bottom + (*m).base,
        hi: face.top + (*m).base,
    };
    if strcmp(face.kind, c"apron".as_ptr().cast_mut()) == 0 {
        panel_box(
            s,
            p,
            0.0f64,
            w,
            -0.6f64,
            1.4f64,
            p.lo,
            p.hi + c.thick,
            finish0(s, c.owner, c"sink".as_ptr().cast_mut(), 15395562u32),
        );
        return;
    }
    if (framed as i32) != 0 && !panel && !c.filler {
        surround(
            s,
            p,
            fmin(stile * 0.5f64, 0.45f64 * fmin(w, h)),
            -1.5f64,
            -0.75f64,
            (*m).box_,
        );
    }
    if strcmp(face.kind, c"opening".as_ptr().cast_mut()) == 0
        || (strcmp(face.style, c"open".as_ptr().cast_mut()) == 0 && (door as i32) != 0)
    {
        return;
    }
    let mut margin: f64 = clamp(
        measure(m, c"reveal".as_ptr().cast_mut(), 0.125f64),
        0.0f64,
        1.0f64,
    ) * 0.5f64;
    let inset: bool = strcmp(overlay, c"inset".as_ptr().cast_mut()) == 0;
    if inset {
        margin += stile * 0.5f64;
    }
    if strcmp(overlay, c"traditional".as_ptr().cast_mut()) == 0 {
        margin += fmax(
            0.0f64,
            stile * 0.5f64 - measure(m, c"overlap".as_ptr().cast_mut(), 0.5f64),
        );
    }
    margin = fmin(margin, fmin(w, h) * 0.4f64);
    p.a = face_xy(
        p,
        margin,
        if (face.outside as i32) != 0 {
            0.0f64
        } else {
            (if (inset as i32) != 0 {
                (-1.5f64)
            } else {
                (-0.75f64)
            })
        },
    );
    p.width = {
        let place = &raw mut w;
        *place = (*place) - 2.0f64 * margin;
        *place
    };
    p.lo += margin;
    p.hi -= margin;
    if (door as i32) != 0 && (flag(c.props, c"openDoors".as_ptr().cast_mut()) as i32) != 0 {
        let angle: f64 = (((clamp(
            number(c.props, c"swingAngle".as_ptr().cast_mut(), 90.0f64),
            0.0f64,
            180.0f64,
        ) * 3.141592653589793f64)
            / 180.0f64)
            * ((if (face.left as i32) != 0 { 1 } else { (-1i32) }) as f64)
            * ((if cross(p.u, p.n) < 0.0f64 { (-1i32) } else { 1 }) as f64));
        let hinge: V = face_xy(p, if (face.left as i32) != 0 { 0.0f64 } else { w }, 0.75f64);
        p.a = add(hinge, rotate(sub(p.a, hinge), angle));
        p.u = rotate(p.u, angle);
        p.n = rotate(p.n, angle);
    }
    if (drawer as i32) != 0 && (flag(c.props, c"openDrawers".as_ptr().cast_mut()) as i32) != 0 {
        let travel: f64 = fmax(1.0f64, c.depth - 4.0f64);
        p.a = face_xy(p, 0.0f64, travel * 0.75f64);
        panel_box(
            s,
            p,
            0.45f64,
            w - 0.45f64,
            -travel,
            0.0f64,
            p.lo + 0.25f64,
            p.lo + 0.65f64,
            (*m).box_,
        );
        panel_box(
            s,
            p,
            0.45f64,
            0.95f64,
            -travel,
            0.0f64,
            p.lo + 0.65f64,
            p.hi - 0.85f64,
            (*m).box_,
        );
        panel_box(
            s,
            p,
            w - 0.95f64,
            w - 0.45f64,
            -travel,
            0.0f64,
            p.lo + 0.65f64,
            p.hi - 0.85f64,
            (*m).box_,
        );
        panel_box(
            s,
            p,
            0.95f64,
            w - 0.95f64,
            -travel,
            (-travel) + 0.5f64,
            p.lo + 0.65f64,
            p.hi - 0.85f64,
            (*m).box_,
        );
    }
    let glass: bool = strcmp(face.style, c"glass".as_ptr().cast_mut()) == 0;
    let raised: bool = strcmp(face.style, c"raised".as_ptr().cast_mut()) == 0;
    let rail: f64 = fmin(2.25f64, 0.28f64 * fmin(w, p.hi - p.lo));
    if oven {
        panel_box(
            s,
            p,
            0.0f64,
            w,
            -1i32 as f64,
            0.75f64,
            p.lo,
            p.hi,
            (*m).steel,
        );
        panel_box(
            s,
            p,
            rail,
            w - rail,
            0.75f64,
            0.85f64,
            p.lo + rail,
            p.hi - rail * 1.7f64,
            2303785u32,
        );
    } else if ((glass as i32) != 0
        || (raised as i32) != 0
        || strcmp(face.style, c"shaker".as_ptr().cast_mut()) == 0)
        && !c.filler
        && w >= 5.0f64
        && p.hi - p.lo >= ((if (drawer as i32) != 0 { 7 } else { 5 }) as f64)
    {
        surround(s, p, rail, 0.0f64, 0.75f64, (*m).door);
        let span: f64 = fmin(w, p.hi - p.lo) - 2.0f64 * rail;
        let inner: f64 = rail
            + fmin(
                if (glass as i32) != 0 { 0.2f64 } else { 0.3f64 },
                span / 6.0f64,
            );
        door_bevel(
            m,
            p,
            rail,
            0.75f64,
            inner,
            if (glass as i32) != 0 { 0.5f64 } else { 0.25f64 },
        );
        if glass {
            panel_box(
                s,
                p,
                rail,
                w - rail,
                0.3f64,
                0.42f64,
                p.lo + rail,
                p.hi - rail,
                (*m).glass,
            );
        } else {
            panel_box(
                s,
                p,
                inner,
                w - inner,
                0.0f64,
                0.25f64,
                p.lo + inner,
                p.hi - inner,
                (*m).door,
            );
            if raised {
                let ridge: f64 = inner + fmin(1.75f64, span * 0.25f64);
                door_bevel(m, p, inner, 0.25f64, ridge, 0.63f64);
                panel_box(
                    s,
                    p,
                    ridge,
                    w - ridge,
                    0.25f64,
                    0.63f64,
                    p.lo + ridge,
                    p.hi - ridge,
                    (*m).door,
                );
            }
        }
    } else {
        panel_box(s, p, 0.0f64, w, 0.0f64, 0.75f64, p.lo, p.hi, (*m).door);
    }
    if (door as i32) != 0 || (drawer as i32) != 0 || (oven as i32) != 0 {
        handle(m, p, face, oven);
    }
}

unsafe fn rod(s: *mut Scene, a: V3, b: V3, r: f64, rgb: u32) {
    cylinder_model(s, a, b, r, r, 12, rgb);
}

unsafe fn faucet(m: *mut Casework, b: Basin, z: f64) {
    let c: Cabinet = (*m).c;
    let base: V = cabinet_xy(c, b.faucet.x, b.faucet.y);
    let rgb: u32 = finish0((*m).s, c.owner, c"faucet".as_ptr().cast_mut(), 11713732u32);
    let arch: f64 = (if (c.vanity as i32) != 0 { 2 } else { 3 }) as f64;
    let h: f64 = (if (c.vanity as i32) != 0 && !b.vessel {
        3
    } else {
        9
    }) as f64;
    rod((*m).s, lift(base, z), lift(base, z + 0.4f64), 1.15f64, rgb);
    rod(
        (*m).s,
        lift(base, z + 0.4f64),
        lift(base, z + h),
        0.56f64,
        rgb,
    );
    let mut last: V3 = lift(base, z + h);
    {
        let mut i: i32 = 1;
        while i <= 10 {
            {
                let a: f64 = (3.141592653589793f64 * (i as f64)) / 10.0f64;
                let q: V3 = lift(
                    add(base, mul(c.d, arch * (1.0f64 - cos(a)))),
                    z + h + arch * sin(a),
                );
                rod((*m).s, last, q, 0.4f64, rgb);
                last = q;
            }
            i += 1;
        }
    }
    rod(
        (*m).s,
        last,
        plus(
            last,
            V3 {
                x: 0.0f64,
                y: -1i32 as f64,
                z: 0.0f64,
            },
        ),
        0.48f64,
        rgb,
    );
    rod(
        (*m).s,
        lift(base, z + 1.5f64),
        lift(add(base, mul(c.u, 2.5f64)), z + 2.25f64),
        0.21f64,
        rgb,
    );
}

unsafe fn basin(m: *mut Casework, b: Basin) {
    let c: Cabinet = (*m).c;
    let s: *mut Scene = (*m).s;
    let z: f64 = (*m).base + c.height + c.thick;
    if b.cooktop {
        let rgb: u32 = finish0(s, c.owner, c"cooktop".as_ptr().cast_mut(), 1382684u32);
        let ring: *mut Json = basin_outline(c, b, 0.0f64);
        solid_loop(s, ring, z - 0.75f64, z + 0.25f64, rgb, null_mut::<Json>());
        drop(ring);
        {
            let mut i: i32 = 0;
            while i < 4 {
                {
                    let q: V = cabinet_xy(
                        c,
                        b.center.x
                            + ((if (i & 1) != 0 { 1 } else { (-1i32) }) as f64) * b.w * 0.25f64,
                        b.center.y
                            + ((if (i & 2) != 0 { 1 } else { (-1i32) }) as f64) * b.d * 0.23f64,
                    );
                    let r: f64 = fmin(b.w, b.d) * (if i == 2 { 0.19f64 } else { 0.16f64 });
                    rod(s, lift(q, z + 0.25f64), lift(q, z + 0.32f64), r, 7370104u32);
                    rod(
                        s,
                        lift(q, z + 0.32f64),
                        lift(q, z + 0.34f64),
                        r - 0.15f64,
                        rgb,
                    );
                }
                i += 1;
            }
        }
        return;
    }
    let sink: u32 = finish0(s, c.owner, c"sink".as_ptr().cast_mut(), 10265511u32);
    let center: V = cabinet_xy(c, b.center.x, b.center.y);
    let top: f64 = z
        + (if (b.vessel as i32) != 0 {
            b.depth
        } else {
            0.12f64
        });
    let bottom: f64 = top - b.depth;
    let outer: *mut Json = basin_outline(
        c,
        b,
        if (b.apron as i32) != 0 {
            0.05f64
        } else {
            0.75f64
        },
    );
    let inner: *mut Json = basin_outline(c, b, 0.0f64);
    let cuts: *mut Json = node(ARRAY);
    push(cuts, inner);
    solid_loop(s, outer, top - 0.45f64, top, sink, cuts);
    let width: f64 = if (b.vessel as i32) != 0 {
        0.62f64
    } else {
        0.86f64
    };
    let floor0: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < count(inner) {
            {
                let a: V = xy(at(inner, i));
                let d: V = xy(at(inner, (i + 1) % count(inner)));
                let x: V = add(center, mul(sub(a, center), width));
                let y: V = add(center, mul(sub(d, center), width));
                push(floor0, point(x));
                model_quad(
                    s,
                    lift(a, top),
                    lift(d, top),
                    lift(y, bottom),
                    lift(x, bottom),
                    sink,
                );
                if b.vessel {
                    let e: V = xy(at(outer, i));
                    let f: V = xy(at(outer, (i + 1) % count(outer)));
                    model_quad(
                        s,
                        lift(f, top),
                        lift(e, top),
                        lift(x, bottom),
                        lift(y, bottom),
                        sink,
                    );
                }
            }
            i += 1;
        }
    }
    solid_loop(s, floor0, bottom - 0.4f64, bottom, sink, null_mut::<Json>());
    rod(
        s,
        lift(center, bottom),
        lift(center, bottom + 0.06f64),
        0.8f64,
        (*m).steel,
    );
    drop(floor0);
    drop(outer);
    drop(cuts);
    if b.show_faucet {
        faucet(m, b, z);
    }
}

unsafe fn shelf(s: *mut Scene, mut f: Footprint, low: f64, high: f64, inset: f64, rgb: u32) {
    let mut q: [V; 16] = [zeroed::<V>(); 16];
    let ok: bool = inset > 0.0f64
        && (offset_ring(&raw mut f.pt as *mut V, f.n, inset, &raw mut q as *mut V) as i32) != 0;
    let pts: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < f.n {
            push(
                pts,
                point(if (ok as i32) != 0 {
                    (*(&raw mut q as *mut V).offset(i as isize))
                } else {
                    (*(&raw mut f.pt as *mut V).offset(i as isize))
                }),
            );
            i += 1;
        }
    }
    solid_loop(s, pts, low, high, rgb, null_mut::<Json>());
    drop(pts);
}

// Coordinates use the front plane of a cabinet or of the filler beside it.

unsafe fn cabinet_trim(
    m: *mut Casework,
    p: Panel,
    ends: CabinetEnds,
    back: f64,
    front: f64,
    toe: f64,
    left: f64,
    right: f64,
) {
    let c: Cabinet = (*m).c;
    let s: *mut Scene = (*m).s;
    let z: f64 = (*m).base;
    let h: f64 = z + c.height;
    let w: f64 = p.width;
    if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
    {
        return;
    }
    if ((c.wall as i32) != 0 || strcmp(c.family, c"tall".as_ptr().cast_mut()) == 0)
        && (feature(m, c"crown".as_ptr().cast_mut()) as i32) != 0
    {
        static mut steps: [[f64; 3]; 3] = unsafe {
            [
                [0.0f64, 1.25f64, 0.6f64],
                [1.25f64, 2.5f64, 1.5f64],
                [2.5f64, 3.25f64, 2.4f64],
            ]
        };
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[[f64; 3]; 3]>() / size_of::<[f64; 3]>()) as i32)) {
                {
                    let lo: f64 = h
                        + (*((&raw mut steps as *mut [f64; 3]).offset(i as isize) as *mut f64)
                            .offset(0isize));
                    let hi: f64 = h
                        + (*((&raw mut steps as *mut [f64; 3]).offset(i as isize) as *mut f64)
                            .offset(1isize));
                    let out: f64 = *((&raw mut steps as *mut [f64; 3]).offset(i as isize)
                        as *mut f64)
                        .offset(2isize);
                    panel_box(
                        s,
                        p,
                        if (ends.left as i32) != 0 {
                            (-out)
                        } else {
                            0.0f64
                        },
                        if (ends.right as i32) != 0 {
                            (w + out)
                        } else {
                            w
                        },
                        front - 0.01f64,
                        front + out,
                        lo,
                        hi,
                        (*m).door,
                    );
                    if ends.left {
                        panel_box(s, p, -out, 0.0f64, back, front, lo, hi, (*m).door);
                    }
                    if ends.right {
                        panel_box(s, p, w, w + out, back, front, lo, hi, (*m).door);
                    }
                }
                i += 1;
            }
        }
    }
    if (c.wall as i32) != 0 && (feature(m, c"lightRail".as_ptr().cast_mut()) as i32) != 0 {
        panel_box(
            s,
            p,
            if (ends.left as i32) != 0 {
                (-0.25f64)
            } else {
                0.0f64
            },
            if (ends.right as i32) != 0 {
                (w + 0.25f64)
            } else {
                w
            },
            front - 0.75f64,
            front + 0.25f64,
            z - 1.25f64,
            z,
            (*m).door,
        );
        if ends.left {
            panel_box(
                s,
                p,
                -0.25f64,
                0.5f64,
                back + 0.5f64,
                front - 0.75f64,
                z - 1.25f64,
                z,
                (*m).door,
            );
        }
        if ends.right {
            panel_box(
                s,
                p,
                w - 0.5f64,
                w + 0.25f64,
                back + 0.5f64,
                front - 0.75f64,
                z - 1.25f64,
                z,
                (*m).door,
            );
        }
    }
    if !c.wall && (feature(m, c"baseMolding".as_ptr().cast_mut()) as i32) != 0 {
        let y: f64 = if c.toe > 0.0f64 { toe } else { front };
        let top: f64 = z + fmin(if c.toe > 0.0f64 { c.toe } else { c.height }, 3.25f64);
        panel_box(
            s,
            p,
            if (ends.left as i32) != 0 {
                (left - 0.5f64)
            } else {
                0.0f64
            },
            if (ends.right as i32) != 0 {
                (right + 0.5f64)
            } else {
                w
            },
            y,
            y + 0.5f64,
            z,
            top,
            (*m).door,
        );
        if ends.left {
            panel_box(s, p, left - 0.5f64, left, back, y, z, top, (*m).door);
        }
        if ends.right {
            panel_box(s, p, right, right + 0.5f64, back, y, z, top, (*m).door);
        }
    }
}

unsafe fn carcass(m: *mut Casework) {
    let c: Cabinet = (*m).c;
    let s: *mut Scene = (*m).s;
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let z: f64 = (*m).base;
    let h: f64 = z + c.height;
    let mut low: f64 = z + c.toe;
    let board: f64 = fmin(0.75f64, 0.25f64 * fmin(c.width, c.depth));
    let mut f: Footprint = cabinet_outline(c, false);
    let box_: Panel = Panel {
        a: c.center,
        u: c.u,
        n: c.d,
        width: c.width,
        lo: low,
        hi: h,
    };
    let rect: bool = f.n == 4 && !(strcmp(c.type_, c"end".as_ptr().cast_mut()) == 0);
    let back: f64 = (-d) + c.seat;
    let ends: CabinetEnds = exposed_ends((*s).plan, c);
    let recess: f64 = if (flag(c.props, c"flatSides".as_ptr().cast_mut()) as i32) != 0
        || (c.filler as i32) != 0
    {
        0.0f64
    } else {
        fmin(c.recess, w * 0.8f64)
    };
    let left: f64 = if (ends.left as i32) != 0 {
        recess
    } else {
        0.0f64
    };
    let right: f64 = c.width
        - (if (ends.right as i32) != 0 {
            recess
        } else {
            0.0f64
        });
    let toe_face: f64 = fmax(back + 0.05f64, d - 0.75f64 - c.recess);
    if c.toe > 0.0f64 {
        if rect {
            panel_box(
                s,
                box_,
                (-w) + left,
                (-w) + right,
                back + (if (c.island as i32) != 0 {
                    c.recess
                } else {
                    0.0f64
                }),
                toe_face,
                z,
                low,
                (*m).box_,
            );
        } else {
            shelf(s, f, z, low, c.recess, (*m).box_);
        }
    }
    let mut trim: Panel = box_;
    trim.a = cabinet_xy(c, -w, 0.0f64);
    cabinet_trim(m, trim, ends, back, d, toe_face, left, right);
    if strcmp(c.type_, c"shelf".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"partition".as_ptr().cast_mut()) == 0
        || (c.filler as i32) != 0
    {
        shelf(s, f, low, h, 0.0f64, (*m).box_);
        return;
    }
    if strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0 {
        low = fmax(z, h - clamp(c.height - 66.0f64, 12.0f64, 18.0f64));
    }
    let mut bs: [Basin; 2] = [zeroed::<Basin>(); 2];
    let sinks: i32 = cabinet_basins(c, &raw mut bs as *mut Basin);
    if rect {
        let fridge: bool = strcmp(c.type_, c"fridge".as_ptr().cast_mut()) == 0;
        let side: f64 = if (fridge as i32) != 0 {
            clamp(
                number(c.props, c"panel".as_ptr().cast_mut(), 1.5f64),
                0.5f64,
                fmin(3.0f64, w * 0.5f64),
            )
        } else {
            board
        };
        panel_box(
            s,
            box_,
            -w,
            (-w) + side,
            back,
            d - 0.75f64,
            if (fridge as i32) != 0 { z } else { low },
            h,
            (*m).box_,
        );
        panel_box(
            s,
            box_,
            w - side,
            w,
            back,
            d - 0.75f64,
            if (fridge as i32) != 0 { z } else { low },
            h,
            (*m).box_,
        );
        panel_box(
            s,
            box_,
            (-w) + side,
            w - side,
            back,
            back + 0.5f64,
            low,
            h,
            (*m).box_,
        );
        panel_box(
            s,
            box_,
            (-w) + side,
            w - side,
            back + 0.5f64,
            d - 0.75f64,
            low,
            low + board,
            (*m).box_,
        );
        if sinks == 0 {
            panel_box(
                s,
                box_,
                (-w) + side,
                w - side,
                back + 0.5f64,
                d - 0.75f64,
                h - board,
                h,
                (*m).box_,
            );
        }
        if (c.island as i32) != 0 && c.seat > 1.0f64 {
            panel_box(s, box_, -w, w, back - 0.25f64, back, low, h, (*m).door);
            let supports: i32 = clamp(ceil(c.width / 34.0f64), 2.0f64, 12.0f64) as i32;
            {
                let mut i: i32 = 0;
                while i < supports {
                    {
                        let x: f64 = ((i as f64) / ((supports as f64) - 1.0f64) - 0.5f64)
                            * fmax(0.0f64, c.width - 6.0f64);
                        panel_box(
                            s,
                            box_,
                            x - 1.0f64,
                            x + 1.0f64,
                            (-d) + 1.0f64,
                            back,
                            h - 1.5f64,
                            h,
                            (*m).box_,
                        );
                        rod(
                            s,
                            lift(cabinet_xy(c, x, back), h - c.seat * 0.65f64),
                            lift(cabinet_xy(c, x, (-d) + 2.0f64), h - 1.0f64),
                            0.73f64,
                            (*m).box_,
                        );
                    }
                    i += 1;
                }
            }
        }
    } else {
        shelf(s, f, low, low + board, 0.0f64, (*m).box_);
        shelf(s, f, h - board, h, 0.0f64, (*m).box_);
        {
            let mut i: i32 = 0;
            'cycle2: while i < f.n {
                {
                    if (*(&raw mut f.edge as *mut i32).offset(i as isize)) == CAB_FRONT {
                        {
                            i += 1;
                            continue 'cycle2;
                        }
                    }
                    let a: V = *(&raw mut f.pt as *mut V).offset(i as isize);
                    let b: V = *(&raw mut f.pt as *mut V).offset(((i + 1) % f.n) as isize);
                    let offset: V = mul(perp(unit(sub(b, a))), board * 0.5f64);
                    bar_model(
                        s,
                        add(a, offset),
                        add(b, offset),
                        board,
                        low + board,
                        h - board,
                        (*m).box_,
                    );
                }
                i += 1;
            }
        }
    }
    let span: f64 = h - low;
    let mut n: i32 = (if (c.top as i32) != 0 {
        1
    } else {
        (if span <= 18.0f64 {
            0
        } else {
            (if span <= 30.0f64 {
                1
            } else {
                (if span <= 42.0f64 {
                    2
                } else {
                    (clamp(round(span / 16.0f64), 3.0f64, 32.0f64) as i32)
                })
            })
        })
    });
    if sinks != 0
        || strcmp(c.type_, c"drawer".as_ptr().cast_mut()) == 0
        || strcmp(c.type_, c"oven".as_ptr().cast_mut()) == 0
    {
        n = 0;
    }
    if strcmp(c.type_, c"corner".as_ptr().cast_mut()) == 0
        && (is(
            c.props,
            c"cornerType".as_ptr().cast_mut(),
            c"lazy-susan".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        let center: V = cabinet_xy(c, 0.0f64, 0.0f64);
        let radius: f64 = fmin(w, d) * 0.75f64;
        rod(s, lift(center, low), lift(center, h), 0.65f64, (*m).steel);
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let t: f64 = low + span * (0.1f64 + 0.47f64 * (i as f64));
                    rod(
                        s,
                        lift(center, t),
                        lift(center, t + 0.65f64),
                        radius,
                        (*m).box_,
                    );
                }
                i += 1;
            }
        }
        n = 0;
    }
    {
        let mut i: i32 = 1;
        while i <= n {
            {
                let t: f64 = low + (span * (i as f64)) / ((n as f64) + 1.0f64);
                if rect {
                    panel_box(
                        s,
                        box_,
                        (-w) + board,
                        w - board,
                        back + 0.5f64,
                        d - 1.75f64,
                        t,
                        t + board,
                        (*m).box_,
                    );
                } else {
                    shelf(s, f, t, t + board, 0.4f64, (*m).box_);
                }
            }
            i += 1;
        }
    }
    if strcmp(c.type_, c"wall-microwave".as_ptr().cast_mut()) == 0
        && (option(c.props, c"microwave".as_ptr().cast_mut(), true) as i32) != 0
    {
        let bottom: f64 = z - 16.0f64;
        panel_box(s, box_, -w, w, -d, d + 3.0f64, bottom, z, (*m).steel);
        panel_box(
            s,
            box_,
            (-w) + 1.0f64,
            w - 5.0f64,
            d + 3.0f64,
            d + 3.5f64,
            bottom + 1.0f64,
            z - 1.0f64,
            2107179u32,
        );
        panel_box(
            s,
            box_,
            w - 4.0f64,
            w - 1.0f64,
            d + 3.0f64,
            d + 3.4f64,
            bottom + 1.0f64,
            z - 1.0f64,
            3752519u32,
        );
        rod(
            s,
            lift(cabinet_xy(c, w - 6.0f64, d + 4.0f64), bottom + 2.0f64),
            lift(cabinet_xy(c, w - 6.0f64, d + 4.0f64), z - 2.0f64),
            0.4f64,
            (*m).pull,
        );
    }
}

#[no_mangle]
pub unsafe extern "C" fn cabinet_model(s: *mut Scene, o: *mut Json, base: f64) {
    let c: Cabinet = cabinet((*s).plan, o);
    let room: i32 = (*s).room;
    if !(*s).faces.is_null() {
        (*s).room = room_at((*s).faces, c.center);
    }
    let mut m: Casework = Casework {
        s: s,
        c: c,
        base: base,
        box_: finish0(s, o, c"box".as_ptr().cast_mut(), 15263711u32),
        door: finish0(s, o, c"door".as_ptr().cast_mut(), 14935262u32),
        pull: finish0(s, o, c"hardware".as_ptr().cast_mut(), 10989490u32),
        glass: finish0(s, o, c"glass".as_ptr().cast_mut(), 12179679u32),
        steel: finish0(s, o, c"appliance".as_ptr().cast_mut(), 11055030u32),
    };
    carcass(&raw mut m);
    let mut n: i32 = 0;
    let faces: *mut CabinetFace = all_cabinet_faces((*s).plan, c, &raw mut n);
    {
        let mut i: i32 = 0;
        while i < n {
            front(&raw mut m, *faces.offset(i as isize));
            i += 1;
        }
    }
    free(faces as *mut c_void);
    let mut basins: [Basin; 2] = [zeroed::<Basin>(); 2];
    n = cabinet_basins(c, &raw mut basins as *mut Basin);
    {
        let mut i: i32 = 0;
        while i < n {
            basin(
                &raw mut m,
                *(&raw mut basins as *mut Basin).offset(i as isize),
            );
            i += 1;
        }
    }
    (*s).room = room;
}

unsafe fn floor_base(s: *mut Scene, pt0: V) -> f64 {
    let mut z: f64 = 0.0f64;
    if !(*s).faces.is_null() {
        (*s).room = room_at((*s).faces, pt0);
        ceiling_at((*s).lib, (*s).plan, (*s).level, (*s).faces, pt0, &raw mut z);
    }
    return num((*s).level, c"elevation".as_ptr().cast_mut()) + z;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TopCaps {
    pub emit: *mut c_void,
    pub user: *mut c_void,
}
unsafe extern "C" fn stone_cap(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let caps: *mut TopCaps = data as *mut TopCaps;
    if a.y == b.y && a.y == c.y {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>((*caps).emit)(
            (*caps).user,
            a,
            b,
            c,
            rgb,
        );
    }
}

unsafe fn offset_edge(ring: *mut Json, distance: f64) -> *mut Json {
    let n: i32 = count(ring);
    if n < 3 || n > 2048 {
        return null_mut::<Json>();
    }
    let q: *mut V = (resize(
        null_mut::<c_void>(),
        (size_of::<V>() * (n as usize) * (2u64 as usize)),
    ) as *mut V);
    let in_: *mut V = q.offset(n as isize);
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            (*q.offset(i as isize)) = xy(at(ring, i));
            i += 1;
        }
    }
    let mut result: *mut Json = null_mut::<Json>();
    if offset_ring(q, n, distance, in_) {
        result = node(ARRAY);
        {
            let mut i: i32 = 0;
            while i < n {
                push(result, point(*in_.offset(i as isize)));
                i += 1;
            }
        }
    }
    free(q as *mut c_void);
    return result;
}

unsafe fn molded_edge(
    s: *mut Scene,
    edge: *mut Json,
    cap: *mut Json,
    height: f64,
    lo: f64,
    hi: f64,
    bands: i32,
    rgb: u32,
    hole: bool,
) {
    let reverse: bool = (((polygon_signed_area(edge) < 0.0f64) as i32) != (hole as i32));
    {
        let mut i: i32 = 0;
        while i < count(edge) {
            {
                let j: i32 = (i + 1) % count(edge);
                let a: V = xy(at(edge, if (reverse as i32) != 0 { j } else { i }));
                let b: V = xy(at(edge, if (reverse as i32) != 0 { i } else { j }));
                let da: V = sub(xy(at(cap, if (reverse as i32) != 0 { j } else { i })), a);
                let db: V = sub(xy(at(cap, if (reverse as i32) != 0 { i } else { j })), b);
                let mut last0: V3 = lift(add(a, da), lo);
                let mut last1: V3 = lift(add(b, db), lo);
                {
                    let mut k: i32 = 1;
                    while k <= bands * 2 + 1 {
                        {
                            let upper: bool = k > bands;
                            let theta: f64 = (((if (upper as i32) != 0 {
                                (k - bands - 1)
                            } else {
                                (bands - k)
                            }) as f64)
                                * 3.141592653589793f64)
                                / ((2 * bands) as f64);
                            let x: f64 = 1.0f64 - cos(theta);
                            let y: f64 = height * (1.0f64 - sin(theta));
                            let a0: V3 = lift(
                                add(a, mul(da, x)),
                                if (upper as i32) != 0 {
                                    (hi - y)
                                } else {
                                    (lo + y)
                                },
                            );
                            let b0: V3 = lift(
                                add(b, mul(db, x)),
                                if (upper as i32) != 0 {
                                    (hi - y)
                                } else {
                                    (lo + y)
                                },
                            );
                            model_quad(s, a0, last0, last1, b0, rgb);
                            last0 = a0;
                            last1 = b0;
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

// The space between two rounded bowls can be less than the plan picking tolerance.

unsafe fn inside_cap(ring: *mut Json, q: V) -> bool {
    let mut hit: bool = false;
    {
        let mut i: i32 = 0;
        while i < count(ring) {
            {
                let a: V = xy(at(ring, i));
                let b: V = xy(at(ring, (i + 1) % count(ring)));
                if (((a.y > q.y) as i32) != ((b.y > q.y) as i32)
                    && q.x < a.x + ((q.y - a.y) * (b.x - a.x)) / (b.y - a.y))
                {
                    hit = !hit;
                }
            }
            i += 1;
        }
    }
    return hit;
}

unsafe fn detailed_stone(s: *mut Scene, t: *mut Counter, lo: f64, hi: f64, rgb: u32) -> bool {
    let round0: bool = strcmp((*t).edge, c"bullnose".as_ptr().cast_mut()) == 0;
    let bevel: bool = strcmp((*t).edge, c"bevel".as_ptr().cast_mut()) == 0;
    let bands: i32 = if (round0 as i32) != 0 {
        5
    } else {
        (if (bevel as i32) != 0 {
            1
        } else {
            (if strcmp((*t).edge, c"eased".as_ptr().cast_mut()) == 0 {
                2
            } else {
                0
            })
        })
    };
    let radius: f64 = if (round0 as i32) != 0 {
        ((*t).thickness * 0.5f64 - 0.005f64)
    } else {
        (if (bevel as i32) != 0 {
            fmin((*t).thickness / 3.0f64, 0.375f64)
        } else {
            fmin((*t).thickness * 0.25f64, 0.1875f64)
        })
    };
    if bands == 0 || radius < 0.001f64 {
        return false;
    }
    let cap: *mut Json = offset_edge((*t).outline, radius);
    if cap.is_null() {
        return false;
    }
    let cuts: *mut Json = node(ARRAY);
    let mut ok: bool = true;
    let mut vertices: i32 = count(cap);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count((*t).holes) {
            {
                let hole: *mut Json = at((*t).holes, i);
                vertices += count(hole);
                if vertices > 2048 {
                    ok = false;
                    break 'cycle1;
                }
                let cut: *mut Json = offset_edge(hole, -radius);
                if cut.is_null() {
                    ok = false;
                    break 'cycle1;
                }
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(cut) {
                        {
                            let q: V = xy(at(cut, k));
                            if !inside_cap(cap, q) {
                                ok = false;
                                break 'cycle2;
                            }
                            {
                                let mut j: i32 = 0;
                                'cycle3: while j < count(cuts) {
                                    if inside_cap(at(cuts, j), q) {
                                        ok = false;
                                        break 'cycle3;
                                    }
                                    j += 1;
                                }
                            }
                            if !ok {
                                break 'cycle2;
                            }
                        }
                        k += 1;
                    }
                }
                push(cuts, cut);
                if !ok {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    if ok {
        let mut caps: TopCaps = TopCaps {
            emit: (*s).triangle,
            user: (*s).user,
        };
        let previous: bool = (*s).section_solid;
        (*s).triangle = stone_cap as *mut c_void;
        (*s).user = &raw mut caps as *mut c_void;
        solid_loop(s, cap, lo, hi, rgb, cuts);
        (*s).triangle = caps.emit;
        (*s).user = caps.user;
        (*s).section_solid = true;
        molded_edge(s, (*t).outline, cap, radius, lo, hi, bands, rgb, false);
        {
            let mut i: i32 = 0;
            while i < count(cuts) {
                molded_edge(
                    s,
                    at((*t).holes, i),
                    at(cuts, i),
                    radius,
                    lo,
                    hi,
                    bands,
                    rgb,
                    true,
                );
                i += 1;
            }
        }
        (*s).section_solid = previous;
    }
    drop(cuts);
    drop(cap);
    return ok;
}

unsafe fn stone(s: *mut Scene, t: *mut Counter, base: f64, rgb: u32) {
    let n: i32 = count((*t).outline);
    let lo: f64 = base + (*t).bottom;
    let hi: f64 = lo + (*t).thickness;
    if !detailed_stone(s, t, lo, hi, rgb) {
        solid_loop(s, (*t).outline, lo, hi, rgb, (*t).holes);
    }
    {
        let mut j: i32 = 0;
        'cycle1: while !(*t).waterfall.is_null() && j < n {
            {
                if !(*(*t).waterfall.offset(j as isize)) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let x: V = xy(at((*t).outline, j));
                let y: V = xy(at((*t).outline, (j + 1) % n));
                let d: V = mul(
                    perp(unit(sub(y, x))),
                    ((*t).thickness
                        * ((if polygon_signed_area((*t).outline) < 0.0f64 {
                            (-1i32)
                        } else {
                            1
                        }) as f64)),
                );
                let mut side: [V; 4] = [x, y, add(y, d), add(x, d)];
                model_block(s, &raw mut side as *mut V, base, lo, rgb);
            }
            j += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct StonePiece {
    pub q: [V3; 32],
    pub n: i32,
    pub next_cell: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct SplitStone {
    pub top: *mut Counter,
    pub emit: *mut c_void,
    pub user: *mut c_void,
    pub stack: *mut StonePiece,
    pub count: i32,
    pub capacity: i32,
    pub finish: *mut u32,
}
unsafe fn emit_piece(split: *mut SplitStone, piece: *mut StonePiece, rgb: u32) {
    {
        let mut i: i32 = 1;
        while i + 1 < (*piece).n {
            {
                let a: V3 = *(&raw mut (*piece).q as *mut V3).offset(0isize);
                let b: V3 = *(&raw mut (*piece).q as *mut V3).offset(i as isize);
                let c: V3 = *(&raw mut (*piece).q as *mut V3).offset((i + 1) as isize);
                let n: V3 = normal3(
                    plus(b, times(a, -1i32 as f64)),
                    plus(c, times(a, -1i32 as f64)),
                );
                if dot3(n, n) > 1e-18f64 {
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                        (*split).emit,
                    )((*split).user, a, b, c, rgb);
                }
            }
            i += 1;
        }
    }
}

unsafe fn remainder_piece(s: *mut SplitStone, piece: *mut StonePiece, next: i32, rgb: u32) {
    if (*piece).n < 3 {
        return;
    }
    if next >= (*(*s).top).ncells || (*s).count >= 4096 {
        emit_piece(s, piece, rgb);
        return;
    }
    if (*s).count >= (*s).capacity {
        (*s).capacity = if (*s).capacity != 0 {
            (2 * (*s).capacity)
        } else {
            8
        };
        (*s).stack = (resize(
            (*s).stack as *mut c_void,
            (size_of::<StonePiece>() * ((*s).capacity as usize)),
        ) as *mut StonePiece);
    }
    (*piece).next_cell = next;
    (*(*s).stack.offset({
        let place = &raw mut (*s).count;
        let old = *place;
        *place += 1;
        old
    } as isize)) = *piece;
}

unsafe extern "C" fn split_stone_triangle(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    let split: *mut SplitStone = data as *mut SplitStone;
    let t: *mut Counter = (*split).top;
    let mut part: StonePiece = StonePiece {
        q: {
            let mut values = [zeroed::<V3>(); 32];
            values[0] = a;
            values[1] = b;
            values[2] = c;
            values
        },
        n: 3,
        ..zeroed()
    };
    'cycle1: loop {
        {
            {
                let mut i: i32 = part.next_cell;
                while i < (*t).ncells && part.n >= 3 {
                    {
                        let cell: *mut CounterCell = (*t).cells.offset(i as isize);
                        let mut outside: bool = false;
                        {
                            let mut j: i32 = 0;
                            'cycle3: while j < (*cell).n {
                                {
                                    let mut lo: f64 = f64::INFINITY;
                                    let mut hi: f64 = -(1e+300f64 as f32) as f64;
                                    let mut h: [f64; 32] = [0.0; 32];
                                    {
                                        let mut k: i32 = 0;
                                        while k < part.n {
                                            {
                                                let pt0: V3 = *(&raw mut part.q as *mut V3)
                                                    .offset(k as isize);
                                                (*(&raw mut h as *mut f64).offset(k as isize)) = dot(
                                                    v(pt0.x, pt0.z),
                                                    *(&raw mut (*cell).normal as *mut V)
                                                        .offset(j as isize),
                                                )
                                                    - (*(&raw mut (*cell).plane as *mut f64)
                                                        .offset(j as isize));
                                                lo = fmin(
                                                    lo,
                                                    *(&raw mut h as *mut f64).offset(k as isize),
                                                );
                                                hi = fmax(
                                                    hi,
                                                    *(&raw mut h as *mut f64).offset(k as isize),
                                                );
                                            }
                                            k += 1;
                                        }
                                    }
                                    if lo >= (-1e-07f64) {
                                        {
                                            j += 1;
                                            continue 'cycle3;
                                        }
                                    }
                                    if hi <= 1e-07f64 {
                                        outside = true;
                                        break 'cycle3;
                                    }
                                    if part.n > 16 {
                                        {
                                            let mut k: i32 = 2;
                                            while k < part.n {
                                                {
                                                    let mut tri0: StonePiece = StonePiece {
                                                        q: {
                                                            let mut values = [zeroed::<V3>(); 32];
                                                            values[0] = *(&raw mut part.q
                                                                as *mut V3)
                                                                .offset(0isize);
                                                            values[1] = *(&raw mut part.q
                                                                as *mut V3)
                                                                .offset((k - 1) as isize);
                                                            values[2] = *(&raw mut part.q
                                                                as *mut V3)
                                                                .offset(k as isize);
                                                            values
                                                        },
                                                        n: 3,
                                                        ..zeroed()
                                                    };
                                                    remainder_piece(split, &raw mut tri0, i, rgb);
                                                }
                                                k += 1;
                                            }
                                        }
                                        part.n = 0;
                                        break 'cycle3;
                                    }
                                    let mut inside0: StonePiece = zeroed::<StonePiece>();
                                    let mut rest: StonePiece = zeroed::<StonePiece>();
                                    {
                                        let mut k: i32 = 0;
                                        while k < part.n {
                                            {
                                                let m: i32 = (k + 1) % part.n;
                                                let x: V3 = *(&raw mut part.q as *mut V3)
                                                    .offset(k as isize);
                                                let y: V3 = *(&raw mut part.q as *mut V3)
                                                    .offset(m as isize);
                                                if (*(&raw mut h as *mut f64).offset(k as isize))
                                                    >= 0.0f64
                                                {
                                                    (*(&raw mut inside0.q as *mut V3).offset({
                                                        let place = &raw mut inside0.n;
                                                        let old = *place;
                                                        *place += 1;
                                                        old
                                                    }
                                                        as isize)) = x;
                                                }
                                                if ((*(&raw mut h as *mut f64).offset(k as isize))
                                                    <= 0.0f64)
                                                {
                                                    (*(&raw mut rest.q as *mut V3).offset({
                                                        let place = &raw mut rest.n;
                                                        let old = *place;
                                                        *place += 1;
                                                        old
                                                    }
                                                        as isize)) = x;
                                                }
                                                if (((*(&raw mut h as *mut f64)
                                                    .offset(k as isize))
                                                    > 0.0f64
                                                    && (*(&raw mut h as *mut f64)
                                                        .offset(m as isize))
                                                        < 0.0f64)
                                                    || ((*(&raw mut h as *mut f64)
                                                        .offset(k as isize))
                                                        < 0.0f64
                                                        && (*(&raw mut h as *mut f64)
                                                            .offset(m as isize))
                                                            > 0.0f64))
                                                {
                                                    let f: f64 = (*(&raw mut h as *mut f64)
                                                        .offset(k as isize))
                                                        / ((*(&raw mut h as *mut f64)
                                                            .offset(k as isize))
                                                            - (*(&raw mut h as *mut f64)
                                                                .offset(m as isize)));
                                                    let cross0: V3 =
                                                        plus(times(x, 1.0f64 - f), times(y, f));
                                                    (*(&raw mut inside0.q as *mut V3).offset({
                                                        let place = &raw mut inside0.n;
                                                        let old = *place;
                                                        *place += 1;
                                                        old
                                                    }
                                                        as isize)) = cross0;
                                                    (*(&raw mut rest.q as *mut V3).offset({
                                                        let place = &raw mut rest.n;
                                                        let old = *place;
                                                        *place += 1;
                                                        old
                                                    }
                                                        as isize)) = cross0;
                                                }
                                            }
                                            k += 1;
                                        }
                                    }
                                    remainder_piece(split, &raw mut rest, i + 1, rgb);
                                    part = inside0;
                                }
                                j += 1;
                            }
                        }
                        if !outside && part.n >= 3 {
                            emit_piece(split, &raw mut part, *(*split).finish.offset(i as isize));
                            part.n = 0;
                        }
                    }
                    i += 1;
                }
            }
            if part.n >= 3 {
                emit_piece(split, &raw mut part, rgb);
            }
            if (*split).count == 0 {
                break 'cycle1;
            }
            part = *(*split).stack.offset({
                let place = &raw mut (*split).count;
                *place -= 1;
                *place
            } as isize);
        }
        if false {
            break;
        }
    }
}

unsafe fn stone_model(s: *mut Scene, t: *mut Counter, base: f64, rgb: u32) {
    if (*s).book.is_null() || (*t).ncells < 2 {
        stone(s, t, base, rgb);
        return;
    }
    let mut split: SplitStone = SplitStone {
        top: t,
        emit: (*s).triangle,
        user: (*s).user,
        ..zeroed()
    };
    split.finish = (resize(
        null_mut::<c_void>(),
        (size_of::<u32>() * ((*t).ncells as usize)),
    ) as *mut u32);
    {
        let mut i: i32 = 0;
        while i < (*t).ncells {
            (*split.finish.offset(i as isize)) = surface_finish(
                s,
                (*(*t).cells.offset(i as isize)).owner,
                c"countertop-run".as_ptr().cast_mut(),
                (*t).material,
                14276043u32,
            );
            i += 1;
        }
    }
    (*s).triangle = split_stone_triangle as *mut c_void;
    (*s).user = &raw mut split as *mut c_void;
    stone(s, t, base, rgb);
    (*s).triangle = split.emit;
    (*s).user = split.user;
    free(split.finish as *mut c_void);
    free(split.stack as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn kitchen_model(s: *mut Scene, level: *mut Json) {
    let mut k: Kitchen = counter_runs((*s).plan, level);
    let room: i32 = (*s).room;
    {
        let mut i: i32 = 0;
        'cycle1: while i < k.n {
            {
                let t: *mut Counter = k.tops.offset(i as isize);
                if !object_visible((*s).plan, (*t).owner, c"cabinets".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let run: bool = (cabinet_type((*t).owner) != (null_mut::<c_void>() as *mut Json));
                let base: f64 = floor_base(
                    s,
                    if (run as i32) != 0 {
                        xy((*t).owner)
                    } else {
                        xy(at((*t).outline, 0))
                    },
                );
                let rgb: u32 = surface_finish(
                    s,
                    (*t).owner,
                    if (run as i32) != 0 {
                        c"countertop-run".as_ptr().cast_mut()
                    } else {
                        c"countertop".as_ptr().cast_mut()
                    },
                    (*t).material,
                    14276043u32,
                );
                stone_model(s, t, base, rgb);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < k.ns {
            {
                let t: Splash = *k.splash.offset(i as isize);
                if !object_visible((*s).plan, t.owner, c"cabinets".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let d: V = mul(t.n, (-t.thickness) * 0.5f64);
                let a: V = add(t.a, d);
                let b: V = add(t.b, d);
                let base: f64 = floor_base(s, mul(add(a, b), 0.5f64));
                let rgb: u32 = surface_finish(
                    s,
                    t.owner,
                    if !cabinet_type(t.owner).is_null() {
                        c"backsplash-run".as_ptr().cast_mut()
                    } else {
                        c"backsplash".as_ptr().cast_mut()
                    },
                    t.material,
                    14605264u32,
                );
                bar_model(s, a, b, t.thickness, base + t.bottom, base + t.top, rgb);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < k.nf {
            {
                let f: *mut Filler = k.fill.offset(i as isize);
                if !object_visible((*s).plan, (*f).owner, c"cabinets".as_ptr().cast_mut(), true) {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let c: Cabinet = cabinet((*s).plan, (*f).owner);
                let z: f64 = floor_base(s, xy((*f).owner)) + c.z;
                let mut m: Casework = Casework {
                    s: s,
                    c: c,
                    base: z,
                    box_: finish0(s, c.owner, c"box".as_ptr().cast_mut(), 12697789u32),
                    door: finish0(s, c.owner, c"door".as_ptr().cast_mut(), 15987439u32),
                    ..zeroed()
                };
                let panel: Panel = Panel {
                    a: *(&raw mut (*f).pts as *mut V).offset(3isize),
                    u: c.u,
                    n: c.d,
                    width: (*f).width,
                    lo: z,
                    hi: z + c.height,
                };
                let toe: f64 = fmin((*f).depth, c.recess + 0.75f64);
                let w: f64 = (*f).width;
                panel_box(
                    s,
                    panel,
                    0.0f64,
                    w,
                    -0.75f64,
                    0.0f64,
                    z + c.toe,
                    z + c.height,
                    m.door,
                );
                if c.toe > 0.0f64 {
                    panel_box(
                        s,
                        panel,
                        0.0f64,
                        w,
                        -fmin(toe + 0.75f64, (*f).depth),
                        -toe,
                        z,
                        z + c.toe,
                        m.box_,
                    );
                }
                if c.wall {
                    panel_box(
                        s,
                        panel,
                        0.0f64,
                        w,
                        (-(*f).depth) + 0.5f64,
                        -0.75f64,
                        z,
                        z + 0.75f64,
                        m.box_,
                    );
                }
                cabinet_trim(
                    &raw mut m,
                    panel,
                    zeroed::<CabinetEnds>(),
                    -(*f).depth,
                    0.0f64,
                    -toe,
                    0.0f64,
                    w,
                );
            }
            i += 1;
        }
    }
    (*s).room = room;
    free_kitchen(&raw mut k);
}
