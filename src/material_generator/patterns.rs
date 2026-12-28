//! Original procedural wood, masonry and tile surfaces. Every layout is a
//! repeating cell in real inches, so opposite edges always match, and pixels
//! depend only on the recipe. Rows are independent and painted in parallel.

pub(super) type Rgb = [f32; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Wood,
    Masonry,
    Tile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    Random,
    Staggered,
    Herringbone,
    Chevron,
    Parquet,
    Running,
    Stack,
    Flemish,
    English,
    Ashlar,
    Cobble,
    Flagstone,
    Ledge,
    Grid,
    Offset,
    Hexagon,
    Basketweave,
    Penny,
    Subway,
    Checker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Body {
    Plain,
    Marble,
    Terrazzo,
    Stone,
}

/// Lengths are in inches. Amounts run from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub(super) struct Recipe {
    pub kind: Kind,
    pub layout: Layout,
    pub body: Body,
    pub length: f32,
    pub width: f32,
    pub offset: f32,
    pub joint: f32,
    pub bevel: f32,
    pub depth: f32,
    pub color: Rgb,
    pub accent: Rgb,
    pub joint_color: Rgb,
    pub variation: f32,
    pub wear: f32,
    pub rough: f32,
    pub scale: f32,
    pub grain: f32,
    pub across: bool,
    pub knots: f32,
    pub pores: f32,
    pub bloom: f32,
    pub moss: f32,
    pub vein: f32,
    pub chips: f32,
    pub seed: u32,
}

fn mixer(mut h: u32) -> u32 {
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

fn key(x: i32, y: i32, seed: u32) -> u32 {
    mixer(
        (x as u32)
            .wrapping_mul(0x9e37_79b1)
            .wrapping_add((y as u32).wrapping_mul(0x85eb_ca77).rotate_left(13))
            ^ seed.wrapping_mul(0xc2b2_ae3d),
    )
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.
}

fn roll(id: u32, salt: u32) -> f32 {
    unit(mixer(id ^ salt.wrapping_mul(0x27d4_eb2f)))
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}

fn shade(c: Rgb, by: f32) -> Rgb {
    c.map(|c| c * by)
}

fn step(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low).max(1e-6)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn lattice(x: f32, y: f32, at: impl Fn(i32, i32) -> f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let (i, j) = (i as i32, j as i32);
    let ease = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let (fx, fy) = (ease(fx), ease(fy));
    lerp(
        lerp(at(i, j), at(i + 1, j), fx),
        lerp(at(i, j + 1), at(i + 1, j + 1), fx),
        fy,
    )
}

/// Value noise for coordinates local to one board, brick or tile.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    lattice(x, y, |i, j| unit(key(i, j, seed)))
}

fn cloud(x: f32, y: f32, seed: u32) -> f32 {
    0.57 * noise(x, y, seed)
        + 0.29 * noise(x * 2.03, y * 2.03, seed ^ 0x51)
        + 0.14 * noise(x * 4.1, y * 4.1, seed ^ 0xa3)
}

/// How much detail of this frequency survives at the pixel size. Finer
/// detail fades to its average instead of turning into speckle.
fn keep(freq: f32, px: f32) -> f32 {
    1. - step(0.28, 0.75, freq * px)
}

/// One unit of the layout as seen from one point.
#[derive(Clone, Copy, Debug)]
struct Hit {
    id: u32,
    /// Position along and across the unit, from its center.
    u: f32,
    v: f32,
    /// Distance to the joint. Negative inside it.
    d: f32,
    /// Half of the unit's smaller side.
    half: f32,
    alternate: bool,
}

