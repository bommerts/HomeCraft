use crate::*;
unsafe extern "C" fn stop_order(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = (*(a as *mut FencePost)).s;
    let y: f64 = (*(b as *mut FencePost)).s;
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe fn gate_here(gates: *mut Json, s: f64, tol: f64) -> bool {
    {
        let mut i: i32 = 0;
        while i < count(gates) {
            {
                let gate: *mut Json = at(gates, i);
                if fabs(num(gate, c"s".as_ptr().cast_mut()) - s)
                    < num(gate, c"width".as_ptr().cast_mut()) * 0.5f64 - tol
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

#[no_mangle]
pub unsafe extern "C" fn free_fence(f: *mut FenceLayout) {
    free((*f).post as *mut c_void);
    (*f) = zeroed::<FenceLayout>();
}

#[no_mangle]
pub unsafe extern "C" fn fence_layout(o: *mut Json) -> FenceLayout {
    let pts: *mut Json = get(o, c"pts".as_ptr().cast_mut());
    let gates: *mut Json = get(o, c"gates".as_ptr().cast_mut());
    let closed: bool = (flag(o, c"closed".as_ptr().cast_mut()) as i32) != 0 && count(pts) > 2;
    let len: f64 = site_path_length(pts, closed);
    let spacing: f64 = fmax(
        12.0f64,
        number(o, c"postSpacing".as_ptr().cast_mut(), 96.0f64),
    );
    let mut f: FenceLayout = FenceLayout {
        length: len,
        closed: closed,
        ..zeroed()
    };
    if len < 1.0f64 || count(pts) < 2 {
        return f;
    }
    let budget: f64 =
        ceil(len / spacing) + (count(pts) as f64) + (count(gates) as f64) * 2.0f64 + 3.0f64;
    if (!(fpclassify(2, 1, -1i32, -2i32, 0, budget as f64) <= 0) || budget > 8192.0f64) {
        f.limited = true;
        return f;
    }
    let stops: *mut FencePost = (resize(
        null_mut::<c_void>(),
        ((budget as usize) * size_of::<FencePost>()),
    ) as *mut FencePost);
    let mut n: i32 = 0;
    let mut s: f64 = 0.0f64;
    {
        let mut i: i32 = 1;
        while (i < count(pts) + (if (closed as i32) != 0 { 1 } else { 0 })) {
            {
                let d: f64 = dist(xy(at(pts, i - 1)), xy(at(pts, i % count(pts))));
                let pieces: i32 = fmax(1.0f64, ceil(d / spacing - 1e-06f64)) as i32;
                {
                    let mut j: i32 = 0;
                    while j < pieces {
                        (*stops.offset({
                            let place = &raw mut n;
                            let old = *place;
                            *place += 1;
                            old
                        } as isize)) = FencePost {
                            s: s + (d * (j as f64)) / (pieces as f64),
                            end: j == 0,
                            ..zeroed()
                        };
                        j += 1;
                    }
                }
                s += d;
            }
            i += 1;
        }
    }
    (*stops.offset({
        let place = &raw mut n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = FencePost {
        s: len,
        end: true,
        ..zeroed()
    };
    {
        let mut i: i32 = 0;
        while i < count(gates) {
            {
                let gate: *mut Json = at(gates, i);
                {
                    let mut k: i32 = -1i32;
                    while k <= 1 {
                        {
                            let q: f64 = num(gate, c"s".as_ptr().cast_mut())
                                + (k as f64) * num(gate, c"width".as_ptr().cast_mut()) * 0.5f64;
                            if q >= 0.0f64 && q <= len {
                                (*stops.offset({
                                    let place = &raw mut n;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = FencePost {
                                    s: q,
                                    end: true,
                                    ..zeroed()
                                };
                            }
                        }
                        k += 2;
                    }
                }
            }
            i += 1;
        }
    }
    qsort(
        stops as *mut c_void,
        n as usize,
        size_of::<FencePost>(),
        stop_order as *mut c_void,
    );
    let mut m: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle5: while i < n {
            {
                let a: FencePost = *stops.offset(i as isize);
                if gate_here(gates, a.s, 0.5f64) {
                    {
                        i += 1;
                        continue 'cycle5;
                    }
                }
                if (m != 0 && a.s - (*stops.offset((m - 1) as isize)).s < 0.5f64) {
                    {
                        let place = &raw mut (*stops.offset((m - 1) as isize)).end;
                        *place = ((*place as i32) | (a.end as i32)) != 0;
                        *place
                    };
                } else {
                    (*stops.offset({
                        let place = &raw mut m;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = a;
                }
            }
            i += 1;
        }
    }
    f.post = stops;
    {
        let mut i: i32 = 0;
        'cycle6: while i < m {
            {
                let mut a: FencePost = *stops.offset(i as isize);
                if (!a.end
                    && ((i > 0
                        && ((*stops.offset((i - 1) as isize)).end as i32) != 0
                        && a.s - (*stops.offset((i - 1) as isize)).s < 12.0f64)
                        || (i + 1 < m
                            && ((*stops.offset((i + 1) as isize)).end as i32) != 0
                            && (*stops.offset((i + 1) as isize)).s - a.s < 12.0f64)))
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                if ((closed as i32) != 0
                    && i == m - 1
                    && a.s >= len - 0.5f64
                    && (*stops.offset(0isize)).s < 0.5f64)
                {
                    {
                        i += 1;
                        continue 'cycle6;
                    }
                }
                a.p = site_path_at(pts, closed, a.s, &raw mut a.dir);
                (*stops.offset({
                    let place = &raw mut f.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = a;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < f.n {
            {
                let next: f64 = (if i + 1 < f.n {
                    (*stops.offset((i + 1) as isize)).s
                } else {
                    len
                });
                (*stops.offset(i as isize)).gate = gate_here(
                    gates,
                    ((*stops.offset(i as isize)).s + next) * 0.5f64,
                    0.0f64,
                );
            }
            i += 1;
        }
    }
    return f;
}

unsafe fn xyz0(p: V, z: f64) -> V3 {
    return V3 {
        x: p.x,
        y: z,
        z: p.y,
    };
}

unsafe fn graded_bar(
    s: *mut Scene,
    a: V,
    b: V,
    w: f64,
    lo0: f64,
    hi0: f64,
    lo1: f64,
    hi1: f64,
    rgb: u32,
) {
    if dist(a, b) < 0.001f64 || w <= 0.0f64 {
        return;
    }
    let off: V = mul(perp(unit(sub(b, a))), w * 0.5f64);
    let mut q: [V; 4] = [add(a, off), add(b, off), sub(b, off), sub(a, off)];
    let mut top: [V3; 4] = [zeroed::<V3>(); 4];
    let mut base: [V3; 4] = [zeroed::<V3>(); 4];
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let end: bool = i == 1 || i == 2;
                (*(&raw mut top as *mut V3).offset(i as isize)) = xyz0(
                    *(&raw mut q as *mut V).offset(i as isize),
                    if (end as i32) != 0 { hi1 } else { hi0 },
                );
                (*(&raw mut base as *mut V3).offset(i as isize)) = xyz0(
                    *(&raw mut q as *mut V).offset(i as isize),
                    if (end as i32) != 0 { lo1 } else { lo0 },
                );
            }
            i += 1;
        }
    }
    model_quad(
        s,
        *(&raw mut top as *mut V3).offset(0isize),
        *(&raw mut top as *mut V3).offset(1isize),
        *(&raw mut top as *mut V3).offset(2isize),
        *(&raw mut top as *mut V3).offset(3isize),
        rgb,
    );
    model_quad(
        s,
        *(&raw mut base as *mut V3).offset(3isize),
        *(&raw mut base as *mut V3).offset(2isize),
        *(&raw mut base as *mut V3).offset(1isize),
        *(&raw mut base as *mut V3).offset(0isize),
        rgb,
    );
    {
        let mut i: i32 = 0;
        while i < 4 {
            {
                let j: i32 = (i + 1) % 4;
                model_quad(
                    s,
                    *(&raw mut base as *mut V3).offset(i as isize),
                    *(&raw mut base as *mut V3).offset(j as isize),
                    *(&raw mut top as *mut V3).offset(j as isize),
                    *(&raw mut top as *mut V3).offset(i as isize),
                    rgb,
                );
            }
            i += 1;
        }
    }
}

unsafe fn ground(s: *mut Scene, q: V) -> f64 {
    return landscape_height(
        (*s).ground,
        q,
        number(
            settings((*s).plan),
            c"grade".as_ptr().cast_mut(),
            grade_height((*s).plan),
        ),
    );
}

unsafe fn fence_model(s: *mut Scene, o: *mut Json) {
    let mut f: FenceLayout = fence_layout(o);
    let h: f64 = num(o, c"height".as_ptr().cast_mut());
    let iron: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"wrought-iron".as_ptr().cast_mut(),
    );
    let chain: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"chain-link".as_ptr().cast_mut(),
    );
    let split: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"split-rail".as_ptr().cast_mut(),
    );
    let horizontal: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"horizontal".as_ptr().cast_mut(),
    );
    let picket: bool = is(
        o,
        c"style".as_ptr().cast_mut(),
        c"picket".as_ptr().cast_mut(),
    );
    let finish: *mut i8 = if (iron as i32) != 0 {
        c"metal-black".as_ptr().cast_mut()
    } else {
        (if (chain as i32) != 0 {
            c"metal-galvanized".as_ptr().cast_mut()
        } else {
            (if (picket as i32) != 0 {
                c"paint-white".as_ptr().cast_mut()
            } else {
                c"wood-cedar".as_ptr().cast_mut()
            })
        })
    };
    let base: u32 = (if (iron as i32) != 0 {
        2434088
    } else {
        (if (chain as i32) != 0 {
            9738138
        } else {
            (if (picket as i32) != 0 {
                16776950
            } else {
                11897184
            })
        })
    }) as u32;
    let posts: u32 = surface_finish(s, o, c"posts".as_ptr().cast_mut(), finish, base);
    let rails: u32 = surface_finish(s, o, c"rails".as_ptr().cast_mut(), finish, base);
    let boards: u32 = surface_finish(s, o, c"boards".as_ptr().cast_mut(), finish, base);
    let mut budget: i32 = 50000;
    {
        let mut i: i32 = 0;
        'cycle1: while i < f.n {
            {
                let post: FencePost = *f.post.offset(i as isize);
                let a: V = post.p;
                let z: f64 = ground(s, a);
                let cap: f64 = z + h + ((if (split as i32) != 0 { 6 } else { 3 }) as f64);
                if chain {
                    cylinder_model(
                        s,
                        xyz0(a, z - 3.0f64),
                        xyz0(a, cap),
                        1.25f64,
                        1.25f64,
                        8,
                        posts,
                    );
                } else {
                    let mut q: [V; 4] = [zeroed::<V>(); 4];
                    let width: f64 = (if (iron as i32) != 0 {
                        2
                    } else {
                        (if (split as i32) != 0 { 5 } else { 4 })
                    }) as f64;
                    footprint(
                        a,
                        atan2(post.dir.y, post.dir.x),
                        width,
                        width,
                        &raw mut q as *mut V,
                    );
                    model_block(s, &raw mut q as *mut V, z - 3.0f64, cap, posts);
                    if !split {
                        footprint(
                            a,
                            atan2(post.dir.y, post.dir.x),
                            width + 1.0f64,
                            width + 1.0f64,
                            &raw mut q as *mut V,
                        );
                        model_block(s, &raw mut q as *mut V, cap, cap + 1.0f64, posts);
                    }
                }
                if !f.closed && i + 1 == f.n {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let b: V = (*f.post.offset(((i + 1) % f.n) as isize)).p;
                let u: V = unit(sub(b, a));
                let length0: f64 = dist(a, b);
                if length0 < 1.0f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z1: f64 = ground(s, b);
                let rails0: i32 = if (split as i32) != 0 { 3 } else { 2 };
                {
                    let mut j: i32 = 0;
                    while j < rails0 {
                        {
                            let y: f64 = if (split as i32) != 0 {
                                ((h * ((j + 1) as f64)) / 3.0f64)
                            } else {
                                (if j != 0 {
                                    (h - ((if (chain as i32) != 0 { 0 } else { 7 }) as f64))
                                } else {
                                    7.0f64
                                })
                            };
                            if chain {
                                cylinder_model(
                                    s,
                                    xyz0(a, z + y),
                                    xyz0(b, z1 + y),
                                    0.7f64,
                                    0.7f64,
                                    8,
                                    rails,
                                );
                            } else {
                                graded_bar(
                                    s,
                                    a,
                                    b,
                                    if (iron as i32) != 0 {
                                        1.5f64
                                    } else {
                                        ((if (split as i32) != 0 { 3 } else { 2 }) as f64)
                                    },
                                    (z + y) - 1.5f64,
                                    z + y + 1.5f64,
                                    (z1 + y) - 1.5f64,
                                    z1 + y + 1.5f64,
                                    rails,
                                );
                            }
                        }
                        j += 1;
                    }
                }
                if post.gate {
                    graded_bar(
                        s,
                        a,
                        b,
                        2.0f64,
                        z + 6.0f64,
                        z + 9.0f64,
                        (z1 + h) - 10.0f64,
                        (z1 + h) - 7.0f64,
                        rails,
                    );
                }
                if ((split as i32) != 0 || budget <= 0) {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if horizontal {
                    let n: i32 = clamp(round(h / 6.0f64), 1.0f64, 100.0f64) as i32;
                    {
                        let mut j: i32 = 0;
                        while j < n && budget > 0 {
                            {
                                let bottom: f64 = 2.0f64 + ((h - 2.0f64) * (j as f64)) / (n as f64);
                                let top: f64 = (bottom + (h - 2.0f64) / (n as f64)) - 0.45f64;
                                graded_bar(
                                    s,
                                    a,
                                    b,
                                    1.0f64,
                                    z + bottom,
                                    z + top,
                                    z1 + bottom,
                                    z1 + top,
                                    boards,
                                );
                            }
                            {
                                j += 1;
                                budget -= 1
                            };
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let pitch: f64 = if (chain as i32) != 0 {
                    4.0f64
                } else {
                    (if (iron as i32) != 0 {
                        5.0f64
                    } else {
                        (if (picket as i32) != 0 { 6.0f64 } else { 5.6f64 })
                    })
                };
                let n: i32 = clamp(round(length0 / pitch), 1.0f64, 512.0f64) as i32;
                if chain {
                    let spacing: f64 = length0 / (n as f64);
                    {
                        let mut k: i32 = -n;
                        while k <= n && budget > 0 {
                            {
                                let mut side: i32 = -1i32;
                                'cycle5: while side <= 1 {
                                    {
                                        let t0: f64 = clamp((k as f64) * spacing, 0.0f64, length0);
                                        let t1: f64 = clamp(
                                            ((k as f64) * spacing + h) - 8.0f64,
                                            0.0f64,
                                            length0,
                                        );
                                        if t1 <= t0 {
                                            {
                                                side += 2;
                                                continue 'cycle5;
                                            }
                                        }
                                        let x0: f64 = if side < 0 { (length0 - t0) } else { t0 };
                                        let x1: f64 = if side < 0 { (length0 - t1) } else { t1 };
                                        let start: V = add(a, mul(u, x0));
                                        let end: V = add(a, mul(u, x1));
                                        let y0: f64 = (z + ((z1 - z) * x0) / length0 + 5.0f64 + t0)
                                            - (k as f64) * spacing;
                                        let y1: f64 = (z + ((z1 - z) * x1) / length0 + 5.0f64 + t1)
                                            - (k as f64) * spacing;
                                        cylinder_model(
                                            s,
                                            xyz0(start, y0),
                                            xyz0(end, y1),
                                            0.085f64,
                                            0.085f64,
                                            4,
                                            boards,
                                        );
                                        budget -= 1;
                                    }
                                    side += 2;
                                }
                            }
                            k += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    'cycle6: while j < n && budget > 0 {
                        {
                            let t: f64 = ((j as f64) + 0.5f64) / (n as f64);
                            let bottom: f64 = z + (z1 - z) * t + 2.0f64;
                            let q: V = add(
                                add(a, mul(sub(b, a), t)),
                                mul(perp(u), if (iron as i32) != 0 { 0.0f64 } else { 1.4f64 }),
                            );
                            let w: f64 = if (iron as i32) != 0 {
                                0.65f64
                            } else {
                                (if (picket as i32) != 0 {
                                    3.5f64
                                } else {
                                    (length0 / (n as f64) - 0.12f64)
                                })
                            };
                            if w <= 0.0f64 {
                                {
                                    {
                                        j += 1;
                                        budget -= 1
                                    };
                                    continue 'cycle6;
                                }
                            }
                            let arm: V = mul(u, w * 0.5f64);
                            bar_model(
                                s,
                                sub(q, arm),
                                add(q, arm),
                                if (iron as i32) != 0 { 0.65f64 } else { 0.85f64 },
                                bottom,
                                (bottom + h) - 2.0f64,
                                boards,
                            );
                            if (picket as i32) != 0 || (iron as i32) != 0 {
                                cylinder_model(
                                    s,
                                    xyz0(q, (bottom + h) - 2.0f64),
                                    xyz0(q, bottom + h + 0.75f64),
                                    w * 0.48f64,
                                    0.0f64,
                                    4,
                                    boards,
                                );
                            }
                        }
                        {
                            j += 1;
                            budget -= 1
                        };
                    }
                }
            }
            i += 1;
        }
    }
    free_fence(&raw mut f);
}

unsafe fn wall_heights(field: *mut TerrainField, o: *mut Json, p: V, dir: V, grade: f64) -> Range1 {
    let mut a: f64 = landscape_height(field, p, grade);
    let mut b: f64 = a;
    if is(
        o,
        c"kind".as_ptr().cast_mut(),
        c"retaining".as_ptr().cast_mut(),
    ) {
        let off: V = mul(
            perp(dir),
            num(o, c"thickness".as_ptr().cast_mut()) * 0.5f64 + 8.0f64,
        );
        a = landscape_height(field, add(p, off), grade);
        b = landscape_height(field, sub(p, off), grade);
    }
    return Range1 {
        lo: fmin(a, b) - 6.0f64,
        hi: fmax(a, b) + num(o, c"height".as_ptr().cast_mut()),
    };
}

#[no_mangle]
pub unsafe extern "C" fn terrain_wall(
    scene: *mut Scene,
    field: *mut TerrainField,
    o: *mut Json,
    grade: f64,
) -> f64 {
    let line: *mut Json = site_path(o, false);
    let material: u32 = if !scene.is_null() {
        surface_finish(
            scene,
            o,
            c"surface".as_ptr().cast_mut(),
            text(o, c"material".as_ptr().cast_mut()),
            13025720u32,
        )
    } else {
        0u32
    };
    let mut area: f64 = 0.0f64;
    let total: f64 = site_path_length(line, false);
    let mut start: f64 = 0.0f64;
    let divisions: i32 = clamp(ceil(total / 24.0f64), 1.0f64, 65536.0f64) as i32;
    let mut station: i32 = 1;
    let mut h: Range1 = zeroed::<Range1>();
    let mut first: bool = true;
    {
        let mut i: i32 = 1;
        'cycle1: while i < count(line) {
            {
                let a: V = xy(at(line, i - 1));
                let b: V = xy(at(line, i));
                let d: V = sub(b, a);
                let u: V = unit(d);
                let end: f64 = start + length(d);
                if end <= start + 1e-09f64 {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                if first {
                    h = wall_heights(field, o, a, u, grade);
                }
                first = false;
                let mut last: V = a;
                'cycle2: loop {
                    let s: f64 = (total * (station as f64)) / (divisions as f64);
                    let vertex: bool = station >= divisions || s >= end - 1e-08f64;
                    let next: V = if (vertex as i32) != 0 {
                        b
                    } else {
                        add(a, mul(u, s - start))
                    };
                    let t: Range1 = wall_heights(field, o, next, u, grade);
                    area += dist(last, next) * ((((h.hi - h.lo) + t.hi) - t.lo) * 0.5f64 - 6.0f64);
                    if !scene.is_null() {
                        graded_bar(
                            scene,
                            last,
                            next,
                            num(o, c"thickness".as_ptr().cast_mut()),
                            h.lo,
                            h.hi,
                            t.lo,
                            t.hi,
                            material,
                        );
                    }
                    h = t;
                    last = next;
                    if s <= end + 1e-08f64 && station < divisions {
                        station += 1;
                    }
                    if vertex {
                        break 'cycle2;
                    }
                }
                start = end;
            }
            i += 1;
        }
    }
    drop(line);
    return fmax(0.0f64, area);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Hardscape {
    pub scene: *mut Scene,
    pub o: *mut Json,
    pub grade: f64,
    pub curb: f64,
    pub thickness: f64,
    pub water: f64,
    pub pond: bool,
    pub surface: u32,
    pub side: u32,
}
unsafe fn paved_top(h: *mut Hardscape, p: V) -> f64 {
    return if ((*h).pond as i32) != 0 {
        (*h).water
    } else {
        (paving_height((*(*h).scene).ground, (*h).o, p, (*h).grade) + (*h).curb)
    };
}

unsafe extern "C" fn slab_face(context: *mut c_void, a: V, b: V, c: V) {
    let h: *mut Hardscape = context as *mut Hardscape;
    let s: *mut Scene = (*h).scene;
    let mut pts: [V; 3] = [a, b, c];
    let mut upper: [V3; 3] = [zeroed::<V3>(); 3];
    let mut lower: [V3; 3] = [zeroed::<V3>(); 3];
    {
        let mut i: i32 = 0;
        while i < 3 {
            {
                let z: f64 = paved_top(h, *(&raw mut pts as *mut V).offset(i as isize));
                (*(&raw mut upper as *mut V3).offset(i as isize)) =
                    xyz0(*(&raw mut pts as *mut V).offset(i as isize), z);
                (*(&raw mut lower as *mut V3).offset(i as isize)) = xyz0(
                    *(&raw mut pts as *mut V).offset(i as isize),
                    z - (*h).thickness,
                );
            }
            i += 1;
        }
    }
    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>((*s).triangle)(
        (*s).user,
        *(&raw mut upper as *mut V3).offset(0isize),
        *(&raw mut upper as *mut V3).offset(2isize),
        *(&raw mut upper as *mut V3).offset(1isize),
        (*h).surface,
    );
    if (*h).pond {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>((*s).triangle)(
            (*s).user,
            *(&raw mut lower as *mut V3).offset(0isize),
            *(&raw mut lower as *mut V3).offset(2isize),
            *(&raw mut lower as *mut V3).offset(1isize),
            (*h).side,
        );
    } else {
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>((*s).triangle)(
            (*s).user,
            *(&raw mut lower as *mut V3).offset(0isize),
            *(&raw mut lower as *mut V3).offset(1isize),
            *(&raw mut lower as *mut V3).offset(2isize),
            (*h).side,
        );
    }
}

unsafe fn draped_slab(h: *mut Hardscape, ring: *mut Json) {
    let s: *mut Scene = (*h).scene;
    let mut rings: *mut Json = node(ARRAY);
    push(rings, ring);
    if !(*h).pond && !(*s).ground.is_null() && count((*(*s).ground).perimeter) >= 3 {
        let clip: *mut Json = node(ARRAY);
        push(clip, copy((*(*s).ground).perimeter));
        let cut: *mut Json = shape_boolean(rings, clip, SHAPE_INTERSECTION);
        drop(clip);
        if !cut.is_null() {
            drop(rings);
            rings = cut;
        }
    }
    terrain_triangles(
        (*s).ground,
        rings,
        slab_face as *mut c_void,
        h as *mut c_void,
    );
    {
        let mut k: i32 = 0;
        while k < count(rings) {
            {
                let loop_: *mut Json = at(rings, k);
                {
                    let mut i: i32 = 0;
                    while i < count(loop_) {
                        {
                            let start: V = xy(at(loop_, i));
                            let end: V = xy(at(loop_, (i + 1) % count(loop_)));
                            let n: i32 =
                                clamp(ceil(dist(start, end) / 12.0f64), 1.0f64, 512.0f64) as i32;
                            let mut prev: V3 = zeroed::<V3>();
                            let mut below: V3 = zeroed::<V3>();
                            {
                                let mut j: i32 = 0;
                                while j <= n {
                                    {
                                        let q: V = add(
                                            start,
                                            mul(sub(end, start), (j as f64) / (n as f64)),
                                        );
                                        let z: f64 = if ((*h).pond as i32) != 0 {
                                            ground(s, q)
                                        } else {
                                            paved_top(h, q)
                                        };
                                        let up: V3 = xyz0(q, z);
                                        let down: V3 = xyz0(
                                            q,
                                            (if ((*h).pond as i32) != 0 {
                                                (*h).water
                                            } else {
                                                z
                                            }) - (*h).thickness,
                                        );
                                        if j != 0 {
                                            model_quad(s, prev, below, down, up, (*h).side);
                                        }
                                        prev = up;
                                        below = down;
                                    }
                                    j += 1;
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
    drop(rings);
}

unsafe fn paved_model(s: *mut Scene, o: *mut Json) {
    let ring: *mut Json = site_polygon(o);
    let depth: f64 = number(o, c"thickness".as_ptr().cast_mut(), 4.0f64);
    let mut h: Hardscape = Hardscape {
        scene: s,
        o: o,
        grade: number(
            settings((*s).plan),
            c"grade".as_ptr().cast_mut(),
            grade_height((*s).plan),
        ),
        thickness: depth + fmax(0.0f64, number(o, c"raise".as_ptr().cast_mut(), 1.0f64)),
        water: f64::INFINITY,
        pond: is(o, c"kind".as_ptr().cast_mut(), c"pond".as_ptr().cast_mut()),
        ..zeroed()
    };
    h.surface = surface_finish(
        s,
        o,
        c"surface".as_ptr().cast_mut(),
        text(o, c"material".as_ptr().cast_mut()),
        (if (h.pond as i32) != 0 {
            5872822
        } else {
            12499899
        }) as u32,
    );
    h.side = if (h.pond as i32) != 0 {
        surface_finish(
            s,
            o,
            c"bank".as_ptr().cast_mut(),
            c"dirt".as_ptr().cast_mut(),
            8940618u32,
        )
    } else {
        h.surface
    };
    if h.pond {
        {
            let mut i: i32 = 0;
            while i < count(ring) {
                {
                    let a: V = xy(at(ring, i));
                    let b: V = xy(at(ring, (i + 1) % count(ring)));
                    let n: i32 = clamp(ceil(dist(a, b) / 12.0f64), 1.0f64, 512.0f64) as i32;
                    {
                        let mut k: i32 = 0;
                        while k < n {
                            h.water = fmin(
                                h.water,
                                ground(s, add(a, mul(sub(b, a), (k as f64) / (n as f64)))) - 4.0f64,
                            );
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        h.thickness = fmax(
            6.0f64,
            fabs(number(o, c"raise".as_ptr().cast_mut(), -12i32 as f64)),
        );
    }
    draped_slab(&raw mut h, ring);
    if (flag(o, c"curb".as_ptr().cast_mut()) as i32) != 0
        && (is(o, c"shape".as_ptr().cast_mut(), c"line".as_ptr().cast_mut()) as i32) != 0
    {
        let line: *mut Json = site_path(o, false);
        h.surface = {
            let value = surface_finish(
                s,
                o,
                c"curb".as_ptr().cast_mut(),
                c"concrete".as_ptr().cast_mut(),
                10855840u32,
            );
            h.side = value;
            value
        };
        h.curb = number(o, c"curbHeight".as_ptr().cast_mut(), 6.0f64);
        h.thickness = h.curb + depth;
        let w: f64 = fmin(6.0f64, num(o, c"width".as_ptr().cast_mut()) * 0.5f64);
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                {
                    let edge: *mut Json = site_offset(
                        line,
                        (num(o, c"width".as_ptr().cast_mut()) - w) * (k as f64) * 0.5f64,
                        false,
                    );
                    let strip: *mut Json = site_offset(edge, w * 0.5f64, false);
                    let outer: *mut Json = site_offset(edge, (-w) * 0.5f64, false);
                    {
                        let mut i: i32 = count(outer) - 1;
                        while i >= 0 {
                            push(strip, copy(at(outer, i)));
                            i -= 1;
                        }
                    }
                    drop(outer);
                    drop(edge);
                    draped_slab(&raw mut h, strip);
                }
                k += 2;
            }
        }
        drop(line);
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Walkway {
    pub o: *mut Json,
    pub q: *mut V,
    pub n: i32,
    pub box_: Bounds,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub struct WalkSite {
    pub field: *mut TerrainField,
    pub grade: f64,
    pub below: f64,
    paving: *mut Walkway,
    pub n: i32,
}
// Prepare the paving polygons once per movement or route. The terrain
// snapshot and all paths are released together when sampling is finished.

#[no_mangle]
pub unsafe extern "C" fn walk_site(p: *mut Json) -> *mut WalkSite {
    let paving: *mut Json = get(p, c"paved".as_ptr().cast_mut());
    let t: *mut Json = get(p, c"terrain".as_ptr().cast_mut());
    if (t.is_null() || (flag(t, c"cleared".as_ptr().cast_mut()) as i32) != 0) && count(paving) == 0
    {
        return null_mut::<WalkSite>();
    }
    let site: *mut WalkSite =
        (resize(null_mut::<c_void>(), size_of::<WalkSite>()) as *mut WalkSite);
    (*site) = WalkSite {
        field: terrain_field(p),
        grade: number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p)),
        ..zeroed()
    };
    (*site).below = if !(*site).field.is_null() {
        terrain_bottom((*site).field, t)
    } else {
        (*site).grade
    };
    let mut vertices: i32 = 0;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(paving) {
            {
                let o: *mut Json = at(paving, i);
                if (is(o, c"kind".as_ptr().cast_mut(), c"pond".as_ptr().cast_mut()) as i32) != 0
                    || vertices >= 524288
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let ring: *mut Json = site_polygon(o);
                if count(ring) >= 3 && count(ring) <= 524288 - vertices {
                    if ((*site).n % 16) == 0 {
                        (*site).paving = (resize(
                            (*site).paving as *mut c_void,
                            ((((*site).n as usize) + 16usize) * size_of::<Walkway>()),
                        ) as *mut Walkway);
                    }
                    let w: *mut Walkway = (*site).paving.offset({
                        let place = &raw mut (*site).n;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize);
                    (*w) = Walkway {
                        o: o,
                        n: count(ring),
                        ..zeroed()
                    };
                    vertices += (*w).n;
                    (*w).q = (resize(null_mut::<c_void>(), (((*w).n as usize) * size_of::<V>()))
                        as *mut V);
                    {
                        let mut j: i32 = 0;
                        while j < count(ring) {
                            {
                                (*(*w).q.offset(j as isize)) = xy(at(ring, j));
                                include(&raw mut (*w).box_, *(*w).q.offset(j as isize));
                            }
                            j += 1;
                        }
                    }
                }
                drop(ring);
            }
            i += 1;
        }
    }
    return site;
}

#[no_mangle]
pub unsafe extern "C" fn walk_site_free(site: *mut WalkSite) {
    if !site.is_null() {
        terrain_free((*site).field);
        {
            let mut i: i32 = 0;
            while i < (*site).n {
                free((*(*site).paving.offset(i as isize)).q as *mut c_void);
                i += 1;
            }
        }
        free((*site).paving as *mut c_void);
        free(site as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn walk_site_height(site: *mut WalkSite, pos: V, limit: f64) -> f64 {
    if site.is_null() {
        return -(1e+300f64 as f32) as f64;
    }
    let field: *mut TerrainField = (*site).field;
    if !field.is_null() && !in_outline((*field).perimeter, pos) {
        return (if (*site).below <= limit {
            (*site).below
        } else {
            (-(1e+300f64 as f32) as f64)
        });
    }
    let mut best: f64 = -(1e+300f64 as f32) as f64;
    if !field.is_null() && (terrain_inside(field, pos) as i32) != 0 {
        let surface: f64 = site_height(field, pos, (*site).grade) - 0.6f64;
        if surface <= limit {
            best = surface;
        }
    }
    {
        let mut i: i32 = 0;
        'cycle1: while i < (*site).n {
            {
                let w: *mut Walkway = (*site).paving.offset(i as isize);
                if pos.x < (*w).box_.lo.x
                    || pos.x > (*w).box_.hi.x
                    || pos.y < (*w).box_.lo.y
                    || pos.y > (*w).box_.hi.y
                    || !inside(pos, (*w).q, (*w).n)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let z: f64 = paving_height(field, (*w).o, pos, (*site).grade);
                if z <= limit && z > best {
                    best = z;
                }
            }
            i += 1;
        }
    }
    return best;
}

#[no_mangle]
pub unsafe extern "C" fn walk_level_base(
    p: *mut Json,
    level: *mut Json,
    site: *mut WalkSite,
    pos: V,
) -> f64 {
    let mut own: Faces = zeroed::<Faces>();
    let mut rooms: *mut Faces = &raw mut own;
    if p == plan() && floor_data() == level && app.faces.n != 0 {
        rooms = &raw mut app.faces;
    } else if count(get(p, c"walls".as_ptr().cast_mut())) != 0 {
        own = detect(p, id(level));
    }
    let room: i32 = if !(*rooms).room.is_null() {
        room_at(rooms, pos)
    } else {
        (-1i32)
    };
    let mut z: f64 = 0.0;
    if room >= 0
        && !is(
            (*(*rooms).room.offset(room as isize)).tag,
            c"type".as_ptr().cast_mut(),
            c"open-below".as_ptr().cast_mut(),
        )
    {
        z = num(level, c"elevation".as_ptr().cast_mut()) + room_offset(p, level, rooms, pos);
    } else {
        z = if level == site_floor(p) {
            walk_site_height(site, pos, f64::INFINITY)
        } else {
            (-(1e+300f64 as f32) as f64)
        };
    }
    let slabs: *mut Json = get(p, c"slabs".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(slabs) {
            {
                let slab: *mut Json = at(slabs, i);
                let top: f64 = num(level, c"elevation".as_ptr().cast_mut())
                    + num(slab, c"top".as_ptr().cast_mut());
                if (top <= z
                    || (flag(slab, c"hole".as_ptr().cast_mut()) as i32) != 0
                    || !is(slab, c"levelId".as_ptr().cast_mut(), id(level))
                    || !in_outline(get(slab, c"pts".as_ptr().cast_mut()), pos))
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let cuts: *mut Json = slab_cuts(p, slab);
                let mut opening: bool = false;
                {
                    let mut j: i32 = 0;
                    'cycle2: while j < count(cuts) {
                        if in_outline(at(cuts, j), pos) {
                            opening = true;
                            break 'cycle2;
                        }
                        j += 1;
                    }
                }
                drop(cuts);
                if !opening {
                    z = top;
                }
            }
            i += 1;
        }
    }
    free_faces(&raw mut own);
    return z;
}

#[no_mangle]
pub unsafe extern "C" fn walk_base_at(p: *mut Json, level: *mut Json, pos: V) -> f64 {
    let base: f64 = num(level, c"elevation".as_ptr().cast_mut());
    let deck: f64 = deck_surface(p, level, pos, base);
    if (fpclassify(2, 1, -1i32, -2i32, 0, deck as f64) <= 0) {
        return deck;
    }
    let ground: bool = level == site_floor(p);
    let site: *mut WalkSite = (if (ground as i32) != 0 {
        walk_site(p)
    } else {
        null_mut::<WalkSite>()
    });
    let z: f64 = walk_level_base(p, level, site, pos);
    walk_site_free(site);
    if (fpclassify(2, 1, -1i32, -2i32, 0, z as f64) <= 0) {
        return z;
    }
    return if (ground as i32) != 0 {
        number(settings(p), c"grade".as_ptr().cast_mut(), grade_height(p))
    } else {
        base
    };
}

#[no_mangle]
pub unsafe extern "C" fn landscape_model(s: *mut Scene) {
    let mut sets: [*mut i8; 3] = [
        c"paved".as_ptr().cast_mut(),
        c"terrainWalls".as_ptr().cast_mut(),
        c"fences".as_ptr().cast_mut(),
    ];
    {
        let mut j: i32 = 0;
        while (j < ((size_of::<[*mut i8; 3]>() / size_of::<*mut i8>()) as i32)) {
            {
                let a: *mut Json = get(
                    (*s).plan,
                    *(&raw mut sets as *mut *mut i8).offset(j as isize),
                );
                {
                    let mut i: i32 = 0;
                    'cycle2: while i < count(a) {
                        {
                            let o: *mut Json = at(a, i);
                            if !object_visible((*s).plan, o, c"site".as_ptr().cast_mut(), true) {
                                {
                                    i += 1;
                                    continue 'cycle2;
                                }
                            }
                            scene_part(s, o, c"site".as_ptr().cast_mut());
                            if j == 0 {
                                paved_model(s, o);
                            } else if j == 1 {
                                terrain_wall(
                                    s,
                                    (*s).ground,
                                    o,
                                    number(
                                        settings((*s).plan),
                                        c"grade".as_ptr().cast_mut(),
                                        grade_height((*s).plan),
                                    ),
                                );
                            } else {
                                fence_model(s, o);
                            }
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
}
