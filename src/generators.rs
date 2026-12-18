use crate::*;
#[repr(C)]
#[derive(Copy, Clone)]
struct Tile {
    pub map: *mut MaterialMap,
    pub params: *mut Json,
    pub kind: *mut i8,
    pub size: i32,
    pub step: f64,
    pub seed: u32,
}
unsafe fn texel(t: *mut Tile, index: i32) -> V {
    return v(
        (((index % (*t).size) as f64) + 0.5f64) * (*t).step,
        (((index / (*t).size) as f64) + 0.5f64) * (*t).step,
    );
}

unsafe fn sat(x: f64) -> f64 {
    return clamp(x, 0.0f64, 1.0f64);
}

unsafe fn fract(x: f64) -> f64 {
    return x - floor(x);
}

unsafe fn mod_(x: f64, d: f64) -> f64 {
    return fmod(fmod(x, d) + d, d);
}

unsafe fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t: f64 = sat((x - a) / (b - a));
    return t * t * (3.0f64 - 2.0f64 * t);
}

unsafe fn units0(p: *mut Json, key: *mut i8, fallback: i32) -> i32 {
    return clamp(
        floor(number(p, key, fallback as f64) + 0.5f64),
        1.0f64,
        1024.0f64,
    ) as i32;
}

unsafe fn tile_seed(p: *mut Json, fallback: i32) -> u32 {
    return clamp(
        floor(number(p, c"seed".as_ptr().cast_mut(), fallback as f64) + 0.5f64),
        1.0f64,
        2147483647.0f64,
    ) as u32;
}

unsafe fn param(p: *mut Json, key: *mut i8, fallback: f64) -> f64 {
    return clamp(number(p, key, fallback), -4096i32 as f64, 4096.0f64);
}

unsafe fn tone(c: u32) -> V3 {
    return V3 {
        x: (((c >> 16) & 255u32) as f64) / 255.0f64,
        y: (((c >> 8) & 255u32) as f64) / 255.0f64,
        z: ((c & 255u32) as f64) / 255.0f64,
    };
}

unsafe fn shade(p: *mut Json, key: *mut i8, fallback: u32) -> V3 {
    return tone(color(text(p, key), fallback));
}

unsafe fn accent(p: *mut Json, base: V3, f: f64) -> V3 {
    return if (*text(p, c"color2".as_ptr().cast_mut()) as i32) != 0 {
        shade(p, c"color2".as_ptr().cast_mut(), 0u32)
    } else {
        times(base, f)
    };
}

unsafe fn mix(a: V3, b: V3, w: f64) -> V3 {
    return plus(a, times(plus(b, times(a, -1i32 as f64)), w));
}

unsafe fn channel(a: f64) -> u32 {
    return nearbyint(sat(a) * 255.0f64) as u32;
}

unsafe fn ink(t: *mut Tile, i: i32, c: V3, f: f64, h: f64) {
    let rgb: u32 = ((channel(c.x * f) << 16) | (channel(c.y * f) << 8)) | channel(c.z * f);
    (*(*(*t).map).pixels.offset(i as isize)) = 4278190080u32 | rgb_times(rgb, (*(*t).map).tint);
    (*(*(*t).map).relief.offset(i as isize)) = channel(h) as u8;
}

unsafe fn rng_state(seed: u32) -> u32 {
    let r: u32 = fmod((seed as f64) * 2654435761.0f64, 4294967296.0f64) as u32;
    return if r != 0 { r } else { 1u32 };
}

// Evaluate the four wrapped lattice entries directly. This bounds working
// storage even for the highest octaves of a fine fabric.

unsafe fn lattice(u: f64, y: f64, cols: i32, rows: i32, seed: u32) -> f64 {
    let x: f64 = fract(u / 512.0f64) * (cols as f64);
    let t: f64 = fract(y / 512.0f64) * (rows as f64);
    let i: i32 = x as i32;
    let j: i32 = t as i32;
    let ix: i32 = if i + 1 == cols { 0 } else { (i + 1) };
    let jx: i32 = if j + 1 == rows { 0 } else { (j + 1) };
    let mut fx: f64 = fract(x);
    let mut fy: f64 = fract(t);
    fx = fx * fx * fx * (fx * (fx * 6.0f64 - 15.0f64) + 10.0f64);
    fy = fy * fy * fy * (fy * (fy * 6.0f64 - 15.0f64) + 10.0f64);
    let a: f64 = (hash3(i, j, seed) as f32) as f64;
    let b: f64 = (hash3(ix, j, seed) as f32) as f64;
    let c: f64 = (hash3(i, jx, seed) as f32) as f64;
    let d: f64 = (hash3(ix, jx, seed) as f32) as f64;
    return a + (b - a) * fx + (c - a) * fy + ((a - b - c) + d) * fx * fy;
}

unsafe fn fbm_gain(
    x: f64,
    y: f64,
    mut cols: i32,
    mut rows: i32,
    oct: i32,
    mut seed: u32,
    gain: f64,
) -> f64 {
    let mut sum: f64 = 0.0f64;
    let mut amp: f64 = 1.0f64;
    let mut norm: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < oct {
            {
                sum += lattice(x, y, cols, rows, seed) * amp;
                norm += amp;
                amp *= gain;
                cols *= 2;
                rows *= 2;
                seed += 1013u32;
            }
            i += 1;
        }
    }
    return sum / norm;
}

unsafe fn fbm(x: f64, y: f64, cols: i32, rows: i32, oct: i32, seed: u32) -> f64 {
    return fbm_gain(x, y, cols, rows, oct, seed, 0.5f64);
}

unsafe fn contrast(x: f64) -> f64 {
    return sat(0.5f64 + (x - 0.5f64) * 2.2f64);
}

unsafe fn white(x: f64, y: f64, seed: u32) -> f64 {
    return hash3(floor(x * 1.7f64) as i32, floor(y * 1.7f64) as i32, seed);
}

unsafe fn wood(x: f64, y: f64, seed: u32, rings: i32, figure: f64, cathedral: f64) -> f64 {
    let mut t: f64 = (y / 512.0f64) * (rings as f64)
        + (fbm(x, y, 1, 2, 2, seed) - 0.5f64) * figure * 3.0f64
        + (lattice(x, y, 2, 8, seed + 5u32) - 0.5f64) * 0.25f64;
    if cathedral > 0.0f64 {
        t += cathedral
            * (0.25f64 + 0.75f64 * contrast(fbm(x, y, 1, 2, 2, seed + 41u32)))
            * fabs(sin((3.141592653589793f64 * x * 2.0f64) / 512.0f64))
            * 1.8f64;
    }
    let f: f64 = fract(t);
    let late: f64 = smoothstep(0.5f64, 0.78f64, f) * (1.0f64 - smoothstep(0.84f64, 1.0f64, f));
    return sat((0.7f64 - late * 0.5f64)
        + (fbm(x, y, 10, 160, 2, seed + 13u32) - 0.5f64) * 0.5f64
        + (fbm(x, y, 1, 3, 2, seed + 29u32) - 0.5f64) * 0.3f64);
}

unsafe extern "C" fn grain_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 12159577u32);
    let dark: V3 = accent(p, c, 0.6f64);
    let seed: u32 = (*t).seed;
    let rings: i32 = units0(p, c"rings".as_ptr().cast_mut(), 34);
    let vertical: bool = option(p, c"vertical".as_ptr().cast_mut(), true);
    let figure: f64 = param(p, c"figure".as_ptr().cast_mut(), 1.2f64);
    let arch: f64 = param(p, c"cathedral".as_ptr().cast_mut(), 0.0f64);
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let r: f64 = wood(
                    if (vertical as i32) != 0 { q.y } else { q.x },
                    if (vertical as i32) != 0 { q.x } else { q.y },
                    seed,
                    rings,
                    figure,
                    arch,
                );
                ink(
                    t,
                    pixel,
                    mix(dark, c, r),
                    1.0f64,
                    0.5f64 + (r - 0.5f64) * 0.4f64,
                );
            }
            pixel += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Board {
    pub tone: f64,
    pub warm: f64,
    pub x: f64,
    pub y: f64,
}
unsafe extern "C" fn compare_double(a: *mut c_void, b: *mut c_void) -> i32 {
    let x: f64 = *(a as *mut f64);
    let y: f64 = *(b as *mut f64);
    return (((x > y) as i32) - ((x < y) as i32));
}