#[derive(Debug)]
struct Block {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

#[derive(Debug)]
enum Plan {
    /// Courses of equal height, each with its own sorted cuts.
    Courses {
        pitch: f32,
        rows: Vec<Vec<(f32, f32)>>,
    },
    /// Rectangles packed on a grid that wraps around both edges.
    Packed {
        module: (f32, f32),
        cols: usize,
        owner: Vec<u16>,
        blocks: Vec<Block>,
    },
    Herringbone {
        m: i32,
        n: i32,
    },
    Chevron {
        column: f32,
        cols: i32,
        rows: i32,
    },
    Weave {
        strips: i32,
        blocks: (i32, i32),
    },
    Lattice {
        cols: i32,
        rows: i32,
        round: bool,
    },
    Sites {
        cols: i32,
        rows: i32,
        points: Vec<(f32, f32)>,
    },
}

/// A recipe with its layout worked out.
#[derive(Debug)]
pub(super) struct Surface {
    r: Recipe,
    plan: Plan,
    /// The size of one repeat in inches.
    pub width: f32,
    pub height: f32,
}

fn repeats(target: f32, pitch: f32, low: i32, high: i32) -> i32 {
    ((target / pitch).round() as i32).clamp(low, high)
}

fn even(n: i32) -> i32 {
    (n + 1) / 2 * 2
}

/// Choose a course count at which this stagger returns to its start.
fn stagger(near: i32, offset: f32, high: i32) -> (i32, f32) {
    let error = |n: i32| {
        let turns = n as f32 * offset;
        (turns - turns.round()).abs() * 8. + (n - near).abs() as f32 / near as f32
    };
    let n = (2..=high)
        .min_by(|&a, &b| error(a).total_cmp(&error(b)))
        .unwrap_or(near);
    (n, (n as f32 * offset).round() / n as f32)
}

/// Turn evenly spaced or alternating units into sorted starts within a repeat.
fn cuts(total: f32, shift: f32, lengths: &[f32]) -> Vec<(f32, f32)> {
    let mut at = shift;
    let mut row: Vec<_> = lengths
        .iter()
        .map(|&w| {
            let x = at.rem_euclid(total);
            at += w;
            (if total - x < 1e-3 { 0. } else { x }, w)
        })
        .collect();
    row.sort_by(|a, b| a.0.total_cmp(&b.0));
    row
}

/// Fill a wrapping grid with rectangles taken from a list of sizes.
fn pack(
    cols: usize,
    rows: usize,
    module: (f32, f32),
    sizes: &[(usize, usize)],
    seed: u32,
) -> (Vec<u16>, Vec<Block>) {
    let mut owner = vec![u16::MAX; cols * rows];
    let mut blocks = Vec::new();
    for j in 0..rows {
        // Start every course somewhere else, or the first column of the
        // repeat would become one long straight joint.
        let start = (unit(key(j as i32, 91, seed)) * cols as f32) as usize;
        for i in (0..cols).map(|i| (i + start) % cols) {
            if owner[j * cols + i] != u16::MAX {
                continue;
            }
            let free = |w: usize, h: usize, owner: &[u16]| {
                w < cols
                    && h < rows
                    && (0..h).all(|y| {
                        (0..w).all(|x| owner[(j + y) % rows * cols + (i + x) % cols] == u16::MAX)
                    })
            };
            let first = (unit(key(i as i32, j as i32, seed)) * sizes.len() as f32) as usize;
            let mut size = (0..sizes.len())
                .map(|n| sizes[(first + n) % sizes.len()])
                .find(|&(w, h)| free(w, h, &owner))
                .unwrap_or((1, 1));
            // Do not leave a sliver between this block and the next one.
            while size.0 + 1 < cols
                && free(size.0 + 1, size.1, &owner)
                && !free(size.0 + 2, size.1, &owner)
            {
                size.0 += 1;
            }
            let tag = blocks.len() as u16;
            for y in 0..size.1 {
                for x in 0..size.0 {
                    owner[(j + y) % rows * cols + (i + x) % cols] = tag;
                }
            }
            blocks.push(Block {
                x: (i as f32 + size.0 as f32 / 2.) * module.0,
                y: (j as f32 + size.1 as f32 / 2.) * module.1,
                w: size.0 as f32 * module.0,
                h: size.1 as f32 * module.1,
            });
        }
    }
    (owner, blocks)
}

/// Board ends of random courses keep away from the ends next to them,
/// including across the top and bottom of the repeat.
fn random_ends(rows: i32, pitch: f32, seed: u32) -> Vec<f32> {
    let mut ends: Vec<f32> = Vec::new();
    for row in 0..rows {
        let away = |x: f32, y: f32| {
            let d = (x - y).rem_euclid(pitch);
            d.min(pitch - d)
        };
        let score = |x: f32| {
            let mut best = f32::MAX;
            for back in 1..=2usize {
                if let Some(i) = ends.len().checked_sub(back) {
                    best = best.min(away(x, ends[i]) * back as f32);
                }
            }
            if row == rows - 1 && row > 0 {
                best = best.min(away(x, ends[0]));
            }
            best.min(pitch * 0.22)
        };
        let choice = (0..12)
            .map(|n| unit(key(row, n, seed)) * pitch)
            .reduce(|a, b| if score(b) > score(a) + 1e-4 { b } else { a })
            .unwrap_or(0.);
        ends.push(choice);
    }
    ends
}

impl Surface {
    pub(super) fn new(r: Recipe) -> Self {
        let (l, w) = (r.length + r.joint, r.width + r.joint);
        let (plan, width, height) = match r.layout {
            Layout::Random | Layout::Staggered => {
                let cols = repeats(108., l, 1, 6);
                let total = cols as f32 * l;
                let near = repeats((total * 0.55).clamp(36., 72.), w, 4, 24);
                let (rows, turn) = if r.layout == Layout::Random {
                    (near, 0.)
                } else {
                    stagger(near, r.offset, 24)
                };
                let ends = random_ends(rows, l, r.seed);
                let rows: Vec<_> = (0..rows)
                    .map(|i| {
                        let shift = if r.layout == Layout::Random {
                            ends[i as usize]
                        } else {
                            i as f32 * turn * l
                        };
                        cuts(total, shift, &vec![l; cols as usize])
                    })
                    .collect();
                let height = rows.len() as f32 * w;
                (Plan::Courses { pitch: w, rows }, total, height)
            }
            Layout::Running
            | Layout::Stack
            | Layout::Flemish
            | Layout::English
            | Layout::Grid
            | Layout::Offset
            | Layout::Subway
            | Layout::Checker => {
                let target = if r.kind == Kind::Tile {
                    (l.max(w) * 5.).clamp(18., 144.)
                } else {
                    (l * 8.).clamp(36., 96.)
                };
                let mut cols = repeats(target, l, 2, 16);
                let mut rows = repeats(target * 0.75, w, 2, 32);
                let mut turn = 0.;
                match r.layout {
                    Layout::Checker => (cols, rows) = (even(cols), even(rows)),
                    Layout::Subway | Layout::Flemish | Layout::English => rows = even(rows),
                    Layout::Offset | Layout::Running => {
                        (rows, turn) = stagger(rows.max(3), r.offset, 32);
                    }
                    _ => {}
                }
                let header = (r.length - r.joint) / 2. + r.joint;
                let pair = l + header;
                if r.layout == Layout::Flemish {
                    cols = repeats(target, pair, 2, 12);
                }
                let total = cols as f32 * if r.layout == Layout::Flemish { pair } else { l };
                let courses: Vec<_> = (0..rows)
                    .map(|i| {
                        let odd = i & 1 != 0;
                        match r.layout {
                            Layout::Flemish => {
                                let units: Vec<_> =
                                    (0..cols * 2).map(|n| if n & 1 == 0 { l } else { header }).collect();
                                cuts(total, if odd { pair / 2. } else { 0. }, &units)
                            }
                            Layout::English if odd => {
                                cuts(total, l / 4., &vec![l / 2.; cols as usize * 2])
                            }
                            Layout::Subway => {
                                cuts(total, if odd { l / 2. } else { 0. }, &vec![l; cols as usize])
                            }
                            _ => cuts(total, i as f32 * turn * l, &vec![l; cols as usize]),
                        }
                    })
                    .collect();
                (
                    Plan::Courses {
                        pitch: w,
                        rows: courses,
                    },
                    total,
                    rows as f32 * w,
                )
            }
            Layout::Ashlar | Layout::Ledge => {
                let ledge = r.layout == Layout::Ledge;
                // The larger blocks have the entered size, joint included.
                let module = if ledge {
                    (l / 6., w / 2.)
                } else {
                    (l / 4., w / 2.)
                };
                let cols = repeats((l * 5.).clamp(36., 96.), module.0, 12, 36);
                let rows = repeats((l * 3.5).clamp(24., 72.), module.1, 8, 36);
                let sizes: &[(usize, usize)] = if ledge {
                    &[(6, 1), (4, 1), (6, 2), (8, 1), (5, 1), (3, 1), (7, 2), (5, 1)]
                } else {
                    &[(4, 2), (3, 2), (2, 2), (4, 1), (3, 1), (2, 1), (4, 2), (3, 3)]
                };
                let (owner, blocks) =
                    pack(cols as usize, rows as usize, module, sizes, r.seed ^ 0x77);
                (
                    Plan::Packed {
                        module,
                        cols: cols as usize,
                        owner,
                        blocks,
                    },
                    cols as f32 * module.0,
                    rows as f32 * module.1,
                )
            }
            Layout::Herringbone => {
                let root = std::f32::consts::SQRT_2;
                let target = if r.kind == Kind::Wood { 84. } else { (l * 5.).clamp(18., 96.) };
                let n = repeats(target, l * root, 1, 8);
                let m = repeats(target * 0.8, w * root, 3, 24);
                (
                    Plan::Herringbone { m, n },
                    n as f32 * l * root,
                    m as f32 * w * root,
                )
            }
            Layout::Chevron => {
                let column = l / std::f32::consts::SQRT_2;
                let cols = even(repeats(84., column, 2, 8));
                let pitch = w * std::f32::consts::SQRT_2;
                let rows = repeats(60., pitch, 3, 24);
                (
                    Plan::Chevron { column, cols, rows },
                    cols as f32 * column,
                    rows as f32 * pitch,
                )
            }
            Layout::Parquet | Layout::Basketweave => {
                let strips = ((l / w).round() as i32).clamp(1, 24);
                let block = strips as f32 * w;
                let target = if r.kind == Kind::Wood { 72. } else { (block * 5.).clamp(12., 96.) };
                let n = even(repeats(target, block, 2, 8));
                let side = n as f32 * block;
                (
                    Plan::Weave {
                        strips,
                        blocks: (n, n),
                    },
                    side,
                    side,
                )
            }
            Layout::Hexagon | Layout::Penny => {
                let across = r.width + r.joint;
                let rise = across * 0.75f32.sqrt();
                let target = (across * 8.).clamp(12., 96.);
                let cols = repeats(target, across, 3, 14);
                let rows = even(repeats(target * 0.87, rise, 4, 16));
                (
                    Plan::Lattice {
                        cols,
                        rows,
                        round: r.layout == Layout::Penny,
                    },
                    cols as f32 * across,
                    rows as f32 * rise,
                )
            }
            Layout::Cobble | Layout::Flagstone => {
                let cols = repeats((l * 8.).clamp(36., 120.), l, 5, 12);
                let rows = repeats((l * 6.).clamp(30., 96.), w, 5, 12);
                let jitter = if r.layout == Layout::Cobble { 0.52 } else { 0.86 };
                let points = (0..rows)
                    .flat_map(|j| (0..cols).map(move |i| (i, j)))
                    .map(|(i, j)| {
                        let id = key(i, j, r.seed);
                        // Cobbles are set in rough courses, like running bond.
                        let shift = if r.layout == Layout::Cobble && rows % 2 == 0 && j & 1 != 0 {
                            0.5
                        } else {
                            0.
                        };
                        (
                            0.5 + shift + (roll(id, 1) - 0.5) * jitter,
                            0.5 + (roll(id, 2) - 0.5) * jitter,
                        )
                    })
                    .collect();
                (
                    Plan::Sites { cols, rows, points },
                    cols as f32 * l,
                    rows as f32 * w,
                )
            }
        };
        Self {
            r,
            plan,
            width,
            height,
        }
    }

