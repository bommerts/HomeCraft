use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Raster {
    pub map: *mut SunMap,
    pub bounds: Bounds,
}
unsafe fn project_sun(m: *mut SunMap, q: V3) -> V {
    return sub(
        v(q.x, q.z),
        mul((*m).offset, fmax(0.0f64, q.y - (*m).grade)),
    );
}

unsafe extern "C" fn ignore_glass(arg: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    arg;
    a;
    b;
    c;
    rgb;
}

unsafe extern "C" fn shadow_triangle(data: *mut c_void, a: V3, b: V3, c: V3, rgb: u32) {
    rgb;
    let r: *mut Raster = data as *mut Raster;
    let m: *mut SunMap = (*r).map;
    if fmax(a.y, fmax(b.y, c.y)) <= (*m).grade + 0.01f64 {
        return;
    }
    let mut p: [V; 3] = [project_sun(m, a), project_sun(m, b), project_sun(m, c)];
    let mut h: [f64; 3] = [a.y, b.y, c.y];
    {
        let mut i: i32 = 0;
        while i < 3 {
            if (!(fpclassify(
                2,
                1,
                -1i32,
                -2i32,
                0,
                (*(&raw mut p as *mut V).offset(i as isize)).x as f64,
            ) <= 0)
                || !(fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    (*(&raw mut p as *mut V).offset(i as isize)).y as f64,
                ) <= 0)
                || fabs((*(&raw mut p as *mut V).offset(i as isize)).x) > 1000000000.0f64
                || fabs((*(&raw mut p as *mut V).offset(i as isize)).y) > 1000000000.0f64
                || !(fpclassify(
                    2,
                    1,
                    -1i32,
                    -2i32,
                    0,
                    *(&raw mut h as *mut f64).offset(i as isize) as f64,
                ) <= 0))
            {
                return;
            }
            i += 1;
        }
    }
    if (*m).height_map.is_null() {
        {
            let mut i: i32 = 0;
            while i < 3 {
                include(
                    &raw mut (*r).bounds,
                    *(&raw mut p as *mut V).offset(i as isize),
                );
                i += 1;
            }
        }
        return;
    }
    {
        let mut i: i32 = 0;
        while i < 3 {
            (*(&raw mut p as *mut V).offset(i as isize)) = sub(
                mul(
                    sub(*(&raw mut p as *mut V).offset(i as isize), (*m).origin),
                    1.0f64 / (*m).cell,
                ),
                v(0.5f64, 0.5f64),
            );
            i += 1;
        }
    }
    let u: V = sub(
        *(&raw mut p as *mut V).offset(1isize),
        *(&raw mut p as *mut V).offset(0isize),
    );
    let w: V = sub(
        *(&raw mut p as *mut V).offset(2isize),
        *(&raw mut p as *mut V).offset(0isize),
    );
    let det: f64 = cross(u, w);
    if fabs(det) < 1e-09f64 {
        return;
    }
    let dx: f64 = (((*(&raw mut h as *mut f64).offset(1isize))
        - (*(&raw mut h as *mut f64).offset(0isize)))
        * w.y
        - ((*(&raw mut h as *mut f64).offset(2isize))
            - (*(&raw mut h as *mut f64).offset(0isize)))
            * u.y)
        / det;
    let dy: f64 = (u.x
        * ((*(&raw mut h as *mut f64).offset(2isize))
            - (*(&raw mut h as *mut f64).offset(0isize)))
        - w.x
            * ((*(&raw mut h as *mut f64).offset(1isize))
                - (*(&raw mut h as *mut f64).offset(0isize))))
        / det;
    let start: i32 = clamp(
        ceil(fmin(
            (*(&raw mut p as *mut V).offset(0isize)).y,
            fmin(
                (*(&raw mut p as *mut V).offset(1isize)).y,
                (*(&raw mut p as *mut V).offset(2isize)).y,
            ),
        )),
        0.0f64,
        ((*m).height - 1) as f64,
    ) as i32;
    let end: i32 = clamp(
        floor(fmax(
            (*(&raw mut p as *mut V).offset(0isize)).y,
            fmax(
                (*(&raw mut p as *mut V).offset(1isize)).y,
                (*(&raw mut p as *mut V).offset(2isize)).y,
            ),
        )),
        0.0f64,
        ((*m).height - 1) as f64,
    ) as i32;
    {
        let mut y: i32 = start;
        'cycle4: while y <= end {
            {
                let mut lo: f64 = 1.7976931348623157e+308f64;
                let mut hi: f64 = -1.7976931348623157e+308f64;
                {
                    let mut i: i32 = 0;
                    'cycle5: while i < 3 {
                        {
                            let q: V = *(&raw mut p as *mut V).offset(i as isize);
                            let z: V = *(&raw mut p as *mut V).offset(((i + 1) % 3) as isize);
                            if ((q.y > (y as f64)) as i32) == ((z.y > (y as f64)) as i32) {
                                {
                                    i += 1;
                                    continue 'cycle5;
                                }
                            }
                            let x: f64 = q.x + (((y as f64) - q.y) * (z.x - q.x)) / (z.y - q.y);
                            lo = fmin(lo, x);
                            hi = fmax(hi, x);
                        }
                        i += 1;
                    }
                }
                if lo > hi {
                    {
                        y += 1;
                        continue 'cycle4;
                    }
                }
                let left: i32 = clamp(ceil(lo), 0.0f64, ((*m).width - 1) as f64) as i32;
                let right: i32 = clamp(floor(hi), 0.0f64, ((*m).width - 1) as f64) as i32;
                let mut h0: f64 = (*(&raw mut h as *mut f64).offset(0isize))
                    + ((left as f64) - (*(&raw mut p as *mut V).offset(0isize)).x) * dx
                    + ((y as f64) - (*(&raw mut p as *mut V).offset(0isize)).y) * dy;
                let row: *mut f32 = (*m)
                    .height_map
                    .offset(((y as usize) * ((*m).width as usize)) as isize);
                {
                    let mut x: i32 = left;
                    while x <= right {
                        if h0 > (*row.offset(x as isize) as f64) {
                            (*row.offset(x as isize)) = h0 as f32;
                        }
                        {
                            x += 1;
                            h0 += dx
                        };
                    }
                }
            }
            y += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn sun_map(
    p: *mut Json,
    camera: *mut Json,
    direction: V3,
    plan_only: bool,
    out: *mut SunMap,
) -> bool {
    (*out) = zeroed::<SunMap>();
    if (direction.y
        <= sin(
            (((if (plan_only as i32) != 0 { 3 } else { 1 }) as f64) * 3.141592653589793f64)
                / 180.0f64,
        ))
    {
        return false;
    }
    (*out).offset = v(direction.x / direction.y, direction.z / direction.y);
    (*out).grade = grade_height(p);
    let mut raster: Raster = Raster {
        map: out,
        ..zeroed()
    };
    let mut scene: Scene = Scene {
        lib: app.lib,
        plan: p,
        triangle: shadow_triangle as *mut c_void,
        user: &raw mut raster as *mut c_void,
        ceilings: !plan_only
            && (is(
                camera,
                c"view".as_ptr().cast_mut(),
                c"camera".as_ptr().cast_mut(),
            ) as i32)
                != 0,
        glass: ignore_glass as *mut c_void,
        skip_terrain: true,
        ..zeroed()
    };
    if !camera.is_null() && !get(camera, c"position".as_ptr().cast_mut()).is_null() {
        scene.camera = camera_xz(camera, c"position".as_ptr().cast_mut());
        scene.camera_known = true;
    }
    build_view(&raw mut scene, camera);
    if !raster.bounds.valid {
        return false;
    }
    let size: V = sub(raster.bounds.hi, raster.bounds.lo);
    let mut cell: f64 = if (plan_only as i32) != 0 {
        2.0f64
    } else {
        fmax(0.25f64, fmax(size.x, size.y) / 1800.0f64)
    };
    while (ceil(size.x / cell) + 4.0f64) * (ceil(size.y / cell) + 4.0f64) > 4000000.0f64
        || fmax(size.x, size.y) / cell > 16384.0f64
    {
        cell *= 1.5f64;
    }
    (*out).origin = sub(raster.bounds.lo, v(2.0f64 * cell, 2.0f64 * cell));
    (*out).cell = cell;
    (*out).width = (ceil(size.x / cell) as i32) + 4;
    (*out).height = (ceil(size.y / cell) as i32) + 4;
    let n: i32 = (*out).width * (*out).height;
    (*out).height_map =
        (resize(null_mut::<c_void>(), (size_of::<f32>() * (n as usize))) as *mut f32);
    {
        let mut i: i32 = 0;
        while i < n {
            (*(*out).height_map.offset(i as isize)) = -3.40282347E+38f32;
            i += 1;
        }
    }
    build_view(&raw mut scene, camera);
    return true;
}

