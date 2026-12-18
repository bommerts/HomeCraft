use crate::*;
/* Outlines use a local elevation. X runs across the opening and Y is
height above the sill. The last edge returns to the first point. */

#[no_mangle]
pub unsafe extern "C" fn opening_outline(
    shape: *mut i8,
    arch: *mut i8,
    width: f64,
    height: f64,
    mut rise: f64,
    q: *mut V,
) -> i32 {
    if !(width > 0.0f64 && height > 0.0f64) {
        return 0;
    }
    let half: f64 = width * 0.5f64;
    if strcmp(shape, c"round".as_ptr().cast_mut()) == 0 {
        {
            let mut i: i32 = 0;
            while i < 48 {
                {
                    let a: f64 = 3.141592653589793f64 * ((i as f64) / 24.0f64 - 0.5f64);
                    (*q.offset(i as isize)) = v(half * cos(a), height * 0.5f64 * (1.0f64 + sin(a)));
                }
                i += 1;
            }
        }
        return 48;
    }
    if strcmp(shape, c"octagon".as_ptr().cast_mut()) == 0 {
        let d: f64 = fmin(width, height) / (2.0f64 + sqrt(2.0f64));
        let mut oct: [V; 8] = [
            V {
                x: (-half) + d,
                y: 0.0f64,
            },
            V {
                x: half - d,
                y: 0.0f64,
            },
            V { x: half, y: d },
            V {
                x: half,
                y: height - d,
            },
            V {
                x: half - d,
                y: height,
            },
            V {
                x: (-half) + d,
                y: height,
            },
            V {
                x: -half,
                y: height - d,
            },
            V { x: -half, y: d },
        ];
        memcpy(
            q as *mut c_void,
            (&raw mut oct as *mut V) as *mut c_void,
            size_of::<[V; 8]>(),
        );
        return 8;
    }
    (*q.offset(0isize)) = v(-half, 0.0f64);
    (*q.offset(1isize)) = v(half, 0.0f64);
    if strcmp(arch, c"round".as_ptr().cast_mut()) == 0 {
        rise = half;
    }
    if strcmp(arch, c"segment".as_ptr().cast_mut()) == 0 {
        rise = fmin(half, rise);
    }
    rise = fmin(rise, height - 1.0f64);
    if rise <= 0.25f64 || strcmp(arch, c"none".as_ptr().cast_mut()) == 0 || (*arch) == 0 {
        (*q.offset(2isize)) = v(half, height);
        (*q.offset(3isize)) = v(-half, height);
        return 4;
    }
    let spring: f64 = height - rise;
    {
        let mut i: i32 = 0;
        while i <= 12 {
            {
                let t: f64 = (i as f64) / 12.0f64;
                let mut x: f64 = 0.0;
                let mut y: f64 = 0.0;
                if strcmp(arch, c"round".as_ptr().cast_mut()) == 0
                    || strcmp(arch, c"segment".as_ptr().cast_mut()) == 0
                {
                    let radius: f64 = (half * half + rise * rise) / (2.0f64 * rise);
                    let cy: f64 = rise - radius;
                    let angle: f64 =
                        3.141592653589793f64 / 2.0f64 - (1.0f64 - t) * atan2(half, -cy);
                    x = radius * cos(angle);
                    y = cy + radius * sin(angle);
                } else if strcmp(arch, c"gothic".as_ptr().cast_mut()) == 0 && rise > half {
                    let cx: f64 = (rise * rise - half * half) / width;
                    let angle: f64 = t * atan2(rise, cx);
                    x = (cx + half) * cos(angle) - cx;
                    y = (cx + half) * sin(angle);
                } else if strcmp(arch, c"tudor".as_ptr().cast_mut()) == 0
                    || strcmp(arch, c"gothic".as_ptr().cast_mut()) == 0
                {
                    x = half * (1.0f64 - t * t);
                    y = rise * t;
                } else {
                    x = half * cos(t * 3.141592653589793f64 * 0.5f64);
                    y = rise * sin(t * 3.141592653589793f64 * 0.5f64);
                }
                if i == 0 {
                    x = half;
                    y = 0.0f64;
                }
                if i == 12 {
                    x = 0.0f64;
                    y = rise;
                }
                (*q.offset((2 + i) as isize)) = v(x, spring + y);
                (*q.offset((26 - i) as isize)) = v(-x, spring + y);
            }
            i += 1;
        }
    }
    return 27;
}

unsafe fn clip_lite(q: *mut V, n: i32, a: *mut V, b: *mut V) -> bool {
    let d: V = sub(*b, *a);
    let mut lo: f64 = 0.0f64;
    let mut hi: f64 = 1.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let side: V = sub(*q.offset(((i + 1) % n) as isize), *q.offset(i as isize));
                let t: f64 = cross(side, sub(*a, *q.offset(i as isize)));
                let step: f64 = cross(side, d);
                if fabs(step) < 1e-09f64 {
                    if t < (-1e-05f64) {
                        return false;
                    }
                } else if step > 0.0f64 {
                    lo = fmax(lo, (-t) / step);
                } else {
                    hi = fmin(hi, (-t) / step);
                }
                if lo >= hi {
                    return false;
                }
            }
            i += 1;
        }
    }
    (*b) = add(*a, mul(d, hi));
    (*a) = add(*a, mul(d, lo));
    return dist(*a, *b) > 1.0f64;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GridLines {
    pub pane: *mut V,
    pub count: i32,
    pub lines: *mut LiteLine,
    pub n: i32,
}
unsafe fn grid_line(g: *mut GridLines, mut a: V, mut b: V) {
    if (*g).n >= MAX_LITE_LINES || !clip_lite((*g).pane, (*g).count, &raw mut a, &raw mut b) {
        return;
    }
    (*(*g).lines.offset({
        let place = &raw mut (*g).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = LiteLine { a: a, b: b };
}

#[no_mangle]
pub unsafe extern "C" fn opening_grid(
    r: *mut Json,
    q: *mut V,
    n: i32,
    sash: i32,
    lines: *mut LiteLine,
) -> i32 {
    if (n < 3
        || n > 64
        || (is(r, c"lites".as_ptr().cast_mut(), c"none".as_ptr().cast_mut()) as i32) != 0
        || (sash < 0 && (flag(r, c"topSashOnly".as_ptr().cast_mut()) as i32) != 0))
    {
        return 0;
    }
    let mut bounds0: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < n {
            include(&raw mut bounds0, *q.offset(i as isize));
            i += 1;
        }
    }
    let left: f64 = bounds0.lo.x;
    let right: f64 = bounds0.hi.x;
    let bottom: f64 = bounds0.lo.y;
    let top: f64 = bounds0.hi.y;
    let w: f64 = right - left;
    let h: f64 = top - bottom;
    if w < 4.0f64 || h < 4.0f64 {
        return 0;
    }
    let mut g: GridLines = GridLines {
        pane: q,
        count: n,
        lines: lines,
        n: 0,
    };
    if is(
        r,
        c"lites".as_ptr().cast_mut(),
        c"colonial".as_ptr().cast_mut(),
    ) {
        let cols: i32 = clamp(
            if num(r, c"liteCols".as_ptr().cast_mut()) > 0.0f64 {
                round(num(r, c"liteCols".as_ptr().cast_mut()))
            } else {
                round(w / 12.0f64)
            },
            1.0f64,
            64.0f64,
        ) as i32;
        let rows: i32 = clamp(
            if num(r, c"liteRows".as_ptr().cast_mut()) > 0.0f64 {
                round(num(r, c"liteRows".as_ptr().cast_mut()))
            } else {
                round(h / 13.0f64)
            },
            1.0f64,
            64.0f64,
        ) as i32;
        {
            let mut i: i32 = 1;
            while i < cols {
                {
                    let x: f64 = left + ((i as f64) * w) / (cols as f64);
                    grid_line(&raw mut g, v(x, bottom), v(x, top));
                }
                i += 1;
            }
        }
        {
            let mut i: i32 = 1;
            while i < rows {
                {
                    let y: f64 = bottom + ((i as f64) * h) / (rows as f64);
                    grid_line(&raw mut g, v(left, y), v(right, y));
                }
                i += 1;
            }
        }
    } else if is(
        r,
        c"lites".as_ptr().cast_mut(),
        c"prairie".as_ptr().cast_mut(),
    ) {
        let m: f64 = fmin(3.5f64, fmin(w, h) / 5.0f64);
        grid_line(&raw mut g, v(left + m, bottom), v(left + m, top));
        grid_line(&raw mut g, v(right - m, bottom), v(right - m, top));
        if sash >= 0 {
            grid_line(&raw mut g, v(left, top - m), v(right, top - m));
        }
        if sash <= 0 {
            grid_line(&raw mut g, v(left, bottom + m), v(right, bottom + m));
        }
    } else if (is(
        r,
        c"lites".as_ptr().cast_mut(),
        c"craftsman".as_ptr().cast_mut(),
    ) as i32)
        != 0
        && sash >= 0
    {
        let from: f64 = if sash != 0 {
            bottom
        } else {
            (top - fmin(h * 0.3f64, 16.0f64))
        };
        let bars: i32 = if w > 40.0f64 { 3 } else { 2 };
        {
            let mut i: i32 = 1;
            while i <= bars {
                {
                    let x: f64 = left + ((i as f64) * w) / ((bars + 1) as f64);
                    grid_line(&raw mut g, v(x, from), v(x, top));
                }
                i += 1;
            }
        }
        if sash == 0 {
            grid_line(&raw mut g, v(left, from), v(right, from));
        }
    } else if is(
        r,
        c"lites".as_ptr().cast_mut(),
        c"diamond".as_ptr().cast_mut(),
    ) {
        let step: f64 = fmax(
            clamp(w / 3.0f64, 5.0f64, 8.0f64),
            (w + h) / (((MAX_LITE_LINES - 4) / 2) as f64),
        );
        let mid: f64 = (left + right) * 0.5f64;
        {
            let mut i: i32 = 0;
            while i < 2 {
                {
                    let sign: f64 = (if i != 0 { (-1i32) } else { 1 }) as f64;
                    let first: i32 =
                        ceil((left - mid - (if i != 0 { 0.0f64 } else { h })) / step) as i32;
                    let last: i32 =
                        floor(((right - mid) + (if i != 0 { h } else { 0.0f64 })) / step) as i32;
                    {
                        let mut k: i32 = first;
                        while k <= last {
                            {
                                let x: f64 = mid + (k as f64) * step;
                                grid_line(&raw mut g, v(x, bottom), v(x + sign * h, top));
                            }
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    return g.n;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct OpeningBuild {
    pub scene: *mut Scene,
    pub opening: *mut Json,
    pub style: *mut Json,
    pub r: *mut Json,
    pub wall: *mut Json,
    pub width: f64,
    pub height: f64,
    pub base: f64,
    pub depth: f64,
    pub exterior: i32,
    pub outside: bool,
    pub door: bool,
    pub window: bool,
    pub transparent: bool,
    pub frame: u32,
    pub trim: u32,
    pub leaf: u32,
    pub hardware: u32,
    pub glass: u32,
    pub plaster: u32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Elevation {
    pub at: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}
unsafe fn elevation(origin: V, axis: V, exterior: i32, sill: f64) -> Elevation {
    let u: V = unit(axis);
    let n: V = mul(perp(u), exterior as f64);
    return Elevation {
        at: V3 {
            x: origin.x,
            y: sill,
            z: origin.y,
        },
        x: V3 {
            x: u.x,
            y: 0.0f64,
            z: u.y,
        },
        y: V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: 0.0f64,
        },
        z: V3 {
            x: n.x,
            y: 0.0f64,
            z: n.y,
        },
    };
}

unsafe fn location(e: Elevation, x: f64, y: f64, z: f64) -> V3 {
    return plus(
        plus(e.at, times(e.x, x)),
        plus(times(e.y, y), times(e.z, z)),
    );
}

unsafe fn shift_plane(mut e: Elevation, x: f64, y: f64, z: f64) -> Elevation {
    e.at = location(e, x, y, z);
    return e;
}

unsafe fn tilt_plane(mut e: Elevation, pivot: f64, z: f64, angle: f64) -> Elevation {
    let at: V3 = location(e, 0.0f64, pivot, z);
    let up: V3 = e.y;
    let out: V3 = e.z;
    e.y = plus(times(up, cos(angle)), times(out, sin(angle)));
    e.z = plus(times(up, -sin(angle)), times(out, cos(angle)));
    e.at = plus(at, plus(times(e.y, -pivot), times(e.z, -z)));
    return e;
}

unsafe fn part_color(b: *mut OpeningBuild, mut slot: *mut i8, base: *mut i8, fallback: u32) -> u32 {
    let s: *mut Scene = (*b).scene;
    let mut material0: *mut i8 = opening_material((*s).lib, (*s).plan, (*b).opening, slot);
    if (*material0) == 0 {
        material0 = base;
    }
    let mut key: [i8; 128] = [0; 128];
    let part: *mut i8 = if !(*s).proxy.is_null() && (*s).proxy != (*b).opening {
        strrchr(id((*b).opening), 58)
    } else {
        null_mut::<i8>()
    };
    if !part.is_null() {
        format_utf8!(
            ((&raw mut key) as *mut i8),
            size_of::<[i8; 128]>(),
            c"%.32s:%.80s".as_ptr().cast_mut(),
            (part).offset((1isize)),
            slot
        );
        slot = &raw mut key as *mut i8;
    }
    return surface_finish(s, (*b).opening, slot, material0, fallback);
}

unsafe fn opening_colors(b: *mut OpeningBuild) {
    let r: *mut Json = (*b).r;
    let mut glass: *mut i8 = opening_material(
        (*(*b).scene).lib,
        (*(*b).scene).plan,
        (*b).opening,
        c"glass".as_ptr().cast_mut(),
    );
    (*b).frame = part_color(
        b,
        c"frame".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        15789799u32,
    );
    (*b).trim = part_color(
        b,
        c"casing".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        15855077u32,
    );
    (*b).leaf = part_color(
        b,
        c"leaf".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        15657440u32,
    );
    (*b).plaster = part_color(
        b,
        c"lining".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        15196889u32,
    );
    (*b).hardware = part_color(
        b,
        c"hardware".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        12238269u32,
    );
    (*b).glass = part_color(
        b,
        c"glass".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        12375263u32,
    );
    let override_: *mut i8 = surface_override(
        (*(*b).scene).plan,
        (*b).opening,
        c"glass".as_ptr().cast_mut(),
    );
    if (*override_) != 0 {
        glass = override_;
    }
    (*b).transparent = (!is(
        r,
        c"opaqueGlass".as_ptr().cast_mut(),
        c"opaque".as_ptr().cast_mut(),
    ) && !(strcmp(glass, c"glass-opaque".as_ptr().cast_mut()) == 0)
        && ((is(
            r,
            c"opaqueGlass".as_ptr().cast_mut(),
            c"transparent".as_ptr().cast_mut(),
        ) as i32)
            != 0
            || strncmp(glass, c"glass-".as_ptr().cast_mut(), 6usize) == 0
            || number(
                material_def((*(*b).scene).lib, (*(*b).scene).plan, glass),
                c"opacity".as_ptr().cast_mut(),
                1.0f64,
            ) < 0.995f64));
}

/* Extrude the convex profile in its own frame. Mirrored jambs have the
opposite winding. Keep outward face normals for the renderer and exporters. */

unsafe fn profile_solid(
    s: *mut Scene,
    e: Elevation,
    q: *mut V,
    n: i32,
    mut z0: f64,
    mut z1: f64,
    mat: u32,
) {
    if n < 3 || n > 64 || fabs(z1 - z0) < 0.0001f64 {
        return;
    }
    let mut signed_area: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            signed_area += cross(*q.offset(i as isize), *q.offset(((i + 1) % n) as isize));
            i += 1;
        }
    }
    if fabs(signed_area) < 1e-05f64 {
        return;
    }
    if (z1 - z0) * signed_area * dot3(normal3(e.x, e.y), e.z) < 0.0f64 {
        let temp: f64 = z0;
        z0 = z1;
        z1 = temp;
    }
    let mut back: [V3; 64] = [zeroed::<V3>(); 64];
    let mut front: [V3; 64] = [zeroed::<V3>(); 64];
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*(&raw mut back as *mut V3).offset(i as isize)) =
                    location(e, (*q.offset(i as isize)).x, (*q.offset(i as isize)).y, z0);
                (*(&raw mut front as *mut V3).offset(i as isize)) =
                    location(e, (*q.offset(i as isize)).x, (*q.offset(i as isize)).y, z1);
                if i >= 2 {
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                        (*s).triangle,
                    )(
                        (*s).user,
                        *(&raw mut front as *mut V3).offset(0isize),
                        *(&raw mut front as *mut V3).offset((i - 1) as isize),
                        *(&raw mut front as *mut V3).offset(i as isize),
                        mat,
                    );
                    transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                        (*s).triangle,
                    )(
                        (*s).user,
                        *(&raw mut back as *mut V3).offset(0isize),
                        *(&raw mut back as *mut V3).offset(i as isize),
                        *(&raw mut back as *mut V3).offset((i - 1) as isize),
                        mat,
                    );
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let j: i32 = (i + 1) % n;
                model_quad(
                    s,
                    *(&raw mut back as *mut V3).offset(i as isize),
                    *(&raw mut back as *mut V3).offset(j as isize),
                    *(&raw mut front as *mut V3).offset(j as isize),
                    *(&raw mut front as *mut V3).offset(i as isize),
                    mat,
                );
            }
            i += 1;
        }
    }
}

unsafe fn elevation_box(
    b: *mut OpeningBuild,
    e: Elevation,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    z0: f64,
    z1: f64,
    mat: u32,
) {
    if x1 - x0 < 0.001f64 || y1 - y0 < 0.001f64 {
        return;
    }
    let mut q: [V; 4] = [
        V { x: x0, y: y0 },
        V { x: x1, y: y0 },
        V { x: x1, y: y1 },
        V { x: x0, y: y1 },
    ];
    profile_solid((*b).scene, e, &raw mut q as *mut V, 4, z0, z1, mat);
}

unsafe fn profile_bar(
    b: *mut OpeningBuild,
    e: Elevation,
    a: V,
    end: V,
    width: f64,
    z0: f64,
    z1: f64,
    mat: u32,
) {
    if dist(a, end) < 0.01f64 {
        return;
    }
    let d: V = mul(perp(unit(sub(end, a))), width * 0.5f64);
    let mut q: [V; 4] = [sub(a, d), sub(end, d), add(end, d), add(a, d)];
    profile_solid((*b).scene, e, &raw mut q as *mut V, 4, z0, z1, mat);
}

unsafe fn border(
    b: *mut OpeningBuild,
    e: Elevation,
    outer: *mut V,
    inner: *mut V,
    n: i32,
    z0: f64,
    z1: f64,
    mat: u32,
    bottom: bool,
) {
    {
        let mut i: i32 = if (bottom as i32) != 0 { 0 } else { 1 };
        while i < n {
            {
                let j: i32 = (i + 1) % n;
                let mut q: [V; 4] = [
                    *outer.offset(i as isize),
                    *outer.offset(j as isize),
                    *inner.offset(j as isize),
                    *inner.offset(i as isize),
                ];
                profile_solid((*b).scene, e, &raw mut q as *mut V, 4, z0, z1, mat);
            }
            i += 1;
        }
    }
}

unsafe fn inner_profile(outer: *mut V, n: i32, inset: f64, inner: *mut V) -> bool {
    if offset_ring(outer, n, inset, inner) {
        return true;
    }
    let mut box_: Bounds = zeroed::<Bounds>();
    {
        let mut i: i32 = 0;
        while i < n {
            include(&raw mut box_, *outer.offset(i as isize));
            i += 1;
        }
    }
    let span: V = sub(box_.hi, box_.lo);
    let mid: V = mul(add(box_.lo, box_.hi), 0.5f64);
    if span.x <= 0.01f64 || span.y <= 0.01f64 {
        return false;
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: V = sub(*outer.offset(i as isize), mid);
                (*inner.offset(i as isize)) = add(
                    mid,
                    v(
                        a.x * fmax(0.1f64, 1.0f64 - (2.0f64 * inset) / span.x),
                        a.y * fmax(0.1f64, 1.0f64 - (2.0f64 * inset) / span.y),
                    ),
                );
            }
            i += 1;
        }
    }
    return true;
}