    fn rect(&self, id: u32, u: f32, v: f32, w: f32, h: f32) -> Hit {
        let half = self.r.joint / 2.;
        Hit {
            id,
            u,
            v,
            d: (w / 2. - u.abs()).min(h / 2. - v.abs()) - half,
            half: w.min(h) / 2. - half,
            alternate: false,
        }
    }

    fn find(&self, x: f32, y: f32) -> Hit {
        let seed = self.r.seed;
        let (l, w) = (self.r.length + self.r.joint, self.r.width + self.r.joint);
        match &self.plan {
            Plan::Courses { pitch, rows } => {
                let n = rows.len() as i32;
                let row = (y / pitch).floor();
                let v = y - (row + 0.5) * pitch;
                let row = (row as i32).rem_euclid(n);
                let units = &rows[row as usize];
                let after = units.partition_point(|u| u.0 <= x);
                let (i, x) = if after == 0 {
                    (units.len() - 1, x + self.width)
                } else {
                    (after - 1, x)
                };
                let (start, length) = units[i];
                let mut hit = self.rect(
                    key(i as i32, row, seed),
                    x - start - length / 2.,
                    v,
                    length,
                    *pitch,
                );
                hit.alternate = (i as i32 + row) & 1 != 0;
                hit
            }
            Plan::Packed {
                module,
                cols,
                owner,
                blocks,
            } => {
                let rows = owner.len() / cols;
                let i = ((x / module.0) as usize).min(cols - 1);
                let j = ((y / module.1) as usize).min(rows - 1);
                let tag = owner[j * cols + i];
                let b = &blocks[usize::from(tag)];
                let near = |d: f32, size: f32| d - (d / size).round() * size;
                self.rect(
                    key(i32::from(tag), 0, seed),
                    near(x - b.x, self.width),
                    near(y - b.y, self.height),
                    b.w,
                    b.h,
                )
            }
            &Plan::Herringbone { m, n } => {
                // Rows run along (1,1) and columns along (1,-1), so the
                // points of the zigzag are square with the repeat.
                let root = std::f32::consts::FRAC_1_SQRT_2;
                let (px, py) = ((x + y) * root, (y - x) * root);
                let t = ((px - py) / (2. * l)).floor() as i32;
                let mut best: Option<Hit> = None;
                for j in t - 1..=t + 1 {
                    let jl = j as f32 * l;
                    let k = ((py + jl) / w).floor();
                    let (a, b) = (px - jl - k * w - l / 2., py + jl - (k + 0.5) * w);
                    let other = ((px - jl - l) / w).floor();
                    let (c, d) = (
                        py + jl - other * w - w + l / 2.,
                        px - jl - l - (other + 0.5) * w,
                    );
                    for (k, a, b, up) in [(k, a, b, 0), (other, c, d, 1)] {
                        let id = key(
                            j.rem_euclid(n) * 2 + up,
                            (k as i32).rem_euclid(m),
                            seed,
                        );
                        let hit = self.rect(id, a, b, l, w);
                        if best.is_none_or(|old| hit.d > old.d) {
                            best = Some(hit);
                        }
                    }
                }
                best.unwrap()
            }
            &Plan::Chevron { column, cols, rows } => {
                let col = (x / column).floor();
                let lx = x - col * column;
                let col = (col as i32).rem_euclid(cols);
                let slide = if col & 1 == 0 { lx } else { column - lx };
                let pitch = w * std::f32::consts::SQRT_2;
                let yy = (y + slide) / pitch;
                let row = yy.floor();
                let v = (yy - row - 0.5) * w;
                let id = key(col, (row as i32).rem_euclid(rows), seed);
                let mut hit = self.rect(id, (slide / column - 0.5) * l, v, l, w);
                hit.d = (w / 2. - v.abs()).min(lx.min(column - lx)) - self.r.joint / 2.;
                hit
            }
            &Plan::Weave { strips, blocks } => {
                let side = strips as f32 * w;
                let (i, j) = ((x / side).floor(), (y / side).floor());
                let (mut a, mut b) = (x - i * side, y - j * side);
                let (i, j) = (
                    (i as i32).rem_euclid(blocks.0),
                    (j as i32).rem_euclid(blocks.1),
                );
                let turned = (i + j) & 1 != 0;
                if turned {
                    (a, b) = (b, a);
                }
                let strip = (b / w).floor().clamp(0., strips as f32 - 1.);
                let id = key(i * blocks.1 + j, strip as i32, seed);
                let mut hit = self.rect(id, a - side / 2., b - (strip + 0.5) * w, side, w);
                hit.alternate = turned;
                hit
            }
            &Plan::Lattice { cols, rows, round } => {
                let across = self.r.width + self.r.joint;
                let rise = across * 0.75f32.sqrt();
                let row = (y / rise).round();
                let mut best = (f32::MAX, 0, 0, 0., 0.);
                for j in [row - 1., row, row + 1.] {
                    let shift = if (j as i32) & 1 != 0 { 0.5 } else { 0. };
                    let i = (x / across - shift).round();
                    let (u, v) = (x - (i + shift) * across, y - j * rise);
                    let d = u * u + v * v;
                    if d < best.0 {
                        best = (d, i as i32, j as i32, u, v);
                    }
                }
                let (_, i, j, u, v) = best;
                let j = j.rem_euclid(rows);
                let i = i.rem_euclid(cols);
                let reach = if round {
                    u.hypot(v)
                } else {
                    let a = 0.75f32.sqrt();
                    u.abs()
                        .max((u * 0.5 + v * a).abs())
                        .max((u * 0.5 - v * a).abs())
                };
                Hit {
                    id: key(i, j, seed),
                    u,
                    v,
                    d: self.r.width / 2. - reach,
                    half: self.r.width / 2.,
                    alternate: (i - j / 2).rem_euclid(3) == 0,
                }
            }
            Plan::Sites { cols, rows, points } => {
                let (i, j) = ((x / l).floor() as i32, (y / w).floor() as i32);
                // The nearest site, then the nearest line halfway to any
                // other. Two passes keep joints an even width.
                let site = |i: i32, j: i32| {
                    let cell = j.rem_euclid(*rows) * cols + i.rem_euclid(*cols);
                    let p = points[cell as usize];
                    ((i as f32 + p.0) * l - x, (j as f32 + p.1) * w - y)
                };
                let mut best = (f32::MAX, 0, 0, 0., 0.);
                for dj in -1..=1 {
                    for di in -2..=1 {
                        let (a, b) = site(i + di, j + dj);
                        let d = a * a + b * b;
                        if d < best.0 {
                            best = (d, i + di, j + dj, a, b);
                        }
                    }
                }
                let (_, ci, cj, a, b) = best;
                let (mut near, mut next) = (f32::MAX, f32::MAX);
                for dj in -2..=2 {
                    for di in -2..=2 {
                        if (di, dj) == (0, 0) {
                            continue;
                        }
                        let (c, d) = site(ci + di, cj + dj);
                        let (ex, ey) = (c - a, d - b);
                        let size = ex.hypot(ey).max(1e-4);
                        let e = ((a + c) / 2. * ex + (b + d) / 2. * ey) / size;
                        if e < near {
                            next = near;
                            near = e;
                        } else if e < next {
                            next = e;
                        }
                    }
                }
                let half = l.min(w) / 2.;
                // Round the corners where two joints meet.
                let soft = half
                    * if self.r.layout == Layout::Cobble {
                        0.75
                    } else {
                        0.16
                    };
                let blend = (soft - (next - near)).max(0.) / soft;
                Hit {
                    id: key(ci.rem_euclid(*cols), cj.rem_euclid(*rows), seed),
                    u: -a,
                    v: -b,
                    d: near - blend * blend * soft * 0.25 - self.r.joint / 2.,
                    half: half - self.r.joint / 2.,
                    alternate: false,
                }
            }
        }
    }