unsafe extern "C" fn planks_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let base: f64 = param(p, c"base".as_ptr().cast_mut(), 0.0f64);
    let fallback: V3 = if !get(p, c"base".as_ptr().cast_mut()).is_null() {
        V3 {
            x: (base + 55.0f64) / 255.0f64,
            y: (base + 15.0f64) / 255.0f64,
            z: (base - 40.0f64) / 255.0f64,
        }
    } else {
        V3 {
            x: 0.75f64,
            y: 0.56f64,
            z: 0.37f64,
        }
    };
    let c: V3 = if !get(p, c"color".as_ptr().cast_mut()).is_null() {
        shade(p, c"color".as_ptr().cast_mut(), 12619872u32)
    } else {
        fallback
    };
    let dark: V3 = accent(p, c, 0.62f64);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 3877405u32);
    let seed: u32 = (*t).seed;
    let mut rng: u32 = rng_state(seed);
    let rows: i32 = units0(
        p,
        c"rows".as_ptr().cast_mut(),
        units0(p, c"planks".as_ptr().cast_mut(), 16),
    );
    let rings: i32 = units0(p, c"rings".as_ptr().cast_mut(), rows * 4);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.12f64);
    let boards: f64 = clamp(
        param(p, c"boards".as_ptr().cast_mut(), 1.6f64),
        0.0f64,
        512.0f64,
    );
    let jw: f64 = param(p, c"jointWidth".as_ptr().cast_mut(), 1.6f64);
    let bevel: f64 = param(p, c"bevel".as_ptr().cast_mut(), 1.5f64);
    let figure: f64 = param(p, c"figure".as_ptr().cast_mut(), 1.4f64);
    let arch: f64 = param(p, c"cathedral".as_ptr().cast_mut(), 0.3f64);
    let ph: f64 = 512.0f64 / (rows as f64);
    let mut joints: [f64; 1024] = [0.0; 1024];
    let mut data: [Board; 1024] = [zeroed::<Board>(); 1024];
    let mut last: i32 = -1i32;
    let mut n: i32 = 0;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let row: i32 = fmin((rows - 1) as f64, floor(q.y / ph)) as i32;
                while last < row {
                    last += 1;
                    n = (if boards <= 0.0f64 {
                        0
                    } else {
                        (fmax(
                            1.0f64,
                            floor(
                                boards * (0.6f64 + mulberry_next(&raw mut rng) * 0.8f64) + 0.5f64,
                            ),
                        ) as i32)
                    });
                    let start: f64 = mulberry_next(&raw mut rng) * 512.0f64;
                    {
                        let mut i: i32 = 0;
                        while i < n {
                            (*(&raw mut joints as *mut f64).offset(i as isize)) = mod_(
                                start
                                    + (512.0f64 / (n as f64))
                                        * ((i as f64)
                                            + (mulberry_next(&raw mut rng) - 0.5f64) * 0.5f64),
                                512.0f64,
                            );
                            i += 1;
                        }
                    }
                    qsort(
                        (&raw mut joints as *mut f64) as *mut c_void,
                        n as usize,
                        size_of::<f64>(),
                        compare_double as *mut c_void,
                    );
                    {
                        let mut i: i32 = 0;
                        while i < n || i == 0 {
                            {
                                (*(&raw mut data as *mut Board).offset(i as isize)).tone = 1.0f64
                                    + (mulberry_next(&raw mut rng) * 2.0f64 - 1.0f64) * variation;
                                (*(&raw mut data as *mut Board).offset(i as isize)).warm =
                                    (mulberry_next(&raw mut rng) - 0.5f64) * variation * 0.4f64;
                                (*(&raw mut data as *mut Board).offset(i as isize)).x =
                                    mulberry_next(&raw mut rng) * 512.0f64;
                                (*(&raw mut data as *mut Board).offset(i as isize)).y =
                                    mulberry_next(&raw mut rng) * 512.0f64;
                            }
                            i += 1;
                        }
                    }
                }
                let y: f64 = q.y - (row as f64) * ph;
                let mut edge: f64 = fmin(y, ph - y);
                let mut bi: i32 = 0;
                if n > 0 {
                    let mut k: i32 = 0;
                    while (k < n && q.x >= (*(&raw mut joints as *mut f64).offset(k as isize))) {
                        k += 1;
                    }
                    bi = if k != 0 { (k - 1) } else { (n - 1) };
                    edge = fmin(
                        edge,
                        fmin(
                            mod_(
                                q.x - (*(&raw mut joints as *mut f64).offset(bi as isize)),
                                512.0f64,
                            ),
                            mod_(
                                (*(&raw mut joints as *mut f64).offset((k % n) as isize)) - q.x,
                                512.0f64,
                            ),
                        ),
                    );
                }
                if edge < jw / 2.0f64 {
                    ink(t, pixel, joint, 1.0f64, 0.05f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let b: Board = *(&raw mut data as *mut Board).offset(bi as isize);
                let grain: f64 = wood(q.x + b.x, y + b.y, seed, rings, figure, arch);
                let f: f64 = sat((edge - jw / 2.0f64) / fmax(bevel, 0.01f64));
                let mut rgb: V3 = mix(dark, c, grain);
                rgb.x *= 1.0f64 + b.warm;
                rgb.z *= 1.0f64 - b.warm;
                ink(
                    t,
                    pixel,
                    rgb,
                    b.tone * (0.84f64 + 0.16f64 * f),
                    0.35f64 + 0.55f64 * f + (grain - 0.5f64) * 0.1f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe fn plank_at(q: V, rows: i32, ratio: i32, cols: i32, chevron: bool) -> Plank {
    if chevron {
        let cw: f64 = 512.0f64 / ((2 * cols) as f64);
        let h: f64 = 512.0f64 / (rows as f64);
        let column: i32 = floor(q.x / cw) as i32;
        let x: f64 = q.x - (column as f64) * cw;
        let tri: f64 = cw - fabs(mod_(q.x, 2.0f64 * cw) - cw);
        let ly: f64 = mod_(q.y - tri, 512.0f64);
        let row: i32 = floor(ly / h) as i32;
        let y: f64 = ly - (row as f64) * h;
        return Plank {
            along: x * sqrt(2.0f64),
            across: y / sqrt(2.0f64),
            edge: fmin(
                fmin(x, cw - x) * sqrt(2.0f64),
                fmin(y, h - y) / sqrt(2.0f64),
            ),
            board: column * rows + row,
        };
    }
    let mut b: Plank = herringbone(q.x / 512.0f64, q.y / 512.0f64, rows, ratio);
    let w: f64 = 512.0f64 / ((((((rows + ratio) - 1) / ratio) * ratio) as f64) * sqrt(2.0f64));
    b.edge *= 512.0f64;
    b.along *= w * (ratio as f64);
    b.across *= w;
    return b;
}

unsafe extern "C" fn pattern_wood(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 12159577u32);
    let dark: V3 = accent(p, c, 0.62f64);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 3877405u32);
    let seed: u32 = (*t).seed;
    let rows: i32 = units0(p, c"rows".as_ptr().cast_mut(), 8);
    let ratio: i32 = units0(p, c"ratio".as_ptr().cast_mut(), 4);
    let cols: i32 = units0(p, c"cols".as_ptr().cast_mut(), 2);
    let rings: i32 = units0(p, c"rings".as_ptr().cast_mut(), 60);
    let chevron: bool = flag(p, c"chevron".as_ptr().cast_mut());
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.12f64);
    let jw: f64 = param(p, c"jointWidth".as_ptr().cast_mut(), 1.6f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let b: Plank = plank_at(texel(t, pixel), rows, ratio, cols, chevron);
                if b.edge < jw / 2.0f64 {
                    ink(t, pixel, joint, 1.0f64, 0.05f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let key: i32 = b.board;
                let f: f64 = 1.0f64 + (hash3(key, 1, seed) * 2.0f64 - 1.0f64) * variation;
                let grain: f64 = wood(
                    b.along + hash3(key, 2, seed) * 512.0f64,
                    b.across + hash3(key, 3, seed) * 512.0f64,
                    seed,
                    rings,
                    1.2f64,
                    0.0f64,
                );
                let a: f64 = sat((b.edge - jw / 2.0f64) / 1.5f64);
                ink(
                    t,
                    pixel,
                    mix(dark, c, grain),
                    f * (0.86f64 + 0.14f64 * a),
                    0.35f64 + 0.55f64 * a,
                );
            }
            pixel += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct UnitHit {
    pub id: i32,
    pub course: i32,
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}
unsafe fn grid_hit(q: V, cols: i32, rows: i32, offset: f64) -> UnitHit {
    let w: f64 = 512.0f64 / (cols as f64);
    let h: f64 = 512.0f64 / (rows as f64);
    let j: i32 = floor(q.y / h) as i32;
    let x: f64 = mod_(q.x - ((j & 1) as f64) * offset * w, 512.0f64);
    let i: i32 = floor(x / w) as i32;
    let left: f64 = x - (i as f64) * w;
    let top: f64 = q.y - (j as f64) * h;
    let row: i32 = ((j % rows) + rows) % rows;
    return UnitHit {
        id: row * cols + (i % cols),
        course: row,
        left: left,
        right: w - left,
        top: top,
        bottom: h - top,
    };
}

unsafe fn unit_edge(u: UnitHit) -> f64 {
    return fmin(fmin(u.left, u.right), fmin(u.top, u.bottom));
}

unsafe fn mortar(t: *mut Tile, pixel: i32, q: V, joint: V3, seed: u32) {
    ink(
        t,
        pixel,
        joint,
        0.93f64
            + (lattice(q.x, q.y, 64, 64, seed) - 0.5f64) * 0.12f64
            + (white(q.x, q.y, seed + 1u32) - 0.5f64) * 0.06f64,
        0.08f64,
    );
}

unsafe extern "C" fn brick_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let painted: bool = flag(p, c"painted".as_ptr().cast_mut());
    let cmu: bool = is(
        p,
        c"surface".as_ptr().cast_mut(),
        c"cmu".as_ptr().cast_mut(),
    );
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 10111543u32);
    let other: V3 = if (painted as i32) != 0 {
        c
    } else {
        accent(p, c, 0.8f64)
    };
    let joint: V3 = if (painted as i32) != 0 {
        times(c, 0.93f64)
    } else {
        shade(p, c"joint".as_ptr().cast_mut(), 12432806u32)
    };
    let seed: u32 = (*t).seed;
    let rows: i32 = units0(p, c"courses".as_ptr().cast_mut(), 12);
    let cols: i32 = units0(p, c"cols".as_ptr().cast_mut(), 4);
    let n: i32 = if (cmu as i32) != 0 { 96 } else { 48 };
    let offset: f64 =
        if (is(p, c"bond".as_ptr().cast_mut(), c"stack".as_ptr().cast_mut()) as i32) != 0 {
            0.0f64
        } else {
            0.5f64
        };
    let jw: f64 = param(p, c"jointWidth".as_ptr().cast_mut(), 5.0f64);
    let variation: f64 = if (painted as i32) != 0 {
        0.015f64
    } else {
        param(p, c"variation".as_ptr().cast_mut(), 0.12f64)
    };
    let flash: f64 = if (painted as i32) != 0 {
        0.0f64
    } else {
        param(p, c"flash".as_ptr().cast_mut(), 0.25f64)
    };
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let u: UnitHit = grid_hit(q, cols, rows, offset);
                let edge: f64 = unit_edge(u)
                    + (lattice(q.x, q.y, 96, 96, seed + 3u32) - 0.5f64)
                        * (if (cmu as i32) != 0 { 1.0f64 } else { 2.4f64 });
                if edge < jw / 2.0f64 {
                    mortar(t, pixel, q, joint, seed);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let rnd: f64 = hash3(u.id, 7, seed);
                let sand: f64 = fbm(q.x, q.y, n, n, 2, seed + 9u32);
                let base: V3 = mix(c, other, hash3(u.id, 8, seed));
                let mut f: f64 = (1.0f64 + (rnd * 2.0f64 - 1.0f64) * variation)
                    * (0.9f64 + 0.2f64 * sand)
                    + (white(q.x, q.y, seed) - 0.5f64)
                        * (if (cmu as i32) != 0 { 0.12f64 } else { 0.07f64 });
                if (cmu as i32) != 0 && white(q.x * 0.5f64, q.y * 0.5f64, seed + 4u32) > 0.94f64 {
                    f *= 0.75f64;
                }
                if flash > 0.0f64 {
                    f *= 1.0f64
                        - flash
                            * (1.0f64
                                - smoothstep(
                                    0.0f64,
                                    0.7f64,
                                    (fmin(u.left, u.right) * (cols as f64)) / 256.0f64,
                                ))
                            * hash3(u.id, 11, seed);
                }
                let a: f64 = sat((edge - jw / 2.0f64) / 3.0f64);
                ink(
                    t,
                    pixel,
                    base,
                    f * (0.86f64 + 0.14f64 * a),
                    0.45f64 + 0.35f64 * a + sand * 0.2f64,
                );
            }
            pixel += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Palette {
    pub colors: [V3; 64],
    pub n: i32,
}
unsafe fn palette_for(p: *mut Json, key: *mut i8, fallback: *mut i8) -> Palette {
    let mut pal: Palette = zeroed::<Palette>();
    let a: *mut Json = get(p, key);
    {
        let mut i: i32 = 0;
        'cycle1: while i < count(a) {
            {
                if (pal.n >= ((size_of::<[V3; 64]>() / size_of::<V3>()) as i32)) {
                    break 'cycle1;
                }
                (*(&raw mut pal.colors as *mut V3).offset({
                    let place = &raw mut pal.n;
                    let old = *place;
                    *place += 1;
                    old
                } as isize)) = tone(color(str(at(a, i)), 8421504u32));
            }
            i += 1;
        }
    }
    let mut src: *mut i8 = if (*str(a) as i32) != 0 {
        str(a)
    } else {
        fallback
    };
    if pal.n == 0 {
        'cycle2: while (!src.is_null()
            && (*src as i32) != 0
            && pal.n < ((size_of::<[V3; 64]>() / size_of::<V3>()) as i32))
        {
            {
                let place = &raw mut src;
                *place = (*place).offset(strspn(src, c" ,#\t".as_ptr().cast_mut()) as isize);
                *place
            };
            let mut end: *mut i8 = null_mut::<i8>();
            let c: u32 = strtoul(src, &raw mut end, 16);
            if end == src {
                break 'cycle2;
            }
            (*(&raw mut pal.colors as *mut V3).offset({
                let place = &raw mut pal.n;
                let old = *place;
                *place += 1;
                old
            } as isize)) = tone(c);
            src = end;
        }
    }
    return pal;
}

unsafe fn pick_color(p: *mut Palette, index: f64) -> V3 {
    return if (*p).n != 0 {
        (*(&raw mut (*p).colors as *mut V3)
            .offset(((floor(fract(index) * ((*p).n as f64)) as i32) % (*p).n) as isize))
    } else {
        V3 {
            x: 0.5f64,
            y: 0.5f64,
            z: 0.5f64,
        }
    };
}