unsafe fn glass_pane(
    b: *mut OpeningBuild,
    e: Elevation,
    pane: *mut V,
    n: i32,
    sash: i32,
    thickness: f64,
) {
    let mut glass: Scene = *(*b).scene;
    if ((*b).transparent as i32) != 0 && !glass.glass.is_null() {
        glass.triangle = glass.glass;
    }
    profile_solid(
        &raw mut glass,
        e,
        pane,
        n,
        (-thickness) * 0.5f64,
        thickness * 0.5f64,
        (*b).glass,
    );
    let mut lines: [LiteLine; 192] = [zeroed::<LiteLine>(); 192];
    let count0: i32 = opening_grid((*b).r, pane, n, sash, &raw mut lines as *mut LiteLine);
    let width: f64 = clamp(
        num((*b).r, c"muntinWidth".as_ptr().cast_mut()),
        0.25f64,
        3.0f64,
    );
    {
        let mut i: i32 = 0;
        while i < count0 {
            profile_bar(
                b,
                e,
                (*(&raw mut lines as *mut LiteLine).offset(i as isize)).a,
                (*(&raw mut lines as *mut LiteLine).offset(i as isize)).b,
                width,
                (-thickness) * 0.5f64 - 0.17f64,
                thickness * 0.5f64 + 0.17f64,
                (*b).frame,
            );
            i += 1;
        }
    }
}

unsafe fn glazed_panel(
    b: *mut OpeningBuild,
    e: Elevation,
    outline: *mut V,
    n: i32,
    sash: i32,
    rail: f64,
    thickness: f64,
    mat: u32,
) {
    let mut pane: [V; 64] = [zeroed::<V>(); 64];
    let mut step: [V; 64] = [zeroed::<V>(); 64];
    if (rail < 0.01f64 || !inner_profile(outline, n, rail, &raw mut pane as *mut V)) {
        glass_pane(b, e, outline, n, sash, 0.25f64);
        return;
    }
    border(
        b,
        e,
        outline,
        &raw mut pane as *mut V,
        n,
        (-thickness) * 0.5f64,
        thickness * 0.5f64,
        mat,
        true,
    );
    if inner_profile(&raw mut pane as *mut V, n, 0.25f64, &raw mut step as *mut V) {
        border(
            b,
            e,
            &raw mut pane as *mut V,
            &raw mut step as *mut V,
            n,
            (-thickness) * 0.35f64,
            thickness * 0.35f64,
            mat,
            true,
        );
        glass_pane(b, e, &raw mut step as *mut V, n, sash, 0.25f64);
    } else {
        glass_pane(b, e, &raw mut pane as *mut V, n, sash, 0.25f64);
    }
}

unsafe fn sash_panel(
    b: *mut OpeningBuild,
    e: Elevation,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    rail: f64,
    thickness: f64,
    sash: i32,
    mat: u32,
) {
    if x1 - x0 < 0.01f64 || y1 - y0 < 0.01f64 {
        return;
    }
    let mut q: [V; 4] = [
        V { x: x0, y: y0 },
        V { x: x1, y: y0 },
        V { x: x1, y: y1 },
        V { x: x0, y: y1 },
    ];
    glazed_panel(
        b,
        e,
        &raw mut q as *mut V,
        4,
        sash,
        fmin(rail, fmin(x1 - x0, y1 - y0) * 0.35f64),
        thickness,
        mat,
    );
}

unsafe fn wall_paint(b: *mut OpeningBuild, front: bool) -> u32 {
    let mut s: Scene = *(*b).scene;
    s.proxy = null_mut::<Json>();
    let mut key: [i8; 128] = [
        0i8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0,
    ];
    let left: bool = (front as i32) == (((*b).exterior > 0) as i32);
    if !s.faces.is_null() {
        s.room = side_room(
            s.faces,
            (*b).wall,
            left,
            along((*b).wall, num((*b).opening, c"offset".as_ptr().cast_mut())),
        );
        face_slot(s.faces, (*b).wall, left, s.room, &raw mut key as *mut i8);
    }
    return surface_finish(
        &raw mut s,
        (*b).wall,
        if (*(&raw mut key as *mut i8) as i32) != 0 {
            (&raw mut key as *mut i8)
        } else {
            (if (left as i32) != 0 {
                c"left".as_ptr().cast_mut()
            } else {
                c"right".as_ptr().cast_mut()
            })
        },
        null_mut::<i8>(),
        16052454u32,
    );
}

unsafe fn corner_piece(
    b: *mut OpeningBuild,
    e: Elevation,
    a: V,
    c: V,
    d: V,
    t: V,
    depth: f64,
    front: u32,
    back: u32,
) {
    let area0: f64 = cross(sub(c, a), sub(d, a));
    let area1: f64 = cross(sub(d, a), sub(t, a));
    if fabs(area0) + fabs(area1) < 1e-06f64 {
        return;
    }
    let s: *mut Scene = (*b).scene;
    {
        let mut k: i32 = -1i32;
        while k <= 1 {
            {
                let z: f64 = depth * (k as f64);
                let mat: u32 = if k == 1 { front } else { back };
                let x: V3 = location(e, a.x, a.y, z);
                let y: V3 = location(e, c.x, c.y, z);
                let u: V3 = location(e, d.x, d.y, z);
                let v0: V3 = location(e, t.x, t.y, z);
                if fabs(area0) > 1e-06f64 {
                    if area0 * (k as f64) * ((*b).exterior as f64) > 0.0f64 {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                            (*s).triangle,
                        )((*s).user, x, y, u, mat);
                    } else {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                            (*s).triangle,
                        )((*s).user, u, y, x, mat);
                    }
                }
                if fabs(area1) > 1e-06f64 {
                    if area1 * (k as f64) * ((*b).exterior as f64) > 0.0f64 {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                            (*s).triangle,
                        )((*s).user, x, u, v0, mat);
                    } else {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                            (*s).triangle,
                        )((*s).user, v0, u, x, mat);
                    }
                }
            }
            k += 2;
        }
    }
    model_quad(
        s,
        location(e, a.x, a.y, -depth),
        location(e, a.x, a.y, depth),
        location(e, c.x, c.y, depth),
        location(e, c.x, c.y, -depth),
        (*b).plaster,
    );
}