    /// Noise that wraps at the repeat, for effects that cross units.
    fn field(&self, x: f32, y: f32, freq: f32, seed: u32) -> f32 {
        let nx = ((self.width * freq).round() as i32).max(2);
        let ny = ((self.height * freq).round() as i32).max(2);
        lattice(
            x / self.width * nx as f32,
            y / self.height * ny as f32,
            |i, j| unit(key(i.rem_euclid(nx), j.rem_euclid(ny), seed ^ self.r.seed)),
        )
    }

    fn patches(&self, x: f32, y: f32, freq: f32, seed: u32) -> f32 {
        0.6 * self.field(x, y, freq, seed)
            + 0.28 * self.field(x, y, freq * 2.3, seed ^ 7)
            + 0.12 * self.field(x, y, freq * 5.1, seed ^ 11)
    }

    /// The share of a pixel covered by a joint, exact for joints that are
    /// narrower than the pixel.
    fn joint_share(&self, d: f32, px: f32) -> f32 {
        let half = self.r.joint / 2.;
        // A worn edge can lie past the middle of the joint.
        let t = (d + half).max(0.);
        ((t + px / 2.).min(half) - (t - px / 2.).max(-half)).clamp(0., px) / px
    }

    fn sample(&self, x: f32, y: f32, px: f32) -> (Rgb, f32) {
        let hit = self.find(x, y);
        let (mut color, mut height, d) = match self.r.kind {
            Kind::Wood => self.wood(&hit, x, y, px),
            Kind::Masonry => self.masonry(&hit, x, y, px),
            Kind::Tile => self.tile(&hit, x, y, px),
        };
        let r = &self.r;
        let joint = self.joint_share(d, px);
        if joint > 0. {
            let grit = self.field(x, y, 7., 0x91) * keep(7., px) + 0.5 * (1. - keep(7., px));
            let mut fill = shade(r.joint_color, 0.9 + 0.2 * grit);
            // Recessed joints sit in the shadow of the units around them.
            if r.kind != Kind::Wood {
                let shadow = step(-r.joint / 2., 0., d) * 0.3 * r.depth;
                fill = shade(fill, 1. - shadow - 0.12 * r.depth);
            }
            if r.moss > 0. {
                fill = self.grow(fill, x, y, 1.);
            }
            let low = match r.kind {
                Kind::Wood => 0.12,
                _ => 0.78 - 0.7 * r.depth + 0.06 * (grit - 0.5),
            };
            color = mix(color, fill, joint);
            height = lerp(height, low, joint);
        }
        (color, height)
    }

