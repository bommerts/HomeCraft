use crate::*;
static mut up: V3 = unsafe {
    V3 {
        x: 0.0f64,
        y: 1.0f64,
        z: 0.0f64,
    }
};
unsafe fn here3(p: V, y: f64) -> V3 {
    return V3 {
        x: p.x,
        y: y,
        z: p.y,
    };
}

unsafe fn flat(p: V3) -> V {
    return v(p.x, p.z);
}

unsafe fn interpolate(a: V, b: V, t: f64) -> V {
    return add(a, mul(sub(b, a), t));
}

unsafe fn position2(u: V, n: V, s: f64, t: f64) -> V {
    return add(mul(u, s), mul(n, t));
}

unsafe extern "C" fn compare_frame_d(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn sort_offsets(v0: *mut f64, n: i32) -> i32 {
    qsort(
        v0 as *mut c_void,
        n as usize,
        size_of::<f64>(),
        compare_frame_d as *mut c_void,
    );
    let mut k: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if k == 0 || (*v0.offset(i as isize)) - (*v0.offset((k - 1) as isize)) > 0.01f64 {
                (*v0.offset({
                    let place = &raw mut k;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *v0.offset(i as isize);
            }
            i += 1;
        }
    }
    return k;
}

unsafe fn board(
    level: *mut Json,
    parent: *mut Json,
    group: i32,
    role: *mut i8,
    size: *mut Lumber,
    a: V,
    b: V,
    za: f64,
    zb: f64,
) -> Timber {
    let delta: V = sub(b, a);
    let u: V = unit(delta);
    let rise: f64 = zb - za;
    let normal: V3 = normalized(V3 {
        x: (-u.x) * rise,
        y: length(delta),
        z: (-u.y) * rise,
    });
    return Timber {
        a: here3(a, za),
        b: here3(b, zb),
        axis: normal,
        width: (*size).width,
        depth: (*size).depth,
        level: level,
        parent: parent,
        role: role,
        size: (*size).size,
        group: group,
        plumb: fabs(rise) > 0.05f64,
        ..zeroed()
    };
}

unsafe fn structural_fill(layer: *mut Json) -> bool {
    let mat: *mut i8 = text(layer, c"material".as_ptr().cast_mut());
    return !strstr(mat, c"concrete".as_ptr().cast_mut()).is_null()
        || !strstr(mat, c"cmu".as_ptr().cast_mut()).is_null()
        || !strstr(mat, c"brick".as_ptr().cast_mut()).is_null()
        || !strstr(mat, c"block".as_ptr().cast_mut()).is_null()
        || !strstr(mat, c"glass".as_ptr().cast_mut()).is_null()
        || !strstr(mat, c"stone".as_ptr().cast_mut()).is_null()
        || !strstr(mat, c"masonry".as_ptr().cast_mut()).is_null();
}

#[no_mangle]
pub unsafe extern "C" fn framed_wall(p: *mut Json, w: *mut Json) -> bool {
    if (w.is_null()
        || num(w, c"thickness".as_ptr().cast_mut()) < 2.5f64
        || ((*text(w, c"kind".as_ptr().cast_mut()) as i32) != 0
            && !is(w, c"kind".as_ptr().cast_mut(), c"wall".as_ptr().cast_mut())
            && !is(w, c"kind".as_ptr().cast_mut(), c"half".as_ptr().cast_mut())))
    {
        return false;
    }
    let type_: *mut Json = find_id(
        get(p, c"wallTypes".as_ptr().cast_mut()),
        text(w, c"typeId".as_ptr().cast_mut()),
    );
    if type_.is_null() {
        return !is(
            w,
            c"typeId".as_ptr().cast_mut(),
            c"glass-wall".as_ptr().cast_mut(),
        );
    }
    if (is(
        type_,
        c"use".as_ptr().cast_mut(),
        c"foundation".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            type_,
            c"use".as_ptr().cast_mut(),
            c"railing".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(layers) {
            if is(
                at(layers, i),
                c"role".as_ptr().cast_mut(),
                c"framing".as_ptr().cast_mut(),
            ) {
                return true;
            }
            i += 1;
        }
    }
    let main0: *mut Json = at(
        layers,
        clamp(
            num(type_, c"main".as_ptr().cast_mut()),
            0.0f64,
            (count(layers) - 1) as f64,
        ) as i32,
    );
    return !main0.is_null() && !structural_fill(main0);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Strip {
    pub w: *mut Json,
    pub level: *mut Json,
    pub a: V,
    pub u: V,
    pub n: V,
    pub length: f64,
    pub offset: f64,
    pub spacing: f64,
    pub base: f64,
    pub exterior: bool,
    pub size: *mut Lumber,
    pub top: Profiles,
}
unsafe fn wall_strip(p: *mut Json, level: *mut Json, w: *mut Json, exterior: bool) -> Strip {
    let s: *mut Json = settings(p);
    let type_: *mut Json = find_id(
        get(p, c"wallTypes".as_ptr().cast_mut()),
        text(w, c"typeId".as_ptr().cast_mut()),
    );
    let layers: *mut Json = get(type_, c"layers".as_ptr().cast_mut());
    let mut size: *mut i8 = text(
        s,
        if (exterior as i32) != 0 {
            c"exteriorStudSize".as_ptr().cast_mut()
        } else {
            c"interiorStudSize".as_ptr().cast_mut()
        },
    );
    if (*size) == 0 || strcmp(size, c"auto".as_ptr().cast_mut()) == 0 {
        size = if num(w, c"thickness".as_ptr().cast_mut()) >= 5.99999f64 {
            c"2x6".as_ptr().cast_mut()
        } else {
            c"2x4".as_ptr().cast_mut()
        };
    }
    let u: V = unit(vec(w));
    let mut offset: f64 = 0.0f64;
    let mut spacing: f64 = number(s, c"studSpacing".as_ptr().cast_mut(), 16.0f64);
    if count(layers) != 0 {
        let mut k: i32 = clamp(
            num(type_, c"main".as_ptr().cast_mut()),
            0.0f64,
            (count(layers) - 1) as f64,
        ) as i32;
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(layers) {
                if is(
                    at(layers, i),
                    c"role".as_ptr().cast_mut(),
                    c"framing".as_ptr().cast_mut(),
                ) {
                    k = i;
                    break 'cycle1;
                }
                i += 1;
            }
        }
        let main0: *mut Json = at(layers, k);
        let mut diff: f64 = 0.0f64;
        let th: f64 = num(main0, c"thickness".as_ptr().cast_mut());
        {
            let mut j: i32 = 0;
            while j < count(layers) {
                if j != k {
                    diff += (((if j < k { (-1i32) } else { 1 }) as f64)
                        * num(at(layers, j), c"thickness".as_ptr().cast_mut()));
                }
                j += 1;
            }
        }
        offset = diff
            * 0.5f64
            * ((if (flag(w, c"reverseLayers".as_ptr().cast_mut()) as i32) != 0 {
                (-1i32)
            } else {
                1
            }) as f64);
        size = text(main0, c"stud".as_ptr().cast_mut());
        if (*size) == 0
            || !(strcmp((*lumber(size)).size, size) == 0)
            || (*size.offset(0isize) as i32) == 73
        {
            size = if th >= 5.0f64 {
                c"2x6".as_ptr().cast_mut()
            } else {
                (if th >= 3.0f64 {
                    c"2x4".as_ptr().cast_mut()
                } else {
                    c"2x3".as_ptr().cast_mut()
                })
            };
        }
        if num(main0, c"spacing".as_ptr().cast_mut()) >= 4.0f64 {
            spacing = num(main0, c"spacing".as_ptr().cast_mut());
        }
    }
    return Strip {
        w: w,
        level: level,
        a: pt(w, c"a".as_ptr().cast_mut()),
        u: u,
        n: perp(u),
        length: length(vec(w)),
        offset: offset,
        spacing: clamp(spacing, 4.0f64, 96.0f64),
        base: num(level, c"elevation".as_ptr().cast_mut()),
        exterior: exterior,
        size: lumber(size),
        ..zeroed()
    };
}

unsafe fn strip_at(strip: Strip, x: f64, off: f64) -> V {
    return add(
        add(strip.a, mul(strip.u, x)),
        mul(strip.n, strip.offset + off),
    );
}

const BUTT_END: i32 = 0;
const LONG_END: i32 = 1;
const INLINE_END: i32 = 2;
const TEE_END: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
struct Joint {
    pub x: f64,
    pub stem: f64,
    pub type_: i32,
}
unsafe fn joint_at(all: *mut Strip, count0: i32, mine: i32, x: f64, sign: i32) -> Joint {
    let own: Strip = *all.offset(mine as isize);
    let p: V = add(own.a, mul(own.u, x));
    let mut stem: f64 = 0.0f64;
    let mut longest: f64 = x;
    let mut nearest: f64 = x;
    let mut continuation: bool = x > 0.01f64 && x < own.length - 0.01f64;
    let mut through: bool = true;
    let mut arms: [V; 32] = [zeroed::<V>(); 32];
    let mut count_arms: i32 = 0;
    {
        let mut j: i32 = 0;
        'cycle1: while j < count0 {
            {
                if j == mine {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let other: Strip = *all.offset(j as isize);
                let delta: V = sub(p, other.a);
                let along0: f64 = dot(delta, other.u);
                if fabs(dot(delta, other.n)) > 0.05f64
                    || along0 < (-0.05f64)
                    || along0 > other.length + 0.05f64
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if fabs(dot(own.u, other.u)) > 0.998f64 {
                    let dir: V = (if along0 < other.length / 2.0f64 {
                        other.u
                    } else {
                        mul(other.u, -1i32 as f64)
                    });
                    if (dot(own.u, dir) * (sign as f64) < (-0.998f64)) {
                        continuation = true;
                    }
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                stem = fmax(stem, (*other.size).depth * 0.5f64);
                let outward: V = (if along0 < other.length * 0.5f64 {
                    other.u
                } else {
                    mul(other.u, -1i32 as f64)
                });
                {
                    let mut k: i32 = 0;
                    while (k < count_arms && (through as i32) != 0) {
                        if (dot(outward, *(&raw mut arms as *mut V).offset(k as isize))
                            < (-0.998f64))
                        {
                            through = false;
                        }
                        k += 1;
                    }
                }
                if (count_arms < ((size_of::<[V; 32]>() / size_of::<V>()) as i32)) {
                    (*(&raw mut arms as *mut V).offset({
                        let place = &raw mut count_arms;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = outward;
                }
                let dx: f64 = fabs(other.u.x) - fabs(own.u.x);
                if (along0 > 0.05f64 && along0 < other.length - 0.05f64)
                    || dx > 1e-06f64
                    || (fabs(dx) < 1e-06f64 && strcmp(id(own.w), id(other.w)) > 0)
                {
                    through = false;
                }
                let den: f64 = dot(other.n, own.u);
                if fabs(den) < 1e-08f64 {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let center: f64 = dot(
                    sub(
                        strip_at(other, 0.0f64, 0.0f64),
                        strip_at(own, 0.0f64, 0.0f64),
                    ),
                    other.n,
                ) / den;
                let reach: f64 = ((*other.size).depth * 0.5f64) / fabs(den);
                let a: f64 = center - (sign as f64) * reach;
                let b: f64 = center + (sign as f64) * reach;
                if ((sign as f64) * (x - a) > 0.0f64
                    && fabs(x - a) < ((*own.size).depth + (*other.size).depth) * 4.0f64)
                {
                    longest = if sign == 1 {
                        fmin(a, longest)
                    } else {
                        fmax(a, longest)
                    };
                }
                if ((sign as f64) * (b - x) > 0.0f64
                    && fabs(x - b) < ((*own.size).depth + (*other.size).depth) * 4.0f64)
                {
                    nearest = if sign == 1 {
                        fmax(b, nearest)
                    } else {
                        fmin(b, nearest)
                    };
                }
            }
            j += 1;
        }
    }
    if continuation {
        return Joint {
            x: x,
            stem: stem,
            type_: if stem > 0.0f64 { TEE_END } else { INLINE_END },
        };
    }
    if (through as i32) != 0 && stem > 0.0f64 {
        return Joint {
            x: longest,
            stem: stem,
            type_: LONG_END,
        };
    }
    return Joint {
        x: nearest,
        stem: stem,
        type_: BUTT_END,
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Rough {
    pub o: *mut Json,
    pub a: f64,
    pub b: f64,
    pub lo: f64,
    pub hi: f64,
    pub sill: f64,
    pub head: f64,
    pub kings: i32,
    pub jacks: i32,
    pub door: bool,
}
unsafe extern "C" fn rough_order(a: *mut c_void, b: *mut c_void) -> i32 {
    return compare_frame_d(
        &raw mut (*(a as *mut Rough)).a as *mut c_void,
        &raw mut (*(b as *mut Rough)).a as *mut c_void,
    );
}

unsafe fn rough_frame(o: *mut Json, base: f64) -> Rough {
    let door: bool = ((is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()) as i32)
        != 0
        || ((is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"opening".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && num(o, c"sill".as_ptr().cast_mut()) < 1.0f64));
    let side: f64 = clamp(
        number(
            o,
            c"roSide".as_ptr().cast_mut(),
            if (door as i32) != 0 { 1.0f64 } else { 0.5f64 },
        ),
        0.0f64,
        12.0f64,
    );
    let width: f64 = num(o, c"width".as_ptr().cast_mut());
    let jacks: i32 = clamp(
        round(number(
            o,
            c"trimmers".as_ptr().cast_mut(),
            (if width > 72.0f64 { 2 } else { 1 }) as f64,
        )),
        0.0f64,
        4.0f64,
    ) as i32;
    let a: f64 = num(o, c"offset".as_ptr().cast_mut()) - width * 0.5f64 - side;
    let b: f64 = num(o, c"offset".as_ptr().cast_mut()) + width * 0.5f64 + side;
    return Rough {
        o: o,
        a: a,
        b: b,
        lo: a - 1.5f64 * (jacks as f64),
        hi: b + 1.5f64 * (jacks as f64),
        sill: (base + num(o, c"sill".as_ptr().cast_mut()))
            - (if (door as i32) != 0 {
                0.0f64
            } else {
                clamp(
                    number(o, c"roBottom".as_ptr().cast_mut(), 0.5f64),
                    0.0f64,
                    12.0f64,
                )
            }),
        head: base
            + num(o, c"sill".as_ptr().cast_mut())
            + num(o, c"height".as_ptr().cast_mut())
            + clamp(
                number(o, c"roTop".as_ptr().cast_mut(), side),
                0.0f64,
                12.0f64,
            ),
        kings: clamp(
            round(number(o, c"kings".as_ptr().cast_mut(), 1.0f64)),
            0.0f64,
            4.0f64,
        ) as i32,
        jacks: jacks,
        door: door,
    };
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PanelFrame {
    pub f: *mut HouseFrame,
    pub strip: Strip,
    pub start: f64,
    pub end: f64,
    pub bottom: f64,
    pub top_depth: f64,
    pub taken: *mut f64,
    pub count: i32,
    pub cap: i32,
    pub rough: *mut Rough,
    pub openings: i32,
}
unsafe fn strip_top(st: Strip, x: f64) -> f64 {
    let q: f64 = clamp(x, 0.0f64, st.length);
    return st.base + top_at(st.w, st.top, q, q);
}

unsafe fn plate_low(pf: *mut PanelFrame, x: f64) -> f64 {
    let st: Strip = (*pf).strip;
    let slope: f64 = strip_top(st, x + 0.5f64) - strip_top(st, x - 0.5f64);
    return strip_top(st, x) - (*pf).top_depth * hypot(1.0f64, slope);
}

unsafe fn stud_top(pf: *mut PanelFrame, x: f64) -> f64 {
    return fmin(plate_low(pf, x - 0.75f64), plate_low(pf, x + 0.75f64));
}

unsafe fn vertical_stud(
    pf: *mut PanelFrame,
    role: *mut i8,
    x: f64,
    z0: f64,
    z1: f64,
    occupy: bool,
) {
    let st: Strip = (*pf).strip;
    if z1 - z0 < 1.0f64 || x < (*pf).start + 0.74f64 || x > (*pf).end - 0.74f64 {
        return;
    }
    if occupy {
        {
            let mut j: i32 = 0;
            while j < (*pf).count {
                if (fabs((*(*pf).taken.offset(j as isize)) - x) < 1.49f64) {
                    return;
                }
                j += 1;
            }
        }
        if (*pf).count >= (*pf).cap {
            (*(*pf).f).limited = true;
            return;
        }
        (*(*pf).taken.offset({
            let place = &raw mut (*pf).count;
            let old = *place;
            *place += 1;
            old
        } as isize)) = x;
    }
    let pos: V = strip_at(st, x, 0.0f64);
    let mut m: Timber = board(st.level, st.w, FRAME_WALL, role, st.size, pos, pos, z0, z1);
    m.axis = here3(st.n, 0.0f64);
    m.width = 1.5f64;
    m.plumb = false;
    m.precut = num(st.w, c"height".as_ptr().cast_mut());
    frame_add((*pf).f, m);
}

unsafe fn horizontal_plate(
    pf: *mut PanelFrame,
    role: *mut i8,
    a: f64,
    b: f64,
    top: f64,
    depth: f64,
) {
    if b - a < 0.5f64 || depth < 0.25f64 {
        return;
    }
    let st: Strip = (*pf).strip;
    let x: V = strip_at(st, a, 0.0f64);
    let y: V = strip_at(st, b, 0.0f64);
    let mut m: Timber = board(
        st.level,
        st.w,
        FRAME_WALL,
        role,
        st.size,
        x,
        y,
        top - depth * 0.5f64,
        top - depth * 0.5f64,
    );
    m.width = (*st.size).depth;
    m.depth = depth;
    frame_add((*pf).f, m);
}

unsafe fn opening_covers(pf: *mut PanelFrame, x: f64, padding: f64) -> bool {
    {
        let mut j: i32 = 0;
        while j < (*pf).openings {
            if (x > (*(*pf).rough.offset(j as isize)).lo - padding
                && x < (*(*pf).rough.offset(j as isize)).hi + padding)
            {
                return true;
            }
            j += 1;
        }
    }
    return false;
}

unsafe fn end_pack(pf: *mut PanelFrame, joint: Joint, sign: i32, s: *mut Json) {
    if joint.type_ == INLINE_END {
        return;
    }
    let mut n: i32 = 1;
    let mut start: f64 = 0.75f64;
    if joint.type_ == LONG_END
        && !is(
            s,
            c"wallCorners".as_ptr().cast_mut(),
            c"reduced".as_ptr().cast_mut(),
        )
    {
        n = 2;
    }
    if joint.type_ == TEE_END {
        if is(
            s,
            c"wallIntersections".as_ptr().cast_mut(),
            c"reduced".as_ptr().cast_mut(),
        ) {
            return;
        }
        start += joint.stem;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let x: f64 = joint.x + (sign as f64) * (start + (i as f64) * 1.5f64);
                vertical_stud(
                    pf,
                    if joint.type_ == BUTT_END {
                        c"end-stud".as_ptr().cast_mut()
                    } else {
                        c"corner-stud".as_ptr().cast_mut()
                    },
                    x,
                    (*pf).bottom,
                    stud_top(pf, x),
                    true,
                );
            }
            i += 1;
        }
    }
}

unsafe fn opening_frame(pf: *mut PanelFrame, r: Rough, p: *mut Json) {
    let st: Strip = (*pf).strip;
    let limit: f64 = fmin(stud_top(pf, r.lo), stud_top(pf, r.hi));
    let head: f64 = fmin(limit, r.head);
    let stock: *mut Lumber = if (*text(r.o, c"headerSize".as_ptr().cast_mut()) as i32) != 0 {
        lumber(text(r.o, c"headerSize".as_ptr().cast_mut()))
    } else {
        header_stock(p, num(r.o, c"width".as_ptr().cast_mut()))
    };
    let room: f64 = limit - head;
    let depth: f64 = if room <= (*stock).depth + 1.5f64 {
        room
    } else {
        (*stock).depth
    };
    let plies: i32 = clamp(
        round(number(
            settings(p),
            c"headerPlies".as_ptr().cast_mut(),
            2.0f64,
        )),
        1.0f64,
        fmin(4.0f64, floor((*st.size).depth / 1.5f64 + 1e-05f64)),
    ) as i32;
    if depth >= 0.5f64 {
        {
            let mut j: i32 = 0;
            while j < plies {
                {
                    let off: f64 = if plies == 1 {
                        0.0f64
                    } else {
                        (((*st.size).depth - 1.5f64)
                            * ((j as f64) / ((plies as f64) - 1.0f64) - 0.5f64))
                    };
                    let mut m: Timber = board(
                        st.level,
                        st.w,
                        FRAME_WALL,
                        c"header".as_ptr().cast_mut(),
                        stock,
                        strip_at(st, r.lo, off),
                        strip_at(st, r.hi, off),
                        head + depth * 0.5f64,
                        head + depth * 0.5f64,
                    );
                    m.width = 1.5f64;
                    m.depth = depth;
                    m.plies = plies;
                    if j == 0 {
                        snprintf(
                            &raw mut m.label as *mut i8,
                            size_of::<[i8; 80]>(),
                            c"%d-%s HDR".as_ptr().cast_mut(),
                            plies,
                            (*stock).size,
                        );
                    }
                    frame_add((*pf).f, m);
                }
                j += 1;
            }
        }
    }
    let sill: bool = !r.door && r.sill - (*pf).bottom > 1.5f64;
    if sill {
        horizontal_plate(
            pf,
            c"rough-sill".as_ptr().cast_mut(),
            r.a,
            r.b,
            r.sill,
            1.5f64,
        );
    }
    let x0: f64 = (*pf).start
        + fmax(1.0f64, ceil(((r.lo - (*pf).start) + 0.74f64) / st.spacing)) * st.spacing;
    {
        let mut x: f64 = x0;
        'cycle2: while x <= r.hi - 0.74f64 && x < (*pf).end - 0.75f64 && !(*(*pf).f).limited {
            {
                if x + st.spacing <= x {
                    (*(*pf).f).limited = true;
                    break 'cycle2;
                }
                let top: f64 = stud_top(pf, x);
                if top - head - depth >= 1.5f64 {
                    vertical_stud(
                        pf,
                        c"cripple".as_ptr().cast_mut(),
                        x,
                        head + depth,
                        top,
                        false,
                    );
                }
                if ((sill as i32) != 0
                    && x > r.a + 2.24f64
                    && x < r.b - 2.24f64
                    && r.sill - (*pf).bottom >= 3.0f64)
                {
                    vertical_stud(
                        pf,
                        c"cripple".as_ptr().cast_mut(),
                        x,
                        (*pf).bottom,
                        r.sill - 1.5f64,
                        false,
                    );
                }
            }
            x += st.spacing;
        }
    }
    if (sill as i32) != 0 && r.sill - (*pf).bottom >= 3.0f64 {
        vertical_stud(
            pf,
            c"cripple".as_ptr().cast_mut(),
            r.a + 0.75f64,
            (*pf).bottom,
            r.sill - 1.5f64,
            false,
        );
        if r.b - r.a >= 3.0f64 {
            vertical_stud(
                pf,
                c"cripple".as_ptr().cast_mut(),
                r.b - 0.75f64,
                (*pf).bottom,
                r.sill - 1.5f64,
                false,
            );
        }
    }
}

unsafe fn top_plates(pf: *mut PanelFrame, count0: i32) {
    let st: Strip = (*pf).strip;
    let cap: i32 = 4 + st.top.n * 2;
    let breaks: *mut f64 =
        (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<f64>())) as *mut f64);
    let mut n: i32 = 0;
    (*breaks.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = (*pf).start;
    (*breaks.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = (*pf).end;
    if (*pf).start < (-0.5f64) && (*pf).end > 0.5f64 {
        (*breaks.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = 0.0f64;
    }
    if (*pf).start < st.length - 0.5f64 && (*pf).end > st.length + 0.5f64 {
        (*breaks.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = st.length;
    }
    {
        let mut j: i32 = 0;
        while j < st.top.n {
            {
                let a: Rise = *st.top.items.offset(j as isize);
                if a.a > (*pf).start + 0.5f64 && a.a < (*pf).end - 0.5f64 {
                    (*breaks.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a.a;
                }
                if a.b > (*pf).start + 0.5f64 && a.b < (*pf).end - 0.5f64 {
                    (*breaks.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a.b;
                }
            }
            j += 1;
        }
    }
    n = sort_offsets(breaks, n);
    {
        let mut j: i32 = 1;
        while j < n {
            {
                let x: f64 = *breaks.offset((j - 1) as isize);
                let mut y: f64 = *breaks.offset(j as isize);
                let za: f64 =
                    st.base + top_at(st.w, st.top, clamp(x, 0.0f64, st.length), (x + y) * 0.5f64);
                let mut zb: f64 =
                    st.base + top_at(st.w, st.top, clamp(y, 0.0f64, st.length), (x + y) * 0.5f64);
                'cycle3: while j + 1 < n {
                    let next: f64 = *breaks.offset((j + 1) as isize);
                    let mid: f64 = (y + next) * 0.5f64;
                    let join: f64 =
                        st.base + top_at(st.w, st.top, clamp(y, 0.0f64, st.length), mid);
                    let z: f64 =
                        st.base + top_at(st.w, st.top, clamp(next, 0.0f64, st.length), mid);
                    if fabs(join - zb) > 0.001f64
                        || fabs((za + ((z - za) * (y - x)) / (next - x)) - zb) > 0.001f64
                    {
                        break 'cycle3;
                    }
                    y = next;
                    zb = z;
                    j += 1;
                }
                let secant: f64 = hypot(y - x, zb - za) / fmax(0.01f64, y - x);
                {
                    let mut k: i32 = 0;
                    while k < count0 {
                        {
                            let delta: f64 = ((k as f64) + 0.5f64) * 1.5f64 * fmin(5.0f64, secant);
                            let mut m: Timber = board(
                                st.level,
                                st.w,
                                FRAME_WALL,
                                c"top-plate".as_ptr().cast_mut(),
                                st.size,
                                strip_at(st, x, 0.0f64),
                                strip_at(st, y, 0.0f64),
                                za - delta,
                                zb - delta,
                            );
                            m.width = (*st.size).depth;
                            m.depth = 1.5f64;
                            frame_add((*pf).f, m);
                        }
                        k += 1;
                    }
                }
            }
            j += 1;
        }
    }
    free(breaks as *mut c_void);
}

unsafe fn frame_strip(
    f: *mut HouseFrame,
    st: Strip,
    p: *mut Json,
    start: Joint,
    end: Joint,
    rough: *mut Rough,
    openings: i32,
) {
    if (end.x - start.x < 3.0f64 || ((*f).limited as i32) != 0) {
        return;
    }
    let s: *mut Json = settings(p);
    let nt: i32 = clamp(
        number(s, c"topPlates".as_ptr().cast_mut(), 2.0f64),
        1.0f64,
        3.0f64,
    ) as i32;
    let nb: i32 = clamp(
        number(s, c"bottomPlates".as_ptr().cast_mut(), 1.0f64),
        1.0f64,
        2.0f64,
    ) as i32;
    let cap: i32 = clamp(
        ceil((end.x - start.x) / st.spacing) + 32.0f64 + (openings as f64) * 16.0f64,
        32.0f64,
        16384.0f64,
    ) as i32;
    let mut pf: PanelFrame = PanelFrame {
        f: f,
        strip: st,
        start: start.x,
        end: end.x,
        bottom: st.base + (nb as f64) * 1.5f64,
        top_depth: (nt as f64) * 1.5f64,
        taken: (resize(null_mut::<c_void>(), ((cap as usize) * size_of::<f64>())) as *mut f64),
        cap: cap,
        rough: rough,
        openings: openings,
        ..zeroed()
    };
    {
        let mut pass: i32 = 0;
        while pass < 2 {
            {
                let mut i: i32 = 0;
                while i < openings {
                    {
                        let r: Rough = *rough.offset(i as isize);
                        let head: f64 = fmin(
                            r.head,
                            fmin(stud_top(&raw mut pf, r.lo), stud_top(&raw mut pf, r.hi)),
                        );
                        {
                            let mut j: i32 = 0;
                            while j < (if pass != 0 { r.kings } else { r.jacks }) {
                                {
                                    let mut k: i32 = 0;
                                    while k < 2 {
                                        {
                                            let x: f64 = (if k != 0 { r.b } else { r.a })
                                                + ((if k != 0 { 1 } else { (-1i32) }) as f64)
                                                    * (0.75f64
                                                        + 1.5f64
                                                            * ((j
                                                                + (if pass != 0 {
                                                                    r.jacks
                                                                } else {
                                                                    0
                                                                }))
                                                                as f64));
                                            vertical_stud(
                                                &raw mut pf,
                                                if pass != 0 {
                                                    c"king".as_ptr().cast_mut()
                                                } else {
                                                    c"jack".as_ptr().cast_mut()
                                                },
                                                x,
                                                pf.bottom,
                                                if pass != 0 {
                                                    stud_top(&raw mut pf, x)
                                                } else {
                                                    head
                                                },
                                                true,
                                            );
                                        }
                                        k += 1;
                                    }
                                }
                                j += 1;
                            }
                        }
                    }
                    i += 1;
                }
            }
            pass += 1;
        }
    }
    end_pack(&raw mut pf, start, 1, s);
    end_pack(&raw mut pf, end, -1i32, s);
    let mut steps: i32 = 0;
    {
        let mut x: f64 = start.x + st.spacing;
        'cycle5: while x < end.x - 0.75f64 && !(*f).limited {
            {
                if {
                    let place = &raw mut steps;
                    *place += 1;
                    *place
                } > 16384
                    || x + st.spacing <= x
                {
                    (*f).limited = true;
                    break 'cycle5;
                }
                if !opening_covers(&raw mut pf, x, 2.25f64) {
                    vertical_stud(
                        &raw mut pf,
                        c"stud".as_ptr().cast_mut(),
                        x,
                        pf.bottom,
                        stud_top(&raw mut pf, x),
                        true,
                    );
                }
            }
            x += st.spacing;
        }
    }
    {
        let mut i: i32 = 0;
        while i < openings {
            opening_frame(&raw mut pf, *rough.offset(i as isize), p);
            i += 1;
        }
    }
    if flag(
        s,
        if (st.exterior as i32) != 0 {
            c"wallBlockingExt".as_ptr().cast_mut()
        } else {
            c"wallBlockingInt".as_ptr().cast_mut()
        },
    ) {
        let n: i32 = sort_offsets(pf.taken, pf.count);
        {
            let mut i: i32 = 1;
            while i < n {
                {
                    let a: f64 = (*pf.taken.offset((i - 1) as isize)) + 0.75f64;
                    let b: f64 = (*pf.taken.offset(i as isize)) - 0.75f64;
                    if b - a >= 1.0f64 && !opening_covers(&raw mut pf, (a + b) * 0.5f64, 1.5f64) {
                        horizontal_plate(
                            &raw mut pf,
                            c"blocking".as_ptr().cast_mut(),
                            a,
                            b,
                            st.base
                                + wall_top(st.w, clamp(start.x, 0.0f64, st.length)) * 0.5f64
                                + (if (i % 2) != 0 { 0.0f64 } else { 1.5f64 }),
                            1.5f64,
                        );
                    }
                }
                i += 1;
            }
        }
    }
    let mut cursor: f64 = start.x;
    {
        let mut i: i32 = 0;
        'cycle8: while i <= openings {
            {
                if (i < openings && !(*rough.offset(i as isize)).door) {
                    {
                        i += 1;
                        continue 'cycle8;
                    }
                }
                let right: f64 = (if i < openings {
                    fmin((*rough.offset(i as isize)).a, end.x)
                } else {
                    end.x
                });
                {
                    let mut j: i32 = 1;
                    while j <= nb {
                        horizontal_plate(
                            &raw mut pf,
                            c"bottom-plate".as_ptr().cast_mut(),
                            cursor,
                            right,
                            st.base + 1.5f64 * (j as f64),
                            1.5f64,
                        );
                        j += 1;
                    }
                }
                if i < openings {
                    cursor = fmax(cursor, (*rough.offset(i as isize)).b);
                }
            }
            i += 1;
        }
    }
    top_plates(&raw mut pf, nt);
    free(pf.taken as *mut c_void);
}

unsafe fn frame_walls(
    f: *mut HouseFrame,
    p: *mut Json,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
) {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let ops: *mut Json = get(p, c"openings".as_ptr().cast_mut());
    let all: *mut Strip = (resize(
        null_mut::<c_void>(),
        (size_of::<Strip>() * (count(walls) as usize)),
    ) as *mut Strip);
    let mut n: i32 = 0;
    let profiles: Profiles = build_wall_profiles(app.lib, p, index, faces);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !is(w, c"levelId".as_ptr().cast_mut(), id(l)) || !framed_wall(p, w) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mut outer: bool = (*text(w, c"extSide".as_ptr().cast_mut()) as i32) != 0;
                {
                    let mut j: i32 = 0;
                    while j < (*faces).edges && !outer {
                        {
                            let e: Stretch = *(*faces).edge.offset(j as isize);
                            if e.wall == w {
                                outer = (((e.left < 0) as i32) != ((e.right < 0) as i32));
                            }
                        }
                        j += 1;
                    }
                }
                let mut st: Strip = wall_strip(p, l, w, outer);
                st.top = wall_profile(profiles, w);
                (*all.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = st;
            }
            i += 1;
        }
    }
    let breaks: *mut f64 = (resize(
        null_mut::<c_void>(),
        ((2usize * (count(walls) as usize) + 2usize) * size_of::<f64>()),
    ) as *mut f64);
    let rough: *mut Rough = (resize(
        null_mut::<c_void>(),
        (((count(ops) + 1) as usize) * size_of::<Rough>()),
    ) as *mut Rough);
    {
        let mut i: i32 = 0;
        while i < n && !(*f).limited {
            {
                let st: Strip = *all.offset(i as isize);
                let mut m: i32 = 0;
                (*breaks.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = 0.0f64;
                (*breaks.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = st.length;
                {
                    let mut j: i32 = 0;
                    'cycle4: while j < count(walls) {
                        {
                            let branch: *mut Json = at(walls, j);
                            if branch == st.w
                                || !is(branch, c"levelId".as_ptr().cast_mut(), id(l))
                                || fabs(dot(unit(vec(branch)), st.u)) >= 0.998f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle4;
                                }
                            }
                            {
                                let mut k: i32 = 0;
                                while k < 2 {
                                    {
                                        let delta: V = sub(
                                            pt(
                                                branch,
                                                if k != 0 {
                                                    c"b".as_ptr().cast_mut()
                                                } else {
                                                    c"a".as_ptr().cast_mut()
                                                },
                                            ),
                                            st.a,
                                        );
                                        let x: f64 = dot(delta, st.u);
                                        if x > 0.01f64
                                            && x < st.length - 0.01f64
                                            && fabs(dot(delta, st.n)) < 0.05f64
                                        {
                                            (*breaks.offset({
                                                let place = &raw mut m;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = x;
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
                m = sort_offsets(breaks, m);
                {
                    let mut j: i32 = 1;
                    while j < m {
                        {
                            let start: Joint =
                                joint_at(all, n, i, *breaks.offset((j - 1) as isize), 1);
                            let end: Joint = joint_at(all, n, i, *breaks.offset(j as isize), -1i32);
                            let mut openings: i32 = 0;
                            {
                                let mut k: i32 = 0;
                                while k < count(ops) {
                                    {
                                        let o: *mut Json = at(ops, k);
                                        if ((is(o, c"wallId".as_ptr().cast_mut(), id(st.w)) as i32)
                                            != 0
                                            && num(o, c"offset".as_ptr().cast_mut())
                                                >= (*breaks.offset((j - 1) as isize))
                                            && num(o, c"offset".as_ptr().cast_mut())
                                                < (*breaks.offset(j as isize)))
                                        {
                                            (*rough.offset({
                                                let place = &raw mut openings;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            }
                                                as isize)) = rough_frame(o, st.base);
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            qsort(
                                rough as *mut c_void,
                                openings as usize,
                                size_of::<Rough>(),
                                rough_order as *mut c_void,
                            );
                            let mut segment: Strip = st;
                            let pos: V = add(
                                st.a,
                                mul(
                                    st.u,
                                    0.5f64
                                        * ((*breaks.offset((j - 1) as isize))
                                            + (*breaks.offset(j as isize))),
                                ),
                            );
                            {
                                let mut k: i32 = 0;
                                'cycle8: while k < (*faces).edges {
                                    {
                                        let e: Stretch = *(*faces).edge.offset(k as isize);
                                        if e.wall != st.w
                                            || dist(pos, closest(pos, e.a, e.b)) > 0.01f64
                                        {
                                            {
                                                k += 1;
                                                continue 'cycle8;
                                            }
                                        }
                                        let exterior: bool =
                                            (((e.left < 0) as i32) != ((e.right < 0) as i32));
                                        if (exterior as i32) != (st.exterior as i32)
                                            && (e.left >= 0 || e.right >= 0)
                                        {
                                            segment = wall_strip(p, l, st.w, exterior);
                                            segment.top = st.top;
                                        }
                                        break 'cycle8;
                                    }
                                    k += 1;
                                }
                            }
                            frame_strip(f, segment, p, start, end, rough, openings);
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(breaks as *mut c_void);
    free(rough as *mut c_void);
    free(profiles.items as *mut c_void);
    free(all as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Support {
    pub a: V,
    pub b: V,
    pub width: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Platform {
    pub p: *mut Json,
    pub level: *mut Json,
    pub owner: *mut Json,
    pub holes: *mut Json,
    pub f: *mut HouseFrame,
    pub supports: *mut Support,
    pub supports_n: i32,
    pub stock: *mut Lumber,
    pub z: f64,
    pub spacing: f64,
    pub lap: f64,
    pub group: i32,
    pub rims: bool,
    pub blocks: bool,
    pub ref_: bool,
    pub reference: V,
}
unsafe fn span_of(ring: *mut Json, u: V) -> Range1 {
    let mut span: Range1 = Range1 {
        lo: f64::INFINITY,
        hi: -(1e+300f64 as f32) as f64,
    };
    {
        let mut j: i32 = 0;
        while j < count(ring) {
            {
                let x: f64 = dot(xy(at(ring, j)), u);
                span.lo = fmin(x, span.lo);
                span.hi = fmax(x, span.hi);
            }
            j += 1;
        }
    }
    return span;
}

unsafe fn midpoint(a: V, b: V) -> V {
    return mul(add(a, b), 0.5f64);
}

unsafe fn layout_positions(
    r: Range1,
    spacing: f64,
    width: f64,
    ref_: f64,
    positions: *mut f64,
    cap: i32,
) -> i32 {
    if r.hi - r.lo < 0.5f64 || cap < 1 {
        return 0;
    }
    if r.hi - r.lo < width {
        (*positions.offset(0isize)) = (r.lo + r.hi) * 0.5f64;
        return 1;
    }
    let first: f64 = r.lo + width * 0.5f64;
    let last: f64 = r.hi - width * 0.5f64;
    let mut n: i32 = 0;
    (*positions.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = first;
    let mut x: f64 = ref_ + ceil(((first + width * 0.99f64) - ref_) / spacing - 1e-09f64) * spacing;
    if ref_ == r.lo {
        x = fmax(x, r.lo + spacing);
    }
    'cycle1: while x < last - width * 0.99f64 && n < cap - 1 {
        if x - (*positions.offset((n - 1) as isize)) >= width * 0.99f64 {
            (*positions.offset({
                let place = &raw mut n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = x;
        }
        if x + spacing <= x {
            break 'cycle1;
        }
        x += spacing;
    }
    if (n < cap && last - (*positions.offset((n - 1) as isize)) >= width * 0.99f64) {
        (*positions.offset({
            let place = &raw mut n;
            let old = *place;
            *place += 1;
            old
        } as isize)) = last;
    }
    return n;
}

unsafe fn floor_enabled(p: *mut Json, l: *mut Json, index: i32) -> bool {
    let s: *mut Json = settings(p);
    if index > 0 {
        return true;
    }
    if !is(l, c"kind".as_ptr().cast_mut(), c"floor".as_ptr().cast_mut())
        || (is(
            s,
            c"frameFirstFloor".as_ptr().cast_mut(),
            c"no".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        return false;
    }
    if is(
        s,
        c"frameFirstFloor".as_ptr().cast_mut(),
        c"yes".as_ptr().cast_mut(),
    ) {
        return true;
    }
    return number(s, c"grade".as_ptr().cast_mut(), 0.0f64)
        < (num(l, c"elevation".as_ptr().cast_mut())
            - num(l, c"floorThickness".as_ptr().cast_mut()))
            + 0.5f64;
}

unsafe fn lines_meet(a: V, u: V, b: V, n: V) -> V {
    let den: f64 = cross(u, n);
    if fabs(den) < 1e-07f64 {
        return b;
    }
    let x: V = add(a, mul(u, cross(sub(b, a), n) / den));
    return if dist(x, b) > fmax(48.0f64, dist(a, b) * 6.0f64) {
        b
    } else {
        x
    };
}

unsafe fn platform_ring(p: *mut Json, l: *mut Json, faces: *mut Faces, r: Room) -> *mut Json {
    if r.n < 3 || r.edges.is_null() {
        return null_mut::<Json>();
    }
    let a: *mut V = (resize(
        null_mut::<c_void>(),
        ((r.n as usize) * 2usize * size_of::<V>()),
    ) as *mut V);
    let u: *mut V = a.offset(r.n as isize);
    {
        let mut i: i32 = 0;
        'cycle1: while i < r.n {
            {
                let k: i32 = *r.edges.offset(i as isize);
                let e: Stretch = *(*faces).edge.offset((k / 2) as isize);
                let w: *mut Json = e.wall;
                (*a.offset(i as isize)) = if (k & 1) != 0 { e.b } else { e.a };
                (*u.offset(i as isize)) = unit(sub(
                    if (k & 1) != 0 { e.a } else { e.b },
                    *a.offset(i as isize),
                ));
                let outer: bool = (((e.left < 0) as i32) != ((e.right < 0) as i32));
                if !outer {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let out: V = mul(perp(*u.offset(i as isize)), -1i32 as f64);
                let mut offset: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
                if framed_wall(p, w) {
                    let st: Strip = wall_strip(p, l, w, true);
                    offset = (*st.size).depth * 0.5f64 + dot(st.n, out) * st.offset;
                }
                (*a.offset(i as isize)) = add(*a.offset(i as isize), mul(out, offset));
            }
            i += 1;
        }
    }
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < r.n {
            {
                let j: i32 = ((i + r.n) - 1) % r.n;
                let prev: V = add(
                    *a.offset(j as isize),
                    mul(
                        *u.offset(j as isize),
                        dot(
                            sub(*a.offset(i as isize), *a.offset(j as isize)),
                            *u.offset(j as isize),
                        ),
                    ),
                );
                if dot(*u.offset(j as isize), *u.offset(i as isize)) > 0.999999f64
                    && dist(prev, *a.offset(i as isize)) > 0.001f64
                {
                    push(ring, point(prev));
                }
                let corner: *mut Json = push(
                    ring,
                    point(lines_meet(
                        prev,
                        *u.offset(j as isize),
                        *a.offset(i as isize),
                        *u.offset(i as isize),
                    )),
                );
                let e: Stretch = *(*faces)
                    .edge
                    .offset(((*r.edges.offset(i as isize)) / 2) as isize);
                if (((e.left < 0) as i32) != ((e.right < 0) as i32)) {
                    setbool(corner, c"outer".as_ptr().cast_mut(), true);
                }
            }
            i += 1;
        }
    }
    free(a as *mut c_void);
    if polygon_signed_area(ring) < 1.0f64 {
        drop(ring);
        return null_mut::<Json>();
    }
    return ring;
}

unsafe fn floored_room(p: *mut Json, r: Room, level: i32) -> bool {
    let kind: *mut i8 = room_kind(app.lib, p, r.tag);
    if strcmp(kind, c"garage".as_ptr().cast_mut()) == 0
        && (flag(
            get(p, c"foundation".as_ptr().cast_mut()),
            c"built".as_ptr().cast_mut(),
        ) as i32)
            != 0
        && at(get(p, c"levels".as_ptr().cast_mut()), level) == site_floor(p)
    {
        return false;
    }
    return !(strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0)
        && !(strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0)
        && !is(
            r.tag,
            c"type".as_ptr().cast_mut(),
            c"deck".as_ptr().cast_mut(),
        )
        && (level > 0
            || (!(strcmp(kind, c"garage".as_ptr().cast_mut()) == 0) && !is_platform(p, r.tag)));
}

#[no_mangle]
pub unsafe extern "C" fn room_subfloor_area(
    p: *mut Json,
    level: i32,
    faces: *mut Faces,
    index: i32,
) -> f64 {
    let l: *mut Json = at(get(p, c"levels".as_ptr().cast_mut()), level);
    if (l.is_null()
        || faces.is_null()
        || index < 0
        || index >= (*faces).n
        || !floor_enabled(p, l, level)
        || !floored_room(p, *(*faces).room.offset(index as isize), level))
    {
        return 0.0f64;
    }
    let ring: *mut Json = platform_ring(p, l, faces, *(*faces).room.offset(index as isize));
    let area: f64 = fabs(polygon_signed_area(ring));
    drop(ring);
    return area;
}

unsafe fn support_add(g: *mut Platform, mut a: V, mut b: V, mut width: f64) {
    if dist(a, b) < 1.0f64 {
        return;
    }
    if (*g).supports_n >= 2048 {
        (*(*g).f).limited = true;
        return;
    }
    let u: V = unit(sub(b, a));
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*g).supports_n {
            {
                let s: Support = *(*g).supports.offset(i as isize);
                if fabs(cross(sub(s.b, a), u)) > 0.5f64 || fabs(cross(sub(s.a, a), u)) > 0.5f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: f64 = dot(sub(s.a, a), u);
                let y: f64 = dot(sub(s.b, a), u);
                let lo: f64 = fmin(x, y);
                let hi: f64 = fmax(x, y);
                if lo > dist(a, b) + 0.5f64 || hi < (-0.5f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                b = add(a, mul(u, fmax(hi, dist(a, b))));
                a = add(a, mul(u, fmin(lo, 0.0f64)));
                width = fmax(width, s.width);
                (*(*g).supports.offset(i as isize)) = *(*g).supports.offset({
                    let place = &raw mut (*g).supports_n;
                    *place -= 1;
                    *place
                }
                    as isize);
                i = -1i32;
            }
            i += 1;
        }
    }
    (*(*g).supports.offset({
        let place = &raw mut (*g).supports_n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Support {
        a: a,
        b: b,
        width: width,
    };
}

unsafe fn find_supports(g: *mut Platform, first_floor: bool) {
    let p: *mut Json = (*g).p;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
    let beams: *mut Json = get(p, c"beams".as_ptr().cast_mut());
    (*g).supports =
        (resize(null_mut::<c_void>(), 2048usize * size_of::<Support>()) as *mut Support);
    if !first_floor {
        let mut faces: Faces = detect(p, id((*g).level));
        if faces.limited {
            (*(*g).f).limited = true;
        }
        {
            let mut i: i32 = 0;
            'cycle1: while i < count(walls) {
                {
                    let w: *mut Json = at(walls, i);
                    if !is(w, c"levelId".as_ptr().cast_mut(), id((*g).level)) {
                        {
                            i += 1;
                            continue 'cycle1;
                        }
                    }
                    if (flag(w, c"bearing".as_ptr().cast_mut()) as i32) != 0
                        || (is(
                            w,
                            c"kind".as_ptr().cast_mut(),
                            c"foundation".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            w,
                            c"typeId".as_ptr().cast_mut(),
                            c"concrete".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        support_add(
                            g,
                            pt(w, c"a".as_ptr().cast_mut()),
                            pt(w, c"b".as_ptr().cast_mut()),
                            num(w, c"thickness".as_ptr().cast_mut()),
                        );
                    }
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < faces.edges {
                {
                    let e: Stretch = *faces.edge.offset(i as isize);
                    let w: *mut Json = e.wall;
                    if (((e.left < 0) as i32) != ((e.right < 0) as i32)
                        && !flag(w, c"bearing".as_ptr().cast_mut())
                        && (framed_wall(p, w) as i32) != 0)
                    {
                        support_add(g, e.a, e.b, num(w, c"thickness".as_ptr().cast_mut()));
                    }
                }
                i += 1;
            }
        }
        free_faces(&raw mut faces);
        {
            let mut i: i32 = 0;
            while i < count(beams) {
                {
                    let o: *mut Json = at(beams, i);
                    if is(o, c"levelId".as_ptr().cast_mut(), id((*g).level)) {
                        support_add(
                            g,
                            pt(o, c"a".as_ptr().cast_mut()),
                            pt(o, c"b".as_ptr().cast_mut()),
                            num(o, c"width".as_ptr().cast_mut()),
                        );
                    }
                }
                i += 1;
            }
        }
    }
    let mut marked: bool = false;
    let first: *mut Json = site_floor((*g).p);
    {
        let mut j: i32 = 0;
        'cycle4: while j < count(lines) {
            {
                let o: *mut Json = at(lines, j);
                if !marked
                    && (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"reference-marker".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    && (is(o, c"levelId".as_ptr().cast_mut(), id(first)) as i32) != 0
                {
                    (*g).reference = pt(o, c"a".as_ptr().cast_mut());
                }
                if !is(o, c"levelId".as_ptr().cast_mut(), id((*g).level)) {
                    {
                        j += 1;
                        continue 'cycle4;
                    }
                }
                if is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"bearing-line".as_ptr().cast_mut(),
                ) {
                    support_add(
                        g,
                        pt(o, c"a".as_ptr().cast_mut()),
                        pt(o, c"b".as_ptr().cast_mut()),
                        0.0f64,
                    );
                }
                if !marked
                    && (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"reference-marker".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    (*g).reference = pt(o, c"a".as_ptr().cast_mut());
                    marked = true;
                }
            }
            j += 1;
        }
    }
}

const PANEL_BOUNDARY: i32 = 0;
const PANEL_INSIDE: i32 = 1;
const PANEL_BEARING: i32 = 2;
const PANEL_LIMIT: i32 = 2048;
const PANEL_VERTICES: i32 = 65536;
#[repr(C)]
#[derive(Copy, Clone)]
struct FloorPanel {
    pub p: *mut V,
    pub inset: *mut V,
    pub kind: *mut i32,
    pub n: i32,
    pub root: i32,
    pub box_: Bounds,
    pub next: *mut FloorPanel,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct JoistBay {
    pub first: *mut FloorPanel,
    pub last: *mut FloorPanel,
    pub largest: *mut FloorPanel,
    pub dir: V,
    pub marker: *mut Json,
    pub key: i32,
    pub center: f64,
    pub ref_: f64,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct EdgeHit {
    pub t: f64,
    pub edge: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct JoistRun {
    pub lo: f64,
    pub hi: f64,
    pub first: i32,
    pub last: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct BayWork {
    pub hits: *mut EdgeHit,
    pub runs: *mut JoistRun,
    pub cuts: *mut f64,
}
unsafe extern "C" fn by_hit(a: *mut c_void, b: *mut c_void) -> i32 {
    return compare_frame_d(
        &raw mut (*(a as *mut EdgeHit)).t as *mut c_void,
        &raw mut (*(b as *mut EdgeHit)).t as *mut c_void,
    );
}

unsafe extern "C" fn by_run(a: *mut c_void, b: *mut c_void) -> i32 {
    return compare_frame_d(
        &raw mut (*(a as *mut JoistRun)).lo as *mut c_void,
        &raw mut (*(b as *mut JoistRun)).lo as *mut c_void,
    );
}

unsafe fn make_panel(n: i32) -> FloorPanel {
    let mut out: FloorPanel = FloorPanel { n: n, ..zeroed() };
    out.p = (resize(null_mut::<c_void>(), (((n + 2) as usize) * size_of::<V>())) as *mut V);
    out.kind = (resize(
        null_mut::<c_void>(),
        (((n + 2) as usize) * size_of::<i32>()),
    ) as *mut i32);
    return out;
}

unsafe fn free_panel(panel: FloorPanel) {
    free(panel.p as *mut c_void);
    free(panel.inset as *mut c_void);
    free(panel.kind as *mut c_void);
}

unsafe fn shared_edge(a: V, b: V, c: V, d: V) -> f64 {
    let u: V = unit(sub(b, a));
    if fabs(cross(u, sub(c, a))) > 1.0f64 || fabs(cross(u, sub(d, a))) > 1.0f64 {
        return 0.0f64;
    }
    let x: f64 = dot(u, sub(c, a));
    let y: f64 = dot(u, sub(d, a));
    return fmin(dist(a, b), fmax(x, y)) - fmax(0.0f64, fmin(x, y));
}

unsafe fn matching_edges(a: *mut FloorPanel, b: *mut FloorPanel) -> bool {
    if (*a).box_.hi.x < (*b).box_.lo.x - 1.0f64
        || (*a).box_.hi.y < (*b).box_.lo.y - 1.0f64
        || (*b).box_.hi.x < (*a).box_.lo.x - 1.0f64
        || (*b).box_.hi.y < (*a).box_.lo.y - 1.0f64
    {
        return false;
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*a).n {
            {
                if (*(*a).kind.offset(i as isize)) != PANEL_INSIDE {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < (*b).n {
                        if (*(*b).kind.offset(j as isize)) == PANEL_INSIDE
                            && shared_edge(
                                *(*a).p.offset(i as isize),
                                *(*a).p.offset(((i + 1) % (*a).n) as isize),
                                *(*b).p.offset(j as isize),
                                *(*b).p.offset(((j + 1) % (*b).n) as isize),
                            ) > 1.0f64
                        {
                            return true;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn panel_root(panels: *mut FloorPanel, mut i: i32) -> i32 {
    while i != (*panels.offset(i as isize)).root {
        (*panels.offset(i as isize)).root =
            (*panels.offset((*panels.offset(i as isize)).root as isize)).root;
        i = (*panels.offset(i as isize)).root;
    }
    return i;
}

unsafe fn panel_vertex(a: *mut FloorPanel, point0: V) -> i32 {
    {
        let mut i: i32 = 0;
        while i < (*a).n {
            if (dist(*(*a).p.offset(i as isize), point0) < 0.0001f64) {
                return i;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*a).n {
            {
                if dist(
                    point0,
                    closest(
                        point0,
                        *(*a).p.offset(i as isize),
                        *(*a).p.offset(((i + 1) % (*a).n) as isize),
                    ),
                ) > 0.0001f64
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let j: i32 = i + 1;
                memmove(
                    (*a).p.offset(j as isize).offset(1isize) as *mut c_void,
                    (*a).p.offset(j as isize) as *mut c_void,
                    ((((*a).n - j) as usize) * size_of::<V>()),
                );
                memmove(
                    (*a).kind.offset(j as isize).offset(1isize) as *mut c_void,
                    (*a).kind.offset(j as isize) as *mut c_void,
                    ((((*a).n - j) as usize) * size_of::<i32>()),
                );
                (*(*a).p.offset(j as isize)) = point0;
                (*(*a).kind.offset(j as isize)) = *(*a).kind.offset(i as isize);
                (*a).n += 1;
                return j;
            }
            i += 1;
        }
    }
    return -1i32;
}

unsafe fn panel_side(a: FloorPanel, start: i32, end: i32) -> FloorPanel {
    let n: i32 = 1 + (((end - start) + a.n) % a.n);
    let side: FloorPanel = make_panel(n);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let j: i32 = (start + i) % a.n;
                (*side.p.offset(i as isize)) = *a.p.offset(j as isize);
                (*side.kind.offset(i as isize)) = if i + 1 == n {
                    PANEL_BEARING
                } else {
                    (*a.kind.offset(j as isize))
                };
            }
            i += 1;
        }
    }
    return side;
}

/* Cut one interior chord at a time. A partial beam must not slice
through another leg of a concave room beyond the beam's endpoints. */

unsafe fn divide_panel(
    panel: *mut FloorPanel,
    s: Support,
    other: *mut FloorPanel,
    t: *mut f64,
) -> bool {
    let mut hits: i32 = 0;
    let n: i32 = (*panel).n;
    let u: V = unit(sub(s.b, s.a));
    let len: f64 = dist(s.a, s.b);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = sub(*(*panel).p.offset(i as isize), s.a);
                let b: V = sub(*(*panel).p.offset(((i + 1) % n) as isize), s.a);
                let x: f64 = cross(u, a);
                let y: f64 = cross(u, b);
                if fabs(x) < 1e-07f64 {
                    (*t.offset({
                        let place = &raw mut hits;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = dot(a, u);
                } else if (fabs(y) >= 1e-07f64 && ((x < 0.0f64) as i32) != ((y < 0.0f64) as i32)) {
                    (*t.offset({
                        let place = &raw mut hits;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = dot(interpolate(a, b, x / (x - y)), u);
                }
            }
            i += 1;
        }
    }
    if hits < 2 {
        return false;
    }
    qsort(
        t as *mut c_void,
        hits as usize,
        size_of::<f64>(),
        compare_frame_d as *mut c_void,
    );
    {
        let mut i: i32 = 1;
        'cycle2: while i < hits {
            {
                if ((*t.offset(i as isize)) - (*t.offset((i - 1) as isize)) < 0.5f64
                    || (*t.offset((i - 1) as isize)) < (-12i32 as f64)
                    || (*t.offset(i as isize)) > len + 12.0f64)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let a: V = add(s.a, mul(u, *t.offset((i - 1) as isize)));
                let b: V = add(s.a, mul(u, *t.offset(i as isize)));
                let mid: V = midpoint(a, b);
                if !inside(mid, (*panel).p, n) {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut clear: bool = true;
                {
                    let mut j: i32 = 0;
                    while (j < n && (clear as i32) != 0) {
                        if (dist(
                            mid,
                            closest(
                                mid,
                                *(*panel).p.offset(j as isize),
                                *(*panel).p.offset(((j + 1) % n) as isize),
                            ),
                        ) < s.width * 0.5f64 + 3.0f64)
                        {
                            clear = false;
                        }
                        j += 1;
                    }
                }
                if !clear {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut work: FloorPanel = make_panel(n);
                memcpy(
                    work.p as *mut c_void,
                    (*panel).p as *mut c_void,
                    ((n as usize) * size_of::<V>()),
                );
                memcpy(
                    work.kind as *mut c_void,
                    (*panel).kind as *mut c_void,
                    ((n as usize) * size_of::<i32>()),
                );
                let mut x: i32 = panel_vertex(&raw mut work, a);
                let y: i32 = panel_vertex(&raw mut work, b);
                if x >= 0 && y >= 0 {
                    if dist(*work.p.offset(x as isize), a) > 0.0001f64 {
                        x += 1;
                    }
                    let left: FloorPanel = panel_side(work, x, y);
                    let right: FloorPanel = panel_side(work, y, x);
                    if left.n >= 3
                        && right.n >= 3
                        && ring_area(left.p, left.n) > 1.0f64
                        && ring_area(right.p, right.n) > 1.0f64
                    {
                        free_panel(*panel);
                        (*panel) = left;
                        (*other) = right;
                        free_panel(work);
                        return true;
                    }
                    free_panel(left);
                    free_panel(right);
                }
                free_panel(work);
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn panel_groups(
    g: *mut Platform,
    rings: *mut Json,
    panels: *mut FloorPanel,
    bays: *mut JoistBay,
    work: *mut BayWork,
    num_panels: *mut i32,
) -> i32 {
    let mut n: i32 = 0;
    let mut points: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(rings) {
            {
                let ring: *mut Json = at(rings, i);
                if count(ring) < 3 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if n >= PANEL_LIMIT || count(ring) > PANEL_VERTICES - points {
                    (*(*g).f).limited = true;
                    break 'cycle1;
                }
                let pc: *mut FloorPanel = panels.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize);
                (*pc) = make_panel(count(ring));
                points += (*pc).n;
                {
                    let mut k: i32 = 0;
                    while k < count(ring) {
                        {
                            (*(*pc).p.offset(k as isize)) = xy(at(ring, k));
                            (*(*pc).kind.offset(k as isize)) =
                                if (flag(at(ring, k), c"outer".as_ptr().cast_mut()) as i32) != 0 {
                                    PANEL_BOUNDARY
                                } else {
                                    PANEL_INSIDE
                                };
                        }
                        k += 1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    'cycle3: while k < (*pc).n {
                        {
                            if (*(*pc).kind.offset(k as isize)) != PANEL_INSIDE {
                                {
                                    k += 1;
                                    continue 'cycle3;
                                }
                            }
                            let a: V = *(*pc).p.offset(k as isize);
                            let b: V = *(*pc).p.offset(((k + 1) % (*pc).n) as isize);
                            {
                                let mut j: i32 = 0;
                                'cycle4: while j < (*g).supports_n {
                                    {
                                        let s: Support = *(*g).supports.offset(j as isize);
                                        if shared_edge(a, b, s.a, s.b) > 0.5f64 * dist(a, b) {
                                            (*(*pc).kind.offset(k as isize)) = PANEL_BEARING;
                                            break 'cycle4;
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let tmp: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((points + 4 * PANEL_LIMIT + 1) as usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < (*g).supports_n && !(*(*g).f).limited {
            {
                {
                    let mut j: i32 = 0;
                    'cycle6: while j < n {
                        {
                            let mut extra: FloorPanel = zeroed::<FloorPanel>();
                            if !divide_panel(
                                panels.offset(j as isize),
                                *(*g).supports.offset(i as isize),
                                &raw mut extra,
                                tmp,
                            ) {
                                {
                                    j += 1;
                                    continue 'cycle6;
                                }
                            }
                            if n >= PANEL_LIMIT || points > PANEL_VERTICES - 4 {
                                free_panel(extra);
                                (*(*g).f).limited = true;
                                break 'cycle6;
                            }
                            (*panels.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = extra;
                            points += 4;
                            j -= 1;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    free(tmp as *mut c_void);
    (*num_panels) = n;
    if ((*(*g).f).limited as i32) != 0 || n == 0 {
        return 0;
    }
    (*work).hits = (resize(
        null_mut::<c_void>(),
        ((points as usize) * size_of::<EdgeHit>()),
    ) as *mut EdgeHit);
    (*work).runs = (resize(
        null_mut::<c_void>(),
        ((points as usize) * size_of::<JoistRun>()),
    ) as *mut JoistRun);
    (*work).cuts = (resize(
        null_mut::<c_void>(),
        ((((*g).supports_n + 2) as usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let pc: *mut FloorPanel = panels.offset(i as isize);
                (*pc).root = i;
                {
                    let mut j: i32 = 0;
                    while j < (*pc).n {
                        include(&raw mut (*pc).box_, *(*pc).p.offset(j as isize));
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < i {
                        {
                            let x: i32 = panel_root(panels, i);
                            let y: i32 = panel_root(panels, j);
                            if x != y && (matching_edges(pc, panels.offset(j as isize)) as i32) != 0
                            {
                                (*panels.offset(x as isize)).root = y;
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let indices: *mut i32 =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<i32>())) as *mut i32);
    let mut used: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            (*indices.offset(i as isize)) = -1i32;
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let root: i32 = panel_root(panels, i);
                if ((*indices.offset(root as isize)) < 0) {
                    (*indices.offset(root as isize)) = used;
                    (*bays.offset({
                        let place = &raw mut used;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = zeroed::<JoistBay>();
                }
                let bay: *mut JoistBay = bays.offset(*indices.offset(root as isize) as isize);
                let pc: *mut FloorPanel = panels.offset(i as isize);
                if !(*bay).last.is_null() {
                    (*(*bay).last).next = pc;
                } else {
                    (*bay).first = pc;
                }
                (*bay).last = pc;
                if (*bay).largest.is_null()
                    || ring_area((*pc).p, (*pc).n)
                        > ring_area((*(*bay).largest).p, (*(*bay).largest).n)
                {
                    (*bay).largest = pc;
                }
            }
            i += 1;
        }
    }
    free(indices as *mut c_void);
    return used;
}

unsafe fn bay_runs(bay: *mut JoistBay, work: *mut BayWork, origin: V, u: V) -> i32 {
    let runs: *mut JoistRun = (*work).runs;
    let hits: *mut EdgeHit = (*work).hits;
    let mut n: i32 = 0;
    {
        let mut pc: *mut FloorPanel = (*bay).first;
        while !pc.is_null() {
            {
                let pts: *mut V = if !(*pc).inset.is_null() {
                    (*pc).inset
                } else {
                    (*pc).p
                };
                let mut k: i32 = 0;
                {
                    let mut j: i32 = 0;
                    while j < (*pc).n {
                        {
                            let a: V = sub(*pts.offset(j as isize), origin);
                            let b: V = sub(*pts.offset(((j + 1) % (*pc).n) as isize), origin);
                            let x: f64 = cross(u, a);
                            let y: f64 = cross(u, b);
                            if ((x > 0.0f64) as i32) != ((y > 0.0f64) as i32) {
                                (*hits.offset({
                                    let place = &raw mut k;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = EdgeHit {
                                    t: dot(interpolate(a, b, x / (x - y)), u),
                                    edge: *(*pc).kind.offset(j as isize),
                                };
                            }
                        }
                        j += 1;
                    }
                }
                if k > 1 {
                    qsort(
                        hits as *mut c_void,
                        k as usize,
                        size_of::<EdgeHit>(),
                        by_hit as *mut c_void,
                    );
                }
                {
                    let mut j: i32 = 1;
                    while j < k {
                        if (*hits.offset(j as isize)).t - (*hits.offset((j - 1) as isize)).t
                            > 1e-06f64
                        {
                            (*runs.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = JoistRun {
                                lo: (*hits.offset((j - 1) as isize)).t,
                                hi: (*hits.offset(j as isize)).t,
                                first: (*hits.offset((j - 1) as isize)).edge,
                                last: (*hits.offset(j as isize)).edge,
                            };
                        }
                        j += 2;
                    }
                }
            }
            pc = (*pc).next;
        }
    }
    if n > 1 {
        qsort(
            runs as *mut c_void,
            n as usize,
            size_of::<JoistRun>(),
            by_run as *mut c_void,
        );
    }
    let mut m: i32 = 0;
    {
        let mut j: i32 = 0;
        while j < n {
            {
                if (m != 0
                    && (*runs.offset(j as isize)).lo
                        <= (*runs.offset((m - 1) as isize)).hi + 0.6f64)
                {
                    if (*runs.offset(j as isize)).hi > (*runs.offset((m - 1) as isize)).hi {
                        (*runs.offset((m - 1) as isize)).hi = (*runs.offset(j as isize)).hi;
                        (*runs.offset((m - 1) as isize)).last = (*runs.offset(j as isize)).last;
                    }
                } else {
                    (*runs.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = *runs.offset(j as isize);
                }
            }
            j += 1;
        }
    }
    return m;
}

unsafe fn bay_span(bay: *mut JoistBay, dir: V) -> Range1 {
    let mut r: Range1 = Range1 {
        lo: f64::INFINITY,
        hi: -(1e+300f64 as f32) as f64,
    };
    {
        let mut pc: *mut FloorPanel = (*bay).first;
        while !pc.is_null() {
            {
                let pts: *mut V = if !(*pc).inset.is_null() {
                    (*pc).inset
                } else {
                    (*pc).p
                };
                {
                    let mut j: i32 = 0;
                    while j < (*pc).n {
                        {
                            let t: f64 = dot(*pts.offset(j as isize), dir);
                            r.lo = fmin(r.lo, t);
                            r.hi = fmax(r.hi, t);
                        }
                        j += 1;
                    }
                }
            }
            pc = (*pc).next;
        }
    }
    return r;
}

unsafe fn direction_line(g: *mut Platform, bay: *mut JoistBay) -> *mut Json {
    let lines: *mut Json = get((*g).p, c"framingLines".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                if !is(
                    o,
                    c"kind".as_ptr().cast_mut(),
                    c"joist-direction".as_ptr().cast_mut(),
                ) || !is(o, c"levelId".as_ptr().cast_mut(), id((*g).level))
                    || length(vec(o)) <= 1.0f64
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let mid: V = midpoint(
                    pt(o, c"a".as_ptr().cast_mut()),
                    pt(o, c"b".as_ptr().cast_mut()),
                );
                {
                    let mut pc: *mut FloorPanel = (*bay).first;
                    while !pc.is_null() {
                        if inside(mid, (*pc).p, (*pc).n) {
                            return o;
                        }
                        pc = (*pc).next;
                    }
                }
            }
            i += 1;
        }
    }
    return null_mut::<Json>();
}

unsafe fn add_joist(g: *mut Platform, a: V, b: V, role: *mut i8, width: f64) {
    if dist(a, b) < 0.75f64 {
        return;
    }
    let mut m: Timber = board(
        (*g).level,
        (*g).owner,
        (*g).group,
        role,
        (*g).stock,
        a,
        b,
        (*g).z,
        (*g).z,
    );
    if width > 0.0f64 {
        m.width = width;
    }
    frame_add((*g).f, m);
}

unsafe fn hole_gaps(
    holes: *mut Json,
    origin: V,
    dir: V,
    lo: f64,
    hi: f64,
    offset: f64,
    out: *mut Range1,
    cap: i32,
) -> i32 {
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(holes) {
            {
                let q: *mut Json = at(holes, i);
                if n >= cap {
                    break 'cycle1;
                }
                let k: i32 = ring_spans(q, origin, dir, lo, hi, out.offset(n as isize), cap - n);
                {
                    let mut j: i32 = 0;
                    while j < k {
                        {
                            (*out.offset(n as isize)).lo -= offset;
                            (*out.offset(n as isize)).hi += offset;
                            n += 1;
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
        while i < n {
            {
                let x: Range1 = *out.offset(i as isize);
                let mut j: i32 = i;
                while (j != 0 && x.lo < (*out.offset((j - 1) as isize)).lo) {
                    (*out.offset(j as isize)) = *out.offset((j - 1) as isize);
                    j -= 1;
                }
                (*out.offset(j as isize)) = x;
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn cut_supports(
    g: *mut Platform,
    a: V,
    u: V,
    lo: f64,
    hi: f64,
    cuts: *mut f64,
    cap: i32,
) -> i32 {
    let mut n: i32 = 0;
    (*cuts.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = lo;
    (*cuts.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = hi;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*g).supports_n && n < cap {
            {
                let s: Support = *(*g).supports.offset(i as isize);
                let d: V = unit(sub(s.b, s.a));
                let den: f64 = cross(u, d);
                let clear: f64 = s.width * 0.5f64 + 3.0f64;
                if fabs(den) < 0.42f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(sub(s.a, a), d) / den;
                let r: f64 = cross(sub(s.a, a), u) / den;
                if (t > lo + clear
                    && t < hi - clear
                    && r > (-2i32 as f64)
                    && r < dist(s.a, s.b) + 2.0f64)
                {
                    (*cuts.offset({
                        let place = &raw mut n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = t;
                }
            }
            i += 1;
        }
    }
    n = sort_offsets(cuts, n);
    let mut m: i32 = 1;
    {
        let mut i: i32 = 1;
        while i + 1 < n {
            if (*cuts.offset(i as isize)) - (*cuts.offset((m - 1) as isize)) > 1.0f64 {
                (*cuts.offset({
                    let place = &raw mut m;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *cuts.offset(i as isize);
            }
            i += 1;
        }
    }
    if n > 1 {
        (*cuts.offset({
            let place = &raw mut m;
            let old = *place;
            *place += 1;
            old
        } as isize)) = *cuts.offset((n - 1) as isize);
    }
    return m;
}

unsafe fn forward_span(mut u: V) -> V {
    if u.x < (-1e-09f64) || (fabs(u.x) <= 1e-09f64 && u.y < 0.0f64) {
        u = mul(u, -1i32 as f64);
    }
    return u;
}

unsafe fn choose_span(g: *mut Platform, bay: *mut JoistBay, work: *mut BayWork) -> V {
    if !(*bay).marker.is_null() {
        return forward_span(unit(vec((*bay).marker)));
    }
    let mut dirs: [V; 72] = [zeroed::<V>(); 72];
    let mut weight: [f64; 72] = [0.0; 72];
    let mut count0: i32 = 0;
    {
        let mut pc: *mut FloorPanel = (*bay).first;
        while !pc.is_null() {
            {
                let mut i: i32 = 0;
                'cycle2: while i < (*pc).n {
                    {
                        let delta: V = sub(
                            *(*pc).p.offset(((i + 1) % (*pc).n) as isize),
                            *(*pc).p.offset(i as isize),
                        );
                        let len: f64 = length(delta);
                        if len < 6.0f64 {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        let dir: V = forward_span(unit(delta));
                        let mut j: i32 = 0;
                        while (j < count0
                            && fabs(cross(*(&raw mut dirs as *mut V).offset(j as isize), dir))
                                >= 0.04998f64)
                        {
                            j += 1;
                        }
                        if j == count0 {
                            if (count0 >= ((size_of::<[V; 72]>() / size_of::<V>()) as i32)) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            (*(&raw mut dirs as *mut V).offset({
                                let place = &raw mut count0;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = dir;
                        }
                        *(&raw mut weight as *mut f64).offset(j as isize) += len;
                    }
                    i += 1;
                }
            }
            pc = (*pc).next;
        }
    }
    if count0 == 0 {
        (*(&raw mut dirs as *mut V).offset({
            let place = &raw mut count0;
            let old = *place;
            *place += 1;
            old
        } as isize)) = v(1.0f64, 0.0f64);
    }
    let mut choices: [V; 4] = [zeroed::<V>(); 4];
    let mut nc: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < 2 && i < count0 {
            {
                let mut best: i32 = 0;
                {
                    let mut j: i32 = 1;
                    while j < count0 {
                        if (*(&raw mut weight as *mut f64).offset(j as isize))
                            > (*(&raw mut weight as *mut f64).offset(best as isize)) + 1e-07f64
                        {
                            best = j;
                        }
                        j += 1;
                    }
                }
                (*(&raw mut weight as *mut f64).offset(best as isize)) = -1i32 as f64;
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            let u: V = if k != 0 {
                                forward_span(perp(*(&raw mut dirs as *mut V).offset(best as isize)))
                            } else {
                                (*(&raw mut dirs as *mut V).offset(best as isize))
                            };
                            let mut j: i32 = 0;
                            while (j < nc
                                && fabs(cross(*(&raw mut choices as *mut V).offset(j as isize), u))
                                    >= 0.04998f64)
                            {
                                j += 1;
                            }
                            if j == nc {
                                (*(&raw mut choices as *mut V).offset({
                                    let place = &raw mut nc;
                                    let old = *place;
                                    *place += 1;
                                    old
                                }
                                    as isize)) = u;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    let mut best_max: f64 = f64::INFINITY;
    let mut best_mean: f64 = f64::INFINITY;
    let mut chosen: V = v(1.0f64, 0.0f64);
    {
        let mut k: i32 = 0;
        while k < nc {
            {
                let u: V = *(&raw mut choices as *mut V).offset(k as isize);
                let axis: V = perp(u);
                let r: Range1 = bay_span(bay, axis);
                let step: f64 = fmax(6.0f64, (r.hi - r.lo) / 48.0f64);
                let mut longest: f64 = 0.0f64;
                let mut total: f64 = 0.0f64;
                let mut n: i32 = 0;
                {
                    let mut sample: i32 = 0;
                    'cycle9: while sample < 48 {
                        {
                            let t: f64 = r.lo + ((sample as f64) + 0.5f64) * step;
                            if t >= r.hi {
                                break 'cycle9;
                            }
                            let origin: V = mul(axis, t);
                            let m: i32 = bay_runs(bay, work, origin, u);
                            {
                                let mut j: i32 = 0;
                                while j < m {
                                    {
                                        let run: JoistRun = *(*work).runs.offset(j as isize);
                                        let c: i32 = cut_supports(
                                            g,
                                            origin,
                                            u,
                                            run.lo,
                                            run.hi,
                                            (*work).cuts,
                                            (*g).supports_n + 2,
                                        );
                                        {
                                            let mut i: i32 = 1;
                                            while i < c {
                                                {
                                                    let len: f64 = (*(*work)
                                                        .cuts
                                                        .offset(i as isize))
                                                        - (*(*work).cuts.offset((i - 1) as isize));
                                                    longest = fmax(longest, len);
                                                    total += len;
                                                    n += 1;
                                                }
                                                i += 1;
                                            }
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        sample += 1;
                    }
                }
                let mean: f64 = if n != 0 { (total / (n as f64)) } else { 0.0f64 };
                let key: f64 = round(longest / 3.0f64);
                if key < best_max || (key == best_max && mean < best_mean - 0.5f64) {
                    chosen = u;
                    best_max = key;
                    best_mean = mean;
                }
            }
            k += 1;
        }
    }
    return chosen;
}

unsafe fn prepare_bay(g: *mut Platform, bay: *mut JoistBay, work: *mut BayWork) {
    (*bay).marker = direction_line(g, bay);
    let dir: V = {
        let value = choose_span(g, bay, work);
        (*bay).dir = value;
        value
    };
    let angle: f64 = (atan2(dir.y, dir.x) * 180.0f64) / 3.141592653589793f64;
    (*bay).key = (round(fmod(angle + 360.0f64, 180.0f64)) as i32) % 180;
    (*bay).ref_ = bay_span(bay, perp(dir)).lo;
    let mut vertices: i32 = 0;
    {
        let mut pc: *mut FloorPanel = (*bay).first;
        while !pc.is_null() {
            {
                vertices += (*pc).n;
                {
                    let mut j: i32 = 0;
                    while j < (*pc).n {
                        (*bay).center += dot(*(*pc).p.offset(j as isize), dir);
                        j += 1;
                    }
                }
            }
            pc = (*pc).next;
        }
    }
    (*bay).center /= vertices as f64;
}

unsafe fn frame_joist_line(
    g: *mut Platform,
    bay: *mut JoistBay,
    work: *mut BayWork,
    padded: *mut Json,
    pos: f64,
    interior: bool,
    shifted: bool,
) {
    let u: V = (*bay).dir;
    let axis: V = perp(u);
    let mut holes: [Range1; 256] = [zeroed::<Range1>(); 256];
    let origin: V = mul(axis, pos);
    let n: i32 = bay_runs(bay, work, origin, u);
    {
        let mut i: i32 = 0;
        while i < n && !(*(*g).f).limited {
            {
                let r: JoistRun = *(*work).runs.offset(i as isize);
                let cuts: *mut f64 = (*work).cuts;
                let m: i32 = cut_supports(g, origin, u, r.lo, r.hi, cuts, (*g).supports_n + 2);
                {
                    let mut j: i32 = 1;
                    while j < m {
                        {
                            let mut a: f64 = *cuts.offset((j - 1) as isize);
                            let mut b: f64 = *cuts.offset(j as isize);
                            let side: f64 =
                                if (interior as i32) != 0 && (*g).lap != 0.0 && (j & 1) == 0 {
                                    (((if (shifted as i32) != 0 { (-1i32) } else { 1 }) as f64)
                                        * (*(*g).stock).width)
                                } else {
                                    0.0f64
                                };
                            let line: V = add(origin, mul(axis, side));
                            if j > 1 || r.first == PANEL_BEARING {
                                a -= (*g).lap;
                            }
                            if j + 1 < m || r.last == PANEL_BEARING {
                                b += (*g).lap;
                            }
                            let h: i32 = hole_gaps(
                                padded,
                                line,
                                u,
                                a,
                                b,
                                0.01f64,
                                &raw mut holes as *mut Range1,
                                ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
                            );
                            if (h >= ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32)) {
                                (*(*g).f).limited = true;
                                return;
                            }
                            let mut x: f64 = a;
                            {
                                let mut k: i32 = 0;
                                while k <= h {
                                    {
                                        let y: f64 = (if k < h {
                                            fmin(
                                                b,
                                                (*(&raw mut holes as *mut Range1)
                                                    .offset(k as isize))
                                                .lo,
                                            )
                                        } else {
                                            b
                                        });
                                        if y - x >= 6.0f64 {
                                            add_joist(
                                                g,
                                                add(line, mul(u, x)),
                                                add(line, mul(u, y)),
                                                if (*g).group == FRAME_FLOOR {
                                                    c"floor-joist".as_ptr().cast_mut()
                                                } else {
                                                    c"ceiling-joist".as_ptr().cast_mut()
                                                },
                                                0.0f64,
                                            );
                                        }
                                        if k < h {
                                            x = fmax(
                                                x,
                                                (*(&raw mut holes as *mut Range1)
                                                    .offset(k as isize))
                                                .hi,
                                            );
                                        }
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn block_between(
    g: *mut Platform,
    dir: V,
    axis: V,
    start: i32,
    prev_end: i32,
    mid: i32,
    end: i32,
    parity: i32,
    s0: f64,
    s1: f64,
) {
    let f: *mut HouseFrame = (*g).f;
    {
        let mut i: i32 = start;
        'cycle1: while i < prev_end {
            {
                let m: Timber = *(*f).items.offset(i as isize);
                let a: V = flat(m.a);
                let b: V = flat(m.b);
                if dist(a, b) <= 96.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let center: V = midpoint(a, b);
                {
                    let mut j: i32 = mid;
                    'cycle2: while j < end {
                        {
                            let other: Timber = *(*f).items.offset(j as isize);
                            let mut t: f64 = dot(center, dir);
                            if s1 - s0 > (*g).spacing * 1.6f64
                                || s1 - s0 < (*(*g).stock).width + 2.0f64
                                || t <= dot(flat(other.a), dir) + 1.0f64
                                || t >= dot(flat(other.b), dir) - 1.0f64
                            {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            t += if (parity & 1) != 0 {
                                0.75f64
                            } else {
                                (-0.75f64)
                            };
                            let x: V = position2(dir, axis, t, s0 + (*(*g).stock).width * 0.5f64);
                            let y: V = position2(dir, axis, t, s1 - (*(*g).stock).width * 0.5f64);
                            add_joist(g, x, y, c"blocking".as_ptr().cast_mut(), 1.5f64);
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

/* Set back only the outside edges crossed by the joists. Parallel
sides and the edge of an adjoining room do not take a rim board. */

unsafe fn rim_joists(g: *mut Platform, bay: *mut JoistBay) {
    if !(*g).rims {
        return;
    }
    {
        let mut pc: *mut FloorPanel = (*bay).first;
        while !pc.is_null() {
            {
                let n: i32 = (*pc).n;
                (*pc).inset =
                    (resize(null_mut::<c_void>(), ((n as usize) * size_of::<V>())) as *mut V);
                let base: *mut V = (resize(
                    null_mut::<c_void>(),
                    ((n as usize) * 2usize * size_of::<V>()),
                ) as *mut V);
                let dir: *mut V = base.offset(n as isize);
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < n {
                        {
                            let a: V = *(*pc).p.offset(i as isize);
                            let b: V = *(*pc).p.offset(((i + 1) % n) as isize);
                            let u: V = unit(sub(b, a));
                            (*dir.offset(i as isize)) = u;
                            (*base.offset(i as isize)) = a;
                            if ((*(*pc).kind.offset(i as isize)) != PANEL_BOUNDARY
                                || fabs(cross((*bay).dir, u)) < 0.5f64)
                            {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let off: V = mul(perp(u), 0.75f64);
                            (*base.offset(i as isize)) = add(a, mul(off, 2.0f64));
                            if dist(a, b) < 2.0f64 {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            let prev: V =
                                unit(sub(a, *(*pc).p.offset((((i + n) - 1) % n) as isize)));
                            let next: V = unit(sub(*(*pc).p.offset(((i + 2) % n) as isize), b));
                            let x: V = lines_meet(a, prev, add(a, off), u);
                            let y: V = lines_meet(b, next, add(b, off), u);
                            if dot(sub(y, x), u) > 1.0f64 {
                                add_joist(g, x, y, c"rim-joist".as_ptr().cast_mut(), 1.5f64);
                            }
                        }
                        i += 1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let j: i32 = ((i + n) - 1) % n;
                            let prev: V = add(
                                *base.offset(j as isize),
                                mul(
                                    *dir.offset(j as isize),
                                    dot(
                                        sub(*base.offset(i as isize), *base.offset(j as isize)),
                                        *dir.offset(j as isize),
                                    ),
                                ),
                            );
                            (*(*pc).inset.offset(i as isize)) = lines_meet(
                                prev,
                                *dir.offset(j as isize),
                                *base.offset(i as isize),
                                *dir.offset(i as isize),
                            );
                        }
                        i += 1;
                    }
                }
                free(base as *mut c_void);
            }
            pc = (*pc).next;
        }
    }
}

unsafe fn opening_in_bay(bay: *mut JoistBay, hole: *mut Json) -> bool {
    {
        let mut pc: *mut FloorPanel = (*bay).first;
        while !pc.is_null() {
            {
                let p: *mut V = if !(*pc).inset.is_null() {
                    (*pc).inset
                } else {
                    (*pc).p
                };
                {
                    let mut i: i32 = 0;
                    while i < count(hole) {
                        {
                            let a: V = xy(at(hole, i));
                            let b: V = xy(at(hole, (i + 1) % count(hole)));
                            if inside(a, p, (*pc).n) {
                                return true;
                            }
                            let ab: V = sub(b, a);
                            {
                                let mut j: i32 = 0;
                                while j < (*pc).n {
                                    {
                                        let x: V = *p.offset(j as isize);
                                        let y: V = *p.offset(((j + 1) % (*pc).n) as isize);
                                        let d: V = sub(y, x);
                                        if ((cross(ab, sub(x, a)) > 0.0f64) as i32)
                                            != ((cross(ab, sub(y, a)) > 0.0f64) as i32)
                                            && ((cross(d, sub(a, x)) > 0.0f64) as i32)
                                                != ((cross(d, sub(b, x)) > 0.0f64) as i32)
                                        {
                                            return true;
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
                    let mut i: i32 = 0;
                    while i < (*pc).n {
                        if in_outline(hole, *p.offset(i as isize)) {
                            return true;
                        }
                        i += 1;
                    }
                }
            }
            pc = (*pc).next;
        }
    }
    return false;
}

unsafe fn padded_opening(hole: *mut Json) -> *mut Json {
    let n: i32 = count(hole);
    let points: *mut V = (resize(
        null_mut::<c_void>(),
        ((n as usize) * 2usize * size_of::<V>()),
    ) as *mut V);
    let offset: *mut V = points.offset(n as isize);
    {
        let mut i: i32 = 0;
        while i < count(hole) {
            (*points.offset(i as isize)) = xy(at(hole, i));
            i += 1;
        }
    }
    if !offset_ring(points, n, -3i32 as f64, offset) {
        let sign: f64 = (if ring_area(points, n) > 0.0f64 {
            (-3i32)
        } else {
            3
        }) as f64;
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let a: V = *points.offset(i as isize);
                    let u: V = unit(sub(a, *points.offset((((i + n) - 1) % n) as isize)));
                    let d: V = unit(sub(*points.offset(((i + 1) % n) as isize), a));
                    (*offset.offset(i as isize)) =
                        lines_meet(add(a, mul(perp(u), sign)), u, add(a, mul(perp(d), sign)), d);
                }
                i += 1;
            }
        }
    }
    let ring: *mut Json = node(ARRAY);
    {
        let mut i: i32 = 0;
        while i < n {
            push(ring, point(*offset.offset(i as isize)));
            i += 1;
        }
    }
    free(points as *mut c_void);
    return ring;
}

unsafe fn trim_holes(
    g: *mut Platform,
    bay: *mut JoistBay,
    work: *mut BayWork,
    padded: *mut Json,
    trimmer: *mut f64,
    cap: i32,
) -> i32 {
    let mut n: i32 = 0;
    let dir: V = (*bay).dir;
    let axis: V = perp(dir);
    {
        let mut k: i32 = 0;
        'cycle1: while k < count((*g).holes) {
            {
                let hole: *mut Json = at((*g).holes, k);
                let slab: bool = flag(at(hole, 0), c"slab".as_ptr().cast_mut());
                if count(hole) < 3 || !opening_in_bay(bay, hole) {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                if count(hole) > 8192 {
                    (*(*g).f).limited = true;
                    break 'cycle1;
                }
                push(padded, padded_opening(hole));
                let sign: f64 = (if polygon_signed_area(hole) > 0.0f64 {
                    (-1i32)
                } else {
                    1
                }) as f64;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(hole) {
                        {
                            let a: V = xy(at(hole, j));
                            let b: V = xy(at(hole, (j + 1) % count(hole)));
                            let u: V = unit(sub(b, a));
                            if dist(a, b) < 6.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut side: i32 = 0;
                                while side < 2 {
                                    {
                                        let off: V =
                                            mul(perp(u), sign * (0.75f64 + (side as f64) * 1.5f64));
                                        if fabs(dot(dir, u)) > 0.7f64 {
                                            if n < cap {
                                                (*trimmer.offset({
                                                    let place = &raw mut n;
                                                    let old = *place;
                                                    *place += 1;
                                                    old
                                                }
                                                    as isize)) = dot(add(a, off), axis);
                                            } else {
                                                (*(*g).f).limited = true;
                                            }
                                        } else {
                                            let start: V = add(a, off);
                                            let m: i32 = bay_runs(bay, work, start, u);
                                            {
                                                let mut i: i32 = 0;
                                                while i < m {
                                                    {
                                                        let lo: f64 = fmax(
                                                            0.0f64,
                                                            (*(*work).runs.offset(i as isize)).lo,
                                                        );
                                                        let hi: f64 = fmin(
                                                            dist(a, b),
                                                            (*(*work).runs.offset(i as isize)).hi,
                                                        );
                                                        if hi - lo
                                                            > (if (slab as i32) != 0 {
                                                                6.0f64
                                                            } else {
                                                                0.75f64
                                                            })
                                                        {
                                                            add_joist(
                                                                g,
                                                                add(start, mul(u, lo - 0.01f64)),
                                                                add(start, mul(u, hi + 0.01f64)),
                                                                c"hole-header".as_ptr().cast_mut(),
                                                                1.5f64,
                                                            );
                                                        }
                                                    }
                                                    i += 1;
                                                }
                                            }
                                        }
                                    }
                                    side += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    n = sort_offsets(trimmer, n);
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let origin: V = mul(axis, *trimmer.offset(i as isize));
                let m: i32 = bay_runs(bay, work, origin, dir);
                {
                    let mut j: i32 = 0;
                    while j < m {
                        add_joist(
                            g,
                            add(origin, mul(dir, (*(*work).runs.offset(j as isize)).lo)),
                            add(origin, mul(dir, (*(*work).runs.offset(j as isize)).hi)),
                            c"trimmer-joist".as_ptr().cast_mut(),
                            1.5f64,
                        );
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return n;
}

unsafe fn frame_bay(
    mut g: Platform,
    bay: *mut JoistBay,
    work: *mut BayWork,
    ref_: f64,
    parity: i32,
) {
    let marker: *mut Json = (*bay).marker;
    if !marker.is_null() {
        if (*text(marker, c"size".as_ptr().cast_mut()) as i32) != 0
            && !is(
                marker,
                c"size".as_ptr().cast_mut(),
                c"auto".as_ptr().cast_mut(),
            )
        {
            g.stock = lumber(text(marker, c"size".as_ptr().cast_mut()));
        }
        if num(marker, c"spacing".as_ptr().cast_mut()) >= 4.0f64 {
            g.spacing = clamp(num(marker, c"spacing".as_ptr().cast_mut()), 4.0f64, 96.0f64);
        }
    }
    let base: f64 = num(g.owner, c"elevation".as_ptr().cast_mut())
        - num(g.owner, c"floorThickness".as_ptr().cast_mut());
    if g.group == FRAME_FLOOR {
        g.z = fmax(
            base,
            num(g.owner, c"elevation".as_ptr().cast_mut()) - 0.75f64 - (*g.stock).depth,
        ) + (*g.stock).depth * 0.5f64;
    } else {
        g.z += (*g.stock).depth * 0.5f64;
    }
    let dir: V = (*bay).dir;
    let axis: V = perp(dir);
    rim_joists(&raw mut g, bay);
    let span: Range1 = bay_span(bay, axis);
    let positions: *mut f64 =
        (resize(null_mut::<c_void>(), 8192usize * size_of::<f64>()) as *mut f64);
    let mut trimmer: [f64; 512] = [0.0; 512];
    let n: i32 = layout_positions(span, g.spacing, (*g.stock).width, ref_, positions, 8192);
    if n >= 8192 {
        (*g.f).limited = true;
    }
    let padded: *mut Json = node(ARRAY);
    let trim: i32 = trim_holes(
        &raw mut g,
        bay,
        work,
        padded,
        &raw mut trimmer as *mut f64,
        ((size_of::<[f64; 512]>() / size_of::<f64>()) as i32),
    );
    let mut prev: i32 = -1i32;
    let mut prev_end: i32 = -1i32;
    let mut placed: i32 = 0;
    let mut longest: f64 = 0.0f64;
    let mut prev_pos: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < n && !(*g.f).limited {
            {
                let mut t: f64 = *positions.offset(i as isize);
                let mut skip: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < trim {
                        if (fabs(t - (*(&raw mut trimmer as *mut f64).offset(j as isize)))
                            < (*g.stock).width + 0.25f64)
                        {
                            skip = true;
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
                if skip {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let interior: bool = fmin(t - span.lo, span.hi - t) > (*g.stock).width * 1.5f64;
                let shifted: bool = (interior as i32) != 0 && g.lap != 0.0 && (parity & 1) != 0;
                if shifted {
                    t += (*g.stock).width;
                }
                let before: i32 = (*g.f).n;
                frame_joist_line(&raw mut g, bay, work, padded, t, interior, shifted);
                let end: i32 = (*g.f).n;
                if end == before {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = before;
                    while j < end {
                        longest = fmax(longest, timber_length((*g.f).items.offset(j as isize)));
                        j += 1;
                    }
                }
                if (g.blocks as i32) != 0 && prev >= 0 {
                    block_between(
                        &raw mut g,
                        dir,
                        axis,
                        prev,
                        prev_end,
                        before,
                        end,
                        placed - 1,
                        prev_pos,
                        t,
                    );
                }
                prev = before;
                prev_end = end;
                prev_pos = t;
                placed += 1;
            }
            i += 1;
        }
    }
    drop(padded);
    free(positions as *mut c_void);
    if marker.is_null() && prev >= 0 {
        let pc: *mut FloorPanel = (*bay).largest;
        let mut center: V = zeroed::<V>();
        let region: *mut Json = node(ARRAY);
        {
            let mut j: i32 = 0;
            while j < (*pc).n {
                {
                    center = add(
                        center,
                        mul(*(*pc).p.offset(j as isize), 1.0f64 / ((*pc).n as f64)),
                    );
                    push(region, point(*(*pc).p.offset(j as isize)));
                }
                j += 1;
            }
        }
        if !inside(center, (*pc).p, (*pc).n) {
            center = polygon_label((*pc).p, (*pc).n, ring_area((*pc).p, (*pc).n));
        }
        let mut note: FrameNote = FrameNote {
            pos: center,
            u: dir,
            length: clamp(longest * 0.6f64, 24.0f64, 120.0f64),
            level: g.level,
            parent: g.owner,
            group: g.group,
            ..zeroed()
        };
        snprintf(
            &raw mut note.label as *mut i8,
            size_of::<[i8; 96]>(),
            c"%s%s @ %g\" O.C.".as_ptr().cast_mut(),
            (*g.stock).size,
            if g.group == FRAME_CEILING {
                c" CJ".as_ptr().cast_mut()
            } else {
                c"".as_ptr().cast_mut()
            },
            g.spacing,
        );
        frame_note(g.f, note, region);
        drop(region);
    }
}

/* A wall can remain a single object at a T. Read the sloped top at each
piece start, including stems that do not divide the room. */

unsafe fn stretch_height(p: *mut Json, e: Stretch, highest: bool) -> f64 {
    let w: *mut Json = e.wall;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    let first: f64 = dist(e.a, pt(w, c"a".as_ptr().cast_mut()));
    let last: f64 = dist(e.b, pt(w, c"a".as_ptr().cast_mut()));
    let mut h: f64 = wall_top(w, first);
    if get(w, c"heightB".as_ptr().cast_mut()).is_null() {
        return h;
    }
    let dir: V = unit(vec(w));
    {
        let mut k: i32 = 0;
        'cycle1: while k < count(walls) {
            {
                let stem: *mut Json = at(walls, k);
                if stem == w
                    || !is(
                        stem,
                        c"levelId".as_ptr().cast_mut(),
                        text(w, c"levelId".as_ptr().cast_mut()),
                    )
                {
                    {
                        k += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while j < 2 {
                        {
                            let delta: V = sub(
                                pt(
                                    stem,
                                    if j != 0 {
                                        c"b".as_ptr().cast_mut()
                                    } else {
                                        c"a".as_ptr().cast_mut()
                                    },
                                ),
                                pt(w, c"a".as_ptr().cast_mut()),
                            );
                            let x: f64 = dot(delta, dir);
                            if x > first + 0.01f64
                                && x < last - 0.01f64
                                && fabs(cross(dir, delta)) < 0.05f64
                            {
                                let top: f64 = wall_top(w, x);
                                h = if (highest as i32) != 0 {
                                    fmax(h, top)
                                } else {
                                    fmin(h, top)
                                };
                            }
                        }
                        j += 1;
                    }
                }
            }
            k += 1;
        }
    }
    return h;
}

unsafe fn joist_height(p: *mut Json, l: *mut Json, faces: *mut Faces, index: i32) -> f64 {
    let mut h: f64 = ceiling_base(faces, index, num(l, c"height".as_ptr().cast_mut()));
    if index < 0 || index >= (*faces).n {
        return h;
    }
    let r: Room = *(*faces).room.offset(index as isize);
    if num(
        get(r.tag, c"ceiling".as_ptr().cast_mut()),
        c"height".as_ptr().cast_mut(),
    ) > 0.0f64
    {
        return h;
    }
    {
        let mut j: i32 = 0;
        while j < r.n && !r.edges.is_null() {
            {
                let e: Stretch = *(*faces)
                    .edge
                    .offset(((*r.edges.offset(j as isize)) / 2) as isize);
                if !get(e.wall, c"heightB".as_ptr().cast_mut()).is_null()
                    && (framed_wall(p, e.wall) as i32) != 0
                {
                    h = fmin(h, stretch_height(p, e, false));
                }
            }
            j += 1;
        }
    }
    return h;
}

unsafe fn platform_group(
    f: *mut HouseFrame,
    p: *mut Json,
    l: *mut Json,
    lines: *mut Json,
    holes: *mut Json,
    below: *mut Json,
    ceiling: bool,
    height: f64,
) {
    let s: *mut Json = settings(p);
    let cfg: *mut Json = get(l, c"framing".as_ptr().cast_mut());
    let mut bear: *mut i8 = text(
        cfg,
        if (ceiling as i32) != 0 {
            c"ceilingBear".as_ptr().cast_mut()
        } else {
            c"floorBear".as_ptr().cast_mut()
        },
    );
    if (*bear) == 0 {
        bear = text(s, c"bearJoists".as_ptr().cast_mut());
    }
    let mut g: Platform = Platform {
        p: p,
        level: if !ceiling && !below.is_null() {
            below
        } else {
            l
        },
        owner: l,
        holes: holes,
        f: f,
        stock: joist_stock(p, l, ceiling),
        spacing: clamp(
            number(
                cfg,
                if (ceiling as i32) != 0 {
                    c"ceilingSpacing".as_ptr().cast_mut()
                } else {
                    c"floorSpacing".as_ptr().cast_mut()
                },
                number(s, c"joistSpacing".as_ptr().cast_mut(), 16.0f64),
            ),
            8.0f64,
            48.0f64,
        ),
        lap: (if strcmp(bear, c"butt".as_ptr().cast_mut()) == 0 {
            0
        } else {
            4
        }) as f64,
        group: if (ceiling as i32) != 0 {
            FRAME_CEILING
        } else {
            FRAME_FLOOR
        },
        rims: !ceiling
            && (option(
                cfg,
                c"rims".as_ptr().cast_mut(),
                option(s, c"rimJoists".as_ptr().cast_mut(), true),
            ) as i32)
                != 0,
        blocks: !ceiling
            && (option(
                cfg,
                c"blocking".as_ptr().cast_mut(),
                option(s, c"midspanBlocking".as_ptr().cast_mut(), true),
            ) as i32)
                != 0,
        ref_: option(
            cfg,
            if (ceiling as i32) != 0 {
                c"ceilingRef".as_ptr().cast_mut()
            } else {
                c"floorRef".as_ptr().cast_mut()
            },
            flag(s, c"floorFramingRef".as_ptr().cast_mut()),
        ),
        ..zeroed()
    };
    find_supports(&raw mut g, !ceiling && below.is_null());
    let panels: *mut FloorPanel = (resize(
        null_mut::<c_void>(),
        ((PANEL_LIMIT as usize) * size_of::<FloorPanel>()),
    ) as *mut FloorPanel);
    let bays: *mut JoistBay = (resize(
        null_mut::<c_void>(),
        ((PANEL_LIMIT as usize) * size_of::<JoistBay>()),
    ) as *mut JoistBay);
    let mut work: BayWork = zeroed::<BayWork>();
    let mut pieces: i32 = 0;
    let n: i32 = panel_groups(
        &raw mut g,
        lines,
        panels,
        bays,
        &raw mut work,
        &raw mut pieces,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            prepare_bay(&raw mut g, bays.offset(i as isize), &raw mut work);
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n && !(*f).limited {
            {
                let bay: *mut JoistBay = bays.offset(i as isize);
                let mut ref_: f64 = (*bay).ref_;
                let mut parity: i32 = 0;
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < n {
                        {
                            if i == j || (*bay).key != (*bays.offset(j as isize)).key {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            ref_ = fmin(ref_, (*bays.offset(j as isize)).ref_);
                            if ((*bays.offset(j as isize)).center < (*bay).center - 0.01f64
                                || (fabs((*bays.offset(j as isize)).center - (*bay).center)
                                    <= 0.01f64
                                    && j < i))
                            {
                                parity += 1;
                            }
                        }
                        j += 1;
                    }
                }
                if g.ref_ {
                    ref_ = dot(g.reference, perp((*bay).dir));
                }
                if ceiling {
                    g.z = num(l, c"elevation".as_ptr().cast_mut()) + height;
                }
                frame_bay(g, bay, &raw mut work, ref_, parity);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < pieces {
            free_panel(*panels.offset(i as isize));
            i += 1;
        }
    }
    free(work.hits as *mut c_void);
    free(work.runs as *mut c_void);
    free(work.cuts as *mut c_void);
    free(panels as *mut c_void);
    free(bays as *mut c_void);
    free(g.supports as *mut c_void);
    drop(lines);
    drop(holes);
}

unsafe fn platform_frame(
    f: *mut HouseFrame,
    p: *mut Json,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
    ceiling: bool,
) {
    if (*faces).n == 0 || (!ceiling && !floor_enabled(p, l, index)) {
        return;
    }
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let above: *mut Json = at(levels, index + 1);
    let below: *mut Json = at(levels, index - 1);
    let groups: *mut Json = node(ARRAY);
    let mut upper: Faces = zeroed::<Faces>();
    if (ceiling as i32) != 0 && !above.is_null() {
        upper = detect(p, id(above));
    }
    {
        let mut j: i32 = 0;
        'cycle1: while j < (*faces).n {
            {
                let r: Room = *(*faces).room.offset(j as isize);
                let kind: *mut i8 = room_kind(app.lib, p, r.tag);
                if strcmp(kind, c"exterior".as_ptr().cast_mut()) == 0
                    || strcmp(kind, c"open-below".as_ptr().cast_mut()) == 0
                    || (is(
                        r.tag,
                        c"type".as_ptr().cast_mut(),
                        c"deck".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if ceiling {
                    if (flag(r.tag, c"foundationAuto".as_ptr().cast_mut()) as i32) != 0
                        && (is(
                            r.tag,
                            c"name".as_ptr().cast_mut(),
                            c"Garage Slab".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    if strcmp(kind, c"attic".as_ptr().cast_mut()) == 0
                        || (is(
                            get(r.tag, c"ceiling".as_ptr().cast_mut()),
                            c"type".as_ptr().cast_mut(),
                            c"cathedral".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                        || (is(
                            get(r.tag, c"ceiling".as_ptr().cast_mut()),
                            c"type".as_ptr().cast_mut(),
                            c"vaulted".as_ptr().cast_mut(),
                        ) as i32)
                            != 0
                    {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    let k: i32 = if !upper.room.is_null() {
                        room_at(&raw mut upper, r.label)
                    } else {
                        (-1i32)
                    };
                    if k >= 0
                        && !(strcmp(
                            room_kind(app.lib, p, (*upper.room.offset(k as isize)).tag),
                            c"open-below".as_ptr().cast_mut(),
                        ) == 0)
                    {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                    if is(
                        roof_at(p, id(l), r.label, null_mut::<i8>()),
                        c"framing".as_ptr().cast_mut(),
                        c"trusses".as_ptr().cast_mut(),
                    ) {
                        {
                            j += 1;
                            continue 'cycle1;
                        }
                    }
                } else if !floored_room(p, r, index) {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                let ring: *mut Json = platform_ring(p, l, faces, r);
                if ring.is_null() {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                if !ceiling {
                    (*f).subfloor += fabs(polygon_signed_area(ring));
                }
                let height: f64 = if (ceiling as i32) != 0 {
                    joist_height(p, l, faces, j)
                } else {
                    0.0f64
                };
                let mut group: *mut Json = null_mut::<Json>();
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(groups) {
                        if fabs(num(at(groups, k), c"height".as_ptr().cast_mut()) - height)
                            < 0.01f64
                        {
                            group = at(groups, k);
                            break 'cycle2;
                        }
                        k += 1;
                    }
                }
                if group.is_null() {
                    group = push(groups, node(OBJECT));
                    setnum(group, c"height".as_ptr().cast_mut(), height);
                }
                push(ensure(group, c"rings".as_ptr().cast_mut(), ARRAY), ring);
            }
            j += 1;
        }
    }
    free_faces(&raw mut upper);
    {
        let mut i: i32 = 0;
        'cycle3: while i < count(groups) {
            {
                let group: *mut Json = at(groups, i);
                let mut holes: *mut Json = (if (ceiling as i32) != 0 {
                    null_mut::<Json>()
                } else {
                    stair_openings(p, index)
                });
                if holes.is_null() {
                    holes = node(ARRAY);
                }
                if !ceiling
                    && (flag(
                        get(p, c"foundation".as_ptr().cast_mut()),
                        c"built".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    && site_floor(p) == l
                {
                    {
                        let mut j: i32 = 0;
                        'cycle4: while j < (*faces).n {
                            {
                                let r: Room = *(*faces).room.offset(j as isize);
                                if r.edges.is_null()
                                    || !(strcmp(
                                        room_kind(app.lib, p, r.tag),
                                        c"garage".as_ptr().cast_mut(),
                                    ) == 0)
                                {
                                    {
                                        j += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let slab: *mut Json = push(holes, node(ARRAY));
                                {
                                    let mut k: i32 = 0;
                                    while k < r.n {
                                        {
                                            let edge: i32 = *r.edges.offset(k as isize);
                                            let e: Stretch =
                                                *(*faces).edge.offset((edge / 2) as isize);
                                            push(
                                                slab,
                                                point(if (edge & 1) != 0 { e.b } else { e.a }),
                                            );
                                        }
                                        k += 1;
                                    }
                                }
                                setbool(at(slab, 0), c"slab".as_ptr().cast_mut(), true);
                            }
                            j += 1;
                        }
                    }
                }
                platform_group(
                    f,
                    p,
                    l,
                    copy(get(group, c"rings".as_ptr().cast_mut())),
                    holes,
                    below,
                    ceiling,
                    num(group, c"height".as_ptr().cast_mut()),
                );
                if (*f).limited {
                    break 'cycle3;
                }
            }
            i += 1;
        }
    }
    drop(groups);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PitchFrame {
    pub o: *mut Json,
    pub ring: *mut Json,
    pub stock: *mut Lumber,
    pub u: V,
    pub t: V,
    pub slope: f64,
    pub secant: f64,
    pub drop: f64,
    pub truss: bool,
}
unsafe fn pitch_frame(r: *mut Json) -> PitchFrame {
    let u: V = unit(pt(r, c"up".as_ptr().cast_mut()));
    let mut t: V = perp(u);
    if dot(
        t,
        sub(
            pt(r, c"baseB".as_ptr().cast_mut()),
            pt(r, c"baseA".as_ptr().cast_mut()),
        ),
    ) < 0.0f64
    {
        t = mul(t, -1i32 as f64);
    }
    let slope: f64 = num(r, c"pitch".as_ptr().cast_mut()) / 12.0f64;
    let secant: f64 = hypot(1.0f64, slope);
    let thickness: f64 = num(r, c"thickness".as_ptr().cast_mut());
    let mut stock: *mut Lumber = lumber(c"2x8".as_ptr().cast_mut());
    if num(r, c"rafterDepth".as_ptr().cast_mut()) > 1.0f64 {
        stock = stock_depth(num(r, c"rafterDepth".as_ptr().cast_mut()));
    } else if thickness > 0.0f64 {
        stock = lumber(c"2x12".as_ptr().cast_mut());
        while stock > lumber(c"2x6".as_ptr().cast_mut())
            && (*stock).depth > thickness / secant - 1.0f64
        {
            stock = stock.sub(1);
        }
    }
    return PitchFrame {
        o: r,
        ring: get(r, c"outline".as_ptr().cast_mut()),
        stock: stock,
        u: u,
        t: t,
        slope: slope,
        secant: secant,
        drop: fmax(0.0f64, thickness - (*stock).depth * secant),
        truss: (is(
            r,
            c"framing".as_ptr().cast_mut(),
            c"trusses".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && slope > 0.05f64,
    };
}

unsafe fn rafter_top(g: PitchFrame, pos: V) -> f64 {
    return roof_z(g.o, pos) - g.drop;
}

unsafe fn on_slope(g: PitchFrame, x: f64, y: f64) -> V {
    return position2(g.t, g.u, x, y);
}

unsafe fn specified_size(o: *mut Json, key: *mut i8, fallback: *mut i8) -> *mut Lumber {
    let size: *mut i8 = text(o, key);
    return lumber(
        if (*size as i32) != 0 && !(strcmp(size, c"auto".as_ptr().cast_mut()) == 0) {
            size
        } else {
            fallback
        },
    );
}

unsafe fn frame_plate(p: *mut Json, l: *mut Json, mut known: *mut Faces) -> f64 {
    let mut owned: Faces = zeroed::<Faces>();
    if known.is_null() {
        owned = detect(p, id(l));
        known = &raw mut owned;
    }
    let mut h: f64 = 0.0f64;
    {
        let mut j: i32 = 0;
        while j < (*known).edges {
            {
                let e: Stretch = *(*known).edge.offset(j as isize);
                if (((e.left < 0) as i32) != ((e.right < 0) as i32)) {
                    h = fmax(h, stretch_height(p, e, true));
                }
            }
            j += 1;
        }
    }
    free_faces(&raw mut owned);
    return num(l, c"elevation".as_ptr().cast_mut())
        + (if h > 0.0f64 {
            h
        } else {
            number(l, c"height".as_ptr().cast_mut(), 96.0f64)
        });
}

unsafe fn web_member(f: *mut HouseFrame, mut m: Timber, dir: V, a: V, b: V, ya: f64, yb: f64) {
    if hypot(dist(a, b), ya - yb) < 3.0f64 {
        return;
    }
    m.role = c"truss-web".as_ptr().cast_mut();
    m.chord = null_mut::<i8>();
    (*(&raw mut m.label as *mut i8).offset(0isize)) = 0 as i8;
    m.span = 0.0f64;
    m.plumb = false;
    m.a = here3(a, ya);
    m.b = here3(b, yb);
    m.axis = normalized(normal3(
        here3(perp(dir), 0.0f64),
        plus(m.b, times(m.a, -1i32 as f64)),
    ));
    if m.axis.y < 0.0f64 {
        m.axis = times(m.axis, -1i32 as f64);
    }
    frame_add(f, m);
}

unsafe fn truss_label(m: *mut Timber, kind: *mut i8, span: f64, pitch: f64) {
    (*m).span = span;
    let total: i32 = clamp(round(span), 0.0f64, 10000000.0f64) as i32;
    let mut rem: [i8; 12] = [0; 12];
    let mut tail: [i8; 32] = [
        32i8, 40, 100, 114, 97, 119, 110, 41, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0,
    ];
    if (total % 12) != 0 {
        snprintf(
            &raw mut rem as *mut i8,
            size_of::<[i8; 12]>(),
            c"-%d\"".as_ptr().cast_mut(),
            total % 12,
        );
    }
    if pitch >= 0.0f64 {
        snprintf(
            &raw mut tail as *mut i8,
            size_of::<[i8; 32]>(),
            c", %g/12".as_ptr().cast_mut(),
            round(pitch * 100.0f64) / 100.0f64,
        );
    }
    snprintf(
        &raw mut (*m).label as *mut i8,
        size_of::<[i8; 80]>(),
        c"%s, %d'%s span%s".as_ptr().cast_mut(),
        kind,
        total / 12,
        &raw mut rem as *mut i8,
        &raw mut tail as *mut i8,
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct RoofLayout {
    pub plane: PitchFrame,
    pub l: *mut Json,
    pub s: *mut Json,
    pub f: *mut HouseFrame,
    pub edges: *mut RoofLine,
    pub n: i32,
    pub plate: f64,
    pub spacing: f64,
    pub ridge: bool,
    pub fascia: bool,
}
unsafe fn roof_end(layout: RoofLayout, q: V) -> *mut RoofLine {
    {
        let mut i: i32 = 0;
        'cycle1: while i < layout.n {
            {
                let e: *mut RoofLine = layout.edges.offset(i as isize);
                if (*e).plane != layout.plane.o && (*e).other != layout.plane.o {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let d: V = sub((*e).b, (*e).a);
                let t: f64 = clamp(
                    dot(sub(q, (*e).a), d) / fmax(0.0001f64, dot(d, d)),
                    0.0f64,
                    1.0f64,
                );
                if dist(q, interpolate((*e).a, (*e).b, t)) < 0.05f64 {
                    return e;
                }
            }
            i += 1;
        }
    }
    return null_mut::<RoofLine>();
}

unsafe fn end_cut(layout: RoofLayout, e: *mut RoofLine) -> f64 {
    if e.is_null() {
        return 0.0f64;
    }
    if (*e).kind == EDGE_RIDGE || (*e).kind == EDGE_TOP {
        return if (layout.plane.truss as i32) != 0 || !layout.ridge {
            0.0f64
        } else {
            0.75f64
        };
    }
    if (*e).kind == EDGE_EAVE {
        return if (layout.fascia as i32) != 0 {
            1.5f64
        } else {
            0.0f64
        };
    }
    if (*e).kind == EDGE_HIP || (*e).kind == EDGE_VALLEY {
        return 0.75f64
            / fmax(
                0.2f64,
                fabs(cross(layout.plane.u, unit(sub((*e).b, (*e).a)))),
            );
    }
    return 0.0f64;
}

unsafe fn tie_rafters(layout: RoofLayout, other: *mut Json, mut x: f64, peak: f64) {
    let g: PitchFrame = layout.plane;
    let partner: PitchFrame = pitch_frame(other);
    if g.slope < 1e-06f64 || strcmp(id(g.o), id(other)) >= 0 {
        return;
    }
    x += 1.5f64;
    let base: f64 = dot(pt(g.o, c"baseA".as_ptr().cast_mut()), g.u);
    let a: V = on_slope(g, x, base);
    let high: f64 = rafter_top(g, on_slope(g, x, peak));
    let rise: f64 = high - rafter_top(g, a);
    let mut y: f64 = high - fmax(rise / 3.0f64, 16.0f64);
    let slope: f64 = partner.slope * dot(partner.u, g.u);
    if rise < 36.0f64 || slope > (-0.0001f64) {
        return;
    }
    let start: f64 = base + (y - rafter_top(g, a)) / g.slope;
    let finish: f64 = base + (y - rafter_top(partner, a)) / slope;
    if finish - start < 24.0f64 {
        return;
    }
    y -= 2.75f64;
    frame_add(
        layout.f,
        board(
            layout.l,
            g.o,
            FRAME_ROOF,
            c"collar-tie".as_ptr().cast_mut(),
            lumber(c"2x6".as_ptr().cast_mut()),
            on_slope(g, x, start),
            on_slope(g, x, finish),
            y,
            y,
        ),
    );
}

unsafe fn truss_half(
    layout: RoofLayout,
    mut m: Timber,
    other: *mut Json,
    x: f64,
    low: f64,
    peak: f64,
) {
    let g: PitchFrame = layout.plane;
    let base: f64 = dot(pt(g.o, c"baseA".as_ptr().cast_mut()), g.u);
    let bc: f64 = layout.plate + m.depth;
    let below: f64 = rafter_top(g, on_slope(g, x, base)) - m.depth * g.secant;
    let raised: bool = below > bc;
    let heel: f64 = fmax(fmax(low + 1.5f64, base), base + (bc - below) / g.slope);
    let run: f64 = peak - heel;
    if run < 24.0f64 {
        return;
    }
    let first: bool = other.is_null() || strcmp(id(g.o), id(other)) < 0;
    m.a = here3(on_slope(g, x, heel), bc - m.depth * 0.5f64);
    m.b = here3(on_slope(g, x, peak), m.a.y);
    m.chord = c"bottom".as_ptr().cast_mut();
    m.axis = up;
    m.plumb = false;
    if first {
        truss_label(
            &raw mut m,
            if !other.is_null() {
                c"Common truss".as_ptr().cast_mut()
            } else {
                c"Mono/jack truss".as_ptr().cast_mut()
            },
            if !other.is_null() {
                (2.0f64 * run)
            } else {
                run
            },
            g.slope * 12.0f64,
        );
    }
    frame_add(layout.f, m);
    let mut ab: [[f64; 2]; 3] = [[0.0; 2]; 3];
    let mut n: i32 = 0;
    if raised {
        (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(0isize)) = {
            let value = heel + 0.75f64;
            (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(1isize)) =
                value;
            value
        };
        n += 1;
    }
    if other.is_null() {
        (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(0isize)) = {
            let value = peak - 0.75f64;
            (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(1isize)) =
                value;
            value
        };
        n += 1;
        if run > 120.0f64 {
            (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(0isize)) =
                peak - 0.75f64;
            (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(1isize)) =
                heel + run * 0.5f64;
            n += 1;
        }
    } else if run <= 96.0f64 {
        if first {
            (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(0isize)) = {
                let value = peak;
                (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(1isize)) =
                    value;
                value
            };
            n += 1;
        }
    } else {
        (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(0isize)) =
            heel + (2.0f64 * run) / 3.0f64;
        (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(1isize)) =
            heel + run * 0.5f64;
        n += 1;
        (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(0isize)) =
            heel + (2.0f64 * run) / 3.0f64;
        (*((&raw mut ab as *mut [f64; 2]).offset(n as isize) as *mut f64).offset(1isize)) =
            peak - 1.0f64;
        n += 1;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = on_slope(
                    g,
                    x,
                    *((&raw mut ab as *mut [f64; 2]).offset(i as isize) as *mut f64).offset(0isize),
                );
                let b: V = on_slope(
                    g,
                    x,
                    *((&raw mut ab as *mut [f64; 2]).offset(i as isize) as *mut f64).offset(1isize),
                );
                web_member(
                    layout.f,
                    m,
                    g.u,
                    a,
                    b,
                    bc,
                    below
                        + ((*((&raw mut ab as *mut [f64; 2]).offset(i as isize) as *mut f64)
                            .offset(1isize))
                            - base)
                            * g.slope,
                );
            }
            i += 1;
        }
    }
}

unsafe fn rafter_interval(layout: RoofLayout, x: f64, lo: f64, hi: f64, index: i32) {
    let g: PitchFrame = layout.plane;
    let e0: *mut RoofLine = roof_end(layout, on_slope(g, x, lo));
    let e1: *mut RoofLine = roof_end(layout, on_slope(g, x, hi));
    let start: f64 = lo + end_cut(layout, e0);
    let end: f64 = hi - end_cut(layout, e1);
    if end - start < 6.0f64 {
        return;
    }
    let mut other: *mut Json = if !e1.is_null() && (*e1).kind == EDGE_RIDGE {
        (if (*e1).plane == g.o {
            (*e1).other
        } else {
            (*e1).plane
        })
    } else {
        null_mut::<Json>()
    };
    if !other.is_null() && dot(g.u, unit(pt(other, c"up".as_ptr().cast_mut()))) > (-0.5f64) {
        other = null_mut::<Json>();
    }
    let stock: *mut Lumber = if (g.truss as i32) != 0 {
        specified_size(
            layout.s,
            c"trussChord".as_ptr().cast_mut(),
            c"2x4".as_ptr().cast_mut(),
        )
    } else {
        g.stock
    };
    let a: V = on_slope(g, x, start);
    let b: V = on_slope(g, x, end);
    let delta: f64 = (*stock).depth * g.secant * 0.5f64;
    let mut m: Timber = board(
        layout.l,
        g.o,
        FRAME_ROOF,
        if (g.truss as i32) != 0 {
            c"truss-chord".as_ptr().cast_mut()
        } else {
            c"rafter".as_ptr().cast_mut()
        },
        stock,
        a,
        b,
        rafter_top(g, a) - delta,
        rafter_top(g, b) - delta,
    );
    if g.truss {
        m.chord = c"top".as_ptr().cast_mut();
    }
    frame_add(layout.f, m);
    if index < 0 {
        return;
    }
    if g.truss {
        if !e0.is_null() && (*e0).kind == EDGE_EAVE {
            truss_half(
                layout,
                m,
                other,
                x,
                lo,
                if !other.is_null() { hi } else { end },
            );
        }
    } else if !other.is_null()
        && (index % (fmax(1.0f64, round(48.0f64 / layout.spacing)) as i32)) == 0
        && (option(layout.s, c"collarTies".as_ptr().cast_mut(), true) as i32) != 0
    {
        tie_rafters(layout, other, x, hi);
    }
}

unsafe fn rafter_line(layout: RoofLayout, x: f64, index: i32, target: f64) {
    let g: PitchFrame = layout.plane;
    let origin: V = mul(g.t, x);
    let mut spans: [Range1; 256] = [zeroed::<Range1>(); 256];
    let mut cuts: [Range1; 256] = [zeroed::<Range1>(); 256];
    let n: i32 = ring_spans(
        g.ring,
        origin,
        g.u,
        -10000000.0f64,
        10000000.0f64,
        &raw mut spans as *mut Range1,
        ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
    );
    {
        let mut i: i32 = 0;
        while i < n && !(*layout.f).limited {
            {
                let r: Range1 = *(&raw mut spans as *mut Range1).offset(i as isize);
                let k: i32 = hole_gaps(
                    roof_openings(g.o),
                    origin,
                    g.u,
                    r.lo,
                    r.hi,
                    3.0f64,
                    &raw mut cuts as *mut Range1,
                    ((size_of::<[Range1; 256]>() / size_of::<Range1>()) as i32),
                );
                let mut cursor: f64 = r.lo;
                {
                    let mut j: i32 = 0;
                    while j <= k {
                        {
                            let end: f64 = if j == k {
                                r.hi
                            } else {
                                fmin(
                                    (*(&raw mut cuts as *mut Range1).offset(j as isize)).lo,
                                    r.hi,
                                )
                            };
                            if end - cursor >= 6.0f64 {
                                rafter_interval(layout, x, cursor, end, index);
                            }
                            if j < k {
                                cursor = fmax(
                                    cursor,
                                    (*(&raw mut cuts as *mut Range1).offset(j as isize)).hi,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                if (index < 0
                    && !g.truss
                    && (option(layout.s, c"lookouts".as_ptr().cast_mut(), true) as i32) != 0
                    && fabs(target - x) > 7.5f64)
                {
                    let dx: f64 = if target > x { 0.75f64 } else { (-0.75f64) };
                    let spacing: f64 = clamp(
                        number(layout.s, c"lookoutSpacing".as_ptr().cast_mut(), 24.0f64),
                        12.0f64,
                        48.0f64,
                    );
                    {
                        let mut y: f64 = r.lo + spacing;
                        while y < r.hi - 6.0f64 && !(*layout.f).limited {
                            {
                                let a: V = on_slope(g, x + dx, y);
                                let b: V = on_slope(g, target - dx, y);
                                let z: f64 = rafter_top(g, a) - g.slope * 0.75f64 - 1.75f64;
                                frame_add(
                                    layout.f,
                                    board(
                                        layout.l,
                                        g.o,
                                        FRAME_ROOF,
                                        c"lookout".as_ptr().cast_mut(),
                                        lumber(c"2x4".as_ptr().cast_mut()),
                                        a,
                                        b,
                                        z,
                                        z,
                                    ),
                                );
                            }
                            y += spacing;
                        }
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn roof_hole_headers(layout: RoofLayout) {
    let g: PitchFrame = layout.plane;
    let holes: *mut Json = roof_openings(g.o);
    {
        let mut i: i32 = 0;
        while i < count(holes) {
            {
                let ring: *mut Json = at(holes, i);
                let sign: f64 = (if polygon_signed_area(ring) > 0.0f64 {
                    (-1i32)
                } else {
                    1
                }) as f64;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(ring) {
                        {
                            let a: V = xy(at(ring, j));
                            let b: V = xy(at(ring, (j + 1) % count(ring)));
                            let u: V = unit(sub(b, a));
                            if fabs(dot(u, g.t)) < 0.9f64 {
                                {
                                    j += 1;
                                    continue 'cycle2;
                                }
                            }
                            {
                                let mut k: i32 = 0;
                                while k < 2 {
                                    {
                                        let off: V = mul(
                                            g.u,
                                            ((if dot(perp(u), g.u) > 0.0f64 {
                                                1
                                            } else {
                                                (-1i32)
                                            }) as f64)
                                                * sign
                                                * (0.75f64 + (k as f64) * 1.5f64),
                                        );
                                        let pa: V = add(a, off);
                                        let pb: V = add(b, off);
                                        let delta: f64 = (*g.stock).depth * g.secant * 0.5f64;
                                        let mut m: Timber = board(
                                            layout.l,
                                            g.o,
                                            FRAME_ROOF,
                                            c"hole-header".as_ptr().cast_mut(),
                                            g.stock,
                                            pa,
                                            pb,
                                            rafter_top(g, pa) - delta,
                                            rafter_top(g, pb) - delta,
                                        );
                                        m.axis = normalized(here3(mul(g.u, -g.slope), 1.0f64));
                                        frame_add(layout.f, m);
                                    }
                                    k += 1;
                                }
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn roof_plane_frame(layout: RoofLayout, reference: V) {
    let g: PitchFrame = layout.plane;
    (*layout.f).sheathing += roof_footprint_area(g.o) * g.secant;
    if length(g.u) < 0.9f64 {
        return;
    }
    let across: Range1 = span_of(g.ring, g.t);
    let run: Range1 = span_of(g.ring, g.u);
    let a: f64 = dot(pt(g.o, c"baseA".as_ptr().cast_mut()), g.t);
    let b: f64 = dot(pt(g.o, c"baseB".as_ptr().cast_mut()), g.t);
    let mut span: Range1 = Range1 {
        lo: fmax(fmin(a, b), across.lo),
        hi: fmin(fmax(a, b), across.hi),
    };
    if span.hi - span.lo < 12.0f64 {
        span = across;
    }
    let ref_: f64 = if (flag(layout.s, c"roofFramingRef".as_ptr().cast_mut()) as i32) != 0 {
        dot(reference, g.t)
    } else {
        span.lo
    };
    let positions: *mut f64 =
        (resize(null_mut::<c_void>(), size_of::<f64>() * 8192usize) as *mut f64);
    let n: i32 = layout_positions(span, layout.spacing, 1.5f64, ref_, positions, 8192);
    if n >= 8192 {
        (*layout.f).limited = true;
    }
    if n > 0 && span.lo - across.lo > 3.0f64 {
        rafter_line(
            layout,
            across.lo + 0.75f64,
            -1i32,
            *positions.offset((if n > 1 { 1 } else { 0 }) as isize),
        );
    }
    {
        let mut i: i32 = 0;
        while i < n && !(*layout.f).limited {
            rafter_line(layout, *positions.offset(i as isize), i, 0.0f64);
            i += 1;
        }
    }
    if n > 0 && across.hi - span.hi > 3.0f64 {
        rafter_line(
            layout,
            across.hi - 0.75f64,
            -1i32,
            *positions.offset((if n > 1 { (n - 2) } else { 0 }) as isize),
        );
    }
    free(positions as *mut c_void);
    roof_hole_headers(layout);
    let mut note: FrameNote = FrameNote {
        pos: on_slope(g, (span.hi + span.lo) * 0.5f64, (run.lo + run.hi) * 0.5f64),
        u: g.u,
        length: clamp((run.hi - run.lo) * 0.5f64, 24.0f64, 96.0f64),
        level: layout.l,
        parent: g.o,
        group: FRAME_ROOF,
        ..zeroed()
    };
    snprintf(
        &raw mut note.label as *mut i8,
        size_of::<[i8; 96]>(),
        c"%s%s @ %g\" O.C.".as_ptr().cast_mut(),
        if (g.truss as i32) != 0 {
            c"Trusses".as_ptr().cast_mut()
        } else {
            (*g.stock).size
        },
        if (g.truss as i32) != 0 {
            c"".as_ptr().cast_mut()
        } else {
            c" rafters".as_ptr().cast_mut()
        },
        layout.spacing,
    );
    frame_note(layout.f, note, g.ring);
}

/* Framing follows the pitch of each plane. An exposed diagonal edge
still needs a hip or valley even with the adjacent plane out of scope. */

unsafe fn slanted(kind: i32) -> bool {
    return kind == EDGE_HIP || kind == EDGE_VALLEY;
}

unsafe fn same_beam(edge: *mut RoofLine, line: RoofLine) -> bool {
    let u: V = unit(sub((*edge).b, (*edge).a));
    let a: V = sub(line.a, (*edge).a);
    let b: V = sub(line.b, (*edge).a);
    if (*edge).kind != line.kind
        || fabs(cross(u, unit(sub(b, a)))) > 0.02f64
        || fabs(cross(u, a)) > 2.0f64
        || fabs(cross(u, b)) > 2.0f64
    {
        return false;
    }
    let len: f64 = dist((*edge).a, (*edge).b);
    let x: f64 = dot(a, u);
    let y: f64 = dot(b, u);
    let lo: f64 = fmin(x, y);
    let hi: f64 = fmax(x, y);
    if fmin(len, hi) - fmax(0.0f64, lo) <= 0.5f64 * fmin(len, hi - lo) {
        return false;
    }
    let z: f64 = (*edge).ha;
    let slope: f64 = ((*edge).hb - z) / len;
    if fabs((z + slope * x) - line.ha) > 2.0f64 || fabs((z + slope * y) - line.hb) > 2.0f64 {
        return false;
    }
    let base: V = (*edge).a;
    if lo < 0.0f64 {
        (*edge).a = add(base, mul(u, lo));
        (*edge).ha = z + slope * lo;
    }
    if hi > len {
        (*edge).b = add(base, mul(u, hi));
        (*edge).hb = z + slope * hi;
    }
    if (*edge).plane != line.plane
        && ((*edge).other.is_null()
            || dot(
                pt((*edge).plane, c"up".as_ptr().cast_mut()),
                pt(line.plane, c"up".as_ptr().cast_mut()),
            ) < (-0.5f64))
    {
        (*edge).other = line.plane;
    }
    return true;
}

unsafe fn pitch_edges(
    p: *mut Json,
    l: *mut Json,
    result: *mut *mut RoofLine,
    f: *mut HouseFrame,
) -> i32 {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut count0: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < count(planes) {
            if is(at(planes, i), c"levelId".as_ptr().cast_mut(), id(l)) {
                let n: i32 = count(get(at(planes, i), c"outline".as_ptr().cast_mut()));
                if n > 16384 - count0 {
                    (*f).limited = true;
                    return 0;
                }
                if n >= 3 {
                    count0 += n;
                }
            }
            i += 1;
        }
    }
    if count0 == 0 {
        return 0;
    }
    let all: *mut RoofLine = (resize(
        null_mut::<c_void>(),
        ((count0 as usize) * 2usize * size_of::<RoofLine>()),
    ) as *mut RoofLine);
    let beam: *mut RoofLine = all.offset(count0 as isize);
    let shared: *mut i32 =
        (resize(null_mut::<c_void>(), ((count0 as usize) * size_of::<i32>())) as *mut i32);
    let mut n: i32 = 0;
    let mut b: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !is(o, c"levelId".as_ptr().cast_mut(), id(l))
                    || count(get(o, c"outline".as_ptr().cast_mut())) < 3
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let g: PitchFrame = pitch_frame(o);
                let sign: f64 = (if polygon_signed_area(g.ring) >= 0.0f64 {
                    1
                } else {
                    (-1i32)
                }) as f64;
                let start: i32 = n;
                {
                    let mut j: i32 = 0;
                    while j < count(g.ring) {
                        {
                            let a: V = xy(at(g.ring, j));
                            let end: V = xy(at(g.ring, (j + 1) % count(g.ring)));
                            let dir: V = unit(sub(end, a));
                            let inside0: V = mul(perp(dir), sign);
                            let k: f64 = dot(inside0, g.u);
                            let kind: i32 = if fabs(dot(dir, g.t)) > 0.985f64 {
                                (if k > 0.0f64 { EDGE_EAVE } else { EDGE_RIDGE })
                            } else {
                                (if fabs(dot(dir, g.u)) > 0.985f64 {
                                    EDGE_RAKE
                                } else {
                                    (if k < 0.0f64 { EDGE_HIP } else { EDGE_VALLEY })
                                })
                            };
                            let line: RoofLine = RoofLine {
                                a: a,
                                b: end,
                                out: mul(inside0, -1i32 as f64),
                                ha: roof_z(o, a),
                                hb: roof_z(o, end),
                                plane: o,
                                kind: kind,
                                ..zeroed()
                            };
                            (*shared.offset(n as isize)) = -1i32;
                            if (kind == EDGE_RIDGE || (slanted(kind) as i32) != 0)
                                && dist(a, end) >= 3.0f64
                            {
                                let mut t: i32 = 0;
                                while (t < b && !same_beam(beam.offset(t as isize), line)) {
                                    t += 1;
                                }
                                if t == b {
                                    (*beam.offset({
                                        let place = &raw mut b;
                                        let old = *place;
                                        *place += 1;
                                        old
                                    }
                                        as isize)) = line;
                                }
                                (*shared.offset(n as isize)) = t;
                            }
                            (*all.offset({
                                let place = &raw mut n;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = line;
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = start;
                    'cycle5: while j < n {
                        {
                            let e: *mut RoofLine = all.offset(j as isize);
                            if (*e).kind != EDGE_EAVE || dist((*e).a, (*e).b) < 6.0f64 {
                                {
                                    j += 1;
                                    continue 'cycle5;
                                }
                            }
                            let dir: V = unit(sub((*e).b, (*e).a));
                            if fabs(dir.x) < fabs(dir.y) {
                                if slanted(
                                    (*all.offset(
                                        (if j == start { (n - 1) } else { (j - 1) }) as isize,
                                    ))
                                    .kind,
                                ) {
                                    (*e).ma = mul(dir, 1.5f64);
                                }
                                if slanted(
                                    (*all.offset(
                                        (if j == n - 1 { start } else { (j + 1) }) as isize,
                                    ))
                                    .kind,
                                ) {
                                    (*e).mb = mul(dir, -1.5f64);
                                }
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
        let mut i: i32 = 0;
        while i < n {
            if (*shared.offset(i as isize)) >= 0 {
                let e: RoofLine = *beam.offset(*shared.offset(i as isize) as isize);
                (*all.offset(i as isize)).other = if (*all.offset(i as isize)).plane == e.plane {
                    e.other
                } else {
                    e.plane
                };
            }
            i += 1;
        }
    }
    free(shared as *mut c_void);
    (*result) = all;
    return b;
}

unsafe fn frame_roofs(f: *mut HouseFrame, p: *mut Json, l: *mut Json, faces: *mut Faces) {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let s: *mut Json = settings(p);
    let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
    let mut layout: RoofLayout = RoofLayout {
        l: l,
        s: s,
        f: f,
        plate: frame_plate(p, l, faces),
        spacing: clamp(
            number(s, c"rafterSpacing".as_ptr().cast_mut(), 24.0f64),
            8.0f64,
            48.0f64,
        ),
        ridge: option(s, c"ridgeBoard".as_ptr().cast_mut(), true),
        fascia: option(s, c"subfascia".as_ptr().cast_mut(), true),
        ..zeroed()
    };
    let mut all: *mut RoofLine = null_mut::<RoofLine>();
    let seams: i32 = pitch_edges(p, l, &raw mut all, f);
    if all.is_null() {
        return;
    }
    let mut offset: i32 = 0;
    let mut ref_: V = v(0.0f64, 0.0f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(lines) {
            {
                let o: *mut Json = at(lines, i);
                if (is(o, c"levelId".as_ptr().cast_mut(), id(l)) as i32) != 0
                    && (is(
                        o,
                        c"kind".as_ptr().cast_mut(),
                        c"reference-marker".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                {
                    ref_ = pt(o, c"a".as_ptr().cast_mut());
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if (!is(o, c"levelId".as_ptr().cast_mut(), id(l))
                    || count(get(o, c"outline".as_ptr().cast_mut())) < 3
                    || ((*f).limited as i32) != 0)
                {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                layout.plane = pitch_frame(o);
                layout.edges = all.offset(offset as isize);
                layout.n = count(layout.plane.ring);
                offset += layout.n;
                roof_plane_frame(layout, ref_);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle3: while i < offset + seams && !(*f).limited {
            {
                let e: RoofLine = *all.offset(i as isize);
                if i < offset && e.kind != EDGE_EAVE {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let len: f64 = dist(e.a, e.b);
                if len < 3.0f64 {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let g: PitchFrame = pitch_frame(e.plane);
                if e.kind == EDGE_EAVE && (layout.fascia as i32) != 0 && len >= 6.0f64 {
                    let shift: V = mul(e.out, -0.75f64);
                    let y: f64 = rafter_top(g, e.a) - (*g.stock).depth * 0.5f64;
                    frame_add(
                        f,
                        board(
                            l,
                            g.o,
                            FRAME_ROOF,
                            c"subfascia".as_ptr().cast_mut(),
                            g.stock,
                            add(add(e.a, e.ma), shift),
                            add(add(e.b, e.mb), shift),
                            y,
                            y,
                        ),
                    );
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let ridge: bool = e.kind == EDGE_RIDGE || e.kind == EDGE_TOP;
                if ridge {
                    if !layout.ridge
                        || ((g.truss as i32) != 0
                            && (e.other.is_null()
                                || (is(
                                    e.other,
                                    c"framing".as_ptr().cast_mut(),
                                    c"trusses".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0))
                    {
                        {
                            i += 1;
                            continue 'cycle3;
                        }
                    }
                } else if e.kind != EDGE_HIP && e.kind != EDGE_VALLEY {
                    {
                        i += 1;
                        continue 'cycle3;
                    }
                }
                let mut stock: *mut Lumber = if g.stock >= lumber(c"2x12".as_ptr().cast_mut()) {
                    lumber(c"2x12".as_ptr().cast_mut())
                } else {
                    g.stock.offset(1isize)
                };
                if ridge {
                    while stock < lumber(c"2x12".as_ptr().cast_mut())
                        && (*stock).depth < (*g.stock).depth * g.secant
                    {
                        stock = stock.add(1);
                    }
                }
                let drop: f64 =
                    (*stock).depth * hypot(1.0f64, (e.hb - e.ha) / len) * 0.5f64 + g.drop;
                frame_add(
                    f,
                    board(
                        l,
                        e.plane,
                        FRAME_ROOF,
                        if (ridge as i32) != 0 {
                            c"ridge".as_ptr().cast_mut()
                        } else {
                            (if e.kind == EDGE_HIP {
                                c"hip".as_ptr().cast_mut()
                            } else {
                                c"valley".as_ptr().cast_mut()
                            })
                        },
                        stock,
                        e.a,
                        e.b,
                        e.ha - drop,
                        e.hb - drop,
                    ),
                );
            }
            i += 1;
        }
    }
    free(all as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn auto_frame(
    f: *mut HouseFrame,
    p: *mut Json,
    l: *mut Json,
    faces: *mut Faces,
    index: i32,
    mask: u32,
) {
    if (mask & (FRAME_WALL as u32)) != 0 {
        frame_walls(f, p, l, faces, index);
    }
    if (mask & (FRAME_FLOOR as u32)) != 0 {
        platform_frame(f, p, l, faces, index, false);
    }
    if (mask & (FRAME_CEILING as u32)) != 0 {
        platform_frame(f, p, l, faces, index, true);
    }
    if (mask & (FRAME_ROOF as u32)) != 0 {
        frame_roofs(f, p, l, faces);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct PlatformAt {
    pub group: i32,
    pub top: f64,
    pub stock: *mut Lumber,
}
unsafe fn platform_at(p: *mut Json, l: *mut Json, mid: V) -> PlatformAt {
    let levels: *mut Json = get(p, c"levels".as_ptr().cast_mut());
    let mut above: *mut Json = null_mut::<Json>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(levels) {
            if at(levels, i) == l {
                above = at(levels, i + 1);
                break 'cycle1;
            }
            i += 1;
        }
    }
    if !above.is_null() {
        let mut upper: Faces = detect(p, id(above));
        let i: i32 = room_at(&raw mut upper, mid);
        let framed: bool = i >= 0
            && (building_room(p, upper.room.offset(i as isize)) as i32) != 0
            && !(strcmp(
                room_kind(app.lib, p, (*upper.room.offset(i as isize)).tag),
                c"open-below".as_ptr().cast_mut(),
            ) == 0);
        free_faces(&raw mut upper);
        if framed {
            let stock: *mut Lumber = joist_stock(p, above, false);
            let top: f64 = num(above, c"elevation".as_ptr().cast_mut())
                - fmin(
                    0.75f64,
                    num(above, c"floorThickness".as_ptr().cast_mut()) - (*stock).depth,
                );
            return PlatformAt {
                group: FRAME_FLOOR,
                top: top,
                stock: stock,
            };
        }
    }
    let stock: *mut Lumber = joist_stock(p, l, true);
    let mut faces: Faces = detect(p, id(l));
    let h: f64 = joist_height(p, l, &raw mut faces, room_at(&raw mut faces, mid));
    free_faces(&raw mut faces);
    return PlatformAt {
        group: FRAME_CEILING,
        top: num(l, c"elevation".as_ptr().cast_mut()) + h + (*stock).depth,
        stock: stock,
    };
}

unsafe fn high_roof(p: *mut Json, q: V) -> PitchFrame {
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut result: PitchFrame = zeroed::<PitchFrame>();
    let mut best: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let o: *mut Json = at(planes, i);
                if !in_outline(get(o, c"outline".as_ptr().cast_mut()), q) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let holes: *mut Json = roof_openings(o);
                let mut cut: bool = false;
                {
                    let mut k: i32 = 0;
                    'cycle2: while k < count(holes) {
                        if in_outline(at(holes, k), q) {
                            cut = true;
                            break 'cycle2;
                        }
                        k += 1;
                    }
                }
                if cut {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let g: PitchFrame = pitch_frame(o);
                let h: f64 = rafter_top(g, q);
                if h > best {
                    best = h;
                    result = g;
                }
            }
            i += 1;
        }
    }
    return result;
}

unsafe fn follow_slope(p: *mut Json, m: *mut Timber, mid: PitchFrame) {
    let a: V = flat((*m).a);
    let b: V = flat((*m).b);
    let mut ra: PitchFrame = high_roof(p, a);
    let mut rb: PitchFrame = high_roof(p, b);
    if ra.o.is_null() {
        ra = mid;
    }
    if rb.o.is_null() {
        rb = mid;
    }
    if ra.o.is_null() || rb.o.is_null() {
        return;
    }
    let beam: bool = strcmp((*m).role, c"roof-beam".as_ptr().cast_mut()) == 0;
    (*m).a.y = rafter_top(ra, a)
        - (if (beam as i32) != 0 {
            ((*ra.stock).depth * ra.secant + (*m).depth * 0.5f64)
        } else {
            ((*m).depth * ra.secant * 0.5f64)
        });
    (*m).b.y = rafter_top(rb, b)
        - (if (beam as i32) != 0 {
            ((*rb.stock).depth * rb.secant + (*m).depth * 0.5f64)
        } else {
            ((*m).depth * rb.secant * 0.5f64)
        });
    (*m).axis = if (beam as i32) != 0 {
        up
    } else {
        normalized(here3(mul(unit(sub(b, a)), (*m).a.y - (*m).b.y), dist(a, b)))
    };
    (*m).plumb = !beam || fabs((*m).a.y - (*m).b.y) > 0.5f64;
}

#[no_mangle]
pub unsafe extern "C" fn drawn_timber(p: *mut Json, m: *mut Timber, o: *mut Json) {
    let mid: V = midpoint(flat((*m).a), flat((*m).b));
    if is(
        o,
        c"follow".as_ptr().cast_mut(),
        c"platform".as_ptr().cast_mut(),
    ) {
        let target: PlatformAt = platform_at(p, (*m).level, mid);
        (*m).a.y = {
            let value = target.top - (*m).depth * 0.5f64;
            (*m).b.y = value;
            value
        };
        (*m).axis = up;
        (*m).group = target.group;
        (*m).plumb = false;
        if strcmp((*m).role, c"floor-joist".as_ptr().cast_mut()) == 0
            || strcmp((*m).role, c"ceiling-joist".as_ptr().cast_mut()) == 0
        {
            (*m).role = if (*m).group == FRAME_FLOOR {
                c"floor-joist".as_ptr().cast_mut()
            } else {
                c"ceiling-joist".as_ptr().cast_mut()
            };
        }
    } else if is(
        o,
        c"follow".as_ptr().cast_mut(),
        c"roof".as_ptr().cast_mut(),
    ) {
        follow_slope(p, m, high_roof(p, mid));
    }
}

#[no_mangle]
pub unsafe extern "C" fn draw_member(
    p: *mut Json,
    mut l: *mut Json,
    kind: i32,
    a: V,
    b: V,
) -> *mut Json {
    if dist(a, b) < 6.0f64 {
        return null_mut::<Json>();
    }
    let s: *mut Json = settings(p);
    let mid: V = midpoint(a, b);
    let mut stock: *mut Lumber = specified_size(
        s,
        c"generalFramingSize".as_ptr().cast_mut(),
        c"2x6".as_ptr().cast_mut(),
    );
    let mut role: *mut i8 = c"general-framing".as_ptr().cast_mut();
    let mut follow: *mut i8 = null_mut::<i8>();
    let mut group: i32 = FRAME_OTHER;
    let mut plies: i32 = 1;
    let mut top: f64 =
        num(l, c"elevation".as_ptr().cast_mut()) + num(l, c"height".as_ptr().cast_mut());
    let mut roof: PitchFrame = zeroed::<PitchFrame>();
    if kind == FRAME_JOIST {
        let target: PlatformAt = platform_at(p, l, mid);
        group = target.group;
        stock = target.stock;
        top = target.top;
        role = if group == FRAME_FLOOR {
            c"floor-joist".as_ptr().cast_mut()
        } else {
            c"ceiling-joist".as_ptr().cast_mut()
        };
        follow = c"platform".as_ptr().cast_mut();
    } else if kind == FRAME_RAFTER || kind == FRAME_BEAM {
        roof = high_roof(p, mid);
        if roof.o.is_null() {
            return null_mut::<Json>();
        }
        l = find_id(
            get(p, c"levels".as_ptr().cast_mut()),
            text(roof.o, c"levelId".as_ptr().cast_mut()),
        );
        if l.is_null() {
            return null_mut::<Json>();
        }
        group = FRAME_ROOF;
        follow = c"roof".as_ptr().cast_mut();
        role = if kind == FRAME_BEAM {
            c"roof-beam".as_ptr().cast_mut()
        } else {
            c"rafter".as_ptr().cast_mut()
        };
        stock = if kind == FRAME_BEAM {
            specified_size(
                s,
                c"roofBeamSize".as_ptr().cast_mut(),
                c"2x10".as_ptr().cast_mut(),
            )
        } else {
            roof.stock
        };
        if kind == FRAME_BEAM {
            plies = clamp(
                number(s, c"roofBeamPlies".as_ptr().cast_mut(), 2.0f64),
                1.0f64,
                4.0f64,
            ) as i32;
        }
    }
    let y: f64 = top - (*stock).depth * 0.5f64;
    let mut m: Timber = board(l, null_mut::<Json>(), group, role, stock, a, b, y, y);
    m.width *= plies as f64;
    if plies > 1 {
        m.plies = plies;
    }
    if !roof.o.is_null() {
        follow_slope(p, &raw mut m, roof);
    }
    let o: *mut Json = write_timber(p, &raw mut m, null_mut::<Json>());
    if !o.is_null() && !follow.is_null() {
        setstr(o, c"follow".as_ptr().cast_mut(), follow);
    }
    return o;
}

unsafe fn drawn_floor_truss(f: *mut HouseFrame, p: *mut Json, l: *mut Json, line: *mut Json) {
    let a: V = pt(line, c"a".as_ptr().cast_mut());
    let b: V = pt(line, c"b".as_ptr().cast_mut());
    let u: V = unit(vec(line));
    let len: f64 = dist(a, b);
    let platform: PlatformAt = platform_at(p, l, midpoint(a, b));
    let stock: *mut Lumber = specified_size(
        line,
        c"size".as_ptr().cast_mut(),
        c"2x4".as_ptr().cast_mut(),
    );
    let depth: f64 = fmax(9.25f64, (*platform.stock).depth);
    let top: f64 = platform.top;
    let mut m: Timber = board(
        l,
        null_mut::<Json>(),
        platform.group,
        c"truss-chord".as_ptr().cast_mut(),
        stock,
        a,
        b,
        top - 0.75f64,
        top - 0.75f64,
    );
    m.chord = c"top".as_ptr().cast_mut();
    m.source = line;
    m.width = m.depth;
    m.depth = 1.5f64;
    frame_add(f, m);
    m.a.y = {
        let value = (top - depth) + 0.75f64;
        m.b.y = value;
        value
    };
    m.chord = c"bottom".as_ptr().cast_mut();
    let mut label: [i8; 48] = [0; 48];
    snprintf(
        &raw mut label as *mut i8,
        size_of::<[i8; 48]>(),
        c"Floor truss, %g\" deep".as_ptr().cast_mut(),
        round(depth * 8.0f64) / 8.0f64,
    );
    truss_label(&raw mut m, &raw mut label as *mut i8, len, -1i32 as f64);
    frame_add(f, m);
    m.width = 1.5f64;
    m.depth = 3.5f64;
    m.size = c"2x4".as_ptr().cast_mut();
    let lo: f64 = (top - depth) + 1.5f64;
    let hi: f64 = top - 1.5f64;
    let panels: i32 = clamp(round((len - 3.5f64) / 24.0f64), 2.0f64, 8192.0f64) as i32;
    let step: f64 = (len - 3.5f64) / (panels as f64);
    {
        let mut i: i32 = 0;
        while i <= panels && !(*f).limited {
            {
                let x: V = add(a, mul(u, 1.75f64 + (i as f64) * step));
                if i == 0 || i == panels {
                    web_member(f, m, u, x, x, lo, hi);
                }
                if i < panels {
                    web_member(
                        f,
                        m,
                        u,
                        add(x, mul(u, 1.75f64)),
                        add(x, mul(u, step - 1.75f64)),
                        if (i % 2) != 0 { hi } else { lo },
                        if (i % 2) != 0 { lo } else { hi },
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn drawn_roof_truss(f: *mut HouseFrame, p: *mut Json, l: *mut Json, line: *mut Json) {
    let a: V = pt(line, c"a".as_ptr().cast_mut());
    let b: V = pt(line, c"b".as_ptr().cast_mut());
    let u: V = unit(vec(line));
    let len: f64 = dist(a, b);
    let stock: *mut Lumber = specified_size(
        line,
        c"size".as_ptr().cast_mut(),
        (*specified_size(
            settings(p),
            c"trussChord".as_ptr().cast_mut(),
            c"2x4".as_ptr().cast_mut(),
        ))
        .size,
    );
    let n: i32 = clamp(ceil(len / 3.0f64), 2.0f64, 8192.0f64) as i32;
    let mut first: i32 = 0;
    let mut last: i32 = 0;
    let mut start: i32 = 0;
    let step: f64 = len / (n as f64);
    let tops: *mut f64 = (resize(
        null_mut::<c_void>(),
        (((n + 1) as usize) * size_of::<f64>()),
    ) as *mut f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i <= n {
            {
                let pos: V = add(a, mul(u, (i as f64) * step));
                let g: PitchFrame = high_roof(p, pos);
                if g.o.is_null() {
                    start = i + 1;
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*tops.offset(i as isize)) =
                    rafter_top(g, pos) - (*stock).depth * g.secant * 0.5f64;
                if i - start > last - first {
                    first = start;
                    last = i;
                }
            }
            i += 1;
        }
    }
    if last - first < 2 {
        free(tops as *mut c_void);
        return;
    }
    let plate: f64 = frame_plate(p, l, null_mut::<Faces>());
    let bc: f64 = plate + (*stock).depth;
    let girder: bool = is(
        line,
        c"kind".as_ptr().cast_mut(),
        c"girder-truss".as_ptr().cast_mut(),
    );
    let plies: i32 = if (girder as i32) != 0 {
        (clamp(
            number(line, c"plies".as_ptr().cast_mut(), 2.0f64),
            1.0f64,
            4.0f64,
        ) as i32)
    } else {
        1
    };
    {
        let mut k: i32 = 0;
        while k < plies && !(*f).limited {
            {
                let base: V = add(
                    a,
                    mul(
                        perp(u),
                        ((k as f64) - ((plies - 1) as f64) * 0.5f64) * (*stock).width,
                    ),
                );
                let mut m: Timber = board(
                    l,
                    null_mut::<Json>(),
                    FRAME_ROOF,
                    c"truss-chord".as_ptr().cast_mut(),
                    stock,
                    add(base, mul(u, (first as f64) * step)),
                    add(base, mul(u, (last as f64) * step)),
                    plate + (*stock).depth * 0.5f64,
                    plate + (*stock).depth * 0.5f64,
                );
                m.chord = c"bottom".as_ptr().cast_mut();
                m.source = line;
                if k == 0 {
                    let mut label: [i8; 36] = [
                        82i8, 111, 111, 102, 32, 116, 114, 117, 115, 115, 0, 0, 0, 0, 0, 0, 0, 0,
                        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                    ];
                    if girder {
                        snprintf(
                            &raw mut label as *mut i8,
                            size_of::<[i8; 36]>(),
                            c"Girder truss, %d-ply".as_ptr().cast_mut(),
                            plies,
                        );
                    }
                    truss_label(
                        &raw mut m,
                        &raw mut label as *mut i8,
                        ((last - first) as f64) * step,
                        -1i32 as f64,
                    );
                }
                frame_add(f, m);
                let mut previous: i32 = first;
                {
                    let mut i: i32 = first;
                    'cycle3: while i <= last && !(*f).limited {
                        {
                            if (i > first
                                && i < last
                                && fabs(
                                    ((*tops.offset((i + 1) as isize))
                                        + (*tops.offset((i - 1) as isize)))
                                        - 2.0f64 * (*tops.offset(i as isize)),
                                ) <= 0.03f64 * step)
                            {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let end: V = add(base, mul(u, (i as f64) * step));
                            if i == first
                                || i == last
                                || ((*tops.offset(i as isize)) >= (*tops.offset((i - 1) as isize))
                                    && (*tops.offset(i as isize))
                                        >= (*tops.offset((i + 1) as isize)))
                            {
                                let pos: V = add(
                                    end,
                                    mul(
                                        u,
                                        if i == first {
                                            0.75f64
                                        } else {
                                            (if i == last { (-0.75f64) } else { 0.0f64 })
                                        },
                                    ),
                                );
                                if (*tops.offset(i as isize)) - (*stock).depth * 0.5f64
                                    > bc + 2.0f64
                                {
                                    web_member(
                                        f,
                                        m,
                                        u,
                                        pos,
                                        pos,
                                        bc,
                                        (*tops.offset(i as isize)) - (*stock).depth * 0.5f64,
                                    );
                                }
                            }
                            if i == first {
                                {
                                    i += 1;
                                    continue 'cycle3;
                                }
                            }
                            let from: V = add(base, mul(u, (previous as f64) * step));
                            let mut chord: Timber = board(
                                l,
                                null_mut::<Json>(),
                                FRAME_ROOF,
                                c"truss-chord".as_ptr().cast_mut(),
                                stock,
                                from,
                                end,
                                *tops.offset(previous as isize),
                                *tops.offset(i as isize),
                            );
                            chord.chord = c"top".as_ptr().cast_mut();
                            chord.source = line;
                            frame_add(f, chord);
                            if dist(from, end) >= 72.0f64 {
                                let rising: bool =
                                    (*tops.offset(i as isize)) > (*tops.offset(previous as isize));
                                let lo: V = if (rising as i32) != 0 { from } else { end };
                                let hi: V = if (rising as i32) != 0 { end } else { from };
                                {
                                    let mut j: i32 = 0;
                                    while j < 2 {
                                        {
                                            let t: f64 = 0.5f64 + (j as f64) / 3.0f64;
                                            let h: f64 = (fmin(
                                                *tops.offset(previous as isize),
                                                *tops.offset(i as isize),
                                            ) + t * fabs(
                                                (*tops.offset(previous as isize))
                                                    - (*tops.offset(i as isize)),
                                            )) - (*stock).depth * 0.5f64;
                                            if h > bc + 6.0f64 {
                                                web_member(
                                                    f,
                                                    m,
                                                    u,
                                                    interpolate(lo, hi, ((j + 1) as f64) / 3.0f64),
                                                    interpolate(lo, hi, t),
                                                    bc,
                                                    h,
                                                );
                                            }
                                        }
                                        j += 1;
                                    }
                                }
                            }
                            previous = i;
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    free(tops as *mut c_void);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct BlockPoint {
    pub t: f64,
    pub y: f64,
    pub width: f64,
    pub depth: f64,
    pub group: i32,
    pub size: *mut i8,
}
unsafe extern "C" fn compare_block(a: *mut c_void, b: *mut c_void) -> i32 {
    return compare_frame_d(
        &raw mut (*(a as *mut BlockPoint)).t as *mut c_void,
        &raw mut (*(b as *mut BlockPoint)).t as *mut c_void,
    );
}

unsafe fn drawn_blocks(f: *mut HouseFrame, p: *mut Json, l: *mut Json, line: *mut Json) {
    let a: V = pt(line, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(line));
    let len: f64 = length(vec(line));
    let stagger: bool = !is(
        if (*text(line, c"style".as_ptr().cast_mut()) as i32) != 0 {
            line
        } else {
            settings(p)
        },
        if (*text(line, c"style".as_ptr().cast_mut()) as i32) != 0 {
            c"style".as_ptr().cast_mut()
        } else {
            c"blockingStyle".as_ptr().cast_mut()
        },
        c"inline".as_ptr().cast_mut(),
    );
    let xs: *mut BlockPoint = (resize(
        null_mut::<c_void>(),
        ((((*f).n + 1) as usize) * size_of::<BlockPoint>()),
    ) as *mut BlockPoint);
    let mut n: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*f).n {
            {
                let m: Timber = *(*f).items.offset(i as isize);
                if m.level != l
                    || (!(strcmp(m.role, c"floor-joist".as_ptr().cast_mut()) == 0)
                        && !(strcmp(m.role, c"ceiling-joist".as_ptr().cast_mut()) == 0)
                        && !(strcmp(m.role, c"rafter".as_ptr().cast_mut()) == 0)
                        && !(strcmp(m.role, c"trimmer-joist".as_ptr().cast_mut()) == 0)
                        && (m.chord.is_null()
                            || !(strcmp(m.chord, c"top".as_ptr().cast_mut()) == 0)))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let delta: V = sub(flat(m.a), a);
                let e: V = sub(flat(m.b), flat(m.a));
                let den: f64 = cross(u, e);
                if fabs(den) < 1e-05f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let t: f64 = cross(delta, e) / den;
                let k: f64 = cross(delta, u) / den;
                if (t < (-1i32 as f64) || t > len + 1.0f64 || k < (-0.001f64) || k > 1.001f64) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                (*xs.offset({
                    let place = &raw mut n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = BlockPoint {
                    t: t,
                    y: m.a.y + k * (m.b.y - m.a.y),
                    width: m.width,
                    depth: m.depth,
                    group: m.group,
                    size: m.size,
                };
            }
            i += 1;
        }
    }
    qsort(
        xs as *mut c_void,
        n as usize,
        size_of::<BlockPoint>(),
        compare_block as *mut c_void,
    );
    let mut index: i32 = 0;
    {
        let mut i: i32 = 1;
        'cycle2: while i < n && !(*f).limited {
            {
                let x: BlockPoint = *xs.offset((i - 1) as isize);
                let y: BlockPoint = *xs.offset(i as isize);
                let start: f64 = x.t + x.width * 0.5f64;
                let end: f64 = y.t - y.width * 0.5f64;
                let h: f64 = (x.y + y.y) * 0.5f64;
                if end - start < 2.0f64 || end - start > 48.0f64 || x.group != y.group {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let origin: V = add(
                    a,
                    mul(
                        perp(u),
                        if (stagger as i32) != 0 {
                            (if ({
                                let place = &raw mut index;
                                let old = *place;
                                *place += 1;
                                old
                            } % 2)
                                != 0
                            {
                                0.75f64
                            } else {
                                (-0.75f64)
                            })
                        } else {
                            0.0f64
                        },
                    ),
                );
                let mut m: Timber = board(
                    l,
                    null_mut::<Json>(),
                    x.group,
                    c"blocking".as_ptr().cast_mut(),
                    specified_size(line, c"size".as_ptr().cast_mut(), x.size),
                    add(origin, mul(u, start)),
                    add(origin, mul(u, end)),
                    h,
                    h,
                );
                m.source = line;
                m.width = 1.5f64;
                m.depth = fmin(x.depth, y.depth);
                frame_add(f, m);
            }
            i += 1;
        }
    }
    free(xs as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn manual_frame(f: *mut HouseFrame, p: *mut Json, l: *mut Json) {
    let lines: *mut Json = get(p, c"framingLines".as_ptr().cast_mut());
    {
        let mut stage: i32 = 0;
        while stage < 2 && !(*f).limited {
            {
                let mut i: i32 = 0;
                'cycle2: while i < count(lines) {
                    {
                        let line: *mut Json = at(lines, i);
                        if !is(line, c"levelId".as_ptr().cast_mut(), id(l))
                            || length(vec(line)) < 6.0f64
                        {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if stage != 0 {
                            if is(
                                line,
                                c"kind".as_ptr().cast_mut(),
                                c"blocking".as_ptr().cast_mut(),
                            ) {
                                drawn_blocks(f, p, l, line);
                            }
                        } else if length(vec(line)) >= 24.0f64 {
                            if is(
                                line,
                                c"kind".as_ptr().cast_mut(),
                                c"floor-truss".as_ptr().cast_mut(),
                            ) {
                                drawn_floor_truss(f, p, l, line);
                            } else if (is(
                                line,
                                c"kind".as_ptr().cast_mut(),
                                c"roof-truss".as_ptr().cast_mut(),
                            ) as i32)
                                != 0
                                || (is(
                                    line,
                                    c"kind".as_ptr().cast_mut(),
                                    c"girder-truss".as_ptr().cast_mut(),
                                ) as i32)
                                    != 0
                            {
                                drawn_roof_truss(f, p, l, line);
                            }
                        }
                        if (*f).limited {
                            break 'cycle2;
                        }
                    }
                    i += 1;
                }
            }
            stage += 1;
        }
    }
}