unsafe fn arch_fill(b: *mut OpeningBuild, e: Elevation, q: *mut V, n: i32) {
    if n == 4 {
        return;
    }
    let front: u32 = wall_paint(b, true);
    let back: u32 = wall_paint(b, false);
    let half: f64 = (*b).width * 0.5f64;
    let high: f64 = (*b).height;
    if is(
        (*b).r,
        c"family".as_ptr().cast_mut(),
        c"shaped".as_ptr().cast_mut(),
    ) {
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let a: V = *q.offset(i as isize);
                    let c: V = *q.offset(((i + 1) % n) as isize);
                    let corner: V = v(
                        if a.x + c.x > 0.0f64 { half } else { (-half) },
                        if a.y + c.y > high { high } else { 0.0f64 },
                    );
                    corner_piece(b, e, a, c, corner, corner, (*b).depth, front, back);
                }
                i += 1;
            }
        }
    } else {
        {
            let mut i: i32 = 2;
            while i < n - 1 {
                corner_piece(
                    b,
                    e,
                    *q.offset(i as isize),
                    *q.offset((i + 1) as isize),
                    v((*q.offset((i + 1) as isize)).x, high),
                    v((*q.offset(i as isize)).x, high),
                    (*b).depth,
                    front,
                    back,
                );
                i += 1;
            }
        }
    }
}

unsafe fn casing_band(
    b: *mut OpeningBuild,
    e: Elevation,
    q: *mut V,
    n: i32,
    side: i32,
    from: f64,
    to: f64,
    start: f64,
    end: f64,
    bottom: bool,
) {
    let mut outer: [V; 64] = [zeroed::<V>(); 64];
    let mut inner: [V; 64] = [zeroed::<V>(); 64];
    if (to - from < 0.001f64
        || !inner_profile(q, n, -to, &raw mut outer as *mut V)
        || !inner_profile(q, n, -from, &raw mut inner as *mut V))
    {
        return;
    }
    let shaped: bool = is(
        (*b).r,
        c"family".as_ptr().cast_mut(),
        c"shaped".as_ptr().cast_mut(),
    );
    if !shaped && !bottom {
        (*(&raw mut outer as *mut V).offset(0isize)).y = {
            let value = {
                let value = {
                    let value = 0.0f64;
                    (*(&raw mut inner as *mut V).offset(1isize)).y = value;
                    value
                };
                (*(&raw mut inner as *mut V).offset(0isize)).y = value;
                value
            };
            (*(&raw mut outer as *mut V).offset(1isize)).y = value;
            value
        };
    }
    {
        let mut k: i32 = 0;
        while k < 2 {
            if flag(
                (*b).opening,
                if k != 0 {
                    c"mullR".as_ptr().cast_mut()
                } else {
                    c"mullL".as_ptr().cast_mut()
                },
            ) {
                {
                    let mut i: i32 = 0;
                    while i < n {
                        {
                            let limit: f64 = (*b).width * 0.5f64 + 1.0f64;
                            if k != 0 {
                                (*(&raw mut outer as *mut V).offset(i as isize)).x =
                                    fmin((*(&raw mut outer as *mut V).offset(i as isize)).x, limit);
                                (*(&raw mut inner as *mut V).offset(i as isize)).x =
                                    fmin((*(&raw mut inner as *mut V).offset(i as isize)).x, limit);
                            } else {
                                (*(&raw mut outer as *mut V).offset(i as isize)).x = fmax(
                                    (*(&raw mut outer as *mut V).offset(i as isize)).x,
                                    -limit,
                                );
                                (*(&raw mut inner as *mut V).offset(i as isize)).x = fmax(
                                    (*(&raw mut inner as *mut V).offset(i as isize)).x,
                                    -limit,
                                );
                            }
                        }
                        i += 1;
                    }
                }
            }
            k += 1;
        }
    }
    border(
        b,
        e,
        &raw mut outer as *mut V,
        &raw mut inner as *mut V,
        n,
        (side as f64) * ((*b).depth + start),
        (side as f64) * ((*b).depth + end),
        (*b).trim,
        (bottom as i32) != 0 || (shaped as i32) != 0,
    );
}

unsafe fn casing_face(
    b: *mut OpeningBuild,
    e: Elevation,
    q: *mut V,
    n: i32,
    side: i32,
    bottom: bool,
) {
    let outside: bool = side == 1 && ((*b).outside as i32) != 0;
    let c: *mut Json = get((*b).r, c"casing".as_ptr().cast_mut());
    let lintel: *mut Json = get((*b).r, c"lintel".as_ptr().cast_mut());
    let name: *mut i8 = if (outside as i32) != 0 {
        c"exterior".as_ptr().cast_mut()
    } else {
        c"interior".as_ptr().cast_mut()
    };
    let style: *mut i8 = text(
        c,
        if (outside as i32) != 0 {
            c"extStyle".as_ptr().cast_mut()
        } else {
            c"style".as_ptr().cast_mut()
        },
    );
    let mut w: f64 = clamp(
        num(
            c,
            if (outside as i32) != 0 {
                c"extWidth".as_ptr().cast_mut()
            } else {
                c"width".as_ptr().cast_mut()
            },
        ),
        0.5f64,
        16.0f64,
    );
    if (flag(c, name) as i32) != 0 && !(strcmp(style, c"none".as_ptr().cast_mut()) == 0) {
        let thick: f64 = if strcmp(style, c"brickmould".as_ptr().cast_mut()) == 0 {
            1.25f64
        } else {
            0.7f64
        };
        casing_band(b, e, q, n, side, 0.0f64, w, 0.0f64, thick, bottom);
        if strcmp(style, c"colonial".as_ptr().cast_mut()) == 0 {
            casing_band(
                b,
                e,
                q,
                n,
                side,
                w * 0.12f64,
                w * 0.22f64,
                thick,
                thick + 0.13f64,
                bottom,
            );
            casing_band(
                b,
                e,
                q,
                n,
                side,
                w * 0.72f64,
                w * 0.94f64,
                thick,
                thick + 0.22f64,
                bottom,
            );
            casing_band(
                b,
                e,
                q,
                n,
                side,
                w * 0.87f64,
                w,
                thick + 0.22f64,
                thick + 0.32f64,
                bottom,
            );
        } else if strcmp(style, c"brickmould".as_ptr().cast_mut()) == 0 {
            casing_band(
                b,
                e,
                q,
                n,
                side,
                w * 0.42f64,
                w,
                thick,
                thick + 0.3f64,
                bottom,
            );
            casing_band(
                b,
                e,
                q,
                n,
                side,
                w * 0.06f64,
                w * 0.22f64,
                thick,
                thick + 0.15f64,
                bottom,
            );
        } else if strcmp(style, c"craftsman".as_ptr().cast_mut()) == 0 && n == 4 {
            let span: f64 = (*b).width * 0.5f64 + w + 1.0f64;
            let h: f64 = (*b).height + w;
            elevation_box(
                b,
                e,
                -span,
                h,
                span,
                h + 1.25f64,
                (side as f64) * (*b).depth,
                (side as f64) * ((*b).depth + 1.4f64),
                (*b).trim,
            );
            elevation_box(
                b,
                e,
                -span,
                (*b).height,
                span,
                (*b).height + 0.65f64,
                (side as f64) * (*b).depth,
                (side as f64) * ((*b).depth + 1.0f64),
                (*b).trim,
            );
        }
    } else {
        w = 0.0f64;
    }
    if flag(lintel, name) {
        let span: f64 = (*b).width * 0.5f64
            + w
            + clamp(num(lintel, c"extend".as_ptr().cast_mut()), 0.0f64, 6.0f64);
        let y: f64 = (*b).height + w;
        elevation_box(
            b,
            e,
            -span,
            y,
            span,
            y + clamp(num(lintel, c"width".as_ptr().cast_mut()), 1.0f64, 16.0f64),
            (side as f64) * (*b).depth,
            (side as f64) * ((*b).depth + 1.5f64),
            (*b).trim,
        );
    }
}

unsafe fn surround_opening(
    b: *mut OpeningBuild,
    e: Elevation,
    q: *mut V,
    n: i32,
    inner: *mut V,
    jamb: f64,
) {
    let r: *mut Json = (*b).r;
    let casing: *mut Json = get(r, c"casing".as_ptr().cast_mut());
    let f: *mut i8 = text(r, c"family".as_ptr().cast_mut());
    let trim: *mut i8 = text(r, c"sillTrim".as_ptr().cast_mut());
    let auto0: bool = strcmp(trim, c"auto".as_ptr().cast_mut()) == 0;
    let niche: bool = strcmp(f, c"niche".as_ptr().cast_mut()) == 0;
    let shower: bool = strcmp(f, c"shower".as_ptr().cast_mut()) == 0;
    let stool: bool = ((*b).window as i32) != 0
        && ((auto0 as i32) != 0
            || strcmp(trim, c"stool-apron".as_ptr().cast_mut()) == 0
            || strcmp(trim, c"both".as_ptr().cast_mut()) == 0);
    let sill: bool = ((*b).outside as i32) != 0
        && ((auto0 as i32) != 0
            || strcmp(trim, c"exterior".as_ptr().cast_mut()) == 0
            || strcmp(trim, c"both".as_ptr().cast_mut()) == 0);
    let h: f64 = (*b).depth;
    let x: f64 = (*b).width * 0.5f64;
    if !inner_profile(q, n, jamb, inner) {
        memcpy(
            inner as *mut c_void,
            q as *mut c_void,
            ((n as usize) * size_of::<V>()),
        );
    }
    if !(*b).window {
        (*inner.offset(0isize)).y = {
            let value = 0.0f64;
            (*inner.offset(1isize)).y = value;
            value
        };
    }
    if niche {
        let back: f64 = clamp(
            num(r, c"nicheDepth".as_ptr().cast_mut()),
            0.0f64,
            fmax(0.0f64, 2.0f64 * h - 1.0f64),
        ) - h;
        profile_solid((*b).scene, e, q, n, back, h, wall_paint(b, false));
        profile_solid((*b).scene, e, q, n, h, h + 0.005f64, wall_paint(b, true));
    } else {
        let depth: f64 = if (shower as i32) != 0 { 0.75f64 } else { h };
        border(
            b,
            e,
            q,
            inner,
            n,
            -depth,
            depth,
            if (shower as i32) != 0 {
                (*b).hardware
            } else {
                (if strcmp(f, c"wrapped".as_ptr().cast_mut()) == 0 {
                    (*b).plaster
                } else {
                    (*b).frame
                })
            },
            (*b).window,
        );
        if !(strcmp(f, c"wrapped".as_ptr().cast_mut()) == 0)
            && !shower
            && !(strcmp(f, c"garage".as_ptr().cast_mut()) == 0)
        {
            let mut stop: [V; 64] = [zeroed::<V>(); 64];
            if inner_profile(inner, n, 0.35f64, &raw mut stop as *mut V) {
                if !(*b).window {
                    (*(&raw mut stop as *mut V).offset(0isize)).y = {
                        let value = 0.0f64;
                        (*(&raw mut stop as *mut V).offset(1isize)).y = value;
                        value
                    };
                }
                border(
                    b,
                    e,
                    inner,
                    &raw mut stop as *mut V,
                    n,
                    -0.375f64,
                    0.375f64,
                    (*b).frame,
                    (*b).window,
                );
            }
        }
    }
    if shower {
        elevation_box(b, e, -x, 0.0f64, x, 0.4f64, -h, h, (*b).hardware);
        return;
    }
    casing_face(b, e, q, n, -1i32, ((*b).window as i32) != 0 && !stool);
    casing_face(b, e, q, n, 1, ((*b).window as i32) != 0 && !sill);
    if stool {
        let cw: f64 = if (flag(casing, c"interior".as_ptr().cast_mut()) as i32) != 0
            && !is(
                casing,
                c"style".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) {
            clamp(num(casing, c"width".as_ptr().cast_mut()), 0.5f64, 16.0f64)
        } else {
            0.0f64
        };
        let l: f64 = if (flag((*b).opening, c"mullL".as_ptr().cast_mut()) as i32) != 0 {
            ((-x) - 1.0f64)
        } else {
            ((-x) - cw - 0.75f64)
        };
        let u: f64 = if (flag((*b).opening, c"mullR".as_ptr().cast_mut()) as i32) != 0 {
            (x + 1.0f64)
        } else {
            (x + cw + 0.75f64)
        };
        elevation_box(
            b,
            e,
            l,
            -0.75f64,
            u,
            0.0f64,
            (-h) - 1.25f64,
            0.0f64,
            (*b).trim,
        );
        elevation_box(
            b,
            e,
            l + 0.5f64,
            (-0.75f64) - fmax(2.5f64, 0.9f64 * cw),
            u - 0.5f64,
            -0.75f64,
            (-h) - 0.6f64,
            -h,
            (*b).trim,
        );
    }
    if (sill as i32) != 0 && ((*b).window as i32) != 0 {
        let ext: f64 = if (flag(casing, c"exterior".as_ptr().cast_mut()) as i32) != 0
            && !is(
                casing,
                c"extStyle".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ) {
            clamp(
                num(casing, c"extWidth".as_ptr().cast_mut()),
                0.5f64,
                16.0f64,
            )
        } else {
            0.0f64
        };
        elevation_box(
            b,
            e,
            (-x) - ext - 1.0f64,
            -1.25f64,
            x + ext + 1.0f64,
            0.0f64,
            h - 1.5f64,
            h + 1.75f64,
            (*b).trim,
        );
    }
    if ((*b).door as i32) != 0 && (sill as i32) != 0 {
        elevation_box(
            b,
            e,
            (-x) + jamb,
            0.0f64,
            x - jamb,
            0.6f64,
            (-h) + 0.5f64,
            h + 1.1f64,
            (*b).frame,
        );
    }
    if strcmp(f, c"pass-through".as_ptr().cast_mut()) == 0 {
        elevation_box(
            b,
            e,
            (-x) - 4.0f64,
            -1.25f64,
            x + 4.0f64,
            0.01f64,
            (-h) - 3.0f64,
            h + 3.0f64,
            (*b).trim,
        );
    }
}