    fn grow(&self, color: Rgb, x: f32, y: f32, edge: f32) -> Rgb {
        let patch = self.patches(x, y, 0.14, 0x3055);
        let fuzz = self.field(x, y, 3.5, 0x3056);
        let cover = step(0.98, 1.24, patch + self.r.moss * 0.72 + edge * 0.24 * self.r.moss + fuzz * 0.16);
        let moss = mix([0.21, 0.27, 0.11], [0.42, 0.47, 0.2], fuzz);
        mix(color, moss, cover * 0.9)
    }

    fn wood(&self, hit: &Hit, x: f32, y: f32, px: f32) -> (Rgb, f32, f32) {
        let r = &self.r;
        let id = hit.id;
        let scale = r.scale;
        let fine = px / scale;
        let (raw_a, raw_c) = if r.across { (hit.v, hit.u) } else { (hit.u, hit.v) };
        let a = raw_a / scale + roll(id, 1) * 240.;
        let c = raw_c / scale;
        let reach = if r.across { r.length / 2. } else { hit.half } / scale;
        let bend = cloud(a / 11., c / 2.4, id) - 0.5;

        let mut rings;
        let turn = roll(id, 2);
        if turn < 0.42 {
            // Straight grain from the edge of the log.
            rings = c * lerp(2.2, 3.6, roll(id, 3)) + a * 0.03 * (roll(id, 4) - 0.5) + bend * 2.6;
        } else {
            // Rounded arches where the saw crossed the growth rings.
            let center = (roll(id, 3) - 0.5) * reach * 1.3;
            let side = if roll(id, 5) < 0.5 { -1. } else { 1. };
            let drift = (noise(a / 26., 3.7, id) - 0.5) * reach * 0.8;
            let across = c - center - drift;
            let span = (across * across + 0.12).sqrt();
            rings = span * lerp(1.7, 2.5, roll(id, 6))
                + side * a * lerp(0.05, 0.11, roll(id, 7))
                + bend * 2.;
        }
        let mut knot = 0f32;
        let mut heart = 0f32;
        if r.knots > 0. {
            const EVERY: f32 = 11.;
            let near = (a / EVERY).floor() as i32;
            for i in near - 1..=near + 1 {
                let k = key(i, 5, id);
                if roll(k, 1) >= r.knots * 0.8 {
                    continue;
                }
                let radius = lerp(0.1, 0.5, roll(k, 2).powi(2)) * reach.min(2.6).max(0.5) * 0.75;
                let da = (a - (i as f32 + 0.2 + 0.6 * roll(k, 3)) * EVERY) / radius / 1.35;
                let dc = (c - (roll(k, 4) - 0.5) * reach * 1.3) / radius;
                let dist = (da * da + dc * dc).sqrt();
                rings += (-dist * 0.55).exp() * 3.2;
                knot = knot.max(1. - step(0.45, 1.45, dist + bend * 0.7));
                heart = heart.max(1. - step(0.1, 0.65, dist));
            }
        }
        let phase = rings - rings.floor();
        let late = step(0.25, 0.86, phase) * (1. - step(0.9, 1., phase));
        let late = lerp(0.36, late, keep(3., fine));
        let strands = lerp(0.5, noise(a / 2.6, c * 17., id ^ 2), keep(17., fine));
        let streak = lerp(0.5, noise(a / 13., c * 3.2, id ^ 3), keep(3.2, fine));
        let broad = noise(a / 21., c / 1.9, id ^ 4);
        let pore = step(0.66, 0.84, noise(a * 0.8, c * 24., id ^ 5))
            * (0.45 + 0.55 * late)
            * keep(24., fine)
            + 0.12 * (1. - keep(24., fine));

        let tone = 0.1
            + r.grain
                * (0.6 * late + 0.36 * (strands - 0.5) + 0.42 * (streak - 0.5) + 0.3 * (broad - 0.5));
        let mut color = mix(r.color, r.accent, tone + r.variation * (roll(id, 8) - 0.35) * 0.55);
        color = shade(color, 1. + r.variation * (roll(id, 9) - 0.5) * 0.46);
        color = mix(color, shade(r.accent, 0.42), pore * r.pores * 0.75);
        if knot > 0. {
            let ring = 0.5 + 0.5 * (rings * 9.).sin();
            let dark = mix(shade(r.accent, 0.8), shade(r.accent, 0.42), heart.max(ring * 0.5));
            color = mix(color, dark, knot * 0.92);
        }
        let mut height = 0.8 - r.grain * (0.1 * late + 0.05 * (strands - 0.5)) - pore * r.pores * 0.16
            - heart * 0.12;

        let mut d = hit.d;
        if r.wear > 0. {
            let patch = self.patches(x, y, 0.07, 0x44);
            let scuff = self.field(x, y, 1.4, 0x45);
            // The finish wears off raised grain first, board by board.
            let rub = step(
                0.95,
                1.6,
                patch + r.wear * 0.5 + scuff * 0.16 + strands * 0.34 + (roll(id, 12) - 0.5) * 0.4,
            );
            let gray = color[0] * 0.4 + color[1] * 0.4 + color[2] * 0.2;
            let bare = [gray * 1.3 + 0.07, gray * 1.21 + 0.06, gray * 1.06 + 0.045];
            color = mix(color, bare, rub * r.wear * 0.75);
            // Scratches and dents follow the traffic, not the boards.
            let mark = step(0.86, 0.95, self.field(x, y, 2.6, 0x46)) * rub * r.wear;
            color = shade(color, 1. - 0.22 * mark);
            height -= 0.12 * mark;
            d += (noise(hit.u * 0.7, hit.v.signum() * 9., id ^ 8) - 0.6) * 0.1 * r.wear;
            let edge = 1. - step(0., 0.45, d);
            color = mix(color, shade(r.accent, 0.6), edge * r.wear * 0.4 * scuff);
        }
        self.ease(&mut color, &mut height, d, 0.34);
        // Tight gaps still read as a fine shadow line from a distance.
        let line = 1. - step(0., (px * 1.6).max(0.07), d);
        color = shade(color, 1. - 0.42 * line);
        height -= 0.3 * line;
        (color, height, d)
    }