#[no_mangle]
pub unsafe extern "C" fn sun_map_drop(m: *mut SunMap) {
    free((*m).height_map as *mut c_void);
    (*m) = zeroed::<SunMap>();
}

#[no_mangle]
pub unsafe extern "C" fn sun_visibility(m: *mut SunMap, point: V3) -> f64 {
    if m.is_null() || (*m).height_map.is_null() {
        return 1.0f64;
    }
    let p: V = mul(sub(project_sun(m, point), (*m).origin), 1.0f64 / (*m).cell);
    if (p.x < 0.5f64
        || p.y < 0.5f64
        || p.x >= ((*m).width as f64) - 0.5f64
        || p.y >= ((*m).height as f64) - 0.5f64)
    {
        return 1.0f64;
    }
    let x: i32 = (p.x - 0.5f64) as i32;
    let y: i32 = (p.y - 0.5f64) as i32;
    let u: f64 = p.x - 0.5f64 - (x as f64);
    let v0: f64 = p.y - 0.5f64 - (y as f64);
    let threshold: f64 = point.y + fmax(0.35f64, (*m).cell * 1.45f64);
    let h: *mut f32 = (*m)
        .height_map
        .offset(((y as usize) * ((*m).width as usize)) as isize)
        .offset(x as isize);
    return ((1.0f64 - v0)
        * ((1.0f64 - u) * ((((*h.offset(0isize) as f64) <= threshold) as i32) as f64)
            + u * ((((*h.offset(1isize) as f64) <= threshold) as i32) as f64))
        + v0 * ((1.0f64 - u)
            * ((((*h.offset((*m).width as isize) as f64) <= threshold) as i32) as f64)
            + u * ((((*h.offset(((*m).width + 1) as isize) as f64) <= threshold) as i32) as f64)));
}

