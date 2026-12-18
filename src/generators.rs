use crate::*;
use std::cmp::Ordering;
use std::ffi::CStr;

/// One generator run. Every pattern reads its settings through a read-only
/// view and writes only to the two owned output buffers, so the drawing code
/// needs no raw pointers.
struct Tile<'a> {
    params: PlanRef<'a>,
    kind: &'a CStr,
    size: i32,
    step: f64,
    seed: u32,
    tint: u32,
    /// `size * size` texels, row major.
    pixels: &'a mut [u32],
    relief: &'a mut [u8],
}

impl Tile<'_> {
    fn palette(&self, key: &CStr, fallback: &CStr) -> Palette {
        palette_for(self.params, key, fallback)
    }
}

// Read-only lookups for drawing code. These shadow the raw tree helpers from
// the crate, so every pattern below goes through `PlanRef`.

fn get<'a>(p: PlanRef<'a>, key: &CStr) -> PlanRef<'a> {
    p.field(key)
}

fn text<'a>(p: PlanRef<'a>, key: &CStr) -> &'a CStr {
    p.text(key)
}

fn number(p: PlanRef<'_>, key: &CStr, fallback: f64) -> f64 {
    p.number(key, fallback)
}

fn option(p: PlanRef<'_>, key: &CStr, fallback: bool) -> bool {
    p.option(key, fallback)
}

fn flag(p: PlanRef<'_>, key: &CStr) -> bool {
    p.flag(key)
}

fn num(p: PlanRef<'_>, key: &CStr) -> f64 {
    p.num(key)
}

fn is(p: PlanRef<'_>, key: &CStr, value: &CStr) -> bool {
    p.text(key) == value
}

fn color(hex: &CStr, fallback: u32) -> u32 {
    crate::scene::parse_color(hex.to_bytes(), true).unwrap_or(fallback)
}

fn texel(t: &Tile, index: i32) -> V {
    return v(
        (((index % t.size) as f64) + 0.5f64) * t.step,
        (((index / t.size) as f64) + 0.5f64) * t.step,
    );
}

fn sat(x: f64) -> f64 {
    return clamp(x, 0.0f64, 1.0f64);
}

fn fract(x: f64) -> f64 {
    return x - floor(x);
}

fn mod_(x: f64, d: f64) -> f64 {
    return fmod(fmod(x, d) + d, d);
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t: f64 = sat((x - a) / (b - a));
    return t * t * (3.0f64 - 2.0f64 * t);
}

fn units0(p: PlanRef<'_>, key: &CStr, fallback: i32) -> i32 {
    return clamp(
        floor(number(p, key, fallback as f64) + 0.5f64),
        1.0f64,
        1024.0f64,
    ) as i32;
}

fn tile_seed(p: PlanRef<'_>, fallback: i32) -> u32 {
    return clamp(
        floor(p.number(c"seed", fallback as f64) + 0.5f64),
        1.0f64,
        2147483647.0f64,
    ) as u32;
}

fn param(p: PlanRef<'_>, key: &CStr, fallback: f64) -> f64 {
    return clamp(number(p, key, fallback), -4096i32 as f64, 4096.0f64);
}

fn tone(c: u32) -> V3 {
    return V3 {
        x: (((c >> 16) & 255u32) as f64) / 255.0f64,
        y: (((c >> 8) & 255u32) as f64) / 255.0f64,
        z: ((c & 255u32) as f64) / 255.0f64,
    };
}

fn shade(p: PlanRef<'_>, key: &CStr, fallback: u32) -> V3 {
    return tone(color(text(p, key), fallback));
}

fn accent(p: PlanRef<'_>, base: V3, f: f64) -> V3 {
    return if !text(p, c"color2").is_empty() {
        shade(p, c"color2", 0u32)
    } else {
        times(base, f)
    };
}

fn mix(a: V3, b: V3, w: f64) -> V3 {
    return plus(a, times(plus(b, times(a, -1i32 as f64)), w));
}

fn channel(a: f64) -> u32 {
    return nearbyint(sat(a) * 255.0f64) as u32;
}

fn ink(t: &mut Tile, i: i32, c: V3, f: f64, h: f64) {
    let rgb: u32 = ((channel(c.x * f) << 16) | (channel(c.y * f) << 8)) | channel(c.z * f);
    t.pixels[i as usize] = 4278190080u32 | rgb_times(rgb, t.tint);
    t.relief[i as usize] = channel(h) as u8;
}

fn rng_state(seed: u32) -> u32 {
    let r: u32 = fmod((seed as f64) * 2654435761.0f64, 4294967296.0f64) as u32;
    return if r != 0 { r } else { 1u32 };
}

// Evaluate the four wrapped lattice entries directly. This bounds working
// storage even for the highest octaves of a fine fabric.

