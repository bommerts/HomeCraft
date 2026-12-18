use crate::*;
const BARK: i32 = 0;
const LEAVES: i32 = 1;
const BLOOM: i32 = 2;
const PARTS: i32 = 3;
use std::{
    collections::VecDeque,
    ffi::CStr,
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Default)]
struct Branch(Vec<V3>);
impl Branch {
    fn points(&self) -> &[V3] {
        &self.0
    }
    fn points_mut(&mut self) -> &mut [V3] {
        &mut self.0
    }
    fn push_triangle(&mut self, a: V3, b: V3, d: V3) {
        if self.0.capacity() == 0 {
            self.0.reserve_exact(384);
        }
        self.0.extend_from_slice(&[a, b, d]);
    }
}

#[derive(Default)]
struct Plant<'a> {
    part: [Branch; 3],
    seed: u32,
    spread: f64,
    height: f64,
    species: &'a CStr,
    bare: bool,
    flowering: bool,
}
/* The original design keys each individual on UTF-16 code units. */

/// # Safety
/// The identifier must be null or a live, NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn plant_seed(s: *const i8) -> u32 {
    // SAFETY: the identifier is borrowed only while computing its hash.
    let id = if s.is_null() {
        c""
    } else {
        unsafe { std::ffi::CStr::from_ptr(s) }
    };
    seed_for_plant(id)
}

/// Hash the UTF-16 words used by the original editor, excluding the terminator.
pub(crate) fn seed_for_plant(id: &std::ffi::CStr) -> u32 {
    windows_units(id).fold(2166136261, |h, u| (h ^ u32::from(u)).wrapping_mul(16777619))
}

fn sample(seed: &mut u32, a: f64, b: f64) -> f64 {
    return a + (b - a) * mulberry_next(seed);
}

fn point3(x: f64, y: f64, z: f64) -> V3 {
    return V3 { x: x, y: y, z: z };
}

fn rounded3(a: V3) -> V3 {
    return point3(
        (a.x as f32) as f64,
        (a.y as f32) as f64,
        (a.z as f32) as f64,
    );
}

fn outward(angle: f64, radius: f64, y: f64) -> V3 {
    return point3(cos(angle) * radius, y, sin(angle) * radius);
}

fn vertical(y: f64) -> V3 {
    return point3(0.0f64, y, 0.0f64);
}

fn offset3(a: V3, b: V3, k: f64) -> V3 {
    return plus(a, times(b, k));
}

fn diff3(b: V3, a: V3) -> V3 {
    return offset3(b, a, -1i32 as f64);
}

fn between(a: V3, b: V3, t: f64) -> V3 {
    return offset3(a, diff3(b, a), t);
}

fn above(seed: &mut u32, low: f64) -> V3 {
    let y: f64 = sample(seed, low, 1.0f64);
    return outward(
        sample(seed, 0.0f64, 2.0f64 * 3.141592653589793f64),
        sqrt(fmax(0.0f64, 1.0f64 - y * y)),
        y,
    );
}

fn face(m: &mut Branch, a: V3, b: V3, d: V3) {
    m.push_triangle(a, b, d);
}

fn leaf(m: &mut Branch, a: V3, b: V3, d: V3) {
    let n: V3 = normal3(diff3(b, a), diff3(d, a));
    if dot3(n, n) < 1e-12f64 {
        return;
    }
    face(&mut *m, a, b, d);
    face(&mut *m, a, d, b);
}

fn sheet(m: &mut Branch, a: V3, b: V3, d: V3, e: V3) {
    leaf(&mut *m, a, b, d);
    leaf(&mut *m, a, d, e);
}

fn strip(m: &mut Branch, a: V3, b: V3, side: V3, w0: f64, w1: f64) {
    sheet(
        &mut *m,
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
fn to_direction(mut d: V3) -> Turn {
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

fn place(a: V3, q: Turn, center: V3) -> V3 {
    let t: V3 = normal3(q.axis, a);
    return rounded3(plus(
        center,
        offset3(a, normal3(q.axis, offset3(t, a, q.w)), 2.0f64),
    ));
}

fn ring_point(r: f64, h: f64, k: i32, count0: i32) -> V3 {
    let a: f64 = ((k as f64) / (count0 as f64)) * (2.0f64 * 3.141592653589793f64);
    return rounded3(point3(r * sin(a), h, r * cos(a)));
}

fn stem(m: &mut Branch, mid: V3, q: Turn, len: f64, r0: f64, r1: f64, seg: i32, caps: bool) {
    let mut top: [V3; 17] = [V3::default(); 17];
    let mut bottom: [V3; 17] = [V3::default(); 17];
    {
        let mut i: i32 = 0;
        while i <= seg {
            {
                top[i as usize] = place(ring_point(r1, len * 0.5f64, i, seg), q, mid);
                bottom[i as usize] = place(ring_point(r0, (-len) * 0.5f64, i, seg), q, mid);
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
                        &mut *m,
                        top[i as usize],
                        bottom[i as usize],
                        top[(i + 1) as usize],
                    );
                }
                face(
                    &mut *m,
                    bottom[i as usize],
                    bottom[(i + 1) as usize],
                    top[(i + 1) as usize],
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
                face(&mut *m, top[i as usize], top[(i + 1) as usize], a);
                i += 1;
            }
        }
        {
            let mut i: i32 = 0;
            while i < seg {
                face(&mut *m, bottom[(i + 1) as usize], bottom[i as usize], b);
                i += 1;
            }
        }
    }
}

fn limb(m: &mut Branch, a: V3, b: V3, r0: f64, r1: f64, seg: i32) {
    let d: V3 = diff3(b, a);
    let len: f64 = sqrt(dot3(d, d));
    if len >= 0.001f64 {
        stem(
            &mut *m,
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

struct Spheres {
    coarse: [V3; 60],
    fine: [V3; 240],
}

static SPHERES: LazyLock<Spheres> = LazyLock::new(|| {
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
    let faces: [[usize; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let mut coarse = [V3::default(); 60];
    let mut fine = [V3::default(); 240];
    for (i, [a, b, d]) in faces.into_iter().enumerate() {
        let (a, b, d) = (p[a], p[b], p[d]);
        let (ab, ad, bd) = (plus(a, b), plus(a, d), plus(b, d));
        let corner = |q| rounded3(normalized(q));
        coarse[i * 3..i * 3 + 3].copy_from_slice(&[b, d, a].map(corner));
        fine[i * 12..i * 12 + 12]
            .copy_from_slice(&[ab, ad, a, ab, bd, ad, b, bd, ab, bd, d, ad].map(corner));
    }
    Spheres { coarse, fine }
});

fn spindle(m: &mut Branch, center: V3, dir: V3, len: f64, r: f64) {
    let q: Turn = to_direction(dir);
    let mut p: [V3; 3] = [V3::default(); 3];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V3; 60]>() / size_of::<V3>()) as i32)) {
            {
                let u: V3 = SPHERES.coarse[i as usize];
                p[(i % 3) as usize] = place(
                    rounded3(point3(u.x * r, u.y * len * 0.5f64, u.z * r)),
                    q,
                    center,
                );
                if (i % 3) == 2 {
                    face(m, p[0], p[1], p[2]);
                }
            }
            i += 1;
        }
    }
}

fn blob(
    c: &mut Plant<'_>,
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
            p[i as usize] = sample(&mut c.seed, 0.0f64, 6.28f64);
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 3 {
            f[i as usize] = sample(&mut c.seed, 2.2f64, 3.4f64);
            i += 1;
        }
    }
    let mut tri: [V3; 3] = [V3::default(); 3];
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
                    SPHERES.fine[i as usize]
                } else {
                    SPHERES.coarse[i as usize]
                };
                let x: f64 = u.x;
                let y: f64 = u.y;
                let z: f64 = u.z;
                let noise: f64 = sin(f[0] * x + p[0]) * sin(f[1] * y + p[1]) * sin(f[2] * z + p[2])
                    + 0.45f64 * sin(5.1f64 * x + 4.3f64 * z + p[3]) * cos(4.7f64 * y - p[0]);
                let k: f64 = 1.0f64 + rough * noise;
                tri[(i % 3) as usize] = rounded3(point3(
                    center.x + x * rx * k,
                    fmax(floor_y, center.y + y * ry * k),
                    center.z + z * rz * k,
                ));
                if (i % 3) == 2 {
                    face(&mut c.part[part as usize], tri[0], tri[1], tri[2]);
                }
            }
            i += 1;
        }
    }
}