unsafe fn veins(
    x: f64,
    y: f64,
    seed: u32,
    count0: i32,
    warp: f64,
    sharp: f64,
    secondary: f64,
) -> f64 {
    let t: f64 = x / 512.0f64
        + (y / 512.0f64) * (count0 as f64)
        + (fbm(x, y, 3, 3, 5, seed) - 0.5f64) * warp;
    let mut r: f64 = pow(1.0f64 - fabs(sin(3.141592653589793f64 * t)), sharp);
    if secondary > 0.0f64 {
        let t2: f64 = (x / 256.0f64 - (y / 512.0f64) * ((count0 + 1) as f64))
            + (fbm(x, y, 4, 4, 4, seed + 41u32) - 0.5f64) * warp * 1.4f64;
        r = fmax(
            r,
            pow(
                1.0f64 - fabs(sin(3.141592653589793f64 * t2)),
                sharp * 3.0f64,
            ) * secondary,
        );
    }
    return r;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct TileFinish {
    pub kind: *mut i8,
    pub seed: u32,
    pub count: i32,
    pub rings: i32,
    pub warp: f64,
    pub sharp: f64,
    pub vein: V3,
    pub slate: Palette,
}
unsafe fn tile_finish(p: *mut Json, seed: u32, fallback: *mut i8) -> TileFinish {
    let kind: *mut i8 = if (*text(p, c"surface".as_ptr().cast_mut()) as i32) != 0 {
        text(p, c"surface".as_ptr().cast_mut())
    } else {
        fallback
    };
    return TileFinish {
        kind: kind,
        seed: seed,
        count: units0(p, c"veins".as_ptr().cast_mut(), 2),
        rings: units0(p, c"rings".as_ptr().cast_mut(), 40),
        warp: param(p, c"warp".as_ptr().cast_mut(), 2.2f64),
        sharp: fmax(0.01f64, param(p, c"sharp".as_ptr().cast_mut(), 7.0f64)),
        vein: shade(
            p,
            c"vein".as_ptr().cast_mut(),
            (if strcmp(kind, c"wood".as_ptr().cast_mut()) == 0 {
                7032630
            } else {
                9211018
            }) as u32,
        ),
        slate: palette_for(
            p,
            c"palette".as_ptr().cast_mut(),
            c"5f6467 4f5558 6b6559 585d5a".as_ptr().cast_mut(),
        ),
    };
}

unsafe fn tile_surface(f: *mut TileFinish, x: f64, y: f64, base: V3, r: f64, h: *mut f64) -> V3 {
    let seed: u32 = (*f).seed;
    let k: *mut i8 = (*f).kind;
    (*h) = 0.0f64;
    if strcmp(k, c"stone".as_ptr().cast_mut()) == 0 {
        let a: f64 = contrast(fbm(x, y, 5, 5, 4, seed));
        (*h) = (a - 0.5f64) * 0.2f64;
        return times(base, 0.9f64 + a * 0.18f64);
    }
    if strcmp(k, c"travertine".as_ptr().cast_mut()) == 0 {
        let mut a: f64 = 0.88f64
            + (contrast(fbm(x, y, 4, 4, 3, seed)) - 0.5f64) * 0.12f64
            + (fbm(x, y, 2, 18, 3, seed + 3u32) - 0.5f64) * 0.3f64;
        if lattice(x, y, 110, 70, seed + 5u32) > 0.84f64 {
            a *= 0.74f64;
            (*h) = -0.35f64;
        }
        return times(base, a);
    }
    if strcmp(k, c"marble".as_ptr().cast_mut()) == 0 {
        let v0: f64 = veins(x, y, seed, (*f).count, (*f).warp, (*f).sharp, 0.5f64);
        return times(
            mix(base, (*f).vein, v0 * 0.75f64),
            1.0f64 + (fbm(x, y, 3, 3, 3, seed + 9u32) - 0.5f64) * 0.06f64,
        );
    }
    if strcmp(k, c"slate".as_ptr().cast_mut()) == 0 {
        let a: f64 = fbm(x, y, 3, 14, 4, seed);
        (*h) = (a - 0.5f64) * 0.5f64;
        return times(pick_color(&raw mut (*f).slate, r), 0.82f64 + a * 0.38f64);
    }
    if strcmp(k, c"terracotta".as_ptr().cast_mut()) == 0 {
        let a: f64 = contrast(fbm(x, y, 4, 4, 3, seed));
        (*h) = (a - 0.5f64) * 0.2f64;
        return times(
            base,
            0.86f64 + a * 0.22f64 + (white(x, y, seed) - 0.5f64) * 0.05f64,
        );
    }
    if strcmp(k, c"concrete".as_ptr().cast_mut()) == 0 {
        let a: f64 = fbm(x, y, 4, 4, 4, seed);
        (*h) = (a - 0.5f64) * 0.2f64;
        return times(
            base,
            0.92f64 + (a - 0.5f64) * 0.16f64 + (white(x, y, seed) - 0.5f64) * 0.06f64,
        );
    }
    if strcmp(k, c"wood".as_ptr().cast_mut()) == 0 {
        let a: f64 = wood(x, y, seed, (*f).rings, 1.2f64, 0.0f64);
        (*h) = (a - 0.5f64) * 0.15f64;
        return mix((*f).vein, base, a);
    }
    if strcmp(k, c"zellige".as_ptr().cast_mut()) == 0 {
        let a: f64 = contrast(fbm(x + r * 512.0f64, y + r * 131.0f64, 3, 3, 3, seed));
        (*h) = (a - 0.5f64) * 0.4f64;
        return times(base, 0.82f64 + a * 0.3f64);
    }
    return times(
        base,
        0.975f64 + (fbm(x, y, 24, 24, 2, seed) - 0.5f64) * 0.05f64,
    );
}

unsafe extern "C" fn tiled(t: *mut Tile) {
    let subway: bool = strcmp((*t).kind, c"subway".as_ptr().cast_mut()) == 0;
    let checks: bool = strcmp((*t).kind, c"checker".as_ptr().cast_mut()) == 0;
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15921386u32);
    let other: V3 = shade(p, c"color2".as_ptr().cast_mut(), 2894892u32);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 13223097u32);
    let seed: u32 = (*t).seed;
    let cols: i32 = units0(
        p,
        c"cols".as_ptr().cast_mut(),
        if (checks as i32) != 0 { 2 } else { 4 },
    );
    let rows: i32 = units0(
        p,
        c"rows".as_ptr().cast_mut(),
        if (checks as i32) != 0 {
            2
        } else {
            (if (subway as i32) != 0 { 8 } else { 4 })
        },
    );
    let offset: f64 = param(
        p,
        c"offset".as_ptr().cast_mut(),
        if (subway as i32) != 0 { 0.5f64 } else { 0.0f64 },
    );
    let split: f64 = param(p, c"mix".as_ptr().cast_mut(), 0.0f64);
    let jw: f64 = param(
        p,
        c"jointWidth".as_ptr().cast_mut(),
        (if (checks as i32) != 0 {
            2
        } else {
            (if (subway as i32) != 0 { 3 } else { 4 })
        }) as f64,
    );
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.04f64);
    let bevel: f64 = fmax(
        0.01f64,
        param(
            p,
            c"bevel".as_ptr().cast_mut(),
            (if (subway as i32) != 0 { 4 } else { 2 }) as f64,
        ),
    );
    let mut finish: TileFinish = tile_finish(
        p,
        seed,
        if (subway as i32) != 0 {
            c"glazed".as_ptr().cast_mut()
        } else {
            c"plain".as_ptr().cast_mut()
        },
    );
    let checker: bool = option(p, c"checker".as_ptr().cast_mut(), checks);
    let glazed: bool = strcmp(finish.kind, c"glazed".as_ptr().cast_mut()) == 0
        || (flag(p, c"glaze".as_ptr().cast_mut()) as i32) != 0;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let u: UnitHit = grid_hit(q, cols, rows, offset);
                let edge: f64 = unit_edge(u);
                if edge < jw / 2.0f64 {
                    mortar(t, pixel, q, joint, seed);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let mut h: f64 = 0.0;
                let r: f64 = hash3(u.id, 5, seed);
                let a: f64 = sat((edge - jw / 2.0f64) / bevel);
                let alternate: bool = ((if (checker as i32) != 0 {
                    ((((u.id % cols) % 2) != (u.course % 2)) as i32)
                } else {
                    ((split > 0.0f64 && hash3(u.id, 6, seed) < split) as i32)
                }) != 0);
                let rgb: V3 = tile_surface(
                    &raw mut finish,
                    q.x + hash3(u.id, 7, seed) * 512.0f64,
                    q.y + hash3(u.id, 8, seed) * 512.0f64,
                    if (alternate as i32) != 0 { other } else { c },
                    r,
                    &raw mut h,
                );
                let mut f: f64 = 1.0f64 + (r * 2.0f64 - 1.0f64) * variation;
                if glazed {
                    let lit: f64 = if u.top < u.bottom {
                        (if u.left < u.right { 1.0f64 } else { 0.4f64 })
                    } else {
                        (if u.left < u.right { 0.2f64 } else { (-0.6f64) })
                    };
                    f *= 1.0f64 + (1.0f64 - a) * 0.12f64 * lit;
                } else {
                    f *= 0.88f64 + 0.12f64 * a;
                }
                ink(t, pixel, rgb, f, 0.55f64 + 0.35f64 * a + h);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn round_tile(t: *mut Tile) {
    let penny: bool = strcmp((*t).kind, c"penny-tile".as_ptr().cast_mut()) == 0;
    let p: *mut Json = (*t).params;
    let seed: u32 = (*t).seed;
    let mut finish: TileFinish = tile_finish(p, seed, c"plain".as_ptr().cast_mut());
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15987438u32);
    let other: V3 = shade(p, c"color2".as_ptr().cast_mut(), 3815994u32);
    let joint: V3 = shade(
        p,
        c"joint".as_ptr().cast_mut(),
        (if (penny as i32) != 0 {
            12565168
        } else {
            13486528
        }) as u32,
    );
    let pairs: i32 = units0(
        p,
        c"pairs".as_ptr().cast_mut(),
        if (penny as i32) != 0 { 8 } else { 4 },
    );
    let rows: i32 = round(sqrt(3.0f64) * (pairs as f64)) as i32;
    let radius: f64 = 512.0f64 / ((3 * pairs) as f64);
    let rowH: f64 = sqrt(3.0f64) * radius;
    let apothem: f64 = rowH / 2.0f64;
    let size: f64 = fmax(0.01f64, param(p, c"size".as_ptr().cast_mut(), 0.84f64));
    let split: f64 = param(p, c"mix".as_ptr().cast_mut(), 0.0f64);
    let variation: f64 = param(
        p,
        c"variation".as_ptr().cast_mut(),
        if (penny as i32) != 0 {
            0.04f64
        } else {
            0.03f64
        },
    );
    let jw: f64 = param(p, c"jointWidth".as_ptr().cast_mut(), 3.0f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let mut hit: V = zeroed::<V>();
                let y: f64 = (q.y / 512.0f64) * (rows as f64) * rowH;
                let mut best: f64 = f64::INFINITY;
                let mut key: i32 = 0;
                let col: i32 = round(q.x / (1.5f64 * radius)) as i32;
                {
                    let mut i: i32 = col - 1;
                    while i <= col + 1 {
                        {
                            let offset: f64 = if (i & 1) != 0 {
                                (rowH / 2.0f64)
                            } else {
                                0.0f64
                            };
                            let center: i32 = floor((y - offset) / rowH + 0.5f64) as i32;
                            {
                                let mut j: i32 = center - 1;
                                while j <= center + 1 {
                                    {
                                        let d: V = v(
                                            q.x - (i as f64) * 1.5f64 * radius,
                                            y - ((j as f64) * rowH + offset),
                                        );
                                        let dd: f64 = dot(d, d);
                                        if dd < best {
                                            hit = d;
                                            best = dd;
                                            key = ((j + rows) % rows) * (2 * pairs)
                                                + ((i + 2 * pairs) % (2 * pairs));
                                        }
                                    }
                                    j += 1;
                                }
                            }
                        }
                        i += 1;
                    }
                }
                let edge: f64 = apothem
                    - fmax(
                        fabs(hit.y),
                        fabs(hit.x) * (sqrt(3.0f64) / 2.0f64) + fabs(hit.y) * 0.5f64,
                    );
                let d: f64 = sqrt(best);
                let r: f64 = apothem * size;
                if ((if (penny as i32) != 0 {
                    ((d > r) as i32)
                } else {
                    ((edge < jw / 2.0f64) as i32)
                }) != 0)
                {
                    mortar(t, pixel, q, joint, seed);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let base: V3 = if split > 0.0f64 && hash3(key, 4, seed) < split {
                    other
                } else {
                    c
                };
                let f: f64 = 1.0f64 + (hash3(key, 5, seed) * 2.0f64 - 1.0f64) * variation;
                if penny {
                    let a: f64 = sat((r - d) / (r * 0.35f64));
                    let lit: f64 =
                        1.0f64 + (((-hit.x) - hit.y) / (r * 1.4f64)) * 0.1f64 * (1.0f64 - a);
                    ink(
                        t,
                        pixel,
                        base,
                        f * (0.86f64 + 0.14f64 * a) * lit,
                        0.4f64 + 0.5f64 * sqrt(a),
                    );
                } else {
                    let mut h: f64 = 0.0;
                    let a: f64 = sat((edge - jw / 2.0f64) / 3.0f64);
                    let rgb: V3 = tile_surface(
                        &raw mut finish,
                        q.x + hash3(key, 7, seed) * 512.0f64,
                        q.y + hash3(key, 8, seed) * 512.0f64,
                        base,
                        hash3(key, 9, seed),
                        &raw mut h,
                    );
                    ink(
                        t,
                        pixel,
                        rgb,
                        f * (0.88f64 + 0.12f64 * a),
                        0.55f64 + 0.35f64 * a + h,
                    );
                }
            }
            pixel += 1;
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Feature {
    pub id: i32,
    pub point: V,
    pub f1: f64,
    pub r: f64,
    pub edge: f64,
}
unsafe fn feature(q: V, n: i32, m: i32, seed: u32, jitter: f64, stretch: f64) -> Feature {
    let cw: f64 = 512.0f64 / (n as f64);
    let ch: f64 = 512.0f64 / (m as f64);
    let mut best: f64 = f64::INFINITY;
    let ci: i32 = floor(q.x / cw) as i32;
    let cj: i32 = floor(q.y / ch) as i32;
    let mut delta: [V; 9] = [zeroed::<V>(); 9];
    let mut count0: i32 = 0;
    let mut b: i32 = 0;
    let mut hit: Feature = zeroed::<Feature>();
    {
        let mut j: i32 = cj - 1;
        while j <= cj + 1 {
            {
                let y: i32 = ((j % m) + m) % m;
                {
                    let mut i: i32 = ci - 1;
                    while i <= ci + 1 {
                        {
                            let x: i32 = ((i % n) + n) % n;
                            let offset: V = v(
                                (((0.5f64 + (hash3(x, y, seed) - 0.5f64) * jitter) * cw) as f32)
                                    as f64,
                                (((0.5f64 + (hash3(x, y, seed + 1u32) - 0.5f64) * jitter) * ch)
                                    as f32) as f64,
                            );
                            let d: V = sub(q, add(v((i as f64) * cw, (j as f64) * ch), offset));
                            (*(&raw mut delta as *mut V).offset(count0 as isize)) =
                                v(d.x, d.y * stretch);
                            let dd: f64 = dot(
                                *(&raw mut delta as *mut V).offset(count0 as isize),
                                *(&raw mut delta as *mut V).offset(count0 as isize),
                            );
                            if dd < best {
                                best = dd;
                                b = count0;
                                hit.point = d;
                                hit.id = y * n + x;
                                hit.r = (hash3(x, y, seed + 2u32) as f32) as f64;
                            }
                            count0 += 1;
                        }
                        i += 1;
                    }
                }
            }
            j += 1;
        }
    }
    hit.f1 = sqrt(best);
    hit.edge = f64::INFINITY;
    {
        let mut i: i32 = 0;
        while i < 9 {
            if i != b {
                let d: f64 = dist(
                    *(&raw mut delta as *mut V).offset(i as isize),
                    *(&raw mut delta as *mut V).offset(b as isize),
                );
                if d > 1e-06f64 {
                    hit.edge = fmin(
                        hit.edge,
                        (dot(
                            *(&raw mut delta as *mut V).offset(i as isize),
                            *(&raw mut delta as *mut V).offset(i as isize),
                        ) - best)
                            / (2.0f64 * d),
                    );
                }
            }
            i += 1;
        }
    }
    return hit;
}

#[repr(C)]
#[derive(Copy, Clone)]
struct Course {
    pub top: f64,
    pub bottom: f64,
    pub offset: f64,
    pub cuts: [f64; 128],
    pub values: [f64; 128],
    pub n: i32,
}
unsafe fn courses(seed: u32, n: i32, height_var: f64, aspect: f64, width_var: f64) -> *mut Course {
    let mut rng: u32 = rng_state(seed);
    let rows: *mut Course =
        (resize(null_mut::<c_void>(), ((n as usize) * size_of::<Course>())) as *mut Course);
    let mut total: f64 = 0.0f64;
    let mut y: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < n {
            {
                (*rows.offset(i as isize)).bottom = 1.0f64
                    + (mulberry_next(&raw mut rng) * 2.0f64 - 1.0f64)
                        * clamp(height_var, 0.0f64, 0.99f64);
                total += (*rows.offset(i as isize)).bottom;
            }
            i += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < n {
            {
                let r: *mut Course = rows.offset(i as isize);
                (*r).top = y;
                (*r).bottom = if i + 1 == n {
                    512.0f64
                } else {
                    (y + ((*r).bottom / total) * 512.0f64)
                };
                (*r).n = clamp(
                    round(512.0f64 / fmax(4.0f64, ((*r).bottom - y) * aspect)),
                    1.0f64,
                    128.0f64,
                ) as i32;
                let mut sum: f64 = 0.0f64;
                let mut x: f64 = 0.0f64;
                {
                    let mut k: i32 = 0;
                    while k < (*r).n {
                        {
                            (*(&raw mut (*r).cuts as *mut f64).offset(k as isize)) = 1.0f64
                                + (mulberry_next(&raw mut rng) * 2.0f64 - 1.0f64)
                                    * clamp(width_var, 0.0f64, 0.99f64);
                            sum += *(&raw mut (*r).cuts as *mut f64).offset(k as isize);
                        }
                        k += 1;
                    }
                }
                {
                    let mut k: i32 = 0;
                    while k < (*r).n {
                        {
                            let w: f64 = *(&raw mut (*r).cuts as *mut f64).offset(k as isize);
                            (*(&raw mut (*r).cuts as *mut f64).offset(k as isize)) = x;
                            (*(&raw mut (*r).values as *mut f64).offset(k as isize)) =
                                mulberry_next(&raw mut rng);
                            x += (w / sum) * 512.0f64;
                        }
                        k += 1;
                    }
                }
                (*r).offset = mulberry_next(&raw mut rng) * 512.0f64;
                y = (*r).bottom;
            }
            i += 1;
        }
    }
    return rows;
}

unsafe fn course_hit(rows: *mut Course, n: i32, q: V, r: *mut f64) -> UnitHit {
    let mut a: i32 = 0;
    let mut b: i32 = n - 1;
    while a < b {
        let k: i32 = (a + b) / 2;
        if q.y >= (*rows.offset(k as isize)).bottom {
            a = k + 1;
        } else {
            b = k;
        }
    }
    let row: *mut Course = rows.offset(a as isize);
    let x: f64 = mod_(q.x - (*row).offset, 512.0f64);
    let mut i: i32 = 0;
    while (i + 1 < (*row).n && x >= (*(&raw mut (*row).cuts as *mut f64).offset((i + 1) as isize)))
    {
        i += 1;
    }
    (*r) = *(&raw mut (*row).values as *mut f64).offset(i as isize);
    return UnitHit {
        id: a * 64 + i,
        course: a,
        left: x - (*(&raw mut (*row).cuts as *mut f64).offset(i as isize)),
        right: ((if i + 1 < (*row).n {
            (*(&raw mut (*row).cuts as *mut f64).offset((i + 1) as isize))
        } else {
            512.0f64
        }) - x),
        top: q.y - (*row).top,
        bottom: (*row).bottom - q.y,
    };
}

unsafe extern "C" fn cut_stone(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let ledge: bool = strcmp((*t).kind, c"ledgestone".as_ptr().cast_mut()) == 0;
    let seed: u32 = (*t).seed;
    let c: V3 = shade(
        p,
        c"color".as_ptr().cast_mut(),
        (if (ledge as i32) != 0 {
            10326916
        } else {
            12168600
        }) as u32,
    );
    let other: V3 = accent(p, c, 0.82f64);
    let joint: V3 = shade(
        p,
        c"joint".as_ptr().cast_mut(),
        (if (ledge as i32) != 0 {
            2762274
        } else {
            13617339
        }) as u32,
    );
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        if (ledge as i32) != 0 {
            c"a69c8c 8c8273 b2a793 7a7268 9b8a74 c0b7a6"
                .as_ptr()
                .cast_mut()
        } else {
            c"".as_ptr().cast_mut()
        },
    );
    let n: i32 = units0(
        p,
        c"courses".as_ptr().cast_mut(),
        if (ledge as i32) != 0 { 20 } else { 6 },
    );
    let rows: *mut Course = courses(
        seed,
        n,
        if (ledge as i32) != 0 {
            0.45f64
        } else {
            param(p, c"heightVar".as_ptr().cast_mut(), 0.35f64)
        },
        param(
            p,
            c"aspect".as_ptr().cast_mut(),
            if (ledge as i32) != 0 { 7.0f64 } else { 2.2f64 },
        ),
        if (ledge as i32) != 0 {
            0.6f64
        } else {
            param(p, c"widthVar".as_ptr().cast_mut(), 0.45f64)
        },
    );
    let jw: f64 = param(
        p,
        c"jointWidth".as_ptr().cast_mut(),
        (if (ledge as i32) != 0 { 3 } else { 6 }) as f64,
    );
    let rough: f64 = param(p, c"rough".as_ptr().cast_mut(), 1.0f64);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.1f64);
    let pillow: f64 = param(p, c"pillow".as_ptr().cast_mut(), 0.5f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let mut r: f64 = 0.0;
                let u: UnitHit = course_hit(rows, n, q, &raw mut r);
                let wobble: f64 = if (ledge as i32) != 0 {
                    lattice(q.x, q.y, 64, 64, seed)
                } else {
                    fbm(q.x, q.y, 48, 48, 2, seed + 3u32)
                };
                let edge: f64 = unit_edge(u)
                    + (wobble - 0.5f64)
                        * (if (ledge as i32) != 0 {
                            2.0f64
                        } else {
                            (4.0f64 * rough)
                        });
                if edge < jw / 2.0f64 {
                    if ledge {
                        ink(
                            t,
                            pixel,
                            joint,
                            0.9f64 + white(q.x, q.y, seed) * 0.2f64,
                            0.0f64,
                        );
                    } else {
                        mortar(t, pixel, q, joint, seed);
                    }
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let depth: f64 = hash3(u.id, 3, seed);
                if ledge {
                    let base: V3 = mix(c, pick_color(&raw mut pal, r), 0.85f64);
                    let rv: f64 = fbm(q.x, q.y, 8, 30, 3, seed + 5u32);
                    let mut f: f64 = (0.72f64 + 0.36f64 * depth) * (0.85f64 + 0.3f64 * rv);
                    if u.top < jw / 2.0f64 + 2.0f64 {
                        f *= 1.18f64;
                    } else if u.bottom < jw / 2.0f64 + 3.0f64 {
                        f *= 0.7f64;
                    }
                    ink(t, pixel, base, f, 0.25f64 + 0.6f64 * depth + rv * 0.15f64);
                } else {
                    let base: V3 = if pal.n != 0 {
                        pick_color(&raw mut pal, r)
                    } else {
                        mix(c, other, r)
                    };
                    let grain: f64 = contrast(fbm(q.x + r * 512.0f64, q.y, 8, 8, 4, seed + 5u32));
                    let a: f64 = sat((edge - jw / 2.0f64) / 12.0f64);
                    let f: f64 = (1.0f64 + (depth * 2.0f64 - 1.0f64) * variation)
                        * (0.86f64 + 0.24f64 * grain * rough)
                        * (1.0f64 - pillow * 0.25f64 * (1.0f64 - a));
                    ink(
                        t,
                        pixel,
                        base,
                        f,
                        0.3f64 + 0.5f64 * a * (0.5f64 + pillow * 0.5f64) + grain * 0.2f64 * rough,
                    );
                }
            }
            pixel += 1;
        }
    }
    free(rows as *mut c_void);
}