fn lattice(u: f64, y: f64, cols: i32, rows: i32, seed: u32) -> f64 {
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

fn fbm_gain(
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

fn fbm(x: f64, y: f64, cols: i32, rows: i32, oct: i32, seed: u32) -> f64 {
    return fbm_gain(x, y, cols, rows, oct, seed, 0.5f64);
}

fn contrast(x: f64) -> f64 {
    return sat(0.5f64 + (x - 0.5f64) * 2.2f64);
}

fn white(x: f64, y: f64, seed: u32) -> f64 {
    return hash3(floor(x * 1.7f64) as i32, floor(y * 1.7f64) as i32, seed);
}

fn wood(x: f64, y: f64, seed: u32, rings: i32, figure: f64, cathedral: f64) -> f64 {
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

fn grain_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 12159577u32);
    let dark: V3 = accent(p, c, 0.6f64);
    let seed: u32 = t.seed;
    let rings: i32 = units0(p, c"rings", 34);
    let vertical: bool = option(p, c"vertical", true);
    let figure: f64 = param(p, c"figure", 1.2f64);
    let arch: f64 = param(p, c"cathedral", 0.0f64);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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
#[derive(Copy, Clone, Default)]
struct Board {
    pub tone: f64,
    pub warm: f64,
    pub x: f64,
    pub y: f64,
}
fn planks_tile(t: &mut Tile) {
    let p = t.params;
    let base: f64 = param(p, c"base", 0.0f64);
    let fallback: V3 = if !get(p, c"base").is_null() {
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
    let c: V3 = if !get(p, c"color").is_null() {
        shade(p, c"color", 12619872u32)
    } else {
        fallback
    };
    let dark: V3 = accent(p, c, 0.62f64);
    let joint: V3 = shade(p, c"joint", 3877405u32);
    let seed: u32 = t.seed;
    let mut rng: u32 = rng_state(seed);
    let rows: i32 = units0(p, c"rows", units0(p, c"planks", 16));
    let rings: i32 = units0(p, c"rings", rows * 4);
    let variation: f64 = param(p, c"variation", 0.12f64);
    let boards: f64 = clamp(param(p, c"boards", 1.6f64), 0.0f64, 512.0f64);
    let jw: f64 = param(p, c"jointWidth", 1.6f64);
    let bevel: f64 = param(p, c"bevel", 1.5f64);
    let figure: f64 = param(p, c"figure", 1.4f64);
    let arch: f64 = param(p, c"cathedral", 0.3f64);
    let ph: f64 = 512.0f64 / (rows as f64);
    let mut joints: [f64; 1024] = [0.0; 1024];
    let mut data: [Board; 1024] = [Board::default(); 1024];
    let mut last: i32 = -1i32;
    let mut n: i32 = 0;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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
                            floor(boards * (0.6f64 + mulberry_next(&mut rng) * 0.8f64) + 0.5f64),
                        ) as i32)
                    });
                    let start: f64 = mulberry_next(&mut rng) * 512.0f64;
                    {
                        let mut i: i32 = 0;
                        while i < n {
                            joints[i as usize] = mod_(
                                start
                                    + (512.0f64 / (n as f64))
                                        * ((i as f64)
                                            + (mulberry_next(&mut rng) - 0.5f64) * 0.5f64),
                                512.0f64,
                            );
                            i += 1;
                        }
                    }
                    // The comparator matches the original `qsort` callback,
                    // which ranks unordered values as equal.
                    joints[..n as usize]
                        .sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
                    {
                        let mut i: i32 = 0;
                        while i < n || i == 0 {
                            {
                                data[i as usize].tone = 1.0f64
                                    + (mulberry_next(&mut rng) * 2.0f64 - 1.0f64) * variation;
                                data[i as usize].warm =
                                    (mulberry_next(&mut rng) - 0.5f64) * variation * 0.4f64;
                                data[i as usize].x = mulberry_next(&mut rng) * 512.0f64;
                                data[i as usize].y = mulberry_next(&mut rng) * 512.0f64;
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
                    while (k < n && q.x >= joints[k as usize]) {
                        k += 1;
                    }
                    bi = if k != 0 { (k - 1) } else { (n - 1) };
                    edge = fmin(
                        edge,
                        fmin(
                            mod_(q.x - joints[bi as usize], 512.0f64),
                            mod_(joints[(k % n) as usize] - q.x, 512.0f64),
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
                let b: Board = data[bi as usize];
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

fn plank_at(q: V, rows: i32, ratio: i32, cols: i32, chevron: bool) -> Plank {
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

fn pattern_wood(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 12159577u32);
    let dark: V3 = accent(p, c, 0.62f64);
    let joint: V3 = shade(p, c"joint", 3877405u32);
    let seed: u32 = t.seed;
    let rows: i32 = units0(p, c"rows", 8);
    let ratio: i32 = units0(p, c"ratio", 4);
    let cols: i32 = units0(p, c"cols", 2);
    let rings: i32 = units0(p, c"rings", 60);
    let chevron: bool = flag(p, c"chevron");
    let variation: f64 = param(p, c"variation", 0.12f64);
    let jw: f64 = param(p, c"jointWidth", 1.6f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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
fn grid_hit(q: V, cols: i32, rows: i32, offset: f64) -> UnitHit {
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

fn unit_edge(u: UnitHit) -> f64 {
    return fmin(fmin(u.left, u.right), fmin(u.top, u.bottom));
}

fn mortar(t: &mut Tile, pixel: i32, q: V, joint: V3, seed: u32) {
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

fn brick_tile(t: &mut Tile) {
    let p = t.params;
    let painted: bool = flag(p, c"painted");
    let cmu: bool = is(p, c"surface", c"cmu");
    let c: V3 = shade(p, c"color", 10111543u32);
    let other: V3 = if (painted as i32) != 0 {
        c
    } else {
        accent(p, c, 0.8f64)
    };
    let joint: V3 = if (painted as i32) != 0 {
        times(c, 0.93f64)
    } else {
        shade(p, c"joint", 12432806u32)
    };
    let seed: u32 = t.seed;
    let rows: i32 = units0(p, c"courses", 12);
    let cols: i32 = units0(p, c"cols", 4);
    let n: i32 = if (cmu as i32) != 0 { 96 } else { 48 };
    let offset: f64 = if (is(p, c"bond", c"stack") as i32) != 0 {
        0.0f64
    } else {
        0.5f64
    };
    let jw: f64 = param(p, c"jointWidth", 5.0f64);
    let variation: f64 = if (painted as i32) != 0 {
        0.015f64
    } else {
        param(p, c"variation", 0.12f64)
    };
    let flash: f64 = if (painted as i32) != 0 {
        0.0f64
    } else {
        param(p, c"flash", 0.25f64)
    };
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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
impl Default for Palette {
    fn default() -> Self {
        Self {
            colors: [Default::default(); 64],
            n: 0,
        }
    }
}

/// Reads a palette from an array of color names, or else from a string of hex
/// colors (the parameter itself, or `fallback`).
fn palette_for(tree: PlanRef<'_>, key: &CStr, fallback: &CStr) -> Palette {
    let mut pal = Palette::default();
    let value = tree.field(key);
    for (dest, item) in pal.colors.iter_mut().zip(value.children()) {
        *dest = tone(color(item.as_text(), 8421504));
        pal.n += 1;
    }
    let own = value.as_text();
    if pal.n == 0 {
        hex_palette(&mut pal, if own.is_empty() { fallback } else { own });
    }
    pal
}

/// Appends colors written as hex numbers separated by spaces, commas, tabs or
/// `#`, until the text ends, a token does not parse, or the palette is full.
fn hex_palette(pal: &mut Palette, src: &CStr) {
    let bytes = src.to_bytes_with_nul();
    let mut at: usize = 0;
    while bytes[at] != 0 && (pal.n as usize) < pal.colors.len() {
        at += bytes[at..]
            .iter()
            .take_while(|b| b" ,#\t".contains(b))
            .count();
        let rest = CStr::from_bytes_with_nul(&bytes[at..]).expect("suffix of a C string");
        let (c, used) = hex_prefix(rest);
        if used == 0 {
            break;
        }
        pal.colors[pal.n as usize] = tone(c);
        pal.n += 1;
        at += used;
    }
}

/// Parses a leading hex number exactly as the C runtime's `strtoul` does,
/// returning the value and the number of bytes used (0 if none parsed).
fn hex_prefix(s: &CStr) -> (u32, usize) {
    let bytes = s.to_bytes();
    let mut i = bytes
        .iter()
        .take_while(|&&b| matches!(b, b' ' | 9..=13))
        .count();
    let negative = bytes.get(i) == Some(&b'-');
    if matches!(bytes.get(i), Some(b'-' | b'+')) {
        i += 1;
    }
    if matches!(bytes.get(i..), Some([b'0', b'x' | b'X', ..])) {
        i += 2;
    }
    let start = i;
    let mut value = Some(0u32);
    for &byte in &bytes[start..] {
        let Some(digit) = char::from(byte).to_digit(16) else {
            break;
        };
        value = value.and_then(|n| n.checked_mul(16)).map(|n| n + digit);
        i += 1;
    }
    if i == start {
        return (0, 0);
    }
    let value = match value {
        None => u32::MAX,
        Some(n) if negative => n.wrapping_neg(),
        Some(n) => n,
    };
    (value, i)
}

fn pick_color(p: &Palette, index: f64) -> V3 {
    return if p.n != 0 {
        p.colors[((floor(fract(index) * (p.n as f64)) as i32) % p.n) as usize]
    } else {
        V3 {
            x: 0.5f64,
            y: 0.5f64,
            z: 0.5f64,
        }
    };
}

fn veins(x: f64, y: f64, seed: u32, count0: i32, warp: f64, sharp: f64, secondary: f64) -> f64 {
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

#[derive(Copy, Clone)]
struct TileFinish<'a> {
    pub kind: &'a CStr,
    pub seed: u32,
    pub count: i32,
    pub rings: i32,
    pub warp: f64,
    pub sharp: f64,
    pub vein: V3,
    pub slate: Palette,
}
fn tile_finish<'a>(t: &Tile<'a>, seed: u32, fallback: &'a CStr) -> TileFinish<'a> {
    let p = t.params;
    let kind: &CStr = if !text(p, c"surface").is_empty() {
        text(p, c"surface")
    } else {
        fallback
    };
    return TileFinish {
        kind: kind,
        seed: seed,
        count: units0(p, c"veins", 2),
        rings: units0(p, c"rings", 40),
        warp: param(p, c"warp", 2.2f64),
        sharp: fmax(0.01f64, param(p, c"sharp", 7.0f64)),
        vein: shade(
            p,
            c"vein",
            (if kind == c"wood" { 7032630 } else { 9211018 }) as u32,
        ),
        slate: t.palette(c"palette", c"5f6467 4f5558 6b6559 585d5a"),
    };
}

fn tile_surface(f: &TileFinish, x: f64, y: f64, base: V3, r: f64, h: &mut f64) -> V3 {
    let seed: u32 = f.seed;
    let k: &CStr = f.kind;
    (*h) = 0.0f64;
    if k == c"stone" {
        let a: f64 = contrast(fbm(x, y, 5, 5, 4, seed));
        (*h) = (a - 0.5f64) * 0.2f64;
        return times(base, 0.9f64 + a * 0.18f64);
    }
    if k == c"travertine" {
        let mut a: f64 = 0.88f64
            + (contrast(fbm(x, y, 4, 4, 3, seed)) - 0.5f64) * 0.12f64
            + (fbm(x, y, 2, 18, 3, seed + 3u32) - 0.5f64) * 0.3f64;
        if lattice(x, y, 110, 70, seed + 5u32) > 0.84f64 {
            a *= 0.74f64;
            (*h) = -0.35f64;
        }
        return times(base, a);
    }
    if k == c"marble" {
        let v0: f64 = veins(x, y, seed, (*f).count, (*f).warp, (*f).sharp, 0.5f64);
        return times(
            mix(base, (*f).vein, v0 * 0.75f64),
            1.0f64 + (fbm(x, y, 3, 3, 3, seed + 9u32) - 0.5f64) * 0.06f64,
        );
    }
    if k == c"slate" {
        let a: f64 = fbm(x, y, 3, 14, 4, seed);
        (*h) = (a - 0.5f64) * 0.5f64;
        return times(pick_color(&(*f).slate, r), 0.82f64 + a * 0.38f64);
    }
    if k == c"terracotta" {
        let a: f64 = contrast(fbm(x, y, 4, 4, 3, seed));
        (*h) = (a - 0.5f64) * 0.2f64;
        return times(
            base,
            0.86f64 + a * 0.22f64 + (white(x, y, seed) - 0.5f64) * 0.05f64,
        );
    }
    if k == c"concrete" {
        let a: f64 = fbm(x, y, 4, 4, 4, seed);
        (*h) = (a - 0.5f64) * 0.2f64;
        return times(
            base,
            0.92f64 + (a - 0.5f64) * 0.16f64 + (white(x, y, seed) - 0.5f64) * 0.06f64,
        );
    }
    if k == c"wood" {
        let a: f64 = wood(x, y, seed, (*f).rings, 1.2f64, 0.0f64);
        (*h) = (a - 0.5f64) * 0.15f64;
        return mix((*f).vein, base, a);
    }
    if k == c"zellige" {
        let a: f64 = contrast(fbm(x + r * 512.0f64, y + r * 131.0f64, 3, 3, 3, seed));
        (*h) = (a - 0.5f64) * 0.4f64;
        return times(base, 0.82f64 + a * 0.3f64);
    }
    return times(
        base,
        0.975f64 + (fbm(x, y, 24, 24, 2, seed) - 0.5f64) * 0.05f64,
    );
}

fn tiled(t: &mut Tile) {
    let subway: bool = t.kind == c"subway";
    let checks: bool = t.kind == c"checker";
    let p = t.params;
    let c: V3 = shade(p, c"color", 15921386u32);
    let other: V3 = shade(p, c"color2", 2894892u32);
    let joint: V3 = shade(p, c"joint", 13223097u32);
    let seed: u32 = t.seed;
    let cols: i32 = units0(p, c"cols", if (checks as i32) != 0 { 2 } else { 4 });
    let rows: i32 = units0(
        p,
        c"rows",
        if (checks as i32) != 0 {
            2
        } else {
            (if (subway as i32) != 0 { 8 } else { 4 })
        },
    );
    let offset: f64 = param(
        p,
        c"offset",
        if (subway as i32) != 0 { 0.5f64 } else { 0.0f64 },
    );
    let split: f64 = param(p, c"mix", 0.0f64);
    let jw: f64 = param(
        p,
        c"jointWidth",
        (if (checks as i32) != 0 {
            2
        } else {
            (if (subway as i32) != 0 { 3 } else { 4 })
        }) as f64,
    );
    let variation: f64 = param(p, c"variation", 0.04f64);
    let bevel: f64 = fmax(
        0.01f64,
        param(
            p,
            c"bevel",
            (if (subway as i32) != 0 { 4 } else { 2 }) as f64,
        ),
    );
    let finish: TileFinish = tile_finish(
        t,
        seed,
        if (subway as i32) != 0 {
            c"glazed"
        } else {
            c"plain"
        },
    );
    let checker: bool = option(p, c"checker", checks);
    let glazed: bool = finish.kind == c"glazed" || (flag(p, c"glaze") as i32) != 0;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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
                    &finish,
                    q.x + hash3(u.id, 7, seed) * 512.0f64,
                    q.y + hash3(u.id, 8, seed) * 512.0f64,
                    if (alternate as i32) != 0 { other } else { c },
                    r,
                    &mut h,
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

fn round_tile(t: &mut Tile) {
    let penny: bool = t.kind == c"penny-tile";
    let p = t.params;
    let seed: u32 = t.seed;
    let finish: TileFinish = tile_finish(t, seed, c"plain");
    let c: V3 = shade(p, c"color", 15987438u32);
    let other: V3 = shade(p, c"color2", 3815994u32);
    let joint: V3 = shade(
        p,
        c"joint",
        (if (penny as i32) != 0 {
            12565168
        } else {
            13486528
        }) as u32,
    );
    let pairs: i32 = units0(p, c"pairs", if (penny as i32) != 0 { 8 } else { 4 });
    let rows: i32 = round(sqrt(3.0f64) * (pairs as f64)) as i32;
    let radius: f64 = 512.0f64 / ((3 * pairs) as f64);
    let rowH: f64 = sqrt(3.0f64) * radius;
    let apothem: f64 = rowH / 2.0f64;
    let size: f64 = fmax(0.01f64, param(p, c"size", 0.84f64));
    let split: f64 = param(p, c"mix", 0.0f64);
    let variation: f64 = param(
        p,
        c"variation",
        if (penny as i32) != 0 {
            0.04f64
        } else {
            0.03f64
        },
    );
    let jw: f64 = param(p, c"jointWidth", 3.0f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let mut hit: V = V::default();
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
                        &finish,
                        q.x + hash3(key, 7, seed) * 512.0f64,
                        q.y + hash3(key, 8, seed) * 512.0f64,
                        base,
                        hash3(key, 9, seed),
                        &mut h,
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
#[derive(Copy, Clone, Default)]
struct Feature {
    pub id: i32,
    pub point: V,
    pub f1: f64,
    pub r: f64,
    pub edge: f64,
}
fn feature(q: V, n: i32, m: i32, seed: u32, jitter: f64, stretch: f64) -> Feature {
    let cw: f64 = 512.0f64 / (n as f64);
    let ch: f64 = 512.0f64 / (m as f64);
    let mut best: f64 = f64::INFINITY;
    let ci: i32 = floor(q.x / cw) as i32;
    let cj: i32 = floor(q.y / ch) as i32;
    let mut delta: [V; 9] = [V::default(); 9];
    let mut count0: i32 = 0;
    let mut b: i32 = 0;
    let mut hit: Feature = Feature::default();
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
                            delta[count0 as usize] = v(d.x, d.y * stretch);
                            let dd: f64 = dot(delta[count0 as usize], delta[count0 as usize]);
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
                let d: f64 = dist(delta[i as usize], delta[b as usize]);
                if d > 1e-06f64 {
                    hit.edge = fmin(
                        hit.edge,
                        (dot(delta[i as usize], delta[i as usize]) - best) / (2.0f64 * d),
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
impl Course {
    const EMPTY: Course = Course {
        top: 0.0,
        bottom: 0.0,
        offset: 0.0,
        cuts: [0.0; 128],
        values: [0.0; 128],
        n: 0,
    };
}

/// Splits the tile into `n` courses of random height, each cut into random
/// widths. Draws the same random sequence as the original C layout.
fn courses(seed: u32, n: i32, height_var: f64, aspect: f64, width_var: f64) -> Vec<Course> {
    let mut rng: u32 = rng_state(seed);
    let mut rows: Vec<Course> = vec![Course::EMPTY; n.max(0) as usize];
    let mut total: f64 = 0.0f64;
    let mut y: f64 = 0.0f64;
    for r in rows.iter_mut() {
        r.bottom = 1.0f64
            + (mulberry_next(&mut rng) * 2.0f64 - 1.0f64) * clamp(height_var, 0.0f64, 0.99f64);
        total += r.bottom;
    }
    let last = rows.len().wrapping_sub(1);
    for (i, r) in rows.iter_mut().enumerate() {
        r.top = y;
        r.bottom = if i == last {
            512.0f64
        } else {
            y + (r.bottom / total) * 512.0f64
        };
        r.n = clamp(
            round(512.0f64 / fmax(4.0f64, (r.bottom - y) * aspect)),
            1.0f64,
            128.0f64,
        ) as i32;
        let used = r.n as usize;
        let mut sum: f64 = 0.0f64;
        let mut x: f64 = 0.0f64;
        for cut in &mut r.cuts[..used] {
            *cut = 1.0f64
                + (mulberry_next(&mut rng) * 2.0f64 - 1.0f64) * clamp(width_var, 0.0f64, 0.99f64);
            sum += *cut;
        }
        for (cut, value) in r.cuts[..used].iter_mut().zip(&mut r.values[..used]) {
            let w: f64 = *cut;
            *cut = x;
            *value = mulberry_next(&mut rng);
            x += (w / sum) * 512.0f64;
        }
        r.offset = mulberry_next(&mut rng) * 512.0f64;
        y = r.bottom;
    }
    rows
}

/// Finds the unit under `q`, storing its random value in `r`.
fn course_hit(rows: &[Course], n: i32, q: V, r: &mut f64) -> UnitHit {
    let mut a: i32 = 0;
    let mut b: i32 = n - 1;
    while a < b {
        let k: i32 = (a + b) / 2;
        if q.y >= rows[k as usize].bottom {
            a = k + 1;
        } else {
            b = k;
        }
    }
    let row: &Course = &rows[a as usize];
    let x: f64 = mod_(q.x - row.offset, 512.0f64);
    let mut i: i32 = 0;
    while i + 1 < row.n && x >= row.cuts[(i + 1) as usize] {
        i += 1;
    }
    *r = row.values[i as usize];
    UnitHit {
        id: a * 64 + i,
        course: a,
        left: x - row.cuts[i as usize],
        right: (if i + 1 < row.n {
            row.cuts[(i + 1) as usize]
        } else {
            512.0f64
        }) - x,
        top: q.y - row.top,
        bottom: row.bottom - q.y,
    }
}

fn cut_stone(t: &mut Tile) {
    let p = t.params;
    let ledge: bool = t.kind == c"ledgestone";
    let seed: u32 = t.seed;
    let c: V3 = shade(
        p,
        c"color",
        (if (ledge as i32) != 0 {
            10326916
        } else {
            12168600
        }) as u32,
    );
    let other: V3 = accent(p, c, 0.82f64);
    let joint: V3 = shade(
        p,
        c"joint",
        (if (ledge as i32) != 0 {
            2762274
        } else {
            13617339
        }) as u32,
    );
    let pal: Palette = t.palette(
        c"palette",
        if (ledge as i32) != 0 {
            c"a69c8c 8c8273 b2a793 7a7268 9b8a74 c0b7a6"
        } else {
            c""
        },
    );
    let n: i32 = units0(p, c"courses", if (ledge as i32) != 0 { 20 } else { 6 });
    let rows: Vec<Course> = courses(
        seed,
        n,
        if (ledge as i32) != 0 {
            0.45f64
        } else {
            param(p, c"heightVar", 0.35f64)
        },
        param(
            p,
            c"aspect",
            if (ledge as i32) != 0 { 7.0f64 } else { 2.2f64 },
        ),
        if (ledge as i32) != 0 {
            0.6f64
        } else {
            param(p, c"widthVar", 0.45f64)
        },
    );
    let jw: f64 = param(
        p,
        c"jointWidth",
        (if (ledge as i32) != 0 { 3 } else { 6 }) as f64,
    );
    let rough: f64 = param(p, c"rough", 1.0f64);
    let variation: f64 = param(p, c"variation", 0.1f64);
    let pillow: f64 = param(p, c"pillow", 0.5f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let mut r: f64 = 0.0;
                let u: UnitHit = course_hit(&rows, n, q, &mut r);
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
                    let base: V3 = mix(c, pick_color(&pal, r), 0.85f64);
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
                        pick_color(&pal, r)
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
}

fn field_stone(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 10853000u32);
    let joint: V3 = shade(p, c"joint", 13024944u32);
    let pal: Palette = t.palette(c"palette", c"a59a88 8f8577 b7ab96 7d776d a89276");
    let seed: u32 = t.seed;
    let n: i32 = units0(p, c"cells", 6);
    let m: i32 = clamp(
        round((n as f64) * param(p, c"stretch", 1.25f64)),
        1.0f64,
        4096.0f64,
    ) as i32;
    let jw: f64 = param(p, c"jointWidth", 9.0f64);
    let pillow: f64 = param(p, c"pillow", 0.8f64);
    let variation: f64 = param(p, c"variation", 0.12f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let cell: Feature = feature(q, n, m, seed, 0.8f64, 1.0f64);
                let edge: f64 =
                    cell.edge + (fbm(q.x, q.y, 32, 32, 2, seed + 3u32) - 0.5f64) * 6.0f64;
                if edge < jw / 2.0f64 {
                    mortar(t, pixel, q, joint, seed);
                    t.relief[pixel as usize] = channel(0.02f64) as u8;
                    {
                        pixel += 1;
                        continue 'cycle1;
                    }
                }
                let base: V3 = mix(c, pick_color(&pal, cell.r), 0.8f64);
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

fn shingles_tile(t: &mut Tile) {
    let p = t.params;
    let seed: u32 = t.seed;
    let c: V3 = shade(p, c"color", 4539978u32);
    let pal: Palette = t.palette(c"palette", c"5b5d61 34353a 6a655c");
    let n: i32 = units0(p, c"rows", 8);
    let tabs: i32 = units0(p, c"tabs", 3);
    let rh: f64 = 512.0f64 / (n as f64);
    let variation: f64 = param(p, c"variation", 0.1f64);
    let shadow: f64 = param(p, c"shadow", 0.55f64);
    let rows: Vec<Course> = (if (is(p, c"style", c"3tab") as i32) != 0 {
        Vec::new()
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
        while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let mut r: f64 = 0.0;
                let u: UnitHit = if !rows.is_empty() {
                    course_hit(&rows, n, q, &mut r)
                } else {
                    grid_hit(q, tabs, n, 0.5f64)
                };
                let gap: bool =
                    fmin(u.left, u.right) < (if !rows.is_empty() { 1.2f64 } else { 1.6f64 });
                let lip: f64 = if !rows.is_empty() && hash3(u.id, 4, seed) < 0.55f64 {
                    (0.12f64 + hash3(u.id, 5, seed) * 0.3f64)
                } else {
                    0.0f64
                };
                let tint: V3 = pick_color(&pal, hash3(u.id, 2, seed));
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
}

fn seam_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 3092788u32);
    let panels: i32 = units0(p, c"panels", 3);
    let ribs: i32 = clamp(round(num(p, c"ribs")), 0.0f64, 1024.0f64) as i32;
    let seam: f64 = param(p, c"seam", 6.0f64);
    let pw: f64 = 512.0f64 / (panels as f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn barrel_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 11820860u32);
    let other: V3 = accent(p, c, 1.15f64);
    let cols: i32 = units0(p, c"cols", 6);
    let rows: i32 = units0(p, c"rows", 5);
    let variation: f64 = param(p, c"variation", 0.1f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn slate_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 5593438u32);
    let pal: Palette = t.palette(c"palette", c"4c5156 5d6166 585560 4f5652 62656a");
    let rows: i32 = units0(p, c"rows", 8);
    let cols: i32 = units0(p, c"cols", 4);
    let variation: f64 = param(p, c"variation", 0.12f64);
    let rh: f64 = 512.0f64 / (rows as f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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
                let base: V3 = mix(c, pick_color(&pal, hash3(u.id, 2, seed)), 0.7f64);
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

fn shake_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 11041102u32);
    let other: V3 = accent(p, c, 0.7f64);
    let n: i32 = units0(p, c"rows", 8);
    let weathered: f64 = param(p, c"weathered", 0.0f64);
    let variation: f64 = param(p, c"variation", 0.18f64);
    let gap: f64 = param(p, c"gap", 2.5f64);
    let rh: f64 = 512.0f64 / (n as f64);
    let seed: u32 = t.seed;
    let rows: Vec<Course> = courses(seed, n, 0.0f64, param(p, c"aspect", 0.85f64), 0.6f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let mut r: f64 = 0.0;
                let u: UnitHit = course_hit(&rows, n, q, &mut r);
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
}

fn lap_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 15328991u32);
    let seed: u32 = t.seed;
    let dutch: bool = is(p, c"profile", c"dutch");
    let vinyl: bool = is(p, c"profile", c"vinyl");
    let bh: f64 = 512.0f64 / (units0(p, c"boards", 8) as f64);
    let grain: f64 = param(p, c"grain", 0.5f64);
    let shadow: f64 = param(p, c"shadow", 0.5f64);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn batten_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 15789800u32);
    let seed: u32 = t.seed;
    let pw: f64 = 512.0f64 / (units0(p, c"battens", 3) as f64);
    let width: f64 = pw * param(p, c"width", 0.18f64);
    let grain: f64 = param(p, c"grain", 0.3f64);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn stucco_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 15130577u32);
    let seed: u32 = t.seed;
    let cells: i32 = units0(p, c"cells", 22) * 2;
    let rough: f64 = param(p, c"roughness", 0.6f64);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn logs_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 11896400u32);
    let dark: V3 = accent(p, c, 0.62f64);
    let joint: V3 = shade(p, c"joint", 14209216u32);
    let seed: u32 = t.seed;
    let rows: i32 = units0(p, c"rows", 6);
    let rh: f64 = 512.0f64 / (rows as f64);
    let chink: f64 = clamp(param(p, c"chink", 0.1f64), 0.0f64, 0.99999f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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

fn concrete_tile(t: &mut Tile) {
    let p = t.params;
    let swept: bool = t.kind == c"broom";
    let joints: bool = flag(p, c"joints");
    let c: V3 = shade(p, c"color", 12104875u32);
    let joint: V3 = shade(p, c"joint", 7170660u32);
    let seed: u32 = t.seed;
    let stain: f64 = param(
        p,
        c"stain",
        if (swept as i32) != 0 { 0.07f64 } else { 0.1f64 },
    );
    let pits: f64 = param(p, c"pits", 0.5f64);
    let broom: f64 = param(
        p,
        c"broom",
        (if (swept as i32) != 0 { 1 } else { 0 }) as f64,
    );
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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

fn asphalt_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 4013374u32);
    let aggregate: V3 = shade(p, c"aggregate", 9407622u32);
    let density: f64 = param(p, c"density", 0.3f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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

fn pavers_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 10180675u32);
    let joint: V3 = shade(p, c"joint", 13352350u32);
    let seed: u32 = t.seed;
    let pal: Palette = t.palette(c"palette", c"");
    let finish: TileFinish = tile_finish(t, seed, c"terracotta");
    let herring: bool =
        get(p, c"pattern").is_null() || (is(p, c"pattern", c"herringbone") as i32) != 0;
    let basket: bool = is(p, c"pattern", c"basket");
    let rows: i32 = units0(p, c"rows", 8);
    let cols: i32 = units0(p, c"cols", 4);
    let data: Vec<Course> = (if (is(p, c"pattern", c"random") as i32) != 0 {
        courses(seed, rows, 0.5f64, 1.3f64, 0.55f64)
    } else {
        Vec::new()
    });
    let jw: f64 = param(p, c"jointWidth", 3.5f64);
    let variation: f64 = param(p, c"variation", 0.12f64);
    let offset: f64 = if (is(p, c"pattern", c"stack") as i32) != 0 {
        0.0f64
    } else {
        0.5f64
    };
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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
                    let u: UnitHit = if !data.is_empty() {
                        course_hit(&data, rows, q, &mut r)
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
                    pick_color(&pal, hash3(key, 2, seed))
                } else {
                    c
                };
                let a: f64 = sat((edge - jw / 2.0f64) / 4.0f64);
                let mut h: f64 = 0.0;
                let rgb: V3 = tile_surface(
                    &finish,
                    q.x + hash3(key, 7, seed) * 512.0f64,
                    q.y + hash3(key, 8, seed) * 512.0f64,
                    base,
                    hash3(key, 9, seed),
                    &mut h,
                );
                let f: f64 = (1.0f64 + (hash3(key, 1, seed) * 2.0f64 - 1.0f64) * variation)
                    * (0.8f64 + 0.2f64 * a);
                ink(t, pixel, rgb, f, 0.4f64 + 0.45f64 * a + h);
            }
            pixel += 1;
        }
    }
}

fn gravel_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 10327948u32);
    let pal: Palette = t.palette(c"palette", c"a8a196 8a8379 c2bbb0 77716a b09d84 d3cdc2");
    let n: i32 = units0(p, c"cells", 60);
    let rr: f64 = (512.0f64 / (n as f64)) * 0.42f64;
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let cell: Feature = feature(q, n, n, seed, 0.85f64, 1.0f64);
                let base: V3 = mix(c, pick_color(&pal, cell.r), 0.75f64);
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

fn mulch_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 5913382u32);
    let pal: Palette = t.palette(c"palette", c"6b4429 4d3220 7d5434 3f291b 8a6142");
    let n: i32 = units0(p, c"cells", 36);
    let third: i32 = if 1 > (n + 1) / 3 { 1 } else { ((n + 1) / 3) };
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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
                    pick_color(&pal, hash3(a.id * 2 + (vertical as i32), 2, seed)),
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

fn grass_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 6261306u32);
    let dry: V3 = accent(p, c, 1.25f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn soil_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 8019010u32);
    let other: V3 = accent(p, c, 0.82f64);
    let stone: V3 = V3 {
        x: 0.72f64,
        y: 0.68f64,
        z: 0.62f64,
    };
    let seed: u32 = t.seed;
    let pebbles: f64 = param(p, c"pebbles", 0.25f64);
    let grain: f64 = param(p, c"grain", 0.14f64);
    let ripples: f64 = param(p, c"ripples", 0.0f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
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

fn water_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 5083054u32);
    let deep: V3 = accent(p, c, 0.6f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn granite_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 2763307u32);
    let pal: Palette = t.palette(c"palette", c"8a8780 121212 5a5650 c9c4bb");
    let n: i32 = units0(p, c"cells", 110);
    let nb: i32 = if 4 > (n + 2) / 4 { 4 } else { ((n + 2) / 4) };
    let seed: u32 = t.seed;
    let flecks: f64 = param(p, c"flecks", 0.45f64);
    let big: f64 = param(p, c"big", 0.0f64);
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                let w: f64 = white(q.x, q.y, seed) - 0.5f64;
                if big > 0.0f64 {
                    let b: Feature = feature(q, nb, nb, seed + 3u32, 0.9f64, 1.0f64);
                    if b.r < big && b.edge > 1.2f64 {
                        ink(
                            t,
                            pixel,
                            pick_color(&pal, hash3(b.id, 2, seed)),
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
                    pick_color(&pal, hash3(a.id, 2, seed))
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

fn marble_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 15724008u32);
    let other: V3 = shade(p, c"color2", 9342345u32);
    let gold: V3 = shade(p, c"color3", 11836010u32);
    let seed: u32 = t.seed;
    let n: i32 = units0(p, c"veins", 2);
    let cloud: f64 = param(p, c"cloud", 0.06f64);
    let warp: f64 = param(p, c"warp", 2.2f64);
    let sharp: f64 = fmax(0.0f64, param(p, c"sharp", 8.0f64));
    let secondary: f64 = param(p, c"secondary", 0.45f64);
    let has_gold: bool = (!get(p, c"color3").is_null());
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn solid_tile(t: &mut Tile) {
    let p = t.params;
    let terrazzo: bool = t.kind == c"terrazzo";
    let c: V3 = shade(
        p,
        c"color",
        (if (terrazzo as i32) != 0 {
            15262940
        } else {
            15526371
        }) as u32,
    );
    let pal: Palette = t.palette(
        c"palette",
        if (terrazzo as i32) != 0 {
            c"2f2f2f 8c8a85 c7b9a1 a5523f f6f4ef 6e7d73"
        } else {
            c"bdb8ae 8d8982 f8f7f4"
        },
    );
    let density: f64 = param(
        p,
        c"density",
        if (terrazzo as i32) != 0 {
            0.5f64
        } else {
            0.25f64
        },
    );
    let big: f64 = param(p, c"big", 0.18f64);
    let cloud: f64 = param(p, c"cloud", 0.04f64);
    let n: i32 = units0(p, c"cells", if (terrazzo as i32) != 0 { 44 } else { 150 });
    let nb: i32 = if 4 > (n + 1) / 3 { 4 } else { ((n + 1) / 3) };
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                if (terrazzo as i32) != 0 && big > 0.0f64 {
                    let b: Feature = feature(q, nb, nb, seed + 3u32, 0.9f64, 1.0f64);
                    if (b.r < big && b.edge > 2.5f64 && b.f1 < (512.0f64 / (nb as f64)) * 0.42f64) {
                        ink(
                            t,
                            pixel,
                            pick_color(&pal, hash3(b.id, 2, seed)),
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
                        pick_color(&pal, hash3(a.id, 2, seed)),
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
                        pal.colors[(((w * 1000.0f64) as i32) % pal.n) as usize]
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

fn carpet_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 12563360u32);
    let variation: f64 = param(p, c"variation", 0.06f64);
    let pile: f64 = param(p, c"pile", 0.14f64);
    let berber: bool = is(p, c"pattern", c"berber");
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn woven_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 12170410u32);
    let other: V3 = accent(p, c, 1.0f64);
    let threads: i32 = units0(p, c"threads", 96);
    let tp: f64 = 512.0f64 / (threads as f64);
    let slub: f64 = param(p, c"slub", 0.25f64);
    let variation: f64 = param(p, c"variation", 0.05f64);
    let twill: bool = is(p, c"weave", c"twill");
    let basket: bool = is(p, c"weave", c"basket");
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn velvet_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 3104074u32);
    let seed: u32 = t.seed;
    let sheen: f64 = param(p, c"sheen", 0.18f64);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn leather_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 7029032u32);
    let n: i32 = units0(p, c"cells", 64);
    let crease: f64 = param(p, c"crease", 0.5f64);
    let rr: f64 = (512.0f64 / (n as f64)) * 0.45f64;
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn paper_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 15525592u32);
    let other: V3 = shade(p, c"color2", 14076851u32);
    let width: f64 = 512.0f64 / (units0(p, c"stripes", 6) as f64);
    let ratio: f64 = if (flag(p, c"pinstripe") as i32) != 0 {
        0.09f64
    } else {
        param(p, c"ratio", 0.5f64)
    };
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn grasscloth_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 13154712u32);
    let width: f64 = 512.0f64 / (units0(p, c"seams", 1) as f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn brushed_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 12105392u32);
    let streak: f64 = param(p, c"streak", 0.1f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn spangle_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 11120048u32);
    let n: i32 = units0(p, c"cells", 9);
    let amount: f64 = param(p, c"contrast", 0.05f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn foliage_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 5208629u32);
    let pal: Palette = t.palette(c"palette", c"4f7a35 3e6a2c 6a8f45 2f5524 7d9c4f");
    let flowers: Palette = t.palette(c"flowers", c"");
    let n: i32 = units0(p, c"cells", 34);
    let nf: i32 = round((n as f64) * 1.4f64) as i32;
    let rr: f64 = (512.0f64 / (n as f64)) * 0.48f64;
    let fr: f64 = (512.0f64 / (nf as f64)) * 0.28f64;
    let density: f64 = param(p, c"density", 0.35f64);
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        'cycle1: while pixel < t.size * t.size {
            {
                let q: V = texel(t, pixel);
                if flowers.n != 0 {
                    let b: Feature = feature(q, nf, nf, seed + 7u32, 0.9f64, 1.0f64);
                    if b.r < density && b.f1 < fr {
                        let m: f64 = 1.0f64 - b.f1 / fr;
                        ink(
                            t,
                            pixel,
                            pick_color(&flowers, hash3(b.id, 2, seed)),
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
                    mix(c, pick_color(&pal, a.r), 0.8f64),
                    lit * vein,
                    sqrt(m),
                );
            }
            pixel += 1;
        }
    }
}

fn bark_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 7230528u32);
    let other: V3 = accent(p, c, 0.5f64);
    let birch: bool = is(p, c"style", c"birch");
    let seed: u32 = t.seed;
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn fiber_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 15775920u32);
    let paper_local: bool = is(p, c"style", c"paper");
    let wrap: bool = is(p, c"style", c"wrap");
    let seed: u32 = t.seed;
    let w: i32 = if (wrap as i32) != 0 { 70 } else { 24 };
    let h: i32 = if (wrap as i32) != 0 { 10 } else { 6 };
    let oct: i32 = if (wrap as i32) != 0 { 2 } else { 3 };
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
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

fn path_color(c: V3, f: f64) -> u32 {
    return ((((round(sat(c.x * f) * 255.0f64) as u32) << 16)
        | ((round(sat(c.y * f) * 255.0f64) as u32) << 8))
        | (round(sat(c.z * f) * 255.0f64) as u32));
}

fn path_fill(t: &mut Tile, points: &mut [V], col: u32) {
    let count0: i32 = points.len() as i32;
    if count0 < 3 || count0 > 128 {
        return;
    }
    let mut coverage: [f64; 2048] = [0.0; 2048];
    let mut cuts: [f64; 128] = [0.0; 128];
    let mut miny: f64 = t.size as f64;
    let mut maxy: f64 = 0.0f64;
    let mut minx: f64 = t.size as f64;
    let mut maxx: f64 = 0.0f64;
    {
        let mut i: i32 = 0;
        while i < count0 {
            {
                points[i as usize] = mul(points[i as usize], 1.0f64 / t.step);
                minx = fmin(minx, points[i as usize].x);
                maxx = fmax(maxx, points[i as usize].x);
                miny = fmin(miny, points[i as usize].y);
                maxy = fmax(maxy, points[i as usize].y);
            }
            i += 1;
        }
    }
    let left: i32 = fmax(0.0f64, floor(minx)) as i32;
    let right: i32 = fmin(t.size as f64, ceil(maxx)) as i32;
    if left >= right {
        return;
    }
    {
        let mut j: i32 = fmax(0.0f64, floor(miny)) as i32;
        while ((j as f64) < maxy && j < t.size) {
            {
                coverage[left as usize..right as usize].fill(0.0);
                {
                    let mut k: i32 = 0;
                    while k < 4 {
                        {
                            let mut nc: i32 = 0;
                            let y: f64 = (j as f64) + ((k as f64) + 0.5f64) * 0.25f64;
                            let mut a: V = points[(count0 - 1) as usize];
                            {
                                let mut i: i32 = 0;
                                while i < count0 {
                                    {
                                        let b: V = points[i as usize];
                                        if ((a.y > y) as i32) != ((b.y > y) as i32) {
                                            let x: f64 =
                                                a.x + ((y - a.y) * (b.x - a.x)) / (b.y - a.y);
                                            let mut loc: i32 = {
                                                let old = nc;
                                                nc += 1;
                                                old
                                            };
                                            while loc != 0 && cuts[(loc - 1) as usize] > x {
                                                cuts[loc as usize] = cuts[(loc - 1) as usize];
                                                loc -= 1;
                                            }
                                            cuts[loc as usize] = x;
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
                                        let x0: f64 = fmax(left as f64, cuts[i as usize]);
                                        let x1: f64 = fmin(right as f64, cuts[(i + 1) as usize]);
                                        {
                                            let mut x: i32 = x0 as i32;
                                            while ((x as f64) < x1) {
                                                coverage[x as usize] += (fmin(x1, (x + 1) as f64)
                                                    - fmax(x0, x as f64))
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
                let row: &mut [u32] =
                    &mut t.pixels[(j * t.size) as usize..((j + 1) * t.size) as usize];
                {
                    let mut x: i32 = left;
                    while x < right {
                        if coverage[x as usize] > 0.0f64 {
                            row[x as usize] = if coverage[x as usize] >= 1.0f64 {
                                col
                            } else {
                                path_color(
                                    mix(tone(row[x as usize]), tone(col), coverage[x as usize]),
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

fn path_relief(t: &mut Tile) {
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
            {
                let c: u32 = t.pixels[pixel as usize];
                t.relief[pixel as usize] = nearbyint(
                    0.299f64 * (((c >> 16) & 255u32) as f64)
                        + 0.587f64 * (((c >> 8) & 255u32) as f64)
                        + 0.114f64 * ((c & 255u32) as f64),
                ) as u8;
                t.pixels[pixel as usize] = 4278190080u32 | rgb_times(c, t.tint);
            }
            pixel += 1;
        }
    }
}

fn osb_tile(t: &mut Tile) {
    let p = t.params;
    let c: V3 = shade(p, c"color", 13149294u32);
    let mut seed: u32 = rng_state(t.seed);
    let bg: u32 = path_color(c, 0.92f64);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
            t.pixels[pixel as usize] = bg;
            pixel += 1;
        }
    }
    {
        let mut i: i32 = 0;
        while i < 900 {
            {
                let x: f64 = mulberry_next(&mut seed) * 512.0f64;
                let y: f64 = mulberry_next(&mut seed) * 512.0f64;
                let len: f64 = 40.0f64 + mulberry_next(&mut seed) * 90.0f64;
                let width: f64 = 8.0f64 + mulberry_next(&mut seed) * 14.0f64;
                let mut angle: f64 = (mulberry_next(&mut seed) - 0.5f64) * 1.4f64;
                if mulberry_next(&mut seed) >= 0.5f64 {
                    angle += 3.141592653589793f64 / 8.0f64;
                }
                let col: u32 = path_color(c, 0.72f64 + mulberry_next(&mut seed) * 0.45f64);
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
                                    path_fill(t, &mut corners, col);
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

fn oval_path(t: &mut Tile, center: V, w: f64, h: f64, angle: f64, col: u32) {
    let mut outline: [V; 64] = [V::default(); 64];
    {
        let mut i: i32 = 0;
        while (i < ((size_of::<[V; 64]>() / size_of::<V>()) as i32)) {
            {
                let a: f64 = ((i as f64)
                    * ((2.0f64 * 3.141592653589793f64)
                        / (((size_of::<[V; 64]>() / size_of::<V>()) as i32) as f64)));
                outline[i as usize] = add(center, rotate(v(w * cos(a), h * sin(a)), angle));
            }
            i += 1;
        }
    }
    path_fill(t, &mut outline, col);
}

fn damask_path(t: &mut Tile, center: V, sign: i32, source: &[V], col: u32) {
    let n: i32 = source.len() as i32;
    let mut outline: [V; 97] = [V::default(); 97];
    let mut len: i32 = 0;
    outline[{
        let old = len;
        len += 1;
        old
    } as usize] = source[0];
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
                                mul(source[i as usize], r * r * r),
                                mul(source[(i + 1) as usize], 3.0f64 * r * r * f),
                            );
                            let b: V = add(
                                mul(source[(i + 2) as usize], 3.0f64 * r * f * f),
                                mul(source[(i + 3) as usize], f * f * f),
                            );
                            outline[{
                                let old = len;
                                len += 1;
                                old
                            } as usize] = add(a, b);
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
            outline[i as usize] = add(
                center,
                v((sign as f64) * outline[i as usize].x, outline[i as usize].y),
            );
            i += 1;
        }
    }
    path_fill(t, &mut outline[..len as usize], col);
}

fn damask_tile(t: &mut Tile) {
    const CENTER_LEAF: [V; 7] = [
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
    ];
    const SCROLL: [V; 13] = [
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
    ];
    const BOTTOM: [V; 7] = [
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
    ];
    let bg: u32 = color(text(t.params, c"color"), 15262160u32);
    let fg: u32 = color(text(t.params, c"color2"), 13944744u32);
    {
        let mut pixel: i32 = 0;
        while pixel < t.size * t.size {
            t.pixels[pixel as usize] = bg;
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
                                            damask_path(t, center, sign, &CENTER_LEAF, fg);
                                            damask_path(t, center, sign, &SCROLL, fg);
                                            damask_path(t, center, sign, &BOTTOM, fg);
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

/// A named pattern and the seed it uses when the parameters give none.
struct Generator {
    id: &'static CStr,
    draw: fn(&mut Tile),
    seed: i32,
}
const GENERATORS: [Generator; 47] = [
    Generator {
        id: c"wood-grain",
        draw: grain_tile,
        seed: 3,
    },
    Generator {
        id: c"wood-planks",
        draw: planks_tile,
        seed: 7,
    },
    Generator {
        id: c"herringbone",
        draw: pattern_wood,
        seed: 5,
    },
    Generator {
        id: c"osb",
        draw: osb_tile,
        seed: 191,
    },
    Generator {
        id: c"damask",
        draw: damask_tile,
        seed: 0,
    },
    Generator {
        id: c"brushed",
        draw: brushed_tile,
        seed: 167,
    },
    Generator {
        id: c"spangle",
        draw: spangle_tile,
        seed: 173,
    },
    Generator {
        id: c"foliage",
        draw: foliage_tile,
        seed: 179,
    },
    Generator {
        id: c"bark",
        draw: bark_tile,
        seed: 181,
    },
    Generator {
        id: c"fiber",
        draw: fiber_tile,
        seed: 193,
    },
    Generator {
        id: c"terrazzo",
        draw: solid_tile,
        seed: 127,
    },
    Generator {
        id: c"speckle",
        draw: solid_tile,
        seed: 131,
    },
    Generator {
        id: c"carpet",
        draw: carpet_tile,
        seed: 137,
    },
    Generator {
        id: c"fabric",
        draw: woven_tile,
        seed: 139,
    },
    Generator {
        id: c"velvet",
        draw: velvet_tile,
        seed: 149,
    },
    Generator {
        id: c"leather",
        draw: leather_tile,
        seed: 151,
    },
    Generator {
        id: c"wallpaper-stripes",
        draw: paper_tile,
        seed: 157,
    },
    Generator {
        id: c"grasscloth",
        draw: grasscloth_tile,
        seed: 163,
    },
    Generator {
        id: c"mulch",
        draw: mulch_tile,
        seed: 97,
    },
    Generator {
        id: c"grass",
        draw: grass_tile,
        seed: 101,
    },
    Generator {
        id: c"soil",
        draw: soil_tile,
        seed: 103,
    },
    Generator {
        id: c"water",
        draw: water_tile,
        seed: 107,
    },
    Generator {
        id: c"granite",
        draw: granite_tile,
        seed: 109,
    },
    Generator {
        id: c"marble",
        draw: marble_tile,
        seed: 113,
    },
    Generator {
        id: c"concrete",
        draw: concrete_tile,
        seed: 73,
    },
    Generator {
        id: c"broom",
        draw: concrete_tile,
        seed: 73,
    },
    Generator {
        id: c"asphalt",
        draw: asphalt_tile,
        seed: 79,
    },
    Generator {
        id: c"pavers",
        draw: pavers_tile,
        seed: 83,
    },
    Generator {
        id: c"gravel",
        draw: gravel_tile,
        seed: 89,
    },
    Generator {
        id: c"lap-siding",
        draw: lap_tile,
        seed: 59,
    },
    Generator {
        id: c"board-batten",
        draw: batten_tile,
        seed: 61,
    },
    Generator {
        id: c"stucco",
        draw: stucco_tile,
        seed: 67,
    },
    Generator {
        id: c"log",
        draw: logs_tile,
        seed: 71,
    },
    Generator {
        id: c"shingles",
        draw: shingles_tile,
        seed: 37,
    },
    Generator {
        id: c"standing-seam",
        draw: seam_tile,
        seed: 41,
    },
    Generator {
        id: c"barrel-tile",
        draw: barrel_tile,
        seed: 43,
    },
    Generator {
        id: c"slate",
        draw: slate_tile,
        seed: 47,
    },
    Generator {
        id: c"cedar-shake",
        draw: shake_tile,
        seed: 53,
    },
    Generator {
        id: c"ashlar",
        draw: cut_stone,
        seed: 23,
    },
    Generator {
        id: c"ledgestone",
        draw: cut_stone,
        seed: 31,
    },
    Generator {
        id: c"fieldstone",
        draw: field_stone,
        seed: 29,
    },
    Generator {
        id: c"tile-grid",
        draw: tiled,
        seed: 11,
    },
    Generator {
        id: c"checker",
        draw: tiled,
        seed: 11,
    },
    Generator {
        id: c"subway",
        draw: tiled,
        seed: 11,
    },
    Generator {
        id: c"hex-tile",
        draw: round_tile,
        seed: 13,
    },
    Generator {
        id: c"penny-tile",
        draw: round_tile,
        seed: 17,
    },
    Generator {
        id: c"brick",
        draw: brick_tile,
        seed: 19,
    },
];
#[no_mangle]
pub unsafe extern "C" fn generator_seed(key: *mut i8) -> i32 {
    if key.is_null() {
        return 0;
    }
    // SAFETY: the ABI passes a terminated name that outlives the call.
    texture_seed(unsafe { CStr::from_ptr(key) })
}

pub(crate) fn texture_seed(key: &CStr) -> i32 {
    GENERATORS
        .iter()
        .find(|g| g.id == key)
        .map_or(0, |g| g.seed)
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
    // SAFETY: the caller passes a live map which nothing else touches during
    // the call.
    let map: &mut MaterialMap = &mut *map;
    // `text` returns a terminated string owned by the definition, or "".
    let key: *mut i8 = crate::text(map.def, c"texture".as_ptr().cast_mut());
    let name: &CStr = CStr::from_ptr(key);
    let Some(generator) = GENERATORS.iter().find(|g| g.id == name) else {
        return false;
    };
    let info: *mut Json = crate::get(
        crate::get(scene_library().data, c"generators".as_ptr().cast_mut()),
        key,
    );
    let params: *mut Json = crate::get(map.def, c"textureParams".as_ptr().cast_mut());
    let mut p: *mut Json = copy(if !params.is_null() {
        params
    } else {
        crate::get(info, c"defaults".as_ptr().cast_mut())
    });
    if p.is_null() {
        p = node(OBJECT);
    }
    let catalog: bool = crate::get(
        crate::get(scene_library().data, c"materials".as_ptr().cast_mut()),
        id(map.def),
    ) == map.def;
    if (!catalog || params.is_null()) && *crate::text(map.def, c"color".as_ptr().cast_mut()) != 0 {
        setstr(
            p,
            c"color".as_ptr().cast_mut(),
            crate::text(map.def, c"color".as_ptr().cast_mut()),
        );
    }
    if *crate::text(info, c"accent".as_ptr().cast_mut()) != 0
        && *crate::text(map.def, c"accent".as_ptr().cast_mut()) != 0
    {
        setstr(
            p,
            crate::text(info, c"accent".as_ptr().cast_mut()),
            crate::text(map.def, c"accent".as_ptr().cast_mut()),
        );
    }
    let area: usize = (pixels as usize) * (pixels as usize);
    map.width = pixels;
    map.height = pixels;
    map.pixels = resize(null_mut::<c_void>(), area * size_of::<u32>()) as *mut u32;
    map.relief = resize(null_mut::<c_void>(), area) as *mut u8;
    // Clear the new buffers so they can be lent out as initialized slices.
    std::ptr::write_bytes(map.pixels, 0, area);
    std::ptr::write_bytes(map.relief, 0, area);
    {
        // SAFETY: `p` is our own copy, unchanged until it is dropped below.
        // The buffers were just allocated with `area` items each, do not
        // overlap, and are only reached through these slices until the
        // tile is gone.
        let mut t: Tile = Tile {
            params: PlanRef::from_raw(p),
            kind: name,
            size: pixels,
            step: 512.0f64 / (pixels as f64),
            seed: tile_seed(PlanRef::from_raw(p), generator.seed),
            tint: map.tint,
            pixels: std::slice::from_raw_parts_mut(map.pixels, area),
            relief: std::slice::from_raw_parts_mut(map.relief, area),
        };
        (generator.draw)(&mut t);
    }
    drop(p);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: V3) -> [f64; 3] {
        [c.x, c.y, c.z]
    }

    fn draw(generator: &Generator, size: i32) -> (Vec<u32>, Vec<u8>) {
        let area = (size * size) as usize;
        let mut pixels = vec![0u32; area];
        let mut relief = vec![0u8; area];
        {
            // SAFETY: a null tree is the empty view.
            let params = unsafe { PlanRef::from_raw(null_mut()) };
            let mut t = Tile {
                params,
                kind: generator.id,
                size,
                step: 512.0 / (size as f64),
                seed: tile_seed(params, generator.seed),
                tint: 0xffffff,
                pixels: &mut pixels,
                relief: &mut relief,
            };
            (generator.draw)(&mut t);
        }
        (pixels, relief)
    }

    #[test]
    fn every_pattern_fills_owned_buffers_repeatably() {
        for generator in &GENERATORS {
            let first = draw(generator, 8);
            assert_eq!(first, draw(generator, 8), "{:?}", generator.id);
            assert!(
                first.0.iter().all(|&c| c >> 24 == 255),
                "{:?} left a texel unpainted",
                generator.id
            );
        }
    }

    #[test]
    fn generator_names_are_unique_and_seeded() {
        for (i, a) in GENERATORS.iter().enumerate() {
            assert!(GENERATORS[i + 1..].iter().all(|b| b.id != a.id));
            // SAFETY: the name is a terminated static string.
            assert_eq!(unsafe { generator_seed(a.id.as_ptr().cast_mut()) }, a.seed);
        }
        assert_eq!(
            unsafe { generator_seed(c"no-such-pattern".as_ptr().cast_mut()) },
            0
        );
        assert_eq!(unsafe { generator_seed(null_mut()) }, 0);
    }

    #[test]
    fn hex_palettes_parse_like_strtoul() {
        let mut pal = Palette::default();
        hex_palette(&mut pal, c" #5f6467, 4f5558\t#ffffff zz 123456");
        assert_eq!(pal.n, 3);
        assert_eq!(rgb(pal.colors[0]), rgb(tone(0x5f6467)));
        assert_eq!(rgb(pal.colors[1]), rgb(tone(0x4f5558)));
        assert_eq!(rgb(pal.colors[2]), rgb(tone(0xffffff)));

        let mut empty = Palette::default();
        hex_palette(&mut empty, c"");
        assert_eq!(empty.n, 0);

        assert_eq!(hex_prefix(c"a0 rest"), (0xa0, 2));
        assert_eq!(hex_prefix(c"xyz").1, 0);
        for text in [
            c"0x",
            c"  +0Xfeed#",
            c"-1",
            c"-FFFFFFFF",
            c"123456789a!",
            c"-100000000",
            c"  -?",
        ] {
            let start = text.as_ptr().cast_mut();
            let mut end = start;
            // SAFETY: the reference parser only reads the terminated input.
            let n = unsafe { strtoul(start, &mut end, 16) };
            assert_eq!(
                hex_prefix(text),
                (n, end as usize - start as usize),
                "{text:?}"
            );
        }
    }

    #[test]
    fn palettes_stop_when_full() {
        let text: String = (0..80).map(|i| format!("{i:06x} ")).collect();
        let text = std::ffi::CString::new(text).unwrap();
        let mut pal = Palette::default();
        hex_palette(&mut pal, &text);
        assert_eq!(pal.n as usize, pal.colors.len());
        assert_eq!(rgb(pal.colors[63]), rgb(tone(63)));
        // SAFETY: a null tree reads as empty, so the fallback is parsed.
        let from_fallback = palette_for(
            unsafe { PlanRef::from_raw(null_mut()) },
            c"palette",
            c"010203",
        );
        assert_eq!(from_fallback.n, 1);
        assert_eq!(rgb(pick_color(&from_fallback, 0.7)), rgb(tone(0x010203)));
        assert_eq!(rgb(pick_color(&Palette::default(), 0.3)), [0.5; 3]);
    }

    #[test]
    fn courses_cover_the_tile_and_hits_land_inside() {
        let rows = courses(7, 9, 0.5, 1.3, 0.55);
        let again = courses(7, 9, 0.5, 1.3, 0.55);
        assert!(rows.iter().zip(&again).all(|(a, b)| a.bottom == b.bottom
            && a.offset == b.offset
            && a.cuts == b.cuts
            && a.values == b.values));
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[0].top, 0.0);
        assert_eq!(rows[8].bottom, 512.0);
        for pair in rows.windows(2) {
            assert_eq!(pair[0].bottom, pair[1].top);
        }
        for row in &rows {
            assert!((1..=128).contains(&row.n));
            assert_eq!(row.cuts[0], 0.0);
            assert!(row.cuts[..row.n as usize].windows(2).all(|c| c[0] < c[1]));
        }
        let mut r = -1.0;
        for &(x, y) in &[(0.0, 0.0), (100.5, 250.25), (511.9, 511.9)] {
            let hit = course_hit(&rows, 9, v(x, y), &mut r);
            let row = &rows[hit.course as usize];
            assert!(row.top <= y && y < row.bottom);
            assert!(hit.left >= 0.0 && hit.right > 0.0);
            assert!((0.0..1.0).contains(&r));
        }
        assert!(courses(3, 0, 0.5, 1.0, 0.5).is_empty());
    }
}