unsafe fn close_grid(mask: *mut u8, m: *mut SunMap) {
    let w: i32 = (*m).width;
    let h: i32 = (*m).height;
    {
        let mut i: i32 = 0;
        while i < w * h {
            (*mask.offset(i as isize)) =
                (((*(*m).height_map.offset(i as isize) as f64) > (*m).grade) as i32) as u8;
            i += 1;
        }
    }
    {
        let mut y: i32 = 1;
        while y < h - 1 {
            {
                let mut i: i32 = y * w + 1;
                while i < (y + 1) * w - 1 {
                    if ((((((*mask.offset(i as isize) as i32)
                        | (*mask.offset((i - 1) as isize) as i32))
                        | (*mask.offset((i + 1) as isize) as i32))
                        | (*mask.offset((i - w) as isize) as i32))
                        | (*mask.offset((i + w) as isize) as i32))
                        & 1)
                        != 0
                    {
                        {
                            let place = mask.offset(i as isize);
                            *place = ((*place as i32) | 2) as u8;
                            *place
                        };
                    }
                    i += 1;
                }
            }
            y += 1;
        }
    }
    {
        let mut y: i32 = 1;
        while y < h - 1 {
            {
                let mut i: i32 = y * w + 1;
                while i < (y + 1) * w - 1 {
                    if ((((((*mask.offset(i as isize) as i32)
                        & (*mask.offset((i - 1) as isize) as i32))
                        & (*mask.offset((i + 1) as isize) as i32))
                        & (*mask.offset((i - w) as isize) as i32))
                        & (*mask.offset((i + w) as isize) as i32))
                        & 2)
                        != 0
                    {
                        {
                            let place = mask.offset(i as isize);
                            *place = ((*place as i32) | 1) as u8;
                            *place
                        };
                    }
                    i += 1;
                }
            }
            y += 1;
        }
    }
}

