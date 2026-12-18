use crate::*;
const BARK: i32 = 0;
const LEAVES: i32 = 1;
const BLOOM: i32 = 2;
const PARTS: i32 = 3;
#[repr(C)]
#[derive(Copy, Clone)]
struct Branch {
    pub p: *mut V3,
    pub n: i32,
    pub cap: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Plant {
    pub part: [Branch; 3],
    pub seed: u32,
    pub spread: f64,
    pub height: f64,
    pub species: *mut Json,
    pub bare: bool,
    pub flowering: bool,
}
/* The original design keys each individual on UTF-16 code units. */

#[no_mangle]
pub unsafe extern "C" fn plant_seed(s: *mut i8) -> u32 {
    let mut stack: [u16; 128] = [0; 128];
    let n: i32 = MultiByteToWideChar(65001u32, 0u32, s, -1i32, null_mut::<u16>(), 0);
    let p: *mut u16 = ((if (n > ((size_of::<[u16; 128]>() / size_of::<u16>()) as i32)) {
        resize(null_mut::<c_void>(), (size_of::<u16>() * (n as usize)))
    } else {
        ((&raw mut stack as *mut u16) as *mut c_void)
    }) as *mut u16);
    wide(p, n, s);
    let mut h: u32 = 2166136261u32;
    {
        let mut i: i32 = 0;
        while i < n - 1 {
            h = (h ^ (*p.offset(i as isize) as u32)) * 16777619u32;
            i += 1;
        }
    }
    if p != (&raw mut stack as *mut u16) {
        free(p as *mut c_void);
    }
    return h;
}

unsafe fn sample(c: *mut Plant, a: f64, b: f64) -> f64 {
    return a + (b - a) * mulberry_next(&raw mut (*c).seed);
}

unsafe fn point3(x: f64, y: f64, z: f64) -> V3 {
    return V3 { x: x, y: y, z: z };
}

unsafe fn rounded3(a: V3) -> V3 {
    return point3(
        (a.x as f32) as f64,
        (a.y as f32) as f64,
        (a.z as f32) as f64,
    );
}

unsafe fn outward(angle: f64, radius: f64, y: f64) -> V3 {
    return point3(cos(angle) * radius, y, sin(angle) * radius);
}

unsafe fn vertical(y: f64) -> V3 {
    return point3(0.0f64, y, 0.0f64);
}

unsafe fn offset3(a: V3, b: V3, k: f64) -> V3 {
    return plus(a, times(b, k));
}

unsafe fn diff3(b: V3, a: V3) -> V3 {
    return offset3(b, a, -1i32 as f64);
}

unsafe fn between(a: V3, b: V3, t: f64) -> V3 {
    return offset3(a, diff3(b, a), t);
}

unsafe fn above(c: *mut Plant, low: f64) -> V3 {
    let y: f64 = sample(c, low, 1.0f64);
    return outward(
        sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64),
        sqrt(fmax(0.0f64, 1.0f64 - y * y)),
        y,
    );
}