    /// Bevels drop toward the joint and catch slightly less light.
    fn ease(&self, color: &mut Rgb, height: &mut f32, d: f32, dark: f32) {
        if self.r.bevel > 0. && d < self.r.bevel {
            let t = 1. - (d / self.r.bevel).clamp(0., 1.);
            *height -= 0.42 * t * t;
            *color = shade(*color, 1. - dark * t * t);
        }
    }

    fn masonry(&self, hit: &Hit, x: f32, y: f32, px: f32) -> (Rgb, f32, f32) {
        let r = &self.r;
        let id = hit.id;
        let natural = matches!(
            r.layout,
            Layout::Ashlar | Layout::Cobble | Layout::Flagstone | Layout::Ledge
        );
        let (u, v) = (hit.u + roll(id, 1) * 90., hit.v + roll(id, 2) * 90.);
        // Broken edges: a slow wander plus small nicks.
        let wander = cloud(u * 0.55, v * 0.55, id ^ 1) - 0.5;
        let nick = noise(u * 2.6, v * 2.6, id ^ 2);
        let rag = if natural { 0.13 } else { 0.05 } + r.wear * 0.34;
        let size = hit.half.min(4.) / 1.2;
        let mut d = hit.d + wander * rag * size.min(1.2)
            - r.wear * step(0.62, 0.95, nick) * 0.3 * size.min(1.);
        // Pull worn corners in.
        if r.wear > 0. && !matches!(r.layout, Layout::Cobble | Layout::Flagstone) {
            d -= r.wear * 0.05 * size;
        }

        let coarse = cloud(u * 0.42 / r.scale, v * 0.42 / r.scale, id ^ 3);
        let medium = lerp(0.5, noise(u * 2.3, v * 2.3, id ^ 4), keep(2.3, px));
        let grit = lerp(0.5, noise(u * 11., v * 11., id ^ 5), keep(11., px));
        let speck = step(0.8, 0.93, noise(u * 7., v * 7., id ^ 6)) * keep(7., px);
        let pick = roll(id, 7);
        let mut color = mix(r.color, r.accent, pick * pick * r.variation * 1.15);
        color = shade(color, 1. + (roll(id, 8) - 0.5) * 0.42 * r.variation);
        if !natural && pick > 0.9 {
            color = shade(color, 1. - 0.34 * r.variation);
        }
        color = mix(color, r.accent, (coarse - 0.42) * (0.35 + r.variation * 0.5));
        color = shade(
            color,
            1. + (coarse - 0.5) * 0.3 + (medium - 0.5) * 0.16 * (0.4 + r.rough)
                + (grit - 0.5) * 0.26 * r.rough,
        );
        color = mix(color, shade(r.accent, 0.5), speck * 0.4 * r.rough);
        let mut height = 0.84 + (coarse - 0.5) * 0.16 * r.rough + (medium - 0.5) * 0.14 * r.rough
            + (grit - 0.5) * 0.12 * r.rough
            - speck * 0.1 * r.rough;
        if natural {
            // Beds and split faces of quarried stone.
            let (u, v) = if r.layout == Layout::Flagstone {
                let (s, c) = (roll(id, 11) * std::f32::consts::PI).sin_cos();
                (u * c - v * s, u * s + v * c)
            } else {
                (u, v)
            };
            let bed = noise(
                u * 0.24 + wander,
                v * match r.layout {
                    Layout::Ledge => 3.4,
                    Layout::Flagstone => 0.7,
                    _ => 1.5,
                } + wander * 2.4,
                id ^ 9,
            );
            let depth = if r.layout == Layout::Cobble { 0.3 } else { 1. };
            color = shade(color, 1. + (bed - 0.5) * 0.36 * depth);
            height += (bed - 0.5) * 0.22 * r.rough * depth + (roll(id, 10) - 0.5) * 0.18;
            let crack = (cloud(u * 0.33, v * 0.33, id ^ 10) - 0.5).abs();
            let crack = (1. - step(0., 0.012, crack)) * keep(5., px) * 0.4 * depth;
            color = shade(color, 1. - 0.3 * crack);
            height -= 0.18 * crack;
        }
        if r.layout == Layout::Cobble {
            let dome = step(0., hit.half * 0.85, d);
            height = height - 0.5 + 0.5 * dome;
            color = shade(color, 0.66 + 0.36 * dome);
        } else {
            let edge = 1. - step(0., 0.14 + 0.5 * r.bevel, d);
            color = shade(color, 1. - 0.2 * edge);
            height -= 0.16 * edge;
        }
        self.ease(&mut color, &mut height, d, 0.24);
        if r.bloom > 0. {
            // Salts dry near joints and run down the face.
            let patch = self.patches(x, y, 0.1, 0x610);
            let run = self.patches(x * 1., y, 0.45, 0x611);
            let near = 1. - step(0., hit.half.min(1.6), d);
            let cover = step(0.92, 1.35, patch + r.bloom * 0.6 + near * 0.14 + (run - 0.5) * 0.3);
            let dust = lerp(0.75, 1., grit);
            color = mix(color, [0.9, 0.89, 0.85], cover * dust * r.bloom * 0.85);
        }
        if r.moss > 0. {
            let near = 1. - step(0., hit.half.min(1.8), d);
            color = self.grow(color, x, y, near);
        }
        (color, height, d)
    }