unsafe fn raised_panel(
    b: *mut OpeningBuild,
    e: Elevation,
    left: f64,
    floor: f64,
    right: f64,
    top: f64,
    half: f64,
    raised: bool,
) {
    if right - left < 0.1f64 || top - floor < 0.1f64 {
        return;
    }
    let bevel: f64 = fmin(1.35f64, fmin(right - left, top - floor) * 0.24f64);
    let core: f64 = half
        * (if (raised as i32) != 0 {
            0.58f64
        } else {
            0.45f64
        });
    elevation_box(b, e, left, floor, right, top, -core, core, (*b).leaf);
    if !raised {
        return;
    }
    {
        let mut sign: i32 = -1i32;
        while sign <= 1 {
            {
                let rim: f64 = core * (sign as f64);
                let face: f64 = (half + 0.08f64) * (sign as f64);
                let mut a: [V3; 4] = [zeroed::<V3>(); 4];
                let mut c: [V3; 4] = [zeroed::<V3>(); 4];
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            let east: bool = k == 1 || k == 2;
                            let up: bool = k >= 2;
                            let x: f64 = if (east as i32) != 0 { right } else { left };
                            let y: f64 = if (up as i32) != 0 { top } else { floor };
                            (*(&raw mut a as *mut V3).offset(k as isize)) = location(e, x, y, rim);
                            (*(&raw mut c as *mut V3).offset(k as isize)) = location(
                                e,
                                x + (if (east as i32) != 0 { (-bevel) } else { bevel }),
                                y + (if (up as i32) != 0 { (-bevel) } else { bevel }),
                                face,
                            );
                        }
                        k += 1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            let next: i32 = (k + 1) % 4;
                            model_quad(
                                (*b).scene,
                                *(&raw mut a as *mut V3).offset(k as isize),
                                *(&raw mut a as *mut V3).offset(next as isize),
                                *(&raw mut c as *mut V3).offset(next as isize),
                                *(&raw mut c as *mut V3).offset(k as isize),
                                (*b).leaf,
                            );
                        }
                        k += 1;
                    }
                }
                model_quad(
                    (*b).scene,
                    *(&raw mut c as *mut V3).offset(0isize),
                    *(&raw mut c as *mut V3).offset(1isize),
                    *(&raw mut c as *mut V3).offset(2isize),
                    *(&raw mut c as *mut V3).offset(3isize),
                    (*b).leaf,
                );
            }
            sign += 2;
        }
    }
}

unsafe fn barn_leaf(b: *mut OpeningBuild, e: Elevation, w: f64, h: f64, t: f64) {
    let n: i32 = clamp(round(w / 6.5f64), 3.0f64, 64.0f64) as i32;
    let brace: f64 = fmin(5.5f64, w / 6.0f64);
    elevation_box(
        b,
        e,
        0.5f64,
        0.5f64,
        w - 0.5f64,
        h - 0.5f64,
        (-t) * 0.4f64,
        t * 0.4f64,
        (*b).leaf,
    );
    {
        let mut i: i32 = 0;
        while i < n {
            elevation_box(
                b,
                e,
                ((i as f64) * w) / (n as f64) + 0.06f64,
                0.0f64,
                (((i + 1) as f64) * w) / (n as f64) - 0.06f64,
                h,
                -t,
                t,
                (*b).leaf,
            );
            i += 1;
        }
    }
    elevation_box(b, e, 0.0f64, 0.0f64, w, brace, t, t + 0.6f64, (*b).leaf);
    elevation_box(b, e, 0.0f64, h - brace, w, h, t, t + 0.6f64, (*b).leaf);
    elevation_box(
        b,
        e,
        0.0f64,
        brace,
        brace,
        h - brace,
        t,
        t + 0.6f64,
        (*b).leaf,
    );
    elevation_box(
        b,
        e,
        w - brace,
        brace,
        w,
        h - brace,
        t,
        t + 0.6f64,
        (*b).leaf,
    );
    profile_bar(
        b,
        e,
        v(brace, brace),
        v(w - brace, h - brace),
        brace * 0.9f64,
        t,
        t + 0.6f64,
        (*b).leaf,
    );
}

unsafe fn panel_design(b: *mut OpeningBuild, e: Elevation, w: f64, h: f64, t: f64) {
    let mut design: *mut i8 = text((*b).opening, c"design".as_ptr().cast_mut());
    if (*design) == 0 {
        design = text((*b).style, c"design".as_ptr().cast_mut());
    }
    if is(
        (*b).r,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    ) {
        design = c"full-lite".as_ptr().cast_mut();
    }
    if strcmp(design, c"glass-slab".as_ptr().cast_mut()) == 0
        || strcmp(design, c"flush-glass".as_ptr().cast_mut()) == 0
    {
        let mut q: [V; 4] = [
            zeroed::<V>(),
            V { x: w, y: 0.0f64 },
            V { x: w, y: h },
            V { x: 0.0f64, y: h },
        ];
        glass_pane(b, e, &raw mut q as *mut V, 4, 0, 2.0f64 * t);
        return;
    }
    if w < 4.0f64
        || h < 16.0f64
        || strcmp(design, c"slab".as_ptr().cast_mut()) == 0
        || (*design) == 0
    {
        elevation_box(b, e, 0.0f64, 0.0f64, w, h, -t, t, (*b).leaf);
        return;
    }
    if strcmp(design, c"barn".as_ptr().cast_mut()) == 0 {
        barn_leaf(b, e, w, h, t);
        return;
    }
    let six: bool = strcmp(design, c"six-panel".as_ptr().cast_mut()) == 0;
    let half: bool = strcmp(design, c"half-lite".as_ptr().cast_mut()) == 0;
    let full: bool = strcmp(design, c"full-lite".as_ptr().cast_mut()) == 0;
    let shaker: bool = strcmp(design, c"shaker".as_ptr().cast_mut()) == 0;
    let craft: bool = strcmp(design, c"craftsman".as_ptr().cast_mut()) == 0;
    let louver: bool = strcmp(design, c"louvered".as_ptr().cast_mut()) == 0;
    let narrow: bool = w < 22.0f64;
    let mut stile: f64 = fmin(
        if (narrow as i32) != 0 { 3.0f64 } else { 4.5f64 },
        w / 5.0f64,
    ) + (if (shaker as i32) != 0 || (craft as i32) != 0 {
        0.5f64
    } else {
        0.0f64
    });
    if is(
        (*b).r,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    ) {
        stile = fmin(w / 5.0f64, 2.25f64);
    }
    let left: f64 = stile;
    let right: f64 = w - stile;
    let top: f64 = h
        - (if (full as i32) != 0 || (half as i32) != 0 {
            stile
        } else {
            (if (shaker as i32) != 0 || (craft as i32) != 0 {
                5.0f64
            } else {
                4.5f64
            })
        });
    let bottom: f64 = fmin(
        (if (louver as i32) != 0 { 8 } else { 9 }) as f64,
        h * (if (louver as i32) != 0 {
            0.1f64
        } else {
            0.11f64
        }),
    );
    let lock: f64 = fmin(8.0f64, h * 0.1f64);
    let avail: f64 = top - bottom - lock - 4.5f64;
    let mut gaps: [f64; 2] = [0.0; 2];
    let mut rail: [f64; 2] = [0.0; 2];
    let mut bands: i32 = 1;
    if (six as i32) != 0 && avail > 3.0f64 {
        (*(&raw mut gaps as *mut f64).offset(0isize)) = bottom + avail * 0.36f64;
        (*(&raw mut rail as *mut f64).offset(0isize)) = lock;
        (*(&raw mut gaps as *mut f64).offset(1isize)) =
            (*(&raw mut gaps as *mut f64).offset(0isize)) + lock + avail * 0.44f64;
        (*(&raw mut rail as *mut f64).offset(1isize)) = 4.5f64;
        bands = 3;
    } else if (shaker as i32) != 0
        || (half as i32) != 0
        || (craft as i32) != 0
        || ((louver as i32) != 0 && h > 60.0f64)
    {
        (*(&raw mut rail as *mut f64).offset(0isize)) = if (shaker as i32) != 0 {
            lock
        } else {
            (if (half as i32) != 0 {
                7.0f64
            } else {
                (if (craft as i32) != 0 { 5.0f64 } else { 4.5f64 })
            })
        };
        (*(&raw mut gaps as *mut f64).offset(0isize)) = if (shaker as i32) != 0 {
            (h * 0.42f64 - lock * 0.5f64)
        } else {
            (if (half as i32) != 0 {
                (fmin(40.0f64, h * 0.48f64) - 3.5f64)
            } else {
                (if (craft as i32) != 0 {
                    (top - fmin(22.0f64, h * 0.27f64) - 5.0f64)
                } else {
                    (h * 0.5f64 - 2.25f64)
                })
            })
        };
        (*(&raw mut rail as *mut f64).offset(0isize)) = fmin(
            *(&raw mut rail as *mut f64).offset(0isize),
            top - bottom - 2.0f64,
        );
        (*(&raw mut gaps as *mut f64).offset(0isize)) = clamp(
            *(&raw mut gaps as *mut f64).offset(0isize),
            bottom + 1.0f64,
            top - (*(&raw mut rail as *mut f64).offset(0isize)) - 1.0f64,
        );
        bands = 2;
    }
    elevation_box(b, e, 0.0f64, 0.0f64, left, h, -t, t, (*b).leaf);
    elevation_box(b, e, right, 0.0f64, w, h, -t, t, (*b).leaf);
    elevation_box(b, e, left, 0.0f64, right, bottom, -t, t, (*b).leaf);
    elevation_box(b, e, left, top, right, h, -t, t, (*b).leaf);
    let mut y0: f64 = bottom;
    {
        let mut i: i32 = 0;
        while i < bands {
            {
                let y1: f64 = if i + 1 == bands {
                    top
                } else {
                    (*(&raw mut gaps as *mut f64).offset(i as isize))
                };
                if (full as i32) != 0 || (((half as i32) != 0 || (craft as i32) != 0) && i == 1) {
                    sash_panel(b, e, left, y0, right, y1, 0.6f64, 1.2f64 * t, 0, (*b).leaf);
                    if craft {
                        {
                            let mut j: i32 = 1;
                            while j <= 2 {
                                {
                                    let x: f64 = left + ((right - left) * (j as f64)) / 3.0f64;
                                    elevation_box(
                                        b,
                                        e,
                                        x - 0.38f64,
                                        y0,
                                        x + 0.38f64,
                                        y1,
                                        -0.6f64,
                                        0.6f64,
                                        (*b).leaf,
                                    );
                                }
                                j += 1;
                            }
                        }
                        elevation_box(
                            b,
                            e,
                            left - 1.0f64,
                            y0 - 1.5f64,
                            right + 1.0f64,
                            y0,
                            t,
                            t + 1.7f64,
                            (*b).leaf,
                        );
                    }
                } else if louver {
                    let slats: i32 = clamp(round((y1 - y0) / 1.45f64), 1.0f64, 96.0f64) as i32;
                    let pitch: f64 = (y1 - y0) / (slats as f64);
                    {
                        let mut j: i32 = 0;
                        while j < slats {
                            {
                                let y: f64 = y0 + ((j as f64) + 0.5f64) * pitch;
                                let blade: Elevation =
                                    tilt_plane(e, y, 0.0f64, 3.141592653589793f64 / 6.0f64);
                                elevation_box(
                                    b,
                                    blade,
                                    left,
                                    y - pitch * 0.55f64,
                                    right,
                                    y + pitch * 0.55f64,
                                    -0.12f64,
                                    0.12f64,
                                    (*b).leaf,
                                );
                            }
                            j += 1;
                        }
                    }
                } else if !narrow
                    && ((six as i32) != 0 || (half as i32) != 0 || (craft as i32) != 0)
                {
                    let mid: f64 = w * 0.5f64;
                    let gap: f64 = fmin(2.25f64, (right - left) / 12.0f64);
                    raised_panel(b, e, left, y0, mid - gap, y1, t, !craft);
                    elevation_box(b, e, mid - gap, y0, mid + gap, y1, -t, t, (*b).leaf);
                    raised_panel(b, e, mid + gap, y0, right, y1, t, !craft);
                } else {
                    raised_panel(b, e, left, y0, right, y1, t, !shaker && !craft);
                }
                if i + 1 < bands {
                    elevation_box(
                        b,
                        e,
                        left,
                        y1,
                        right,
                        y1 + (*(&raw mut rail as *mut f64).offset(i as isize)),
                        -t,
                        t,
                        (*b).leaf,
                    );
                    y0 = y1 + (*(&raw mut rail as *mut f64).offset(i as isize));
                }
            }
            i += 1;
        }
    }
}

unsafe fn pin(b: *mut OpeningBuild, e: Elevation, x: f64, y: f64, z0: f64, z1: f64, radius: f64) {
    cylinder_model(
        (*b).scene,
        location(e, x, y, z0),
        location(e, x, y, z1),
        radius,
        radius,
        16,
        (*b).hardware,
    );
}