unsafe fn face(m: *mut Branch, a: V3, b: V3, d: V3) {
    if (*m).n == (*m).cap {
        (*m).cap = if (*m).cap != 0 { (2 * (*m).cap) } else { 384 };
        (*m).p = (resize(
            (*m).p as *mut c_void,
            (((*m).cap as usize) * size_of::<V3>()),
        ) as *mut V3);
    }
    (*(*m).p.offset({
        let place = &raw mut (*m).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = a;
    (*(*m).p.offset({
        let place = &raw mut (*m).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = b;
    (*(*m).p.offset({
        let place = &raw mut (*m).n;
        let old = *place;
        *place += 1;
        old
    } as isize)) = d;
}

unsafe fn leaf(m: *mut Branch, a: V3, b: V3, d: V3) {
    let n: V3 = normal3(diff3(b, a), diff3(d, a));
    if dot3(n, n) < 1e-12f64 {
        return;
    }
    face(m, a, b, d);
    face(m, a, d, b);
}

unsafe fn sheet(m: *mut Branch, a: V3, b: V3, d: V3, e: V3) {
    leaf(m, a, b, d);
    leaf(m, a, d, e);
}

unsafe fn strip(m: *mut Branch, a: V3, b: V3, side: V3, w0: f64, w1: f64) {
    sheet(
        m,
        offset3(a, side, -w0),
        offset3(a, side, w0),
        offset3(b, side, w1),
        offset3(b, side, -w1),
    );
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Turn {
    pub axis: V3,
    pub w: f64,
}
unsafe fn to_direction(mut d: V3) -> Turn {
    d = normalized(d);
    let w: f64 = 1.0f64 + d.y;
    if w < 2.220446049250313e-16f64 {
        return Turn {
            axis: V3 {
                x: 0.0f64,
                y: 0.0f64,
                z: 1.0f64,
            },
            w: 0.0f64,
        };
    }
    let mag: f64 = sqrt(w * w + d.x * d.x + d.z * d.z);
    return Turn {
        axis: V3 {
            x: d.z / mag,
            y: 0.0f64,
            z: (-d.x) / mag,
        },
        w: w / mag,
    };
}

unsafe fn place(a: V3, q: Turn, center: V3) -> V3 {
    let t: V3 = normal3(q.axis, a);
    return rounded3(plus(
        center,
        offset3(a, normal3(q.axis, offset3(t, a, q.w)), 2.0f64),
    ));
}

unsafe fn ring_point(r: f64, h: f64, k: i32, count0: i32) -> V3 {
    let a: f64 = ((k as f64) / (count0 as f64)) * (2.0f64 * 3.141592653589793f64);
    return rounded3(point3(r * sin(a), h, r * cos(a)));
}

unsafe fn stem(m: *mut Branch, mid: V3, q: Turn, len: f64, r0: f64, r1: f64, seg: i32, caps: bool) {
    let mut top: [V3; 17] = [zeroed::<V3>(); 17];
    let mut bottom: [V3; 17] = [zeroed::<V3>(); 17];
    {
        let mut i: i32 = 0;
        while i <= seg {
            {
                (*(&raw mut top as *mut V3).offset(i as isize)) =
                    place(ring_point(r1, len * 0.5f64, i, seg), q, mid);
                (*(&raw mut bottom as *mut V3).offset(i as isize)) =
                    place(ring_point(r0, (-len) * 0.5f64, i, seg), q, mid);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < seg {
            {
                if r1 > 0.0f64 {
                    face(
                        m,
                        *(&raw mut top as *mut V3).offset(i as isize),
                        *(&raw mut bottom as *mut V3).offset(i as isize),
                        *(&raw mut top as *mut V3).offset((i + 1) as isize),
                    );
                }
                face(
                    m,
                    *(&raw mut bottom as *mut V3).offset(i as isize),
                    *(&raw mut bottom as *mut V3).offset((i + 1) as isize),
                    *(&raw mut top as *mut V3).offset((i + 1) as isize),
                );
            }
            i += 1;
        }
    }
    if caps {
        let a: V3 = place(vertical(((len * 0.5f64) as f32) as f64), q, mid);
        let b: V3 = place(vertical((((-len) * 0.5f64) as f32) as f64), q, mid);
        {
            let mut i: i32 = 0;
            while i < seg {
                face(
                    m,
                    *(&raw mut top as *mut V3).offset(i as isize),
                    *(&raw mut top as *mut V3).offset((i + 1) as isize),
                    a,
                );
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < seg {
                face(
                    m,
                    *(&raw mut bottom as *mut V3).offset((i + 1) as isize),
                    *(&raw mut bottom as *mut V3).offset(i as isize),
                    b,
                );
                i += 1;
            }
        }
    }
}

unsafe fn limb(m: *mut Branch, a: V3, b: V3, r0: f64, r1: f64, seg: i32) {
    let d: V3 = diff3(b, a);
    let len: f64 = sqrt(dot3(d, d));
    if len >= 0.001f64 {
        stem(
            m,
            times(plus(a, b), 0.5f64),
            to_direction(d),
            len,
            fmax(0.05f64, r0),
            fmax(0.05f64, r1),
            seg,
            false,
        );
    }
}

static mut ico20: [V3; 60] = unsafe { [zeroed::<V3>(); 60] };
static mut ico80: [V3; 240] = unsafe { [zeroed::<V3>(); 240] };
unsafe extern "C" fn make_spheres(
    once: *mut _RTL_RUN_ONCE,
    param: *mut c_void,
    ctx: *mut *mut c_void,
) -> i32 {
    once;
    param;
    ctx;
    let t: f64 = (1.0f64 + sqrt(5.0f64)) / 2.0f64;
    let mut p: [V3; 12] = [
        V3 {
            x: -1i32 as f64,
            y: t,
            z: 0.0f64,
        },
        V3 {
            x: 1.0f64,
            y: t,
            z: 0.0f64,
        },
        V3 {
            x: -1i32 as f64,
            y: -t,
            z: 0.0f64,
        },
        V3 {
            x: 1.0f64,
            y: -t,
            z: 0.0f64,
        },
        V3 {
            x: 0.0f64,
            y: -1i32 as f64,
            z: t,
        },
        V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: t,
        },
        V3 {
            x: 0.0f64,
            y: -1i32 as f64,
            z: -t,
        },
        V3 {
            x: 0.0f64,
            y: 1.0f64,
            z: -t,
        },
        V3 {
            x: t,
            y: 0.0f64,
            z: -1i32 as f64,
        },
        V3 {
            x: t,
            y: 0.0f64,
            z: 1.0f64,
        },
        V3 {
            x: -t,
            y: 0.0f64,
            z: -1i32 as f64,
        },
        V3 {
            x: -t,
            y: 0.0f64,
            z: 1.0f64,
        },
    ];
    static mut f: [[u8; 3]; 20] = unsafe {
        [
            [0u8, 11u8, 5u8],
            [0u8, 5u8, 1u8],
            [0u8, 1u8, 7u8],
            [0u8, 7u8, 10u8],
            [0u8, 10u8, 11u8],
            [1u8, 5u8, 9u8],
            [5u8, 11u8, 4u8],
            [11u8, 10u8, 2u8],
            [10u8, 7u8, 6u8],
            [7u8, 1u8, 8u8],
            [3u8, 9u8, 4u8],
            [3u8, 4u8, 2u8],
            [3u8, 2u8, 6u8],
            [3u8, 6u8, 8u8],
            [3u8, 8u8, 9u8],
            [4u8, 9u8, 5u8],
            [2u8, 4u8, 11u8],
            [6u8, 2u8, 10u8],
            [8u8, 6u8, 7u8],
            [9u8, 8u8, 1u8],
        ]
    };
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[[u8; 3]; 20]>() / size_of::<[u8; 3]>()) as i32)) {
            {
                let a: V3 = *(&raw mut p as *mut V3).offset(
                    *((&raw mut f as *mut [u8; 3]).offset(i as isize) as *mut u8).offset(0isize)
                        as isize,
                );
                let b: V3 = *(&raw mut p as *mut V3).offset(
                    *((&raw mut f as *mut [u8; 3]).offset(i as isize) as *mut u8).offset(1isize)
                        as isize,
                );
                let d: V3 = *(&raw mut p as *mut V3).offset(
                    *((&raw mut f as *mut [u8; 3]).offset(i as isize) as *mut u8).offset(2isize)
                        as isize,
                );
                let ab: V3 = plus(a, b);
                let ad: V3 = plus(a, d);
                let bd: V3 = plus(b, d);
                let mut q: [V3; 3] = [b, d, a];
                let mut r: [V3; 12] = [ab, ad, a, ab, bd, ad, b, bd, ab, bd, d, ad];
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[V3; 3]>() / size_of::<V3>()) as i32)) {
                        (*(&raw mut ico20 as *mut V3).offset((3 * i + j) as isize)) =
                            rounded3(normalized(*(&raw mut q as *mut V3).offset(j as isize)));
                        j += 1;
                    }
                }
                {
                    let mut j: i32 = 0;
                    while (j < ((size_of::<[V3; 12]>() / size_of::<V3>()) as i32)) {
                        (*(&raw mut ico80 as *mut V3).offset((12 * i + j) as isize)) =
                            rounded3(normalized(*(&raw mut r as *mut V3).offset(j as isize)));
                        j += 1;
                    }
                }
            }
            i += 1;
        }
    }
    return 1;
}

unsafe fn spindle(m: *mut Branch, center: V3, dir: V3, len: f64, r: f64) {
    let q: Turn = to_direction(dir);
    let mut p: [V3; 3] = [zeroed::<V3>(); 3];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V3; 60]>() / size_of::<V3>()) as i32)) {
            {
                let u: V3 = *(&raw mut ico20 as *mut V3).offset(i as isize);
                (*(&raw mut p as *mut V3).offset((i % 3) as isize)) = place(
                    rounded3(point3(u.x * r, u.y * len * 0.5f64, u.z * r)),
                    q,
                    center,
                );
                if (i % 3) == 2 {
                    face(
                        m,
                        *(&raw mut p as *mut V3).offset(0isize),
                        *(&raw mut p as *mut V3).offset(1isize),
                        *(&raw mut p as *mut V3).offset(2isize),
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn blob(
    c: *mut Plant,
    part: i32,
    center: V3,
    rx: f64,
    ry: f64,
    rz: f64,
    fine: bool,
    rough: f64,
    floor_y: f64,
) {
    let mut p: [f64; 4] = [0.0; 4];
    let mut f: [f64; 3] = [0.0; 3];
    {
        let mut i: i32 = 0;
        while i < 4 {
            (*(&raw mut p as *mut f64).offset(i as isize)) = sample(c, 0.0f64, 6.28f64);
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 3 {
            (*(&raw mut f as *mut f64).offset(i as isize)) = sample(c, 2.2f64, 3.4f64);
            i += 1;
        }
    }
    let mut tri: [V3; 3] = [zeroed::<V3>(); 3];
    let n: i32 = (if (fine as i32) != 0 {
        ((size_of::<[V3; 240]>() / size_of::<V3>()) as i32)
    } else {
        ((size_of::<[V3; 60]>() / size_of::<V3>()) as i32)
    });
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let u: V3 = if (fine as i32) != 0 {
                    (*(&raw mut ico80 as *mut V3).offset(i as isize))
                } else {
                    (*(&raw mut ico20 as *mut V3).offset(i as isize))
                };
                let x: f64 = u.x;
                let y: f64 = u.y;
                let z: f64 = u.z;
                let noise: f64 = sin((*(&raw mut f as *mut f64).offset(0isize)) * x
                    + (*(&raw mut p as *mut f64).offset(0isize)))
                    * sin((*(&raw mut f as *mut f64).offset(1isize)) * y
                        + (*(&raw mut p as *mut f64).offset(1isize)))
                    * sin((*(&raw mut f as *mut f64).offset(2isize)) * z
                        + (*(&raw mut p as *mut f64).offset(2isize)))
                    + 0.45f64
                        * sin(5.1f64 * x + 4.3f64 * z + (*(&raw mut p as *mut f64).offset(3isize)))
                        * cos(4.7f64 * y - (*(&raw mut p as *mut f64).offset(0isize)));
                let k: f64 = 1.0f64 + rough * noise;
                (*(&raw mut tri as *mut V3).offset((i % 3) as isize)) = rounded3(point3(
                    center.x + x * rx * k,
                    fmax(floor_y, center.y + y * ry * k),
                    center.z + z * rz * k,
                ));
                if (i % 3) == 2 {
                    face(
                        (&raw mut (*c).part as *mut Branch).offset(part as isize),
                        *(&raw mut tri as *mut V3).offset(0isize),
                        *(&raw mut tri as *mut V3).offset(1isize),
                        *(&raw mut tri as *mut V3).offset(2isize),
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn blossoms(c: *mut Plant, center: V3, rx: f64, ry: f64, n: i32, size: f64, ymin: f64) {
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let u: V3 = above(c, ymin);
                let p: V3 = plus(
                    center,
                    point3(u.x * rx * 0.97f64, u.y * ry * 0.97f64, u.z * rx * 0.97f64),
                );
                let r: f64 = size * sample(c, 0.75f64, 1.25f64);
                blob(
                    c,
                    BLOOM,
                    p,
                    r,
                    r * 0.85f64,
                    r,
                    false,
                    0.15f64,
                    -(1e+300f64 as f32) as f64,
                );
            }
            i += 1;
        }
    }
}

unsafe fn bare_tree(c: *mut Plant, center: V3, rx: f64, ry: f64, r: f64) {
    let from: V3 = plus(center, vertical((-ry) * 0.55f64));
    let wood: *mut Branch = (&raw mut (*c).part as *mut Branch).offset(BARK as isize);
    {
        let mut i: i32 = 0;
        while i < 24 {
            {
                let a: f64 = (i as f64) * 2.39996f64 + sample(c, -0.3f64, 0.3f64);
                let y: f64 = sample(c, -0.45f64, 0.95f64);
                let radius: f64 = rx * sqrt(fmax(0.0f64, 1.0f64 - y * y));
                let tip: V3 = plus(center, outward(a, radius * 0.95f64, y * ry * 0.95f64));
                let mid: V3 = plus(
                    center,
                    outward(a, radius * 0.45f64, y * ry * 0.35f64 - ry * 0.12f64),
                );
                limb(wood, from, mid, r * 0.3f64, r * 0.15f64, 4);
                limb(wood, mid, tip, r * 0.15f64, fmax(0.15f64, r * 0.04f64), 3);
                {
                    let mut k: i32 = 0;
                    while k < 2 {
                        {
                            let t: V3 = between(mid, tip, sample(c, 0.3f64, 0.75f64));
                            let x: f64 = sample(c, -1i32 as f64, 1.0f64) * rx * 0.2f64;
                            let h: f64 = sample(c, 0.1f64, 1.0f64) * ry * 0.22f64;
                            let off: V3 =
                                point3(x, h, sample(c, -1i32 as f64, 1.0f64) * rx * 0.2f64);
                            limb(wood, t, plus(t, off), fmax(0.12f64, r * 0.06f64), 0.1f64, 3);
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
}

unsafe fn bare_shrub(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let wood: *mut Branch = (&raw mut (*c).part as *mut Branch).offset(BARK as isize);
    {
        let mut i: i32 = 0;
        while i < 16 {
            {
                let a: f64 = (i as f64) * 2.39996f64 + sample(c, -0.3f64, 0.3f64);
                let reach: f64 = sample(c, 0.45f64, 0.95f64) * s * 0.5f64;
                let tip: V3 = outward(a, reach, h * sample(c, 0.55f64, 1.0f64));
                let base: V3 = outward(a, s * 0.04f64, 0.0f64);
                limb(
                    wood,
                    base,
                    tip,
                    fmax(0.3f64, s * 0.012f64),
                    fmax(0.12f64, s * 0.004f64),
                    4,
                );
                let t: V3 = between(base, tip, sample(c, 0.5f64, 0.8f64));
                let x: f64 = sample(c, -1i32 as f64, 1.0f64) * s * 0.12f64;
                let y: f64 = h * sample(c, 0.05f64, 0.2f64);
                let off: V3 = point3(x, y, sample(c, -1i32 as f64, 1.0f64) * s * 0.12f64);
                limb(
                    wood,
                    t,
                    plus(t, off),
                    fmax(0.15f64, s * 0.006f64),
                    0.1f64,
                    3,
                );
            }
            i += 1;
        }
    }
}

unsafe fn broadleaf(c: *mut Plant, form: *mut i8) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let spread: bool = strcmp(form, c"spreading".as_ptr().cast_mut()) == 0;
    let weep: bool = strcmp(form, c"weeping".as_ptr().cast_mut()) == 0;
    let trunk: f64 = h
        * (if (spread as i32) != 0 {
            0.26f64
        } else {
            (if (weep as i32) != 0 {
                0.38f64
            } else {
                (if strcmp(form, c"oval".as_ptr().cast_mut()) == 0 {
                    0.3f64
                } else {
                    0.33f64
                })
            })
        });
    let r: f64 = clamp(h * 0.011f64 + s * 0.012f64, 1.0f64, 16.0f64);
    let ch: f64 = h - trunk;
    let rx: f64 = s / 2.0f64;
    let ry: f64 = ch
        * (if (spread as i32) != 0 {
            0.42f64
        } else {
            0.5f64
        });
    let cy: f64 = trunk
        + ch * (if (spread as i32) != 0 {
            0.45f64
        } else {
            0.5f64
        });
    let center: V3 = vertical(cy);
    let x: f64 = sample(c, -1i32 as f64, 1.0f64);
    let lean: V3 = times(
        point3(x, 0.0f64, sample(c, -1i32 as f64, 1.0f64)),
        r * 0.6f64,
    );
    let wood: *mut Branch = (&raw mut (*c).part as *mut Branch).offset(BARK as isize);
    limb(
        wood,
        vertical(-2i32 as f64),
        plus(lean, center),
        r * 1.15f64,
        r * 0.55f64,
        8,
    );
    let arms: i32 = 4 + (sample(c, 0.0f64, 3.0f64) as i32);
    {
        let mut i: i32 = 0;
        while i < arms {
            {
                let a: f64 = ((i as f64) / (arms as f64)) * 2.0f64 * 3.141592653589793f64
                    + sample(c, -0.3f64, 0.3f64);
                let y: f64 = trunk * sample(c, 0.85f64, 1.15f64);
                let from: V3 = plus(vertical(y), times(lean, y / cy));
                let to: V3 = outward(a, rx * 0.62f64, cy + ry * sample(c, -0.1f64, 0.45f64));
                limb(wood, from, to, r * 0.5f64, r * 0.18f64, 5);
            }
            i += 1;
        }
    }
    if (*c).bare {
        bare_tree(c, center, rx, ry, r);
        return;
    }
    let n: i32 = round(clamp(14.0f64 + s / 60.0f64, 14.0f64, 30.0f64)) as i32;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut u: V3 = zeroed::<V3>();
                if i < 3 {
                    let dx: f64 = sample(c, -0.3f64, 0.3f64);
                    u = normalized(point3(dx, 1.0f64, sample(c, -0.3f64, 0.3f64)));
                } else {
                    let y: f64 = sample(
                        c,
                        if (spread as i32) != 0 {
                            (-0.35f64)
                        } else {
                            (-0.6f64)
                        },
                        1.0f64,
                    );
                    let a: f64 = (i as f64) * 2.39996f64 + sample(c, -0.35f64, 0.35f64);
                    u = outward(a, sqrt(fmax(0.0f64, 1.0f64 - y * y)), y);
                }
                let q: f64 = sample(c, 0.5f64, 0.78f64);
                let p: V3 = plus(center, point3(u.x * rx * q, u.y * ry * q, u.z * rx * q));
                let radius: f64 = fmin(rx, ry * 1.4f64) * sample(c, 0.3f64, 0.42f64);
                blob(
                    c,
                    LEAVES,
                    p,
                    radius,
                    radius
                        * (if (spread as i32) != 0 {
                            0.72f64
                        } else {
                            0.9f64
                        }),
                    radius,
                    true,
                    0.22f64,
                    -(1e+300f64 as f32) as f64,
                );
            }
            i += 1;
        }
    }
    if weep {
        let w: f64 = fmax(1.5f64, rx * 0.035f64);
        {
            let mut i: i32 = 0;
            while i < 120 {
                {
                    let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let out: V3 = outward(a, 1.0f64, 0.0f64);
                    let side: V3 = point3(-out.z, 0.0f64, out.x);
                    let dx: f64 = out.x * rx * sample(c, 0.55f64, 0.9f64);
                    let y: f64 = cy + ry * sample(c, -0.1f64, 0.6f64);
                    let start: V3 = point3(dx, y, out.z * rx * sample(c, 0.55f64, 0.9f64));
                    let hang: f64 = y - h * sample(c, 0.04f64, 0.3f64);
                    let reach: f64 = rx * sample(c, 0.1f64, 0.3f64);
                    let mut prev: V3 = start;
                    {
                        let mut k: i32 = 1;
                        while k <= 4 {
                            {
                                let t: f64 = (k as f64) / 4.0f64;
                                let p: V3 = plus(
                                    offset3(
                                        start,
                                        out,
                                        reach * sin(t * 3.141592653589793f64 * 0.5f64),
                                    ),
                                    vertical((-hang) * t * t * 0.4f64 - hang * t * 0.6f64),
                                );
                                strip(
                                    (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                                    prev,
                                    p,
                                    side,
                                    w * (1.0f64 - 0.6f64 * (t - 0.25f64)),
                                    w * (1.0f64 - 0.6f64 * t),
                                );
                                prev = p;
                            }
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
    if (*c).flowering {
        blossoms(
            c,
            center,
            rx * 0.95f64,
            ry * 1.02f64,
            round(fmin(70.0f64, 30.0f64 + s / 10.0f64)) as i32,
            fmax(1.5f64, s * 0.022f64),
            -0.3f64,
        );
    }
}

unsafe fn conifer(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let clear: f64 = h * (if h > 120.0f64 { 0.06f64 } else { 0.02f64 });
    let r: f64 = clamp(h * 0.012f64, 0.8f64, 10.0f64);
    let m: *mut Branch = (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize);
    limb(
        (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
        vertical(-2i32 as f64),
        vertical(h * 0.92f64),
        r,
        r * 0.25f64,
        7,
    );
    let tiers: i32 = clamp(round(h / 24.0f64), 7.0f64, 16.0f64) as i32;
    let usable: f64 = h - clear;
    let d: f64 = usable / (tiers as f64);
    {
        let mut i: i32 = 0;
        'cycle1: while i < tiers {
            {
                let t: f64 = (i as f64) / (tiers as f64);
                let y: f64 = clear + usable * t;
                let mut radius: f64 = (s / 2.0f64) * pow(1.0f64 - t, 0.95f64);
                if (*c).bare {
                    {
                        let mut k: i32 = 0;
                        while k < 5 {
                            limb(
                                (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
                                vertical(y),
                                outward(
                                    (k as f64) * 1.2566f64 + (i as f64) * 0.7f64,
                                    radius,
                                    y - radius * 0.15f64,
                                ),
                                r * 0.25f64,
                                0.12f64,
                                3,
                            );
                            k += 1;
                        }
                    }
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                radius = fmax(1.0f64, radius * sample(c, 0.9f64, 1.08f64));
                let ht: f64 = d * 2.4f64;
                let ph: f64 = sample(c, 0.0f64, 6.28f64);
                let rot: f64 = sample(c, 0.0f64, 6.28f64);
                let cs: f64 = cos(rot);
                let sn: f64 = sin(rot);
                let mut p: [[V3; 17]; 3] = [[zeroed::<V3>(); 17]; 3];
                {
                    let mut j: i32 = 0;
                    while j <= 2 {
                        {
                            let mut k: i32 = 0;
                            while k <= 16 {
                                {
                                    let mut q: V3 = ring_point(
                                        radius * ((j as f64) * 0.5f64),
                                        ht * 0.5f64 * ((1 - j) as f64),
                                        k,
                                        16,
                                    );
                                    if q.y < ht * 0.5f64 - 1e-06f64 {
                                        let a: f64 = atan2(q.z, q.x);
                                        let rim: bool = q.y < (-ht) * 0.5f64 + 0.001f64;
                                        let noise: f64 = 1.0f64
                                            + (if (rim as i32) != 0 { 0.18f64 } else { 0.08f64 })
                                                * sin(a * 3.0f64 + ph)
                                            + 0.1f64 * sin(a * 8.0f64 - ph);
                                        q.x *= noise
                                            * (if (rim as i32) != 0 { 1.0f64 } else { 1.06f64 });
                                        q.z *= noise
                                            * (if (rim as i32) != 0 { 1.0f64 } else { 1.06f64 });
                                        if rim {
                                            q.y -= fabs(sin(a * 5.0f64 + ph)) * ht * 0.1f64;
                                        }
                                        q = rounded3(q);
                                    }
                                    (*((&raw mut p as *mut [V3; 17]).offset(j as isize)
                                        as *mut V3)
                                        .offset(k as isize)) = rounded3(point3(
                                        cs * q.x + sn * q.z,
                                        y + ht * 0.5f64 + q.y,
                                        (-sn) * q.x + cs * q.z,
                                    ));
                                }
                                k += 1;
                            }
                        }
                        j += 1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < 16 {
                        {
                            let mut j: i32 = 0;
                            while j < 2 {
                                {
                                    if j != 0 {
                                        face(m,  *(((( &raw mut p  as *mut [V3; 17])).offset(j as isize) as *mut V3)).offset(k as isize) ,  *(((( &raw mut p  as *mut [V3; 17])).offset((j + 1) as isize) as *mut V3)).offset(k as isize) ,  *(((( &raw mut p  as *mut [V3; 17])).offset(j as isize) as *mut V3)).offset((k + 1) as isize) );
                                    }
                                    face(
                                        m,
                                        *((&raw mut p as *mut [V3; 17]).offset((j + 1) as isize)
                                            as *mut V3)
                                            .offset(k as isize),
                                        *((&raw mut p as *mut [V3; 17]).offset((j + 1) as isize)
                                            as *mut V3)
                                            .offset((k + 1) as isize),
                                        *((&raw mut p as *mut [V3; 17]).offset(j as isize)
                                            as *mut V3)
                                            .offset((k + 1) as isize),
                                    );
                                }
                                j += 1;
                            }
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    if !(*c).bare {
        stem(
            m,
            vertical(h - d * 0.7f64),
            to_direction(vertical(1.0f64)),
            d * 1.4f64,
            fmax(0.6f64, s * 0.03f64),
            0.0f64,
            6,
            false,
        );
    }
}

unsafe fn pine(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let r: f64 = clamp(h * 0.013f64, 1.0f64, 14.0f64);
    let x: f64 = sample(c, -1i32 as f64, 1.0f64) * r;
    let top: V3 = point3(x, h * 0.9f64, sample(c, -1i32 as f64, 1.0f64) * r);
    limb(
        (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
        vertical(-2i32 as f64),
        top,
        r,
        r * 0.3f64,
        7,
    );
    let tiers: i32 = 5 + (sample(c, 0.0f64, 2.0f64) as i32);
    {
        let mut i: i32 = 0;
        while i < tiers {
            {
                let t: f64 = (i as f64) / ((tiers - 1) as f64);
                let y: f64 = h * (0.42f64 + 0.5f64 * t);
                let reach: f64 = s * 0.5f64 * (1.0f64 - 0.6f64 * t) * sample(c, 0.8f64, 1.05f64);
                let arms: i32 = 3 + (sample(c, 0.0f64, 2.0f64) as i32);
                {
                    let mut k: i32 = 0;
                    while k < arms {
                        {
                            let a: f64 =
                                ((k as f64) / (arms as f64)) * 2.0f64 * 3.141592653589793f64
                                    + sample(c, 0.0f64, 1.5f64);
                            let end: V3 = outward(a, reach, y + sample(c, -0.04f64, 0.06f64) * h);
                            limb(
                                (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
                                vertical(y - h * 0.03f64),
                                end,
                                r * 0.35f64,
                                r * 0.12f64,
                                5,
                            );
                            blob(
                                c,
                                LEAVES,
                                end,
                                reach * 0.42f64,
                                fmax(reach * 0.2f64, h * 0.035f64),
                                reach * 0.42f64,
                                true,
                                0.3f64,
                                -(1e+300f64 as f32) as f64,
                            );
                        }
                        k += 1;
                    }
                }
            }
            i += 1;
        }
    }
    blob(
        c,
        LEAVES,
        vertical(h * 0.95f64),
        s * 0.14f64,
        h * 0.06f64,
        s * 0.14f64,
        true,
        0.3f64,
        -(1e+300f64 as f32) as f64,
    );
}

unsafe fn columnar(c: *mut Plant) {
    let h: f64 = (*c).height;
    let ph: f64 = sample(c, 0.0f64, 6.28f64);
    let mut p: [[V3; 13]; 15] = [[zeroed::<V3>(); 13]; 15];
    {
        let mut i: i32 = 0;
        while i <= 14 {
            {
                let mut j: i32 = 0;
                while j <= 12 {
                    {
                        let t: f64 = (j as f64) / 12.0f64;
                        let r: f64 = (*c).spread
                            * 0.5f64
                            * (0.82f64 + 0.18f64 * sin(3.141592653589793f64 * t * 0.9f64))
                            * sqrt(1.0f64 - t);
                        let q: V3 = ring_point(fmax(0.01f64, r), t * h, i, 14);
                        let len: f64 = hypot(q.x, q.z);
                        let ca: f64 = q.x / len;
                        let sa: f64 = q.z / len;
                        let k: f64 = 1.0f64
                            + 0.1f64 * sin(ca * 3.1f64 + sa * 2.3f64 + q.y / (h * 0.12f64) + ph)
                            + 0.06f64 * sin((q.y / h) * 23.0f64 + ca * 5.0f64);
                        (*((&raw mut p as *mut [V3; 13]).offset(i as isize) as *mut V3)
                            .offset(j as isize)) = rounded3(point3(q.x * k, q.y, q.z * k));
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 14 {
            {
                let mut j: i32 = 0;
                while j < 12 {
                    {
                        face(
                            (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                            *((&raw mut p as *mut [V3; 13]).offset(i as isize) as *mut V3)
                                .offset(j as isize),
                            *((&raw mut p as *mut [V3; 13]).offset((i + 1) as isize) as *mut V3)
                                .offset(j as isize),
                            *((&raw mut p as *mut [V3; 13]).offset(i as isize) as *mut V3)
                                .offset((j + 1) as isize),
                        );
                        face(
                            (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                            *((&raw mut p as *mut [V3; 13]).offset((i + 1) as isize) as *mut V3)
                                .offset((j + 1) as isize),
                            *((&raw mut p as *mut [V3; 13]).offset(i as isize) as *mut V3)
                                .offset((j + 1) as isize),
                            *((&raw mut p as *mut [V3; 13]).offset((i + 1) as isize) as *mut V3)
                                .offset(j as isize),
                        );
                    }
                    j += 1;
                }
            }
            i += 1;
        }
    }
}

/* Palms, ferns and hostas have a center vein where both halves of
each leaf meet. A fan palm instead folds at each radial segment. */

unsafe fn half_leaves(m: *mut Branch, a: V3, b: V3, side: V3, w0: f64, w1: f64, tilt: f64) {
    {
        let mut i: i32 = 1;
        while i >= (-1i32) {
            {
                let e0: V3 = plus(offset3(a, side, (i as f64) * w0), vertical(w0 * tilt));
                let e1: V3 = plus(offset3(b, side, (i as f64) * w1), vertical(w1 * tilt));
                sheet(m, a, b, e1, e0);
            }
            i -= 2;
        }
    }
}

unsafe fn frond_point(base: V3, out: V3, el: f64, len: f64, droop: f64, t: f64) -> V3 {
    return plus(
        offset3(base, out, len * t * cos(el)),
        vertical(len * (t * sin(el) - droop * t * t)),
    );
}

unsafe fn frond(
    c: *mut Plant,
    base: V3,
    az: f64,
    el: f64,
    len: f64,
    width: f64,
    droop: f64,
    fan: bool,
) {
    let out: V3 = outward(az, 1.0f64, 0.0f64);
    let side: V3 = point3(-out.z, 0.0f64, out.x);
    let mut prev: V3 = base;
    let m: *mut Branch = (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize);
    let mut w: f64 = 0.0f64;
    let count0: i32 = if (fan as i32) != 0 { 6 } else { 8 };
    {
        let mut i: i32 = 1;
        while i <= count0 {
            {
                let t: f64 = ((i as f64) / (count0 as f64))
                    * (if (fan as i32) != 0 { 0.42f64 } else { 1.0f64 });
                let p: V3 = frond_point(base, out, el, len, droop, t);
                if fan {
                    sheet(
                        m,
                        offset3(prev, side, -0.6f64),
                        offset3(p, side, -0.6f64),
                        offset3(p, side, 0.6f64),
                        offset3(prev, side, 0.6f64),
                    );
                } else {
                    let next: f64 = width
                        * pow(
                            sin(3.141592653589793f64 * fmin(1.0f64, t * 1.05f64)),
                            0.6f64,
                        );
                    half_leaves(m, prev, p, side, w, next, -0.35f64);
                    w = next;
                }
                prev = p;
            }
            i += 1;
        }
    }
    if !fan {
        return;
    }
    let hub: V3 = prev;
    let fwd: V3 = normalized(diff3(frond_point(base, out, el, len, droop, 0.47f64), hub));
    let r: f64 = len * 0.58f64 * 0.75f64;
    let mut up: V3 = normalized(normal3(side, fwd));
    if up.y < 0.0f64 {
        up = times(up, -1i32 as f64);
    }
    let twist: f64 = sample(c, -0.25f64, 0.25f64);
    {
        let mut k: i32 = 0;
        while k <= 14 {
            {
                let a: f64 = (-3.141592653589793f64) * 0.62f64
                    + ((k as f64) / 14.0f64) * 3.141592653589793f64 * 1.24f64
                    + twist;
                let sn: f64 = sin(a);
                let cs: f64 = cos(a);
                let mut p: V3 = offset3(offset3(hub, side, sn * r), up, cs * r * 0.85f64);
                p = plus(
                    offset3(
                        p,
                        fwd,
                        ((if (k % 2) != 0 { 1 } else { (-1i32) }) as f64) * r * 0.06f64
                            + r * 0.35f64 * (1.0f64 - cs),
                    ),
                    vertical((-r) * 0.35f64 * sn * sn),
                );
                if k != 0 {
                    leaf(m, hub, prev, p);
                }
                prev = p;
            }
            k += 1;
        }
    }
}

unsafe fn palm(c: *mut Plant, fan: bool) {
    let crown: f64 = (*c).spread * 0.5f64;
    let h: f64 = (*c).height;
    let top: f64 = fmax(
        h * 0.25f64,
        h - crown * (if (fan as i32) != 0 { 0.9f64 } else { 0.75f64 }),
    );
    let r: f64 = clamp(h * 0.012f64 + 2.0f64, 2.5f64, 12.0f64);
    let x: f64 = sample(c, -1i32 as f64, 1.0f64);
    let mut lean: V3 = normalized(point3(x, 0.0f64, sample(c, -1i32 as f64, 1.0f64)));
    lean = times(lean, top * sample(c, 0.02f64, 0.07f64));
    let mut prev: V3 = vertical(-2i32 as f64);
    {
        let mut i: i32 = 1;
        while i <= 8 {
            {
                let t: f64 = (i as f64) / 8.0f64;
                let p: V3 = point3(lean.x * t * t, top * t, lean.z * t * t);
                let r0: f64 = r * (1.25f64 - 0.3f64 * (t - 0.125f64));
                let r1: f64 = r * (1.25f64 - 0.3f64 * t);
                limb(
                    (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
                    prev,
                    p,
                    r0 * (if i == 1 { 1.25f64 } else { 1.0f64 }),
                    r1,
                    8,
                );
                prev = p;
            }
            i += 1;
        }
    }
    blob(
        c,
        BARK,
        plus(prev, vertical(r * 0.8f64)),
        r * 1.3f64,
        r * 2.0f64,
        r * 1.3f64,
        true,
        0.12f64,
        -(1e+300f64 as f32) as f64,
    );
    let base: V3 = plus(prev, vertical(r * 1.6f64));
    let n: i32 = if (fan as i32) != 0 { 21 } else { 14 };
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let az: f64 = ((i as f64) / (n as f64)) * 3.141592653589793f64 * 2.0f64
                    + sample(c, -0.2f64, 0.2f64);
                let layer: i32 = i % 3;
                let mut el: f64 = if (fan as i32) != 0 {
                    (if layer == 0 {
                        1.2f64
                    } else {
                        (if layer == 1 { 0.6f64 } else { (-0.05f64) })
                    })
                } else {
                    (if layer == 0 {
                        1.0f64
                    } else {
                        (if layer == 1 { 0.45f64 } else { 0.0f64 })
                    })
                };
                let len: f64 = crown
                    * sample(c, 1.0f64, 1.15f64)
                    * (if layer == 0 { 0.85f64 } else { 1.0f64 });
                el += sample(c, -0.1f64, 0.1f64);
                let droop: f64 = if (fan as i32) != 0 {
                    0.25f64
                } else {
                    sample(c, 0.45f64, 0.7f64)
                };
                frond(
                    c,
                    base,
                    az,
                    el,
                    len,
                    len * (if (fan as i32) != 0 { 0.5f64 } else { 0.11f64 }),
                    droop,
                    fan,
                );
            }
            i += 1;
        }
    }
}

unsafe fn mound(c: *mut Plant) {
    if (*c).bare {
        bare_shrub(c);
        return;
    }
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let rx: f64 = s * 0.5f64;
    let cy: f64 = h * 0.48f64;
    let name: *mut i8 = id((*c).species);
    let dense: bool = strcmp(name, c"boxwood".as_ptr().cast_mut()) == 0;
    {
        let mut i: i32 = 0;
        while (i < (if (dense as i32) != 0 { 12 } else { 9 })) {
            {
                let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = if i == 0 {
                    0.0f64
                } else {
                    (rx * sample(c, 0.25f64, 0.55f64))
                };
                let p: V3 = outward(a, rr, cy + sample(c, -0.1f64, 0.18f64) * h);
                let k: f64 = sample(c, 0.42f64, 0.55f64);
                blob(
                    c,
                    LEAVES,
                    p,
                    rx * k,
                    h * 0.42f64,
                    rx * k,
                    true,
                    if (dense as i32) != 0 { 0.08f64 } else { 0.2f64 },
                    0.5f64,
                );
            }
            i += 1;
        }
    }
    if !(*c).flowering {
        return;
    }
    let center: V3 = vertical(cy);
    if strcmp(name, c"hydrangea".as_ptr().cast_mut()) == 0 {
        blossoms(
            c,
            center,
            rx * 0.95f64,
            h * 0.5f64,
            13,
            fmin(s, h) * 0.12f64,
            -0.1f64,
        );
    } else if strcmp(name, c"knock-out-rose".as_ptr().cast_mut()) == 0 {
        blossoms(
            c,
            center,
            rx * 0.95f64,
            h * 0.5f64,
            24,
            s * 0.045f64,
            -0.2f64,
        );
    } else {
        blossoms(
            c,
            center,
            rx * 0.96f64,
            h * 0.52f64,
            46,
            s * 0.035f64,
            -0.3f64,
        );
    }
}

unsafe fn upright(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let rx: f64 = s / 2.0f64;
    {
        let mut i: i32 = 0;
        while i < 5 {
            {
                let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let top: V3 = outward(a, rx * 0.4f64, h * 0.55f64);
                limb(
                    (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
                    outward(a, 2.0f64, 0.0f64),
                    top,
                    fmax(0.6f64, s * 0.012f64),
                    fmax(0.3f64, s * 0.006f64),
                    5,
                );
            }
            i += 1;
        }
    }
    if (*c).bare {
        bare_shrub(c);
        return;
    }
    {
        let mut i: i32 = 0;
        while i < 22 {
            {
                let t: f64 = if i < 6 {
                    sample(c, 0.12f64, 0.35f64)
                } else {
                    sample(c, 0.3f64, 0.88f64)
                };
                let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = rx * (0.2f64 + 0.6f64 * t) * sample(c, 0.5f64, 1.0f64);
                let r: f64 = fmin(rx * sample(c, 0.3f64, 0.42f64), h * 0.2f64);
                blob(
                    c,
                    LEAVES,
                    outward(a, rr, h * t),
                    r,
                    r * 0.95f64,
                    r,
                    true,
                    0.22f64,
                    -(1e+300f64 as f32) as f64,
                );
            }
            i += 1;
        }
    }
    if (*c).flowering {
        {
            let mut i: i32 = 0;
            while i < 22 {
                {
                    let u: V3 = above(c, 0.15f64);
                    let p: V3 = point3(
                        u.x * rx * 0.82f64,
                        h * 0.58f64 + u.y * h * 0.34f64,
                        u.z * rx * 0.82f64,
                    );
                    spindle(
                        (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                        p,
                        point3(u.x * 0.4f64, 1.0f64, u.z * 0.4f64),
                        fmax(2.0f64, s * 0.12f64),
                        fmax(0.8f64, s * 0.035f64),
                    );
                }
                i += 1;
            }
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Blade {
    pub tip: V3,
    pub dir: V3,
}
unsafe fn blade_point(base: V3, out: V3, len: f64, tilt: f64, arch: f64, t: f64) -> V3 {
    let reach: f64 = len * sin(tilt) * t * (1.0f64 + arch * t);
    return plus(
        offset3(base, out, reach),
        vertical(len * cos(tilt) * t - arch * len * 0.45f64 * t * t * sin(tilt)),
    );
}

unsafe fn blades(
    c: *mut Plant,
    part: i32,
    n: i32,
    s: f64,
    h: f64,
    width: f64,
    lo: f64,
    hi: f64,
    arch: f64,
    spread: f64,
    tips: *mut Blade,
) {
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let out: V3 = outward(
                    sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64),
                    1.0f64,
                    0.0f64,
                );
                let side: V3 = point3(-out.z, 0.0f64, out.x);
                let x: f64 = out.x * s * spread * mulberry_next(&raw mut (*c).seed);
                let base: V3 = point3(
                    x,
                    0.0f64,
                    out.z * s * spread * mulberry_next(&raw mut (*c).seed),
                );
                let mut prev: V3 = base;
                let tilt: f64 = sample(c, lo, hi);
                let len: f64 = h * sample(c, 0.7f64, 1.05f64);
                {
                    let mut k: i32 = 1;
                    while k <= 4 {
                        {
                            let t: f64 = (k as f64) / 4.0f64;
                            let p: V3 = blade_point(base, out, len, tilt, arch, t);
                            strip(
                                (&raw mut (*c).part as *mut Branch).offset(part as isize),
                                prev,
                                p,
                                side,
                                width * (1.25f64 - t),
                                width * (1.0f64 - t),
                            );
                            prev = p;
                        }
                        k += 1;
                    }
                }
                if !tips.is_null() {
                    (*tips.offset(i as isize)) = Blade {
                        tip: prev,
                        dir: normalized(diff3(
                            prev,
                            blade_point(base, out, len, tilt, arch, 0.85f64),
                        )),
                    };
                }
            }
            i += 1;
        }
    }
}

unsafe fn grass(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let fountain: bool = (is(
        (*c).species,
        c"id".as_ptr().cast_mut(),
        c"fountain-grass".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (!is(
            (*c).species,
            c"id".as_ptr().cast_mut(),
            c"feather-reed-grass".as_ptr().cast_mut(),
        ) && s >= h * 0.6f64);
    let n: i32 = round(clamp(60.0f64 * (s / 30.0f64), 50.0f64, 110.0f64)) as i32;
    let w: f64 = fmax(0.3f64, s * 0.014f64);
    if fountain {
        blades(
            c,
            LEAVES,
            n,
            s,
            h * (if ((*c).flowering as i32) != 0 {
                0.8f64
            } else {
                1.0f64
            }),
            w,
            0.35f64,
            1.15f64,
            1.1f64,
            0.1f64,
            null_mut::<Blade>(),
        );
        if !(*c).flowering {
            return;
        }
        let mut stems: [Blade; 20] = [zeroed::<Blade>(); 20];
        blades(
            c,
            BLOOM,
            ((size_of::<[Blade; 20]>() / size_of::<Blade>()) as i32),
            s,
            h,
            w * 0.35f64,
            0.25f64,
            0.9f64,
            0.9f64,
            0.1f64,
            &raw mut stems as *mut Blade,
        );
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[Blade; 20]>() / size_of::<Blade>()) as i32)) {
                {
                    let d: V3 = (*(&raw mut stems as *mut Blade).offset(i as isize)).dir;
                    spindle(
                        (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                        offset3(
                            (*(&raw mut stems as *mut Blade).offset(i as isize)).tip,
                            d,
                            (-s) * 0.05f64,
                        ),
                        d,
                        s * 0.14f64,
                        s * 0.028f64,
                    );
                }
                i += 1;
            }
        }
    } else {
        blades(
            c,
            LEAVES,
            n,
            s,
            h * (if ((*c).flowering as i32) != 0 {
                0.5f64
            } else {
                1.0f64
            }),
            w,
            0.08f64,
            0.5f64,
            0.4f64,
            0.1f64,
            null_mut::<Blade>(),
        );
        if !(*c).flowering {
            return;
        }
        {
            let mut i: i32 = 0;
            while i < 26 {
                {
                    let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let lean: f64 = sample(c, 0.02f64, 0.12f64);
                    let base: V3 = outward(a, s * 0.06f64, 0.0f64);
                    let top: V3 = outward(a, h * lean, h * sample(c, 0.88f64, 1.0f64));
                    limb(
                        (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                        base,
                        top,
                        0.16f64,
                        0.1f64,
                        3,
                    );
                    let d: V3 = normalized(diff3(top, base));
                    spindle(
                        (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                        offset3(top, d, (-h) * 0.09f64),
                        d,
                        h * 0.2f64,
                        fmax(0.35f64, s * 0.022f64),
                    );
                }
                i += 1;
            }
        }
    }
}

unsafe fn hosta(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    {
        let mut i: i32 = 0;
        while i < 18 {
            {
                let az: f64 = (i as f64) * 2.399f64 + sample(c, -0.15f64, 0.15f64);
                let out: V3 = outward(az, 1.0f64, 0.0f64);
                let side: V3 = point3(-out.z, 0.0f64, out.x);
                let len: f64 = s
                    * 0.5f64
                    * (if i < 6 {
                        0.62f64
                    } else {
                        sample(c, 0.85f64, 1.0f64)
                    });
                let rise: f64 = h * (if i < 6 { 0.62f64 } else { 0.42f64 });
                let width: f64 = len * 0.42f64;
                let mut prev: V3 = zeroed::<V3>();
                let mut bottom: V3 = zeroed::<V3>();
                let mut w: f64 = 0.0f64;
                {
                    let mut k: i32 = 0;
                    while k <= 6 {
                        {
                            let t: f64 = 0.25f64 + (0.75f64 * (k as f64)) / 6.0f64;
                            let w1: f64 = width
                                * sin(3.141592653589793f64 * pow((t - 0.25f64) / 0.75f64, 0.75f64));
                            let p: V3 = plus(
                                times(out, len * t),
                                vertical(
                                    rise * sin(3.141592653589793f64 * t * 0.85f64)
                                        * (1.1f64 - 0.35f64 * t),
                                ),
                            );
                            if k != 0 {
                                half_leaves(
                                    (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                                    prev,
                                    p,
                                    side,
                                    w,
                                    w1,
                                    0.3f64,
                                );
                            } else {
                                bottom = p;
                            }
                            prev = p;
                            w = w1;
                        }
                        k += 1;
                    }
                }
                limb(
                    (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                    vertical(0.0f64),
                    bottom,
                    0.35f64,
                    0.3f64,
                    4,
                );
            }
            i += 1;
        }
    }
    if (*c).flowering {
        {
            let mut i: i32 = 0;
            while i < 4 {
                {
                    let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let top: V3 = outward(a, s * 0.12f64, h);
                    limb(
                        (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                        vertical(0.0f64),
                        top,
                        0.25f64,
                        0.18f64,
                        4,
                    );
                    {
                        let mut k: i32 = 0;
                        while k < 5 {
                            blob(
                                c,
                                BLOOM,
                                plus(
                                    top,
                                    outward(
                                        a + (k as f64),
                                        s * 0.015f64,
                                        (-k as f64) * h * 0.07f64,
                                    ),
                                ),
                                s * 0.022f64,
                                h * 0.045f64,
                                s * 0.022f64,
                                false,
                                0.1f64,
                                -(1e+300f64 as f32) as f64,
                            );
                            k += 1;
                        }
                    }
                }
                i += 1;
            }
        }
    }
}

unsafe fn fern(c: *mut Plant) {
    {
        let mut i: i32 = 0;
        while i < 16 {
            {
                let a: f64 = ((i as f64) / 16.0f64) * 3.141592653589793f64 * 2.0f64
                    + sample(c, -0.2f64, 0.2f64);
                let el: f64 = if (i % 3) == 0 {
                    sample(c, 1.2f64, 1.35f64)
                } else {
                    sample(c, 0.95f64, 1.15f64)
                };
                let len: f64 =
                    hypot((*c).height, (*c).spread / 2.0f64) * sample(c, 0.85f64, 1.0f64);
                let droop: f64 = sample(c, 0.45f64, 0.7f64);
                frond(c, vertical(0.0f64), a, el, len, len * 0.1f64, droop, false);
            }
            i += 1;
        }
    }
}

unsafe fn spikes(c: *mut Plant, strappy: bool) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    if strappy {
        blades(
            c,
            LEAVES,
            48,
            s,
            h * 0.85f64,
            fmax(0.4f64, s * 0.035f64),
            0.25f64,
            1.1f64,
            1.0f64,
            0.1f64,
            null_mut::<Blade>(),
        );
    } else {
        blades(
            c,
            LEAVES,
            70,
            s * 0.9f64,
            h * 0.45f64,
            fmax(0.2f64, s * 0.012f64),
            0.2f64,
            1.1f64,
            0.5f64,
            0.18f64,
            null_mut::<Blade>(),
        );
    }
    {
        let mut i: i32 = 0;
        while (i < (if (strappy as i32) != 0 { 11 } else { 40 })) {
            {
                let u: V3 = above(
                    c,
                    if (strappy as i32) != 0 {
                        0.45f64
                    } else {
                        0.3f64
                    },
                );
                if strappy {
                    let top: V3 = point3(
                        u.x * s * 0.3f64,
                        h * sample(c, 0.85f64, 1.0f64),
                        u.z * s * 0.3f64,
                    );
                    limb(
                        (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                        vertical(h * 0.15f64),
                        top,
                        0.18f64,
                        0.14f64,
                        3,
                    );
                    stem(
                        (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                        offset3(top, u, s * 0.04f64),
                        to_direction(times(u, -1i32 as f64)),
                        s * 0.1f64,
                        s * 0.065f64,
                        0.0f64,
                        7,
                        false,
                    );
                } else {
                    let base: V3 = point3(u.x * s * 0.1f64, h * 0.2f64, u.z * s * 0.1f64);
                    let top: V3 = point3(
                        u.x * s * 0.5f64,
                        h * sample(c, 0.82f64, 1.0f64),
                        u.z * s * 0.5f64,
                    );
                    limb(
                        (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                        base,
                        top,
                        0.14f64,
                        0.1f64,
                        3,
                    );
                    let dir: V3 = normalized(diff3(top, base));
                    spindle(
                        (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                        offset3(top, dir, (-h) * 0.05f64),
                        dir,
                        h * 0.16f64,
                        fmax(0.3f64, s * 0.02f64),
                    );
                }
            }
            i += 1;
        }
    }
}

unsafe fn flower_center(m: *mut Branch, top: V3, r: f64) {
    let mut p: [[V3; 9]; 6] = [[zeroed::<V3>(); 9]; 6];
    {
        let mut j: i32 = 0;
        while j <= 5 {
            {
                let mut k: i32 = 0;
                while k <= 8 {
                    {
                        let a: f64 = ((k as f64) / 8.0f64) * 2.0f64 * 3.141592653589793f64;
                        let t: f64 = ((j as f64) / 5.0f64) * 3.141592653589793f64 * 0.5f64;
                        let u: V3 = point3((-r) * cos(a) * sin(t), r * cos(t), r * sin(a) * sin(t));
                        (*((&raw mut p as *mut [V3; 9]).offset(j as isize) as *mut V3)
                            .offset(k as isize)) = rounded3(plus(top, rounded3(u)));
                    }
                    k += 1;
                }
            }
            j += 1;
        }
    }
    {
        let mut j: i32 = 0;
        while j < 5 {
            {
                let mut k: i32 = 0;
                while k < 8 {
                    {
                        if j != 0 {
                            face(
                                m,
                                *((&raw mut p as *mut [V3; 9]).offset(j as isize) as *mut V3)
                                    .offset((k + 1) as isize),
                                *((&raw mut p as *mut [V3; 9]).offset(j as isize) as *mut V3)
                                    .offset(k as isize),
                                *((&raw mut p as *mut [V3; 9]).offset((j + 1) as isize) as *mut V3)
                                    .offset((k + 1) as isize),
                            );
                        }
                        face(
                            m,
                            *((&raw mut p as *mut [V3; 9]).offset(j as isize) as *mut V3)
                                .offset(k as isize),
                            *((&raw mut p as *mut [V3; 9]).offset((j + 1) as isize) as *mut V3)
                                .offset(k as isize),
                            *((&raw mut p as *mut [V3; 9]).offset((j + 1) as isize) as *mut V3)
                                .offset((k + 1) as isize),
                        );
                    }
                    k += 1;
                }
            }
            j += 1;
        }
    }
}

unsafe fn flowers(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    {
        let mut i: i32 = 0;
        while i < 6 {
            {
                let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = s * sample(c, 0.05f64, 0.2f64);
                let p: V3 = outward(a, rr, h * sample(c, 0.15f64, 0.4f64));
                blob(
                    c,
                    LEAVES,
                    p,
                    s * 0.24f64,
                    h * 0.17f64,
                    s * 0.24f64,
                    true,
                    0.22f64,
                    0.3f64,
                );
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 11 {
            {
                let u: V3 = above(c, 0.5f64);
                let top: V3 = point3(
                    u.x * s * 0.42f64,
                    h * sample(c, 0.8f64, 1.0f64),
                    u.z * s * 0.42f64,
                );
                limb(
                    (&raw mut (*c).part as *mut Branch).offset(LEAVES as isize),
                    point3(u.x * s * 0.1f64, h * 0.3f64, u.z * s * 0.1f64),
                    top,
                    0.2f64,
                    0.15f64,
                    4,
                );
                let r: f64 = fmax(1.2f64, s * 0.09f64);
                stem(
                    (&raw mut (*c).part as *mut Branch).offset(BLOOM as isize),
                    plus(top, vertical((-r) * 0.1f64)),
                    to_direction(vertical(1.0f64)),
                    r * 0.25f64,
                    r * 0.55f64,
                    r,
                    12,
                    true,
                );
                flower_center(
                    (&raw mut (*c).part as *mut Branch).offset(BARK as isize),
                    top,
                    r * 0.38f64,
                );
            }
            i += 1;
        }
    }
}

unsafe fn groundcover(c: *mut Plant) {
    let s: f64 = (*c).spread;
    let h: f64 = (*c).height;
    let n: i32 = round(clamp(s / 5.0f64, 6.0f64, 34.0f64)) as i32;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = s * 0.5f64 * sqrt(mulberry_next(&raw mut (*c).seed)) * 0.75f64;
                let r: f64 = s * sample(c, 0.12f64, 0.2f64);
                blob(
                    c,
                    LEAVES,
                    outward(a, rr, h * 0.45f64),
                    r,
                    h * 0.55f64,
                    r,
                    true,
                    0.35f64,
                    0.2f64,
                );
            }
            i += 1;
        }
    }
    if (*c).flowering {
        {
            let mut i: i32 = 0;
            while i < n * 6 {
                {
                    let a: f64 = sample(c, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let rr: f64 = s * 0.5f64 * sqrt(mulberry_next(&raw mut (*c).seed)) * 0.85f64;
                    let r: f64 = fmax(0.6f64, s * 0.032f64);
                    let p: V3 = outward(a, rr, h * sample(c, 0.75f64, 0.95f64));
                    blob(
                        c,
                        BLOOM,
                        p,
                        r,
                        r * 0.6f64,
                        r,
                        false,
                        0.1f64,
                        -(1e+300f64 as f32) as f64,
                    );
                }
                i += 1;
            }
        }
    }
}

unsafe fn woody(sp: *mut Json) -> bool {
    return (is(
        sp,
        c"type".as_ptr().cast_mut(),
        c"deciduous-tree".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            sp,
            c"type".as_ptr().cast_mut(),
            c"shrub".as_ptr().cast_mut(),
        ) as i32)
            != 0;
}

unsafe fn grow(
    c: *mut Plant,
    sp: *mut Json,
    width: f64,
    depth: f64,
    height: f64,
    seed: u32,
    bare: bool,
    bloom: bool,
) {
    static mut init: _RTL_RUN_ONCE = unsafe { zeroed::<_RTL_RUN_ONCE>() };
    InitOnceExecuteOnce(
        &raw mut init,
        make_spheres as *mut c_void,
        null_mut::<c_void>(),
        null_mut::<*mut c_void>(),
    );
    (*c).species = sp;
    (*c).seed = if seed != 0 { seed } else { 2654435769u32 };
    (*c).spread = fmax(2.0f64, fmax(width, depth));
    (*c).height = fmax(2.0f64, height);
    (*c).bare = bare;
    (*c).flowering = (*text(sp, c"flower".as_ptr().cast_mut()) as i32) != 0;
    let form: *mut i8 = text(sp, c"form".as_ptr().cast_mut());
    if strcmp(form, c"conical".as_ptr().cast_mut()) == 0 {
        conifer(c);
    } else if strcmp(form, c"pine".as_ptr().cast_mut()) == 0 {
        pine(c);
    } else if strcmp(form, c"columnar".as_ptr().cast_mut()) == 0 {
        columnar(c);
    } else if strcmp(form, c"palm-fan".as_ptr().cast_mut()) == 0
        || strcmp(form, c"palm-feather".as_ptr().cast_mut()) == 0
    {
        palm(c, strcmp(form, c"palm-fan".as_ptr().cast_mut()) == 0);
    } else if strcmp(form, c"mound".as_ptr().cast_mut()) == 0 {
        mound(c);
    } else if strcmp(form, c"upright-shrub".as_ptr().cast_mut()) == 0 {
        upright(c);
    } else if strcmp(form, c"grass".as_ptr().cast_mut()) == 0 {
        grass(c);
    } else if strcmp(form, c"hosta".as_ptr().cast_mut()) == 0 {
        hosta(c);
    } else if strcmp(form, c"fern".as_ptr().cast_mut()) == 0 {
        fern(c);
    } else if strcmp(form, c"spiky".as_ptr().cast_mut()) == 0
        || strcmp(form, c"strappy".as_ptr().cast_mut()) == 0
    {
        spikes(c, strcmp(form, c"strappy".as_ptr().cast_mut()) == 0);
    } else if strcmp(form, c"clump-flower".as_ptr().cast_mut()) == 0 {
        flowers(c);
    } else if strcmp(form, c"mat".as_ptr().cast_mut()) == 0 {
        groundcover(c);
    } else {
        broadleaf(c, form);
    }
    if !bloom || (bare as i32) != 0 {
        (*(&raw mut (*c).part as *mut Branch).offset(BLOOM as isize)).n = 0;
    }
    let tree: bool = (is(
        sp,
        c"type".as_ptr().cast_mut(),
        c"deciduous-tree".as_ptr().cast_mut(),
    ) as i32)
        != 0
        || (is(
            sp,
            c"type".as_ptr().cast_mut(),
            c"evergreen-tree".as_ptr().cast_mut(),
        ) as i32)
            != 0
        || (is(sp, c"type".as_ptr().cast_mut(), c"palm".as_ptr().cast_mut()) as i32) != 0;
    let mut x0: f64 = f64::INFINITY;
    let mut z0: f64 = f64::INFINITY;
    let mut x1: f64 = -(1e+300f64 as f32) as f64;
    let mut z1: f64 = -(1e+300f64 as f32) as f64;
    let mut y0: f64 = f64::INFINITY;
    {
        let mut j: i32 = 0;
        'cycle1: while j < PARTS {
            {
                if (*(&raw mut (*c).part as *mut Branch).offset(LEAVES as isize)).n != 0
                    && j != LEAVES
                {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                {
                    let mut i: i32 = 0;
                    while (i < (*(&raw mut (*c).part as *mut Branch).offset(j as isize)).n) {
                        {
                            let q: V3 = *(*(&raw mut (*c).part as *mut Branch).offset(j as isize))
                                .p
                                .offset(i as isize);
                            x0 = fmin(x0, q.x);
                            x1 = fmax(x1, q.x);
                            z0 = fmin(z0, q.z);
                            z1 = fmax(z1, q.z);
                            y0 = fmin(y0, q.y);
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    let dx: f64 = (x0 + x1) * 0.5f64;
    let dz: f64 = (z0 + z1) * 0.5f64;
    let base: f64 = if (tree as i32) != 0 {
        fmax(1.0f64, y0)
    } else {
        0.0f64
    };
    let mut ex: f64 = 0.001f64;
    let mut ez: f64 = 0.001f64;
    let mut ey: f64 = 0.001f64;
    {
        let mut j: i32 = 0;
        while j < PARTS {
            {
                let mut i: i32 = 0;
                while (i < (*(&raw mut (*c).part as *mut Branch).offset(j as isize)).n) {
                    {
                        let q: *mut V3 = (*(&raw mut (*c).part as *mut Branch).offset(j as isize))
                            .p
                            .offset(i as isize);
                        let k: f64 = if base > 0.0f64 {
                            clamp((*q).y / base, 0.0f64, 1.0f64)
                        } else {
                            1.0f64
                        };
                        (*q).x -= dx * k;
                        (*q).z -= dz * k;
                        ex = fmax(ex, fabs((*q).x));
                        ez = fmax(ez, fabs((*q).z));
                        ey = fmax(ey, (*q).y);
                    }
                    i += 1;
                }
            }
            j += 1;
        }
    }
    let sx: f64 = (fmax(0.001f64, width) * 0.5f64) / ex;
    let sz: f64 = (fmax(0.001f64, depth) * 0.5f64) / ez;
    let sy: f64 = fmax(0.001f64, height) / ey;
    {
        let mut j: i32 = 0;
        while j < PARTS {
            {
                let mut i: i32 = 0;
                while (i < (*(&raw mut (*c).part as *mut Branch).offset(j as isize)).n) {
                    {
                        let q: *mut V3 = (*(&raw mut (*c).part as *mut Branch).offset(j as isize))
                            .p
                            .offset(i as isize);
                        (*q) = rounded3(point3((*q).x * sx, (*q).y * sy, (*q).z * sz));
                    }
                    i += 1;
                }
            }
            j += 1;
        }
    }
}

unsafe fn plant_blooms(p: *mut Json, sp: *mut Json) -> bool {
    let season: *mut i8 = text(p, c"plantSeason".as_ptr().cast_mut());
    if (*season) == 0 || strcmp(season, c"growing".as_ptr().cast_mut()) == 0 {
        return true;
    }
    let blooms: *mut Json = get(sp, c"blooms".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        while i < count(blooms) {
            {
                let b: *mut i8 = str(at(blooms, i));
                if (*b as i32) != 0
                    && (*b.offset(0isize) as i32) + (97 - 65) == (*season as i32)
                    && strcmp(b.offset(1isize), season.offset(1isize)) == 0
                {
                    return true;
                }
            }
            i += 1;
        }
    }
    return false;
}

const PIXELS: i32 = 256;
const SHADES: i32 = 6;
#[repr(C)]
#[derive(Copy, Clone)]
struct Pixel {
    pub z: f32,
    pub ink: i32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Patch {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
    pub ink: u16,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct Vertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PlantKey {
    pub name: [i8; 64],
    pub seed: u32,
    pub width: f64,
    pub depth: f64,
    pub height: f64,
    pub image: bool,
    pub bare: bool,
    pub bloom: bool,
}
#[repr(C)]
#[derive(Copy, Clone)]
struct PlantMesh {
    pub key: PlantKey,
    pub refs: i32,
    pub bytes: usize,
    pub points: *mut Vertex,
    pub patch: *mut Patch,
    pub pixels: i32,
    pub patches: i32,
    pub n: [i32; 3],
}
unsafe fn draw_patch(grid: *mut Pixel, rows: i32, h: f64, part: i32, a: V3, b: V3, d: V3) {
    let mut normal: V3 = normalized(normal3(diff3(b, a), diff3(d, a)));
    if normal.z < 0.0f64 {
        normal = times(normal, -1i32 as f64);
    }
    let light: f64 = dot3(
        normal,
        normalized(point3(-60i32 as f64, 160.0f64, 140.0f64)),
    );
    let ink: i32 = 1
        + SHADES * part
        + (round(
            clamp(
                0.2f64 + 0.15f64 * normal.y + 0.65f64 * light,
                0.0f64,
                1.0f64,
            ) * ((SHADES - 1) as f64),
        ) as i32);
    let pa: V = v(
        (0.5f64 + a.x * 0.01f64) * (PIXELS as f64),
        (a.y / h) * (rows as f64),
    );
    let pb: V = v(
        (0.5f64 + b.x * 0.01f64) * (PIXELS as f64),
        (b.y / h) * (rows as f64),
    );
    let pd: V = v(
        (0.5f64 + d.x * 0.01f64) * (PIXELS as f64),
        (d.y / h) * (rows as f64),
    );
    let u: V = sub(pb, pa);
    let v0: V = sub(pd, pa);
    let det: f64 = cross(u, v0);
    if fabs(det) < 1e-08f64 {
        return;
    }
    let left: i32 = clamp(floor(fmin(pa.x, fmin(pb.x, pd.x))), 0.0f64, PIXELS as f64) as i32;
    let right: i32 = clamp(ceil(fmax(pa.x, fmax(pb.x, pd.x))), 0.0f64, PIXELS as f64) as i32;
    let low: i32 = clamp(floor(fmin(pa.y, fmin(pb.y, pd.y))), 0.0f64, rows as f64) as i32;
    let high: i32 = clamp(ceil(fmax(pa.y, fmax(pb.y, pd.y))), 0.0f64, rows as f64) as i32;
    {
        let mut y: i32 = low;
        while y < high {
            {
                let mut x: i32 = left;
                'cycle2: while x < right {
                    {
                        let v1: V = sub(v((x as f64) + 0.5f64, (y as f64) + 0.5f64), pa);
                        let xb: f64 = cross(v1, v0) / det;
                        let xd: f64 = cross(u, v1) / det;
                        if xb < 0.0f64 || xd < 0.0f64 || xb + xd > 1.0f64 {
                            {
                                x += 1;
                                continue 'cycle2;
                            }
                        }
                        let z: f32 = (a.z + xb * (b.z - a.z) + xd * (d.z - a.z)) as f32;
                        let g: *mut Pixel = grid.offset(x as isize).offset((PIXELS * y) as isize);
                        if (*g).ink == 0 || z > (*g).z {
                            (*g) = Pixel { z: z, ink: ink };
                        }
                    }
                    x += 1;
                }
            }
            y += 1;
        }
    }
}

unsafe fn picture(m: *mut PlantMesh, c: *mut Plant) {
    let rows: i32 = {
        let value = clamp(
            round((PIXELS as f64) * (*m).key.height * 0.01f64),
            64.0f64,
            1024.0f64,
        ) as i32;
        (*m).pixels = value;
        value
    };
    let grid: *mut Pixel =
        (calloc((rows as usize) * (PIXELS as usize), size_of::<Pixel>()) as *mut Pixel);
    if grid.is_null() {
        return;
    }
    {
        let mut j: i32 = 0;
        while j < PARTS {
            {
                let p: *mut V3 = (*(&raw mut (*c).part as *mut Branch).offset(j as isize)).p;
                {
                    let mut i: i32 = 0;
                    while (i < (*(&raw mut (*c).part as *mut Branch).offset(j as isize)).n) {
                        draw_patch(
                            grid,
                            rows,
                            (*m).key.height,
                            j,
                            *p.offset(i as isize),
                            *p.offset((i + 1) as isize),
                            *p.offset((i + 2) as isize),
                        );
                        i += 3;
                    }
                }
            }
            j += 1;
        }
    }
    let mut cap: i32 = 0;
    {
        let mut y: i32 = 0;
        while y < rows {
            {
                let mut x: i32 = 0;
                'cycle4: while x < PIXELS {
                    let ink: i32 = (*grid.offset((y * PIXELS + x) as isize)).ink;
                    if ink == 0 {
                        x += 1;
                        {
                            continue 'cycle4;
                        }
                    }
                    let mut to: i32 = x + 1;
                    while (to < PIXELS && (*grid.offset((y * PIXELS + to) as isize)).ink == ink) {
                        to += 1;
                    }
                    let mut end: i32 = y + 1;
                    'cycle6: while end < rows {
                        let mut j: i32 = x;
                        while (j < to && (*grid.offset((end * PIXELS + j) as isize)).ink == ink) {
                            j += 1;
                        }
                        if j != to {
                            break 'cycle6;
                        }
                        {
                            j = x;
                            while j < to {
                                (*grid.offset((end * PIXELS + j) as isize)).ink = 0;
                                j += 1;
                            }
                        }
                        end += 1;
                    }
                    if (*m).patches == cap {
                        cap = if cap != 0 { (cap * 2) } else { 512 };
                        (*m).patch = (resize(
                            (*m).patch as *mut c_void,
                            (size_of::<Patch>() * (cap as usize)),
                        ) as *mut Patch);
                    }
                    (*(*m).patch.offset({
                        let place = &raw mut (*m).patches;
                        let old = *place;
                        *place += 1;
                        old
                    } as isize)) = Patch {
                        left: x as u16,
                        top: y as u16,
                        right: to as u16,
                        bottom: end as u16,
                        ink: (ink - 1) as u16,
                    };
                    x = to;
                }
            }
            y += 1;
        }
    }
    free(grid as *mut c_void);
    if (*m).patches != 0 {
        let bytes: usize = (size_of::<Patch>() * ((*m).patches as usize));
        (*m).patch = resize((*m).patch as *mut c_void, bytes) as *mut Patch;
        (*m).bytes += bytes;
    }
}

unsafe fn release_mesh(m: *mut PlantMesh) {
    if !m.is_null() && _InterlockedDecrement(&raw mut (*m).refs) == 0 {
        free((*m).points as *mut c_void);
        free((*m).patch as *mut c_void);
        free(m as *mut c_void);
    }
}

unsafe fn build_mesh(key: PlantKey, sp: *mut Json) -> *mut PlantMesh {
    let m: *mut PlantMesh =
        (resize(null_mut::<c_void>(), size_of::<PlantMesh>()) as *mut PlantMesh);
    (*m) = PlantMesh {
        key: key,
        refs: 1,
        bytes: size_of::<PlantMesh>(),
        ..zeroed()
    };
    let mut c: Plant = zeroed::<Plant>();
    grow(
        &raw mut c, sp, key.width, key.depth, key.height, key.seed, key.bare, key.bloom,
    );
    if key.image {
        picture(m, &raw mut c);
    } else {
        let mut n: i32 = 0;
        {
            let mut i: i32 = 0;
            while i < PARTS {
                {
                    (*(&raw mut (*m).n as *mut i32).offset(i as isize)) =
                        (*(&raw mut c.part as *mut Branch).offset(i as isize)).n;
                    n += *(&raw mut (*m).n as *mut i32).offset(i as isize);
                }
                i += 1;
            }
        }
        (*m).bytes += ((n as usize) * size_of::<Vertex>());
        (*m).points =
            (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Vertex>())) as *mut Vertex);
        let mut k: i32 = 0;
        {
            let mut j: i32 = 0;
            while j < PARTS {
                {
                    let mut i: i32 = 0;
                    while (i < (*(&raw mut c.part as *mut Branch).offset(j as isize)).n) {
                        {
                            let p: V3 = *(*(&raw mut c.part as *mut Branch).offset(j as isize))
                                .p
                                .offset(i as isize);
                            (*(*m).points.offset({
                                let place = &raw mut k;
                                let old = *place;
                                *place += 1;
                                old
                            } as isize)) = Vertex {
                                x: p.x as f32,
                                y: p.y as f32,
                                z: p.z as f32,
                            };
                        }
                        i += 1;
                    }
                }
                j += 1;
            }
        }
    }
    {
        let mut j: i32 = 0;
        while j < PARTS {
            free((*(&raw mut c.part as *mut Branch).offset(j as isize)).p as *mut c_void);
            j += 1;
        }
    }
    return m;
}

unsafe fn key_equal(a: *mut PlantKey, b: *mut PlantKey) -> bool {
    return (*a).seed == (*b).seed
        && (*a).width == (*b).width
        && (*a).depth == (*b).depth
        && (*a).height == (*b).height
        && ((*a).image as i32) == ((*b).image as i32)
        && ((*a).bare as i32) == ((*b).bare as i32)
        && ((*a).bloom as i32) == ((*b).bloom as i32)
        && strcmp(&raw mut (*a).name as *mut i8, &raw mut (*b).name as *mut i8) == 0;
}

const MESH_LIMIT: i32 = 25165824;
static mut mesh_lock: _RTL_SRWLOCK = unsafe { zeroed::<_RTL_SRWLOCK>() };
static mut saved: [*mut PlantMesh; 256] = unsafe { [null_mut::<PlantMesh>(); 256] };
static mut used_meshes: i32 = unsafe { 0 };
static mut mesh_bytes: usize = unsafe { 0 };
#[no_mangle]
pub unsafe extern "C" fn clear_plant_models() {
    AcquireSRWLockExclusive(&raw mut mesh_lock);
    while used_meshes != 0 {
        release_mesh(*(&raw mut saved as *mut *mut PlantMesh).offset({
            let place = &raw mut used_meshes;
            *place -= 1;
            *place
        } as isize));
    }
    mesh_bytes = 0usize;
    ReleaseSRWLockExclusive(&raw mut mesh_lock);
}

unsafe fn plant_mesh(mut key: PlantKey, sp: *mut Json) -> *mut PlantMesh {
    let mut m: *mut PlantMesh = null_mut::<PlantMesh>();
    if strlen(id(sp)) >= size_of::<[i8; 64]>() {
        return build_mesh(key, sp);
    }
    strcpy_s(&raw mut key.name as *mut i8, size_of::<[i8; 64]>(), id(sp));
    'cycle1: loop {
        AcquireSRWLockExclusive(&raw mut mesh_lock);
        {
            let mut i: i32 = used_meshes - 1;
            while i >= 0 {
                {
                    let hit: *mut PlantMesh =
                        *(&raw mut saved as *mut *mut PlantMesh).offset(i as isize);
                    if key_equal(&raw mut key, &raw mut (*hit).key) {
                        memmove(
                            (&raw mut saved as *mut *mut PlantMesh).offset(i as isize)
                                as *mut c_void,
                            (&raw mut saved as *mut *mut PlantMesh)
                                .offset(i as isize)
                                .offset(1isize) as *mut c_void,
                            (((used_meshes - i - 1) as usize) * size_of::<*mut PlantMesh>()),
                        );
                        (*(&raw mut saved as *mut *mut PlantMesh)
                            .offset((used_meshes - 1) as isize)) = hit;
                        _InterlockedIncrement(&raw mut (*hit).refs);
                        ReleaseSRWLockExclusive(&raw mut mesh_lock);
                        release_mesh(m);
                        return hit;
                    }
                }
                i -= 1;
            }
        }
        if !m.is_null() {
            break 'cycle1;
        }
        ReleaseSRWLockExclusive(&raw mut mesh_lock);
        m = build_mesh(key, sp);
        if (*m).bytes > (MESH_LIMIT as usize) || ((key.image as i32) != 0 && (*m).patches == 0) {
            return m;
        }
    }
    while (used_meshes > 0
        && (used_meshes
            == ((size_of::<[*mut PlantMesh; 256]>() / size_of::<*mut PlantMesh>()) as i32)
            || mesh_bytes + (*m).bytes > (MESH_LIMIT as usize)))
    {
        mesh_bytes -= (*(*(&raw mut saved as *mut *mut PlantMesh).offset(0isize))).bytes;
        release_mesh(*(&raw mut saved as *mut *mut PlantMesh).offset(0isize));
        memmove(
            (&raw mut saved as *mut *mut PlantMesh) as *mut c_void,
            (&raw mut saved as *mut *mut PlantMesh).offset(1isize) as *mut c_void,
            (({
                let place = &raw mut used_meshes;
                *place -= 1;
                *place
            } as usize)
                * size_of::<*mut PlantMesh>()),
        );
    }
    (*(&raw mut saved as *mut *mut PlantMesh).offset({
        let place = &raw mut used_meshes;
        let old = *place;
        *place += 1;
        old
    } as isize)) = m;
    mesh_bytes += (*m).bytes;
    _InterlockedIncrement(&raw mut (*m).refs);
    ReleaseSRWLockExclusive(&raw mut mesh_lock);
    return m;
}

unsafe fn show_picture(
    s: *mut Scene,
    o: *mut Json,
    base: f64,
    m: *mut PlantMesh,
    colors: *mut u32,
) {
    let width: f64 = fmax(
        num(o, c"width".as_ptr().cast_mut()),
        num(o, c"depth".as_ptr().cast_mut()),
    );
    let height: f64 = num(o, c"height".as_ptr().cast_mut());
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let center: V = xy(o);
    let mut r: f64 = num(o, c"rotation".as_ptr().cast_mut());
    if option(props, c"facesCamera".as_ptr().cast_mut(), true) {
        (*s).turning_plants = true;
        let d: V = sub((*s).camera, center);
        if ((*s).camera_known as i32) != 0 && length(d) > 1e-05f64 {
            r = atan2(-d.x, d.y);
        }
    }
    let reverse: bool = (flag(props, c"reverse".as_ptr().cast_mut()) as i32)
        != (flag(o, c"mirrored".as_ptr().cast_mut()) as i32);
    let axis: V = rotate(
        v(
            (if (reverse as i32) != 0 {
                (-width)
            } else {
                width
            }) / (PIXELS as f64),
            0.0f64,
        ),
        r,
    );
    let mut tint: [u32; 18] = [0; 18];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[u32; 18]>() / size_of::<u32>()) as i32)) {
            {
                let shade: u32 = (145 + 22 * (i % SHADES)) as u32;
                (*(&raw mut tint as *mut u32).offset(i as isize)) =
                    rgb_times(*colors.offset((i / SHADES) as isize), shade * 65793u32);
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < (*m).patches {
            {
                let p: Patch = *(*m).patch.offset(i as isize);
                let a: V = add(
                    center,
                    mul(axis, ((p.left as i32) as f64) - (PIXELS as f64) * 0.5f64),
                );
                let b: V = add(
                    center,
                    mul(axis, ((p.right as i32) as f64) - (PIXELS as f64) * 0.5f64),
                );
                let lo: f64 = base + (height * ((p.top as i32) as f64)) / ((*m).pixels as f64);
                let hi: f64 = base + (height * ((p.bottom as i32) as f64)) / ((*m).pixels as f64);
                model_quad(
                    s,
                    point3(a.x, lo, a.y),
                    point3(b.x, lo, b.y),
                    point3(b.x, hi, b.y),
                    point3(a.x, hi, a.y),
                    *(&raw mut tint as *mut u32).offset(p.ink as isize),
                );
            }
            i += 1;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn plant_model(s: *mut Scene, o: *mut Json, def: *mut Json, base: f64) {
    let sp: *mut Json = get(def, c"plant".as_ptr().cast_mut());
    let props: *mut Json = get(o, c"props".as_ptr().cast_mut());
    let w: f64 = num(o, c"width".as_ptr().cast_mut());
    let d: f64 = num(o, c"depth".as_ptr().cast_mut());
    let h: f64 = num(o, c"height".as_ptr().cast_mut());
    if w <= 0.0f64 || d <= 0.0f64 || h <= 0.0f64 {
        return;
    }
    let winter: bool = is(
        (*s).plan,
        c"plantSeason".as_ptr().cast_mut(),
        c"winter".as_ptr().cast_mut(),
    );
    let deciduous: bool = !flag(sp, c"evergreen".as_ptr().cast_mut());
    let bare: bool = (winter as i32) != 0 && (deciduous as i32) != 0 && (woody(sp) as i32) != 0;
    let fall: bool = (deciduous as i32) != 0
        && !bare
        && ((winter as i32) != 0
            || (is(
                (*s).plan,
                c"plantSeason".as_ptr().cast_mut(),
                c"fall".as_ptr().cast_mut(),
            ) as i32)
                != 0);
    let mut key: PlantKey = PlantKey {
        seed: plant_seed(id(o)),
        width: w,
        depth: d,
        height: h,
        image: is(
            props,
            c"render".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ),
        bare: bare,
        bloom: plant_blooms((*s).plan, sp),
        ..zeroed()
    };
    if key.image {
        key.seed = 40503u32 + (key.seed % 3u32) * 7919u32;
        key.width = {
            let value = 100.0f64;
            key.depth = value;
            value
        };
        key.height = 100.0f64
            * clamp(
                round((h / fmax(1.0f64, fmax(w, d))) * 8.0f64) / 8.0f64,
                0.15f64,
                6.0f64,
            );
    }
    let m: *mut PlantMesh = plant_mesh(key, sp);
    let mut slots: [*mut i8; 3] = [
        c"trunk".as_ptr().cast_mut(),
        if (fall as i32) != 0 {
            c"fall".as_ptr().cast_mut()
        } else {
            c"foliage".as_ptr().cast_mut()
        },
        c"flowers".as_ptr().cast_mut(),
    ];
    if key.image {
        let mut colors: [u32; 3] = [0; 3];
        {
            let mut i: i32 = 0;
            while i < PARTS {
                (*(&raw mut colors as *mut u32).offset(i as isize)) = plan_color(
                    (*s).lib,
                    (*s).plan,
                    text(
                        get(def, c"slots".as_ptr().cast_mut()),
                        *(&raw mut slots as *mut *mut i8).offset(i as isize),
                    ),
                    13153436u32,
                );
                i += 1;
            }
        }
        show_picture(s, o, base, m, &raw mut colors as *mut u32);
    } else {
        let center: V = xy(o);
        let mut axis: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
        let side: V = perp(axis);
        if flag(o, c"mirrored".as_ptr().cast_mut()) {
            axis = mul(axis, -1i32 as f64);
        }
        let mut p: *mut Vertex = (*m).points;
        {
            let mut j: i32 = 0;
            'cycle2: while j < PARTS {
                {
                    if (*(&raw mut (*m).n as *mut i32).offset(j as isize)) == 0 {
                        {
                            j += 1;
                            continue 'cycle2;
                        }
                    }
                    let rgb: u32 = surface_finish(
                        s,
                        o,
                        *(&raw mut slots as *mut *mut i8).offset(j as isize),
                        text(
                            get(def, c"slots".as_ptr().cast_mut()),
                            *(&raw mut slots as *mut *mut i8).offset(j as isize),
                        ),
                        13153436u32,
                    );
                    {
                        let mut i: i32 = 0;
                        while (i < (*(&raw mut (*m).n as *mut i32).offset(j as isize))) {
                            {
                                let mut tri: [V3; 3] = [zeroed::<V3>(); 3];
                                {
                                    let mut k: i32 = 0;
                                    while k < 3 {
                                        {
                                            let t: V = add(
                                                center,
                                                add(
                                                    mul(axis, (*p.offset(k as isize)).x as f64),
                                                    mul(side, (*p.offset(k as isize)).z as f64),
                                                ),
                                            );
                                            (*(&raw mut tri as *mut V3).offset(k as isize)) =
                                                point3(
                                                    t.x,
                                                    base + ((*p.offset(k as isize)).y as f64),
                                                    t.y,
                                                );
                                        }
                                        k += 1;
                                    }
                                }
                                transmute::<
                                    *mut c_void,
                                    unsafe extern "C" fn(*mut c_void, V3, V3, V3, u32),
                                >((*s).triangle)(
                                    (*s).user,
                                    *(&raw mut tri as *mut V3).offset(0isize),
                                    *(&raw mut tri as *mut V3).offset(1isize),
                                    *(&raw mut tri as *mut V3).offset(2isize),
                                    rgb,
                                );
                            }
                            {
                                i += 3;
                                {
                                    let place = &raw mut p;
                                    *place = (*place).offset(3isize);
                                    *place
                                }
                            };
                        }
                    }
                }
                j += 1;
            }
        }
    }
    release_mesh(m);
}