unsafe extern "C" fn field_stone(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 10853000u32);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 13024944u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"a59a88 8f8577 b7ab96 7d776d a89276".as_ptr().cast_mut(),
    );
    let seed: u32 = (*t).seed;
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 6);
    let m: i32 = clamp(
        round((n as f64) * param(p, c"stretch".as_ptr().cast_mut(), 1.25f64)),
        1.0f64,
        4096.0f64,
    ) as i32;
    let jw: f64 = param(p, c"jointWidth".as_ptr().cast_mut(), 9.0f64);
    let pillow: f64 = param(p, c"pillow".as_ptr().cast_mut(), 0.8f64);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.12f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let cell: Feature = feature(q, n, m, seed, 0.8f64, 1.0f64);
                let edge: f64 =
                    cell.edge + (fbm(q.x, q.y, 32, 32, 2, seed + 3u32) - 0.5f64) * 6.0f64;
                if edge < jw / 2.0f64 {
                    mortar(t, pixel, q, joint, seed);
                    (*(*(*t).map).relief.offset(pixel as isize)) = channel(0.02f64) as u8;
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let base: V3 = mix(c, pick_color(&raw mut pal, cell.r), 0.8f64);
                let a: f64 = sat((edge - jw / 2.0f64) / 22.0f64);
                let rv: f64 = contrast(fbm(
                    q.x + cell.r * 512.0f64,
                    q.y + cell.r * 97.0f64,
                    10,
                    10,
                    4,
                    seed + 5u32,
                ));
                let f: f64 = (1.0f64 + (hash3(cell.id, 3, seed) * 2.0f64 - 1.0f64) * variation)
                    * (0.8f64 + 0.25f64 * rv)
                    * (1.0f64 - pillow * 0.3f64 * (1.0f64 - a));
                ink(
                    t,
                    pixel,
                    base,
                    f,
                    0.2f64 + 0.6f64 * sqrt(a) * pillow + rv * 0.2f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn shingles_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let seed: u32 = (*t).seed;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 4539978u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"5b5d61 34353a 6a655c".as_ptr().cast_mut(),
    );
    let n: i32 = units0(p, c"rows".as_ptr().cast_mut(), 8);
    let tabs: i32 = units0(p, c"tabs".as_ptr().cast_mut(), 3);
    let rh: f64 = 512.0f64 / (n as f64);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.1f64);
    let shadow: f64 = param(p, c"shadow".as_ptr().cast_mut(), 0.55f64);
    let rows: *mut Course =
        (if (is(p, c"style".as_ptr().cast_mut(), c"3tab".as_ptr().cast_mut()) as i32) != 0 {
            null_mut::<Course>()
        } else {
            courses(
                seed,
                n,
                0.0f64,
                (512.0f64 / (tabs as f64) / rh) * 0.55f64,
                0.55f64,
            )
        });
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let mut r: f64 = 0.0;
                let u: UnitHit = if !rows.is_null() {
                    course_hit(rows, n, q, &raw mut r)
                } else {
                    grid_hit(q, tabs, n, 0.5f64)
                };
                let gap: bool =
                    fmin(u.left, u.right) < (if !rows.is_null() { 1.2f64 } else { 1.6f64 });
                let lip: f64 = if !rows.is_null() && hash3(u.id, 4, seed) < 0.55f64 {
                    (0.12f64 + hash3(u.id, 5, seed) * 0.3f64)
                } else {
                    0.0f64
                };
                let tint: V3 = pick_color(&raw mut pal, hash3(u.id, 2, seed));
                let base: V3 = mix(c, tint, 0.3f64 + hash3(u.id, 3, seed) * 0.25f64);
                let grain: f64 = white(q.x, q.y, seed);
                let a: f64 = u.top / rh;
                let mut f: f64 = 1.0f64
                    + (hash3(u.id, 1, seed) * 2.0f64 - 1.0f64) * variation
                    + (grain - 0.5f64) * 0.3f64;
                if grain < 0.06f64 {
                    f *= 1.35f64;
                } else if grain > 0.95f64 {
                    f *= 0.6f64;
                }
                if a < 0.14f64 {
                    f *= (1.0f64 - shadow) + (shadow * a) / 0.14f64;
                }
                if lip > 0.0f64 && a > 1.0f64 - lip {
                    f *= 0.66f64;
                }
                if (gap as i32) != 0 && a > 0.14f64 * 0.4f64 {
                    f *= 0.32f64;
                }
                ink(
                    t,
                    pixel,
                    base,
                    f,
                    if (gap as i32) != 0 {
                        0.1f64
                    } else {
                        (0.25f64 + 0.65f64 * a + (grain - 0.5f64) * 0.08f64)
                    },
                );
            }
            pixel += 1;
        }
    }
    free(rows as *mut c_void);
}

unsafe extern "C" fn seam_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 3092788u32);
    let panels: i32 = units0(p, c"panels".as_ptr().cast_mut(), 3);
    let ribs: i32 = clamp(
        round(num(p, c"ribs".as_ptr().cast_mut())),
        0.0f64,
        1024.0f64,
    ) as i32;
    let seam: f64 = param(p, c"seam".as_ptr().cast_mut(), 6.0f64);
    let pw: f64 = 512.0f64 / (panels as f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = mod_(q.x, pw);
                let mut f: f64 = 0.0;
                let mut h: f64 = 0.0;
                if x < seam {
                    f = if x / seam < 0.5f64 { 1.32f64 } else { 0.62f64 };
                    h = 1.0f64;
                } else if x < seam + 3.0f64 {
                    f = 0.8f64;
                    h = 0.2f64;
                } else {
                    let can: f64 = fbm(q.x, q.y, panels * 2, 2, 2, seed);
                    f = 0.96f64 + (can - 0.5f64) * 0.12f64;
                    h = 0.25f64 + can * 0.1f64;
                    if ribs > 0 {
                        let pos: f64 = mod_(x - seam, (pw - seam) / ((ribs + 1) as f64));
                        if pos < 2.0f64 {
                            f *= if pos < 1.0f64 { 1.12f64 } else { 0.88f64 };
                            h = 0.45f64;
                        }
                    }
                }
                f += (fbm(q.x, q.y, 2, 220, 2, seed + 3u32) - 0.5f64) * 0.04f64;
                ink(t, pixel, c, f, h);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn barrel_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 11820860u32);
    let other: V3 = accent(p, c, 1.15f64);
    let cols: i32 = units0(p, c"cols".as_ptr().cast_mut(), 6);
    let rows: i32 = units0(p, c"rows".as_ptr().cast_mut(), 5);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.1f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let u: UnitHit = grid_hit(q, cols, rows, 0.0f64);
                let cap: bool = ((u.id % cols) % 2) == 0;
                let x: f64 = (u.left * (cols as f64)) / 512.0f64;
                let y: f64 = (u.top * (rows as f64)) / 512.0f64;
                let s: f64 = sin(3.141592653589793f64 * x);
                let mut f: f64 = if (cap as i32) != 0 {
                    ((0.62f64 + 0.5f64 * pow(fmax(0.0f64, s), 0.7f64)) - (x - 0.5f64) * 0.25f64)
                } else {
                    (0.55f64 + 0.25f64 * (1.0f64 - s) + (x - 0.5f64) * 0.2f64)
                };
                if y < 0.12f64 {
                    f *= 0.5f64 + (0.5f64 * y) / 0.12f64;
                }
                let base: V3 = mix(c, other, hash3(u.id, 2, seed));
                f *= 1.0f64
                    + (hash3(u.id, 1, seed) * 2.0f64 - 1.0f64) * variation
                    + (fbm(q.x, q.y, 16, 16, 3, seed + 5u32) - 0.5f64) * 0.12f64;
                ink(
                    t,
                    pixel,
                    base,
                    f,
                    if (cap as i32) != 0 {
                        (0.45f64 + 0.55f64 * s)
                    } else {
                        (0.3f64 * (1.0f64 - s))
                    },
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn slate_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 5593438u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"4c5156 5d6166 585560 4f5652 62656a".as_ptr().cast_mut(),
    );
    let rows: i32 = units0(p, c"rows".as_ptr().cast_mut(), 8);
    let cols: i32 = units0(p, c"cols".as_ptr().cast_mut(), 4);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.12f64);
    let rh: f64 = 512.0f64 / (rows as f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let u: UnitHit = grid_hit(
                    v(
                        q.x,
                        q.y + (lattice(q.x, 0.0f64, 48, 1, seed + 2u32) - 0.5f64) * 3.0f64,
                    ),
                    cols,
                    rows,
                    0.5f64,
                );
                let base: V3 = mix(c, pick_color(&raw mut pal, hash3(u.id, 2, seed)), 0.7f64);
                let cleft: f64 = fbm(
                    q.x + hash3(u.id, 9, seed) * 512.0f64,
                    q.y,
                    4,
                    18,
                    4,
                    seed + 5u32,
                );
                let mut f: f64 = (1.0f64 + (hash3(u.id, 1, seed) * 2.0f64 - 1.0f64) * variation)
                    * (0.82f64 + 0.36f64 * cleft);
                let gap: bool = fmin(u.left, u.right) < 1.5f64;
                if u.top < rh * 0.12f64 {
                    f *= 0.45f64 + (0.55f64 * u.top) / (rh * 0.12f64);
                }
                if gap {
                    f *= 0.35f64;
                }
                ink(
                    t,
                    pixel,
                    base,
                    f,
                    if (gap as i32) != 0 {
                        0.05f64
                    } else {
                        (0.25f64 + (0.6f64 * u.top) / rh + cleft * 0.15f64)
                    },
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn shake_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 11041102u32);
    let other: V3 = accent(p, c, 0.7f64);
    let n: i32 = units0(p, c"rows".as_ptr().cast_mut(), 8);
    let weathered: f64 = param(p, c"weathered".as_ptr().cast_mut(), 0.0f64);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.18f64);
    let gap: f64 = param(p, c"gap".as_ptr().cast_mut(), 2.5f64);
    let rh: f64 = 512.0f64 / (n as f64);
    let seed: u32 = (*t).seed;
    let rows: *mut Course = courses(
        seed,
        n,
        0.0f64,
        param(p, c"aspect".as_ptr().cast_mut(), 0.85f64),
        0.6f64,
    );
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let mut r: f64 = 0.0;
                let u: UnitHit = course_hit(rows, n, q, &raw mut r);
                if fmin(u.left, u.right) < gap / 2.0f64 {
                    ink(t, pixel, other, 0.35f64, 0.05f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let streak: f64 = fbm(q.x + r * 512.0f64, q.y, 110, 5, 2, seed + 7u32);
                let mut base: V3 = mix(other, c, 0.35f64 + streak * 0.65f64);
                if weathered > 0.0f64 {
                    base = mix(
                        base,
                        V3 {
                            x: 0.56f64,
                            y: 0.54f64,
                            z: 0.5f64,
                        },
                        weathered * (0.7f64 + hash3(u.id, 6, seed) * 0.3f64),
                    );
                }
                let mut f: f64 = 1.0f64 + (hash3(u.id, 1, seed) * 2.0f64 - 1.0f64) * variation;
                if u.top < rh * 0.16f64 {
                    f *= 0.5f64 + (0.5f64 * u.top) / (rh * 0.16f64);
                }
                if u.bottom < 2.0f64 {
                    f *= 1.12f64;
                }
                ink(
                    t,
                    pixel,
                    base,
                    f,
                    0.2f64 + (0.7f64 * u.top) / rh + streak * 0.1f64,
                );
            }
            pixel += 1;
        }
    }
    free(rows as *mut c_void);
}