unsafe fn pull_handle(
    b: *mut OpeningBuild,
    e: Elevation,
    x: f64,
    y: f64,
    z: f64,
    sign: f64,
    length0: f64,
) {
    let lo: f64 = y - length0 * 0.5f64;
    let hi: f64 = y + length0 * 0.5f64;
    pin(b, e, x, lo, z, z + sign * 1.45f64, 0.25f64);
    pin(b, e, x, hi, z, z + sign * 1.45f64, 0.25f64);
    cylinder_model(
        (*b).scene,
        location(e, x, lo - 0.5f64, z + sign * 1.45f64),
        location(e, x, hi + 0.5f64, z + sign * 1.45f64),
        0.36f64,
        0.36f64,
        12,
        (*b).hardware,
    );
}

unsafe fn hardware(b: *mut OpeningBuild, e: Elevation, w: f64, h: f64, half: f64, panel: i32) {
    let r: *mut Json = (*b).r;
    if (w < 5.0f64
        || h < 16.0f64
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"fixed-door".as_ptr().cast_mut(),
        ) as i32)
            != 0)
    {
        return;
    }
    let y: f64 = fmin(35.5f64, h * 0.58f64);
    let mut x: f64 = w - fmin(2.75f64, w * 0.25f64);
    if (is(
        r,
        c"family".as_ptr().cast_mut(),
        c"pocket".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"bypass".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        if ((is(
            r,
            c"family".as_ptr().cast_mut(),
            c"pocket".as_ptr().cast_mut(),
        ) as i32)
            != 0
            && (flag((*b).opening, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0)
            || panel != 0
        {
            x = w - x;
        }
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                {
                    pin(
                        b,
                        e,
                        x,
                        y,
                        half * (k as f64),
                        (half + 0.15f64) * (k as f64),
                        1.25f64,
                    );
                    pin(
                        b,
                        e,
                        x,
                        y,
                        (half + 0.15f64) * (k as f64),
                        (half + 0.22f64) * (k as f64),
                        1.0f64,
                    );
                }
                k += 2;
            }
        }
    } else if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"barn".as_ptr().cast_mut(),
    ) {
        let grip: f64 = if (flag((*b).opening, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0 {
            4.0f64
        } else {
            (w - 4.0f64)
        };
        pull_handle(b, e, grip, y, half, 1.0f64, 15.0f64);
        elevation_box(
            b,
            e,
            grip - 0.6f64,
            y - 2.0f64,
            grip + 0.6f64,
            y + 2.0f64,
            (-half) - 0.25f64,
            -half,
            (*b).hardware,
        );
        {
            let mut k: i32 = 0;
            while k < 2 {
                {
                    let cx: f64 = if k != 0 { (w - 5.0f64) } else { 5.0f64 };
                    let wheel: f64 = h + 4.85f64;
                    let track: f64 = half - 1.9f64;
                    elevation_box(
                        b,
                        e,
                        cx - 0.75f64,
                        h - 12.0f64,
                        cx + 0.75f64,
                        wheel + 1.4f64,
                        half,
                        half + 0.25f64,
                        (*b).hardware,
                    );
                    pin(b, e, cx, wheel, track - 0.5f64, track + 0.5f64, 1.6f64);
                    pin(b, e, cx, wheel, track - 0.5f64, half + 0.35f64, 0.3f64);
                }
                k += 1;
            }
        }
    } else if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    ) {
        let moving: i32 = if num((*b).style, c"panels".as_ptr().cast_mut()) == 3.0f64
            || (flag((*b).opening, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0
        {
            1
        } else {
            0
        };
        if panel != moving {
            return;
        }
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                pull_handle(
                    b,
                    e,
                    if moving != 0 { (w - 1.25f64) } else { 1.25f64 },
                    y,
                    (k as f64) * half,
                    k as f64,
                    9.0f64,
                );
                k += 2;
            }
        }
    } else if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"bifold".as_ptr().cast_mut(),
    ) {
        if (panel % 2) != 0 {
            pin(b, e, x, y, half, half + 1.0f64, 0.3f64);
            pin(b, e, x, y, half + 1.0f64, half + 1.7f64, 0.75f64);
        }
    } else {
        {
            let mut i: i32 = 0;
            while i < 3 {
                {
                    let cy: f64 = if i == 0 {
                        6.0f64
                    } else {
                        (if i == 1 { (h / 2.0f64) } else { (h - 6.0f64) })
                    };
                    cylinder_model(
                        (*b).scene,
                        location(e, 0.08f64, cy - 1.7f64, half),
                        location(e, 0.08f64, cy + 1.7f64, half),
                        0.24f64,
                        0.24f64,
                        12,
                        (*b).hardware,
                    );
                    elevation_box(
                        b,
                        e,
                        0.08f64,
                        cy - 1.7f64,
                        1.4f64,
                        cy + 1.7f64,
                        half,
                        half + 0.06f64,
                        (*b).hardware,
                    );
                }
                i += 1;
            }
        }
        if is(
            r,
            c"family".as_ptr().cast_mut(),
            c"shower".as_ptr().cast_mut(),
        ) {
            pull_handle(b, e, x, y, half, 1.0f64, 10.0f64);
            pull_handle(b, e, x, y, -half, -1i32 as f64, 10.0f64);
            return;
        }
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                {
                    pin(
                        b,
                        e,
                        x,
                        y,
                        (k as f64) * half,
                        (k as f64) * (half + 0.3f64),
                        1.25f64,
                    );
                    pin(
                        b,
                        e,
                        x,
                        y,
                        (k as f64) * (half + 0.3f64),
                        (k as f64) * (half + 1.65f64),
                        0.45f64,
                    );
                    if ((*b).outside as i32) != 0 && k == 1 {
                        pin(b, e, x, y + 5.5f64, half, half + 0.65f64, 1.25f64);
                        pin(b, e, x, y + 5.5f64, half + 0.65f64, half + 0.72f64, 0.48f64);
                        pull_handle(b, e, x, y - 5.0f64, half, 1.0f64, 9.0f64);
                    } else {
                        cylinder_model(
                            (*b).scene,
                            location(e, x, y, (k as f64) * (half + 1.65f64)),
                            location(
                                e,
                                fmax(1.0f64, x - 4.0f64),
                                y,
                                (k as f64) * (half + 1.65f64),
                            ),
                            0.4f64,
                            0.32f64,
                            12,
                            (*b).hardware,
                        );
                        if (*b).outside {
                            pin(b, e, x, y + 5.5f64, -half, (-half) - 0.5f64, 1.25f64);
                            elevation_box(
                                b,
                                e,
                                x - 1.0f64,
                                y + 5.2f64,
                                x + 1.0f64,
                                y + 5.8f64,
                                (-half) - 0.95f64,
                                (-half) - 0.5f64,
                                (*b).hardware,
                            );
                        }
                    }
                }
                k += 2;
            }
        }
    }
}

unsafe fn transom(b: *mut OpeningBuild, e: Elevation, inner: *mut V, n: i32, top: f64) {
    let mut pane: [V; 64] = [zeroed::<V>(); 64];
    let count0: i32 = clip_polygon(
        inner,
        n,
        v(0.0f64, 1.0f64),
        top + 1.75f64,
        &raw mut pane as *mut V,
        64,
    );
    let span: f64 = (*b).width * 0.5f64 - 0.75f64;
    elevation_box(
        b,
        e,
        -span,
        top,
        span,
        top + 1.75f64,
        -(*b).depth,
        (*b).depth,
        (*b).frame,
    );
    if count0 >= 3 {
        glazed_panel(
            b,
            e,
            &raw mut pane as *mut V,
            count0,
            0,
            1.4f64,
            1.8f64,
            (*b).leaf,
        );
    }
}

unsafe fn garage_panel(b: *mut OpeningBuild, e: Elevation) {
    let x: f64 = (*b).width * 0.5f64 - 0.75f64;
    let h: f64 = (*b).height - 0.75f64;
    let t: f64 = (*b).depth;
    let n: i32 = if h > 90.0f64 { 5 } else { 4 };
    let across: i32 = clamp(round((*b).width / 24.0f64), 2.0f64, 36.0f64) as i32;
    let height: f64 = h / (n as f64);
    let width: f64 = (2.0f64 * x) / (across as f64);
    let lift: f64 = if (flag((*b).r, c"showOpen3d".as_ptr().cast_mut()) as i32) != 0 {
        (clamp(
            num((*b).r, c"openPct".as_ptr().cast_mut()) * 0.01f64,
            0.0f64,
            1.0f64,
        ) * h)
    } else {
        0.0f64
    };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let low: f64 = (i as f64) * height + lift;
                let leg: f64 = fmin(1.0f64, fmax(0.0f64, ((low + height) - h) / height));
                let angle: f64 = -acos(1.0f64 - leg);
                let back: f64 = ((-t) + 1.4f64) - fmax(0.0f64, low - h);
                let p: Elevation = tilt_plane(
                    shift_plane(e, 0.0f64, fmin(low, h), back),
                    0.0f64,
                    0.0f64,
                    angle,
                );
                let glazed: bool =
                    i == n - 1 && (flag((*b).r, c"garageWindows".as_ptr().cast_mut()) as i32) != 0;
                if !glazed {
                    elevation_box(
                        b,
                        p,
                        -x,
                        0.12f64,
                        x,
                        height - 0.12f64,
                        -0.875f64,
                        0.875f64,
                        (*b).leaf,
                    );
                }
                {
                    let mut k: i32 = 0;
                    while k < across {
                        {
                            let left: f64 = (k as f64) * width - x;
                            if glazed {
                                sash_panel(
                                    b,
                                    p,
                                    left,
                                    0.12f64,
                                    left + width,
                                    height - 0.12f64,
                                    2.4f64,
                                    1.75f64,
                                    0,
                                    (*b).leaf,
                                );
                            } else {
                                raised_panel(
                                    b,
                                    shift_plane(p, 0.0f64, 0.0f64, 0.99f64),
                                    left + 1.25f64,
                                    2.5f64,
                                    (left + width) - 1.25f64,
                                    height - 2.5f64,
                                    0.5f64,
                                    true,
                                );
                            }
                        }
                        k += 1;
                    }
                }
                if i == 0 {
                    elevation_box(
                        b,
                        p,
                        -4i32 as f64,
                        4.0f64,
                        4.0f64,
                        5.0f64,
                        0.875f64,
                        2.0f64,
                        (*b).hardware,
                    );
                }
                {
                    let mut k: i32 = -1i32;
                    while k <= 1 {
                        pin(
                            b,
                            p,
                            (k as f64) * (x - 1.5f64),
                            height - 0.8f64,
                            -1.4f64,
                            -0.8f64,
                            0.75f64,
                        );
                        k += 2;
                    }
                }
            }
            i += 1;
        }
    }
    let ceiling: f64 = fmin(
        h + 6.0f64,
        number((*b).wall, c"height".as_ptr().cast_mut(), h + 12.0f64)
            - num((*b).opening, c"sill".as_ptr().cast_mut())
            - 2.0f64,
    );
    {
        let mut k: i32 = -1i32;
        while k <= 1 {
            {
                let at0: f64 = (k as f64) * (x + 2.0f64);
                elevation_box(
                    b,
                    e,
                    at0 - 0.75f64,
                    0.0f64,
                    at0 + 0.75f64,
                    ceiling,
                    (-t) - 3.0f64,
                    (-t) - 1.5f64,
                    (*b).hardware,
                );
                elevation_box(
                    b,
                    e,
                    at0 - 0.75f64,
                    ceiling,
                    at0 + 0.75f64,
                    ceiling + 1.5f64,
                    (-t) - h - 18.0f64,
                    (-t) - 1.5f64,
                    (*b).hardware,
                );
            }
            k += 2;
        }
    }
    elevation_box(
        b,
        e,
        -5i32 as f64,
        ceiling - 5.0f64,
        5.0f64,
        ceiling + 1.0f64,
        (-t) - h - 22.0f64,
        (-t) - h - 6.0f64,
        (*b).hardware,
    );
    elevation_box(
        b,
        e,
        -0.8f64,
        ceiling - 1.0f64,
        0.8f64,
        ceiling,
        (-t) - h - 6.0f64,
        -t,
        (*b).hardware,
    );
}