    fn tile(&self, hit: &Hit, x: f32, y: f32, px: f32) -> (Rgb, f32, f32) {
        let r = &self.r;
        let id = hit.id;
        let (u, v) = (hit.u + roll(id, 1) * 70., hit.v + roll(id, 2) * 70.);
        let base = if hit.alternate && matches!(r.layout, Layout::Checker) {
            r.accent
        } else {
            r.color
        };
        let mut color = base;
        let mut height = 0.88;
        let scale = r.scale;
        match r.body {
            Body::Plain => {
                let glaze = cloud(u * 0.7, v * 0.7, id ^ 3) - 0.5;
                color = shade(color, 1. + glaze * 0.12 * (0.3 + r.variation));
                height += glaze * 0.05;
            }
            Body::Marble => {
                // Veins are the thin middle lines of folded noise.
                let (a, b) = (u / 7. / scale, v / 7. / scale);
                let angle = roll(id, 3) * 0.5 + 0.35;
                let (a, b) = (a * angle.cos() - b * angle.sin(), a * angle.sin() + b * angle.cos());
                let fold = (
                    cloud(a * 1.1, b * 1.1, id ^ 4) - 0.5,
                    cloud(a * 1.1 + 9., b * 1.1, id ^ 5) - 0.5,
                );
                let line = |f: f32, s: u32| {
                    let n = noise((a + fold.0 * 1.6) * f * 0.55, (b + fold.1 * 1.6) * f * 1.5, id ^ s);
                    1. - ((n - 0.5).abs() * 2.)
                };
                let bold = step(0.88, 1., line(1., 6));
                let thin = step(0.92, 1., line(2.7, 7)) * 0.55;
                let mist = cloud(a * 0.9 + fold.0, b * 0.9, id ^ 8);
                let amount = (bold.max(thin) * (0.35 + 0.65 * mist) + 0.32 * step(0.4, 0.8, mist)) * r.vein;
                color = mix(color, if hit.alternate && r.layout == Layout::Checker { r.color } else { r.accent }, amount);
            }
            Body::Terrazzo => {
                let size = 1.5 * scale;
                let blur = keep(0.8 / size, px);
                let (cx, cy) = (u / size, v / size);
                let (i, j) = (cx.floor() as i32, cy.floor() as i32);
                let mut best = (f32::MAX, 0u32);
                for dj in -1..=1 {
                    for di in -1..=1 {
                        let k = key(i + di, j + dj, id ^ 12);
                        let p = (roll(k, 1), roll(k, 2));
                        let (a, b) = (
                            (i + di) as f32 + p.0 - cx,
                            (j + dj) as f32 + p.1 - cy,
                        );
                        let spin = roll(k, 3) * std::f32::consts::PI;
                        let (s, c) = spin.sin_cos();
                        let (a, b) = (a * c + b * s, b * c - a * s);
                        let chip = lerp(0.12, 0.6, roll(k, 4).powi(2));
                        // A cut-off diamond gives broken stone corners.
                        let d = ((a.abs() + b.abs() * 1.4) * 0.72).max(a.abs()).max(b.abs() * 1.25)
                            / chip;
                        if d < best.0 {
                            best = (d, k);
                        }
                    }
                }
                let edge = px / size * 2.;
                let cover = (1. - step(1. - edge, 1. + edge, best.0)) * r.vein.sqrt();
                let which = roll(best.1, 5);
                let stone = if which < r.vein * 0.62 {
                    mix(r.accent, shade(r.accent, 0.62), roll(best.1, 6))
                } else if which < 0.8 {
                    mix(base, [0.96, 0.94, 0.9], 0.75)
                } else {
                    shade(mix(base, r.accent, 0.35), 0.62)
                };
                color = mix(color, stone, cover * lerp(0.45, 1., blur));
            }
            Body::Stone => {
                let bed = cloud(u * 0.22 / scale, v * 0.5 / scale, id ^ 13);
                let grit = lerp(0.5, noise(u * 9., v * 9., id ^ 14), keep(9., px));
                let pit = step(0.76, 0.88, noise(u * 1.7 / scale, v * 4.4 / scale, id ^ 15))
                    * keep(4.4 / scale, px);
                color = mix(color, r.accent, ((bed - 0.4) * 1.5 + (grit - 0.5) * 0.3) * r.vein);
                color = shade(color, 1. - 0.24 * pit * r.vein + (grit - 0.5) * 0.08);
                height += (grit - 0.5) * 0.06 - pit * 0.22 * r.vein;
            }
        }
        color = shade(color, 1. + (roll(id, 8) - 0.5) * 0.44 * r.variation);
        if r.body != Body::Marble && r.layout != Layout::Checker {
            color = mix(color, r.accent, roll(id, 9).powi(3) * r.variation * 0.5);
        }
        let mut d = hit.d;
        if r.chips > 0. {
            let size = (hit.half * 0.5).clamp(0.08, 0.7);
            let bite = cloud(hit.u / size * 0.7 + 31., hit.v / size * 0.7, id ^ 20);
            let rim = 1. - step(0., size, d);
            let lost = step(0.98, 1.05, bite + rim * 0.36 + r.chips * 0.2) * rim.sqrt();
            let clay = mix([0.72, 0.66, 0.58], shade(base, 0.8), 0.4);
            color = mix(color, clay, lost * 0.9);
            height -= 0.3 * lost;
            d -= 0.05 * lost * size;
        }
        if r.wear > 0. {
            let film = self.patches(x, y, 0.09, 0x72);
            let cover = step(0.8, 1.4, film + r.wear * 0.65) * r.wear;
            color = mix(color, shade(r.joint_color, 0.92), cover * 0.36);
        }
        self.ease(&mut color, &mut height, d, 0.16);
        // A fine dark line where the edge meets the grout.
        let edge = 1. - step(0., (px * 1.2).max(0.05), d);
        color = shade(color, 1. - 0.12 * edge);
        height -= 0.14 * edge;
        (color, height, d)
    }