unsafe extern "C" fn lap_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15328991u32);
    let seed: u32 = (*t).seed;
    let dutch: bool = is(
        p,
        c"profile".as_ptr().cast_mut(),
        c"dutch".as_ptr().cast_mut(),
    );
    let vinyl: bool = is(
        p,
        c"profile".as_ptr().cast_mut(),
        c"vinyl".as_ptr().cast_mut(),
    );
    let bh: f64 = 512.0f64 / (units0(p, c"boards".as_ptr().cast_mut(), 8) as f64);
    let grain: f64 = param(p, c"grain".as_ptr().cast_mut(), 0.5f64);
    let shadow: f64 = param(p, c"shadow".as_ptr().cast_mut(), 0.5f64);
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let y: f64 = mod_(q.y, bh) / bh;
                let mut f: f64 = 0.0;
                let mut h: f64 = 0.0;
                if ((dutch as i32) != 0 && y < 0.42f64) {
                    let a: f64 = y / 0.42f64;
                    f = 1.0f64
                        - shadow * 0.55f64 * (1.0f64 - smoothstep(0.0f64, 1.0f64, a))
                        - 0.08f64 * sin(3.141592653589793f64 * a);
                    h = 0.15f64 + 0.35f64 * a * a;
                } else {
                    f = if y < 0.13f64 {
                        ((1.0f64 - shadow) + ((0.94f64 - (1.0f64 - shadow)) * y) / 0.13f64)
                    } else {
                        (0.94f64 + 0.08f64 * y)
                    };
                    h = 0.15f64 + 0.8f64 * y;
                }
                if y > 0.965f64 {
                    f *= 1.08f64;
                }
                let g: f64 = fbm(q.x, q.y, 4, 120, 2, seed);
                f += (g - 0.5f64) * 0.09f64 * grain;
                if vinyl {
                    f += (fbm(q.x, q.y, 2, 60, 2, seed + 3u32) - 0.5f64) * 0.04f64;
                }
                ink(t, pixel, c, f, h + (g - 0.5f64) * 0.04f64 * grain);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn batten_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15789800u32);
    let seed: u32 = (*t).seed;
    let pw: f64 = 512.0f64 / (units0(p, c"battens".as_ptr().cast_mut(), 3) as f64);
    let width: f64 = pw * param(p, c"width".as_ptr().cast_mut(), 0.18f64);
    let grain: f64 = param(p, c"grain".as_ptr().cast_mut(), 0.3f64);
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = mod_(q.x, pw);
                let mut f: f64 = 0.97f64;
                let mut h: f64 = 0.35f64;
                if x < width {
                    f = if x < 2.0f64 {
                        1.08f64
                    } else {
                        (if x > width - 3.0f64 { 0.78f64 } else { 1.02f64 })
                    };
                    h = 1.0f64;
                } else if x < width + 5.0f64 {
                    f = 0.8f64 + (0.17f64 * (x - width)) / 5.0f64;
                    h = 0.3f64;
                }
                f += (fbm(q.x, q.y, 110, 4, 2, seed) - 0.5f64) * 0.08f64 * grain;
                ink(t, pixel, c, f, h);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn stucco_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15130577u32);
    let seed: u32 = (*t).seed;
    let cells: i32 = units0(p, c"cells".as_ptr().cast_mut(), 22) * 2;
    let rough: f64 = param(p, c"roughness".as_ptr().cast_mut(), 0.6f64);
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let n: f64 = contrast(fbm_gain(q.x, q.y, cells, cells, 3, seed, 0.55f64));
                let f: f64 = 0.96f64
                    + (fbm(q.x, q.y, 3, 3, 3, seed + 5u32) - 0.5f64) * 0.05f64
                    + (n - 0.5f64) * 0.05f64 * rough
                    + (white(q.x, q.y, seed) - 0.5f64) * 0.06f64;
                ink(
                    t,
                    pixel,
                    c,
                    f,
                    0.3f64 + n * 0.4f64 * rough + smoothstep(0.55f64, 0.85f64, n) * 0.3f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn logs_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 11896400u32);
    let dark: V3 = accent(p, c, 0.62f64);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 14209216u32);
    let seed: u32 = (*t).seed;
    let rows: i32 = units0(p, c"rows".as_ptr().cast_mut(), 6);
    let rh: f64 = 512.0f64 / (rows as f64);
    let chink: f64 = clamp(
        param(p, c"chink".as_ptr().cast_mut(), 0.1f64),
        0.0f64,
        0.99999f64,
    );
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let row: i32 = floor(q.y / rh) as i32;
                let y: f64 = (q.y - (row as f64) * rh) / rh;
                if y < chink / 2.0f64 || y > 1.0f64 - chink / 2.0f64 {
                    mortar(t, pixel, q, joint, seed);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let a: f64 = (y - chink / 2.0f64) / (1.0f64 - chink);
                let h: f64 = fmax(0.0f64, sin(3.141592653589793f64 * a));
                let lit: f64 = 0.55f64 + 0.45f64 * pow(h, 0.6f64) + (0.5f64 - a) * 0.18f64;
                let x: f64 = q.x + hash3(row, 1, seed) * 512.0f64;
                let g: f64 = wood(x, q.y, seed, rows * 5, 2.0f64, 0.0f64);
                let mut f: f64 = lit * (1.0f64 + (hash3(row, 2, seed) - 0.5f64) * 0.12f64);
                if lattice(x, q.y, 6, 80, seed + 11u32) > 0.92f64 {
                    f *= 0.7f64;
                }
                ink(t, pixel, mix(dark, c, g), f, h);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn concrete_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let swept: bool = strcmp((*t).kind, c"broom".as_ptr().cast_mut()) == 0;
    let joints: bool = flag(p, c"joints".as_ptr().cast_mut());
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 12104875u32);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 7170660u32);
    let seed: u32 = (*t).seed;
    let stain: f64 = param(
        p,
        c"stain".as_ptr().cast_mut(),
        if (swept as i32) != 0 { 0.07f64 } else { 0.1f64 },
    );
    let pits: f64 = param(p, c"pits".as_ptr().cast_mut(), 0.5f64);
    let broom: f64 = param(
        p,
        c"broom".as_ptr().cast_mut(),
        (if (swept as i32) != 0 { 1 } else { 0 }) as f64,
    );
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                if ((joints as i32) != 0
                    && (fmin(q.x, 512.0f64 - q.x) < 1.5f64 || fmin(q.y, 512.0f64 - q.y) < 1.5f64))
                {
                    ink(t, pixel, joint, 1.0f64, 0.0f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let m: f64 = fbm(q.x, q.y, 16, 16, 3, seed + 3u32);
                let mut f: f64 = 1.0f64
                    + (fbm(q.x, q.y, 3, 3, 4, seed) - 0.5f64) * stain * 2.0f64
                    + (m - 0.5f64) * 0.06f64
                    + (white(q.x, q.y, seed) - 0.5f64) * 0.06f64;
                let mut h: f64 = 0.5f64 + (m - 0.5f64) * 0.3f64;
                if pits > 0.0f64
                    && lattice(q.x, q.y, 140, 140, seed + 5u32) > 1.0f64 - 0.06f64 * pits
                {
                    f *= 0.8f64;
                    h -= 0.3f64;
                }
                if broom > 0.0f64 {
                    let a: f64 = fbm(q.x, q.y, 2, 230, 2, seed + 7u32);
                    f += (a - 0.5f64) * 0.2f64 * broom;
                    h += (a - 0.5f64) * 0.5f64 * broom;
                }
                ink(t, pixel, c, f, h);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn asphalt_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 4013374u32);
    let aggregate: V3 = shade(p, c"aggregate".as_ptr().cast_mut(), 9407622u32);
    let density: f64 = param(p, c"density".as_ptr().cast_mut(), 0.3f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let cell: Feature = feature(q, 110, 110, seed, 0.8f64, 1.0f64);
                if cell.r < density && cell.edge > 0.8f64 {
                    ink(
                        t,
                        pixel,
                        aggregate,
                        0.7f64 + hash3(cell.id, 2, seed) * 0.5f64,
                        0.7f64,
                    );
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let f: f64 = 0.9f64
                    + (fbm(q.x, q.y, 4, 4, 3, seed + 3u32) - 0.5f64) * 0.2f64
                    + (white(q.x, q.y, seed) - 0.5f64) * 0.12f64;
                ink(
                    t,
                    pixel,
                    c,
                    f,
                    0.35f64 + white(q.x, q.y, seed + 1u32) * 0.2f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn pavers_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 10180675u32);
    let joint: V3 = shade(p, c"joint".as_ptr().cast_mut(), 13352350u32);
    let seed: u32 = (*t).seed;
    let mut pal: Palette = palette_for(p, c"palette".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
    let mut finish: TileFinish = tile_finish(p, seed, c"terracotta".as_ptr().cast_mut());
    let herring: bool = get(p, c"pattern".as_ptr().cast_mut()).is_null()
        || (is(
            p,
            c"pattern".as_ptr().cast_mut(),
            c"herringbone".as_ptr().cast_mut(),
        ) as i32)
            != 0;
    let basket: bool = is(
        p,
        c"pattern".as_ptr().cast_mut(),
        c"basket".as_ptr().cast_mut(),
    );
    let rows: i32 = units0(p, c"rows".as_ptr().cast_mut(), 8);
    let cols: i32 = units0(p, c"cols".as_ptr().cast_mut(), 4);
    let data: *mut Course = (if (is(
        p,
        c"pattern".as_ptr().cast_mut(),
        c"random".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        courses(seed, rows, 0.5f64, 1.3f64, 0.55f64)
    } else {
        null_mut::<Course>()
    });
    let jw: f64 = param(p, c"jointWidth".as_ptr().cast_mut(), 3.5f64);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.12f64);
    let offset: f64 = if (is(
        p,
        c"pattern".as_ptr().cast_mut(),
        c"stack".as_ptr().cast_mut(),
    ) as i32)
        != 0
    {
        0.0f64
    } else {
        0.5f64
    };
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let mut key: i32 = 0;
                let mut edge: f64 = 0.0;
                if herring {
                    let b: Plank = plank_at(q, rows, 2, cols, false);
                    key = b.board;
                    edge = b.edge;
                } else if basket {
                    let b: f64 = 512.0f64 / (cols as f64);
                    let x: i32 = floor(q.x / b) as i32;
                    let y: i32 = floor(q.y / b) as i32;
                    let horiz: bool = ((x + y) % 2) == 0;
                    let l: f64 = if (horiz as i32) != 0 {
                        (q.x - (x as f64) * b)
                    } else {
                        (q.y - (y as f64) * b)
                    };
                    let s: f64 = if (horiz as i32) != 0 {
                        (q.y - (y as f64) * b)
                    } else {
                        (q.x - (x as f64) * b)
                    };
                    let half: i32 = if s < b / 2.0f64 { 0 } else { 1 };
                    key = (y * cols + x) * 2 + half;
                    edge = fmin(
                        fmin(l, b - l),
                        fmin(
                            s - ((half as f64) * b) / 2.0f64,
                            (((half + 1) as f64) * b) / 2.0f64 - s,
                        ),
                    );
                } else {
                    let mut r: f64 = 0.0;
                    let u: UnitHit = if !data.is_null() {
                        course_hit(data, rows, q, &raw mut r)
                    } else {
                        grid_hit(q, cols, rows, offset)
                    };
                    key = u.id;
                    edge = unit_edge(u);
                }
                if edge < jw / 2.0f64 {
                    mortar(t, pixel, q, joint, seed);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let base: V3 = if pal.n != 0 {
                    pick_color(&raw mut pal, hash3(key, 2, seed))
                } else {
                    c
                };
                let a: f64 = sat((edge - jw / 2.0f64) / 4.0f64);
                let mut h: f64 = 0.0;
                let rgb: V3 = tile_surface(
                    &raw mut finish,
                    q.x + hash3(key, 7, seed) * 512.0f64,
                    q.y + hash3(key, 8, seed) * 512.0f64,
                    base,
                    hash3(key, 9, seed),
                    &raw mut h,
                );
                let f: f64 = (1.0f64 + (hash3(key, 1, seed) * 2.0f64 - 1.0f64) * variation)
                    * (0.8f64 + 0.2f64 * a);
                ink(t, pixel, rgb, f, 0.4f64 + 0.45f64 * a + h);
            }
            pixel += 1;
        }
    }
    free(data as *mut c_void);
}

unsafe extern "C" fn gravel_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 10327948u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"a8a196 8a8379 c2bbb0 77716a b09d84 d3cdc2"
            .as_ptr()
            .cast_mut(),
    );
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 60);
    let rr: f64 = (512.0f64 / (n as f64)) * 0.42f64;
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let cell: Feature = feature(q, n, n, seed, 0.85f64, 1.0f64);
                let base: V3 = mix(c, pick_color(&raw mut pal, cell.r), 0.75f64);
                if cell.edge < 1.1f64 {
                    ink(t, pixel, base, 0.28f64, 0.0f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let dome: f64 = sqrt(sat(cell.edge / rr));
                let lit: f64 =
                    1.0f64 + (((-cell.point.x) - cell.point.y) / (rr * 2.5f64)) * 0.35f64;
                ink(
                    t,
                    pixel,
                    base,
                    (0.55f64 + 0.5f64 * dome) * lit * (0.92f64 + white(q.x, q.y, seed) * 0.16f64),
                    dome,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn mulch_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 5913382u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"6b4429 4d3220 7d5434 3f291b 8a6142".as_ptr().cast_mut(),
    );
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 36);
    let third: i32 = if 1 > (n + 1) / 3 { 1 } else { ((n + 1) / 3) };
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let vertical: bool = fbm(q.x, q.y, 4, 4, 2, seed + 5u32) > 0.5f64;
                let uv: V = if (vertical as i32) != 0 {
                    v(q.y, q.x)
                } else {
                    q
                };
                let a: Feature = feature(uv, third, n, seed + (vertical as u32), 0.85f64, 1.0f64);
                let base: V3 = mix(
                    c,
                    pick_color(&raw mut pal, hash3(a.id * 2 + (vertical as i32), 2, seed)),
                    0.8f64,
                );
                if a.edge < 1.4f64 {
                    ink(t, pixel, base, 0.25f64, 0.0f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let b: Feature = feature(q, n, n, seed + 9u32, 0.9f64, 1.0f64);
                let height: f64 = sat(a.edge / 7.0f64);
                let fib: f64 = fbm(uv.x, uv.y, 4, 160, 2, seed + 13u32);
                ink(
                    t,
                    pixel,
                    base,
                    (0.6f64 + 0.4f64 * height) * (0.85f64 + fib * 0.3f64) * (0.9f64 + b.r * 0.2f64),
                    height * 0.8f64 + fib * 0.2f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn grass_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 6261306u32);
    let dry: V3 = accent(p, c, 1.25f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                let w: f64 = white(x, y, seed + 7u32);
                let patch: f64 = fbm(x, y, 3, 3, 4, seed);
                let base: V3 = mix(c, dry, smoothstep(0.5f64, 0.85f64, patch) * 0.08f64);
                let b: f64 = fmax(
                    lattice(x, y, 170, 44, seed + 3u32),
                    lattice(x, y, 60, 190, seed + 5u32),
                );
                let clumps: f64 = fbm(x, y, 24, 24, 3, seed + 9u32);
                ink(
                    t,
                    pixel,
                    base,
                    0.86f64 + 0.16f64 * b + (clumps - 0.5f64) * 0.035f64 + (w - 0.5f64) * 0.08f64,
                    b * 0.7f64 + clumps * 0.3f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn soil_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 8019010u32);
    let other: V3 = accent(p, c, 0.82f64);
    let stone: V3 = V3 {
        x: 0.72f64,
        y: 0.68f64,
        z: 0.62f64,
    };
    let seed: u32 = (*t).seed;
    let pebbles: f64 = param(p, c"pebbles".as_ptr().cast_mut(), 0.25f64);
    let grain: f64 = param(p, c"grain".as_ptr().cast_mut(), 0.14f64);
    let ripples: f64 = param(p, c"ripples".as_ptr().cast_mut(), 0.0f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                if pebbles > 0.0f64 {
                    let cell: Feature = feature(q, 40, 40, seed + 5u32, 0.85f64, 1.0f64);
                    if cell.r < pebbles * 0.35f64 && cell.edge > 1.0f64 {
                        let r: f64 = sat(cell.edge / 4.0f64);
                        ink(
                            t,
                            pixel,
                            mix(c, stone, 0.5f64),
                            0.65f64 + 0.4f64 * r,
                            0.6f64 + 0.4f64 * r,
                        );
                        {
                            pixel += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let m: f64 = contrast(fbm(x, y, 6, 6, 4, seed));
                let mut f: f64 = 0.92f64 + (white(x, y, seed) - 0.5f64) * grain * 2.0f64;
                let mut h: f64 = 0.4f64 + m * 0.3f64;
                if ripples > 0.0f64 {
                    let r: f64 = sin(((y / 512.0f64) * 14.0f64
                        + (fbm(x, y, 3, 3, 3, seed + 9u32) - 0.5f64) * 3.0f64)
                        * 3.141592653589793f64
                        * 2.0f64);
                    f += r * 0.05f64 * ripples;
                    h += r * 0.2f64 * ripples;
                }
                ink(t, pixel, mix(other, c, m), f, h);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn water_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 5083054u32);
    let deep: V3 = accent(p, c, 0.6f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                let w: f64 = fbm(x, y, 4, 4, 4, seed);
                let ripple: f64 = sin(((x / 512.0f64) * 3.0f64
                    + (y / 512.0f64) * 9.0f64
                    + (fbm(x, y, 3, 3, 3, seed + 3u32) - 0.5f64) * 4.0f64)
                    * 3.141592653589793f64
                    * 2.0f64);
                let fine: f64 = fbm(x, y, 12, 12, 3, seed + 7u32) - 0.5f64;
                let glint: f64 = smoothstep(0.6f64, 1.0f64, ripple) * 0.08f64 + fine * 0.08f64;
                ink(
                    t,
                    pixel,
                    mix(deep, c, sat(0.3f64 + w * 0.8f64)),
                    1.0f64 + glint,
                    0.5f64 + ripple * 0.15f64 + fine * 0.4f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn granite_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 2763307u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"8a8780 121212 5a5650 c9c4bb".as_ptr().cast_mut(),
    );
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 110);
    let nb: i32 = if 4 > (n + 2) / 4 { 4 } else { ((n + 2) / 4) };
    let seed: u32 = (*t).seed;
    let flecks: f64 = param(p, c"flecks".as_ptr().cast_mut(), 0.45f64);
    let big: f64 = param(p, c"big".as_ptr().cast_mut(), 0.0f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let w: f64 = white(q.x, q.y, seed) - 0.5f64;
                if big > 0.0f64 {
                    let b: Feature = feature(q, nb, nb, seed + 3u32, 0.9f64, 1.0f64);
                    if b.r < big && b.edge > 1.2f64 {
                        ink(
                            t,
                            pixel,
                            pick_color(&raw mut pal, hash3(b.id, 2, seed)),
                            0.9f64 + hash3(b.id, 3, seed) * 0.2f64 + w * 0.06f64,
                            0.5f64,
                        );
                        {
                            pixel += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let a: Feature = feature(q, n, n, seed, 0.9f64, 1.0f64);
                let base: V3 = if a.r < flecks {
                    pick_color(&raw mut pal, hash3(a.id, 2, seed))
                } else {
                    c
                };
                ink(
                    t,
                    pixel,
                    base,
                    0.88f64 + hash3(a.id, 3, seed) * 0.24f64 + w * 0.05f64,
                    0.5f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn marble_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15724008u32);
    let other: V3 = shade(p, c"color2".as_ptr().cast_mut(), 9342345u32);
    let gold: V3 = shade(p, c"color3".as_ptr().cast_mut(), 11836010u32);
    let seed: u32 = (*t).seed;
    let n: i32 = units0(p, c"veins".as_ptr().cast_mut(), 2);
    let cloud: f64 = param(p, c"cloud".as_ptr().cast_mut(), 0.06f64);
    let warp: f64 = param(p, c"warp".as_ptr().cast_mut(), 2.2f64);
    let sharp: f64 = fmax(0.0f64, param(p, c"sharp".as_ptr().cast_mut(), 8.0f64));
    let secondary: f64 = param(p, c"secondary".as_ptr().cast_mut(), 0.45f64);
    let has_gold: bool =
        (get(p, c"color3".as_ptr().cast_mut()) != (null_mut::<c_void>() as *mut Json));
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                let r: f64 = veins(x, y, seed, n, warp, sharp, secondary);
                let vein: V3 =
                    if (has_gold as i32) != 0 && fbm(x, y, 2, 2, 2, seed + 11u32) > 0.55f64 {
                        gold
                    } else {
                        other
                    };
                ink(
                    t,
                    pixel,
                    mix(c, vein, r * 0.85f64),
                    1.0f64 + (fbm(x, y, 2, 2, 4, seed + 7u32) - 0.5f64) * cloud * 2.0f64,
                    0.5f64 - r * 0.05f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn solid_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let terrazzo: bool = strcmp((*t).kind, c"terrazzo".as_ptr().cast_mut()) == 0;
    let c: V3 = shade(
        p,
        c"color".as_ptr().cast_mut(),
        (if (terrazzo as i32) != 0 {
            15262940
        } else {
            15526371
        }) as u32,
    );
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        if (terrazzo as i32) != 0 {
            c"2f2f2f 8c8a85 c7b9a1 a5523f f6f4ef 6e7d73"
                .as_ptr()
                .cast_mut()
        } else {
            c"bdb8ae 8d8982 f8f7f4".as_ptr().cast_mut()
        },
    );
    let density: f64 = param(
        p,
        c"density".as_ptr().cast_mut(),
        if (terrazzo as i32) != 0 {
            0.5f64
        } else {
            0.25f64
        },
    );
    let big: f64 = param(p, c"big".as_ptr().cast_mut(), 0.18f64);
    let cloud: f64 = param(p, c"cloud".as_ptr().cast_mut(), 0.04f64);
    let n: i32 = units0(
        p,
        c"cells".as_ptr().cast_mut(),
        if (terrazzo as i32) != 0 { 44 } else { 150 },
    );
    let nb: i32 = if 4 > (n + 1) / 3 { 4 } else { ((n + 1) / 3) };
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                if (terrazzo as i32) != 0 && big > 0.0f64 {
                    let b: Feature = feature(q, nb, nb, seed + 3u32, 0.9f64, 1.0f64);
                    if (b.r < big && b.edge > 2.5f64 && b.f1 < (512.0f64 / (nb as f64)) * 0.42f64) {
                        ink(
                            t,
                            pixel,
                            pick_color(&raw mut pal, hash3(b.id, 2, seed)),
                            0.92f64 + hash3(b.id, 3, seed) * 0.16f64,
                            0.5f64,
                        );
                        {
                            pixel += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let a: Feature = feature(q, n, n, seed, 0.9f64, 1.0f64);
                if (a.r < density
                    && (if (terrazzo as i32) != 0 {
                        ((a.edge > 1.6f64) as i32)
                    } else {
                        ((a.f1 < (512.0f64 / (n as f64)) * 0.32f64) as i32)
                    }) != 0)
                {
                    ink(
                        t,
                        pixel,
                        pick_color(&raw mut pal, hash3(a.id, 2, seed)),
                        if (terrazzo as i32) != 0 {
                            (0.9f64 + hash3(a.id, 3, seed) * 0.2f64)
                        } else {
                            1.0f64
                        },
                        0.5f64,
                    );
                } else if terrazzo {
                    let w: f64 = white(q.x, q.y, seed);
                    let base: V3 = if w > 0.97f64 && pal.n != 0 {
                        (*(&raw mut pal.colors as *mut V3)
                            .offset((((w * 1000.0f64) as i32) % pal.n) as isize))
                    } else {
                        c
                    };
                    ink(
                        t,
                        pixel,
                        base,
                        0.97f64 + (fbm(q.x, q.y, 4, 4, 2, seed + 5u32) - 0.5f64) * 0.06f64,
                        0.5f64,
                    );
                } else {
                    ink(
                        t,
                        pixel,
                        c,
                        1.0f64 + (fbm(q.x, q.y, 3, 3, 3, seed + 5u32) - 0.5f64) * cloud * 2.0f64,
                        0.5f64,
                    );
                }
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn carpet_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 12563360u32);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.06f64);
    let pile: f64 = param(p, c"pile".as_ptr().cast_mut(), 0.14f64);
    let berber: bool = is(
        p,
        c"pattern".as_ptr().cast_mut(),
        c"berber".as_ptr().cast_mut(),
    );
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                let tuft: f64 = lattice(x, y, 190, 190, seed + 3u32);
                let mut f: f64 = 1.0f64
                    + (fbm(x, y, 6, 6, 3, seed) - 0.5f64) * variation * 2.0f64
                    + (tuft - 0.5f64) * pile
                    + (white(x, y, seed) - 0.5f64) * pile * 0.6f64;
                if berber {
                    f += sin((x / 512.0f64) * 3.141592653589793f64 * 2.0f64 * 64.0f64)
                        * sin((y / 512.0f64) * 3.141592653589793f64 * 2.0f64 * 96.0f64)
                        * 0.06f64;
                    if white(x, y, seed + 9u32) > 0.93f64 {
                        f *= 0.82f64;
                    }
                }
                ink(t, pixel, c, f, 0.35f64 + tuft * 0.5f64);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn woven_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 12170410u32);
    let other: V3 = accent(p, c, 1.0f64);
    let threads: i32 = units0(p, c"threads".as_ptr().cast_mut(), 96);
    let tp: f64 = 512.0f64 / (threads as f64);
    let slub: f64 = param(p, c"slub".as_ptr().cast_mut(), 0.25f64);
    let variation: f64 = param(p, c"variation".as_ptr().cast_mut(), 0.05f64);
    let twill: bool = is(
        p,
        c"weave".as_ptr().cast_mut(),
        c"twill".as_ptr().cast_mut(),
    );
    let basket: bool = is(
        p,
        c"weave".as_ptr().cast_mut(),
        c"basket".as_ptr().cast_mut(),
    );
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                let i: i32 = floor(x / tp) as i32;
                let j: i32 = floor(y / tp) as i32;
                let wi: i32 = i % threads;
                let wj: i32 = j % threads;
                let warp: bool = ((if (twill as i32) != 0 {
                    ((((wi + wj) % 4) < 2) as i32)
                } else {
                    (if (basket as i32) != 0 {
                        (((((wi >> 1) + (wj >> 1)) % 2) == 0) as i32)
                    } else {
                        ((((wi + wj) % 2) == 0) as i32)
                    })
                }) != 0);
                let s: f64 = sin(3.141592653589793f64
                    * (if (warp as i32) != 0 {
                        ((x - (i as f64) * tp) / tp)
                    } else {
                        ((y - (j as f64) * tp) / tp)
                    }));
                let r: f64 = if (warp as i32) != 0 {
                    lattice((i as f64) * tp, y, threads, 12, seed + 3u32)
                } else {
                    lattice(x, (j as f64) * tp, 12, threads, seed + 5u32)
                };
                let f: f64 = (0.7f64 + 0.32f64 * s)
                    * (1.0f64
                        + (hash3(
                            if (warp as i32) != 0 { wi } else { wj },
                            if (warp as i32) != 0 { 1 } else { 2 },
                            seed,
                        ) - 0.5f64)
                            * variation
                            * 2.0f64)
                    * (1.0f64 + (r - 0.5f64) * slub);
                ink(
                    t,
                    pixel,
                    if (warp as i32) != 0 { c } else { other },
                    f * (1.0f64 + (fbm(x, y, 3, 3, 2, seed + 9u32) - 0.5f64) * 0.06f64),
                    s,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn velvet_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 3104074u32);
    let seed: u32 = (*t).seed;
    let sheen: f64 = param(p, c"sheen".as_ptr().cast_mut(), 0.18f64);
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let m: f64 = fbm(q.x, q.y, 3, 3, 4, seed);
                ink(
                    t,
                    pixel,
                    c,
                    1.0f64
                        + (m - 0.5f64) * sheen * 2.0f64
                        + (white(q.x, q.y, seed) - 0.5f64) * 0.03f64,
                    m,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn leather_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 7029032u32);
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 64);
    let crease: f64 = param(p, c"crease".as_ptr().cast_mut(), 0.5f64);
    let rr: f64 = (512.0f64 / (n as f64)) * 0.45f64;
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let a: Feature = feature(q, n, n, seed, 0.9f64, 1.0f64);
                let m: f64 = sat(a.edge / rr);
                ink(
                    t,
                    pixel,
                    c,
                    (1.0f64 - crease * 0.22f64 * (1.0f64 - m))
                        * (1.0f64 + (fbm(q.x, q.y, 3, 3, 3, seed + 3u32) - 0.5f64) * 0.14f64),
                    sqrt(m),
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn paper_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15525592u32);
    let other: V3 = shade(p, c"color2".as_ptr().cast_mut(), 14076851u32);
    let width: f64 = 512.0f64 / (units0(p, c"stripes".as_ptr().cast_mut(), 6) as f64);
    let ratio: f64 = if (flag(p, c"pinstripe".as_ptr().cast_mut()) as i32) != 0 {
        0.09f64
    } else {
        param(p, c"ratio".as_ptr().cast_mut(), 0.5f64)
    };
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                ink(
                    t,
                    pixel,
                    if mod_(q.x, width) / width < ratio {
                        other
                    } else {
                        c
                    },
                    0.98f64 + (fbm(q.x, q.y, 48, 48, 2, seed) - 0.5f64) * 0.05f64,
                    0.5f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn grasscloth_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 13154712u32);
    let width: f64 = 512.0f64 / (units0(p, c"seams".as_ptr().cast_mut(), 1) as f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let fib: f64 = fbm(q.x, q.y, 2, 170, 3, seed);
                let f: f64 = 0.9f64
                    + (fib - 0.5f64) * 0.35f64
                    + (fbm(q.x, q.y, 1, 24, 2, seed + 3u32) - 0.5f64) * 0.12f64;
                ink(
                    t,
                    pixel,
                    c,
                    if mod_(q.x, width) < 1.5f64 {
                        (f * 0.82f64)
                    } else {
                        f
                    },
                    fib,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn brushed_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 12105392u32);
    let streak: f64 = param(p, c"streak".as_ptr().cast_mut(), 0.1f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let s: f64 = fbm(q.x, q.y, 2, 300, 2, seed);
                ink(
                    t,
                    pixel,
                    c,
                    1.0f64
                        + (s - 0.5f64) * streak * 2.0f64
                        + (white(q.x, q.y, seed) - 0.5f64) * 0.02f64,
                    s,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn spangle_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 11120048u32);
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 9);
    let amount: f64 = param(p, c"contrast".as_ptr().cast_mut(), 0.05f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let a: Feature = feature(q, n, n, seed, 0.85f64, 1.0f64);
                let angle: f64 = a.r * 3.141592653589793f64;
                let feather: f64 =
                    sin((a.point.x * cos(angle) + a.point.y * sin(angle)) * 0.45f64) * 0.025f64;
                ink(
                    t,
                    pixel,
                    c,
                    1.0f64
                        + (a.r - 0.5f64) * amount * 2.0f64
                        + feather
                        + (if a.edge < 0.8f64 { (-0.05f64) } else { 0.0f64 }),
                    0.5f64,
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn foliage_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 5208629u32);
    let mut pal: Palette = palette_for(
        p,
        c"palette".as_ptr().cast_mut(),
        c"4f7a35 3e6a2c 6a8f45 2f5524 7d9c4f".as_ptr().cast_mut(),
    );
    let mut flowers: Palette =
        palette_for(p, c"flowers".as_ptr().cast_mut(), c"".as_ptr().cast_mut());
    let n: i32 = units0(p, c"cells".as_ptr().cast_mut(), 34);
    let nf: i32 = round((n as f64) * 1.4f64) as i32;
    let rr: f64 = (512.0f64 / (n as f64)) * 0.48f64;
    let fr: f64 = (512.0f64 / (nf as f64)) * 0.28f64;
    let density: f64 = param(p, c"density".as_ptr().cast_mut(), 0.35f64);
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                if flowers.n != 0 {
                    let b: Feature = feature(q, nf, nf, seed + 7u32, 0.9f64, 1.0f64);
                    if b.r < density && b.f1 < fr {
                        let m: f64 = 1.0f64 - b.f1 / fr;
                        ink(
                            t,
                            pixel,
                            pick_color(&raw mut flowers, hash3(b.id, 2, seed)),
                            0.75f64 + 0.35f64 * m,
                            0.8f64 + 0.2f64 * m,
                        );
                        {
                            pixel += 1;
                            continue 'cycle1;
                        }
                    }
                }
                let a: Feature = feature(q, n, n, seed, 0.9f64, 1.3f64);
                if a.edge < 1.3f64 {
                    ink(t, pixel, c, 0.3f64, 0.0f64);
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let m: f64 = sat(a.edge / rr);
                let lit: f64 = (0.6f64 + 0.45f64 * sqrt(m)) - (a.point.y / rr) * 0.12f64;
                let vein: f64 = if fabs(a.point.x) < 0.8f64 && m > 0.3f64 {
                    1.12f64
                } else {
                    1.0f64
                };
                ink(
                    t,
                    pixel,
                    mix(c, pick_color(&raw mut pal, a.r), 0.8f64),
                    lit * vein,
                    sqrt(m),
                );
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn bark_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 7230528u32);
    let other: V3 = accent(p, c, 0.5f64);
    let birch: bool = is(
        p,
        c"style".as_ptr().cast_mut(),
        c"birch".as_ptr().cast_mut(),
    );
    let seed: u32 = (*t).seed;
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                if birch {
                    let dark: f64 = smoothstep(0.64f64, 0.72f64, fbm(x, y, 3, 46, 2, seed));
                    ink(
                        t,
                        pixel,
                        mix(c, other, dark * 0.9f64),
                        0.9f64 + fbm(x, y, 2, 6, 3, seed + 3u32) * 0.14f64,
                        0.8f64 - dark * 0.6f64,
                    );
                } else {
                    let r: f64 = contrast(fbm(x, y, 22, 3, 4, seed));
                    let plates: f64 = fbm(x, y, 6, 20, 2, seed + 3u32);
                    let furrow: f64 = smoothstep(0.36f64, 0.2f64, r);
                    ink(
                        t,
                        pixel,
                        mix(c, other, furrow * 0.9f64),
                        (0.82f64 + plates * 0.25f64)
                            * (0.9f64 + fbm(x, y, 64, 8, 2, seed + 7u32) * 0.2f64),
                        (1.0f64 - furrow * 0.9f64) + (plates - 0.5f64) * 0.2f64,
                    );
                }
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn fiber_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 15775920u32);
    let paper_local: bool = is(
        p,
        c"style".as_ptr().cast_mut(),
        c"paper".as_ptr().cast_mut(),
    );
    let wrap: bool = is(p, c"style".as_ptr().cast_mut(), c"wrap".as_ptr().cast_mut());
    let seed: u32 = (*t).seed;
    let w: i32 = if (wrap as i32) != 0 { 70 } else { 24 };
    let h: i32 = if (wrap as i32) != 0 { 10 } else { 6 };
    let oct: i32 = if (wrap as i32) != 0 { 2 } else { 3 };
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let q: V = texel(t, pixel);
                let x: f64 = q.x;
                let y: f64 = q.y;
                if paper_local {
                    let a: f64 = fbm(x, y, 32, 32, 3, seed);
                    ink(t, pixel, c, 0.985f64 + (a - 0.5f64) * 0.05f64, a);
                } else {
                    let m: f64 =
                        (fbm(x, y, w, h, oct, seed) + fbm(x, y, h, w, oct, seed + 3u32)) * 0.5f64;
                    let u: f64 = white(x, y, seed) - 0.5f64;
                    ink(
                        t,
                        pixel,
                        c,
                        if (wrap as i32) != 0 {
                            (0.96f64 + (m - 0.5f64) * 0.16f64 + u * 0.03f64)
                        } else {
                            (0.86f64 + m * 0.28f64 + u * 0.08f64)
                        },
                        m,
                    );
                }
            }
            pixel += 1;
        }
    }
}

// The two patterns originally painted with paths are filled in texture space.
// Blend subpixel scan lines before applying the material tint so relief stays
// independent of the chosen tint.

unsafe fn path_color(c: V3, f: f64) -> u32 {
    return ((((round(sat(c.x * f) * 255.0f64) as u32) << 16)
        | ((round(sat(c.y * f) * 255.0f64) as u32) << 8))
        | (round(sat(c.z * f) * 255.0f64) as u32));
}

unsafe fn path_fill(t: *mut Tile, points: *mut V, count0: i32, col: u32) {
    if count0 < 3 || count0 > 128 {
        return;
    }
    let mut coverage: [f64; 2048] = [0.0; 2048];
    let mut cuts: [f64; 128] = [0.0; 128];
    let mut miny: f64 = (*t).size as f64;
    let mut maxy: f64 = 0.0f64;
    let mut minx: f64 = (*t).size as f64;
    let mut maxx: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                (*points.offset(i as isize)) = mul(*points.offset(i as isize), 1.0f64 / (*t).step);
                minx = fmin(minx, (*points.offset(i as isize)).x);
                maxx = fmax(maxx, (*points.offset(i as isize)).x);
                miny = fmin(miny, (*points.offset(i as isize)).y);
                maxy = fmax(maxy, (*points.offset(i as isize)).y);
            }
            i += 1;
        }
    }
    let left: i32 = fmax(0.0f64, floor(minx)) as i32;
    let right: i32 = fmin((*t).size as f64, ceil(maxx)) as i32;
    if left >= right {
        return;
    }
    {
        let mut j: i32 = fmax(0.0f64, floor(miny)) as i32;
        while ((j as f64) < maxy && j < (*t).size) {
            {
                memset(
                    (&raw mut coverage as *mut f64).offset(left as isize) as *mut c_void,
                    0,
                    (((right - left) as usize) * size_of::<f64>()),
                );
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            let mut nc: i32 = 0;
                            let y: f64 = (j as f64) + ((k as f64) + 0.5f64) * 0.25f64;
                            let mut a: V = *points.offset((count0 - 1) as isize);
                            {
                                let mut i: i32 = 0;
                                while i < count0 {
                                    {
                                        let b: V = *points.offset(i as isize);
                                        if ((a.y > y) as i32) != ((b.y > y) as i32) {
                                            let x: f64 =
                                                a.x + ((y - a.y) * (b.x - a.x)) / (b.y - a.y);
                                            let mut loc: i32 = {
                                                let place = &raw mut nc;
                                                let old = *place;
                                                *place += 1;
                                                old
                                            };
                                            while loc != 0
                                                && (*(&raw mut cuts as *mut f64)
                                                    .offset((loc - 1) as isize))
                                                    > x
                                            {
                                                (*(&raw mut cuts as *mut f64)
                                                    .offset(loc as isize)) = *(&raw mut cuts
                                                    as *mut f64)
                                                    .offset((loc - 1) as isize);
                                                loc -= 1;
                                            }
                                            (*(&raw mut cuts as *mut f64).offset(loc as isize)) = x;
                                        }
                                        a = b;
                                    }
                                    i += 1;
                                }
                            }
                            {
                                let mut i: i32 = 0;
                                while i + 1 < nc {
                                    {
                                        let x0: f64 = fmax(
                                            left as f64,
                                            *(&raw mut cuts as *mut f64).offset(i as isize),
                                        );
                                        let x1: f64 = fmin(
                                            right as f64,
                                            *(&raw mut cuts as *mut f64).offset((i + 1) as isize),
                                        );
                                        {
                                            let mut x: i32 = x0 as i32;
                                            while ((x as f64) < x1) {
                                                *(&raw mut coverage as *mut f64)
                                                    .offset(x as isize) +=
                                                    (fmin(x1, (x + 1) as f64) - fmax(x0, x as f64))
                                                        * 0.25f64;
                                                x += 1;
                                            }
                                        }
                                    }
                                    i += 2;
                                }
                            }
                        }
                        k += 1;
                    }
                }
                let row: *mut u32 = (*(*t).map).pixels.offset((j * (*t).size) as isize);
                {
                    let mut x: i32 = left;
                    while x < right {
                        if (*(&raw mut coverage as *mut f64).offset(x as isize)) > 0.0f64 {
                            (*row.offset(x as isize)) = if (*(&raw mut coverage as *mut f64)
                                .offset(x as isize))
                                >= 1.0f64
                            {
                                col
                            } else {
                                path_color(
                                    mix(
                                        tone(*row.offset(x as isize)),
                                        tone(col),
                                        *(&raw mut coverage as *mut f64).offset(x as isize),
                                    ),
                                    1.0f64,
                                )
                            };
                        }
                        x += 1;
                    }
                }
            }
            j += 1;
        }
    }
}

unsafe fn path_relief(t: *mut Tile) {
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            {
                let c: u32 = *(*(*t).map).pixels.offset(pixel as isize);
                (*(*(*t).map).relief.offset(pixel as isize)) = nearbyint(
                    0.299f64 * (((c >> 16) & 255u32) as f64)
                        + 0.587f64 * (((c >> 8) & 255u32) as f64)
                        + 0.114f64 * ((c & 255u32) as f64),
                ) as u8;
                (*(*(*t).map).pixels.offset(pixel as isize)) =
                    4278190080u32 | rgb_times(c, (*(*t).map).tint);
            }
            pixel += 1;
        }
    }
}