fn blossoms(c: &mut Plant<'_>, center: V3, rx: f64, ry: f64, n: i32, size: f64, ymin: f64) {
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let u: V3 = above(&mut c.seed, ymin);
                let p: V3 = plus(
                    center,
                    point3(u.x * rx * 0.97f64, u.y * ry * 0.97f64, u.z * rx * 0.97f64),
                );
                let r: f64 = size * sample(&mut c.seed, 0.75f64, 1.25f64);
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

fn bare_tree(c: &mut Plant<'_>, center: V3, rx: f64, ry: f64, r: f64) {
    let from: V3 = plus(center, vertical((-ry) * 0.55f64));
    let wood: &mut Branch = &mut c.part[BARK as usize];
    {
        let mut i: i32 = 0;
        while i < 24 {
            {
                let a: f64 = (i as f64) * 2.39996f64 + sample(&mut c.seed, -0.3f64, 0.3f64);
                let y: f64 = sample(&mut c.seed, -0.45f64, 0.95f64);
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
                            let t: V3 = between(mid, tip, sample(&mut c.seed, 0.3f64, 0.75f64));
                            let x: f64 = sample(&mut c.seed, -1i32 as f64, 1.0f64) * rx * 0.2f64;
                            let h: f64 = sample(&mut c.seed, 0.1f64, 1.0f64) * ry * 0.22f64;
                            let off: V3 = point3(
                                x,
                                h,
                                sample(&mut c.seed, -1i32 as f64, 1.0f64) * rx * 0.2f64,
                            );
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

fn bare_shrub(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let wood: &mut Branch = &mut c.part[BARK as usize];
    {
        let mut i: i32 = 0;
        while i < 16 {
            {
                let a: f64 = (i as f64) * 2.39996f64 + sample(&mut c.seed, -0.3f64, 0.3f64);
                let reach: f64 = sample(&mut c.seed, 0.45f64, 0.95f64) * s * 0.5f64;
                let tip: V3 = outward(a, reach, h * sample(&mut c.seed, 0.55f64, 1.0f64));
                let base: V3 = outward(a, s * 0.04f64, 0.0f64);
                limb(
                    wood,
                    base,
                    tip,
                    fmax(0.3f64, s * 0.012f64),
                    fmax(0.12f64, s * 0.004f64),
                    4,
                );
                let t: V3 = between(base, tip, sample(&mut c.seed, 0.5f64, 0.8f64));
                let x: f64 = sample(&mut c.seed, -1i32 as f64, 1.0f64) * s * 0.12f64;
                let y: f64 = h * sample(&mut c.seed, 0.05f64, 0.2f64);
                let off: V3 = point3(
                    x,
                    y,
                    sample(&mut c.seed, -1i32 as f64, 1.0f64) * s * 0.12f64,
                );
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

fn broadleaf(c: &mut Plant<'_>, form: &CStr) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let spread: bool = form == c"spreading";
    let weep: bool = form == c"weeping";
    let trunk: f64 = h
        * (if (spread as i32) != 0 {
            0.26f64
        } else {
            (if (weep as i32) != 0 {
                0.38f64
            } else {
                (if form == c"oval" { 0.3f64 } else { 0.33f64 })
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
    let x: f64 = sample(&mut c.seed, -1i32 as f64, 1.0f64);
    let lean: V3 = times(
        point3(x, 0.0f64, sample(&mut c.seed, -1i32 as f64, 1.0f64)),
        r * 0.6f64,
    );
    let wood: &mut Branch = &mut c.part[BARK as usize];
    limb(
        wood,
        vertical(-2i32 as f64),
        plus(lean, center),
        r * 1.15f64,
        r * 0.55f64,
        8,
    );
    let arms: i32 = 4 + (sample(&mut c.seed, 0.0f64, 3.0f64) as i32);
    {
        let mut i: i32 = 0;
        while i < arms {
            {
                let a: f64 = ((i as f64) / (arms as f64)) * 2.0f64 * 3.141592653589793f64
                    + sample(&mut c.seed, -0.3f64, 0.3f64);
                let y: f64 = trunk * sample(&mut c.seed, 0.85f64, 1.15f64);
                let from: V3 = plus(vertical(y), times(lean, y / cy));
                let to: V3 = outward(
                    a,
                    rx * 0.62f64,
                    cy + ry * sample(&mut c.seed, -0.1f64, 0.45f64),
                );
                limb(wood, from, to, r * 0.5f64, r * 0.18f64, 5);
            }
            i += 1;
        }
    }
    if c.bare {
        bare_tree(c, center, rx, ry, r);
        return;
    }
    let n: i32 = round(clamp(14.0f64 + s / 60.0f64, 14.0f64, 30.0f64)) as i32;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let mut u: V3 = V3::default();
                if i < 3 {
                    let dx: f64 = sample(&mut c.seed, -0.3f64, 0.3f64);
                    u = normalized(point3(dx, 1.0f64, sample(&mut c.seed, -0.3f64, 0.3f64)));
                } else {
                    let y: f64 = sample(
                        &mut c.seed,
                        if (spread as i32) != 0 {
                            (-0.35f64)
                        } else {
                            (-0.6f64)
                        },
                        1.0f64,
                    );
                    let a: f64 = (i as f64) * 2.39996f64 + sample(&mut c.seed, -0.35f64, 0.35f64);
                    u = outward(a, sqrt(fmax(0.0f64, 1.0f64 - y * y)), y);
                }
                let q: f64 = sample(&mut c.seed, 0.5f64, 0.78f64);
                let p: V3 = plus(center, point3(u.x * rx * q, u.y * ry * q, u.z * rx * q));
                let radius: f64 = fmin(rx, ry * 1.4f64) * sample(&mut c.seed, 0.3f64, 0.42f64);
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
                    let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let out: V3 = outward(a, 1.0f64, 0.0f64);
                    let side: V3 = point3(-out.z, 0.0f64, out.x);
                    let dx: f64 = out.x * rx * sample(&mut c.seed, 0.55f64, 0.9f64);
                    let y: f64 = cy + ry * sample(&mut c.seed, -0.1f64, 0.6f64);
                    let start: V3 =
                        point3(dx, y, out.z * rx * sample(&mut c.seed, 0.55f64, 0.9f64));
                    let hang: f64 = y - h * sample(&mut c.seed, 0.04f64, 0.3f64);
                    let reach: f64 = rx * sample(&mut c.seed, 0.1f64, 0.3f64);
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
                                    &mut c.part[LEAVES as usize],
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
    if c.flowering {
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

fn conifer(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let clear: f64 = h * (if h > 120.0f64 { 0.06f64 } else { 0.02f64 });
    let r: f64 = clamp(h * 0.012f64, 0.8f64, 10.0f64);
    let [wood, m, _] = &mut c.part;
    limb(
        wood,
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
                if c.bare {
                    {
                        let mut k: i32 = 0;
                        while k < 5 {
                            limb(
                                wood,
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
                radius = fmax(1.0f64, radius * sample(&mut c.seed, 0.9f64, 1.08f64));
                let ht: f64 = d * 2.4f64;
                let ph: f64 = sample(&mut c.seed, 0.0f64, 6.28f64);
                let rot: f64 = sample(&mut c.seed, 0.0f64, 6.28f64);
                let cs: f64 = cos(rot);
                let sn: f64 = sin(rot);
                let mut p: [[V3; 17]; 3] = [[V3::default(); 17]; 3];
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
                                    p[j as usize][k as usize] = rounded3(point3(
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
                                        face(
                                            m,
                                            p[j as usize][k as usize],
                                            p[(j + 1) as usize][k as usize],
                                            p[j as usize][(k + 1) as usize],
                                        );
                                    }
                                    face(
                                        m,
                                        p[(j + 1) as usize][k as usize],
                                        p[(j + 1) as usize][(k + 1) as usize],
                                        p[j as usize][(k + 1) as usize],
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
    if !c.bare {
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

fn pine(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let r: f64 = clamp(h * 0.013f64, 1.0f64, 14.0f64);
    let x: f64 = sample(&mut c.seed, -1i32 as f64, 1.0f64) * r;
    let top: V3 = point3(x, h * 0.9f64, sample(&mut c.seed, -1i32 as f64, 1.0f64) * r);
    limb(
        &mut c.part[BARK as usize],
        vertical(-2i32 as f64),
        top,
        r,
        r * 0.3f64,
        7,
    );
    let tiers: i32 = 5 + (sample(&mut c.seed, 0.0f64, 2.0f64) as i32);
    {
        let mut i: i32 = 0;
        while i < tiers {
            {
                let t: f64 = (i as f64) / ((tiers - 1) as f64);
                let y: f64 = h * (0.42f64 + 0.5f64 * t);
                let reach: f64 =
                    s * 0.5f64 * (1.0f64 - 0.6f64 * t) * sample(&mut c.seed, 0.8f64, 1.05f64);
                let arms: i32 = 3 + (sample(&mut c.seed, 0.0f64, 2.0f64) as i32);
                {
                    let mut k: i32 = 0;
                    while k < arms {
                        {
                            let a: f64 =
                                ((k as f64) / (arms as f64)) * 2.0f64 * 3.141592653589793f64
                                    + sample(&mut c.seed, 0.0f64, 1.5f64);
                            let end: V3 =
                                outward(a, reach, y + sample(&mut c.seed, -0.04f64, 0.06f64) * h);
                            limb(
                                &mut c.part[BARK as usize],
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

fn columnar(c: &mut Plant<'_>) {
    let h: f64 = c.height;
    let ph: f64 = sample(&mut c.seed, 0.0f64, 6.28f64);
    let mut p: [[V3; 13]; 15] = [[V3::default(); 13]; 15];
    {
        let mut i: i32 = 0;
        while i <= 14 {
            {
                let mut j: i32 = 0;
                while j <= 12 {
                    {
                        let t: f64 = (j as f64) / 12.0f64;
                        let r: f64 = c.spread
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
                        (p[i as usize][j as usize]) = rounded3(point3(q.x * k, q.y, q.z * k));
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
                            &mut c.part[LEAVES as usize],
                            p[i as usize][j as usize],
                            p[(i + 1) as usize][j as usize],
                            p[i as usize][(j + 1) as usize],
                        );
                        face(
                            &mut c.part[LEAVES as usize],
                            p[(i + 1) as usize][(j + 1) as usize],
                            p[i as usize][(j + 1) as usize],
                            p[(i + 1) as usize][j as usize],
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

fn half_leaves(m: &mut Branch, a: V3, b: V3, side: V3, w0: f64, w1: f64, tilt: f64) {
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

fn frond_point(base: V3, out: V3, el: f64, len: f64, droop: f64, t: f64) -> V3 {
    return plus(
        offset3(base, out, len * t * cos(el)),
        vertical(len * (t * sin(el) - droop * t * t)),
    );
}

fn frond(
    c: &mut Plant<'_>,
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
    let m: &mut Branch = &mut c.part[LEAVES as usize];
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
    let twist: f64 = sample(&mut c.seed, -0.25f64, 0.25f64);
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

fn palm(c: &mut Plant<'_>, fan: bool) {
    let crown: f64 = c.spread * 0.5f64;
    let h: f64 = c.height;
    let top: f64 = fmax(
        h * 0.25f64,
        h - crown * (if (fan as i32) != 0 { 0.9f64 } else { 0.75f64 }),
    );
    let r: f64 = clamp(h * 0.012f64 + 2.0f64, 2.5f64, 12.0f64);
    let x: f64 = sample(&mut c.seed, -1i32 as f64, 1.0f64);
    let mut lean: V3 = normalized(point3(x, 0.0f64, sample(&mut c.seed, -1i32 as f64, 1.0f64)));
    lean = times(lean, top * sample(&mut c.seed, 0.02f64, 0.07f64));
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
                    &mut c.part[BARK as usize],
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
                    + sample(&mut c.seed, -0.2f64, 0.2f64);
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
                    * sample(&mut c.seed, 1.0f64, 1.15f64)
                    * (if layer == 0 { 0.85f64 } else { 1.0f64 });
                el += sample(&mut c.seed, -0.1f64, 0.1f64);
                let droop: f64 = if (fan as i32) != 0 {
                    0.25f64
                } else {
                    sample(&mut c.seed, 0.45f64, 0.7f64)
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

fn mound(c: &mut Plant<'_>) {
    if c.bare {
        bare_shrub(c);
        return;
    }
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let rx: f64 = s * 0.5f64;
    let cy: f64 = h * 0.48f64;
    let name = c.species;
    let dense: bool = name == c"boxwood";
    {
        let mut i: i32 = 0;
        while (i < (if (dense as i32) != 0 { 12 } else { 9 })) {
            {
                let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = if i == 0 {
                    0.0f64
                } else {
                    (rx * sample(&mut c.seed, 0.25f64, 0.55f64))
                };
                let p: V3 = outward(a, rr, cy + sample(&mut c.seed, -0.1f64, 0.18f64) * h);
                let k: f64 = sample(&mut c.seed, 0.42f64, 0.55f64);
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
    if !c.flowering {
        return;
    }
    let center: V3 = vertical(cy);
    if name == c"hydrangea" {
        blossoms(
            c,
            center,
            rx * 0.95f64,
            h * 0.5f64,
            13,
            fmin(s, h) * 0.12f64,
            -0.1f64,
        );
    } else if name == c"knock-out-rose" {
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

fn upright(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let rx: f64 = s / 2.0f64;
    {
        let mut i: i32 = 0;
        while i < 5 {
            {
                let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let top: V3 = outward(a, rx * 0.4f64, h * 0.55f64);
                limb(
                    &mut c.part[BARK as usize],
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
    if c.bare {
        bare_shrub(c);
        return;
    }
    {
        let mut i: i32 = 0;
        while i < 22 {
            {
                let t: f64 = if i < 6 {
                    sample(&mut c.seed, 0.12f64, 0.35f64)
                } else {
                    sample(&mut c.seed, 0.3f64, 0.88f64)
                };
                let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = rx * (0.2f64 + 0.6f64 * t) * sample(&mut c.seed, 0.5f64, 1.0f64);
                let r: f64 = fmin(rx * sample(&mut c.seed, 0.3f64, 0.42f64), h * 0.2f64);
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
    if c.flowering {
        {
            let mut i: i32 = 0;
            while i < 22 {
                {
                    let u: V3 = above(&mut c.seed, 0.15f64);
                    let p: V3 = point3(
                        u.x * rx * 0.82f64,
                        h * 0.58f64 + u.y * h * 0.34f64,
                        u.z * rx * 0.82f64,
                    );
                    spindle(
                        &mut c.part[BLOOM as usize],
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
#[derive(Copy, Clone, Default)]
struct Blade {
    pub tip: V3,
    pub dir: V3,
}
fn blade_point(base: V3, out: V3, len: f64, tilt: f64, arch: f64, t: f64) -> V3 {
    let reach: f64 = len * sin(tilt) * t * (1.0f64 + arch * t);
    return plus(
        offset3(base, out, reach),
        vertical(len * cos(tilt) * t - arch * len * 0.45f64 * t * t * sin(tilt)),
    );
}

fn blades(
    c: &mut Plant<'_>,
    part: i32,
    n: i32,
    s: f64,
    h: f64,
    width: f64,
    lo: f64,
    hi: f64,
    arch: f64,
    spread: f64,
    tips: &mut [Blade],
) {
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let out: V3 = outward(
                    sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64),
                    1.0f64,
                    0.0f64,
                );
                let side: V3 = point3(-out.z, 0.0f64, out.x);
                let x: f64 = out.x * s * spread * mulberry_next(&mut c.seed);
                let base: V3 = point3(x, 0.0f64, out.z * s * spread * mulberry_next(&mut c.seed));
                let mut prev: V3 = base;
                let tilt: f64 = sample(&mut c.seed, lo, hi);
                let len: f64 = h * sample(&mut c.seed, 0.7f64, 1.05f64);
                {
                    let mut k: i32 = 1;
                    while k <= 4 {
                        {
                            let t: f64 = (k as f64) / 4.0f64;
                            let p: V3 = blade_point(base, out, len, tilt, arch, t);
                            strip(
                                &mut c.part[part as usize],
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
                if let Some(tip) = tips.get_mut(i as usize) {
                    *tip = Blade {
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

fn grass(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let fountain =
        c.species == c"fountain-grass" || (c.species != c"feather-reed-grass" && s >= h * 0.6);
    let n: i32 = round(clamp(60.0f64 * (s / 30.0f64), 50.0f64, 110.0f64)) as i32;
    let w: f64 = fmax(0.3f64, s * 0.014f64);
    if fountain {
        blades(
            c,
            LEAVES,
            n,
            s,
            h * (if (c.flowering as i32) != 0 {
                0.8f64
            } else {
                1.0f64
            }),
            w,
            0.35f64,
            1.15f64,
            1.1f64,
            0.1f64,
            &mut [],
        );
        if !c.flowering {
            return;
        }
        let mut stems: [Blade; 20] = [Blade::default(); 20];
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
            &mut stems,
        );
        {
            let mut i: i32 = 0;
            while (i < ((size_of::<[Blade; 20]>() / size_of::<Blade>()) as i32)) {
                {
                    let d: V3 = stems[i as usize].dir;
                    spindle(
                        &mut c.part[BLOOM as usize],
                        offset3(stems[i as usize].tip, d, (-s) * 0.05f64),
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
            h * (if (c.flowering as i32) != 0 {
                0.5f64
            } else {
                1.0f64
            }),
            w,
            0.08f64,
            0.5f64,
            0.4f64,
            0.1f64,
            &mut [],
        );
        if !c.flowering {
            return;
        }
        {
            let mut i: i32 = 0;
            while i < 26 {
                {
                    let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let lean: f64 = sample(&mut c.seed, 0.02f64, 0.12f64);
                    let base: V3 = outward(a, s * 0.06f64, 0.0f64);
                    let top: V3 = outward(a, h * lean, h * sample(&mut c.seed, 0.88f64, 1.0f64));
                    limb(&mut c.part[BLOOM as usize], base, top, 0.16f64, 0.1f64, 3);
                    let d: V3 = normalized(diff3(top, base));
                    spindle(
                        &mut c.part[BLOOM as usize],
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

fn hosta(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    {
        let mut i: i32 = 0;
        while i < 18 {
            {
                let az: f64 = (i as f64) * 2.399f64 + sample(&mut c.seed, -0.15f64, 0.15f64);
                let out: V3 = outward(az, 1.0f64, 0.0f64);
                let side: V3 = point3(-out.z, 0.0f64, out.x);
                let len: f64 = s
                    * 0.5f64
                    * (if i < 6 {
                        0.62f64
                    } else {
                        sample(&mut c.seed, 0.85f64, 1.0f64)
                    });
                let rise: f64 = h * (if i < 6 { 0.62f64 } else { 0.42f64 });
                let width: f64 = len * 0.42f64;
                let mut prev: V3 = V3::default();
                let mut bottom: V3 = V3::default();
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
                                    &mut c.part[LEAVES as usize],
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
                    &mut c.part[LEAVES as usize],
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
    if c.flowering {
        {
            let mut i: i32 = 0;
            while i < 4 {
                {
                    let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let top: V3 = outward(a, s * 0.12f64, h);
                    limb(
                        &mut c.part[LEAVES as usize],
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

fn fern(c: &mut Plant<'_>) {
    {
        let mut i: i32 = 0;
        while i < 16 {
            {
                let a: f64 = ((i as f64) / 16.0f64) * 3.141592653589793f64 * 2.0f64
                    + sample(&mut c.seed, -0.2f64, 0.2f64);
                let el: f64 = if (i % 3) == 0 {
                    sample(&mut c.seed, 1.2f64, 1.35f64)
                } else {
                    sample(&mut c.seed, 0.95f64, 1.15f64)
                };
                let len: f64 =
                    hypot(c.height, c.spread / 2.0f64) * sample(&mut c.seed, 0.85f64, 1.0f64);
                let droop: f64 = sample(&mut c.seed, 0.45f64, 0.7f64);
                frond(c, vertical(0.0f64), a, el, len, len * 0.1f64, droop, false);
            }
            i += 1;
        }
    }
}

fn spikes(c: &mut Plant<'_>, strappy: bool) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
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
            &mut [],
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
            &mut [],
        );
    }
    {
        let mut i: i32 = 0;
        while (i < (if (strappy as i32) != 0 { 11 } else { 40 })) {
            {
                let u: V3 = above(
                    &mut c.seed,
                    if (strappy as i32) != 0 {
                        0.45f64
                    } else {
                        0.3f64
                    },
                );
                if strappy {
                    let top: V3 = point3(
                        u.x * s * 0.3f64,
                        h * sample(&mut c.seed, 0.85f64, 1.0f64),
                        u.z * s * 0.3f64,
                    );
                    limb(
                        &mut c.part[LEAVES as usize],
                        vertical(h * 0.15f64),
                        top,
                        0.18f64,
                        0.14f64,
                        3,
                    );
                    stem(
                        &mut c.part[BLOOM as usize],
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
                        h * sample(&mut c.seed, 0.82f64, 1.0f64),
                        u.z * s * 0.5f64,
                    );
                    limb(&mut c.part[LEAVES as usize], base, top, 0.14f64, 0.1f64, 3);
                    let dir: V3 = normalized(diff3(top, base));
                    spindle(
                        &mut c.part[BLOOM as usize],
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

fn flower_center(m: &mut Branch, top: V3, r: f64) {
    let mut p: [[V3; 9]; 6] = [[V3::default(); 9]; 6];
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
                        (p[j as usize][k as usize]) = rounded3(plus(top, rounded3(u)));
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
                                p[j as usize][(k + 1) as usize],
                                p[j as usize][k as usize],
                                p[(j + 1) as usize][(k + 1) as usize],
                            );
                        }
                        face(
                            m,
                            p[j as usize][k as usize],
                            p[(j + 1) as usize][k as usize],
                            p[(j + 1) as usize][(k + 1) as usize],
                        );
                    }
                    k += 1;
                }
            }
            j += 1;
        }
    }
}

fn flowers(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    {
        let mut i: i32 = 0;
        while i < 6 {
            {
                let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = s * sample(&mut c.seed, 0.05f64, 0.2f64);
                let p: V3 = outward(a, rr, h * sample(&mut c.seed, 0.15f64, 0.4f64));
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
                let u: V3 = above(&mut c.seed, 0.5f64);
                let top: V3 = point3(
                    u.x * s * 0.42f64,
                    h * sample(&mut c.seed, 0.8f64, 1.0f64),
                    u.z * s * 0.42f64,
                );
                limb(
                    &mut c.part[LEAVES as usize],
                    point3(u.x * s * 0.1f64, h * 0.3f64, u.z * s * 0.1f64),
                    top,
                    0.2f64,
                    0.15f64,
                    4,
                );
                let r: f64 = fmax(1.2f64, s * 0.09f64);
                stem(
                    &mut c.part[BLOOM as usize],
                    plus(top, vertical((-r) * 0.1f64)),
                    to_direction(vertical(1.0f64)),
                    r * 0.25f64,
                    r * 0.55f64,
                    r,
                    12,
                    true,
                );
                flower_center(&mut c.part[BARK as usize], top, r * 0.38f64);
            }
            i += 1;
        }
    }
}

fn groundcover(c: &mut Plant<'_>) {
    let s: f64 = c.spread;
    let h: f64 = c.height;
    let n: i32 = round(clamp(s / 5.0f64, 6.0f64, 34.0f64)) as i32;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                let rr: f64 = s * 0.5f64 * sqrt(mulberry_next(&mut c.seed)) * 0.75f64;
                let r: f64 = s * sample(&mut c.seed, 0.12f64, 0.2f64);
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
    if c.flowering {
        {
            let mut i: i32 = 0;
            while i < n * 6 {
                {
                    let a: f64 = sample(&mut c.seed, 0.0f64, 2.0f64 * 3.141592653589793f64);
                    let rr: f64 = s * 0.5f64 * sqrt(mulberry_next(&mut c.seed)) * 0.85f64;
                    let r: f64 = fmax(0.6f64, s * 0.032f64);
                    let p: V3 = outward(a, rr, h * sample(&mut c.seed, 0.75f64, 0.95f64));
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

fn woody(sp: PlanRef<'_>) -> bool {
    return (sp.is(c"type", c"deciduous-tree") as i32) != 0
        || (sp.is(c"type", c"shrub") as i32) != 0;
}

fn grow<'a>(
    c: &mut Plant<'a>,
    sp: PlanRef<'a>,
    width: f64,
    depth: f64,
    height: f64,
    seed: u32,
    bare: bool,
    bloom: bool,
) {
    c.species = sp.id();
    c.seed = if seed != 0 { seed } else { 2654435769u32 };
    c.spread = fmax(2.0f64, fmax(width, depth));
    c.height = fmax(2.0f64, height);
    c.bare = bare;
    c.flowering = !sp.text(c"flower").is_empty();
    let form = sp.text(c"form");
    if form == c"conical" {
        conifer(c);
    } else if form == c"pine" {
        pine(c);
    } else if form == c"columnar" {
        columnar(c);
    } else if form == c"palm-fan" || form == c"palm-feather" {
        palm(c, form == c"palm-fan");
    } else if form == c"mound" {
        mound(c);
    } else if form == c"upright-shrub" {
        upright(c);
    } else if form == c"grass" {
        grass(c);
    } else if form == c"hosta" {
        hosta(c);
    } else if form == c"fern" {
        fern(c);
    } else if form == c"spiky" || form == c"strappy" {
        spikes(c, form == c"strappy");
    } else if form == c"clump-flower" {
        flowers(c);
    } else if form == c"mat" {
        groundcover(c);
    } else {
        broadleaf(c, form);
    }
    if !bloom || (bare as i32) != 0 {
        c.part[BLOOM as usize].0.clear();
    }
    let tree = matches!(
        sp.text(c"type").to_bytes(),
        b"deciduous-tree" | b"evergreen-tree" | b"palm"
    );
    let mut x0: f64 = f64::INFINITY;
    let mut z0: f64 = f64::INFINITY;
    let mut x1: f64 = -(1e+300f64 as f32) as f64;
    let mut z1: f64 = -(1e+300f64 as f32) as f64;
    let mut y0: f64 = f64::INFINITY;
    {
        let mut j: i32 = 0;
        'cycle1: while j < PARTS {
            {
                if !c.part[LEAVES as usize].0.is_empty() && j != LEAVES {
                    {
                        j += 1;
                        continue 'cycle1;
                    }
                }
                for q in c.part[j as usize].points() {
                    x0 = fmin(x0, q.x);
                    x1 = fmax(x1, q.x);
                    z0 = fmin(z0, q.z);
                    z1 = fmax(z1, q.z);
                    y0 = fmin(y0, q.y);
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
            for q in c.part[j as usize].points_mut() {
                let k: f64 = if base > 0.0f64 {
                    clamp(q.y / base, 0.0f64, 1.0f64)
                } else {
                    1.0f64
                };
                q.x -= dx * k;
                q.z -= dz * k;
                ex = fmax(ex, fabs(q.x));
                ez = fmax(ez, fabs(q.z));
                ey = fmax(ey, q.y);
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
            for q in c.part[j as usize].points_mut() {
                *q = rounded3(point3(q.x * sx, q.y * sy, q.z * sz));
            }
            j += 1;
        }
    }
}

fn plant_blooms(p: PlanRef<'_>, sp: PlanRef<'_>) -> bool {
    let season = p.text(c"plantSeason").to_bytes();
    if season.is_empty() || season == b"growing" {
        return true;
    }
    sp.field(c"blooms").children().any(|item| {
        let bloom = item.as_text().to_bytes();
        !bloom.is_empty()
            && bloom[0].checked_add(32) == Some(season[0])
            && bloom[1..] == season[1..]
    })
}

const PIXELS: i32 = 256;
const SHADES: i32 = 6;
#[repr(C)]
#[derive(Copy, Clone, Default)]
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
#[derive(Copy, Clone, PartialEq)]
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
impl Default for PlantKey {
    fn default() -> Self {
        Self {
            name: [0; 64],
            seed: 0,
            width: 0.0,
            depth: 0.0,
            height: 0.0,
            image: false,
            bare: false,
            bloom: false,
        }
    }
}

#[derive(Default)]
struct PlantMesh {
    key: PlantKey,
    points: [Box<[Vertex]>; 3],
    patches: Box<[Patch]>,
    pixels: i32,
}

impl PlantMesh {
    fn bytes(&self) -> usize {
        size_of::<Self>()
            + std::mem::size_of_val(self.patches.as_ref())
            + self
                .points
                .iter()
                .map(|p| std::mem::size_of_val(p.as_ref()))
                .sum::<usize>()
    }
}

fn draw_patch(grid: &mut [Pixel], rows: i32, h: f64, part: i32, a: V3, b: V3, d: V3) {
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
    for y in low..high {
        for x in left..right {
            let v1 = sub(v(f64::from(x) + 0.5, f64::from(y) + 0.5), pa);
            let xb = cross(v1, v0) / det;
            let xd = cross(u, v1) / det;
            if xb < 0.0 || xd < 0.0 || xb + xd > 1.0 {
                continue;
            }
            let z = (a.z + xb * (b.z - a.z) + xd * (d.z - a.z)) as f32;
            let pixel = &mut grid[(x + PIXELS * y) as usize];
            if pixel.ink == 0 || z > pixel.z {
                *pixel = Pixel { z, ink };
            }
        }
    }
}

fn picture(mesh: &mut PlantMesh, plant: &Plant<'_>) {
    let rows = (f64::from(PIXELS) * mesh.key.height * 0.01)
        .round()
        .clamp(64.0, 1024.0) as usize;
    mesh.pixels = rows as i32;
    let width = PIXELS as usize;
    let mut grid = Vec::new();
    if grid.try_reserve_exact(rows * width).is_err() {
        return;
    }
    grid.resize(rows * width, Pixel::default());
    for (part, branch) in plant.part.iter().enumerate() {
        for tri in branch.points().chunks_exact(3) {
            draw_patch(
                &mut grid,
                rows as i32,
                mesh.key.height,
                part as i32,
                tri[0],
                tri[1],
                tri[2],
            );
        }
    }
    let mut patches = Vec::new();
    for y in 0..rows {
        let mut x = 0;
        while x < width {
            let ink = grid[y * width + x].ink;
            if ink == 0 {
                x += 1;
                continue;
            }
            let mut right = x + 1;
            while right < width && grid[y * width + right].ink == ink {
                right += 1;
            }
            let mut bottom = y + 1;
            while bottom < rows {
                let run = &mut grid[bottom * width + x..bottom * width + right];
                if !run.iter().all(|p| p.ink == ink) {
                    break;
                }
                for pixel in run {
                    pixel.ink = 0;
                }
                bottom += 1;
            }
            patches.push(Patch {
                left: x as u16,
                right: right as u16,
                top: y as u16,
                bottom: bottom as u16,
                ink: (ink - 1) as u16,
            });
            x = right;
        }
    }
    mesh.patches = patches.into_boxed_slice();
}

fn build_mesh(key: PlantKey, sp: PlanRef<'_>) -> Arc<PlantMesh> {
    let mut plant = Plant::default();
    grow(
        &mut plant, sp, key.width, key.depth, key.height, key.seed, key.bare, key.bloom,
    );
    let mut mesh = PlantMesh {
        key,
        ..Default::default()
    };
    if key.image {
        picture(&mut mesh, &plant);
    } else {
        mesh.points = plant.part.map(|branch| {
            branch
                .0
                .into_iter()
                .map(|p| Vertex {
                    x: p.x as f32,
                    y: p.y as f32,
                    z: p.z as f32,
                })
                .collect()
        });
    }
    Arc::new(mesh)
}

const MESH_LIMIT: usize = 24 * 1024 * 1024;
#[derive(Default)]
struct MeshCache {
    saved: VecDeque<Arc<PlantMesh>>,
    bytes: usize,
}

impl MeshCache {
    fn get(&mut self, key: &PlantKey) -> Option<Arc<PlantMesh>> {
        let i = self.saved.iter().rposition(|m| m.key == *key)?;
        let mesh = self.saved.remove(i)?;
        self.saved.push_back(Arc::clone(&mesh));
        Some(mesh)
    }

    fn insert(&mut self, mesh: Arc<PlantMesh>) -> Arc<PlantMesh> {
        let bytes = mesh.bytes();
        if bytes > MESH_LIMIT || (mesh.key.image && mesh.patches.is_empty()) {
            return mesh;
        }
        // A second thread could have finished this same mesh while we built it.
        if let Some(hit) = self.get(&mesh.key) {
            return hit;
        }
        while self.saved.len() >= 256 || self.bytes + bytes > MESH_LIMIT {
            let Some(old) = self.saved.pop_front() else {
                break;
            };
            self.bytes -= old.bytes();
        }
        self.bytes += bytes;
        self.saved.push_back(Arc::clone(&mesh));
        mesh
    }
}

static MESHES: LazyLock<Mutex<MeshCache>> = LazyLock::new(|| Mutex::new(MeshCache::default()));
fn cache() -> std::sync::MutexGuard<'static, MeshCache> {
    MESHES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[no_mangle]
pub extern "C" fn clear_plant_models() {
    *cache() = MeshCache::default();
}

fn plant_mesh(mut key: PlantKey, sp: PlanRef<'_>) -> Arc<PlantMesh> {
    let name = sp.id().to_bytes();
    if name.len() >= key.name.len() {
        return build_mesh(key, sp);
    }
    for (dest, &byte) in key.name.iter_mut().zip(name) {
        *dest = byte as i8;
    }
    if let Some(hit) = cache().get(&key) {
        return hit;
    }
    let mesh = build_mesh(key, sp);
    cache().insert(mesh)
}

unsafe fn show_picture(s: *mut Scene, o: *mut Json, base: f64, m: &PlantMesh, colors: &[u32; 3]) {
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
                tint[i as usize] = rgb_times(colors[(i / SHADES) as usize], shade * 65793u32);
            }
            i += 1;
        }
    }
    for p in &m.patches {
        let a: V = add(
            center,
            mul(axis, ((p.left as i32) as f64) - (PIXELS as f64) * 0.5f64),
        );
        let b: V = add(
            center,
            mul(axis, ((p.right as i32) as f64) - (PIXELS as f64) * 0.5f64),
        );
        let lo: f64 = base + (height * ((p.top as i32) as f64)) / (m.pixels as f64);
        let hi: f64 = base + (height * ((p.bottom as i32) as f64)) / (m.pixels as f64);
        model_quad(
            s,
            point3(a.x, lo, a.y),
            point3(b.x, lo, b.y),
            point3(b.x, hi, b.y),
            point3(a.x, hi, a.y),
            tint[p.ink as usize],
        );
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
    let bare: bool = (winter as i32) != 0
        && (deciduous as i32) != 0
        && (woody(PlanRef::from_raw(sp)) as i32) != 0;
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
        seed: seed_for_plant(PlanRef::from_raw(o).id()),
        width: w,
        depth: d,
        height: h,
        image: is(
            props,
            c"render".as_ptr().cast_mut(),
            c"image".as_ptr().cast_mut(),
        ),
        bare: bare,
        bloom: plant_blooms(PlanRef::from_raw((*s).plan), PlanRef::from_raw(sp)),
        ..Default::default()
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
    let m = plant_mesh(key, PlanRef::from_raw(sp));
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
                colors[i as usize] = plan_color(
                    (*s).lib,
                    (*s).plan,
                    text(get(def, c"slots".as_ptr().cast_mut()), slots[i as usize]),
                    13153436u32,
                );
                i += 1;
            }
        }
        show_picture(s, o, base, &m, &colors);
    } else {
        let center: V = xy(o);
        let mut axis: V = rotate(v(1.0f64, 0.0f64), num(o, c"rotation".as_ptr().cast_mut()));
        let side: V = perp(axis);
        if flag(o, c"mirrored".as_ptr().cast_mut()) {
            axis = mul(axis, -1i32 as f64);
        }
        for (part, slot) in m.points.iter().zip(slots) {
            if part.is_empty() {
                continue;
            }
            let rgb = surface_finish(
                s,
                o,
                slot,
                text(get(def, c"slots".as_ptr().cast_mut()), slot),
                13153436,
            );
            let transform = |p: Vertex| {
                let t = add(
                    center,
                    add(mul(axis, f64::from(p.x)), mul(side, f64::from(p.z))),
                );
                point3(t.x, base + f64::from(p.y), t.y)
            };
            for tri in part.chunks_exact(3) {
                (*s).triangle.emit(
                    (*s).user,
                    transform(tri[0]),
                    transform(tri[1]),
                    transform(tri[2]),
                    rgb,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eviction_preserves_live_meshes() {
        let mut cache = MeshCache::default();
        let first = cache.insert(Arc::new(PlantMesh::default()));
        for seed in 1..=256 {
            cache.insert(Arc::new(PlantMesh {
                key: PlantKey {
                    seed,
                    ..Default::default()
                },
                ..Default::default()
            }));
        }
        assert!(cache.get(&first.key).is_none());
        assert_eq!(Arc::strong_count(&first), 1);
        assert_eq!(cache.saved.len(), 256);
        assert_eq!(cache.bytes, 256 * first.bytes());
        let key = cache.saved.front().unwrap().key;
        let hit = cache.get(&key).unwrap();
        assert!(Arc::ptr_eq(cache.saved.back().unwrap(), &hit));
    }

    #[test]
    fn branch_grows_and_keeps_triangles() {
        let mut b = Branch::default();
        assert!(b.points().is_empty());
        for i in 0..200 {
            let x = i as f64;
            face(
                &mut b,
                point3(x, 0.0, 0.0),
                point3(x, 1.0, 0.0),
                point3(x, 0.0, 1.0),
            );
        }
        assert_eq!(b.points().len(), 600);
        assert!(b.0.capacity() >= 600);
        assert_eq!(b.points()[597].x, 199.0);
        assert_eq!(b.points()[598].y, 1.0);
        b.0.clear();
    }

    #[test]
    fn leaf_is_two_sided_and_skips_degenerate() {
        let mut b = Branch::default();
        let (a, p, d) = (
            point3(0.0, 0.0, 0.0),
            point3(1.0, 0.0, 0.0),
            point3(0.0, 1.0, 0.0),
        );
        leaf(&mut b, a, p, p);
        assert_eq!(b.points().len(), 0);
        leaf(&mut b, a, p, d);
        assert_eq!(b.points().len(), 6);
        assert_eq!(b.points()[4].y, 1.0);
        assert_eq!(b.points()[5].x, 1.0);
        b.0.clear();
    }

    #[test]
    fn stem_and_limb_triangle_counts() {
        let mut b = Branch::default();
        stem(
            &mut b,
            vertical(0.0),
            to_direction(vertical(1.0)),
            10.0,
            1.0,
            0.5,
            6,
            true,
        );
        assert_eq!(b.points().len(), 4 * 6 * 3);
        b.points_mut()[0] = point3(9.0, 9.0, 9.0);
        assert_eq!(b.points()[0].z, 9.0);
        b.0.clear();
        limb(&mut b, vertical(0.0), vertical(0.0005), 1.0, 1.0, 4);
        assert_eq!(b.points().len(), 0);
        limb(&mut b, vertical(0.0), point3(3.0, 4.0, 0.0), 1.0, 1.0, 4);
        assert_eq!(b.points().len(), 2 * 4 * 3);
        b.0.clear();
    }

    #[test]
    fn to_direction_handles_up_and_down() {
        let up = to_direction(vertical(2.0));
        assert_eq!(up.w, 1.0);
        let down = to_direction(vertical(-1.0));
        assert_eq!(down.w, 0.0);
        assert_eq!(down.axis.z, 1.0);
    }

    #[test]
    fn sample_and_above_stay_in_range() {
        let mut seed = 12345u32;
        for _ in 0..100 {
            let v = sample(&mut seed, 2.0, 3.0);
            assert!((2.0..3.0).contains(&v));
            let u = above(&mut seed, 0.5);
            assert!(u.y >= 0.5 && u.y <= 1.0);
            assert!((dot3(u, u) - 1.0).abs() < 1e-9);
        }
    }

    #[test]
    fn plant_seed_hashes_utf16_units() {
        for original in ["", "oak \u{e9}", "水\u{1f3e0}", "oak\u{0301}"] {
            let text = std::ffi::CString::new(original).unwrap();
            let expected = original.encode_utf16().fold(2166136261u32, |h, u| {
                (h ^ u32::from(u)).wrapping_mul(16777619)
            });
            assert_eq!(seed_for_plant(&text), expected);
            // SAFETY: the string is terminated and live during this call.
            assert_eq!(unsafe { plant_seed(text.as_ptr()) }, expected);
        }
    }
}