/* Keep the two most distant endpoints, then simplify each open half. */

unsafe fn simplify_loop(q: *mut V, n: i32, tolerance: f64) -> i32 {
    if n < 5 {
        return n;
    }
    let mut farthest: i32 = 1;
    {
        let mut i: i32 = 2;
        while i < n {
            if dist(*q.offset(0isize), *q.offset(i as isize))
                > dist(*q.offset(0isize), *q.offset(farthest as isize))
            {
                farthest = i;
            }
            i += 1;
        }
    }
    #[repr(C)]
    #[derive(Copy, Clone)]
    struct Span {
        pub a: i32,
        pub b: i32,
    }
    let work: *mut Span = (resize(
        null_mut::<c_void>(),
        (((n + 1) as usize) * size_of::<Span>()),
    ) as *mut Span);
    let keep: *mut u8 = calloc(n as usize, 1usize) as *mut u8;
    if keep.is_null() {
        free(work as *mut c_void);
        return n;
    }
    (*keep.offset(0isize)) = {
        let value = 1u8;
        (*keep.offset(farthest as isize)) = value;
        value
    };
    let mut open: i32 = 0;
    (*work.offset({
        let place = &raw mut open;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Span { a: 0, b: farthest };
    (*work.offset({
        let place = &raw mut open;
        let old = *place;
        *place += 1;
        old
    } as isize)) = Span { a: farthest, b: n };
    'cycle2: while open != 0 {
        let s: Span = *work.offset({
            let place = &raw mut open;
            *place -= 1;
            *place
        } as isize);
        let a: V = *q.offset(s.a as isize);
        let b: V = *q.offset((s.b % n) as isize);
        let axis: V = unit(sub(b, a));
        let mut best: i32 = -1i32;
        let mut score: f64 = tolerance;
        {
            let mut i: i32 = s.a + 1;
            while i < s.b {
                {
                    let d: f64 = fabs(cross(sub(*q.offset(i as isize), a), axis));
                    if d > score {
                        score = d;
                        best = i;
                    }
                }
                i += 1;
            }
        }
        if best < 0 {
            {
                continue 'cycle2;
            }
        }
        (*keep.offset(best as isize)) = 1u8;
        (*work.offset({
            let place = &raw mut open;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Span { a: s.a, b: best };
        (*work.offset({
            let place = &raw mut open;
            let old = *place;
            *place += 1;
            old
        } as isize)) = Span { a: best, b: s.b };
    }
    let mut count0: i32 = 0;
    {
        let mut i: i32 = 0;
        while i < n {
            if (*keep.offset(i as isize)) != 0 {
                (*q.offset({
                    let place = &raw mut count0;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = *q.offset(i as isize);
            }
            i += 1;
        }
    }
    free(keep as *mut c_void);
    free(work as *mut c_void);
    return count0;
}

unsafe fn outlines(m: *mut SunMap) -> *mut Json {
    let w: i32 = (*m).width;
    let h: i32 = (*m).height;
    let n: i32 = w * h;
    let mask: *mut u8 = calloc(n as usize, 1usize) as *mut u8;
    let edges: *mut u8 = calloc(n as usize, 1usize) as *mut u8;
    if mask.is_null() || edges.is_null() {
        free(mask as *mut c_void);
        free(edges as *mut c_void);
        return null_mut::<Json>();
    }
    close_grid(mask, m);
    {
        let mut y: i32 = 1;
        while y < h - 1 {
            {
                let mut i: i32 = y * w + 1;
                'cycle2: while i < (y + 1) * w - 1 {
                    {
                        if ((*mask.offset(i as isize) as i32) & 1) == 0 {
                            {
                                i += 1;
                                continue 'cycle2;
                            }
                        }
                        if ((*mask.offset((i - w) as isize) as i32) & 1) == 0 {
                            {
                                let place = edges.offset(i as isize);
                                *place = ((*place as i32) | 1) as u8;
                                *place
                            };
                        }
                        if ((*mask.offset((i + 1) as isize) as i32) & 1) == 0 {
                            {
                                let place = edges.offset((i + 1) as isize);
                                *place = ((*place as i32) | 2) as u8;
                                *place
                            };
                        }
                        if ((*mask.offset((i + w) as isize) as i32) & 1) == 0 {
                            {
                                let place = edges.offset((i + w + 1) as isize);
                                *place = ((*place as i32) | 4) as u8;
                                *place
                            };
                        }
                        if ((*mask.offset((i - 1) as isize) as i32) & 1) == 0 {
                            {
                                let place = edges.offset((i + w) as isize);
                                *place = ((*place as i32) | 8) as u8;
                                *place
                            };
                        }
                    }
                    i += 1;
                }
            }
            y += 1;
        }
    }
    free(mask as *mut c_void);
    let mut offsets: [i32; 4] = [1, w, -1i32, -w];
    let mut total: i32 = 0;
    let mut cap: i32 = 0;
    let mut q: *mut V = null_mut::<V>();
    let loops: *mut Json = node(ARRAY);
    'to_too_large: {
        {
            let mut i: i32 = 0;
            while i < n {
                'cycle4: while (*edges.offset(i as isize)) != 0 {
                    let mut dir: i32 = 0;
                    let mut pos: i32 = i;
                    let mut prev: i32 = -1i32;
                    let mut count0: i32 = 0;
                    loop {
                        {
                            if (pos < 0
                                || pos >= n
                                || (*edges.offset(pos as isize)) == 0
                                || count0 >= 65536)
                            {
                                break 'to_too_large;
                            }
                            let mut order: [i32; 4] =
                                [(dir + 1) % 4, dir, (dir + 3) % 4, (dir + 2) % 4];
                            {
                                let mut k: i32 = 0;
                                'cycle6: while k < 4 {
                                    if (((*edges.offset(pos as isize) as i32)
                                        & (1 << (*(&raw mut order as *mut i32)
                                            .offset(k as isize))))
                                        != 0)
                                    {
                                        dir = *(&raw mut order as *mut i32).offset(k as isize);
                                        break 'cycle6;
                                    }
                                    k += 1;
                                }
                            }
                            {
                                let place = edges.offset(pos as isize);
                                *place = (((*place as i32) & ((!(1 << dir) as u8) as i32)) as u8);
                                *place
                            };
                            if prev != dir {
                                if count0 == cap {
                                    cap = if cap != 0 { (cap * 2) } else { 128 };
                                    q = (resize(q as *mut c_void, (size_of::<V>() * (cap as usize)))
                                        as *mut V);
                                }
                                (*q.offset({
                                    let place = &raw mut count0;
                                    let old = *place;
                                    *place += 1;
                                    old
                                } as isize)) = add(
                                    (*m).origin,
                                    mul(v((pos % w) as f64, (pos / w) as f64), (*m).cell),
                                );
                            }
                            prev = dir;
                            pos += *(&raw mut offsets as *mut i32).offset(dir as isize);
                        }
                        if !(pos != i) {
                            break;
                        }
                    }
                    if count0 < 3 || ring_area(q, count0) < (*m).cell * (*m).cell * 4.0f64 {
                        {
                            continue 'cycle4;
                        }
                    }
                    count0 = simplify_loop(q, count0, (*m).cell * 0.8f64);
                    if count0 < 3 {
                        {
                            continue 'cycle4;
                        }
                    }
                    if {
                        let place = &raw mut total;
                        *place = (*place) + count0;
                        *place
                    } > 16384
                    {
                        break 'to_too_large;
                    }
                    {
                        let mut j: i32 = 0;
                        while j < count0 {
                            {
                                (*q.offset(j as isize)).x =
                                    round((*q.offset(j as isize)).x * 100.0f64) / 100.0f64;
                                (*q.offset(j as isize)).y =
                                    round((*q.offset(j as isize)).y * 100.0f64) / 100.0f64;
                            }
                            j += 1;
                        }
                    }
                    let ring: *mut Json = push(loops, node(ARRAY));
                    {
                        let mut j: i32 = 0;
                        while j < count0 {
                            push(ring, point(*q.offset(j as isize)));
                            j += 1;
                        }
                    }
                }
                i += 1;
            }
        }
        free(q as *mut c_void);
        free(edges as *mut c_void);
        return loops;
    }
    free(q as *mut c_void);
    free(edges as *mut c_void);
    drop(loops);
    return null_mut::<Json>();
}

#[no_mangle]
pub unsafe extern "C" fn shadow_loops(p: *mut Json, angle: *mut Json) -> *mut Json {
    let s: *mut Json = settings(p);
    let direction: V3 = sun_vector(
        solar_at(s, angle),
        num(s, c"northAngle".as_ptr().cast_mut()),
    );
    let mut map: SunMap = zeroed::<SunMap>();
    if !sun_map(p, null_mut::<Json>(), direction, true, &raw mut map) {
        return node(ARRAY);
    }
    let loops: *mut Json = outlines(&raw mut map);
    sun_map_drop(&raw mut map);
    return loops;
}

#[no_mangle]
pub unsafe extern "C" fn shadow_set(p: *mut Json, angle: *mut Json, enabled: bool) -> i32 {
    if angle.is_null() || (*id(angle)) == 0 {
        return -1i32;
    }
    if !enabled {
        unset(get(p, c"sunShadows".as_ptr().cast_mut()), id(angle));
        return 0;
    }
    let loops: *mut Json = shadow_loops(p, angle);
    if loops.is_null() {
        return -1i32;
    }
    let shadows: *mut Json = ensure(p, c"sunShadows".as_ptr().cast_mut(), OBJECT);
    let previous: *mut Json = get(shadows, id(angle));
    if previous.is_null() {
        return count(put(shadows, id(angle), loops));
    }
    let old: Json = *previous;
    (*previous) = *loops;
    (*loops) = old;
    (*previous).key = old.key;
    (*loops).key = null_mut::<i8>();
    drop(loops);
    return count(previous);
}

#[no_mangle]
pub unsafe extern "C" fn shadow_revision(p: *mut Json) -> u64 {
    if count(get(p, c"sunShadows".as_ptr().cast_mut())) == 0 {
        return 0u64;
    }
    let mut hash: u64 = 0u64;
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(p) {
            {
                let o: *mut Json = at(p, i);
                let k: *mut i8 = (*o).key;
                if strcmp(k, c"sunShadows".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"cameras".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"renderViews".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"walkPaths".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"layout".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"textures".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"renderBackdrops".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"annotations".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"dimensions".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"cadShapes".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"cadBlocks".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"cadImports".as_ptr().cast_mut()) == 0
                    || strcmp(k, c"cadData".as_ptr().cast_mut()) == 0
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                hash = json_stamp(hash, o);
            }
            i += 1;
        }
    }
    return hash;
}

#[no_mangle]
pub unsafe extern "C" fn update_shadows(d: *mut Document) {
    let p: *mut Json = (*d).plan;
    let angles: *mut Json = get(p, c"sunAngles".as_ptr().cast_mut());
    let shadows: *mut Json = get(p, c"sunShadows".as_ptr().cast_mut());
    let stamp: u64 = shadow_revision(p);
    if stamp != 0 && (*d).shadow_stamp != 0 && stamp != (*d).shadow_stamp {
        {
            let mut i: i32 = 0;
            while i < count(angles) {
                {
                    let a: *mut Json = at(angles, i);
                    if (flag(a, c"alwaysUpdate".as_ptr().cast_mut()) as i32) != 0
                        && !get(shadows, id(a)).is_null()
                    {
                        shadow_set(p, a, true);
                    }
                }
                i += 1;
            }
        }
    }
    (*d).shadow_stamp = stamp;
}