unsafe extern "C" fn osb_tile(t: *mut Tile) {
    let p: *mut Json = (*t).params;
    let c: V3 = shade(p, c"color".as_ptr().cast_mut(), 13149294u32);
    let mut seed: u32 = rng_state((*t).seed);
    let bg: u32 = path_color(c, 0.92f64);
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            (*(*(*t).map).pixels.offset(pixel as isize)) = bg;
            pixel += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 900 {
            {
                let x: f64 = mulberry_next(&raw mut seed) * 512.0f64;
                let y: f64 = mulberry_next(&raw mut seed) * 512.0f64;
                let len: f64 = 40.0f64 + mulberry_next(&raw mut seed) * 90.0f64;
                let width: f64 = 8.0f64 + mulberry_next(&raw mut seed) * 14.0f64;
                let mut angle: f64 = (mulberry_next(&raw mut seed) - 0.5f64) * 1.4f64;
                if mulberry_next(&raw mut seed) >= 0.5f64 {
                    angle += 3.141592653589793f64 / 8.0f64;
                }
                let col: u32 = path_color(c, 0.72f64 + mulberry_next(&raw mut seed) * 0.45f64);
                let axis: V = v(cos(angle), sin(angle));
                let long0: V = mul(axis, len * 0.5f64);
                let side: V = mul(perp(axis), width * 0.5f64);
                {
                    let mut dx: i32 = -512i32;
                    while dx <= 512 {
                        {
                            let mut dy: i32 = -512i32;
                            'cycle4: while dy <= 512 {
                                {
                                    let center: V = add(v(x, y), v(dx as f64, dy as f64));
                                    if center.x < (-len)
                                        || center.x > 512.0f64 + len
                                        || center.y < (-len)
                                        || center.y > 512.0f64 + len
                                    {
                                        {
                                            dy += 512;
                                            continue 'cycle4;
                                        }
                                    }
                                    let a: V = sub(center, long0);
                                    let b: V = add(center, long0);
                                    let mut corners: [V; 4] =
                                        [sub(a, side), sub(b, side), add(b, side), add(a, side)];
                                    path_fill(t, &raw mut corners as *mut V, 4, col);
                                }
                                dy += 512;
                            }
                        }
                        dx += 512;
                    }
                }
            }
            i += 1;
        }
    }
    path_relief(t);
}

