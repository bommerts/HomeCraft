use crate::*;
unsafe fn body_depth(o: *mut Json) -> f64 {
    let d: f64 = num(o, c"depth".as_ptr().cast_mut());
    return d - clamp(
        number(
            get(o, c"props".as_ptr().cast_mut()),
            c"hearthDepth".as_ptr().cast_mut(),
            18.0f64,
        ),
        0.0f64,
        fmax(0.0f64, d - 14.0f64),
    );
}

unsafe fn face_dir(o: *mut Json) -> V {
    return rotate(v(0.0f64, 1.0f64), num(o, c"rotation".as_ptr().cast_mut()));
}

unsafe fn wall_contact(w: *mut Json, o: *mut Json, through: bool) -> bool {
    if (!is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-fireplace-masonry".as_ptr().cast_mut(),
    ) || !is(
        w,
        c"levelId".as_ptr().cast_mut(),
        text(o, c"levelId".as_ptr().cast_mut()),
    ) || (is(
        w,
        c"kind".as_ptr().cast_mut(),
        c"divider".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || length(vec(w)) < 0.1f64)
    {
        return false;
    }
    let u: V = unit(vec(w));
    let forward: V = face_dir(o);
    let d: V = sub(xy(o), pt(w, c"a".as_ptr().cast_mut()));
    let t: f64 = dot(u, d);
    if t < 0.0f64 || t > length(vec(w)) || fabs(cross(u, forward)) < 0.995f64 {
        return false;
    }
    let side: f64 = cross(u, forward);
    let a: f64 = cross(u, d) - side * num(o, c"depth".as_ptr().cast_mut()) * 0.5f64;
    let b: f64 = a + side * body_depth(o);
    let half: f64 = num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64;
    if !through {
        return fabs(fabs(a) - half) <= 1.5f64;
    }
    return fmin(fmax(a, b), half) - fmax(fmin(a, b), -half) > 0.5f64;
}

#[no_mangle]
pub unsafe extern "C" fn masonry_in_wall(p: *mut Json, o: *mut Json) -> bool {
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            if wall_contact(at(walls, i), o, true) {
                return true;
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn masonry_wall(p: *mut Json, o: *mut Json, inset: bool) -> bool {
    if (inset as i32) == (masonry_in_wall(p, o) as i32) {
        return false;
    }
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(walls) {
            {
                let w: *mut Json = at(walls, i);
                if !wall_contact(w, o, !inset) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let u: V = unit(vec(w));
                let forward: V = face_dir(o);
                let side: f64 = (if cross(u, forward) > 0.0f64 {
                    1
                } else {
                    (-1i32)
                }) as f64;
                let back: V = sub(
                    xy(o),
                    mul(forward, num(o, c"depth".as_ptr().cast_mut()) * 0.5f64),
                );
                let shift: f64 = side * cross(u, sub(back, pt(w, c"a".as_ptr().cast_mut())));
                let target: f64 = num(w, c"thickness".as_ptr().cast_mut())
                    * (if (inset as i32) != 0 {
                        (-0.5f64)
                    } else {
                        0.5f64
                    });
                let q: V = add(xy(o), mul(forward, target - shift));
                setxy(
                    o,
                    v(
                        round(q.x * 1000.0f64) / 1000.0f64,
                        round(q.y * 1000.0f64) / 1000.0f64,
                    ),
                );
                return true;
            }
            i += 1;
        }
    }
    return false;
}

unsafe fn roof_distance(c: *mut Chimney, q: V) -> f64 {
    if inside(q, &raw mut (*c).q as *mut V, (*c).n) {
        return 0.0f64;
    }
    let mut d: f64 = f64::INFINITY;
    {
        let mut j: i32 = 0;
        while j < (*c).n {
            d = fmin(
                d,
                dist(
                    q,
                    closest(
                        q,
                        *(&raw mut (*c).q as *mut V).offset(j as isize),
                        *(&raw mut (*c).q as *mut V).offset(((j + 1) % (*c).n) as isize),
                    ),
                ),
            );
            j += 1;
        }
    }
    return d;
}

/* A planar roof reaches its maximum within the search radius either on a roof edge or
at a point displaced from a chimney corner in the direction of the slope. */

unsafe fn high_roof(p: *mut Json, c: *mut Chimney) -> f64 {
    let radius: f64 = 120.0f64;
    let planes: *mut Json = get(p, c"roofPlanes".as_ptr().cast_mut());
    let mut top: f64 = -(1e+300f64 as f32) as f64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(planes) {
            {
                let r: *mut Json = at(planes, i);
                let poly: *mut Json = get(r, c"outline".as_ptr().cast_mut());
                if count(poly) < 3 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let uphill: V = unit(mul(
                    pt(r, c"up".as_ptr().cast_mut()),
                    ((if num(r, c"pitch".as_ptr().cast_mut()) < 0.0f64 {
                        (-1i32)
                    } else {
                        1
                    }) as f64),
                ));
                {
                    let mut j: i32 = 0;
                    while j < (*c).n {
                        {
                            let q: V = add(
                                *(&raw mut (*c).q as *mut V).offset(j as isize),
                                mul(uphill, radius),
                            );
                            if in_outline(poly, q) {
                                top = fmax(top, roof_z(r, q));
                            }
                            if in_outline(poly, *(&raw mut (*c).q as *mut V).offset(j as isize)) {
                                top = fmax(
                                    top,
                                    roof_z(r, *(&raw mut (*c).q as *mut V).offset(j as isize)),
                                );
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle3: while j < count(poly) {
                        {
                            let mut a: V = xy(at(poly, j));
                            let mut b: V = xy(at(poly, (j + 1) % count(poly)));
                            if roof_z(r, b) > roof_z(r, a) {
                                let tmp: V = b;
                                b = a;
                                a = tmp;
                            }
                            if roof_z(r, a) <= top {
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            if roof_distance(c, a) <= radius {
                                top = roof_z(r, a);
                                {
                                    j += 1;
                                    continue 'cycle3;
                                }
                            }
                            let dir: V = unit(sub(b, a));
                            let mut best: f64 = f64::INFINITY;
                            let len: f64 = dist(a, b);
                            {
                                let mut k: i32 = 0;
                                'cycle4: while k < (*c).n {
                                    {
                                        let x: V = *(&raw mut (*c).q as *mut V).offset(k as isize);
                                        let y: V = *(&raw mut (*c).q as *mut V)
                                            .offset(((k + 1) % (*c).n) as isize);
                                        let axis: V = unit(sub(y, x));
                                        let diff: V = sub(x, a);
                                        let across: f64 = cross(dir, diff);
                                        let t: f64 = dot(dir, diff);
                                        if fabs(across) <= radius {
                                            let at0: f64 = t - sqrt(fmax(
                                                0.0f64,
                                                radius * radius - across * across,
                                            ));
                                            if at0 >= 0.0f64 && at0 <= len {
                                                best = fmin(best, at0);
                                            }
                                        }
                                        let den: f64 = cross(axis, dir);
                                        if fabs(den) < 1e-09f64 {
                                            {
                                                k += 1;
                                                continue 'cycle4;
                                            }
                                        }
                                        {
                                            let mut side: i32 = -1i32;
                                            'cycle5: while side <= 1 {
                                                {
                                                    let s: f64 = ((side as f64) * radius
                                                        + cross(axis, diff))
                                                        / den;
                                                    if s < 0.0f64 || s > len || s > best {
                                                        {
                                                            side += 2;
                                                            continue 'cycle5;
                                                        }
                                                    }
                                                    let proj: f64 =
                                                        dot(axis, sub(mul(dir, s), diff));
                                                    if proj >= 0.0f64 && proj <= dist(x, y) {
                                                        best = s;
                                                    }
                                                }
                                                side += 2;
                                            }
                                        }
                                    }
                                    k += 1;
                                }
                            }
                            if (fpclassify(2, 1, -1i32, -2i32, 0, best as f64) <= 0) {
                                top = fmax(top, roof_z(r, add(a, mul(dir, best))));
                            }
                        }
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return top;
}

#[no_mangle]
pub unsafe extern "C" fn chimney_info(p: *mut Json, o: *mut Json, out: *mut Chimney) -> bool {
    let fx: *mut Json = get(definition(app.lib, o), c"fx".as_ptr().cast_mut());
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let pipe: bool = is(
        fx,
        c"chimney".as_ptr().cast_mut(),
        c"pipe".as_ptr().cast_mut(),
    );
    let corner: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-fireplace-corner".as_ptr().cast_mut(),
    );
    if !pipe
        && !is(
            fx,
            c"chimney".as_ptr().cast_mut(),
            c"masonry".as_ptr().cast_mut(),
        )
    {
        return false;
    }
    if is(
        props,
        if (pipe as i32) != 0 {
            c"pipe".as_ptr().cast_mut()
        } else {
            c"chimney".as_ptr().cast_mut()
        },
        c"none".as_ptr().cast_mut(),
    ) {
        return false;
    }
    let l: *mut Json = find_id(
        get(p, c"levels".as_ptr().cast_mut()),
        text(o, c"levelId".as_ptr().cast_mut()),
    );
    if l.is_null() {
        return false;
    }
    let elev: f64 = num(l, c"elevation".as_ptr().cast_mut());
    let z: f64 = elev + num(o, c"elevation".as_ptr().cast_mut());
    let c: Cabinet = cabinet(p, o);
    let mut r: Chimney = Chimney {
        owner: o,
        base: z + c.height,
        roof: -(1e+300f64 as f32) as f64,
        ceiling: elev + num(l, c"height".as_ptr().cast_mut()),
        pipe: pipe,
        ..zeroed()
    };
    if pipe {
        r.center = cabinet_xy(
            c,
            0.0f64,
            (-c.depth) * 0.5f64 + clamp(c.depth - 24.0f64, 0.0f64, 4.0f64) + 6.0f64,
        );
        r.radius = 3.0f64;
        r.n = 16;
        {
            let mut i: i32 = 0;
            while i < r.n {
                (*(&raw mut r.q as *mut V).offset(i as isize)) = add(
                    r.center,
                    rotate(
                        v(4.5f64, 0.0f64),
                        (2.0f64 * 3.141592653589793f64 * (i as f64)) / (r.n as f64),
                    ),
                );
                i += 1;
            }
        }
        if !is(
            props,
            c"pipe".as_ptr().cast_mut(),
            c"roof".as_ptr().cast_mut(),
        ) {
            if r.ceiling <= r.base + 1.0f64 {
                return false;
            }
            r.short_pipe = true;
            r.top = r.ceiling;
            (*out) = r;
            return true;
        }
    } else {
        r.exterior = !corner
            && (is(
                props,
                c"chimney".as_ptr().cast_mut(),
                c"exterior".as_ptr().cast_mut(),
            ) as i32)
                != 0;
        let w: f64 = clamp(
            number(
                props,
                c"chimneyWidth".as_ptr().cast_mut(),
                (if (corner as i32) != 0 { 24 } else { 30 }) as f64,
            ),
            12.0f64,
            if (corner as i32) != 0 {
                (c.width * 0.6f64)
            } else {
                c.width
            },
        );
        let d: f64 = clamp(
            number(
                props,
                c"chimneyDepth".as_ptr().cast_mut(),
                (if (corner as i32) != 0 { 24 } else { 20 }) as f64,
            ),
            12.0f64,
            if (corner as i32) != 0 {
                (c.depth * 0.6f64)
            } else {
                (if (r.exterior as i32) != 0 {
                    48.0f64
                } else {
                    body_depth(o)
                })
            },
        );
        if r.exterior {
            r.base = fmin(grade_height(p), z);
        }
        let x: f64 = if (corner as i32) != 0 {
            ((-c.width) * 0.5f64)
        } else {
            ((-w) * 0.5f64)
        };
        let y: f64 = (-c.depth) * 0.5f64 - (if (r.exterior as i32) != 0 { d } else { 0.0f64 });
        r.n = 4;
        (*(&raw mut r.q as *mut V).offset(0isize)) = cabinet_xy(c, x, y);
        (*(&raw mut r.q as *mut V).offset(1isize)) = cabinet_xy(c, x + w, y);
        (*(&raw mut r.q as *mut V).offset(2isize)) = cabinet_xy(c, x + w, y + d);
        (*(&raw mut r.q as *mut V).offset(3isize)) = cabinet_xy(c, x, y + d);
        r.center = mul(
            add(
                *(&raw mut r.q as *mut V).offset(0isize),
                *(&raw mut r.q as *mut V).offset(2isize),
            ),
            0.5f64,
        );
    }
    let mut highest: f64 = -(1e+300f64 as f32) as f64;
    let walls: *mut Json = get(p, c"walls".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(walls) {
            {
                let wall: *mut Json = at(walls, i);
                let floor0: *mut Json = find_id(
                    get(p, c"levels".as_ptr().cast_mut()),
                    text(wall, c"levelId".as_ptr().cast_mut()),
                );
                if !floor0.is_null()
                    && num(floor0, c"elevation".as_ptr().cast_mut()) >= elev - 1.0f64
                {
                    highest = fmax(
                        highest,
                        num(floor0, c"elevation".as_ptr().cast_mut())
                            + num(wall, c"height".as_ptr().cast_mut()),
                    );
                }
            }
            i += 1;
        }
    }
    r.roof = high_roof(p, &raw mut r);
    r.top = fmax(
        r.base + 12.0f64,
        (if (fpclassify(2, 1, -1i32, -2i32, 0, r.roof as f64) <= 0) {
            (r.roof + 24.0f64)
        } else {
            ((if (fpclassify(2, 1, -1i32, -2i32, 0, highest as f64) <= 0) {
                highest
            } else {
                r.ceiling
            }) + 36.0f64)
        }),
    );
    (*out) = r;
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn chimney_list(s: *mut Scene) {
    (*s).stacks = null_mut::<Chimney>();
    (*s).nstacks = 0;
    if (*s).framing {
        return;
    }
    let a: *mut Json = get((*s).plan, c"objects".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(a) {
            {
                let o: *mut Json = at(a, i);
                let mut c: Chimney = zeroed::<Chimney>();
                if get(
                    get(definition((*s).lib, o), c"fx".as_ptr().cast_mut()),
                    c"chimney".as_ptr().cast_mut(),
                )
                .is_null()
                    || !object_visible((*s).plan, o, c"fireplaces".as_ptr().cast_mut(), true)
                    || !chimney_info((*s).plan, o, &raw mut c)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if ((*s).nstacks % 8) == 0 {
                    (*s).stacks = (resize(
                        (*s).stacks as *mut c_void,
                        (size_of::<Chimney>() * (((*s).nstacks as usize) + 8usize)),
                    ) as *mut Chimney);
                }
                (*(*s).stacks.offset({
                    let place = &raw mut (*s).nstacks;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = c;
                if (*s).nstacks == 1024 {
                    break 'cycle1;
                }
            }
            i += 1;
        }
    }
}

unsafe fn add_cut(cuts: *mut *mut Json, c: *mut Chimney) {
    if (*cuts).is_null() {
        (*cuts) = node(ARRAY);
    }
    let q: *mut Json = push(*cuts, node(ARRAY));
    {
        let mut i: i32 = 0;
        while i < (*c).n {
            push(q, point(*(&raw mut (*c).q as *mut V).offset(i as isize)));
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn stack_holes(
    s: *mut Scene,
    floor0: *mut *mut Json,
    ceiling: *mut *mut Json,
) {
    let base: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
    let cap: f64 = base + num((*s).level, c"height".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < (*s).nstacks {
            {
                let c: *mut Chimney = (*s).stacks.offset(i as isize);
                if (*c).base < base - 0.5f64
                    && (*c).top > base + 0.5f64
                    && !is((*c).owner, c"levelId".as_ptr().cast_mut(), id((*s).level))
                {
                    add_cut(floor0, c);
                }
                if (*c).base <= cap + 0.5f64 && (*c).top > cap + 0.5f64 {
                    add_cut(ceiling, c);
                }
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn stack_roof_cuts(
    s: *mut Scene,
    roof: *mut Json,
    cuts: *mut Json,
) -> *mut Json {
    let mut result: *mut Json = copy(cuts);
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).nstacks {
            {
                let c: *mut Chimney = (*s).stacks.offset(i as isize);
                if (*c).short_pipe {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z: f64 = roof_z(roof, (*c).center);
                if z >= (*c).base - 0.5f64
                    && z < (*c).top + num(roof, c"thickness".as_ptr().cast_mut())
                {
                    add_cut(&raw mut result, c);
                }
            }
            i += 1;
        }
    }
    return result;
}

unsafe fn wall_void(list: *mut *mut Json, left: f64, right: f64, z: f64, top: f64, len: f64) {
    let a: f64 = fmax(0.0f64, left);
    let b: f64 = fmin(len, right);
    if b - a < 0.5f64 || top - z < 0.1f64 {
        return;
    }
    if (*list).is_null() {
        (*list) = node(ARRAY);
    }
    let cut: *mut Json = push(*list, node(OBJECT));
    setnum(cut, c"offset".as_ptr().cast_mut(), (a + b) * 0.5f64);
    setnum(cut, c"width".as_ptr().cast_mut(), b - a);
    setnum(cut, c"sill".as_ptr().cast_mut(), z);
    setnum(cut, c"height".as_ptr().cast_mut(), top - z);
    setbool(cut, c"masonryCut".as_ptr().cast_mut(), true);
}

#[no_mangle]
pub unsafe extern "C" fn masonry_cuts(s: *mut Scene, wall: *mut Json) -> *mut Json {
    if (*s).framing {
        return null_mut::<Json>();
    }
    let objects: *mut Json = get((*s).plan, c"objects".as_ptr().cast_mut());
    let mut list: *mut Json = null_mut::<Json>();
    let len: f64 = length(vec(wall));
    let base: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
    let half: f64 = num(wall, c"thickness".as_ptr().cast_mut()) * 0.5f64;
    let start: V = pt(wall, c"a".as_ptr().cast_mut());
    let u: V = unit(vec(wall));
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(objects) {
            {
                let o: *mut Json = at(objects, i);
                if !wall_contact(wall, o, true)
                    || !object_visible((*s).plan, o, c"fireplaces".as_ptr().cast_mut(), true)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let x: f64 = dot(sub(xy(o), start), u);
                let r: f64 = num(o, c"width".as_ptr().cast_mut()) * 0.5f64;
                let z: f64 = num(o, c"elevation".as_ptr().cast_mut());
                wall_void(
                    &raw mut list,
                    x - r,
                    x + r,
                    z,
                    z + num(o, c"height".as_ptr().cast_mut()),
                    len,
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < (*s).nstacks {
            {
                let mut c: Chimney = *(*s).stacks.offset(i as isize);
                if c.pipe {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let z: f64 = fmax(0.0f64, c.base - base);
                let top: f64 = fmin(num(wall, c"height".as_ptr().cast_mut()), c.top - base);
                if top - z < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let mut box_: Bounds = zeroed::<Bounds>();
                {
                    let mut j: i32 = 0;
                    while j < c.n {
                        {
                            let p: V = sub(*(&raw mut c.q as *mut V).offset(j as isize), start);
                            include(&raw mut box_, v(dot(u, p), cross(u, p)));
                        }
                        j += 1;
                    }
                }
                if fmin(box_.hi.y, half) - fmax(box_.lo.y, -half) > 0.5f64 {
                    wall_void(&raw mut list, box_.lo.x, box_.hi.x, z, top, len);
                }
            }
            i += 1;
        }
    }
    return list;
}

unsafe fn part(s: *mut Scene, o: *mut Json, slot: *mut i8, color0: u32) -> u32 {
    return surface_finish(
        s,
        o,
        slot,
        text(
            get(definition((*s).lib, o), c"slots".as_ptr().cast_mut()),
            slot,
        ),
        color0,
    );
}

unsafe fn raise_point(p: V, z: f64) -> V3 {
    return V3 {
        x: p.x,
        y: z,
        z: p.y,
    };
}

unsafe fn pipe_segment(s: *mut Scene, p: V, low: f64, high: f64, radius: f64, color0: u32) {
    if high - low < 0.001f64 {
        return;
    }
    cylinder_model(
        s,
        raise_point(p, low),
        raise_point(p, high),
        radius,
        radius,
        24,
        color0,
    );
}

#[no_mangle]
pub unsafe extern "C" fn chimney_model(s: *mut Scene) {
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*s).nstacks {
            {
                let mut c: Chimney = *(*s).stacks.offset(i as isize);
                let o: *mut Json = c.owner;
                let mut bottom: f64 = c.base;
                let mut top: f64 = c.top;
                if !(*s).only_level.is_null() {
                    let z: f64 = num((*s).level, c"elevation".as_ptr().cast_mut());
                    if !is(o, c"levelId".as_ptr().cast_mut(), id((*s).level)) {
                        bottom = fmax(bottom, z);
                    }
                    let levels: *mut Json = get((*s).plan, c"levels".as_ptr().cast_mut());
                    {
                        let mut j: i32 = 0;
                        while j < count(levels) {
                            {
                                let next: f64 =
                                    num(at(levels, j), c"elevation".as_ptr().cast_mut());
                                if next > z + 0.5f64 {
                                    top = fmin(top, next);
                                }
                            }
                            j += 1;
                        }
                    }
                } else if !is(o, c"levelId".as_ptr().cast_mut(), id((*s).level)) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if top <= bottom + 0.01f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if c.pipe {
                    let pipe: u32 = part(s, o, c"pipe".as_ptr().cast_mut(), 2237994u32);
                    let outer: u32 = part(s, o, c"chimney".as_ptr().cast_mut(), 11711929u32);
                    pipe_segment(s, c.center, bottom, fmin(top, c.ceiling), c.radius, pipe);
                    pipe_segment(
                        s,
                        c.center,
                        fmax(bottom, c.ceiling - 1.0f64),
                        fmin(top, c.ceiling + 1.0f64),
                        c.radius + 2.0f64,
                        pipe,
                    );
                    pipe_segment(
                        s,
                        c.center,
                        fmax(bottom, c.ceiling),
                        top,
                        c.radius + 1.0f64,
                        outer,
                    );
                    if !c.short_pipe && top == c.top {
                        pipe_segment(s, c.center, top - 2.0f64, top, c.radius + 2.0f64, outer);
                        cylinder_model(
                            s,
                            raise_point(c.center, top),
                            raise_point(c.center, top + 2.0f64),
                            c.radius + 3.0f64,
                            0.5f64,
                            24,
                            outer,
                        );
                    }
                } else {
                    let stone: u32 = part(s, o, c"masonry".as_ptr().cast_mut(), 10249552u32);
                    model_block(s, &raw mut c.q as *mut V, bottom, top, stone);
                    if top == c.top {
                        let mut q: [V; 4] = [zeroed::<V>(); 4];
                        if offset_ring(&raw mut c.q as *mut V, 4, -1.5f64, &raw mut q as *mut V) {
                            model_block(
                                s,
                                &raw mut q as *mut V,
                                top - 3.0f64,
                                top,
                                part(s, o, c"crown".as_ptr().cast_mut(), 12434095u32),
                            );
                        }
                        let radius: f64 = fmin(
                            5.0f64,
                            0.36f64
                                * fmin(
                                    dist(
                                        *(&raw mut c.q as *mut V).offset(0isize),
                                        *(&raw mut c.q as *mut V).offset(1isize),
                                    ),
                                    dist(
                                        *(&raw mut c.q as *mut V).offset(1isize),
                                        *(&raw mut c.q as *mut V).offset(2isize),
                                    ),
                                ),
                        );
                        pipe_segment(
                            s,
                            c.center,
                            top,
                            top + 5.0f64,
                            radius,
                            part(s, o, c"flue".as_ptr().cast_mut(), 11825484u32),
                        );
                        pipe_segment(
                            s,
                            c.center,
                            top + 5.0f64,
                            top + 5.05f64,
                            radius * 0.8f64,
                            3091238u32,
                        );
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn brick(
    s: *mut Scene,
    c: Cabinet,
    left: f64,
    right: f64,
    back: f64,
    front: f64,
    lo: f64,
    hi: f64,
    rgb: u32,
) {
    if left >= right || back >= front || hi <= lo {
        return;
    }
    let mut q: [V; 4] = [
        cabinet_xy(c, left, back),
        cabinet_xy(c, right, back),
        cabinet_xy(c, right, front),
        cabinet_xy(c, left, front),
    ];
    model_block(s, &raw mut q as *mut V, lo, hi, rgb);
}

unsafe fn firebox(
    s: *mut Scene,
    c: Cabinet,
    half: f64,
    face: f64,
    sill: f64,
    head: f64,
    recess: f64,
) {
    let o: *mut Json = c.owner;
    let firebrick: u32 = part(s, o, c"firebox".as_ptr().cast_mut(), 5586999u32);
    let metal: u32 = part(s, o, c"grate".as_ptr().cast_mut(), 3420462u32);
    let wood: u32 = part(s, o, c"logs".as_ptr().cast_mut(), 7951675u32);
    brick(
        s,
        c,
        -half,
        half,
        face - recess - 0.5f64,
        face - recess,
        sill,
        head,
        firebrick,
    );
    brick(
        s,
        c,
        -half,
        half,
        face - recess,
        face,
        sill,
        sill + 0.5f64,
        metal,
    );
    brick(
        s,
        c,
        -half,
        (-half) + 0.5f64,
        face - recess,
        face,
        sill,
        head,
        firebrick,
    );
    brick(
        s,
        c,
        half - 0.5f64,
        half,
        face - recess,
        face,
        sill,
        head,
        firebrick,
    );
    {
        let mut i: i32 = 0;
        while i < 7 {
            {
                let x: f64 = ((i - 3) as f64) * half * 0.24f64;
                brick(
                    s,
                    c,
                    x - 0.22f64,
                    x + 0.22f64,
                    face - recess * 0.84f64,
                    face - 1.0f64,
                    sill + 1.0f64,
                    sill + 2.0f64,
                    metal,
                );
            }
            i += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < 3 {
            {
                let a: V = cabinet_xy(
                    c,
                    (-half) * 0.84f64,
                    face - recess * (0.26f64 + (j as f64) * 0.21f64),
                );
                let b: V = cabinet_xy(
                    c,
                    half * 0.84f64,
                    face - recess * (0.32f64 + (j as f64) * 0.18f64),
                );
                cylinder_model(
                    s,
                    raise_point(a, sill + 3.0f64 + (j as f64) * 0.4f64),
                    raise_point(b, sill + 3.0f64 + (if j == 1 { 1.6f64 } else { 0.0f64 })),
                    1.4f64,
                    1.55f64,
                    12,
                    wood,
                );
            }
            j += 1;
        }
    }
    if option(c.props, c"fire".as_ptr().cast_mut(), true) {
        let flame: u32 = part(s, o, c"flame".as_ptr().cast_mut(), 16751900u32);
        let core: u32 = part(s, o, c"flameCore".as_ptr().cast_mut(), 16767867u32);
        brick(
            s,
            c,
            (-half) * 0.83f64,
            half * 0.83f64,
            face - recess * 0.78f64,
            face - 1.5f64,
            sill + 1.0f64,
            sill + 1.25f64,
            part(s, o, c"embers".as_ptr().cast_mut(), 13451021u32),
        );
        {
            let mut i: i32 = 0;
            while i < 9 {
                {
                    let x: f64 = ((i - 4) as f64) * half * 0.17f64;
                    let y: f64 = face - recess * (0.45f64 + 0.11f64 * sin((i as f64) * 7.0f64));
                    let h: f64 = (head - sill - 3.0f64)
                        * ((0.53f64 + 0.14f64 * cos((i as f64) * 2.3f64))
                            - 0.05f64 * fabs((i as f64) - 4.0f64));
                    {
                        let mut j: i32 = 0;
                        while j < 3 {
                            {
                                let angle: f64 = (if j == 2 {
                                    0.0f64
                                } else {
                                    ((((if j == 1 { 1 } else { (-1i32) }) as f64)
                                        * 3.141592653589793f64)
                                        / 5.0f64)
                                }) + 0.12f64 * cos((i as f64) * 3.7f64);
                                let width: f64 = fmin(half * 0.32f64, recess * 0.46f64)
                                    * (if j == 2 { 0.6f64 } else { 1.0f64 });
                                let axis: V =
                                    mul(add(mul(c.u, cos(angle)), mul(c.d, sin(angle))), width);
                                let center: V =
                                    cabinet_xy(c, x, y + (if j == 2 { 0.4f64 } else { 0.0f64 }));
                                let a: V = sub(center, axis);
                                let b: V = add(center, axis);
                                let low: f64 =
                                    sill + 3.0f64 + (if j == 2 { 0.2f64 } else { 0.0f64 });
                                let high: f64 = low + h * (if j == 2 { 0.6f64 } else { 1.0f64 });
                                model_quad(
                                    s,
                                    raise_point(a, low),
                                    raise_point(b, low),
                                    raise_point(b, high),
                                    raise_point(a, high),
                                    if j == 2 { core } else { flame },
                                );
                            }
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn hearth_mesh(s: *mut Scene, o: *mut Json, base: f64) -> bool {
    let masonry: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-fireplace-masonry".as_ptr().cast_mut(),
    );
    let prefab: bool = is(
        o,
        c"catalogId".as_ptr().cast_mut(),
        c"fx-fireplace-zero-clearance".as_ptr().cast_mut(),
    );
    if !masonry && !prefab {
        return false;
    }
    let c: Cabinet = cabinet((*s).plan, o);
    let p: *mut Json = c.props;
    let w: f64 = c.width * 0.5f64;
    let d: f64 = c.depth * 0.5f64;
    let top: f64 = base + c.height;
    if w < 8.0f64 || d < 5.0f64 || c.height < 20.0f64 {
        return false;
    }
    let face: f64 = if (masonry as i32) != 0 {
        (body_depth(o) - d)
    } else {
        (d - fmin(12.0f64, d * 0.6f64))
    };
    let sill: f64 = base
        + clamp(
            number(
                p,
                c"hearthHeight".as_ptr().cast_mut(),
                (if (prefab as i32) != 0 { 14 } else { 1 }) as f64,
            ),
            0.0f64,
            c.height - 18.0f64,
        );
    let half: f64 = clamp(
        number(p, c"fireboxWidth".as_ptr().cast_mut(), 36.0f64) * 0.5f64,
        5.0f64,
        w - 3.0f64,
    );
    let h: f64 = clamp(
        number(p, c"fireboxHeight".as_ptr().cast_mut(), 29.0f64),
        12.0f64,
        top - sill - 2.0f64,
    );
    let recess: f64 = clamp((d + face) - 4.0f64, 2.0f64, 20.0f64);
    let head: f64 = sill + h;
    let wall: u32 = part(
        s,
        o,
        if (masonry as i32) != 0 {
            c"masonry".as_ptr().cast_mut()
        } else {
            c"chase".as_ptr().cast_mut()
        },
        11042921u32,
    );
    brick(s, c, -w, w, -d, face - recess - 0.5f64, base, top, wall);
    brick(
        s,
        c,
        -w,
        -half,
        face - recess - 0.5f64,
        face,
        base,
        top,
        wall,
    );
    brick(s, c, half, w, face - recess - 0.5f64, face, base, top, wall);
    brick(
        s,
        c,
        -half,
        half,
        face - recess - 0.5f64,
        face,
        head,
        top,
        wall,
    );
    brick(
        s,
        c,
        -half,
        half,
        face - recess - 0.5f64,
        face,
        base,
        sill,
        wall,
    );
    if d > face {
        brick(
            s,
            c,
            -w,
            w,
            face,
            d,
            base,
            fmax(base + 1.0f64, sill),
            part(s, o, c"hearth".as_ptr().cast_mut(), 8221029u32),
        );
    }
    firebox(s, c, half, face, sill, head, recess);
    if (prefab as i32) != 0 || (flag(p, c"surround".as_ptr().cast_mut()) as i32) != 0 {
        let trim: u32 = part(s, o, c"surround".as_ptr().cast_mut(), 13552578u32);
        let extent: f64 = fmin(w, half + 7.0f64);
        brick(s, c, -extent, -half, face, face + 1.0f64, sill, head, trim);
        brick(s, c, half, extent, face, face + 1.0f64, sill, head, trim);
        brick(
            s,
            c,
            -extent,
            extent,
            face,
            face + 1.0f64,
            head,
            fmin(top, head + 7.0f64),
            trim,
        );
    }
    if option(p, c"mantel".as_ptr().cast_mut(), true) {
        let z: f64 = clamp(
            base + number(p, c"mantelHeight".as_ptr().cast_mut(), 54.0f64),
            head + 1.0f64,
            top,
        );
        let mantel: u32 = part(s, o, c"mantel".as_ptr().cast_mut(), 6836277u32);
        brick(s, c, -w, w, face, face + 7.0f64, z - 2.0f64, z, mantel);
        brick(
            s,
            c,
            (-w) + 0.75f64,
            w - 0.75f64,
            face,
            face + 4.0f64,
            z - 4.0f64,
            z - 2.0f64,
            mantel,
        );
    }
    return true;
}