unsafe fn doors(b: *mut OpeningBuild, e: Elevation, inner: *mut V, n: i32) {
    let r: *mut Json = (*b).r;
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"garage".as_ptr().cast_mut(),
    ) {
        garage_panel(b, e);
        return;
    }
    let mut leaves: [Leaf; 8] = [zeroed::<Leaf>(); 8];
    let count0: i32 = opening_panels(
        (*(*b).scene).plan,
        (*b).style,
        (*b).wall,
        (*b).opening,
        r,
        (*b).exterior,
        true,
        &raw mut leaves as *mut Leaf,
    );
    let half: f64 = clamp(num(r, c"thickness".as_ptr().cast_mut()), 0.25f64, 4.0f64) * 0.5f64;
    let clear: f64 = (*b).width - 1.5f64;
    if count0 == 0 || clear < 0.1f64 {
        return;
    }
    let entry: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"entry".as_ptr().cast_mut(),
    );
    let slide: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"sliding".as_ptr().cast_mut(),
    );
    let fold: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"bifold".as_ptr().cast_mut(),
    );
    let mut head: f64 = (*(&raw mut leaves as *mut Leaf).offset(0isize)).high;
    let limit: f64 = if num(r, c"rise".as_ptr().cast_mut()) > 0.0f64 {
        num(r, c"spring".as_ptr().cast_mut())
    } else {
        ((*b).height - 0.75f64)
    };
    if entry {
        head = fmin(80.0f64, limit - 0.75f64);
    }
    if num(r, c"rise".as_ptr().cast_mut()) > 0.0f64 && !entry {
        head = limit - 1.75f64;
    }
    if (entry as i32) != 0 && clear >= 52.0f64 {
        let dw: f64 = fmin(36.0f64, clear - 25.0f64);
        let sl: f64 = (clear - dw - 5.0f64) * 0.5f64;
        {
            let mut k: i32 = -1i32;
            while k <= 1 {
                {
                    let center: f64 = (k as f64) * (dw * 0.5f64 + 2.5f64 + sl * 0.5f64);
                    let post: f64 = (k as f64) * (dw * 0.5f64 + 1.25f64);
                    elevation_box(
                        b,
                        e,
                        post - 1.25f64,
                        0.0f64,
                        post + 1.25f64,
                        head,
                        -(*b).depth,
                        (*b).depth,
                        (*b).frame,
                    );
                    sash_panel(
                        b,
                        e,
                        center - sl * 0.5f64,
                        0.5f64,
                        center + sl * 0.5f64,
                        head,
                        2.0f64,
                        1.8f64,
                        0,
                        (*b).leaf,
                    );
                }
                k += 2;
            }
        }
    }
    if num(r, c"rise".as_ptr().cast_mut()) > 0.0f64
        || ((entry as i32) != 0 && limit - head > 8.0f64)
    {
        transom(b, e, inner, n, head);
    }
    if (slide as i32) != 0
        || (fold as i32) != 0
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"bypass".as_ptr().cast_mut(),
        ) as i32)
            != 0
    {
        elevation_box(
            b,
            e,
            (-clear) * 0.5f64,
            (*b).height - 1.4f64,
            clear * 0.5f64,
            (*b).height - 0.75f64,
            -1.8f64,
            1.8f64,
            (*b).hardware,
        );
        if slide {
            elevation_box(
                b,
                e,
                (-clear) * 0.5f64,
                0.0f64,
                clear * 0.5f64,
                0.75f64,
                -1.8f64,
                1.8f64,
                (*b).hardware,
            );
        }
    }
    if is(
        r,
        c"family".as_ptr().cast_mut(),
        c"barn".as_ptr().cast_mut(),
    ) {
        let length0: f64 = 2.0f64 * ((*b).width + 4.0f64) + 4.0f64;
        let a: f64 = if (flag((*b).opening, c"hingeAtB".as_ptr().cast_mut()) as i32) != 0 {
            ((-(*b).width) * 0.5f64 - 2.0f64)
        } else {
            (((*b).width * 0.5f64 + 2.0f64) - length0)
        };
        let y: f64 = head + 2.5f64;
        let z: f64 = (*b).depth;
        let side: i32 = (if (flag((*b).opening, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
            (-1i32)
        } else {
            1
        }) * (*b).exterior;
        elevation_box(
            b,
            e,
            a,
            y - 0.75f64,
            a + length0,
            y + 0.75f64,
            (z + 1.5f64) * (side as f64),
            (z + 1.9f64) * (side as f64),
            (*b).hardware,
        );
        {
            let mut k: i32 = 0;
            while k < 3 {
                pin(
                    b,
                    e,
                    a + 2.0f64 + (k as f64) * (length0 * 0.5f64 - 2.0f64),
                    y,
                    z * (side as f64),
                    (z + 1.5f64) * (side as f64),
                    0.45f64,
                );
                k += 1;
            }
        }
        {
            let mut k: i32 = 0;
            while k < 2 {
                {
                    let edge: f64 = if k != 0 { (a + length0) } else { (a - 0.6f64) };
                    elevation_box(
                        b,
                        e,
                        edge,
                        y - 0.4f64,
                        edge + 0.6f64,
                        y + 1.6f64,
                        (z + 1.3f64) * (side as f64),
                        (z + 2.1f64) * (side as f64),
                        (*b).hardware,
                    );
                }
                k += 1;
            }
        }
    }
    {
        let mut i: i32 = 0;
        'cycle4: while i < count0 {
            {
                let d: Leaf = *(&raw mut leaves as *mut Leaf).offset(i as isize);
                let axis: V = unit(sub(d.b, d.a));
                let mut face: i32 = (*b).exterior;
                if is(
                    r,
                    c"family".as_ptr().cast_mut(),
                    c"barn".as_ptr().cast_mut(),
                ) {
                    face = if (flag((*b).opening, c"swingRight".as_ptr().cast_mut()) as i32) != 0 {
                        (-1i32)
                    } else {
                        1
                    };
                }
                let hinged: bool = (is(
                    r,
                    c"family".as_ptr().cast_mut(),
                    c"hinged".as_ptr().cast_mut(),
                ) as i32)
                    != 0
                    || (is(
                        r,
                        c"family".as_ptr().cast_mut(),
                        c"double".as_ptr().cast_mut(),
                    ) as i32)
                        != 0
                    || (entry as i32) != 0
                    || (is(
                        r,
                        c"family".as_ptr().cast_mut(),
                        c"shower".as_ptr().cast_mut(),
                    ) as i32)
                        != 0;
                if hinged {
                    face = ((if dot(sub(d.closed, d.a), unit(vec((*b).wall))) < 0.0f64 {
                        (-1i32)
                    } else {
                        1
                    }) * (if (flag((*b).opening, c"swingRight".as_ptr().cast_mut()) as i32)
                        != 0
                    {
                        (-1i32)
                    } else {
                        1
                    }));
                }
                let gap: f64 = if (hinged as i32) != 0 {
                    (if count0 == 2 { 0.12f64 } else { 0.25f64 })
                } else {
                    0.0f64
                };
                let width: f64 = dist(d.a, d.b) - gap;
                let height: f64 = head
                    - d.low
                    - (if (hinged as i32) != 0 {
                        0.25f64
                    } else {
                        0.0f64
                    });
                if width < 0.1f64 || height < 0.1f64 {
                    {
                        i += 1;
                        continue 'cycle4;
                    }
                }
                let mut leaf: Elevation = elevation(d.a, axis, face, (*b).base + d.low);
                if hinged {
                    leaf = shift_plane(leaf, 0.0f64, 0.0f64, -half);
                }
                panel_design(b, leaf, width, height, half);
                hardware(b, leaf, width, height, half, i);
            }
            i += 1;
        }
    }
}

unsafe fn window_panes(b: *mut OpeningBuild, e: Elevation, inner: *mut V, n: i32) {
    let r: *mut Json = (*b).r;
    let sw: f64 = clamp(num(r, c"sashWidth".as_ptr().cast_mut()), 0.5f64, 6.0f64);
    let hung: bool = (is(
        r,
        c"family".as_ptr().cast_mut(),
        c"double-hung".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"single-hung".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let casement: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"casement".as_ptr().cast_mut(),
    );
    let awning: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"awning".as_ptr().cast_mut(),
    );
    let hopper: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"hopper".as_ptr().cast_mut(),
    );
    let arched: bool = num(r, c"rise".as_ptr().cast_mut()) > 0.0f64;
    let mut leaves: [Leaf; 8] = [zeroed::<Leaf>(); 8];
    let cells: i32 = opening_panels(
        (*(*b).scene).plan,
        (*b).style,
        (*b).wall,
        (*b).opening,
        r,
        (*b).exterior,
        true,
        &raw mut leaves as *mut Leaf,
    );
    if cells == 0 {
        glazed_panel(b, e, inner, n, 0, 0.7f64, 1.5f64, (*b).frame);
        return;
    }
    let angle: f64 = if (flag(r, c"showOpen3d".as_ptr().cast_mut()) as i32) != 0 {
        ((clamp(num(r, c"openAngle".as_ptr().cast_mut()), 0.0f64, 90.0f64) * 3.141592653589793f64)
            / 180.0f64)
    } else {
        0.0f64
    };
    {
        let mut i: i32 = 0;
        while i < cells {
            {
                let l: Leaf = *(&raw mut leaves as *mut Leaf).offset(i as isize);
                let span: f64 = dist(l.a, l.b);
                let sash: i32 = if (hung as i32) != 0 {
                    (if (i % 2) != 0 { 1 } else { (-1i32) })
                } else {
                    0
                };
                let rail: f64 = sw
                    + (if (casement as i32) != 0 || (awning as i32) != 0 || (hopper as i32) != 0 {
                        0.5f64
                    } else {
                        0.0f64
                    });
                let mut pane: Elevation = elevation(l.a, sub(l.b, l.a), (*b).exterior, (*b).base);
                if (awning as i32) != 0 || (hopper as i32) != 0 {
                    pane = tilt_plane(
                        pane,
                        if (awning as i32) != 0 { l.high } else { l.low },
                        if (awning as i32) != 0 {
                            0.9f64
                        } else {
                            (-0.9f64)
                        },
                        -angle,
                    );
                }
                sash_panel(
                    b,
                    pane,
                    0.0f64,
                    l.low,
                    span,
                    l.high,
                    rail,
                    if (hung as i32) != 0 { 1.5f64 } else { 1.8f64 },
                    sash,
                    (*b).frame,
                );
                if ((hung as i32) != 0 && sash < 0) {
                    elevation_box(
                        b,
                        pane,
                        span * 0.5f64 - 1.2f64,
                        l.high,
                        span * 0.5f64 + 1.2f64,
                        l.high + 0.48f64,
                        -0.75f64,
                        0.25f64,
                        (*b).hardware,
                    );
                    {
                        let mut k: i32 = 0;
                        while k < 2 {
                            {
                                let x: f64 = if k != 0 { (span - 5.0f64) } else { 5.0f64 };
                                if x > 0.8f64 && x < span - 0.8f64 {
                                    elevation_box(
                                        b,
                                        pane,
                                        x - 0.8f64,
                                        l.low + 0.6f64,
                                        x + 0.8f64,
                                        l.low + 1.4f64,
                                        -1.25f64,
                                        -0.75f64,
                                        (*b).hardware,
                                    );
                                }
                            }
                            k += 1;
                        }
                    }
                } else if ((casement as i32) != 0 && !(cells == 3 && i == 1))
                    || (awning as i32) != 0
                    || (hopper as i32) != 0
                {
                    let y: f64 = if (hopper as i32) != 0 {
                        (l.high - 1.2f64)
                    } else {
                        (l.low + 1.2f64)
                    };
                    let x: f64 = if (casement as i32) != 0 {
                        fmax(0.5f64, span - 4.0f64)
                    } else {
                        (span * 0.5f64)
                    };
                    elevation_box(
                        b,
                        pane,
                        x - 1.5f64,
                        y - 0.6f64,
                        x + 1.5f64,
                        y + 0.6f64,
                        -1.55f64,
                        -0.9f64,
                        (*b).hardware,
                    );
                    pin(b, pane, x, y, -2.2f64, -1.55f64, 0.28f64);
                    elevation_box(
                        b,
                        pane,
                        x - 0.3f64,
                        y - 0.28f64,
                        x + 2.6f64,
                        y + 0.28f64,
                        -2.4f64,
                        -1.98f64,
                        (*b).hardware,
                    );
                }
            }
            i += 1;
        }
    }
    let frame: f64 = clamp(num(r, c"frameWidth".as_ptr().cast_mut()), 0.5f64, 6.0f64);
    let columns: i32 = if (hung as i32) != 0 {
        (cells / 2)
    } else {
        (if (casement as i32) != 0 { cells } else { 1 })
    };
    let top: f64 = if (arched as i32) != 0 {
        (num(r, c"spring".as_ptr().cast_mut()) - 1.0f64)
    } else {
        ((*b).height - frame)
    };
    {
        let mut j: i32 = 1;
        while j < columns {
            {
                let mull: f64 = if (hung as i32) != 0 { 2.0f64 } else { 1.75f64 };
                let cell: f64 = (((*b).width - 2.0f64 * frame) + mull) / (columns as f64);
                let x: f64 = (-(*b).width) * 0.5f64 + frame + cell * (j as f64);
                elevation_box(b, e, x - mull, frame, x, top, -1.8f64, 1.8f64, (*b).frame);
            }
            j += 1;
        }
    }
    if arched {
        transom(b, e, inner, n, top);
    }
}

unsafe fn turn_pane(mut e: Elevation, pivot: f64, angle: f64) -> Elevation {
    let at: V3 = location(e, pivot, 0.0f64, 0.0f64);
    let u: V3 = e.x;
    let out: V3 = e.z;
    e.x = plus(times(u, cos(angle)), times(out, sin(angle)));
    e.z = plus(times(u, -sin(angle)), times(out, cos(angle)));
    e.at = plus(at, times(e.x, -pivot));
    return e;
}