unsafe fn oval_path(t: *mut Tile, center: V, w: f64, h: f64, angle: f64, col: u32) {
    let mut outline: [V; 64] = [zeroed::<V>(); 64];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V; 64]>() / size_of::<V>()) as i32)) {
            {
                let a: f64 = ((i as f64)
                    * ((2.0f64 * 3.141592653589793f64)
                        / (((size_of::<[V; 64]>() / size_of::<V>()) as i32) as f64)));
                (*(&raw mut outline as *mut V).offset(i as isize)) =
                    add(center, rotate(v(w * cos(a), h * sin(a)), angle));
            }
            i += 1;
        }
    }
    path_fill(
        t,
        &raw mut outline as *mut V,
        ((size_of::<[V; 64]>() / size_of::<V>()) as i32),
        col,
    );
}

unsafe fn damask_path(t: *mut Tile, center: V, sign: i32, source: *mut V, n: i32, col: u32) {
    let mut outline: [V; 97] = [zeroed::<V>(); 97];
    let mut len: i32 = 0;
    (*(&raw mut outline as *mut V).offset({
        let place = &raw mut len;
        let old = *place;
        *place += 1;
        old
    } as isize)) = *source.offset(0isize);
    {
        let mut i: i32 = 0;
        while i + 3 < n {
            {
                {
                    let mut k: i32 = 1;
                    while k <= 24 {
                        {
                            let f: f64 = (k as f64) / 24.0f64;
                            let r: f64 = 1.0f64 - f;
                            let a: V = add(
                                mul(*source.offset(i as isize), r * r * r),
                                mul(*source.offset((i + 1) as isize), 3.0f64 * r * r * f),
                            );
                            let b: V = add(
                                mul(*source.offset((i + 2) as isize), 3.0f64 * r * f * f),
                                mul(*source.offset((i + 3) as isize), f * f * f),
                            );
                            (*(&raw mut outline as *mut V).offset({
                                let place = &raw mut len;
                                let old = *place;
                                *place += 1;
                                old
                            }
                                as isize)) = add(a, b);
                        }
                        k += 1;
                    }
                }
            }
            i += 3;
        }
    }
    {
        let mut i: i32 = 0;
        while i < len {
            (*(&raw mut outline as *mut V).offset(i as isize)) = add(
                center,
                v(
                    (sign as f64) * (*(&raw mut outline as *mut V).offset(i as isize)).x,
                    (*(&raw mut outline as *mut V).offset(i as isize)).y,
                ),
            );
            i += 1;
        }
    }
    path_fill(t, &raw mut outline as *mut V, len, col);
}