    /// Pixel size that keeps about side * side pixels in the shape of the
    /// repeat, with neither side longer than `limit`.
    pub(super) fn pixels(&self, side: i32, limit: i32) -> (i32, i32) {
        let side = side.clamp(32, 2048) as f32;
        let limit = limit.clamp(32, 2048);
        let ratio = (self.width / self.height).clamp(1. / 64., 64.).sqrt();
        let (mut w, mut h) = (side * ratio, side / ratio);
        let over = w.max(h) / limit as f32;
        if over > 1. {
            w /= over;
            h /= over;
        }
        let snap = |n: f32| ((n / 8.).round() as i32 * 8).clamp(8, limit);
        (snap(w), snap(h))
    }

    /// Paint opaque colors and relief for a whole repeat.
    pub(super) fn paint(&self, w: usize, colors: &mut [u32], relief: &mut [u8]) {
        if w == 0 || colors.is_empty() || colors.len() != relief.len() || colors.len() % w != 0 {
            return;
        }
        let h = colors.len() / w;
        let threads = std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, 12)
            .min(h);
        let band = h.div_ceil(threads * 4);
        let work = std::sync::Mutex::new(
            colors
                .chunks_mut(band * w)
                .zip(relief.chunks_mut(band * w))
                .enumerate(),
        );
        let px = ((self.width / w as f32) * (self.height / h as f32)).sqrt();
        let run = || loop {
            let next = work.lock().ok().and_then(|mut w| w.next());
            let Some((i, (colors, relief))) = next else {
                break;
            };
            for (n, (color, level)) in colors.iter_mut().zip(relief).enumerate() {
                let x = ((n % w) as f32 + 0.5) / w as f32 * self.width;
                let y = ((i * band + n / w) as f32 + 0.5) / h as f32 * self.height;
                let (rgb, z) = self.sample(x, y, px);
                let byte = |c: f32| (c.clamp(0., 1.) * 255. + 0.5) as u32;
                *color = 0xff00_0000 | byte(rgb[0]) << 16 | byte(rgb[1]) << 8 | byte(rgb[2]);
                *level = byte(z) as u8;
            }
        };
        std::thread::scope(|scope| {
            for _ in 1..threads {
                scope.spawn(run);
            }
            run();
        });
    }

    #[cfg(test)]
    pub(super) fn probe(&self, x: f32, y: f32) -> (u32, f32) {
        let hit = self.find(x, y);
        (hit.id, hit.d)
    }

    #[cfg(test)]
    pub(super) fn texel(&self, x: f32, y: f32) -> (Rgb, f32) {
        self.sample(x, y, 0.05)
    }
}