unsafe fn projecting_section(
    b: *mut OpeningBuild,
    e: Elevation,
    index: i32,
    count0: i32,
    length0: f64,
    h: f64,
) {
    let r: *mut Json = (*b).r;
    let garden: bool = is(
        r,
        c"family".as_ptr().cast_mut(),
        c"garden".as_ptr().cast_mut(),
    );
    let right: bool = index + 1 == count0;
    let jamb: f64 = if (garden as i32) != 0 {
        0.75f64
    } else {
        1.5f64
    };
    let a: f64 = if index != 0 { 1.75f64 } else { 0.5f64 };
    let c: f64 = length0 - (if (right as i32) != 0 { 0.5f64 } else { 1.75f64 });
    if c - a < 2.0f64 || h < 2.0f64 {
        return;
    }
    let mut outline: [V; 4] = [
        V { x: a, y: 0.0f64 },
        V { x: c, y: 0.0f64 },
        V { x: c, y: h },
        V { x: a, y: h },
    ];
    let mut inner: [V; 64] = [zeroed::<V>(); 64];
    if !inner_profile(
        &raw mut outline as *mut V,
        4,
        jamb,
        &raw mut inner as *mut V,
    ) {
        return;
    }
    border(
        b,
        e,
        &raw mut outline as *mut V,
        &raw mut inner as *mut V,
        4,
        if (garden as i32) != 0 {
            (-1i32 as f64)
        } else {
            (-1.75f64)
        },
        if (garden as i32) != 0 {
            1.0f64
        } else {
            1.75f64
        },
        (*b).frame,
        true,
    );
    let style: *mut i8 = bay_style(r, index, count0);
    let hung: bool = strcmp(style, c"double-hung".as_ptr().cast_mut()) == 0
        || strcmp(style, c"window-single-hung".as_ptr().cast_mut()) == 0;
    let left: f64 = (*(&raw mut inner as *mut V).offset(0isize)).x;
    let low: f64 = (*(&raw mut inner as *mut V).offset(0isize)).y;
    let end: f64 = (*(&raw mut inner as *mut V).offset(2isize)).x;
    let high: f64 = (*(&raw mut inner as *mut V).offset(2isize)).y;
    let sw: f64 = clamp(num(r, c"sashWidth".as_ptr().cast_mut()), 0.5f64, 6.0f64);
    if hung {
        let mid: f64 = low
            + (high - low)
                * clamp(num(r, c"bottomSash".as_ptr().cast_mut()), 20.0f64, 80.0f64)
                * 0.01f64;
        let pct: f64 = if (flag(r, c"showOpen3d".as_ptr().cast_mut()) as i32) != 0 {
            clamp(
                num(r, c"openPct".as_ptr().cast_mut()) * 0.01f64,
                0.0f64,
                1.0f64,
            )
        } else {
            0.0f64
        };
        let lift: f64 = pct * fmax(0.0f64, fmin(high - mid, mid - low - 2.0f64 * sw));
        sash_panel(
            b,
            shift_plane(e, 0.0f64, 0.0f64, 0.8f64),
            left,
            mid - 0.6f64,
            end,
            high,
            sw,
            1.4f64,
            1,
            (*b).frame,
        );
        sash_panel(
            b,
            shift_plane(e, 0.0f64, lift, -0.8f64),
            left,
            low,
            end,
            mid + 0.6f64,
            sw,
            1.4f64,
            -1i32,
            (*b).frame,
        );
    } else if strcmp(style, c"window-awning".as_ptr().cast_mut()) == 0
        || strcmp(style, c"window-casement".as_ptr().cast_mut()) == 0
    {
        let angle: f64 = if (flag(r, c"showOpen3d".as_ptr().cast_mut()) as i32) != 0 {
            ((clamp(num(r, c"openAngle".as_ptr().cast_mut()), 0.0f64, 90.0f64)
                * 3.141592653589793f64)
                / 180.0f64)
        } else {
            0.0f64
        };
        let panel: Elevation = if strcmp(style, c"window-awning".as_ptr().cast_mut()) == 0 {
            tilt_plane(e, high, 0.9f64, -angle)
        } else {
            turn_pane(
                e,
                if (right as i32) != 0 { end } else { left },
                if (right as i32) != 0 { (-angle) } else { angle },
            )
        };
        sash_panel(
            b,
            panel,
            left,
            low,
            end,
            high,
            sw + 0.5f64,
            1.8f64,
            0,
            (*b).frame,
        );
        let mid: f64 = (left + end) * 0.5f64;
        elevation_box(
            b,
            panel,
            mid - 1.25f64,
            low + 0.7f64,
            mid + 1.25f64,
            low + 1.7f64,
            -1.5f64,
            -0.9f64,
            (*b).hardware,
        );
    } else {
        glazed_panel(
            b,
            e,
            &raw mut inner as *mut V,
            4,
            0,
            0.35f64,
            1.1f64,
            (*b).frame,
        );
    }
}

unsafe fn projecting_window(b: *mut OpeningBuild, e: Elevation, points: *mut V, n: i32) {
    let h: f64 = (*b).height;
    let depth: f64 = (*b).depth;
    let mut max0: f64 = 0.0f64;
    let garden: bool = is(
        (*b).r,
        c"family".as_ptr().cast_mut(),
        c"garden".as_ptr().cast_mut(),
    );
    let horizontal: Elevation = Elevation {
        at: e.at,
        x: e.x,
        y: e.z,
        z: e.y,
    };
    let mut footprint0: [V; 16] = [zeroed::<V>(); 16];
    let mut roof: [V; 16] = [zeroed::<V>(); 16];
    {
        let mut i: i32 = 0;
        while i <= n {
            {
                max0 = fmax(max0, (*points.offset(i as isize)).y);
                (*(&raw mut footprint0 as *mut V).offset(i as isize)) = v(
                    (*points.offset(i as isize)).x,
                    (*points.offset(i as isize)).y + depth,
                );
                if i == 0 {
                    (*(&raw mut roof as *mut V).offset(i as isize)) =
                        v((*points.offset(i as isize)).x - 3.0f64, depth);
                } else if i == n {
                    (*(&raw mut roof as *mut V).offset(i as isize)) =
                        v((*points.offset(i as isize)).x + 3.0f64, depth);
                } else {
                    let n0: V = perp(unit(sub(
                        *points.offset(i as isize),
                        *points.offset((i - 1) as isize),
                    )));
                    let n1: V = perp(unit(sub(
                        *points.offset((i + 1) as isize),
                        *points.offset(i as isize),
                    )));
                    let u: V = unit(add(n0, n1));
                    (*(&raw mut roof as *mut V).offset(i as isize)) = add(
                        *(&raw mut footprint0 as *mut V).offset(i as isize),
                        mul(u, 3.25f64 / fmax(0.4f64, dot(u, n0))),
                    );
                }
            }
            i += 1;
        }
    }
    (*(&raw mut footprint0 as *mut V).offset((n + 1) as isize)) = v((*b).width * 0.5f64, -depth);
    (*(&raw mut footprint0 as *mut V).offset((n + 2) as isize)) = v((-(*b).width) * 0.5f64, -depth);
    profile_solid(
        (*b).scene,
        horizontal,
        &raw mut footprint0 as *mut V,
        n + 3,
        -1.5f64,
        0.0f64,
        (*b).trim,
    );
    if !garden {
        profile_solid(
            (*b).scene,
            horizontal,
            &raw mut footprint0 as *mut V,
            n + 3,
            h - 0.75f64,
            h,
            (*b).trim,
        );
    }
    {
        let mut i: i32 = 0;
        'cycle2: while i < n {
            {
                let at0: V = *(&raw mut footprint0 as *mut V).offset(i as isize);
                let span: V = sub(
                    *(&raw mut footprint0 as *mut V).offset((i + 1) as isize),
                    at0,
                );
                if length(span) < 0.1f64 {
                    {
                        i += 1;
                        continue 'cycle2;
                    }
                }
                let section: Elevation = turn_pane(
                    shift_plane(e, at0.x, 0.0f64, at0.y),
                    0.0f64,
                    atan2(span.y, span.x),
                );
                projecting_section(
                    b,
                    section,
                    i,
                    n,
                    length(span),
                    if (garden as i32) != 0 {
                        (h - 2.0f64)
                    } else {
                        h
                    },
                );
                if i != 0 {
                    let t: f64 = if (garden as i32) != 0 { 0.9f64 } else { 1.6f64 };
                    elevation_box(
                        b,
                        e,
                        at0.x - t,
                        0.0f64,
                        at0.x + t,
                        h,
                        at0.y - t,
                        at0.y + t,
                        (*b).frame,
                    );
                }
            }
            i += 1;
        }
    }
    if garden {
        let mut glass: Scene = *(*b).scene;
        if ((*b).transparent as i32) != 0 && !glass.glass.is_null() {
            glass.triangle = glass.glass;
        }
        profile_solid(
            &raw mut glass,
            horizontal,
            &raw mut footprint0 as *mut V,
            n + 1,
            h * 0.48f64,
            h * 0.48f64 + 0.3f64,
            (*b).glass,
        );
        let left: f64 = (-(*b).width) * 0.5f64;
        let right: f64 = -left;
        let a: V3 = location(e, left, h + 1.0f64, depth);
        let c: V3 = location(e, right, h + 1.0f64, depth);
        let d: V3 = location(e, right, h - 2.0f64, depth + max0);
        let f: V3 = location(e, left, h - 2.0f64, depth + max0);
        model_quad(&raw mut glass, a, c, d, f, (*b).glass);
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
            glass.triangle,
        )(
            glass.user,
            a,
            f,
            location(e, left, h - 2.0f64, depth),
            (*b).glass,
        );
        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
            glass.triangle,
        )(
            glass.user,
            c,
            location(e, right, h - 2.0f64, depth),
            d,
            (*b).glass,
        );
        cylinder_model((*b).scene, a, f, 0.65f64, 0.65f64, 8, (*b).frame);
        cylinder_model((*b).scene, c, d, 0.65f64, 0.65f64, 8, (*b).frame);
        cylinder_model((*b).scene, d, f, 0.65f64, 0.65f64, 8, (*b).frame);
    } else {
        let skirt: f64 = fmin(12.0f64, num((*b).opening, c"sill".as_ptr().cast_mut()));
        if skirt > 1.5f64 {
            let paint: u32 = part_color(
                b,
                c"skirt".as_ptr().cast_mut(),
                c"trim-white".as_ptr().cast_mut(),
                15526367u32,
            );
            profile_solid(
                (*b).scene,
                horizontal,
                &raw mut footprint0 as *mut V,
                n + 1,
                -skirt,
                -1.5f64,
                paint,
            );
        }
        let mat: u32 = part_color(
            b,
            c"roof".as_ptr().cast_mut(),
            c"roof-shingle-charcoal".as_ptr().cast_mut(),
            5592660u32,
        );
        profile_solid(
            (*b).scene,
            horizontal,
            &raw mut roof as *mut V,
            n + 1,
            h,
            h + 2.5f64,
            (*b).trim,
        );
        let at0: f64 = h + 2.5f64;
        let room: f64 = num((*b).wall, c"height".as_ptr().cast_mut())
            - num((*b).opening, c"sill".as_ptr().cast_mut())
            - at0
            - 1.0f64;
        let top: f64 = at0 + fmax(2.0f64, fmin((max0 + 3.25f64) * 0.5f64, room));
        {
            let mut i: i32 = 0;
            while i < n {
                {
                    let a: V3 = location(
                        e,
                        (*(&raw mut roof as *mut V).offset(i as isize)).x,
                        at0,
                        (*(&raw mut roof as *mut V).offset(i as isize)).y,
                    );
                    let c: V3 = location(
                        e,
                        (*(&raw mut roof as *mut V).offset((i + 1) as isize)).x,
                        at0,
                        (*(&raw mut roof as *mut V).offset((i + 1) as isize)).y,
                    );
                    let t0: V3 = location(
                        e,
                        (*(&raw mut roof as *mut V).offset(i as isize)).x,
                        top,
                        depth,
                    );
                    let t1: V3 = location(
                        e,
                        (*(&raw mut roof as *mut V).offset((i + 1) as isize)).x,
                        top,
                        depth,
                    );
                    if i == 0 {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                            (*(*b).scene).triangle,
                        )((*(*b).scene).user, a, c, t1, mat);
                    } else if i + 1 == n {
                        transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32)>(
                            (*(*b).scene).triangle,
                        )((*(*b).scene).user, a, c, t0, mat);
                    } else {
                        model_quad((*b).scene, a, c, t1, t0, mat);
                    }
                }
                i += 1;
            }
        }
    }
}