unsafe extern "C" fn damask_tile(t: *mut Tile) {
    static mut center_leaf: [V; 7] = unsafe {
        [
            V {
                x: 0.0f64,
                y: -120i32 as f64,
            },
            V {
                x: 30.0f64,
                y: -80i32 as f64,
            },
            V {
                x: 62.0f64,
                y: -30i32 as f64,
            },
            V {
                x: 46.0f64,
                y: 30.0f64,
            },
            V {
                x: 36.0f64,
                y: 70.0f64,
            },
            V {
                x: 14.0f64,
                y: 96.0f64,
            },
            V {
                x: 0.0f64,
                y: 120.0f64,
            },
        ]
    };
    static mut scroll: [V; 13] = unsafe {
        [
            V {
                x: 40.0f64,
                y: -20i32 as f64,
            },
            V {
                x: 90.0f64,
                y: -70i32 as f64,
            },
            V {
                x: 130.0f64,
                y: -20i32 as f64,
            },
            V {
                x: 110.0f64,
                y: 30.0f64,
            },
            V {
                x: 98.0f64,
                y: 60.0f64,
            },
            V {
                x: 70.0f64,
                y: 56.0f64,
            },
            V {
                x: 72.0f64,
                y: 30.0f64,
            },
            V {
                x: 74.0f64,
                y: 10.0f64,
            },
            V {
                x: 96.0f64,
                y: 12.0f64,
            },
            V {
                x: 92.0f64,
                y: 26.0f64,
            },
            V {
                x: 100.0f64,
                y: -4i32 as f64,
            },
            V {
                x: 70.0f64,
                y: -20i32 as f64,
            },
            V {
                x: 52.0f64,
                y: 4.0f64,
            },
        ]
    };
    static mut bottom: [V; 7] = unsafe {
        [
            V {
                x: 20.0f64,
                y: 96.0f64,
            },
            V {
                x: 60.0f64,
                y: 110.0f64,
            },
            V {
                x: 92.0f64,
                y: 96.0f64,
            },
            V {
                x: 100.0f64,
                y: 70.0f64,
            },
            V {
                x: 80.0f64,
                y: 88.0f64,
            },
            V {
                x: 50.0f64,
                y: 92.0f64,
            },
            V {
                x: 20.0f64,
                y: 84.0f64,
            },
        ]
    };
    let bg: u32 = color(text((*t).params, c"color".as_ptr().cast_mut()), 15262160u32);
    let fg: u32 = color(
        text((*t).params, c"color2".as_ptr().cast_mut()),
        13944744u32,
    );
    {
        let mut pixel: i32 = 0;
        while pixel < (*t).size * (*t).size {
            (*(*(*t).map).pixels.offset(pixel as isize)) = bg;
            pixel += 1;
        }
    }
    {
        let mut i: i32 = 128;
        while i < 512 {
            {
                let mut dx: i32 = -512i32;
                while dx <= 512 {
                    {
                        let mut dy: i32 = -512i32;
                        'cycle4: while dy <= 512 {
                            {
                                let center: V = v((i + dx) as f64, (i + dy) as f64);
                                if (center.x < (-150i32 as f64)
                                    || center.x > 662.0f64
                                    || center.y < (-150i32 as f64)
                                    || center.y > 662.0f64)
                                {
                                    {
                                        dy += 512;
                                        continue 'cycle4;
                                    }
                                }
                                {
                                    let mut sign: i32 = 1;
                                    while sign >= (-1i32) {
                                        {
                                            damask_path(
                                                t,
                                                center,
                                                sign,
                                                &raw mut center_leaf as *mut V,
                                                ((size_of::<[V; 7]>() / size_of::<V>()) as i32),
                                                fg,
                                            );
                                            damask_path(
                                                t,
                                                center,
                                                sign,
                                                &raw mut scroll as *mut V,
                                                ((size_of::<[V; 13]>() / size_of::<V>()) as i32),
                                                fg,
                                            );
                                            damask_path(
                                                t,
                                                center,
                                                sign,
                                                &raw mut bottom as *mut V,
                                                ((size_of::<[V; 7]>() / size_of::<V>()) as i32),
                                                fg,
                                            );
                                            oval_path(
                                                t,
                                                add(center, v((sign * 64) as f64, -96i32 as f64)),
                                                14.0f64,
                                                6.0f64,
                                                (-0.7f64) * (sign as f64),
                                                fg,
                                            );
                                            oval_path(
                                                t,
                                                add(center, v((sign * 118) as f64, 72.0f64)),
                                                12.0f64,
                                                5.0f64,
                                                0.6f64 * (sign as f64),
                                                fg,
                                            );
                                        }
                                        sign -= 2;
                                    }
                                }
                                oval_path(
                                    t,
                                    add(center, v(0.0f64, -136i32 as f64)),
                                    9.0f64,
                                    9.0f64,
                                    0.0f64,
                                    fg,
                                );
                                oval_path(
                                    t,
                                    add(center, v(0.0f64, 4.0f64)),
                                    12.0f64,
                                    40.0f64,
                                    0.0f64,
                                    bg,
                                );
                            }
                            dy += 512;
                        }
                    }
                    dx += 512;
                }
            }
            i += 256;
        }
    }
    path_relief(t);
}

#[repr(C)]
#[derive(Copy, Clone)]
struct GeneratorsRecord1416 {
    pub id: *mut i8,
    pub draw: *mut c_void,
    pub seed: i32,
}
static mut generators: [GeneratorsRecord1416; 47] = unsafe {
    [
        GeneratorsRecord1416 {
            id: c"wood-grain".as_ptr().cast_mut(),
            draw: grain_tile as *mut c_void,
            seed: 3,
        },
        GeneratorsRecord1416 {
            id: c"wood-planks".as_ptr().cast_mut(),
            draw: planks_tile as *mut c_void,
            seed: 7,
        },
        GeneratorsRecord1416 {
            id: c"herringbone".as_ptr().cast_mut(),
            draw: pattern_wood as *mut c_void,
            seed: 5,
        },
        GeneratorsRecord1416 {
            id: c"osb".as_ptr().cast_mut(),
            draw: osb_tile as *mut c_void,
            seed: 191,
        },
        GeneratorsRecord1416 {
            id: c"damask".as_ptr().cast_mut(),
            draw: damask_tile as *mut c_void,
            seed: 0,
        },
        GeneratorsRecord1416 {
            id: c"brushed".as_ptr().cast_mut(),
            draw: brushed_tile as *mut c_void,
            seed: 167,
        },
        GeneratorsRecord1416 {
            id: c"spangle".as_ptr().cast_mut(),
            draw: spangle_tile as *mut c_void,
            seed: 173,
        },
        GeneratorsRecord1416 {
            id: c"foliage".as_ptr().cast_mut(),
            draw: foliage_tile as *mut c_void,
            seed: 179,
        },
        GeneratorsRecord1416 {
            id: c"bark".as_ptr().cast_mut(),
            draw: bark_tile as *mut c_void,
            seed: 181,
        },
        GeneratorsRecord1416 {
            id: c"fiber".as_ptr().cast_mut(),
            draw: fiber_tile as *mut c_void,
            seed: 193,
        },
        GeneratorsRecord1416 {
            id: c"terrazzo".as_ptr().cast_mut(),
            draw: solid_tile as *mut c_void,
            seed: 127,
        },
        GeneratorsRecord1416 {
            id: c"speckle".as_ptr().cast_mut(),
            draw: solid_tile as *mut c_void,
            seed: 131,
        },
        GeneratorsRecord1416 {
            id: c"carpet".as_ptr().cast_mut(),
            draw: carpet_tile as *mut c_void,
            seed: 137,
        },
        GeneratorsRecord1416 {
            id: c"fabric".as_ptr().cast_mut(),
            draw: woven_tile as *mut c_void,
            seed: 139,
        },
        GeneratorsRecord1416 {
            id: c"velvet".as_ptr().cast_mut(),
            draw: velvet_tile as *mut c_void,
            seed: 149,
        },
        GeneratorsRecord1416 {
            id: c"leather".as_ptr().cast_mut(),
            draw: leather_tile as *mut c_void,
            seed: 151,
        },
        GeneratorsRecord1416 {
            id: c"wallpaper-stripes".as_ptr().cast_mut(),
            draw: paper_tile as *mut c_void,
            seed: 157,
        },
        GeneratorsRecord1416 {
            id: c"grasscloth".as_ptr().cast_mut(),
            draw: grasscloth_tile as *mut c_void,
            seed: 163,
        },
        GeneratorsRecord1416 {
            id: c"mulch".as_ptr().cast_mut(),
            draw: mulch_tile as *mut c_void,
            seed: 97,
        },
        GeneratorsRecord1416 {
            id: c"grass".as_ptr().cast_mut(),
            draw: grass_tile as *mut c_void,
            seed: 101,
        },
        GeneratorsRecord1416 {
            id: c"soil".as_ptr().cast_mut(),
            draw: soil_tile as *mut c_void,
            seed: 103,
        },
        GeneratorsRecord1416 {
            id: c"water".as_ptr().cast_mut(),
            draw: water_tile as *mut c_void,
            seed: 107,
        },
        GeneratorsRecord1416 {
            id: c"granite".as_ptr().cast_mut(),
            draw: granite_tile as *mut c_void,
            seed: 109,
        },
        GeneratorsRecord1416 {
            id: c"marble".as_ptr().cast_mut(),
            draw: marble_tile as *mut c_void,
            seed: 113,
        },
        GeneratorsRecord1416 {
            id: c"concrete".as_ptr().cast_mut(),
            draw: concrete_tile as *mut c_void,
            seed: 73,
        },
        GeneratorsRecord1416 {
            id: c"broom".as_ptr().cast_mut(),
            draw: concrete_tile as *mut c_void,
            seed: 73,
        },
        GeneratorsRecord1416 {
            id: c"asphalt".as_ptr().cast_mut(),
            draw: asphalt_tile as *mut c_void,
            seed: 79,
        },
        GeneratorsRecord1416 {
            id: c"pavers".as_ptr().cast_mut(),
            draw: pavers_tile as *mut c_void,
            seed: 83,
        },
        GeneratorsRecord1416 {
            id: c"gravel".as_ptr().cast_mut(),
            draw: gravel_tile as *mut c_void,
            seed: 89,
        },
        GeneratorsRecord1416 {
            id: c"lap-siding".as_ptr().cast_mut(),
            draw: lap_tile as *mut c_void,
            seed: 59,
        },
        GeneratorsRecord1416 {
            id: c"board-batten".as_ptr().cast_mut(),
            draw: batten_tile as *mut c_void,
            seed: 61,
        },
        GeneratorsRecord1416 {
            id: c"stucco".as_ptr().cast_mut(),
            draw: stucco_tile as *mut c_void,
            seed: 67,
        },
        GeneratorsRecord1416 {
            id: c"log".as_ptr().cast_mut(),
            draw: logs_tile as *mut c_void,
            seed: 71,
        },
        GeneratorsRecord1416 {
            id: c"shingles".as_ptr().cast_mut(),
            draw: shingles_tile as *mut c_void,
            seed: 37,
        },
        GeneratorsRecord1416 {
            id: c"standing-seam".as_ptr().cast_mut(),
            draw: seam_tile as *mut c_void,
            seed: 41,
        },
        GeneratorsRecord1416 {
            id: c"barrel-tile".as_ptr().cast_mut(),
            draw: barrel_tile as *mut c_void,
            seed: 43,
        },
        GeneratorsRecord1416 {
            id: c"slate".as_ptr().cast_mut(),
            draw: slate_tile as *mut c_void,
            seed: 47,
        },
        GeneratorsRecord1416 {
            id: c"cedar-shake".as_ptr().cast_mut(),
            draw: shake_tile as *mut c_void,
            seed: 53,
        },
        GeneratorsRecord1416 {
            id: c"ashlar".as_ptr().cast_mut(),
            draw: cut_stone as *mut c_void,
            seed: 23,
        },
        GeneratorsRecord1416 {
            id: c"ledgestone".as_ptr().cast_mut(),
            draw: cut_stone as *mut c_void,
            seed: 31,
        },
        GeneratorsRecord1416 {
            id: c"fieldstone".as_ptr().cast_mut(),
            draw: field_stone as *mut c_void,
            seed: 29,
        },
        GeneratorsRecord1416 {
            id: c"tile-grid".as_ptr().cast_mut(),
            draw: tiled as *mut c_void,
            seed: 11,
        },
        GeneratorsRecord1416 {
            id: c"checker".as_ptr().cast_mut(),
            draw: tiled as *mut c_void,
            seed: 11,
        },
        GeneratorsRecord1416 {
            id: c"subway".as_ptr().cast_mut(),
            draw: tiled as *mut c_void,
            seed: 11,
        },
        GeneratorsRecord1416 {
            id: c"hex-tile".as_ptr().cast_mut(),
            draw: round_tile as *mut c_void,
            seed: 13,
        },
        GeneratorsRecord1416 {
            id: c"penny-tile".as_ptr().cast_mut(),
            draw: round_tile as *mut c_void,
            seed: 17,
        },
        GeneratorsRecord1416 {
            id: c"brick".as_ptr().cast_mut(),
            draw: brick_tile as *mut c_void,
            seed: 19,
        },
    ]
};
#[no_mangle]
pub unsafe extern "C" fn generator_seed(key: *mut i8) -> i32 {
    {
        let mut i: i32 = 0;
        while (i
            < ((size_of::<[GeneratorsRecord1416; 47]>() / size_of::<GeneratorsRecord1416>())
                as i32))
        {
            if strcmp(
                key,
                (*(&raw mut generators as *mut GeneratorsRecord1416).offset(i as isize)).id,
            ) == 0
            {
                return (*(&raw mut generators as *mut GeneratorsRecord1416).offset(i as isize))
                    .seed;
            }
            i += 1;
        }
    }
    return 0;
}

#[no_mangle]
pub unsafe extern "C" fn generate_texture(map: *mut MaterialMap, pixels: i32) -> bool {
    if map.is_null()
        || pixels < 1
        || pixels > 2048
        || !(*map).pixels.is_null()
        || !(*map).relief.is_null()
    {
        return false;
    }
    let key: *mut i8 = text((*map).def, c"texture".as_ptr().cast_mut());
    {
        let mut i: i32 = 0;
        'cycle1: while (i
            < ((size_of::<[GeneratorsRecord1416; 47]>() / size_of::<GeneratorsRecord1416>())
                as i32))
        {
            {
                if !(strcmp(
                    key,
                    (*(&raw mut generators as *mut GeneratorsRecord1416).offset(i as isize)).id,
                ) == 0)
                {
                    {
                        i += 1;
                        continue 'cycle1;
                    }
                }
                let info: *mut Json =
                    get(get(app.lib.data, c"generators".as_ptr().cast_mut()), key);
                let params: *mut Json = get((*map).def, c"textureParams".as_ptr().cast_mut());
                let mut p: *mut Json = copy(if !params.is_null() {
                    params
                } else {
                    get(info, c"defaults".as_ptr().cast_mut())
                });
                if p.is_null() {
                    p = node(OBJECT);
                }
                let catalog: bool = get(
                    get(app.lib.data, c"materials".as_ptr().cast_mut()),
                    id((*map).def),
                ) == (*map).def;
                if (!catalog || params.is_null())
                    && (*text((*map).def, c"color".as_ptr().cast_mut()) as i32) != 0
                {
                    setstr(
                        p,
                        c"color".as_ptr().cast_mut(),
                        text((*map).def, c"color".as_ptr().cast_mut()),
                    );
                }
                if (*text(info, c"accent".as_ptr().cast_mut()) as i32) != 0
                    && (*text((*map).def, c"accent".as_ptr().cast_mut()) as i32) != 0
                {
                    setstr(
                        p,
                        text(info, c"accent".as_ptr().cast_mut()),
                        text((*map).def, c"accent".as_ptr().cast_mut()),
                    );
                }
                let mut t: Tile = Tile {
                    map: map,
                    params: p,
                    kind: key,
                    size: pixels,
                    step: 512.0f64 / (pixels as f64),
                    seed: tile_seed(
                        p,
                        (*(&raw mut generators as *mut GeneratorsRecord1416).offset(i as isize))
                            .seed,
                    ),
                };
                (*map).width = {
                    let value = pixels;
                    (*map).height = value;
                    value
                };
                (*map).pixels = (resize(
                    null_mut::<c_void>(),
                    ((pixels as usize) * (pixels as usize) * size_of::<u32>()),
                ) as *mut u32);
                (*map).relief = (resize(null_mut::<c_void>(), (pixels as usize) * (pixels as usize))
                    as *mut u8);
                transmute::<*mut c_void, unsafe extern "C" fn(*mut Tile)>(
                    (*(&raw mut generators as *mut GeneratorsRecord1416).offset(i as isize)).draw,
                )(&raw mut t);
                drop(p);
                return true;
            }
            i += 1;
        }
    }
    return false;
}