unsafe fn shutters(b: *mut OpeningBuild, e: Elevation) {
    let shutter: *mut Json = get((*b).r, c"shutters".as_ptr().cast_mut());
    if !(*b).window
        || (is(
            shutter,
            c"style".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (*text(shutter, c"style".as_ptr().cast_mut())) == 0
    {
        return;
    }
    let w: f64 = clamp(
        if num(shutter, c"width".as_ptr().cast_mut()) > 0.0f64 {
            num(shutter, c"width".as_ptr().cast_mut())
        } else {
            ((*b).width * 0.5f64)
        },
        0.1f64,
        48.0f64,
    );
    let h: f64 = (*b).height;
    let z: f64 = (*b).depth + 1.0f64;
    let paint: u32 = part_color(
        b,
        c"shutter".as_ptr().cast_mut(),
        c"shutter-paint".as_ptr().cast_mut(),
        3952720u32,
    );
    {
        let mut i: i32 = 0;
        while i < 2 {
            {
                let a: f64 = ((if i != 0 { 1 } else { (-1i32) }) as f64)
                    * ((*b).width * 0.5f64 + 4.0f64)
                    - (if i != 0 { 0.0f64 } else { w });
                let end: f64 = a + w;
                if is(
                    shutter,
                    c"style".as_ptr().cast_mut(),
                    c"board".as_ptr().cast_mut(),
                ) {
                    {
                        let mut k: i32 = 0;
                        while k < 3 {
                            elevation_box(
                                b,
                                e,
                                a + (w * (k as f64)) / 3.0f64 + 0.07f64,
                                0.0f64,
                                (a + (w * ((k + 1) as f64)) / 3.0f64) - 0.07f64,
                                h,
                                z,
                                z + 1.0f64,
                                paint,
                            );
                            k += 1;
                        }
                    }
                    {
                        let mut k: i32 = 0;
                        while k < 2 {
                            elevation_box(
                                b,
                                e,
                                a,
                                h * (if k != 0 { 0.8f64 } else { 0.2f64 }) - 1.5f64,
                                end,
                                h * (if k != 0 { 0.8f64 } else { 0.2f64 }) + 1.5f64,
                                z + 1.0f64,
                                z + 1.7f64,
                                paint,
                            );
                            k += 1;
                        }
                    }
                } else {
                    let rail: f64 = fmin(2.0f64, w * 0.22f64);
                    elevation_box(b, e, a, 0.0f64, a + rail, h, z, z + 1.4f64, paint);
                    elevation_box(b, e, end - rail, 0.0f64, end, h, z, z + 1.4f64, paint);
                    {
                        let mut k: i32 = 0;
                        'cycle4: while k < 3 {
                            {
                                let y: f64 = (k as f64) * (h - rail) * 0.5f64;
                                elevation_box(
                                    b,
                                    e,
                                    a + rail,
                                    y,
                                    end - rail,
                                    y + rail,
                                    z,
                                    z + 1.4f64,
                                    paint,
                                );
                                if k == 2 {
                                    {
                                        k += 1;
                                        continue 'cycle4;
                                    }
                                }
                                let hi: f64 = y + (h - rail) * 0.5f64;
                                if is(
                                    shutter,
                                    c"style".as_ptr().cast_mut(),
                                    c"louvered".as_ptr().cast_mut(),
                                ) {
                                    let count0: i32 =
                                        clamp(ceil((hi - y) / 1.85f64), 1.0f64, 96.0f64) as i32;
                                    {
                                        let mut j: i32 = 0;
                                        while j < count0 {
                                            {
                                                let space: f64 = (hi - y - rail) / (count0 as f64);
                                                let mid: f64 =
                                                    y + rail + ((j as f64) + 0.5f64) * space;
                                                let blade: Elevation = tilt_plane(
                                                    e,
                                                    mid,
                                                    z + 0.7f64,
                                                    (-3.141592653589793f64) / 6.0f64,
                                                );
                                                elevation_box(
                                                    b,
                                                    blade,
                                                    a + rail,
                                                    mid - space * 0.55f64,
                                                    end - rail,
                                                    mid + space * 0.55f64,
                                                    z + 0.57f64,
                                                    z + 0.83f64,
                                                    paint,
                                                );
                                            }
                                            j += 1;
                                        }
                                    }
                                } else {
                                    elevation_box(
                                        b,
                                        e,
                                        a + rail,
                                        y + rail,
                                        end - rail,
                                        hi,
                                        z + 0.2f64,
                                        z + 0.9f64,
                                        paint,
                                    );
                                    elevation_box(
                                        b,
                                        e,
                                        a + rail + 0.75f64,
                                        y + rail + 0.75f64,
                                        end - rail - 0.75f64,
                                        hi - 0.75f64,
                                        z + 0.9f64,
                                        z + 1.2f64,
                                        paint,
                                    );
                                }
                            }
                            k += 1;
                        }
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn coverings(b: *mut OpeningBuild, e: Elevation) {
    if !visible(
        (*(*b).scene).plan,
        c"window-treatments".as_ptr().cast_mut(),
        true,
    ) {
        return;
    }
    let own: *mut Json = get((*b).opening, c"treatments".as_ptr().cast_mut());
    if ((*text(own, c"blinds".as_ptr().cast_mut()) as i32) != 0
        && !is(
            own,
            c"blinds".as_ptr().cast_mut(),
            c"none".as_ptr().cast_mut(),
        ))
        || ((*text(own, c"curtains".as_ptr().cast_mut()) as i32) != 0
            && !is(
                own,
                c"curtains".as_ptr().cast_mut(),
                c"none".as_ptr().cast_mut(),
            ))
    {
        treatment_model((*b).scene, (*b).opening, (*b).wall, (*b).base);
        return;
    }
    let t: *mut Json = get((*b).r, c"treatment".as_ptr().cast_mut());
    if (*text(t, c"kind".as_ptr().cast_mut())) == 0
        || (is(t, c"kind".as_ptr().cast_mut(), c"none".as_ptr().cast_mut()) as i32) != 0
    {
        return;
    }
    let x: f64 = (*b).width * 0.5f64;
    let h: f64 = (*b).height;
    let z: f64 = (-(*b).depth) - 3.0f64;
    let paint: u32 = part_color(
        b,
        c"treatment".as_ptr().cast_mut(),
        c"".as_ptr().cast_mut(),
        color(text(t, c"color".as_ptr().cast_mut()), 15327956u32),
    );
    if is(
        t,
        c"kind".as_ptr().cast_mut(),
        c"blinds".as_ptr().cast_mut(),
    ) {
        let rows: i32 = clamp(ceil(h / 2.0f64), 1.0f64, 180.0f64) as i32;
        {
            let mut i: i32 = 0;
            while i < rows {
                {
                    let y: f64 = (h * ((i as f64) + 0.5f64)) / (rows as f64);
                    elevation_box(
                        b,
                        tilt_plane(e, y, z, 0.65f64),
                        -x,
                        y - 0.92f64,
                        x,
                        y + 0.92f64,
                        z - 0.13f64,
                        z + 0.13f64,
                        paint,
                    );
                }
                i += 1;
            }
        }
    } else if is(t, c"kind".as_ptr().cast_mut(), c"shade".as_ptr().cast_mut()) {
        elevation_box(b, e, -x, h * 0.35f64, x, h, z - 0.1f64, z + 0.1f64, paint);
    } else {
        if !is(
            t,
            c"kind".as_ptr().cast_mut(),
            c"valance".as_ptr().cast_mut(),
        ) {
            cylinder_model(
                (*b).scene,
                location(e, (-x) - 4.0f64, h + 4.0f64, z),
                location(e, x + 4.0f64, h + 4.0f64, z),
                0.6f64,
                0.6f64,
                12,
                (*b).hardware,
            );
            {
                let mut k: i32 = -1i32;
                while k <= 1 {
                    {
                        let mut i: i32 = 0;
                        while i < 24 {
                            {
                                let a: f64 = x - ((i as f64) * x) / 48.0f64;
                                let u: f64 = x - (((i + 1) as f64) * x) / 48.0f64;
                                let mut slat: [V; 4] = [
                                    V {
                                        x: (k as f64) * a,
                                        y: z,
                                    },
                                    V {
                                        x: (k as f64) * u,
                                        y: z + 0.68f64,
                                    },
                                    V {
                                        x: (k as f64) * u,
                                        y: z + 0.83f64,
                                    },
                                    V {
                                        x: (k as f64) * a,
                                        y: z + 0.15f64,
                                    },
                                ];
                                if (i % 2) != 0 {
                                    (*(&raw mut slat as *mut V).offset(0isize)).y += 0.68f64;
                                    (*(&raw mut slat as *mut V).offset(1isize)).y -= 0.68f64;
                                    (*(&raw mut slat as *mut V).offset(2isize)).y -= 0.68f64;
                                    (*(&raw mut slat as *mut V).offset(3isize)).y += 0.68f64;
                                }
                                let horizontal: Elevation = Elevation {
                                    at: e.at,
                                    x: e.x,
                                    y: e.z,
                                    z: e.y,
                                };
                                profile_solid(
                                    (*b).scene,
                                    horizontal,
                                    &raw mut slat as *mut V,
                                    4,
                                    -fmin(4.0f64, num((*b).opening, c"sill".as_ptr().cast_mut())),
                                    h + 4.0f64,
                                    paint,
                                );
                            }
                            i += 1;
                        }
                    }
                    k += 2;
                }
            }
        }
        if !is(
            t,
            c"kind".as_ptr().cast_mut(),
            c"curtains".as_ptr().cast_mut(),
        ) {
            elevation_box(
                b,
                e,
                (-x) - 3.0f64,
                h - 8.0f64,
                x + 3.0f64,
                h + 4.0f64,
                z - 1.5f64,
                z,
                paint,
            );
        }
    }
}

unsafe fn unit_model(s: *mut Scene, o: *mut Json, w: *mut Json, sill: f64, parts: *mut Json) {
    let base: f64 = sill - num(o, c"sill".as_ptr().cast_mut());
    let th: f64 = num(w, c"thickness".as_ptr().cast_mut());
    let mut part_scene: Scene = *s;
    part_scene.proxy = o;
    let frame: u32 = surface_finish(
        s,
        o,
        c"frame".as_ptr().cast_mut(),
        c"trim-white".as_ptr().cast_mut(),
        15328475u32,
    );
    {
        let mut i: i32 = 0;
        while i < count(parts) {
            {
                let part: *mut Json = at(parts, i);
                let center: f64 = num(part, c"offset".as_ptr().cast_mut());
                let half: f64 = num(part, c"width".as_ptr().cast_mut()) * 0.5f64;
                let a: V = along(w, center - half);
                let c: V = along(w, center + half);
                let bottom: f64 = base + num(part, c"sill".as_ptr().cast_mut());
                let top: f64 = bottom + num(part, c"height".as_ptr().cast_mut());
                bar_model(s, a, c, th, sill, bottom, frame);
                bar_model(
                    s,
                    a,
                    c,
                    th,
                    top,
                    sill + num(o, c"height".as_ptr().cast_mut()),
                    frame,
                );
                if i != 0 {
                    bar_model(
                        s,
                        along(w, center - half - 2.0f64),
                        a,
                        th + 0.25f64,
                        sill,
                        sill + num(o, c"height".as_ptr().cast_mut()),
                        frame,
                    );
                }
                opening_model(&raw mut part_scene, part, w, bottom);
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn opening_model(s: *mut Scene, o: *mut Json, w: *mut Json, sill: f64) {
    if o.is_null()
        || w.is_null()
        || num(o, c"width".as_ptr().cast_mut()) <= 0.01f64
        || num(o, c"height".as_ptr().cast_mut()) <= 0.01f64
    {
        return;
    }
    let parts: *mut Json = opening_parts(o);
    if !parts.is_null() {
        unit_model(s, o, w, sill, parts);
        drop(parts);
        return;
    }
    let def: *mut Json = definition((*s).lib, o);
    let r: *mut Json = resolve_opening((*s).plan, def, o);
    let mut b: OpeningBuild = OpeningBuild {
        scene: s,
        opening: o,
        style: def,
        r: r,
        wall: w,
        width: num(o, c"width".as_ptr().cast_mut()),
        height: num(o, c"height".as_ptr().cast_mut()),
        base: sill,
        depth: num(w, c"thickness".as_ptr().cast_mut()) * 0.5f64,
        door: is(o, c"kind".as_ptr().cast_mut(), c"door".as_ptr().cast_mut()),
        window: is(
            o,
            c"kind".as_ptr().cast_mut(),
            c"window".as_ptr().cast_mut(),
        ),
        ..zeroed()
    };
    b.exterior = opening_side(
        (*s).lib,
        (*s).plan,
        (*s).faces,
        w,
        o,
        null_mut::<i32>(),
        &raw mut b.outside,
    );
    opening_colors(&raw mut b);
    let e: Elevation = elevation(
        along(w, num(o, c"offset".as_ptr().cast_mut())),
        vec(w),
        b.exterior,
        sill,
    );
    let mut outline: [V; 64] = [zeroed::<V>(); 64];
    let mut inner: [V; 64] = [zeroed::<V>(); 64];
    let mut profile: [V; 13] = [zeroed::<V>(); 13];
    let n: i32 = opening_outline(
        text(def, c"shape".as_ptr().cast_mut()),
        text(r, c"arch".as_ptr().cast_mut()),
        b.width,
        b.height,
        num(r, c"rise".as_ptr().cast_mut()),
        &raw mut outline as *mut V,
    );
    let count0: i32 = bay_profile(o, r, &raw mut profile as *mut V);
    let jamb: f64 = if (b.window as i32) != 0 {
        number(r, c"frameWidth".as_ptr().cast_mut(), 1.5f64)
    } else {
        (if (is(
            r,
            c"family".as_ptr().cast_mut(),
            c"shower".as_ptr().cast_mut(),
        ) as i32)
            != 0
        {
            1.0f64
        } else {
            (if (is(
                r,
                c"family".as_ptr().cast_mut(),
                c"sliding".as_ptr().cast_mut(),
            ) as i32)
                != 0
            {
                1.5f64
            } else {
                0.75f64
            })
        })
    };
    arch_fill(&raw mut b, e, &raw mut outline as *mut V, n);
    surround_opening(
        &raw mut b,
        e,
        &raw mut outline as *mut V,
        n,
        &raw mut inner as *mut V,
        clamp(jamb, 0.01f64, fmin(b.width, b.height) * 0.24f64),
    );
    if count0 != 0 {
        projecting_window(&raw mut b, e, &raw mut profile as *mut V, count0);
    } else if b.door {
        doors(&raw mut b, e, &raw mut inner as *mut V, n);
    } else if (b.window as i32) != 0
        && !is(
            r,
            c"family".as_ptr().cast_mut(),
            c"niche".as_ptr().cast_mut(),
        )
        && !is(
            r,
            c"family".as_ptr().cast_mut(),
            c"pass-through".as_ptr().cast_mut(),
        )
    {
        window_panes(&raw mut b, e, &raw mut inner as *mut V, n);
    }
    shutters(&raw mut b, e);
    coverings(&raw mut b, e);
    drop(r);
}
